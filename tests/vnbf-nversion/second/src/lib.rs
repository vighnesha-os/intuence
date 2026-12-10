//! VNBF's second parser (VNBF §13 item 6; TASKS item 164).
//!
//! Written from `docs/spec/VNBF.md`, `VNBF-errata.md` (normative), `VNBF-manifest-keys.md` and
//! `VNBF-signature-encoding.md` alone, by a session that never read `vnbf-format`, `vnbf-merkle`,
//! `vnbf-verify`, `vnbf-pack`, `vnbf-sign`, `intuence-crypto`'s hash and signature code, the boot
//! loader's or the kernel's image-reading code, or the VNBF fuzz targets. Its one job is to be
//! compared with the first implementation: [`render`] gives the text of
//! `tests/vnbf-nversion/VERDICT.md`, and the comparator in `tests/vnbf-nversion/compare` requires
//! it to equal the first implementation's on every input. A difference is a specification bug
//! (VNBF-R6), settled by the owner in the errata.
//!
//! Host only and test equipment only: never linked into Intuence Operating System. It has no dependencies, not
//! even on the workspace's crates, so its SHA-256, SHA-512, Merkle tree and VCBOR-1 decoder are
//! its own, and it forbids `unsafe`. It never panics on any input: it takes the parser lints of
//! VNBF §12 (it may allocate, which §12 forbids `vnbf-format`).
//!
//! Where the specification left room, it follows VERDICT.md, whose readings A1–A36 the errata
//! decide or record as settled (`READINGS.md` has each). A rule that comes from one names the
//! reading or its errata row where it is applied.
#![forbid(unsafe_code)]
#![deny(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

pub mod build;
mod bytes;
pub mod container;
pub mod manifest;
pub mod merkle;
mod vcbor;
mod relocs;
mod render;
mod semver;
pub mod sha2;
pub mod sigblock;

#[cfg(test)]
mod tests;

pub use render::render;

/// Why an input was refused: the rule's name in VERDICT.md (`H2`, `E10`, `B4`, `O5`, …). The
/// verdict carries it after ` # `, and the comparator never compares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal(pub &'static str);
