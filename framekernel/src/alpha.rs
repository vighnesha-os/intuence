//! The developer alpha's screen (`--cfg origin_alpha`; TASKS item 255): its pages are what a person sees, and
//! the boot log is drawn as ever, into memory nobody sees, until something ends the boot.
//!
//! **Two pictures.** The console draws the log where every other build draws it, at the same size and by the
//! same code, but into [`LOG`] and not on the screen. So each of its checks runs as it does in every build, and
//! the log on the serial port is the same. The pages (`crate::alpha_page`) are drawn on the screen itself by
//! the boot flow alone, a cell at a time and only the cells that changed: as a check ends
//! ([`recorded`], from `Tally::record`), and once the boot has ended ([`finished`]).
//!
//! **The log is there from its first line.** [`LOG`] is in the kernel's image, not allocated, so the console
//! draws into it as soon as it has a screen, and none of the kernel's lines is ever seen under a page.
//!
//! **A failure is never hidden** ([`reveal`]). A panic, an exception that ends the boot, a refused boot, and
//! every other end that comes before the last page copy the log to the screen: the person sees what any other
//! build shows there, and every line after that goes to the screen. The last report stopped the other processors
//! first and went out on the serial port first (`crate::last_report`). The copy takes no lock and allocates
//! nothing, and is begun once in a boot: a fault inside it ends as a fault in any report does. One case leaves the
//! page, with no X for it: a report that fails in its turn on a processor that has no number yet, since the
//! second failure ends in the framework (`origin_frame::stop::claim`). The record on the serial port has what it
//! had said.
//!
//! **While a process has the display,** or may still reach it, nothing here touches it, as the console does not
//! ([`crate::console::LENDING`]). Its picture is gone from the screen with the page drawn next, which is then
//! drawn whole. Only the boot flow lends the display in this kernel, and only the boot flow draws a page, so none
//! is lent while a page is drawn. A second lender would need a lock here.
//!
//! **What the log says of drawing** is of memory in this build, not of a screen: the times and sections in the
//! lines of `console::prove_sections` are [`LOG`]'s.
//!
//! **Which screens.** One of at most [`LARGEST`] pixels on which a page fits. Any other shows the log, as every
//! other build does.
#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

use origin_frame::cpu::{self, CpuIndex};
use origin_frame::once::SetOnce;
use origin_frame::speculation;
use origin_frame::trap::Pinned;

use crate::alpha_page::{
    self, COLUMNS, Controls, Disk, Filter, Found, Host, Known, Page, ROWS, Stopped,
};
use crate::bootproof::Tally;
use crate::console::{self, Console, FramebufferMemory, LENDING};
use crate::fbconsole::{PixelSink, Screen};
use crate::virtionet::Network;

/// The largest screen that shows the pages: its width and its height. [`LOG`] has a word for each pixel.
const LARGEST: (u32, u32) = (1280, 800);
/// The pixels of the largest screen.
const PIXELS: usize = LARGEST.0 as usize * LARGEST.1 as usize;

/// The log's picture: 4 MB, in this build alone.
static LOG: [AtomicU32; PIXELS] = [const { AtomicU32::new(0) }; PIXELS];

/// What the screen shows: the log, and there are no pages in this boot.
const TODAYS: u8 = 0;
/// The pages.
const PAGES: u8 = 1;
/// The log, since something ended the boot ([`reveal`]).
const REVEALED: u8 = 2;
/// One of these three.
static SHOWS: AtomicU8 = AtomicU8::new(TODAYS);

/// The screen as the pages use it, if it shows them.
static PAGE: SetOnce<(Screen, FramebufferMemory)> = SetOnce::new();
/// What each cell of the pages shows.
static CELLS: [AtomicU8; COLUMNS * ROWS] = [const { AtomicU8::new(0) }; COLUMNS * ROWS];
/// The loans of the display there had been when a page was last drawn whole, and one; 0 before that.
static WHOLE_AT: AtomicU64 = AtomicU64::new(0);
/// Whether there was a network card to test.
static NETWORK_CARD: AtomicBool = AtomicBool::new(false);
/// Who runs this machine.
static HOST: SetOnce<Host> = SetOnce::new();
/// What its processors have of the speculation controls, once all have started.
static CONTROLS: SetOnce<Controls> = SetOnce::new();
/// What its filter for the I/O APIC's interrupts did.
static FILTER: SetOnce<Filter> = SetOnce::new();

/// Pixels written to the screen in one stretch with interrupts off: what the console writes in one.
const SECTION: u32 = 256;

/// What the console draws on.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Surface {
    /// The screen itself.
    Screen(FramebufferMemory),
    /// [`LOG`].
    Log,
}

impl PixelSink for Surface {
    fn write32(&mut self, offset: usize, value: u32) {
        match self {
            Self::Screen(memory) => memory.write32(offset, value),
            Self::Log => {
                if let Some(word) = LOG.get(offset / 4) {
                    word.store(value, Ordering::Relaxed);
                }
            }
        }
    }
}

/// The console has found that it can draw on `screen`: from here on it draws the log elsewhere, and the first
/// page is on the screen, if it can be. Called once, by the boot flow, before the console's first line on it.
pub(crate) fn begin(screen: Screen, memory: FramebufferMemory) {
    if screen.width() <= LARGEST.0
        && screen.height() <= LARGEST.1
        && let Some(page) = screen.for_page(COLUMNS as u32, ROWS as u32)
        && PAGE.set((page, memory)).is_ok()
    {
        let _ = HOST.set(Host::of(cpu::cpuid));
        SHOWS.store(PAGES, Ordering::Release);
        recorded(Tally::new());
    }
}

/// What the console draws on now, in place of the screen.
pub(crate) fn drawn_on((screen, memory): (Screen, FramebufferMemory)) -> (Screen, Surface) {
    if SHOWS.load(Ordering::Acquire) == PAGES {
        (screen.packed(), Surface::Log)
    } else {
        (screen, Surface::Screen(memory))
    }
}

/// What is known of this machine by now, with what its processors have of the `controls`.
fn known(controls: Option<Controls>) -> Known {
    Known::of(HOST.get().copied(), controls, FILTER.get().copied())
}

/// The processors `cpus` have started, and each has recorded what it has of the speculation controls: it must be
/// every processor that the kernel has a place for.
pub(crate) fn speculation(cpus: &[CpuIndex]) {
    let each = cpus.iter().map(|cpu| speculation::recorded(cpu.get()));
    let _ = CONTROLS.set(Controls::of_all(each, cpu::count()));
}

/// The check of the filter for the I/O APIC's interrupts has ended, and what it saw ([`Filter::of`]).
pub(crate) fn filter(other: bool, stopped: [Stopped; 2]) {
    let _ = FILTER.set(Filter::of(other, stopped));
}

/// A check has ended, and `tally` holds what it came to: its dot is on the first page. Until all processors have
/// started, the boot processor stands for them: it has recorded its controls before the first check ends.
pub(crate) fn recorded(tally: Tally) {
    let boot = || Controls::of(speculation::recorded(CpuIndex::BOOT.get()));
    let controls = CONTROLS.get().copied().unwrap_or_else(boot);
    let mut page = Page::new();
    let _ = alpha_page::write_first(&mut page, tally, known(Some(controls)));
    draw(&page);
}

/// What the network card's check came to, for the last page.
pub(crate) fn network(found: Network) {
    NETWORK_CARD.store(found != Network::NothingToTest, Ordering::Relaxed);
}

/// Every check has ended: the picture is shown, and then the last page, which stays. Its result stands in the record
/// too, before the last line of it.
pub(crate) fn finished(flow: Pinned<'_>, com1: &mut Console, tally: Tally) {
    let picture = crate::frame_proof::show(flow, com1, tally);
    let disk = if crate::storage::geometry().is_none() {
        Disk::None
    } else if crate::storage::on_pattern_disk() && crate::storage::writable().is_some() {
        Disk::Written
    } else {
        Disk::ReadOnly
    };
    let found = Found {
        disk,
        network_card: NETWORK_CARD.load(Ordering::Relaxed),
        picture,
    };
    // Here the boot processor stands for no other.
    let known = known(CONTROLS.get().copied());
    let mut page = Page::new();
    let _ = alpha_page::write_last(&mut page, tally, found, known);
    draw(&page);
    let _ = alpha_page::write_recorded(com1, tally, found, known);
}

/// Whether the screen shows the pages, and nobody else has it.
fn ours() -> bool {
    SHOWS.load(Ordering::Acquire) == PAGES && LENDING.state().console_draws()
}

/// Draws what `page` has and the screen does not. The boot flow takes the interrupts that wait between two
/// sections, as between two sections of a line of the console's.
fn draw(page: &Page) {
    let Some(&(screen, mut memory)) = PAGE.get() else {
        return;
    };
    let console = Console::boot_flow();
    let mut go_on = || {
        console.pause();
        ours()
    };
    if !ours() {
        return;
    }
    let loans = crate::display::loans() + 1;
    if WHOLE_AT.load(Ordering::Relaxed) != loans {
        if !screen.blank(&mut memory, SECTION, &mut go_on) {
            return;
        }
        for cell in &CELLS {
            cell.store(b' ', Ordering::Relaxed);
        }
        WHOLE_AT.store(loans, Ordering::Relaxed);
    }
    let cells = (0..).zip(page.cells()).flat_map(|(row, cells)| {
        (0..)
            .zip(cells)
            .map(move |(column, &byte)| (column, row, byte))
    });
    for (shown, (column, row, byte)) in CELLS.iter().zip(cells) {
        if shown.load(Ordering::Relaxed) == byte {
            continue;
        }
        if !screen.put(&mut memory, (column, row), byte, SECTION, &mut go_on) {
            return;
        }
        shown.store(byte, Ordering::Relaxed);
    }
}

/// Copies the log to the screen in place of the page, once in a boot, and has every later line drawn there.
/// The caller has said on the serial port, and so in the log, why the boot ends. Nothing happens if the screen
/// shows no pages, or if a process has it or may still reach it.
pub(crate) fn reveal() {
    // First, so that a fault in here does not begin it again.
    if SHOWS
        .compare_exchange(PAGES, REVEALED, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
        || !LENDING.state().console_draws()
    {
        return;
    }
    if let Some(&(screen, mut memory)) = PAGE.get() {
        screen.copy(&mut memory, |pixel| {
            LOG.get(pixel)
                .map_or(0, |word| word.load(Ordering::Relaxed))
        });
    }
}

/// For a refused boot, which says why and then calls [`reveal`]: the other processors are stopped, so that none
/// draws or goes on, without a word that another build does not say. `com1` waits for no lock for long from here.
pub(crate) fn stop_the_others(com1: &mut Console) {
    crate::cpu::without_interrupts_here(|here| {
        if let Ok(claim) = origin_frame::stop::claim(here) {
            let _ = console::stop_for_report(claim);
        }
    });
    *com1 = Console::urgent();
}
