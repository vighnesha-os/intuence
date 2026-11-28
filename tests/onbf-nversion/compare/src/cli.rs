//! The comparison's run, as one function its two clients call: the command line (`main.rs`) and
//! `cargo xtask onbf-nversion`, which calls it in process (ADR-0011 Amendment 4, T1). It prints
//! nothing: it returns its report.
//!
//! ```text
//! [--full] [--images DIR] [--out FILE] [--show NAME] [--self]
//! ```
//!
//! - `--full`: the whole sweep (CI); without it, the fast form `cargo xtask check` runs.
//! - `--images DIR`: also read the images the build wrote there.
//! - `--out FILE`: write every disagreement there.
//! - `--show NAME`: both verdicts of every input whose name contains NAME, and nothing compared.
//! - `--self`: compare the second side with itself, which checks the run's own wiring, sizes and
//!   time, and nothing about the specification.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use crate::sweep::{self, Level};
use crate::{Input, Render, corpus, known, run};

/// The first side, once its adapter has landed (contract Q1). Until then, only `--self` runs.
fn first_side() -> Option<Render> {
    None
}

/// The least each stage must be reached, compared or marked `unimplemented`, so that a sweep that
/// silently stops reaching a stage fails the run (control C-e). Fast form, then full; see
/// [`RESEALED_FULL`] for where the figures come from.
const MINIMUM: [(&str, usize, usize); 9] = [
    ("structure", 1000, 175_000),
    ("digest", 350, 35_000),
    ("sigblock", 350, 30_000),
    ("binding", 350, 30_000),
    ("integrity", 130, 20_000),
    ("ocbor", 130, 12_000),
    ("manifest", 100, 12_000),
    ("relocs", 50, 3_000),
    ("merkle", 5, 5),
];
/// The stages a declared case covers wholly (VERDICT.md §3.3, U1): every other stage must be
/// really compared on at least one input.
const WHOLLY_DECLARED: [&str; 1] = ["binding"];
/// The least the resealed inputs must pass the content digest, fast form and full (control C-e).
/// Each minimum here is about a quarter of what the sweep reached on 2026-11-28 (contract §5).
const RESEALED_FAST: usize = 40;
const RESEALED_FULL: usize = 20_000;
/// The fuzz seeds, read from four directories: eight in each (TASKS item 144; VERDICT.md §7).
const SEEDS: usize = 32;

struct Args {
    level: Level,
    images: Option<PathBuf>,
    out: Option<PathBuf>,
    show: Option<String>,
    itself: bool,
}

fn args(given: &[String]) -> Result<Args, String> {
    let mut a = Args {
        level: Level::Fast,
        images: None,
        out: None,
        show: None,
        itself: false,
    };
    let mut it = given.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--full" => a.level = Level::Full,
            "--self" => a.itself = true,
            "--images" => a.images = Some(it.next().ok_or("--images needs a directory")?.into()),
            "--out" => a.out = Some(it.next().ok_or("--out needs a file")?.into()),
            "--show" => a.show = Some(it.next().ok_or("--show needs a name")?.clone()),
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(a)
}

/// What a run found: whether it passed, and its report.
#[derive(Debug)]
pub struct Finished {
    pub agreed: bool,
    pub report: String,
}

/// One run with `given` arguments. An error is a run that could not be made (a missing file, a
/// bad argument), not a disagreement.
pub fn cli(given: &[String]) -> Result<Finished, String> {
    let a = args(given)?;
    let first: Render = match (first_side(), a.itself) {
        (_, true) => onbf_second::render,
        (Some(f), false) => f,
        (None, false) => {
            return Err("the first side's adapter has not landed: only --self runs".to_owned());
        }
    };
    let root = corpus::root();
    let start = Instant::now();
    let mut base = corpus::seeds(&root)?;
    let seeds = base.len();
    base.extend(corpus::index(&root)?);
    base.extend(corpus::merkle_generated(&root)?);
    if let Some(dir) = &a.images {
        base.extend(corpus::images(dir)?);
    }
    let mut inputs: Vec<Input> = base.clone();
    inputs.extend(sweep::all(&base, a.level));
    let generated = start.elapsed();
    let mut text = String::new();

    if let Some(name) = &a.show {
        for i in inputs.iter().filter(|i| i.name.contains(name.as_str())) {
            let _ = write!(
                text,
                "== {} ({})\n-- first\n{}-- second\n{}",
                i.name,
                i.mode,
                first(&i.bytes, &i.mode),
                onbf_second::render(&i.bytes, &i.mode)
            );
        }
        return Ok(Finished {
            agreed: true,
            report: text,
        });
    }

    // Panics are findings, caught by `run`; keep the default hook's text out of the report, and
    // put the caller's hook back after.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let report = run(&inputs, first, onbf_second::render);
    std::panic::set_hook(hook);
    let elapsed = start.elapsed();

    let listed = known(
        &std::fs::read_to_string(root.join("tests/onbf-nversion/known-disagreements"))
            .map_err(|e| format!("known-disagreements: {e}"))?,
    )?;
    let found: BTreeSet<(String, String)> = report
        .disagreements
        .iter()
        .map(|d| (d.stage.clone(), d.input.clone()))
        .collect();
    let listed_set: BTreeSet<(String, String)> = listed
        .iter()
        .map(|k| (k.stage.clone(), k.input.clone()))
        .collect();

    let mut ok = true;
    let _ = writeln!(
        text,
        "onbf-nversion: {} inputs ({}), {} level, sweep built in {:.1} s, compared in {:.1} s{}",
        report.inputs,
        report
            .by_source
            .iter()
            .map(|(s, n)| format!("{s} {n}"))
            .collect::<Vec<_>>()
            .join(", "),
        if a.level == Level::Full {
            "full"
        } else {
            "fast"
        },
        generated.as_secs_f64(),
        (elapsed - generated).as_secs_f64(),
        if a.itself {
            ", the second side against itself (--self)"
        } else {
            ""
        }
    );
    for (stage, low_fast, low_full) in MINIMUM {
        let compared = report.compared.get(stage).copied().unwrap_or(0);
        let reached = report.reached(stage);
        let low = if a.level == Level::Full {
            low_full
        } else {
            low_fast
        };
        let cases: Vec<String> = report
            .unimplemented
            .iter()
            .filter(|((s, _), _)| s == stage)
            .map(|((_, case), n)| format!("{case} {n}"))
            .collect();
        let mut fail = Vec::new();
        if reached < low {
            fail.push(format!("reached fewer than {low}"));
        }
        // VERDICT.md §3.3: every stage outside the declared list really compared at least once.
        if compared == 0 && !WHOLLY_DECLARED.contains(&stage) {
            fail.push("compared on no input".to_owned());
        }
        let _ = writeln!(
            text,
            "  {stage:<10} really compared {compared:>7}, uncompared (first side unimplemented) {}{}",
            if cases.is_empty() {
                "0".to_owned()
            } else {
                cases.join(", ")
            },
            if fail.is_empty() {
                String::new()
            } else {
                format!("  FAIL: {}", fail.join("; "))
            }
        );
        ok &= fail.is_empty();
    }
    let uncompared: Vec<String> = report
        .result_uncompared
        .iter()
        .map(|(c, n)| format!("{c} {n}"))
        .collect();
    let _ = writeln!(
        text,
        "  result     really compared {:>7}, uncompared through a declared case {}{}",
        report.result_compared,
        if uncompared.is_empty() {
            "0".to_owned()
        } else {
            uncompared.join(", ")
        },
        if report.result_compared == 0 {
            "  FAIL: compared on no input"
        } else {
            ""
        }
    );
    ok &= report.result_compared > 0;
    let named: Vec<&str> = crate::CASES
        .iter()
        .copied()
        .filter(|c| {
            report.unimplemented.keys().any(|(_, k)| k == c)
                || report.result_uncompared.contains_key(c)
        })
        .collect();
    if !named.is_empty() {
        let _ = writeln!(
            text,
            "  uncompared cases, limits on what TASKS item 164 shows (VERDICT.md §3.3): {}",
            named.join(", ")
        );
    }
    let low = if a.level == Level::Full {
        RESEALED_FULL
    } else {
        RESEALED_FAST
    };
    let short = report.resealed_past_digest < low;
    let _ = writeln!(
        text,
        "  resealed inputs past the content digest on both sides: {}{}",
        report.resealed_past_digest,
        if short {
            format!("  FAIL: fewer than {low}")
        } else {
            String::new()
        }
    );
    ok &= !short;
    if report.stopped > 0 {
        let _ = writeln!(
            text,
            "  {} inputs not compared past a stage the first side has not implemented and the second refused",
            report.stopped
        );
    }
    if seeds != SEEDS {
        let _ = writeln!(text, "  FAIL: {seeds} seed files, not {SEEDS}");
        ok = false;
    }
    for p in &report.panics {
        let _ = writeln!(text, "  FAIL: {p}");
        ok = false;
    }
    let mut unlisted = 0;
    let mut lines = Vec::new();
    for d in &report.disagreements {
        let listed = listed_set.contains(&(d.stage.clone(), d.input.clone()));
        unlisted += usize::from(!listed);
        lines.push(format!(
            "{} {:?} at {} on {} ({}, {})\n  first:  {}\n  second: {}",
            if listed { "listed" } else { "DISAGREEMENT" },
            d.class,
            d.stage,
            d.input,
            d.mode,
            d.source,
            d.first.join("\n          "),
            d.second.join("\n          ")
        ));
    }
    for k in &listed {
        if !found.contains(&(k.stage.clone(), k.input.clone())) {
            let _ = writeln!(
                text,
                "  FAIL: {} is listed and no longer disagrees: remove it ({} on {})",
                k.id, k.stage, k.input
            );
            ok = false;
        }
    }
    let _ = writeln!(
        text,
        "  disagreements: {} ({} listed, {unlisted} not)",
        report.disagreements.len(),
        report.disagreements.len() - unlisted
    );
    for l in lines
        .iter()
        .filter(|l| l.starts_with("DISAGREEMENT"))
        .take(20)
    {
        let _ = writeln!(text, "{l}");
    }
    if let Some(out) = &a.out {
        std::fs::write(out, lines.join("\n") + "\n")
            .map_err(|e| format!("{}: {e}", out.display()))?;
        let _ = writeln!(text, "  every disagreement: {}", out.display());
    }
    ok &= unlisted == 0;
    let _ = writeln!(
        text,
        "onbf-nversion: {}",
        if ok { "agreed" } else { "FAILED" }
    );
    Ok(Finished {
        agreed: ok,
        report: text,
    })
}
