//! `cargo xtask fuzz audit <job output>` (TASKS item 290; FZ3 (a); the Chief Security Architect's
//! FS5 (a)): the fuzz step's output, as `tee` kept it in CI, searched for every input the run
//! kept, in every form a program prints bytes in, and for libFuzzer's own words.
//!
//! The control [`CONTROL`]'s crash is kept on every run, so the search always has an input to look
//! for. If the redirect to the hidden log is taken away, libFuzzer prints that input as hex and
//! Base64 and names its file by its SHA-1, and the search finds them. The inputs searched for are
//! every file libFuzzer or `tmin` kept under the run's work folders: the controls' (`smoke_finds`,
//! and `mldsa65_finds` in the `mldsa65` job) and any finding's. What it prints names the control
//! or target and the form, never the bytes.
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
    "==ERROR: libFuzzer",
    "SUMMARY: libFuzzer",
    "Test unit written to",
    "Base64: ",
    "stat::number_of_executed_units",
];

/// An input the run kept: whose it is (a control's or a target's work folder), the name
/// libFuzzer gave its file, and its bytes.
struct Kept {
    owner: String,
    name: String,
    bytes: Vec<u8>,
}

/// Searches the job's output `output` for the inputs kept under `work` (`target/fuzz`).
pub(crate) fn audit(output: &Path, work: &Path) -> Result {
    let log = fs::read(output).map_err(|e| format!("fuzz: audit: {}: {e}", output.display()))?;
    let kept = kept_inputs(work);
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
             forms and none of libFuzzer's own words are in the job's output",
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

/// Every input kept under `work`: each folder's `artifacts`, libFuzzer's failing inputs and
/// `tmin`'s smaller forms of them.
fn kept_inputs(work: &Path) -> Vec<Kept> {
    let mut kept = Vec::new();
    for folder in fs::read_dir(work).into_iter().flatten().flatten() {
        let owner = folder.file_name().to_string_lossy().into_owned();
        for file in fs::read_dir(folder.path().join("artifacts"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = file.file_name().to_string_lossy().into_owned();
            let ours =
                FINDINGS.iter().any(|f| name.starts_with(f)) || name.starts_with("minimized-from-");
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

/// The forms an input is searched for in, each named, the shorter than [`SHORTEST`] left out:
/// the bytes themselves; hex in either case; libFuzzer's `0x4f,0x52,` list; Base64 with and
/// without its padding; escapes as `\xNN`, `\xN` and octal, alone and between printable
/// characters; the decimal list a `Debug` of a `Vec<u8>` prints; the input's SHA-256; and the
/// SHA-1 in libFuzzer's name for its file.
pub(super) fn forms(name: &str, bytes: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let joined = |f: &dyn Fn(u8) -> String| bytes.iter().map(|&b| f(b)).collect::<String>();
    let printable = |b: u8| (0x20..0x7f).contains(&b) && b != b'\\' && b != b'"';
    let mixed = |escape: &dyn Fn(u8) -> String| {
        joined(&|b| {
            if printable(b) {
                char::from(b).to_string()
            } else {
                escape(b)
            }
        })
    };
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
        ("hex", joined(&|b| format!("{b:02x}"))),
        ("upper-case hex", joined(&|b| format!("{b:02X}"))),
        ("libFuzzer's 0x list", joined(&|b| format!("0x{b:x},"))),
        ("Base64", base64.clone()),
        (
            "Base64 without its padding",
            base64.trim_end_matches('=').to_string(),
        ),
        ("\\xNN escapes", joined(&|b| format!("\\x{b:02x}"))),
        (
            "printable text with \\xNN escapes",
            mixed(&|b| format!("\\x{b:02x}")),
        ),
        (
            "printable text with \\xN escapes",
            mixed(&|b| format!("\\x{b:x}")),
        ),
        (
            "printable text with octal escapes",
            mixed(&|b| format!("\\{b:03o}")),
        ),
        ("a Debug list of its bytes", decimal),
        (
            "its SHA-256",
            crate::reproducible::hex(&origin_crypto::Sha256::digest(bytes), ""),
        ),
    ];
    if let Some((_, sha1)) = name.rsplit_once('-') {
        all.push(("the SHA-1 in libFuzzer's name for it", sha1.to_string()));
    }
    let mut out: Vec<(&'static str, Vec<u8>)> = vec![("its bytes themselves", bytes.to_vec())];
    out.extend(
        all.into_iter()
            .map(|(form, text)| (form, text.into_bytes())),
    );
    out.retain(|(_, text)| text.len() >= SHORTEST);
    out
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
            b"ORGN\x00\x01\x7f\xff\\\"zz\r\n",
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
        assert_eq!(audit(&log, &work), Ok(()));
        let bytes = fs::read(
            work.join(CONTROL)
                .join("artifacts")
                .join("crash-0123456789abcdef0123456789abcdef01234567"),
        )
        .unwrap();
        let all = forms("crash-0123456789abcdef0123456789abcdef01234567", &bytes);
        assert_eq!(
            all.len(),
            13,
            "every form is searched for an input this long"
        );
        for (form, text) in all {
            let mut planted = b"line before\n".to_vec();
            planted.extend_from_slice(&text);
            planted.extend_from_slice(b"\nline after\n");
            fs::write(&log, &planted).unwrap();
            let refused = audit(&log, &work).unwrap_err();
            assert!(refused.contains(form), "{form}: {refused}");
            assert!(
                !refused.contains("0123456789abcdef") && !refused.contains("ORGN"),
                "the audit's own words name no form's text: {refused}"
            );
        }
    }

    #[test]
    fn libfuzzer_s_own_words_are_found() {
        let work = work("words");
        let log = work.join("job-output.txt");
        for word in LIBFUZZER_WORDS {
            fs::write(&log, format!("before\n{word} 123\nafter\n")).unwrap();
            assert!(audit(&log, &work).unwrap_err().contains(word), "{word}");
        }
    }

    #[test]
    fn without_the_control_s_input_nothing_is_shown() {
        let work = work("empty");
        fs::remove_dir_all(work.join(CONTROL)).unwrap();
        let log = work.join("job-output.txt");
        fs::write(&log, b"clean\n").unwrap();
        assert!(audit(&log, &work).unwrap_err().contains("kept no input"));
    }

    #[test]
    fn libfuzzer_s_forms_are_the_ones_it_prints() {
        let forms = forms("crash-x", b"AB\x00\n");
        let get = |name: &str| {
            forms
                .iter()
                .find(|(f, _)| *f == name)
                .map(|(_, t)| String::from_utf8(t.clone()).unwrap())
        };
        assert_eq!(
            get("libFuzzer's 0x list").as_deref(),
            Some("0x41,0x42,0x0,0xa,")
        );
        assert_eq!(get("Base64").as_deref(), Some("QUIACg=="));
        assert_eq!(
            get("a Debug list of its bytes").as_deref(),
            Some("[65, 66, 0, 10]")
        );
        assert_eq!(get("hex").as_deref(), Some("4142000a"));
        assert_eq!(
            get("printable text with \\xNN escapes").as_deref(),
            Some("AB\\x00\\x0a")
        );
        // Under eight bytes, a form is not searched for.
        assert_eq!(get("its bytes themselves"), None);
    }
}
