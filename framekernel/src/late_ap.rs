//! TASKS item 250 (ADR-0008 C7 and its correction): a boot of its own in which three processors give no
//! answer in time, no INIT reaches them, and each goes on later. It passes only if each stops by itself,
//! having set up nothing, and the machine goes on as if they had never been there.
//!
//! **The build.** This module is in the kernel only with `--cfg origin_late_ap`, which `cargo xtask
//! boot-late-ap` gives into a target directory of its own. No other image holds it: the bench gate's F1
//! keeps the flag's name to its listed files, and F2 refuses this module's text, "late processor boot", in
//! every image a normal build makes.
//!
//! **What happens** (`origin_frame::smp::late`), on seven processors:
//!
//! - **CPU 1** counts in the park drill's loop, and the INIT that ends the drill is lost. It is told to stop.
//! - **CPU 2** waits in real mode, before it has read its start-up data. It goes on once two processors that
//!   were started after it are online, while the next is being started.
//! - **CPU 3** waits there until this module lets it go on: long after the last start-up, when every other
//!   processor runs threads and the rest of the boot's memory has been taken and given back.
//! - **CPUs 4 to 6** come online, each from the same start-up slot, which is the fourth.
//!
//! **What is judged.** [`run`] looks at what the three have left: each said that it stopped, and none
//! recorded its speculation controls, which a processor does as it sets itself up. The boot then goes on to
//! its verdict, and xtask judges the whole of it: every proof passes but the one that all the enabled
//! processors are online, so the other four processors, their memory and their stacks are as they were.
#![forbid(unsafe_code)]

use core::fmt::Write as _;

use crate::console::Console;
use crate::cpu::rdtsc;
use crate::smp;

/// The start of every line this build prints, which F2 looks for in every other image.
const LINE: &str = "origin-kernel: late processor boot";

/// How many processors are late, and their CPU indexes.
const LATE: [u64; 3] = [1, 2, 3];

/// How long one of them may take to say that it stopped, once nothing holds it.
const WAIT_SECONDS: u64 = 10;

/// Lets the last of them go on, and says what became of the three.
pub(crate) fn run(com1: &mut Console, online: &smp::Online, tsc_hz: u64) {
    let before = stopped();
    let held = smp::late::release_last();
    let begin = rdtsc();
    while stopped() < LATE.len() && rdtsc().wrapping_sub(begin) < WAIT_SECONDS * tsc_hz {
        core::hint::spin_loop();
    }
    let named = smp::given_up().map(|(index, _, _)| index).eq(LATE);
    let untouched = LATE
        .iter()
        .all(|&index| origin_frame::speculation::recorded(index as usize).is_none());
    let sound = named && held && before == LATE.len() - 1 && stopped() == LATE.len() && untouched;
    let _ = writeln!(
        com1,
        "{LINE} (TASKS item 250): {} processors were given up on and no INIT reached them: CPU 1 in the park drill's loop, CPU 2 and CPU 3 before they had read their start-up data; {before} of them had stopped by themselves while the others started, and {} have now that CPU 3 was let go on; none has set itself up: {untouched}; {} processors are online{}",
        smp::given_up().count(),
        stopped(),
        online.cpus().len(),
        if sound {
            ""
        } else {
            "; late processor boot failed"
        }
    );
}

/// How many of the processors given up on have said that they stopped.
fn stopped() -> usize {
    smp::given_up().filter(|&(_, _, stopped)| stopped).count()
}
