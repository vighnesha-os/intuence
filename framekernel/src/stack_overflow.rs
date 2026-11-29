//! TASKS item 163 (owner item 379; row S72-11): a kernel stack overflowed on purpose, in a boot of
//! its own, which passes only if the double-fault handler runs on its own interrupt stack and
//! prints its report.
//!
//! **The build.** This module is in the kernel only with `--cfg origin_stack_overflow`, which
//! `cargo xtask boot-stack-overflow` gives into a target directory of its own. No other image
//! holds it: the bench gate's F1 keeps the flag's name to its listed files, and F2 refuses this
//! module's text, "stack overflow boot", in every image a normal build makes. Its two judges are
//! also compiled in the kernel library's host tests.
//!
//! **Where it runs.** [`run`] is called once [`crate::sched::prove`] has returned. By then every
//! processor online has passed the scheduler's start (`GO`), marked itself active, started its
//! periodic timer and idles with interrupts on (`sched::run_ap`), and the boot processor has done
//! the same (`sched::prove`), so a thread spawned on any of them runs. [`run`] checks the last one's
//! mark itself before it spawns.
//!
//! **What happens.** A kernel thread on the last processor online (the boot processor, on a
//! machine with one) recurses on its own stack, a `GuardedStack` of `sched::THREAD_STACK` bytes
//! with unmapped space below it. Its frames are under a page, so its first access past the stack's
//! bottom is a call's push or a frame's write with RSP already in the unmapped page. The page
//! fault's delivery must push its frame at that RSP (in 64-bit mode SS:RSP is always pushed, onto a
//! stack aligned down to 16 bytes: Intel SDM 325384-093, Vol. 3A §7.14.2), which faults again. A
//! page fault during a page fault's delivery is a double fault (SDM §7.15, Event 8, Table 7-5; AMD
//! APM 24593 rev. 3.46, §8.2.9, Table 8-3). The #DF gate names IST1, so the processor loads RSP
//! from the TSS's IST1 and pushes the double fault's frame there (SDM §7.14.5 and §10.7; APM
//! §8.9.4 and §12.2.5). Without that stack, the double fault's own delivery would fault, and the
//! processor would shut down (SDM §7.15, Event 8; APM §8.2.9), which QEMU shows as a reset.
//!
//! **What is judged** ([`report`], the trap hooks' report under this build): after the console's
//! own two lines, the report says on which processor's double-fault stack it runs, from the
//! address of a local of its own, against IST1 of every processor's TSS
//! (`cpu::interrupt_stack_tops`); and how far above its stack's bottom the deepest frame the
//! recursion recorded lies. It reads no per-processor data. Neither judge reads CR2: the second
//! shows that the recursion reached the edge of the unmapped page, not the address that faulted.
#![forbid(unsafe_code)]

/// How far above a stack's bottom the deepest recorded frame may lie: a frame is under a page.
#[cfg_attr(not(origin_stack_overflow), allow(dead_code))]
const PAGE: u64 = 4096;

/// Which processors' double-fault stacks hold an address: how many, and the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Holding {
    /// How many stacks hold it.
    count: usize,
    /// The first processor whose stack holds it, if any did.
    cpu: usize,
    /// How far below that stack's top it lies.
    below_top: u64,
}

/// The processors among `tops` (each processor's index, and the top of its double-fault stack)
/// whose stack of `size` bytes holds `here`. Allocates nothing: it runs in the double-fault
/// handler.
fn holding(here: u64, size: u64, tops: impl IntoIterator<Item = (usize, u64)>) -> Holding {
    let mut found = Holding {
        count: 0,
        cpu: 0,
        below_top: 0,
    };
    for (cpu, top) in tops {
        let holds = top
            .checked_sub(size)
            .is_some_and(|low| (low..top).contains(&here));
        if holds {
            if found.count == 0 {
                found.cpu = cpu;
                found.below_top = top - here;
            }
            found.count += 1;
        }
    }
    found
}

/// How far `deepest` lies above the bottom of a stack of `size` bytes at the top of a slot, given
/// the top of the slot holding the recursion's first frame (`first_top`) and of the slot holding
/// `deepest` (`deepest_top`). `None` if either is in no slot, if they are different slots, or if
/// `deepest` is not on that stack.
fn above_bottom(
    deepest: u64,
    first_top: Option<u64>,
    deepest_top: Option<u64>,
    size: u64,
) -> Option<u64> {
    let top = first_top?;
    if deepest_top != Some(top) {
        return None;
    }
    let bottom = top.checked_sub(size)?;
    deepest.checked_sub(bottom).filter(|&above| above < size)
}

#[cfg(origin_stack_overflow)]
mod boot {
    use core::fmt::Write as _;
    use core::hint::black_box;
    use core::ptr;
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use origin_frame::stack;
    use origin_frame::trap::ExceptionReport;

    use super::{PAGE, above_bottom, holding};
    use crate::console::Console;
    use crate::cpu::{self, CpuIndex};
    use crate::sched;

    /// The start of every line this build prints, which F2 looks for in every other image.
    const LINE: &str = "origin-kernel: stack overflow boot";
    /// How long the boot flow waits for the double fault.
    const WAIT_SECONDS: u64 = 10;
    /// Each level's local, which keeps every frame larger than the call alone.
    const PAD: usize = 256;
    /// A bound far past any stack of `sched::THREAD_STACK` bytes, so the recursion is not
    /// unconditional; reaching it is a failure.
    const LIMIT: u64 = 1 << 20;

    /// The processor the thread is spawned on, plus one (0: none yet).
    static TARGET: AtomicU64 = AtomicU64::new(0);
    /// The address of the thread's first local, near its stack's top.
    static FIRST: AtomicU64 = AtomicU64::new(0);
    /// The address of the deepest level's local the recursion stored, and that level.
    static DEEPEST: AtomicU64 = AtomicU64::new(0);
    static LEVELS: AtomicU64 = AtomicU64::new(0);
    /// The double-fault report has been printed.
    static REPORTED: AtomicBool = AtomicBool::new(false);
    /// The recursion returned: no double fault came.
    static CAME_BACK: AtomicBool = AtomicBool::new(false);

    /// Overflows a kernel thread's stack on the last processor online, and never returns: every
    /// path halts the boot processor. Its type is `()` so that `kernel_main`'s code after the call
    /// stays reachable in this build, as in every other.
    pub(crate) fn run(com1: &mut Console, online: &crate::smp::Online, tsc_hz: u64) {
        let cpus = online.cpus();
        let Some(&target) = cpus.last() else {
            fail(com1, format_args!("no processor is online"));
        };
        let n = target.get();
        // `sched::run_ap` marks a processor active once it has passed `GO`, just before it starts
        // its timer and enables interrupts; the boot processor, in `sched::prove`.
        let active = sched::ACTIVE
            .get(n)
            .is_some_and(|active| active.load(Ordering::Acquire));
        if !active {
            fail(com1, format_args!("CPU {n}'s scheduler is not running"));
        }
        TARGET.store(n as u64 + 1, Ordering::Release);
        let _ = writeln!(
            com1,
            "{LINE} (TASKS item 163): a kernel thread on CPU {n} of {}, on its own stack of {} KiB, recursing toward the unmapped page below it",
            cpus.len(),
            sched::THREAD_STACK >> 10
        );
        if sched::spawn(target, overflow, 0).is_err() {
            fail(com1, format_args!("cannot spawn on CPU {n}"));
        }
        sched::yield_until(
            || REPORTED.load(Ordering::Acquire) || CAME_BACK.load(Ordering::Acquire),
            tsc_hz,
            WAIT_SECONDS,
        );
        if REPORTED.load(Ordering::Acquire) {
            // The report was the last line: nothing more is printed.
            cpu::halt();
        }
        if CAME_BACK.load(Ordering::Acquire) {
            fail(
                com1,
                format_args!(
                    "the recursion came back after {} levels, without a double fault",
                    LEVELS.load(Ordering::Relaxed)
                ),
            );
        }
        fail(
            com1,
            format_args!("no double fault within {WAIT_SECONDS} s"),
        );
    }

    /// Says what went wrong, with the text xtask fails on, and halts.
    fn fail(com1: &mut Console, what: core::fmt::Arguments<'_>) -> ! {
        let _ = writeln!(com1, "{LINE}: {what}: stack overflow boot failed");
        cpu::halt()
    }

    /// The thread: records its first frame, then recurses until its stack runs out.
    extern "sysv64" fn overflow(_: u64) -> ! {
        let first = 0u8;
        // Read by the double-fault handler on this processor, after this store in program order.
        FIRST.store(
            ptr::from_ref(black_box(&first)).addr() as u64,
            Ordering::Relaxed,
        );
        let _ = black_box(descend(black_box(0)));
        sched::finish(|| CAME_BACK.store(true, Ordering::Release))
    }

    /// One level: a local of [`PAD`] bytes whose address is recorded, then the next level. The
    /// local is read after the call, through `black_box`, so the call is not the last thing the
    /// frame does and the compiler keeps every frame.
    #[inline(never)]
    fn descend(level: u64) -> u64 {
        let pad = black_box([level.to_le_bytes()[0]; PAD]);
        DEEPEST.store(ptr::from_ref(&pad).addr() as u64, Ordering::Relaxed);
        LEVELS.store(level, Ordering::Relaxed);
        if level >= LIMIT {
            return 0;
        }
        let below = descend(black_box(level + 1));
        black_box(below).wrapping_add(u64::from(black_box(&pad)[0]))
    }

    /// The trap hooks' report in this build: the console's lines, unchanged, and for a double fault
    /// the two lines this boot is judged on. It runs on the stack the exception arrived on, which
    /// for a double fault is IST1.
    pub(crate) fn report(r: &ExceptionReport<'_>) {
        crate::console::report_exception(r);
        if r.vector != 8 {
            return;
        }
        let mut com1 = Console::urgent();
        let probe = 0u8;
        let here = ptr::from_ref(black_box(&probe)).addr() as u64;
        let tops = (0..stack::MAX_PROCESSORS).filter_map(|index| {
            let top = cpu::interrupt_stack_tops(CpuIndex::new(index)?)?[0];
            Some((index, top))
        });
        let held = holding(here, cpu::IST_STACK_SIZE as u64, tops);
        let target = TARGET.load(Ordering::Acquire).checked_sub(1);
        let ok = held.count == 1 && target == Some(held.cpu as u64);
        let _ = match (held.count, ok) {
            (0, _) => writeln!(
                com1,
                "{LINE}: the double-fault report ran on no processor's double-fault stack: stack overflow boot failed"
            ),
            (1, true) => writeln!(
                com1,
                "{LINE}: the double-fault report ran on CPU {}'s double-fault stack (IST1), {} bytes below its top",
                held.cpu, held.below_top
            ),
            (1, false) => writeln!(
                com1,
                "{LINE}: the double-fault report ran on CPU {}'s double-fault stack, not the thread's processor's: stack overflow boot failed",
                held.cpu
            ),
            (count, _) => writeln!(
                com1,
                "{LINE}: the double-fault report's stack is in {count} processors' double-fault stacks: stack overflow boot failed"
            ),
        };
        let first = FIRST.load(Ordering::Relaxed);
        let deepest = DEEPEST.load(Ordering::Relaxed);
        let size = sched::THREAD_STACK as u64;
        let above = above_bottom(
            deepest,
            stack::slot_top(first),
            stack::slot_top(deepest),
            size,
        );
        let levels = LEVELS.load(Ordering::Relaxed);
        let _ = match above {
            Some(above) if above < PAGE => writeln!(
                com1,
                "{LINE}: the deepest frame recorded was {above} bytes above the bottom of the thread's {} KiB stack, {levels} levels down",
                size >> 10
            ),
            Some(above) => writeln!(
                com1,
                "{LINE}: the deepest frame recorded was {above} bytes above the bottom of the thread's stack, more than a page: stack overflow boot failed"
            ),
            None => writeln!(
                com1,
                "{LINE}: the deepest frame recorded is not on the thread's stack: stack overflow boot failed"
            ),
        };
        REPORTED.store(true, Ordering::Release);
    }
}

#[cfg(origin_stack_overflow)]
pub(crate) use boot::{report, run};

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u64 = 16 * 1024;

    #[test]
    fn an_address_on_one_processor_s_double_fault_stack_names_that_processor() {
        let tops = [(0, 0x10_0000), (1, 0x20_0000), (2, 0x30_0000)];
        let held = holding(0x20_0000 - 0x123, SIZE, tops);
        assert_eq!(
            held,
            Holding {
                count: 1,
                cpu: 1,
                below_top: 0x123
            }
        );
    }

    #[test]
    fn an_address_on_no_double_fault_stack_or_just_past_one_is_held_by_none() {
        let tops = [(0, 0x10_0000), (1, 0x20_0000)];
        // The top itself is past the stack, and its lowest byte less one is below it.
        for here in [0x10_0000, 0x10_0000 - SIZE - 1, 0x1234, 0x20_0000] {
            assert_eq!(holding(here, SIZE, tops).count, 0, "{here:#x}");
        }
        assert_eq!(holding(0x10_0000 - SIZE, SIZE, tops).count, 1);
    }

    #[test]
    fn overlapping_stacks_are_counted_so_the_judge_can_refuse_them() {
        let tops = [(0, 0x10_0000), (3, 0x10_0000 + 0x100)];
        let held = holding(0x10_0000 - 0x10, SIZE, tops);
        assert_eq!(held.count, 2);
        assert_eq!(held.cpu, 0);
    }

    #[test]
    fn the_deepest_frame_is_measured_from_the_bottom_of_the_first_frame_s_stack() {
        let top = 0x40_0000;
        let bottom = top - SIZE;
        assert_eq!(
            above_bottom(bottom + 200, Some(top), Some(top), SIZE),
            Some(200)
        );
        assert_eq!(above_bottom(bottom, Some(top), Some(top), SIZE), Some(0));
    }

    #[test]
    fn a_deepest_frame_in_another_slot_or_below_the_stack_is_refused() {
        let top = 0x40_0000;
        // Another slot.
        assert_eq!(
            above_bottom(top - 100, Some(top), Some(top + 0x10_0000), SIZE),
            None
        );
        // In no slot.
        assert_eq!(above_bottom(top - 100, Some(top), None, SIZE), None);
        assert_eq!(above_bottom(top - 100, None, Some(top), SIZE), None);
        // In the slot but below the stack, in its unmapped space.
        assert_eq!(
            above_bottom(top - SIZE - 8, Some(top), Some(top), SIZE),
            None
        );
    }
}
