//! I/O APIC interrupt routing (CLAUDE.md §24 interrupt routing, §31 interrupt management,
//! §32 interrupt remapping): discover the I/O APIC from the ACPI MADT, and route a legacy IRQ
//! through it to a local APIC vector. Proven twice with the 8254 PIT's IRQ0:
//! - [`prove`], before the IOMMU is up: a compatibility-format redirection entry names the
//!   boot processor and the vector;
//! - [`prove_remapped`], once a VT-d unit remaps interrupts (ADR-0007 I8): the entry is in
//!   remappable format and names an IRTE, which holds the vector and the 32-bit x2APIC
//!   destination and checks the I/O APIC's source ID. With compatibility-format interrupts
//!   blocked, as they are once remapping is on, this is the only format whose interrupts
//!   arrive on hardware (QEMU passes the other through, so the proof shows the difference
//!   itself: with the IRTE not present, nothing may arrive). Under AMD-Vi (TASKS item 296) the
//!   I/O APIC's DeviceID has an interrupt table of its own, and the entry, in compatibility
//!   format, carries the IRTE's index in its vector field.
//!
//! The register encodings are `framekernel::ioapic`; this module does the indirect MMIO
//! (IOREGSEL/IOWIN) and the PIT programming. Only the boot processor runs this, with the
//! local APIC already in x2APIC mode and the 8259 PICs masked (`timer::init`).
#![forbid(unsafe_code)]

use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::acpi::{self, IoApic, SourceOverride};
use crate::ioapic::{self, IndexedEntry, RemappableEntry};
use crate::iommu::{FaultKind, PinEntry, PinRoute};
use crate::vtd::{Irte, SourceCheck};
use intuence_frame::addr::PhysAddr;
use intuence_frame::irq::{self as vectors, Action};
use intuence_frame::mmio::MmioRegion;
use intuence_frame::sync::SpinLock;

use crate::console::Console;
use crate::cpu::{self, CpuIndex, rdtsc};
use crate::iommu::{Detail, Fault, Recorded};
use crate::timer;

/// The routed rate, and how many interrupts the proof waits for.
const HZ: u64 = 100;
const PROOF_TICKS: u64 = 20;
/// How long a probe watches a blocked pin: ten PIT periods.
const BLOCKED_MS: u64 = 100;
/// How long a probe lets an interrupt already on its way to a processor be taken before it
/// starts counting: half a PIT period.
const SETTLE_MS: u64 = 5;
/// Interrupts that must arrive again once a probe restores the IRTE.
const RESUME_TICKS: u64 = 5;
/// The source ID a fault record carries when the interrupt message carried none. QEMU 11.1's
/// I/O APIC sends its messages without a requester ID, and its VT-d model then records
/// 0xffff and skips the IRTE's source-ID check (`hw/intc/ioapic.c`, `ioapic_service`;
/// `hw/i386/intel_iommu.c`, `vtd_irte_get`). On hardware every message carries one: the I/O
/// APIC's, as the DMAR names it.
const NO_REQUESTER_ID: u16 = 0xFFFF;
/// Fault reasons the probes expect (VT-d chapter 7): the IRTE is not present; the
/// message's source ID failed the IRTE's check.
const REASON_NOT_PRESENT: u8 = 0x22;
const REASON_SOURCE_ID: u8 = 0x26;

/// The mapped I/O APIC: its registers and GSI base. Only the boot processor touches them.
#[derive(Clone, Copy)]
struct MappedIoApic {
    regs: MmioRegion,
    gsi_base: u32,
}

impl MappedIoApic {
    fn read(&self, index: u32) -> u32 {
        self.regs.write32(ioapic::IOREGSEL as usize, index);
        self.regs.read32(ioapic::IOWIN as usize)
    }

    fn write(&self, index: u32, value: u32) {
        self.regs.write32(ioapic::IOREGSEL as usize, index);
        self.regs.write32(ioapic::IOWIN as usize, value);
    }

    /// Writes redirection entry `n` (relative to this I/O APIC's GSI base): masked first,
    /// then the high dword, then the low one, so the entry is never live while half written
    /// (with the wrong destination, or a remappable index whose halves disagree).
    fn set_redirection(&self, n: u32, low: u32, high: u32) {
        self.write(ioapic::redirection_low(n), low | MASKED);
        self.write(ioapic::redirection_high(n), high);
        self.write(ioapic::redirection_low(n), low);
    }

    /// Reads redirection entry `n` back: `(low, high)`.
    fn redirection(&self, n: u32) -> (u32, u32) {
        (
            self.read(ioapic::redirection_low(n)),
            self.read(ioapic::redirection_high(n)),
        )
    }
}

/// A redirection entry's mask bit (low dword bit 16).
const MASKED: u32 = 1 << 16;

/// Interrupts taken on the I/O APIC's vector.
static IOAPIC_IRQS: AtomicU64 = AtomicU64::new(0);
/// Interrupts taken on the I/O APIC's vector, by the CPU index of the processor that took them.
pub(crate) static IOAPIC_IRQS_ON: intuence_frame::percpu::PerCpu<AtomicU64> =
    intuence_frame::percpu::PerCpu::new(
        "framekernel::irq::IOAPIC_IRQS_ON",
        AtomicU64::new(0),
        || AtomicU64::new(0),
    );

/// How many I/O APIC-routed interrupts have been taken.
fn ioapic_irqs() -> u64 {
    IOAPIC_IRQS.load(Ordering::Relaxed)
}

/// How many I/O APIC-routed interrupts the processor with CPU index `cpu` has taken.
pub(crate) fn ioapic_irqs_on(cpu: CpuIndex) -> u64 {
    IOAPIC_IRQS_ON
        .get(cpu.get())
        .map_or(0, |n| n.load(Ordering::Relaxed))
}

/// An I/O APIC-routed interrupt: counted, and the interrupted context resumes. Its processor's
/// count is read under the trap entry's witness (ADR-0020 S3; TASKS item 93).
fn on_interrupt(here: intuence_frame::trap::Here<'_>) -> Action {
    IOAPIC_IRQS.fetch_add(1, Ordering::Relaxed);
    if let Some(n) = IOAPIC_IRQS_ON.this(cpu::this_cpu(here)) {
        n.fetch_add(1, Ordering::Relaxed);
    }
    // The console's boot proof prints from this handler once.
    crate::console::on_proof_interrupt();
    Action::Resume
}

/// The pin the PIT's IRQ0 reaches, as [`prove`] found it, kept for [`prove_remapped`].
#[derive(Clone, Copy)]
struct PitPin {
    io: MappedIoApic,
    /// The I/O APIC's ID: the MADT's, which is the DMAR scope's enumeration ID.
    id: u8,
    /// The redirection entry, relative to the I/O APIC's GSI base.
    entry: u32,
    gsi: u32,
    active_low: bool,
    level: bool,
}

static PIT_PIN: SpinLock<Option<PitPin>> = SpinLock::new(None);

/// The pin the i8042's keyboard interrupt, IRQ 1, reaches, as [`prove`] found it, kept for
/// [`route_keyboard`] (ADR-0022 I5; TASKS item 289, K3).
static KEYBOARD_PIN: SpinLock<Option<PitPin>> = SpinLock::new(None);

/// How [`route_keyboard`] routed IRQ 1.
#[derive(Clone, Copy, Debug)]
pub(crate) enum KeyboardRoute {
    /// Through the IRTE at `index`: interrupts are remapped (ADR-0007 I8). Under VT-d the entry
    /// is in remappable format; under AMD-Vi (`device`, TASKS item 296) the IRTE is in the
    /// interrupt table of the I/O APIC's DeviceID.
    Remapped {
        gsi: u32,
        index: u16,
        device: Option<u16>,
    },
    /// In compatibility format: interrupts are not remapped.
    Direct { gsi: u32 },
}

impl core::fmt::Display for KeyboardRoute {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Remapped {
                gsi,
                index,
                device: None,
            } => write!(f, "(GSI {gsi}) remapped through IRTE {index}"),
            Self::Remapped {
                gsi,
                index,
                device: Some(device),
            } => write!(
                f,
                "(GSI {gsi}) remapped through IRTE {index} of DeviceID {device:#06x}'s interrupt table"
            ),
            Self::Direct { gsi } => write!(f, "(GSI {gsi}) routed in compatibility format"),
        }
    }
}

/// The redirection entry that sends `pin` through `route`, unmasked: in remappable format naming
/// the IRTE under VT-d, in compatibility format with the IRTE's index in its vector field under
/// AMD-Vi ([`IndexedEntry`]). `None` if the index does not fit.
fn pin_entry(route: &PinRoute, vector: u8, pin: &PitPin, masked: bool) -> Option<(u32, u32)> {
    match route.entry {
        PinEntry::Vtd(_) => RemappableEntry {
            index: route.index,
            vector,
            active_low: pin.active_low,
            level: pin.level,
            masked,
        }
        .encode(),
        PinEntry::Amd(_) => IndexedEntry {
            index: u8::try_from(route.index).ok()?,
            active_low: pin.active_low,
            masked,
        }
        .encode(),
    }
}

/// Routes IRQ 1 to the processor whose x2APIC ID is `apic` at `cpu::KEYBOARD_VECTOR`, unmasked,
/// with the trigger mode and polarity the MADT gives it. The caller has registered the vector's
/// handler first. The route is kept for the boot: the keyboard is the kernel's. `Err` says why no
/// key can arrive.
pub(crate) fn route_keyboard(apic: u32) -> Result<KeyboardRoute, &'static str> {
    let pin = cpu::without_interrupts(|| *KEYBOARD_PIN.lock())
        .ok_or("no I/O APIC pin was found for IRQ 1")?;
    // Never a compatibility-format entry where the IOMMU remaps: no key would arrive through it.
    if crate::iommu::remapping() && !crate::iommu::routes_ioapic_pins() {
        return Err("the IOMMU remaps interrupts, but routes no I/O APIC pin");
    }
    if crate::iommu::routes_ioapic_pins() {
        let route = crate::iommu::route_ioapic_pin(pin.id, apic, cpu::KEYBOARD_VECTOR, pin.level)?;
        let Some((low, high)) = pin_entry(&route, cpu::KEYBOARD_VECTOR, &pin, false) else {
            let _ = crate::iommu::release_pin(&route);
            return Err("the IRTE's index does not fit a redirection entry");
        };
        pin.io.set_redirection(pin.entry, low, high);
        return Ok(KeyboardRoute::Remapped {
            gsi: pin.gsi,
            index: route.index,
            device: matches!(route.entry, PinEntry::Amd(_)).then_some(route.source_id),
        });
    }
    let destination = u8::try_from(apic)
        .map_err(|_| "the processor's APIC ID does not fit a compatibility-format entry")?;
    let (low, high) = ioapic::redirection_entry(
        cpu::KEYBOARD_VECTOR,
        destination,
        pin.active_low,
        pin.level,
        false,
    );
    pin.io.set_redirection(pin.entry, low, high);
    Ok(KeyboardRoute::Direct { gsi: pin.gsi })
}

/// Whether [`prove`] found the PIT counting, for [`prove_remapped`].
static PIT_COUNTING: AtomicBool = AtomicBool::new(false);

/// Discovers the I/O APIC, routes the PIT's IRQ0 through it to the boot processor, and
/// proves periodic interrupts arrive. `rsdp` is the ACPI RSDP, `bsp` the boot processor's
/// APIC ID, `tsc_hz` the TSC rate. Returns whether the proof passed (no I/O APIC at all is
/// reported and passes).
pub(crate) fn prove(com1: &mut Console, rsdp: u64, bsp: u32, tsc_hz: u64) -> bool {
    let Ok(madt) = crate::firmware::acpi_table(rsdp, b"APIC") else {
        let _ = writeln!(com1, "intuence-kernel: I/O APIC: no MADT");
        return true;
    };
    let mut ioapics = [IoApic::default(); 4];
    let mut overrides = [SourceOverride::default(); 16];
    let (Ok(n_io), Ok(n_ov)) = (
        acpi::madt_ioapics(madt, &mut ioapics),
        acpi::madt_overrides(madt, &mut overrides),
    ) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: invalid MADT: I/O APIC failed"
        );
        return false;
    };
    let Some(&io) = ioapics.get(..n_io).and_then(<[_]>::first) else {
        let _ = writeln!(com1, "intuence-kernel: I/O APIC: none in the MADT");
        return true;
    };
    // A compatibility-format redirection entry names an 8-bit destination.
    let Ok(destination) = u8::try_from(bsp) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: the boot processor's APIC ID {bsp} does not fit a compatibility-format redirection entry: I/O APIC failed"
        );
        return false;
    };
    let regs = match crate::vm::map_mmio(PhysAddr::new(u64::from(io.address)), 0x1000) {
        Ok(v) => v,
        Err(e) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: I/O APIC: cannot map {:#x}: {e:?}: I/O APIC failed",
                io.address
            );
            return false;
        }
    };
    let mapped = MappedIoApic {
        regs,
        gsi_base: io.gsi_base,
    };
    let entries = ioapic::max_redirection_entry(mapped.read(ioapic::REG_VERSION)) + 1;
    // IRQ0 (the PIT) may be remapped to another GSI by an interrupt source override.
    let (gsi, flags) = acpi::gsi_for_irq(0, overrides.get(..n_ov).unwrap_or(&[]));
    let (active_low, level) = ioapic::decode_flags(flags);
    let Some(index) = gsi.checked_sub(mapped.gsi_base).filter(|&i| i < entries) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: GSI {gsi} is outside this I/O APIC: I/O APIC failed"
        );
        return false;
    };
    // Kept for the proof that routes this pin again through interrupt remapping.
    cpu::without_interrupts(|| {
        *PIT_PIN.lock() = Some(PitPin {
            io: mapped,
            id: io.id,
            entry: index,
            gsi,
            active_low,
            level,
        });
    });
    // IRQ 1, the i8042's keyboard port, kept for the keyboard (ADR-0022 I5; TASKS item 289, K3).
    let (key_gsi, key_flags) = acpi::gsi_for_irq(1, overrides.get(..n_ov).unwrap_or(&[]));
    let (key_low, key_level) = ioapic::decode_flags(key_flags);
    if let Some(entry) = key_gsi
        .checked_sub(mapped.gsi_base)
        .filter(|&i| i < entries)
    {
        cpu::without_interrupts(|| {
            *KEYBOARD_PIN.lock() = Some(PitPin {
                io: mapped,
                id: io.id,
                entry,
                gsi: key_gsi,
                active_low: key_low,
                level: key_level,
            });
        });
    }
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: id {}, {entries} entries at {:#x} (GSI base {}); routing the PIT's IRQ0 via GSI {gsi} to vector {:#x} on CPU {bsp}",
        io.id,
        io.address,
        io.gsi_base,
        cpu::IOAPIC_VECTOR
    );

    if vectors::register(cpu::IOAPIC_VECTOR, on_interrupt).is_err() {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: its interrupt vector is already taken: I/O APIC failed"
        );
        return false;
    }
    let before = ioapic_irqs();
    let (low, high) =
        ioapic::redirection_entry(cpu::IOAPIC_VECTOR, destination, active_low, level, false);
    mapped.set_redirection(index, low, high);
    timer::pit_channel0_start(HZ);

    // Count interrupts, polling with interrupt windows (never halting), within two seconds.
    let start = rdtsc();
    let limit = tsc_hz.saturating_mul(2);
    while ioapic_irqs() - before < PROOF_TICKS && rdtsc().wrapping_sub(start) < limit {
        cpu::interrupt_window();
        core::hint::spin_loop();
    }
    let elapsed = rdtsc().wrapping_sub(start);
    // Checked only when nothing arrived: it decides what no interrupts mean, and a healthy
    // boot does not pay for it.
    let counting = ioapic_irqs() - before != 0 || timer::pit_channel0_counting(tsc_hz);
    // Mask the entry and stop the PIT: nothing schedules on this yet.
    let (masked_low, _) =
        ioapic::redirection_entry(cpu::IOAPIC_VECTOR, destination, active_low, level, true);
    mapped.set_redirection(index, masked_low, high);
    timer::pit_channel0_stop();

    let taken = ioapic_irqs() - before;
    let micros = elapsed.saturating_mul(1_000_000) / tsc_hz.max(1);
    PIT_COUNTING.store(counting, Ordering::Relaxed);
    if !counting {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: routing not proven: the 8254 is not counting on this machine (absent or gated), so there are no PIT interrupts to route"
        );
        return true;
    }
    let ok = taken >= PROOF_TICKS;
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: {taken} PIT interrupts routed through the I/O APIC in {} ms{}",
        micros / 1000,
        if ok { "" } else { ": I/O APIC failed" }
    );
    ok
}

/// Interrupts each of `cpus` has taken on the I/O APIC vector so far.
fn taken(cpus: &[CpuIndex]) -> Vec<u64> {
    cpus.iter().map(|&c| ioapic_irqs_on(c)).collect()
}

/// Interrupts taken since `before` (from [`taken`] over the same `cpus`): on `target`, and
/// on every other processor.
fn since(cpus: &[CpuIndex], before: &[u64], target: CpuIndex) -> (u64, u64) {
    let (mut on, mut elsewhere) = (0, 0);
    for (&c, &b) in cpus.iter().zip(before) {
        let n = ioapic_irqs_on(c).wrapping_sub(b);
        if c == target {
            on += n;
        } else {
            elsewhere += n;
        }
    }
    (on, elsewhere)
}

/// Lets every processor, this one included, take interrupts for `ms` milliseconds.
fn wait_ms(ms: u64, tsc_hz: u64) {
    let start = rdtsc();
    let span = tsc_hz.saturating_mul(ms) / 1000;
    crate::sched::yield_until(
        || rdtsc().wrapping_sub(start) >= span,
        tsc_hz,
        1 + ms / 1000,
    );
}

/// Waits, for at most a second, until `cpu` has taken `n` more interrupts on the I/O APIC
/// vector; returns whether it did.
fn wait_for(cpu: CpuIndex, n: u64, tsc_hz: u64) -> bool {
    let from = ioapic_irqs_on(cpu);
    let more = || ioapic_irqs_on(cpu).wrapping_sub(from) >= n;
    crate::sched::yield_until(more, tsc_hz, 1);
    more()
}

/// The VT-d fault reason of `f`; `None` under AMD-Vi.
fn reason(f: &Fault) -> Option<u8> {
    match f.detail {
        Detail::Vtd(r) => Some(r.reason),
        Detail::Amd(_) => None,
    }
}

/// What a probe saw while the pin's IRTE was changed.
struct Probe {
    /// The change was written, its interrupt-entry-cache entry invalidated, and the table
    /// read back holding it.
    written: bool,
    /// Interrupts that arrived, on any processor, while the change held.
    arrived: u64,
    /// The fault the unit recorded for the pin's IRTE, if any; whether a fault was lost.
    fault: Option<Fault>,
    lost: bool,
    /// The route was restored, and [`RESUME_TICKS`] interrupts arrived on the target again.
    restored: bool,
    resumed: bool,
}

/// Whether `f` is a fault for `route`'s interrupts: under VT-d one recorded for its IRTE's
/// index; under AMD-Vi, whose events name no index, an interrupt fault from the I/O APIC's
/// DeviceID.
fn for_pin(route: &PinRoute, f: &Fault) -> bool {
    match route.entry {
        PinEntry::Vtd(_) => f.interrupt_index == Some(route.index),
        PinEntry::Amd(_) => f.interrupt && f.source_id == route.source_id,
    }
}

/// Rewrites `route`'s IRTE as `entry` (`None`: not present) while the PIT runs: lets an
/// interrupt already on its way be taken ([`SETTLE_MS`]), counts what arrives over
/// [`BLOCKED_MS`] and what the unit records, then restores the route and waits for
/// interrupts to arrive on `target` again.
fn probe(
    route: &PinRoute,
    entry: Option<PinEntry>,
    cpus: &[CpuIndex],
    target: CpuIndex,
    tsc_hz: u64,
) -> Probe {
    let _ = crate::iommu::take_faults();
    let written =
        crate::iommu::rewrite_pin(route, entry).is_ok() && crate::iommu::pin_irte(route) == entry;
    wait_ms(SETTLE_MS, tsc_hz);
    let before = taken(cpus);
    wait_ms(BLOCKED_MS, tsc_hz);
    let (on, elsewhere) = since(cpus, &before, target);
    let restored = crate::iommu::rewrite_pin(route, Some(route.entry)).is_ok();
    let (faults, lost) = crate::iommu::take_faults();
    let fault = faults.iter().find(|f| for_pin(route, f)).copied();
    let resumed = restored && wait_for(target, RESUME_TICKS, tsc_hz);
    Probe {
        written,
        arrived: on + elsewhere,
        fault,
        lost,
        restored,
        resumed,
    }
}

/// Routes the PIT's IRQ0 again once interrupts are remapped (ADR-0007 I8), and proves it.
///
/// Under VT-d:
/// 1. **routed**: an IRTE on the unit whose DMAR scope lists the I/O APIC sends the vector
///    to a target processor (not this one, when there is another), with the pin's trigger
///    mode, checking the I/O APIC's source ID from that scope; the pin's redirection entry
///    names the IRTE in remappable format. Both read back exactly, and agree.
/// 2. **delivered**: [`PROOF_TICKS`] PIT interrupts arrive on the target and none elsewhere.
/// 3. **the IRTE not present**: for [`BLOCKED_MS`] no interrupt arrives, and the unit records
///    a fault for that index, reason 22h. This is what shows the interrupts go through the
///    IRTE: a compatibility-format entry's would still arrive under QEMU, which does not
///    block that format. The fault's source ID is the I/O APIC's — or, under QEMU, whose I/O
///    APIC sends none, [`NO_REQUESTER_ID`].
/// 4. **a wrong source ID**: the IRTE checks a source ID one function off the I/O APIC's.
///    Where the messages carry the I/O APIC's source ID (step 3 recorded it), nothing may
///    arrive and the unit records reason 26h with that source ID. Where they carry none
///    (QEMU), the unit has nothing to check: the interrupts must still arrive with nothing
///    recorded, and the line says the check cannot be shown on this platform.
///
/// Under AMD-Vi (TASKS item 296; owner item 533):
/// 1. **routed**: IRTE `vector` in the interrupt table of the I/O APIC's DeviceID, from its
///    IVRS special device entry, sends the vector to the target; the pin's redirection entry is
///    in compatibility format with that index as its vector field. The entry, the IRTE and the
///    DeviceID's device table entry read back whole: DMA blocked, interrupts remapped through
///    that table, and the pass bits the IVRS asks for.
/// 2. **delivered**, as under VT-d.
/// 3. **the IRTE not present** (RemapEn clear): for [`BLOCKED_MS`] no interrupt arrives. A
///    fault is required only where the IOMMU records one (QEMU 11.1 records none; hardware
///    logs an I/O page fault: ADR-0007 A10).
/// 4. **another DeviceID**: the table, its present IRTE included, is lent to another DeviceID's
///    device table entry, while the I/O APIC's own entry no longer reaches it; no interrupt
///    may arrive, since only the table of the DeviceID a message carries serves it (48882
///    §2.2.5.2). The lent DeviceID's entry must read back as it was once the table returns.
///
/// After each probe the route is restored and interrupts must arrive again. Then the entry is
/// masked, the PIT stopped and the IRTE released. Returns whether everything held; without
/// interrupt remapping, or without an I/O APIC, there is nothing to prove.
pub(crate) fn prove_remapped(
    flow: intuence_frame::trap::Pinned<'_>,
    com1: &mut Console,
    cpus: &[CpuIndex],
    tsc_hz: u64,
) -> bool {
    let Some(pin) = cpu::without_interrupts(|| *PIT_PIN.lock()) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: remapped: no I/O APIC pin was found to route"
        );
        return true;
    };
    if !PIT_COUNTING.load(Ordering::Relaxed) {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: remapped: not proven: the 8254 is not counting on this machine (absent or gated)"
        );
        return true;
    }
    if !crate::iommu::remapping() {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: remapped: interrupts are not remapped, so the I/O APIC keeps compatibility format"
        );
        return true;
    }
    // Never a passing line where the IOMMU remaps and no pin can be routed through it.
    if !crate::iommu::routes_ioapic_pins() {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: remapped: the IOMMU remaps interrupts, but routes no I/O APIC pin, so the PIT's pin stays masked: I/O APIC failed"
        );
        return false;
    }
    // The boot flow's processor, a value read under its witness (TASKS item 93).
    let bsp = cpu::this_cpu(flow.here()).index();
    let target = cpus.iter().copied().find(|&c| c != bsp).unwrap_or(bsp);
    let mut ids = cpus.to_vec();
    if !ids.contains(&target) {
        ids.push(target);
    }
    // The IRTE's destination is the target's x2APIC ID: any 32-bit ID, since the redirection
    // entry carries only the IRTE's index (ADR-0008: CPU indexes are not APIC IDs).
    let Some(apic) = target.apic_id() else {
        let _ = writeln!(
            com1,
            "intuence-kernel: I/O APIC: remapped: CPU {target} has no APIC ID to route to: I/O APIC failed"
        );
        return false;
    };
    let at = Target {
        cpu: target,
        apic,
        ids: &ids,
        tsc_hz,
    };
    // Earlier faults are cleared, so this proof's own can be recorded (QEMU has one
    // recording register, and drops a fault while it is full).
    let (stale, _) = crate::iommu::take_faults();
    let route = match crate::iommu::route_ioapic_pin(pin.id, apic, cpu::IOAPIC_VECTOR, pin.level) {
        Ok(r) => r,
        Err(why) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: I/O APIC: remapped: the PIT's IRQ0 (GSI {}) cannot be routed through an IRTE: {why}: I/O APIC failed",
                pin.gsi
            );
            return false;
        }
    };

    // 1. Routed: the redirection entry names the IRTE; both read back.
    if let Some((low, high)) = pin_entry(&route, cpu::IOAPIC_VECTOR, &pin, false) {
        pin.io.set_redirection(pin.entry, low, high);
    }
    let routed = match route.entry {
        PinEntry::Vtd(_) => routed_vtd(com1, &pin, &route, &at, stale.len()),
        PinEntry::Amd(_) => routed_amd(com1, &pin, &route, &at, stale.len()),
    };

    // 2. Delivered: the PIT's interrupts arrive on the target, through the IRTE.
    let named = target.named();
    let before = taken(&ids);
    let start = rdtsc();
    timer::pit_channel0_start(HZ);
    let from = ioapic_irqs_on(target);
    crate::sched::yield_until(
        || ioapic_irqs_on(target).wrapping_sub(from) >= PROOF_TICKS,
        tsc_hz,
        2,
    );
    let elapsed = rdtsc().wrapping_sub(start);
    let (arrived, elsewhere) = since(&ids, &before, target);
    // Nothing through this IRTE may have been blocked meanwhile.
    let (faults, lost) = crate::iommu::take_faults();
    let blocked = faults.iter().find(|f| for_pin(&route, f)).copied();
    let delivered = arrived >= PROOF_TICKS && elsewhere == 0 && blocked.is_none();
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: remapped: {arrived} PIT interrupts arrived on {named} through IRTE {} in {} ms, {elsewhere} on other CPUs; fault recorded: {}{}; consistent {delivered}{}",
        route.index,
        elapsed.saturating_mul(1000) / tsc_hz.max(1),
        Recorded(blocked),
        if lost { " (a fault was lost)" } else { "" },
        if delivered { "" } else { ": I/O APIC failed" }
    );

    // 3 and 4: the IRTE not present, then a wrong source ID (VT-d) or another DeviceID (AMD-Vi).
    let ([a, b], probed) = match route.entry {
        PinEntry::Vtd(entry) => probes_vtd(com1, &route, entry, &at),
        PinEntry::Amd(_) => probes_amd(com1, &route, &at),
    };

    // Masked, stopped, released: nothing uses the PIT after the boot proofs.
    let encoded = pin_entry(&route, cpu::IOAPIC_VECTOR, &pin, true);
    if let Some((low, high)) = encoded {
        pin.io.set_redirection(pin.entry, low, high);
    }
    timer::pit_channel0_stop();
    let masked = encoded.is_some() && ioapic::is_masked(pin.io.redirection(pin.entry).0);
    let released = crate::iommu::release_pin(&route).is_ok();
    let (after, _) = crate::iommu::take_faults();
    let tidy = masked && released;
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: remapped: the entry masked, the PIT stopped and IRTE {} released: {tidy}; {} fault(s) recorded after{}",
        route.index,
        after.len(),
        if tidy { "" } else { ": I/O APIC failed" }
    );
    // The boot tests know KVM by the same signs, from the lines above (`is_pin_limit`).
    #[cfg(intuence_alpha)]
    crate::alpha::filter(
        routed && delivered && tidy,
        [a, b].map(|probe| crate::alpha_page::Stopped {
            told: probe.written,
            arrived: probe.arrived,
            recorded: probe.fault.is_some() || probe.lost,
            back: probe.restored && probe.resumed,
        }),
    );
    #[cfg(not(intuence_alpha))]
    let _ = (a, b);
    routed && delivered && probed && tidy
}

/// Where the pin proof sends the PIT's interrupts, and the processors it watches.
struct Target<'a> {
    cpu: CpuIndex,
    apic: u32,
    ids: &'a [CpuIndex],
    tsc_hz: u64,
}

/// Step 1 under VT-d: the redirection entry in remappable format and the IRTE, read back.
fn routed_vtd(
    com1: &mut Console,
    pin: &PitPin,
    route: &PinRoute,
    at: &Target<'_>,
    stale: usize,
) -> bool {
    let named = at.cpu.named();
    let trigger = if pin.level { "level" } else { "edge" };
    let polarity = if pin.active_low { "low" } else { "high" };
    let rte = RemappableEntry {
        index: route.index,
        vector: cpu::IOAPIC_VECTOR,
        active_low: pin.active_low,
        level: pin.level,
        masked: false,
    };
    let encoded = rte.encode();
    let (low, high) = pin.io.redirection(pin.entry);
    let entry_back = RemappableEntry::decode(low, high);
    let expected = Irte {
        vector: cpu::IOAPIC_VECTOR,
        destination: at.apic,
        source: SourceCheck::RequesterId {
            source_id: route.source_id,
            qualifier: 0,
        },
        level: pin.level,
        fault_processing_disable: false,
    };
    let irte_back = match crate::iommu::pin_irte(route) {
        Some(PinEntry::Vtd(e)) => Some(e),
        _ => None,
    };
    let entry_ok = encoded.is_some() && entry_back == Some(rte);
    let irte_ok = irte_back == Some(expected);
    // What the I/O APIC and the unit hold must agree with each other: the same trigger mode,
    // and for a level-triggered pin the same vector.
    let agree = matches!((entry_back, irte_back), (Some(e), Some(i)) if e.agrees_with_irte(i.vector, i.level));
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: remapped: the PIT's IRQ0 (GSI {}, {trigger}-triggered, active-{polarity}) through IRTE {}: the redirection entry reads back in remappable format with that index, vector {:#x} and mask clear: {entry_ok}; the IRTE reads back vector {:#x} to {named}, {trigger}-triggered like the pin, checking source ID {:#06x} (I/O APIC {}'s, from the DMAR): {irte_ok}; the two agree: {agree}; {} earlier fault(s) cleared{}",
        pin.gsi,
        route.index,
        rte.vector,
        expected.vector,
        route.source_id,
        pin.id,
        stale,
        if entry_ok && irte_ok && agree {
            ""
        } else {
            ": I/O APIC failed"
        }
    );
    entry_ok && irte_ok && agree
}

/// Step 1 under AMD-Vi (TASKS item 296; owner item 533, F5): the redirection entry in
/// compatibility format with the IRTE's index, which is the vector, in its vector field; the
/// IRTE; and the I/O APIC's device table entry, its pass bits included, read back.
fn routed_amd(
    com1: &mut Console,
    pin: &PitPin,
    route: &PinRoute,
    at: &Target<'_>,
    stale: usize,
) -> bool {
    let named = at.cpu.named();
    let trigger = if pin.level { "level" } else { "edge" };
    let polarity = if pin.active_low { "low" } else { "high" };
    let rte = u8::try_from(route.index).ok().map(|index| IndexedEntry {
        index,
        active_low: pin.active_low,
        masked: false,
    });
    let (low, high) = pin.io.redirection(pin.entry);
    let entry_ok = route.index == u16::from(cpu::IOAPIC_VECTOR)
        && rte.and_then(|e| e.encode()).is_some()
        && IndexedEntry::decode(low, high) == rte;
    let expected = crate::amdvi::Irte {
        vector: cpu::IOAPIC_VECTOR,
        destination: at.apic,
    };
    let irte_ok = crate::iommu::pin_irte(route) == Some(PinEntry::Amd(expected));
    let device = crate::iommu::pin_device(route);
    let table_ok = device.is_ok_and(|d| d.dma_blocked && d.remaps_through_table);
    let pass_ok = device.is_ok_and(|d| d.setting == d.firmware);
    let dev = route.source_id;
    let read = match device {
        Ok(d) => alloc::format!(
            "DeviceID {dev:#06x}'s device table entry blocks DMA and remaps fixed interrupts through that table: {table_ok}; its pass bits read back INITPass {}, EIntPass {}, NMIPass {}, Lint0Pass {}, Lint1Pass {} and SysMgt {}, as the IVRS's DTE setting {:#04x} asks: {pass_ok}",
            d.setting & 1,
            d.setting >> 1 & 1,
            d.setting >> 2 & 1,
            d.setting >> 6 & 1,
            d.setting >> 7,
            d.setting >> 4 & 3,
            d.firmware
        ),
        Err(why) => {
            alloc::format!("DeviceID {dev:#06x}'s device table entry was not read back: {why}")
        }
    };
    let ok = entry_ok && irte_ok && table_ok && pass_ok;
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: remapped: the PIT's IRQ0 (GSI {}, {trigger}-triggered, active-{polarity}) through IRTE {} of DeviceID {dev:#06x}'s interrupt table (I/O APIC {}'s, from the IVRS): the redirection entry reads back in compatibility format with vector field {:#x}, the IRTE's index and its vector, fixed delivery, destination 0 and mask clear: {entry_ok}; the IRTE reads back vector {:#x} to {named}: {irte_ok}; {read}; {stale} earlier fault(s) cleared{}",
        pin.gsi,
        route.index,
        pin.id,
        route.index,
        expected.vector,
        if ok { "" } else { ": I/O APIC failed" }
    );
    ok
}

/// Steps 3 and 4 under VT-d: the IRTE not present, then checking a wrong source ID. Returns
/// both probes and whether both held.
fn probes_vtd(
    com1: &mut Console,
    route: &PinRoute,
    entry: Irte,
    at: &Target<'_>,
) -> ([Probe; 2], bool) {
    let (target, named, tsc_hz) = (at.cpu, at.cpu.named(), at.tsc_hz);
    // 3. The IRTE not present: nothing may arrive, and the unit records why.
    let a = probe(route, None, at.ids, target, tsc_hz);
    let seen = a.fault.map(|f| f.source_id);
    let carries_id = seen == Some(route.source_id);
    let carries_none = seen == Some(NO_REQUESTER_ID) && route.source_id != NO_REQUESTER_ID;
    let a_ok = a.written
        && a.arrived == 0
        && a.fault
            .is_some_and(|f| reason(&f) == Some(REASON_NOT_PRESENT))
        && (carries_id || carries_none)
        && a.restored
        && a.resumed;
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: IRTE {} not present: {} interrupts arrived in {BLOCKED_MS} ms; fault recorded: {}{}{}; IRTE restored, {RESUME_TICKS} interrupts arrived on {named} again: {}; consistent {a_ok}{}",
        route.index,
        a.arrived,
        Recorded(a.fault),
        if a.lost { " (a fault was lost)" } else { "" },
        if carries_none {
            alloc::format!(
                ", from a message without a requester ID (the DMAR names {:#06x})",
                route.source_id
            )
        } else {
            alloc::string::String::new()
        },
        a.resumed,
        if a_ok { "" } else { ": I/O APIC failed" }
    );

    // 4. A wrong source ID: one function off the I/O APIC's.
    let wrong = route.source_id ^ 1;
    let b = probe(
        route,
        Some(PinEntry::Vtd(Irte {
            source: SourceCheck::RequesterId {
                source_id: wrong,
                qualifier: 0,
            },
            ..entry
        })),
        at.ids,
        target,
        tsc_hz,
    );
    let enforced = b.arrived == 0
        && b.fault.is_some_and(|f| {
            reason(&f) == Some(REASON_SOURCE_ID) && f.source_id == route.source_id
        });
    let unchecked = b.arrived > 0 && b.fault.is_none();
    let b_ok = b.written
        && b.restored
        && b.resumed
        && if carries_id {
            enforced
        } else {
            carries_none && unchecked
        };
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: IRTE {} checking source ID {wrong:#06x} instead of {:#06x}: {} interrupts arrived in {BLOCKED_MS} ms; fault recorded: {}{}{}; IRTE restored, {RESUME_TICKS} interrupts arrived on {named} again: {}; consistent {b_ok}{}",
        route.index,
        route.source_id,
        b.arrived,
        Recorded(b.fault),
        if b.lost { " (a fault was lost)" } else { "" },
        if carries_none {
            "; the source-ID check cannot be shown on this platform: its I/O APIC's messages carry no requester ID (0xffff above), so the unit skips the check (hardware blocks them, reason 0x26)"
        } else {
            ""
        },
        b.resumed,
        if b_ok { "" } else { ": I/O APIC failed" }
    );
    ([a, b], a_ok && b_ok)
}

/// Whether what an AMD IOMMU recorded for a pin's blocked interrupts is right: a fault, if any,
/// says an interrupt was blocked; none is right only where the IOMMU is not required to record
/// one (QEMU 11.1; ADR-0007 A10).
fn blocked_record(fault: Option<Fault>) -> bool {
    match fault {
        Some(f) => f.kind == FaultKind::InterruptBlocked,
        None => !crate::iommu::interrupt_record_required(),
    }
}

/// Steps 3 and 4 under AMD-Vi (TASKS item 296): the IRTE not present, then the table lent to
/// another DeviceID. Returns both probes and whether both held.
fn probes_amd(com1: &mut Console, route: &PinRoute, at: &Target<'_>) -> ([Probe; 2], bool) {
    let (target, named, tsc_hz) = (at.cpu, at.cpu.named(), at.tsc_hz);
    let dev = route.source_id;
    // 3. The IRTE not present (RemapEn clear): nothing may arrive.
    let a = probe(route, None, at.ids, target, tsc_hz);
    let a_ok = a.written && a.arrived == 0 && blocked_record(a.fault) && a.restored && a.resumed;
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: IRTE {} of DeviceID {dev:#06x}'s table not present: {} interrupts arrived in {BLOCKED_MS} ms; fault recorded: {}{}; IRTE restored, {RESUME_TICKS} interrupts arrived on {named} again: {}; consistent {a_ok}{}",
        route.index,
        a.arrived,
        Recorded(a.fault),
        if a.lost { " (a fault was lost)" } else { "" },
        a.resumed,
        if a_ok { "" } else { ": I/O APIC failed" }
    );

    // 4. Another DeviceID: the table, its present IRTE included, lent to another DeviceID's
    // entry, while the I/O APIC's own entry remaps through a copy of it without the pin's IRTE
    // (the keyboard's stays live there); the pin's messages carry the I/O APIC's DeviceID, so
    // nothing may arrive (owner item 533, F2, and its reading, form (a)).
    let _ = crate::iommu::take_faults();
    let (to, copied) = match crate::iommu::lend_pin_table(route) {
        Ok(lent) => lent,
        Err(why) => {
            // No DeviceID to lend to is a failure, never a step skipped (owner item 533, F3).
            let _ = writeln!(
                com1,
                "intuence-kernel: I/O APIC: IRTE {} of DeviceID {dev:#06x}'s table not lent: {why}: I/O APIC failed",
                route.index
            );
            let none = Probe {
                written: false,
                arrived: 0,
                fault: None,
                lost: false,
                restored: false,
                resumed: false,
            };
            return ([a, none], false);
        }
    };
    // No route changes while the table is lent (owner item 533, F2's reading, condition 1): the
    // pin's IRTE, rewritten as it stands, is refused until the table returns. Were it not, the
    // rewrite would leave the IRTE as it was.
    let held = crate::iommu::pin_irte(route)
        .is_some_and(|now| crate::iommu::rewrite_pin(route, Some(now)).is_err());
    wait_ms(SETTLE_MS, tsc_hz);
    let before = taken(at.ids);
    wait_ms(BLOCKED_MS, tsc_hz);
    let (on, elsewhere) = since(at.ids, &before, target);
    let back = crate::iommu::return_pin_table(route);
    let (faults, lost) = crate::iommu::take_faults();
    let fault = faults.iter().find(|f| for_pin(route, f)).copied();
    let read = back.ok();
    let (lent_back, own_back, cleared) = read.map_or((false, false, false), |r| {
        (r.lent_restored, r.own_restored, r.copy_cleared)
    });
    let resumed = read.is_some() && wait_for(target, RESUME_TICKS, tsc_hz);
    let b = Probe {
        written: true,
        arrived: on + elsewhere,
        fault,
        lost,
        restored: lent_back && own_back && cleared,
        resumed,
    };
    let b_ok = held && b.arrived == 0 && blocked_record(b.fault) && b.restored && b.resumed;
    // "read back equal: true" is a literal: the lend returns `Err` for a copy that does not.
    let _ = writeln!(
        com1,
        "intuence-kernel: I/O APIC: IRTE {}'s table lent to DeviceID {to:#06x}, DeviceID {dev:#06x}'s entry on a copy without IRTE {} that holds the table's {copied} other present IRTE(s), read back equal: true, a rewrite of IRTE {} refused while lent: {held}: {} interrupts arrived in {BLOCKED_MS} ms; fault recorded: {}{}; table returned{}, DeviceID {to:#06x}'s entry restored: {lent_back}, DeviceID {dev:#06x}'s entry restored: {own_back}, the copy cleared: {cleared}; IRTE {} of DeviceID {dev:#06x}'s table again, {RESUME_TICKS} interrupts arrived on {named} again: {resumed}; consistent {b_ok}{}",
        route.index,
        route.index,
        route.index,
        b.arrived,
        Recorded(b.fault),
        if b.lost { " (a fault was lost)" } else { "" },
        match back {
            Ok(_) => alloc::string::String::new(),
            Err(why) => alloc::format!(" (not read back: {why})"),
        },
        route.index,
        if b_ok { "" } else { ": I/O APIC failed" }
    );
    ([a, b], a_ok && b_ok)
}

/// Whether the two checks of the I/O APIC had something to test: a pin for the timer chip's interrupts, and a chip that
/// counts. Without them both pass.
#[cfg(intuence_alpha)]
pub(crate) fn had_a_pin_to_route() -> bool {
    cpu::without_interrupts(|| PIT_PIN.lock().is_some()) && PIT_COUNTING.load(Ordering::Relaxed)
}
