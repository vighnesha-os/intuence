use std::fs;
use std::path::PathBuf;
use std::process::Command;

use super::*;
use crate::target_dir;

const BASE: &str = "1111111111111111111111111111111111111111";
const HEAD: &str = "2222222222222222222222222222222222222222";
const OTHER: &str = "3333333333333333333333333333333333333333";

/// A pull request into `main`.
const PULL: Change<'static> = Change {
    event: PULL_REQUEST,
    into: MAIN,
    base: BASE,
    head: HEAD,
};

/// `git diff-tree --raw -z`'s output for these files: the modes, the status and the path.
fn raw(files: &[(&str, &str, &str)]) -> Vec<u8> {
    files
        .iter()
        .flat_map(|(modes, status, path)| {
            format!(":{modes} {BASE} {HEAD} {status}\0{path}\0").into_bytes()
        })
        .collect()
}

/// What `kind` says of `change` when git answers with these merge bases and this list.
fn told(change: Change<'_>, bases: Option<&str>, list: Option<&[u8]>) -> Kind {
    kind(change, &|arguments| match arguments.first() {
        Some(&"merge-base") => bases.map(|text| text.as_bytes().to_vec()),
        Some(&"diff-tree") => list.map(<[u8]>::to_vec),
        _ => panic!("git {arguments:?}"),
    })
}

/// What `kind` says of a pull request that changes these files.
fn files(files: &[(&str, &str, &str)]) -> Kind {
    told(PULL, Some(&format!("{BASE}\n")), Some(&raw(files)))
}

fn code(why: &str) -> Kind {
    Kind::Code(why.to_string())
}

#[test]
fn item_430_s_files_are_documents() {
    assert_eq!(
        files(&[
            ("100644 100644", "M", "docs/engineering/TASKS.md"),
            ("100644 100644", "M", "docs/requirements/adr-0005.md"),
            ("100644 100644", "M", "PROGRESS.md"),
            ("100644 100644", "M", "assets/badges/requirements-done.svg"),
            ("000000 100644", "A", "docs/a new name.md"),
            ("100644 000000", "D", "docs/old.md"),
        ]),
        Kind::Documents(6)
    );
}

#[test]
fn one_file_of_another_kind_is_code() {
    for path in [
        "framekernel/src/sched.rs",
        ".github/workflows/ci.yml",
        "docs/x.md/y.rs",
        "docs/x.md.rs",
        "docs/x.MD",
        "docs/xmd",
        "assets/branding/mark.svg",
        "docs/assets/badges/requirements-done.svg",
        "CODEOWNERS",
    ] {
        assert_eq!(
            files(&[
                ("100644 100644", "M", "docs/engineering/TASKS.md"),
                ("100644 100644", "M", path),
            ]),
            code(&format!("{path} is not a document"))
        );
    }
}

#[test]
fn a_document_s_name_on_another_kind_of_file_is_code() {
    for (modes, mode) in [
        ("000000 120000", "120000"),
        ("000000 160000", "160000"),
        ("100644 100755", "100755"),
        ("100755 100644", "100755"),
    ] {
        assert_eq!(
            files(&[(modes, "M", "docs/x.md")]),
            code(&format!("docs/x.md is not a plain file (mode {mode})"))
        );
    }
}

#[test]
fn a_change_of_no_file_is_code() {
    assert_eq!(files(&[]), code("no file changed"));
}

#[test]
fn a_list_that_cannot_be_read_is_code() {
    let whole = raw(&[
        ("100644 100644", "M", "docs/a.md"),
        ("100644 100644", "M", "docs/b.md"),
    ]);
    let bases = format!("{BASE}\n");
    let list = |list: &[u8]| told(PULL, Some(&bases), Some(list));
    assert_eq!(list(&whole), Kind::Documents(2));
    // Cut anywhere: inside a path, before one, and at a path's end without its NUL.
    let cut = "git's list of the changed files is cut short";
    for end in [whole.len() - 1, whole.len() - 4, whole.len() - 10] {
        assert_eq!(list(&whole[..end]), code(cut), "cut at {end}");
    }
    let second = whole.iter().rposition(|byte| *byte == b':').unwrap();
    let entry_alone = second + whole[second..].iter().position(|byte| *byte == 0).unwrap() + 1;
    assert_eq!(list(&whole[..entry_alone]), code(cut));
    // Not a path git writes, and a line it does not.
    let mut bytes = whole.clone();
    bytes[second - 3] = 0xff;
    assert_eq!(list(&bytes), code("a changed file's path is not UTF-8"));
    assert_eq!(
        list(b"100644 M\0docs/a.md\0"),
        code("git's line `100644 M` cannot be read")
    );
    assert_eq!(
        files(&[("100644 120000", "T", "docs/x.md")]),
        code("docs/x.md: git's status `T`")
    );
    // Git refused.
    assert_eq!(
        told(PULL, Some(&bases), None),
        code(&format!(
            "git could not list the files changed from {BASE} to {HEAD}"
        ))
    );
}

#[test]
fn a_change_into_another_branch_is_code() {
    let documents = raw(&[("100644 100644", "M", "docs/a.md")]);
    let into = |into| {
        told(
            Change { into, ..PULL },
            Some(&format!("{BASE}\n")),
            Some(&documents),
        )
    };
    assert_eq!(into(MAIN), Kind::Documents(1));
    for other in ["land/batch-15", "Main", "refs/heads/main", ""] {
        assert_eq!(
            into(other),
            code(&format!("the change goes to `{other}`, not to `main`"))
        );
    }
}

#[test]
fn what_the_workflow_cannot_name_is_code() {
    let documents = raw(&[("100644 100644", "M", "docs/a.md")]);
    let of = |change| told(change, Some(&format!("{BASE}\n")), Some(&documents));
    assert_eq!(
        of(Change { base: "", ..PULL }),
        code("the workflow named no commit to compare with")
    );
    let not_hexadecimal = HEAD.replace('2', "G");
    for name in ["main", "--output=x", &BASE[1..], &not_hexadecimal] {
        let why = code(&format!("`{name}` is not a commit's full name"));
        assert_eq!(of(Change { base: name, ..PULL }), why);
        assert_eq!(of(Change { head: name, ..PULL }), why);
    }
    assert_eq!(
        of(Change {
            event: "workflow_dispatch",
            ..PULL
        }),
        code("the event is `workflow_dispatch`, not `pull_request` or `push`")
    );
}

#[test]
fn a_change_without_one_merge_base_is_code() {
    let documents = raw(&[("100644 100644", "M", "docs/a.md")]);
    let bases = |bases: Option<&str>| told(PULL, bases, Some(&documents));
    assert_eq!(
        bases(None),
        code(&format!("git found no merge base of {BASE} and {HEAD}"))
    );
    assert_eq!(bases(Some("")), code("0 merge bases, not one"));
    assert_eq!(
        bases(Some(&format!("{BASE}\n{OTHER}\n"))),
        code("2 merge bases, not one")
    );
    // A pull request's merge base is not the tip it is compared with, once `main` has moved on.
    assert_eq!(bases(Some(&format!("{OTHER}\n"))), Kind::Documents(1));
}

#[test]
fn a_push_is_compared_with_an_ancestor_only() {
    let documents = raw(&[("100644 100644", "M", "docs/a.md")]);
    let push = Change {
        event: PUSH,
        ..PULL
    };
    assert_eq!(
        told(push, Some(&format!("{BASE}\n")), Some(&documents)),
        Kind::Documents(1)
    );
    assert_eq!(
        told(push, Some(&format!("{OTHER}\n")), Some(&documents)),
        code(&format!(
            "{BASE}, whose run passed, is not an ancestor of {HEAD}"
        ))
    );
}

/// A repository of one test's own, under the target directory.
struct Repository(PathBuf);

impl Repository {
    fn new(name: &str) -> Self {
        let dir = target_dir()
            .join("xtask")
            .join("merge-rule-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let repository = Self(dir);
        repository.git(&["init", "--quiet"]);
        repository
    }

    fn git(&self, arguments: &[&str]) -> String {
        let settings = [
            "user.name=xtask test",
            "user.email=xtask@example.invalid",
            "commit.gpgsign=false",
            "init.defaultBranch=main",
        ];
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(settings.iter().flat_map(|setting| ["-c", setting]))
            .args(arguments)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {arguments:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Commits everything as it is, and gives the commit.
    fn commit(&self) -> String {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", "a commit"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn kind(&self, event: &str, base: &str, head: &str) -> Kind {
        let change = Change {
            event,
            into: MAIN,
            base,
            head,
        };
        kind(change, &|arguments| documents::git(&self.0, arguments))
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Text long enough for git to see a rename.
const LONG: &str = "fn main() {\n    one();\n    two();\n    three();\n    four();\n}\n";

#[test]
fn a_renamed_file_is_judged_by_both_its_names() {
    let repository = Repository::new("rename");
    repository.write("src/a.rs", LONG);
    repository.write("README.md", "# One\n");
    let before = repository.commit();
    repository.git(&["mv", "src/a.rs", "a.md"]);
    let after = repository.commit();
    // The move is a rename to git, with the setting that looks for one.
    repository.git(&["config", "diff.renames", "true"]);
    let shown = repository.git(&["diff", "--name-status", &before, &after]);
    assert!(shown.starts_with("R100"), "{shown}");
    assert_eq!(
        repository.kind(PULL_REQUEST, &before, &after),
        code("src/a.rs is not a document")
    );
}

#[test]
fn a_pull_request_is_judged_by_its_own_changes() {
    let repository = Repository::new("pull-request");
    repository.write("src/a.rs", LONG);
    repository.write("docs/a.md", "# A\n");
    let start = repository.commit();
    // Documents on a branch, while `main` gains code.
    repository.git(&["switch", "--quiet", "-c", "records"]);
    repository.write("docs/a.md", "# A, and more\n");
    repository.write("docs/b.md", "# B\n");
    let head = repository.commit();
    repository.git(&["switch", "--quiet", "--detach", &start]);
    repository.write("src/a.rs", "fn main() {}\n");
    let tip = repository.commit();
    assert_eq!(
        repository.kind(PULL_REQUEST, &tip, &head),
        Kind::Documents(2)
    );
    // The same branch with `main`'s code merged into it is documents still, and code of its own
    // makes it code.
    repository.git(&["switch", "--quiet", "records"]);
    repository.git(&["merge", "--quiet", "-m", "main", &tip]);
    let merged = repository.git(&["rev-parse", "HEAD"]);
    assert_eq!(
        repository.kind(PULL_REQUEST, &tip, &merged),
        Kind::Documents(2)
    );
    repository.write("src/b.rs", LONG);
    let with_code = repository.commit();
    assert_eq!(
        repository.kind(PULL_REQUEST, &tip, &with_code),
        code("src/b.rs is not a document")
    );
}

#[test]
fn a_push_after_code_that_never_passed_is_code() {
    let repository = Repository::new("push");
    repository.write("src/a.rs", LONG);
    let passed = repository.commit();
    // Code whose run was cancelled, or replaced while it waited, and then documents.
    repository.write("src/a.rs", "fn main() {}\n");
    let replaced = repository.commit();
    repository.write("docs/a.md", "# A\n");
    let documents = repository.commit();
    assert_eq!(
        repository.kind(PUSH, &replaced, &documents),
        Kind::Documents(1)
    );
    assert_eq!(
        repository.kind(PUSH, &passed, &documents),
        code("src/a.rs is not a document")
    );
}

// ------------------------------------------------------------------ the verdict

/// GitHub's `toJSON(needs)` with every job of `JOBS` at `success`, but those given.
fn needs(changed: &[(&str, &str)]) -> String {
    let jobs: Vec<String> = JOBS
        .iter()
        .filter(|(job, _)| *job != LAST)
        .map(|(job, _)| {
            let result = changed
                .iter()
                .find(|(name, _)| name == job)
                .map_or("success", |(_, result)| *result);
            format!("  \"{job}\": {{\n    \"result\": \"{result}\",\n    \"outputs\": {{}}\n  }}")
        })
        .collect();
    format!("{{\n{}\n}}", jobs.join(",\n"))
}

/// Why a change of `kind` is refused with every job at `success` but those given.
fn refused(kind: &Kind, changed: &[(&str, &str)]) -> Vec<String> {
    refusals(kind, &results(&needs(changed)).unwrap())
}

#[test]
fn code_passes_only_when_every_job_did() {
    let code = code("a reason");
    assert!(refused(&code, &[]).is_empty());
    for result in [
        "skipped",
        "failure",
        "cancelled",
        "timed_out",
        "Success",
        "",
    ] {
        for job in ["changes", "check", "fuzz", "aml-oracle"] {
            assert_eq!(
                refused(&code, &[(job, result)]),
                [format!("job `{job}`: {result}")]
            );
        }
    }
}

/// Every job a documents-only change skips, skipped, and then those given.
fn skipped_but<'a>(changed: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut all = changed.to_vec();
    all.extend(
        JOBS.iter()
            .filter(|(_, runs)| *runs == Runs::UnlessDocuments)
            .map(|(job, _)| (*job, "skipped")),
    );
    all
}

#[test]
fn documents_pass_with_the_other_jobs_skipped() {
    let documents = Kind::Documents(1);
    assert!(refused(&documents, &skipped_but(&[])).is_empty());
    // A job that ran and passed is no harm.
    assert!(refused(&documents, &[]).is_empty());
    // The same results are not a pass for code.
    assert_eq!(
        refused(&code("a reason"), &skipped_but(&[])).len(),
        JOBS.len() - 3
    );
}

#[test]
fn documents_need_check_and_a_job_that_failed_is_never_a_skipped_one() {
    let documents = Kind::Documents(1);
    for (job, result) in [
        ("check", "skipped"),
        ("check", "failure"),
        ("changes", "skipped"),
        ("kani", "failure"),
        ("kani", "cancelled"),
        ("kani", "neutral"),
    ] {
        assert_eq!(
            refused(&documents, &skipped_but(&[(job, result)])),
            [format!("job `{job}`: {result}")]
        );
    }
}

#[test]
fn results_that_name_too_little_are_refused() {
    // Every job of the list but the last, in its order (TASKS item 314).
    let every: Vec<String> = JOBS
        .iter()
        .filter(|(job, _)| *job != LAST)
        .map(|(job, _)| format!("job `{job}` has no result"))
        .collect();
    assert_eq!(every.len(), JOBS.len() - 1);
    for kind in [Kind::Documents(1), code("a reason")] {
        assert_eq!(refusals(&kind, &results("{}").unwrap()), every);
    }
    for (text, why) in [
        ("", "the jobs' results cannot be read"),
        ("[]", "the jobs' results are not an object"),
        ("{\"check\": {}}", "job `check` has no result"),
        (
            "{\"check\": {\"result\": true}}",
            "job `check` has no result",
        ),
        (&needs(&[])[..40], "the jobs' results cannot be read"),
    ] {
        let error = results(text).unwrap_err();
        assert!(error.starts_with(why), "{text:?}: {error}");
    }
}

/// Every result `needs` gives for a change of `kind`: each job at `success`, or for documents the
/// jobs it skips at `skipped`. Then `added` with its result, and without `dropped`.
fn results_for(kind: &Kind, added: Option<(&str, &str)>, dropped: &str) -> Vec<(String, String)> {
    let all = match kind {
        Kind::Documents(_) => needs(&skipped_but(&[])),
        Kind::Code(_) => needs(&[]),
    };
    let mut all: Vec<(String, String)> = results(&all)
        .unwrap()
        .into_iter()
        .filter(|(job, _)| job != dropped)
        .collect();
    if let Some((job, result)) = added {
        all.push((job.to_string(), result.to_string()));
    }
    all
}

/// TASKS item 314 (finding C287-C3): a job the list holds with no result is refused, for code
/// and for documents. The finding's case is `fuzz`, dropped from `ci.yml` and from a pull
/// request's own list: the tip's list still holds it. The control: with every result, both
/// kinds pass.
#[test]
fn every_job_the_list_holds_must_have_a_result() {
    for kind in [code("a reason"), Kind::Documents(1)] {
        assert!(refusals(&kind, &results_for(&kind, None, "")).is_empty());
        for (job, _) in JOBS.iter().filter(|(job, _)| *job != LAST) {
            assert_eq!(
                refusals(&kind, &results_for(&kind, None, job)),
                [format!("job `{job}` has no result")],
                "{kind:?}"
            );
        }
    }
}

/// A job the list does not hold, as a pull request that adds one has, is judged by its result
/// (TASKS item 314, decision 1): `success` passes, anything else is refused, and `skipped` passes
/// for documents only. A renamed job is refused by one line, which names its old name alone.
#[test]
fn a_job_the_list_does_not_hold_is_judged_by_its_result() {
    const NEW: &str = "a-new-job";
    assert!(!JOBS.iter().any(|(job, _)| *job == NEW));
    let code = code("a reason");
    let documents = Kind::Documents(1);
    for kind in [&code, &documents] {
        assert!(refusals(kind, &results_for(kind, Some((NEW, "success")), "")).is_empty());
        assert_eq!(
            refusals(kind, &results_for(kind, Some((NEW, "failure")), "")),
            [format!("job `{NEW}`: failure")]
        );
        assert_eq!(
            refusals(kind, &results_for(kind, Some((NEW, "success")), "fuzz")),
            ["job `fuzz` has no result"],
            "{kind:?}: `fuzz` renamed"
        );
    }
    assert!(
        refusals(
            &documents,
            &results_for(&documents, Some((NEW, "skipped")), "")
        )
        .is_empty()
    );
    assert_eq!(
        refusals(&code, &results_for(&code, Some((NEW, "skipped")), "")),
        [format!("job `{NEW}`: skipped")]
    );
}

#[test]
fn the_command_takes_four_values() {
    for arguments in [
        &["kind"][..],
        &["kind", PULL_REQUEST, MAIN, BASE],
        &["judge", PULL_REQUEST, MAIN, BASE, HEAD],
        &["kind", PULL_REQUEST, MAIN, BASE, HEAD, "more"],
    ] {
        assert!(run(arguments).unwrap_err().starts_with("merge-rule: give"));
    }
}

// ------------------------------------------------------------------ the workflow

fn ci() -> String {
    fs::read_to_string(repo_root().join(CI)).unwrap()
}

/// What is wrong with `ci.yml` once each `from`, found once, is `to`.
fn edited(edits: &[(&str, &str)]) -> Vec<String> {
    let mut text = ci();
    for (from, to) in edits {
        assert_eq!(text.matches(from).count(), 1, "{from:?}");
        text = text.replace(from, to);
    }
    workflow_problems(&text, &[])
}

/// The one problem that holds `what`.
fn only(problems: &[String], what: &str) {
    assert!(
        problems.len() == 1 && problems[0].contains(what),
        "not {what:?} alone: {problems:#?}"
    );
}

const NEW_JOB: &str = "\n  deny:\n    name: cargo-deny\n    needs: changes\n    if: ${{ needs.changes.outputs.documents != 'true' }}\n    runs-on: ubuntu-24.04\n    steps:\n      - run: true\n";
const CHECK_JOB: &str = "\n  check:\n    name: cargo xtask check\n";

#[test]
fn ci_is_as_the_list_says() {
    assert_eq!(workflow_problems(&ci(), &[]), Vec::<String>::new());
    assert_eq!(gate(), Ok(()));
}

#[test]
fn a_new_job_must_be_listed_even_if_the_last_job_needs_it() {
    let before_check = format!("{NEW_JOB}{CHECK_JOB}");
    only(
        &edited(&[
            (CHECK_JOB, &before_check),
            ("      - aml-oracle\n", "      - aml-oracle\n      - deny\n"),
        ]),
        "job `deny` is not in JOBS",
    );
    // A listed job that is gone.
    let text = ci();
    let from = text.find("\n  coverage:\n").unwrap();
    let to = from + 1 + text[from + 1..].find("\n  supply-chain:\n").unwrap();
    let without = format!("{}{}", &text[..from], &text[to..]);
    only(&workflow_problems(&without, &[]), "no job `coverage`");
}

#[test]
fn a_job_written_another_way_is_refused_and_not_passed_over() {
    let mut cases: Vec<(&str, String)> = [
        ("a quoted name", "\n  \"deny\":\n    name: x\n"),
        ("a job in braces", "\n  deny: {runs-on: ubuntu-24.04}\n"),
        ("a merge key", "\n  <<: *more\n"),
        ("an anchor", "\n  deny: &deny\n    name: x\n"),
        ("a complex key", "\n  ? deny\n  : {}\n"),
        ("one space", "\n deny:\n    name: x\n"),
        ("three spaces", "\n   deny:\n    name: x\n"),
        ("a tab", "\n\tdeny:\n"),
        ("a job twice", "\n  fuzz:\n    name: x\n"),
        ("a key twice", "\n  deny:\n    if: a\n    if: b\n"),
        ("a second section", "\njobs:\n  deny:\n    name: x\n"),
        ("a quoted section", "\n\"jobs\":\n  deny:\n    name: x\n"),
        ("a merged key", "\n  deny:\n    <<: *more\n"),
    ]
    .map(|(what, job)| (what, format!("{job}{CHECK_JOB}")))
    .into();
    cases.push(("jobs in braces", String::new()));
    for (what, job) in cases {
        let problems = if job.is_empty() {
            edited(&[("\njobs:\n", "\njobs: {}\n")])
        } else {
            edited(&[(CHECK_JOB, &job)])
        };
        assert!(
            problems.len() == 1 && problems[0].contains("cannot be read plainly"),
            "{what}: {problems:#?}"
        );
    }
}

#[test]
fn the_last_job_needs_every_other_one() {
    only(
        &edited(&[("      - kani\n", "")]),
        "must need `kani` once, and does 0 times",
    );
    only(
        &edited(&[("      - kani\n", "      - kani\n      - kani\n")]),
        "must need `kani` once, and does 2 times",
    );
}

#[test]
fn the_last_job_always_runs_and_obeys_its_steps() {
    for condition in ["${{ !cancelled() }}", "${{ success() }}", "always()"] {
        only(
            &edited(&[(
                "    if: ${{ always() }}\n",
                &format!("    if: {condition}\n"),
            )]),
            "must have the condition `${{ always() }}`",
        );
    }
    only(
        &edited(&[("    if: ${{ always() }}\n", "")]),
        "must have the condition `${{ always() }}`",
    );
    let step = "      - name: Every job's result, judged\n";
    for key in ["if: false", "continue-on-error: true"] {
        only(
            &edited(&[(step, &format!("{step}        {key}\n"))]),
            &format!("must run and obey every step, and has `{key}`"),
        );
    }
    let judge = "        run: bash .github/ci/merge-rule.sh verdict\n";
    only(
        &edited(&[(
            judge,
            "        run: bash .github/ci/merge-rule.sh verdict || true\n",
        )]),
        "must hold `run: bash .github/ci/merge-rule.sh verdict` once, and does 0 times",
    );
}

#[test]
fn a_job_is_skipped_for_documents_only() {
    let name = "    name: VNBF's two parsers compared (vnbf-nversion --full)\n    needs: changes\n";
    let condition = "    if: ${{ needs.changes.outputs.documents != 'true' }}\n";
    let held = format!("{name}{condition}");
    only(
        &edited(&[(&held, &name.replace("    needs: changes\n", condition))]),
        "job `vnbf-nversion` does not need `changes`",
    );
    for other in [
        "",
        "    if: false\n",
        "    if: ${{ needs.changes.outputs.documents == 'false' && github.actor != 'x' }}\n",
    ] {
        only(
            &edited(&[(&held, &format!("{name}{other}"))]),
            "job `vnbf-nversion` must have one of these conditions",
        );
    }
    // `check` runs on every change, and waits for nothing.
    only(
        &edited(&[(CHECK_JOB, &format!("{CHECK_JOB}{condition}"))]),
        "job `check` runs on every change",
    );
}

#[test]
fn no_job_may_fail_and_count_as_passed() {
    only(
        &edited(&[(
            CHECK_JOB,
            &format!("{CHECK_JOB}    continue-on-error: true\n"),
        )]),
        "job `check` has a `continue-on-error` of its own",
    );
}

#[test]
fn the_check_s_name_is_shown_once() {
    let shown = "    name: merge rule\n";
    assert_eq!(edited(&[(shown, "    name: the merge rule\n")]).len(), 2);
    only(
        &edited(&[(
            "    name: coverage of the host tests\n",
            "    name: \"Merge Rule\"\n",
        )]),
        "2 names `merge rule`, not one",
    );
    let other = "jobs:\n  pass:\n    name: 'merge rule'\n".to_string();
    only(
        &workflow_problems(&ci(), &[(".github/workflows/other.yml".to_string(), other)]),
        ".github/workflows/other.yml: a name `merge rule`",
    );
}

#[test]
fn a_document_compiled_in_is_found() {
    let source = r##"
        //! include_str!("../in-a-comment.md")
        #![doc = include_str!("../README.md")]
        const A: &[u8] = include_bytes!(concat!(env!("X"), "/a.md"));
        const B: &str = include_str!("vectors.txt");
        const C: &str = "a string that says include_str!(\"c.md\")";
        #[path = "module.md"]
        mod module;
        include!(r"generated.md");
        const D: &str = include_str!("../../assets/badges/requirements-done.svg");
        fn e(path: &str) -> bool { path == "e.md" }
    "##;
    assert_eq!(
        documents_compiled_in(source),
        [
            (3, "../README.md"),
            (4, "/a.md"),
            (7, "module.md"),
            (9, "generated.md"),
            (10, "../../assets/badges/requirements-done.svg"),
        ]
        .map(|(line, document)| (line, document.to_string()))
    );
}
