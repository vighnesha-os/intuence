//! The package a tester downloads, starts and deletes (TASKS item 253): what is in it, the ZIP
//! file that holds it, and the machine QEMU makes of it.
//!
//! - [`emulator`]: a QEMU machine's arguments as data, shared by the boot tests' machines
//!   (`xtask`) and the package's.
//! - [`zip`]: the ZIP file, with every time and order fixed, so that two hosts write the same
//!   bytes.
//! - [`manifest`]: the list of the package's files with their SHA-256, and the release they
//!   belong to.
//! - [`notices`]: the notices of the code this project did not write.
//! - [`contents`]: the package's files, put together from what a build made.
//!
//! A library first (ADR-0011 Amendment 4, T1): it reads and writes no file and starts nothing.
//! `cargo xtask package` is the thin command over it.

#![forbid(unsafe_code)]

pub mod contents;
pub mod emulator;
pub mod manifest;
pub mod notices;
pub mod zip;
