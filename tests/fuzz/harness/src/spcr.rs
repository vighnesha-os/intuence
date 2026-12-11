//! The SPCR's parser (`intuence-spcr`; ADR-0010 E4 and Amendment 3; TASKS item 84), fed directly
//! (TASKS item 153), in the order every caller runs it: `intuence-acpi-tables`' header check,
//! then [`intuence_spcr::parse`] (T84-13).
//!
//! Each run is judged:
//!
//! - **S1:** nothing panics. libFuzzer's time limit catches what does not return.
//! - **S2:** `parse`'s documented rules, read again here from the bytes (the length, the revision
//!   and interface type, the register block's address space, width, offset and access size, the
//!   I/O ports a UART may have, the alignment, and the end of the registers below 2⁵²), decide
//!   both ways: a table that breaks none is accepted, with every field as its bytes give it, and
//!   a refused table breaks the rule its refusal names. The order in which `parse` checks the
//!   rules is not judged.
//! - **S3:** [`intuence_spcr::Spcr::line_setup`] and the free [`intuence_spcr::line_setup`] answer
//!   alike, by the three steps the first's documentation gives, for a few divisor latch values
//!   drawn from the input; and [`intuence_spcr::divisor_for`], on the rates and clocks the bytes
//!   hold, gives a divisor within 2 % of the rate, judged exactly, or `None` only where no
//!   divisor from 1 to 65,535 is.
//!
//! The offsets are those of Microsoft's SPCR table, revision 4 (its revision history through
//! 1.10, May 2023): the interface type at 36, the Generic Address Structure at 40, the configured
//! baud rate at 58, the UART clock at 76 (revision 3 and later) and the precise baud rate at 80
//! (revision 4).

use intuence_acpi_tables::header;
use intuence_spcr::{Access, LineSetup, Spcr, SpcrError, UartAddress};
use std::hint::black_box;

const INTERFACE: usize = 36;
const GAS: usize = 40;
const CONFIGURED_BAUD: usize = 58;
const CLOCK: usize = 76;
const PRECISE_BAUD: usize = 80;
/// The fields every revision has end here.
const MINIMUM: usize = 80;

fn byte(t: &[u8], at: usize) -> u8 {
    t.get(at).copied().unwrap_or(0)
}

fn le(t: &[u8], at: usize, n: usize) -> u64 {
    let mut v = [0u8; 8];
    for (i, b) in v.iter_mut().enumerate().take(n) {
        *b = byte(t, at + i);
    }
    u64::from_le_bytes(v)
}

/// The 16550-compatible interface types: 0 and 1 in revision 1; DBG2's 0x00, 0x01, 0x12 and
/// 0x14 after it.
fn compatible(revision: u8, interface: u8) -> bool {
    if revision == 1 {
        matches!(interface, 0 | 1)
    } else {
        matches!(interface, 0x00 | 0x01 | 0x12 | 0x14)
    }
}

/// The I/O port blocks a UART may have: a standard COM block, or eight ports above 0xFFF that end
/// within I/O space.
fn port_ok(port: u16) -> bool {
    let end = u32::from(port) + 8;
    matches!(port, 0x3F8 | 0x2F8 | 0x3E8 | 0x2E8) || (port >= 0x1000 && end <= 0x1_0000)
}

/// Every rule of `parse`'s documentation that `t`'s bytes break, as the refusal that names it.
/// Empty: `parse` must accept `t`.
fn broken_rules(t: &[u8]) -> Vec<SpcrError> {
    if t.len() < MINIMUM {
        return vec![SpcrError::Length(t.len())];
    }
    let mut broken = Vec::new();
    let revision = byte(t, 8);
    if revision == 0 {
        broken.push(SpcrError::Revision(0));
    }
    let interface = byte(t, INTERFACE);
    if !compatible(revision, interface) {
        broken.push(SpcrError::Interface(interface));
    }
    let (space, width, offset, access) = (
        byte(t, GAS),
        byte(t, GAS + 1),
        byte(t, GAS + 2),
        byte(t, GAS + 3),
    );
    let address = le(t, GAS + 4, 8);
    if address == 0 {
        broken.push(SpcrError::RedirectionDisabled);
    }
    if offset != 0 {
        broken.push(SpcrError::RegisterLayout);
    }
    match space {
        1 => {
            if !matches!(width, 0 | 8) || !matches!(access, 0 | 1) {
                broken.push(SpcrError::RegisterLayout);
            }
            if !u16::try_from(address).is_ok_and(port_ok) {
                broken.push(SpcrError::Address(address));
            }
        }
        0 => {
            let stride = u64::from(width / 8);
            let bytes = match access {
                0 => Some(stride.min(4)),
                1..=3 => Some(1u64 << (access - 1)),
                _ => None,
            };
            if !matches!(width, 8 | 16 | 32 | 64) || bytes.is_none_or(|b| b > stride) {
                broken.push(SpcrError::RegisterLayout);
            } else if let Some(bytes) = bytes {
                let end = address.checked_add(8 * stride);
                if !address.is_multiple_of(bytes) || end.is_none_or(|e| e > 1 << 52) {
                    broken.push(SpcrError::Address(address));
                }
            }
        }
        other => broken.push(SpcrError::AddressSpace(other)),
    }
    broken
}

/// S2: `spcr`, which `parse` returned for `t`, against `t`'s bytes.
pub fn judge_accepted(t: &[u8], spcr: &Spcr) {
    let broken = broken_rules(t);
    assert!(
        broken.is_empty(),
        "S2: accepted a table that breaks {broken:?}"
    );
    let revision = byte(t, 8);
    let interface = byte(t, INTERFACE);
    let (space, width, offset, access) = (
        byte(t, GAS),
        byte(t, GAS + 1),
        byte(t, GAS + 2),
        byte(t, GAS + 3),
    );
    let address = le(t, GAS + 4, 8);
    assert!(
        t.len() >= MINIMUM,
        "S2: a table of {} bytes was accepted",
        t.len()
    );
    assert!(
        spcr.revision == revision && revision != 0,
        "S2: revision {} accepted from a byte of {revision}",
        spcr.revision
    );
    assert!(
        spcr.interface == interface && compatible(revision, interface),
        "S2: interface {:#x} accepted in revision {revision} from a byte of {interface:#x}",
        spcr.interface
    );
    assert!(
        offset == 0 && address != 0,
        "S2: accepted with a register bit offset of {offset} at address {address:#x}"
    );
    match spcr.address {
        UartAddress::Port(port) => {
            assert!(
                space == 1 && matches!(width, 0 | 8) && matches!(access, 0 | 1),
                "S2: an I/O port accepted from space {space}, width {width}, access {access}"
            );
            assert_eq!(
                u64::from(port),
                address,
                "S2: port {port:#x} from address {address:#x}"
            );
            assert!(
                port_ok(port),
                "S2: the I/O port block at {port:#x} is neither a COM block nor above 0xFFF"
            );
        }
        UartAddress::Mmio {
            base,
            stride,
            access: a,
        } => {
            assert!(
                space == 0 && matches!(width, 8 | 16 | 32 | 64) && stride == width / 8,
                "S2: memory registers {stride} bytes apart accepted from space {space}, width \
                 {width}"
            );
            let expected = match access {
                1 => Access::Byte,
                2 => Access::Word,
                3 => Access::Dword,
                0 => match stride {
                    1 => Access::Byte,
                    2 => Access::Word,
                    _ => Access::Dword,
                },
                other => panic!("S2: an access size of {other} was accepted"),
            };
            assert_eq!(
                a, expected,
                "S2: access {a:?} from an access size of {access}"
            );
            assert!(
                a.bytes() <= stride,
                "S2: {a:?} accesses with a stride of {stride}"
            );
            assert_eq!(
                base, address,
                "S2: base {base:#x} from address {address:#x}"
            );
            let end = base.checked_add(8 * u64::from(stride));
            assert!(
                base % u64::from(a.bytes()) == 0 && end.is_some_and(|e| e <= 1 << 52),
                "S2: registers at {base:#x}, {stride} apart, accessed {a:?}, accepted"
            );
        }
    }
    let precise = if revision >= 4 && t.len() >= PRECISE_BAUD + 4 {
        Some(le(t, PRECISE_BAUD, 4) as u32).filter(|&b| b != 0)
    } else {
        None
    };
    let configured = match byte(t, CONFIGURED_BAUD) {
        3 => Some(9_600),
        4 => Some(19_200),
        6 => Some(57_600),
        7 => Some(115_200),
        _ => None,
    };
    assert_eq!(spcr.baud, precise.or(configured), "S2: the baud rate");
    let clock = (revision >= 3)
        .then(|| le(t, CLOCK, 4) as u32)
        .filter(|&hz| hz != 0);
    assert_eq!(spcr.clock_hz, clock, "S2: the UART clock");
    let span = match spcr.address {
        UartAddress::Port(_) => 8,
        UartAddress::Mmio { stride, .. } => 8 * u64::from(stride),
    };
    assert_eq!(spcr.address.span(), span, "S2: the registers' span");
}

/// S2's other half: `t` breaks the rule its refusal `e` names.
pub fn judge_refused(t: &[u8], e: SpcrError) {
    let broken = broken_rules(t);
    assert!(
        broken.contains(&e),
        "S2: refused with {e:?}, a rule the bytes keep (they break {broken:?})"
    );
}

/// S3: the line setup [`Spcr::line_setup`]'s three steps give for `spcr` and `latch`: a stated
/// clock, then a programmed latch, then the PC clock for a UART in I/O space.
fn expected_setup(spcr: &Spcr, latch: u16) -> LineSetup {
    let clock = match (spcr.clock_hz, spcr.address) {
        (Some(hz), _) => Some(hz),
        (None, _) if latch != 0 => None,
        (None, UartAddress::Port(_)) => Some(intuence_spcr::INPUT_CLOCK_HZ),
        (None, UartAddress::Mmio { .. }) => None,
    };
    match (spcr.baud, clock) {
        (Some(baud), Some(hz)) => {
            intuence_spcr::divisor_for(baud, hz).map_or(LineSetup::Keep, LineSetup::Divisor)
        }
        _ => LineSetup::Keep,
    }
}

/// S3 for one latch value: both line setups give what the three steps give.
fn judge_setup(spcr: &Spcr, latch: u16, setup: LineSetup) {
    assert_eq!(
        setup,
        expected_setup(spcr, latch),
        "S3: the line setup for a latch of {latch:#x}"
    );
    assert_eq!(
        setup,
        intuence_spcr::line_setup(spcr.address, spcr.baud, spcr.clock_hz, latch),
        "S3: the free line setup disagrees for a latch of {latch:#x}"
    );
}

/// The divisors from 1 to 65,535 that give `baud` within 2 % on a `clock_hz` clock, judged
/// exactly: a divisor `d` gives `clock / (16·d)` baud, and `|clock − 16·d·baud| · 50 ≤ 16·d·baud`
/// holds for `d` from `50·clock / (51·16·baud)` up to `50·clock / (49·16·baud)`. `None` if there
/// are none.
fn divisors_within(baud: u32, clock_hz: u32) -> Option<(u16, u16)> {
    let ticks = 16 * u128::from(baud);
    if ticks == 0 {
        return None;
    }
    let scaled = 50 * u128::from(clock_hz);
    let low = scaled.div_ceil(51 * ticks).max(1);
    let high = (scaled / (49 * ticks)).min(u128::from(u16::MAX));
    (low <= high).then_some((low as u16, high as u16))
}

/// S3: `got`, what `divisor_for` answered for `baud` on a `clock_hz` clock: a divisor within 2 %
/// of the rate, or `None` only where no divisor is.
fn judge_divisor(baud: u32, clock_hz: u32, got: Option<u16>) {
    match (got, divisors_within(baud, clock_hz)) {
        (Some(d), Some((low, high))) => assert!(
            low <= d && d <= high,
            "S3: divisor {d} for {baud} baud on a {clock_hz} Hz clock, where {low} to {high} are \
             the ones within 2 %"
        ),
        (Some(d), None) => {
            panic!(
                "S3: divisor {d} for {baud} baud on a {clock_hz} Hz clock, where none is within 2 %"
            )
        }
        (None, Some((low, high))) => panic!(
            "S3: no divisor for {baud} baud on a {clock_hz} Hz clock, though {low} to {high} are \
             within 2 %"
        ),
        (None, None) => {}
    }
}

/// Runs the header check and `parse` on `t`, then the line setup, and judges them.
pub fn exercise(t: &[u8], latches: [u16; 3]) {
    if header::check_signature(t, b"SPCR").is_err() {
        // Every caller stops here; the parser is still fed the bytes, as a hostile caller would.
        let _ = black_box(intuence_spcr::parse(t));
        return;
    }
    match intuence_spcr::parse(t) {
        Ok(spcr) => {
            judge_accepted(t, &spcr);
            for latch in [0, 1].into_iter().chain(latches) {
                let setup = spcr.line_setup(latch);
                judge_setup(&spcr, latch, setup);
                if let LineSetup::Divisor(d) = setup {
                    let baud = spcr
                        .baud
                        .expect("S3: a divisor for a table that states no rate");
                    let clock = spcr.clock_hz.unwrap_or(intuence_spcr::INPUT_CLOCK_HZ);
                    judge_divisor(baud, clock, Some(d));
                }
            }
        }
        Err(e) => judge_refused(t, e),
    }
}

/// The `spcr` target: the first byte's low bit asks for the table to be sealed, the next six
/// bytes are three divisor latch values, and the rest is the table.
pub fn raw(data: &[u8]) {
    let Some((&flags, rest)) = data.split_first() else {
        return;
    };
    let (latch_bytes, table) = rest.split_at(rest.len().min(6));
    let mut latches = [0u16; 3];
    for (i, l) in latches.iter_mut().enumerate() {
        *l = u16::from(byte(latch_bytes, 2 * i)) | u16::from(byte(latch_bytes, 2 * i + 1)) << 8;
    }
    // `divisor_for` alone, on rates and clocks from the table's bytes.
    let (baud, clock) = (
        le(table, PRECISE_BAUD, 4) as u32,
        le(table, CLOCK, 4) as u32,
    );
    judge_divisor(baud, clock, intuence_spcr::divisor_for(baud, clock));
    if flags & 1 == 1 {
        let mut t = table.to_vec();
        crate::acpi::seal(&mut t);
        exercise(&t, latches);
    } else {
        exercise(table, latches);
    }
}

/// A table of `revision` with `interface`, its registers at `address` in `space` with `width`
/// and `access`, written for the seeds; sealed.
fn table(revision: u8, interface: u8, space: u8, width: u8, access: u8, address: u64) -> Vec<u8> {
    let len = if revision >= 4 { 90 } else { 80 };
    let mut t = vec![0u8; len];
    t[..4].copy_from_slice(b"SPCR");
    t[8] = revision;
    t[10..16].copy_from_slice(b"TSTOEM");
    t[16..24].copy_from_slice(b"FUZZTBL ");
    t[INTERFACE] = interface;
    t[GAS] = space;
    t[GAS + 1] = width;
    t[GAS + 3] = access;
    t[GAS + 4..GAS + 12].copy_from_slice(&address.to_le_bytes());
    t[CONFIGURED_BAUD] = 7;
    if revision >= 3 {
        t[CLOCK..CLOCK + 4].copy_from_slice(&1_843_200u32.to_le_bytes());
    }
    if revision >= 4 {
        t[PRECISE_BAUD..PRECISE_BAUD + 4].copy_from_slice(&115_200u32.to_le_bytes());
        // The namespace string's length and offset, then "." and its NUL.
        t[84..86].copy_from_slice(&2u16.to_le_bytes());
        t[86..88].copy_from_slice(&88u16.to_le_bytes());
        t[88] = b'.';
    }
    crate::acpi::seal(&mut t);
    t
}

/// The `spcr` target's seeds: every revision and accepted interface type, COM1 and a PCI I/O
/// block, memory registers of each stride, and a few that `parse` refuses; each after a flags
/// byte of 0 and three latch values.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut tables = Vec::new();
    for revision in 1..=4u8 {
        for interface in [0x00, 0x01, 0x12, 0x14] {
            if compatible(revision, interface) {
                tables.push(table(revision, interface, 1, 8, 1, 0x3F8));
            }
        }
        // Intel LPSS's memory-mapped UART, a DBG2 subtype, from revision 2; a 16550 before it.
        let mmio = if revision == 1 { 0x00 } else { 0x12 };
        for (width, access, address) in [
            (8, 1, 0xFE03_2000),
            (32, 3, 0xFED0_F000),
            (16, 0, 0x9000_0000),
        ] {
            tables.push(table(revision, mmio, 0, width, access, address));
        }
        tables.push(table(revision, 0, 1, 0, 0, 0xE000));
    }
    tables.push(table(2, 0x0E, 1, 8, 1, 0x3F8));
    tables.push(table(3, 0, 1, 8, 1, 0x80));
    tables.push(table(4, 0, 0, 64, 4, 0xFED0_0000));
    tables
        .into_iter()
        .map(|t| {
            let mut seed = vec![0u8, 0x01, 0x00, 0x0C, 0x00, 0x00, 0x00];
            seed.extend(t);
            seed
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_run_and_most_are_accepted() {
        let seeds = seeds();
        let accepted = seeds
            .iter()
            .filter(|s| intuence_spcr::parse(&s[7..]).is_ok())
            .count();
        for s in &seeds {
            raw(s);
        }
        assert!(
            accepted + 3 == seeds.len(),
            "{accepted} of {} seeds accepted",
            seeds.len()
        );
    }

    #[test]
    fn the_committed_seeds_are_current() {
        let dir = crate::seeds_dir().join("spcr");
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        let seeds = seeds();
        let expected: Vec<String> = (0..seeds.len()).map(|n| format!("seed-{n:02}")).collect();
        assert_eq!(names, expected, "spcr: run the seeds_acpi example");
        for (name, seed) in expected.iter().zip(&seeds) {
            assert_eq!(&std::fs::read(dir.join(name)).unwrap(), seed, "spcr/{name}");
        }
    }

    // S2's judge itself: a value that does not match its bytes fails it.
    #[test]
    #[should_panic(expected = "S2")]
    fn a_wrong_port_fails_s2() {
        let t = table(2, 0, 1, 8, 1, 0x3F8);
        let mut spcr = intuence_spcr::parse(&t).unwrap();
        spcr.address = UartAddress::Port(0x2F8);
        judge_accepted(&t, &spcr);
    }

    #[test]
    #[should_panic(expected = "S2")]
    fn a_wrong_access_fails_s2() {
        let t = table(2, 0x12, 0, 32, 3, 0xFED0_F000);
        let mut spcr = intuence_spcr::parse(&t).unwrap();
        spcr.address = UartAddress::Mmio {
            base: 0xFED0_F000,
            stride: 4,
            access: Access::Byte,
        };
        judge_accepted(&t, &spcr);
    }

    #[test]
    #[should_panic(expected = "S2")]
    fn a_refusal_naming_another_interface_fails_s2() {
        let t = table(2, 0x0E, 1, 8, 1, 0x3F8);
        judge_refused(&t, SpcrError::Interface(0x0F));
    }

    #[test]
    #[should_panic(expected = "S2")]
    fn a_refusal_for_a_rule_the_bytes_keep_fails_s2() {
        let t = table(2, 0, 1, 8, 1, 0x3F8);
        judge_refused(&t, SpcrError::RegisterLayout);
    }

    #[test]
    #[should_panic(expected = "S2")]
    fn a_refusal_naming_the_wrong_address_fails_s2() {
        let t = table(3, 0, 1, 8, 1, 0x80);
        judge_refused(&t, SpcrError::Address(0x3F8));
    }

    #[test]
    #[should_panic(expected = "S2")]
    fn accepting_a_broken_table_fails_s2() {
        let good = table(2, 0, 1, 8, 1, 0x3F8);
        let spcr = intuence_spcr::parse(&good).unwrap();
        judge_accepted(&table(2, 0x0E, 1, 8, 1, 0x3F8), &spcr);
    }

    #[test]
    #[should_panic(expected = "S3")]
    fn a_divisor_far_from_its_rate_fails_s3() {
        judge_divisor(115_200, 1_843_200, Some(2));
    }

    #[test]
    #[should_panic(expected = "S3")]
    fn no_divisor_where_one_is_within_two_percent_fails_s3() {
        judge_divisor(115_200, 1_843_200, None);
    }

    // The crate's own edge cases (TASKS item 153), which its exact rule and S3's agree on.
    #[test]
    fn the_divisor_judge_agrees_at_the_edges() {
        for (baud, clock) in [
            (1, 23),
            (115_200, 1_880_072),
            (115_200, 1_880_064),
            (115_200, 1_880_065),
            (115_200, 1_806_336),
            (115_200, 1_806_335),
            (9_600, 1_843_200),
            (115_200, 48_000_000),
            (1, u32::MAX),
            (1, 1_048_576),
            (1, 1_070_000),
            (0, 1_843_200),
            (115_200, 0),
        ] {
            judge_divisor(baud, clock, intuence_spcr::divisor_for(baud, clock));
        }
        assert_eq!(divisors_within(115_200, 1_880_064), Some((1, 1)));
        assert_eq!(divisors_within(115_200, 1_880_065), None);
    }

    #[test]
    #[should_panic(expected = "S3")]
    fn a_line_setup_that_keeps_a_stated_rate_fails_s3() {
        let t = table(3, 0, 1, 8, 1, 0x3F8);
        let spcr = intuence_spcr::parse(&t).unwrap();
        judge_setup(&spcr, 0, LineSetup::Keep);
    }

    // The crate's port rule and interface types are the ones its documentation gives, which S2's
    // judges read again.
    #[test]
    fn the_port_rule_is_the_documented_one() {
        for port in 0..=u16::MAX {
            assert_eq!(
                intuence_spcr::port_block_allowed(port),
                port_ok(port),
                "port {port:#x}"
            );
        }
    }

    #[test]
    fn the_16550_types_are_the_documented_ones() {
        for interface in 0..=u8::MAX {
            assert_eq!(
                intuence_spcr::is_16550(interface),
                compatible(2, interface),
                "interface {interface:#x}"
            );
        }
    }
}
