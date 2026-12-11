//! The formats' names are a parameter (owner item 523, "Brand-free names"; TASKS item 263). No set
//! is compiled in: `cargo xtask rename-product` refuses to run without `--formats FILE`, and
//! refuses a set that breaks a length, repeats an extension, or holds a product name, old or new.
//! An extension is 4 to 12 lower-case letters or digits (owner item 527 (2)).
//!
//! The file is one table, `key = "value"` per line, `#` starting a comment:
//! - `status`: `placeholder` (a rehearsal) or `chosen` (the owner's set);
//! - `acronym`: the container's four capitals or digits, which the 8-byte header magic carries;
//! - `expansion`: the container's name for people;
//! - `ext.<role>` for each role in [`ROLES`], and `name.<role>` for each that has a name for
//!   people today;
//! - `magic.<role>` for each 8-byte magic in [`MAGICS`];
//! - `roles`: the word the signing roles named for the product take instead (owner item 527 (1):
//!   `origin-kernel` becomes `system-kernel` in item 526's set), lower-case letters;
//! - `abbr.<name>` for each of the formats' other names in [`ABBREVIATIONS`] (items 527 (4) and
//!   528 (2): `OCBOR-1` becomes `VCBOR-1`), capitals or digits;
//! - `abbr.idl` and `name.idl`, together or not at all: the interface language's letters and its
//!   name for people (item 528 (3)); item 528 (9) names them VIDL. Without them the language
//!   keeps `OIDL`;
//! - `magic.filesystem`: IntuenceFS's 8-byte magic, brand-free (item 528 (5)). The owner chose
//!   NATIVEFS (item 529).
//!
//! Kept whole by the table's own entry: it holds the old forms it renames.

use std::collections::BTreeMap;
use std::ops::Range;

use super::Kind;
use crate::Result;

/// The container's acronym before the rename.
pub(super) const OLD_ACRONYM: &str = "ONBF";

/// One profile's extension and name for people before the rename (ONBF.md §2's table and the
/// directive's formats table). A name of `None` has no product name in it today.
pub(super) struct Role {
    pub(super) key: &'static str,
    pub(super) old_ext: &'static str,
    pub(super) old_name: Option<&'static str>,
}

/// The profiles, by the spec's tags. KRN and SYS share the container's own extension.
pub(super) const ROLES: &[Role] = &[
    Role {
        key: "exe",
        old_ext: "ose",
        old_name: Some("System Executable"),
    },
    Role {
        key: "lib",
        old_ext: "osl",
        old_name: Some("Shared Library"),
    },
    Role {
        key: "app",
        old_ext: "oapp",
        old_name: Some("Application Bundle"),
    },
    Role {
        key: "pkg",
        old_ext: "osi",
        old_name: Some("Software Installer"),
    },
    Role {
        key: "drv",
        old_ext: "od",
        old_name: Some("Driver Package"),
    },
    Role {
        key: "sym",
        old_ext: "osym",
        old_name: None,
    },
    Role {
        key: "container",
        old_ext: "onbf",
        old_name: Some("Native Binary Format"),
    },
    // The interface language's sources (item 526): only the extension is the set's. The language,
    // its compiler `oidl` and its labels keep their letters until a ruling names them.
    Role {
        key: "interface",
        old_ext: "oidl",
        old_name: None,
    },
    Role {
        key: "key_certificate",
        old_ext: "",
        old_name: Some("Key Certificate"),
    },
];

/// The 8-byte magics before the rename, by role. The header's own magic, `\x89` + the acronym +
/// `\r\n\x1a`, follows the acronym.
pub(super) const MAGICS: &[(&str, &str)] = &[
    ("signature", "ONBFSIG1"),
    ("key", "ONBFKEY1"),
    ("test_key", "ONBFTKEY"),
];

/// The formats' other names (items 527 (4) and 528 (2)), by the set's key: the old letters. The
/// suites' are renamed only with their number (`OSS-1`, `OSS-1R`), since `OSS` alone is not ours.
pub(super) const ABBREVIATIONS: &[(&str, &str)] = &[
    ("cbor", "OCBOR"),
    ("key_certificate", "OKC"),
    ("suite", "OSS"),
];

/// The interface language's letters and its name for people after the product's, renamed only
/// when the set gives `abbr.idl` and `name.idl` (item 528 (3)).
pub(super) const OLD_IDL: &str = "OIDL";
pub(super) const OLD_IDL_NAME: &str = "Interface Definition Language";

/// IntuenceFS's magic before the rename (ADR-0006 F2): `magic.filesystem` replaces it.
pub(super) const OLD_FILESYSTEM_MAGIC: &str = "ORIGINFS";

/// What no field of a set may contain, in any case: the product's names, old and new.
const PRODUCT_NAMES: &[&str] = &["origin", "arnava", "intuence"];

/// A checked set.
#[derive(Debug)]
pub(crate) struct FormatSet {
    pub(super) placeholder: bool,
    pub(super) acronym: String,
    pub(super) expansion: String,
    pub(super) ext: BTreeMap<&'static str, String>,
    pub(super) name: BTreeMap<&'static str, String>,
    pub(super) magic: BTreeMap<&'static str, String>,
    /// The signing roles' word (item 527 (1)).
    pub(super) roles: String,
    /// The formats' other names, by [`ABBREVIATIONS`]' keys, and `idl` when the set names it.
    pub(super) abbr: BTreeMap<&'static str, String>,
    /// The interface language's name for people, when the set names it (item 528 (3)).
    pub(super) idl_name: Option<String>,
    /// IntuenceFS's 8-byte magic (item 528 (5)).
    pub(super) fs_magic: String,
}

/// One old token and what it becomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) old: String,
    pub(super) new: String,
    /// Matched in any case, and given the case it was found in (the acronym, the extensions).
    pub(super) cased: bool,
    /// Matched as written, followed by no digit: a name with its number (`OSS-1`, `OSS-1R`).
    pub(super) numbered: bool,
}

fn field(fields: &BTreeMap<String, String>, key: &str) -> Result<String> {
    fields
        .get(key)
        .cloned()
        .ok_or_else(|| format!("the format set has no `{key}`"))
}

/// Reads and checks a set.
pub(crate) fn parse(text: &str) -> Result<FormatSet> {
    let mut fields = BTreeMap::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .map(|(k, v)| (k.trim(), v.trim()))
            .ok_or_else(|| format!("format set line {}: not `key = \"value\"`", n + 1))?;
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .filter(|v| !v.contains('"'))
            .ok_or_else(|| {
                format!(
                    "format set line {}: the value is not one quoted string",
                    n + 1
                )
            })?;
        if fields.insert(key.to_string(), value.to_string()).is_some() {
            return Err(format!("format set line {}: `{key}` is given twice", n + 1));
        }
    }
    let placeholder = match field(&fields, "status")?.as_str() {
        "placeholder" => true,
        "chosen" => false,
        other => {
            return Err(format!(
                "the format set's status is `{other}`: `placeholder` or `chosen`"
            ));
        }
    };
    let acronym = field(&fields, "acronym")?;
    if acronym.len() != OLD_ACRONYM.len()
        || !acronym
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(format!(
            "the format set's acronym `{acronym}` is not {} capitals or digits: the header magic holds it",
            OLD_ACRONYM.len()
        ));
    }
    let mut set = FormatSet {
        placeholder,
        expansion: field(&fields, "expansion")?,
        acronym,
        ext: BTreeMap::new(),
        name: BTreeMap::new(),
        magic: BTreeMap::new(),
        roles: field(&fields, "roles")?,
        abbr: BTreeMap::new(),
        idl_name: None,
        fs_magic: field(&fields, "magic.filesystem")?,
    };
    if set.fs_magic.len() != OLD_FILESYSTEM_MAGIC.len()
        || !set.fs_magic.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(format!(
            "the format set's magic.filesystem `{}` is not {} printable bytes, as `{OLD_FILESYSTEM_MAGIC}` is",
            set.fs_magic,
            OLD_FILESYSTEM_MAGIC.len()
        ));
    }
    let idl = (fields.get("abbr.idl"), fields.get("name.idl"));
    let named: Vec<(&'static str, &str)> = ABBREVIATIONS
        .iter()
        .copied()
        .chain(idl.0.map(|_| ("idl", OLD_IDL)))
        .collect();
    for (key, old) in named {
        let abbr = field(&fields, &format!("abbr.{key}"))?;
        if !(2..=8).contains(&abbr.len())
            || !abbr
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            || abbr == old
        {
            return Err(format!(
                "the format set's abbr.{key} `{abbr}` is not 2 to 8 capitals or digits other than `{old}`"
            ));
        }
        if abbr == set.acronym || set.abbr.values().any(|a| *a == abbr) {
            return Err(format!("the format set repeats `{abbr}` (abbr.{key})"));
        }
        set.abbr.insert(key, abbr);
    }
    match idl {
        (Some(_), Some(name)) => set.idl_name = Some(name.clone()),
        (None, None) => {}
        _ => {
            return Err(
                "the format set gives one of abbr.idl and name.idl: the interface language's letters and its name come together (item 528 (3))"
                    .into(),
            );
        }
    }
    if !(3..=16).contains(&set.roles.len()) || !set.roles.bytes().all(|b| b.is_ascii_lowercase()) {
        return Err(format!(
            "the format set's roles `{}` is not 3 to 16 lower-case letters",
            set.roles
        ));
    }
    for role in ROLES {
        if !role.old_ext.is_empty() {
            let ext = field(&fields, &format!("ext.{}", role.key))?;
            // Item 527 (2): at least four characters, lower case.
            if !(4..=12).contains(&ext.len())
                || !ext
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            {
                return Err(format!(
                    "the format set's ext.{} `{ext}` is not 4 to 12 lower-case letters or digits (item 527 (2))",
                    role.key
                ));
            }
            if let Some((other, _)) = set.ext.iter().find(|(_, e)| **e == ext) {
                return Err(format!(
                    "the format set repeats the extension `{ext}` (ext.{other} and ext.{})",
                    role.key
                ));
            }
            set.ext.insert(role.key, ext);
        }
        if role.old_name.is_some() && role.key != "container" {
            set.name
                .insert(role.key, field(&fields, &format!("name.{}", role.key))?);
        }
    }
    for (key, old) in MAGICS {
        let magic = field(&fields, &format!("magic.{key}"))?;
        if magic.len() != old.len() || !magic.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(format!(
                "the format set's magic.{key} `{magic}` is not {} printable bytes, as `{old}` is",
                old.len()
            ));
        }
        set.magic.insert(key, magic);
    }
    let known: Vec<String> = [
        "status",
        "acronym",
        "expansion",
        "roles",
        "magic.filesystem",
    ]
    .iter()
    .map(|k| (*k).to_string())
    .chain(set.abbr.keys().map(|k| format!("abbr.{k}")))
    .chain(set.idl_name.iter().map(|_| "name.idl".to_string()))
    .chain(set.ext.keys().map(|k| format!("ext.{k}")))
    .chain(set.name.keys().map(|k| format!("name.{k}")))
    .chain(set.magic.keys().map(|k| format!("magic.{k}")))
    .collect();
    if let Some(extra) = fields.keys().find(|k| !known.contains(k)) {
        return Err(format!("the format set has `{extra}`, which no role uses"));
    }
    for (key, value) in &fields {
        let lower = value.to_ascii_lowercase();
        if let Some(name) = PRODUCT_NAMES.iter().find(|n| lower.contains(*n)) {
            return Err(format!(
                "the format set's `{key}` holds a product name ({name}): the formats' names are brand-free (owner item 523)"
            ));
        }
    }
    Ok(set)
}

impl FormatSet {
    /// Every token the formats' rename substitutes, longest first, so that a magic is matched
    /// before the acronym inside it.
    pub(super) fn tokens(&self) -> Vec<Token> {
        let mut tokens: Vec<Token> = MAGICS
            .iter()
            .map(|(key, old)| Token {
                old: (*old).to_string(),
                new: self.magic[key].clone(),
                cased: false,
                numbered: false,
            })
            .collect();
        tokens.push(Token {
            old: OLD_ACRONYM.to_string(),
            new: self.acronym.clone(),
            cased: true,
            numbered: false,
        });
        for (key, new) in &self.abbr {
            let old = if *key == "idl" {
                OLD_IDL
            } else {
                ABBREVIATIONS
                    .iter()
                    .find(|(k, _)| k == key)
                    .map_or("", |(_, o)| o)
            };
            tokens.push(if *key == "suite" {
                Token {
                    old: format!("{old}-1"),
                    new: format!("{new}-1"),
                    cased: false,
                    numbered: true,
                }
            } else {
                Token {
                    old: old.to_string(),
                    new: new.clone(),
                    cased: true,
                    numbered: false,
                }
            });
        }
        for role in ROLES.iter().filter(|r| !r.old_ext.is_empty()) {
            tokens.push(Token {
                old: format!(".{}", role.old_ext),
                new: format!(".{}", self.ext[role.key]),
                cased: true,
                numbered: false,
            });
        }
        tokens.sort_by(|a, b| b.old.len().cmp(&a.old.len()).then(a.old.cmp(&b.old)));
        tokens
    }

    /// What an old name for people becomes: the container's expansion or a role's name.
    pub(super) fn people_name(&self, role: &str) -> &str {
        if role == "container" {
            &self.expansion
        } else {
            &self.name[role]
        }
    }
}

/// The text `new` in the case `old` was found in: all capitals, all lower case, or title case.
pub(super) fn in_case_of(found: &[u8], new: &str) -> String {
    if found.iter().all(|b| !b.is_ascii_lowercase()) {
        new.to_ascii_uppercase()
    } else if found.iter().all(|b| !b.is_ascii_uppercase()) {
        new.to_ascii_lowercase()
    } else {
        let lower = new.to_ascii_lowercase();
        let mut chars = lower.chars();
        chars.next().map_or_else(String::new, |c| {
            c.to_ascii_uppercase().to_string() + chars.as_str()
        })
    }
}

/// One change the set makes.
pub(super) struct Edit {
    pub(super) range: Range<usize>,
    pub(super) new: String,
    pub(super) kind: Kind,
}

/// Whether `b` is an ASCII letter or digit.
fn alnum(b: Option<u8>) -> bool {
    b.is_some_and(|b| b.is_ascii_alphanumeric())
}

/// Whether an extension's letters at `i..end` stand where a file's name ends: not inside a longer
/// name (`.onbf-merkle` is the acronym's, `.ose_x` and `.osem` nobody's), not a method called on a
/// value (`self.osi(`, ACPI's `_OSI`), not a middle part of a dotted label
/// (`origin.oidl.interface.v1`), and not a crate in a Cargo profile (`[profile.dev.package.oidl]`).
fn ends_a_file_name(bytes: &[u8], i: usize, end: usize) -> bool {
    let after = bytes.get(end).copied();
    let dotted_word =
        after == Some(b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_alphabetic);
    !alnum(after)
        && !matches!(after, Some(b'_' | b'-' | b'('))
        && !dotted_word
        && !bytes[..i].ends_with(b"package")
}

/// Whether the two bytes before `i` are a string's escape (`\n`, `\t`, `\r`), which ends a
/// word in source text as a space does: `"[dependencies]\nonbf-pack = …"`.
fn after_escape(bytes: &[u8], i: usize) -> bool {
    i >= 2 && bytes[i - 2] == b'\\' && matches!(bytes[i - 1], b'n' | b't' | b'r')
}

impl Token {
    /// The change this token makes at `i`, if it is there with its boundaries: a magic stands
    /// alone; the acronym is not inside a longer word, though it may end a `CamelCase` one
    /// (`ParsedOnbf`) or take a plural `s`; an extension is not followed by a letter or digit.
    fn at(&self, bytes: &[u8], i: usize) -> Option<Edit> {
        let found = bytes.get(i..i + self.old.len())?;
        let before = i.checked_sub(1).map(|j| bytes[j]);
        let after = bytes.get(i + self.old.len()).copied();
        if self.numbered {
            return (found == self.old.as_bytes()
                && !alnum(before)
                && !after.is_some_and(|b| b.is_ascii_digit()))
            .then(|| Edit {
                range: i..i + self.old.len(),
                new: self.new.clone(),
                kind: Kind::FormatAbbreviation,
            });
        }
        if !self.cased {
            return (found == self.old.as_bytes() && !alnum(before) && !alnum(after)).then(|| {
                Edit {
                    range: i..i + self.old.len(),
                    new: self.new.clone(),
                    kind: Kind::FormatMagic,
                }
            });
        }
        if !found.eq_ignore_ascii_case(self.old.as_bytes()) {
            return None;
        }
        let letters = found.strip_prefix(b".").unwrap_or(found);
        let upper = letters.iter().all(|b| !b.is_ascii_lowercase());
        let lower = letters.iter().all(|b| !b.is_ascii_uppercase());
        let title = !upper
            && !lower
            && letters[0].is_ascii_uppercase()
            && letters[1..].iter().all(|b| !b.is_ascii_uppercase());
        if !(upper || lower || title) {
            return None;
        }
        let plural = |b: u8| b == b's' && !alnum(bytes.get(i + self.old.len() + 1).copied());
        let extension = found[0] == b'.';
        let fits = if extension {
            ends_a_file_name(bytes, i, i + self.old.len())
        } else {
            let start = match before {
                _ if after_escape(bytes, i) => true,
                Some(b) if b.is_ascii_lowercase() => title,
                Some(b) => !b.is_ascii_alphabetic(),
                None => true,
            };
            let end = match after {
                Some(b) if upper && b.is_ascii_lowercase() => plural(b),
                Some(b) if upper => !b.is_ascii_uppercase(),
                Some(b) => !b.is_ascii_lowercase(),
                None => true,
            };
            start && end
        };
        fits.then(|| {
            let new = self.new.strip_prefix('.').unwrap_or(&self.new);
            let cased = in_case_of(letters, new);
            Edit {
                range: i..i + self.old.len(),
                new: if extension {
                    format!(".{cased}")
                } else {
                    cased
                },
                kind: if extension {
                    Kind::FormatExtension
                } else if self.old == OLD_ACRONYM {
                    Kind::FormatAcronym
                } else {
                    Kind::FormatAbbreviation
                },
            }
        })
    }
}

impl FormatSet {
    /// Every change the set makes to `bytes`, in order.
    pub(super) fn edits(&self, bytes: &[u8]) -> Vec<Edit> {
        let tokens = self.tokens();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if !matches!(bytes[i], b'.' | b'O' | b'o') {
                i += 1;
                continue;
            }
            match tokens.iter().find_map(|t| t.at(bytes, i)) {
                Some(edit) => {
                    i = edit.range.end;
                    out.push(edit);
                }
                None => i += 1,
            }
        }
        out
    }
}

/// What the formats' rename leaves of the old names, outside `done`: the acronym in any case
/// where its boundaries did not allow it (`onbfdump`), and an extension's letters, in lower case,
/// written as a word without the dot (`` `ose` ``, `runtime/ose/`), as (byte offset, the old
/// form). ACPI's `_OSI` and the AML crate's `Osi` are not the installer's, so neither capitals
/// nor a word after `_` count. A person reads these: the set renames neither.
pub(super) fn left(bytes: &[u8], done: &[Range<usize>]) -> Vec<(usize, &'static str)> {
    let mut out = Vec::new();
    let words: Vec<&'static str> = std::iter::once(OLD_ACRONYM)
        .chain(
            ROLES
                .iter()
                .filter(|r| r.old_ext.len() > 2 && !matches!(r.key, "container" | "interface"))
                .map(|r| r.old_ext),
        )
        .collect();
    for (i, _) in bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| matches!(b, b'o' | b'O'))
    {
        if done.iter().any(|r| r.contains(&i)) {
            continue;
        }
        for &word in &words {
            let Some(found) = bytes.get(i..i + word.len()) else {
                continue;
            };
            let acronym = word == OLD_ACRONYM;
            if !(found.eq_ignore_ascii_case(word.as_bytes())
                && (acronym || found == word.as_bytes()))
            {
                continue;
            }
            let before = i.checked_sub(1).map(|j| bytes[j]);
            let after = bytes.get(i + word.len()).copied();
            let alone = !before.is_some_and(|b| b.is_ascii_alphabetic() || b == b'.' || b == b'_')
                && !after.is_some_and(|b| b.is_ascii_alphabetic());
            if acronym || alone {
                out.push((i, word));
            }
        }
    }
    out
}
