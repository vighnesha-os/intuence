//! `THIRD-PARTY.txt`: the notices of the code in the package that this project did not write.
//!
//! That code is the part of Rust's own library that the loader and the kernel link, and its
//! notices are named by the toolchain itself, in `share/doc/rust/COPYRIGHT-library.html` of Rust
//! 1.100.0. The texts are copies of the toolchain's files, and `cargo xtask package` compares
//! them with the installed toolchain's. No lawyer has looked at this list.

use std::fmt::Write as _;

/// The notices' name in the package.
pub const NAME: &str = "THIRD-PARTY.txt";

/// The crates this file has the notices for. `xtask` compares them with the crates that the gate
/// on the kernel's image lets it hold beside first-party ones.
pub const COVERED: &[&str] = &["core", "alloc", "compiler_builtins"];

/// One notice, as the toolchain has it.
#[derive(Debug)]
pub struct Notice {
    /// What it is for.
    pub subject: &'static str,
    /// Where the toolchain keeps it, below its own directory.
    pub source: &'static str,
    /// The notice itself.
    pub text: &'static str,
}

/// Every notice, in the file's order.
pub const NOTICES: &[Notice] = &[
    Notice {
        subject: "Rust's core and alloc, with the processor instructions of core::arch",
        source: "lib/rustlib/src/rust/library/stdarch/LICENSE-MIT",
        text: include_str!("../notices/rust-stdarch.txt"),
    },
    Notice {
        subject: "core::simd, a part of Rust's core",
        source: "lib/rustlib/src/rust/library/portable-simd/LICENSE-MIT",
        text: include_str!("../notices/rust-portable-simd.txt"),
    },
    Notice {
        subject: "Rust's compiler-builtins and libm",
        source: "lib/rustlib/src/rust/library/compiler-builtins/LICENSE.txt",
        text: include_str!("../notices/rust-compiler-builtins.txt"),
    },
    Notice {
        subject: "the Unicode data in Rust's core",
        source: "share/doc/rust/licenses/Unicode-3.0.txt",
        text: include_str!("../notices/unicode-3.0.txt"),
    },
];

/// The whole file.
#[must_use]
pub fn write() -> String {
    let mut text = String::from(
        "Code in this package that its project did not write\n\
         \n\
         The loader and the kernel hold compiled parts of Rust's own library, at the\n\
         version that MANIFEST.txt names. Rust's project offers its library under the MIT\n\
         licence or the Apache licence 2.0, and this package uses it under the MIT licence.\n\
         Some parts have other terms. Every notice is below, as the Rust project ships it.\n\
         QEMU and its firmware are not in this package.\n",
    );
    for notice in NOTICES {
        let line = "-".repeat(78);
        // Writing to a `String` cannot fail.
        let _ = write!(
            text,
            "\n{line}\nFor {}:\n{line}\n\n{}\n",
            notice.subject,
            notice.text.trim_end()
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_holds_every_notice_whole() {
        let file = write();
        for notice in NOTICES {
            assert!(file.contains(notice.text.trim_end()), "{}", notice.source);
            assert!(file.contains(notice.subject), "{}", notice.source);
        }
        for said in [
            "Copyright (c) 2017 The Rust Project Developers",
            "Copyright (c) 2020 The Rust Project Developers",
            "LLVM Exceptions to the Apache 2.0 License",
            "UNICODE LICENSE V3",
        ] {
            assert!(file.contains(said), "{said}");
        }
    }
}
