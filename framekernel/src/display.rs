//! The display, as the kernel lends it to one process at a time (ADR-0021 G1 to G3; ADR-0005
//! Amendment 12; TASKS item 239).
//!
//! The console has the firmware's framebuffer. [`lend_display`] takes it from the console, clears every byte
//! of it and gives a process a handle with the `map` right and no other: to a memory object that is
//! the display's own pages (`MemoryObject::display`), mapped read and write, write-combining
//! (ADR-0021 Amendment 1), never executable, into that process's own space and once at a time (`crate::mapping::Kind`).
//!
//! **One holder, decided in two words.** [`LENDING`] says who has the screen, and [`OPEN`] which loan
//! may be mapped. Each loan has a number of its own, never used again in a boot, so a handle or a
//! mapping left from an earlier loan stands for nothing, however late it is used.
//!
//! **Taken back without the holder's help** ([`take_back`]): the loan is closed, so no map of it can
//! succeed from then on (`UserSpace::map_display` asks in the space's own turn); its mapping is taken
//! out of the holder's space, with the shootdown every unmap has; the console starts the screen again
//! and says so on both outputs. That happens when the holder closes its handle ([`closed`]), when it
//! ends, before `TERMINATED` is raised ([`ended`]), and whenever the kernel decides to ([`recall`]).
//!
//! **If a processor does not answer** that shootdown, or the one of an unmap of the holder's own, it
//! may still hold a translation, and may still draw. So nobody has the screen until no processor can
//! reach it: not the console, whose lines are on the UART alone meanwhile, and not another holder
//! (owner item 450). The holder may go on or end. The kernel keeps its address space, and asks again
//! once that processor has answered something, or has left the space.
//!
//! **The way back is nobody's own.** A loan that is over is in [`BACK`] until the console has the screen,
//! and each step of its way back is one section with interrupts off ([`step`]). So a flow that is switched
//! out, as an idle one is for as long as any thread is ready, never has it: whoever reaps threads next
//! goes on with it ([`retry`]), and so does whoever asks for the display.
//!
//! **A report that ends the kernel** takes the screen whoever has it, once the other processors are
//! stopped ([`crate::last_report`]).
//!
//! **Who may be lent it:** whoever names [`lend_display`], which the gate on listed names keeps to the boot
//! proof until the compositor's threat model names a holder (ADR-0021 G2 and G4).
//!
//! **What it costs.** Clearing the screen at a hand-over is one write for each four bytes of it, to
//! write-combining memory, and one SFENCE after them all. Its write-combining figures are not measured
//! yet (ledger row CL65); uncached, at the figures of ADR-0021's "Cost", it took 0.1 to 0.25 s for
//! 1280 by 800. It runs with interrupts as
//! the caller has them, [`PIECE`] words at a time, so it holds nothing up but its caller. The
//! console's own start of the screen goes through its queue, a section at a time.
#![forbid(unsafe_code)]

use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use intuence_abi::{Error, Handle};
use intuence_frame::display::{DisplayMemory, NoDisplay};
use intuence_frame::objref::ObjectRef;
use intuence_frame::once::SetOnce;
use intuence_frame::sync::SpinLock;
use intuence_frame::userspace::{Taken, Taking, UserSpace};
use intuence_syscalls::system_kernel::types::DISPLAY_RIGHTS;

use crate::console::{Console, LENDING, Queued};
use crate::cpu::without_interrupts;
use crate::ipc::Object;
use crate::lending::{Refused, Returning, State};
use crate::memory_object::{self, MemoryObject};
use crate::process::Process;

/// What the console found to draw on, as memory that can be lent or why it cannot be.
static DISPLAY: SetOnce<Result<DisplayMemory, NoDisplay>> = SetOnce::new();
/// The loan that may be mapped, or 0.
static OPEN: AtomicU64 = AtomicU64::new(0);
/// The loans made so far: each one's number is this count with it.
static LOANS: AtomicU64 = AtomicU64::new(0);
/// Who the display is lent to.
static HOLDER: SpinLock<Option<Holder>> = SpinLock::new(None);
/// Who it was lent to last, until the console has the screen again. Empty also during a [`step`] on
/// another processor, which puts it back.
static BACK: SpinLock<Option<Back>> = SpinLock::new(None);
/// The loan that is on its way back and that a step can take further: what the reaper reads.
static RETURNING: Returning = Returning::new();
/// The display's boot proof failed ([`withhold`]). `SeqCst` with [`OPEN`], as a lender opens its loan and
/// then reads this, and [`withhold`] writes this and then looks for a loan to close.
static WITHHELD: AtomicBool = AtomicBool::new(false);

/// The process that has the display. Its address space is held besides it, so that a mapping of the
/// display can be taken out of it also once the process has ended.
struct Holder {
    loan: Loan,
    process: ObjectRef<Process>,
    space: ObjectRef<UserSpace>,
}

/// A loan that is over, on its way back to the console.
struct Back {
    holder: Holder,
    /// What the holder did or was told.
    did: &'static str,
    /// How far the display is out of its space.
    taking: Taking,
    /// No processor can reach it any more: the console can have it.
    gone: bool,
}

/// What one step of the way back came to.
enum Step {
    /// There is more to do, at once.
    More,
    /// Another flow is making the step, which ends whatever the holder does.
    Busy,
    /// Nothing was done: another flow is at something it needs, or a processor has not answered.
    NotNow,
    /// That processor has just not answered: nobody has the screen from here on.
    Stranded { process: u64, cpu: usize },
    /// Nobody will have the screen in this boot: the page tables of that process are not what the records
    /// say.
    Never { process: u64 },
    /// The console has the screen, with the line that says so handed over.
    Done(Queued),
}

/// The line that says the console has the screen again, still to be sent, and the screen to be drawn.
#[must_use = "the line and the new screen are drawn by `show`"]
pub(crate) struct Shown(Option<Queued>);

impl Shown {
    /// Sends the line, and draws the screen. It takes as long as a start of the screen does, so whoever
    /// has something to say that another waits for says it first.
    pub(crate) fn show(self) {
        if let Some(line) = self.0 {
            crate::sched::here_console().finish(line);
        }
    }
}

/// 32-bit words cleared at a time, between two chances to take an interrupt: what the console writes
/// in one section.
const PIECE: usize = 256;

/// One loan of the display. Its number is never used again in a boot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Loan(u64);

impl Loan {
    /// Whether it may be mapped: it was made and has not been taken back.
    pub(crate) fn is_open(self) -> bool {
        OPEN.load(Ordering::Acquire) == self.0
    }

    /// Closes it. Of any number of callers at once, one succeeds, and that one gives the screen
    /// back to the console.
    fn close(self) -> bool {
        OPEN.compare_exchange(self.0, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }
}

/// Why the display was not lent. Nothing is left changed, but for [`NotLent::Drawing`], as it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotLent {
    /// The console has no screen: no framebuffer, or not one it can use.
    NoScreen,
    /// The framebuffer is not one that can be lent (ADR-0021 G1 (d), G3).
    NotSupported(NoDisplay),
    /// Another process holds it or may still reach it, or the console keeps it.
    Refused(Refused),
    /// The console was still drawing after [`PATIENCE_SECONDS`]. It goes on where it was; what was
    /// printed meanwhile, and what the screen had not shown by then, can be on the UART alone.
    Drawing,
    /// The process has no room for the handle, or the kernel no memory for the object.
    Failed(Error),
    /// The secure attention key ended the process's loan in this boot, or its mark has not yet
    /// moved (ADR-0022 I4).
    Escaped,
}

impl fmt::Display for NotLent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoScreen => f.write_str("not supported: the console has no screen"),
            Self::NotSupported(why) => write!(f, "not supported: {why:?}"),
            Self::Refused(Refused::Out) => f.write_str("refused: it is lent already"),
            Self::Refused(Refused::Kept) => f.write_str("refused: the console keeps it"),
            Self::Refused(Refused::Stranded) => {
                f.write_str("refused: a processor may still reach it")
            }
            Self::Refused(Refused::NoScreen) => f.write_str("refused: the console gave it up"),
            Self::Drawing => f.write_str("refused: the console was still drawing"),
            Self::Failed(e) => write!(f, "failed: {e:?}"),
            Self::Escaped => f.write_str("refused: the secure attention key ended its loan"),
        }
    }
}

/// How long a lender waits for the console to stop drawing: as long as a shootdown waits for a
/// processor. A section is tens of microseconds, so only a processor that stopped inside one is
/// ever this late.
const PATIENCE_SECONDS: u64 = 1;

/// The console has found that it can use the loader's framebuffer, and the kernel takes what of it can
/// be lent. Called once, by the boot processor.
pub(crate) fn found() {
    let _ = DISPLAY.set(intuence_frame::display::take());
}

/// The display's memory, if there is one to lend.
pub(crate) fn memory() -> Result<&'static DisplayMemory, NotLent> {
    match DISPLAY.get() {
        None => Err(NotLent::NoScreen),
        Some(Err(why)) => Err(NotLent::NotSupported(*why)),
        Some(Ok(memory)) => Ok(memory),
    }
}

/// Lends the display to `process`: a handle in its table, with the `map` right alone (ADR-0021 G1
/// (c)). In this order, so that the holder reads nothing anyone left behind (G1 (a)) and nobody else
/// draws: the screen leaves the console; the console's last section ends; every byte is cleared; the
/// loan opens; the handle is made. `out` is the caller's console, which says how it may wait.
///
/// # Errors
///
/// [`NotLent`].
pub(crate) fn lend_display(process: &ObjectRef<Process>, out: &Console) -> Result<Handle, NotLent> {
    let memory = memory()?;
    // Neither lender lends a process the secure attention key escaped from (ADR-0022 I4).
    if !crate::kbd::may_lend(process) {
        return Err(NotLent::Escaped);
    }
    retry();
    // A process that has ended has none.
    let space = process
        .memory()
        .ok_or(NotLent::Failed(Error::InvalidArgs))?;
    let loan = Loan(LOANS.fetch_add(1, Ordering::AcqRel) + 1);
    // Before anything changes: what can fail for want of memory.
    let object = ObjectRef::try_new(MemoryObject::display(memory, loan))
        .map_err(|_| NotLent::Failed(Error::NoMemory))?;
    LENDING.lend().map_err(NotLent::Refused)?;
    if !out.leave_screen(crate::time::tsc_hz().saturating_mul(PATIENCE_SECONDS)) {
        LENDING.give_up();
        return Err(NotLent::Drawing);
    }
    // The fence rule (ADR-0021 Amendment 1): the whole clear reaches the screen before the holder
    // is given the mapping, so it reads nothing anyone left behind. One fence for the clear, not
    // one a piece (W3), when the closure returns, on the processor whose write-combining buffers
    // hold it: the drawing borrows the pin, so the lender stays on its processor from the clear's
    // first word to the fence, though it may be switched out between pieces.
    let mut here = crate::sched::pin();
    memory.drawing_while(&mut here, |drawing| {
        for first in (0..memory.words()).step_by(PIECE) {
            drawing.clear(first, PIECE);
            out.pause();
        }
    });
    drop(here);
    if !LENDING.lent() {
        // A report that ends the kernel took the screen: this processor is being stopped.
        return Err(NotLent::Refused(Refused::Kept));
    }
    let holder = Holder {
        loan,
        process: process.clone(),
        space,
    };
    without_interrupts(|| *HOLDER.lock() = Some(holder));
    OPEN.store(loan.0, Ordering::SeqCst);
    if WITHHELD.load(Ordering::SeqCst) {
        // Since this hand-over began, when there was no loan yet to take back.
        if let Some(back) = take_back(loan, "was to have it, and it is lent to nobody now") {
            back.show();
        }
        return Err(NotLent::Refused(Refused::Kept));
    }
    // A process that has ended, or is ending, takes no handle: its table was closed. If it takes
    // this one, its table was open after the loan was, so its end finds the loan ([`ended`]).
    process
        .grant(Object::Memory(object), DISPLAY_RIGHTS.bits())
        .map_err(|e| {
            if let Some(back) = take_back(loan, "could not be given the handle") {
                back.show();
            }
            NotLent::Failed(e)
        })
}

/// The process closed a handle to `object`: if that was its display handle, the screen goes back.
pub(crate) fn closed(loan: Loan) {
    if let Some(back) = take_back(loan, "closed its handle") {
        back.show();
    }
}

/// Process `id` has ended, its last thread reaped: if it held the display, the screen goes back.
/// Called before `TERMINATED` is raised, so whoever sees that sees that this process no longer has it:
/// the screen is the console's again, or it is on its way there and needs nothing of this process. What
/// is returned is shown after that.
pub(crate) fn ended(id: u64) -> Shown {
    let held = if OPEN.load(Ordering::Acquire) == 0 {
        None
    } else {
        held().filter(|&(_, holder)| holder == id)
    };
    held.and_then(|(loan, _)| take_back(loan, "ended"))
        .unwrap_or(Shown(None))
}

/// The kernel takes the display back from whoever holds it: the holder goes on, and its next touch
/// of the screen faults. `false` if nobody held it: one that a lender is still handing over is held
/// by nobody yet.
pub(crate) fn recall() -> bool {
    held()
        .and_then(|(loan, _)| take_back(loan, "was told to give it back"))
        .map(Shown::show)
        .is_some()
}

/// The process that holds the display's open loan, if one is open: the only process the keyboard
/// may be lent to (ADR-0022 KB2).
pub(crate) fn open_holder() -> Option<u64> {
    held()
        .filter(|&(loan, _)| loan.is_open())
        .map(|(_, holder)| holder)
}

/// The secure attention key ended process `id`'s keyboard loan (ADR-0022 I4): the display goes
/// back too, if that process holds it.
pub(crate) fn escaped(id: u64) {
    if let Some(back) = held()
        .filter(|&(_, holder)| holder == id)
        .and_then(|(loan, _)| take_back(loan, "was escaped from with the secure attention key"))
    {
        back.show();
    }
}

/// The loan that is open, if one is, and its holder.
fn held() -> Option<(Loan, u64)> {
    without_interrupts(|| HOLDER.lock().as_ref().map(|h| (h.loan, h.process.id())))
}

/// Takes the display back from `loan`'s holder, who `did` something. When it returns, the console has the
/// screen, or the kernel has said what that waits for and goes on with it where it reaps ([`retry`]).
/// `None` if it is not out on this loan, or another caller took it back.
fn take_back(loan: Loan, did: &'static str) -> Option<Shown> {
    let process = without_interrupts(|| {
        if !loan.close() {
            return None;
        }
        // The keys follow the display, in this same section, before its way back (ADR-0022 KB1).
        crate::kbd::display_closed();
        // Only this caller comes here for this loan, and no other is made before the console has the
        // screen. The step is refused only once a report that ends the kernel has the screen.
        let _ = LENDING.take_back();
        let holder = HOLDER.lock().take()?;
        let process = holder.process.id();
        *BACK.lock() = Some(Back {
            holder,
            did,
            taking: Taking::default(),
            gone: false,
        });
        RETURNING.begin(loan.0);
        Some(process)
    })?;
    let patience = crate::time::tsc_hz().saturating_mul(PATIENCE_SECONDS);
    // When this flow first found the space being changed since it last got a step done.
    let mut changing_since = None;
    // Another flow may make the last step, or any other.
    while RETURNING.is(loan.0) {
        match step() {
            Step::More => changing_since = None,
            Step::Done(line) => return Some(Shown(Some(line))),
            Step::Stranded { cpu, .. } => {
                say(format_args!(
                    "process {process} {did}, but CPU {cpu} did not answer and may still reach the screen: nobody has it until none can"
                ));
                break;
            }
            Step::Never { .. } => {
                say(format_args!(
                    "process {process} {did}, but its page tables are not what the kernel's records say: nobody has the screen in this boot"
                ));
                break;
            }
            // That step can take as long as a processor that does not answer is waited for, and whoever
            // makes it says so then. So no wait ends here. The clock below is not started again either:
            // where many processors idle, their steps come so often that it would never run out.
            Step::Busy => crate::sched::let_others_run(),
            // Another flow strands it, and says so.
            Step::NotNow if LENDING.state() == State::Stranded => break,
            // This flow has waited long enough for a change of the space that does not end. It looks again
            // and again, and does not see every moment: it can have been switched out between two looks,
            // and the space been free meanwhile.
            Step::NotNow => {
                let now = crate::cpu::rdtsc();
                if now.wrapping_sub(*changing_since.get_or_insert(now)) < patience {
                    crate::sched::let_others_run();
                    continue;
                }
                if LENDING.strand() {
                    say(format_args!(
                        "process {process} {did}, but a change of its address space does not end: nobody has the screen until it has"
                    ));
                }
                break;
            }
        }
    }
    Some(Shown(None))
}

/// One step of the way back, if there is one to make and no other flow is making it. It is one section
/// with interrupts off, after which the loan is in [`BACK`] again or the console has the screen. So the
/// flow that made it can be switched out, and another makes the next.
fn step() -> Step {
    let (step, over) = without_interrupts(|| {
        let Some(mut back) = BACK.lock().take() else {
            return (Step::Busy, None);
        };
        let step = back.step();
        match step {
            // The console has the screen, so by now it can be lent again, and that loan be in `BACK`.
            Step::Done(_) => {
                RETURNING.end(back.holder.loan.0);
                return (step, Some(back));
            }
            // Nothing more can be done for it, and its space is kept: nobody knows what its tables give.
            Step::Never { .. } => RETURNING.end(back.holder.loan.0),
            _ => {}
        }
        *BACK.lock() = Some(back);
        (step, None)
    });
    // The last references to the holder and its space may be among what is dropped here.
    drop(over);
    step
}

impl Back {
    /// As [`step`], with this loan taken out of [`BACK`].
    fn step(&mut self) -> Step {
        let process = self.holder.process.id();
        if !self.gone {
            // There is one: it was lent.
            let Ok(memory) = memory() else {
                return Step::NotNow;
            };
            match self.holder.space.take_display(memory, &mut self.taking) {
                Taken::Some => return Step::More,
                Taken::Gone => {
                    memory_object::forget(&self.holder.process, self.holder.loan);
                    self.gone = true;
                }
                Taken::NotNow => {
                    return match self.taking.waits_for() {
                        Some(cpu) if LENDING.strand() => Step::Stranded { process, cpu },
                        _ => Step::NotNow,
                    };
                }
                Taken::Broken => {
                    let _ = LENDING.strand();
                    return Step::Never { process };
                }
            }
        }
        let kept = WITHHELD.load(Ordering::SeqCst);
        let mut out = crate::sched::here_console();
        let line = if LENDING.state() == State::Stranded {
            out.take_screen(
                kept,
                format_args!(
                    "{LINE}no processor can reach it through process {process}'s space any more; {SCREEN_AGAIN}"
                ),
            )
        } else {
            let did = self.did;
            out.take_screen(
                kept,
                format_args!("{LINE}process {process} {did}; {SCREEN_AGAIN}"),
            )
        };
        // A UART's queue had no room for the line, and has sent some of what it holds.
        line.map_or(Step::More, Step::Done)
    }
}

/// How the line ends that begins a screen of the console's: xtask compares the screen from there.
const SCREEN_AGAIN: &str = "the console has the screen again";

/// How every line of this module's begins.
const LINE: &str = "intuence-kernel: display: ";

/// A line that is on the screen only if the console has it.
fn say(line: fmt::Arguments<'_>) {
    use fmt::Write as _;
    let _ = writeln!(crate::sched::here_console(), "{LINE}{line}");
}

/// Goes on with the way back of a loan that is over, if there is one, as far as it goes at this moment.
/// Called wherever threads are reaped, which every processor's idle flow does, so it costs one read while
/// there is none. While there is, each such place takes [`BACK`]'s lock and looks, and asks a processor
/// that did not answer only once it has answered something since, or has left the space
/// (`UserSpace::take_display`). Whoever finds that pays for the one shootdown, which can stall in its turn,
/// and for the start of the console's screen.
pub(crate) fn retry() {
    while RETURNING.any() {
        match step() {
            Step::More => {}
            Step::Done(line) => Shown(Some(line)).show(),
            Step::Busy | Step::NotNow => return,
            // Its line is the caller's that took the loan back, unless that one is switched out.
            Step::Stranded { process, cpu } => {
                return say(format_args!(
                    "process {process}'s space: CPU {cpu} did not answer and may still reach the screen: nobody has it until none can"
                ));
            }
            Step::Never { process } => {
                return say(format_args!(
                    "process {process}'s page tables are not what the kernel's records say: nobody has the screen in this boot"
                ));
            }
        }
    }
}

/// The loans there have been: as long as that does not change, nobody but the console had the screen.
#[cfg(intuence_alpha)]
pub(crate) fn loans() -> u64 {
    LOANS.load(Ordering::Acquire)
}

/// Whether a loan is over and the display is still on its way back ([`retry`]): for as long as a processor does
/// not answer, that is so.
#[cfg(intuence_alpha)]
pub(crate) fn returning() -> bool {
    RETURNING.any()
}

/// Whether the display is lent to nobody in this boot, since a proof of it failed.
pub(crate) fn withheld() -> bool {
    WITHHELD.load(Ordering::SeqCst)
}

/// A boot proof of the display failed: it is lent to nobody in this boot (ADR-0013 R2).
pub(crate) fn withhold() {
    // First, so that whoever is taking it back still, or asks again later, keeps it for the console.
    WITHHELD.store(true, Ordering::SeqCst);
    let _ = recall();
    let _ = LENDING.keep();
}
