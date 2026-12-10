//! R&D item 4, an experiment never merged: what SHA-256 over one page costs in the kernel's
//! integer code, and what it costs with the SHA extensions in ring 3.
//!
//! - **Ring 0:** `vnbf_merkle::leaf_hash` over one 4 KiB page, the hash CL66 pays at a page's
//!   first touch, [`SAMPLES`] times on the boot processor, with interrupts off for each sample.
//! - **Ring 3:** `proof_programs::sha`, SHA-256 with the SHA extensions over the same leaf,
//!   padded to 65 blocks, [`HASHES`] times in each of [`RUNS`] runs, each hash timed in ring 3
//!   into counts of 64 ticks. The kernel compares the program's digest with `leaf_hash`'s: a
//!   different digest voids the run's figures.
//!
//! Under QEMU's software processor, which CPUID's hypervisor leaf names, each runs
//! [`UNDER_TCG`] times only: a check that the code runs, never a figure. It prints figures and
//! proves nothing: it records no proof and changes no verdict.

use alloc::vec::Vec;
use core::fmt::Write;

use intuence_frame::proof_programs::{self, DATA};

use super::{CODE, Image, LIMITS, STACK, await_end};
use crate::console::Console;
use crate::cpu::{self, CpuIndex, TscFence};
use crate::paging::PAGE;
use crate::process::{Ending, Process};

/// Samples of `leaf_hash` in ring 0.
const SAMPLES: usize = 1_000;
/// Hashes in one ring-3 run.
const HASHES: u64 = 1_000;
/// Ring-3 runs a boot.
const RUNS: usize = 3;
/// Samples, or hashes in a run, under QEMU's software processor.
const UNDER_TCG: usize = 3;
/// The ring-3 program's counts: 64 ticks each, the last for every longer hash.
const BUCKETS: usize = 240;
/// Ticks in one count.
const WIDTH: u64 = 64;
/// Where the program reads the padded message, and how many 64-byte blocks it is.
const MESSAGE: u64 = DATA + 0x1000;
const BLOCKS: u64 = 65;

/// Whether the hypervisor CPUID names is QEMU's software processor ("TCGTCGTCGTCG").
fn under_tcg() -> bool {
    if cpu::cpuid(1)[2] & (1 << 31) == 0 {
        return false;
    }
    let [_, b, c, d] = cpu::cpuid(0x4000_0000);
    let mut name = [0u8; 12];
    for (at, word) in name.as_chunks_mut::<4>().0.iter_mut().zip([b, c, d]) {
        at.copy_from_slice(&word.to_le_bytes());
    }
    &name == b"TCGTCGTCGTCG"
}

/// `len` zero bytes on the heap, which the boot stack (32 KiB) has no room for.
fn zeros(len: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).ok()?;
    bytes.resize(len, 0);
    Some(bytes)
}

/// The page every measurement hashes: a fixed pattern, as the loader's is.
fn page() -> Option<Vec<u8>> {
    let mut page = zeros(PAGE as usize)?;
    for (i, byte) in page.iter_mut().enumerate() {
        *byte = ((i + 9) as u8).wrapping_mul(31).wrapping_add(7);
    }
    Some(page)
}

/// `ticks` in tenths of a nanosecond.
fn tenths(ticks: u64, tsc_hz: u64) -> u64 {
    u64::try_from(u128::from(ticks) * 10_000_000_000 / u128::from(tsc_hz.max(1)))
        .unwrap_or(u64::MAX)
}

/// Writes `ticks` as `N.N ns`.
fn ns(com1: &mut Console, ticks: u64, tsc_hz: u64) {
    let t = tenths(ticks, tsc_hz);
    let _ = write!(com1, "{}.{} ns", t / 10, t % 10);
}

/// Times SHA-256 over one page in ring 0 and in ring 3, and prints what it found.
pub(crate) fn time_hashes(com1: &mut Console, bsp: CpuIndex, tsc_hz: u64) {
    let tcg = under_tcg();
    let leaf7 = if cpu::cpuid(0)[0] >= 7 {
        cpu::cpuid_subleaf(7, 0)[1]
    } else {
        0
    };
    let _ = writeln!(
        com1,
        "intuence-kernel: speed: R&D item 4, never merged: on {}, TSC {} Hz; SHA extensions {}; under QEMU's software processor: {tcg}",
        bsp.named(),
        tsc_hz,
        if leaf7 & (1 << 29) != 0 {
            "reported"
        } else {
            "not reported"
        }
    );
    let Some(page) = page() else {
        let _ = writeln!(com1, "intuence-kernel: speed: no memory for the page");
        return;
    };
    let digest = vnbf_merkle::leaf_hash(0, &page);
    ring0(com1, &page, &digest, tcg, tsc_hz);
    ring3(com1, bsp, &page, &digest, tcg, tsc_hz);
}

/// `leaf_hash` over the page, in ring 0, interrupts off for each sample.
fn ring0(com1: &mut Console, page: &[u8], digest: &[u8; 32], tcg: bool, tsc_hz: u64) {
    let count = if tcg { UNDER_TCG } else { SAMPLES };
    let mut samples: Vec<u64> = Vec::new();
    if samples.try_reserve_exact(count).is_err() {
        let _ = writeln!(com1, "intuence-kernel: speed: no memory for the samples");
        return;
    }
    let fence = TscFence::detect();
    let mut good = true;
    // A first pass that is not kept, so that the code, the page and the tables are in the caches.
    for _ in 0..count / 10 {
        good &= vnbf_merkle::leaf_hash(0, core::hint::black_box(page)) == *digest;
    }
    for _ in 0..count {
        let (ticks, same) = cpu::without_interrupts(|| {
            let start = fence.before();
            let hash = vnbf_merkle::leaf_hash(0, core::hint::black_box(page));
            let end = fence.after();
            (end.wrapping_sub(start), hash == *digest)
        });
        good &= same;
        samples.push(ticks);
    }
    let mut stamps: Vec<u64> = Vec::new();
    if stamps.try_reserve_exact(count).is_ok() {
        for _ in 0..count {
            stamps.push(cpu::without_interrupts(|| {
                let start = fence.before();
                fence.after().wrapping_sub(start)
            }));
        }
        stamps.sort_unstable();
    }
    samples.sort_unstable();
    let at = |sorted: &[u64], per_thousand: usize| {
        let rank = (sorted.len() * per_thousand).div_ceil(1000).max(1);
        sorted.get(rank - 1).copied().unwrap_or(0)
    };
    let _ = write!(
        com1,
        "intuence-kernel: speed: leaf_hash over one page, ring 0, interrupts off: {count} samples, every digest right: {good}; ticks p50 {} p95 {} p99 {} min {} max {}; the stamps' p50 {} ticks; p50 ",
        at(&samples, 500),
        at(&samples, 950),
        at(&samples, 990),
        samples.first().copied().unwrap_or(0),
        samples.last().copied().unwrap_or(0),
        at(&stamps, 500),
    );
    ns(com1, at(&samples, 500), tsc_hz);
    let _ = write!(com1, " p95 ");
    ns(com1, at(&samples, 950), tsc_hz);
    let _ = write!(com1, " p99 ");
    ns(com1, at(&samples, 990), tsc_hz);
    let _ = writeln!(com1);
}

/// The leaf of page 0 padded as FIPS 180-4 §5.1.1 says: 0x00, the index, the page, 0x80, zeros,
/// and the length in bits, big-endian, to [`BLOCKS`] blocks.
fn padded(page: &[u8]) -> Option<Vec<u8>> {
    let mut message = zeros((BLOCKS * 64) as usize)?;
    let length = 1 + 8 + page.len();
    if let Some(at) = message.get_mut(9..length) {
        at.copy_from_slice(page);
    }
    if let Some(at) = message.get_mut(length) {
        *at = 0x80;
    }
    let bits = (length as u64 * 8).to_be_bytes();
    if let Some(at) = message.get_mut((BLOCKS * 64) as usize - 8..) {
        at.copy_from_slice(&bits);
    }
    Some(message)
}

/// The processor lacks SHA, SSE4.1 or SSSE3: the program said so and ran no hash.
struct Lacks;

/// What one ring-3 run found: the sum of the hashes' ticks, the digest, and the counts.
type Figures = (u64, [u8; 32], [u32; BUCKETS]);

/// One run of the ring-3 program, `hashes` hashes.
fn run(bsp: CpuIndex, tsc_hz: u64, message: &[u8], hashes: u64) -> Option<Result<Figures, Lacks>> {
    let image = Image::new(LIMITS, proof_programs::sha())?;
    image.write_u64(DATA + 8, hashes)?;
    image.write_u64(DATA + 0x10, BLOCKS)?;
    image.write(MESSAGE, message)?;
    let process = image.finish()?;
    let started = Process::start_thread_pinned(&process, bsp, CODE, STACK + PAGE, 0).is_ok();
    if !(started && await_end(&process, tsc_hz, 20)) {
        return None;
    }
    match process.ending() {
        Some(Ending::Exited(0)) => {}
        Some(Ending::Exited(2)) => return Some(Err(Lacks)),
        _ => return None,
    }
    let reports = process.reports();
    let (&sum, rest) = reports.split_first()?;
    let (words, packed) = rest.split_at_checked(4)?;
    if packed.len() != BUCKETS / 2 {
        return None;
    }
    let mut digest = [0u8; 32];
    for (eight, word) in digest.as_chunks_mut::<8>().0.iter_mut().zip(words) {
        let (low, high) = (*word as u32, (*word >> 32) as u32);
        eight[..4].copy_from_slice(&low.to_be_bytes());
        eight[4..].copy_from_slice(&high.to_be_bytes());
    }
    let mut counts = [0u32; BUCKETS];
    for (pair, value) in counts.as_chunks_mut::<2>().0.iter_mut().zip(packed) {
        pair[0] = *value as u32;
        pair[1] = (*value >> 32) as u32;
    }
    Some(Ok((sum, digest, counts)))
}

/// The count's lower bound in ticks at which the hashes reach `per_thousand` of `hashes`.
fn bound(counts: &[u32; BUCKETS], hashes: u64, per_thousand: u64) -> u64 {
    let rank = (hashes * per_thousand).div_ceil(1000).max(1);
    let mut seen = 0u64;
    for (i, &c) in counts.iter().enumerate() {
        seen += u64::from(c);
        if seen >= rank {
            return i as u64 * WIDTH;
        }
    }
    (BUCKETS as u64 - 1) * WIDTH
}

/// The ring-3 program, [`RUNS`] times.
fn ring3(
    com1: &mut Console,
    bsp: CpuIndex,
    page: &[u8],
    digest: &[u8; 32],
    tcg: bool,
    tsc_hz: u64,
) {
    let hashes = if tcg { UNDER_TCG as u64 } else { HASHES };
    let Some(message) = padded(page) else {
        let _ = writeln!(com1, "intuence-kernel: speed: no memory for the message");
        return;
    };
    for n in 1..=RUNS {
        match run(bsp, tsc_hz, &message, hashes) {
            None => {
                let _ = writeln!(
                    com1,
                    "intuence-kernel: speed: SHA extensions, ring 3: run {n} did not complete"
                );
            }
            Some(Err(Lacks)) => {
                let _ = writeln!(
                    com1,
                    "intuence-kernel: speed: SHA extensions, ring 3: the processor lacks SHA, SSE4.1 or SSSE3"
                );
                return;
            }
            Some(Ok((sum, got, counts))) => {
                let right = got == *digest;
                let _ = write!(
                    com1,
                    "intuence-kernel: speed: SHA extensions, ring 3: run {n} on {}: {hashes} hashes of one page's leaf (65 blocks), digest right: {right}; mean {} ticks (",
                    bsp.named(),
                    sum / hashes
                );
                ns(com1, sum / hashes, tsc_hz);
                let _ = write!(com1, "); counts of {WIDTH} ticks, lower bounds:");
                for (per_thousand, name) in [(500, "p50"), (950, "p95"), (990, "p99")] {
                    let b = bound(&counts, hashes, per_thousand);
                    let _ = write!(com1, " {name} {b} (");
                    ns(com1, b, tsc_hz);
                    let _ = write!(com1, ")");
                }
                let _ = writeln!(
                    com1,
                    "; {} hashes at {} ticks or more",
                    counts[BUCKETS - 1],
                    (BUCKETS as u64 - 1) * WIDTH
                );
            }
        }
    }
}
