//! Writes the committed seeds of TASKS item 153's device targets, `nvme`, `virtio`, `virtqueue`
//! and `pci`, from fixed bytes, into `<seeds>/<target>/seed-NN`. Run by hand, from the
//! repository's root:
//!
//! ```text
//! cargo run --manifest-path tests/fuzz/Cargo.toml -p intuence-fuzz-harness --example seeds_devices -- tests/fuzz/seeds
//! ```
//!
//! The harness's tests `the_committed_seeds_are_current` (in `nvme.rs`, `virtio.rs`,
//! `virtqueue.rs` and `pci.rs`) check that what is committed is what this writes.

use intuence_fuzz_harness::{nvme, pci, virtio, virtqueue};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let Some(root) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: seeds_devices <seeds directory>");
        std::process::exit(2);
    };
    for (target, seeds) in [
        ("nvme", nvme::seeds()),
        ("virtio", virtio::seeds()),
        ("virtqueue", virtqueue::seeds()),
        ("pci", pci::seeds()),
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
