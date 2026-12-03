//! Stopping a child process and everything beneath it (TASKS item 220).
//!
//! A child that `xtask` reads from can have children of its own: `cargo kani` runs under
//! `/usr/bin/time`, and Kani's processes and CBMC run beneath `cargo`. Killing the direct child
//! stops only the first of them. [`stop`] stops the whole tree and leaves process groups as they
//! are, so that Ctrl-C and stopping a turn by its group (`kill -- -PGID`) still reach every
//! process of a run. [`Running`] stops the tree on every return before its child is waited for,
//! and on an unwinding panic.
//!
//! It lists processes with `ps` and signals them with `kill`, the system's programs (Unix only:
//! macOS and Linux, `xtask`'s hosts).

use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use crate::Result;

/// The listings [`stop`] makes, stopping each new descendant, before it gives up on finding them
/// all.
const ROUNDS: usize = 5;

/// How long [`stop`] waits for the killed processes to be gone.
const GONE_WITHIN: Duration = Duration::from_secs(5);

/// A running child, stopped with everything beneath it unless it is waited for.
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
        match self.halt() {
            Some(Ok(count)) => {
                eprintln!("xtask: `{}` stopped: {count} processes killed", self.shown);
            }
            Some(Err((why, pid))) => eprintln!(
                "xtask: `{}` could not be stopped ({why}): its processes may still be running, \
                 from pid {pid}",
                self.shown
            ),
            None => {}
        }
    }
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

/// The system's processes now.
fn listing() -> Result<Vec<Process>> {
    let output = Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "ppid=", "-o", "stat="])
        .output()
        .map_err(|e| format!("cannot run `ps`: {e}"))?;
    if !output.status.success() {
        return Err(format!("`ps` failed ({})", output.status));
    }
    Ok(processes_in(&String::from_utf8_lossy(&output.stdout)))
}

/// Sends `signal` to each of `pids`. `kill` fails for one that has gone meanwhile, which is not
/// an error here: [`stop`] judges by what is left.
fn signal(signal: &str, pids: &[u32]) -> Result {
    if pids.is_empty() {
        return Ok(());
    }
    Command::new("kill")
        .arg(format!("-{signal}"))
        .args(pids.iter().map(u32::to_string))
        .output()
        .map(drop)
        .map_err(|e| format!("cannot run `kill`: {e}"))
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

#[cfg(test)]
mod tests {
    use super::*;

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
