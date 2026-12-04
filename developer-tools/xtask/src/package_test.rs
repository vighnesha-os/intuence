//! `cargo xtask package-test`: the package is built, unpacked as a tester's system unpacks it, and
//! started by its own start file, with nothing else of this repository (TASKS item 253, P3).
//!
//! **What must hold of a start.** The start file says that the system finished, with the result
//! the kernel's log has. The log is the one the boot tests ask of the alpha's kernel on this
//! machine ([`crate::alpha::scenario`], which `boot-alpha` boots), and the test disk was written
//! where the boot tests allow it alone. The five results of the network are in it, so they hold
//! with the guest cut off from this computer and the internet (owner item 460, its first
//! condition). While it runs, neither the start file nor QEMU has a network port of this computer
//! open. Afterwards every file of the package is as it was, and beside them are only the folder
//! `run` and the records.
//!
//! **And of the starts that must not work:** one beside another, one that a signal ends, one with
//! a changed file, and one whose changed kernel has its number in the manifest too, which the
//! loader refuses.
//!
//! **Another QEMU than the package is tested with** may show the kernel another machine. There the
//! log is held to less ([`needed`]): the kernel's own verdict, the network, the program's picture
//! and the last line.
//!
//! The start file is this repository's product and this is its test, as `boot-test` is the
//! kernel's: no tool of the build does its work through another one (ADR-0011 Amendment 4).
//!
//! **It shows no window.** A person does that, and the package's own look at the screen is
//! `boot-alpha`'s.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use alpha_package::contents::{LOG, LOG_BEFORE, RUN_FOLDER};
use alpha_package::launcher::TESTED;
use alpha_package::manifest;
use alpha_package::zip::Entry;

use crate::process_tree::{self, Running};
use crate::settings::Settings;
use crate::{
    Accel, BOOT_VERDICT, Completed, HALT_LINE, RTC_BASE_MARKER, Result, Scenario, alpha,
    check_kernel_log, disk, package, read_file, serial, serial_line, stack_window_lines,
    swap_marker, target_dir, turns, verdict_failed_beyond, verdict_so_far,
};

/// Where the package is unpacked: a name with what a careless script stumbles over.
const FOLDER: &str = "Für Tester, neu";

/// How the kernel's line about the time begins.
const WALL_CLOCK: &str = "origin-kernel: wall clock: ";

/// How the lines of the network's five results begin, in their order.
const NETWORK: [&str; 5] = [
    "origin-kernel: virtio-net: 52:54:00:aa:bb:cc, ",
    "origin-kernel: virtio-net TX: ",
    "origin-kernel: virtio-net ping: ",
    "origin-kernel: virtio-net TFTP: ",
    "origin-kernel: virtio-net initramfs: ",
];

/// The check that fails on every machine of QEMU's (decision item 154).
const QEMU_LACKS: &str = "speculation controls";

/// The looks at a start's network ports there must be at least, with QEMU running.
const LOOKS: usize = 3;

/// `cargo xtask package-test`.
pub(crate) fn run(settings: &Settings) -> Result {
    settings.refuse_machine("package-test")?;
    let package = package::build()?;
    let work = target_dir().join("package").join(FOLDER);
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    }
    fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    unpack(&package.path, &work)?;
    let tester = Tester {
        folder: work.join(&package.name),
        said: work.join("said.txt"),
        files: &package.files,
        settings,
    };
    tester.unchanged(&[])?;
    tester.run().map_err(|e| format!("package-test: {e}"))
}

/// Unpacks `zip` into `folder` with the system's own tool.
fn unpack(zip: &Path, folder: &Path) -> Result {
    let mut command = if cfg!(windows) {
        let quoted = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "''"));
        let mut powershell = Command::new("powershell");
        powershell.args(["-NoProfile", "-Command"]).arg(format!(
            "$ProgressPreference = 'SilentlyContinue'; \
             Expand-Archive -ErrorAction Stop -LiteralPath {} -DestinationPath {}",
            quoted(zip),
            quoted(folder)
        ));
        powershell
    } else if cfg!(target_os = "macos") {
        let mut ditto = Command::new("ditto");
        ditto.args(["-x", "-k"]).arg(zip).arg(folder);
        ditto
    } else {
        let mut unzip = Command::new("unzip");
        unzip.arg("-q").arg(zip).arg("-d").arg(folder);
        unzip
    };
    crate::run_step(&mut command)
}

/// The package as a tester has it, and what they do with it.
struct Tester<'a> {
    folder: PathBuf,
    /// Where the start file's own words go.
    said: PathBuf,
    /// The package's files, as they were put in.
    files: &'a [Entry],
    settings: &'a Settings,
}

impl Tester<'_> {
    fn run(&self) -> Result {
        let first = self.finishes(&[])?;
        if self.settings.accel == Accel::Kvm && first.accel != Accel::Kvm {
            return Err("KVM was asked for, and the start file took the software processor".into());
        }
        self.unchanged(&[LOG])?;
        let mut last = first.log;
        if first.accel == Accel::Kvm {
            if first.version == TESTED {
                last = self.finishes(&["--software"])?.log;
                self.unchanged(&[LOG, LOG_BEFORE])?;
            } else {
                // Older ones have no x2APIC there, which the kernel needs.
                println!(
                    "xtask: package-test: not run: QEMU {} with its software processor",
                    first.version
                );
            }
        }
        self.is_stopped(&last)?;
        self.unchanged(&[LOG, LOG_BEFORE])?;
        self.refuses_a_changed_file()?;
        println!(
            "xtask: package-test passed: the package was unpacked and started by its own start file, with QEMU {}; it finished with the kernel's result; no network port was open on this computer; its files are as they were; a second start beside the first was refused, a signal left no QEMU behind, and a changed kernel was refused twice, by the start file and by the loader",
            first.version
        );
        Ok(())
    }

    /// The command that a person types in the package's folder.
    fn typed(&self) -> (Command, &'static str) {
        let (mut command, shown) = if cfg!(windows) {
            (Command::new(self.folder.join("start.cmd")), "start.cmd")
        } else {
            let mut sh = Command::new("sh");
            sh.arg("start.sh");
            (sh, "sh start.sh")
        };
        command.current_dir(&self.folder);
        (command, shown)
    }

    /// Starts the package, with no window.
    fn start(&self, options: &[&str]) -> Result<Start> {
        // Never an earlier start's record.
        let record = self.folder.join(LOG);
        let words = File::create(&self.said).map_err(|e| format!("the start's words: {e}"))?;
        let errors = words
            .try_clone()
            .map_err(|e| format!("the start's words: {e}"))?;
        // What START-HERE.txt tells a person to do. A double-click starts elsewhere than in the
        // package's folder.
        let (mut command, shown) = if cfg!(target_os = "macos") {
            (
                Command::new(self.folder.join("start.command")),
                "start.command",
            )
        } else {
            self.typed()
        };
        let child = command
            .arg("--headless")
            .args(options)
            .stdin(Stdio::null())
            .stdout(words)
            .stderr(errors)
            .spawn()
            .map_err(|e| format!("cannot start the package: {e}"))?;
        Ok(Start {
            pid: child.id(),
            running: Some(Running::new(child, shown)),
            over: None,
            said: self.said.clone(),
            record,
            began: Instant::now(),
            since: turns::now(),
            until: self.settings.boot_timeout(),
        })
    }

    /// One start that must finish, judged as the file's description says.
    fn finishes(&self, options: &[&str]) -> Result<Finished> {
        println!(
            "xtask: package-test: starting the package{}{}",
            if options.is_empty() { "" } else { " with " },
            options.join(" ")
        );
        let mut start = self.start(options)?;
        let mut looks = 0;
        let ended = loop {
            if let Some(status) = start.ended()? {
                break status;
            }
            let judged = start.look().and_then(|qemu| {
                looks += usize::from(qemu);
                match self.judge(&start)? {
                    Some((_, Some(Err(e)))) => Err(e),
                    _ => start.in_time(),
                }
            });
            if let Err(e) = judged {
                return Err(start.failed(e));
            }
            thread::sleep(Duration::from_secs(1));
        };
        let whole = self.whole(&start, ended).and_then(|finished| {
            if looks < LOOKS {
                return Err(format!(
                    "QEMU's network ports were looked at {looks} times, and not {LOOKS}"
                ));
            }
            Ok(finished)
        });
        match whole {
            Ok(finished) => {
                println!(
                    "xtask: package-test: it finished in {:.1} s, with QEMU {} and {}; no network port of this computer was open at any of {looks} looks; the network's results:",
                    start.began.elapsed().as_secs_f64(),
                    finished.version,
                    match finished.accel {
                        Accel::Tcg => "its software processor",
                        Accel::Kvm => "this computer's processor, through KVM",
                    }
                );
                for line in NETWORK
                    .iter()
                    .filter_map(|begins| line(&finished.log, begins))
                {
                    println!("  | {line}");
                }
                Ok(finished)
            }
            Err(e) => Err(start.failed(e)),
        }
    }

    /// What `start` has come to, once the start file has said which QEMU and processor it took.
    fn judge(&self, start: &Start) -> Result<Option<(Chosen, Option<Result>)>> {
        let Some(chosen) = chosen(&start.words()) else {
            return Ok(None);
        };
        let text = start.log();
        let scenario = self.scenario(&chosen);
        let complete = text
            .get(..text.rfind('\n').map_or(0, |i| i + 1))
            .unwrap_or("");
        let markers: Vec<&str> = scenario.markers.iter().map(String::as_str).collect();
        let judged = chosen.accel.judged(complete);
        let verdict = verdict_so_far(&judged, &text, &scenario.failures, &markers);
        Ok(Some((chosen, verdict)))
    }

    /// The boot that a start with `chosen` must be.
    fn scenario(&self, chosen: &Chosen) -> Scenario {
        let mut scenario = alpha::scenario(&self.machine(chosen));
        // The machine has this computer's clock, which `right_time` reads.
        swap_marker(
            &mut scenario,
            &format!("{WALL_CLOCK}{RTC_BASE_MARKER}"),
            WALL_CLOCK.into(),
        );
        if chosen.version != TESTED {
            scenario.markers.retain(|marker| needed(marker));
        }
        scenario
    }

    fn machine(&self, chosen: &Chosen) -> Settings {
        Settings {
            accel: chosen.accel,
            ..self.settings.clone()
        }
        .of_the_package()
    }

    /// A start that has ended by itself, judged whole.
    fn whole(&self, start: &Start, status: ExitStatus) -> Result<Finished> {
        let words = start.words();
        if !status.success() {
            return Err(format!("the start file ended with {status}"));
        }
        let (chosen, verdict) = self
            .judge(start)?
            .ok_or("the start file did not say which QEMU and processor it took")?;
        let log = start.log();
        let scenario = self.scenario(&chosen);
        verdict.unwrap_or_else(|| {
            let markers: Vec<&str> = scenario.markers.iter().map(String::as_str).collect();
            let missing = serial::first_missing(&log, &markers).unwrap_or("(none)");
            Err(format!("first missing marker {missing:?}"))
        })?;
        if let Some(line) = stack_window_lines(&log).first() {
            return Err(format!(
                "the log names an address of a kernel stack: {line:?}"
            ));
        }
        if let Some(line) = serial_line(&log) {
            return Err(format!(
                "a kernel line holds the disk's serial number: {line:?}"
            ));
        }
        let failed = verdict_failed_beyond(&log, &[QEMU_LACKS])?;
        if !failed.is_empty() {
            return Err(format!("these checks failed: {}", failed.join(", ")));
        }
        if chosen.version == TESTED {
            let done = Completed {
                serial: log.clone(),
                screen: None,
                pictures: Vec::new(),
                com1: None,
                exited: false,
                quiet_before_exit: None,
            };
            check_kernel_log(&done, &self.machine(&chosen))?;
        } else {
            println!(
                "xtask: package-test: QEMU {} is not {TESTED}, so the kernel's log was held to its verdict, the network's results, the program's picture and the last line alone",
                chosen.version
            );
        }
        right_time(&log, start.since, turns::now())?;
        let after = read_file(&self.folder.join(RUN_FOLDER).join("test-disk.img"))?;
        disk::check_writes(disk::Variant::Marked, &after, true)?;
        // What the person is told is what the kernel said.
        let result = line(&log, BOOT_VERDICT)
            .and_then(|l| l.strip_prefix(BOOT_VERDICT))
            .ok_or("the log has no verdict")?
            .replace(" proofs ", " checks ");
        let told = format!(" started, checked itself and finished. Its result:\n  {result}\n");
        if !words.contains(&told) {
            return Err(format!("the start file did not say {told:?}"));
        }
        Ok(Finished {
            log,
            accel: chosen.accel,
            version: chosen.version,
        })
    }

    /// A start that is running: another beside it is refused and leaves it alone, the record
    /// before it is kept, and a signal ends both the start file and QEMU.
    fn is_stopped(&self, before: &str) -> Result {
        let mut start = self.start(&[])?;
        let stopped = self.stops(&mut start, before);
        stopped.map_err(|e| start.failed(e))
    }

    fn stops(&self, start: &mut Start, before: &str) -> Result {
        start.says("origin-boot: ")?;
        if serial::clean(&read_file(&self.folder.join(LOG_BEFORE))?) != before {
            return Err(format!(
                "{LOG_BEFORE} is not the record of the start before"
            ));
        }
        let beneath = process_tree::beneath(start.pid)?;
        let (mut second, _) = self.typed();
        let second = second
            .arg("--headless")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot start the package again: {e}"))?;
        let said = String::from_utf8_lossy(&second.stdout);
        if second.status.code() != Some(1) || !said.contains("It is already running") {
            return Err(format!(
                "a second start was not refused: {}: {said}",
                second.status
            ));
        }
        if start.ended()?.is_some() || commands(&beneath)?.iter().all(|c| !is_qemu(c)) {
            return Err("the second start ended the first".into());
        }
        start.stop()?;
        if cfg!(windows) {
            println!(
                "xtask: package-test: a second start beside a running one was refused; not run: ending a start, since Windows sends a batch file no signal"
            );
            return Ok(());
        }
        if !start.words().contains("\nStopped.\n") {
            return Err("the start file did not say that it was stopped".into());
        }
        if let Some(left) = commands(&beneath)?.iter().find(|c| is_qemu(c)) {
            return Err(format!(
                "a signal to the start file left this running: {left}"
            ));
        }
        println!(
            "xtask: package-test: a second start beside a running one was refused, and a signal ended both the start file and QEMU"
        );
        Ok(())
    }

    /// The kernel with one byte changed: refused by the start file, and, once the manifest has the
    /// changed file's number, by the loader.
    fn refuses_a_changed_file(&self) -> Result {
        const KERNEL: &str = "boot/EFI/ORIGIN/KERNEL.ONBF";
        let path = self.folder.join(KERNEL);
        let mut kernel = read_file(&path)?;
        let number = manifest::sha256(&kernel);
        let middle = kernel.len() / 2;
        *kernel.get_mut(middle).ok_or("the kernel is empty")? ^= 1;
        fs::write(&path, &kernel).map_err(|e| format!("{}: {e}", path.display()))?;

        let mut start = self.start(&[])?;
        let refused = start.ends().and_then(|status| {
            let words = start.words();
            if status.code() == Some(1) && words.contains(KERNEL) && chosen(&words).is_none() {
                return Ok(());
            }
            Err(format!("a changed kernel was started: {status}"))
        });
        refused.map_err(|e| start.failed(e))?;

        let list = self.folder.join(manifest::NAME);
        let listed = String::from_utf8(read_file(&list)?).map_err(|e| e.to_string())?;
        if listed.matches(&number).count() != 1 {
            return Err(format!("{} does not have the kernel once", manifest::NAME));
        }
        let listed = listed.replace(&number, &manifest::sha256(&kernel));
        fs::write(&list, listed).map_err(|e| format!("{}: {e}", list.display()))?;
        let mut start = self.start(&[])?;
        let refused = start
            .says("origin-boot: kernel rejected")
            .and_then(|()| start.stop())
            .and_then(|()| {
                let judged = self.judge(&start)?.and_then(|(_, verdict)| verdict);
                if start.words().contains("finished") || !matches!(judged, Some(Err(_))) {
                    return Err("a start whose kernel the loader refused counted as one".into());
                }
                Ok(())
            });
        refused.map_err(|e| start.failed(e))?;
        println!(
            "xtask: package-test: a kernel with one byte changed was refused by the start file, and by the loader once the manifest had its number"
        );
        Ok(())
    }

    /// Whether the package's files are as they were put in, with nothing beside them but the
    /// folder `run` and `records`.
    fn unchanged(&self, records: &[&str]) -> Result {
        let mut found = package::files_below(&self.folder)?;
        found.retain(|file| {
            !file.name.starts_with(&format!("{RUN_FOLDER}/"))
                && !records.contains(&file.name.as_str())
        });
        let mut names: Vec<&str> = self.files.iter().map(|file| file.name.as_str()).collect();
        names.sort_unstable();
        let shown: Vec<&str> = found.iter().map(|file| file.name.as_str()).collect();
        if shown != names {
            return Err(format!(
                "package-test: the folder has {shown:?}, and the package {names:?}"
            ));
        }
        for file in self.files {
            let path = self.folder.join(&file.name);
            if read_file(&path)? != file.bytes {
                return Err(format!("package-test: {} has changed", file.name));
            }
            if executable(&path)?.is_some_and(|may| may != file.executable) {
                return Err(format!(
                    "package-test: {} {} be executable",
                    file.name,
                    if file.executable { "must" } else { "must not" }
                ));
            }
        }
        Ok(())
    }
}

/// Whether everyone may run the file, where a file has that in its mode.
#[cfg(unix)]
fn executable(path: &Path) -> Result<Option<bool>> {
    use std::os::unix::fs::PermissionsExt as _;
    let found = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(found.permissions().mode() & 0o111 == 0o111))
}

/// Windows has no such mode.
#[cfg(not(unix))]
fn executable(_: &Path) -> Result<Option<bool>> {
    Ok(None)
}

/// A start of the package that was made.
struct Start {
    pid: u32,
    /// Until it has ended. Afterwards its number is no longer its own, and nothing may act on it.
    running: Option<Running>,
    over: Option<ExitStatus>,
    said: PathBuf,
    record: PathBuf,
    began: Instant,
    /// When, in seconds since 1970.
    since: u64,
    /// How long it may take.
    until: Duration,
}

impl Start {
    /// What the start file has said.
    fn words(&self) -> String {
        fs::read(&self.said).map_or_else(
            |_| String::new(),
            |bytes| String::from_utf8_lossy(&bytes).replace("\r\n", "\n"),
        )
    }

    /// The record, once this start has begun it.
    fn log(&self) -> String {
        // The start file moves the one before away before it says which processor it took.
        if chosen(&self.words()).is_none() {
            return String::new();
        }
        fs::read(&self.record).map_or_else(|_| String::new(), |bytes| serial::clean(&bytes))
    }

    fn in_time(&self) -> Result {
        if self.began.elapsed() < self.until {
            return Ok(());
        }
        Err(format!("it had not ended after {} s", self.until.as_secs()))
    }

    /// How it ended, if it has.
    fn ended(&mut self) -> Result<Option<ExitStatus>> {
        if let Some(running) = &mut self.running {
            self.over = running
                .child()
                .try_wait()
                .map_err(|e| format!("the start file: {e}"))?;
            if self.over.is_some()
                && let Some(running) = self.running.take()
            {
                drop(running.release());
            }
        }
        Ok(self.over)
    }

    /// Waits for its end.
    fn ends(&mut self) -> Result<ExitStatus> {
        loop {
            if let Some(status) = self.ended()? {
                return Ok(status);
            }
            self.in_time()?;
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Waits for `text` in the record.
    fn says(&mut self, text: &str) -> Result {
        while !self.log().contains(text) {
            if let Some(status) = self.ended()? {
                return Err(format!(
                    "it ended with {status} before the log had {text:?}"
                ));
            }
            self.in_time()?;
            thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    /// Ends it as a person does with `kill`, and waits for that. On Windows it is ended with all
    /// beneath it, as by its console's window.
    fn stop(&mut self) -> Result {
        if cfg!(windows) {
            let running = self.running.take().ok_or("it has ended by itself")?;
            return process_tree::stop(&mut running.release()).map(drop);
        }
        crate::run_step(Command::new("kill").arg("-TERM").arg(self.pid.to_string()))?;
        match self.ends()?.code() {
            Some(130) => Ok(()),
            _ => Err("the start file did not end as one that was stopped".into()),
        }
    }

    /// Whether QEMU is running. Fails if it or the start file has a network port of this computer
    /// open.
    fn look(&self) -> Result<bool> {
        let mut pids = process_tree::beneath(self.pid)?;
        let qemu = commands(&pids)?.iter().any(|command| is_qemu(command));
        pids.push(self.pid);
        let open = open_ports(&pids)?;
        if open.is_empty() {
            return Ok(qemu);
        }
        Err(format!(
            "network ports are open on this computer: {}",
            open.join("; ")
        ))
    }

    /// `error`, with all that was said printed before it. The start itself ends with this value.
    fn failed(&self, error: String) -> String {
        let qemu = self.record.with_file_name(RUN_FOLDER).join("qemu-said.txt");
        eprintln!(
            "--- the start file ---\n{}\n--- the record ---\n{}\n--- QEMU ---\n{}",
            self.words(),
            self.log(),
            fs::read_to_string(qemu).unwrap_or_default()
        );
        error
    }
}

/// What the start file took, by its own words.
struct Chosen {
    version: String,
    accel: Accel,
}

/// A start that finished.
struct Finished {
    log: String,
    accel: Accel,
    version: String,
}

/// What the start file says it took, once it has said both.
fn chosen(words: &str) -> Option<Chosen> {
    let version = line(words, "QEMU: ")?.strip_prefix("QEMU: ")?;
    let accel = match line(words, "Processor: ")? {
        "Processor: this computer's own, through KVM." => Accel::Kvm,
        _ => Accel::Tcg,
    };
    Some(Chosen {
        version: version.split(". ").next()?.into(),
        accel,
    })
}

/// The first line of `text` that begins so.
fn line<'a>(text: &'a str, begins: &str) -> Option<&'a str> {
    text.lines().find(|line| line.starts_with(begins))
}

/// Whether a QEMU that the package is not tested with is held to `marker` too.
fn needed(marker: &str) -> bool {
    marker.starts_with("origin-boot: kernel signature verified: ")
        || NETWORK
            .iter()
            .any(|begins| marker.starts_with(begins.trim_end()))
        || marker.starts_with("origin-kernel: alpha: ")
        || marker == BOOT_VERDICT
        || marker == HALT_LINE
}

/// The kernel read the time of this computer: it is between the two, with some seconds' room for a
/// clock that was read at its edge.
fn right_time(log: &str, since: u64, until: u64) -> Result {
    const ROOM: u64 = 3;
    let said = line(log, WALL_CLOCK).ok_or("the log has no time")?;
    let time = said
        .split_once("(Unix time ")
        .and_then(|(_, rest)| rest.split('.').next()?.parse::<u64>().ok())
        .ok_or_else(|| format!("the time cannot be read: {said:?}"))?;
    if (since.saturating_sub(ROOM)..=until + ROOM).contains(&time) {
        return Ok(());
    }
    Err(format!(
        "the kernel read {} while it was between {} and {}",
        turns::utc(time),
        turns::utc(since),
        turns::utc(until)
    ))
}

/// The command lines of those of `pids` that are still there.
fn commands(pids: &[u32]) -> Result<Vec<String>> {
    if pids.is_empty() {
        return Ok(Vec::new());
    }
    if cfg!(windows) {
        let output = Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .output()
            .map_err(|e| format!("cannot run `tasklist`: {e}"))?;
        return Ok(listed(&String::from_utf8_lossy(&output.stdout), pids));
    }
    let output = Command::new("ps")
        .args(["-o", "args=", "-p", &joined(pids)])
        .output()
        .map_err(|e| format!("cannot run `ps`: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.lines().map(String::from).collect())
}

/// The lines of `tasklist`'s list that are for `pids`: its second column has the number.
fn listed(list: &str, pids: &[u32]) -> Vec<String> {
    let ours = |line: &&str| {
        let number = line.split("\",\"").nth(1).and_then(|pid| pid.parse().ok());
        number.is_some_and(|pid: u32| pids.contains(&pid))
    };
    list.lines().filter(ours).map(String::from).collect()
}

fn is_qemu(command: &str) -> bool {
    command.contains("qemu-system-x86_64")
}

fn joined(pids: &[u32]) -> String {
    let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
    pids.join(",")
}

/// The internet sockets that `pids` have open on this computer, by the system's own list.
fn open_ports(pids: &[u32]) -> Result<Vec<String>> {
    if cfg!(target_os = "linux") {
        return linux_ports(pids);
    }
    if cfg!(windows) {
        let output = Command::new("netstat")
            .arg("-ano")
            .output()
            .map_err(|e| format!("cannot run `netstat`: {e}"))?;
        if !output.status.success() {
            return Err(format!("`netstat` failed ({})", output.status));
        }
        return Ok(windows_ports(
            &String::from_utf8_lossy(&output.stdout),
            pids,
        ));
    }
    let output = Command::new("lsof")
        .args(["-nP", "-a", "-i", "-p", &joined(pids)])
        .output()
        .map_err(|e| format!("cannot run `lsof`: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    // It ends with 1 when it lists nothing, and the first line has the columns' names.
    Ok(text.lines().skip(1).map(String::from).collect())
}

/// The lines of `netstat -ano` that are for `pids`: the last column has the number.
fn windows_ports(list: &str, pids: &[u32]) -> Vec<String> {
    let ours = |line: &&str| {
        let mut columns = line.split_whitespace();
        let socket = columns
            .next()
            .is_some_and(|kind| matches!(kind, "TCP" | "UDP"));
        let number = columns.next_back().and_then(|pid| pid.parse().ok());
        socket && number.is_some_and(|pid: u32| pids.contains(&pid))
    };
    list.lines()
        .filter(ours)
        .map(|line| line.trim().into())
        .collect()
}

/// [`open_ports`] on Linux, from each process's open files and its network's lists.
fn linux_ports(pids: &[u32]) -> Result<Vec<String>> {
    let mut open = Vec::new();
    for pid in pids {
        let process = Path::new("/proc").join(pid.to_string());
        // A process that has ended meanwhile has nothing open.
        let Ok(files) = fs::read_dir(process.join("fd")) else {
            continue;
        };
        let sockets: Vec<String> = files
            .flatten()
            .filter_map(|file| fs::read_link(file.path()).ok())
            .filter_map(|link| {
                let link = link.to_str()?;
                let number = link.strip_prefix("socket:[")?.strip_suffix(']')?;
                Some(number.to_string())
            })
            .collect();
        for kind in ["tcp", "tcp6", "udp", "udp6", "raw", "raw6"] {
            let list = process.join("net").join(kind);
            let text = match fs::read_to_string(&list) {
                Ok(text) => text,
                // No IPv6, or a process that has ended.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("{}: {e}", list.display())),
            };
            let held = |line: &&str| {
                let number = line.split_whitespace().nth(9);
                number.is_some_and(|number| sockets.iter().any(|socket| socket == number))
            };
            open.extend(
                text.lines()
                    .skip(1)
                    .filter(held)
                    .map(|line| format!("process {pid}, {kind}: {}", line.trim())),
            );
        }
    }
    Ok(open)
}

/// What the package's machine changes in the boot tests' markers: its boot partition is a virtio
/// disk, one PCI function more than the SATA disk that hangs on the chipset's own controller.
pub(crate) fn machine_markers(scenario: &mut Scenario) {
    for (old, new) in [
        (
            "origin-kernel: PCIe: bus mastering: the firmware left it on for 7 of 7 functions (",
            "origin-kernel: PCIe: bus mastering: the firmware left it on for 8 of 8 functions (",
        ),
        (
            "origin-kernel: PCIe: bus mastering: 1 of 7 functions have a PCI Express capability; Transactions Pending clear on 1 of them after waiting ",
            "origin-kernel: PCIe: bus mastering: 1 of 8 functions have a PCI Express capability; Transactions Pending clear on 1 of them after waiting ",
        ),
        (
            "origin-kernel: IOMMU: unit 0 at 0xfed90000 (segment 0, 4 KiB of registers): 7 PCI scope(s), I/O APIC 0 (source ID 0xff00)",
            "origin-kernel: IOMMU: unit 0 at 0xfed90000 (segment 0, 4 KiB of registers): 8 PCI scope(s), I/O APIC 0 (source ID 0xff00)",
        ),
        (
            "origin-kernel: PCIe: bus mastering: off on all 7 functions before any driver attached: true",
            "origin-kernel: PCIe: bus mastering: off on all 8 functions before any driver attached: true",
        ),
        (
            "origin-kernel: PCIe: bus mastering: on for exactly the 2 attached function(s) (00:02.0 domain 1, 00:03.0 domain 2) and the 0 bridge(s) above them, off on the other 5; IOMMU translating true; consistent true",
            "origin-kernel: PCIe: bus mastering: on for exactly the 2 attached function(s) (00:02.0 domain 1, 00:03.0 domain 2) and the 0 bridge(s) above them, off on the other 6; IOMMU translating true; consistent true",
        ),
        (
            "bus/pci/count=7, block/nvme0/size_mib=16; read back pci count Some(7)",
            "bus/pci/count=8, block/nvme0/size_mib=16; read back pci count Some(8)",
        ),
    ] {
        swap_marker(scenario, old, new.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, UdpSocket};

    fn package(accel: Accel) -> Scenario {
        let base = Settings {
            accel,
            ..Settings::default()
        };
        alpha::scenario(&base.of_the_package())
    }

    #[test]
    fn every_marker_the_package_s_machine_changes_is_there() {
        for accel in [Accel::Tcg, Accel::Kvm] {
            let markers = package(accel).markers;
            let missing = |m: &&String| m.starts_with("xtask: ");
            assert_eq!(markers.iter().find(missing), None);
            let seven = |m: &&String| m.contains("7 functions") || m.contains("count=7");
            assert_eq!(markers.iter().find(seven), None);
        }
    }

    /// By the form of both lists on Windows 11, since no host of these tests has them.
    #[test]
    fn windows_lists_are_read_by_their_processes_numbers() {
        let tasks = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\r\n\
            \"qemu-system-x86_64.exe\",\"4312\",\"Console\",\"1\",\"612,004 K\"\r\n\
            \"cmd.exe\",\"431\",\"Console\",\"1\",\"4,312 K\"\r\n";
        let found = listed(tasks, &[4312, 99]);
        assert_eq!(found.len(), 1);
        assert!(is_qemu(&found[0]));
        assert_eq!(listed("INFO: No tasks are running.\r\n", &[4312]), [""; 0]);

        let ports = "\r\nActive Connections\r\n\r\n  Proto  Local Address  Foreign Address  State  PID\r\n\
            \x20 TCP    127.0.0.1:5900         0.0.0.0:0              LISTENING       4312\r\n\
            \x20 TCP    127.0.0.1:4312         0.0.0.0:0              LISTENING       8\r\n\
            \x20 UDP    [::]:69                *:*                                    4312\r\n";
        assert_eq!(
            windows_ports(ports, &[4312]),
            [
                "TCP    127.0.0.1:5900         0.0.0.0:0              LISTENING       4312",
                "UDP    [::]:69                *:*                                    4312"
            ]
        );
        assert_eq!(windows_ports(ports, &[99]), [""; 0]);
    }

    /// A QEMU that the package is not tested with is held to the same order of fewer lines.
    #[test]
    fn another_qemu_is_held_to_the_network_the_picture_and_the_verdict() {
        for accel in [Accel::Tcg, Accel::Kvm] {
            let mut markers = package(accel).markers;
            markers.retain(|marker| needed(marker));
            let begins: Vec<&str> = markers
                .iter()
                .map(|m| m.get(..38).unwrap_or(m.as_str()))
                .collect();
            assert_eq!(
                begins,
                [
                    "origin-boot: kernel signature verified",
                    "origin-kernel: virtio-net: 52:54:00:aa",
                    "origin-kernel: virtio-net TX: ",
                    "origin-kernel: virtio-net ping: 10.0.2",
                    "origin-kernel: virtio-net TFTP: initra",
                    "origin-kernel: virtio-net initramfs: t",
                    "origin-kernel: boot verdict: ",
                    "origin-kernel: alpha: the picture is o",
                    "origin-kernel: alpha: the picture: wor",
                    HALT_LINE.get(..38).unwrap(),
                ]
            );
        }
    }

    #[test]
    fn what_the_start_file_took_is_read_from_its_words() {
        let words = "Arnava OS\nQEMU: 11.1.3. Arnava OS was tested with 11.1.3.\n";
        assert!(chosen(words).is_none());
        let software = format!("{words}Processor: QEMU's software processor, which is slower.\n");
        let found = chosen(&software).unwrap();
        assert_eq!(
            (found.version.as_str(), found.accel),
            ("11.1.3", Accel::Tcg)
        );
        let own = format!("{words}Processor: this computer's own, through KVM.\n");
        assert_eq!(chosen(&own).unwrap().accel, Accel::Kvm);
    }

    /// The words [`chosen`] reads are the start file's.
    #[test]
    fn the_start_file_says_what_is_read() {
        let texts = alpha_package::launcher::Texts {
            name: "N".into(),
            version: "V".into(),
            limits: Vec::new(),
            verdict: "v".into(),
            last_line: "l".into(),
        };
        let files = alpha_package::launcher::write(&texts);
        let script = files.iter().find(|f| f.name == "start.sh").unwrap();
        let script = String::from_utf8_lossy(&script.bytes);
        for words in [
            "say \"QEMU: $version. N was tested with ",
            "say \"Processor: this computer's own, through KVM.\"",
            "say \"Processor: QEMU's software processor, ",
            "say \"\" \"N started, checked itself and finished. Its result:\" \"  $result\"",
            "\"\" \"Stopped.\"",
            "\"It is already running from this folder, ",
        ] {
            assert!(script.contains(words), "{words}");
        }
    }

    #[test]
    fn the_time_must_be_the_one_of_the_start() {
        let log = "origin-kernel: wall clock: 2026-12-04T00:00:05Z (Unix time 1796342405.007), from the CMOS RTC\n";
        assert_eq!(right_time(log, 1_796_342_400, 1_796_342_460), Ok(()));
        assert!(right_time(log, 1_796_342_409, 1_796_342_460).is_err());
        assert!(right_time(log, 1_796_342_300, 1_796_342_401).is_err());
        assert!(right_time("", 0, u64::MAX / 2).is_err());
    }

    /// The look at a start would see a port: this process's own, of each kind, while it is open.
    #[test]
    fn an_open_port_is_seen_and_a_closed_one_is_not() {
        let me = [std::process::id()];
        let tcp = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let udp = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        // As each system writes a port.
        let shown = |port: u16| {
            if cfg!(target_os = "linux") {
                format!(":{port:04X} ")
            } else {
                format!(":{port}")
            }
        };
        let ports = [
            shown(tcp.local_addr().unwrap().port()),
            shown(udp.local_addr().unwrap().port()),
        ];
        let seen = || {
            let open = open_ports(&me).unwrap();
            ports
                .each_ref()
                .map(|port| open.iter().any(|line| line.contains(port.as_str())))
        };
        assert_eq!(seen(), [true, true]);
        drop(tcp);
        assert_eq!(seen(), [false, true]);
        drop(udp);
        assert_eq!(seen(), [false, false]);
    }

    #[test]
    fn a_process_s_command_is_found_and_a_gone_one_is_not() {
        let mut sleeping = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = sleeping.id();
        let found = commands(&[pid]);
        let _ = sleeping.kill();
        let _ = sleeping.wait();
        assert!(
            found
                .unwrap()
                .iter()
                .any(|command| command.contains("sleep 30"))
        );
        assert_eq!(commands(&[pid]), Ok(Vec::new()));
        assert_eq!(commands(&[]), Ok(Vec::new()));
    }

    /// The start file takes a computer's own processor only if it has what the kernel needs.
    #[test]
    fn the_start_file_asks_for_what_the_kernel_refuses_to_start_without() {
        let none = framekernel::features::Features::default();
        let kernel: Vec<&str> = none.missing_baseline().collect();
        let script = alpha_package::launcher::PROCESSOR_NEEDS.map(|(kernel, _)| kernel);
        assert_eq!(kernel, script);
    }

    #[test]
    fn the_page_names_the_record_the_start_file_writes() {
        assert_eq!(framekernel::alpha_page::LOG_FILE, LOG);
    }
}
