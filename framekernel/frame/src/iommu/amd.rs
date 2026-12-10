//! AMD IOMMU (AMD-Vi) DMA and interrupt remapping (CLAUDE.md §32 AMD IOMMU and interrupt
//! remapping, §58 DMA protection; ADR-0007, Proposed; research ledger
//! `docs/research/2026-11-08-amd-vi-iommu.md`), behind the parent module's entry points, so
//! drivers do not change: they attach their device, take DMA pages that come mapped, and
//! program MSI-X entries through `iommu::msi_message`.
//!
//! At boot, when the firmware describes AMD IOMMUs (an ACPI IVRS, no DMAR), after PCIe
//! enumeration and before any driver binds:
//! 1. the IVRS names the IOMMUs and the DeviceIDs each translates (`crate::ivrs`,
//!    checked whole); each IOMMU is taken from its richest IVHD;
//! 2. each IOMMU's capability block is read from its PCI function and its registers are
//!    mapped uncached; the firmware must have left it disabled;
//! 3. a device table reaching the highest DeviceID the IVHD names is built with **every
//!    entry blocking** (ADR-0007 I2): valid with translation information not valid, so
//!    every DMA is target aborted and logged and none passes untranslated; interrupt
//!    remapping valid with fixed and arbitrated interrupts target aborted; of the special
//!    interrupts, only those the firmware asks to pass (the IVRS DTE settings) get through,
//!    except SMIs, which no DTE field controls (Table 10): the firmware's SMI filter does,
//!    and its Control bits are kept as the firmware left them;
//! 4. a command buffer and an event log (one page, 256 entries each) are set and the IOMMU
//!    is enabled — with 128-bit IRTEs and 32-bit x2APIC destinations (GAEn and XTEn) where
//!    it has both GASup and XTSup — then every cache and every device table entry is
//!    invalidated and the completion awaited.
//!
//! A driver then attaches its device ([`attach`]): it gets a domain (an ID from 1, 4-level
//! host page tables, the IOVA window [1 GiB, 2 GiB)) and an interrupt remapping table of its
//! own, and its device table entry turns to translation. Each DMA page is mapped at an IOVA,
//! never at its physical address ([`map`]); unmapping invalidates the page in the IOMMU's
//! translation cache and waits for the completion ([`unmap`]). An MSI-X entry carries only an
//! index into the device's own table; the vector and destination live in the IRTE. Because
//! the table belongs to the device's DTE, no other device can use it: the source check is
//! structural. Faults are read from the event log ([`take_faults`]).
//!
//! Every structure is a zeroed kernel page (or run of pages) kept for ever. The IOMMU snoops
//! page-table walks (DTE SD clear), interrupt-table walks and command reads by definition,
//! and device-table reads with Control.Coherent, set as the IVHD recommends; were it not,
//! device table lines are flushed after each write. The `unsafe` here is volatile access to
//! those structures and their allocation; MMIO goes through the parent's `Regs`.

use alloc::alloc::{Layout, alloc_zeroed};
use alloc::vec::Vec;
use core::fmt::Write;
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering, fence};

use crate::amdvi::{
    self, Capability, Command, Dma, Dte, Event, Features, Interrupts, Irte, MsiMessage, Pages,
    control, reg, status,
};
use crate::bitmap::Bitmap;
use crate::ivrs::{self, Ivrs, Special};
use crate::pci::Address;
use crate::reserved::{self, Reserved, Span};
use crate::sync::SpinLock;
use crate::vtd::{Access, IovaWindow};
use intuence_boot_info::MemoryRegion;

use super::{
    Domain, DomainInfo, Fault, FaultKind, PAGE, Page, Regs, ReservedRange, Route, Source, Tables,
    poll,
};

/// Each ring (command buffer, event log) is one page: 2^8 entries of 16 bytes.
const RING_ORDER: u8 = 8;
const RING_ENTRIES: usize = 1 << RING_ORDER;
/// Each device's interrupt remapping table: 2^8 entries, every one reachable with a fixed
/// message type ([`amdvi::FIXED_INDEXES`]); 16 bytes each at most, so one page.
const IRT_ORDER: u8 = 8;
const IRT_ENTRIES: usize = 1 << IRT_ORDER;
/// Host page-table depth for every domain: 4 levels, 48-bit IOVAs. Every IOMMU supports it
/// (HATS reports at least 4).
const LEVELS: u8 = 4;
/// Commands queued before a completion wait (the ring holds 256).
const BATCH: usize = 120;
/// IOMMUs the kernel drives.
const MAX_UNITS: usize = 8;

/// Zeroed, page-aligned kernel memory the IOMMU reads, kept for ever (the device table).
#[derive(Clone, Copy, Debug)]
struct Region {
    virt: u64,
    phys: u64,
    len: u64,
}

impl Region {
    fn new(len: u64) -> Option<Self> {
        let layout = Layout::from_size_align(usize::try_from(len).ok()?, PAGE as usize).ok()?;
        if len == 0 {
            return None;
        }
        // SAFETY: `layout` has a non-zero size (checked above). The memory is never freed:
        // the IOMMU may read it at any time. A run of frames from the heap is physically
        // contiguous and reached through the direct map, so `to_phys` of its start is the
        // physical start of the whole run.
        let p = unsafe { alloc_zeroed(layout) };
        if p.is_null() {
            return None;
        }
        let virt = p.expose_provenance() as u64;
        Some(Self {
            virt,
            phys: crate::phys::to_phys(virt),
            len,
        })
    }

    fn read64(&self, offset: u64) -> u64 {
        if offset.checked_add(8).is_none_or(|end| end > self.len) || !offset.is_multiple_of(8) {
            return 0;
        }
        let p = ptr::with_exposed_provenance::<u64>((self.virt + offset) as usize);
        // SAFETY: inside this live, never-freed region (checked above), 8-byte aligned. The
        // IOMMU may read it concurrently, so the access is volatile and no reference is made.
        unsafe { p.read_volatile() }
    }

    fn write64(&self, offset: u64, value: u64) {
        if offset.checked_add(8).is_none_or(|end| end > self.len) || !offset.is_multiple_of(8) {
            return;
        }
        let p = ptr::with_exposed_provenance_mut::<u64>((self.virt + offset) as usize);
        // SAFETY: as for `read64`. The region holds device table entries only this module
        // writes.
        unsafe { p.write_volatile(value) };
    }
}

/// One running IOMMU.
struct Unit {
    /// Physical base of its registers (its identity in the IVRS).
    base: u64,
    regs: Regs,
    capability: Capability,
    /// The features used: the register and the IVRS image both report them.
    features: Features,
    efr: u64,
    efr_register: u64,
    efr_image: Option<u64>,
    efr2: u64,
    /// Device-table reads are snooped (Control.Coherent); else entries are flushed.
    coherent: bool,
    table: Region,
    entries: u32,
    commands: Page,
    tail: usize,
    events: Page,
    /// Where COMPLETION_WAIT writes its store data, and the last value used.
    status: Page,
    sequence: u64,
    /// 128-bit IRTEs with 32-bit x2APIC destinations (GAEn and XTEn set).
    wide: bool,
    control: u64,
    next_domain: u32,
    /// Why the command buffer can no longer be trusted: the IOMMU stopped fetching, or a
    /// completion never came. Commands then may sit unfetched in the ring, so nothing more is
    /// written to it (a tail moved past them would overwrite them) and every later command
    /// fails with this reason.
    broken: Option<&'static str>,
}

/// One device's domain.
#[derive(Clone, Debug)]
struct DomainState {
    unit: usize,
    id: u16,
    /// The DeviceID its requests carry (the device table entry used).
    requester: u16,
    at: Address,
    /// Physical address of its top-level page table.
    top: u64,
    window: IovaWindow,
    mapped: u64,
    mapped_ever: u64,
    /// Table pages (the top one included).
    tables: u64,
    /// The IVMD spans identity-mapped for it, never unmapped, which the window keeps clear of.
    identity: Vec<(Span, Access)>,
    /// The IVMD spans never to be mapped for it (IR = IW = 0).
    never: Vec<Span>,
    /// The judged IVMDs its spans come from, for the proofs.
    sources: Vec<ReservedRange>,
}

/// One device's interrupt remapping table.
struct InterruptTable {
    unit: usize,
    requester: u16,
    table: Page,
    used: Bitmap,
}

struct AmdVi {
    ivrs: Ivrs<'static>,
    units: Vec<Unit>,
    domains: Vec<DomainState>,
    interrupts: Vec<InterruptTable>,
    /// Every IVMD, in table order, as bring-up judged it.
    reserved: Vec<ReservedRange>,
    /// An I/O APIC's table lent to another DeviceID by the pin proof, until it returns.
    lent: Option<Lent>,
    /// The pin proof's copy of an I/O APIC's table (TASKS item 296; item 533's reading of F2):
    /// one 4 KiB page, made at the first lend and kept for ever once a device table entry has
    /// named it, its IRTEs cleared after each return.
    copy: Option<Page>,
}

/// The pin proof's lend (TASKS item 296; item 533's reading of F2): interrupt table `table` hangs
/// off DeviceID `to`'s device table entry, whose four words were `before`, while the table's own
/// DeviceID, `device`, whose four words were `own_before`, remaps through the copy. Kept, and with
/// it the lend's guard, until both entries are known written back and invalidated: a lend or a
/// return that fails part-way keeps it for the rest of the boot (the Founder session's R1).
#[derive(Clone, Copy)]
struct Lent {
    table: usize,
    device: u16,
    to: u16,
    before: [u64; 4],
    own_before: [u64; 4],
}

/// Why a write to an entry a lend holds is refused ([`AmdVi::held_by_lend`]).
const HELD: &str =
    "its device table entry is held by a lent interrupt table until the table returns";

/// What the return of a lent table read back (TASKS item 296).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Returned {
    /// The lent DeviceID's whole entry, all 256 bits, as it was before the lend.
    pub lent_restored: bool,
    /// The table's own DeviceID's whole entry, as it was before the lend.
    pub own_restored: bool,
    /// Every IRTE of the copy reads back not present (all zero).
    pub copy_cleared: bool,
}

static AMD: SpinLock<Option<AmdVi>> = SpinLock::new(None);
/// Set once the IOMMUs run; the parent's entry points then come here.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether AMD-Vi drives DMA and interrupt remapping.
pub(super) fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

fn address(id: u16) -> Address {
    let (bus, device, function) = ivrs::bdf(id);
    Address {
        bus,
        device,
        function,
    }
}

fn device_id(at: Address) -> u16 {
    ivrs::device_id(at.bus, at.device, at.function)
}

impl Unit {
    /// The four words of DeviceID `device`'s entry.
    fn dte(&self, device: u16) -> [u64; 4] {
        let at = u64::from(device) * amdvi::DTE_BYTES;
        [0, 8, 16, 24].map(|w| self.table.read64(at + w))
    }

    /// Writes DeviceID `device`'s entry: the words that change, the interrupt word before the
    /// translation words and word 0 (valid, mode, root, permissions) last, so a translation
    /// turns on only once its domain is in place. The caller invalidates the entry.
    fn set_dte(&mut self, device: u16, dte: Dte) -> Result<(), &'static str> {
        if u32::from(device) >= self.entries {
            return Err("the DeviceID lies beyond the device table");
        }
        let new = dte.encode().ok_or("a device table entry does not encode")?;
        let old = self.dte(device);
        let at = u64::from(device) * amdvi::DTE_BYTES;
        for w in [3usize, 2, 1, 0] {
            if old[w] != new[w] {
                self.table.write64(at + 8 * w as u64, new[w]);
                fence(Ordering::SeqCst);
            }
        }
        if !self.coherent {
            super::flush(self.table.virt + at, amdvi::DTE_BYTES);
        }
        Ok(())
    }

    /// Queues `commands` and a COMPLETION_WAIT that stores a new sequence number, then waits
    /// (bounded) until the IOMMU has stored it: every command before it has completed.
    fn submit(&mut self, commands: &[Command]) -> Result<(), &'static str> {
        for chunk in commands.chunks(BATCH) {
            self.submit_batch(chunk)?;
        }
        if commands.is_empty() {
            self.submit_batch(&[])?;
        }
        Ok(())
    }

    fn submit_batch(&mut self, commands: &[Command]) -> Result<(), &'static str> {
        if let Some(why) = self.broken {
            return Err(why);
        }
        // The tail may not reach the head (MMIO 2008h): room for the batch and its wait.
        let head = amdvi::ring_index(self.regs.read64(reg::COMMAND_HEAD)) % RING_ENTRIES;
        let free = (head + RING_ENTRIES - self.tail - 1) % RING_ENTRIES;
        if commands.len() + 1 > free {
            return Err("the command buffer has no room");
        }
        self.sequence = self.sequence.wrapping_add(1).max(1);
        let sequence = self.sequence;
        self.status.write64(0, 0);
        let wait = Command::CompletionWait {
            store: self.status.phys,
            data: sequence,
            flush: true,
        };
        for c in commands.iter().chain(core::iter::once(&wait)) {
            let [lo, hi] = c.encode().ok_or("a command does not encode")?;
            let at = amdvi::ring_offset(self.tail);
            self.commands.write64(at, lo);
            self.commands.write64(at + 8, hi);
            self.tail = (self.tail + 1) % RING_ENTRIES;
        }
        fence(Ordering::SeqCst);
        self.regs
            .write64(reg::COMMAND_TAIL, amdvi::ring_offset(self.tail));
        let mut stopped = false;
        let done = poll(|| {
            stopped = self.regs.read64(reg::STATUS) & status::CMD_BUF_RUN == 0;
            stopped || self.status.read64(0) == sequence
        });
        let why = if self.status.read64(0) == sequence {
            return Ok(());
        } else if stopped {
            "the IOMMU stopped fetching commands (a command it could not run)"
        } else if !done {
            "a command did not complete"
        } else {
            "a completion wait stored the wrong value"
        };
        self.broken = Some(why);
        Err(why)
    }

    /// Reads and clears every event in the log, and restarts logging after an overflow
    /// (§2.5.1); returns the events and whether any were lost.
    fn take_events(&mut self) -> (Vec<Event>, bool) {
        let mut out = Vec::new();
        let tail = amdvi::ring_index(self.regs.read64(reg::EVENT_TAIL)) % RING_ENTRIES;
        let mut head = amdvi::ring_index(self.regs.read64(reg::EVENT_HEAD)) % RING_ENTRIES;
        for _ in 0..RING_ENTRIES {
            if head == tail {
                break;
            }
            let at = amdvi::ring_offset(head);
            if let Some(e) = Event::decode(self.events.read64(at), self.events.read64(at + 8)) {
                out.push(e);
            }
            self.events.write64(at, 0);
            self.events.write64(at + 8, 0);
            head = (head + 1) % RING_ENTRIES;
        }
        self.regs.write64(reg::EVENT_HEAD, amdvi::ring_offset(head));
        let st = self.regs.read64(reg::STATUS);
        let overflow = st & status::EVENT_OVERFLOW != 0;
        if overflow {
            self.regs
                .write64(reg::CONTROL, self.control & !control::EVENT_LOG_EN);
            let _ = poll(|| self.regs.read64(reg::STATUS) & status::EVENT_LOG_RUN == 0);
            self.regs.write64(reg::STATUS, status::EVENT_OVERFLOW);
            self.regs.write64(reg::CONTROL, self.control);
        }
        if st & status::EVENT_LOG_INT != 0 {
            self.regs.write64(reg::STATUS, status::EVENT_LOG_INT);
        }
        (out, overflow)
    }

    /// Turns the IOMMU off again (a later IOMMU failed to come up), leaving the firmware's
    /// own bits as they were.
    fn disable(&self) {
        self.regs
            .write64(reg::CONTROL, self.control & control::FIRMWARE);
    }
}

/// What [`bring_up`] found and did, for the report.
struct Brought {
    unit: Unit,
    stale: usize,
    status: u64,
}

/// What [`probe`] read from an IOMMU before any IOMMU is brought up.
struct Probe {
    regs: Regs,
    capability: Capability,
    efr_register: u64,
    efr2: u64,
    efr: u64,
    features: Features,
    /// The Control bits the firmware owns, as it left them ([`control::FIRMWARE`]).
    firmware: u64,
}

/// Checks the IOMMU `u` and reads what it supports: its capability block (an IOMMU block of
/// a revision this driver knows, holding the register base the IVHD names), its registers
/// (answering, and left disabled by the firmware) and its features, which must include host
/// translation.
fn probe(u: &ivrs::Unit<'static>) -> Result<Probe, &'static str> {
    if u.segment != 0 {
        return Err("PCI segments other than 0 are not supported");
    }
    if u.host_translation_disabled() {
        return Err(
            "its IVHD reports no host address translation (HATDis), so it cannot confine DMA",
        );
    }
    let at = address(u.device_id);
    let config = |offset: u16| {
        let offset = u.capability_offset.checked_add(offset)?;
        super::read_config32(at, offset)
    };
    let header = config(0).ok_or("its capability block cannot be read")?;
    let capability = Capability::decode(header);
    if !capability.is_iommu {
        return Err("its capability offset does not hold an IOMMU capability block");
    }
    if capability.revision > Capability::REVISION {
        return Err("its capability revision is above 1, an interface this driver does not know");
    }
    let low = config(4).ok_or("its capability block cannot be read")?;
    let high = config(8).ok_or("its capability block cannot be read")?;
    if amdvi::capability_base(low, high) != u.base {
        return Err("its capability block holds a register base other than the one the IVHD names");
    }
    let region = crate::vm::map_mmio(crate::addr::PhysAddr::new(u.base), reg::SPAN)
        .map_err(|_| "cannot map its registers")?;
    let regs = Regs { region };
    let control_now = regs.read64(reg::CONTROL);
    if control_now == u64::MAX {
        // Nothing decodes the address: the capability block is not enabled there.
        return Err("its registers do not answer (they read as all ones)");
    }
    if control_now & control::IOMMU_EN != 0 {
        return Err("the firmware left it enabled (taking an IOMMU over is not implemented)");
    }
    let efr_register = if capability.efr {
        regs.read64(reg::EFR)
    } else {
        0
    };
    let efr2 = if capability.efr {
        regs.read64(reg::EFR2)
    } else {
        0
    };
    // A feature is used only if the register and the firmware's image both report it.
    let efr = u.efr.map_or(efr_register, |image| efr_register & image);
    let features = Features::decode(efr);
    if features.host_levels < LEVELS {
        return Err("it does not support 4-level host page tables");
    }
    Ok(Probe {
        regs,
        capability,
        efr_register,
        efr2,
        efr,
        features,
        firmware: control_now & control::FIRMWARE,
    })
}

/// Brings up the IOMMU `u`, probed as `p`: builds the blocking device table, sets the
/// command buffer and event log, enables it and invalidates its caches. `wide` is the IRTE
/// format every IOMMU in the system uses (§2.2.5.2: they must all use the same size).
fn bring_up(u: &ivrs::Unit<'static>, p: Probe, wide: bool) -> Result<Brought, &'static str> {
    let Probe {
        regs,
        capability,
        efr_register,
        efr2,
        efr,
        features,
        firmware,
    } = p;
    let last = u.last_device_id().ok_or("its IVHD lists no devices")?;
    let entries = (u32::from(last) + 1).next_multiple_of(amdvi::DTES_PER_PAGE);
    let table = Region::new(u64::from(entries) * amdvi::DTE_BYTES)
        .ok_or("no memory for its device table")?;
    let coherent = u.coherent();
    let page = || Page::new(true).ok_or("no memory for its structures");
    let mut unit = Unit {
        base: u.base,
        regs,
        capability,
        features,
        efr,
        efr_register,
        efr_image: u.efr,
        efr2,
        coherent,
        table,
        entries,
        commands: page()?,
        tail: 0,
        events: page()?,
        status: page()?,
        sequence: 0,
        wide: wide && features.wide_interrupts(),
        control: firmware,
        next_domain: 1,
        broken: None,
    };
    // Every entry blocks DMA and fixed interrupts; the firmware's pass bits go to the entry
    // the device's requests use (its alias, where it has one).
    let mut settings: Vec<u8> = alloc::vec![0; entries as usize];
    for id in 0..entries {
        if let Some(c) = u.covers(id as u16)
            && let Some(s) = settings.get_mut(usize::from(c.requester))
        {
            *s |= c.dte.0;
        }
    }
    for (id, &setting) in settings.iter().enumerate() {
        let words = Dte {
            dma: Dma::Blocked,
            domain: 0,
            interrupts: Interrupts::Blocked,
            setting,
        }
        .encode()
        .ok_or("a device table entry does not encode")?;
        let at = id as u64 * amdvi::DTE_BYTES;
        for (w, v) in words.iter().enumerate() {
            unit.table.write64(at + 8 * w as u64, *v);
        }
    }
    if !coherent {
        super::flush(unit.table.virt, unit.table.len);
    }
    fence(Ordering::SeqCst);
    let r = &unit.regs;
    // Stale status first: some implementations ignore an event-log base write while
    // EventLogInt is set (QEMU does).
    r.write64(
        reg::STATUS,
        status::EVENT_OVERFLOW | status::EVENT_LOG_INT | status::COM_WAIT_INT,
    );
    r.write64(
        reg::DEVICE_TABLE,
        amdvi::device_table_base(unit.table.phys, entries)
            .ok_or("the device table is misplaced")?,
    );
    r.write64(
        reg::COMMAND_BUFFER,
        amdvi::ring_base(unit.commands.phys, RING_ORDER)
            .ok_or("the command buffer is misplaced")?,
    );
    r.write64(
        reg::EVENT_LOG,
        amdvi::ring_base(unit.events.phys, RING_ORDER).ok_or("the event log is misplaced")?,
    );
    for p in [
        reg::COMMAND_HEAD,
        reg::COMMAND_TAIL,
        reg::EVENT_HEAD,
        reg::EVENT_TAIL,
    ] {
        r.write64(p, 0);
    }
    // No exclusion range: every access is translated and checked.
    r.write64(reg::EXCLUSION_BASE, 0);
    r.write64(reg::EXCLUSION_LIMIT, 0);
    // The firmware's own bits as it left them (its SMI filter above all), the control
    // settings the IVHD recommends, then the enables, in one write (§2.3.1).
    let flags = u64::from(u.flags);
    let recommended = [
        (ivrs::ivhd_flags::HT_TUNNEL, control::HT_TUN_EN),
        (ivrs::ivhd_flags::PASS_PW, control::PASS_PW),
        (ivrs::ivhd_flags::RES_PASS_PW, control::RES_PASS_PW),
        (ivrs::ivhd_flags::ISOC, control::ISOC),
        (ivrs::ivhd_flags::COHERENT, control::COHERENT),
    ]
    .iter()
    .filter(|(f, _)| flags & u64::from(*f) != 0)
    .fold(0, |acc, (_, c)| acc | c);
    let interrupts = if unit.wide {
        control::GA_EN | control::XT_EN
    } else {
        0
    };
    unit.control = firmware
        | recommended
        | interrupts
        | control::EVENT_LOG_EN
        | control::CMD_BUF_EN
        | control::IOMMU_EN;
    unit.regs.write64(reg::CONTROL, unit.control);
    let running = status::CMD_BUF_RUN | status::EVENT_LOG_RUN;
    if !poll(|| unit.regs.read64(reg::STATUS) & running == running) {
        unit.disable();
        return Err("its command buffer or event log did not start");
    }
    // Nothing the IOMMU cached before belongs to this table: invalidate it all — with
    // INVALIDATE_IOMMU_ALL where it exists, and every device table entry and interrupt table
    // one by one in any case. The specification asks for an invalidation only where V or IV
    // was set before a change (§2.2.2.2), so the second is caution about what the firmware
    // left cached; it is also what makes QEMU 11.1 put each device under its entry (it switches a device to
    // translation only on that device's INVALIDATE_DEVTAB_ENTRY), so default deny holds for
    // devices no driver ever attaches.
    let all = features.invalidate_all.then_some(Command::InvalidateAll);
    let flush: Vec<Command> = all
        .into_iter()
        .chain((0..entries).flat_map(|d| {
            [
                Command::InvalidateDevice { device: d as u16 },
                Command::InvalidateInterrupts { device: d as u16 },
            ]
        }))
        .chain(core::iter::once(Command::InvalidatePages {
            domain: 0,
            address: 0,
            pages: Pages::All,
        }))
        .collect();
    if let Err(e) = unit.submit(&flush) {
        unit.disable();
        return Err(e);
    }
    let (stale, _) = unit.take_events();
    let st = unit.regs.read64(reg::STATUS);
    Ok(Brought {
        unit,
        stale: stale.len(),
        status: st,
    })
}

/// Brings up every IOMMU the IVRS (`table`, checked by `firmware::acpi_table`) names.
/// Returns `false` only for a failure.
pub(super) fn init(
    com1: &mut dyn Write,
    table: &'static [u8],
    memory_map: &'static [MemoryRegion],
    registers: Option<&[(u64, u64)]>,
) -> bool {
    let ivrs = match ivrs::parse(table) {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: IOMMU: the IVRS is invalid ({e:?}): IOMMU failed"
            );
            return false;
        }
    };
    let units: Vec<_> = ivrs.units().collect();
    let _ = writeln!(
        com1,
        "intuence-kernel: IOMMU: IVRS revision {}, IVinfo {:#x} (EFR support {}, {}-bit physical and {}-bit virtual addresses, pre-boot DMA protection {}); {} IOMMU(s) in {} IVHD(s), {} memory definition(s)",
        ivrs.revision,
        ivrs.info,
        ivrs.efr_supported(),
        ivrs.physical_bits(),
        ivrs.virtual_bits(),
        ivrs.dma_remap(),
        units.len(),
        ivrs.hardware().count(),
        ivrs.memory().count()
    );
    if units.is_empty() || units.len() > MAX_UNITS {
        let _ = writeln!(
            com1,
            "intuence-kernel: IOMMU: {} IOMMUs (1-{MAX_UNITS} supported): IOMMU failed",
            units.len()
        );
        return false;
    }
    // Every IVMD, judged once (48882 §5.2.2.2; ledger R3–R5): an identity map with its
    // permissions (an exclusion range read and write: the exclusion registers are never
    // used), or a never-map range, for the devices it names that a driver attaches. Host
    // tables reach 48 bits; the platform's physical addresses may reach fewer.
    let width = match ivrs.physical_bits() {
        0 => 48,
        bits => bits.min(48),
    };
    // The IVRS and every other table read so far are lent as references: a writable range over
    // any of them is refused (threat T26).
    let lent = crate::vm::lent_ranges();
    let against = super::Against {
        memory_map,
        registers,
        lent: &lent,
    };
    let mut reserved: Vec<ReservedRange> = ivrs
        .memory()
        .map(|m| {
            super::judge(
                m.offset,
                Source::Ivmd {
                    kind: m.kind,
                    flags: m.flags,
                },
                reserved::from_ivmd(&m),
                width,
                against,
                true,
            )
        })
        .collect();
    super::note_writable(&mut reserved);
    for (r, m) in reserved.iter().zip(ivrs.memory()) {
        let devices = match m.kind {
            // A never-map range for every peripheral keeps its pages from every device, on
            // every IOMMU (ADR-0007 Amendment 2, R6).
            ivrs::kind::IVMD_ALL if m.never_mapped() => {
                alloc::string::String::from("every device in the system, on every IOMMU")
            }
            ivrs::kind::IVMD_ALL => {
                alloc::format!("every device of the IOMMU at {:#x}", m.unit_base)
            }
            ivrs::kind::IVMD_DEVICE => alloc::format!(
                "for DeviceID {:#06x} ({}) in segment {}",
                m.device_id,
                address(m.device_id),
                m.segment
            ),
            _ => alloc::format!(
                "for DeviceIDs {:#06x}-{:#06x} in segment {}",
                m.device_id,
                m.last_device_id,
                m.segment
            ),
        };
        super::report_range(com1, r, &devices);
    }
    // Every IOMMU is probed before any is enabled: all of them must read IRTEs of one size
    // (§2.2.5.2), so 128-bit entries with x2APIC destinations are used only if every one can.
    let mut probes: Vec<Probe> = Vec::with_capacity(units.len());
    for (i, u) in units.iter().enumerate() {
        let entries = u.entries().count();
        let _ = write!(
            com1,
            "intuence-kernel: IOMMU: unit {i} at {:#x} (segment {}, IVHD type {:#x} of {}, IOMMU function {}, capability at {:#x}): {entries} device entr{} up to DeviceID {:#06x}",
            u.base,
            u.segment,
            u.kind,
            ivrs.hardware().filter(|v| v.base == u.base).count(),
            address(u.device_id),
            u.capability_offset,
            if entries == 1 { "y" } else { "ies" },
            u.last_device_id().unwrap_or(0)
        );
        for e in u.entries() {
            if let ivrs::DeviceEntry::Special {
                variety: Special::IoApic,
                handle,
                id,
                ..
            } = e
            {
                let _ = write!(com1, ", I/O APIC {handle} (DeviceID {id:#06x})");
            }
        }
        let _ = writeln!(com1);
        match probe(u) {
            Ok(p) => probes.push(p),
            Err(why) => {
                let _ = writeln!(
                    com1,
                    "intuence-kernel: IOMMU: unit {i}: {why}: IOMMU failed"
                );
                return false;
            }
        }
    }
    let wide = probes.iter().all(|p| p.features.wide_interrupts());
    let mut running: Vec<Unit> = Vec::with_capacity(units.len());
    for (i, (u, p)) in units.iter().zip(probes).enumerate() {
        match bring_up(u, p, wide) {
            Ok(b) => {
                let n = &b.unit;
                let f = n.features;
                let _ = writeln!(
                    com1,
                    "intuence-kernel: IOMMU: unit {i}: AMD-Vi capability revision {}, IOTLB {}, not-present entries cached {}; EFR {:#x} (register {:#x}, IVRS image {}): x2APIC {}, guest APIC {}, INVALIDATE_IOMMU_ALL {}, {}-level host tables, performance counters {}; EFR2 {:#x}: {} interrupts per function",
                    n.capability.revision,
                    n.capability.iotlb,
                    n.capability.not_present_cached,
                    n.efr,
                    n.efr_register,
                    match n.efr_image {
                        Some(v) => alloc::format!("{v:#x}"),
                        None => alloc::string::String::from("none"),
                    },
                    f.x2apic,
                    f.guest_apic,
                    f.invalidate_all,
                    f.host_levels,
                    f.counters,
                    n.efr2,
                    amdvi::interrupts_per_function(n.efr2)
                );
                let _ = writeln!(
                    com1,
                    "intuence-kernel: IOMMU: unit {i}: device table of {} entries at {:#x}, every entry blocking DMA and fixed interrupts; command buffer and event log on (256 entries each); {}; translation on (control {:#x}, status {:#x}){}: every device's DMA is blocked until its driver attaches it; caches invalidated ({}); {} stale event(s) cleared",
                    n.entries,
                    n.table.phys,
                    if n.wide {
                        "interrupt remapping per device (128-bit entries, 32-bit x2APIC destinations)"
                    } else {
                        "interrupt remapping per device (32-bit entries, 8-bit xAPIC destinations)"
                    },
                    n.control,
                    b.status,
                    if n.regs.read64(reg::CONTROL) & control::IOMMU_EN != 0 {
                        ""
                    } else {
                        ": IOMMU failed"
                    },
                    if f.invalidate_all {
                        "INVALIDATE_IOMMU_ALL, then every device table entry and interrupt table"
                    } else {
                        "every device table entry and interrupt table"
                    },
                    b.stale
                );
                running.push(b.unit);
            }
            Err(why) => {
                // The IOMMUs already running would block every driver's DMA with nobody to
                // attach devices to them: turn them off again.
                for u in &running {
                    u.disable();
                }
                let _ = writeln!(
                    com1,
                    "intuence-kernel: IOMMU: unit {i}: {why}: IOMMU failed"
                );
                return false;
            }
        }
    }
    // A unit that runs its queues but never latched IOMMU_EN translates nothing, so the status
    // comes from the control register, as VT-d's comes from GSTS.TE.
    if !running
        .iter()
        .all(|u| u.regs.read64(reg::CONTROL) & control::IOMMU_EN != 0)
    {
        for u in &running {
            u.disable();
        }
        let _ = writeln!(
            com1,
            "intuence-kernel: IOMMU: a unit did not turn translation on: IOMMU failed"
        );
        return false;
    }
    crate::cpu::without_interrupts(|| {
        *AMD.lock() = Some(AmdVi {
            ivrs,
            units: running,
            domains: Vec::new(),
            interrupts: Vec::new(),
            reserved,
            lent: None,
            copy: None,
        });
    });
    ACTIVE.store(true, Ordering::Release);
    true
}

/// Writes `copy` as interrupt table `from` without IRTE `skip`, which it leaves not present (the
/// pin proof's copy; TASKS item 296). Each 128-bit entry's high word is written first, so RemapEn,
/// in the low word, is the last. Returns how many present IRTEs it copied.
fn copy_table(from: Page, copy: Page, wide: bool, skip: u16) -> usize {
    let mut present = 0;
    for i in 0..IRT_ENTRIES as u64 {
        let keep = i != u64::from(skip);
        if wide {
            let (lo, hi) = (from.read64(16 * i), from.read64(16 * i + 8));
            let (lo, hi) = if keep { (lo, hi) } else { (0, 0) };
            copy.write64(16 * i, 0);
            fence(Ordering::SeqCst);
            copy.write64(16 * i + 8, hi);
            fence(Ordering::SeqCst);
            copy.write64(16 * i, lo);
            present += usize::from(Irte::decode_wide([lo, hi], true).is_some());
        } else {
            let v = if keep { from.read32(4 * i) } else { 0 };
            copy.write32(4 * i, v);
            present += usize::from(Irte::decode_basic(v).is_some());
        }
    }
    present
}

/// Whether `copy` reads back as interrupt table `from` without IRTE `skip`, entry by entry.
fn copy_matches(from: Page, copy: Page, wide: bool, skip: u16) -> bool {
    (0..IRT_ENTRIES as u64).all(|i| {
        let keep = i != u64::from(skip);
        if wide {
            let want = if keep {
                [from.read64(16 * i), from.read64(16 * i + 8)]
            } else {
                [0, 0]
            };
            [copy.read64(16 * i), copy.read64(16 * i + 8)] == want
        } else {
            copy.read32(4 * i) == if keep { from.read32(4 * i) } else { 0 }
        }
    })
}

/// Clears every IRTE of `table`: RemapEn first, in the low word.
fn clear_table(table: Page, wide: bool) {
    for i in 0..IRT_ENTRIES as u64 {
        if wide {
            table.write64(16 * i, 0);
            fence(Ordering::SeqCst);
            table.write64(16 * i + 8, 0);
        } else {
            table.write32(4 * i, 0);
        }
    }
}

/// Whether every IRTE of `table` reads back zero.
fn table_is_clear(table: Page, wide: bool) -> bool {
    (0..IRT_ENTRIES as u64).all(|i| {
        if wide {
            table.read64(16 * i) == 0 && table.read64(16 * i + 8) == 0
        } else {
            table.read32(4 * i) == 0
        }
    })
}

impl AmdVi {
    /// The running IOMMU that translates `at`, and how it sees the device. A function whose
    /// requests carry a special device's DeviceID is refused (TASKS item 296, Q3): it would
    /// share that device's interrupt table, the I/O APIC's among them.
    fn resolve(&self, at: Address) -> Result<(usize, ivrs::Coverage), &'static str> {
        let (u, c) = self.ivrs.function(0, device_id(at)).map_err(|e| match e {
            ivrs::FunctionError::NotTranslated => "no IOMMU translates this device",
            ivrs::FunctionError::SharesSpecial => {
                "its requests carry the DeviceID the IVRS gives a special device (an I/O APIC or an HPET), whose interrupt table it would share"
            }
        })?;
        let ui = self
            .units
            .iter()
            .position(|x| x.base == u.base)
            .ok_or("its IOMMU is not running")?;
        Ok((ui, c))
    }

    /// Whether `requester`'s entry on unit `ui` is one of the two a lend holds: the lending
    /// device's, on the copy, or the DeviceID lent to. Neither entry is written again, and no
    /// IRTE of the lent table changes ([`AmdVi::write_irte`]), until the table returns: no route
    /// changes while it is lent (owner item 533, F2's reading, condition 1).
    fn held_by_lend(&self, ui: usize, requester: u16) -> bool {
        self.lent.as_ref().is_some_and(|l| {
            self.interrupts.get(l.table).is_some_and(|t| t.unit == ui)
                && (requester == l.device || requester == l.to)
        })
    }

    /// The interrupt remapping table of `requester` on unit `ui`, made on first use: the
    /// device table entry then remaps fixed and arbitrated interrupts through it.
    fn interrupt_table(&mut self, ui: usize, requester: u16) -> Result<usize, &'static str> {
        if let Some(i) = self
            .interrupts
            .iter()
            .position(|t| t.unit == ui && t.requester == requester)
        {
            return Ok(i);
        }
        if self.held_by_lend(ui, requester) {
            return Err(HELD);
        }
        let unit = self.units.get_mut(ui).ok_or("no unit")?;
        let table = Page::new(true).ok_or("no memory for an interrupt remapping table")?;
        let mut dte = Dte::decode(unit.dte(requester))
            .ok_or("its device table entry is not this kernel's")?;
        dte.interrupts = Interrupts::Remapped {
            table: table.phys,
            order: IRT_ORDER,
        };
        unit.set_dte(requester, dte)?;
        unit.submit(&[
            Command::InvalidateInterrupts { device: requester },
            Command::InvalidateDevice { device: requester },
        ])?;
        self.interrupts.push(InterruptTable {
            unit: ui,
            requester,
            table,
            used: Bitmap::new(IRT_ENTRIES),
        });
        Ok(self.interrupts.len() - 1)
    }

    /// The IVMDs that apply to the function at `at`, on unit `ui`, whose requests carry
    /// `requester` (ledger R5): all must have passed bring-up's checks.
    fn ranges_for(
        &self,
        ui: usize,
        at: Address,
        requester: u16,
    ) -> Result<(Vec<Reserved>, Vec<ReservedRange>), &'static str> {
        let base = self.units.get(ui).ok_or("no unit")?.base;
        let mut ranges = Vec::new();
        let mut sources = Vec::new();
        for m in self.ivrs.memory_for(base, 0, device_id(at), requester) {
            let judged = self
                .reserved
                .iter()
                .find(|j| j.offset == m.offset)
                .ok_or("its memory definitions were not judged")?;
            if judged.verdict.is_err() {
                return Err(
                    "the firmware names a memory range for it (IVMD) that the kernel does not trust (see the IOMMU's boot report)",
                );
            }
            ranges.extend(judged.range);
            sources.push(*judged);
        }
        Ok((ranges, sources))
    }

    fn attach(&mut self, at: Address) -> Result<Domain, &'static str> {
        let (ui, c) = self.resolve(at)?;
        let requester = c.requester;
        if self.held_by_lend(ui, requester) {
            return Err(HELD);
        }
        let (ranges, sources) = self.ranges_for(ui, at, requester)?;
        let identity = reserved::merge(&ranges).map_err(
            |_| "its memory definitions ask for a page to be both mapped and never mapped",
        )?;
        reserved::bounded(&identity).map_err(|_| {
            "its memory definitions hold more pages than the kernel identity-maps for one device"
        })?;
        let never = reserved::never_mapped(&ranges);
        if let Some(i) = self
            .domains
            .iter()
            .position(|d| d.unit == ui && d.requester == requester)
        {
            // A device that shares its requester (an alias) with one attached before shares
            // its domain, which must already hold everything this one's ranges ask.
            let d = self.domains.get(i).ok_or("no such domain")?;
            if !reserved::includes(&d.identity, &identity)
                || never.iter().any(|n| !d.never.contains(n))
            {
                return Err(
                    "it shares its requester with a device attached without its memory definitions",
                );
            }
            return Ok(Domain(i));
        }
        self.interrupt_table(ui, requester)?;
        let unit = self.units.get_mut(ui).ok_or("no unit")?;
        let domain =
            u16::try_from(unit.next_domain).map_err(|_| "its IOMMU has no free domain ID")?;
        let top = Page::new(true).ok_or("no memory for a page table")?;
        // The identity maps before the entry translates, so the device never sees its domain
        // without them (ledger R1), each with the IVMD's own permissions (R4). Until the device
        // table entry is written nothing the IOMMU reads names these tables, so a failure gives
        // every page back (review L4).
        let mut tables = Tables::new(true);
        let fail = |tables: Tables, why: &'static str| {
            tables.give_back();
            top.give_back();
            Err(why)
        };
        for &(span, access) in &identity {
            let mut page = span.base;
            while page < span.end {
                if amdvi::map(&mut tables, top.phys, LEVELS, page, page, access).is_err() {
                    return fail(tables, "a reserved page could not be identity-mapped");
                }
                page += PAGE;
            }
        }
        let made = tables.count();
        let Some(mut dte) = Dte::decode(unit.dte(requester)) else {
            return fail(tables, "its device table entry is not this kernel's");
        };
        dte.domain = domain;
        dte.dma = Dma::Translated {
            root: top.phys,
            levels: LEVELS,
        };
        // The pages are the domain's from here on: the entry names them.
        drop(tables);
        // Consumed before the entry names it: an attach that fails below may have left the
        // device table entry naming it, and that domain ID must never go to another device.
        unit.next_domain += 1;
        unit.set_dte(requester, dte)?;
        unit.submit(&[
            Command::InvalidateDevice { device: requester },
            Command::InvalidatePages {
                domain,
                address: 0,
                pages: Pages::All,
            },
        ])?;
        self.domains.push(DomainState {
            unit: ui,
            id: domain,
            requester,
            at,
            top: top.phys,
            window: IovaWindow::new(amdvi::IOVA_BASE, amdvi::IOVA_END),
            mapped: 0,
            mapped_ever: 0,
            tables: 1 + made,
            identity,
            never,
            sources,
        });
        Ok(Domain(self.domains.len() - 1))
    }

    fn map(&mut self, d: Domain, phys: u64) -> Result<u64, &'static str> {
        let dom = self.domains.get_mut(d.0).ok_or("no such domain")?;
        // An IVMD with IR = IW = 0: never mapped into this device's address space (R4).
        if !reserved::may_map(&dom.never, phys) {
            return Err("the firmware forbids mapping this page for the device (IVMD)");
        }
        let unit = self.units.get_mut(dom.unit).ok_or("no unit")?;
        let holes = super::holes(&dom.identity);
        let iova = dom
            .window
            .alloc_skipping(1, &holes)
            .ok_or("the domain's IOVA window is full")?;
        let mut tables = Tables::new(true);
        amdvi::map(&mut tables, dom.top, LEVELS, iova, phys, Access::READ_WRITE)
            .map_err(|_| "the page could not be mapped")?;
        dom.tables += tables.count();
        dom.mapped += 1;
        dom.mapped_ever += 1;
        if unit.capability.not_present_cached {
            // The IOMMU may have cached entries while they were not present (NpCache). A new
            // table page made a directory entry present too, and only an invalidation with
            // PDE set covers directory entries (§2.4.3): then the whole domain's, as the one
            // with a range wide enough under every new entry.
            let pages = if tables.count() > 0 {
                Pages::All
            } else {
                Pages::One
            };
            unit.submit(&[Command::InvalidatePages {
                domain: dom.id,
                address: iova,
                pages,
            }])?;
        } else {
            fence(Ordering::SeqCst);
        }
        Ok(iova)
    }

    fn unmap(&mut self, d: Domain, iova: u64) -> Result<u64, &'static str> {
        let dom = self.domains.get_mut(d.0).ok_or("no such domain")?;
        if !reserved::may_unmap(&dom.identity, iova) {
            return Err("an identity-mapped reserved page is never unmapped");
        }
        let unit = self.units.get_mut(dom.unit).ok_or("no unit")?;
        let mut tables = Tables::new(true);
        let phys = amdvi::unmap(&mut tables, dom.top, LEVELS, iova)
            .map_err(|_| "the page was not mapped")?;
        dom.mapped -= 1;
        // The translation cache may still hold the page: invalidate it, and wait, before the
        // page is reused.
        unit.submit(&[Command::InvalidatePages {
            domain: dom.id,
            address: iova,
            pages: Pages::One,
        }])?;
        Ok(phys)
    }

    /// Writes IRTE `index` of interrupt table `ti` (`None`: RemapEn clear) and invalidates the
    /// device's cached interrupt information.
    fn write_irte(
        &mut self,
        ti: usize,
        index: u16,
        entry: Option<Irte>,
    ) -> Result<(), &'static str> {
        if self.lent.as_ref().is_some_and(|l| l.table == ti) {
            return Err("its table is lent: no IRTE of it changes until the table returns");
        }
        let t = self.interrupts.get(ti).ok_or("no interrupt table")?;
        let unit = self.units.get_mut(t.unit).ok_or("no unit")?;
        if usize::from(index) >= IRT_ENTRIES {
            return Err("no such interrupt table entry");
        }
        if unit.wide {
            let at = 16 * u64::from(index);
            match entry {
                Some(e) => {
                    let [lo, hi] = e.encode_wide(true).ok_or("the vector is reserved")?;
                    // RemapEn is in the low word: written last.
                    t.table.write64(at + 8, hi);
                    fence(Ordering::SeqCst);
                    t.table.write64(at, lo);
                }
                None => {
                    t.table.write64(at, 0);
                    fence(Ordering::SeqCst);
                    t.table.write64(at + 8, 0);
                }
            }
        } else {
            let value = match entry {
                Some(e) => e.encode_basic().ok_or(
                    "the destination needs x2APIC interrupt remapping, or the vector is reserved",
                )?,
                None => 0,
            };
            t.table.write32(4 * u64::from(index), value);
        }
        let requester = t.requester;
        unit.submit(&[Command::InvalidateInterrupts { device: requester }])
    }

    /// A new IRTE index in `at`'s interrupt table, and the table.
    fn alloc_irte(&mut self, at: Address) -> Result<(usize, u16), &'static str> {
        let (ui, c) = self.resolve(at)?;
        let ti = self.interrupt_table(ui, c.requester)?;
        let t = self.interrupts.get_mut(ti).ok_or("no interrupt table")?;
        let index = t
            .used
            .alloc()
            .ok_or("the device's interrupt remapping table is full")?;
        Ok((ti, index as u16))
    }

    fn route(&mut self, at: Address, apic: u32, vector: u8) -> Result<MsiMessage, &'static str> {
        let (ti, index) = self.alloc_irte(at)?;
        let message = amdvi::remapped_msi(index).ok_or("no fixed-type index left")?;
        if let Err(e) = self.write_irte(
            ti,
            index,
            Some(Irte {
                vector,
                destination: apic,
            }),
        ) {
            if let Some(t) = self.interrupts.get_mut(ti) {
                t.used.clear(usize::from(index));
            }
            return Err(e);
        }
        Ok(message)
    }

    /// IRTE `index` of interrupt table `ti` as the table holds it now; `None` if it is not
    /// present or not one this kernel writes.
    fn read_irte(&self, ti: usize, index: u16) -> Option<Irte> {
        let t = self.interrupts.get(ti)?;
        if usize::from(index) >= IRT_ENTRIES {
            return None;
        }
        if self.units.get(t.unit)?.wide {
            let at = 16 * u64::from(index);
            Irte::decode_wide([t.table.read64(at), t.table.read64(at + 8)], true)
        } else {
            Irte::decode_basic(t.table.read32(4 * u64::from(index)))
        }
    }

    /// Routes an edge-triggered pin of the I/O APIC whose MADT ID is `ioapic` (TASKS item 296;
    /// owner item 533): the DeviceID of its one IVRS special device entry, on the IOMMU that
    /// entry belongs to, gets an interrupt table of its own ([`AmdVi::interrupt_table`]: its
    /// device table entry keeps DMA blocked and turns to IntCtl 10b), and IRTE `vector` there
    /// sends `vector` to the processor with x2APIC ID `apic`. Returns the table, the DeviceID
    /// and the entry.
    fn route_ioapic_pin(
        &mut self,
        ioapic: u8,
        apic: u32,
        vector: u8,
        level: bool,
    ) -> Result<(usize, u16, Irte), &'static str> {
        let index = crate::amdvi::ioapic_pin_index(vector, level)?;
        let (u, id, _) = self.ivrs.io_apic(ioapic).map_err(|e| match e {
            ivrs::SpecialError::NotListed => {
                "no special device entry of the IVRS names this I/O APIC"
            }
            ivrs::SpecialError::ListedTwice => "the IVRS names this I/O APIC more than once",
        })?;
        if u.segment != 0 {
            return Err("its IOMMU is not in PCI segment 0");
        }
        let ui = self
            .units
            .iter()
            .position(|x| x.base == u.base)
            .ok_or("its IOMMU is not running")?;
        let ti = self.interrupt_table(ui, id)?;
        let entry = Irte {
            vector,
            destination: apic,
        };
        let t = self.interrupts.get_mut(ti).ok_or("no interrupt table")?;
        if !t.used.set(usize::from(index)) {
            return Err(
                "the I/O APIC's IRTE for this vector is taken: two of its pins ask for one vector",
            );
        }
        if let Err(why) = self.write_irte(ti, index, Some(entry)) {
            // The entry may be present in memory: free its slot only once it is cleared.
            if self.write_irte(ti, index, None).is_ok()
                && let Some(t) = self.interrupts.get_mut(ti)
            {
                t.used.clear(usize::from(index));
            }
            return Err(why);
        }
        Ok((ti, id, entry))
    }

    /// The device table entry of `device`, which interrupt table `ti` belongs to, read back
    /// whole for the pin proof (owner item 533, F5).
    fn pin_device(&self, ti: usize, device: u16) -> Result<super::PinDevice, &'static str> {
        let t = self.interrupts.get(ti).ok_or("no interrupt table")?;
        if t.requester != device {
            return Err("the table is not that DeviceID's");
        }
        let unit = self.units.get(t.unit).ok_or("no unit")?;
        if u32::from(device) >= unit.entries {
            return Err("the DeviceID lies beyond the device table");
        }
        let firmware = self
            .ivrs
            .units()
            .find(|u| u.base == unit.base)
            .and_then(|u| {
                u.entries().find_map(|e| match e {
                    ivrs::DeviceEntry::Special { id, dte, .. } if id == device => Some(dte.0),
                    _ => None,
                })
            })
            .ok_or("no special device entry names the DeviceID")?;
        let dte = Dte::decode(unit.dte(device));
        Ok(super::PinDevice {
            dma_blocked: dte.is_some_and(|d| d.dma == Dma::Blocked && d.domain == 0),
            remaps_through_table: dte.is_some_and(|d| {
                d.interrupts
                    == Interrupts::Remapped {
                        table: t.table.phys,
                        order: IRT_ORDER,
                    }
            }),
            setting: dte.map_or(0, |d| d.setting),
            firmware: firmware & !0x08,
        })
    }

    /// A DeviceID on unit `ui`, other than `device`, to lend `device`'s interrupt table to for the
    /// pin proof (owner item 533, F3): the first above `device`, else below it, that lies in the
    /// device table, that no domain and no interrupt table of this kernel names, that is no special
    /// device's and no IOMMU's own, and whose entry is still bring-up's (DMA and fixed interrupts
    /// blocked, domain 0). Bus mastering is off for every function the kernel did not attach
    /// (ADR-0007 I12), so nothing behind such a DeviceID sends, unless it forges requester IDs
    /// (F4).
    fn spare_device(&self, ui: usize, device: u16) -> Option<u16> {
        let unit = self.units.get(ui)?;
        let segment = self.ivrs.units().find(|u| u.base == unit.base)?.segment;
        let last = u16::try_from(unit.entries.checked_sub(1)?).ok()?;
        let free = |id: u16| {
            !self
                .domains
                .iter()
                .any(|d| d.unit == ui && d.requester == id)
                && !self
                    .interrupts
                    .iter()
                    .any(|t| t.unit == ui && t.requester == id)
                && !self.ivrs.is_special(segment, id)
                && !self
                    .ivrs
                    .units()
                    .any(|u| u.segment == segment && u.device_id == id)
                && Dte::decode(unit.dte(id)).is_some_and(|d| {
                    d.dma == Dma::Blocked && d.domain == 0 && d.interrupts == Interrupts::Blocked
                })
        };
        let above = device.checked_add(1).filter(|&first| first <= last);
        above
            .into_iter()
            .flat_map(|first| first..=last)
            .chain(0..device)
            .find(|&id| free(id))
    }

    /// For the pin proof's step 4 (TASKS item 296; owner item 533, F2, and the Founder session's
    /// reading of it, form (a)): interrupt table `ti`, which belongs to DeviceID `device` (the I/O
    /// APIC's), is lent, its present IRTEs included, to another DeviceID, while `device` remaps
    /// through a copy of it that holds every IRTE but `index`, the pin's. So the pin's messages,
    /// which carry `device`, find `index` not present, though a table where it is present hangs
    /// off another DeviceID; and every other pin of the I/O APIC (the keyboard's) is served by the
    /// copy as before.
    ///
    /// Under the AMD-Vi lock, so no route changes meanwhile: the copy is written and compared
    /// entry by entry before any device table entry names it. Then each of the two entries
    /// changes in one 64-bit write, its interrupt word (§2.2.2.2), and INVALIDATE_DEVTAB_ENTRY
    /// and INVALIDATE_INTERRUPT_TABLE for both DeviceIDs end with a COMPLETION_WAIT, before this
    /// returns. Returns the DeviceID lent to and how many present IRTEs the copy holds.
    ///
    /// A lend that fails part-way writes both entries back. If that write-back completes, the
    /// copy is cleared; if it does not, the lend is recorded, so its guard holds for the boot.
    fn lend_table(
        &mut self,
        ti: usize,
        device: u16,
        index: u16,
    ) -> Result<(u16, usize), &'static str> {
        if self.lent.is_some() {
            return Err("a table is lent already");
        }
        if usize::from(index) >= IRT_ENTRIES {
            return Err("no such interrupt table entry");
        }
        let t = self.interrupts.get(ti).ok_or("no interrupt table")?;
        if t.requester != device {
            return Err("the table is not that DeviceID's");
        }
        let (ui, original) = (t.unit, t.table);
        let to = self
            .spare_device(ui, device)
            .ok_or("no DeviceID in the device table is free to lend it to")?;
        let copy = match self.copy {
            Some(c) => c,
            None => {
                let c = Page::new(true).ok_or("no memory for the table's copy")?;
                self.copy = Some(c);
                c
            }
        };
        let unit = self.units.get_mut(ui).ok_or("no unit")?;
        let (before, own_before) = (unit.dte(to), unit.dte(device));
        let mut own =
            Dte::decode(own_before).ok_or("its device table entry is not this kernel's")?;
        let mut lent =
            Dte::decode(before).ok_or("the lent DeviceID's entry is not this kernel's")?;
        let remapped = Interrupts::Remapped {
            table: original.phys,
            order: IRT_ORDER,
        };
        if own.interrupts != remapped {
            return Err("its device table entry does not remap through the table");
        }
        let copied = copy_table(original, copy, unit.wide, index);
        if !copy_matches(original, copy, unit.wide, index) {
            clear_table(copy, unit.wide);
            return Err("the table's copy did not read back as the table without the pin's IRTE");
        }
        let (own_was, lent_was) = (own, lent);
        own.interrupts = Interrupts::Remapped {
            table: copy.phys,
            order: IRT_ORDER,
        };
        lent.interrupts = remapped;
        let flush = [
            Command::InvalidateDevice { device },
            Command::InvalidateInterrupts { device },
            Command::InvalidateDevice { device: to },
            Command::InvalidateInterrupts { device: to },
        ];
        let held = Lent {
            table: ti,
            device,
            to,
            before,
            own_before,
        };
        if let Err(why) = unit
            .set_dte(device, own)
            .and_then(|()| unit.set_dte(to, lent))
            .and_then(|()| unit.submit(&flush))
        {
            // Both back as they were, as far as the IOMMU still takes commands. Only once both
            // are known written back and invalidated is the copy cleared, so an unused copy
            // holds no present IRTE; clearing it while an entry may still name it would drop the
            // keyboard. Otherwise the lend stands, and with it the guard, for the boot.
            let rolled_back = unit
                .set_dte(to, lent_was)
                .and_then(|()| unit.set_dte(device, own_was))
                .and_then(|()| unit.submit(&flush));
            if rolled_back.is_ok() {
                clear_table(copy, unit.wide);
                let _ = unit.submit(&flush);
            } else {
                self.lent = Some(held);
            }
            return Err(why);
        }
        self.lent = Some(held);
        Ok((to, copied))
    }

    /// The table [`AmdVi::lend_table`] lent goes back: the lent DeviceID's entry and the table's
    /// own DeviceID's are written back as they were, each in one 64-bit write; both are
    /// invalidated with their interrupt tables, ending with a COMPLETION_WAIT. Only then are the
    /// copy's IRTEs cleared, and both DeviceIDs invalidated again, with a COMPLETION_WAIT. Returns
    /// what was read back: each entry whole, all 256 bits, against its words before the lend, and
    /// the copy.
    ///
    /// The lend, and with it the guard, is kept until both entries are written back and the first
    /// invalidation has completed. An error before that returns with the lend still held, so no
    /// route changes on an entry whose state is unknown (the Founder session's R1).
    fn return_table(&mut self, ti: usize) -> Result<Returned, &'static str> {
        let lent = *self.lent.as_ref().ok_or("no table is lent")?;
        if lent.table != ti {
            return Err("another table is lent");
        }
        let ui = self.interrupts.get(ti).ok_or("no interrupt table")?.unit;
        let copy = self.copy.ok_or("no copy")?;
        let unit = self.units.get_mut(ui).ok_or("no unit")?;
        let was =
            Dte::decode(lent.before).ok_or("the lent DeviceID's entry was not this kernel's")?;
        let own =
            Dte::decode(lent.own_before).ok_or("its device table entry was not this kernel's")?;
        let (device, to) = (lent.device, lent.to);
        let flush = [
            Command::InvalidateDevice { device: to },
            Command::InvalidateInterrupts { device: to },
            Command::InvalidateDevice { device },
            Command::InvalidateInterrupts { device },
        ];
        unit.set_dte(to, was)?;
        unit.set_dte(device, own)?;
        unit.submit(&flush)?;
        self.lent = None;
        clear_table(copy, unit.wide);
        unit.submit(&flush)?;
        Ok(Returned {
            lent_restored: unit.dte(to) == lent.before,
            own_restored: unit.dte(device) == lent.own_before,
            copy_cleared: table_is_clear(copy, unit.wide),
        })
    }

    /// The IRTE behind `m` from `at`, read back.
    fn lookup(&self, at: Address, m: MsiMessage) -> Option<Route> {
        let index = amdvi::msi_index(m)?;
        let (ui, c) = self.resolve(at).ok()?;
        let ti = self
            .interrupts
            .iter()
            .position(|t| t.unit == ui && t.requester == c.requester)?;
        let e = self.read_irte(ti, index)?;
        Some(Route {
            index,
            vector: e.vector,
            destination: e.destination,
            // The table hangs off the device's own device table entry: no other requester
            // can reach it.
            source_checked: true,
        })
    }
}

/// Whether `address` is an interrupt address in any form an event may carry: the x86 MSI
/// window `0xFEEx_xxxx`, which the IOMMU treats as interrupts rather than DMA (§2.2.9); the
/// HyperTransport interrupt range FD_F800_0000h–FD_F8FF_FFFFh (Table 3); and that range as
/// the IOMMU builds remapped addresses on it, sign-extended from FFFF_FFFD_F800_0000h
/// (§2.2.5). The specification does not say which form an interrupt fault records, so all
/// three count until a hardware run shows which (CLAUDE.md §74). QEMU 11.1 records 0.
fn interrupt_address(address: u64) -> bool {
    (0xFEE0_0000..=0xFEEF_FFFF).contains(&address)
        || (0xFD_F800_0000..=0xFD_F8FF_FFFF).contains(&address)
        || (0xFFFF_FFFD_F800_0000..=0xFFFF_FFFD_F8FF_FFFF).contains(&address)
}

/// The neutral fault for an event. An event counts as an interrupt only if its entry says so
/// (I in an I/O page fault, Type 101b in an invalid device request) **and** the address is an
/// interrupt address: an interrupt request is a write to that range, and QEMU 11.1 sets I on
/// every page fault it logs, DMA ones included (research ledger §2.5). On hardware the two
/// should agree. An interrupt from a device whose DTE blocks interrupts (IntCtl 00b, every
/// device without a table of its own) is an invalid device request, not a page fault (Table
/// 64), and is blocked just the same.
fn fault(e: Event) -> Fault {
    let interrupt = e.interrupt() && interrupt_address(e.address);
    let kind = match e.code {
        amdvi::event::IO_PAGE_FAULT => match (interrupt, e.present()) {
            (false, false) => FaultKind::PageNotMapped,
            (false, true) => FaultKind::PageDenied,
            (true, false) => FaultKind::InterruptBlocked,
            (true, true) => FaultKind::Other,
        },
        amdvi::event::INVALID_DEVICE_REQUEST if interrupt => FaultKind::InterruptBlocked,
        _ => FaultKind::Other,
    };
    Fault {
        source_id: e.device,
        interrupt,
        address: e.address,
        interrupt_index: None,
        // RW means nothing for an interrupt; for the rest the entry says where it holds
        // (Tables 56–60; in an I/O page fault only for a present page).
        write: if interrupt { None } else { e.write() },
        kind,
        detail: super::Detail::Amd(e),
    }
}

fn with<T>(f: impl FnOnce(&mut AmdVi) -> Result<T, &'static str>) -> Result<T, &'static str> {
    crate::cpu::without_interrupts(|| f(AMD.lock().as_mut().ok_or("no IOMMU")?))
}

pub(super) fn translating() -> bool {
    crate::cpu::without_interrupts(|| AMD.lock().as_ref().is_some_and(|s| !s.units.is_empty()))
}

pub(super) fn attached(d: Domain, at: Address) -> bool {
    crate::cpu::without_interrupts(|| {
        AMD.lock()
            .as_ref()
            .is_some_and(|s| s.domains.get(d.0).is_some_and(|dom| dom.at == at))
    })
}

/// The physical range of every AMD IOMMU's registers the IVRS (`table`) names, for
/// `iommu::register_ranges`: all of it, 512 KiB where the IOMMU has performance counters
/// (§2.3), though the kernel maps only the first 16 KiB, so no BAR is placed over the rest.
pub(super) fn register_ranges(table: &'static [u8]) -> Result<Vec<(u64, u64)>, &'static str> {
    let ivrs = ivrs::parse(table).map_err(|_| "the IVRS is invalid")?;
    Ok(ivrs.units().map(|u| (u.base, u.register_span())).collect())
}

/// The AMD IOMMUs' PCI functions on segment 0, named by the IVRS (see `iommu::own_functions`).
pub(super) fn own_functions(rsdp: u64) -> Vec<Address> {
    let Ok(table) = crate::firmware::acpi_table(rsdp, b"IVRS") else {
        return Vec::new();
    };
    let Ok(ivrs) = ivrs::parse(table) else {
        return Vec::new();
    };
    ivrs.units()
        .filter(|u| u.segment == 0)
        .map(|u| address(u.device_id))
        .collect()
}

pub(super) fn attach(at: Address) -> Result<Domain, &'static str> {
    with(|s| s.attach(at))
}

pub(super) fn map(d: Domain, phys: u64) -> Result<u64, &'static str> {
    with(|s| s.map(d, phys))
}

pub(super) fn unmap(d: Domain, iova: u64) -> Result<u64, &'static str> {
    with(|s| s.unmap(d, iova))
}

pub(super) fn translate(d: Domain, iova: u64) -> Option<(u64, Access)> {
    crate::cpu::without_interrupts(|| {
        let g = AMD.lock();
        let dom = g.as_ref()?.domains.get(d.0)?;
        let mut tables = Tables::new(true);
        amdvi::translate(&mut tables, dom.top, LEVELS, iova)
    })
}

/// The first IOVA at which domain `d`'s tables reach physical page `phys`, walking every entry.
pub(super) fn maps_physical(d: Domain, phys: u64) -> Option<u64> {
    crate::cpu::without_interrupts(|| {
        let g = AMD.lock();
        let dom = g.as_ref()?.domains.get(d.0)?;
        let mut tables = Tables::new(true);
        amdvi::find_physical(&mut tables, dom.top, LEVELS, phys)
    })
}

pub(super) fn msi_message(at: Address, apic: u32, vector: u8) -> Result<MsiMessage, &'static str> {
    with(|s| s.route(at, apic, vector))
}

pub(super) fn route(at: Address, m: MsiMessage) -> Option<Route> {
    crate::cpu::without_interrupts(|| AMD.lock().as_ref()?.lookup(at, m))
}

pub(super) fn reserve_blocked_interrupt(at: Address) -> Result<(MsiMessage, u16), &'static str> {
    with(|s| {
        let (ti, index) = s.alloc_irte(at)?;
        s.write_irte(ti, index, None)?;
        Ok((
            amdvi::remapped_msi(index).ok_or("no fixed-type index left")?,
            index,
        ))
    })
}

pub(super) fn route_ioapic_pin(
    ioapic: u8,
    apic: u32,
    vector: u8,
    level: bool,
) -> Result<(usize, u16, Irte), &'static str> {
    with(|s| s.route_ioapic_pin(ioapic, apic, vector, level))
}

pub(super) fn pin_irte(ti: usize, index: u16) -> Option<Irte> {
    crate::cpu::without_interrupts(|| AMD.lock().as_ref()?.read_irte(ti, index))
}

pub(super) fn rewrite_pin(ti: usize, index: u16, entry: Option<Irte>) -> Result<(), &'static str> {
    with(|s| s.write_irte(ti, index, entry))
}

pub(super) fn release_pin(ti: usize, index: u16) -> Result<(), &'static str> {
    with(|s| {
        s.write_irte(ti, index, None)?;
        if let Some(t) = s.interrupts.get_mut(ti) {
            t.used.clear(usize::from(index));
        }
        Ok(())
    })
}

pub(super) fn pin_device(ti: usize, device: u16) -> Result<super::PinDevice, &'static str> {
    crate::cpu::without_interrupts(|| {
        AMD.lock()
            .as_ref()
            .ok_or("no IOMMU")?
            .pin_device(ti, device)
    })
}

pub(super) fn lend_pin_table(
    ti: usize,
    device: u16,
    index: u16,
) -> Result<(u16, usize), &'static str> {
    with(|s| s.lend_table(ti, device, index))
}

pub(super) fn return_pin_table(ti: usize) -> Result<Returned, &'static str> {
    with(|s| s.return_table(ti))
}

pub(super) fn release_interrupt(at: Address, index: u16) -> Result<(), &'static str> {
    with(|s| {
        let (ui, c) = s.resolve(at)?;
        let ti = s
            .interrupts
            .iter()
            .position(|t| t.unit == ui && t.requester == c.requester)
            .ok_or("the device has no interrupt remapping table")?;
        s.write_irte(ti, index, None)?;
        if let Some(t) = s.interrupts.get_mut(ti) {
            t.used.clear(usize::from(index));
        }
        Ok(())
    })
}

pub(super) fn take_faults() -> (Vec<Fault>, bool) {
    crate::cpu::without_interrupts(|| {
        let mut g = AMD.lock();
        let Some(s) = g.as_mut() else {
            return (Vec::new(), false);
        };
        let mut all = Vec::new();
        let mut lost = false;
        for u in &mut s.units {
            let (events, o) = u.take_events();
            all.extend(events.into_iter().map(fault));
            lost |= o;
        }
        (all, lost)
    })
}

pub(super) fn domains() -> (Vec<DomainInfo>, usize) {
    crate::cpu::without_interrupts(|| {
        let g = AMD.lock();
        let Some(s) = g.as_ref() else {
            return (Vec::new(), 0);
        };
        let list = s
            .domains
            .iter()
            .enumerate()
            .map(|(i, d)| DomainInfo {
                domain: Domain(i),
                at: d.at,
                id: d.id,
                mapped: d.mapped,
                mapped_ever: d.mapped_ever,
                tables: d.tables,
                identity_pages: super::identity_pages(&d.identity),
            })
            .collect();
        let irtes = s
            .interrupts
            .iter()
            .map(|t| t.used.len() - t.used.free())
            .sum();
        (list, irtes)
    })
}

/// Every IVMD and what bring-up made of it.
pub(super) fn reserved_ranges() -> Vec<ReservedRange> {
    crate::cpu::without_interrupts(|| {
        AMD.lock()
            .as_ref()
            .map(|s| s.reserved.clone())
            .unwrap_or_default()
    })
}

/// The judged IVMDs domain `d` was attached with.
pub(super) fn domain_ranges(d: Domain) -> Vec<ReservedRange> {
    crate::cpu::without_interrupts(|| {
        AMD.lock()
            .as_ref()
            .and_then(|s| s.domains.get(d.0))
            .map(|dom| dom.sources.clone())
            .unwrap_or_default()
    })
}

/// The IVMD spans identity-mapped in domain `d`.
pub(super) fn identity_spans(d: Domain) -> Vec<(Span, Access)> {
    crate::cpu::without_interrupts(|| {
        AMD.lock()
            .as_ref()
            .and_then(|s| s.domains.get(d.0))
            .map(|dom| dom.identity.clone())
            .unwrap_or_default()
    })
}

/// The DeviceID `at`'s requests carry (its alias, where the IVRS names one).
pub(super) fn source_id(at: Address) -> u16 {
    crate::cpu::without_interrupts(|| {
        AMD.lock()
            .as_ref()
            .and_then(|s| s.resolve(at).ok())
            .map_or_else(|| device_id(at), |(_, c)| c.requester)
    })
}
