//! How this example prints a line, and how it sends and receives a message.

use core::fmt::{self, Write};

use intuence_kernel_client::system_kernel::Signals;
use intuence_kernel_client::system_kernel::kernel::client;
use intuence_kernel_client::system_kernel::kernel::server::ChannelReadError;
use intuence_kernel_client::vidl_rt::{CallError, Handle};

/// How long a program waits for the other one: 5 seconds, in nanoseconds. A message that never
/// comes is then reported, and nothing waits for ever.
const PATIENCE: u64 = 5_000_000_000;

/// The longest line the kernel takes from a program.
const LONGEST: usize = intuence_kernel_client::system_kernel::DEBUG_WRITE_MAX as usize;

/// Prints one line, as `println!` does elsewhere.
macro_rules! say {
    ($($text:tt)*) => { $crate::talk::print(format_args!($($text)*)) };
}
pub(crate) use say;

/// One line on its way to the kernel.
struct Line {
    bytes: [u8; LONGEST],
    length: usize,
}

impl Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.length + text.len();
        let room = self.bytes.get_mut(self.length..end).ok_or(fmt::Error)?;
        room.copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}

/// Writes `text` as one line on the kernel's console.
///
/// `debug_write` is for development: a program that is not started with that permission is
/// refused. There is no console for programs yet.
pub(crate) fn print(text: fmt::Arguments<'_>) {
    let mut line = Line {
        bytes: [0; LONGEST],
        length: 0,
    };
    // Each line starts with the example's name. A line that is too long stays as it is so far.
    let _ = write!(line, "isolation: {text}");
    let _ = client::debug_write(line.bytes.get(..line.length).unwrap_or(&[]));
}

/// Sends `bytes` to the other program, as one message. Whether it was sent.
pub(crate) fn send(channel: Handle, bytes: &[u8]) -> bool {
    // A message may carry handles too. These carry none.
    client::channel_write(channel, bytes, &[]).is_ok()
}

/// What came from the other program.
pub(crate) enum Received<'a> {
    /// A message: its bytes.
    Message(&'a [u8]),
    /// No message is left, and the other end is closed: the other program has ended.
    Closed,
    /// Nothing came in time, or the message could not be read.
    Nothing,
}

/// Waits for the next message, and reads it into `buffer`.
pub(crate) fn receive(channel: Handle, buffer: &mut [u8]) -> Received<'_> {
    let Ok(now) = client::clock_read() else {
        return Received::Nothing;
    };
    // The kernel puts this program to sleep until one of the two is true, or the time is up.
    let either = Signals::READABLE.union(Signals::PEER_CLOSED);
    if client::wait_one(channel, either, now.saturating_add(PATIENCE)).is_err() {
        return Received::Nothing;
    }
    match client::channel_read(channel, buffer, &mut []) {
        Ok(message) => buffer
            .get(..message.bytes)
            .map_or(Received::Nothing, Received::Message),
        Err(CallError::Method(refused)) if refused.error == ChannelReadError::PeerClosed => {
            Received::Closed
        }
        Err(_) => Received::Nothing,
    }
}
