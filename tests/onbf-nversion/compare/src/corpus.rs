//! The corpus (VERDICT.md §7): the fuzz seeds, the files `corpus/INDEX` lists, and the images the
//! build writes. Every file is read as data; nothing here interprets it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Input;

/// The repository's root, from this crate's place in it.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The fuzz seeds TASKS item 144 committed, each directory read in one mode (VERDICT.md §7).
pub const SEED_DIRS: [(&str, &str); 4] = [
    ("tests/fuzz/seeds/onbf_image", "image"),
    ("tests/fuzz/seeds/loader_place", "image"),
    ("tests/fuzz/seeds/ocbor", "manifest-6"),
    ("tests/fuzz/seeds/signature", "sigblock"),
];

fn files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.is_file() {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The seeds: every file of each directory of [`SEED_DIRS`].
pub fn seeds(root: &Path) -> Result<Vec<Input>, String> {
    let mut out = Vec::new();
    for (dir, mode) in SEED_DIRS {
        for path in files(&root.join(dir))? {
            let name = format!(
                "{dir}/{}",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("?")
            );
            out.push(Input {
                name,
                source: "seed",
                mode: mode.to_owned(),
                bytes: read(&path)?,
            });
        }
    }
    Ok(out)
}

/// The files `corpus/INDEX` lists, `<mode> <path>` a line, if the index exists (the first side's
/// session writes it; contract Q4).
pub fn index(root: &Path) -> Result<Vec<Input>, String> {
    let dir = root.join("tests/onbf-nversion/corpus");
    let index = dir.join("INDEX");
    if !index.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&index).map_err(|e| format!("{}: {e}", index.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (mode, path) = line
            .split_once(' ')
            .ok_or_else(|| format!("corpus/INDEX line {}: `{line}`", n + 1))?;
        if path.contains("..") || path.starts_with('/') {
            return Err(format!(
                "corpus/INDEX line {}: a path outside corpus/",
                n + 1
            ));
        }
        out.push(Input {
            name: format!("corpus/{path}"),
            source: "corpus",
            mode: mode.to_owned(),
            bytes: read(&dir.join(path))?,
        });
    }
    Ok(out)
}

/// "Content n" (VERDICT.md §7): `n` bytes, byte `i` being `(i + n) mod 251`.
pub fn content(n: usize) -> Vec<u8> {
    (0..n).map(|i| ((i % 251 + n % 251) % 251) as u8).collect()
}

/// The Merkle inputs `corpus/merkle-generated` lists by size, one a line, if the file exists
/// (VERDICT.md §7; the first side's session writes it).
pub fn merkle_generated(root: &Path) -> Result<Vec<Input>, String> {
    let path = root.join("tests/onbf-nversion/corpus/merkle-generated");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (k, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let n: usize = line
            .parse()
            .map_err(|_| format!("corpus/merkle-generated line {}: `{line}`", k + 1))?;
        out.push(Input {
            name: format!("corpus/merkle-generated/{n}"),
            source: "corpus",
            mode: "merkle".to_owned(),
            bytes: content(n),
        });
    }
    Ok(out)
}

/// Every `*.onbf` or `*.ONBF` file directly in `dir` or one level below it, in `image` mode: the
/// images the build writes, which are never committed (the coordinating session's Q4 ruling).
pub fn images(dir: &Path) -> Result<Vec<Input>, String> {
    let mut paths = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            dirs.push(path);
        }
    }
    for d in dirs {
        for path in files(&d)? {
            let is_onbf = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("onbf"));
            if is_onbf {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let rel = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .display()
            .to_string();
        out.push(Input {
            name: format!("build/{rel}"),
            source: "build",
            mode: "image".to_owned(),
            bytes: read(&path)?,
        });
    }
    Ok(out)
}
