//! TASKS items 239 and 242 (ADR-0021 G1 (b); owner item 450): boots of their own in which the kernel
//! panics, each of which passes only if the whole report is the last thing on the UART and on the screen,
//! two seconds later.
//!
//! **The build.** This module is in the kernel only with `--cfg origin_panic_boot`, which `cargo xtask
//! boot-panic` gives into a target directory of its own. No other image holds it: the bench gate's F1
//! keeps the flag's name to its listed files, and F2 refuses this module's text, "panic boot", in every
//! image a normal build makes.
//!
//! **Where it runs.** [`run`] is called once [`crate::sched::prove`] has returned, as the stack-overflow
//! boot's is, with every processor's scheduler running and the display proof behind it.
//!
//! **What happens,** by how many processors the machine has:
//!
//! - **Three:** the display is the console's. A kernel thread on the second processor prints without
//!   pause, which takes the console's lock again and again. The third panics at the moment the boot
//!   processor does: one of the two reports is made, and the other's processor says nothing.
//! - **Any other:** a program is lent the display and draws on all of it, again and again, on the second
//!   processor where there is one. A kernel thread halts the third, with interrupts off: it answers only
//!   an NMI, so the stop must neither miss it nor wait for it in vain (the coordinating session's addition
//!   2 on item 239). A thread on the fourth prints without pause. Then the boot processor panics.
//!
//! Before that, on every machine with three processors or more, a processor does not answer while the
//! display is taken back ([`unreached`]).
//!
//! **What is judged** is xtask's: how many processors the kernel says it stopped, that one report follows
//! and nothing after it, and that the screen shows it, whole and undisturbed, two seconds later. A program
//! or a thread that still ran would have drawn over it thousands of times by then, or printed after it.
#![forbid(unsafe_code)]

use core::fmt::Write as _;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::console::Console;
use crate::cpu::{self, CpuIndex};
use crate::ipc_proof::display::{draw_for_ever, unreached};
use crate::{display, sched};

/// The start of every line this build prints, which F2 looks for in every other image.
const LINE: &str = "origin-kernel: panic boot";

/// How long a thread of this module may take to run, and to do its part.
const WAIT_SECONDS: u64 = 10;

/// The thread that halts its processor is there, with interrupts off.
static HALTING: AtomicBool = AtomicBool::new(false);
/// How many lines the thread that prints without pause has printed.
static PRINTED: AtomicU64 = AtomicU64::new(0);
/// The thread that panics at the same moment is there, and when it must.
static ARMED: AtomicBool = AtomicBool::new(false);
static MOMENT: AtomicU64 = AtomicU64::new(0);

/// Makes the machine as its boot has it, and panics. Its type is `()` so that `kernel_main`'s code after
/// the call stays reachable in this build, as in every other.
pub(crate) fn run(com1: &mut Console, online: &crate::smp::Online, tsc_hz: u64) {
    let cpus = online.cpus();
    settle(com1, tsc_hz);
    let memory = match display::memory() {
        Ok(memory) => memory,
        Err(why) => fail(com1, format_args!("there is no display to lend: {why}")),
    };
    let mut others = cpus.iter().copied().filter(|&c| c != CpuIndex::BOOT);
    let (second, third, fourth) = (others.next(), others.next(), others.next());
    if let (Some(second), Some(third)) = (second, third) {
        if !unreached::prove(com1, memory, [second, third], tsc_hz) {
            fail(com1, format_args!("the display's way back did not hold"));
        }
        settle(com1, tsc_hz);
    }
    if let (Some(second), Some(third), None) = (second, third, fourth) {
        start(
            com1,
            third,
            panics_too,
            &|| ARMED.load(Ordering::Acquire),
            tsc_hz,
        );
        start(com1, second, prints, &printing, tsc_hz);
        let _ = writeln!(
            com1,
            "{LINE} (TASKS item 242): the console has the screen; CPU {} of {} prints without pause; CPU {} panics at the moment the boot processor does",
            second.get(),
            cpus.len(),
            third.get()
        );
        MOMENT.store(cpu::rdtsc() + tsc_hz / 100, Ordering::Release);
        wait_for_the_moment();
        panic!("panic boot: on purpose");
    }
    let draws_on = second.unwrap_or(CpuIndex::BOOT);
    let Some(program) = draw_for_ever(com1, memory, draws_on, tsc_hz) else {
        fail(
            com1,
            format_args!("no program was lent the display and started"),
        );
    };
    if let Some(cpu) = fourth {
        start(com1, cpu, prints, &printing, tsc_hz);
    }
    // Last: from here a shootdown of the kernel's would not be answered.
    if let Some(cpu) = third {
        start(
            com1,
            cpu,
            halts,
            &|| HALTING.load(Ordering::Acquire),
            tsc_hz,
        );
    }
    if !program.draws() {
        fail(com1, format_args!("the program does not draw"));
    }
    let _ = writeln!(
        com1,
        "{LINE} (TASKS item 239): a program draws on the whole screen without pause, on CPU {} of {}; processors halted with interrupts off: {}; that print without pause: {}; the boot processor panics",
        draws_on.get(),
        cpus.len(),
        usize::from(third.is_some()),
        usize::from(fourth.is_some())
    );
    panic!("panic boot: on purpose");
}

/// Leaves nothing to reap: a stack reclaimed once a processor is halted would wait for a shootdown it
/// never answers.
fn settle(com1: &mut Console, tsc_hz: u64) {
    if sched::settle(tsc_hz).is_err() {
        fail(com1, format_args!("the scheduler did not settle"));
    }
}

/// Starts `entry` on `cpu` and waits until `there`.
fn start(
    com1: &mut Console,
    cpu: CpuIndex,
    entry: extern "sysv64" fn(u64) -> !,
    there: &dyn Fn() -> bool,
    tsc_hz: u64,
) {
    if sched::spawn(cpu, entry, cpu.get() as u64).is_ok() {
        sched::yield_until(there, tsc_hz, WAIT_SECONDS);
    }
    if !there() {
        fail(
            com1,
            format_args!("the thread for CPU {} did not do its part", cpu.get()),
        );
    }
}

/// Says what went wrong, with the text xtask fails on, and halts.
fn fail(com1: &mut Console, what: core::fmt::Arguments<'_>) -> ! {
    let _ = writeln!(com1, "{LINE}: {what}: panic boot failed");
    cpu::halt()
}

/// The thread that halts its processor.
extern "sysv64" fn halts(_: u64) -> ! {
    cpu::without_interrupts(|| {
        HALTING.store(true, Ordering::Release);
        cpu::halt()
    })
}

/// The thread on processor `cpu` that prints without pause.
extern "sysv64" fn prints(cpu: u64) -> ! {
    let mut out = sched::here_console();
    loop {
        let line = PRINTED.fetch_add(1, Ordering::Relaxed);
        let _ = writeln!(out, "{LINE}: CPU {cpu} prints without pause, line {line}");
    }
}

/// It has printed some lines, so it goes round.
fn printing() -> bool {
    PRINTED.load(Ordering::Relaxed) >= 20
}

/// The thread that panics at the moment the boot processor does.
extern "sysv64" fn panics_too(_: u64) -> ! {
    ARMED.store(true, Ordering::Release);
    while MOMENT.load(Ordering::Acquire) == 0 {
        core::hint::spin_loop();
    }
    wait_for_the_moment();
    panic!("panic boot: on purpose, on another processor");
}

/// Spins until [`MOMENT`], with interrupts off for the last of it.
fn wait_for_the_moment() {
    let moment = MOMENT.load(Ordering::Acquire);
    cpu::without_interrupts(|| {
        while cpu::rdtsc() < moment {
            core::hint::spin_loop();
        }
    });
}
