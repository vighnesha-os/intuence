//! The last report a kernel makes: a panic's, or that of an exception the kernel cannot recover from
//! (TASKS items 239 and 242; ADR-0021 G1 (b); owner item 450).
//!
//! [`begin`] is called before the first line of it. It stops every other processor for good
//! (`origin_frame::stop`), takes the screen if a process had it, and says what it did. So the report is
//! whole and is the last thing said: nothing runs on that could print into it, draw over it or change
//! what it is about.
//!
//! - **The others are asked to stop before anything else,** before the console's lock is waited for and
//!   before the first line. The bound of a tenth of a second is then only the wait for their answers. One
//!   that is in a section of the console's ends it first, so its lock is free and its queues are whole.
//! - **One is made in a boot.** Of two processors that fail at the same moment, one makes its report.
//!   The other halts at once and says nothing: what it failed on is lost, and the one report is whole.
//! - **A report that fails in its turn** ends there: the processor halts, with what it had said. There is
//!   no second report and no second stop.
//! - **Before the other processors are up,** and while they start: one that has not come online is not
//!   asked, and halts where it would come online.
//! - **A processor that does not stop** in that time is named by its number, and the report is made all
//!   the same. One in firmware (SMM), or in the handler of an earlier NMI, is silent for as long as that
//!   lasts. A processor that fails so early in its start that it cannot stop the others says that. Only
//!   then can the report be disturbed, and the line says so.
#![forbid(unsafe_code)]

use core::fmt;

use origin_frame::stop::{self, Stopped};

use crate::console::{self, Console};
use crate::cpu::without_interrupts_here;

/// Makes this processor the one that reports, with every other stopped and the screen the console's.
/// Does not return on a processor whose report another's comes before, or whose own has failed. The caller
/// keeps interrupts off from before this call, makes its report, and does not go back to what it
/// interrupted.
pub(crate) fn begin() {
    use fmt::Write as _;
    let (stopped, taken) =
        without_interrupts_here(|here| console::stop_for_report(stop::claim(here)));
    let others = Others(stopped);
    let mut out = Console::urgent();
    let _ = if taken {
        writeln!(
            out,
            "origin-kernel: display: taken from its holder for this report; {others}"
        )
    } else {
        writeln!(out, "origin-kernel: for this report: {others}")
    };
}

/// What became of the other processors, in words.
struct Others(Option<Stopped>);

impl fmt::Display for Others {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(Stopped { asked, silent: 0 }) => write!(f, "{asked} other processors stopped"),
            Some(Stopped { asked, silent }) => {
                write!(
                    f,
                    "{silent} of {asked} other processors did not answer and may still run"
                )?;
                for (k, cpu) in stop::silent().enumerate() {
                    write!(f, "{} CPU {cpu}", if k == 0 { ":" } else { "," })?;
                }
                Ok(())
            }
            None => f.write_str("this processor cannot stop any other yet"),
        }
    }
}
