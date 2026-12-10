//! TASKS items 239 and 242 (ADR-0021 G1 (b); owner item 450): `cargo xtask boot-panic`, boots of their own
//! in which the kernel panics while other processors go on. Each passes only if the whole report is the
//! last thing on the UART, and on the screen undisturbed, two seconds later: a report that is missing
//! fails as one that was drawn over does. Seven boots of the one image, each on a plain machine whose
//! processors this command sets ([`MACHINES`]), make up its cases, listed below.
//!
//! The build is the kernel with one more flag, `--cfg intuence_panic_boot` ([`CFG`]), given by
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
//! - **five:** the console has the screen, CPU 2 and CPU 4 never answer, CPU 4 with the console's lock, which
//!   CPU 1 waits for to print, and CPU 3 answers no NMI and panics itself once the boot processor has: the
//!   report must say so of each, by number, and go on without the lock;
//! - **two:** CPU 1 panics, and the code of its message overflows its stack: the report must end where it
//!   was, with one line that says it failed and no second one after it;
//! - **six:** CPU 5 panics as it starts, once it has answered the boot processor: it must stop that one. The
//!   four before it wait for their schedulers to begin, and are not asked;
//! - **seven:** CPU 6 panics as it starts, before it can send an NMI: it must say so, and the boot processor,
//!   which waits for it, must not reset it, and must say nothing more.
//!
//! With three to five processors, the display's way back from a processor that answers nothing, and from a
//! space that is being changed, comes before (`ipc_proof::display::unreached`). `boot-matrix` runs all seven.
//!
//! **The alpha's kernel** ([`boot_alpha`]; TASKS item 255) is built once more with this flag too, and booted by
//! `boot-alpha` as two of these cases, with four processors and with two. Its screen shows a page and not the
//! log, so a report must take the page's place: the page is looked for first, and the report is judged as in
//! every other boot here.
//!
//! **A processor that is late** ([`LATE`]): the kernel waits a tenth of a second for the others, and a host
//! that is loaded may not run a virtual one for that long. If that is all that is wrong with a boot, it is
//! run again, three times in all, and each is said: the rule is the kernel's, and the machine under it is not
//! what is judged.

use std::time::{Duration, Instant};

use crate::settings::{Settings, Topology};
use crate::{
    Capture, Completed, Loader, Looks, Result, SCREEN_AGAIN, SCREEN_SEIZED, Scenario, alpha,
    check_screen, check_screen_text, qemu_boot_failures, run_scenario, screen_start,
    stack_overflow, toolchain,
};

/// The text every line of this build holds and no other image may (F2).
pub(crate) const MARKER: &[u8] = b"panic boot";

/// The flag's name, which only [`FILES`] may hold (F1).
pub(crate) const CFG: &str = "intuence_panic_boot";

/// The files that may name the flag, each for a reason (F1, as for the bench flag).
pub(crate) const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "the flag's check-cfg declaration"),
    ("framekernel/src/lib.rs", "the module's declaration"),
    ("framekernel/src/kernel.rs", "the call"),
    ("framekernel/src/panic_boot.rs", "the panic"),
    (
        "framekernel/frame/src/stop.rs",
        "the processors that stay in an NMI's handler, where no other reaches them, and the one that fails as it starts",
    ),
    (
        "framekernel/frame/src/smp.rs",
        "the two places where a processor fails as it starts",
    ),
    (
        "framekernel/src/console.rs",
        "the section of the console's that never ends",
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

/// The function that gives this flag and the alpha's together, held in the same way.
pub(crate) const ALPHA_CONFIG_FN: &str = "alpha_panic_config";

/// The files that may name [`ALPHA_CONFIG_FN`].
pub(crate) const ALPHA_CONFIG_FILES: &[(&str, &str)] = CONFIG_FILES;

/// The processor counts of the boots, each of which the kernel makes another case of.
const MACHINES: [u32; 7] = [4, 3, 1, 5, 2, 6, 7];

/// What the error of a boot begins with that is wrong in nothing but that a processor which must answer was
/// later than the kernel waits.
const LATE: &str = "a processor was late: ";

/// How often such a boot is made, in all.
const RUNS: u32 = 3;

/// The start of the kernel's lines in this build.
const LINE: &str = "intuence-kernel: panic boot";

/// What the kernel panics with, whichever processor's report it is.
const PANIC: &str = "panic boot: on purpose";

/// The start of the line that says what became of the other processors, when the console had the screen
/// (`last_report::begin`). When a program had it, that is [`SCREEN_SEIZED`].
const STOPPED: &str = "intuence-kernel: for this report: ";

/// What a line of the thread that prints without pause holds.
const PRINTS: &str = " prints without pause, line ";

/// What the line about the other processors ends with, if one of them had failed too: its number follows.
const FAILED_TOO: &str = "; failed too, unreported: CPU ";

/// The line that ends a report that failed in its turn.
const REPORT_FAILED: &str = "intuence-kernel: this report failed in its turn, and ends here";

/// How long the output is read on after the report, before the screen is looked at: nothing may
/// follow the report, and a program that still drew would have drawn over it by then.
const QUIET: Duration = Duration::from_secs(2);

/// Where this build goes, apart from every other build.
pub(crate) fn target() -> std::path::PathBuf {
    crate::target_dir().join("panic-boot")
}

/// `cargo xtask boot-panic`: Clippy on the build, the build, and the seven boots, with how
/// long each took. `INTUENCE_BOOT_TEST_ONLY` picks boots by label, as for `boot-bench`.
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
        let booting = Instant::now();
        boot_on(cpus, scenario, kernel, base)?;
        times.push(format!(
            "{} {} s",
            scenario.label,
            booting.elapsed().as_secs()
        ));
    }
    println!(
        "xtask: boot-panic passed ({} of {} boots: in each the kernel panicked, with a program drawing on the screen, a second processor panicking too, two that never answered, a report that failed in its turn or a processor that failed as it started, and one report was the last thing on the UART and, {} s later, the last on the screen) in {} s: the build {built} s; {}",
        times.len(),
        all.len(),
        QUIET.as_secs(),
        started.elapsed().as_secs(),
        times.join(", ")
    );
    Ok(())
}

/// Boots `scenario` on a plain machine of `cpus` processors, again if all that is wrong is a late one.
fn boot_on(cpus: u32, scenario: &Scenario, kernel: &[u8], base: &Settings) -> Result {
    let said = format!(
        "xtask: boot-panic: a plain machine of {cpus} processor{}",
        if cpus == 1 { "" } else { "s" }
    );
    println!("{said}");
    let settings = Settings {
        topology: Topology::Plain(cpus),
        ..base.clone()
    };
    let mut run = 1;
    while let Err(e) = run_scenario(scenario, kernel, &settings, Some(&said)) {
        if run == RUNS || !e.contains(LATE) {
            return Err(format!("boot-panic with {cpus} processors: {e}"));
        }
        run += 1;
        println!(
            "xtask: boot-panic: with {cpus} processors {e}. Nothing else was wrong, and the host may not have run it: run {run} of {RUNS}"
        );
    }
    Ok(())
}

/// The alpha's kernel with this build's flag too, on four processors, where a program has the display, and on
/// two, where the report fails in its turn: the first page is there, and then the report is and not the page.
pub(crate) fn boot_alpha(base: &Settings) -> Result {
    let target = crate::target_dir().join("alpha-panic");
    let kernel = stack_overflow::build_with(
        &target,
        &toolchain::alpha_panic_config()?,
        MARKER,
        "KERNEL.alpha-panic.VNBF",
    )?;
    for (cpus, label) in [
        (4, "the alpha's panic with the display lent on 4 processors"),
        (
            2,
            "the alpha's panic whose report fails on one of 2 processors",
        ),
    ] {
        let scenario = Scenario {
            label,
            check: Some(|done, settings| {
                alpha::first_page_was_there(done)?;
                check(done, settings)
            }),
            picture: Some(Looks {
                during: &[alpha::EARLY],
                end: check_screen_text,
                typed: &[],
            }),
            built: Some(target.clone()),
            ..scenario(cpus)
        };
        boot_on(cpus, &scenario, &kernel, base)?;
    }
    Ok(())
}

/// The label of the boot on `cpus` processors, which `INTUENCE_BOOT_TEST_ONLY` matches. It has no
/// comma, which the filter splits on.
fn label(cpus: u32) -> &'static str {
    match cpus {
        1 => "panic with the display lent on 1 processor",
        2 => "panic whose report fails on one of 2 processors",
        3 => "panic on two of 3 processors at once",
        5 => "panic while two of 5 processors never answer",
        6 => "panic of the last of 6 processors as it starts",
        7 => "panic of the last of 7 processors before it can stop any",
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
        "KERNEL.panic-boot.VNBF",
    )
}

/// The boot on a plain machine of `cpus` processors.
fn scenario(cpus: u32) -> Scenario {
    let mut failures = qemu_boot_failures();
    // The panic is this boot's result. One before it has no such line before it, and the markers
    // want them in order.
    failures.retain(|f| *f != "intuence-kernel: panic:");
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
        picture: None,
        built: Some(target()),
    }
}

/// The first line the kernel prints of the case itself, on `cpus` processors. None if the processor that
/// fails does so as it starts: whatever the boot processor says is before its report.
fn first_line(cpus: u32) -> Option<String> {
    let lent = |on: u32, halted: u32, print: u32| {
        format!(
            "{LINE} (TASKS item 239): a program draws on the whole screen without pause, on CPU {on} of {cpus}; processors halted with interrupts off: {halted}; that print without pause: {print}; the boot processor panics"
        )
    };
    Some(match cpus {
        1 => lent(0, 0, 0),
        3 => format!(
            "{LINE} (TASKS item 242): the console has the screen; CPU 1 of 3 prints without pause; CPU 2 panics at the moment the boot processor does"
        ),
        5 => format!(
            "{LINE} (TASKS item 242): the console has the screen; CPU 2 of 5 never answers; CPU 4 never answers, with the console's lock; CPU 3 panics in an NMI's handler; CPU 1 waits to print; the boot processor panics"
        ),
        2 => format!(
            "{LINE} (TASKS item 242): the console has the screen; CPU 1 of 2 panics, and the code of its message overflows its stack"
        ),
        6 | 7 => return None,
        _ => lent(1, 1, 1),
    })
}

/// How the line begins that says what became of the other processors.
fn stopped_begins(cpus: u32) -> &'static str {
    if lent(cpus) { SCREEN_SEIZED } else { STOPPED }
}

/// That line.
fn stopped_line(cpus: u32) -> String {
    let begins = stopped_begins(cpus);
    match cpus {
        5 => format!(
            "{begins}2 of 4 other processors did not answer and may still run: CPU 2, CPU 4{FAILED_TOO}3"
        ),
        7 => format!("{begins}this processor cannot stop any other yet"),
        _ => format!("{begins}{} other processors stopped", asked(cpus)),
    }
}

/// How many other processors the one that reports asks to stop: those that are online. With six it fails
/// before any scheduler has begun, so that is the boot processor alone.
fn asked(cpus: u32) -> u32 {
    if cpus == 6 { 1 } else { cpus - 1 }
}

/// Whether `line` is that one, but for a processor that must answer and is named among those that did not.
fn names_a_late_one(line: &str, cpus: u32) -> bool {
    let of = format!(
        " of {} other processors did not answer and may still run: ",
        asked(cpus)
    );
    let silent = line
        .strip_prefix(stopped_begins(cpus))
        .and_then(|rest| Some(rest.split_once(&of)?.1.split(';').next()?.split(", ")));
    let Some(silent) = silent else {
        return false;
    };
    let meant: &[&str] = if cpus == 5 { &["CPU 2", "CPU 4"] } else { &[] };
    silent.clone().count() > meant.len()
        && meant.iter().all(|cpu| silent.clone().any(|s| s == *cpu))
}

/// How the report's last line begins, and what it is.
fn last_line(cpus: u32) -> (&'static str, &'static str) {
    if cpus == 2 {
        (REPORT_FAILED, "that the report failed in its turn")
    } else {
        ("intuence-kernel: backtrace: ", "the backtrace")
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

/// Which processor prints without pause, if one does. With five it waits for the console's lock, and nothing
/// it says may ever come out.
fn printer(cpus: u32) -> Option<u32> {
    match cpus {
        3 => Some(1),
        4 => Some(3),
        _ => None,
    }
}

/// The lines the boot must print, in order.
fn markers(cpus: u32) -> Vec<String> {
    let mut lines = Vec::new();
    if (3..=5).contains(&cpus) {
        let seen = "while the processor stayed nobody had the screen: true, and another process was refused it: true; once it had left, the console had it: true";
        let left = format!("'s space any more; {SCREEN_AGAIN}");
        // The end of the line. Its beginning depends on who finds it: the flow that took the display back says
        // what the holder did, and another processor's idle flow, which goes on with it, says whose space it is
        // (`display::take_back` and `display::retry`).
        let silent =
            "CPU 2 did not answer and may still reach the screen: nobody has it until none can";
        lines.extend([
            silent.into(),
            left.clone(),
            format!(
                "{LINE}: unreached: taken from a holder that drew: true, while CPU 2 in its space answered nothing: true; its next write faulted and it ended: true; {seen}"
            ),
            silent.into(),
            left.clone(),
            format!(
                "{LINE}: unreached: unmapped by its holder, which was told that a processor did not answer: true; it closed its handle and ended: true; {seen}"
            ),
            "was told to give it back, but a change of its address space does not end: nobody has the screen until it has".into(),
            left,
            format!(
                "{LINE}: unreached: taken from a holder that drew: true, while its address space was being changed: nobody had the screen: true, and another process was refused it: true; once that change had ended, the console had it: true; its next write faulted and it ended: true"
            ),
        ]);
    }
    lines.extend(first_line(cpus));
    // What it says is judged once the boot is over ([`check_text`]).
    lines.extend([
        stopped_begins(cpus).into(),
        "intuence-kernel: panic: ".into(),
        PANIC.into(),
    ]);
    lines.push(last_line(cpus).0.into());
    lines
}

/// The whole boot: QEMU did not reset the machine, which under `-no-reboot` ends it, the report is
/// the last thing said ([`check_text`]), and the screen shows it and nothing else.
fn check(done: &Completed, settings: &Settings) -> Result {
    let Topology::Plain(cpus) = settings.topology else {
        return Err("a panic boot on no plain machine".into());
    };
    if done.exited {
        return Err("QEMU exited by itself: under -no-reboot that is the machine resetting".into());
    }
    check_text(&done.serial, cpus)?;
    check_screen(done)
}

/// After the case's first line: what the printing thread still said, then the line that says what became
/// of the other processors, one panic, and nothing else. Without a first line, all that from the first line
/// of the report on. Where a program had the display, the screen's text begins with the line that took it, so
/// that comparing it with the screen compares the report.
fn check_text(serial: &str, cpus: u32) -> Result {
    let printer = printer(cpus).map(|cpu| format!("{LINE}: CPU {cpu}{PRINTS}"));
    let mut lines: Vec<&str> = serial.lines().collect();
    let begins = match first_line(cpus) {
        Some(first) => {
            let first = lines
                .iter()
                .position(|line| *line == first)
                .ok_or("no first line of the panic boot's case")?;
            let printed = lines[first + 1..]
                .iter()
                .take_while(|line| printer.as_ref().is_some_and(|p| line.starts_with(p)));
            first + 1 + printed.count()
        }
        None => lines
            .iter()
            .position(|line| line.starts_with(stopped_begins(cpus)))
            .ok_or("no line says what became of the other processors")?,
    };
    let lines = lines.split_off(begins);
    let (stopped, report) = lines
        .split_first()
        .ok_or("nothing follows the case's line")?;
    let expected = [
        ("intuence-kernel: panic: ", "the panic"),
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
    // Last, so that a boot with a late processor and nothing else wrong is told from any other.
    if !says_what_stopped(stopped, cpus) {
        return Err(format!(
            "{}{stopped:?} stands where {:?} must be",
            if names_a_late_one(stopped, cpus) {
                LATE
            } else {
                ""
            },
            stopped_line(cpus)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A boot's output, as the kernel prints it on a machine of `cpus`.
    fn passing(cpus: u32) -> String {
        let way_back: String = if (3..=5).contains(&cpus) {
            markers(cpus)[..9]
                .iter()
                .map(|line| {
                    let begins = if line.starts_with(LINE) {
                        ""
                    } else {
                        "intuence-kernel: display: process 157 "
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
        let before = match first_line(cpus) {
            Some(first) => format!(
                "intuence-kernel: display: process 157 ended; {SCREEN_AGAIN}\n{way_back}{first}\n"
            ),
            None => "intuence-kernel: CPU 4 (APIC ID 4) online\n".into(),
        };
        format!(
            "intuence-kernel: console: framebuffer 1280x800\n\
             {before}{}{}\n\
             intuence-kernel: panic: panicked at framekernel/src/panic_boot.rs:90:5:\n\
             {PANIC}{}\n{}{}\n",
            printed(0..25),
            stopped_line(cpus),
            match cpus {
                3 => ", on another processor",
                6 | 7 => ", as it starts",
                _ => "",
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
            assert_eq!(check_text(&text, cpus), Ok(()), "{cpus}");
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
            let more = passing(cpus) + "intuence-kernel: boot verdict: ...\n";
            assert!(
                check_text(&more, cpus)
                    .unwrap_err()
                    .contains("5 lines follow")
            );
            let printer = format!("{LINE}: CPU 1{PRINTS}26\n");
            let between = passing(cpus).replace(PANIC, &format!("{printer}{PANIC}"));
            assert!(check_text(&between, cpus).is_err());
            let after = passing(cpus) + &printer;
            assert!(check_text(&after, cpus).is_err());
        }
    }

    /// Of two processors that panic at once, the second's report is one too many, wherever it is.
    #[test]
    fn a_second_report_fails() {
        let text = passing(3);
        let report = &text[text.find("intuence-kernel: panic: ").unwrap()..];
        assert!(check_text(&(text.clone() + report), 3).is_err());
        let panics = "intuence-kernel: panic: panicked at x:1:1:\n";
        let mixed = text.replace(
            "intuence-kernel: backtrace:",
            &format!("{panics}intuence-kernel: backtrace:"),
        );
        assert!(check_text(&mixed, 3).is_err());
    }

    #[test]
    fn a_report_that_is_missing_or_did_not_take_the_screen_fails() {
        for cpus in MACHINES {
            let text = passing(cpus);
            let cut = &text[..text.find("intuence-kernel: panic:").unwrap()];
            assert!(
                check_text(cut, cpus)
                    .unwrap_err()
                    .contains("1 lines follow")
            );
            // Nobody was stopped: the report begins at once.
            let kept = text.replace(&(stopped_line(cpus) + "\n"), "");
            let error = check_text(&kept, cpus).unwrap_err();
            let said = match first_line(cpus) {
                Some(_) => "3 lines follow",
                None => "no line says",
            };
            assert!(error.contains(said), "{cpus}: {error}");
        }
        // The kernel panicked without taking the screen: the text on it would begin before.
        let kept = passing(4).replace(SCREEN_SEIZED, STOPPED);
        assert!(check_text(&kept, 4).unwrap_err().contains("does not begin"));
    }

    /// The exception inside the report has a report of its own: the kernel did not end there. Nor may the
    /// report go on past it, or end without a word.
    #[test]
    fn a_report_of_the_reports_own_failure_fails() {
        let exception =
            "intuence-kernel: exception 8 (double fault) at rip image +0x1f20, error code 0x0";
        let text = passing(2) + exception + "\n";
        assert!(check_text(&text, 2).unwrap_err().contains("5 lines follow"));
        for instead in [exception, "intuence-kernel: backtrace: image +0x1f20"] {
            let text = passing(2).replace(REPORT_FAILED, instead);
            assert!(
                check_text(&text, 2)
                    .unwrap_err()
                    .contains("that the report failed in its turn must be")
            );
        }
        let text = passing(2).replace(&format!("{REPORT_FAILED}\n"), "");
        assert!(check_text(&text, 2).unwrap_err().contains("3 lines follow"));
    }

    /// Of two that panic at once, the one without the report may be named, whichever it is, and no other.
    #[test]
    fn the_one_that_failed_too_may_be_named() {
        for (cpu, right) in [(0, true), (2, true), (1, false), (3, false)] {
            let text = passing(3).replace(
                "2 other processors stopped",
                &format!("2 other processors stopped{FAILED_TOO}{cpu}"),
            );
            assert_eq!(check_text(&text, 3).is_ok(), right, "{cpu}");
        }
        // With five it must be: the one that takes no NMI was stopped by nothing else.
        let text = passing(5).replace(&format!("{FAILED_TOO}3"), "");
        assert!(check_text(&text, 5).unwrap_err().contains("must be"));
    }

    /// A line of the printing thread's that never came out, or came out twice.
    #[test]
    fn a_lost_line_fails() {
        for cpus in [3, 4] {
            let printer = format!("{LINE}: CPU {}{PRINTS}", printer(cpus).unwrap());
            for lost in [0, 7, 23] {
                let text = passing(cpus).replace(&format!("{printer}{lost}\n"), "");
                assert!(
                    check_text(&text, cpus)
                        .unwrap_err()
                        .contains(&format!("where its line {lost} must be"))
                );
            }
            let twice = passing(cpus).replace(
                &format!("{printer}5\n"),
                &format!("{printer}5\n{printer}5\n"),
            );
            assert!(check_text(&twice, cpus).is_err());
        }
    }

    /// The processors that never answer are named, each and no other.
    #[test]
    fn the_silent_are_named_by_number() {
        let text = passing(5);
        assert_eq!(check_text(&text, 5), Ok(()));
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
                check_text(&text, 5).unwrap_err().contains("must be"),
                "{wrong}"
            );
        }
        let text = text.replace(
            "2 of 4 other processors did not answer and may still run: CPU 2, CPU 4",
            "4 other processors stopped",
        );
        assert!(check_text(&text, 5).is_err());
    }

    /// It fails, and the error says whether a late processor is all that was wrong: then, and only then, the
    /// boot is made again.
    #[test]
    fn a_processor_that_did_not_stop_fails() {
        let late = |text: &str, cpus| {
            let error = check_text(text, cpus).unwrap_err();
            (error.contains("must be"), error.starts_with(LATE))
        };
        for cpus in [4, 3, 6] {
            let all = format!("{} other processors stopped", asked(cpus));
            let one = format!(
                "1 of {} other processors did not answer and may still run: CPU 0",
                asked(cpus)
            );
            let text = passing(cpus).replace(&all, &one);
            assert_eq!(late(&text, cpus), (true, true), "{cpus}");
            // And something more.
            let more = text.clone() + "intuence-kernel: a line after the report\n";
            assert!(!check_text(&more, cpus).unwrap_err().starts_with(LATE));
            // The number of the others is wrong: none of them was late.
            let text = passing(cpus).replace(&all, &format!("{cpus} other processors stopped"));
            assert_eq!(late(&text, cpus), (true, false), "{cpus}");
        }
        // With five, those that never answer are no late ones; a third is.
        let named = |list: &str| passing(5).replace("CPU 2, CPU 4", list);
        assert_eq!(late(&named("CPU 1, CPU 2, CPU 4"), 5), (true, true));
        assert_eq!(late(&named("CPU 1, CPU 2"), 5), (true, false));
        assert_eq!(late(&named("CPU 1, CPU 2, CPU 3"), 5), (true, false));
    }

    /// Two flows may find that the silent processor did not answer, and each says so in its own words.
    #[test]
    fn whoever_finds_the_silent_processor_may_say_so() {
        let rest =
            "CPU 2 did not answer and may still reach the screen: nobody has it until none can";
        for begins in [
            "process 7 was told to give it back, but ",
            "process 7 closed its handle, but ",
            "process 7's space: ",
        ] {
            let line = format!("intuence-kernel: display: {begins}{rest}\n");
            for marker in [&markers(4)[0], &markers(4)[3]] {
                assert!(line.contains(marker.as_str()), "{line} {marker}");
            }
        }
    }

    /// A processor that failed before it could stop any other says so, and not that it stopped them.
    #[test]
    fn one_that_can_stop_nobody_says_so() {
        let text = passing(7).replace(
            "this processor cannot stop any other yet",
            "6 other processors stopped",
        );
        assert!(check_text(&text, 7).unwrap_err().contains("must be"));
        // The boot processor, which did not give way, went on.
        let on = passing(7) + "intuence-kernel: CPU 6 (APIC ID 6): no answer within 200 ms\n";
        assert!(check_text(&on, 7).unwrap_err().contains("5 lines follow"));
    }
}
