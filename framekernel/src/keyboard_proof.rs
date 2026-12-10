//! Boot proof of the keyboard (ADR-0022 I1, I2, I4, I5; TASKS item 289, K3): the controller's interrupt on
//! the boot processor, the keyboard's thread, and `tests/kernel/typed-keys`, which the kernel carries in its
//! image, lent the display and the keyboard.
//!
//! - **The lender's refusals** (I1, KB2): a process that holds the display and was not granted the keyboard
//!   is refused it; so is one granted it that does not hold the display; and a launch whose keyboard entry is
//!   not a keyboard's loan fails, and the console has the screen again.
//! - **The loan:** the program finds the keyboard in its start record with `read` and `wait` alone. Its first
//!   `keyboard_read` answers `should_wait`, and the handle can be neither copied nor sent. When the display is
//!   taken back, the keyboard is too: the program's wait ends, its read answers `loan_ended`, and it says so.
//!   After that it is lent neither the display nor the keyboard again (it has ended).
//!
//! Nothing types in this boot, so no key reaches the program. **The typed build** (`--cfg intuence_typed_keys`,
//! which `cargo xtask boot-typed-keys` gives) types a fixed sequence with QEMU's `sendkey` once the program is
//! ready, holds a key across a new loan, and sends the secure attention key (`typed.rs`). That is all the flag
//! changes: the interrupt, the decoder, the queue and the read are the same code in both builds, and the flag
//! appears in no other module (the names gate).
//!
//! A machine with no i8042, or whose IRQ 1 cannot be routed, says so, and has nothing to prove; so does one
//! whose display cannot be lent, since the keys follow the display (KB2), and a boot without randomness, which
//! launches nothing. If the proof fails, the keyboard is lent to nobody in that boot (ADR-0013 R2).
#![forbid(unsafe_code)]

use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::fmt::{self, Write};

use intuence_abi::start::role;
use intuence_abi::{Error, Handle, ObjectType, rights};
use intuence_frame::objref::ObjectRef;

use crate::console::{Console, LENDING};
use crate::cpu::CpuIndex;
use crate::display;
use crate::handles::Need;
use crate::ipc::{self, Object};
use crate::kbd::{self, NotLent};
use crate::launch::{self, Given, LendDisplay, ProgramLimits};
use crate::lending::State;
use crate::process::{BOOT_PROOF_PRINCIPAL, Ending, Limits, MemoryLimits, ObjectLimits, Process};
use crate::program::TYPED_KEYS;
use crate::{memory, sched};

#[cfg(intuence_typed_keys)]
mod typed;

/// Every build but the typed one: nothing is typed, so the program must have read nothing, and there is no
/// second loan.
#[cfg(not(intuence_typed_keys))]
mod typed {
    use core::cell::Cell;

    use super::{EVENT, Launched};
    use crate::console::Console;
    use crate::cpu::CpuIndex;
    use crate::process::Process;

    pub(super) fn keys(
        _: &mut Console,
        _: &Launched<'_>,
        keys: &mut [[u8; EVENT]],
        _: &Cell<usize>,
        _: u64,
    ) -> (bool, Option<u64>) {
        (keys.is_empty(), None)
    }

    pub(super) const fn held(
        _: &mut Console,
        _: &Process,
        _: CpuIndex,
        _: u64,
        _: Option<u64>,
        _: u32,
    ) -> bool {
        true
    }

    pub(super) const fn unread(_: &mut Console, _: &Process, _: CpuIndex, _: u64) -> bool {
        true
    }

    pub(super) const fn key_before_round(
        _: &mut Console,
        _: &Process,
        _: CpuIndex,
        _: u64,
    ) -> bool {
        true
    }
}

// The program's constants (`tests/kernel/typed-keys/src/main.rs`), copied.
/// Its tag for "ready": its first read, the copy and the send are done.
const READY: u32 = 0x5245_4144;
/// Its tag for "the loan ended", with its waits in the high half.
const ENDED: u32 = 0x454E_4445;
/// Its exit code once the loan has ended and it is let go.
const LET_GO: u64 = 0x474F_4E45;
/// Its tag for "it read", with 1 if the read answered as its argument expects (TASKS item 289's U1).
const TOOK: u32 = 0x544F_4F4B;
/// Its tag for "its binding fired", with 1 if it did.
const WOKEN: u32 = 0x574F_4B45;
/// Its argument for one read that answers loan_ended before the keyboard thread's round.
const BEFORE_END: &[u8] = b"before-end";

/// Bytes of one event, as `keyboard_read` writes it.
const EVENT: usize = crate::keyboard::EVENT_BYTES;

/// Seconds the program may take to start, and to end once told.
const PATIENCE: u64 = 30;

/// What the launcher holds: its end of each program's BOOTSTRAP.
const LAUNCHER: Limits = Limits {
    handles: 4,
    channels: 4,
    message_bytes: 64,
    debug_calls: false,
    keyboard: false,
    memory: MemoryLimits::NONE,
    // The one event it makes: the keyboard entry of the launch that names no loan.
    objects: ObjectLimits {
        events: 1,
        ..ObjectLimits::NONE
    },
    // It never runs (ADR-0005 G5, G6).
    threads: 0,
};

/// What the program is given (ADR-0005 G6): its five start handles and a port, room for many events' messages,
/// the developer calls, since it reports what its record holds, the keyboard (the stand-in for I1's
/// capability), one port with one binding, and one thread.
const RUN: ProgramLimits = ProgramLimits {
    limits: Limits {
        handles: 8,
        channels: 0,
        message_bytes: 4096,
        debug_calls: true,
        keyboard: true,
        memory: MemoryLimits::NONE,
        objects: ObjectLimits {
            events: 0,
            ports: 1,
            bindings: 1,
            bindings_per_port: 1,
        },
        threads: 1,
    },
    stack_pages: 8,
};

/// A process the kernel lends to and never runs: room for the one handle it may be lent.
fn holder(keyboard: bool) -> Option<ObjectRef<Process>> {
    let limits = Limits {
        handles: 2,
        keyboard,
        ..LAUNCHER
    };
    Process::proof(limits, (0, 0), BOOT_PROOF_PRINCIPAL).and_then(|p| ObjectRef::try_new(p).ok())
}

/// The console has the screen, and may lend it again.
fn with_the_console() -> bool {
    LENDING.state() == State::Console
}

fn verdict(ok: bool) -> &'static str {
    if ok { "" } else { ": keyboard failed" }
}

/// What the program said over its channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    /// A tag, and its value.
    Tag(u32, u32),
    /// An event, as `keyboard_read` wrote it.
    Key([u8; EVENT]),
    /// A message of another length.
    Other(usize),
}

/// A launched program, and the launcher's end of its channel.
struct Launched<'a> {
    process: ObjectRef<Process>,
    launcher: &'a Process,
    end: Handle,
}

impl Launched<'_> {
    /// The next thing it said, if it has said one.
    fn heard(&self) -> Option<Heard> {
        let Ok(ipc::Read::Message { bytes, .. }) =
            ipc::channel_read(&self.launcher.handles, self.end, Need::NOTHING, EVENT, 0)
        else {
            return None;
        };
        Some(match bytes.len() {
            8 => {
                let word = u64::from_le_bytes(bytes.as_slice().try_into().ok()?);
                Heard::Tag(word as u32, (word >> 32) as u32)
            }
            EVENT => Heard::Key(bytes.as_slice().try_into().ok()?),
            n => Heard::Other(n),
        })
    }

    /// Waits until it says `tag`, or ends, collecting the events it sends meanwhile: the tag's value.
    fn until(
        &self,
        tag: u32,
        keys: &mut Vec<[u8; EVENT]>,
        others: &Cell<usize>,
        tsc_hz: u64,
    ) -> Option<u32> {
        let found = Cell::new(None);
        let keys = RefCell::new(keys);
        let done = || {
            while found.get().is_none() {
                match self.heard() {
                    Some(Heard::Tag(t, value)) if t == tag => found.set(Some(value)),
                    Some(Heard::Key(key)) => keys.borrow_mut().push(key),
                    Some(Heard::Tag(..) | Heard::Other(_)) => others.set(others.get() + 1),
                    None => break,
                }
            }
            found.get().is_some() || self.process.ending().is_some()
        };
        sched::yield_until(done, tsc_hz, PATIENCE);
        let _ = done();
        found.get()
    }

    /// Lets it go: the launcher's end of its channel is closed, which it waits for once its loan has ended.
    /// How it ended, and whether the console has the screen.
    /// Writes it one message, its word to read: false if the write failed.
    fn tell(&self) -> bool {
        let l = self.launcher;
        let word = Vec::from([0; 8]);
        ipc::channel_write(
            &l.handles,
            &l.account,
            l.identity(),
            self.end,
            Need::NOTHING,
            word,
            &[],
            Need::NOTHING,
        )
        .is_ok()
    }

    fn let_go(self, tsc_hz: u64) -> (Option<Ending>, bool) {
        let _ = ipc::handle_close(self.launcher, self.end, Need::NOTHING);
        let over = || self.process.ending().is_some() && with_the_console();
        sched::yield_until(over, tsc_hz, 10);
        if !with_the_console() {
            let _ = display::recall();
            sched::yield_until(with_the_console, tsc_hz, 10);
        }
        (self.process.ending(), with_the_console())
    }
}

/// Launches the program from `launcher` on `cpu`, lent the display, given the keyboard by `keys`, and
/// given `args`.
fn launch<'a>(
    com1: &Console,
    launcher: &'a Process,
    keys: &LendDisplay<'_>,
    args: &[&[u8]],
    cpu: CpuIndex,
) -> Result<Launched<'a>, Error> {
    let (theirs, ours) = ipc::create_channel(&launcher.account)?;
    let end = launcher.grant(Object::Channel(ours), rights::CHANNEL)?;
    let screen = |child: &ObjectRef<Process>| {
        display::lend_display(child, com1).map_err(|_| Error::NotSupported)
    };
    let given = Given {
        bootstrap: Some(theirs),
        directory: None,
        display: Some(&screen),
        keyboard: Some(keys),
        args,
        env: &[],
    };
    let launched = launch::load_program(launcher, &TYPED_KEYS, &RUN)
        .and_then(|loaded| launch::start_program(loaded, given, cpu));
    match launched {
        Ok(launched) => Ok(Launched {
            process: launched.process,
            launcher,
            end,
        }),
        Err(error) => {
            let _ = ipc::handle_close(launcher, end, Need::NOTHING);
            Err(error)
        }
    }
}

/// Lends a child the keyboard, as only the kernel does.
fn lend_keys(child: &ObjectRef<Process>) -> Result<Handle, Error> {
    kbd::lend_keyboard(child).map_err(|why| match why {
        NotLent::Failed(error) => error,
        _ => Error::AccessDenied,
    })
}

/// What the program must report of its start record, and then of its first read, its copy and its send.
fn reports() -> Vec<u64> {
    let entry = |role: u32, object: ObjectType, rights: u32| {
        [
            u64::from(role) << 32 | object as u64,
            u64::from(rights) | 1 << 32,
        ]
    };
    let mut all = Vec::from([
        entry(role::SELF_PROCESS, ObjectType::Process, rights::PROCESS),
        entry(role::SELF_THREAD, ObjectType::Thread, rights::THREAD),
        entry(role::BOOTSTRAP, ObjectType::Channel, rights::CHANNEL),
        entry(role::DISPLAY, ObjectType::MemoryObject, rights::MAP),
        entry(role::KEYBOARD, ObjectType::Keyboard, rights::KEYBOARD),
    ])
    .concat();
    let status = |e: Error| e.raw() as u64;
    all.extend([
        status(Error::ShouldWait),
        status(Error::AccessDenied),
        status(Error::AccessDenied),
    ]);
    all
}

// ------------------------------------------------------------------ the proof's cases

/// The lender's refusals (I1, KB2).
fn refused(com1: &mut Console, launcher: &Process, cpu: CpuIndex, tsc_hz: u64) -> bool {
    // A process that holds the display and was not granted the keyboard.
    let ungranted = holder(false).is_some_and(|p| {
        let lent = display::lend_display(&p, com1).is_ok();
        let refused = kbd::lend_keyboard(&p);
        let _ = display::recall();
        sched::yield_until(with_the_console, tsc_hz, 10);
        lent && refused == Err(NotLent::NotGranted)
    });
    // A process granted the keyboard that does not hold the display.
    let undisplayed =
        holder(true).is_some_and(|p| kbd::lend_keyboard(&p) == Err(NotLent::NoDisplay));
    // A launch whose keyboard entry is an event's handle, not a keyboard's loan (S13). It is typed-keys' own
    // image through the same `start_program` path, with a real start record: Q12's reason for a second
    // program, that the script interpreter takes no start record, is met by a Rust image (the coordinating
    // session's ruling on Q12). It fails with wrong_type before the child's first instruction. No loan is
    // made and the mark does not move. The child's handles are gone (the event is ours alone again), as are
    // its memory and the launcher's end of its channel.
    // The launcher's table grows at its first handle, the end `launch` grants it, and keeps that room once
    // the end is closed (272 bytes: four slots and the free list). That room is the launcher's, which
    // `prove`'s own count takes back with it, so it is made before this count: a handle granted and closed.
    let warmed = ipc::create_channel(&launcher.account).is_ok_and(|(theirs, ours)| {
        drop(theirs);
        launcher
            .grant(Object::Channel(ours), rights::CHANNEL)
            .is_ok_and(|end| ipc::handle_close(launcher, end, Need::NOTHING).is_ok())
    });
    ipc::reap_closed();
    let handles = launcher.handle_count();
    // Settled first and again before the compare, as `prove` does around every case (TASKS item 67).
    let settled_before = sched::settle(tsc_hz).is_ok();
    let before = memory::stats();
    let (failed, quiet, alone) = match crate::event::Event::create(&launcher.account) {
        Ok(mut event) => {
            let not_a_loan = |child: &ObjectRef<Process>| {
                child.grant(Object::Event(event.clone()), rights::EVENT)
            };
            let failed = launch(com1, launcher, &not_a_loan, &[], cpu)
                .map(|program| program.let_go(tsc_hz))
                .err();
            sched::yield_until(with_the_console, tsc_hz, 10);
            ipc::reap_closed();
            let settled = sched::settle(tsc_hz).is_ok();
            let quiet = kbd::quiet();
            (
                failed,
                quiet,
                settled && ObjectRef::get_mut(&mut event).is_some(),
            )
        }
        Err(error) => (Some(error), kbd::quiet(), false),
    };
    let wrong_type = failed == Some(Error::WrongType);
    if !wrong_type {
        let _ = writeln!(
            com1,
            "intuence-kernel: keyboard: the launch ended with {failed:?}"
        );
    }
    let console = with_the_console();
    let same = || {
        memory::stats().map(|(h, f)| (h.bytes_in_use, f))
            == before.map(|(h, f)| (h.bytes_in_use, f))
    };
    let settled_after = sched::settle(tsc_hz).is_ok();
    sched::yield_until(same, tsc_hz, 2);
    let memory = warmed && settled_before && settled_after && same();
    if !memory {
        let (heap_now, frames_now) = memory::stats().map_or((0, 0), |(h, f)| (h.bytes_in_use, f));
        let (heap_before, frames_before) = before.map_or((0, 0), |(h, f)| (h.bytes_in_use, f));
        let _ = writeln!(
            com1,
            "intuence-kernel: keyboard: after the launch that names no loan: heap {heap_now} bytes (was {heap_before}), {frames_now} free frames (was {frames_before}); settled before {settled_before}, after {settled_after}"
        );
    }
    let kept = launcher.handle_count() == handles;
    let unloaned = wrong_type && quiet && alone && memory && kept && console;
    let ok = ungranted && undisplayed && unloaned;
    let _ = writeln!(
        com1,
        "intuence-kernel: keyboard: refused to a process with the display and without the right: {ungranted}; to one with the right and without the display: {undisplayed}; a launch whose keyboard entry names no loan failed with wrong_type: {wrong_type}; no loan was made and the mark did not move: {quiet}; the event it was given is ours alone again: {alone}; the heap and the free frames are as they were: {memory}; so are the launcher's handles: {kept}; the console had the screen again: {console}{}",
        verdict(ok)
    );
    ok
}

/// The program, lent the display and the keyboard, until the display is taken back.
fn lent(com1: &mut Console, launcher: &Process, cpu: CpuIndex, tsc_hz: u64) -> bool {
    let program = match launch(com1, launcher, &lend_keys, &[], cpu) {
        Ok(program) => program,
        Err(error) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: keyboard: {} was not launched: {error:?}{}",
                TYPED_KEYS.name,
                verdict(false)
            );
            return false;
        }
    };
    let (mut keys, others) = (Vec::new(), Cell::new(0));
    let ready = program.until(READY, &mut keys, &others, tsc_hz).is_some();
    let record = program.process.reports() == reports();
    // In the typed build, the sequence and then x's press, on which the display goes back (`typed.rs`). In
    // every other, nothing is typed.
    let (typed, pressed) = typed::keys(com1, &program, &mut keys, &others, tsc_hz);
    // The display goes back, and the keys with it (KB1).
    let held = LENDING.state() == State::Lent;
    let recalled = display::recall();
    let ended = program.until(ENDED, &mut keys, &others, tsc_hz);
    let silent = others.get() == 0;
    let (ending, back) = program.let_go(tsc_hz);
    let gone = ending == Some(Ending::Exited(LET_GO));
    let waits = ended.unwrap_or(0);
    let ok =
        ready && record && typed && held && recalled && ended.is_some() && silent && gone && back;
    let _ = writeln!(
        com1,
        "intuence-kernel: keyboard: {} was lent the display and the keyboard, with read and wait alone, and its first read was told to wait and its copy and its send of the handle refused: {}; taken back with the display, its read answered loan_ended after {} waits through wait_one and {} through a port: {}; it ended with its own code: {gone}; the console had the screen again: {back}{}",
        TYPED_KEYS.name,
        ready && record,
        waits & 0xFFFF,
        waits >> 16,
        held && recalled && ended.is_some() && silent,
        verdict(ok)
    );
    // In the typed build, a second loan while x is held, and the secure attention key; then a holder that
    // reads nothing more, and the one after it (TASKS item 289's control 11).
    let second = typed::held(com1, launcher, cpu, tsc_hz, pressed, waits);
    let unread = typed::unread(com1, launcher, cpu, tsc_hz);
    // In the typed build, a read of one key before the keyboard thread's round (TASKS item 289's U1, (a)).
    let key_before = typed::key_before_round(com1, launcher, cpu, tsc_hz);
    second && unread && key_before && ok
}

/// A read before the keyboard thread's round loses no wake-up (TASKS item 289's U1, (b)), and neither does
/// the next loan's beginning before that round. Each holder arms a binding for `readable`; the thread's
/// rounds are held off; the display is taken back, which ends the keyboard's loan; and the holder's read
/// answers loan_ended before any round. The first is woken once the rounds are let go. For the second, the
/// next loan begins before any round, and that alone must wake it: the rounds are let go only after.
fn before_round(com1: &mut Console, launcher: &Process, cpu: CpuIndex, tsc_hz: u64) -> bool {
    let (mut keys, others) = (Vec::new(), Cell::new(0));
    let launched = |com1: &mut Console, which: &str, args: &[&[u8]]| {
        let launched = launch(com1, launcher, &lend_keys, args, cpu);
        if let Err(error) = &launched {
            let _ = writeln!(
                com1,
                "intuence-kernel: keyboard: {which} was not launched: {error:?}{}",
                verdict(false)
            );
        }
        launched.ok()
    };
    let Some(first) = launched(com1, "a holder that reads before the round", &[BEFORE_END]) else {
        return false;
    };
    let ready = first.until(READY, &mut keys, &others, tsc_hz).is_some();
    kbd::hold_thread(true);
    let recalled = display::recall();
    let took = first.tell() && first.until(TOOK, &mut keys, &others, tsc_hz) == Some(1);
    kbd::hold_thread(false);
    let woken = first.until(WOKEN, &mut keys, &others, tsc_hz) == Some(1);
    let (ending, first_back) = first.let_go(tsc_hz);
    let after = ready && recalled && took && woken;
    let first_gone = ending == Some(Ending::Exited(LET_GO));
    let Some(second) = launched(
        com1,
        "a holder that reads before the next loan",
        &[BEFORE_END],
    ) else {
        return false;
    };
    let ready = second.until(READY, &mut keys, &others, tsc_hz).is_some();
    kbd::hold_thread(true);
    let recalled = display::recall();
    let took = second.tell() && second.until(TOOK, &mut keys, &others, tsc_hz) == Some(1);
    sched::yield_until(with_the_console, tsc_hz, 10);
    let next = launched(com1, "the next holder", &[]);
    let next_ready = next
        .as_ref()
        .is_some_and(|n| n.until(READY, &mut keys, &others, tsc_hz).is_some());
    // Still before any round: only the next loan's beginning can have woken it.
    let woken = second.until(WOKEN, &mut keys, &others, tsc_hz) == Some(1);
    kbd::hold_thread(false);
    let (next_ended, next_gone, next_back) = next.map_or((false, false, false), |next| {
        let recalled = display::recall();
        let ended = next.until(ENDED, &mut keys, &others, tsc_hz).is_some();
        let (ending, back) = next.let_go(tsc_hz);
        (
            recalled && ended,
            ending == Some(Ending::Exited(LET_GO)),
            back,
        )
    });
    let (ending, second_back) = second.let_go(tsc_hz);
    let next_loan = ready && recalled && took && next_ready && woken;
    let gone = first_gone && ending == Some(Ending::Exited(LET_GO)) && next_gone;
    let back = first_back && second_back && next_back;
    let silent = keys.is_empty() && others.get() == 0;
    let ok = after && next_loan && next_ended && gone && back && silent;
    let _ = writeln!(
        com1,
        "intuence-kernel: keyboard: a holder whose read answered loan_ended before the keyboard thread's round was woken through its port by that round: {after}; one whose read did so before the next loan began, both before any round, was woken through its port by that beginning: {next_loan}; the next holder's read answered loan_ended once its display was taken back: {next_ended}; all three ended with their own code: {gone}; the console had the screen again: {back}{}",
        verdict(ok)
    );
    ok
}

/// The proof, with a leak check of its own. Called from the boot flow on the boot processor `bsp`, whose
/// x2APIC ID is `apic`, with every scheduler running, and after the display's own proofs.
pub(crate) fn prove(
    com1: &mut Console,
    cpus: &[CpuIndex],
    bsp: CpuIndex,
    apic: u32,
    tsc_hz: u64,
    random: bool,
) -> bool {
    if !kbd::start(com1, apic) {
        kbd::withhold();
        return false;
    }
    let nothing = |com1: &mut Console, why: fmt::Arguments<'_>| {
        let _ = writeln!(
            com1,
            "intuence-kernel: keyboard: {why}; there is nothing to prove"
        );
        true
    };
    // Its start said why: no controller, or IRQ 1 not routed.
    if !kbd::up() {
        return true;
    }
    if !random {
        return nothing(
            com1,
            format_args!("randomness is withheld, so nothing is launched"),
        );
    }
    if let Err(why) = display::memory() {
        return nothing(
            com1,
            format_args!("the display cannot be lent ({why}), and the keys follow it"),
        );
    }
    // Settled first, so that only this proof moves the counts (TASKS item 67).
    let settled_before = sched::settle(tsc_hz);
    let before = memory::stats();
    let cpu = cpus.iter().copied().find(|&c| c != bsp).unwrap_or(bsp);
    let ok = Process::proof(LAUNCHER, (0, 0), BOOT_PROOF_PRINCIPAL).is_some_and(|launcher| {
        let cases = [refused, lent, before_round];
        cases.map(|case| case(com1, &launcher, cpu, tsc_hz)) == [true; 3]
    });
    let same = || {
        memory::stats().map(|(h, f)| (h.bytes_in_use, f))
            == before.map(|(h, f)| (h.bytes_in_use, f))
    };
    ipc::reap_closed();
    let settled_after = sched::settle(tsc_hz);
    sched::yield_until(same, tsc_hz, 2);
    let back = same() && settled_before.is_ok() && settled_after.is_ok();
    let (heap_now, frames_now) = memory::stats().map_or((0, 0), |(h, f)| (h.bytes_in_use, f));
    // After the counts are read, so that the words' own allocation is not in them.
    let unsettled = sched::not_settled(settled_before, settled_after);
    let (heap_before, frames_before) = before.map_or((0, 0), |(h, f)| (h.bytes_in_use, f));
    let _ = writeln!(
        com1,
        "intuence-kernel: keyboard: every launched process and all they held are gone: heap {heap_now} bytes (was {heap_before}), {frames_now} free frames (was {frames_before}); {} bytes from the controller{unsettled}{}",
        kbd::bytes(),
        verdict(back)
    );
    let ok = ok && back;
    if !ok {
        kbd::withhold();
    }
    ok
}
