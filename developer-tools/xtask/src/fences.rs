//! `cargo xtask check`'s gate on the kernel's writes to the framebuffer (TASKS item 274, W4, and
//! its second review, R274-R2-3 and R274-R2-4; ADR-0021 Amendment 1, the fence rule). The kernel
//! maps the framebuffer write-combining, so what it wrote can wait in its processor's
//! write-combining buffers, unordered with what comes after (Intel SDM 325384-093 Vol. 3A §14.3.1;
//! AMD APM Vol. 2 §7.5.2). Every write is fenced (SFENCE, `cpu::store_fence()`) before the console's
//! lock is released, before a hand-over and before a halt.
//!
//! The rule holds by the types, and the gate holds the code to the types:
//! - The framebuffer's memory has one owner, `origin-frame`'s `display.rs` ([`OWNER`]): the
//!   console's `FramebufferMemory` and the lender's `DisplayMemory`. Neither can write. Each lends
//!   a `Drawing` to a closure, by `&mut`, and drops it when the closure returns. The drawing
//!   borrows what its writer holds (the console's lock, or the lender's pin), and its drop
//!   executes SFENCE. So no `break`, `?`, early `return` or branch leaves a write unfenced, and the
//!   drawing ends before what it borrowed is let go. One drawing spans one of the console's
//!   sections, so a section has one fence, never one a pixel (ledger row CL14).
//! - Only the owner's `lend` owns a drawing. No code elsewhere has one by value, so none can
//!   `mem::forget` it, put it in a `ManuallyDrop`, leak it in a box, or hand it to a generic
//!   function that does any of these (the Founder session's third condition of 2026-12-06).
//! - A halt or a panic runs no drop (the kernel aborts on a panic). The paths that halt after a
//!   report fence themselves: [`HALTS`] and [`ENDS`] list them.
//!
//! What it checks, in every file of every package that depends on `origin-frame` ([`CRATES`]: the
//! kernel's and one test's), test code and integration tests included, and in each file outside
//! `framekernel/` that a `#[path]` pulls in:
//! 1. [`GUARDED`], the names that reach the framebuffer's memory, appear only in [`FILES`].
//! 2. None is renamed by `use … as` or stands behind a `type` alias, in any file.
//! 3. No `macro_rules!` body names one, and no `static` or `const` does but [`STATICS`]'s, each
//!    private to its file.
//! 4. No `include!` or `#[path]` reaches outside `framekernel/` but [`OUTSIDE`]'s, each with its
//!    reason.
//! 5. The drop of `Drawing` is the fence and nothing else: no `#[cfg]`, no macro around it, no way
//!    past it.
//! 6. In [`OWNER`], only `Drawing`'s own methods write, no function hands out a region, and no
//!    region field is public. Only `lend` owns a drawing: every other `Drawing` there is behind
//!    `&mut`, in its own definition or in an `impl` header; its constructor `over` is private and
//!    called only in `lend`; and no method of `Drawing` returns `Self`.
//! 7. Each of [`HALTS`] fences at the top level of a halt's block, before the halt; each of
//!    [`ENDS`] ends with a fence. A fence counts only as a statement of its own, of a path and the
//!    call: not under a `#[cfg]`, nor in `debug_assert!` or any other macro.
//! 8. No function in [`FILES`] makes a drawing and halts: the halt would run no drop.
//! 9. Nothing in [`FILES`] names `mem::forget`, `ManuallyDrop`, `MaybeUninit`, or a `leak` or
//!    `into_raw` call, any of which would keep a drop from running: the rule of 6 already leaves
//!    them no drawing to act on, and this keeps the writers clear of them.
//! 10. No copy of a drawing: no `derive` or `impl` in [`FILES`] gives `Drawing` `Clone`, `Copy` or
//!     `Default` (so neither a copy nor `mem::take` can make an owned one), and a file of them that
//!     has a drawing names no `ptr::read`, `ptr::copy`, `read_volatile`, `read_unaligned`,
//!     `transmute`, `transmute_copy`, `copy_nonoverlapping` or raw `.read()`, which could copy one
//!     out from behind its `&mut` to outlive the fence. `vm.rs`, which reads bytes of its own,
//!     has none.
//!
//! It reads tokens (`lex`), so a name in a comment or a string does not count. What it cannot see:
//! - the display's holder, a program, which the kernel cannot hold to a rule: the take-back's fence
//!   on every processor covers it (W1, `tlb::fence_everywhere`);
//! - a drawing kept alive across a call to a function that halts: the halts after a report fence
//!   for that reason ([`HALTS`], [`ENDS`]);
//! - the statics `onbf-pack` writes for the build, which [`OUTSIDE`] names, and a macro that builds
//!   a guarded name out of pieces;
//! - unsafe code that maps the framebuffer again: only the unsafe gate's files may hold it;
//! - a function elsewhere that copies a value out from behind a `&mut` with `unsafe` code of its
//!   own, unsound for any type it is given: only the unsafe gate's files may hold such code.

use std::path::Path;

use crate::lex::{self, Kind, Token};
use crate::per_cpu::{in_ranges, test_ranges};
use crate::{Result, repo_root};

/// The files that may name the framebuffer's memory: its owner, the file that makes its regions,
/// and the files that draw on it.
pub(crate) const FILES: &[&str] = &[
    "framekernel/frame/src/display.rs",
    "framekernel/frame/src/vm.rs",
    "framekernel/src/alpha.rs",
    "framekernel/src/console.rs",
    "framekernel/src/display.rs",
];

/// The owner of the framebuffer's memory: it defines `Drawing` and its drop.
const OWNER: &str = "framekernel/frame/src/display.rs";

/// The names that reach the framebuffer's memory: the console's type, the drawing, the method that
/// makes one, the console's and the alpha's `drawn_on`, and the functions that make the regions.
/// `DisplayMemory` is not one: it is lent, and it writes only through `drawing_while`.
const GUARDED: &[&str] = &[
    "FramebufferMemory",
    "Drawing",
    "drawing_while",
    "drawn_on",
    "framebuffer_region",
    "display_region",
];

/// The statics that may hold the framebuffer's memory: file and name. Each is private to its file.
const STATICS: &[(&str, &str)] = &[
    ("framekernel/src/alpha.rs", "PAGE"),
    ("framekernel/src/console.rs", "SCREEN"),
];

/// The packages that depend on `origin-frame`, and so could name its types, and their directories:
/// each is read whole. The gate fails if `Cargo.lock` names another, or one of these no longer
/// depends on it. It reads the lock file, not every manifest, so it opens no other crate.
const CRATES: &[(&str, &str)] = &[
    ("framekernel", "framekernel"),
    (
        "origin-test-reserved-memory",
        "tests/emulator/reserved-memory",
    ),
];

/// The `include!`s and `#[path]`s that reach outside `framekernel/`: the file, what it names (the
/// path as written, or the environment variable whose directory it reads), and why. A `#[path]`'s
/// file is read too.
const OUTSIDE: &[(&str, &str, &str)] = &[
    (
        "framekernel/src/aml_proof/tests.rs",
        "../../../firmware/acpi/aml/src/tests/encode.rs",
        "origin-aml's test encoder, in the host tests only (`aml_proof.rs` declares `tests` under `#[cfg(test)]`)",
    ),
    (
        "framekernel/src/blockcache.rs",
        "../../developer-tools/xtask/src/disk.rs",
        "the boot test's disk image, in the host tests only (`#[cfg(test)]`)",
    ),
    (
        "framekernel/src/core_image.rs",
        "ORIGIN_CARRIED_PROGRAMS",
        "the description `onbf-pack corelib` writes for the build: origin.core's segments and bytes",
    ),
    (
        "framekernel/src/program.rs",
        "ORIGIN_CARRIED_PROGRAMS",
        "the descriptions `onbf-pack carried` writes for the build: each carried program's segments and bytes",
    ),
];

/// The halts after a report: each fences before it halts, since a panic or an exception that broke
/// into a drawing ran no drop. File, function, and whose halt it is.
pub(crate) const HALTS: &[(&str, &str, &str)] = &[
    (
        "framekernel/src/kernel.rs",
        "panic",
        "the panic's, after its report",
    ),
    (
        "framekernel/src/last_report.rs",
        "begin",
        "a report's that another processor's comes before, or that failed",
    ),
    (
        "framekernel/frame/src/stop.rs",
        "online",
        "a processor's that comes online during a stop",
    ),
    (
        "framekernel/frame/src/stop.rs",
        "claim",
        "a processor's whose claim to report was lost",
    ),
    (
        "framekernel/frame/src/stop.rs",
        "unstopped",
        "a processor's that the stop reached in a section it may not be stopped in",
    ),
    (
        "framekernel/frame/src/stop.rs",
        "taken",
        "a processor's that the stop's NMI took",
    ),
];

/// The reports after which the framework halts, in `dispatch`: each ends with a fence. File,
/// function, and whose halt follows it.
pub(crate) const ENDS: &[(&str, &str, &str)] = &[(
    "framekernel/src/console.rs",
    "report_exception",
    "an exception's that the kernel cannot recover from",
)];

/// Runs the gate on the checkout.
pub(crate) fn gate() -> Result {
    let root = repo_root();
    let mut problems = Vec::new();
    let mut paths = Vec::new();
    rust_files(&root.join("framekernel"), &mut paths)?;
    let lock = std::fs::read_to_string(root.join("Cargo.lock"))
        .map_err(|e| format!("reading Cargo.lock: {e}"))?;
    let dependents = dependents(&lock);
    for name in &dependents {
        if !CRATES.iter().any(|&(package, _)| package == name) {
            problems.push(format!(
                "Cargo.lock: the package {name} depends on origin-frame and is not in CRATES: list it with its directory, so the gate reads it"
            ));
        }
    }
    for &(package, dir) in CRATES {
        if !dependents.iter().any(|name| name == package) {
            problems.push(format!(
                "developer-tools/xtask/src/fences.rs: {package} is in CRATES and does not depend on origin-frame: take it off the list"
            ));
        }
        rust_files(&root.join(dir), &mut paths)?;
    }
    paths.sort();
    paths.dedup();
    let mut sources = Vec::new();
    for path in paths {
        sources.push(read(&root, &path)?);
    }
    // The files a `#[path]` pulls in from outside, as far as they are in the checkout.
    let mut outside = Vec::new();
    for (rel, src) in &sources {
        for (target, _) in reaches(src) {
            if let Some(file) = resolve(rel, &target).filter(|f| !f.starts_with("framekernel/"))
                && root.join(&file).is_file()
                && !outside.contains(&file)
            {
                outside.push(file);
            }
        }
    }
    let pulled = outside.len();
    for file in outside {
        sources.push(read(&root, &root.join(file))?);
    }
    for rel in FILES {
        if !sources.iter().any(|(r, _)| r == rel) {
            problems.push(format!(
                "the fence gate: {rel} is in FILES and is not in the checkout"
            ));
        }
    }
    let files = sources.len();
    let (found, drawings) = check(&sources);
    problems.extend(found);
    if problems.is_empty() {
        println!(
            "xtask: fence gate: of {files} files ({pulled} pulled in from outside framekernel/), only the {} that may name the framebuffer's memory, which {drawings} functions draw on through a drawing whose drop fences; and the {} halts after a report fence first (TASKS item 274, W4, R274-R2-3 and R274-R2-4)",
            FILES.len(),
            HALTS.len() + ENDS.len()
        );
        return Ok(());
    }
    Err(format!(
        "the fence gate (TASKS item 274, W4; developer-tools/xtask/src/fences.rs):\n  {}",
        problems.join("\n  ")
    ))
}

/// The repository-relative path of `path`, and its text.
fn read(root: &Path, path: &Path) -> Result<(String, String)> {
    let rel = path
        .strip_prefix(root)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .to_string_lossy()
        .replace('\\', "/");
    let text = std::fs::read_to_string(path).map_err(|e| format!("reading {rel}: {e}"))?;
    Ok((rel, text))
}

/// Every `.rs` file under `dir`, but those under a `target` directory: tests, integration tests and
/// benches included.
fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("reading {}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|e| format!("reading {}: {e}", dir.display()))?
            .path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                rust_files(&path, out)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// The packages that `lock`, a `Cargo.lock`, says depend on `origin-frame`.
fn dependents(lock: &str) -> Vec<String> {
    lock.split("[[package]]")
        .filter(|block| {
            block
                .lines()
                .any(|l| l.trim_start().starts_with("\"origin-frame"))
        })
        .filter_map(|block| {
            let line = block.lines().find(|l| l.starts_with("name = "))?;
            Some(
                line.trim_start_matches("name = ")
                    .trim_matches('"')
                    .to_string(),
            )
        })
        .collect()
}

/// Every problem in `sources` (repository-relative path, text), and how many functions make a
/// drawing.
pub(crate) fn check(sources: &[(String, String)]) -> (Vec<String>, usize) {
    let mut problems = Vec::new();
    let mut drawings = 0;
    for (rel, src) in sources {
        let tokens = lex::tokens(src);
        let line = |i: usize| lex::line_of(src, tokens[i].start);
        let may = FILES.contains(&rel.as_str());
        // 1. The guarded names, only in FILES.
        if !may {
            for (i, t) in tokens.iter().enumerate() {
                if let Some(name) = guarded(t) {
                    problems.push(format!(
                        "{rel}:{}: names `{name}` outside the files that may (FILES): the framebuffer's memory is reached only there, through a drawing that fences",
                        line(i)
                    ));
                }
            }
        }
        // 2. No rename, no alias.
        for (i, t) in tokens.iter().enumerate() {
            if t.is_ident("as")
                && i > 0
                && let Some(name) = guarded(&tokens[i - 1])
                && in_use(&tokens, i)
            {
                problems.push(format!(
                    "{rel}:{}: renames `{name}` with `use … as`: a guarded name keeps its own",
                    line(i)
                ));
            }
            if t.is_ident("type")
                && tokens.get(i + 1).is_some_and(|n| n.kind == Kind::Ident)
                && let Some(name) = statement(&tokens, i).iter().find_map(guarded)
            {
                problems.push(format!(
                    "{rel}:{}: a `type` alias names `{name}`: a guarded name keeps its own",
                    line(i)
                ));
            }
        }
        // 3. No macro body, and no static or const but those listed, names one.
        for (i, t) in tokens.iter().enumerate() {
            if t.is_ident("macro_rules")
                && tokens.get(i + 1).is_some_and(|n| n.is_punct('!'))
                && let Some(open) =
                    (i + 2..tokens.len()).find(|&j| lex::bracket(&tokens[j]) == Some(1))
                && let Some(close) = lex::closing(&tokens, open)
                && let Some(name) = tokens[open..close].iter().find_map(guarded)
            {
                problems.push(format!(
                    "{rel}:{}: a `macro_rules!` body names `{name}`: a macro would carry it where the gate does not look",
                    line(i)
                ));
            }
            if (t.is_ident("static") || t.is_ident("const"))
                && let Some(item) = item_name(&tokens, i)
                && let Some(name) = statement(&tokens, i).iter().find_map(guarded)
            {
                let listed = t.is_ident("static") && STATICS.contains(&(rel.as_str(), item));
                if !listed || public(&tokens, i) {
                    problems.push(format!(
                        "{rel}:{}: the {} `{item}` names `{name}`: only STATICS may hold the framebuffer's memory, each private to its file",
                        line(i),
                        t.text
                    ));
                }
            }
        }
        // 4. What reaches outside framekernel/.
        for (target, i) in reaches(src) {
            let inside = resolve(rel, &target).is_some_and(|f| f.starts_with("framekernel/"));
            if !inside && rel.starts_with("framekernel/") && !allowed_outside(rel, &target) {
                problems.push(format!(
                    "{rel}:{}: pulls in `{target}`, outside framekernel/, and it is not in OUTSIDE: the gate does not read it",
                    lex::line_of(src, i)
                ));
            }
        }
        let tests = test_ranges(&tokens);
        let functions = functions(&tokens, src, &tests);
        if rel == OWNER {
            problems.extend(owner(rel, src, &tokens));
        }
        // 7. The halts after a report.
        for &(file, function, _) in HALTS.iter().filter(|h| h.0 == rel) {
            let mut halts = 0;
            for &(_, _, (open, close)) in functions.iter().filter(|f| f.0 == function) {
                for at in (open + 1..close).filter(|&i| called(&tokens, i, "halt")) {
                    halts += 1;
                    if !fenced_before(&tokens, at) {
                        problems.push(format!(
                            "{file}:{}: `{function}` halts with no fence before it in its block: a fence of its own, not under `#[cfg]` or in a macro (HALTS)",
                            line(at)
                        ));
                    }
                }
            }
            if halts == 0 {
                problems.push(format!(
                    "developer-tools/xtask/src/fences.rs: `{function}` in {file} is in HALTS, and no function of that name there halts: take it off the list"
                ));
            }
        }
        for &(file, function, _) in ENDS.iter().filter(|h| h.0 == rel) {
            let bodies: Vec<_> = functions.iter().filter(|f| f.0 == function).collect();
            if bodies.is_empty() {
                problems.push(format!(
                    "developer-tools/xtask/src/fences.rs: `{function}` in {file} is in ENDS, and is not there: take it off the list"
                ));
            }
            for &&(_, at, (open, close)) in &bodies {
                if !(close > open + 1 && fence_statement(&tokens, open, close - 1)) {
                    problems.push(format!(
                        "{file}:{at}: `{function}` does not end with a fence of its own, not under `#[cfg]` or in a macro, and the framework halts after it (ENDS)"
                    ));
                }
            }
        }
        if !may {
            continue;
        }
        // 8. A drawing and a halt in one function.
        for &(name, at, (open, close)) in &functions {
            let draws = (open + 1..close)
                .any(|i| called(&tokens, i, "drawing_while") || called(&tokens, i, "drawn_on"));
            if !draws {
                continue;
            }
            drawings += 1;
            if let Some(h) = (open + 1..close).find(|&i| called(&tokens, i, "halt")) {
                problems.push(format!(
                    "{rel}:{at}: `{name}` makes a drawing and halts (line {}): a halt runs no drop, so nothing would fence it",
                    line(h)
                ));
            }
        }
        // 9. Nothing that keeps a drop from running.
        for (i, t) in tokens.iter().enumerate() {
            let forget = t.is_ident("forget")
                && i >= 3
                && tokens[i - 1].is_punct(':')
                && tokens[i - 2].is_punct(':')
                && tokens[i - 3].is_ident("mem");
            let leak = (t.is_ident("leak") || t.is_ident("into_raw"))
                && i >= 1
                && (tokens[i - 1].is_punct(':') || tokens[i - 1].is_punct('.'))
                && tokens.get(i + 1).is_some_and(|n| n.is_punct('('));
            let named = if forget {
                Some("mem::forget")
            } else if leak {
                Some(t.text)
            } else {
                ["ManuallyDrop", "MaybeUninit"]
                    .into_iter()
                    .find(|&n| t.is_ident(n))
            };
            if let Some(named) = named {
                problems.push(format!(
                    "{rel}:{}: `{named}` would keep a drawing's drop, its fence, from running",
                    line(i)
                ));
            }
        }
        // 10. No copy of a drawing: nothing gives `Drawing` `Clone`, `Copy` or `Default`, and a file
        // that has a drawing reads none out from behind its `&mut`.
        let has = tokens.iter().any(|t| {
            t.is_ident("Drawing") || t.is_ident("drawing_while") || t.is_ident("drawn_on")
        });
        for (i, t) in tokens.iter().enumerate() {
            if t.is_ident("impl") || t.is_ident("derive") {
                let end = (i..tokens.len())
                    .find(|&j| {
                        tokens[j].is_punct('{')
                            || tokens[j].is_punct(';')
                            || (t.is_ident("derive") && tokens[j].is_punct(']'))
                    })
                    .unwrap_or(tokens.len());
                let mut span = &tokens[i..end];
                if t.is_ident("derive") {
                    // The item the attribute is on: up to its name.
                    let item = (end..tokens.len())
                        .find(|&j| tokens[j].is_ident("struct") || tokens[j].is_ident("enum"))
                        .map_or(end, |j| (j + 2).min(tokens.len()));
                    span = &tokens[i..item];
                }
                let copies = ["Clone", "Copy", "Default"]
                    .into_iter()
                    .find(|&n| span.iter().any(|q| q.is_ident(n)));
                if let Some(copies) = copies
                    && span.iter().any(|q| q.is_ident("Drawing"))
                {
                    problems.push(format!(
                        "{rel}:{}: `Drawing` with `{copies}`: a copy, or one made from nothing, would be a drawing owned outside `lend`",
                        line(i)
                    ));
                }
            }
            if !has {
                continue;
            }
            let after_ptr = i >= 3 && tokens[i - 1].is_punct(':') && tokens[i - 3].is_ident("ptr");
            let reads = [
                "read_volatile",
                "read_unaligned",
                "transmute",
                "transmute_copy",
                "copy_nonoverlapping",
            ]
            .into_iter()
            .find(|&n| t.is_ident(n))
            .or_else(|| ((t.is_ident("read") || t.is_ident("copy")) && after_ptr).then_some(t.text))
            .or_else(|| {
                let bare = t.is_ident("read")
                    && i >= 1
                    && tokens[i - 1].is_punct('.')
                    && tokens.get(i + 1).is_some_and(|n| n.is_punct('('))
                    && tokens.get(i + 2).is_some_and(|n| n.is_punct(')'));
                bare.then_some(".read()")
            });
            if let Some(reads) = reads {
                problems.push(format!(
                    "{rel}:{}: `{reads}` in a file that has a drawing: a copy read out from behind its `&mut` would outlive the fence",
                    line(i)
                ));
            }
        }
    }
    for &(file, function, _) in HALTS.iter().chain(ENDS) {
        if !sources.iter().any(|(rel, _)| rel == file) {
            problems.push(format!(
                "developer-tools/xtask/src/fences.rs: `{function}` is listed in {file}, which is not in the checkout"
            ));
        }
    }
    (problems, drawings)
}

/// The checks of the owner's file, `rel` (5 and 6).
fn owner(rel: &str, src: &str, tokens: &[Token<'_>]) -> Vec<String> {
    let mut problems = Vec::new();
    let line = |i: usize| lex::line_of(src, tokens[i].start);
    // The blocks of `impl … Drawing …` (not `Drop`), where the region may be written.
    let mut own = Vec::new();
    let mut drops = Vec::new();
    let mut headers = Vec::new();
    for i in (0..tokens.len()).filter(|&i| tokens[i].is_ident("impl")) {
        let Some(open) = (i..tokens.len()).find(|&j| tokens[j].is_punct('{')) else {
            continue;
        };
        let Some(close) = lex::closing(tokens, open) else {
            continue;
        };
        let header = &tokens[i..open];
        if !header.iter().any(|t| t.is_ident("Drawing")) {
            continue;
        }
        headers.push((i, open));
        if header.iter().any(|t| t.is_ident("Drop")) {
            drops.push((open, close));
        } else {
            own.push((open, close));
        }
    }
    // 5. The drop is the fence and nothing else.
    if drops.len() != 1 {
        problems.push(format!(
            "{rel}: {} `impl Drop for Drawing` where there must be one, whose drop is the fence",
            drops.len()
        ));
    }
    for &(open, close) in &drops {
        let body = (open..close)
            .find(|&j| tokens[j].is_ident("drop"))
            .and_then(|f| {
                let b = (f..close).find(|&j| tokens[j].is_punct('{'))?;
                Some((b, lex::closing(tokens, b)?))
            });
        let fences = body.is_some_and(|(b, e)| {
            e > b + 1
                && fence_statement(tokens, b, e - 1)
                && statement_start(tokens, b, e - 1) == b + 1
        });
        if !fences {
            problems.push(format!(
                "{rel}:{}: the drop of `Drawing` must be the fence and nothing else: `crate::cpu::store_fence();`, not under `#[cfg]`, in a macro or after a way out",
                line(open)
            ));
        }
    }
    // 6. Only the drawing writes; no region leaves, and none is public.
    for i in 1..tokens.len() {
        let t = &tokens[i];
        let write = t.kind == Kind::Ident
            && t.text.starts_with("write")
            && tokens[i - 1].is_punct('.')
            && tokens.get(i + 1).is_some_and(|n| n.is_punct('('));
        if write && !own.iter().any(|&(a, b)| a < i && i < b) {
            problems.push(format!(
                "{rel}:{}: `{}` outside `Drawing`'s own methods: only a drawing writes the framebuffer, so its drop fences what it wrote",
                line(i),
                t.text
            ));
        }
        if t.is_ident("fn") && !own.iter().any(|&(a, b)| a < i && i < b) {
            let end = (i..tokens.len())
                .find(|&j| tokens[j].is_punct('{') || tokens[j].is_punct(';'))
                .unwrap_or(tokens.len());
            let arrow = (i..end).find(|&j| {
                tokens[j].is_punct('-') && tokens.get(j + 1).is_some_and(|n| n.is_punct('>'))
            });
            if arrow.is_some_and(|a| tokens[a..end].iter().any(|t| t.is_ident("MmioRegion"))) {
                problems.push(format!(
                    "{rel}:{}: a function here hands out an `MmioRegion`: the framebuffer's region stays inside its owner",
                    line(i)
                ));
            }
        }
        if t.is_ident("region") && tokens.get(i + 1).is_some_and(|n| n.is_punct(':')) {
            let public = tokens[i - 1].is_ident("pub")
                || (tokens[i - 1].is_punct(')')
                    && (0..i - 1)
                        .rev()
                        .find(|&j| tokens[j].is_punct('('))
                        .is_some_and(|j| j > 0 && tokens[j - 1].is_ident("pub")));
            if public {
                problems.push(format!(
                    "{rel}:{}: a public `region` field: the framebuffer's region stays inside its owner",
                    line(i)
                ));
            }
        }
    }
    problems.extend(only_lend_owns(rel, src, tokens, &own, &headers));
    problems
}

/// The rest of 6: only `lend` owns a drawing, so no code can forget one or keep its drop from
/// running, by any name or through any generic function: none has one to give.
fn only_lend_owns(
    rel: &str,
    src: &str,
    tokens: &[Token<'_>],
    own: &[(usize, usize)],
    headers: &[(usize, usize)],
) -> Vec<String> {
    let mut problems = Vec::new();
    let line = |i: usize| lex::line_of(src, tokens[i].start);
    let within = |ranges: &[(usize, usize)], i: usize| ranges.iter().any(|&(a, b)| a < i && i < b);
    let lend: Vec<_> = functions(tokens, src, &[])
        .into_iter()
        .filter(|f| f.0 == "lend")
        .map(|f| f.2)
        .collect();
    if lend.len() != 1 {
        problems.push(format!(
            "{rel}: {} `fn lend` where there must be one, the one place a drawing is owned",
            lend.len()
        ));
    }
    for i in 1..tokens.len() {
        let t = &tokens[i];
        if t.is_ident("Drawing") {
            let made = within(&lend, i)
                && tokens.get(i + 1).is_some_and(|n| n.is_punct(':'))
                && tokens.get(i + 3).is_some_and(|n| n.is_ident("over"));
            let allowed = tokens[i - 1].is_ident("mut")
                || tokens[i - 1].is_ident("struct")
                || within(headers, i)
                || made;
            if !allowed {
                problems.push(format!(
                    "{rel}:{}: a `Drawing` by value outside `lend`: only `lend` owns a drawing, and lends it by `&mut`, so nothing can forget it or keep its drop from running",
                    line(i)
                ));
            }
        }
        if t.is_ident("over") && tokens[i - 1].is_punct(':') && !within(&lend, i) {
            problems.push(format!(
                "{rel}:{}: `over` called outside `lend`: only `lend` makes a drawing",
                line(i)
            ));
        }
        if t.is_ident("fn") && within(own, i) {
            let name = tokens.get(i + 1).map_or("", |n| n.text);
            let mut public = false;
            let mut j = i;
            while j > 0 {
                j -= 1;
                let q = &tokens[j];
                if q.is_ident("pub") {
                    public = true;
                } else if !(q.is_ident("const")
                    || q.is_ident("crate")
                    || q.is_ident("super")
                    || q.is_ident("in")
                    || q.is_punct('(')
                    || q.is_punct(')'))
                {
                    break;
                }
            }
            let end = (i..tokens.len())
                .find(|&j| tokens[j].is_punct('{') || tokens[j].is_punct(';'))
                .unwrap_or(tokens.len());
            let returns_one = tokens[i..end]
                .windows(2)
                .any(|w| w[0].is_punct('-') && w[1].is_punct('>'))
                && tokens[i..end]
                    .iter()
                    .any(|q| q.is_ident("Self") || q.is_ident("Drawing"));
            if name == "over" && public {
                problems.push(format!(
                    "{rel}:{}: `over` is public: only `lend` makes a drawing",
                    line(i)
                ));
            } else if name != "over" && returns_one {
                problems.push(format!(
                    "{rel}:{}: `{name}` returns a drawing: only `lend` owns one",
                    line(i)
                ));
            }
        }
    }
    problems
}

/// The guarded name that `t` is, if it is one: an identifier (raw or not) in [`GUARDED`].
fn guarded<'a>(t: &Token<'a>) -> Option<&'a str> {
    (matches!(t.kind, Kind::Ident | Kind::RawIdent) && GUARDED.contains(&t.text)).then_some(t.text)
}

/// Whether token `i` lies in a `use` declaration: the statement it is in begins with `use`, or
/// `pub … use`.
fn in_use(tokens: &[Token<'_>], i: usize) -> bool {
    let mut depth = 0i32;
    for j in (0..i).rev() {
        let t = &tokens[j];
        match lex::bracket(t) {
            Some(1) if depth == 0 => {
                // A `{` that opens a `use` group, or a block.
                if t.is_punct('{') && j > 0 && tokens[j - 1].is_punct(':') {
                    continue;
                }
                return false;
            }
            Some(1) => depth -= 1,
            Some(_) => depth += 1,
            None => {}
        }
        if depth == 0 && t.is_punct(';') {
            return false;
        }
        if depth == 0 && t.is_ident("use") {
            return true;
        }
    }
    false
}

/// The tokens of the item or statement that starts at `i`, up to its `;` at the same depth.
fn statement<'a, 'b>(tokens: &'b [Token<'a>], i: usize) -> &'b [Token<'a>] {
    let mut depth = 0i32;
    let mut end = i;
    while let Some(t) = tokens.get(end) {
        if depth == 0 && t.is_punct(';') {
            break;
        }
        depth += lex::bracket(t).unwrap_or(0);
        if depth < 0 {
            break;
        }
        end += 1;
    }
    &tokens[i..end]
}

/// The name of the `static` or `const` item at `i` (`static [mut] NAME:`), or `None` if it is
/// none (a `const fn`, a `const { … }` block, a `*const T`).
fn item_name<'a>(tokens: &[Token<'a>], i: usize) -> Option<&'a str> {
    let mut j = i + 1;
    if tokens.get(j).is_some_and(|t| t.is_ident("mut")) {
        j += 1;
    }
    let name = tokens.get(j).filter(|t| t.kind == Kind::Ident)?;
    tokens
        .get(j + 1)
        .is_some_and(|t| t.is_punct(':'))
        .then_some(name.text)
}

/// Whether the item whose keyword is at `i` is public in any way (`pub`, `pub(crate)`, …).
fn public(tokens: &[Token<'_>], i: usize) -> bool {
    let Some(before) = i.checked_sub(1).map(|j| &tokens[j]) else {
        return false;
    };
    if before.is_ident("pub") {
        return true;
    }
    before.is_punct(')')
        && (0..i - 1)
            .rev()
            .find(|&j| tokens[j].is_punct('('))
            .is_some_and(|j| j > 0 && tokens[j - 1].is_ident("pub"))
}

/// What `src` pulls in by `#[path = "…"]` or `include!`: the path as written, or the environment
/// variable an `include!` reads its directory from, and where (in bytes). An `include!` that names
/// neither has an empty target, which nothing allows.
fn reaches(src: &str) -> Vec<(String, usize)> {
    let tokens = lex::tokens(src);
    let mut out = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        let path_attr = t.is_ident("path")
            && i >= 2
            && tokens[i - 1].is_punct('[')
            && tokens[i - 2].is_punct('#')
            && tokens.get(i + 1).is_some_and(|n| n.is_punct('='));
        if path_attr
            && let Some(lit) = tokens
                .get(i + 2)
                .filter(|n| matches!(n.kind, Kind::Str { .. }))
        {
            out.push((lit.text.to_string(), t.start));
        }
        let include = t.is_ident("include")
            && tokens.get(i + 1).is_some_and(|n| n.is_punct('!'))
            && tokens.get(i + 2).is_some_and(|n| n.is_punct('('));
        if !include {
            continue;
        }
        let Some(close) = lex::closing(&tokens, i + 2) else {
            continue;
        };
        let args = &tokens[i + 3..close];
        let target = match args {
            [lit] if matches!(lit.kind, Kind::Str { .. }) => lit.text.to_string(),
            _ => args
                .windows(4)
                .find(|w| {
                    w[0].is_ident("env")
                        && w[1].is_punct('!')
                        && w[2].is_punct('(')
                        && matches!(w[3].kind, Kind::Str { .. })
                })
                .map(|w| w[3].text.to_string())
                .unwrap_or_default(),
        };
        out.push((target, t.start));
    }
    out
}

/// Whether [`OUTSIDE`] allows `rel` to pull in `target`.
fn allowed_outside(rel: &str, target: &str) -> bool {
    !target.is_empty()
        && OUTSIDE
            .iter()
            .any(|&(file, named, _)| file == rel && named == target)
}

/// The repository-relative file that `target`, written in `rel`, names, as `#[path]` and `include!`
/// read it (from `rel`'s directory), or `None` if it leaves the repository or is an environment
/// variable's.
fn resolve(rel: &str, target: &str) -> Option<String> {
    if !target.contains('/') && !target.ends_with(".rs") {
        return None;
    }
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Each `fn` item of `src` outside test code with a body: its name, its line, and its body's
/// token range `[open, close]`.
fn functions<'a>(
    tokens: &[Token<'a>],
    src: &str,
    tests: &[(usize, usize)],
) -> Vec<(&'a str, usize, (usize, usize))> {
    let mut out = Vec::new();
    for i in 0..tokens.len() {
        if !tokens[i].is_ident("fn") || in_ranges(tests, i) {
            continue;
        }
        let Some(name) = tokens.get(i + 1).filter(|t| t.kind == Kind::Ident) else {
            continue;
        };
        let mut j = i + 2;
        let mut depth = 0i32;
        while let Some(t) = tokens.get(j) {
            if depth == 0 && (t.is_punct('{') || t.is_punct(';')) {
                break;
            }
            depth += lex::bracket(t).unwrap_or(0);
            j += 1;
        }
        if !tokens.get(j).is_some_and(|t| t.is_punct('{')) {
            continue;
        }
        let Some(close) = lex::closing(tokens, j) else {
            continue;
        };
        out.push((name.text, lex::line_of(src, tokens[i].start), (j, close)));
    }
    out
}

/// Whether token `i` calls `name`: `name(`, bare or after a path or a `.`, and not its own `fn`.
fn called(tokens: &[Token<'_>], i: usize, name: &str) -> bool {
    tokens[i].is_ident(name)
        && tokens.get(i + 1).is_some_and(|n| n.is_punct('('))
        && !(i > 0 && tokens[i - 1].is_ident("fn"))
}

/// Where the statement that holds token `at` starts, in the block opened at `open`: after the last
/// `;`, `{` or `}` at the block's top level before it.
fn statement_start(tokens: &[Token<'_>], open: usize, at: usize) -> usize {
    let mut depth = 0i32;
    for j in (open + 1..at).rev() {
        let t = &tokens[j];
        match lex::bracket(t) {
            Some(-1) => {
                if depth == 0 && t.is_punct('}') {
                    return j + 1;
                }
                depth += 1;
            }
            Some(_) => depth -= 1,
            None if depth == 0 && t.is_punct(';') => return j + 1,
            None => {}
        }
    }
    open + 1
}

/// Whether the statement that ends at the `;` at `semi`, in the block opened at `open`, is a fence
/// of its own: a path (`crate::cpu::`) and `store_fence();`, at the block's top level, with nothing
/// before it, no `#[cfg]` and no macro.
fn fence_statement(tokens: &[Token<'_>], open: usize, semi: usize) -> bool {
    if !tokens[semi].is_punct(';') || semi < open + 4 {
        return false;
    }
    let start = statement_start(tokens, open, semi);
    let call = &tokens[semi - 3..semi];
    let named = call[0].is_ident("store_fence") && call[1].is_punct('(') && call[2].is_punct(')');
    let path = tokens[start..semi - 3].chunks(3).all(
        |c| matches!(c, [n, a, b] if n.kind == Kind::Ident && a.is_punct(':') && b.is_punct(':')),
    );
    named && start <= semi - 3 && (semi - 3 - start).is_multiple_of(3) && path
}

/// Whether the halt called at `at` has a fence of its own before it, at the top level of the block
/// it is in: [`fence_statement`].
fn fenced_before(tokens: &[Token<'_>], at: usize) -> bool {
    // The block the halt is in: the nearest bracket open around it, which must be a brace.
    let mut depth = 0i32;
    let mut open = None;
    for j in (0..at).rev() {
        match lex::bracket(&tokens[j]) {
            Some(-1) => depth += 1,
            Some(_) if depth == 0 => {
                open = Some(j);
                break;
            }
            Some(_) => depth -= 1,
            None => {}
        }
    }
    let Some(open) = open.filter(|&o| tokens[o].is_punct('{')) else {
        return false;
    };
    let start = statement_start(tokens, open, at);
    let mut depth = 0i32;
    (open + 1..start).any(|j| {
        depth += lex::bracket(&tokens[j]).unwrap_or(0);
        depth == 0 && tokens[j].is_punct(';') && fence_statement(tokens, open, j)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(rel: &str, src: &str) -> (String, String) {
        (rel.to_string(), src.to_string())
    }

    const OWNER_TEXT: &str = "pub struct FramebufferMemory {\n    region: MmioRegion,\n}\nimpl FramebufferMemory {\n    pub fn of(fb: &Framebuffer) -> Option<Self> {\n        crate::vm::framebuffer_region(fb).map(|region| Self { region })\n    }\n    pub fn drawing_while<'h, H: ?Sized, R>(&self, held: &'h mut H, draw: impl FnOnce(&mut Drawing<'h>) -> R) -> R {\n        lend(self.region, held, draw)\n    }\n}\nfn lend<'h, H: ?Sized, R>(region: MmioRegion, held: &'h mut H, draw: impl FnOnce(&mut Drawing<'h>) -> R) -> R {\n    let mut drawing = Drawing::over(region, held);\n    draw(&mut drawing)\n}\npub struct Drawing<'a> {\n    region: MmioRegion,\n    held: PhantomData<&'a mut ()>,\n}\nimpl<'a> Drawing<'a> {\n    const fn over<H: ?Sized>(region: MmioRegion, _held: &'a mut H) -> Self {\n        Self { region, held: PhantomData }\n    }\n    pub fn write32(&mut self, offset: usize, value: u32) {\n        self.region.write32(offset, value);\n    }\n}\nimpl Drop for Drawing<'_> {\n    fn drop(&mut self) {\n        crate::cpu::store_fence();\n    }\n}\n";

    /// A tree that passes: the owner, the files that draw, and every listed halt fenced.
    fn tree() -> Vec<(String, String)> {
        let mut out = vec![
            file(OWNER, OWNER_TEXT),
            file(
                "framekernel/frame/src/vm.rs",
                "pub(crate) fn framebuffer_region(fb: &Framebuffer) -> Option<MmioRegion> {\n    None\n}\n",
            ),
            file(
                "framekernel/src/console.rs",
                "static SCREEN: SetOnce<(Screen, FramebufferMemory)> = SetOnce::new();\nfn draw(bytes: &[u8]) {\n    if let Some(found) = screen() {\n        drawn_on(found, &mut Held, |screen, drawing| screen.write(&CURSOR, drawing, bytes));\n    }\n}\npub(crate) fn report_exception() {\n    say();\n    crate::cpu::store_fence();\n}\n",
            ),
            file(
                "framekernel/src/alpha.rs",
                "static PAGE: SetOnce<(Screen, FramebufferMemory)> = SetOnce::new();\n",
            ),
            file(
                "framekernel/src/display.rs",
                "fn lend_display() {\n    let mut here = crate::sched::pin();\n    memory.drawing_while(&mut here, |drawing| drawing.clear(0, 4));\n}\n",
            ),
        ];
        for &(path, function, _) in HALTS {
            let text = format!(
                "fn {function}() {{\n    report();\n    crate::cpu::store_fence();\n    word.stopped();\n    crate::cpu::halt()\n}}\n"
            );
            match out.iter_mut().find(|(rel, _)| rel == path) {
                Some((_, src)) => src.push_str(&text),
                None => out.push(file(path, &text)),
            }
        }
        out
    }

    fn with(rel: &str, add: &str) -> Vec<(String, String)> {
        let mut out = tree();
        match out.iter_mut().find(|(r, _)| r == rel) {
            Some((_, src)) => src.push_str(add),
            None => out.push(file(rel, add)),
        }
        out
    }

    fn replaced(rel: &str, old: &str, new: &str) -> Vec<(String, String)> {
        let mut out = tree();
        let at = out.iter().position(|(r, _)| r == rel).unwrap();
        assert!(out[at].1.contains(old), "{old}");
        out[at].1 = out[at].1.replace(old, new);
        out
    }

    fn fails(sources: &[(String, String)], with: &str) {
        let (problems, _) = check(sources);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains(with), "{problems:?}");
    }

    #[test]
    fn the_tree_passes() {
        let (problems, drawings) = check(&tree());
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(drawings, 2);
    }

    /// R274-R2-3's helper, parameter, alias and method shapes: each names the framebuffer's
    /// memory outside FILES, in any file, integration tests and crates outside framekernel/ too.
    #[test]
    fn a_guarded_name_outside_the_files_fails() {
        for (rel, text) in [
            (
                "framekernel/src/elsewhere.rs",
                "fn shade(s: Screen, mut m: FramebufferMemory) {}\n",
            ),
            (
                "framekernel/src/elsewhere.rs",
                "fn shade() {\n    let mut held = ();\n    let _ = console::fb().unwrap().drawing_while(&mut held);\n}\n",
            ),
            (
                "framekernel/src/elsewhere.rs",
                "fn shade(m: &DisplayMemory, h: &mut u8) {\n    let _ = DisplayMemory::drawing_while(m, h);\n}\n",
            ),
            (
                "framekernel/src/elsewhere.rs",
                "fn shade() {\n    let _ = crate::alpha::drawn_on;\n}\n",
            ),
            (
                "framekernel/src/elsewhere.rs",
                "fn shade(d: &mut origin_frame::display::r#Drawing<'_>) {}\n",
            ),
            (
                "framekernel/frame/tests/shade.rs",
                "fn shade(m: origin_frame::display::FramebufferMemory) {}\n",
            ),
            (
                "framekernel/src/tests/shade.rs",
                "fn shade() {\n    let _ = crate::vm::display_region;\n}\n",
            ),
            (
                "tests/emulator/reserved-memory/src/main.rs",
                "fn shade() {\n    let _ = origin_frame::vm::framebuffer_region;\n}\n",
            ),
            (
                "developer-tools/xtask/src/disk.rs",
                "fn shade(m: FramebufferMemory) {}\n",
            ),
        ] {
            fails(&with(rel, text), "outside the files that may");
        }
        // A name in a comment or a string, and the lent type, are not.
        let quiet = with(
            "framekernel/src/frame_proof.rs",
            "// A FramebufferMemory and a Drawing.\nfn compare() -> bool {\n    let _ = \"drawing_while\";\n    display::memory().is_ok_and(|m: &DisplayMemory| m.read(0) == Some(0))\n}\n",
        );
        assert_eq!(check(&quiet).0, Vec::<String>::new());
    }

    /// A rename or an alias fails in any file, FILES included.
    #[test]
    fn a_rename_or_an_alias_fails() {
        for text in [
            "use origin_frame::display::Drawing as Sink;\n",
            "use crate::alpha::{Held, drawn_on as on};\n",
            "pub(crate) use origin_frame::display::{FramebufferMemory as Memory};\n",
        ] {
            fails(&with("framekernel/src/console.rs", text), "renames");
        }
        fails(
            &with(
                "framekernel/src/console.rs",
                "type Sink<'a> = Drawing<'a>;\n",
            ),
            "a `type` alias",
        );
        // A plain import, and `as` in an expression, are not.
        let plain = with(
            "framekernel/src/console.rs",
            "use origin_frame::display::{Drawing, FramebufferMemory};\nfn words(m: u64) -> usize {\n    m as usize\n}\n",
        );
        assert_eq!(check(&plain).0, Vec::<String>::new());
    }

    /// R274-R2-3's code outside any function: a macro's body, a static's or a const's value.
    #[test]
    fn a_macro_or_an_unlisted_static_fails() {
        fails(
            &with(
                "framekernel/src/console.rs",
                "macro_rules! shade {\n    ($m:expr) => {\n        $m.drawing_while(&mut Held)\n    };\n}\n",
            ),
            "`macro_rules!` body",
        );
        for text in [
            "static SHADE: fn() = || {\n    let _ = drawn_on;\n};\n",
            "static OTHER: SetOnce<FramebufferMemory> = SetOnce::new();\n",
            "const NONE: Option<FramebufferMemory> = None;\n",
        ] {
            fails(&with("framekernel/src/console.rs", text), "only STATICS");
        }
        fails(
            &replaced(
                "framekernel/src/console.rs",
                "static SCREEN",
                "pub(crate) static SCREEN",
            ),
            "only STATICS",
        );
    }

    /// R274-R2-3's `#[path]` and `include!` from outside framekernel/: only OUTSIDE's.
    #[test]
    fn what_reaches_outside_fails_unless_listed() {
        for text in [
            "#[path = \"../../elsewhere/shade.rs\"]\nmod shade;\n",
            "include!(\"../../elsewhere/shade.rs\");\n",
            "include!(concat!(env!(\"OTHER\"), \"/shade.rs\"));\n",
            "include!(shade!());\n",
        ] {
            fails(&with("framekernel/src/console.rs", text), "not in OUTSIDE");
        }
        let listed = with(
            "framekernel/src/program.rs",
            "include!(concat!(env!(\"ORIGIN_CARRIED_PROGRAMS\"), \"/first_frame.rs\"));\n",
        );
        let inside = with(
            "framekernel/src/runqueue.rs",
            "#[path = \"runqueue/capacity_model.rs\"]\nmod capacity_model;\n",
        );
        let test_only = with(
            "framekernel/src/blockcache.rs",
            "#[cfg(test)]\n#[path = \"../../developer-tools/xtask/src/disk.rs\"]\nmod boot_test_disk;\n",
        );
        for sources in [listed, inside, test_only] {
            assert_eq!(check(&sources).0, Vec::<String>::new());
        }
    }

    /// C274-1's shape on the host: the drop without its fence; and R274-R2-4's fence that runs only
    /// in some builds (`#[cfg]`, `debug_assert!`) or only sometimes.
    #[test]
    fn a_drop_that_is_not_the_fence_fails() {
        let fence = "        crate::cpu::store_fence();\n";
        for new in [
            "        note();\n",
            "        #[cfg(debug_assertions)]\n        crate::cpu::store_fence();\n",
            "        debug_assert!({\n            crate::cpu::store_fence();\n            true\n        });\n",
            "        if busy() {\n            crate::cpu::store_fence();\n        }\n",
            "        if busy() {\n            return;\n        }\n        crate::cpu::store_fence();\n",
        ] {
            fails(&replaced(OWNER, fence, new), "the drop of `Drawing`");
        }
        fails(
            &replaced(
                OWNER,
                "impl Drop for Drawing<'_> {\n    fn drop(&mut self) {\n        crate::cpu::store_fence();\n    }\n}\n",
                "",
            ),
            "0 `impl Drop for Drawing`",
        );
    }

    /// R274-R2-3's raw sink write: in the owner, only the drawing writes, and no region leaves it.
    #[test]
    fn a_write_or_a_region_outside_the_drawing_fails() {
        let at = "impl FramebufferMemory {\n";
        for (add, with_) in [
            (
                "    pub fn write32(&self, offset: usize, value: u32) {\n        self.region.write32(offset, value);\n    }\n",
                "outside `Drawing`'s own methods",
            ),
            (
                "    pub fn region(&self) -> MmioRegion {\n        self.region\n    }\n",
                "hands out an `MmioRegion`",
            ),
        ] {
            fails(&replaced(OWNER, at, &format!("{at}{add}")), with_);
        }
        fails(
            &replaced(
                OWNER,
                "pub struct FramebufferMemory {\n    region",
                "pub struct FramebufferMemory {\n    pub(crate) region",
            ),
            "a public `region` field",
        );
    }

    /// R274-R2-4's diverging call: a halt in a function that makes a drawing; and a listed halt
    /// with no fence of its own before it.
    #[test]
    fn a_halt_without_its_fence_fails() {
        fails(
            &replaced(
                "framekernel/src/console.rs",
                "screen.write(&CURSOR, drawing, bytes));\n",
                "{\n            screen.write(&CURSOR, drawing, bytes);\n            if fatal() {\n                crate::cpu::halt();\n            }\n        });\n",
            ),
            "makes a drawing and halts",
        );
        let fence = "    crate::cpu::store_fence();\n    word.stopped();\n    crate::cpu::halt()\n";
        for new in [
            "    word.stopped();\n    crate::cpu::halt()\n",
            "    #[cfg(debug_assertions)]\n    crate::cpu::store_fence();\n    crate::cpu::halt()\n",
            "    if busy() {\n        crate::cpu::store_fence();\n    }\n    crate::cpu::halt()\n",
            "    crate::cpu::halt();\n    crate::cpu::store_fence();\n",
        ] {
            fails(
                &replaced("framekernel/src/kernel.rs", fence, new),
                "halts with no fence before it",
            );
        }
        fails(
            &replaced(
                "framekernel/src/console.rs",
                "    say();\n    crate::cpu::store_fence();\n}\n",
                "    crate::cpu::store_fence();\n    say();\n}\n",
            ),
            "does not end with a fence",
        );
        fails(
            &replaced(
                "framekernel/frame/src/stop.rs",
                "fn claim()",
                "fn claimed()",
            ),
            "no function of that name there halts",
        );
    }

    /// R274-R2-4's `break`, `?`, early return and branch past the fence: each ends the closure the
    /// drawing is lent to, and `lend` drops it, which fences, so the gate has none of them to model.
    #[test]
    fn a_way_out_of_a_drawing_needs_no_fence_of_its_own() {
        let body = "fn sections() -> Option<()> {\n    let found = screen()?;\n    drawn_on(found, &mut Held, |s, d| -> Option<()> {\n        loop {\n            s.paint(d);\n            if done() {\n                break;\n            }\n            ready()?;\n            if again() {\n                return None;\n            }\n        }\n        Some(())\n    })\n}\n";
        let (problems, drawings) = check(&with("framekernel/src/console.rs", body));
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(drawings, 3);
    }

    /// Nothing in FILES may keep a drawing's drop from running.
    #[test]
    fn a_forgotten_drawing_fails() {
        for text in [
            "fn shade(d: Drawing<'_>) {\n    core::mem::forget(d);\n}\n",
            "fn shade(d: Drawing<'_>) {\n    let _ = core::mem::ManuallyDrop::new(d);\n}\n",
            "fn shade(d: Drawing<'_>) {\n    let _ = Box::leak(Box::new(d));\n}\n",
            "fn shade(d: Drawing<'_>) {\n    let _ = Box::into_raw(Box::new(d));\n}\n",
            "fn shade(d: Drawing<'_>) {\n    let _ = core::mem::MaybeUninit::new(d);\n}\n",
        ] {
            fails(
                &with("framekernel/src/console.rs", text),
                "would keep a drawing's drop",
            );
        }
        let other = with(
            "framekernel/src/display.rs",
            "fn end() {\n    memory_object::forget(&process, loan);\n}\n",
        );
        assert_eq!(check(&other).0, Vec::<String>::new());
    }

    /// Only `lend` owns a drawing (the Founder session's third condition): a generic function that
    /// forgets what it is given, outside the files, has no drawing to forget unless the owner hands
    /// one out by value, and the gate refuses every way the owner could.
    #[test]
    fn a_drawing_owned_outside_lend_fails() {
        let generic = "pub fn gone<T>(t: T) {\n    core::mem::forget(t);\n}\n";
        assert_eq!(
            check(&with("framekernel/src/util.rs", generic)).0,
            Vec::<String>::new()
        );
        let handed = r"    pub fn drawing_while<'h, H: ?Sized, R>(&self, held: &'h mut H, draw: impl FnOnce(&mut Drawing<'h>) -> R) -> R {\n        lend(self.region, held, draw)\n    }\n}\nfn lend";
        for (new, with) in [
            (
                "    pub fn drawing_while<'a, H: ?Sized>(&self, held: &'a mut H) -> Drawing<'a> {\n        Drawing::over(self.region, held)\n    }\n}\nfn lend",
                "outside `lend`",
            ),
            (
                "    pub fn kept<'h>(&self, held: &'h mut u8) -> Option<Drawing<'h>> {\n        None\n    }\n}\nfn lend",
                "a `Drawing` by value outside `lend`",
            ),
        ] {
            let mut sources = replaced(OWNER, &handed.replace(r"\n", "\n"), new);
            sources.push(file("framekernel/src/util.rs", generic));
            let (problems, _) = check(&sources);
            assert!(!problems.is_empty(), "{new}");
            assert!(problems.iter().all(|p| p.contains("lend")), "{problems:?}");
            assert!(problems.iter().any(|p| p.contains(with)), "{problems:?}");
        }
        fails(
            &replaced(OWNER, "    const fn over", "    pub const fn over"),
            "`over` is public",
        );
        fails(
            &replaced(
                OWNER,
                "    pub fn write32",
                "    pub fn again(&mut self) -> Self {\n        Self { region: self.region, held: PhantomData }\n    }\n    pub fn write32",
            ),
            "`again` returns a drawing",
        );
        fails(
            &with(
                OWNER,
                "pub struct Kept<'a> {\n    drawing: Drawing<'a>,\n}\n",
            ),
            "a `Drawing` by value outside `lend`",
        );
        fails(&with(OWNER, "fn lend() {}\n"), "2 `fn lend`");
    }

    /// No copy of a drawing (the coordinating session's ruling on the lent guard): nothing gives
    /// `Drawing` `Clone`, `Copy` or `Default`, and nothing reads one out from behind its `&mut`.
    #[test]
    fn a_copy_of_a_drawing_fails() {
        fails(
            &replaced(
                OWNER,
                "pub struct Drawing<'a> {",
                "#[derive(Clone, Copy)]\npub struct Drawing<'a> {",
            ),
            "`Drawing` with `Clone`",
        );
        for (rel, text, with_) in [
            (
                "framekernel/src/console.rs",
                "impl Default for Drawing<'_> {\n    fn default() -> Self {\n        todo!()\n    }\n}\n",
                "`Drawing` with `Default`",
            ),
            (
                "framekernel/src/alpha.rs",
                "impl Clone for Drawing<'_> {\n    fn clone(&self) -> Self {\n        todo!()\n    }\n}\n",
                "`Drawing` with `Clone`",
            ),
        ] {
            fails(&with(rel, text), with_);
        }
        for (text, with_) in [
            (
                "unsafe { core::ptr::read(d) }",
                "`read` in a file that has a drawing",
            ),
            ("unsafe { core::ptr::read_volatile(d) }", "`read_volatile`"),
            (
                "unsafe { core::ptr::read_unaligned(d) }",
                "`read_unaligned`",
            ),
            ("unsafe { (d as *mut Drawing<'_>).read() }", "`.read()`"),
            (
                "unsafe { core::mem::transmute_copy(d) }",
                "`transmute_copy`",
            ),
            ("unsafe { core::mem::transmute(d) }", "`transmute`"),
        ] {
            let shade =
                format!("fn shade(d: &mut Drawing<'_>) -> Drawing<'_> {{\n    {text}\n}}\n");
            fails(&with("framekernel/src/console.rs", &shade), with_);
        }
        let mut copied = with(
            "framekernel/src/display.rs",
            "fn shade(d: &mut u32, to: *mut u32) {\n    unsafe { core::ptr::copy_nonoverlapping(d, to, 1) };\n}\n",
        );
        fails(&copied, "`copy_nonoverlapping`");
        // `vm.rs` has no drawing, and reads bytes of its own.
        copied = with(
            "framekernel/frame/src/vm.rs",
            "fn byte(p: *const u8) -> u8 {\n    unsafe { p.read_volatile() }\n}\n",
        );
        assert_eq!(check(&copied).0, Vec::<String>::new());
    }

    /// The lock file's packages that depend on `origin-frame`, and no others.
    #[test]
    fn dependents_come_from_the_lock_file() {
        let lock = "[[package]]\nname = \"framekernel\"\nversion = \"0.0.0\"\ndependencies = [\n \"origin-boot-info\",\n \"origin-frame\",\n]\n\n[[package]]\nname = \"origin-frame\"\nversion = \"0.0.0\"\ndependencies = [\n \"origin-paging\",\n]\n\n[[package]]\nname = \"shade\"\nversion = \"0.0.0\"\ndependencies = [\n \"origin-frame 0.0.0\",\n]\n";
        assert_eq!(dependents(lock), ["framekernel", "shade"]);
    }

    #[test]
    fn resolve_reads_from_the_files_directory() {
        assert_eq!(
            resolve(
                "framekernel/src/aml_proof/tests.rs",
                "../../../firmware/acpi/aml/src/tests/encode.rs"
            )
            .as_deref(),
            Some("firmware/acpi/aml/src/tests/encode.rs")
        );
        assert_eq!(
            resolve(
                "framekernel/frame/sync/src/lib.rs",
                "../../../src/runqueue.rs"
            )
            .as_deref(),
            Some("framekernel/src/runqueue.rs")
        );
        assert_eq!(resolve("framekernel/src/lib.rs", "../../../../x.rs"), None);
        assert_eq!(
            resolve("framekernel/src/lib.rs", "ORIGIN_CARRIED_PROGRAMS"),
            None
        );
    }

    /// The checkout itself passes: what `cargo xtask check` runs.
    #[test]
    fn the_checkout_passes() {
        gate().unwrap();
    }
}
