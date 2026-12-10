//! The last report a kernel makes: a panic's, or that of an exception the kernel cannot recover from
//! (TASKS items 239 and 242; ADR-0021 G1 (b); owner item 450).
//!
//! [`begin`] is called before the first line of it. It stops every other processor for good
//! (`intuence_frame::stop`), takes the screen if a process had it, and says what it did. So the report is
//! whole and is the last thing said: nothing runs on that could print into it, draw over it or change
//! what it is about.
//!
//! - **The others are asked to stop before anything else,** before the console's lock is waited for and
//!   before the first line. The bound of a tenth of a second is then only the wait for their answers. One
//!   that is in a section of the console's ends it first, so its lock is free and its queues are whole.
//! - **One is made in a boot.** Of two processors that fail at the same moment, one makes its report.
//!   The other halts at once and says nothing: what it failed on is lost, and the one report is whole.
//!   Its processor is named, if it had failed before the stop reached it.
//! - **A report that fails in its turn** ends there, with what it had said and one line that says so
//!   ([`FAILED`]), or that says the others may still run, if it failed while it was stopping them
//!   ([`FAILED_FIRST`]). There is no second report and no second stop, and if that line fails, nothing more.
//!   One processor says no such line: one that fails so early that it has no index of its own. Its report
//!   just ends.
//! - **Before the other processors are up,** and while they start: one that has not come online is not
//!   asked, and halts where it would come online.
//! - **A processor that does not stop** in that time is named by its number, and the report is made all
//!   the same. One in firmware (SMM), or in the handler of an earlier NMI, is silent for as long as that
//!   lasts. A processor that fails so early in its start that it cannot stop the others says that; the
//!   boot processor, which is waiting for it, stops of itself. Only then can the report be disturbed, and
//!   the line says so.
#![forbid(unsafe_code)]

use core::fmt;

use intuence_frame::stop::{self, ReportFailed, Stopped};

use crate::console::{self, Console};
use crate::cpu::without_interrupts_here;

/// Makes this processor the one that reports, with every other stopped and the screen the console's.
/// Does not return on a processor whose report another's comes before, or whose own has failed. The caller
/// keeps interrupts off from before this call, makes its report, and does not go back to what it
/// interrupted.
pub(crate) fn begin() {
    use fmt::Write as _;
    let mut out = Console::urgent();
    let claimed = without_interrupts_here(|here| stop::claim(here).map(console::stop_for_report));
    let (stopped, taken) = match claimed {
        Ok(begun) => begun,
        Err(ReportFailed { stop_ended }) => {
            console::end_line();
            let _ = out.write_str(if stop_ended { FAILED } else { FAILED_FIRST });
            // Unless it was the copy itself that failed.
            #[cfg(intuence_alpha)]
            crate::alpha::reveal();
            // The fence rule (ADR-0021 Amendment 1), as before every halt after a report.
            crate::cpu::store_fence();
            crate::cpu::halt()
        }
    };
    let others = Others(stopped);
    let _ = if taken {
        writeln!(
            out,
            "intuence-kernel: display: taken from its holder for this report; {others}"
        )
    } else {
        writeln!(out, "intuence-kernel: for this report: {others}")
    };
}

/// What ends a report that failed in its turn.
const FAILED: &str = "intuence-kernel: this report failed in its turn, and ends here\n";

/// The same, if it failed while it was still stopping the others: asking them, or waiting for them.
const FAILED_FIRST: &str = "intuence-kernel: this report failed while it was stopping the other processors, and ends here: they may still run\n";

/// What became of the other processors, in words.
struct Others(Option<Stopped>);

/// `cpus` by their numbers, after `what`; nothing if there are none.
fn name(f: &mut fmt::Formatter<'_>, what: &str, cpus: impl Iterator<Item = usize>) -> fmt::Result {
    for (k, cpu) in cpus.enumerate() {
        write!(f, "{} CPU {cpu}", if k == 0 { what } else { "," })?;
    }
    Ok(())
}

impl fmt::Display for Others {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            None => return f.write_str("this processor cannot stop any other yet"),
            Some(Stopped { asked, silent: 0 }) => {
                write!(f, "{asked} other processors stopped")?;
            }
            Some(Stopped { asked, silent }) => {
                write!(
                    f,
                    "{silent} of {asked} other processors did not answer and may still run"
                )?;
                name(f, ":", stop::silent())?;
            }
        }
        name(f, "; failed too, unreported:", stop::failed())
    }
}
