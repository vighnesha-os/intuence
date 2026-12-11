//! The keyboard's core (ADR-0022 I2, I4, I6 and I7; TASKS item 289, K2): the queue, the loan, the
//! records of keys down and the secure attention key's mark. Pure: no interrupt, no object, no
//! lock and no allocation. K3 keeps one [`Keyboard`] in one `SpinLock`, taken only with
//! interrupts off, and calls it from the keyboard's interrupt handler, `keyboard_read`, the two
//! lenders and the keyboard's thread.
//!
//! **What it holds.**
//! - The queue of I7, with its drop rule: *D*, the number of keys whose press is queued or was
//!   read and whose release is not yet queued, never exceeds the queue's free places. So a press
//!   needs *D* + 2 free places, a repeat *D* + 1 and a queue less than half full, and a release of
//!   a key counted in *D* always fits. With 64 places, *D* stops at 63.
//! - The present loan: its number, never used again in a boot, and its holder's process ID. Never
//!   a reference to an object or a process (P11).
//! - Two records of keys down: every key the decoder gave, whichever loan it came under (the
//!   chord's filter reads Control and Alt here, KB5, and a key already down here is a repeat,
//!   I5), and the present loan's own (I6), cleared when a loan begins.
//! - The mark: the one place where the chord puts the process it escaped from, until the
//!   keyboard's thread moves it onto that process as a flag (I4, P11).
//!
//! **What is not here.** The objects and their `readable` signal, the thread, the interrupt, the
//! system call and the process's flag are K3's. [`Keyboard::readable`] says what the signal must
//! be, so that the thread can set it from the queue's state under the lock.
//!
//! **Nothing typed is printed** (KB9): the queue, the records and the events have no `Debug`
//! outside the host tests, and [`Keyboard`]'s own prints counts only.

mod keys;
mod queue;

pub use keys::Keys;
pub use queue::{EVENT_BYTES, Event, Kind, Queue};

/// The kernel's queue: 64 events, 1 KiB (I7).
pub const CAPACITY: usize = 64;

/// The chord's Delete: page 0x07's "Delete Forward" (I4). The keypad's Delete is not it.
const DELETE: u16 = 0x4C;
/// Left and right Control, and left and right Alt.
const CONTROLS: [u16; 2] = [0xE0, 0xE4];
const ALTS: [u16; 2] = [0xE2, 0xE6];
/// The usages a key event may carry (I3): `0x00` to `0x03` are not keys.
const KEYS: core::ops::RangeInclusive<u16> = 0x04..=0xE7;

/// A loan of the keyboard (I2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loan {
    /// The loan's number: from 1, never used twice in a boot.
    pub number: u64,
    /// The holder's process ID, which the kernel never uses twice in a boot (ADR-0005 C1).
    pub holder: u64,
}

/// What the handler's one write did with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    /// Queued for the present loan. The handler wakes the keyboard's thread.
    Queued,
    /// Dropped by I7's rule, and counted; the next event queued carries the flag.
    Dropped,
    /// To nobody, and not a drop: a release or repeat of a key the present loan never saw
    /// pressed (I6), or a usage that is no key.
    Withheld,
    /// Nothing is lent: the key was decoded for the chord, and goes nowhere.
    NotLent,
    /// The chord's Delete was pressed: the loan it ended, if one was on (I4). The handler wakes
    /// the keyboard's thread.
    Chord(Option<Loan>),
    /// A repeat or release of the chord's Delete: to nobody.
    ChordKey,
}

/// What a read gave (I1's answers that come from the queue).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// This many events, oldest first, at the start of the buffer.
    Events(usize),
    /// The loan is on and nothing is queued.
    ShouldWait,
    /// The handle's loan has ended: nothing is read after that.
    LoanEnded,
}

/// Why a lend was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The process escaped in this boot, or a chord's mark has not yet moved (I4).
    Escaped,
    /// The keyboard is lent.
    Lent,
    /// No loan number is left.
    Exhausted,
}

/// The keyboard's state, with a queue of `CAP` events.
#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct Keyboard<const CAP: usize> {
    queue: Queue<CAP>,
    present: Option<Loan>,
    /// The last loan number given; 0 before the first.
    last_loan: u64,
    /// Every key down that the decoder gave, whichever loan it came under.
    down: Keys,
    /// The present loan's keys counted in *D*: pressed during it, the press queued or read, the
    /// release not yet queued (I6, I7).
    held: Keys,
    /// The present loan's keys whose press was dropped, until their release.
    lost: Keys,
    /// The chord's Delete is down: its repeats and its release go to nobody.
    chord_delete: bool,
    /// The process the last chord escaped from, until the thread moves it onto the process.
    mark: Option<u64>,
    /// Chords since the thread last asked: `Some(Some(holder))` if one ended a loan.
    notice: Option<Option<u64>>,
    /// The next event queued carries the flag.
    flag_next: bool,
    /// Events dropped in this boot (saturating).
    dropped: u64,
}

impl<const CAP: usize> core::fmt::Debug for Keyboard<CAP> {
    /// Counts and the loan only, never a key (KB9).
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Keyboard")
            .field("queued", &self.queue.len())
            .field("loan", &self.present)
            .field("marked", &self.mark.is_some())
            .field("dropped", &self.dropped)
            .finish_non_exhaustive()
    }
}

impl<const CAP: usize> Default for Keyboard<CAP> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const CAP: usize> Keyboard<CAP> {
    pub const fn new() -> Self {
        Self {
            queue: Queue::new(),
            present: None,
            last_loan: 0,
            down: Keys::EMPTY,
            held: Keys::EMPTY,
            lost: Keys::EMPTY,
            chord_delete: false,
            mark: None,
            notice: None,
            flag_next: false,
            dropped: 0,
        }
    }

    /// The handler's one write: a key the decoder gave, `pressed` or released, whose last byte
    /// arrived at `time` microseconds (I4, I6, I7).
    ///
    /// The chord is looked for first, before any queue and any drop decision. A key already down
    /// is a repeat. Then the present loan's record decides who gets it: a release or repeat of a
    /// key this loan never saw pressed goes to nobody.
    pub fn write_key(&mut self, usage: u16, pressed: bool, time: u64) -> Write {
        if !KEYS.contains(&usage) {
            return Write::Withheld;
        }
        let repeat = pressed && self.down.contains(usage);
        if pressed {
            self.down.insert(usage);
        } else {
            self.down.remove(usage);
        }

        // The chord's filter (I4, KB5), on the record of every key.
        if usage == DELETE && self.chord_delete {
            if !pressed {
                self.chord_delete = false;
            }
            return Write::ChordKey;
        }
        if usage == DELETE && pressed && !repeat && self.chord_held() {
            self.chord_delete = true;
            let ended = self.present;
            if let Some(loan) = ended {
                // One section: the loan ends, the queue is emptied, and the process is marked.
                self.close();
                self.mark = Some(loan.holder);
            }
            self.notice = match (self.notice, ended) {
                // A chord that ended a loan is kept over one that ended none.
                (Some(Some(holder)), None) => Some(Some(holder)),
                _ => Some(ended.map(|loan| loan.holder)),
            };
            return Write::Chord(ended);
        }

        if self.present.is_none() {
            return Write::NotLent;
        }
        let d = self.held.count();
        if pressed && !repeat {
            if self.queue.free() >= d + 2 {
                self.held.insert(usage);
                return self.queue_event(usage, Kind::Pressed, time);
            }
            self.lost.insert(usage);
            return self.drop_event();
        }
        if pressed {
            if self.held.contains(usage) {
                if self.queue.free() > d && self.queue.len() < CAP / 2 {
                    return self.queue_event(usage, Kind::Repeated, time);
                }
                return self.drop_event();
            }
            if self.lost.contains(usage) {
                return self.drop_event();
            }
            return Write::Withheld;
        }
        if self.held.contains(usage) {
            // Counted in D, so it fits: the rule above keeps a place for it.
            self.held.remove(usage);
            return self.queue_event(usage, Kind::Released, time);
        }
        if self.lost.contains(usage) {
            self.lost.remove(usage);
            return self.drop_event();
        }
        Write::Withheld
    }

    /// Either Control and either Alt are down, whichever loan they were pressed under.
    fn chord_held(&self) -> bool {
        CONTROLS.iter().any(|&u| self.down.contains(u))
            && ALTS.iter().any(|&u| self.down.contains(u))
    }

    fn queue_event(&mut self, usage: u16, kind: Kind, time: u64) -> Write {
        let event = Event {
            time,
            usage,
            kind,
            modifiers: self.held.modifiers(),
            dropped_before: self.flag_next,
        };
        if self.queue.push(event) {
            self.flag_next = false;
            Write::Queued
        } else {
            self.drop_event()
        }
    }

    fn drop_event(&mut self) -> Write {
        self.dropped = self.dropped.saturating_add(1);
        self.flag_next = true;
        Write::Dropped
    }

    /// Ends the present loan: nothing queued for it reaches anyone (I2).
    fn close(&mut self) {
        self.present = None;
        self.queue.clear();
        self.flag_next = false;
    }

    /// `keyboard_read`'s core: takes up to `out.len()` events of loan `loan` out of the queue,
    /// oldest first, into `out` (I1). The caller refuses an empty buffer before it gets here.
    pub fn read(&mut self, loan: u64, out: &mut [Event]) -> Read {
        if self.present.map(|p| p.number) != Some(loan) {
            return Read::LoanEnded;
        }
        let mut n = 0;
        for slot in out.iter_mut() {
            let Some(event) = self.queue.pop() else { break };
            *slot = event;
            n += 1;
        }
        if n == 0 {
            Read::ShouldWait
        } else {
            Read::Events(n)
        }
    }

    /// Whether loan `loan`'s object has `readable` raised (I1, I7): while it is the present loan
    /// and an event is queued, and for good once it has ended. The keyboard's thread sets the
    /// signal from this, under the lock.
    pub fn readable(&self, loan: u64) -> bool {
        match self.present {
            Some(p) if p.number == loan => !self.queue.is_empty(),
            _ => loan != 0 && loan <= self.last_loan,
        }
    }

    /// Whether `holder` may be lent the keyboard or the display, which both lenders ask under the
    /// same lock (I4, P11). `escaped` is the process's own flag, which the thread set when it
    /// moved a mark onto it.
    pub fn may_lend(&self, holder: u64, escaped: bool) -> bool {
        // A process escaped from in this boot, once its mark has moved.
        if escaped {
            return false;
        }
        // The escaped process, before the thread has moved its mark: the window. The next rule
        // refuses it too; this one is P11's own, so that the window's refusal of the escaped
        // process does not rest on the rule for everyone else.
        if self.mark == Some(holder) {
            return false;
        }
        // Anyone, while a mark has not moved, so that a second chord cannot write over it.
        self.mark.is_none()
    }

    /// Lends the keyboard to `holder` (I2): a new loan number, and the loan's records cleared
    /// (I6). The lender has already checked that `holder` holds the display's open loan (KB2).
    pub fn begin_loan(&mut self, holder: u64, escaped: bool) -> Result<Loan, Refused> {
        if !self.may_lend(holder, escaped) {
            return Err(Refused::Escaped);
        }
        if self.present.is_some() {
            return Err(Refused::Lent);
        }
        let number = self.last_loan.checked_add(1).ok_or(Refused::Exhausted)?;
        self.last_loan = number;
        self.held = Keys::EMPTY;
        self.lost = Keys::EMPTY;
        self.flag_next = false;
        let loan = Loan { number, holder };
        self.present = Some(loan);
        Ok(loan)
    }

    /// Ends loan `loan` (I2): its display taken back, its holder ended or its handle closed. True
    /// if it ended now; ending a loan that has already ended changes nothing (P11).
    pub fn end_loan(&mut self, loan: u64) -> bool {
        if self.present.map(|p| p.number) == Some(loan) {
            self.close();
            true
        } else {
            false
        }
    }

    /// The handler's resynchronisation (T1, K3): a byte was lost between keys, so the record of
    /// every key down is forgotten, and with it the chord filter's Control and Alt. A chord then
    /// needs Control and Alt pressed again. The present loan's `held` and `lost` stay: a release
    /// still owed is the program's, and the loan's end clears them. The chord's Delete stays
    /// marked, so its repeats and release still go to nobody.
    ///
    /// A key of the present loan that is still down and repeats after this is a press again,
    /// since the record that made it a repeat is gone: its holder sees a second press before the
    /// release. A loss the decoder cannot see (a whole break byte, no error bit) is not cleared
    /// here; that key stays down until its next break.
    pub fn forget_down(&mut self) {
        self.down = Keys::EMPTY;
    }

    /// The present loan.
    pub const fn present(&self) -> Option<Loan> {
        self.present
    }

    /// The process in the mark's place, which the thread has yet to move (I4).
    pub const fn mark(&self) -> Option<u64> {
        self.mark
    }

    /// The thread's move of the mark onto process `holder` (I4): `flag` sets that process's flag,
    /// and only then is the place cleared, so the process is refused throughout. False, and
    /// nothing done, if the place does not hold `holder`. If the process has already ended,
    /// `flag` sets nothing: it can be lent nothing, and its ID is never used again in the boot.
    pub fn move_mark(&mut self, holder: u64, flag: impl FnOnce()) -> bool {
        if self.mark != Some(holder) {
            return false;
        }
        flag();
        self.mark = None;
        true
    }

    /// The chords since the thread last asked, if any: `Some(Some(holder))` if one ended
    /// `holder`'s loan, whose display the thread then takes back by that ID, and `Some(None)`
    /// if none did. The console's line is the thread's.
    pub fn take_notice(&mut self) -> Option<Option<u64>> {
        self.notice.take()
    }

    /// Events dropped in this boot (I7: counted, never named).
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Events queued.
    pub const fn queued(&self) -> usize {
        self.queue.len()
    }

    /// The present loan's *D*: keys whose press is queued or read and whose release is not yet
    /// queued.
    #[cfg(test)]
    pub(crate) fn counted(&self) -> usize {
        self.held.count()
    }

    /// The newest event queued, for the host tests.
    #[cfg(test)]
    pub(crate) fn newest(&self) -> Option<Event> {
        self.queue.newest()
    }
}

#[cfg(test)]
mod tests;
