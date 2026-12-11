//! The lines with which a person gets a published package and has their computer compare its
//! SHA-256 (owner item 472): for the page that publishes it, which copies them.
//!
//! - **The computer compares, and not the person.** With another number than the published one,
//!   nothing is unpacked, and the last line says not to start it.
//! - **Every line can be read.** Nothing that comes over the network is given to a shell, nothing
//!   asks for administrator rights, and no setting is changed.
//! - **All of it in one folder,** [`FOLDER`] in the person's home folder, which the lines name.
//!
//! What the lines show is small: that the file is the published one, and whole. The number and the
//! file come from one place, and whoever can change one there can change the other.
//!
//! The tests run these same lines against a server on this computer, and `cargo xtask package-test`
//! runs them on each system for the package that it built.

use crate::manifest;

/// The folder the lines make, in the person's home folder.
pub const FOLDER: &str = "intuence-test";
/// The ZIP file in it.
const FILE: &str = "intuence.zip";

/// What stands for the address until the package has one, which is the owner's word alone.
pub const NO_ADDRESS: &str = "https://ADDRESS-OF-THE-PUBLISHED-FILE";

/// What the first lines say once the number is right and the file is unpacked.
pub const RIGHT: &str = "This is the published file, and it is unpacked. You can start it.";
/// What they say of any other file, and of none.
pub const WRONG: &str =
    "Do NOT start it. This is not the published file, or it did not arrive whole.";
/// What they say if the file is right and cannot be unpacked.
pub const NOT_UNPACKED: &str = "This is the published file, but it could not be unpacked.";
/// What the line for a folder says where every file that the list names is the published one. It
/// looks at no other file, so it does not call the folder the published one (TASKS item 269).
pub const FOLDER_RIGHT: &str = "The published files are all here and unchanged, so you can start it. Nothing else in the folder was checked.";
/// What it says of any other folder.
pub const FOLDER_WRONG: &str =
    "Do NOT start it. A file in this folder is missing, damaged or not the published one.";

/// Whose computer the lines are for: each has other programs of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// macOS, in its Terminal.
    Mac,
    /// Linux.
    Linux,
    /// Windows, in PowerShell.
    Windows,
}

impl System {
    /// Each of them.
    pub const ALL: [Self; 3] = [Self::Mac, Self::Linux, Self::Windows];

    /// Its name in a heading.
    const fn name(self) -> &'static str {
        match self {
            Self::Mac => "macOS, in Terminal",
            Self::Linux => "Linux, in a terminal",
            Self::Windows => "Windows, in PowerShell",
        }
    }

    /// What compares the SHA-256 in a list with a file's, if a POSIX shell is what it has. The short
    /// options, because not every `sha256sum` has the long ones.
    const fn compares(self) -> Option<&'static str> {
        match self {
            Self::Mac => Some("shasum -a 256 -c"),
            Self::Linux => Some("sha256sum -c"),
            Self::Windows => None,
        }
    }
}

/// A package that is published, or could be.
#[derive(Clone, Debug)]
pub struct Published {
    /// Where its ZIP file can be fetched.
    pub address: String,
    /// The folder in the ZIP file.
    pub name: String,
    /// The ZIP file's SHA-256.
    pub zip: String,
    /// `MANIFEST.txt`'s.
    pub manifest: String,
}

impl Published {
    /// The first lines: they fetch the file, compare it, and unpack it if it is the published one.
    #[must_use]
    pub fn fetch(&self, system: System) -> String {
        let Self { address, zip, .. } = self;
        match system.compares() {
            Some(compares) => format!(
                "mkdir -p ~/{FOLDER} && cd ~/{FOLDER} && curl --fail --location --output {FILE} '{address}'\n\
                 if echo '{zip}  {FILE}' | {compares} -\n\
                 then unzip -q -o {FILE} && echo '{RIGHT}' || echo '{NOT_UNPACKED}'\n\
                 else echo '{WRONG}'\n\
                 fi\n"
            ),
            None => format!(
                "New-Item -ItemType Directory -Force \"$HOME\\{FOLDER}\" | Out-Null\n\
                 Set-Location \"$HOME\\{FOLDER}\"\n\
                 curl.exe --fail --location --output {FILE} \"{address}\"\n\
                 if ((Get-FileHash {FILE} -Algorithm SHA256).Hash -eq \"{zip}\") {{\n\
                 \x20   Expand-Archive {FILE} . -Force -ErrorAction Stop\n\
                 \x20   \"{RIGHT}\"\n\
                 }} else {{\n\
                 \x20   \"{WRONG}\"\n\
                 }}\n"
            ),
        }
    }

    /// The line that starts what the first lines unpacked.
    #[must_use]
    pub fn start(&self, system: System) -> String {
        let name = &self.name;
        match system {
            System::Mac | System::Linux => format!("cd ~/{FOLDER}/{name} && sh start.sh\n"),
            System::Windows => format!("& \"$HOME\\{FOLDER}\\{name}\\start.cmd\"\n"),
        }
    }

    /// The line for the folder itself, which a browser may have unpacked: it compares the list with
    /// its published number, and then each file that the list names with it. A file added to the
    /// folder is not on the list, and the line says that nothing else was checked. Refusing such a
    /// folder would refuse every folder that was started once, with its record and `run/`, and any
    /// in which a Mac's Finder left a `.DS_Store`. Windows' browsers keep the ZIP file.
    #[must_use]
    pub fn check_folder(&self, system: System) -> Option<String> {
        let list = manifest::NAME;
        system.compares().map(|compares| {
            format!(
                "echo '{}  {list}' | {compares} - && {compares} {list} && echo '{FOLDER_RIGHT}' || echo '{FOLDER_WRONG}'\n",
                self.manifest
            )
        })
    }

    /// All of them, for whoever writes the page.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = format!(
            "The lines for the page that publishes {}, and the two numbers in them.\n\
             ZIP file:     SHA-256 {}\n{}: SHA-256 {}\n",
            self.name,
            self.zip,
            manifest::NAME,
            self.manifest
        );
        for system in System::ALL {
            let name = system.name();
            text += &format!("\n--- {name}: fetch it, compare it and unpack it\n");
            text += &self.fetch(system);
            text += &format!("\n--- {name}: start it\n");
            text += &self.start(system);
            if let Some(line) = self.check_folder(system) {
                text += &format!("\n--- {name}, in a folder that a browser unpacked\n");
                text += &line;
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn published() -> Published {
        Published {
            address: NO_ADDRESS.into(),
            name: "the-system-1".into(),
            zip: "0123".into(),
            manifest: "4567".into(),
        }
    }

    /// What the page promises of the lines, read from them.
    #[test]
    fn the_lines_do_what_the_page_says_and_no_more() {
        let published = published();
        for system in System::ALL {
            let mut lines = published.fetch(system) + &published.start(system);
            lines += published.check_folder(system).as_deref().unwrap_or("");
            for never in [
                "sudo",
                "runas",
                "| sh ",
                "| sh\n",
                "|sh",
                "| bash",
                "| zsh",
                "eval",
                "iex",
                "Invoke-",
                "http:",
                "chmod",
                "xattr",
                "spctl",
                "ExecutionPolicy",
                "Unblock",
                "--insecure",
                "rm ",
                "del ",
            ] {
                assert!(!lines.contains(never), "{system:?}: {never}");
            }
            // One address, and it is fetched once.
            assert_eq!(lines.matches("://").count(), 1, "{lines}");
            assert_eq!(lines.matches("curl").count(), 1, "{lines}");
            // It is unpacked after the number was compared, and nowhere else.
            let fetch = published.fetch(system);
            let compared = fetch.find("0123").expect("the number");
            let unpacked = [fetch.find("unzip"), fetch.find("Expand-Archive")];
            assert!(
                unpacked.iter().flatten().all(|&at| at > compared),
                "{fetch}"
            );
            assert_eq!(unpacked.iter().flatten().count(), 1, "{fetch}");
            assert!(lines.is_ascii());
            // Neither shell may find more in the words than the words.
            for words in [RIGHT, WRONG, NOT_UNPACKED, FOLDER_RIGHT, FOLDER_WRONG] {
                assert!(!words.contains(['\'', '"', '$', '`', '\\', '!']), "{words}");
            }
        }
        assert_eq!(published.check_folder(System::Windows), None);
    }

    /// The line for a folder compares the files that the list names, and no other (TASKS item 269,
    /// QA's fourth report, point 7). Neither what it says nor what `START-HERE.txt` says of it may
    /// call a file checked that was added to the folder.
    #[test]
    fn nothing_calls_an_added_file_checked() {
        assert!(!FOLDER_RIGHT.contains("published folder"), "{FOLDER_RIGHT}");
        assert!(
            FOLDER_RIGHT.ends_with(" Nothing else in the folder was checked."),
            "{FOLDER_RIGHT}"
        );
        let start_here = include_str!("START-HERE.txt");
        let start_here = start_here.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(!start_here.contains("every other file"));
        assert!(start_here.contains(
            "and each file that MANIFEST.txt names with it. The start file compares those files \
             with MANIFEST.txt too, at each start. Neither of them checks a file that was added to \
             the folder."
        ));
    }

    #[test]
    fn the_text_has_every_line_and_both_numbers() {
        let published = published();
        let text = published.text();
        for system in System::ALL {
            assert!(text.contains(&published.fetch(system)));
            assert!(text.contains(&published.start(system)));
            assert!(text.contains(published.check_folder(system).as_deref().unwrap_or("")));
        }
        assert!(text.contains("ZIP file:     SHA-256 0123\nMANIFEST.txt: SHA-256 4567\n"));
    }
}
