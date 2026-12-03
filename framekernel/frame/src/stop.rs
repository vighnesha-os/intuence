//! Stopping every other processor for good, so that the last report a kernel makes is whole: no
//! processor that goes on prints into it, draws over it, or makes one of its own (TASKS items 239 and
//! 242; ADR-0021 G1 (b)).
//!
//! The processor that has something to report takes the one [`Claim`] there is in a boot, sends each
//! other one that came online an NMI, and each halts in its handler, where no interrupt and no
//! further NMI resumes it. It waits for them, a bounded time, and says which did not answer.
//!
//! - **The handler takes no lock, prints nothing and allocates nothing**, and reads nothing
//!   through GS: an NMI arrives at any instruction, in a section, in a program, or between the two
//!   of `swapgs`. It knows which processor it is on by the stack the processor put its frame on.
//! - **Nor does the asker** depend on where it stopped the machine: not on GS, as a report can be
//!   for an exception taken with a program's, and not on any lock, as a stopped processor may hold
//!   it for ever. Its own index is the one with its APIC's ID.
//! - **A processor that never came online is not asked and not waited for:** the one the boot
//!   processor parked by INIT waits for a start-up message and takes no NMI. One already halted
//!   with interrupts off (`cpu::halt`) answers like any other, since an NMI ends a `hlt`.
//! - **One that comes online after the claim halts there and then** ([`online`]). It stores that it
//!   is online and then reads the claim; the asker stores the claim and then reads who is online.
//!   All four are `SeqCst`, so at least one of the two sees the other.
//! - **One claim a boot.** Two processors that fail at the same moment would otherwise stop each
//!   other, and leave no report at all: the second is told so, halts, and has no report.
//! - **What it does not reach:** devices. A command a driver had already handed to the disk's
//!   controller still completes; what a stopped processor had not handed over yet is never sent.
//!
//! The rules, who may claim, who is asked, who is waited for and who is silent, are [`claim_for`],
//! [`ask`] and [`stops`], tested on the host.
#![forbid(unsafe_code)]
// The rule is compiled for the host only to be tested there; what uses it is the kernel's.
#![cfg_attr(not(any(test, target_os = "none")), allow(dead_code))]

use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

/// What the stop knows of one processor: never online, running, or stopped in its handler.
const NEVER: u8 = 0;
const RUNNING: u8 = 1;
const STOPPED: u8 = 2;

/// One processor's word.
#[derive(Debug)]
pub(crate) struct Word(AtomicU8);

impl Word {
    /// A processor that never came online.
    pub(crate) const fn new() -> Self {
        Self(AtomicU8::new(NEVER))
    }

    /// It came online: a stop asks it.
    pub(crate) fn online(&self) {
        // Never from `STOPPED`: that processor is gone for good.
        let _ = self
            .0
            .compare_exchange(NEVER, RUNNING, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// It is in its handler, and does nothing more.
    pub(crate) fn stopped(&self) {
        self.0.store(STOPPED, Ordering::Release);
    }

    fn runs(&self) -> bool {
        self.0.load(Ordering::SeqCst) == RUNNING
    }
}

/// Nobody has the claim.
const NOBODY: usize = 0;
/// A processor the kernel cannot tell from any other has it: its APIC was not in x2APIC mode yet.
const SOMEBODY: usize = usize::MAX;

/// What stands in the claim's word for processor `me`, by its index, if it has one.
fn word_of(me: Option<usize>) -> usize {
    me.map_or(SOMEBODY, |index| index + 1)
}

/// Why a processor has no claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoClaim {
    /// Another processor has it, and its report is being made: this one must halt.
    Another,
    /// This processor has had it since earlier in the same failure: a report failed in its turn.
    Again,
}

/// Takes the claim in `claimed` for processor `me`, if nobody has it.
fn claim_for(claimed: &AtomicUsize, me: Option<usize>) -> Result<(), NoClaim> {
    claimed
        .compare_exchange(NOBODY, word_of(me), Ordering::SeqCst, Ordering::SeqCst)
        .map(drop)
        .map_err(|by| {
            if by == word_of(me) {
                NoClaim::Again
            } else {
                NoClaim::Another
            }
        })
}

/// Whether an NMI that processor `taken_by` took, if its stack told which that is, is the last thing
/// it does, with `claimed` in the claim's word: not before there is a claim, and not for the
/// processor that has it, whose report an NMI from elsewhere must not cut short.
fn stops(claimed: usize, taken_by: Option<usize>) -> bool {
    claimed != NOBODY && claimed != word_of(taken_by)
}

/// What a stop needs of the machine.
pub(crate) trait Machine {
    /// Processor `index`'s word; `None` past the processors the kernel has.
    fn word(&self, index: usize) -> Option<&Word>;
    /// Sends processor `index` an NMI.
    fn send(&self, index: usize);
    /// The time, in ticks of the clock the patience is in.
    fn now(&self) -> u64;
}

/// What became of the other processors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// The processors asked: every one that came online, but the asker.
    pub asked: usize,
    /// How many of them did not answer in time, and may still be running.
    pub silent: usize,
    /// The first of those, by its index.
    pub first_silent: Option<usize>,
}

/// Asks every processor that runs, but `me`, and waits for all of them for at most `patience`
/// ticks.
pub(crate) fn ask(machine: &impl Machine, me: usize, patience: u64) -> Stopped {
    let running = || {
        (0..)
            .map_while(|index| Some((index, machine.word(index)?)))
            .filter(move |(index, word)| *index != me && word.runs())
            .map(|(index, _)| index)
    };
    // Each is asked once, whatever its word says by the time the next is asked.
    let mut asked = 0;
    for index in running() {
        machine.send(index);
        asked += 1;
    }
    let start = machine.now();
    while running().next().is_some() && machine.now().wrapping_sub(start) < patience {
        core::hint::spin_loop();
    }
    // Read once, so that the two figures are of one moment.
    let mut late = running();
    let first_silent = late.next();
    Stopped {
        asked,
        silent: usize::from(first_silent.is_some()) + late.count(),
        first_silent,
    }
}

/// Which of `tops`, the tops of the processors' NMI stacks in the order of their indexes, belongs
/// to the stack of `size` bytes that `frame` is on.
pub(crate) fn taken_by(
    frame: u64,
    size: u64,
    mut tops: impl Iterator<Item = Option<u64>>,
) -> Option<usize> {
    tops.position(|top| top.is_some_and(|top| frame < top && top - frame <= size))
}

/// Every processor's word.
#[cfg(target_os = "none")]
pub(crate) static WORDS: crate::percpu::PerCpu<Word> =
    crate::percpu::PerCpu::new("origin_frame::stop::WORDS", Word::new(), Word::new);

#[cfg(target_os = "none")]
mod machine {
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::{Machine, NOBODY, NoClaim, Stopped, WORDS, Word};
    use crate::cpu::{self, CpuIndex};
    use crate::timer::NmiSender;

    /// Who has the claim. Once somebody does, every NMI another processor takes is its last.
    static CLAIMED: AtomicUsize = AtomicUsize::new(NOBODY);

    /// How long a stop waits: a tenth of a second. A processor takes an NMI at its next instruction;
    /// only one in firmware (SMM), or a virtual one its host does not run, is late, and the figure
    /// is for those.
    const PATIENCE_DIVISOR: u64 = 10;
    /// The TSC rate to assume before the clock has measured one (`monotonic::tsc_hz` is then 1).
    const MIN_TSC_HZ: u64 = 1_000_000_000;

    struct Nmis<'a>(NmiSender<'a>);

    impl Machine for Nmis<'_> {
        fn word(&self, index: usize) -> Option<&Word> {
            WORDS.get(CpuIndex::new(index)?.get())
        }

        fn send(&self, index: usize) {
            if let Some(apic_id) = CpuIndex::new(index).and_then(CpuIndex::apic_id) {
                self.0.send(apic_id);
            }
        }

        fn now(&self) -> u64 {
            cpu::rdtsc()
        }
    }

    /// This processor came online: called with the index `tlb::mark_online` made a target. If the
    /// last report is being made, it does not return.
    pub(crate) fn online(me: cpu::ThisCpu<'_>) {
        if let Some(word) = WORDS.this(me) {
            word.online();
            if CLAIMED.load(Ordering::SeqCst) != NOBODY {
                word.stopped();
                cpu::halt();
            }
        }
    }

    /// The right to stop the other processors, and to make the last report.
    #[derive(Debug)]
    pub struct Claim<'a>(Option<(NmiSender<'a>, usize)>);

    /// Takes the boot's one claim for this processor. From any context; `here` keeps the caller on
    /// its processor.
    ///
    /// # Errors
    ///
    /// [`NoClaim`].
    pub fn claim(here: crate::trap::Here<'_>) -> Result<Claim<'_>, NoClaim> {
        // By the APIC's ID, not through GS. Without an index of its own it would stop itself.
        let me = NmiSender::here(here).and_then(|sender| {
            let index = (0..cpu::count()).find(|&index| {
                CpuIndex::new(index).and_then(CpuIndex::apic_id) == Some(sender.own())
            })?;
            Some((sender, index))
        });
        super::claim_for(&CLAIMED, me.as_ref().map(|(_, index)| *index))?;
        Ok(Claim(me))
    }

    impl Claim<'_> {
        /// Stops every other processor that came online, for good, and waits for them for at most a
        /// tenth of a second (the module's documentation). The caller must not need any of them
        /// again: a lock one of them holds is never released.
        ///
        /// `None` if this processor can send none: its APIC is not in x2APIC mode, or its ID is none
        /// the kernel has. That is early in its start, before any processor runs the scheduler.
        pub fn stop_others(self) -> Option<Stopped> {
            let (sender, me) = self.0?;
            let patience = crate::monotonic::tsc_hz().max(MIN_TSC_HZ) / PATIENCE_DIVISOR;
            Some(super::ask(&Nmis(sender), me, patience))
        }
    }

    /// The NMI handler's part, with its frame's address: returns at once unless the last report is
    /// another processor's to make, and then never.
    pub(crate) fn taken(frame: u64) {
        let claimed = CLAIMED.load(Ordering::SeqCst);
        if claimed == NOBODY {
            return;
        }
        let tops = (0..cpu::count())
            .map(|index| CpuIndex::new(index).and_then(cpu::interrupt_stack_tops))
            .map(|tops| tops.map(|[_, nmi, _, _]| nmi));
        let by = super::taken_by(frame, cpu::IST_STACK_SIZE as u64, tops);
        if super::stops(claimed, by) {
            if let Some(word) = by.and_then(|index| WORDS.get(index)) {
                word.stopped();
            }
            cpu::halt()
        }
    }
}

#[cfg(target_os = "none")]
pub use machine::{Claim, claim};
#[cfg(target_os = "none")]
pub(crate) use machine::{online, taken};

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::{Cell, RefCell};
    use std::vec::Vec;

    /// Processors whose words are given, some of which answer an NMI, and a clock that moves one
    /// tick a reading.
    struct Fake {
        words: Vec<Word>,
        /// Which answer, and after how many readings of the clock.
        answers: Vec<Option<u64>>,
        sent: RefCell<Vec<usize>>,
        clock: Cell<u64>,
    }

    impl Fake {
        /// One processor for each entry: never online, or online and answering after so long, or
        /// not at all.
        fn new(processors: &[Option<Option<u64>>]) -> Self {
            let words: Vec<Word> = processors
                .iter()
                .map(|online| {
                    let word = Word::new();
                    if online.is_some() {
                        word.online();
                    }
                    word
                })
                .collect();
            Self {
                words,
                answers: processors.iter().map(|p| p.unwrap_or(None)).collect(),
                sent: RefCell::new(Vec::new()),
                clock: Cell::new(0),
            }
        }
    }

    impl Machine for Fake {
        fn word(&self, index: usize) -> Option<&Word> {
            self.words.get(index)
        }

        fn send(&self, index: usize) {
            self.sent.borrow_mut().push(index);
        }

        fn now(&self) -> u64 {
            let now = self.clock.get();
            self.clock.set(now + 1);
            for &index in self.sent.borrow().iter() {
                if self.answers[index].is_some_and(|after| now >= after) {
                    self.words[index].stopped();
                }
            }
            now
        }
    }

    const PARKED: Option<Option<u64>> = None;
    const AT_ONCE: Option<Option<u64>> = Some(Some(0));
    const NEVER_ANSWERS: Option<Option<u64>> = Some(None);

    /// A processor parked by INIT never came online: it is sent nothing and is not silent. One
    /// that is halted is online, and its NMI ends the halt, so it answers as any other.
    #[test]
    fn a_parked_processor_is_neither_asked_nor_silent() {
        let machine = Fake::new(&[AT_ONCE, PARKED, AT_ONCE, AT_ONCE, PARKED]);
        assert_eq!(
            ask(&machine, 0, 100),
            Stopped {
                asked: 2,
                silent: 0,
                first_silent: None,
            }
        );
        assert_eq!(*machine.sent.borrow(), [2, 3]);
    }

    /// The asker, wherever it is, is never sent one.
    #[test]
    fn the_asker_is_not_asked() {
        for me in 0..3 {
            let machine = Fake::new(&[AT_ONCE, AT_ONCE, AT_ONCE]);
            assert_eq!(ask(&machine, me, 100).asked, 2);
            assert!(!machine.sent.borrow().contains(&me), "{me}");
            assert!(machine.words[me].runs());
        }
    }

    /// The wait ends with the last answer, or with the patience, and the silent are counted and the
    /// first named.
    #[test]
    fn the_wait_is_bounded_and_names_the_silent() {
        let machine = Fake::new(&[
            AT_ONCE,
            Some(Some(20)),
            NEVER_ANSWERS,
            AT_ONCE,
            NEVER_ANSWERS,
        ]);
        assert_eq!(
            ask(&machine, 0, 100),
            Stopped {
                asked: 4,
                silent: 2,
                first_silent: Some(2),
            }
        );
        assert!(machine.clock.get() <= 103, "{}", machine.clock.get());
        // All answer, the last after 20 readings: it does not wait out its patience.
        let machine = Fake::new(&[AT_ONCE, Some(Some(20)), AT_ONCE]);
        assert_eq!(ask(&machine, 0, 100).silent, 0);
        assert!(machine.clock.get() <= 25, "{}", machine.clock.get());
        // Alone: nobody to wait for.
        assert_eq!(ask(&Fake::new(&[AT_ONCE]), 0, 100).asked, 0);
    }

    /// A processor that was stopped stays so: coming online afterwards changes nothing.
    #[test]
    fn a_stopped_processor_never_runs_again() {
        let word = Word::new();
        word.online();
        word.stopped();
        word.online();
        assert!(!word.runs());
    }

    /// Of two processors that fail at the same moment one has the claim, and the other is told so
    /// and not that it has it already, whichever comes first and whether the kernel can tell them
    /// apart or not.
    #[test]
    fn one_claim_a_boot() {
        for (first, second) in [
            (Some(0), Some(1)),
            (Some(3), Some(0)),
            (Some(0), None),
            (None, Some(0)),
        ] {
            let claimed = AtomicUsize::new(NOBODY);
            assert_eq!(claim_for(&claimed, first), Ok(()));
            assert_eq!(claim_for(&claimed, second), Err(NoClaim::Another));
            // Its own report failed: it goes on with what it has.
            assert_eq!(claim_for(&claimed, first), Err(NoClaim::Again));
        }
    }

    /// Before the claim an NMI stops nobody; after it, everybody but the processor that has it, a
    /// processor whose stack does not say which it is among them.
    #[test]
    fn an_nmi_stops_everybody_but_the_claims_owner() {
        for by in [None, Some(0), Some(2)] {
            assert!(!stops(NOBODY, by), "{by:?}");
        }
        let claimed = word_of(Some(2));
        assert!(stops(claimed, Some(0)));
        assert!(stops(claimed, None));
        assert!(!stops(claimed, Some(2)));
        // The kernel cannot tell the owner: it sends none, so this one is from elsewhere.
        assert!(stops(word_of(None), Some(0)));
    }

    /// The NMI's frame is on one processor's stack, which says whose: the frame lies below the top
    /// and no further down than the stack is long.
    #[test]
    fn the_stack_names_the_processor() {
        let size = 0x4000;
        let tops = [Some(0x1_0000), None, Some(0x3_0000)];
        let by = |frame| taken_by(frame, size, tops.into_iter());
        assert_eq!(by(0x1_0000 - 176), Some(0));
        assert_eq!(by(0x3_0000 - 176), Some(2));
        assert_eq!(by(0x3_0000 - size), Some(2), "its lowest byte");
        assert_eq!(by(0x3_0000 - size - 8), None, "below it");
        assert_eq!(by(0x3_0000), None, "its top is past its end");
        assert_eq!(by(0x2_0000), None, "on no NMI stack");
    }
}
