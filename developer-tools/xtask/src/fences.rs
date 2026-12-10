//! `cargo xtask check`'s gate on the kernel's writes to the framebuffer (TASKS item 274, W4, its
//! second review, R274-R2-3 and R274-R2-4, and its third, R274-R3-1 to R274-R3-4; ADR-0021
//! Amendment 1, the fence rule). The kernel maps the framebuffer write-combining, so what it wrote
//! can wait in its processor's write-combining buffers, unordered with what comes after (Intel SDM
//! 325384-093 Vol. 3A §14.3.1; AMD APM Vol. 2 §7.5.2). Every write is fenced (SFENCE,
//! `cpu::store_fence()`) before the console's lock is released, before a hand-over and before a
//! halt.
//!
//! The rule holds by the types, and the gate holds the code to the types:
//! - The framebuffer's memory has one owner, `intuence-frame`'s `display.rs` ([`OWNER`]): the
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
//! What it checks, in every file of every package that depends on `intuence-frame` ([`CRATES`]: the
//! kernel's and one test's), test code and integration tests included, and in each file outside
//! `framekernel/` that a `#[path]` pulls in:
//! 1. [`GUARDED`], the names that reach the framebuffer's memory, appear only in [`FILES`].
//! 2. None is renamed by `use … as` or stands behind a `type` alias, in any file.
//! 3. No `macro_rules!` body names one, and no `static` or `const` does but [`STATICS`]'s, each
//!    private to its file.
//! 4. No `include!` or `#[path]`, nor a `path` in a `#[cfg_attr(…)]`, reaches outside
//!    `framekernel/` but [`OUTSIDE`]'s, each with its reason.
//! 5. The drop of `Drawing` is the fence and nothing else: `fn drop(&mut self) {
//!    crate::cpu::store_fence(); }`, with no attribute on it or on its `impl` (no `#[cfg]`), no
//!    macro around it, no way past it.
//! 6. In [`OWNER`], only `Drawing`'s own methods write, and only as `self.region.write…(`: a write
//!    in any other call form fails, and an `impl` is `Drawing`'s by its self type, not by a mention
//!    in its header. `MmioRegion` appears only in its `use`, the private `region` fields and
//!    `lend`'s parameter, so no return, argument, `impl`, callback or alias hands a region out. The
//!    region is only read, lent (`lend(self.region, …)`) or written; a `region` of a function's
//!    own goes only into a field; and the regions `vm.rs` makes go straight into a `region` field.
//!    Only `lend` owns a drawing: its body makes the one `Drawing { … }` literal and lends it by
//!    `&mut`, and nothing else; there is no `Self { … }` literal; every other `Drawing` there is
//!    behind a reference, its definition or an `impl`'s self type; and no method of `Drawing`
//!    takes `self` or `Self` by value or returns `Self`.
//! 7. Each of [`HALTS`] fences at the top level of a halt's block, before the halt; each of
//!    [`ENDS`] ends with a fence. A fence counts only as a statement of its own, of the frame's
//!    path (`cpu::`, `crate::cpu::` or `intuence_frame::cpu::`) and the call: not under a `#[cfg]`,
//!    nor in `debug_assert!` or any other macro.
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
//! 11. Every fence is the frame's own: `store_fence` is only called, as `cpu::store_fence()`, but
//!     where `cpu.rs` defines it, once and as SFENCE; no module but the frame's is `cpu`, nothing
//!     is renamed `cpu`, and no `use` brings a `cpu` from outside the frame. So no function of that
//!     name, import or rename can stand in for the fence in a drop, a halt or an end.
//!
//! It reads tokens (`lex`), so a name in a comment or a string does not count. What it cannot see:
//! - the display's holder, a program, which the kernel cannot hold to a rule: the take-back's fence
//!   on every processor covers it (W1, `tlb::fence_everywhere`);
//! - a drawing kept alive across a call to a function that halts: the halts after a report fence
//!   for that reason ([`HALTS`], [`ENDS`]);
//! - the statics `vnbf-pack` writes for the build, which [`OUTSIDE`] names, and a macro that builds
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

/// The packages that depend on `intuence-frame`, and so could name its types, and their directories:
/// each is read whole. The gate fails if `Cargo.lock` names another, or one of these no longer
/// depends on it. It reads the lock file, not every manifest, so it opens no other crate.
const CRATES: &[(&str, &str)] = &[
    ("framekernel", "framekernel"),
    (
        "intuence-test-reserved-memory",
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
        "intuence-aml's test encoder, in the host tests only (`aml_proof.rs` declares `tests` under `#[cfg(test)]`)",
    ),
    (
        "framekernel/src/blockcache.rs",
        "../../developer-tools/xtask/src/disk.rs",
        "the boot test's disk image, in the host tests only (`#[cfg(test)]`)",
    ),
    (
        "framekernel/src/core_image.rs",
        "INTUENCE_CARRIED_PROGRAMS",
        "the description `vnbf-pack corelib` writes for the build: system.core's segments and bytes",
    ),
    (
        "framekernel/src/program.rs",
        "INTUENCE_CARRIED_PROGRAMS",
        "the descriptions `vnbf-pack carried` writes for the build: each carried program's segments and bytes",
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
                "Cargo.lock: the package {name} depends on intuence-frame and is not in CRATES: list it with its directory, so the gate reads it"
            ));
        }
    }
    for &(package, dir) in CRATES {
        if !dependents.iter().any(|name| name == package) {
            problems.push(format!(
                "developer-tools/xtask/src/fences.rs: {package} is in CRATES and does not depend on intuence-frame: take it off the list"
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
            "xtask: fence gate: of {files} files ({pulled} pulled in from outside framekernel/), only the {} that may name the framebuffer's memory, which {drawings} functions draw on through a drawing whose drop fences; and the {} halts after a report fence first (TASKS item 274, W4, R274-R2-3, R274-R2-4 and R274-R3)",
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

/// The packages that `lock`, a `Cargo.lock`, says depend on `intuence-frame`.
fn dependents(lock: &str) -> Vec<String> {
    lock.split("[[package]]")
        .filter(|block| {
            block
                .lines()
                .any(|l| l.trim_start().starts_with("\"intuence-frame"))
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
        // 11. Every fence is the frame's own.
        problems.extend(the_frames_fence(rel, src, &tokens));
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
    let impls = impls(tokens);
    // Whether token `i` is in a method of `Drawing`'s own `impl`, by its self type (R274-R3-1).
    let own = |i: usize| {
        innermost(&impls, i).is_some_and(|m| m.drawing.is_some() && m.of_trait.is_none())
    };
    let lend: Vec<_> = functions(tokens, src, &[])
        .into_iter()
        .filter(|f| f.0 == "lend")
        .map(|f| f.2)
        .collect();
    // `lend`'s parameter list.
    let lend_params = (1..tokens.len())
        .find(|&i| tokens[i].is_ident("lend") && tokens[i - 1].is_ident("fn"))
        .and_then(|i| (i..tokens.len()).find(|&j| tokens[j].is_punct('(')));
    // 5. The drop is the fence and nothing else, with no attribute (R274-R3-3).
    let drops: Vec<_> = impls
        .iter()
        .filter(|m| m.drawing.is_some() && m.of_trait == Some("Drop"))
        .collect();
    if drops.len() != 1 {
        problems.push(format!(
            "{rel}: {} `impl Drop for Drawing` where there must be one, whose drop is the fence",
            drops.len()
        ));
    }
    for m in &drops {
        if m.at > 0 && tokens[m.at - 1].is_punct(']') {
            problems.push(format!(
                "{rel}:{}: an attribute on `impl Drop for Drawing`: under a `#[cfg]`, one build would have no drop, and so no fence",
                line(m.at)
            ));
        }
        let body = m.open + 8;
        let fences = shape(
            tokens.get(m.open + 1..=body).unwrap_or_default(),
            &["fn", "drop", "(", "&", "mut", "self", ")", "{"],
        ) && lex::closing(tokens, body).is_some_and(|e| {
            e + 1 == m.close
                && e > body + 1
                && fence_statement(tokens, body, e - 1)
                && statement_start(tokens, body, e - 1) == body + 1
        });
        if !fences {
            problems.push(format!(
                "{rel}:{}: the drop of `Drawing` must be the fence and nothing else: `fn drop(&mut self) {{ crate::cpu::store_fence(); }}`, with no attribute, no macro and no way out",
                line(m.open)
            ));
        }
    }
    // 6. Only the drawing writes, and the region goes nowhere else (R274-R3-1).
    for i in 1..tokens.len() {
        let t = &tokens[i];
        let called =
            tokens.get(i + 1).is_some_and(|n| n.is_punct('(')) && !tokens[i - 1].is_ident("fn");
        // A write, in any call form: only `self.region.write…(` in `Drawing`'s own methods.
        if t.kind == Kind::Ident && t.text.starts_with("write") && called {
            let on_region = i >= 4
                && tokens[i - 1].is_punct('.')
                && tokens[i - 2].is_ident("region")
                && tokens[i - 3].is_punct('.')
                && tokens[i - 4].is_ident("self");
            if !(on_region && own(i)) {
                problems.push(format!(
                    "{rel}:{}: `{}` other than as `self.region.{}(…)` in `Drawing`'s own methods: only a drawing writes the framebuffer, so its drop fences what it wrote",
                    line(i),
                    t.text,
                    t.text
                ));
            }
        }
        // `MmioRegion`: only in its `use`, the `region` fields and `lend`'s parameter.
        if t.is_ident("MmioRegion") {
            let next = tokens.get(i + 1);
            let imported = in_use(tokens, i) && !next.is_some_and(|n| n.is_ident("as"));
            let declared = i >= 2
                && tokens[i - 1].is_punct(':')
                && tokens[i - 2].is_ident("region")
                && next.is_some_and(|n| n.is_punct(',') || n.is_punct('}') || n.is_punct(')'));
            let around = enclosing(tokens, i);
            let field = declared && around.is_some_and(|o| struct_body(tokens, o));
            let param = declared && around.is_some() && around == lend_params;
            if !(imported || field || param) {
                problems.push(format!(
                    "{rel}:{}: names `MmioRegion` outside its `use`, the `region` fields and `lend`'s parameter: in a return, an argument, an `impl`, a callback or a value, it would hand the framebuffer's region out unfenced",
                    line(i)
                ));
            }
        }
        if t.is_ident("region") && tokens[i - 1].is_punct('.') {
            // The region field: read, lent, or written (the write rule above).
            let on_self = i >= 2 && tokens[i - 2].is_ident("self");
            let method = tokens.get(i + 1).is_some_and(|n| n.is_punct('.'))
                && tokens.get(i + 2).is_some_and(|m| {
                    m.kind == Kind::Ident
                        && (m.text.starts_with("read")
                            || m.text.starts_with("write")
                            || m.text == "len")
                })
                && tokens.get(i + 3).is_some_and(|n| n.is_punct('('));
            let lent = i >= 4
                && tokens[i - 3].is_punct('(')
                && tokens[i - 4].is_ident("lend")
                && tokens.get(i + 1).is_some_and(|n| n.is_punct(','));
            if !(on_self && (method || lent)) {
                problems.push(format!(
                    "{rel}:{}: the framebuffer's region used other than to be read, lent (`lend(self.region, …)`) or written in `Drawing`'s own methods: a copy of it could write unfenced",
                    line(i)
                ));
            }
        } else if t.is_ident("region") {
            // A `region` of its own: declared (`region:`), a closure's parameter (`|region|`), or
            // a field of a literal (`Drawing { region, … }`).
            let next = tokens.get(i + 1);
            let declared = next.is_some_and(|n| n.is_punct(':'))
                && !tokens.get(i + 2).is_some_and(|n| n.is_punct(':'));
            let closure = tokens[i - 1].is_punct('|') && next.is_some_and(|n| n.is_punct('|'));
            let shorthand = (tokens[i - 1].is_punct('{') || tokens[i - 1].is_punct(','))
                && next.is_some_and(|n| n.is_punct('}') || n.is_punct(','))
                && enclosing(tokens, i).is_some_and(|o| {
                    tokens[o].is_punct('{')
                        && o > 0
                        && tokens[o - 1].kind == Kind::Ident
                        && tokens[o - 1]
                            .text
                            .starts_with(|c: char| c.is_ascii_uppercase())
                });
            if !(declared || closure || shorthand) {
                problems.push(format!(
                    "{rel}:{}: `region` used other than as a field, a parameter or a field of a literal: the framebuffer's region goes only into its owner's fields and a drawing",
                    line(i)
                ));
            }
        }
        // The regions `vm.rs` makes go straight into a field.
        if (t.is_ident("display_region") || t.is_ident("framebuffer_region")) && called {
            let mut from = i;
            while from >= 3
                && tokens[from - 1].is_punct(':')
                && tokens[from - 2].is_punct(':')
                && tokens[from - 3].kind == Kind::Ident
            {
                from -= 3;
            }
            let field =
                from >= 2 && tokens[from - 1].is_punct(':') && tokens[from - 2].is_ident("region");
            let after = lex::closing(tokens, i + 1).map_or(tokens.len(), |c| c + 1);
            let into = (field
                && tokens
                    .get(after)
                    .is_some_and(|n| n.is_punct(',') || n.is_punct('}')))
                || shape(
                    tokens.get(after..after + 6).unwrap_or_default(),
                    &[".", "map", "(", "|", "region", "|"],
                );
            if !into {
                problems.push(format!(
                    "{rel}:{}: the region `{}` makes goes other than straight into its owner's `region` field",
                    line(i),
                    t.text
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
    problems.extend(only_lend_owns(rel, src, tokens, &impls, &lend));
    problems
}

/// The rest of 6: only `lend` owns a drawing, so no code can forget one or keep its drop from
/// running, by any name or through any generic function: none has one to give (R274-R3-2).
fn only_lend_owns(
    rel: &str,
    src: &str,
    tokens: &[Token<'_>],
    impls: &[Impl<'_>],
    lend: &[(usize, usize)],
) -> Vec<String> {
    let mut problems = Vec::new();
    let line = |i: usize| lex::line_of(src, tokens[i].start);
    let within = |i: usize| lend.iter().any(|&(a, b)| a < i && i < b);
    let bodies: Vec<usize> = functions(tokens, src, &[])
        .into_iter()
        .map(|f| f.2.0)
        .collect();
    if lend.len() != 1 {
        problems.push(format!(
            "{rel}: {} `fn lend` where there must be one, the one place a drawing is owned",
            lend.len()
        ));
    }
    // `lend` makes the drawing and lends it by `&mut`, and does nothing else with it.
    for &(open, close) in lend {
        let body: Vec<_> = (open + 1..close)
            .filter(|&j| !(tokens[j].is_punct(',') && tokens[j + 1].is_punct('}')))
            .map(|j| tokens[j])
            .collect();
        let made = [
            "let",
            "mut",
            "drawing",
            "=",
            "Drawing",
            "{",
            "region",
            ",",
            "held",
            ":",
            "PhantomData",
            "}",
            ";",
            "draw",
            "(",
            "&",
            "mut",
            "drawing",
            ")",
        ];
        if !shape(&body, &made) {
            problems.push(format!(
                "{rel}:{}: `lend`'s body must be `let mut drawing = Drawing {{ region, held: PhantomData }}; draw(&mut drawing)`: it owns the drawing, lends it by `&mut`, and drops it",
                line(open)
            ));
        }
    }
    for i in 1..tokens.len() {
        let t = &tokens[i];
        let self_type = impls.iter().any(|m| m.drawing == Some(i));
        if t.is_ident("Drawing") && !self_type && !tokens[i - 1].is_ident("struct") {
            let literal = tokens.get(i + 1).is_some_and(|n| n.is_punct('{'));
            if literal && !within(i) {
                problems.push(format!(
                    "{rel}:{}: a `Drawing {{ … }}` literal outside `lend`: only `lend` makes a drawing, and lends it by `&mut`",
                    line(i)
                ));
            } else if !literal && !by_ref(tokens, i) {
                problems.push(format!(
                    "{rel}:{}: a `Drawing` by value outside `lend`: only `lend` owns a drawing, and lends it by `&mut`, so nothing can forget it or keep its drop from running",
                    line(i)
                ));
            }
        }
        // `Self {` that does not open a function's body: `-> Self {` and `-> &mut Self {` do.
        if t.is_ident("Self")
            && tokens.get(i + 1).is_some_and(|n| n.is_punct('{'))
            && !bodies.contains(&(i + 1))
        {
            problems.push(format!(
                "{rel}:{}: a `Self {{ … }}` literal: in the owner a drawing is made only in `lend`, as `Drawing {{ … }}`, and every other value by its type's name",
                line(i)
            ));
        }
        if t.is_ident("fn") && innermost(impls, i).is_some_and(|m| m.drawing.is_some()) {
            let name = tokens.get(i + 1).map_or("", |n| n.text);
            let end = (i..tokens.len())
                .find(|&j| tokens[j].is_punct('{') || tokens[j].is_punct(';'))
                .unwrap_or(tokens.len());
            let params = (i..end).find(|&j| tokens[j].is_punct('('));
            let params_end = params.and_then(|p| lex::closing(tokens, p)).unwrap_or(end);
            let takes = params.is_some_and(|p| {
                let first = if tokens[p + 1].is_ident("mut") {
                    p + 2
                } else {
                    p + 1
                };
                tokens[first].is_ident("self")
                    || (p + 1..params_end).any(|j| tokens[j].is_ident("Self") && !by_ref(tokens, j))
            });
            let returns = (params_end..end).any(|j| tokens[j].is_ident("Self"));
            if takes {
                problems.push(format!(
                    "{rel}:{}: `{name}` takes a drawing by value: only `lend` owns one",
                    line(i)
                ));
            }
            if returns {
                problems.push(format!(
                    "{rel}:{}: `{name}` returns a drawing: only `lend` owns one",
                    line(i)
                ));
            }
        }
    }
    problems
}

/// An `impl` item (not an `impl Trait` type): where its keyword is, where its block opens and
/// closes, the trait it implements (the last name of the trait's path), and, if its self type is
/// `Drawing`, where that `Drawing` is. A self type is `Drawing` only as a path that ends in it,
/// with or without its lifetime: not `&Drawing`, nor `Drawing` in a trait's arguments or a `where`
/// (R274-R3-1).
struct Impl<'a> {
    at: usize,
    open: usize,
    close: usize,
    of_trait: Option<&'a str>,
    drawing: Option<usize>,
}

/// The `impl` items of `tokens`.
fn impls<'a>(tokens: &[Token<'a>]) -> Vec<Impl<'a>> {
    let mut out = Vec::new();
    for at in (0..tokens.len()).filter(|&i| tokens[i].is_ident("impl")) {
        // An item's `impl` begins an item; an `impl Trait` type follows a `:`, `(`, `,` or `->`.
        let item = at == 0
            || ["}", ";", "{", "]"].iter().any(|m| is(&tokens[at - 1], m))
            || tokens[at - 1].is_ident("unsafe");
        if !item {
            continue;
        }
        let mut from = at + 1;
        if tokens.get(from).is_some_and(|t| t.is_punct('<')) {
            from = past_angles(tokens, from);
        }
        // Its block: the first `{` outside every bracket.
        let mut depth = 0i32;
        let mut open = None;
        for (k, t) in tokens.iter().enumerate().skip(from) {
            if depth == 0 && t.is_punct('{') {
                open = Some(k);
                break;
            }
            depth += lex::bracket(t).unwrap_or(0);
            if depth < 0 {
                break;
            }
        }
        let Some(open) = open else {
            continue;
        };
        let Some(close) = lex::closing(tokens, open) else {
            continue;
        };
        // Its header up to any `where`, split at a `for` that is not `for<'a>`, outside `<…>`.
        let mut angle = 0i32;
        let mut end = open;
        let mut split = None;
        for k in from..open {
            let t = &tokens[k];
            if t.is_punct('<') {
                angle += 1;
            } else if t.is_punct('>') && !tokens[k - 1].is_punct('-') {
                angle -= 1;
            } else if angle == 0 && t.is_ident("where") {
                end = k;
                break;
            } else if angle == 0
                && t.is_ident("for")
                && split.is_none()
                && !tokens.get(k + 1).is_some_and(|n| n.is_punct('<'))
            {
                split = Some(k);
            }
        }
        let (of_trait, self_from) = match split {
            Some(f) => (head(&tokens[from..f]).last().map(|t| t.text), f + 1),
            None => (None, from),
        };
        let path = head(&tokens[self_from..end.max(self_from)]);
        let drawing = (path.last().is_some_and(|t| t.is_ident("Drawing"))
            && path
                .iter()
                .all(|t| t.kind == Kind::Ident || t.is_punct(':')))
        .then(|| self_from + path.len() - 1);
        out.push(Impl {
            at,
            open,
            close,
            of_trait,
            drawing,
        });
    }
    out
}

/// The `impl` item that token `i` lies innermost in, if any.
fn innermost<'b, 'a>(impls: &'b [Impl<'a>], i: usize) -> Option<&'b Impl<'a>> {
    impls
        .iter()
        .filter(|m| m.open < i && i < m.close)
        .max_by_key(|m| m.open)
}

/// The tokens of a type or a trait up to its first `<`: its path.
fn head<'b, 'a>(tokens: &'b [Token<'a>]) -> &'b [Token<'a>] {
    let end = tokens
        .iter()
        .position(|t| t.is_punct('<'))
        .unwrap_or(tokens.len());
    &tokens[..end]
}

/// The index after the `>` that closes the `<` at `open` (the `>` of a `->` is not one).
fn past_angles(tokens: &[Token<'_>], open: usize) -> usize {
    let mut angle = 0i32;
    for k in open..tokens.len() {
        if tokens[k].is_punct('<') {
            angle += 1;
        } else if tokens[k].is_punct('>') && !(k > 0 && tokens[k - 1].is_punct('-')) {
            angle -= 1;
            if angle == 0 {
                return k + 1;
            }
        }
    }
    tokens.len()
}

/// The bracket open around token `i`, the nearest.
fn enclosing(tokens: &[Token<'_>], i: usize) -> Option<usize> {
    let mut depth = 0i32;
    for j in (0..i).rev() {
        match lex::bracket(&tokens[j]) {
            Some(-1) => depth += 1,
            Some(_) if depth == 0 => return Some(j),
            Some(_) => depth -= 1,
            None => {}
        }
    }
    None
}

/// Whether the `{` at `open` opens a `struct`'s fields.
fn struct_body(tokens: &[Token<'_>], open: usize) -> bool {
    tokens[open].is_punct('{')
        && tokens[..open]
            .iter()
            .rev()
            .find(|t| {
                t.is_ident("struct")
                    || t.is_ident("fn")
                    || t.is_ident("impl")
                    || t.is_ident("enum")
                    || ["{", "}", ";", "="].iter().any(|m| is(t, m))
            })
            .is_some_and(|t| t.is_ident("struct"))
}

/// Whether the type at token `i` is behind a reference: `&`, `&mut`, `&'a` or `&'a mut` before it.
fn by_ref(tokens: &[Token<'_>], i: usize) -> bool {
    let mut j = i;
    if j > 0 && tokens[j - 1].is_ident("mut") {
        j -= 1;
    }
    if j > 1 && tokens[j - 1].kind == Kind::Ident && tokens[j - 2].is_punct('\'') {
        j -= 2;
    }
    j > 0 && tokens[j - 1].is_punct('&')
}

/// Whether token `t` is `word`: an identifier if `word` starts with a letter or `_`, else one
/// punctuation character.
fn is(t: &Token<'_>, word: &str) -> bool {
    if word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        t.is_ident(word)
    } else {
        t.kind == Kind::Punct && t.text == word
    }
}

/// Whether `tokens` are exactly `words`, by [`is`].
fn shape(tokens: &[Token<'_>], words: &[&str]) -> bool {
    tokens.len() == words.len() && tokens.iter().zip(words).all(|(t, w)| is(t, w))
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

/// What `src` pulls in by `#[path = "…"]` (also inside `#[cfg_attr(…)]`) or `include!`: the path as written, or the environment
/// variable an `include!` reads its directory from, and where (in bytes). An `include!` that names
/// neither has an empty target, which nothing allows.
fn reaches(src: &str) -> Vec<(String, usize)> {
    let tokens = lex::tokens(src);
    let mut out = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        // `#[path = "…"]`, or `path = "…"` inside `#[cfg_attr(…)]` (R274-R3-4).
        let path_attr = t.is_ident("path")
            && tokens.get(i + 1).is_some_and(|n| n.is_punct('='))
            && in_attribute(&tokens, i);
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

/// Whether token `i` lies in an attribute, `#[…]` or `#![…]`, at any depth of its parentheses.
fn in_attribute(tokens: &[Token<'_>], i: usize) -> bool {
    let mut at = i;
    while let Some(open) = enclosing(tokens, at) {
        if tokens[open].is_punct('(') {
            at = open;
            continue;
        }
        return tokens[open].is_punct('[')
            && open >= 1
            && (tokens[open - 1].is_punct('#')
                || (tokens[open - 1].is_punct('!')
                    && open >= 2
                    && tokens[open - 2].is_punct('#')));
    }
    false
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
/// of its own: the frame's `store_fence();` by its path (`cpu::`, `crate::cpu::` or
/// `intuence_frame::cpu::`, rule 11), at the block's top level, with nothing before it, no `#[cfg]`
/// and no macro (R274-R3-3).
fn fence_statement(tokens: &[Token<'_>], open: usize, semi: usize) -> bool {
    if !tokens[semi].is_punct(';') || semi < open + 7 {
        return false;
    }
    let statement = &tokens[statement_start(tokens, open, semi)..semi];
    let call = [":", ":", "store_fence", "(", ")"];
    [
        &["cpu"][..],
        &["crate", ":", ":", "cpu"],
        &["intuence_frame", ":", ":", "cpu"],
    ]
    .iter()
    .any(|path| {
        let form: Vec<&str> = path.iter().chain(&call).copied().collect();
        shape(statement, &form)
    })
}

/// Whether the halt called at `at` has a fence of its own before it, at the top level of the block
/// it is in: [`fence_statement`].
fn fenced_before(tokens: &[Token<'_>], at: usize) -> bool {
    // The block the halt is in: the nearest bracket open around it, which must be a brace.
    let Some(open) = enclosing(tokens, at).filter(|&o| tokens[o].is_punct('{')) else {
        return false;
    };
    let start = statement_start(tokens, open, at);
    let mut depth = 0i32;
    (open + 1..start).any(|j| {
        depth += lex::bracket(&tokens[j]).unwrap_or(0);
        depth == 0 && tokens[j].is_punct(';') && fence_statement(tokens, open, j)
    })
}

/// The frame's `cpu.rs`, which defines the one fence, and its root, which declares `cpu`.
const CPU: &str = "framekernel/frame/src/cpu.rs";
const FRAME_ROOT: &str = "framekernel/frame/src/lib.rs";

/// Rule 11, in each file read: every fence is the frame's own (R274-R3-3). `store_fence` is only
/// called, after `cpu::`, but where `cpu.rs` defines it once, as SFENCE; no module but the frame's
/// is `cpu`, nothing is renamed `cpu`, and no `use` brings a `cpu` from outside the frame. So no
/// function of that name, import or rename can stand in for the fence, in a drop, a halt or an end.
fn the_frames_fence(rel: &str, src: &str, tokens: &[Token<'_>]) -> Vec<String> {
    let mut problems = Vec::new();
    let line = |i: usize| lex::line_of(src, tokens[i].start);
    let named =
        |t: &Token<'_>, w: &str| matches!(t.kind, Kind::Ident | Kind::RawIdent) && t.text == w;
    let mut defined = 0;
    for i in 0..tokens.len() {
        let t = &tokens[i];
        if named(t, "store_fence") {
            let call = i >= 3
                && tokens[i - 1].is_punct(':')
                && tokens[i - 2].is_punct(':')
                && named(&tokens[i - 3], "cpu")
                && tokens.get(i + 1).is_some_and(|n| n.is_punct('('));
            let own = rel == CPU && i > 0 && tokens[i - 1].is_ident("fn") && sfence(tokens, i);
            defined += usize::from(own);
            if !(call || own) {
                problems.push(format!(
                    "{rel}:{}: `store_fence` other than the frame's own, called as `cpu::store_fence()`: a function, an import or a rename of that name could fence nothing",
                    line(i)
                ));
            }
        }
        if named(t, "cpu")
            && i > 0
            && ((tokens[i - 1].is_ident("mod") && rel != FRAME_ROOT)
                || tokens[i - 1].is_ident("as"))
        {
            problems.push(format!(
                "{rel}:{}: a `cpu` other than the frame's module: `cpu::store_fence()` would call another",
                line(i)
            ));
        }
        if t.is_ident("use") && !tokens.get(i + 1).is_some_and(|n| n.is_punct('<')) {
            let used = statement(tokens, i);
            let first = used.iter().skip(1).find(|q| q.kind != Kind::Punct);
            let frames = first.is_some_and(|q| {
                ["crate", "self", "super", "intuence_frame"]
                    .iter()
                    .any(|w| q.is_ident(w))
            });
            if !frames && used.iter().any(|q| named(q, "cpu")) {
                problems.push(format!(
                    "{rel}:{}: a `use` brings a `cpu` from outside the frame: `cpu::store_fence()` would call another",
                    line(i)
                ));
            }
        }
    }
    if defined > 1 {
        problems.push(format!(
            "{rel}: {defined} `fn store_fence` where there must be one: under a `#[cfg]`, one build could have another"
        ));
    }
    problems
}

/// Whether the `fn store_fence` whose name is at `name` is the fence: no attribute on it, and its
/// body only `unsafe { asm!("sfence", …) };`.
fn sfence(tokens: &[Token<'_>], name: usize) -> bool {
    let mut j = name - 1;
    if j > 0 && tokens[j - 1].is_ident("pub") {
        j -= 1;
    }
    let bare = j == 0 || !tokens[j - 1].is_punct(']');
    let Some(open) = (name..tokens.len()).find(|&k| tokens[k].is_punct('{')) else {
        return false;
    };
    let asm = shape(
        tokens.get(open + 1..open + 6).unwrap_or_default(),
        &["unsafe", "{", "asm", "!", "("],
    )
    .then(|| tokens.get(open + 6))
    .flatten()
    .is_some_and(|t| matches!(t.kind, Kind::Str { .. }) && t.text == "sfence");
    let block = lex::closing(tokens, open + 2);
    bare && asm
        && block.is_some_and(|b| {
            tokens.get(b + 1).is_some_and(|t| t.is_punct(';'))
                && lex::closing(tokens, open) == Some(b + 2)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(rel: &str, src: &str) -> (String, String) {
        (rel.to_string(), src.to_string())
    }

    const OWNER_TEXT: &str = "use crate::mmio::MmioRegion;\npub struct DisplayMemory {\n    region: MmioRegion,\n}\npub fn take(found: Lendable) -> DisplayMemory {\n    DisplayMemory {\n        region: crate::vm::display_region(&found),\n    }\n}\nimpl DisplayMemory {\n    pub fn drawing_while<'h, H: ?Sized, R>(&self, held: &'h mut H, draw: impl FnOnce(&mut Drawing<'h>) -> R) -> R {\n        lend(self.region, held, draw)\n    }\n    pub fn read(&self, word: usize) -> u32 {\n        self.region.read32(word * 4)\n    }\n}\npub struct FramebufferMemory {\n    region: MmioRegion,\n}\nimpl FramebufferMemory {\n    pub fn of(fb: &Framebuffer) -> Option<Self> {\n        crate::vm::framebuffer_region(fb).map(|region| FramebufferMemory { region })\n    }\n    pub fn drawing_while<'h, H: ?Sized, R>(&self, held: &'h mut H, draw: impl FnOnce(&mut Drawing<'h>) -> R) -> R {\n        lend(self.region, held, draw)\n    }\n}\nfn lend<'h, H: ?Sized, R>(region: MmioRegion, _held: &'h mut H, draw: impl FnOnce(&mut Drawing<'h>) -> R) -> R {\n    let mut drawing = Drawing { region, held: PhantomData };\n    draw(&mut drawing)\n}\npub struct Drawing<'a> {\n    region: MmioRegion,\n    held: PhantomData<&'a mut ()>,\n}\nimpl Drawing<'_> {\n    pub fn write32(&mut self, offset: usize, value: u32) {\n        self.region.write32(offset, value);\n    }\n    pub fn clear(&mut self, first: usize, count: usize) {\n        for word in (first..self.region.len() / 4).take(count) {\n            self.region.write32(word * 4, 0);\n        }\n    }\n}\nimpl Drop for Drawing<'_> {\n    fn drop(&mut self) {\n        crate::cpu::store_fence();\n    }\n}\n";

    /// A tree that passes: the owner, the files that draw, and every listed halt fenced.
    fn tree() -> Vec<(String, String)> {
        let mut out = vec![
            file(OWNER, OWNER_TEXT),
            file(
                CPU,
                "pub fn store_fence() {\n    unsafe { asm!(\"sfence\", options(nostack)) };\n}\n",
            ),
            file(FRAME_ROOT, "pub mod cpu;\npub mod display;\n"),
            file(
                "framekernel/src/lib.rs",
                "pub(crate) use intuence_frame::{cpu, vm};\n",
            ),
            file(
                "framekernel/frame/src/stop.rs",
                "use crate::cpu::{self, CpuIndex};\n",
            ),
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

    /// One of the problems `sources` has contains `with`: for a shape that more than one check
    /// refuses, each test names the message of the check it is about, so it fails if that check is
    /// taken out.
    fn refused(sources: &[(String, String)], with: &str) {
        let (problems, _) = check(sources);
        assert!(
            problems.iter().any(|p| p.contains(with)),
            "{with}: {problems:?}"
        );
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
                "fn shade(d: &mut intuence_frame::display::r#Drawing<'_>) {}\n",
            ),
            (
                "framekernel/frame/tests/shade.rs",
                "fn shade(m: intuence_frame::display::FramebufferMemory) {}\n",
            ),
            (
                "framekernel/src/tests/shade.rs",
                "fn shade() {\n    let _ = crate::vm::display_region;\n}\n",
            ),
            (
                "tests/emulator/reserved-memory/src/main.rs",
                "fn shade() {\n    let _ = intuence_frame::vm::framebuffer_region;\n}\n",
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
            "use intuence_frame::display::Drawing as Sink;\n",
            "use crate::alpha::{Held, drawn_on as on};\n",
            "pub(crate) use intuence_frame::display::{FramebufferMemory as Memory};\n",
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
            "use intuence_frame::display::{Drawing, FramebufferMemory};\nfn words(m: u64) -> usize {\n    m as usize\n}\n",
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
            "#[cfg_attr(all(), path = \"../../elsewhere/shade.rs\")]\nmod shade;\n",
            "#[cfg_attr(test, allow(unused), cfg_attr(all(), path = \"../../elsewhere/shade.rs\"))]\nmod shade;\n",
        ] {
            fails(&with("framekernel/src/console.rs", text), "not in OUTSIDE");
        }
        // `path =` outside an attribute is not one.
        let assigned = with(
            "framekernel/src/console.rs",
            "fn shade(mut path: &str) {\n    path = \"../../elsewhere/shade.rs\";\n}\n",
        );
        assert_eq!(check(&assigned).0, Vec::<String>::new());
        let listed = with(
            "framekernel/src/program.rs",
            "include!(concat!(env!(\"INTUENCE_CARRIED_PROGRAMS\"), \"/first_frame.rs\"));\n",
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

    /// C274-1's shape on the host: the drop without its fence; R274-R2-4's fence that runs only
    /// in some builds (`#[cfg]`, `debug_assert!`) or only sometimes; and R274-R3-3's attribute on
    /// the drop's `impl` or on the drop, and a fence that is not the frame's.
    #[test]
    fn a_drop_that_is_not_the_fence_fails() {
        let fence = "        crate::cpu::store_fence();\n";
        for new in [
            "        note();\n",
            "        #[cfg(debug_assertions)]\n        crate::cpu::store_fence();\n",
            "        debug_assert!({\n            crate::cpu::store_fence();\n            true\n        });\n",
            "        if busy() {\n            crate::cpu::store_fence();\n        }\n",
            "        if busy() {\n            return;\n        }\n        crate::cpu::store_fence();\n",
            "        crate::cpu::store_fence();\n        note();\n",
        ] {
            fails(&replaced(OWNER, fence, new), "the drop of `Drawing`");
        }
        let drop = "impl Drop for Drawing<'_> {\n    fn drop(&mut self) {\n        crate::cpu::store_fence();\n    }\n}\n";
        fails(&replaced(OWNER, drop, ""), "0 `impl Drop for Drawing`");
        // R274-R3-3: one build with no drop at all.
        fails(
            &replaced(OWNER, drop, &format!("#[cfg(debug_assertions)]\n{drop}")),
            "an attribute on `impl Drop for Drawing`",
        );
        let head = "impl Drop for Drawing<'_> {\n    fn drop";
        for new in [
            "impl Drop for Drawing<'_> {\n    #![cfg(debug_assertions)]\n    fn drop",
            "impl Drop for Drawing<'_> {\n    #[inline(never)]\n    fn drop",
        ] {
            fails(&replaced(OWNER, head, new), "the drop of `Drawing`");
        }
        // R274-R3-3: a fence by another path, a function of the fence's name that fences nothing.
        let local = replaced(OWNER, fence, "        store_fence();\n");
        refused(&local, "the drop of `Drawing`");
        refused(&local, "`store_fence` other than the frame's own");
        refused(
            &replaced(OWNER, fence, "        crate::shade::store_fence();\n"),
            "the drop of `Drawing`",
        );
    }

    /// R274-R2-3's raw sink write, and R274-R3-1's: a write in any call form, an `impl` that is
    /// `Drawing`'s only by a mention in its header, and `MmioRegion` or the region handed out by a
    /// return, an argument, a `From` or `Into`, a callback, a copy or a rename.
    #[test]
    fn a_write_or_a_region_outside_the_drawing_fails() {
        let at = "impl FramebufferMemory {\n";
        let write = "`write32` other than as `self.region.write32(…)`";
        let named = "names `MmioRegion` outside";
        let used = "the framebuffer's region used other than";
        fails(
            &replaced(
                OWNER,
                at,
                &format!(
                    "{at}    pub fn poke(&self) {{\n        self.region.write32(0, 0);\n    }}\n"
                ),
            ),
            write,
        );
        for (add, with_) in [
            (
                "    pub fn write32(&self, offset: usize, value: u32) {\n        self.region.write32(offset, value);\n    }\n",
                write,
            ),
            (
                "    pub fn poke(&self) {\n        MmioRegion::write32(&self.region, 0, 0);\n    }\n",
                write,
            ),
            (
                "    pub fn region(&self) -> MmioRegion {\n        self.region\n    }\n",
                named,
            ),
            ("    pub fn put(&self, r: MmioRegion) {}\n", named),
            (
                "    pub fn with<R>(&self, f: impl FnOnce(MmioRegion) -> R) -> R {\n        f(self.region)\n    }\n",
                named,
            ),
            (
                "    pub fn with<R>(&self, f: impl FnOnce(MmioRegion) -> R) -> R {\n        f(self.region)\n    }\n",
                used,
            ),
            (
                "    pub fn copy(&self) {\n        let r = self.region;\n    }\n",
                used,
            ),
        ] {
            refused(&replaced(OWNER, at, &format!("{at}{add}")), with_);
        }
        for (add, with_) in [
            (
                "impl FramebufferMemory where for<'d> Drawing<'d>: Sized {\n    pub fn poke(&self) {\n        self.region.write32(0, 0);\n    }\n}\n",
                write,
            ),
            (
                "impl From<FramebufferMemory> for MmioRegion {\n    fn from(m: FramebufferMemory) -> Self {\n        m.region\n    }\n}\n",
                named,
            ),
            (
                "impl Into<MmioRegion> for FramebufferMemory {\n    fn into(self) -> MmioRegion {\n        self.region\n    }\n}\n",
                named,
            ),
            ("use crate::mmio::MmioRegion as Pixels;\n", named),
            ("type Pixels = MmioRegion;\n", named),
            (
                "fn shade(found: Lendable) {\n    crate::vm::display_region(&found).write32(0, 0);\n}\n",
                "the region `display_region` makes",
            ),
        ] {
            refused(&with(OWNER, add), with_);
        }
        // `Drawing`'s own method, writing other than through `self.region`.
        refused(
            &replaced(
                OWNER,
                "        self.region.write32(offset, value);\n",
                "        MmioRegion::write32(&self.region, offset, value);\n",
            ),
            write,
        );
        // A region of its own, passed on.
        fails(
            &replaced(
                OWNER,
                ".map(|region| FramebufferMemory { region })",
                ".map(|region| FramebufferMemory { region: spare(region) })",
            ),
            "`region` used other than",
        );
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
        // R274-R3-3: a fence by another path, which another `store_fence` could answer.
        refused(
            &replaced(
                "framekernel/src/kernel.rs",
                fence,
                "    crate::shade::store_fence();\n    crate::cpu::halt()\n",
            ),
            "halts with no fence before it",
        );
        refused(
            &replaced(
                "framekernel/src/console.rs",
                "    say();\n    crate::cpu::store_fence();\n}\n",
                "    say();\n    store_fence();\n}\n",
            ),
            "does not end with a fence",
        );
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
    /// one out by value, and the gate refuses every way the owner could, R274-R3-2's literals and
    /// by-value `self` and `Self` among them.
    #[test]
    fn a_drawing_owned_outside_lend_fails() {
        let generic = "pub fn gone<T>(t: T) {\n    core::mem::forget(t);\n}\n";
        assert_eq!(
            check(&with("framekernel/src/util.rs", generic)).0,
            Vec::<String>::new()
        );
        let handed = "    pub fn drawing_while<'h, H: ?Sized, R>(&self, held: &'h mut H, draw: impl FnOnce(&mut Drawing<'h>) -> R) -> R {\n        lend(self.region, held, draw)\n    }\n}\nfn lend";
        for (new, with) in [
            (
                "    pub fn drawing_while<'a, H: ?Sized>(&self, held: &'a mut H) -> Drawing<'a> {\n        Drawing { region: self.region, held: PhantomData }\n    }\n}\nfn lend",
                "a `Drawing { … }` literal outside `lend`",
            ),
            (
                "    pub fn drawing_while<'a, H: ?Sized>(&self, held: &'a mut H) -> Drawing<'a> {\n        Drawing { region: self.region, held: PhantomData }\n    }\n}\nfn lend",
                "a `Drawing` by value outside `lend`",
            ),
        ] {
            let mut sources = replaced(OWNER, handed, new);
            sources.push(file("framekernel/src/util.rs", generic));
            refused(&sources, with);
        }
        fails(
            &replaced(
                OWNER,
                handed,
                "    pub fn kept<'h>(&self, held: &'h mut u8) -> Option<Drawing<'h>> {\n        None\n    }\n}\nfn lend",
            ),
            "a `Drawing` by value outside `lend`",
        );
        // R274-R3-2: a `Self { … }` literal anywhere in the owner.
        fails(
            &replaced(OWNER, "FramebufferMemory { region })", "Self { region })"),
            "a `Self { … }` literal",
        );
        // R274-R3-2: a method of `Drawing` that takes `self` or `Self` by value, or returns `Self`.
        let at = "    pub fn write32(&mut self";
        refused(
            &replaced(
                OWNER,
                at,
                &format!(
                    "    pub fn each(&mut self, f: impl FnOnce(Self)) {{\n        f(Self {{ region: self.region, held: PhantomData }})\n    }}\n{at}"
                ),
            ),
            "`each` takes a drawing by value",
        );
        for (add, with_) in [
            (
                "    pub fn done(self) {}\n",
                "`done` takes a drawing by value",
            ),
            (
                "    pub fn done(mut self) {}\n",
                "`done` takes a drawing by value",
            ),
            (
                "    pub fn swap(&mut self, other: Self) {}\n",
                "`swap` takes a drawing by value",
            ),
            (
                "    pub fn again(&mut self) -> &mut Self {\n        self\n    }\n",
                "`again` returns a drawing",
            ),
        ] {
            fails(&replaced(OWNER, at, &format!("{add}{at}")), with_);
        }
        refused(
            &with(
                OWNER,
                "impl From<Drawing<'_>> for u8 {\n    fn from(_: Drawing<'_>) -> u8 {\n        0\n    }\n}\n",
            ),
            "a `Drawing` by value outside `lend`",
        );
        fails(
            &replaced(
                OWNER,
                "    draw(&mut drawing)\n",
                "    draw(&mut drawing);\n    crate::util::gone(drawing)\n",
            ),
            "`lend`'s body must be",
        );
        fails(
            &with(
                OWNER,
                "pub struct Kept<'a> {\n    drawing: Drawing<'a>,\n}\n",
            ),
            "a `Drawing` by value outside `lend`",
        );
        refused(&with(OWNER, "fn lend() {}\n"), "2 `fn lend`");
    }

    /// R274-R3-3, rule 11: every fence is the frame's own. A function of the fence's name
    /// elsewhere, an import or a rename of one, another module `cpu`, or a `cpu` from outside the
    /// frame fails, though the drop, the halts and the ends would read as fenced.
    #[test]
    fn a_fence_other_than_the_frames_fails() {
        let own = "`store_fence` other than the frame's own";
        let module = "a `cpu` other than the frame's module";
        // The drop calls `cpu::store_fence()`, and a module of the owner's answers it.
        let shadowed = {
            let mut out = replaced(
                OWNER,
                "        crate::cpu::store_fence();\n",
                "        cpu::store_fence();\n",
            );
            out[0]
                .1
                .push_str("mod cpu {\n    pub fn store_fence() {}\n}\n");
            out
        };
        refused(&shadowed, module);
        refused(&shadowed, own);
        for (rel, add, with_) in [
            ("framekernel/src/console.rs", "fn store_fence() {}\n", own),
            (
                "framekernel/src/console.rs",
                "use crate::tlb::flush as store_fence;\n",
                own,
            ),
            ("framekernel/src/console.rs", "make!(store_fence);\n", own),
            ("framekernel/src/console.rs", "fn r#store_fence() {}\n", own),
            (
                "framekernel/src/console.rs",
                "use crate::tlb as cpu;\n",
                module,
            ),
            ("framekernel/frame/src/stop.rs", "mod r#cpu {}\n", module),
            (
                "framekernel/src/console.rs",
                "use intuence_rendering::cpu;\n",
                "brings a `cpu` from outside the frame",
            ),
            (
                CPU,
                "#[cfg(debug_assertions)]\npub fn store_fence() {\n    unsafe { asm!(\"sfence\", options(nostack)) };\n}\n",
                own,
            ),
            (CPU, "fn store_fence() {}\n", own),
        ] {
            fails(&with(rel, add), with_);
        }
        fails(
            &with(
                CPU,
                "pub fn store_fence() {\n    unsafe { asm!(\"sfence\", options(nostack)) };\n}\n",
            ),
            "2 `fn store_fence`",
        );
        fails(&replaced(CPU, "\"sfence\"", "\"nop\""), own);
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

    /// The lock file's packages that depend on `intuence-frame`, and no others.
    #[test]
    fn dependents_come_from_the_lock_file() {
        let lock = "[[package]]\nname = \"framekernel\"\nversion = \"0.0.0\"\ndependencies = [\n \"intuence-boot-info\",\n \"intuence-frame\",\n]\n\n[[package]]\nname = \"intuence-frame\"\nversion = \"0.0.0\"\ndependencies = [\n \"intuence-paging\",\n]\n\n[[package]]\nname = \"shade\"\nversion = \"0.0.0\"\ndependencies = [\n \"intuence-frame 0.0.0\",\n]\n";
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
            resolve("framekernel/src/lib.rs", "INTUENCE_CARRIED_PROGRAMS"),
            None
        );
    }

    /// The checkout itself passes: what `cargo xtask check` runs.
    #[test]
    fn the_checkout_passes() {
        gate().unwrap();
    }
}
