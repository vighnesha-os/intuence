//! `cargo xtask issues`: GitHub's issues as a view of the backlog (TASKS item 150; owner items 367
//! and 368; CLAUDE.md §79). `TASKS.md` stays the record. Each open backlog item gets one issue,
//! generated from its text and never typed by hand, and an item listed in `## Closed items` has
//! its issue closed.
//!
//! - **The library** is this module's pure functions:
//!   - [`read_backlog`] reads the items: the numbered lines of "## Next, in order", and the
//!     `### ` entries that name them;
//!   - [`read_closed`] reads the closed list;
//!   - [`desired`] computes each item's issue, refusing private text ([`private_text`]);
//!   - [`plan`] works out the difference from the issues GitHub holds.
//! - **The command around it is thin:**
//!   - `cargo xtask issues`, the dry run, reads only `TASKS.md`, starts no program and never
//!     touches GitHub. It prints every issue the first apply would create, as if GitHub held none
//!     of this tool's issues.
//!   - `--plan-live` reads GitHub's issues and labels and prints the plan against them.
//!   - `--apply` also writes it.
//!
//!   Both live modes run only in the CI job `.github/workflows/issues.yml`, through the `gh`
//!   preinstalled on GitHub's runner, used only as a client of the REST API with the job's own
//!   token (`GH_TOKEN`). **No session ever runs `--plan-live` or `--apply`** (the coordinating
//!   session's ruling on Q1): the development Mac's `gh` holds the owner's login, and only the
//!   dry run is run there.
//! - **Both live modes refuse outside GitHub Actions** (`GITHUB_ACTIONS=true`). That check guards
//!   against a mistake. It is no security boundary, since anyone can set the variable. The
//!   boundaries are the repository variable `ORIGIN_ISSUES_APPLY`, which only the owner sets and
//!   without which the apply job does not run, and that job's `issues: write`, the only write
//!   permission it holds.
//! - **What it touches.** An issue is this tool's own when its body starts with [`MARKER`] and
//!   its author is the workflow's bot ([`BOT`]). It creates, edits, closes and reopens only those:
//!   - an issue a person opened is never edited or closed, even one that carries the marker;
//!   - it only adds its labels to its own issues, keeping any a person added;
//!   - it never writes `TASKS.md`, and creates no label, milestone or comment.
//! - **Idempotent.** A body holds only the item's text and the generator's fixed lines: no
//!   commit, date or line number. So a second run against what the first wrote plans nothing.
//! - **Paced:** one write every [`PACE`], at most [`CAP`] a run, stopping at the first error. The
//!   next run finishes the job. The figures follow GitHub's REST documentation, read on
//!   2026-11-29 ("Rate limits for the REST API" and "Best practices for using the REST API"):
//!   - 1,000 requests an hour per repository for `GITHUB_TOKEN`;
//!   - no more than 80 content-generating requests a minute and 500 an hour;
//!   - at least one second between mutative requests.
//!
//! The private-text check runs on every title and body, in the dry run (and so in `check`'s
//! [`gate`]), in `--plan-live` and in `--apply`. It names the kind of match and its line in
//! `TASKS.md`, never the matched text, since CI's logs are public.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::json::Json;
use super::{Result, repo_root};

/// The first bytes of every generated issue's body, then the item's number and [`MARKER_END`].
pub(crate) const MARKER: &str = "<!-- origin-tasks-issue v1 item=";
const MARKER_END: &str = " -->";

/// The author of every issue the CI job writes with the workflow's own token.
pub(crate) const BOT: &str = "github-actions[bot]";

/// The labels this tool may set: labels that exist on GitHub (owner item 371). Every generated
/// issue carries `task` alone (ruling Q6). A label joins this list in the change that creates it
/// on GitHub; the tool itself never creates one.
pub(crate) const LABELS: &[&str] = &["task"];

/// The backlog's list, and the closed list.
const BACKLOG: &str = "## Next, in order";
const CLOSED: &str = "## Closed items";
const CLOSED_HEADER: &str = "| Item | Closed | Where |";

/// GitHub's limits on an issue's title and body, in characters. The REST pages read on
/// 2026-11-29 state neither; these are the limits GitHub's own interface and errors give.
const TITLE_LIMIT: usize = 256;
const BODY_LIMIT: usize = 65_536;

/// The pause between two writes, and the most writes in one run.
pub(crate) const PACE: Duration = Duration::from_secs(3);
pub(crate) const CAP: usize = 150;

/// The most pages of 100 read from a listing before the run refuses: 10,000 entries.
const PAGES: usize = 100;
const PER_PAGE: usize = 100;

/// The repository named in the gate's bodies, which are checked and never printed.
const GATE_REPOSITORY: &str = "OWNER/REPOSITORY";

/// Placeholders a path's account part may be without naming anyone.
const PLACEHOLDERS: &[&str] = &[
    "",
    "<account>",
    "<user>",
    "<name>",
    "<you>",
    "Name",
    "name",
    "someone",
    "...",
    "…",
];

// ------------------------------------------------------------------ the backlog

/// One line of `TASKS.md`, with its line number (from 1).
pub(crate) type Line = (usize, String);

/// A backlog item: its numbered line with the lines indented under it, and its entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Item {
    /// The numbered line and the lines under it, as written; empty for an item that has only
    /// entries.
    pub(crate) block: Vec<Line>,
    /// The headings of its entries (`### n. …`), without `### `.
    pub(crate) entries: Vec<Line>,
}

/// The items of `text` (`TASKS.md`), by number.
pub(crate) fn read_backlog(text: &str) -> std::result::Result<BTreeMap<u32, Item>, Vec<String>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut problems = Vec::new();
    let mut items: BTreeMap<u32, Item> = BTreeMap::new();
    let Some(start) = lines.iter().position(|l| *l == BACKLOG) else {
        return Err(vec![format!("TASKS.md has no `{BACKLOG}` section")]);
    };
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, l)| l.starts_with("## "))
        .map_or(lines.len(), |(i, _)| i);
    let mut current: Option<u32> = None;
    for (index, line) in lines.iter().enumerate().take(end).skip(start + 1) {
        let number_of_line = index + 1;
        if let Some(number) = numbered(line) {
            let item = items.entry(number).or_default();
            if !item.block.is_empty() {
                problems.push(format!(
                    "TASKS item {number} has two numbered lines (TASKS.md lines {} and {number_of_line})",
                    item.block[0].0
                ));
            }
            item.block = vec![(number_of_line, (*line).to_string())];
            current = Some(number);
        } else if let Some(number) = current {
            if line.is_empty() || line.starts_with(' ') || line.starts_with('\t') {
                if let Some(item) = items.get_mut(&number) {
                    item.block.push((number_of_line, (*line).to_string()));
                }
            } else {
                current = None;
            }
        }
    }
    for item in items.values_mut() {
        while item.block.last().is_some_and(|(_, l)| l.trim().is_empty()) {
            item.block.pop();
        }
    }
    for (index, line) in lines.iter().enumerate() {
        if let Some(heading) = line.strip_prefix("### ") {
            for number in entry_numbers(heading) {
                items
                    .entry(number)
                    .or_default()
                    .entries
                    .push((index + 1, heading.to_string()));
            }
        }
    }
    if problems.is_empty() {
        Ok(items)
    } else {
        Err(problems)
    }
}

/// The number of a numbered line, `n. …` at the start of the line.
fn numbered(line: &str) -> Option<u32> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || line.get(digits..digits + 2) != Some(". ") {
        return None;
    }
    line.get(..digits)?.parse().ok()
}

/// The items an entry's heading names: the numbers before its first `.`, joined by `, ` or
/// ` and ` (`76 and 80`, `75, 77 and 81`). A step's heading names its item alone (`143, step 3`).
/// A named task's (`18a`, `S3-6`) names none.
pub(crate) fn entry_numbers(heading: &str) -> Vec<u32> {
    let Some((lead, _)) = heading.split_once('.') else {
        return Vec::new();
    };
    let mut numbers = Vec::new();
    let mut rest = lead;
    loop {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return numbers;
        }
        let Some(number) = rest.get(..digits).and_then(|d| d.parse().ok()) else {
            return Vec::new();
        };
        rest = rest.get(digits..).unwrap_or_default();
        if !rest.is_empty() && !rest.starts_with(", ") && !rest.starts_with(" and ") {
            // `18a`: not a list of numbers.
            return Vec::new();
        }
        numbers.push(number);
        if rest.is_empty() {
            return numbers;
        }
        rest = rest
            .strip_prefix(", and ")
            .or_else(|| rest.strip_prefix(", "))
            .or_else(|| rest.strip_prefix(" and "))
            .unwrap_or(rest);
        if !rest.starts_with(|c: char| c.is_ascii_digit()) {
            // `143, step 3`: a step of the item named so far.
            return numbers;
        }
    }
}

// ------------------------------------------------------------------ the closed list

/// Why an item is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    Completed,
    NotPlanned,
}

impl Reason {
    fn api(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::NotPlanned => "not_planned",
        }
    }
}

/// The rows of `## Closed items`: each item's reason, by number.
pub(crate) fn read_closed(text: &str) -> std::result::Result<BTreeMap<u32, Reason>, Vec<String>> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines.iter().position(|l| *l == CLOSED) else {
        return Err(vec![format!("TASKS.md has no `{CLOSED}` section")]);
    };
    let mut problems = Vec::new();
    let mut closed = BTreeMap::new();
    let mut table = false;
    let mut separator = false;
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        let at = index + 1;
        if line.starts_with("## ") {
            break;
        }
        if !line.starts_with('|') {
            if table && !line.trim().is_empty() {
                break;
            }
            continue;
        }
        if !table {
            if *line != CLOSED_HEADER {
                problems.push(format!(
                    "`{CLOSED}`'s table must open with `{CLOSED_HEADER}` (TASKS.md line {at})"
                ));
                break;
            }
            table = true;
            continue;
        }
        if !separator {
            if line.replace(' ', "") != "|---|---|---|" {
                problems.push(format!(
                    "`{CLOSED}`'s table needs `|---|---|---|` under its header (TASKS.md line {at})"
                ));
                break;
            }
            separator = true;
            continue;
        }
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        let [item, reason, place] = cells.as_slice() else {
            problems.push(format!(
                "a row of `{CLOSED}` without three cells (TASKS.md line {at})"
            ));
            continue;
        };
        let Ok(number) = item.parse::<u32>() else {
            problems.push(format!(
                "a row of `{CLOSED}` whose item is not a number (TASKS.md line {at})"
            ));
            continue;
        };
        let reason = match *reason {
            "completed" => Reason::Completed,
            "not planned" => Reason::NotPlanned,
            _ => {
                problems.push(format!(
                    "TASKS item {number}'s row in `{CLOSED}` says neither `completed` nor `not planned` (TASKS.md line {at})"
                ));
                continue;
            }
        };
        if place.is_empty() {
            problems.push(format!(
                "TASKS item {number}'s row in `{CLOSED}` says nothing of where it closed (TASKS.md line {at})"
            ));
        }
        if closed.insert(number, reason).is_some() {
            problems.push(format!(
                "TASKS item {number} has two rows in `{CLOSED}` (TASKS.md line {at})"
            ));
        }
    }
    if !table && problems.is_empty() {
        problems.push(format!("`{CLOSED}` has no table (`{CLOSED_HEADER}`)"));
    }
    if problems.is_empty() {
        Ok(closed)
    } else {
        Err(problems)
    }
}

// ------------------------------------------------------------------ each item's issue

/// Open, or closed for a reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Open,
    Closed(Reason),
}

/// The issue an item should have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Desired {
    pub(crate) item: u32,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) labels: Vec<String>,
    pub(crate) state: State,
}

/// Every item's issue, from `text` (`TASKS.md`), with links into `repository` (`owner/name`).
/// It refuses, naming every problem: a backlog or closed list it cannot read, a closed row for no
/// item, an item with no title, a label not in [`LABELS`], private text, and a body over GitHub's
/// limit.
pub(crate) fn desired(
    text: &str,
    repository: &str,
) -> std::result::Result<Vec<Desired>, Vec<String>> {
    let mut problems = Vec::new();
    if !is_repository(repository) {
        problems.push(format!("`{repository}` is not a repository's `owner/name`"));
    }
    let items = read_backlog(text);
    let closed = read_closed(text);
    let (items, closed) = match (items, closed) {
        (Ok(items), Ok(closed)) => (items, closed),
        (items, closed) => {
            problems.extend(items.err().unwrap_or_default());
            problems.extend(closed.err().unwrap_or_default());
            return Err(problems);
        }
    };
    for number in closed.keys() {
        if !items.contains_key(number) {
            problems.push(format!(
                "`{CLOSED}` has a row for TASKS item {number}, which TASKS.md does not hold"
            ));
        }
    }
    let mut out = Vec::new();
    for (&number, item) in &items {
        problems.extend(private_text(number, item));
        let title = match title(number, item) {
            Ok(title) => title,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        let labels = labels_for(number);
        problems.extend(unknown_labels(number, &labels));
        let body = body(number, item, repository);
        if body.chars().count() > BODY_LIMIT {
            problems.push(format!(
                "TASKS item {number}'s issue would be {} characters long, over GitHub's {BODY_LIMIT}",
                body.chars().count()
            ));
        }
        let state = closed
            .get(&number)
            .map_or(State::Open, |reason| State::Closed(*reason));
        out.push(Desired {
            item: number,
            title,
            body,
            labels,
            state,
        });
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// The labels an item's issue carries: [`LABELS`]' `task`, for every item (ruling Q6).
fn labels_for(_item: u32) -> Vec<String> {
    vec!["task".to_string()]
}

/// The labels in `labels` that [`LABELS`] does not hold.
pub(crate) fn unknown_labels(item: u32, labels: &[String]) -> Vec<String> {
    labels
        .iter()
        .filter(|l| !LABELS.contains(&l.as_str()))
        .map(|l| {
            format!("TASKS item {item}'s issue would carry the label `{l}`, which is not in issues.rs's list of labels that exist")
        })
        .collect()
}

/// Whether `text` is `owner/name`.
fn is_repository(text: &str) -> bool {
    let Some((owner, name)) = text.split_once('/') else {
        return false;
    };
    let part = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    };
    part(owner) && part(name)
}

/// The issue's title: `TASKS n: ` and the first sentence of the line's bold text (or, for an
/// item with only entries, of its first heading), cut at a word to GitHub's limit.
pub(crate) fn title(number: u32, item: &Item) -> std::result::Result<String, String> {
    let source = if let Some((_, line)) = item.block.first() {
        let rest = line.split_once(". ").map_or("", |(_, rest)| rest);
        match rest.strip_prefix("**") {
            Some(bold) => match bold.split_once("**") {
                Some((bold, _)) => bold.to_string(),
                None => {
                    return Err(format!(
                        "TASKS item {number}'s line opens bold text it does not close"
                    ));
                }
            },
            None => rest.to_string(),
        }
    } else if let Some((_, heading)) = item.entries.first() {
        heading
            .split_once(". ")
            .map_or("", |(_, rest)| rest)
            .to_string()
    } else {
        String::new()
    };
    let sentence = first_sentence(&source);
    let sentence = sentence.trim().trim_end_matches([':', '.']).trim_end();
    if sentence.is_empty() {
        return Err(format!("TASKS item {number} has no title"));
    }
    let whole = format!("TASKS {number}: {sentence}");
    if whole.chars().count() <= TITLE_LIMIT {
        return Ok(whole);
    }
    let keep: String = whole.chars().take(TITLE_LIMIT - 1).collect();
    let cut = keep.rfind(' ').map_or(keep.as_str(), |at| &keep[..at]);
    Ok(format!("{}…", cut.trim_end()))
}

/// `text` up to its first full stop that is followed by a space or the end, outside parentheses
/// and code.
fn first_sentence(text: &str) -> &str {
    let mut depth = 0_usize;
    let mut code = false;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '`' => code = !code,
            '(' if !code => depth += 1,
            ')' if !code => depth = depth.saturating_sub(1),
            '.' if !code && depth == 0 && chars.peek().is_none_or(|(_, next)| *next == ' ') => {
                return &text[..at];
            }
            _ => {}
        }
    }
    text
}

/// The issue's body: the marker, the generator's fixed lines, the item's entries and its text,
/// with `<` outside code written `&lt;` so that GitHub keeps it.
pub(crate) fn body(number: u32, item: &Item, repository: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{MARKER}{number}{MARKER_END}");
    let _ = writeln!(
        out,
        "_Generated from [`docs/engineering/TASKS.md`](https://github.com/{repository}/blob/main/docs/engineering/TASKS.md) \
         by `cargo xtask issues` (TASKS item 150). The backlog is the record (CLAUDE.md §79; owner \
         item 367): an edit to this title or text is overwritten at the next push to `main`. \
         Comments are not touched._"
    );
    out.push('\n');
    if item.entries.is_empty() {
        out.push_str("**Its entries in `TASKS.md`:** none.\n");
    } else {
        out.push_str("**Its entries in `TASKS.md`, under \"Task contracts\":**\n");
        for (_, heading) in &item.entries {
            let escaped = escape_outside_code(std::slice::from_ref(heading));
            let _ = writeln!(out, "- {}", escaped.replacen(". ", "\\. ", 1));
        }
    }
    out.push('\n');
    if item.block.is_empty() {
        out.push_str("It has no line in the backlog's list, only its entries.\n");
    } else {
        out.push_str("---\n\n");
        let lines: Vec<String> = item.block.iter().map(|(_, l)| l.clone()).collect();
        out.push_str(&escape_outside_code(&lines));
        out.push('\n');
    }
    out
}

/// The lines, joined, with `<` outside inline code and fenced blocks written `&lt;`.
fn escape_outside_code(lines: &[String]) -> String {
    let mut fence = false;
    let mut out = Vec::new();
    for line in lines {
        let mut escaped = String::new();
        for (code, part) in segments(line, &mut fence) {
            if code {
                escaped.push_str(part);
            } else {
                escaped.push_str(&part.replace('<', "&lt;"));
            }
        }
        out.push(escaped);
    }
    out.join("\n")
}

/// `line` cut into parts outside code (`false`) and inside it (`true`): inline code spans, and
/// the lines of a fenced block, whose state `fence` carries from line to line.
fn segments<'a>(line: &'a str, fence: &mut bool) -> Vec<(bool, &'a str)> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
        *fence = !*fence;
        return vec![(true, line)];
    }
    if *fence {
        return vec![(true, line)];
    }
    let bytes = line.as_bytes();
    let mut parts = Vec::new();
    let mut plain = 0;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'`' {
            at += 1;
            continue;
        }
        let run = bytes[at..].iter().take_while(|b| **b == b'`').count();
        let mut close = None;
        let mut look = at + run;
        while look < bytes.len() {
            if bytes[look] == b'`' {
                let other = bytes[look..].iter().take_while(|b| **b == b'`').count();
                if other == run {
                    close = Some(look);
                    break;
                }
                look += other;
            } else {
                look += 1;
            }
        }
        match close {
            Some(close) => {
                if plain < at {
                    parts.push((false, &line[plain..at]));
                }
                parts.push((true, &line[at..close + run]));
                at = close + run;
                plain = at;
            }
            None => at += run,
        }
    }
    if plain < line.len() {
        parts.push((false, &line[plain..]));
    }
    parts
}

// ------------------------------------------------------------------ the private-text check

/// What in an item's title, text or entries must not reach a public issue: each problem names
/// the item, the kind of match and its line in `TASKS.md`, never the matched text.
pub(crate) fn private_text(number: u32, item: &Item) -> Vec<String> {
    let mut problems = Vec::new();
    let mut fence = false;
    let lines = item
        .block
        .iter()
        .map(|line| (line, true))
        .chain(item.entries.iter().map(|line| (line, false)));
    for ((at, line), in_block) in lines {
        if !in_block {
            // Each heading stands alone: no fence of the block reaches it.
            fence = false;
        }
        let outside: String = segments(line, &mut fence)
            .into_iter()
            .map(|(code, part)| {
                if code {
                    " ".repeat(part.len())
                } else {
                    part.to_string()
                }
            })
            .collect();
        for what in private_kinds(line, &outside) {
            problems.push(format!(
                "TASKS item {number}'s text names {what} (TASKS.md line {at}); its issue would be public"
            ));
        }
    }
    problems
}

/// The kinds of private or outward-facing text in `line`. `outside` is the line with its code
/// blanked, for the references GitHub links only outside code.
pub(crate) fn private_kinds(line: &str, outside: &str) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    if home_path(line) {
        kinds.push("a home folder's path with an account in it");
    }
    let lower = line.to_ascii_lowercase();
    if lower.contains("side-session-notes")
        || lower.contains("application support/claude")
        || session_id(line)
    {
        kinds.push("the coordination notes folder or a session's id");
    }
    if email(line) {
        kinds.push("an email address");
    }
    if ipv4(line) {
        kinds.push("an IPv4 address outside RFC 5737's documentation ranges");
    }
    if mac(line) {
        kinds.push("a MAC address outside RFC 7042's documentation range");
    }
    if ipv6(line) {
        kinds.push("an IPv6 address outside RFC 3849's documentation range");
    }
    if key(line) {
        kinds.push("a key or a token");
    }
    if mention(outside) {
        kinds.push("an `@` mention, which notifies a person");
    }
    if reference(outside) {
        kinds.push("a reference GitHub links to an issue or pull request");
    }
    kinds
}

/// `/Users/<x>`, `/home/<x>` or `\Users\<x>`, where `<x>` is not a placeholder.
fn home_path(line: &str) -> bool {
    for marker in ["/Users/", "/home/", "\\Users\\"] {
        let mut rest = line;
        while let Some(at) = rest.find(marker) {
            let after = &rest[at + marker.len()..];
            let end = after
                .find(|c: char| {
                    c == '/' || c == '\\' || c.is_whitespace() || "`'\")],;".contains(c)
                })
                .unwrap_or(after.len());
            if !PLACEHOLDERS.contains(&&after[..end]) {
                return true;
            }
            rest = after;
        }
    }
    false
}

/// `local_` and eight hexadecimal digits: a Claude Code session's id.
fn session_id(line: &str) -> bool {
    line.match_indices("local_").any(|(at, _)| {
        let hex = line[at + 6..]
            .bytes()
            .take_while(u8::is_ascii_hexdigit)
            .count();
        hex >= 8
    })
}

fn is_local_part(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"._%+-".contains(&b)
}

/// `local@domain.tld`.
fn email(line: &str) -> bool {
    let bytes = line.as_bytes();
    bytes.iter().enumerate().any(|(at, b)| {
        if *b != b'@' || at == 0 || !is_local_part(bytes[at - 1]) {
            return false;
        }
        let domain: &[u8] = &bytes[at + 1..];
        let length = domain
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'-' || **b == b'.')
            .count();
        let domain = &domain[..length];
        let labels: Vec<&[u8]> = domain.split(|b| *b == b'.').collect();
        labels.len() >= 2
            && labels.iter().all(|l| !l.is_empty())
            && labels
                .last()
                .is_some_and(|l| l.len() >= 2 && l.iter().all(u8::is_ascii_alphabetic))
    })
}

/// The maximal runs of `line` made of `allowed` bytes, bounded by bytes that are not
/// alphanumeric and not in `allowed`.
fn tokens(line: &str, allowed: impl Fn(u8) -> bool) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if !allowed(bytes[at]) {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && allowed(bytes[at]) {
            at += 1;
        }
        let before = start.checked_sub(1).map(|i| bytes[i]);
        let after = bytes.get(at).copied();
        let bounded = |b: Option<u8>| b.is_none_or(|b| !b.is_ascii_alphanumeric());
        if bounded(before) && bounded(after) {
            out.push(&line[start..at]);
        }
    }
    out
}

/// Four numbers from 0 to 255 joined by `.`, outside 192.0.2.0/24, 198.51.100.0/24 and
/// 203.0.113.0/24 (RFC 5737).
fn ipv4(line: &str) -> bool {
    tokens(line, |b| b.is_ascii_digit() || b == b'.')
        .into_iter()
        .map(|t| t.trim_matches('.'))
        .any(|t| {
            let parts: Vec<&str> = t.split('.').collect();
            let numbers: Vec<u16> = parts.iter().filter_map(|p| p.parse().ok()).collect();
            parts.len() == 4
                && numbers.len() == 4
                && parts.iter().all(|p| (1..=3).contains(&p.len()))
                && numbers.iter().all(|n| *n <= 255)
                && !matches!(
                    numbers.as_slice(),
                    [192, 0, 2, _] | [198, 51, 100, _] | [203, 0, 113, _]
                )
        })
}

/// Six pairs of hexadecimal digits joined by `:` or `-`, outside RFC 7042's documentation values
/// (`00-00-5E-00-53-xx`, `01-00-5E-90-10-xx`).
fn mac(line: &str) -> bool {
    tokens(line, |b| b.is_ascii_hexdigit() || b == b':' || b == b'-')
        .into_iter()
        .any(|t| {
            for separator in [':', '-'] {
                let parts: Vec<&str> = t.split(separator).collect();
                if parts.len() == 6
                    && parts
                        .iter()
                        .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    let upper: Vec<String> = parts.iter().map(|p| p.to_ascii_uppercase()).collect();
                    let documentation = matches!(
                        upper
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .as_slice(),
                        ["00", "00", "5E", "00", "53", _] | ["01", "00", "5E", "90", "10", _]
                    );
                    return !documentation;
                }
            }
            false
        })
}

/// Groups of up to four hexadecimal digits joined by `:`, with `::` or seven `:`, a digit among
/// them, outside 2001:db8::/32 (RFC 3849).
fn ipv6(line: &str) -> bool {
    tokens(line, |b| b.is_ascii_hexdigit() || b == b':')
        .into_iter()
        .any(|t| {
            let colons = t.matches(':').count();
            let groups: Vec<&str> = t.split(':').filter(|g| !g.is_empty()).collect();
            (t.contains("::") || colons == 7)
                && groups.len() >= 2
                && groups.iter().all(|g| g.len() <= 4)
                && t.bytes().any(|b| b.is_ascii_digit())
                && !t.to_ascii_lowercase().starts_with("2001:db8:")
        })
}

/// The shapes of keys and tokens.
fn key(line: &str) -> bool {
    if line.contains("PRIVATE KEY") || line.contains("github_pat_") {
        return true;
    }
    let after = |prefix: &str, length: usize, allowed: fn(&u8) -> bool| {
        line.match_indices(prefix).any(|(at, _)| {
            line[at + prefix.len()..]
                .bytes()
                .take_while(allowed)
                .count()
                >= length
        })
    };
    after("ghp_", 20, u8::is_ascii_alphanumeric)
        || after("gho_", 20, u8::is_ascii_alphanumeric)
        || after("ghs_", 20, u8::is_ascii_alphanumeric)
        || after("AKIA", 16, |b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// `@name` outside code, not inside a word: GitHub notifies `name`.
fn mention(outside: &str) -> bool {
    let bytes = outside.as_bytes();
    bytes.iter().enumerate().any(|(at, b)| {
        *b == b'@'
            && (at == 0 || !(is_local_part(bytes[at - 1]) || bytes[at - 1] == b'/'))
            && bytes.get(at + 1).is_some_and(u8::is_ascii_alphanumeric)
    })
}

/// What GitHub turns into a link to an issue or pull request, outside code: `#12`,
/// `owner/repo#12`, `GH-12`, and a URL of an issue or pull request on github.com.
fn reference(outside: &str) -> bool {
    let bytes = outside.as_bytes();
    let hash = bytes.iter().enumerate().any(|(at, b)| {
        *b == b'#'
            && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)
            && (at == 0 || bytes[at - 1] != b'&')
    });
    let gh = outside.match_indices("GH-").any(|(at, _)| {
        (at == 0 || !bytes[at - 1].is_ascii_alphanumeric())
            && bytes.get(at + 3).is_some_and(u8::is_ascii_digit)
    });
    let url = outside.match_indices("github.com/").any(|(at, _)| {
        let path = outside[at..].split_whitespace().next().unwrap_or_default();
        path.contains("/issues/") || path.contains("/pull/")
    });
    hash || gh || url
}

// ------------------------------------------------------------------ GitHub's issues

/// An issue on GitHub that this tool made: a body that starts with [`MARKER`], and [`BOT`] its
/// author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Existing {
    pub(crate) number: u64,
    pub(crate) item: u32,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) open: bool,
    pub(crate) labels: Vec<String>,
}

/// What a listing of a repository's issues holds: this tool's issues, and how many entries it
/// left alone, as a person's issue that carries the marker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    pub(crate) ours: Vec<Existing>,
    pub(crate) people_with_marker: usize,
    pub(crate) pull_requests: usize,
}

/// The item a body's marker names.
fn marker_item(body: &str) -> Option<u32> {
    let rest = body.strip_prefix(MARKER)?;
    let (number, _) = rest.split_once(MARKER_END)?;
    number.parse().ok()
}

/// Reads one page of `GET /repos/{repository}/issues`. Pull requests, which the endpoint also
/// returns (each with a `pull_request` key), are skipped.
pub(crate) fn read_issues(page: &str, listing: &mut Listing) -> Result<usize> {
    let value = Json::parse(page).map_err(|e| format!("GitHub's list of issues: {e}"))?;
    let entries = value
        .as_array()
        .ok_or("GitHub's list of issues is not an array")?;
    for entry in entries {
        if entry.get("pull_request").is_some() {
            listing.pull_requests += 1;
            continue;
        }
        let body = match entry.get("body") {
            Some(Json::String(body)) => body.as_str(),
            _ => "",
        };
        let Some(item) = marker_item(body) else {
            continue;
        };
        let author = entry
            .get("user")
            .and_then(|u| u.get("login"))
            .and_then(Json::as_str)
            .unwrap_or("");
        if author != BOT {
            listing.people_with_marker += 1;
            continue;
        }
        let number = entry
            .get("number")
            .and_then(Json::as_u64)
            .ok_or("an issue in GitHub's list without a number")?;
        let title = entry
            .get("title")
            .and_then(Json::as_str)
            .ok_or_else(|| format!("issue {number} in GitHub's list without a title"))?;
        let open = match entry.get("state").and_then(Json::as_str) {
            Some("open") => true,
            Some("closed") => false,
            _ => return Err(format!("issue {number} in GitHub's list with no state")),
        };
        let labels = entry
            .get("labels")
            .and_then(Json::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(|l| l.get("name").and_then(Json::as_str).map(str::to_string))
            .collect();
        listing.ours.push(Existing {
            number,
            item,
            title: title.to_string(),
            body: body.to_string(),
            open,
            labels,
        });
    }
    Ok(entries.len())
}

/// The names on one page of `GET /repos/{repository}/labels`.
pub(crate) fn read_labels(page: &str, names: &mut BTreeSet<String>) -> Result<usize> {
    let value = Json::parse(page).map_err(|e| format!("GitHub's list of labels: {e}"))?;
    let entries = value
        .as_array()
        .ok_or("GitHub's list of labels is not an array")?;
    for entry in entries {
        if let Some(name) = entry.get("name").and_then(Json::as_str) {
            names.insert(name.to_string());
        }
    }
    Ok(entries.len())
}

// ------------------------------------------------------------------ the plan

/// One write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Create(Desired),
    Edit(Edit),
}

/// The fields of one of this tool's issues that change, and why.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) number: u64,
    pub(crate) item: u32,
    pub(crate) title: Option<String>,
    pub(crate) body: Option<String>,
    pub(crate) labels: Option<Vec<String>>,
    pub(crate) state: Option<State>,
    pub(crate) why: Vec<&'static str>,
}

/// A body as GitHub may hand it back: line ends as `\n`, and no white space at the end.
fn normal(body: &str) -> String {
    body.replace("\r\n", "\n").trim_end().to_string()
}

/// The writes that make GitHub's issues what `desired` says. It refuses two of this tool's
/// issues for one item, and writes nothing then (ruling Q9).
pub(crate) fn plan(
    desired: &[Desired],
    existing: &[Existing],
) -> std::result::Result<Vec<Change>, Vec<String>> {
    let mut by_item: BTreeMap<u32, Vec<&Existing>> = BTreeMap::new();
    for issue in existing {
        by_item.entry(issue.item).or_default().push(issue);
    }
    let problems: Vec<String> = by_item
        .iter()
        .filter(|(_, issues)| issues.len() > 1)
        .map(|(item, issues)| {
            let numbers: Vec<String> = issues.iter().map(|i| format!("#{}", i.number)).collect();
            format!(
                "TASKS item {item} has {} generated issues ({}): close all but one, and run again",
                issues.len(),
                numbers.join(", ")
            )
        })
        .collect();
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut creates = Vec::new();
    let mut edits = Vec::new();
    let wanted: BTreeSet<u32> = desired.iter().map(|d| d.item).collect();
    for want in desired {
        let Some(issue) = by_item.get(&want.item).and_then(|i| i.first()) else {
            if want.state == State::Open {
                creates.push(Change::Create(want.clone()));
            }
            continue;
        };
        let mut edit = Edit {
            number: issue.number,
            item: want.item,
            ..Edit::default()
        };
        if issue.title != want.title {
            edit.title = Some(want.title.clone());
            edit.why.push("its title changed in TASKS.md");
        }
        if normal(&issue.body) != normal(&want.body) {
            edit.body = Some(want.body.clone());
            edit.why.push("its text changed in TASKS.md");
        }
        if !want.labels.iter().all(|l| issue.labels.contains(l)) {
            let mut labels = issue.labels.clone();
            labels.extend(
                want.labels
                    .iter()
                    .filter(|l| !issue.labels.contains(*l))
                    .cloned(),
            );
            edit.labels = Some(labels);
            edit.why.push("it lacks its label");
        }
        match (want.state, issue.open) {
            (State::Open, false) => {
                edit.state = Some(State::Open);
                edit.why
                    .push("reopened: its item is open in TASKS.md, and the backlog decides");
            }
            (State::Closed(reason), true) => {
                edit.state = Some(State::Closed(reason));
                edit.why.push("closed: its item is in `## Closed items`");
            }
            _ => {}
        }
        if !edit.why.is_empty() {
            edits.push(Change::Edit(edit));
        }
    }
    for (item, issues) in &by_item {
        if wanted.contains(item) {
            continue;
        }
        for issue in issues.iter().filter(|i| i.open) {
            edits.push(Change::Edit(Edit {
                number: issue.number,
                item: *item,
                state: Some(State::Closed(Reason::NotPlanned)),
                why: vec!["closed as not planned: its item is no longer in TASKS.md"],
                ..Edit::default()
            }));
        }
    }
    creates.extend(edits);
    Ok(creates)
}

/// The request one change makes: its method, its path under the repository, and its JSON body.
pub(crate) fn request(change: &Change) -> (&'static str, String, String) {
    let strings =
        |labels: &[String]| Json::Array(labels.iter().map(|l| Json::String(l.clone())).collect());
    match change {
        Change::Create(want) => (
            "POST",
            "issues".to_string(),
            Json::Object(vec![
                ("title".into(), Json::String(want.title.clone())),
                ("body".into(), Json::String(want.body.clone())),
                ("labels".into(), strings(&want.labels)),
            ])
            .to_text(),
        ),
        Change::Edit(edit) => {
            let mut fields = Vec::new();
            if let Some(title) = &edit.title {
                fields.push(("title".into(), Json::String(title.clone())));
            }
            if let Some(body) = &edit.body {
                fields.push(("body".into(), Json::String(body.clone())));
            }
            if let Some(labels) = &edit.labels {
                fields.push(("labels".into(), strings(labels)));
            }
            match edit.state {
                Some(State::Open) => {
                    fields.push(("state".into(), Json::String("open".into())));
                    fields.push(("state_reason".into(), Json::String("reopened".into())));
                }
                Some(State::Closed(reason)) => {
                    fields.push(("state".into(), Json::String("closed".into())));
                    fields.push(("state_reason".into(), Json::String(reason.api().into())));
                }
                None => {}
            }
            (
                "PATCH",
                format!("issues/{}", edit.number),
                Json::Object(fields).to_text(),
            )
        }
    }
}

/// The plan as text, for the log: each change in full, then the counts.
pub(crate) fn describe(changes: &[Change]) -> String {
    let mut out = String::new();
    for change in changes {
        match change {
            Change::Create(want) => {
                let _ = writeln!(out, "=== create: {} ===", want.title);
                let _ = writeln!(out, "labels: {}", want.labels.join(", "));
                let _ = writeln!(
                    out,
                    "--- body ---\n{}--- end of TASKS {} ---\n",
                    want.body, want.item
                );
            }
            Change::Edit(edit) => {
                let _ = writeln!(out, "=== edit: #{} (TASKS {}) ===", edit.number, edit.item);
                for why in &edit.why {
                    let _ = writeln!(out, "why: {why}");
                }
                if let Some(title) = &edit.title {
                    let _ = writeln!(out, "title: {title}");
                }
                if let Some(labels) = &edit.labels {
                    let _ = writeln!(out, "labels: {}", labels.join(", "));
                }
                if let Some(body) = &edit.body {
                    let _ = writeln!(
                        out,
                        "--- body ---\n{body}--- end of TASKS {} ---",
                        edit.item
                    );
                }
                out.push('\n');
            }
        }
    }
    out
}

/// The counts of a plan, in one line.
pub(crate) fn summary(changes: &[Change]) -> String {
    let creates = changes
        .iter()
        .filter(|c| matches!(c, Change::Create(_)))
        .count();
    let edits: Vec<&Edit> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Edit(edit) => Some(edit),
            Change::Create(_) => None,
        })
        .collect();
    let closes = edits
        .iter()
        .filter(|e| matches!(e.state, Some(State::Closed(_))))
        .count();
    let reopens = edits
        .iter()
        .filter(|e| e.state == Some(State::Open))
        .count();
    format!(
        "{creates} to create, {} to edit ({closes} closing, {reopens} reopening)",
        edits.len()
    )
}

// ------------------------------------------------------------------ GitHub's API

/// GitHub's REST API, as the live modes reach it: through `gh api` in CI ([`Gh`]), and through a
/// fake in the host tests.
pub(crate) trait Api {
    /// `GET` a path under `https://api.github.com/`, and its JSON.
    fn get(&mut self, path: &str) -> Result<String>;
    /// `method` with a JSON body, and the JSON answered.
    fn send(&mut self, method: &str, path: &str, body: &str) -> Result<String>;
    /// Waits between two writes.
    fn pause(&mut self, how_long: Duration);
}

/// Every page of a listing: `path` and `&per_page=100&page=n`, until a page holds fewer than
/// 100.
fn read_pages(
    api: &mut dyn Api,
    path: &str,
    mut read: impl FnMut(&str) -> Result<usize>,
) -> Result {
    for page in 1..=PAGES {
        let text = api.get(&format!("{path}per_page={PER_PAGE}&page={page}"))?;
        if read(&text)? < PER_PAGE {
            return Ok(());
        }
    }
    Err(format!(
        "`{path}` lists more than {} entries: more than this tool reads",
        PAGES * PER_PAGE
    ))
}

/// GitHub's issues in `repository`, open and closed, and its labels.
pub(crate) fn read_live(
    api: &mut dyn Api,
    repository: &str,
) -> Result<(Listing, BTreeSet<String>)> {
    let mut listing = Listing::default();
    read_pages(
        api,
        &format!("repos/{repository}/issues?state=all&"),
        |page| read_issues(page, &mut listing),
    )?;
    let mut labels = BTreeSet::new();
    read_pages(api, &format!("repos/{repository}/labels?"), |page| {
        read_labels(page, &mut labels)
    })?;
    Ok((listing, labels))
}

/// The labels the plan uses that GitHub does not have. Writing an issue with one could create
/// it, so the live modes refuse first.
pub(crate) fn missing_labels(changes: &[Change], labels: &BTreeSet<String>) -> Vec<String> {
    let mut used: BTreeSet<&str> = LABELS.iter().copied().collect();
    for change in changes {
        let names = match change {
            Change::Create(want) => Some(&want.labels),
            Change::Edit(edit) => edit.labels.as_ref(),
        };
        used.extend(names.into_iter().flatten().map(String::as_str));
    }
    used.into_iter()
        .filter(|l| !labels.contains(*l))
        .map(str::to_string)
        .collect()
}

/// Makes the changes, [`PACE`] apart, at most [`CAP`] of them, stopping at the first error. It
/// returns how many it made.
pub(crate) fn apply(api: &mut dyn Api, repository: &str, changes: &[Change]) -> Result<usize> {
    let mut made = 0;
    for change in changes.iter().take(CAP) {
        if made > 0 {
            api.pause(PACE);
        }
        let (method, path, body) = request(change);
        let answer = api
            .send(method, &format!("repos/{repository}/{path}"), &body)
            .map_err(|e| format!("{e} (after {made} of {} writes)", changes.len()))?;
        let number = Json::parse(&answer)
            .ok()
            .and_then(|a| a.get("number").and_then(Json::as_u64));
        match (change, number) {
            (Change::Create(want), Some(number)) => {
                println!(
                    "xtask: issues: created #{number} for TASKS item {}",
                    want.item
                );
            }
            (Change::Edit(edit), _) => {
                println!(
                    "xtask: issues: edited #{} (TASKS item {})",
                    edit.number, edit.item
                );
            }
            (Change::Create(want), None) => {
                println!(
                    "xtask: issues: created an issue for TASKS item {}",
                    want.item
                );
            }
        }
        made += 1;
    }
    Ok(made)
}

/// The `gh` preinstalled on GitHub's runner, as a client of the REST API: it reads the job's token
/// from `GH_TOKEN` itself, and this tool never holds one.
#[derive(Debug)]
pub(crate) struct Gh;

/// `gh`'s arguments for one request.
pub(crate) fn gh_arguments(method: Option<&str>, path: &str) -> Vec<String> {
    let mut arguments = vec!["api".to_string()];
    if let Some(method) = method {
        arguments.extend(["--method".to_string(), method.to_string()]);
    }
    arguments.push(path.to_string());
    if method.is_some() {
        arguments.extend(["--input".to_string(), "-".to_string()]);
    }
    arguments
}

impl Gh {
    fn run(arguments: &[String], input: Option<&str>) -> Result<String> {
        let mut child = Command::new("gh")
            .args(arguments)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start gh: {e}"))?;
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin
                .write_all(input.as_bytes())
                .map_err(|e| format!("cannot write to gh: {e}"))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("gh did not finish: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "gh {} failed ({}): {}",
                arguments.join(" "),
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        String::from_utf8(output.stdout)
            .map_err(|_| "gh answered with text that is not UTF-8".into())
    }
}

impl Api for Gh {
    fn get(&mut self, path: &str) -> Result<String> {
        Self::run(&gh_arguments(None, path), None)
    }

    fn send(&mut self, method: &str, path: &str, body: &str) -> Result<String> {
        Self::run(&gh_arguments(Some(method), path), Some(body))
    }

    fn pause(&mut self, how_long: Duration) {
        std::thread::sleep(how_long);
    }
}

// ------------------------------------------------------------------ the commands

fn backlog_text() -> Result<String> {
    let path = repo_root().join("docs/engineering/TASKS.md");
    std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn refusals(what: &str, problems: &[String]) -> String {
    format!(
        "{what}: the backlog cannot be planned:\n  {}",
        problems.join("\n  ")
    )
}

fn refused(problems: Vec<String>) -> String {
    refusals("issues (nothing was sent)", &problems)
}

/// The repository the dry run's links name: `GITHUB_REPOSITORY`, else the `origin` remote's
/// `github.com` URL, as `git config` gives it. Nothing is contacted.
fn dry_run_repository() -> Result<String> {
    if let Ok(repository) = std::env::var("GITHUB_REPOSITORY") {
        return Ok(repository);
    }
    let output = Command::new("git")
        .args(["config", "--get", "remote.origin.url"])
        .current_dir(repo_root())
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    remote_repository(&url).ok_or_else(|| {
        "the dry run names the repository from GITHUB_REPOSITORY or the `origin` remote, and found neither".into()
    })
}

/// `owner/name` from a `github.com` remote's URL.
pub(crate) fn remote_repository(url: &str) -> Option<String> {
    let path = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("git@github.com:"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    is_repository(path).then(|| path.to_string())
}

/// `cargo xtask issues`: the dry run. It prints every issue the first apply would create, as if
/// GitHub held none of this tool's issues, and sends nothing.
pub(crate) fn dry_run() -> Result {
    let text = backlog_text()?;
    let repository = dry_run_repository()?;
    let desired = desired(&text, &repository).map_err(refused)?;
    let changes = plan(&desired, &[]).map_err(refused)?;
    print!("{}", describe(&changes));
    let closed = desired
        .iter()
        .filter(|d| matches!(d.state, State::Closed(_)))
        .count();
    println!(
        "xtask: issues (the dry run; nothing was sent): {} items in TASKS.md, {closed} closed by `{CLOSED}`; the first apply would create {} issues, if GitHub held none of this tool's issues",
        desired.len(),
        changes.len()
    );
    Ok(())
}

/// The live modes' guard, given `GITHUB_ACTIONS` and `GITHUB_REPOSITORY`: GitHub Actions, and
/// the repository it names. It guards against a mistake and is no security boundary, since anyone
/// can set the variable; the repository variable `ORIGIN_ISSUES_APPLY` and the job's
/// `issues: write` are the boundaries.
pub(crate) fn guard(actions: Option<&str>, repository: Option<&str>) -> Result<String> {
    if actions != Some("true") {
        return Err("issues: --plan-live and --apply run only in the CI job (.github/workflows/issues.yml); \
                    a session runs only the dry run, `cargo xtask issues`"
            .into());
    }
    let repository = repository.ok_or("issues: GITHUB_REPOSITORY is not set")?;
    if !is_repository(repository) {
        return Err(format!(
            "issues: `{repository}` is not a repository's `owner/name`"
        ));
    }
    Ok(repository.to_string())
}

/// `--plan-live` and `--apply`: the plan against GitHub's issues, and, with `write`, the writes.
pub(crate) fn live(write: bool) -> Result {
    let actions = std::env::var("GITHUB_ACTIONS").ok();
    let repository = std::env::var("GITHUB_REPOSITORY").ok();
    let repository = guard(actions.as_deref(), repository.as_deref())?;
    let text = backlog_text()?;
    let desired = desired(&text, &repository).map_err(refused)?;
    let mut gh = Gh;
    let (listing, labels) = read_live(&mut gh, &repository)?;
    let changes = plan(&desired, &listing.ours).map_err(refused)?;
    let missing = missing_labels(&changes, &labels);
    if !missing.is_empty() {
        return Err(format!(
            "issues: GitHub has no label {}; a write naming one could create it, so nothing was sent",
            missing
                .iter()
                .map(|l| format!("`{l}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    print!("{}", describe(&changes));
    let line = format!(
        "{} generated issues on GitHub; {} pull requests and {} issues a person opened with the marker left alone; the plan: {}",
        listing.ours.len(),
        listing.pull_requests,
        listing.people_with_marker,
        summary(&changes)
    );
    println!("xtask: issues: {line}");
    step_summary(&changes, &line);
    if !write {
        println!("xtask: issues: the plan only; nothing was sent");
        return Ok(());
    }
    let made = apply(&mut gh, &repository, &changes)?;
    let left = changes.len() - made;
    println!(
        "xtask: issues: {made} writes made{}",
        if left > 0 {
            format!("; {left} left for the next run (at most {CAP} a run)")
        } else {
            String::new()
        }
    );
    Ok(())
}

/// The plan's counts and each change's title, in the job's summary page.
fn step_summary(changes: &[Change], line: &str) {
    let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") else {
        return;
    };
    let mut text = format!("### Issues from the backlog\n\n{line}\n\n");
    for change in changes {
        match change {
            Change::Create(want) => {
                let _ = writeln!(text, "- create: {}", want.title);
            }
            Change::Edit(edit) => {
                let _ = writeln!(
                    text,
                    "- edit #{} (TASKS {}): {}",
                    edit.number,
                    edit.item,
                    edit.why.join("; ")
                );
            }
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// `cargo xtask check`'s gate (ruling Q4): the dry run's planner on the tree's `TASKS.md`, so
/// that `main` never holds a backlog CI cannot plan, or text a public issue must not hold.
pub(crate) fn gate() -> Result {
    let text = backlog_text()?;
    let desired = desired(&text, GATE_REPOSITORY)
        .map_err(|p| refusals("issues gate (TASKS item 150)", &p))?;
    let closed = desired
        .iter()
        .filter(|d| matches!(d.state, State::Closed(_)))
        .count();
    println!(
        "xtask: issues gate (TASKS item 150): {} items in TASKS.md, {closed} closed by `{CLOSED}` and {} open; every title and body under GitHub's limits, with labels that exist, and naming no home folder's path, notes folder, address or key, nor any person or issue",
        desired.len(),
        desired.len() - closed
    );
    Ok(())
}

#[cfg(test)]
mod tests;
