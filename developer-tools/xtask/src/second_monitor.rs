//! A second QEMU monitor for a boot, on a socket of its own: to look at the screen while the kernel goes on
//! (TASKS item 255). The first one shares the serial port's way out, so it can only be asked once the kernel
//! has nothing more to say.

use std::io::{ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use crate::{Result, dump_screen, qemu_path_arg, screen, system};

/// How long [`SecondMonitor::look`] waits for the screen to show what it must.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long [`SecondMonitor::send`] waits for QEMU's answers.
const ANSWERED: Duration = Duration::from_secs(15);

/// QEMU's monitor prompt.
const PROMPT: &str = "(qemu)";

/// The socket. It is not under the work directory, since a socket's path has room for about 100 bytes.
pub(crate) struct SecondMonitor(PathBuf);

impl SecondMonitor {
    pub(crate) fn new() -> Self {
        let path = env::temp_dir().join(format!("xtask-{}.monitor", process::id()));
        let _ = fs::remove_file(&path);
        Self(path)
    }

    /// QEMU's arguments for it.
    pub(crate) fn args(&self) -> Result<[String; 2]> {
        let socket = qemu_path_arg("unix:", &self.0)?;
        Ok(["-monitor".into(), format!("{socket},server=on,wait=off")])
    }

    /// The screen as it is now, at `path`. The kernel may be drawing, so the screen is looked at until `seen`
    /// accepts what it shows or the time is up. The last picture is returned in both cases: the scenario's
    /// check judges it again, with the whole log, and says what is wrong with it.
    pub(crate) fn look(
        &self,
        path: &Path,
        seen: impl Fn(&screen::Image) -> Result,
    ) -> Result<screen::Image> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let mut socket = system::connect(&self.0)
                .map_err(|e| format!("cannot reach QEMU's second monitor: {e}"))?;
            let image = dump_screen(&mut socket, path, false)?;
            if seen(&image).is_ok() || Instant::now() > deadline {
                return Ok(image);
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Sends `commands` to QEMU, in order, on one connection, each followed by its pause in milliseconds
    /// (TASKS item 289, K3: `sendkey`, ADR-0022 KB7). Then waits until QEMU has answered each with its
    /// prompt, so that none is lost when the connection closes: QEMU prompts once when the connection
    /// opens and once after each command.
    pub(crate) fn send(&self, commands: &[(&str, u64)]) -> Result {
        let mut socket = system::connect(&self.0)
            .map_err(|e| format!("cannot reach QEMU's second monitor: {e}"))?;
        for &(command, pause) in commands {
            socket
                .write_all(format!("{command}\n").as_bytes())
                .map_err(|e| format!("cannot send {command:?} to QEMU's second monitor: {e}"))?;
            thread::sleep(Duration::from_millis(pause));
        }
        socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .map_err(|e| format!("QEMU's second monitor: {e}"))?;
        let deadline = Instant::now() + ANSWERED;
        let mut answer = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let prompts = String::from_utf8_lossy(&answer).matches(PROMPT).count();
            if prompts > commands.len() {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(format!(
                    "QEMU's second monitor gave {prompts} prompts for {} commands in {} s",
                    commands.len(),
                    ANSWERED.as_secs()
                ));
            }
            match socket.read(&mut chunk) {
                Ok(0) => return Err("QEMU's second monitor closed the connection".into()),
                Ok(n) => answer.extend_from_slice(chunk.get(..n).unwrap_or_default()),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => return Err(format!("QEMU's second monitor: {e}")),
            }
        }
    }
}

impl Drop for SecondMonitor {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
