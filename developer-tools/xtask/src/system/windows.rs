//! [`crate::system`] on Windows, with its own programs, for `package-test` alone.

use std::io;
use std::net::TcpStream;
use std::path::Path;
use std::process::Command;

use crate::Result;

/// The system's processes now, in [`processes`]' form. A process there keeps its parent's number
/// after the parent has ended and another process has that number, so one that is older than its
/// parent is shown without one.
const PROCESSES: &str = "$all = @(Get-CimInstance Win32_Process); $born = @{}; \
    foreach ($one in $all) { $born[$one.ProcessId] = $one.CreationDate }; \
    foreach ($one in $all) { $parent = $one.ParentProcessId; \
    if (-not $born[$parent] -or $born[$parent] -gt $one.CreationDate) { $parent = 0 }; \
    '{0} {1} R' -f $one.ProcessId, $parent }";

/// What `command` writes. It must succeed.
fn output(command: &mut Command, name: &str) -> Result<String> {
    let output = command
        .output()
        .map_err(|e| format!("cannot run `{name}`: {e}"))?;
    if !output.status.success() {
        return Err(format!("`{name}` failed ({})", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into())
}

fn powershell(script: &str) -> Command {
    let mut powershell = Command::new("powershell");
    powershell.args(["-NoProfile", "-Command", script]);
    powershell
}

/// The system's processes now: a line for each, with its number, its parent's and its state.
pub(crate) fn processes() -> Result<String> {
    output(&mut powershell(PROCESSES), "powershell")
}

/// Ends each of `pids` for `KILL`. Windows has no other signal, and this does nothing for one.
/// `taskkill` fails for one that has gone meanwhile, which is not an error here: the caller judges
/// by what is left.
pub(crate) fn signal(signal: &str, pids: &[u32]) -> Result {
    if pids.is_empty() || signal != "KILL" {
        return Ok(());
    }
    Command::new("taskkill")
        .arg("/F")
        .args(pids.iter().flat_map(|pid| ["/PID".into(), pid.to_string()]))
        .output()
        .map(drop)
        .map_err(|e| format!("cannot run `taskkill`: {e}"))
}

/// A batch file is sent no signal, so none is asked to end.
pub(crate) fn end(_: u32) -> Result<bool> {
    Ok(false)
}

/// Those of `pids` that are still there, each with its program's name.
pub(crate) fn commands(pids: &[u32]) -> Result<Vec<(u32, String)>> {
    if pids.is_empty() {
        return Ok(Vec::new());
    }
    let list = output(
        Command::new("tasklist").args(["/FO", "CSV", "/NH"]),
        "tasklist",
    )?;
    Ok(listed(&list, pids))
}

/// Those of `pids` in `tasklist`'s list, whose first two columns are a program's name and its
/// process's number. The last one is the memory in use, which is another at each look.
fn listed(list: &str, pids: &[u32]) -> Vec<(u32, String)> {
    let one = |line: &str| {
        let mut columns = line.strip_prefix('"')?.split("\",\"");
        let name = columns.next()?;
        Some((columns.next()?.parse().ok()?, name.into()))
    };
    let mut found: Vec<(u32, String)> = list.lines().filter_map(one).collect();
    found.retain(|(pid, _)| pids.contains(pid));
    found
}

/// The internet sockets that `pids` have open on this computer, by the system's own list.
pub(crate) fn open_ports(pids: &[u32]) -> Result<Vec<String>> {
    let list = output(Command::new("netstat").arg("-ano"), "netstat")?;
    Ok(sockets(&list, pids))
}

/// The lines of `netstat -ano` that are for `pids`: the last column has the number.
fn sockets(list: &str, pids: &[u32]) -> Vec<String> {
    let ours = |line: &&str| {
        let mut columns = line.split_whitespace();
        let socket = columns
            .next()
            .is_some_and(|kind| matches!(kind, "TCP" | "UDP"));
        let number = columns.next_back().and_then(|pid| pid.parse().ok());
        socket && number.is_some_and(|pid: u32| pids.contains(&pid))
    };
    list.lines()
        .filter(ours)
        .map(|line| line.trim().into())
        .collect()
}

/// Unpacks `zip` into `folder`.
pub(crate) fn unpack(zip: &Path, folder: &Path) -> Result {
    let quoted = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "''"));
    crate::run_step(&mut powershell(&format!(
        "$ProgressPreference = 'SilentlyContinue'; \
         Expand-Archive -ErrorAction Stop -LiteralPath {} -DestinationPath {}",
        quoted(zip),
        quoted(folder)
    )))
}

/// The command that a person types in the package's `folder`, and its name.
pub(crate) fn typed(folder: &Path) -> (Command, &'static str) {
    let mut start = Command::new(folder.join("start.cmd"));
    start.current_dir(folder);
    (start, "start.cmd")
}

/// What START-HERE.txt tells a person to do first: a double-click on the file that [`typed`] has.
pub(crate) fn opened(folder: &Path) -> (Command, &'static str) {
    typed(folder)
}

/// `lines` as a person pastes them into PowerShell, with the home folder `home`. Windows PowerShell has it from
/// the drive and the path, and PowerShell 7 from the profile.
pub(crate) fn pasted(lines: &str, home: &Path) -> Command {
    let mut shell = powershell(lines);
    shell.current_dir(home).env("USERPROFILE", home);
    let path = home.display().to_string();
    if let Some((drive, path)) = path.split_at_checked(2) {
        shell.env("HOMEDRIVE", drive).env("HOMEPATH", path);
    }
    shell
}

/// Windows has no mode that says who may run a file.
#[expect(clippy::unnecessary_wraps, reason = "the other form can fail")]
pub(crate) fn executable(_: &Path) -> Result<Option<bool>> {
    Ok(None)
}

/// `std` has no such socket here. `boot-alpha` alone asks for one, and it is not for Windows.
pub(crate) fn connect(_: &Path) -> io::Result<TcpStream> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By the form that both lists have on Windows 11.
    #[test]
    fn both_lists_are_read_by_the_processes_numbers() {
        let tasks = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\r\n\
            \"qemu-system-x86_64.exe\",\"4312\",\"Console\",\"1\",\"612,004 K\"\r\n\
            \"cmd.exe\",\"431\",\"Console\",\"1\",\"4,312 K\"\r\n";
        assert_eq!(
            listed(tasks, &[4312, 99]),
            [(4312, "qemu-system-x86_64.exe".into())]
        );
        assert_eq!(listed("INFO: No tasks are running.\r\n", &[4312]), []);

        let ports = "\r\nActive Connections\r\n\r\n  Proto  Local Address  Foreign Address  State  PID\r\n\
            \x20 TCP    127.0.0.1:5900         0.0.0.0:0              LISTENING       4312\r\n\
            \x20 TCP    127.0.0.1:4312         0.0.0.0:0              LISTENING       8\r\n\
            \x20 UDP    [::]:69                *:*                                    4312\r\n";
        assert_eq!(
            sockets(ports, &[4312]),
            [
                "TCP    127.0.0.1:5900         0.0.0.0:0              LISTENING       4312",
                "UDP    [::]:69                *:*                                    4312"
            ]
        );
        assert_eq!(sockets(ports, &[99]), [""; 0]);
    }
}
