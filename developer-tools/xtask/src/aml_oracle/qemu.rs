//! QEMU's own ACPI tables, for the oracle (TASKS item 216; owner item 378; ADR-0019, row A19-A3).
//!
//! The definition blocks are found as ACPI 6.6 §5.2 has an operating system find them: from the
//! RSDP to the XSDT (the RSDT before revision 2), to each table it lists, and from the FADT to the
//! DSDT ([`walk`]). Each table's bytes come from the guest's memory one table at a time
//! ([`Memory`]), and are checked as they come: signature, length and checksum. A table that fails
//! refuses the whole run, with its signature and its address.
//!
//! Everything after the RSDP is read by `origin-acpi-tables`, the kernel's own parser, through its
//! public interface. It has no reader of the RSDP, which has no system description table header,
//! so [`root`] reads it here, from §5.2.5.3 alone.
//!
//! **The boot** is `boot-test`'s kernel boot, on the machines [`MACHINES`] lists (the coordinating
//! session's ruling of 2026-11-30, Q3). When the kernel has printed the RSDP's address, the guest is
//! stopped and its tables are read through QEMU's monitor, one `pmemsave` each (Q2): never a dump of
//! the whole memory. Each saved file is deleted as soon as it is read.
//!
//! **What is compared** (Q4): the load and the namespace, and the evaluation of
//!
//! - each named Integer, String, Buffer and Package the tables made;
//! - each method that takes no arguments. None is invented for the others, which are not evaluated.
//!
//! Below `\_SB.CPUS` only the first four processors' names are evaluated, a stated limit: a machine
//! whose MADT lists 4,096 processors has as many devices of one pattern there. Every name is in the
//! namespace's comparison.
//!
//! **The tables are QEMU's own.** They are written only under `target/`, and never committed or
//! uploaded. Their bytes, and so any disagreement the ledger lists for them, are of one version of
//! QEMU, which `.github/ci/install-qemu.sh` pins for CI (Q8).

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use origin_acpi_tables::fadt::Fadt;
use origin_acpi_tables::header::{self, HEADER_LEN, Header};
use origin_acpi_tables::root::Root;
use origin_acpi_tables::{Signature, sums_to_zero};

use origin_aml::{ErrorKind, Interpreter};

use super::{OracleHost, loaded, namespace, put, run_origin};
use crate::reproducible::hex;
use crate::settings::{Settings, Topology};
use crate::{Capture, Result};

/// The RSDP's length at revision 2, and the bytes of it revision 0 had (§5.2.5.3, Table 5.3).
const RSDP_LEN: usize = 36;
const RSDP_FIRST: usize = 20;

/// The longest RSDP read: the rest of its page, at most.
const RSDP_CAP: usize = 4096;

/// The longest table read: about eight times the largest DSDT the boots meet (496,594 bytes, on
/// the machine whose MADT lists 4,096 processors). A longer one is refused, so a damaged length
/// cannot ask for gigabytes.
const TABLE_CAP: usize = 4 << 20;

/// The guest's physical memory, read a range at a time.
pub(super) trait Memory {
    /// The `len` bytes at `address`.
    fn save(&mut self, address: u64, len: usize) -> Result<Vec<u8>>;
}

/// A table the walk saved and checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Saved {
    pub(super) signature: Signature,
    pub(super) address: u64,
    pub(super) bytes: Vec<u8>,
}

/// What the walk found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Tables {
    /// The root table, then each table it lists, in its order.
    pub(super) listed: Vec<Saved>,
    /// The DSDT, which only the FADT names.
    pub(super) dsdt: Saved,
}

impl Tables {
    /// The definition blocks in the order an operating system loads them (§5.2.11): the DSDT,
    /// then each SSDT in the root table's order.
    pub(super) fn definition_blocks(&self) -> impl Iterator<Item = &Saved> {
        std::iter::once(&self.dsdt).chain(self.listed.iter().filter(|t| t.signature.is(b"SSDT")))
    }
}

/// The `len` bytes at `address`, which are part of `what`: exactly that many.
fn read(memory: &mut dyn Memory, what: &str, address: u64, len: usize) -> Result<Vec<u8>> {
    let bytes = memory
        .save(address, len)
        .map_err(|e| format!("{what} at {address:#x}: {e}"))?;
    if bytes.len() != len {
        return Err(format!(
            "{what} at {address:#x}: {len} bytes were asked for, and {} came",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// The number `bytes` hold: every field is little-endian (§5.2).
fn number(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b))
}

/// The root table the RSDP at `address` points to, and the signature it must have: the XSDT from
/// revision 2, and the RSDT before it, whose RSDP ends after [`RSDP_FIRST`] bytes (§5.2.5.3,
/// Table 5.3).
fn root(memory: &mut dyn Memory, address: u64) -> Result<(u64, &'static [u8; 4])> {
    let refuse = |why: String| format!("the RSDP at {address:#x}: {why}");
    let mut rsdp = read(memory, "the RSDP", address, RSDP_LEN)?;
    if !rsdp.starts_with(b"RSD PTR ") {
        return Err(refuse("its signature is not \"RSD PTR \"".into()));
    }
    if !sums_to_zero(&rsdp[..RSDP_FIRST]) {
        return Err(refuse(format!(
            "its first {RSDP_FIRST} bytes do not sum to zero"
        )));
    }
    let (root, signature) = if rsdp[15] < 2 {
        (number(&rsdp[16..20]), b"RSDT")
    } else {
        let length = number(&rsdp[20..24]);
        let length = usize::try_from(length)
            .ok()
            .filter(|l| (RSDP_LEN..=RSDP_CAP).contains(l))
            .ok_or_else(|| refuse(format!("a length of {length} bytes")))?;
        if length > RSDP_LEN {
            rsdp = read(memory, "the RSDP", address, length)?;
        }
        if !sums_to_zero(&rsdp) {
            return Err(refuse(format!("its {length} bytes do not sum to zero")));
        }
        (number(&rsdp[24..32]), b"XSDT")
    };
    if root == 0 {
        return Err(refuse(format!(
            "it gives no address for the {}",
            text(signature)
        )));
    }
    Ok((root, signature))
}

/// A signature as text.
fn text(signature: &[u8; 4]) -> String {
    format!("{:?}", Signature::new(signature))
        .trim_matches('"')
        .to_string()
}

/// The whole table at `address`, checked: `expected`'s signature if one is given, a length of at
/// least a header and at most [`TABLE_CAP`], and a checksum.
fn table(memory: &mut dyn Memory, address: u64, expected: Option<&[u8; 4]>) -> Result<Saved> {
    let what = expected.map_or_else(
        || "a listed table".to_string(),
        |s| format!("the {}", text(s)),
    );
    let head = read(memory, &what, address, HEADER_LEN)?;
    let refuse = |why: String| format!("{what} at {address:#x}: {why}");
    let head = Header::read(&head).map_err(|e| refuse(format!("{e:?}")))?;
    let length = usize::try_from(head.length)
        .ok()
        .filter(|l| (HEADER_LEN..=TABLE_CAP).contains(l))
        .ok_or_else(|| {
            refuse(format!(
                "signature {:?}, and a length of {} bytes",
                head.signature, head.length
            ))
        })?;
    let bytes = read(memory, &what, address, length)?;
    let checked = match expected {
        Some(signature) => header::check_signature(&bytes, signature),
        None => header::check(&bytes),
    }
    .map_err(|e| refuse(format!("signature {:?}: {e:?}", head.signature)))?;
    let signature = checked.signature();
    Ok(Saved {
        signature,
        address,
        bytes,
    })
}

/// Every table from the RSDP at `rsdp`, and the DSDT.
///
/// `memory` is asked for each table twice, its header and then all of it, and for the RSDP once
/// (twice if it is longer than revision 2's).
pub(super) fn walk(memory: &mut dyn Memory, rsdp: u64) -> Result<Tables> {
    let (address, signature) = root(memory, rsdp)?;
    let top = table(memory, address, Some(signature))?;
    let entries: Vec<u64> = Root::parse(&top.bytes)
        .map_err(|e| format!("the {} at {address:#x}: {e:?}", text(signature)))?
        .entries()
        .collect();
    let mut listed = vec![top];
    let mut dsdt = None;
    for address in entries {
        let found = table(memory, address, None)?;
        let refuse = |why: String| format!("{:?} at {address:#x}: {why}", found.signature);
        match &found.signature.0 {
            b"FACP" => {
                let fadt = Fadt::parse(&found.bytes).map_err(|e| refuse(format!("{e:?}")))?;
                let at = fadt
                    .dsdt_address()
                    .ok_or_else(|| refuse("it names no DSDT".into()))?;
                if dsdt.replace(at).is_some() {
                    return Err(refuse("the root table lists a second FADT".into()));
                }
            }
            // ACPI 1.0's, which an operating system loads as an SSDT (§5.2.11.3). QEMU has none,
            // so it is refused rather than loaded untried: a block is never compared without one
            // of its tables.
            b"PSDT" => return Err(refuse("the oracle loads no PSDT".into())),
            _ => {}
        }
        listed.push(found);
    }
    let dsdt = dsdt.ok_or("the root table lists no FADT, so nothing names the DSDT")?;
    let dsdt = table(memory, dsdt, Some(b"DSDT"))?;
    Ok(Tables { listed, dsdt })
}

// --- The guest's memory, through QEMU's monitor ---------------------------------------------------

/// What the kernel prints of the RSDP (TASKS item 62's census), and the start of the line after it,
/// which shows the address to be whole.
const RSDP_LINE: &str = "origin-kernel: ACPI RSDP at 0x";
const AFTER_RSDP: &str = "origin-kernel: kernel segment 0: ";

/// How long QEMU is given to write one table to its file.
const SAVE_WAIT: Duration = Duration::from_secs(30);

/// The RSDP's address, from the kernel's line in `serial`.
fn rsdp_address(serial: &str) -> Result<u64> {
    let digits = serial
        .lines()
        .find_map(|l| l.strip_prefix(RSDP_LINE))
        .ok_or("the kernel printed no RSDP address")?;
    u64::from_str_radix(digits.trim_end(), 16).map_err(|e| format!("{RSDP_LINE}{digits}: {e}"))
}

/// The guest's memory, read with the monitor's `pmemsave`, which writes a range of it to `file`.
struct Monitor<'a> {
    to: &'a mut dyn Write,
    from: &'a mpsc::Receiver<Vec<u8>>,
    file: PathBuf,
    wait: Duration,
}

impl Monitor<'_> {
    fn say(&mut self, command: &str) -> Result {
        self.to
            .write_all(command.as_bytes())
            .and_then(|()| self.to.flush())
            .map_err(|e| format!("cannot reach the QEMU monitor: {e}"))
    }

    /// The last of what QEMU has said, for an error: the monitor names what it refuses.
    fn answer(&self) -> String {
        let said: Vec<u8> = self.from.try_iter().flatten().collect();
        let said = crate::serial::clean(&said);
        let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
        lines[lines.len().saturating_sub(3)..].join(" | ")
    }
}

impl Memory for Monitor<'_> {
    fn save(&mut self, address: u64, len: usize) -> Result<Vec<u8>> {
        let shown = self
            .file
            .to_str()
            .ok_or_else(|| format!("path is not UTF-8: {}", self.file.display()))?
            .to_string();
        let _ = fs::remove_file(&self.file);
        self.say(&format!("pmemsave {address:#x} {len} \"{shown}\"\n"))?;
        // QEMU writes the file from its start, so one of the whole length holds every byte.
        let deadline = Instant::now() + self.wait;
        loop {
            let held = fs::metadata(&self.file).map_or(0, |m| m.len());
            if held >= len as u64 {
                break;
            }
            if Instant::now() > deadline {
                return Err(format!(
                    "{len} bytes were asked for, and {shown} holds {held}; the monitor said: {}",
                    self.answer()
                ));
            }
            thread::sleep(Duration::from_millis(5));
        }
        let bytes = fs::read(&self.file).map_err(|e| format!("{shown}: {e}"));
        let _ = fs::remove_file(&self.file);
        bytes
    }
}

/// The tables of the guest whose kernel printed `serial`: it is stopped, read ([`walk`]), and QEMU
/// is told to quit. The monitor shares stdio with the serial port, so it is changed over to first
/// (Ctrl-A, then C).
fn read_tables(
    to: &mut dyn Write,
    from: &mpsc::Receiver<Vec<u8>>,
    serial: &str,
    file: PathBuf,
) -> Result<Tables> {
    let rsdp = rsdp_address(serial)?;
    let mut monitor = Monitor {
        to,
        from,
        file,
        wait: SAVE_WAIT,
    };
    monitor.say("\x01c")?;
    thread::sleep(Duration::from_millis(250));
    monitor.say("stop\n")?;
    let tables = walk(&mut monitor, rsdp);
    let _ = fs::remove_file(&monitor.file);
    let tables = tables?;
    monitor.say("quit\n")?;
    Ok(tables)
}

// --- The machines ---------------------------------------------------------------------------------

/// A machine whose tables are read.
struct Machine {
    /// Its block's slug.
    slug: &'static str,
    /// Its boot's label.
    label: &'static str,
    topology: Topology,
}

/// The machines (Q3): `boot-test`'s own of two processors, whose DSDT is TASKS item 63's smallest
/// shape, and the discovery machine, with the largest DSDT the boots meet.
const MACHINES: [Machine; 2] = [
    Machine {
        slug: "qemu-two",
        label: "ACPI tables of the two-processor machine",
        topology: Topology::Plain(2),
    },
    Machine {
        slug: "qemu-listed",
        label: "ACPI tables of the discovery machine",
        topology: Topology::Listed,
    },
];

/// The settings every machine here starts from: the defaults, with the person's timeout, firmware
/// and debugging. Any other setting would change the tables, or which boots run, so it is refused.
fn base(asked: &Settings) -> Result<Settings> {
    let base = Settings {
        timeout: asked.timeout,
        ovmf: asked.ovmf.clone(),
        debug: asked.debug,
        github_actions: asked.github_actions,
        ..Settings::default()
    };
    if *asked == base {
        Ok(base)
    } else {
        Err(
            "aml-oracle qemu sets its machines itself, as its results are of them alone: of the \
             ORIGIN_* settings it takes only the boot's timeout, the firmware and the debug log"
                .into(),
        )
    }
}

/// Boots `machine` as `boot-test`'s kernel boot does, as far as the RSDP's line, and reads its
/// tables.
fn boot(machine: &Machine, unsigned: &Path, base: &Settings) -> Result<Tables> {
    let settings = Settings {
        topology: machine.topology,
        ..base.clone()
    };
    let (mut scenario, kernel) = crate::boot_test_scenarios(unsigned, &settings)?
        .into_iter()
        .find(|(s, _)| s.label == crate::KERNEL_BOOT)
        .ok_or("boot-test has no kernel boot")?;
    scenario.label = machine.label;
    scenario.markers = vec![RSDP_LINE.into(), AFTER_RSDP.into()];
    scenario.check = None;
    scenario.capture = Capture::Com1AndMonitor;
    let file = crate::target_dir().join("xtask").join("acpi-table.bin");
    let mut tables = None;
    crate::run_scenario_reading(
        &scenario,
        &kernel,
        &settings,
        None,
        Some(&mut |to, from, serial| {
            tables = Some(read_tables(to, from, serial, file.clone())?);
            Ok(())
        }),
    )?;
    tables.ok_or_else(|| format!("{}: no tables were read", machine.label))
}

// --- The names to evaluate -----------------------------------------------------------------------

/// Object type codes (ACPI 6.6 Table 19.36): the data objects, a device and a method.
const DATA: std::ops::RangeInclusive<u64> = 1..=4;
const DEVICE: u64 = 6;
const METHOD: u64 = 8;

/// Where QEMU's processor devices are, and how many of them have their names evaluated (Q4).
const PROCESSORS: &str = "\\_SB_.CPUS.";
const SAMPLE: usize = 4;

/// The names the kernel's boot proof checks on these machines (TASKS item 63), which the choice of
/// names must hold (Q4).
const BOOT_PROOF: [&str; 4] = ["\\_S5_", "\\PICF", "\\_SB_.PCI0._HID", "\\_SB_.PCI0._CRS"];

/// The names of a block to evaluate, and how many were passed over.
#[derive(Debug, Default, PartialEq, Eq)]
struct Names {
    /// In the order of their paths, which is the order both interpreters take them in: a method
    /// that stores into a name changes what a later one gives.
    evaluated: Vec<String>,
    /// Methods that take arguments.
    with_arguments: usize,
    /// Data objects and methods of the processors after the first [`SAMPLE`].
    of_other_processors: usize,
}

/// Whether the method at `path` takes arguments. The interpreter gives no method's declaration, but
/// refuses a call whose number of arguments is not the declared one before it runs anything, with
/// an error that has no place in a table; any error of the method's own has one.
fn takes_arguments(i: &mut Interpreter<OracleHost>, path: &str) -> bool {
    matches!(i.evaluate(path, &[]), Err(e) if e.kind == ErrorKind::Type && e.at.is_none())
}

/// The names of the block `tables` make that are evaluated. Choosing them runs its methods, so it
/// has an interpreter of its own.
fn names(tables: &[&[u8]]) -> Result<Names> {
    let (mut i, _) = loaded(tables)?;
    let made = namespace(&i)?;
    let sampled: BTreeSet<&str> = made
        .iter()
        .filter(|(_, kind)| *kind == DEVICE)
        .filter_map(|(path, _)| path.strip_prefix(PROCESSORS))
        .filter(|below| !below.contains('.'))
        .take(SAMPLE)
        .collect();
    let mut out = Names::default();
    for (path, kind) in &made {
        if !DATA.contains(kind) && *kind != METHOD {
            continue;
        }
        let of_processor = path
            .strip_prefix(PROCESSORS)
            .and_then(|below| below.split_once('.'));
        if of_processor.is_some_and(|(device, _)| !sampled.contains(device)) {
            out.of_other_processors += 1;
        } else if *kind == METHOD && takes_arguments(&mut i, path) {
            out.with_arguments += 1;
        } else {
            out.evaluated.push(path.clone());
        }
    }
    Ok(out)
}

// --- The command ---------------------------------------------------------------------------------

/// Refuses a directory that is not under `target/`, where Git ignores it: the tables are QEMU's, and
/// never committed.
fn under_target(dir: &Path, target: &Path) -> Result {
    let whole = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    if whole(dir)?.starts_with(whole(target)?) {
        Ok(())
    } else {
        Err(format!(
            "{} is not under {}: QEMU's tables are written nowhere else, so that none is committed",
            dir.display(),
            target.display()
        ))
    }
}

/// `qemu <dir>`: boots each of [`MACHINES`], and writes its definition blocks beside those `write`
/// left in `dir`, with Origin's results, in the same form. A block an earlier machine gave is not
/// written again.
pub(super) fn run(dir: &Path) -> Result {
    let base = base(&Settings::from_env()?)?;
    let target = crate::target_dir();
    fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    let mut blocks = 0;
    if dir.exists() {
        under_target(dir, &target)?;
        for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.contains("-qemu-") {
                return Err(format!(
                    "{} already holds {name}: aml-oracle qemu writes beside aml-oracle write's \
                     blocks, once",
                    dir.display()
                ));
            }
            blocks += usize::from(name.ends_with(".origin"));
        }
    }
    crate::in_turn("aml-oracle qemu", || {
        let unsigned = crate::pack_kernel(&crate::build_kernel()?)?;
        let mut seen: Vec<(Vec<u8>, &str)> = Vec::new();
        for machine in &MACHINES {
            let tables = boot(machine, &unsigned, &base)?;
            for t in tables.listed.iter().chain([&tables.dsdt]) {
                println!(
                    "xtask: aml-oracle: {}: {} {} bytes, SHA-256 {}",
                    machine.slug,
                    text(&t.signature.0),
                    t.bytes.len(),
                    hex(&origin_crypto::Sha256::digest(&t.bytes), "")
                );
            }
            let block: Vec<&[u8]> = tables
                .definition_blocks()
                .map(|t| t.bytes.as_slice())
                .collect();
            let digest: Vec<u8> = block
                .iter()
                .flat_map(|t| origin_crypto::Sha256::digest(t))
                .collect();
            if let Some((_, first)) = seen.iter().find(|(d, _)| *d == digest) {
                println!(
                    "xtask: aml-oracle: {}: its definition blocks are {first}'s, compared once",
                    machine.slug
                );
                continue;
            }
            seen.push((digest, machine.slug));
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            under_target(dir, &target)?;
            blocks += 1;
            write_block(dir, &format!("{blocks:02}-{}", machine.slug), &block)?;
        }
        Ok(())
    })
}

/// Writes one machine's definition blocks to `dir` with Origin's results, and says what was and was
/// not evaluated.
fn write_block(dir: &Path, stem: &str, block: &[&[u8]]) -> Result {
    let names = names(block).map_err(|e| format!("{stem}: {e}"))?;
    if let Some(missing) = BOOT_PROOF
        .iter()
        .find(|n| !names.evaluated.iter().any(|e| e == *n))
    {
        return Err(format!(
            "{stem}: {missing}, which the kernel's boot proof checks, is not among the names \
             evaluated"
        ));
    }
    let results = run_origin(block, &names.evaluated).map_err(|e| format!("{stem}: {e}"))?;
    put(dir, stem, block, &results)?;
    let (regions, tables, breakpoints, _) = results.left_out();
    println!(
        "xtask: aml-oracle: {stem}: {} definition blocks, {} names made; {} evaluations, of which \
         {regions} are left out as they touched a region, {tables} as they asked for a table and \
         {breakpoints} as they reached a BreakPoint; not evaluated: {} methods that take arguments, \
         and {} names of the processors after the first {SAMPLE}",
        block.len(),
        results.names.len(),
        results.evals.len(),
        names.with_arguments,
        names.of_other_processors
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// Where the tests' tables are.
    const RSDP: u64 = 0xE_0000;
    const ROOT: u64 = 0x7000_0000;
    const FADT: u64 = 0x7000_1000;
    const MADT: u64 = 0x7000_2000;
    const FIRST_SSDT: u64 = 0x7000_3000;
    const SECOND_SSDT: u64 = 0x1_0000_0000;
    const DSDT: u64 = 0x7000_4000;

    /// Guest memory that holds tables at their addresses and nothing between them, and counts the
    /// reads.
    #[derive(Default)]
    struct Fake {
        at: BTreeMap<u64, Vec<u8>>,
        saves: Vec<(u64, usize)>,
        /// Give one byte fewer than asked for at this address.
        short_at: Option<u64>,
    }

    impl Memory for Fake {
        fn save(&mut self, address: u64, len: usize) -> Result<Vec<u8>> {
            self.saves.push((address, len));
            let whole = self.at.get(&address).ok_or("nothing is there")?;
            let len = len - usize::from(self.short_at == Some(address));
            whole
                .get(..len)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| "it ends too soon".into())
        }
    }

    /// Set the byte at `at` so that `bytes` sum to zero.
    fn sum(bytes: &mut [u8], at: usize) {
        bytes[at] = 0;
        let total = bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        bytes[at] = total.wrapping_neg();
    }

    /// A table with a header (§5.2.6).
    fn a_table(signature: &[u8; 4], revision: u8, body: &[u8]) -> Vec<u8> {
        let mut t = signature.to_vec();
        t.extend(
            u32::try_from(HEADER_LEN + body.len())
                .unwrap()
                .to_le_bytes(),
        );
        t.extend([revision, 0]);
        t.extend(b"OEMID_OEMTABLE");
        t.extend([1, 0, 0, 0]);
        t.extend(b"TEST");
        t.extend([1, 0, 0, 0]);
        t.extend(body);
        assert_eq!(t.len(), HEADER_LEN + body.len());
        sum(&mut t, 9);
        t
    }

    /// An RSDP (§5.2.5.3, Table 5.3). Revision 0's ends after 20 bytes: what follows it here is
    /// not part of it, and would be an extended part that does not sum to zero.
    fn an_rsdp(revision: u8, rsdt: u32, xsdt: u64) -> Vec<u8> {
        let mut r = b"RSD PTR ".to_vec();
        r.push(0);
        r.extend(b"OEMID_");
        r.push(revision);
        r.extend(rsdt.to_le_bytes());
        r.extend(36u32.to_le_bytes());
        r.extend(xsdt.to_le_bytes());
        r.extend([0x5A, 0, 0, 0]);
        assert_eq!(r.len(), RSDP_LEN);
        sum(&mut r[..RSDP_FIRST], 8);
        if revision >= 2 {
            sum(&mut r, 32);
        }
        r
    }

    /// A FADT of ACPI 6's length whose `DSDT` is `low` and whose `X_DSDT` is `wide` (§5.2.9).
    fn a_fadt(low: u32, wide: u64) -> Vec<u8> {
        let mut body = vec![0; 276 - HEADER_LEN];
        body[40 - HEADER_LEN..44 - HEADER_LEN].copy_from_slice(&low.to_le_bytes());
        body[140 - HEADER_LEN..148 - HEADER_LEN].copy_from_slice(&wide.to_le_bytes());
        a_table(b"FACP", 6, &body)
    }

    fn an_xsdt(entries: &[u64]) -> Vec<u8> {
        let body: Vec<u8> = entries.iter().flat_map(|e| e.to_le_bytes()).collect();
        a_table(b"XSDT", 1, &body)
    }

    /// A machine whose XSDT lists an SSDT, the FADT, the MADT and another SSDT.
    fn a_machine() -> Fake {
        let mut m = Fake::default();
        m.at.insert(RSDP, an_rsdp(2, 0xDEAD_0000, ROOT));
        m.at.insert(ROOT, an_xsdt(&[FIRST_SSDT, FADT, MADT, SECOND_SSDT]));
        m.at.insert(FIRST_SSDT, a_table(b"SSDT", 1, b"one"));
        m.at.insert(FADT, a_fadt(0, DSDT));
        m.at.insert(MADT, a_table(b"APIC", 5, &[0; 8]));
        m.at.insert(SECOND_SSDT, a_table(b"SSDT", 1, b"two"));
        m.at.insert(DSDT, a_table(b"DSDT", 1, b"the dsdt"));
        m
    }

    fn refused(mut m: Fake, with: &str) {
        let e = walk(&mut m, RSDP).expect_err("the walk took it");
        assert!(e.contains(with), "{e:?} does not say {with:?}");
    }

    /// The machine with `change` made to the table at `address`.
    fn changed(address: u64, change: impl FnOnce(&mut Vec<u8>)) -> Fake {
        let mut m = a_machine();
        change(m.at.get_mut(&address).unwrap());
        m
    }

    #[test]
    fn the_walk_finds_every_table_and_the_dsdt_behind_the_fadt() {
        let mut m = a_machine();
        let t = walk(&mut m, RSDP).unwrap();
        let listed: Vec<(String, u64)> = t
            .listed
            .iter()
            .map(|s| (text(&s.signature.0), s.address))
            .collect();
        assert_eq!(
            listed,
            [
                ("XSDT", ROOT),
                ("SSDT", FIRST_SSDT),
                ("FACP", FADT),
                ("APIC", MADT),
                ("SSDT", SECOND_SSDT)
            ]
            .map(|(s, a)| (s.to_string(), a))
        );
        // The DSDT first, then the SSDTs in the XSDT's order (§5.2.11).
        let blocks: Vec<(u64, &[u8])> = t
            .definition_blocks()
            .map(|s| (s.address, &s.bytes[HEADER_LEN..]))
            .collect();
        assert_eq!(
            blocks,
            [
                (DSDT, &b"the dsdt"[..]),
                (FIRST_SSDT, b"one"),
                (SECOND_SSDT, b"two")
            ]
        );
        // The RSDP once, and each of the six tables twice: its header, then all of it.
        assert_eq!(m.saves.len(), 1 + 2 * 6);
        for pair in m.saves[1..].chunks(2) {
            assert_eq!(pair[0], (pair[1].0, HEADER_LEN));
            assert_eq!(pair[1].1, m.at[&pair[1].0].len());
        }
    }

    #[test]
    fn before_revision_2_the_rsdp_is_20_bytes_and_gives_the_rsdt() {
        for revision in [0, 1] {
            let mut m = a_machine();
            m.at.insert(
                RSDP,
                an_rsdp(revision, u32::try_from(ROOT).unwrap(), 0xDEAD_0000),
            );
            let body: Vec<u8> = [FADT, MADT]
                .iter()
                .flat_map(|e| u32::try_from(*e).unwrap().to_le_bytes())
                .collect();
            m.at.insert(ROOT, a_table(b"RSDT", 1, &body));
            assert!(!sums_to_zero(&m.at[&RSDP]), "the rest is not checked");
            let t = walk(&mut m, RSDP).unwrap();
            assert_eq!(t.listed[0].signature, Signature::new(b"RSDT"));
            assert_eq!(t.listed.len(), 3);
            assert_eq!(t.dsdt.address, DSDT);
        }
    }

    #[test]
    fn a_fadt_without_x_dsdt_gives_dsdt() {
        let mut m = a_machine();
        m.at.insert(FADT, a_fadt(u32::try_from(DSDT).unwrap(), 0));
        assert_eq!(walk(&mut m, RSDP).unwrap().dsdt.address, DSDT);
    }

    #[test]
    fn an_rsdp_longer_than_revision_2_s_is_summed_whole() {
        let long = |last: u8| {
            changed(RSDP, |r| {
                r.extend([0, 0, 0, last]);
                r[20..24].copy_from_slice(&40u32.to_le_bytes());
                sum(&mut r[..RSDP_FIRST], 8);
                sum(r, 32);
            })
        };
        let mut m = long(7);
        walk(&mut m, RSDP).unwrap();
        assert_eq!(m.saves[..2], [(RSDP, 36), (RSDP, 40)]);
        let mut m = long(7);
        m.at.get_mut(&RSDP).unwrap()[39] = 8;
        refused(m, "its 40 bytes do not sum to zero");
    }

    #[test]
    fn a_wrong_rsdp_signature_is_refused() {
        refused(
            changed(RSDP, |r| {
                r[7] = b'_';
                sum(&mut r[..RSDP_FIRST], 8);
                sum(r, 32);
            }),
            "its signature is not",
        );
    }

    /// The first checksum covers bytes 0 to 19, and the second the whole structure, itself and the
    /// first included: each is broken here while the other holds.
    #[test]
    fn a_wrong_rsdp_first_checksum_is_refused() {
        refused(
            changed(RSDP, |r| {
                r[8] = r[8].wrapping_add(1);
                sum(r, 32);
            }),
            "its first 20 bytes do not sum to zero",
        );
    }

    #[test]
    fn a_wrong_rsdp_extended_checksum_is_refused() {
        refused(
            changed(RSDP, |r| r[32] = r[32].wrapping_add(1)),
            "its 36 bytes do not sum to zero",
        );
    }

    #[test]
    fn an_rsdp_length_out_of_range_is_refused() {
        for length in [0u32, 35, 4097, u32::MAX] {
            refused(
                changed(RSDP, |r| {
                    r[20..24].copy_from_slice(&length.to_le_bytes());
                    sum(r, 32);
                }),
                &format!("a length of {length} bytes"),
            );
        }
    }

    #[test]
    fn an_rsdp_with_no_root_table_is_refused() {
        let mut m = a_machine();
        // Revision 2 gives the XSDT; an RSDT beside it does not stand in for it.
        m.at.insert(RSDP, an_rsdp(2, u32::try_from(ROOT).unwrap(), 0));
        refused(m, "it gives no address for the XSDT");
    }

    #[test]
    fn a_root_table_of_the_other_kind_is_refused() {
        let mut m = a_machine();
        m.at.insert(ROOT, a_table(b"RSDT", 1, &[]));
        refused(m, "the XSDT at 0x70000000: signature \"RSDT\"");
    }

    #[test]
    fn a_wrong_table_checksum_is_refused_with_the_table_s_name_and_address() {
        refused(
            changed(ROOT, |t| t[9] = t[9].wrapping_add(1)),
            "the XSDT at 0x70000000: signature \"XSDT\": ",
        );
        refused(
            changed(MADT, |t| t[40] = 1),
            "a listed table at 0x70002000: signature \"APIC\": ",
        );
        refused(
            changed(DSDT, |t| t[40] ^= 1),
            "the DSDT at 0x70004000: signature \"DSDT\": ",
        );
    }

    #[test]
    fn a_table_length_out_of_range_is_refused_before_it_is_read() {
        for length in [35u32, (4 << 20) + 1, u32::MAX] {
            let mut m = changed(MADT, |t| t[4..8].copy_from_slice(&length.to_le_bytes()));
            let e = walk(&mut m, RSDP).unwrap_err();
            assert!(
                e.contains(&format!("\"APIC\", and a length of {length} bytes")),
                "{e}"
            );
            assert_eq!(m.saves.last(), Some(&(MADT, HEADER_LEN)));
        }
    }

    #[test]
    fn a_fadt_that_names_no_dsdt_is_refused() {
        let mut m = a_machine();
        m.at.insert(FADT, a_fadt(0, 0));
        refused(m, "\"FACP\" at 0x70001000: ");
    }

    #[test]
    fn no_fadt_and_a_second_one_are_refused() {
        let mut m = a_machine();
        m.at.insert(ROOT, an_xsdt(&[MADT]));
        refused(m, "lists no FADT");
        let mut m = a_machine();
        m.at.insert(ROOT, an_xsdt(&[FADT, MADT, FADT]));
        refused(m, "lists a second FADT");
    }

    #[test]
    fn a_dsdt_with_another_signature_is_refused() {
        let mut m = a_machine();
        m.at.insert(DSDT, a_table(b"SSDT", 1, b"not it"));
        refused(m, "the DSDT at 0x70004000: signature \"SSDT\"");
    }

    #[test]
    fn a_psdt_is_refused() {
        let mut m = a_machine();
        m.at.insert(MADT, a_table(b"PSDT", 1, b"old"));
        refused(m, "\"PSDT\" at 0x70002000: the oracle loads no PSDT");
    }

    #[test]
    fn fewer_bytes_than_asked_for_are_refused() {
        for address in [RSDP, ROOT, MADT, DSDT] {
            let mut m = a_machine();
            m.short_at = Some(address);
            refused(m, "bytes were asked for, and ");
        }
    }

    // --- The monitor ---

    /// QEMU's monitor over a guest's memory: it takes what is written to it a line at a time, keeps
    /// each command, and does `pmemsave`.
    struct FakeQemu {
        guest: Fake,
        line: Vec<u8>,
        commands: Vec<String>,
        /// How many bytes more or fewer than asked for it writes.
        wrong_by: isize,
    }

    impl FakeQemu {
        fn new() -> Self {
            Self {
                guest: a_machine(),
                line: Vec::new(),
                commands: Vec::new(),
                wrong_by: 0,
            }
        }

        fn run(&mut self, command: &str) {
            if let Some(rest) = command.strip_prefix("pmemsave 0x") {
                let (address, rest) = rest.split_once(' ').unwrap();
                let (len, file) = rest.split_once(' ').unwrap();
                let address = u64::from_str_radix(address, 16).unwrap();
                let file = file.strip_prefix('"').unwrap().strip_suffix('"').unwrap();
                let mut bytes = self.guest.save(address, len.parse().unwrap()).unwrap();
                let len = bytes.len().checked_add_signed(self.wrong_by).unwrap();
                bytes.resize(len, 0);
                fs::write(file, bytes).unwrap();
                self.commands.push(format!("pmemsave {address:#x}"));
            } else {
                self.commands.push(command.to_string());
            }
        }
    }

    impl Write for FakeQemu {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            for &b in bytes {
                if b == b'\n' {
                    let line = String::from_utf8(std::mem::take(&mut self.line)).unwrap();
                    self.run(&line);
                } else {
                    self.line.push(b);
                }
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A file of this test's own, where no other is.
    fn a_file(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!("xtask-t216-{}-{test}.bin", std::process::id()))
    }

    const SERIAL: &str = "origin-kernel: before\norigin-kernel: ACPI RSDP at 0xe0000\n\
                          origin-kernel: kernel segment 0: R\n";

    #[test]
    fn the_tables_are_read_from_a_stopped_guest_which_then_quits() {
        let mut qemu = FakeQemu::new();
        let (_tx, rx) = mpsc::channel();
        let file = a_file("whole");
        let read = read_tables(&mut qemu, &rx, SERIAL, file.clone()).unwrap();
        assert_eq!(read, walk(&mut a_machine(), RSDP).unwrap());
        assert!(!file.exists(), "the last table's file is left");
        // Ctrl-A, then C, changes over to the monitor.
        assert_eq!(qemu.commands[0], "\u{1}cstop");
        assert_eq!(qemu.commands.last().map(String::as_str), Some("quit"));
        let saves = &qemu.commands[1..qemu.commands.len() - 1];
        assert_eq!(saves.len(), 13);
        assert!(saves.iter().all(|c| c.starts_with("pmemsave 0x")));
        assert_eq!(saves[0], "pmemsave 0xe0000");
    }

    #[test]
    fn a_file_of_another_length_is_refused_and_not_left() {
        let file = a_file("length");
        let save = |wrong_by: isize| {
            let mut qemu = FakeQemu::new();
            qemu.wrong_by = wrong_by;
            let (tx, rx) = mpsc::channel();
            tx.send(b"(qemu) pmemsave\r\nno such range\r\n".to_vec())
                .unwrap();
            let mut monitor = Monitor {
                to: &mut qemu,
                from: &rx,
                file: file.clone(),
                wait: Duration::from_millis(50),
            };
            read(&mut monitor, "the DSDT", DSDT, HEADER_LEN).unwrap_err()
        };
        let short = save(-1);
        assert!(
            short.starts_with("the DSDT at 0x70004000: 36 bytes were asked for, and ")
                && short.contains(" holds 35; the monitor said: ")
                && short.contains("no such range"),
            "{short}"
        );
        assert_eq!(
            save(1),
            "the DSDT at 0x70004000: 36 bytes were asked for, and 37 came"
        );
        let _ = fs::remove_file(&file);
        // A walk that stops leaves no file either.
        let mut qemu = FakeQemu::new();
        qemu.wrong_by = 1;
        let (_tx, rx) = mpsc::channel();
        read_tables(&mut qemu, &rx, SERIAL, file.clone()).unwrap_err();
        assert!(!file.exists());
    }

    #[test]
    fn the_rsdp_s_address_is_the_kernel_s_line_s() {
        assert_eq!(rsdp_address(SERIAL), Ok(0xE_0000));
        assert!(rsdp_address("origin-boot: ACPI RSDP at 0xe0000\n").is_err());
        assert!(rsdp_address("origin-kernel: ACPI RSDP at 0x\n").is_err());
        assert!(rsdp_address("origin-kernel: ACPI RSDP at 0xe0000?\n").is_err());
    }

    // --- The command ---

    #[test]
    fn the_machines_are_the_command_s_own() {
        assert_eq!(base(&Settings::default()), Ok(Settings::default()));
        let timed = Settings {
            timeout: Some(Duration::from_secs(900)),
            ..Settings::default()
        };
        assert_eq!(base(&timed), Ok(timed.clone()));
        for asked in [
            Settings {
                topology: Topology::Plain(3),
                ..Settings::default()
            },
            Settings {
                cpu: "host".into(),
                ..Settings::default()
            },
            Settings {
                only: "kernel boot".into(),
                ..Settings::default()
            },
        ] {
            assert!(base(&asked).is_err(), "{asked:?}");
        }
        // `run` finds an earlier run's blocks by this part of their names.
        assert!(MACHINES.iter().all(|m| m.slug.starts_with("qemu-")));
    }

    #[test]
    fn the_blocks_are_written_only_under_the_target_directory() {
        let top = std::env::temp_dir().join(format!("xtask-t216-{}-dirs", std::process::id()));
        let target = top.join("target");
        let inside = target.join("a").join("b");
        let beside = top.join("target-not");
        for d in [&inside, &beside] {
            fs::create_dir_all(d).unwrap();
        }
        assert_eq!(under_target(&inside, &target), Ok(()));
        for outside in [beside, target.join("..").join("target-not"), top.clone()] {
            assert!(under_target(&outside, &target).is_err(), "{outside:?}");
        }
        fs::remove_dir_all(&top).unwrap();
    }
}

/// The choice of names and a block's files, on blocks made with `origin-aml`'s test encoder.
#[cfg(test)]
mod block_tests {
    use std::fs;
    use std::path::Path;

    use super::super::encode::*;
    use super::super::{Eval, parse_origin, run_origin};
    use super::{names, write_block};

    /// The four names the boot proof checks, as tables give them.
    fn boot_proof_names() -> Vec<B> {
        vec![
            name("_S5", package(1, &[zero()])),
            name("PICF", zero()),
            scope(
                "\\_SB",
                &[device(
                    "PCI0",
                    &[
                        name("_HID", int(0x0A08_D041)),
                        name("_CRS", buffer(byte(2), &[0x79, 0])),
                    ],
                )],
            ),
        ]
    }

    #[test]
    fn data_objects_and_methods_with_no_arguments_are_evaluated() {
        let body = [
            name("I0", one()),
            name("S0", string("s")),
            name("B0", buffer(byte(1), &[1])),
            name("P0", package(1, &[one()])),
            method("M0", 0, &[ret(one())]),
            method("M1", 1, &[ret(arg(0))]),
            method("M7", 7, &[ret(arg(6))]),
            // Takes no arguments, and fails with the same kind of error as a wrong call.
            method("MT", 0, &[ret(add(nm("DV"), one(), none()))]),
            device("DV", &[name("X", one())]),
            mutex("MX", 0),
            event("EV"),
            op_region("R0", 1, byte(0x70), byte(1)),
            field("R0", 1, &[Fe::Named("FU", 8)]),
        ];
        let dsdt = table(b"DSDT", 2, &body);
        let n = names(&[&dsdt]).unwrap();
        assert_eq!(
            n.evaluated,
            [
                "\\B0__",
                "\\DV__.X___",
                "\\I0__",
                "\\M0__",
                "\\MT__",
                "\\P0__",
                "\\S0__"
            ]
        );
        assert_eq!((n.with_arguments, n.of_other_processors), (2, 0));
        let r = run_origin(&[&dsdt], &n.evaluated).unwrap();
        assert!(r.evals.contains(&("\\MT__".into(), Eval::Failed)));
    }

    #[test]
    fn only_the_first_four_processors_names_are_evaluated() {
        let processor = |k: usize| {
            device(
                &format!("C{k:03}"),
                &[
                    name("_UID", int(k as u64)),
                    method("_STA", 0, &[ret(one())]),
                    method("_OST", 3, &[]),
                ],
            )
        };
        let mut below: Vec<B> = (0..6).map(processor).collect();
        below.insert(0, name("_HID", string("ACPI0010")));
        let body = [scope(
            "\\_SB",
            &[
                device("CPUS", &below),
                device("CPUX", &[name("_UID", one())]),
            ],
        )];
        let n = names(&[&table(b"DSDT", 1, &body)]).unwrap();
        let mut expected: Vec<String> = (0..4)
            .flat_map(|k| ["_STA", "_UID"].map(|m| format!("\\_SB_.CPUS.C{k:03}.{m}")))
            .collect();
        expected.push("\\_SB_.CPUS._HID".into());
        expected.push("\\_SB_.CPUX._UID".into());
        assert_eq!(n.evaluated, expected);
        // Each of the first four has a method that takes arguments; the last two's names are
        // counted whatever they are.
        assert_eq!((n.with_arguments, n.of_other_processors), (4, 6));
    }

    #[test]
    fn a_block_is_the_dsdt_and_its_ssdts_in_order() {
        let dir = std::env::temp_dir().join(format!("xtask-t216-{}-block", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut body = boot_proof_names();
        body.push(name("A0", one()));
        let dsdt = table(b"DSDT", 1, &body);
        // The second loads only after the first, and both after the DSDT.
        let first = table(
            b"SSDT",
            2,
            &[name("A1", ones()), scope("\\_SB.PCI0", &[name("Y", one())])],
        );
        let second = table(
            b"SSDT",
            2,
            &[scope("\\_SB.PCI0", &[method("Z", 0, &[ret(nm("\\A1"))])])],
        );
        write_block(&dir, "07-qemu-x", &[&dsdt, &first, &second]).unwrap();
        for (file, bytes) in [("aml", &dsdt), ("ssdt1", &first), ("ssdt2", &second)] {
            assert_eq!(
                &fs::read(dir.join(format!("07-qemu-x.{file}"))).unwrap(),
                bytes
            );
        }
        let r = parse_origin(&fs::read_to_string(dir.join("07-qemu-x.origin")).unwrap()).unwrap();
        // The DSDT's revision gives the width of every block (§5.2.11.1).
        assert_eq!(r.width, 32);
        assert!(r.evals.contains(&(
            "\\_SB_.PCI0.Z___".into(),
            Eval::Value("int 0xffffffff".into())
        )));
        let given = fs::read_to_string(dir.join("07-qemu-x.names")).unwrap();
        assert_eq!(given.lines().count(), r.evals.len());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_block_without_one_of_the_boot_proof_s_names_is_refused() {
        for (k, expected) in ["_S5_", "PICF", "_HID"].iter().enumerate() {
            let mut body = boot_proof_names();
            body.remove(k);
            let e = write_block(
                Path::new("/nowhere"),
                "01-qemu-x",
                &[&table(b"DSDT", 1, &body)],
            )
            .unwrap_err();
            assert!(
                e.starts_with("01-qemu-x: ") && e.contains(expected) && e.contains("boot proof"),
                "{e}"
            );
        }
    }
}
