//! What `xtask` asks of the system it runs on, in two forms that have the same functions: [`unix`]
//! for macOS and Linux, and [`windows`], which `package-test` alone is for (TASKS item 253, P4).
//!
//! No other command is for Windows. Nothing else that `package-test` uses asks which system it runs
//! on, and the rest of `xtask` is for macOS and Linux, as before.

#[cfg(unix)]
mod unix;
/// The tests read it on every system, so a change there cannot break it unseen.
#[cfg(any(windows, test))]
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only its readers of lists have tests")
)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::{
    commands, connect, end, executable, open_ports, opened, pasted, processes, signal, typed,
    unpack,
};
#[cfg(windows)]
pub(crate) use windows::{
    commands, connect, end, executable, open_ports, opened, pasted, processes, signal, typed,
    unpack,
};
