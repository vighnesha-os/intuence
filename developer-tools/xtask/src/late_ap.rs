//! TASKS item 250 (ADR-0008 C7 and its correction): `cargo xtask boot-late-ap`, a boot of its own in which
//! four processors give no answer at their start-up, the INIT sent to each is lost, and each goes on later.
//! It passes only if each stops by itself and the rest of the machine runs to its verdict as if they had
//! never been there (the kernel's `late_ap` module and `origin_frame::smp::late`).
//!
//! The build is the kernel with one more flag, `--cfg origin_late_ap` ([`CFG`]), given by
//! `toolchain::late_ap_config` alone, into `target/late-ap` ([`target`]). It is held apart from every other
//! image as the stack-overflow boot's is ([`crate::stack_overflow`], whose build and Clippy it shares): its
//! text, "late processor boot" ([`MARKER`]), by F2 (`reproducible::gate`), which [`build`] shows can see it,
//! and its flag's name, with the one function that gives it, by F1 (`bench::gate`).
//!
//! **One boot of nine processors** has every place where a processor may be late, and uses the start-up
//! slots up: CPU 1 in the park drill's loop, CPU 2 in real mode until two others are online, CPU 3 there
//! until the last start-up is over, and CPU 7, all set up, at its answer. CPUs 4 to 6 come online, and for
//! CPU 8 no slot is left. It is judged on its lines in order ([`markers`]), on no other start-up having failed, and on its verdict:
//! every proof passed but that all the enabled processors are online, and the speculation controls, which no
//! boot under QEMU passes ([`check_text`]). Under KVM the verdict may also name the proofs failed by lines
//! that every boot under KVM lets pass ([`crate::kvm_forgiven_proof`]), where this boot printed such a line,
//! and nothing else: under TCG none. Under `-no-reboot` a processor that faults with no IDT ends QEMU,
//! and with it the boot. `boot-matrix` runs it.
//!
//! **TASKS item 276** adds an NMI to each of the four once they have stopped: each took it on the held
//! tables, which its trampoline loaded or it loaded again as it stopped, and recorded vector 2 and
//! nothing else. Without those tables the first NMI would end QEMU, as above.

use std::time::Instant;

use crate::settings::{Settings, Topology};
use crate::{
    Accel, BOOT_VERDICT, Capture, Completed, HALT_LINE, Loader, Result, Scenario,
    kvm_forgiven_proof, qemu_boot_failures, run_scenario, stack_overflow, toolchain,
    verdict_failed_beyond,
};

/// The text every line of this build holds and no other image may (F2).
pub(crate) const MARKER: &[u8] = b"late processor boot";

/// The flag's name, which only [`FILES`] may hold (F1).
pub(crate) const CFG: &str = "origin_late_ap";

/// The files that may name the flag, each for a reason (F1, as for the bench flag).
pub(crate) const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "the flag's check-cfg declaration"),
    ("framekernel/src/lib.rs", "the module's declaration"),
    ("framekernel/src/kernel.rs", "the call"),
    (
        "framekernel/src/late_ap.rs",
        "the last processor let go on, and what became of the three",
    ),
    (
        "framekernel/frame/src/smp.rs",
        "where the three are late, and the INIT that each is not sent",
    ),
    (
        "developer-tools/xtask/src/toolchain.rs",
        "the one place the flag is given",
    ),
    ("developer-tools/xtask/src/late_ap.rs", "this command"),
];

/// The function that gives the flag, which only [`CONFIG_FILES`] may name (F1): a build that called
/// it would carry the flag without naming it.
pub(crate) const CONFIG_FN: &str = "late_ap_config";

/// The files that may name [`CONFIG_FN`].
pub(crate) const CONFIG_FILES: &[(&str, &str)] = &[
    ("developer-tools/xtask/src/toolchain.rs", "its definition"),
    ("developer-tools/xtask/src/late_ap.rs", "its one caller"),
];

/// How many processors the machine has.
const CPUS: u32 = 9;

/// The CPU indexes of those that are late.
const LATE: [u32; 4] = [1, 2, 3, 7];

/// The CPU index of the one that no start-up slot is left for.
const LEFT_OUT: u32 = 8;

/// How many come online, the boot processor among them.
const ONLINE: u32 = CPUS - LATE.len() as u32 - 1;

/// What ends the line of a start-up that failed.
const START_FAILED: &str = ": AP start-up failed";

/// The proofs that do not pass: the late processors are not online, and the speculation controls fail
/// under QEMU on every machine (decision item 154).
const MAY_FAIL: &[&str] = &["application processors", "speculation controls"];

/// Where this build goes, apart from every other build.
pub(crate) fn target() -> std::path::PathBuf {
    crate::target_dir().join("late-ap")
}

/// `cargo xtask boot-late-ap`: Clippy on the build, the build, and the boot.
pub(crate) fn boot(base: &Settings) -> Result {
    let started = Instant::now();
    stack_overflow::clippy_with(&target(), toolchain::late_ap_config()?)?;
    let kernel = build()?;
    let said = format!("xtask: boot-late-ap: a plain machine of {CPUS} processors");
    println!("{said}");
    let settings = Settings {
        topology: Topology::Plain(CPUS),
        ..base.clone()
    };
    run_scenario(&scenario(), &kernel, &settings, Some(&said))
        .map_err(|e| format!("boot-late-ap: {e}"))?;
    println!(
        "xtask: boot-late-ap passed: {} of {CPUS} processors gave no answer at their start-up, went on later, stopped by themselves and each took an NMI there, one found no start-up slot left, and the other {ONLINE} ran to the verdict, in {} s",
        LATE.len(),
        started.elapsed().as_secs()
    );
    Ok(())
}

/// Builds, packs and signs the kernel with the flag, and returns the signed image. Fails unless
/// the unsigned image holds [`MARKER`] (F2's control).
pub(crate) fn build() -> Result<Vec<u8>> {
    stack_overflow::build_with(
        &target(),
        &toolchain::late_ap_config()?,
        MARKER,
        "KERNEL.late-ap.ONBF",
    )
}

/// The boot.
fn scenario() -> Scenario {
    let mut failures = qemu_boot_failures();
    // Five start-ups must fail, and `check_text` counts them.
    failures.retain(|f| *f != START_FAILED);
    failures.push("late processor boot failed");
    Scenario {
        label: "processors that are late on 9 processors",
        loader: Loader::Verifying,
        markers: markers(),
        failures,
        check: Some(check),
        stderr: vec![],
        capture: Capture::Com1,
        qemu_args: None,
        quiet: None,
        picture: None,
        built: Some(target()),
    }
}

/// The lines the boot must print, in order.
fn markers() -> Vec<String> {
    let cpu = |index: u32| format!("origin-kernel: CPU {index} (APIC ID {index})");
    let given_up = |index: u32| {
        format!(
            "{}: no answer within 200 ms: given up on, with its start-up slot, and sent INIT{START_FAILED}",
            cpu(index)
        )
    };
    let mut markers = vec![
        "origin-kernel: SMP: 4 start-up slots, each a page of code and one of data below 640 KiB, at 0x".into(),
        "origin-kernel: page protection: the tables other processors start on map 4 code pages".into(),
        "origin-kernel: SMP: park drill: CPU 1 (APIC ID 1) ran a counting loop from the trampoline (count ".into(),
        format!("parked false; the INIT did not stop it, so it was told to stop, and is given up on with its start-up slot{START_FAILED}"),
    ];
    markers.extend([2, 3].map(given_up));
    markers.extend([4, 5, 6].map(|index| format!("{} online after ", cpu(index))));
    let late = LATE.len();
    markers.extend([
        given_up(7),
        format!(
            "{}: no start-up slot is left, since each has a processor that was given up on: never sent INIT, stays in firmware{START_FAILED}",
            cpu(LEFT_OUT)
        ),
        format!(
            "origin-kernel: SMP: {ONLINE} of {CPUS} enabled processors online; the kernel's own tables map none of the start-up pages: true"
        ),
        format!("; start-up slots: {late} retired, each with a processor that was given up on"),
        format!(
            "origin-kernel: late processor boot (TASKS item 250): {late} processors were given up on and no INIT reached them: CPU 1 in the park drill's loop, CPU 2 and CPU 3 before they had read their start-up data, CPU 7 at its answer; {} of them had stopped by themselves while CPU 3 was still held, and {late} have now that it was let go on; the first three have set up nothing: true; {ONLINE} processors are online",
            late - 1
        ),
    ]);
    markers.push(format!(
        "origin-kernel: late processor boot (TASKS item 276): the boot processor sent an NMI to each of the {late} processors that stopped by themselves; {late} took it on the held tables and recorded vector 2 and nothing else"
    ));
    markers.extend(LATE.map(|index| {
        format!(
            "{}, given up on at its start-up, came late, and stopped by itself; it took NMI (vector 2) and stayed halted",
            cpu(index)
        )
    }));
    markers.extend([BOOT_VERDICT.to_string(), HALT_LINE.to_string()]);
    markers
}

/// The whole boot, as [`check_text`] judges it, and QEMU had not ended by itself.
fn check(done: &Completed, settings: &Settings) -> Result {
    if done.exited {
        return Err(
            "QEMU exited by itself: under -no-reboot that is the machine resetting, as it does when a processor faults with no IDT".into(),
        );
    }
    check_text(&done.serial, settings.accel)
}

/// No start-up failed but the five that must, and every proof passed but those that cannot here:
/// [`MAY_FAIL`], and under KVM those that [`kvm_forgiven_proof`] names for a line of this boot. The
/// boot's own failure lines were judged before, as every boot's are, with KVM's lines let pass.
fn check_text(serial: &str, accel: Accel) -> Result {
    let failed = serial.lines().filter(|l| l.contains(START_FAILED)).count();
    let must = LATE.len() + 1;
    if failed != must {
        return Err(format!(
            "{failed} start-ups failed, where {must} must: the late processors', and that of the one no start-up slot is left for"
        ));
    }
    let forgiven: Vec<&str> = match accel {
        Accel::Tcg => Vec::new(),
        Accel::Kvm => serial
            .lines()
            .filter_map(kvm_forgiven_proof)
            .map(|proof| proof.name())
            .collect(),
    };
    let others: Vec<&str> = verdict_failed_beyond(serial, MAY_FAIL)?
        .into_iter()
        .filter(|proof| !forgiven.contains(proof))
        .collect();
    if !others.is_empty() {
        return Err(format!(
            "the late processors cost more than themselves: {} failed too",
            others.join(", ")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A boot's lines that are judged, as the kernel prints them.
    fn log() -> String {
        let mut log = String::new();
        for i in LATE.into_iter().chain([LEFT_OUT]) {
            log += &format!("origin-kernel: CPU {i} (APIC ID {i}): no answer{START_FAILED}\n");
        }
        log + BOOT_VERDICT
            + "degraded: 98 of 100 proofs passed; failed: application processors (fewer processors), speculation controls\n"
    }

    #[test]
    fn the_boot_passes_with_the_late_processors_alone() {
        assert_eq!(check_text(&log(), Accel::Tcg), Ok(()));
    }

    /// TASKS item 278: a verdict that lists a check not measured is read apart, so this check names nothing failed
    /// for it, and the boot fails on the words all the same, as every boot of ours does.
    #[test]
    fn a_check_not_measured_fails_the_late_boot_on_its_words() {
        let log = log().replace(
            "98 of 100 proofs passed; failed: ",
            "97 of 100 proofs passed; not measured: wait timing; failed: ",
        );
        assert_eq!(check_text(&log, Accel::Tcg), Ok(()));
        let failures = scenario().failures;
        assert!(failures.contains(&crate::NOT_MEASURED));
        let wait = "origin-kernel: wait queues: timed waits: ticks lost 7 and 2, boot flow away 0 per mille, run 8 of 8 (after a stalled run): wait timing not measured";
        for text in [format!("{wait}\n{log}"), log.clone()] {
            let judged = crate::verdict_so_far(&text, &text, &failures, &[BOOT_VERDICT]);
            assert!(
                matches!(&judged, Some(Err(e)) if e.contains("TASKS item 278")),
                "{judged:?}"
            );
        }
    }

    #[test]
    fn another_start_up_that_fails_fails_the_boot() {
        let more = format!(
            "origin-kernel: CPU 5 (APIC ID 5): no answer{START_FAILED}\n{}",
            log()
        );
        assert!(
            check_text(&more, Accel::Tcg)
                .unwrap_err()
                .contains("6 start-ups failed")
        );
        let fewer = log().replacen(START_FAILED, "", 1);
        assert!(
            check_text(&fewer, Accel::Tcg)
                .unwrap_err()
                .contains("4 start-ups failed")
        );
    }

    #[test]
    fn a_proof_that_fails_beside_the_processors_fails_the_boot() {
        let log = log().replace("(fewer processors)", "(fewer processors), TLB (nothing)");
        assert!(
            check_text(&log, Accel::Tcg)
                .unwrap_err()
                .contains("TLB failed too")
        );
        assert!(check_text("", Accel::Tcg).is_err());
    }

    /// As the kernel printed it under KVM on a runner (Actions run 47539180097): the PIT's
    /// interrupts came through an entry made not present, as KVM's split I/O APIC lets them.
    const KVM_NOT_PRESENT: &str = "origin-kernel: I/O APIC: IRTE 7 not present: 10 interrupts arrived in 100 ms; fault recorded: none; IRTE restored, 5 interrupts arrived on CPU 1 (APIC ID 1) again: true; consistent false: I/O APIC failed";

    /// [`log`] as a boot under KVM ends it: KVM's line, and its proof among those failed.
    fn kvm_log() -> String {
        format!("{KVM_NOT_PRESENT}\n{}", log()).replace(
            "speculation controls\n",
            "speculation controls, remapped I/O APIC\n",
        )
    }

    #[test]
    fn under_kvm_the_proofs_of_kvms_own_lines_may_fail_too() {
        assert_eq!(check_text(&kvm_log(), Accel::Kvm), Ok(()));
        assert_eq!(check_text(&log(), Accel::Kvm), Ok(()));
    }

    /// The control: what KVM's lines do not account for still fails the boot under KVM, and
    /// under TCG nothing more may fail than before.
    #[test]
    fn under_kvm_a_failure_beyond_kvms_lines_fails_the_boot() {
        let planted =
            kvm_log().replace("remapped I/O APIC\n", "remapped I/O APIC, TLB (nothing)\n");
        assert!(
            check_text(&planted, Accel::Kvm)
                .unwrap_err()
                .contains("TLB failed too")
        );
        // A fault was recorded: not KVM's line, so the proof it failed is not let pass.
        let faulted = kvm_log().replace("fault recorded: none", "fault recorded: source ID 0x0010");
        assert!(
            check_text(&faulted, Accel::Kvm)
                .unwrap_err()
                .contains("remapped I/O APIC failed too")
        );
        // KVM's line lets its own proof pass, not another.
        let other = kvm_log().replace(
            "remapped I/O APIC\n",
            "remapped I/O APIC, TSC consistency\n",
        );
        assert!(
            check_text(&other, Accel::Kvm)
                .unwrap_err()
                .contains("TSC consistency failed too")
        );
        assert!(
            check_text(&kvm_log(), Accel::Tcg)
                .unwrap_err()
                .contains("remapped I/O APIC failed too")
        );
    }
}
