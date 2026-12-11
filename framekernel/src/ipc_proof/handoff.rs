//! R&D item 5, an experiment never merged: what a synchronous call between two processes costs
//! on one processor, composed in ring 3 as today and composed in the kernel with its switch
//! named as a hand-off.
//!
//! - **The composed call** (ADR-0005 P8 as built): the client writes, waits in `wait_one` and
//!   reads; the service waits, reads and writes its reply. Six system calls a round.
//! - **The prototype** (`syscall::handoff_calls`): each side makes one private call a round,
//!   which writes, waits on the end's own wait queue and reads in the kernel. Its first block
//!   names the peer; the run queue's own pick still decides what runs (ADR-0020 S12), and the
//!   switch is charged as any voluntary one (S14). The upcall counts what the pick chose.
//!
//! Both processes of a pair are pinned to one processor that is not the boot processor, where
//! the boot flow's own yields would land between the rounds; on a machine with one processor
//! they share it with the boot flow, and the line says so. The client times each round in ring
//! 3 between two `lfence; rdtsc; lfence` stamps and counts it (`proof_programs::tping` and
//! `tcall`); the kernel reads the counts from its reports. Every message is checked in ring 3,
//! both ways, after the second stamp. The runs alternate, composed then prototype, three of
//! each.
//!
//! Then two checks, which a failure marks with [`FAILED`]:
//!
//! - **across two processors** (the plan's H7), the prototype still delivers every message, and
//!   the pick never chose the peer, which runs on the other processor;
//! - **the negative control**: a kernel proof process the proof did not enable gets
//!   `NOT_SUPPORTED` for each private number, and a process pinned per call that makes each one
//!   from a `system.core` stub's `syscall` is stopped by the pin before any dispatcher sees it.
//!
//! Under QEMU's software processor, which CPUID's hypervisor leaf names, each run makes
//! [`UNDER_TCG`] rounds only: a check that the code runs, never a figure. It records no proof and
//! changes no verdict.
#![forbid(unsafe_code)]

use core::fmt::Write;

use intuence_abi::{Error, rights};
use intuence_frame::proof_programs::{self, HANDOFF_CALL, HANDOFF_REPLY};

use super::{
    CODE, Image, Imm, LIMITS, STACK, Scripted, Via, await_end, build_pinger, core_pin,
    statuses_right, step, write_param,
};
use crate::console::Console;
use crate::cpu::{self, CpuIndex};
use crate::ipc::{self, Object};
use crate::paging::PAGE;
use crate::process::{Ending, Process};
use crate::{sched, syscall};

/// Round trips in one run.
const ROUNDS: u64 = 10_000;
/// Runs of each pair a boot.
const RUNS: usize = 3;
/// Rounds in a run under QEMU's software processor.
const UNDER_TCG: u64 = 3;
/// The client's counts: 128 ticks each, the last for every longer round.
const BUCKETS: usize = 240;
/// Ticks in one count.
const WIDTH: u64 = 128;
/// What marks a check that failed.
const FAILED: &str = ": handoff check failed";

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

/// `ticks` as nanoseconds at `tsc_hz`.
fn ns(ticks: u64, tsc_hz: u64) -> u64 {
    let ns = u128::from(ticks) * 1_000_000_000 / u128::from(tsc_hz.max(1));
    u64::try_from(ns).unwrap_or(u64::MAX)
}

/// Which pair a run is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pair {
    /// The composed call, today's.
    Composed,
    /// The prototype's private calls.
    Prototype,
}

impl Pair {
    const fn name(self) -> &'static str {
        match self {
            Self::Composed => "composed call",
            Self::Prototype => "prototype call",
        }
    }
}

/// What one run found.
struct Figures {
    /// The sum of the rounds' ticks.
    sum: u64,
    /// The longest round, in ticks.
    longest: u64,
    /// The rounds in each count of [`WIDTH`] ticks.
    counts: [u32; BUCKETS],
    /// How often the client and the service blocked waiting.
    blocked: (u64, u64),
    /// Wake-ups that crossed processors during the run.
    crossed: u64,
    /// What the hand-off upcall's picks did during the run: the named peer, another context,
    /// no switch (`sched::HandOffs`).
    picks: (u64, u64, u64),
}

/// The count's lower bound in ticks at which the rounds reach `per_ten_thousand` of `rounds`.
fn bound(counts: &[u32; BUCKETS], rounds: u64, per_ten_thousand: u64) -> u64 {
    let rank = (rounds * per_ten_thousand).div_ceil(10_000).max(1);
    let mut seen = 0u64;
    for (i, &c) in counts.iter().enumerate() {
        seen += u64::from(c);
        if seen >= rank {
            return i as u64 * WIDTH;
        }
    }
    (BUCKETS as u64 - 1) * WIDTH
}

/// One run of `pair`: the timed client on `client_cpu`, its service on `service_cpu`, both
/// pinned there. `None` if the run did not complete or a message was wrong.
fn run_pair(
    pair: Pair,
    client_cpu: CpuIndex,
    service_cpu: CpuIndex,
    rounds: u64,
    tsc_hz: u64,
) -> Option<Figures> {
    let (client_code, service_code) = match pair {
        Pair::Composed => (proof_programs::tping(), proof_programs::pong()),
        Pair::Prototype => (proof_programs::tcall(), proof_programs::rwait()),
    };
    let client = build_pinger(Image::new(LIMITS, client_code)?, rounds)?;
    let service = build_pinger(Image::new(LIMITS, service_code)?, rounds)?;
    let (a, b) = ipc::create_channel(&client.account).ok()?;
    let ha = client.grant(Object::Channel(a), rights::CHANNEL).ok()?;
    let hb = service.grant(Object::Channel(b), rights::CHANNEL).ok()?;
    if !(write_param(&client, 0, ha) && write_param(&service, 0, hb)) {
        return None;
    }
    if pair == Pair::Prototype {
        syscall::enable_hand_off_calls(Some([
            client.identity().process,
            service.identity().process,
        ]));
    }
    let crossed_before = ipc::cross_cpu_wakes();
    let picks_before = sched::hand_offs();
    // The service first, so that the client's first write finds it waiting or about to.
    let started = Process::start_thread_pinned(&service, service_cpu, CODE, STACK + PAGE, 0)
        .is_ok()
        && Process::start_thread_pinned(&client, client_cpu, CODE, STACK + PAGE, 0).is_ok();
    let ended = started && await_end(&client, tsc_hz, 60) && await_end(&service, tsc_hz, 5);
    // Disabled on every path once the pair has stopped calling.
    syscall::enable_hand_off_calls(None);
    let crossed = ipc::cross_cpu_wakes().wrapping_sub(crossed_before);
    let picks_after = sched::hand_offs();
    let picks = (
        picks_after.0.wrapping_sub(picks_before.0),
        picks_after.1.wrapping_sub(picks_before.1),
        picks_after.2.wrapping_sub(picks_before.2),
    );
    if !ended
        || client.ending() != Some(Ending::Exited(0))
        || service.ending() != Some(Ending::Exited(0))
        || service.reports() != [rounds]
    {
        return None;
    }
    let reports = client.reports();
    let [done, sum, longest, packed @ ..] = reports.as_slice() else {
        return None;
    };
    if *done != rounds || packed.len() != BUCKETS / 2 {
        return None;
    }
    let mut counts = [0u32; BUCKETS];
    for (two, value) in counts.as_chunks_mut::<2>().0.iter_mut().zip(packed) {
        two[0] = *value as u32;
        two[1] = (*value >> 32) as u32;
    }
    Some(Figures {
        sum: *sum,
        longest: *longest,
        counts,
        blocked: (client.blocked(), service.blocked()),
        crossed,
        picks,
    })
}

/// Prints one run's line.
fn say(com1: &mut Console, what: &str, rounds: u64, f: &Figures, hz: u64, failed: bool) {
    let mean = f.sum / rounds.max(1);
    let _ = write!(
        com1,
        "intuence-kernel: handoff: {what}: {rounds} round trips, every message right; mean {mean} ticks ({} ns); counts of {WIDTH} ticks, lower bounds:",
        ns(mean, hz)
    );
    for (per, name) in [
        (5_000, "p50"),
        (9_500, "p95"),
        (9_900, "p99"),
        (9_990, "p99.9"),
    ] {
        let b = bound(&f.counts, rounds, per);
        let _ = write!(com1, " {name} {b} ({} ns)", ns(b, hz));
    }
    let _ = writeln!(
        com1,
        "; {} rounds at {} ticks or more; the longest {} ticks ({} ns); blocked {} and {} times; wake-ups that crossed processors {}; the hand-off's picks: the named peer {}, another context {}, no switch {}{}",
        f.counts[BUCKETS - 1],
        (BUCKETS as u64 - 1) * WIDTH,
        f.longest,
        ns(f.longest, hz),
        f.blocked.0,
        f.blocked.1,
        f.crossed,
        f.picks.0,
        f.picks.1,
        f.picks.2,
        if failed { FAILED } else { "" }
    );
}

/// The negative control on `cpu`: a kernel proof process the proof did not enable makes each
/// private number and gets `NOT_SUPPORTED`; and, with randomness for the launch, a process
/// pinned per call that makes each from a stub's `syscall` is stopped by the pin. Prints its
/// line, and returns whether it held.
fn control(com1: &mut Console, cpu: CpuIndex, tsc_hz: u64, random: bool) -> bool {
    let not_supported = Error::NotSupported.raw();
    let steps = alloc::vec![
        step("", HANDOFF_CALL, &[Imm(0)], not_supported),
        step("", HANDOFF_REPLY, &[Imm(0)], not_supported),
    ];
    let refused = Scripted::new(LIMITS, Via::Direct)
        .and_then(|mut scripted| {
            scripted.image.scratch()?;
            scripted.image.script(&steps)?;
            let process = scripted.start(cpu, None)?;
            await_end(&process, tsc_hz, 5);
            Some(
                statuses_right(&steps, &process.reports())
                    && process.ending() == Some(Ending::Exited(0)),
            )
        })
        .unwrap_or(false);
    let (pinned, said) = if random {
        let call = core_pin::stopped_by_pin(HANDOFF_CALL, cpu, tsc_hz);
        let reply = core_pin::stopped_by_pin(HANDOFF_REPLY, cpu, tsc_hz);
        (call && reply, if call && reply { "true" } else { "false" })
    } else {
        (true, "not run: no randomness, which every launch needs")
    };
    let held = refused && pinned;
    let _ = writeln!(
        com1,
        "intuence-kernel: handoff: negative control: a kernel proof process the proof did not enable got NOT_SUPPORTED for {HANDOFF_CALL:#x} and {HANDOFF_REPLY:#x}: {refused}; a process pinned per call that made each from debug_report's stub was stopped by the pin, its ending naming the number and the stub: {said}{}",
        if held { "" } else { FAILED }
    );
    held
}

/// Times the composed call and the prototype on one processor, [`RUNS`] runs of each,
/// alternating; runs the prototype across two processors once; then the negative control.
/// Prints what it found. `random`: whether launches can be made.
pub(crate) fn time_calls(
    com1: &mut Console,
    cpus: &[CpuIndex],
    bsp: CpuIndex,
    tsc_hz: u64,
    random: bool,
) {
    let tcg = under_tcg();
    let rounds = if tcg { UNDER_TCG } else { ROUNDS };
    let one = cpus.iter().copied().find(|&c| c != bsp).unwrap_or(bsp);
    let _ = writeln!(
        com1,
        "intuence-kernel: handoff: R&D item 5, never merged: on {}{}, TSC {tsc_hz} Hz; under QEMU's software processor: {tcg}",
        one.named(),
        if one == bsp {
            " (the only processor, shared with the boot flow)"
        } else {
            ""
        }
    );
    for n in 1..=RUNS {
        for pair in [Pair::Composed, Pair::Prototype] {
            let what = alloc::format!("{}, one processor, run {n} on {}", pair.name(), one.named());
            match run_pair(pair, one, one, rounds, tsc_hz) {
                Some(f) => say(com1, &what, rounds, &f, tsc_hz, false),
                None => {
                    let _ = writeln!(
                        com1,
                        "intuence-kernel: handoff: {what}: did not complete or a message was wrong{FAILED}"
                    );
                }
            }
        }
    }
    // H7: the client here, the service on another processor. The pick can never choose a peer
    // that runs elsewhere.
    let two = cpus
        .iter()
        .copied()
        .find(|&c| c != one && c != bsp)
        .or_else(|| (one != bsp).then_some(bsp));
    match two {
        Some(two) => {
            let what = alloc::format!(
                "prototype call, two processors, the client on {} and the service on {}",
                one.named(),
                two.named()
            );
            match run_pair(Pair::Prototype, one, two, rounds, tsc_hz) {
                Some(f) => {
                    let failed = f.picks.0 != 0;
                    say(com1, &what, rounds, &f, tsc_hz, failed);
                }
                None => {
                    let _ = writeln!(
                        com1,
                        "intuence-kernel: handoff: {what}: did not complete or a message was wrong{FAILED}"
                    );
                }
            }
        }
        None => {
            let _ = writeln!(
                com1,
                "intuence-kernel: handoff: prototype call, two processors: not run, the machine has one"
            );
        }
    }
    control(com1, one, tsc_hz, random);
}
