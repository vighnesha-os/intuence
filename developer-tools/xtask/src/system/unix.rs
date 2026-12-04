//! [`crate::system`] on macOS and Linux, with the systems' own programs.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;

use crate::Result;

/// The system's processes now: a line for each, with its number, its parent's and its state.
pub(crate) fn processes() -> Result<String> {
    let output = Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "ppid=", "-o", "stat="])
        .output()
        .map_err(|e| format!("cannot run `ps`: {e}"))?;
    if !output.status.success() {
        return Err(format!("`ps` failed ({})", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into())
}

/// Sends `signal` to each of `pids`. `kill` fails for one that has gone meanwhile, which is not
/// an error here: the caller judges by what is left.
pub(crate) fn signal(signal: &str, pids: &[u32]) -> Result {
    if pids.is_empty() {
        return Ok(());
    }
    Command::new("kill")
        .arg(format!("-{signal}"))
        .args(pids.iter().map(u32::to_string))
        .output()
        .map(drop)
        .map_err(|e| format!("cannot run `kill`: {e}"))
}

/// Asks the start file `pid` to end, as a person does with `kill`. Whether it was asked.
pub(crate) fn end(pid: u32) -> Result<bool> {
    crate::run_step(Command::new("kill").arg("-TERM").arg(pid.to_string())).map(|()| true)
}

/// Those of `pids` that are still there, each with its command line.
pub(crate) fn commands(pids: &[u32]) -> Result<Vec<(u32, String)>> {
    if pids.is_empty() {
        return Ok(Vec::new());
    }
    let output = Command::new("ps")
        .args(["-o", "pid=", "-o", "args=", "-p", &joined(pids)])
        .output()
        .map_err(|e| format!("cannot run `ps`: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let one = |line: &str| {
        let (pid, command) = line.trim_start().split_once(' ')?;
        Some((pid.parse().ok()?, command.trim_start().into()))
    };
    Ok(text.lines().filter_map(one).collect())
}

/// The internet sockets that `pids` have open on this computer, by the system's own list.
pub(crate) fn open_ports(pids: &[u32]) -> Result<Vec<String>> {
    if cfg!(target_os = "linux") {
        return linux_ports(pids);
    }
    let output = Command::new("lsof")
        .args(["-nP", "-a", "-i", "-p", &joined(pids)])
        .output()
        .map_err(|e| format!("cannot run `lsof`: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    // It ends with 1 when it lists nothing, and the first line has the columns' names.
    Ok(text.lines().skip(1).map(String::from).collect())
}

/// [`open_ports`] on Linux, from each process's open files and its network's lists.
fn linux_ports(pids: &[u32]) -> Result<Vec<String>> {
    let mut open = Vec::new();
    for pid in pids {
        let process = Path::new("/proc").join(pid.to_string());
        // A process that has ended meanwhile has nothing open.
        let Ok(files) = fs::read_dir(process.join("fd")) else {
            continue;
        };
        let sockets: Vec<String> = files
            .flatten()
            .filter_map(|file| fs::read_link(file.path()).ok())
            .filter_map(|link| {
                let link = link.to_str()?;
                let number = link.strip_prefix("socket:[")?.strip_suffix(']')?;
                Some(number.to_string())
            })
            .collect();
        for kind in ["tcp", "tcp6", "udp", "udp6", "raw", "raw6"] {
            let list = process.join("net").join(kind);
            let text = match fs::read_to_string(&list) {
                Ok(text) => text,
                // No IPv6, or a process that has ended.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("{}: {e}", list.display())),
            };
            let held = |line: &&str| {
                let number = line.split_whitespace().nth(9);
                number.is_some_and(|number| sockets.iter().any(|socket| socket == number))
            };
            open.extend(
                text.lines()
                    .skip(1)
                    .filter(held)
                    .map(|line| format!("process {pid}, {kind}: {}", line.trim())),
            );
        }
    }
    Ok(open)
}

fn joined(pids: &[u32]) -> String {
    let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
    pids.join(",")
}

/// Unpacks `zip` into `folder`.
pub(crate) fn unpack(zip: &Path, folder: &Path) -> Result {
    let mut command = if cfg!(target_os = "macos") {
        let mut ditto = Command::new("ditto");
        ditto.args(["-x", "-k"]).arg(zip).arg(folder);
        ditto
    } else {
        let mut unzip = Command::new("unzip");
        unzip.arg("-q").arg(zip).arg("-d").arg(folder);
        unzip
    };
    crate::run_step(&mut command)
}

/// The command that a person types in the package's `folder`, and its name.
pub(crate) fn typed(folder: &Path) -> (Command, &'static str) {
    let mut sh = Command::new("sh");
    sh.arg("start.sh").current_dir(folder);
    (sh, "sh start.sh")
}

/// What START-HERE.txt tells a person to do first. On a Mac that is to drag the file into Terminal's
/// window, which is elsewhere than in the package's `folder`.
pub(crate) fn opened(folder: &Path) -> (Command, &'static str) {
    if cfg!(target_os = "macos") {
        let mut sh = Command::new("sh");
        sh.arg(folder.join("start.sh")).current_dir("/");
        return (sh, "sh and the dragged start.sh");
    }
    typed(folder)
}

/// `lines` as a person pastes them into a terminal, whose shell is zsh on a Mac and bash on most Linuxes. Their
/// home folder is `home`.
pub(crate) fn pasted(lines: &str, home: &Path) -> Command {
    let shell = if cfg!(target_os = "macos") {
        "zsh"
    } else {
        "bash"
    };
    let mut shell = Command::new(shell);
    shell.arg("-c").arg(lines);
    shell.current_dir(home).env("HOME", home);
    shell
}

/// Whether everyone may run the file, where a file has that in its mode.
pub(crate) fn executable(path: &Path) -> Result<Option<bool>> {
    let found = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(found.permissions().mode() & 0o111 == 0o111))
}

/// The socket at `path`, which QEMU's second monitor is.
pub(crate) fn connect(path: &Path) -> io::Result<UnixStream> {
    UnixStream::connect(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, UdpSocket};

    /// The look at a start would see a port: this process's own, of each kind, while it is open.
    #[test]
    fn an_open_port_is_seen_and_a_closed_one_is_not() {
        let me = [std::process::id()];
        let tcp = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let udp = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        // As each system writes a port.
        let shown = |port: u16| {
            if cfg!(target_os = "linux") {
                format!(":{port:04X} ")
            } else {
                format!(":{port}")
            }
        };
        let ports = [
            shown(tcp.local_addr().unwrap().port()),
            shown(udp.local_addr().unwrap().port()),
        ];
        let seen = || {
            let open = open_ports(&me).unwrap();
            ports
                .each_ref()
                .map(|port| open.iter().any(|line| line.contains(port.as_str())))
        };
        assert_eq!(seen(), [true, true]);
        drop(tcp);
        assert_eq!(seen(), [false, true]);
        drop(udp);
        assert_eq!(seen(), [false, false]);
    }

    #[test]
    fn a_process_s_command_is_found_and_a_gone_one_is_not() {
        let mut sleeping = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = sleeping.id();
        let found = commands(&[pid]);
        let _ = sleeping.kill();
        let _ = sleeping.wait();
        assert_eq!(found, Ok(vec![(pid, "sleep 30".into())]));
        assert_eq!(commands(&[pid]), Ok(Vec::new()));
        assert_eq!(commands(&[]), Ok(Vec::new()));
    }
}
