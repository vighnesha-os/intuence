//! One start of the package, as a tester makes it: its own start file, with the stand-in first
//! in `PATH`, and the machine's screen read every quarter of a second through the monitor.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::letters::{Letters, Screen};
use crate::monitor::Monitor;
use crate::ppm::Image;
use crate::record::Record;
use crate::screens::{self, Kind};
use crate::shim::{self, Change, Settings};
use crate::system::{self, Started};
use crate::{Error, Result};

/// How often the screen is read.
const EVERY: Duration = Duration::from_millis(250);
/// How often it is read while a last page has not yet stood still: a headless start ends
/// within a second of the record's last line, and one reading after that line is enough.
const QUICKLY: Duration = Duration::from_millis(50);
/// How long a start that stays is watched once its record has its last line, if no last page
/// comes: the last page is up within a moment of that line.
const AFTER_LAST: Duration = Duration::from_secs(10);

/// How a start is made.
#[derive(Debug, Clone)]
pub struct Plan {
    /// The start file's options, such as `--headless`.
    pub options: Vec<String>,
    /// The stand-in's change.
    pub change: Change,
    /// The longest the start may take before its group is ended.
    pub limit: Duration,
    /// How long the last page is watched before a start that does not end by itself is ended.
    pub stay: Duration,
    /// Ends the start once page 1 has this many marks, or at once once it is up with `Some(0)`;
    /// for F2. Then the screen is no longer read.
    pub end_on_page_one: Option<(usize, Ending)>,
    /// Whether the stand-in is first in `PATH`. Without it the start file finds QEMU itself.
    pub stand_in: bool,
    /// The `PATH` the start file is given; by default this program's own.
    pub path: Option<String>,
    /// A macOS sandbox profile the start file runs under, which restricts only its own
    /// processes (B2, B7).
    pub sandbox: Option<String>,
    /// Whether the window's size is read once page 1 is up (D7).
    pub window: bool,
    /// Ends the start, as given, once page 1 has had no new mark for this long (E11).
    pub stall: Option<(Duration, Ending)>,
    /// Whether the stand-in has the real QEMU's firmware lists beside it (B2 without them).
    pub firmware: bool,
    /// Whether QEMU's window is kept off the screen (`-display none`), whatever the start
    /// file asked for.
    pub hidden: bool,
}

impl Plan {
    /// A start without a window, as `sh start.sh --headless` makes it.
    #[must_use]
    pub fn headless() -> Self {
        Self {
            options: vec!["--headless".to_owned()],
            change: Change::Nothing,
            limit: Duration::from_secs(240),
            stay: Duration::from_secs(2),
            end_on_page_one: None,
            stand_in: true,
            path: None,
            sandbox: None,
            window: false,
            stall: None,
            firmware: true,
            hidden: false,
        }
    }

    /// A start in QEMU's own window, as `sh start.sh` makes it.
    #[must_use]
    pub fn in_window() -> Self {
        Self {
            options: Vec::new(),
            window: true,
            ..Self::headless()
        }
    }

    /// A start in a window, as `sh start.sh` makes it, with QEMU's window kept off the
    /// screen. Unlike a headless start, which ends within a second of its last page, it
    /// stays on its last page until the tool ends it, so that page is read.
    #[must_use]
    pub fn off_screen() -> Self {
        Self {
            window: false,
            hidden: true,
            ..Self::in_window()
        }
    }
}

/// How a start is ended from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// QEMU is asked to quit through its monitor, as closing its window does.
    Quit,
    /// The start's process group gets SIGINT, as Control+C in its terminal sends.
    Interrupt,
}

/// What one start showed.
#[derive(Debug, Default)]
pub struct Seen {
    /// The package's folder.
    pub folder: PathBuf,
    /// How the start file ended; `None` if it was stopped at its limit.
    pub status: Option<ExitStatus>,
    /// Whether it was stopped at its limit.
    pub timed_out: bool,
    /// What the start file wrote to its terminal.
    pub terminal: String,
    /// The record.
    pub record: Record,
    /// QEMU's command line, as the stand-in recorded it.
    pub command_line: Vec<String>,
    /// QEMU's process number.
    pub qemu: Option<u32>,
    /// What stood on the screen before page 1, one line each.
    pub before: Vec<String>,
    /// From the start until page 1 was first read (C1).
    pub first_page: Option<Duration>,
    /// From the start until the last page was first read (C3).
    pub last_page: Option<Duration>,
    /// The longest stretch on page 1 without a new mark (C2).
    pub stretch: Option<Duration>,
    /// The longest that one picture stood unchanged between page 1 and the last page, from its
    /// first reading to the first that differed (C2). Before the test program's picture, the
    /// screen can stand in one colour for a time while that program holds the display.
    pub picture: Option<Duration>,
    /// What the screen showed from page 1's leaving to the last page, each change of picture
    /// once, with its time from page 1's leaving and the record's last line then (C2).
    pub between: Vec<String>,
    /// The first picture of each screen that `between` names before the last page (C2).
    pub between_images: Vec<Image>,
    /// Page 1 as last read before the picture or the last page (D1, D2).
    pub first: Option<Screen>,
    /// The last page as read once it stood still (D3): the same text in two readings in a row,
    /// or one reading taken after the record had its last line. QEMU's picture can be taken
    /// while the page is being drawn, with rows half there; until it stands still, this is
    /// the latest reading.
    pub last: Option<Screen>,
    /// Whether the last page stood still in a reading, as `last` says.
    pub last_settled: bool,
    /// The picture of page 1 that [`Seen::first`] was read from.
    pub first_image: Option<Image>,
    /// The picture of the last page that [`Seen::last`] was read from.
    pub last_image: Option<Image>,
    /// The screen as last read, whatever it held.
    pub final_screen: Option<Screen>,
    /// The width and height of the screen as last read, in pixels.
    pub screen_size: Option<(usize, usize)>,
    /// Whether the last page or the record changed while it was watched (D6).
    pub changed: Option<String>,
    /// How long the last page was watched.
    pub watched: Duration,
    /// Whether QEMU was still there once the start had ended (F1, F2).
    pub qemu_left: bool,
    /// QEMU's internet sockets while page 1 was up, from `lsof`, or why they were not listed (H1).
    pub sockets: Option<std::result::Result<Vec<String>, String>>,
    /// The window's size, or why it was not read (D7).
    pub window: Option<crate::window::Size>,
    /// What went wrong in the tool while it watched, if anything did.
    pub trouble: Vec<String>,
    /// The longest time between two readings of the screen: every time above is as fine as this.
    pub slowest: Duration,
}

/// The package, unpacked once for the starts that share a folder.
#[derive(Debug, Clone)]
pub struct Unpacked {
    /// The folder that holds the package's folder.
    pub top: PathBuf,
    /// The package's own folder: the one thing unpacked.
    pub folder: PathBuf,
}

/// Unpacks `zip` into `top`, which must be new, and finds the one folder in it.
pub fn unpack(zip: &Path, top: &Path) -> Result<Unpacked> {
    if top.exists() {
        return Err(Error(format!("{} is there already", top.display())));
    }
    let things = system::unpack(zip, top)?;
    match things.as_slice() {
        [folder] if folder.is_dir() => Ok(Unpacked {
            top: top.to_path_buf(),
            folder: folder.clone(),
        }),
        _ => Err(Error(format!(
            "the package unpacked into {} things, not one folder",
            things.len()
        ))),
    }
}

/// Starts the package in `folder` as `plan` says, with the stand-in pointing at `real`, and
/// watches it until it ends or is ended. What the start file writes to its terminal goes to
/// `terminal`.
pub fn start(
    folder: &Path,
    plan: &Plan,
    real: &Path,
    letters: &Letters,
    terminal: &Path,
) -> Result<Seen> {
    let temp = system::temporary("start")?;
    let result = watched(folder, plan, real, letters, &temp, terminal);
    let _ = std::fs::remove_dir_all(&temp);
    result
}

/// The state of one watch, between two readings of the screen.
#[derive(Debug, Default)]
struct Watch {
    marks_at: Option<(usize, Instant)>,
    page_one_left: Option<Instant>,
    /// The screen since page 1 left, as last read: its picture, whether it is a picture
    /// with hardly a letter, and since when it has stood unchanged.
    standing: Option<(Image, bool, Instant)>,
    last_text: Option<String>,
    record_size: Option<u64>,
}

fn watched(
    folder: &Path,
    plan: &Plan,
    real: &Path,
    letters: &Letters,
    temp: &Path,
    terminal: &Path,
) -> Result<Seen> {
    let settings = Settings {
        real: real.to_path_buf(),
        socket: temp.join("m.sock"),
        command_line: temp.join("command-line.txt"),
        pid: temp.join("qemu.pid"),
        change: plan.change.clone(),
        hidden: plan.hidden,
    };
    let bin = shim::install(temp, &settings, plan.firmware)?;
    let base = plan
        .path
        .clone()
        .unwrap_or_else(|| std::env::var("PATH").unwrap_or_default());
    let path = if plan.stand_in {
        format!("{}:{base}", bin.display())
    } else {
        base
    };
    let mut command = match &plan.sandbox {
        Some(profile) => {
            let mut c = Command::new("/usr/bin/sandbox-exec");
            c.arg("-p").arg(profile).arg("/bin/sh");
            c
        }
        None => Command::new("/bin/sh"),
    };
    let out = File::create(terminal)?;
    let err = out.try_clone()?;
    command
        .arg("start.sh")
        .args(&plan.options)
        .current_dir(folder)
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    let mut seen = Seen {
        folder: folder.to_path_buf(),
        ..Seen::default()
    };
    let mut started = Started::spawn(&mut command)?;
    let since = started.since;
    let mut monitor: Option<Monitor> = None;
    let mut watch = Watch::default();
    let mut ending: Option<Ending> = None;
    let mut last_reading: Option<Instant> = None;
    let mut finished_at: Option<Instant> = None;
    loop {
        if started.ended()?.is_some() {
            break;
        }
        let now = Instant::now();
        if now - since > plan.limit {
            seen.timed_out = true;
            break;
        }
        // Only once QEMU runs: until then the record in the folder may be the start before's,
        // which the start file moves aside just before it starts QEMU.
        if seen.last_page.is_none() && seen.qemu.is_some() {
            match finished_at {
                None if record_finished(folder) => finished_at = Some(now),
                Some(at) if now - at > AFTER_LAST => {
                    seen.trouble.push(format!(
                        "the record had its last line, and no last page came within {} s: the start was ended",
                        AFTER_LAST.as_secs()
                    ));
                    ending = Some(Ending::Quit);
                    break;
                }
                _ => {}
            }
        }
        if seen.qemu.is_none() {
            seen.qemu = std::fs::read_to_string(&settings.pid)
                .ok()
                .and_then(|t| t.trim().parse().ok());
        }
        if monitor.is_none() && settings.socket.exists() {
            monitor = Monitor::connect(&settings.socket).ok();
        }
        let Some(m) = monitor.as_mut() else {
            std::thread::sleep(EVERY);
            continue;
        };
        // Before the picture: a record that ends first means a screen that is drawn.
        let after_record = !seen.last_settled && seen.qemu.is_some() && record_finished(folder);
        let image = match m.screen(&temp.join("screen.ppm")) {
            Ok(image) => image,
            Err(e) => {
                monitor = None;
                // QEMU that has just ended takes its monitor with it: that is no trouble.
                if seen.qemu.is_some_and(system::alive) {
                    seen.trouble
                        .push(format!("the screen could not be read: {e}"));
                }
                std::thread::sleep(EVERY);
                continue;
            }
        };
        if let Some(before) = last_reading.replace(now) {
            seen.slowest = seen.slowest.max(now - before);
        }
        let reading = Reading {
            image,
            now,
            at: now - since,
            after_record,
        };
        if let Some(how) = look(&mut seen, &mut watch, plan, folder, letters, reading) {
            ending = Some(how);
            break;
        }
        let every = if seen.last_page.is_some() && !seen.last_settled {
            QUICKLY
        } else {
            EVERY
        };
        std::thread::sleep(every.saturating_sub(now.elapsed()));
    }
    // Ending from outside, as asked, or else at the limit.
    if started.ended()?.is_none() {
        match ending {
            Some(Ending::Quit) => {
                if let Some(m) = monitor.as_mut() {
                    let _ = m.ask("quit", Duration::from_secs(2));
                }
            }
            Some(Ending::Interrupt) => {
                let _ = started.signal("INT");
            }
            None => {}
        }
        seen.status = started.wait(Duration::from_secs(20))?;
        if seen.status.is_none() {
            seen.trouble
                .push("the start did not end when asked: its group was ended".to_owned());
            seen.status = started.end()?;
        }
    } else {
        seen.status = started.ended()?;
    }
    // A moment for QEMU to be gone, then whether it is.
    std::thread::sleep(Duration::from_millis(500));
    seen.qemu_left = seen.qemu.is_some_and(system::alive);
    if seen.qemu_left {
        // Its group is this tool's: end what is left of it, so nothing runs on.
        let _ = started.end();
    }
    seen.terminal = std::fs::read_to_string(terminal).unwrap_or_default();
    seen.record =
        Record::parse(&std::fs::read(folder.join("intuence-log.txt")).unwrap_or_default());
    seen.command_line = std::fs::read_to_string(&settings.command_line)
        .map(|t| t.lines().map(str::to_owned).collect())
        .unwrap_or_default();
    Ok(seen)
}

/// One picture of the screen, and when it was taken.
#[derive(Debug)]
struct Reading {
    image: Image,
    now: Instant,
    at: Duration,
    /// Whether the record had its last line before the picture was taken. The kernel writes
    /// that line only after it has drawn the last page, and draws nothing after it
    /// (`framekernel/src/kernel.rs`, after `alpha::finished`), so such a picture is the
    /// screen as it stays.
    after_record: bool,
}

/// Reads one picture of the screen into `seen`. Gives how to end the start, if `plan` says that
/// it must end now.
fn look(
    seen: &mut Seen,
    watch: &mut Watch,
    plan: &Plan,
    folder: &Path,
    letters: &Letters,
    reading: Reading,
) -> Option<Ending> {
    let Reading {
        image,
        now,
        at,
        after_record,
    } = reading;
    let screen = letters.read(&image);
    seen.screen_size = Some((image.width, image.height));
    seen.final_screen = Some(screen.clone());
    let longer = |seen: &mut Seen, stretch: Duration| {
        if seen.stretch.is_none_or(|s| stretch > s) {
            seen.stretch = Some(stretch);
        }
    };
    match screens::kind(&screen.rows) {
        Kind::First => {
            seen.first_page.get_or_insert(at);
            let marks = count_marks(&screen);
            let mut stalled = None;
            match watch.marks_at {
                Some((count, when)) if count == marks => {
                    longer(seen, now - when);
                    if let Some((after, how)) = plan.stall
                        && now - when >= after
                    {
                        stalled = Some(how);
                    }
                }
                _ => watch.marks_at = Some((marks, now)),
            }
            if seen.sockets.is_none()
                && let Some(pid) = seen.qemu
            {
                seen.sockets = Some(crate::host_checks::sockets(pid));
            }
            if plan.window
                && seen.window.is_none()
                && let Some(pid) = seen.qemu
            {
                seen.window = Some(crate::window::size(pid));
            }
            seen.first = Some(screen);
            seen.first_image = Some(image);
            if stalled.is_some() {
                return stalled;
            }
            if let Some((at_marks, how)) = plan.end_on_page_one
                && marks >= at_marks
            {
                return Some(how);
            }
        }
        Kind::Last => {
            let first_time = seen.last_page.is_none();
            if first_time && let Some(left) = watch.page_one_left {
                seen.between.push(format!(
                    "the last page from {:.1} s",
                    (now - left).as_secs_f64()
                ));
            }
            seen.last_page.get_or_insert(at);
            stood(seen, watch, now);
            let text = screen.text();
            let size = std::fs::metadata(folder.join("intuence-log.txt"))
                .map(|m| m.len())
                .ok();
            let on_it = at - seen.last_page.unwrap_or(at);
            if !seen.last_settled {
                let same = !first_time && watch.last_text.as_ref() == Some(&text);
                if !same {
                    seen.last = Some(screen);
                    seen.last_image = Some(image);
                    watch.last_text = Some(text);
                }
                watch.record_size = size;
                // The same twice in a row, or read after the record ended: the page has been
                // drawn, and from here it is watched for a change.
                seen.last_settled = same || after_record;
            } else if seen.changed.is_none() {
                if watch.last_text.as_ref() != Some(&text) {
                    seen.changed = Some(format!(
                        "the last page changed after {:.1} s on it",
                        on_it.as_secs_f64()
                    ));
                } else if size != watch.record_size {
                    seen.changed = Some(format!(
                        "the record grew after {:.1} s on the last page",
                        on_it.as_secs_f64()
                    ));
                }
            }
            seen.watched = on_it;
            if seen.watched >= plan.stay {
                if !seen.last_settled && seen.changed.is_none() {
                    seen.changed = Some(format!(
                        "the last page never read the same twice in a row in {:.1} s",
                        on_it.as_secs_f64()
                    ));
                }
                return Some(Ending::Quit);
            }
        }
        Kind::Other => {
            if seen.first_page.is_none() {
                if seen.before.len() < 6 {
                    let what = describe(&screen);
                    if seen.before.last() != Some(&what) {
                        seen.before.push(what);
                    }
                }
            } else if seen.last_page.is_none() {
                if watch.page_one_left.is_none() {
                    watch.page_one_left = Some(now);
                    // The stretch on page 1 ends where page 1 leaves.
                    if let Some((_, when)) = watch.marks_at {
                        longer(seen, now - when);
                    }
                }
                // A picture stands from its first reading to the first that differs, so a
                // display check's frame just before it is not counted with it.
                if watch
                    .standing
                    .as_ref()
                    .is_none_or(|(shown, _, _)| *shown != image)
                {
                    stood(seen, watch, now);
                    if seen.between.len() < 8 {
                        let from = now - watch.page_one_left.unwrap_or(now);
                        seen.between.push(format!(
                            "{} from {:.1} s, the record's last line then {:?}",
                            describe(&screen),
                            from.as_secs_f64(),
                            last_line(folder)
                        ));
                        seen.between_images.push(image.clone());
                    }
                    watch.standing = Some((image, is_picture(&screen), now));
                }
            }
        }
    }
    None
}

/// Ends the stretch that the screen has stood unchanged since page 1 left. A picture's
/// stretch counts toward the longest that a picture stood (C2).
fn stood(seen: &mut Seen, watch: &mut Watch, now: Instant) {
    if let Some((_, true, from)) = watch.standing.take() {
        let stretch = now - from;
        if seen.picture.is_none_or(|p| stretch > p) {
            seen.picture = Some(stretch);
        }
    }
}

/// Whether `screen` is a picture: something on it, and hardly a letter that reads.
fn is_picture(screen: &Screen) -> bool {
    screen.rows.iter().any(|r| !r.trim().is_empty()) && screen.letters() < 8
}

/// The record's last line so far, without the kernel's prefix, cut to 60 characters.
fn last_line(folder: &Path) -> String {
    let text = std::fs::read_to_string(folder.join("intuence-log.txt")).unwrap_or_default();
    let line = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    let line = line.trim().trim_start_matches("intuence-kernel: ");
    line.chars().take(60).collect()
}

/// Whether the record in `folder` has the last line of a boot that finished.
fn record_finished(folder: &Path) -> bool {
    let last = crate::record::LAST.as_bytes();
    std::fs::read(folder.join("intuence-log.txt"))
        .is_ok_and(|bytes| bytes.windows(last.len()).any(|w| w == last))
}

/// The marks on page 1's progress rows.
fn count_marks(screen: &Screen) -> usize {
    screen
        .rows
        .iter()
        .filter(|row| {
            row.starts_with("  ") && row.chars().nth(2).is_some_and(|c| ('1'..='6').contains(&c))
        })
        .map(|row| {
            // The longest name, "5 Disk and network", ends at column 20; the marks begin after
            // the spaces that follow it.
            row.chars()
                .skip(20)
                .skip_while(|c| *c == ' ')
                .take_while(|c| matches!(c, '.' | 'X' | '?'))
                .count()
        })
        .sum()
}

/// What a screen that is no page shows, in a few words.
fn describe(screen: &Screen) -> String {
    let rows: Vec<&String> = screen
        .rows
        .iter()
        .filter(|r| !r.trim().is_empty())
        .collect();
    match rows.first() {
        None => "an empty screen".to_owned(),
        Some(_) if is_picture(screen) => "a picture with no text the letters read".to_owned(),
        Some(first) => {
            let words: String = first.trim().chars().take(48).collect();
            format!("{} rows of text, the first beginning {words:?}", rows.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_counted_on_the_progress_rows_alone() {
        let rows = [
            "  Intuence Operating System 0.1.0-dev, build 0",
            "  1 Memory             .....",
            "  3 Processors         ....X..?.......   One X is expected in this row.",
            "  5 Disk and network",
            "  To leave at any time, close this window.",
        ];
        let screen = Screen {
            scale: 1,
            rows: rows.iter().map(|r| (*r).to_owned()).collect(),
            unknown: Vec::new(),
        };
        assert_eq!(count_marks(&screen), 20);
    }
}
