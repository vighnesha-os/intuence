//! TASKS item 250 (ADR-0008 C7 and its correction): `cargo xtask boot-late-ap`, a boot of its own in which
//! four processors give no answer at their start-up, the INIT sent to each is lost, and each goes on later.
//! It passes only if each stops by itself and the rest of the machine runs to its verdict as if they had
//! never been there (the kernel's `late_ap` module and `intuence_frame::smp::late`).
//!
//! The build is the kernel with one more flag, `--cfg intuence_late_ap` ([`CFG`]), given by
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
//! nothing else. Without those tables the first NMI would end QEMU, as above. Then, under TCG, QEMU's
//! monitor raises a machine check on each of the four in turn, once the boot has reached its verdict, and
//! each must record vector 18 beside vector 2 while the others record nothing more
//! ([`machine_checks`]). Under KVM no machine check is raised, and the boot says so.

use std::io::Write as _;
use std::process::ChildStdin;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::settings::{Settings, Topology};
use crate::{
    Accel, BOOT_VERDICT, Capture, Completed, HALT_LINE, Loader, Result, Scenario,
    kvm_forgiven_proof, qemu_boot_failures, run_scenario_reading, stack_overflow, toolchain,
    verdict_failed_beyond,
};

/// The text every line of this build holds and no other image may (F2).
pub(crate) const MARKER: &[u8] = b"late processor boot";

/// The flag's name, which only [`FILES`] may hold (F1).
pub(crate) const CFG: &str = "intuence_late_ap";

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

/// The late processors' records in the kernel's image (`intuence_frame::smp::GIVEN_UP`), by a part of
/// the symbol's name that no other symbol has.
const RECORDS: &str = "3smp8GIVEN_UP";

/// The words of those records: a slot's three (who, stopped and took) for each late processor.
const RECORD_WORDS: usize = 3 * LATE.len();

/// The vectors a late processor's record holds: NMI's alone once the kernel's proof is over, and
/// #MC's beside it once the monitor has raised a machine check on it.
const NMI_ALONE: u64 = 1 << 2;
const NMI_AND_MACHINE_CHECK: u64 = 1 << 2 | 1 << 18;

/// The machine check QEMU's monitor raises after `mce {cpu}`: bank 0, IA32_MCi_STATUS with its error
/// valid, uncorrected and enabled (bits 63, 61 and 60), and IA32_MCG_STATUS with RIPV and MCIP.
const MACHINE_CHECK: &str = "0 0xb000000000000000 0x5 0 0";

/// How long the monitor has to answer a command.
const MONITOR_WAIT: Duration = Duration::from_secs(10);

/// How long the records are read again until they are as they must be: the kernel's own
/// `WAIT_SECONDS`, which it gives each processor to record its NMI. The monitor may answer `mce`
/// before the processor has taken the machine check and recorded it (the first review of TASKS item
/// 276, its first finding).
const SETTLE: Duration = Duration::from_secs(10);

/// Between two reads of the records.
const REREAD: Duration = Duration::from_millis(100);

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
    let accel = settings.accel;
    let mut reader = |monitor: &mut ChildStdin, rx: &Receiver<Vec<u8>>, serial: &str| match accel {
        Accel::Tcg => machine_checks(monitor, rx, serial),
        Accel::Kvm => {
            println!(
                "xtask: boot-late-ap (TASKS item 276): no machine check is raised under KVM: not run"
            );
            Ok(())
        }
    };
    run_scenario_reading(
        &scenario(),
        &kernel,
        &settings,
        Some(&said),
        Some(&mut reader),
    )
    .map_err(|e| format!("boot-late-ap: {e}"))?;
    let took = match accel {
        Accel::Tcg => "an NMI and a machine check",
        Accel::Kvm => "an NMI",
    };
    println!(
        "xtask: boot-late-ap passed: {} of {CPUS} processors gave no answer at their start-up, went on later, stopped by themselves and each took {took} there, one found no start-up slot left, and the other {ONLINE} ran to the verdict, in {} s",
        LATE.len(),
        started.elapsed().as_secs()
    );
    Ok(())
}

/// TASKS item 276, once the boot has reached its verdict: through QEMU's monitor ([`MACHINE_CHECK`]), a
/// machine check on each late processor in turn. Before the first, and after each, the records are read
/// out of the halted machine's memory: the kernel's physical base, from its boot line, plus the
/// records' RVA in the ELF of the kernel that booted. After each, the processors checked so far must hold
/// NMI's vector and #MC's, and the others NMI's alone ([`judge`]), read again until they are or for
/// [`SETTLE`] ([`settled`]). The machine must go on: each read after a machine check is answered,
/// the last one too, which a machine that ended would not answer. The scenario's own check that QEMU
/// did not end is made before this runs, so it does not see it.
fn machine_checks(monitor: &mut ChildStdin, rx: &Receiver<Vec<u8>>, serial: &str) -> Result {
    let path = target()
        .join(crate::KERNEL_TARGET)
        .join("release")
        .join(crate::KERNEL_PACKAGE);
    let elf = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rva = crate::elf_symbol(&elf, RECORDS)
        .ok_or("the late kernel's ELF has no symbol for the late processors' records")?;
    let base = crate::kernel_physical_base(serial)
        .ok_or("the kernel's boot line gives no physical base")?;
    let at = base
        .checked_add(rva)
        .ok_or("the records' physical address overflows")?;
    // Ctrl-A, then C: the console changes over from COM1 to the monitor, which answers with its banner
    // and one prompt. No new line follows, which would leave a second prompt for the next answer.
    ask(monitor, rx, "\x01c")?;
    let read = format!("xp /{RECORD_WORDS}gx {at:#x}\n");
    settled(|| ask(monitor, rx, &read), at, &[], SETTLE)?;
    let mut checked = Vec::new();
    for cpu in LATE {
        let answer = ask(monitor, rx, &format!("mce {cpu} {MACHINE_CHECK}\n"))?;
        checked.push(cpu);
        settled(|| ask(monitor, rx, &read), at, &checked, SETTLE)
            .map_err(|e| format!("{e} (the monitor answered `mce {cpu}` with {answer:?})"))?;
    }
    println!(
        "xtask: boot-late-ap (TASKS item 276): QEMU's monitor raised a machine check on each of the {} processors that stopped by themselves, one at a time; each then recorded vector 18 beside vector 2 on the held tables, and the others nothing more",
        LATE.len()
    );
    Ok(())
}

/// Reads the records with `read` until [`judge`] passes them with `checked`, again every [`REREAD`],
/// for at most `wait`. A read the monitor does not answer fails at once: QEMU has ended, or its monitor
/// has stopped. Otherwise it fails with the last read's fault and the last read itself.
fn settled(
    mut read: impl FnMut() -> Result<String>,
    at: u64,
    checked: &[u32],
    wait: Duration,
) -> Result {
    let deadline = Instant::now() + wait;
    for reads in 1_u32.. {
        let text = read()?;
        match records(&text, at).and_then(|records| judge(&records, checked)) {
            Ok(()) => return Ok(()),
            Err(e) if Instant::now() >= deadline => {
                return Err(format!(
                    "{e}, at the last of {reads} reads in {wait:?}, which was {text:?}"
                ));
            }
            Err(_) => std::thread::sleep(REREAD),
        }
    }
    Err("the records were read more times than can be counted".to_owned())
}

/// Writes `input` to the monitor and returns its answer, without the line editor's escape sequences,
/// once a prompt follows a new line, or fails after [`MONITOR_WAIT`]. Each command, with its new line,
/// is answered by one prompt: the line editor's echo of what is typed holds none.
fn ask(monitor: &mut ChildStdin, rx: &Receiver<Vec<u8>>, input: &str) -> Result<String> {
    let command = input.trim();
    monitor
        .write_all(input.as_bytes())
        .and_then(|()| monitor.flush())
        .map_err(|e| format!("cannot write `{command}` to the monitor: {e}"))?;
    let deadline = Instant::now() + MONITOR_WAIT;
    let mut out = Vec::new();
    loop {
        let text = plain(&String::from_utf8_lossy(&out));
        if let Some(line) = text.find('\n')
            && text[line..].trim_end().ends_with("(qemu)")
        {
            return Ok(text);
        }
        let chunk = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| format!("the monitor did not answer `{command}`: {text:?}"))?;
        out.extend_from_slice(&chunk);
    }
}

/// `text` without its escape sequences (ESC, `[`, parameters, a letter).
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The records in an answer to `xp /{RECORD_WORDS}gx {at}`: its lines `{address}: 0x… 0x…` in order,
/// starting at `at`, as (CPU index, vectors taken) for each slot with a processor in it.
fn records(answer: &str, at: u64) -> Result<Vec<(u32, u64)>> {
    let mut words = Vec::new();
    for line in answer.lines() {
        let Some((address, rest)) = line.trim().split_once(": ") else {
            continue;
        };
        let Ok(address) = u64::from_str_radix(address, 16) else {
            continue;
        };
        if address != at + 8 * words.len() as u64 {
            return Err(format!(
                "the monitor's answer is out of order at {address:#x}: {answer:?}"
            ));
        }
        for word in rest.split_whitespace() {
            let digits = word.strip_prefix("0x").unwrap_or(word);
            words.push(
                u64::from_str_radix(digits, 16)
                    .map_err(|e| format!("`{word}` in the monitor's answer: {e}"))?,
            );
        }
    }
    if words.len() != RECORD_WORDS {
        return Err(format!(
            "the monitor gave {} words of the records, where there are {RECORD_WORDS}: {answer:?}",
            words.len()
        ));
    }
    Ok(words
        .chunks(3)
        .filter(|slot| slot[0] != 0)
        .map(|slot| ((slot[0] >> 32) as u32, slot[2]))
        .collect())
}

/// Whether each late processor's record holds what it must once the processors in `checked` have each
/// had a machine check: NMI's vector and #MC's for those, NMI's alone for the others.
fn judge(records: &[(u32, u64)], checked: &[u32]) -> Result {
    for cpu in LATE {
        let Some(&(_, took)) = records.iter().find(|(who, _)| *who == cpu) else {
            return Err(format!("CPU {cpu} has no record among {records:x?}"));
        };
        let want = if checked.contains(&cpu) {
            NMI_AND_MACHINE_CHECK
        } else {
            NMI_ALONE
        };
        if took != want {
            return Err(format!(
                "CPU {cpu}'s record holds the vectors {took:#x} after machine checks on CPUs {checked:?}, where it must hold {want:#x}"
            ));
        }
    }
    Ok(())
}

/// Builds, packs and signs the kernel with the flag, and returns the signed image. Fails unless
/// the unsigned image holds [`MARKER`] (F2's control).
pub(crate) fn build() -> Result<Vec<u8>> {
    stack_overflow::build_with(
        &target(),
        &toolchain::late_ap_config()?,
        MARKER,
        "KERNEL.late-ap.VNBF",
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
        // The monitor, for the machine checks (TASKS item 276).
        capture: Capture::Com1AndMonitor,
        qemu_args: None,
        quiet: None,
        picture: None,
        built: Some(target()),
    }
}

/// The lines the boot must print, in order.
fn markers() -> Vec<String> {
    let cpu = |index: u32| format!("intuence-kernel: CPU {index} (APIC ID {index})");
    let given_up = |index: u32| {
        format!(
            "{}: no answer within 200 ms: given up on, with its start-up slot, and sent INIT{START_FAILED}",
            cpu(index)
        )
    };
    let mut markers = vec![
        "intuence-kernel: SMP: 4 start-up slots, each a page of code and one of data below 640 KiB, at 0x".into(),
        "intuence-kernel: page protection: the tables other processors start on map 4 code pages".into(),
        "intuence-kernel: SMP: park drill: CPU 1 (APIC ID 1) ran a counting loop from the trampoline (count ".into(),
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
            "intuence-kernel: SMP: {ONLINE} of {CPUS} enabled processors online; the kernel's own tables map none of the start-up pages: true"
        ),
        format!("; start-up slots: {late} retired, each with a processor that was given up on"),
        format!(
            "intuence-kernel: late processor boot (TASKS item 250): {late} processors were given up on and no INIT reached them: CPU 1 in the park drill's loop, CPU 2 and CPU 3 before they had read their start-up data, CPU 7 at its answer; {} of them had stopped by themselves while CPU 3 was still held, and {late} have now that it was let go on; the first three have set up nothing: true; {ONLINE} processors are online",
            late - 1
        ),
    ]);
    markers.push(format!(
        "intuence-kernel: late processor boot (TASKS item 276): the boot processor sent an NMI to each of the {late} processors that stopped by themselves; {late} took it on the held tables and recorded vector 2 and nothing else"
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
            log += &format!("intuence-kernel: CPU {i} (APIC ID {i}): no answer{START_FAILED}\n");
        }
        log + BOOT_VERDICT
            + "degraded: 98 of 100 proofs passed; failed: application processors (fewer processors), speculation controls\n"
    }

    /// Where the records were in a boot of 2026-12-06.
    const AT: u64 = 0x1d94_5270;

    /// The monitor's answer to `xp` with the records holding `took`, after the line editor's echo, as
    /// it came in that boot.
    fn answer(took: [u64; 4]) -> String {
        let words = [
            0x1_0000_0001,
            1,
            took[0],
            0x2_0000_0002,
            2,
            took[1],
            0x3_0000_0003,
            3,
            took[2],
            0x7_0000_0007,
            7,
            took[3],
        ];
        let mut text =
            String::from("x\u{1b}[K\u{1b}[Dxp\u{1b}[K\u{1b}[D\u{1b}[Dxp /12gx 0x1d945270\r\n");
        for (i, pair) in words.chunks(2).enumerate() {
            text += &format!(
                "{:x}: {:#018x} {:#018x}\r\n",
                AT + 16 * i as u64,
                pair[0],
                pair[1]
            );
        }
        text + "(qemu) "
    }

    const BOTH: u64 = NMI_AND_MACHINE_CHECK;
    const NMI: u64 = NMI_ALONE;

    #[test]
    fn the_records_are_read_out_of_the_monitors_answer() {
        let records = records(&plain(&answer([NMI; 4])), AT);
        assert_eq!(records, Ok(vec![(1, NMI), (2, NMI), (3, NMI), (7, NMI)]));
        assert_eq!(judge(&records.unwrap(), &[]), Ok(()));
    }

    #[test]
    fn each_machine_check_adds_vector_18_to_its_processor_alone() {
        let read = |took| records(&plain(&answer(took)), AT).unwrap();
        assert_eq!(judge(&read([BOTH, NMI, NMI, BOTH]), &[1, 7]), Ok(()));
        // The processor checked recorded nothing more.
        assert!(judge(&read([NMI, NMI, NMI, BOTH]), &[1, 7]).is_err());
        // One not checked recorded a machine check too.
        assert!(judge(&read([BOTH, BOTH, NMI, BOTH]), &[1, 7]).is_err());
        // Another vector in place of 18.
        assert!(judge(&read([NMI | 1 << 3, NMI, NMI, NMI]), &[1]).is_err());
        // Before any, NMI's alone.
        assert!(judge(&read([BOTH, NMI, NMI, NMI]), &[]).is_err());
    }

    #[test]
    fn a_record_missing_or_an_answer_short_or_out_of_order_is_refused() {
        let answer = plain(&answer([NMI; 4]));
        let short: String = answer.lines().take(6).map(|l| format!("{l}\n")).collect();
        assert!(records(&short, AT).is_err());
        assert!(records(&answer, AT + 8).is_err());
        let records = records(&answer, AT).unwrap();
        assert!(judge(&records[..3], &[]).is_err());
    }

    #[test]
    fn records_not_yet_written_are_read_again_until_the_deadline() {
        // The first read comes before the processor has recorded its machine check, the second after.
        let mut answers = vec![
            plain(&answer([BOTH, NMI, NMI, NMI])),
            plain(&answer([NMI; 4])),
        ];
        let mut reads = 0;
        let read = || {
            reads += 1;
            answers.pop().ok_or_else(|| "no more answers".to_owned())
        };
        assert_eq!(settled(read, AT, &[1], Duration::from_secs(5)), Ok(()));
        assert_eq!(reads, 2);
        // Never written: it fails once the deadline has passed, with the last read.
        let stale = plain(&answer([NMI; 4]));
        let begin = Instant::now();
        let fault =
            settled(|| Ok(stale.clone()), AT, &[1], Duration::from_millis(300)).unwrap_err();
        assert!(begin.elapsed() >= Duration::from_millis(300));
        assert!(
            fault.contains("must hold 0x40004") && fault.contains("which was"),
            "{fault}"
        );
        // A monitor that does not answer fails at once, whatever the deadline.
        let begin = Instant::now();
        let fault = settled(
            || Err("no answer".to_owned()),
            AT,
            &[1],
            Duration::from_secs(60),
        );
        assert_eq!(fault, Err("no answer".to_owned()));
        assert!(begin.elapsed() < Duration::from_secs(5));
    }

    /// [`SETTLE`] is the kernel's own wait for each processor's NMI.
    #[test]
    fn the_wait_after_a_machine_check_is_the_kernels() {
        let kernel = include_str!("../../../framekernel/src/late_ap.rs");
        let line = format!("const WAIT_SECONDS: u64 = {};", SETTLE.as_secs());
        assert_eq!(kernel.matches(&line).count(), 1, "{line}");
    }

    #[test]
    fn the_line_editors_escapes_are_dropped() {
        assert_eq!(
            plain("m\u{1b}[K\u{1b}[Dmc\u{1b}[K\r\n(qemu) "),
            "mmc\r\n(qemu) "
        );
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
        let wait = "intuence-kernel: wait queues: timed waits: ticks lost 7 and 2, boot flow away 0 per mille, run 8 of 8 (after a stalled run): wait timing not measured";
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
            "intuence-kernel: CPU 5 (APIC ID 5): no answer{START_FAILED}\n{}",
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
    const KVM_NOT_PRESENT: &str = "intuence-kernel: I/O APIC: IRTE 7 not present: 10 interrupts arrived in 100 ms; fault recorded: none; IRTE restored, 5 interrupts arrived on CPU 1 (APIC ID 1) again: true; consistent false: I/O APIC failed";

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

    /// The held tables of TASKS item 276 are written once a boot, in one place, and never again (the
    /// coordinating session's second condition). In `smp.rs`'s code, comments aside, `HELD_TABLES` is
    /// its private `static mut`, named `&raw mut` in `write_held` alone and `&raw const` in `held_at`
    /// alone; `held_at`, which gives addresses into them, is called only by `write_held` and
    /// `load_held`; `write_held` only by `prepare`; and `prepare` only by `start`, which runs once a
    /// boot (`STARTED`). A change to any of these fails here until it is looked at.
    #[test]
    fn the_held_tables_are_written_once_in_one_place() {
        let source = include_str!("../../../framekernel/frame/src/smp.rs");
        let tokens = crate::lex::tokens(source);
        // Each function by name, with the tokens of its body; a declaration without one ends at `;`.
        let mut bodies = Vec::new();
        for (i, pair) in tokens.windows(2).enumerate() {
            if pair[0].is_ident("fn") && pair[1].kind == crate::lex::Kind::Ident {
                let open = tokens[i..]
                    .iter()
                    .position(|t| t.is_punct('{') || t.is_punct(';'))
                    .map(|at| i + at)
                    .filter(|&at| tokens[at].is_punct('{'));
                if let Some(open) = open {
                    let close = crate::lex::closing(&tokens, open).expect("a body that ends");
                    bodies.push((pair[1].text, open..close));
                }
            }
        }
        let within = |at: usize| {
            bodies
                .iter()
                .filter(|(_, body)| body.contains(&at))
                .min_by_key(|(_, body)| body.len())
                .map(|&(name, _)| name)
        };
        let named = |name: &str| {
            let mut out = Vec::new();
            for (i, _) in tokens.iter().enumerate().filter(|(_, t)| t.is_ident(name)) {
                let before: Vec<&str> = tokens[i.saturating_sub(3)..i]
                    .iter()
                    .map(|t| t.text)
                    .collect();
                out.push((before.join(" "), within(i)));
            }
            out
        };
        assert_eq!(
            named("HELD_TABLES"),
            [
                ("; static mut".to_owned(), None),
                ("& raw mut".to_owned(), Some("write_held")),
                ("& raw const".to_owned(), Some("held_at")),
            ]
        );
        // The calls of a function: each place it is named but its definition, a method or another
        // module's function of the same name.
        let callers = |name: &str| {
            let mut out: Vec<_> = named(name)
                .into_iter()
                .filter(|(before, _)| {
                    !before.ends_with("fn") && !before.ends_with(':') && !before.ends_with('.')
                })
                .map(|(_, caller)| caller)
                .collect();
            out.dedup();
            out
        };
        assert_eq!(callers("held_at"), [Some("write_held"), Some("load_held")]);
        assert_eq!(callers("write_held"), [Some("prepare")]);
        assert_eq!(
            named("write_held").len(),
            2,
            "its definition and its one call"
        );
        assert_eq!(callers("prepare"), [Some("start")]);
        assert_eq!(
            named("prepare")
                .iter()
                .filter(|(before, _)| !before.ends_with(':'))
                .count(),
            2,
            "its definition and its one call"
        );
    }
}
