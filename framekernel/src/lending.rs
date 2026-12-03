//! Who has the screen: the console, or the one process the kernel lent it to (ADR-0021 G1; TASKS
//! item 239). Pure, and tested on the host: one word, whose every change is one compare and swap,
//! so that "one holder at a time" is decided in one place. What each step does to the screen and
//! to the holder is [`crate::display`]'s.
//!
//! ```text
//! console -> clearing -> lent -> returning -> console
//!               |                    ^   \-> kept (never lent again in this boot)
//!               \--------------------/
//! ```
//!
//! The console reads the word inside its own lock, before it draws. So once the word has left
//! `console` and the lender has held that lock once, no line is being drawn, and none will be.

use core::sync::atomic::{AtomicU8, Ordering};

/// Who has the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    /// The console draws on it.
    Console = 0,
    /// The console draws on it, and it is not lent again in this boot: a processor did not answer
    /// when its last holder's mapping was taken away, so a stale translation may still reach it.
    Kept = 1,
    /// Nobody draws: it is being cleared for a holder.
    Clearing = 2,
    /// A process holds it.
    Lent = 3,
    /// Nobody draws: it is being taken back.
    Returning = 4,
    /// The console gave it up for good: the kernel's own tables could not map it (ADR-0010).
    Withdrawn = 5,
}

/// Why the display was not lent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A process holds it, or it is on its way to or from one.
    Out,
    /// It is not lent again in this boot ([`State::Kept`]).
    Kept,
    /// There is no screen to lend ([`State::Withdrawn`]).
    NoScreen,
}

impl State {
    const fn from_word(word: u8) -> Self {
        match word {
            0 => Self::Console,
            1 => Self::Kept,
            2 => Self::Clearing,
            3 => Self::Lent,
            4 => Self::Returning,
            // Nothing writes another value; "no screen" is the safe reading of one.
            _ => Self::Withdrawn,
        }
    }

    /// Whether the console may draw.
    pub const fn console_draws(self) -> bool {
        matches!(self, Self::Console | Self::Kept)
    }

    /// Whether a process may reach the screen, or may still be reaching it. A panic then stops
    /// the other processors before it draws.
    pub const fn away(self) -> bool {
        matches!(self, Self::Clearing | Self::Lent | Self::Returning)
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
            State::Kept => Refused::Kept,
            State::Withdrawn => Refused::NoScreen,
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

    /// No process reaches it any more and it is clear: the console has it, for good if a processor
    /// did not answer (`stalled`). `false` if it was not being taken back.
    pub fn back(&self, stalled: bool) -> bool {
        let to = if stalled { State::Kept } else { State::Console };
        self.step(State::Returning, to)
    }

    /// The console gives it up for good. Only while it draws on it.
    pub fn withdraw(&self) -> bool {
        self.step(State::Console, State::Withdrawn) || self.step(State::Kept, State::Withdrawn)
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

    const ALL: [State; 6] = [
        State::Console,
        State::Kept,
        State::Clearing,
        State::Lent,
        State::Returning,
        State::Withdrawn,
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
        let steps: [Row<'_>; 7] = [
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
                &[(State::Returning, State::Console)],
            ),
            (
                "back, stalled",
                |l| l.back(true),
                &[(State::Returning, State::Kept)],
            ),
            (
                "withdraw",
                Lending::withdraw,
                &[
                    (State::Console, State::Withdrawn),
                    (State::Kept, State::Withdrawn),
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

    /// The console draws exactly when no process may reach the screen, and not once it has given
    /// it up.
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

    /// A lend is refused by name while one is out, after a stall, and with no screen.
    #[test]
    fn a_second_holder_is_refused() {
        for (state, why) in [
            (State::Clearing, Refused::Out),
            (State::Lent, Refused::Out),
            (State::Returning, Refused::Out),
            (State::Kept, Refused::Kept),
            (State::Withdrawn, Refused::NoScreen),
        ] {
            assert_eq!(at(state).lend(), Err(why));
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
