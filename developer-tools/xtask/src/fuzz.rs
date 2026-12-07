//! `cargo xtask fuzz`: coverage-guided fuzzing on stable Rust (owner item 359; TASKS item 144;
//! CLAUDE.md §72).
//!
//! The targets are in `tests/fuzz`, a workspace of its own (`tests/fuzz/Cargo.toml`), built by
//! cargo-fuzz with `--sanitizer none`, which needs no nightly compiler
//! (`docs/toolchain/VERIFICATION.md`).
//!
//! **Where fuzzing runs** (the coordinating session's ruling of 2026-11-26):
//!
//! - The fuzzing runs themselves run in CI: each target for a fixed time, in a job of its own
//!   (`.github/workflows/ci.yml`, job `fuzz`). They are not part of `check`.
//! - On the development machine, only what developing the harnesses needs: short trial runs and
//!   replays, each in a turn on the machine. A run longer than [`LOCAL_LIMIT`] seconds is
//!   refused unless `CI` is set in the environment, as GitHub sets it.
//! - A crash, once minimized, becomes an ordinary host test in the crate it crashed, so `check`
//!   replays it in seconds on stable Rust, without libFuzzer.
//!
//! **What a run does:** it checks that the repository's workspace resolves no fuzzing crate
//! (`libfuzzer-sys` and `arbitrary` are host-only and stay in `tests/fuzz/Cargo.lock`; CLAUDE.md
//! §5), that the seeds are within their caps, and that cargo-fuzz is the recorded release; it
//! finds OpenSSL and holds the recipient certificate to its pinned fingerprint (`seal`); it
//! fetches the fuzz workspace's crates against its lock file, runs the harness's own tests
//! (what each writer writes reaches acceptance), builds the targets it will run, runs the control
//! [`CONTROL`], which must be found, then the target's own control if it has one
//! (`target_control`), and then the target for the time asked, from a scratch corpus seeded from
//! `tests/fuzz/seeds/<target>`. A crash or a timeout is minimized and sealed, and fails the run:
//! it is a finding, for the coordinating session.
//!
//! **A finding's input stays private** (TASKS item 290; the Chief Security Architect's FZ1 to FZ6
//! and FS1 to FS8 of 2026-12-07). Everything that runs a fuzz target, and OpenSSL, writes to a
//! hidden log ([`hidden_log`]) that is never printed, uploaded or cached: libFuzzer prints an
//! input as hex and Base64 and names its file by the input's SHA-1, and a harness's assertion or
//! panic can print its bytes, so filtering lines would not be enough. What xtask prints of a
//! finding is its target, its kind, its length, the sealed file's name and SHA-256, and counts
//! from libFuzzer's named statistics: never a byte of the input, its hash or libFuzzer's names
//! for it. The input itself leaves the runner only sealed to the owner's key (`seal`), in
//! `target/fuzz/<target>/sealed`, the one folder CI's job uploads. `cargo xtask fuzz audit`
//! searches the job's output for every form of every input kept, the controls' among them
//! (`audit`); that a finding exists stays public (FZ6).
//!
//! **The seeds** are written by the harness's own writers (`tests/fuzz/harness/examples/seeds.rs`,
//! run by hand: `cargo run --manifest-path tests/fuzz/Cargo.toml -p origin-fuzz-harness
//! --example seeds -- tests/fuzz/seeds`), and committed.
//!
//! **What it cannot show:** fuzzing finds bugs and proves nothing (matrix row S73-12); a run
//! that finds nothing says only that the inputs it reached did not fail. Without a sanitizer,
//! memory errors inside `std` and `alloc` go unseen; every fuzzed crate forbids `unsafe`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Result, cargo, repo_root, run_step, target_dir};

mod audit;
mod seal;

/// The cargo-fuzz release recorded in `docs/toolchain/VERIFICATION.md` and the provenance file.
const CARGO_FUZZ: &str = "cargo-fuzz 0.13.2";
/// The fuzz workspace, from the repository's root.
const FUZZ_DIR: &str = "tests/fuzz";
/// The committed seeds, one directory per target.
const SEEDS_DIR: &str = "tests/fuzz/seeds";
/// The harness library, whose own tests run before any fuzzing.
const HARNESS_MANIFEST: &str = "tests/fuzz/harness/Cargo.toml";
/// A run's length when none is asked for.
const DEFAULT_SECONDS: u64 = 60;
/// The longest run allowed without `CI` set: minutes, on the development machine.
const LOCAL_LIMIT: u64 = 300;
/// The control: a planted crash behind a four-byte magic, which only coverage guidance finds in
/// a short run (`tests/fuzz/targets/smoke_finds.rs`).
const CONTROL: &str = "smoke_finds";
/// The bytes the control's crash starts with.
const CONTROL_MAGIC: &[u8; 4] = b"ORGN";
/// The longest the control may take; it is found in under a second on the development machine.
const CONTROL_SECONDS: u64 = 120;
/// libFuzzer's per-input time limit (the ruling on Q7): an input that runs longer is a finding.
const TIMEOUT_SECONDS: u64 = 10;
/// libFuzzer's memory limit, polled: a run that grows past it is a finding.
const RSS_LIMIT_MB: u64 = 2048;
/// The seeds' caps (the ruling on Q9): per target, and in all.
const SEEDS_PER_TARGET: u64 = 1 << 20;
const SEEDS_TOTAL: u64 = 4 << 20;
/// The crates that may appear only in the fuzz workspace's lock file (CLAUDE.md §5).
const HOST_ONLY: [&str; 2] = ["libfuzzer-sys", "arbitrary"];
/// The names of what libFuzzer writes for a failing input, which are also the kinds of finding.
const FINDINGS: [&str; 4] = ["crash-", "timeout-", "oom-", "leak-"];
/// The folder under a target's work folder that holds its sealed inputs: the only one CI's job
/// uploads (FS4).
const SEALED: &str = "sealed";
/// libFuzzer's final statistic that a run's count of executions is read from (FS3).
const EXECUTIONS: &str = "stat::number_of_executed_units:";

/// A fuzz target: its name, its largest input, its dictionary, if any, and its own control, if
/// it has one: a bin of the target's harness with a planted failure, which must be found from
/// the target's own seeds before the target runs (TASKS item 153). The plant's panic message
/// begins `planted (<control>)`, and the control's file calls the target's harness function
/// with `_planted` added to its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    name: &'static str,
    max_len: usize,
    dict: Option<&'static str>,
    control: Option<&'static str>,
}

/// Every target but the smoke targets, in the order CI lists them.
const TARGETS: [Target; 17] = [
    target("onbf_image", 128 * 1024),
    target("onbf_image_built", 64 * 1024),
    target("loader_place", 128 * 1024),
    target("ocbor", 64 * 1024),
    target("ocbor_built", 16 * 1024),
    target("signature", 64 * 1024),
    target("signature_built", 64 * 1024),
    Target {
        name: "aml",
        max_len: 64 * 1024,
        dict: Some("dicts/aml.dict"),
        control: None,
    },
    target("aml_built", 16 * 1024),
    // ML-DSA-65's verifier under the committed real test keys (TASKS item 153); its largest
    // seed is 7,662 bytes.
    Target {
        name: "mldsa65",
        max_len: 8 * 1024,
        dict: None,
        control: Some("mldsa65_finds"),
    },
    // ACPI 6.6 §5.2's tables and the SPCR, fed to their parsers directly (TASKS item 153).
    Target {
        name: "acpi_tables",
        max_len: 64 * 1024,
        dict: Some("dicts/acpi.dict"),
        control: None,
    },
    target("acpi_tables_built", 16 * 1024),
    target("spcr", 4 * 1024),
    // The kernel's parsers of what a device hands it, through the kernel library's host build
    // (TASKS item 153, the device parsers).
    target("nvme", 8 * 1024),
    target("virtio", 4 * 1024),
    target("virtqueue", 8 * 1024),
    target("pci", 4 * 1024),
];

const fn target(name: &'static str, max_len: usize) -> Target {
    Target {
        name,
        max_len,
        dict: None,
        control: None,
    }
}

/// What a person asked for.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// The targets, one per line.
    List,
    /// One target for a fixed time.
    Run { target: Target, seconds: u64 },
    /// One input, run once, to reproduce a finding: on the development machine only.
    Replay { target: Target, input: PathBuf },
    /// A job's output searched for every input kept (`audit`).
    Audit { output: PathBuf },
}

const USAGE: &str = "usage: cargo xtask fuzz list | <target> [--seconds N] | replay <target> \
                     <file> | audit <job output>";

/// Reads the command's arguments. `in_ci` lifts the local limit on a run's length, and refuses a
/// replay, which shows a target's own output.
fn parse(args: &[&str], in_ci: bool) -> Result<Request> {
    let find = |name: &str| {
        TARGETS
            .iter()
            .copied()
            .find(|t| t.name == name)
            .ok_or_else(|| format!("fuzz: no target `{name}` (`cargo xtask fuzz list`)"))
    };
    match args {
        ["list"] => Ok(Request::List),
        ["audit", output] => Ok(Request::Audit {
            output: PathBuf::from(output),
        }),
        ["replay", ..] if in_ci => Err(
            "fuzz: a replay shows the target's own output, which can print its input: it is \
             for the development machine, not CI (TASKS item 290)"
                .to_string(),
        ),
        ["replay", name, input] => Ok(Request::Replay {
            target: find(name)?,
            input: PathBuf::from(input),
        }),
        [name] => Ok(Request::Run {
            target: find(name)?,
            seconds: DEFAULT_SECONDS,
        }),
        [name, "--seconds", n] => {
            let seconds: u64 = n.parse().ok().filter(|&s| s > 0).ok_or_else(|| {
                format!("fuzz: --seconds wants a whole number above 0, not `{n}`")
            })?;
            if seconds > LOCAL_LIMIT && !in_ci {
                return Err(format!(
                    "fuzz: {seconds} s is a CI run; on the development machine a run lasts at \
                     most {LOCAL_LIMIT} s (the coordinating session's ruling: fuzzing runs in CI, \
                     and locally only short trials)"
                ));
            }
            Ok(Request::Run {
                target: find(name)?,
                seconds,
            })
        }
        _ => Err(USAGE.to_string()),
    }
}

/// Where a run's findings go: OpenSSL, the recipient certificate if one is committed, and the
/// hidden log.
struct Sealing {
    openssl: seal::OpenSsl,
    recipient: Option<PathBuf>,
    hidden: PathBuf,
}

/// `cargo xtask fuzz …`, in a turn on the machine (the caller takes it).
pub(crate) fn run(args: &[&str]) -> Result {
    let request = parse(args, std::env::var_os("CI").is_some())?;
    match &request {
        Request::List => {
            for t in TARGETS {
                println!("{}", t.name);
            }
            return Ok(());
        }
        Request::Audit { output } => return audit::audit(output, &target_dir().join("fuzz")),
        _ => {}
    }
    let root = repo_root();
    check_isolation(
        &fs::read_to_string(root.join("Cargo.lock"))
            .map_err(|e| format!("fuzz: Cargo.lock: {e}"))?,
    )?;
    check_seeds(&seed_sizes(&root)?)?;
    check_version()?;
    let fuzz_manifest = root.join(FUZZ_DIR).join("Cargo.toml");
    run_step(
        cargo()
            .args(["fetch", "--locked", "--manifest-path"])
            .arg(&fuzz_manifest),
    )?;
    run_step(offline(cargo()).args([
        "test",
        "--locked",
        "--manifest-path",
        HARNESS_MANIFEST,
        "--",
        "--nocapture",
    ]))?;
    match request {
        Request::Run { target, seconds } => {
            // The certificate is held to its pin before anything runs, so before any seal (FS4).
            let sealing = Sealing {
                openssl: seal::find_openssl()?,
                recipient: seal::recipient(&root)?,
                hidden: hidden_log(target.name)?,
            };
            match &sealing.recipient {
                Some(_) => println!(
                    "xtask: fuzz: a finding's input is sealed to {} with {}",
                    seal::RECIPIENT,
                    sealing.openssl.version
                ),
                None => println!(
                    "xtask: fuzz: no recipient certificate is committed yet (owner item 512): a \
                     finding is reported by its kind and length, and its input is uploaded \
                     nowhere"
                ),
            }
            println!(
                "xtask: fuzz: libFuzzer's, tmin's, the targets' and OpenSSL's own output goes to \
                 {}, which is never printed or uploaded",
                sealing.hidden.display()
            );
            let mut built = vec![CONTROL, target.name];
            built.extend(target.control);
            for name in built {
                build(&root, name)?;
            }
            control(&root, &sealing)?;
            if let Some(own) = target.control {
                target_control(&root, target, own, &sealing)?;
            }
            fuzz(&root, target, seconds, &sealing)
        }
        Request::Replay { target, input } => {
            let status = libfuzzer(&root, target.name)
                .arg(&input)
                .status()
                .map_err(|e| format!("fuzz: cannot start cargo fuzz: {e}"))?;
            if status.success() {
                println!(
                    "xtask: fuzz: {} ran {} without failing",
                    target.name,
                    input.display()
                );
                Ok(())
            } else {
                Err(format!(
                    "fuzz: {} fails on {}",
                    target.name,
                    input.display()
                ))
            }
        }
        Request::List | Request::Audit { .. } => Ok(()),
    }
}

/// `cargo xtask check`'s step (the coordinating session's ruling on Q16): the fuzz workspace
/// type-checked as cargo-fuzz builds it, with `--cfg fuzzing`, every target of both its crates,
/// without the coverage pass and without running anything. A harness that drifts from a
/// parser's interface then fails `check`, and not only CI's fuzz jobs. Its own target directory
/// keeps it from rebuilding anything of the workspace's.
pub(crate) fn type_check() -> Result {
    run_step(
        cargo()
            .args([
                "check",
                "--locked",
                "--workspace",
                "--all-targets",
                "--manifest-path",
            ])
            .arg(repo_root().join(FUZZ_DIR).join("Cargo.toml"))
            .env("RUSTFLAGS", "--cfg fuzzing")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env("CARGO_TARGET_DIR", target_dir().join("fuzz-check")),
    )
}

/// Cargo with the network off: after `fetch --locked`, every crate comes from the lock file.
fn offline(mut c: Command) -> Command {
    c.env("CARGO_NET_OFFLINE", "true");
    c
}

/// The hidden log of a run of `target` (FZ1): under the runner's own temporary folder in CI,
/// which no step uploads, or under the target directory; emptied at the start of each run.
fn hidden_log(target: &str) -> Result<PathBuf> {
    let dir = std::env::var_os("RUNNER_TEMP")
        .map(PathBuf::from)
        .unwrap_or_else(target_dir)
        .join("fuzz-hidden");
    fs::create_dir_all(&dir).map_err(|e| format!("fuzz: {}: {e}", dir.display()))?;
    let log = dir.join(format!("{target}.log"));
    fs::write(&log, b"").map_err(|e| format!("fuzz: {}: {e}", log.display()))?;
    Ok(log)
}

/// Sends `command`'s standard output and error to the end of the hidden log `log`, and gives it
/// no input (FZ1, FS3): what it prints is never shown.
fn hidden<'a>(command: &'a mut Command, log: &Path) -> Result<&'a mut Command> {
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|e| format!("fuzz: {}: {e}", log.display()))?;
    let again = file
        .try_clone()
        .map_err(|e| format!("fuzz: {}: {e}", log.display()))?;
    Ok(command
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(again)))
}

/// `cargo fuzz build` for `name`, with its output shown: it compiles and runs nothing, so it
/// carries no input, and a target that does not build says why in the job's log. The runs that
/// follow find it built.
fn build(root: &Path, name: &str) -> Result {
    run_step(
        offline(cargo())
            .args(["fuzz", "build", "--fuzz-dir"])
            .arg(root.join(FUZZ_DIR))
            .args(["--sanitizer", "none", name]),
    )
}

/// `cargo fuzz run` for `target` in the fuzz workspace, without a sanitizer, offline; what
/// follows is the corpus or the input, then libFuzzer's options after a `--`. It starts the fuzz
/// target, a test program of first-party libraries: one of the two places
/// `host_tools::FUZZ_RUNS` lists, by decision item 365, which also asks that `fuzz` and `run`
/// stand together in one list.
fn libfuzzer(root: &Path, target: &str) -> Command {
    let mut c = offline(cargo());
    c.args(["fuzz", "run", "--fuzz-dir"])
        .arg(root.join(FUZZ_DIR))
        .args(["--sanitizer", "none", target]);
    c
}

/// libFuzzer's options for a fixed-time run of `target`.
fn options(target: Target, root: &Path, seconds: u64, artifacts: &Path) -> Vec<String> {
    let mut o = vec![
        format!("-max_total_time={seconds}"),
        format!("-timeout={TIMEOUT_SECONDS}"),
        format!("-rss_limit_mb={RSS_LIMIT_MB}"),
        format!("-max_len={}", target.max_len),
        format!("-artifact_prefix={}/", artifacts.display()),
        "-print_final_stats=1".to_string(),
    ];
    if let Some(dict) = target.dict {
        o.push(format!(
            "-dict={}",
            root.join(FUZZ_DIR).join(dict).display()
        ));
    }
    o
}

/// A fresh scratch directory under the target directory.
fn fresh(dir: &Path) -> Result {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("fuzz: {}: {e}", dir.display()))?;
    }
    fs::create_dir_all(dir).map_err(|e| format!("fuzz: {}: {e}", dir.display()))
}

/// The files of `dir` whose names begin as libFuzzer names a failing input.
fn findings(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| kind(p).is_some())
        .collect();
    found.sort();
    found
}

/// The kind of finding libFuzzer's name for a file says (`crash`, `timeout`, `oom`, `leak`).
fn kind(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?;
    FINDINGS
        .iter()
        .copied()
        .find(|f| name.starts_with(f))
        .map(|f| f.trim_end_matches('-'))
}

/// The control: [`CONTROL`] must find its planted crash within [`CONTROL_SECONDS`], or this
/// build's coverage instrumentation is not working and no run of it can be trusted.
fn control(root: &Path, sealing: &Sealing) -> Result {
    let work = target_dir().join("fuzz").join(CONTROL);
    let corpus = work.join("corpus");
    let artifacts = work.join("artifacts");
    fresh(&corpus)?;
    fresh(&artifacts)?;
    println!("xtask: fuzz: the control {CONTROL} must find its planted crash");
    let mut run = libfuzzer(root, CONTROL);
    run.arg(&corpus)
        .arg("--")
        .arg(format!("-max_total_time={CONTROL_SECONDS}"))
        .arg("-seed=1")
        .arg(format!("-artifact_prefix={}/", artifacts.display()));
    let status = hidden(&mut run, &sealing.hidden)?
        .status()
        .map_err(|e| format!("fuzz: cannot start cargo fuzz: {e}"))?;
    let found = findings(&artifacts)
        .iter()
        .any(|p| fs::read(p).is_ok_and(|b| b.starts_with(CONTROL_MAGIC)));
    if !status.success() && found {
        println!("xtask: fuzz: the control's crash was found and kept: the instrumentation works");
        Ok(())
    } else {
        Err(format!(
            "fuzz: the control {CONTROL} did not find its planted crash in {CONTROL_SECONDS} s \
             (exit {status}): this build's coverage guidance is not working, so no run of it can \
             be trusted"
        ))
    }
}

/// Copies `target`'s committed seeds into `corpus`, and returns how many there were.
fn seed_corpus(root: &Path, target: Target, corpus: &Path) -> Result<usize> {
    let seeds = root.join(SEEDS_DIR).join(target.name);
    let mut seeded = 0;
    for entry in fs::read_dir(&seeds).into_iter().flatten().flatten() {
        let from = entry.path();
        if from.is_file() {
            fs::copy(&from, corpus.join(entry.file_name()))
                .map_err(|e| format!("fuzz: {}: {e}", from.display()))?;
            seeded += 1;
        }
    }
    Ok(seeded)
}

/// A target's own control (TASKS item 153): `control`, the target's harness with a planted
/// failure, must crash within [`CONTROL_SECONDS`] from the target's seeds, or the target does not
/// reach the path the plant guards. Its crash must fail the control again with the plant's own
/// message, `planted (<control>)`, and the target itself must pass it: so the failure was the
/// plant's. A crash the target fails too is a finding of its own, kept with the target's
/// findings, minimized and sealed.
fn target_control(root: &Path, target: Target, control: &str, sealing: &Sealing) -> Result {
    let work = target_dir().join("fuzz").join(control);
    let corpus = work.join("corpus");
    let artifacts = work.join("artifacts");
    fresh(&corpus)?;
    fresh(&artifacts)?;
    seed_corpus(root, target, &corpus)?;
    println!("xtask: fuzz: the control {control} must find its planted failure");
    let mut run = libfuzzer(root, control);
    run.arg(&corpus)
        .arg("--")
        .arg(format!("-max_total_time={CONTROL_SECONDS}"))
        .arg(format!("-max_len={}", target.max_len))
        .arg(format!("-timeout={TIMEOUT_SECONDS}"))
        .arg(format!("-rss_limit_mb={RSS_LIMIT_MB}"))
        .arg("-seed=1")
        .arg(format!("-artifact_prefix={}/", artifacts.display()));
    let status = hidden(&mut run, &sealing.hidden)?
        .status()
        .map_err(|e| format!("fuzz: cannot start cargo fuzz: {e}"))?;
    let found = findings(&artifacts);
    let crash = match control_crash(!status.success(), &found) {
        Ok(crash) => crash.to_path_buf(),
        Err(ControlMiss::NotACrash) => {
            return Err(format!(
                "fuzz: the control {control} stopped (exit {status}) on a {}, not on a crash, so \
                 not on its plant: an input of {}'s harness, kept on the runner and not uploaded, \
                 that goes to the coordinating session",
                found.first().and_then(|p| kind(p)).unwrap_or("finding"),
                target.name
            ));
        }
        Err(ControlMiss::NotReached) => {
            return Err(format!(
                "fuzz: the control {control} kept no crash in {CONTROL_SECONDS} s (exit \
                 {status}): {} does not reach the path its plant guards, or the control did not \
                 run",
                target.name
            ));
        }
    };
    // The plant's message is read from the replay's own output, which is kept, not shown.
    let mut again = libfuzzer(root, control);
    again.arg(&crash).stdin(Stdio::null());
    let again = again
        .output()
        .map_err(|e| format!("fuzz: cannot start cargo fuzz: {e}"))?;
    let shown = plant_shown(
        !again.status.success(),
        &String::from_utf8_lossy(&again.stderr),
        control,
    );
    let mut replay = libfuzzer(root, target.name);
    replay.arg(&crash);
    let replay = hidden(&mut replay, &sealing.hidden)?
        .status()
        .map_err(|e| format!("fuzz: cannot start cargo fuzz: {e}"))?;
    match control_outcome(shown, replay.success()) {
        ControlOutcome::ThePlants => {
            println!(
                "xtask: fuzz: the control's crash was found, it fails the control again with its \
                 plant's message, and {} passes it: it was the plant's",
                target.name
            );
            Ok(())
        }
        ControlOutcome::Unexplained => Err(format!(
            "fuzz: the control {control}'s crash does not fail it again with its plant's \
             message, and {} passes it: the control is not the target with its plant",
            target.name
        )),
        ControlOutcome::Finding => {
            // Kept where the target's own findings are, and sealed with them.
            let kept_dir = target_dir()
                .join("fuzz")
                .join(target.name)
                .join("artifacts");
            fresh(&kept_dir)?;
            let kept = kept_dir.join(crash.file_name().unwrap_or_default());
            fs::copy(&crash, &kept).map_err(|e| format!("fuzz: {}: {e}", kept.display()))?;
            Err(format!(
                "fuzz: FINDING in {} (exit {replay}): the crash its control {control} found fails \
                 the target too, or the target did not build. It goes to the coordinating session \
                 before any fix; a parser's is a security finding.\n{}",
                target.name,
                report(root, target, &[kept], sealing)
            ))
        }
    }
}

/// Why a target's control run showed no crash of its plant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ControlMiss {
    /// It kept no crash: it did not reach its plant, or did not run.
    NotReached,
    /// It stopped on a timeout, a lack of memory or a leak: not a crash, so not the plant.
    NotACrash,
}

/// The crash a target's control run kept, if the run failed on one.
fn control_crash(run_failed: bool, found: &[PathBuf]) -> std::result::Result<&Path, ControlMiss> {
    let crash = found.iter().find(|p| kind(p) == Some("crash"));
    match crash {
        Some(crash) if run_failed => Ok(crash),
        _ if run_failed && !found.is_empty() => Err(ControlMiss::NotACrash),
        _ => Err(ControlMiss::NotReached),
    }
}

/// Whether the control's replay of its crash failed with its plant's own message.
fn plant_shown(failed: bool, stderr: &str, control: &str) -> bool {
    failed && stderr.contains(&format!("planted ({control})"))
}

/// What a target's control showed, once its crash has been replayed on the control and on the
/// target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ControlOutcome {
    /// The crash was the plant's, and the target passes it.
    ThePlants,
    /// The target fails the crash too: a finding.
    Finding,
    /// The crash is not the plant's, yet the target passes it.
    Unexplained,
}

const fn control_outcome(plant_shown: bool, target_passed: bool) -> ControlOutcome {
    match (plant_shown, target_passed) {
        (true, true) => ControlOutcome::ThePlants,
        (_, false) => ControlOutcome::Finding,
        (false, true) => ControlOutcome::Unexplained,
    }
}

/// One fixed-time run of `target`, from a scratch corpus seeded from its committed seeds.
fn fuzz(root: &Path, target: Target, seconds: u64, sealing: &Sealing) -> Result {
    let work = target_dir().join("fuzz").join(target.name);
    let corpus = work.join("corpus");
    let artifacts = work.join("artifacts");
    fresh(&corpus)?;
    fresh(&artifacts)?;
    fresh(&work.join(SEALED))?;
    let seeds = root.join(SEEDS_DIR).join(target.name);
    let seeded = seed_corpus(root, target, &corpus)?;
    println!(
        "xtask: fuzz: {} for {seconds} s from {seeded} seeds ({})",
        target.name,
        seeds.display()
    );
    let mut run = libfuzzer(root, target.name);
    run.arg(&corpus)
        .arg("--")
        .args(options(target, root, seconds, &artifacts));
    let status = hidden(&mut run, &sealing.hidden)?
        .status()
        .map_err(|e| format!("fuzz: cannot start cargo fuzz: {e}"))?;
    let executions = executions(&fs::read_to_string(&sealing.hidden).unwrap_or_default());
    let ran = executions.map_or_else(String::new, |n| format!(", {n} executions"));
    let found = findings(&artifacts);
    if status.success() && found.is_empty() {
        println!(
            "xtask: fuzz: {} ran {seconds} s and found nothing{ran}",
            target.name
        );
        return Ok(());
    }
    Err(format!(
        "fuzz: FINDING in {} (exit {status}{ran}). It goes to the coordinating session before \
         any fix; a parser's is a security finding.\n{}",
        target.name,
        report(root, target, &found, sealing)
    ))
}

/// The count of executions the last of libFuzzer's final statistics in `hidden` gives, read
/// from that named field alone, digits only (FS3).
fn executions(hidden: &str) -> Option<u64> {
    hidden
        .lines()
        .filter_map(|l| l.trim().strip_prefix(EXECUTIONS))
        .filter_map(|n| {
            let n = n.trim();
            (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                .then(|| n.parse().ok())
                .flatten()
        })
        .next_back()
}

/// Minimizes each of `inputs`, seals the smallest form of each to the recipient, and describes
/// them by kind, length and the sealed file's name and SHA-256: never a byte of the input, its
/// hash or libFuzzer's name for it (FZ1, FS3). Without a recipient, or if a seal fails, the input
/// is uploaded nowhere (FS4).
fn report(root: &Path, target: Target, inputs: &[PathBuf], sealing: &Sealing) -> String {
    let sealed_dir = target_dir().join("fuzz").join(target.name).join(SEALED);
    let lines: Vec<String> = inputs
        .iter()
        .enumerate()
        .map(|(n, input)| {
            let smallest = minimize(root, target, input, &sealing.hidden);
            sealed_line(
                n + 1,
                kind(input).unwrap_or("finding"),
                &smallest,
                &sealed_dir,
                target.name,
                sealing,
            )
        })
        .collect();
    format!(
        "  {} input(s) in all; only what is named as sealed below leaves the runner, in {}\n{}",
        inputs.len(),
        sealed_dir.display(),
        lines.join("\n")
    )
}

/// Finding `n`'s line, of kind `what`, with its input `smallest` sealed into `sealed_dir` as
/// `<target>-<n>.p7m` when a recipient is committed. The line holds the kind, the length and the
/// sealed file's SHA-256, and no byte of the input (FZ1). Nothing else is ever written into
/// `sealed_dir`: with no recipient, or a seal that fails, the input is uploaded nowhere (FS4,
/// P6).
fn sealed_line(
    n: usize,
    what: &str,
    smallest: &Path,
    sealed_dir: &Path,
    target: &str,
    sealing: &Sealing,
) -> String {
    let Ok(bytes) = fs::read(smallest) else {
        return format!("  {n}: a {what} whose input could not be read; nothing is uploaded");
    };
    let len = bytes.len();
    let Some(recipient) = &sealing.recipient else {
        return format!(
            "  {n}: a {what}, {len} bytes; not uploaded: no recipient certificate is committed"
        );
    };
    let name = format!("{target}-{n}.p7m");
    let sealed = sealed_dir.join(&name);
    let done = fs::create_dir_all(sealed_dir)
        .map_err(|e| format!("fuzz: {}: {e}", sealed_dir.display()))
        .and_then(|()| {
            seal::seal(
                &sealing.openssl,
                recipient,
                smallest,
                &sealed,
                &sealing.hidden,
            )
        })
        .and_then(|()| fs::read(&sealed).map_err(|e| format!("fuzz: {}: {e}", sealed.display())));
    match done {
        Ok(sealed_bytes) => format!(
            "  {n}: a {what}, {len} bytes, sealed as {name}, SHA-256 {}",
            crate::reproducible::hex(&origin_crypto::Sha256::digest(&sealed_bytes), "")
        ),
        Err(e) => {
            let _ = fs::remove_file(&sealed);
            format!("  {n}: a {what}, {len} bytes; not uploaded: {e}")
        }
    }
}

/// Minimizes a failing input with `cargo fuzz tmin`, its output hidden, and returns the smallest
/// form found (the ruling on Q8), or the input itself. `tmin` starts the fuzz target: the other
/// place `host_tools::FUZZ_RUNS` lists (decision item 365).
///
/// cargo-fuzz writes each smaller form into the fuzz folder's own `artifacts/<target>`, whatever
/// folder the input is in. The forms this call made, and only those, are moved beside the input
/// ([`smallest_made`]), where the audit searches for them.
fn minimize(root: &Path, target: Target, input: &Path, hidden_log: &Path) -> PathBuf {
    let made_in = root.join(FUZZ_DIR).join("artifacts").join(target.name);
    let before = minimized_in(&made_in);
    let mut c = offline(cargo());
    c.args(["fuzz", "tmin", "--fuzz-dir"])
        .arg(root.join(FUZZ_DIR))
        .args(["--sanitizer", "none", "--runs", "2000", target.name])
        .arg(input);
    if let Ok(c) = hidden(&mut c, hidden_log) {
        let _ = c.status();
    }
    smallest_made(&made_in, &before, input)
}

/// The smallest of `input` and the forms `tmin` made in `made_in` that `before` did not list,
/// each of those moved beside `input` first. A form that was there before, or that another input
/// left beside this one, is never taken for this input's.
fn smallest_made(made_in: &Path, before: &[PathBuf], input: &Path) -> PathBuf {
    let Some(dir) = input.parent() else {
        return input.to_path_buf();
    };
    minimized_in(made_in)
        .into_iter()
        .filter(|p| !before.contains(p))
        .filter_map(|p| {
            let to = dir.join(p.file_name()?);
            moved(&p, &to).then_some(to)
        })
        .chain(std::iter::once(input.to_path_buf()))
        .filter_map(|p| fs::metadata(&p).ok().map(|m| (m.len(), p)))
        .min_by_key(|(len, _)| *len)
        .map_or_else(|| input.to_path_buf(), |(_, p)| p)
}

/// The files `tmin` names `minimized-from-…` in `dir`.
fn minimized_in(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("minimized-from-"))
        })
        .collect()
}

/// Moves `from` to `to`, by a copy and a removal if a rename cannot; whether `to` now holds it.
fn moved(from: &Path, to: &Path) -> bool {
    if fs::rename(from, to).is_ok() {
        return true;
    }
    let copied = fs::copy(from, to).is_ok();
    if copied {
        let _ = fs::remove_file(from);
    }
    copied
}

/// Fails if cargo-fuzz is missing or is not the recorded release.
fn check_version() -> Result {
    let out = cargo()
        .args(["fuzz", "--version"])
        .output()
        .map_err(|e| format!("fuzz: cannot start cargo: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    if version_ok(&text) {
        Ok(())
    } else {
        Err(format!(
            "fuzz: cargo-fuzz is `{}`, and {CARGO_FUZZ} is the release recorded for TASKS item \
             144: `cargo install --locked cargo-fuzz --version 0.13.2`",
            text.trim()
        ))
    }
}

fn version_ok(text: &str) -> bool {
    text.trim() == CARGO_FUZZ
}

/// Fails if the repository's workspace resolves a crate only the fuzz workspace may take.
fn check_isolation(root_lock: &str) -> Result {
    let named: Vec<&str> = root_lock
        .lines()
        .filter_map(|l| l.trim().strip_prefix("name = \""))
        .filter_map(|l| l.strip_suffix('"'))
        .filter(|n| HOST_ONLY.contains(n))
        .collect();
    if named.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "fuzz: the repository's Cargo.lock resolves {}, which only tests/fuzz may take \
             (CLAUDE.md §5: host-only, and nothing that ships depends on them)",
            named.join(" and ")
        ))
    }
}

/// The size of each target's committed seeds, by target directory name.
fn seed_sizes(root: &Path) -> Result<Vec<(String, u64)>> {
    let mut sizes = Vec::new();
    let dir = root.join(SEEDS_DIR);
    for entry in fs::read_dir(&dir).map_err(|e| format!("fuzz: {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("fuzz: {}: {e}", dir.display()))?;
        let mut total = 0u64;
        for file in fs::read_dir(entry.path()).into_iter().flatten().flatten() {
            total += file.metadata().map(|m| m.len()).unwrap_or(0);
        }
        sizes.push((entry.file_name().to_string_lossy().into_owned(), total));
    }
    sizes.sort();
    Ok(sizes)
}

/// Fails if a target's seeds pass [`SEEDS_PER_TARGET`], all of them [`SEEDS_TOTAL`], or a
/// directory names no target.
fn check_seeds(sizes: &[(String, u64)]) -> Result {
    let mut total = 0u64;
    for (name, size) in sizes {
        if !TARGETS.iter().any(|t| t.name == name) {
            return Err(format!("fuzz: {SEEDS_DIR}/{name} is not a target's seeds"));
        }
        if *size > SEEDS_PER_TARGET {
            return Err(format!(
                "fuzz: {SEEDS_DIR}/{name} holds {size} bytes, past the cap of {SEEDS_PER_TARGET}"
            ));
        }
        total += size;
    }
    if total > SEEDS_TOTAL {
        return Err(format!(
            "fuzz: the seeds hold {total} bytes in all, past the cap of {SEEDS_TOTAL}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_and_a_long_local_run_refused() {
        let onbf = TARGETS[0];
        assert_eq!(parse(&["list"], false), Ok(Request::List));
        assert_eq!(
            parse(&["onbf_image"], false),
            Ok(Request::Run {
                target: onbf,
                seconds: DEFAULT_SECONDS
            })
        );
        assert_eq!(
            parse(&["onbf_image", "--seconds", "300"], false),
            Ok(Request::Run {
                target: onbf,
                seconds: 300
            })
        );
        assert!(parse(&["onbf_image", "--seconds", "301"], false).is_err());
        assert_eq!(
            parse(&["onbf_image", "--seconds", "600"], true),
            Ok(Request::Run {
                target: onbf,
                seconds: 600
            })
        );
        assert!(parse(&["onbf_image", "--seconds", "0"], true).is_err());
        assert!(parse(&["onbf_image", "--seconds", "ten"], true).is_err());
        assert!(parse(&["no_such_target"], false).is_err());
        assert!(
            parse(&[CONTROL], false).is_err(),
            "the control is not a target to fuzz"
        );
        assert_eq!(
            parse(&["replay", "aml", "x/crash-1"], false),
            Ok(Request::Replay {
                target: TARGETS[7],
                input: PathBuf::from("x/crash-1")
            })
        );
        assert!(parse(&[], false).is_err());
    }

    #[test]
    fn the_recorded_release_is_the_only_one_taken() {
        assert!(version_ok("cargo-fuzz 0.13.2\n"));
        assert!(!version_ok("cargo-fuzz 0.13.3\n"));
        assert!(!version_ok("error: no such command: `fuzz`"));
    }

    #[test]
    fn the_workspace_resolves_no_fuzzing_crate() {
        let lock = fs::read_to_string(repo_root().join("Cargo.lock")).unwrap();
        assert_eq!(check_isolation(&lock), Ok(()));
        // Planted: the same lock with libfuzzer-sys in it is refused.
        let planted =
            format!("{lock}\n[[package]]\nname = \"libfuzzer-sys\"\nversion = \"0.4.13\"\n");
        assert!(check_isolation(&planted).is_err());
        let planted = format!("{lock}\n[[package]]\nname = \"arbitrary\"\nversion = \"1.5.0\"\n");
        assert!(check_isolation(&planted).is_err());
    }

    #[test]
    fn the_fuzz_workspace_is_its_own_and_lists_every_target() {
        let root = repo_root();
        let workspace = fs::read_to_string(root.join("Cargo.toml")).unwrap();
        let members = workspace
            .split("\nmembers = [")
            .nth(1)
            .and_then(|m| m.split(']').next())
            .unwrap();
        assert!(
            !members.contains("tests/fuzz"),
            "the repository's workspace must not list the fuzz crates"
        );
        assert!(
            workspace.contains("\nexclude = [\"tests/fuzz\"]"),
            "the repository's workspace excludes the fuzz workspace by name"
        );
        let fuzz = fs::read_to_string(root.join(FUZZ_DIR).join("Cargo.toml")).unwrap();
        assert!(
            fuzz.contains("\n[workspace]\n"),
            "tests/fuzz is a workspace of its own"
        );
        for t in TARGETS {
            assert!(
                fuzz.contains(&format!(
                    "name = \"{}\"\npath = \"targets/{}.rs\"",
                    t.name, t.name
                )),
                "tests/fuzz/Cargo.toml has no [[bin]] for {}",
                t.name
            );
            assert!(
                root.join(FUZZ_DIR)
                    .join("targets")
                    .join(format!("{}.rs", t.name))
                    .is_file()
            );
            if let Some(dict) = t.dict {
                assert!(
                    root.join(FUZZ_DIR).join(dict).is_file(),
                    "{dict} is missing"
                );
            }
        }
        // A target's own control has a [[bin]] and a file of its own, is not a target to fuzz,
        // and calls the target's harness function with `_planted` added: so the target's file
        // must call that function itself, or its run would fuzz something else.
        for t in TARGETS {
            let Some(control) = t.control else {
                continue;
            };
            assert!(
                fuzz.contains(&format!(
                    "name = \"{control}\"\npath = \"targets/{control}.rs\""
                )),
                "tests/fuzz/Cargo.toml has no [[bin]] for the control {control}"
            );
            let targets = root.join(FUZZ_DIR).join("targets");
            let planted = fs::read_to_string(targets.join(format!("{control}.rs"))).unwrap();
            let own = fs::read_to_string(targets.join(format!("{}.rs", t.name))).unwrap();
            assert!(
                parse(&[control], false).is_err(),
                "the control {control} is not a target to fuzz"
            );
            let call = planted
                .lines()
                .find(|l| l.contains("_planted("))
                .map(|l| l.trim().trim_end_matches(';').replace("_planted(", "("))
                .unwrap_or_else(|| panic!("{control} calls no `_planted` function"));
            assert!(
                own.contains(&call),
                "{} does not call `{call}`, the function its control plants",
                t.name
            );
        }
        // Every [[bin]] but the smoke targets and the targets' controls is a target here.
        for line in fuzz.lines().filter_map(|l| l.strip_prefix("name = \"")) {
            let name = line.trim_end_matches('"');
            if name.starts_with("origin-fuzz")
                || name.starts_with("smoke_")
                || TARGETS.iter().any(|t| t.control == Some(name))
            {
                continue;
            }
            assert!(
                TARGETS.iter().any(|t| t.name == name),
                "{name} is not in TARGETS"
            );
        }
    }

    #[test]
    fn the_seeds_are_within_their_caps() {
        let sizes = seed_sizes(&repo_root()).unwrap();
        assert_eq!(check_seeds(&sizes), Ok(()));
        assert!(!sizes.is_empty(), "no seeds are committed");
        // Planted: one target past its cap, all past theirs, and a directory of no target.
        assert!(check_seeds(&[("aml".into(), SEEDS_PER_TARGET + 1)]).is_err());
        let many: Vec<(String, u64)> = TARGETS
            .iter()
            .map(|t| (t.name.to_string(), SEEDS_PER_TARGET))
            .collect();
        assert!(check_seeds(&many).is_err());
        assert!(check_seeds(&[("elsewhere".into(), 1)]).is_err());
    }

    #[test]
    fn every_seed_fits_its_target_s_largest_input() {
        // libFuzzer cuts a seed longer than `-max_len` without a word, so a committed input
        // would stop being itself.
        let root = repo_root();
        for t in TARGETS {
            let dir = root.join(SEEDS_DIR).join(t.name);
            for file in fs::read_dir(&dir).unwrap().flatten() {
                let len = file.metadata().unwrap().len();
                assert!(
                    usize::try_from(len).is_ok_and(|n| n <= t.max_len),
                    "{} is {len} bytes, past {}'s max_len of {}",
                    file.path().display(),
                    t.name,
                    t.max_len
                );
            }
        }
    }

    #[test]
    fn ci_fuzzes_every_target_and_nothing_else() {
        let ci = fs::read_to_string(repo_root().join(".github/workflows/ci.yml")).unwrap();
        let job = ci
            .split("\n  fuzz:\n")
            .nth(1)
            .expect("ci.yml has a job `fuzz`");
        let listed: Vec<&str> = job
            .split("\n        target:\n")
            .nth(1)
            .expect("the job `fuzz` has a matrix of targets")
            .lines()
            .map_while(|l| l.strip_prefix("          - "))
            .collect();
        let names: Vec<&str> = TARGETS.iter().map(|t| t.name).collect();
        assert_eq!(listed, names, "CI's fuzz matrix is not TARGETS, in order");
    }

    #[test]
    fn a_target_s_control_is_judged_by_what_it_kept_and_replayed() {
        let crash = PathBuf::from("a/crash-1");
        let oom = PathBuf::from("a/oom-2");
        let timeout = PathBuf::from("a/timeout-3");
        // The run: a crash only if the run failed on one.
        assert_eq!(
            control_crash(true, &[crash.clone(), timeout.clone()]),
            Ok(crash.as_path())
        );
        assert_eq!(
            control_crash(true, std::slice::from_ref(&oom)),
            Err(ControlMiss::NotACrash)
        );
        assert_eq!(control_crash(true, &[timeout]), Err(ControlMiss::NotACrash));
        assert_eq!(control_crash(true, &[]), Err(ControlMiss::NotReached));
        assert_eq!(control_crash(false, &[]), Err(ControlMiss::NotReached));
        assert_eq!(control_crash(false, &[crash]), Err(ControlMiss::NotReached));
        // The control's replay: failed, with its own plant's message.
        let message = "panicked at harness/src/mldsa.rs:207:5:\nplanted (mldsa65_finds): z";
        assert!(plant_shown(true, message, "mldsa65_finds"));
        assert!(!plant_shown(false, message, "mldsa65_finds"));
        assert!(!plant_shown(true, message, "other_finds"));
        assert!(!plant_shown(
            true,
            "ML-DSA-65 refused a committed vector",
            "mldsa65_finds"
        ));
        // The target's replay.
        assert_eq!(control_outcome(true, true), ControlOutcome::ThePlants);
        assert_eq!(control_outcome(true, false), ControlOutcome::Finding);
        assert_eq!(control_outcome(false, false), ControlOutcome::Finding);
        assert_eq!(control_outcome(false, true), ControlOutcome::Unexplained);
    }

    #[test]
    fn a_run_s_options_carry_the_limits() {
        let o = options(TARGETS[7], Path::new("/r"), 180, Path::new("/a"));
        assert!(o.contains(&"-max_total_time=180".to_string()));
        assert!(o.contains(&format!("-timeout={TIMEOUT_SECONDS}")));
        assert!(o.contains(&format!("-rss_limit_mb={RSS_LIMIT_MB}")));
        assert!(o.contains(&"-artifact_prefix=/a/".to_string()));
        assert!(
            o.iter()
                .any(|x| x.starts_with("-dict=") && x.ends_with("aml.dict"))
        );
        assert!(
            options(TARGETS[0], Path::new("/r"), 1, Path::new("/a"))
                .iter()
                .all(|x| !x.starts_with("-dict="))
        );
    }

    #[test]
    fn only_libfuzzer_s_failure_files_are_findings() {
        let dir = target_dir().join("xtask").join("fuzz-findings-test");
        fresh(&dir).unwrap();
        for name in [
            "crash-1",
            "timeout-2",
            "oom-3",
            "leak-4",
            "minimized-from-1",
            "slow-unit-5",
        ] {
            fs::write(dir.join(name), b"x").unwrap();
        }
        let found: Vec<String> = findings(&dir)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(found, ["crash-1", "leak-4", "oom-3", "timeout-2"]);
    }

    #[test]
    fn an_audit_is_asked_for_and_a_replay_is_refused_in_ci() {
        assert_eq!(
            parse(&["audit", "out.txt"], true),
            Ok(Request::Audit {
                output: PathBuf::from("out.txt")
            })
        );
        assert!(parse(&["replay", "aml", "x/crash-1"], true).is_err());
        assert!(parse(&["replay", "aml", "x/crash-1"], false).is_ok());
    }

    #[test]
    fn a_finding_s_kind_and_count_come_from_names_and_named_numbers() {
        assert_eq!(kind(Path::new("a/crash-1")), Some("crash"));
        assert_eq!(kind(Path::new("a/timeout-2")), Some("timeout"));
        assert_eq!(kind(Path::new("a/oom-3")), Some("oom"));
        assert_eq!(kind(Path::new("a/leak-4")), Some("leak"));
        assert_eq!(kind(Path::new("a/minimized-from-1")), None);
        assert_eq!(
            executions("#1 INITED\nstat::number_of_executed_units: 1234\nstat::peak_rss_mb: 50\n"),
            Some(1234)
        );
        assert_eq!(
            executions("stat::number_of_executed_units: 1\nstat::number_of_executed_units: 2\n"),
            Some(2)
        );
        // Only digits, from that field alone (FS3).
        assert_eq!(executions("stat::number_of_executed_units: 12ab\n"), None);
        assert_eq!(executions("0x4f,0x52,\nBase64: T1JHTg==\n"), None);
    }

    #[test]
    fn a_child_s_output_goes_to_the_hidden_log_and_nowhere_else() {
        let dir = target_dir().join("xtask").join("fuzz-hidden-test");
        fresh(&dir).unwrap();
        let log = dir.join("hidden.log");
        fs::write(&log, b"").unwrap();
        let mut child = Command::new("/bin/sh");
        child.args([
            "-c",
            "printf 'out:%s\\n' ORGN; printf 'err:%s\\n' ORGN >&2; cat",
        ]);
        let out = hidden(&mut child, &log).unwrap().output().unwrap();
        assert!(out.status.success());
        assert!(
            out.stdout.is_empty() && out.stderr.is_empty(),
            "the child's output reached its parent"
        );
        let kept = fs::read_to_string(&log).unwrap();
        assert!(
            kept.contains("out:ORGN") && kept.contains("err:ORGN"),
            "{kept}"
        );
    }

    #[test]
    fn tmin_s_forms_are_moved_beside_their_input_and_no_other_is_taken() {
        let work = crate::target_dir().join("xtask").join("fuzz-tmin-forms");
        let _ = fs::remove_dir_all(&work);
        let (beside, made_in) = (work.join("artifacts"), work.join("made"));
        fs::create_dir_all(&beside).unwrap();
        fs::create_dir_all(&made_in).unwrap();
        let input = beside.join("crash-1111111111111111111111111111111111111111");
        fs::write(&input, [7u8; 40]).unwrap();
        // Another input's form, already beside this one, and an older form tmin left.
        fs::write(beside.join("minimized-from-another"), [1u8; 2]).unwrap();
        fs::write(made_in.join("minimized-from-older"), [2u8; 3]).unwrap();
        let before = minimized_in(&made_in);
        assert_eq!(
            smallest_made(&made_in, &before, &input),
            input,
            "nothing new: the input"
        );
        // What this call's tmin made: two forms, and a file that is not one.
        fs::write(made_in.join("minimized-from-first"), [3u8; 20]).unwrap();
        fs::write(made_in.join("minimized-from-second"), [4u8; 10]).unwrap();
        fs::write(made_in.join("crash-other"), [5u8; 1]).unwrap();
        let smallest = smallest_made(&made_in, &before, &input);
        assert_eq!(smallest, beside.join("minimized-from-second"));
        assert_eq!(fs::read(&smallest).unwrap(), [4u8; 10]);
        assert!(beside.join("minimized-from-first").is_file());
        assert!(!made_in.join("minimized-from-first").exists());
        assert!(!made_in.join("minimized-from-second").exists());
        assert!(made_in.join("minimized-from-older").is_file());
        assert!(made_in.join("crash-other").is_file());
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn only_a_sealed_file_is_left_to_upload_and_its_line_shows_no_input() {
        let (key, cert) = seal::tests::small();
        let dir = target_dir().join("xtask").join("fuzz-sealed-line-test");
        fresh(&dir).unwrap();
        let input = dir.join("crash-0123456789abcdef0123456789abcdef01234567");
        let bytes = b"ORGN\x00\x01\x02\x03\xfe\xff smoke input".to_vec();
        fs::write(&input, &bytes).unwrap();
        let sealed_dir = dir.join(SEALED);
        let sealing = |recipient: Option<PathBuf>| Sealing {
            openssl: seal::find_openssl().unwrap(),
            recipient,
            hidden: dir.join("hidden.log"),
        };
        let shows_input = |line: &str| {
            audit::forms("crash-0123456789abcdef0123456789abcdef01234567", &bytes)
                .iter()
                .any(|(_, text)| line.as_bytes().windows(text.len()).any(|w| w == text))
        };
        let left = || fs::read_dir(&sealed_dir).map_or(0, |d| d.count());
        // No recipient: uploaded nowhere.
        let line = sealed_line(1, "crash", &input, &sealed_dir, "aml", &sealing(None));
        assert!(
            line.contains("not uploaded") && !shows_input(&line),
            "{line}"
        );
        assert_eq!(left(), 0);
        // A seal that fails leaves nothing behind, and never the input in the clear (P6).
        let line = sealed_line(
            1,
            "crash",
            &input,
            &sealed_dir,
            "aml",
            &sealing(Some(dir.join("no-such-recipient.pem"))),
        );
        assert!(
            line.contains("not uploaded") && !shows_input(&line),
            "{line}"
        );
        assert_eq!(left(), 0, "a failed seal left a file to upload");
        // Sealed: one file, which opens to the input and is not it.
        let line = sealed_line(
            2,
            "crash",
            &input,
            &sealed_dir,
            "aml",
            &sealing(Some(cert.clone())),
        );
        assert!(
            line.contains("sealed as aml-2.p7m") && !shows_input(&line),
            "{line}"
        );
        assert_eq!(left(), 1);
        let sealed = fs::read(sealed_dir.join("aml-2.p7m")).unwrap();
        assert!(!sealed.windows(bytes.len()).any(|w| w == bytes.as_slice()));
        let opened = seal::tests::open(
            &sealed_dir.join("aml-2.p7m"),
            key,
            cert,
            &dir.join("opened"),
        );
        assert_eq!(opened.as_deref(), Ok(bytes.as_slice()));
    }

    /// The fuzz job of `ci`, up to the next job.
    fn fuzz_job(ci: &str) -> &str {
        let job = ci
            .split("\n  fuzz:\n")
            .nth(1)
            .expect("ci.yml has a job `fuzz`");
        let end = job
            .match_indices("\n  ")
            .find(|(i, _)| !job[i + 3..].starts_with(' '))
            .map_or(job.len(), |(i, _)| i);
        &job[..end]
    }

    /// What in `ci`'s fuzz job would let an input out in the clear (FZ3 (c), FS4, FS5 (c)).
    fn fuzz_job_problems(ci: &str) -> Vec<String> {
        let job = fuzz_job(ci);
        let mut problems = Vec::new();
        let uploads: Vec<&str> = job
            .split("uses: actions/upload-artifact@")
            .skip(1)
            .collect();
        if uploads.len() != 1 {
            problems.push(format!("{} uploads, not one", uploads.len()));
        }
        for upload in &uploads {
            let path = upload.lines().find_map(|l| l.trim().strip_prefix("path: "));
            if path != Some("target/fuzz/${{ matrix.target }}/sealed") {
                problems.push(format!("an upload of {path:?}, not the sealed folder"));
            }
        }
        for refused in [
            "actions/cache",
            "cache:",
            "/artifacts",
            "/corpus",
            "fuzz-hidden",
        ] {
            if job.contains(refused) {
                problems.push(format!("`{refused}` in the job"));
            }
        }
        for needed in [
            "set -o pipefail\n",
            "cargo --locked xtask fuzz \"$TARGET\" --seconds 180 2>&1 | tee \
             \"$RUNNER_TEMP/fuzz-job-output.txt\"\n",
            "if: always()\n        run: cargo --locked xtask fuzz audit \
             \"$RUNNER_TEMP/fuzz-job-output.txt\"\n",
        ] {
            if !job.contains(needed) {
                problems.push(format!("no `{}`", needed.trim()));
            }
        }
        problems
    }

    /// What outside `ci.yml`'s fuzz job, in the workflow `name` with text `text`, runs a fuzzer
    /// or reaches what one leaves (FZ4).
    fn fuzzing_elsewhere(name: &str, text: &str) -> Vec<String> {
        let rest = if name == "ci.yml" {
            text.replace(fuzz_job(text), "")
        } else {
            text.to_string()
        };
        // What runs, not what the comments say about the fuzz job.
        let rest: Vec<&str> = rest
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .collect();
        let rest = rest.join(
            "
",
        );
        [
            "xtask fuzz",
            "cargo fuzz",
            "cargo-fuzz",
            "target/fuzz",
            "fuzz-hidden",
        ]
        .iter()
        .filter(|word| rest.contains(*word))
        .map(|word| format!("{name}: `{word}` outside ci.yml's fuzz job"))
        .collect()
    }

    #[test]
    fn only_ci_s_fuzz_job_fuzzes() {
        let dir = repo_root().join(".github/workflows");
        let mut seen = Vec::new();
        let mut names = Vec::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = fs::read_to_string(&path).unwrap();
            seen.extend(fuzzing_elsewhere(&name, &text));
            names.push(name);
        }
        assert!(names.iter().any(|n| n == "ci.yml"), "{names:?}");
        assert_eq!(seen, Vec::<String>::new());
        // Planted: a fuzzer run in another workflow, and an upload of the work folder elsewhere.
        assert!(!fuzzing_elsewhere("other.yml", "      - run: cargo xtask fuzz aml\n").is_empty());
        let ci = fs::read_to_string(dir.join("ci.yml")).unwrap();
        let elsewhere = ci.replace(
            "path: target/xtask/deny",
            "path: |\n            target/xtask/deny\n            target/fuzz",
        );
        assert_ne!(elsewhere, ci);
        assert!(!fuzzing_elsewhere("ci.yml", &elsewhere).is_empty());
    }

    #[test]
    fn ci_uploads_only_sealed_inputs_caches_nothing_and_audits_its_log() {
        let ci = fs::read_to_string(repo_root().join(".github/workflows/ci.yml")).unwrap();
        assert_eq!(fuzz_job_problems(&ci), Vec::<String>::new());
        let sealed = "path: target/fuzz/${{ matrix.target }}/sealed";
        // Planted: an upload in the clear, a second upload, a cache, and no audit or pipefail.
        let clear = ci.replace(sealed, "path: target/fuzz/${{ matrix.target }}/artifacts");
        assert!(!fuzz_job_problems(&clear).is_empty());
        let second = ci.replace(
            "      - name: Keep the sealed findings\n",
            "      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9\n        \
             with:\n          path: target/fuzz\n      - name: Keep the sealed findings\n",
        );
        assert!(!fuzz_job_problems(&second).is_empty());
        let cache = ci.replace(
            "      - name: Keep the sealed findings\n",
            "      - uses: actions/cache@v4\n        with:\n          path: target\n          \
             key: fuzz\n      - name: Keep the sealed findings\n",
        );
        assert!(!fuzz_job_problems(&cache).is_empty());
        let no_audit = ci.replace("xtask fuzz audit", "xtask fuzz list");
        assert!(!fuzz_job_problems(&no_audit).is_empty());
        let no_pipefail = ci.replace("          set -o pipefail\n", "");
        assert!(!fuzz_job_problems(&no_pipefail).is_empty());
        for planted in [&clear, &second, &cache] {
            assert_ne!(planted, &ci, "a plant did not change the file");
        }
    }
}
