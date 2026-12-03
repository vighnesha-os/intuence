//! The last report a kernel makes: a panic's, or that of an exception the kernel cannot recover from
//! (TASKS items 239 and 242; ADR-0021 G1 (b); owner item 450).
//!
//! [`begin`] is called before the first line of it. It stops every other processor for good
//! (`origin_frame::stop`), takes the screen if a process had it, and says what it did. So the report is
//! whole and is the last thing said: nothing runs on that could print into it, draw over it or change
//! what it is about.
//!
//! - **One is made in a boot.** Of two processors that fail at the same moment, one makes its report.
//!   The other halts at once and says nothing: what it failed on is lost, and the one report is whole.
//! - **A report that fails in its turn** goes on from here: [`begin`] returns at once on the processor
//!   that made the first.
//! - **The console's lock** is taken before the others are stopped, if it can be had, so none of them
//!   stops while holding it. If it cannot be had, its holder is stuck, and the report goes out without
//!   it, as it did before (`console::send_urgent`).
//! - **Before the other processors are up,** and while they start: one that has not come online is not
//!   asked, and halts where it would come online.
//! - **A processor that does not stop** in a tenth of a second is named, and the report is made all the
//!   same. So is one a processor makes so early in its start that it cannot stop the others. Only then
//!   can the report be disturbed, and the line says so.
#![forbid(unsafe_code)]

use core::fmt;

use origin_frame::stop::{self, NoClaim, Stopped};

use crate::console::{self, Console};
use crate::cpu::without_interrupts_here;

/// Makes this processor the one that reports, with every other stopped and the screen the console's.
/// Does not return on a processor whose report another's comes before. The caller keeps interrupts
/// off from before this call, makes its report, and does not go back to what it interrupted.
pub(crate) fn begin() {
    use fmt::Write as _;
    let begun = without_interrupts_here(|here| match stop::claim(here) {
        Ok(claim) => Ok(console::stop_for_report(claim)),
        Err(why) => Err(why),
    });
    let (others, taken) = match begun {
        Ok((stopped, taken)) => (Others(stopped), taken),
        Err(NoClaim::Again) => return,
        Err(NoClaim::Another) => crate::cpu::halt(),
    };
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
            Some(Stopped {
                asked,
                first_silent: None,
                ..
            }) => write!(f, "{asked} other processors stopped"),
            Some(Stopped {
                asked,
                silent,
                first_silent: Some(cpu),
            }) => write!(
                f,
                "{silent} of {asked} other processors did not stop, CPU {cpu} first"
            ),
            None => f.write_str("this processor cannot stop any other yet"),
        }
    }
}
