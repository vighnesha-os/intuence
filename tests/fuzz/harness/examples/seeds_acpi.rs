//! Writes the committed seeds of TASKS item 153's targets, `acpi_tables`, `acpi_tables_built`
//! and `spcr`, from fixed bytes, into `<seeds>/<target>/seed-NN`. Run by hand, from the
//! repository's root:
//!
//! ```text
//! cargo run --manifest-path tests/fuzz/Cargo.toml -p intuence-fuzz-harness --example seeds_acpi -- tests/fuzz/seeds
//! ```
//!
//! The harness's tests `the_committed_seeds_are_current` (in `acpi.rs` and `spcr.rs`) check that
//! what is committed is what this writes.

use intuence_fuzz_harness::{acpi, spcr};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let Some(root) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: seeds_acpi <seeds directory>");
        std::process::exit(2);
    };
    for (target, seeds) in [
        ("acpi_tables", acpi::raw_seeds()),
        ("acpi_tables_built", acpi::built_seeds()),
        ("spcr", spcr::seeds()),
    ] {
        let dir = root.join(target);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        for (n, seed) in seeds.iter().enumerate() {
            std::fs::write(dir.join(format!("seed-{n:02}")), seed)?;
        }
        println!("{target}: {} seeds", seeds.len());
    }
    Ok(())
}
