//! The keyboard's queue (ADR-0022 I3, I7): a ring of a fixed number of events, made once, that
//! never allocates, and the event's version-1 layout.

/// What happened to the key: ADR-0022 I3's `kind`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
#[cfg_attr(
    not(test),
    allow(
        missing_debug_implementations,
        reason = "KB9: part of what a person typed"
    )
)]
#[repr(u8)]
pub enum Kind {
    Pressed = 1,
    Released = 2,
    Repeated = 3,
}

/// One key event, as a program reads it (ADR-0022 I3, version 1).
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
#[cfg_attr(
    not(test),
    allow(
        missing_debug_implementations,
        reason = "KB9: an event is what a person typed"
    )
)]
pub struct Event {
    /// When the key's last byte arrived: the monotonic clock, in microseconds.
    pub time: u64,
    /// The key's usage on page 0x07 ([`crate::ps2::PAGE`]).
    pub usage: u16,
    pub kind: Kind,
    /// The modifier keys down after this event, counting only those pressed during this loan
    /// (I6): bit n for usage `0xE0 + n`.
    pub modifiers: u8,
    /// Events were dropped between the event queued before this one and this one: bit 0 of
    /// `flags` (I7).
    pub dropped_before: bool,
}

/// An event's size as a program reads it.
pub const EVENT_BYTES: usize = 16;

impl Event {
    /// What a ring holds where no event is: never read, since a slot is read only below the
    /// ring's length.
    const NONE: Self = Self {
        time: 0,
        usage: 0,
        kind: Kind::Released,
        modifiers: 0,
        dropped_before: false,
    };

    /// The event's 16 bytes, little-endian, every one of them written, `reserved` included (KB9):
    /// `time`, `page`, `usage`, `kind`, `modifiers`, `flags` and `reserved`.
    pub fn to_bytes(self) -> [u8; EVENT_BYTES] {
        let [t0, t1, t2, t3, t4, t5, t6, t7] = self.time.to_le_bytes();
        let [p0, p1] = crate::ps2::PAGE.to_le_bytes();
        let [u0, u1] = self.usage.to_le_bytes();
        [
            t0,
            t1,
            t2,
            t3,
            t4,
            t5,
            t6,
            t7,
            p0,
            p1,
            u0,
            u1,
            self.kind as u8,
            self.modifiers,
            u8::from(self.dropped_before),
            0,
        ]
    }
}

/// A ring of at most `CAP` events, oldest first.
#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct Queue<const CAP: usize> {
    slots: [Event; CAP],
    head: usize,
    len: usize,
}

impl<const CAP: usize> core::fmt::Debug for Queue<CAP> {
    /// Its length only, never an event (KB9).
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Queue")
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}

impl<const CAP: usize> Queue<CAP> {
    pub const fn new() -> Self {
        const { assert!(CAP >= 2, "a queue holds at least a press and its release") };
        Self {
            slots: [Event::NONE; CAP],
            head: 0,
            len: 0,
        }
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The places not holding an event.
    pub const fn free(&self) -> usize {
        CAP.saturating_sub(self.len)
    }

    /// Adds `event` as the newest; false, and nothing changed, if the ring is full.
    pub fn push(&mut self, event: Event) -> bool {
        if self.len >= CAP {
            return false;
        }
        let at = (self.head + self.len) % CAP;
        match self.slots.get_mut(at) {
            Some(slot) => {
                *slot = event;
                self.len += 1;
                true
            }
            None => false,
        }
    }

    /// Takes the oldest event out.
    pub fn pop(&mut self) -> Option<Event> {
        if self.len == 0 {
            return None;
        }
        let event = self.slots.get(self.head).copied()?;
        if let Some(slot) = self.slots.get_mut(self.head) {
            *slot = Event::NONE;
        }
        self.head = (self.head + 1) % CAP;
        self.len -= 1;
        Some(event)
    }

    /// Empties the ring, and writes over every slot, so no key a person typed stays in it.
    pub fn clear(&mut self) {
        self.slots = [Event::NONE; CAP];
        self.head = 0;
        self.len = 0;
    }

    /// The newest event, for the host tests' checks of what was just queued.
    #[cfg(test)]
    pub(crate) fn newest(&self) -> Option<Event> {
        let last = self.len.checked_sub(1)?;
        self.slots.get((self.head + last) % CAP).copied()
    }
}

impl<const CAP: usize> Default for Queue<CAP> {
    fn default() -> Self {
        Self::new()
    }
}
