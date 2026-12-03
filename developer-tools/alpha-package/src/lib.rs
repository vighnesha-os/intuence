//! The package a tester downloads, starts and deletes (TASKS item 253): what is in it, the ZIP
//! file that holds it, and the machine QEMU makes of it.
//!
//! - [`emulator`]: a QEMU machine's arguments as data, shared by the boot tests' machines
//!   (`xtask`) and the package's.
//!
//! A library first (ADR-0011 Amendment 4, T1): it reads and writes no file and starts nothing.

#![forbid(unsafe_code)]

pub mod emulator;
