//! `cargo xtask fuzz audit <job output>` (TASKS item 290; FZ3 (a); the Chief Security Architect's
//! FS5 (a)): the fuzz step's output, as `tee` kept it in CI, searched for every input the run
//! kept, in every form a program prints bytes in, for libFuzzer's own words, and for the words of
//! Rust's panics and assertions (R4).
//!
//! The control [`CONTROL`]'s crash is kept on every run, so the search always has an input to look
//! for. If the redirect to the hidden log is taken away, libFuzzer prints that input as hex and
//! Base64 and names its file by its SHA-1, and the search finds them. The inputs searched for are
//! every file libFuzzer or `tmin` kept under the run's work folders: the controls' (`smoke_finds`,
//! and `mldsa65_finds` in the `mldsa65` job) and any finding's, and every form `tmin` left in the
//! fuzz folder's own `artifacts` (R8). What it prints names the control or target and the form,
//! never the bytes.
//!
//! A harness's assertion prints what it was given in its own `Debug` form, which no list of forms
//! can cover, so a panic's or an assertion's words anywhere in the job's output fail the audit,
//! whatever they hold (R4). The harness's own tests run before any input exists, their output kept
//! by the test runner, so a passing run prints none.
//!
//! **What it cannot see:** a form shorter than [`SHORTEST`] bytes is not searched for, since it
//! would be found by chance; an input that short can be found again by trying every input of its
//! length anyway. A form this search does not know is not found.

use std::fs;
use std::path::Path;

use super::{CONTROL, FINDINGS};
use crate::Result;

/// The shortest form searched for.
const SHORTEST: usize = 8;

/// Words that only libFuzzer's own output carries: one in the job's output means the redirect
/// did not hold, whatever the input.
const LIBFUZZER_WORDS: [&str; 6] = [
    "INFO: Seed:",
    "ERROR: libFuzzer",
    "SUMMARY: libFuzzer",
    "Test unit written to",
    "Base64: ",
    "stat::number_of_executed_units",
];

/// The names libFuzzer and `tmin` give an input's file, each before its SHA-1's 40 hex digits:
/// [`FINDINGS`]' four, a slow unit's, and `tmin`'s smaller forms'. One in the job's output is
/// refused whatever input it names, kept here or not (RR1).
const NAMES: [&str; 6] = [
    FINDINGS[0],
    FINDINGS[1],
    FINDINGS[2],
    FINDINGS[3],
    "slow-unit-",
    "minimized-from-",
];

/// Words of Rust's own panic and assertion messages (R4): `panicked at`, and the assertion lines
/// `assert!` and `assert_eq!` print, the latter with the two sides' `Debug` forms after `left:` and
/// `right:`.
const PANIC_WORDS: [&str; 5] = [
    "panicked at",
    "assertion failed",
    "assertion `left",
    "\n  left: ",
    "\n right: ",
];

/// An input the run kept: whose it is (a control's or a target's work folder), the name
/// libFuzzer gave its file, and its bytes.
struct Kept {
    owner: String,
    name: String,
    bytes: Vec<u8>,
}

/// Searches the job's output `output` for the inputs kept under `work` (`target/fuzz`) and in
/// `made` (the fuzz folder's `artifacts`, where `tmin` writes).
pub(crate) fn audit(output: &Path, work: &Path, made: &Path) -> Result {
    let log = fs::read(output).map_err(|e| format!("fuzz: audit: {}: {e}", output.display()))?;
    let kept = kept_inputs(work, made);
    if !kept.iter().any(|k| k.owner == CONTROL) {
        return Err(format!(
            "fuzz: audit: the control {CONTROL} kept no input in {}, so nothing shows that the \
             job's output holds no input",
            work.display()
        ));
    }
    let mut seen = Vec::new();
    for word in LIBFUZZER_WORDS {
        if contains(&log, word.as_bytes()) {
            seen.push(format!("libFuzzer's own words `{word}`"));
        }
    }
    for word in PANIC_WORDS {
        if contains(&log, word.as_bytes()) {
            seen.push(format!(
                "the words of a Rust panic or assertion `{}`",
                word.trim()
            ));
        }
    }
    if holds_a_name(&log) {
        seen.push("a name libFuzzer gives an input's file, a kind and 40 hex digits".to_string());
    }
    let mut searched = 0;
    for k in &kept {
        for (form, text) in forms(&k.name, &k.bytes) {
            searched += 1;
            if contains(&log, &text) {
                seen.push(format!("{}'s input as {form}", k.owner));
            }
        }
    }
    if seen.is_empty() {
        println!(
            "xtask: fuzz: audit: {} input(s) kept, {CONTROL}'s among them: none of their {searched} \
             forms, none of libFuzzer's own words and no panic are in the job's output",
            kept.len()
        );
        Ok(())
    } else {
        Err(format!(
            "fuzz: audit: the job's output holds {}: the redirect to the hidden log did not hold, \
             and each input named is public (FS7)",
            seen.join("; ")
        ))
    }
}

/// Every input kept under `work`, in each folder's `artifacts`, and in `made`, in each target's
/// folder: libFuzzer's failing inputs and `tmin`'s smaller forms of them.
fn kept_inputs(work: &Path, made: &Path) -> Vec<Kept> {
    let folders = |dir: &Path, inner: &str| -> Vec<(String, std::path::PathBuf)> {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| {
                let owner = f.file_name().to_string_lossy().into_owned();
                (owner, f.path().join(inner))
            })
            .collect()
    };
    let mut kept = Vec::new();
    for (owner, folder) in folders(work, "artifacts")
        .into_iter()
        .chain(folders(made, ""))
    {
        for file in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let ours = NAMES.iter().any(|f| name.starts_with(f));
            if let (true, Ok(bytes)) = (ours, fs::read(file.path())) {
                kept.push(Kept {
                    owner: owner.clone(),
                    name,
                    bytes,
                });
            }
        }
    }
    kept.sort_by(|a, b| (&a.owner, &a.name).cmp(&(&b.owner, &b.name)));
    kept
}

/// The forms an input is searched for in, each named, the shorter than [`SHORTEST`] left out. Each
/// follows the printer it names (R7):
/// - the bytes themselves, and hex in either case;
/// - the two lines libFuzzer prints for the unit it was running when it stopped: its list
///   ([`libfuzzer_list`]) and its ASCII line ([`libfuzzer_ascii`]), each as a local run printed
///   them (the tests hold the captured lines);
/// - Base64 with and without its padding, as libFuzzer's `Base64:` line has it;
/// - Rust's documented `<[u8]>::escape_ascii`, the form a harness's own message would use;
/// - the decimal list a `Debug` of a `Vec<u8>` prints;
/// - the input's SHA-256, and the SHA-1 that libFuzzer and `tmin` put in its file's name.
pub(super) fn forms(name: &str, bytes: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let base64 = super::seal::base64(bytes);
    let decimal = format!(
        "[{}]",
        bytes
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut all: Vec<(&'static str, String)> = vec![
        ("hex", bytes.iter().map(|b| format!("{b:02x}")).collect()),
        (
            "upper-case hex",
            bytes.iter().map(|b| format!("{b:02X}")).collect(),
        ),
        ("libFuzzer's 0x list", libfuzzer_list(bytes)),
        ("libFuzzer's ASCII line", libfuzzer_ascii(bytes)),
        ("Base64", base64.clone()),
        (
            "Base64 without its padding",
            base64.trim_end_matches('=').to_string(),
        ),
        ("Rust's escape_ascii", bytes.escape_ascii().to_string()),
        ("a Debug list of its bytes", decimal),
        (
            "its SHA-256",
            crate::reproducible::hex(&intuence_crypto::Sha256::digest(bytes), ""),
        ),
    ];
    // `crash-<sha1>`, `minimized-from-<sha1>`, and either with `.1` after it once moved (R8).
    if let Some((_, tail)) = name.rsplit_once('-') {
        let sha1: String = tail.chars().take_while(char::is_ascii_hexdigit).collect();
        all.push(("the SHA-1 in libFuzzer's name for it", sha1));
    }
    let mut out: Vec<(&'static str, Vec<u8>)> = vec![("its bytes themselves", bytes.to_vec())];
    out.extend(
        all.into_iter()
            .map(|(form, text)| (form, text.into_bytes())),
    );
    out.retain(|(_, text)| text.len() >= SHORTEST);
    out
}

/// libFuzzer's list of a unit's bytes: each in lower-case hex without padding, after `0x` and
/// before a comma.
fn libfuzzer_list(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("0x{b:x},")).collect()
}

/// libFuzzer's ASCII line for a unit: a printable byte as itself, except a backslash or a double
/// quote, which gets a backslash before it, and any other byte as a backslash and three octal
/// digits.
fn libfuzzer_ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            b'\\' => "\\\\".to_string(),
            b'"' => "\\\"".to_string(),
            0x20..=0x7e => char::from(b).to_string(),
            _ => format!("\\{b:03o}"),
        })
        .collect()
}

/// Whether `log` holds one of [`NAMES`] followed by 40 hex digits (RR1).
fn holds_a_name(log: &[u8]) -> bool {
    NAMES.iter().any(|name| {
        log.windows(name.len() + 40).any(|w| {
            w.starts_with(name.as_bytes()) && w[name.len()..].iter().all(u8::is_ascii_hexdigit)
        })
    })
}

/// Whether `haystack` holds `needle`.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target_dir;

    /// A work folder with the control's kept crash, of every kind of byte.
    fn work(name: &str) -> std::path::PathBuf {
        let work = target_dir()
            .join("xtask")
            .join(format!("fuzz-audit-{name}"));
        let _ = fs::remove_dir_all(&work);
        let artifacts = work.join(CONTROL).join("artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        fs::write(
            artifacts.join("crash-0123456789abcdef0123456789abcdef01234567"),
            b"CTRL\x00\x01\x7f\xff\\\"zz\r\n",
        )
        .unwrap();
        work
    }

    #[test]
    fn every_form_of_a_kept_input_is_found_and_a_clean_log_passes() {
        let work = work("forms");
        let log = work.join("job-output.txt");
        fs::write(
            &log,
            b"xtask: fuzz: smoke_finds was found\nxtask: fuzz: audit\n",
        )
        .unwrap();
        assert_eq!(audit(&log, &work, &work.join("made")), Ok(()));
        let bytes = fs::read(
            work.join(CONTROL)
                .join("artifacts")
                .join("crash-0123456789abcdef0123456789abcdef01234567"),
        )
        .unwrap();
        let all = forms("crash-0123456789abcdef0123456789abcdef01234567", &bytes);
        assert_eq!(
            all.len(),
            11,
            "every form is searched for an input this long"
        );
        for (form, text) in all {
            let mut planted = b"line before\n".to_vec();
            planted.extend_from_slice(&text);
            planted.extend_from_slice(b"\nline after\n");
            fs::write(&log, &planted).unwrap();
            let refused = audit(&log, &work, &work.join("made")).unwrap_err();
            assert!(refused.contains(form), "{form}: {refused}");
            assert!(
                !refused.contains("0123456789abcdef") && !refused.contains("CTRL"),
                "the audit's own words name no form's text: {refused}"
            );
        }
    }

    #[test]
    fn a_name_libfuzzer_gives_an_input_s_file_is_found() {
        // RR1: libFuzzer's name for a file, a kind and its SHA-1, even of an input not kept here.
        let work = work("names");
        let log = work.join("job-output.txt");
        for name in NAMES {
            fs::write(
                &log,
                format!("before\nartifacts/{name}{}\nafter\n", "9a".repeat(20)),
            )
            .unwrap();
            let refused = audit(&log, &work, &work.join("made")).unwrap_err();
            assert!(
                refused.contains("a name libFuzzer gives"),
                "{name}: {refused}"
            );
            assert!(!refused.contains("9a9a"), "{refused}");
        }
        // 39 digits after a kind, or 40 after a word that is not one, is not such a name.
        fs::write(
            &log,
            format!("crash-{}9\nsealed-{}\n", "9a".repeat(19), "9a".repeat(20)),
        )
        .unwrap();
        assert_eq!(audit(&log, &work, &work.join("made")), Ok(()));
    }

    #[test]
    fn libfuzzer_s_own_words_are_found() {
        let work = work("words");
        let log = work.join("job-output.txt");
        for word in LIBFUZZER_WORDS {
            fs::write(&log, format!("before\n{word} 123\nafter\n")).unwrap();
            assert!(
                audit(&log, &work, &work.join("made"))
                    .unwrap_err()
                    .contains(word),
                "{word}"
            );
        }
        // R6: libFuzzer prints its process number between `==` and `ERROR`.
        fs::write(
            &log,
            "before\n==4242== ERROR: libFuzzer: deadly signal\nafter\n",
        )
        .unwrap();
        assert!(
            audit(&log, &work, &work.join("made"))
                .unwrap_err()
                .contains("ERROR: libFuzzer")
        );
    }

    #[test]
    fn a_panic_s_words_are_found() {
        let work = work("panics");
        let log = work.join("job-output.txt");
        for word in PANIC_WORDS {
            fs::write(&log, format!("before\n{word}x 123\nafter\n")).unwrap();
            assert!(
                audit(&log, &work, &work.join("made"))
                    .unwrap_err()
                    .contains(word.trim()),
                "{word:?}"
            );
        }
        // A test's line that only names a panic is not one.
        fs::write(
            &log,
            "test tests::a_harness_should_panic - should panic ... ok\n",
        )
        .unwrap();
        assert_eq!(audit(&log, &work, &work.join("made")), Ok(()));
    }

    #[test]
    fn what_tmin_left_in_the_fuzz_folder_is_searched_too() {
        // R8: `tmin` writes into the fuzz folder's own `artifacts/<target>`.
        let work = work("made");
        let made = work.join("made");
        fs::create_dir_all(made.join("spcr")).unwrap();
        let form = b"a smaller form tmin made";
        fs::write(
            made.join("spcr")
                .join("minimized-from-4444444444444444444444444444444444444444"),
            form,
        )
        .unwrap();
        let log = work.join("job-output.txt");
        fs::write(&log, [&b"before\n"[..], form, b"\nafter\n"].concat()).unwrap();
        assert!(
            audit(&log, &work, &made)
                .unwrap_err()
                .contains("spcr's input")
        );
        fs::write(&log, "4444444444444444444444444444444444444444\n").unwrap();
        assert!(audit(&log, &work, &made).unwrap_err().contains("SHA-1"));
    }

    #[test]
    fn without_the_control_s_input_nothing_is_shown() {
        let work = work("empty");
        fs::remove_dir_all(work.join(CONTROL)).unwrap();
        let log = work.join("job-output.txt");
        fs::write(&log, b"clean\n").unwrap();
        assert!(
            audit(&log, &work, &work.join("made"))
                .unwrap_err()
                .contains("kept no input")
        );
    }

    #[test]
    fn libfuzzer_s_forms_are_the_ones_it_prints() {
        // R7: a made-up input of every kind of byte, and the two lines libFuzzer printed for it
        // when the smoke control stopped on it, as captured from a local run on 2026-12-07
        // (`smoke_finds -runs=10 -seed=1 <a folder holding only this input>`).
        let input = b"CTRL\x00\x01\x7f\xff\\\"zz\r\n\t' ~";
        let printed_list =
            "0x43,0x54,0x52,0x4c,0x0,0x1,0x7f,0xff,0x5c,0x22,0x7a,0x7a,0xd,0xa,0x9,0x27,0x20,0x7e,";
        let printed_ascii = r#"CTRL\000\001\177\377\\\"zz\015\012\011' ~"#;
        let forms = forms("crash-0123456789abcdef0123456789abcdef01234567.1", input);
        let get = |name: &str| {
            forms
                .iter()
                .find(|(f, _)| *f == name)
                .map(|(_, t)| String::from_utf8(t.clone()).unwrap())
        };
        assert_eq!(get("libFuzzer's 0x list").as_deref(), Some(printed_list));
        assert_eq!(
            get("libFuzzer's ASCII line").as_deref(),
            Some(printed_ascii)
        );
        // Rust's `escape_ascii`, by the escapes its documentation lists.
        assert_eq!(
            get("Rust's escape_ascii").as_deref(),
            Some(r#"CTRL\x00\x01\x7f\xff\\\"zz\r\n\t\' ~"#)
        );
        assert_eq!(get("Base64").as_deref(), Some("T1JHTgABf/9cInp6DQoJJyB+"));
        assert_eq!(
            get("a Debug list of its bytes").as_deref(),
            Some("[79, 82, 71, 78, 0, 1, 127, 255, 92, 34, 122, 122, 13, 10, 9, 39, 32, 126]")
        );
        assert_eq!(
            get("hex").as_deref(),
            Some("4354524c00017fff5c227a7a0d0a0927207e")
        );
        // The SHA-1 is read from the name, whatever follows it once moved (R8).
        assert_eq!(
            get("the SHA-1 in libFuzzer's name for it").as_deref(),
            Some("0123456789abcdef0123456789abcdef01234567")
        );
        // Under eight bytes, a form is not searched for.
        assert!(
            !super::forms("crash-x", b"AB\x00\n")
                .iter()
                .any(|(f, _)| *f == "its bytes themselves")
        );
    }
}
