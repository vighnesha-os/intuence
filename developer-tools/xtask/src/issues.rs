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
//!   - [`read_issues`] reads GitHub's list, and [`plan`] works out the difference;
//!   - [`live_with`] is the live modes' whole sequence, over an [`Api`].
//! - **The command around it is thin:**
//!   - `cargo xtask issues`, the dry run, reads only `TASKS.md`, starts no program and never
//!     touches GitHub. It prints every issue the first apply would create, as if GitHub held none
//!     of this tool's issues.
//!   - `--plan-live` reads GitHub's issues and labels and prints the plan against them.
//!   - `--apply` also writes it, then reads GitHub again and fails if a write did not stick.
//!
//!   Both live modes are the CI job `.github/workflows/issues.yml`'s. They reach GitHub's REST
//!   API through the `gh` preinstalled on GitHub's runner, used only as an API client that holds
//!   the job's own token. **No session ever runs `--plan-live` or `--apply`** (the coordinating
//!   session's ruling on Q1): the development Mac's `gh` holds the owner's login, and only the
//!   dry run is run there.
//! - **The live modes' guard** ([`guard`]) refuses outside GitHub Actions: `GITHUB_ACTIONS` must
//!   be `true`, `GITHUB_REPOSITORY` must name a repository, `GH_TOKEN` must hold an Actions
//!   installation token (it starts `ghs_`; nothing else of it is read), and `GH_HOST` must be
//!   unset, so that `gh` never falls back to a stored login. It guards against a mistake. It is
//!   no security boundary: anyone can set those variables.
//! - **The boundaries** are these:
//!   - the repository variable `INTUENCE_ISSUES_APPLY`, which only the owner sets, without which
//!     the apply job does not run;
//!   - that job's `issues: write`, the only write permission it holds;
//!   - the workflow file itself.
//!
//!   A branch's copy of the workflow, run by a push or by hand, could grant itself more.
//!   [`gate`] therefore holds the file on `main` to its triggers, permissions and conditions
//!   ([`workflow_problems`]), and who may push and dispatch stays the owner's.
//! - **What it touches.** An issue is this tool's own when its body starts with [`MARKER`] and
//!   its author is the workflow's bot ([`BOT`]). A body of the bot's that starts with
//!   [`EARLIER_MARKER`], the marker from before the product's rename, is its own too; the plan
//!   edits that body to start with [`MARKER`], and nothing writes the earlier marker (TASKS item
//!   300). It creates, edits, closes and reopens only those:
//!   - an issue a person opened is never edited or closed, even one that carries the marker;
//!   - it only ever adds its label, through the endpoint that adds, keeping any a person set;
//!   - one of its issues closed as a duplicate is left alone;
//!   - it never writes `TASKS.md`, and creates no label, milestone or comment.
//!
//!   An issue of the bot's whose title starts `TASKS ` but whose marker is gone refuses the plan,
//!   rather than being taken for a person's and doubled.
//! - **Idempotent.** A body holds only the item's text and the generator's fixed lines: no
//!   commit, date, line number or repository name (the link to `TASKS.md` is relative). So a
//!   second run against what the first wrote plans nothing, and `--apply` checks that it does:
//!   it reads GitHub back up to [`READINGS`] times, [`PACE`] apart, and fails if a write it made is
//!   still missing from the last reading (TASKS item 271: GitHub's list can lag behind a write).
//!   A write the list still leaves out is read again directly, by its issue's number, which is
//!   not the list and was not seen to lag: observed, not documented ([`read_back`]; TASKS item
//!   283).
//! - **Never twice.** No run creates an issue for an item while one of this tool's issues for it
//!   exists, open, or closed other than as a duplicate. GitHub's list can leave out an issue made
//!   seconds before, so each live run first reads directly the numbers past the highest the list
//!   shows, until [`NOT_FOUND_IN_A_ROW`] in a row do not exist ([`read_past_the_list`]; TASKS
//!   item 283).
//! - **One run at a time, the newest.** The workflow runs one at a time, and `--apply` writes
//!   only while its commit is still `main`'s tip, so an older run can never undo a newer one.
//! - **Paced:** one write every [`PACE`], at most [`CAP`] a run, stopping at the first error. The
//!   rest waits for the next run: the next push to `main`, or a run of the workflow by hand. The
//!   figures follow GitHub's REST documentation, read on 2026-11-29 ("Rate limits for the REST
//!   API" and "Best practices for using the REST API"):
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
use super::process_tree::Running;
use super::{Result, repo_root};

/// The first bytes of every generated issue's body, then the item's number and [`MARKER_END`].
/// It names no product (owner item 528 (5); TASKS item 300).
pub(crate) const MARKER: &str = "<!-- tasks-issue v1 item=";
const MARKER_END: &str = " -->";

/// The marker the generated issues carried before the product's rename (TASKS items 263 and
/// 300), read and never written. A bot's issue whose body starts with it is this tool's own, as
/// with [`MARKER`], and the plan edits its body to start with [`MARKER`]: after the first
/// `--apply` that reaches them all, it is left only on issues the plan does not edit, such as
/// one closed as a duplicate. A person's issue that carries it is left alone, as with [`MARKER`].
pub(crate) const EARLIER_MARKER: &str = "<!-- origin-tasks-issue v1 item=";

/// The author of every issue the CI job writes with the workflow's own token.
pub(crate) const BOT: &str = "github-actions[bot]";

/// The labels this tool may set: labels that exist on GitHub (owner item 371). Every generated
/// issue carries `task` alone (ruling Q6). A label joins this list in the change that creates it
/// on GitHub; the tool itself never creates one.
pub(crate) const LABELS: &[&str] = &["task"];

/// The backlog's list, the closed list, and where the workflow lives.
const BACKLOG: &str = "## Next, in order";
const CLOSED: &str = "## Closed items";
const CLOSED_HEADER: &str = "| Item | Closed | Where |";
const WORKFLOW: &str = ".github/workflows/issues.yml";

/// GitHub's limits on an issue's title and body, in characters. The REST pages read on
/// 2026-11-29 state neither; these are the limits GitHub's own interface and errors give.
const TITLE_LIMIT: usize = 256;
const BODY_LIMIT: usize = 65_536;

/// The pause between two writes, and the most writes in one run.
pub(crate) const PACE: Duration = Duration::from_secs(3);
pub(crate) const CAP: usize = 150;

/// How many times `--apply` reads GitHub back after its last write, each after a pause of
/// [`PACE`], before it calls a write that is still missing lost (TASKS item 271). On 2026-12-05
/// the first run by hand created all 130 issues, and its one reading, made at once, missed the last
/// two; GitHub's list showed both a minute later, each once. A write that is missing from every
/// reading still fails the run.
///
/// TASKS item 283 made it three. Main's runs of 2026-12-06 and 2026-12-07 read GitHub's list back
/// 1.4 to 1.6 s after their last write, once, and each went red on the issues just created: one
/// of them had been made 4.6 s before the reading. Each reading now also reads directly, by number,
/// every issue the list still leaves out, so the list's lag alone no longer fails a run. The
/// readings are for an issue whose number GitHub's answer did not give: three readings
/// [`PACE`] apart reach 9 s after the last write.
pub(crate) const READINGS: usize = 3;

/// How many issue numbers past the highest GitHub's list shows a live run reads one by one, at
/// most, before it plans, looking for issues the list leaves out (TASKS item 283). If the last of
/// them is a live issue or pull request, the list lags too far behind to plan against, and the run
/// refuses before it writes.
pub(crate) const PROBES: u64 = 30;

/// How many numbers in a row must not exist before the search past the list ends (TASKS item 283,
/// the review's ruling R1). One is not enough: a discussion shares issues' numbers, and a
/// discussion's number, or a hidden issue's, may answer 404 as one never made does.
pub(crate) const NOT_FOUND_IN_A_ROW: u32 = 3;

/// The most pages of 100 read from a listing before the run refuses: 10,000 entries.
pub(crate) const PAGES: usize = 100;
const PER_PAGE: usize = 100;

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

/// `text` as a number: digits only, with no sign and no leading zero.
fn strict_number(text: &str) -> Option<u32> {
    let plain = !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    if plain { text.parse().ok() } else { None }
}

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

/// The items of `text` (`TASKS.md`), by number. A block ends at the first line that is neither
/// blank nor indented, so an unindented paragraph between items belongs to none.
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
            if let Some((first, _)) = item.block.first() {
                problems.push(format!(
                    "TASKS item {number} has two numbered lines (TASKS.md lines {first} and {number_of_line})"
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
    let (number, _) = line.split_once(". ")?;
    strict_number(number)
}

/// The items an entry's heading names: the numbers before its first `. `, joined by `, ` or
/// ` and ` (`76 and 80`, `75, 77 and 81`). A step's heading names its item alone (`143, step 3`).
/// A named task's (`18a`, `S3-6`) names none, and so does a heading that opens with a figure
/// (`1.5 GHz …`).
pub(crate) fn entry_numbers(heading: &str) -> Vec<u32> {
    let Some((lead, _)) = heading.split_once(". ") else {
        return Vec::new();
    };
    let mut numbers = Vec::new();
    let mut rest = lead;
    loop {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return numbers;
        }
        let Some(number) = rest.get(..digits).and_then(strict_number) else {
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
    let sections: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| **l == CLOSED)
        .map(|(i, _)| i)
        .collect();
    let start = match sections.as_slice() {
        [] => return Err(vec![format!("TASKS.md has no `{CLOSED}` section")]),
        [start] => *start,
        [_, second, ..] => {
            return Err(vec![format!(
                "TASKS.md has a second `{CLOSED}` section (line {}); only one is read",
                second + 1
            )]);
        }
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
        let Some(number) = strict_number(item) else {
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

/// Every item's issue, from `text` (`TASKS.md`). It refuses, naming every problem: a backlog or
/// closed list it cannot read, a closed row for no item, an item with no title, a label not in
/// [`LABELS`], private text, and a body over GitHub's limit.
pub(crate) fn desired(text: &str) -> std::result::Result<Vec<Desired>, Vec<String>> {
    let mut problems = Vec::new();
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
        let body = body(number, item);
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

/// The body's fixed lines, after the marker. The link is relative, from the issue's page to
/// `TASKS.md` on `main`, so that the body names no repository.
pub(crate) const PREAMBLE: &str = "_Generated from [`docs/engineering/TASKS.md`](../blob/main/docs/engineering/TASKS.md) by `cargo xtask issues` (TASKS item 150). The backlog is the record (CLAUDE.md §79; owner item 367): an edit to this title or text is overwritten at the next push to `main`. Comments are not touched._";

/// The issue's body: the marker, the generator's fixed lines, the item's entries and its text,
/// with `<` outside code written `&lt;` so that GitHub keeps it.
pub(crate) fn body(number: u32, item: &Item) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{MARKER}{number}{MARKER_END}");
    out.push_str(PREAMBLE);
    out.push_str("\n\n");
    if item.entries.is_empty() {
        out.push_str("**Its entries in `TASKS.md`:** none.\n");
    } else {
        out.push_str("**Its entries in `TASKS.md`:**\n");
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
    let mut fence = None;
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

/// A fence's opening, as CommonMark has it: three or more backticks or tildes, and for backticks
/// an info string without one. Its character and length.
fn fence_opening(line: &str) -> Option<(u8, usize)> {
    let trimmed = line.trim_start();
    let first = *trimmed.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let run = trimmed.bytes().take_while(|b| *b == first).count();
    if run < 3 || (first == b'`' && trimmed[run..].contains('`')) {
        return None;
    }
    Some((first, run))
}

/// `line` cut into parts outside code (`false`) and inside it (`true`): inline code spans, and
/// the lines of a fenced block, whose opening `fence` carries from line to line. A fence closes
/// on a line of its own character, at least as long, and nothing else.
fn segments<'a>(line: &'a str, fence: &mut Option<(u8, usize)>) -> Vec<(bool, &'a str)> {
    if let Some((character, length)) = *fence {
        let trimmed = line.trim();
        let run = trimmed.bytes().take_while(|b| *b == character).count();
        if run >= length && run == trimmed.len() {
            *fence = None;
        }
        return vec![(true, line)];
    }
    if let Some(opening) = fence_opening(line) {
        *fence = Some(opening);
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
    for (at, line) in item.block.iter().chain(item.entries.iter()) {
        for what in private_kinds(line) {
            problems.push(format!(
                "TASKS item {number}'s text names {what} (TASKS.md line {at}); its issue would be public"
            ));
        }
    }
    problems
}

/// The kinds of private or outward-facing text in `line`. Everything is judged on the raw line,
/// code included: a code span the scanner and GitHub saw differently must not hide a mention.
pub(crate) fn private_kinds(line: &str) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    if home_path(line) {
        kinds.push("a home folder's path with an account in it");
    }
    let lower = line.to_ascii_lowercase();
    if lower.contains("side-session-notes")
        || lower.contains("application support/claude")
        || hex_after(line, "local_", 8)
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
    if mention(line) {
        kinds.push("an `@` mention, which notifies a person");
    }
    if reference(line) {
        kinds.push("a reference GitHub links to an issue or pull request");
    }
    if entity(&lower) {
        kinds.push(
            "an HTML character reference, which GitHub may decode into a mention or a reference",
        );
    }
    kinds
}

/// A home folder's path naming an account: `/Users/<x>`, `/home/<x>`, `\Users\<x>` (in any
/// case), or the dash-encoded `-Users-<x>-` and `-home-<x>-` that open a path component in Claude
/// Code's own folders (`projects/-Users-<x>-…`), where `<x>` is not a placeholder. A dash inside
/// a word (`non-users-list`) opens no path.
fn home_path(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let bytes = line.as_bytes();
    for (marker, ends) in [
        ("/users/", "/\\"),
        ("/home/", "/\\"),
        ("\\users\\", "/\\"),
        ("-users-", "-/"),
        ("-home-", "-/"),
    ] {
        let mut from = 0;
        while let Some(found) = lower[from..].find(marker) {
            let at = from + found;
            let start = at + marker.len();
            let inside_a_word = marker.starts_with('-')
                && !(at == 0 || matches!(bytes[at - 1], b'/' | b' ' | b'`' | b'(' | b'\''));
            if inside_a_word {
                from = start;
                continue;
            }
            let after = &line[start..];
            let end = after
                .find(|c: char| ends.contains(c) || c.is_whitespace() || "`'\")],;".contains(c))
                .unwrap_or(after.len());
            if !PLACEHOLDERS.contains(&&after[..end]) {
                return true;
            }
            from = start;
        }
    }
    false
}

/// `prefix` followed by at least `length` hexadecimal digits.
fn hex_after(line: &str, prefix: &str, length: usize) -> bool {
    line.match_indices(prefix).any(|(at, _)| {
        line[at + prefix.len()..]
            .bytes()
            .take_while(u8::is_ascii_hexdigit)
            .count()
            >= length
    })
}

fn is_local_part(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"._%+-".contains(&b)
}

/// `local@domain.tld`.
pub(crate) fn email(line: &str) -> bool {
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

/// The shapes of keys and tokens: a PEM private key, GitHub's tokens, and other services' keys.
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
    let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-';
    ["ghp_", "gho_", "ghs_", "ghu_", "ghr_"]
        .iter()
        .any(|p| after(p, 20, u8::is_ascii_alphanumeric))
        || after("AKIA", 16, |b| b.is_ascii_uppercase() || b.is_ascii_digit())
        || after("AIza", 30, word)
        || after("sk-ant-", 20, word)
        || after("glpat-", 20, word)
        || ["xoxa-", "xoxb-", "xoxp-"]
            .iter()
            .any(|p| after(p, 10, word))
}

/// `@name`, not after a letter, digit or `_`: GitHub notifies `name`. An email's `@` comes after
/// its local part, and is no mention.
fn mention(line: &str) -> bool {
    let bytes = line.as_bytes();
    bytes.iter().enumerate().any(|(at, b)| {
        *b == b'@'
            && (at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_'))
            && bytes.get(at + 1).is_some_and(u8::is_ascii_alphanumeric)
    })
}

/// What GitHub turns into a link to an issue or pull request: `#12`, `owner/repo#12`, `GH-12`,
/// and a URL of an issue or pull request on github.com.
fn reference(line: &str) -> bool {
    let bytes = line.as_bytes();
    let hash = bytes.iter().enumerate().any(|(at, b)| {
        *b == b'#'
            && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)
            && (at == 0 || bytes[at - 1] != b'&')
    });
    let gh = line.match_indices("GH-").any(|(at, _)| {
        (at == 0 || !bytes[at - 1].is_ascii_alphanumeric())
            && bytes.get(at + 3).is_some_and(u8::is_ascii_digit)
    });
    let url = line.match_indices("github.com/").any(|(at, _)| {
        let path = line[at..].split_whitespace().next().unwrap_or_default();
        path.contains("/issues/") || path.contains("/pull/")
    });
    hash || gh || url
}

/// An HTML character reference that can stand for `@` or `#`: any numeric one (`&#64;`,
/// `&#x23;`), and the named `&commat;` and `&num;`. `lower` is the line in lower case.
fn entity(lower: &str) -> bool {
    lower.contains("&#") || lower.contains("&commat;") || lower.contains("&num;")
}

// ------------------------------------------------------------------ GitHub's issues

/// An issue on GitHub that this tool made: a body that starts with [`MARKER`] or
/// [`EARLIER_MARKER`], and [`BOT`] its author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Existing {
    pub(crate) number: u64,
    pub(crate) item: u32,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) open: bool,
    pub(crate) labels: Vec<String>,
    /// Its body starts with [`EARLIER_MARKER`].
    pub(crate) earlier: bool,
}

/// What a listing of a repository's issues holds: this tool's issues, and what it left alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    pub(crate) ours: Vec<Existing>,
    /// Issues a person opened that carry the marker, or the earlier one.
    pub(crate) people_with_marker: usize,
    /// Pull requests, which the issues endpoint also returns.
    pub(crate) pull_requests: usize,
    /// This tool's issues closed as duplicates.
    pub(crate) duplicates: usize,
    /// The bot's issues whose title starts `TASKS ` and whose marker is gone.
    pub(crate) unmarked: Vec<u64>,
    /// Every issue number read, so that an entry a page repeats is read once.
    pub(crate) seen: BTreeSet<u64>,
}

/// The item a body's marker names.
fn marker_item(body: &str) -> Option<u32> {
    item_after(body, MARKER)
}

/// The item the marker from before the rename names, in a body that starts with it.
fn earlier_marker_item(body: &str) -> Option<u32> {
    item_after(body, EARLIER_MARKER)
}

/// The item that `marker`, at the start of `body`, names.
fn item_after(body: &str, marker: &str) -> Option<u32> {
    let rest = body.strip_prefix(marker)?;
    let (number, _) = rest.split_once(MARKER_END)?;
    strict_number(number)
}

/// Reads one page of `GET /repos/{repository}/issues`. It skips pull requests (an object under
/// `pull_request`), an entry an earlier page held, and this tool's issues closed as duplicates.
pub(crate) fn read_issues(page: &str, listing: &mut Listing) -> Result<usize> {
    let value = Json::parse(page).map_err(|e| format!("GitHub's list of issues: {e}"))?;
    let entries = value
        .as_array()
        .ok_or("GitHub's list of issues is not an array")?;
    for entry in entries {
        read_entry(entry, listing)?;
    }
    Ok(entries.len())
}

/// Reads one issue into `listing`, as an entry of GitHub's list or as the answer to
/// `GET /repos/{repository}/issues/{number}` gives it, by [`read_issues`]' rules.
fn read_entry(entry: &Json, listing: &mut Listing) -> Result {
    let number = entry
        .get("number")
        .and_then(Json::as_u64)
        .ok_or("an issue from GitHub without a number")?;
    if !listing.seen.insert(number) {
        return Ok(());
    }
    if matches!(entry.get("pull_request"), Some(Json::Object(_))) {
        listing.pull_requests += 1;
        return Ok(());
    }
    let body = match entry.get("body") {
        Some(Json::String(body)) => body.as_str(),
        _ => "",
    };
    let author = entry
        .get("user")
        .and_then(|u| u.get("login"))
        .and_then(Json::as_str)
        .unwrap_or("");
    let title = entry
        .get("title")
        .and_then(Json::as_str)
        .ok_or_else(|| format!("issue {number} from GitHub without a title"))?;
    let (item, earlier) = match (marker_item(body), earlier_marker_item(body)) {
        (Some(item), _) => (item, false),
        (None, Some(item)) => (item, true),
        (None, None) => {
            if author == BOT && title.starts_with("TASKS ") {
                listing.unmarked.push(number);
            }
            return Ok(());
        }
    };
    if author != BOT {
        listing.people_with_marker += 1;
        return Ok(());
    }
    let open = match entry.get("state").and_then(Json::as_str) {
        Some("open") => true,
        Some("closed") => false,
        _ => return Err(format!("issue {number} from GitHub with no state")),
    };
    if !open && entry.get("state_reason").and_then(Json::as_str) == Some("duplicate") {
        listing.duplicates += 1;
        return Ok(());
    }
    let labels = entry
        .get("labels")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|l| match l {
            Json::String(name) => Some(name.clone()),
            _ => l.get("name").and_then(Json::as_str).map(str::to_string),
        })
        .collect();
    listing.ours.push(Existing {
        number,
        item,
        title: title.to_string(),
        body: body.to_string(),
        open,
        labels,
        earlier,
    });
    Ok(())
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
    /// A new issue for an open item.
    Create(Desired),
    /// One of this tool's issues: its title, body or state.
    Edit(Edit),
    /// Labels added to one of this tool's issues, through the endpoint that only adds.
    Label {
        number: u64,
        item: u32,
        add: Vec<String>,
    },
}

impl Change {
    fn item(&self) -> u32 {
        match self {
            Self::Create(want) => want.item,
            Self::Edit(edit) => edit.item,
            Self::Label { item, .. } => *item,
        }
    }
}

/// The fields of one of this tool's issues that change, and why.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) number: u64,
    pub(crate) item: u32,
    pub(crate) title: Option<String>,
    pub(crate) body: Option<String>,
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
                "TASKS item {item} has {} generated issues ({}): close all but one as a duplicate, which this tool then leaves alone, and run again",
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
            let marked = match issue.body.strip_prefix(EARLIER_MARKER) {
                Some(rest) => {
                    edit.why
                        .push("its marker is the one from before the rename (TASKS item 300)");
                    format!("{MARKER}{rest}")
                }
                None => issue.body.clone(),
            };
            if normal(&marked) != normal(&want.body) {
                edit.why.push("its text changed in TASKS.md");
            }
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
        let add: Vec<String> = want
            .labels
            .iter()
            .filter(|l| !issue.labels.iter().any(|h| h.eq_ignore_ascii_case(l)))
            .cloned()
            .collect();
        if !add.is_empty() {
            edits.push(Change::Label {
                number: issue.number,
                item: want.item,
                add,
            });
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
        Change::Label { number, add, .. } => (
            "POST",
            format!("issues/{number}/labels"),
            Json::Object(vec![("labels".into(), strings(add))]).to_text(),
        ),
    }
}

/// The plan as text, for the log: each change in full.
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
                if let Some(body) = &edit.body {
                    let _ = writeln!(
                        out,
                        "--- body ---\n{body}--- end of TASKS {} ---",
                        edit.item
                    );
                }
                out.push('\n');
            }
            Change::Label { number, item, add } => {
                let _ = writeln!(
                    out,
                    "=== label: #{number} (TASKS {item}) ===\nadd: {}\n",
                    add.join(", ")
                );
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
    let labels = changes
        .iter()
        .filter(|c| matches!(c, Change::Label { .. }))
        .count();
    let edits: Vec<&Edit> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Edit(edit) => Some(edit),
            _ => None,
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
        "{creates} to create, {} to edit ({closes} closing, {reopens} reopening), {labels} to label",
        edits.len()
    )
}

// ------------------------------------------------------------------ GitHub's API

/// What `GET /repos/{repository}/issues/{number}` finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// The issue or pull request, as JSON.
    Found(String),
    /// No issue has the number yet: GitHub answers 404.
    NotFound,
    /// The issue was deleted: GitHub answers 410.
    Gone,
}

/// GitHub's REST API, as the live modes reach it: through `gh api` in CI ([`Gh`]), and through a
/// fake in the host tests.
pub(crate) trait Api {
    /// `GET` a path under `https://api.github.com/`, and its JSON.
    fn get(&mut self, path: &str) -> Result<String>;
    /// `GET` one issue, `repos/{repository}/issues/{number}`. Unlike the list, it was seen to show
    /// an issue as soon as it was made: observed, not documented (TASKS item 283).
    fn find(&mut self, path: &str) -> Result<Lookup>;
    /// `method` with a JSON body, and the JSON answered.
    fn send(&mut self, method: &str, path: &str, body: &str) -> Result<String>;
    /// Waits between two writes.
    fn pause(&mut self, how_long: Duration);
}

/// Every page of a listing: `path` and `per_page=100&page=n`, until a page holds fewer than
/// 100, and no more than [`PAGES`] pages.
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

/// Issue `number` of `repository` as [`Api::find`] found it, or `None` if the answer is for
/// another number or another repository, as for an issue moved away.
fn one_issue(text: &str, number: u64, repository: &str) -> Result<Option<Json>> {
    let entry = Json::parse(text).map_err(|e| format!("GitHub's issue {number}: {e}"))?;
    let home = format!("https://api.github.com/repos/{repository}");
    let ours = entry
        .get("repository_url")
        .and_then(Json::as_str)
        .is_some_and(|url| url.eq_ignore_ascii_case(&home));
    Ok((ours && entry.get("number").and_then(Json::as_u64) == Some(number)).then_some(entry))
}

/// The issues GitHub's list left out (TASKS item 283). The list can lag behind an issue made
/// seconds before, and an issue it leaves out would be made again. Issue numbers are given in
/// order, and pull requests and discussions share them, so this reads directly each number past
/// the highest the list shows. It ends after [`NOT_FOUND_IN_A_ROW`] numbers in a row that do not
/// exist, and passes over a deleted or moved one. What it finds joins `listing`, by
/// [`read_issues`]' rules, and it returns their numbers. Any other failure ends the run, before it
/// writes. It reads at most [`PROBES`] numbers. Only if the last of them is a live issue or pull
/// request does it refuse; one that is deleted, moved or not there ends it as the end of the
/// numbers does (the review's rulings R1 and R2).
pub(crate) fn read_past_the_list(
    api: &mut dyn Api,
    repository: &str,
    listing: &mut Listing,
) -> Result<Vec<u64>> {
    let highest = listing.seen.last().copied().unwrap_or(0);
    let last = highest.checked_add(PROBES).ok_or_else(|| {
        format!("issues: GitHub's list shows an issue numbered #{highest}, too high to read past, and nothing was sent")
    })?;
    let mut found = Vec::new();
    let (mut missing, mut live) = (0, false);
    for number in highest + 1..=last {
        live = false;
        match api.find(&format!("repos/{repository}/issues/{number}"))? {
            Lookup::NotFound => {
                missing += 1;
                if missing == NOT_FOUND_IN_A_ROW {
                    return Ok(found);
                }
            }
            Lookup::Gone => missing = 0,
            Lookup::Found(text) => {
                missing = 0;
                if let Some(entry) = one_issue(&text, number, repository)? {
                    read_entry(&entry, listing)?;
                    found.push(number);
                    live = true;
                }
            }
        }
    }
    if live {
        return Err(format!(
            "issues: GitHub's list shows issues up to #{highest}, and #{last}, the last of the {PROBES} numbers read after it, still exists: the list lags too far behind to plan against, and nothing was sent"
        ));
    }
    Ok(found)
}

/// GitHub's issues in `repository`, open and closed, oldest first (so that an issue opened while
/// the pages are read joins the end, and moves no other), and its labels.
pub(crate) fn read_live(
    api: &mut dyn Api,
    repository: &str,
) -> Result<(Listing, BTreeSet<String>)> {
    let mut listing = Listing::default();
    read_pages(
        api,
        &format!("repos/{repository}/issues?state=all&sort=created&direction=asc&"),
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
            Change::Label { add, .. } => Some(add),
            Change::Edit(_) => None,
        };
        used.extend(names.into_iter().flatten().map(String::as_str));
    }
    used.into_iter()
        .filter(|l| !labels.contains(*l))
        .map(str::to_string)
        .collect()
}

/// Makes the changes, [`PACE`] apart, at most [`CAP`] of them, stopping at the first error. It
/// returns the items it wrote to, each with the number of the issue written, if GitHub's answer to
/// a create gave one.
pub(crate) fn apply(
    api: &mut dyn Api,
    repository: &str,
    changes: &[Change],
) -> Result<BTreeMap<u32, Option<u64>>> {
    let mut written = BTreeMap::new();
    let runs = changes.len().min(CAP);
    for (made, change) in changes.iter().take(CAP).enumerate() {
        if made > 0 {
            api.pause(PACE);
        }
        let (method, path, body) = request(change);
        let answer = api
            .send(method, &format!("repos/{repository}/{path}"), &body)
            .map_err(|e| format!("{e} (after {made} of the {runs} writes this run makes)"))?;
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
            (Change::Create(want), None) => {
                println!(
                    "xtask: issues: created an issue for TASKS item {}",
                    want.item
                );
            }
            (Change::Edit(edit), _) => {
                println!(
                    "xtask: issues: edited #{} (TASKS item {})",
                    edit.number, edit.item
                );
            }
            (Change::Label { number, item, .. }, _) => {
                println!("xtask: issues: labelled #{number} (TASKS item {item})");
            }
        }
        let issue = match change {
            Change::Create(_) => number,
            Change::Edit(edit) => Some(edit.number),
            Change::Label { number, .. } => Some(*number),
        };
        written.insert(change.item(), issue);
    }
    Ok(written)
}

/// The commit `main` points at, from `GET /repos/{repository}/git/ref/heads/main`.
fn main_tip(api: &mut dyn Api, repository: &str) -> Result<String> {
    let answer = api.get(&format!("repos/{repository}/git/ref/heads/main"))?;
    Json::parse(&answer)
        .ok()
        .and_then(|a| {
            a.get("object")
                .and_then(|o| o.get("sha"))
                .and_then(Json::as_str)
                .map(str::to_string)
        })
        .ok_or_else(|| "GitHub's answer for `main` holds no commit".into())
}

/// What one live run did, for the log and the job's summary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) changes: Vec<Change>,
    pub(crate) line: String,
    pub(crate) written: BTreeSet<u32>,
}

/// The items of `written` that a plan of `desired` against `ours` would write again.
fn unkept_in(
    desired: &[Desired],
    ours: &[Existing],
    written: &BTreeMap<u32, Option<u64>>,
) -> Result<BTreeSet<u32>> {
    Ok(plan(desired, ours)
        .map_err(refused)?
        .iter()
        .map(Change::item)
        .filter(|item| written.contains_key(item))
        .collect())
}

/// The items of `written` that GitHub does not show as written: after a pause of [`PACE`], it reads
/// GitHub's issues and plans `desired` against them, up to [`READINGS`] times, and stops at the
/// first reading that shows every write (TASKS item 271). In each reading, an issue written that
/// the list still leaves out or shows unchanged is read again directly, by its number, and that
/// reading stands in for the list's (TASKS item 283). What it returns is the last reading's.
fn read_back(
    api: &mut dyn Api,
    repository: &str,
    desired: &[Desired],
    written: &BTreeMap<u32, Option<u64>>,
) -> Result<BTreeSet<u32>> {
    let mut unkept: BTreeSet<u32> = written.keys().copied().collect();
    for _ in 0..READINGS {
        if unkept.is_empty() {
            break;
        }
        api.pause(PACE);
        let (mut after, _) = read_live(api, repository)?;
        unkept = unkept_in(desired, &after.ours, written)?;
        let numbers: BTreeSet<u64> = unkept
            .iter()
            .filter_map(|item| written.get(item).copied().flatten())
            .collect();
        for &number in &numbers {
            let mut direct = Listing::default();
            if let Lookup::Found(text) = api.find(&format!("repos/{repository}/issues/{number}"))?
                && let Some(entry) = one_issue(&text, number, repository)?
            {
                read_entry(&entry, &mut direct)?;
            }
            after.ours.retain(|issue| issue.number != number);
            after.ours.extend(direct.ours);
        }
        if numbers.is_empty() {
            continue;
        }
        unkept = unkept_in(desired, &after.ours, written)?;
        let named = |numbers: &mut dyn Iterator<Item = u64>| {
            numbers
                .map(|n| format!("#{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let lacking: Vec<u64> = unkept
            .iter()
            .filter_map(|item| written.get(item).copied().flatten())
            .collect();
        let numberless = unkept.len() - lacking.len();
        println!(
            "xtask: issues: GitHub's list did not show what was written to {}; read directly, {}{}",
            named(&mut numbers.iter().copied()),
            if lacking.is_empty() {
                "each holds it".to_string()
            } else {
                format!("{} do not hold it", named(&mut lacking.into_iter()))
            },
            if numberless > 0 {
                format!("; {numberless} written with no number in GitHub's answer rest on the list")
            } else {
                String::new()
            }
        );
    }
    Ok(unkept)
}

/// The live modes' whole sequence over `api`: plan `text` against GitHub's issues, refuse a
/// listing it cannot trust and labels GitHub lacks, and with `head` (the run's commit, `--apply`)
/// write the plan while `head` is still `main`'s tip, then read and plan again ([`read_back`])
/// and fail if a write did not stick.
pub(crate) fn live_with(
    api: &mut dyn Api,
    repository: &str,
    text: &str,
    head: Option<&str>,
) -> Result<Report> {
    let desired = desired(text).map_err(refused)?;
    let (mut listing, labels) = read_live(api, repository)?;
    let past = read_past_the_list(api, repository, &mut listing)?;
    if !past.is_empty() {
        let shown: Vec<String> = past.iter().map(|n| format!("#{n}")).collect();
        println!(
            "xtask: issues: GitHub's list left out {}; read directly, they join the plan",
            shown.join(", ")
        );
    }
    if !listing.unmarked.is_empty() {
        let numbers: Vec<String> = listing.unmarked.iter().map(|n| format!("#{n}")).collect();
        return Err(format!(
            "issues: the bot's issues {} have a TASKS title and no marker, as if a person edited it out; put the marker back, or close them as duplicates, and nothing was sent",
            numbers.join(", ")
        ));
    }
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
    let line = format!(
        "{} generated issues on GitHub ({} with the marker from before the rename); left alone: {} pull requests, {} issues a person opened with the marker, {} closed as duplicates; the plan: {}",
        listing.ours.len(),
        listing.ours.iter().filter(|i| i.earlier).count(),
        listing.pull_requests,
        listing.people_with_marker,
        listing.duplicates,
        summary(&changes)
    );
    let Some(head) = head else {
        return Ok(Report {
            changes,
            line,
            written: BTreeSet::new(),
        });
    };
    let tip = main_tip(api, repository)?;
    if tip != head {
        return Err(format!(
            "issues: main has moved on from this run's commit; the newer run writes, and nothing was sent (main is at {}, this run at {})",
            tip.get(..12).unwrap_or(tip.as_str()),
            head.get(..12).unwrap_or(head)
        ));
    }
    let written = apply(api, repository, &changes)?;
    let unkept = read_back(api, repository, &desired, &written)?;
    if !unkept.is_empty() {
        let items: Vec<String> = unkept.iter().map(u32::to_string).collect();
        return Err(format!(
            "issues: GitHub did not keep what was written for TASKS items {}, in {READINGS} readings {} s apart, each with a direct read of the issues the list left out: the next run would write them again",
            items.join(", "),
            PACE.as_secs()
        ));
    }
    Ok(Report {
        changes,
        line,
        written: written.into_keys().collect(),
    })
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
        let shown = format!("gh {}", arguments.join(" "));
        run_gh(Command::new("gh").args(arguments), &shown, input)
    }
}

/// Runs `command`, shown as `shown`, with `input` on its standard input, and gives its output.
///
/// If the input cannot all be written, `gh` has most often ended already, and its own words say
/// why. So it is still read to its end and waited for, with its input closed, and the error gives
/// the write's failure, its status and its words, even if it exits 0: what it did not take is not
/// sent (TASKS item 222). It is not killed, which could cut a request to GitHub in half. There is
/// no time limit, and nothing is read before all of `input` is written.
fn run_gh(command: &mut Command, shown: &str, input: Option<&str>) -> Result<String> {
    let child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start gh: {e}"))?;
    let mut running = Running::new(child, shown);
    let written = match (input, running.child().stdin.take()) {
        // `stdin` is dropped, and so closed, at the end of this arm, whether the write failed.
        (Some(input), Some(mut stdin)) => stdin.write_all(input.as_bytes()),
        _ => Ok(()),
    };
    let output = running.output()?;
    let said = String::from_utf8_lossy(&output.stderr);
    let said = said.trim();
    if let Err(e) = written {
        return Err(format!(
            "cannot write to gh: {e}; {shown} ended ({}): {said}",
            output.status
        ));
    }
    if !output.status.success() {
        return Err(format!("{shown} failed ({}): {said}", output.status));
    }
    String::from_utf8(output.stdout).map_err(|_| "gh answered with text that is not UTF-8".into())
}

/// What a failed `gh api` GET says GitHub answered, from the end of its error: `gh` ends its
/// words with the status, "gh: Not Found (HTTP 404)" (seen with gh 2.103.3 on 2026-12-07). `None`
/// for any other failure, which stays an error.
pub(crate) fn lookup_failure(error: &str) -> Option<Lookup> {
    let error = error.trim_end();
    if error.ends_with("(HTTP 404)") {
        Some(Lookup::NotFound)
    } else if error.ends_with("(HTTP 410)") {
        Some(Lookup::Gone)
    } else {
        None
    }
}

impl Api for Gh {
    fn get(&mut self, path: &str) -> Result<String> {
        Self::run(&gh_arguments(None, path), None)
    }

    fn find(&mut self, path: &str) -> Result<Lookup> {
        match self.get(path) {
            Ok(text) => Ok(Lookup::Found(text)),
            Err(error) => lookup_failure(&error).ok_or(error),
        }
    }

    fn send(&mut self, method: &str, path: &str, body: &str) -> Result<String> {
        Self::run(&gh_arguments(Some(method), path), Some(body))
    }

    fn pause(&mut self, how_long: Duration) {
        std::thread::sleep(how_long);
    }
}

// ------------------------------------------------------------------ the workflow

/// The workflow's lines that must stand as they are, each with what it holds.
const WORKFLOW_LINES: &[(&str, &str)] = &[
    (
        "on:\n  push:\n    branches: [main]\n  workflow_dispatch:\n\npermissions: {}\n",
        "the triggers, a push to `main` and a run by hand, and no permission by default",
    ),
    (
        "concurrency:\n  group: issues\n  cancel-in-progress: false\n",
        "one run at a time, in order",
    ),
    (
        "    permissions:\n      contents: read\n      issues: read\n",
        "`plan`'s permissions",
    ),
    (
        "    if: vars.INTUENCE_ISSUES_APPLY == 'true' && github.ref == 'refs/heads/main' && github.event.repository.fork == false\n",
        "`apply`'s conditions",
    ),
    (
        "    permissions:\n      contents: read\n      issues: write\n",
        "`apply`'s permissions",
    ),
];

/// Whether a workflow's `uses:` value names its action by a commit, and not by a tag or a branch,
/// which can move.
pub(crate) fn pinned_by_commit(action: &str) -> bool {
    action.split_once('@').is_some_and(|(_, at)| {
        let sha = at.split_whitespace().next().unwrap_or_default();
        sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// What in `text` (`.github/workflows/issues.yml`) lets the job write beyond its rules: a change
/// to its triggers, permissions, concurrency or `apply`'s conditions, a second `issues: write`,
/// a write permission of another kind, an expression in a `run:` line, an action not pinned by
/// commit, or the token where the build runs.
pub(crate) fn workflow_problems(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (lines, what) in WORKFLOW_LINES {
        if text.matches(lines).count() != 1 {
            problems.push(format!("{WORKFLOW} no longer holds, once, {what}"));
        }
    }
    let apply_at = text.find("\n  apply:\n");
    let mut offset = 0;
    let mut writes = Vec::new();
    for line in text.split_inclusive('\n') {
        if line.trim() == "issues: write" {
            writes.push(offset);
        }
        offset += line.len();
    }
    if writes.len() != 1 || apply_at.is_none_or(|apply| writes[0] < apply) {
        problems.push(format!(
            "{WORKFLOW} must grant `issues: write` once, to `apply` alone"
        ));
    }
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        let setting = trimmed.split_once(':').map(|(k, v)| (k.trim(), v.trim()));
        if let Some((name, "write")) = setting
            && name != "issues"
        {
            problems.push(format!("{WORKFLOW} grants `{name}: write`"));
        }
        if (trimmed.starts_with("run:") || trimmed.starts_with("- run:")) && line.contains("${{") {
            problems.push(format!("{WORKFLOW} puts an expression in a `run:` line"));
        }
        if let Some(action) = trimmed
            .strip_prefix("- uses: ")
            .or_else(|| trimmed.strip_prefix("uses: "))
            && !pinned_by_commit(action)
        {
            problems.push(format!("{WORKFLOW} uses an action not pinned by commit"));
        }
    }
    // Each job builds xtask in a step of its own, and only then sets the token, so that no
    // compiler runs with it: build, token, build, token.
    let mut steps: Vec<(usize, bool)> = text
        .match_indices("run: cargo --locked build --package xtask")
        .map(|(at, _)| (at, true))
        .chain(
            text.match_indices("GH_TOKEN: ${{ github.token }}")
                .map(|(at, _)| (at, false)),
        )
        .collect();
    steps.sort_unstable();
    let order: Vec<bool> = steps.iter().map(|(_, build)| *build).collect();
    if order != [true, false, true, false] {
        problems.push(format!(
            "{WORKFLOW} must build xtask in a step of its own in each job, before the step that holds the token"
        ));
    }
    problems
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

/// `cargo xtask issues`: the dry run. It prints every issue the first apply would create, as if
/// GitHub held none of this tool's issues, and sends nothing.
pub(crate) fn dry_run() -> Result {
    let text = backlog_text()?;
    let desired = desired(&text).map_err(refused)?;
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

/// What the live modes' guard reads of the environment. Of the token, only whether it has the
/// shape of an Actions installation token.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Environment<'a> {
    pub(crate) actions: Option<&'a str>,
    pub(crate) repository: Option<&'a str>,
    pub(crate) installation_token: bool,
    pub(crate) host_set: bool,
}

/// The live modes' guard: GitHub Actions, the repository it names, an installation token for
/// `gh` and no other host. It guards against a mistake, such as `gh` falling back to a person's
/// stored login. It is no security boundary, since anyone can set the variables: the repository
/// variable `INTUENCE_ISSUES_APPLY`, the job's `issues: write` and the workflow file are the
/// boundaries.
pub(crate) fn guard(environment: Environment<'_>) -> Result<String> {
    if environment.actions != Some("true") {
        return Err("issues: --plan-live and --apply run only in the CI job (.github/workflows/issues.yml); \
                    a session runs only the dry run, `cargo xtask issues`"
            .into());
    }
    if !environment.installation_token || environment.host_set {
        return Err(
            "issues: GH_TOKEN must hold the job's own token and GH_HOST must be unset, so that gh uses no stored login"
                .into(),
        );
    }
    let repository = environment
        .repository
        .ok_or("issues: GITHUB_REPOSITORY is not set")?;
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
    let installation_token = std::env::var("GH_TOKEN").is_ok_and(|t| t.starts_with("ghs_"));
    let host_set = std::env::var_os("GH_HOST").is_some();
    let repository = guard(Environment {
        actions: actions.as_deref(),
        repository: repository.as_deref(),
        installation_token,
        host_set,
    })?;
    let head = if write {
        Some(std::env::var("GITHUB_SHA").map_err(|_| "issues: GITHUB_SHA is not set")?)
    } else {
        None
    };
    let text = backlog_text()?;
    let report = live_with(&mut Gh, &repository, &text, head.as_deref())?;
    print!("{}", describe(&report.changes));
    println!("xtask: issues: {}", report.line);
    step_summary(&report);
    if write {
        let left = report.changes.len().saturating_sub(CAP);
        println!(
            "xtask: issues: wrote to {} items, and read them back as written{}",
            report.written.len(),
            if left > 0 {
                format!(
                    "; {left} writes left for the next run (a push to main, or a run of the workflow by hand)"
                )
            } else {
                String::new()
            }
        );
    } else {
        println!("xtask: issues: the plan only; nothing was sent");
    }
    Ok(())
}

/// The plan's counts and each change's title, in the job's summary page.
fn step_summary(report: &Report) {
    let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") else {
        return;
    };
    let mut text = format!("### Issues from the backlog\n\n{}\n\n", report.line);
    for change in &report.changes {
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
            Change::Label { number, item, add } => {
                let _ = writeln!(text, "- label #{number} (TASKS {item}): {}", add.join(", "));
            }
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// `cargo xtask check`'s gate (ruling Q4): the dry run's planner on the tree's `TASKS.md`, so
/// that `main` never holds a backlog CI cannot plan, or text a public issue must not hold; and
/// the workflow held to its rules.
pub(crate) fn gate() -> Result {
    let text = backlog_text()?;
    let desired = desired(&text).map_err(|p| refusals("issues gate (TASKS item 150)", &p))?;
    let path = repo_root().join(WORKFLOW);
    let workflow = std::fs::read_to_string(&path)
        .map_err(|e| format!("issues gate: cannot read {}: {e}", path.display()))?;
    let problems = workflow_problems(&workflow);
    if !problems.is_empty() {
        return Err(format!(
            "issues gate (TASKS item 150): {}",
            problems.join("\n  ")
        ));
    }
    let closed = desired
        .iter()
        .filter(|d| matches!(d.state, State::Closed(_)))
        .count();
    println!(
        "xtask: issues gate (TASKS item 150): {} items in TASKS.md, {closed} closed by `{CLOSED}` and {} open; every title and body under GitHub's limits, with labels that exist, and naming no home folder's path, notes folder, address or key, nor any person or issue; {WORKFLOW} holds its triggers, permissions and conditions",
        desired.len(),
        desired.len() - closed
    );
    Ok(())
}

#[cfg(test)]
mod tests;
