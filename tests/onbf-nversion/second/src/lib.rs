//! ONBF's second parser (ONBF §13 item 6; TASKS item 164).
//!
//! Written from `docs/spec/ONBF.md`, `ONBF-errata.md` (normative), `ONBF-manifest-keys.md` and
//! `ONBF-signature-encoding.md` alone, by a session that never read `onbf-format`, `onbf-merkle`,
//! `onbf-verify`, `onbf-pack`, `onbf-sign`, `origins-crypto`'s hash and signature code, the boot
//! loader's or the kernel's image-reading code, or the ONBF fuzz targets. Its one job is to be
//! compared with the first implementation: [`render`] gives the text of
//! `tests/onbf-nversion/VERDICT.md`, and the comparator in `tests/onbf-nversion/compare` requires
//! it to equal the first implementation's on every input. A difference is a specification bug
//! (ONBF-R6), settled by the owner in the errata.
//!
//! Host only and test equipment only: never linked into ORIGINS OS. It has no dependencies, not
//! even on the workspace's crates, so its SHA-256, SHA-512, Merkle tree and OCBOR-1 decoder are
//! its own, and it forbids `unsafe`. It never panics on any input: it takes the parser lints of
//! ONBF §12 (it may allocate, which §12 forbids `onbf-format`).
//!
//! Where the specification leaves room, it follows the readings A1–A26 named in VERDICT.md, each
//! marked `reading Ann` at the rule that applies it.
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
mod ocbor;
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
