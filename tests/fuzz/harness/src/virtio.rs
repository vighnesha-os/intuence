//! The kernel's virtio-net structures and capability walk (`framekernel::virtio`; virtio 1.1;
//! CLAUDE.md §31, §54), fed what a device hands the driver (TASKS item 153, the device parsers),
//! as `framekernel/src/virtionet.rs` takes them.
//!
//! The input is, in order:
//! - a function's first 256 bytes of configuration space;
//! - its six BARs, each a kind, an address and a size;
//! - the features the device offers and those the driver wants;
//! - a queue's notification offset;
//! - the device's net configuration and a packet's first bytes, the rest.
//!
//! Each run is judged by rules read again here from virtio 1.1 and the module's
//! documentation, not imported:
//!
//! - **V1:** nothing panics.
//! - **V2:** `find_caps` gives what an independent walk gives (§4.1.4). The walk needs the
//!   status register's capability bit. It follows the list from 34h, each pointer's two reserved
//!   low bits masked off (PCI Local Bus 3.0 §6.7, as `pci::capabilities` masks them), through
//!   pointers at 40h or above, for at most 48 capabilities, and stops at a next pointer of 0.
//!   It takes a vendor capability (09h) only if it is long enough for its structure (16 bytes,
//!   20 for the notification one), fits in the 256 bytes, names BAR 0 to 5, and is one the
//!   driver can use, as `virtionet` judges that. Only the first of each type is taken. Every
//!   offset the walk reads is dword-aligned and below 100h.
//! - **V3:** a structure's address lies wholly inside the memory BAR it names, with no overflow,
//!   and is at least the length asked for. A notification register lies inside its structure.
//!   The negotiated features are what both sides offer, and include `VERSION_1`.
//! - **V4:** the net configuration takes a field only when its feature is accepted and its
//!   bytes are there (§5.1.4). A packet header decodes exactly its 12 bytes, re-encodes to them,
//!   and is refused below 12 (§5.1.6).

use crate::devices::{Cursor, le};
use framekernel::pci::{Bar, BarKind};
use framekernel::virtio::{self, Caps, CfgLocation, NET_HDR_LEN, NetConfig, NetHeader, feature};
use std::cell::RefCell;

/// The capability types (virtio 1.1 §4.1.4): common, notification, ISR and device configuration.
const COMMON: u8 = 1;
const NOTIFY: u8 = 2;
const ISR: u8 = 3;
const DEVICE: u8 = 4;

/// The function's first 256 bytes of configuration space, and every offset read from them.
struct Space {
    bytes: [u8; 256],
    reads: RefCell<Vec<u16>>,
}

/// The most reads the walk may make: the status dword, the pointer, and at most 48 capabilities
/// of at most 5 reads each.
const READ_BOUND: usize = 2 + 48 * 5;

impl Space {
    fn read(&self, at: u16) -> u32 {
        let mut reads = self.reads.borrow_mut();
        reads.push(at);
        assert!(
            reads.len() <= READ_BOUND,
            "V2: the walk read past {READ_BOUND} times"
        );
        le(&self.bytes, usize::from(at), 4) as u32
    }
}

/// The BAR `virtionet` would have at `index`: absent when the input's kind byte says so.
fn bars(c: &mut Cursor) -> [Option<Bar>; 6] {
    core::array::from_fn(|i| {
        let kind = c.u8();
        let address = c.u64();
        let size = 1u64 << (c.u8() % 41);
        let kind = match kind % 4 {
            0 => return None,
            1 => BarKind::Memory32,
            2 => BarKind::Memory64,
            _ => BarKind::Io,
        };
        Some(Bar {
            index: i as u8,
            kind,
            prefetchable: false,
            address,
            size,
        })
    })
}

/// Whether `loc` is a structure `virtionet` can use: in a BAR the function has, and inside it.
fn usable(bars: &[Option<Bar>; 6], loc: &CfgLocation) -> bool {
    bars.get(usize::from(loc.bar))
        .copied()
        .flatten()
        .is_some_and(|bar| loc.address_in(&bar, 1).is_some())
}

/// virtio 1.1 §4.1.4's walk, written again here.
fn walk(space: &[u8; 256], bars: &[Option<Bar>; 6]) -> Caps {
    let byte = |at: u16| space.get(usize::from(at)).copied().unwrap_or(0);
    let dword = |at: u16| le(space, usize::from(at), 4) as u32;
    let mut caps = Caps::default();
    // The status register (06h) bit 4 says there is a list.
    if byte(0x06) & (1 << 4) == 0 {
        return caps;
    }
    let mut at = u16::from(byte(0x34)) & 0xFC;
    for _ in 0..48 {
        if at < 0x40 {
            break;
        }
        let (vendor, next, len, kind) = (byte(at), byte(at + 1), byte(at + 2), byte(at + 3));
        let needed: u16 = if kind == NOTIFY { 20 } else { 16 };
        if vendor == 0x09 && u16::from(len) >= needed && at + needed <= 0x100 {
            let loc = CfgLocation {
                bar: byte(at + 4),
                offset: dword(at + 8),
                length: dword(at + 12),
            };
            if loc.bar <= 5 && usable(bars, &loc) {
                let slot = match kind {
                    COMMON => Some(&mut caps.common),
                    NOTIFY => Some(&mut caps.notify),
                    ISR => Some(&mut caps.isr),
                    DEVICE => Some(&mut caps.device),
                    _ => None,
                };
                if let Some(slot) = slot
                    && slot.is_none()
                {
                    *slot = Some(loc);
                    if kind == NOTIFY {
                        caps.notify_off_multiplier = dword(at + 16);
                    }
                }
            }
        }
        let next = u16::from(next) & 0xFC;
        if next == 0 {
            break;
        }
        at = next;
    }
    caps
}

pub fn check_caps(space: &[u8; 256], bars: &[Option<Bar>; 6], got: &Caps, reads: &[u16]) {
    assert_eq!(*got, walk(space, bars), "V2: the capability walk");
    assert!(
        reads.iter().all(|&at| at < 0x100 && at.is_multiple_of(4)),
        "V2: the walk read configuration space at {reads:x?}"
    );
    assert!(
        reads.len() <= READ_BOUND,
        "V2: the walk read {} times",
        reads.len()
    );
}

pub fn check_address(loc: &CfgLocation, bar: &Bar, min: u32, got: Option<u64>) {
    let end = u128::from(loc.offset) + u128::from(loc.length);
    let fits = bar.index == loc.bar
        && bar.kind != BarKind::Io
        && loc.length >= min
        && end <= u128::from(bar.size)
        && u128::from(bar.address) + end <= u128::from(u64::MAX);
    let expected = fits.then(|| bar.address + u64::from(loc.offset));
    assert_eq!(
        got, expected,
        "V3: {loc:?} in {bar:?}, at least {min} bytes"
    );
}

pub fn check_notify(loc: &CfgLocation, off: u16, multiplier: u32, got: Option<u64>) {
    let at = u64::from(off) * u64::from(multiplier);
    let expected = (at + 2 <= u64::from(loc.length)).then_some(at);
    assert_eq!(
        got, expected,
        "V3: queue notification {off} times {multiplier} in {loc:?}"
    );
}

pub fn check_config(config: &[u8], features: u64, got: &NetConfig) {
    let has = |f: u64, end: usize| features & f != 0 && config.len() >= end;
    let expected = NetConfig {
        mac: has(feature::NET_MAC, 6).then(|| core::array::from_fn(|i| config[i])),
        status: has(feature::NET_STATUS, 8).then(|| le(config, 6, 2) as u16),
        max_queue_pairs: has(feature::NET_MQ, 10).then(|| le(config, 8, 2) as u16),
        mtu: has(feature::NET_MTU, 12).then(|| le(config, 10, 2) as u16),
    };
    assert_eq!(
        *got, expected,
        "V4: the net configuration under features {features:#x}"
    );
}

pub fn check_header(bytes: &[u8], got: Option<NetHeader>) {
    if bytes.len() < NET_HDR_LEN {
        assert!(got.is_none(), "V4: a header from {} bytes", bytes.len());
        return;
    }
    let h = got.expect("V4: a whole header refused");
    let expected = (
        bytes[0],
        bytes[1],
        le(bytes, 2, 2) as u16,
        le(bytes, 4, 2) as u16,
        le(bytes, 6, 2) as u16,
        le(bytes, 8, 2) as u16,
        le(bytes, 10, 2) as u16,
    );
    let fields = (
        h.flags,
        h.gso_type,
        h.hdr_len,
        h.gso_size,
        h.csum_start,
        h.csum_offset,
        h.num_buffers,
    );
    assert_eq!(fields, expected, "V4: the packet header's fields");
    assert_eq!(
        &h.encode()[..],
        &bytes[..NET_HDR_LEN],
        "V4: the header re-encodes to its bytes"
    );
}

/// One input.
pub fn exercise(data: &[u8]) {
    let mut c = Cursor::new(data);
    let space = Space {
        bytes: c.bytes(),
        reads: RefCell::new(Vec::new()),
    };
    let bars = bars(&mut c);
    let offered = c.u64();
    let wanted = c.u64();
    let notify_off = c.u16();
    let split = usize::from(c.u8() % 32);
    let rest = c.rest();
    let (config, packet) = rest.split_at(split.min(rest.len()));

    let caps = virtio::find_caps(|at| space.read(at), |loc| usable(&bars, loc));
    check_caps(&space.bytes, &bars, &caps, &space.reads.borrow());
    assert_eq!(
        caps.is_modern(),
        caps.common.is_some() && caps.notify.is_some() && caps.device.is_some(),
        "V2: a modern device has the common, notification and device structures"
    );
    for loc in [caps.common, caps.notify, caps.isr, caps.device]
        .into_iter()
        .flatten()
    {
        for bar in bars.iter().flatten() {
            for min in [1, loc.length, loc.length.saturating_add(1)] {
                check_address(&loc, bar, min, loc.address_in(bar, min));
            }
        }
    }
    if let Some(notify) = caps.notify {
        let mul = caps.notify_off_multiplier;
        check_notify(
            &notify,
            notify_off,
            mul,
            notify.notify_offset(notify_off, mul),
        );
    }

    let negotiated = virtio::negotiate(offered, wanted);
    let both = offered & wanted;
    assert_eq!(
        negotiated,
        (both & feature::VERSION_1 != 0).then_some(both),
        "V3: negotiating {offered:#x} against {wanted:#x}"
    );
    let features = negotiated.unwrap_or(both);
    let config_read = virtio::parse_net_config(config, features);
    check_config(config, features, &config_read);
    assert_eq!(
        virtio::link_up(&config_read),
        config_read.status.is_some_and(|s| s & 1 != 0),
        "V4: the link is up when the status says so"
    );
    check_header(packet, NetHeader::decode(packet));
    assert_eq!(
        NetHeader::decode(&NetHeader::plain().encode()),
        Some(NetHeader::plain()),
        "V4: the plain header round-trips"
    );
}

// --- Seeds ---

/// A capability at `at` of `kind`, naming `bar` at `offset` for `length` bytes, linked to
/// `next`: virtio 1.1 §4.1.4's `virtio_pci_cap`, and the notification multiplier after it.
fn capability(
    space: &mut [u8; 256],
    at: usize,
    next: u8,
    kind: u8,
    bar: u8,
    offset: u32,
    length: u32,
) {
    let len = if kind == NOTIFY { 20 } else { 16 };
    space[at..at + 4].copy_from_slice(&[0x09, next, len, kind]);
    space[at + 4] = bar;
    space[at + 8..at + 12].copy_from_slice(&offset.to_le_bytes());
    space[at + 12..at + 16].copy_from_slice(&length.to_le_bytes());
    if kind == NOTIFY {
        space[at + 16..at + 20].copy_from_slice(&4u32.to_le_bytes());
    }
}

/// A virtio-net function as QEMU presents it: MSI-X first, then the common, ISR, device and
/// notification structures in BAR 4, 16 KiB, and the PCI-configuration access capability.
fn function(order: [u8; 4], status: bool) -> [u8; 256] {
    let mut space = [0u8; 256];
    space[0..4].copy_from_slice(&0x1041_1AF4u32.to_le_bytes());
    if status {
        space[6] = 1 << 4;
    }
    space[0x34] = 0x40;
    // An MSI-X capability the walk passes over.
    space[0x40..0x42].copy_from_slice(&[0x11, 0x50]);
    // 24 bytes apart, so a 20-byte notification capability overlaps no other.
    let places = [0x50, 0x68, 0x80, 0x98];
    for (n, kind) in order.into_iter().enumerate() {
        let next = places.get(n + 1).copied().unwrap_or(0) as u8;
        let offset = u32::from(kind - 1) * 0x1000;
        capability(&mut space, places[n], next, kind, 4, offset, 0x1000);
    }
    space
}

fn seed(
    space: &[u8; 256],
    bar_size_shift: u8,
    offered: u64,
    config: &[u8],
    packet: &[u8],
) -> Vec<u8> {
    let mut s = space.to_vec();
    for i in 0..6 {
        if i == 4 {
            s.push(2);
            s.extend(0xFE00_0000u64.to_le_bytes());
            s.push(bar_size_shift);
        } else {
            s.push(0);
            s.extend(0u64.to_le_bytes());
            s.push(0);
        }
    }
    s.extend(offered.to_le_bytes());
    s.extend(
        (feature::VERSION_1 | feature::NET_MAC | feature::NET_STATUS | feature::NET_MTU)
            .to_le_bytes(),
    );
    s.extend(3u16.to_le_bytes());
    s.push(config.len() as u8);
    s.extend(config);
    s.extend(packet);
    s
}

/// The committed seeds: functions with their capabilities in two orders, one without the
/// status bit, one whose BAR is too small; and net configurations and headers of each length.
pub fn seeds() -> Vec<Vec<u8>> {
    let config = [0x52, 0x54, 0x00, 0x12, 0x34, 0x56, 1, 0, 1, 0, 0xDC, 0x05];
    let header = NetHeader::plain().encode();
    let offered = feature::VERSION_1 | feature::NET_MAC | feature::NET_STATUS | feature::NET_MQ;
    vec![
        seed(&function([1, 3, 4, 2], true), 14, offered, &config, &header),
        seed(
            &function([2, 4, 1, 3], true),
            14,
            offered,
            &config[..8],
            &header[..11],
        ),
        seed(&function([1, 3, 4, 2], false), 14, offered, &config, &[]),
        seed(&function([1, 3, 4, 2], true), 12, 0, &config[..5], &header),
        seed(&reserved_bits(), 14, offered, &config, &header),
    ]
}

/// A function whose capabilities pointer and first next pointer have their reserved low bits
/// set, which a walk masks off (PCI Local Bus 3.0 §6.7).
fn reserved_bits() -> [u8; 256] {
    let mut space = function([1, 3, 4, 2], true);
    space[0x34] |= 0b01;
    space[0x41] |= 0b10;
    space
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_seeds_are_current() {
        crate::devices::check_seeds("virtio", &seeds());
    }

    #[test]
    fn every_seed_runs_clean_and_reaches_its_path() {
        let s = seeds();
        for seed in &s {
            exercise(seed);
        }
        let bars_of = |seed: &[u8]| bars(&mut Cursor::new(&seed[256..]));
        let space: [u8; 256] = s[0][..256].try_into().unwrap();
        assert!(walk(&space, &bars_of(&s[0])).is_modern());
        let space: [u8; 256] = s[2][..256].try_into().unwrap();
        assert_eq!(walk(&space, &bars_of(&s[2])), Caps::default());
        // BAR 4 of 4 KiB: only the common structure, at offset 0, fits.
        let space: [u8; 256] = s[3][..256].try_into().unwrap();
        let caps = walk(&space, &bars_of(&s[3]));
        assert!(caps.common.is_some() && caps.device.is_none());
        let space: [u8; 256] = s[4][..256].try_into().unwrap();
        assert!(walk(&space, &bars_of(&s[4])).is_modern());
    }

    #[test]
    fn short_and_empty_inputs_are_whole_ones() {
        exercise(&[]);
        exercise(&[0xFF; 300]);
    }

    #[test]
    #[should_panic(expected = "V2")]
    fn a_second_common_structure_taken_fails_v2() {
        let space = function([1, 3, 4, 2], true);
        let bars = bars(&mut Cursor::new(&seeds()[0][256..]));
        let mut caps = walk(&space, &bars);
        caps.common = Some(CfgLocation {
            bar: 4,
            offset: 0x3000,
            length: 0x1000,
        });
        check_caps(&space, &bars, &caps, &[]);
    }

    #[test]
    #[should_panic(expected = "V2")]
    fn a_read_past_the_capabilities_fails_v2() {
        let space = [0u8; 256];
        let bars = [None; 6];
        check_caps(&space, &bars, &Caps::default(), &[0x100]);
    }

    #[test]
    #[should_panic(expected = "V3")]
    fn a_structure_past_its_bar_fails_v3() {
        let bar = Bar {
            index: 4,
            kind: BarKind::Memory64,
            prefetchable: false,
            address: 0x1000_0000,
            size: 0x1000,
        };
        let loc = CfgLocation {
            bar: 4,
            offset: 0x800,
            length: 0x801,
        };
        check_address(&loc, &bar, 1, Some(0x1000_0800));
    }

    #[test]
    #[should_panic(expected = "V3")]
    fn a_register_past_its_structure_fails_v3() {
        let loc = CfgLocation {
            bar: 4,
            offset: 0,
            length: 7,
        };
        // The register is 2 bytes at 6: it needs 8.
        check_notify(&loc, 3, 2, Some(6));
    }

    #[test]
    #[should_panic(expected = "V4")]
    fn a_field_without_its_feature_fails_v4() {
        let config = [0u8; 12];
        let got = NetConfig {
            mtu: Some(0),
            ..NetConfig::default()
        };
        check_config(&config, 0, &got);
    }

    #[test]
    #[should_panic(expected = "V4")]
    fn a_header_from_eleven_bytes_fails_v4() {
        check_header(&[0; 11], Some(NetHeader::default()));
    }
}
