//! Reading the record, `intuence-log.txt`: the lines the machine wrote to its serial port.
//!
//! The firmware's lines come first, with the terminal codes it sends; they are taken away, and so
//! is every carriage return. What QA needs of the rest is a handful of lines, each found by words
//! that the kernel's own code gives them: the release identity, the boot's verdict, the alpha's
//! result, its picture, the two example programs' results, the last line, a panic, and the last
//! check that began.

/// The kernel's lines begin so.
pub const KERNEL: &str = "intuence-kernel: ";
/// The boot loader's lines begin so.
pub const LOADER: &str = "intuence-boot: ";
/// The kernel's line with the release identity, after [`KERNEL`]: the product's name begins it.
pub const IDENTITY: &str = "Intuence Operating System ";
/// The verdict, after [`KERNEL`].
pub const VERDICT: &str = "boot verdict: ";
/// The alpha's result, after [`KERNEL`]: the same sentence as page 2's first.
pub const RESULT: &str = "alpha: RESULT: ";
/// The picture's line, after [`KERNEL`].
pub const PICTURE: &str = "alpha: the picture: ";
/// The last line of a boot that finished.
pub const LAST: &str = "intuence-kernel: M1 entry complete; halting";
/// What a program in ring 3 wrote, after [`KERNEL`]: the kernel prefixes each line of it so.
pub const WRITTEN: &str = "user mode: write: ";
/// The isolation example's result, after [`KERNEL`] and [`WRITTEN`] (D5).
pub const ISOLATION: &str = "isolation: result: ";
/// The messages example's result, after [`KERNEL`] and [`WRITTEN`] (D5).
pub const MESSAGES: &str = "messages: result: ";
/// A panic's first line, after [`KERNEL`].
pub const PANIC: &str = "panic: ";
/// The line that a check begins with, after [`KERNEL`], followed by the check's name: TASKS item
/// 264 adds it. **Provisional:** the words are checked again on the commit that has item 264.
pub const BEGINS: &str = "alpha: begins: ";

/// The boot's verdict, as `boot verdict:` gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    /// Whether it says "degraded".
    pub degraded: bool,
    /// Checks that passed.
    pub passed: u32,
    /// Checks that ran.
    pub ran: u32,
    /// Checks that did not run.
    pub did_not_run: u32,
    /// The names of checks that could not be measured.
    pub not_measured: Vec<String>,
    /// The names of checks that could not check what they are for.
    pub not_checked: Vec<String>,
    /// The names of checks that failed, each with what is withheld in brackets, as given.
    pub failed: Vec<String>,
}

impl Verdict {
    /// Every check of the boot: those that ran and those that did not.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.ran + self.did_not_run
    }

    /// Reads the words after "boot verdict: ".
    #[must_use]
    pub fn parse(words: &str) -> Option<Self> {
        let mut verdict = Self::default();
        let mut rest = words.trim_end();
        if let Some(after) = rest.strip_prefix("degraded: ") {
            verdict.degraded = true;
            rest = after;
        }
        let mut parts = rest.split("; ");
        let counts = parts.next()?.strip_suffix(" proofs passed")?;
        let (passed, ran) = counts.split_once(" of ")?;
        verdict.passed = passed.parse().ok()?;
        verdict.ran = ran.parse().ok()?;
        for part in parts {
            let names = |list: &str| list.split(", ").map(str::to_owned).collect();
            if let Some(skipped) = part.strip_suffix(" did not run") {
                verdict.did_not_run = skipped.parse().ok()?;
            } else if let Some(list) = part.strip_prefix("not measured: ") {
                verdict.not_measured = names(list);
            } else if let Some(list) = part.strip_prefix("not checked: ") {
                verdict.not_checked = names(list);
            } else {
                // Any other part is a form this reader does not know.
                verdict.failed = names(part.strip_prefix("failed: ")?);
            }
        }
        Some(verdict)
    }

    /// The names of the failed checks without what is withheld: "NVMe (no storage)" is "NVMe".
    #[must_use]
    pub fn failed_names(&self) -> Vec<&str> {
        self.failed
            .iter()
            .map(|name| name.split(" (").next().unwrap_or(name))
            .collect()
    }
}

/// What QA reads in a record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// Every line, without terminal codes and carriage returns.
    pub lines: Vec<String>,
}

impl Record {
    /// Reads the record's bytes. Bytes that are not UTF-8 are replaced, so a damaged record still
    /// reads up to its damage.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let lines = text
            .split('\n')
            .map(|line| without_codes(line).trim_end_matches('\r').to_owned())
            .collect::<Vec<_>>();
        let mut record = Self { lines };
        while record.lines.last().is_some_and(String::is_empty) {
            record.lines.pop();
        }
        record
    }

    /// The kernel's lines, each without [`KERNEL`].
    pub fn kernel(&self) -> impl Iterator<Item = &str> {
        self.lines
            .iter()
            .filter_map(|line| line.strip_prefix(KERNEL))
    }

    /// The words after `prefix` on the last kernel line that begins with it, or whose program
    /// wrote a line that begins with it ([`WRITTEN`]).
    #[must_use]
    pub fn last_after(&self, prefix: &str) -> Option<&str> {
        self.kernel().filter_map(|line| after(line, prefix)).last()
    }

    /// How many kernel lines begin with `prefix`, or have a program's line that does.
    #[must_use]
    pub fn count(&self, prefix: &str) -> usize {
        self.kernel()
            .filter(|line| after(line, prefix).is_some())
            .count()
    }

    /// The kernel's line with the release identity, without [`KERNEL`].
    #[must_use]
    pub fn identity(&self) -> Option<&str> {
        self.kernel().find(|line| line.starts_with(IDENTITY))
    }

    /// The boot's verdict, if the record has one that reads.
    #[must_use]
    pub fn verdict(&self) -> Option<Verdict> {
        self.last_after(VERDICT).and_then(Verdict::parse)
    }

    /// The alpha's result: the sentence after "RESULT: ".
    #[must_use]
    pub fn result(&self) -> Option<&str> {
        self.last_after(RESULT)
    }

    /// The picture's word: "worked", or what it says otherwise.
    #[must_use]
    pub fn picture(&self) -> Option<&str> {
        self.last_after(PICTURE)
    }

    /// Whether the boot wrote its last line.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.lines.iter().any(|line| line == LAST)
    }

    /// The name of the last check that began, from the lines of TASKS item 264.
    #[must_use]
    pub fn last_begun(&self) -> Option<&str> {
        self.last_after(BEGINS)
    }

    /// The lines of a panic: from its first line to the end.
    #[must_use]
    pub fn panic(&self) -> &[String] {
        let first = self.lines.iter().position(|line| {
            line.strip_prefix(KERNEL)
                .is_some_and(|words| words.starts_with(PANIC))
        });
        first.map_or(&[], |at| &self.lines[at..])
    }

    /// The record as text again, a line each.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }
}

/// `line` without the terminal's control sequences (ESC, `[`, parameters, a final letter) and the
/// other control characters but tab.
fn without_codes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&p) = chars.peek() {
                    chars.next();
                    if p.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c == '\t' || c == '\r' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// The words after `prefix` in a kernel line: at its start, or at the start of what a program
/// wrote.
fn after<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    line.strip_prefix(prefix)
        .or_else(|| line.strip_prefix(WRITTEN)?.strip_prefix(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_example_s_result_is_read_from_what_its_program_wrote() {
        let record = Record::parse(
            b"intuence-kernel: user mode: write: isolation: result: works. B could not change A's number.\n\
              intuence-kernel: isolation: the example began\n\
              intuence-kernel: user mode: write: messages: result: works. 3 messages went out.\n\
              intuence-kernel: user mode: write: a line that says isolation: result: elsewhere\n",
        );
        assert_eq!(record.count(ISOLATION), 1);
        assert_eq!(record.count(MESSAGES), 1);
        assert!(
            record
                .last_after(ISOLATION)
                .unwrap()
                .starts_with("works. B")
        );
        assert!(record.last_after(MESSAGES).unwrap().starts_with("works. 3"));
    }

    #[test]
    fn reads_a_verdict_in_each_form() {
        let one = Verdict::parse("degraded: 86 of 87 proofs passed; failed: speculation controls")
            .unwrap();
        assert!(one.degraded);
        assert_eq!((one.passed, one.ran, one.total()), (86, 87, 87));
        assert_eq!(one.failed, ["speculation controls"]);
        let all = Verdict::parse("87 of 87 proofs passed").unwrap();
        assert!(!all.degraded && all.failed.is_empty());
        let mixed = Verdict::parse(
            "degraded: 77 of 80 proofs passed; 7 did not run; not measured: wait timing; \
             not checked: network card; failed: NVMe (no storage), i8042",
        )
        .unwrap();
        assert_eq!(
            (mixed.passed, mixed.ran, mixed.did_not_run, mixed.total()),
            (77, 80, 7, 87)
        );
        assert_eq!(mixed.not_measured, ["wait timing"]);
        assert_eq!(mixed.not_checked, ["network card"]);
        assert_eq!(mixed.failed_names(), ["NVMe", "i8042"]);
        assert_eq!(Verdict::parse("degraded: lots"), None);
        assert_eq!(Verdict::parse("1 of 2 proofs passed; something else"), None);
    }

    #[test]
    fn takes_away_terminal_codes_and_returns() {
        let record = Record::parse(
            b"\x1b[2J\x1b[01;01H\x1b[=3hBdsDxe: loading\r\nintuence-kernel: Intuence Operating System 0.1.0-dev Framekernel (build 0)\r\n\n",
        );
        assert_eq!(record.lines[0], "BdsDxe: loading");
        assert_eq!(
            record.identity(),
            Some("Intuence Operating System 0.1.0-dev Framekernel (build 0)")
        );
        assert_eq!(record.lines.len(), 2);
    }

    #[test]
    fn finds_the_last_check_that_began_and_a_panic() {
        let record = Record::parse(
            b"intuence-kernel: alpha: begins: VFS\nintuence-kernel: alpha: begins: rasterizer\n\
              intuence-kernel: a panic in a proof is not this\n\
              intuence-kernel: panic: panicked at src/x.rs:1:1: QA plant\n\
              intuence-kernel: backtrace: 3 frames\n",
        );
        assert_eq!(record.last_begun(), Some("rasterizer"));
        assert_eq!(record.panic().len(), 2);
        assert!(!record.finished());
        assert_eq!(record.count(BEGINS), 2);
    }
}
