//! A QEMU machine's arguments as data, with each file it uses left as a [`Place`].
//!
//! The same description then serves a boot test, which knows where its files are now, and a
//! package, whose files will be wherever a tester unpacks them.

/// A file or folder a machine uses, named by what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The UEFI firmware's code, which QEMU only reads.
    FirmwareCode,
    /// The firmware's variables, which the machine writes.
    FirmwareVariables,
    /// The folder QEMU presents as the disk the firmware boots from.
    BootPartition,
    /// The disk image the storage proofs read and write.
    TestDisk,
    /// The folder QEMU's own network serves files from, which it only reads.
    NetworkFiles,
    /// The processor-topology table some of the boot tests' machines give the firmware.
    ProcessorTable,
}

/// One argument of QEMU's command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Argument {
    /// An argument that names no file.
    Text(String),
    /// An option list whose last value is a file or folder: `before` ends with its `=` or `:`.
    Path {
        /// The options up to the path.
        before: &'static str,
        /// What the path is for.
        place: Place,
    },
}

impl Argument {
    /// The argument as QEMU takes it, where `path` says where each [`Place`] is.
    ///
    /// # Errors
    ///
    /// What `path` fails with.
    pub fn resolve<E>(&self, path: impl FnOnce(Place) -> Result<String, E>) -> Result<String, E> {
        match self {
            Self::Text(text) => Ok(text.clone()),
            Self::Path { before, place } => Ok(path_value(before, &path(*place)?)),
        }
    }
}

impl From<&str> for Argument {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for Argument {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// A QEMU option value that ends in a path (a `-drive` or `-netdev` value). QEMU option syntax
/// escapes a literal comma as ",,".
#[must_use]
pub fn path_value(options: &str, path: &str) -> String {
    format!("{options}{}", path.replace(',', ",,"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISK: Argument = Argument::Path {
        before: "if=none,format=raw,file=",
        place: Place::TestDisk,
    };

    #[test]
    fn a_comma_in_a_path_is_doubled_and_the_options_are_not() {
        let resolved = DISK.resolve(|place| {
            assert_eq!(place, Place::TestDisk);
            Ok::<_, ()>("/a,b/disk.img".into())
        });
        assert_eq!(
            resolved.as_deref(),
            Ok("if=none,format=raw,file=/a,,b/disk.img")
        );
    }

    #[test]
    fn a_text_argument_is_itself_and_asks_for_no_path() {
        let resolved = Argument::from("a,b").resolve(|_| Err("it asked for a path"));
        assert_eq!(resolved.as_deref(), Ok("a,b"));
    }

    #[test]
    fn a_place_that_is_not_there_is_the_caller_s_error() {
        assert_eq!(DISK.resolve(|_| Err("no disk")), Err("no disk"));
    }
}
