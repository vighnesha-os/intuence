//! `cargo xtask vet`: cargo-vet over every lock file in the tree, with audits imported from five
//! organisations and none in ORIGINS' name, and its negative controls (owner item 422; CLAUDE.md
//! §4, §5 and §60; TASKS item 214).
//!
//! - **What is checked.** The three workspaces of [`Workspace`], each against its own store under
//!   `supply-chain/<workspace>/`, always named with `--store-path`. Every crate is held to
//!   `safe-to-run`: none of them ships, and each runs only on the development Mac and on CI.
//! - **On CI alone.** cargo-vet is never installed on the development Mac (item 422 (2)), so
//!   `cargo xtask vet` refuses outside GitHub Actions. [`gate`], which `check` runs, starts no
//!   program but Git.
//! - **Nothing is fetched on a pull request** (item 422 (3)): `--locked` holds the imported audits
//!   to `imports.lock`, and `--frozen` lets cargo-vet reach no network at all. `--locked` compares
//!   the imports by name alone, so [`gate`] holds their addresses.
//! - **The judge reads the JSON report and never the exit code.** cargo-vet 0.10.3 exits with 255
//!   both when a crate is not vetted and on an error. Its report and its error are both written to
//!   standard output, so [`read_report`] refuses anything but one JSON value.
//! - **The controls** ([`CONTROLS`]) plant one fault each, in a copy, never in the tree. KV1, KV2
//!   and KV4 plant into what cargo-vet wrote, so their texts are checked here, on CI, where a
//!   missing one fails the run.
//! - **`--propose`,** each day: the stores regenerated from the imports as they stand that day, in
//!   a copy, and reported. It never writes the tree; a change is a reviewed pull request.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Line, MEMBER, MEMBER_LINE, NEVER_BUILT, Workspace, markdown, planted, succeed};
use crate::json::Json;
use crate::{Result, cargo, locked_packages, loom, repo_root, scratch, target_dir};

pub(crate) mod identifiers;

/// The release `.github/ci/install-cargo-vet.sh` installs: the newest on crates.io, and at least
/// 14 days old when this was built (the ruling's Q1).
pub(crate) const VERSION: &str = "0.10.3";
/// The SHA-256 of that release's crate, which the installer checks.
pub(crate) const DIGEST: &str = "173c2501643f10d4b4f1157da393d9dedb9c288f2ec8687c08bd5b71f89478d6";

const INSTALLER: &str = ".github/ci/install-cargo-vet.sh";
const CI: &str = ".github/workflows/ci.yml";
const ADVISORIES: &str = ".github/workflows/advisories.yml";
const PROVENANCE: &str = "docs/engineering/SOURCE_PROVENANCE.md";
/// The folder of the stores.
const STORES: &str = "supply-chain";
/// What the stores quote, from whom, and under which licence (the ruling's R1).
const NOTICE: &str = "supply-chain/NOTICE.md";
/// Each store's files.
const STORE_FILES: [&str; 3] = ["config.toml", "audits.toml", "imports.lock"];

/// Where this run's reports go, under the target directory. CI keeps them.
const REPORTS: &str = "xtask/vet";
/// Where the copies are made, under the target directory.
const SCRATCH: &str = "vet-scratch";

/// The audit sets a store with third-party crates imports, by cargo-vet's registry's names and
/// addresses (the ruling's Q3: the five under Apache-2.0), in cargo-vet's order.
pub(crate) const IMPORTS: &[(&str, &str)] = &[
    (
        "bytecode-alliance",
        "https://raw.githubusercontent.com/bytecodealliance/wasmtime/main/supply-chain/audits.toml",
    ),
    (
        "embark-studios",
        "https://raw.githubusercontent.com/EmbarkStudios/rust-ecosystem/main/audits.toml",
    ),
    (
        "google",
        "https://raw.githubusercontent.com/google/supply-chain/main/audits.toml",
    ),
    (
        "mozilla",
        "https://raw.githubusercontent.com/mozilla/supply-chain/main/audits.toml",
    ),
    (
        "zcash",
        "https://raw.githubusercontent.com/zcash/rust-ecosystem/main/supply-chain/audits.toml",
    ),
];

/// The criteria every crate is held to (the ruling's Q4).
const CRITERIA: &str = "safe-to-run";
/// What each exemption says (Q5): an exemption is not an audit.
pub(crate) const EXEMPTION_NOTE: &str =
    "TASKS item 214: no imported audit covers it; not audited by ORIGINS";
/// The fuzzers' first-party crates: their dependencies are normal ones, which cargo-vet holds to
/// `safe-to-deploy` unless a policy says otherwise.
const FUZZ_POLICIES: &[&str] = &["origin-fuzz", "origin-fuzz-harness"];

/// The source crates.io's packages have in a lock.
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// A workspace's store, from the top of the tree.
fn store(workspace: Workspace) -> String {
    format!("{STORES}/{}", workspace.name())
}

/// What a workspace's store imports.
fn imports(workspace: Workspace) -> &'static [(&'static str, &'static str)] {
    match workspace {
        Workspace::Repository => &[],
        Workspace::Fuzz | Workspace::Loom => IMPORTS,
    }
}

/// The policies a workspace's store holds, each `safe-to-run`.
fn policies(workspace: Workspace) -> &'static [&'static str] {
    match workspace {
        Workspace::Fuzz => FUZZ_POLICIES,
        Workspace::Repository | Workspace::Loom => &[],
    }
}

// ------------------------------------------------------------------ cargo-vet's report

/// What cargo-vet concluded.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Every third-party package of the graph, as `name version`.
    Vetted(BTreeSet<String>),
    /// Each package not vetted, as `name version`, with the criteria it lacks.
    Unvetted(Vec<(String, Vec<String>)>),
    /// The packages a violation names, as cargo-vet's `name:version`.
    Violation(Vec<String>),
    /// An error, or output that is no report: its messages.
    Error(String),
}

/// The messages of an error and of each error under it.
fn messages(error: &Json, into: &mut Vec<String>) {
    if let Some(message) = error.get("message").and_then(Json::as_str) {
        into.push(message.to_string());
    }
    for related in error
        .get("related")
        .and_then(Json::as_array)
        .unwrap_or_default()
    {
        messages(related, into);
    }
}

/// The `name version` of a `{name, version}`.
fn package(json: &Json) -> std::result::Result<String, String> {
    let part = |key: &str| {
        json.get(key)
            .and_then(Json::as_str)
            .ok_or_else(|| format!("a package without a {key}"))
    };
    Ok(format!("{} {}", part("name")?, part("version")?))
}

/// The `name version` of each `{name, version}` in `list`.
fn packages(list: Option<&Json>) -> std::result::Result<Vec<String>, String> {
    list.and_then(Json::as_array)
        .ok_or("a list of packages is missing")?
        .iter()
        .map(package)
        .collect()
}

/// cargo-vet's standard output, read. Anything but exactly one JSON value is an error, and so is
/// a report with a conclusion this does not know.
pub(crate) fn read_report(stdout: &str) -> Verdict {
    let json = match Json::parse(stdout) {
        Ok(json) => json,
        Err(e) => return Verdict::Error(format!("cargo-vet printed no one JSON value: {e}")),
    };
    if let Some(error) = json.get("error") {
        let mut all = Vec::new();
        messages(error, &mut all);
        return Verdict::Error(if all.is_empty() {
            "an error without a message".into()
        } else {
            all.join("; ")
        });
    }
    let read = || -> std::result::Result<Verdict, String> {
        match json.get("conclusion").and_then(Json::as_str) {
            Some("success") => {
                let mut all = BTreeSet::new();
                for key in ["vetted_fully", "vetted_partially", "vetted_with_exemptions"] {
                    all.extend(packages(json.get(key))?);
                }
                Ok(Verdict::Vetted(all))
            }
            Some("fail (vetting)") => {
                let mut failed = Vec::new();
                for failure in json
                    .get("failures")
                    .and_then(Json::as_array)
                    .ok_or("a failure without its list")?
                {
                    let named = package(failure)?;
                    let missing = failure
                        .get("missing_criteria")
                        .and_then(Json::as_array)
                        .ok_or("a failure without its missing criteria")?
                        .iter()
                        .map(|c| {
                            c.as_str()
                                .map(str::to_string)
                                .ok_or("a criterion that is no name")
                        })
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    failed.push((named, missing));
                }
                Ok(Verdict::Unvetted(failed))
            }
            Some("fail (violation)") => match json.get("violations") {
                Some(Json::Object(entries)) => Ok(Verdict::Violation(
                    entries.iter().map(|(key, _)| key.clone()).collect(),
                )),
                _ => Err("a violation without its list".into()),
            },
            other => Err(format!(
                "a report with a conclusion this does not know: {other:?}"
            )),
        }
    };
    read().unwrap_or_else(|e| Verdict::Error(format!("cargo-vet's report: {e}")))
}

/// The lock's packages from crates.io that a vetted graph left out, each as `name version`, apart
/// from what is never built ([`NEVER_BUILT`]); and what [`NEVER_BUILT`] lists that was read.
fn unread(workspace: Workspace, lock: &str, vetted: &BTreeSet<String>) -> Vec<String> {
    let never: BTreeSet<&str> = NEVER_BUILT
        .iter()
        .filter(|(w, _)| *w == workspace)
        .map(|(_, package)| *package)
        .collect();
    let mut problems = Vec::new();
    for package in locked_packages(lock) {
        if package.source.as_deref() != Some(CRATES_IO) {
            continue;
        }
        let named = format!("{} {}", package.name, package.version);
        match (vetted.contains(&named), never.contains(named.as_str())) {
            (false, false) => problems.push(format!("{named} is in the lock and was not vetted")),
            (true, true) => problems.push(format!(
                "{named} was vetted, and supply_chain.rs's NEVER_BUILT says it is never built"
            )),
            _ => {}
        }
    }
    problems
}

// ------------------------------------------------------------------ the negative controls

/// What a control changes.
#[derive(Clone, Copy, Debug)]
enum Plant {
    /// Every table whose header matches `header` (`*` standing for any text) taken out of the
    /// store's `file`, in a copy of the store. At least one must be there.
    Remove {
        file: &'static str,
        header: &'static str,
    },
    /// `from`, once in `file`, becomes `to`, in a copy of the tree, whose lock is then brought up
    /// to date and whose crates are fetched.
    Tree {
        file: &'static str,
        from: &'static str,
        to: &'static str,
    },
}

/// What must catch a control.
#[derive(Clone, Copy, Debug)]
enum Expect {
    /// A failure naming this crate, as `name version`.
    Unvetted(&'static str),
    /// An error whose messages hold these words.
    Error(&'static str),
}

#[derive(Clone, Copy, Debug)]
struct Control {
    name: &'static str,
    what: &'static str,
    workspace: Workspace,
    plant: Plant,
    expect: Expect,
}

/// KV1 to KV5 (TASKS item 214's contract; KV3 as ruled at 14:17Z on 2026-12-07). KV0 is the check
/// itself, of the tree as it is.
const CONTROLS: &[Control] = &[
    Control {
        name: "KV1",
        what: "an exemption removed, in the fuzzers' store",
        workspace: Workspace::Fuzz,
        plant: Plant::Remove {
            file: "config.toml",
            header: "[[exemptions.libfuzzer-sys]]",
        },
        expect: Expect::Unvetted("libfuzzer-sys 0.4.13"),
    },
    Control {
        name: "KV2",
        what: "an exemption removed, in Loom's store",
        workspace: Workspace::Loom,
        plant: Plant::Remove {
            file: "config.toml",
            header: "[[exemptions.loom]]",
        },
        expect: Expect::Unvetted("loom 0.7.2"),
    },
    Control {
        // A crate from a Git repository would not do: cargo-vet counts it as first-party and
        // never vets it (main.rs, lines 112 to 127, at 0.10.3). deny.toml refuses one, and 212's
        // K3 shows that it does.
        name: "KV3",
        what: "a crate from crates.io with no audit, added to a workspace member",
        workspace: Workspace::Repository,
        plant: Plant::Tree {
            file: MEMBER,
            from: MEMBER_LINE,
            to: "origin-crypto.workspace = true\nsmallvec = \"=0.6.13\"\n",
        },
        expect: Expect::Unvetted("smallvec 0.6.13"),
    },
    Control {
        name: "KV4",
        what: "the imported audits of one crate taken out of Loom's lock of imports",
        workspace: Workspace::Loom,
        plant: Plant::Remove {
            file: "imports.lock",
            header: "[[audits.*.audits.matchers]]",
        },
        expect: Expect::Unvetted("matchers 0.2.0"),
    },
    Control {
        name: "KV5",
        what: "one import taken out of the fuzzers' configuration, its lock unchanged",
        workspace: Workspace::Fuzz,
        plant: Plant::Remove {
            file: "config.toml",
            header: "[imports.zcash]",
        },
        expect: Expect::Error("imports.lock is out-of-date"),
    },
];

/// Whether a table's header line matches `header`, in which `*` stands for any text.
fn header_matches(header: &str, line: &str) -> bool {
    match header.split_once('*') {
        None => line == header,
        Some((before, after)) => {
            line.len() >= before.len() + after.len()
                && line.starts_with(before)
                && line.ends_with(after)
        }
    }
}

/// `text` without each table whose header matches `header`, and how many there were.
fn removed(text: &str, header: &str) -> (String, usize) {
    let mut kept = String::new();
    let mut skipping = false;
    let mut found = 0;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        if bare.starts_with('[') {
            skipping = header_matches(header, bare);
            found += usize::from(skipping);
        }
        if !skipping {
            kept.push_str(line);
        }
    }
    (kept, found)
}

/// Whether `verdict` shows `control` caught, or why not.
fn missed(control: &Control, verdict: &Verdict) -> Option<String> {
    match (control.expect, verdict) {
        (Expect::Unvetted(krate), Verdict::Unvetted(failed))
            if failed.iter().any(|(named, _)| named == krate) =>
        {
            None
        }
        (Expect::Error(words), Verdict::Error(message)) if message.contains(words) => None,
        (Expect::Unvetted(krate), _) => Some(format!(
            "the check is blind: {krate} was not reported unvetted; cargo-vet said {verdict:?}"
        )),
        (Expect::Error(words), _) => Some(format!(
            "the check is blind: no error saying `{words}`; cargo-vet said {verdict:?}"
        )),
    }
}

// ------------------------------------------------------------------ running it

/// Refuses outside GitHub Actions. It guards against a mistake and is no security boundary.
fn guard(actions: Option<&str>) -> Result {
    if actions == Some("true") {
        Ok(())
    } else {
        Err(
            "vet: cargo-vet runs on CI alone and is never installed on the development Mac \
             (owner item 422 (2)): the job `audits` of .github/workflows/ci.yml runs `cargo xtask \
             vet`, and .github/workflows/advisories.yml runs it with `--propose`"
                .into(),
        )
    }
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(path: &Path, text: &str) -> Result {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The store at `from` copied to `to`.
fn copy_store(from: &Path, to: &Path) -> Result {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for file in STORE_FILES {
        write(&to.join(file), &read(&from.join(file))?)?;
    }
    Ok(())
}

/// `cargo vet <subcommand> --manifest-path <manifest> --store-path <store> <options>`, the
/// subcommand first. cargo-vet 0.10.3's `Cli` sets clap's `args_conflicts_with_subcommands`
/// (`src/cli.rs` line 21, tag `v0.10.3`), so an option written before a subcommand is refused
/// with it: "the subcommand 'regenerate' cannot be used with: --manifest-path <PATH> --store-path
/// <STORE_PATH>" (CI run 48026109140). Each option used here is declared there with
/// `global = true`, so it is read after the subcommand, a nested one included.
fn vet(manifest: &Path, store: &Path, subcommand: &[&str], options: &[&str]) -> Command {
    let mut command = cargo();
    command
        .arg("vet")
        .args(subcommand)
        .arg("--manifest-path")
        .arg(manifest)
        .arg("--store-path")
        .arg(store)
        .args(options);
    command
}

/// The check's subcommand.
const CHECK: &[&str] = &["check"];
/// The check's options: no import fetched and no network reached by cargo-vet, and its report in
/// JSON.
const CHECK_OPTIONS: &[&str] = &[
    "--locked",
    "--frozen",
    "--no-minimize-exemptions",
    "--output-format",
    "json",
];
/// The proposal's subcommands before the exemptions are noted, in order.
const REGENERATE: [&[&str]; 2] = [&["regenerate", "imports"], &["regenerate", "exemptions"]];
/// The proposal's subcommand after they are noted.
const FMT: &[&str] = &["fmt"];

/// cargo-vet's check of the workspace at `manifest` against `store`, with nothing fetched by it.
/// Returns what it wrote to standard output, which is kept among the reports as `label`'s, with
/// what it logged.
fn check(manifest: &Path, store: &Path, reports: &Path, label: &str) -> Result<String> {
    // `--frozen` lets cargo-vet's own `cargo metadata` fetch nothing, so the crates come first.
    let mut fetch = cargo();
    fetch
        .args(["fetch", "--locked", "--manifest-path"])
        .arg(manifest);
    succeed(&mut fetch, &format!("vet: {label}: cargo fetch"))?;
    let output = vet(manifest, store, CHECK, CHECK_OPTIONS)
        .output()
        .map_err(|e| format!("vet: cannot start cargo: {e}"))?;
    let stdout = String::from_utf8(output.stdout)
        .map_err(|e| format!("vet: {label}: cargo-vet printed no UTF-8: {e}"))?;
    write(&reports.join(format!("{label}.json")), &stdout)?;
    write(
        &reports.join(format!("{label}.log")),
        &String::from_utf8_lossy(&output.stderr),
    )?;
    Ok(stdout)
}

/// Where one run's copies and reports are.
struct Places {
    tree: PathBuf,
    loom: PathBuf,
    stores: PathBuf,
    reports: PathBuf,
}

impl Places {
    fn top<'a>(&'a self, root: &'a Path, workspace: Workspace, copy: bool) -> &'a Path {
        match (workspace, copy) {
            (Workspace::Loom, _) => &self.loom,
            (_, true) => &self.tree,
            (_, false) => root,
        }
    }
}

/// Checks `workspace` as it stands.
fn check_workspace(workspace: Workspace, root: &Path, places: &Places) -> Result<Line> {
    let manifest = places
        .top(root, workspace, false)
        .join(workspace.directory())
        .join("Cargo.toml");
    let lock = read(&root.join(workspace.lock()))?;
    let printed = check(
        &manifest,
        &root.join(store(workspace)),
        &places.reports,
        workspace.name(),
    )?;
    let what = format!("{} ({}): {CRITERIA}", workspace.name(), workspace.lock());
    let (problems, detail) = match read_report(&printed) {
        Verdict::Vetted(all) => (
            unread(workspace, &lock, &all),
            format!("{} third-party packages vetted", all.len()),
        ),
        Verdict::Unvetted(failed) => (
            failed
                .iter()
                .map(|(named, missing)| format!("{named} is not vetted for {}", missing.join(", ")))
                .collect(),
            String::new(),
        ),
        Verdict::Violation(named) => (
            vec![format!(
                "an audit records a violation for {}",
                named.join(", ")
            )],
            String::new(),
        ),
        Verdict::Error(e) => (vec![format!("the run shows nothing: {e}")], String::new()),
    };
    Ok(Line {
        what,
        passed: problems.is_empty(),
        detail: if problems.is_empty() {
            detail
        } else {
            problems.join("; ")
        },
    })
}

/// Plants `control` in a copy, and runs its workspace's check there.
fn run_control(control: &Control, root: &Path, places: &Places) -> Result<Verdict> {
    let workspace = control.workspace;
    let copy = places.stores.join(control.name);
    copy_store(&root.join(store(workspace)), &copy)?;
    let mut top = places.top(root, workspace, false).to_path_buf();
    match control.plant {
        Plant::Remove { file, header } => {
            let path = copy.join(file);
            let (text, found) = removed(&read(&path)?, header);
            if found == 0 {
                return Err(format!(
                    "{}: {} holds no table `{header}`: bring the control up to date",
                    control.name,
                    store(workspace)
                ));
            }
            write(&path, &text)?;
        }
        Plant::Tree { file, from, to } => {
            scratch::populate(root, &places.tree, "vet")?;
            top = places.tree.clone();
            let path = top.join(file);
            write(&path, &planted(&read(&path)?, from, to, control.name)?)?;
            let manifest = top.join(workspace.directory()).join("Cargo.toml");
            let mut update = cargo();
            update
                .args(["update", "--workspace", "--manifest-path"])
                .arg(&manifest);
            succeed(&mut update, &format!("vet: {}: cargo update", control.name))?;
        }
    }
    let manifest = top.join(workspace.directory()).join("Cargo.toml");
    Ok(read_report(&check(
        &manifest,
        &copy,
        &places.reports,
        control.name,
    )?))
}

/// Prepares the places a run uses, and writes Loom's workspace.
fn places(root: &Path) -> Result<Places> {
    let scratch_dir = target_dir().join(SCRATCH);
    let reports = target_dir().join(REPORTS);
    for dir in [&reports, &scratch_dir] {
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let places = Places {
        tree: scratch_dir.join("tree"),
        loom: scratch_dir.join("loom"),
        stores: scratch_dir.join("stores"),
        reports,
    };
    loom::write_workspace(root, &places.loom)?;
    Ok(places)
}

/// Writes the summary, prints each line, and fails if one failed.
fn finish(title: &str, lines: &[Line], reports: &Path) -> Result {
    write(&reports.join("summary.md"), &markdown(title, lines))?;
    for line in lines {
        println!(
            "xtask: vet: {}: {}: {}",
            if line.passed { "passed" } else { "FAILED" },
            line.what,
            line.detail
        );
    }
    let failed = lines.iter().filter(|line| !line.passed).count();
    if failed == 0 {
        println!("xtask: vet: all {} lines as they must be", lines.len());
        Ok(())
    } else {
        Err(format!(
            "vet: {failed} of {} lines failed; what cargo-vet printed is under {}",
            lines.len(),
            reports.display()
        ))
    }
}

/// `cargo xtask vet`, and with `propose` the day's proposal.
pub(crate) fn run(propose: bool) -> Result {
    guard(std::env::var("GITHUB_ACTIONS").ok().as_deref())?;
    let installed = succeed(cargo().args(["vet", "--version"]), "cargo vet --version")?;
    if installed.trim() != format!("cargo-vet {VERSION}") {
        return Err(format!(
            "vet: cargo-vet {VERSION} is the version {INSTALLER} installs, and this is `{}`",
            installed.trim()
        ));
    }
    let root = repo_root();
    let places = places(&root)?;
    if propose {
        let lines = proposals(&root, &places)?;
        return finish(
            "cargo-vet: what the imports cover today",
            &lines,
            &places.reports,
        );
    }
    let mut lines = Vec::new();
    for workspace in Workspace::ALL {
        let checked = check_workspace(workspace, &root, &places);
        lines.push(checked.unwrap_or_else(|e| Line::failed(workspace.name().into(), e)));
    }
    for control in CONTROLS {
        let what = format!("control {}: {}", control.name, control.what);
        let missed = match run_control(control, &root, &places) {
            Ok(verdict) => missed(control, &verdict),
            Err(e) => Some(format!("it could not be planted or run: {e}")),
        };
        lines.push(match missed {
            Some(why) => Line::failed(what, why),
            None => Line {
                what,
                passed: true,
                detail: match control.expect {
                    Expect::Unvetted(krate) => format!("caught: {krate} is not vetted"),
                    Expect::Error(words) => format!("caught: `{words}`"),
                },
            },
        });
    }
    finish(
        "cargo-vet: audits imported, none in ORIGINS' name",
        &lines,
        &places.reports,
    )
}

// ------------------------------------------------------------------ the day's proposal

/// The exemptions in a store's `config.toml`, each as `name version`.
pub(crate) fn exemptions(config: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut name = None;
    for line in config.lines() {
        if line.starts_with('[') {
            name = line
                .strip_prefix("[[exemptions.")
                .and_then(|rest| rest.strip_suffix("]]"));
        } else if let (Some(krate), Some(version)) = (
            name,
            line.strip_prefix("version = \"")
                .and_then(|rest| rest.strip_suffix('"')),
        ) {
            found.insert(format!("{krate} {version}"));
        }
    }
    found
}

/// `config` with Q5's note on each exemption that has none.
pub(crate) fn noted(config: &str) -> String {
    let note = format!("notes = \"{EXEMPTION_NOTE}\"\n");
    let mut out = String::new();
    let mut open = false;
    let mut has_note = false;
    let close = |out: &mut String, open: bool, has_note: bool| {
        if open && !has_note {
            out.push_str(&note);
        }
    };
    for line in config.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        if bare.starts_with('[') || bare.is_empty() {
            close(&mut out, open, has_note);
            if bare.starts_with('[') {
                open = bare.starts_with("[[exemptions.");
            } else {
                open = false;
            }
            has_note = false;
        } else if open && bare.starts_with("notes = ") {
            has_note = true;
        }
        out.push_str(line);
    }
    close(&mut out, open, has_note);
    out
}

/// Each store regenerated in a copy from the imports as they stand, its exemptions noted, and
/// checked as a pull request would check it. Each line says what would change; none fails on a
/// difference.
fn proposals(root: &Path, places: &Places) -> Result<Vec<Line>> {
    let mut lines = Vec::new();
    for workspace in Workspace::ALL {
        let proposed = places.reports.join("proposed").join(workspace.name());
        copy_store(&root.join(store(workspace)), &proposed)?;
        let manifest = places
            .top(root, workspace, false)
            .join(workspace.directory())
            .join("Cargo.toml");
        for step in REGENERATE {
            succeed(
                &mut vet(&manifest, &proposed, step, &[]),
                &format!("vet: {}: cargo vet {}", workspace.name(), step.join(" ")),
            )?;
        }
        let config = proposed.join("config.toml");
        write(&config, &noted(&read(&config)?))?;
        succeed(
            &mut vet(&manifest, &proposed, FMT, &[]),
            &format!("vet: {}: cargo vet fmt", workspace.name()),
        )?;
        let label = format!("proposed-{}", workspace.name());
        let verdict = read_report(&check(&manifest, &proposed, &places.reports, &label)?);
        let before = exemptions(&read(&root.join(store(workspace)).join("config.toml"))?);
        let after = exemptions(&read(&config)?);
        let mut detail = format!("{} exemptions, {} now", before.len(), after.len());
        let gone: Vec<&String> = before.difference(&after).collect();
        let new: Vec<&String> = after.difference(&before).collect();
        if !gone.is_empty() {
            let _ = write!(
                detail,
                "; covered now or gone: {}",
                gone.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if !new.is_empty() {
            let _ = write!(
                detail,
                "; new: {}",
                new.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let same_lock = read(&root.join(store(workspace)).join("imports.lock"))?
            == read(&proposed.join("imports.lock"))?;
        let _ = write!(
            detail,
            "; imports.lock {}",
            if same_lock { "unchanged" } else { "changed" }
        );
        lines.push(Line {
            what: format!("{}: the store as regenerated today", workspace.name()),
            passed: matches!(verdict, Verdict::Vetted(_)),
            detail: match verdict {
                Verdict::Vetted(_) => detail,
                other => format!("{detail}; the regenerated store does not pass: {other:?}"),
            },
        });
    }
    Ok(lines)
}

// ------------------------------------------------------------------ the gate

/// A TOML file as `[header]` lines, each with its `key = value` lines, comments and blank lines
/// left out. A value that goes on over several lines (an array, a multi-line string) is kept as
/// its first line followed by the rest, joined with `\n`.
pub(crate) fn tables(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut tables: Vec<(String, Vec<(String, String)>)> = vec![(String::new(), Vec::new())];
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            tables.push((line.to_string(), Vec::new()));
            continue;
        }
        let (key, value) = line.split_once(" = ").unwrap_or((line, ""));
        let mut value = value.to_string();
        let closing = if value == "[" {
            Some("]")
        } else if value.starts_with("\"\"\"") && !(value.len() > 3 && value.ends_with("\"\"\"")) {
            Some("\"\"\"")
        } else {
            None
        };
        if let Some(closing) = closing {
            for next in lines.by_ref() {
                value.push('\n');
                value.push_str(next);
                if next.trim_end().ends_with(closing) {
                    break;
                }
            }
        }
        if let Some((_, keys)) = tables.last_mut() {
            keys.push((key.to_string(), value));
        }
    }
    tables
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

/// What is wrong with a store's `config.toml`.
fn config_problems(
    workspace: Workspace,
    config: &str,
    lock: &str,
    imports_lock: &str,
) -> Vec<String> {
    let place = format!("{}/config.toml", store(workspace));
    let from_crates_io: Vec<_> = locked_packages(lock)
        .into_iter()
        .filter(|package| package.source.as_deref() == Some(CRATES_IO))
        .collect();
    let locked: BTreeSet<String> = from_crates_io
        .iter()
        .map(|package| format!("{} {}", package.name, package.version))
        .collect();
    let locked_names: BTreeSet<&str> = from_crates_io
        .iter()
        .map(|package| package.name.as_str())
        .collect();
    let bases = delta_bases(imports_lock);
    let mut problems = Vec::new();
    let mut imported = Vec::new();
    let mut policies_held = Vec::new();
    for (header, keys) in tables(config) {
        let pairs: Vec<(&str, &str)> = keys.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        if header.is_empty() {
            if !pairs.is_empty() {
                problems.push(format!("{place} sets keys outside any table"));
            }
        } else if header == "[cargo-vet]" {
            if pairs != [("version", "\"0.10\"")] {
                problems.push(format!(
                    "{place}: [cargo-vet] is not `version = \"0.10\"` alone"
                ));
            }
        } else if let Some(name) = header
            .strip_prefix("[imports.")
            .and_then(|h| h.strip_suffix(']'))
        {
            match pairs.as_slice() {
                [("url", url)] => imported.push((name.to_string(), url.to_string())),
                _ => problems.push(format!(
                    "{place}: the import `{name}` holds more or less than its `url`"
                )),
            }
        } else if let Some(name) = header
            .strip_prefix("[policy.")
            .and_then(|h| h.strip_suffix(']'))
        {
            if pairs == [("criteria", quoted(CRITERIA).as_str())] {
                policies_held.push(name.to_string());
            } else {
                problems.push(format!(
                    "{place}: the policy of `{name}` is not `criteria = \"{CRITERIA}\"` alone"
                ));
            }
        } else if let Some(name) = header
            .strip_prefix("[[exemptions.")
            .and_then(|h| h.strip_suffix("]]"))
        {
            let version = pairs
                .iter()
                .find(|(k, _)| *k == "version")
                .map(|(_, v)| v.trim_matches('"'))
                .unwrap_or_default();
            let want = [
                ("version", quoted(version)),
                ("criteria", quoted(CRITERIA)),
                ("notes", quoted(EXEMPTION_NOTE)),
            ];
            let want: Vec<(&str, &str)> = want.iter().map(|(k, v)| (*k, v.as_str())).collect();
            if pairs != want {
                problems.push(format!(
                    "{place}: the exemption of `{name}` is not its version, `criteria = \"{CRITERIA}\"` \
                     and Q5's note, in that order"
                ));
            }
            let base = locked_names.contains(name)
                && bases.contains(&(name.to_string(), version.to_string()));
            if !locked.contains(&format!("{name} {version}")) && !base {
                problems.push(format!(
                    "{place} exempts {name} {version}, which {} does not hold from crates.io, and \
                     at which no imported delta of {name} in its imports.lock starts",
                    workspace.lock()
                ));
            }
        } else {
            problems.push(format!(
                "{place} holds a table this does not allow: {header}"
            ));
        }
    }
    let want: Vec<(String, String)> = imports(workspace)
        .iter()
        .map(|(name, url)| (name.to_string(), quoted(url)))
        .collect();
    if imported != want {
        problems.push(format!(
            "{place} does not import exactly the ruled sets, by name and address, in order: {}",
            imports(workspace)
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if policies_held != policies(workspace) {
        problems.push(format!(
            "{place} does not hold exactly the policies {:?}",
            policies(workspace)
        ));
    }
    problems
}

/// Each `(crate, version)` at which an imported delta audit in an `imports.lock` starts. An
/// exemption may stand at such a version of a crate the lock holds, though the lock holds a newer
/// one: cargo-vet's regeneration exempts the base, and the imported deltas chain from it to the
/// version built (the Founder session's ruling of 2026-12-08, with its stated limit).
fn delta_bases(imports_lock: &str) -> BTreeSet<(String, String)> {
    let mut bases = BTreeSet::new();
    for (header, keys) in tables(imports_lock) {
        if !fits("[[audits.*.audits.*]]", &header) {
            continue;
        }
        let Some(krate) = header.strip_suffix("]]").and_then(|h| h.rsplit('.').next()) else {
            continue;
        };
        for (key, value) in &keys {
            if key != "delta" {
                continue;
            }
            if let Some((from, _)) = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .and_then(|delta| delta.split_once(" -> "))
            {
                bases.insert((krate.to_string(), from.to_string()));
            }
        }
    }
    bases
}

/// What is wrong with a store's `audits.toml`: anything but its empty `[audits]` table. No audit,
/// wildcard audit, trust entry or criterion stands in ORIGINS' name (item 422 (4), Q5).
fn audits_problems(workspace: Workspace, audits: &str) -> Vec<String> {
    let tables = tables(audits);
    let only_audits = tables.len() == 2
        && tables[0].1.is_empty()
        && tables[1].0 == "[audits]"
        && tables[1].1.is_empty();
    if only_audits {
        Vec::new()
    } else {
        vec![format!(
            "{}/audits.toml holds more than an empty `[audits]`: no audit, wildcard audit, trust \
             entry or criterion stands in ORIGINS' name until a person audits (item 422 (4))",
            store(workspace)
        )]
    }
}

/// The keys each table of an `imports.lock` may hold (Q14-7, as the coordinating session reads a
/// lock before it is committed). `*` in a header stands for any text.
const LOCK_TABLES: &[(&str, &[&str])] = &[
    (
        "[[publisher.*]]",
        &["version", "when", "user-id", "user-login", "user-name"],
    ),
    ("[audits.*.audits]", &[]),
    (
        "[[audits.*.audits.*]]",
        &[
            "who",
            "criteria",
            "version",
            "delta",
            "notes",
            "aggregated-from",
        ],
    ),
];

/// What is wrong with an `aggregated-from` value, which names the upstream audits file an
/// aggregated set took an audit from. The Founder session cleared the key on 2026-12-08 under item
/// 514's terms, as cargo-vet writes it and never edited, and only as one string holding an https
/// address with no `@` anywhere, no fragment, and no query but exactly `format=TEXT` (the form
/// googlesource.com serves a file's text in).
fn aggregated_from_problem(value: &str) -> Option<&'static str> {
    let Some(address) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
        return Some("is not one string");
    };
    let Some(rest) = address.strip_prefix("https://") else {
        return Some("is not an https address");
    };
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    if host.is_empty() || !host.contains('.') {
        return Some("names no host");
    }
    if address.contains(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\')) {
        return Some("holds a space, a quote or a backslash");
    }
    if address.contains('@') {
        return Some("holds an `@`");
    }
    if address.contains('#') {
        return Some("holds a fragment");
    }
    match address.split_once('?') {
        Some((_, query)) if query != "format=TEXT" => {
            Some("holds a query other than `format=TEXT`")
        }
        _ => None,
    }
}

/// Whether `header` fits `pattern`, in which each `*` stands for one name with no dot in it.
fn fits(pattern: &str, header: &str) -> bool {
    let mut parts = pattern.split('*').peekable();
    let Some(mut rest) = parts.next().and_then(|first| header.strip_prefix(first)) else {
        return false;
    };
    let one_name = |name: &str| !name.is_empty() && !name.contains('.');
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.strip_suffix(part).is_some_and(one_name);
        }
        match rest.split_once(part) {
            Some((name, after)) if one_name(name) => rest = after,
            _ => return false,
        }
    }
    rest.is_empty()
}

/// What is wrong with a store's `imports.lock`: a table or a key Q14-7 does not allow, a set the
/// store does not import, or a comment after a value.
fn lock_problems(workspace: Workspace, lock: &str) -> Vec<String> {
    let place = format!("{}/imports.lock", store(workspace));
    let sets: Vec<&str> = imports(workspace).iter().map(|(name, _)| *name).collect();
    let mut problems = Vec::new();
    for (at, line) in lock.lines().enumerate() {
        if line.contains(" # ") {
            problems.push(format!("{place} line {}: a comment after a value", at + 1));
        }
    }
    for (header, keys) in tables(lock) {
        if header.is_empty() {
            if !keys.is_empty() {
                problems.push(format!("{place} sets keys outside any table"));
            }
            continue;
        }
        let Some((_, allowed)) = LOCK_TABLES
            .iter()
            .find(|(pattern, _)| fits(pattern, &header))
        else {
            problems.push(format!(
                "{place} holds a table Q14-7 does not allow: {header}"
            ));
            continue;
        };
        if let Some(set) = header
            .strip_prefix("[audits.")
            .or_else(|| header.strip_prefix("[[audits."))
            .and_then(|r| r.split('.').next())
            && !sets.contains(&set)
        {
            problems.push(format!(
                "{place} holds audits of `{set}`, which the store does not import"
            ));
        }
        for (key, value) in &keys {
            if !allowed.contains(&key.as_str()) {
                problems.push(format!(
                    "{place}: `{header}` holds `{key}`, which Q14-7 does not allow"
                ));
            } else if key == "aggregated-from"
                && let Some(why) = aggregated_from_problem(value)
            {
                problems.push(format!("{place}: `{header}`'s `aggregated-from` {why}"));
            }
        }
    }
    problems
}

/// What `check` can hold without cargo-vet, read from the tree.
#[derive(Clone)]
struct Tree {
    /// Each workspace's lock and store files.
    stores: Vec<(Workspace, String, [String; 3])>,
    /// Every tracked file under `supply-chain/`, by its path and its text.
    store_folder: Vec<(String, String)>,
    installer: String,
    ci: String,
    advisories: String,
    provenance: String,
    notice: String,
    member: String,
    published: String,
}

impl Tree {
    fn read(root: &Path) -> Result<Self> {
        let at = |name: &str| read(&root.join(name));
        let mut stores = Vec::new();
        for workspace in Workspace::ALL {
            let dir = store(workspace);
            stores.push((
                workspace,
                at(workspace.lock())?,
                [
                    at(&format!("{dir}/config.toml"))?,
                    at(&format!("{dir}/audits.toml"))?,
                    at(&format!("{dir}/imports.lock"))?,
                ],
            ));
        }
        let mut store_folder = Vec::new();
        for file in scratch::listed(root, "vet-gate")? {
            let name = file.to_string_lossy().replace('\\', "/");
            if name.starts_with(&format!("{STORES}/")) {
                store_folder.push((name.clone(), at(&name)?));
            }
        }
        Ok(Self {
            stores,
            store_folder,
            installer: at(INSTALLER)?,
            ci: at(CI)?,
            advisories: at(ADVISORIES)?,
            provenance: at(PROVENANCE)?,
            notice: at(NOTICE)?,
            member: at(MEMBER)?,
            published: at(identifiers::PUBLISHED)?,
        })
    }
}

/// The job in `ci.yml`, from its name to the step after its check (as 212's `job_problems`).
const CI_JOB: &str = "\n  audits:\n    name: audits (cargo-vet)\n    needs: changes\n    if: ${{ needs.changes.outputs.documents != 'true' }}\n";
const CI_CHECK: &str = "      - name: Check that every crate is vetted by an imported audit or an exemption, and that each control is caught\n        run: cargo --locked xtask vet\n";
/// The day's proposal, in `advisories.yml`: never on a pull request.
const PROPOSE_JOB: &str = "\n  audit-proposals:\n    name: audits proposed (cargo-vet)\n    if: ${{ github.event_name != 'pull_request' }}\n";
const PROPOSE_CHECK: &str = "      - name: Regenerate each store from the imports as they stand today, in a copy, and report\n        run: cargo --locked xtask vet --propose\n";
const JOB_SETUP: &str = "    runs-on: ubuntu-24.04\n    timeout-minutes: 30\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n        with:\n          persist-credentials: false\n      - name: Install the pinned Rust toolchain\n        run: bash .github/ci/install-rust.sh\n      - name: Install the pinned cargo-vet\n        run: bash .github/ci/install-cargo-vet.sh\n";
const JOB_NEXT: &str = "      - name: The report\n";

/// What in the tree would leave a lock without its store, a store with something in ORIGINS' name
/// or an import not ruled, a reviewer's name where it may not stand, or CI with another cargo-vet
/// than the one that was read.
fn problems(tree: &Tree) -> Vec<String> {
    let mut problems = Vec::new();
    for (workspace, lock, [config, audits, imports_lock]) in &tree.stores {
        problems.extend(config_problems(*workspace, config, lock, imports_lock));
        problems.extend(audits_problems(*workspace, audits));
        problems.extend(lock_problems(*workspace, imports_lock));
    }
    let known: BTreeSet<String> = Workspace::ALL
        .iter()
        .flat_map(|w| {
            STORE_FILES
                .iter()
                .map(move |file| format!("{}/{file}", store(*w)))
        })
        .chain([NOTICE.to_string(), identifiers::LIST.to_string()])
        .collect();
    for (name, _) in &tree.store_folder {
        if !known.contains(name) {
            problems.push(format!(
                "{name} is in {STORES}/ and is no store's file, the notice or the list"
            ));
        }
    }
    // Owner item 514, Q14-6: the list, and every file of the folder judged by it.
    match tree
        .store_folder
        .iter()
        .find(|(name, _)| name == identifiers::LIST)
    {
        None => problems.push(format!("{} is not in the tree", identifiers::LIST)),
        Some((_, text)) => {
            let list = identifiers::list_problems(text);
            if list.is_empty() {
                let entries = identifiers::read_list(text).unwrap_or_default();
                for (name, text) in &tree.store_folder {
                    for line in identifiers::scan(name, text, &entries).refused {
                        problems.push(format!(
                            "{name} line {line} holds an e-mail address the list does not except \
                             (owner item 514)"
                        ));
                    }
                }
                match identifiers::published(&tree.published, &entries) {
                    Err(e) => problems.push(e),
                    Ok(paths) => problems.extend(paths.into_iter().map(|path| {
                        format!(
                            "{} publishes {path}, whose reviewers' fields may stand only in the \
                             repository (R5)",
                            identifiers::PUBLISHED
                        )
                    })),
                }
            } else {
                problems.extend(list);
            }
        }
    }
    // R1: the notice names exactly the imported sets, each with its address.
    let named: BTreeSet<&str> = tree
        .notice
        .lines()
        .filter_map(|line| {
            line.strip_prefix("| `")?
                .split_once('`')
                .map(|(name, _)| name)
        })
        .collect();
    let sets: BTreeSet<&str> = IMPORTS.iter().map(|(name, _)| *name).collect();
    if named != sets {
        problems.push(format!(
            "{NOTICE}'s table does not name exactly the imported sets: {sets:?}"
        ));
    }
    for (name, url) in IMPORTS {
        if !tree.notice.contains(url) {
            problems.push(format!("{NOTICE} does not give {name}'s address"));
        }
    }
    for (what, line) in [
        ("version", format!("\nversion={VERSION}\n")),
        ("digest", format!("\ndigest={DIGEST}\n")),
    ] {
        if tree.installer.matches(&line).count() != 1 {
            problems.push(format!(
                "{INSTALLER} does not install vet.rs's {what}, `{}`",
                line.trim()
            ));
        }
    }
    for needed in [format!("cargo-vet {VERSION}"), DIGEST.to_string()] {
        if !tree.provenance.contains(&needed) {
            problems.push(format!("{PROVENANCE} does not record `{needed}`"));
        }
    }
    let installer_lines = super::INSTALLER_LINES
        .iter()
        .map(|(lines, what)| (lines.replace("cargo-deny", "cargo-vet"), *what));
    for (lines, what) in installer_lines {
        if tree.installer.matches(&lines).count() != 1 {
            problems.push(format!("{INSTALLER} no longer holds, once, {what}"));
        }
    }
    // The controls planted in the tree: KV3's line, and KV5's import.
    if tree.member.matches(MEMBER_LINE).count() != 1 {
        problems.push(format!(
            "control KV3: its text is not once in {MEMBER}: {MEMBER_LINE:?}"
        ));
    }
    let fuzz = tree
        .stores
        .iter()
        .find(|(workspace, ..)| *workspace == Workspace::Fuzz);
    if fuzz.is_none_or(|(_, _, [config, ..])| removed(config, "[imports.zcash]").1 != 1) {
        problems.push("control KV5: the fuzzers' store does not import `zcash` once".into());
    }
    for (name, workflow, job, check) in [
        (CI, &tree.ci, CI_JOB, CI_CHECK),
        (ADVISORIES, &tree.advisories, PROPOSE_JOB, PROPOSE_CHECK),
    ] {
        let first = format!("{job}{JOB_SETUP}{check}{JOB_NEXT}");
        if workflow.matches(&first).count() != 1 {
            problems.push(format!(
                "{name}'s job for cargo-vet no longer holds, once and in one piece, its name, its \
                 set-up, its check and the step after it, as vet.rs has them"
            ));
        }
    }
    problems
}

/// `cargo xtask vet-gate`, part of `check`.
pub(crate) fn gate() -> Result {
    let tree = Tree::read(&repo_root())?;
    let problems = problems(&tree);
    if !problems.is_empty() {
        return Err(format!(
            "vet gate (owner items 422 and 514; TASKS item 214):\n  {}",
            problems.join("\n  ")
        ));
    }
    println!(
        "xtask: vet gate (TASKS item 214): each of the {} lock files has its store, which imports \
         the ruled sets and holds nothing in ORIGINS' name; reviewers' fields stand only where \
         {} allows; CI installs cargo-vet {VERSION} and runs the check",
        tree.stores.len(),
        identifiers::LIST
    );
    Ok(())
}

#[cfg(test)]
mod tests;
