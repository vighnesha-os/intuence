//! ONBF's two parsers compared (ONBF §13 item 6; TASKS item 164).
//!
//! Every input is rendered by both sides in the text of `tests/onbf-nversion/VERDICT.md`, and the
//! two renderings must be equal stage by stage. The inputs are the corpus (the fuzz seeds, the
//! files `corpus/INDEX` lists, and the images the build writes) and the mutation sweeps generated
//! from it ([`sweep`]). A difference is a specification bug: it is reported with the input, the
//! stage and both lines, and the run fails unless `known-disagreements` lists it under the
//! coordinating session's number (contract Q6).
//!
//! This crate's author never read the first implementation or its adapter: the first side is
//! only a function that returns text.
#![forbid(unsafe_code)]

pub mod cli;
pub mod corpus;
pub mod sweep;

use std::collections::BTreeMap;

/// One side's renderer (VERDICT.md §2).
pub type Render = fn(&[u8], &str) -> String;

/// One input: its name, its mode and its bytes.
#[derive(Clone, Debug)]
pub struct Input {
    pub name: String,
    pub source: &'static str,
    pub mode: String,
    pub bytes: Vec<u8>,
}

/// The stages a verdict may hold, in order (VERDICT.md §3, §4, §5).
pub const STAGES: [&str; 7] = [
    "structure",
    "digest",
    "sigblock",
    "integrity",
    "manifest",
    "relocs",
    "merkle",
];

/// One stage of a verdict: its result line and its detail lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub name: String,
    pub result: String,
    pub lines: Vec<String>,
}

/// A verdict cut into its stages, with refusal reasons stripped (VERDICT.md §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub preamble: Vec<String>,
    pub stages: Vec<Stage>,
}

const RESULTS: [&str; 6] = [
    "ok",
    "refused",
    "skipped",
    "unimplemented",
    "none",
    "unchecked",
];

pub fn parse(verdict: &str) -> Parsed {
    let mut preamble = Vec::new();
    let mut stages: Vec<Stage> = Vec::new();
    for raw in verdict.lines() {
        // A reason after ` # ` is never compared.
        let line = match raw.split_once(" # ") {
            Some((head, _)) if head.ends_with(" refused") => head,
            _ => raw,
        };
        let mut words = line.split(' ');
        let first = words.next().unwrap_or("");
        let second = words.next().unwrap_or("");
        if STAGES.contains(&first) && RESULTS.contains(&second) {
            stages.push(Stage {
                name: first.to_owned(),
                result: second.to_owned(),
                lines: vec![line.to_owned()],
            });
        } else if let Some(stage) = stages.last_mut() {
            if line != "end" {
                stage.lines.push(line.to_owned());
            }
        } else {
            preamble.push(line.to_owned());
        }
    }
    Parsed { preamble, stages }
}

/// How a disagreement shows (for triage only: every one is a disagreement).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// One side accepts the whole input and the other refuses it.
    Outcome,
    /// Both refuse, at different stages.
    Stage,
    /// The same stage outcomes, with different fields.
    Fields,
    /// The preamble differs: the mode, or a malformed verdict.
    Form,
}

#[derive(Clone, Debug)]
pub struct Disagreement {
    pub input: String,
    pub source: &'static str,
    pub mode: String,
    pub stage: String,
    pub class: Class,
    pub first: Vec<String>,
    pub second: Vec<String>,
}

fn accepted(p: &Parsed) -> bool {
    !p.stages.is_empty()
        && p.stages
            .iter()
            .all(|s| s.result != "refused" && s.result != "skipped")
}

fn refused_at(p: &Parsed) -> Option<&str> {
    p.stages
        .iter()
        .find(|s| s.result == "refused")
        .map(|s| s.name.as_str())
}

/// What one comparison of one input found.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Stages compared, by name: those that ran on both sides and agreed.
    pub compared: Vec<String>,
    /// Stages the first side marked `unimplemented`.
    pub unimplemented: Vec<String>,
    /// Whether comparing stopped at an unimplemented stage the second side refused (§3.1).
    pub stopped: bool,
    /// Whether both sides passed the content digest (`digest ok`).
    pub past_digest: bool,
    pub disagreement: Option<Disagreement>,
}

/// Compares the two sides' verdicts on one input (VERDICT.md §3.1).
pub fn compare(input: &Input, first: &str, second: &str) -> Outcome {
    let a = parse(first);
    let b = parse(second);
    let mut out = Outcome::default();
    let digest_ok = |p: &Parsed| {
        p.stages
            .iter()
            .any(|s| s.name == "digest" && s.result == "ok")
    };
    out.past_digest = digest_ok(&a) && digest_ok(&b);
    let disagree = |stage: &str, class: Class, fa: Vec<String>, fb: Vec<String>| Disagreement {
        input: input.name.clone(),
        source: input.source,
        mode: input.mode.clone(),
        stage: stage.to_owned(),
        class,
        first: fa,
        second: fb,
    };
    if a.preamble != b.preamble {
        out.disagreement = Some(disagree("preamble", Class::Form, a.preamble, b.preamble));
        return out;
    }
    let mut i = 0;
    loop {
        let (sa, sb) = (a.stages.get(i), b.stages.get(i));
        match (sa, sb) {
            (None, None) => break,
            (Some(sa), Some(sb)) if sa.name == sb.name && sa.result == "unimplemented" => {
                out.unimplemented.push(sa.name.clone());
                if sb.result == "refused" {
                    out.stopped = true;
                    break;
                }
            }
            // Two equal `skipped` lines compare nothing: a stage counts only where it ran.
            (Some(sa), Some(sb)) if sa == sb => {
                if sa.result != "skipped" {
                    out.compared.push(sa.name.clone());
                }
            }
            _ => {
                let stage = sa.or(sb).map_or("end", |s| s.name.as_str()).to_owned();
                let class = if accepted(&a) != accepted(&b) {
                    Class::Outcome
                } else if refused_at(&a) != refused_at(&b) {
                    Class::Stage
                } else {
                    Class::Fields
                };
                let fa = sa.map(|s| s.lines.clone()).unwrap_or_default();
                let fb = sb.map(|s| s.lines.clone()).unwrap_or_default();
                out.disagreement = Some(disagree(&stage, class, fa, fb));
                break;
            }
        }
        i += 1;
    }
    out
}

/// One listed disagreement (contract Q6): the coordinating session's `D164-n`, the stage and the
/// input's name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Known {
    pub id: String,
    pub stage: String,
    pub input: String,
}

/// Reads `known-disagreements`: `D164-<n> <stage> <input>` a line; `#` starts a comment.
pub fn known(text: &str) -> Result<Vec<Known>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.splitn(3, ' ');
        let (id, stage, input) = (words.next(), words.next(), words.next());
        match (id, stage, input) {
            (Some(id), Some(stage), Some(input))
                if id.starts_with("D164-") && STAGES.contains(&stage) =>
            {
                out.push(Known {
                    id: id.to_owned(),
                    stage: stage.to_owned(),
                    input: input.to_owned(),
                });
            }
            _ => return Err(format!("known-disagreements line {}: `{line}`", n + 1)),
        }
    }
    Ok(out)
}

/// The whole run's findings.
#[derive(Debug, Default)]
pub struct Report {
    pub inputs: usize,
    pub by_source: BTreeMap<&'static str, usize>,
    /// Inputs compared at each stage.
    pub compared: BTreeMap<String, usize>,
    pub unimplemented: BTreeMap<String, usize>,
    pub stopped: usize,
    /// Resealed inputs (VERDICT.md's sweeps whose content digest was recomputed) that both sides
    /// passed the digest of: a reseal that stopped working would leave this at zero (control C-e).
    pub resealed_past_digest: usize,
    pub disagreements: Vec<Disagreement>,
    pub panics: Vec<String>,
}

/// The sweeps whose inputs are resealed ([`sweep::reseal`]).
const RESEALED: [&str; 4] = [
    "+flip-resealed:",
    "+field:",
    "+content-resealed:",
    "+manifest-flip:",
];

/// Renders every input on both sides and compares them. A panic on either side is a finding of
/// its own (VERDICT.md §2).
pub fn run(inputs: &[Input], first: Render, second: Render) -> Report {
    let mut r = Report::default();
    for input in inputs {
        r.inputs += 1;
        *r.by_source.entry(input.source).or_default() += 1;
        let a = std::panic::catch_unwind(|| first(&input.bytes, &input.mode));
        let b = std::panic::catch_unwind(|| second(&input.bytes, &input.mode));
        let (a, b) = match (a, b) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                let side = match (a.is_err(), b.is_err()) {
                    (true, true) => "both sides",
                    (true, false) => "the first side",
                    _ => "the second side",
                };
                r.panics
                    .push(format!("{} ({}): {side} panicked", input.name, input.mode));
                continue;
            }
        };
        let o = compare(input, &a, &b);
        for s in o.compared {
            *r.compared.entry(s).or_default() += 1;
        }
        for s in o.unimplemented {
            *r.unimplemented.entry(s).or_default() += 1;
        }
        r.stopped += usize::from(o.stopped);
        let resealed = RESEALED.iter().any(|k| input.name.contains(k));
        r.resealed_past_digest += usize::from(resealed && o.past_digest);
        if let Some(d) = o.disagreement {
            r.disagreements.push(d);
        }
    }
    r
}
