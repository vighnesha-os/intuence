//! The one list of the places where a third party's name, e-mail address or crates.io account may
//! stand in the tree, and the rule that reads it (owner item 514, Q14-6, in the form lane C and the
//! keeper agreed on 2026-12-07). `vet-gate` holds the tree to it here; the keeper's pre-push scan
//! reads the same committed file by the same rule, for each commit it pushes.
//!
//! - **The list,** [`LIST`]. A line that starts with `#` is a comment. Every other line is a path
//!   pattern, a tab and a TOML key. A pattern is relative to the top of the tree. `*` stands for
//!   exactly one folder name, as a whole part of the path that is not its last, and no other glob
//!   character is allowed. A line in any other form makes the list itself wrong.
//! - **The rule.** A line of a file whose path a pattern matches is excepted only when, read in
//!   the whole file, it is the value of one of that pattern's keys:
//!   - `key = "…"` or `key = <digits>`, with nothing after it;
//!   - `key = ["…", "…"]`: two strings or more, separated by exactly `, `, with no space inside
//!     the brackets, no trailing comma and nothing after the `]`. cargo-vet writes several
//!     reviewers so while the line stays within 80 characters (0.10.3's `ARRAY_WRAP_THRESHOLD`),
//!     and one reviewer as a plain string; or
//!   - a string element, alone on its line, of an array that the key opened with `key = [` alone
//!     on its line, and that closes with `]` before any other line. cargo-vet writes a longer
//!     array so.
//!
//!   No other shape is excepted: a quoted, dotted or indented key; an inline table; a multi-line
//!   or literal string, or a backslash in the string; a comment or a second value after it.
//!   cargo-vet writes none of these, so the rule costs nothing, and a hand edit cannot widen it.
//! - **The whole file is read, never a part of it,** since a part can start inside an array.
//! - **What is reported** names the path and the line, never the text (Q14-2).

use std::collections::BTreeSet;

use crate::json::Json;

/// The list, at the top of the tree.
pub(crate) const LIST: &str = "supply-chain/IDENTIFIER_EXCEPTIONS";

/// What the list may hold, line for line, comments aside. Anything else needs a new ruling from
/// the Founder session (Q14-1). `when` and `version` are not on it: neither names a person (the
/// coordinating session's R5).
pub(crate) const ENTRIES: &[(&str, &str)] = &[
    ("supply-chain/*/imports.lock", "who"),
    ("supply-chain/*/imports.lock", "user-id"),
    ("supply-chain/*/imports.lock", "user-login"),
    ("supply-chain/*/imports.lock", "user-name"),
];

/// The site's list of what it publishes (R5): a lock on it would copy the excepted fields to a
/// second public place.
pub(crate) const PUBLISHED: &str = "developer-tools/public-index/files.json";

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) pattern: String,
    pub(crate) key: String,
}

/// A TOML key as cargo-vet writes one: bare, with no dot and no quote.
fn bare_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Whether `pattern` is one the list may hold.
fn well_formed(pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split('/').collect();
    let last = parts.len() - 1;
    parts.iter().enumerate().all(|(at, part)| {
        (*part == "*" && at != last)
            || (!part.is_empty()
                && *part != "."
                && *part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
    })
}

/// Whether `pattern` matches `path`, both relative to the top of the tree.
pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    pattern.len() == path.len()
        && pattern
            .iter()
            .zip(&path)
            .all(|(want, part)| (*want == "*" && !part.is_empty()) || want == part)
}

/// The list in `text`, or each line that is wrong with it.
pub(crate) fn read_list(text: &str) -> Result<Vec<Entry>, Vec<String>> {
    let mut entries = Vec::new();
    let mut problems = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if line.starts_with('#') {
            continue;
        }
        let at = at + 1;
        match line.split_once('\t') {
            Some((pattern, key)) if well_formed(pattern) && bare_key(key) => entries.push(Entry {
                pattern: pattern.into(),
                key: key.into(),
            }),
            _ => problems.push(format!(
                "{LIST} line {at} is not a comment, nor a path pattern, a tab and a bare key"
            )),
        }
    }
    if problems.is_empty() {
        Ok(entries)
    } else {
        Err(problems)
    }
}

/// What is wrong with the list's text: a line in another form, or entries other than [`ENTRIES`],
/// in their order.
pub(crate) fn list_problems(text: &str) -> Vec<String> {
    match read_list(text) {
        Err(problems) => problems,
        Ok(entries) => {
            let held: Vec<(&str, &str)> = entries
                .iter()
                .map(|entry| (entry.pattern.as_str(), entry.key.as_str()))
                .collect();
            if held == ENTRIES {
                Vec::new()
            } else {
                vec![format!(
                    "{LIST} holds {} entries, and must hold exactly vet.rs's {}, in their order: \
                     a change needs a new ruling from the Founder session (owner item 514, Q14-1)",
                    held.len(),
                    ENTRIES.len()
                )]
            }
        }
    }
}

/// A TOML basic string alone: quotes around text with no quote and no backslash in it.
fn basic_string(value: &str) -> bool {
    value.len() >= 2
        && value.starts_with('"')
        && value.ends_with('"')
        && !value[1..value.len() - 1].contains(['"', '\\'])
}

/// One string, one unsigned integer, or two strings or more in one inline array written as
/// cargo-vet writes it, and nothing else.
fn one_value(value: &str) -> bool {
    basic_string(value)
        || (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        || value
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .is_some_and(|inner| {
                inner.split(", ").count() >= 2 && inner.split(", ").all(basic_string)
            })
}

/// The lines of `text` (counted from 1) that are values of `keys` by the rule.
pub(crate) fn excepted_lines(text: &str, keys: &[&str]) -> BTreeSet<usize> {
    let lines: Vec<&str> = text.lines().collect();
    let mut excepted = BTreeSet::new();
    let mut at = 0;
    while at < lines.len() {
        let Some((key, value)) = lines[at].split_once(" = ") else {
            at += 1;
            continue;
        };
        if !keys.contains(&key) {
            at += 1;
            continue;
        }
        if one_value(value) {
            excepted.insert(at + 1);
            at += 1;
            continue;
        }
        if value != "[" {
            at += 1;
            continue;
        }
        // The array's elements, each alone on its line, up to its `]`.
        let mut next = at + 1;
        let mut elements = Vec::new();
        let mut closed = false;
        while let Some(line) = lines.get(next) {
            if *line == "]" {
                closed = true;
                break;
            }
            let element = line.trim_start_matches(' ');
            let element = element.strip_suffix(',').unwrap_or(element);
            if !line.starts_with(' ') || !basic_string(element) {
                break;
            }
            elements.push(next + 1);
            next += 1;
        }
        if closed {
            excepted.extend(elements);
            at = next + 1;
        } else {
            at += 1;
        }
    }
    excepted
}

/// The keys the list excepts in the file at `path`.
fn keys_for<'a>(entries: &'a [Entry], path: &str) -> Vec<&'a str> {
    entries
        .iter()
        .filter(|entry| matches(&entry.pattern, path))
        .map(|entry| entry.key.as_str())
        .collect()
}

/// What a scan of one file found: the lines with an e-mail address the list does not except, and
/// how many it does.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Scanned {
    pub(crate) refused: Vec<usize>,
    pub(crate) excepted: usize,
}

/// The e-mail addresses in the file at `path`, whose text is `text`, judged by the list.
pub(crate) fn scan(path: &str, text: &str, entries: &[Entry]) -> Scanned {
    let keys = keys_for(entries, path);
    let excepted = if keys.is_empty() {
        BTreeSet::new()
    } else {
        excepted_lines(text, &keys)
    };
    let mut scanned = Scanned::default();
    for (at, line) in text.lines().enumerate() {
        if !crate::issues::email(line) {
            continue;
        }
        if excepted.contains(&(at + 1)) {
            scanned.excepted += 1;
        } else {
            scanned.refused.push(at + 1);
        }
    }
    scanned
}

/// The paths the site's list publishes that a pattern of the list matches (R5), or why the site's
/// list cannot be read.
pub(crate) fn published(files_json: &str, entries: &[Entry]) -> Result<Vec<String>, String> {
    let json = Json::parse(files_json).map_err(|e| format!("{PUBLISHED}: {e}"))?;
    let mut paths = Vec::new();
    for file in json
        .get("files")
        .and_then(Json::as_array)
        .ok_or_else(|| format!("{PUBLISHED} holds no `files` list"))?
    {
        paths.push(
            file.as_str()
                .ok_or_else(|| format!("{PUBLISHED}'s `files` holds a value that is no path"))?,
        );
    }
    if let Some(Json::Object(images)) = json.get("images") {
        for (_, path) in images {
            paths.push(
                path.as_str().ok_or_else(|| {
                    format!("{PUBLISHED}'s `images` holds a value that is no path")
                })?,
            );
        }
    }
    Ok(paths
        .into_iter()
        .filter(|path| entries.iter().any(|entry| matches(&entry.pattern, path)))
        .map(str::to_string)
        .collect())
}
