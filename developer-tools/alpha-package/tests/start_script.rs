//! `start.sh` run as a person runs it, with a small program in QEMU's place (TASKS item 253, P3).
//!
//! The package here is whole but tiny, and the program in QEMU's place writes down what it was
//! given. So every way a start can end before a machine runs is tried in a moment, in every shell
//! of this host that a person's `sh` may be. `cargo xtask package-test` starts the real one.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use alpha_package::contents::{self, Parts};
use alpha_package::launcher::{PROCESSOR_NEEDS, TESTED, Texts};
use alpha_package::manifest::{self, Identity};
use alpha_package::zip::Entry;

const LAST_LINE: &str = "kernel: the end";
const RESULT: &str = "kernel: RESULT: ";
const PASSED: &str = "all 84 checks passed.";
const EXPECTED: &str = "as expected here.";
const PARTS: &str = "kernel: did not work: ";
const VERDICT: &str = "kernel: verdict: ";
const LATE: &str = "came late (";

/// What the program in QEMU's place does when it is told to start a machine.
const FINISHES: &str = "printf 'a: first\\r\\nkernel: verdict: degraded: 8 of 9 proofs passed; failed: speculation controls\\r\\nkernel: RESULT: 8 of 9 checks passed. 1 FAILED, as expected here.\\r\\nkernel: the end\\r\\n' >arnava-log.txt; exec sleep 60";
/// What a start says of that record.
const ITS_RESULT: &str =
    "\n  8 of 9 checks passed. 1 FAILED, as expected here.\n  FAILED: speculation controls\n";

/// An unpacked package in a folder of its own, removed with this, and a QEMU beside it.
struct Tester {
    root: PathBuf,
    shell: &'static str,
}

impl Drop for Tester {
    fn drop(&mut self) {
        let _ = Command::new("chmod")
            .arg("-R")
            .arg("u+w")
            .arg(&self.root)
            .status();
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// How a start ended: its status, and all it said.
#[derive(Debug)]
struct Ended {
    status: Option<i32>,
    said: String,
}

impl Ended {
    fn new(output: &Output) -> Self {
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Self {
            status: output.status.code(),
            said: text(&output.stdout) + &text(&output.stderr),
        }
    }

    /// Fails unless it refused to start, with each of `words`.
    fn refused(&self, words: &[&str]) {
        assert_eq!(self.status, Some(1), "{}", self.said);
        assert!(
            self.said.ends_with("The System was not started.\n"),
            "{}",
            self.said
        );
        self.said_all(words);
    }

    fn said_all(&self, words: &[&str]) {
        for word in words {
            assert!(
                self.said.contains(word),
                "{word:?} is missing: {}",
                self.said
            );
        }
    }
}

impl Tester {
    /// A tester whose package's folder has a space, a comma and a letter outside ASCII.
    fn new(name: &str, shell: &'static str) -> Tester {
        let shell_name = shell.replace('/', "-");
        let root = std::env::temp_dir().join(format!(
            "alpha-package-{name}{shell_name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let tester = Tester { root, shell };
        fs::create_dir_all(tester.folder()).expect("a folder to test in");
        for file in contents::files(&parts()) {
            write(
                &tester.folder().join(&file.name),
                &file.bytes,
                if file.executable { 0o755 } else { 0o644 },
            );
        }
        tester.has_qemu(FINISHES, "none\ncocoa");
        tester.has_firmware(
            "60-plain.json",
            "code, 1.fd",
            &list("code, 1.fd", "split", ""),
        );
        tester
    }

    fn folder(&self) -> PathBuf {
        self.root.join("Päckchen, neu")
    }

    /// Where QEMU is.
    fn qemu(&self) -> PathBuf {
        self.root.join("prefix/bin/qemu-system-x86_64")
    }

    fn lists(&self) -> PathBuf {
        self.root.join("prefix/share/qemu/firmware")
    }

    /// A QEMU that writes each word it is given on a line of `given`, and then does `starts`.
    fn has_qemu(&self, starts: &str, displays: &str) {
        let script = format!(
            "#!/bin/sh\ncase $1:${{2:-}} in\n--version:*) echo 'QEMU emulator version 9.0.4 (Debian 1:9.0.4)'; exit ;;\n-display:help) echo 'Available display backend types:'; echo '{displays}'; exit ;;\nesac\nfor word in \"$@\"; do printf '%s\\n' \"$word\"; done >'{}'\n{starts}\n",
            self.root.join("given").display()
        );
        write(&self.qemu(), script.as_bytes(), 0o755);
    }

    /// A firmware list called `name`, `text` with `@ROOT@` for the folder of its files.
    fn has_firmware(&self, name: &str, code: &str, text: &str) {
        let files = self.root.join("firmware");
        write(&files.join(code), b"code", 0o444);
        write(&files.join("variables.fd"), b"variables", 0o444);
        let text = text.replace("@ROOT@", files.to_str().expect("UTF-8"));
        write(&self.lists().join(name), text.as_bytes(), 0o644);
    }

    /// Changes `from` to `to` in the script, and its line in the manifest with it.
    fn script_says(&self, from: &str, to: &str) {
        let path = self.folder().join("start.sh");
        let before = fs::read(&path).expect("the script");
        let text = String::from_utf8(before.clone()).expect("UTF-8");
        assert!(text.contains(from), "{from}");
        let after = text.replace(from, to);
        fs::write(&path, &after).expect("the script");
        let manifest = self.folder().join(manifest::NAME);
        let lines = fs::read_to_string(&manifest).expect("the manifest");
        let sums = [before.as_slice(), after.as_bytes()].map(manifest::sha256);
        assert!(lines.contains(&sums[0]));
        fs::write(manifest, lines.replace(&sums[0], &sums[1])).expect("the manifest");
    }

    /// Whatever this host is: a PC with Linux, whose KVM and processor are two files here, which
    /// this makes the script read. Neither is there yet.
    fn is_a_linux_pc(&self) -> LinuxPc {
        let pc = LinuxPc {
            kvm: self.root.join("kvm"),
            processor: self.root.join("cpuinfo"),
        };
        let uname = self.qemu().with_file_name("uname");
        write(&uname, b"#!/bin/sh\necho 'Linux x86_64'\n", 0o755);
        self.script_says("/dev/kvm", pc.kvm.to_str().expect("UTF-8"));
        self.script_says("/proc/cpuinfo", pc.processor.to_str().expect("UTF-8"));
        pc
    }

    /// The command that starts the package, in an environment that has nothing of this host's but
    /// the system's own programs.
    fn command(&self, options: &[&str]) -> Command {
        let mut command = Command::new(self.shell);
        command
            .arg(self.folder().join("start.sh"))
            .args(options)
            .current_dir("/")
            .env_clear()
            .env("HOME", self.root.join("home"))
            .env(
                "PATH",
                format!(
                    "{}:/usr/bin:/bin:/usr/sbin:/sbin",
                    self.qemu().parent().expect("a folder").display()
                ),
            )
            .stdin(Stdio::null());
        command
    }

    fn starts(&self, options: &[&str]) -> Ended {
        Ended::new(&self.command(options).output().expect("a shell"))
    }

    /// The words QEMU was given, or none if it was not started.
    fn given(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("given"))
            .map(|text| text.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }

    fn file(&self, name: &str) -> Vec<u8> {
        fs::read(self.folder().join(name)).unwrap_or_default()
    }
}

/// The two files of [`Tester::is_a_linux_pc`].
struct LinuxPc {
    kvm: PathBuf,
    processor: PathBuf,
}

impl LinuxPc {
    /// Its processor has `flags`, by Linux's names.
    fn has(&self, flags: &str) {
        let text = format!("processor\t: 0\nflags\t\t: vme {flags} ht\n");
        write(&self.processor, text.as_bytes(), 0o644);
    }

    /// Everybody may use KVM, and the processor has what the system needs.
    fn lends_its_processor(&self) {
        self.has(&PROCESSOR_NEEDS.map(|(_, linux)| linux).join(" "));
        write(&self.kvm, b"", 0o600);
    }
}

fn write(path: &Path, bytes: &[u8], mode: u32) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
    let _ = fs::remove_file(path);
    fs::write(path, bytes).expect("a file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("its mode");
}

fn parts() -> Parts {
    let file = |name: &str, bytes: &[u8]| Entry {
        name: name.into(),
        bytes: bytes.into(),
        executable: false,
    };
    Parts {
        identity: Identity {
            release: "The System 1.2.3, build 0".into(),
            commit: "0123456789abcdef".into(),
            compiler: "rustc 9".into(),
        },
        texts: Texts {
            name: "The System".into(),
            version: "1.2.3, build 0".into(),
            limits: vec!["Never use it for $(real) data.".into()],
            result: RESULT.into(),
            passed: PASSED.into(),
            expected: EXPECTED.into(),
            parts: PARTS.into(),
            verdict: VERDICT.into(),
            last_line: LAST_LINE.into(),
            late: LATE.into(),
        },
        boot: vec![file("EFI/BOOT/BOOTX64.EFI", b"loader")],
        test_disk: b"disk".into(),
        network: vec![file("initramfs.tar", b"tar")],
        licences: vec![file("LICENSE-MIT", b"mit")],
    }
}

/// A firmware list in the form QEMU's are, for `code` in `@ROOT@`.
fn list(code: &str, mode: &str, features: &str) -> String {
    format!(
        r#"{{
    "description": "UEFI firmware for x86_64",
    "interface-types": [ "uefi" ],
    "mapping": {{
        "device": "flash",
        "mode": "{mode}",
        "executable": {{
            "filename": "@ROOT@/{code}",
            "format": "raw"
        }},
        "nvram-template": {{
            "format" : "raw",
            "filename" : "@ROOT@/variables.fd"
        }}
    }},
    "targets": [ {{ "architecture": "x86_64", "machines": [ "pc-i440fx-*", "pc-q35-*" ] }} ],
    "features": [ "acpi-s3", {features} "verbose-dynamic" ]
}}
"#
    )
}

/// Every shell of this host that can be a person's `sh`.
fn shells() -> Vec<&'static str> {
    ["/bin/sh", "/bin/dash", "/bin/bash"]
        .into_iter()
        .filter(|shell| Path::new(shell).exists())
        .collect()
}

fn in_each_shell(name: &str, test: impl Fn(&Tester)) {
    for shell in shells() {
        test(&Tester::new(name, shell));
    }
}

/// Where in `words` an option's value is.
fn value<'a>(words: &'a [String], option: &str, starts: &str) -> &'a str {
    words
        .windows(2)
        .find(|pair| pair[0] == option && pair[1].starts_with(starts))
        .map_or("", |pair| &pair[1])
}

#[test]
fn a_start_without_a_window_ends_by_itself_and_says_how() {
    in_each_shell("headless", |tester| {
        let ended = tester.starts(&["--headless", "--software"]);
        assert_eq!(ended.status, Some(0), "{}", ended.said);
        ended.said_all(&[
            "The System 1.2.3, build 0, a development snapshot\n",
            "  * Never use it for $(real) data.\n",
            &format!("QEMU: 9.0.4. The System was tested with {TESTED}.\n"),
            "software processor, which is much slower",
            &format!("{ITS_RESULT}The full record is in "),
        ]);
        let given = tester.given();
        assert_eq!(value(&given, "-name", ""), "The System");
        assert_eq!(value(&given, "-display", ""), "none");
        assert_eq!(value(&given, "-serial", ""), "file:arnava-log.txt");
        assert_eq!(value(&given, "-cpu", ""), "max");
        // The firmware's own file is only read, and a comma in its path is QEMU's way of writing it.
        let code = value(&given, "-drive", "if=pflash,format=raw,readonly=on,file=");
        assert!(code.ends_with("/firmware/code,, 1.fd"), "{code}");
        // What the machine writes is a copy, which it can write to whatever the first one's mode is.
        assert_eq!(tester.file("run/firmware-variables.fd"), b"variables");
        assert_eq!(tester.file("run/test-disk.img"), b"disk");
        for name in ["firmware-variables.fd", "test-disk.img"] {
            let copy = fs::metadata(tester.folder().join("run").join(name)).expect("the copy");
            assert_ne!(copy.permissions().mode() & 0o200, 0, "{name}");
        }
        assert!(!tester.folder().join("run/process").exists());
        // The next start keeps this record.
        let first = tester.file("arnava-log.txt");
        assert_eq!(tester.starts(&["--headless"]).status, Some(0));
        assert_eq!(tester.file("arnava-log-before.txt"), first);
    });
}

#[test]
fn a_start_with_a_window_takes_the_one_qemu_has() {
    let mac =
        "To make it larger: in its View menu choose Zoom To Fit, then click its green button.";
    let gtk =
        "To make it larger or smaller: press Ctrl, Alt and the plus or the minus key together.";
    let back = [
        "Your mouse pointer can leave the window, whatever its title says. If not, press Control, Option and G together.",
        "Your mouse pointer can leave the window, whatever its title says. If not, press Ctrl, Alt and G together.",
    ];
    for (displays, window, size, keys) in [
        (
            "none\ncurses\ncocoa\ndbus",
            "cocoa,show-cursor=on",
            mac,
            back[0],
        ),
        ("none\ngtk\nsdl\negl-headless", "gtk", gtk, back[1]),
        ("sdl\nnone", "sdl,show-cursor=on", "", back[1]),
    ] {
        let tester = Tester::new("window", "/bin/sh");
        tester.has_qemu(&FINISHES.replace("; exec sleep 60", ""), displays);
        let ended = tester.starts(&[]);
        assert_eq!(ended.status, Some(0), "{}", ended.said);
        ended.said_all(&[
            "To leave, close that window.",
            "checked itself and finished",
        ]);
        assert_eq!(value(&tester.given(), "-display", ""), window);
        for (words, told) in [(mac, size), (gtk, size), (back[0], keys), (back[1], keys)] {
            assert_eq!(ended.said.contains(words), words == told, "{}", ended.said);
        }
    }
    let tester = Tester::new("no-window", "/bin/sh");
    tester.has_qemu(FINISHES, "none\ngtk-of-another-kind\ncurses");
    let words = ["no window of its own", "sh start.sh --headless"];
    tester.starts(&[]).refused(&words);
    assert_eq!(tester.given(), [""; 0]);
}

#[test]
fn a_damaged_package_is_not_started() {
    in_each_shell("damaged", |tester| {
        let names: Vec<String> = contents::files(&parts())
            .into_iter()
            .map(|file| file.name)
            .collect();
        for name in &names {
            let path = tester.folder().join(name);
            let good = fs::read(&path).expect("the file");
            let mut bad = good.clone();
            // The script's last byte ends a comment of nothing, and the manifest's a name.
            match name.as_str() {
                "start.sh" => bad.extend_from_slice(b"# one more line\n"),
                "MANIFEST.txt" => {
                    let last = bad.len() - 2;
                    bad[last] ^= 1;
                }
                _ => bad[0] ^= 1,
            }
            fs::write(&path, &bad).expect("the file");
            let ended = tester.starts(&["--headless"]);
            ended.refused(&["missing or damaged"]);
            if name != "MANIFEST.txt" {
                ended.said_all(&[&format!("{name}: FAILED")]);
            }
            fs::write(&path, good).expect("the file");
        }
        fs::remove_file(tester.folder().join("LICENSE-MIT")).expect("the file");
        tester.starts(&["--headless"]).refused(&["LICENSE-MIT"]);
        fs::remove_file(tester.folder().join("MANIFEST.txt")).expect("the file");
        let words = ["Unpack the whole ZIP file first"];
        tester.starts(&["--headless"]).refused(&words);
        assert_eq!(tester.given(), [""; 0]);
    });
}

#[test]
fn what_is_missing_is_named() {
    in_each_shell("missing", |tester| {
        tester
            .starts(&["--fast"])
            .refused(&["Usage: ", "\"--fast\""]);
        tester.starts(&["--headless", "x"]).refused(&["\"x\""]);

        // This host may have a QEMU and a firmware of its own: the script is told of neither.
        let folders = "/opt/homebrew/bin /usr/local/bin /opt/local/bin";
        tester.script_says(folders, "/nowhere/bin");
        tester.script_says(" /usr/share/qemu/firmware", " /nowhere/usr");
        tester.script_says("/etc/qemu/firmware", "/nowhere/etc");
        let mut command = tester.command(&["--headless"]);
        let without = command
            .env("PATH", "/usr/bin:/bin")
            .output()
            .expect("a shell");
        if !Path::new("/usr/bin/qemu-system-x86_64").exists() {
            Ended::new(&without).refused(&["It needs QEMU", "/nowhere/bin"]);
        }
        fs::remove_dir_all(tester.lists()).expect("the lists");
        let words = ["not its UEFI firmware", "/nowhere/usr", "/nowhere/etc"];
        tester.starts(&["--headless"]).refused(&words);
        assert_eq!(tester.given(), [""; 0]);
    });
}

/// QEMU 8.2.2, which Ubuntu 24.04 has, can start the system through KVM alone.
#[test]
fn an_older_qemu_is_not_started_with_its_software_processor() {
    in_each_shell("older", |tester| {
        let qemu = fs::read_to_string(tester.qemu()).expect("the stand-in for QEMU");
        write(
            &tester.qemu(),
            qemu.replace("9.0.4", "8.2.2").as_bytes(),
            0o755,
        );
        let always = ["Your QEMU is 8.2.2.", "no x2APIC", "QEMU 9.0."];
        let refused = |options: &[&str], words: &[&str]| {
            let ended = tester.starts(options);
            ended.refused(&always);
            ended.said_all(words);
            assert_eq!(tester.given(), [""; 0]);
        };
        let pc = tester.is_a_linux_pc();
        let flags = PROCESSOR_NEEDS.map(|(_, linux)| linux).join(" ");

        pc.has(&flags);
        refused(&["--headless"], &["\nPlease get a newer QEMU.\n"]);
        write(&pc.kvm, b"", 0o000);
        refused(&["--headless"], &["through KVM", "an administrator"]);
        write(&pc.kvm, b"", 0o600);
        let without = ["start this without --software"];
        refused(&["--headless", "--software"], &without);
        pc.has(&flags.replace(" avx2 ", " "));
        let lacks = ["needs: avx2.", "\nPlease get a newer QEMU.\n"];
        refused(&["--headless"], &lacks);

        pc.lends_its_processor();
        let ended = tester.starts(&["--headless"]);
        assert_eq!(ended.status, Some(0), "{}", ended.said);
        ended.said_all(&["own, through KVM.", "checked itself and finished"]);
        let given = tester.given();
        let machine = value(&given, "-machine", "");
        assert!(machine.contains(",accel=kvm,"), "{machine}");
    });
}

/// With a window or without one, the result is the last page's own sentence, which says whether a failure is
/// expected, and under it stand the names of the checks that failed. The start file itself judges nothing: where
/// the record has no such sentence, it says what the checks came to, and no more.
#[test]
fn the_result_is_the_last_pages_own_sentence() {
    in_each_shell("results", |tester| {
        tester.is_a_linux_pc().lends_its_processor();
        for (verdict, result, says) in [
            (
                "84 of 84 proofs passed",
                "all 84 checks passed.",
                "all 84 checks passed.",
            ),
            (
                "84 of 84 proofs passed",
                "all 84 checks passed, but the picture FAILED. Please report it.",
                "all 84 checks passed, but the picture FAILED. Please report it.",
            ),
            (
                "degraded: 82 of 84 proofs passed; failed: remapped I/O APIC, speculation controls",
                "82 of 84 checks passed. 2 FAILED, as expected here.",
                "82 of 84 checks passed. 2 FAILED, as expected here.\n  FAILED: remapped I/O APIC, speculation controls",
            ),
            (
                "degraded: 82 of 83 proofs passed; 1 did not run; failed: NVMe (no storage)",
                "82 of 84 checks passed. 1 FAILED, 1 did not run. Please report it.",
                "82 of 84 checks passed. 1 FAILED, 1 did not run. Please report it.\n  FAILED: NVMe (no storage)",
            ),
            (
                "degraded: 80 of 80 proofs passed; 4 did not run",
                "80 of 84 checks passed. 4 did not run. Please report it.",
                "80 of 84 checks passed. 4 did not run. Please report it.",
            ),
            (
                "degraded: 83 of 84 proofs passed; failed: speculation controls",
                "",
                "degraded: 83 of 84 checks passed; failed: speculation controls",
            ),
            ("84 of 84 proofs passed", "", "84 of 84 checks passed"),
        ] {
            let record = if result.is_empty() {
                format!("{VERDICT}{verdict}")
            } else {
                format!("{VERDICT}{verdict}\\r\\n{RESULT}{result}")
            };
            let finishes =
                format!("printf 'a: first\\r\\n{record}\\r\\n{LAST_LINE}\\r\\n' >arnava-log.txt");
            tester.has_qemu(&finishes, "gtk");
            for options in [&[][..], &["--software"], &["--headless"]] {
                let ended = tester.starts(options);
                assert_eq!(ended.status, Some(0), "{}", ended.said);
                ended.said_all(&[&format!(
                    " finished. Its result:\n  {says}\nThe full record is in "
                )]);
            }
        }
    });
}

/// What a start says of a timer that came late.
const SAYS: &str =
    "  Your computer was probably busy or slow, so some checks took longer. That is no fault.\n";

/// The parts that did not work have a line under the checks that failed, and a late timer is called no fault only under
/// the two results that say that nothing is wrong: never under one that asks for a report, never under one that is cut
/// or mixed with another line, and never where the record has none.
#[test]
fn a_late_timer_is_no_excuse_for_what_is_to_be_reported() {
    in_each_shell("parts", |tester| {
        let one = "degraded: 83 of 84 proofs passed; failed: speculation controls";
        let expected = "83 of 84 checks passed. 1 FAILED, as expected here.";
        let report = "83 of 84 checks passed. 1 FAILED. Please report it.";
        let failed = "  FAILED: speculation controls\n";
        for (verdict, result, parts, says) in [
            (one, expected, "", format!("  {expected}\n{failed}{SAYS}")),
            (one, report, "", format!("  {report}\n{failed}")),
            (
                one,
                report,
                "disk, picture",
                format!("  {report}\n{failed}  Did not work, or was not tested: disk, picture\n"),
            ),
            (
                "84 of 84 proofs passed",
                "all 84 checks passed.",
                "",
                format!("  all 84 checks passed.\n{SAYS}"),
            ),
            (
                "84 of 84 proofs passed",
                "all 84 checks passed, but a part was not tested. Please report it.",
                "network",
                "  all 84 checks passed, but a part was not tested. Please report it.\n  Did not work, or was not tested: network\n".into(),
            ),
            (
                one,
                "",
                "",
                "  degraded: 83 of 84 checks passed; failed: speculation controls\n".into(),
            ),
            ("84 of 84 proofs passed", "", "", "  84 of 84 checks passed\n".into()),
            (
                one,
                "83 of 84 checks passed. 1 FAILED, as exp",
                "",
                format!("  83 of 84 checks passed. 1 FAILED, as exp\n{failed}"),
            ),
            (
                one,
                "83 of 84 checks passed.",
                "",
                format!("  83 of 84 checks passed.\n{failed}"),
            ),
            (
                one,
                "83 of 84 checks passed. 1 FAILED, as expected here. Processor 1 started",
                "",
                format!("  83 of 84 checks passed. 1 FAILED, as expected here. Processor 1 started\n{failed}"),
            ),
            (
                "84 of 84 proofs passed",
                "all 84 checks passed. all 84 checks passed.",
                "",
                "  all 84 checks passed. all 84 checks passed.\n".into(),
            ),
        ] {
            let mut record = format!("kernel: 50 came late (1 s)\\r\\n{VERDICT}{verdict}\\r\\n");
            for (begins, rest) in [(RESULT, result), (PARTS, parts)] {
                if !rest.is_empty() {
                    record += &format!("{begins}{rest}\\r\\n");
                }
            }
            let finishes = format!("printf '{record}{LAST_LINE}\\r\\n' >arnava-log.txt");
            tester.has_qemu(&finishes, "gtk");
            for options in [&[][..], &["--headless"]] {
                let ended = tester.starts(options);
                assert_eq!(ended.status, Some(0), "{}", ended.said);
                ended.said_all(&[&format!(
                    " finished. Its result:\n{says}The full record is in "
                )]);
            }
        }
    });
}

/// A start that finished as expected, whose record has the kernel's words for a late timer, ends with one line
/// about it, after the result. No other start does.
#[test]
fn a_busy_or_slow_computer_is_told_of() {
    in_each_shell("late", |tester| {
        let at_once = FINISHES.replace("; exec sleep 60", "");
        for (runs, line, says) in [
            (at_once.as_str(), "kernel: 50 came late (1 s)", true),
            (&at_once, "kernel: 50 came", false),
            ("", "kernel: 50 came late (1 s)", false),
        ] {
            let runs = format!("{runs}\necho '{line}' >>arnava-log.txt");
            tester.has_qemu(&runs, "gtk");
            let ended = tester.starts(&[]);
            assert_eq!(ended.status, Some(0), "{}", ended.said);
            let after = format!("{ITS_RESULT}{SAYS}The full record is in ");
            assert_eq!(ended.said.contains(&after), says, "{}", ended.said);
            assert_eq!(ended.said.contains("probably"), says, "{}", ended.said);
        }
    });
}

#[test]
fn an_administrator_is_refused() {
    in_each_shell("root", |tester| {
        let id = tester.root.join("prefix/bin/id");
        write(&id, b"#!/bin/sh\necho 0\n", 0o755);
        tester.starts(&["--headless"]).refused(&["without sudo"]);
        assert!(!tester.folder().join("run").exists());
        assert_eq!(tester.given(), [""; 0]);
    });
}

/// As on a Mac whose owner did not let Terminal read the folder: the files are there.
#[test]
fn files_that_cannot_be_read_are_not_called_damaged() {
    in_each_shell("unread", |tester| {
        let manifest = tester.folder().join(manifest::NAME);
        let mode = fs::Permissions::from_mode(0o000);
        fs::set_permissions(manifest, mode).expect("its mode");
        let ended = tester.starts(&["--headless"]);
        ended.refused(&["cannot be read", "to your home folder"]);
        assert!(!ended.said.contains("damaged"), "{}", ended.said);
    });
}

#[test]
fn a_folder_that_cannot_be_written_is_refused() {
    in_each_shell("read-only", |tester| {
        let mode = |mode| fs::Permissions::from_mode(mode);
        fs::set_permissions(tester.folder(), mode(0o555)).expect("its mode");
        // An administrator writes there whatever its mode is.
        if fs::write(tester.folder().join("x"), b"").is_err() {
            tester
                .starts(&["--headless"])
                .refused(&["cannot be written to"]);
            assert_eq!(tester.given(), [""; 0]);
        }
    });
}

#[test]
fn the_firmware_is_the_one_that_qemus_lists_put_first() {
    // Each of these comes before the good one by its name, and is not for this machine.
    let good = list("1.fd", "split", "");
    let unfit = [
        ("10-keys.json", list("2.fd", "split", "\"enrolled-keys\",")),
        ("11-smm.json", list("2.fd", "split", "\"requires-smm\",")),
        ("12-one-file.json", list("2.fd", "combined", "")),
        ("13-memory.json", good.replace("\"flash\"", "\"memory\"")),
        (
            "14-arm.json",
            good.replace("x86_64", "aarch64").replace("/1.fd", "/2.fd"),
        ),
        (
            "15-pc.json",
            good.replace("pc-q35-*", "pc-i440fx-*")
                .replace("/1.fd", "/2.fd"),
        ),
        (
            "16-bios.json",
            good.replace("\"uefi\"", "\"bios\"")
                .replace("/1.fd", "/2.fd"),
        ),
        (
            "17-qcow2.json",
            good.replace("raw", "qcow2").replace("/1.fd", "/2.fd"),
        ),
        ("18-gone.json", good.replace("/1.fd", "/gone.fd")),
        ("19-escaped.json", good.replace("/1.fd", "/\\u0032.fd")),
        ("20-empty.json", String::new()),
        ("21-no-list.json", "words".into()),
        ("60-plain.json", good.clone()),
        ("70-later.json", list("2.fd", "split", "")),
    ];
    in_each_shell("firmware", |tester| {
        tester.has_firmware("60-plain.json", "2.fd", "");
        for (name, text) in &unfit {
            tester.has_firmware(name, "1.fd", text);
        }
        let used = || {
            let ended = tester.starts(&["--headless"]);
            assert_eq!(ended.status, Some(0), "{}", ended.said);
            let given = tester.given();
            let code = value(&given, "-drive", "if=pflash,format=raw,readonly=on,file=");
            code.rsplit('/').next().unwrap_or_default().to_string()
        };
        assert_eq!(used(), "1.fd");
        // The person's own lists go before QEMU's of the same name, and an empty one hides it.
        let own = tester.root.join("home/.config/qemu/firmware");
        write(&own.join("60-plain.json"), b"", 0o644);
        assert_eq!(used(), "2.fd");
        let files = tester.root.join("firmware");
        let text = good.replace("@ROOT@", files.to_str().expect("UTF-8"));
        write(&own.join("05-mine.json"), text.as_bytes(), 0o644);
        assert_eq!(used(), "1.fd");
    });
}

#[test]
fn a_qemu_that_fails_is_told_of_with_the_versions_tested() {
    in_each_shell("fails", |tester| {
        let tested = format!("tested with QEMU {TESTED}. Yours is 9.0.4.");
        for options in [&["--headless"][..], &[]] {
            tester.has_qemu("echo 'qemu: no such property' >&2; exit 1", "gtk");
            let ended = tester.starts(options);
            assert_eq!(ended.status, Some(1), "{}", ended.said);
            ended.said_all(&[
                "QEMU stopped with an error",
                "qemu: no such property",
                &tested,
            ]);
            tester.has_qemu("echo \"qemu: Unknown protocol 'fat'\" >&2; exit 1", "gtk");
            let ended = tester.starts(options);
            assert_eq!(ended.status, Some(1), "{}", ended.said);
            ended.said_all(&[
                "cannot show a folder as a disk",
                "Unknown protocol",
                &tested,
            ]);
        }
    });
}

#[test]
fn a_start_that_ended_early_is_not_called_finished() {
    in_each_shell("early", |tester| {
        tester.has_qemu("echo 'kernel: result: none' >arnava-log.txt", "gtk");
        for (options, status) in [(&["--headless"][..], 1), (&[], 0)] {
            let ended = tester.starts(options);
            assert_eq!(ended.status, Some(status), "{}", ended.said);
            ended.said_all(&[
                "It ended before The System had finished",
                "Did it end by itself, had no new dot come for 2 minutes, or ",
                "small\ntechnical lines?",
                "try\nagain: each start is a new one",
            ]);
            assert!(!ended.said.contains("checked itself"), "{}", ended.said);
        }
    });
}

/// Waits until `done`, and fails after a generous time.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    for _ in 0..300 {
        if done() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("{what} did not happen within 30 s");
}

/// Whether `signal` could be sent to the process `pid`.
fn signal(signal: &str, pid: &str) -> bool {
    let sent = Command::new("kill").args([signal, pid]).output();
    sent.expect("kill").status.success()
}

#[test]
fn a_second_start_is_refused_and_a_stopped_one_leaves_nothing_running() {
    in_each_shell("twice", |tester| {
        let pid = tester.root.join("pid");
        let runs = format!("echo $$ >'{}'; exec sleep 60", pid.display());
        tester.has_qemu(&runs, "none");
        let running = tester
            .command(&["--headless"])
            .stdout(Stdio::piped())
            .spawn();
        let running = running.expect("a shell");
        wait_for("the machine's start", || {
            fs::read_to_string(&pid).is_ok_and(|pid| pid.ends_with('\n'))
        });
        let started = running.id().to_string();
        let words = ["already running from this folder", started.as_str()];
        tester.starts(&["--headless"]).refused(&words);

        let machine = fs::read_to_string(&pid).expect("its number");
        assert!(signal("-0", machine.trim()));
        assert!(signal("-TERM", &started));
        let ended = Ended::new(&running.wait_with_output().expect("its end"));
        assert_eq!(ended.status, Some(130), "{}", ended.said);
        ended.said_all(&["Stopped."]);
        assert!(
            !signal("-0", machine.trim()),
            "the machine is still running"
        );

        // A number that an earlier start left behind, of no process, stops nobody.
        write(
            &tester.folder().join("run/process"),
            machine.as_bytes(),
            0o644,
        );
        tester.has_qemu(FINISHES, "none");
        assert_eq!(tester.starts(&["--headless"]).status, Some(0));
    });
}

/// The start file is asked to end in the moment after the machine's start, which a second's sleep
/// makes long here, before it can end the machine.
#[test]
fn a_signal_right_after_the_machine_s_start_leaves_nothing_running() {
    in_each_shell("at-once", |tester| {
        let pid = tester.root.join("pid");
        tester.has_qemu(
            &format!(
                "echo $$ >'{}'; kill -TERM $PPID; exec sleep 60",
                pid.display()
            ),
            "none",
        );
        tester.script_says("    machine=$!\n", "    machine=$!\n    sleep 1\n");
        let ended = tester.starts(&["--headless"]);
        let machine = fs::read_to_string(&pid).expect("its number");
        let runs = signal("-0", machine.trim());
        if runs {
            signal("-KILL", machine.trim());
        }
        assert!(!runs, "{}: {}", tester.shell, ended.said);
        assert_eq!(ended.status, Some(130), "{}", ended.said);
        ended.said_all(&["Stopped."]);
    });
}

#[test]
fn the_file_starts_from_any_folder() {
    let tester = Tester::new("dragged", "/bin/sh");
    let mut command = Command::new("/bin/sh");
    let as_before = tester.command(&[]);
    command.env_clear().current_dir("/");
    command
        .arg(tester.folder().join("start.sh"))
        .arg("--headless");
    for (name, value) in as_before.get_envs() {
        command.env(name, value.expect("a value"));
    }
    let ended = Ended::new(&command.output().expect("the file can be started"));
    assert_eq!(ended.status, Some(0), "{}", ended.said);
    ended.said_all(&["checked itself and finished"]);
}
