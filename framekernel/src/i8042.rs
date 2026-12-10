//! The i8042 PS/2 controller (CLAUDE.md §31 device discovery, §56 keyboards): controller
//! bring-up, and the keyboard's bytes for its interrupt. They are scan code set 1, which
//! `framekernel::ps2` decodes (ADR-0022; TASKS item 289, K3).
//!
//! The controller is reached through I/O ports 0x60 (data) and 0x64 (command/status).
//! After `ExitBootServices` the kernel owns it. Bring-up follows the usual sequence:
//! disable both ports, flush the output buffer, run the controller self-test (0xAA, which
//! answers 0x55), test the keyboard port (0xAB, which answers 0x00), then enable the
//! keyboard port. The configuration turns the first port's translation on, so the keyboard's
//! bytes reach the kernel as scan code set 1 whatever set the keyboard itself sends, and leaves
//! the first port's interrupt off (ADR-0022 I5; TASKS item 289, K1). Every wait on the status
//! register is bounded, so a missing or wedged controller cannot hang the kernel.
//!
//! Only the boot processor touches these ports, at CPL 0, and nothing else drives them, so
//! the port I/O is sound: bring-up runs on it, and the keyboard's interrupt is routed to it.
//! A controller that answered its tests is kept for the boot ([`CONTROLLER`]), since its ports
//! are claimed for good. [`enable_interrupt`] turns the first port's interrupt on once IRQ 1 is
//! routed, and the handler takes each byte with [`take_byte`].
//!
//! **Not used: the status register's other bits.** No published description of them was found
//! that the project may use (TASKS item 289, K3), so the second port stays disabled, as
//! bring-up leaves it, and a byte that arrives with the controller's parity or timeout error is
//! decoded like any other (ADR-0022's limits).
#![forbid(unsafe_code)]

use core::fmt::Write;

use intuence_frame::once::SetOnce;
use intuence_frame::port::PortRange;

use crate::console::Console;

const DATA: u16 = 0x60;
const COMMAND: u16 = 0x64;

/// Status register bits: output buffer full (data to read), input buffer full (do not
/// write yet).
const OUTPUT_FULL: u8 = 1 << 0;
const INPUT_FULL: u8 = 1 << 1;

/// Controller commands.
const READ_CONFIG: u8 = 0x20;
const WRITE_CONFIG: u8 = 0x60;
const DISABLE_PORT2: u8 = 0xA7;
const DISABLE_PORT1: u8 = 0xAD;
const ENABLE_PORT1: u8 = 0xAE;
const SELF_TEST: u8 = 0xAA;
const TEST_PORT1: u8 = 0xAB;

/// Config byte bits: port-1 interrupt, and the first-port scancode translation.
const CONFIG_PORT1_IRQ: u8 = 1 << 0;
const CONFIG_PORT1_TRANSLATE: u8 = 1 << 6;

/// Polls before a wait gives up (each poll is one status read).
const POLL_LIMIT: u32 = 1_000_000;

/// The controller's ports, owned by the kernel after `ExitBootServices`: the data port and
/// the status/command port.
struct Controller {
    data: PortRange,
    status_command: PortRange,
}

/// The controller, once it answered its tests.
static CONTROLLER: SetOnce<Controller> = SetOnce::new();

impl Controller {
    fn status(&self) -> u8 {
        self.status_command.read8(0)
    }

    fn command(&self, cmd: u8) {
        self.status_command.write8(0, cmd);
    }

    /// Waits until the output buffer has a byte, then reads it; `None` if none arrives.
    fn read(&self) -> Option<u8> {
        for _ in 0..POLL_LIMIT {
            if self.status() & OUTPUT_FULL != 0 {
                return Some(self.data.read8(0));
            }
            core::hint::spin_loop();
        }
        None
    }

    /// Waits until the input buffer is empty, then writes a data byte; `false` on timeout.
    fn write_data(&self, byte: u8) -> bool {
        for _ in 0..POLL_LIMIT {
            if self.status() & INPUT_FULL == 0 {
                self.data.write8(0, byte);
                return true;
            }
            core::hint::spin_loop();
        }
        false
    }

    /// Writes `cmd`, then its argument byte, waiting for the input buffer each time.
    fn command_arg(&self, cmd: u8, arg: u8) -> bool {
        for _ in 0..POLL_LIMIT {
            if self.status() & INPUT_FULL == 0 {
                self.command(cmd);
                return self.write_data(arg);
            }
            core::hint::spin_loop();
        }
        false
    }

    /// Drains any bytes already in the output buffer.
    fn flush(&self) {
        for _ in 0..1024 {
            if self.status() & OUTPUT_FULL == 0 {
                return;
            }
            let _ = self.data.read8(0);
        }
    }
}

/// Brings the controller up and proves it answers, unless the FADT at `rsdp` says this
/// platform has none, which is reported and passes. Returns whether the self-tests passed.
pub(crate) fn init(com1: &mut Console, rsdp: u64) -> bool {
    let fadt = crate::firmware::acpi_table(rsdp, b"FACP")
        .ok()
        .and_then(|t| crate::acpi::parse_fadt(t).ok());
    if fadt.is_some_and(|f| f.i8042 == Some(false)) {
        let _ = writeln!(
            com1,
            "intuence-kernel: i8042: the FADT says this platform has none"
        );
        return true;
    }
    // The controller's two ports; a first claim, so it cannot have been taken.
    let (Some(data), Some(status_command)) =
        (PortRange::claim(DATA, 1), PortRange::claim(COMMAND, 1))
    else {
        let _ = writeln!(
            com1,
            "intuence-kernel: i8042: its ports are not available: i8042 failed"
        );
        return false;
    };
    let c = Controller {
        data,
        status_command,
    };
    // Disable both ports so no device traffic races the configuration, and flush.
    c.command(DISABLE_PORT1);
    c.command(DISABLE_PORT2);
    c.flush();
    // Read the current config; turn translation on, so the bytes are set 1, and keep the first
    // port's interrupt off until K3 routes it; write it back.
    c.command(READ_CONFIG);
    let config = c.read().unwrap_or(0xFF);
    let new_config = (config & !CONFIG_PORT1_IRQ) | CONFIG_PORT1_TRANSLATE;
    c.command_arg(WRITE_CONFIG, new_config);
    // Controller self-test and keyboard-port test.
    c.command(SELF_TEST);
    let self_test = c.read();
    c.command(TEST_PORT1);
    let port_test = c.read();
    // Writing the config can reset it, so write it again, and read it back while the keyboard's
    // port is still disabled, so that the byte read is the configuration's (TASKS item 289, K3):
    // translation on, the interrupt off. Then enable the keyboard port.
    c.command_arg(WRITE_CONFIG, new_config);
    c.command(READ_CONFIG);
    let back = c.read();
    let as_set = back
        .is_some_and(|b| b & (CONFIG_PORT1_IRQ | CONFIG_PORT1_TRANSLATE) == CONFIG_PORT1_TRANSLATE);
    c.command(ENABLE_PORT1);

    let ok = self_test == Some(0x55) && port_test == Some(0x00) && as_set;
    let _ = writeln!(
        com1,
        "intuence-kernel: i8042: config {config:#04x}, read back {} (want translation on, interrupt off); self-test {} (want 0x55), keyboard port test {} (want 0x00){}",
        byte(back),
        byte(self_test),
        byte(port_test),
        if ok { "" } else { ": i8042 failed" }
    );
    // The controller is left enabled, its interrupt off until IRQ 1 is routed.
    if ok {
        let _ = CONTROLLER.set(c);
    }
    ok
}

/// Turns the first port's interrupt on, with translation, once IRQ 1 is routed to this processor
/// and its handler registered, and reads the configuration back (TASKS item 289, K3). The port is
/// disabled while the configuration changes, so no key byte is taken for the configuration's, and
/// this processor takes no interrupt meanwhile: the configuration's own byte, which raises IRQ 1
/// once the bit is on, is read here, and the handler then finds none. Returns the byte read back if
/// it has the interrupt and translation on; `Err` with what was read otherwise.
pub(crate) fn enable_interrupt() -> Result<u8, Option<u8>> {
    let Some(c) = CONTROLLER.get() else {
        return Err(None);
    };
    crate::cpu::without_interrupts(|| {
        c.command(DISABLE_PORT1);
        c.flush();
        c.command(READ_CONFIG);
        let config = c.read();
        let written = config.is_some_and(|config| {
            c.command_arg(
                WRITE_CONFIG,
                config | CONFIG_PORT1_IRQ | CONFIG_PORT1_TRANSLATE,
            )
        });
        c.command(READ_CONFIG);
        let back = c.read();
        c.command(ENABLE_PORT1);
        let on = CONFIG_PORT1_IRQ | CONFIG_PORT1_TRANSLATE;
        match back {
            Some(b) if written && b & on == on => Ok(b),
            other => Err(other),
        }
    })
}

/// IRQ 1's handler (ADR-0022 I5): at most one byte, and only while one is waiting, goes into the
/// keyboard's core with the monotonic clock's time in microseconds. The second port is disabled, so
/// every byte is the keyboard's. The trap entry sends the EOI.
pub(crate) fn on_interrupt(_: intuence_frame::trap::Here<'_>) -> intuence_frame::irq::Action {
    let Some(byte) = take_byte() else {
        return intuence_frame::irq::Action::Resume;
    };
    let time = crate::time::monotonic_nanos() / 1_000;
    if crate::kbd::from_controller(byte, time) {
        intuence_frame::irq::Action::Reschedule
    } else {
        intuence_frame::irq::Action::Resume
    }
}

/// The keyboard's next byte, if the controller holds one: the interrupt handler's one read.
fn take_byte() -> Option<u8> {
    let c = CONTROLLER.get()?;
    (c.status() & OUTPUT_FULL != 0).then(|| c.data.read8(0))
}

/// Whether a controller answered its tests and is kept.
pub(crate) fn present() -> bool {
    CONTROLLER.get().is_some()
}

/// A byte as `0xNN`, or `none`.
fn byte(b: Option<u8>) -> ByteOrNone {
    ByteOrNone(b)
}

struct ByteOrNone(Option<u8>);

impl core::fmt::Display for ByteOrNone {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Some(b) => write!(f, "{b:#04x}"),
            None => f.write_str("none (timeout)"),
        }
    }
}
