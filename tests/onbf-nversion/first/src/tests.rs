//! The first side's tests (TASKS item 164):
//! - every input renders in VERDICT's grammar, twice the same;
//! - `unimplemented` appears only in VERDICT §3.3's cases U1 to U3;
//! - each stage refuses a change planted for it, and every later stage is then `skipped`;
//! - the mode `merkle` reproduces `onbf-merkle`'s vectors;
//! - the corpus's Merkle inputs and INDEX are current.
//!
//! The regeneration commands, in order:
//! 1. `cargo test --package onbf-format --lib -- --ignored write_nversion_malicious_corpus`;
//! 2. `cargo run --manifest-path tests/fuzz/Cargo.toml -p origin-fuzz-harness --example seeds
//!    -- tests/fuzz/seeds` (the fuzz seeds, then the written inputs in `corpus/built`);
//! 3. `cargo test --package onbf-first -- --ignored write_corpus_index` (the Merkle inputs,
//!    `merkle-generated` and INDEX).

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn corpus() -> PathBuf {
    repo().join("tests/onbf-nversion/corpus")
}

// ------------------------------------------------------------------ inputs

/// The Merkle vectors' content of size `n`: byte `i` is `(i + n) mod 251`.
fn merkle_content(n: usize) -> Vec<u8> {
    (0..n).map(|i| ((i + n) % 251) as u8).collect()
}

/// One line of `runtime/onbf/merkle/tests/vectors/merkle.txt`.
struct Vector {
    size: usize,
    levels: u8,
    blocks: u64,
    root: String,
    store: String,
}

fn vectors() -> Vec<Vector> {
    let path = repo().join("runtime/onbf/merkle/tests/vectors/merkle.txt");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("Content n: byte i = (i + n) mod 251."),
        "merkle.txt no longer states the content rule this crate exports"
    );
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            assert_eq!(f.len(), 5, "{l}");
            Vector {
                size: f[0].parse().unwrap(),
                levels: f[1].parse().unwrap(),
                blocks: f[2].parse().unwrap(),
                root: f[3].to_string(),
                store: f[4].to_string(),
            }
        })
        .collect()
}

/// The largest Merkle input committed as a file (the coordinating session's ruling Q6); the
/// larger ones are listed in `merkle-generated`.
const COMMITTED_MERKLE: usize = 12_288;

/// The mode a committed corpus file is read in, from where it lies.
fn mode_of(path: &str) -> &'static str {
    match path.split_once('/') {
        Some(("malicious", _)) => "image",
        Some(("built", name)) if name.starts_with("image-") => "image",
        Some(("built", name)) if name.starts_with("manifest-") => "manifest-6",
        Some(("built", name)) if name.starts_with("sigblock-") => "sigblock",
        Some(("merkle", _)) => "merkle",
        _ => panic!("{path} is in no corpus directory"),
    }
}

/// Every committed corpus file, as INDEX lists it: `(path, mode)`, sorted by path.
fn corpus_files() -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    for dir in ["built", "malicious", "merkle"] {
        let Ok(entries) = std::fs::read_dir(corpus().join(dir)) else {
            continue;
        };
        for e in entries {
            let name = e.unwrap().file_name().into_string().unwrap();
            let path = format!("{dir}/{name}");
            let mode = mode_of(&path);
            out.push((path, mode));
        }
    }
    out.sort();
    out
}

/// The fuzz seeds VERDICT §7 names, with their modes.
const SEEDS: [(&str, &str); 4] = [
    ("onbf_image", "image"),
    ("ocbor", "manifest-6"),
    ("signature", "sigblock"),
    ("loader_place", "image"),
];

/// Every committed input the comparator reads, with its mode and a name for messages.
fn inputs() -> Vec<(String, &'static str, Vec<u8>)> {
    let mut out: Vec<_> = corpus_files()
        .into_iter()
        .map(|(path, mode)| {
            let bytes = std::fs::read(corpus().join(&path)).unwrap();
            (path, mode, bytes)
        })
        .collect();
    for (dir, mode) in SEEDS {
        let root = repo().join("tests/fuzz/seeds").join(dir);
        let mut names: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        for name in names {
            let bytes = std::fs::read(root.join(&name)).unwrap();
            out.push((format!("seeds/{dir}/{name}"), mode, bytes));
        }
    }
    assert!(out.len() > 150, "only {} inputs", out.len());
    out
}

/// Each input in its own mode, every image also as `nested`, and every manifest in every
/// `manifest-P`, so that each declared case and each other path is reached. The signed images
/// [`signed_images`] makes are among them, since no committed image is both signed and
/// accepted.
fn renders() -> Vec<(String, String, Vec<u8>, String)> {
    let mut out = Vec::new();
    let signed = signed_images()
        .into_iter()
        .map(|(name, bytes)| (name, "image", bytes));
    for (name, mode, bytes) in inputs().into_iter().chain(signed) {
        let mut modes = vec![mode.to_string()];
        if mode == "image" {
            modes.push("nested".into());
        }
        if mode == "manifest-6" {
            modes = (1..=8).map(|p| format!("manifest-{p}")).collect();
        }
        for m in modes {
            let text = render(&bytes, &m);
            out.push((name.clone(), m, bytes.clone(), text));
        }
    }
    out
}

// ------------------------------------------------------------------ the grammar

#[derive(Clone, Copy)]
enum Value {
    /// Unsigned decimal, no leading zeros.
    Int,
    /// Lowercase hex of exactly this many bytes.
    Bytes(usize),
    /// Lowercase hex of one byte or more, or `-`.
    Hex,
    /// `-`, or lowercase hex of 32 bytes.
    Hash32OrNone,
    /// `<n>,<n>`.
    Pair,
}

fn is_int(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))
}

fn is_hex(s: &str) -> bool {
    !s.is_empty()
        && s.len().is_multiple_of(2)
        && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn value_ok(v: Value, s: &str) -> bool {
    match v {
        Value::Int => is_int(s),
        Value::Bytes(n) => s.len() == 2 * n && is_hex(s),
        Value::Hex => s == "-" || is_hex(s),
        Value::Hash32OrNone => s == "-" || (s.len() == 64 && is_hex(s)),
        Value::Pair => s
            .split_once(',')
            .is_some_and(|(a, b)| is_int(a) && is_int(b)),
    }
}

/// `words` are `name=value` in exactly `spec`'s order. Returns the values by name.
fn fields<'a>(
    words: &[&'a str],
    spec: &[(&str, Value)],
) -> Result<BTreeMap<String, &'a str>, String> {
    if words.len() != spec.len() {
        return Err(format!("{} fields, want {}", words.len(), spec.len()));
    }
    let mut out = BTreeMap::new();
    for (w, (name, v)) in words.iter().zip(spec) {
        let Some((n, value)) = w.split_once('=') else {
            return Err(format!("`{w}` is not name=value"));
        };
        if n != *name || !value_ok(*v, value) {
            return Err(format!("`{w}`: want {name}= in its form"));
        }
        out.insert(n.to_string(), value);
    }
    Ok(out)
}

const STRUCTURE: &[(&str, Value)] = &[
    ("minor", Value::Int),
    ("profile", Value::Int),
    ("sections", Value::Int),
    ("sig_offset", Value::Int),
    ("sig_size", Value::Int),
    ("content_digest", Value::Bytes(64)),
];
const SECTION: &[(&str, Value)] = &[
    ("kind", Value::Int),
    ("flags", Value::Int),
    ("file_offset", Value::Int),
    ("stored_size", Value::Int),
    ("content_size", Value::Int),
    ("mem_offset", Value::Int),
    ("mem_size", Value::Int),
    ("compression", Value::Int),
    ("integrity", Value::Int),
    ("merkle_index", Value::Int),
    ("digest", Value::Bytes(32)),
];
const ENTRY: &[(&str, Value)] = &[
    ("role", Value::Int),
    ("suite", Value::Int),
    ("key_id", Value::Bytes(32)),
    ("profile", Value::Int),
    ("content_digest", Value::Bytes(64)),
    ("id", Value::Hex),
    ("version", Value::Hex),
    ("signing_time", Value::Int),
    ("statement", Value::Bytes(32)),
    ("sig_ed25519", Value::Bytes(64)),
    ("sig_mldsa", Value::Bytes(32)),
];
const KRN: &[(&str, Value)] = &[
    ("schema", Value::Int),
    ("build_id", Value::Bytes(32)),
    ("rustc", Value::Hex),
    ("rustc_commit", Value::Hex),
    ("llvm", Value::Hex),
    ("flags_digest", Value::Bytes(32)),
    ("cpu_features", Value::Int),
    ("shstk", Value::Int),
    ("ibt", Value::Int),
    ("entry", Value::Int),
    ("boot_info_abi", Value::Pair),
];
const RELOCS: &[(&str, Value)] = &[("slots", Value::Int), ("slots_sha256", Value::Bytes(32))];
const MERKLE: &[(&str, Value)] = &[
    ("content_size", Value::Int),
    ("levels", Value::Int),
    ("blocks", Value::Int),
    ("root", Value::Bytes(32)),
    ("store_sha256", Value::Hash32OrNone),
];

const IMAGE_STAGES: [&str; 8] = [
    "structure",
    "digest",
    "sigblock",
    "binding",
    "integrity",
    "ocbor",
    "manifest",
    "relocs",
];

fn stages_of(mode: &str) -> &'static [&'static str] {
    match mode {
        "image" | "nested" => &IMAGE_STAGES,
        "sigblock" => &["sigblock"],
        "merkle" => &["merkle"],
        _ if mode.starts_with("manifest-") => &["ocbor", "manifest"],
        _ => panic!("no such mode: {mode}"),
    }
}

/// One verdict read back: each stage's result word and `ok` fields, the profile and the span
/// of a KRN image's segments when `structure` was `ok`, and the result line.
#[derive(Default)]
struct Read {
    results: Vec<(String, String)>,
    profile: Option<u64>,
    span: u64,
    accepted: bool,
}

/// Checks `text` against VERDICT §3 to §5 for `mode`, and reads it back.
fn read(text: &str, mode: &str) -> Result<Read, String> {
    if !text.is_ascii() || !text.ends_with('\n') {
        return Err("not ASCII lines ending in LF".into());
    }
    let lines: Vec<&str> = text.lines().collect();
    for l in &lines {
        if l.is_empty() || l.ends_with(' ') || l.contains("  ") || l.contains('\t') {
            return Err(format!("badly spaced line `{l}`"));
        }
    }
    let mut it = lines.iter().copied().peekable();
    if it.next() != Some("onbf-verdict 1") || it.next() != Some(format!("mode {mode}").as_str()) {
        return Err("the two opening lines are wrong".into());
    }
    let mut r = Read::default();
    let mut sections = 0usize;
    let mut refused = false;
    for &stage in stages_of(mode) {
        let line = it.next().ok_or(format!("no `{stage}` line"))?;
        let words: Vec<&str> = line.split(' ').collect();
        if words.first() != Some(&stage) || words.len() < 2 {
            return Err(format!("want a `{stage}` line, found `{line}`"));
        }
        let result = words[1];
        let rest = &words[2..];
        if refused != (result == "skipped") {
            return Err(format!("`{line}`: `skipped` exactly after a refusal"));
        }
        let allowed = match result {
            "ok" | "refused" | "skipped" => true,
            "none" => matches!(stage, "sigblock" | "binding" | "relocs"),
            "unchecked" => stage == "relocs",
            "unimplemented" => matches!(stage, "binding" | "manifest" | "relocs"),
            _ => false,
        };
        if !allowed || (result != "ok" && !rest.is_empty()) {
            return Err(format!("`{line}`: no such result for `{stage}`"));
        }
        refused |= result == "refused";
        r.results.push((stage.to_string(), result.to_string()));
        if result != "ok" {
            continue;
        }
        match stage {
            "structure" => {
                let f = fields(rest, STRUCTURE)?;
                let profile: u64 = f["profile"].parse().unwrap();
                r.profile = Some(profile);
                let n: usize = f["sections"].parse().unwrap();
                for i in 0..n {
                    let l = it.next().ok_or("too few section lines")?;
                    let w: Vec<&str> = l.split(' ').collect();
                    if w.len() < 2 || w[0] != "section" || w[1] != i.to_string() {
                        return Err(format!("want `section {i}`, found `{l}`"));
                    }
                    let s = fields(&w[2..], SECTION)?;
                    if s["kind"] == "16" {
                        let end = s["mem_offset"].parse::<u64>().unwrap()
                            + s["mem_size"].parse::<u64>().unwrap();
                        r.span = r.span.max(end);
                    }
                }
                sections = n;
            }
            "sigblock" => {
                let f = fields(rest, &[("entries", Value::Int)])?;
                let n: usize = f["entries"].parse().unwrap();
                for i in 0..n {
                    let l = it.next().ok_or("too few entry lines")?;
                    let w: Vec<&str> = l.split(' ').collect();
                    if w.len() < 2 || w[0] != "entry" || w[1] != i.to_string() {
                        return Err(format!("want `entry {i}`, found `{l}`"));
                    }
                    fields(&w[2..], ENTRY)?;
                }
            }
            "integrity" => {
                fields(rest, &[])?;
                for i in 0..sections {
                    let l = it.next().ok_or("too few integrity lines")?;
                    let w: Vec<&str> = l.split(' ').collect();
                    let ok = w.len() >= 3
                        && w[0] == "integrity"
                        && w[1] == i.to_string()
                        && match w[2] {
                            "sha256" | "unchecked" | "store" | "parent" => w.len() == 3,
                            "merkle" => {
                                fields(&w[3..], &[("levels", Value::Int), ("blocks", Value::Int)])
                                    .is_ok()
                            }
                            _ => false,
                        };
                    if !ok {
                        return Err(format!("bad integrity line `{l}`"));
                    }
                }
            }
            "manifest" => {
                fields(rest, KRN)?;
            }
            "relocs" => {
                fields(rest, RELOCS)?;
            }
            "merkle" => {
                fields(rest, MERKLE)?;
            }
            _ => {
                fields(rest, &[])?;
            }
        }
    }
    let want = if refused {
        "result refused"
    } else {
        "result accepted"
    };
    if it.next() != Some(want) || it.next() != Some("end") || it.next().is_some() {
        return Err(format!("want `{want}`, then `end`, then nothing"));
    }
    r.accepted = !refused;
    Ok(r)
}

/// VERDICT §3.3: the cases the first side may render `unimplemented`.
fn declared(stage: &str, mode: &str, r: &Read) -> bool {
    let image_mode = matches!(mode, "image" | "nested");
    match stage {
        // U1: every profile.
        "binding" => image_mode,
        // U2: every profile but KRN, and every `manifest-P` but P = 6.
        "manifest" if image_mode => r.profile != Some(6),
        "manifest" => mode != "manifest-6",
        // U3: EXE and LIB, and KRN images whose segments span more than 32 MiB.
        "relocs" => {
            image_mode
                && match r.profile {
                    Some(1 | 2) => true,
                    Some(6) => r.span > PLACEMENT_CAP,
                    _ => false,
                }
        }
        _ => false,
    }
}

// ------------------------------------------------------------------ the tests

#[test]
fn every_input_renders_in_the_grammar_twice_the_same() {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut accepted = 0;
    let all = renders();
    for (name, mode, bytes, text) in &all {
        let r = read(text, mode).unwrap_or_else(|e| panic!("{name} ({mode}): {e}\n{text}"));
        assert_eq!(
            &render(bytes, mode),
            text,
            "{name} ({mode}) rendered twice differs"
        );
        for (stage, result) in &r.results {
            *counts.entry(format!("{stage} {result}")).or_default() += 1;
        }
        accepted += usize::from(r.accepted);
    }
    println!("{} renders, {accepted} accepted", all.len());
    for (k, n) in &counts {
        println!("  {k}: {n}");
    }
}

#[test]
fn unimplemented_appears_only_in_the_declared_cases() {
    let mut seen = BTreeMap::<&str, usize>::new();
    for (name, mode, _, text) in renders() {
        let r = read(&text, &mode).unwrap();
        for (stage, result) in &r.results {
            if result == "unimplemented" {
                assert!(
                    declared(stage, &mode, &r),
                    "{name} ({mode}): `{stage} unimplemented` is in none of U1 to U3\n{text}"
                );
                *seen
                    .entry(match stage.as_str() {
                        "binding" => "U1",
                        "manifest" => "U2",
                        _ => "U3",
                    })
                    .or_default() += 1;
            }
        }
    }
    // Each declared case is reached, so the check above has something to judge.
    for case in ["U1", "U2"] {
        assert!(
            seen.get(case).copied().unwrap_or(0) > 0,
            "{case} never reached: {seen:?}"
        );
    }
}

/// An unknown mode is the single line VERDICT §2 gives.
#[test]
fn an_unknown_mode_is_one_line() {
    for mode in [
        "",
        "Image",
        "image ",
        "manifest",
        "manifest-0",
        "manifest-9",
        "manifest-06",
        "manifest-66",
        "merkle1",
        "sig",
    ] {
        assert_eq!(render(b"anything", mode), "mode unknown\n", "{mode:?}");
    }
}

// ------------------------------------------------------------------ one refusal per stage

/// The accepted KRN images among the committed inputs.
fn accepted_images() -> Vec<(String, Vec<u8>)> {
    inputs()
        .into_iter()
        .filter(|(_, mode, bytes)| {
            *mode == "image"
                && bytes.get(12..14) == Some(&[6, 0][..])
                && render(bytes, "image").ends_with("result accepted\nend\n")
        })
        .map(|(name, _, bytes)| (name, bytes))
        .collect()
}

/// `img`, an accepted unsigned image, with `block` attached as its signature block: placed at
/// the next 8-byte boundary after the last section (C3), the header's offset and size set. The
/// two fields lie outside the content digest (§4.5), so nothing is resealed.
fn with_block(img: &[u8], block: &[u8]) -> Vec<u8> {
    let offset = img.len().next_multiple_of(8);
    let mut t = img.to_vec();
    t.resize(offset, 0);
    t.extend_from_slice(block);
    t[32..40].copy_from_slice(&(offset as u64).to_le_bytes());
    t[40..48].copy_from_slice(&(block.len() as u64).to_le_bytes());
    t
}

/// An OCBOR-1 head: major type `major` with argument `n`, in its shortest form.
fn head(out: &mut Vec<u8>, major: u8, n: u64) {
    let m = major << 5;
    match n {
        0..=23 => out.push(m | n as u8),
        24..=0xFF => out.extend([m | 24, n as u8]),
        0x100..=0xFFFF => {
            out.push(m | 25);
            out.extend((n as u16).to_be_bytes());
        }
        _ => {
            out.push(m | 26);
            out.extend((n as u32).to_be_bytes());
        }
    }
}

fn bytes(out: &mut Vec<u8>, b: &[u8]) {
    head(out, 2, b.len() as u64);
    out.extend_from_slice(b);
}

fn text(out: &mut Vec<u8>, t: &str) {
    head(out, 3, t.len() as u64);
    out.extend_from_slice(t.as_bytes());
}

/// A signature block with one entry in the kernel role (4) and its suite (2), no chain, and a
/// statement naming the KRN profile and `content_digest`, as ONBF §7.1 and the signature
/// encodings S1 to S3 lay it out. Its signatures are filler: neither side verifies one.
fn krn_block(content_digest: &[u8]) -> Vec<u8> {
    let mut e = Vec::new();
    head(&mut e, 5, 7);
    for (key, value) in [(1, 4), (2, 2)] {
        head(&mut e, 0, key);
        head(&mut e, 0, value);
    }
    head(&mut e, 0, 3);
    bytes(&mut e, &[0x11; 32]);
    head(&mut e, 0, 4);
    head(&mut e, 4, 0);
    head(&mut e, 0, 5);
    head(&mut e, 5, 7);
    for (key, value) in [(0, 1), (1, 6)] {
        head(&mut e, 0, key);
        head(&mut e, 0, value);
    }
    head(&mut e, 0, 2);
    bytes(&mut e, content_digest);
    head(&mut e, 0, 3);
    text(&mut e, "origin-test");
    head(&mut e, 0, 4);
    text(&mut e, "1.0.0");
    for (key, value) in [(5, 4), (6, 0)] {
        head(&mut e, 0, key);
        head(&mut e, 0, value);
    }
    head(&mut e, 0, 6);
    bytes(&mut e, &[0x22; 64]);
    head(&mut e, 0, 7);
    bytes(&mut e, &[0x33; 4627]);
    let mut block = b"ONBFSIG1".to_vec();
    block.extend(1u32.to_le_bytes());
    block.extend(1u32.to_le_bytes());
    block.extend((e.len() as u32).to_le_bytes());
    block.extend(e);
    block
}

/// Signed KRN images: each accepted unsigned KRN image with [`krn_block`] attached, since no
/// committed block holds one kernel entry with no chain.
fn signed_images() -> Vec<(String, Vec<u8>)> {
    accepted_images()
        .into_iter()
        .filter(|(_, img)| le64(img, 32) == 0)
        .map(|(name, img)| {
            let block = krn_block(&img[48..112]);
            (format!("{name}, signed"), with_block(&img, &block))
        })
        .collect()
}

fn le64(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// One table entry's fields this file changes: (kind, file_offset, stored_size, mem_offset,
/// mem_size, integrity, merkle_index).
fn entry(img: &[u8], i: usize) -> (u32, usize, usize, u64, u64, u8, u32) {
    let at = 128 + 128 * i;
    (
        u32::from_le_bytes(img[at..at + 4].try_into().unwrap()),
        le64(img, at + 8) as usize,
        le64(img, at + 16) as usize,
        le64(img, at + 32),
        le64(img, at + 40),
        img[at + 49],
        u32::from_le_bytes(img[at + 52..at + 56].try_into().unwrap()),
    )
}

fn sections(img: &[u8]) -> usize {
    u32::from_le_bytes(img[20..24].try_into().unwrap()) as usize
}

/// Recomputes section `i`'s digest (integrity 0, or 1 with no hash blocks) and the content
/// digest, so that only the change a test plants is wrong. Returns false where that cannot be
/// done.
fn reseal(img: &mut [u8], i: usize) -> bool {
    let (_, off, size, _, _, integrity, merkle_index) = entry(img, i);
    let content = img[off..off + size].to_vec();
    let digest = match (integrity, merkle_index) {
        (0, _) => Sha256::digest(&content),
        (1, NO_MERKLE) => onbf_merkle::root(&content).unwrap(),
        _ => return false,
    };
    let at = 128 + 128 * i + 64;
    img[at..at + 32].copy_from_slice(&digest);
    reseal_header(img);
    true
}

fn reseal_header(img: &mut [u8]) {
    let table_end = 128 + 128 * sections(img);
    let digest = sha512(&[&img[0..32], &img[112..128], &img[128..table_end]]);
    img[48..112].copy_from_slice(&digest);
}

/// `stage` is `refused`, every stage before it passed, and every one after is `skipped`.
fn refused_at(img: &[u8], stage: &str) {
    let text = render(img, "image");
    let r = read(&text, "image").unwrap();
    let mut before = true;
    for (s, result) in &r.results {
        if s == stage {
            assert_eq!(result, "refused", "{stage}:\n{text}");
            before = false;
        } else if before {
            assert!(
                !matches!(result.as_str(), "refused" | "skipped"),
                "{s} before {stage}:\n{text}"
            );
        } else {
            assert_eq!(result, "skipped", "{s} after {stage}:\n{text}");
        }
    }
    assert!(!before, "no `{stage}` line");
    assert!(!r.accepted);
}

fn manifest_index(img: &[u8]) -> usize {
    (0..sections(img)).find(|&i| entry(img, i).0 == 1).unwrap()
}

#[test]
fn each_stage_refuses_a_change_planted_for_it() {
    let signed = signed_images();
    for (name, img) in &signed {
        assert!(
            render(img, "image").ends_with("result accepted\nend\n"),
            "{name} is not accepted"
        );
    }
    let mut images = accepted_images();
    images.extend(signed);
    assert!(images.len() >= 8, "only {} accepted images", images.len());
    let mut planted = BTreeMap::<&str, usize>::new();
    for (name, img) in &images {
        // structure: the magic.
        let mut t = img.clone();
        t[1] ^= 0x20;
        refused_at(&t, "structure");
        // digest: one byte of the content digest itself, which nothing else reads.
        let mut t = img.clone();
        t[48] ^= 1;
        refused_at(&t, "digest");
        // sigblock: the block's magic, in a signed image.
        let sig_offset = le64(img, 32) as usize;
        if sig_offset != 0 {
            let mut t = img.clone();
            t[sig_offset] ^= 0x20;
            refused_at(&t, "sigblock");
            *planted.entry("sigblock").or_default() += 1;
        }
        // integrity: one byte of the manifest's content, its digest left as it was.
        let m = manifest_index(img);
        let (_, off, size, ..) = entry(img, m);
        let mut t = img.clone();
        t[off + size - 1] ^= 1;
        refused_at(&t, "integrity");
        // ocbor: the manifest's outer map made indefinite-length, resealed.
        let mut t = img.clone();
        t[off] = 0xBF;
        assert!(reseal(&mut t, m), "{name}");
        refused_at(&t, "ocbor");
        // manifest: `schema` (key 0, the first pair) made 2, resealed.
        let mut t = img.clone();
        assert_eq!(
            t[off + 1..off + 3],
            [0x00, 0x01],
            "{name}: schema is not the first pair"
        );
        t[off + 2] = 0x02;
        assert!(reseal(&mut t, m), "{name}");
        refused_at(&t, "manifest");
        // relocs: the first RELR word moved off its 8-byte alignment, resealed.
        if let Some(r) = (0..sections(img)).find(|&i| entry(img, i).0 == 0x11) {
            let (_, off, ..) = entry(img, r);
            let mut t = img.clone();
            t[off] ^= 0x04;
            if reseal(&mut t, r) {
                refused_at(&t, "relocs");
                *planted.entry("relocs").or_default() += 1;
            }
        }
    }
    println!("planted in {} images: {planted:?}", images.len());
    for stage in ["sigblock", "relocs"] {
        assert!(
            planted.get(stage).copied().unwrap_or(0) > 0,
            "no image to plant {stage} in"
        );
    }
}

/// U3's boundary: a KRN image whose segments span exactly 32 MiB is placed, and one page more
/// is `unimplemented`.
#[test]
fn the_placement_cap_is_case_u3_s_boundary() {
    let images = accepted_images();
    let (name, img) = images
        .iter()
        .find(|(_, img)| render(img, "image").contains("\nrelocs ok "))
        .expect("an accepted image with relocations");
    let last = (0..sections(img))
        .rev()
        .find(|&i| entry(img, i).0 == 0x10)
        .unwrap();
    let (_, _, _, mem_offset, ..) = entry(img, last);
    for (end, want) in [
        (PLACEMENT_CAP, "\nrelocs ok "),
        (PLACEMENT_CAP + 4096, "\nrelocs unimplemented\n"),
    ] {
        let mut t = img.clone();
        let at = 128 + 128 * last + 40;
        t[at..at + 8].copy_from_slice(&(end - mem_offset).to_le_bytes());
        reseal_header(&mut t);
        let text = render(&t, "image");
        assert!(text.contains(want), "{name}, span {end}:\n{text}");
        read(&text, "image").unwrap();
    }
}

// ------------------------------------------------------------------ sweeps

#[test]
fn truncations_and_header_changes_render_without_a_panic() {
    let images = accepted_images();
    let (_, img) = images.iter().min_by_key(|(_, i)| i.len()).unwrap();
    let mut texts = 0;
    for cut in 0..img.len() {
        let text = render(&img[..cut], "image");
        read(&text, "image").unwrap();
        texts += 1;
    }
    let table_end = 128 + 128 * sections(img);
    for at in 0..table_end {
        for value in [0x00, 0xFF, img[at] ^ 0x01, img[at] ^ 0x80] {
            let mut t = img.clone();
            t[at] = value;
            for mode in ["image", "nested"] {
                let text = render(&t, mode);
                let r = read(&text, mode).unwrap();
                for (stage, result) in &r.results {
                    if result == "unimplemented" {
                        assert!(declared(stage, mode, &r), "byte {at} = {value}:\n{text}");
                    }
                }
                texts += 1;
            }
        }
    }
    println!("{texts} renders of one image's truncations and header and table changes");
}

// ------------------------------------------------------------------ Merkle

#[test]
fn merkle_mode_reproduces_onbf_merkle_s_vectors() {
    for v in vectors() {
        let text = render(&merkle_content(v.size), "merkle");
        read(&text, "merkle").unwrap();
        let store = if v.blocks == 0 { "-" } else { v.store.as_str() };
        let want = format!(
            "merkle ok content_size={} levels={} blocks={} root={} store_sha256={store}\n",
            v.size, v.levels, v.blocks, v.root
        );
        assert!(text.contains(&want), "size {}:\n{text}", v.size);
    }
}

#[test]
fn the_merkle_inputs_are_merkle_txt_s() {
    let sizes: Vec<usize> = vectors().iter().map(|v| v.size).collect();
    let (small, large): (Vec<usize>, Vec<usize>) =
        sizes.iter().partition(|&&n| n <= COMMITTED_MERKLE);
    let mut committed: Vec<usize> = std::fs::read_dir(corpus().join("merkle"))
        .unwrap()
        .map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            name.strip_suffix(".bin").unwrap().parse().unwrap()
        })
        .collect();
    committed.sort();
    assert_eq!(committed, small, "rerun write_corpus_index");
    for n in &small {
        let bytes = std::fs::read(corpus().join(format!("merkle/{n}.bin"))).unwrap();
        assert!(bytes == merkle_content(*n), "merkle/{n}.bin is stale");
    }
    let listed = std::fs::read_to_string(corpus().join("merkle-generated")).unwrap();
    let want: String = large.iter().map(|n| format!("{n}\n")).collect();
    assert_eq!(
        listed, want,
        "merkle-generated is stale: rerun write_corpus_index"
    );
}

#[test]
fn the_index_lists_every_corpus_file_with_its_mode() {
    let want: String = corpus_files()
        .iter()
        .map(|(path, mode)| format!("{mode} {path}\n"))
        .collect();
    let found = std::fs::read_to_string(corpus().join("INDEX")).unwrap();
    assert_eq!(found, want, "INDEX is stale: rerun write_corpus_index");
}

/// Writes the corpus's Merkle inputs, `merkle-generated` and INDEX: `cargo test --package
/// onbf-first -- --ignored write_corpus_index`, after the malicious corpus and the written
/// inputs (the module's documentation gives the order).
#[test]
#[ignore = "writes tests/onbf-nversion/corpus; run by hand"]
fn write_corpus_index() {
    let dir = corpus().join("merkle");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    let mut generated = String::new();
    for v in vectors() {
        if v.size <= COMMITTED_MERKLE {
            std::fs::write(dir.join(format!("{}.bin", v.size)), merkle_content(v.size)).unwrap();
        } else {
            generated.push_str(&format!("{}\n", v.size));
        }
    }
    std::fs::write(corpus().join("merkle-generated"), generated).unwrap();
    let index: String = corpus_files()
        .iter()
        .map(|(path, mode)| format!("{mode} {path}\n"))
        .collect();
    std::fs::write(corpus().join("INDEX"), index).unwrap();
}
