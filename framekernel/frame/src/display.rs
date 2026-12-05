//! The display's memory, as the one thing of a device's that ring 3 may be given (ADR-0021 G1;
//! ADR-0005 Amendment 12; TASKS item 239).
//!
//! [`DisplayMemory`] is made here only, once in a boot, and only from the framebuffer of the boot data
//! the framework read and checked itself ([`crate::early::boot_data`]): a caller names none. This module
//! checks it against the firmware's report and the memory map. [`UserSpace::map_display`]
//! maps that type and nothing else. So the safe kernel above the framework can lend the
//! display, and cannot give a process any other range of physical memory.
//!
//! [`UserSpace::map_display`]: crate::userspace::UserSpace::map_display
#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicBool, Ordering};

use origin_boot_info::overlaps_ram;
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

    /// Clears `count` 32-bit words from word `first`, as far as there are any, through the
    /// kernel's own mapping. Each is one uncached write, so the caller says how many at a time.
    pub fn clear(&self, first: usize, count: usize) {
        for word in (first..self.words()).take(count) {
            self.region.write32(word * 4, 0);
        }
        // The mapping is write-combining (R&D item 2): the zeros are visible before what follows.
        crate::cpu::store_fence();
    }

    /// The 32-bit word `word`, through the kernel's own mapping; `None` past the end.
    pub fn read(&self, word: usize) -> Option<u32> {
        (word < self.words()).then(|| self.region.read32(word * 4))
    }
}
