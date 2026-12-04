//! A second QEMU monitor for a boot, on a socket of its own: to look at the screen while the kernel goes on
//! (TASKS item 255). The first one shares the serial port's way out, so it can only be asked once the kernel
//! has nothing more to say.

#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use crate::{Result, dump_screen, qemu_path_arg, screen};

/// How long [`SecondMonitor::look`] waits for the screen to show what it must.
const PATIENCE: Duration = Duration::from_secs(5);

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
            let mut socket =
                connect(&self.0).map_err(|e| format!("cannot reach QEMU's second monitor: {e}"))?;
            let image = dump_screen(&mut socket, path, false)?;
            if seen(&image).is_ok() || Instant::now() > deadline {
                return Ok(image);
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(unix)]
fn connect(path: &Path) -> std::io::Result<UnixStream> {
    UnixStream::connect(path)
}

/// `boot-alpha` is the one command that looks, and it runs on macOS and Linux. `package-test` is
/// also for Windows, where `std` has no such socket.
#[cfg(not(unix))]
fn connect(_: &Path) -> std::io::Result<std::net::TcpStream> {
    Err(std::io::ErrorKind::Unsupported.into())
}

impl Drop for SecondMonitor {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
