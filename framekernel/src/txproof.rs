//! What a boot found of the network card's transmit ring, whether that holds, and the line that says so
//! (ADR-0013 Amendment 4, owner items 460 and 464). `virtionet` counts; this judges, so that the host tests
//! the judgement, and so that the boot test's own tests read the very line the kernel writes.
//!
//! **Two things are told apart.** That the ring works: every frame was sent and taken back, and no sender was
//! left waiting. And that a sender waits while the ring is full. The second needs a card that is slower than
//! the kernel for five frames, and a card that empties the ring as fast as it is filled shows no fault of the
//! kernel. So it is tried, each time after the card has nothing left to do, at most [`TRIES`] times, and a
//! machine on which it never came about is a machine on which it was not shown.
#![forbid(unsafe_code)]

use core::fmt;

/// How often the receive thread tries to find the ring full.
pub const TRIES: u64 = 3;

/// What the boot counted.
#[derive(Clone, Copy, Debug)]
pub struct Transmit {
    /// The receive thread ended, the card took the transmit queue's interrupt vector, and it kept the ring's
    /// rules.
    pub driven: bool,
    /// The ring's descriptors, and those free at the end.
    pub descriptors: usize,
    pub free: usize,
    /// Frames queued, and frames the card reported done.
    pub sent: u64,
    pub reclaimed: u64,
    /// How often a sender's wait lasted until its time ran out, whether or not its frame was done by then: a
    /// card that is done and an interrupt that wakes nobody leave a sender waiting too.
    pub left_waiting: u64,
    /// How often a frame found every descriptor in flight.
    pub full: u64,
    /// How often a sender slept, how often the card's interrupt found one asleep, and how many of those
    /// interrupts came.
    pub slept: u64,
    pub woken: u64,
    pub interrupts: u64,
    /// Batches larger than the ring that were queued, and whether one of them found it full and its sender
    /// slept until the card's interrupt woke it.
    pub tries: u64,
    pub wait_shown: bool,
}

impl Transmit {
    /// Whether the transmit ring's result holds. More frames than descriptors went through it, so descriptors
    /// were used again; and the card's interrupt came, without which no wait would end in time.
    pub fn holds(&self) -> bool {
        self.driven
            && self.sent > self.descriptors as u64
            && self.reclaimed == self.sent
            && self.free == self.descriptors
            && self.left_waiting == 0
            && self.interrupts > 0
            && (self.wait_shown || self.tries >= TRIES)
    }

    /// What became of the wait for a full ring.
    fn wait(&self) -> &'static str {
        if self.wait_shown {
            "was shown"
        } else if self.tries >= TRIES {
            "was not shown on this machine"
        } else {
            "was not tried to the end"
        }
    }
}

/// The line, without the kernel's name in front.
impl fmt::Display for Transmit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            descriptors,
            free,
            sent,
            reclaimed,
            left_waiting,
            full,
            slept,
            woken,
            interrupts,
            tries,
            ..
        } = self;
        write!(
            f,
            "virtio-net TX: {sent} frames through {descriptors} descriptors (buffers allocated once), {reclaimed} completions reclaimed, {free} of {descriptors} free at the end; the ring was full {full} times and senders slept {slept} times, woken by the TX-completion interrupt {woken} (of {interrupts}); {left_waiting} waits ran out; in {tries} of at most {TRIES} tries the wait for a full ring {}; consistent {}{}",
            self.wait(),
            self.holds(),
            if self.holds() {
                ""
            } else {
                ": virtio-net failed"
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A boot on QEMU's software processor.
    const SHOWN: Transmit = Transmit {
        driven: true,
        descriptors: 4,
        free: 4,
        sent: 25,
        reclaimed: 25,
        left_waiting: 0,
        full: 1,
        slept: 2,
        woken: 2,
        interrupts: 22,
        tries: 1,
        wait_shown: true,
    };

    /// A card that took every frame of three batches as it was queued. Nobody had to sleep.
    const NOT_SHOWN: Transmit = Transmit {
        sent: 35,
        reclaimed: 35,
        full: 0,
        slept: 0,
        woken: 0,
        tries: TRIES,
        wait_shown: false,
        ..SHOWN
    };

    #[test]
    fn both_boots_hold_and_the_line_tells_them_apart() {
        assert!(SHOWN.holds() && NOT_SHOWN.holds());
        assert!(SHOWN.to_string().ends_with(
            "in 1 of at most 3 tries the wait for a full ring was shown; consistent true"
        ));
        assert!(NOT_SHOWN.to_string().ends_with(
            "in 3 of at most 3 tries the wait for a full ring was not shown on this machine; consistent true"
        ));
    }

    #[test]
    fn each_thing_the_ring_must_do_fails_it_alone_whether_the_wait_was_shown_or_not() {
        type Spoil = fn(&mut Transmit);
        let spoils: [(&str, Spoil); 7] = [
            ("the thread did not end", |t| t.driven = false),
            ("a frame was not taken back", |t| t.reclaimed -= 1),
            ("a descriptor is missing", |t| t.free -= 1),
            ("a sender was left waiting", |t| t.left_waiting = 1),
            ("no interrupt came", |t| t.interrupts = 0),
            ("no descriptor was used again", |t| {
                (t.sent, t.reclaimed) = (4, 4);
            }),
            ("the wait was not tried to the end", |t| {
                (t.tries, t.wait_shown) = (TRIES - 1, false);
            }),
        ];
        for (why, spoil) in spoils {
            for sound in [SHOWN, NOT_SHOWN] {
                let mut found = sound;
                spoil(&mut found);
                assert!(!found.holds(), "{why}");
                assert!(
                    found
                        .to_string()
                        .ends_with("; consistent false: virtio-net failed"),
                    "{why}"
                );
            }
        }
    }
}
