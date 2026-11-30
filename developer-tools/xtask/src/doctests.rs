//! `cargo xtask doctest-controls` and `cargo xtask doctest-gate`: a negative control for each
//! `compile_fail` doctest (TASKS item 166; the coordinating session's rulings on its contract).
//!
//! A `compile_fail` doctest shows that some code does not build: a private field read from
//! outside, a witness returned from its section, a type sent to another thread. `cargo xtask
//! check` runs every one, and each must stay refused. But rustdoc on stable does not check the
//! error code a block names, so a doctest refused for another reason (a typo, a missing import,
//! an interface that changed under it) passes unseen. A control shows the reason: it plants, in a
//! scratch copy of the tree, the smallest change that lifts the refusal the doctest names, and
//! the doctest must then build. Rustdoc reports that as the doctest's failure, with the words
//! [`COMPILED`].
//!
//! - **[`CONTROLS`]** lists each control: its edits (a file, a text that must occur in it
//!   exactly once, outside every `compile_fail` block, and what replaces it) and the doctests it
//!   must make fail, each named by its file and a line of its block that occurs once in that
//!   file. A line, not a number: a plant may move the lines below it, and rustdoc names a doctest
//!   by the line of its opening fence.
//! - **`cargo xtask doctest-gate`**, part of `check` and quick, reads the tree's Rust files and
//!   builds nothing. Every `compile_fail` block in a line doc comment (`///` or `//!`) is named by
//!   a control: a fence of three or more backticks or tildes, indented or not, whose info string
//!   holds the word `compile_fail` among its words (so `rust,compile_fail` too). A block closes
//!   at a fence of the same character, at least as long, with nothing after it, or else at the
//!   end of its doc comment, as rustdoc reads it; a fence inside another code block is that
//!   block's text. Each control's edits and lines are found exactly once. And the gate fails
//!   closed where it does not read: a `compile_fail` fence anywhere else in a Rust file (a
//!   `#[doc = "..."]` attribute, a block doc comment, a macro's text) or in Markdown that a doc
//!   attribute includes stops it.
//! - **`cargo xtask doctest-controls`** runs the gate, then the controls ([`controls`], which
//!   `check` calls after its own run of the gate). It copies the tree into
//!   `target/doctest-scratch/tree`: the files Git tracks or would track in a checkout, or every
//!   file outside hidden directories and `target/` (and `.cargo/`) in a copy that is not one.
//!   Each file is read and written, so that each copy's modification time is now's, newer than
//!   any build in the scratch's own target directory: one an interrupted earlier run left
//!   planted cannot pass for a build of this tree. Each package's doctests run there unplanted,
//!   and must pass. Then, for each control, it applies the edits, lints the planted libraries
//!   with Clippy (`--lib`, `-D warnings`), runs the doctests of the package that holds them, and
//!   rewrites each planted file as it was; the rewrite's fresh time is what makes Cargo rebuild
//!   that crate, and the crates above it, for the next control. Last, each package's doctests run
//!   unplanted again. The package's doctests run whole: rustdoc splits a test filter on
//!   whitespace, and a doctest's name has spaces, so no filter names one.
//!
//! A control is caught when rustdoc reports each doctest it names, and only that doctest under
//! its name, as failed with [`COMPILED`] in that doctest's own report. Anything else stops the
//! run, named: a plant that does not build or that Clippy refuses, a doctest that passed, one
//! that failed some other way, one not run (with Cargo's own error), a name that matches more
//! than one doctest. **The words are rustdoc 1.100.0's, and are checked again at every toolchain
//! upgrade (CLAUDE.md §15): a report without them fails the control, and never passes it.** Other
//! `compile_fail` doctests that a plant also lets build are listed, not required: in
//! `handles.rs`, `Slot` public lets its E0603 doctest build too, and with `slots` public as well,
//! its E0616 one; with all four fields public, all three build.
//!
//! **Limits.**
//! - A `compile_fail` doctest that rustdoc does not run on the host (one in a binary crate, in a
//!   `#[cfg(test)]` module, or on an item of the kernel's target alone) cannot be added: the gate
//!   asks a control of it, and its control could only end not run.
//! - No run has a time limit of its own: a plant that made a doctest hang would hold `check`
//!   until CI's job ends it. No plant here runs any code.
//! - Item 93's twelve refusals on the kernel's own target are planted kernel builds, not
//!   doctests, and are not here (TASKS item 205).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Instant;

use crate::{Result, cargo, collect_files, repo_root, target_dir};

/// What rustdoc 1.100.0 says of a `compile_fail` doctest that built: the only report that catches
/// a control. Checked again at every toolchain upgrade (CLAUDE.md §15).
pub(crate) const COMPILED: &str = "Test compiled successfully, but it's marked `compile_fail`.";

/// The scratch directory, under the target directory.
const SCRATCH: &str = "doctest-scratch";

/// One plant: in `file` (from the repository's root), `from`, found exactly once, becomes `to`.
struct Edit {
    file: &'static str,
    from: &'static str,
    to: &'static str,
}

/// A `compile_fail` doctest, named by its file and a line of its block found once in that file.
struct Doctest {
    file: &'static str,
    line: &'static str,
}

/// One control: the edits that lift a refusal, and the doctests that must then build.
struct Control {
    name: &'static str,
    edits: &'static [Edit],
    doctests: &'static [Doctest],
}

const HANDLES: &str = "framekernel/src/handles.rs";
const TRAP: &str = "framekernel/frame/src/trap.rs";
const CONTEXTS: &str = "framekernel/frame/sync/src/contexts.rs";
const SYNC: &str = "framekernel/frame/sync/src/lib.rs";

/// `Slot` public. The attribute on the same line keeps Clippy's `-D warnings` quiet about a
/// public type with no `Debug`.
const SLOT_PUBLIC: Edit = Edit {
    file: HANDLES,
    from: "struct Slot<T> {\n",
    to: "#[allow(missing_debug_implementations)] pub struct Slot<T> {\n",
};

/// The controls: one for each `compile_fail` doctest in the tree, each the smallest change that
/// lifts the refusal it names (the contract's §4).
const CONTROLS: &[Control] = &[
    // Item 143, step 4: what code outside `handles.rs` cannot do to a handle table. A public
    // field alone is not enough, since its type, `Slot`, is private too.
    Control {
        name: "handle-table-slots-public",
        edits: &[
            SLOT_PUBLIC,
            Edit {
                file: HANDLES,
                from: "    slots: Vec<Slot<T>>,\n",
                to: "    pub slots: Vec<Slot<T>>,\n",
            },
        ],
        doctests: &[Doctest {
            file: HANDLES,
            line: "///     table.slots.clear();",
        }],
    },
    Control {
        name: "handle-table-built-outside",
        edits: &[
            SLOT_PUBLIC,
            Edit {
                file: HANDLES,
                from: "    slots: Vec<Slot<T>>,\n    free: Vec<u32>,\n    limit: usize,\n    live: usize,\n",
                to: "    pub slots: Vec<Slot<T>>,\n    pub free: Vec<u32>,\n    pub limit: usize,\n    pub live: usize,\n",
            },
        ],
        doctests: &[Doctest {
            file: HANDLES,
            line: "/// let _table: framekernel::handles::HandleTable<u32> = framekernel::handles::HandleTable {",
        }],
    },
    Control {
        name: "slot-type-public",
        edits: &[SLOT_PUBLIC],
        doctests: &[Doctest {
            file: HANDLES,
            line: "/// let _ = core::mem::size_of::<framekernel::handles::Slot<u32>>();",
        }],
    },
    // Item 93's witnesses: none may leave the section that made it, or reach another thread.
    Control {
        name: "interrupts-off-escapes",
        edits: &[Edit {
            file: TRAP,
            from: "pub fn host_section_off<T>(f: impl for<'a> FnOnce(InterruptsOff<'a>) -> T) -> T {\n",
            to: "pub fn host_section_off<T>(f: impl FnOnce(InterruptsOff<'static>) -> T) -> T {\n",
        }],
        doctests: &[Doctest {
            file: TRAP,
            line: "/// let escaped = origins_frame::trap::host_section_off(|off| off);",
        }],
    },
    Control {
        name: "interrupts-off-sent",
        edits: &[Edit {
            file: TRAP,
            from: "    _off: PhantomData<(*const (), &'a ())>,\n",
            to: "    _off: PhantomData<&'a ()>,\n",
        }],
        doctests: &[Doctest {
            file: TRAP,
            line: "/// origins_frame::trap::host_section_off(|off| send(off));",
        }],
    },
    Control {
        name: "here-escapes",
        edits: &[Edit {
            file: TRAP,
            from: "pub fn host_section<T>(f: impl for<'a> FnOnce(Here<'a>) -> T) -> T {\n",
            to: "pub fn host_section<T>(f: impl FnOnce(Here<'static>) -> T) -> T {\n",
        }],
        doctests: &[Doctest {
            file: TRAP,
            line: "/// let escaped = origins_frame::trap::host_section(|here| here);",
        }],
    },
    Control {
        name: "here-sent",
        edits: &[Edit {
            file: TRAP,
            from: "pub struct Here<'a> {\n    _here: PhantomData<(*const (), &'a ())>,\n",
            to: "pub struct Here<'a> {\n    _here: PhantomData<&'a ()>,\n",
        }],
        doctests: &[Doctest {
            file: TRAP,
            line: "/// origins_frame::trap::host_section(|here| send(here));",
        }],
    },
    Control {
        name: "pinned-outlives-its-pin",
        edits: &[Edit {
            file: TRAP,
            from: "    pub fn pinned<'a, G>(&self, _pin: &'a G) -> Pinned<'a> {\n",
            to: "    pub fn pinned<'a, G>(&self, _pin: &G) -> Pinned<'a> {\n",
        }],
        doctests: &[Doctest {
            file: TRAP,
            line: "/// drop(guard);",
        }],
    },
    Control {
        name: "pinned-sent",
        edits: &[Edit {
            file: TRAP,
            from: "pub struct Pinned<'a> {\n    _here: PhantomData<(*const (), &'a ())>,\n",
            to: "pub struct Pinned<'a> {\n    _here: PhantomData<&'a ()>,\n",
        }],
        doctests: &[Doctest {
            file: TRAP,
            line: "/// send(mint.pinned(&guard));",
        }],
    },
    // Items 95 and 96: a move begins only with the interrupts-off witness, and a lent frame is
    // settled exactly once, inside its move. `begin` without the witness changes `relocate`'s
    // call too, which keeps `off` used.
    Control {
        name: "begin-without-the-witness",
        edits: &[
            Edit {
                file: CONTEXTS,
                from: "    pub fn begin<'a>(&'a self, off: W::Off<'a>) -> Moving<'a, W> {\n        let _ = off;\n",
                to: "    pub fn begin<'a>(&'a self) -> Moving<'a, W> {\n",
            },
            Edit {
                file: CONTEXTS,
                from: "        let moving = self.begin(off);\n",
                to: "        let _ = off;\n        let moving = self.begin();\n",
            },
        ],
        doctests: &[Doctest {
            file: CONTEXTS,
            line: "    /// let _moving = moves.begin();",
        }],
    },
    // `Copy` needs `Lent`'s `Drop` gone: it becomes a plain method, so `settled` is still read
    // and the library builds without a warning.
    Control {
        name: "lent-copied",
        edits: &[
            Edit {
                file: CONTEXTS,
                from: "#[must_use = \"a lent frame is in no slot until it is adopted or restored\"]\npub struct Lent<'t> {\n",
                to: "#[must_use = \"a lent frame is in no slot until it is adopted or restored\"]\n#[derive(Clone, Copy)]\npub struct Lent<'t> {\n",
            },
            Edit {
                file: CONTEXTS,
                from: "impl Drop for Lent<'_> {\n",
                to: "impl Lent<'_> {\n    #[allow(dead_code)]\n",
            },
        ],
        doctests: &[Doctest {
            file: CONTEXTS,
            line: "/// let _ = b.adopt(&moving, lent); // adopted twice: `lent` was moved",
        }],
    },
    Control {
        name: "lent-forgets",
        edits: &[Edit {
            file: CONTEXTS,
            from: "impl Lent<'_> {\n    /// The lent context's home.\n",
            to: "impl Lent<'_> {\n    /// Forgets the home with no adoption.\n    pub fn forget(self) {}\n\n    /// The lent context's home.\n",
        }],
        doctests: &[Doctest {
            file: CONTEXTS,
            line: "/// lent.forget(); // a home forgotten with no adoption: no such method",
        }],
    },
    Control {
        name: "lent-outlives-its-move",
        edits: &[Edit {
            file: CONTEXTS,
            from: "        _moving: &'t Moving<'_, W>,\n        frame: u64,\n",
            to: "        _moving: &Moving<'_, W>,\n        frame: u64,\n",
        }],
        doctests: &[Doctest {
            file: CONTEXTS,
            line: "/// drop(moving); // the move ended with the frame still lent",
        }],
    },
    // A guard is shared between threads only for a `T` that is `Sync`.
    Control {
        name: "spin-guard-shared-for-any",
        edits: &[Edit {
            file: SYNC,
            from: "unsafe impl<T: Sync> Sync for SpinGuard<'_, T> {}\n",
            to: "unsafe impl<T> Sync for SpinGuard<'_, T> {}\n",
        }],
        doctests: &[Doctest {
            file: SYNC,
            line: "/// needs_sync(&lock.lock());",
        }],
    },
];

/// A `compile_fail` block of a Rust file: the line of its opening fence and its last line
/// (1-based), as rustdoc numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Block {
    fence: usize,
    end: usize,
}

/// A line doc comment's text, if `line` is one: what follows `///` or `//!` and one space.
fn doc_text(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let rest = trimmed
        .strip_prefix("///")
        .or_else(|| trimmed.strip_prefix("//!"))?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

/// A fence, if `text` (a doc comment's text) opens or closes a code block: its character, its
/// length (three or more backticks or tildes), and what follows it, its info string.
fn fence_of(text: &str) -> Option<(char, usize, &str)> {
    let text = text.trim_start();
    let mark = text.chars().next().filter(|&c| c == '`' || c == '~')?;
    let length = text.chars().take_while(|&c| c == mark).count();
    // The mark is one byte, so `length` is its byte length too.
    (length >= 3).then(|| (mark, length, text.get(length..).unwrap_or("")))
}

/// Whether an info string names `compile_fail` among its words.
fn says_compile_fail(info: &str) -> bool {
    info.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| word == "compile_fail")
}

/// The code blocks of `source`'s line doc comments that are `compile_fail`, in order. A block
/// opens at a fence and closes at a fence of the same character, at least as long, with nothing
/// after it, or else at the last line of its doc comment. A fence inside another block is that
/// block's text.
fn blocks(source: &str) -> Vec<Block> {
    let lines: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let Some((mark, length, info)) = doc_text(lines[at]).and_then(fence_of) else {
            at += 1;
            continue;
        };
        let mut end = at;
        for (i, line) in lines.iter().enumerate().skip(at + 1) {
            let Some(text) = doc_text(line) else {
                break;
            };
            end = i;
            if let Some((m, l, rest)) = fence_of(text)
                && m == mark
                && l >= length
                && rest.trim().is_empty()
            {
                break;
            }
        }
        if says_compile_fail(info) {
            found.push(Block {
                fence: at + 1,
                end: end + 1,
            });
        }
        at = end + 1;
    }
    found
}

/// The lines of `source` that hold a `compile_fail` fence the gate does not read: one outside a
/// line doc comment, in a string, a `#[doc = "..."]` attribute, a block doc comment or a macro's
/// text. Each is 1-based.
fn unread_fences(source: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| doc_text(line).is_none() && holds_fence(line))
        .map(|(i, _)| i + 1)
        .collect()
}

/// Whether `text` holds, anywhere, three or more backticks or tildes followed by an info string
/// that names `compile_fail`.
fn holds_fence(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let mark = bytes[at];
        if mark == b'`' || mark == b'~' {
            let run = bytes[at..].iter().take_while(|&&b| b == mark).count();
            if run >= 3 && says_compile_fail(text.get(at + run..).unwrap_or("")) {
                return true;
            }
            at += run;
        } else {
            at += 1;
        }
    }
    false
}

/// The Markdown files a doc attribute of `source` includes (`#[doc = include_str!("...")]`), as
/// written there.
fn included_docs(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter(|line| line.contains("doc") && line.contains("include_str!"))
        .filter_map(|line| line.split("include_str!(\"").nth(1))
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// The 1-based lines of `source` whose text, trimmed, is `line`'s.
fn lines_equal(source: &str, line: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim() == line.trim())
        .map(|(i, _)| i + 1)
        .collect()
}

/// The block of `source` that holds the one line equal to `line`, or why there is none.
fn block_of(source: &str, line: &str) -> std::result::Result<Block, String> {
    match lines_equal(source, line).as_slice() {
        [at] => blocks(source)
            .into_iter()
            .find(|b| b.fence < *at && *at <= b.end)
            .ok_or_else(|| format!("its line {at} is in no `compile_fail` block")),
        found => Err(format!("its line is found {} times, not once", found.len())),
    }
}

/// The 1-based lines `from` spans in `text`, if it is found there.
fn span_of(text: &str, from: &str) -> Option<(usize, usize)> {
    let at = text.find(from)?;
    let first = text.get(..at)?.matches('\n').count() + 1;
    let last = first + from.trim_end_matches('\n').matches('\n').count();
    Some((first, last))
}

/// What is wrong with `controls`, read through `read`, against the Rust files `sources` lists
/// (each a path and its text).
fn problems(
    controls: &[Control],
    sources: &[(String, String)],
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    let mut named: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut names = BTreeSet::new();
    for control in controls {
        if !names.insert(control.name) {
            found.push(format!("control {}: its name is taken", control.name));
        }
        if control.doctests.is_empty() {
            found.push(format!("control {}: names no doctest", control.name));
        }
        for edit in control.edits {
            let Some(text) = read(edit.file) else {
                found.push(format!(
                    "control {}: cannot read {}",
                    control.name, edit.file
                ));
                continue;
            };
            let count = text.matches(edit.from).count();
            if count != 1 {
                found.push(format!(
                    "control {}: an edit's text is in {} {count} times, not once",
                    control.name, edit.file
                ));
            } else if let Some((first, last)) = span_of(&text, edit.from)
                && let Some(block) = blocks(&text)
                    .into_iter()
                    .find(|b| b.fence <= last && first <= b.end)
            {
                found.push(format!(
                    "control {}: an edit changes the `compile_fail` doctest at {}:{} itself, not the code it tries",
                    control.name, edit.file, block.fence
                ));
            }
        }
        for doctest in control.doctests {
            let Some(text) = read(doctest.file) else {
                found.push(format!(
                    "control {}: cannot read {}",
                    control.name, doctest.file
                ));
                continue;
            };
            match block_of(&text, doctest.line) {
                Ok(block) => {
                    named.insert((doctest.file.to_string(), block.fence));
                }
                Err(why) => found.push(format!(
                    "control {}: a doctest in {}: {why}",
                    control.name, doctest.file
                )),
            }
        }
    }
    for (path, text) in sources {
        for block in blocks(text) {
            if !named.contains(&(path.clone(), block.fence)) {
                found.push(format!(
                    "{path}:{}: a `compile_fail` doctest no control names",
                    block.fence
                ));
            }
        }
        for line in unread_fences(text) {
            found.push(format!(
                "{path}:{line}: a `compile_fail` fence outside a line doc comment, which the gate does not read: write the doctest in `///` or `//!` lines"
            ));
        }
        for doc in included_docs(text) {
            let markdown = Path::new(path)
                .parent()
                .map_or_else(|| PathBuf::from(doc), |dir| dir.join(doc));
            let markdown = markdown.to_string_lossy();
            if read(&markdown).is_some_and(|t| t.lines().any(holds_fence)) {
                found.push(format!(
                    "{path}: includes {markdown} as documentation, and it holds a `compile_fail` fence, which the gate does not read"
                ));
            }
        }
    }
    found
}

/// Every Rust file under `root` (outside hidden directories and `target/`), as a path from
/// `root` and its text.
fn sources(root: &Path) -> Result<Vec<(String, String)>> {
    let mut files = Vec::new();
    collect_files(root, &|_| false, &|name| name.ends_with(".rs"), &mut files)
        .map_err(|e| format!("doctest-gate: {e}"))?;
    let mut found = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let relative = file
            .strip_prefix(root)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        found.push((relative.to_string_lossy().into_owned(), text));
    }
    Ok(found)
}

/// `cargo xtask doctest-gate`: every `compile_fail` doctest controlled, every control's texts
/// and lines found once, and no `compile_fail` fence where the gate does not read.
pub(crate) fn gate() -> Result {
    let root = repo_root();
    let sources = sources(&root)?;
    let read = |file: &str| fs::read_to_string(root.join(file)).ok();
    let found = problems(CONTROLS, &sources, &read);
    if !found.is_empty() {
        return Err(format!("doctest-gate:\n  {}", found.join("\n  ")));
    }
    let counts: Vec<usize> = sources.iter().map(|(_, t)| blocks(t).len()).collect();
    println!(
        "xtask: doctest-gate: {} `compile_fail` doctests in {} of {} Rust files, each named by one of {} controls, each control's texts found once",
        counts.iter().sum::<usize>(),
        counts.iter().filter(|&&n| n > 0).count(),
        sources.len(),
        CONTROLS.len()
    );
    Ok(())
}

/// The package whose manifest is nearest above `file` (a path from `root`): its `[package]`'s
/// `name`.
fn package_of(root: &Path, file: &str) -> Result<String> {
    let mut dir = root.join(file);
    while dir.pop() {
        if let Ok(text) = fs::read_to_string(dir.join("Cargo.toml"))
            && let Some(name) = package_name(&text)
        {
            return Ok(name);
        }
        if dir == root {
            break;
        }
    }
    Err(format!("doctest-controls: no package holds {file}"))
}

/// The `name` of a manifest's `[package]` table, if it has one.
fn package_name(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some(value) = line.strip_prefix("name").map(str::trim_start)
            && let Some(value) = value.strip_prefix('=')
        {
            return Some(value.trim().trim_matches('"').to_string());
        }
    }
    None
}

/// What rustdoc reported of the doctest of `file` whose fence is at `fence`, in a run's standard
/// output.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// It built, and rustdoc said so ([`COMPILED`]).
    Compiled,
    /// It passed: it was still refused.
    Refused,
    /// It failed, but not with [`COMPILED`], or rustdoc gave it another status: what it said.
    Other(Vec<String>),
    /// More than one doctest has its file and line (a doc comment a macro repeats): their names.
    Ambiguous(Vec<String>),
    /// Rustdoc reported nothing of it.
    NotRun,
}

/// The name rustdoc gives the doctest of `file` at `fence` starts with `file`, ` - `, and ends,
/// before any ` - compile fail`, with `(line <fence>)`.
fn names_it(name: &str, file: &str, fence: usize) -> bool {
    let name = name.strip_suffix(" - compile fail").unwrap_or(name);
    name.starts_with(&format!("{file} - ")) && name.ends_with(&format!("(line {fence})"))
}

/// What `stdout`, a run of `cargo test --doc`, says of the doctest of `file` at `fence`.
fn outcome(stdout: &str, file: &str, fence: usize) -> Outcome {
    let mut matched: Vec<(&str, &str)> = Vec::new();
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("test ")
            && let Some((name, result)) = rest.rsplit_once(" ... ")
            && names_it(name, file, fence)
        {
            matched.push((name, result.trim()));
        }
    }
    match matched.as_slice() {
        [] => Outcome::NotRun,
        [(_, "ok")] => Outcome::Refused,
        [(name, "FAILED")] => {
            let name = name.strip_suffix(" - compile fail").unwrap_or(name);
            let report = report_named(stdout, name);
            if report.iter().any(|l| l.trim() == COMPILED) {
                Outcome::Compiled
            } else {
                Outcome::Other(report)
            }
        }
        [(_, status)] => Outcome::Other(vec![format!("rustdoc reported it `{status}`")]),
        several => Outcome::Ambiguous(several.iter().map(|(n, _)| (*n).to_string()).collect()),
    }
}

/// The lines of the `---- <name> stdout ----` report of the doctest named `name`.
fn report_named(stdout: &str, name: &str) -> Vec<String> {
    let header = format!("---- {name} stdout ----");
    let mut lines = stdout.lines();
    let mut report = Vec::new();
    while let Some(line) = lines.next() {
        if line == header {
            for line in lines.by_ref() {
                if line.starts_with("---- ") || line == "failures:" {
                    break;
                }
                report.push(line.to_string());
            }
            break;
        }
    }
    report
}

/// The `compile_fail` doctests a run's standard output reports as built, with [`COMPILED`] in
/// their reports: their names.
fn built(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|l| l.strip_prefix("test "))
        .filter_map(|l| l.strip_suffix(" - compile fail ... FAILED"))
        .filter(|name| {
            report_named(stdout, name)
                .iter()
                .any(|l| l.trim() == COMPILED)
        })
        .map(str::to_string)
        .collect()
}

/// The last lines of a run's errors, to name why it failed.
fn tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

/// The files to copy from `root`, as paths from it: what Git tracks or would track (not ignored)
/// in a checkout; in a copy that is not one, every file outside hidden directories and `target/`,
/// and `.cargo/`'s.
fn listed(root: &Path) -> Result<Vec<PathBuf>> {
    let top = crate::documents::git(root, &["rev-parse", "--show-toplevel"])
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out).trim()));
    let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if top.is_some_and(|top| same(&top, root)) {
        let out = crate::documents::git(
            root,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ],
        )
        .ok_or("doctest-controls: `git ls-files` failed in a checkout")?;
        let mut files = Vec::new();
        for name in out.split(|&b| b == 0).filter(|n| !n.is_empty()) {
            let name = std::str::from_utf8(name).map_err(|e| format!("a file name: {e}"))?;
            files.push(PathBuf::from(name));
        }
        return Ok(files);
    }
    let mut found = Vec::new();
    collect_files(root, &|_| false, &|_| true, &mut found)
        .map_err(|e| format!("doctest-controls: {e}"))?;
    let cargo = root.join(".cargo");
    if cargo.is_dir() {
        collect_files(&cargo, &|_| false, &|_| true, &mut found)
            .map_err(|e| format!("doctest-controls: {e}"))?;
    }
    found
        .into_iter()
        .map(|file| {
            file.strip_prefix(root)
                .map(Path::to_path_buf)
                .map_err(|e| format!("{}: {e}", file.display()))
        })
        .collect()
}

/// Copies [`listed`]'s files from `root` into `scratch`, each read and written, so that each
/// copy's modification time is now's: newer than any build in the scratch's target, which an
/// interrupted earlier run may have left planted (`std::fs::copy` keeps a file's times on macOS;
/// TASKS item 204 is the same for `kani.rs`).
fn populate(root: &Path, scratch: &Path) -> Result {
    if scratch.exists() {
        fs::remove_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    }
    let files = listed(root)?;
    if files.is_empty() {
        return Err(format!(
            "doctest-controls: no file to copy from {}",
            root.display()
        ));
    }
    for relative in files {
        let from = root.join(&relative);
        if !from.is_file() {
            continue; // deleted in the working tree
        }
        let bytes = fs::read(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        let to = scratch.join(&relative);
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok(())
}

/// `cargo` in the scratch tree, with the scratch's own target directory. Cargo's quiet mode
/// would drop the harness's `test ... ok` lines, and `RUST_TEST_NOCAPTURE` the reports, so
/// neither reaches it from the environment or a user's configuration.
fn scratch_cargo(tree: &Path, target: &Path, args: &[&str]) -> Result<Output> {
    let shown = args.join(" ");
    cargo()
        .current_dir(tree)
        .env("CARGO_TARGET_DIR", target)
        .env_remove("CARGO_TERM_QUIET")
        .env_remove("RUST_TEST_NOCAPTURE")
        .args(["--config", "term.quiet=false"])
        .args(args)
        .output()
        .map_err(|e| format!("cannot run `cargo {shown}`: {e}"))
}

/// The packages' doctests, unplanted: each must pass.
fn unplanted(tree: &Path, target: &Path, packages: &BTreeSet<String>, when: &str) -> Result {
    for package in packages {
        let out = scratch_cargo(
            tree,
            target,
            &["test", "--package", package.as_str(), "--doc"],
        )?;
        if !out.status.success() {
            return Err(format!(
                "doctest-controls: {package}'s doctests fail {when}, with nothing planted:\n{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                tail(&out.stderr)
            ));
        }
    }
    Ok(())
}

/// Applies `control`'s edits to the tree, and returns each planted file's text before. On any
/// failure it puts back what it planted first.
fn plant(control: &Control, tree: &Path) -> Result<Vec<(PathBuf, String)>> {
    let mut before: Vec<(PathBuf, String)> = Vec::new();
    for edit in control.edits {
        if let Err(e) = plant_one(control, edit, tree, &mut before) {
            restore(&before)?;
            return Err(e);
        }
    }
    Ok(before)
}

/// One of `plant`'s edits, keeping the file's text before the first.
fn plant_one(
    control: &Control,
    edit: &Edit,
    tree: &Path,
    before: &mut Vec<(PathBuf, String)>,
) -> Result {
    let path = tree.join(edit.file);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !before.iter().any(|(p, _)| *p == path) {
        before.push((path.clone(), text.clone()));
    }
    if text.matches(edit.from).count() != 1 {
        return Err(format!(
            "doctest-controls: control {}: an edit's text is not in {} exactly once",
            control.name, edit.file
        ));
    }
    fs::write(&path, text.replacen(edit.from, edit.to, 1))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Rewrites each planted file as it was, with a fresh modification time, so that Cargo rebuilds
/// its crate for the next control.
fn restore(before: &[(PathBuf, String)]) -> Result {
    for (path, text) in before {
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Runs `control` in the tree, and says what was wrong if it was not caught. Restores the tree
/// on every return; a panic stops the run, and the next run's copy starts afresh.
fn run_control(root: &Path, tree: &Path, target: &Path, control: &Control) -> Result<Vec<String>> {
    let before = plant(control, tree)?;
    let result = caught(root, tree, target, control);
    restore(&before)?;
    result
}

/// One package's doctests, as a control's plant left them: its name, the run's standard output,
/// and its errors.
struct Run {
    package: String,
    stdout: String,
    stderr: Vec<u8>,
}

/// Whether the planted `control` is caught; returns the other doctests its plant let build.
fn caught(root: &Path, tree: &Path, target: &Path, control: &Control) -> Result<Vec<String>> {
    let mut linted = BTreeSet::new();
    for edit in control.edits {
        linted.insert(package_of(root, edit.file)?);
    }
    for package in &linted {
        let out = scratch_cargo(
            tree,
            target,
            &[
                "clippy",
                "--package",
                package.as_str(),
                "--lib",
                "--",
                "-D",
                "warnings",
            ],
        )?;
        if !out.status.success() {
            return Err(format!(
                "doctest-controls: control {}: the plant does not build, or Clippy refuses it, in {package}:\n{}",
                control.name,
                tail(&out.stderr)
            ));
        }
    }
    let mut wanted = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    for doctest in control.doctests {
        let path = tree.join(doctest.file);
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let block = block_of(&text, doctest.line)
            .map_err(|why| format!("doctest-controls: control {}: {why}", control.name))?;
        let package = package_of(root, doctest.file)?;
        if !runs.iter().any(|r| r.package == package) {
            let out = scratch_cargo(
                tree,
                target,
                &["test", "--package", package.as_str(), "--doc"],
            )?;
            runs.push(Run {
                package: package.clone(),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: out.stderr,
            });
        }
        wanted.push((doctest.file, block.fence, package));
    }
    let mut problems = Vec::new();
    let mut named = Vec::new();
    for (file, fence, package) in &wanted {
        let Some(run) = runs.iter().find(|r| r.package == *package) else {
            continue;
        };
        match outcome(&run.stdout, file, *fence) {
            Outcome::Compiled => named.push(format!("{file} (line {fence})")),
            Outcome::Refused => problems.push(format!(
                "{file} (line {fence}) is still refused: the plant does not lift its refusal"
            )),
            Outcome::Other(report) => problems.push(format!(
                "{file} (line {fence}) failed, but not by building:\n    {}",
                report.join("\n    ")
            )),
            Outcome::Ambiguous(names) => problems.push(format!(
                "{file} (line {fence}) names {} doctests, not one: {}",
                names.len(),
                names.join("; ")
            )),
            Outcome::NotRun if !run.stdout.lines().any(|l| l.starts_with("test ")) => problems
                .push(format!(
                    "{file} (line {fence}): {package}'s doctests did not run:\n{}",
                    tail(&run.stderr)
                )),
            Outcome::NotRun => problems.push(format!(
                "{file} (line {fence}): rustdoc reported nothing of it in {package}'s doctests"
            )),
        }
    }
    if !problems.is_empty() {
        return Err(format!(
            "doctest-controls: control {} was not caught:\n  {}",
            control.name,
            problems.join("\n  ")
        ));
    }
    let mut also: Vec<String> = runs.iter().flat_map(|r| built(&r.stdout)).collect();
    also.retain(|name| {
        !wanted
            .iter()
            .any(|(file, fence, _)| names_it(name, file, *fence))
    });
    println!(
        "xtask: doctest-controls: control {} caught by {}",
        control.name,
        named.join(", ")
    );
    Ok(also)
}

/// `cargo xtask doctest-controls`: the gate, then each control.
pub(crate) fn run() -> Result {
    gate()?;
    controls()
}

/// Each control, in a scratch copy of the tree; what `check` runs after its own run of the gate.
pub(crate) fn controls() -> Result {
    let started = Instant::now();
    let root = repo_root();
    let tree = target_dir().join(SCRATCH).join("tree");
    let target = target_dir().join(SCRATCH).join("target");
    populate(&root, &tree)?;
    let mut packages = BTreeSet::new();
    for control in CONTROLS {
        for doctest in control.doctests {
            packages.insert(package_of(&root, doctest.file)?);
        }
    }
    unplanted(&tree, &target, &packages, "before the controls")?;
    for control in CONTROLS {
        let also = run_control(&root, &tree, &target, control)?;
        if !also.is_empty() {
            println!(
                "xtask: doctest-controls:   its plant also let build: {}",
                also.join(", ")
            );
        }
    }
    unplanted(&tree, &target, &packages, "after the controls")?;
    println!(
        "xtask: doctest-controls: {} controls, each caught, in {:.0} s",
        CONTROLS.len(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "src/lib.rs";

    /// A fence of three backticks and `info`, as a line of a `///` comment. The fences are built
    /// here, so that no line of this file holds one the gate would read.
    fn fence(info: &str) -> String {
        format!("/// {}{info}", "`".repeat(3))
    }

    /// A source with two `compile_fail` blocks (fences at lines 2 and 6) and a plain one.
    fn source() -> String {
        [
            "/// Text.".to_string(),
            fence("compile_fail,E0616"),
            "/// let a = 1;".to_string(),
            fence(""),
            "///".to_string(),
            fence("compile_fail"),
            "/// let b = 2;".to_string(),
            fence(""),
            fence(""),
            "/// let c = 3;".to_string(),
            fence(""),
            "pub struct S;".to_string(),
        ]
        .join("\n")
    }

    fn read_source(file: &str) -> Option<String> {
        (file == FILE).then(source)
    }

    const fn doctest(line: &'static str) -> Doctest {
        Doctest { file: FILE, line }
    }

    #[test]
    fn blocks_are_found_by_their_fences() {
        assert_eq!(
            blocks(&source()),
            vec![Block { fence: 2, end: 4 }, Block { fence: 6, end: 8 }]
        );
        let backticks = "`".repeat(3);
        let tildes = "~".repeat(3);
        let longer = "`".repeat(4);
        // Other forms rustdoc accepts: the word among others, a space, tildes, a longer fence,
        // indented, an inner doc comment.
        for (opening, closing) in [
            (format!("/// {backticks}rust,compile_fail"), fence("")),
            (format!("/// {backticks} compile_fail"), fence("")),
            (format!("/// {tildes}compile_fail"), format!("/// {tildes}")),
            (format!("/// {longer}compile_fail"), format!("/// {longer}")),
            (format!("///   {backticks}compile_fail"), fence("")),
            (
                format!("//! {backticks}compile_fail"),
                format!("//! {backticks}"),
            ),
        ] {
            let text = [opening.as_str(), "/// let x = 1;", closing.as_str()].join("\n");
            assert_eq!(blocks(&text), vec![Block { fence: 1, end: 3 }], "{opening}");
        }
        assert!(blocks("let s = 1;\n").is_empty());
        assert!(blocks(&fence("compile_failure")).is_empty());
    }

    #[test]
    fn a_block_closes_as_rustdoc_closes_it() {
        // A fence with an info string, or a shorter one, does not close a block.
        let text = [
            format!("/// {}compile_fail", "`".repeat(4)),
            fence("text"),
            fence(""),
            format!("/// {}", "`".repeat(4)),
        ]
        .join("\n");
        assert_eq!(blocks(&text), vec![Block { fence: 1, end: 4 }]);
        // One left open ends with its doc comment, and the next item's block is its own.
        let text = [
            fence("compile_fail"),
            "/// let x = 1;".to_string(),
            "pub struct A;".to_string(),
            fence("compile_fail"),
            "/// let y = 2;".to_string(),
            fence(""),
        ]
        .join("\n");
        assert_eq!(
            blocks(&text),
            vec![Block { fence: 1, end: 2 }, Block { fence: 4, end: 6 }]
        );
        // A fence inside another code block is that block's text.
        let text = [
            fence("text"),
            fence("compile_fail"),
            fence(""),
            fence("compile_fail"),
            "/// let z = 3;".to_string(),
            fence(""),
        ]
        .join("\n");
        assert_eq!(blocks(&text), vec![Block { fence: 4, end: 6 }]);
    }

    #[test]
    fn a_line_names_its_block_only_inside_one_and_once() {
        assert_eq!(
            block_of(&source(), "/// let b = 2;"),
            Ok(Block { fence: 6, end: 8 })
        );
        assert!(block_of(&source(), "/// let c = 3;").is_err());
        assert!(block_of(&source(), "/// let z = 9;").is_err());
        assert!(block_of(&source(), "/// Text.").is_err());
    }

    #[test]
    fn fences_the_gate_does_not_read_are_found() {
        let fenced = format!("{}compile_fail", "`".repeat(3));
        let attribute = format!("#[doc = \"{fenced}\"]");
        let block_comment = format!(" * {fenced}");
        let text = [
            fence("compile_fail"),
            "/// let x = 1;".to_string(),
            fence(""),
            attribute.clone(),
            block_comment,
            "let s = \"`compile_fail`\";".to_string(),
        ]
        .join("\n");
        assert_eq!(unread_fences(&text), vec![4, 5]);
        assert!(holds_fence(&attribute));
        assert!(!holds_fence("a `compile_fail` doctest"));
        assert_eq!(
            included_docs("#![doc = include_str!(\"../README.md\")]\n#[doc = \"x\"]\n"),
            vec!["../README.md"]
        );
    }

    // The controls' doctests and edits are `'static`, so the test's are constants.
    const A: Doctest = doctest("/// let a = 1;");
    const B: Doctest = doctest("/// let b = 2;");
    const C: Doctest = doctest("/// let c = 3;");
    const RENAME: Edit = Edit {
        file: FILE,
        from: "pub struct S;",
        to: "pub struct T;",
    };
    /// A text found on several lines of the source.
    const EVERY_COMMENT: Edit = Edit {
        file: FILE,
        from: "///",
        to: "//",
    };
    /// A text inside the first `compile_fail` block: an edit of the doctest itself.
    const IN_THE_DOCTEST: Edit = Edit {
        file: FILE,
        from: "/// let a = 1;",
        to: "/// let a = 2;",
    };

    #[test]
    fn the_gate_names_what_is_wrong() {
        let sources = vec![(FILE.to_string(), source())];
        let both = [Control {
            name: "both",
            edits: &[RENAME],
            doctests: &[A, B],
        }];
        assert_eq!(
            problems(&both, &sources, &read_source),
            Vec::<String>::new()
        );
        let one = [Control {
            name: "one",
            edits: &[],
            doctests: &[A],
        }];
        assert_eq!(
            problems(&one, &sources, &read_source),
            vec!["src/lib.rs:6: a `compile_fail` doctest no control names".to_string()]
        );
        let outside = [Control {
            name: "outside",
            edits: &[],
            doctests: &[A, B, C],
        }];
        assert_eq!(
            problems(&outside, &sources, &read_source),
            vec!["control outside: a doctest in src/lib.rs: its line 10 is in no `compile_fail` block".to_string()]
        );
        let twice = [Control {
            name: "twice",
            edits: &[EVERY_COMMENT],
            doctests: &[A, B],
        }];
        assert_eq!(
            problems(&twice, &sources, &read_source),
            vec!["control twice: an edit's text is in src/lib.rs 11 times, not once".to_string()]
        );
        let itself = [Control {
            name: "itself",
            edits: &[IN_THE_DOCTEST],
            doctests: &[A, B],
        }];
        assert_eq!(
            problems(&itself, &sources, &read_source),
            vec!["control itself: an edit changes the `compile_fail` doctest at src/lib.rs:2 itself, not the code it tries".to_string()]
        );
        let none = [
            Control {
                name: "none",
                edits: &[RENAME],
                doctests: &[],
            },
            Control {
                name: "both",
                edits: &[],
                doctests: &[A, B],
            },
        ];
        assert_eq!(
            problems(&none, &sources, &read_source),
            vec!["control none: names no doctest".to_string()]
        );
        let taken = [
            Control {
                name: "same",
                edits: &[],
                doctests: &[A],
            },
            Control {
                name: "same",
                edits: &[],
                doctests: &[B],
            },
        ];
        assert_eq!(
            problems(&taken, &sources, &read_source),
            vec!["control same: its name is taken".to_string()]
        );
    }

    #[test]
    fn the_gate_fails_closed_where_it_does_not_read() {
        let fenced = format!("{}compile_fail", "`".repeat(3));
        let attribute = format!("#[doc = \"{fenced}\"]\npub struct S;");
        let sources = vec![("src/attr.rs".to_string(), attribute)];
        let nothing = |_: &str| None::<String>;
        assert_eq!(
            problems(&[], &sources, &nothing),
            vec!["src/attr.rs:1: a `compile_fail` fence outside a line doc comment, which the gate does not read: write the doctest in `///` or `//!` lines".to_string()]
        );
        let including = vec![(
            "src/lib.rs".to_string(),
            "#![doc = include_str!(\"../README.md\")]\n".to_string(),
        )];
        let markdown = |file: &str| (file == "src/../README.md").then(|| fenced.clone());
        assert_eq!(
            problems(&[], &including, &markdown),
            vec!["src/lib.rs: includes src/../README.md as documentation, and it holds a `compile_fail` fence, which the gate does not read".to_string()]
        );
    }

    /// A report as rustdoc 1.100.0 writes one: names with spaces, a failure with [`COMPILED`],
    /// another with some other error, one ignored, and two doctests at one file and line (a doc
    /// comment a macro repeats).
    fn report() -> String {
        [
            "running 6 tests",
            "test src/lib.rs - S (line 2) - compile fail ... FAILED",
            "test src/lib.rs - S (line 6) - compile fail ... ok",
            "test src/lib.rs - T (line 12) - compile fail ... FAILED",
            "test src/lib.rs - U (line 20) - compile fail ... ignored",
            "test src/lib.rs - m::A (line 30) - compile fail ... FAILED",
            "test src/lib.rs - m::B (line 30) - compile fail ... ok",
            "",
            "failures:",
            "",
            "---- src/lib.rs - S (line 2) stdout ----",
            COMPILED,
            "",
            "---- src/lib.rs - T (line 12) stdout ----",
            "error: some other failure",
            "---- src/lib.rs - m::A (line 30) stdout ----",
            COMPILED,
            "",
            "failures:",
            "    src/lib.rs - S (line 2)",
            "    src/lib.rs - T (line 12)",
            "    src/lib.rs - m::A (line 30)",
        ]
        .join("\n")
    }

    #[test]
    fn a_report_is_read_for_each_doctest() {
        assert_eq!(outcome(&report(), FILE, 2), Outcome::Compiled);
        assert_eq!(outcome(&report(), FILE, 6), Outcome::Refused);
        assert_eq!(
            outcome(&report(), FILE, 12),
            Outcome::Other(vec!["error: some other failure".to_string()])
        );
        assert_eq!(
            outcome(&report(), FILE, 20),
            Outcome::Other(vec!["rustdoc reported it `ignored`".to_string()])
        );
        assert!(matches!(
            outcome(&report(), FILE, 30),
            Outcome::Ambiguous(names) if names.len() == 2
        ));
        assert_eq!(outcome(&report(), FILE, 40), Outcome::NotRun);
        assert_eq!(outcome(&report(), "src/other.rs", 2), Outcome::NotRun);
        // A line number that only begins another's is not it.
        assert_eq!(outcome(&report(), FILE, 1), Outcome::NotRun);
        // T failed, but not by building: it is not listed as built.
        assert_eq!(
            built(&report()),
            vec!["src/lib.rs - S (line 2)", "src/lib.rs - m::A (line 30)"]
        );
    }

    /// A failure whose report lacks rustdoc's words is never taken for a caught control.
    #[test]
    fn only_rustdoc_s_words_catch_a_control() {
        let other = report().replace(COMPILED, "Test compiled, but it is marked compile_fail.");
        assert!(matches!(outcome(&other, FILE, 2), Outcome::Other(_)));
    }

    #[test]
    fn a_package_is_its_nearest_manifest_s() {
        assert_eq!(
            package_name("[workspace]\nmembers = []\n[package]\nname = \"origins-sync\"\n"),
            Some("origins-sync".to_string())
        );
        assert_eq!(package_name("[workspace]\nname = \"x\"\n"), None);
        let root = repo_root();
        assert_eq!(package_of(&root, HANDLES).unwrap(), "framekernel");
        assert_eq!(package_of(&root, TRAP).unwrap(), "origins-frame");
        assert_eq!(package_of(&root, CONTEXTS).unwrap(), "origins-sync");
    }

    /// A copy that is not a checkout (here, inside the target directory, which Git ignores) is
    /// walked: its files and `.cargo/`'s, not its hidden directories' or `target/`'s.
    #[test]
    fn a_copy_that_is_not_a_checkout_is_walked() {
        let copy = target_dir().join(format!("doctest-listed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&copy);
        for file in [
            "a.rs",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            ".hidden/b.rs",
            "target/c.rs",
        ] {
            let path = copy.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "x").unwrap();
        }
        let mut found = listed(&copy).unwrap();
        found.sort();
        let _ = fs::remove_dir_all(&copy);
        assert_eq!(
            found,
            vec![
                PathBuf::from(".cargo/config.toml"),
                PathBuf::from("a.rs"),
                PathBuf::from("rust-toolchain.toml"),
            ]
        );
    }

    /// The tree's controls: each text and line found once, each `compile_fail` doctest in the
    /// tree named by one, and no fence where the gate does not read.
    #[test]
    fn the_tree_s_controls_apply() {
        let root = repo_root();
        let sources = sources(&root).unwrap();
        let read = |file: &str| fs::read_to_string(root.join(file)).ok();
        assert_eq!(problems(CONTROLS, &sources, &read), Vec::<String>::new());
    }
}
