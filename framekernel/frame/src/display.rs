//! The display's memory, as the one thing of a device's that ring 3 may be given (ADR-0021 G1;
//! ADR-0005 Amendment 12; TASKS item 239).
//!
//! [`DisplayMemory`] is made here only, once in a boot, and only from the framebuffer of the boot data
//! the framework read and checked itself ([`crate::early::boot_data`]): a caller names none. This module
//! checks it against the firmware's report and the memory map. [`UserSpace::map_display`]
//! maps that type and nothing else. So the safe kernel above the framework can lend the
//! display, and cannot give a process any other range of physical memory.
//!
//!
//! The kernel's own writes to the framebuffer go through here too ([`FramebufferMemory`], the
//! console's; [`DisplayMemory`], the lender's clear): each lends a [`Drawing`] to a closure, and
//! drops it, which fences what it wrote, once the closure returns. Neither type has another way to
//! write, and no code outside this file can own a drawing, so none can forget one or keep its drop
//! from running (ADR-0021 Amendment 1, the fence rule; `cargo xtask fence-gate` holds every other
//! file to that).
//!
//! [`UserSpace::map_display`]: crate::userspace::UserSpace::map_display
#![forbid(unsafe_code)]

use core::marker::PhantomData;
use core::sync::atomic::{AtomicBool, Ordering};

use origin_boot_info::{MemoryRegion, overlaps_ram};
use origin_paging::PAGE;
use origin_paging::layout::{Lendable, lendable};
pub use origin_paging::layout::{NotLendable, PixelOrder};

use crate::addr::PhysAddr;
use crate::mmio::MmioRegion;

/// The pages of the framebuffer that can be lent: whole pages, every byte of them the display's
/// by the firmware's report, none of them RAM. Neither `Clone` nor `Copy`: there is one.
#[derive(Debug)]
pub struct DisplayMemory {
    found: Lendable,
    /// The kernel's own mapping of the same pages, which stays for the console.
    region: MmioRegion,
}

/// Why there is no display to lend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoDisplay {
    /// The boot data has not been read.
    TooEarly,
    /// What the firmware reported cannot be lent.
    NotLendable(NotLendable),
    /// The memory map says one of its pages is RAM.
    OverlapsRam,
    /// The kernel does not map it where it belongs.
    Misplaced,
    /// It was taken already.
    Taken,
}

/// Whether the display's memory was taken.
static TAKEN: AtomicBool = AtomicBool::new(false);

/// The display's memory, once in a boot: what the kernel lends, and takes back.
///
/// # Errors
///
/// [`NoDisplay`]. One that cannot be lent is refused each time: it is the same one.
pub fn take() -> Result<DisplayMemory, NoDisplay> {
    let boot = crate::early::boot_data().ok_or(NoDisplay::TooEarly)?;
    let framebuffer = &boot.info().framebuffer;
    let found = lendable(framebuffer).map_err(NoDisplay::NotLendable)?;
    // Every page, not only the visible bytes: the rest of the last page is lent too.
    if overlaps_ram(boot.regions(), found.phys, found.bytes) {
        return Err(NoDisplay::OverlapsRam);
    }
    if framebuffer.virtual_base != found.virt {
        return Err(NoDisplay::Misplaced);
    }
    if TAKEN.swap(true, Ordering::AcqRel) {
        return Err(NoDisplay::Taken);
    }
    Ok(DisplayMemory {
        region: crate::vm::display_region(&found),
        found,
    })
}

impl DisplayMemory {
    /// How many pages it is.
    pub const fn pages(&self) -> u64 {
        self.found.bytes / PAGE
    }

    /// How many bytes it is.
    pub const fn bytes(&self) -> u64 {
        self.found.bytes
    }

    /// Pixels in a line.
    pub const fn width(&self) -> u32 {
        self.found.width
    }

    /// Lines.
    pub const fn height(&self) -> u32 {
        self.found.height
    }

    /// Bytes from the start of one line to the start of the next.
    pub const fn stride(&self) -> u32 {
        self.found.stride
    }

    /// The order of a pixel's bytes.
    pub const fn order(&self) -> PixelOrder {
        self.found.order
    }

    /// Its first byte.
    pub(crate) const fn phys(&self) -> PhysAddr {
        PhysAddr::new(self.found.phys)
    }

    /// How many 32-bit words it is.
    pub fn words(&self) -> usize {
        usize::try_from(self.bytes() / 4).unwrap_or(0)
    }

    /// Runs `draw` with the kernel's writes to it through its own mapping, which is
    /// write-combining, and fences them when `draw` returns (ADR-0021 Amendment 1, the fence rule).
    /// `held` is what the writer holds while it writes, the lender's pin to its processor: the
    /// drawing borrows it, so it ends, and fences, before the lender lets go of it (W3).
    pub fn drawing_while<'h, H: ?Sized, R>(
        &self,
        held: &'h mut H,
        draw: impl FnOnce(&mut Drawing<'h>) -> R,
    ) -> R {
        lend(self.region, held, draw)
    }

    /// The 32-bit word `word`, through the kernel's own mapping; `None` past the end.
    pub fn read(&self, word: usize) -> Option<u32> {
        (word < self.words()).then(|| self.region.read32(word * 4))
    }
}

/// The kernel's own mapping of the firmware's framebuffer, as its console draws on it (ADR-0010;
/// ADR-0021 Amendment 1). It has no way to write but [`FramebufferMemory::drawing_while`], so every
/// write of the console's goes through a [`Drawing`], which is fenced when it ends.
#[derive(Clone, Copy, Debug)]
pub struct FramebufferMemory {
    region: MmioRegion,
}

impl FramebufferMemory {
    /// The framebuffer `fb` describes, through the kernel's mapping of it, or `None` if `fb` does
    /// not describe that mapping or names RAM (`vm::framebuffer_region`).
    pub fn of(fb: &origin_boot_info::Framebuffer, regions: &[MemoryRegion]) -> Option<Self> {
        crate::vm::framebuffer_region(fb, regions).map(|region| Self { region })
    }

    /// Runs `draw` with the console's writes to it, and fences them when `draw` returns. `held` is
    /// what the writer holds while it writes, such as the console's lock: the drawing borrows it,
    /// so it ends, and fences, before the writer lets go of it.
    pub fn drawing_while<'h, H: ?Sized, R>(
        &self,
        held: &'h mut H,
        draw: impl FnOnce(&mut Drawing<'h>) -> R,
    ) -> R {
        lend(self.region, held, draw)
    }
}

/// Makes the drawing over `region`, lends it to `draw`, and drops it, which fences, when `draw`
/// returns. The drawing is owned here alone: `draw` has it only by `&mut`, and no function of this
/// file gives one out by value, so no code elsewhere can forget it, put it in a `ManuallyDrop`,
/// leak it in a box, or hand it to a generic function that does (the Founder session's third
/// condition of 2026-12-06). With no `Default` and no other constructor, a `&mut` to it cannot be
/// emptied either: `mem::replace` and `mem::take` need a drawing to put in its place.
fn lend<'h, H: ?Sized, R>(
    region: MmioRegion,
    held: &'h mut H,
    draw: impl FnOnce(&mut Drawing<'h>) -> R,
) -> R {
    let mut drawing = Drawing::over(region, held);
    draw(&mut drawing)
}

/// The kernel's writes to the framebuffer, through its write-combining mapping, for as long as
/// this lives: the only way the kernel writes it ([`FramebufferMemory`], [`DisplayMemory`]). Only
/// this file owns one ([`lend`]); a writer has it by `&mut`, for the length of its closure.
///
/// Dropping it executes SFENCE, so the writes reach the screen before the writer lets go of what
/// it borrowed: the console's lock, or the lender's pin (ADR-0021 Amendment 1, the fence rule). A
/// `break`, a `?`, an early `return` or a branch in the closure ends the closure, and so cannot
/// skip that. A halt or a panic runs no drop (the kernel aborts on a panic): the paths that halt
/// fence themselves, and `cargo xtask fence-gate` lists them.
#[derive(Debug)]
pub struct Drawing<'a> {
    region: MmioRegion,
    held: PhantomData<&'a mut ()>,
}

impl<'a> Drawing<'a> {
    /// Writes through `region` while `_held` is borrowed.
    const fn over<H: ?Sized>(region: MmioRegion, _held: &'a mut H) -> Self {
        Self {
            region,
            held: PhantomData,
        }
    }

    /// Writes the 32-bit word at byte `offset` (nothing past the end, or misaligned).
    pub fn write32(&mut self, offset: usize, value: u32) {
        self.region.write32(offset, value);
    }

    /// Clears `count` 32-bit words from word `first`, as far as there are any.
    pub fn clear(&mut self, first: usize, count: usize) {
        for word in (first..self.region.len() / 4).take(count) {
            self.region.write32(word * 4, 0);
        }
    }
}

impl Drop for Drawing<'_> {
    fn drop(&mut self) {
        // The fence rule (ADR-0021 Amendment 1): every write made through this drawing reaches
        // the screen before what it borrowed is let go.
        crate::cpu::store_fence();
    }
}
