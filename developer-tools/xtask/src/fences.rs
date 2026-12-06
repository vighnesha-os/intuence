//! `cargo xtask check`'s gate on the framebuffer's writers (TASKS item 274, W4; ADR-0021
//! Amendment 1, the fence rule). The kernel maps the framebuffer write-combining, so what a writer
//! drew can wait in its processor's write-combining buffers, unordered with what comes after (Intel
//! SDM 325384-093 Vol. 3A §14.3.1; AMD APM Vol. 2 §7.5.2). So every writer fences, with
//! `cpu::store_fence()` (SFENCE), before it releases the console's lock, before a hand-over and
//! before a halt.
//!
//! The gate lists the writers, as the unsafe gate lists files. A writer is a function of one of
//! [`FILES`] that gets the framebuffer (one of [`SOURCES`]) and draws on it (one of [`DRAWS`]).
//! Every writer must be listed in [`WRITERS`], and every listed function must still be a writer.
//! Each must call `store_fence()` after its last draw, and between each draw and every `return` or
//! `?` that follows it: so every way out after a draw passes a fence.
//!
//! It reads tokens (`lex`), so a name in a comment or a string does not count. What it cannot see:
//! - the order at run time: a fence textually after a draw inside a loop is taken as covering it,
//!   and a `continue` back to a draw is not a way out;
//! - a draw through another name, or a framebuffer got another way than [`SOURCES`];
//! - the display's holder, a program, which the kernel cannot hold to a rule: the shootdown that
//!   takes the display back fences on every processor that answers it (W1, in `tlb.rs`);
//! - code outside [`FILES`], and a function nested inside another (it counts as part of the outer).

use crate::lex::{self, Kind, Token};
use crate::per_cpu::{in_ranges, test_ranges};
use crate::{Result, repo_root};

/// The files that draw on the framebuffer.
pub(crate) const FILES: &[&str] = &[
    "framekernel/src/alpha.rs",
    "framekernel/src/console.rs",
    "framekernel/src/display.rs",
];

/// How a function gets the framebuffer to draw on: a bare call of one of these (`screen()`, the
/// console's; `drawn_on(`, the alpha's surface; `memory()`, the display's own mapping), or `.get()`
/// on one of [`STATICS`].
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
    let mut sources = Vec::new();
    for rel in FILES {
        let text =
            std::fs::read_to_string(root.join(rel)).map_err(|e| format!("reading {rel}: {e}"))?;
        sources.push(((*rel).to_string(), text));
    }
    let (problems, writers) = check(&sources);
    if problems.is_empty() {
        println!(
            "xtask: fence gate: {writers} functions draw on the framebuffer, each listed, and each fences after its last draw and before every way out after a draw (TASKS item 274, W4)"
        );
        return Ok(());
    }
    Err(format!(
        "the fence gate (TASKS item 274, W4; developer-tools/xtask/src/fences.rs):\n  {}",
        problems.join("\n  ")
    ))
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
                if !fences.iter().any(|&f| draw < f && f < exit) {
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
        let bare = !tokens[i - 1].is_punct('.')
            && !tokens[i - 1].is_punct(':')
            && !tokens[i - 1].is_ident("fn");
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
    #[test]
    fn the_checkout_passes() {
        gate().unwrap();
    }
}
