//! R&D item 5, an experiment never merged: a synchronous call composed in the kernel, its switch
//! named as a hand-off and counted.
//!
//! Two private call numbers, outside `system.kernel.iface`'s set, which no generated decoder,
//! `system.core` stub or interface knows ([`intuence_frame::proof_programs::HANDOFF_CALL`] and
//! [`HANDOFF_REPLY`]). Both do the same in this prototype, and the names say which side makes
//! them: write a message (for the reply's first call, none), wait for the next one on the same
//! end, and read it, in one system call where ADR-0005 P8's composed call makes three.
//!
//! - **Who may make them:** only the two processes the hand-off proof enables ([`enable`]), one
//!   of the kernel's own proof processes each. Any other process that reaches here gets
//!   `NOT_SUPPORTED`, as for a number no method has; a process pinned per call never reaches here,
//!   because the pin stops a number no stub has before any dispatcher sees it (ADR-0005
//!   Amendment 8, G1).
//! - **The write** is `ipc::channel_write`'s, with its checks, its charge and the writer's
//!   identity (CL6), carrying no handles; it wakes the peer through the end's wait queue as any
//!   write does (`sched::wake`, unchanged).
//! - **The wait** is on the end's own wait queue, as `wait_one`'s is, with no deadline. Its first
//!   block names the peer thread (`sched::hand_off`): the run queue's own pick still decides what
//!   runs (ADR-0020 S12), the switch is charged as any voluntary one (S14), and the upcall counts
//!   whether the pick chose the peer. Later blocks, if a wake-up comes that is not the reply, are
//!   ordinary ones.
//! - **The read** is `ipc::channel_read`'s, into the caller's buffer, with no room for handles;
//!   the byte count goes to a `u32` the caller names.
//!
//! Arguments: the channel end, the message's address and length (address 0: no message, for
//! [`HANDOFF_REPLY`] only), the receive buffer's address and capacity, and where the count goes.
//! Every out pointer is checked before anything is written, so a bad one loses no message of the
//! caller's peer.
#![forbid(unsafe_code)]

use core::cell::Cell;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use intuence_abi::limits::MAX_MESSAGE_BYTES;
use intuence_abi::{Error, OK, ObjectType, rights};
use intuence_frame::proof_programs::{HANDOFF_CALL, HANDOFF_REPLY};
use intuence_frame::sync::wait::Scheduler;

use super::{UserAccess, checked, copy_in, copy_out, zeroed};
use crate::handles::Need;
use crate::ipc;
use crate::process::UserContext;
use crate::sched::{self, ThreadRef};
use crate::wait::KernelThreads;

/// The two processes that may make the calls, by process ID (0: none), the caller of
/// [`HANDOFF_CALL`] first.
static ENABLED: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Each one's thread, once its first call has named it ([`ThreadRef::word`]).
static THREADS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Whether [`THREADS`]' entry is set.
static NAMED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

/// Enables the calls for the processes `pair` names by ID, the caller first, or for none. Called
/// by the hand-off proof before it starts either process, and after both have ended.
pub(crate) fn enable(pair: Option<[u64; 2]>) {
    let ids = pair.unwrap_or([0, 0]);
    for (i, id) in ids.into_iter().enumerate() {
        if let (Some(named), Some(enabled)) = (NAMED.get(i), ENABLED.get(i)) {
            named.store(false, Ordering::Release);
            enabled.store(id, Ordering::Release);
        }
    }
}

/// Which of the enabled pair the caller is, if it is one.
fn side_of(p: &UserContext) -> Option<usize> {
    let id = p.process.identity().process;
    if id == 0 {
        return None;
    }
    ENABLED
        .iter()
        .position(|enabled| enabled.load(Ordering::Acquire) == id)
}

/// The kernel's scheduler, as a wait queue sees it, but for its first block, which names the
/// peer ([`sched::hand_off`]).
struct HandOff {
    peer: Cell<Option<ThreadRef>>,
}

impl Scheduler for HandOff {
    type Thread = ThreadRef;

    fn current_thread(&self) -> Option<ThreadRef> {
        KernelThreads.current_thread()
    }

    fn without_interrupts<R>(&self, f: impl FnOnce() -> R) -> R {
        KernelThreads.without_interrupts(f)
    }

    fn block(&self) {
        match self.peer.take() {
            Some(peer) => sched::hand_off(peer),
            None => sched::block(),
        }
    }

    fn block_until(&self, deadline: u64) {
        KernelThreads.block_until(deadline);
    }

    fn yield_now(&self) {
        KernelThreads.yield_now();
    }

    fn wake(&self, thread: ThreadRef) {
        KernelThreads.wake(thread);
    }

    fn monotonic_nanos(&self) -> u64 {
        KernelThreads.monotonic_nanos()
    }
}

/// The peer of side `side`, once its first call has named it.
fn peer_of(side: usize) -> Option<ThreadRef> {
    let other = 1 - side;
    let named = NAMED.get(other)?.load(Ordering::Acquire);
    named
        .then(|| THREADS.get(other).map(|t| t.load(Ordering::Relaxed)))
        .flatten()
        .map(ThreadRef::from_word)
}

/// Names the caller's own thread, on its first call.
fn name_self(side: usize) {
    let (Some(named), Some(thread)) = (NAMED.get(side), THREADS.get(side)) else {
        return;
    };
    if named.load(Ordering::Relaxed) {
        return;
    }
    if let Some(me) = sched::current_thread() {
        thread.store(me.word(), Ordering::Relaxed);
        named.store(true, Ordering::Release);
    }
}

/// One of the two calls if `call` is one of their numbers: its status. `None` for any other
/// number, which goes to the generated dispatcher.
pub(super) fn intercept(p: &UserContext, call: u64, args: [u64; 6]) -> Option<i64> {
    if call != HANDOFF_CALL && call != HANDOFF_REPLY {
        return None;
    }
    let Some(side) = side_of(p) else {
        return Some(Error::NotSupported.raw());
    };
    Some(match exchange(p, side, call, args) {
        Ok(()) => OK,
        Err(e) => e.raw(),
    })
}

/// Write, wait and read, as the module says.
fn exchange(p: &UserContext, side: usize, call: u64, args: [u64; 6]) -> Result<(), Error> {
    let [end, send, send_len, recv, recv_cap, count] = args;
    let recv_cap = usize::try_from(recv_cap).map_err(|_| Error::InvalidArgs)?;
    let recv_cap = recv_cap.min(MAX_MESSAGE_BYTES);
    // Every out pointer before anything is consumed.
    checked(p, recv, recv_cap as u64, UserAccess::Write)?;
    checked(p, count, 4, UserAccess::Write)?;
    let channel = ObjectType::Channel as u32;
    if send != 0 {
        let send_len = usize::try_from(send_len)
            .ok()
            .filter(|&len| len <= MAX_MESSAGE_BYTES)
            .ok_or(Error::InvalidArgs)?;
        let mut payload = zeroed(send_len)?;
        copy_in(p, &mut payload, send)?;
        ipc::channel_write(
            &p.process.handles,
            &p.process.account,
            p.process.identity(),
            end,
            Need {
                rights: rights::WRITE,
                object: channel,
            },
            payload,
            &[],
            Need::NOTHING,
        )?;
    } else if call == HANDOFF_CALL {
        return Err(Error::InvalidArgs);
    }
    name_self(side);
    let hand_off = HandOff {
        peer: Cell::new(peer_of(side)),
    };
    let blocked = ipc::wait_readable_with(
        &p.process.handles,
        &p.process.waiting,
        end,
        Need {
            rights: rights::READ | rights::WAIT,
            object: channel,
        },
        &hand_off,
    )?;
    p.process.count_blocked(blocked);
    match ipc::channel_read(
        &p.process.handles,
        end,
        Need {
            rights: rights::READ,
            object: channel,
        },
        recv_cap,
        0,
    )? {
        ipc::Read::TooSmall { .. } => Err(Error::BufferTooSmall),
        ipc::Read::Message { bytes, .. } => {
            copy_out(p, recv, &bytes)?;
            copy_out(p, count, &(bytes.len() as u32).to_le_bytes())
        }
    }
}
