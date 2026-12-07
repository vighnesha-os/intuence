//! R&D item 3 (TASKS 286), an experiment never merged: what the barriers ADR-0017 runs on the
//! kernel's paths cost, VERW among them (Amendment 3, point 7; cost row CL71).
//!
//! - **Each barrier alone, in ring 0:** [`SAMPLES`] times each, on the boot processor, with
//!   interrupts off for each sample, between two time stamps (`cpu::time_barrier`). "Nothing" is
//!   what the stamps cost by themselves; CPUID is an instruction that leaves the guest.
//! - **At the exit, in place:** a ring-3 program makes [`CALLS`] calls of an unknown number, each
//!   timed in ring 3, into counts of 16 ticks. It runs [`PAIRS`] times with the word at 1 and
//!   at 0, alternately, in this boot; the word is put back after each run. On a processor whose
//!   word is 0, the runs at 1 say what VERW at the exit would cost there.
//!
//! It prints figures and proves nothing: it records no proof and changes no verdict.

use alloc::vec::Vec;
use core::fmt::Write;

use origin_frame::proof_programs::{self, DATA};

use super::{CODE, Image, LIMITS, STACK, await_end};
use crate::console::Console;
use crate::cpu::{self, Barrier, CpuIndex};
use crate::paging::PAGE;
use crate::process::{Ending, Process};

/// Samples of each barrier in ring 0.
const SAMPLES: usize = 10_000;
/// Calls the ring-3 program makes in one run.
const CALLS: u64 = 10_000;
/// Runs at each value of the word.
const PAIRS: usize = 3;
/// The ring-3 program's counts: 16 ticks each, the last for every longer call.
const BUCKETS: usize = 240;
/// Ticks in one count.
const WIDTH: u64 = 16;

/// The figures of one sorted set of samples, in ticks.
struct Spread {
    p50: u64,
    p95: u64,
    p99: u64,
    p999: u64,
    min: u64,
    max: u64,
}

impl Spread {
    fn of(sorted: &[u64]) -> Self {
        let at = |per_thousand: usize| {
            let rank = (sorted.len() * per_thousand).div_ceil(1000).max(1);
            sorted.get(rank - 1).copied().unwrap_or(0)
        };
        Self {
            p50: at(500),
            p95: at(950),
            p99: at(990),
            p999: at(999),
            min: sorted.first().copied().unwrap_or(0),
            max: sorted.last().copied().unwrap_or(0),
        }
    }
}

/// `ticks` in tenths of a nanosecond.
fn tenths(ticks: u64, tsc_hz: u64) -> u64 {
    u64::try_from(u128::from(ticks) * 10_000_000_000 / u128::from(tsc_hz.max(1)))
        .unwrap_or(u64::MAX)
}

/// Writes `tenths` as `N.N`.
fn ns(com1: &mut Console, tenths: u64) {
    let _ = write!(com1, "{}.{}", tenths / 10, tenths % 10);
}

/// Times every barrier and the exit, and prints what it found.
pub(crate) fn time_barriers(com1: &mut Console, bsp: CpuIndex, tsc_hz: u64) {
    let word = cpu::tsa_word();
    let ibpb = origin_frame::speculation::recorded(bsp.get()).is_some_and(|(plan, _)| plan.ibpb);
    let _ = writeln!(
        com1,
        "origin-kernel: barriers: R&D item 3 (TASKS 286), never merged: on {}, TSC {} Hz, the word {}, IBPB {}",
        bsp.named(),
        tsc_hz,
        word,
        if ibpb { "offered" } else { "not offered" }
    );
    alone(com1, ibpb, tsc_hz);
    at_exit(com1, bsp, tsc_hz);
    let _ = writeln!(
        com1,
        "origin-kernel: barriers: the word is {} again",
        cpu::tsa_word()
    );
}

/// Each barrier alone, in ring 0.
fn alone(com1: &mut Console, ibpb: bool, tsc_hz: u64) {
    let barriers = [
        (Barrier::Nothing, "nothing"),
        (Barrier::WordTest, "the word's test"),
        (Barrier::Verw, "VERW"),
        (Barrier::Stores, "8 stores"),
        (Barrier::StoresVerw, "8 stores then VERW"),
        (Barrier::Lfence, "LFENCE"),
        (Barrier::Ibpb, "IBPB"),
        (Barrier::Cpuid, "CPUID leaf 0"),
    ];
    let mut scratch = [0u64; 64];
    let mut samples: Vec<u64> = Vec::new();
    if samples.try_reserve_exact(SAMPLES).is_err() {
        let _ = writeln!(com1, "origin-kernel: barriers: no memory for the samples");
        return;
    }
    let mut stamps = 0;
    for (barrier, name) in barriers {
        if barrier == Barrier::Ibpb && !ibpb {
            let _ = writeln!(com1, "origin-kernel: barriers: {name}: not offered here");
            continue;
        }
        samples.clear();
        // A first pass that is not kept, so that the code and the scratch are in the caches.
        for _ in 0..SAMPLES / 10 {
            let _ = cpu::time_barrier(barrier, &mut scratch);
        }
        for _ in 0..SAMPLES {
            samples.push(cpu::time_barrier(barrier, &mut scratch));
        }
        samples.sort_unstable();
        let s = Spread::of(&samples);
        if barrier == Barrier::Nothing {
            stamps = s.p50;
        }
        let _ = write!(
            com1,
            "origin-kernel: barriers: {name}: {SAMPLES} samples, ring 0, interrupts off; ticks p50 {} p95 {} p99 {} p99.9 {} min {} max {}; less the stamps' p50 ({stamps} ticks), ns p50 ",
            s.p50, s.p95, s.p99, s.p999, s.min, s.max
        );
        ns(com1, tenths(s.p50.saturating_sub(stamps), tsc_hz));
        let _ = write!(com1, " p95 ");
        ns(com1, tenths(s.p95.saturating_sub(stamps), tsc_hz));
        let _ = write!(com1, " p99 ");
        ns(com1, tenths(s.p99.saturating_sub(stamps), tsc_hz));
        let _ = write!(com1, " p99.9 ");
        ns(com1, tenths(s.p999.saturating_sub(stamps), tsc_hz));
        let _ = writeln!(com1);
    }
}

/// One run of the ring-3 program with the word at `word`: the sum of its calls' ticks and its
/// counts.
fn run(bsp: CpuIndex, tsc_hz: u64, word: u8) -> Option<(u64, [u32; BUCKETS])> {
    let image = Image::new(LIMITS, proof_programs::calls())?;
    image.write_u64(DATA + 8, CALLS)?;
    let process = image.finish()?;
    let before = cpu::set_tsa_word_for_measurement(word);
    let started = Process::start_thread_pinned(&process, bsp, CODE, STACK + PAGE, 0).is_ok();
    let ended = started && await_end(&process, tsc_hz, 20);
    cpu::set_tsa_word_for_measurement(before);
    if !ended || process.ending() != Some(Ending::Exited(0)) {
        return None;
    }
    let reports = process.reports();
    let (&sum, packed) = reports.split_first()?;
    if packed.len() != BUCKETS / 2 {
        return None;
    }
    let mut counts = [0u32; BUCKETS];
    for (pair, value) in counts.as_chunks_mut::<2>().0.iter_mut().zip(packed) {
        pair[0] = *value as u32;
        pair[1] = (*value >> 32) as u32;
    }
    Some((sum, counts))
}

/// The count's lower bound in ticks at which the calls reach `per_thousand` of [`CALLS`].
fn bound(counts: &[u32; BUCKETS], per_thousand: u64) -> u64 {
    let rank = (CALLS * per_thousand).div_ceil(1000).max(1);
    let mut seen = 0u64;
    for (i, &c) in counts.iter().enumerate() {
        seen += u64::from(c);
        if seen >= rank {
            return i as u64 * WIDTH;
        }
    }
    (BUCKETS as u64 - 1) * WIDTH
}

/// The exit, in place: the ring-3 program at each value of the word, alternately.
fn at_exit(com1: &mut Console, bsp: CpuIndex, tsc_hz: u64) {
    for pair in 0..PAIRS {
        for word in [1u8, 0] {
            let Some((sum, counts)) = run(bsp, tsc_hz, word) else {
                let _ = writeln!(
                    com1,
                    "origin-kernel: barriers: exit: run {} with the word at {word} did not complete",
                    pair + 1
                );
                continue;
            };
            let over = counts[BUCKETS - 1];
            let _ = write!(
                com1,
                "origin-kernel: barriers: exit: run {} with the word at {word}: {CALLS} calls of an unknown number from ring 3 on {}, each timed in ring 3; mean {} ticks (",
                pair + 1,
                bsp.named(),
                sum / CALLS
            );
            ns(com1, tenths(sum / CALLS, tsc_hz));
            let _ = write!(com1, " ns); counts of {WIDTH} ticks, lower bounds: p50 ");
            for (per_thousand, name) in
                [(500, "p50"), (950, " p95"), (990, " p99"), (999, " p99.9")]
            {
                let b = bound(&counts, per_thousand);
                if name != "p50" {
                    let _ = write!(com1, "{name} ");
                }
                let _ = write!(com1, "{b} (");
                ns(com1, tenths(b, tsc_hz));
                let _ = write!(com1, " ns)");
            }
            let _ = writeln!(
                com1,
                "; {over} calls at {} ticks or more",
                (BUCKETS as u64 - 1) * WIDTH
            );
        }
    }
}
