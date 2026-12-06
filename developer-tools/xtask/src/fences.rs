//! `cargo xtask check`'s gate on the framebuffer's writers (TASKS item 274, W4; ADR-0021
//! Amendment 1, the fence rule). The kernel maps the framebuffer write-combining, so what a writer
//! drew can wait in its processor's write-combining buffers, unordered with what comes after (Intel
//! SDM 325384-093 Vol. 3A §14.3.1; AMD APM Vol. 2 §7.5.2). So every writer fences, with
//! `cpu::store_fence()` (SFENCE), before it releases the console's lock, before a hand-over and
//! before a halt.
//!
//! The gate lists the writers, as the unsafe gate lists files, and the list is closed: it reads
//! every file of `framekernel/` but those of integration tests, and test code nowhere. A writer is a
//! function that gets the framebuffer (one of [`SOURCES`], called bare or by a path such as
//! `display::memory()`, or one of [`STATICS`]) and draws on it (one of [`DRAWS`]). Every writer must
//! be in one of [`FILES`] and listed in [`WRITERS`], and every listed function must still be a
//! writer. Each must call `store_fence()` after its last draw, and between each draw and every
//! `return` or `?` that follows it: so every way out after a draw passes a fence. A fence counts for
//! a way out only if no block that holds it, and holds neither the draw nor the way out, is entered
//! only sometimes: an `if` or `else` arm, a `match`, a loop's body (which may run no time) or a
//! closure's.
//!
//! It reads tokens (`lex`), so a name in a comment or a string does not count. What it cannot see:
//! - the order at run time beyond that: a fence after a draw in one pass of a loop is taken as
//!   covering it, and a `continue` back to a draw is not a way out;
//! - a draw through another name, or a framebuffer got another way than [`SOURCES`] and [`STATICS`];
//! - the display's holder, a program, which the kernel cannot hold to a rule: the take-back's fence
//!   on every processor covers it (W1, `tlb::fence_everywhere`);
//! - a closure's body without braces, or a condition (`a && { … }`), which it takes as always run;
//! - a function nested inside another, which counts as part of the outer.

use crate::lex::{self, Kind, Token};
use crate::per_cpu::{in_ranges, test_ranges};
use crate::{Result, repo_root};

/// The files that may draw on the framebuffer. A writer anywhere else fails the gate.
pub(crate) const FILES: &[&str] = &[
    "framekernel/src/alpha.rs",
    "framekernel/src/console.rs",
    "framekernel/src/display.rs",
];

/// How a function gets the framebuffer to draw on: a call of one of these, bare or by a path
/// (`screen()`, the console's; `drawn_on(`, the alpha's surface; `memory()` or `display::memory()`,
/// the display's own mapping), but not a method call; or `.get()` on one of [`STATICS`].
const SOURCES: &[&str] = &["screen", "drawn_on", "memory"];

/// The statics that hold the framebuffer: the console's, and the alpha's page.
const STATICS: &[&str] = &["SCREEN", "PAGE"];

/// The calls that draw: `fbconsole::Screen`'s and `Backlog`'s drawing methods, and
/// `DisplayMemory::clear`. Each draws with arguments: a `clear()` with none empties a buffer of
/// text or bytes (`backlog.clear()`, `tx.clear()`). A `write` draws only with the cursor first
/// (`write(&CURSOR, …)`): the console's other `write`s go to a UART.
const DRAWS: &[&str] = &["paint", "put", "copy", "blank", "clear", "write"];

/// The writers: file, function, and what it draws.
pub(crate) const WRITERS: &[(&str, &str, &str)] = &[
    (
        "framekernel/src/console.rs",
        "paint_section",
        "one section of the console's text, under the console's lock",
    ),
    (
        "framekernel/src/console.rs",
        "draw",
        "an urgent report, without the lock, before a halt",
    ),
    (
        "framekernel/src/console.rs",
        "stop_for_report",
        "the clear before the report that ends the kernel",
    ),
    (
        "framekernel/src/console.rs",
        "attach_framebuffer",
        "the first clear, on the loader's uncached mapping, held to the rule alike",
    ),
    (
        "framekernel/src/alpha.rs",
        "draw",
        "the alpha's page, section by section",
    ),
    (
        "framekernel/src/alpha.rs",
        "reveal",
        "the log, copied over the alpha's page",
    ),
    (
        "framekernel/src/display.rs",
        "lend_display",
        "the clear before a hand-over: one fence for the whole clear (W3)",
    ),
];

/// Runs the gate on the checkout.
pub(crate) fn gate() -> Result {
    let root = repo_root();
    let mut paths = Vec::new();
    kernel_files(&root.join("framekernel"), &mut paths)?;
    paths.sort();
    let mut sources = Vec::new();
    for path in paths {
        let rel = path
            .strip_prefix(&root)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("reading {rel}: {e}"))?;
        sources.push((rel, text));
    }
    for rel in FILES {
        if !sources.iter().any(|(r, _)| r == rel) {
            return Err(format!(
                "the fence gate: {rel} is in FILES and is not in the checkout"
            ));
        }
    }
    let files = sources.len();
    let (problems, writers) = check(&sources);
    if problems.is_empty() {
        println!(
            "xtask: fence gate: of {files} files of the kernel, {writers} functions draw on the framebuffer, each in a file that may and listed, and each fences after its last draw and before every way out after a draw (TASKS item 274, W4)"
        );
        return Ok(());
    }
    Err(format!(
        "the fence gate (TASKS item 274, W4; developer-tools/xtask/src/fences.rs):\n  {}",
        problems.join("\n  ")
    ))
}

/// Every `.rs` file under `dir`, but those under a directory named `tests` (integration tests).
fn kernel_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) -> Result {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("reading {}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|e| format!("reading {}: {e}", dir.display()))?
            .path();
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n != "tests" && n != "target")
            {
                kernel_files(&path, out)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Every problem in `sources` (repository-relative path, text), and how many writers there are.
pub(crate) fn check(sources: &[(String, String)]) -> (Vec<String>, usize) {
    let mut problems = Vec::new();
    let mut writers = 0;
    let mut seen = vec![false; WRITERS.len()];
    for (rel, src) in sources {
        let tokens = lex::tokens(src);
        let tests = test_ranges(&tokens);
        for (name, line, body) in functions(&tokens, src, &tests) {
            let draws = draws(&tokens, body);
            if draws.is_empty() || !gets_the_framebuffer(&tokens, body) {
                continue;
            }
            writers += 1;
            if !FILES.contains(&rel.as_str()) {
                problems.push(format!(
                    "{rel}:{line}: `{name}` draws on the framebuffer (line {}) outside the files that may: draw in one of FILES, in a listed writer that fences",
                    lex::line_of(src, tokens[draws[0]].start)
                ));
                continue;
            }
            let Some(at) = WRITERS
                .iter()
                .position(|&(file, function, _)| file == rel && function == name)
            else {
                problems.push(format!(
                    "{rel}:{line}: `{name}` draws on the framebuffer (line {}) and is not listed: list it in WRITERS, with a fence after its last draw and before every way out after a draw",
                    lex::line_of(src, tokens[draws[0]].start)
                ));
                continue;
            };
            seen[at] = true;
            let fences = fences(&tokens, body);
            for exit in exits(&tokens, body) {
                let Some(&draw) = draws.iter().rev().find(|&&d| d < exit) else {
                    continue;
                };
                if !fences
                    .iter()
                    .any(|&f| draw < f && f < exit && on_the_way(&tokens, body.0, draw, f, exit))
                {
                    let how = if exit == body.1 {
                        "the end of the function".to_string()
                    } else {
                        format!(
                            "the way out at line {}",
                            lex::line_of(src, tokens[exit].start)
                        )
                    };
                    problems.push(format!(
                        "{rel}:{line}: `{name}` draws at line {} and reaches {how} with no `store_fence()` between",
                        lex::line_of(src, tokens[draw].start)
                    ));
                }
            }
        }
    }
    for (was, (file, function, _)) in seen.iter().zip(WRITERS) {
        if !was && sources.iter().any(|(rel, _)| rel == file) {
            problems.push(format!(
                "developer-tools/xtask/src/fences.rs: `{function}` in {file} is listed, but no such function there draws on the framebuffer: take it off the list"
            ));
        }
    }
    (problems, writers)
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

/// Whether the body `[open, close]` gets the framebuffer: a bare call of one of [`SOURCES`], or
/// `.get()` on one of [`STATICS`].
fn gets_the_framebuffer(tokens: &[Token<'_>], (open, close): (usize, usize)) -> bool {
    (open + 1..close).any(|i| {
        let t = &tokens[i];
        let called = tokens.get(i + 1).is_some_and(|n| n.is_punct('('));
        let bare = !tokens[i - 1].is_punct('.') && !tokens[i - 1].is_ident("fn");
        let source = called && bare && SOURCES.iter().any(|s| t.is_ident(s));
        let held = STATICS.iter().any(|s| t.is_ident(s))
            && tokens.get(i + 1).is_some_and(|n| n.is_punct('.'))
            && tokens.get(i + 2).is_some_and(|n| n.is_ident("get"));
        source || held
    })
}

/// Where the body `[open, close]` draws: a method call `.name(` of one of [`DRAWS`], a `write`
/// only with `&CURSOR` first.
fn draws(tokens: &[Token<'_>], (open, close): (usize, usize)) -> Vec<usize> {
    (open + 1..close)
        .filter(|&i| {
            let method = tokens[i - 1].is_punct('.')
                && tokens.get(i + 1).is_some_and(|n| n.is_punct('('))
                && !tokens.get(i + 2).is_some_and(|n| n.is_punct(')'))
                && DRAWS.iter().any(|d| tokens[i].is_ident(d));
            if !method {
                return false;
            }
            !tokens[i].is_ident("write")
                || (tokens.get(i + 2).is_some_and(|t| t.is_punct('&'))
                    && tokens.get(i + 3).is_some_and(|t| t.is_ident("CURSOR")))
        })
        .collect()
}

/// Where the body `[open, close]` calls `store_fence(`.
fn fences(tokens: &[Token<'_>], (open, close): (usize, usize)) -> Vec<usize> {
    (open + 1..close)
        .filter(|&i| {
            tokens[i].is_ident("store_fence") && tokens.get(i + 1).is_some_and(|n| n.is_punct('('))
        })
        .collect()
}

/// Whether the fence at `fence` lies on every way from the draw at `draw` to the way out at `exit`, as
/// far as blocks tell: no block in the body opened at `open` holds the fence and neither the draw nor
/// the way out, and is entered only sometimes ([`sometimes`]).
fn on_the_way(tokens: &[Token<'_>], open: usize, draw: usize, fence: usize, exit: usize) -> bool {
    let mut depth = 0;
    for i in (open + 1..fence).rev() {
        if tokens[i].is_punct('}') {
            depth += 1;
        } else if tokens[i].is_punct('{') {
            if depth > 0 {
                depth -= 1;
                continue;
            }
            // A block that holds the fence. If it holds the draw, so does every block around it.
            if i < draw {
                return true;
            }
            let holds_exit = lex::closing(tokens, i).is_none_or(|close| exit < close);
            if !holds_exit && sometimes(tokens, open, i) {
                return false;
            }
        }
    }
    true
}

/// Whether the block opened at `brace` is entered only sometimes: what comes before it in its
/// statement or expression, back to a `;`, `,`, brace or open bracket, names `if`, `else`,
/// `match`, `while`, `for` or `loop`, or ends a closure's parameters or a `match` arm (`|`, `=>`).
fn sometimes(tokens: &[Token<'_>], open: usize, brace: usize) -> bool {
    let mut depth = 0i32;
    for i in (open + 1..brace).rev() {
        let t = &tokens[i];
        if t.is_punct(')') || t.is_punct(']') {
            depth += 1;
            continue;
        }
        if t.is_punct('(') || t.is_punct('[') {
            if depth == 0 {
                return false;
            }
            depth -= 1;
            continue;
        }
        if depth > 0 {
            continue;
        }
        if t.is_punct(';') || t.is_punct(',') || t.is_punct('{') || t.is_punct('}') {
            return false;
        }
        let arm = t.is_punct('>') && i > 0 && tokens[i - 1].is_punct('=');
        if arm
            || t.is_punct('|')
            || ["if", "else", "match", "while", "for", "loop"]
                .iter()
                .any(|k| t.is_ident(k))
        {
            return true;
        }
    }
    false
}

/// The ways out of the body `[open, close]`: each `return` and `?`, and its closing brace.
fn exits(tokens: &[Token<'_>], (open, close): (usize, usize)) -> Vec<usize> {
    (open + 1..close)
        .filter(|&i| tokens[i].is_ident("return") || tokens[i].is_punct('?'))
        .chain([close])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(rel: &str, src: &str) -> (String, String) {
        (rel.to_string(), src.to_string())
    }

    /// Every listed writer, drawing once and fencing, so a fixture is whole.
    fn listed() -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for (path, function, _) in WRITERS {
            let text = format!(
                "fn {function}() {{\n    let Some((s, mut m)) = screen() else {{ return; }};\n    s.clear(&CURSOR, &mut m);\n    crate::cpu::store_fence();\n}}\n"
            );
            match out.iter_mut().find(|(rel, _)| rel == path) {
                Some((_, src)) => src.push_str(&text),
                None => out.push(file(path, &text)),
            }
        }
        out
    }

    fn with(rel: &str, function: &str, body: &str) -> Vec<(String, String)> {
        let mut out = listed();
        let at = out.iter().position(|(r, _)| r == rel).unwrap();
        let old = out[at]
            .1
            .split_inclusive("}\n")
            .find(|f| f.starts_with(&format!("fn {function}()")))
            .unwrap()
            .to_string();
        out[at].1 = out[at].1.replace(&old, body);
        out
    }

    #[test]
    fn every_listed_writer_fencing_passes() {
        let (problems, writers) = check(&listed());
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(writers, WRITERS.len());
    }

    /// C274-1's shape on the host: a writer with its fence removed fails.
    #[test]
    fn a_writer_without_its_fence_fails() {
        let body = "fn paint_section() {\n    let Some((s, m)) = screen() else { return; };\n    s.paint(&m);\n    note();\n}\n";
        let (problems, _) = check(&with("framekernel/src/console.rs", "paint_section", body));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("`paint_section` draws at line")
                && problems[0].contains("the end of the function")
        );
    }

    /// A way out after a draw needs its own fence: the alpha's `blank` that fails, and a `?`.
    #[test]
    fn a_way_out_after_a_draw_needs_a_fence() {
        let early = "fn draw() {\n    let Some(&(s, mut m)) = PAGE.get() else { return; };\n    if !s.blank(&mut m) {\n        return;\n    }\n    s.put(&mut m);\n    crate::cpu::store_fence();\n}\n";
        let (problems, _) = check(&with("framekernel/src/alpha.rs", "draw", early));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("the way out at line"));
        let fenced = early.replace(
            "        return;\n    }\n    s.put",
            "        crate::cpu::store_fence();\n        return;\n    }\n    s.put",
        );
        assert_eq!(
            check(&with("framekernel/src/alpha.rs", "draw", &fenced)).0,
            Vec::<String>::new()
        );
        let question = "fn lend_display() -> Result<(), E> {\n    let m = memory()?;\n    m.clear(0, 4);\n    m.check()?;\n    crate::cpu::store_fence();\n    Ok(())\n}\n";
        let (problems, _) = check(&with(
            "framekernel/src/display.rs",
            "lend_display",
            question,
        ));
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    /// A drawing function that is not listed fails, and so does a listed one that no longer draws;
    /// a UART `write`, a `clear()` with no arguments, a check of the screen and test code are not
    /// draws.
    #[test]
    fn the_list_is_complete_and_not_stale() {
        let mut tree = listed();
        tree[1].1.push_str("fn scroll() {\n    if let Some((s, mut m)) = screen() {\n        s.copy(&mut m);\n        crate::cpu::store_fence();\n    }\n}\n");
        tree[1].1.push_str("fn uart(&mut self) {\n    if screen().is_some() {\n        self.write(REG, 1);\n    }\n}\n");
        tree[1]
            .1
            .push_str("fn empty(&mut self) {\n    let Some(s) = screen() else {\n        self.backlog.clear();\n        return;\n    };\n    self.tx.clear();\n}\n");
        tree[1].1.push_str("#[cfg(test)]\nmod tests {\n    fn t() { let (s, mut m) = screen().unwrap(); s.clear(&CURSOR, &mut m); }\n}\n");
        let (problems, _) = check(&tree);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("`scroll`") && problems[0].contains("is not listed"));
        let stale = with(
            "framekernel/src/console.rs",
            "draw",
            "fn draw() {\n    crate::cpu::store_fence();\n}\n",
        );
        let (problems, _) = check(&stale);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("take it off the list"));
    }

    /// The checkout itself passes: what `cargo xtask check` runs.
    /// R274-4 of the review: a fence in one arm of an `if`, or in a loop's body after the draw, is not on
    /// every way out; one in a plain block, or in the same arm or closure as the draw, is.
    #[test]
    fn a_fence_entered_only_sometimes_does_not_count() {
        let start = "fn paint_section() {\n    let Some((s, m)) = screen() else { return; };\n    s.paint(&m);\n";
        for (shape, passes) in [
            ("    if busy() { crate::cpu::store_fence(); }\n}\n", false),
            (
                "    if busy() { note(); } else { crate::cpu::store_fence(); }\n}\n",
                false,
            ),
            (
                "    for _ in 0..n() { crate::cpu::store_fence(); }\n}\n",
                false,
            ),
            (
                "    match n() { 0 => crate::cpu::store_fence(), _ => {} }\n}\n",
                false,
            ),
            ("    run(|| { crate::cpu::store_fence(); });\n}\n", false),
            ("    { crate::cpu::store_fence(); }\n}\n", true),
            (
                "    if busy() { crate::cpu::store_fence(); return; }\n    crate::cpu::store_fence();\n}\n",
                true,
            ),
        ] {
            let body = format!("{start}{shape}");
            let (problems, _) = check(&with("framekernel/src/console.rs", "paint_section", &body));
            assert_eq!(problems.is_empty(), passes, "{shape}: {problems:?}");
        }
        let inside = "fn paint_section() {\n    run(|| {\n        let Some((s, m)) = screen() else { return; };\n        s.paint(&m);\n        if busy() { note(); }\n        crate::cpu::store_fence();\n    });\n}\n";
        let (problems, _) = check(&with("framekernel/src/console.rs", "paint_section", inside));
        assert_eq!(problems, Vec::<String>::new());
    }

    /// The list is closed: a writer in a file that is not one of FILES fails, whether it gets the
    /// framebuffer bare or by a path; one that only reads it does not.
    #[test]
    fn a_writer_outside_the_files_fails() {
        for source in [
            "display::memory()",
            "super::screen()",
            "crate::display::memory()",
        ] {
            let mut sources = listed();
            sources.push(file(
                "framekernel/src/elsewhere.rs",
                &format!("fn shade() {{\n    let m = {source}.unwrap();\n    m.clear(0, 4);\n    crate::cpu::store_fence();\n}}\n"),
            ));
            let (problems, _) = check(&sources);
            assert_eq!(problems.len(), 1, "{source}: {problems:?}");
            assert!(
                problems[0].contains("outside the files that may"),
                "{problems:?}"
            );
        }
        let mut sources = listed();
        sources.push(file(
            "framekernel/src/frame_proof.rs",
            "fn compare() -> bool {\n    display::memory().is_ok_and(|m| m.read(0) == Some(0))\n}\n",
        ));
        assert_eq!(check(&sources).0, Vec::<String>::new());
    }

    #[test]
    fn the_checkout_passes() {
        gate().unwrap();
    }
}
