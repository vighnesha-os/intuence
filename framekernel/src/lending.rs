//! Who has the screen: the console, or the one process the kernel lent it to (ADR-0021 G1; TASKS
//! item 239). Pure, and tested on the host: one word, whose every change is one compare and swap,
//! so that "one holder at a time" is decided in one place. What each step does to the screen and
//! to the holder is [`crate::display`]'s.
//!
//! ```text
//! console -> clearing -> lent -> returning -> console (or kept, if its proof failed)
//!               |                  ^    \        ^
//!               \------------------/     \-> stranded (a processor may still reach it)
//! any of them -> seized (a report that ends the kernel took it, for good)
//! ```
//!
//! The console reads the word inside its own lock, before it draws. So once the word has left
//! `console` and the lender has held that lock once, no line is being drawn, and none will be.

use core::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// Who has the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    /// The console draws on it.
    Console = 0,
    /// The console draws on it, and it is not lent in this boot: the display's boot proof failed
    /// (ADR-0013 R2).
    Kept = 1,
    /// The console draws on it, and for good: a report that ends the kernel took it from whoever had
    /// it (G1 (b)).
    Seized = 2,
    /// Nobody draws: it is being cleared for a holder.
    Clearing = 3,
    /// A process holds it.
    Lent = 4,
    /// Nobody draws: it is being taken back.
    Returning = 5,
    /// The console gave it up for good: the kernel's own tables could not map it (ADR-0010).
    Withdrawn = 6,
    /// Nobody draws: its last holder's mapping is gone, but a processor has not answered the
    /// shootdown, so a translation it kept may still reach the screen. Neither the console nor
    /// another holder has it until none can (item 450).
    Stranded = 7,
}

/// Why the display was not lent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A process holds it, or it is on its way to or from one.
    Out,
    /// It is not lent in this boot ([`State::Kept`], [`State::Seized`]).
    Kept,
    /// A processor may still reach it through its last holder's mapping ([`State::Stranded`]).
    Stranded,
    /// There is no screen to lend ([`State::Withdrawn`]).
    NoScreen,
}

impl State {
    const fn from_word(word: u8) -> Self {
        match word {
            0 => Self::Console,
            1 => Self::Kept,
            2 => Self::Seized,
            3 => Self::Clearing,
            4 => Self::Lent,
            5 => Self::Returning,
            7 => Self::Stranded,
            // Nothing writes another value; "no screen" is the safe reading of one.
            _ => Self::Withdrawn,
        }
    }

    /// Whether the console may draw.
    pub const fn console_draws(self) -> bool {
        matches!(self, Self::Console | Self::Kept | Self::Seized)
    }

    /// Whether a process may reach the screen, or may still be reaching it, so that what it shows is
    /// not the console's.
    pub const fn away(self) -> bool {
        matches!(
            self,
            Self::Clearing | Self::Lent | Self::Returning | Self::Stranded
        )
    }
}

/// The word.
#[derive(Debug)]
pub struct Lending(AtomicU8);

impl Lending {
    /// The console has the screen.
    pub const fn new() -> Self {
        Self(AtomicU8::new(State::Console as u8))
    }

    /// Who has the screen now.
    pub fn state(&self) -> State {
        State::from_word(self.0.load(Ordering::Acquire))
    }

    fn step(&self, from: State, to: State) -> bool {
        self.0
            .compare_exchange(from as u8, to as u8, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Takes the screen from the console for a holder. Of any number of callers at once, one
    /// succeeds.
    ///
    /// # Errors
    ///
    /// [`Refused`], with nothing changed.
    pub fn lend(&self) -> Result<(), Refused> {
        if self.step(State::Console, State::Clearing) {
            return Ok(());
        }
        Err(match self.state() {
            State::Kept | State::Seized => Refused::Kept,
            State::Withdrawn => Refused::NoScreen,
            State::Stranded => Refused::Stranded,
            // `Console` again: it was out when the step was tried.
            _ => Refused::Out,
        })
    }

    /// The lender gives up before anything of the screen was cleared: the console goes on where it
    /// was. `false` if it was not being cleared.
    pub fn give_up(&self) -> bool {
        self.step(State::Clearing, State::Console)
    }

    /// It is clear, and its holder may have it. `false` if it was taken back meanwhile.
    pub fn lent(&self) -> bool {
        self.step(State::Clearing, State::Lent)
    }

    /// Begins to take it back, from its holder or from a lender that could not hand it over. Of
    /// any number of callers at once, one succeeds, and that one finishes it ([`Self::back`]).
    pub fn take_back(&self) -> bool {
        self.step(State::Lent, State::Returning) || self.step(State::Clearing, State::Returning)
    }

    /// No process reaches it any more: the console has it, and keeps it if its proof failed (`kept`).
    /// `false` if it was not on its way back.
    pub fn back(&self, kept: bool) -> bool {
        let to = if kept { State::Kept } else { State::Console };
        self.step(State::Returning, to) || self.step(State::Stranded, to)
    }

    /// A processor may still reach it, so nobody has it until [`back`](Self::back). `false` if it was
    /// not being taken back.
    pub fn strand(&self) -> bool {
        self.step(State::Returning, State::Stranded)
    }

    /// The console keeps it: it is lent to nobody in this boot. `false` if the console has not got it,
    /// or keeps it already.
    pub fn keep(&self) -> bool {
        self.step(State::Console, State::Kept)
    }

    /// The console gives it up for good. Only while it draws on it, before any is lent.
    pub fn withdraw(&self) -> bool {
        self.step(State::Console, State::Withdrawn) || self.step(State::Kept, State::Withdrawn)
    }

    /// A report that ends the kernel takes the screen for good, whoever has it: who had it. `None`, with
    /// nothing changed, if such a report has it already or there is no screen.
    pub fn seize(&self) -> Option<State> {
        self.0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                let from = State::from_word(word);
                (!matches!(from, State::Seized | State::Withdrawn)).then_some(State::Seized as u8)
            })
            .ok()
            .map(State::from_word)
    }
}

/// The loan that is on its way back and that a step can take further, by its number, or none. A loan's
/// number is never 0 and never used again in a boot.
#[derive(Debug, Default)]
pub struct Returning(AtomicU64);

impl Returning {
    /// There is none.
    pub const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// `loan` is over, and its way back is there to be taken further.
    pub fn begin(&self, loan: u64) {
        self.0.store(loan, Ordering::Release);
    }

    /// There is nothing more to do for `loan`. Once the console has the screen the next loan can be made
    /// and be over too, before the flow that brought `loan` back comes here: that one's way back stays.
    pub fn end(&self, loan: u64) {
        let _ = self
            .0
            .compare_exchange(loan, 0, Ordering::Release, Ordering::Relaxed);
    }

    /// Whether `loan` is the one.
    pub fn is(&self, loan: u64) -> bool {
        self.0.load(Ordering::Acquire) == loan
    }

    /// Whether there is one: one relaxed load, for whoever reaps.
    pub fn any(&self) -> bool {
        self.0.load(Ordering::Relaxed) != 0
    }
}

impl Default for Lending {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::vec::Vec;

    const ALL: [State; 8] = [
        State::Console,
        State::Kept,
        State::Seized,
        State::Clearing,
        State::Lent,
        State::Returning,
        State::Withdrawn,
        State::Stranded,
    ];

    fn at(state: State) -> Lending {
        Lending(AtomicU8::new(state as u8))
    }

    /// Every step from every state: where it leads, or that it changes nothing.
    #[test]
    fn each_step_leaves_one_state_only() {
        type Step = fn(&Lending) -> bool;
        /// Its name, the step, and where it leads from each state it is allowed in.
        type Row<'a> = (&'a str, Step, &'a [(State, State)]);
        let steps: [Row<'_>; 10] = [
            (
                "lend",
                |l| l.lend().is_ok(),
                &[(State::Console, State::Clearing)],
            ),
            (
                "give up",
                Lending::give_up,
                &[(State::Clearing, State::Console)],
            ),
            ("lent", Lending::lent, &[(State::Clearing, State::Lent)]),
            (
                "take back",
                Lending::take_back,
                &[
                    (State::Lent, State::Returning),
                    (State::Clearing, State::Returning),
                ],
            ),
            (
                "back",
                |l| l.back(false),
                &[
                    (State::Returning, State::Console),
                    (State::Stranded, State::Console),
                ],
            ),
            (
                "back, and kept",
                |l| l.back(true),
                &[
                    (State::Returning, State::Kept),
                    (State::Stranded, State::Kept),
                ],
            ),
            (
                "strand",
                Lending::strand,
                &[(State::Returning, State::Stranded)],
            ),
            ("keep", Lending::keep, &[(State::Console, State::Kept)]),
            (
                "withdraw",
                Lending::withdraw,
                &[
                    (State::Console, State::Withdrawn),
                    (State::Kept, State::Withdrawn),
                ],
            ),
            (
                "seize",
                |l| l.seize().is_some(),
                &[
                    (State::Console, State::Seized),
                    (State::Kept, State::Seized),
                    (State::Clearing, State::Seized),
                    (State::Lent, State::Seized),
                    (State::Returning, State::Seized),
                    (State::Stranded, State::Seized),
                ],
            ),
        ];
        for (name, step, allowed) in steps {
            for from in ALL {
                let lending = at(from);
                let to = allowed.iter().find(|(f, _)| *f == from).map(|(_, t)| *t);
                assert_eq!(step(&lending), to.is_some(), "{name} from {from:?}");
                assert_eq!(lending.state(), to.unwrap_or(from), "{name} from {from:?}");
            }
        }
    }

    /// The console draws exactly when no process may reach the screen, on no processor, and not once
    /// it has given it up.
    #[test]
    fn the_console_never_draws_while_a_process_may() {
        for state in ALL {
            assert!(!(state.console_draws() && state.away()), "{state:?}");
            assert_eq!(
                state.console_draws() || state.away(),
                state != State::Withdrawn,
                "{state:?}"
            );
            assert_eq!(State::from_word(state as u8), state);
        }
        assert_eq!(State::from_word(200), State::Withdrawn);
    }

    /// A lend is refused by name while one is out, while a processor may still reach it, and with no
    /// screen.
    #[test]
    fn a_second_holder_is_refused() {
        for (state, why) in [
            (State::Clearing, Refused::Out),
            (State::Lent, Refused::Out),
            (State::Returning, Refused::Out),
            (State::Kept, Refused::Kept),
            (State::Seized, Refused::Kept),
            (State::Withdrawn, Refused::NoScreen),
            (State::Stranded, Refused::Stranded),
        ] {
            assert_eq!(at(state).lend(), Err(why));
        }
    }

    /// The flow that brings the first loan back is held up once the console has the screen, and a second
    /// loan is made and taken back meanwhile. The first one's end leaves the second one's way back.
    #[test]
    fn a_late_end_leaves_the_next_loans_way_back() {
        let (lending, returning) = (Lending::new(), Returning::new());
        assert!(!returning.any());
        for loan in [1, 2] {
            assert_eq!(lending.lend(), Ok(()));
            assert!(lending.lent() && lending.take_back());
            returning.begin(loan);
            assert!(returning.any() && returning.is(loan));
            if loan == 1 {
                // Its last step, but for `end`.
                assert!(lending.back(false));
            }
        }
        returning.end(1);
        assert!(returning.any() && returning.is(2) && !returning.is(1));
        assert!(lending.back(false));
        returning.end(2);
        assert!(!returning.any());
    }

    /// A last report learns who had the screen, so that it starts it again if that was not the console,
    /// and once it has the screen no step gives it away.
    #[test]
    fn a_last_report_takes_the_screen_from_whoever_has_it() {
        for from in ALL {
            let lending = at(from);
            let had = lending.seize();
            match from {
                State::Seized | State::Withdrawn => assert_eq!(had, None),
                _ => assert_eq!(had, Some(from)),
            }
            if from == State::Withdrawn {
                continue;
            }
            assert_eq!(lending.state(), State::Seized);
            assert!(lending.state().console_draws() && !lending.state().away());
            assert!(lending.lend().is_err() && !lending.lent() && !lending.take_back());
            assert!(!lending.back(false) && !lending.strand());
            assert!(!lending.give_up() && !lending.withdraw());
            assert_eq!((lending.state(), lending.seize()), (State::Seized, None));
        }
    }

    /// Of many that lend at once one gets it, and of many that take it back one does.
    #[test]
    fn of_many_at_once_one_succeeds() {
        for _ in 0..200 {
            for (from, step) in [
                (
                    State::Console,
                    (|l| l.lend().is_ok()) as fn(&Lending) -> bool,
                ),
                (State::Lent, Lending::take_back),
            ] {
                let (lending, won) = (at(from), AtomicUsize::new(0));
                std::thread::scope(|scope| {
                    let threads: Vec<_> = (0..4)
                        .map(|_| {
                            scope.spawn(|| {
                                won.fetch_add(usize::from(step(&lending)), Ordering::Relaxed)
                            })
                        })
                        .collect();
                    for thread in threads {
                        thread.join().unwrap();
                    }
                });
                assert_eq!(won.load(Ordering::Relaxed), 1);
            }
        }
    }
}
