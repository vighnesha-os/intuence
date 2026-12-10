//! `cargo xtask deny`: cargo-deny over every lock file in the tree, and its negative controls
//! (owner item 421; CLAUDE.md §4, §5 and §60; TASKS item 212).
//!
//! - **What is checked.** Three workspaces, each with its own lock ([`Workspace`]): the
//!   repository's, the fuzzers', and Loom's, which `loom.rs` writes as `cargo xtask loom` does.
//!   One policy, `deny.toml`, holds for all of them.
//!   - `cargo xtask deny` checks licences, sources and bans. CI's job `supply-chain` runs it.
//!   - `cargo xtask deny --advisories` checks the RustSec advisories, and the licences again for
//!     the reason below. `.github/workflows/advisories.yml` runs it each day.
//! - **On CI alone** ([`guard`]): cargo-deny is never installed on the development Mac (item 421
//!   (1)), so both commands refuse outside GitHub Actions. [`gate`], which `check` runs, starts no
//!   program but Git.
//! - **The judge reads cargo-deny's JSON lines and never its exit code** (the coordinating
//!   session's ruling of 2026-12-01). Before 0.22.1 the exit code could differ with the output's
//!   format (cargo-deny's issue #928), and this is 0.21.0. A diagnostic of severity `error` fails
//!   the run. That alone would pass a run that stopped before it checked anything, since such a
//!   run prints one `ERROR` log line and no diagnostic. So [`read_report`] also refuses:
//!   - a line it cannot read, or a log line of level `ERROR`;
//!   - a run without exactly one summary, which names exactly the checks that were asked for and
//!     counts the errors that were printed.
//!
//!   And [`unread`] asks for each package of the lock by name and version: the licence check
//!   reports every crate it read, so a crate that a setting kept out of the graph is seen. This is
//!   why the advisory run checks licences too: one run builds one graph for all its checks.
//! - **The negative controls** ([`CONTROLS`]). Each is one planted fault, in a copy of the tree or
//!   of the policy, never in the tree. It counts as caught only when the run finished and an error
//!   with the expected code names the expected crate. A control that is not caught fails the run.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::json::Json;
use crate::{Result, cargo, locked_packages, loom, repo_root, scratch, target_dir};

/// The release `.github/ci/install-cargo-deny.sh` installs. The newest that was at least 14 days
/// old when this was built (the ruling of 2026-12-01).
pub(crate) const VERSION: &str = "0.21.0";
/// The SHA-256 of that release's crate, which the installer checks.
pub(crate) const DIGEST: &str = "1f157ad008ab03dc465a9c255fa4caff59f3d7f86f005cb34f401142d1b269b5";

/// The policy, at the top of the tree.
const POLICY: &str = "deny.toml";
const INSTALLER: &str = ".github/ci/install-cargo-deny.sh";
const CI: &str = ".github/workflows/ci.yml";
const ADVISORIES: &str = ".github/workflows/advisories.yml";
const PROVENANCE: &str = "docs/engineering/SOURCE_PROVENANCE.md";

/// Where this run's reports go, under the target directory. CI keeps them.
const REPORTS: &str = "xtask/deny";
/// Where the copies are made, under the target directory.
const SCRATCH: &str = "deny-scratch";

// ------------------------------------------------------------------ what is checked

/// A workspace with a lock of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Workspace {
    /// The repository's. Its lock holds no third-party crate (`check`'s dependency check).
    Repository,
    /// The fuzzers', `tests/fuzz` (TASKS item 144).
    Fuzz,
    /// Loom's scratch workspace, written by `loom.rs`.
    Loom,
}

impl Workspace {
    const ALL: [Self; 3] = [Self::Repository, Self::Fuzz, Self::Loom];

    const fn name(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Fuzz => "fuzz",
            Self::Loom => "loom",
        }
    }

    /// Its lock file, as it is committed.
    const fn lock(self) -> &'static str {
        match self {
            Self::Repository => "Cargo.lock",
            Self::Fuzz => "tests/fuzz/Cargo.lock",
            Self::Loom => "developer-tools/xtask/src/loom.lock",
        }
    }

    /// Its directory, from the top of the tree it is in: the repository, a copy of it, or the
    /// workspace `loom.rs` writes.
    const fn directory(self) -> &'static str {
        match self {
            Self::Repository | Self::Loom => "",
            Self::Fuzz => "tests/fuzz",
        }
    }
}

/// One of cargo-deny's checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Advisories,
    Bans,
    Licences,
    Sources,
}

impl Check {
    /// cargo-deny's name for it, on its command line and in its summary.
    const fn name(self) -> &'static str {
        match self {
            Self::Advisories => "advisories",
            Self::Bans => "bans",
            Self::Licences => "licenses",
            Self::Sources => "sources",
        }
    }
}

/// What each pull request's run checks.
const POLICY_CHECKS: &[Check] = &[Check::Bans, Check::Licences, Check::Sources];
/// What each day's run checks.
const ADVISORY_CHECKS: &[Check] = &[Check::Advisories, Check::Licences];

/// The packages a lock holds and cargo-deny's graph does not, each in the workspace it is in and as
/// `name version`. Only a weak feature of another crate names them (`memchr?/std`): Cargo locks
/// what such a feature could turn on, and builds it only if something else does, which nothing
/// here does (`cargo tree` for both hosts, 2026-12-03). cargo-deny leaves them out of every check,
/// their licences and advisories too. The run fails when this is not exactly what was left out.
const NEVER_BUILT: &[(Workspace, &str)] = &[
    (Workspace::Loom, "aho-corasick 1.1.5"),
    (Workspace::Loom, "memchr 2.8.3"),
    (Workspace::Loom, "valuable 0.1.1"),
];

// ------------------------------------------------------------------ the negative controls

/// What a control changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plant {
    /// `from`, which occurs once in `file`, becomes `to`, in a copy of the workspace's tree. With
    /// `relock`, the copy's lock is then brought up to date, since the change adds a crate.
    Tree {
        file: &'static str,
        from: &'static str,
        to: &'static str,
        relock: bool,
    },
    /// `from`, which occurs once in `deny.toml`, becomes `to`, in a copy of the policy.
    Policy {
        from: &'static str,
        to: &'static str,
    },
}

/// One planted fault, and the error that must name it.
#[derive(Clone, Copy, Debug)]
struct Control {
    name: &'static str,
    what: &'static str,
    workspace: Workspace,
    plant: Plant,
    check: Check,
    /// cargo-deny's code for the error.
    code: &'static str,
    /// The crate the error must be about, as `name version`.
    krate: &'static str,
    /// The advisory it must name, for an advisory.
    advisory: Option<&'static str>,
}

/// In a planted manifest, stands for the address of the Git repository K3 makes.
const GIT: &str = "{the planted repository}";

/// Loom's one named crate, as `loom.rs` adds it to the scratch copy's manifest.
const LOOM_LINE: &str = "loom = \"=0.7.2\"\n";
/// A manifest of the repository's workspace with one dependency, where K3 and K4 add another.
const MEMBER: &str = "developer-tools/vnbf-sign/Cargo.toml";
const MEMBER_LINE: &str = "intuence-crypto.workspace = true\n";

/// The controls, K1 to K6 (TASKS item 212's contract). Each workspace has at least one, and each
/// check, so a lock that is not read or a check that does not run leaves one uncaught. K2's is the
/// place where a default of cargo-deny's would leave a hole: it skips the licences of
/// dev-dependencies, and every crate Loom brings is one.
const CONTROLS: &[Control] = &[
    Control {
        name: "K1",
        what: "a licence outside the list, on the fuzz harness",
        workspace: Workspace::Fuzz,
        plant: Plant::Tree {
            file: "tests/fuzz/harness/Cargo.toml",
            from: "license = \"MIT OR Apache-2.0\"\n",
            to: "license = \"GPL-3.0-only\"\n",
            relock: false,
        },
        check: Check::Licences,
        code: "rejected",
        krate: "intuence-fuzz-harness 0.0.0",
        advisory: None,
    },
    Control {
        name: "K2",
        what: "MIT left out of the list: Loom's own licence, and Loom is a dev-dependency",
        workspace: Workspace::Loom,
        plant: Plant::Policy {
            from: "allow = [\"MIT\", \"Apache-2.0\"]\n",
            to: "allow = [\"Apache-2.0\"]\n",
        },
        check: Check::Licences,
        code: "rejected",
        krate: "loom 0.7.2",
        advisory: None,
    },
    Control {
        name: "K3",
        what: "a crate from a Git repository, added to a workspace member",
        workspace: Workspace::Repository,
        plant: Plant::Tree {
            file: MEMBER,
            from: MEMBER_LINE,
            to: "intuence-crypto.workspace = true\nplanted-git-source = { git = \"{the planted repository}\" }\n",
            relock: true,
        },
        check: Check::Sources,
        code: "source-not-allowed",
        krate: "planted-git-source 0.0.0",
        advisory: None,
    },
    Control {
        name: "K4",
        what: "a fuzzing crate, added to a workspace member",
        workspace: Workspace::Repository,
        plant: Plant::Tree {
            file: MEMBER,
            from: MEMBER_LINE,
            to: "intuence-crypto.workspace = true\narbitrary = \"=1.5.0\"\n",
            relock: true,
        },
        check: Check::Bans,
        code: "banned",
        krate: "arbitrary 1.5.0",
        advisory: None,
    },
    Control {
        name: "K5",
        what: "libfuzzer-sys left out of the crates that may have a build script",
        workspace: Workspace::Fuzz,
        plant: Plant::Policy {
            from: "    \"libfuzzer-sys@0.4.13\",\n",
            to: "",
        },
        check: Check::Bans,
        code: "build-script-not-allowed",
        krate: "libfuzzer-sys 0.4.13",
        advisory: None,
    },
    Control {
        name: "K6",
        what: "a crate with a known vulnerability, added to Loom's dev-dependencies",
        workspace: Workspace::Loom,
        plant: Plant::Tree {
            file: "framekernel/frame/sync/Cargo.toml",
            from: LOOM_LINE,
            // Of the 0.6 series, since the lock already holds a 1.x. It is never built.
            to: "loom = \"=0.7.2\"\nsmallvec = \"=0.6.13\"\n",
            relock: true,
        },
        check: Check::Advisories,
        code: "vulnerability",
        krate: "smallvec 0.6.13",
        advisory: Some("RUSTSEC-2021-0003"),
    },
];

/// `text` with `from`, which must occur exactly once, replaced by `to`.
fn planted(text: &str, from: &str, to: &str, who: &str) -> Result<String> {
    match text.matches(from).count() {
        1 => Ok(text.replacen(from, to, 1)),
        n => Err(format!(
            "deny: {who}: its text occurs {n} times, not once: {from:?}; bring the control up to \
             date"
        )),
    }
}

// ------------------------------------------------------------------ cargo-deny's report

/// A diagnostic of cargo-deny's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    code: String,
    message: String,
    /// The crates it is about, each as `name version`.
    krates: Vec<String>,
    advisory: Option<String>,
}

impl Finding {
    fn shown(&self) -> String {
        let mut line = self.code.clone();
        if let Some(id) = &self.advisory {
            let _ = write!(line, " {id}");
        }
        if !self.krates.is_empty() {
            let _ = write!(line, " ({})", self.krates.join(", "));
        }
        let _ = write!(line, ": {}", self.message);
        line
    }
}

/// What a finished run reported.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    errors: Vec<Finding>,
    warnings: Vec<Finding>,
    /// Every crate whose licence was read and accepted, as `name version`.
    accepted: BTreeSet<String>,
}

/// The diagnostic in `fields`.
fn finding(fields: &Json) -> std::result::Result<Finding, String> {
    let text = |key: &str| fields.get(key).and_then(Json::as_str).map(str::to_string);
    let mut krates = Vec::new();
    for graph in fields
        .get("graphs")
        .and_then(Json::as_array)
        .unwrap_or_default()
    {
        // A graph rooted on a crate's feature names the crate inside `Feature`, without a
        // version. No check here reports one.
        let Some(krate) = graph.get("Krate") else {
            continue;
        };
        let part = |key: &str| {
            krate
                .get(key)
                .and_then(Json::as_str)
                .ok_or_else(|| format!("a crate without a {key}"))
        };
        krates.push(format!("{} {}", part("name")?, part("version")?));
    }
    Ok(Finding {
        code: text("code").unwrap_or_default(),
        message: text("message").ok_or("a diagnostic without a message")?,
        krates,
        advisory: fields
            .get("advisory")
            .and_then(|advisory| advisory.get("id"))
            .and_then(Json::as_str)
            .map(str::to_string),
    })
}

/// Reads cargo-deny's `--format json` output from a run that was asked for `checks`. An error
/// means that the run shows nothing: it did not finish, or it said something this cannot read.
pub(crate) fn read_report(output: &str, checks: &[Check]) -> std::result::Result<Report, String> {
    let mut report = Report::default();
    let mut summaries = Vec::new();
    // `bug`, codespan's highest severity, fails the run as an error does. cargo-deny's summary
    // does not count it.
    let mut counted = 0u64;
    let mut failures = Vec::new();
    for (at, line) in output.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let refused = |why: String| format!("line {}: {why}: {line}", at + 1);
        let value = Json::parse(line).map_err(|e| refused(format!("not JSON ({e})")))?;
        let fields = value
            .get("fields")
            .ok_or_else(|| refused("no fields".into()))?;
        match value.get("type").and_then(Json::as_str) {
            Some("log") => {
                if fields.get("level").and_then(Json::as_str) == Some("ERROR") {
                    let message = fields.get("message").and_then(Json::as_str);
                    failures.push(message.unwrap_or("an error without a message").to_string());
                }
            }
            Some("diagnostic") => {
                let found = finding(fields).map_err(refused)?;
                match fields.get("severity").and_then(Json::as_str) {
                    Some("error") => {
                        counted += 1;
                        report.errors.push(found);
                    }
                    Some("bug") => report.errors.push(found),
                    Some("warning") => report.warnings.push(found),
                    Some("note" | "help") => {
                        if found.code == "accepted" {
                            report.accepted.extend(found.krates);
                        }
                    }
                    other => return Err(refused(format!("severity {other:?}"))),
                }
            }
            Some("summary") => summaries.push(fields.clone()),
            other => return Err(refused(format!("a line of type {other:?}"))),
        }
    }
    if !failures.is_empty() {
        // A diagnostic before it may say why: for a mistake in the policy, only the diagnostic
        // names the key.
        failures.extend(report.errors.iter().map(Finding::shown));
        return Err(format!("cargo-deny reported: {}", failures.join("; ")));
    }
    let [Json::Object(members)] = summaries.as_slice() else {
        return Err(format!(
            "the run printed {} summaries, not one: it did not finish its checks",
            summaries.len()
        ));
    };
    let mut ran: Vec<&str> = members.iter().map(|(name, _)| name.as_str()).collect();
    ran.sort_unstable();
    let mut asked: Vec<&str> = checks.iter().map(|check| check.name()).collect();
    asked.sort_unstable();
    if ran != asked {
        return Err(format!(
            "the run checked {ran:?}, and was asked for {asked:?}"
        ));
    }
    let mut summed = 0u64;
    for (name, stats) in members {
        summed += stats
            .get("errors")
            .and_then(Json::as_u64)
            .ok_or_else(|| format!("the summary gives no count of errors for {name}"))?;
    }
    if summed != counted {
        return Err(format!(
            "the summary counts {summed} errors, and {counted} were printed"
        ));
    }
    Ok(report)
}

/// The packages of `lock` whose licence `report` does not say was read and accepted. A package
/// that an error names is left to the error.
pub(crate) fn unread(lock: &str, report: &Report) -> Vec<String> {
    locked_packages(lock)
        .into_iter()
        .map(|package| format!("{} {}", package.name, package.version))
        .filter(|package| {
            !report.accepted.contains(package)
                && !report
                    .errors
                    .iter()
                    .any(|error| error.krates.contains(package))
        })
        .collect()
}

/// What is wrong with `unread`, the packages of `workspace`'s lock that were not read: it must be
/// what [`NEVER_BUILT`] lists for it, no more and no less.
fn left_out(workspace: Workspace, unread: &[String]) -> Vec<String> {
    let listed: Vec<&str> = NEVER_BUILT
        .iter()
        .filter(|(place, _)| *place == workspace)
        .map(|(_, package)| *package)
        .collect();
    let mut problems: Vec<String> = unread
        .iter()
        .filter(|package| !listed.contains(&package.as_str()))
        .map(|package| format!("{package} is in the lock, and its licence was not read"))
        .collect();
    problems.extend(
        listed
            .iter()
            .filter(|package| !unread.iter().any(|u| u == *package))
            .map(|package| {
                format!("{package} was read, and supply_chain.rs's NEVER_BUILT still lists it")
            }),
    );
    problems
}

/// Why `control` is not caught by what its run printed, or `None` if it is.
fn missed(control: &Control, report: &std::result::Result<Report, String>) -> Option<String> {
    let report = match report {
        Ok(report) => report,
        Err(e) => return Some(format!("its run shows nothing: {e}")),
    };
    let caught = report.errors.iter().any(|error| {
        error.code == control.code
            && error.krates.iter().any(|krate| krate == control.krate)
            && control
                .advisory
                .is_none_or(|id| error.advisory.as_deref() == Some(id))
    });
    (!caught).then(|| {
        let seen: Vec<String> = report.errors.iter().map(Finding::shown).collect();
        format!(
            "no `{}` error names {}{}; the errors were: {}",
            control.code,
            control.krate,
            control
                .advisory
                .map(|id| format!(" with {id}"))
                .unwrap_or_default(),
            if seen.is_empty() {
                "none".to_string()
            } else {
                seen.join("; ")
            }
        )
    })
}

/// The entries of `policy`'s `ignore` list, one a line.
///
/// This reads the one form the policy is written in, and refuses every other, since an entry it did
/// not see would never end: one line that says `ignore`, which is `ignore = []` or opens a list with
/// one entry on each line up to the line `]`.
fn ignored(policy: &str) -> Result<Vec<&str>> {
    let form = || {
        Err(format!(
            "{POLICY} must say `ignore` once, as `ignore = []` or as `ignore = [`, then one \
             `{{ ... }},` on each line and then `]`: in any other form an entry's last day is not read"
        ))
    };
    let mut entries = Vec::new();
    let mut found = 0;
    let mut lines = policy.lines();
    while let Some(line) = lines.next() {
        if line.trim_start().starts_with('#') || !line.contains("ignore") {
            continue;
        }
        found += 1;
        match line {
            "ignore = []" => {}
            "ignore = [" => loop {
                let Some(entry) = lines.next() else {
                    return form();
                };
                if entry == "]" {
                    break;
                }
                let entry = entry.trim();
                let one = entry.starts_with('{')
                    && entry.ends_with("},")
                    && entry.matches(['{', '}']).count() == 2;
                if !one {
                    return form();
                }
                entries.push(entry);
            },
            _ => return form(),
        }
    }
    if found == 1 { Ok(entries) } else { form() }
}

/// Which entries of `policy`'s `ignore` list no longer hold on the day `today`, or name no last day.
/// Days are written `YYYY-MM-DD`, so their texts compare as days. The check is the daily run's and
/// not `check`'s, so that no commit fails by the calendar (TASKS item 254). That the list has the
/// form this reads is the gate's as well.
fn ignored_too_long(policy: &str, today: &str) -> Vec<String> {
    let entries = match ignored(policy) {
        Ok(entries) => entries,
        Err(e) => return vec![e],
    };
    let is_day = |day: &str| {
        day.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
    };
    entries
        .into_iter()
        .filter_map(|entry| {
            let last = entry
                .rsplit_once("until ")
                .and_then(|(_, day)| day.get(..10))
                .filter(|day| is_day(day));
            match last {
                Some(day) if today <= day => None,
                Some(day) => Some(format!("the last day of this entry was {day}: {entry}")),
                None => Some(format!("no `until YYYY-MM-DD` in {entry}")),
            }
        })
        .collect()
}

// ------------------------------------------------------------------ running it

/// Refuses outside GitHub Actions. It guards against a mistake and is no security boundary:
/// anyone can set the variable.
fn guard(actions: Option<&str>) -> Result {
    if actions == Some("true") {
        Ok(())
    } else {
        Err(
            "deny: cargo-deny runs on CI alone and is never installed on the development Mac \
             (owner item 421): the job `supply-chain` of .github/workflows/ci.yml runs `cargo \
             xtask deny`, and .github/workflows/advisories.yml runs it with `--advisories`"
                .into(),
        )
    }
}

/// cargo-deny's arguments, after `cargo`.
fn arguments(manifest: &Path, policy: &Path, checks: &[Check]) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "deny",
        "--format",
        "json",
        "--color",
        "never",
        // Notes too: `accepted`, below, is what `unread` needs for each crate.
        "--log-level",
        "info",
        // Every member is a root of the graph, not only the package beside the manifest.
        "--workspace",
        "--locked",
        "--manifest-path",
    ]
    .map(OsString::from)
    .into();
    args.push(manifest.into());
    args.push("--config".into());
    args.push(policy.into());
    args.push("check".into());
    // cargo-deny reports an accepted licence at its lowest severity, `help`, which `info` leaves
    // out. This makes it a note.
    args.push("--allow=accepted".into());
    if checks.contains(&Check::Advisories) {
        // A crate whose entry in the registry's index cannot be read has not been checked for a
        // yank. cargo-deny only warns.
        args.push("--deny=index-failure".into());
    }
    args.extend(checks.iter().map(|check| check.name().into()));
    args
}

/// Runs cargo-deny and returns what it printed, kept as `label`'s file among the reports too.
fn cargo_deny(
    manifest: &Path,
    policy: &Path,
    checks: &[Check],
    reports: &Path,
    label: &str,
) -> Result<String> {
    let output = cargo()
        .args(arguments(manifest, policy, checks))
        .output()
        .map_err(|e| format!("deny: cannot start cargo: {e}"))?;
    let printed = String::from_utf8(output.stderr)
        .map_err(|e| format!("deny: {label}: cargo-deny printed no UTF-8: {e}"))?;
    let path = reports.join(format!("{label}.jsonl"));
    fs::write(&path, &printed).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(printed)
}

/// Runs `command`, and fails with what it printed unless it succeeds.
fn succeed(command: &mut Command, what: &str) -> Result<String> {
    let output = command.output().map_err(|e| format!("deny: {what}: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "deny: {what}: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// K3's crate, in a Git repository of its own made at `dir`, and that repository's address. No
/// network is used.
fn planted_repository(dir: &Path) -> Result<String> {
    let write = |name: &str, text: &str| {
        let path = dir.join(name);
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::create_dir_all(dir.join("src")).map_err(|e| format!("{}: {e}", dir.display()))?;
    write(
        "Cargo.toml",
        "[package]\nname = \"planted-git-source\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[workspace]\n",
    )?;
    write("src/lib.rs", "")?;
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(dir).args(args);
        succeed(&mut command, "the planted Git repository")
    };
    git(&["init", "--quiet", "--initial-branch", "main"])?;
    git(&["add", "--all"])?;
    git(&[
        "-c",
        "user.name=planted",
        "-c",
        "user.email=planted@invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "--quiet",
        "--message",
        "planted",
    ])?;
    let path = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(format!("file://{}", path.display()))
}

/// Where one run's copies and reports are.
struct Places {
    /// A copy of the repository.
    tree: PathBuf,
    /// The workspace `loom.rs` writes.
    loom: PathBuf,
    git: PathBuf,
    policy: PathBuf,
    reports: PathBuf,
}

impl Places {
    /// The top of the tree a control plants in.
    fn top(&self, workspace: Workspace) -> &Path {
        match workspace {
            Workspace::Repository | Workspace::Fuzz => &self.tree,
            Workspace::Loom => &self.loom,
        }
    }
}

/// Plants `control`, runs its check and takes the plant back.
fn run_control(
    control: &Control,
    root: &Path,
    places: &Places,
) -> Result<std::result::Result<Report, String>> {
    let top = places.top(control.workspace);
    let directory = top.join(control.workspace.directory());
    let manifest = directory.join("Cargo.toml");
    let read =
        |path: &Path| fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let write = |path: &Path, text: &str| {
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    let checks = &[control.check];
    let mut before = Vec::new();
    let mut policy = root.join(POLICY);
    match control.plant {
        Plant::Policy { from, to } => {
            let text = planted(&read(&policy)?, from, to, control.name)?;
            policy = places.policy.clone();
            write(&policy, &text)?;
        }
        Plant::Tree {
            file,
            from,
            to,
            relock,
        } => {
            let path = top.join(file);
            let lock = directory.join("Cargo.lock");
            let was = read(&path)?;
            let address = if to.contains(GIT) {
                planted_repository(&places.git)?
            } else {
                String::new()
            };
            let text = planted(&was, from, &to.replace(GIT, &address), control.name)?;
            before = vec![(path.clone(), was), (lock.clone(), read(&lock)?)];
            write(&path, &text)?;
            if relock {
                // Only the new crate, and what it needs, is added to the copy's lock.
                let mut update = cargo();
                update
                    .args(["update", "--workspace", "--manifest-path"])
                    .arg(&manifest);
                if let Err(e) = succeed(&mut update, &format!("{}: cargo update", control.name)) {
                    scratch::restore(&before)?;
                    return Err(e);
                }
            }
        }
    }
    let output = cargo_deny(&manifest, &policy, checks, &places.reports, control.name);
    scratch::restore(&before)?;
    Ok(read_report(&output?, checks))
}

/// One line of the run's report.
struct Line {
    what: String,
    passed: bool,
    detail: String,
}

impl Line {
    fn failed(what: String, detail: String) -> Self {
        Self {
            what,
            passed: false,
            detail,
        }
    }
}

/// The report as Markdown, for the job's summary page.
fn markdown(title: &str, lines: &[Line]) -> String {
    let cell = |text: &str| text.replace('|', "\\|").replace('\n', " ");
    let mut page = format!("## {title}\n\n| | What | Result |\n|---|---|---|\n");
    for line in lines {
        let _ = writeln!(
            page,
            "| {} | {} | {} |",
            if line.passed { "passed" } else { "**failed**" },
            cell(&line.what),
            cell(&line.detail)
        );
    }
    page
}

/// Checks `workspace` as it stands, its manifest under `top`.
fn check_workspace(
    workspace: Workspace,
    root: &Path,
    top: &Path,
    checks: &[Check],
    reports: &Path,
) -> Result<Line> {
    let manifest = top.join(workspace.directory()).join("Cargo.toml");
    let path = root.join(workspace.lock());
    let lock = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let printed = cargo_deny(
        &manifest,
        &root.join(POLICY),
        checks,
        reports,
        workspace.name(),
    )?;
    let names: Vec<&str> = checks.iter().map(|check| check.name()).collect();
    let what = format!(
        "{} ({}): {}",
        workspace.name(),
        workspace.lock(),
        names.join(", ")
    );
    let mut problems = Vec::new();
    let mut detail = String::new();
    match read_report(&printed, checks) {
        Err(e) => problems.push(format!("the run shows nothing: {e}")),
        Ok(report) => {
            problems.extend(report.errors.iter().map(Finding::shown));
            problems.extend(left_out(workspace, &unread(&lock, &report)));
            let _ = write!(
                detail,
                "{} of {} packages read, {} warnings",
                report.accepted.len(),
                locked_packages(&lock).len(),
                report.warnings.len()
            );
        }
    }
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

/// `cargo xtask deny`, and with `advisories` the day's run.
pub(crate) fn run(advisories: bool) -> Result {
    guard(std::env::var("GITHUB_ACTIONS").ok().as_deref())?;
    let installed = succeed(cargo().args(["deny", "--version"]), "cargo deny --version")?;
    if installed.trim() != format!("cargo-deny {VERSION}") {
        return Err(format!(
            "deny: cargo-deny {VERSION} is the version {INSTALLER} installs, and this is `{}`",
            installed.trim()
        ));
    }
    let root = repo_root();
    let scratch_dir = target_dir().join(SCRATCH);
    let reports = target_dir().join(REPORTS);
    if reports.exists() {
        fs::remove_dir_all(&reports).map_err(|e| format!("{}: {e}", reports.display()))?;
    }
    for dir in [&reports, &scratch_dir] {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let places = Places {
        tree: scratch_dir.join("tree"),
        loom: scratch_dir.join("loom"),
        git: scratch_dir.join("git"),
        policy: scratch_dir.join(POLICY),
        reports,
    };
    loom::write_workspace(&root, &places.loom)?;
    scratch::populate(&root, &places.tree, "deny")?;

    let (title, checks) = if advisories {
        ("cargo-deny: advisories", ADVISORY_CHECKS)
    } else {
        ("cargo-deny: licences, sources and bans", POLICY_CHECKS)
    };
    let mut lines = Vec::new();
    // The tree as it is. Loom's workspace has no other home than the one just written.
    for workspace in Workspace::ALL {
        let top = match workspace {
            Workspace::Repository | Workspace::Fuzz => &root,
            Workspace::Loom => &places.loom,
        };
        let checked = check_workspace(workspace, &root, top, checks, &places.reports);
        lines.push(checked.unwrap_or_else(|e| Line::failed(workspace.name().into(), e)));
    }
    if advisories {
        let today = succeed(Command::new("date").args(["-u", "+%F"]), "today's date")?;
        let policy = fs::read_to_string(root.join(POLICY)).map_err(|e| format!("{POLICY}: {e}"))?;
        let late = ignored_too_long(&policy, today.trim());
        lines.push(Line {
            what: format!("what {POLICY} ignores, on {}", today.trim()),
            passed: late.is_empty(),
            detail: late.join("; "),
        });
    }
    // Then each control of these checks. The licences are the other run's to control.
    for control in CONTROLS
        .iter()
        .filter(|control| (control.check == Check::Advisories) == advisories)
    {
        let what = format!("control {}: {}", control.name, control.what);
        let missed = match run_control(control, &root, &places) {
            Ok(report) => missed(control, &report),
            Err(e) => Some(format!("it could not be planted or run: {e}")),
        };
        lines.push(match missed {
            Some(why) => Line::failed(what, why),
            None => Line {
                what,
                passed: true,
                detail: format!("caught: `{}` names {}", control.code, control.krate),
            },
        });
    }

    let page = markdown(title, &lines);
    let path = places.reports.join("summary.md");
    fs::write(&path, &page).map_err(|e| format!("{}: {e}", path.display()))?;
    for line in &lines {
        println!(
            "xtask: deny: {}: {}: {}",
            if line.passed { "passed" } else { "FAILED" },
            line.what,
            line.detail
        );
    }
    let failed = lines.iter().filter(|line| !line.passed).count();
    if failed == 0 {
        println!("xtask: deny: all {} lines as they must be", lines.len());
        Ok(())
    } else {
        Err(format!(
            "deny: {failed} of {} lines failed; what cargo-deny printed is under {}",
            lines.len(),
            places.reports.display()
        ))
    }
}

// ------------------------------------------------------------------ the gate

/// What `check` can hold without cargo-deny, read from the tree.
struct Tree {
    /// Every lock file of Cargo's, by its path and its text.
    locks: Vec<(String, String)>,
    policy: String,
    installer: String,
    ci: String,
    advisories: String,
    provenance: String,
    /// Each planted file's text, as the copy a control plants in holds it.
    planted: Vec<(Workspace, &'static str, String)>,
    /// Every file with one of [`EXCEPTIONS`]' names.
    exceptions: Vec<String>,
}

impl Tree {
    fn read(root: &Path) -> Result<Self> {
        let read = |name: &str| {
            let path = root.join(name);
            fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        let mut locks = Vec::new();
        let mut exceptions = Vec::new();
        for file in scratch::listed(root, "deny-gate")? {
            let name = file.to_string_lossy().replace('\\', "/");
            if file
                .file_name()
                .is_some_and(|last| EXCEPTIONS.iter().any(|known| last == *known))
            {
                exceptions.push(name.clone());
            }
            if !name.ends_with(".lock") || !root.join(&file).is_file() {
                continue;
            }
            let text = read(&name)?;
            if text.lines().any(|line| line == "[[package]]") {
                locks.push((name, text));
            }
        }
        let mut planted = Vec::new();
        for control in CONTROLS {
            if let Plant::Tree { file, .. } = control.plant {
                let mut text = read(file)?;
                if control.workspace == Workspace::Loom {
                    text.push_str(loom::LOOM_DEV_DEPENDENCY);
                }
                planted.push((control.workspace, file, text));
            }
        }
        Ok(Self {
            locks,
            policy: read(POLICY)?,
            installer: read(INSTALLER)?,
            ci: read(CI)?,
            advisories: read(ADVISORIES)?,
            provenance: read(PROVENANCE)?,
            planted,
            exceptions,
        })
    }
}

/// The crates `policy` lets run code while they are built, each as `name version`.
fn build_scripts(policy: &str) -> std::result::Result<Vec<String>, String> {
    let list = policy
        .split_once("\nallow-build-scripts = [\n")
        .and_then(|(_, rest)| rest.split_once("\n]\n"))
        .map(|(list, _)| list)
        .ok_or_else(|| {
            format!("{POLICY} holds no `allow-build-scripts` list, one crate to a line")
        })?;
    list.lines()
        .map(|line| {
            line.trim()
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix("\","))
                .and_then(|entry| entry.split_once('@'))
                .map(|(name, version)| format!("{name} {version}"))
                .ok_or_else(|| {
                    format!("{POLICY}: `allow-build-scripts` holds a line that is not one `\"name@version\",`: {line}")
                })
        })
        .collect()
}

/// The names under which cargo-deny looks, beside each manifest and in every directory above it,
/// for more licences to allow, whatever policy it is given. A file of that name would widen the
/// policy without a change to `deny.toml`.
const EXCEPTIONS: &[&str] = &["deny.exceptions.toml", ".deny.exceptions.toml"];

/// The installer's lines that must stand as they are: nothing of the crate is unpacked before its
/// digest is checked, and nothing but its own lock is built.
const INSTALLER_LINES: &[(&str, &str)] = &[
    (
        "\nset -euo pipefail\n",
        "the line that stops it at the first failure",
    ),
    (
        "\ncurl -sSf --proto '=https' --tlsv1.2 --retry 3 -o \"$crate\" \\\n  \"https://static.crates.io/crates/cargo-deny/cargo-deny-$version.crate\"\necho \"$digest  $crate\" | sha256sum --check --strict\ntar -xzf \"$crate\" -C \"$work\"\n",
        "the download, the check of its digest, and then the unpacking",
    ),
    (
        "\ncargo install --locked --path \"$source\"\n",
        "the build from the crate's own lock",
    ),
];

/// The two jobs' first lines, from the name GitHub shows to the step after the check, so that
/// nothing between them can skip the check or let it fail: `if:` or `continue-on-error:`, say.
/// The job `supply-chain`'s name is also what a summary of the jobs asks for. Its one condition is
/// the merge rule's: it is skipped for a change of documents only (`merge_rule`).
const CI_JOB: &str = "\n  supply-chain:\n    name: licences, sources and bans (cargo-deny)\n    needs: changes\n    if: ${{ needs.changes.outputs.documents != 'true' }}\n";
const CI_CHECK: &str = "      - name: Check the licences, sources and bans, and that each check catches its planted fault\n        run: cargo --locked xtask deny\n";
const ADVISORIES_JOB: &str = "\njobs:\n  advisories:\n    name: advisories (cargo-deny)\n";
const ADVISORIES_CHECK: &str = "      - name: Check the advisories, and that a crate with a known one is caught\n        run: cargo --locked xtask deny --advisories\n";
/// What stands between a job's name and its check.
const JOB_SETUP: &str = "    runs-on: ubuntu-24.04\n    timeout-minutes: 30\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n        with:\n          persist-credentials: false\n      - name: Install the pinned Rust toolchain\n        run: bash .github/ci/install-rust.sh\n      - name: Install the pinned cargo-deny\n        run: bash .github/ci/install-cargo-deny.sh\n";
/// The step after the check: one that could be added to the check's own step would stand before it.
const JOB_NEXT: &str = "      - name: The report\n";

/// When `advisories.yml` runs, and what it may do.
const ADVISORIES_RUNS: &str = "\non:\n  schedule:\n    - cron: \"23 4 * * *\"\n  workflow_dispatch:\n  pull_request:\n    paths:\n      - deny.toml\n      - .github/workflows/advisories.yml\n      - .github/ci/install-cargo-deny.sh\n      - developer-tools/xtask/src/supply_chain.rs\n\npermissions:\n  contents: read\n";

/// What is wrong with the job in `workflow` that starts with `job` and runs `check`.
fn job_problems(name: &str, workflow: &str, job: &str, check: &str) -> Vec<String> {
    let first = format!("{job}{JOB_SETUP}{check}{JOB_NEXT}");
    if workflow.matches(&first).count() != 1 {
        return vec![format!(
            "{name}'s job for cargo-deny no longer holds, once and in one piece, its name, its \
             set-up, its check and the step after it, as supply_chain.rs has them"
        )];
    }
    // The rest of the job, up to the next one's comment or name. A key of the job itself is
    // indented by four spaces, and may stand after its steps.
    let rest = workflow.split_once(&first).map_or("", |(_, rest)| rest);
    rest.lines()
        .take_while(|line| line.is_empty() || line.starts_with("    "))
        .filter(|line| line.starts_with("    ") && !line.starts_with("     "))
        .map(|line| {
            format!(
                "{name}'s job for cargo-deny sets `{}` after its steps",
                line.trim()
            )
        })
        .collect()
}

/// What in the tree would leave a lock unchecked, a control without its text, or CI with another
/// cargo-deny than the one that was read.
fn problems(tree: &Tree) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, _) in &tree.locks {
        if !Workspace::ALL.iter().any(|w| w.lock() == name) {
            problems.push(format!(
                "{name} is a lock file of Cargo's that `cargo xtask deny` does not check: add its \
                 workspace to supply_chain.rs"
            ));
        }
    }
    for workspace in Workspace::ALL {
        if !tree.locks.iter().any(|(name, _)| name == workspace.lock()) {
            problems.push(format!(
                "{} is not there, or holds no package",
                workspace.lock()
            ));
        }
    }
    problems.extend(ignored(&tree.policy).err());
    match build_scripts(&tree.policy) {
        Err(e) => problems.push(e),
        Ok(listed) => {
            let locked: BTreeSet<String> = tree
                .locks
                .iter()
                .flat_map(|(_, text)| locked_packages(text))
                .map(|package| format!("{} {}", package.name, package.version))
                .collect();
            for krate in listed.iter().filter(|krate| !locked.contains(*krate)) {
                problems.push(format!(
                    "{POLICY} lets {krate} run code while it is built, and no lock holds it"
                ));
            }
        }
    }
    for control in CONTROLS {
        let (text, from, place) = match control.plant {
            Plant::Policy { from, .. } => (Some(tree.policy.as_str()), from, POLICY),
            Plant::Tree { file, from, .. } => (
                tree.planted
                    .iter()
                    .find(|(workspace, name, _)| *workspace == control.workspace && *name == file)
                    .map(|(_, _, text)| text.as_str()),
                from,
                file,
            ),
        };
        let found = text.map_or(0, |text| text.matches(from).count());
        if found != 1 {
            problems.push(format!(
                "control {}: its text occurs {found} times in {place}, not once: {from:?}",
                control.name
            ));
        }
    }
    for (what, line) in [
        ("version", format!("\nversion={VERSION}\n")),
        ("digest", format!("\ndigest={DIGEST}\n")),
    ] {
        if tree.installer.matches(&line).count() != 1 {
            problems.push(format!(
                "{INSTALLER} does not install supply_chain.rs's {what}, `{}`",
                line.trim()
            ));
        }
    }
    for needed in [format!("cargo-deny {VERSION}"), DIGEST.to_string()] {
        if !tree.provenance.contains(&needed) {
            problems.push(format!("{PROVENANCE} does not record `{needed}`"));
        }
    }
    for (lines, what) in INSTALLER_LINES {
        if tree.installer.matches(lines).count() != 1 {
            problems.push(format!("{INSTALLER} no longer holds, once, {what}"));
        }
    }
    for name in &tree.exceptions {
        problems.push(format!(
            "{name} would widen {POLICY}'s licences by its place alone: put the exception in {POLICY}"
        ));
    }
    for (workspace, package) in NEVER_BUILT {
        let locked = tree
            .locks
            .iter()
            .filter(|(name, _)| name == workspace.lock())
            .flat_map(|(_, text)| locked_packages(text))
            .any(|locked| format!("{} {}", locked.name, locked.version) == *package);
        if !locked {
            problems.push(format!(
                "supply_chain.rs's NEVER_BUILT lists {package}, and {} does not hold it",
                workspace.lock()
            ));
        }
    }
    problems.extend(job_problems(CI, &tree.ci, CI_JOB, CI_CHECK));
    problems.extend(job_problems(
        ADVISORIES,
        &tree.advisories,
        ADVISORIES_JOB,
        ADVISORIES_CHECK,
    ));
    if tree.advisories.matches(ADVISORIES_RUNS).count() != 1 {
        problems.push(format!(
            "{ADVISORIES} no longer holds, once, its triggers (each day, by hand, and a pull \
             request that changes the check itself) and its one permission, to read"
        ));
    }
    for line in tree.advisories.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        if line.ends_with(": write") || line.ends_with("write-all") {
            problems.push(format!("{ADVISORIES} grants a write permission: {line}"));
        }
        if line.contains("secrets.") || line.contains("github.token") {
            problems.push(format!(
                "{ADVISORIES} uses a secret or the job's token: {line}"
            ));
        }
        let action = line.trim_start_matches("- ").strip_prefix("uses: ");
        if action.is_some_and(|action| !crate::issues::pinned_by_commit(action)) {
            problems.push(format!(
                "{ADVISORIES} uses an action not pinned by commit: {line}"
            ));
        }
    }
    problems
}

/// `cargo xtask deny-gate`, part of `check`: every lock file in the tree is one `cargo xtask deny`
/// checks, the controls and the list of build scripts match the tree, and CI installs the version
/// that was read and runs the check.
pub(crate) fn gate() -> Result {
    let tree = Tree::read(&repo_root())?;
    let problems = problems(&tree);
    if !problems.is_empty() {
        return Err(format!(
            "deny gate (owner item 421; TASKS item 212):\n  {}",
            problems.join("\n  ")
        ));
    }
    println!(
        "xtask: deny gate (TASKS item 212): the {} lock files of Cargo's are the ones cargo-deny \
         {VERSION} checks on CI; its {} controls' texts and the crates {POLICY} lets run code \
         while they are built are in the tree; {CI} and {ADVISORIES} install that version and run \
         the checks",
        tree.locks.len(),
        CONTROLS.len()
    );
    Ok(())
}

pub(crate) mod vet;

#[cfg(test)]
mod tests;
