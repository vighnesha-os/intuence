//! `cargo xtask check`'s gate on what the developer alpha says about itself (TASKS item 255; the coordinating
//! session's ruling on item 253's contract, Q5).
//!
//! The alpha's first page and the package's texts tell a tester what it must not be trusted with, from one file
//! ([`FILE`]). Each sentence there names the rows of the requirements matrix it rests on, with the state each
//! row had when the sentence was written. The gate reads the matrix with the requirements gate's own reader and
//! fails when a row is not there, or when its state is another one: somebody then has to read the sentence
//! again before the alpha says it once more. It compares the state and not the row's text, which can be
//! reworded without a limit having gone.
//!
//! **What it does not see:** whether the rows a sentence names are the right ones, and whether a limit is
//! missing that should be there.
//!
//! It also holds the pages' words to the document that decides them ([`SCREENS`]): the kernel's tests compare
//! what the kernel writes with [`PAGES`], and the gate compares those files with the document's blocks of text. So
//! a change to the document alone fails in `check`, the one job that runs then (TASKS item 229).

use framekernel::alpha_page::LIMITS;

use crate::requirements::State;
use crate::{Result, repo_root, roadmap};

/// The file, which the kernel includes as [`LIMITS`].
const FILE: &str = "framekernel/src/alpha_limits.txt";

/// The document that decides the pages' words.
const SCREENS: &str = "docs/design/ALPHA_SCREENS.md";

/// The files the kernel's tests read the pages from, in the document's order.
const PAGES: [&str; 5] = [
    "framekernel/src/alpha_page/first.txt",
    "framekernel/src/alpha_page/first-kvm.txt",
    "framekernel/src/alpha_page/last.txt",
    "framekernel/src/alpha_page/last-kvm.txt",
    "framekernel/src/alpha_page/last-report.txt",
];

/// The pages `document` shows: what stands in its blocks of text.
fn pages(document: &str) -> Vec<&str> {
    document
        .split("```text\n")
        .skip(1)
        .filter_map(|rest| rest.split_once("```").map(|(page, _)| page))
        .collect()
}

/// Why `files` are not the pages `document` shows.
fn other_pages(document: &str, files: [&str; PAGES.len()]) -> Option<String> {
    let shown = pages(document);
    if shown.len() != files.len() {
        return Some(format!(
            "{SCREENS} shows {} blocks of text, not {}",
            shown.len(),
            files.len()
        ));
    }
    PAGES
        .iter()
        .zip(shown.iter().zip(files))
        .find(|(_, (shown, file))| **shown != *file)
        .map(|(path, _)| format!("{path} is not the page {SCREENS} shows"))
}

/// A sentence, and the rows it rests on, each with its recorded state.
type Limit<'a> = (&'a str, Vec<(&'a str, &'a str)>);

/// The limits in `text`, or every problem it has.
fn parse(text: &str) -> std::result::Result<Vec<Limit<'_>>, Vec<String>> {
    let mut limits: Vec<Limit<'_>> = Vec::new();
    let mut problems = Vec::new();
    for (number, line) in (1..).zip(text.lines()) {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            limits.push((line, Vec::new()));
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        match (words.as_slice(), limits.last_mut()) {
            (&[row, state], Some((_, rows))) => rows.push((row, state)),
            (_, None) => problems.push(format!("{FILE}:{number}: a row before any sentence")),
            _ => problems.push(format!(
                "{FILE}:{number}: not a row and its state: {line:?}"
            )),
        }
    }
    for (sentence, rows) in &limits {
        if rows.is_empty() {
            problems.push(format!("{FILE}: no row holds {sentence:?}"));
        }
    }
    if limits.is_empty() {
        problems.push(format!("{FILE}: no sentence was read"));
    }
    if problems.is_empty() {
        Ok(limits)
    } else {
        Err(problems)
    }
}

/// How many sentences `text` has and how many rows they name, if every row is in `states` with the state
/// recorded.
fn check<'a>(
    text: &str,
    state: impl Fn(&str) -> Option<&'a str>,
) -> std::result::Result<(usize, usize), Vec<String>> {
    let limits = parse(text)?;
    let mut problems = Vec::new();
    for (sentence, rows) in &limits {
        for (row, recorded) in rows {
            match state(row) {
                None => problems.push(format!(
                    "{sentence:?} rests on {row}, which is no row of the matrix"
                )),
                Some(now) if now != *recorded => problems.push(format!(
                    "{sentence:?} rests on {row}, which was {recorded} when it was written and is {now} now"
                )),
                Some(_) => {}
            }
        }
    }
    if problems.is_empty() {
        Ok((
            limits.len(),
            limits.iter().map(|(_, rows)| rows.len()).sum(),
        ))
    } else {
        Err(problems)
    }
}

/// The gate.
pub(crate) fn gate() -> Result {
    let rows = roadmap::matrix()?;
    let state = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .map(|row| row.state.map_or("-", State::named))
    };
    let (limits, named) = check(LIMITS, state).map_err(|problems| {
        format!(
            "the limits the alpha tells a tester do not rest on the matrix as it is (read each sentence again, change it with docs/design/ALPHA_SCREENS.md if it is no longer true, and write the new state in {FILE}):\n  {}",
            problems.join("\n  ")
        )
    })?;
    let read = |path: &str| {
        std::fs::read_to_string(repo_root().join(path))
            .map_err(|e| format!("limits gate: {path}: {e}"))
    };
    let mut files = [const { String::new() }; PAGES.len()];
    for (text, file) in files.iter_mut().zip(PAGES) {
        *text = read(file)?;
    }
    if let Some(why) = other_pages(&read(SCREENS)?, files.each_ref().map(String::as_str)) {
        return Err(format!(
            "the alpha's pages: {why} (the document decides the words: copy its block to the file, then change the kernel until its tests pass)"
        ));
    }
    println!(
        "xtask: limits gate: {limits} limits the alpha tells a tester, resting on {named} rows of the matrix, each in the state recorded with it; the pages' {} blocks of text are as {SCREENS} shows them",
        PAGES.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# About this.\n\nNever do it.\n  S1-01 partial\n  S1-02 not-started\n\nNor this.\n  A5-K1 built\n";

    fn state(id: &str) -> Option<&'static str> {
        match id {
            "S1-01" => Some("partial"),
            "S1-02" => Some("not-started"),
            "A5-K1" => Some("built"),
            _ => None,
        }
    }

    #[test]
    fn the_tree_passes_and_its_sentences_are_the_pages() {
        gate().unwrap();
        let sentences: Vec<&str> = parse(LIMITS).unwrap().into_iter().map(|(s, _)| s).collect();
        assert_eq!(
            sentences,
            framekernel::alpha_page::limits().collect::<Vec<_>>()
        );
        assert_eq!(check(TEXT, state), Ok((2, 3)));
    }

    #[test]
    fn a_row_in_another_state_or_gone_fails_and_names_the_sentence() {
        let done = check(TEXT, |id| {
            if id == "S1-02" {
                Some("done")
            } else {
                state(id)
            }
        });
        assert_eq!(
            done,
            Err(vec![
                "\"Never do it.\" rests on S1-02, which was not-started when it was written and is done now"
                    .to_string()
            ])
        );
        let gone = check(TEXT, |id| if id == "A5-K1" { None } else { state(id) });
        assert_eq!(
            gone,
            Err(vec![
                "\"Nor this.\" rests on A5-K1, which is no row of the matrix".to_string()
            ])
        );
    }

    #[test]
    fn a_file_that_is_not_whole_fails() {
        for (text, says) in [
            ("", "no sentence was read"),
            ("# Only this.\n", "no sentence was read"),
            ("A sentence.\n", "no row holds"),
            (
                "  S1-01 partial\nA sentence.\n  S1-01 partial\n",
                "a row before any sentence",
            ),
            ("A sentence.\n  S1-01\n", "not a row and its state"),
            (
                "A sentence.\n  S1-01 partial today\n",
                "not a row and its state",
            ),
        ] {
            let problems = check(text, state).unwrap_err();
            assert!(
                problems.iter().any(|p| p.contains(says)),
                "{text:?}: {problems:?}"
            );
        }
    }

    #[test]
    fn a_page_that_is_not_the_documents_fails() {
        let files = ["One.\n", "Two.\n", "Three.\n", "Four.\n", "Five.\n"];
        let block = |page: &str| format!("Words.\n```text\n{page}```\n");
        let document = files.map(block).concat() + "```\nNot this.\n```\n";
        assert_eq!(pages(&document), files);
        assert_eq!(other_pages(&document, files), None);
        for (at, path) in PAGES.iter().enumerate() {
            let mut changed = files;
            changed[at] = "Six.\n";
            let why = other_pages(&document, changed).unwrap();
            assert!(why.starts_with(path), "{why}");
        }
        // A block more, or one that has no end, is another number of blocks.
        let last = document.rfind("Five.").unwrap();
        for document in [document.clone() + &block("Six.\n"), document[..last].into()] {
            let count = other_pages(&document, files);
            assert!(count.is_some_and(|why| why.contains("not 5")));
        }
    }
}
