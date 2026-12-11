//! What `package.yml`'s two lists of paths must name (TASKS item 306, from TASKS item 287's
//! finding C287-C1; TASKS item 293).
//!
//! A pull request starts the package on every host only if it changes a file the lists name. So
//! they must name everything the package is made from, and this test derives most of that, so that
//! the lists cannot fall behind:
//!
//! - **Every crate an image of the package is built from,** by Cargo's own account
//!   ([`image_inputs::tree_of`], the image-graph gate's own query): the loader, the kernel, and the
//!   programs the kernel carries in its image ([`image_inputs::images`]). The carried programs are
//!   not linked into the kernel, but their bytes are inside `KERNEL.VNBF`. Then every crate the
//!   build side's own crates are built from ([`BUILDERS`]).
//! - **What the images' crates take from outside their own directories:** each `include!`,
//!   `include_str!`, `include_bytes!` and `#[path]` whose literal path leaves the crate's
//!   directory. An argument that is not a literal fails and names itself, unless [`GENERATED`]
//!   says why what it names is covered: a person decides, and nothing passes in silence.
//! - **By name:** the files that are no crate's ([`NAMED`]), and the build side ([`BUILD`]).
//!
//! The coordinating session ruled this scope on 2026-12-11. Two parts depart from the item's
//! letter, not from its aim: the carried programs, which its words ("link") leave out, and
//! `cargo tree` in place of `cargo metadata`'s graph. `cargo metadata` gives the packages'
//! directories here.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use crate::{image_inputs, repo_root};

/// The workflow whose lists this holds.
const WORKFLOW: &str = ".github/workflows/package.yml";

/// The packages `cargo xtask package` calls in its own process to make the package from the
/// images. What each is built from is derived as an image's is, for the host.
const BUILDERS: &[&str] = &["vnbf-pack", "vidl", "alpha-package"];

/// Files that are no crate's, which the images are made with.
const NAMED: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "the workspace's manifest: its members, its profiles and its shared dependencies",
    ),
    (
        "Cargo.lock",
        "the version of every crate an image is built from",
    ),
    (
        ".cargo/config.toml",
        "the kernel's link arguments and the linker's fixed line",
    ),
    (
        ".cargo/userspace.toml",
        "the flags of the ring-3 builds, the programs the kernel carries among them",
    ),
    (
        "sdk/interfaces/system.kernel.iface",
        "the definition the carried programs' stubs and client are generated from",
    ),
    (
        "rust-toolchain.toml",
        "the compiler that builds every image",
    ),
    (
        "intuence-version.toml",
        "the release's identity, which `runtime/version` reads from outside its directory",
    ),
];

/// The build side, by name (the coordinating session's ruling (b) of 2026-12-11): the crates and
/// `xtask`'s files that make the package from the images. A directory ends in `/`.
const BUILD: &[(&str, &str)] = &[
    (
        "developer-tools/vnbf-pack/",
        "packs and signs the kernel, and writes the carried programs' descriptions",
    ),
    (
        "developer-tools/vnbf-sign/",
        "the signing `vnbf-pack` calls",
    ),
    (
        "developer-tools/vidl/",
        "generates system.kernel's stubs and client",
    ),
    (
        "developer-tools/alpha-package/",
        "says what is in the package, and writes it",
    ),
    (
        "developer-tools/xtask/src/main.rs",
        "builds the loader and the kernel, packs and signs the kernel, and lays out the boot partition",
    ),
    ("developer-tools/xtask/src/package.rs", "builds the package"),
    ("developer-tools/xtask/src/alpha.rs", "the alpha's kernel"),
    (
        "developer-tools/xtask/src/stack_overflow.rs",
        "builds and packs the kernel the alpha's is signed from",
    ),
    (
        "developer-tools/xtask/src/bench.rs",
        "looks for the build's own text in that kernel",
    ),
    (
        "developer-tools/xtask/src/ring3.rs",
        "builds the programs the kernel carries",
    ),
    (
        "developer-tools/xtask/src/interfaces.rs",
        "compiles system.kernel's definition for them",
    ),
    (
        "developer-tools/xtask/src/image_inputs.rs",
        "links the kernel again if its linker's line is not the fixed one",
    ),
    (
        "developer-tools/xtask/src/toolchain.rs",
        "the compiler's arguments for the images, the alpha's among them",
    ),
    (
        "developer-tools/xtask/src/disk.rs",
        "the package's test disk",
    ),
    (
        "developer-tools/xtask/src/documents.rs",
        "reads the commit the package names",
    ),
    (
        "developer-tools/xtask/src/settings.rs",
        "the machine's settings, whose defaults lay out the boot partition",
    ),
    (
        "developer-tools/xtask/src/system.rs",
        "reads each file's mode for the package",
    ),
    (
        "developer-tools/xtask/src/system/",
        "the same, for each kind of host",
    ),
];

/// What an `include!` may name in place of a literal path: a variable `cargo xtask` sets to a
/// directory it writes during the build, the files that may read it, and why what is written
/// there is covered.
const GENERATED: &[(&str, &[&str], &str)] = &[
    (
        "INTUENCE_CARRIED_PROGRAMS",
        &[
            "framekernel/src/core_image.rs",
            "framekernel/src/program.rs",
        ],
        "the descriptions `vnbf-pack` writes of `system.core` and of each program the kernel \
         carries, which `ring3.rs` builds from crates derived here, with `.cargo/userspace.toml` \
         and `system.kernel.iface`",
    ),
    (
        "INTUENCE_CORE_STUBS",
        &["runtime/core/src/lib.rs"],
        "system.kernel's stubs, which `vidl` generates through `interfaces.rs` from \
         `system.kernel.iface`",
    ),
    (
        "INTUENCE_KERNEL_CLIENT",
        &["runtime/kernel-client/src/lib.rs"],
        "system.kernel's client, generated the same way",
    ),
];

/// The folders of a crate that hold targets no image is built from: Cargo's integration tests,
/// benchmarks and examples.
const NOT_IN_IMAGES: &[&str] = &["tests", "benches", "examples"];

/// `package.yml`'s two lists of paths, `pull_request`'s and then `push`'s, as written.
pub(super) fn lists(workflow: &str) -> Vec<Vec<&str>> {
    workflow
        .split("    paths:\n")
        .skip(1)
        .map(|list| {
            list.lines()
                .map_while(|line| line.strip_prefix("      - "))
                .collect()
        })
        .collect()
}

/// One path the lists must cover, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    /// From the repository's root, with `/` between its parts.
    path: String,
    /// A directory, which only an entry ending in `/**` covers; or one file.
    directory: bool,
    why: String,
}

impl Wanted {
    fn file(path: &str, why: &str) -> Wanted {
        Wanted {
            path: path.to_string(),
            directory: false,
            why: why.to_string(),
        }
    }

    fn folder(path: &str, why: &str) -> Wanted {
        Wanted {
            path: path.to_string(),
            directory: true,
            why: why.to_string(),
        }
    }
}

/// Whether `entry`, one line of a list, covers `wanted` as GitHub reads a path filter: `X/**`
/// covers `X` and everything below it, and any other entry covers the one file it matches, a `*`
/// standing for any characters but `/`.
fn covers(entry: &str, wanted: &Wanted) -> bool {
    if let Some(folder) = entry.strip_suffix("/**") {
        return wanted.path == folder
            || wanted
                .path
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'));
    }
    !wanted.directory && matches(entry, &wanted.path)
}

/// Whether `path` matches `pattern`, whose `*` stands for any characters but `/`.
fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == path,
        Some((head, tail)) => path.strip_prefix(head).is_some_and(|rest| {
            rest.char_indices()
                .map(|(at, _)| at)
                .chain([rest.len()])
                .take_while(|&at| !rest[..at].contains('/'))
                .any(|at| matches(tail, &rest[at..]))
        }),
    }
}

/// Each of `wanted` that no entry of `list` covers.
fn uncovered<'a>(list: &[&str], wanted: &'a [Wanted]) -> Vec<&'a Wanted> {
    wanted
        .iter()
        .filter(|wanted| !list.iter().any(|entry| covers(entry, wanted)))
        .collect()
}

/// What a macro or attribute is given.
#[derive(Debug, PartialEq, Eq)]
enum Named {
    /// A plain string literal, with no escape in it.
    Literal(String),
    /// Anything else, with the variables its `env!` calls name.
    Computed(Vec<String>),
}

/// The macros that take a file's path.
const MACROS: &[&str] = &["include!(", "include_str!(", "include_bytes!("];

/// Each place `source` names another file: its line, from 1, the macro or attribute, and what it
/// is given. A line whose text begins with `//` is a comment and is passed over.
fn named_in(source: &str) -> Vec<(usize, &'static str, Named)> {
    let text: String = source
        .split_inclusive('\n')
        .map(|line| {
            if !line.trim_start().starts_with("//") {
                line
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            }
        })
        .collect();
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    let mut found = Vec::new();
    for &form in MACROS {
        for (at, _) in text.match_indices(form) {
            let joined = text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
            if !joined {
                let name = &form[..form.len() - 1];
                found.push((at, line_of(at), name, argument(&text[at + form.len()..])));
            }
        }
    }
    for (at, _) in text.match_indices("#[path") {
        if let Some(rest) = text[at + "#[path".len()..].trim_start().strip_prefix('=') {
            found.push((at, line_of(at), "#[path]", argument(rest)));
        }
    }
    found.sort_by_key(|(at, ..)| *at);
    found
        .into_iter()
        .map(|(_, line, form, named)| (line, form, named))
        .collect()
}

/// What a macro or attribute is given: `rest` is its text from just after its `(` or `=`.
fn argument(rest: &str) -> Named {
    let rest = rest.trim_start();
    if let Some((value, after)) = rest.strip_prefix('"').and_then(|text| text.split_once('"')) {
        let after = after.trim_start();
        if !value.contains('\\') && after.starts_with([')', ']', ',']) {
            return Named::Literal(value.to_string());
        }
    }
    let inside = &rest[..closing(rest).unwrap_or(rest.len())];
    let variables = inside
        .match_indices("env!(")
        .filter_map(|(at, form)| {
            let after = inside[at + form.len()..].trim_start().strip_prefix('"')?;
            after.split_once('"').map(|(name, _)| name.to_string())
        })
        .collect();
    Named::Computed(variables)
}

/// Where the bracket open before `text` closes: the first `)` or `]` at depth zero, outside
/// string literals.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    let mut quoted = false;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' | '[' => depth += 1,
            ')' | ']' if depth == 0 => return Some(at),
            ')' | ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where a literal path a source file names leads, from the repository's root: from the file's
/// own directory, as `include!`, `include_str!`, `include_bytes!` and a `#[path]` outside an
/// inline module read it. `Ok(None)` for a path with no `..` in it, which cannot leave that
/// directory.
fn leads_to(file: &str, path: &str) -> Result<Option<String>, String> {
    if Path::new(path).has_root() {
        return Err(format!("`{path}` is an absolute path"));
    }
    if !Path::new(path)
        .components()
        .any(|part| part == Component::ParentDir)
    {
        return Ok(None);
    }
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("`{path}` leaves the repository"));
                }
            }
            part => parts.push(part),
        }
    }
    Ok(Some(parts.join("/")))
}

/// What one source file of crate `folder` takes from outside it, and what cannot be read. `file`
/// is its path from the repository's root; `is_file` says whether a path from there is a file;
/// `used` gathers each variable of [`GENERATED`] and the file that reads it.
fn read_source(
    folder: &str,
    file: &str,
    source: &str,
    generated: &[(&str, &[&str], &str)],
    used: &mut BTreeSet<(String, String)>,
    is_file: &dyn Fn(&str) -> bool,
) -> (Vec<Wanted>, Vec<String>) {
    let mut wanted = Vec::new();
    let mut problems = Vec::new();
    for (line, form, named) in named_in(source) {
        match named {
            Named::Literal(path) => match leads_to(file, &path) {
                Ok(None) => {}
                Ok(Some(to)) if !is_file(&to) => problems.push(format!(
                    "{file}:{line}: `{form}` names `{path}`, read as {to}, which is not a file. \
                     A `#[path]` inside an inline module is read from a folder below; give the \
                     path from the file's own folder, or say here where it leads"
                )),
                Ok(Some(to)) => {
                    let inside = to
                        .strip_prefix(folder)
                        .is_some_and(|rest| rest.starts_with('/'));
                    if !inside {
                        let why = format!("{file}:{line} names it with `{form}`");
                        wanted.push(Wanted::file(&to, &why));
                    }
                }
                Err(e) => problems.push(format!("{file}:{line}: `{form}`: {e}")),
            },
            Named::Computed(variables) => {
                let decided = !variables.is_empty()
                    && variables.iter().all(|variable| {
                        generated.iter().any(|(name, files, _)| {
                            *name == variable.as_str() && files.contains(&file)
                        })
                    });
                if decided {
                    for variable in variables {
                        used.insert((variable, file.to_string()));
                    }
                } else {
                    problems.push(format!(
                        "{file}:{line}: `{form}` is given a path that is not a literal (variables \
                         named: {variables:?}). Decide what it names: add the variable and this \
                         file to GENERATED with why that is covered, or give a literal path"
                    ));
                }
            }
        }
    }
    (wanted, problems)
}

/// What the lists must cover, derived from this repository, and what could not be read.
#[derive(Debug)]
struct Derived {
    wanted: Vec<Wanted>,
    problems: Vec<String>,
}

/// Every `.rs` file below `folder`, leaving out folders whose names begin with `.` and `target`.
fn rust_files(folder: &Path, into: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|e| format!("{}: {e}", folder.display()))?
            .path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            if !name.starts_with('.') && name != "target" {
                rust_files(&path, into)?;
            }
        } else if name.ends_with(".rs") {
            into.push(path);
        }
    }
    Ok(())
}

/// [`Derived`], from `cargo metadata`, `cargo tree` and the sources of the crates the images are
/// built from.
fn derive() -> Result<Derived, String> {
    let root = repo_root();
    let relative = |path: &Path| -> Result<String, String> {
        let part = path
            .strip_prefix(&root)
            .map_err(|_| format!("{} is not below {}", path.display(), root.display()))?;
        let parts: Vec<String> = part
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        Ok(parts.join("/"))
    };
    let packages = image_inputs::package_directories(&image_inputs::workspace_metadata()?)?;
    let builds = image_inputs::images()
        .into_iter()
        .map(|(label, package, target)| (label, package, Some(target)))
        .chain(BUILDERS.iter().map(|&package| {
            let label = format!("`{package}`, which makes the package from the images,");
            (label, package, None)
        }));
    // Each crate's folder, why it is wanted, and whether an image is built from it. Only those
    // crates' sources are read: the build side's are named whole, and its two signing crates are
    // not opened (the coordinating session's ruling of 2026-12-11).
    let mut crates: BTreeMap<String, (PathBuf, String, bool)> = BTreeMap::new();
    for (label, package, target) in builds {
        let tree = image_inputs::tree_of(package, target)?;
        let mut named = false;
        for line in tree.lines().filter(|line| !line.trim().is_empty()) {
            let (name, folder) = image_inputs::tree_package(line)?;
            named |= name == package;
            let why = format!("{label} is built from it");
            let entry = crates
                .entry(relative(&folder)?)
                .or_insert((folder, why, false));
            entry.2 |= target.is_some();
        }
        if !named {
            return Err(format!(
                "cargo tree for {package} does not name {package}: this test cannot read it"
            ));
        }
    }
    let mut wanted: Vec<Wanted> = crates
        .iter()
        .map(|(path, (_, why, _))| Wanted::folder(path, why))
        .collect();
    let mut problems = Vec::new();
    let mut used = BTreeSet::new();
    let is_file = |path: &str| root.join(path).is_file();
    for (folder, (absolute, _, image)) in &crates {
        if !image {
            continue;
        }
        let mut files = Vec::new();
        rust_files(absolute, &mut files)?;
        files.sort();
        for path in files {
            if image_inputs::owner(&path, &packages) != Some(absolute) {
                continue;
            }
            let first = path
                .strip_prefix(absolute)
                .ok()
                .and_then(|part| part.components().next());
            if first.is_some_and(|part| NOT_IN_IMAGES.iter().any(|name| part.as_os_str() == *name))
            {
                continue;
            }
            let file = relative(&path)?;
            let source = fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
            let (found, cannot) =
                read_source(folder, &file, &source, GENERATED, &mut used, &is_file);
            wanted.extend(found);
            problems.extend(cannot);
        }
    }
    for (variable, files, _) in GENERATED {
        for file in *files {
            if !used.contains(&(variable.to_string(), file.to_string())) {
                problems.push(format!(
                    "GENERATED lets {file} read {variable}, and it no longer does: take it out"
                ));
            }
        }
    }
    wanted.extend(NAMED.iter().map(|(path, why)| Wanted::file(path, why)));
    for (path, why) in BUILD {
        let thing = match path.strip_suffix('/') {
            Some(folder) => Wanted::folder(folder, why),
            None => Wanted::file(path, why),
        };
        if !root.join(&thing.path).exists() {
            problems.push(format!("{} is held by name and is not there", thing.path));
        }
        wanted.push(thing);
    }
    for (path, _) in NAMED {
        if !root.join(path).is_file() {
            problems.push(format!("{path} is held by name and is not there"));
        }
    }
    Ok(Derived { wanted, problems })
}

/// [`derive`], once for every test.
fn derived() -> &'static Derived {
    static DERIVED: OnceLock<Result<Derived, String>> = OnceLock::new();
    match DERIVED.get_or_init(derive) {
        Ok(derived) => derived,
        Err(e) => panic!("what the package is made from cannot be derived: {e}"),
    }
}

/// The two lists of [`WORKFLOW`] as committed, by event.
fn committed() -> Vec<(&'static str, Vec<String>)> {
    let text = fs::read_to_string(repo_root().join(WORKFLOW)).expect(WORKFLOW);
    let lists = lists(&text);
    assert_eq!(
        lists.len(),
        2,
        "{WORKFLOW} has {} lists of paths",
        lists.len()
    );
    ["pull_request", "push"]
        .into_iter()
        .zip(lists)
        .map(|(event, list)| (event, list.into_iter().map(str::to_string).collect()))
        .collect()
}

fn shown(wanted: &[&Wanted]) -> String {
    wanted
        .iter()
        .map(|wanted| format!("{} ({})", wanted.path, wanted.why))
        .collect::<Vec<_>>()
        .join("\n  ")
}

/// The test: each list covers everything the package is made from.
#[test]
fn package_yml_names_everything_the_package_is_made_from() {
    let derived = derived();
    assert!(
        derived.problems.is_empty(),
        "what the package is made from cannot all be read (TASKS item 306):\n  {}",
        derived.problems.join("\n  ")
    );
    for (event, list) in committed() {
        let list: Vec<&str> = list.iter().map(String::as_str).collect();
        let missing = uncovered(&list, &derived.wanted);
        assert!(
            missing.is_empty(),
            "{WORKFLOW}'s list for {event} leaves out what the package is made from (TASKS item \
             306). Name each, or a folder above it with `/**`, in both lists:\n  {}",
            shown(&missing)
        );
    }
}

/// The control: each entry the package needs fails the lists when it is taken out, and the
/// message names what only it covered. So the test cannot pass by reading nothing.
#[test]
fn each_entry_the_package_needs_is_missed_when_taken_out() {
    let derived = derived();
    let lists = committed();
    let list: Vec<&str> = lists[0].1.iter().map(String::as_str).collect();
    let mut needed = Vec::new();
    for entry in &list {
        let without: Vec<&str> = list.iter().copied().filter(|e| e != entry).collect();
        let missing = uncovered(&without, &derived.wanted);
        let only: Vec<&Wanted> = derived
            .wanted
            .iter()
            .filter(|wanted| {
                covers(entry, wanted) && !without.iter().any(|other| covers(other, wanted))
            })
            .collect();
        assert_eq!(missing, only, "{entry}");
        if !missing.is_empty() {
            needed.push(*entry);
        }
    }
    for entry in [
        "framekernel/**",
        "boot/**",
        "Cargo.toml",
        "Cargo.lock",
        ".cargo/config.toml",
        "rust-toolchain.toml",
        "intuence-version.toml",
        "security/crypto/**",
        "runtime/rt/**",
        "developer-tools/vnbf-pack/**",
        "developer-tools/xtask/src/main.rs",
    ] {
        assert!(needed.contains(&entry), "{entry} is not needed: {needed:?}");
    }
}

/// The include rule's control: without `intuence-version.toml`'s entry, the path
/// `runtime/version` reads from outside its folder is missed, and is named with where it is read.
#[test]
fn the_version_file_is_found_where_it_is_read() {
    let derived = derived();
    let read: Vec<Wanted> = derived
        .wanted
        .iter()
        .filter(|wanted| wanted.why.contains("names it with"))
        .cloned()
        .collect();
    let lists = committed();
    let without: Vec<&str> = lists[0]
        .1
        .iter()
        .map(String::as_str)
        .filter(|entry| *entry != "intuence-version.toml")
        .collect();
    let missing = uncovered(&without, &read);
    assert!(!missing.is_empty());
    for wanted in missing {
        assert_eq!(wanted.path, "intuence-version.toml");
        assert!(
            wanted.why.starts_with("runtime/version/src/lib.rs:"),
            "{}",
            wanted.why
        );
    }
}

#[test]
fn a_folder_entry_covers_what_is_below_it_and_another_entry_one_file() {
    let folder = |path| Wanted::folder(path, "");
    let file = |path| Wanted::file(path, "");
    assert!(covers("framekernel/**", &folder("framekernel")));
    assert!(covers("framekernel/**", &folder("framekernel/frame/sync")));
    assert!(covers(
        "framekernel/**",
        &file("framekernel/assets/initramfs.tar")
    ));
    assert!(!covers("framekernel/**", &folder("framekernels")));
    assert!(!covers("framekernel/**", &folder("boot")));
    assert!(covers("Cargo.toml", &file("Cargo.toml")));
    assert!(!covers("Cargo.toml", &file("boot/uefi/Cargo.toml")));
    assert!(!covers("Cargo.toml", &folder("Cargo.toml")));
    assert!(covers("LICENSE-*", &file("LICENSE-MIT")));
    assert!(!covers("LICENSE-*", &file("LICENSE-MIT/notes")));
    assert!(covers(
        "framekernel/src/alpha*",
        &file("framekernel/src/alpha_page.rs")
    ));
    assert!(!covers(
        "framekernel/src/alpha*",
        &folder("framekernel/src/alpha_page")
    ));
    let wanted = [
        folder("security/crypto"),
        file("intuence-version.toml"),
        folder("framekernel/frame"),
    ];
    let missing = uncovered(&["framekernel/**", "intuence-version.toml"], &wanted);
    assert_eq!(missing, [&wanted[0]]);
}

#[test]
fn what_a_source_file_names() {
    let source = r#"const A: &str = include_str!("inside.txt");
// include!("a comment.rs");
const B: &[u8] = include_bytes!( "../../../outside.bin" );
xinclude!("another macro.rs");
include!(concat!(
    env!(
        "SOME_DIR",
        "a message (with brackets)"
    ),
    "/a.rs"
));
#[cfg(test)]
#[path = "../other/lib.rs"]
mod other;
const C: &str = include_str!("an\\escape");
const D: &str = include_str!(concat!("vectors/", $file));
"#;
    let named = named_in(source);
    let literal = |text: &str| Named::Literal(text.to_string());
    assert_eq!(
        named,
        [
            (1, "include_str!", literal("inside.txt")),
            (3, "include_bytes!", literal("../../../outside.bin")),
            (5, "include!", Named::Computed(vec!["SOME_DIR".to_string()])),
            (13, "#[path]", literal("../other/lib.rs")),
            (15, "include_str!", Named::Computed(Vec::new())),
            (16, "include_str!", Named::Computed(Vec::new())),
        ]
    );
}

#[test]
fn a_literal_path_leads_from_its_files_folder() {
    let to = |file, path| leads_to(file, path);
    assert_eq!(
        to(
            "runtime/version/src/lib.rs",
            "../../../intuence-version.toml"
        ),
        Ok(Some("intuence-version.toml".to_string()))
    );
    assert_eq!(
        to("a/b/c.rs", "../d/e.rs"),
        Ok(Some("a/d/e.rs".to_string()))
    );
    assert_eq!(to("a/b/c.rs", "d/e.rs"), Ok(None));
    assert_eq!(to("a/b/c.rs", "./e.rs"), Ok(None));
    assert!(to("a/b.rs", "../../x").is_err());
    assert!(to("a/b.rs", "/etc/x").is_err());
}

/// The include rule on fixed inputs: a literal path inside the crate, one outside it and covered,
/// one outside it and not covered, a variable decided and one not.
#[test]
fn the_include_rule_on_fixed_inputs() {
    let generated: &[(&str, &[&str], &str)] = &[("DECIDED_DIR", &["crate/src/lib.rs"], "why")];
    let source = r#"include!("generated.rs");
const V: &str = include_str!("../../intuence-version.toml");
const D: &[u8] = include_bytes!("../../other/data.bin");
include!(concat!(env!("DECIDED_DIR"), "/a.rs"));
include!(concat!(env!("UNDECIDED_DIR"), "/b.rs"));
"#;
    let mut used = BTreeSet::new();
    let (wanted, problems) = read_source(
        "crate",
        "crate/src/lib.rs",
        source,
        generated,
        &mut used,
        &|_| true,
    );
    let paths: Vec<&str> = wanted.iter().map(|w| w.path.as_str()).collect();
    assert_eq!(paths, ["intuence-version.toml", "other/data.bin"]);
    assert_eq!(
        wanted[0].why,
        "crate/src/lib.rs:2 names it with `include_str!`"
    );
    let missing = uncovered(&["crate/**", "intuence-version.toml"], &wanted);
    assert_eq!(missing, [&wanted[1]]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("crate/src/lib.rs:5: `include!`"),
        "{problems:?}"
    );
    assert!(problems[0].contains("UNDECIDED_DIR"), "{problems:?}");
    assert_eq!(
        used,
        BTreeSet::from([("DECIDED_DIR".to_string(), "crate/src/lib.rs".to_string())])
    );
    // The same variable in a file it is not decided for is refused.
    let (_, problems) = read_source(
        "crate",
        "crate/src/other.rs",
        "include!(concat!(env!(\"DECIDED_DIR\"), \"/a.rs\"));",
        generated,
        &mut BTreeSet::new(),
        &|_| true,
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    // A path outside the crate that is no file is refused, not passed.
    let (wanted, problems) = read_source(
        "crate",
        "crate/src/lib.rs",
        "include_str!(\"../../gone.txt\");",
        generated,
        &mut BTreeSet::new(),
        &|_| false,
    );
    assert!(wanted.is_empty() && problems.len() == 1, "{problems:?}");
}
