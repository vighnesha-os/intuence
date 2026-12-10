//! The product is Intuence Operating System (TASKS items 215 and 263; owner items 519 to 524).
//! `cargo xtask rename-product --formats FILE` rewrites the old names, and `cargo xtask
//! product-name-gate`, part of `check`, refuses them wherever the table does not keep them.
//!
//! One table (`product_name/table.rs`) serves both, so the gate refuses exactly what the command
//! would rename. The old names are anchored on two sets of six letters, `origin` and `arnava`, in
//! any case:
//! - **What is not the old name:** English words built on the first (`original`, `originate`,
//!   `origination`), the bare English word in lower case, git's remote, and the six letters
//!   inside a longer word in title case (`CallOrigin`).
//! - **What is kept** (item 424 part 14, ruling 6 of TASKS item 263): whole files, exact forms
//!   around an occurrence, the bare English word in listed files, and regions marked in a
//!   document. Bytes of a fixed width become brand-free values chosen by function (item 528
//!   (5)), and the possessive becomes "the system's", or "the project's" before the project's
//!   work (item 528 (7)).
//! - **What is left for a person** (the reword list): the name where a sentence cannot take the
//!   full name, by the strict reading of item 522 (ruling 1): after "of", "a" or "the" (no
//!   article before the full name, item 528 (7)), before a name
//!   that is not one of the six components, in a hyphenated compound, and in capitals among
//!   capitals. The tool never guesses.
//! - **Everything else is renamed:** the product to "Intuence Operating System", its six
//!   components to "Intuence Desktop" and the like, OriginFS to IntuenceFS, identifiers to
//!   `intuence`, `Intuence` or `INTUENCE` (ruling 3), and the decimal length in front of a
//!   mangled name with them.
//!
//! The formats' names are a parameter ([`formats`], owner item 523): the command refuses to run
//! without a set, and renames the container's acronym, its extensions, its magics and its names
//! for people by the set it is given. The repository's address is not the command's: it moved in
//! a pull request of its own (item 524), and its old forms are kept as records that forward.
//!
//! The command changes text files and paths, rebuilds the initramfs in place, applies the
//! table's hand fixes, adds part 14's dated note to the kept documents, and lists the bytes that
//! carry the name with the vectors that must be made again (ruling 5); it makes none of them.
//! The dated records (the task list, the QA reports and the dated reviews) are not kept whole
//! (item 528 (4)'s reading of 2026-12-10): the first run lists the hashes of their lines that
//! hold an earlier name, adds a head line to each, and writes the map of the earlier names it
//! points to; the gate keeps exactly the listed lines and checks every other. It
//! never touches `CLAUDE.md`, which changes in a records pull request of its own (item 106), and
//! it starts no first-party program: what must be regenerated afterwards it prints, as commands
//! to run in the renamed tree. It refuses a tree with uncommitted changes, and works out every
//! change before it writes any.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::documents::{git, tracked_paths, tree_paths};
use crate::{Result, read_file, repo_root};

mod bytes;
pub(crate) mod formats;
mod table;
#[cfg(test)]
mod tests;

use formats::{FormatSet, OLD_ACRONYM};
use table::{End, Keep, Scope};

/// The first old name's six letters, in lower case.
const LETTERS: &[u8; 6] = table::LOWER;
/// The second's (the name the public pages used from 2026-12-02, owner item 449).
const ARNAVA: &[u8; 6] = table::ARNAVA;

/// What the bytes after `origin` may start with for the occurrence to be an English word built
/// on them ("original", "originate", "origination"), which is not the old name.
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
    /// Not the old name: an English word, git's remote, or the letters inside a longer word.
    NotTheName,
    /// Kept, by the table's entry or the region of this name.
    Kept(&'static str),
    /// Left for a person: where the sentence cannot take the full name, or the six letters may be
    /// part of another body's name (after "of", "Certificate" or a capitalised word). Not
    /// renamed; the gate refuses it until a person rewords it or the table keeps it.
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
    FullName,
    ShortName,
    EditionOrComponent,
    FormatExpansion,
    Possessive,
    Filesystem,
    BootPath,
    LogPrefix,
    Label,
    Variable,
    Interface,
    SystemInterface,
    Article,
    Identifier,
    Mangled,
    FormatAcronym,
    FormatExtension,
    FormatMagic,
    FormatAbbreviation,
    SigningContext,
    SigningRole,
    FixedBytes,
    ProjectPossessive,
    ByteSpelling,
}

impl Kind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::FullName => "the old full name, now the full name (ruling 1)",
            Self::ShortName => "the old short name, now the full name (ruling 1)",
            Self::EditionOrComponent => "the six components' prefix (ruling 1)",
            Self::FormatExpansion => "a format's name for people, from the set (item 523)",
            Self::Possessive => "the possessive, now \"the system's\" (item 528 (7))",
            Self::ProjectPossessive => {
                "the possessive of the project's work, now \"the project's\" (item 528 (7))"
            }
            Self::Filesystem => "IntuenceFS (ruling 2)",
            Self::BootPath => "the boot path (ruling 5)",
            Self::LogPrefix => "boot log prefixes and their matchers (ruling 5)",
            Self::Label => "labels that bytes are derived from (ruling 5)",
            Self::Variable => "variables, constants and macros (ruling 3)",
            Self::Interface => "interface names and SDK modules (ruling 3)",
            Self::SystemInterface => {
                "the system's own interfaces, the core library and the generator's names from them, now system (item 528 (10))"
            }
            Self::Article => {
                "\"an\" before a renamed word that now starts with a consonant, now \"a\" (\"an ONBF\" becomes \"a VNBF\")"
            }
            Self::Identifier => "crates, paths, generated and C names, flags, tools (ruling 3)",
            Self::Mangled => "mangled names, their lengths with them (ruling 3)",
            Self::FormatAcronym => "the container's acronym, from the set (item 523)",
            Self::FormatExtension => "the formats' extensions, from the set (item 523)",
            Self::FormatMagic => "the formats' 8-byte magics, from the set (item 523)",
            Self::FormatAbbreviation => {
                "the formats' other names, from the set (items 527 (4), 528 (2))"
            }
            Self::FixedBytes => "fixed-width bytes, brand-free by function (item 528 (5))",
            Self::ByteSpelling => {
                "the formats' old letters spelled as bytes (a list, hex, decimal, escapes), from the set (round 15)"
            }
            Self::SigningContext => "the signing contexts, `<acronym>/1/` (item 527 (1))",
            Self::SigningRole => {
                "the signing roles named for the product, by the set's word (item 527 (1))"
            }
        }
    }
}

/// A file's text as the classifier sees it: its path from the root, its bytes, and the ranges a
/// region keeps.
struct Text<'a> {
    path: &'a str,
    bytes: &'a [u8],
    regions: Vec<(Range<usize>, &'static str)>,
    /// The formats' names, for a format's name for people; the gate, which writes nothing,
    /// has none.
    set: Option<&'a FormatSet>,
}

/// Where either name's six letters occur in `bytes`, in any case.
fn occurrences(bytes: &[u8]) -> Vec<usize> {
    let mut at = Vec::new();
    let mut i = 0;
    while i + LETTERS.len() <= bytes.len() {
        let six = &bytes[i..i + LETTERS.len()];
        if six.eq_ignore_ascii_case(LETTERS) || six.eq_ignore_ascii_case(ARNAVA) {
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

/// Whether `path` matches `pattern`: the same text, or the text around its `*`s, each standing
/// for any run of bytes, `/` included.
pub(crate) fn matches_path(pattern: &str, path: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = path.strip_prefix(parts.next().unwrap_or_default()) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    // The leftmost place for each middle part leaves the most room for the rest.
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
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
    }
}

/// Whether the occurrence at `i` is the bare word: no identifier byte, `-` or `/` touching it,
/// not the first part of a dotted name (`word.core`), though `word.0` is the bare word, and not
/// opening a string (`"word …"` is sample text, the product's).
fn bare_word(bytes: &[u8], i: usize) -> bool {
    bare_word_to(bytes, i, i + LETTERS.len())
}

/// [`bare_word`] for the word from `i` to `end`.
fn bare_word_to(bytes: &[u8], i: usize, end: usize) -> bool {
    let before = i.checked_sub(1).map(|j| bytes[j]);
    let after = bytes.get(end).copied();
    let next = bytes.get(end + 1).copied();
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
    for (pattern, rows, headings, name) in table::SHAPED {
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
                    out.push((from..start, *name));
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
            out.push((from..at, *name));
        }
    }
    if table::QUOTES
        .iter()
        .any(|pattern| matches_path(pattern, path))
    {
        out.extend(quoted_cells(&text));
    }
    Ok(out)
}

/// The requirement cells of a matrix's rows, which quote CLAUDE.md word for word: the second
/// cell of each row whose first is an ID (`S3-57`, `H-14`). The other cells name paths and
/// crates, which follow the rename.
fn quoted_cells(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let mut out = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let Some(id_end) = line.strip_prefix("| ").and_then(|row| row.find(" | ")) else {
            continue;
        };
        let id = &line[2..2 + id_end];
        if !(id.starts_with(|c: char| c.is_ascii_uppercase())
            && id.contains('-')
            && id.bytes().any(|b| b.is_ascii_digit()))
        {
            continue;
        }
        let from = 2 + id_end + 3;
        if let Some(len) = line[from..].find(" | ") {
            out.push((start + from..start + from + len, table::QUOTES_NAME));
        }
    }
    out
}

/// What the occurrence at `i` is.
fn classify(t: &Text, i: usize) -> Result<Verdict> {
    let six = &t.bytes[i..i + LETTERS.len()];
    let after = &t.bytes[i + LETTERS.len()..];
    if six.eq_ignore_ascii_case(LETTERS) && ENGLISH_ENDINGS.iter().any(|e| starts_with_ci(after, e))
    {
        return Ok(Verdict::NotTheName);
    }
    let region = |dated: bool| {
        t.regions
            .iter()
            .find(|(r, name)| (*name == table::DATED_LINES) == dated && r.contains(&i))
            .map(|(_, name)| *name)
    };
    if let Some(name) = region(false) {
        return Ok(Verdict::Kept(name));
    }
    if let Some(keep) = table::KEPT.iter().find(|k| k.keeps(t, i)) {
        return Ok(Verdict::Kept(keep.name));
    }
    // A dated record's kept line keeps what no entry of the table does (item 528 (4)).
    if let Some(name) = region(true) {
        return Ok(Verdict::Kept(name));
    }
    rename(t, i)
}

/// The case six letters are written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Lower,
    Upper,
    Title,
}

/// The case of `six`, or `None` for mixed case.
fn case_of(six: &[u8]) -> Option<Case> {
    if six.iter().all(u8::is_ascii_lowercase) {
        Some(Case::Lower)
    } else if six.iter().all(u8::is_ascii_uppercase) {
        Some(Case::Upper)
    } else if six[0].is_ascii_uppercase() && six[1..].iter().all(u8::is_ascii_lowercase) {
        Some(Case::Title)
    } else {
        None
    }
}

/// The new name as an identifier in `case` (ruling 3).
fn identifier(case: Case) -> &'static str {
    match case {
        Case::Lower => table::NEW_LOWER,
        Case::Upper => table::NEW_UPPER,
        Case::Title => table::NEW_TITLE,
    }
}

/// Where the old name at `i` ends: after its six letters and, for `origin`, after the `s` that
/// made it ORIGINS, in the same case. `None` for an `s` in another case (`Origins`).
fn name_end(bytes: &[u8], i: usize) -> Option<usize> {
    let six = &bytes[i..i + LETTERS.len()];
    let end = i + LETTERS.len();
    let Some(&s) = bytes.get(end).filter(|b| b.eq_ignore_ascii_case(&b's')) else {
        return Some(end);
    };
    if !six.eq_ignore_ascii_case(LETTERS) {
        return Some(end);
    }
    match (case_of(six), s) {
        (Some(Case::Upper), b'S') | (Some(Case::Lower), b's') => Some(end + 1),
        _ => None,
    }
}

/// A rename of `range` to `new`.
fn renamed(kind: Kind, range: Range<usize>, new: &str) -> Verdict {
    Verdict::Renamed {
        kind,
        range,
        new: new.to_string(),
    }
}

/// How the occurrence at `i` is renamed, or why it is not.
fn rename(t: &Text, i: usize) -> Result<Verdict> {
    let bytes = t.bytes;
    let six = &bytes[i..i + LETTERS.len()];
    let Some(case) = case_of(six) else {
        let line = 1 + bytes[..i].iter().filter(|&&b| b == b'\n').count();
        return Err(format!(
            "{}:{line}: the six letters in mixed case ({}): neither a rule nor the table says what they become",
            t.path,
            String::from_utf8_lossy(six)
        ));
    };
    let Some(end) = name_end(bytes, i) else {
        return Ok(Verdict::Judge(
            "\"Origins\" in title case: the English word or the old name",
        ));
    };
    if case != Case::Upper
        && let Some(verdict) = mangled(bytes, i, case)
    {
        return Ok(verdict);
    }
    if let Some(verdict) = by_function(t, i) {
        return Ok(verdict);
    }
    if let Some(verdict) = system_interface(t, i) {
        return Ok(verdict);
    }
    let before = i.checked_sub(1).map(|j| bytes[j]);
    let next = bytes.get(end).copied();
    let rest = &bytes[end..];
    match case {
        Case::Lower => return Ok(signing(t, i).unwrap_or_else(|| lower(bytes, i, end))),
        Case::Upper if rest.starts_with(b"FS") => {
            // IntuenceFS keeps its name; its 8-byte magic goes brand-free, the set's value
            // (item 528 (5)).
            let magic = i + formats::OLD_FILESYSTEM_MAGIC.len();
            return Ok(match t.set {
                Some(set)
                    if bytes[i..].starts_with(formats::OLD_FILESYSTEM_MAGIC.as_bytes())
                        && !bytes.get(magic).copied().is_some_and(word_byte) =>
                {
                    renamed(Kind::FixedBytes, i..magic, &set.fs_magic)
                }
                _ => Verdict::Judge(
                    "the filesystem in capitals (ORIGINSFS, or the magic joined to a word): a person decides",
                ),
            });
        }
        Case::Title if rest.starts_with(b"FS") || rest.starts_with(b"Fs") => {
            return Ok(renamed(Kind::Filesystem, i..end + 2, table::NEW_FILESYSTEM));
        }
        Case::Upper if next.is_some_and(word_byte) || before.is_some_and(word_byte) => {
            let kind = if next == Some(b'_') || before == Some(b'_') {
                Kind::Variable
            } else {
                Kind::Identifier
            };
            return Ok(renamed(kind, i..without_os(bytes, end), table::NEW_UPPER));
        }
        // The boot partition's folder, written as a path or joined after `EFI` the way the
        // tools lay the partition out: the loader reads `\EFI\<NEW_UPPER>\`.
        Case::Upper
            if matches!(before, Some(b'\\' | b'/'))
                || matches!(next, Some(b'\\' | b'/'))
                || bytes[..i].ends_with(b"join(\"EFI\").join(\"") =>
        {
            return Ok(renamed(Kind::BootPath, i..end, table::NEW_UPPER));
        }
        Case::Upper if rust_constant(t, i, end) => {
            return Ok(renamed(Kind::Variable, i..end, table::NEW_UPPER));
        }
        Case::Title if before.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) => {
            // Inside a longer word: `CallOrigin`, the system-call origin.
            return Ok(Verdict::NotTheName);
        }
        Case::Title
            if next.is_some_and(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                || before == Some(b'_') =>
        {
            return Ok(renamed(Kind::Identifier, i..end, table::NEW_TITLE));
        }
        Case::Title if next.is_some_and(|b| b.is_ascii_lowercase()) => {
            return Ok(Verdict::Judge("the name joined to a word"));
        }
        _ => {}
    }
    prose(t, i, end, case)
}

/// Whether the capitals from `i` to `end` name a constant in Rust code, as
/// `const ORIGIN: [Processor; 4]` and `for cpu in ORIGIN {`: a Rust file, outside a line comment
/// and a string on its line, and followed by punctuation rather than a word. The full name there
/// would not parse.
fn rust_constant(t: &Text, i: usize, end: usize) -> bool {
    let bytes = t.bytes;
    let after = bytes[end..].iter().find(|&&b| b != b' ');
    if !t.path.ends_with(".rs") || !after.is_some_and(|b| b":;,.{}()[]".contains(b)) {
        return false;
    }
    let start = bytes[..i]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |n| n + 1);
    let (mut quoted, mut k) = (false, start);
    while k < i {
        match bytes[k] {
            b'\\' if quoted => k += 1,
            b'"' => quoted = !quoted,
            b'/' if !quoted && bytes.get(k + 1) == Some(&b'/') => return false,
            _ => {}
        }
        k += 1;
    }
    !quoted
}

/// The lower-case occurrence from `i` to `end`: `origin` standing alone is the English word, and
/// so is git's remote; anything else is an identifier.
fn lower(bytes: &[u8], i: usize, end: usize) -> Verdict {
    let origin = bytes[i..i + LETTERS.len()] == *LETTERS;
    if origin && (bare_word_to(bytes, i, end) || git_remote(bytes, i, end)) {
        return Verdict::NotTheName;
    }
    renamed(
        lower_kind(bytes, i, end),
        i..without_os(bytes, end),
        table::NEW_LOWER,
    )
}

/// Where `before`, the text written so far, ends in the article "an" (or "An") for a word whose
/// old form starts with a vowel and whose new form does not: the index of its "n", which goes.
/// "an ONBF image" becomes "a VNBF image", and "an `.ose`" becomes "a `.program`". A backtick,
/// quote, asterisk, bracket or dot may stand between the article and the word.
fn article_n(before: &[u8], old: &[u8], new: &str) -> Option<usize> {
    let first = |word: &[u8]| word.iter().copied().find(|b| *b != b'.');
    let vowel = |b: u8| b"aeiouAEIOU".contains(&b);
    let (was, now) = (first(old)?, first(new.as_bytes())?);
    if !vowel(was) || vowel(now) || !now.is_ascii_alphabetic() {
        return None;
    }
    let mut end = before.len();
    for marks in [&b"`\"*("[..], &b"."[..]] {
        if end > 0 && marks.contains(&before[end - 1]) {
            end -= 1;
        }
    }
    let at = end.checked_sub(3)?;
    let article = &before[at..end];
    let alone = at == 0 || !before[at - 1].is_ascii_alphanumeric();
    ((article == b"an " || article == b"An ") && alone).then_some(at + 1)
}

/// Where the rename of a name ending at `end` stops: past an "-os" or "_os" (or "_OS") that ends
/// the identifier or a part of it, which the new name never takes (owner item 522; item 528 (6):
/// the gate refuses `INTUENCE_OS` and `intuence_os`). `origin-os` becomes `intuence`, and
/// `test_x_origin_os` becomes `test_x_intuence`.
fn without_os(bytes: &[u8], end: usize) -> usize {
    let dropped = [b"-os".as_slice(), b"_os", b"_OS"]
        .iter()
        .any(|os| bytes[end..].starts_with(os))
        && !bytes.get(end + 3).is_some_and(u8::is_ascii_alphanumeric);
    if dropped { end + 3 } else { end }
}

/// The fixed-width bytes at `i` that item 528 (5) makes brand-free, chosen by function: the
/// table's form around the occurrence, and what it becomes.
fn by_function(t: &Text, i: usize) -> Option<Verdict> {
    table::BY_FUNCTION.iter().find_map(|f| {
        if !f.files.is_empty() && !f.files.iter().any(|p| matches_path(p, t.path)) {
            return None;
        }
        let start = i.checked_sub(occurrences(f.old.as_bytes()).first().copied()?)?;
        form_at(t.bytes, i, f.old.as_bytes(), table::End::Any)
            .then(|| renamed(Kind::FixedBytes, start..start + f.old.len(), f.new))
    })
}

/// Item 528 (10): the three interfaces the system itself serves, `origin.kernel`,
/// `origin.directory` and `origin.core` (the core library's name as well, and the directive's
/// `origins.core`), become `system.*`, a name that no later rename changes. What the generator
/// derives from a library's name follows it, since it is ABI too: the module and the exported
/// symbols (`origin_kernel`, `origin_kernel_clock_read`), the C header's path
/// (`origin/kernel.h`) and the C macros (`ORIGIN_KERNEL_MAX_MESSAGE_HANDLES`). The crates named
/// after them keep ruling 3: `origin_core`, `origin_kernel_client` and its variable,
/// `origin_directory_service`, and `origin_directory` where a path starts with the crate.
/// Item 528 (9): when the set names the interface language, its fingerprint label
/// `origin.oidl.interface.v1` loses the product's name, and the language's letters follow by
/// the set's token.
fn system_interface(t: &Text, i: usize) -> Option<Verdict> {
    let bytes = t.bytes;
    let rest = &bytes[i..];
    let to_system = |len: usize, upper: bool| {
        let word = if upper {
            table::SYSTEM_WORD.to_ascii_uppercase()
        } else {
            table::SYSTEM_WORD.to_string()
        };
        // "an `origin.core`" becomes "a `system.core`": the article follows the new word.
        let quote = usize::from(i > 0 && matches!(bytes[i - 1], b'`' | b'"'));
        let article = (i >= quote + 3)
            .then(|| &bytes[i - quote - 3..i - quote])
            .filter(|a| *a == b"an " || *a == b"An ")
            .filter(|_| {
                let at = i - quote - 3;
                at == 0 || !bytes[at - 1].is_ascii_alphanumeric()
            });
        let (start, new) = match article {
            Some(a) => {
                let capital = if a[0] == b'A' { "A" } else { "a" };
                let quoted = String::from_utf8_lossy(&bytes[i - quote..i]);
                (i - quote - 3, format!("{capital} {quoted}{word}"))
            }
            None => (i, word),
        };
        Some(Verdict::Renamed {
            kind: Kind::SystemInterface,
            range: start..i + len,
            new,
        })
    };
    let alnum = |k: usize| bytes.get(k).is_some_and(u8::is_ascii_alphanumeric);
    // `origin.kernel` and the others; `origin/kernel.h` and `origin_kernel`, the generator's.
    for (word, separators, names) in [
        ("origins", &b"."[..], table::SYSTEM_INTERFACES),
        ("origin", &b"."[..], table::SYSTEM_INTERFACES),
        ("origin", &b"/_"[..], table::SYSTEM_DERIVED),
        ("ORIGIN", &b"_"[..], table::SYSTEM_DERIVED),
    ] {
        let Some(after) = rest.strip_prefix(word.as_bytes()) else {
            continue;
        };
        let Some(&separator) = after.first().filter(|b| separators.contains(b)) else {
            continue;
        };
        let upper = word == "ORIGIN";
        let Some(name) = names.iter().find(|n| {
            let n = if upper {
                n.to_ascii_uppercase()
            } else {
                n.to_string()
            };
            after[1..].starts_with(n.as_bytes())
        }) else {
            continue;
        };
        let end = i + word.len() + 1 + name.len();
        let next = bytes.get(end).copied();
        let fits = match separator {
            // A symbol or macro goes on with `_`; any other letter makes another word.
            b'_' => !alnum(end),
            b'/' => matches!(next, Some(b'.' | b'/')),
            _ => !alnum(end) && next != Some(b'_'),
        };
        if !fits {
            continue;
        }
        let whole_word: Vec<u8> = bytes[i..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .copied()
            .collect();
        if table::SYSTEM_CRATES
            .iter()
            .any(|c| c.as_bytes().eq_ignore_ascii_case(&whole_word))
        {
            return None;
        }
        // `use origin_directory::…`: the crate, where a path starts with it.
        if separator == b'_'
            && !upper
            && bytes[end..].starts_with(b"::")
            && !bytes[..i].ends_with(b"::")
            && whole_word.len() == end - i
        {
            return None;
        }
        return to_system(word.len(), upper);
    }
    let idl = t.set.is_some_and(|s| s.idl_name.is_some());
    (idl && rest.starts_with(b"origin.oidl.interface")).then(|| renamed(Kind::Label, i..i + 7, ""))
}

/// The signing context or role at `i`, by item 527 (1): `origin/onbf/1/` becomes the set's
/// `<acronym>/1/`, with the role after it if it is one of the product's, and a role standing
/// alone (`the role origin-kernel`, `TEST-ONLY-origin-kernel.ed25519`) takes the set's word.
/// Without a set (the gate), each is still the old name.
fn signing(t: &Text, i: usize) -> Option<Verdict> {
    let bytes = t.bytes;
    let word = t.set.map_or(table::NEW_LOWER, |s| s.roles.as_str());
    let role_at = |j: usize| -> Option<(usize, String)> {
        let rest = bytes[j..].strip_prefix(&LETTERS[..])?.strip_prefix(b"-")?;
        let role = table::SIGNING_ROLES
            .iter()
            .find(|r| rest.starts_with(r.as_bytes()))?;
        let end = j + LETTERS.len() + 1 + role.len();
        let next = bytes.get(end).copied();
        (!next.is_some_and(|b| word_byte(b) || b == b'-' || b == b':'))
            .then(|| (end, format!("{word}-{role}")))
    };
    if bytes[i..].starts_with(table::OLD_CONTEXT.as_bytes()) {
        let acronym = t
            .set
            .map_or_else(|| OLD_ACRONYM.to_string(), |s| s.acronym.clone());
        let at = i + table::OLD_CONTEXT.len();
        let (end, role) = role_at(at).unwrap_or((at, String::new()));
        let new = format!("{}/1/{role}", acronym.to_ascii_lowercase());
        return Some(renamed(Kind::SigningContext, i..end, &new));
    }
    let before = i.checked_sub(1).map(|j| bytes[j]);
    if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    role_at(i).map(|(end, new)| renamed(Kind::SigningRole, i..end, &new))
}

/// Whether the occurrence at `i` is git's remote: `origin/main`, `refs/remotes/origin/…`, though
/// not ONBF's signature context `origin/onbf/…`, which is the product's.
fn git_remote(bytes: &[u8], i: usize, end: usize) -> bool {
    if end != i + LETTERS.len() || bytes.get(end) != Some(&b'/') {
        return false;
    }
    let rest = &bytes[end + 1..];
    if starts_with_ci(rest, b"onbf/") || !rest.first().is_some_and(u8::is_ascii_alphanumeric) {
        return false;
    }
    match i.checked_sub(1).map(|j| bytes[j]) {
        None => true,
        Some(b'/') => bytes[..i].ends_with(b"remotes/"),
        // A C include, `#include <origin/fixture/echo.h>`: a generated header's path.
        Some(b'<') => false,
        Some(b) => !(word_byte(b) || b == b'-' || b == b'.'),
    }
}

/// What a lower-case identifier is, for the report.
fn lower_kind(bytes: &[u8], i: usize, end: usize) -> Kind {
    let after = &bytes[end..];
    if after.starts_with(b"-kernel:") || after.starts_with(b"-boot:") {
        return Kind::LogPrefix;
    }
    if after.starts_with(b".oidl.interface") {
        return Kind::Label;
    }
    let tail: Vec<u8> = bytes[..i]
        .iter()
        .rev()
        .take(6)
        .rev()
        .map(u8::to_ascii_lowercase)
        .collect();
    if tail.ends_with(b"efi\\") || tail.ends_with(b"efi/") {
        return Kind::BootPath;
    }
    let next = after.first().copied();
    if (matches!(next, Some(b'.' | b'/')) && after.get(1).is_some_and(u8::is_ascii_lowercase))
        || after.starts_with(b"::")
    {
        return Kind::Interface;
    }
    Kind::Identifier
}

/// The occurrence at `i` as the start of a mangled name (`16origin_boot_uefi`, Rust's v0 and
/// legacy schemes alike): the decimal length in front of it grows with every old name the
/// identifier holds.
fn mangled(bytes: &[u8], i: usize, case: Case) -> Option<Verdict> {
    let mut start = i;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == i {
        return None;
    }
    let length: usize = std::str::from_utf8(&bytes[start..i]).ok()?.parse().ok()?;
    if length <= LETTERS.len()
        || i + length > bytes.len()
        || !bytes[i..i + length].iter().copied().all(word_byte)
    {
        return None;
    }
    let span = &bytes[i..i + length];
    let grown: usize = occurrences(span)
        .into_iter()
        .map(|at| {
            let end = name_end(span, at).unwrap_or(at + LETTERS.len());
            table::NEW_LOWER.len() - (end - at)
        })
        .sum();
    let end = name_end(bytes, i)?;
    Some(renamed(
        Kind::Mangled,
        start..end,
        &format!("{}{}", length + grown, identifier(case)),
    ))
}

/// The name in running text (title case, or capitals standing alone), by the strict reading of
/// item 522 (ruling 1): the full name with no article, the six components' prefix, "the system's"
/// or "the project's" for the possessive (item 528 (7)), or a format's name for people from the
/// set; anywhere else, a person rewords the sentence.
fn prose(t: &Text, i: usize, mut end: usize, case: Case) -> Result<Verdict> {
    let bytes = t.bytes;
    if let Some(why) = needs_judgement(bytes, i) {
        return Ok(Verdict::Judge(why));
    }
    let os =
        bytes[end..].starts_with(b" OS") && !bytes.get(end + 3).copied().is_some_and(word_byte);
    if os {
        end += 3;
    }
    let rest = &bytes[end..];
    let letter = |k: usize| rest.get(k).is_some_and(u8::is_ascii_alphabetic);
    for mark in ["'s", "\u{2019}s"] {
        if rest.starts_with(mark.as_bytes()) && !letter(mark.len()) {
            return Ok(possessive(
                bytes,
                i,
                end + mark.len(),
                mark.starts_with('\''),
            ));
        }
    }
    let quoted = bytes[..i].ends_with(b"'") || bytes[..i].ends_with("\u{2018}".as_bytes());
    if bytes[end - 1] == b'S' && !quoted {
        for mark in ["'", "\u{2019}"] {
            if rest.starts_with(mark.as_bytes())
                && rest.get(mark.len()).is_some_and(u8::is_ascii_whitespace)
            {
                return Ok(possessive(bytes, i, end + mark.len(), mark == "'"));
            }
            // "compatible with ORIGINS': BSD": a possessive whose noun is left out, or a quote's
            // close with no opening beside the name. Neither reads right as the full name.
            if rest.starts_with(mark.as_bytes()) && !letter(mark.len()) {
                return Ok(Verdict::Judge(
                    "a possessive with its noun left out, or a closing quote",
                ));
            }
        }
    }
    if rest.first() == Some(&b'-') && letter(1) {
        return Ok(Verdict::Judge("a hyphenated compound"));
    }
    let article = article_before(bytes, i);
    if rest.first() == Some(&b' ') {
        let after = &rest[1..];
        let word = &after[..after
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric())
            .count()];
        if table::COMPONENTS.iter().any(|c| c.as_bytes() == word) {
            if article == Some("a") {
                return Ok(Verdict::Judge("after \"a\": the new name takes \"an\""));
            }
            return Ok(renamed(
                Kind::EditionOrComponent,
                i..end,
                table::COMPONENT_PREFIX,
            ));
        }
        // The interface language's name for people, when the set names it (item 528 (3)).
        if let Some(name) = t.set.and_then(|set| set.idl_name.as_deref())
            && after.starts_with(formats::OLD_IDL_NAME.as_bytes())
        {
            let stop = end + 1 + formats::OLD_IDL_NAME.len();
            return Ok(renamed(Kind::FormatExpansion, i..stop, name));
        }
        for role in formats::ROLES {
            let Some(name) = role.old_name else { continue };
            if !after.starts_with(name.as_bytes()) {
                continue;
            }
            let tail = &after[name.len()..];
            let plural =
                tail.first() == Some(&b's') && !tail.get(1).is_some_and(u8::is_ascii_alphabetic);
            if plural || !tail.first().is_some_and(u8::is_ascii_alphabetic) {
                if article.is_some() {
                    return Ok(Verdict::Judge(
                        "an article before a format's name: the set's name decides it",
                    ));
                }
                let new = t
                    .set
                    .map_or("<the format set's name>", |set| set.people_name(role.key));
                return Ok(renamed(Kind::FormatExpansion, i..end + 1 + name.len(), new));
            }
        }
        if word.eq_ignore_ascii_case(b"system") {
            return Ok(Verdict::Judge(
                "before \"system\": the full name would say it twice",
            ));
        }
        if word.first().is_some_and(u8::is_ascii_uppercase) {
            let capitals = case == Case::Upper
                && word.len() > 1
                && word.iter().all(|b| !b.is_ascii_lowercase());
            return Ok(Verdict::Judge(if capitals {
                "in capitals among capitals: fixed-width bytes or a heading"
            } else {
                "before a name that is not one of the six components"
            }));
        }
    }
    if article.is_some() {
        // No article before the full name (the Founder session's ruling under item 527 (6)): a
        // person rewords it by function, "a process on the system", "the system's kernel".
        return Ok(Verdict::Judge(
            "after \"a\" or \"an\": the full name takes no article",
        ));
    }
    if article.is_none()
        && table::PROJECT_NOUNS
            .iter()
            .any(|n| rest.starts_with(format!(" {n}").as_bytes()) && !letter(n.len() + 1))
    {
        // The project's own act, not the system's: "signed with ORIGINS attestation".
        let new = sentence_case(bytes, i, "the project's");
        return Ok(renamed(Kind::ProjectPossessive, i..end, &new));
    }
    if let Some(the) = the_before(bytes, i) {
        // No article before the full name (item 528 (7)): dropped where the name stands alone,
        // left for a person where a word after it makes the name a modifier.
        let alone = match rest.first() {
            None => true,
            Some(b' ') => {
                let word: Vec<u8> = rest[1..]
                    .iter()
                    .take_while(|b| b.is_ascii_alphabetic())
                    .copied()
                    .collect();
                word.is_empty() || table::AFTER_THE_NAME.iter().any(|w| w.as_bytes() == word)
            }
            Some(b) => !b.is_ascii_alphanumeric(),
        };
        if !alone {
            return Ok(Verdict::Judge(
                "after \"the\", before a word: the full name takes no article",
            ));
        }
        let kind = if os { Kind::FullName } else { Kind::ShortName };
        return Ok(renamed(kind, the..end, table::NEW_FULL));
    }
    let kind = if rest.starts_with(b" random root") || rest.starts_with(b" random processor") {
        Kind::Label
    } else if os {
        Kind::FullName
    } else {
        Kind::ShortName
    };
    Ok(renamed(kind, i..end, table::NEW_FULL))
}

/// The possessive from `i` to `end` (item 528 (7)): "the system's" by default, and "the
/// project's" before the project's work ([`table::PROJECT_WORDS`], "own" allowed between), with
/// a capital where a sentence opens. `straight` says which apostrophe the text used.
fn possessive(bytes: &[u8], i: usize, end: usize, straight: bool) -> Verdict {
    let mut after = &bytes[end..];
    after = after.strip_prefix(b" ").unwrap_or(after);
    after = after.strip_prefix(b"own ").unwrap_or(after);
    let project = table::PROJECT_WORDS.iter().any(|w| {
        after.starts_with(w.as_bytes()) && !after.get(w.len()).is_some_and(u8::is_ascii_alphabetic)
    });
    let (whose, kind) = if project {
        ("project", Kind::ProjectPossessive)
    } else {
        ("system", Kind::Possessive)
    };
    let mark = if straight { "'s" } else { "\u{2019}s" };
    let new = sentence_case(bytes, i, &format!("the {whose}{mark}"));
    renamed(kind, i..end, &new)
}

/// `text` with a capital if the word at `i` opens a sentence: nothing but spaces before it on its
/// line after a sentence's end, a heading's or list's mark or a cell's bar; or the first word of
/// its line when the line before is blank or ends a sentence (comment marks aside).
fn sentence_case(bytes: &[u8], i: usize, text: &str) -> String {
    let line = bytes[..i]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |n| n + 1);
    let opens = match bytes[line..i].iter().rev().find(|&&b| b != b' ') {
        Some(b) => b".!?|#\"*-".contains(b) || b.is_ascii_digit(),
        None if line == 0 => true,
        None => {
            let previous = &bytes[bytes[..line - 1]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |n| n + 1)..line - 1];
            let content = String::from_utf8_lossy(previous);
            let content = content
                .trim()
                .trim_start_matches(['/', '!', '#', '*', '-'])
                .trim();
            content.is_empty() || content.ends_with(['.', ':', '!', '?'])
        }
    };
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if opens => c.to_ascii_uppercase().to_string() + chars.as_str(),
        _ => text.to_string(),
    }
}

/// Where a definite article before `i` starts, if "the" or "The" stands just before it.
fn the_before(bytes: &[u8], i: usize) -> Option<usize> {
    let before = &bytes[..i];
    ((before.ends_with(b"the ") || before.ends_with(b"The "))
        && (before.len() == 4 || !before[before.len() - 5].is_ascii_alphanumeric()))
    .then(|| i - 4)
}

/// The indefinite article before `i`, if one stands there: the new name takes "an", and a
/// format's name for people takes whichever its set's first sound does.
fn article_before(bytes: &[u8], i: usize) -> Option<&'static str> {
    let before = &bytes[..i];
    let alone =
        |n: usize| before.len() == n || !before[before.len() - n - 1].is_ascii_alphanumeric();
    if (before.ends_with(b"a ") || before.ends_with(b"A ")) && alone(2) {
        Some("a")
    } else if (before.ends_with(b"an ") || before.ends_with(b"An ")) && alone(3) {
        Some("an")
    } else {
        None
    }
}

/// Why the occurrence at `i` is left for a person, if it is: after "of" (in capitals, in title
/// case, or as the bare word), after "Certificate", or, in title case, after a capitalised word
/// that opens no sentence, heading, cell or list item and is not one of ours. A context the table
/// has judged the product's ([`table::JUDGED_OURS`]) is renamed as usual.
fn needs_judgement(bytes: &[u8], i: usize) -> Option<&'static str> {
    let case = case_of(&bytes[i..i + LETTERS.len()]);
    let (title, upper) = (case == Some(Case::Title), case == Some(Case::Upper));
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
    /// What the formats' rename leaves, as (line, the old form, the line's text).
    left: Vec<(usize, &'static str, String)>,
}

/// The verdicts on every occurrence in `t`, in order.
fn verdicts(t: &Text) -> Result<Vec<(usize, Verdict)>> {
    let mut out = Vec::new();
    let mut covered = 0;
    for i in occurrences(t.bytes) {
        // Inside a rename that already wrote it: a signing context's role.
        if i < covered {
            continue;
        }
        let verdict = classify(t, i)?;
        if let Verdict::Renamed { range, .. } = &verdict {
            covered = range.end;
        }
        out.push((i, verdict));
    }
    Ok(out)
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

/// The table's entry that keeps the file at `path` whole, if one does: the formats' rename
/// leaves such a file as it is too.
fn kept_whole(path: &str) -> Option<&'static str> {
    table::KEPT
        .iter()
        .find(|k| matches!(k.scope, Scope::Files(files) if files.iter().any(|f| matches_path(f, path))))
        .map(|k| k.name)
}

/// Whether `path` is a dated record (ruling 6, narrowed by item 528 (4)'s reading of 2026-12-10).
fn dated(path: &str) -> bool {
    table::DATED
        .iter()
        .any(|pattern| matches_path(pattern, path))
}

/// The dated records' kept lines (item 528 (4)): for each file, the hashes of the lines that held
/// an earlier name when the run listed them, with how many times each text stood in the file.
type KeptLines = BTreeMap<String, BTreeMap<String, usize>>;

/// The kept-lines file's head.
const KEPT_LINES_HEAD: &str = "\
# The dated records' kept lines (TASKS item 263; ruling 6 as item 528 (4)'s reading of 2026-12-10
# narrows it). `cargo xtask rename-product` wrote this file once, from the records as they stood
# before the rename, and never writes it again. The product-name gate keeps exactly these lines of
# these files and checks every other line, so a new or changed line cannot bring an earlier name
# back.
#
# Under each file, one line per kept line: the first 16 bytes of the SHA-256 of its text, without
# its line end, in hex. A text that stands in the file more than once is listed as many times.
";

/// The hash a dated record's kept line is listed under: the first 16 bytes of the SHA-256 of its
/// text, without its line end, in hex.
fn line_hash(text: &[u8]) -> String {
    crate::reproducible::hex(&crate::reproducible::sha256(text)[..16], "")
}

/// The lines of `bytes`, each as (where it starts, its text without the line end).
fn lines_of(bytes: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    let mut at = 0;
    bytes.split_inclusive(|&b| b == b'\n').map(move |line| {
        let start = at;
        at += line.len();
        (start, line.strip_suffix(b"\n").unwrap_or(line))
    })
}

/// The regions of a dated record's kept lines: each listed text, as many times as it is listed,
/// on the first lines that carry it.
fn dated_lines(bytes: &[u8], kept: &BTreeMap<String, usize>) -> Vec<(Range<usize>, &'static str)> {
    let mut left = kept.clone();
    let mut out = Vec::new();
    for (start, text) in lines_of(bytes) {
        if let Some(n) = left.get_mut(&line_hash(text)).filter(|n| **n > 0) {
            *n -= 1;
            out.push((start..start + text.len(), table::DATED_LINES));
        }
    }
    out
}

/// The dated records' kept lines as the run lists them, once, from the records under `root` as
/// they stand: in each, every line that holds something the rename would change or leave for a
/// person, with every other line of the same text.
fn make_kept_lines(root: &Path, paths: &[String], set: Option<&FormatSet>) -> Result<KeptLines> {
    let mut out = KeptLines::new();
    for path in paths.iter().filter(|path| dated(path)) {
        let full = root.join(path);
        if !full.is_file() {
            continue;
        }
        let bytes = read_file(&full)?;
        if binary(&bytes) {
            continue;
        }
        let change = change_text(path, &bytes, &mut Used::default(), set, None)?;
        let touched: BTreeSet<usize> = change
            .lines
            .iter()
            .map(|(line, ..)| *line)
            .chain(change.judged.iter().map(|(line, ..)| *line))
            .chain(change.left.iter().map(|(line, ..)| *line))
            .collect();
        if touched.is_empty() {
            continue;
        }
        let texts: Vec<&[u8]> = lines_of(&bytes).map(|(_, text)| text).collect();
        let mut times: BTreeMap<String, usize> = BTreeMap::new();
        for text in &texts {
            *times.entry(line_hash(text)).or_default() += 1;
        }
        let kept = touched
            .into_iter()
            .map(|line| {
                let hash = line_hash(texts[line - 1]);
                let n = times[&hash];
                (hash, n)
            })
            .collect();
        out.insert(path.clone(), kept);
    }
    Ok(out)
}

/// The kept-lines file's text: its head, then each file's hashes under its path.
fn render_kept_lines(kept: &KeptLines) -> String {
    let mut out = KEPT_LINES_HEAD.to_string();
    for (path, hashes) in kept {
        let _ = write!(out, "\n[{path}]\n");
        for (hash, n) in hashes {
            for _ in 0..*n {
                let _ = writeln!(out, "{hash}");
            }
        }
    }
    out
}

/// The kept-lines file read back. A file that is not a dated record, or named twice, is an error:
/// the list keeps lines only where item 528 (4) does.
fn parse_kept_lines(text: &str) -> Result<KeptLines> {
    let file = table::KEPT_LINES_FILE;
    let mut out = KeptLines::new();
    let mut current: Option<String> = None;
    for (n, line) in text.lines().enumerate() {
        let n = n + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(path) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if !dated(path) {
                return Err(format!(
                    "{file}:{n}: {path} is not a dated record (item 528 (4))"
                ));
            }
            if out.insert(path.to_string(), BTreeMap::new()).is_some() {
                return Err(format!("{file}:{n}: {path} is listed twice"));
            }
            current = Some(path.to_string());
        } else if line.len() == 32
            && line
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            let path = current
                .as_ref()
                .ok_or_else(|| format!("{file}:{n}: a hash before any file"))?;
            if let Some(hashes) = out.get_mut(path) {
                *hashes.entry(line.to_string()).or_default() += 1;
            }
        } else {
            return Err(format!(
                "{file}:{n}: neither a file's name in brackets nor a hash"
            ));
        }
    }
    Ok(out)
}

/// The kept-lines file under `root`, if there is one.
fn load_kept_lines(root: &Path) -> Result<Option<KeptLines>> {
    let file = root.join(table::KEPT_LINES_FILE);
    if !file.is_file() {
        return Ok(None);
    }
    parse_kept_lines(&String::from_utf8_lossy(&read_file(&file)?)).map(Some)
}

/// `s` as Markdown code in a table's cell: control bytes escaped, and `|` too.
fn code_cell(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| match c {
            '|' => "\\|".to_string(),
            c if c.is_control() => format!("\\u{{{:x}}}", u32::from(c)),
            c => c.to_string(),
        })
        .collect();
    if s.contains('`') {
        format!("`` {s} ``")
    } else {
        format!("`{s}`")
    }
}

/// What a format set's key names, for the map's readers.
fn what_it_names(key: &str) -> &'static str {
    match key {
        "exe" => "programs",
        "lib" => "shared libraries",
        "app" => "applications",
        "pkg" => "installers",
        "drv" => "driver packages",
        "sym" => "debug symbols",
        "container" => "the container",
        "interface" => "interface sources",
        "key_certificate" => "key certificates",
        "cbor" => "the container's CBOR profile",
        _ => "",
    }
}

/// The map from the earlier names to the new (item 528 (4)'s reading of 2026-12-10), which the
/// dated records' head line points to: written by the run from the table and `set`, and held to
/// them by the gate.
fn earlier_names(set: &FormatSet) -> String {
    let mut out = String::new();
    let rows = |out: &mut String, head: [&str; 3], rows: &[[String; 3]]| {
        let _ = writeln!(
            out,
            "| {} | {} | {} |\n|---|---|---|",
            head[0], head[1], head[2]
        );
        for [a, b, c] in rows {
            let _ = writeln!(out, "| {a} | {b} | {c} |");
        }
    };
    let _ = write!(
        out,
        "# The earlier names and what they became

The product's name has been {full} since 2026-12-09 (owner items 519 to 522). It was Origin OS \
until 2026-11-30 and ORIGINS OS after it, and the public pages used Arnava OS from 2026-12-02 \
(owner item 449). The dated records (the task list, the QA reports and the reviews), the decision \
sheet and the hand-overs keep the names their entries were written with; this page gives each \
earlier name's new form.

`cargo xtask rename-product` writes this page from its table \
(`developer-tools/xtask/src/product_name/table.rs`) and the committed format set (`{SET_FILE}`), \
and the product-name gate holds it to them: a change is made there, and the page written again \
(TASKS item 263).

## The product's names

",
        full = table::NEW_FULL,
    );
    let code_list = |items: Vec<String>| {
        items
            .iter()
            .map(|s| code_cell(s))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let roles = table::SIGNING_ROLES;
    let acronym = set.acronym.to_ascii_lowercase();
    rows(
        &mut out,
        ["Earlier", "Now", "Decided by"],
        &[
            [
                "Origin OS, ORIGINS OS, ORIGINS, Arnava OS, Arnava, and Origin alone, where they \
                 name the product"
                    .into(),
                format!("{}, always in full and with no article", table::NEW_FULL),
                "owner items 519 to 522; TASKS 263 ruling 1; item 528 (7)".into(),
            ],
            [
                format!("an earlier name before {}", table::COMPONENTS.join(", ")),
                table::COMPONENTS
                    .iter()
                    .map(|c| format!("{} {c}", table::COMPONENT_PREFIX))
                    .collect::<Vec<_>>()
                    .join(", "),
                "ruling 1".into(),
            ],
            [
                "OriginFS".into(),
                table::NEW_FILESYSTEM.into(),
                "ruling 2".into(),
            ],
            [
                format!(
                    "{} in any case, in an identifier, a path, a crate, a variable or a log prefix: {}",
                    code_list(vec!["origin".into(), "origins".into(), "arnava".into()]),
                    code_list(vec![
                        "origin_frame".into(),
                        "origin-kernel:".into(),
                        "ORIGIN_LOOM_DEEP".into(),
                        "origins-version.toml".into(),
                    ])
                ),
                format!(
                    "{} in the same case: {}",
                    code_list(vec![
                        table::NEW_LOWER.into(),
                        table::NEW_TITLE.into(),
                        table::NEW_UPPER.into(),
                    ]),
                    code_list(vec![
                        format!("{}_frame", table::NEW_LOWER),
                        format!("{}-kernel:", table::NEW_LOWER),
                        format!("{}_LOOM_DEEP", table::NEW_UPPER),
                        format!("{}-version.toml", table::NEW_LOWER),
                    ])
                ),
                "ruling 3".into(),
            ],
            [
                "Origin's, ORIGINS', Arnava's".into(),
                "the system's; the project's before the project's own work (its words, code, \
                 decisions and the like)"
                    .into(),
                "item 528 (7)".into(),
            ],
            [
                code_list(
                    table::SYSTEM_INTERFACES
                        .iter()
                        .map(|i| format!("origin.{i}"))
                        .collect(),
                ),
                code_list(
                    table::SYSTEM_INTERFACES
                        .iter()
                        .map(|i| format!("{}.{i}", table::SYSTEM_WORD))
                        .collect(),
                ),
                "item 528 (10)".into(),
            ],
            [
                format!(
                    "the signing roles {} and their contexts {}",
                    code_list(roles.iter().map(|r| format!("origin-{r}")).collect()),
                    code_cell(&format!("{}origin-<role>", table::OLD_CONTEXT))
                ),
                format!(
                    "{} and {}",
                    code_list(roles.iter().map(|r| format!("{}-{r}", set.roles)).collect()),
                    code_cell(&format!("{acronym}/1/{}-<role>", set.roles))
                ),
                "item 527 (1)".into(),
            ],
        ],
    );
    let _ = write!(
        out,
        "\n## The formats' names\n\nOwner items 523 and 526 to 529, by the committed set.\n\n"
    );
    let mut formats_rows: Vec<[String; 3]> = Vec::new();
    let mut push = |earlier: String, now: String, what: &str| {
        formats_rows.push([earlier, now, what.to_string()]);
    };
    for role in formats::ROLES {
        let (earlier, now) = match (role.old_ext, role.old_name) {
            ("", Some(name)) => (
                format!("ORIGINS {name}"),
                set.people_name(role.key).to_string(),
            ),
            (ext, Some(name)) => (
                format!("{}, ORIGINS {name}", code_cell(&format!(".{ext}"))),
                format!(
                    "{}, {}",
                    code_cell(&format!(".{}", set.ext[role.key])),
                    set.people_name(role.key)
                ),
            ),
            (ext, None) => (
                code_cell(&format!(".{ext}")),
                code_cell(&format!(".{}", set.ext[role.key])),
            ),
        };
        push(earlier, now, what_it_names(role.key));
    }
    let lower = &acronym;
    push(
        format!(
            "{}, in any case: {}",
            code_cell(formats::OLD_ACRONYM),
            code_list(vec!["onbf-pack".into(), "ONBF-R3".into()])
        ),
        format!(
            "{}, in the same case: {}",
            code_cell(&set.acronym),
            code_list(vec![format!("{lower}-pack"), format!("{}-R3", set.acronym)])
        ),
        "the container's acronym, and its tools', crates' and requirements' names",
    );
    push(
        code_cell(&format!("\\x89{}\\r\\n\\x1a", formats::OLD_ACRONYM)),
        code_cell(&format!("\\x89{}\\r\\n\\x1a", set.acronym)),
        "the header's magic",
    );
    push(
        code_cell(&format!("{}-MERKLE-1", formats::OLD_ACRONYM)),
        code_cell(&format!("{}-MERKLE-1", set.acronym)),
        "the Merkle root's label",
    );
    if let Some(vkc) = set.abbr.get("key_certificate") {
        push(
            code_cell(&format!("{}okc", table::OLD_CONTEXT)),
            code_cell(&format!("{lower}/1/{}", vkc.to_ascii_lowercase())),
            "the key certificate's signing context (item 528 (8))",
        );
    }
    for (key, old) in formats::MAGICS {
        let what = match *key {
            "signature" => "the signature block's magic",
            "key" => "the key file's magic",
            _ => "the test key file's magic",
        };
        push(code_cell(old), code_cell(&set.magic[key]), what);
    }
    for (key, old) in formats::ABBREVIATIONS {
        let Some(new) = set.abbr.get(key) else {
            continue;
        };
        if *key == "suite" {
            push(
                code_list(vec![format!("{old}-1"), format!("{old}-1R")]),
                code_list(vec![format!("{new}-1"), format!("{new}-1R")]),
                "the signature suites, with their number",
            );
        } else {
            push(code_cell(old), code_cell(new), what_it_names(key));
        }
    }
    if let (Some(abbr), Some(name)) = (set.abbr.get("idl"), set.idl_name.as_ref()) {
        push(
            format!(
                "{}, ORIGINS {}",
                code_cell(formats::OLD_IDL),
                formats::OLD_IDL_NAME
            ),
            format!("{}, {name}", code_cell(abbr)),
            "the interface language",
        );
    }
    push(
        code_cell(formats::OLD_FILESYSTEM_MAGIC),
        code_cell(&set.fs_magic),
        "the filesystem's magic",
    );
    rows(&mut out, ["Earlier", "Now", "What"], &formats_rows);
    let _ = write!(
        out,
        "\n## Fixed-width values, chosen by function\n\nBytes of a fixed width that spelled an \
         earlier name carry values chosen for what they do (item 528 (5)). These are the table's; \
         its hand fixes give the rest, in tests' own code.\n\n"
    );
    let mut seen = BTreeSet::new();
    let by_function: Vec<[String; 3]> = table::BY_FUNCTION
        .iter()
        .map(|f| (changed_part(f.old, f.new), f.what))
        .filter(|pair| seen.insert(*pair))
        .map(|((old, new), what)| [code_cell(old), code_cell(new), what.to_string()])
        .collect();
    rows(&mut out, ["Earlier", "Now", "What"], &by_function);
    out
}

/// The value a by-function form changes: what differs between `old` and `new`, widened to the
/// whole value it stands in, up to a quote, a bracket, a comma or a control byte.
fn changed_part<'a>(old: &'a str, new: &'a str) -> (&'a str, &'a str) {
    let stop = |c: char| c.is_control() || "\"`'(),=*".contains(c);
    let o: Vec<(usize, char)> = old.char_indices().collect();
    let n: Vec<(usize, char)> = new.char_indices().collect();
    let mut front = 0;
    while front < o.len().min(n.len()) && o[front].1 == n[front].1 {
        front += 1;
    }
    let mut back = 0;
    while back < (o.len() - front).min(n.len() - front)
        && o[o.len() - 1 - back].1 == n[n.len() - 1 - back].1
    {
        back += 1;
    }
    // The common parts are the same in both, so widening reads the old one.
    while front > 0 && !stop(o[front - 1].1) {
        front -= 1;
    }
    while back > 0 && !stop(o[o.len() - back].1) {
        back -= 1;
    }
    let cut = |s: &'a str, chars: &[(usize, char)]| {
        let from = chars.get(front).map_or(s.len(), |c| c.0);
        let to = if back == 0 {
            s.len()
        } else {
            chars[chars.len() - back].0
        };
        // An escaped quote's backslash belongs to the quote.
        let part = &s[from..to];
        part.strip_suffix('\\').unwrap_or(part)
    };
    (cut(old, &o), cut(new, &n))
}

/// What renaming `bytes` (the text file at `path`) gives, with the hand fixes and the note. A
/// dated record's `kept` lines (item 528 (4)) are regions of their own.
fn change_text(
    path: &str,
    bytes: &[u8],
    used: &mut Used,
    set: Option<&FormatSet>,
    kept: Option<&BTreeMap<String, usize>>,
) -> Result<FileChange> {
    let mut regions = regions(path, bytes)?;
    if let Some(kept) = kept.filter(|_| dated(path)) {
        regions.extend(dated_lines(bytes, kept));
    }
    let t = Text {
        path,
        bytes,
        regions,
        set,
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
    let mut edits: Vec<(Range<usize>, String, Kind)> = Vec::new();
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
            Verdict::Renamed { kind, range, new } => edits.push((range, new, kind)),
        }
    }
    if let Some(set) = set
        && kept_whole(path).is_none()
    {
        for edit in set.edits(bytes) {
            // A product rename that covers the token wrote the set's form itself (a signing
            // context, a format's name for people).
            let covered = edits.iter().any(|(r, ..)| r.contains(&edit.range.start));
            if !covered && !t.regions.iter().any(|(r, _)| r.contains(&edit.range.start)) {
                edits.push((edit.range, edit.new, edit.kind));
            }
        }
        let done: Vec<Range<usize>> = edits
            .iter()
            .map(|(r, ..)| r.clone())
            .chain(t.regions.iter().map(|(r, _)| r.clone()))
            .collect();
        for (at, form) in formats::left(bytes, &done) {
            let (line, text) = line_of(bytes, &starts, at);
            change.left.push((line, form, text));
        }
    }
    if kept_whole(path).is_none() {
        // Names spelled as bytes (round 15): the set's letters written in, byte for byte. What
        // the set cannot rename is left for a person after the hand fixes, below.
        for hit in bytes::text_hits(path, bytes) {
            if byte_skipped(&t, &hit, used).is_some() {
                continue;
            }
            let Some(spelled) = set.and_then(|set| hit.edits(bytes, set)) else {
                continue;
            };
            let clash = spelled.iter().any(|(r, _)| {
                edits
                    .iter()
                    .any(|(e, ..)| e.start < r.end && r.start < e.end)
            });
            if !clash {
                for (range, new) in spelled {
                    edits.push((range, new, Kind::ByteSpelling));
                }
            }
        }
    }
    edits.sort_by_key(|(r, ..)| r.start);
    let mut out = Vec::with_capacity(bytes.len() + 64);
    let mut copied = 0;
    for (range, new, kind) in edits {
        if range.start < copied {
            return Err(format!(
                "{path}: two renames overlap at byte {}",
                range.start
            ));
        }
        *change.renamed.entry(kind).or_default() += 1;
        let (line, text) = line_of(bytes, &starts, range.start);
        out.extend_from_slice(&bytes[copied..range.start]);
        if let Some(n) = article_n(&out, &bytes[range.clone()], &new) {
            out.remove(n);
            *change.renamed.entry(Kind::Article).or_default() += 1;
            change.lines.push((line, Kind::Article, text.clone()));
        }
        change.lines.push((line, kind, text));
        out.extend_from_slice(new.as_bytes());
        copied = range.end;
    }
    out.extend_from_slice(&bytes[copied..]);
    let pages = table::PAGE_FIXES
        .iter()
        .filter(|(paths, _)| paths.iter().any(|fixed| fix_is_for(fixed, path, set)))
        .map(|(_, fix)| (fix, true));
    let fixes = table::FIXES
        .iter()
        .filter(|f| fix_is_for(f.path, path, set))
        .map(|f| (f, false));
    for (fix, every) in fixes.chain(pages) {
        let text =
            String::from_utf8(out).map_err(|_| format!("{path}: not UTF-8 after the rename"))?;
        let (old, new) = (fix.old, fix.new);
        out = match (text.matches(old).count(), text.contains(new)) {
            (1, _) => {
                change.fixes.push(fix.why);
                text.replacen(old, new, 1).into_bytes()
            }
            (n, _) if every && n > 1 => {
                change.fixes.extend(std::iter::repeat_n(fix.why, n));
                text.replace(old, new).into_bytes()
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
    if kept_whole(path).is_none() {
        // What the views still find once the set's letters and the hand fixes are in.
        let mut now = self::regions(path, &out)?;
        if let Some(kept) = kept.filter(|_| dated(path)) {
            now.extend(dated_lines(&out, kept));
        }
        let starts = line_starts(&out);
        let t = Text {
            path,
            bytes: &out,
            regions: now,
            set,
        };
        for hit in bytes::text_hits(path, &out) {
            if let Some(name) = byte_skipped(&t, &hit, used) {
                if let Some(name) = name {
                    *change.kept.entry(name).or_default() += 1;
                }
                continue;
            }
            let (line, text) = line_of(&out, &starts, hit.start());
            change.judged.push((
                line,
                byte_why(&hit),
                format!("[{}] {text}", hit.view.name()),
            ));
        }
    }
    if unshown(path) {
        for (_, _, text) in change.lines.iter_mut() {
            *text = UNSHOWN_TEXT.into();
        }
        for (_, _, text) in change.judged.iter_mut().chain(change.left.iter_mut()) {
            *text = UNSHOWN_TEXT.into();
        }
    }
    if out != bytes {
        change.new = Some(out);
    }
    Ok(change)
}

/// What the tool prints for a line of a file it never shows ([`table::UNSHOWN`]).
const UNSHOWN_TEXT: &str = "(not shown: a file lane C does not read)";

/// Whether the tool shows no line of the file at `path`, only its place.
fn unshown(path: &str) -> bool {
    table::UNSHOWN.iter().any(|f| matches_path(f, path))
}

/// Whether a byte-view hit is not to be renamed or reported: in a kept region or line, or six
/// letters written one after another, which the scanner reaches and the classifier decides itself
/// (`Some(None)`); or kept by a byte keep (`Some(Some(its name))`). Letters the classifier takes
/// for part of another word (an escape's letter before them, as in `\nOrigin`) stay findings.
fn byte_skipped(t: &Text, hit: &bytes::Hit, used: &mut Used) -> Option<Option<&'static str>> {
    let (path, bytes) = (t.path, t.bytes);
    if hit
        .spans
        .iter()
        .any(|s| t.regions.iter().any(|(r, _)| r.contains(&s.start)))
    {
        return Some(None);
    }
    let written = hit.spans.iter().all(|s| s.len() == 1)
        && hit.spans.windows(2).all(|w| w[0].end == w[1].start);
    // The formats' letters written as a word are the set's rules' to rename or keep.
    let end = hit.spans.last().map_or(0, |s| s.end);
    let bounded = !hit
        .start()
        .checked_sub(1)
        .is_some_and(|p| word_byte(bytes[p]))
        && !bytes.get(end).is_some_and(|&c| word_byte(c));
    if hit.form.set_key.is_some() && hit.view != bytes::View::Binary && written && bounded {
        return Some(None);
    }
    if hit.form.any_case
        && written
        && !matches!(classify(t, hit.start()), Ok(Verdict::NotTheName) | Err(_))
    {
        return Some(None);
    }
    let starts = line_starts(bytes);
    let (_, text) = line_of(bytes, &starts, hit.start());
    let keep = table::BYTE_KEEPS.iter().find(|k| {
        k.form == hit.form.form
            && k.files.iter().any(|f| matches_path(f, path))
            && text.contains(k.line)
    })?;
    used.byte_keeps.insert(keep.name);
    Some(Some(keep.name))
}

/// Why a byte-view hit is left for a person.
fn byte_why(hit: &bytes::Hit) -> &'static str {
    if hit.form.set_key.is_some() {
        "the formats' old letters spelled as bytes, which the set does not rename here: by hand"
    } else if hit.form.tag {
        "a tag the product's name led, spelled as bytes or in plain text: brand-free by function, by hand, or a byte keep"
    } else {
        "the old name spelled as bytes (a list, hex, decimal, Base64, escapes or joined literals): brand-free by function, by hand"
    }
}

/// Which keep entries and hand fixes a pass used, for the check that none is stale.
#[derive(Default)]
struct Used {
    keeps: BTreeSet<&'static str>,
    fixes: BTreeSet<&'static str>,
    byte_keeps: BTreeSet<&'static str>,
}

/// Whether a hand fix written for `fixed`, a path before the rename, is for the file at `path`:
/// the same path, or the path the rename gives it. The gate reads a tree already renamed, where a
/// fix whose file has moved (`oidl/` to the set's interface language, the container's tools) must
/// still count as applied, or the gate would call it stale.
fn fix_is_for(fixed: &str, path: &str, set: Option<&FormatSet>) -> bool {
    fixed == path
        || (fixed.matches('/').count() == path.matches('/').count()
            && renamed_path(fixed, &mut Used::default(), set)
                .ok()
                .flatten()
                .is_some_and(|moved| moved == path))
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
        set: None,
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

/// What rebuilding an archive gave: its new bytes, the renames by kind, the table's keeps, and
/// what its members leave for a person, each under the member's path, `archive:member`.
#[derive(Debug, Default)]
struct Rebuilt {
    bytes: Vec<u8>,
    renamed: BTreeMap<Kind, usize>,
    kept: BTreeMap<&'static str, usize>,
    /// As [`Pass::judged`]: (path, line, why, the line's text).
    judged: Vec<(String, usize, &'static str, String)>,
    /// As [`Pass::left`]: (path, line, the old form, the line's text).
    left: Vec<(String, usize, &'static str, String)>,
    /// The hand fixes applied, as (path, why).
    fixes: Vec<(String, &'static str)>,
}

/// The initramfs rebuilt in place: each member's data renamed as text, its size and checksum
/// fields written again. Every member must still fit the 512-byte blocks it had, so the archive
/// keeps its length (the boot proof's line counts its bytes). What a member leaves for a person
/// is reported as a text file's is, so the reword list and the gate show it.
fn rebuild_tar(
    path: &str,
    bytes: &[u8],
    used: &mut Used,
    set: Option<&FormatSet>,
) -> Result<Rebuilt> {
    const BLOCK: usize = 512;
    let mut out = bytes.to_vec();
    let mut r = Rebuilt::default();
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
        let change = change_text(&inner, &out[data.clone()], used, set, None)?;
        for (name, n) in &change.kept {
            *r.kept.entry(name).or_default() += n;
        }
        for (line, why, text) in &change.judged {
            r.judged.push((inner.clone(), *line, *why, text.clone()));
        }
        for (line, form, text) in &change.left {
            r.left.push((inner.clone(), *line, form, text.clone()));
        }
        for why in &change.fixes {
            r.fixes.push((inner.clone(), why));
        }
        if let Some(new) = change.new {
            if new.len().div_ceil(BLOCK) > blocks.max(1) || (size == 0) != new.is_empty() {
                return Err(format!(
                    "{inner}: renamed, it no longer fits its {blocks} blocks"
                ));
            }
            for (kind, n) in change.renamed {
                *r.renamed.entry(kind).or_default() += n;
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
    r.bytes = out;
    Ok(r)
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
    /// Binary files holding the container's old acronym (its magics), by directory: vectors to
    /// make again.
    binary_formats: BTreeMap<String, usize>,
    /// What the formats' rename leaves, as (path, line, the old form, the line's text).
    left: Vec<(String, usize, &'static str, String)>,
    /// Binary files' bytes the views find (round 15), as (path, offset, the form): vectors to
    /// make again.
    binary_bytes: Vec<(String, usize, &'static str)>,
    /// Spellings of the container's magic that are not the header's (check B), as (path, line,
    /// the bytes in hex).
    magics: Vec<(String, usize, String)>,
    /// For each entry of [`table::BYTES`], the files and occurrences found.
    bytes: Vec<(usize, usize)>,
    used: Used,
    read: usize,
}

/// The new form of `path`, if it changes.
fn renamed_path(path: &str, used: &mut Used, set: Option<&FormatSet>) -> Result<Option<String>> {
    let t = Text {
        path,
        bytes: path.as_bytes(),
        regions: Vec::new(),
        set,
    };
    let mut edits = Vec::new();
    for (_, verdict) in verdicts(&t)? {
        match verdict {
            Verdict::Kept(name) => {
                used.keeps.insert(name);
            }
            Verdict::NotTheName => {}
            Verdict::Judge(why) => {
                return Err(format!(
                    "the path {path} holds the old name ({why}): a person decides, by hand"
                ));
            }
            Verdict::Renamed { range, new, .. } => edits.push((range, new)),
        }
    }
    if let Some(set) = set
        && kept_whole(path).is_none()
    {
        edits.extend(
            set.edits(path.as_bytes())
                .into_iter()
                .map(|e| (e.range, e.new)),
        );
    }
    if edits.is_empty() {
        return Ok(None);
    }
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::new();
    let mut copied = 0;
    for (range, new) in edits {
        if range.start < copied {
            return Err(format!("the path {path}: two renames overlap"));
        }
        out.push_str(&path[copied..range.start]);
        out.push_str(&new);
        copied = range.end;
    }
    out.push_str(&path[copied..]);
    Ok(Some(out))
}

/// One pass over `paths` under `root`. `directive` says whether CLAUDE.md is renamed too (only
/// for `--print`); otherwise it is read as the gate reads it but never changed.
fn pass(
    root: &Path,
    paths: &[String],
    directive: bool,
    set: Option<&FormatSet>,
    kept: &KeptLines,
) -> Result<Pass> {
    let mut p = Pass {
        bytes: vec![(0, 0); table::BYTES.len()],
        ..Pass::default()
    };
    let mut used = Used::default();
    let magic = header_magic(root)?;
    for path in paths {
        let full = root.join(path);
        if !full.is_file() {
            continue;
        }
        p.read += 1;
        if let Some(new) = renamed_path(path, &mut used, set)? {
            p.moves.push((path.clone(), new));
        }
        let bytes = read_file(&full)?;
        if binary(&bytes) {
            count_bytes(&mut p.bytes, path, &bytes);
            if bytes
                .windows(OLD_ACRONYM.len())
                .any(|w| w == OLD_ACRONYM.as_bytes())
            {
                let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
                *p.binary_formats.entry(dir.to_string()).or_default() += 1;
            }
            // An archive the run rebuilds is read member by member, by the text views.
            if kept_whole(path).is_none() && !rebuilt_archive(path) {
                let t = Text {
                    path,
                    bytes: &bytes,
                    regions: Vec::new(),
                    set: None,
                };
                for hit in bytes::binary_hits(&bytes) {
                    match byte_skipped(&t, &hit, &mut used) {
                        Some(Some(name)) => *p.kept.entry(name).or_default() += 1,
                        Some(None) => {}
                        None => p
                            .binary_bytes
                            .push((path.clone(), hit.start(), hit.form.form)),
                    }
                }
            }
            if rebuilt_archive(path) {
                let rebuilt = rebuild_tar(path, &bytes, &mut used, set)?;
                p.judged.extend(rebuilt.judged);
                p.left.extend(rebuilt.left);
                p.fixes.extend(rebuilt.fixes);
                for (name, n) in rebuilt.kept {
                    *p.kept.entry(name).or_default() += n;
                }
                if rebuilt.bytes != bytes {
                    for (kind, n) in rebuilt.renamed {
                        *p.renamed.entry(kind).or_default() += n;
                    }
                    p.files += 1;
                    p.writes.push((path.clone(), rebuilt.bytes));
                }
                continue;
            }
            for (at, kind) in binary_findings(path, &bytes, &mut used)? {
                p.binary.push((path.clone(), at, kind));
            }
            continue;
        }
        if let Some(magic) = &magic
            && kept_whole(path).is_none()
        {
            let starts = line_starts(&bytes);
            // A kept region or a dated record's kept line keeps a magic as it was written.
            let mut keeps = regions(path, &bytes)?;
            if let Some(lines) = kept.get(path).filter(|_| dated(path)) {
                keeps.extend(dated_lines(&bytes, lines));
            }
            for (at, spelled) in bytes::magics(path, &bytes) {
                if spelled != *magic && !keeps.iter().any(|(r, _)| r.contains(&at)) {
                    let (line, _) = line_of(&bytes, &starts, at);
                    let hex = crate::reproducible::hex(&spelled, " ");
                    p.magics.push((path.clone(), line, hex));
                }
            }
        }
        let change = change_text(path, &bytes, &mut used, set, kept.get(path))?;
        if !(change.renamed.is_empty() && change.kept.is_empty() && change.judged.is_empty()) {
            count_bytes(&mut p.bytes, path, &bytes);
        }
        for (line, form, text) in &change.left {
            p.left.push((path.clone(), *line, form, text.clone()));
        }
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

/// The container's magic as [`table::MAGIC_SOURCE`] spells it, if that file is in the tree.
fn header_magic(root: &Path) -> Result<Option<Vec<u8>>> {
    let full = root.join(table::MAGIC_SOURCE);
    if !full.is_file() {
        return Ok(None);
    }
    // The source is the constant's own line; any other spelling in the file (its doc comment) is
    // checked against it like every other file's.
    let text = read_file(&full)?;
    let starts = line_starts(&text);
    let found: Vec<_> = bytes::magics(table::MAGIC_SOURCE, &text)
        .into_iter()
        .filter(|(at, _)| line_of(&text, &starts, *at).1.contains("const MAGIC"))
        .collect();
    match found.as_slice() {
        [(_, magic)] => Ok(Some(magic.clone())),
        _ => Err(format!(
            "{}: {} spellings of the container's magic, where one is the source (check B)",
            table::MAGIC_SOURCE,
            found.len()
        )),
    }
}

/// Adds the occurrences of each [`table::BYTES`] entry's forms in the file at `path` to `found`.
fn count_bytes(found: &mut [(usize, usize)], path: &str, bytes: &[u8]) {
    // A file kept whole (a record, the decision sheet, this module) is never made again, and
    // nor is a dated record.
    if kept_whole(path).is_some() || dated(path) {
        return;
    }
    for (entry, (files, hits)) in table::BYTES.iter().zip(found.iter_mut()) {
        if !(entry.files.is_empty() || entry.files.iter().any(|f| matches_path(f, path))) {
            continue;
        }
        let n: usize = entry
            .forms
            .iter()
            .map(|form| {
                bytes
                    .windows(form.len())
                    .filter(|w| *w == form.as_bytes())
                    .count()
            })
            .sum();
        if n > 0 {
            *files += 1;
            *hits += n;
        }
    }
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
    for keep in table::BYTE_KEEPS {
        if !used.byte_keeps.contains(keep.name) {
            out.push(format!(
                "the table's byte keep \"{}\" keeps nothing: remove it",
                keep.name
            ));
        }
    }
    for (paths, fix) in table::PAGE_FIXES {
        if !used.fixes.contains(fix.why) {
            out.push(format!(
                "the table's page fix \"{}\" ({}) applies to nothing: remove it",
                fix.why,
                paths.join(", ")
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
        "  needs a reword, left for a person and not renamed: {}{}",
        p.judged.len(),
        if p.judged.is_empty() || by_file {
            ""
        } else {
            " (--by-file names them)"
        }
    );
    let mut why: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, _, reason, _) in &p.judged {
        *why.entry(reason).or_default() += 1;
    }
    for (reason, n) in &why {
        let _ = writeln!(out, "    {:>7}  {reason}", count(*n));
    }
    let _ = writeln!(out, "  renamed, by kind:");
    for (kind, n) in &p.renamed {
        let _ = writeln!(out, "    {:>7}  {}", count(*n), kind.name());
    }
    let _ = writeln!(out, "  kept, by entry:");
    for (name, n) in &p.kept {
        let _ = writeln!(out, "    {:>7}  {name}", count(*n));
    }
    let mut left: BTreeMap<&str, (usize, BTreeSet<&str>)> = BTreeMap::new();
    for (path, _, form, _) in &p.left {
        let entry = left.entry(form).or_default();
        entry.0 += 1;
        entry.1.insert(path);
    }
    let _ = writeln!(
        out,
        "  the formats' old names the set leaves, for a person: {}",
        p.left.len()
    );
    for (form, (n, files)) in &left {
        let _ = writeln!(
            out,
            "    {:>7}  `{form}` in {} files",
            count(*n),
            files.len()
        );
    }
    let _ = writeln!(
        out,
        "  bytes that carry the name, and what must be made again (ruling 5; none is made here):"
    );
    for (entry, (files, hits)) in table::BYTES.iter().zip(&p.bytes) {
        let _ = writeln!(
            out,
            "    {} in {} files: {}\n      again: {}",
            count(*hits),
            files,
            entry.what,
            entry.vectors
        );
    }
    let _ = writeln!(
        out,
        "  binary files holding the container's old acronym, to be made again: {}",
        p.binary_formats.values().sum::<usize>()
    );
    for (dir, n) in &p.binary_formats {
        let _ = writeln!(out, "    {n:>7}  {dir}/");
    }
    let mut by_dir: BTreeMap<(&str, &str), (usize, BTreeSet<&str>)> = BTreeMap::new();
    for (path, _, form) in &p.binary_bytes {
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        let entry = by_dir.entry((dir, form)).or_default();
        entry.0 += 1;
        entry.1.insert(path);
    }
    let _ = writeln!(
        out,
        "  binary files' bytes the views find (round 15), to be made again: {} in {} files",
        count(p.binary_bytes.len()),
        count(
            p.binary_bytes
                .iter()
                .map(|(path, ..)| path)
                .collect::<BTreeSet<_>>()
                .len()
        )
    );
    for ((dir, form), (n, files)) in &by_dir {
        let _ = writeln!(
            out,
            "    {n:>7}  `{form}` in {} files of {dir}/",
            files.len()
        );
    }
    let _ = writeln!(
        out,
        "  spellings of the container's magic that are not {}'s (check B): {}",
        table::MAGIC_SOURCE,
        p.magics.len()
    );
    for (path, line, hex) in &p.magics {
        let _ = writeln!(out, "    {path}:{line}: {hex}");
    }
    let _ = writeln!(
        out,
        "  fixed-width bytes made brand-free by function (item 528 (5)), values for the pull request:"
    );
    for f in table::BY_FUNCTION {
        let _ = writeln!(out, "    {:?} -> {:?}", f.old, f.new);
    }
    let _ = writeln!(
        out,
        "    {:?} -> the set's magic.filesystem (the owner's choice, item 529)",
        formats::OLD_FILESYSTEM_MAGIC
    );
    let read: Vec<(&str, usize, Kind, &str)> = p
        .by_file
        .iter()
        .filter(|(path, _)| {
            table::POSSESSIVES_READ
                .iter()
                .any(|pattern| matches_path(pattern, path))
        })
        .flat_map(|(path, lines)| {
            lines
                .iter()
                .filter(|(_, kind, _)| matches!(kind, Kind::Possessive | Kind::ProjectPossessive))
                .map(move |(line, kind, text)| (path.as_str(), *line, *kind, text.as_str()))
        })
        .collect();
    let _ = writeln!(
        out,
        "  possessives in docs/engineering (SOURCE_PROVENANCE with it) and docs/research, for a person to read (item 528 (7)): {}",
        read.len()
    );
    if !by_file {
        return out;
    }
    for (path, line, kind, text) in &read {
        let short: String = text.chars().take(160).collect();
        let whose = if *kind == Kind::ProjectPossessive {
            "the project's"
        } else {
            "the system's"
        };
        let _ = writeln!(out, "    {path}:{line}: {whose}: {short}");
    }
    let _ = writeln!(out, "  the formats' old names left:");
    for (path, line, form, text) in &p.left {
        let short: String = text.chars().take(160).collect();
        let _ = writeln!(out, "    {path}:{line}: `{form}`: {short}");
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
    let _ = writeln!(out, "  binary files' bytes, file by file:");
    for (path, at, form) in &p.binary_bytes {
        let _ = writeln!(out, "    {path}: byte {at}: `{form}`");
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
const AFTERWARDS: &str = "Then, in the renamed tree, once and in this order (each remakes what \
the rename changed; none is run here, since xtask starts no first-party program). With a set,
`onbf` in the paths below is the set's acronym in lower case:
  cargo metadata --locked --offline --format-version 1 > /dev/null (cargo's lock order)
  cargo fmt --all (the renamed identifiers wrap some lines differently)
  the two test keys, as boot/uefi/trust/README.md says (their seed texts name the signing role)
  cargo xtask regenerate
  the lock command `cargo xtask check`'s interface gate names, for each generated crate, on a
      lock holding its first line alone (every minor changes with the library's name)
  python3 -I security/crypto/tools/ed25519_reference.py vectors and negative, and
      mldsa_reference.py vectors and negative, into security/crypto/tests/vectors/
  python3 -I security/random/tools/seed_reference.py
  python3 -I runtime/onbf/merkle/tools/merkle_reference.py > runtime/onbf/merkle/tests/vectors/merkle.txt
  python3 -I runtime/onbf/verify/tools/make_fixture.py > runtime/onbf/verify/tests/vectors/kernel-block.txt
  python3 -I runtime/onbf/verify/tools/make_fixture.py pairings > runtime/onbf/verify/tests/vectors/role-profile-blocks.txt
  the fuzz harness's other seed writers, each with `-- tests/fuzz/seeds`: the examples
      seeds_acpi, seeds_devices and seeds_network (the test tables' OEM ID is brand-free)
  the first side's three corpus steps (tests/onbf-nversion/first/src/tests.rs): the malicious
      corpus, the fuzz seeds, then write_corpus_index; each changed corpus file shown old and
      new by `onbf-nversion --show`, whose result lines must not change
  cargo xtask progress
  cargo xtask product-name-gate";

/// `cargo xtask rename-product --formats FILE [--root DIR] [--changed-since BASE] [--by-file]
/// [--dry-run]` or `cargo xtask rename-product --formats FILE --print PATH`.
pub(crate) fn run(args: &[&str]) -> Result {
    let mut root = repo_root();
    let mut since = None;
    let mut by_file = false;
    let mut dry = false;
    let mut print = None;
    let mut set_file = None;
    let mut rest = args.iter();
    let need = |what: &str| format!("rename-product: {what}");
    while let Some(arg) = rest.next() {
        match *arg {
            "--root" => {
                root = PathBuf::from(
                    rest.next()
                        .ok_or_else(|| need("--root needs a directory"))?,
                )
            }
            "--changed-since" => {
                since = Some(
                    *rest
                        .next()
                        .ok_or_else(|| need("--changed-since needs a commit"))?,
                )
            }
            "--formats" => {
                set_file = Some(*rest.next().ok_or_else(|| need("--formats needs a file"))?)
            }
            "--by-file" => by_file = true,
            "--dry-run" => dry = true,
            "--print" => print = Some(*rest.next().ok_or_else(|| need("--print needs a file"))?),
            other => return Err(need(&format!("unknown argument `{other}`"))),
        }
    }
    let set_file = set_file.ok_or_else(|| {
        need("no format set: the formats' names are a parameter, and no set is compiled in (owner item 523); give one with --formats FILE")
    })?;
    let set = formats::parse(&String::from_utf8_lossy(&read_file(Path::new(set_file))?))
        .map_err(|e| need(&e))?;
    let status = if set.placeholder {
        "a placeholder set, for a rehearsal: not a choice"
    } else {
        "the chosen set"
    };
    // The dated records' kept lines: listed once, by the first run (item 528 (4)).
    let (kept_lines, listed) = match load_kept_lines(&root)? {
        Some(kept) => (kept, true),
        None => (
            make_kept_lines(&root, &all_paths(&root)?, Some(&set))?,
            false,
        ),
    };
    let map = earlier_names(&set);
    if let Some(file) = print {
        if file == table::MAP_FILE {
            print!("{map}");
            return Ok(());
        }
        let p = pass(&root, &[file.to_string()], true, Some(&set), &kept_lines)?;
        let text = match p.writes.into_iter().next() {
            Some((_, bytes)) => bytes,
            None => read_file(&root.join(file))?,
        };
        print!("{}", String::from_utf8_lossy(&text));
        return Ok(());
    }
    let top = git(&root, &["rev-parse", "--show-toplevel"])
        .ok_or_else(|| format!("rename-product: {} is not a git checkout", root.display()))?;
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim());
    if top.canonicalize().ok() != root.canonicalize().ok() {
        return Err(format!(
            "rename-product: {} is not the top of its checkout",
            root.display()
        ));
    }
    let dirty =
        git(&root, &["status", "--porcelain"]).ok_or("rename-product: `git status` failed")?;
    if !dirty.is_empty() && !dry {
        return Err("rename-product: the tree has uncommitted changes; commit them first, so the rename is a commit of its own".into());
    }
    let paths = match since {
        None => all_paths(&root)?,
        Some(base) => {
            let diff = git(&root, &["diff", "--name-only", "--no-renames", "-z", base])
                .ok_or_else(|| format!("rename-product: `git diff {base}` failed"))?;
            let mut paths: Vec<String> = diff
                .split(|&b| b == 0)
                .filter(|p| !p.is_empty())
                .map(|p| String::from_utf8_lossy(p).into_owned())
                .collect();
            paths.sort();
            paths
        }
    };
    let mut p = pass(&root, &paths, false, Some(&set), &kept_lines)?;
    let map_written = fs::read(root.join(table::MAP_FILE)).ok().as_deref() != Some(map.as_bytes());
    if map_written {
        p.writes
            .push((table::MAP_FILE.to_string(), map.into_bytes()));
    }
    if !listed {
        p.writes.push((
            table::KEPT_LINES_FILE.to_string(),
            render_kept_lines(&kept_lines).into_bytes(),
        ));
    }
    if since.is_none() {
        let problems = stale(&p.used);
        if !problems.is_empty() && !dry {
            return Err(format!(
                "rename-product: nothing written:\n  {}",
                problems.join("\n  ")
            ));
        }
        for problem in &problems {
            println!("xtask: rename-product (dry run): {problem}");
        }
    }
    print!(
        "xtask: rename-product{}, formats from {set_file} ({status}): {}",
        if dry {
            " (dry run, nothing written)"
        } else {
            ""
        },
        report(&p, by_file)
    );
    println!(
        "  the dated records' kept lines (item 528 (4)): {} lines of {} files, {} {}",
        count(kept_lines.values().flat_map(BTreeMap::values).sum()),
        kept_lines.len(),
        if listed {
            "as listed in"
        } else {
            "listed now in"
        },
        table::KEPT_LINES_FILE
    );
    println!(
        "  the map of the earlier names, {}: {}",
        table::MAP_FILE,
        if map_written {
            "written from the table and the set"
        } else {
            "as the table and the set give it"
        }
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

/// The prefix of the variables `xtask` reads since the rename (ruling 3).
const NEW_PREFIX: &str = "INTUENCE_";
/// The prefixes they had before it, longest first: ORIGINS' and Origin's.
const OLD_PREFIXES: [&str; 2] = ["ORIGINS_", "ORIGIN_"];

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
    OLD_PREFIXES
        .iter()
        .find_map(|old| name.strip_prefix(old))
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
        "the product is Intuence Operating System (TASKS items 215 and 263), and so are the variables xtask reads: {}",
        refused.into_iter().collect::<Vec<_>>().join("; ")
    ))
}

/// The formats' names the run used, committed with it (owner items 526 to 529): check gives it to
/// [`gate`] by name.
pub(crate) const SET_FILE: &str = "developer-tools/xtask/src/product_name/formats.toml";

/// `cargo xtask product-name-gate`: every occurrence of either name's six letters in every
/// tracked file (text and binary) and path is English or kept by the table, "Intuence OS" is
/// written nowhere but item 522's quote and rule, and every keep entry and hand fix in the table
/// still applies to something.
///
/// The gate reads with the format set as well: a tree the rename has already run on then shows
/// any old format name left in it, and a hand fix whose file moved with the set (`oidl/`, the
/// container's tools) is found at its new path. The set is `--formats FILE`, or else the one
/// committed at [`SET_FILE`] under the root, which check names (the run's own set, so that the
/// verdict does not depend on how the gate is called). A root without that file, such as a test's
/// scratch folder, is read with no set.
/// The gate's findings of an article right before the full name in the file at `path` (the
/// Founder session's ruling under item 527 (6)), outside what the gate keeps as history: a file
/// the table keeps whole (but the tool's own), a marked region, a dated record's kept line.
fn articles(
    path: &str,
    bytes: &[u8],
    starts: &[usize],
    kept: Option<&BTreeMap<String, usize>>,
) -> Result<Vec<String>> {
    let own = table::TOOL_FILES.iter().any(|f| matches_path(f, path));
    if (kept_whole(path).is_some() && !own) || binary(bytes) {
        return Ok(Vec::new());
    }
    let mut regions = regions(path, bytes)?;
    if let Some(kept) = kept.filter(|_| dated(path)) {
        regions.extend(dated_lines(bytes, kept));
    }
    Ok(bytes::articles(bytes)
        .into_iter()
        .filter(|at| !regions.iter().any(|(r, _)| r.contains(at)))
        .map(|at| {
            let (line, text) = line_of(bytes, starts, at);
            let text: String = if unshown(path) {
                UNSHOWN_TEXT.into()
            } else {
                text.chars().take(120).collect()
            };
            format!(
                "{path}:{line}: an article before the full name, which takes none (the Founder session's ruling under item 527 (6)): reword it by function, \"the system's\": {text}"
            )
        })
        .collect())
}

pub(crate) fn gate(args: &[&str]) -> Result {
    const USAGE: &str = "product-name-gate [--root DIR] [--formats FILE]";
    let (mut root, mut set_file) = (None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let value = rest.next().ok_or(USAGE)?;
        match *arg {
            "--root" if root.is_none() => root = Some(PathBuf::from(value)),
            "--formats" if set_file.is_none() => set_file = Some(*value),
            _ => return Err(USAGE.into()),
        }
    }
    let root = root.unwrap_or_else(repo_root);
    let set_file = set_file
        .map(PathBuf::from)
        .or_else(|| Some(root.join(SET_FILE)).filter(|file| file.is_file()));
    let set = match set_file {
        Some(file) => Some(
            formats::parse(&String::from_utf8_lossy(&read_file(&file)?)).map_err(|e| {
                format!("product-name-gate: the format set {}: {e}", file.display())
            })?,
        ),
        None => None,
    };
    let paths = all_paths(&root)?;
    let kept_lines = load_kept_lines(&root)
        .map_err(|e| format!("product-name-gate: {e}"))?
        .unwrap_or_default();
    let p = pass(&root, &paths, true, set.as_ref(), &kept_lines)?;
    let mut findings = Vec::new();
    if let Some(set) = &set
        && fs::read(root.join(table::MAP_FILE)).ok().as_deref()
            != Some(earlier_names(set).as_bytes())
    {
        findings.push(format!(
            "{}: not the map the table and the format set give; `cargo xtask rename-product --formats FILE` writes it",
            table::MAP_FILE
        ));
    }
    for path in &paths {
        let full = root.join(path);
        if !full.is_file() {
            continue;
        }
        let bytes = read_file(&full)?;
        let starts = line_starts(&bytes);
        findings.extend(articles(path, &bytes, &starts, kept_lines.get(path))?);
        if table::SHORT_FORM_ALLOWED
            .iter()
            .any(|f| matches_path(f, path))
        {
            continue;
        }
        for short in table::SHORT_FORMS {
            let form = short.as_bytes();
            for (at, _) in bytes.windows(form.len()).enumerate().filter(|(at, w)| {
                *w == form
                    && !bytes
                        .get(at + form.len())
                        .is_some_and(u8::is_ascii_alphanumeric)
            }) {
                let (line, text) = line_of(&bytes, &starts, at);
                let text: String = text.chars().take(120).collect();
                findings.push(format!(
                    "{path}:{line}: \"{short}\": the full name is Intuence Operating System, always, and no name takes \"OS\" (owner items 522 and 528 (6)): {text}"
                ));
            }
        }
    }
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
    for (path, at, form) in &p.binary_bytes {
        findings.push(format!(
            "{path}: byte {at}: `{form}` in a binary file (round 15): make it again from its generator, or keep it in the table"
        ));
    }
    for (path, line, hex) in &p.magics {
        findings.push(format!(
            "{path}:{line}: a spelling of the container's magic that is not {}'s (check B): {hex}",
            table::MAGIC_SOURCE
        ));
    }
    for (path, _) in &p.writes {
        if !p.by_file.iter().any(|(f, _)| f == path) {
            findings.push(format!(
                "{path}: rename-product would still change it (an archive, a hand fix or a note)"
            ));
        }
    }
    findings.extend(stale(&p.used));
    if !findings.is_empty() {
        let shown: Vec<_> = findings.iter().take(60).cloned().collect();
        return Err(format!(
            "product-name gate (TASKS items 215 and 263): {} findings; `cargo xtask rename-product --formats FILE` renames them, or the table keeps them with a reason:\n  {}{}",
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
        "xtask: product-name gate (TASKS items 215 and 263): {} files and their paths read; every occurrence of the six letters is the new name, English, or kept by the table ({} kept, by {} entries and the regions), and every entry and hand fix still applies",
        count(p.read),
        count(kept),
        table::KEPT.len()
    );
    Ok(())
}
