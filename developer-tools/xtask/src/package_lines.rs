//! The lines with which a tester gets the published package and has its number compared (owner item 472), run for
//! the package that was built, on this system and in its own shell: a part of `cargo xtask package-test`.
//!
//! The server is this process, on this computer, and nothing is asked of another. The library's tests try more
//! of what can go wrong, on macOS and Linux (`alpha_package::download`).

use std::fs;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::Path;
use std::thread;

use alpha_package::download::{self, System};

use crate::package::Package;
use crate::{Result, read_file, system};

/// This computer's system.
const HERE: System = if cfg!(windows) {
    System::Windows
} else if cfg!(target_os = "macos") {
    System::Mac
} else {
    System::Linux
};

/// Fetches `package` with the lines for it, into a new home folder below `work`, and then another file in its
/// place: the first must be unpacked whole, and the second must not be unpacked.
pub(crate) fn run(package: &Package, work: &Path) -> Result {
    let zip = read_file(&package.path)?;
    let published = |address| package.published(address);

    let right = published(serve(zip.clone())?)?;
    let home = work.join("home");
    let said = pasted(&right.fetch(HERE), &home)?;
    let folder = home.join(download::FOLDER).join(&package.name);
    if !said.trim_end().ends_with(download::RIGHT) {
        return Err(wrong("the lines for the published file", &said));
    }
    package.is_in(&folder, &[])?;

    // The line that starts it finds the start file where the first lines put it.
    let (file, says) = if cfg!(windows) {
        ("start.cmd", "@echo started in %~dp0\r\n")
    } else {
        ("start.sh", "echo \"started in $PWD\"\n")
    };
    let start = folder.join(file);
    fs::write(&start, says).map_err(|e| format!("{}: {e}", start.display()))?;
    let said = pasted(&right.start(HERE), &home)?;
    if !said.contains("started in ") || !said.contains(&package.name) {
        return Err(wrong("the line that starts it", &said));
    }

    // One bit of it, in the middle.
    let mut other = zip;
    let middle = other.len() / 2;
    other[middle] ^= 1;
    let changed = published(serve(other)?)?;
    let home = work.join("another home");
    let said = pasted(&changed.fetch(HERE), &home)?;
    if !said.trim_end().ends_with(download::WRONG) || said.contains(download::RIGHT) {
        return Err(wrong("the lines for another file", &said));
    }
    if home.join(download::FOLDER).join(&package.name).exists() {
        return Err("another file than the published one was unpacked".into());
    }
    println!(
        "xtask: package-test: the lines for a tester fetched the package from this computer, compared its SHA-256 and unpacked it; with one bit changed they refused it"
    );
    Ok(())
}

fn wrong(what: &str, said: &str) -> String {
    format!("{what} did not end as they must:\n{said}")
}

/// What was said when `lines` were pasted, with the empty home folder `home`.
fn pasted(lines: &str, home: &Path) -> Result<String> {
    fs::create_dir_all(home).map_err(|e| format!("{}: {e}", home.display()))?;
    let output = system::pasted(lines, home)
        .output()
        .map_err(|e| format!("cannot run the lines for a tester: {e}"))?;
    // What the programs say beside it comes first, so that the last word is the lines' own.
    let said = [output.stderr, output.stdout].concat();
    Ok(String::from_utf8_lossy(&said).into_owned())
}

/// The address of a server on this computer that answers one request, with `file`.
fn serve(file: Vec<u8>) -> Result<String> {
    let unserved = |e| format!("cannot serve the package on this computer: {e}");
    let server = TcpListener::bind("127.0.0.1:0").map_err(unserved)?;
    let address = server.local_addr().map_err(unserved)?;
    thread::spawn(move || -> std::io::Result<()> {
        let (mut client, _) = server.accept()?;
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            client.read_exact(&mut byte)?;
            request.extend(byte);
        }
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            file.len()
        );
        client.write_all(head.as_bytes())?;
        client.write_all(&file)
    });
    Ok(format!("http://{address}/package.zip"))
}
