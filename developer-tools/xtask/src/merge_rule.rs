//! The merge rule: the one check for `main`'s branch protection to require (owner items 430 and
//! 439, part 3(c); TASKS item 229). CI's first job, `changes`, asks [`kind`] whether a change is
//! documents only, and then every job but `check` is skipped. Its last job, `merge-rule`, asks
//! again and judges every job's result ([`refusals`]): for code, only `success` passes.
//!
//! - **The last job never skips itself.** GitHub counts a required job that was skipped as
//!   passed, and skips a job when one it needs fails ("Troubleshooting required status checks",
//!   read 2026-12-03). So it runs under `always()`, and judges what the others did.
//! - **What cannot be shown to be documents only is code.**
//! - **On a pull request the judge is built from the tip of the branch merged into**
//!   (`.github/ci/merge-rule.sh`), so a change to this file judges the next pull request, not its
//!   own.
//! - **The judge asks for a result from every job it lists** ([`JOBS`]; TASKS item 314). So a pull
//!   request that drops a job, from `ci.yml` or from the last job's `needs`, is refused by the
//!   tip's list, whatever its own list says. One that removes or renames a job on purpose is
//!   refused the same way, by one line naming the job removed or the name given up, and merges
//!   only as the last item below says. A job the tip's list does not hold, as a pull request that
//!   adds one has, is judged by its result alone.
//! - **What no mechanism here stops:** GitHub runs a pull request's own workflow file, so one that
//!   rewrites the job `merge-rule` in `ci.yml` judges itself. The session that asks for a merge
//!   reads every change under `.github/` and says so.
//! - **A job removed or renamed on purpose** (TASKS item 314; the Founder session's ruling of
//!   2026-12-11, under owner item 440). The judge cannot see a change to the list of jobs until it
//!   lands, so such a pull request's merge rule is red. These conditions cover that case alone:
//!   1. Its description and its TASKS entry name each job it removes or renames, with the reason,
//!      before CI runs. A red line that names any other job, or has any other cause, blocks as it
//!      always has.
//!   2. A renamed job ran under its new name in the same run and passed, judged by its result. A
//!      removal says what now covers the removed job's checks, or that nothing does and why; the
//!      second needs the Founder session's word for it in so many words, beyond the merge word.
//!   3. The merge word for it quotes the red line it accepts. Without that, the red line blocks.
//!   4. The run of the push to `main` that follows is green, the merge rule included, under the
//!      new list. If it is not, it goes to the Founder session before anything else lands.
//!
//! [`gate`], part of `check`, holds `ci.yml` to [`JOBS`], so a job added under a new name fails
//! until it is listed here. It reads the workflow's lines and not its YAML, and refuses a line
//! where a job's name stands that it cannot read plainly. It also refuses a Rust file that
//! compiles a document in, since no job but `check` would then see the change. What it cannot
//! see: a document a job opens while it runs, and a job's name made by an expression.

use std::path::Path;

use crate::json::Json;
use crate::lex;
use crate::progress::BADGE;
use crate::{Result, collect_files, documents, repo_root};

/// The branch item 430 speaks of.
const MAIN: &str = "main";

/// GitHub's names of the two events the workflow runs on.
const PULL_REQUEST: &str = "pull_request";
const PUSH: &str = "push";

// ------------------------------------------------------------------ documents or code

/// What a change holds.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    /// Documents only: this many files, each of them one item 430 names.
    Documents(usize),
    /// Code, or nothing that can be shown to be documents only, and why.
    Code(String),
}

/// A change, as the workflow names it.
#[derive(Debug, Clone, Copy)]
struct Change<'a> {
    /// GitHub's name of the event.
    event: &'a str,
    /// The branch the change goes to.
    into: &'a str,
    /// A pull request's: the tip of that branch. A push's: the last commit of `main` whose run
    /// passed. Empty if the workflow could not say.
    base: &'a str,
    /// The change's last commit.
    head: &'a str,
}

/// `git` with these arguments: its output, if it ran and succeeded.
type Git<'a> = &'a dyn Fn(&[&str]) -> Option<Vec<u8>>;

/// Whether `change` is documents only.
fn kind(change: Change<'_>, git: Git<'_>) -> Kind {
    documents_in(change, git).map_or_else(Kind::Code, Kind::Documents)
}

/// The number of files in `change` if each is a document, or why that cannot be said.
fn documents_in(change: Change<'_>, git: Git<'_>) -> Result<usize> {
    let Change {
        event,
        into,
        base,
        head,
    } = change;
    // A check belongs to a commit, not to a pull request. Without this, a pull request from the
    // same head into another branch, where the difference is documents, could pass the check for
    // a head that brings code to `main`.
    if into != MAIN {
        return Err(format!("the change goes to `{into}`, not to `{MAIN}`"));
    }
    if event != PULL_REQUEST && event != PUSH {
        return Err(format!(
            "the event is `{event}`, not `{PULL_REQUEST}` or `{PUSH}`"
        ));
    }
    if base.is_empty() {
        return Err("the workflow named no commit to compare with".to_string());
    }
    for commit in [base, head] {
        if !is_commit(commit) {
            return Err(format!("`{commit}` is not a commit's full name"));
        }
    }
    let bases = git(&["merge-base", "--all", base, head])
        .ok_or_else(|| format!("git found no merge base of {base} and {head}"))?;
    let bases = String::from_utf8(bases).map_err(|_| "git's merge base is not text")?;
    let bases: Vec<&str> = bases.lines().collect();
    let [from] = bases.as_slice() else {
        return Err(format!("{} merge bases, not one", bases.len()));
    };
    if !is_commit(from) {
        return Err(format!(
            "git's merge base `{from}` is not a commit's full name"
        ));
    }
    // The last commit that passed says something of this one only if this one was made from it.
    if event == PUSH && *from != base {
        return Err(format!(
            "{base}, whose run passed, is not an ancestor of {head}"
        ));
    }
    // `--no-renames`: a renamed file is then a deletion and an addition, and both paths are
    // judged. `diff-tree` reads no setting of the user's that could change the list.
    let raw = git(&[
        "diff-tree",
        "-r",
        "--raw",
        "-z",
        "--no-renames",
        "--no-abbrev",
        from,
        head,
    ])
    .ok_or_else(|| format!("git could not list the files changed from {from} to {head}"))?;
    all_documents(&raw)
}

/// Whether `text` is a commit's name in full.
fn is_commit(text: &str) -> bool {
    text.len() == 40
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The number of files in `raw`, `git diff-tree --raw -z`'s output, if each is a document; or the
/// first that is not, or what cannot be read.
fn all_documents(raw: &[u8]) -> Result<usize> {
    const CUT: &str = "git's list of the changed files is cut short";
    if raw.is_empty() {
        return Err("no file changed".to_string());
    }
    let mut fields = raw.strip_suffix(b"\0").ok_or(CUT)?.split(|byte| *byte == 0);
    let mut files = 0;
    while let Some(entry) = fields.next() {
        let entry = std::str::from_utf8(entry).map_err(|_| "git's list is not text")?;
        let path = fields.next().ok_or(CUT)?;
        let path = std::str::from_utf8(path).map_err(|_| "a changed file's path is not UTF-8")?;
        let parts: Vec<&str> = entry.strip_prefix(':').unwrap_or("").split(' ').collect();
        let [old, new, _, _, status] = parts.as_slice() else {
            return Err(format!("git's line `{entry}` cannot be read"));
        };
        if !matches!(*status, "A" | "D" | "M") {
            return Err(format!("{path}: git's status `{status}`"));
        }
        // A symlink, a submodule or an executable is not a document, whatever its name.
        for mode in [old, new] {
            if !matches!(*mode, "000000" | "100644") {
                return Err(format!("{path} is not a plain file (mode {mode})"));
            }
        }
        if !is_document(path) {
            return Err(format!("{path} is not a document"));
        }
        files += 1;
    }
    Ok(files)
}

/// Item 430's list: Markdown, which the requirements matrix and `PROGRESS.md` are, and the
/// progress page's badge.
fn is_document(path: &str) -> bool {
    path.ends_with(".md") || path == BADGE
}

// ------------------------------------------------------------------ the verdict

/// When a job runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runs {
    /// On every change.
    Always,
    /// On every change but a documents-only one.
    UnlessDocuments,
    /// After every other job, whatever they did: the required check.
    Last,
}

/// Every job of `ci.yml`, by its id, and when it runs. A new job is added here, and to the last
/// job's `needs`, with its reason if it runs on documents too.
const JOBS: &[(&str, Runs)] = &[
    ("changes", Runs::Always),
    ("toolchain", Runs::UnlessDocuments),
    // It runs every gate that reads a document (item 430).
    ("check", Runs::Always),
    ("images-on-macos", Runs::UnlessDocuments),
    ("kani", Runs::UnlessDocuments),
    ("boot-software-cpu", Runs::UnlessDocuments),
    ("boot-real-cpu", Runs::UnlessDocuments),
    ("windows-firmware-script", Runs::UnlessDocuments),
    ("processors", Runs::UnlessDocuments),
    ("fuzz", Runs::UnlessDocuments),
    ("vnbf-nversion", Runs::UnlessDocuments),
    ("coverage", Runs::UnlessDocuments),
    ("supply-chain", Runs::UnlessDocuments),
    ("audits", Runs::UnlessDocuments),
    ("aml-oracle", Runs::UnlessDocuments),
    (LAST, Runs::Last),
];

/// The id of the required check's job.
const LAST: &str = "merge-rule";

/// The required check's name, as GitHub shows it and as the branch protection names it.
const CHECK_NAME: &str = "merge rule";

/// The jobs that run on every change.
fn always() -> impl Iterator<Item = &'static str> {
    JOBS.iter()
        .filter(|(_, runs)| *runs == Runs::Always)
        .map(|(job, _)| *job)
}

/// Each job's result in `needs`, GitHub's `toJSON(needs)`.
fn results(needs: &str) -> Result<Vec<(String, String)>> {
    let Json::Object(jobs) =
        Json::parse(needs).map_err(|e| format!("the jobs' results cannot be read: {e}"))?
    else {
        return Err("the jobs' results are not an object".to_string());
    };
    jobs.into_iter()
        .map(|(job, value)| {
            let result = value
                .get("result")
                .and_then(Json::as_str)
                .ok_or_else(|| format!("job `{job}` has no result"))?
                .to_string();
            Ok((job, result))
        })
        .collect()
}

/// Why a change of this kind does not pass with these results: nothing, if it does. Every job of
/// [`JOBS`] but the last must have a result (TASKS item 314); a job the list does not hold is
/// judged by its result alone.
fn refusals(kind: &Kind, results: &[(String, String)]) -> Vec<String> {
    let mut refused = Vec::new();
    for (job, _) in JOBS.iter().filter(|(_, runs)| *runs != Runs::Last) {
        if !results.iter().any(|(name, _)| name == job) {
            refused.push(format!("job `{job}` has no result"));
        }
    }
    for (job, result) in results {
        let may_skip = matches!(kind, Kind::Documents(_)) && !always().any(|name| name == job);
        if result != "success" && !(may_skip && result == "skipped") {
            refused.push(format!("job `{job}`: {result}"));
        }
    }
    refused
}

// ------------------------------------------------------------------ the commands

/// `merge-rule kind` and `merge-rule verdict`, with the event, the branch, the commit to compare
/// with and the change's last commit; `verdict` reads the jobs' results from `NEEDS`.
pub(crate) fn run(arguments: &[&str]) -> Result {
    let [what @ ("kind" | "verdict"), event, into, base, head] = arguments else {
        return Err(
            "merge-rule: give `kind` or `verdict`, then the event, the branch the change goes to, \
             the commit to compare with (empty if there is none) and the change's last commit"
                .to_string(),
        );
    };
    let root = repo_root();
    let change = Change {
        event,
        into,
        base,
        head,
    };
    let kind = kind(change, &|arguments| documents::git(&root, arguments));
    match &kind {
        Kind::Documents(files) => {
            eprintln!("xtask: merge-rule: documents only: {files} files, each item 430's");
        }
        Kind::Code(why) => eprintln!("xtask: merge-rule: code: {why}"),
    }
    if *what == "kind" {
        // Standard output holds this line alone: the workflow keeps it as the job's output.
        println!("documents={}", matches!(kind, Kind::Documents(_)));
        return Ok(());
    }
    let needs = std::env::var("NEEDS").map_err(|e| format!("merge-rule: NEEDS: {e}"))?;
    let results = results(&needs)?;
    for (job, result) in &results {
        println!("xtask: merge-rule: {job}: {result}");
    }
    let refused = refusals(&kind, &results);
    if refused.is_empty() {
        println!("xtask: merge-rule: passed");
        Ok(())
    } else {
        Err(format!("merge-rule: refused:\n  {}", refused.join("\n  ")))
    }
}

// ------------------------------------------------------------------ the workflow

const WORKFLOWS: &str = ".github/workflows";
const CI: &str = ".github/workflows/ci.yml";

/// The conditions a job skipped for documents may have. The second is a job's that runs after
/// failed ones too.
const CONDITIONS: &[&str] = &[
    "${{ needs.changes.outputs.documents != 'true' }}",
    "${{ !cancelled() && needs.changes.outputs.documents != 'true' }}",
];

/// The lines the first and the last job must hold, each once: what carries the answer, and what
/// judges.
const HELD_LINES: &[(&str, &[&str])] = &[
    (
        "changes",
        &[
            "      documents: ${{ steps.kind.outputs.documents }}",
            "        id: kind",
            "        run: bash .github/ci/merge-rule.sh kind",
        ],
    ),
    (
        LAST,
        &[
            "          NEEDS: ${{ toJSON(needs) }}",
            "        run: bash .github/ci/merge-rule.sh verdict",
        ],
    ),
];

/// One job of a workflow: its id, and its lines but the blank ones and the comments.
#[derive(Debug)]
struct Job<'a> {
    id: &'a str,
    lines: Vec<&'a str>,
}

/// `text`'s key and value, if it is a plain `key:` or `key: value`.
fn plain_key(text: &str) -> Option<(&str, &str)> {
    let (key, value) = text.split_once(':')?;
    let plain = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (plain && (value.is_empty() || value.starts_with(' '))).then(|| (key, value.trim()))
}

/// The jobs of the workflow `text`, in order, or the first line that cannot be read plainly where
/// a job could stand. GitHub reads YAML, which has many ways to write a job; this reads one, and
/// refuses the rest, so that no job GitHub would run is passed over.
fn jobs_in(text: &str) -> Result<Vec<Job<'_>>> {
    let mut jobs: Vec<Job<'_>> = Vec::new();
    let mut in_jobs = false;
    let mut sections = 0;
    for (at, line) in text.lines().enumerate() {
        let refuse = |what: &str| Err(format!("line {}: {what}: `{}`", at + 1, line.trim()));
        let body = line.trim_start_matches(' ');
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        if body.starts_with('\t') {
            return refuse("a tab where the spaces of an indentation stand");
        }
        match line.len() - body.len() {
            0 => {
                let Some((key, value)) = plain_key(body) else {
                    return refuse("not a plain key");
                };
                in_jobs = key == "jobs";
                if in_jobs {
                    sections += 1;
                    if !value.is_empty() || sections > 1 {
                        return refuse("`jobs:` must stand once, alone on its line");
                    }
                }
            }
            _ if !in_jobs => {}
            2 => {
                let Some((id, "")) = plain_key(body) else {
                    return refuse("not a plain job");
                };
                if jobs.iter().any(|job| job.id == id) {
                    return refuse("a second job of one name");
                }
                jobs.push(Job {
                    id,
                    lines: Vec::new(),
                });
            }
            indentation => {
                let Some(job) = jobs.last_mut().filter(|_| indentation >= 4) else {
                    return refuse("neither a job nor part of one");
                };
                if indentation == 4 {
                    let Some((key, _)) = plain_key(body) else {
                        return refuse("not a plain key of a job");
                    };
                    if job.value(key).is_some() {
                        return refuse("a second key of one name");
                    }
                }
                job.lines.push(line);
            }
        }
    }
    Ok(jobs)
}

impl<'a> Job<'a> {
    /// The job's own keys, with where each stands in its lines.
    fn keys(&self) -> impl Iterator<Item = (usize, &'a str, &'a str)> {
        self.lines.iter().enumerate().filter_map(|(at, line)| {
            let (key, value) = plain_key(line.strip_prefix("    ")?)?;
            Some((at, key, value))
        })
    }

    /// The value on the line of the job's own key `name`.
    fn value(&self, name: &str) -> Option<&'a str> {
        self.keys()
            .find(|(_, key, _)| *key == name)
            .map(|(_, _, value)| value)
    }

    /// The jobs this one needs: one name, a list in brackets, or one `- name` on each line.
    fn needs(&self) -> Vec<&'a str> {
        let Some((at, _, value)) = self.keys().find(|(_, key, _)| *key == "needs") else {
            return Vec::new();
        };
        if value.is_empty() {
            return self
                .lines
                .iter()
                .skip(at + 1)
                .map_while(|line| line.strip_prefix("      - "))
                .map(str::trim)
                .collect();
        }
        value
            .strip_prefix('[')
            .and_then(|list| list.strip_suffix(']'))
            .map_or_else(
                || vec![value],
                |list| list.split(',').map(str::trim).collect(),
            )
    }
}

/// What in `ci`, the text of `ci.yml`, is not as [`JOBS`] says, and what in the other workflows
/// (`others`, each with its path) would show a second check under the required one's name.
fn workflow_problems(ci: &str, others: &[(String, String)]) -> Vec<String> {
    let jobs = match jobs_in(ci) {
        Ok(jobs) => jobs,
        Err(e) => return vec![format!("{CI} cannot be read plainly: {e}")],
    };
    let mut problems = Vec::new();
    for job in &jobs {
        let Some((_, runs)) = JOBS.iter().find(|(id, _)| *id == job.id) else {
            problems.push(format!(
                "{CI}: job `{}` is not in JOBS (developer-tools/xtask/src/merge_rule.rs): list it there, with when it runs",
                job.id
            ));
            continue;
        };
        problems.extend(job_problems(job, *runs, &jobs));
    }
    for (id, _) in JOBS {
        if !jobs.iter().any(|job| job.id == *id) {
            problems.push(format!("{CI}: no job `{id}`, which JOBS lists"));
        }
    }
    let shown = |text: &str| {
        text.lines()
            .filter_map(|line| {
                let line = line.trim_start().trim_start_matches("- ");
                line.strip_prefix("name:")
            })
            .filter(|name| {
                name.trim()
                    .trim_matches(['"', '\''])
                    .eq_ignore_ascii_case(CHECK_NAME)
            })
            .count()
    };
    if shown(ci) != 1 {
        problems.push(format!(
            "{CI}: {} names `{CHECK_NAME}`, not one: the required check's",
            shown(ci)
        ));
    }
    for (path, text) in others {
        if shown(text) != 0 {
            problems.push(format!(
                "{path}: a name `{CHECK_NAME}`, which is the required check's in {CI}"
            ));
        }
    }
    problems
}

/// What in `job`, one of `jobs`, is not as `runs` says.
fn job_problems(job: &Job<'_>, runs: Runs, jobs: &[Job<'_>]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut problem = |what: String| problems.push(format!("{CI}: job `{}` {what}", job.id));
    let needs = job.needs();
    let condition = job.value("if");
    // A job that may fail and count as passed would hide its failure from the last job.
    if job.value("continue-on-error").is_some() {
        problem("has a `continue-on-error` of its own".to_string());
    }
    match runs {
        Runs::Always => {
            if condition.is_some() || !needs.is_empty() {
                problem(
                    "runs on every change, so it has no `if:` and needs no other job".to_string(),
                );
            }
        }
        Runs::UnlessDocuments => {
            if !needs.contains(&"changes") {
                problem("does not need `changes`".to_string());
            }
            if !condition.is_some_and(|condition| CONDITIONS.contains(&condition)) {
                problem(format!(
                    "must have one of these conditions, as a job skipped for documents: {}",
                    CONDITIONS.join(" or ")
                ));
            }
        }
        Runs::Last => {
            if condition != Some("${{ always() }}") {
                problem("must have the condition `${{ always() }}`: GitHub counts a skipped check as passed".to_string());
            }
            if job.value("name") != Some(CHECK_NAME) {
                problem(format!("must be shown as `{CHECK_NAME}`"));
            }
            for other in jobs.iter().filter(|other| other.id != job.id) {
                let found = needs.iter().filter(|id| **id == other.id).count();
                if found != 1 {
                    problem(format!(
                        "must need `{}` once, and does {found} times",
                        other.id
                    ));
                }
            }
            for line in &job.lines {
                let key = line.trim_start().trim_start_matches("- ");
                let step = !line.starts_with("    if:") && key.starts_with("if:");
                if step || key.starts_with("continue-on-error:") {
                    problem(format!("must run and obey every step, and has `{key}`"));
                }
            }
        }
    }
    for (_, lines) in HELD_LINES.iter().filter(|(id, _)| *id == job.id) {
        for held in *lines {
            let found = job.lines.iter().filter(|line| *line == held).count();
            if found != 1 {
                problem(format!(
                    "must hold `{}` once, and does {found} times",
                    held.trim()
                ));
            }
        }
    }
    problems
}

/// Where `source` compiles a document in: `include_str!`, `include_bytes!` or `include!` of one,
/// or a module whose file is one. Each with its line.
fn documents_compiled_in(source: &str) -> Vec<(usize, String)> {
    let badge = BADGE.rsplit('/').next().unwrap_or(BADGE);
    let tokens = lex::tokens(source);
    let mut found = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let next = |n: usize| tokens.get(at + n);
        let included = ["include_str", "include_bytes", "include"]
            .iter()
            .any(|name| token.is_ident(name))
            && next(1).is_some_and(|t| t.is_punct('!'));
        let end = if included {
            lex::closing(&tokens, at + 2).unwrap_or(at)
        } else if token.is_ident("path") && next(1).is_some_and(|t| t.is_punct('=')) {
            at + 2
        } else {
            continue;
        };
        for text in tokens.get(at + 2..=end).unwrap_or_default() {
            if matches!(text.kind, lex::Kind::Str { .. })
                && (text.text.ends_with(".md") || text.text.ends_with(badge))
            {
                found.push((lex::line_of(source, text.start), text.text.to_string()));
            }
        }
    }
    found
}

/// `cargo xtask check`'s gate on the merge rule: `ci.yml` as [`JOBS`] says, no second check of the
/// required one's name, and no document compiled into a program.
pub(crate) fn gate() -> Result {
    let root = repo_root();
    let read = |path: &Path| {
        std::fs::read_to_string(path)
            .map_err(|e| format!("merge-rule gate: {}: {e}", path.display()))
    };
    let relative = |path: &Path| {
        path.strip_prefix(&root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    };
    let files = |directory: &Path, want: &dyn Fn(&str) -> bool| {
        let mut files = Vec::new();
        collect_files(directory, &|_| false, want, &mut files)
            .map_err(|e| format!("merge-rule gate: {}: {e}", directory.display()))?;
        Ok::<_, String>(files)
    };
    let ci = read(&root.join(CI))?;
    let mut others = Vec::new();
    for path in files(&root.join(WORKFLOWS), &|_| true)? {
        if path != root.join(CI) {
            others.push((relative(&path), read(&path)?));
        }
    }
    let mut problems = workflow_problems(&ci, &others);
    let sources = files(&root, &|name| name.ends_with(".rs"))?;
    for path in &sources {
        for (line, document) in documents_compiled_in(&read(path)?) {
            problems.push(format!(
                "{}:{line}: compiles in {document}: a change to it alone would run `check` and no other job",
                relative(path)
            ));
        }
    }
    if problems.is_empty() {
        println!(
            "xtask: merge-rule gate: {} jobs, {} of them run on documents too, all judged by `{CHECK_NAME}`; no document compiled into {} Rust files",
            JOBS.len(),
            always().count(),
            sources.len()
        );
        return Ok(());
    }
    Err(format!(
        "the merge-rule gate (TASKS item 229; developer-tools/xtask/src/merge_rule.rs):\n  {}",
        problems.join("\n  ")
    ))
}

#[cfg(test)]
mod tests;
