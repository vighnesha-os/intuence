//! Stopping a child process and everything beneath it (TASKS items 220 and 222).
//!
//! A child that `xtask` reads from can have children of its own: `cargo kani` runs under
//! `/usr/bin/time`, and Kani's processes and CBMC run beneath `cargo`. Killing the direct child
//! stops only the first of them. [`stop`] stops the whole tree and leaves process groups as they
//! are, so that Ctrl-C and stopping a turn by its group (`kill -- -PGID`) still reach every
//! process of a run. [`Running`] stops the tree on every return before its child is waited for or
//! released, and on an unwinding panic.
//!
//! It lists processes with `ps` and signals them with `kill`, the system's programs. On Windows,
//! which only `package-test` is for (TASKS item 253, P4), it lists them with PowerShell and ends
//! them with `taskkill`. Nothing there stops a process for a while, so one may start another
//! between two listings, and that one is not found.

use std::io::{self, Read, Write};
use std::process::{Child, Command, ExitStatus, Output};
use std::thread;
use std::time::{Duration, Instant};

use crate::Result;

/// The listings [`stop`] makes, stopping each new descendant, before it gives up on finding them
/// all.
const ROUNDS: usize = 5;

/// How long [`stop`] waits for the killed processes to be gone.
const GONE_WITHIN: Duration = Duration::from_secs(5);

/// A running child, stopped with everything beneath it unless it is waited for or released.
#[derive(Debug)]
pub(crate) struct Running {
    child: Option<Child>,
    shown: String,
}

impl Running {
    /// `child`, shown in messages as `shown`.
    pub(crate) fn new(child: Child, shown: &str) -> Self {
        Self {
            child: Some(child),
            shown: shown.to_string(),
        }
    }

    /// The child, to take its pipes.
    pub(crate) fn child(&mut self) -> &mut Child {
        self.child
            .as_mut()
            .expect("a running child until it is waited for or stopped")
    }

    /// Waits for the child. If waiting fails, the child and everything beneath it are stopped,
    /// and the error says so.
    pub(crate) fn wait(mut self) -> Result<ExitStatus> {
        match self.child().wait() {
            Ok(status) => {
                self.child = None;
                Ok(status)
            }
            Err(e) => {
                let error = format!("cannot run `{}`: {e}", self.shown);
                Err(self.stop_after(error))
            }
        }
    }

    /// Reads the child's piped output and errors to their ends and waits for it. If either
    /// cannot be read, the child and everything beneath it are stopped, and the error says so.
    /// A pipe already taken, or one that is none, gives nothing.
    pub(crate) fn output(mut self) -> Result<Output> {
        let stdout = self.child().stdout.take();
        let stderr = self.child().stderr.take();
        self.output_from(stdout, stderr)
    }

    /// [`Running::output`], from these readers.
    fn output_from(
        self,
        stdout: Option<impl Read>,
        stderr: Option<impl Read + Send + 'static>,
    ) -> Result<Output> {
        // Both at once: a child that fills one pipe while only the other is read waits for ever.
        let errors = thread::spawn(move || read_all(stderr));
        let stdout = match read_all(stdout) {
            Ok(bytes) => bytes,
            Err(e) => {
                let error = format!("cannot read the output of `{}`: {e}", self.shown);
                return Err(self.stop_after(error));
            }
        };
        let stderr = match errors.join() {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(e)) => {
                let error = format!("cannot read the errors of `{}`: {e}", self.shown);
                return Err(self.stop_after(error));
            }
            Err(_) => {
                let error = format!("the reader of `{}`'s errors panicked", self.shown);
                return Err(self.stop_after(error));
            }
        };
        Ok(Output {
            status: self.wait()?,
            stdout,
            stderr,
        })
    }

    /// The child, for a caller that stops it and waits for it. Nothing here acts on it any more,
    /// so release it before anything that may reap it: its number is then no longer its own.
    pub(crate) fn release(mut self) -> Child {
        self.child
            .take()
            .expect("a running child until it is waited for or stopped")
    }

    /// Stops the child and everything beneath it, and gives `error` with what that did.
    pub(crate) fn stop_after(mut self, error: String) -> String {
        let shown = self.shown.clone();
        match self.halt() {
            Some(Ok(count)) => format!(
                "{error}; `{shown}` was stopped: {count} processes killed, and the run waited for"
            ),
            Some(Err((why, pid))) => format!(
                "{error}; and `{shown}` could not be stopped ({why}): its processes may still be \
                 running, from pid {pid}"
            ),
            None => error,
        }
    }

    /// Stops the child, if it has not been waited for or stopped already.
    fn halt(&mut self) -> Option<std::result::Result<usize, (String, u32)>> {
        let mut child = self.child.take()?;
        let pid = child.id();
        Some(stop(&mut child).map_err(|why| (why, pid)))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let said = match self.halt() {
            Some(Ok(count)) => format!("stopped: {count} processes killed"),
            Some(Err((why, pid))) => format!(
                "could not be stopped ({why}): its processes may still be running, from pid {pid}"
            ),
            None => return,
        };
        // Never `eprintln!`, which panics if the write fails: the panic that brought us here may
        // be that very failure (`2>&1 | head`), and a second one aborts the process.
        let _ = writeln!(io::stderr(), "xtask: `{}` {said}", self.shown);
    }
}

/// All that `pipe` gives, or nothing if there is none.
fn read_all(pipe: Option<impl Read>) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        pipe.read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}

/// One process in `ps`'s listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Process {
    pid: u32,
    parent: u32,
    /// `ps`'s state: a zombie's begins with `Z`.
    state: String,
}

/// The processes in `ps -A -o pid= -o ppid= -o stat=`'s output. Lines it cannot read are
/// skipped.
pub(crate) fn processes_in(table: &str) -> Vec<Process> {
    table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some(Process {
                pid: fields.next()?.parse().ok()?,
                parent: fields.next()?.parse().ok()?,
                state: fields.next().unwrap_or("").to_string(),
            })
        })
        .collect()
}

/// Every descendant of `root` in `processes`: its children, theirs, and so on.
pub(crate) fn descendants(processes: &[Process], root: u32) -> Vec<u32> {
    let mut found = Vec::new();
    let mut next = vec![root];
    while let Some(parent) = next.pop() {
        for process in processes {
            if process.parent == parent && process.pid != root && !found.contains(&process.pid) {
                found.push(process.pid);
                next.push(process.pid);
            }
        }
    }
    found
}

/// Every process beneath `root` now.
pub(crate) fn beneath(root: u32) -> Result<Vec<u32>> {
    Ok(descendants(&listing()?, root))
}

/// Windows' processes as [`processes_in`] reads them. A process there keeps its parent's number
/// after the parent has ended and another process has that number, so one that is older than its
/// parent is shown without one.
const WINDOWS_PROCESSES: &str = "$all = @(Get-CimInstance Win32_Process); $born = @{}; \
    foreach ($one in $all) { $born[$one.ProcessId] = $one.CreationDate }; \
    foreach ($one in $all) { $parent = $one.ParentProcessId; \
    if (-not $born[$parent] -or $born[$parent] -gt $one.CreationDate) { $parent = 0 }; \
    '{0} {1} R' -f $one.ProcessId, $parent }";

/// The system's processes now.
fn listing() -> Result<Vec<Process>> {
    let (name, args): (&str, &[&str]) = if cfg!(windows) {
        ("powershell", &["-NoProfile", "-Command", WINDOWS_PROCESSES])
    } else {
        ("ps", &["-A", "-o", "pid=", "-o", "ppid=", "-o", "stat="])
    };
    let output = Command::new(name)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run `{name}`: {e}"))?;
    if !output.status.success() {
        return Err(format!("`{name}` failed ({})", output.status));
    }
    Ok(processes_in(&String::from_utf8_lossy(&output.stdout)))
}

/// Sends `signal` to each of `pids`. `kill` fails for one that has gone meanwhile, which is not
/// an error here: [`stop`] judges by what is left.
fn signal(signal: &str, pids: &[u32]) -> Result {
    if pids.is_empty() || (cfg!(windows) && signal != "KILL") {
        return Ok(());
    }
    let name = if cfg!(windows) { "taskkill" } else { "kill" };
    let mut command = Command::new(name);
    if cfg!(windows) {
        command.arg("/F");
        command.args(pids.iter().flat_map(|pid| ["/PID".into(), pid.to_string()]));
    } else {
        command.arg(format!("-{signal}"));
        command.args(pids.iter().map(u32::to_string));
    }
    command
        .output()
        .map(drop)
        .map_err(|e| format!("cannot run `{name}`: {e}"))
}

/// Stops `child` and everything beneath it: each process is stopped (`SIGSTOP`), so that none
/// starts another, and listed again until a listing finds no new descendant; then all are killed
/// (`SIGKILL`), and `child` is waited for. The others' parents die with them, so the system
/// reaps them; this waits until none of them is left but as a zombie. Gives the number killed.
///
/// If the listing fails, `child` alone is killed and waited for, and the error says why.
pub(crate) fn stop(child: &mut Child) -> Result<usize> {
    let root = child.id();
    let tree = match stopped_tree(root) {
        Ok(tree) => tree,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    };
    let killed = signal("KILL", &tree);
    // The direct child at least, whatever `kill` did.
    let _ = child.kill();
    child
        .wait()
        .map_err(|e| format!("cannot wait for pid {root}: {e}"))?;
    killed?;
    let until = Instant::now() + GONE_WITHIN;
    loop {
        let left: Vec<u32> = listing()?
            .into_iter()
            .filter(|p| tree.contains(&p.pid) && !p.state.starts_with('Z'))
            .map(|p| p.pid)
            .collect();
        if left.is_empty() {
            return Ok(tree.len());
        }
        if Instant::now() >= until {
            return Err(format!("still running after SIGKILL: pids {left:?}"));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// `root` and its descendants, each stopped, found in rounds until a round finds no new one.
fn stopped_tree(root: u32) -> Result<Vec<u32>> {
    let mut tree = vec![root];
    signal("STOP", &tree)?;
    for _ in 0..ROUNDS {
        let new: Vec<u32> = descendants(&listing()?, root)
            .into_iter()
            .filter(|pid| !tree.contains(pid))
            .collect();
        if new.is_empty() {
            return Ok(tree);
        }
        signal("STOP", &new)?;
        tree.extend(new);
    }
    signal("KILL", &tree)?;
    Err(format!(
        "its tree still grew after {ROUNDS} listings; the {} processes found were killed",
        tree.len()
    ))
}

/// A child with a process beneath it, for the tests of whatever holds one. Stand-ins run by
/// `sh`, never the real program.
#[cfg(test)]
pub(crate) mod fixture {
    use std::fs;
    use std::io::{self, Read};
    use std::path::PathBuf;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    /// How long a stand-in has to start, and the process beneath it to be gone.
    const SOON: Duration = Duration::from_secs(5);

    /// The folder in which a stand-in writes its number and that of the process beneath it.
    pub(crate) struct Tree {
        dir: PathBuf,
    }

    impl Tree {
        /// A fresh folder under the target directory, for the test `name`.
        pub(crate) fn new(name: &str) -> Self {
            let dir =
                crate::target_dir().join(format!("process-tree-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self { dir }
        }

        /// The stand-in: `sh`, with a `sleep` beneath it, that runs `then` and waits.
        pub(crate) fn command(&self, then: &str) -> Command {
            let mut command = Command::new("sh");
            command.arg("-c").arg(format!(
                "echo $$ > '{d}/child'; sleep 300 & echo $! > '{d}/beneath'; {then}; wait",
                d = self.dir.display()
            ));
            command
        }

        /// The number in `file`, once the stand-in has written all of it.
        fn pid(&self, file: &str) -> Option<u32> {
            let text = fs::read_to_string(self.dir.join(file)).ok()?;
            text.strip_suffix('\n')?.parse().ok()
        }

        /// Waits until the stand-in and the process beneath it have started.
        pub(crate) fn started(&self) {
            let until = Instant::now() + SOON;
            while self.pid("child").is_none() || self.pid("beneath").is_none() {
                assert!(Instant::now() < until, "the stand-in did not start");
                thread::sleep(Duration::from_millis(20));
            }
        }

        /// Whether the stand-in is still listed, and whether the process beneath it is still
        /// running: the first is reaped by whoever stopped it, at once, and the other by the
        /// system, so that one is given time. Whatever is left is killed and the folder removed
        /// before this returns, so that a test that fails leaves nothing running.
        pub(crate) fn left(self) -> (bool, bool) {
            let child = self.pid("child").expect("the stand-in's number");
            let beneath = self.pid("beneath").expect("the number beneath it");
            let child_left = listed(child);
            let until = Instant::now() + SOON;
            while listed(beneath) && Instant::now() < until {
                thread::sleep(Duration::from_millis(50));
            }
            let beneath_left = listed(beneath);
            for (pid, left) in [(child, child_left), (beneath, beneath_left)] {
                if left {
                    let _ = Command::new("kill")
                        .args(["-KILL", &pid.to_string()])
                        .output();
                }
            }
            let _ = fs::remove_dir_all(&self.dir);
            (child_left, beneath_left)
        }
    }

    /// Whether `ps` lists `pid`, a zombie included.
    fn listed(pid: u32) -> bool {
        let out = Command::new("ps")
            .args(["-o", "pid=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        !String::from_utf8_lossy(&out.stdout).trim().is_empty()
    }

    /// A reader that gives one line and then fails.
    pub(crate) struct Failing {
        said: bool,
    }

    impl Failing {
        pub(crate) fn new() -> Self {
            Self { said: false }
        }
    }

    impl Read for Failing {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if std::mem::replace(&mut self.said, true) {
                return Err(io::Error::other("planted"));
            }
            let line = b"a line\n";
            buffer[..line.len()].copy_from_slice(line);
            Ok(line.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{self, AssertUnwindSafe};
    use std::process::Stdio;

    use super::fixture::{Failing, Tree};
    use super::*;

    /// A child that writes more than a pipe holds to its errors, then to its output, is read
    /// whole (TASKS item 222): its errors are read while its output is still empty.
    #[test]
    fn both_pipes_are_read_to_their_ends_at_once() {
        const BYTES: usize = 300_000;
        let script = format!(
            "head -c {BYTES} /dev/zero >&2; head -c {BYTES} /dev/zero; echo out; echo err >&2; exit 3"
        );
        let child = Command::new("sh")
            .args(["-c", &script])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id();
        // A child that waits for ever on a full pipe is ended with what it started, and its
        // output is then short.
        let (done, ended) = std::sync::mpsc::channel::<()>();
        let watch = thread::spawn(move || {
            if ended.recv_timeout(Duration::from_secs(20)).is_err()
                && let Ok(tree) = stopped_tree(pid)
            {
                let _ = signal("KILL", &tree);
            }
        });
        let output = Running::new(child, "the stand-in").output();
        let _ = done.send(());
        watch.join().unwrap();
        let output = output.unwrap();
        assert_eq!(output.status.code(), Some(3), "{}", output.status);
        assert_eq!(
            (output.stdout.len(), output.stderr.len()),
            (BYTES + 4, BYTES + 4)
        );
        assert!(output.stdout.ends_with(b"out\n") && output.stderr.ends_with(b"err\n"));
    }

    /// When the output, or the errors, cannot be read, the child and the process beneath it are
    /// stopped, and the error says both (TASKS item 222).
    #[test]
    fn a_pipe_that_cannot_be_read_stops_the_tree() {
        for (name, planted) in [("output", true), ("errors", false)] {
            let tree = Tree::new(name);
            let child = tree.command("true").spawn().unwrap();
            let running = Running::new(child, "the stand-in");
            tree.started();
            let result = if planted {
                running.output_from(Some(Failing::new()), None::<io::Empty>)
            } else {
                running.output_from(None::<io::Empty>, Some(Failing::new()))
            };
            let left = tree.left();
            let error = result.expect_err("a pipe that cannot be read is an error");
            assert!(
                error.starts_with(&format!(
                    "cannot read the {name} of `the stand-in`: planted; "
                )) && error.contains("was stopped: 2 processes killed"),
                "{error}"
            );
            assert_eq!(left, (false, false), "{name}: what is still running");
        }
    }

    /// A panic while the child is held stops it and the process beneath it (TASKS item 222).
    #[test]
    fn a_panic_while_it_is_held_stops_the_tree() {
        let tree = Tree::new("panic");
        let child = tree.command("true").spawn().unwrap();
        let caught = panic::catch_unwind(AssertUnwindSafe(|| {
            let _running = Running::new(child, "the stand-in");
            tree.started();
            panic!("planted");
        }));
        let left = tree.left();
        assert!(caught.is_err());
        assert_eq!(left, (false, false), "what is still running");
    }

    /// A released child is its caller's: still running, for the caller to stop (TASKS item 222).
    #[test]
    fn a_released_child_is_left_running() {
        let tree = Tree::new("release");
        let child = tree.command("true").spawn().unwrap();
        let running = Running::new(child, "the stand-in");
        tree.started();
        let mut child = running.release();
        let exited = child.try_wait();
        // Its caller stops it here, unless it was reaped: its number is then no longer its own.
        if matches!(exited, Ok(None)) {
            let _ = stop(&mut child);
        }
        let left = tree.left();
        assert_eq!(exited.unwrap(), None, "the child was stopped");
        assert_eq!(left, (false, false), "what is still running");
    }

    #[test]
    fn descendants_takes_the_whole_tree() {
        // 10 is the root: 11 and 12 its children, 13 a grandchild under 11 and 14 a
        // great-grandchild under 13; 20 is unrelated, 1 is init, 15 a stranger whose parent is 1.
        let table = "    1     0 Ss\n   10     1 S\n   11    10 S\n   12    10 Z\n   13    11 S+\n   \
                     14    13 R\n   20     1 S\n   15     1 S\nnot a line\n";
        let processes = processes_in(table);
        assert_eq!(processes.len(), 8, "one line is not a process");
        let mut found = descendants(&processes, 10);
        found.sort_unstable();
        assert_eq!(found, vec![11, 12, 13, 14]);
    }
}
