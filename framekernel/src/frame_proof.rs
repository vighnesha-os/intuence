//! Boot proof of the first frame a program draws on the screen (ADR-0021 G2, G4 and G5; TASKS item 240):
//! `tests/kernel/first-frame`, which the kernel carries in its image, is launched with the display, draws an
//! ocean at dawn (`origin_rendering::first_frame`) and copies it to the screen. The kernel draws the same
//! frame itself and compares it with what it reads from the display.
//!
//! The same program is launched three times:
//!
//! - **Without the display** it finds no entry for it in its start record, which has the other three and no
//!   more (owner item 454). It draws nothing and ends with a code of its own, and every byte of the console's
//!   screen is what it was.
//! - **With the display, and no thread allowed to it:** the launch fails after the display was lent, and the
//!   console has the screen again.
//! - **With the display:** its record has a fourth entry, a memory object with the `map` right alone. Once it
//!   has said that it drew, every pixel on the screen is the frame's, in the display's own order of the colours,
//!   and every byte that is no pixel is zero, as the kernel cleared it. The fourth byte of a pixel means
//!   nothing (owner item 450). The kernel then lets it go: it ends without giving the display back, and the
//!   console has the screen.
//!
//! The time it took to draw, and to copy, are figures that judge nothing (§53).
//!
//! **What this shows, and what it does not.** Both sides draw with the same crate, so a frame that is wrong in
//! that crate is right here. Its own tests and its published CRC are what catch that, and `cargo xtask
//! boot-alpha`, which asks QEMU for its picture of the screen.
//!
//! A machine whose display cannot be lent says why, and has nothing to prove; so does one whose screen is larger
//! than [`MOST_PAGES`]. If the proof fails, the display is not lent in that boot (ADR-0013 R2).
//!
//! **The alpha's build** (`--cfg origin_alpha`, which `cargo xtask boot-alpha` gives) launches the program once
//! more after the verdict, and lets its picture stay for a person to see (`show`). That is all the flag changes.
#![forbid(unsafe_code)]

use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::fmt::{self, Write};

use origin_abi::start::role;
use origin_abi::{Error, Handle, ObjectType, rights};
use origin_frame::display::{DisplayMemory, PixelOrder};
use origin_frame::objref::ObjectRef;

use crate::console::{Console, LENDING};
use crate::cpu::{self, CpuIndex};
use crate::display::{self, NotLent};
use crate::handles::Need;
use crate::ipc::{self, Object};
use crate::launch::{self, Given, ProgramLimits};
use crate::lending::State;
use crate::mapping::Rate;
use crate::process::{BOOT_PROOF_PRINCIPAL, Ending, Limits, MemoryLimits, ObjectLimits, Process};
use crate::program::FIRST_FRAME;
use crate::raster::{Surface, first_frame};
use crate::{memory, sched};

// The program's constants (`tests/kernel/first-frame/src/main.rs`), copied.
const DRAWN: u64 = 0x4452_4157;
const NO_DISPLAY: u64 = 0x4E4F_4E45;

/// The largest display this is proven on, in pages: 1920 by 1200 pixels. The program has the screen mapped twice,
/// its own frame and the display, and a space may have 32 page tables in all.
const MOST_PAGES: u64 = 2250;

/// Seconds the program may take to draw and copy a frame: some millions of uncached writes, on an emulated
/// processor that shares its host.
const PATIENCE: u64 = 60;

/// What the launcher holds: its end of each program's BOOTSTRAP.
const LAUNCHER: Limits = Limits {
    handles: 4,
    channels: 4,
    message_bytes: 64,
    debug_calls: false,
    memory: MemoryLimits::NONE,
    objects: ObjectLimits::NONE,
    // It never runs (ADR-0005 G5, G6).
    threads: 0,
};

/// What the program is given for a display of `pages` pages (ADR-0005 G6): its four start handles and one for its
/// frame, room for its one message, the developer calls, since it reports what its record holds, a frame's memory and
/// two mappings, and `threads`.
fn run(pages: u64, threads: usize) -> ProgramLimits {
    ProgramLimits {
        limits: Limits {
            handles: 5,
            channels: 0,
            message_bytes: 64,
            debug_calls: true,
            memory: MemoryLimits {
                committed: usize::try_from(pages * crate::paging::PAGE).unwrap_or(0),
                mappings: 2,
                changes: Rate {
                    burst: 0,
                    per_second: 1,
                },
            },
            objects: ObjectLimits::NONE,
            threads,
        },
        stack_pages: 8,
    }
}

/// Why a program could not be launched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotLaunched {
    /// The display was not lent to it.
    Display(NotLent),
    /// The launch failed, after the display was lent if `lent`.
    Launch { error: Error, lent: bool },
}

impl fmt::Display for NotLaunched {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Display(why) => write!(f, "it was not lent the display: {why}"),
            Self::Launch { error, .. } => write!(f, "its launch failed with {error:?}"),
        }
    }
}

/// A launched program, and the launcher's end of its channel.
struct Launched<'a> {
    process: ObjectRef<Process>,
    launcher: &'a Process,
    end: Handle,
}

impl Launched<'_> {
    /// The two times it said it took to draw and to copy, in microseconds, if it has said them.
    fn said(&self) -> Option<[u64; 2]> {
        let Ok(ipc::Read::Message { bytes, .. }) =
            ipc::channel_read(&self.launcher.handles, self.end, Need::NOTHING, 16, 0)
        else {
            return None;
        };
        let said = u128::from_le_bytes(bytes.as_slice().try_into().ok()?);
        Some([said as u64 / 1000, (said >> 64) as u64 / 1000])
    }

    /// Lets it go, which it waits for: the launcher's end of its channel is closed. Waits until it has ended and
    /// the console has the screen. If that does not come, the display is taken from it, and the answer says so.
    fn let_go(self, tsc_hz: u64) -> Gone {
        let _ = ipc::handle_close(self.launcher, self.end, Need::NOTHING);
        let over = || self.process.ending().is_some() && with_the_console();
        sched::yield_until(over, tsc_hz, 10);
        // Read before the display is taken back: after that the console has it whatever the program's end did.
        let back = with_the_console();
        if !back {
            let _ = display::recall();
            sched::yield_until(with_the_console, tsc_hz, 10);
        }
        Gone {
            ending: self.process.ending(),
            back,
        }
    }
}

/// What came of letting a program go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gone {
    /// How it ended, if it did.
    ending: Option<Ending>,
    /// Its end gave the console the screen, and the kernel did not have to take it.
    back: bool,
}

impl Gone {
    /// It ended with `code`, its own.
    fn with(&self, code: u64) -> bool {
        self.ending == Some(Ending::Exited(code))
    }
}

/// The console has the screen, and may lend it again.
fn with_the_console() -> bool {
    LENDING.state() == State::Console
}

/// Launches the program from `launcher` on `cpu`, under `run`, with the display if `lend`.
fn launch<'a>(
    com1: &Console,
    launcher: &'a Process,
    run: &ProgramLimits,
    lend: bool,
    cpu: CpuIndex,
) -> Result<Launched<'a>, NotLaunched> {
    let (lent, refused) = (Cell::new(false), Cell::new(None));
    let failed = |error| NotLaunched::Launch {
        error,
        lent: lent.get(),
    };
    let (theirs, ours) = ipc::create_channel(&launcher.account).map_err(failed)?;
    let end = launcher
        .grant(Object::Channel(ours), rights::CHANNEL)
        .map_err(failed)?;
    let to_child = |child: &ObjectRef<Process>| {
        let handle = display::lend_display(child, com1);
        lent.set(handle.is_ok());
        handle.map_err(|why| {
            refused.set(Some(why));
            Error::NotSupported
        })
    };
    let given = Given {
        bootstrap: Some(theirs),
        directory: None,
        display: lend.then_some(&to_child),
        args: &[],
        env: &[],
    };
    let launched = launch::load_program(launcher, &FIRST_FRAME, run)
        .and_then(|loaded| launch::start_program(loaded, given, cpu));
    match launched {
        Ok(launched) => Ok(Launched {
            process: launched.process,
            launcher,
            end,
        }),
        Err(error) => {
            let _ = ipc::handle_close(launcher, end, Need::NOTHING);
            Err(refused
                .get()
                .map_or_else(|| failed(error), NotLaunched::Display))
        }
    }
}

/// What the program reports of its start record: for each entry its role and type, then its rights and that it
/// has a handle.
fn entries(display: bool) -> Vec<u64> {
    let entry = |role: u32, object: ObjectType, rights: u32| {
        [
            u64::from(role) << 32 | object as u64,
            u64::from(rights) | 1 << 32,
        ]
    };
    let mut all = Vec::from([
        entry(role::SELF_PROCESS, ObjectType::Process, rights::PROCESS),
        entry(role::SELF_THREAD, ObjectType::Thread, rights::THREAD),
        entry(role::BOOTSTRAP, ObjectType::Channel, rights::CHANNEL),
    ]);
    if display {
        all.push(entry(role::DISPLAY, ObjectType::MemoryObject, rights::MAP));
    }
    all.concat()
}

/// The frame as it must be on `memory`, its pixels one after another. `None` without the memory for it.
fn expected(memory: &DisplayMemory) -> Option<Vec<u32>> {
    let (width, height) = (
        i32::try_from(memory.width()).ok()?,
        i32::try_from(memory.height()).ok()?,
    );
    let pixels = usize::try_from(memory.width())
        .ok()?
        .checked_mul(usize::try_from(memory.height()).ok()?)?;
    let mut frame = Vec::new();
    frame.try_reserve_exact(pixels).ok()?;
    frame.resize(pixels, 0);
    first_frame(&mut Surface::new(&mut frame, width, height, width)?);
    Some(frame)
}

/// What the words of the display hold, against what they must.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Compared {
    /// Pixels on the screen.
    pixels: usize,
    /// Of them, those that are not the frame's.
    wrong: usize,
    /// Where the first of those is: across, and down.
    first: Option<(usize, usize)>,
    /// Words that are no pixel, and not zero.
    beside: usize,
}

impl Compared {
    /// The whole frame is there, and nothing else is.
    const fn is_the_frame(&self) -> bool {
        self.pixels > 0 && self.wrong == 0 && self.beside == 0
    }
}

/// Compares the display with `frame`, every word of it. The processor takes interrupts between two lines.
fn compare(memory: &DisplayMemory, frame: &[u32]) -> Compared {
    /// The byte that means nothing (owner item 450).
    const COLOURS: u32 = 0x00FF_FFFF;
    let in_order = |pixel: u32| match memory.order() {
        PixelOrder::Bgrx => pixel,
        PixelOrder::Rgbx => pixel.swap_bytes() >> 8,
    };
    let mut seen = Compared::default();
    let (width, line) = (memory.width() as usize, memory.stride() as usize / 4);
    if width == 0 || line == 0 {
        return seen;
    }
    let mut lines = frame.chunks_exact(width);
    for first in (0..memory.words()).step_by(line) {
        // Past the last line of the screen there are none but words that are no pixel.
        let pixels = lines.next().unwrap_or(&[]);
        for across in 0..line.min(memory.words() - first) {
            let found = memory.read(first + across);
            match pixels.get(across) {
                Some(&pixel) => {
                    seen.pixels += 1;
                    if found.map(|word| word & COLOURS) != Some(in_order(pixel) & COLOURS) {
                        seen.wrong += 1;
                        seen.first = seen.first.or(Some((across, first / line)));
                    }
                }
                None => seen.beside += usize::from(found != Some(0)),
            }
        }
        cpu::interrupt_window();
    }
    seen
}

/// A CRC-32 of the display's words. The processor takes interrupts between two pages of them.
fn crc(memory: &DisplayMemory) -> u32 {
    const PAGE_WORDS: usize = crate::paging::PAGE as usize / 4;
    let mut crc = u32::MAX;
    for first in (0..memory.words()).step_by(PAGE_WORDS) {
        for word in first..memory.words().min(first + PAGE_WORDS) {
            crc = crate::gpt::crc32_update(crc, &memory.read(word).unwrap_or(0).to_le_bytes());
        }
        cpu::interrupt_window();
    }
    crc
}

fn verdict(ok: bool) -> &'static str {
    if ok { "" } else { ": first frame failed" }
}

/// The program drew: what the screen held then, what it said it took, and whether its record was as it must be.
struct Drew<'a> {
    program: Launched<'a>,
    micros: [u64; 2],
    compared: Compared,
    record: bool,
}

/// Launches the program with the display, waits until it has drawn, and looks at the screen. It is still there
/// then, and waits to be let go.
fn draw<'a>(
    com1: &Console,
    memory: &DisplayMemory,
    launcher: &'a Process,
    cpu: CpuIndex,
    tsc_hz: u64,
) -> Result<Drew<'a>, NotDrawn> {
    let frame = expected(memory).ok_or(NotDrawn::Memory)?;
    let program =
        launch(com1, launcher, &run(memory.pages(), 1), true, cpu).map_err(NotDrawn::Launch)?;
    let said = RefCell::new(None);
    let done = || {
        if said.borrow().is_none() {
            *said.borrow_mut() = program.said();
        }
        said.borrow().is_some() || program.process.ending().is_some()
    };
    sched::yield_until(done, tsc_hz, PATIENCE);
    let Some(micros) = said.into_inner() else {
        return Err(NotDrawn::Silent(program.let_go(tsc_hz).ending));
    };
    Ok(Drew {
        compared: compare(memory, &frame),
        record: program.process.reports() == entries(true),
        program,
        micros,
    })
}

/// Why there was no frame to look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NotDrawn {
    /// The kernel had no memory to draw the frame in, to compare.
    Memory,
    /// The program was not launched.
    Launch(NotLaunched),
    /// It did not say that it had drawn. How it ended, if it did.
    Silent(Option<Ending>),
}

impl fmt::Display for NotDrawn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Memory => f.write_str("the kernel had no memory for a frame to compare"),
            Self::Launch(why) => why.fmt(f),
            Self::Silent(ending) => {
                write!(
                    f,
                    "it did not say that it had drawn, and ended as {ending:?}"
                )
            }
        }
    }
}

// ------------------------------------------------------------------ the proof's three launches

/// The program without the display.
fn without(
    com1: &mut Console,
    memory: &DisplayMemory,
    launcher: &Process,
    cpu: CpuIndex,
    tsc_hz: u64,
) -> bool {
    let before = crc(memory);
    let launched = launch(com1, launcher, &run(memory.pages(), 1), false, cpu);
    let (ended, back, reports) = launched.map_or((false, false, Vec::new()), |program| {
        sched::yield_until(|| program.process.ending().is_some(), tsc_hz, 10);
        let reports = program.process.reports();
        let gone = program.let_go(tsc_hz);
        (gone.with(NO_DISPLAY), gone.back, reports)
    });
    let unchanged = back && crc(memory) == before;
    let none = reports == entries(false);
    let ok = none && ended && unchanged;
    let _ = writeln!(
        com1,
        "origin-kernel: first frame: without the display the program had three entries in its start record and none for a display: {none}; it ended with its own code: {ended}; the console's screen was unchanged: {unchanged}{}",
        verdict(ok)
    );
    ok
}

/// A launch that fails after the display was lent.
fn cut_short(
    com1: &mut Console,
    memory: &DisplayMemory,
    launcher: &Process,
    cpu: CpuIndex,
    tsc_hz: u64,
) -> bool {
    let failed = launch(com1, launcher, &run(memory.pages(), 0), true, cpu)
        .map(|program| program.let_go(tsc_hz))
        .err();
    let after = failed
        == Some(NotLaunched::Launch {
            error: Error::Limit,
            lent: true,
        });
    let back = with_the_console();
    let ok = after && back;
    let _ = writeln!(
        com1,
        "origin-kernel: first frame: a launch that failed after the display was lent: {after}; the console had the screen again: {back}{}",
        verdict(ok)
    );
    ok
}

/// The program with the display.
fn with(
    com1: &mut Console,
    memory: &DisplayMemory,
    launcher: &Process,
    cpu: CpuIndex,
    tsc_hz: u64,
) -> bool {
    let drew = match draw(com1, memory, launcher, cpu, tsc_hz) {
        Ok(drew) => drew,
        Err(why) => {
            let _ = writeln!(com1, "origin-kernel: first frame: {why}{}", verdict(false));
            return false;
        }
    };
    let seen = drew.compared;
    let held = LENDING.state() == State::Lent;
    let gone = drew.program.let_go(tsc_hz);
    let (ended, back) = (gone.with(DRAWN), gone.back);
    let frame = seen.is_the_frame() && held;
    let ok = frame && drew.record && ended && back;
    let [drawing, copying] = drew.micros;
    let _ = writeln!(
        com1,
        "origin-kernel: first frame: {} drew it, with a fourth entry in its start record, the display, to map and nothing else: {}; {} pixels of {} by {} read from the screen, {} of them not the frame's{}, and {} words beside them not zero: {frame}; it ended with its own code and the display mapped: {ended}; the console had the screen again: {back}{}",
        FIRST_FRAME.name,
        drew.record,
        seen.pixels,
        memory.width(),
        memory.height(),
        seen.wrong,
        First(seen.first),
        seen.beside,
        verdict(ok)
    );
    let _ = writeln!(
        com1,
        "origin-kernel: first frame: drawn in {drawing} us and copied to the screen in {copying} us (figures of this machine; no budget)"
    );
    ok
}

/// Where the first wrong pixel is, if one is.
struct First(Option<(usize, usize)>);

impl fmt::Display for First {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.map_or(Ok(()), |(across, down)| {
            write!(f, " (the first at {across}, {down})")
        })
    }
}

/// Why no frame can be drawn on this machine's screen. It is no failure.
enum NoScreen {
    /// The display cannot be lent.
    Display(NotLent),
    /// It has more than [`MOST_PAGES`].
    Large(u64),
}

impl fmt::Display for NoScreen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Display(why) => why.fmt(f),
            Self::Large(pages) => write!(
                f,
                "the screen has {pages} pages, and the program is proven on one of up to {MOST_PAGES}"
            ),
        }
    }
}

/// The display, if a frame can be drawn on it.
fn drawable() -> Result<&'static DisplayMemory, NoScreen> {
    let memory = display::memory().map_err(NoScreen::Display)?;
    if memory.pages() > MOST_PAGES {
        return Err(NoScreen::Large(memory.pages()));
    }
    Ok(memory)
}

/// The proof, with a leak check of its own. Called from the boot flow with every scheduler running and a
/// random-number generator, after the display's own proof.
pub(crate) fn prove(com1: &mut Console, cpus: &[CpuIndex], bsp: CpuIndex, tsc_hz: u64) -> bool {
    let display = match drawable() {
        Ok(display) => display,
        Err(why) => {
            let _ = writeln!(
                com1,
                "origin-kernel: first frame: {why}; there is nothing to prove"
            );
            return true;
        }
    };
    // Settled first, so that only this proof moves the counts (TASKS item 67).
    let settled_before = sched::settle(tsc_hz);
    let before = memory::stats();
    let cpu = cpus.iter().copied().find(|&c| c != bsp).unwrap_or(bsp);
    let ok = Process::proof(LAUNCHER, (0, 0), BOOT_PROOF_PRINCIPAL).is_some_and(|launcher| {
        let cases = [without, cut_short, with];
        cases.map(|case| case(com1, display, &launcher, cpu, tsc_hz)) == [true; 3]
    });
    let same = || {
        memory::stats().map(|(h, f)| (h.bytes_in_use, f))
            == before.map(|(h, f)| (h.bytes_in_use, f))
    };
    ipc::reap_closed();
    let settled_after = sched::settle(tsc_hz);
    sched::yield_until(same, tsc_hz, 2);
    let back = same() && settled_before.is_ok() && settled_after.is_ok();
    let (heap_now, frames_now) = memory::stats().map_or((0, 0), |(h, f)| (h.bytes_in_use, f));
    // After the counts are read, so that the words' own allocation is not in them.
    let unsettled = sched::not_settled(settled_before, settled_after);
    let (heap_before, frames_before) = before.map_or((0, 0), |(h, f)| (h.bytes_in_use, f));
    let _ = writeln!(
        com1,
        "origin-kernel: first frame: every launched process and all they held are gone: heap {heap_now} bytes (was {heap_before}), {frames_now} free frames (was {frames_before}){unsettled}{}",
        verdict(back)
    );
    let ok = ok && back;
    if !ok {
        display::withhold();
    }
    ok
}

// ------------------------------------------------------------------ the alpha's build

/// Seconds the picture stays (the coordinating session's ruling on TASKS item 240's contract, Q2).
#[cfg(origin_alpha)]
const STAYS: u64 = 8;

/// What became of the picture, for the alpha's last page (TASKS item 255).
#[cfg(origin_alpha)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picture {
    /// A program drew it, every pixel of it was read back from the screen, and it stayed.
    Worked,
    /// It was not tried, since an earlier check failed or could not run.
    NotRun,
    /// This machine has no screen that it can be drawn on.
    NotTested,
    /// The program was not launched, or drew something else, or did not do what it must.
    Failed,
}

#[cfg(origin_alpha)]
impl fmt::Display for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Worked => "worked",
            Self::NotRun => "not run, because the first-frame proof did not pass",
            Self::NotTested => "not tested",
            Self::Failed => "failed",
        })
    }
}

/// Launches the program once more, after the boot's verdict, and lets its picture stay for [`STAYS`] seconds
/// (TASKS item 240). The boot processor's scheduler runs again for it and is then stopped, so the boot flow can
/// halt. Nothing of the verdict changes, whatever comes of it.
#[cfg(origin_alpha)]
pub(crate) fn show(
    flow: origin_frame::trap::Pinned<'_>,
    com1: &mut Console,
    proofs: crate::bootproof::Tally,
) -> Picture {
    let picture = if !proofs.passed(crate::bootproof::Proof::FirstFrame) {
        Picture::NotRun
    } else if sched::start_boot_processor(flow) {
        let picture = shown(com1, crate::time::tsc_hz());
        sched::stop_boot_processor(flow);
        picture
    } else {
        Picture::Failed
    };
    let _ = writeln!(com1, "origin-kernel: alpha: the picture: {picture}");
    picture
}

/// The launch, on the boot processor, which every machine has.
#[cfg(origin_alpha)]
fn shown(com1: &mut Console, tsc_hz: u64) -> Picture {
    let memory = match drawable() {
        Ok(memory) => memory,
        Err(why) => {
            let _ = writeln!(
                com1,
                "origin-kernel: alpha: the picture was not drawn: {why}"
            );
            return Picture::NotTested;
        }
    };
    let Some(launcher) = Process::proof(LAUNCHER, (0, 0), BOOT_PROOF_PRINCIPAL) else {
        let _ = writeln!(
            com1,
            "origin-kernel: alpha: the picture was not drawn: no launcher for it"
        );
        return Picture::Failed;
    };
    let drew = match draw(com1, memory, &launcher, CpuIndex::BOOT, tsc_hz) {
        Ok(drew) => drew,
        Err(why) => {
            let _ = writeln!(
                com1,
                "origin-kernel: alpha: the picture was not drawn: {why}"
            );
            return Picture::Failed;
        }
    };
    let seen = drew.compared;
    let _ = writeln!(
        com1,
        "origin-kernel: alpha: the picture is on the screen for {STAYS} s: {} pixels of {} by {} read back, {} of them not the frame's{}, and {} words beside them not zero",
        seen.pixels,
        memory.width(),
        memory.height(),
        seen.wrong,
        First(seen.first),
        seen.beside
    );
    let over = || drew.program.process.ending().is_some();
    sched::yield_until(over, tsc_hz, STAYS);
    let stayed = !over() && LENDING.state() == State::Lent;
    let gone = drew.program.let_go(tsc_hz);
    let (ended, back) = (gone.with(DRAWN), gone.back);
    if seen.is_the_frame() && stayed && ended && back {
        Picture::Worked
    } else {
        let _ = writeln!(
            com1,
            "origin-kernel: alpha: the picture stayed: {stayed}; the program ended as it must: {ended}; its end gave the console the screen: {back}"
        );
        Picture::Failed
    }
}
