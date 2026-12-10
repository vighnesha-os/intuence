//! Heavy runs take turns: one at a time across every checkout of this repository on one
//! machine (the owner's decision of 2026-11-10).
//!
//! Each worktree builds into a target directory of its own, so two sessions' builds and QEMU
//! boots used to overlap. On a 10-core host that reached a load of 70, and the proofs that time
//! one clock against another then fail under QEMU's software CPU with nothing wrong in the
//! kernel. So `check`, the boots, `loom`, `build` and `run` take an exclusive lock on one file
//! in the repository's common git directory, which every worktree of the repository shares.
//!
//! - **No lock can be left behind.** It is `flock` (`std::fs::File::lock`), which the operating
//!   system releases when the process ends, however it ends. Linux and macOS alike.
//! - **A run's own children do not wait for it.** What `exclusive` runs may be `cargo xtask`
//!   again (`boot-matrix` ran `xtask boot-test` as child processes too, until TASKS item 61 ran
//!   its boots in process). The holder gives each child [`HELD`] with its process ID, and a child
//!   that finds the lock held by exactly that process goes on inside its parent's turn. A stale
//!   or copied variable names some other process, so that child takes its turn like anyone else.
//! - **A waiter says what it is waiting for.** The holder writes its process ID, worktree,
//!   command and start time into the lock file, and a waiter prints them once, then about once
//!   a minute.
//! - **Anything can take a turn:** `cargo xtask exclusive -- <command> [args...]` runs a command
//!   under the lock, so scripts that call cargo directly can wait their turn too.
//! - **Waiters are served in the order they asked** (TASKS item 117). Beside the lock file are a
//!   counter, `origin-xtask-turn.ticket`, and a queue, `origin-xtask-turn.queue/`, which holds a
//!   file for each waiting process. Each file is named by its ticket's number, and the waiter
//!   keeps it locked for as long as it waits. A waiter tries the lock only once no live ticket is
//!   below its own. It then tries it every [`POLL`], as every waiter did before the queue, and
//!   once it holds it, gives its ticket up. A waiter that finds nobody ahead tries the lock at
//!   once, so an idle machine costs nothing.
//! - **A waiter that ends without its turn gives up its place.** A ticket whose lock is free
//!   belongs to a process that has ended, however it ended, and the next waiter to look removes
//!   it. Nothing rests on process IDs, which the system reuses.
//! - **Waiters built before the queue** (an `xtask` from a tree without TASKS item 117) only poll
//!   the lock. They and the queue's first waiter race for it at each release, so to them the
//!   whole queue counts as one waiter: no deadlock, and neither kind is shut out. An old process
//!   that takes the lock again within one poll of letting it go can win every time, as it could
//!   before the queue. A session's next `cargo xtask` starts later than that (TASKS item 117's
//!   entry has the figures).
//!
//! On CI each job has its runner to itself, so the lock is never contended there.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{Result, repo_root};

/// What a holder gives its child processes: its process ID. A child that finds the lock held
/// by that process runs inside its parent's turn.
pub(crate) const HELD: &str = "ORIGIN_XTASK_LOCK_HELD";
/// The lock file, in the repository's common git directory.
const FILE_NAME: &str = "origin-xtask-turn.lock";
/// How often a waiter says that it is still waiting.
const REPORT_EVERY: Duration = Duration::from_secs(60);
/// How often a waiter looks at the queue and, once it is first, tries the lock again.
const POLL: Duration = Duration::from_millis(200);
/// Every ticket's number is below this. A file in the queue named by a larger one is none, so no
/// name, however it got there, can stop tickets being handed out.
const TICKETS: u64 = 1 << 63;
/// How the name of a file in the queue starts while its ticket is being made, before it is
/// renamed to its number.
const MAKING: &str = ".new-";

/// The process whose turn this process runs in, once it has one: itself, or the parent that
/// passed [`HELD`]. What [`pass`] hands on.
static TURN_OF: OnceLock<u32> = OnceLock::new();

/// A turn on the machine: the lock is held until this is dropped, or until the process ends.
#[derive(Debug)]
pub(crate) struct Turn {
    /// The open lock file, if this process holds the lock itself; `None` inside a parent's turn.
    file: Option<File>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            // The record goes first, so that nobody reads it as current once the lock is free.
            let _ = file.set_len(0);
            let _ = file.unlock();
        }
    }
}

/// Who holds the lock, as the holder wrote it into the file.
#[derive(Debug, Default, PartialEq, Eq)]
struct Holder {
    pid: Option<u32>,
    worktree: String,
    command: String,
    /// Seconds since the Unix epoch.
    started: Option<u64>,
}

impl Holder {
    /// This process, about to run `command` in this worktree.
    fn this(command: &str) -> Self {
        Self {
            pid: Some(std::process::id()),
            worktree: repo_root().display().to_string(),
            command: command.to_string(),
            started: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs()),
        }
    }

    /// The record, a line per field.
    fn record(&self) -> String {
        let mut text = String::new();
        if let Some(pid) = self.pid {
            let _ = writeln!(text, "pid {pid}");
        }
        let _ = writeln!(text, "worktree {}", self.worktree);
        let _ = writeln!(text, "command {}", self.command);
        if let Some(started) = self.started {
            let _ = writeln!(text, "started {started}");
        }
        text
    }

    /// What a record says; fields it does not have stay empty.
    fn parse(text: &str) -> Self {
        let mut holder = Self::default();
        for line in text.lines() {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "pid" => holder.pid = value.parse().ok(),
                "worktree" => holder.worktree = value.to_string(),
                "command" => holder.command = value.to_string(),
                "started" => holder.started = value.parse().ok(),
                _ => {}
            }
        }
        holder
    }

    /// The record in `file`, read from its start.
    fn read(file: &mut File) -> Self {
        let mut text = String::new();
        if file.seek(SeekFrom::Start(0)).is_err() || file.read_to_string(&mut text).is_err() {
            return Self::default();
        }
        Self::parse(&text)
    }

    /// One line for a waiter to print; `now` is seconds since the Unix epoch.
    fn describe(&self, now: u64) -> String {
        let Some(pid) = self.pid else {
            return "another run, which has not said who it is yet".to_string();
        };
        let since = self.started.map_or(String::new(), |started| {
            format!(
                ", since {} ({} min ago)",
                utc(started),
                now.saturating_sub(started) / 60
            )
        });
        format!(
            "process {pid}, `cargo xtask {}` in {}{since}",
            self.command, self.worktree
        )
    }
}

/// `seconds` since the Unix epoch as a UTC date and time, `YYYY-MM-DD HH:MM:SS UTC`.
pub(crate) fn utc(seconds: u64) -> String {
    let (mut days, rest) = (seconds / 86_400, seconds % 86_400);
    let leap = |year: u64| {
        (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
    };
    let mut year = 1970;
    loop {
        let length = if leap(year) { 366 } else { 365 };
        if days < length {
            break;
        }
        days -= length;
        year += 1;
    }
    let february = if leap(year) { 29 } else { 28 };
    let months = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 1;
    for length in months {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    format!(
        "{year:04}-{month:02}-{:02} {:02}:{:02}:{:02} UTC",
        days + 1,
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Seconds since the Unix epoch, now.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The lock file every checkout of this repository shares: in the common git directory, or,
/// in a copy that is not a git checkout, in this checkout's own target directory.
fn lock_path() -> PathBuf {
    let root = repo_root();
    let common = Command::new("git")
        .args(["rev-parse", "--git-common-dir"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    match common {
        Some(dir) => root.join(dir).join(FILE_NAME),
        None => crate::target_dir().join(FILE_NAME),
    }
}

/// The counter beside the lock file `lock`: the next ticket's number. Its own lock is the guard
/// under which tickets are handed out.
fn counter_path(lock: &Path) -> PathBuf {
    lock.with_extension("ticket")
}

/// The queue beside the lock file `lock`: one file for each waiting process, named by its ticket.
fn queue_dir(lock: &Path) -> PathBuf {
    lock.with_extension("queue")
}

/// A place in the queue: this process's file there, locked for as long as it waits.
///
/// `std` opens every file with `O_CLOEXEC`, so no program this process starts inherits the
/// descriptor or the lock with it, and the lock ends with this process, however it ends. The same
/// holds for the counter's lock and for the lock file itself.
#[derive(Debug)]
struct Ticket {
    number: u64,
    path: PathBuf,
    file: File,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = self.file.unlock();
    }
}

/// An error of the file at `path`, saying which file it is.
fn about(path: &Path) -> impl Fn(std::io::Error) -> std::io::Error + '_ {
    move |e| std::io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// The numbers of the tickets in the queue `dir`.
fn numbered(dir: &Path) -> std::io::Result<Vec<u64>> {
    let mut numbers = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(about(dir))? {
        if let Some(number) = entry
            .map_err(about(dir))?
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u64>().ok())
            .filter(|&number| number < TICKETS)
        {
            numbers.push(number);
        }
    }
    Ok(numbers)
}

/// Gives this process a ticket at the back of the queue beside `lock`, with `record` in it.
fn take_ticket(lock: &Path, record: &str) -> std::io::Result<Ticket> {
    let dir = queue_dir(lock);
    let counted = counter_path(lock);
    std::fs::create_dir_all(&dir).map_err(about(&dir))?;
    let mut counter = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&counted)
        .map_err(about(&counted))?;
    // The guard, held only while one ticket is handed out, and let go when `counter` is dropped.
    counter.lock().map_err(about(&counted))?;
    let mut text = Vec::new();
    counter.read_to_end(&mut text).map_err(about(&counted))?;
    // Never a number in use, whatever the counter holds: one that is not a number, or that
    // cannot be counted on from, counts as nothing, and the tickets in the queue decide.
    let mut number = String::from_utf8_lossy(&text)
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|&number| number < TICKETS)
        .unwrap_or(0);
    for found in numbered(&dir)? {
        number = number.max(found + 1);
    }
    if number >= TICKETS {
        return Err(full());
    }
    let next = number + 1;
    // A ticket half made is debris: tickets are made only under the guard, which this process
    // holds.
    for entry in std::fs::read_dir(&dir).map_err(about(&dir))? {
        let entry = entry.map_err(about(&dir))?;
        if entry.file_name().to_string_lossy().starts_with(MAKING) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    // Made under another name, locked, then renamed: nobody sees a ticket that is not locked.
    let making = dir.join(format!("{MAKING}{}", std::process::id()));
    let path = dir.join(number.to_string());
    let made = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&making)
        .and_then(|mut file| {
            file.lock()?;
            file.write_all(record.as_bytes())?;
            file.flush()?;
            std::fs::rename(&making, &path)?;
            Ok(file)
        });
    let file = match made {
        Ok(file) => file,
        Err(e) => {
            let _ = std::fs::remove_file(&making);
            return Err(about(&making)(e));
        }
    };
    let ticket = Ticket { number, path, file };
    counter
        .set_len(0)
        .and_then(|()| counter.seek(SeekFrom::Start(0)))
        .and_then(|_| counter.write_all(next.to_string().as_bytes()))
        .and_then(|()| counter.flush())
        .map_err(about(&counted))?;
    Ok(ticket)
}

/// The error of a counter at its largest value.
fn full() -> std::io::Error {
    std::io::Error::other("the queue's ticket counter is at its largest value, 2^63")
}

/// What the queue holds ahead of one ticket.
#[derive(Debug, Default)]
struct Ahead {
    /// The live tickets below it.
    count: usize,
    /// The record in the first of them.
    first: Holder,
}

impl Ahead {
    /// What a waiter adds to its report: nothing if nobody is ahead of it.
    fn describe(&self) -> String {
        match (self.count, self.first.pid) {
            (0, _) => String::new(),
            (count, Some(pid)) => format!(
                "; {count} waiting ahead, the first process {pid} in {}",
                self.first.worktree
            ),
            (count, None) => format!("; {count} waiting ahead"),
        }
    }
}

/// The tickets in the queue `dir` below `mine`, each looked at: a live one counted, and a dead one,
/// whose lock is free because its process has ended, removed.
///
/// A queue that is gone (its folder removed by hand, say) holds nobody, and a ticket that cannot be
/// opened or locked is passed over: either costs the order, never the turn's being one at a time,
/// which the lock file alone decides, and neither leaves this waiter waiting forever.
fn ahead(dir: &Path, mine: u64) -> std::io::Result<Ahead> {
    let mut below = match numbered(dir) {
        Ok(numbers) => numbers,
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    below.retain(|&number| number < mine);
    below.sort_unstable();
    let mut ahead = Ahead::default();
    for number in below {
        let path = dir.join(number.to_string());
        // Open to write as well as read: where `flock` is made of `fcntl` locks (NFS on Linux),
        // an exclusive lock needs a descriptor that may write.
        let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        match file.try_lock() {
            // The system let its lock go: the process ended without its turn.
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
            }
            Err(TryLockError::WouldBlock) => {
                if ahead.count == 0 {
                    ahead.first = Holder::read(&mut file);
                }
                ahead.count += 1;
            }
            Err(TryLockError::Error(_)) => {}
        }
    }
    Ok(ahead)
}

/// Takes this process's turn on the machine for `command`, waiting for it if another run
/// has it, or goes on inside its parent's turn (see the module documentation).
pub(crate) fn take(command: &str) -> Result<Turn> {
    let inherited = std::env::var(HELD).ok();
    take_at(
        &lock_path(),
        command,
        inherited.as_deref(),
        &mut std::io::stdout(),
    )
}

/// [`take`], with the lock file, the inherited variable and the output given.
fn take_at(
    path: &Path,
    command: &str,
    inherited: Option<&str>,
    out: &mut dyn Write,
) -> Result<Turn> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(failed)?;
    // Inside the turn of the process that holds it: a child of that run, which takes no ticket.
    // Without the variable the lock is not touched before a ticket is held, so nobody steps past
    // the queue in the moment after a turn ends.
    if let Some(parent) = inherited.and_then(|value| value.parse::<u32>().ok()) {
        match file.try_lock() {
            // Free, so there is no parent's turn to run in: let it go again and queue like anyone.
            Ok(()) => file.unlock().map_err(failed)?,
            Err(TryLockError::WouldBlock) => {
                if Holder::read(&mut file).pid == Some(parent) {
                    let _ = TURN_OF.set(parent);
                    return Ok(Turn { file: None });
                }
            }
            Err(TryLockError::Error(e)) => return Err(failed(e)),
        }
    }
    // The ticket's record says when this process asked; the lock file's, when its turn began.
    let ticket = take_ticket(path, &Holder::this(command).record()).map_err(|e| e.to_string())?;
    wait(&mut file, path, ticket.number, out).map_err(|e| e.to_string())?;
    let record = Holder::this(command).record();
    file.set_len(0)
        .and_then(|()| file.seek(SeekFrom::Start(0)))
        .and_then(|_| file.write_all(record.as_bytes()))
        .and_then(|()| file.flush())
        .map_err(failed)?;
    // The turn is held and its record written: the next waiter in the queue may try for it.
    drop(ticket);
    let _ = TURN_OF.set(std::process::id());
    Ok(Turn { file: Some(file) })
}

/// Waits until no live ticket in the queue beside the lock file `path` (open as `file`) is below
/// `mine`, then for the lock, trying it every [`POLL`] as every waiter did before the queue. It
/// says who has the machine once and then about once a minute. With nobody ahead it tries the
/// lock at once.
fn wait(file: &mut File, path: &Path, mine: u64, out: &mut dyn Write) -> std::io::Result<()> {
    let dir = queue_dir(path);
    let started = Instant::now();
    let mut last_said: Option<Instant> = None;
    loop {
        let ahead = ahead(&dir, mine)?;
        if ahead.count == 0 {
            match file.try_lock() {
                Ok(()) => {
                    if last_said.is_some() {
                        let _ = writeln!(
                            out,
                            "xtask: the machine is free after {} s of waiting: going on",
                            started.elapsed().as_secs()
                        );
                    }
                    return Ok(());
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(about(path)(e)),
            }
        }
        if last_said.is_none_or(|said| said.elapsed() >= REPORT_EVERY) {
            let holder = Holder::read(file);
            // Behind others this waiter has not tried the lock, so an empty record may be a free
            // machine that the first in the queue has yet to take, or one that first stopped.
            let who = if ahead.count > 0 && holder.pid.is_none() {
                "no run has said that it holds it".to_string()
            } else {
                holder.describe(now())
            };
            let _ = writeln!(
                out,
                "xtask: {} for the machine: {}{}",
                if last_said.is_none() {
                    "waiting".to_string()
                } else {
                    format!("still waiting, {} min,", started.elapsed().as_secs() / 60)
                },
                who,
                ahead.describe()
            );
            let _ = out.flush();
            last_said = Some(Instant::now());
        }
        thread::sleep(POLL);
    }
}

/// Tells `command` that it runs inside this process's turn, if it has one: for whatever
/// `exclusive` runs. (`boot-matrix` passed it to its `xtask boot-test` children too, until TASKS
/// item 61 ran them in process.)
pub(crate) fn pass(command: &mut Command) -> &mut Command {
    if let Some(pid) = TURN_OF.get() {
        command.env(HELD, pid.to_string());
    }
    command
}

/// `cargo xtask exclusive -- <command> [args...]`: runs the command in this process's turn,
/// and gives back its exit code.
pub(crate) fn exclusive(command: &[String]) -> Result<u8> {
    let Some((program, args)) = command.split_first() else {
        return Err(
            "exclusive: no command to run (`cargo xtask exclusive -- <command> ...`)".into(),
        );
    };
    let shown = command.join(" ");
    let _turn = take(&format!("exclusive -- {shown}"))?;
    let status = pass(&mut Command::new(program))
        .args(args)
        .status()
        .map_err(|e| format!("cannot run `{shown}`: {e}"))?;
    Ok(status
        .code()
        .map_or(1, |code| u8::try_from(code).unwrap_or(1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{BuildHasher, Hasher};
    use std::process::{Child, Stdio};
    use std::sync::mpsc;

    /// A lock file of its own for one test, under the target directory, with no queue, counter
    /// or log beside it yet.
    fn lock_file(name: &str) -> PathBuf {
        let dir = crate::target_dir().join("xtask").join("turn-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(counter_path(&path));
        let _ = std::fs::remove_file(path.with_extension("log"));
        let _ = std::fs::remove_dir_all(queue_dir(&path));
        path
    }

    // ---------------------------------------------------------------- helper processes

    /// The settings a helper process reads from its environment.
    const LOCK: &str = "INTUENCE_TURN_TEST_LOCK";
    const MODE: &str = "INTUENCE_TURN_TEST_MODE";
    const LABEL: &str = "INTUENCE_TURN_TEST_LABEL";
    const HOLD_MS: &str = "INTUENCE_TURN_TEST_HOLD_MS";
    const TURNS: &str = "INTUENCE_TURN_TEST_TURNS";
    const PAUSE_MS: &str = "INTUENCE_TURN_TEST_PAUSE_MS";

    /// About how long one `cargo xtask` process takes to start on the development Mac, measured
    /// 2026-11-28 (0.25 to 0.28 s over six runs), and so about the least time an old waiter in a
    /// session leaves between letting the lock go and asking for it again.
    const SESSION_RETAKE_MS: u64 = 260;

    /// The processes a test started, each killed when the test ends, however it ends.
    #[derive(Debug, Default)]
    struct Helpers(Vec<Child>);

    impl Drop for Helpers {
        fn drop(&mut self) {
            for child in &mut self.0 {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// Starts this test binary again, running the ignored test [`helper`] with `settings` in its
    /// environment and its output in `out`. Every test that needs a process of its own starts it
    /// here, the one place `xtask` names itself in a test (the host-tools gate's `SELF_RUNS`,
    /// decision item 310).
    fn start_helper_process(settings: &[(&str, String)], out: &Path) -> Child {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "turns::tests::helper",
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .stdin(Stdio::null())
            .stdout(File::create(out).unwrap());
        for (name, value) in settings {
            command.env(name, value);
        }
        command.spawn().unwrap()
    }

    /// Starts a waiter of `mode` (`new` or `old`) named `label` on the lock at `path`, and waits
    /// until it has said that it waits: a new one then holds its ticket, an old one polls.
    fn start_waiter(
        helpers: &mut Helpers,
        path: &Path,
        mode: &str,
        label: &str,
        extra: &[(&str, String)],
    ) -> PathBuf {
        let out = path.with_extension(format!("{label}.out"));
        let mut settings = vec![
            (LOCK, path.display().to_string()),
            (MODE, mode.to_string()),
            (LABEL, label.to_string()),
        ];
        settings.extend(extra.iter().cloned());
        helpers.0.push(start_helper_process(&settings, &out));
        wait_for_line(
            &out,
            "xtask: waiting for the machine",
            Duration::from_secs(10),
        );
        out
    }

    /// Waits up to `limit` for `file` to hold a line that starts with `prefix`, and gives it.
    fn wait_for_line(file: &Path, prefix: &str, limit: Duration) -> String {
        let started = Instant::now();
        loop {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            if let Some(line) = text.lines().find(|line| line.starts_with(prefix)) {
                return line.to_string();
            }
            assert!(
                started.elapsed() < limit,
                "{} never said `{prefix}`: {text}",
                file.display()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The order in which the turns in `log` began, once `count` of them have ended; a panic
    /// after `limit`, or if two turns overlap.
    fn turns_in_order(log: &Path, count: usize, limit: Duration) -> Vec<String> {
        let started = Instant::now();
        let text = loop {
            let text = std::fs::read_to_string(log).unwrap_or_default();
            if text
                .lines()
                .filter(|line| line.starts_with("exit "))
                .count()
                >= count
            {
                break text;
            }
            assert!(
                started.elapsed() < limit,
                "{count} turns did not end within {limit:?}: {text}"
            );
            thread::sleep(Duration::from_millis(20));
        };
        let mut inside: Option<&str> = None;
        let mut order = Vec::new();
        for line in text.lines() {
            if let Some(label) = line.strip_prefix("enter ") {
                assert!(
                    inside.is_none(),
                    "{label} began inside {inside:?}'s turn: {text}"
                );
                inside = Some(label);
                order.push(label.to_string());
            } else if let Some(label) = line.strip_prefix("exit ") {
                assert_eq!(inside, Some(label), "{text}");
                inside = None;
            }
        }
        order
    }

    /// Appends one line to the log at `path`, in one write.
    fn log_line(path: &Path, line: &str) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(format!("{line}\n").as_bytes())
            .unwrap();
    }

    /// Sends `signal` to the process `pid`.
    fn signal(pid: u32, signal: &str) {
        let status = Command::new("kill")
            .args([&format!("-{signal}"), &pid.to_string()])
            .status()
            .unwrap();
        assert!(status.success());
    }

    /// The live tickets in the queue beside `path`, as a waiter would count them.
    fn live_tickets(path: &Path) -> usize {
        ahead(&queue_dir(path), u64::MAX).unwrap().count
    }

    /// How long a take or a ticket in a test's own process may wait before the test fails. Each
    /// goes through [`take_within`] or [`ticket_within`], so that a planted fault fails a test
    /// within seconds rather than hanging it (control K2 of TASKS item 117's entry hung the
    /// debris test, which took its turn with no bound).
    const TAKE_LIMIT: Duration = Duration::from_secs(5);

    /// Runs `work` in a thread of its own and gives what it returns; a panic, naming `what`, if
    /// that takes longer than [`TAKE_LIMIT`]. A thread still waiting then stays blocked on its
    /// test's own lock file until the test binary ends, and holds up no other test.
    fn within<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
        let (sent, done) = mpsc::channel();
        thread::spawn(move || {
            let _ = sent.send(work());
        });
        done.recv_timeout(TAKE_LIMIT)
            .unwrap_or_else(|_| panic!("{what} did not end within {TAKE_LIMIT:?}"))
    }

    /// Takes the turn at `path` as `take_at` does, within [`TAKE_LIMIT`], and gives the turn and
    /// what the taker said.
    fn take_within(path: &Path, command: &str, inherited: Option<&str>) -> (Turn, String) {
        let (path, command) = (path.to_path_buf(), command.to_string());
        let inherited = inherited.map(str::to_string);
        let what = format!("taking the turn at {} for `{command}`", path.display());
        let (turn, said) = within(&what, move || {
            let mut said = Vec::new();
            let turn = take_at(&path, &command, inherited.as_deref(), &mut said);
            (turn, said)
        });
        (turn.unwrap(), String::from_utf8(said).unwrap())
    }

    /// Takes a ticket in the queue beside `path`, within [`TAKE_LIMIT`].
    fn ticket_within(path: &Path) -> Ticket {
        let path = path.to_path_buf();
        let what = format!("taking a ticket beside {}", path.display());
        within(&what, move || take_ticket(&path, "")).unwrap()
    }

    /// Waits up to [`TAKE_LIMIT`] for `child` to end.
    fn wait_for_exit(child: &mut Child) {
        let started = Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(
                started.elapsed() < TAKE_LIMIT,
                "process {} did not end within {TAKE_LIMIT:?}",
                child.id()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Kills `child` outright and waits for it to end.
    fn kill(child: &mut Child) {
        child.kill().unwrap();
        wait_for_exit(child);
    }

    /// The process every multi-process test below starts. `new` and `old` take `TURNS` turns (one
    /// unless set), with this run's waiter or with the one built before the queue, each turn
    /// logged and held `HOLD_MS`, with `PAUSE_MS` between them. `hold` takes the lock and keeps it
    /// until killed. `starts` is a new waiter that starts a program once it holds its ticket.
    #[test]
    #[ignore = "a helper the tests below run in processes of their own"]
    fn helper() {
        let Some(path) = std::env::var_os(LOCK) else {
            return;
        };
        let path = PathBuf::from(path);
        let setting = |name: &str| std::env::var(name).unwrap_or_default();
        let number = |name: &str, default: u64| setting(name).parse().unwrap_or(default);
        let label = setting(LABEL);
        let log = path.with_extension("log");
        let mut out = std::io::stdout();
        // The test harness has printed `test turns::tests::helper ... ` with no line end: end
        // that line, so that every line this process says starts a line of its own.
        println!();
        match setting(MODE).as_str() {
            "hold" => {
                let _turn = take_at(&path, "boot-test", None, &mut Vec::new()).unwrap();
                println!("holding");
                out.flush().unwrap();
                thread::sleep(Duration::from_secs(120));
            }
            "starts" => {
                let waiting = path.clone();
                thread::spawn(move || {
                    let _ = take_at(&waiting, "boot-test", None, &mut std::io::stdout());
                });
                let me = std::process::id();
                let dir = queue_dir(&path);
                while live_tickets(&path) == 0
                    || !numbered(&dir).unwrap().iter().any(|n| {
                        let mut file = File::open(dir.join(n.to_string())).unwrap();
                        Holder::read(&mut file).pid == Some(me)
                    })
                {
                    thread::sleep(Duration::from_millis(20));
                }
                let mut child = Command::new("sleep").arg("60").spawn().unwrap();
                println!("started {}", child.id());
                out.flush().unwrap();
                // The test kills this process first, while the program still runs.
                let _ = child.wait();
            }
            mode => {
                let hold = Duration::from_millis(number(HOLD_MS, 0));
                let pause = Duration::from_millis(number(PAUSE_MS, 0));
                // Polls that begin at a random moment within one poll, as sessions' do. Waiters
                // started one after another would otherwise poll at moments that the test's
                // spacing sets, and the same one could win every release (the review of TASKS
                // item 117, finding 1).
                let mut random = std::collections::hash_map::RandomState::new().build_hasher();
                random.write_u32(std::process::id());
                let poll = u64::try_from(POLL.as_millis()).unwrap();
                thread::sleep(Duration::from_millis(random.finish() % poll));
                for _ in 0..number(TURNS, 1) {
                    let turn = if mode == "old" {
                        old_take_at(&path, &label, None, &mut out).unwrap()
                    } else {
                        take_at(&path, &label, None, &mut out).unwrap()
                    };
                    out.flush().unwrap();
                    log_line(&log, &format!("enter {label}"));
                    thread::sleep(hold);
                    log_line(&log, &format!("exit {label}"));
                    drop(turn);
                    thread::sleep(pause);
                }
            }
        }
    }

    /// The waiter of every `xtask` built before TASKS item 117, word for word from `d866e9a9`
    /// under other names (ruling Q7): it only polls the lock, and knows nothing of the queue.
    fn old_take_at(
        path: &Path,
        command: &str,
        inherited: Option<&str>,
        out: &mut dyn Write,
    ) -> Result<Turn> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                // Inside the turn of the process that holds it: a child of that run.
                let parent = inherited.and_then(|value| value.parse::<u32>().ok());
                if let Some(parent) = parent
                    && Holder::read(&mut file).pid == Some(parent)
                {
                    let _ = TURN_OF.set(parent);
                    return Ok(Turn { file: None });
                }
                old_wait(&mut file, out).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            Err(TryLockError::Error(e)) => return Err(format!("{}: {e}", path.display())),
        }
        let record = Holder::this(command).record();
        file.set_len(0)
            .and_then(|()| file.seek(SeekFrom::Start(0)))
            .and_then(|_| file.write_all(record.as_bytes()))
            .and_then(|()| file.flush())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let _ = TURN_OF.set(std::process::id());
        Ok(Turn { file: Some(file) })
    }
    fn old_wait(file: &mut File, out: &mut dyn Write) -> std::io::Result<()> {
        let started = Instant::now();
        let mut last_said: Option<Instant> = None;
        loop {
            match file.try_lock() {
                Ok(()) => {
                    if last_said.is_some() {
                        let _ = writeln!(
                            out,
                            "xtask: the machine is free after {} s of waiting: going on",
                            started.elapsed().as_secs()
                        );
                    }
                    return Ok(());
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(e),
            }
            if last_said.is_none_or(|said| said.elapsed() >= REPORT_EVERY) {
                let holder = Holder::read(file);
                let _ = writeln!(
                    out,
                    "xtask: {} for the machine: {}",
                    if last_said.is_none() {
                        "waiting".to_string()
                    } else {
                        format!("still waiting, {} min,", started.elapsed().as_secs() / 60)
                    },
                    holder.describe(now())
                );
                let _ = out.flush();
                last_said = Some(Instant::now());
            }
            thread::sleep(POLL);
        }
    }

    // ---------------------------------------------------------------- the record and the clock

    #[test]
    fn a_record_says_who_holds_the_lock_and_reads_back_the_same() {
        let holder = Holder {
            pid: Some(4242),
            worktree: "/work/intuence os".to_string(),
            command: "boot-matrix".to_string(),
            started: Some(1_794_200_000),
        };
        assert_eq!(Holder::parse(&holder.record()), holder);
        assert_eq!(
            holder.describe(1_794_200_000 + 125),
            "process 4242, `cargo xtask boot-matrix` in /work/intuence os, since 2026-11-09 04:53:20 UTC (2 min ago)"
        );
        // A holder that has not written its record yet, or wrote half of it.
        assert_eq!(Holder::parse(""), Holder::default());
        assert!(Holder::parse("").describe(0).contains("not said who it is"));
        assert_eq!(Holder::parse("pid 7\nworktree").pid, Some(7));
    }

    #[test]
    fn utc_dates_are_right_across_leap_years_and_month_ends() {
        assert_eq!(utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc(951_782_399), "2000-02-28 23:59:59 UTC");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(utc(1_709_251_199), "2024-02-29 23:59:59 UTC");
        assert_eq!(utc(4_107_542_400), "2100-03-01 00:00:00 UTC");
        assert_eq!(utc(1_798_761_599), "2026-12-31 23:59:59 UTC");
    }

    // ---------------------------------------------------------------- one process

    #[test]
    fn a_second_taker_waits_says_whom_for_and_goes_on_when_the_first_is_done() {
        let path = lock_file("second-waits.lock");
        let first = take_within(&path, "boot-matrix", None).0;
        let (done, finished) = mpsc::channel();
        let waiter = {
            let path = path.clone();
            thread::spawn(move || {
                let mut said = Vec::new();
                let turn = take_at(&path, "check", None, &mut said).unwrap();
                done.send(()).unwrap();
                (turn, String::from_utf8(said).unwrap())
            })
        };
        assert!(
            finished.recv_timeout(Duration::from_millis(800)).is_err(),
            "the second taker went on while the first held the lock"
        );
        drop(first);
        finished
            .recv_timeout(Duration::from_secs(5))
            .expect("the second taker never got its turn");
        let (_turn, said) = waiter.join().unwrap();
        let me = std::process::id();
        assert!(
            said.starts_with(&format!(
                "xtask: waiting for the machine: process {me}, `cargo xtask boot-matrix` in "
            )),
            "{said}"
        );
        // Nobody else was queued, so the report is today's, word for word.
        assert!(!said.contains("waiting ahead"), "{said}");
        assert!(said.contains("the machine is free after"), "{said}");
        // The new holder's record replaced the old one; its ticket is gone from the queue.
        let mut file = File::open(&path).unwrap();
        assert_eq!(Holder::read(&mut file).command, "check");
        assert!(numbered(&queue_dir(&path)).unwrap().is_empty());
    }

    #[test]
    fn the_lock_goes_with_the_turn() {
        let path = lock_file("goes-with-the-turn.lock");
        drop(take_within(&path, "loom", None).0);
        let (_again, said) = take_within(&path, "loom", None);
        assert!(said.is_empty(), "a free lock was waited for");
    }

    #[test]
    fn a_waiter_behind_others_says_how_many_and_who_is_first() {
        let path = lock_file("report.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        let said: Vec<String> = ["a", "b", "c"]
            .iter()
            .map(|label| {
                let out = start_waiter(&mut helpers, &path, "new", label, &[]);
                wait_for_line(
                    &out,
                    "xtask: waiting for the machine",
                    Duration::from_secs(1),
                )
            })
            .collect();
        // The holder is this process; the first in the queue is a, a process of its own.
        let (me, a) = (std::process::id(), helpers.0[0].id());
        let holder_said =
            format!("xtask: waiting for the machine: process {me}, `cargo xtask boot-matrix` in ");
        assert!(
            said.iter().all(|line| line.starts_with(&holder_said)),
            "{said:?}"
        );
        assert!(!said[0].contains("waiting ahead"), "{said:?}");
        assert!(
            said[1].contains(&format!("; 1 waiting ahead, the first process {a} in ")),
            "{said:?}"
        );
        assert!(
            said[2].contains(&format!("; 2 waiting ahead, the first process {a} in ")),
            "{said:?}"
        );
        drop(holder);
    }

    #[test]
    fn a_first_waiter_that_stopped_is_named_while_the_machine_stands_free() {
        let path = lock_file("stopped.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        start_waiter(&mut helpers, &path, "new", "a", &[]);
        let a = helpers.0[0].id();
        // a stopped (Ctrl-Z) at the head of the queue, and the machine let go: the limit this
        // design accepts, which the report must not blame on some other run.
        signal(a, "STOP");
        drop(holder);
        let out = start_waiter(&mut helpers, &path, "new", "b", &[]);
        let line = wait_for_line(
            &out,
            "xtask: waiting for the machine",
            Duration::from_secs(1),
        );
        assert!(
            line.starts_with(&format!(
                "xtask: waiting for the machine: no run has said that it holds it; 1 waiting \
                 ahead, the first process {a} in "
            )),
            "{line}"
        );
        // a killed, b goes on.
        kill(&mut helpers.0[0]);
        let order = turns_in_order(&path.with_extension("log"), 1, Duration::from_secs(5));
        assert_eq!(order, ["b"]);
    }

    #[test]
    fn debris_in_the_queue_is_swept_and_no_number_is_given_twice() {
        let path = lock_file("debris.lock");
        let dir = queue_dir(&path);
        std::fs::create_dir_all(&dir).unwrap();
        // A ticket whose process died, one half made, and a counter that is not a number.
        std::fs::write(dir.join("5"), "pid 1\n").unwrap();
        std::fs::write(dir.join(format!("{MAKING}1")), "").unwrap();
        std::fs::write(counter_path(&path), "not a number").unwrap();
        let (turn, said) = take_within(&path, "check", None);
        assert!(said.is_empty(), "a dead ticket was waited for: {said}");
        assert!(
            std::fs::read_dir(&dir).unwrap().next().is_none(),
            "debris was left"
        );
        assert_eq!(std::fs::read_to_string(counter_path(&path)).unwrap(), "7");
        drop(turn);
        // The counter is right again, and the next number comes after it.
        let ticket = ticket_within(&path);
        assert_eq!(ticket.number, 7);
        drop(ticket);
        // A file named by a number no ticket has is none, and a counter that is not text, or at
        // the largest number, counts as nothing.
        std::fs::write(dir.join((u64::MAX - 1).to_string()), "").unwrap();
        let largest = u64::MAX.to_string().into_bytes();
        for counter in [vec![0xff, 0xfe, b'9'], largest] {
            std::fs::write(counter_path(&path), counter).unwrap();
            let ticket = ticket_within(&path);
            assert_eq!(ticket.number, 0);
            drop(ticket);
            assert_eq!(std::fs::read_to_string(counter_path(&path)).unwrap(), "1");
        }
    }

    #[test]
    fn a_child_of_the_holder_runs_in_its_turn_and_any_other_waits() {
        let path = lock_file("children.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        // Another run queued, so that a child that queued too would wait behind it.
        let (queued, is_queued) = mpsc::channel();
        let other = {
            let path = path.clone();
            thread::spawn(move || {
                let turn = take_at(&path, "check", None, &mut Vec::new());
                queued.send(()).unwrap();
                turn
            })
        };
        let started = Instant::now();
        while live_tickets(&path) < 1 {
            assert!(started.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(10));
        }
        // A child of the holder: no wait, no ticket and no second lock.
        let me = std::process::id().to_string();
        let (done, finished) = mpsc::channel();
        {
            let path = path.clone();
            thread::spawn(move || {
                let mut said = Vec::new();
                let inside = take_at(&path, "boot-test", Some(&me), &mut said).unwrap();
                done.send((inside.file.is_none(), said)).unwrap();
            });
        }
        let (inside, said) = finished
            .recv_timeout(Duration::from_secs(5))
            .expect("a child of the holder waited for its turn");
        assert!(inside && said.is_empty());
        assert_eq!(live_tickets(&path), 1, "the child took a ticket");
        // Dropping the child's turn left the holder's lock alone.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        assert!(matches!(file.try_lock(), Err(TryLockError::WouldBlock)));
        drop(file);
        assert!(is_queued.try_recv().is_err());
        drop(holder);
        is_queued.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(other.join().unwrap().unwrap());
        // A variable that names another process, or nothing, waits like everyone else.
        for stale in ["1", "not a pid"] {
            let holder = take_within(&path, "boot-matrix", None).0;
            let (done, finished) = mpsc::channel();
            let waiter = {
                let path = path.clone();
                thread::spawn(move || {
                    let turn = take_at(&path, "boot-test", Some(stale), &mut Vec::new());
                    done.send(()).unwrap();
                    turn
                })
            };
            assert!(
                finished.recv_timeout(Duration::from_millis(500)).is_err(),
                "a child with {HELD}={stale} did not wait"
            );
            drop(holder);
            finished.recv_timeout(Duration::from_secs(5)).unwrap();
            let turn = waiter.join().unwrap().unwrap();
            assert!(turn.file.is_some(), "it took the lock itself");
        }
    }

    #[test]
    fn a_turn_is_passed_to_children_as_its_holders_process_id() {
        let path = lock_file("passed-on.lock");
        let _turn = take_within(&path, "boot-matrix", None).0;
        let mut command = Command::new("true");
        pass(&mut command);
        let passed: Vec<_> = command
            .get_envs()
            .filter(|(name, _)| *name == HELD)
            .filter_map(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
            .collect();
        assert_eq!(passed, [TURN_OF.get().unwrap().to_string()]);
    }

    #[test]
    fn exclusive_needs_a_command_and_gives_back_its_exit_code() {
        assert!(exclusive(&[]).is_err());
    }

    // ---------------------------------------------------------------- several processes

    #[test]
    fn the_lock_goes_with_the_process_however_it_ends() {
        let path = lock_file("goes-with-the-process.lock");
        let out = path.with_extension("hold.out");
        let mut helpers = Helpers::default();
        helpers.0.push(start_helper_process(
            &[
                (LOCK, path.display().to_string()),
                (MODE, "hold".to_string()),
            ],
            &out,
        ));
        wait_for_line(&out, "holding", Duration::from_secs(10));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        assert!(
            matches!(file.try_lock(), Err(TryLockError::WouldBlock)),
            "the child's lock was not held"
        );
        // Killed: no destructor runs, and the system still lets go of the lock.
        drop(helpers);
        let (_turn, said) = take_within(&path, "boot-test", None);
        assert!(said.is_empty(), "the dead process's lock was waited for");
    }

    #[test]
    fn waiters_in_several_processes_are_served_in_the_order_they_asked() {
        let path = lock_file("order.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        let labels = ["a", "b", "c", "d", "e", "f"];
        for label in labels {
            start_waiter(&mut helpers, &path, "new", label, &[(HOLD_MS, "30".into())]);
        }
        drop(holder);
        let order = turns_in_order(&path.with_extension("log"), 6, Duration::from_secs(15));
        assert_eq!(order, labels);
    }

    #[test]
    fn a_waiter_killed_or_interrupted_gives_up_its_place() {
        let path = lock_file("killed.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        for label in ["a", "b", "c", "d"] {
            start_waiter(&mut helpers, &path, "new", label, &[]);
        }
        assert_eq!(live_tickets(&path), 4);
        // b killed outright, c interrupted as Ctrl-C would.
        kill(&mut helpers.0[1]);
        signal(helpers.0[2].id(), "INT");
        wait_for_exit(&mut helpers.0[2]);
        drop(holder);
        let order = turns_in_order(&path.with_extension("log"), 2, Duration::from_secs(5));
        assert_eq!(order, ["a", "d"]);
        for child in &mut helpers.0 {
            wait_for_exit(child);
        }
        assert!(
            numbered(&queue_dir(&path)).unwrap().is_empty(),
            "a dead ticket was left in the queue"
        );
    }

    #[test]
    fn the_first_waiter_killed_while_it_tries_the_lock_gives_up_its_place() {
        let path = lock_file("first-killed.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        for label in ["a", "b"] {
            start_waiter(&mut helpers, &path, "new", label, &[]);
        }
        // a is first, so it is trying the lock every poll; b waits behind it.
        kill(&mut helpers.0[0]);
        drop(holder);
        let order = turns_in_order(&path.with_extension("log"), 1, Duration::from_secs(5));
        assert_eq!(order, ["b"]);
    }

    #[test]
    fn a_program_started_by_a_waiter_keeps_no_ticket_alive() {
        let path = lock_file("descriptors.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let out = path.with_extension("starts.out");
        let mut helpers = Helpers::default();
        helpers.0.push(start_helper_process(
            &[
                (LOCK, path.display().to_string()),
                (MODE, "starts".to_string()),
            ],
            &out,
        ));
        let line = wait_for_line(&out, "started ", Duration::from_secs(10));
        let program: u32 = line.trim_start_matches("started ").parse().unwrap();
        let waiting = live_tickets(&path);
        // The waiter killed, the program it started still running.
        drop(helpers);
        let alive = Command::new("kill")
            .args(["-0", &program.to_string()])
            .status()
            .unwrap()
            .success();
        let left = live_tickets(&path);
        // Killed before anything is judged, so that no failure leaves it running.
        signal(program, "KILL");
        assert_eq!(waiting, 1, "the waiter held no ticket");
        assert!(alive, "the program the waiter started was not running");
        assert_eq!(
            left, 0,
            "a program the waiter started kept its ticket alive"
        );
        drop(holder);
    }

    #[test]
    fn old_and_new_waiters_together_each_get_their_turn_one_at_a_time() {
        let path = lock_file("old-and-new.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        let hold = [(HOLD_MS, "30".to_string())];
        start_waiter(&mut helpers, &path, "old", "old", &hold);
        start_waiter(&mut helpers, &path, "new", "n1", &hold);
        start_waiter(&mut helpers, &path, "new", "n2", &hold);
        drop(holder);
        let order = turns_in_order(&path.with_extension("log"), 3, Duration::from_secs(5));
        let at = |label: &str| order.iter().position(|l| l == label).unwrap();
        assert!(at("n1") < at("n2"), "{order:?}");
    }

    #[test]
    fn an_old_waiter_is_not_shut_out_by_a_long_queue() {
        let path = lock_file("old-against-queue.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        // Each turn held longer than a poll, so that the next in the queue has looked at the lock
        // at least once before it is let go: a queue's first that blocked on the lock, rather
        // than polling it, would then win every release (control K4 of TASKS item 117's entry).
        let hold = [(HOLD_MS, (POLL.as_millis() + 100).to_string())];
        start_waiter(&mut helpers, &path, "old", "old", &hold);
        let news: Vec<String> = (0..20).map(|i| format!("n{i:02}")).collect();
        for label in &news {
            start_waiter(&mut helpers, &path, "new", label, &hold);
        }
        drop(holder);
        let order = turns_in_order(&path.with_extension("log"), 21, Duration::from_secs(30));
        let old = order.iter().position(|label| label == "old").unwrap();
        // Each release is close to an even race between the old waiter and the queue's first,
        // whose polls began at random moments. A turn lasts one and a half polls, so one release
        // leans a little on the last: losing all twenty by chance has a probability of about one
        // in 100,000 (a simulation in the review of TASKS item 117).
        assert!(
            old < 20,
            "the old waiter came last, behind 20 releases: {order:?}"
        );
        let new_order: Vec<&String> = order.iter().filter(|label| *label != "old").collect();
        assert!(new_order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    }

    #[test]
    fn the_queue_is_not_shut_out_by_an_old_waiter_that_asks_again_as_sessions_do() {
        let path = lock_file("queue-against-old.lock");
        let holder = take_within(&path, "boot-matrix", None).0;
        let mut helpers = Helpers::default();
        start_waiter(
            &mut helpers,
            &path,
            "old",
            "old",
            &[
                (HOLD_MS, "50".to_string()),
                (TURNS, "20".to_string()),
                (PAUSE_MS, SESSION_RETAKE_MS.to_string()),
            ],
        );
        start_waiter(&mut helpers, &path, "new", "new", &[]);
        drop(holder);
        let log = path.with_extension("log");
        let started = Instant::now();
        let order = loop {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            if text.lines().any(|line| line == "exit new") {
                break turns_in_order(&log, 1, Duration::ZERO);
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "the new waiter never had its turn: {text}"
            );
            thread::sleep(Duration::from_millis(20));
        };
        let before = order.iter().take_while(|label| *label != "new").count();
        assert!(
            before < 20,
            "the old waiter took all its 20 turns before the queue had one: {order:?}"
        );
    }
}
