//! `cargo xtask check`'s gate on the kernel's writes to the x2APIC's interrupt command register
//! (TASKS item 281). A WRMSR to an x2APIC register is not serializing: it may complete before the
//! stores in front of it are globally visible (Intel SDM 325384-093 Vol. 3A §13.12.3; AMD APM Vol. 2
//! r3.46 §16.11.2), so an IPI could reach its destination before what it announces does. The
//! kernel writes the ICR in one place, `X2Apic::send_ipi` in `intuence-frame`'s `timer.rs`, which
//! runs MFENCE, LFENCE and the WRMSR in one assembly block. A second place that wrote the ICR
//! without them would undo it, so the gate holds both.
//!
//! What it checks, in every Rust file under `framekernel/`, test code included:
//! 1. `timer.rs` defines `const X2APIC_ICR: u32 = 0x830;`, once.
//! 2. `send_ipi`'s body holds one assembly block, and calls `wrmsr` nowhere outside it: the
//!    block's templates are `"mfence"`, `"lfence"` and `"wrmsr"`, in that order and nothing more;
//!    ECX is `X2APIC_ICR`; and its options say neither `nomem` nor `readonly`, so the compiler
//!    keeps the memory accesses in front of it there.
//! 3. `X2APIC_ICR` is named nowhere but its definition and that block, in any file.
//! 4. No other integer literal has the value 830H, however it is written (hexadecimal, decimal,
//!    octal or binary, with underscores or a suffix), so no other code names the register by
//!    number.
//! 5. No string argument of an `asm!`, `global_asm!` or `naked_asm!` holds a number whose value
//!    is 830H, read as the assembler reads it (`0x830`, `$0x830`, `830h`, `2096`, and binary or
//!    octal written either way), so no assembly loads the register's number into ECX itself.
//!
//! It reads tokens (`lex`), so a name in a comment, or a string that is not assembly, does not
//! count. What it cannot see:
//! - a register number made by arithmetic (`0x800 + 0x30`, in Rust or in the assembly's text), read
//!   from memory, or passed into assembly as an operand from a value it cannot read;
//! - the x2APIC's SELF IPI register (83FH), which the kernel does not use, and whose interrupt
//!   stays on the processor that wrote what it announces;
//! - the xAPIC's memory-mapped ICR, which the kernel never uses: it sends IPIs only in x2APIC mode,
//!   and a note in §13.12.3 (p. 13-42) says that reads and writes of the xAPIC's memory-mapped
//!   interface, which software maps uncached, serialize;
//! - code outside `framekernel/`: the loader sends no IPI, and programs cannot run WRMSR.

use crate::lex::{self, Kind, Token};
use crate::{Result, collect_files, repo_root};

/// Every crate of the kernel is under it.
const ROOT: &str = "framekernel";
/// The one file that may name the register.
const TIMER: &str = "framekernel/frame/src/timer.rs";
/// The register's constant.
const ICR: &str = "X2APIC_ICR";
/// Its MSR number.
const ICR_MSR: u128 = 0x830;
/// The block's templates, in order.
const TEMPLATES: [&str; 3] = ["mfence", "lfence", "wrmsr"];
/// Options that would let the compiler move memory accesses past the block.
const NO_MEMORY: [&str; 2] = ["nomem", "readonly"];
/// The macros whose string arguments are assembly.
const ASSEMBLY: [&str; 3] = ["asm", "global_asm", "naked_asm"];

/// Runs the gate on the checkout.
pub(crate) fn gate() -> Result {
    let root = repo_root();
    let mut files = Vec::new();
    collect_files(
        &root.join(ROOT),
        &|_| false,
        &|name| name.ends_with(".rs"),
        &mut files,
    )
    .map_err(|e| format!("reading {ROOT}: {e}"))?;
    let mut sources = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("reading {rel}: {e}"))?;
        sources.push((rel, text));
    }
    let problems = check(&sources);
    if problems.is_empty() {
        println!(
            "xtask: icr gate: in {} files under {ROOT}/, the x2APIC's ICR (MSR 830H) is written only by `X2Apic::send_ipi`, in one block of MFENCE, LFENCE and WRMSR, and named nowhere else (TASKS item 281)",
            sources.len()
        );
        return Ok(());
    }
    Err(format!(
        "the ICR gate (TASKS item 281; developer-tools/xtask/src/icr.rs):\n  {}",
        problems.join("\n  ")
    ))
}

/// The value of an integer literal, or `None` for a float or a literal it does not know.
fn value(text: &str) -> Option<u128> {
    let digits: String = text.chars().filter(|&c| c != '_').collect();
    let (radix, body) = match digits.get(..2) {
        Some("0x") => (16, &digits[2..]),
        Some("0o") => (8, &digits[2..]),
        Some("0b") => (2, &digits[2..]),
        _ => (10, digits.as_str()),
    };
    let end = body
        .find(|c: char| !c.is_digit(radix))
        .unwrap_or(body.len());
    let (number, suffix) = body.split_at(end);
    let known = [
        "", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
    ];
    if number.is_empty() || !known.contains(&suffix) {
        return None;
    }
    u128::from_str_radix(number, radix).ok()
}

/// The value of one word of assembly that begins with a digit, as the assembler reads it: `0x`
/// or an `h` after it for hexadecimal, `0b` or a `b` after it for binary, an `o` or `q` after it
/// or a leading `0` for octal, and decimal otherwise. `None` where it is not a number in that
/// base, such as `2f`, a reference to the label `2` ahead.
fn number(word: &str) -> Option<u128> {
    let lower = word.to_ascii_lowercase();
    let (radix, digits) = if let Some(rest) = lower.strip_prefix("0x") {
        (16, rest)
    } else if let Some(rest) = lower.strip_suffix('h') {
        (16, rest)
    } else if let Some(rest) = lower.strip_prefix("0b") {
        (2, rest)
    } else if let Some(rest) = lower.strip_suffix('b') {
        (2, rest)
    } else if let Some(rest) = lower.strip_suffix(['o', 'q']) {
        (8, rest)
    } else if let Some(rest) = lower.strip_prefix('0').filter(|rest| !rest.is_empty()) {
        (8, rest)
    } else {
        (10, lower.as_str())
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    u128::from_str_radix(digits, radix).ok()
}

/// The values of the numbers in a piece of assembly text: every word, between characters that
/// are not letters or digits, that begins with a digit and is a number ([`number`]).
fn immediates(assembly: &str) -> Vec<u128> {
    assembly
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .filter_map(number)
        .collect()
}

/// The indices of the string tokens that are arguments of an assembly macro ([`ASSEMBLY`]).
fn assembly_strings(tokens: &[Token<'_>]) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let called = ASSEMBLY.iter().any(|name| token.is_ident(name))
            && tokens.get(i + 1).is_some_and(|t| t.is_punct('!'))
            && tokens
                .get(i + 2)
                .is_some_and(|t| lex::bracket(t) == Some(1));
        if !called {
            continue;
        }
        let end = lex::closing(tokens, i + 2).unwrap_or(tokens.len());
        out.extend((i + 3..end).filter(|&j| matches!(tokens[j].kind, Kind::Str { .. })));
    }
    out
}

/// The arguments of the macro call whose opening bracket is at `open`, split at its top-level
/// commas: each as the range of its tokens.
fn arguments(tokens: &[Token<'_>], open: usize, close: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut from = open + 1;
    for (i, token) in tokens.iter().enumerate().take(close).skip(open + 1) {
        depth += lex::bracket(token).unwrap_or(0);
        if depth == 0 && token.is_punct(',') {
            out.push((from, i));
            from = i + 1;
        }
    }
    if from < close {
        out.push((from, close));
    }
    out
}

/// The tokens' texts, joined by spaces, a string literal in its quotes: how the gate compares an
/// operand with what it must be.
fn text(tokens: &[Token<'_>]) -> String {
    tokens
        .iter()
        .map(|t| match t.kind {
            Kind::Str { .. } => format!("\"{}\"", t.text),
            _ => t.text.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What is wrong in `send_ipi`'s body, the tokens `open..=close` of `timer.rs`, and the index of
/// the one place in it that may name the register.
fn check_send_ipi(tokens: &[Token<'_>], open: usize, close: usize) -> (Vec<String>, Option<usize>) {
    let mut problems = Vec::new();
    let blocks: Vec<usize> = (open..close)
        .filter(|&i| {
            tokens[i].is_ident("asm")
                && tokens.get(i + 1).is_some_and(|t| t.is_punct('!'))
                && tokens.get(i + 2).is_some_and(|t| t.is_punct('('))
        })
        .collect();
    let &[at] = blocks.as_slice() else {
        problems.push(format!(
            "`send_ipi` must hold one `asm!` block, of MFENCE, LFENCE and WRMSR; it holds {}",
            blocks.len()
        ));
        return (problems, None);
    };
    let Some(end) = lex::closing(tokens, at + 2) else {
        problems.push("`send_ipi`'s `asm!` block is not closed".to_string());
        return (problems, None);
    };
    let arguments = arguments(tokens, at + 2, end);
    let templates: Vec<&str> = arguments
        .iter()
        .take_while(|&&(a, b)| b == a + 1 && matches!(tokens[a].kind, Kind::Str { .. }))
        .map(|&(a, _)| tokens[a].text.trim())
        .collect();
    if templates != TEMPLATES {
        problems.push(format!(
            "`send_ipi`'s block must be `\"mfence\", \"lfence\", \"wrmsr\"` and nothing more, so that the WRMSR to the ICR waits for every store before it (SDM §13.12.3, APM §16.11.2); it is {templates:?}"
        ));
    }
    let mut named = None;
    let mut ecx = false;
    for &(a, b) in &arguments[templates.len()..] {
        let operand = &tokens[a..b];
        let said = text(operand);
        if said.starts_with("in ( \"ecx\" )") {
            ecx = true;
            if said == format!("in ( \"ecx\" ) {ICR}") {
                named = Some(a + 4);
            } else {
                problems.push(format!(
                    "`send_ipi`'s block must take ECX from `{ICR}`; it takes `{said}`"
                ));
            }
        }
        if operand.first().is_some_and(|t| t.is_ident("options")) {
            for word in NO_MEMORY {
                if operand.iter().any(|t| t.is_ident(word)) {
                    problems.push(format!(
                        "`send_ipi`'s block says `{word}`, which lets the compiler move memory accesses past the fence"
                    ));
                }
            }
        }
    }
    if !ecx {
        problems.push(format!("`send_ipi`'s block has no `in(\"ecx\") {ICR}`"));
    }
    let outside: Vec<usize> = (open..close)
        .filter(|&i| !(at..=end).contains(&i) && tokens[i].is_ident("wrmsr"))
        .collect();
    if !outside.is_empty() {
        problems.push("`send_ipi` calls `wrmsr` outside its block".to_string());
    }
    (problems, named)
}

/// The gate's findings for `sources`, each a (repository-relative path, text) pair.
fn check(sources: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut defined = 0;
    let mut found_send_ipi = false;
    for (rel, source) in sources {
        let tokens = lex::tokens(source);
        let line = |i: usize| lex::line_of(source, tokens[i].start);
        // The definition and the block's operand, in `timer.rs` alone.
        let mut allowed = Vec::new();
        if rel == TIMER {
            for (i, window) in tokens.windows(7).enumerate() {
                let words: Vec<&str> = window.iter().map(|t| t.text).collect();
                if words == ["const", ICR, ":", "u32", "=", "0x830", ";"] {
                    defined += 1;
                    allowed.extend([i + 1, i + 5]);
                }
            }
            let sends: Vec<usize> = (0..tokens.len())
                .filter(|&i| {
                    tokens[i].is_ident("fn")
                        && tokens.get(i + 1).is_some_and(|t| t.is_ident("send_ipi"))
                })
                .collect();
            if let &[at] = sends.as_slice() {
                found_send_ipi = true;
                let open = (at..tokens.len()).find(|&i| tokens[i].is_punct('{'));
                match open.and_then(|open| Some((open, lex::closing(&tokens, open)?))) {
                    Some((open, close)) => {
                        let (found, named) = check_send_ipi(&tokens, open, close);
                        problems.extend(
                            found
                                .into_iter()
                                .map(|p| format!("{rel}:{}: {p}", line(at))),
                        );
                        allowed.extend(named);
                    }
                    None => problems.push(format!("{rel}:{}: `send_ipi` has no body", line(at))),
                }
            } else {
                problems.push(format!(
                    "{rel}: `fn send_ipi` must be defined once; it is defined {} times",
                    sends.len()
                ));
            }
        }
        for (i, token) in tokens.iter().enumerate() {
            if allowed.contains(&i) {
                continue;
            }
            let names = matches!(token.kind, Kind::Ident | Kind::RawIdent) && token.text == ICR;
            if names {
                problems.push(format!(
                    "{rel}:{}: `{ICR}` is named outside its definition and `send_ipi`'s block: only `X2Apic::send_ipi` may write the ICR",
                    line(i)
                ));
            }
            if token.kind == Kind::Number && value(token.text) == Some(ICR_MSR) {
                problems.push(format!(
                    "{rel}:{}: `{}` is the ICR's MSR number (830H): only `X2Apic::send_ipi` may write the ICR, through `{ICR}`",
                    line(i),
                    token.text
                ));
            }
        }
        for i in assembly_strings(&tokens) {
            let token = &tokens[i];
            let assembly = match token.kind {
                Kind::Str { raw: false } => {
                    lex::unescape(token.text).unwrap_or_else(|| token.text.to_string())
                }
                _ => token.text.to_string(),
            };
            if immediates(&assembly).contains(&ICR_MSR) {
                problems.push(format!(
                    "{rel}:{}: the assembly `{}` holds 830H, the ICR's MSR number: only `X2Apic::send_ipi` may write the ICR, through `{ICR}`",
                    line(i),
                    assembly.trim()
                ));
            }
        }
    }
    if defined != 1 {
        problems.push(format!(
            "{TIMER}: `const {ICR}: u32 = 0x830;` must be there once; it is there {defined} times"
        ));
    }
    if !found_send_ipi && !sources.iter().any(|(rel, _)| rel == TIMER) {
        problems.push(format!("{TIMER} is missing"));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
use core::arch::asm;
impl X2Apic {
    pub unsafe fn send_ipi(&self, destination: u32, command: u32) {
        let value = (u64::from(destination) << 32) | u64::from(command & 0xF_FFFF);
        // X2APIC_ICR in a comment, and 0x830, do not count.
        unsafe {
            asm!(
                "mfence",
                "lfence",
                "wrmsr",
                in("ecx") X2APIC_ICR,
                in("eax") value as u32,
                in("edx") (value >> 32) as u32,
                options(nostack),
            );
        }
    }
}
const X2APIC_ICR: u32 = 0x830;
const OTHER: &str = "X2APIC_ICR 0x830";
"#;

    fn run(timer: &str, other: &str) -> Vec<String> {
        check(&[
            (TIMER.to_string(), timer.to_string()),
            ("framekernel/src/sched.rs".to_string(), other.to_string()),
        ])
    }

    #[test]
    fn the_kernels_one_fenced_write_passes() {
        assert_eq!(
            run(GOOD, "fn f() { let x = 0x831; let y = 2095; }"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_block_without_its_lfence_or_out_of_order_fails() {
        for (from, to) in [
            ("\"lfence\",\n", ""),
            ("\"mfence\",\n", ""),
            (
                "\"mfence\",\n                \"lfence\",",
                "\"lfence\",\n                \"mfence\",",
            ),
            ("\"wrmsr\",", "\"wrmsr\",\n                \"nop\","),
            ("\"mfence\",", "\"sfence\","),
        ] {
            assert_eq!(GOOD.matches(from).count(), 1, "{from:?}");
            let problems = run(&GOOD.replacen(from, to, 1), "");
            assert!(
                problems.len() == 1
                    && problems[0].contains("must be `\"mfence\", \"lfence\", \"wrmsr\"`"),
                "{from:?}: {problems:?}"
            );
        }
    }

    #[test]
    fn a_block_that_frees_the_compiler_or_takes_another_register_fails() {
        for (from, to, says) in [
            (
                "options(nostack)",
                "options(nomem, nostack)",
                "says `nomem`",
            ),
            (
                "options(nostack)",
                "options(readonly, nostack)",
                "says `readonly`",
            ),
            (
                "in(\"ecx\") X2APIC_ICR",
                "in(\"ecx\") 0x80B_u32",
                "must take ECX",
            ),
        ] {
            let problems = run(&GOOD.replacen(from, to, 1), "");
            assert!(
                problems.iter().any(|p| p.contains(says)),
                "{to}: {problems:?}"
            );
        }
        let two = GOOD.replacen(
            "unsafe {\n            asm!",
            "unsafe { asm!(\"lfence\") };\n        unsafe {\n            asm!",
            1,
        );
        assert!(
            run(&two, "")
                .iter()
                .any(|p| p.contains("must hold one `asm!` block"))
        );
        let beside = GOOD.replacen(
            "unsafe {\n            asm!",
            "unsafe { wrmsr(1, 0) };\n        unsafe {\n            asm!",
            1,
        );
        assert!(
            run(&beside, "")
                .iter()
                .any(|p| p.contains("calls `wrmsr` outside its block"))
        );
    }

    #[test]
    fn the_register_written_or_named_anywhere_else_fails() {
        for other in [
            "unsafe fn f() { crate::cpu::wrmsr(0x830, 0) }",
            "const ICR: u32 = 0x0830;",
            "const ICR: u32 = 0x830_u32;",
            "const ICR: u32 = 2096;",
            "const ICR: u32 = 2_096u32;",
            "const ICR: u32 = 0o4060;",
            "const ICR: u32 = 0b1000_0011_0000;",
            "use crate::timer::X2APIC_ICR as Icr;",
        ] {
            let problems = run(GOOD, other);
            assert!(
                problems.len() == 1 && problems[0].starts_with("framekernel/src/sched.rs:1: "),
                "{other}: {problems:?}"
            );
        }
        let twice = GOOD.replacen(
            "const OTHER",
            "const AGAIN: u32 = X2APIC_ICR;\nconst OTHER",
            1,
        );
        assert_eq!(run(&twice, "").len(), 1);
    }

    #[test]
    fn the_register_in_assembly_text_fails() {
        for other in [
            r#"core::arch::global_asm!("movl $0x830, %ecx", "wrmsr");"#,
            r#"fn f() { unsafe { asm!("mov ecx, 0x830", "wrmsr") } }"#,
            r#"fn f() { unsafe { asm!("mov ecx, 830h", "wrmsr") } }"#,
            r#"fn f() { unsafe { asm!("mov ecx, 0830H") } }"#,
            r#"fn f() { unsafe { asm!("mov ecx, 2096") } }"#,
            r#"fn f() { unsafe { asm!("movl $0X830, %ecx") } }"#,
            r#"fn f() { unsafe { asm!("mov ecx, 04060") } }"#,
            r#"fn f() { unsafe { asm!("mov ecx, 4060o") } }"#,
            r#"fn f() { unsafe { asm!("mov ecx, 0b100000110000") } }"#,
            r#"fn f() { unsafe { asm!("mov ecx, 100000110000b") } }"#,
            r#"fn f() { unsafe { asm!("nop
mov ecx,
0x830") } }"#,
            r#"fn f() { unsafe { asm!(r"mov ecx, 0x830") } }"#,
            r#"extern "C" fn f() { core::arch::naked_asm!("mov ecx, 0x830; wrmsr") }"#,
        ] {
            let problems = run(GOOD, other);
            assert!(
                problems.len() == 1
                    && problems[0].starts_with("framekernel/src/sched.rs:1: the assembly"),
                "{other}: {problems:?}"
            );
        }
        // Other numbers and label references in assembly, and 830H in a string that is not
        // assembly, pass.
        assert_eq!(
            run(
                GOOD,
                r#"global_asm!("1: movl $0x831, %ecx", "jmp 1b", "jz 2f", "movq 0x1038(%rbx), %rax", "shl rax, 0x8"); const S: &str = "0x830";"#
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn assembly_numbers_are_read_as_the_assembler_reads_them() {
        assert_eq!(immediates("movl $0x830, %ecx"), [0x830]);
        assert_eq!(immediates("mov ecx, 830h"), [0x830]);
        assert_eq!(immediates("movq 0x1038(%rbx), %rax"), [0x1038]);
        assert_eq!(immediates("jmp 1b"), [1]);
        assert_eq!(immediates("jz 2f"), Vec::<u128>::new());
        assert_eq!(immediates("mov r8, xmm0"), Vec::<u128>::new());
        assert_eq!(number("0b"), None);
        assert_eq!(number("0"), Some(0));
        assert_eq!(number("0830"), None);
        assert_eq!(number("17q"), Some(0o17));
    }

    #[test]
    fn a_missing_definition_or_send_ipi_fails() {
        assert!(
            run(&GOOD.replacen("0x830;", "0x831;", 1), "")
                .iter()
                .any(|p| p.contains("must be there once"))
        );
        assert!(
            run(&GOOD.replacen("fn send_ipi", "fn send_it", 1), "")
                .iter()
                .any(|p| p.contains("must be defined once"))
        );
        assert!(!check(&[]).is_empty());
    }

    #[test]
    fn literals_are_read_by_value() {
        assert_eq!(value("0x830"), Some(0x830));
        assert_eq!(value("0x8_30usize"), Some(0x830));
        assert_eq!(value("2096i64"), Some(2096));
        assert_eq!(value("1.5"), None);
        assert_eq!(value("1e3"), None);
        assert_eq!(value("0xFF_u8"), Some(255));
    }
}
