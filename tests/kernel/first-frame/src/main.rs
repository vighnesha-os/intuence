//! The first frame a program draws on the screen (ADR-0021 G2 and G4; TASKS item 240): a boot proof that
//! the kernel carries in its image, lends the display and judges (`framekernel/src/frame_proof.rs`).
//!
//! It reaches the screen as every program will: through `system.core` alone, with a handle its launcher gave
//! it before its first instruction, which it finds in its start record under the role DISPLAY (owner item
//! 454). It:
//!
//! 1. reports, with `debug_report`, each entry of its start record;
//! 2. looks for the display, and ends with [`NO_DISPLAY`] if it was not lent it;
//! 3. asks what the screen is (`display_info`), and ends with [`UNKNOWN_SCREEN`] if it is not one it can draw
//!    on: a program never guesses at a format it does not know (ADR-0021 G3);
//! 4. draws the frame into a memory object of its own. Blending reads what it draws on, and the display's
//!    memory is not cached (write-combining: ADR-0021 Amendment 1), so reading it is slow. Nobody sees a frame that is half drawn, either;
//! 5. maps the display, and copies the frame to it line by line, in the display's order of the colours;
//! 6. says on BOOTSTRAP how long each took, and waits until its launcher answers;
//! 7. ends with [`DRAWN`]. It unmaps nothing: the kernel takes the display back from a process that ends.
//!
//! What it reports and says, and its exit codes, are a contract with the proof, which keeps its own copy of
//! every constant below.
#![no_std]
#![no_main]
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod mapped;

use intuence_abi::start::role;
use intuence_kernel_client::system_kernel::kernel::client;
use intuence_kernel_client::system_kernel::types::{DisplayInfo, PixelFormat, Signals};
use intuence_kernel_client::vidl_rt::Handle;
use intuence_rendering::{Surface, first_frame};
use intuence_rt::Start;

use crate::mapped::{Screen, canvas};

intuence_rt::main!(main);

/// It drew the frame, said so and was answered.
const DRAWN: u64 = 0x4452_4157;
/// It was not lent the display.
const NO_DISPLAY: u64 = 0x4E4F_4E45;
/// The screen is not one it can draw on.
const UNKNOWN_SCREEN: u64 = 0x464F_524D;
/// Its start record has no entry for its own process, or none for its launcher.
const NO_RECORD: u64 = 0x4D49_5353;
/// A call it needs failed: its low bits say which ([`Step`]).
const FAILED: u64 = 0x4641_0000;

/// What it was doing when a call failed.
#[derive(Clone, Copy)]
pub(crate) enum Step {
    Info = 1,
    Create = 2,
    MapOwn = 3,
    MapDisplay = 4,
    Clock = 5,
    Say = 6,
    Wait = 7,
}

/// Bytes of a pixel.
const PIXEL: u32 = 4;

fn main(start: &Start) -> u64 {
    for entry in start.record.entries() {
        report(u64::from(entry.role) << 32 | u64::from(entry.object_type));
        report(u64::from(entry.rights) | u64::from(entry.handle != 0) << 32);
    }
    let found = |role| {
        start
            .record
            .find(role)
            .map(|entry| Handle::from_abi(entry.handle))
    };
    let Some(display) = found(role::DISPLAY) else {
        return NO_DISPLAY;
    };
    let (Some(own), Some(launcher)) = (found(role::SELF_PROCESS), found(role::BOOTSTRAP)) else {
        return NO_RECORD;
    };
    match draw(display, own, launcher) {
        Ok(()) => DRAWN,
        Err(code) => code,
    }
}

/// Reports one value. A program the kernel launched as a boot proof may (its limits allow the developer
/// calls); a failure is ignored, since the proof then finds a value missing.
fn report(value: u64) {
    let _ = client::debug_report(value);
}

/// A screen this program can draw on.
struct Known {
    /// Pixels in a line.
    width: i32,
    /// Lines.
    height: i32,
    /// 32-bit words from the start of one line to the start of the next.
    line: usize,
    /// Whether red lies where the frame's own pixels have blue.
    swapped: bool,
    /// Bytes to map.
    length: u64,
}

/// What `info` says, if it is a screen this program knows how to draw on.
fn known(info: &DisplayInfo) -> Option<Known> {
    let (width, height) = (info.width?, info.height?);
    let (stride, length) = (info.stride?, info.length?);
    let swapped = match info.format? {
        PixelFormat::Bgrx => false,
        PixelFormat::Rgbx => true,
        _ => return None,
    };
    let whole_words = stride.is_multiple_of(PIXEL) && stride / PIXEL >= width;
    let all_there = u64::from(stride) * u64::from(height) <= length;
    (whole_words && all_there).then_some(Known {
        width: i32::try_from(width).ok()?,
        height: i32::try_from(height).ok()?,
        line: usize::try_from(stride / PIXEL).ok()?,
        swapped,
        length,
    })
}

/// Draws the frame, says so to `launcher` and waits for its answer. The exit code of whatever went wrong.
fn draw(display: Handle, own: Handle, launcher: Handle) -> Result<(), u64> {
    let failed = |step: Step| FAILED | step as u64;
    let clock = || client::clock_read().map_err(|_| failed(Step::Clock));
    let info = client::display_info(display).map_err(|_| failed(Step::Info))?;
    let screen = known(&info).ok_or(UNKNOWN_SCREEN)?;
    let width = usize::try_from(screen.width).map_err(|_| UNKNOWN_SCREEN)?;
    let lines = usize::try_from(screen.height).map_err(|_| UNKNOWN_SCREEN)?;

    // The frame, in memory of this program's own.
    let frame = canvas(own, width * lines).map_err(failed)?;
    let began = clock()?;
    let mut surface =
        Surface::new(frame, screen.width, screen.height, screen.width).ok_or(UNKNOWN_SCREEN)?;
    first_frame(&mut surface);
    let drawn = clock()?.saturating_sub(began);

    // The screen.
    let mut shown = Screen::map(own, display, screen.length).map_err(failed)?;
    let began = clock()?;
    for (line, y) in frame.chunks_exact(width).zip(0..) {
        shown.write(y * screen.line, line, screen.swapped);
    }
    shown.fence();
    let copied = clock()?.saturating_sub(began);

    let said = u128::from(drawn) | u128::from(copied) << 64;
    client::channel_write(launcher, &said.to_le_bytes(), &[]).map_err(|_| failed(Step::Say))?;
    // Its answer, or that it is gone: either way there is nothing more to do.
    let answered = Signals::READABLE.union(Signals::PEER_CLOSED);
    client::wait_one(launcher, answered, u64::MAX).map_err(|_| failed(Step::Wait))?;
    Ok(())
}
