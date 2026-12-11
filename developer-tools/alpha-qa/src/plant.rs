//! Faults planted in a copy of the source, for the tests that need a file built for them (E6,
//! E7, E11, and the cases of the last page that only another machine would show).
//!
//! A plant is a few edits, each found by an anchor: a piece of the kernel's source that must
//! stand exactly once in its file, or the plant refuses by its name (C5). An edit keeps its
//! anchor and adds its lines after it, so that plants go together. They are applied only to a
//! copy made with `git archive` from a checkout with nothing uncommitted, in a new folder outside
//! every Git worktree, and never to a worktree. The copy is built there by whoever runs the tests,
//! with `cargo xtask package`; this tool builds nothing.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Error, Result, error};

/// One edit of a plant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edit {
    /// The file, from the checkout's top.
    pub file: &'static str,
    /// What must stand exactly once in it.
    pub anchor: &'static str,
    /// What takes the anchor's place: the anchor itself first, unless the plant changes it.
    pub with: &'static str,
}

/// A plant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plant {
    /// Its name on the command line.
    pub name: &'static str,
    /// The test it is for.
    pub test: &'static str,
    /// What it makes happen.
    pub what: &'static str,
    /// Its edits.
    pub edits: &'static [Edit],
}

const TALLY: &str = "framekernel/src/bootproof.rs";
const RECORD: &str = "    pub fn record(&mut self, proof: Proof, passed: bool) {\n";
const ALPHA: &str = "framekernel/src/alpha.rs";
/// At the top of `alpha::begin` since TASKS item 264, which sets it on every screen.
const HOST: &str = "    let _ = HOST.set(Host::of(cpu::cpuid));\n";
const RECORDED: &str = "    let _ = alpha_page::write_recorded(com1, tally, found, known);\n";

/// Every plant.
pub const PLANTS: &[Plant] = &[
    Plant {
        name: "fail-one",
        test: "E6",
        what: "the rasterizer's check fails, which does not stop the start",
        edits: &[Edit {
            file: TALLY,
            anchor: RECORD,
            with: concat!(
                "    pub fn record(&mut self, proof: Proof, passed: bool) {\n",
                "        let passed = passed && !matches!(proof, Proof::Raster); // QA plant fail-one\n"
            ),
        }],
    },
    Plant {
        name: "fail-seven",
        test: "E6",
        what: "seven checks fail, both examples' among them, none of which stops the start",
        edits: &[Edit {
            file: TALLY,
            anchor: RECORD,
            with: concat!(
                "    pub fn record(&mut self, proof: Proof, passed: bool) {\n",
                "        let passed = passed // QA plant fail-seven\n",
                "            && !matches!(\n",
                "                proof,\n",
                "                Proof::IsolationExample | Proof::MessagesExample | Proof::Raster | Proof::Vfs\n",
                "                    | Proof::Tcp | Proof::Sysfs | Proof::TimerQueue\n",
                "            );\n"
            ),
        }],
    },
    Plant {
        name: "fail-isolation",
        test: "E6",
        what: "the isolation example's check fails",
        edits: &[Edit {
            file: TALLY,
            anchor: RECORD,
            with: concat!(
                "    pub fn record(&mut self, proof: Proof, passed: bool) {\n",
                "        let passed = passed && !matches!(proof, Proof::IsolationExample); // QA plant fail-isolation\n"
            ),
        }],
    },
    Plant {
        name: "fail-messages",
        test: "E6",
        what: "the messages example's check fails",
        edits: &[Edit {
            file: TALLY,
            anchor: RECORD,
            with: concat!(
                "    pub fn record(&mut self, proof: Proof, passed: bool) {\n",
                "        let passed = passed && !matches!(proof, Proof::MessagesExample); // QA plant fail-messages\n"
            ),
        }],
    },
    Plant {
        name: "panic-starting",
        test: "E7",
        what: "the kernel panics while it starts, when the scheduler's fairness check ends",
        edits: &[Edit {
            file: TALLY,
            anchor: RECORD,
            with: concat!(
                "    pub fn record(&mut self, proof: Proof, passed: bool) {\n",
                "        assert!(!matches!(proof, Proof::Fairness), \"QA plant panic-starting\");\n"
            ),
        }],
    },
    Plant {
        name: "panic-page-two",
        test: "E7",
        what: "the kernel panics once page 2 is up and its result is in the record",
        edits: &[Edit {
            file: ALPHA,
            anchor: RECORDED,
            with: concat!(
                "    let _ = alpha_page::write_recorded(com1, tally, found, known);\n",
                "    panic!(\"QA plant panic-page-two\");\n"
            ),
        }],
    },
    Plant {
        name: "never-ending",
        test: "E11",
        what: "the rasterizer's check never ends",
        edits: &[Edit {
            file: TALLY,
            anchor: RECORD,
            with: concat!(
                "    pub fn record(&mut self, proof: Proof, passed: bool) {\n",
                "        if matches!(proof, Proof::Raster) {\n",
                "            // QA plant never-ending\n",
                "            loop {\n",
                "                core::hint::black_box(proof);\n",
                "            }\n",
                "        }\n"
            ),
        }],
    },
    Plant {
        name: "kvm",
        test: "D3",
        what: "the pages are told that KVM runs the machine, so the last page has case (b)'s words",
        edits: &[Edit {
            file: ALPHA,
            anchor: HOST,
            with: "    let _ = HOST.set(Host::Kvm); // QA plant kvm\n",
        }],
    },
    Plant {
        name: "remapped-fails",
        test: "D3",
        what: "the remapped I/O APIC's check fails",
        edits: &[Edit {
            file: TALLY,
            anchor: RECORD,
            with: concat!(
                "    pub fn record(&mut self, proof: Proof, passed: bool) {\n",
                "        let passed = passed && !matches!(proof, Proof::IoApicRemapped); // QA plant remapped-fails\n"
            ),
        }],
    },
];

/// The plant named `name`.
pub fn find(name: &str) -> Result<&'static Plant> {
    PLANTS
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| Error(format!("no plant {name:?}. alpha-qa list names them.")))
}

/// `text` with `edit` applied: its anchor must stand there exactly once.
pub fn apply(plant: &Plant, edit: &Edit, text: &str) -> Result<String> {
    match text.matches(edit.anchor).count() {
        1 => Ok(text.replacen(edit.anchor, edit.with, 1)),
        n => error(format!(
            "plant {}: its anchor in {} is found {n} times, not once: it refuses",
            plant.name, edit.file
        )),
    }
}

/// Applies each plant of `names` to the files under `root`, one edit after another, so that two
/// plants that edit at one anchor go together. The edits are made in memory first; nothing is
/// written unless every anchor is found once.
pub fn apply_all(root: &Path, names: &[String]) -> Result<Vec<PathBuf>> {
    let plants: Vec<&Plant> = names.iter().map(|n| find(n)).collect::<Result<_>>()?;
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    for plant in &plants {
        for edit in plant.edits {
            let path = root.join(edit.file);
            let at = match files.iter().position(|(p, _)| *p == path) {
                Some(at) => at,
                None => {
                    let text = std::fs::read_to_string(&path).map_err(|e| {
                        Error(format!("plant {}: {}: {e}", plant.name, path.display()))
                    })?;
                    files.push((path, text));
                    files.len() - 1
                }
            };
            files[at].1 = apply(plant, edit, &files[at].1)?;
        }
    }
    for (path, text) in &files {
        std::fs::write(path, text)?;
    }
    Ok(files.into_iter().map(|(p, _)| p).collect())
}

/// For each plant, whether its anchors are found exactly once in the checkout at `root`: a line
/// a plant, and an error if any is not.
pub fn check(root: &Path) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut refused = 0;
    for plant in PLANTS {
        let mut verdict = format!("{}: anchors found once", plant.name);
        for edit in plant.edits {
            let text = std::fs::read_to_string(root.join(edit.file))?;
            if let Err(e) = apply(plant, edit, &text) {
                verdict = e.0;
                refused += 1;
                break;
            }
        }
        lines.push(verdict);
    }
    if refused == 0 {
        Ok(lines)
    } else {
        Err(Error(lines.join("\n")))
    }
}

/// Makes the copy: refuses a checkout with anything uncommitted, and a folder that is there
/// already or lies inside a Git worktree; copies the checkout's last commit there with `git
/// archive`, through a file in the system's temporary folder; and applies the plants.
pub fn copy(source: &Path, into: &Path, names: &[String]) -> Result<Vec<PathBuf>> {
    for name in names {
        find(name)?;
    }
    crate::options::outside_worktrees(into)?;
    if into.exists() {
        return error(format!("{} is there already", into.display()));
    }
    let status = git(
        source,
        &["status", "--porcelain", "--untracked-files=normal"],
    )?;
    if !status.trim().is_empty() {
        return error(format!(
            "{} has changes that are not committed: a plant is made only from a clean checkout",
            source.display()
        ));
    }
    let commit = git(source, &["rev-parse", "HEAD"])?;
    let tar = std::env::temp_dir().join(format!("alpha-qa-plant-{}.tar", std::process::id()));
    let tar_text = tar
        .to_str()
        .ok_or_else(|| Error("the temporary folder's name is not UTF-8".into()))?;
    git(source, &["archive", "--format=tar", "-o", tar_text, "HEAD"])?;
    std::fs::create_dir_all(into)?;
    let unpacked = Command::new("tar")
        .arg("-xf")
        .arg(&tar)
        .arg("-C")
        .arg(into)
        .status();
    let _ = std::fs::remove_file(&tar);
    if !unpacked?.success() {
        return error(format!(
            "tar could not unpack the copy into {}",
            into.display()
        ));
    }
    let changed = apply_all(into, names)?;
    let note = format!(
        "A copy of commit {} made by alpha-qa, with the plants {} (TASKS item 302). Never commit it.\n",
        commit.trim(),
        names.join(", ")
    );
    std::fs::write(into.join("QA-PLANTS.txt"), note)?;
    Ok(changed)
}

/// What `git` says in `folder`, or an error with what it said otherwise.
fn git(folder: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        error(format!(
            "git {} in {}: {}",
            args.join(" "),
            folder.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("alpha-qa-plant-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn names_are_one_each_and_edits_keep_or_replace_their_anchor() {
        for (i, plant) in PLANTS.iter().enumerate() {
            assert!(
                PLANTS[..i].iter().all(|p| p.name != plant.name),
                "{}",
                plant.name
            );
            for edit in plant.edits {
                assert!(
                    edit.with.starts_with(edit.anchor) || plant.name == "kvm",
                    "{}",
                    plant.name
                );
            }
        }
        assert!(find("fail-one").is_ok());
        assert!(find("everything").is_err());
    }

    #[test]
    fn an_anchor_must_stand_once() {
        let plant = find("fail-one").unwrap();
        let edit = &plant.edits[0];
        let once = format!("impl Tally {{\n{RECORD}        let bit = 1;\n");
        let planted = apply(plant, edit, &once).unwrap();
        assert!(planted.contains("QA plant fail-one"));
        assert_eq!(planted.matches(RECORD).count(), 1);
        let refused = apply(plant, edit, "impl Tally {}\n").unwrap_err();
        assert!(refused.0.starts_with("plant fail-one:") && refused.0.contains("0 times"));
        let twice = format!("{once}{once}");
        assert!(
            apply(plant, edit, &twice)
                .unwrap_err()
                .0
                .contains("2 times")
        );
    }

    #[test]
    fn plants_at_one_anchor_go_together_and_nothing_is_written_on_a_refusal() {
        let folder = scratch("together");
        std::fs::create_dir_all(folder.join("framekernel/src")).unwrap();
        let tally = folder.join(TALLY);
        std::fs::write(&tally, format!("impl Tally {{\n{RECORD}    }}\n}}\n")).unwrap();
        std::fs::write(folder.join(ALPHA), "fn begin() {}\n").unwrap();
        let names = ["fail-one".to_owned(), "remapped-fails".to_owned()];
        apply_all(&folder, &names).unwrap();
        let text = std::fs::read_to_string(&tally).unwrap();
        assert!(text.contains("QA plant fail-one") && text.contains("QA plant remapped-fails"));
        let before = std::fs::read_to_string(&tally).unwrap();
        let refused = apply_all(&folder, &["fail-one".to_owned(), "kvm".to_owned()]).unwrap_err();
        assert!(refused.0.starts_with("plant kvm:"), "{refused}");
        assert_eq!(std::fs::read_to_string(&tally).unwrap(), before);
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn run(folder: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(args)
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }

    #[test]
    fn copies_a_clean_checkout_and_refuses_a_dirty_one_or_a_worktree() {
        let folder = scratch("copy");
        let source = folder.join("source");
        std::fs::create_dir_all(source.join("framekernel/src")).unwrap();
        std::fs::write(
            source.join(TALLY),
            format!("impl Tally {{\n{RECORD}    }}\n}}\n"),
        )
        .unwrap();
        std::fs::write(source.join(ALPHA), format!("fn begin() {{\n{HOST}}}\n")).unwrap();
        run(&source, &["init", "-q"]);
        run(&source, &["add", "."]);
        run(
            &source,
            &[
                "-c",
                "user.name=QA",
                "-c",
                "user.email=qa@invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-q",
                "-m",
                "fixture",
            ],
        );
        let into = folder.join("copy");
        copy(
            &source,
            &into,
            &["never-ending".to_owned(), "kvm".to_owned()],
        )
        .unwrap();
        assert!(
            std::fs::read_to_string(into.join(TALLY))
                .unwrap()
                .contains("QA plant never-ending")
        );
        assert!(
            std::fs::read_to_string(into.join(ALPHA))
                .unwrap()
                .contains("Host::Kvm")
        );
        assert!(!into.join(".git").exists());
        assert!(into.join("QA-PLANTS.txt").exists());
        // The source is untouched.
        assert!(
            !std::fs::read_to_string(source.join(TALLY))
                .unwrap()
                .contains("QA plant")
        );
        // Not into a folder that is there, nor into a worktree, nor from a dirty checkout.
        assert!(copy(&source, &into, &["kvm".to_owned()]).is_err());
        let inside = source.join("planted");
        assert!(
            copy(&source, &inside, &["kvm".to_owned()])
                .unwrap_err()
                .0
                .contains("Git worktree")
        );
        assert!(!inside.exists());
        std::fs::write(source.join("framekernel/src/new.rs"), "// not committed\n").unwrap();
        let refused = copy(&source, &folder.join("copy2"), &["kvm".to_owned()]).unwrap_err();
        assert!(refused.0.contains("not committed"), "{refused}");
        assert!(!folder.join("copy2").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
