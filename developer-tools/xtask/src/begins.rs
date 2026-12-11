//! The kernel's begin lines in a boot's record (TASKS item 264): one line before each run of checks, naming the checks
//! that the run decides ([`framekernel::bootproof::begins`]). A check that never ends is then the record's last begin
//! line, which is what a tester's report needs.
//!
//! [`check`] holds them to the proof table (`framekernel/src/bootproof.rs`), whose order is the order the kernel runs
//! the checks in: each name is a check's, each check is named once and after every check before it in the table, and
//! every line comes before the verdict or the refusal. With a verdict, every check that ran has its line: no fewer
//! names than the verdict counts as run, and each check it names as failed, not measured or not checked among them. A
//! check that did not run may be missing, as one whose run stopped before it may be named.
//!
//! What it cannot see: a line written after its own check's work but before the next check's line looks in the record
//! like one written before it. Only a boot whose check never ends shows that (TASKS item 264's control C264-1).

use framekernel::bootproof::{BEGINS, BEGINS_BETWEEN, NOT_CHECKED, NOT_MEASURED, Proof};

use crate::{BOOT_VERDICT, Result};

/// How the line begins that refuses the boot (ADR-0013 R5), which ends the checks as a verdict does.
const REFUSED: &str = "intuence-kernel: boot refused: ";

/// The begin lines of `serial`, held to the proof table as the module says.
pub(crate) fn check(serial: &str) -> Result {
    let mut begun: Vec<usize> = Vec::new();
    let mut ended: Option<&str> = None;
    for line in serial.lines() {
        if line.starts_with(BOOT_VERDICT) || line.starts_with(REFUSED) {
            ended.get_or_insert(line);
            continue;
        }
        let Some(names) = line.strip_prefix(BEGINS) else {
            continue;
        };
        if let Some(end) = ended {
            return Err(format!("the begin line {line:?} comes after {end:?}"));
        }
        for name in names.split(BEGINS_BETWEEN) {
            let at = Proof::ALL
                .iter()
                .position(|proof| proof.name() == name)
                .ok_or_else(|| {
                    format!("the begin line {line:?} names {name:?}, which is no check")
                })?;
            if let Some(&last) = begun.last()
                && at <= last
            {
                let before = Proof::ALL[last].name();
                return Err(if at == last {
                    format!("the begin lines name {name:?} twice")
                } else {
                    format!(
                        "the begin lines name {name:?} after {before:?}, which comes after it in the proof table"
                    )
                });
            }
            begun.push(at);
        }
    }
    let Some(verdict) = serial.lines().find(|line| line.starts_with(BOOT_VERDICT)) else {
        return Ok(());
    };
    let ran = ran(verdict)?;
    if begun.len() < ran {
        return Err(format!(
            "the begin lines name {} checks, and the verdict counts {ran} as run: a check ran without its line",
            begun.len()
        ));
    }
    let named = |words: &str| -> Vec<&str> {
        verdict
            .split_once(words)
            .map(|(_, rest)| rest.split("; ").next().unwrap_or(rest))
            .map(|list| {
                list.split(", ")
                    .map(|name| name.split(" (").next().unwrap_or(name))
                    .collect()
            })
            .unwrap_or_default()
    };
    let lists = [
        format!("; {NOT_MEASURED}: "),
        format!("; {NOT_CHECKED}: "),
        "; failed: ".to_string(),
    ];
    for name in lists.iter().flat_map(|words| named(words)) {
        if !begun.iter().any(|&at| Proof::ALL[at].name() == name) {
            return Err(format!(
                "the verdict names {name:?}, and no begin line does"
            ));
        }
    }
    Ok(())
}

/// How many checks `verdict` counts as run: the figure after " of " in "… of {ran} proofs passed".
fn ran(verdict: &str) -> Result<usize> {
    verdict
        .split_once(" proofs passed")
        .and_then(|(head, _)| head.rsplit_once(" of "))
        .and_then(|(_, ran)| ran.parse().ok())
        .ok_or_else(|| format!("the verdict {verdict:?} does not count the checks that ran"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole record's begin lines, as a boot writes them, with `then` after them.
    fn record(names: &[&[Proof]], then: &str) -> String {
        let mut record = String::from("intuence-kernel: boot info: …\n");
        for run in names {
            let names: Vec<&str> = run.iter().map(|proof| proof.name()).collect();
            record.push_str(&format!(
                "{BEGINS}{}\nintuence-kernel: some line of the check\n",
                names.join(BEGINS_BETWEEN)
            ));
        }
        record.push_str(then);
        record
    }

    /// Every check, in runs as the kernel has them: the groups of one run together.
    fn whole() -> Vec<Vec<Proof>> {
        let together = [
            [Proof::NmiDelivery, Proof::NmiStack],
            [Proof::Preemption, Proof::Fairness],
            [Proof::WaitQueues, Proof::WaitTiming],
        ];
        let mut runs: Vec<Vec<Proof>> = Vec::new();
        for &proof in Proof::ALL {
            if together.iter().any(|run| run[1] == proof) {
                runs.last_mut().unwrap().push(proof);
            } else {
                runs.push(vec![proof]);
            }
        }
        runs
    }

    fn of(runs: &[Vec<Proof>]) -> Vec<&[Proof]> {
        runs.iter().map(Vec::as_slice).collect()
    }

    fn verdict(passed: usize, ran: usize, rest: &str) -> String {
        format!("{BOOT_VERDICT}degraded: {passed} of {ran} proofs passed{rest}\n")
    }

    #[test]
    fn a_whole_boot_passes_with_its_groups() {
        let runs = whole();
        let total = Proof::ALL.len();
        assert_eq!(runs.len(), total - 3);
        let all = format!("{BOOT_VERDICT}{total} of {total} proofs passed\n");
        assert_eq!(check(&record(&of(&runs), &all)), Ok(()));
        let failed = verdict(total - 1, total, "; failed: speculation controls");
        assert_eq!(check(&record(&of(&runs), &failed)), Ok(()));
    }

    #[test]
    fn a_cut_record_passes_and_names_its_last_check_last() {
        let runs = whole();
        let cut = record(&of(&runs[..40]), "");
        assert_eq!(check(&cut), Ok(()));
        let last = cut.lines().rfind(|line| line.starts_with(BEGINS)).unwrap();
        assert_eq!(last, format!("{BEGINS}{}", runs[39][0].name()));
        // A refused boot: its lines up to the refusal.
        let refused = format!("{REFUSED}IPC and handles failed\n");
        assert_eq!(check(&record(&of(&runs[..40]), &refused)), Ok(()));
    }

    #[test]
    fn a_missing_line_fails() {
        let mut runs = whole();
        let total = Proof::ALL.len();
        runs.remove(50);
        let all = format!("{BOOT_VERDICT}{total} of {total} proofs passed\n");
        let err = check(&record(&of(&runs), &all)).unwrap_err();
        assert!(err.contains("a check ran without its line"), "{err}");
        // Missing where the verdict names it as failed, though as many lines as checks ran.
        let runs = whole();
        let mut without = runs.clone();
        let tlb = without.iter().position(|run| run == &[Proof::Tlb]).unwrap();
        without.remove(tlb);
        let failed = verdict(
            total - 2,
            total - 1,
            "; 1 did not run; failed: TLB shootdown",
        );
        let err = check(&record(&of(&without), &failed)).unwrap_err();
        assert!(
            err.contains("\"TLB shootdown\", and no begin line does"),
            "{err}"
        );
    }

    #[test]
    fn a_doubled_or_moved_line_fails() {
        let mut runs = whole();
        runs.insert(20, runs[19].clone());
        let err = check(&record(&of(&runs), "")).unwrap_err();
        assert!(err.contains("twice"), "{err}");
        let mut runs = whole();
        runs.swap(30, 31);
        let err = check(&record(&of(&runs), "")).unwrap_err();
        assert!(
            err.contains("which comes after it in the proof table"),
            "{err}"
        );
    }

    #[test]
    fn a_line_after_the_verdict_or_of_no_check_fails() {
        let runs = whole();
        let total = Proof::ALL.len();
        let all = format!("{BOOT_VERDICT}{total} of {total} proofs passed\n");
        let late = format!("{all}{BEGINS}{}\n", Proof::Ibpb.name());
        let err = check(&record(&of(&runs[..runs.len() - 1]), &late)).unwrap_err();
        assert!(err.contains("comes after"), "{err}");
        let odd = format!("{BEGINS}no such check\n");
        let err = check(&odd).unwrap_err();
        assert!(err.contains("which is no check"), "{err}");
    }
}
