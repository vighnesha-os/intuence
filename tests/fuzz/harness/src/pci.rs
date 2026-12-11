//! The kernel's PCIe configuration-space parsers and decisions (`intuence_frame::pci`, reached as
//! `framekernel::pci`; CLAUDE.md §32, §58; ADR-0007 I12), fed configuration space a device
//! presents (TASKS item 153, the device parsers), in the order the bring-up
//! (`framekernel/src/pcie.rs`) takes them.
//!
//! The input describes up to four functions on buses 0 to 3. For each it gives its address,
//! which of its command register's bits are writable, a sizing mask for each BAR register, and
//! its first 256 bytes of configuration space. The other 3,840 bytes are zero. After them come:
//! - the first bus and the span `enumerate` walks, and the room it has;
//! - the room for the capability lists;
//! - two RAM regions and two reserved ranges for the BAR check, to which the local APIC's window
//!   is added, as `pcie.rs` adds it;
//! - which function bus mastering is opened for, and the command bit then set on it;
//! - the room for ECAM windows, a function and register to look one up at, and an MCFG table,
//!   the rest of the input.
//!
//! The target's `ConfigSpace` reads an absent function as all ones. A write keeps only what a
//! device keeps:
//! - **the command register** keeps the writable bits, and its status half clears the bits
//!   written as one;
//! - **a BAR** keeps its mask's bits;
//! - **any other register** ignores the write, and the write is recorded.
//!
//! Each run is judged by rules read again here from the PCI specifications and the module's
//! documentation, not imported:
//!
//! - **P1:** nothing panics, and every walk ends within a bounded number of accesses: the
//!   target's `ConfigSpace` panics as soon as one input passes the bound.
//! - **P2:** every access is dword-aligned and below 4,096, and every write goes to a function
//!   that answers (a vendor ID other than FFFFh and 0). No write goes anywhere but a command
//!   register or a BAR. The command register's status half is always written as zeros.
//! - **P3:** the capability list:
//!   - its offsets lie in 40h to FCh, dword-aligned, none twice, no more than the output holds,
//!     as an independent walk gives them;
//!   - `find_capability` is the first match;
//!   - MSI-X, when found, has a 12-byte structure inside the 256 bytes and BIRs 0 to 5, and
//!     its table lies wholly inside the BAR it names;
//!   - Transactions Pending is bit 21 of the PCI Express capability's control dword.
//! - **P4:** `size_bars` writes no BAR all ones until its last write to the command register
//!   turned I/O and memory decoding off. Afterwards every BAR and the command register hold what
//!   they held. Each BAR it gives is what its read-back mask encodes (PCI Local Bus 3.0
//!   §6.2.5.1). No write turns decoding back on while a BAR still holds the all-ones probe. The
//!   probe ends at the BAR's next write of anything else, or of what the BAR held before it: a
//!   BAR that held all ones is put back by writing all ones again. A
//!   device that ignores the write keeps decoding, and the module does not read the register back
//!   first; P4 judges only what the code does. Memory BAR types 01b and 11b, which are reserved,
//!   are read as 32-bit ones, as the module reads them.
//! - **P5:** `validate_bars` refuses exactly the memory BARs its documented rules refuse, each
//!   for its first rule, and leaves the rest alone. A kept BAR is not at zero, does not wrap,
//!   is aligned to its size and at most `MAX_BAR_SIZE`, and overlaps no RAM, no reserved range
//!   (the local APIC's among them, as `pcie.rs` passes it) and no other BAR as reported.
//! - **P6:** an MCFG's allocations are accepted or refused one by one as documented, and an
//!   ECAM window's offsets stay inside it.
//! - **P7:**
//!   - `read_function` gives a function's identity and header from their offsets;
//!   - `enumerate` gives exactly the functions an independent walk finds, in order, or `Err`
//!     when the output is too small;
//!   - `for_every_function` visits every function that answers;
//!   - the bridges above a function are the documented walk's;
//!   - Bus Master Enable is cleared, set and opened along the path as documented.

use crate::devices::{Cursor, le};
use framekernel::pci::{
    self, Address, Bar, BarKind, BarRefusal, ConfigSpace, Device, Ecam, Function, LAPIC_BASE,
    LAPIC_SPAN, MAX_BAR_SIZE, McfgError, register,
};
use intuence_boot_info::MemoryRegion;
use std::ops::{ControlFlow, RangeInclusive};

/// The most functions an input describes.
const FUNCTIONS: usize = 4;
/// The bytes of configuration space each function's input gives.
const GIVEN: usize = 256;
/// Command register bits 0 to 2: I/O and memory decoding, and Bus Master Enable.
const DECODE: u16 = 0b11;
#[cfg(test)]
const MEMORY: u16 = 1 << 1;
const BUS_MASTER: u16 = 1 << 2;
/// The capability IDs this target looks for (PCI Code and ID Assignment Specification).
const MSIX: u8 = 0x11;
const PCI_EXPRESS: u8 = 0x10;
/// The most accesses one input may take: two buses walked three times, and each function's
/// lists and BARs many times over.
const ACCESS_BOUND: usize = 40_000;

struct Slot {
    at: Address,
    space: Box<[u8; 4096]>,
    /// The command register's bits a write can change.
    writable: u16,
    masks: [u32; 6],
    /// Whether the code's last write to the command register turned I/O and memory decoding
    /// off: what it must do before it writes a BAR all ones.
    asked_off: bool,
    /// The BAR registers that hold the all-ones probe, one bit each, until they are written back.
    probing: u8,
    /// What each BAR held when its probe was written. Writing that back ends the probe, even
    /// when it is all ones.
    held: [u32; 6],
}

impl Slot {
    fn dword(&self, register: u16) -> u32 {
        le(&self.space[..], usize::from(register), 4) as u32
    }

    fn set_dword(&mut self, register: u16, value: u32) {
        let at = usize::from(register);
        self.space[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn command(&self) -> u16 {
        self.dword(register::COMMAND) as u16
    }

    fn bar_count(&self) -> u16 {
        match self.space[0x0E] & 0x7F {
            0 => 6,
            1 => 2,
            _ => 0,
        }
    }
}

/// Configuration space as the input gives it, and what the code under test did to it.
pub struct Platform {
    slots: Vec<Slot>,
    accesses: usize,
    /// The first access that broke P2 or P4, and what it broke.
    broken: Option<String>,
}

impl Platform {
    fn slot(&self, at: Address) -> Option<&Slot> {
        self.slots.iter().find(|s| s.at == at)
    }

    fn slot_mut(&mut self, at: Address) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|s| s.at == at)
    }

    fn breaks(&mut self, why: String) {
        if self.broken.is_none() {
            self.broken = Some(why);
        }
    }

    fn dword(&self, at: Address, register: u16) -> u32 {
        self.slot(at).map_or(u32::MAX, |s| s.dword(register))
    }

    fn command(&self, at: Address) -> u16 {
        self.slot(at).map_or(0, Slot::command)
    }

    fn check(&self, what: &str) {
        if let Some(why) = &self.broken {
            panic!("{why}, in {what}");
        }
        assert!(
            self.accesses <= ACCESS_BOUND,
            "P1: {} accesses by {what}",
            self.accesses
        );
    }
}

impl ConfigSpace for Platform {
    fn read32(&mut self, at: Address, register: u16) -> u32 {
        self.accesses += 1;
        assert!(
            self.accesses <= ACCESS_BOUND,
            "P1: a walk past {ACCESS_BOUND} accesses"
        );
        if register >= 4096 || !register.is_multiple_of(4) {
            self.breaks(format!("P2: a read of {at} at {register:#x}"));
            return u32::MAX;
        }
        self.dword(at, register)
    }

    fn write32(&mut self, at: Address, register: u16, value: u32) {
        self.accesses += 1;
        assert!(
            self.accesses <= ACCESS_BOUND,
            "P1: a walk past {ACCESS_BOUND} accesses"
        );
        if register >= 4096 || !register.is_multiple_of(4) {
            self.breaks(format!("P2: a write to {at} at {register:#x}"));
            return;
        }
        let answers = self.slot(at).is_some_and(|s| {
            let vendor = s.dword(register::ID) as u16;
            vendor != 0xFFFF && vendor != 0
        });
        let Some(slot) = self.slot_mut(at).filter(|_| answers) else {
            self.breaks(format!("P2: a write to {at}, which does not answer"));
            return;
        };
        let bar = register
            .checked_sub(register::BAR0)
            .map(|off| off / 4)
            .filter(|&b| b < slot.bar_count());
        let mut why = None;
        if register == register::COMMAND {
            if value >> 16 != 0 {
                why = Some(format!(
                    "P2: {at}'s status half written as {:#06x}, which clears its bits",
                    value >> 16
                ));
            }
            slot.asked_off = value as u16 & DECODE == 0;
            if !slot.asked_off && slot.probing != 0 {
                why = Some(format!(
                    "P4: {at}'s decoding turned on while BARs {:#04x} hold the all-ones probe",
                    slot.probing
                ));
            }
            let old = slot.dword(register);
            let command = (old as u16 & !slot.writable) | (value as u16 & slot.writable);
            let status = (old >> 16) & !(value >> 16);
            slot.set_dword(register, (status << 16) | u32::from(command));
        } else if let Some(b) = bar {
            if value == u32::MAX && !slot.asked_off {
                why = Some(format!(
                    "P4: {at}'s BAR{b} written all ones before decoding was turned off ({:#06x})",
                    slot.command()
                ));
            }
            let old = slot.dword(register);
            let held = &mut slot.held[usize::from(b)];
            if slot.probing & (1 << b) != 0 {
                if value != u32::MAX || value == *held {
                    slot.probing &= !(1 << b);
                }
            } else if value == u32::MAX {
                slot.probing |= 1 << b;
                *held = old;
            }
            let mask = slot.masks[usize::from(b)];
            slot.set_dword(register, (value & mask) | (old & !mask));
        } else {
            why = Some(format!("P2: a write to {at} at {register:#x}"));
        }
        if let Some(why) = why {
            self.breaks(why);
        }
    }
}

// --- What the specifications say each answer must be ---

/// A function's identity and header (PCI Local Bus 3.0 §6.2.1): vendor and device IDs at 00h,
/// revision, programming interface, subclass and class at 08h, header type at 0Eh. Nothing
/// answers where the vendor ID reads FFFFh, or 0, which no vendor has.
fn function_at(p: &Platform, at: Address) -> Option<Function> {
    let id = p.dword(at, register::ID);
    let vendor = id as u16;
    if vendor == 0xFFFF || vendor == 0 {
        return None;
    }
    let [revision, prog_if, subclass, class] = p.dword(at, register::CLASS).to_le_bytes();
    let header = p.dword(at, register::HEADER).to_le_bytes()[2];
    Some(Function {
        at,
        vendor,
        device: (id >> 16) as u16,
        class,
        subclass,
        prog_if,
        revision,
        layout: header & 0x7F,
        multifunction: header & 0x80 != 0,
    })
}

/// The functions software finds on `buses`: function 0 must answer, and functions 1 to 7 are
/// looked for only on a multi-function device.
fn found(p: &Platform, buses: RangeInclusive<u8>) -> Vec<Function> {
    let mut out = Vec::new();
    for bus in buses {
        for device in 0..32 {
            let at = |function| Address {
                bus,
                device,
                function,
            };
            let Some(first) = function_at(p, at(0)) else {
                continue;
            };
            out.push(first);
            if first.multifunction {
                out.extend((1..8).filter_map(|f| function_at(p, at(f))));
            }
        }
    }
    out
}

/// The capability list (PCI Local Bus 3.0 §6.7): only with the status register's bit 4, from
/// the pointer at 34h, each entry's ID and next pointer, the pointers' low two bits masked off,
/// ending at a pointer below 40h, at a repeat, or when `room` are listed.
fn capability_walk(p: &Platform, at: Address, room: usize) -> Vec<(u8, u16)> {
    let byte = |offset: u16| (p.dword(at, offset & !3) >> (8 * (offset & 3))) as u8;
    let mut out: Vec<(u8, u16)> = Vec::new();
    if p.dword(at, register::COMMAND) & (1 << 20) == 0 {
        return out;
    }
    let mut next = u16::from(byte(0x34)) & 0xFC;
    while next >= 0x40 && out.len() < room {
        if out.iter().any(|&(_, seen)| seen == next) {
            break;
        }
        out.push((byte(next), next));
        next = u16::from(byte(next + 1)) & 0xFC;
    }
    out
}

pub fn check_capabilities(p: &Platform, at: Address, room: usize, got: &[(u8, u16)]) {
    assert_eq!(
        got,
        &capability_walk(p, at, room)[..],
        "P3: {at}'s capability list, with room for {room}"
    );
    assert!(
        got.iter()
            .all(|&(_, o)| (0x40..=0xFC).contains(&o) && o.is_multiple_of(4)),
        "P3: a capability outside 40h to FCh"
    );
}

/// The MSI-X capability (PCI Express Base 6.x §7.7.2), where `find` names it: its 12 bytes must
/// end by FFh, and both BIRs must name BARs 0 to 5.
fn msix_rules(p: &Platform, at: Address, find: Option<u16>) -> Option<pci::Msix> {
    let capability = find?;
    if capability > 0x100 - 12 {
        return None;
    }
    let control = p.dword(at, capability) >> 16;
    let table = p.dword(at, capability + 4);
    let pba = p.dword(at, capability + 8);
    let (table_bar, pba_bar) = ((table & 7) as u8, (pba & 7) as u8);
    (table_bar <= 5 && pba_bar <= 5).then(|| pci::Msix {
        capability,
        entries: ((control & 0x7FF) + 1) as u16,
        table_bar,
        table_offset: table & !7,
        pba_bar,
        pba_offset: pba & !7,
    })
}

pub fn check_table(m: &pci::Msix, bar: &Bar, got: Option<u64>) {
    let end = u128::from(m.table_offset) + u128::from(m.entries) * 16;
    let fits = bar.index == m.table_bar
        && bar.kind != BarKind::Io
        && end <= u128::from(bar.size)
        && u128::from(bar.address) + end <= u128::from(u64::MAX);
    assert_eq!(
        got,
        fits.then(|| bar.address + u64::from(m.table_offset)),
        "P3: {m:?}'s table in {bar:?}"
    );
}

/// The size a read-back mask encodes, if its ones run unbroken from the top down to its lowest.
fn encoded(mask: u64) -> Option<u64> {
    if mask == 0 {
        return None;
    }
    let size = 1u64 << mask.trailing_zeros();
    (mask == !(size - 1)).then_some(size)
}

/// The BARs a function's sizing finds (PCI Local Bus 3.0 §6.2.5.1), from each register's value
/// and what it reads back after all ones are written. Bit 0 set is an I/O BAR, sized from bits
/// 31:2; one decoding only 16 bits reads back zeros above them. Otherwise a memory BAR, sized
/// from bits 31:4, prefetchable at bit 3, and 64-bit with its upper half in the next register
/// when bits 2:1 are 10b. A 64-bit BAR in a header's last register has no upper half and is
/// read as a 32-bit one, as the module does.
fn sized(values: &[u32; 6], readback: &[u32; 6], count: u8) -> [Option<Bar>; 6] {
    let mut bars = [None; 6];
    let mut i = 0u8;
    while i < count {
        let (v, m) = (values[usize::from(i)], readback[usize::from(i)]);
        let mut used = 1;
        let bar = if v & 1 == 1 {
            let mut mask = u64::from(m & !3);
            if mask != 0 && mask & 0xFFFF_0000 == 0 {
                mask |= 0xFFFF_0000;
            }
            let mask = if mask == 0 {
                0
            } else {
                mask | (u64::MAX << 32)
            };
            encoded(mask).map(|size| (BarKind::Io, false, u64::from(v & !3), size))
        } else if (v >> 1) & 0b11 == 0b10 && i + 1 < count {
            used = 2;
            let (hv, hm) = (values[usize::from(i) + 1], readback[usize::from(i) + 1]);
            let mask = (u64::from(hm) << 32) | u64::from(m & !0xF);
            let address = (u64::from(hv) << 32) | u64::from(v & !0xF);
            encoded(mask).map(|size| (BarKind::Memory64, v & 8 != 0, address, size))
        } else {
            let low = u64::from(m & !0xF);
            let mask = if low == 0 { 0 } else { low | (u64::MAX << 32) };
            encoded(mask).map(|size| (BarKind::Memory32, v & 8 != 0, u64::from(v & !0xF), size))
        };
        bars[usize::from(i)] = bar.map(|(kind, prefetchable, address, size)| Bar {
            index: i,
            kind,
            prefetchable,
            address,
            size,
        });
        i += used;
    }
    bars
}

/// Whether `[base, base + bytes)` touches memory that is RAM: every region kind but Reserved
/// (2), MMIO (5), firmware memory of another use (17) and kinds `intuence-boot-info` does not
/// know (ADR-0002 B4), and not an empty region.
fn touches_ram(regions: &[MemoryRegion], base: u64, bytes: u64) -> bool {
    let end = u128::from(base) + u128::from(bytes);
    regions.iter().any(|r| {
        let ram = matches!(r.kind, 1 | 3 | 4 | 6..=16);
        let r_end = u128::from(r.base) + u128::from(r.pages) * 4096;
        ram && r.pages != 0 && u128::from(r.base) < end && u128::from(base) < r_end
    })
}

/// `[start, end)` of a memory BAR that decodes a range: not I/O, not at zero, not wrapping.
fn range(bar: &Bar) -> Option<(u128, u128)> {
    let end = u128::from(bar.address) + u128::from(bar.size);
    (bar.kind != BarKind::Io && bar.address != 0 && end <= u128::from(u64::MAX))
        .then_some((u128::from(bar.address), end))
}

fn overlap((s1, e1): (u128, u128), (s2, e2): (u128, u128)) -> bool {
    s1 < e2 && s2 < e1
}

/// `validate_bars`'s documented rules, each memory BAR's first broken rule.
fn verdicts(
    devices: &[Device],
    regions: &[MemoryRegion],
    reserved: &[(u64, u64)],
) -> Vec<(usize, usize, BarRefusal)> {
    let mut out = Vec::new();
    for (d, device) in devices.iter().enumerate() {
        for (b, bar) in device.bars.iter().enumerate() {
            let Some(bar) = bar.filter(|bar| bar.kind != BarKind::Io) else {
                continue;
            };
            let end = u128::from(bar.address) + u128::from(bar.size);
            let alone = if bar.address == 0 {
                Some(BarRefusal::Zero)
            } else if end > u128::from(u64::MAX) {
                Some(BarRefusal::Wraps)
            } else if !bar.address.is_multiple_of(bar.size) {
                Some(BarRefusal::Misaligned)
            } else if bar.size > MAX_BAR_SIZE {
                Some(BarRefusal::TooLarge)
            } else if touches_ram(regions, bar.address, bar.size) {
                Some(BarRefusal::Ram)
            } else if reserved.iter().any(|&(base, len)| {
                overlap(
                    (u128::from(bar.address), end),
                    (
                        u128::from(base),
                        (u128::from(base) + u128::from(len)).min(u128::from(u64::MAX)),
                    ),
                )
            }) {
                Some(BarRefusal::Reserved)
            } else {
                None
            };
            let overlapped = range(&bar).is_some_and(|mine| {
                devices.iter().enumerate().any(|(e, other)| {
                    other.bars.iter().enumerate().any(|(c, o)| {
                        (e, c) != (d, b)
                            && o.as_ref()
                                .and_then(range)
                                .is_some_and(|theirs| overlap(mine, theirs))
                    })
                })
            });
            if let Some(why) = alone.or(overlapped.then_some(BarRefusal::OverlapsBar)) {
                out.push((d, b, why));
            }
        }
    }
    out
}

pub fn check_validation(
    before: &[Device],
    after: &[Device],
    regions: &[MemoryRegion],
    reserved: &[(u64, u64)],
    refused: &[(Address, Bar, BarRefusal)],
) {
    let expected = verdicts(before, regions, reserved);
    let named: Vec<(Address, Bar, BarRefusal)> = expected
        .iter()
        .filter_map(|&(d, b, why)| Some((before[d].function.at, before[d].bars[b]?, why)))
        .collect();
    assert_eq!(refused, &named[..], "P5: the BARs refused, and why");
    for (d, (was, now)) in before.iter().zip(after).enumerate() {
        for (b, (old, new)) in was.bars.iter().zip(&now.bars).enumerate() {
            let refused = expected.iter().any(|&(e, c, _)| (e, c) == (d, b));
            let kept = if refused { None } else { *old };
            assert_eq!(
                *new, kept,
                "P5: {}'s BAR{b} after validation",
                was.function.at
            );
        }
    }
}

/// The bus numbers a bridge claims (PCI-to-PCI Bridge 1.2 §3.2.5.3): primary, secondary and
/// subordinate at 18h, believed only for a type 1 header with a secondary bus that is set and
/// not above the subordinate.
fn bus_numbers(p: &Platform, f: &Function) -> Option<(u8, u8, u8)> {
    if f.layout != 1 {
        return None;
    }
    let [primary, secondary, subordinate, _] = p.dword(f.at, register::BRIDGE_BUSES).to_le_bytes();
    (secondary != 0 && secondary <= subordinate).then_some((primary, secondary, subordinate))
}

/// `bridges_above`'s documented walk: up from the function's bus, each step the one listed
/// bridge on its own primary bus whose secondary bus is above it and is the bus below; two such
/// bridges are an error.
fn path_up(p: &Platform, devices: &[Device], at: Address) -> Result<Vec<Address>, &'static str> {
    let mut chain = Vec::new();
    let mut child = at.bus;
    loop {
        let claims: Vec<Address> = devices
            .iter()
            .filter_map(|d| {
                let (primary, secondary, _) = bus_numbers(p, &d.function)?;
                let at = d.function.at;
                (primary == at.bus && secondary > at.bus && secondary == child).then_some(at)
            })
            .collect();
        match claims[..] {
            [] => {
                chain.reverse();
                return Ok(chain);
            }
            [bridge] => {
                chain.push(bridge);
                child = bridge.bus;
            }
            _ => return Err("two bridges claim the same bus"),
        }
    }
}

/// Bus mastering opened for `at` along `above`. On success the function and every bridge read
/// it on. On refusal the function's bit and those of the bridges this call opened are cleared
/// again: each reads off, unless the device holds the bit on, which no write changes. A bridge
/// that read it on before is left on. No other function's command register changes either way.
pub fn check_open(
    before: &Platform,
    after: &Platform,
    at: Address,
    above: &[Address],
    got: Result<u16, &'static str>,
) {
    let on = |p: &Platform, a: Address| p.command(a) & BUS_MASTER != 0;
    let held = |a: Address| after.slot(a).is_some_and(|s| s.writable & BUS_MASTER == 0);
    match got {
        Ok(command) => assert!(
            on(after, at) && command == after.command(at) && above.iter().all(|&b| on(after, b)),
            "P7: bus mastering opened for {at} along {above:?}, but it does not read on"
        ),
        Err(_) => assert!(
            (!on(after, at) || held(at))
                && above
                    .iter()
                    .all(|&b| on(before, b) || !on(after, b) || held(b)),
            "P7: bus mastering refused for {at} along {above:?}, but left on"
        ),
    }
    for s in &before.slots {
        if s.at != at && !above.contains(&s.at) {
            assert_eq!(
                s.command(),
                after.command(s.at),
                "P7: opening bus mastering for {at} changed {}",
                s.at
            );
        }
    }
}

/// What the MCFG's walk gives: its result, the allocations kept, and those refused with why.
type Allocations = (Result<usize, McfgError>, Vec<Ecam>, Vec<(McfgError, Ecam)>);

/// MCFG's allocations (PCI Firmware 3.3 §4.1.2), as the module documents its walk: 16-byte
/// structures after the 44-byte header; each refused on its own when its base is not 1 MiB
/// aligned or its window is empty or wraps, or its segment was named before, or there is no
/// room; the whole table refused only when the structures do not fill it.
fn allocation_rules(mcfg: &[u8], room: usize) -> Allocations {
    if mcfg.len() < 44 || !(mcfg.len() - 44).is_multiple_of(16) {
        return (Err(McfgError::Length(mcfg.len())), Vec::new(), Vec::new());
    }
    let (mut kept, mut refused): (Vec<Ecam>, Vec<(McfgError, Ecam)>) = (Vec::new(), Vec::new());
    for (i, a) in mcfg[44..].chunks(16).enumerate() {
        let ecam = Ecam {
            base: le(a, 0, 8),
            segment: le(a, 8, 2) as u16,
            start_bus: a[10],
            end_bus: a[11],
        };
        let window = u128::from(ecam.base) + (u128::from(ecam.end_bus) + 1) * (1 << 20);
        if !ecam.base.is_multiple_of(1 << 20)
            || ecam.end_bus < ecam.start_bus
            || window > u128::from(u64::MAX)
        {
            refused.push((McfgError::Allocation(i), ecam));
        } else if kept.iter().any(|e| e.segment == ecam.segment) {
            refused.push((McfgError::DuplicateSegment(i), ecam));
        } else if kept.len() < room {
            kept.push(ecam);
        } else {
            refused.push((McfgError::TooMany, ecam));
        }
    }
    (Ok(kept.len()), kept, refused)
}

pub fn check_ecam(e: &Ecam, at: Address, register: u16, got: Option<u64>) {
    let inside = (e.start_bus..=e.end_bus).contains(&at.bus)
        && at.device < 32
        && at.function < 8
        && register < 4096
        && register.is_multiple_of(4);
    let offset = inside.then(|| {
        (u64::from(at.bus - e.start_bus) << 20)
            | (u64::from(at.device) << 15)
            | (u64::from(at.function) << 12)
            | u64::from(register)
    });
    assert_eq!(got, offset, "P6: {at} at {register:#x} in {e:?}");
    if let (Some(o), Some((_, len))) = (got, e.window()) {
        assert!(
            o < len,
            "P6: offset {o:#x} past the window's {len:#x} bytes"
        );
    }
}

pub fn check_enumerate(
    p: &Platform,
    buses: RangeInclusive<u8>,
    out: &[Function],
    got: Result<usize, usize>,
) {
    let expected = found(p, buses.clone());
    let room = out.len();
    let n = expected.len().min(room);
    let result = if expected.len() <= room {
        Ok(n)
    } else {
        Err(room)
    };
    assert!(
        got == result && out[..n] == expected[..n],
        "P7: enumerate on {buses:?} with room for {room}: {got:?}, {:?}",
        &out[..n]
    );
}

pub fn check_msix(p: &Platform, at: Address, got: Option<pci::Msix>) {
    let first = capability_walk(p, at, 48)
        .into_iter()
        .find(|&(id, _)| id == MSIX)
        .map(|(_, o)| o);
    assert_eq!(got, msix_rules(p, at, first), "P3: {at}'s MSI-X");
}

/// Transactions Pending: Device Status bit 5, bit 21 of the dword at the PCI Express capability's
/// offset 08h (PCI Express Base 6.x §7.5.3.5), from a function that does not read all ones.
pub fn check_pending(p: &Platform, at: Address, capability: u16, got: bool) {
    let dword = p.dword(at, capability + 8);
    assert_eq!(
        got,
        dword != u32::MAX && dword & (1 << 21) != 0,
        "P3: {at}'s Transactions Pending"
    );
}

/// A function's BARs restored: each BAR register and the command register hold what they held
/// before sizing.
pub fn check_restored(before: &Platform, after: &Platform, at: Address, count: u8) {
    for b in 0..u16::from(count) {
        let reg = register::BAR0 + 4 * b;
        assert_eq!(
            after.dword(at, reg),
            before.dword(at, reg),
            "P4: {at}'s BAR{b} not restored"
        );
    }
    assert_eq!(
        after.command(at),
        before.command(at),
        "P4: {at}'s command register not restored"
    );
}

pub fn check_sized(values: &[u32; 6], readback: &[u32; 6], count: u8, got: &[Option<Bar>; 6]) {
    assert_eq!(*got, sized(values, readback, count), "P4: the BARs sized");
}

pub fn check_path(
    p: &Platform,
    devices: &[Device],
    at: Address,
    got: &Result<Vec<Address>, &'static str>,
) {
    assert_eq!(*got, path_up(p, devices, at), "P7: the bridges above {at}");
}

// --- The run ---

fn platform(c: &mut Cursor) -> Platform {
    let count = 1 + usize::from(c.u8()) % FUNCTIONS;
    let mut slots: Vec<Slot> = Vec::new();
    for _ in 0..count {
        let at = Address {
            bus: c.u8() % 4,
            device: c.u8() % 32,
            function: c.u8() % 8,
        };
        let writable = c.u16();
        let masks: [u32; 6] = core::array::from_fn(|_| c.u32());
        let mut space = Box::new([0u8; 4096]);
        space[..GIVEN].copy_from_slice(&c.bytes::<GIVEN>());
        if !slots.iter().any(|s| s.at == at) {
            slots.push(Slot {
                at,
                space,
                writable,
                masks,
                asked_off: false,
                probing: 0,
                held: [0; 6],
            });
        }
    }
    Platform {
        slots,
        accesses: 0,
        broken: None,
    }
}

fn snapshot(p: &Platform) -> Platform {
    Platform {
        slots: p
            .slots
            .iter()
            .map(|s| Slot {
                at: s.at,
                space: s.space.clone(),
                writable: s.writable,
                masks: s.masks,
                asked_off: false,
                probing: 0,
                held: [0; 6],
            })
            .collect(),
        accesses: 0,
        broken: None,
    }
}

fn functions_found(p: &mut Platform, c: &mut Cursor) -> Vec<Function> {
    let low = c.u8() % 4;
    let buses = low..=low + c.u8() % 2;
    let room = usize::from(c.u8() % 9);
    let mut out = vec![Function::default(); room];
    let got = pci::enumerate(p, buses.clone(), &mut out);
    p.check("enumerate");
    check_enumerate(p, buses, &out, got);
    let mut every = Vec::new();
    let _ = pci::for_every_function(p, 0..=3, |_, f| {
        every.push(f.at);
        ControlFlow::Continue(())
    });
    p.check("for_every_function");
    let mut answering: Vec<Address> = p
        .slots
        .iter()
        .filter(|s| function_at(p, s.at).is_some())
        .map(|s| s.at)
        .collect();
    answering.sort();
    assert_eq!(
        every, answering,
        "P7: for_every_function visits what answers"
    );
    for &at in &answering {
        assert_eq!(
            pci::read_function(p, at),
            function_at(p, at),
            "P7: {at}'s identity and header"
        );
    }
    p.check("read_function");
    // The device list the bring-up keeps: what `enumerate` finds, here on all four buses.
    found(p, 0..=3)
}

fn lists(p: &mut Platform, f: &Function, room: usize, bars: &[Option<Bar>; 6]) {
    let at = f.at;
    let mut out = vec![(0u8, 0u16); room];
    let n = pci::capabilities(p, at, &mut out);
    p.check("capabilities");
    check_capabilities(p, at, room, &out[..n.min(room)]);
    assert!(n <= room, "P3: {n} capabilities listed in room for {room}");
    let all = capability_walk(p, at, 48);
    let first = |id: u8| all.iter().find(|&&(c, _)| c == id).map(|&(_, o)| o);
    for id in [
        MSIX,
        PCI_EXPRESS,
        0x05,
        all.first().map_or(0, |&(id, _)| id),
    ] {
        assert_eq!(
            pci::find_capability(p, at, id),
            first(id),
            "P3: {at}'s first capability {id:#04x}"
        );
    }
    let msix = pci::msix(p, at);
    p.check("msix");
    check_msix(p, at, msix);
    if let Some(m) = msix {
        for bar in bars.iter().flatten() {
            check_table(&m, bar, m.table_address(bar));
        }
    }
    if let Some(cap) = first(PCI_EXPRESS) {
        let pending = pci::transactions_pending(p, at, cap);
        p.check("transactions_pending");
        check_pending(p, at, cap, pending);
    }
}

fn size(p: &mut Platform, f: &Function) -> [Option<Bar>; 6] {
    let at = f.at;
    let count = f.bar_count();
    let before = snapshot(p);
    let slot = before.slot(at).expect("a function that answers has a slot");
    let values: [u32; 6] = core::array::from_fn(|b| slot.dword(register::BAR0 + 4 * b as u16));
    // What each register reads after all ones are written: the mask's bits, the rest kept.
    let readback: [u32; 6] = core::array::from_fn(|b| slot.masks[b] | (values[b] & !slot.masks[b]));
    let got = pci::size_bars(p, f);
    p.check("size_bars");
    check_restored(&before, p, at, count);
    check_sized(&values, &readback, count, &got);
    got
}

fn bus_mastering(p: &mut Platform, devices: &[Device], c: &mut Cursor) {
    for d in devices {
        let at = d.function.at;
        assert_eq!(
            pci::bridge_buses(p, &d.function),
            bus_numbers(p, &d.function).map(|(_, s, sub)| s..=sub),
            "P7: the buses behind {at}"
        );
        let path = pci::bridges_above(p, devices, at);
        p.check("bridges_above");
        check_path(p, devices, at, &path);
        let before = p.command(at);
        let master = pci::clear_bus_master(p, at);
        p.check("clear_bus_master");
        assert!(
            master.was_on == (before & BUS_MASTER != 0)
                && master.still_on == (p.command(at) & BUS_MASTER != 0)
                && pci::bus_master_on(p, at) == master.still_on,
            "P7: clearing {at}'s bus mastering: {master:?}"
        );
    }
    let pick = usize::from(c.u8());
    let Some(d) = devices.get(pick % devices.len().max(1)) else {
        return;
    };
    let at = d.function.at;
    if let Ok(above) = path_up(p, devices, at) {
        let before = snapshot(p);
        let got = pci::open_bus_master(p, at, &above);
        p.check("open_bus_master");
        check_open(&before, p, at, &above, got);
    }
    let bit = 1u16 << (c.u8() % 16);
    let before = p.command(at);
    let got = pci::set_command_bit(p, at, bit);
    p.check("set_command_bit");
    let now = p.command(at);
    assert_eq!(
        got,
        (now & bit != 0).then_some(now),
        "P7: setting bit {bit:#06x} of {at}'s command register ({before:#06x})"
    );
    pci::disable_function(p, at);
    p.check("disable_function");
    let slot = p.slot(at).expect("answers");
    assert_eq!(
        slot.command() & (DECODE | BUS_MASTER) & slot.writable,
        0,
        "P7: {at} still decodes or masters the bus after disable_function"
    );
}

fn regions(c: &mut Cursor) -> (Vec<MemoryRegion>, Vec<(u64, u64)>) {
    let regions = (0..2)
        .map(|_| MemoryRegion {
            base: c.u64() & !0xFFF,
            pages: u64::from(c.u32()),
            kind: u32::from(c.u8() % 20),
            reserved: 0,
        })
        .collect();
    let mut reserved: Vec<(u64, u64)> = (0..2).map(|_| (c.u64(), c.u64())).collect();
    reserved.push((LAPIC_BASE, LAPIC_SPAN));
    (regions, reserved)
}

fn mcfg(c: &mut Cursor) {
    let room = usize::from(c.u8() % 5);
    let (at, register) = (
        Address {
            bus: c.u8(),
            device: c.u8() % 40,
            function: c.u8() % 10,
        },
        c.u16() % 4200,
    );
    let table = c.rest();
    let mut out = vec![Ecam::default(); room];
    let mut refused = Vec::new();
    let got = pci::mcfg_allocations(table, &mut out, |why, e| refused.push((why, e)));
    let (expected, kept, refusals) = allocation_rules(table, room);
    let n = got.unwrap_or(0).min(room);
    assert!(
        got == expected && out[..n] == kept[..] && refused == refusals,
        "P6: the MCFG's allocations: {got:?}, {:?}, {refused:?}",
        &out[..n]
    );
    for e in &kept {
        let start = u128::from(e.base) + (u128::from(e.start_bus) << 20);
        let len = (u128::from(e.end_bus - e.start_bus) + 1) << 20;
        assert_eq!(
            e.window(),
            Some((start as u64, len as u64)),
            "P6: {e:?}'s window"
        );
        assert_eq!(e.buses(), e.start_bus..=e.end_bus, "P6: {e:?}'s buses");
        check_ecam(e, at, register, e.offset(at, register));
        let inside = Address {
            bus: e.start_bus.saturating_add(at.bus % 2).min(e.end_bus),
            device: at.device % 32,
            function: at.function % 8,
        };
        check_ecam(
            e,
            inside,
            register & 0xFFC,
            e.offset(inside, register & 0xFFC),
        );
    }
}

/// One input.
pub fn exercise(data: &[u8]) {
    let mut c = Cursor::new(data);
    let mut p = platform(&mut c);
    let functions = functions_found(&mut p, &mut c);
    let room = usize::from(c.u8() % 49);
    let mut devices = Vec::new();
    for f in &functions {
        let bars = size(&mut p, f);
        lists(&mut p, f, room, &bars);
        devices.push(Device { function: *f, bars });
    }
    let (regions, reserved) = regions(&mut c);
    let before = devices.clone();
    let mut refused = Vec::new();
    pci::validate_bars(&mut devices, &regions, &reserved, |at, bar, why| {
        refused.push((at, bar, why));
    });
    check_validation(&before, &devices, &regions, &reserved, &refused);
    bus_mastering(&mut p, &before, &mut c);
    mcfg(&mut c);
}

// --- Seeds ---

/// One function's input: its address, writable command bits, BAR masks and first 256 bytes.
struct Given {
    at: (u8, u8, u8),
    writable: u16,
    masks: [u32; 6],
    space: [u8; GIVEN],
}

fn set(space: &mut [u8; GIVEN], at: usize, bytes: &[u8]) {
    space[at..at + bytes.len()].copy_from_slice(bytes);
}

/// A function with `vendor` and `device`, of class `class`, with header `header`, its command
/// register at `command` with the capability list's status bit, and BARs `bars`.
fn given(
    at: (u8, u8, u8),
    class: [u8; 3],
    header: u8,
    command: u16,
    bars: &[(usize, u32, u32)],
) -> Given {
    let mut space = [0u8; GIVEN];
    set(&mut space, 0, &0x1234_8086u32.to_le_bytes());
    set(
        &mut space,
        4,
        &(u32::from(command) | (1 << 20)).to_le_bytes(),
    );
    set(&mut space, 9, &[class[2], class[1], class[0]]);
    space[0x0E] = header;
    let mut masks = [0u32; 6];
    for &(i, value, mask) in bars {
        set(&mut space, 0x10 + 4 * i, &value.to_le_bytes());
        masks[i] = mask;
    }
    Given {
        at,
        writable: 0x0407,
        masks,
        space,
    }
}

fn seed(functions: &[Given], tail: &[u8]) -> Vec<u8> {
    let mut s = vec![functions.len() as u8 - 1];
    for f in functions {
        s.extend([f.at.0, f.at.1, f.at.2]);
        s.extend(f.writable.to_le_bytes());
        for m in f.masks {
            s.extend(m.to_le_bytes());
        }
        s.extend(f.space);
    }
    s.extend(tail);
    s
}

/// The rest of an input: buses 0 to 1, room for eight functions and 48 capabilities, RAM below
/// 2 GiB, one reserved range, and an MCFG with one allocation for buses 0 to 255.
fn tail(pick: u8, bit: u8, mcfg_extra: &[u8]) -> Vec<u8> {
    let mut t = vec![0, 1, 8, 48];
    t.extend(0u64.to_le_bytes());
    t.extend((0x8_0000u32).to_le_bytes());
    t.push(1);
    t.extend(0x1_0000_0000u64.to_le_bytes());
    t.extend(0x1_0000u32.to_le_bytes());
    t.push(2);
    t.extend(0xFED0_0000u64.to_le_bytes());
    t.extend(0x1000u64.to_le_bytes());
    t.extend(0u64.to_le_bytes());
    t.extend(0u64.to_le_bytes());
    t.push(pick);
    t.push(bit);
    t.push(4);
    t.extend([0, 3, 2]);
    t.extend(0x10u16.to_le_bytes());
    let mut mcfg = vec![0u8; 44];
    mcfg.extend(0xE000_0000u64.to_le_bytes());
    mcfg.extend(0u16.to_le_bytes());
    mcfg.extend([0, 0xFF, 0, 0, 0, 0]);
    mcfg.extend(mcfg_extra);
    t.extend(mcfg);
    t
}

/// A host bridge at 00:00.0 whose Bus Master Enable is read-only and on; a bridge at 00:01.0 to
/// bus 1; and an NVMe controller at 01:00.0 with a 64-bit BAR, MSI-X and a PCI Express
/// capability.
fn tree() -> Vec<Given> {
    let mut host = given((0, 0, 0), [0x06, 0x00, 0x00], 0x00, 0x0006, &[]);
    host.writable = 0x0003;
    let mut bridge = given(
        (0, 1, 0),
        [0x06, 0x04, 0x00],
        0x01,
        0x0006,
        &[(0, 0xFE90_0000, 0xFFFF_F000)],
    );
    set(&mut bridge.space, 0x18, &[0, 1, 1, 0]);
    let mut nvme = given(
        (1, 0, 0),
        [0x01, 0x08, 0x02],
        0x00,
        0x0006,
        &[(0, 0xFE80_0004, 0xFFFF_C000), (1, 0, 0xFFFF_FFFF)],
    );
    nvme.space[0x34] = 0x40;
    set(&mut nvme.space, 0x40, &[MSIX, 0x50, 31, 0x00]);
    set(&mut nvme.space, 0x44, &0x2000u32.to_le_bytes());
    set(&mut nvme.space, 0x48, &0x3000u32.to_le_bytes());
    set(&mut nvme.space, 0x50, &[PCI_EXPRESS, 0x00, 0x02, 0x00]);
    set(&mut nvme.space, 0x58, &(1u32 << 21).to_le_bytes());
    vec![host, bridge, nvme]
}

/// Two bridges, 00:01.0 to buses 1 and 2 and 01:00.0 to bus 2, and an endpoint at 02:00.0 with a
/// 64-bit BAR: a path two bridges long.
fn two_levels() -> Vec<Given> {
    let mut upper = given((0, 1, 0), [0x06, 0x04, 0x00], 0x01, 0x0006, &[]);
    set(&mut upper.space, 0x18, &[0, 1, 2, 0]);
    let mut lower = given((1, 0, 0), [0x06, 0x04, 0x00], 0x01, 0x0006, &[]);
    set(&mut lower.space, 0x18, &[1, 2, 2, 0]);
    let endpoint = given(
        (2, 0, 0),
        [0x02, 0x00, 0x00],
        0x00,
        0x0002,
        &[(0, 0xFD00_000C, 0xFFF0_0000), (1, 0, 0xFFFF_FFFF)],
    );
    vec![upper, lower, endpoint]
}

/// The committed seeds: the tree above; a multi-function device whose BARs overlap RAM, each
/// other and the local APIC; a capability list with a loop; an I/O BAR and a 64-bit BAR in the
/// last register; an MCFG with a duplicate segment and a misaligned base; and a path two
/// bridges long.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut seeds = vec![seed(&tree(), &tail(2, 2, &[]))];

    let mut f0 = given(
        (0, 3, 0),
        [0x02, 0x00, 0x00],
        0x80,
        0x0003,
        &[(0, 0xC000_0000, 0xFFF0_0000), (1, 0xFEE0_0000, 0xFFFF_F000)],
    );
    f0.space[0x34] = 0x40;
    set(&mut f0.space, 0x40, &[0x05, 0x48, 0, 0]);
    set(&mut f0.space, 0x48, &[0x09, 0x40, 0, 0]);
    let f1 = given(
        (0, 3, 1),
        [0x02, 0x00, 0x00],
        0x00,
        0x0002,
        &[
            (0, 0xC000_0000, 0xFFF0_0000),
            (2, 0x4000_0000, 0xFFFF_0000),
            (5, 0xD000_0004, 0xFFFF_0000),
        ],
    );
    let mut dup = 0xF000_0000u64.to_le_bytes().to_vec();
    dup.extend(0u16.to_le_bytes());
    dup.extend([0, 0x0F, 0, 0, 0, 0]);
    dup.extend(0xF010_0001u64.to_le_bytes());
    dup.extend(1u16.to_le_bytes());
    dup.extend([0, 0x0F, 0, 0, 0, 0]);
    seeds.push(seed(&[f0, f1], &tail(0, 1, &dup)));

    let io = given(
        (1, 7, 0),
        [0x07, 0x00, 0x02],
        0x00,
        0x0001,
        &[(0, 0x0000_C001, 0x0000_FFE0), (5, 0xFD00_0004, 0xFFFF_F000)],
    );
    seeds.push(seed(&[io], &tail(0, 0, &[0; 7])));
    seeds.push(seed(&two_levels(), &tail(2, 2, &[])));
    seeds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_seeds_are_current() {
        crate::devices::check_seeds("pci", &seeds());
    }

    #[test]
    fn every_seed_runs_clean() {
        for seed in seeds() {
            exercise(&seed);
        }
        exercise(&[]);
        exercise(&[0xFF; 1200]);
    }

    #[test]
    fn the_tree_seed_reaches_its_paths() {
        let s = seeds();
        let mut c = Cursor::new(&s[0]);
        let mut p = platform(&mut c);
        let functions = functions_found(&mut p, &mut c);
        assert_eq!(functions.len(), 3);
        let nvme = functions[2];
        let bars = size(&mut p, &nvme);
        assert_eq!(
            bars[0].map(|b| (b.kind, b.size)),
            Some((BarKind::Memory64, 0x4000))
        );
        let m = pci::msix(&mut p, nvme.at).unwrap();
        assert_eq!((m.entries, m.table_bar, m.table_offset), (32, 0, 0x2000));
        assert!(m.table_address(&bars[0].unwrap()).is_some());
        assert!(pci::transactions_pending(&mut p, nvme.at, 0x50));
        let devices: Vec<Device> = functions
            .iter()
            .map(|&function| Device {
                function,
                bars: [None; 6],
            })
            .collect();
        assert_eq!(
            pci::bridges_above(&mut p, &devices, nvme.at),
            Ok(vec![functions[1].at])
        );
    }

    #[test]
    fn the_overlap_seed_refuses_what_it_should() {
        let s = seeds();
        let mut c = Cursor::new(&s[1]);
        let mut p = platform(&mut c);
        let functions = functions_found(&mut p, &mut c);
        let devices: Vec<Device> = functions
            .iter()
            .map(|f| Device {
                function: *f,
                bars: size(&mut p, f),
            })
            .collect();
        let regions = [MemoryRegion {
            base: 0,
            pages: 0x8_0000,
            kind: 1,
            reserved: 0,
        }];
        let reserved = [(LAPIC_BASE, LAPIC_SPAN)];
        let why: Vec<BarRefusal> = verdicts(&devices, &regions, &reserved)
            .into_iter()
            .map(|(_, _, w)| w)
            .collect();
        assert_eq!(
            why,
            [
                BarRefusal::OverlapsBar,
                BarRefusal::Reserved,
                BarRefusal::OverlapsBar,
                BarRefusal::Ram
            ]
        );
    }

    #[test]
    fn the_two_level_seed_opens_both_bridges() {
        let s = seeds();
        let mut c = Cursor::new(&s[3]);
        let mut p = platform(&mut c);
        let functions = functions_found(&mut p, &mut c);
        let devices: Vec<Device> = functions
            .iter()
            .map(|&function| Device {
                function,
                bars: [None; 6],
            })
            .collect();
        let endpoint = functions[2].at;
        let above = pci::bridges_above(&mut p, &devices, endpoint).unwrap();
        assert_eq!(above, vec![functions[0].at, functions[1].at]);
        assert!(pci::open_bus_master(&mut p, endpoint, &above).is_ok());
    }

    fn nvme_at() -> Address {
        Address {
            bus: 1,
            device: 0,
            function: 0,
        }
    }

    #[test]
    #[should_panic(expected = "P2")]
    fn a_write_to_a_function_that_does_not_answer_fails_p2() {
        let mut p = Platform {
            slots: vec![Slot {
                at: Address::default(),
                space: Box::new([0; 4096]),
                writable: 0xFFFF,
                masks: [0; 6],
                asked_off: false,
                probing: 0,
                held: [0; 6],
            }],
            accesses: 0,
            broken: None,
        };
        p.write32(Address::default(), register::COMMAND, 0);
        p.check("a test");
    }

    #[test]
    #[should_panic(expected = "P4")]
    fn decoding_turned_on_while_a_bar_is_probed_fails_p4() {
        let mut p = platform(&mut Cursor::new(&seeds()[0]));
        p.write32(nvme_at(), register::COMMAND, 0);
        p.write32(nvme_at(), register::BAR0, u32::MAX);
        p.write32(nvme_at(), register::COMMAND, u32::from(MEMORY));
        p.check("a test");
    }

    /// The input the `pci` target found on 2026-11-29 against the first form of P4: 01:07.0 with
    /// I/O decoding on and BAR5 holding all ones, which `size_bars` writes back before it turns
    /// decoding on again. The judge took that write for the probe left in place.
    #[test]
    fn a_bar_that_held_all_ones_written_back_passes_p4() {
        let mut p = platform(&mut Cursor::new(&seeds()[2]));
        let at = Address {
            bus: 1,
            device: 7,
            function: 0,
        };
        p.slot_mut(at)
            .unwrap()
            .set_dword(register::BAR0 + 4 * 5, u32::MAX);
        let f = function_at(&p, at).unwrap();
        assert_ne!(p.command(at) & DECODE, 0, "the function decodes");
        size(&mut p, &f);
    }

    #[test]
    #[should_panic(expected = "P4")]
    fn a_probe_written_twice_and_left_fails_p4() {
        let mut p = platform(&mut Cursor::new(&seeds()[0]));
        p.write32(nvme_at(), register::COMMAND, 0);
        p.write32(nvme_at(), register::BAR0, u32::MAX);
        p.write32(nvme_at(), register::BAR0, u32::MAX);
        p.write32(nvme_at(), register::COMMAND, u32::from(MEMORY));
        p.check("a test");
    }

    #[test]
    #[should_panic(expected = "P4")]
    fn a_bar_left_at_its_probe_fails_p4() {
        let before = platform(&mut Cursor::new(&seeds()[0]));
        let mut after = snapshot(&before);
        after
            .slot_mut(nvme_at())
            .unwrap()
            .set_dword(register::BAR0, u32::MAX);
        check_restored(&before, &after, nvme_at(), 6);
    }

    #[test]
    #[should_panic(expected = "P4")]
    fn a_bar_where_none_is_implemented_fails_p4() {
        let mut got = [None; 6];
        got[0] = Some(Bar {
            index: 0,
            kind: BarKind::Memory32,
            prefetchable: false,
            address: 0,
            size: 16,
        });
        check_sized(&[0; 6], &[0; 6], 6, &got);
    }

    #[test]
    #[should_panic(expected = "P3")]
    fn an_msix_capability_missed_fails_p3() {
        let p = platform(&mut Cursor::new(&seeds()[0]));
        check_msix(&p, nvme_at(), None);
    }

    #[test]
    #[should_panic(expected = "P3")]
    fn transactions_pending_missed_fails_p3() {
        let p = platform(&mut Cursor::new(&seeds()[0]));
        check_pending(&p, nvme_at(), 0x50, false);
    }

    #[test]
    #[should_panic(expected = "P7")]
    fn a_bridge_left_off_the_path_fails_p7() {
        let seeds = seeds();
        let mut c = Cursor::new(&seeds[0]);
        let mut p = platform(&mut c);
        let functions = functions_found(&mut p, &mut c);
        let devices: Vec<Device> = functions
            .iter()
            .map(|&function| Device {
                function,
                bars: [None; 6],
            })
            .collect();
        check_path(&p, &devices, nvme_at(), &Ok(Vec::new()));
    }

    #[test]
    #[should_panic(expected = "P7")]
    fn an_enumeration_that_fitted_nothing_called_whole_fails_p7() {
        let p = platform(&mut Cursor::new(&seeds()[0]));
        check_enumerate(&p, 0..=1, &[], Ok(0));
    }

    #[test]
    fn a_refusal_where_the_device_holds_bus_mastering_on_passes_p7() {
        let mut p = platform(&mut Cursor::new(&seeds()[0]));
        p.slot_mut(nvme_at()).unwrap().writable = 0x0003;
        let before = snapshot(&p);
        check_open(&before, &p, nvme_at(), &[], Err("a test"));
    }

    #[test]
    #[should_panic(expected = "P2")]
    fn a_status_half_written_as_ones_fails_p2() {
        let mut p = platform(&mut Cursor::new(&seeds()[0]));
        let at = Address::default();
        p.write32(at, register::COMMAND, 1 << 20);
        p.check("a test");
    }

    #[test]
    #[should_panic(expected = "P4")]
    fn a_bar_probed_while_decoding_fails_p4() {
        let mut p = platform(&mut Cursor::new(&seeds()[0]));
        let at = Address {
            bus: 1,
            device: 0,
            function: 0,
        };
        p.write32(at, register::BAR0, u32::MAX);
        p.check("a test");
    }

    #[test]
    #[should_panic(expected = "P3")]
    fn a_capability_list_that_misses_one_fails_p3() {
        let p = platform(&mut Cursor::new(&seeds()[0]));
        let at = Address {
            bus: 1,
            device: 0,
            function: 0,
        };
        check_capabilities(&p, at, 48, &[(MSIX, 0x40)]);
    }

    #[test]
    #[should_panic(expected = "P5")]
    fn a_bar_on_ram_kept_fails_p5() {
        let f = Function::default();
        let bar = Bar {
            index: 0,
            kind: BarKind::Memory32,
            prefetchable: false,
            address: 0x1000_0000,
            size: 0x1000,
        };
        let mut bars = [None; 6];
        bars[0] = Some(bar);
        let devices = [Device { function: f, bars }];
        let regions = [MemoryRegion {
            base: 0,
            pages: 0x10_0000,
            kind: 1,
            reserved: 0,
        }];
        check_validation(&devices, &devices, &regions, &[], &[]);
    }

    #[test]
    #[should_panic(expected = "P6")]
    fn an_offset_past_the_window_fails_p6() {
        let e = Ecam {
            base: 0,
            segment: 0,
            start_bus: 0,
            end_bus: 0,
        };
        let at = Address {
            bus: 1,
            device: 0,
            function: 0,
        };
        check_ecam(&e, at, 0, Some(1 << 20));
    }

    #[test]
    #[should_panic(expected = "P7")]
    fn bus_mastering_left_on_after_a_refusal_fails_p7() {
        let p = platform(&mut Cursor::new(&seeds()[0]));
        let at = Address {
            bus: 1,
            device: 0,
            function: 0,
        };
        check_open(&p, &p, at, &[], Err("a test"));
    }
}
