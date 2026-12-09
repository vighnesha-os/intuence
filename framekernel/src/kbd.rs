//! The keyboard, as the kernel lends it (ADR-0022 I1, I2, I4, I5 and I7; TASKS item 289, K3): its
//! interrupt, its thread, one object for each loan, the lender and `keyboard_read`.
//!
//! **Who holds what.**
//! - [`CORE`] is the keyboard's core and the decoder (`keyboard.rs`, `ps2.rs`), under one lock that
//!   is only ever taken with interrupts off. The interrupt handler, the read, the lender, the
//!   display's way back and the thread each take it for one short section. They know a loan by its
//!   number only.
//! - [`RECORD`] is the thread's record of the present loan: its number, its holder's process and its
//!   object (I2, P11). The lender writes it in the same section that begins the loan, and only the
//!   thread takes it out, so the object reference is dropped on the thread. Lock order: [`RECORD`],
//!   then [`CORE`].
//!
//! **The thread** wakes when a key was queued, a chord was pressed or a loan ended. In one section
//! it moves the chord's mark onto its process through the record (I4), finds the loan that ended,
//! and sets the present object's `readable` from the queue's state (I1, I7). After the section it
//! wakes the object's waiters, raises an ended loan's `readable` once and drops its record, takes
//! the display back from a process the chord escaped from, and says so on the console. It never
//! prints a key (KB9).
//!
//! **The capability** (I1): until ONBF manifests carry capabilities, a process may be lent the
//! keyboard only if its creator granted it in its limits (`Limits::keyboard`), which only the boot
//! proof does. That grant is a stand-in for the manifest's declaration.
#![forbid(unsafe_code)]

use core::fmt::Write as _;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use origin_abi::{Error, Handle, rights, signals};
use origin_frame::objref::ObjectRef;
use origin_frame::sync::SpinLock;
use origin_frame::sync::ports::Source;

use crate::cpu::{self, CpuIndex, without_interrupts};
use crate::handles::Need;
use crate::ipc::{Object, note_cross_cpu_wakes};
use crate::keyboard::{CAPACITY, Event, Keyboard, Read, Refused, Write};
use crate::port::Ports;
use crate::process::Process;
use crate::ps2::Decoder;
use crate::wait::{KernelThreads, WaitQueue};

/// The keyboard's core and the decoder, under one lock taken only with interrupts off.
struct Core {
    keyboard: Keyboard<CAPACITY>,
    decoder: Decoder,
}

static CORE: SpinLock<Core> = SpinLock::new(Core {
    keyboard: Keyboard::new(),
    decoder: Decoder::new(),
});

/// The thread's record of the present loan.
struct Present {
    loan: u64,
    holder: ObjectRef<Process>,
    object: ObjectRef<KeyboardObject>,
}

static RECORD: SpinLock<Option<Present>> = SpinLock::new(None);

/// The thread sleeps here until there is work.
static WAKE: WaitQueue = WaitQueue::new();
/// There is work for the thread.
static WORK: AtomicBool = AtomicBool::new(false);
/// The keyboard is up: routed, its thread running and its interrupt on.
static UP: AtomicBool = AtomicBool::new(false);
/// Bytes the controller gave in IRQ 1's handler: one in each.
static IRQS: AtomicU64 = AtomicU64::new(0);

/// One loan's object (I1): what a keyboard handle names. Its `readable` is raised while its loan
/// is the present one and an event is queued, and once for good at its loan's end.
pub(crate) struct KeyboardObject {
    loan: u64,
    signals: AtomicU32,
    waiters: WaitQueue,
    source: Source<Ports>,
}

impl KeyboardObject {
    /// Its signals now.
    pub(crate) fn signals(&self) -> u32 {
        self.signals.load(Ordering::Acquire)
    }

    /// The threads waiting on it.
    pub(crate) const fn waiters(&self) -> &WaitQueue {
        &self.waiters
    }

    /// The bindings armed on it.
    pub(crate) const fn source(&self) -> &Source<Ports> {
        &self.source
    }

    /// Its loan's number.
    pub(crate) const fn loan(&self) -> u64 {
        self.loan
    }

    /// Sets `readable` to `on`, under [`CORE`]'s lock so that every setter's order is the lock's:
    /// true if it was raised now, and its waiters must be woken once the lock is released.
    fn store_readable(&self, on: bool) -> bool {
        let old = self
            .signals
            .swap(if on { signals::READABLE } else { 0 }, Ordering::AcqRel);
        on && old & signals::READABLE == 0
    }

    /// Wakes its waiters and fires its bindings: with no lock held, as every waker does.
    fn notify(&self) {
        note_cross_cpu_wakes(self.waiters.wake_all());
        self.source.deliver(&KernelThreads, || self.signals());
    }
}

/// The keyboard object `handle` names in `caller`'s table, if the handle meets `need`.
fn object_of(
    caller: &Process,
    handle: Handle,
    need: Need,
) -> Result<ObjectRef<KeyboardObject>, Error> {
    without_interrupts(|| match caller.handles.lock().get(handle, need)? {
        (Object::Keyboard(object), _) => Ok(object.clone()),
        _ => Err(Error::WrongType),
    })
}

/// A byte the controller gave in IRQ 1's handler (`i8042.rs`, I5), at `time` microseconds of the
/// monotonic clock: through the decoder into the core, under its lock. True if the keyboard's
/// thread was woken for it, so that the handler asks for a reschedule. Only the handler calls it
/// (the names gate).
pub(crate) fn from_controller(byte: u8, time: u64) -> bool {
    IRQS.fetch_add(1, Ordering::Relaxed);
    let wrote = {
        let core = &mut *CORE.lock();
        crate::keystroke::write_byte(&mut core.decoder, &mut core.keyboard, byte, time)
    };
    if matches!(wrote, Some(Write::Queued | Write::Chord(_))) {
        WORK.store(true, Ordering::Release);
        WAKE.wake_one()
    } else {
        false
    }
}

/// Tells the thread there is work.
fn poke() {
    WORK.store(true, Ordering::Release);
    let _ = WAKE.wake_one();
}

/// The keyboard's thread (I2, I4).
extern "sysv64" fn thread(_: u64) -> ! {
    loop {
        WAKE.wait_until(|| WORK.load(Ordering::Acquire));
        WORK.store(false, Ordering::Release);
        serve();
    }
}

/// One round of the thread's work.
fn serve() {
    let (notice, ended, raised) = without_interrupts(|| {
        let mut record = RECORD.lock();
        let core = &mut *CORE.lock();
        let notice = core.keyboard.take_notice();
        if let Some(marked) = core.keyboard.mark() {
            // The chord ended this record's loan: the record still holds its holder (I4, P11).
            let flag = record.as_ref().filter(|r| r.holder.id() == marked);
            let _ = core.keyboard.move_mark(marked, || {
                if let Some(r) = flag {
                    r.holder.set_escaped();
                }
            });
        }
        let present = core.keyboard.present().map(|p| p.number);
        let ended = if record.as_ref().is_some_and(|r| Some(r.loan) != present) {
            record.take()
        } else {
            None
        };
        let raised = record.as_ref().and_then(|r| {
            r.object
                .store_readable(core.keyboard.readable(r.loan))
                .then(|| r.object.clone())
        });
        (notice, ended, raised)
    });
    if let Some(object) = raised {
        object.notify();
    }
    if let Some(over) = ended {
        // Raised once at the end, and never touched after (I1).
        if over.object.store_readable(true) {
            over.object.notify();
        }
        drop(over);
    }
    match notice {
        Some(Some(holder)) => {
            crate::display::escaped(holder);
            say(format_args!(
                "the secure attention key: process {holder}'s loan ended, and it is lent nothing more in this boot"
            ));
            ESCAPES_SAID.fetch_add(1, Ordering::Release);
        }
        Some(None) => {
            say(format_args!("the secure attention key: nothing was lent"));
            ESCAPES_SAID.fetch_add(1, Ordering::Release);
        }
        None => {}
    }
}

/// The secure attention keys whose line the thread has written. The holder is told its loan ended before
/// that line, so a flow that writes after the holder's end waits for this, and the two lines stay whole.
pub(crate) static ESCAPES_SAID: AtomicU32 = AtomicU32::new(0);

fn say(line: core::fmt::Arguments<'_>) {
    let _ = writeln!(
        crate::sched::here_console(),
        "origin-kernel: keyboard: {line}"
    );
}

/// Why the keyboard was not lent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotLent {
    /// No keyboard is up on this machine.
    NoKeyboard,
    /// The process was not granted it (I1).
    NotGranted,
    /// The process does not hold the display's open loan (KB2).
    NoDisplay,
    /// The core refused: escaped, lent already, or out of loan numbers.
    Refused(Refused),
    /// The kernel has no memory for the object, or the process no room for the handle.
    Failed(Error),
}

impl core::fmt::Display for NotLent {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoKeyboard => f.write_str("not supported: no keyboard is up"),
            Self::NotGranted => f.write_str("refused: the process was not granted the keyboard"),
            Self::NoDisplay => f.write_str("refused: the process does not hold the display"),
            Self::Refused(Refused::Escaped) => {
                f.write_str("refused: the secure attention key ended its loan in this boot")
            }
            Self::Refused(Refused::Lent) => f.write_str("refused: it is lent already"),
            Self::Refused(Refused::Exhausted) => f.write_str("refused: no loan number is left"),
            Self::Failed(e) => write!(f, "failed: {e:?}"),
        }
    }
}

/// Whether `process` may be lent the display or the keyboard (I4): the display's lender asks too.
pub(crate) fn may_lend(process: &Process) -> bool {
    without_interrupts(|| {
        CORE.lock()
            .keyboard
            .may_lend(process.id(), process.escaped())
    })
}

/// Lends the keyboard to `process` (I1, I2): a new loan, its object, and a handle in the process's
/// table with `read` and `wait` alone. Only a process its creator granted the keyboard, and that
/// holds the display's open loan, is lent it.
///
/// # Errors
///
/// [`NotLent`].
pub(crate) fn lend_keyboard(process: &ObjectRef<Process>) -> Result<Handle, NotLent> {
    if !UP.load(Ordering::Acquire) {
        return Err(NotLent::NoKeyboard);
    }
    if !process.may_hold_keyboard() {
        return Err(NotLent::NotGranted);
    }
    if crate::display::open_holder() != Some(process.id()) {
        return Err(NotLent::NoDisplay);
    }
    let loan = without_interrupts(|| {
        let mut record = RECORD.lock();
        let core = &mut *CORE.lock();
        let loan = core
            .keyboard
            .begin_loan(process.id(), process.escaped())
            .map_err(NotLent::Refused)?;
        let object = KeyboardObject {
            loan: loan.number,
            signals: AtomicU32::new(0),
            waiters: WaitQueue::new(),
            source: Source::new(),
        };
        match ObjectRef::try_new(object) {
            Ok(object) => {
                *record = Some(Present {
                    loan: loan.number,
                    holder: process.clone(),
                    object,
                });
                Ok(loan.number)
            }
            Err(_) => {
                let _ = core.keyboard.end_loan(loan.number);
                Err(NotLent::Failed(Error::NoMemory))
            }
        }
    })?;
    let object = without_interrupts(|| {
        RECORD
            .lock()
            .as_ref()
            .filter(|r| r.loan == loan)
            .map(|r| r.object.clone())
    });
    let granted = object
        .ok_or(Error::Canceled)
        .and_then(|object| process.grant(Object::Keyboard(object), rights::KEYBOARD));
    granted.map_err(|e| {
        end(loan);
        NotLent::Failed(e)
    })
}

/// Ends loan `loan`, if it is still the present one, and tells the thread.
fn end(loan: u64) {
    if without_interrupts(|| CORE.lock().keyboard.end_loan(loan)) {
        poke();
    }
}

/// A process closed a handle to loan `loan`'s object (I2).
pub(crate) fn closed(loan: u64) {
    end(loan);
}

/// The display's loan has closed (KB1): the keyboard's loan ends in the same section, before the
/// display's way back begins. Called with interrupts off.
pub(crate) fn display_closed() {
    let ended = {
        let core = &mut *CORE.lock();
        core.keyboard
            .present()
            .is_some_and(|loan| core.keyboard.end_loan(loan.number))
    };
    if ended {
        poke();
    }
}

/// `keyboard_read`'s core (I1): up to `out.len()` events of the handle's loan, taken under the
/// lock, with the object's `readable` set from what is left. The caller copies them out after.
pub(crate) fn read(
    caller: &Process,
    handle: Handle,
    need: Need,
    out: &mut [Event],
) -> Result<usize, Error> {
    let object = object_of(caller, handle, need)?;
    let read = without_interrupts(|| {
        let core = &mut *CORE.lock();
        let read = core.keyboard.read(object.loan, out);
        let _ = object.store_readable(core.keyboard.readable(object.loan));
        read
    });
    match read {
        Read::Events(n) => Ok(n),
        Read::ShouldWait => Err(Error::ShouldWait),
        Read::LoanEnded => Err(Error::LoanEnded),
    }
}

/// Starts the keyboard on the boot processor, whose x2APIC ID is `apic` (I5): the handler is
/// registered, IRQ 1 routed to it, the thread started there, and the controller's interrupt turned
/// on. Says what it did on `com1`; false if any step failed on a machine whose controller answered.
pub(crate) fn start(com1: &mut crate::console::Console, apic: u32) -> bool {
    if !crate::i8042::present() {
        let _ = writeln!(
            com1,
            "origin-kernel: keyboard: not supported: no i8042 controller answered"
        );
        return true;
    }
    if origin_frame::irq::register(cpu::KEYBOARD_VECTOR, crate::i8042::on_interrupt).is_err() {
        let _ = writeln!(
            com1,
            "origin-kernel: keyboard: its vector is taken: keyboard failed"
        );
        return false;
    }
    let route = match crate::irq::route_keyboard(apic) {
        Ok(route) => route,
        Err(why) => {
            let _ = writeln!(
                com1,
                "origin-kernel: keyboard: not supported: IRQ 1 is not routed: {why}"
            );
            return true;
        }
    };
    if crate::sched::spawn(CpuIndex::BOOT, thread, 0).is_err() {
        let _ = writeln!(
            com1,
            "origin-kernel: keyboard: its thread did not start: keyboard failed"
        );
        return false;
    }
    let enabled = crate::i8042::enable_interrupt();
    let on = enabled.is_ok();
    UP.store(on, Ordering::Release);
    let config = match enabled {
        Ok(b) | Err(Some(b)) => b,
        Err(None) => 0xFF,
    };
    let _ = writeln!(
        com1,
        "origin-kernel: keyboard: IRQ 1 {route} to vector {:#x} on the boot processor; its thread started; the controller's configuration read back {config:#04x}{}",
        cpu::KEYBOARD_VECTOR,
        if on {
            " (interrupt and translation on)"
        } else {
            ", the interrupt or translation is not on: keyboard failed"
        }
    );
    on
}

/// Whether the keyboard is up.
pub(crate) fn up() -> bool {
    UP.load(Ordering::Acquire)
}

/// The keyboard is lent to nobody for the rest of the boot: its proof failed (ADR-0013 R2). A
/// loan that is open ends.
pub(crate) fn withhold() {
    UP.store(false, Ordering::Release);
    let ended = without_interrupts(|| {
        let core = &mut *CORE.lock();
        core.keyboard
            .present()
            .is_some_and(|loan| core.keyboard.end_loan(loan.number))
    });
    if ended {
        poke();
    }
}

/// No loan is open or recorded, and the mark names no process: as before the first lend, or after a loan
/// ended without the secure attention key (the coordinating session's ruling on Q12).
pub(crate) fn quiet() -> bool {
    without_interrupts(|| {
        let record = RECORD.lock();
        let core = CORE.lock();
        record.is_none() && core.keyboard.present().is_none() && core.keyboard.mark().is_none()
    })
}

/// Bytes the handler took (counts only, KB9).
pub(crate) fn bytes() -> u64 {
    IRQS.load(Ordering::Relaxed)
}
