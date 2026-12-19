// Control K2 of TASKS item 358: a line outside the public index's folder. A draft that never merges.
//! The scratch copy of the tree that planted controls run in: `doctest-controls`' (TASKS item
//! 166) and `kani`'s (TASKS item 204).
//!
//! [`populate`] reads and writes each file, so that each copy's modification time is now's:
//! newer than any build in the scratch's own target directory, which an earlier run may have
//! left planted. `std::fs::copy` keeps a file's times on macOS, so a copy made with it can pass
//! for the tree a stale build was made from. [`restore`] rewrites a planted file as it was, and
//! its fresh time is what makes Cargo rebuild that crate, and the crates above it, for the next
//! control. So both runners rest only on Cargo rebuilding a crate whose source file is newer
//! than its last build, and not on how Cargo or Kani tells one build of a crate from another
//! (TASKS item 204; the review's R204-9).

use std::fs;
use std::path::{Path, PathBuf};

use crate::{Result, collect_files};

/// The files to copy from `root`, as paths from it: what Git tracks or would track (not ignored)
/// in a checkout; in a copy that is not one, every file outside hidden directories and `target/`,
/// and `.cargo/`'s. `who` names the caller in an error.
pub(crate) fn listed(root: &Path, who: &str) -> Result<Vec<PathBuf>> {
    let top = crate::documents::git(root, &["rev-parse", "--show-toplevel"])
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out).trim()));
    let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if top.is_some_and(|top| same(&top, root)) {
        let out = crate::documents::git(
            root,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ],
        )
        .ok_or_else(|| format!("{who}: `git ls-files` failed in a checkout"))?;
        let mut files = Vec::new();
        for name in out.split(|&b| b == 0).filter(|n| !n.is_empty()) {
            let name = std::str::from_utf8(name).map_err(|e| format!("a file name: {e}"))?;
            files.push(PathBuf::from(name));
        }
        return Ok(files);
    }
    let mut found = Vec::new();
    collect_files(root, &|_| false, &|_| true, &mut found).map_err(|e| format!("{who}: {e}"))?;
    let cargo = root.join(".cargo");
    if cargo.is_dir() {
        collect_files(&cargo, &|_| false, &|_| true, &mut found)
            .map_err(|e| format!("{who}: {e}"))?;
    }
    found
        .into_iter()
        .map(|file| {
            file.strip_prefix(root)
                .map(Path::to_path_buf)
                .map_err(|e| format!("{}: {e}", file.display()))
        })
        .collect()
}

/// Copies [`listed`]'s files from `root` into `scratch`, which it first removes, each read and
/// written, so that each copy's modification time is now's.
pub(crate) fn populate(root: &Path, scratch: &Path, who: &str) -> Result {
    if scratch.exists() {
        fs::remove_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    }
    let files = listed(root, who)?;
    if files.is_empty() {
        return Err(format!("{who}: no file to copy from {}", root.display()));
    }
    for relative in files {
        let from = root.join(&relative);
        if !from.is_file() {
            continue; // deleted in the working tree
        }
        let bytes = fs::read(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        let to = scratch.join(&relative);
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok(())
}

/// Rewrites each planted file as it was, with a fresh modification time, so that Cargo rebuilds
/// its crate for the next control.
pub(crate) fn restore(before: &[(PathBuf, String)]) -> Result {
    for (path, text) in before {
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target_dir;
    use std::process::Command;
    use std::time::{Duration, SystemTime};

    /// A directory of its own under the target directory, which Git ignores, so that it is not
    /// a checkout.
    fn fresh_dir(name: &str) -> PathBuf {
        let dir = target_dir().join(format!("scratch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn modified(path: &Path) -> SystemTime {
        fs::metadata(path).unwrap().modified().unwrap()
    }

    /// An hour before now, the time the tests give a file so that a fresh one is later on any
    /// file system's clock (the review's R204-3).
    fn hour_ago() -> SystemTime {
        SystemTime::now() - Duration::from_secs(3600)
    }

    fn set_modified(path: &Path, time: SystemTime) {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    /// A copy that is not a checkout is walked: its files and `.cargo/`'s, not its hidden
    /// directories' or `target/`'s.
    #[test]
    fn a_copy_that_is_not_a_checkout_is_walked() {
        let copy = fresh_dir("listed");
        for file in [
            "a.rs",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            ".hidden/b.rs",
            "target/c.rs",
        ] {
            let path = copy.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "x").unwrap();
        }
        let mut found = listed(&copy, "test").unwrap();
        found.sort();
        let _ = fs::remove_dir_all(&copy);
        assert_eq!(
            found,
            vec![
                PathBuf::from(".cargo/config.toml"),
                PathBuf::from("a.rs"),
                PathBuf::from("rust-toolchain.toml"),
            ]
        );
    }

    /// In a checkout, the copy holds what Git tracks or would track: a tracked file deleted in
    /// the working tree is skipped, an ignored one is left out, an untracked one is copied, and
    /// Git's own directory is not (the review's R204-1).
    #[test]
    fn a_checkout_s_files_are_copied() {
        let repo = fresh_dir("checkout");
        let scratch = fresh_dir("checkout-copy");
        fs::create_dir_all(&repo).unwrap();
        for (file, text) in [(".gitignore", "c.rs\n"), ("a.rs", "a"), ("b.rs", "b")] {
            fs::write(repo.join(file), text).unwrap();
        }
        let git = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .output()
                .is_ok_and(|out| out.status.success())
        };
        let made = (
            git(&["init", "-q"]),
            git(&["add", ".gitignore", "a.rs", "b.rs"]),
        );
        fs::write(repo.join("c.rs"), "ignored").unwrap();
        fs::write(repo.join("d.rs"), "untracked").unwrap();
        fs::remove_file(repo.join("b.rs")).unwrap();
        let copied = populate(&repo, &scratch, "test");
        let read = |file: &str| fs::read_to_string(scratch.join(file)).ok();
        let result = (
            made,
            copied,
            read(".gitignore"),
            read("a.rs"),
            read("b.rs"),
            read("c.rs"),
            read("d.rs"),
            scratch.join(".git").exists(),
        );
        let _ = fs::remove_dir_all(&repo);
        let _ = fs::remove_dir_all(&scratch);
        assert_eq!(
            result,
            (
                (true, true),
                Ok(()),
                Some("c.rs\n".to_string()),
                Some("a".to_string()),
                None,
                None,
                Some("untracked".to_string()),
                false,
            )
        );
    }

    /// Each copy holds its source's bytes and a modification time of the copy's start, even for
    /// a source an hour older (TASKS item 204: `std::fs::copy` keeps the hour on macOS). A second
    /// of slack allows for a file system that stamps times from a coarser clock. The scratch's
    /// earlier contents are gone. On Linux, `std::fs::copy` gives a new time too, so this test
    /// tells a copy that keeps times from one that does not only on macOS, where the controls'
    /// local runs are made, and not on CI's Linux runners (the review's R204-4).
    #[test]
    fn a_copy_is_exact_and_fresh() {
        let source = fresh_dir("source");
        let scratch = fresh_dir("copy");
        fs::create_dir_all(source.join("src")).unwrap();
        fs::create_dir_all(scratch.join("old")).unwrap();
        fs::write(scratch.join("old/left.rs"), "planted").unwrap();
        let hour_ago = hour_ago();
        for (file, bytes) in [
            ("a.rs", &b"fn a() {}\n"[..]),
            ("src/b.bin", &[0, 255, 7][..]),
        ] {
            let path = source.join(file);
            fs::write(&path, bytes).unwrap();
            set_modified(&path, hour_ago);
            assert!(modified(&path) <= hour_ago + Duration::from_secs(1));
        }
        let start = SystemTime::now() - Duration::from_secs(1);
        populate(&source, &scratch, "test").unwrap();
        let mut copied = listed(&scratch, "test").unwrap();
        copied.sort();
        let result = (
            copied,
            fs::read(scratch.join("a.rs")).unwrap(),
            fs::read(scratch.join("src/b.bin")).unwrap(),
            modified(&scratch.join("a.rs")) >= start,
            modified(&scratch.join("src/b.bin")) >= start,
        );
        let _ = fs::remove_dir_all(&source);
        let _ = fs::remove_dir_all(&scratch);
        assert_eq!(
            result,
            (
                vec![PathBuf::from("a.rs"), PathBuf::from("src/b.bin")],
                b"fn a() {}\n".to_vec(),
                vec![0, 255, 7],
                true,
                true,
            )
        );
    }

    /// A planted file, restored, holds its text before the plant, with a modification time later
    /// than the plant's: what makes Cargo rebuild it for the next control (TASKS item 204). The
    /// plant's time is set an hour back, so that no file system's clock can give both one time
    /// (the review's R204-3).
    #[test]
    fn a_restored_file_is_as_it_was_and_newer_than_its_plant() {
        let dir = fresh_dir("restore");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lib.rs");
        fs::write(&path, "pub fn f() -> u8 { 1 }\n").unwrap();
        let before = vec![(path.clone(), fs::read_to_string(&path).unwrap())];
        fs::write(&path, "pub fn f() -> u8 { 2 }\n").unwrap();
        set_modified(&path, hour_ago());
        let planted = modified(&path);
        restore(&before).unwrap();
        let result = (
            fs::read_to_string(&path).unwrap(),
            modified(&path) > planted,
        );
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(result, ("pub fn f() -> u8 { 1 }\n".to_string(), true));
    }
}
