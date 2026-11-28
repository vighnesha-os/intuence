//! `onbf-nversion`: ONBF's two parsers compared (TASKS item 164). `cargo xtask onbf-nversion`
//! runs it; see the library's documentation.
//!
//! ```text
//! onbf-nversion [--full] [--images DIR] [--out FILE] [--show NAME] [--self]
//! ```
//!
//! - `--full`: the whole sweep (CI); without it, the fast form `cargo xtask check` runs.
//! - `--images DIR`: also read the images the build wrote there.
//! - `--out FILE`: write every disagreement there.
//! - `--show NAME`: print both verdicts of every input whose name contains NAME.
//! - `--self`: compare the second side with itself, which checks the run's own wiring, sizes and
//!   time, and nothing about the specification.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use onbf_nversion::sweep::{self, Level};
use onbf_nversion::{Input, Render, corpus, known, run};

/// The first side, once its adapter has landed (contract Q1). Until then, only `--self` runs.
fn first_side() -> Option<Render> {
    None
}

/// The least each stage must be reached, compared or marked `unimplemented`, so that a sweep that
/// silently stops reaching a stage fails the run (control C-e).
const MINIMUM: [(&str, usize, usize); 6] = [
    ("structure", 1000, 100_000),
    ("digest", 200, 10_000),
    ("sigblock", 100, 1000),
    ("integrity", 100, 1000),
    ("manifest", 100, 1000),
    ("relocs", 10, 100),
];
/// The fuzz seeds, read in three modes: eight of each (TASKS item 144).
const SEEDS: usize = 24;

struct Args {
    level: Level,
    images: Option<PathBuf>,
    out: Option<PathBuf>,
    show: Option<String>,
    itself: bool,
}

fn args() -> Result<Args, String> {
    let mut a = Args {
        level: Level::Fast,
        images: None,
        out: None,
        show: None,
        itself: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--full" => a.level = Level::Full,
            "--self" => a.itself = true,
            "--images" => a.images = Some(it.next().ok_or("--images needs a directory")?.into()),
            "--out" => a.out = Some(it.next().ok_or("--out needs a file")?.into()),
            "--show" => a.show = Some(it.next().ok_or("--show needs a name")?),
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    match real_main() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("onbf-nversion: {e}");
            ExitCode::from(2)
        }
    }
}

fn real_main() -> Result<bool, String> {
    let a = args()?;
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
    if let Some(dir) = &a.images {
        base.extend(corpus::images(dir)?);
    }
    let mut inputs: Vec<Input> = base.clone();
    inputs.extend(sweep::all(&base, a.level));
    let generated = start.elapsed();

    if let Some(name) = &a.show {
        for i in inputs.iter().filter(|i| i.name.contains(name.as_str())) {
            println!(
                "== {} ({})\n-- first\n{}-- second\n{}",
                i.name,
                i.mode,
                first(&i.bytes, &i.mode),
                onbf_second::render(&i.bytes, &i.mode)
            );
        }
        return Ok(true);
    }

    // Panics are findings, caught by `run`; keep the default hook's text out of the report.
    std::panic::set_hook(Box::new(|_| {}));
    let report = run(&inputs, first, onbf_second::render);
    let _ = std::panic::take_hook();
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
    println!(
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
        let unimplemented = report.unimplemented.get(stage).copied().unwrap_or(0);
        let low = if a.level == Level::Full {
            low_full
        } else {
            low_fast
        };
        let short = compared + unimplemented < low;
        println!(
            "  {stage:<10} compared {compared:>7}, unimplemented on the first side {unimplemented:>7}{}",
            if short {
                format!("  FAIL: fewer than {low}")
            } else {
                String::new()
            }
        );
        ok &= !short;
    }
    if report.stopped > 0 {
        println!(
            "  {} inputs not compared past a stage the first side has not implemented and the second refused",
            report.stopped
        );
    }
    if seeds != SEEDS {
        println!("  FAIL: {seeds} seed files, not {SEEDS}");
        ok = false;
    }
    for p in &report.panics {
        println!("  FAIL: {p}");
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
            println!(
                "  FAIL: {} is listed and no longer disagrees: remove it ({} on {})",
                k.id, k.stage, k.input
            );
            ok = false;
        }
    }
    println!(
        "  disagreements: {} ({} listed, {unlisted} not)",
        report.disagreements.len(),
        report.disagreements.len() - unlisted
    );
    for l in lines
        .iter()
        .filter(|l| l.starts_with("DISAGREEMENT"))
        .take(20)
    {
        println!("{l}");
    }
    if let Some(out) = &a.out {
        std::fs::write(out, lines.join("\n") + "\n")
            .map_err(|e| format!("{}: {e}", out.display()))?;
        println!("  every disagreement: {}", out.display());
    }
    ok &= unlisted == 0;
    println!("onbf-nversion: {}", if ok { "agreed" } else { "FAILED" });
    Ok(ok)
}
