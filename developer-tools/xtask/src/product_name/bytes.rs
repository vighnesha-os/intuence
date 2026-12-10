//! Names spelled as bytes (TASKS item 263, round 15; lane C's plan of 2026-12-10, views B1 to
//! B6). Kept whole by the table's entry for this module: its comments and tests name the forms.
//!
//! The classifier reads text: the six letters of either earlier name, and the set's rules read the
//! formats' names as words. A name spelled any other way passed it unseen. Round 14 missed the
//! container's magic written as a list of bytes (`0x89` then the acronym's letters as `b'…'`
//! items), so every vector made from it kept the old magic. This module decodes such spellings
//! into views, keeps a map from each decoded byte back to where it is written, and looks for
//! [`table::BYTE_FORMS`] in them:
//! - byte items in a list, `b'X'` and `0xNN` (B1, B2);
//! - integer hex constants of 4 to 8 bytes, in either byte order (B3);
//! - runs of hex digits, at either alignment, or in pairs with one separator (B4);
//! - string literals' escapes, ANSI sequences and joined literals (B5);
//! - the same escapes where a person writes them: a code file's comment lines, and every line of
//!   any other text file (B5 in prose);
//! - the four-letter tags the product's name led, in plain text;
//! - runs of decimal byte values in a list (the coordinator's word of 2026-12-10, after check B
//!   found the fuzz control's input written so);
//! - each form's Base64, at each of the three alignments a form can take in the encoded bytes,
//!   as fixed strings, case-sensitive: only the characters the form's own bits decide;
//! - a binary file's own bytes (B6).
//!
//! Known limits, which no file in the tree holds: C character lists (`{'O', 'N', …}`); xxd's
//! groups of four digits; a literal or a Base64 run broken across lines; odd digit counts;
//! constants over 16 digits; a single decimal integer spelling a form, as a magic written as one
//! `u32` in decimal (its hex spelling is read, as a constant). `ORIG_` (as in `ORIG_HEAD`) would be a false match, which fails the
//! gate visibly rather than passing unseen.

use super::formats::FormatSet;
use super::table::{self, ByteForm};
use std::ops::Range;

/// How a spelling was decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum View {
    /// Byte items in a list: `b'X'` and `0xNN`, separated by commas (B1, B2).
    Items,
    /// An integer hex constant of 4 to 8 bytes, read in either byte order (B3).
    Constant,
    /// A run of hex digits, read at either alignment, or in pairs with one separator (B4).
    HexText,
    /// A string literal's escapes, an ANSI sequence or a join between literals (B5).
    Escapes,
    /// Plain text: a tag the product's name led, which no word rule reads.
    Tag,
    /// Escapes written in a comment or a document, decoded as a literal's are (B5 in prose).
    Prose,
    /// Decimal byte values in a list, separated by commas.
    Decimal,
    /// A form's Base64, at one of its three alignments.
    Base64,
    /// A binary file's own bytes (B6).
    Binary,
}

impl View {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Items => "byte items in a list",
            Self::Constant => "a hex constant",
            Self::HexText => "hex digits",
            Self::Escapes => "a string's escapes or joins",
            Self::Tag => "a tag in plain text",
            Self::Prose => "escapes in a comment or a document",
            Self::Decimal => "decimal byte values in a list",
            Self::Base64 => "Base64",
            Self::Binary => "a binary file's bytes",
        }
    }
}

/// One decoded byte: its value, where it is written, and whether it is written as itself.
#[derive(Clone, Debug)]
struct Byte {
    value: u8,
    at: Range<usize>,
    plain: bool,
}

/// One form found in a view: the form, and where each of its bytes is written.
#[derive(Debug)]
pub(super) struct Hit {
    pub(super) view: View,
    pub(super) form: &'static ByteForm,
    pub(super) spans: Vec<Range<usize>>,
}

impl Hit {
    /// Where the hit starts in the file.
    pub(super) fn start(&self) -> usize {
        self.spans.iter().map(|s| s.start).min().unwrap_or(0)
    }

    /// What the set renames the form to, byte for byte, if it does: the set's value, cut to the
    /// form's length where the form is its first letters (`OCBO` of `OCBOR`).
    pub(super) fn new_form(&self, set: &FormatSet) -> Option<String> {
        let new = match self.form.set_key? {
            "acronym" => &set.acronym,
            key => set.abbr.get(key)?,
        };
        new.get(..self.form.form.len()).map(str::to_string)
    }

    /// The edits that spell the set's new form where the old one is written, each byte in the
    /// way its old one was, if the set renames the form and every changed byte can be spelled so.
    pub(super) fn edits(
        &self,
        bytes: &[u8],
        set: &FormatSet,
    ) -> Option<Vec<(Range<usize>, String)>> {
        // Base64 has no byte of its own to spell: a person writes it again.
        if self.view == View::Base64 {
            return None;
        }
        let new = self.new_form(set)?;
        // Hex digits take the case the hit's own hex spellings use; capitals where none has a
        // letter.
        let hex: Vec<&[u8]> = self
            .spans
            .iter()
            .filter_map(|s| hex_part(&bytes[s.clone()]))
            .collect();
        let lower = hex
            .iter()
            .any(|h| h.iter().any(|b| (b'a'..=b'f').contains(b)))
            && !hex
                .iter()
                .any(|h| h.iter().any(|b| (b'A'..=b'F').contains(b)));
        let mut out = Vec::new();
        for ((span, old), new) in self
            .spans
            .iter()
            .zip(self.form.form.bytes())
            .zip(new.bytes())
        {
            if old != new {
                let spelled = if self.view == View::Decimal {
                    decimal_spelling(&bytes[span.clone()], new)
                } else {
                    spell(&bytes[span.clone()], new, lower)?
                };
                out.push((span.clone(), spelled));
            }
        }
        Some(out)
    }
}

/// The hex digits of one byte's spelling, if it is spelled in hex: `0xNN` or `\xNN` (a suffix
/// left out), or two digits with an underscore.
fn hex_part(t: &[u8]) -> Option<&[u8]> {
    if t.starts_with(b"0x") || t.starts_with(b"0X") || t.starts_with(b"\\x") {
        t.get(2..4)
    } else {
        t.iter()
            .all(|b| b.is_ascii_hexdigit() || *b == b'_')
            .then_some(t)
    }
}

/// `new` written the way `old`, one byte's spelling, was: `b'X'`, `0xNN` (with a `u8` suffix
/// kept), `\xNN`, two hex digits (with a constant's underscore kept where it stood), or the
/// character itself; hex digits in small letters if `lower`. `None` where the new byte would need
/// an escape there (a quote or a backslash).
fn spell(old: &[u8], new: u8, lower: bool) -> Option<String> {
    let digits = || {
        if lower {
            format!("{new:02x}")
        } else {
            format!("{new:02X}")
        }
    };
    let plain = new.is_ascii_graphic() && !matches!(new, b'\'' | b'"' | b'\\');
    if old.starts_with(b"b'") {
        return plain.then(|| format!("b'{}'", char::from(new)));
    }
    if old.starts_with(b"0x") || old.starts_with(b"0X") || old.starts_with(b"\\x") {
        let prefix = std::str::from_utf8(&old[..2]).ok()?;
        let suffix = std::str::from_utf8(old.get(4..).unwrap_or_default()).ok()?;
        return Some(format!("{prefix}{}{suffix}", digits()));
    }
    if old.len() == 1 {
        return plain.then(|| char::from(new).to_string());
    }
    if old.iter().filter(|b| b.is_ascii_hexdigit()).count() == 2
        && old.iter().all(|b| b.is_ascii_hexdigit() || *b == b'_')
    {
        let new_digits = digits();
        let mut d = new_digits.chars();
        let mut out = String::new();
        for &b in old {
            if b == b'_' {
                out.push('_');
            } else {
                out.push(d.next()?);
            }
        }
        return Some(out);
    }
    None
}

/// `new` written in decimal the way `old` was, a `u8` suffix kept.
fn decimal_spelling(old: &[u8], new: u8) -> String {
    let digits = old.iter().take_while(|b| b.is_ascii_digit()).count();
    format!("{new}{}", String::from_utf8_lossy(&old[digits..]))
}

/// Whether the decoded bytes `dec[i..]` begin with `form`.
fn form_at(dec: &[Byte], i: usize, form: &ByteForm) -> bool {
    let f = form.form.as_bytes();
    let Some(part) = dec.get(i..i + f.len()) else {
        return false;
    };
    let same = part.iter().zip(f).all(|(b, c)| {
        if form.any_case {
            b.value.eq_ignore_ascii_case(c)
        } else {
            b.value == *c
        }
    });
    let after = form.not_before.as_bytes();
    let followed = !after.is_empty()
        && dec
            .get(i + f.len()..i + f.len() + after.len())
            .is_some_and(|next| next.iter().zip(after).all(|(b, c)| b.value == *c));
    same && !followed
}

/// Every form in `dec`, as hits of `view`, where `keep` agrees.
fn search(dec: &[Byte], view: View, keep: impl Fn(&[Byte], usize, &ByteForm) -> bool) -> Vec<Hit> {
    let mut out = Vec::new();
    for i in 0..dec.len() {
        for form in table::BYTE_FORMS {
            if form_at(dec, i, form) && keep(dec, i, form) {
                let part = &dec[i..i + form.form.len()];
                out.push(Hit {
                    view,
                    form,
                    spans: part.iter().map(|b| b.at.clone()).collect(),
                });
            }
        }
    }
    out
}

/// A byte that is part of a word.
fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The quotes whose literals the escapes view reads in a file at `path`, by its extension:
/// none for prose.
fn quotes(path: &str) -> &'static [u8] {
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
    match ext {
        "rs" | "c" | "h" => b"\"",
        "py" | "sh" | "zsh" | "toml" | "yml" | "yaml" => b"\"'",
        _ => b"",
    }
}

/// One byte item at `i`: `b'X'` with any of its escapes, or `0xNN`, as (value, length).
fn item_at(b: &[u8], i: usize) -> Option<(u8, usize)> {
    if i > 0 && word(b[i - 1]) {
        return None;
    }
    let rest = &b[i..];
    if rest.starts_with(b"b'") {
        let (value, len) = escape_at(rest, 2)?;
        return (rest.get(2 + len) == Some(&b'\'')).then_some((value, 3 + len));
    }
    let suffix = if rest.get(4..6) == Some(b"u8") { 2 } else { 0 };
    if (rest.starts_with(b"0x") || rest.starts_with(b"0X"))
        && rest
            .get(2..4)
            .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
        && !rest.get(4 + suffix).is_some_and(|&c| word(c))
    {
        let value = u8::from_str_radix(std::str::from_utf8(&rest[2..4]).ok()?, 16).ok()?;
        return Some((value, 4 + suffix));
    }
    None
}

/// The byte a literal's character or escape at `s[i..]` stands for, and its length.
fn escape_at(s: &[u8], i: usize) -> Option<(u8, usize)> {
    let c = *s.get(i)?;
    if c != b'\\' {
        return Some((c, 1));
    }
    Some(match *s.get(i + 1)? {
        b'x' => {
            let h = s.get(i + 2..i + 4)?;
            (
                u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()?,
                4,
            )
        }
        b'n' => (b'\n', 2),
        b'r' => (b'\r', 2),
        b't' => (b'\t', 2),
        b'e' => (0x1b, 2),
        b'0'..=b'7' => {
            let digits = s[i + 1..]
                .iter()
                .take(3)
                .take_while(|d| (b'0'..=b'7').contains(d))
                .count();
            let text = std::str::from_utf8(&s[i + 1..i + 1 + digits]).ok()?;
            (
                u8::try_from(u32::from_str_radix(text, 8).ok()?).ok()?,
                1 + digits,
            )
        }
        b'u' if s.get(i + 2) == Some(&b'{') => {
            let close = s[i..].iter().take(12).position(|&c| c == b'}')?;
            let text = std::str::from_utf8(&s[i + 3..i + close]).ok()?;
            let value = u32::from_str_radix(text, 16).ok()?;
            // A character past one byte decodes to a separator.
            (u8::try_from(value).unwrap_or(0), close + 1)
        }
        other => (other, 2),
    })
}

/// B1 and B2: runs of three or more byte items separated by commas.
fn items(b: &[u8]) -> Vec<Vec<Byte>> {
    let skip = |mut k: usize| {
        while b.get(k).is_some_and(u8::is_ascii_whitespace) {
            k += 1;
        }
        k
    };
    let mut runs = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some((value, len)) = item_at(b, i) else {
            i += 1;
            continue;
        };
        let mut run = vec![Byte {
            value,
            at: i..i + len,
            plain: false,
        }];
        let mut j = i + len;
        loop {
            let k = skip(j);
            if b.get(k) != Some(&b',') {
                break;
            }
            let k = skip(k + 1);
            let Some((value, len)) = item_at(b, k) else {
                break;
            };
            run.push(Byte {
                value,
                at: k..k + len,
                plain: false,
            });
            j = k + len;
        }
        if run.len() >= 3 {
            runs.push(run);
        }
        i = j;
    }
    runs
}

/// One decimal byte value at `i`, `0` to `255` with no leading zero and an optional `u8` suffix,
/// not part of a word, a number with a point or sign, or a hex constant: (value, length).
fn decimal_at(b: &[u8], i: usize) -> Option<(u8, usize)> {
    if i > 0 && (word(b[i - 1]) || matches!(b[i - 1], b'.' | b'-' | b'+')) {
        return None;
    }
    let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 3 || (digits > 1 && b[i] == b'0') {
        return None;
    }
    let value = u8::try_from(
        std::str::from_utf8(&b[i..i + digits])
            .ok()?
            .parse::<u16>()
            .ok()?,
    )
    .ok()?;
    let suffix = if b.get(i + digits..i + digits + 2) == Some(b"u8") {
        2
    } else {
        0
    };
    let end = i + digits + suffix;
    (!b.get(end).is_some_and(|&c| word(c) || c == b'.')).then_some((value, end - i))
}

/// Runs of three or more decimal byte values separated by commas (`[137, 79, 78, …]`).
fn decimals(b: &[u8]) -> Vec<Vec<Byte>> {
    let skip = |mut k: usize| {
        while b.get(k).is_some_and(u8::is_ascii_whitespace) {
            k += 1;
        }
        k
    };
    let mut runs = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some((value, len)) = decimal_at(b, i) else {
            i += 1;
            continue;
        };
        let mut run = vec![Byte {
            value,
            at: i..i + len,
            plain: false,
        }];
        let mut j = i + len;
        loop {
            let k = skip(j);
            if b.get(k) != Some(&b',') {
                break;
            }
            let k = skip(k + 1);
            let Some((value, len)) = decimal_at(b, k) else {
                break;
            };
            run.push(Byte {
                value,
                at: k..k + len,
                plain: false,
            });
            j = k + len;
        }
        if run.len() >= 3 {
            runs.push(run);
        }
        i = j;
    }
    runs
}

/// The Base64 characters of `form` when it begins `align` bytes past a multiple of three in the
/// encoded bytes: only those whose six bits all come from the form's own bytes.
fn base64_stable(form: &[u8], align: usize) -> Vec<u8> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (first, end) = (8 * align, 8 * (align + form.len()));
    let bit = |n: usize| (form[(n - first) / 8] >> (7 - (n - first) % 8)) & 1;
    (first.div_ceil(6)..)
        .take_while(|j| 6 * j + 6 <= end)
        .map(|j| ALPHABET[(0..6).fold(0usize, |v, k| (v << 1) | usize::from(bit(6 * j + k)))])
        .collect()
}

/// Every form's Base64 in `b`, at each alignment and, for a form matched in any case, in small
/// letters, capitals and with its first letter a capital. A form that `not_before` would make
/// another word is skipped where the longer word's Base64 stands.
fn base64(b: &[u8]) -> Vec<Hit> {
    let mut out = Vec::new();
    for form in table::BYTE_FORMS {
        let mut spellings = vec![form.form.to_string()];
        if form.any_case {
            let lower = form.form.to_ascii_lowercase();
            let mut title = lower.clone();
            title[..1].make_ascii_uppercase();
            spellings = vec![lower, title, form.form.to_ascii_uppercase()];
            spellings.dedup();
        }
        for spelling in &spellings {
            for align in 0..3 {
                let pattern = base64_stable(spelling.as_bytes(), align);
                let longer = (!form.not_before.is_empty()).then(|| {
                    base64_stable(format!("{spelling}{}", form.not_before).as_bytes(), align)
                });
                let mut from = 0;
                while let Some(p) = b[from..].iter().position(|&c| c == pattern[0]) {
                    let at = from + p;
                    from = at + 1;
                    if !b[at..].starts_with(&pattern) {
                        continue;
                    }
                    if longer
                        .as_ref()
                        .is_some_and(|l| b[at..].starts_with(l.as_slice()))
                    {
                        continue;
                    }
                    out.push(Hit {
                        view: View::Base64,
                        form,
                        spans: std::iter::once(at..at + pattern.len()).collect(),
                    });
                }
            }
        }
    }
    out
}

/// The bytes of the hex digits at `digits` (positions in `b`), read from `skip` digits in.
fn pairs(b: &[u8], digits: &[usize], skip: usize) -> Vec<Byte> {
    digits[skip..]
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|p| {
            let text = [b[p[0]], b[p[1]]];
            let value = u8::from_str_radix(std::str::from_utf8(&text).ok()?, 16).ok()?;
            Some(Byte {
                value,
                at: p[0]..p[1] + 1,
                plain: false,
            })
        })
        .collect()
}

/// B3: integer hex constants of 4 to 8 bytes, underscores dropped, in both byte orders.
fn constants(b: &[u8]) -> Vec<Vec<Byte>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 < b.len() {
        let opens =
            b[i] == b'0' && (b[i + 1] == b'x' || b[i + 1] == b'X') && (i == 0 || !word(b[i - 1]));
        if !opens {
            i += 1;
            continue;
        }
        let mut digits = Vec::new();
        let mut j = i + 2;
        while j < b.len() && (b[j].is_ascii_hexdigit() || b[j] == b'_') {
            if b[j] != b'_' {
                digits.push(j);
            }
            j += 1;
        }
        if (8..=16).contains(&digits.len()) && digits.len() % 2 == 0 {
            let be = pairs(b, &digits, 0);
            let mut le = be.clone();
            le.reverse();
            out.push(be);
            out.push(le);
        }
        i = j;
    }
    out
}

/// B4: runs of hex digits not part of a word or a constant. Eight or more contiguous digits are
/// read at both alignments; pairs separated by one space, colon or dash are read as pairs.
fn hex_text(b: &[u8]) -> Vec<Vec<Byte>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_hexdigit() || (i > 0 && word(b[i - 1])) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && b[j].is_ascii_hexdigit() {
            j += 1;
        }
        if j - i == 2 && matches!(b.get(j), Some(b' ' | b':' | b'-')) {
            // Pairs with one separator: `89 4F 4E …`, `89:4f:4e …`.
            let sep = b[j];
            let mut digits = vec![i, i + 1];
            let mut k = j;
            while b.get(k) == Some(&sep)
                && b.get(k + 1..k + 3)
                    .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
                && !b.get(k + 3).is_some_and(|&c| word(c))
            {
                digits.extend([k + 1, k + 2]);
                k += 3;
            }
            if digits.len() >= 8 {
                out.push(pairs(b, &digits, 0));
            }
            i = k;
            continue;
        }
        let bounded = !b.get(j).is_some_and(|&c| word(c));
        if bounded && j - i >= 8 {
            let digits: Vec<usize> = (i..j).collect();
            out.push(pairs(b, &digits, 0));
            out.push(pairs(b, &digits, 1));
        }
        i = j;
    }
    out
}

/// The literal opened by the quote at `open`, decoded, ANSI sequences removed, with where it
/// ends; `None` for a quote that closes nothing on its line (an apostrophe in prose).
fn literal(b: &[u8], open: usize) -> Option<(Vec<Byte>, usize)> {
    let quote = b[open];
    let mut out: Vec<Byte> = Vec::new();
    let mut i = open + 1;
    while i < b.len() && i < open + 4096 {
        if b[i] == quote {
            return Some((strip_csi(out), i + 1));
        }
        if b[i] == b'\n' {
            return None;
        }
        if b[i] == b'\\' && b.get(i + 1) == Some(&b'\n') {
            // A line continuation: the next line's leading spaces are not part of the string.
            i += 2;
            while b.get(i).is_some_and(|c| *c == b' ' || *c == b'\t') {
                i += 1;
            }
            continue;
        }
        let (value, len) = escape_at(b, i)?;
        out.push(Byte {
            value,
            at: i..i + len,
            plain: len == 1,
        });
        i += len;
    }
    None
}

/// The decoded bytes with every ANSI control sequence (ESC `[`, parameters, a final byte) taken
/// out.
fn strip_csi(dec: Vec<Byte>) -> Vec<Byte> {
    let mut out = Vec::with_capacity(dec.len());
    let mut i = 0;
    while i < dec.len() {
        if dec[i].value == 0x1b && dec.get(i + 1).is_some_and(|b| b.value == b'[') {
            let mut j = i + 2;
            while j < dec.len() && (0x20..=0x3f).contains(&dec[j].value) {
                j += 1;
            }
            i = j + 1;
            continue;
        }
        out.push(dec[i].clone());
        i += 1;
    }
    out
}

/// Where the `concat!` whose `(` is at `open` closes.
fn closing(b: &[u8], open: usize) -> usize {
    let mut depth = 0usize;
    for (j, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return j;
                }
            }
            _ => {}
        }
    }
    b.len()
}

/// B5: each string literal of a code file, decoded, with literals that touch joined: separated by
/// whitespace only, or by commas inside `concat!`. With each, the span of its contents, from the
/// first literal's opening quote to the last one's closing quote, so a sequence removed at either
/// end is seen.
fn strings(path: &str, b: &[u8]) -> Vec<(Vec<Byte>, Range<usize>)> {
    let quotes = quotes(path);
    let mut out: Vec<(Vec<Byte>, Range<usize>)> = Vec::new();
    if quotes.is_empty() {
        return out;
    }
    let mut last_end = None;
    let mut concat_until = 0;
    let (mut line_start, mut scanned) = (0, 0);
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"concat!(") {
            concat_until = closing(b, i + 7);
        }
        while scanned < i {
            if b[scanned] == b'\n' {
                line_start = scanned + 1;
            }
            scanned += 1;
        }
        let opens_line = b[line_start..i].iter().all(u8::is_ascii_whitespace);
        let comment = b[i..].starts_with(b"//") || (b[i] == b'#' && !b[i..].starts_with(b"#["));
        if opens_line && comment {
            // A comment line: its quotes are prose.
            i = b[i..]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(b.len(), |p| i + p);
            continue;
        }
        if !quotes.contains(&b[i]) {
            i += 1;
            continue;
        }
        if b[i] == b'"' && i > 0 && b[i - 1] == b'\'' && b.get(i + 1) == Some(&b'\'') {
            // The character literal '"'.
            i += 2;
            continue;
        }
        let raw = quotes == b"\""
            && b[..i]
                .iter()
                .rev()
                .take_while(|&&c| c == b'#' || c == b'r')
                .any(|&c| c == b'r');
        if raw {
            let hashes = b[..i].iter().rev().take_while(|&&c| c == b'#').count();
            let mut close = vec![b'"'];
            close.extend(std::iter::repeat_n(b'#', hashes));
            i = b[i + 1..]
                .windows(close.len())
                .position(|w| w == close.as_slice())
                .map_or(b.len(), |p| i + 1 + p + close.len());
            last_end = None;
            continue;
        }
        let Some((dec, end)) = literal(b, i) else {
            i += 1;
            continue;
        };
        let joined = last_end.is_some_and(|e: usize| {
            let between = &b[e..i];
            between.iter().all(u8::is_ascii_whitespace)
                || (i < concat_until
                    && between
                        .iter()
                        .all(|c| c.is_ascii_whitespace() || *c == b','))
        });
        match out.last_mut() {
            Some((prev, span)) if joined => {
                prev.extend(dec);
                span.end = end - 1;
            }
            _ => out.push((dec, i + 1..end - 1)),
        }
        last_end = Some(end);
        i = end;
    }
    out
}

/// B5 in prose: the comment lines of a code file, and every line of any other text file, with the
/// escapes a person writes there (`\xNN`, `\r`, `\n`, `\t`, `\e`, an octal `\0`) decoded and ANSI
/// sequences removed; any other backslash is itself. A comment's `b"\x89ONBF\r\n\x1a"` spells the
/// magic as the code does. Each line with the span it covers.
fn prose(path: &str, b: &[u8]) -> Vec<(Vec<Byte>, Range<usize>)> {
    let code = !quotes(path).is_empty();
    let mut out = Vec::new();
    let mut next = 0;
    for line in b.split(|&c| c == b'\n') {
        let start = next;
        next += line.len() + 1;
        let lead = line.trim_ascii_start();
        let comment =
            lead.starts_with(b"//") || (lead.starts_with(b"#") && !lead.starts_with(b"#["));
        if (code && !comment) || !line.contains(&b'\\') {
            continue;
        }
        let mut dec = Vec::new();
        let mut i = 0;
        while i < line.len() {
            let known = line[i] == b'\\'
                && matches!(
                    line.get(i + 1),
                    Some(b'x' | b'n' | b'r' | b't' | b'e' | b'0'..=b'7')
                );
            let (value, len) = if known {
                escape_at(line, i).unwrap_or((line[i], 1))
            } else {
                (line[i], 1)
            };
            dec.push(Byte {
                value,
                at: start + i..start + i + len,
                plain: len == 1,
            });
            i += len;
        }
        out.push((strip_csi(dec), start..start + line.len()));
    }
    out
}

/// Whether the form at `dec[i..]`, decoded from text whose contents span `span`, is spelled other
/// than as plain text: joined from two literals, with an escape in it, or with an escape or a
/// removed ANSI sequence right before or after it, at `span`'s ends too. The six letters must
/// also be a word once decoded (`\r\nOrigin\x1b[0m OS` prints "Origin OS").
fn decoded(dec: &[Byte], i: usize, form: &ByteForm, span: &Range<usize>) -> bool {
    let part = &dec[i..i + form.form.len()];
    let joined = part.windows(2).any(|w| w[0].at.end != w[1].at.start);
    let escaped = part.iter().any(|x| !x.plain);
    let (first, last) = (&part[0], &part[part.len() - 1]);
    let touches = i.checked_sub(1).map_or(first.at.start != span.start, |p| {
        !dec[p].plain || dec[p].at.end != first.at.start
    }) || dec
        .get(i + part.len())
        .map_or(last.at.end != span.end, |x| {
            !x.plain || last.at.end != x.at.start
        });
    if !form.any_case {
        return joined || escaped || touches;
    }
    let bounded = !i.checked_sub(1).is_some_and(|p| word(dec[p].value))
        && !dec.get(i + part.len()).is_some_and(|x| word(x.value));
    bounded && (joined || escaped || touches)
}

/// Every byte of `b` as itself.
fn plain(b: &[u8]) -> Vec<Byte> {
    b.iter()
        .enumerate()
        .map(|(i, &value)| Byte {
            value,
            at: i..i + 1,
            plain: true,
        })
        .collect()
}

/// Every hit of the views in a text file at `path`, before any keep.
pub(super) fn text_hits(path: &str, b: &[u8]) -> Vec<Hit> {
    let mut out = Vec::new();
    let any = |_: &[Byte], _: usize, _: &ByteForm| true;
    for run in items(b) {
        out.extend(search(&run, View::Items, any));
    }
    for run in decimals(b) {
        out.extend(search(&run, View::Decimal, any));
    }
    out.extend(base64(b));
    for (s, span) in strings(path, b) {
        out.extend(search(&s, View::Escapes, |dec, i, form| {
            decoded(dec, i, form, &span)
        }));
    }
    for (s, span) in prose(path, b) {
        out.extend(search(&s, View::Prose, |dec, i, form| {
            decoded(dec, i, form, &span)
        }));
    }
    for run in constants(b) {
        out.extend(search(&run, View::Constant, any));
    }
    for run in hex_text(b) {
        out.extend(search(&run, View::HexText, any));
    }
    out.extend(search(&plain(b), View::Tag, |dec, i, form| {
        form.tag
            && !i
                .checked_sub(1)
                .is_some_and(|p| dec[p].value.is_ascii_alphanumeric())
    }));
    dedup(out)
}

/// Every hit in a binary file: the forms the classifier does not read there (its six letters
/// are its own).
pub(super) fn binary_hits(b: &[u8]) -> Vec<Hit> {
    let mut out = Vec::new();
    for form in table::BYTE_FORMS.iter().filter(|f| !f.any_case) {
        let (f, after) = (form.form.as_bytes(), form.not_before.as_bytes());
        let mut from = 0;
        while let Some(p) = b[from..].windows(f.len()).position(|w| w == f) {
            let at = from + p;
            from = at + 1;
            let end = at + f.len();
            if !after.is_empty() && b.get(end..end + after.len()) == Some(after) {
                continue;
            }
            out.push(Hit {
                view: View::Binary,
                form,
                spans: (at..end).map(|k| k..k + 1).collect(),
            });
        }
    }
    dedup(out)
}

/// One hit for each form at each place, the first view found.
fn dedup(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by_key(|h| (h.start(), h.form.form, h.view));
    hits.dedup_by(|a, b| a.start() == b.start() && a.form.form == b.form.form);
    hits
}

/// Every spelling of the container's magic in a text file: eight decoded bytes shaped like it
/// (`0x89`, a letter and `NBF`, then `\r\n\x1a`), as (where it is written, its bytes). Check B
/// (the Founder session's, 2026-12-10): each must equal the header's constant.
pub(super) fn magics(path: &str, b: &[u8]) -> Vec<(usize, Vec<u8>)> {
    let mut runs = items(b);
    runs.extend(decimals(b));
    runs.extend(hex_text(b));
    runs.extend(constants(b));
    runs.extend(strings(path, b).into_iter().map(|(d, _)| d));
    runs.extend(prose(path, b).into_iter().map(|(d, _)| d));
    let mut out = Vec::new();
    for run in runs {
        for w in run.windows(8) {
            let v: Vec<u8> = w.iter().map(|x| x.value).collect();
            if v[0] == 0x89 && v[2..5] == *b"NBF" && v[5..] == [0x0d, 0x0a, 0x1a] {
                out.push((w[0].at.start, v));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Where "a", "an" or "the", in any case, stands right before the full name: with spaces
/// between, or a line break and the next line's comment leader (`//`, `#`, `*`, `>`). The
/// article's offset, for each. The Founder session's ruling under item 527 (6): the full name
/// takes no article.
pub(super) fn articles(b: &[u8]) -> Vec<usize> {
    let name = table::NEW_FULL.as_bytes();
    let back_over_spaces = |mut j: usize| {
        while j > 0 && matches!(b[j - 1], b' ' | b'\t') {
            j -= 1;
        }
        j
    };
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = b[from..].windows(name.len()).position(|w| w == name) {
        let at = from + p;
        from = at + name.len();
        // Markup on the name itself (`**`, `_`, a backquote, a link's `[`) stands between.
        let mut m = at;
        while m > 0 && matches!(b[m - 1], b'*' | b'_' | b'`' | b'[') {
            m -= 1;
        }
        let mut j = back_over_spaces(m);
        let mut k = j;
        while k > 0 && matches!(b[k - 1], b'/' | b'!' | b'#' | b'*' | b'>') {
            k -= 1;
        }
        let s = back_over_spaces(k);
        if s > 0 && b[s - 1] == b'\n' {
            // The name opens its line: the article may end the line before.
            j = s - 1;
            if j > 0 && b[j - 1] == b'\r' {
                j -= 1;
            }
            j = back_over_spaces(j);
        } else if k != j {
            continue;
        }
        let end = j;
        while j > 0 && b[j - 1].is_ascii_alphabetic() {
            j -= 1;
        }
        let w = &b[j..end];
        let article = [&b"a"[..], b"an", b"the"]
            .iter()
            .any(|a| w.eq_ignore_ascii_case(a));
        if article && end < m && !(j > 0 && word(b[j - 1])) {
            out.push(j);
        }
    }
    out
}
