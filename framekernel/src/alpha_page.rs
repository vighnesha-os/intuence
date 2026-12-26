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

use intuence_version::{PUBLIC_NAME, STAGE, Stage, VERSION};

use crate::bootproof::{Consequence, NOT_CHECKED, NOT_MEASURED, Proof, Tally};
use crate::quota::Shortfall;

mod known;
pub use known::{Controls, Filter, Host, Known, Stopped};

/// A page's columns.
pub const COLUMNS: usize = 80;
/// A page's rows.
pub const ROWS: usize = 25;

/// Seconds the first page stays after its last mark, before the picture or the last page takes its place, so that a person
/// can see how the last checks ended (TASKS item 426).
pub const PAGE_STAYS_SECONDS: u64 = 1;

/// Seconds the test program's picture stays before the last page: "about 8 seconds" on the first page.
pub const PICTURE_SECONDS: u64 = 8;

/// The full record's file, in the folder a tester unpacked: the launcher has QEMU write it.
pub const LOG_FILE: &str = "intuence-log.txt";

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

    /// Empty again, in place: a page drawn again ([`write_last`]) takes no second page on the kernel's stack.
    fn clear(&mut self) {
        for row in &mut self.cells {
            row.fill(b' ');
        }
        self.row = 0;
        self.column = 0;
        self.lost = false;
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
const WRAP: usize = 76;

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

/// A sentence, written whole before it goes on a page ([`write_wrapped`]): at most two rows of it.
struct Sentence {
    bytes: [u8; 2 * COLUMNS],
    len: usize,
    lost: bool,
}

impl Sentence {
    const fn new() -> Self {
        Self {
            bytes: [0; 2 * COLUMNS],
            len: 0,
            lost: false,
        }
    }
}

impl Write for Sentence {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            match self.bytes.get_mut(self.len) {
                Some(cell) => {
                    *cell = byte;
                    self.len += 1;
                }
                None => self.lost = true,
            }
        }
        Ok(())
    }
}

/// Writes `sentence` after what the row already has, going on in a row that starts with `next` wherever its next
/// word would pass the page's edge. A sentence that fits is written as it is.
fn write_wrapped(page: &mut Page, next: &str, sentence: &Sentence) -> fmt::Result {
    page.lost |= sentence.lost;
    let text = sentence
        .bytes
        .get(..sentence.len)
        .and_then(|bytes| core::str::from_utf8(bytes).ok())
        .unwrap_or_default();
    for (at, word) in text.split(' ').enumerate() {
        if at != 0 {
            if page.column + 1 + word.len() > COLUMNS {
                write!(page, "\n{next}")?;
            } else {
                page.write_str(" ")?;
            }
        }
        page.write_str(word)?;
    }
    Ok(())
}

/// The longest version that the first row has room for in a build that is no alpha, with two blanks before it. The
/// alpha's kernel is not compiled with a longer one (`crate::alpha`).
pub const LONGEST_VERSION: usize = 33;

/// The first row of both pages, in a build that is `stage`, of the version `version`: which alpha it is, or that it is
/// none and its version (TASKS item 403).
fn title(page: &mut Page, stage: Stage, version: &str) -> fmt::Result {
    /// Where its second part ends.
    const END: usize = 76;
    write!(page, "  {PUBLIC_NAME}")?;
    if let Some(words) = stage.title() {
        write!(page, ", {words}")?;
    }
    let what = match stage {
        Stage::Alpha(_) => "A development snapshot",
        Stage::NotAnAlpha | Stage::Release => version,
    };
    let gap = END.saturating_sub(page.column + what.len());
    writeln!(page, "{:gap$}{what}\n", "")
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

/// How to leave a Mac's full screen, below "close this window" on both pages. A Mac hides the window's buttons
/// there, and the kernel cannot know whether QEMU's window fills the screen: the start files give QEMU nothing that
/// says so. So the row stands on every page, and speaks only of that case (TASKS item 269).
const FULL_SCREEN: &str =
    "  In a Mac's full screen: press Command+Tab, then Control+C in the terminal.";

/// The first page's last row while the keyboard's check waits for the keys to be let go, once it has waited for a few
/// seconds (TASKS item 429, in the HCI Architect's words). It is written behind [`write_first`], whose text leaves that
/// row empty, and it goes when the wait ends.
pub const LET_GO: &str = "  Please let go of all keys for a moment. The start goes on by itself.";

/// The mark of `proof`, which ran: a dot if it passed, [`UNMEASURED_MARK`] if it could not be measured (TASKS item
/// 278) or could not check what it is for (TASKS items 288 and 429), and an X if it failed.
fn mark(tally: Tally, proof: Proof) -> &'static str {
    if tally.passed(proof) {
        "."
    } else if tally.unmeasured(proof) || tally.unchecked(proof) {
        UNMEASURED_MARK
    } else {
        "X"
    }
}

/// The first page's mark of a check that could not be measured, or could not check what it is for: neither a dot nor
/// an X. The page has no row for the legend of another mark (the HCI Architect's words for TASKS item 288).
pub const UNMEASURED_MARK: &str = "?";

/// Where a row's marks begin, and the column that the note beside them has.
const MARKS: usize = 23;
const NOTE: usize = 41;

/// The first page, as it is once `tally` holds what it holds: the limits, a dot or an X for each check that has
/// ended, and a note beside each row in which `known` says that one fails here without a fault, as long as no
/// other has failed there and no check has ended not checked (owner item 513).
///
/// # Errors
///
/// None: a page takes whatever is written to it, and says so if it had no room ([`Page::lost`]).
pub fn write_first(page: &mut Page, tally: Tally, known: Known) -> fmt::Result {
    title(page, STAGE, VERSION)?;
    page.write_str("  This is an early test version of a new operating system, not a product.\n")?;
    for limit in limits() {
        write_limit(page, limit)?;
    }
    writeln!(
        page,
        "
  It will start, check itself, show the result and stop. Nothing you type or
  click does anything yet. Its network check runs only on QEMU's own network.
  Before the result, a test program draws a picture for about {PICTURE_SECONDS} seconds.
  The full record is in {LOG_FILE}, in the folder you unpacked.
  To leave at any time, close this window.
{FULL_SCREEN}

  Running {} checks. A dot means passed. An X means FAILED: see the result.
  A {UNMEASURED_MARK} means not measured or not checked: see the result.",
        Proof::ALL.len()
    )?;
    // Once a check has ended not checked, the note goes from every row and the X stays: the start was not on the
    // machine that the note speaks of (owner item 513).
    let unchecked = tally.unchecked_ones().next().is_some();
    for (at, &(_, name)) in PARTS.iter().enumerate() {
        write!(page, "  {} {name:<width$}", at + 1, width = MARKS - 4)?;
        let of_row = || {
            Proof::ALL
                .iter()
                .copied()
                .filter(|&proof| part(proof) == at)
        };
        for proof in of_row().filter(|&proof| tally.ran(proof)) {
            page.write_str(mark(tally, proof))?;
        }
        if !unchecked && known.expects_in(of_row(), tally) {
            let gap = NOTE.saturating_sub(page.column);
            write!(page, "{:gap$}One X is expected in this row.", "")?;
        }
        page.write_str("\n")?;
    }
    Ok(())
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
    /// The secure attention key took the screen back, and nothing else went wrong (TASKS item 427;
    /// `crate::picture`). It is no fault, and no part that did not work.
    TakenBack,
}

impl fmt::Display for Picture {
    /// As the kernel's log says it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Worked => "worked",
            Self::NotRun => "not run, because the first-frame proof did not pass",
            Self::NotTested => "not tested",
            Self::Failed => "failed",
            Self::TakenBack => "taken back",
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
    /// What the page has no row for.
    pub others: Others,
    /// Too little memory for the checks, if the machine had (TASKS item 264).
    pub memory: Option<Shortfall>,
}

/// What the package's machine always has beside what the last page has rows for. On a machine without one of them its
/// checks pass, as they had nothing to test (ADR-0013 R6). The list of those checks, and what became of each, is in
/// TASKS item 253's entry, its sixth part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Others {
    /// An IOMMU holds every device to the memory it was given, and their interrupts go through its filter, those of
    /// the I/O APIC too.
    pub protection: bool,
    /// Two processors at least have started.
    pub second_processor: bool,
    /// The I/O APIC has a pin for the timer chip's interrupts, and that chip counts.
    pub device_interrupts: bool,
    /// The disk has interrupted every processor, each of which has a queue of its own. Where the disk itself is to be
    /// reported, this says nothing more, and is `true`.
    pub disk_interrupts: bool,
    /// The firmware's tables name the two nodes of memory and the three clocks, and its code ran in the interpreter.
    pub firmware_tables: bool,
    /// The loader handed over the random value by which the kernel places its stacks.
    pub loader_value: bool,
    /// The record is still being written: the console has not given up its serial port.
    pub record: bool,
}

impl Others {
    /// A machine that has them all.
    pub const ALL: Self = Self {
        protection: true,
        second_processor: true,
        device_interrupts: true,
        disk_interrupts: true,
        firmware_tables: true,
        loader_value: true,
        record: true,
    };

    /// Each with its name in the record.
    const fn named(self) -> [(&'static str, bool); 7] {
        [
            ("device protection", self.protection),
            ("second processor", self.second_processor),
            ("device interrupts", self.device_interrupts),
            ("disk interrupts", self.disk_interrupts),
            ("firmware tables", self.firmware_tables),
            ("random value from the loader", self.loader_value),
            ("full record", self.record),
        ]
    }
}

const NOT_RUN: &str = "Not run, because an earlier check failed.";
/// The row Network where its check ran on a network that is not QEMU's own (TASKS item 288, the HCI Architect's
/// words): the kernel sent nothing after the first DHCP offer, and the check was not counted as passed.
const NOT_QEMUS_NETWORK: &str = "Not checked. Not QEMU's own network, so it sent nothing more.";
const WENT_ON_WITHOUT: &str = "FAILED. <name> went on without it.";
const SHOWED_WRONG: &str = "FAILED. It did not show what it should. The system went on.";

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

/// What gives way on a last page that would pass [`LAST_ROWS`], first to last, and only as far as the page needs
/// (TASKS item 269; owner item 497; the HCI Architect's words in `docs/design/ALPHA_SCREENS.md`). The result, the six
/// rows of what worked, the marks, what to do after keys kept coming ([`AGAIN_TEXT`]), the record's row, the row on
/// reporting, the rows on leaving and "NEVER" never give way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GiveWay {
    /// 1. The empty row between the failure list and the record's row.
    gap: bool,
    /// 2. The rows under NOT MEASURED, which the start files print anyway.
    unmeasured_text: bool,
    /// 3. The text under a failure marked "(expected here)". The mark stays.
    expected_texts: bool,
    /// 4. The text under a failure that is not expected.
    other_texts: bool,
    /// 5. The most failures named, the others folded into "And N more FAILED".
    names: usize,
}

impl GiveWay {
    /// A page as it is where it fits.
    const NOTHING: Self = Self {
        gap: false,
        unmeasured_text: false,
        expected_texts: false,
        other_texts: false,
        names: usize::MAX,
    };

    /// One more step of giving way, on the last page of `tally`; `None` once nothing more can.
    fn next(self, tally: Tally) -> Option<Self> {
        let mut next = self;
        if !self.gap {
            next.gap = true;
        } else if !self.unmeasured_text {
            next.unmeasured_text = true;
        } else if !self.expected_texts {
            next.expected_texts = true;
        } else if !self.other_texts {
            next.other_texts = true;
        } else {
            next.names = named(tally, self).checked_sub(1)?;
        }
        Some(next)
    }
}

/// The rows that a last page's text may take: all but the screen's last, as on the first page.
const LAST_ROWS: usize = ROWS - 1;

/// How many of `tally`'s failed checks the failure list names, with `give` as far as it goes.
fn named(tally: Tally, give: GiveWay) -> usize {
    let count = tally.failures().count();
    // The rows of those not measured and of those not checked, if there are any.
    let unmeasured_row = usize::from(tally.unmeasured_ones().next().is_some())
        + usize::from(tally.unchecked_ones().next().is_some());
    // The last row of the failed names how many more there are, if they do not fit.
    let named = if count + unmeasured_row > FAILURES {
        FAILURES - 1 - unmeasured_row
    } else {
        count
    };
    named.min(give.names)
}

/// What "speculation controls" is about (ADR-0017), where its failure is not expected: true of every way it can
/// fail.
const SPECULATION: &str = "\
These guards keep one program from learning another's secrets by timing.
At least one is missing here, or could not be confirmed, so programs are
not fully protected from each other.";

/// The same, on AMD's family 1AH or later with every guard but VERW_CLEAR and no hypervisor
/// ([`Controls::AllButVerwClear`]): the processor does not report it, and an update of the computer's firmware may
/// add it. The rows name firmware alone, since the system loads no microcode itself (ADR-0017 Amendment 3, condition F;
/// the Founder session's words under owner item 472, 2026-12-07).
const SPECULATION_1AH: &str = "\
These guards keep one program from learning another's secrets by timing.
One is not confirmed: the processor does not report it. An update of the
computer's firmware may add it.";

/// The same, on AMD's family 19H with every guard but VERW_CLEAR and no hypervisor
/// ([`Controls::AllButVerwClearNever`]): AMD says that family never reports it, even after an update, so whether its
/// VERW clears anything cannot be confirmed, and the family is outside the declared scope (ADR-0017 Amendment 3,
/// condition G; the review of TASKS item 272, its sixth finding; the Founder session's words under owner item 472).
const SPECULATION_19H: &str = "\
These guards keep one program from learning another's secrets by timing.
One cannot be confirmed: this family of processors never reports it,
even after an update. This system is not made for this family.";

/// The same, and why it fails on QEMU's software processor.
const SPECULATION_SOFTWARE: &str = "\
QEMU's software processor has none of the guards that keep one program
from learning another's secrets by timing. So this check always fails on
it, and programs are not fully protected from each other.";

/// The same, and why it fails under KVM or another hypervisor.
const SPECULATION_KVM: &str = "\
At least one guard that keeps a program from learning another's secrets
by timing is missing here, so programs are not fully protected.";

/// What "remapped I/O APIC" is about (`irq::prove_remapped`), where its failure is not expected: true of every
/// way it can fail.
const REMAPPED: &str = "The filter for one kind of device signal did not show all that it must.";

/// The same, and why it fails at every start under KVM (ADR-0013's table).
const REMAPPED_KVM: &str = "\
With KVM, QEMU's filter for one kind of device signal lets through what
it should stop. So this check always fails with KVM.";

/// The text under `proof`, which failed, for the two checks that have one. With `expected_by`, the failure is
/// expected on the machine that it says this is; `controls` is what its processors have.
fn explanation(
    proof: Proof,
    expected_by: Option<Host>,
    controls: Controls,
) -> Option<&'static str> {
    match (proof, expected_by) {
        (Proof::SpeculationControls, None) if controls == Controls::AllButVerwClear => {
            Some(SPECULATION_1AH)
        }
        (Proof::SpeculationControls, None) if controls == Controls::AllButVerwClearNever => {
            Some(SPECULATION_19H)
        }
        (Proof::SpeculationControls, None) => Some(SPECULATION),
        (Proof::SpeculationControls, Some(Host::Software)) => Some(SPECULATION_SOFTWARE),
        (Proof::SpeculationControls, Some(_)) => Some(SPECULATION_KVM),
        (Proof::IoApicRemapped, None) => Some(REMAPPED),
        (Proof::IoApicRemapped, Some(_)) => Some(REMAPPED_KVM),
        _ => None,
    }
}

/// The failed checks, in boot order with the speculation controls last: the order of the last page and the record.
fn in_page_order(tally: Tally) -> impl Iterator<Item = Proof> {
    let others = tally
        .failures()
        .filter(|&p| p != Proof::SpeculationControls);
    let speculation = tally
        .failures()
        .filter(|&p| p == Proof::SpeculationControls);
    others.chain(speculation)
}

/// Whether a check failed that this machine does not expect: one without the mark "(expected here)" (owner item 500's
/// marks). Only then do the last page and the record say that the memory was too little (TASKS item 264; the
/// coordinating session's ruling on M2, 2026-12-11).
#[must_use]
pub fn fails_unexpectedly(tally: Tally, found: Found, known: Known) -> bool {
    in_page_order(tally).any(|proof| expected_here(proof, tally, found, known).is_none())
}

/// A failed check's row, after "FAILED: ", as the last page and the record have it: its name, what is withheld, and the
/// mark where this machine expects the failure (TASKS item 282), `by` being the machine by which it does.
fn failure_row(out: &mut impl Write, proof: Proof, by: Option<Host>) -> fmt::Result {
    out.write_str(proof.name())?;
    if let Consequence::Withdraw(what) = proof.consequence() {
        write!(out, " ({what})")?;
    }
    if by.is_some() {
        out.write_str(" (expected here)")?;
    }
    Ok(())
}

/// Why `proof` could not check what it is for, for the two checks that can come to that: a DHCP reply showed that the
/// network was not QEMU's own (TASKS item 288), or keys came in every try of the keyboard's check (TASKS item 429).
/// The start files know the keyboard's line of the record by these words too.
#[must_use]
pub const fn why_unchecked(proof: Proof) -> Option<&'static str> {
    match proof {
        Proof::NetworkCard => Some("not QEMU's own network"),
        Proof::Keyboard => Some("keys kept coming"),
        _ => None,
    }
}

/// The failed checks, in boot order with the speculation controls last, then those that could not be measured
/// (TASKS item 278) in a row of their own, and those that could not check what they are for in another. The row Network
/// says why that was so for the network card's (TASKS item 288). The keyboard's has no row above, so its reason stands
/// beside its name, and what to do stands under it where the result asks for a new start ([`AGAIN_TEXT`]; TASKS item
/// 429). In [`FAILURES`] rows at most, beside those two. Two failed checks have a text
/// ([`explanation`]), and so does a check not measured ([`UNMEASURED_TEXT`]); each is left out when more than two
/// checks failed or could not be measured, and where `give` says it gives way.
fn failures(
    page: &mut Page,
    tally: Tally,
    found: Found,
    known: Known,
    give: GiveWay,
) -> fmt::Result {
    let count = tally.failures().count();
    let unmeasured = tally.unmeasured_ones().count();
    let texts = count + unmeasured <= 2;
    let named = named(tally, give);
    for proof in in_page_order(tally).take(named) {
        // Each failure that this machine expects keeps its mark and its machine's text (TASKS item 282).
        let by = expected_here(proof, tally, found, known);
        page.write_str("  FAILED: ")?;
        failure_row(page, proof, by)?;
        page.write_str("\n")?;
        let gives_way = if by.is_some() {
            give.expected_texts
        } else {
            give.other_texts
        };
        if texts
            && !gives_way
            && let Some(text) = explanation(proof, by, known.controls)
        {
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
    if unmeasured != 0 {
        page.write_str("  NOT MEASURED: ")?;
        for (at, proof) in tally.unmeasured_ones().enumerate() {
            if at != 0 {
                page.write_str(", ")?;
            }
            page.write_str(proof.name())?;
        }
        page.write_str("\n")?;
        if texts && !give.unmeasured_text {
            write_rows(page, "    ", "    ", UNMEASURED_TEXT)?;
        }
    }
    let mut before = "  NOT CHECKED: ";
    for proof in tally.unchecked_ones() {
        write!(page, "{before}{}", proof.name())?;
        if proof == Proof::Keyboard
            && let Some(why) = why_unchecked(proof)
        {
            write!(page, " ({why})")?;
        }
        before = ", ";
    }
    if before != "  NOT CHECKED: " {
        page.write_str("\n")?;
    }
    if starts_again(tally, found, known) {
        write_rows(page, "    ", "    ", AGAIN_TEXT)?;
    }
    Ok(())
}

/// How the record's line begins that has the last page's result ([`write_recorded`]).
pub const RECORDED: &str = "intuence-kernel: alpha: RESULT: ";

/// How the record's line begins that has one of the last page's failure rows, with its text where it has one (TASKS item
/// 264), one line for each failed check ([`write_recorded`]). Above the largest screen that shows the pages, the
/// kernel's lines are the screen, and these lines say there why the result is what it is.
pub const RECORDED_FAILED: &str = "intuence-kernel: alpha: FAILED: ";

/// How the record's line begins that names each part of the machine that did not work or was not tested: the disk, the
/// network, the picture and [`Others`]. The record has it only if there is one ([`write_recorded`]).
pub const RECORDED_PARTS: &str = "intuence-kernel: alpha: did not work, or was not tested: ";

/// How the record's line begins that names each check that could not be measured (TASKS item 278). The record has it
/// only if there is one ([`write_recorded`]).
pub const RECORDED_UNMEASURED: &str = "intuence-kernel: alpha: not measured: ";

/// How the record's line begins that names a check that could not check what it is for, and says why
/// ([`why_unchecked`]): a line for each ([`write_recorded`]; TASKS item 429). The start files print them.
pub const RECORDED_UNCHECKED: &str = "intuence-kernel: alpha: not checked: ";

/// The record's line for a person who may have pressed a key, where the result ends with [`AGAIN`] (TASKS item 429, in
/// the HCI Architect's words). It begins with "if" because the kernel does not know who sent the keys, nor whether this
/// start has a window.
pub const RECORDED_AGAIN: &str = "intuence-kernel: alpha: if a key was pressed, that is no fault: please start it again, and press no key until the picture comes";

/// What the last page and the start files say under the keyboard's check where the result ends with [`AGAIN`] (TASKS
/// item 429, in the HCI Architect's words).
pub const AGAIN_TEXT: &str = "\
If you pressed keys, that is no fault. Please start it again, and
press no key until the picture comes.";

/// What the last page and the start files say under the checks that could not be measured (TASKS item 278). Only
/// what is true (the Founder session's amendment A, owner item 478): why it was not measured, that it is not
/// counted as passed, and what may measure it.
pub const UNMEASURED_TEXT: &str = "\
The computer had too much else to do at the time to measure this check.
It is not counted as passed. A start on an idle computer may measure it.";

/// [`REPORT`] for the texts that end with it, which are whole ones: then every other build of the kernel keeps its
/// bytes.
macro_rules! report {
    () => {
        "Please report it."
    };
}

/// How a result ends that the person is asked to report.
pub const REPORT: &str = report!();

/// [`AGAIN`] for the text that ends with it, as [`REPORT`] has it.
macro_rules! again {
    () => {
        "Please start it again."
    };
}

/// How a result ends after keys kept coming while the keyboard was checked, where nothing else is wrong
/// ([`starts_again`]). No other result ends so.
pub const AGAIN: &str = again!();

/// How a result ends whose every failure is expected on the machine that this is.
pub const EXPECTED: &str = "as expected here.";

/// Whether `result` is one of the two that ask for nothing, no report and no new start: "all 84 checks passed.", and one
/// that ends with [`EXPECTED`]. A cut one is neither, not even one that is cut behind "83 of 84 checks passed."
#[must_use]
pub fn is_good(result: &str) -> bool {
    let all = result.strip_prefix("all ");
    result.ends_with(EXPECTED) || all.is_some_and(|rest| rest.ends_with(" checks passed."))
}

/// The last page's result as a line of the record: the same sentence, by the same function, for a person who has no
/// window to read it in, or none any more. Under it each failure's row ([`RECORDED_FAILED`]), the parts that did not
/// work ([`RECORDED_PARTS`]), and the checks not measured and not checked. The start files print the result, the parts
/// and the checks not checked.
///
/// # Errors
///
/// What `out` returns.
pub fn write_recorded(
    out: &mut impl Write,
    tally: Tally,
    found: Found,
    known: Known,
) -> fmt::Result {
    out.write_str(RECORDED)?;
    result(out, tally, found, known)?;
    out.write_str("\n")?;
    // Every failure's row, with its text, which the record has room for wherever the page gave way (TASKS item 264).
    for proof in in_page_order(tally) {
        let by = expected_here(proof, tally, found, known);
        out.write_str(RECORDED_FAILED)?;
        failure_row(out, proof, by)?;
        if let Some(text) = explanation(proof, by, known.controls) {
            out.write_str(".")?;
            for row in text.lines() {
                out.write_str(" ")?;
                for (at, part) in row.split(NAME).enumerate() {
                    if at != 0 {
                        out.write_str(PUBLIC_NAME)?;
                    }
                    out.write_str(part)?;
                }
            }
        }
        out.write_str("\n")?;
    }
    let mut before = RECORDED_PARTS;
    for part in not_worked(tally, found) {
        write!(out, "{before}{part}")?;
        before = ", ";
    }
    if before != RECORDED_PARTS {
        out.write_str("\n")?;
    }
    let mut before = RECORDED_UNMEASURED;
    for proof in tally.unmeasured_ones() {
        write!(out, "{before}{}", proof.name())?;
        before = ", ";
    }
    if before != RECORDED_UNMEASURED {
        out.write_str("\n")?;
    }
    for proof in tally.unchecked_ones() {
        write!(out, "{RECORDED_UNCHECKED}{}", proof.name())?;
        if let Some(why) = why_unchecked(proof) {
            write!(out, " ({why})")?;
        }
        out.write_str("\n")?;
    }
    if starts_again(tally, found, known) {
        writeln!(out, "{RECORDED_AGAIN}")?;
    }
    Ok(())
}

/// The parts that failed or were not tested: a check passes on a machine that has nothing for it to test (ADR-0013 R6),
/// and the picture comes after the verdict, so the tally alone does not say it. The package's machine has them all, so
/// there it is a fault.
fn not_worked(tally: Tally, found: Found) -> impl Iterator<Item = &'static str> {
    [
        (
            "disk",
            tally.passed(Proof::Nvme) && found.disk == Disk::Written,
        ),
        (
            "network",
            tally.passed(Proof::NetworkCard) && found.network_card,
        ),
        // A person took the screen back with the keys: that is no fault.
        (
            "picture",
            matches!(found.picture, Picture::Worked | Picture::TakenBack),
        ),
    ]
    .into_iter()
    .chain(found.others.named())
    .filter_map(|(name, worked)| (!worked).then_some(name))
}

/// The machine by which a failure may be called expected here, unless something takes every mark away (TASKS items 253
/// and 282): a part that did not work, among them those of the package's whole machine, or a check that did not run.
/// A fact that was never collected leaves `known` expecting nothing. Another failure, or a check that could not be
/// measured, takes no mark away. A check that could not check what it is for does: the network card's comes to that on a
/// network that is not QEMU's own, and then the package's whole machine was not there (TASKS item 288). The keyboard's
/// does not, where it is all that is wrong ([`starts_again`]; TASKS item 429).
fn marked_by(tally: Tally, found: Found, known: Known) -> Option<Host> {
    let whole = not_worked(tally, found).next().is_none()
        && tally.unchecked_ones().next().is_none()
        && Proof::ALL.iter().all(|&proof| tally.ran(proof));
    (whole || starts_again(tally, found, known)).then_some(known.host)
}

/// Whether the keyboard's check, in whose every try keys came, is all that keeps the result from being a good one
/// (TASKS item 429, the HCI Architect's rule). Then the person is asked to start the system again, and not to report
/// it. Beside anything else, that check asks for a report, as the network card's does.
fn starts_again(tally: Tally, found: Found, known: Known) -> bool {
    let mut unchecked = tally.unchecked_ones();
    unchecked.next() == Some(Proof::Keyboard)
        && unchecked.next().is_none()
        && tally.unmeasured_ones().next().is_none()
        && not_worked(tally, found).next().is_none()
        && Proof::ALL.iter().all(|&proof| tally.ran(proof))
        && tally.failures().all(|proof| known.expects(proof))
}

/// The machine by which `proof`, which failed, is expected here, if it is (TASKS item 282).
fn expected_here(proof: Proof, tally: Tally, found: Found, known: Known) -> Option<Host> {
    marked_by(tally, found, known).filter(|_| known.expects(proof))
}

/// The machine by which every failure there was is expected, if one explains them all and everything else worked:
/// a check that could not be measured did not (TASKS item 278), nor one that could not check what it is for (TASKS item
/// 288). Only then is the result a good one.
fn expected_by(tally: Tally, found: Found, known: Known) -> Option<Host> {
    let worked = not_worked(tally, found).next().is_none()
        && tally.unmeasured_ones().next().is_none()
        && tally.unchecked_ones().next().is_none();
    (worked && known.explains(tally)).then_some(known.host)
}

/// The result in one sentence: how many checks passed, and what a person is to think of the others, or of the parts
/// that did not work where every check passed.
///
/// A check that could not be measured is counted apart, never as passed, and asks for a report (TASKS item 278). So is
/// one that could not check what it is for, after those, and before those that did not run (TASKS item 288). If that is
/// the keyboard's, and nothing else is wrong, the result asks for a new start instead (TASKS item 429).
fn result(out: &mut impl Write, tally: Tally, found: Found, known: Known) -> fmt::Result {
    let total = Proof::ALL.len();
    let ran = Proof::ALL.iter().filter(|&&p| tally.ran(p)).count();
    let failed = tally.failures().count();
    let unmeasured = tally.unmeasured_ones().count();
    let unchecked = tally.unchecked_ones().count();
    if failed == 0 && unmeasured == 0 && unchecked == 0 && ran == total {
        write!(out, "all {total} checks ")?;
        return out.write_str(if found.picture == Picture::Failed {
            concat!("passed, but the picture FAILED. ", report!())
        } else if not_worked(tally, found).next().is_some() {
            concat!("passed, but a part was not tested. ", report!())
        } else {
            "passed."
        });
    }
    write!(
        out,
        "{} of {total} checks passed. ",
        ran - failed - unmeasured - unchecked
    )?;
    let good = expected_by(tally, found, known).is_some();
    // The failures that this machine expects, named in brackets where the result asks for a report (TASKS item 282).
    let expected = tally
        .failures()
        .filter(|&proof| expected_here(proof, tally, found, known).is_some())
        .count();
    let mut comma = "";
    if failed != 0 {
        write!(out, "{failed} FAILED")?;
        if !good && expected == failed {
            out.write_str(" (expected here)")?;
        } else if !good && expected != 0 {
            write!(out, " ({expected} of them expected here)")?;
        }
        comma = ", ";
    }
    if unmeasured != 0 {
        write!(out, "{comma}{unmeasured} {NOT_MEASURED}")?;
        comma = ", ";
    }
    if unchecked != 0 {
        write!(out, "{comma}{unchecked} {NOT_CHECKED}")?;
        comma = ", ";
    }
    if ran != total {
        write!(out, "{comma}{} did not run", total - ran)?;
    }
    out.write_str(if good {
        ", as expected here."
    } else if starts_again(tally, found, known) {
        concat!(". ", again!())
    } else {
        concat!(". ", report!())
    })
}

/// The last page: what the checks came to, what worked, what failed and whether that is expected on the machine
/// that is `known`, and how to leave.
///
/// Where it would pass [`LAST_ROWS`], it is drawn again with more given way ([`GiveWay`]), until it fits.
///
/// # Errors
///
/// None, as for [`write_first`].
pub fn write_last(page: &mut Page, tally: Tally, found: Found, known: Known) -> fmt::Result {
    write_last_within(page, tally, found, known, LAST_ROWS).map(|_| ())
}

/// [`write_last`] in `rows` rows at most, as far as giving way can make it fit; with what gave way.
fn write_last_within(
    page: &mut Page,
    tally: Tally,
    found: Found,
    known: Known,
    rows: usize,
) -> Result<GiveWay, fmt::Error> {
    let mut give = GiveWay::NOTHING;
    loop {
        page.clear();
        write_last_as(page, tally, found, known, give)?;
        if page.rows() <= rows && !page.lost() {
            return Ok(give);
        }
        match give.next(tally) {
            Some(next) => give = next,
            None => return Ok(give),
        }
    }
}

/// The last page with `give` as far as it goes.
fn write_last_as(
    page: &mut Page,
    tally: Tally,
    found: Found,
    known: Known,
    give: GiveWay,
) -> fmt::Result {
    let expected_by = expected_by(tally, found, known);
    title(page, STAGE, VERSION)?;
    page.write_str("  RESULT: ")?;
    let mut sentence = Sentence::new();
    result(&mut sentence, tally, found, known)?;
    write_wrapped(page, "          ", &sentence)?;
    writeln!(
        page,
        "\n\n  {PUBLIC_NAME} has started, checked itself and finished."
    )?;
    let disk = match found.disk {
        Disk::Written => "Worked. Test data was written to a virtual disk and read back.",
        Disk::ReadOnly => "Read only. It is not a prepared test disk, so nothing was written.",
        Disk::None => "Not tested. No disk of a kind it knows was found.",
    };
    let network = if found.network_card {
        "Worked. It got a small file, from QEMU and not the internet."
    } else {
        "Not tested. No network card of a kind it knows was found."
    };
    let picture = match found.picture {
        Picture::Worked => "Worked. A test program drew the picture you saw.",
        Picture::NotRun => NOT_RUN,
        Picture::NotTested => "Not tested. It has no screen that this picture can be drawn on.",
        Picture::Failed => WENT_ON_WITHOUT,
        Picture::TakenBack => "Ended early from the keyboard. That is no fault.",
    };
    let programs = answer(
        tally,
        Proof::RustProgram,
        "Worked. Programs that broke a memory rule on purpose were ended.",
        WENT_ON_WITHOUT,
    );
    let isolation = answer(
        tally,
        Proof::IsolationExample,
        "Worked. One example program could not change another's memory.",
        SHOWED_WRONG,
    );
    let messages = answer(
        tally,
        Proof::MessagesExample,
        "Worked. Two example programs talked, and every answer was right.",
        SHOWED_WRONG,
    );
    let disk = answer(tally, Proof::Nvme, disk, WENT_ON_WITHOUT);
    let network = if tally.unchecked(Proof::NetworkCard) {
        NOT_QEMUS_NETWORK
    } else {
        answer(tally, Proof::NetworkCard, network, WENT_ON_WITHOUT)
    };
    for (name, text) in [
        ("  Programs   ", programs),
        ("  Isolation  ", isolation),
        ("  Messages   ", messages),
        ("  Disk       ", disk),
        ("  Network    ", network),
        ("  Picture    ", picture),
    ] {
        write_rows(page, name, "             ", text)?;
    }
    // Too little memory for the checks, where a check failed that this machine does not expect (TASKS item 264): the
    // boot's last word on memory, as the record's last line has it (`bootproof::write_short_memory`).
    if let Some(short) = found.memory
        && fails_unexpectedly(tally, found, known)
    {
        let mut sentence = Sentence::new();
        write!(
            sentence,
            "Too little: {} MiB free as the checks began, and they need {} MiB.",
            short.free_mib(),
            Shortfall::need_mib()
        )?;
        page.write_str("  Memory     ")?;
        write_wrapped(page, "             ", &sentence)?;
        page.write_str("\n")?;
    }
    let list = tally.failures().next().is_some()
        || tally.unmeasured_ones().next().is_some()
        || tally.unchecked_ones().next().is_some();
    if list {
        page.write_str("\n")?;
        failures(page, tally, found, known, give)?;
    }
    if !(list && give.gap) {
        page.write_str("\n")?;
    }
    writeln!(
        page,
        "  The full record is in {LOG_FILE}, in the folder you unpacked."
    )?;
    if expected_by.is_some() || starts_again(tally, found, known) {
        page.write_str("  It calls this result \"degraded\", because not every check passed.\n")?;
    } else if Proof::ALL.iter().any(|&proof| !tally.passed(proof)) {
        page.write_str(
            "  It calls this result \"degraded\". START-HERE.txt says how to report it.\n",
        )?;
    } else if not_worked(tally, found).next().is_some() {
        page.write_str("  START-HERE.txt says how to report it.\n")?;
    }
    write!(
        page,
        "  To leave, close this window. If you are asked whether to quit, say yes.
{FULL_SCREEN}
  NEVER use this version for real data.
"
    )
}

#[cfg(test)]
mod tests;
