//! What the developer alpha's screen says (TASKS item 255), as text: the page with the limits and the
//! progress under them, and the page with the result.
//!
//! The words are those of `docs/design/ALPHA_SCREENS.md`: this module's tests compare them with two files that
//! hold that document's two pages, and `cargo xtask limits-gate` the files with the document. A page is 80 columns by 25 rows of printable ASCII ([`Page`]), of which the
//! text takes 24 at most. Everything a page says of a boot comes from the boot's own [`Tally`] and from what
//! its disk, network card and picture came to ([`Found`]): nothing here is a fact of its own.
//!
//! Only the alpha's kernel draws these pages (`alpha.rs`). The module is compiled everywhere, so that the host
//! tests it, and so that the boot test writes the page it expects with it.
#![forbid(unsafe_code)]

use core::fmt::{self, Write};

use origin_version::{BUILD, PUBLIC_NAME, VERSION};

use crate::bootproof::{Consequence, Proof, Tally};

/// A page's columns.
pub const COLUMNS: usize = 80;
/// A page's rows.
pub const ROWS: usize = 25;

/// Seconds the test program's picture stays before the last page: "about 8 seconds" on the first page.
pub const PICTURE_SECONDS: u64 = 8;

/// The full record's file, in the folder a tester unpacked: the launcher has QEMU write it.
pub const LOG_FILE: &str = "arnava-log.txt";

/// The limits, with the requirement rows they rest on.
pub const LIMITS: &str = include_str!("alpha_limits.txt");

/// The sentences of [`LIMITS`], in the order they are shown.
pub fn limits() -> impl Iterator<Item = &'static str> {
    LIMITS
        .lines()
        .filter(|line| !line.starts_with([' ', '#']) && !line.is_empty())
}

/// The text of a page, a cell for each character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    cells: [[u8; COLUMNS]; ROWS],
    row: usize,
    column: usize,
    lost: bool,
}

impl Page {
    /// An empty page.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cells: [[b' '; COLUMNS]; ROWS],
            row: 0,
            column: 0,
            lost: false,
        }
    }

    /// Its cells, row by row.
    #[must_use]
    pub const fn cells(&self) -> &[[u8; COLUMNS]; ROWS] {
        &self.cells
    }

    /// The rows something was written in.
    #[must_use]
    pub const fn rows(&self) -> usize {
        self.row + (self.column > 0) as usize
    }

    /// Whether something did not fit, or was no printable ASCII character: the tests show that no page of any
    /// boot is like that.
    #[must_use]
    pub const fn lost(&self) -> bool {
        self.lost
    }
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

impl Write for Page {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            if byte == b'\n' {
                self.row += 1;
                self.column = 0;
                continue;
            }
            let cell = self
                .cells
                .get_mut(self.row)
                .and_then(|row| row.get_mut(self.column));
            match cell {
                Some(cell) if matches!(byte, b' '..=b'~') => *cell = byte,
                _ => self.lost = true,
            }
            self.column += 1;
        }
        Ok(())
    }
}

/// The most columns a limit's row takes.
const WRAP: usize = 75;

/// Writes the limit `text`, with a new row whenever the next word would not fit.
fn write_limit(page: &mut Page, text: &str) -> fmt::Result {
    page.write_str("  *")?;
    for word in text.split(' ') {
        if page.column + 1 + word.len() > WRAP {
            page.write_str("\n   ")?;
        }
        write!(page, " {word}")?;
    }
    page.write_str("\n")
}

/// What stands for [`PUBLIC_NAME`] in a fixed text.
const NAME: &str = "<name>";

/// Writes the rows of `text`, the first with `first` in front of it and every other with `next`.
fn write_rows(page: &mut Page, first: &str, next: &str, text: &str) -> fmt::Result {
    for (at, row) in text.lines().enumerate() {
        page.write_str(if at == 0 { first } else { next })?;
        for (at, part) in row.split(NAME).enumerate() {
            if at != 0 {
                page.write_str(PUBLIC_NAME)?;
            }
            page.write_str(part)?;
        }
        page.write_str("\n")?;
    }
    Ok(())
}

/// The first row of both pages.
fn title(page: &mut Page) -> fmt::Result {
    /// Where its second part ends.
    const END: usize = 76;
    const WHAT: &str = "A development snapshot";
    write!(page, "  {PUBLIC_NAME} {VERSION}, build {BUILD}")?;
    let gap = END.saturating_sub(page.column + WHAT.len());
    writeln!(page, "{:gap$}{WHAT}\n", "")
}

/// The rows of the progress, each with the proof it starts at.
const PARTS: [(Proof, &str); 6] = [
    (Proof::Backtrace, "Memory"),
    (Proof::ApicTimer, "Clocks"),
    (Proof::Iommu, "Processors"),
    (Proof::Preemption, "Programs"),
    (Proof::Pcie, "Disk and network"),
    (Proof::Vfs, "Other parts"),
];

/// The row of the progress that `proof` is in.
fn part(proof: Proof) -> usize {
    PARTS
        .iter()
        .rposition(|&(first, _)| proof as usize >= first as usize)
        .unwrap_or(0)
}

/// The first page, as it is once `tally` holds what it holds: the limits, and a dot or an X for each check
/// that has ended. A row of the progress is there from its first check on.
///
/// # Errors
///
/// None: a page takes whatever is written to it, and says so if it had no room ([`Page::lost`]).
pub fn write_first(page: &mut Page, tally: Tally) -> fmt::Result {
    title(page)?;
    page.write_str("  This is an early test version of a new operating system, not a product.\n")?;
    for limit in limits() {
        write_limit(page, limit)?;
    }
    write!(
        page,
        "
  It will start, check itself, show the result and stop. Nothing you type
  or click does anything yet. How long it takes depends on your computer.
  Before the result, a test program draws a picture for about {PICTURE_SECONDS} seconds.

  The full record is in {LOG_FILE}, in the folder you unpacked.
  To leave at any time, close this window.

  Running {} checks. A dot means passed. An X means FAILED: see the result.",
        Proof::ALL.len()
    )?;
    let mut shown = None;
    for &proof in Proof::ALL.iter().filter(|&&proof| tally.ran(proof)) {
        let part = part(proof);
        if shown != Some(part) {
            let name = PARTS.get(part).map_or("", |&(_, name)| name);
            write!(page, "\n  {} {name:<19}", part + 1)?;
            shown = Some(part);
        }
        page.write_str(if tally.passed(proof) { "." } else { "X" })?;
    }
    page.write_str("\n")
}

/// What a boot's disk came to, if its check passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disk {
    /// The boot test's disk, with a part the checks may write: they did, and read it back.
    Written,
    /// Another disk, which nothing is written to.
    ReadOnly,
    /// No disk of a kind the kernel knows.
    None,
}

/// What became of the picture a program draws, after the verdict (TASKS item 240).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// A program drew it, every pixel of it was read back from the screen, and it stayed.
    Worked,
    /// It was not tried, since an earlier check failed or could not run.
    NotRun,
    /// This machine has no screen that it can be drawn on.
    NotTested,
    /// The program was not launched, or drew something else, or did not do what it must.
    Failed,
}

impl fmt::Display for Picture {
    /// As the kernel's log says it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Worked => "worked",
            Self::NotRun => "not run, because the first-frame proof did not pass",
            Self::NotTested => "not tested",
            Self::Failed => "failed",
        })
    }
}

/// What the last page says that the tally does not hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// The disk, if its check passed.
    pub disk: Disk,
    /// Whether there was a network card to test.
    pub network_card: bool,
    /// The picture.
    pub picture: Picture,
}

const NOT_RUN: &str = "Not run, because an earlier check failed.";
const WENT_ON_WITHOUT: &str = "FAILED. <name> went on without it.";
const SHOWED_WRONG: &str = "FAILED. It did not show what it should. <name> went on.";

/// What `proof` came to: its text if it passed, `failed`, or that it did not run.
fn answer(tally: Tally, proof: Proof, worked: &'static str, failed: &'static str) -> &'static str {
    if tally.passed(proof) {
        worked
    } else if tally.ran(proof) {
        failed
    } else {
        NOT_RUN
    }
}

/// The most rows the failed checks take.
const FAILURES: usize = 6;

/// What the one check is about that fails on every machine without its controls (ADR-0017).
const SPECULATION: &str = "\
These guards keep one program from learning another's secrets by timing.
At least one is missing here, or could not be confirmed, so programs are
not fully protected from each other. QEMU's software processor has none
of them: there, this check always fails. <name> went on.";

/// The same where [`REMAPPED`] stands over it: the long text has no room there.
const SPECULATION_SHORT: &str = "\
Programs are not fully protected here from learning each other's secrets
by timing. At least one guard is missing, or could not be confirmed.";

/// What the one check is about that fails at every start under KVM (`irq::prove_remapped`; ADR-0013's table).
/// It is true of every way the check can fail: the page does not know where it runs.
const REMAPPED: &str = "\
The filter for one kind of device signal did not show all that it must.
With KVM, on Linux, that is expected. Without KVM, please report it.";

/// The failed checks, in boot order with the speculation controls last, in [`FAILURES`] rows at most. Two of
/// them have a text, which is left out when more than two checks failed.
fn failures(page: &mut Page, tally: Tally) -> fmt::Result {
    let others = || {
        tally
            .failures()
            .filter(|&p| p != Proof::SpeculationControls)
    };
    let speculation = tally
        .failures()
        .filter(|&p| p == Proof::SpeculationControls);
    let count = tally.failures().count();
    let remapped = tally.failures().any(|p| p == Proof::IoApicRemapped);
    // The last row names how many more there are, if they do not fit.
    let named = if count > FAILURES {
        FAILURES - 1
    } else {
        count
    };
    for proof in others().chain(speculation).take(named) {
        write!(page, "  FAILED: {}", proof.name())?;
        if let Consequence::Withdraw(what) = proof.consequence() {
            write!(page, " ({what})")?;
        }
        page.write_str("\n")?;
        let text = match proof {
            _ if count > 2 => None,
            Proof::IoApicRemapped => Some(REMAPPED),
            Proof::SpeculationControls if remapped => Some(SPECULATION_SHORT),
            Proof::SpeculationControls => Some(SPECULATION),
            _ => None,
        };
        if let Some(text) = text {
            write_rows(page, "    ", "    ", text)?;
        }
    }
    if named < count {
        writeln!(
            page,
            "  And {} more FAILED. The end of the full record names them all.",
            count - named
        )?;
    }
    Ok(())
}

/// The last page: what the checks came to, and how to leave.
///
/// # Errors
///
/// None, as for [`write_first`].
pub fn write_last(page: &mut Page, tally: Tally, found: Found) -> fmt::Result {
    title(page)?;
    let total = Proof::ALL.len();
    let ran = Proof::ALL.iter().filter(|&&p| tally.ran(p)).count();
    let failed = tally.failures().count();
    writeln!(
        page,
        "  {PUBLIC_NAME} has started, checked itself and finished. This page stays here."
    )?;
    if failed == 0 && ran == total {
        writeln!(page, "  {total} checks: all passed.")?;
    } else {
        write!(page, "  {total} checks: {} passed", ran - failed)?;
        if failed != 0 {
            write!(page, ", {failed} FAILED")?;
        }
        if ran != total {
            write!(page, ", {} did not run", total - ran)?;
        }
        page.write_str(
            ".\n  The full record calls this result \"degraded\", and has the details.\n",
        )?;
    }
    if failed != 0 {
        page.write_str("\n")?;
        failures(page, tally)?;
    }
    page.write_str("\n")?;
    let disk = match found.disk {
        Disk::Written => "Worked. Test data was written to a virtual disk and read back.",
        Disk::ReadOnly => "Read only. It is not a prepared test disk, so nothing was written.",
        Disk::None => "Not tested. No disk of a kind it knows was found.",
    };
    let network = if found.network_card {
        "Worked. It got an address, its pings were answered and a small\nfile arrived. It talked only to the virtual machine program."
    } else {
        "Not tested. No network card of a kind it knows was found."
    };
    let picture = match found.picture {
        Picture::Worked => "Worked. A test program drew the picture you saw.",
        Picture::NotRun => NOT_RUN,
        Picture::NotTested => "Not tested. It has no screen that this picture can be drawn on.",
        Picture::Failed => WENT_ON_WITHOUT,
    };
    for (name, text) in [
        (
            "  Programs  ",
            answer(
                tally,
                Proof::RustProgram,
                "Worked. Programs that broke a memory rule on purpose were ended.",
                WENT_ON_WITHOUT,
            ),
        ),
        (
            "  Isolation ",
            answer(
                tally,
                Proof::IsolationExample,
                "Worked. One example program could not change another's memory.",
                SHOWED_WRONG,
            ),
        ),
        (
            "  Messages  ",
            answer(
                tally,
                Proof::MessagesExample,
                "Worked. Two example programs talked, and every answer was right.",
                SHOWED_WRONG,
            ),
        ),
        (
            "  Disk      ",
            answer(tally, Proof::Nvme, disk, WENT_ON_WITHOUT),
        ),
        (
            "  Network   ",
            answer(tally, Proof::NetworkCard, network, WENT_ON_WITHOUT),
        ),
        ("  Picture   ", picture),
    ] {
        write_rows(page, name, "            ", text)?;
    }
    write!(
        page,
        "
  The full record is in {LOG_FILE}, in the folder you unpacked.
  To leave, close this window. If you are asked whether to quit, say yes.
  Never use this version for real data.
"
    )
}

#[cfg(test)]
mod tests;
