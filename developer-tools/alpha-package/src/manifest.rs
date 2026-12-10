//! `MANIFEST.txt`: which release a package is, what it was built from, and the SHA-256 of each of
//! its files.
//!
//! The lines about the release start with `#`, and the others are in the form that `sha256sum`
//! and `shasum -a 256` read and write. So `shasum -a 256 -c MANIFEST.txt` checks an unpacked
//! package on macOS, and `sha256sum -c MANIFEST.txt` on Linux.

use std::fmt::Write as _;

use intuence_crypto::Sha256;

use crate::zip::Entry;

/// The manifest's name in the package.
pub const NAME: &str = "MANIFEST.txt";

/// What a package was built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The system's name and version, as a person reads them.
    pub release: String,
    /// The commit of the source, in full.
    pub commit: String,
    /// The compiler's own line about itself.
    pub compiler: String,
}

/// The SHA-256 of `bytes`, in lower-case hexadecimal.
#[must_use]
pub fn sha256(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        // Writing to a `String` cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The manifest of `entries`, in their order.
#[must_use]
pub fn write(identity: &Identity, entries: &[Entry]) -> String {
    let mut text = format!(
        "# {}\n# Source: commit {}\n# Compiler: {}\n\
         # Below, the SHA-256 of every other file. A checksum shows a damaged file, not a forged one.\n",
        identity.release, identity.commit, identity.compiler
    );
    for entry in entries {
        let _ = writeln!(text, "{}  {}", sha256(&entry.bytes), entry.name);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_is_its_release_and_a_line_for_each_file() {
        let identity = Identity {
            release: "The system 1.2.3, build 0".into(),
            commit: "0123".into(),
            compiler: "rustc 9".into(),
        };
        let entries = [Entry {
            name: "a/b".into(),
            bytes: b"abc".into(),
            executable: false,
        }];
        // FIPS 180-4's example for "abc".
        assert_eq!(
            write(&identity, &entries),
            "# The system 1.2.3, build 0\n# Source: commit 0123\n# Compiler: rustc 9\n\
             # Below, the SHA-256 of every other file. A checksum shows a damaged file, not a forged one.\n\
             ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a/b\n"
        );
    }
}
