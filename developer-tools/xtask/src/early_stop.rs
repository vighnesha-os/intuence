//! The end of a boot on so little memory that the kernel may stop at its first tables, before any check that needs
//! memory (TASKS item 424): the third machine of `cargo xtask boot-little-memory`.
//!
//! It has two right endings, and which one comes is the firmware's memory map's doing. [`check`] asks first which it
//! was, by the kernel's last line alone, and then holds that ending whole, as an early record has none of the lines
//! that the kernel's checks write:
//!
//! - **Early, at the first tables.** The kernel's last three lines are the one that the boot's marker before the word
//!   on memory begins, that no region can hold the first tables, and the most memory that the kernel could ever use.
//!   Nothing stands between them, so a line that comes too late is refused, whether a marker names it or not. No line
//!   holds two of the kernel's, the begin lines keep to the proof table ([`begins::check`]), and the figures fit one
//!   another and the machine.
//! - **Later, as the checks could not be paid for.** [`check_little_memory`] holds it, as it holds the command's first
//!   machine.
//!
//! The tests run the whole check over a record of each ending, with the lines of real starts.

use framekernel::bootproof::{TOO_LITTLE_AT_MOST, TOO_LITTLE_MEMORY};

use crate::settings::Settings;
use crate::{
    Completed, Result, STOP_UNUSABLE, begins, boot_scenario, check_little_memory, memory_figure,
    one_kernel_line_each,
};

/// Holds the record of a boot that may stop at its first tables, and prints which of its two endings it had.
pub(crate) fn check(done: &Completed, settings: &Settings) -> Result {
    let ending = ending(done, settings)?;
    println!(
        "xtask: boot-little-memory: with {} MiB the kernel stopped {ending}",
        settings.memory.mib()
    );
    Ok(())
}

/// Which ending `done` had, in the words that [`check`] prints. It is an error if that ending is not whole.
fn ending(done: &Completed, settings: &Settings) -> Result<String> {
    let kernel = kernel_lines(&done.serial);
    let Some(last) = kernel.last() else {
        return Err("the record has no line of the kernel".into());
    };
    if last.contains(TOO_LITTLE_AT_MOST) {
        let markers = boot_scenario(settings).markers;
        stopped_early(&done.serial, settings.memory.mib().into(), &markers)?;
        Ok(format!("at its first tables: {last:?}"))
    } else {
        check_little_memory(done, settings)?;
        Ok(format!(
            "later, as its checks could not be paid for: {last:?}"
        ))
    }
}

/// Fails unless `serial` is the whole record of a kernel that stopped at its first tables on a machine of `mib` MiB.
/// The `markers` are that boot's own, and the one before the word on memory begins the line that the kernel writes last
/// before its first tables. The word is looked for, as a marker that could not be swapped is reported behind it.
fn stopped_early(serial: &str, mib: u64, markers: &[String]) -> Result {
    one_kernel_line_each(serial)?;
    begins::check(serial)?;
    let word = markers.iter().position(|m| m == TOO_LITTLE_MEMORY);
    let Some(marker) = word.and_then(|at| markers[..at].last()) else {
        return Err(format!(
            "none of the boot's {} markers stands before {TOO_LITTLE_MEMORY:?}, so nothing tells which line comes before the kernel's reason",
            markers.len()
        ));
    };
    let kernel = kernel_lines(serial);
    let [.., before, reason, said] = kernel.as_slice() else {
        return Err("the record has fewer than three lines of the kernel".into());
    };
    if !before.starts_with(marker.as_str()) || !reason.starts_with(STOP_UNUSABLE[1]) {
        return Err(format!(
            "the kernel's last lines are {before:?}, {reason:?} and {said:?}, and before the last one must stand the line that begins {marker:?} and then that no region can hold the first tables"
        ));
    }
    let need = framekernel::quota::Shortfall::need_mib();
    let most = memory_figure(serial, TOO_LITTLE_MEMORY, TOO_LITTLE_AT_MOST)?;
    let usable = memory_figure(serial, "intuence-kernel: boot info ", " MiB usable")?;
    let whole = format!("{TOO_LITTLE_MEMORY}{most}{TOO_LITTLE_AT_MOST}{need} MiB");
    if *said != whole {
        return Err(format!("the record ends {said:?}, and not with {whole:?}"));
    }
    // What is usable at once is part of the most there can be, which is less than the machine has.
    if most < usable || most > mib || most >= need {
        return Err(format!(
            "{most} MiB at most cannot be right: {usable} MiB are usable at once, the machine has {mib} MiB, and the checks need {need} MiB"
        ));
    }
    Ok(())
}

/// The kernel's lines of `serial`, in their order.
fn kernel_lines(serial: &str) -> Vec<&str> {
    serial
        .lines()
        .filter(|line| line.starts_with("intuence-kernel: "))
        .collect()
}

#[cfg(test)]
mod tests {
    use framekernel::bootproof::TOO_LITTLE_FREE;
    use framekernel::quota::Shortfall;

    use super::*;
    use crate::{EARLY_STOP_MIB, STOP_EXCEPTION, STOP_PANIC, little_memory_runs};

    /// Every line of the kernel's in a real start at 64 MiB with QEMU 11.2.0, on 2026-12-26: it stopped at its first
    /// tables.
    const EARLY: &str = "\
intuence-kernel: console: framebuffer 1280x800 at 0x80000000, stride 5120, red 0xff0000 green 0xff00 blue 0xff: 160x50 text cells, scale 1
intuence-kernel: console: the loader named no UART from the SPCR; COM1 and the screen until the SPCR is read
intuence-kernel: Intuence Operating System 0.1.0-alpha.1.dev Framekernel (build 0)
intuence-kernel: boot info 0.9, 34 memory regions, 3 MiB usable
intuence-kernel: loaded at 0xffffffff80c00000 (physical 0x52b000), span 0x2d5000 bytes; direct map at 0xffff8bbc40000000 (KASLR)
intuence-kernel: ACPI RSDP at 0x3e5d014
intuence-kernel: kernel segment 0: R at 0xffffffff80c00000, 89 pages
intuence-kernel: kernel segment 1: RX at 0xffffffff80c59000, 566 pages
intuence-kernel: kernel segment 2: R at 0xffffffff80e8f000, 11 pages
intuence-kernel: kernel segment 3: RW at 0xffffffff80e9a000, 59 pages
intuence-kernel: the APIC cannot start before the CPU's tables
intuence-kernel: GDT, TSS and IDT loaded (32 exception vectors)
intuence-kernel: exception 3 (#BP breakpoint) at rip image +0x22c890, error code 0x0
intuence-kernel: breakpoint handled; resuming
intuence-kernel: CPU: x86-64 level 3 (baseline v3 true); SSE true, AVX2 true, FMA true, BMI2 true, RDSEED true, PCID false, INVPCID false, FSGSBASE true; XSAVE area 2696 bytes, XCR0 0x7
intuence-kernel: CPU identity: AuthenticAMD family 06h (6) model 06h stepping 3 (leaf 1 EAX 00000663h): older than Zen 5; outside the declared scope, a bench machine: AMD family below 1Ah, where Zen 5 begins (ADR-0009 A2); reported under a hypervisor, which can report any identity; no erratum listed for it
intuence-kernel: begins: frame-pointer backtrace
intuence-kernel: backtrace: 4 frames from a known call chain, all in the kernel image true
intuence-kernel: no usable region can hold the 729-page frame bitmap and table pool
intuence-kernel: too little memory: 54 MiB at most, and the checks need 104 MiB
";

    /// The lines that [`check_little_memory`] reads, of a real start at 64 MiB with QEMU 11.1.3 on 2026-12-23, which
    /// got as far as its checks: from its first line to the console's proof. [`later`] puts the record together.
    const LATER_TO_THE_CONSOLE: &str = "\
intuence-kernel: Intuence Operating System 0.1.0-alpha.1 Framekernel (build 0)
intuence-kernel: boot info 0.9, 36 memory regions, 6 MiB usable
intuence-kernel: begins: frame-pointer backtrace
intuence-kernel: backtrace: 4 frames from a known call chain, all in the kernel image true
intuence-kernel: frame allocator: 814 free frames (3 MiB), bitmap of 1 pages at 0x17a0000
intuence-kernel: begins: kernel page tables
intuence-kernel: page tables loaded: 403 tables, 51 MiB direct map, 1738 image pages, 4555 4 KiB and 20 2 MiB leaves; global pages true
intuence-kernel: begins: frame allocator
intuence-kernel: begins: bus-master quiesce
intuence-kernel: begins: kernel heap
intuence-kernel: begins: APIC timer
intuence-kernel: begins: bus transactions settled
intuence-kernel: begins: NMI delivery; NMI stack
intuence-kernel: begins: clock sources
intuence-kernel: begins: I/O APIC routing
intuence-kernel: begins: IOMMU bring-up
intuence-kernel: begins: application processors
intuence-kernel: begins: per-processor control state
intuence-kernel: begins: FPU format
intuence-kernel: begins: speculation controls
intuence-kernel: begins: index and address clamps
intuence-kernel: begins: boot steps run once
intuence-kernel: begins: CPU topology
intuence-kernel: begins: NUMA affinities
intuence-kernel: numa: 2 nodes, 2 cpus, 3 memory ranges, 63 MiB; consistent true
intuence-kernel: begins: NUMA distances
intuence-kernel: begins: scheduling domains
intuence-kernel: begins: ACPI tables
intuence-kernel: begins: measured stack at boot
intuence-kernel: begins: AML interpreter
intuence-kernel: begins: random-number generator
intuence-kernel: memory: too little for the checks: 47 MiB free as they begin, and they need 104 MiB
intuence-kernel: kernel bound: the root holds 0 KiB: 48856 KiB of free frames less a reserve of 65536 KiB kept for the kernel's own use; a second sizing is refused and changes nothing: true
intuence-kernel: begins: preemption; scheduler fairness
intuence-kernel: begins: scheduler weights
intuence-kernel: begins: SIMD state across switches
intuence-kernel: begins: thread lifecycle
intuence-kernel: begins: refused spawns
intuence-kernel: begins: ring-3 isolation
intuence-kernel: begins: TSC consistency
intuence-kernel: begins: monotonic clock
intuence-kernel: begins: concurrent console
";

    /// The same record's lines from the end of the console's proof to its last.
    const LATER_FROM_THE_CONSOLE: &str = "\
intuence-kernel: console: 40 lines from a writer that cannot wait filled the UART's queue; the next writer waited for room: true, and when it went on the queue was empty: true
intuence-kernel: begins: TLB shootdown
intuence-kernel: begins: wait queues; wait timing
intuence-kernel: begins: IPC and handles
intuence-kernel: begins: process and thread objects
intuence-kernel: begins: kernel half fixed at boot
intuence-kernel: begins: live address spaces
intuence-kernel: begins: a message's writer
intuence-kernel: begins: process start
intuence-kernel: begins: a Rust program in ring 3
intuence-kernel: begins: system.core and the call pin
intuence-kernel: begins: the flags at a thread's entry
intuence-kernel: begins: the service directory
intuence-kernel: begins: memory objects
intuence-kernel: begins: events and ports
intuence-kernel: begins: the clock as ring 3 reads it
intuence-kernel: begins: sealed image
intuence-kernel: begins: kernel stacks
intuence-kernel: begins: thread reaping
intuence-kernel: begins: measured stack in a thread
intuence-kernel: begins: the kernel-wide bound
intuence-kernel: begins: thread migration: integrity
intuence-kernel: begins: thread migration: delivery
intuence-kernel: begins: load balancing
intuence-kernel: begins: affinity
intuence-kernel: begins: scheduling classes
intuence-kernel: begins: CPU accounting
intuence-kernel: begins: display
intuence-kernel: begins: IBPB at each change of process
intuence-kernel: begins: the isolation example
intuence-kernel: begins: the messages example
intuence-kernel: begins: hardware capacity
intuence-kernel: boot refused: ring-3 isolation, IPC and handles, process and thread objects, live address spaces, a message's writer, process start, a Rust program in ring 3, system.core and the call pin, the flags at a thread's entry, the service directory, memory objects, events and ports, the kernel-wide bound, IBPB at each change of process failed; the kernel stops rather than run without them (ADR-0013)
intuence-kernel: too little memory: 47 MiB free as the checks began, and they need 104 MiB
";

    /// The line of the first tables, which an early record never has.
    const TABLES: &str = "intuence-kernel: frame allocator: 814 free frames (3 MiB), bitmap of 1 pages at 0x17a0000\n";
    /// A line of the kernel's that no marker names.
    const UNNAMED: &str = "intuence-kernel: a line that no marker names\n";
    /// The early record's reason and its last line, as far as the figure that a change of the checks changes.
    const NO_ROOM: &str = "intuence-kernel: no usable region can hold ";
    const AT_MOST: &str = "intuence-kernel: too little memory: 54 MiB at most";

    /// The early record. What the checks need is the figure of the kernel that this tree builds, as in [`later`].
    fn early() -> String {
        needing(EARLY)
    }

    /// The later record. The console proof's lines are made here in the kernel's form: the real ones came in this
    /// order, 20 of each processor, one of each by turns, and then 40 of the writer that cannot wait.
    fn later() -> String {
        let mut record = needing(LATER_TO_THE_CONSOLE);
        for line in 0..20 {
            for (cpu, letter) in [(0, "a"), (1, "b")] {
                let payload = letter.repeat(60);
                record.push_str(&format!(
                    "intuence-kernel: console: CPU {cpu} line {line} of 20: {payload}\n"
                ));
            }
        }
        record.push_str("intuence-kernel: console: 2 processors printed 20 lines each at once\n");
        for line in 0..40 {
            let dots = ".".repeat(60);
            record.push_str(&format!(
                "intuence-kernel: console: a line that cannot wait: {line}: {dots}\n"
            ));
        }
        record + &needing(LATER_FROM_THE_CONSOLE)
    }

    /// `record` with the need of this tree's kernel in place of the 104 MiB of the kernels that wrote it.
    fn needing(record: &str) -> String {
        record.replace(
            "need 104 MiB",
            &format!("need {} MiB", Shortfall::need_mib()),
        )
    }

    /// `record` with `new` in place of `old`, which it has once.
    fn with(record: &str, old: &str, new: &str) -> String {
        assert_eq!(record.matches(old).count(), 1, "{old:?}");
        record.replace(old, new)
    }

    /// The settings of the machine that this is about, as the command has them.
    fn machine() -> Settings {
        let runs = little_memory_runs(&Settings::default());
        let settings = runs[2].settings.clone();
        assert_eq!(settings.memory.mib(), EARLY_STOP_MIB);
        settings
    }

    fn done(serial: &str) -> Completed {
        Completed {
            serial: serial.into(),
            screen: None,
            pictures: Vec::new(),
            com1: None,
            exited: false,
            quiet_before_exit: None,
            first_after_markers: None,
        }
    }

    /// Every record of `wrong` is refused, and for the reason that stands beside it.
    fn refused(wrong: &[(String, &str)]) {
        for (record, why) in wrong {
            let said = check(&done(record), &machine()).expect_err(why);
            assert!(said.contains(why), "{why:?} is not in {said:?}");
        }
    }

    /// The boot asks for the kernel's lines up to its first tables, then for the word on memory, and for nothing that
    /// comes between them; a failure of the kernel's own still ends it.
    #[test]
    fn the_boot_asks_for_what_both_endings_have() {
        let scenario = boot_scenario(&machine());
        let [.., marker, word] = scenario.markers.as_slice() else {
            panic!("{:?}", scenario.markers);
        };
        assert_eq!(word, TOO_LITTLE_MEMORY);
        assert!(
            marker.starts_with("intuence-kernel: backtrace: "),
            "{marker:?}"
        );
        assert!(!scenario.markers.iter().any(|m| m.contains("allocator: ")));
        assert!(!scenario.failures.contains(&STOP_UNUSABLE[1]));
        for still in [
            STOP_PANIC,
            STOP_EXCEPTION,
            STOP_UNUSABLE[0],
            STOP_UNUSABLE[4],
        ] {
            assert!(scenario.failures.contains(&still), "{still}");
        }
    }

    #[test]
    fn a_record_of_each_ending_passes_the_whole_check() {
        for (record, how) in [
            (early(), "at its first tables: "),
            (later(), "later, as its checks could not be paid for: "),
        ] {
            assert_eq!(check(&done(&record), &machine()), Ok(()));
            let ending = ending(&done(&record), &machine()).unwrap();
            assert!(ending.starts_with(how), "{ending}");
        }
    }

    #[test]
    fn an_early_record_with_a_line_too_many_or_too_few_is_refused() {
        let early = early();
        let last = "the kernel's last lines are";
        let reason = early.lines().find(|l| l.starts_with(NO_ROOM)).unwrap();
        let begin = "intuence-kernel: begins: frame-pointer backtrace\n";
        refused(&[
            // The first tables after all, before the kernel's reason.
            (with(&early, NO_ROOM, &format!("{TABLES}{NO_ROOM}")), last),
            // A line that no marker names, before the reason and behind it.
            (with(&early, NO_ROOM, &format!("{UNNAMED}{NO_ROOM}")), last),
            (with(&early, AT_MOST, &format!("{UNNAMED}{AT_MOST}")), last),
            // No reason, and another in its place.
            (with(&early, &format!("{reason}\n"), ""), last),
            (with(&early, reason, UNNAMED.trim_end()), last),
            // Two lines on one, and a check that begins twice.
            (
                with(&early, "; resuming\n", "; resuming"),
                "two kernel lines ran together",
            ),
            (with(&early, begin, &begin.repeat(2)), "twice"),
        ]);
    }

    /// Without the word on memory as the last line, the ending is judged as the later one, and has none of its lines.
    #[test]
    fn an_early_record_that_does_not_end_with_its_word_is_refused() {
        let early = early();
        let said = early.lines().next_back().unwrap();
        let need = Shortfall::need_mib();
        let free = format!("{TOO_LITTLE_MEMORY}47{TOO_LITTLE_FREE}{need} MiB");
        let proof = "console proof: expected lines";
        refused(&[
            // As before this item: the reason alone.
            (with(&early, &format!("{said}\n"), ""), proof),
            (format!("{early}{UNNAMED}"), proof),
            (with(&early, said, &free), proof),
            (String::new(), "no line of the kernel"),
        ]);
    }

    #[test]
    fn an_early_record_with_a_wrong_figure_is_refused() {
        let early = early();
        let need = Shortfall::need_mib();
        let most = |mib: u64| with(&early, "54 MiB at most", &format!("{mib} MiB at most"));
        let wrong = "cannot be right";
        refused(&[
            // Less than what is usable at once, more than the machine has, and enough.
            (most(2), wrong),
            (most(65), wrong),
            (most(need), wrong),
            // Another need than the kernel's.
            (
                with(
                    &early,
                    &format!("need {need} MiB"),
                    &format!("need {} MiB", need + 1),
                ),
                "and not with",
            ),
        ]);
        // Enough on a machine that could have it.
        let markers = boot_scenario(&machine()).markers;
        let enough = stopped_early(&most(need), need + 1, &markers).unwrap_err();
        assert!(enough.contains(wrong), "{enough}");
        for right in [3, 64] {
            assert_eq!(check(&done(&most(right)), &machine()), Ok(()));
        }
    }

    /// The line before the kernel's reason is known from the boot's markers, so a list that cannot tell it is an error.
    #[test]
    fn markers_that_do_not_tell_the_line_are_an_error() {
        let early = early();
        let held = |markers: &[&str]| {
            let markers: Vec<String> = markers.iter().map(|m| (*m).into()).collect();
            stopped_early(&early, 64, &markers)
        };
        let backtrace = "intuence-kernel: backtrace: ";
        assert_eq!(held(&[backtrace, TOO_LITTLE_MEMORY]), Ok(()));
        // As `swap_marker` leaves the list when it does not find what it swaps.
        let missing = "xtask: the marker \"one\" is missing";
        assert_eq!(held(&[backtrace, TOO_LITTLE_MEMORY, missing]), Ok(()));
        for none in [&[] as &[&str], &[TOO_LITTLE_MEMORY], &[backtrace]] {
            let said = held(none).unwrap_err();
            assert!(said.contains("nothing tells which line"), "{said}");
        }
        let other = held(&["intuence-kernel: begins: ", TOO_LITTLE_MEMORY]).unwrap_err();
        assert!(other.contains("the kernel's last lines are"), "{other}");
    }

    #[test]
    fn a_later_record_is_held_as_the_first_machine_s_is() {
        let later = later();
        let without = |part: &str| -> String {
            let lines = later.lines().filter(|line| !line.contains(part));
            lines.map(|line| format!("{line}\n")).collect()
        };
        let begin = "intuence-kernel: begins: kernel heap\n";
        refused(&[
            (
                without("console: CPU "),
                "console proof: expected lines 0..20",
            ),
            (without("cannot wait: 7: "), "line 7 that could not wait"),
            (without(": numa: "), "no line starting"),
            (without("boot refused: "), "and not with the refusal"),
            (with(&later, begin, &begin.repeat(2)), "twice"),
            (
                with(&later, "each at once\n", "each at once"),
                "two kernel lines ran together",
            ),
            // The two lines on memory with different figures.
            (with(&later, "48856 KiB", "50904 KiB"), "the record lacks"),
        ]);
    }
}
