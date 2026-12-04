//! The files a person starts the package with, and the one they read first: `start.sh`,
//! `start.command` and `START-HERE.txt` (TASKS item 253, P3).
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
    /// How the line of the record begins that says what its checks came to.
    pub verdict: String,
    /// The last line of the record of a start that finished.
    pub last_line: String,
}

/// The package's files for the person: what to read, and what to start.
#[must_use]
pub fn write(texts: &Texts) -> Vec<Entry> {
    let file = |name: &str, executable, text: &str| Entry {
        name: name.into(),
        bytes: fill(text, texts).into_bytes(),
        executable,
    };
    vec![
        file("START-HERE.txt", false, include_str!("START-HERE.txt")),
        file("start.command", true, include_str!("start.command")),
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
    let values = [
        ("@RULE@", "=".repeat(heading.len())),
        ("@NAME@", texts.name.clone()),
        ("@VERSION@", texts.version.clone()),
        ("@LIMITS@", limits.trim_end().into()),
        ("@TESTED@", TESTED.into()),
        ("@FOLDERS@", QEMU_FOLDERS.into()),
        ("@FLAGS@", flags),
        ("@LOG@", LOG.into()),
        ("@LOG_BEFORE@", LOG_BEFORE.into()),
        ("@VERDICT@", texts.verdict.clone()),
        ("@LAST_LINE@", texts.last_line.clone()),
        ("@KVM@", processor(Processor::Kvm)),
        ("@SOFTWARE@", processor(Processor::Software)),
        (
            "@MACHINE@",
            shell(&machine::rest(&texts.name), "    ") + " \\",
        ),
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
    let mut lines: Vec<String> = Vec::new();
    for argument in arguments {
        let word = word(argument);
        match lines.last_mut() {
            // A value belongs to the option before it.
            Some(line) if !word.starts_with('-') => {
                line.push(' ');
                line.push_str(&word);
            }
            _ => lines.push(format!("{indent}{word}")),
        }
    }
    lines.join(" \\\n")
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
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.,:=/".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        return text.into();
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Texts {
        Texts {
            name: "The System".into(),
            version: "1.2.3, build 0".into(),
            limits: vec!["Never use it.".into(), "Do not.".into()],
            verdict: "kernel: result: ".into(),
            last_line: "kernel: the end".into(),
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
            assert_eq!(file.executable, file.name.starts_with("start."));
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
    -device nvme,serial=ORIGIN0001,drive=nvme0 \
    -netdev user,id=net0,restrict=on,tftp=net \
    -device virtio-net-pci,netdev=net0,mac=52:54:00:aa:bb:cc,disable-legacy=on,iommu_platform=on \
    -drive if=none,id=boot,format=raw,readonly=on,file=fat:boot \
    -device virtio-blk-pci,drive=boot,disable-legacy=on,bootindex=0 \
    -vga std \
    -display $display \
    -monitor none \
    -serial file:arnava-log.txt
"#;
        assert!(script.contains(expected), "{script}");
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
