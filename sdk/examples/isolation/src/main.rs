//! The isolation example: one program tries to change another program's memory, and cannot.
//!
//! This file is one program, started twice. Each start makes a **process**, with memory of its
//! own. The first argument says which part a process plays:
//!
//! - **A** keeps the number 42 in its memory, and tells B its address.
//! - **B** breaks the rule: it tries to write over A's number at that address.
//!
//! Each process has a memory of its own, and an address means something only in the process it
//! belongs to. B is the same program, so it has a number too, but somewhere else: the kernel puts
//! each program at a random place. At the address A tells it, B has nothing. (The code that starts
//! the two makes sure of that before it starts A, so before B is told any address.) So the
//! processor stops B's write, and the kernel ends B. A goes on, and its number is still 42.
//!
//! # How a program starts and ends here
//!
//! - **Who starts it.** For now the kernel carries this program and starts it at each boot
//!   (`framekernel/src/examples_proof.rs`). It makes the two processes and one channel, and gives
//!   each process one end of the channel.
//! - **The start record.** Every process finds one in its memory, read-only. It holds the
//!   program's arguments and its first handles. A **handle** is a number that stands for
//!   something the kernel keeps, and a process can use only what it has a handle for. The handle
//!   for our end of the channel has the role `BOOTSTRAP`.
//! - **The first instructions.** `intuence_rt`, the runtime, reads the start record and calls
//!   [`main`]. There is no C library and no other system's library underneath.
//! - **The end.** When `main` returns, its value is the program's exit code: here 0 if all went
//!   well, and 1 if not. The kernel then takes back everything the process held.
#![no_std]
#![no_main]
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod memory;
mod talk;

use core::sync::atomic::AtomicU64;

use intuence_abi::start::role;
use intuence_kernel_client::vidl_rt::Handle;
use intuence_rt::Start;

use talk::{Received, receive, say, send};

intuence_rt::main!(main);

const WORKED: u64 = 0;
const FAILED: u64 = 1;

/// A's number. It is in writable memory, so A itself could change it. B has a copy of its own in
/// its own memory, because B is the same program, and never uses it.
static NUMBER: AtomicU64 = AtomicU64::new(42);

/// What B sends A just before it breaks the rule.
const TRYING: &[u8] = b"I am trying now";
/// What B would send A if nothing had stopped it.
const DONE: &[u8] = b"I did it";

fn main(start: &Start) -> u64 {
    let Some(entry) = start.record.find(role::BOOTSTRAP) else {
        return FAILED;
    };
    let channel = Handle::from_abi(entry.handle);
    match start.record.args.iter().next() {
        Some(b"A") => keeper(channel),
        Some(b"B") => intruder(channel),
        _ => FAILED,
    }
}

/// A: keeps the number, and looks at it again after B has tried to change it.
fn keeper(channel: Handle) -> u64 {
    let before = memory::read(&NUMBER);
    say!("A: I keep the number {before} in my memory, and I tell B where.");
    if !send(channel, &memory::address_of(&NUMBER).to_le_bytes()) {
        return failed("A could not send B the address.");
    }

    let mut message = [0; 32];
    match receive(channel, &mut message) {
        Received::Message(text) if text == TRYING => {}
        _ => return failed("B did not say that it would try."),
    }
    // If B is still there after its write, it says so. If the kernel ended it, B's end of the
    // channel is closed, and that is what A is told.
    match receive(channel, &mut message) {
        Received::Closed => {}
        Received::Message(_) => return failed("B wrote there and went on."),
        Received::Nothing => return failed("B was not ended, and said nothing."),
    }

    let after = memory::read(&NUMBER);
    if after != before {
        return failed("B was ended, but A's number has changed.");
    }
    say!("A: B was ended before it could go on. My number is still {after}.");
    say!("result: works. B could not change A's number, and A went on.");
    WORKED
}

/// B: tries to write over A's number.
fn intruder(channel: Handle) -> u64 {
    let mut message = [0; 32];
    let Received::Message(bytes) = receive(channel, &mut message) else {
        return FAILED;
    };
    let Ok(address) = <[u8; 8]>::try_from(bytes) else {
        return FAILED;
    };
    say!("B: I will now try to write over A's number.");
    if !send(channel, TRYING) {
        return FAILED;
    }

    // The rule is broken here. The kernel ends B at this line.
    memory::write_at(u64::from_le_bytes(address), 13);

    // Nothing below runs, unless the rule was not kept.
    say!("B: I wrote there, and nothing stopped me.");
    let _ = send(channel, DONE);
    FAILED
}

/// Says in one line what went wrong. A says it for both, as A is the one that goes on.
fn failed(why: &str) -> u64 {
    say!("result: does not work. {why}");
    FAILED
}
