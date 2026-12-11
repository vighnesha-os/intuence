//! `cargo xtask package`: the package a tester downloads (TASKS item 253), built from the commit
//! that is checked out.
//!
//! The library `alpha_package` says what is in it. This file builds the loader and the alpha's
//! kernel, signs the kernel, reads the files and writes the ZIP below `target/package`. It uploads
//! nothing and gives the file to nobody: publishing is the owner's word alone.
//! `cargo xtask package-test` starts the package as a tester would (`package_test`).
//!
//! **The same bytes from every host.** The loader and the kernel are (`reproducible`). The kernel's
//! signature normally is not, because ML-DSA signs with fresh randomness. Here it signs with fixed
//! bytes in their place ([`FixedHedge`]). That weakens nothing: the key is the test key, whose
//! private half anyone can derive (`TEST_KEY_TRUSTED`).

use std::fs;
use std::path::{Path, PathBuf};

use alpha_package::contents::{self, Parts, RUN_FOLDER};
use alpha_package::download::{self, Published};
use alpha_package::launcher::Texts;
use alpha_package::manifest::{self, Identity};
use alpha_package::notices::{NOTICES, Notice};
use alpha_package::zip::Entry;

use crate::settings::Settings;
use crate::{
    BOOT_VERDICT, HALT_LINE, LATE_TIMER, Loader, Result, TEST_KEY_TRUSTED, TIMER_WRONG, alpha,
    disk, documents, lay_out_boot_partition, read_file, repo_root, sign_kernel, system, target_dir,
    test_keys, toolchain, write_atomically,
};

/// The name of the system in the package's file name and manifest.
const PRODUCT: &str = intuence_version::PUBLIC_NAME;

/// `cargo xtask package`: [`build`].
pub(crate) fn run() -> Result {
    build().map(|_| ())
}

/// A package that was built.
pub(crate) struct Package {
    /// The ZIP file.
    pub(crate) path: PathBuf,
    /// Its SHA-256.
    zip: String,
    /// The folder in it.
    pub(crate) name: String,
    /// Its files, named from that folder.
    pub(crate) files: Vec<Entry>,
}

impl Package {
    /// The package as it would be published at `address`.
    pub(crate) fn published(&self, address: String) -> Result<Published> {
        let list = self.files.iter().find(|file| file.name == manifest::NAME);
        Ok(Published {
            address,
            name: self.name.clone(),
            zip: self.zip.clone(),
            manifest: manifest::sha256(&list.ok_or("package: it has no list")?.bytes),
        })
    }

    /// Whether `folder` holds this package's files, as they were put in and nothing else, but for what is in
    /// the folder [`RUN_FOLDER`] and for `records`.
    pub(crate) fn is_in(&self, folder: &Path, records: &[&str]) -> Result {
        let mut found = files_below(folder)?;
        found.retain(|file| {
            !file.name.starts_with(&format!("{RUN_FOLDER}/"))
                && !records.contains(&file.name.as_str())
        });
        let mut names: Vec<&str> = self.files.iter().map(|file| file.name.as_str()).collect();
        names.sort_unstable();
        let shown: Vec<&str> = found.iter().map(|file| file.name.as_str()).collect();
        if shown != names {
            return Err(format!(
                "package-test: the folder has {shown:?}, and the package {names:?}"
            ));
        }
        for file in &self.files {
            let path = folder.join(&file.name);
            if read_file(&path)? != file.bytes {
                return Err(format!("package-test: {} has changed", file.name));
            }
            if system::executable(&path)?.is_some_and(|may| may != file.executable) {
                return Err(format!(
                    "package-test: {} {} be executable",
                    file.name,
                    if file.executable { "must" } else { "must not" }
                ));
            }
        }
        Ok(())
    }
}

/// What the package's start files say of this build.
pub(crate) fn texts() -> Texts {
    Texts {
        name: PRODUCT.into(),
        version: format!(
            "{}, build {}",
            intuence_version::VERSION,
            intuence_version::BUILD
        ),
        // The ones the first page has, so that the two cannot differ.
        limits: framekernel::alpha_page::limits()
            .map(String::from)
            .collect(),
        result: framekernel::alpha_page::RECORDED.into(),
        passed: format!(
            "all {} checks passed.",
            framekernel::bootproof::Proof::ALL.len()
        ),
        expected: framekernel::alpha_page::EXPECTED.into(),
        parts: framekernel::alpha_page::RECORDED_PARTS.into(),
        verdict: BOOT_VERDICT.into(),
        last_line: HALT_LINE.into(),
        late: LATE_TIMER.into(),
        timer_wrong: TIMER_WRONG.into(),
        too_little: framekernel::bootproof::TOO_LITTLE_MEMORY.into(),
        unmeasured: framekernel::alpha_page::RECORDED_UNMEASURED.into(),
        unmeasured_text: framekernel::alpha_page::UNMEASURED_TEXT
            .lines()
            .map(String::from)
            .collect(),
    }
}

/// Builds the package of the commit that is checked out, and prints its SHA-256 last.
pub(crate) fn build() -> Result<Package> {
    let root = repo_root();
    let commit = commit(&root)?;
    let toolchain = toolchain::toolchain()?;
    for notice in NOTICES {
        check_notice(notice, &toolchain.sysroot)?;
    }
    let parts = Parts {
        identity: Identity {
            release: format!(
                "{PRODUCT} {}, build {}, a development snapshot that is not for publication",
                intuence_version::VERSION,
                intuence_version::BUILD
            ),
            commit: commit.clone(),
            compiler: format!("rustc {}, commit {}", toolchain.krn.rustc, toolchain.commit),
        },
        texts: texts(),
        boot: boot_partition()?,
        test_disk: disk::image_with(disk::Variant::Marked),
        // The one file the kernel asks for, and not the folder: nothing uncommitted comes along.
        network: vec![file(
            "initramfs.tar",
            &root
                .join("framekernel")
                .join("assets")
                .join("initramfs.tar"),
        )?],
        licences: ["LICENSE-MIT", "LICENSE-APACHE"]
            .iter()
            .map(|name| file(name, &root.join(name)))
            .collect::<Result<_>>()?,
    };
    let name = contents::name(PRODUCT, intuence_version::VERSION, &commit);
    let zip = contents::write(&parts, &name).map_err(|e| e.to_string())?;
    let path = target_dir().join("package").join(format!("{name}.zip"));
    write_atomically(&path, &zip)?;
    let package = Package {
        path,
        zip: manifest::sha256(&zip),
        name,
        files: contents::files(&parts),
    };
    // For the page that publishes it, which is the owner's word alone: it has no address yet.
    let published = package.published(download::NO_ADDRESS.into())?;
    let lines = package.path.with_extension("lines.txt");
    write_atomically(&lines, published.text().as_bytes())?;
    println!(
        "xtask: package: the lines for its page: {}",
        lines.display()
    );
    println!(
        "xtask: package: {}'s SHA-256 {}",
        manifest::NAME,
        published.manifest
    );
    println!(
        "xtask: package: {} ({} bytes)",
        package.path.display(),
        zip.len()
    );
    println!("xtask: package: SHA-256 {}", package.zip);
    Ok(package)
}

/// The commit that is checked out. A package names the source it came from, so a tree whose
/// tracked files differ from that commit makes none, and neither does a copy that is no checkout.
fn commit(root: &Path) -> Result<String> {
    let said = |args: &[&str]| {
        documents::git(root, args)
            .and_then(|out| String::from_utf8(out).ok())
            .map(|text| text.trim().to_string())
            .ok_or_else(|| format!("package: `git {}` failed", args.join(" ")))
    };
    let changed = said(&["status", "--porcelain", "--untracked-files=no"])?;
    if !changed.is_empty() {
        return Err(format!(
            "package: these files differ from the commit that the package would name:\n{changed}"
        ));
    }
    said(&["rev-parse", "HEAD"])
}

/// That the notice in the package is the one the installed toolchain has.
fn check_notice(notice: &Notice, sysroot: &Path) -> Result {
    let theirs = sysroot.join(notice.source);
    if read_file(&theirs)? == notice.text.as_bytes() {
        return Ok(());
    }
    Err(format!(
        "package: the notice for {} is not the toolchain's {}: read what changed, then copy it",
        notice.subject,
        theirs.display()
    ))
}

/// The boot partition's files: the loader that starts signed kernels alone, and the kernel that
/// shows its pages to a person (`alpha`).
fn boot_partition() -> Result<Vec<Entry>> {
    // The check that the loader trusts the test key, as every boot test makes it.
    test_keys()?;
    let key = vnbf_pack::HostKey::from_test_seed(TEST_KEY_TRUSTED, Box::new(FixedHedge));
    let kernel = sign_kernel(&alpha::build_unsigned()?, &key, "KERNEL.package.VNBF")?;
    let esp = target_dir().join("package").join("boot");
    // The machine's shape does not matter here: only the boot tests' planted tables do.
    lay_out_boot_partition(&esp, &kernel, Loader::Verifying, &Settings::default())?;
    files_below(&esp)
}

/// Fixed bytes where ML-DSA signs with random ones (FIPS 204's `rnd`). For the test key alone.
struct FixedHedge;

impl vnbf_pack::Random for FixedHedge {
    fn fill(&mut self, out: &mut [u8]) -> std::result::Result<(), vnbf_pack::RandomError> {
        out.fill(0xA5);
        Ok(())
    }
}

fn file(name: &str, path: &Path) -> Result<Entry> {
    Ok(Entry {
        name: name.into(),
        bytes: read_file(path)?,
        executable: false,
    })
}

/// Every file below `folder`, by its name from there, in the names' order. Anything that is
/// neither a file nor a folder is refused: a link would put another file's bytes in the package.
pub(crate) fn files_below(folder: &Path) -> Result<Vec<Entry>> {
    let mut files = Vec::new();
    let mut folders = vec![(String::new(), PathBuf::from(folder))];
    while let Some((before, folder)) = folders.pop() {
        let unreadable = |e: std::io::Error| format!("{}: {e}", folder.display());
        for item in fs::read_dir(&folder).map_err(unreadable)? {
            let item = item.map_err(unreadable)?;
            let path = item.path();
            let kind = item.file_type().map_err(unreadable)?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| format!("package: a name that is not text: {}", path.display()))?;
            if kind.is_dir() {
                folders.push((format!("{before}{name}/"), path));
            } else if kind.is_file() {
                files.push(file(&format!("{before}{name}"), &path)?);
            } else {
                return Err(format!(
                    "package: not a file or a folder: {}",
                    path.display()
                ));
            }
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kernel's image may hold these crates beside first-party ones (`image`), so these are
    /// the ones whose notices the package must have.
    #[test]
    fn the_notices_are_for_the_crates_the_image_may_hold() {
        assert_eq!(
            alpha_package::notices::COVERED,
            crate::image::PREBUILT_CRATES
        );
    }

    /// A folder of its own for one test, removed with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("a folder to test in");
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_files_below_a_folder_are_in_the_order_of_their_names() {
        let folder = Folder::new("xtask-package-order");
        for name in ["b", "a/z", "a/b/c", "a-b"] {
            let path = folder.0.join(name);
            fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
            fs::write(path, name).expect("a file");
        }
        let files = files_below(&folder.0).expect("readable");
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["a-b", "a/b/c", "a/z", "b"]);
        assert!(
            files
                .iter()
                .all(|f| f.bytes == f.name.as_bytes() && !f.executable)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_below_the_folder_is_refused() {
        let folder = Folder::new("xtask-package-link");
        std::os::unix::fs::symlink("/etc/hosts", folder.0.join("hosts")).expect("a link");
        let error = files_below(&folder.0).expect_err("a link names a file outside");
        assert!(
            error.starts_with("package: not a file or a folder: "),
            "{error}"
        );
    }

    #[test]
    fn a_notice_that_is_not_the_toolchain_s_is_refused() {
        let sysroot = &toolchain::toolchain()
            .expect("the pinned toolchain")
            .sysroot;
        for notice in NOTICES {
            assert_eq!(check_notice(notice, sysroot), Ok(()));
            let other = Notice {
                text: "another text",
                ..*notice
            };
            assert!(check_notice(&other, sysroot).is_err());
        }
    }
}
