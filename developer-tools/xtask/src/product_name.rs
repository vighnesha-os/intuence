//! The product is ORIGINS (TASKS item 215; owner items 423 and 424). `cargo xtask
//! rename-origins` rewrites the old name, and `cargo xtask product-name-gate`, part of `check`,
//! refuses it wherever the table does not keep it.
//!
//! One table (`product_name/table.rs`) serves both, so the gate refuses exactly what the command
//! would rename:
//! - **What is not the old name:** the six letters followed by `s` (the new name, or the English
//!   plural), or by `al`, `ate` or `ati` (English words built on them).
//! - **What is kept** (item 424 part 14, and the rulings on the contract): whole files, exact
//!   forms around an occurrence, the bare English word in listed files, and regions: those marked
//!   in a document, the decision sheet's question and answer cells, and the record of the rename.
//! - **Everything else is renamed:** the six letters become `origins`, `ORIGINS` or, from title
//!   case, `ORIGINS` (part 1); a few special forms (the possessive, the old repository name,
//!   ORIGINSFS's magic) and the decimal length in front of a mangled name follow the table.
//!
//! The command changes text files and paths, rebuilds the initramfs in place, applies the
//! table's hand fixes, and adds part 14's dated note to the kept documents. It never touches
//! `CLAUDE.md`, which changes in a records pull request of its own (item 106), and it starts no
//! first-party program: what must be regenerated afterwards (the interface code, its locks, the
//! two reference tools' outputs, the N-version corpus) it prints, as commands to run in the
//! renamed tree. It refuses a tree with uncommitted changes, and works out every change before
//! it writes any.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::documents::{git, tracked_paths, tree_paths};
use crate::{Result, read_file, repo_root};

mod table;
#[cfg(test)]
mod tests;

use table::{End, Keep, Scope};

/// The six letters, in lower case.
const LETTERS: &[u8; 6] = table::LOWER;

/// What the bytes after the six letters may start with for the occurrence to be an English word
/// built on them ("original", "originate", "origination"), which is not the old name.
const ENGLISH_ENDINGS: [&[u8]; 3] = [b"al", b"ate", b"ati"];

/// The markers of a region a document keeps word for word (ruling Q6): only verbatim material
/// goes between them, a quoted past line, a recorded CI line, quoted words, a past command's
/// recorded output.
pub(crate) const REGION_OPEN: &str = "<!-- kept: verbatim, TASKS 215 -->";
/// The end of a kept region.
pub(crate) const REGION_CLOSE: &str = "<!-- /kept -->";

/// The file the command never edits: it changes in its own records pull request (ruling Q2).
const DIRECTIVE: &str = "CLAUDE.md";

/// What one occurrence of the six letters is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Verdict {
    /// Not the old name: the new name, the English plural, or an English word built on it.
    NotTheName,
    /// Kept, by the table's entry or the region of this name.
    Kept(&'static str),
    /// Left for a person: the six letters after "of", "Certificate" or a capitalised word that
    /// may make them part of another body's name (the coordinating session's rule of
    /// 2026-11-30, after "Developer Certificate of Origin"). Not renamed; the gate refuses it
    /// until a person renames it by hand or the table keeps it or judges its context ours.
    Judge(&'static str),
    /// Renamed: `range` of the bytes becomes `new`.
    Renamed {
        kind: Kind,
        range: Range<usize>,
        new: String,
    },
}

/// What a renamed occurrence was, for the report. The rename does not depend on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    /// The product in full: the name followed by "OS".
    FullName,
    /// An edition or a component: Desktop, Server, SDK, UI, Setup, Compositor, …
    EditionOrComponent,
    /// A format's expansion: "… Native Binary Format" and the like (part 6).
    FormatExpansion,
    /// The possessive (part 3).
    Possessive,
    /// The short name in prose, or capitalised in code.
    ShortName,
    /// The filesystem's name (part 7), its magic included.
    Filesystem,
    /// The kernel's and the bench's path on the boot volume.
    BootPath,
    /// A boot log prefix, and every matcher of one.
    LogPrefix,
    /// Part 13's labels.
    Label,
    /// A variable's, a constant's or a C macro's name in capitals.
    Variable,
    /// An interface's name (`….core`), an SDK module (`…::install`) or the C header directory.
    Interface,
    /// A crate's name or path, a generated module, a C function, a compiler flag, an assembly
    /// label, a tool's name: the six letters inside an identifier or a dashed name.
    Identifier,
    /// A mangled name, its decimal length raised by one.
    Mangled,
    /// The bare word in lower case: the product in sample text, payloads and identifiers.
    Word,
    /// The name in capitals in data: a serial, a disk pattern, a test fill, a volume label.
    Capitals,
    /// The repository's old name (ruling Q11).
    OldRepositoryName,
}

impl Kind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::FullName => "the full name (part 5)",
            Self::EditionOrComponent => "editions and components (part 2)",
            Self::FormatExpansion => "format expansions (part 6)",
            Self::Possessive => "the possessive (part 3)",
            Self::ShortName => "the short name (parts 1, 5)",
            Self::Filesystem => "ORIGINSFS (part 7)",
            Self::BootPath => "the boot path (part 8)",
            Self::LogPrefix => "boot log prefixes and their matchers (parts 8, 9)",
            Self::Label => "part 13's labels",
            Self::Variable => "variables, constants and macros (part 9)",
            Self::Interface => "interface names and SDK modules (part 9)",
            Self::Identifier => {
                "crates, paths, generated and C names, flags, labels, tools (part 9)"
            }
            Self::Mangled => "mangled names (part 9)",
            Self::Word => "the bare word in data and code (parts 5, 9)",
            Self::Capitals => "the name in capitals in data (part 8)",
            Self::OldRepositoryName => "the repository's old name (part 14, ruling Q11)",
        }
    }
}

/// A file's text as the classifier sees it: its path from the root, its bytes, and the ranges a
/// region keeps.
struct Text<'a> {
    path: &'a str,
    bytes: &'a [u8],
    regions: Vec<(Range<usize>, &'static str)>,
}

/// Where the six letters occur in `bytes`, in any case.
fn occurrences(bytes: &[u8]) -> Vec<usize> {
    let mut at = Vec::new();
    let mut i = 0;
    while i + LETTERS.len() <= bytes.len() {
        if bytes[i..i + LETTERS.len()].eq_ignore_ascii_case(LETTERS) {
            at.push(i);
            i += LETTERS.len();
        } else {
            i += 1;
        }
    }
    at
}

/// Whether `bytes` starts with `prefix`, ignoring ASCII case.
fn starts_with_ci(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes.len() >= prefix.len() && bytes[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// A byte of an identifier.
fn word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Whether `path` matches `pattern`: the same text, or the text around one `*`.
pub(crate) fn matches_path(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == path,
        Some((head, tail)) => {
            path.len() >= head.len() + tail.len() && path.starts_with(head) && path.ends_with(tail)
        }
    }
}

impl Keep {
    /// Whether this entry keeps the occurrence at `i` in `t`.
    fn keeps(&self, t: &Text, i: usize) -> bool {
        let listed =
            |files: &[&str]| files.is_empty() || files.iter().any(|f| matches_path(f, t.path));
        match &self.scope {
            Scope::Files(files) => files.iter().any(|f| matches_path(f, t.path)),
            Scope::Form { text, files, end } => {
                listed(files) && form_at(t.bytes, i, text.as_bytes(), *end)
            }
            Scope::Word(files) => {
                listed(files) && t.bytes[i..i + LETTERS.len()] == *LETTERS && bare_word(t.bytes, i)
            }
        }
    }
}

/// Whether `form` lies around the occurrence at `i`, its first six letters (in any case) on the
/// occurrence, followed by what `end` allows.
fn form_at(bytes: &[u8], i: usize, form: &[u8], end: End) -> bool {
    let Some(offset) = occurrences(form).first().copied() else {
        return false;
    };
    let Some(start) = i.checked_sub(offset) else {
        return false;
    };
    let stop = start + form.len();
    if stop > bytes.len() || bytes[start..stop] != *form {
        return false;
    }
    let next = bytes.get(stop).copied();
    match end {
        End::Any => true,
        End::NotWord => !next.is_some_and(word_byte),
        End::NotName => !next.is_some_and(|b| word_byte(b) || b == b'-' || b == b':'),
    }
}

/// Whether the occurrence at `i` is the bare word: no identifier byte, `-` or `/` touching it,
/// not the first part of a dotted name (`word.core`), though `word.0` is the bare word, and not
/// opening a string (`"word …"` is sample text, the product's).
fn bare_word(bytes: &[u8], i: usize) -> bool {
    let before = i.checked_sub(1).map(|j| bytes[j]);
    let after = bytes.get(i + LETTERS.len()).copied();
    let next = bytes.get(i + LETTERS.len() + 1).copied();
    !before.is_some_and(|b| word_byte(b) || b == b'-' || b == b'/' || b == b'"')
        && !after.is_some_and(|b| word_byte(b) || b == b'-' || b == b'/')
        && !(after == Some(b'.') && next.is_some_and(|b| b.is_ascii_alphabetic()))
}

/// The regions of `t.path`'s text that are kept whole, with the name each is reported under:
/// marked regions, and the decision sheet's cells and the rename's own section. An unclosed or
/// nested marker is an error.
fn regions(path: &str, bytes: &[u8]) -> Result<Vec<(Range<usize>, &'static str)>> {
    let mut out = Vec::new();
    // Regions are a document's: only Markdown is read for them (code names the markers).
    if !path.ends_with(".md") {
        return Ok(out);
    }
    let text = String::from_utf8_lossy(bytes);
    let mut from = 0;
    while let Some(open) = text[from..].find(REGION_OPEN).map(|o| o + from) {
        let body = open + REGION_OPEN.len();
        let close = text[body..]
            .find(REGION_CLOSE)
            .map(|c| c + body)
            .ok_or_else(|| {
                format!("{path}: a kept region opens at byte {open} and never closes")
            })?;
        if text[body..close].contains(REGION_OPEN) {
            return Err(format!(
                "{path}: a kept region opens inside another at byte {open}"
            ));
        }
        out.push((body..close, "a marked region (ruling Q6)"));
        from = close + REGION_CLOSE.len();
    }
    if text[from..].contains(REGION_CLOSE) {
        return Err(format!("{path}: a kept region closes that never opened"));
    }
    for (pattern, rows, headings) in table::SHAPED {
        if !matches_path(pattern, path) {
            continue;
        }
        let mut at = 0;
        // The section being kept: where it starts, and its heading's level.
        let mut open: Option<(usize, usize)> = None;
        for line in text.split_inclusive('\n') {
            let start = at;
            at += line.len();
            let level = line.bytes().take_while(|&b| b == b'#').count();
            if level > 0 && line.as_bytes().get(level) == Some(&b' ') {
                if let Some((from, kept_level)) = open
                    && level <= kept_level
                {
                    out.push((from..start, "the rename's own record (ruling Q9)"));
                    open = None;
                }
                if open.is_none() && headings.iter().any(|h| line.starts_with(h)) {
                    open = Some((start, level));
                }
            }
            if *rows
                && line.starts_with("| ")
                && line.as_bytes().get(2).is_some_and(u8::is_ascii_digit)
            {
                // The question and answer cells: everything after the row's first cell.
                if let Some(cell) = line[2..].find(" | ") {
                    out.push((
                        start + 2 + cell..start + line.len(),
                        "the sheet's cells (part 14, ruling Q8)",
                    ));
                }
            }
        }
        if let Some((from, _)) = open {
            out.push((from..at, "the rename's own record (ruling Q9)"));
        }
    }
    Ok(out)
}

/// The verdict on the occurrence at `i`.
fn classify(t: &Text, i: usize) -> Result<Verdict> {
    let after = &t.bytes[i + LETTERS.len()..];
    if after.first().is_some_and(|b| b.eq_ignore_ascii_case(&b's'))
        || ENGLISH_ENDINGS.iter().any(|e| starts_with_ci(after, e))
    {
        return Ok(Verdict::NotTheName);
    }
    if let Some((_, name)) = t.regions.iter().find(|(r, _)| r.contains(&i)) {
        return Ok(Verdict::Kept(name));
    }
    if let Some(keep) = table::KEPT.iter().find(|k| k.keeps(t, i)) {
        return Ok(Verdict::Kept(keep.name));
    }
    rename(t.path, t.bytes, i)
}

/// How the occurrence at `i` is renamed.
fn rename(path: &str, bytes: &[u8], i: usize) -> Result<Verdict> {
    let six = &bytes[i..i + LETTERS.len()];
    let upper = six == table::UPPER;
    if six != LETTERS && !upper && six != table::TITLE {
        let line = 1 + bytes[..i].iter().filter(|&&b| b == b'\n').count();
        return Err(format!(
            "{path}:{line}: the six letters in mixed case ({}): neither a rule nor the table says what they become",
            String::from_utf8_lossy(six)
        ));
    }
    if let Some(why) = needs_judgement(bytes, i) {
        return Ok(Verdict::Judge(why));
    }
    if let Some((start, length)) = mangled_length(bytes, i) {
        return Ok(Verdict::Renamed {
            kind: Kind::Mangled,
            range: start..i + LETTERS.len(),
            new: format!("{}origins", length + 1),
        });
    }
    for special in table::SPECIAL {
        if form_at(bytes, i, special.old.as_bytes(), special.end) {
            let offset = occurrences(special.old.as_bytes())[0];
            return Ok(Verdict::Renamed {
                kind: special.kind,
                range: i - offset..i - offset + special.old.len(),
                new: special.new.to_string(),
            });
        }
    }
    let new = if six == LETTERS { "origins" } else { "ORIGINS" };
    Ok(Verdict::Renamed {
        kind: kind_of(bytes, i),
        range: i..i + LETTERS.len(),
        new: new.to_string(),
    })
}

/// Why the occurrence at `i` is left for a person, if it is: after "of" (in capitals, in title
/// case, or as the bare word), after "Certificate", or, in title case, after a capitalised word
/// that opens no sentence, heading, cell or list item and is not one of ours. A context the table
/// has judged the product's ([`table::JUDGED_OURS`]) is renamed as usual.
fn needs_judgement(bytes: &[u8], i: usize) -> Option<&'static str> {
    let six = &bytes[i..i + LETTERS.len()];
    let (title, upper) = (six == table::TITLE, six == table::UPPER);
    if i == 0 || bytes[i - 1] != b' ' {
        return None;
    }
    let end = i - 1;
    let start = bytes[..end]
        .iter()
        .rposition(|b| !b.is_ascii_alphabetic())
        .map_or(0, |p| p + 1);
    let word = &bytes[start..end];
    let why = if word == b"of" && (title || upper || bare_word(bytes, i)) {
        "after \"of\""
    } else if word == b"Certificate" {
        "after \"Certificate\""
    } else if title
        && word.first().is_some_and(u8::is_ascii_uppercase)
        && !opens_sentence(bytes, start)
        && !table::OURS_BEFORE.iter().any(|w| w.as_bytes() == word)
    {
        "after a capitalised word"
    } else {
        return None;
    };
    let judged = table::JUDGED_OURS
        .iter()
        .any(|form| form_at(bytes, i, form.as_bytes(), table::End::Any));
    (!judged).then_some(why)
}

/// Whether the word at `start` opens a sentence, a heading, a table cell or a list item: what
/// comes before it, spaces skipped, is nothing, a line's start, or such punctuation.
fn opens_sentence(bytes: &[u8], start: usize) -> bool {
    match bytes[..start].iter().rev().find(|&&b| b != b' ') {
        None => true,
        Some(b) => b"\n.:!?|#*->()/\"`[_".contains(b) || b.is_ascii_digit(),
    }
}

/// The decimal length in front of the occurrence at `i`, and where it starts, when it counts an
/// identifier that starts there: a mangled name's (`16…_boot_uefi`, Rust's v0 and legacy
/// schemes alike).
fn mangled_length(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let mut start = i;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == i || bytes[i] != b'o' {
        return None;
    }
    let length: usize = std::str::from_utf8(&bytes[start..i]).ok()?.parse().ok()?;
    (length > LETTERS.len()
        && i + length <= bytes.len()
        && bytes[i..i + length].iter().copied().all(word_byte))
    .then_some((start, length))
}

/// What the occurrence at `i` is, for the report.
fn kind_of(bytes: &[u8], i: usize) -> Kind {
    let six = &bytes[i..i + LETTERS.len()];
    let after = &bytes[i + LETTERS.len()..];
    let before = &bytes[..i];
    let ends = |words: &[&str]| words.iter().any(|w| starts_with_ci(after, w.as_bytes()));
    if ends(&["-kernel:", "-boot:"]) {
        return Kind::LogPrefix;
    }
    let tail: Vec<u8> = before.iter().rev().take(6).rev().copied().collect();
    let tail = String::from_utf8_lossy(&tail).to_ascii_lowercase();
    if tail.ends_with("efi\\") || tail.ends_with("efi\\\\") || tail.ends_with("efi/") {
        return Kind::BootPath;
    }
    if starts_with_ci(after, b"fs") {
        return Kind::Filesystem;
    }
    if ends(&[" OS random root", " OS random processor", ".oidl.interface"]) {
        return Kind::Label;
    }
    if six == table::TITLE {
        if ends(table::FORMAT_EXPANSIONS) {
            return Kind::FormatExpansion;
        }
        if ends(table::COMPONENTS) {
            return Kind::EditionOrComponent;
        }
        if ends(&[" OS"]) {
            return Kind::FullName;
        }
        return Kind::ShortName;
    }
    if six == table::UPPER {
        if ends(&[" OS"]) {
            return Kind::FullName;
        }
        return if after.first() == Some(&b'_') {
            Kind::Variable
        } else {
            Kind::Capitals
        };
    }
    let next = after.first().copied();
    if (next == Some(b'.') && after.get(1).is_some_and(u8::is_ascii_lowercase))
        || after.starts_with(b"::")
        || (next == Some(b'/') && after.get(1).is_some_and(u8::is_ascii_lowercase))
    {
        return Kind::Interface;
    }
    if next.is_some_and(|b| word_byte(b) || b == b'-')
        || before.last().copied().is_some_and(word_byte)
    {
        return Kind::Identifier;
    }
    Kind::Word
}

/// The occurrences a file renames, as (line, kind, the line's old text).
type Lines = Vec<(usize, Kind, String)>;

/// What renaming one file does: its new bytes, and its counts.
#[derive(Default)]
struct FileChange {
    new: Option<Vec<u8>>,
    renamed: BTreeMap<Kind, usize>,
    kept: BTreeMap<&'static str, usize>,
    /// The occurrences renamed, for `--by-file`.
    lines: Lines,
    fixes: Vec<&'static str>,
    /// The occurrences left for a person, as (line, why, the line's text).
    judged: Vec<(usize, &'static str, String)>,
    noted: bool,
    regions: Vec<(usize, usize)>,
}

/// The verdicts on every occurrence in `t`, in order.
fn verdicts(t: &Text) -> Result<Vec<(usize, Verdict)>> {
    occurrences(t.bytes)
        .into_iter()
        .map(|i| classify(t, i).map(|v| (i, v)))
        .collect()
}

/// Where each line of `bytes` starts.
fn line_starts(bytes: &[u8]) -> Vec<usize> {
    std::iter::once(0)
        .chain(
            bytes
                .iter()
                .enumerate()
                .filter(|(_, b)| **b == b'\n')
                .map(|(i, _)| i + 1),
        )
        .collect()
}

/// The 1-based line of byte `i`, given the lines' starts, and the line's text.
fn line_of(bytes: &[u8], starts: &[usize], i: usize) -> (usize, String) {
    let line = starts.partition_point(|&s| s <= i);
    let start = starts[line - 1];
    let end = starts.get(line).map_or(bytes.len(), |&s| s - 1);
    (
        line,
        String::from_utf8_lossy(&bytes[start..end])
            .trim()
            .to_string(),
    )
}

/// What renaming `bytes` (the text file at `path`) gives, with the hand fixes and the note.
fn change_text(path: &str, bytes: &[u8], used: &mut Used) -> Result<FileChange> {
    let t = Text {
        path,
        bytes,
        regions: regions(path, bytes)?,
    };
    let mut change = FileChange {
        regions: t
            .regions
            .iter()
            .filter(|(_, name)| name.starts_with("a marked"))
            .map(|(r, _)| {
                (
                    r.start,
                    bytes[r.clone()].iter().filter(|&&b| b == b'\n').count(),
                )
            })
            .collect(),
        ..FileChange::default()
    };
    let starts = line_starts(bytes);
    let mut out = Vec::with_capacity(bytes.len() + 64);
    let mut copied = 0;
    for (i, verdict) in verdicts(&t)? {
        match verdict {
            Verdict::NotTheName => {}
            Verdict::Kept(name) => {
                *change.kept.entry(name).or_default() += 1;
                used.keeps.insert(name);
            }
            Verdict::Judge(why) => change.judged.push({
                let (line, text) = line_of(bytes, &starts, i);
                (line, why, text)
            }),
            Verdict::Renamed { kind, range, new } => {
                if range.start < copied {
                    return Err(format!(
                        "{path}: two renames overlap at byte {}",
                        range.start
                    ));
                }
                *change.renamed.entry(kind).or_default() += 1;
                let (line, text) = line_of(bytes, &starts, i);
                change.lines.push((line, kind, text));
                out.extend_from_slice(&bytes[copied..range.start]);
                out.extend_from_slice(new.as_bytes());
                copied = range.end;
            }
        }
    }
    out.extend_from_slice(&bytes[copied..]);
    for fix in table::FIXES.iter().filter(|f| f.path == path) {
        let text =
            String::from_utf8(out).map_err(|_| format!("{path}: not UTF-8 after the rename"))?;
        let (old, new) = (fix.old, fix.new);
        out = match (text.matches(old).count(), text.contains(new)) {
            (1, _) => {
                change.fixes.push(fix.why);
                text.replacen(old, new, 1).into_bytes()
            }
            (0, true) => text.into_bytes(),
            (n, _) => {
                return Err(format!(
                    "{path}: the hand fix \"{}\" finds its old text {n} times and its new text nowhere",
                    fix.why
                ));
            }
        };
        used.fixes.insert(fix.why);
    }
    if let Some(note) = table::NOTES
        .iter()
        .find(|(pattern, _)| matches_path(pattern, path))
        .map(|(_, note)| *note)
    {
        let text = String::from_utf8(out).map_err(|_| format!("{path}: not UTF-8"))?;
        out = if text.contains(note) {
            text.into_bytes()
        } else {
            change.noted = true;
            let first = text.find('\n').map_or(text.len(), |n| n + 1);
            format!("{}\n{note}\n{}", &text[..first], &text[first..]).into_bytes()
        };
    }
    if out != bytes {
        change.new = Some(out);
    }
    Ok(change)
}

/// Which keep entries and hand fixes a pass used, for the check that none is stale.
#[derive(Default)]
struct Used {
    keeps: BTreeSet<&'static str>,
    fixes: BTreeSet<&'static str>,
}

/// Whether `bytes` are a binary file's: a NUL in its first 8,000 bytes, as git judges.
fn binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|&b| b == 0)
}

/// The occurrences a binary file has that the table does not keep, as (byte offset, kind).
fn binary_findings(path: &str, bytes: &[u8], used: &mut Used) -> Result<Vec<(usize, Kind)>> {
    let t = Text {
        path,
        bytes,
        regions: Vec::new(),
    };
    let mut out = Vec::new();
    for (i, verdict) in verdicts(&t)? {
        match verdict {
            Verdict::NotTheName => {}
            Verdict::Kept(name) => {
                used.keeps.insert(name);
            }
            Verdict::Renamed { kind, .. } => out.push((i, kind)),
            Verdict::Judge(_) => out.push((i, Kind::ShortName)),
        }
    }
    Ok(out)
}

/// The initramfs rebuilt in place: each member's data renamed as text, its size and checksum
/// fields written again. Every member must still fit the 512-byte blocks it had, so the archive
/// keeps its length (the boot proof's line counts its bytes).
fn rebuild_tar(
    path: &str,
    bytes: &[u8],
    used: &mut Used,
) -> Result<(Vec<u8>, BTreeMap<Kind, usize>)> {
    const BLOCK: usize = 512;
    let mut out = bytes.to_vec();
    let mut counts = BTreeMap::new();
    let mut at = 0;
    while at + BLOCK <= out.len() && out[at..at + BLOCK].iter().any(|&b| b != 0) {
        let field = |h: &[u8], r: Range<usize>| -> Result<usize> {
            let text = String::from_utf8_lossy(&h[r])
                .trim_matches(['\0', ' '])
                .to_string();
            usize::from_str_radix(&text, 8).map_err(|_| {
                format!("{path}: a header at byte {at} has no octal number where one belongs")
            })
        };
        let size = field(&out[at..at + BLOCK], 124..136)?;
        let blocks = size.div_ceil(BLOCK);
        let data = at + BLOCK..at + BLOCK + size;
        let member = String::from_utf8_lossy(&out[at..at + 100])
            .trim_end_matches('\0')
            .to_string();
        let inner = format!("{path}:{member}");
        let change = change_text(&inner, &out[data.clone()], used)?;
        if let Some(new) = change.new {
            if new.len().div_ceil(BLOCK) > blocks.max(1) || (size == 0) != new.is_empty() {
                return Err(format!(
                    "{inner}: renamed, it no longer fits its {blocks} blocks"
                ));
            }
            for (kind, n) in change.renamed {
                *counts.entry(kind).or_default() += n;
            }
            let start = at + BLOCK;
            out[start..start + blocks.max(1) * BLOCK].fill(0);
            out[start..start + new.len()].copy_from_slice(&new);
            let size_field = format!("{:011o}\0", new.len());
            out[at + 124..at + 136].copy_from_slice(size_field.as_bytes());
            out[at + 148..at + 156].fill(b' ');
            let sum: u32 = out[at..at + BLOCK].iter().map(|&b| u32::from(b)).sum();
            out[at + 148..at + 156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        }
        at += BLOCK + blocks * BLOCK;
    }
    Ok((out, counts))
}

/// The files the table rebuilds as archives.
fn rebuilt_archive(path: &str) -> bool {
    table::ARCHIVES.contains(&path)
}

/// Everything a pass found: the changes to make, and what was counted.
#[derive(Default)]
struct Pass {
    /// (path, new bytes) for every file that changes.
    writes: Vec<(String, Vec<u8>)>,
    /// (old path, new path) for every path that changes.
    moves: Vec<(String, String)>,
    renamed: BTreeMap<Kind, usize>,
    kept: BTreeMap<&'static str, usize>,
    files: usize,
    by_file: Vec<(String, Lines)>,
    fixes: Vec<(String, &'static str)>,
    /// What is left for a person, as (path, line, why, the line's text).
    judged: Vec<(String, usize, &'static str, String)>,
    notes: Vec<String>,
    regions: Vec<(String, usize)>,
    /// What cannot be renamed: binary files' occurrences outside the table, as (path, offset, kind).
    binary: Vec<(String, usize, Kind)>,
    used: Used,
    read: usize,
}

/// The new form of `path`, if it changes.
fn renamed_path(path: &str, used: &mut Used) -> Result<Option<String>> {
    let t = Text {
        path,
        bytes: path.as_bytes(),
        regions: Vec::new(),
    };
    let mut out = String::new();
    let mut copied = 0;
    for (_, verdict) in verdicts(&t)? {
        match verdict {
            Verdict::Kept(name) => {
                used.keeps.insert(name);
            }
            Verdict::NotTheName => {}
            Verdict::Judge(why) => {
                return Err(format!(
                    "the path {path} holds the old name {why}: a person decides, by hand"
                ));
            }
            Verdict::Renamed { range, new, .. } => {
                out.push_str(&path[copied..range.start]);
                out.push_str(&new);
                copied = range.end;
            }
        }
    }
    if copied == 0 {
        return Ok(None);
    }
    out.push_str(&path[copied..]);
    Ok(Some(out))
}

/// One pass over `paths` under `root`. `directive` says whether CLAUDE.md is renamed too (only
/// for `--print`); otherwise it is read as the gate reads it but never changed.
fn pass(root: &Path, paths: &[String], directive: bool) -> Result<Pass> {
    let mut p = Pass::default();
    let mut used = Used::default();
    for path in paths {
        let full = root.join(path);
        if !full.is_file() {
            continue;
        }
        p.read += 1;
        if let Some(new) = renamed_path(path, &mut used)? {
            p.moves.push((path.clone(), new));
        }
        let bytes = read_file(&full)?;
        if binary(&bytes) {
            if rebuilt_archive(path) {
                let (new, counts) = rebuild_tar(path, &bytes, &mut used)?;
                if new != bytes {
                    for (kind, n) in counts {
                        *p.renamed.entry(kind).or_default() += n;
                    }
                    p.files += 1;
                    p.writes.push((path.clone(), new));
                }
                continue;
            }
            for (at, kind) in binary_findings(path, &bytes, &mut used)? {
                p.binary.push((path.clone(), at, kind));
            }
            continue;
        }
        let change = change_text(path, &bytes, &mut used)?;
        for (name, n) in &change.kept {
            *p.kept.entry(name).or_default() += n;
        }
        for (line, why, text) in &change.judged {
            p.judged.push((path.clone(), *line, *why, text.clone()));
        }
        for (start, lines) in &change.regions {
            let line = 1 + bytes[..*start].iter().filter(|&&b| b == b'\n').count();
            p.regions.push((format!("{path}:{line}"), *lines));
        }
        if path == DIRECTIVE && !directive {
            // Read for its counts, never written: CLAUDE.md changes in its own pull request.
            if !change.lines.is_empty() {
                p.by_file.push((path.clone(), change.lines));
            }
            continue;
        }
        for (kind, n) in &change.renamed {
            *p.renamed.entry(*kind).or_default() += n;
        }
        for why in &change.fixes {
            p.fixes.push((path.clone(), why));
        }
        if change.noted {
            p.notes.push(path.clone());
        }
        if !change.lines.is_empty() {
            p.by_file.push((path.clone(), change.lines));
        }
        if let Some(new) = change.new {
            if !change.renamed.is_empty() {
                p.files += 1;
            }
            p.writes.push((path.clone(), new));
        }
    }
    p.used = used;
    Ok(p)
}

/// The keep entries and hand fixes a whole-tree pass never used: each would hide nothing, or
/// fixes what is no longer there, so it is an error.
fn stale(used: &Used) -> Vec<String> {
    let mut out = Vec::new();
    for keep in table::KEPT {
        if !used.keeps.contains(keep.name) {
            out.push(format!(
                "the table's keep entry \"{}\" keeps nothing: remove it",
                keep.name
            ));
        }
    }
    for fix in table::FIXES {
        if !used.fixes.contains(fix.why) {
            out.push(format!(
                "the table's hand fix \"{}\" ({}) applies to nothing: remove it",
                fix.why, fix.path
            ));
        }
    }
    out
}

/// Every path the gate and the command read under `root`: git's tracked files, or, in a copy
/// that is not a checkout (`git archive`'s export, say), every file, hidden directories
/// included. The shared lister skips those, and the CI's workflows and cargo's settings are
/// there.
fn all_paths(root: &Path) -> Result<Vec<String>> {
    let mut paths = match tracked_paths(root)? {
        Some(paths) => paths,
        None => {
            let mut paths = tree_paths(root)?;
            paths.extend(hidden_paths(root)?);
            paths
        }
    };
    paths.sort();
    Ok(paths)
}

/// The files in `root`'s hidden directories, all but `.git`'s, for a copy that is not a
/// checkout. Hidden directories inside them are skipped, as the shared lister skips them.
fn hidden_paths(root: &Path) -> Result<Vec<String>> {
    let failed = |e: std::io::Error| format!("{}: {e}", root.display());
    let mut entries = fs::read_dir(root)
        .and_then(Iterator::collect::<std::io::Result<Vec<_>>>)
        .map_err(failed)?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut files = Vec::new();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && name != ".git" && entry.file_type().map_err(failed)?.is_dir() {
            crate::collect_files(&entry.path(), &|_| false, &|_| true, &mut files)
                .map_err(failed)?;
        }
    }
    Ok(files
        .iter()
        .filter_map(|file| file.strip_prefix(root).ok())
        .map(|file| file.to_string_lossy().into_owned())
        .collect())
}

/// Thousands separated with commas, as the records write counts.
fn count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The report by kind (the default) and, with `by_file`, file by file.
fn report(p: &Pass, by_file: bool) -> String {
    let mut out = String::new();
    let renamed: usize = p.renamed.values().sum();
    let kept: usize = p.kept.values().sum();
    let _ = writeln!(
        out,
        "{} occurrences renamed in {} files; {} paths renamed; {} kept; {} hand fixes; {} notes; {} marked regions ({} lines); {} files read",
        count(renamed),
        count(p.files),
        count(p.moves.len()),
        count(kept),
        p.fixes.len(),
        p.notes.len(),
        p.regions.len(),
        count(p.regions.iter().map(|(_, n)| n).sum()),
        count(p.read),
    );
    let _ = writeln!(
        out,
        "  left for a person's judgement, not renamed: {}{}",
        p.judged.len(),
        if p.judged.is_empty() || by_file {
            ""
        } else {
            " (--by-file names them)"
        }
    );
    let _ = writeln!(out, "  renamed, by kind:");
    for (kind, n) in &p.renamed {
        let _ = writeln!(out, "    {:>7}  {}", count(*n), kind.name());
    }
    let _ = writeln!(out, "  kept, by entry:");
    for (name, n) in &p.kept {
        let _ = writeln!(out, "    {:>7}  {name}", count(*n));
    }
    if !by_file {
        return out;
    }
    let _ = writeln!(out, "  paths:");
    for (old, new) in &p.moves {
        let _ = writeln!(out, "    {old} -> {new}");
    }
    let _ = writeln!(out, "  left for a person's judgement:");
    for (path, line, why, text) in &p.judged {
        let short: String = text.chars().take(160).collect();
        let _ = writeln!(out, "    {path}:{line}: {why}: {short}");
    }
    let _ = writeln!(out, "  hand fixes:");
    for (path, why) in &p.fixes {
        let _ = writeln!(out, "    {path}: {why}");
    }
    let _ = writeln!(out, "  notes added:");
    for path in &p.notes {
        let _ = writeln!(out, "    {path}");
    }
    let _ = writeln!(out, "  marked regions:");
    for (at, lines) in &p.regions {
        let _ = writeln!(out, "    {at}: {lines} lines");
    }
    let _ = writeln!(out, "  occurrences, file by file:");
    for (path, lines) in &p.by_file {
        let _ = writeln!(out, "    {path}");
        for (line, kind, text) in lines {
            let short: String = text.chars().take(160).collect();
            let _ = writeln!(out, "      {line}: [{}] {short}", kind.name());
        }
    }
    out
}

/// What to run in the renamed tree afterwards, in this order.
const AFTERWARDS: &str = "Then, in the renamed tree (each regenerates what the rename changed; none is run here, \
since xtask starts no first-party program):
  cargo fmt --all (the renamed identifiers wrap some lines differently)
  cargo xtask regenerate
  the lock command `cargo xtask check`'s interface gate names for each generated crate (a lock
      is recorded afresh: every minor changes with the library's name)
  python3 -I security/random/tools/seed_reference.py
  python3 -I runtime/onbf/verify/tools/make_fixture.py > runtime/onbf/verify/tests/vectors/kernel-block.txt
  cargo test --package onbf-first -- --ignored write_corpus_index
  cargo metadata --locked --offline --format-version 1 > /dev/null
  cargo xtask product-name-gate";

/// `cargo xtask rename-origins [--root DIR] [--changed-since BASE] [--by-file] [--dry-run]`, or
/// `cargo xtask rename-origins --print FILE`.
pub(crate) fn run(args: &[&str]) -> Result {
    let mut root = repo_root();
    let mut since = None;
    let mut by_file = false;
    let mut dry = false;
    let mut print = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match *arg {
            "--root" => {
                root = PathBuf::from(
                    rest.next()
                        .ok_or("rename-origins: --root needs a directory")?,
                )
            }
            "--changed-since" => {
                since = Some(
                    *rest
                        .next()
                        .ok_or("rename-origins: --changed-since needs a commit")?,
                )
            }
            "--by-file" => by_file = true,
            "--dry-run" => dry = true,
            "--print" => print = Some(*rest.next().ok_or("rename-origins: --print needs a file")?),
            other => return Err(format!("rename-origins: unknown argument `{other}`")),
        }
    }
    if let Some(file) = print {
        // A file's renamed text, written nowhere: how CLAUDE.md's new revision is made (ruling Q2).
        let p = pass(&root, &[file.to_string()], true)?;
        let text = match p.writes.into_iter().next() {
            Some((_, bytes)) => bytes,
            None => read_file(&root.join(file))?,
        };
        print!("{}", String::from_utf8_lossy(&text));
        return Ok(());
    }
    let top = git(&root, &["rev-parse", "--show-toplevel"])
        .ok_or_else(|| format!("rename-origins: {} is not a git checkout", root.display()))?;
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim());
    if top.canonicalize().ok() != root.canonicalize().ok() {
        return Err(format!(
            "rename-origins: {} is not the top of its checkout",
            root.display()
        ));
    }
    let dirty =
        git(&root, &["status", "--porcelain"]).ok_or("rename-origins: `git status` failed")?;
    if !dirty.is_empty() && !dry {
        return Err("rename-origins: the tree has uncommitted changes; commit them first, so the rename is a commit of its own".into());
    }
    let paths = match since {
        None => all_paths(&root)?,
        Some(base) => {
            let diff = git(&root, &["diff", "--name-only", "--no-renames", "-z", base])
                .ok_or_else(|| format!("rename-origins: `git diff {base}` failed"))?;
            let mut paths: Vec<String> = diff
                .split(|&b| b == 0)
                .filter(|p| !p.is_empty())
                .map(|p| String::from_utf8_lossy(p).into_owned())
                .collect();
            paths.sort();
            paths
        }
    };
    let p = pass(&root, &paths, false)?;
    if since.is_none() {
        let problems = stale(&p.used);
        if !problems.is_empty() && !dry {
            return Err(format!(
                "rename-origins: nothing written:\n  {}",
                problems.join("\n  ")
            ));
        }
        for problem in &problems {
            println!("xtask: rename-origins (dry run): {problem}");
        }
    }
    print!(
        "xtask: rename-origins{}: {}",
        if dry {
            " (dry run, nothing written)"
        } else {
            ""
        },
        report(&p, by_file)
    );
    if !p.binary.is_empty() {
        // No rule rewrites a binary file but the archives: what is left is for a regeneration
        // step below to write again, or for the table to keep; the gate refuses it until then.
        println!(
            "  binary files that still hold the old name, for the steps below or the table: {}",
            p.binary.len()
        );
        for (path, at, kind) in p.binary.iter().filter(|_| by_file) {
            println!("    {path}: byte {at}: {}", kind.name());
        }
    }
    if dry {
        return Ok(());
    }
    for (path, bytes) in &p.writes {
        fs::write(root.join(path), bytes).map_err(|e| format!("{path}: {e}"))?;
    }
    let mut emptied = BTreeSet::new();
    for (old, new) in &p.moves {
        let to = root.join(new);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::rename(root.join(old), &to).map_err(|e| format!("{old} -> {new}: {e}"))?;
        let mut dir = Path::new(old).parent();
        while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
            emptied.insert(d.to_path_buf());
            dir = d.parent();
        }
    }
    // The directories the moves left empty, deepest first.
    for dir in emptied.iter().rev() {
        let full = root.join(dir);
        if fs::read_dir(&full).is_ok_and(|mut d| d.next().is_none()) {
            fs::remove_dir(&full).map_err(|e| format!("{}: {e}", full.display()))?;
        }
    }
    println!("{AFTERWARDS}");
    Ok(())
}

/// The prefix of the variables `xtask` reads, since the rename.
const NEW_PREFIX: &str = "ORIGINS_";
/// The prefix they had before it, kept by the table's entry "refuses the old names, so a
/// setting is never silently ignored".
const OLD_PREFIX: &str = "ORIGIN_";

/// Refuses a variable of the environment set under the old name of one `xtask` reads (the
/// coordinating session's ruling, 2026-11-30): set so, it would be ignored, and a boot or a gate
/// would run with settings it was not given. Only those names are refused: a variable another
/// tool sets with the same first letters is none of `xtask`'s business.
pub(crate) fn refuse_old_variables() -> Result {
    refuse_old_names(
        std::env::vars_os().filter_map(|(name, _)| name.into_string().ok()),
        &reads_variable,
        &[crate::loom::SEARCH_FAMILY],
    )
}

/// Whether `xtask` reads the variable `name`, asked of the modules that read them: the boot
/// settings (which keep their names private and answer only this), Loom's two switches, and the
/// turn lock's. The turn lock's keeps its name until TASKS item 215's step 2, so no old name
/// becomes it and it is not refused until then.
fn reads_variable(name: &str) -> bool {
    crate::settings::reads(name)
        || [
            crate::loom::DEEP,
            crate::loom::EXPERIMENT,
            crate::turns::HELD,
        ]
        .contains(&name)
}

/// The name a variable set under the old prefix has since the rename, by the rename's rule for
/// variables: the prefix with the letter the rename adds. `None` for a name without the old
/// prefix.
fn new_name(name: &str) -> Option<String> {
    name.strip_prefix(OLD_PREFIX)
        .map(|rest| format!("{NEW_PREFIX}{rest}"))
}

/// [`refuse_old_variables`] on the names given: `reads` says whether `xtask` reads a variable,
/// and `families` are the prefixes it reads every variable of.
fn refuse_old_names(
    names: impl Iterator<Item = String>,
    reads: &dyn Fn(&str) -> bool,
    families: &[&str],
) -> Result {
    let mut refused = BTreeSet::new();
    for name in names {
        let Some(now) = new_name(&name) else {
            continue;
        };
        if reads(&now) || families.iter().any(|family| now.starts_with(family)) {
            refused.insert(format!("{name} is now {now}"));
        }
    }
    if refused.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the product is ORIGINS (TASKS item 215), and so are the variables xtask reads: {}",
        refused.into_iter().collect::<Vec<_>>().join("; ")
    ))
}

/// `cargo xtask product-name-gate`: every occurrence of the six letters in every tracked file
/// (text and binary) and path is the new name, English, or kept by the table, and every keep
/// entry and hand fix in the table still applies to something.
pub(crate) fn gate(args: &[&str]) -> Result {
    let root = match args {
        [] => repo_root(),
        ["--root", dir] => PathBuf::from(dir),
        _ => return Err("product-name-gate [--root DIR]".into()),
    };
    let paths = all_paths(&root)?;
    let p = pass(&root, &paths, true)?;
    let mut findings = Vec::new();
    for (path, lines) in &p.by_file {
        for (line, kind, text) in lines {
            let short: String = text.chars().take(120).collect();
            findings.push(format!(
                "{path}:{line}: the old name ({}): {short}",
                kind.name()
            ));
        }
    }
    for (path, line, why, text) in &p.judged {
        let short: String = text.chars().take(120).collect();
        findings.push(format!(
            "{path}:{line}: the old name {why}, left for a person: rename it by hand, or keep it in the table as another body's name: {short}"
        ));
    }
    for (old, new) in &p.moves {
        findings.push(format!(
            "the path {old} holds the old name: it becomes {new}"
        ));
    }
    for (path, at, kind) in &p.binary {
        findings.push(format!(
            "{path}: byte {at}: the old name ({}) in a binary file",
            kind.name()
        ));
    }
    for (path, _) in &p.writes {
        if !p.by_file.iter().any(|(f, _)| f == path) {
            findings.push(format!(
                "{path}: rename-origins would still change it (an archive, a hand fix or a note)"
            ));
        }
    }
    findings.extend(stale(&p.used));
    if !findings.is_empty() {
        let shown: Vec<_> = findings.iter().take(60).cloned().collect();
        return Err(format!(
            "product-name gate (TASKS item 215): {} findings; `cargo xtask rename-origins` renames them, or the table keeps them with a reason:\n  {}{}",
            findings.len(),
            shown.join("\n  "),
            if findings.len() > shown.len() {
                "\n  …"
            } else {
                ""
            }
        ));
    }
    let kept: usize = p.kept.values().sum();
    println!(
        "xtask: product-name gate (TASKS item 215): {} files and their paths read; every occurrence of the six letters is the new name, English, or kept by the table ({} kept, by {} entries and the regions), and every entry and hand fix still applies",
        count(p.read),
        count(kept),
        table::KEPT.len()
    );
    Ok(())
}
