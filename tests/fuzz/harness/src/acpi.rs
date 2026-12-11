//! ACPI 6.6 §5.2's system description tables (`intuence-acpi-tables`; ADR-0019 A6, area A, and
//! T3), fed to the parsers directly (TASKS item 153), not only through AML's `Load` and
//! `LoadTable` as the `aml` targets reach them.
//!
//! [`exercise`] runs every reader the crate offers a table's bytes, and judges each run:
//!
//! - **T1:** no reader panics. libFuzzer's time limit catches one that does not return.
//! - **T2:** every structure or run of bytes the census hands on lies inside the table, at the
//!   offset it gives, and there are no more of them than the table has bytes. The same holds for
//!   the structures the modules' readers hand back with their bytes: the MADT's and the SRAT's
//!   walks, a definition block's AML, the ECDT's path, the PMTT's devices, and every reserved or
//!   unknown structure handed back whole, a performance table's included. Every offset a reader
//!   hands back without bytes lies inside the table: those of the MSCT's ranges, the MPST's
//!   nodes, and the NFIT's, PPTT's, VIOT's and FPDT's structures. The PPTT's index also finds,
//!   at each offset its walk gives, the structure the walk gave. A refusal, the census's or a
//!   module's, names a place in the table, or, for a field the table ends before, a place before
//!   where that field would end. Runs handed back without an offset (an NHLT's configurations,
//!   say) are not judged.
//! - **T3:** the census gives the same result twice for the same bytes.
//! - **T4:** where the census parses a signature whole, it and the module's own `parse` agree on
//!   whether to accept. The MADT and the SRAT are the two the census's dispatch makes
//!   exceptions: their census walks each structure, which their `parse` leaves to the readers,
//!   so the census may refuse one of them that `parse` accepts, never the other way round.
//!
//! T2 is the crate's rule for hostile tables (its `hostile.rs`), written again here and not
//! imported, so that the two are checked against each other.
//!
//! [`table`] writes a table from the fuzzer's choices: a signature the crate parses, its fixed
//! fields, and structures of the types it defines (and some it reserves), with lengths drawn
//! towards their boundaries. The framing of each table's structures (where the type and the
//! length are, how wide they are, and where the structures start) and each type's usual
//! length come from ACPI 6.6 §5.2 as the crate's module documentation and its decoders' minimum
//! lengths give them. The writer is not the crate's test generator: `testing.rs` and
//! `hostile.rs` are test-only and private, and were not copied.

use arbitrary::{Result, Unstructured};
use intuence_acpi_tables::census::{self, Census, Class, Seen};
use intuence_acpi_tables::{
    Error, ErrorKind, Raw, boot, definition, facs, fadt, hmat, madt, memory, nfit, nhlt, platform,
    pptt, ras, records, root, sdev, srat, viot,
};
use std::hint::black_box;

/// A system description table header's length (ACPI 6.6 §5.2.6).
pub const HEADER: usize = 36;

/// Sets `t`'s length field to its bytes and its checksum byte so that the table sums to zero
/// (§5.2.6), so that a fuzzed table gets past the header's checks. A parser's caller never does
/// this; the fuzzer does, to reach what lies behind them.
pub fn seal(t: &mut [u8]) {
    if t.len() < HEADER {
        return;
    }
    let length = u32::try_from(t.len()).unwrap_or(u32::MAX);
    t[4..8].copy_from_slice(&length.to_le_bytes());
    t[9] = 0;
    let sum = t.iter().fold(0u8, |s, &b| s.wrapping_add(b));
    t[9] = sum.wrapping_neg();
}

/// T2 for one run of bytes: `bytes`, said to be at `at`, must be `table`'s own bytes there.
pub fn inside(table: &[u8], at: usize, bytes: &[u8], what: &str) {
    assert!(
        at <= table.len(),
        "T2: {what} is said to be at {at}, past the table's {} bytes",
        table.len()
    );
    if bytes.is_empty() {
        return;
    }
    let base = table.as_ptr() as usize;
    let start = bytes.as_ptr() as usize;
    let end = at.checked_add(bytes.len());
    assert!(
        start.checked_sub(base) == Some(at) && end.is_some_and(|e| e <= table.len()),
        "T2: {what}: {} bytes said to be at {at} are not the table's bytes there (the table has \
         {})",
        bytes.len(),
        table.len()
    );
}

/// T2 for a structure a reader hands back whole.
fn whole(table: &[u8], raw: &Raw<'_>, what: &str) {
    inside(table, raw.at, raw.bytes, what);
}

/// T2 for an offset a reader hands back without the structure's bytes: it lies inside the table.
fn offset(table: &[u8], at: usize, what: &str) {
    assert!(
        at < table.len(),
        "T2: {what} is said to be at {at}, past the table's {} bytes",
        table.len()
    );
}

/// T2's bound: the census handed on `count` structures from a table of `len` bytes.
fn bounded(count: usize, len: usize) {
    assert!(
        count <= len,
        "T2: the census handed on {count} structures from a table of {len} bytes"
    );
}

/// T2 for a refusal: `e` names a place in `table`, or, for a field the table ends before, a place
/// before where that field would end.
fn placed(table: &[u8], e: &Error, what: &str) {
    let fine = match e.kind {
        ErrorKind::Truncated { need } => e.at < need.max(1),
        _ => e.at <= table.len(),
    };
    assert!(
        fine,
        "T2: {what} names {:#x}, outside the table's {} bytes: {e:?}",
        e.at,
        table.len()
    );
}

/// T3: the census's two results for the same bytes.
fn same_twice(
    first: &std::result::Result<Census, Error>,
    second: &std::result::Result<Census, Error>,
) {
    assert_eq!(
        first, second,
        "T3: the census gave two results for the same bytes"
    );
}

/// Runs every reader of `table` and judges the run (T1 to T4). `subspace` is the PCC subspace the
/// channel decoders are asked to find.
pub fn exercise(table: &[u8], subspace: u8) {
    let mut handed_on = 0usize;
    let first = census::check_with(table, &mut |s: Seen<'_>| {
        inside(table, s.at, s.bytes, "a structure the census handed on");
        handed_on = handed_on.saturating_add(1);
    });
    bounded(handed_on, table.len());
    if let Err(e) = &first {
        placed(table, e, "the census's refusal");
    }
    same_twice(&first, &census::check(table));
    let signature = table.get(..4).and_then(|s| <[u8; 4]>::try_from(s).ok());
    match signature.and_then(|s| direct(table, &s).map(|d| (s, d))) {
        Some((s, d)) => {
            if let Err(e) = &d {
                placed(table, e, "the module's refusal");
            }
            agree(table, &s, &first, d);
        }
        None => {
            if let Ok(c) = &first {
                assert!(
                    !matches!(c.class, Class::Checked(_)),
                    "T4: the census parsed a table of a signature no module parses"
                );
            }
        }
    }
    headerless(table, subspace);
}

/// The signatures whose census walks what their module's `parse` leaves to its readers: the
/// MADT's and the SRAT's structures (`census.rs`'s dispatch). For every other signature the
/// census parses, its census is `parse` and then a walk of what `parse` checked, so T4 asks that
/// the two accept the same tables.
const CENSUS_WALKS_MORE: [&[u8; 4]; 2] = [b"APIC", b"SRAT"];

/// T4: the census's result `census` and the module's own result `direct` for `table`.
fn agree(
    table: &[u8],
    signature: &[u8; 4],
    census: &std::result::Result<Census, Error>,
    direct: std::result::Result<(), Error>,
) {
    // §5.2.22.12: the census names a PMTT below revision 2 unsupported before any parse.
    let old_pmtt = signature == b"PMTT" && table.get(8).is_some_and(|&r| r < 2);
    match (census, direct) {
        (Ok(c), _) if old_pmtt => assert!(
            matches!(c.class, Class::Unsupported(_)),
            "T4: the census read a PMTT below revision 2: {:?}",
            c.class
        ),
        (Ok(c), Ok(())) => assert!(
            matches!(c.class, Class::Checked(_)),
            "T4: the census accepted a table its module parses without parsing it: {:?}",
            c.class
        ),
        (Ok(_), Err(e)) => panic!(
            "T4: the census accepted a {} table that its module's parse refuses: {e:?}",
            String::from_utf8_lossy(signature)
        ),
        (Err(_), Err(_)) => {}
        (Err(e), Ok(())) => assert!(
            CENSUS_WALKS_MORE.contains(&signature),
            "T4: the census refused a {} table that its module's parse accepts: {e:?}",
            String::from_utf8_lossy(signature)
        ),
    }
}

/// Every item of `it`, read.
fn drain<I: Iterator>(it: I) {
    for item in it {
        black_box(item);
    }
}

/// The module's own parse for `signature`, and every reader of what it accepts; `None` for a
/// signature no module parses.
fn direct(t: &[u8], signature: &[u8; 4]) -> Option<std::result::Result<(), Error>> {
    Some(match signature {
        b"APIC" => madt::Madt::parse(t).map(|m| {
            for (walk, what) in [
                (m.verdicts().collect::<Vec<_>>(), "a MADT structure"),
                (m.alone().collect::<Vec<_>>(), "a MADT structure, alone"),
            ] {
                for (raw, verdict) in walk.into_iter().flatten() {
                    inside(t, raw.at, raw.bytes, what);
                    if let Err(fault) = verdict {
                        black_box(madt::override_redirect(&raw, &fault));
                    }
                }
            }
            drain(m.entries());
            let _ = black_box(m.local_apic_base());
        }),
        b"FACP" => fadt::Fadt::parse(t).map(|f| {
            black_box((f.facs_address(), f.dsdt_address(), f.reset()));
            black_box((f.sleep_control(), f.sleep_status(), f.month_alarm()));
            for b in fadt::Block::ALL {
                black_box((f.x_block(b), f.block(b), f.port_block(b)));
            }
            for field in fadt::Field::ALL {
                black_box(f.usable(field));
            }
            drain(f.faults());
        }),
        b"DSDT" | b"SSDT" | b"PSDT" => definition::DefinitionBlock::parse(t).map(|d| {
            inside(t, HEADER, d.aml(), "a definition block's AML");
            black_box(d.integer_width());
        }),
        b"SRAT" => srat::Srat::parse(t).map(|s| {
            for (raw, _) in s.verdicts().flatten() {
                inside(t, raw.at, raw.bytes, "an SRAT structure");
            }
            drain(s.entries());
        }),
        b"SLIT" => platform::Slit::parse(t).map(|s| {
            let n = s.localities();
            for i in 0..=n.min(8) {
                for j in 0..=n.min(8) {
                    black_box(s.distance(i, j));
                }
            }
            black_box(s.distance(usize::MAX, 0));
        }),
        b"SBST" => platform::Sbst::parse(t).map(|s| {
            black_box(s);
        }),
        b"ECDT" => {
            platform::Ecdt::parse(t).map(|e| inside(t, 65, e.id, "the ECDT's namespace path"))
        }
        b"CPEP" => platform::Cpep::parse(t).map(|c| {
            for entry in c.entries().flatten() {
                if let platform::CpepEntry::Reserved(raw) = entry {
                    whole(t, &raw, "a reserved CPEP structure");
                }
            }
        }),
        b"MSCT" => platform::Msct::parse(t).map(|m| {
            for (at, range) in m.ranges().flatten() {
                offset(t, at, "an MSCT proximity domain range");
                black_box(range);
            }
        }),
        b"RASF" => ras::Rasf::parse(t).map(|r| {
            black_box(r);
        }),
        b"RAS2" => ras::Ras2::parse(t).map(|r| drain(r.descriptors())),
        b"MPST" => memory::Mpst::parse(t).map(|m| {
            for node in m.nodes().flatten() {
                offset(t, node.at, "an MPST power node");
                drain(node.power_states());
            }
            for i in 0..4 {
                let _ = black_box(m.characteristics(i));
            }
            let _ = black_box(m.characteristics(u16::MAX));
        }),
        b"PMTT" => memory::Pmtt::parse(t).map(|p| {
            let _ = black_box(p.walk(&mut |d| {
                inside(t, d.at, d.bytes, "a PMTT memory device");
                black_box(d);
            }));
        }),
        b"BGRT" => boot::Bgrt::parse(t).map(|b| {
            black_box(b);
        }),
        b"FPDT" => boot::Fpdt::parse(t).map(|f| {
            for (at, record) in f.walk().flatten() {
                offset(t, at, "an FPDT record");
                if let boot::FpdtRecord::Other(raw) = record {
                    whole(t, &raw, "an FPDT record of another type");
                    assert_eq!(raw.at, at, "T2: an FPDT record said to be at two offsets");
                }
            }
        }),
        b"NFIT" => nfit::Nfit::parse(t).map(|n| {
            for (at, entry) in n.entries().flatten() {
                offset(t, at, "an NFIT structure");
                if let nfit::NfitEntry::Reserved(raw) = entry {
                    whole(t, &raw, "a reserved NFIT structure");
                    assert_eq!(
                        raw.at, at,
                        "T2: an NFIT structure said to be at two offsets"
                    );
                }
            }
        }),
        b"NHLT" => nhlt::Nhlt::parse(t).map(|n| {
            for endpoint in n.endpoints().flatten() {
                drain(endpoint.formats());
            }
        }),
        b"SDEV" => sdev::Sdev::parse(t).map(|s| {
            for device in s.devices().flatten() {
                if let sdev::SecureDevice::Reserved(raw) = device {
                    whole(t, &raw, "a reserved SDEV structure");
                }
            }
        }),
        b"HMAT" => hmat::Hmat::parse(t).map(|h| {
            for entry in h.entries().flatten() {
                if let hmat::HmatEntry::Reserved(raw) = entry {
                    whole(t, &raw, "a reserved HMAT structure");
                }
                if let hmat::HmatEntry::Locality(l) = entry {
                    let (rows, columns) = l.dimensions();
                    for i in 0..=rows.min(8) {
                        black_box(l.initiator(i));
                        for j in 0..=columns.min(8) {
                            black_box((l.target(j), l.entry(i, j)));
                        }
                    }
                }
            }
        }),
        b"PPTT" => pptt::Pptt::parse(t).map(|p| {
            for (at, entry) in p.entries().flatten() {
                offset(t, at, "a PPTT structure");
                if let pptt::PpttEntry::Reserved(raw) = entry {
                    whole(t, &raw, "a reserved PPTT structure");
                }
                assert_eq!(
                    p.at(u32::try_from(at).unwrap_or(u32::MAX)),
                    Some(entry),
                    "T2: the PPTT's index finds another structure at {at} than its walk gave"
                );
            }
            black_box((p.len(), p.is_empty(), p.at(u32::MAX)));
        }),
        b"VIOT" => viot::Viot::parse(t).map(|v| {
            for (at, node) in v.nodes().flatten() {
                offset(t, at, "a VIOT node");
                if let viot::ViotNode::Reserved(raw) = node {
                    whole(t, &raw, "a reserved VIOT node");
                }
            }
        }),
        b"PHAT" => records::Phat::parse(t).map(|p| {
            for record in p.records().flatten() {
                if let records::PhatRecord::Other(raw) = record {
                    whole(t, &raw, "a PHAT record of another type");
                }
            }
        }),
        b"MISC" => records::Misc::parse(t).map(|m| drain(m.entries())),
        b"PDTT" => records::Pdtt::parse(t).map(|p| drain(p.triggers())),
        b"CCEL" => records::Ccel::parse(t).map(|c| {
            black_box(c);
        }),
        b"SVKL" => records::Svkl::parse(t).map(|s| drain(s.keys())),
        b"RSDT" | b"XSDT" => root::Root::parse(t).map(|r| {
            drain(r.entries());
            black_box((r.len(), r.is_empty()));
        }),
        _ => return None,
    })
}

/// The readers of bytes that have no system description table header: the FACS (§5.2.10), the
/// FADT's pointer pairs, the shared memory of the RASF's, RAS2's and MPST's channels (the last two
/// asked for `subspace`), and the FPDT's performance tables (§5.2.24.8 to §5.2.24.11).
fn headerless(t: &[u8], subspace: u8) {
    let _ = black_box(facs::Facs::parse(t));
    black_box((fadt::facs_pointers(t), fadt::dsdt_pointers(t)));
    if let Ok(c) = ras::RasfChannel::parse(t) {
        drain(c.blocks());
    }
    if let Ok(c) = ras::Ras2Channel::parse(t, subspace) {
        drain(c.blocks());
    }
    let _ = black_box(memory::MpstChannel::parse(t, subspace));
    for kind in [
        boot::PerformanceKind::Fbpt,
        boot::PerformanceKind::S3pt,
        boot::PerformanceKind::Mbpt,
    ] {
        if let Ok(p) = boot::PerformanceTable::parse(t, kind) {
            for record in p.records().flatten() {
                if let boot::EventRecord::Other(raw) = record {
                    whole(t, &raw, "a performance record of another type");
                }
            }
        }
    }
}

/// How one table's structures are framed: where the type and length fields are in a structure,
/// how wide each is (1, 2 or 4 bytes), and the types the table defines with their usual lengths.
#[derive(Clone, Copy, Debug)]
struct Frame {
    kind_at: usize,
    kind_width: usize,
    len_at: usize,
    len_width: usize,
    kinds: &'static [(u16, usize)],
}

const fn frame(
    kind_at: usize,
    kind_width: usize,
    len_at: usize,
    len_width: usize,
    kinds: &'static [(u16, usize)],
) -> Frame {
    Frame {
        kind_at,
        kind_width,
        len_at,
        len_width,
        kinds,
    }
}

/// What the writer knows of a table: its signature, the revision it usually has, the bytes
/// before its structures (the header's 36 included), and how its structures are framed.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub signature: &'static [u8; 4],
    revision: u8,
    fixed: usize,
    frame: Option<Frame>,
}

const fn fixed(signature: &'static [u8; 4], revision: u8, fixed: usize) -> Layout {
    Layout {
        signature,
        revision,
        fixed,
        frame: None,
    }
}

const fn listed(signature: &'static [u8; 4], revision: u8, fixed: usize, frame: Frame) -> Layout {
    Layout {
        signature,
        revision,
        fixed,
        frame: Some(frame),
    }
}

/// The tables the crate parses, and a FACS (§5.2.10), which has no header and no checksum.
pub const LAYOUTS: [Layout; 31] = [
    // §5.2.12: local APIC, I/O APIC, interrupt override, NMI source, local APIC NMI, address
    // override, x2APIC, x2APIC NMI and the wakeup mailbox; types 6 to 8 are Itanium's, 11 and
    // later other processors' or reserved.
    listed(
        b"APIC",
        5,
        44,
        frame(
            0,
            1,
            1,
            1,
            &[
                (0, 8),
                (1, 12),
                (2, 10),
                (3, 8),
                (4, 6),
                (5, 12),
                (9, 16),
                (10, 12),
                (16, 16),
                (6, 16),
                (11, 80),
                (0x7F, 4),
            ],
        ),
    ),
    fixed(b"FACP", 6, 276),
    fixed(b"DSDT", 2, 36),
    fixed(b"SSDT", 2, 36),
    fixed(b"PSDT", 1, 36),
    // §5.2.16: processor, memory, x2APIC, generic initiator and generic port affinities; 3, 4
    // and 7 are other processors'.
    listed(
        b"SRAT",
        3,
        48,
        frame(
            0,
            1,
            1,
            1,
            &[(0, 16), (1, 40), (2, 24), (5, 32), (6, 32), (3, 24), (4, 8)],
        ),
    ),
    fixed(b"SLIT", 1, 44),
    fixed(b"SBST", 1, 48),
    fixed(b"ECDT", 1, 66),
    listed(b"CPEP", 1, 44, frame(0, 1, 1, 1, &[(0, 8)])),
    // §5.2.19: the proximity domain structures follow the fixed fields at the offset 36 names;
    // their "type" is their revision, 1.
    listed(b"MSCT", 1, 56, frame(0, 1, 1, 1, &[(1, 22)])),
    fixed(b"RASF", 1, 48),
    fixed(b"RAS2", 1, 40),
    fixed(b"MPST", 1, 44),
    fixed(b"PMTT", 2, 40),
    fixed(b"BGRT", 1, 56),
    // §5.2.24: the FBPT, S3PT and MBPT pointer records, and the timestamp delta record.
    listed(
        b"FPDT",
        1,
        36,
        frame(0, 2, 2, 1, &[(0, 16), (1, 16), (2, 16), (3, 24)]),
    ),
    // §5.2.26: SPA ranges, region mappings, interleave, SMBIOS, control regions, block data
    // windows, flush hints and platform capabilities.
    listed(
        b"NFIT",
        1,
        40,
        frame(
            0,
            2,
            2,
            2,
            &[
                (0, 56),
                (1, 48),
                (2, 16),
                (3, 8),
                (4, 32),
                (4, 80),
                (5, 40),
                (6, 16),
                (7, 16),
            ],
        ),
    ),
    fixed(b"NHLT", 1, 37),
    // §5.2.28: ACPI-namespace devices and PCIe endpoints.
    listed(
        b"SDEV",
        1,
        36,
        frame(0, 1, 2, 2, &[(0, 12), (0, 16), (1, 16), (1, 24)]),
    ),
    // §5.2.29: memory proximity domains, latency and bandwidth, memory side caches.
    listed(
        b"HMAT",
        2,
        40,
        frame(0, 2, 4, 4, &[(0, 40), (1, 32), (1, 48), (2, 32)]),
    ),
    // §5.2.31: processors, caches and the ID structure.
    listed(
        b"PPTT",
        3,
        36,
        frame(0, 1, 1, 1, &[(0, 20), (0, 24), (1, 24), (1, 28), (2, 30)]),
    ),
    // §5.2.33: PCI ranges, MMIO endpoints, virtio-PCI and virtio-MMIO IOMMUs.
    listed(
        b"VIOT",
        0,
        48,
        frame(0, 1, 2, 2, &[(1, 24), (2, 24), (3, 16), (4, 16)]),
    ),
    // §5.2.32: version and health records.
    listed(
        b"PHAT",
        1,
        36,
        frame(0, 2, 2, 2, &[(0, 12), (1, 28), (1, 40)]),
    ),
    // §5.2.34: GUIDed entries, the length the 32-bit field after the GUID.
    listed(
        b"MISC",
        1,
        36,
        frame(0, 2, 16, 4, &[(0, 20), (0, 28), (0, 40)]),
    ),
    fixed(b"PDTT", 0, 44),
    fixed(b"CCEL", 1, 56),
    fixed(b"SVKL", 1, 40),
    fixed(b"RSDT", 1, 36),
    fixed(b"XSDT", 1, 36),
    fixed(b"FACS", 2, 64),
];

/// A run of `n` bytes from `u`: zeros, all ones or the fuzzer's own bytes, so that a writer's
/// structures are sometimes plain enough to be accepted.
fn fill(u: &mut Unstructured<'_>, n: usize) -> Result<Vec<u8>> {
    Ok(match u.int_in_range(0u8..=3)? {
        0 => vec![0; n],
        1 => vec![0xFF; n],
        _ => {
            let mut v = vec![0; n];
            u.fill_buffer(&mut v)?;
            v
        }
    })
}

/// Writes `value` `width` bytes wide, little-endian, at `at` in `out`, if it fits.
fn put(out: &mut [u8], at: usize, width: usize, value: u64) {
    let bytes = value.to_le_bytes();
    if let (Some(dst), Some(src)) = (
        out.get_mut(at..at.saturating_add(width)),
        bytes.get(..width),
    ) {
        dst.copy_from_slice(src);
    }
}

/// A length near `usual`: itself most often, else one of the boundaries a parser must refuse or
/// walk past.
fn length(u: &mut Unstructured<'_>, usual: usize) -> Result<usize> {
    Ok(match u.int_in_range(0u8..=15)? {
        0 => 0,
        1 => usual.saturating_sub(1),
        2 => usual + 1 + usize::from(u.int_in_range(0u8..=15)?),
        3 => usize::from(u.int_in_range(0u8..=u8::MAX)?),
        _ => usual,
    })
}

/// One structure the writer plans before it writes any: its type, its length, and the counts its
/// body is shaped by (an HMAT locality's initiators and targets, say), or `None` for a body left
/// as [`fill`] makes it.
#[derive(Clone, Copy, Debug)]
struct Planned {
    kind: u16,
    len: usize,
    counts: Option<[usize; 2]>,
}

/// Plans a structure of `kind` in a table of `signature`: shaped seven times in eight when the
/// writer knows the type's fields (ACPI 6.6 §5.2.24, §5.2.28, §5.2.29, §5.2.31 and §5.2.33, as
/// the crate's decoders read them), its length then the one its counts give; otherwise a length
/// near `usual`.
fn planned(
    u: &mut Unstructured<'_>,
    signature: &[u8; 4],
    f: &Frame,
    kind: u16,
    usual: usize,
) -> Result<Planned> {
    let mut small = || -> Result<usize> { Ok(usize::from(u.int_in_range(0u8..=3)?)) };
    let counts = match (signature, kind) {
        // An HMAT locality: its initiators and targets.
        (b"HMAT", 1) => Some([small()?, small()?]),
        // An HMAT cache's SMBIOS handles; a PPTT processor's private resources.
        (b"HMAT", 2) | (b"PPTT", 0) => Some([small()?, 0]),
        // An SDEV namespace device: its path's bytes with the NUL, and its vendor data's.
        (b"SDEV", 0) => Some([small()? * 3 + 2, small()?]),
        // An SDEV PCIe endpoint: its path's device-and-function pairs, and its vendor data's bytes.
        (b"SDEV", 1) => Some([small()? + 1, small()?]),
        // References, alignment, ranges and flags only: the usual length.
        (b"PPTT", 1) | (b"VIOT", _) | (b"FPDT", _) | (b"MSCT", 1) => Some([0, 0]),
        _ => None,
    };
    let counts = if u.ratio(7, 8)? { counts } else { None };
    let len = match (signature, kind, counts) {
        (b"HMAT", 1, Some([s, t])) => 32 + 4 * s + 4 * t + 2 * s * t,
        (b"HMAT", 2, Some([n, _])) => 32 + 2 * n,
        (b"PPTT", 0, Some([n, _])) => 20 + 4 * n,
        (b"SDEV", 0, Some([path, vendor])) => 12 + path + vendor,
        (b"SDEV", 1, Some([pairs, vendor])) => 16 + 2 * pairs + vendor,
        (_, _, Some(_)) => usual.max(f.len_at + f.len_width),
        _ => length(u, usual)?.max(f.len_at + f.len_width),
    };
    Ok(Planned { kind, len, counts })
}

/// §5.2.24: an FPDT holds one FBPT pointer record and no type of pointer record twice. Makes the
/// first record the FBPT's, and each repeated pointer record a timestamp delta record (type 3).
fn pointer_records_once(plan: &mut [Planned]) {
    let mut seen = [false; 3];
    for (n, p) in plan.iter_mut().enumerate() {
        if n == 0 {
            *p = Planned {
                kind: 0,
                len: 16,
                counts: Some([0, 0]),
            };
        }
        if let Some(s) = seen.get_mut(usize::from(p.kind)) {
            if *s {
                *p = Planned {
                    kind: 3,
                    len: 24,
                    counts: Some([0, 0]),
                };
            } else {
                *s = true;
            }
        }
    }
}

/// Sets the fields of planned structure `i`, whose bytes are `s`, that its counts and the other
/// structures decide: counts, references to other structures (by their offsets in `starts`),
/// spans inside the structure, and flags the crate checks. `flags` keeps each PPTT processor's
/// flags, so that a later one's parent is a node that is not a leaf.
fn shape(
    u: &mut Unstructured<'_>,
    signature: &[u8; 4],
    i: usize,
    plan: &[Planned],
    starts: &[usize],
    flags: &mut [u32],
    s: &mut [u8],
) -> Result<()> {
    let Some(counts) = plan[i].counts else {
        return Ok(());
    };
    // The offset of a structure `want` accepts, chosen by `u`, or 0 if there is none.
    let pick = |u: &mut Unstructured<'_>, want: &dyn Fn(usize) -> bool| -> Result<u64> {
        let fits: Vec<usize> = (0..plan.len()).filter(|&j| want(j)).collect();
        Ok(if fits.is_empty() {
            0
        } else {
            starts[*u.choose(&fits)?] as u64
        })
    };
    match (signature, plan[i].kind) {
        (b"HMAT", 1) => {
            put(s, 12, 4, counts[0] as u64);
            put(s, 16, 4, counts[1] as u64);
            // The entry base unit: zero is refused.
            put(s, 24, 8, u64::from(u.int_in_range(1u16..=1000)?));
        }
        (b"HMAT", 2) => {
            // Extended-linear addressing (mode 1) needs a direct-mapped cache: bits 8 to 11 of the
            // attributes at 24.
            let mode = u.int_in_range(0u8..=1)?;
            put(s, 28, 2, u64::from(mode));
            if mode == 1 {
                s[25] = (s[25] & 0xF0) | 1;
            }
            put(s, 30, 2, counts[0] as u64);
        }
        (b"PPTT", 0) => {
            // Bit 2 a thread, bit 3 a leaf: only a leaf can be a thread.
            let mut f = u32::from(u.int_in_range(0u8..=0x1F)?);
            if f & 4 != 0 {
                f |= 8;
            }
            flags[i] = f;
            put(s, 4, 4, u64::from(f));
            // The parent: an earlier processor that is not a leaf, so no chain can loop.
            let parent = pick(u, &|j| {
                j < i && plan[j].kind == 0 && plan[j].counts.is_some() && flags[j] & 8 == 0
            })?;
            put(s, 8, 4, parent);
            // The private resources: caches and ID structures, wherever they are.
            let resources: Vec<u64> = (0..counts[0])
                .map(|_| pick(u, &|j| matches!(plan[j].kind, 1 | 2)))
                .collect::<Result<_>>()?;
            let n = if resources.contains(&0) {
                0
            } else {
                resources.len()
            };
            put(s, 16, 4, n as u64);
            for (r, &at) in resources.iter().enumerate().take(n) {
                put(s, 20 + 4 * r, 4, at);
            }
        }
        (b"PPTT", 1) => {
            // The next level: a later cache, so no chain can loop; and a cache ID that is not 0.
            put(s, 8, 4, pick(u, &|j| j > i && plan[j].kind == 1)?);
            put(s, 24, 4, i as u64 + 1);
        }
        (b"VIOT", 1) => {
            // A PCI range: its segments and its BDFs in order, and its IOMMU.
            for at in [8, 12] {
                let start = u.int_in_range(0u16..=0x100)?;
                put(s, at, 2, u64::from(start));
                put(
                    s,
                    at + 2,
                    2,
                    u64::from(start) + u64::from(u.int_in_range(0u8..=8)?),
                );
            }
            put(s, 16, 2, pick(u, &|j| matches!(plan[j].kind, 3 | 4))?);
        }
        (b"VIOT", 2) => put(s, 16, 2, pick(u, &|j| matches!(plan[j].kind, 3 | 4))?),
        (b"MSCT", 1) => {
            // §5.2.19.1: the proximity domains it covers, from low at 2 to high at 6. One each, in
            // order from 0, so that the ranges cover every domain up to the maximum `special`
            // writes, the count less one.
            put(s, 2, 4, i as u64);
            put(s, 6, 4, i as u64);
        }
        (b"SDEV", 0) => {
            // No secure access components (flag bit 1); the path, NUL-terminated, at 12, and the
            // vendor data after it.
            s[1] &= !2;
            let [path, vendor] = counts;
            put(s, 4, 2, 12);
            put(s, 6, 2, path as u64);
            for (k, c) in s[12..12 + path].iter_mut().enumerate() {
                *c = if k + 1 == path {
                    0
                } else {
                    b'A' + (k % 26) as u8
                };
            }
            put(s, 8, 2, (12 + path) as u64);
            put(s, 10, 2, vendor as u64);
        }
        (b"SDEV", 1) => {
            // The path's pairs at 16, and the vendor data after them.
            let [pairs, vendor] = counts;
            put(s, 8, 2, 16);
            put(s, 10, 2, 2 * pairs as u64);
            put(s, 12, 2, (16 + 2 * pairs) as u64);
            put(s, 14, 2, vendor as u64);
        }
        _ => {}
    }
    Ok(())
}

/// A table of `layout`, written from `u`'s choices. Its length and checksum are left as written
/// (zero): [`seal`] sets them.
pub fn table_of(u: &mut Unstructured<'_>, layout: &Layout) -> Result<Vec<u8>> {
    let mut t = fill(u, layout.fixed)?;
    t.resize(layout.fixed.max(HEADER), 0);
    t[..4].copy_from_slice(layout.signature);
    if layout.signature == b"FACS" {
        // §5.2.10: no header; the length at 4, the version at 32.
        put(&mut t, 4, 4, layout.fixed as u64);
        t[32] = if u.ratio(3, 4)? {
            layout.revision
        } else {
            u.arbitrary()?
        };
        let tail = usize::from(u.int_in_range(0u8..=32)?);
        t.extend(fill(u, tail)?);
        return Ok(t);
    }
    t[8] = if u.ratio(3, 4)? {
        layout.revision
    } else {
        u.arbitrary()?
    };
    t[10..16].copy_from_slice(b"TSTOEM");
    t[16..24].copy_from_slice(b"FUZZTBL ");
    match &layout.frame {
        Some(f) => {
            // First every structure's type and length, so that each knows where the others are.
            let count = u.int_in_range(0u8..=12)?;
            let first = t.len();
            let mut plan = Vec::with_capacity(usize::from(count));
            for _ in 0..count {
                let (kind, usual) = if u.ratio(1, 8)? {
                    (
                        u.arbitrary::<u16>()?,
                        usize::from(u.int_in_range(0u8..=64)?),
                    )
                } else {
                    *u.choose(f.kinds)?
                };
                plan.push(planned(u, layout.signature, f, kind, usual)?);
            }
            if layout.signature == b"FPDT" && u.ratio(7, 8)? {
                pointer_records_once(&mut plan);
            }
            let mut starts = Vec::with_capacity(plan.len());
            let mut at = first;
            for p in &plan {
                starts.push(at);
                at = at.saturating_add(p.len);
            }
            // Then their bytes.
            let mut flags = vec![0u32; plan.len()];
            for (i, p) in plan.iter().enumerate() {
                let mut s = fill(u, p.len)?;
                put(&mut s, f.kind_at, f.kind_width, u64::from(p.kind));
                put(&mut s, f.len_at, f.len_width, p.len as u64);
                shape(u, layout.signature, i, &plan, &starts, &mut flags, &mut s)?;
                t.extend(s);
            }
            special(u, layout, &mut t, first, usize::from(count))?;
        }
        None => special(u, layout, &mut t, layout.fixed, 0)?,
    }
    let tail = if u.ratio(1, 4)? {
        usize::from(u.int_in_range(0u8..=64)?)
    } else {
        0
    };
    t.extend(fill(u, tail)?);
    Ok(t)
}

/// An NHLT endpoint (§5.2.27.1): its fixed fields as `u` chooses them, a device configuration,
/// `WAVEFORMATEXTENSIBLE` formats whose sizes agree as §5.2.27.4 asks, now and then the obsolete
/// secondary device information, and its length first.
fn endpoint(u: &mut Unstructured<'_>) -> Result<Vec<u8>> {
    let mut e = fill(u, 19)?;
    let device = usize::from(u.int_in_range(0u8..=8)?);
    e.extend((device as u32).to_le_bytes());
    e.extend(fill(u, device)?);
    let formats = u.int_in_range(0u8..=2)?;
    e.push(formats);
    for _ in 0..formats {
        let channels = u.int_in_range(1u16..=8)?;
        let container = *u.choose(&[1u16, 2, 3, 4])?;
        let bits = container * 8;
        let rate = *u.choose(&[8_000u32, 16_000, 44_100, 48_000, 96_000])?;
        e.extend(0xFFFEu16.to_le_bytes());
        e.extend(channels.to_le_bytes());
        e.extend(rate.to_le_bytes());
        e.extend((rate * u32::from(channels * container)).to_le_bytes());
        e.extend((channels * container).to_le_bytes());
        e.extend(bits.to_le_bytes());
        e.extend(22u16.to_le_bytes());
        e.extend(u.int_in_range(1..=bits)?.to_le_bytes());
        e.extend(fill(u, 20)?);
        let config = usize::from(u.int_in_range(0u8..=8)?);
        e.extend((config as u32).to_le_bytes());
        e.extend(fill(u, config)?);
    }
    if u.ratio(1, 4)? {
        let devices = u.int_in_range(0u8..=2)?;
        e.push(devices);
        e.extend(fill(u, 18 * usize::from(devices))?);
    }
    let len = e.len() as u64;
    put(&mut e, 0, 4, len);
    Ok(e)
}

/// A PMTT memory device (§5.2.22.12) at `depth`, and its children after it: a socket, a memory
/// controller, a DIMM, a vendor's device or a reserved type, at least as long as the crate's
/// minimum for its type, marked top-level only at depth 0.
fn memory_device(u: &mut Unstructured<'_>, t: &mut Vec<u8>, depth: usize) -> Result<()> {
    let kind = *u.choose(&[0u8, 1, 2, 0xFF, 3])?;
    let min = match kind {
        0..=2 => 16,
        0xFF => 28,
        _ => 12,
    };
    let len = min + usize::from(u.int_in_range(0u8..=8)?);
    let children = if depth < 2 {
        u.int_in_range(0u8..=2)?
    } else {
        0
    };
    let mut d = fill(u, len)?;
    d[0] = kind;
    put(&mut d, 2, 2, len as u64);
    let flags = (u.arbitrary::<u16>()? & !1) | u16::from(depth == 0 && u.ratio(1, 2)?);
    put(&mut d, 4, 2, u64::from(flags));
    put(&mut d, 8, 4, u64::from(children));
    t.extend(d);
    for _ in 0..children {
        memory_device(u, t, depth + 1)?;
    }
    Ok(())
}

/// The MPST's memory power nodes and power state characteristics (§5.2.22.4 to §5.2.22.7): each
/// node's length from its counts, an enabled node's range that does not wrap, and each power
/// state's index a characteristics structure that exists.
fn power_nodes(u: &mut Unstructured<'_>, t: &mut Vec<u8>) -> Result<()> {
    let nodes = u.int_in_range(0u8..=3)?;
    let characteristics = u.int_in_range(0u16..=3)?;
    put(t, 40, 2, u64::from(nodes));
    for _ in 0..nodes {
        let states = usize::from(u.int_in_range(0u8..=3)?);
        let components = usize::from(u.int_in_range(0u8..=2)?);
        let len = 32 + 2 * states + 2 * components;
        let mut n = fill(u, len)?;
        n[0] = u.int_in_range(0u8..=7)?;
        put(&mut n, 4, 4, len as u64);
        put(&mut n, 8, 8, u64::from(u.arbitrary::<u32>()?));
        put(&mut n, 16, 8, u64::from(u.arbitrary::<u32>()?));
        put(&mut n, 24, 4, states as u64);
        put(&mut n, 28, 4, components as u64);
        for k in 0..states {
            n[33 + 2 * k] = u.int_in_range(0..=characteristics.saturating_sub(1))? as u8;
        }
        t.extend(n);
    }
    t.extend(characteristics.to_le_bytes());
    t.extend([0, 0]);
    for _ in 0..characteristics {
        let mut c = fill(u, 28)?;
        // The structure ID, 1, in the low six bits; its revision in the top two.
        c[0] = (c[0] & 0xC0) | 1;
        t.extend(c);
    }
    Ok(())
}

/// The fields that tie a table's fixed part to what follows it: counts, offsets and the
/// pointers a table must have, each right most of the time so that the parser goes on.
fn special(
    u: &mut Unstructured<'_>,
    layout: &Layout,
    t: &mut Vec<u8>,
    first: usize,
    count: usize,
) -> Result<()> {
    let right = u.ratio(7, 8)?;
    match layout.signature {
        b"FACP" if right => {
            // §5.2.9: the DSDT's address, 32-bit at 40 and 64-bit at 140.
            let dsdt = u64::from(u.int_in_range(1u32..=u32::MAX)?);
            put(t, 40, 4, dsdt);
            put(t, 140, 8, dsdt);
        }
        b"MSCT" if right => {
            // §5.2.19: the offset of the first proximity domain structure, and the counts.
            put(t, 36, 4, first as u64);
            put(t, 40, 4, count.saturating_sub(1) as u64);
        }
        b"VIOT" if right => {
            // §5.2.33: the node count and the offset of the first node.
            put(t, 36, 2, count as u64);
            put(t, 38, 2, first as u64);
        }
        b"SLIT" => {
            // §5.2.17: the number of localities, then the matrix, 10 on its diagonal.
            let n = usize::from(u.int_in_range(0u8..=6)?);
            put(t, 36, 8, if right { n as u64 } else { u.arbitrary()? });
            for i in 0..n {
                for j in 0..n {
                    t.push(if i == j && right {
                        10
                    } else {
                        u.int_in_range(10u8..=254)?
                    });
                }
            }
        }
        b"SVKL" => {
            // §5.2.36: the key count, then 16-byte keys.
            let n = usize::from(u.int_in_range(0u8..=4)?);
            put(t, 36, 4, if right { n as u64 } else { u.arbitrary()? });
            let keys = fill(u, 16 * n)?;
            t.extend(keys);
        }
        b"NHLT" => {
            // §5.2.27: the endpoint count, then endpoints, each with its 32-bit length first.
            let n = usize::from(u.int_in_range(0u8..=3)?);
            t[36] = if right { n as u8 } else { u.arbitrary()? };
            for _ in 0..n {
                if right {
                    let e = endpoint(u)?;
                    t.extend(e);
                } else {
                    let extra = usize::from(u.int_in_range(0u8..=48)?);
                    let len = length(u, 19 + 4 + extra)?.max(4);
                    let mut e = fill(u, len)?;
                    put(&mut e, 0, 4, len as u64);
                    t.extend(e);
                }
            }
        }
        b"PDTT" => {
            // §5.2.30: the trigger count and the triggers' offset, then 2-byte triggers.
            let n = usize::from(u.int_in_range(0u8..=4)?);
            t[36] = if right { n as u8 } else { u.arbitrary()? };
            put(
                t,
                40,
                4,
                if right {
                    44
                } else {
                    u64::from(u.arbitrary::<u32>()?)
                },
            );
            let triggers = fill(u, 2 * n)?;
            t.extend(triggers);
        }
        b"RSDT" | b"XSDT" => {
            let width = if layout.signature == b"RSDT" { 4 } else { 8 };
            let n = usize::from(u.int_in_range(0u8..=8)?);
            let entries = fill(u, width * n)?;
            t.extend(entries);
        }
        b"ECDT" if right => {
            // §5.2.15: the EC's command and data registers, each in system memory or I/O with an
            // access size the GAS defines, then the EC's namespace path at 65, NUL-terminated.
            for at in [36, 48] {
                t[at] = u.int_in_range(0u8..=1)?;
                t[at + 3] = u.int_in_range(0u8..=4)?;
            }
            t.truncate(65);
            let n = usize::from(u.int_in_range(1u8..=12)?);
            for _ in 0..n {
                t.push(*u.choose(b"ABCDEZ019_.\\^")?);
            }
            t.push(0);
        }
        b"MPST" if right => power_nodes(u, t)?,
        b"PMTT" if right => {
            // §5.2.22.12: the count of top-level devices, then each one's tree.
            let n = u.int_in_range(0u8..=3)?;
            put(t, 36, 4, u64::from(n));
            for _ in 0..n {
                memory_device(u, t, 0)?;
            }
        }
        b"DSDT" | b"SSDT" | b"PSDT" | b"ECDT" | b"RAS2" | b"MPST" | b"PMTT" => {
            // The AML, the namespace path, the PCC descriptors, and the memory power nodes and
            // devices when not written right: bytes behind the fixed fields, as the fuzzer
            // chooses them.
            let n = usize::from(u.int_in_range(0u8..=96)?);
            let rest = fill(u, n)?;
            t.extend(rest);
        }
        _ => {}
    }
    Ok(())
}

/// Bytes that have no table header, for [`headerless`]'s readers: one of the FPDT's performance
/// tables (§5.2.24.8 to §5.2.24.12), with the records each must hold, or a RASF, RAS2 or MPST
/// channel's shared memory (§5.2.20.3, §5.2.21.1, §5.2.22.1), the last two for `subspace`.
/// Their signatures and lengths are right seven times in eight.
fn headerless_of(u: &mut Unstructured<'_>, subspace: u8) -> Result<Vec<u8>> {
    let right = u.ratio(7, 8)?;
    let which = u.int_in_range(0u8..=HEADERLESS - 1)?;
    headerless_with(u, which, subspace, right)
}

/// How many kinds of headerless bytes [`headerless_with`] writes: three performance tables and
/// three channels.
const HEADERLESS: u8 = 6;

/// [`headerless_of`]'s bytes of kind `which` (0 to 5: FBPT, S3PT, MBPT, and the RASF's, RAS2's
/// and MPST's channels), with one byte of the signature or the length changed unless `right`.
fn headerless_with(
    u: &mut Unstructured<'_>,
    which: u8,
    subspace: u8,
    right: bool,
) -> Result<Vec<u8>> {
    let mut t = if which < 3 {
        let (signature, header, records): (&[u8; 4], usize, &[(u16, usize)]) = match which {
            0 => (b"FBPT", 8, &[(2, 48)]),
            1 => (b"S3PT", 8, &[(0, 24), (1, 20)]),
            _ => (b"MBPT", 24, &[(4, 44)]),
        };
        let mut t = fill(u, header)?;
        t[..4].copy_from_slice(signature);
        for &(kind, len) in records {
            let mut r = fill(u, len)?;
            put(&mut r, 0, 2, u64::from(kind));
            r[2] = len as u8;
            t.extend(r);
        }
        // The space the firmware set aside past the records, zero, where their walk ends; the
        // length counts it (§5.2.24.8).
        let padding = usize::from(u.int_in_range(0u8..=24)?);
        t.resize(t.len() + padding, 0);
        let len = t.len() as u64;
        put(&mut t, 4, 4, len);
        t
    } else {
        let mut t = fill(u, 48)?;
        let signature = if which == 3 {
            ras::RasfChannel::SIGNATURE
        } else {
            0x5043_4300 | u32::from(subspace)
        };
        put(&mut t, 0, 4, u64::from(signature));
        // The channel's version, 0 (the only layout RAS2's defines), and no parameter blocks;
        // then bytes past the header, which nothing reads.
        put(&mut t, 8, 2, 0);
        put(&mut t, 42, 2, 0);
        let tail = usize::from(u.int_in_range(0u8..=24)?);
        t.extend(fill(u, tail)?);
        t
    };
    if !right {
        let at = usize::from(u.int_in_range(0u8..=9)?);
        put(&mut t, at, 1, u64::from(u.arbitrary::<u8>()?));
    }
    Ok(t)
}

/// What the `acpi_tables_built` writer made: the bytes, the PCC subspace the channel decoders are
/// asked for, and whether the bytes start with a table header, which [`written`] may seal.
#[derive(Clone, Debug)]
pub struct Written {
    /// The bytes.
    pub bytes: Vec<u8>,
    /// The PCC subspace for the RAS2's and MPST's channel decoders.
    pub subspace: u8,
    /// Whether the bytes start with a system description table header.
    pub header: bool,
}

/// The `acpi_tables_built` target's writer: a table of a layout `u` chooses; now and then bytes
/// without a header, or a table of a signature no module parses, so that the headerless readers
/// and the census's classes are reached too.
pub fn table(u: &mut Unstructured<'_>) -> Result<Written> {
    let subspace = u.arbitrary()?;
    if u.ratio(1, 16)? {
        return Ok(Written {
            bytes: headerless_of(u, subspace)?,
            subspace,
            header: false,
        });
    }
    if u.ratio(1, 16)? {
        let extra = usize::from(u.int_in_range(0u8..=32)?);
        let mut t = fill(u, HEADER + extra)?;
        let signature: [u8; 4] = *u.choose(&[
            *b"DMAR", *b"HPET", *b"BERT", *b"GTDT", *b"OEMX", *b"ZZZZ", *b"SPCR",
        ])?;
        t[..4].copy_from_slice(&signature);
        return Ok(Written {
            bytes: t,
            subspace,
            header: true,
        });
    }
    let layout = *u.choose(&LAYOUTS)?;
    Ok(Written {
        bytes: table_of(u, &layout)?,
        subspace,
        header: true,
    })
}

/// The `acpi_tables` target: the first byte's low bit asks for the rest to be sealed, its other
/// seven bits are the PCC subspace the channel decoders are asked for, and the rest is the table.
pub fn raw(data: &[u8]) {
    let Some((&flags, rest)) = data.split_first() else {
        return;
    };
    let subspace = flags >> 1;
    if flags & 1 == 1 {
        let mut t = rest.to_vec();
        seal(&mut t);
        exercise(&t, subspace);
    } else {
        exercise(rest, subspace);
    }
}

/// The `acpi_tables_built` target: a table written from `data`'s choices, sealed three times in
/// four.
pub fn built(data: &[u8]) {
    if let Some((t, subspace)) = written(data) {
        exercise(&t, subspace);
    }
}

/// What the `acpi_tables_built` writer makes of `data`, sealed or not as it chooses, and the PCC
/// subspace it asks the channel decoders for.
pub fn written(data: &[u8]) -> Option<(Vec<u8>, u8)> {
    let mut u = Unstructured::new(data);
    let w = table(&mut u).ok()?;
    let mut t = w.bytes;
    if w.header && u.ratio(3, 4).unwrap_or(true) {
        seal(&mut t);
    }
    Some((t, w.subspace))
}

/// How many seeds each of the two targets has.
pub const SEEDS: usize = 64;

/// The seeds of `acpi_tables`: for each layout, two tables written from fixed bytes, sealed,
/// after a flags byte of 0, so that the target reads them as they are; then one with the flag
/// set and its checksum wrong, which the target seals; then one of each kind of headerless
/// bytes.
pub fn raw_seeds() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for (i, layout) in LAYOUTS.iter().enumerate() {
        for k in 0..2u64 {
            let bytes = crate::fixed_bytes(0xAC91_0000 + (i as u64) * 4 + k, 4096);
            let mut u = Unstructured::new(&bytes);
            if let Ok(mut t) = table_of(&mut u, layout) {
                seal(&mut t);
                let mut seed = vec![0u8];
                seed.extend(t);
                out.push(seed);
            }
        }
    }
    let mut unsealed = vec![1u8];
    unsealed.extend_from_slice(&crate::fixed_bytes(0xAC91_FFFF, 96));
    unsealed[1..5].copy_from_slice(b"APIC");
    out.push(unsealed);
    // The headerless readers' bytes, written right, after a flags byte that asks for no seal and
    // for subspace 5.
    for which in 0..HEADERLESS {
        let bytes = crate::fixed_bytes(0xAC93_0000 + u64::from(which), 512);
        if let Ok(t) = headerless_with(&mut Unstructured::new(&bytes), which, 5, true) {
            let mut seed = vec![5u8 << 1];
            seed.extend(t);
            out.push(seed);
        }
    }
    out
}

/// The seeds of `acpi_tables_built`: [`SEEDS`] runs of fixed bytes, each the writer's input.
pub fn built_seeds() -> Vec<Vec<u8>> {
    (0..SEEDS as u64)
        .map(|k| crate::fixed_bytes(0xAC92_0000 + k, 2048))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use intuence_acpi_tables::header;

    #[test]
    fn a_sealed_table_passes_the_header_check() {
        for n in [36, 37, 100, 4096] {
            let mut t = crate::fixed_bytes(n as u64, n);
            seal(&mut t);
            assert!(header::check(&t).is_ok(), "{n} bytes");
        }
        let mut short = vec![1u8; 35];
        seal(&mut short);
        assert_eq!(
            short,
            vec![1u8; 35],
            "a run shorter than a header is left alone"
        );
    }

    /// The layouts whose tables the writer never gets accepted, from these fixed bytes, with a
    /// structure in them (or at all, for a table of fixed fields), and why. Empty: every layout's
    /// are.
    const UNREACHED: &[(&[u8; 4], &str)] = &[];

    /// Whether a layout's tables hold structures the census counts: its frame's, or an NHLT's
    /// endpoints, an MPST's power nodes, a PMTT's devices.
    fn holds_structures(layout: &Layout) -> bool {
        layout.frame.is_some() || matches!(layout.signature, b"NHLT" | b"MPST" | b"PMTT")
    }

    #[test]
    fn every_layout_is_written_and_accepted_with_structures() {
        let mut unreached = Vec::new();
        for (i, layout) in LAYOUTS.iter().enumerate() {
            let mut ok = false;
            for k in 0..256u64 {
                let bytes = crate::fixed_bytes(0x5EED_0000 + i as u64 * 256 + k, 4096);
                let mut t = table_of(&mut Unstructured::new(&bytes), layout).unwrap();
                seal(&mut t);
                assert_eq!(&t[..4], layout.signature);
                ok |= if layout.signature == b"FACS" {
                    facs::Facs::parse(&t).is_ok()
                } else {
                    match census::check(&t) {
                        Ok(Census {
                            class: Class::Checked(summary),
                            ..
                        }) => !holds_structures(layout) || summary.structures() > 0,
                        _ => false,
                    }
                };
                exercise(&t, 0);
            }
            if !ok {
                unreached.push(String::from_utf8_lossy(layout.signature).into_owned());
            }
        }
        let expected: Vec<String> = UNREACHED
            .iter()
            .map(|(s, _)| String::from_utf8_lossy(&s[..]).into_owned())
            .collect();
        assert_eq!(
            unreached, expected,
            "the layouts whose tables are never accepted with structures"
        );
    }

    #[test]
    fn the_seeds_run_and_cover_the_layouts() {
        let mut raw_reached = std::collections::BTreeSet::new();
        for seed in raw_seeds() {
            raw(&seed);
            raw_reached.insert(seed.get(1..5).unwrap_or(&[]).to_vec());
        }
        for layout in &LAYOUTS {
            assert!(
                raw_reached.contains(&layout.signature[..]),
                "no raw seed of {}",
                String::from_utf8_lossy(layout.signature)
            );
        }
        // The headerless seeds, last, each accepted by its reader for subspace 5.
        let seeds = raw_seeds();
        let headerless = &seeds[seeds.len() - usize::from(HEADERLESS)..];
        for (which, seed) in headerless.iter().enumerate() {
            let t = &seed[1..];
            let accepted = match which {
                0 => boot::PerformanceTable::parse(t, boot::PerformanceKind::Fbpt).is_ok(),
                1 => boot::PerformanceTable::parse(t, boot::PerformanceKind::S3pt).is_ok(),
                2 => boot::PerformanceTable::parse(t, boot::PerformanceKind::Mbpt).is_ok(),
                3 => ras::RasfChannel::parse(t).is_ok(),
                4 => ras::Ras2Channel::parse(t, 5).is_ok(),
                _ => memory::MpstChannel::parse(t, 5).is_ok(),
            };
            assert!(accepted, "headerless seed {which} is refused");
        }
        let mut built_reached = std::collections::BTreeSet::new();
        for seed in built_seeds() {
            built(&seed);
            if let Some((t, _)) = written(&seed) {
                built_reached.insert(t.get(..4).unwrap_or(&[]).to_vec());
            }
        }
        // The built seeds are the writer's choices from fixed bytes, so they reach most of the
        // layouts by chance, not all.
        assert!(
            built_reached.len() >= LAYOUTS.len() * 2 / 3,
            "the built seeds reach only {} signatures",
            built_reached.len()
        );
    }

    #[test]
    fn the_committed_seeds_are_current() {
        for (target, seeds) in [
            ("acpi_tables", raw_seeds()),
            ("acpi_tables_built", built_seeds()),
        ] {
            let dir = crate::seeds_dir().join(target);
            let mut names: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            let expected: Vec<String> = (0..seeds.len()).map(|n| format!("seed-{n:02}")).collect();
            assert_eq!(names, expected, "{target}: run the seeds_acpi example");
            for (name, seed) in expected.iter().zip(&seeds) {
                assert_eq!(
                    &std::fs::read(dir.join(name)).unwrap(),
                    seed,
                    "{target}/{name}"
                );
            }
        }
    }

    // T2's judge itself: a run of bytes that is not the table's, or not where it is said to be,
    // fails it.
    #[test]
    #[should_panic(expected = "T2")]
    fn bytes_from_elsewhere_fail_t2() {
        let table = [0u8; 64];
        let other = vec![0u8; 8];
        inside(&table, 8, &other, "a planted run");
    }

    #[test]
    #[should_panic(expected = "T2")]
    fn bytes_at_another_offset_fail_t2() {
        let table = [0u8; 64];
        inside(&table, 8, &table[9..12], "a planted run");
    }

    #[test]
    #[should_panic(expected = "T2")]
    fn bytes_past_the_end_fail_t2() {
        let table = [0u8; 64];
        inside(&table[..32], 30, &table[30..40], "a planted run");
    }

    /// A SLIT of one locality, which the census and its module accept, and a refusal to plant.
    fn slit() -> (Vec<u8>, Error) {
        let mut t = vec![0u8; 44];
        t[..4].copy_from_slice(b"SLIT");
        t[8] = 1;
        t[36] = 1;
        t.push(10);
        seal(&mut t);
        assert!(census::check(&t).is_ok() && platform::Slit::parse(&t).is_ok());
        let refusal = platform::Slit::parse(&t[..40]).unwrap_err();
        (t, refusal)
    }

    // T3's, T4's and the rest of T2's judges themselves.
    #[test]
    #[should_panic(expected = "T3")]
    fn two_results_for_the_same_bytes_fail_t3() {
        let (t, refusal) = slit();
        same_twice(&census::check(&t), &Err(refusal));
    }

    #[test]
    #[should_panic(expected = "T4")]
    fn a_census_refusal_the_module_accepts_fails_t4() {
        let (t, refusal) = slit();
        agree(&t, b"SLIT", &Err(refusal), Ok(()));
    }

    #[test]
    #[should_panic(expected = "T4")]
    fn a_census_acceptance_the_module_refuses_fails_t4() {
        let (t, refusal) = slit();
        agree(&t, b"SLIT", &census::check(&t), Err(refusal));
    }

    #[test]
    fn the_census_alone_may_refuse_a_madt_or_an_srat() {
        let (t, refusal) = slit();
        agree(&t, b"APIC", &Err(refusal), Ok(()));
        agree(&t, b"SRAT", &Err(refusal), Ok(()));
    }

    #[test]
    #[should_panic(expected = "T2")]
    fn more_structures_than_bytes_fail_t2() {
        bounded(65, 64);
    }

    #[test]
    #[should_panic(expected = "T2")]
    fn a_refusal_past_the_table_fails_t2() {
        let (t, mut refusal) = slit();
        refusal.kind = ErrorKind::Checksum;
        refusal.at = t.len() + 1;
        placed(&t, &refusal, "a planted refusal");
    }

    #[test]
    #[should_panic(expected = "T2")]
    fn an_offset_past_the_table_fails_t2() {
        offset(&[0u8; 8], 8, "a planted offset");
    }

    #[test]
    fn the_tables_own_bytes_pass_t2() {
        let table = [0u8; 64];
        inside(&table, 8, &table[8..12], "a run");
        inside(&table, 64, &[], "an empty run at the end");
    }
}
