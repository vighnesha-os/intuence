//! The ZIP file (PKWARE's APPNOTE 6.3.10, sections named below), as one function of its entries.
//!
//! Every file is stored as it is (compression method 0, §4.1.7), with one fixed time, in the
//! order given. So two hosts write the same bytes, and a tester needs nothing but what their
//! system already unpacks ZIP files with.
//!
//! [`write`] refuses a name that some system would unpack elsewhere than another: see
//! [`check_name`].

use std::collections::BTreeSet;
use std::fmt;

/// One file of the ZIP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its name, with `/` between folders.
    pub name: String,
    /// What it holds.
    pub bytes: Vec<u8>,
    /// Whether a person starts it: unpacked with the execute bit, where a system has one.
    pub executable: bool,
}

/// Why a ZIP was not written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is no file to write.
    Empty,
    /// This name is not the same file on every system.
    Name(String, &'static str),
    /// Two names are one file where upper and lower case are the same, or one is the other's
    /// folder.
    SameName(String, String),
    /// The ZIP would need the format's 64-bit extension, which this writer does not have.
    TooLarge,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a ZIP of no file"),
            Self::Name(name, why) => write!(f, "{name:?} cannot be a name in the ZIP: {why}"),
            Self::SameName(a, b) => write!(f, "{a:?} and {b:?} are one name on some systems"),
            Self::TooLarge => f.write_str("the ZIP would need the 64-bit extension"),
        }
    }
}

impl std::error::Error for Error {}

/// §4.3.7, §4.3.12 and §4.3.16: the three records' signatures.
const LOCAL: u32 = 0x0403_4B50;
const CENTRAL: u32 = 0x0201_4B50;
const END: u32 = 0x0605_4B50;
/// §4.4.2: attributes as UNIX has them (3), written to version 6.3 of the format.
const MADE_BY: u16 = 3 << 8 | 63;
/// §4.4.3.2: 1.0, since nothing here is compressed, encrypted, a folder or 64-bit.
const NEEDED: u16 = 10;
/// §4.4.6: the MS-DOS form. ECMA-107 §11.3.6 gives it: years from 1980 times 512, the month
/// times 32, the day. 1 January 1980 is the first day it has.
const DATE: u16 = 1 << 5 | 1;
const TIME: u16 = 0;

/// The external attributes (§4.4.15 leaves them to the system §4.4.2 names): on UNIX, the mode in
/// the upper half, a regular file that its owner writes and everybody reads.
fn attributes(executable: bool) -> u32 {
    (if executable { 0o100_755 } else { 0o100_644 }) << 16
}

/// CRC-32 (§4.4.7: reflected, all ones before and after), one table entry.
const fn crc_step(mut value: u32) -> u32 {
    let mut bit = 0;
    while bit < 8 {
        value = if value & 1 == 1 {
            0xEDB8_8320 ^ value >> 1
        } else {
            value >> 1
        };
        bit += 1;
    }
    value
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = crc_step(i as u32);
        i += 1;
    }
    table
};

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, &byte| {
        CRC_TABLE[usize::from(crc as u8 ^ byte)] ^ crc >> 8
    })
}

/// Names Windows gives to devices, in every folder and whatever follows the first dot.
const DEVICES: &[&str] = &["con", "prn", "aux", "nul", "com", "lpt"];

/// Whether `name` is the same file, in the folder the ZIP is unpacked into, on every system.
///
/// # Errors
///
/// [`Error::Name`], for a name that is empty, starts at the disk's root, leaves the folder, or
/// holds what some system refuses or changes: anything but letters, digits, `-`, `_` and `.`, a
/// part that ends with a dot, or one of Windows' device names.
pub fn check_name(name: &str) -> Result<(), Error> {
    let refuse = |why| Err(Error::Name(name.into(), why));
    if name.len() > 100 {
        return refuse("it is longer than 100 bytes");
    }
    for part in name.split('/') {
        if part.is_empty() {
            return refuse("a part of it is empty");
        }
        if !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return refuse("it holds more than letters, digits, '-', '_' and '.'");
        }
        if part.starts_with('.') || part.ends_with('.') {
            return refuse("a part of it starts or ends with a dot");
        }
        let stem = part.split('.').next().unwrap_or(part).to_ascii_lowercase();
        if DEVICES.contains(&stem.trim_end_matches(|c: char| c.is_ascii_digit())) {
            return refuse("Windows gives that name to a device");
        }
    }
    Ok(())
}

/// The ZIP file of `entries`, in their order.
///
/// # Errors
///
/// [`Error`].
pub fn write(entries: &[Entry]) -> Result<Vec<u8>, Error> {
    check_names(entries)?;
    let mut zip = Vec::new();
    let mut directory = Vec::new();
    for entry in entries {
        let offset = small(zip.len())?;
        let mut common = Vec::new();
        // The fields the local header and the central one share (§4.3.7, §4.3.12). Flags 0: the
        // sizes and the CRC are in the local header, and the names are ASCII (§4.4.4, bit 11).
        for field in [NEEDED, 0, 0, TIME, DATE] {
            common.extend(field.to_le_bytes());
        }
        let size = small(entry.bytes.len())?;
        for field in [crc32(&entry.bytes), size, size] {
            common.extend(field.to_le_bytes());
        }
        // `check_name` bounds the name's length. No extra field.
        common.extend((entry.name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());

        zip.extend(LOCAL.to_le_bytes());
        zip.extend(&common);
        zip.extend(entry.name.as_bytes());
        zip.extend(&entry.bytes);

        directory.extend(CENTRAL.to_le_bytes());
        directory.extend(MADE_BY.to_le_bytes());
        directory.extend(&common);
        // No comment, the one disk, no internal attribute.
        directory.extend([0; 6]);
        directory.extend(attributes(entry.executable).to_le_bytes());
        directory.extend(offset.to_le_bytes());
        directory.extend(entry.name.as_bytes());
    }
    let offset = small(zip.len())?;
    let size = small(directory.len())?;
    let count = u16::try_from(entries.len())
        .ok()
        .filter(|&n| n != u16::MAX)
        .ok_or(Error::TooLarge)?;
    zip.extend(directory);
    zip.extend(END.to_le_bytes());
    // The one disk, twice.
    zip.extend([0; 4]);
    for _ in 0..2 {
        zip.extend(count.to_le_bytes());
    }
    zip.extend(size.to_le_bytes());
    zip.extend(offset.to_le_bytes());
    // No comment.
    zip.extend([0; 2]);
    Ok(zip)
}

/// `size` in a 32-bit field. All ones would mean the 64-bit extension (§4.4.1.4).
fn small(size: usize) -> Result<u32, Error> {
    u32::try_from(size)
        .ok()
        .filter(|&n| n != u32::MAX)
        .ok_or(Error::TooLarge)
}

/// Every name by itself, and each against the others.
fn check_names(entries: &[Entry]) -> Result<(), Error> {
    if entries.is_empty() {
        return Err(Error::Empty);
    }
    let mut files = BTreeSet::new();
    let mut folders = BTreeSet::new();
    for entry in entries {
        check_name(&entry.name)?;
        let lower = entry.name.to_ascii_lowercase();
        for (at, _) in lower.match_indices('/') {
            folders.insert(lower[..at].to_string());
        }
        if !files.insert(lower.clone()) {
            return Err(Error::SameName(entry.name.clone(), lower));
        }
    }
    match files.intersection(&folders).next() {
        Some(both) => Err(Error::SameName(both.clone(), format!("{both}/"))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, bytes: &[u8], executable: bool) -> Entry {
        Entry {
            name: name.into(),
            bytes: bytes.into(),
            executable,
        }
    }

    /// The whole file of one entry, written out field by field from APPNOTE §4.3.7, §4.3.12 and
    /// §4.3.16, and not by the code under test.
    #[test]
    fn a_zip_of_one_file_is_these_bytes() {
        // The CRC-32 of "123456789", the polynomial's usual check value.
        let crc = [0x26, 0x39, 0xF4, 0xCB];
        let mut expected = Vec::new();
        expected.extend(b"PK\x03\x04\x0A\x00\x00\x00\x00\x00\x00\x00\x21\x00");
        expected.extend(crc);
        expected.extend(b"\x09\x00\x00\x00\x09\x00\x00\x00\x03\x00\x00\x00");
        expected.extend(b"a/b123456789");
        let directory = expected.len();
        assert_eq!(directory, 42);
        expected.extend(b"PK\x01\x02\x3F\x03\x0A\x00\x00\x00\x00\x00\x00\x00\x21\x00");
        expected.extend(crc);
        expected.extend(b"\x09\x00\x00\x00\x09\x00\x00\x00\x03\x00\x00\x00\x00\x00");
        expected.extend(b"\x00\x00\x00\x00");
        // 0o100755 = 0x81ED, in the upper half.
        expected.extend(b"\x00\x00\xED\x81\x00\x00\x00\x00a/b");
        assert_eq!(expected.len() - directory, 49);
        expected.extend(b"PK\x05\x06\x00\x00\x00\x00\x01\x00\x01\x00");
        expected.extend(b"\x31\x00\x00\x00\x2A\x00\x00\x00\x00\x00");
        assert_eq!(write(&[file("a/b", b"123456789", true)]), Ok(expected));
    }

    #[test]
    fn the_second_file_s_header_says_where_it_is() {
        let zip = write(&[file("one", b"1", false), file("two", b"", false)]).unwrap();
        let second = zip
            .windows(4)
            .rposition(|w| w == LOCAL.to_le_bytes())
            .unwrap();
        assert_eq!(second, 30 + 3 + 1);
        let central = zip
            .windows(4)
            .rposition(|w| w == CENTRAL.to_le_bytes())
            .unwrap();
        assert_eq!(
            zip[central + 42..central + 46],
            (second as u32).to_le_bytes()
        );
        // 0o100644 = 0x81A4: no execute bit.
        assert_eq!(zip[central + 38..central + 42], [0, 0, 0xA4, 0x81]);
    }

    #[test]
    fn the_same_files_give_the_same_bytes_and_another_order_others() {
        let (a, b) = (file("a", b"1", false), file("b", b"2", false));
        let zip = write(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(write(&[a.clone(), b.clone()]).unwrap(), zip);
        assert_ne!(write(&[b, a]).unwrap(), zip);
    }

    #[test]
    fn a_name_some_system_would_put_elsewhere_is_refused() {
        for name in [
            "",
            "/a",
            "a//b",
            "a/",
            "../a",
            "a/../b",
            ".hidden",
            "a.",
            "a b",
            "a\\b",
            "c:a",
            "name\u{e9}",
            "NUL",
            "nul.txt",
            "a/com1.log",
            "LPT9",
        ] {
            assert!(
                matches!(check_name(name), Err(Error::Name(refused, _)) if refused == name),
                "{name:?} was accepted"
            );
        }
        assert!(check_name(&"a".repeat(101)).is_err());
        for name in [
            "START-HERE.txt",
            "esp/EFI/BOOT/BOOTX64.EFI",
            "console",
            "a_1.b",
        ] {
            assert_eq!(check_name(name), Ok(()));
        }
    }

    #[test]
    fn names_that_are_one_name_somewhere_are_refused() {
        for (a, b) in [
            ("a", "a"),
            ("Read.txt", "READ.TXT"),
            ("x", "X/y"),
            ("p/q", "p/q/r"),
        ] {
            assert!(
                matches!(
                    write(&[file(a, b"", false), file(b, b"", false)]),
                    Err(Error::SameName(..))
                ),
                "{a:?} and {b:?}"
            );
        }
        assert_eq!(write(&[]), Err(Error::Empty));
    }

    #[test]
    fn a_size_the_32_bit_fields_cannot_hold_is_refused() {
        assert_eq!(small(u32::MAX as usize - 1), Ok(u32::MAX - 1));
        assert_eq!(small(u32::MAX as usize), Err(Error::TooLarge));
    }
}
