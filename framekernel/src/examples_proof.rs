//! The boot proofs "the isolation example" and "the messages example" (TASKS item 256;
//! ADR-0013's rows of those names): the two programs a developer reads first
//! (`sdk/examples/`), started at each boot as they stand.
//!
//! Each example is one program, started twice: as A and as B, each a process of its own, each
//! given one end of one channel as BOOTSTRAP. The programs check themselves and say what they
//! saw; A's exit code is its verdict. This file checks what a program cannot say about itself:
//!
//! - **isolation:** B was ended by the page fault of its write, a write from ring 3 to a page that
//!   is not there, at an address in A's own writable data; and A ended with code 0;
//! - **messages:** both ended with code 0;
//! - **both:** the two processes and all they held are gone afterwards: the heap and the free
//!   frames are back where they were.
//!
//! Both are Report proofs: "ring-3 isolation" and "IPC and handles" refuse a boot for the same
//! properties. A correct kernel can fail them where a processor stands still for some seconds:
//! each program waits 5 s for the other, B has begun to wait when the boot processor starts A,
//! and the other processors have 10 s for each step of giving back what the two held.
#![forbid(unsafe_code)]

use core::fmt::Write;

use crate::console::Console;
use crate::cpu::CpuIndex;
use crate::launch::{self, Given};
use crate::paging::PAGE;
use crate::process::{BOOT_PROOF_PRINCIPAL, Ending, Limits, MemoryLimits, ObjectLimits, Process};
use crate::program::{
    Carried, EXAMPLE_ISOLATION, EXAMPLE_MESSAGES, FIRST_PROGRAM_RUN, SegmentAccess,
};
use crate::{ipc, memory, sched};

/// What a program ends with when all went well (`WORKED` in each example's `main.rs`). The
/// isolation example's B never gets there: the kernel ends it.
const WORKED: u64 = 0;

/// The page fault's vector, and its error code's bits (Intel SDM Vol. 3A, §4.7; AMD64 APM Vol. 2,
/// §8.4.2): present, write, user, and instruction fetch.
const PAGE_FAULT: u64 = 14;
const PF_PRESENT: u64 = 1;
const PF_WRITE: u64 = 2;
const PF_USER: u64 = 4;
const PF_RESERVED: u64 = 8;
const PF_FETCH: u64 = 16;

/// How long the two may take, in seconds. Each program waits at most 5 s for a message, and the
/// longest chain of such waits is the messages example's, three answers long.
const PATIENCE: u64 = 20;

/// How many pairs are made, at most, to find B a place that leaves A's addresses free (see
/// [`run`]).
const STARTS: usize = 8;

/// What the creator holds: the channel's two ends go to the two programs at once.
const CREATOR: Limits = Limits {
    handles: 8,
    channels: 8,
    message_bytes: 4096,
    debug_calls: false,
    keyboard: false,
    memory: MemoryLimits::NONE,
    objects: ObjectLimits::NONE,
    // It never runs (ADR-0005 G5, G6).
    threads: 0,
};

/// How the two processes of one example ended.
struct Ended {
    /// Where A's program was.
    a_base: u64,
    a: Option<Ending>,
    b: Option<Ending>,
}

/// Starts `program` twice from `creator`, as B on `b_cpu` and then as A on `a_cpu`, each with one
/// end of a new channel, and waits for both to end. If it could not, says why.
///
/// **B has no page of its own where A's image is.** The launch places each program at random, so
/// both could lie at the same addresses. B's write would then reach B's own memory, and would show
/// nothing. So B is started first, when all its pages are in place, and waits for A's first
/// message. If it has a page there, A is dropped before it has started, the channel is closed,
/// which ends B, and a new pair is made: [`STARTS`] tries in all. If B had a page there in each of
/// them, the proof fails and says so, since the example has shown nothing.
fn run(
    creator: &Process,
    program: &'static Carried,
    (a_cpu, b_cpu): (CpuIndex, CpuIndex),
    tsc_hz: u64,
) -> Result<Ended, &'static str> {
    const REFUSED: &str = "a launch was refused";
    for _ in 0..STARTS {
        let (a_end, b_end) = ipc::create_channel(&creator.account).map_err(|_| REFUSED)?;
        let load =
            || launch::load_program(creator, program, &FIRST_PROGRAM_RUN).map_err(|_| REFUSED);
        let (a, b) = (load()?, load()?);
        let a_base = a.base;
        let given = Given {
            bootstrap: Some(b_end),
            directory: None,
            display: None,
            keyboard: None,
            args: &[b"B"],
            env: &[],
        };
        let b = launch::start_program(b, given, b_cpu).map_err(|_| REFUSED)?;
        let apart = (0..program.span / PAGE)
            .all(|page| b.process.translate(a_base + page * PAGE).is_none());
        if !apart {
            drop((a, a_end));
            sched::yield_until(|| b.process.ending().is_some(), tsc_hz, PATIENCE);
            continue;
        }
        let given = Given {
            bootstrap: Some(a_end),
            directory: None,
            display: None,
            keyboard: None,
            args: &[b"A"],
            env: &[],
        };
        let a = launch::start_program(a, given, a_cpu).map_err(|_| REFUSED)?;
        sched::yield_until(
            || a.process.ending().is_some() && b.process.ending().is_some(),
            tsc_hz,
            PATIENCE,
        );
        return Ok(Ended {
            a_base,
            a: a.process.ending(),
            b: b.process.ending(),
        });
    }
    Err("B had a page of its own where A's image was, in every try")
}

/// Whether `address` is in the writable data of `program` at `base`.
fn in_writable_data(program: &Carried, base: u64, address: u64) -> bool {
    program
        .segments
        .iter()
        .filter(|segment| segment.access == SegmentAccess::ReadWrite)
        .any(|segment| {
            address
                .checked_sub(base + segment.rva)
                .is_some_and(|offset| offset < segment.size)
        })
}

/// Runs `program`, named `name` in the lines, and gives its ends to `judge`, which prints what it
/// saw. Passes if `judge` does and all that the two processes held is gone.
fn prove(
    com1: &mut Console,
    name: &str,
    program: &'static Carried,
    (cpus, bsp): (&[CpuIndex], CpuIndex),
    tsc_hz: u64,
    judge: fn(&mut Console, &Ended) -> bool,
) -> bool {
    // Settled first, so that only this proof moves the counts (TASKS item 67).
    let settled_before = sched::settle(tsc_hz);
    let before = memory::stats().map(|(heap, frames)| (heap.bytes_in_use, frames));
    // Two processors other than the boot processor, which waits here, where the machine has them.
    let mut others = cpus.iter().copied().filter(|&cpu| cpu != bsp);
    let a_cpu = others.next().unwrap_or(bsp);
    let b_cpu = others.next().unwrap_or(bsp);
    let ended = Process::proof(CREATOR, (0, 0), BOOT_PROOF_PRINCIPAL)
        .ok_or("its creator was refused")
        .and_then(|creator| run(&creator, program, (a_cpu, b_cpu), tsc_hz));
    let right = match &ended {
        Ok(ended) => judge(com1, ended),
        Err(why) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: {name} example: {why}: {name} example failed"
            );
            false
        }
    };
    ipc::reap_closed();
    let settled_after = sched::settle(tsc_hz);
    let counts = || memory::stats().map(|(heap, frames)| (heap.bytes_in_use, frames));
    sched::yield_until(|| counts() == before, tsc_hz, 2);
    let after = counts();
    let back =
        before.is_some() && after == before && settled_before.is_ok() && settled_after.is_ok();
    // After the counts are read, so that the words' own allocation is not in them.
    let unsettled = sched::not_settled(settled_before, settled_after);
    let (heap_before, frames_before) = before.unwrap_or((0, 0));
    let (heap_now, frames_now) = after.unwrap_or((0, 0));
    let _ = write!(
        com1,
        "intuence-kernel: {name} example: both processes and all they held are gone: heap {heap_now} bytes (was {heap_before}), {frames_now} free frames (was {frames_before}){unsettled}"
    );
    let _ = if back {
        writeln!(com1)
    } else {
        writeln!(com1, ": {name} example failed")
    };
    right && back
}

/// "the isolation example". Called with randomness available, after the thread proofs.
pub(crate) fn prove_isolation(
    com1: &mut Console,
    cpus: &[CpuIndex],
    bsp: CpuIndex,
    tsc_hz: u64,
) -> bool {
    let judge = |com1: &mut Console, ended: &Ended| {
        let went_on = ended.a == Some(Ending::Exited(WORKED));
        let stopped = matches!(
            ended.b,
            Some(Ending::Faulted { vector: PAGE_FAULT, error, address })
                if error & (PF_PRESENT | PF_WRITE | PF_USER | PF_RESERVED | PF_FETCH)
                    == PF_WRITE | PF_USER
                    && in_writable_data(&EXAMPLE_ISOLATION, ended.a_base, address)
        );
        let _ = writeln!(
            com1,
            "intuence-kernel: isolation example: the kernel ended B at its write to A's data, a page B does not have: {stopped}; A went on and ended with code 0: {went_on}{}",
            if stopped && went_on {
                ""
            } else {
                ": isolation example failed"
            }
        );
        stopped && went_on
    };
    let on = (cpus, bsp);
    prove(com1, "isolation", &EXAMPLE_ISOLATION, on, tsc_hz, judge)
}

/// "the messages example". Called with randomness available, after the thread proofs.
pub(crate) fn prove_messages(
    com1: &mut Console,
    cpus: &[CpuIndex],
    bsp: CpuIndex,
    tsc_hz: u64,
) -> bool {
    let judge = |com1: &mut Console, ended: &Ended| {
        let asked = ended.a == Some(Ending::Exited(WORKED));
        let answered = ended.b == Some(Ending::Exited(WORKED));
        let _ = writeln!(
            com1,
            "intuence-kernel: messages example: A got every answer right and ended with code 0: {asked}; B answered until A had ended, and ended with code 0: {answered}{}",
            if asked && answered {
                ""
            } else {
                ": messages example failed"
            }
        );
        asked && answered
    };
    let on = (cpus, bsp);
    prove(com1, "messages", &EXAMPLE_MESSAGES, on, tsc_hz, judge)
}
