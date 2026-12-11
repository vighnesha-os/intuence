//! The messages example: two programs talk to each other over a channel.
//!
//! This file is one program, started twice. Each start makes a **process**, with memory of its
//! own. The first argument says which part a process plays:
//!
//! - **A** sends three messages, one at a time, and checks each answer.
//! - **B** sends each message back in capital letters.
//!
//! Neither can look into the other's memory. The kernel carries each message from one to the
//! other. A **channel** is what it keeps for that: it has two ends, and what is written at one
//! end is read at the other, in the same order.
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
//!   well, and 1 if not. The kernel then takes back everything the process held, and closes its
//!   end of the channel. That is how B learns that A has finished.
#![no_std]
#![no_main]
#![deny(unsafe_code)]

mod talk;

use intuence_abi::start::role;
use intuence_kernel_client::vidl_rt::Handle;
use intuence_rt::Start;

use talk::{Received, receive, say, send};

intuence_rt::main!(main);

const WORKED: u64 = 0;
const FAILED: u64 = 1;

/// What A sends.
const MESSAGES: [&str; 3] = ["hello", "who is there", "goodbye"];

/// Room for one message.
const ROOM: usize = 32;

fn main(start: &Start) -> u64 {
    let Some(entry) = start.record.find(role::BOOTSTRAP) else {
        return FAILED;
    };
    let channel = Handle::from_abi(entry.handle);
    match start.record.args.iter().next() {
        Some(b"A") => asker(channel),
        Some(b"B") => answerer(channel),
        _ => FAILED,
    }
}

/// A: sends each message, and checks what comes back.
fn asker(channel: Handle) -> u64 {
    let mut right = 0;
    for message in MESSAGES {
        say!("A: I send \"{message}\".");
        if !send(channel, message.as_bytes()) {
            return failed("A could not send a message.");
        }
        let mut buffer = [0; ROOM];
        let Received::Message(answer) = receive(channel, &mut buffer) else {
            return failed("No answer came back to A.");
        };
        say!("A: I got \"{}\".", readable(answer));
        let expected = message.bytes().map(|letter| letter.to_ascii_uppercase());
        if !answer.iter().copied().eq(expected) {
            return failed("An answer was not the message in capital letters.");
        }
        right += 1;
    }
    say!("result: works. {right} messages went out, and {right} right answers came back.");
    WORKED
}

/// B: sends back each message it gets in capital letters, until A has ended.
fn answerer(channel: Handle) -> u64 {
    loop {
        let mut buffer = [0; ROOM];
        let length = match receive(channel, &mut buffer) {
            Received::Message(message) => {
                say!("B: I got \"{}\". I answer in capitals.", readable(message));
                message.len()
            }
            // A has ended, so there is nothing left to answer.
            Received::Closed => return WORKED,
            Received::Nothing => return FAILED,
        };
        let answer = &mut buffer[..length];
        answer.make_ascii_uppercase();
        if !send(channel, answer) {
            return FAILED;
        }
    }
}

/// `bytes` as text to print. What comes from another program is never trusted to be text.
fn readable(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).unwrap_or("(not text)")
}

/// Says in one line what went wrong. A says it for both, as A knows what to expect.
fn failed(why: &str) -> u64 {
    say!("result: does not work. {why}");
    FAILED
}
