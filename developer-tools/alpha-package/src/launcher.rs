//! The files a person starts the package with, and the one they read first: `start.sh`,
//! `start.cmd` and `START-HERE.txt` (TASKS item 253). macOS gets no file for a double-click: it
//! refuses one that it does not know the maker of, and offers to delete it (owner item 472).
//!
//! The scripts are templates beside this file, filled in from [`machine`], from [`Texts`] and from
//! the lists here, so that the machine they make and the one the boot tests know are one.

use crate::contents::{
    BOOT_FOLDER, FIRMWARE_VARIABLES, LOG, LOG_BEFORE, NETWORK_FOLDER, RUN_FOLDER, TEST_DISK,
};
use crate::emulator::{Argument, Place, path_value};
use crate::machine::{self, Processor};
use crate::zip::Entry;

/// The QEMU versions the package is tested with, as the texts say them.
pub const TESTED: &str = "11.1.3";

/// Where else than in the person's `PATH` QEMU is looked for: Homebrew's two folders, and
/// MacPorts'. A window opened by a double-click may know none of them.
const QEMU_FOLDERS: &str = "/opt/homebrew/bin /usr/local/bin /opt/local/bin";

/// The first QEMU whose software processor has x2APIC, which the kernel needs: its first number.
/// (QEMU's commit `774204cf9874`, which is in 9.0.0 and not in 8.2; the research ledger of
/// 2026-12-03 on the package's formats.)
pub const X2APIC_SINCE: u32 = 9;

/// The same on Windows: the folder of the installer that QEMU's download page leads to, which puts
/// nothing in the `PATH`.
const WINDOWS_QEMU_FOLDER: &str = r"%ProgramFiles%\qemu";

/// The UEFI firmware that comes with QEMU itself: its code for x86-64 without Secure Boot, and the
/// variables to copy. On Windows, where nobody else gives a QEMU its firmware, it is looked for by
/// these names.
const QEMUS_FIRMWARE: [&str; 2] = ["edk2-x86_64-code.fd", "edk2-i386-vars.fd"];

/// What the kernel refuses to start without (`framekernel::features`, x86-64-v3), by the kernel's
/// name for it and the name Linux has for it in `/proc/cpuinfo`.
pub const PROCESSOR_NEEDS: [(&str, &str); 21] = [
    ("long mode", "lm"),
    ("FPU", "fpu"),
    ("CMOV", "cmov"),
    ("SSE", "sse"),
    ("SSE2", "sse2"),
    ("SSE3", "pni"),
    ("SSSE3", "ssse3"),
    ("SSE4.1", "sse4_1"),
    ("SSE4.2", "sse4_2"),
    ("POPCNT", "popcnt"),
    ("CMPXCHG16B", "cx16"),
    ("LAHF/SAHF", "lahf_lm"),
    ("AVX", "avx"),
    ("AVX2", "avx2"),
    ("FMA", "fma"),
    ("F16C", "f16c"),
    ("BMI1", "bmi1"),
    ("BMI2", "bmi2"),
    ("LZCNT", "abm"),
    ("MOVBE", "movbe"),
    ("XSAVE", "xsave"),
];

/// What the system calls itself, says of itself and prints, for the scripts and the text.
#[derive(Clone, Debug)]
pub struct Texts {
    /// The system's name.
    pub name: String,
    /// Its version and build, as its first page has them.
    pub version: String,
    /// What it must not be trusted with, a sentence or two each.
    pub limits: Vec<String>,
    /// How the line of the record begins that has the last page's result, in one sentence.
    pub result: String,
    /// That sentence, whole, where every check passed and nothing is to be reported.
    pub passed: String,
    /// How it ends where checks failed and each of them was expected to.
    pub expected: String,
    /// How the line of the record begins that names the parts that did not work, if there are any.
    pub parts: String,
    /// How the line of the record begins that says what its checks came to, and names those that failed.
    pub verdict: String,
    /// The last line of the record of a start that finished.
    pub last_line: String,
    /// What the record says of a timer whose interrupts came late, which a slow or busy computer does.
    pub late: String,
    /// How the record's line ends in which the system refused its timer, with the colon before it. A busy or slow
    /// computer can make it do that, and the terminal says so in place of the rows for any start that ended early
    /// (TASKS item 269).
    pub timer_wrong: String,
    /// How the record's line begins that says the system had too little memory for its checks, which it writes last
    /// where it stopped or a check failed for it (TASKS item 264). The start files say so, with its figures, in place of
    /// the rows for any start that ended early.
    pub too_little: String,
    /// How the line of the record begins that names the checks that could not be measured, if there are any.
    pub unmeasured: String,
    /// What is said under them, a row each.
    pub unmeasured_text: Vec<String>,
}

/// The package's files for the person: what to read, and what to start.
#[must_use]
pub fn write(texts: &Texts) -> Vec<Entry> {
    let file = |name: &str, executable, text: &str| Entry {
        name: name.into(),
        bytes: fill(text, texts).into_bytes(),
        executable,
    };
    // `cmd.exe` loses its place in a file whose lines end as elsewhere.
    let for_windows = fill(include_str!("start.cmd"), texts).replace('\n', "\r\n");
    vec![
        file("START-HERE.txt", false, include_str!("START-HERE.txt")),
        Entry {
            name: "start.cmd".into(),
            bytes: for_windows.into_bytes(),
            executable: false,
        },
        file("start.sh", true, include_str!("start.sh")),
    ]
}

/// `template` with each of its `@NAMES@` filled in.
fn fill(template: &str, texts: &Texts) -> String {
    let flags = PROCESSOR_NEEDS.map(|(_, linux)| linux).join(" ");
    let limits: String = texts.limits.iter().map(|limit| item(limit)).collect();
    let processor = |which| shell(&machine::processor(which), "        ");
    let heading = format!(
        "{} {}: a development snapshot, not for publication",
        texts.name, texts.version
    );
    // The rows under the checks that could not be measured, behind the margin of a row under a check's name.
    let unmeasured_rows: String = texts
        .unmeasured_text
        .iter()
        .map(|row| format!("    {row}\n"))
        .collect();
    let unmeasured_say = unmeasured_rows
        .lines()
        .map(quoted)
        .collect::<Vec<_>>()
        .join(" ");
    let values = [
        ("@RULE@", "=".repeat(heading.len())),
        ("@NAME@", texts.name.clone()),
        ("@VERSION@", texts.version.clone()),
        ("@LIMITS@", limits.trim_end().into()),
        ("@TESTED@", TESTED.into()),
        ("@X2APIC_SINCE@", X2APIC_SINCE.to_string()),
        ("@FOLDERS@", QEMU_FOLDERS.into()),
        ("@FLAGS@", flags),
        ("@LOG@", LOG.into()),
        ("@LOG_BEFORE@", LOG_BEFORE.into()),
        ("@RESULT@", texts.result.clone()),
        ("@PASSED@", texts.passed.clone()),
        ("@EXPECTED@", texts.expected.clone()),
        ("@PARTS@", texts.parts.clone()),
        ("@VERDICT@", texts.verdict.clone()),
        ("@LAST_LINE@", texts.last_line.clone()),
        ("@LATE@", texts.late.clone()),
        ("@TIMER_WRONG@", texts.timer_wrong.clone()),
        (
            "@TIMER_WORDS@",
            texts.timer_wrong.trim_start_matches(": ").into(),
        ),
        ("@TOO_LITTLE@", texts.too_little.clone()),
        ("@TOO_LITTLE_LENGTH@", texts.too_little.len().to_string()),
        ("@GIVEN_MIB@", machine::MEMORY_MIB.to_string()),
        ("@UNMEASURED@", texts.unmeasured.clone()),
        ("@UNMEASURED_SAY@", unmeasured_say),
        ("@CMD_UNMEASURED@", batch_echo(&unmeasured_rows)),
        ("@UNMEASURED_LENGTH@", texts.unmeasured.len().to_string()),
        ("@KVM@", processor(Processor::Kvm)),
        ("@SOFTWARE@", processor(Processor::Software)),
        (
            "@MACHINE@",
            shell(&machine::rest(&texts.name), "    ") + " \\",
        ),
        ("@CMD_FOLDER@", WINDOWS_QEMU_FOLDER.into()),
        ("@CMD_LIMITS@", batch_echo(&limits)),
        (
            "@CMD_MACHINE@",
            batch(
                &[
                    machine::processor(Processor::Software),
                    machine::rest(&texts.name),
                ]
                .concat(),
            ),
        ),
        ("@CODE@", QEMUS_FIRMWARE[0].into()),
        ("@VARIABLES@", QEMUS_FIRMWARE[1].into()),
        ("@OWN_VARIABLES@", FIRMWARE_VARIABLES.into()),
        ("@TEST_DISK@", TEST_DISK.into()),
        ("@RESULT_LENGTH@", texts.result.len().to_string()),
        ("@PARTS_LENGTH@", texts.parts.len().to_string()),
        ("@VERDICT_LENGTH@", texts.verdict.len().to_string()),
    ];
    values
        .iter()
        .fold(template.into(), |text: String, (name, value)| {
            text.replace(name, value)
        })
}

/// One point of a list, at most 78 columns wide.
fn item(text: &str) -> String {
    let mut lines = String::from("  *");
    let mut column = 3;
    for word in text.split(' ') {
        if column + 1 + word.len() > 78 {
            lines.push_str("\n   ");
            column = 3;
        }
        lines.push(' ');
        lines.push_str(word);
        column += 1 + word.len();
    }
    lines.push('\n');
    lines
}

/// `arguments` as a POSIX shell's words, an option and its value on a line, each line after
/// `indent` and with a backslash between them.
fn shell(arguments: &[Argument], indent: &str) -> String {
    options(arguments, indent, word).join(" \\\n")
}

/// `arguments` as the value of one `set` of `cmd.exe`'s, which goes on after a caret.
fn batch(arguments: &[Argument]) -> String {
    options(arguments, " ", batch_word).join(" ^\n")
}

/// `arguments` as `written`, an option and its value on a line, each line after `indent`.
fn options(
    arguments: &[Argument],
    indent: &str,
    written: impl Fn(&Argument) -> String,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for argument in arguments {
        let word = written(argument);
        match lines.last_mut() {
            // A value belongs to the option before it.
            Some(line) if !word.starts_with('-') => {
                line.push(' ');
                line.push_str(&word);
            }
            _ => lines.push(format!("{indent}{word}")),
        }
    }
    lines
}

/// One argument as a POSIX shell's word. The firmware's code is in the script's variable `code`,
/// and every other file has its place below the package's folder.
fn word(argument: &Argument) -> String {
    match argument {
        Argument::Text(text) => quoted(text),
        Argument::Path {
            before,
            place: Place::FirmwareCode,
        } => format!("{}\"$code\"", quoted(before)),
        Argument::Path { before, place } => quoted(&path_value(before, &below(*place))),
    }
}

/// Where a file of the machine's is, from the package's folder.
fn below(place: Place) -> String {
    match place {
        Place::BootPartition => BOOT_FOLDER.into(),
        Place::NetworkFiles => NETWORK_FOLDER.into(),
        Place::TestDisk => format!("{RUN_FOLDER}/{TEST_DISK}"),
        Place::FirmwareVariables => format!("{RUN_FOLDER}/{FIRMWARE_VARIABLES}"),
        // `word` puts the firmware's code in, and the package's machine has no such table.
        Place::FirmwareCode | Place::ProcessorTable => String::new(),
    }
}

/// `text` as one word of a POSIX shell.
fn quoted(text: &str) -> String {
    if plain(text) {
        return text.into();
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Whether a shell and `cmd.exe` both take `text` for a word that means itself.
fn plain(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.,:=/".contains(c);
    !text.is_empty() && text.chars().all(plain)
}

/// One argument as `cmd.exe` hands it on and a Windows program reads it. The firmware's code is in
/// the script's variable `code`. A host test keeps what quotation marks do not hold out of the
/// machine's own words.
fn batch_word(argument: &Argument) -> String {
    let text = match argument {
        Argument::Text(text) => text.clone(),
        Argument::Path {
            before,
            place: Place::FirmwareCode,
        } => format!("{before}%code%"),
        Argument::Path { before, place } => path_value(before, &below(*place)),
    };
    if plain(&text) {
        return text;
    }
    format!("\"{text}\"")
}

/// `text` as lines of `echo`: a character that `cmd.exe` would act on has a caret before it.
fn batch_echo(text: &str) -> String {
    let lines: Vec<String> = text
        .trim_end()
        .lines()
        .map(|line| {
            let mut echo = String::from("echo(");
            for c in line.chars() {
                if "^&|<>\"".contains(c) {
                    echo.push('^');
                }
                echo.push(c);
                if c == '%' {
                    echo.push(c);
                }
            }
            echo
        })
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Texts {
        Texts {
            name: "The System".into(),
            version: "1.2.3, build 0".into(),
            limits: vec!["Never use it.".into(), "Do not.".into()],
            result: "The result: ".into(),
            passed: "All passed.".into(),
            expected: "as expected.".into(),
            parts: "The parts: ".into(),
            verdict: "kernel: result: ".into(),
            last_line: "kernel: the end".into(),
            late: "came late".into(),
            timer_wrong: ": the timer is wrong".into(),
            too_little: "kernel: too little memory: ".into(),
            unmeasured: "kernel: not measured: ".into(),
            unmeasured_text: vec!["It was not measured.".into(), "Try it's 100% again.".into()],
        }
    }

    fn text(name: &str) -> String {
        let files = write(&texts());
        let file = files.iter().find(|file| file.name == name).expect(name);
        String::from_utf8(file.bytes.clone()).unwrap()
    }

    #[test]
    fn nothing_is_left_to_fill_in() {
        for file in write(&texts()) {
            let text = String::from_utf8(file.bytes).unwrap();
            let left = text.split('@').find(|part| {
                !part.is_empty() && part.chars().all(|c| c.is_ascii_uppercase() || c == '_')
            });
            assert_eq!(left, None, "{}", file.name);
            assert!(text.is_ascii() && text.ends_with('\n'), "{}", file.name);
            assert_eq!(file.executable, file.name == "start.sh", "{}", file.name);
        }
    }

    #[test]
    fn the_text_to_read_first_is_narrow_and_has_each_limit() {
        let text = text("START-HERE.txt");
        let wide = text.lines().find(|line| line.len() > 80);
        assert_eq!(wide, None);
        assert!(text.contains("\n  * Never use it.\n  * Do not.\n\n"));
    }

    #[test]
    fn the_qemu_named_for_windows_is_the_one_that_ci_installs() {
        let script = include_str!("../../../.github/ci/install-qemu-windows.sh");
        let name = script.lines().find_map(|line| line.strip_prefix("name="));
        let named = format!("{}, in the folder 2026. ", name.unwrap());
        assert!(text("START-HERE.txt").contains(&named), "{named}");
        assert!(script.contains("/w64/2026/$name"));
    }

    #[test]
    fn a_long_limit_is_wrapped_under_itself() {
        let long = "word ".repeat(20);
        let item = item(long.trim_end());
        assert_eq!(
            item,
            format!(
                "  * {}\n    {}\n",
                "word ".repeat(15).trim_end(),
                "word ".repeat(5).trim_end()
            )
        );
    }

    /// The whole of what the script gives QEMU but the window and the record, so that a change of
    /// the machine is read here once more as a tester's computer will have it.
    #[test]
    fn the_script_gives_qemu_this_machine() {
        let script = text("start.sh");
        let expected = r#"
if [ $processor = kvm ]; then
    set -- \
        -machine q35,i8042=off,accel=kvm,kernel-irqchip=split \
        -cpu host
else
    set -- \
        -machine q35,i8042=off \
        -cpu max
fi
set -- "$@" \
    -nodefaults \
    -no-user-config \
    -no-reboot \
    -name 'The System' \
    -m 512M \
    -smp 2 \
    -object memory-backend-ram,id=onuma0,size=256M \
    -object memory-backend-ram,id=onuma1,size=256M \
    -numa node,nodeid=0,memdev=onuma0 \
    -numa node,nodeid=1,memdev=onuma1 \
    -numa dist,src=0,dst=1,val=21 \
    -drive if=pflash,format=raw,readonly=on,file="$code" \
    -drive if=pflash,format=raw,file=run/firmware-variables.fd \
    -device intel-iommu,intremap=on,eim=on \
    -drive if=none,id=nvme0,format=raw,file=run/test-disk.img \
    -device nvme,serial=TESTDISK0001,drive=nvme0 \
    -netdev user,id=net0,restrict=on,tftp=net \
    -device virtio-net-pci,netdev=net0,mac=52:54:00:aa:bb:cc,disable-legacy=on,iommu_platform=on \
    -drive if=none,id=boot,format=raw,readonly=on,file=fat:boot \
    -device virtio-blk-pci,drive=boot,disable-legacy=on,bootindex=0 \
    -vga std \
    -device virtio-tablet-pci,disable-legacy=on \
    -display $display$pointer$size \
    -monitor none \
    -serial file:intuence-log.txt
"#;
        assert!(script.contains(expected), "{script}");
    }

    /// The same machine as above on QEMU's software processor, for `cmd.exe`.
    #[test]
    fn the_windows_file_gives_qemu_the_same_machine() {
        let script = text("start.cmd").replace("\r\n", "\n");
        let expected = r#"
set machine=^
 -machine q35,i8042=off ^
 -cpu max ^
 -nodefaults ^
 -no-user-config ^
 -no-reboot ^
 -name "The System" ^
 -m 512M ^
 -smp 2 ^
 -object memory-backend-ram,id=onuma0,size=256M ^
 -object memory-backend-ram,id=onuma1,size=256M ^
 -numa node,nodeid=0,memdev=onuma0 ^
 -numa node,nodeid=1,memdev=onuma1 ^
 -numa dist,src=0,dst=1,val=21 ^
 -drive "if=pflash,format=raw,readonly=on,file=%code%" ^
 -drive if=pflash,format=raw,file=run/firmware-variables.fd ^
 -device intel-iommu,intremap=on,eim=on ^
 -drive if=none,id=nvme0,format=raw,file=run/test-disk.img ^
 -device nvme,serial=TESTDISK0001,drive=nvme0 ^
 -netdev user,id=net0,restrict=on,tftp=net ^
 -device virtio-net-pci,netdev=net0,mac=52:54:00:aa:bb:cc,disable-legacy=on,iommu_platform=on ^
 -drive if=none,id=boot,format=raw,readonly=on,file=fat:boot ^
 -device virtio-blk-pci,drive=boot,disable-legacy=on,bootindex=0 ^
 -vga std ^
 -device virtio-tablet-pci,disable-legacy=on

"#;
        assert!(script.contains(expected), "{script}");
        // Quotation marks do not keep these from `cmd.exe`, and it must find none but the script's.
        for argument in machine::rest(&texts().name) {
            let word = batch_word(&argument).replace("%code%", "");
            assert!(!word.contains(['%', '^', '!']), "{word}");
            assert!(word.matches('"').count().is_multiple_of(2), "{word}");
        }
    }

    /// No host of these tests has `cmd.exe`, so this reads what CI's Windows job runs.
    #[test]
    fn the_windows_file_is_whole() {
        let script = text("start.cmd");
        assert_eq!(script.matches('\n').count(), script.matches("\r\n").count());
        let lines: Vec<&str> = script.lines().map(str::trim).collect();
        let labels: Vec<&str> = lines
            .iter()
            .filter_map(|line| line.strip_prefix(':'))
            .collect();
        let mut used = Vec::new();
        for line in lines.iter().filter(|line| !line.starts_with("rem ")) {
            for before in ["goto ", "call :"] {
                for (at, _) in line.match_indices(before) {
                    let name = line[at + before.len()..].split([' ', ')']).next();
                    used.push(name.expect("a label"));
                }
            }
            // The system's programs, by their own place: the folder of the script is searched first.
            for name in ["certutil", "findstr", "attrib", "ping", "fltmc"] {
                for (at, _) in line.match_indices(&format!("{name}.exe")) {
                    assert!(line[..at].ends_with(r"%system%\"), "{line}");
                }
                assert!(!line.contains(&format!("{name} ")), "{line}");
            }
            // `cmd.exe` reads a command of `for` twice and counts its quotation marks each time. Both
            // counts agree only if the outer two have a caret.
            if let Some((_, command)) = line.split_once(" in ('") {
                let command = command.split_once("') do ").expect("its end").0;
                assert!(
                    command.starts_with("^\"\"%") && command.ends_with("^\""),
                    "{line}"
                );
            }
            // An expansion ends on its line, and so does a quotation.
            assert!(line.matches('"').count().is_multiple_of(2), "{line}");
        }
        for label in &labels {
            assert!(used.contains(label), "{label} is never used");
        }
        for label in used {
            assert!(labels.contains(&label), "there is no {label}");
        }
        // `cmd.exe` closes a block at the first `)`, whatever a person is told in it. `echo(` opens
        // none: it is an empty line.
        let depth = lines.iter().filter(|line| line.ends_with(" (")).count();
        assert_eq!(depth, 1, "one block, around the start");
    }

    /// `start.cmd` has no way to fill a screen, and says so in one sentence before it looks at anything: alone, and with
    /// `--headless` in either order. `cargo xtask package-test` runs it on Windows.
    #[test]
    fn the_windows_file_refuses_a_full_screen_at_its_options() {
        let script = text("start.cmd").replace("\r\n", "\n");
        let options = r#"
set "window=yes"
if "%~1"=="" goto known
if "%~1"=="--headless" if "%~2"=="" set "window=no" & goto known
if "%~1"=="--full-screen" goto no_full_screen
if "%~1"=="--headless" if "%~2"=="--full-screen" goto no_full_screen
echo Usage: start.cmd [--headless]
echo   --headless  without a window, for a computer you reach from another one
goto stopped
:no_full_screen
echo Please start this without --full-screen, which has been tried only on a Mac.
goto stopped
:known
"#;
        assert!(script.contains(options), "{script}");
        assert!(!script.contains("full-screen=on"));
    }

    /// A Mac hides the window's buttons in full screen. A control run pushed a mouse to the very top of the screen, which
    /// brought Terminal's back and not QEMU's (TASKS item 253, the seventh part). So no file of the person's may name the
    /// red one, or the top of a screen.
    #[test]
    fn no_text_sends_a_person_to_look_for_the_red_button() {
        for file in write(&texts()) {
            let text = String::from_utf8(file.bytes).unwrap().to_lowercase();
            let words: Vec<_> = text.split(|c: char| !c.is_ascii_alphanumeric()).collect();
            for word in ["red", "top"] {
                assert!(!words.contains(&word), "{}: {word}", file.name);
            }
        }
    }

    /// The end of a start, in both files: the late timer's line is behind the question whether the result is one of the
    /// two good ones.
    #[test]
    fn a_late_timer_is_told_of_behind_the_result() {
        let windows = text("start.cmd").replace("\r\n", "\n");
        let order = [
            "/c:\"The parts: \" intuence-log.txt",
            "if defined parts echo   Did not work, or was not tested: %parts:~11%\n",
            "if not defined result goto told\nif \"%result:*as expected.=%\"==\"\" goto late\nif not \"%result:~12%\"==\"All passed.\" goto told\n:late\n",
            "/l /c:\"came late\" intuence-log.txt >nul 2>nul && echo   Your computer ",
            "\n:told\necho The full record is in ",
        ];
        let mut rest = windows.as_str();
        for part in order {
            rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}")).1;
        }
        let script = text("start.sh");
        assert!(script.contains(
            "    case $result in\n    'All passed.' | *'as expected.')\n        ! recorded 'came late' ||\n"
        ));
    }

    /// The checks that could not be measured, in both files: named after the parts that did not work, with the rows
    /// under them, each as it is (TASKS item 278).
    #[test]
    fn the_checks_not_measured_are_named_with_their_rows() {
        let windows = text("start.cmd").replace("\r\n", "\n");
        let order = [
            "if defined parts echo   Did not work, or was not tested: %parts:~11%\n",
            "/c:\"kernel: not measured: \" intuence-log.txt",
            "if not defined unmeasured goto measured\necho   NOT MEASURED: %unmeasured:~22%\necho(    It was not measured.\necho(    Try it's 100%% again.\n:measured\n",
            "if not defined result goto told\n",
        ];
        let mut rest = windows.as_str();
        for part in order {
            rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}")).1;
        }
        let script = text("start.sh");
        let order = [
            "say \"  Did not work, or was not tested: $parts\"\n",
            "    unmeasured=$(said_after 'kernel: not measured: ')\n    [ -z \"$unmeasured\" ] || say \"  NOT MEASURED: $unmeasured\" '    It was not measured.' '    Try it'\\''s 100% again.'\n",
            "    case $result in\n",
        ];
        let mut rest = script.as_str();
        for part in order {
            rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}")).1;
        }
    }

    /// A start that the system's refused timer ended, in both files: its own rows in place of those of any start that
    /// ended early, read from the record only where it ended early (TASKS item 269).
    #[test]
    fn a_refused_timer_has_rows_of_its_own_in_both_files() {
        let rows = "It ended before The System had finished. Its record, intuence-log.txt, says \"the timer is wrong\".\n\
            That can happen when your computer is slow or has too much else to do.\n\
            Close other programs and try again: each start is a new one.\n\
            If it happens again, please keep intuence-log.txt and report it. START-HERE.txt says how.";
        let windows = text("start.cmd").replace("\r\n", "\n");
        let order = [
            "\n:early\n\"%system%\\findstr.exe\" /l /c:\": the timer is wrong\" intuence-log.txt >nul 2>nul && goto refused_timer\n",
            // Too little memory's branch (TASKS item 264) comes next, then the start that ended early.
            "\"%system%\\findstr.exe\" /b /l /c:\"kernel: too little memory: \" intuence-log.txt >nul 2>nul && goto too_little\necho(\necho It ended before The System had finished.\necho Did it end by itself",
            "\n:refused_timer\necho(\n",
        ];
        let mut rest = windows.as_str();
        for part in order {
            rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}")).1;
        }
        let echoed: String = rows.lines().map(|row| format!("echo {row}\n")).collect();
        assert!(rest.starts_with(&echoed), "{rest}");
        let script = text("start.sh");
        let said = rows.replace('"', "\\\"");
        let said: Vec<&str> = said.lines().collect();
        let order = [
            "unfinished() {\n    if recorded ': the timer is wrong'; then\n",
            &format!(
                "        say \"{}\" \\\n            \"{}\" \\\n            \"{}\" \\\n            \"{}\"\n        return\n    fi\n",
                said[0].replace("It ended before The System had finished.", "$ended"),
                said[1],
                said[2],
                said[3]
            ),
        ];
        let mut rest = script.as_str();
        for part in order {
            rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}")).1;
        }
    }

    /// A start that ended with too little memory for the system's checks, in both files: its own rows in place of those
    /// of any start that ended early, with the record's figures, and the memory that the file gives the machine only where
    /// that is not the package's (TASKS item 264).
    #[test]
    fn too_little_memory_has_rows_of_its_own_in_both_files() {
        let windows = text("start.cmd").replace("\r\n", "\n");
        let order = [
            "&& goto refused_timer\n\"%system%\\findstr.exe\" /b /l /c:\"kernel: too little memory: \" intuence-log.txt >nul 2>nul && goto too_little\necho(\necho It ended before The System had finished.\necho Did it end by itself",
            "\n:too_little\n",
            "/c:\"kernel: too little memory: \" intuence-log.txt^\"') do if not defined short set \"short=%%r\"\nset \"short=%short:~27%\"\n",
            "set \"need=%short:*they need =%\"\n",
            "/c:\" -m \" \"%~f0\"^\"') do if not defined given set \"given=%%m\"\nif defined given set \"given=%given:M=%\"\necho(\n",
            "echo It ended before The System had finished. Its record, intuence-log.txt,\necho says it had too little memory: %free% MiB free as its checks began, where they need %need% MiB.\nif not \"%given%\"==\"512\" echo It was started with %given% MiB. The start file gives it 512 MiB: start it again from the start file, unchanged.\nif \"%window%\"==\"yes\" set \"status=0\"\nexit /b\n",
        ];
        let mut rest = windows.as_str();
        for part in order {
            rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}")).1;
        }
        // The file's own line that `findstr` finds: the one that gives the machine its memory, and no other.
        let lines: Vec<&str> = windows
            .lines()
            .filter(|line| line.starts_with(" -m "))
            .collect();
        assert_eq!(lines, [" -m 512M ^"]);
        let script = text("start.sh");
        let order = [
            "    [ \"$argument\" != -m ] || next=yes\n",
            "unfinished() {\n    if recorded ': the timer is wrong'; then\n",
            "    if recorded 'kernel: too little memory: '; then\n",
            "s/^kernel: too little memory: \\([0-9]*\\) MiB free as the checks began, and they need \\([0-9]*\\) MiB.*$/\\1 \\2/p' intuence-log.txt | head -n 1)\n",
            "        say \"$ended Its record, intuence-log.txt,\" \\\n            \"says it had too little memory: ${short% *} MiB free as its checks began, where they need ${short#* } MiB.\"\n        [ \"$given\" = 512 ] ||\n            say \"It was started with $given MiB. The start file gives it 512 MiB: start it again from the start file, unchanged.\"\n        return\n    fi\n    say \"\" \"$1\" \\\n",
        ];
        let mut rest = script.as_str();
        for part in order {
            rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}")).1;
        }
    }

    #[test]
    fn a_line_means_itself_to_cmd() {
        assert_eq!(
            batch_echo("  * 5% < \"a\" & b\n    (c)\n"),
            "echo(  * 5%% ^< ^\"a^\" ^& b\necho(    (c)"
        );
    }

    #[test]
    fn a_word_means_itself_to_a_shell() {
        assert_eq!(quoted("a=b,c:d/e"), "a=b,c:d/e");
        assert_eq!(quoted("a b"), "'a b'");
        assert_eq!(quoted("a$(b)"), "'a$(b)'");
        assert_eq!(quoted("it's"), r"'it'\''s'");
        assert_eq!(quoted(""), "''");
    }
}
