//! `cargo xtask tsa-gate`: the kernel's VERW against the Transient Scheduler Attacks stands where
//! ADR-0017 Amendment 3 puts it, in the exact sequences it allows (decision item 482; TASKS item
//! 272). Part of `cargo xtask check`.
//!
//! It reads every Rust file under `framekernel/`, test code included, with xtask's lexer, and
//! takes the template strings of every `asm!`, `naked_asm!` and `global_asm!`, whatever its
//! delimiter, in order. It reads them as the assembler does, as `asmflags` and `mnemonics` do: it
//! decodes each string's escapes first, splits it at line breaks and `;`, takes each label apart
//! from the instruction after it, and lowercases the instructions. An argument it cannot read
//! (`concat!`, a macro's fragment, an escape it does not know) is refused, never put aside (the
//! review of TASKS item 272, its first finding). It holds:
//!
//! 1. **One return to ring 3.** IRETQ appears in one block only, `cpu.rs`'s trap exit, and that
//!    block ends with [`EXIT`] exactly: the word's test, the ring's and the vector's before the
//!    `add rsp, 16`, and in each path that executes VERW nothing between it and the IRETQ but
//!    SWAPGS (condition E). None of [`FORBIDDEN`] exists, the other ways out to ring 3 (SYSRET,
//!    SYSEXIT, the other IRETs, the far returns, FRED's ERETU and ERETS, the VM entries) and into
//!    a wait (MONITOR, MWAIT, MONITORX, MWAITX, TPAUSE, UMWAIT): when one is built, this gate
//!    must hold it too (condition G; the review's second finding).
//! 2. **A VERW before every HLT,** in one of [`HALTS`]: interrupts off, the word's test, the VERW,
//!    and an STI, if any, right before its HLT (condition D); or the start-up page's park loop,
//!    whose VERW runs whatever the word says (condition G).
//! 3. **In a block with a HLT, every STI is right before a HLT** (condition D): an STI before the
//!    VERW would let an interrupt in before the HLT and lose its wake-up.
//! 4. **Two forms of VERW only:** of the kernel's selector, RIP-relative, in a block that binds
//!    `selector` to `VERW_SELECTOR`; and the park loop's, of the word in its own page that holds
//!    the kernel's data selector. A block that tests the word binds `tsa` to `TSA_VERW`.
//! 5. **No `preserves_flags`** on a block with a VERW: VERW writes ZF (decision item 110).
//!
//! What it cannot see: that the word is decided as the amendment says (`speculation.rs`'s host
//! tests hold that), or that VERW clears anything (no run can show it).

use crate::lex::{self, Kind, Token};
use crate::{Result, collect_files, repo_root};

/// The tree the gate reads.
const ROOT: &str = "framekernel";
/// The file of the trap exit, `cpu::halt` and the idle functions.
const CPU: &str = "framekernel/frame/src/cpu.rs";
/// The file of the start-up page's park loop.
const SMP: &str = "framekernel/frame/src/smp.rs";
/// The kernel's VERW.
const VERW: &str = "verw word ptr [rip + {selector}]";
/// The park loop's VERW.
const VERW_PARK: &str = "verw intuence_ap_trampoline_selector(%rip)";
/// The word's test.
const TEST: &str = "cmp byte ptr [rip + {tsa}], 0";
/// How the trap exit ends, from the word's test on, after its registers are restored.
const EXIT: [&str; 27] = [
    TEST,
    "je 5f",
    "test byte ptr [rsp + 24], 3",
    "jnz 6f",
    "cmp qword ptr [rsp], 2",
    "je 7f",
    "cmp qword ptr [rsp], 18",
    "je 7f",
    "5:",
    "add rsp, 16",
    "test byte ptr [rsp + 8], 3",
    "jz 4f",
    "swapgs",
    "4:",
    "iretq",
    "int3",
    "6:",
    "add rsp, 16",
    VERW,
    "swapgs",
    "iretq",
    "int3",
    "7:",
    "add rsp, 16",
    VERW,
    "iretq",
    "int3",
];
/// The sequences that may end in a HLT.
const HALTS: [&[&str]; 3] = [
    &["cli", TEST, "je 2f", VERW, "2:", "hlt"],
    &["cli", TEST, "je 2f", VERW, "2:", "sti", "hlt"],
    &["cli", VERW_PARK, "hlt"],
];
/// The kernel's one far return: after `lgdt`, `cpu::init` reloads CS with the kernel's own code
/// selector and returns to the next instruction, so it never leaves ring 0. It must stay in `CPU`,
/// stay this sequence, and push `code = in(reg) u64::from(KERNEL_CODE)`: a far return that pushed a
/// selector of ring 3 would be a way out to it.
const RELOAD: [&str; 6] = [
    "push {code}",
    "lea {tmp}, [rip + 2f]",
    "push {tmp}",
    "retfq",
    "int3",
    "2:",
];
/// What the far return's selector must be bound to, without spaces.
const RELOAD_CODE: &str = "code=in(reg)u64::from(KERNEL_CODE)";
/// Instructions that would be another way out to ring 3, or another way to idle. The guidance's
/// list of idle instructions names HLT, MWAIT and an I/O C-state; MONITORX and MWAITX (AMD's),
/// and TPAUSE and UMWAIT (Intel's), wait as well.
const FORBIDDEN: [&str; 28] = [
    "sysret", "sysretq", "sysretl", "sysexit", "sysexitq", "sysexitl", "iret", "iretd", "iretl",
    "iretw", "retf", "retfq", "retfw", "lret", "lretq", "lretl", "lretw", "eretu", "erets",
    "monitor", "mwait", "monitorx", "mwaitx", "tpause", "umwait", "vmrun", "vmlaunch", "vmresume",
];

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
            "xtask: tsa gate: in {} files under {ROOT}/, one return to ring 3 with VERW right before each IRETQ that needs it, a VERW before every HLT, every STI of an idle right before its HLT, and two forms of VERW (ADR-0017 Amendment 3; TASKS item 272)",
            sources.len()
        );
        return Ok(());
    }
    Err(format!(
        "the TSA gate (ADR-0017 Amendment 3; developer-tools/xtask/src/tsa.rs):\n  {}",
        problems.join("\n  ")
    ))
}

/// One assembly block: where it is, its instructions and labels, and its other arguments.
struct Block {
    rel: String,
    line: usize,
    lines: Vec<String>,
    rest: String,
}

/// The top-level arguments of the macro between `open` and `close`, as token ranges.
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

/// A template's tokens without the outer attributes before it (`#[cfg(...)] "text"`). The gate reads
/// such a template as though every configuration were on at once: a forbidden instruction or a halt
/// under any configuration is seen, and a line that only some configurations have, placed inside a
/// sequence, breaks that sequence.
fn without_attributes<'a, 'b>(part: &'b [Token<'a>]) -> &'b [Token<'a>] {
    let mut rest = part;
    while let [hash, open, ..] = rest
        && hash.is_punct('#')
        && open.is_punct('[')
        && let Some(close) = lex::closing(rest, 1)
    {
        rest = &rest[close + 1..];
    }
    rest
}

/// Whether `text`, before a colon, is a label: a name or a number, nothing else.
fn is_label(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$'))
}

/// A template's text, its escapes decoded, as statements: split at line breaks and `;`, each
/// label apart from what follows it, spaces made single, and lowercased, as the assembler reads
/// mnemonics in any case.
fn statements(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for piece in text.split(['\n', ';']) {
        let mut rest = piece.trim();
        while let Some((label, after)) = rest.split_once(':')
            && is_label(label.trim())
            && !after.starts_with(':')
        {
            out.push(format!("{}:", label.trim().to_lowercase()));
            rest = after.trim();
        }
        let line = rest.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            out.push(line.to_lowercase());
        }
    }
    out
}

/// Every assembly block of one file, and what the gate could not read of them.
fn blocks(rel: &str, source: &str) -> (Vec<Block>, Vec<String>) {
    let tokens = lex::tokens(source);
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for (i, window) in tokens.windows(3).enumerate() {
        let [name, bang, open_token] = window else {
            continue;
        };
        let named = ["asm", "naked_asm", "global_asm"]
            .iter()
            .any(|n| name.is_ident(n));
        if !named || !bang.is_punct('!') || lex::bracket(open_token) != Some(1) {
            continue;
        }
        let line = lex::line_of(source, name.start);
        let open = i + 2;
        let Some(close) = lex::closing(&tokens, open) else {
            problems.push(format!(
                "{rel}:{line}: `{}!` is never closed: the gate cannot read it",
                name.text
            ));
            continue;
        };
        let mut lines = Vec::new();
        let mut rest = Vec::new();
        let mut templates = true;
        for (from, to) in arguments(&tokens, open, close) {
            let part = &tokens[from..to];
            let shown = part
                .iter()
                .map(|t| t.text.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            match without_attributes(part) {
                [one] if templates && matches!(one.kind, Kind::Str { .. }) => {
                    let text = match one.kind {
                        Kind::Str { raw: true } => Some(one.text.to_string()),
                        _ => lex::unescape(one.text),
                    };
                    match text {
                        Some(text) => lines.extend(statements(&text)),
                        None => problems.push(format!(
                            "{rel}:{line}: a template with an escape the gate cannot read: \"{}\"",
                            one.text
                        )),
                    }
                }
                _ => {
                    templates = false;
                    // `name = in(reg) value`: the name is not what the operand is.
                    let head = match part {
                        [first, equals, head, ..]
                            if matches!(first.kind, Kind::Ident | Kind::RawIdent)
                                && equals.is_punct('=') =>
                        {
                            Some(head)
                        }
                        [head, ..] => Some(head),
                        [] => None,
                    };
                    let operand = head.is_some_and(|h| {
                        h.kind == Kind::Ident && crate::asmflags::OPERAND_HEADS.contains(&h.text)
                    });
                    if !operand {
                        problems.push(format!(
                            "{rel}:{line}: an argument the gate cannot read, `{shown}`: a template must be a plain string literal, and `concat!` or a macro's fragment is refused"
                        ));
                    }
                    rest.push(shown);
                }
            }
        }
        out.push(Block {
            rel: rel.to_string(),
            line,
            lines,
            rest: rest.join(", "),
        });
    }
    (out, problems)
}

/// The mnemonic of an instruction, or `None` for a label or a directive.
fn mnemonic(line: &str) -> Option<&str> {
    if line.ends_with(':') || line.starts_with('.') {
        return None;
    }
    line.split_whitespace().next()
}

/// Whether the block binds `operand` to `value` (`selector = sym VERW_SELECTOR`).
fn binds(block: &Block, operand: &str, value: &str) -> bool {
    block.rest.split(", ").any(|argument| {
        argument.split_whitespace().collect::<Vec<_>>() == [operand, "=", "sym", value]
    })
}

fn check(sources: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut exits = 0;
    let mut parks = 0;
    let mut reloads = 0;
    for (rel, source) in sources {
        let (found, unread) = blocks(rel, source);
        problems.extend(unread);
        for block in found {
            let at = format!("{}:{}", block.rel, block.line);
            for (i, line) in block.lines.iter().enumerate() {
                if let Some(m) = mnemonic(line)
                    && FORBIDDEN.contains(&m)
                {
                    if is_reload(&block, i) {
                        reloads += 1;
                        continue;
                    }
                    problems.push(format!(
                        "{at}: `{line}`: another way out to ring 3 or into idle; ADR-0017 Amendment 3 must hold it, and this gate with it, before it is built"
                    ));
                }
            }
            let verws: Vec<&String> = block
                .lines
                .iter()
                .filter(|l| mnemonic(l) == Some("verw"))
                .collect();
            for line in &verws {
                let park = block.rel == SMP && line.as_str() == VERW_PARK;
                if line.as_str() != VERW && !park {
                    problems.push(format!(
                        "{at}: `{line}`: a VERW must be `{VERW}`, or the park loop's `{VERW_PARK}` in {SMP}"
                    ));
                }
            }
            if !verws.is_empty() && block.rest.contains("preserves_flags") {
                problems.push(format!(
                    "{at}: a block with a VERW declares `preserves_flags`, but VERW writes ZF"
                ));
            }
            if block.lines.iter().any(|l| l == VERW) && !binds(&block, "selector", "VERW_SELECTOR")
            {
                problems.push(format!(
                    "{at}: the block's VERW must read `selector = sym VERW_SELECTOR`"
                ));
            }
            if block.lines.iter().any(|l| l == TEST) && !binds(&block, "tsa", "TSA_VERW") {
                problems.push(format!(
                    "{at}: the block's test must read `tsa = sym TSA_VERW`"
                ));
            }
            check_exit(&block, &at, &mut exits, &mut problems);
            check_halts(&block, &at, &mut parks, &mut problems);
        }
    }
    if exits != 1 {
        problems.push(format!(
            "{CPU}: the trap exit must be the one block with IRETQ, ending as ADR-0017 Amendment 3 allows; {exits} such blocks were found"
        ));
    }
    if reloads > 1 {
        problems.push(format!(
            "{CPU}: the far return that reloads CS may be there once; {reloads} were found"
        ));
    }
    if parks != 1 {
        problems.push(format!(
            "{SMP}: the park loop must halt once, after its own VERW; {parks} such halts were found"
        ));
    }
    problems
}

/// Whether line `i` of `block` is the far return of `cpu::init`'s CS reload (`RELOAD`).
fn is_reload(block: &Block, i: usize) -> bool {
    let at = RELOAD.iter().position(|l| *l == "retfq").unwrap_or(0);
    let Some(from) = i.checked_sub(at) else {
        return false;
    };
    block.rel == CPU
        && block
            .lines
            .get(from..from + RELOAD.len())
            .is_some_and(|lines| lines.iter().zip(RELOAD).all(|(line, want)| line == want))
        && block
            .rest
            .split(", ")
            .any(|a| a.split_whitespace().collect::<String>() == RELOAD_CODE)
}

/// Rule 1, for one block.
fn check_exit(block: &Block, at: &str, exits: &mut usize, problems: &mut Vec<String>) {
    if !block.lines.iter().any(|l| mnemonic(l) == Some("iretq")) {
        return;
    }
    let tail = &EXIT[..];
    let ends = block.lines.len() >= tail.len()
        && block.lines[block.lines.len() - tail.len()..]
            .iter()
            .zip(tail)
            .all(|(line, want)| line == want);
    let before = block.lines.len().checked_sub(tail.len() + 1);
    let restored = before.is_some_and(|i| block.lines[i] == "pop rax");
    let iretqs = block
        .lines
        .iter()
        .filter(|l| mnemonic(l) == Some("iretq"))
        .count();
    if block.rel != CPU || !ends || !restored || iretqs != 3 {
        problems.push(format!(
            "{at}: an IRETQ must be in {CPU}'s trap exit, which must end, after `pop rax`, with exactly {tail:?} (condition E)"
        ));
    } else {
        *exits += 1;
    }
}

/// Rules 2 and 3, for one block.
fn check_halts(block: &Block, at: &str, parks: &mut usize, problems: &mut Vec<String>) {
    let lines = &block.lines;
    let halts: Vec<usize> = (0..lines.len())
        .filter(|&i| mnemonic(&lines[i]) == Some("hlt"))
        .collect();
    if halts.is_empty() {
        return;
    }
    for (i, line) in lines.iter().enumerate() {
        if mnemonic(line) == Some("sti") && lines.get(i + 1).map(String::as_str) != Some("hlt") {
            problems.push(format!(
                "{at}: an STI in a block that halts must be right before its HLT; this one is before `{}` (condition D)",
                lines.get(i + 1).map_or("nothing", String::as_str)
            ));
        }
    }
    for h in halts {
        let form = HALTS.iter().position(|form| {
            h + 1 >= form.len()
                && lines[h + 1 - form.len()..=h]
                    .iter()
                    .zip(form.iter())
                    .all(|(line, want)| line == want)
        });
        match form {
            Some(2) if block.rel == SMP => *parks += 1,
            Some(0 | 1) => {}
            _ => problems.push(format!(
                "{at}: a HLT must follow one of {HALTS:?}; here it follows {:?} (conditions D and G)",
                &lines[h.saturating_sub(6)..=h]
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXIT_GOOD: &str = r#"
#[unsafe(naked)]
extern "sysv64" fn exception_saved() {
    naked_asm!(
        "push rax", "call {dispatch}", "mov rsp, rax", "pop rbx", "pop rax",
        "cmp byte ptr [rip + {tsa}], 0", "je 5f", "test byte ptr [rsp + 24], 3", "jnz 6f",
        "cmp qword ptr [rsp], 2", "je 7f", "cmp qword ptr [rsp], 18", "je 7f",
        "5:", "add rsp, 16", "test byte ptr [rsp + 8], 3", "jz 4f", "swapgs", "4:", "iretq", "int3",
        "6:", "add rsp, 16", "verw word ptr [rip + {selector}]", "swapgs", "iretq", "int3",
        "7:", "add rsp, 16", "verw word ptr [rip + {selector}]", "iretq", "int3",
        dispatch = sym dispatch,
        tsa = sym TSA_VERW,
        selector = sym VERW_SELECTOR,
    );
}
pub fn halt() -> ! {
    loop {
        unsafe {
            asm!("cli", "cmp byte ptr [rip + {tsa}], 0", "je 2f", "verw word ptr [rip + {selector}]",
                "2:", "hlt", tsa = sym TSA_VERW, selector = sym VERW_SELECTOR, options(nostack));
        }
    }
}
pub fn idle() {
    unsafe {
        asm!("cli", "cmp byte ptr [rip + {tsa}], 0", "je 2f", "verw word ptr [rip + {selector}]",
            "2:", "sti", "hlt", tsa = sym TSA_VERW, selector = sym VERW_SELECTOR, options(nostack));
    }
}
pub fn enable() {
    unsafe { asm!("sti", options(nostack)) };
}
"#;

    const PARK_GOOD: &str = r#"
global_asm!(
    "callq *%rax",
    "1:",
    "cli",
    "verw intuence_ap_trampoline_selector(%rip)",
    "hlt",
    "jmp 1b",
    "intuence_ap_trampoline_selector:",
    ".word {kernel_data}",
    kernel_data = const crate::descriptors::KERNEL_DATA,
    options(att_syntax),
);
"#;

    fn run(cpu: &str, smp: &str, other: &str) -> Vec<String> {
        check(&[
            (CPU.to_string(), cpu.to_string()),
            (SMP.to_string(), smp.to_string()),
            ("framekernel/src/other.rs".to_string(), other.to_string()),
        ])
    }

    fn fails(cpu: &str, smp: &str, other: &str, part: &str) {
        let problems = run(cpu, smp, other);
        assert!(
            problems.iter().any(|p| p.contains(part)),
            "wanted {part:?} in {problems:#?}"
        );
    }

    #[test]
    fn assembly_written_another_way_is_read_as_the_assembler_reads_it() {
        // The review's four forms: an escape that hides a line break, a label before the HLT,
        // capitals, and another delimiter.
        for (other, part) in [
            (
                r#"fn f() { unsafe { asm!("sti\n hlt") } }"#,
                "a HLT must follow",
            ),
            (
                r#"fn f() { unsafe { asm!("1: hlt") } }"#,
                "a HLT must follow",
            ),
            (r#"fn f() { unsafe { asm!("HLT") } }"#, "a HLT must follow"),
            (
                r#"fn f() { unsafe { asm!{"iretq"} } }"#,
                "an IRETQ must be in",
            ),
            (
                r#"fn f() { unsafe { asm!["Sti", "x: Hlt"] } }"#,
                "a HLT must follow",
            ),
        ] {
            fails(EXIT_GOOD, PARK_GOOD, other, part);
        }
        assert_eq!(
            statements("1: 2:hlt ; mov rax, qword ptr fs:[0]\n {x:e}: nop"),
            ["1:", "2:", "hlt", "mov rax, qword ptr fs:[0]", "{x:e}: nop"]
        );
    }

    #[test]
    fn a_template_under_a_configuration_is_read_under_every_one() {
        // A HLT that only one configuration assembles is still a HLT.
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            r#"fn f() { unsafe { asm!("nop", #[cfg(x)] "hlt") } }"#,
            "a HLT must follow",
        );
        // The trampoline's form: lines behind `#[cfg]` among plain ones, operands after them.
        let other = r#"global_asm!("cli", #[cfg(a)] "2:", #[cfg(a)] #[cfg(b)] "pause", "nop", x = const 1);"#;
        assert_eq!(run(EXIT_GOOD, PARK_GOOD, other), Vec::<String>::new());
        let (found, unread) = blocks("x.rs", other);
        assert!(unread.is_empty(), "{unread:#?}");
        assert_eq!(found[0].lines, ["cli", "2:", "pause", "nop"]);
    }

    #[test]
    fn only_the_kernels_own_far_return_is_allowed() {
        let reload = |code: &str| {
            format!(
                r#"fn init() {{ unsafe {{ asm!("lgdt [{{gdt}}]", "push {{code}}", "lea {{tmp}}, [rip + 2f]", "push {{tmp}}", "retfq", "int3", "2:", "mov ds, {{data:x}}", gdt = in(reg) &raw const gdt_ptr, code = in(reg) u64::from({code}), data = in(reg) u64::from(KERNEL_DATA), tmp = out(reg) _) }} }}"#
            )
        };
        let good = format!("{EXIT_GOOD}{}", reload("KERNEL_CODE"));
        assert_eq!(run(&good, PARK_GOOD, ""), Vec::<String>::new());
        // A selector of ring 3, the same block outside cpu.rs, a second one, or another sequence.
        fails(
            &format!("{EXIT_GOOD}{}", reload("USER_CODE")),
            PARK_GOOD,
            "",
            "another way out to ring 3",
        );
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            &reload("KERNEL_CODE"),
            "another way out to ring 3",
        );
        fails(
            &format!("{good}{}", reload("KERNEL_CODE")),
            PARK_GOOD,
            "",
            "may be there once",
        );
        fails(
            &format!(
                "{EXIT_GOOD}{}",
                reload("KERNEL_CODE").replace(r#""push {tmp}", "#, "")
            ),
            PARK_GOOD,
            "",
            "another way out to ring 3",
        );
    }

    #[test]
    fn a_template_the_gate_cannot_read_is_refused() {
        for other in [
            r#"fn f() { unsafe { asm!(concat!("h", "lt")) } }"#,
            r#"macro_rules! m { ($t:expr) => { unsafe { core::arch::asm!($t) } } }"#,
            r#"fn f() { unsafe { asm!("nop", "\q") } }"#,
        ] {
            let problems = run(EXIT_GOOD, PARK_GOOD, other);
            assert!(
                problems.iter().any(|p| p.contains("the gate cannot read")),
                "{other}: {problems:#?}"
            );
        }
    }

    #[test]
    fn every_other_way_out_or_into_a_wait_is_refused() {
        for name in [
            "retf", "lret", "lretq", "lretl", "iretl", "iretw", "eretu", "erets", "monitorx",
            "mwaitx", "tpause", "umwait", "vmrun", "vmlaunch", "vmresume", "sysretq", "mwait",
        ] {
            let other = format!(
                "fn f() {{ unsafe {{ asm!(\"{}\") }} }}",
                name.to_uppercase()
            );
            fails(
                EXIT_GOOD,
                PARK_GOOD,
                &other,
                "another way out to ring 3 or into idle",
            );
        }
    }

    #[test]
    fn the_kernels_sequences_pass() {
        assert_eq!(run(EXIT_GOOD, PARK_GOOD, "fn f() {}"), Vec::<String>::new());
        // Several instructions in one string count one by one.
        let joined = EXIT_GOOD.replacen("\"2:\", \"sti\", \"hlt\"", "\"2:\", \"sti; hlt\"", 1);
        assert_eq!(run(&joined, PARK_GOOD, ""), Vec::<String>::new());
    }

    #[test]
    fn an_exit_without_its_verw_or_with_more_between_fails() {
        // C272-1's shape: the VERW before the return to ring 3 removed.
        let removed = EXIT_GOOD.replacen(
            "\"verw word ptr [rip + {selector}]\", \"swapgs\"",
            "\"swapgs\"",
            1,
        );
        fails(&removed, PARK_GOOD, "", "trap exit, which must end");
        // Something between VERW and IRETQ other than SWAPGS.
        let between =
            EXIT_GOOD.replacen("\"swapgs\", \"iretq\"", "\"swapgs\", \"nop\", \"iretq\"", 1);
        fails(&between, PARK_GOOD, "", "trap exit, which must end");
        // The vector read after it is dropped.
        let late = EXIT_GOOD.replacen(
            "\"cmp qword ptr [rsp], 2\"",
            "\"cmp qword ptr [rsp - 16], 2\"",
            1,
        );
        fails(&late, PARK_GOOD, "", "trap exit, which must end");
        // A second IRETQ elsewhere, or a SYSRET.
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            "fn f() { unsafe { asm!(\"iretq\") } }",
            "an IRETQ must be",
        );
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            "fn f() { unsafe { asm!(\"sysretq\") } }",
            "another way out",
        );
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            "fn f() { unsafe { asm!(\"mwait\") } }",
            "another way out",
        );
    }

    #[test]
    fn a_halt_without_its_verw_or_an_sti_before_the_verw_fails() {
        // C272-2's shape: `halt`'s VERW removed.
        let removed = EXIT_GOOD.replacen(
            "\"je 2f\", \"verw word ptr [rip + {selector}]\",\n                \"2:\", \"hlt\"",
            "\"je 2f\",\n                \"2:\", \"hlt\"",
            1,
        );
        assert_ne!(removed, EXIT_GOOD);
        fails(&removed, PARK_GOOD, "", "a HLT must follow");
        // C272-5's shape: a VERW between STI and HLT.
        let sti_first = EXIT_GOOD.replacen(
            "\"je 2f\", \"verw word ptr [rip + {selector}]\",\n            \"2:\", \"sti\", \"hlt\"",
            "\"je 2f\", \"sti\", \"verw word ptr [rip + {selector}]\",\n            \"2:\", \"hlt\"",
            1,
        );
        assert_ne!(sti_first, EXIT_GOOD);
        fails(&sti_first, PARK_GOOD, "", "right before its HLT");
        // A park loop without its VERW.
        let park = PARK_GOOD.replacen(
            "    \"verw intuence_ap_trampoline_selector(%rip)\",\n",
            "",
            1,
        );
        fails(EXIT_GOOD, &park, "", "the park loop must halt once");
        // A HLT anywhere else.
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            "fn f() { unsafe { asm!(\"cli\", \"hlt\") } }",
            "a HLT must follow",
        );
    }

    #[test]
    fn another_verw_or_flags_kept_or_operands_unbound_fail() {
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            "fn f() { unsafe { asm!(\"verw ax\", options(nostack)) } }",
            "a VERW must be",
        );
        let kept = EXIT_GOOD.replacen(
            "options(nostack));\n        }\n    }",
            "options(nostack, preserves_flags));\n        }\n    }",
            1,
        );
        assert_ne!(kept, EXIT_GOOD);
        fails(&kept, PARK_GOOD, "", "preserves_flags");
        let unbound = EXIT_GOOD.replacen(
            "selector = sym VERW_SELECTOR,\n    );",
            "selector = sym OTHER,\n    );",
            1,
        );
        assert_ne!(unbound, EXIT_GOOD);
        fails(&unbound, PARK_GOOD, "", "`selector = sym VERW_SELECTOR`");
        let untested = EXIT_GOOD.replacen(
            "tsa = sym TSA_VERW,\n        selector",
            "tsa = sym OTHER,\n        selector",
            1,
        );
        assert_ne!(untested, EXIT_GOOD);
        fails(&untested, PARK_GOOD, "", "`tsa = sym TSA_VERW`");
        // The park loop's form anywhere but the start-up page.
        fails(
            EXIT_GOOD,
            PARK_GOOD,
            "fn f() { unsafe { asm!(\"verw intuence_ap_trampoline_selector(%rip)\") } }",
            "a VERW must be",
        );
    }
}
