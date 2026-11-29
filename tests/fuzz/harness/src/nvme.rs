//! The kernel's NVMe parsers and decisions (`framekernel::nvme`; CLAUDE.md §33; TASKS items 59
//! and 171), fed what a controller hands the driver (TASKS item 153, the device parsers), in the
//! order the driver (`framekernel/src/storage.rs`) takes them.
//!
//! The input's first byte chooses what the rest is:
//!
//! 0. **The registers** (CAP, VS, CRTO, CC, CSTS and BAR 0's size), then the controller's MSI-X
//!    vectors, a Number of Queues completion's dword 0, the processor count, the MSI-X table's
//!    size and whether the capability is there, and CNTRLTYPE. Then a run of completions, fed to
//!    a queue pair of the size the driver gives it.
//! 1. **An Identify Controller page.**
//! 2. **An Active Namespace List,** after NN, the largest valid NSID.
//! 3. **An Identify Namespace page.**
//! 4. **A command and the marked partition,** for the guard every command passes, and a buffer
//!    for the PRPs. These are the kernel's own values, not the device's: the guard decides which
//!    disk a write may reach (the coordinating session's ruling Q3).
//!
//! A page is 4,096 bytes, zero-padded. Each run is judged by rules read again here from the
//! specifications and the module's documentation, not imported:
//!
//! - **N1:** nothing panics.
//! - **N2:** Identify Namespace is accepted exactly when NVM Command Set 1.3's fields allow it,
//!   and refused for the first rule it breaks in the documented order. An accepted namespace has
//!   a power-of-two block from 512 B to 64 KiB, and a size in bytes that fits in 64 bits.
//! - **N3:** a Namespace List yields its NSIDs strictly increasing, each from 1 to NN and below
//!   FFFFFFFEh, at most 1,024, with at most one refusal, last (Base 2.4 §4.6.2).
//! - **N4:** Identify Controller's fields are the bytes at their offsets (Base 2.4 Figure 338),
//!   and a text field is its longest printable prefix with the trailing spaces removed.
//! - **N5:** the registers decode to their fields (Base 2.4 Figure 36 and §3.1.4), and every
//!   decision taken from them keeps its documented bounds: the queue size, the ready waits, the
//!   doorbells that fit BAR 0, the per-processor queues and the interrupt queue.
//! - **N6:** a completion decodes to its fields (Base 2.4 Figures 98 and 99), and the queue pair
//!   takes one exactly when its phase tag matches, flips the phase exactly at the wrap, keeps its
//!   heads below its size and never hands out a slot when full (§4.2.4). A submission head the
//!   controller reports below the size is believed, as the module believes it. Base 2.4 implies it
//!   lies between the previous head and the tail; neither the driver, with one command
//!   outstanding a queue, nor N6 checks that.
//! - **G1:** the guard accepts exactly what TASKS item 171 and its documentation allow. On the
//!   admin queue: Identify, the two Create I/O Queue commands, and Set Features of Number of
//!   Queues, not saved. On an I/O queue: a Read; a Write or a Flush never to NSID 0h or the
//!   broadcast NSID FFFFFFFFh, which name no one namespace (Base 2.4 §3.2.1), whatever the
//!   partition says, and otherwise only on the marked partition's namespace; a Write only with
//!   every block inside the partition. No namespace has
//!   block 2^64 - 1 (NSZE is at most 2^64 - 1, so the last LBA is at most 2^64 - 2), so a run
//!   reaching it is never inside.
//! - **G2:** a Write the guard accepts names the marked partition's namespace and blocks inside
//!   it, and a Flush names that namespace; neither names NSID 0 or the broadcast NSID FFFFFFFFh,
//!   as `permitted`'s documentation promises. This is stated apart from G1, as the property that
//!   matters.
//! - **G3:** the PRPs cover exactly the transfer, in at most two pages, and PRP2 is dword-aligned
//!   (Base 2.4 §4.3.1). Memory pages are powers of two from 4 KiB, as CC.MPS gives them. A buffer
//!   in the address space's last page is refused, as the module refuses it.

use crate::devices::{Cursor, le};
use framekernel::nvme::{
    self, Capabilities, Command, Completion, ControllerInfo, NamespaceInfo, NamespaceRefusal,
    NoInterrupts, Queues, ReadyTimeouts, Refusal, ResetStep, ShutdownBlock, Writable,
};

/// Bytes in an Identify page and a Namespace List.
pub const PAGE: usize = 4096;
/// The choices of the input's first byte.
const SELECTORS: u8 = 5;
/// Bytes of one step of the completion run: a byte saying whether to submit first, then the
/// completion queue entry's four dwords.
const STEP: usize = 17;

fn bit(v: u64, n: u32) -> bool {
    (v >> n) & 1 != 0
}

fn field(v: u64, low: u32, bits: u32) -> u64 {
    (v >> low) & ((1 << bits) - 1)
}

// --- The registers, and the decisions taken from them (N5) ---

pub fn check_capabilities(raw: u64, cap: &Capabilities) {
    let expected = (
        field(raw, 0, 16) as u32 + 1,
        bit(raw, 16),
        field(raw, 24, 8) * 500,
        4u64 << field(raw, 32, 4),
        bit(raw, 37),
        bit(raw, 43),
        12 + field(raw, 48, 4) as u32,
        12 + field(raw, 52, 4) as u32,
        field(raw, 59, 2) as u8,
    );
    let got = (
        cap.max_entries,
        cap.contiguous,
        cap.timeout_ms,
        cap.doorbell_stride,
        cap.nvm,
        cap.io_command_sets,
        cap.min_page_shift,
        cap.max_page_shift,
        cap.ready_modes,
    );
    assert_eq!(got, expected, "N5: CAP {raw:#018x} decodes to its fields");
}

/// The ready waits as the documentation states them. CAP.TO is in 500 ms units, and the wait is
/// at least one unit. The rise waits CRTO.CRWMT instead, where the controller reports ready modes
/// and that is longer. The fall always waits CAP.TO.
pub fn check_ready(cap: &Capabilities, crto: u32, got: ReadyTimeouts) {
    let to = cap.timeout_ms.max(500);
    let crwmt = u64::from(crto & 0xFFFF) * 500;
    let enable = if cap.ready_modes != 0 {
        to.max(crwmt)
    } else {
        to
    };
    assert_eq!(
        (got.enable_ms, got.disable_ms),
        (enable, to),
        "N5: the ready waits for CAP.TO {} ms, CRMS {} and CRTO {crto:#010x}",
        cap.timeout_ms,
        cap.ready_modes
    );
}

fn check_reset(cc: u32, csts: u32) {
    let enabled = cc & 1 != 0;
    let ready_or_fatal = csts & 0b11 != 0;
    let expected = match (enabled, ready_or_fatal) {
        (false, _) => ResetStep::AwaitIdle,
        (true, true) => ResetStep::Clear,
        (true, false) => ResetStep::AwaitReady,
    };
    assert_eq!(
        nvme::before_reset(cc, csts),
        expected,
        "N5: the step before reset for CC {cc:#x} and CSTS {csts:#x}"
    );
    // CSTS.SHST is bits 3:2 and CSTS.ST bit 6 (Base 2.4 Figure 42).
    let shst = (csts >> 2) & 0b11;
    let subsystem = (csts >> 6) & 1 != 0;
    let enable = match (shst, subsystem) {
        (0, _) | (2, false) => None,
        (1, true) => Some(ShutdownBlock::Subsystem { complete: false }),
        (2, true) => Some(ShutdownBlock::Subsystem { complete: true }),
        (1, false) => Some(ShutdownBlock::ControllerInProgress),
        _ => Some(ShutdownBlock::Reserved),
    };
    let reset = enable.filter(|b| *b != ShutdownBlock::ControllerInProgress);
    assert_eq!(
        (
            nvme::shutdown_blocks_enable(csts),
            nvme::shutdown_blocks_reset(csts)
        ),
        (enable, reset),
        "N5: the shutdown blocks for CSTS {csts:#x}"
    );
}

/// Whether queue `q`'s doorbells lie inside BAR 0 (PCIe Transport 1.4 §3.1.2): its submission
/// tail at 1000h + 2q strides, its completion head one stride later, four bytes each.
fn doorbells_fit(q: u16, stride: u64, bar_size: u64) -> bool {
    u128::from(0x1000u64) + (2 * u128::from(q) + 1) * u128::from(stride) + 4 <= u128::from(bar_size)
}

/// `fits` must be the last queue whose doorbells fit: queue `fits` fits (unless it is 0, the
/// admin queue, which the count leaves out), and the next does not.
pub fn check_doorbell_queues(stride: u64, bar_size: u64, fits: u16) {
    assert!(
        (fits == 0 || doorbells_fit(fits, stride, bar_size))
            && fits
                .checked_add(1)
                .is_none_or(|next| !doorbells_fit(next, stride, bar_size)),
        "N5: {fits} I/O queues' doorbells counted in BAR 0 of {bar_size} bytes at stride {stride}"
    );
}

/// Every decision `storage.rs` takes from the registers, judged by its documentation. Returns
/// the I/O queues' size, if the controller allows one.
fn registers(c: &mut Cursor) -> Option<u16> {
    let raw = c.u64();
    let vs = c.u32();
    let crto = c.u32();
    let cc = c.u32();
    let csts = c.u32();
    let bar_size = c.u64();
    let vectors = c.u32();
    let allocated = c.u32();
    let online = usize::from(c.u16());
    let msix = c.u16();
    let has_msix = c.u8() & 1 != 0;
    let kind = c.u8();

    let cap = Capabilities::decode(raw);
    check_capabilities(raw, &cap);
    let version = nvme::version(vs);
    assert_eq!(
        version,
        ((vs >> 16) as u16, (vs >> 8) as u8, vs as u8),
        "N5: VS {vs:#010x} is major, minor and tertiary"
    );
    check_ready(&cap, crto, nvme::ready_timeouts(&cap, crto));
    check_reset(cc, csts);

    let cns = if version.0 >= 2 || cap.io_command_sets {
        Some(0x07)
    } else if version.0 == 1 && version.1 >= 1 {
        Some(0x02)
    } else {
        None
    };
    assert_eq!(
        nvme::active_list_cns(&cap, version),
        cns,
        "N5: the active list's CNS for version {version:?}"
    );
    let io = kind == 1 || (kind == 0 && (version.0, version.1) < (1, 4));
    assert_eq!(
        nvme::io_controller(kind, version),
        io,
        "N5: whether CNTRLTYPE {kind} at version {version:?} is an I/O controller"
    );

    let entries = nvme::io_queue_entries(&cap);
    let expected = (cap.max_entries >= 2).then(|| cap.max_entries.min(64) as u16);
    assert_eq!(
        entries, expected,
        "N5: an I/O queue's entries for MQES + 1 = {}",
        cap.max_entries
    );

    let stride = cap.doorbell_stride;
    for (q, completion) in [(0, false), (1, true), (u16::MAX, true)] {
        let expected = 0x1000 + (2 * u64::from(q) + u64::from(completion)) * stride;
        assert_eq!(
            nvme::doorbell(q, completion, stride),
            expected,
            "N5: queue {q}'s doorbell at stride {stride}"
        );
    }
    let fits = nvme::doorbell_queues(stride, bar_size);
    check_doorbell_queues(stride, bar_size, fits);
    for q in [fits, fits.saturating_add(1)] {
        assert_eq!(
            nvme::doorbells_fit(q, stride, bar_size),
            doorbells_fit(q, stride, bar_size),
            "N5: whether queue {q}'s doorbells fit BAR 0 of {bar_size} bytes"
        );
    }

    let (sqs, cqs) = nvme::allocated_queues(allocated);
    assert_eq!(
        (sqs, cqs),
        ((allocated & 0xFFFF) + 1, (allocated >> 16) + 1),
        "N5: Number of Queues' dword 0 {allocated:#010x} is NSQA and NCQA, zero-based"
    );
    let past_two = |n: u32| n.saturating_sub(2) as usize;
    let bound = online
        .min(past_two(vectors))
        .min(past_two(sqs))
        .min(past_two(cqs))
        .min(past_two(u32::from(fits)));
    assert_eq!(
        nvme::per_cpu_queues(online, vectors, sqs, cqs, fits),
        bound,
        "N5: the per-processor queues are the least of the controller's numbers less two"
    );
    let msix = has_msix.then_some(msix);
    check_interrupt_queue(
        sqs,
        cqs,
        fits,
        msix,
        nvme::interrupt_queue(sqs, cqs, fits, msix),
    );
    entries
}

pub fn check_interrupt_queue(
    sqs: u32,
    cqs: u32,
    fits: u16,
    msix: Option<u16>,
    got: Result<(), NoInterrupts>,
) {
    let possible = sqs >= 2 && cqs >= 2 && fits >= 2 && msix.is_some_and(|n| n >= 2);
    let named = match got {
        Ok(()) => possible,
        Err(NoInterrupts::OnePairAllocated { sqs: s, cqs: q }) => {
            (s, q) == (sqs, cqs) && (s < 2 || q < 2)
        }
        Err(NoInterrupts::OnePairDoorbells { bar_queues }) => bar_queues == fits && fits < 2,
        Err(NoInterrupts::Vectors(n)) => msix == Some(n) && n < 2,
        Err(NoInterrupts::NoMsix) => msix.is_none(),
    };
    assert!(
        named && (got.is_ok() == possible),
        "N5: the interrupt queue {got:?} for {sqs} and {cqs} queues, {fits} doorbells, MSI-X {msix:?}"
    );
}

// --- Completions and the queue pair (N6) ---

pub fn check_completion(w: [u32; 4], c: &Completion) {
    // Base 2.4 Figures 98 and 99: DW2 holds SQHD and SQID; DW3 holds the CID, the phase tag at
    // bit 16, and the status field from bit 17: SC in its bits 7:0, SCT in 10:8, DNR at 14.
    let status = w[3] >> 17;
    let expected = (
        w[0],
        w[2] as u16,
        (w[2] >> 16) as u16,
        w[3] as u16,
        (w[3] >> 16) & 1 != 0,
        status as u8,
        ((status >> 8) & 0b111) as u8,
        (status >> 14) & 1 != 0,
    );
    let got = (
        c.result,
        c.sq_head,
        c.sq_id,
        c.cid,
        c.phase,
        c.status.code,
        c.status.kind,
        c.status.final_,
    );
    assert_eq!(
        got, expected,
        "N6: the completion {w:08x?} decodes to its fields"
    );
    assert!(
        c.answers(c.sq_id, c.cid) && !c.answers(c.sq_id ^ 1, c.cid) && !c.answers(c.sq_id, !c.cid),
        "N6: a completion answers exactly its own queue and command"
    );
    assert_eq!(
        c.status.ok(),
        status & 0x7FF == 0,
        "N6: success is SCT 0 and SC 0"
    );
}

/// The host's side of one queue pair, as Base 2.4 §4.2.4 and the module's documentation give
/// it. One submission slot stays empty. A completion is new when its phase tag matches. The
/// expected phase flips each time the head wraps. A submission head the controller reports at
/// or past the size is not believed.
struct QueueModel {
    entries: u16,
    tail: u16,
    sq_head: u16,
    cq_head: u16,
    phase: bool,
}

/// The queue pair `q` of `entries` entries, fed `steps`, against the model.
fn run_queue(q: &mut Queues, entries: u16, steps: &[u8]) {
    let mut m = QueueModel {
        entries,
        tail: 0,
        sq_head: 0,
        cq_head: 0,
        phase: true,
    };
    for step in steps.chunks(STEP) {
        let mut c = Cursor::new(step);
        if c.u8() & 1 != 0 {
            let next = (m.tail + 1) % m.entries;
            let expected = (next != m.sq_head).then_some(m.tail);
            assert_eq!(q.submit(), expected, "N6: the submission slot");
            if expected.is_some() {
                m.tail = next;
            }
        }
        let w = [c.u32(), c.u32(), c.u32(), c.u32()];
        let completion = Completion::decode(w);
        check_completion(w, &completion);
        let new = completion.phase == m.phase;
        assert_eq!(
            q.complete(&completion),
            new,
            "N6: a completion is taken exactly when its phase tag matches"
        );
        if new {
            m.cq_head = (m.cq_head + 1) % m.entries;
            if m.cq_head == 0 {
                m.phase = !m.phase;
            }
            if completion.sq_head < m.entries {
                m.sq_head = completion.sq_head;
            }
        }
        assert_eq!(
            (q.sq_tail(), q.cq_head()),
            (m.tail, m.cq_head),
            "N6: the queue's indexes, of {entries} entries"
        );
    }
}

// --- Identify Controller (N4) ---

pub fn check_text(field: &[u8], got: &str) {
    let printable = field
        .iter()
        .take_while(|b| (0x20..0x7F).contains(*b))
        .count();
    let mut end = printable;
    while end > 0 && field[end - 1] == b' ' {
        end -= 1;
    }
    assert_eq!(
        got.as_bytes(),
        &field[..end],
        "N4: an Identify text field is its printable prefix without trailing spaces"
    );
}

pub fn check_controller(page: &[u8; PAGE], info: &ControllerInfo) {
    let got = (
        info.vendor,
        &info.serial[..],
        &info.model[..],
        &info.firmware[..],
        info.mdts,
        info.controller_type,
        info.namespaces,
    );
    let expected = (
        le(page, 0, 2) as u16,
        &page[4..24],
        &page[24..64],
        &page[64..72],
        page[77],
        page[111],
        le(page, 516, 4) as u32,
    );
    assert_eq!(
        got, expected,
        "N4: Identify Controller's fields at their offsets"
    );
}

fn controller(page: &[u8; PAGE]) {
    let info = nvme::identify_controller(page);
    check_controller(page, &info);
    for field in [&info.serial[..], &info.model[..], &info.firmware[..]] {
        check_text(field, nvme::text(field));
    }
    let name = match info.controller_type {
        0 => "not reported",
        1 => "an I/O controller",
        2 => "a discovery controller",
        3 => "an administrative controller",
        _ => "a reserved type",
    };
    assert_eq!(
        nvme::controller_type_name(info.controller_type),
        name,
        "N4: CNTRLTYPE's name"
    );
}

// --- The Namespace List (N3) ---

pub fn check_list(max: u32, page: &[u8; PAGE], got: &[Result<u32, u32>]) {
    let mut expected = Vec::new();
    let mut last = 0u32;
    for k in 0..PAGE / 4 {
        let nsid = le(page, 4 * k, 4) as u32;
        if nsid == 0 {
            break;
        }
        if nsid <= last || nsid > max || nsid >= 0xFFFF_FFFE {
            expected.push(Err(nsid));
            break;
        }
        expected.push(Ok(nsid));
        last = nsid;
    }
    assert_eq!(
        got, expected,
        "N3: the Namespace List's NSIDs under NN {max}"
    );
}

fn list(max: u32, page: &[u8; PAGE]) {
    let mut walk = nvme::active_namespaces(page, max);
    let got: Vec<Result<u32, u32>> = walk.by_ref().collect();
    assert!(walk.next().is_none(), "N3: the walk goes on after its end");
    check_list(max, page, &got);
}

// --- Identify Namespace (N2) ---

/// Identify Namespace as NVM Command Set 1.3's Figures 123 and 125 and the module's
/// documentation give it, the rules in their documented order.
fn namespace_rules(page: &[u8; PAGE]) -> Result<NamespaceInfo, NamespaceRefusal> {
    let blocks = le(page, 0, 8);
    if blocks == 0 {
        return Err(NamespaceRefusal::Inactive);
    }
    // NLBAF (byte 25) is zero-based; NULBAF (byte 82) counts the formats past the first 16.
    let formats = u16::from(page[25]) + 1 + u16::from(page[82]);
    let flbas = page[26];
    let mut index = u16::from(flbas & 0xF);
    if formats > 16 {
        index |= u16::from((flbas >> 5) & 0b11) << 4;
    }
    if index >= formats || index >= 64 {
        return Err(NamespaceRefusal::FormatIndex { index, formats });
    }
    let pit = page[29] & 0b111;
    if pit != 0 {
        return Err(NamespaceRefusal::ProtectionInformation(pit));
    }
    let lbaf = le(page, 128 + 4 * usize::from(index), 4);
    let metadata = (lbaf & 0xFFFF) as u16;
    if metadata != 0 {
        return Err(NamespaceRefusal::Metadata(metadata));
    }
    let lbads = ((lbaf >> 16) & 0xFF) as u8;
    if !(9..=16).contains(&lbads) {
        return Err(NamespaceRefusal::BlockSize(lbads));
    }
    if u128::from(blocks) << lbads > u128::from(u64::MAX) {
        return Err(NamespaceRefusal::TooLarge);
    }
    Ok(NamespaceInfo {
        blocks,
        block_size: 1 << lbads,
    })
}

pub fn check_namespace(page: &[u8; PAGE], got: Result<NamespaceInfo, NamespaceRefusal>) {
    assert_eq!(got, namespace_rules(page), "N2: Identify Namespace");
    if let Ok(ns) = got {
        assert!(
            ns.block_size.is_power_of_two()
                && (512..=65536).contains(&ns.block_size)
                && ns.blocks.checked_mul(u64::from(ns.block_size)).is_some(),
            "N2: an accepted namespace of {} blocks of {} bytes",
            ns.blocks,
            ns.block_size
        );
    }
}

fn namespace(page: &[u8; PAGE], memory_page: u64) {
    let got = nvme::usable_namespace(page);
    check_namespace(page, got);
    assert_eq!(
        nvme::identify_namespace(page),
        got.ok(),
        "N2: identify_namespace is usable_namespace's success"
    );
    if let Ok(ns) = got {
        assert_eq!(
            ns.block_fits_page(memory_page),
            u64::from(ns.block_size) <= memory_page,
            "N2: whether a block fits a {memory_page}-byte page"
        );
    }
}

// --- The guard and the PRPs (G1 to G3) ---

/// The guard's rules, as TASKS item 171 and `permitted`'s documentation state them.
fn guard_rules(c: &Command, admin: bool, writes: Option<Writable>) -> Result<(), Refusal> {
    const IDENTIFY: u8 = 0x06;
    const CREATE_IO_CQ: u8 = 0x05;
    const CREATE_IO_SQ: u8 = 0x01;
    const SET_FEATURES: u8 = 0x09;
    const FLUSH: u8 = 0x00;
    const WRITE: u8 = 0x01;
    const READ: u8 = 0x02;
    // Set Features' dword 10 for Number of Queues: FID 07h, with Save (bit 31) and the
    // reserved bits clear (Base 2.4 Figure 464).
    const NUMBER_OF_QUEUES: u32 = 0x07;
    if admin {
        return match c.opcode {
            IDENTIFY | CREATE_IO_CQ | CREATE_IO_SQ => Ok(()),
            SET_FEATURES if c.cdw10 == NUMBER_OF_QUEUES => Ok(()),
            SET_FEATURES => Err(Refusal::Feature { cdw10: c.cdw10 }),
            opcode => Err(Refusal::Opcode {
                admin: true,
                opcode,
            }),
        };
    }
    match c.opcode {
        READ => Ok(()),
        opcode @ (WRITE | FLUSH) => {
            if c.nsid == 0 || c.nsid == 0xFFFF_FFFF {
                return Err(Refusal::NotOneNamespace { nsid: c.nsid });
            }
            let Some(span) = writes else {
                return Err(Refusal::NotMarked { opcode });
            };
            if c.nsid != span.nsid {
                return Err(Refusal::OtherNamespace { nsid: c.nsid, span });
            }
            if opcode == FLUSH {
                return Ok(());
            }
            let (first, last) = write_blocks(c);
            if inside(first, last, span) {
                Ok(())
            } else {
                Err(Refusal::Outside {
                    first: first as u64,
                    last: last.min(u128::from(u64::MAX)) as u64,
                    span,
                })
            }
        }
        opcode => Err(Refusal::Opcode {
            admin: false,
            opcode,
        }),
    }
}

/// A Write's first and last block: SLBA in dwords 10 and 11, and NLB, zero-based, in bits 15:0
/// of dword 12 (NVM Command Set 1.3 §3.3.6). A partition's blocks run from its first to its
/// last, inclusive.
fn write_blocks(c: &Command) -> (u128, u128) {
    let first = u128::from(c.cdw10) | (u128::from(c.cdw11) << 32);
    (first, first + u128::from(c.cdw12 & 0xFFFF))
}

/// Whether blocks `first` to `last` all lie in `span`, and below block 2^64 - 1, which no
/// namespace has.
fn inside(first: u128, last: u128, span: Writable) -> bool {
    first >= u128::from(span.first) && last <= u128::from(span.last) && last < u128::from(u64::MAX)
}

pub fn check_guard(c: &Command, admin: bool, writes: Option<Writable>, got: Result<(), Refusal>) {
    assert_eq!(
        got,
        guard_rules(c, admin, writes),
        "G1: the guard on {c:?} (admin {admin}) with {writes:?}"
    );
}

/// G2: what the guard lets through to an I/O queue that changes a namespace.
pub fn check_guard_safety(
    c: &Command,
    admin: bool,
    writes: Option<Writable>,
    got: Result<(), Refusal>,
) {
    if got.is_err() || admin || !matches!(c.opcode, 0x00 | 0x01) {
        return;
    }
    let span = writes.expect("G2: a write or flush passed with no marked partition");
    assert!(
        c.nsid == span.nsid && c.nsid != 0 && c.nsid != 0xFFFF_FFFF,
        "G2: a write or flush to namespace {:#x} passed, with the partition on {:#x}",
        c.nsid,
        span.nsid
    );
    if c.opcode == 0x01 {
        let (first, last) = write_blocks(c);
        assert!(
            inside(first, last, span),
            "G2: a write to blocks {first}-{last} passed outside {span:?}"
        );
    }
}

pub fn check_contains(span: Writable, lba: u64, blocks: u64, got: bool) {
    let last = (u128::from(lba) + u128::from(blocks)).checked_sub(1);
    let expected = blocks > 0 && last.is_some_and(|last| inside(u128::from(lba), last, span));
    assert_eq!(
        got, expected,
        "G1: whether {span:?} contains {blocks} blocks from {lba}"
    );
}

fn check_words(c: &Command) {
    let mut expected = [0u32; 16];
    expected[0] = u32::from(c.opcode) | (u32::from(c.cid) << 16);
    expected[1] = c.nsid;
    expected[6] = c.prp1 as u32;
    expected[7] = (c.prp1 >> 32) as u32;
    expected[8] = c.prp2 as u32;
    expected[9] = (c.prp2 >> 32) as u32;
    expected[10] = c.cdw10;
    expected[11] = c.cdw11;
    expected[12] = c.cdw12;
    assert_eq!(
        c.to_words(),
        expected,
        "G1: the submission entry's dwords (Base 2.4 §4.1)"
    );
}

pub fn check_prps(phys: u64, len: u64, page: u64, got: Option<(u64, u64)>) {
    let refused = len == 0 || !phys.is_multiple_of(4) || !page.is_power_of_two();
    let (p, l, size) = (u128::from(phys), u128::from(len), u128::from(page.max(1)));
    // The start of the page after the one `phys` lies in.
    let next = (p / size + 1) * size;
    match got {
        Some((prp1, prp2)) => {
            assert!(!refused, "G3: PRPs for a transfer the rules refuse");
            assert_eq!(prp1, phys, "G3: PRP1 is the buffer's address");
            if prp2 == 0 {
                assert!(p + l <= next, "G3: one PRP for a transfer past its page");
            } else {
                assert!(
                    u128::from(prp2) == next
                        && prp2.is_multiple_of(4)
                        && p + l > next
                        && p + l <= next + size,
                    "G3: PRP2 {prp2:#x} for {len} bytes at {phys:#x} in {page}-byte pages"
                );
            }
        }
        None => {
            // Beside the rules' refusals: more than two pages, or a transfer or a first page
            // that reaches the end of the address space.
            let max = u128::from(u64::MAX);
            assert!(
                refused || p + l > next + size || p + l > max || next > max,
                "G3: no PRPs for {len} bytes at {phys:#x}, which fit two {page}-byte pages"
            );
        }
    }
}

fn command(c: &mut Cursor) -> Command {
    let built = c.u8();
    let opcode = c.u8();
    let cid = c.u16();
    let nsid = c.u32();
    let prp1 = c.u64();
    let prp2 = c.u64();
    let (cdw10, cdw11, cdw12) = (c.u32(), c.u32(), c.u32());
    let one_up = |v: u32| (v as u16).max(1);
    // Half the time a command the driver's own constructors build, with their documented
    // ranges respected; otherwise any entry at all.
    match built % 16 {
        0 => Command::identify(cid, cdw10 as u8, nsid, prp1),
        1 => Command::create_io_cq(cid, cdw10 as u16, one_up(cdw11), prp1),
        2 => Command::create_io_cq_with_interrupts(
            cid,
            cdw10 as u16,
            one_up(cdw11),
            cdw12 as u16,
            prp1,
        ),
        3 => Command::create_io_sq(cid, cdw10 as u16, one_up(cdw11), cdw12 as u16, prp1),
        n @ (4 | 5) => {
            let blocks = (cdw12 & 0xFFFF) + 1;
            let lba = u64::from(cdw10) | (u64::from(cdw11) << 32);
            let c = Command::transfer(n == 4, cid, nsid, lba, blocks, (prp1, prp2));
            assert_eq!(
                (c.cdw10, c.cdw11, c.cdw12),
                (cdw10, cdw11, blocks - 1),
                "G1: Read and Write carry SLBA and a zero-based NLB"
            );
            c
        }
        6 => Command::set_number_of_queues(cid, one_up(cdw10), one_up(cdw11)),
        7 => Command::flush(cid, nsid),
        _ => Command {
            opcode,
            cid,
            nsid,
            prp1,
            prp2,
            cdw10,
            cdw11,
            cdw12,
        },
    }
}

fn guard(c: &mut Cursor) {
    let admin = c.u8() & 1 != 0;
    let marked = c.u8() & 1 != 0;
    let span = Writable {
        nsid: c.u32(),
        first: c.u64(),
        last: c.u64(),
    };
    let writes = marked.then_some(span);
    let cmd = command(c);
    check_words(&cmd);
    let got = nvme::permitted(&cmd, admin, writes);
    check_guard(&cmd, admin, writes, got);
    check_guard_safety(&cmd, admin, writes, got);
    let (lba, blocks) = (c.u64(), c.u64());
    check_contains(span, lba, blocks, span.contains(lba, blocks));
    let (phys, len) = (c.u64(), c.u64());
    let shift = c.u8();
    let page = if shift & 0x80 != 0 {
        c.u64().max(4096)
    } else {
        1u64 << (12 + shift % 16)
    };
    check_prps(phys, len, page, nvme::prps(phys, len, page));
}

/// One input, as its first byte chooses.
pub fn exercise(data: &[u8]) {
    let mut c = Cursor::new(data);
    match c.u8() % SELECTORS {
        0 => {
            if let Some(entries) = registers(&mut c) {
                run_queue(&mut Queues::new(entries), entries, c.rest());
            }
        }
        1 => controller(&c.bytes()),
        2 => {
            let max = c.u32();
            list(max, &c.bytes());
        }
        3 => {
            let memory_page = 1u64 << (c.u8() % 64);
            namespace(&c.bytes(), memory_page);
        }
        _ => guard(&mut c),
    }
}

// --- Seeds ---

fn page_with(fields: &[(usize, &[u8])]) -> Vec<u8> {
    let mut page = vec![0u8; PAGE];
    for (at, bytes) in fields {
        page[*at..*at + bytes.len()].copy_from_slice(bytes);
    }
    page
}

/// Registers like those of QEMU's controller and of a bare-metal one: CAP with MQES, CQR, TO,
/// DSTRD, CSS (NVM, and IOCSS where asked), MPSMIN 0, MPSMAX 4 and CRMS; VS 2.0; and the rest
/// of selector 0's fields, then the completions.
fn registers_seed(
    mqes: u64,
    dstrd: u64,
    iocss: bool,
    crms: u64,
    completions: &[[u32; 4]],
) -> Vec<u8> {
    let cap = mqes
        | (1 << 16)
        | (0x0F << 24)
        | (dstrd << 32)
        | (1 << 37)
        | (u64::from(iocss) << 43)
        | (4 << 52)
        | (crms << 59);
    let mut s = vec![0u8];
    s.extend(cap.to_le_bytes());
    s.extend(0x0002_0000u32.to_le_bytes()); // VS 2.0
    s.extend(0x0000_0010u32.to_le_bytes()); // CRTO: CRWMT 16 units
    s.extend(1u32.to_le_bytes()); // CC.EN
    s.extend(1u32.to_le_bytes()); // CSTS.RDY
    s.extend((16u64 << 10).to_le_bytes()); // BAR 0: 16 KiB
    s.extend(9u32.to_le_bytes()); // MSI-X vectors
    s.extend(0x0003_0003u32.to_le_bytes()); // four of each allocated
    s.extend(8u16.to_le_bytes()); // processors
    s.extend(9u16.to_le_bytes()); // MSI-X table entries
    s.push(1); // the MSI-X capability is there
    s.push(1); // CNTRLTYPE 1
    for (n, w) in completions.iter().enumerate() {
        s.push(u8::from(n % 2 == 0));
        for d in w {
            s.extend(d.to_le_bytes());
        }
    }
    s
}

/// Completions for commands 0 to `n` - 1 of queue 1, the submission head moving with them,
/// with the phase tag set: past the queue's first pass, they are no longer new.
fn completions(n: u16) -> Vec<[u32; 4]> {
    (0..n)
        .map(|k| [0, 0, (1 << 16) | u32::from(k + 1), (1 << 16) | u32::from(k)])
        .collect()
}

/// An Identify Namespace input: `blocks` blocks, the format at `index` of `nlbaf` + 1 +
/// `nulbaf` listed, with blocks of 2^`lbads` bytes.
fn namespace_seed(blocks: u64, nlbaf: u8, nulbaf: u8, index: u8, lbads: u8) -> Vec<u8> {
    let flbas = (index & 0xF) | ((index >> 4) << 5);
    let lbaf = u32::from(lbads) << 16;
    let mut s = vec![3u8, 12];
    s.extend(page_with(&[
        (0, &blocks.to_le_bytes()),
        (25, &[nlbaf]),
        (26, &[flbas]),
        (82, &[nulbaf]),
        (128 + 4 * usize::from(index), &lbaf.to_le_bytes()),
    ]));
    s
}

/// A guard input: a command built by constructor `built`, the marked partition blocks 2,048 to
/// 4,095 of namespace 1, and a 1 KiB buffer in 4 KiB pages (4 KiB << 0).
fn guard_seed(admin: bool, built: u8, nsid: u32, cdw: [u32; 3]) -> Vec<u8> {
    let mut s = vec![4u8, u8::from(admin), 1];
    s.extend(1u32.to_le_bytes());
    s.extend(2048u64.to_le_bytes());
    s.extend(4095u64.to_le_bytes());
    s.push(built);
    s.push(0x01);
    s.extend(3u16.to_le_bytes());
    s.extend(nsid.to_le_bytes());
    s.extend(0x10_0000u64.to_le_bytes());
    s.extend(0u64.to_le_bytes());
    for d in cdw {
        s.extend(d.to_le_bytes());
    }
    s.extend(2048u64.to_le_bytes());
    s.extend(8u64.to_le_bytes());
    s.extend(0x10_0F00u64.to_le_bytes());
    s.extend(0x400u64.to_le_bytes());
    s.push(0);
    s
}

/// The committed seeds: three controllers' registers with completion runs, a controller page,
/// a Namespace List, three namespaces, and guard inputs for each opcode the driver sends.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut seeds = vec![
        registers_seed(0x3FF, 0, false, 0, &completions(4)),
        registers_seed(63, 2, true, 1, &completions(70)),
        registers_seed(1, 15, false, 3, &completions(3)),
    ];
    let mut controller = vec![1u8];
    controller.extend(page_with(&[
        (0, &0x1B36u16.to_le_bytes()),
        (4, b"seed-serial         "),
        (24, b"QEMU NVMe Ctrl                          "),
        (64, b"8.2.0   "),
        (77, &[7]),
        (80, &0x0001_0400u32.to_le_bytes()),
        (111, &[1]),
        (516, &256u32.to_le_bytes()),
    ]));
    seeds.push(controller);
    let mut list = vec![2u8];
    list.extend(16u32.to_le_bytes());
    let nsids: Vec<u8> = [1u32, 2, 5, 16]
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    list.extend(page_with(&[(0, &nsids)]));
    seeds.push(list);
    seeds.push(namespace_seed(0x10_0000, 0, 0, 0, 9));
    seeds.push(namespace_seed(0x4000, 1, 0, 1, 12));
    seeds.push(namespace_seed(0x10, 15, 4, 0x13, 12));
    // A write inside the marked partition and one past it, a flush, an Identify, and Set
    // Features of Number of Queues.
    seeds.push(guard_seed(false, 4, 1, [2048, 0, 7]));
    seeds.push(guard_seed(false, 4, 1, [4090, 0, 15]));
    seeds.push(guard_seed(false, 7, 1, [0, 0, 0]));
    seeds.push(guard_seed(true, 0, 0, [1, 0, 0]));
    seeds.push(guard_seed(true, 6, 0, [4, 4, 0]));
    seeds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_seeds_are_current() {
        crate::devices::check_seeds("nvme", &seeds());
    }

    #[test]
    fn every_seed_runs_clean_and_reaches_its_path() {
        let s = seeds();
        for seed in &s {
            exercise(seed);
        }
        assert_eq!(registers(&mut Cursor::new(&s[0][1..])), Some(64));
        assert_eq!(registers(&mut Cursor::new(&s[2][1..])), Some(2));
        let list: [u8; PAGE] = s[4][5..].try_into().unwrap();
        assert_eq!(nvme::active_namespaces(&list, 16).count(), 4);
        let block = |n: usize| {
            let page: [u8; PAGE] = s[n][2..].try_into().unwrap();
            nvme::usable_namespace(&page).map(|ns| ns.block_size)
        };
        assert_eq!(
            (block(5), block(6), block(7)),
            (Ok(512), Ok(4096), Ok(4096))
        );
        let mut c = Cursor::new(&s[8][1..]);
        let (admin, marked) = (c.u8() & 1 != 0, c.u8() & 1 != 0);
        let span = Writable {
            nsid: c.u32(),
            first: c.u64(),
            last: c.u64(),
        };
        assert!(!admin && marked && span.nsid == 1);
        let write = command(&mut c);
        assert!(nvme::permitted(&write, false, Some(span)).is_ok());
        let mut c = Cursor::new(&s[9][1..]);
        c.bytes::<22>();
        let past = command(&mut c);
        assert!(matches!(
            nvme::permitted(&past, false, Some(span)),
            Err(Refusal::Outside { .. })
        ));
    }

    #[test]
    fn short_and_empty_inputs_are_whole_ones() {
        for n in 0..SELECTORS {
            exercise(&[n]);
            exercise(&[n, 0xFF, 0xFF, 0xFF]);
        }
        exercise(&[]);
    }

    #[test]
    fn the_guard_rules_refuse_what_171_forbids() {
        let span = Writable {
            nsid: 1,
            first: 100,
            last: 199,
        };
        let outside = Command::transfer(true, 0, 1, 199, 2, (0, 0));
        assert!(matches!(
            guard_rules(&outside, false, Some(span)),
            Err(Refusal::Outside {
                first: 199,
                last: 200,
                ..
            })
        ));
        assert!(guard_rules(&Command::flush(0, 0xFFFF_FFFF), false, Some(span)).is_err());
        let broadcast = Writable {
            nsid: 0xFFFF_FFFF,
            ..span
        };
        let flush = Command::flush(0, 0xFFFF_FFFF);
        assert_eq!(
            guard_rules(&flush, false, Some(broadcast)),
            Err(Refusal::NotOneNamespace { nsid: 0xFFFF_FFFF })
        );
        check_guard(
            &flush,
            false,
            Some(broadcast),
            nvme::permitted(&flush, false, Some(broadcast)),
        );
        let format = Command {
            opcode: 0x80,
            ..Command::default()
        };
        assert!(guard_rules(&format, true, Some(span)).is_err());
        let saved = Command {
            cdw10: (1 << 31) | 0x07,
            ..Command::set_number_of_queues(0, 4, 4)
        };
        assert!(guard_rules(&saved, true, None).is_err());
        let unmarked = Command::transfer(true, 0, 1, 150, 1, (0, 0));
        assert!(guard_rules(&unmarked, false, None).is_err());
        check_guard(
            &outside,
            false,
            Some(span),
            nvme::permitted(&outside, false, Some(span)),
        );
        for (lba, blocks) in [(u64::MAX, 1), (199, 1), (199, 0), (0, 0), (u64::MAX, 0)] {
            check_contains(span, lba, blocks, span.contains(lba, blocks));
        }
    }

    #[test]
    fn the_queue_model_follows_a_full_wrap() {
        let mut steps = Vec::new();
        for k in 0..10u32 {
            steps.push(1);
            let phase = u32::from(!(4..8).contains(&k));
            for d in [0, 0, (k + 1) % 4, (phase << 16) | k] {
                steps.extend(d.to_le_bytes());
            }
        }
        run_queue(&mut Queues::new(4), 4, &steps);
    }

    #[test]
    fn the_prp_judge_holds_at_the_edges() {
        for (phys, len, page) in [
            (0x1000, 0x1000, 0x1000),
            (0x1F00, 0x200, 0x1000),
            (0x1F00, 0x1101, 0x1000),
            (u64::MAX - 0xFFB, 4, 0x1000),
            (0x1002, 8, 0x1000),
            (0, 8, 0),
            (0, 8, 3),
        ] {
            check_prps(phys, len, page, nvme::prps(phys, len, page));
        }
    }

    // Each judge, given a value that does not match its bytes, fails.
    #[test]
    #[should_panic(expected = "N2")]
    fn a_namespace_refused_for_a_later_rule_fails_n2() {
        let mut page = [0u8; PAGE];
        page[0] = 1;
        page[29] = 1; // protection information, before
        page[128] = 1; // metadata, which it is not refused for
        check_namespace(&page, Err(NamespaceRefusal::Metadata(1)));
    }

    #[test]
    #[should_panic(expected = "N3")]
    fn an_nsid_past_nn_kept_fails_n3() {
        let mut page = [0u8; PAGE];
        page[..4].copy_from_slice(&9u32.to_le_bytes());
        check_list(8, &page, &[Ok(9)]);
    }

    #[test]
    #[should_panic(expected = "N4")]
    fn a_text_field_with_its_trailing_spaces_fails_n4() {
        check_text(b"ab  ", "ab  ");
    }

    #[test]
    #[should_panic(expected = "N4")]
    fn a_wrong_vendor_fails_n4() {
        let page = [0u8; PAGE];
        let mut info = nvme::identify_controller(&page);
        info.vendor = 1;
        check_controller(&page, &info);
    }

    #[test]
    #[should_panic(expected = "N5")]
    fn a_rise_shorter_than_crwmt_fails_n5() {
        let cap = Capabilities::decode(1 << 59);
        check_ready(
            &cap,
            4,
            ReadyTimeouts {
                enable_ms: 500,
                disable_ms: 500,
            },
        );
    }

    #[test]
    #[should_panic(expected = "N5")]
    fn a_doorbell_count_one_too_many_fails_n5() {
        let stride = 4;
        let bar = 0x1000 + 3 * 4 + 4; // queue 1's doorbells end exactly here
        check_doorbell_queues(stride, bar, nvme::doorbell_queues(stride, bar));
        check_doorbell_queues(stride, bar, 2);
    }

    #[test]
    #[should_panic(expected = "N5")]
    fn an_interrupt_queue_without_msix_fails_n5() {
        check_interrupt_queue(4, 4, 4, None, Ok(()));
    }

    #[test]
    #[should_panic(expected = "N6")]
    fn a_wrong_phase_fails_n6() {
        let w = [0, 0, 0, 1 << 16];
        let mut c = Completion::decode(w);
        c.phase = false;
        check_completion(w, &c);
    }

    #[test]
    #[should_panic(expected = "G1")]
    fn a_write_judged_against_a_narrower_partition_fails_g1() {
        let span = Writable {
            nsid: 1,
            first: 100,
            last: 199,
        };
        let write = Command::transfer(true, 0, 1, 150, 50, (0x1000, 0));
        let narrower = Writable { last: 198, ..span };
        check_guard(&write, false, Some(narrower), Ok(()));
    }

    #[test]
    #[should_panic(expected = "G2")]
    fn a_write_outside_the_partition_let_through_fails_g2() {
        let span = Writable {
            nsid: 1,
            first: 100,
            last: 199,
        };
        let write = Command::transfer(true, 0, 1, 199, 2, (0x1000, 0));
        check_guard_safety(&write, false, Some(span), Ok(()));
    }

    #[test]
    #[should_panic(expected = "G2")]
    fn a_broadcast_flush_let_through_fails_g2() {
        let span = Writable {
            nsid: 0xFFFF_FFFF,
            first: 0,
            last: 9,
        };
        check_guard_safety(&Command::flush(0, 0xFFFF_FFFF), false, Some(span), Ok(()));
    }

    // The review's B1: a run whose last block is 2^64 - 1, in a partition reaching it.
    #[test]
    fn a_run_to_the_last_block_is_refused_by_both_judges() {
        let span = Writable {
            nsid: 1,
            first: 0,
            last: u64::MAX,
        };
        let write = Command {
            cdw10: u32::MAX,
            cdw11: u32::MAX,
            ..Command::transfer(true, 0, 1, 0, 1, (0, 0))
        };
        let got = nvme::permitted(&write, false, Some(span));
        assert!(matches!(got, Err(Refusal::Outside { .. })));
        check_guard(&write, false, Some(span), got);
        check_guard_safety(&write, false, Some(span), got);
        check_contains(span, u64::MAX, 1, span.contains(u64::MAX, 1));
        check_contains(span, u64::MAX - 1, 1, span.contains(u64::MAX - 1, 1));
    }

    #[test]
    #[should_panic(expected = "G3")]
    fn a_second_prp_at_the_wrong_page_fails_g3() {
        check_prps(0x1F00, 0x200, 0x1000, Some((0x1F00, 0x3000)));
    }
}
