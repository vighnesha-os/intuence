//! `cargo xtask panic-counts`: each panic lint's findings in the kernel and the loader, outside
//! their tests (TASKS item 160, its first step; owner item 376; CLAUDE.md §13).
//!
//! The parser crates deny `unwrap`, `expect`, `panic!`, indexing and unchecked arithmetic in
//! every build but their tests. `framekernel`, `intuence-frame`, `intuence-paging` and the UEFI
//! loader do not yet, and a panic there stops the machine. `intuence-rendering`, which was part of
//! `framekernel` until TASKS item 237, denies all of them but the last. Owner item 376 turns the
//! lints on in
//! stages, the first three lints, then indexing where the count allows. This command gives the
//! counts each stage starts from, and changes nothing.
//!
//! - **What it runs.** Clippy, on each build `cargo xtask check` lints for a machine target
//!   ([`CONFIGURATIONS`]): the kernel's library and binary, with the ring-3 programs it carries
//!   built first as `check` builds them; `intuence-frame`; `intuence-paging` for both targets;
//!   `intuence-rendering`, which the kernel's library held until TASKS item 237; and the loader in
//!   its three variants. `--lib` and `--bins` only, never `--tests`, so code under
//!   `#[cfg(test)]` is not compiled and not counted. The lints of [`LINTS`] are added as warnings
//!   on Clippy's command line. Clippy then lints the workspace's packages the build depends on as
//!   well, and Cargo replays what it found in those that are already checked: a finding is
//!   counted only in the build whose package holds it.
//! - **What it counts.** A finding is a lint and the whole span Clippy marks primary: its file,
//!   where it starts and where it ends, counted once however many builds report it. The end is
//!   part of it because two findings can start at one place (`t[i][j]`'s two indexings). Inside a
//!   macro's expansion the primary span is wherever Clippy points: for a finding in the body of a
//!   `macro_rules!` macro that is the body, so all its expansions share one span and count once;
//!   for one in tokens the call passes in, it is normally those tokens at the call, outside any
//!   expansion. The report counts the findings whose primary span lies in an expansion and shows
//!   one. A file outside the repository is written as `<outside the repository>/` and its name,
//!   never by an absolute path.
//! - **What it leaves out.** Code under `cfg(test)`, and code under the bench builds' flags and
//!   the stack measurement's (TASKS items 112 and 127; only the files xtask's `bench.rs` lists
//!   may name them), which runs on real machines in those builds but is not linted by `check`
//!   either. The kernel binary's own files under `framekernel/frame/entry/` count as
//!   `framekernel`'s, since that package builds them.
//! - **What fails it.** A build that fails, a counted lint denied included: Clippy's errors are
//!   printed and the run stops. And any message but a counted lint's warning, the summary of a
//!   crate's warnings, and the one warning `cargo xtask` expects on the kernel's target
//!   (`expected_warning.rs`): the crates pass `check`'s `-D warnings`, so anything else, an
//!   unknown lint for one, means the counts would not be what they say. A failed run removes the
//!   last run's list of findings.
//! - **What it writes.** The report on standard output, and every finding, one a line, to
//!   `target/xtask/panic-counts.txt`. No file in the tree: counts go stale with every change,
//!   and each stage recounts with this command. It is no gate and no part of `check`.
//!
//! Cargo's messages are JSON; [`Json`] (`json.rs`) reads them, with no dependency.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Stdio;

use super::json::Json;
use super::{
    FRAMEWORK_PACKAGE, KERNEL_PACKAGE, KERNEL_TARGET, LOADER_PACKAGE, Result, UEFI_TARGET, cargo,
    ring3, target_dir,
};

/// Where owner item 376 takes a lint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// `clippy::unwrap_used`, `expect_used` and `panic`.
    First,
    /// `clippy::indexing_slicing`, where the count allows.
    Second,
    /// Counted only: no stage of item 376 turns it on. `arithmetic_side_effects` comes with TASKS
    /// item 22's overflow checks (CLAUDE.md §14).
    Counted,
}

impl Stage {
    fn label(self, lint: &str) -> &'static str {
        match self {
            Self::First => "stage 1",
            Self::Second => "stage 2",
            Self::Counted if lint == "clippy::arithmetic_side_effects" => {
                "counted only, with TASKS item 22"
            }
            Self::Counted => "counted only",
        }
    }
}

/// The lints counted, in the report's order.
pub(crate) const LINTS: &[(&str, Stage)] = &[
    ("clippy::unwrap_used", Stage::First),
    ("clippy::expect_used", Stage::First),
    ("clippy::panic", Stage::First),
    ("clippy::indexing_slicing", Stage::Second),
    ("clippy::arithmetic_side_effects", Stage::Counted),
    ("clippy::unreachable", Stage::Counted),
    ("clippy::todo", Stage::Counted),
    ("clippy::unimplemented", Stage::Counted),
];

const PAGING_PACKAGE: &str = "intuence-paging";
/// The 2D renderer, counted with the kernel's library until TASKS item 237 made it a crate.
const RENDERING_PACKAGE: &str = "intuence-rendering";

/// One build Clippy lints: as `cargo xtask check` lints it for its machine target.
#[derive(Debug)]
pub(crate) struct Configuration {
    pub(crate) package: &'static str,
    /// The package's directory, from the repository's root.
    pub(crate) directory: &'static str,
    pub(crate) target: &'static str,
    /// Whether the package has binaries, linted with its library.
    pub(crate) bins: bool,
    pub(crate) features: Option<&'static str>,
}

/// The crates counted, in the report's order.
pub(crate) const CRATES: &[&str] = &[
    KERNEL_PACKAGE,
    FRAMEWORK_PACKAGE,
    PAGING_PACKAGE,
    RENDERING_PACKAGE,
    LOADER_PACKAGE,
];

pub(crate) const CONFIGURATIONS: &[Configuration] = &[
    Configuration {
        package: KERNEL_PACKAGE,
        directory: "framekernel",
        target: KERNEL_TARGET,
        bins: true,
        features: None,
    },
    Configuration {
        package: FRAMEWORK_PACKAGE,
        directory: "framekernel/frame",
        target: KERNEL_TARGET,
        bins: false,
        features: None,
    },
    Configuration {
        package: PAGING_PACKAGE,
        directory: "framekernel/paging",
        target: KERNEL_TARGET,
        bins: false,
        features: None,
    },
    Configuration {
        package: PAGING_PACKAGE,
        directory: "framekernel/paging",
        target: UEFI_TARGET,
        bins: false,
        features: None,
    },
    Configuration {
        package: RENDERING_PACKAGE,
        directory: "ui/rendering",
        target: KERNEL_TARGET,
        bins: false,
        features: None,
    },
    Configuration {
        package: LOADER_PACKAGE,
        directory: "boot/uefi",
        target: UEFI_TARGET,
        bins: true,
        features: None,
    },
    Configuration {
        package: LOADER_PACKAGE,
        directory: "boot/uefi",
        target: UEFI_TARGET,
        bins: true,
        features: Some("test-trust-store"),
    },
    Configuration {
        package: LOADER_PACKAGE,
        directory: "boot/uefi",
        target: UEFI_TARGET,
        bins: true,
        features: Some("developer-mode"),
    },
];

impl Configuration {
    fn label(&self) -> String {
        match self.features {
            Some(features) => format!("{} for {} with {features}", self.package, self.target),
            None => format!("{} for {}", self.package, self.target),
        }
    }

    /// Clippy's arguments: the package, its library and binaries, the target, the features,
    /// JSON messages, then each lint of [`LINTS`] as a warning.
    pub(crate) fn arguments(&self) -> Vec<String> {
        let mut arguments: Vec<String> = ["clippy", "--package", self.package, "--lib"]
            .iter()
            .map(|a| (*a).to_string())
            .collect();
        if self.bins {
            arguments.push("--bins".into());
        }
        arguments.extend(["--target".into(), self.target.into()]);
        if let Some(features) = self.features {
            arguments.extend(["--features".into(), features.into()]);
        }
        arguments.extend(["--message-format=json".into(), "--".into()]);
        for (lint, _) in LINTS {
            arguments.extend(["-W".into(), (*lint).into()]);
        }
        arguments
    }

    /// Whether a message's `manifest_path` is this package's manifest.
    fn owns(&self, manifest: &str) -> bool {
        Path::new(manifest).ends_with(Path::new(self.directory).join("Cargo.toml"))
    }
}

/// The text of the one warning `cargo xtask` expects, on every crate compiled for the kernel's
/// target (ADR-0017 Z10): the first line of `expected_warning.rs`'s block, without its
/// `warning: `.
fn harden_sls() -> &'static str {
    let first = crate::expected_warning::BLOCK[0];
    first.strip_prefix("warning: ").unwrap_or(first)
}

/// One finding, where Clippy's primary span puts it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Finding {
    pub(crate) lint: &'static str,
    pub(crate) file: String,
    pub(crate) line: u64,
    pub(crate) column: u64,
    /// Where the span ends. Two findings can start at one place, as `t[i][j]`'s two indexings
    /// or a chain's two `unwrap()`s do, and Clippy marks each whole expression (TASKS item 160's
    /// review, R160-1).
    pub(crate) end_line: u64,
    pub(crate) end_column: u64,
    /// Whether the primary span lies in a macro's expansion.
    pub(crate) expanded: bool,
}

/// What one line of Cargo's output holds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Message {
    Finding(Finding),
    /// Not a compiler message, a crate's summary, or the expected warning.
    Ignored,
    /// Anything else: it fails the count, and says what it was.
    Unexpected(String),
}

/// Reads one line of `cargo clippy --message-format=json`'s standard output.
pub(crate) fn read(line: &str, configuration: &Configuration) -> Result<Message> {
    let value = Json::parse(line).map_err(|e| format!("a line of Cargo's output: {e}"))?;
    if value.get("reason").and_then(Json::as_str) != Some("compiler-message") {
        return Ok(Message::Ignored);
    }
    let manifest = value
        .get("manifest_path")
        .and_then(Json::as_str)
        .unwrap_or("");
    let message = value
        .get("message")
        .ok_or("a compiler message without its message")?;
    let level = message.get("level").and_then(Json::as_str).unwrap_or("");
    let text = message.get("message").and_then(Json::as_str).unwrap_or("");
    let code = message
        .get("code")
        .and_then(|c| c.get("code"))
        .and_then(Json::as_str);
    let spans = message.get("spans").and_then(Json::as_array).unwrap_or(&[]);
    let what = || {
        format!(
            "{level}: {text} (code {}, in {manifest})",
            code.unwrap_or("none")
        )
    };
    if let Some(code) = code {
        let Some(&(lint, _)) = LINTS.iter().find(|(lint, _)| *lint == code) else {
            return Ok(Message::Unexpected(what()));
        };
        // Clippy lints the workspace's packages a build depends on too, and Cargo replays what
        // it found in them: those findings belong to their own package's configuration, or to
        // no crate counted here.
        if !configuration.owns(manifest) {
            return Ok(if level == "warning" {
                Message::Ignored
            } else {
                Message::Unexpected(what())
            });
        }
        if level != "warning" {
            return Ok(Message::Unexpected(what()));
        }
        let Some(primary) = spans
            .iter()
            .find(|span| span.get("is_primary").and_then(Json::as_bool) == Some(true))
        else {
            return Ok(Message::Unexpected(format!(
                "{} with no primary span",
                what()
            )));
        };
        let file = primary.get("file_name").and_then(Json::as_str);
        let line = primary.get("line_start").and_then(Json::as_u64);
        let column = primary.get("column_start").and_then(Json::as_u64);
        let end_line = primary.get("line_end").and_then(Json::as_u64);
        let end_column = primary.get("column_end").and_then(Json::as_u64);
        let (Some(file), Some(line), Some(column), Some(end_line), Some(end_column)) =
            (file, line, column, end_line, end_column)
        else {
            return Ok(Message::Unexpected(format!(
                "{} with an incomplete span",
                what()
            )));
        };
        let expanded = !matches!(primary.get("expansion"), None | Some(Json::Null));
        return Ok(Message::Finding(Finding {
            lint,
            file: place(file),
            line,
            column,
            end_line,
            end_column,
            expanded,
        }));
    }
    if level == "warning" && configuration.target == KERNEL_TARGET && text == harden_sls() {
        return Ok(Message::Ignored);
    }
    if level == "warning" && spans.is_empty() && is_summary(text) {
        return Ok(Message::Ignored);
    }
    Ok(Message::Unexpected(what()))
}

/// A finding's file as the report writes it: rustc names the workspace's files from its root,
/// and anything else, a file under `target/` that the kernel includes or the standard library's
/// source, by an absolute path. The report is recorded in a public repository, so such a path
/// is written from the repository's root if it lies inside it, and otherwise as `<outside the
/// repository>/` and its file name, never with a home folder (TASKS item 160's review, R160-6).
pub(crate) fn place(file: &str) -> String {
    let path = Path::new(file);
    if !path.is_absolute() {
        return file.to_string();
    }
    if let Ok(inside) = path.strip_prefix(crate::repo_root()) {
        return inside.display().to_string();
    }
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    format!("<outside the repository>/{name}")
}

/// Whether `text` is a crate's summary of its warnings: `1 warning emitted`, `N warnings
/// emitted`, either followed by ` (M duplicates)` or ` (1 duplicate)`.
fn is_summary(text: &str) -> bool {
    let Some((count, rest)) = text.split_once(' ') else {
        return false;
    };
    if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let rest = rest
        .strip_prefix("warnings emitted")
        .or_else(|| rest.strip_prefix("warning emitted"));
    match rest {
        Some("") => true,
        Some(tail) => tail
            .strip_prefix(" (")
            .and_then(|t| {
                t.strip_suffix(" duplicates)")
                    .or_else(|| t.strip_suffix(" duplicate)"))
            })
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
        None => false,
    }
}

/// Every finding of every configuration: for each crate, each finding and the configurations
/// (by their index in [`CONFIGURATIONS`]) that reported it.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    pub(crate) findings: BTreeMap<&'static str, BTreeMap<Finding, BTreeSet<usize>>>,
}

impl Counts {
    pub(crate) fn add(&mut self, configuration: usize, package: &'static str, finding: Finding) {
        self.findings
            .entry(package)
            .or_default()
            .entry(finding)
            .or_default()
            .insert(configuration);
    }

    /// How many findings of `lint` `package` has, each counted once.
    pub(crate) fn count(&self, package: &str, lint: &str) -> usize {
        self.findings
            .get(package)
            .map_or(0, |f| f.keys().filter(|k| k.lint == lint).count())
    }

    /// How many findings of `lint` configuration `index` reported.
    fn reported(&self, index: usize, lint: &str) -> usize {
        self.findings
            .values()
            .flat_map(BTreeMap::iter)
            .filter(|(k, c)| k.lint == lint && c.contains(&index))
            .count()
    }

    /// The report: the table of crates and lints, each configuration's figures, the findings in
    /// macro expansions with one shown, and the files with the most findings.
    pub(crate) fn report(&self) -> String {
        let mut out = String::new();
        let short = |lint: &str| lint.trim_start_matches("clippy::").to_string();
        out.push_str("| Crate |");
        for (lint, stage) in LINTS {
            let _ = write!(out, " `{}` ({}) |", short(lint), stage.label(lint));
        }
        out.push_str(" All |\n|---|");
        for _ in LINTS {
            out.push_str("---:|");
        }
        out.push_str("---:|\n");
        let mut totals = vec![0; LINTS.len()];
        for package in CRATES {
            let _ = write!(out, "| `{package}` |");
            let mut all = 0;
            for (i, (lint, _)) in LINTS.iter().enumerate() {
                let n = self.count(package, lint);
                all += n;
                if let Some(total) = totals.get_mut(i) {
                    *total += n;
                }
                let _ = write!(out, " {n} |");
            }
            let _ = writeln!(out, " {all} |");
        }
        out.push_str("| All |");
        for total in &totals {
            let _ = write!(out, " {total} |");
        }
        let _ = writeln!(out, " {} |", totals.iter().sum::<usize>());
        out.push('\n');
        for (index, configuration) in CONFIGURATIONS.iter().enumerate() {
            let figures: Vec<String> = LINTS
                .iter()
                .map(|(lint, _)| format!("{} {}", short(lint), self.reported(index, lint)))
                .collect();
            let _ = writeln!(out, "- {}: {}", configuration.label(), figures.join(", "));
        }
        let expanded: Vec<&Finding> = self
            .findings
            .values()
            .flat_map(BTreeMap::keys)
            .filter(|f| f.expanded)
            .collect();
        out.push('\n');
        match expanded.first() {
            Some(f) => {
                let _ = writeln!(
                    out,
                    "Findings whose primary span lies in a macro's expansion: {}, each counted \
                     once where that span points, however many times the macro is expanded; for \
                     example `{}` at {}:{}:{}.",
                    expanded.len(),
                    short(f.lint),
                    f.file,
                    f.line,
                    f.column
                );
            }
            None => out.push_str("Findings whose primary span lies in a macro's expansion: 0.\n"),
        }
        for package in CRATES {
            let mut files: BTreeMap<&str, usize> = BTreeMap::new();
            for finding in self
                .findings
                .get(package)
                .into_iter()
                .flat_map(BTreeMap::keys)
            {
                *files.entry(&finding.file).or_default() += 1;
            }
            let mut ranked: Vec<(&str, usize)> = files.into_iter().collect();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            let top: Vec<String> = ranked
                .iter()
                .take(5)
                .map(|(file, n)| format!("{file} {n}"))
                .collect();
            if !top.is_empty() {
                let _ = writeln!(out, "- `{package}`, most findings: {}", top.join(", "));
            }
        }
        out
    }

    /// Every finding, one a line: crate, lint, place, whether expanded, and the configurations.
    pub(crate) fn locations(&self) -> String {
        let mut out = String::new();
        for (package, findings) in &self.findings {
            for (f, configurations) in findings {
                let labels: Vec<String> = configurations
                    .iter()
                    .filter_map(|i| CONFIGURATIONS.get(*i).map(Configuration::label))
                    .collect();
                let _ = writeln!(
                    out,
                    "{package}\t{}\t{}:{}:{}-{}:{}\t{}\t{}",
                    f.lint,
                    f.file,
                    f.line,
                    f.column,
                    f.end_line,
                    f.end_column,
                    if f.expanded { "expanded" } else { "direct" },
                    labels.join("; ")
                );
            }
        }
        out
    }
}

/// `cargo xtask panic-counts`.
pub(crate) fn run() -> Result {
    let file = target_dir().join("xtask").join("panic-counts.txt");
    // A failed run leaves no earlier run's findings behind to be taken for its own.
    match std::fs::remove_file(&file) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot remove {}: {e}", file.display())),
    }
    let mut counts = Counts::default();
    let mut unexpected = Vec::new();
    for (index, configuration) in CONFIGURATIONS.iter().enumerate() {
        let mut command = cargo();
        command.args(configuration.arguments());
        if configuration.package == KERNEL_PACKAGE {
            ring3::with_programs(&mut command, None)?;
        }
        println!("xtask: panic-counts: {}", configuration.label());
        let output = command
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .output()
            .map_err(|e| format!("cannot run Clippy for {}: {e}", configuration.label()))?;
        let stdout = String::from_utf8(output.stdout).map_err(|_| {
            format!(
                "Clippy for {} wrote output that is not UTF-8",
                configuration.label()
            )
        })?;
        if !output.status.success() {
            // With JSON messages the compiler's errors are on standard output: show them, so
            // that a build error or a denied lint names its file and line (TASKS item 160's
            // review, R160-3).
            for line in stdout.lines() {
                let Ok(value) = Json::parse(line) else {
                    continue;
                };
                let message = value.get("message");
                if message.and_then(|m| m.get("level")).and_then(Json::as_str) == Some("error")
                    && let Some(rendered) = message
                        .and_then(|m| m.get("rendered"))
                        .and_then(Json::as_str)
                {
                    eprint!("{rendered}");
                }
            }
            return Err(format!(
                "Clippy for {} failed ({}): the counts would be incomplete",
                configuration.label(),
                output.status
            ));
        }
        for line in stdout.lines().filter(|l| !l.trim().is_empty()) {
            let message = read(line, configuration)
                .map_err(|e| format!("Clippy for {}: {e}", configuration.label()))?;
            match message {
                Message::Finding(finding) => counts.add(index, configuration.package, finding),
                Message::Ignored => {}
                Message::Unexpected(what) => {
                    unexpected.push(format!("{}: {what}", configuration.label()));
                }
            }
        }
    }
    if !unexpected.is_empty() {
        return Err(format!(
            "panic-counts: {} message(s) that are none of the counted lints, so the counts would not \
             be what they say:\n{}",
            unexpected.len(),
            unexpected.join("\n")
        ));
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    std::fs::write(&file, counts.locations())
        .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    print!("{}", counts.report());
    println!(
        "xtask: panic-counts: every finding is in {}",
        file.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
