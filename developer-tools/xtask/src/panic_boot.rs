//! TASKS items 239 and 242 (ADR-0021 G1 (b); owner item 450): `cargo xtask boot-panic`, boots of their own
//! in which the kernel panics while other processors go on. Each passes only if the whole report is the
//! last thing on the UART, and on the screen undisturbed, two seconds later: a report that is missing
//! fails as one that was drawn over does. Five boots of the one image, each on a plain machine whose
//! processors this command sets ([`MACHINES`]), make up its cases, listed below.
//!
//! The build is the kernel with one more flag, `--cfg origin_panic_boot` ([`CFG`]), given by
//! `toolchain::panic_boot_config` alone, into `target/panic-boot` ([`target`]). It is held apart from
//! every other image as the stack-overflow boot's is ([`crate::stack_overflow`], whose build and Clippy
//! it shares): its text, "panic boot" ([`MARKER`]), by F2 (`reproducible::gate`), which [`build`] shows
//! can see it, and its flag's name, with the one function that gives it, by F1 (`bench::gate`).
//!
//! What each case shows:
//!
//! - **four:** a program has the display and draws on CPU 1, CPU 2 is halted with interrupts off and
//!   CPU 3 prints without pause, so the report must say it stopped three;
//! - **three:** the console has the screen, CPU 1 prints without pause and CPU 2 panics at the moment the
//!   boot processor does, so one report of the two must follow, and say it stopped two;
//! - **one:** there is no other processor to stop, and the program is merely off the processor the
//!   kernel panics on;
//! - **five:** the console has the screen, CPU 1 prints without pause, CPU 2 and CPU 4 never answer, and
//!   CPU 3 answers no NMI and panics itself once the boot processor has: the report must say so of each, by
//!   number, and go on;
//! - **two:** CPU 1 panics, and the code of its message overflows its stack: the report must end where it
//!   was, with one line that says it failed and no second one after it.
//!
//! With three processors or more, the display's way back from a processor that answers nothing comes
//! before (`ipc_proof::display::unreached`). `boot-matrix` runs all five.

use std::time::{Duration, Instant};

use crate::settings::{Settings, Topology};
use crate::{
    Capture, Completed, Loader, Result, SCREEN_AGAIN, SCREEN_SEIZED, Scenario, check_screen,
    qemu_boot_failures, run_scenario, screen_start, stack_overflow, toolchain,
};

/// The text every line of this build holds and no other image may (F2).
pub(crate) const MARKER: &[u8] = b"panic boot";

/// The flag's name, which only [`FILES`] may hold (F1).
pub(crate) const CFG: &str = "origin_panic_boot";

/// The files that may name the flag, each for a reason (F1, as for the bench flag).
pub(crate) const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "the flag's check-cfg declaration"),
    ("framekernel/src/lib.rs", "the module's declaration"),
    ("framekernel/src/kernel.rs", "the call"),
    ("framekernel/src/panic_boot.rs", "the panic"),
    (
        "framekernel/frame/src/stop.rs",
        "the processors that stay in an NMI's handler, where no other reaches them",
    ),
    (
        "framekernel/frame/src/userspace.rs",
        "the stay in an address space that answers no shootdown",
    ),
    (
        "framekernel/src/ipc_proof/display.rs",
        "the declaration of its part on the display's way back",
    ),
    (
        "developer-tools/xtask/src/toolchain.rs",
        "the one place the flag is given",
    ),
    ("developer-tools/xtask/src/panic_boot.rs", "this command"),
];

/// The function that gives the flag, which only [`CONFIG_FILES`] may name (F1): a build that called
/// it would carry the flag without naming it.
pub(crate) const CONFIG_FN: &str = "panic_boot_config";

/// The files that may name [`CONFIG_FN`].
pub(crate) const CONFIG_FILES: &[(&str, &str)] = &[
    ("developer-tools/xtask/src/toolchain.rs", "its definition"),
    ("developer-tools/xtask/src/panic_boot.rs", "its one caller"),
];

/// The processor counts of the boots, each of which the kernel makes another case of.
const MACHINES: [u32; 5] = [4, 3, 1, 5, 2];

/// The start of the kernel's lines in this build.
const LINE: &str = "origin-kernel: panic boot";

/// What the kernel panics with, whichever processor's report it is.
const PANIC: &str = "panic boot: on purpose";

/// The start of the line that says what became of the other processors, when the console had the screen
/// (`last_report::begin`). When a program had it, that is [`SCREEN_SEIZED`].
const STOPPED: &str = "origin-kernel: for this report: ";

/// What a line of the thread that prints without pause holds.
const PRINTS: &str = " prints without pause, line ";

/// What the line about the other processors ends with, if one of them had failed too: its number follows.
const FAILED_TOO: &str = "; failed too, unreported: CPU ";

/// The line that ends a report that failed in its turn.
const REPORT_FAILED: &str = "origin-kernel: this report failed in its turn, and ends here";

/// How long the output is read on after the report, before the screen is looked at: nothing may
/// follow the report, and a program that still drew would have drawn over it by then.
const QUIET: Duration = Duration::from_secs(2);

/// Where this build goes, apart from every other build.
pub(crate) fn target() -> std::path::PathBuf {
    crate::target_dir().join("panic-boot")
}

/// `cargo xtask boot-panic`: Clippy on the build, the build, and the five boots, with how
/// long each took. `ORIGIN_BOOT_TEST_ONLY` picks boots by label, as for `boot-bench`.
pub(crate) fn boot(base: &Settings) -> Result {
    let started = Instant::now();
    stack_overflow::clippy_with(&target(), toolchain::panic_boot_config()?)?;
    let building = Instant::now();
    let kernel = build()?;
    let built = building.elapsed().as_secs();
    let all: Vec<(Scenario, Vec<u8>)> = MACHINES
        .iter()
        .map(|&cpus| (scenario(cpus), kernel.clone()))
        .collect();
    let chosen = crate::select_scenarios(&all, &base.only)?;
    let mut times = Vec::new();
    for (scenario, kernel) in chosen {
        let cpus = MACHINES
            .into_iter()
            .find(|&cpus| label(cpus) == scenario.label)
            .ok_or("a panic-boot scenario with no machine")?;
        let said = format!(
            "xtask: boot-panic: a plain machine of {cpus} processor{}",
            if cpus == 1 { "" } else { "s" }
        );
        println!("{said}");
        let settings = Settings {
            topology: Topology::Plain(cpus),
            ..base.clone()
        };
        let booting = Instant::now();
        run_scenario(scenario, kernel, &settings, Some(&said))
            .map_err(|e| format!("boot-panic with {cpus} processors: {e}"))?;
        times.push(format!(
            "{} {} s",
            scenario.label,
            booting.elapsed().as_secs()
        ));
    }
    println!(
        "xtask: boot-panic passed ({} of {} boots: in each the kernel panicked, with a program drawing on the screen, a second processor panicking too, two that never answered or a report that failed in its turn, and one report was the last thing on the UART and, {} s later, the last on the screen) in {} s: the build {built} s; {}",
        times.len(),
        all.len(),
        QUIET.as_secs(),
        started.elapsed().as_secs(),
        times.join(", ")
    );
    Ok(())
}

/// The label of the boot on `cpus` processors, which `ORIGIN_BOOT_TEST_ONLY` matches. It has no
/// comma, which the filter splits on.
fn label(cpus: u32) -> &'static str {
    match cpus {
        1 => "panic with the display lent on 1 processor",
        2 => "panic whose report fails on one of 2 processors",
        3 => "panic on two of 3 processors at once",
        5 => "panic while two of 5 processors never answer",
        _ => "panic with the display lent on 4 processors",
    }
}

/// Builds, packs and signs the kernel with the flag, and returns the signed image. Fails unless
/// the unsigned image holds [`MARKER`] (F2's control).
pub(crate) fn build() -> Result<Vec<u8>> {
    stack_overflow::build_with(
        &target(),
        &toolchain::panic_boot_config()?,
        MARKER,
        "KERNEL.panic-boot.ONBF",
    )
}

/// The boot on a plain machine of `cpus` processors.
fn scenario(cpus: u32) -> Scenario {
    let mut failures = qemu_boot_failures();
    // The panic is this boot's result. One before it has no such line before it, and the markers
    // want them in order.
    failures.retain(|f| *f != "origin-kernel: panic:");
    failures.push("panic boot failed");
    Scenario {
        label: label(cpus),
        loader: Loader::Verifying,
        markers: markers(cpus),
        failures,
        check: Some(check),
        stderr: vec![],
        capture: Capture::Com1AndScreen,
        qemu_args: None,
        quiet: Some(QUIET),
    }
}

/// The first line the kernel prints of the case itself, on `cpus` processors.
fn first_line(cpus: u32) -> String {
    let lent = |on: u32, halted: u32, print: u32| {
        format!(
            "{LINE} (TASKS item 239): a program draws on the whole screen without pause, on CPU {on} of {cpus}; processors halted with interrupts off: {halted}; that print without pause: {print}; the boot processor panics"
        )
    };
    match cpus {
        1 => lent(0, 0, 0),
        3 => format!(
            "{LINE} (TASKS item 242): the console has the screen; CPU 1 of 3 prints without pause; CPU 2 panics at the moment the boot processor does"
        ),
        5 => format!(
            "{LINE} (TASKS item 242): the console has the screen; CPU 1 of 5 prints without pause; CPU 2 and CPU 4 never answer; CPU 3 panics in an NMI's handler; the boot processor panics"
        ),
        2 => format!(
            "{LINE} (TASKS item 242): the console has the screen; CPU 1 of 2 panics, and the code of its message overflows its stack"
        ),
        _ => lent(1, 1, 1),
    }
}

/// The line that says what became of the other processors.
fn stopped_line(cpus: u32) -> String {
    let begins = if lent(cpus) { SCREEN_SEIZED } else { STOPPED };
    if cpus == 5 {
        return format!(
            "{begins}2 of 4 other processors did not answer and may still run: CPU 2, CPU 4{FAILED_TOO}3"
        );
    }
    format!("{begins}{} other processors stopped", cpus - 1)
}

/// How the report's last line begins, and what it is.
fn last_line(cpus: u32) -> (&'static str, &'static str) {
    if cpus == 2 {
        (REPORT_FAILED, "that the report failed in its turn")
    } else {
        ("origin-kernel: backtrace: ", "the backtrace")
    }
}

/// Whether `line` is the one about the other processors. Of two that panic at once, the one without the
/// report is named if it had panicked by the time the stop reached it.
fn says_what_stopped(line: &str, cpus: u32) -> bool {
    let wanted = stopped_line(cpus);
    line == wanted
        || cpus == 3
            && ["0", "2"]
                .iter()
                .any(|cpu| line == format!("{wanted}{FAILED_TOO}{cpu}"))
}

/// Whether a program has the display when the kernel panics.
fn lent(cpus: u32) -> bool {
    matches!(cpus, 1 | 4)
}

/// Which processor prints without pause, if one does.
fn printer(cpus: u32) -> Option<u32> {
    match cpus {
        3 | 5 => Some(1),
        4 => Some(3),
        _ => None,
    }
}

/// The lines the boot must print, in order.
fn markers(cpus: u32) -> Vec<String> {
    let mut lines = Vec::new();
    if cpus >= 3 {
        let seen = "while the processor stayed nobody had the screen: true, and another process was refused it: true; once it had left, the console had it: true";
        let left = format!("'s space any more; {SCREEN_AGAIN}");
        lines.extend([
            "was told to give it back, but CPU 2 did not answer and may still reach the screen: nobody has it until none can".into(),
            left.clone(),
            format!(
                "{LINE}: unreached: taken from a holder that drew: true, while CPU 2 in its space answered nothing: true; its next write faulted and it ended: true; {seen}"
            ),
            "closed its handle, but CPU 2 did not answer and may still reach the screen: nobody has it until none can".into(),
            left,
            format!(
                "{LINE}: unreached: unmapped by its holder, which was told that a processor did not answer: true; it closed its handle and ended: true; {seen}"
            ),
        ]);
    }
    lines.extend([
        first_line(cpus),
        stopped_line(cpus) + "\n",
        "origin-kernel: panic: ".into(),
        PANIC.into(),
    ]);
    lines.push(last_line(cpus).0.into());
    lines
}

/// The whole boot: QEMU did not reset the machine, which under `-no-reboot` ends it, the report is
/// the last thing said ([`check_text`]), and the screen shows it and nothing else.
fn check(done: &Completed, _: &Settings) -> Result {
    if done.exited {
        return Err("QEMU exited by itself: under -no-reboot that is the machine resetting".into());
    }
    check_text(&done.serial)?;
    check_screen(done)
}

/// After the case's first line: what the printing thread still said, then the line that says what became
/// of the other processors, one panic, and nothing else. Where a program had the display, the screen's
/// text begins with the line that took it, so that comparing it with the screen compares the report.
fn check_text(serial: &str) -> Result {
    let cpus = MACHINES
        .into_iter()
        .find(|&cpus| serial.contains(&first_line(cpus)))
        .ok_or("no first line of the panic boot's case")?;
    let first = serial.find(&first_line(cpus)).unwrap_or(0);
    let after = &serial[first..];
    let printer = printer(cpus).map(|cpu| format!("{LINE}: CPU {cpu}{PRINTS}"));
    let lines: Vec<&str> = after
        .lines()
        .skip(1)
        .skip_while(|line| printer.as_ref().is_some_and(|p| line.starts_with(p)))
        .collect();
    let (stopped, report) = lines
        .split_first()
        .ok_or("nothing follows the case's line")?;
    let expected = [
        ("origin-kernel: panic: ", "the panic"),
        (PANIC, "what it panics with"),
        last_line(cpus),
    ];
    if report.len() != expected.len() {
        return Err(format!(
            "{} lines follow where the line about the other processors and the {} of the report are all there may be: {:?}",
            lines.len(),
            expected.len(),
            &lines[..lines.len().min(8)]
        ));
    }
    if !says_what_stopped(stopped, cpus) {
        return Err(format!(
            "{stopped:?} stands where {:?} must be",
            stopped_line(cpus)
        ));
    }
    for (line, (begins, what)) in report.iter().zip(expected) {
        if !line.starts_with(begins) {
            return Err(format!("{line:?} stands where {what} must be"));
        }
    }
    // What the stopped processors had printed is there, whole: none was stopped with a line of its own
    // half out, or with one still in the console's queue.
    if let Some(printer) = &printer {
        let numbers = serial.lines().filter_map(|line| line.strip_prefix(printer));
        for (k, number) in numbers.enumerate() {
            if number != k.to_string() {
                return Err(format!(
                    "{printer}{number} stands where its line {k} must be"
                ));
            }
        }
    }
    let start = screen_start(serial)?;
    if lent(cpus) && !serial[start..].starts_with(stopped) {
        return Err("the screen does not begin with the line that takes it".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A boot's output, as the kernel prints it on a machine of `cpus`.
    fn passing(cpus: u32) -> String {
        let way_back: String = if cpus >= 3 {
            markers(cpus)[..6]
                .iter()
                .map(|line| {
                    let begins = if line.starts_with(LINE) {
                        ""
                    } else {
                        "origin-kernel: display: process 157 "
                    };
                    format!("{begins}{line}\n")
                })
                .collect()
        } else {
            String::new()
        };
        let printed = |lines: std::ops::Range<u32>| -> String {
            let Some(cpu) = printer(cpus) else {
                return String::new();
            };
            lines
                .map(|k| format!("{LINE}: CPU {cpu}{PRINTS}{k}\n"))
                .collect()
        };
        format!(
            "origin-kernel: console: framebuffer 1280x800\n\
             origin-kernel: display: process 157 ended; {SCREEN_AGAIN}\n\
             {way_back}{}{}\n{}{}\n\
             origin-kernel: panic: panicked at framekernel/src/panic_boot.rs:90:5:\n\
             {PANIC}{}\n{}{}\n",
            printed(0..22),
            first_line(cpus),
            printed(22..25),
            stopped_line(cpus),
            if cpus == 3 {
                ", on another processor"
            } else {
                ""
            },
            last_line(cpus).0,
            if cpus == 2 {
                ""
            } else {
                "image +0x1f20, image +0x2000"
            },
        )
    }

    #[test]
    fn a_boot_whose_report_is_the_last_thing_said_passes() {
        for cpus in MACHINES {
            let text = passing(cpus);
            assert_eq!(check_text(&text), Ok(()), "{cpus}");
            // The markers are the lines' parts, in order.
            let mut at = 0;
            for marker in markers(cpus) {
                let found = text[at..].find(&marker).expect(&marker);
                at += found + marker.len();
            }
        }
    }

    #[test]
    fn anything_after_the_report_or_between_its_lines_fails() {
        for cpus in MACHINES {
            let more = passing(cpus) + "origin-kernel: boot verdict: ...\n";
            assert!(check_text(&more).unwrap_err().contains("5 lines follow"));
            let printer = format!("{LINE}: CPU 1{PRINTS}26\n");
            let between = passing(cpus).replace(PANIC, &format!("{printer}{PANIC}"));
            assert!(check_text(&between).is_err());
            let after = passing(cpus) + &printer;
            assert!(check_text(&after).is_err());
        }
    }

    /// Of two processors that panic at once, the second's report is one too many, wherever it is.
    #[test]
    fn a_second_report_fails() {
        let text = passing(3);
        let report = &text[text.find("origin-kernel: panic: ").unwrap()..];
        assert!(check_text(&(text.clone() + report)).is_err());
        let panics = "origin-kernel: panic: panicked at x:1:1:\n";
        let mixed = text.replace(
            "origin-kernel: backtrace:",
            &format!("{panics}origin-kernel: backtrace:"),
        );
        assert!(check_text(&mixed).is_err());
    }

    #[test]
    fn a_report_that_is_missing_or_did_not_take_the_screen_fails() {
        for cpus in MACHINES {
            let text = passing(cpus);
            let cut = &text[..text.find("origin-kernel: panic:").unwrap()];
            assert!(check_text(cut).unwrap_err().contains("1 lines follow"));
            // Nobody was stopped: the report begins at once.
            let kept = text.replace(&(stopped_line(cpus) + "\n"), "");
            assert!(check_text(&kept).unwrap_err().contains("3 lines follow"));
        }
        // The kernel panicked without taking the screen: the text on it would begin before.
        let kept = passing(4).replace(SCREEN_SEIZED, STOPPED);
        assert!(check_text(&kept).unwrap_err().contains("must be"));
    }

    /// The exception inside the report has a report of its own: the kernel did not end there. Nor may the
    /// report go on past it, or end without a word.
    #[test]
    fn a_report_of_the_reports_own_failure_fails() {
        let exception =
            "origin-kernel: exception 8 (double fault) at rip image +0x1f20, error code 0x0";
        let text = passing(2) + exception + "\n";
        assert!(check_text(&text).unwrap_err().contains("5 lines follow"));
        for instead in [exception, "origin-kernel: backtrace: image +0x1f20"] {
            let text = passing(2).replace(REPORT_FAILED, instead);
            assert!(
                check_text(&text)
                    .unwrap_err()
                    .contains("that the report failed in its turn must be")
            );
        }
        let text = passing(2).replace(&format!("{REPORT_FAILED}\n"), "");
        assert!(check_text(&text).unwrap_err().contains("3 lines follow"));
    }

    /// Of two that panic at once, the one without the report may be named, whichever it is, and no other.
    #[test]
    fn the_one_that_failed_too_may_be_named() {
        for (cpu, right) in [(0, true), (2, true), (1, false), (3, false)] {
            let text = passing(3).replace(
                "2 other processors stopped",
                &format!("2 other processors stopped{FAILED_TOO}{cpu}"),
            );
            assert_eq!(check_text(&text).is_ok(), right, "{cpu}");
        }
        // With five it must be: the one that takes no NMI was stopped by nothing else.
        let text = passing(5).replace(&format!("{FAILED_TOO}3"), "");
        assert!(check_text(&text).unwrap_err().contains("must be"));
    }

    /// A line of the printing thread's that never came out, or came out twice.
    #[test]
    fn a_lost_line_fails() {
        for cpus in [3, 4, 5] {
            let printer = format!("{LINE}: CPU {}{PRINTS}", printer(cpus).unwrap());
            for lost in [0, 7, 23] {
                let text = passing(cpus).replace(&format!("{printer}{lost}\n"), "");
                assert!(
                    check_text(&text)
                        .unwrap_err()
                        .contains(&format!("where its line {lost} must be"))
                );
            }
            let twice = passing(cpus).replace(
                &format!("{printer}5\n"),
                &format!("{printer}5\n{printer}5\n"),
            );
            assert!(check_text(&twice).is_err());
        }
    }

    /// The processors that never answer are named, each and no other.
    #[test]
    fn the_silent_are_named_by_number() {
        let text = passing(5);
        assert_eq!(check_text(&text), Ok(()));
        for wrong in [
            "CPU 2",
            "CPU 2, CPU 3",
            "CPU 2, CPU 4, CPU 1",
            "CPU 4, CPU 2",
        ] {
            let text = text.replace(
                "may still run: CPU 2, CPU 4",
                &format!("may still run: {wrong}"),
            );
            assert!(
                check_text(&text).unwrap_err().contains("must be"),
                "{wrong}"
            );
        }
        let text = text.replace(
            "2 of 4 other processors did not answer and may still run: CPU 2, CPU 4",
            "4 other processors stopped",
        );
        assert!(check_text(&text).is_err());
    }

    #[test]
    fn a_processor_that_did_not_stop_fails() {
        for cpus in [4, 3] {
            let all = format!("{} other processors stopped", cpus - 1);
            let text = passing(cpus).replace(
                &all,
                &format!(
                    "1 of {} other processors did not answer and may still run: CPU 2",
                    cpus - 1
                ),
            );
            assert!(check_text(&text).unwrap_err().contains("must be"));
            assert!(!text.contains(&(stopped_line(cpus) + "\n")));
        }
    }
}
