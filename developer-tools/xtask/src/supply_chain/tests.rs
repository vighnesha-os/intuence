use super::*;

/// Lines cargo-deny 0.21.0 printed on CI (run 47010339560, the job `prints` of the control run,
/// 2026-12-03): a log line, an accepted licence, a warning, each control's error, the error on a
/// yanked crate, and the summaries of the two kinds of run over Loom's workspace. In the advisory's
/// line, the advisory's own description and the notes made from it are cut to `(cut)`. Nothing
/// else is changed.
const PRINTED: &str = include_str!("cargo-deny-0.21.0.jsonl");

/// The line of [`PRINTED`] with `code` about `krate`, a `name version`.
fn printed(code: &str, krate: &str) -> &'static str {
    let (name, version) = krate.split_once(' ').unwrap();
    let start =
        format!(r#""code":"{code}","graphs":[{{"Krate":{{"name":"{name}","version":"{version}"}}"#);
    let mut found = PRINTED.lines().filter(|line| line.contains(&start));
    let line = found
        .next()
        .unwrap_or_else(|| panic!("no {code} of {krate}"));
    assert_eq!(found.next(), None, "two lines have {code} of {krate}");
    line
}

/// `line` with `from`, which it must hold once, replaced by `to`.
fn edited(line: &str, from: &str, to: &str) -> String {
    assert_eq!(line.matches(from).count(), 1, "{from}: {line}");
    line.replace(from, to)
}

/// The printed log line, with another level and message.
fn log(level: &str, message: &str) -> String {
    let line = PRINTED.lines().next().unwrap();
    let line = edited(line, r#""level":"INFO""#, &format!(r#""level":"{level}""#));
    edited(&line, "gathered 28 crates in 68ms", message)
}

/// The printed line of an accepted licence, with another severity, code and crate, and an
/// advisory's id if one is given.
fn diagnostic(severity: &str, code: &str, krate: (&str, &str), advisory: &str) -> String {
    let line = printed("accepted", "cc 1.10.0");
    let mut line = edited(
        line,
        r#""code":"accepted","graphs":[{"Krate":{"name":"cc","version":"1.10.0"}"#,
        &format!(
            r#""code":"{code}","graphs":[{{"Krate":{{"name":"{}","version":"{}"}}"#,
            krate.0, krate.1
        ),
    );
    line = edited(
        &line,
        r#""severity":"note""#,
        &format!(r#""severity":"{severity}""#),
    );
    if !advisory.is_empty() {
        line = edited(
            &line,
            r#"{"fields":{"code""#,
            &format!(r#"{{"fields":{{"advisory":{{"id":"{advisory}"}},"code""#),
        );
    }
    line
}

/// A summary of `checks`, each with its count of errors, in the printed form.
fn summary(checks: &[(&str, u64)]) -> String {
    let fields: Vec<String> = checks
        .iter()
        .map(|(name, errors)| {
            format!(r#""{name}":{{"errors":{errors},"helps":0,"notes":0,"warnings":0}}"#)
        })
        .collect();
    format!(r#"{{"fields":{{{}}},"type":"summary"}}"#, fields.join(","))
}

const CLEAN: &[(&str, u64)] = &[("bans", 0), ("licenses", 0), ("sources", 0)];

fn lines(lines: &[String]) -> String {
    lines.join("\n") + "\n"
}

// ------------------------------------------------------------------ the judge

/// What cargo-deny printed is read as it stands: its summaries of a run of each kind, the crate
/// whose licence was accepted, and the yanked crate CI's first advisory run found.
#[test]
fn the_lines_cargo_deny_printed_are_read() {
    let summaries: Vec<&str> = PRINTED
        .lines()
        .filter(|line| line.ends_with(r#""type":"summary"}"#))
        .collect();
    let [policy, advisories] = summaries[..] else {
        panic!("{} summaries", summaries.len());
    };
    let accepted = printed("accepted", "cc 1.10.0");
    let clean = [PRINTED.lines().next().unwrap(), accepted, policy].map(str::to_string);
    let report = read_report(&lines(&clean), POLICY_CHECKS).unwrap();
    assert_eq!(report.errors, []);
    assert_eq!(report.accepted, BTreeSet::from(["cc 1.10.0".to_string()]));

    let yanked = printed("yanked", "pin-project-lite 0.2.17");
    let found = [accepted, yanked, advisories].map(str::to_string);
    let report = read_report(&lines(&found), ADVISORY_CHECKS).unwrap();
    assert_eq!(report.errors.len(), 1);
    assert_eq!(
        report.errors[0].shown(),
        "yanked (pin-project-lite 0.2.17): detected yanked crate (try `cargo update -p \
         pin-project-lite`)"
    );
    // The form this file's own summaries are written in is the printed one.
    let zeroed = |line: &str| -> String {
        line.chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect::<String>()
            .replace("00", "0")
    };
    assert_eq!(zeroed(policy), summary(CLEAN));
}

/// The error each control's run printed on CI is the one that catches it.
#[test]
fn the_error_each_control_printed_catches_it() {
    for control in CONTROLS {
        let output = lines(&[
            printed(control.code, control.krate).to_string(),
            summary(&[(control.check.name(), 1)]),
        ]);
        assert_eq!(
            missed(control, &read_report(&output, &[control.check])),
            None,
            "{}",
            control.name
        );
    }
}

#[test]
fn a_clean_run_is_read() {
    let output = lines(&[
        log("INFO", "gathering crates"),
        diagnostic("note", "accepted", ("loom", "0.7.2"), ""),
        diagnostic("warning", "unused-wrapper", ("x", "1.0.0"), ""),
        summary(CLEAN),
    ]);
    let report = read_report(&output, POLICY_CHECKS).unwrap();
    assert_eq!(report.errors, []);
    assert_eq!(report.warnings.len(), 1);
    assert_eq!(report.accepted, BTreeSet::from(["loom 0.7.2".to_string()]));
}

/// The hole a judge of diagnostics alone would have: cargo-deny that fails before it checks
/// anything prints no diagnostic.
#[test]
fn a_run_that_checked_nothing_is_refused() {
    let failed = read_report(
        &lines(&[log("ERROR", "failed to parse the manifest")]),
        POLICY_CHECKS,
    );
    assert!(failed.unwrap_err().contains("failed to parse the manifest"));
    let silent = read_report("", POLICY_CHECKS);
    assert!(silent.unwrap_err().contains("0 summaries"));
    let stopped = read_report(
        &lines(&[diagnostic("note", "accepted", ("a", "1.0.0"), "")]),
        POLICY_CHECKS,
    );
    assert!(stopped.unwrap_err().contains("0 summaries"));
}

/// An error in the log is refused even when a summary follows: cargo-deny goes on after it could
/// not fetch the crates.
#[test]
fn an_error_in_the_log_is_refused_beside_a_summary() {
    let output = lines(&[
        log("ERROR", "failed to fetch crates: no network"),
        summary(CLEAN),
    ]);
    let error = read_report(&output, POLICY_CHECKS).unwrap_err();
    assert!(error.contains("failed to fetch crates"), "{error}");
}

/// A mistake in the policy: only the diagnostic before the log's error names the key.
#[test]
fn a_failed_run_keeps_every_reason() {
    let output = lines(&[
        r#"{"fields":{"message":"unexpected keys 'lisenses'","severity":"error"},"type":"diagnostic"}"#
            .to_string(),
        log("ERROR", "failed to deserialize config"),
        log("ERROR", "a second failure"),
    ]);
    let error = read_report(&output, POLICY_CHECKS).unwrap_err();
    for reason in [
        "failed to deserialize config",
        "a second failure",
        "'lisenses'",
    ] {
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn a_check_that_did_not_run_is_refused() {
    let output = lines(&[summary(&[("licenses", 0), ("sources", 0)])]);
    let error = read_report(&output, POLICY_CHECKS).unwrap_err();
    assert!(error.contains("was asked for"), "{error}");
}

#[test]
fn two_summaries_are_refused() {
    let output = lines(&[summary(CLEAN), summary(CLEAN)]);
    assert!(
        read_report(&output, POLICY_CHECKS)
            .unwrap_err()
            .contains("2 summaries")
    );
}

#[test]
fn the_summary_must_count_the_errors_that_were_printed() {
    let output = lines(&[summary(&[("bans", 1), ("licenses", 0), ("sources", 0)])]);
    let error = read_report(&output, POLICY_CHECKS).unwrap_err();
    assert!(error.contains("counts 1 errors, and 0"), "{error}");
}

#[test]
fn a_line_that_cannot_be_read_is_refused() {
    for line in [
        "thread 'main' panicked",
        r#"{"type":"diagnostic"}"#,
        r#"{"fields":{},"type":"something"}"#,
        r#"{"fields":{"message":"m","severity":"fatal"},"type":"diagnostic"}"#,
        r#"{"fields":{"severity":"error"},"type":"diagnostic"}"#,
        r#"{"fields":{"graphs":[{"Krate":{"name":"a"}}],"message":"m","severity":"error"},"type":"diagnostic"}"#,
    ] {
        let output = lines(&[line.to_string(), summary(CLEAN)]);
        let error = read_report(&output, POLICY_CHECKS).unwrap_err();
        assert!(error.starts_with("line 1: "), "{line}: {error}");
    }
}

#[test]
fn an_error_and_a_bug_are_both_errors() {
    let output = lines(&[
        diagnostic("error", "rejected", ("a", "1.0.0"), ""),
        diagnostic("bug", "", ("b", "2.0.0"), ""),
        summary(&[("bans", 0), ("licenses", 1), ("sources", 0)]),
    ]);
    let report = read_report(&output, POLICY_CHECKS).unwrap();
    let krates: Vec<_> = report.errors.iter().flat_map(|e| &e.krates).collect();
    assert_eq!(krates, ["a 1.0.0", "b 2.0.0"]);
}

/// A crate that a setting keeps out of the graph is seen, since each package of the lock must
/// have been read.
#[test]
fn a_package_whose_licence_was_not_read_is_named() {
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\n\n[[package]]\nname = \"c\"\nversion = \"3.0.0\"\n";
    let output = lines(&[
        diagnostic("note", "accepted", ("a", "1.0.0"), ""),
        diagnostic("error", "rejected", ("c", "3.0.0"), ""),
        summary(&[("bans", 0), ("licenses", 1), ("sources", 0)]),
    ]);
    let report = read_report(&output, POLICY_CHECKS).unwrap();
    // `c` has an error of its own, which fails the run by itself.
    assert_eq!(unread(lock, &report), ["b 2.0.0"]);
    // Another version of `b` is another package.
    let mut other = report;
    other.accepted.insert("b 2.0.1".into());
    assert_eq!(unread(lock, &other), ["b 2.0.0"]);
}

/// What a graph leaves out of Loom's lock is exactly the list: one more, or one fewer, is named.
#[test]
fn what_was_left_out_is_exactly_the_list() {
    let listed: Vec<String> = NEVER_BUILT
        .iter()
        .filter(|(workspace, _)| *workspace == Workspace::Loom)
        .map(|(_, package)| (*package).to_string())
        .collect();
    assert_eq!(listed.len(), 3);
    assert_eq!(left_out(Workspace::Loom, &listed), Vec::<String>::new());
    assert_eq!(left_out(Workspace::Fuzz, &[]), Vec::<String>::new());
    let mut more = listed.clone();
    more.push("loom 0.7.2".into());
    let problems = left_out(Workspace::Loom, &more);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("loom 0.7.2 is in the lock"));
    let problems = left_out(Workspace::Loom, &listed[1..]);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("aho-corasick 1.1.5 was read"));
    // The list is Loom's: the same package left out of another workspace is named.
    assert_eq!(left_out(Workspace::Fuzz, &listed).len(), 3);
}

// ------------------------------------------------------------------ the controls

fn control(name: &str) -> &'static Control {
    CONTROLS.iter().find(|c| c.name == name).unwrap()
}

/// What `control`'s run prints when it is caught, with `advisory`.
fn caught(control: &Control, advisory: &str) -> String {
    let (name, version) = control.krate.split_once(' ').unwrap();
    lines(&[
        diagnostic("error", control.code, (name, version), advisory),
        summary(&[(control.check.name(), 1)]),
    ])
}

#[test]
fn a_control_is_caught_by_its_own_error_alone() {
    for control in CONTROLS {
        let advisory = control.advisory.unwrap_or_default();
        let checks = &[control.check];
        let good = caught(control, advisory);
        assert_eq!(missed(control, &read_report(&good, checks)), None);
        // Another code, another crate, another version of it, and no error.
        let name = control.krate.split_once(' ').unwrap().0;
        for wrong in [
            good.replace(control.code, "another-code"),
            good.replace(name, "another-crate"),
            good.replace(control.krate.split_once(' ').unwrap().1, "99.0.0"),
            lines(&[summary(&[(control.check.name(), 0)])]),
        ] {
            assert!(
                missed(control, &read_report(&wrong, checks)).is_some(),
                "{}: {wrong}",
                control.name
            );
        }
    }
}

#[test]
fn the_advisory_control_needs_its_own_advisory() {
    let k6 = control("K6");
    for other in ["", "RUSTSEC-2019-0009"] {
        let output = caught(k6, other);
        assert!(missed(k6, &read_report(&output, &[k6.check])).is_some());
    }
}

/// A run that stopped early is never a catch, whatever its exit code was.
#[test]
fn a_control_whose_run_did_not_finish_is_missed() {
    for control in CONTROLS {
        let (name, version) = control.krate.split_once(' ').unwrap();
        let cut = lines(&[diagnostic(
            "error",
            control.code,
            (name, version),
            control.advisory.unwrap_or_default(),
        )]);
        let why = missed(control, &read_report(&cut, &[control.check])).unwrap();
        assert!(why.contains("shows nothing"), "{why}");
    }
}

/// Each workspace and each check has a control, and the ones a pull request and a day run are all
/// of them.
#[test]
fn every_workspace_and_every_check_has_a_control() {
    for workspace in Workspace::ALL {
        assert!(CONTROLS.iter().any(|c| c.workspace == workspace));
    }
    for check in POLICY_CHECKS.iter().chain(ADVISORY_CHECKS) {
        assert!(CONTROLS.iter().any(|c| c.check == *check), "{check:?}");
    }
    let names: Vec<_> = CONTROLS.iter().map(|c| c.name).collect();
    assert_eq!(names, ["K1", "K2", "K3", "K4", "K5", "K6"]);
    let Plant::Tree { to, .. } = control("K3").plant else {
        panic!("K3 plants in a manifest");
    };
    assert_eq!(to.matches(GIT).count(), 1);
}

#[test]
fn a_plant_whose_text_is_not_there_once_is_refused() {
    assert_eq!(planted("a b c", "b", "x", "K").unwrap(), "a x c");
    assert!(planted("a c", "b", "x", "K").is_err());
    assert!(planted("b b", "b", "x", "K").is_err());
}

/// K3's repository is one Git can clone, with the crate it plants, and its address is a file's.
#[test]
fn the_planted_repository_can_be_cloned() {
    let dir = target_dir().join(format!("deny-git-{}", std::process::id()));
    let address = planted_repository(&dir.join("made")).unwrap();
    assert!(address.starts_with("file:///"), "{address}");
    let clone = dir.join("clone");
    succeed(
        Command::new("git")
            .args(["clone", "--quiet", &address])
            .arg(&clone),
        "the clone",
    )
    .unwrap();
    let manifest = fs::read_to_string(clone.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("name = \"planted-git-source\""));
    assert!(clone.join("src/lib.rs").is_file());
    fs::remove_dir_all(&dir).unwrap();
}

// ------------------------------------------------------------------ running it

#[test]
fn it_refuses_outside_github_actions() {
    assert!(guard(Some("true")).is_ok());
    for actions in [None, Some(""), Some("false"), Some("1")] {
        assert!(guard(actions).unwrap_err().contains("CI alone"));
    }
}

#[test]
fn the_arguments_hold_each_workspace_to_its_lock() {
    let shown = |checks: &[Check]| -> Vec<String> {
        arguments(Path::new("m/Cargo.toml"), Path::new("deny.toml"), checks)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect()
    };
    let policy = shown(POLICY_CHECKS).join(" ");
    for needed in [
        "deny --format json ",
        " --log-level info ",
        " --workspace ",
        " --locked ",
        " --manifest-path m/Cargo.toml ",
        " --config deny.toml ",
    ] {
        assert!(policy.contains(needed), "{needed}: {policy}");
    }
    assert!(policy.ends_with(" check --allow=accepted bans licenses sources"));
    assert!(
        shown(ADVISORY_CHECKS)
            .join(" ")
            .ends_with(" check --allow=accepted --deny=index-failure advisories licenses")
    );
}

/// Loom's workspace is the one the models use: the committed lock, byte for byte, and the one
/// manifest that names Loom.
#[test]
fn looms_workspace_is_the_models_own() {
    let dir = target_dir().join(format!("deny-loom-{}", std::process::id()));
    loom::write_workspace(&repo_root(), &dir).unwrap();
    let lock = fs::read_to_string(dir.join("Cargo.lock")).unwrap();
    assert_eq!(lock, loom::MODEL_LOCK);
    let Plant::Tree { file, from, .. } = control("K6").plant else {
        panic!("K6 plants in a manifest");
    };
    let manifest = fs::read_to_string(dir.join(file)).unwrap();
    assert_eq!(manifest.matches(from).count(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_summary_page_is_a_table() {
    let page = markdown(
        "A title",
        &[
            Line {
                what: "one".into(),
                passed: true,
                detail: "fine".into(),
            },
            Line {
                what: "two".into(),
                passed: false,
                detail: "a | b\nc".into(),
            },
        ],
    );
    assert!(page.starts_with("## A title\n\n| | What | Result |\n|---|---|---|\n"));
    assert!(page.contains("| passed | one | fine |\n"));
    assert!(page.contains("| **failed** | two | a \\| b c |\n"));
}

/// An ignored entry holds on its last day and not on the next (TASKS item 254), and one without a
/// last day never holds. The policy's own entry is the one read.
#[test]
fn an_ignored_entry_ends_on_its_day() {
    let policy = fs::read_to_string(repo_root().join(POLICY)).unwrap();
    assert_eq!(
        ignored_too_long(&policy, "2026-12-30"),
        Vec::<String>::new()
    );
    let late = ignored_too_long(&policy, "2026-12-31");
    assert_eq!(late.len(), 1);
    assert!(late[0].contains("was 2026-12-30") && late[0].contains("pin-project-lite@0.2.17"));
    assert_eq!(ignored_too_long(&policy, "2027-01-01").len(), 1);
    let undated = edited(&policy, "; until 2026-12-30", "");
    assert!(ignored_too_long(&undated, "2026-12-03")[0].starts_with("no `until"));
    let vague = edited(&policy, "until 2026-12-30", "until 2026, or so");
    assert!(ignored_too_long(&vague, "2026-12-03")[0].starts_with("no `until"));
    assert_eq!(
        ignored_too_long("ignore = []\n", "2026-12-03"),
        Vec::<String>::new()
    );
}

/// A list in any other form is refused, with its days in it or not: an entry that is not read would
/// never end.
#[test]
fn a_list_of_ignored_entries_in_another_form_is_refused() {
    let entry = r#"{ crate = "a@1.0.0", reason = "TASKS item 1; until 2026-12-30" }"#;
    let good = format!("[advisories]\nignore = [\n    {entry},\n]\n");
    assert_eq!(ignored(&good), Ok(vec![format!("{entry},").as_str()]));
    for bad in [
        // No list at all, and one that does not end.
        "[advisories]\n".to_string(),
        format!("ignore = [\n    {entry},\n"),
        // On one line, with another space, with another name for the key, and in an inline table.
        format!("ignore = [{entry}]\n"),
        format!("ignore=[\n    {entry},\n]\n"),
        format!("\"ignore\" = [\n    {entry},\n]\n"),
        format!("advisories = {{ ignore = [{entry}] }}\n"),
        // A second list, beside an empty one and beside the first.
        format!("ignore = []\n[other]\nignore = [{entry}]\n"),
        format!("{good}[other]\nignore = [\n    {entry},\n]\n"),
        // Two entries on a line, one over two lines, one with no table, and a list that ends on an
        // entry's line.
        format!("ignore = [\n    {entry}, {entry},\n]\n"),
        "ignore = [\n    { crate = \"a@1.0.0\",\n    reason = \"b\" },\n]\n".to_string(),
        "ignore = [\n    \"RUSTSEC-2026-0001\",\n]\n".to_string(),
        format!("ignore = [\n    {entry}]\n"),
    ] {
        assert!(ignored(&bad).is_err(), "{bad}");
        let late = ignored_too_long(&bad, "2026-12-03");
        assert!(
            late.len() == 1 && late[0].contains("must say `ignore` once"),
            "{bad}"
        );
        named(|tree| tree.policy = bad.clone(), "must say `ignore` once");
    }
}

// ------------------------------------------------------------------ the gate

fn tree() -> Tree {
    Tree::read(&repo_root()).unwrap()
}

#[test]
fn the_tree_passes() {
    assert_eq!(problems(&tree()), Vec::<String>::new());
}

/// One change to the tree that the gate must name.
fn named(change: impl FnOnce(&mut Tree), expected: &str) {
    let mut tree = tree();
    change(&mut tree);
    let problems = problems(&tree);
    assert!(
        problems.iter().any(|p| p.contains(expected)),
        "`{expected}` is not in {problems:?}"
    );
}

#[test]
fn a_lock_nothing_checks_is_named() {
    named(
        |tree| {
            tree.locks
                .push(("new/Cargo.lock".into(), "[[package]]\n".into()));
        },
        "new/Cargo.lock is a lock file of Cargo's that",
    );
    named(
        |tree| {
            tree.locks
                .retain(|(name, _)| name != "tests/fuzz/Cargo.lock")
        },
        "tests/fuzz/Cargo.lock is not there",
    );
}

#[test]
fn the_interface_locks_are_not_cargos() {
    let names: Vec<_> = tree().locks.into_iter().map(|(name, _)| name).collect();
    assert_eq!(
        names.into_iter().collect::<BTreeSet<_>>(),
        Workspace::ALL.map(|w| w.lock().to_string()).into()
    );
}

#[test]
fn a_build_script_no_lock_holds_is_named() {
    named(
        |tree| tree.policy = tree.policy.replace("libc@0.2.191", "libc@0.2.190"),
        "lets libc 0.2.190 run code",
    );
    named(
        |tree| {
            tree.policy = tree
                .policy
                .replace("    \"libc@0.2.191\",\n", "    \"libc\",\n")
        },
        "is not one `\"name@version\",`",
    );
    named(
        |tree| tree.policy = tree.policy.replace("allow-build-scripts", "allowed"),
        "holds no `allow-build-scripts` list",
    );
}

#[test]
fn a_control_whose_text_is_gone_is_named() {
    for control in CONTROLS {
        let name = format!("control {}: its text occurs 0 times", control.name);
        named(
            |tree| match control.plant {
                Plant::Policy { from, .. } => tree.policy = tree.policy.replace(from, ""),
                Plant::Tree { file, from, .. } => {
                    for (_, planted, text) in &mut tree.planted {
                        if *planted == file {
                            *text = text.replace(from, "");
                        }
                    }
                }
            },
            &name,
        );
    }
}

#[test]
fn another_cargo_deny_is_named() {
    named(
        |tree| tree.installer = tree.installer.replace("version=0.21.0", "version=0.22.2"),
        "does not install supply_chain.rs's version",
    );
    named(
        |tree| tree.installer = tree.installer.replace(DIGEST, &"0".repeat(64)),
        "does not install supply_chain.rs's digest",
    );
    named(
        |tree| tree.provenance = tree.provenance.replace(DIGEST, ""),
        "does not record",
    );
}

/// The review's finding 4: an installer that no longer checks the digest, or checks it after it
/// unpacked the crate.
#[test]
fn an_installer_that_checks_less_is_named() {
    let check = "echo \"$digest  $crate\" | sha256sum --check --strict\n";
    let unpack = "tar -xzf \"$crate\" -C \"$work\"\n";
    let expected = "the download, the check of its digest, and then the unpacking";
    named(
        |tree| tree.installer = tree.installer.replace(check, ""),
        expected,
    );
    named(
        |tree| {
            tree.installer = tree
                .installer
                .replace(&format!("{check}{unpack}"), &format!("{unpack}{check}"));
        },
        expected,
    );
    named(
        |tree| tree.installer = tree.installer.replace("set -euo pipefail\n", ""),
        "stops it at the first failure",
    );
    named(
        |tree| tree.installer = tree.installer.replace("install --locked", "install"),
        "the build from the crate's own lock",
    );
}

/// The review's finding 3: cargo-deny reads more licences from a file of this name, by its place.
#[test]
fn a_file_that_would_widen_the_policy_is_named() {
    named(
        |tree| {
            tree.exceptions
                .push("tests/fuzz/deny.exceptions.toml".into())
        },
        "tests/fuzz/deny.exceptions.toml would widen",
    );
    let root = target_dir().join(format!("deny-tree-{}", std::process::id()));
    for name in [
        "a/deny.exceptions.toml",
        "b/.deny.exceptions.toml",
        "deny.toml",
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
    }
    let found: Vec<_> = scratch::listed(&root, "test")
        .unwrap()
        .into_iter()
        .filter(|file| EXCEPTIONS.iter().any(|known| file.ends_with(known)))
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_listed_package_no_lock_holds_is_named() {
    named(
        |tree| {
            for (_, text) in &mut tree.locks {
                *text = text.replace("name = \"valuable\"", "name = \"other\"");
            }
        },
        "NEVER_BUILT lists valuable 0.1.1",
    );
}

/// The review's finding 4: a job that runs the check and cannot fail by it, or does not run it.
#[test]
fn a_job_that_no_longer_checks_is_named() {
    let ci = "ci.yml's job for cargo-deny";
    for (old, new) in [
        ("\n  supply-chain:\n", "\n  other:\n"),
        // The check skipped, or let fail, before its line, on it, after it and for the whole job.
        (
            CI_CHECK,
            "      - name: Check\n        if: false\n        run: cargo --locked xtask deny\n",
        ),
        (
            "        run: cargo --locked xtask deny\n",
            "        run: cargo --locked xtask deny || true\n",
        ),
        (
            "        run: cargo --locked xtask deny\n",
            "        run: cargo --locked xtask deny\n        continue-on-error: true\n",
        ),
        (
            CI_JOB,
            "\n  supply-chain:\n    name: licences, sources and bans (cargo-deny)\n    needs: changes\n    if: false\n",
        ),
    ] {
        named(
            |tree| {
                assert_eq!(tree.ci.matches(old).count(), 1, "{old}");
                tree.ci = tree.ci.replace(old, new);
            },
            ci,
        );
    }
    // A key of the job's may stand after its steps.
    let last = "      - name: The job left the checkout as committed\n        run: bash .github/ci/checkout-unchanged.sh\n";
    named(
        |tree| {
            let (before, job) = tree.ci.split_once(CI_JOB).unwrap();
            let job = job.replacen(last, &format!("{last}    continue-on-error: true\n"), 1);
            tree.ci = format!("{before}{CI_JOB}{job}");
        },
        "sets `continue-on-error: true` after its steps",
    );
    // After the job's own last step: another job (TASKS item 214's) may follow it in the file.
    named(
        |tree| {
            let (before, job) = tree.advisories.split_once(ADVISORIES_JOB).unwrap();
            let job = job.replacen(last, &format!("{last}    continue-on-error: true\n"), 1);
            tree.advisories = format!("{before}{ADVISORIES_JOB}{job}");
        },
        "advisories.yml's job for cargo-deny sets `continue-on-error: true`",
    );
    named(
        |tree| {
            tree.advisories = tree.advisories.replace(
                "run: cargo --locked xtask deny --advisories",
                "run: \"true\"",
            );
        },
        "advisories.yml's job for cargo-deny",
    );
}

#[test]
fn a_workflow_that_may_do_more_is_named() {
    named(
        |tree| tree.advisories = tree.advisories.replace("      - deny.toml\n", ""),
        "its triggers",
    );
    named(
        |tree| tree.advisories = tree.advisories.replace("contents: read", "contents: write"),
        "grants a write permission",
    );
    named(
        |tree| {
            tree.advisories
                .push_str("          token: ${{ secrets.TOKEN }}\n")
        },
        "uses a secret",
    );
    named(
        |tree| {
            tree.advisories
                .push_str("      - uses: actions/checkout@v7\n")
        },
        "uses an action not pinned by commit",
    );
}
