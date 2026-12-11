//! `cargo xtask vnbf-nversion [--full]`: VNBF's two parsers compared (VNBF §13 item 6; TASKS item
//! 164; `tests/vnbf-nversion`).
//!
//! The second parser (`vnbf-second`) and the comparison (`vnbf-nversion`) are linted and tested,
//! the kernel image is built, packed and signed as the boots do, and the comparison then renders
//! every input of the corpus, those images and the mutation sweeps on both sides and fails on any
//! disagreement `known-disagreements` does not list. `cargo xtask check` runs the fast form; CI's
//! job `vnbf-nversion` runs `--full` (contract Q8).
//!
//! The images go to a folder of their own, so that nothing stale in `target/xtask` joins the
//! corpus. They are build outputs and never committed (the coordinating session's Q4 ruling).

use std::fs;
use std::path::PathBuf;

use crate::{
    Result, build_kernel, cargo, pack_kernel, run_step, sign_kernel, tampered, target_dir,
    test_keys,
};

/// The two crates of TASKS item 164.
pub(crate) const PACKAGES: [&str; 2] = ["vnbf-second", "vnbf-nversion"];

/// Where the comparison reads the build's images and writes its findings.
fn out_dir() -> PathBuf {
    target_dir().join("vnbf-nversion")
}

/// The images the build makes, written under [`out_dir`]`/images`: the unsigned kernel image,
/// the same signed with the trusted and the untrusted test keys, and a tampered copy of each.
fn build_images() -> Result<PathBuf> {
    let dir = out_dir().join("images");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let unsigned = pack_kernel(&build_kernel()?)?;
    let bytes = fs::read(&unsigned).map_err(|e| format!("{}: {e}", unsigned.display()))?;
    let (trusted, untrusted) = test_keys()?;
    let signed = sign_kernel(&unsigned, &trusted, "KERNEL.signed.VNBF")?;
    let wrong_key = sign_kernel(&unsigned, &untrusted, "KERNEL.wrong-key.VNBF")?;
    let images = [
        ("KERNEL.VNBF", bytes.clone()),
        ("KERNEL.signed.VNBF", signed.clone()),
        ("KERNEL.wrong-key.VNBF", wrong_key),
        ("KERNEL.tampered.VNBF", tampered(&bytes)?),
        ("KERNEL.signed-tampered.VNBF", tampered(&signed)?),
    ];
    for (name, image) in images {
        let path = dir.join(name);
        fs::write(&path, image).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(dir)
}

/// Clippy and the tests of both crates, then the comparison at `full` or its fast form, called in
/// process (ADR-0011 Amendment 4, T1).
pub(crate) fn run(full: bool) -> Result {
    for package in PACKAGES {
        run_step(cargo().args([
            "clippy",
            "--package",
            package,
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]))?;
        run_step(cargo().args(["test", "--package", package]))?;
    }
    let images = build_images()?;
    let report = out_dir().join(if full {
        "disagreements-full.txt"
    } else {
        "disagreements.txt"
    });
    let mut args = vec![
        "--images".to_owned(),
        images.display().to_string(),
        "--out".to_owned(),
        report.display().to_string(),
    ];
    if full {
        args.push("--full".to_owned());
    }
    // Until the first side's adapter (`tests/vnbf-nversion/first`) has landed, the comparison can
    // only check itself against the second side (`--self`): its wiring, its sizes and its time,
    // and nothing about the specification. The library holds the one switch (review R164-7).
    if !vnbf_nversion::cli::first_side_landed() {
        args.push("--self".to_owned());
    }
    let done = vnbf_nversion::cli::cli(&args)?;
    print!("{}", done.report);
    if done.agreed {
        Ok(())
    } else {
        Err("vnbf-nversion: the two parsers disagree (VERDICT.md; known-disagreements)".to_owned())
    }
}
