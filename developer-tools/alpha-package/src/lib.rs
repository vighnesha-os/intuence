//! The package a tester downloads, starts and deletes (TASKS item 253): what is in it, the ZIP
//! file that holds it, and the machine QEMU makes of it.
//!
//! - [`emulator`]: a QEMU machine's arguments as data, shared by the boot tests' machines
//!   (`xtask`) and the package's.
//! - [`machine`]: the package's own machine.
//! - [`launcher`]: the scripts that start it, and the text a person reads first.
//! - [`zip`]: the ZIP file, with every time and order fixed, so that two hosts write the same
//!   bytes.
//! - [`manifest`]: the list of the package's files with their SHA-256, and the release they
//!   belong to.
//! - [`download`]: the lines with which a person gets the package and has it compared.
//! - [`notices`]: the notices of the code this project did not write.
//! - [`contents`]: the package's files, put together from what a build made.
//!
//! A library first (ADR-0011 Amendment 4, T1): it reads and writes no file and starts nothing.
//! `cargo xtask package` is the thin command over it.

#![forbid(unsafe_code)]

pub mod contents;
pub mod download;
pub mod emulator;
pub mod launcher;
pub mod machine;
pub mod manifest;
pub mod notices;
pub mod zip;
