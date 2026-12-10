//! `cargo xtask aml-oracle`: ACPICA's `acpiexec` as an oracle for the system's AML interpreter,
//! `intuence-aml` (TASKS item 162; owner item 378; ADR-0019, row A19-A3).
//!
//! Both interpreters are given the same definition blocks, and three things are compared, block
//! by block (the coordinating session's rulings of 2026-11-29, Q3):
//!
//! - whether the block loads;
//! - its namespace: each name the block made, by its full path and its object type (ACPI 6.6
//!   Table 19.36);
//! - the evaluation of each name the block's list gives, in that order: an Integer at the
//!   block's width (its revision, §19.6.29), a String, a Buffer's bytes, a Package's elements, a
//!   reference's path, nothing, or that the evaluation failed. A failure's kind is not compared,
//!   since the two interpreters report errors differently.
//!
//! **The system's host refuses every region access and every table request,** as the kernel's boot
//! proof's host does (Q4), and counts each. An evaluation during which it refused one is left out
//! of the comparison and counted, and so is a load: what `acpiexec`'s emulation of a region
//! answers is not the system's to match.
//!
//! **A disagreement is resolved from ACPI 6.6, never by matching ACPICA** (owner item 378). Each
//! is a finding for the coordinating session. Once ruled, it is listed in the ledger
//! (`docs/research/2026-11-29-aml-oracle.md`), and the comparison fails on any it does not list
//! (Q6). Nothing here changes `intuence-aml`.
//!
//! **xtask never runs `acpiexec`** (Q7). CI's job `aml-oracle` downloads ACPICA's
//! release 20260930, checks it against the digest `ci.yml` pins, builds `acpiexec` and runs it on
//! the blocks this module writes. Nothing of ACPICA is unpacked, built or run on a developer's
//! machine, and nothing from it is committed or uploaded (Q2).
//!
//! **`compare`** reads `acpiexec`'s output beside each block, in the form the first control
//! run's log showed (run 46317517473; Q5), and compares. It fails on a disagreement the ledger
//! does not list, on a listed one whose results changed or which no longer occurs, and on output
//! it cannot read (Q-B). These limits follow:
//!
//! - **`acpiexec` runs with `-di` and `-dr`:** no `_STA` or `_INI` at initialization, and no
//!   repair of a method's returned value (Q-A), as the system's side does neither. So the comparison
//!   says nothing about ACPICA's repair of predefined names' results.
//! - **An alias is compared by its presence in the namespace.** The system's public interface
//!   reports the alias node itself, by design: a namespace walk that followed aliases would count
//!   each target twice. So its target and its type are compared inside AML instead, by the
//!   evaluations of the oracle's own `namespace` block (F3).
//! - **An evaluation that reaches a `BreakPoint` is left out** (Q-D, 2026-11-30), and its name is
//!   not given to `acpiexec`: as a debugger, it stops there and refuses the rest of its batch.
//!   ACPI 6.6 §19.6.9 makes `BreakPoint` a Noop outside a debugger, so these could be compared
//!   once `acpiexec` can run without stopping at one.
//! - **`acpiexec` refuses a batch of commands longer than 1,023 characters** (run 47008753271). Each
//!   block here is one run of it. A block of QEMU's has too many names for one, so it has several
//!   ([`qemu`]), each from the block as it loads, on both sides: no evaluation sees what one of
//!   another run stored.
//! - **An evaluation that reads `Timer` is left out** ([`TIMER`] names them): the system's clock is
//!   its host's count and `acpiexec`'s the time of day, so `Timer`'s value is never compared.
//!   The list fails closed: a result that depends on `Timer` and is not listed differs from run
//!   to run and fails the job, and a listed name its block does not hold fails `write`.
//!
//! **The blocks** (Q1, and the coordinating session's ruling of 2026-11-29 on it, option A) are
//! made here and on the runner, never committed:
//!
//! - the oracle's own few ([`own_blocks`]), which show each kind of result and of named object,
//!   and which this module's host tests use;
//! - each case of `intuence-aml`'s test of what each opcode does (`semantics.rs`), with the names its
//!   check evaluates through its helpers with no arguments, in its order. What a check evaluates
//!   itself, with `evaluate` and arguments (such as `F0` with 5, 15 and 25), is not recorded,
//!   so not compared. The file is taken by `#[path]`, with the shims below for its
//!   `super::` helpers and the five names xtask's root imports for its `crate::` paths. It is
//!   compiled only outside xtask's tests: its `#[test]`s are `intuence-aml`'s. `random.rs`'s blocks
//!   are not here: that file needs `intuence-aml`'s private modules (TASKS item 201).
//!
//! Both are written with `intuence-aml`'s test encoder (`encode.rs`, from ACPI 6.6 chapter 20
//! alone), taken by `#[path]` as the kernel's boot proof takes it.
//!
//! **QEMU's own tables** are a third kind, read out of booted machines by `aml-oracle qemu` and
//! written beside these in the same form ([`qemu`]; TASKS item 216).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use intuence_aml::{
    BridgeBus, BufferAccess, Config, DefinitionBlock, Host, HostError, IntegerWidth, Interpreter,
    Limits, Node, RegionAccess, Report, TableKey, Trace, Value,
};

use crate::Result;

// The encoder's every construct is here; the oracle's blocks use some of them.
#[allow(dead_code)]
#[path = "../../../firmware/acpi/aml/src/tests/encode.rs"]
mod encode;

// `intuence-aml`'s test of each opcode's meaning, for its cases (see the module's documentation).
// Its runner and its coverage test are not used here.
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../../../firmware/acpi/aml/src/tests/semantics.rs"]
mod semantics;

// QEMU's own tables (TASKS item 216).
mod qemu;

use encode::B;

/// The command's usage, for its errors.
const USAGE: &str = "usage: cargo xtask aml-oracle write <new or empty directory> | qemu \
                     <directory> | compare <directory>";

/// `cargo xtask aml-oracle …`.
pub(crate) fn run(args: &[&str]) -> Result {
    match args {
        ["write", dir] => write(Path::new(dir)),
        ["qemu", dir] => qemu::run(Path::new(dir)),
        ["compare", dir] => compare(Path::new(dir)),
        _ => Err(USAGE.into()),
    }
}

// --- The blocks ------------------------------------------------------------------------------

/// One definition block: its name in the file names, its integer width (so its revision), its
/// term list, and the names to evaluate, in order, as full paths ([`canonical`]).
#[derive(Debug)]
struct Block {
    slug: String,
    width: IntegerWidth,
    body: Vec<B>,
    names: Vec<String>,
}

impl Block {
    fn new(slug: &str, width: IntegerWidth, body: Vec<B>, names: &[&str]) -> Self {
        Self {
            slug: slug.to_string(),
            width,
            body,
            names: names.iter().map(|n| canonical(n)).collect(),
        }
    }

    /// The whole table: a DSDT whose revision sets the block's width (§19.6.29).
    fn table(&self) -> Vec<u8> {
        let revision = match self.width {
            IntegerWidth::Bits32 => 1,
            IntegerWidth::Bits64 => 2,
        };
        encode::table(b"DSDT", revision, &self.body)
    }
}

/// A method `path` with no arguments returning `v`.
fn returns(path: &str, v: B) -> B {
    encode::method(path, 0, &[encode::ret(v)])
}

/// Every block the oracle writes: its own, then `semantics.rs`'s cases, with a line saying how
/// many of those cases' checks passed under the [`CaseHost`].
fn all_blocks() -> (Vec<Block>, String) {
    #[cfg(not(test))]
    {
        let mut blocks = own_blocks();
        let own = blocks.len();
        let (cases, failed) = semantics_blocks();
        let note = format!(
            "{own} of the oracle's own and {} of semantics.rs's cases, {}",
            cases.len(),
            if failed.is_empty() {
                "whose checks all passed under the case host".to_string()
            } else {
                format!(
                    "whose checks passed under the case host but for {}",
                    failed.join(", ")
                )
            }
        );
        blocks.extend(cases);
        (blocks, note)
    }
    #[cfg(test)]
    {
        let blocks = own_blocks();
        let note = format!("{} of the oracle's own", blocks.len());
        (blocks, note)
    }
}

/// The oracle's own blocks. Each method returns a value, so that its evaluation is compared, and
/// together they show each kind of result and each kind of named object.
fn own_blocks() -> Vec<Block> {
    use encode::*;
    vec![
        Block::new(
            "data",
            IntegerWidth::Bits64,
            vec![
                returns("C0", zero()),
                returns("C1", one()),
                returns("C2", ones()),
                returns("C3", byte(0xAB)),
                returns("C4", word(0xABCD)),
                returns("C5", dword(0xDEAD_BEEF)),
                returns("C6", qword(0x0123_4567_89AB_CDEF)),
                returns("C7", revision()),
                name("S0", string("Intuence Operating System")),
                name("B0", buffer(byte(4), &[1, 2, 0xFE, 0xFF])),
                name(
                    "P0",
                    package(3, &[one(), string("x"), package(2, &[byte(7)])]),
                ),
                returns("M0", package(2, &[word(0x1234), buffer(byte(1), &[9])])),
                device("DV0", &[]),
                returns("R0", nm("DV0")),
                // What `R0` returns, through `ObjectType` (§19.6.97), and a reference made with
                // `RefOf`: the probes of finding F2 (TASKS item 162's findings, 2026-11-30).
                method(
                    "R1",
                    0,
                    &[store(call("R0", &[]), local(0)), ret(object_type(local(0)))],
                ),
                returns("R2", ref_of(nm("DV0"))),
                method("N0", 0, &[]),
            ],
            &[
                "C0", "C1", "C2", "C3", "C4", "C5", "C6", "C7", "S0", "B0", "P0", "M0", "R0", "R1",
                "R2", "N0",
            ],
        ),
        Block::new(
            "width-32",
            IntegerWidth::Bits32,
            vec![
                returns("C2", ones()),
                returns("C6", qword(0x0123_4567_89AB_CDEF)),
                returns("A0", add(dword(0xFFFF_FFFF), one(), none())),
                returns("A1", bin(0x79, one(), byte(31), none())),
            ],
            &["C2", "C6", "A0", "A1"],
        ),
        Block::new(
            "namespace",
            IntegerWidth::Bits64,
            vec![
                // 5 is no other name's value here, so evaluating the alias shows its target
                // (finding F3).
                name("V0", byte(5)),
                alias("V0", "AL0"),
                mutex("MX0", 0),
                event("EV0"),
                op_region("OR0", 1, word(0x80), byte(4)),
                field("OR0", 0x01, &[Fe::Named("FD0", 8)]),
                name("BF", buffer(byte(4), &[0; 4])),
                create_byte_field(nm("BF"), zero(), "BFB0"),
                method("MA", 2, &[ret(add(arg(0), arg(1), none()))]),
                scope("\\_SB", &[device("D1", &[name("V", byte(4))])]),
                power_resource("PR0", 0, 0, &[]),
                thermal_zone("TZ0", &[]),
                // `ObjectType` of an alias, which §19.6.97 gives as its base object's
                // (finding F3).
                returns("OT0", object_type(nm("AL0"))),
            ],
            &["\\_SB.D1.V", "AL0", "BFB0", "OT0"],
        ),
        Block::new(
            "failures",
            IntegerWidth::Bits64,
            vec![
                op_region("OR1", 1, word(0x80), byte(4)),
                field("OR1", 0x01, &[Fe::Named("FD1", 8)]),
                method(
                    "E0",
                    0,
                    &[divide(one(), zero(), none(), local(0)), ret(local(0))],
                ),
                returns("E1", index(package(1, &[one()]), byte(5), none())),
                returns("E2", nm("FD1")),
                returns("E4", nm("NOPE")),
                method("E3", 0, &[fatal(1, 2, byte(3))]),
            ],
            &["E0", "E1", "E2", "E4", "E3"],
        ),
    ]
}

/// A path as the oracle writes it: absolute, each segment four characters, padded with `_`
/// (§20.2.2). `C0` is `\C0__`; `\_SB.D1.V` is `\_SB_.D1__.V___`.
fn canonical(path: &str) -> String {
    let rest = path.strip_prefix('\\').unwrap_or(path);
    let mut out = String::from("\\");
    for (k, seg) in rest.split('.').enumerate() {
        if k > 0 {
            out.push('.');
        }
        out.push_str(seg);
        for _ in seg.len()..4 {
            out.push('_');
        }
    }
    out
}

// --- semantics.rs's cases --------------------------------------------------------------------
//
// The helpers `semantics.rs` calls through `super::` (`Interp`, `interp`, `load`, `eval`, `int`,
// `take_ran`), and a host whose answers its checks expect. A case's check is run once here only to
// learn the names it evaluates, in its order: those are the names the oracle then evaluates on
// both sides. Whether the check's assertions hold is `intuence-aml`'s test, not the oracle's.

/// A file-name word from a case's name: lower-case letters and digits, `-` for the rest.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(not(test))]
type Interp = Interpreter<CaseHost>;

#[cfg(not(test))]
std::thread_local! {
    /// The paths the running check has evaluated, in order.
    static EVALUATED: std::cell::RefCell<Vec<String>> = const {
        std::cell::RefCell::new(Vec::new())
    };
}

#[cfg(not(test))]
fn interp(width: IntegerWidth) -> Interp {
    let config = Config {
        limits: Limits::SERVICE,
    };
    match Interpreter::new(CaseHost::default(), config, width) {
        Ok(i) => i,
        Err(e) => panic!("the interpreter: {e:?}"),
    }
}

/// The case's block as the oracle writes it ([`Block::table`]), loaded.
#[cfg(not(test))]
fn load(i: &mut Interp, body: &[B]) -> intuence_aml::Result<u32> {
    let revision = match i.width() {
        IntegerWidth::Bits32 => 1,
        IntegerWidth::Bits64 => 2,
    };
    let table = encode::table(b"DSDT", revision, body);
    i.load(DefinitionBlock {
        signature: *b"DSDT",
        oem_id: *b"TSTOEM",
        oem_table_id: *b"AMLTEST ",
        aml: table.get(36..).unwrap_or_default(),
    })
}

/// `semantics.rs`'s name for evaluating an AML object: `intuence-aml` looks `path` up in its own
/// namespace and runs or reads what is there. Nothing is executed as text. The path is recorded.
#[cfg(not(test))]
fn eval(i: &mut Interp, path: &str) -> intuence_aml::Result<Option<Value>> {
    EVALUATED.with(|e| e.borrow_mut().push(canonical(path)));
    i.evaluate(path, &[])
}

#[cfg(not(test))]
fn int(i: &mut Interp, path: &str) -> u64 {
    match eval(i, path) {
        Ok(Some(Value::Integer(v))) => v,
        other => panic!("{path}: expected an integer, got {other:?}"),
    }
}

/// The opcodes a case ran, for `semantics.rs`'s coverage test, which is not run here.
#[cfg(not(test))]
fn take_ran() -> std::collections::BTreeSet<u16> {
    std::collections::BTreeSet::new()
}

/// The host `semantics.rs`'s checks read: regions as memory, a buffer-protocol answer, a clock,
/// and records of what reached it. Used only to run the checks; the comparison's host is
/// [`OracleHost`].
#[cfg(not(test))]
#[derive(Debug, Default)]
struct CaseHost {
    memory: std::collections::BTreeMap<(u8, u64), u8>,
    clock: u64,
    answer: Vec<u8>,
    notified: Vec<(Vec<[u8; 4]>, u64)>,
    fatals: Vec<(u8, u32, u64)>,
    debug: Vec<Vec<u8>>,
    breakpoints: u32,
    tables: Vec<(TableKey, u64, Vec<u8>)>,
}

#[cfg(not(test))]
impl Host for CaseHost {
    fn now_100ns(&mut self) -> u64 {
        self.clock = self.clock.saturating_add(10);
        self.clock
    }

    fn read(&mut self, access: &RegionAccess<'_>) -> std::result::Result<u64, HostError> {
        let mut v = 0u64;
        for k in (0..u64::from(access.width / 8)).rev() {
            let at = (access.space.0, access.address.wrapping_add(k));
            v = (v << 8) | u64::from(self.memory.get(&at).copied().unwrap_or(0));
        }
        Ok(v)
    }

    fn write(
        &mut self,
        access: &RegionAccess<'_>,
        value: u64,
    ) -> std::result::Result<(), HostError> {
        let bytes = usize::from(access.width / 8);
        for (k, b) in (0u64..).zip(value.to_le_bytes().into_iter().take(bytes)) {
            self.memory
                .insert((access.space.0, access.address.wrapping_add(k)), b);
        }
        Ok(())
    }

    fn bridge_bus(&mut self, _request: &BridgeBus) -> std::result::Result<u8, HostError> {
        Ok(0)
    }

    fn transfer(
        &mut self,
        _access: &BufferAccess<'_>,
        data: &mut [u8],
    ) -> std::result::Result<usize, HostError> {
        let n = self.answer.len().min(data.len());
        if let (Some(to), Some(from)) = (data.get_mut(..n), self.answer.get(..n)) {
            to.copy_from_slice(from);
        }
        Ok(n)
    }

    fn sleep_ms(&mut self, ms: u64) {
        self.clock = self.clock.saturating_add(ms.saturating_mul(10_000));
    }

    fn stall_us(&mut self, us: u8) {
        self.clock = self.clock.saturating_add(u64::from(us) * 10);
    }

    fn acquire_global_lock(&mut self, _timeout_ms: u16) -> std::result::Result<bool, HostError> {
        Ok(true)
    }

    fn release_global_lock(&mut self) -> std::result::Result<(), HostError> {
        Ok(())
    }

    fn notify(&mut self, node: &[[u8; 4]], value: u64) {
        self.notified.push((node.to_vec(), value));
    }

    fn fatal(&mut self, kind: u8, code: u32, arg: u64) {
        self.fatals.push((kind, code, arg));
    }

    fn debug(&mut self, text: &[u8]) {
        self.debug.push(text.to_vec());
    }

    fn breakpoint(&mut self) {
        self.breakpoints = self.breakpoints.saturating_add(1);
    }

    fn report(&mut self, _report: &Report<'_>) {}

    fn table(
        &mut self,
        key: &TableKey,
        out: &mut dyn FnMut(u64, &[u8]),
    ) -> std::result::Result<bool, HostError> {
        // An ID of all NUL matches any table; any other is compared byte for byte (`Host::table`).
        let matches = |want: &[u8], have: &[u8]| want.iter().all(|&b| b == 0) || want == have;
        let found = self.tables.iter().find(|(k, _, _)| {
            k.signature == key.signature
                && matches(&key.oem_id, &k.oem_id)
                && matches(&key.oem_table_id, &k.oem_table_id)
        });
        Ok(found.is_some_and(|(_, address, bytes)| {
            out(*address, bytes);
            true
        }))
    }
}

/// `semantics.rs`'s cases as blocks, each with the names its check evaluated, and the slugs of the
/// cases whose checks did not pass under the [`CaseHost`] (their names then stop where the check
/// stopped).
#[cfg(not(test))]
fn semantics_blocks() -> (Vec<Block>, Vec<String>) {
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut blocks = Vec::new();
    let mut failed = Vec::new();
    for case in semantics::corpus() {
        EVALUATED.with(|e| e.borrow_mut().clear());
        let passed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut i = interp(case.width);
            let loaded = load(&mut i, &case.body).is_ok();
            if loaded {
                (case.check)(&mut i);
            }
            loaded
        }));
        let slug = slug(case.name);
        if !matches!(passed, Ok(true)) {
            failed.push(slug.clone());
        }
        let names = EVALUATED.with(|e| std::mem::take(&mut *e.borrow_mut()));
        blocks.push(Block {
            slug,
            width: case.width,
            body: case.body,
            names,
        });
    }
    std::panic::set_hook(quiet);
    (blocks, failed)
}

// --- The system's side ---------------------------------------------------------------------------

/// Why a load or an evaluation is left out of the comparison: what the host refused during it, for
/// the first two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touch {
    /// A region access, a buffer-protocol transaction or a bridge's bus number.
    Region,
    /// A table `LoadTable` or `DataTableRegion` asked for.
    Table,
    /// A `BreakPoint`. ACPI 6.6 §19.6.9 makes it enter the AML debugger, and a Noop in an
    /// interpreter that is not one. `acpiexec` is a debugger: it stops there and refuses the rest
    /// of its batch (the second control run). So an evaluation that reaches one is the debugger's,
    /// not compared, and `write` keeps its name out of what `acpiexec` is given (the ruling Q-D).
    Breakpoint,
    /// An evaluation [`TIMER`] names, which reads the clock through `Timer`. The system's clock is
    /// this host's count and `acpiexec`'s the time of day, so such a result can never be pinned
    /// (the review of 2026-11-30, finding 3, and its ruling). It is still given to `acpiexec`, so
    /// that both run the same sequence; it is only not compared.
    Clock,
    /// An evaluation [`TOO_LONG`] names: `acpiexec` made it, and its debugger cannot show the object.
    /// Only `acpiexec`'s side gives this one.
    Size,
}

impl Touch {
    const fn word(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Table => "table",
            Self::Breakpoint => "breakpoint",
            Self::Clock => "clock",
            Self::Size => "size",
        }
    }

    /// Every kind the system's results hold, for reading [`Touch::word`] back.
    const ALL: [Self; 4] = [Self::Region, Self::Table, Self::Breakpoint, Self::Clock];

    fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.word() == word)
    }
}

/// the system's host for the comparison: it refuses every region access and every table request, as
/// the kernel's boot proof's host does (Q4), and counts each, and each `BreakPoint`. It grants
/// the Global Lock, as that host does. Its clock is a count, 1 µs a reading, so that the same
/// block gives the same results.
#[derive(Debug, Default)]
struct OracleHost {
    clock: u64,
    regions: u64,
    tables: u64,
    breakpoints: u64,
    /// Methods entered ([`qemu`] asks whether one was).
    entered: u64,
}

impl OracleHost {
    const fn counts(&self) -> (u64, u64, u64) {
        (self.regions, self.tables, self.breakpoints)
    }

    /// What it refused, or met, since [`OracleHost::counts`] gave `before`. A `BreakPoint` ranks
    /// first: whatever else the evaluation touched, `acpiexec` must not be given its name, as it
    /// would stop there (the review of 2026-11-30, finding 4).
    const fn touched_since(&self, before: (u64, u64, u64)) -> Option<Touch> {
        if self.breakpoints > before.2 {
            Some(Touch::Breakpoint)
        } else if self.regions > before.0 {
            Some(Touch::Region)
        } else if self.tables > before.1 {
            Some(Touch::Table)
        } else {
            None
        }
    }
}

impl Host for OracleHost {
    fn now_100ns(&mut self) -> u64 {
        self.clock = self.clock.saturating_add(10);
        self.clock
    }

    fn read(&mut self, _access: &RegionAccess<'_>) -> std::result::Result<u64, HostError> {
        self.regions = self.regions.saturating_add(1);
        Err(HostError::Refused)
    }

    fn write(
        &mut self,
        _access: &RegionAccess<'_>,
        _value: u64,
    ) -> std::result::Result<(), HostError> {
        self.regions = self.regions.saturating_add(1);
        Err(HostError::Refused)
    }

    fn bridge_bus(&mut self, _request: &BridgeBus) -> std::result::Result<u8, HostError> {
        self.regions = self.regions.saturating_add(1);
        Err(HostError::Refused)
    }

    fn transfer(
        &mut self,
        _access: &BufferAccess<'_>,
        _data: &mut [u8],
    ) -> std::result::Result<usize, HostError> {
        self.regions = self.regions.saturating_add(1);
        Err(HostError::Refused)
    }

    fn sleep_ms(&mut self, ms: u64) {
        self.clock = self.clock.saturating_add(ms.saturating_mul(10_000));
    }

    fn stall_us(&mut self, us: u8) {
        self.clock = self.clock.saturating_add(u64::from(us) * 10);
    }

    fn acquire_global_lock(&mut self, _timeout_ms: u16) -> std::result::Result<bool, HostError> {
        Ok(true)
    }

    fn release_global_lock(&mut self) -> std::result::Result<(), HostError> {
        Ok(())
    }

    fn notify(&mut self, _node: &[[u8; 4]], _value: u64) {}

    fn fatal(&mut self, _kind: u8, _code: u32, _arg: u64) {}

    fn debug(&mut self, _text: &[u8]) {}

    fn breakpoint(&mut self) {
        self.breakpoints = self.breakpoints.saturating_add(1);
    }

    fn report(&mut self, _report: &Report<'_>) {}

    fn tracing(&self) -> bool {
        true
    }

    fn trace(&mut self, event: &Trace<'_>) {
        if matches!(event, Trace::Enter(_)) {
            self.entered = self.entered.saturating_add(1);
        }
    }

    fn table(
        &mut self,
        _key: &TableKey,
        _out: &mut dyn FnMut(u64, &[u8]),
    ) -> std::result::Result<bool, HostError> {
        self.tables = self.tables.saturating_add(1);
        Err(HostError::Refused)
    }
}

/// A block's load, as compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    Loaded,
    Failed,
    LeftOut(Touch),
}

/// One evaluation, as compared.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Eval {
    /// It returned this value, in the oracle's text ([`render_value`]).
    Value(String),
    /// It returned nothing.
    Nothing,
    /// It failed, whatever the kind.
    Failed,
    /// The host refused something during it, so it is not compared.
    LeftOut(Touch),
}

/// One interpreter's results on one block.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Results {
    /// The block's integer width in bits.
    width: u32,
    load: Load,
    /// Each name the block made, by path, with its object type (Table 19.36), sorted by path.
    names: Vec<(String, u64)>,
    /// Each listed name's evaluation, in the list's order.
    evals: Vec<(String, Eval)>,
}

impl Results {
    /// The oracle's text for these results: one line for the width, one for the load, one for each
    /// name and one for each evaluation.
    fn render(&self) -> String {
        let mut out = format!("width {}\n", self.width);
        let _ = match self.load {
            Load::Loaded => writeln!(out, "load loaded"),
            Load::Failed => writeln!(out, "load failed"),
            Load::LeftOut(t) => writeln!(out, "load left-out {}", t.word()),
        };
        for (path, kind) in &self.names {
            let _ = writeln!(out, "name {path} {kind}");
        }
        for (path, eval) in &self.evals {
            let _ = match eval {
                Eval::Value(v) => writeln!(out, "eval {path} {v}"),
                Eval::Nothing => writeln!(out, "eval {path} nothing"),
                Eval::Failed => writeln!(out, "eval {path} failed"),
                Eval::LeftOut(t) => writeln!(out, "eval {path} left-out {}", t.word()),
            };
        }
        out
    }

    /// How many evaluations were left out: as they touched a region, as they asked for a table,
    /// as they reached a `BreakPoint`, and as they read the clock.
    fn left_out(&self) -> (usize, usize, usize, usize) {
        let count = |t: Touch| {
            self.evals
                .iter()
                .filter(|(_, e)| *e == Eval::LeftOut(t))
                .count()
        };
        (
            count(Touch::Region),
            count(Touch::Table),
            count(Touch::Breakpoint),
            count(Touch::Clock),
        )
    }

    /// The names to give `acpiexec`: each evaluated name but those that reached a `BreakPoint`,
    /// at which it would stop.
    fn acpiexec_names(&self) -> Vec<&str> {
        self.evals
            .iter()
            .filter(|(_, e)| *e != Eval::LeftOut(Touch::Breakpoint))
            .map(|(p, _)| p.as_str())
            .collect()
    }
}

/// The fields of a definition block's header the interpreter is given, with its length checked
/// against the bytes.
struct Header<'a> {
    signature: [u8; 4],
    revision: u8,
    oem_id: [u8; 6],
    oem_table_id: [u8; 8],
    aml: &'a [u8],
}

fn header(table: &[u8]) -> std::result::Result<Header<'_>, String> {
    let field = |from: usize, to: usize| {
        table
            .get(from..to)
            .ok_or_else(|| format!("a table of {} bytes has no whole header", table.len()))
    };
    let length = u32::from_le_bytes(field(4, 8)?.try_into().map_err(|_| "length")?);
    if usize::try_from(length).ok() != Some(table.len()) {
        return Err(format!(
            "the header gives a length of {length} bytes, and the table has {}",
            table.len()
        ));
    }
    Ok(Header {
        signature: field(0, 4)?.try_into().map_err(|_| "signature")?,
        revision: *field(8, 9)?.first().ok_or("revision")?,
        oem_id: field(10, 16)?.try_into().map_err(|_| "OEM ID")?,
        oem_table_id: field(16, 24)?.try_into().map_err(|_| "OEM table ID")?,
        aml: field(36, table.len())?,
    })
}

/// A path from the root as the oracle writes it: `\` and the segments joined with `.`.
fn path_text(segs: &[[u8; 4]]) -> String {
    let mut out = String::from("\\");
    for (k, seg) in segs.iter().enumerate() {
        if k > 0 {
            out.push('.');
        }
        out.extend(seg.iter().map(|&b| char::from(b)));
    }
    out
}

/// A value in the oracle's text: `int 0x…` at the block's width, `str "…"` with every byte
/// outside printable ASCII (and `"` and `\`) as `\xNN`, `buf [01 02]`, `pkg [a, b]`, `ref \PATH`
/// and `uninit` for an empty package element.
fn render_value(i: &Interpreter<OracleHost>, v: &Value, out: &mut String) {
    match v {
        Value::Uninitialized => out.push_str("uninit"),
        Value::Integer(n) => {
            let _ = write!(out, "int 0x{:x}", n & i.width().mask());
        }
        Value::String(s) => push_string(out, s),
        Value::Buffer(b) => push_buffer(out, b),
        Value::Package(items) => {
            out.push_str("pkg [");
            for (k, item) in items.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                render_value(i, item, out);
            }
            out.push(']');
        }
        Value::Reference(node) => {
            out.push_str("ref ");
            match i.path_of(*node) {
                Ok(segs) => out.push_str(&path_text(&segs)),
                Err(_) => out.push('?'),
            }
        }
    }
}

/// A String in the oracle's text: `str "…"`, with every byte outside printable ASCII, and `"`
/// and `\`, as `\xNN`.
fn push_string(out: &mut String, s: &[u8]) {
    out.push_str("str \"");
    for &b in s {
        if (0x20..0x7F).contains(&b) && b != b'"' && b != b'\\' {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "\\x{b:02x}");
        }
    }
    out.push('"');
}

/// A Buffer in the oracle's text: `buf [01 02]`.
fn push_buffer(out: &mut String, b: &[u8]) {
    out.push_str("buf [");
    for (k, byte) in b.iter().enumerate() {
        if k > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{byte:02x}");
    }
    out.push(']');
}

/// Each name a definition block made (not the predefined ones), with its object type, sorted by
/// path.
fn namespace(i: &Interpreter<OracleHost>) -> std::result::Result<Vec<(String, u64)>, String> {
    let root = i.root();
    let mut out = Vec::new();
    let mut stack: Vec<Node> = vec![root];
    while let Some(node) = stack.pop() {
        let mut child = i.first_child(node);
        while let Some(c) = child {
            stack.push(c);
            child = i.next_sibling(c);
        }
        if node != root && i.is_loaded(node).map_err(|e| format!("a node: {e:?}"))? {
            let path = path_text(&i.path_of(node).map_err(|e| format!("a path: {e:?}"))?);
            let kind = i
                .object_type(node)
                .map_err(|e| format!("{path}'s type: {e:?}"))?;
            out.push((path, kind));
        }
    }
    out.sort();
    Ok(out)
}

/// A fresh interpreter at the first table's integer width, with `tables` loaded in order: a DSDT
/// alone, or with its SSDTs (§5.2.11). The first table that does not load, or whose load touches
/// the host, ends the loading.
fn loaded(tables: &[&[u8]]) -> std::result::Result<(Interpreter<OracleHost>, Load), String> {
    let first = header(tables.first().ok_or("no table")?)?;
    let config = Config {
        limits: Limits::SERVICE,
    };
    let width = IntegerWidth::from_dsdt_revision(first.revision);
    let mut i = Interpreter::new(OracleHost::default(), config, width)
        .map_err(|e| format!("the interpreter: {e:?}"))?;
    let mut load = Load::Loaded;
    for table in tables {
        let h = header(table)?;
        let before = i.host().counts();
        let loaded = i.load(DefinitionBlock {
            signature: h.signature,
            oem_id: h.oem_id,
            oem_table_id: h.oem_table_id,
            aml: h.aml,
        });
        load = match (i.host().touched_since(before), loaded) {
            (Some(t), _) => Load::LeftOut(t),
            (None, Ok(_)) => Load::Loaded,
            (None, Err(_)) => Load::Failed,
        };
        if load != Load::Loaded {
            break;
        }
    }
    Ok((i, load))
}

/// the system's results on the block `tables` make: a fresh interpreter, its load ([`loaded`]), its
/// namespace, then each of `names` evaluated with no arguments, in order.
fn run_intuence(tables: &[&[u8]], names: &[String]) -> std::result::Result<Results, String> {
    let (mut i, load) = loaded(tables)?;
    let names_made = namespace(&i)?;
    let mut evals = Vec::new();
    for path in names {
        let before = i.host().counts();
        let result = i.evaluate(path, &[]);
        let eval = match (i.host().touched_since(before), result) {
            (Some(t), _) => Eval::LeftOut(t),
            (None, Ok(Some(v))) => {
                let mut text = String::new();
                render_value(&i, &v, &mut text);
                Eval::Value(text)
            }
            (None, Ok(None)) => Eval::Nothing,
            (None, Err(_)) => Eval::Failed,
        };
        evals.push((path.clone(), eval));
    }
    Ok(Results {
        width: i.width().bits(),
        load,
        names: names_made,
        evals,
    })
}

// --- The command -----------------------------------------------------------------------------

/// The evaluations that read the clock through `Timer`, by block slug and path: left out and
/// counted, as "it read the clock (Timer)" (the ruling of 2026-11-30 on the review's finding 3).
/// the system's interpreter reads its host's clock for its time limit on every load and evaluation,
/// so the host cannot tell a `Timer` apart, and the list names them instead.
///
/// It fails closed: a result that depends on `Timer` and is not listed differs from run to run,
/// and fails the job. A listed name its block's namespace does not hold, or a listed block the
/// oracle does not write, fails `write`, so the list cannot go stale.
const TIMER: &[(&str, &str)] = &[("what-reaches-the-host", "\\H9__")];

/// Leave out `results`' evaluations that `list` names for block `slug`, as [`Touch::Clock`].
/// Refuses a listed name the block's namespace does not hold. Returns how many of `list`'s
/// entries are this block's.
fn mark_timer(
    slug: &str,
    results: &mut Results,
    list: &[(&str, &str)],
) -> std::result::Result<usize, String> {
    let mut mine = 0;
    for (block, path) in list.iter().filter(|(b, _)| *b == slug) {
        if !results.names.iter().any(|(n, _)| n == path) {
            return Err(format!(
                "the Timer list names {path} in {block}, and the block has no such name"
            ));
        }
        mine += 1;
        for (p, e) in &mut results.evals {
            if p == path && !matches!(e, Eval::LeftOut(_)) {
                *e = Eval::LeftOut(Touch::Clock);
            }
        }
    }
    Ok(mine)
}

/// The longest batch of commands given to one run of `acpiexec`. It refused one of 4,009 characters
/// as longer than its maximum of 1,023 (run 47008753271).
const BATCH: usize = 1000;

/// How long the batch is that has `acpiexec` list the namespace and evaluate `names`, as CI's step
/// writes it: `namespace;evaluate NAME;evaluate NAME…`.
fn batch_len<S: AsRef<str>>(names: &[S]) -> usize {
    let evaluate = |n: &S| ";evaluate ".len() + n.as_ref().len();
    "namespace".len() + names.iter().map(evaluate).sum::<usize>()
}

/// The text of a block's `.names` file: what each run of `acpiexec` evaluates, one name a line, and
/// an empty line between two runs. No line at all when there is one run and no name in it (the
/// review of 2026-11-30, finding 8).
fn names_text(runs: &[Vec<&str>]) -> String {
    let run = |names: &Vec<&str>| names.iter().map(|n| format!("{n}\n")).collect::<String>();
    runs.iter().map(run).collect::<Vec<_>>().join("\n")
}

/// The runs a `.names` file gives: the inverse of [`names_text`].
fn names_read(text: &str) -> Vec<Vec<String>> {
    text.split("\n\n")
        .map(|run| run.lines().map(str::to_string).collect())
        .collect()
}

/// One block's files in `dir`: its first table as `stem.aml`, any further ones as `stem.ssdt1` and
/// on, in load order, the names for each of `acpiexec`'s runs as `stem.names`, and the system's results
/// as `stem.origin`. Refuses a run whose batch `acpiexec` would: it is never cut short.
fn put(dir: &Path, stem: &str, tables: &[&[u8]], runs: &[Vec<&str>], results: &Results) -> Result {
    if let Some(long) = runs.iter().map(|r| batch_len(r)).find(|l| *l > BATCH) {
        return Err(format!(
            "{stem}: a batch of {long} characters for acpiexec, which is given {BATCH} at most"
        ));
    }
    let mut files = vec![
        (format!("{stem}.names"), names_text(runs).into_bytes()),
        (format!("{stem}.origin"), results.render().into_bytes()),
    ];
    for (k, table) in tables.iter().enumerate() {
        let file = if k == 0 {
            format!("{stem}.aml")
        } else {
            format!("{stem}.ssdt{k}")
        };
        files.push((file, table.to_vec()));
    }
    for (file, bytes) in files {
        let path = dir.join(file);
        fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// `write <dir>`: each block as `NN-slug.aml`, its names as `NN-slug.names` (one path a line),
/// and the system's results as `NN-slug.origin`, into `dir`, which must be new or empty so that no
/// stale block is run beside them.
fn write(dir: &Path) -> Result {
    if dir.exists() {
        let mut entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if entries.next().is_some() {
            return Err(format!(
                "{} is not empty: the oracle writes its blocks into a new or empty directory",
                dir.display()
            ));
        }
    }
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (blocks, note) = all_blocks();
    let (mut evals, mut regions, mut tables, mut breakpoints, mut clocks) = (0, 0, 0, 0, 0);
    let mut timed = 0;
    for (k, block) in blocks.iter().enumerate() {
        let stem = format!("{:02}-{}", k + 1, block.slug);
        let table = block.table();
        let mut results =
            run_intuence(&[&table], &block.names).map_err(|e| format!("{stem}: {e}"))?;
        timed +=
            mark_timer(&block.slug, &mut results, TIMER).map_err(|e| format!("{stem}: {e}"))?;
        put(dir, &stem, &[&table], &[results.acpiexec_names()], &results)?;
        let (r, t, b, c) = results.left_out();
        evals += results.evals.len();
        regions += r;
        tables += t;
        breakpoints += b;
        clocks += c;
    }
    if timed != TIMER.len() {
        return Err(format!(
            "the Timer list has {} entries, and only {timed} name a block the oracle writes",
            TIMER.len()
        ));
    }
    println!(
        "xtask: aml-oracle: {} blocks written to {} ({note}), with intuence-aml's results: {evals} \
         evaluations, of which {regions} are left out as they touched a region, {tables} as they \
         asked for a table, {breakpoints} as they reached a BreakPoint and {clocks} as they read \
         the clock (Timer)",
        blocks.len(),
        dir.display()
    );
    Ok(())
}

// --- The system's results, read back ------------------------------------------------------------

/// the system's results from the text [`Results::render`] wrote. The inverse of that function, for
/// the files `write` left beside the blocks.
fn parse_intuence(text: &str) -> std::result::Result<Results, String> {
    let mut lines = text.lines();
    let width = lines
        .next()
        .and_then(|l| l.strip_prefix("width "))
        .and_then(|w| w.parse::<u32>().ok())
        .filter(|w| *w == 32 || *w == 64)
        .ok_or("its first line does not give a width of 32 or 64")?;
    let second = lines.next();
    let load = match second {
        Some("load loaded") => Load::Loaded,
        Some("load failed") => Load::Failed,
        other => other
            .and_then(|l| l.strip_prefix("load left-out "))
            .and_then(Touch::from_word)
            .map(Load::LeftOut)
            .ok_or_else(|| format!("its second line is not a load: {second:?}"))?,
    };
    let (mut names, mut evals) = (Vec::new(), Vec::new());
    for line in lines {
        if let Some(rest) = line.strip_prefix("name ") {
            let (path, kind) = rest
                .split_once(' ')
                .ok_or_else(|| format!("a name line without a type: {line}"))?;
            let kind = kind
                .parse::<u64>()
                .map_err(|_| format!("a name line whose type is not a number: {line}"))?;
            names.push((path.to_string(), kind));
        } else if let Some(rest) = line.strip_prefix("eval ") {
            let (path, what) = rest
                .split_once(' ')
                .ok_or_else(|| format!("an eval line without a result: {line}"))?;
            let eval = match what {
                "nothing" => Eval::Nothing,
                "failed" => Eval::Failed,
                value => match value.strip_prefix("left-out ").map(Touch::from_word) {
                    Some(Some(t)) => Eval::LeftOut(t),
                    Some(None) => {
                        return Err(format!("an eval line left out for no known reason: {line}"));
                    }
                    None => Eval::Value(value.to_string()),
                },
            };
            evals.push((path.to_string(), eval));
        } else {
            return Err(format!(
                "a line that is neither a name nor an evaluation: {line}"
            ));
        }
    }
    Ok(Results {
        width,
        load,
        names,
        evals,
    })
}

// --- acpiexec's side -------------------------------------------------------------------------
//
// What `acpiexec` prints was read from the job's log of the control run (run 46317517473 on
// `ci-control/t162`, 2026-11-29), as the coordinating session's ruling Q5 allows. No source of
// ACPICA was read. The parser takes these lines, and refuses any other form of the ones it needs,
// so that a change in what `acpiexec` prints fails the job instead of passing it:
//
// - the load: `ACPI: N ACPI AML tables successfully acquired and loaded`, with N at least 1;
// - the namespace, after `ACPI Namespace (from Namespace Root):` and up to `Namespace node
//   count:`, one line a node: its depth, its name segment, a type name, an address, an owner id,
//   and what follows. ACPICA's own predefined objects carry owner 000, and they are not the
//   block's;
// - each evaluation: `Evaluating PATH`, then either `Evaluation of PATH returned object …` and
//   the object's dump, `Evaluation of PATH failed with status …`, or `No object was returned
//   from evaluation of PATH`. Lines between them (ACPICA's error reports) are not read, but for
//   the two it prints before a failure with status `AE_BUFFER_OVERFLOW` when its debugger cannot
//   show the object (see [`TOO_LONG`] and [`DEBUGGER_BUFFER`]).

/// A type as `acpiexec`'s namespace shows it: Table 19.36's code, an alias, or the type's name
/// where the parser has no code for it, so that it is shown in a disagreement and never guessed.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Code(u64),
    /// An alias. ObjectType gives its base object's type (§19.6.97). The system's public interface
    /// reports the alias node itself, by design (its `lookup` stops at it, and `object_type` gives
    /// that node's own object's type), so an alias is compared by its presence here. Its target
    /// and type are compared through evaluations of the alias and of `ObjectType` of it (the
    /// oracle's own `namespace` block's `AL0` and `OT0`; finding F3).
    Alias,
    Shown(String),
}

impl Kind {
    fn text(&self) -> String {
        match self {
            Self::Code(c) => format!("type {c}"),
            Self::Alias => "an alias".to_string(),
            Self::Shown(s) => format!("acpiexec's type {s}"),
        }
    }
}

/// Table 19.36's code for each type name the control runs' namespaces showed, but `Alias`.
///
/// Two are the oracle's mapping, each shown by an evaluation both interpreters agree on (the
/// second control run, run 46333130433):
/// - `BankField` and `IndexField` are field units, 5, the table's only field type: `ObjectType`
///   of a bank field gives 5 on both sides (`regions-and-fields`'s `FT`);
/// - `Processor` is 12, which ACPI 6.6's table marks reserved: `ObjectType` of a Processor gives
///   12 on both sides (`sizes-and-types`'s `YB`).
fn type_code(name: &str) -> Option<u64> {
    Some(match name {
        "Integer" => 1,
        "String" => 2,
        "Buffer" => 3,
        "Package" => 4,
        "RegionField" | "BankField" | "IndexField" => 5,
        "Device" => 6,
        "Event" => 7,
        "Method" => 8,
        "Mutex" => 9,
        "Region" => 10,
        "Power" => 11,
        "Processor" => 12,
        "Thermal" => 13,
        "BufferField" => 14,
        _ => return None,
    })
}

/// `acpiexec`'s results on one block.
#[derive(Debug, PartialEq, Eq)]
struct Acpiexec {
    /// [`Load::Loaded`] or [`Load::Failed`].
    load: Load,
    /// Each name the block made (owner other than 000), by path.
    names: BTreeMap<String, Kind>,
    /// Each Package's number of elements, by path, where the namespace gives one.
    elements: BTreeMap<String, usize>,
    /// Each listed name's evaluation, in the list's order, in the oracle's text.
    evals: Vec<(String, Eval)>,
}

/// One node line of `acpiexec`'s namespace: its depth, name segment, type name, address and
/// owner id. The address is how `acpiexec` names the node a reference inside a Package refers to.
/// A Package's line also gives how many elements it has, in hexadecimal: `Elements 80`.
struct NodeLine<'a> {
    depth: usize,
    seg: &'a str,
    kind: &'a str,
    address: &'a str,
    owner: &'a str,
    elements: Option<usize>,
}

fn node_line(line: &str) -> Option<NodeLine<'_>> {
    let mut words = line.split_whitespace();
    let depth = words.next()?.parse().ok()?;
    let seg = words.next().filter(|s| s.len() == 4)?;
    let kind = words.next()?;
    let address = words.next().filter(|a| a.starts_with("0x"))?;
    let owner = words
        .next()
        .filter(|o| o.len() == 3 && o.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let elements = (kind == "Package" && words.next() == Some("Elements"))
        .then(|| words.next())
        .flatten()
        .and_then(|n| usize::from_str_radix(n, 16).ok());
    Some(NodeLine {
        depth,
        seg,
        kind,
        address,
        owner,
        elements,
    })
}

/// What CI's step writes between the outputs of two runs of `acpiexec` on one block.
const NEXT_RUN: &str = "\n=== acpiexec again\n";

/// `acpiexec`'s output on a block, `runs` of it with the names each evaluated. Each run loads the
/// block anew, so each must show the same namespace.
fn parse_runs(text: &str, runs: &[Vec<String>]) -> std::result::Result<Acpiexec, String> {
    let outputs: Vec<&str> = text.split(NEXT_RUN).collect();
    if outputs.len() != runs.len() {
        return Err(format!(
            "it holds {} runs of acpiexec, and the names are for {}",
            outputs.len(),
            runs.len()
        ));
    }
    let mut all: Option<Acpiexec> = None;
    for (k, (output, names)) in outputs.iter().zip(runs).enumerate() {
        let one = parse_acpiexec(output, names)
            .map_err(|e| format!("run {} of {}: {e}", k + 1, runs.len()))?;
        match &mut all {
            None => all = Some(one),
            Some(a) if a.names == one.names && a.elements == one.elements => {
                a.evals.extend(one.evals);
            }
            Some(_) => return Err(format!("run {} shows another namespace", k + 1)),
        }
    }
    all.ok_or_else(|| "no run of acpiexec".to_string())
}

/// How `acpiexec` reports an object that is longer than its debugger's buffer, as run 47013363543
/// showed it: `(size 0x4000 needed 0x4418)`. The line just before it names the object:
/// `ACPI Error: AE_BUFFER_OVERFLOW, while executing PATH from AML Debugger …`.
const DEBUGGER_BUFFER: &str =
    "ACPI Error: Possible buffer overflow within AML Debugger buffer (size ";

/// `acpiexec`'s output on a block, one run of it given `names` to evaluate.
fn parse_acpiexec(text: &str, names: &[String]) -> std::result::Result<Acpiexec, String> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
    let loaded = lines.iter().any(|l| {
        l.strip_prefix("ACPI: ")
            .and_then(|r| r.strip_suffix(" ACPI AML tables successfully acquired and loaded"))
            .and_then(|n| n.trim().parse::<u32>().ok())
            .is_some_and(|n| n >= 1)
    });
    let start = lines
        .iter()
        .position(|l| l.trim() == "ACPI Namespace (from Namespace Root):")
        .ok_or("no namespace listing")?;
    if !loaded {
        // No failed load appears in the control runs' logs, so a missing load line is refused,
        // not read as a failure (the review of 2026-11-30, finding 6).
        return Err("no line saying the table loaded".to_string());
    }
    let end = lines[start..]
        .iter()
        .position(|l| l.trim_start().starts_with("Namespace node count:"))
        .map(|k| start + k)
        .ok_or("the namespace listing has no end")?;
    let count = lines[end]
        .trim_start()
        .strip_prefix("Namespace node count:")
        .and_then(|n| n.trim().parse::<usize>().ok())
        .ok_or_else(|| {
            format!(
                "a node count in a form the parser does not know: {}",
                lines[end]
            )
        })?;
    let mut stack: Vec<&str> = Vec::new();
    let mut nodes = Vec::new();
    for line in &lines[start + 1..end] {
        if line.trim().is_empty() {
            continue;
        }
        let n = node_line(line).ok_or_else(|| {
            format!("a namespace line in a form the parser does not know: {line}")
        })?;
        if n.depth > stack.len() {
            return Err(format!("a namespace line deeper than its parent: {line}"));
        }
        stack.truncate(n.depth);
        stack.push(n.seg);
        nodes.push((format!("\\{}", stack.join(".")), n));
    }
    if nodes.len() != count {
        return Err(format!(
            "the namespace listing has {} nodes and says it has {count}",
            nodes.len()
        ));
    }
    let mut made = BTreeMap::new();
    let mut elements = BTreeMap::new();
    for (path, n) in &nodes {
        if n.owner == "000" {
            continue;
        }
        if let Some(count) = n.elements {
            elements.insert(path.clone(), count);
        }
        let kind = match n.kind {
            "Alias" => Kind::Alias,
            k => type_code(k).map_or_else(|| Kind::Shown(k.to_string()), Kind::Code),
        };
        made.insert(path.clone(), kind);
    }
    // Every listed node, ACPICA's own among them, by its address, for references in dumps.
    let paths: BTreeMap<&str, &str> = nodes
        .iter()
        .map(|(path, n)| (n.address, path.as_str()))
        .collect();
    let mut evals = Vec::new();
    let mut at = end;
    for path in names {
        let heading = format!("Evaluating {path}");
        let from = lines[at..]
            .iter()
            .position(|l| l.trim() == heading)
            .map(|k| at + k)
            .ok_or_else(|| format!("no evaluation of {path}"))?;
        at = from + 1;
        let returned = format!("Evaluation of {path} returned object ");
        let failed = format!("Evaluation of {path} failed with status ");
        let nothing = format!("No object was returned from evaluation of {path}");
        let overflow =
            format!("ACPI Error: AE_BUFFER_OVERFLOW, while executing {path} from AML Debugger ");
        let mut named = false;
        let mut too_long = false;
        let eval = loop {
            let line = lines
                .get(at)
                .ok_or_else(|| format!("the evaluation of {path} has no result"))?
                .trim();
            at += 1;
            if line.starts_with(&returned) {
                break Eval::Value(dump(&lines, &mut at, 2, &paths)?);
            } else if line.starts_with(&overflow) {
                named = true;
            } else if line.starts_with(DEBUGGER_BUFFER) {
                too_long = named;
            } else if let Some(status) = line.strip_prefix(&failed) {
                break if too_long && status == "AE_BUFFER_OVERFLOW" {
                    Eval::LeftOut(Touch::Size)
                } else {
                    Eval::Failed
                };
            } else if line == nothing {
                break Eval::Nothing;
            } else if line.starts_with("Evaluating ") {
                return Err(format!("the evaluation of {path} has no result"));
            }
        };
        evals.push((path.clone(), eval));
    }
    Ok(Acpiexec {
        load: Load::Loaded,
        names: made,
        elements,
        evals,
    })
}

/// The object dump at `lines[*at]`, indented by `indent` spaces, in the oracle's text.
///
/// An Integer is given whole. The system's side gives it at the block's width (Q3), so one of
/// `acpiexec`'s wider than that width differs, and is never masked into agreeing.
fn dump(
    lines: &[&str],
    at: &mut usize,
    indent: usize,
    paths: &BTreeMap<&str, &str>,
) -> std::result::Result<String, String> {
    let pad = " ".repeat(indent);
    let line = lines
        .get(*at)
        .ok_or("the output ends inside an object's dump")?;
    let body = line
        .strip_prefix(&pad)
        .filter(|b| b.starts_with('['))
        .ok_or_else(|| format!("not an object's dump at {indent} spaces: {line}"))?;
    *at += 1;
    let bad = || format!("a dump in a form the parser does not know: {line}");
    if let Some(v) = body.strip_prefix("[Integer] = ") {
        let n = u64::from_str_radix(v.trim(), 16).map_err(|_| bad())?;
        return Ok(format!("int 0x{n:x}"));
    }
    if let Some(v) = body.strip_prefix("[String] Length ") {
        let (len, text) = v.split_once(" = ").ok_or_else(bad)?;
        let len = usize::from_str_radix(len.trim(), 16).map_err(|_| bad())?;
        let text = text
            .strip_prefix('"')
            .and_then(|t| t.strip_suffix('"'))
            .ok_or_else(bad)?;
        if text.len() != len {
            return Err(format!(
                "a String shown with length {len} and {} bytes of text: {line}",
                text.len()
            ));
        }
        let mut out = String::new();
        push_string(&mut out, text.as_bytes());
        return Ok(out);
    }
    if let Some(v) = body.strip_prefix("[Buffer] Length ") {
        let (len, first) = v.split_once(" =").ok_or_else(bad)?;
        let len = usize::from_str_radix(len.trim(), 16).map_err(|_| bad())?;
        let mut bytes = Vec::new();
        let mut row = first.trim().to_string();
        loop {
            if !row.is_empty() {
                let (offset, rest) = row.split_once(':').ok_or_else(bad)?;
                let offset = usize::from_str_radix(offset.trim(), 16).map_err(|_| bad())?;
                if offset != bytes.len() {
                    return Err(format!(
                        "a Buffer row at offset {offset:#x} after {} bytes: {line}",
                        bytes.len()
                    ));
                }
                let hex = rest.split("//").next().unwrap_or("");
                for t in hex.split_whitespace() {
                    if t.len() != 2 {
                        return Err(bad());
                    }
                    bytes.push(u8::from_str_radix(t, 16).map_err(|_| bad())?);
                }
            }
            if bytes.len() >= len {
                break;
            }
            row = lines
                .get(*at)
                .ok_or("the output ends inside a Buffer")?
                .trim()
                .to_string();
            *at += 1;
        }
        if bytes.len() != len {
            return Err(format!(
                "a Buffer shown with length {len} and {} bytes: {line}",
                bytes.len()
            ));
        }
        let mut out = String::new();
        push_buffer(&mut out, &bytes);
        return Ok(out);
    }
    if let Some(v) = body.strip_prefix("[Package] Contains ") {
        let count = v.strip_suffix(" Elements:").ok_or_else(bad)?.trim();
        let inner = " ".repeat(indent + 2);
        let mut items = Vec::new();
        while lines
            .get(*at)
            .is_some_and(|l| l.strip_prefix(&inner).is_some_and(|b| b.starts_with('[')))
        {
            items.push(dump(lines, at, indent + 2, paths)?);
        }
        let n = items.len();
        if count.parse::<usize>().ok() != Some(n)
            && usize::from_str_radix(count, 16).ok() != Some(n)
        {
            return Err(format!(
                "a Package shown with {count} elements and {n} dumped: {line}"
            ));
        }
        return Ok(format!("pkg [{}]", items.join(", ")));
    }
    if body.trim_end() == "[Null Object] (Type=0)" {
        return Ok("uninit".to_string());
    }
    // A reference inside a Package: `[Object Reference] = ADDRESS <Node> Name SEG TYPE`, naming
    // the node by its address in the namespace listing (the second control run). An address the
    // listing does not hold, or whose node is not SEG, is refused, never passed (the ruling on
    // P3). The runs show this form only inside a Package, so at the top level, and in any other
    // form, it is kept as printed below.
    if let Some(v) = body
        .strip_prefix("[Object Reference] = ")
        .filter(|_| indent > 2)
    {
        let words: Vec<&str> = v.split_whitespace().collect();
        if let [address, "<Node>", "Name", seg, ..] = words.as_slice() {
            return match paths.get(address) {
                Some(path) if path.ends_with(seg) => Ok(format!("ref {path}")),
                _ => Err(format!(
                    "a reference to a node the namespace does not list as {seg}: {line}"
                )),
            };
        }
    }
    // A kind the control run did not show: kept as `acpiexec` printed it, with anything indented
    // under it, so that it shows as a disagreement instead of passing.
    let deeper = " ".repeat(indent + 1);
    while lines.get(*at).is_some_and(|l| l.starts_with(&deeper)) {
        *at += 1;
    }
    let mut out = String::from("shown ");
    let mut text = String::new();
    push_string(&mut text, body.as_bytes());
    out.push_str(text.trim_start_matches("str "));
    Ok(out)
}

// --- The comparison --------------------------------------------------------------------------

/// What a disagreement is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aspect {
    Load,
    Name,
    Eval,
}

impl Aspect {
    const fn word(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Name => "name",
            Self::Eval => "eval",
        }
    }
}

/// One difference between the two interpreters' results on a block.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Disagreement {
    /// The block's slug: its file name without the leading number, so that a new case before it
    /// does not change it.
    block: String,
    aspect: Aspect,
    /// The name, or empty for the load.
    path: String,
    origin: String,
    acpiexec: String,
}

/// A ruled disagreement, as the ledger (`docs/research/2026-11-29-aml-oracle.md`) lists it: the
/// job expects exactly it, with both results (the coordinating session's ruling Q-B).
/// `acpiexec`'s result is kept to its result line's kind and value: a failure's status is not.
struct Listed {
    /// The ledger's finding, `F1` and so on.
    finding: &'static str,
    block: &'static str,
    aspect: Aspect,
    path: &'static str,
    origin: &'static str,
    acpiexec: &'static str,
}

/// The ledger's ruled disagreements, each under its finding's heading there.
const LISTED: &[Listed] = &[
    // Revision gives "the current revision of the AML interpreter" (ACPI 6.6 §19.6.121): each
    // interpreter's own, so the pair changes with either side's revision.
    Listed {
        finding: "F1",
        block: "data",
        aspect: Aspect::Eval,
        path: "\\C7__",
        origin: "int 0x1",
        acpiexec: "int 0x20260930",
    },
    Listed {
        finding: "F1",
        block: "constants",
        aspect: Aspect::Eval,
        path: "\\C7__",
        origin: "int 0x1",
        acpiexec: "int 0x20260930",
    },
    // A Device returned by name. It rests on no plain text of ACPI 6.6: Return's argument is a
    // `TermArg => DataRefObject` (§19.2, §20.2.5.3), and a Device is neither data nor a
    // reference. The system's reading: a reference to it. ACPICA's: the Device object, which its own
    // Store refuses (`R1`). Whether the reference reading is intended is an open question for
    // `intuence-aml`'s owner.
    Listed {
        finding: "F2",
        block: "data",
        aspect: Aspect::Eval,
        path: "\\R0__",
        origin: "ref \\DV0_",
        acpiexec: "failed",
    },
    Listed {
        finding: "F2",
        block: "data",
        aspect: Aspect::Eval,
        path: "\\R1__",
        origin: "int 0x6",
        acpiexec: "failed",
    },
    Listed {
        finding: "F2",
        block: "load-time-code-and-multi-segment-names",
        aspect: Aspect::Eval,
        path: "\\MN1_",
        origin: "ref \\_SB_.D1__",
        acpiexec: "failed",
    },
    // `RefOf`'s result, which `acpiexec`'s evaluate cannot report: its evaluation interface's
    // limit. ACPI 6.6 §19.6.120 allows the reference.
    Listed {
        finding: "F4",
        block: "data",
        aspect: Aspect::Eval,
        path: "\\R2__",
        origin: "ref \\DV0_",
        acpiexec: "failed",
    },
    // A Device concatenated is "[Device]" (ACPI 6.6 Table 19.31): Intuence Operating System right.
    Listed {
        finding: "F5",
        block: "concatenation",
        aspect: Aspect::Eval,
        path: "\\K5__",
        origin: "str \"x[Device]\"",
        acpiexec: "str \"x[Device Object]\"",
    },
    Listed {
        finding: "F5",
        block: "concatenation",
        aspect: Aspect::Eval,
        path: "\\K6__",
        origin: "str \"[Device]y\"",
        acpiexec: "str \"[Device Object]y\"",
    },
    // ConcatenateResTemplate's new end tag: Intuence Operating System computes its checksum (§19.6.13), ACPICA writes
    // zero, which §6.4.2.9 treats as a checksum that succeeded. Both valid.
    Listed {
        finding: "F6",
        block: "concatenation",
        aspect: Aspect::Eval,
        path: "\\K7__",
        origin: "buf [22 01 00 47 01 02 03 04 05 06 07 79 01]",
        acpiexec: "buf [22 01 00 47 01 02 03 04 05 06 07 79 00]",
    },
    Listed {
        finding: "F6",
        block: "concatenation",
        aspect: Aspect::Eval,
        path: "\\K9__",
        origin: "buf [79 87]",
        acpiexec: "buf [79 00]",
    },
    // A Store into `DerefOf (RefOf (IR0))`. The grammar decides: Store's target is a SuperName, and
    // `DerefOf` is one of its forms (§20.2.2, §20.2.5.4). Intuence Operating System right.
    Listed {
        finding: "F7",
        block: "references",
        aspect: Aspect::Eval,
        path: "\\RA__",
        origin: "int 0x1",
        acpiexec: "failed",
    },
    // SizeOf of an Integer is a fatal run-time error (ACPI 6.6 §19.6.126): Intuence Operating System right.
    Listed {
        finding: "F8",
        block: "sizes-and-types",
        aspect: Aspect::Eval,
        path: "\\S4__",
        origin: "failed",
        acpiexec: "int 0x8",
    },
    // ObjectType of `\_SB`, a typeless predefined scope, is 0 (ACPI 6.6 §19.6.97): Intuence Operating System right.
    Listed {
        finding: "F9",
        block: "sizes-and-types",
        aspect: Aspect::Eval,
        path: "\\YG__",
        origin: "int 0x0",
        acpiexec: "int 0x6",
    },
    // An 8-bit CreateField field reads as an Integer (ACPI 6.6 §19.3.5.7, Table 19.7): Intuence Operating System
    // right.
    Listed {
        finding: "F10",
        block: "buffer-fields",
        aspect: Aspect::Eval,
        path: "\\G3__",
        origin: "int 0xf",
        acpiexec: "buf [0f]",
    },
    // ObjectType of a field in a GenericSerialBus region is FieldUnit, 5 (§19.6.97, Table 19.36),
    // with no access: Intuence Operating System right. ACPICA reports the node uninitialized.
    Listed {
        finding: "F11",
        block: "regions-and-fields-read-and-written-thro",
        aspect: Aspect::Eval,
        path: "\\FT2_",
        origin: "int 0x5",
        acpiexec: "failed",
    },
    // `\_OS` names the operating system (ACPI 6.6 §5.7.3): the system's is owner item 315's. Both
    // valid.
    // An External's name, which `acpiexec` lists as an untyped node and Intuence Operating System does not create.
    // It rests on no plain text of ACPI 6.6: the grammar has DefExternal among the named objects
    // (§20.2.5.2), while §19.6.46 describes External as a directive to the ASL compiler, its
    // opcode information for disassemblers, and says nothing of an interpreter creating a name.
    Listed {
        finding: "F13",
        block: "what-reaches-the-host",
        aspect: Aspect::Name,
        path: "\\EXT0",
        origin: "absent",
        acpiexec: "acpiexec's type Untyped",
    },
    Listed {
        finding: "F12",
        block: "predefined-objects",
        aspect: Aspect::Eval,
        path: "\\O4__",
        origin: "str \"Intuence Operating System\"",
        acpiexec: "str \"Microsoft Windows NT\"",
    },
];

/// The evaluations whose object `acpiexec`'s debugger cannot show, by block slug and path: left out
/// and counted. Its buffer holds 0x4000 bytes, and each of these needs 0x4418: QEMU's two tables of
/// PCI interrupt routing, 128 packages each, and `_PRT`, which gives one of them. ACPICA's
/// interpreter makes the object and reports nothing of it; only the comparison lacks a value to read.
/// So the values of these three objects are not compared, and neither interpreter is wrong (the
/// ledger's §5). Of the two Packages their number of elements is, which the namespace gives. It gives
/// none for `_PRT`, a method.
///
/// The list is of QEMU 11.1.3's tables, and fails closed. An evaluation is left out only if it is
/// named here, `acpiexec` printed its [`DEBUGGER_BUFFER`] lines for it, and Intuence Operating System gave a value.
/// Any other that `acpiexec` cannot show is a disagreement, and `compare` fails on an entry that is
/// not left out for this, so that the list cannot go stale.
const TOO_LONG: &[(&str, &str)] = &[
    ("qemu-two", "\\_SB_.PCI0.PRTA"),
    ("qemu-two", "\\_SB_.PCI0.PRTP"),
    ("qemu-two", "\\_SB_.PCI0._PRT"),
    ("qemu-listed", "\\_SB_.PCI0.PRTA"),
    ("qemu-listed", "\\_SB_.PCI0.PRTP"),
    ("qemu-listed", "\\_SB_.PCI0._PRT"),
];

/// What one block's comparison counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    blocks: usize,
    /// Blocks whose load the system's host refused something during, so not compared.
    blocks_left_out: usize,
    loads_agree: usize,
    names: usize,
    names_agree: usize,
    evals: usize,
    evals_agree: usize,
    left_region: usize,
    left_table: usize,
    left_breakpoint: usize,
    left_clock: usize,
    left_size: usize,
}

impl Tally {
    fn add(&mut self, o: Self) {
        self.blocks += o.blocks;
        self.blocks_left_out += o.blocks_left_out;
        self.loads_agree += o.loads_agree;
        self.names += o.names;
        self.names_agree += o.names_agree;
        self.evals += o.evals;
        self.evals_agree += o.evals_agree;
        self.left_region += o.left_region;
        self.left_table += o.left_table;
        self.left_breakpoint += o.left_breakpoint;
        self.left_clock += o.left_clock;
        self.left_size += o.left_size;
    }

    /// Every evaluation left out, whatever the reason.
    const fn left(&self) -> usize {
        self.left_region + self.left_table + self.left_breakpoint + self.left_clock + self.left_size
    }
}

fn eval_text(e: &Eval) -> String {
    match e {
        Eval::Value(v) => v.clone(),
        Eval::Nothing => "nothing".to_string(),
        Eval::Failed => "failed".to_string(),
        Eval::LeftOut(t) => format!("left-out {}", t.word()),
    }
}

/// The two interpreters' results on block `slug`, compared: its load, then if both loaded its
/// namespace and each evaluation the system's host refused nothing during, but those of `too_long`
/// whose object `acpiexec` could not show.
fn compare_block(
    slug: &str,
    origin: &Results,
    acpi: &Acpiexec,
    too_long: &[(&str, &str)],
) -> std::result::Result<(Vec<Disagreement>, Tally), String> {
    let mut out = Vec::new();
    let mut t = Tally {
        blocks: 1,
        ..Tally::default()
    };
    let mut differ = |aspect, path: &str, o: String, a: String| {
        out.push(Disagreement {
            block: slug.to_string(),
            aspect,
            path: path.to_string(),
            origin: o,
            acpiexec: a,
        });
    };
    let word = |l: &Load| {
        if *l == Load::Loaded {
            "loaded"
        } else {
            "failed"
        }
    };
    match origin.load {
        Load::LeftOut(_) => {
            t.blocks_left_out = 1;
            return Ok((out, t));
        }
        ref l if *l != acpi.load => {
            differ(Aspect::Load, "", word(l).into(), word(&acpi.load).into());
            return Ok((out, t));
        }
        Load::Failed => {
            t.loads_agree = 1;
            return Ok((out, t));
        }
        Load::Loaded => t.loads_agree = 1,
    }
    let ours: BTreeMap<&str, u64> = origin.names.iter().map(|(p, k)| (p.as_str(), *k)).collect();
    let mut paths: Vec<&str> = ours.keys().copied().collect();
    paths.extend(acpi.names.keys().map(String::as_str));
    paths.sort_unstable();
    paths.dedup();
    for path in paths {
        t.names += 1;
        match (ours.get(path), acpi.names.get(path)) {
            (Some(o), Some(Kind::Code(a))) if o == a => t.names_agree += 1,
            // On both sides; its type is compared through an evaluation (see `Kind::Alias`).
            (Some(_), Some(Kind::Alias)) => t.names_agree += 1,
            (o, a) => differ(
                Aspect::Name,
                path,
                o.map_or_else(|| "absent".to_string(), |k| format!("type {k}")),
                a.map_or_else(|| "absent".to_string(), Kind::text),
            ),
        }
    }
    // A path may be evaluated more than once, so each of the system's evaluations is paired with
    // `acpiexec`'s of the same path by its occurrence: the k-th with the k-th (the review of
    // 2026-11-30, finding 2). `acpiexec` was given every name but those that reached a
    // `BreakPoint`, so those are not counted.
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (path, eval) in &origin.evals {
        if *eval == Eval::LeftOut(Touch::Breakpoint) {
            t.left_breakpoint += 1;
            continue;
        }
        let k = seen.entry(path.as_str()).or_default();
        let nth = *k;
        *k += 1;
        match eval {
            Eval::LeftOut(Touch::Region) => t.left_region += 1,
            Eval::LeftOut(Touch::Table) => t.left_table += 1,
            Eval::LeftOut(Touch::Clock) => t.left_clock += 1,
            Eval::LeftOut(Touch::Size) => {
                return Err(format!(
                    "intuence-aml's {path} is left out for acpiexec's reason"
                ));
            }
            Eval::LeftOut(Touch::Breakpoint) => {}
            Eval::Value(_) | Eval::Nothing | Eval::Failed => {
                let theirs = acpi
                    .evals
                    .iter()
                    .filter(|(p, _)| p == path)
                    .nth(nth)
                    .map(|(_, e)| e)
                    .ok_or_else(|| format!("acpiexec's output has no evaluation of {path}"))?;
                if *theirs == Eval::LeftOut(Touch::Size)
                    && too_long.contains(&(slug, path.as_str()))
                    && let Eval::Value(value) = eval
                {
                    t.left_size += 1;
                    let (o, a) = (elements(value), acpi.elements.get(path).copied());
                    let is_package = acpi.names.get(path) == Some(&Kind::Code(4));
                    if is_package && (o.is_none() || o != a) {
                        let text = |n: Option<usize>| {
                            n.map_or_else(
                                || "no number of elements".into(),
                                |n| format!("{n} elements"),
                            )
                        };
                        differ(Aspect::Eval, path, text(o), text(a));
                    }
                    continue;
                }
                t.evals += 1;
                if theirs == eval {
                    t.evals_agree += 1;
                } else {
                    differ(Aspect::Eval, path, eval_text(eval), eval_text(theirs));
                }
            }
        }
    }
    Ok((out, t))
}

/// How many elements a Package has, from its value in the oracle's text ([`render_value`]): none for
/// any other value.
fn elements(value: &str) -> Option<usize> {
    let inside = value.strip_prefix("pkg [")?.strip_suffix(']')?;
    let (mut depth, mut quoted, mut commas) = (0_usize, false, 0);
    for c in inside.chars() {
        // A string's own quotes are escaped (`push_string`).
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '[' => depth += 1,
            ']' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    Some(if inside.is_empty() { 0 } else { commas + 1 })
}

/// Whether the entry `l` is the disagreement `d`, in all five of its parts.
fn is(l: &Listed, d: &Disagreement) -> bool {
    l.block == d.block
        && l.aspect == d.aspect
        && l.path == d.path
        && l.origin == d.origin
        && l.acpiexec == d.acpiexec
}

/// The finding of `listed` that lists `d` exactly, if one does.
fn listed_as(d: &Disagreement, listed: &[Listed]) -> Option<&'static str> {
    listed.iter().find(|l| is(l, d)).map(|l| l.finding)
}

/// The entries of `listed` that `found` does not hold, each by itself: a ruled disagreement that
/// has changed or gone, which the job fails on as it fails on a new one (Q-B). A finding with
/// several entries is not kept alive by the others (the review of 2026-11-30, finding 1).
fn stale<'a>(found: &[Disagreement], listed: &'a [Listed]) -> Vec<&'a Listed> {
    listed
        .iter()
        .filter(|l| !found.iter().any(|d| is(l, d)))
        .collect()
}

/// `compare <dir>`: each block `write` left in `dir`, with `acpiexec`'s output beside it as
/// `NN-slug.acpiexec`, compared against the ledger's list.
fn compare(dir: &Path) -> Result {
    compare_with(dir, LISTED, TOO_LONG)
}

/// [`compare`] against `listed` and `too_long`. It fails on a disagreement `listed` does not hold, on
/// a listed one that has changed or gone, on an entry of `too_long` that is not left out for that,
/// and on output it cannot read.
fn compare_with(dir: &Path, listed: &[Listed], too_long: &[(&str, &str)]) -> Result {
    let mut stems: Vec<String> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".origin"))
                .map(str::to_string)
        })
        .collect();
    stems.sort();
    if stems.is_empty() {
        return Err(format!("{} holds no block's results", dir.display()));
    }
    let read = |stem: &str, ext: &str| {
        let path = dir.join(format!("{stem}.{ext}"));
        fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut slugs = std::collections::BTreeSet::new();
    let (mut all, mut total, mut unread) = (Vec::new(), Tally::default(), Vec::new());
    for stem in &stems {
        let slug = stem.split_once('-').map_or(stem.as_str(), |(_, s)| s);
        if !slugs.insert(slug.to_string()) {
            return Err(format!("two blocks share the slug {slug}"));
        }
        let outcome = (|| {
            let origin = parse_intuence(&read(stem, "origin")?)?;
            let runs = names_read(&read(stem, "names")?);
            let acpi = parse_runs(&read(stem, "acpiexec")?, &runs)?;
            compare_block(slug, &origin, &acpi, too_long)
        })();
        match outcome {
            Ok((found, t)) => {
                println!(
                    "xtask: aml-oracle: {stem}: {}",
                    if t.blocks_left_out == 1 {
                        "left out, as the system's host refused something during its load"
                            .to_string()
                    } else {
                        format!(
                            "{} names of {} agree, {} evaluations of {} agree, {} left out",
                            t.names_agree,
                            t.names,
                            t.evals_agree,
                            t.evals,
                            t.left()
                        )
                    }
                );
                total.add(t);
                all.extend(found);
            }
            Err(e) => {
                println!("xtask: aml-oracle: {stem}: not read: {e}");
                unread.push(stem.clone());
            }
        }
    }
    let unlisted = all
        .iter()
        .filter(|d| listed_as(d, listed).is_none())
        .count();
    let gone = stale(&all, listed);
    for d in &all {
        let mark = listed_as(d, listed)
            .map_or_else(|| "not listed".to_string(), |f| format!("listed {f}"));
        let what = if d.path.is_empty() {
            d.aspect.word().to_string()
        } else {
            format!("{} {}", d.aspect.word(), d.path)
        };
        println!(
            "xtask: aml-oracle: [{mark}] {} {what}: intuence-aml {}; acpiexec {}",
            d.block, d.origin, d.acpiexec
        );
    }
    for l in &gone {
        println!(
            "xtask: aml-oracle: [listed {}, not found] {} {} {}: intuence-aml {}; acpiexec {}",
            l.finding,
            l.block,
            l.aspect.word(),
            l.path,
            l.origin,
            l.acpiexec
        );
    }
    let left = total.left();
    println!(
        "xtask: aml-oracle: {} blocks, {} left out; loads agree in {}; names: {} compared, {} \
         agree; evaluations: {} compared, {} agree, {} differ ({} listed), and {left} left out \
         ({} as they touched a region, {} as they asked for a table, {} as they reached a \
         BreakPoint, {} as they read the clock (Timer), {} as acpiexec's debugger cannot show the \
         object)",
        total.blocks,
        total.blocks_left_out,
        total.loads_agree,
        total.names,
        total.names_agree,
        total.evals,
        total.evals_agree,
        total.evals - total.evals_agree,
        all.iter()
            .filter(|d| d.aspect == Aspect::Eval && listed_as(d, listed).is_some())
            .count(),
        total.left_region,
        total.left_table,
        total.left_breakpoint,
        total.left_clock,
        total.left_size
    );
    if left > total.evals {
        println!(
            "xtask: aml-oracle: a limit: more evaluations were left out ({left}) than compared \
             ({})",
            total.evals
        );
    }
    if !unread.is_empty() || unlisted > 0 || !gone.is_empty() {
        return Err(format!(
            "aml-oracle: {unlisted} disagreements the ledger does not list, {} listed ones changed \
             or gone, and {} blocks whose output could not be read{}",
            gone.len(),
            unread.len(),
            if unread.is_empty() {
                String::new()
            } else {
                format!(" ({})", unread.join(", "))
            }
        ));
    }
    // Each entry names one evaluation of one block, and only an entry's is counted.
    if total.left_size != too_long.len() {
        return Err(format!(
            "aml-oracle: {} evaluations are listed as longer than acpiexec's debugger can show, and \
             {} were: {too_long:?}",
            too_long.len(),
            total.left_size
        ));
    }
    println!(
        "xtask: aml-oracle: every disagreement is one the ledger lists, with both results as ruled"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::encode::*;
    use super::*;

    fn origin(width: IntegerWidth, body: Vec<B>, names: &[&str]) -> Results {
        let block = Block::new("test", width, body, names);
        match run_intuence(&[&block.table()], &block.names) {
            Ok(r) => r,
            Err(e) => panic!("{e}"),
        }
    }

    fn eval_of<'a>(r: &'a Results, path: &str) -> &'a Eval {
        match r.evals.iter().find(|(p, _)| p == path) {
            Some((_, e)) => e,
            None => panic!("{path} was not evaluated"),
        }
    }

    #[test]
    fn canonical_paths_are_absolute_with_each_segment_padded() {
        assert_eq!(canonical("C0"), "\\C0__");
        assert_eq!(canonical("\\_SB.D1.V"), "\\_SB_.D1__.V___");
        assert_eq!(canonical("ABCD"), "\\ABCD");
    }

    #[test]
    fn an_evaluation_that_touched_a_region_is_left_out_and_a_plain_one_is_compared() {
        let r = origin(
            IntegerWidth::Bits64,
            vec![
                op_region("OR0", 1, word(0x80), byte(4)),
                field("OR0", 0x01, &[Fe::Named("FD0", 8)]),
                returns("RD", nm("FD0")),
                returns("PL", byte(7)),
            ],
            &["RD", "PL"],
        );
        assert_eq!(r.load, Load::Loaded);
        assert_eq!(*eval_of(&r, "\\RD__"), Eval::LeftOut(Touch::Region));
        assert_eq!(*eval_of(&r, "\\PL__"), Eval::Value("int 0x7".into()));
        assert_eq!(r.left_out(), (1, 0, 0, 0));
    }

    #[test]
    fn an_evaluation_that_asked_for_a_table_is_left_out() {
        let r = origin(
            IntegerWidth::Bits64,
            vec![encode::method(
                "LT",
                0,
                &[ret(load_table([
                    string("OEM1"),
                    string(""),
                    string(""),
                    string(""),
                    string(""),
                    zero(),
                ]))],
            )],
            &["LT"],
        );
        assert_eq!(*eval_of(&r, "\\LT__"), Eval::LeftOut(Touch::Table));
        assert_eq!(r.left_out(), (0, 1, 0, 0));
    }

    #[test]
    fn an_evaluation_that_reached_a_breakpoint_is_left_out_and_not_given_to_acpiexec() {
        let r = origin(
            IntegerWidth::Bits64,
            vec![
                encode::method("BP", 0, &[breakpoint(), ret(one())]),
                returns("PL", byte(7)),
            ],
            &["BP", "PL"],
        );
        assert_eq!(*eval_of(&r, "\\BP__"), Eval::LeftOut(Touch::Breakpoint));
        assert_eq!(*eval_of(&r, "\\PL__"), Eval::Value("int 0x7".into()));
        assert_eq!(r.left_out(), (0, 0, 1, 0));
        assert_eq!(r.acpiexec_names(), ["\\PL__"]);
        assert_eq!(ok(parse_intuence(&r.render())), r);
    }

    #[test]
    fn integers_are_given_at_the_block_s_width() {
        let body = || {
            vec![
                returns("C2", ones()),
                returns("C6", qword(0x0123_4567_89AB_CDEF)),
            ]
        };
        let wide = origin(IntegerWidth::Bits64, body(), &["C2", "C6"]);
        let narrow = origin(IntegerWidth::Bits32, body(), &["C2", "C6"]);
        assert_eq!(wide.width, 64);
        assert_eq!(narrow.width, 32);
        assert_eq!(
            *eval_of(&wide, "\\C2__"),
            Eval::Value("int 0xffffffffffffffff".into())
        );
        assert_eq!(
            *eval_of(&narrow, "\\C2__"),
            Eval::Value("int 0xffffffff".into())
        );
        assert_eq!(
            *eval_of(&wide, "\\C6__"),
            Eval::Value("int 0x123456789abcdef".into())
        );
        assert_eq!(
            *eval_of(&narrow, "\\C6__"),
            Eval::Value("int 0x89abcdef".into())
        );
    }

    #[test]
    fn the_namespace_holds_what_the_block_made_with_each_type() {
        let r = origin(
            IntegerWidth::Bits64,
            vec![
                device("DV0", &[]),
                encode::method("MT0", 1, &[]),
                mutex("MX0", 0),
                op_region("OR0", 1, word(0x80), byte(4)),
                scope("\\_SB", &[device("D1", &[name("V", byte(4))])]),
            ],
            &[],
        );
        let expected: Vec<(String, u64)> = [
            ("\\DV0_", 6),
            ("\\MT0_", 8),
            ("\\MX0_", 9),
            ("\\OR0_", 10),
            ("\\_SB_.D1__", 6),
            ("\\_SB_.D1__.V___", 1),
        ]
        .iter()
        .map(|(p, k)| ((*p).to_string(), *k))
        .collect();
        // Sorted by path, and without the predefined scopes the block did not make (`\_SB_`).
        assert_eq!(r.names, expected);
    }

    #[test]
    fn a_failed_evaluation_is_failed_whatever_its_kind() {
        let r = origin(
            IntegerWidth::Bits64,
            vec![
                encode::method(
                    "DZ",
                    0,
                    &[divide(one(), zero(), none(), local(0)), ret(local(0))],
                ),
                returns("UN", nm("NOPE")),
            ],
            &["DZ", "UN", "ABSN"],
        );
        assert_eq!(*eval_of(&r, "\\DZ__"), Eval::Failed);
        assert_eq!(*eval_of(&r, "\\UN__"), Eval::Failed);
        // A name the block never made fails the same way.
        assert_eq!(*eval_of(&r, "\\ABSN"), Eval::Failed);
    }

    #[test]
    fn values_have_the_oracle_s_text() {
        let r = origin(
            IntegerWidth::Bits64,
            vec![
                name("S0", string("a\"b\\c")),
                name("B0", buffer(byte(3), &[0, 0x1F, 0xFF])),
                name(
                    "P0",
                    package(3, &[one(), string("x"), package(2, &[byte(7)])]),
                ),
                device("DV0", &[]),
                returns("R0", nm("DV0")),
                encode::method("N0", 0, &[]),
            ],
            &["S0", "B0", "P0", "R0", "N0"],
        );
        let text = |p: &str| match eval_of(&r, p) {
            Eval::Value(v) => v.clone(),
            other => panic!("{p}: {other:?}"),
        };
        assert_eq!(text("\\S0__"), "str \"a\\x22b\\x5cc\"");
        assert_eq!(text("\\B0__"), "buf [00 1f ff]");
        assert_eq!(
            text("\\P0__"),
            "pkg [int 0x1, str \"x\", pkg [int 0x7, uninit]]"
        );
        assert_eq!(text("\\R0__"), "ref \\DV0_");
        assert_eq!(*eval_of(&r, "\\N0__"), Eval::Nothing);
    }

    #[test]
    fn results_render_one_line_for_each_part() {
        let r = origin(
            IntegerWidth::Bits32,
            vec![returns("C1", one()), mutex("MX0", 0)],
            &["C1"],
        );
        assert_eq!(
            r.render(),
            "width 32\nload loaded\nname \\C1__ 8\nname \\MX0_ 9\neval \\C1__ int 0x1\n"
        );
    }

    #[test]
    fn a_header_whose_length_is_not_the_table_s_is_refused() {
        let mut t = Block::new("t", IntegerWidth::Bits64, vec![returns("C1", one())], &[]).table();
        t.push(0);
        assert!(header(&t).is_err());
        assert!(header(&t[..20]).is_err());
    }

    #[test]
    fn slugs_are_lower_case_words_joined_by_dashes() {
        assert_eq!(slug("constants"), "constants");
        assert_eq!(slug("32-bit integers"), "32-bit-integers");
        assert_eq!(
            slug("regions and fields, read and written through the host"),
            "regions-and-fields-read-and-written-thro"
        );
    }

    #[test]
    fn every_block_loads_and_each_of_its_names_is_in_its_namespace() {
        for block in own_blocks() {
            let r = match run_intuence(&[&block.table()], &block.names) {
                Ok(r) => r,
                Err(e) => panic!("{}: {e}", block.slug),
            };
            assert_eq!(r.load, Load::Loaded, "{}", block.slug);
            for path in &block.names {
                assert!(
                    r.names.iter().any(|(p, _)| p == path),
                    "{}: {path} is not among the names the block made",
                    block.slug
                );
            }
        }
    }

    fn ok<T, E: std::fmt::Debug>(r: std::result::Result<T, E>) -> T {
        match r {
            Ok(v) => v,
            Err(e) => panic!("{e:?}"),
        }
    }

    #[test]
    fn intuence_s_results_read_back_as_they_were_written() {
        for block in own_blocks() {
            let r = ok(run_intuence(&[&block.table()], &block.names));
            assert_eq!(ok(parse_intuence(&r.render())), r, "{}", block.slug);
        }
        assert!(parse_intuence("width 16\nload loaded\n").is_err());
        assert!(parse_intuence("width 64\nload maybe\n").is_err());
        assert!(parse_intuence("width 64\nload loaded\nname \\A___ x\n").is_err());
        assert!(parse_intuence("width 64\nload loaded\nother\n").is_err());
    }

    /// `acpiexec`'s output in the form the control run's log showed, written by hand with this
    /// test's own names, values and addresses. It copies none of `acpiexec`'s output: the lines
    /// the parser does not read are placeholders.
    const SHOWN: &str = r#"(a banner the parser does not read)

ACPI: 1 ACPI AML tables successfully acquired and loaded

ACPI Namespace (from Namespace Root):
 0  _SB_ Device       0x0000000000001100 000 (more the parser does not read)
 1    DX__ Device       0x0000000000001300 001
 2      VX__ Integer      0x0000000000001400 001 = 0000000000000004
 0  _OSI Method       0x0000000000001500 000 (more)
 0  IX__ Integer      0x0000000000001600 001 = 0000000000000005
 0  AX__ Alias        0x0000000000001700 001 Target IX__ (0x0000000000001600)
 0  SX__ String       0x0000000000001800 001 Len 03 "a"b"
 0  MX__ Method       0x0000000000001900 001 (more)
 0  QX__ Processor    0x0000000000002100 001
 0  BK__ BankField    0x0000000000002200 001 (more)

Namespace node count: 10

Evaluating \IX__
Evaluation of \IX__ returned object 0x0000000000003000, external buffer length 18
  [Integer] = 0000000000000005

Evaluating \SX__
Evaluation of \SX__ returned object 0x0000000000003000, external buffer length 20
  [String] Length 03 = "a"b"

Evaluating \BX__
Evaluation of \BX__ returned object 0x0000000000003000, external buffer length 30
  [Buffer] Length 12 =     0000: 00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F  // ................
                           0010: 2F 2F                                            // //

Evaluating \PX__
Evaluation of \PX__ returned object 0x0000000000003000, external buffer length 98
  [Package] Contains 4 Elements:
    [Integer] = 0000000000000001
    [Package] Contains 2 Elements:
      [Null Object] (Type=0)
      [Buffer] Length 01 =     0000: 09                                               // .
    [String] Length 00 = ""
    [Object Reference] = 0x0000000000001300 <Node>            Name DX__ Device

Evaluating \FX__
(an error report the parser does not read)
(another)
Evaluation of \FX__ failed with status (a status the parser does not read)
Evaluating \NX__
No object was returned from evaluation of \NX__
Evaluating \WX__
Evaluation of \WX__ returned object 0x0000000000003000, external buffer length 18
  [Integer] = 0000000100000000
(a report of allocations the parser does not read)
"#;

    fn shown_names() -> Vec<String> {
        ["IX", "SX", "BX", "PX", "FX", "NX", "WX"]
            .iter()
            .map(|n| canonical(n))
            .collect()
    }

    #[test]
    fn acpiexec_s_output_is_read_in_the_form_its_log_showed() {
        let a = ok(parse_acpiexec(SHOWN, &shown_names()));
        assert_eq!(a.load, Load::Loaded);
        let names: Vec<(&str, &Kind)> = a.names.iter().map(|(p, k)| (p.as_str(), k)).collect();
        // Without `\_SB_` and `\_OSI`, which carry ACPICA's owner 000.
        assert_eq!(
            names,
            [
                ("\\AX__", &Kind::Alias),
                ("\\BK__", &Kind::Code(5)),
                ("\\IX__", &Kind::Code(1)),
                ("\\MX__", &Kind::Code(8)),
                ("\\QX__", &Kind::Code(12)),
                ("\\SX__", &Kind::Code(2)),
                ("\\_SB_.DX__", &Kind::Code(6)),
                ("\\_SB_.DX__.VX__", &Kind::Code(1)),
            ]
        );
        let evals: Vec<(&str, String)> = a
            .evals
            .iter()
            .map(|(p, e)| (p.as_str(), eval_text(e)))
            .collect();
        assert_eq!(
            evals,
            [
                ("\\IX__", "int 0x5".to_string()),
                ("\\SX__", "str \"a\\x22b\"".to_string()),
                (
                    "\\BX__",
                    "buf [00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 2f 2f]".to_string()
                ),
                (
                    "\\PX__",
                    "pkg [int 0x1, pkg [uninit, buf [09]], str \"\", ref \\_SB_.DX__]".to_string()
                ),
                ("\\FX__", "failed".to_string()),
                ("\\NX__", "nothing".to_string()),
                // Given whole, wider than a 32-bit block's width, so that it differs.
                ("\\WX__", "int 0x100000000".to_string()),
            ]
        );
    }

    #[test]
    fn a_batch_acpiexec_would_refuse_is_never_written() {
        let names: Vec<String> = (0..62).map(|k| format!("\\N{k:03}")).collect();
        let body = (0..62)
            .map(|k| name(&format!("N{k:03}"), one()))
            .collect::<Vec<_>>();
        let dsdt = table(b"DSDT", 2, &body);
        let results = ok(run_intuence(&[&dsdt], &names));
        let d = Dir::new("batch", "", "");
        let mut given = results.acpiexec_names();
        // 9 characters, and 15 for each name: 939. Four names more are 999, and the last one makes
        // it 1,014.
        assert_eq!(batch_len(&given), 939);
        given.extend(["\\N000"; 4]);
        assert_eq!(batch_len(&given), 999);
        ok(put(&d.0, "01-x", &[&dsdt], &[given.clone()], &results));
        given.push("\\N000");
        let e = put(&d.0, "02-x", &[&dsdt], &[vec![], given], &results).expect_err("written");
        assert_eq!(
            e,
            "02-x: a batch of 1014 characters for acpiexec, which is given 1000 at most"
        );
        assert!(!d.0.join("02-x.names").exists());
    }

    #[test]
    fn a_names_file_gives_each_run_s_names() {
        for (runs, text) in [
            (vec![vec![]], ""),
            (vec![vec!["\\A___", "\\B___"]], "\\A___\n\\B___\n"),
            (
                vec![vec!["\\A___", "\\B___"], vec!["\\C___"]],
                "\\A___\n\\B___\n\n\\C___\n",
            ),
        ] {
            assert_eq!(names_text(&runs), text);
            assert_eq!(names_read(text), runs);
        }
    }

    #[test]
    fn the_line_between_two_runs_is_the_one_ci_writes() {
        let ci = ok(fs::read_to_string(
            crate::repo_root().join(".github/workflows/ci.yml"),
        ));
        let written = format!("printf '{}' >> \"$stem.acpiexec\"", NEXT_RUN.escape_debug());
        assert_eq!(ci.matches(&written).count(), 1, "{written}");
    }

    /// [`SHOWN`], where `\\IX__`'s evaluation is the one the debugger cannot show, in the words of
    /// run 47013363543's log.
    fn shown_with_a_long_object() -> String {
        let (before, rest) = SHOWN
            .split_once("Evaluation of \\IX__ returned object ")
            .expect("it is evaluated");
        let (_, after) = rest.split_once("\n\n").expect("another follows");
        format!(
            "{before}ACPI Error: AE_BUFFER_OVERFLOW, while executing \\IX__ from AML Debugger \
             (20260930/dbexec-196)\nACPI Error: Possible buffer overflow within AML Debugger buffer \
             (size 0x4000 needed 0x4418) (20260930/dbexec-201)\nEvaluation of \\IX__ failed with \
             status AE_BUFFER_OVERFLOW\n{after}"
        )
    }

    #[test]
    fn an_object_acpiexec_s_debugger_cannot_show_is_left_out_only_as_listed() {
        let names = shown_names();
        let long = shown_with_a_long_object();
        let theirs = ok(parse_acpiexec(&long, &names));
        assert_eq!(
            theirs.evals[0],
            ("\\IX__".into(), Eval::LeftOut(Touch::Size))
        );
        // Without its line about the debugger's buffer, or with another status, it has failed.
        // So it has if the lines are of another object.
        for other in [
            long.replace("within AML Debugger buffer", "elsewhere"),
            long.replace("status AE_BUFFER_OVERFLOW", "status AE_ERROR"),
            long.replace("while executing \\IX__ from", "while executing \\IY__ from"),
        ] {
            assert_ne!(other, long);
            let t = ok(parse_acpiexec(&other, &names));
            assert_eq!(t.evals[0].1, Eval::Failed);
        }
        // The line is of the one evaluation: the next one's failure is a failure.
        let failed = theirs.evals.iter().find(|(p, _)| p == "\\FX__");
        assert_eq!(failed, Some(&("\\FX__".into(), Eval::Failed)));

        let ours = |eval: Eval| Results {
            width: 64,
            load: Load::Loaded,
            names: Vec::new(),
            evals: vec![("\\IX__".into(), eval)],
        };
        let count = |origin: &Results, list: &[(&str, &str)]| {
            let (found, t) = ok(compare_block("b", origin, &theirs, list));
            let evals = found.iter().filter(|d| d.aspect == Aspect::Eval).count();
            (t.left_size, t.evals, evals)
        };
        let value = ours(Eval::Value("pkg []".into()));
        assert_eq!(count(&value, &[("b", "\\IX__")]), (1, 0, 0));
        // Not listed, listed for another block or name, or with no value here: a disagreement.
        assert_eq!(count(&value, &[]), (0, 1, 1));
        assert_eq!(
            count(&value, &[("c", "\\IX__"), ("b", "\\SX__")]),
            (0, 1, 1)
        );
        assert_eq!(count(&ours(Eval::Failed), &[("b", "\\IX__")]), (0, 1, 1));
        assert_eq!(count(&ours(Eval::Nothing), &[("b", "\\IX__")]), (0, 1, 1));

        // A Package's number of elements is compared, and has to be shown.
        let package = |shown: &str| {
            let text = long.replace(
                "IX__ Integer      0x0000000000001600 001 = 0000000000000005",
                &format!("IX__ Package      0x0000000000001600 001 {shown}"),
            );
            assert_ne!(text, long);
            let theirs = ok(parse_acpiexec(&text, &names));
            let sixteen = format!(
                "pkg [{}int 0xf]",
                "pkg [int 0x1, str \"a, [\"], ".repeat(15)
            );
            let ours = ours(Eval::Value(sixteen));
            let (found, t) = ok(compare_block("b", &ours, &theirs, &[("b", "\\IX__")]));
            assert_eq!(t.left_size, 1);
            found
                .into_iter()
                .filter(|d| d.aspect == Aspect::Eval)
                .map(|d| (d.origin, d.acpiexec))
                .collect::<Vec<_>>()
        };
        assert_eq!(package("Elements 10"), []);
        assert_eq!(
            package("Elements 11"),
            [("16 elements".to_string(), "17 elements".to_string())]
        );
        assert_eq!(
            package("(more)"),
            [(
                "16 elements".to_string(),
                "no number of elements".to_string()
            )]
        );
    }

    #[test]
    fn a_package_s_elements_are_counted_at_its_own_level() {
        for (value, count) in [
            ("pkg []", Some(0)),
            ("pkg [int 0x1]", Some(1)),
            ("pkg [pkg [int 0x1, int 0x2], buf [01 02], uninit]", Some(3)),
            ("pkg [str \"a, b]\", str \"[\"]", Some(2)),
            ("pkg [int 0x1]]", None),
            ("int 0x1", None),
            ("buf [01 02]", None),
        ] {
            assert_eq!(elements(value), count, "{value}");
        }
    }

    #[test]
    fn several_runs_of_acpiexec_are_read_as_one_result() {
        let names = shown_names();
        let (first, second) = (names.clone(), names[..1].to_vec());
        let two = format!("{SHOWN}{NEXT_RUN}{SHOWN}");
        let a = ok(parse_runs(&two, &[first.clone(), second.clone()]));
        let one = ok(parse_acpiexec(SHOWN, &names));
        assert_eq!(a.names, one.names);
        assert_eq!(a.evals[..names.len()], one.evals);
        assert_eq!(a.evals[names.len()..], one.evals[..1]);
        assert_eq!(ok(parse_runs(SHOWN, &[names])), one);

        let refused = |text: &str, runs: &[Vec<String>], with: &str| {
            let e = parse_runs(text, runs).expect_err("it was read");
            assert!(e.contains(with), "{e:?} does not say {with:?}");
        };
        let runs = [first, second];
        refused(SHOWN, &runs, "1 runs of acpiexec, and the names are for 2");
        refused(
            &two,
            &runs[..1],
            "2 runs of acpiexec, and the names are for 1",
        );
        refused(
            &format!("{SHOWN}{NEXT_RUN}exit status 255\n"),
            &runs,
            "run 2 of 2: no namespace listing",
        );
        let other = SHOWN.replace(" QX__ ", " QY__ ");
        assert_ne!(other, SHOWN);
        refused(
            &format!("{SHOWN}{NEXT_RUN}{other}"),
            &runs,
            "run 2 shows another namespace",
        );
    }

    #[test]
    fn output_in_another_form_is_refused_or_shown_and_never_guessed() {
        let names = shown_names();
        let refused = |text: String, names: &[String]| parse_acpiexec(&text, names).is_err();
        // A namespace line without its address.
        assert!(refused(
            SHOWN.replace(
                "QX__ Processor    0x0000000000002100 001",
                "QX__ Processor    2100 001"
            ),
            &names
        ));
        // No namespace listing at all.
        assert!(refused(
            SHOWN.replace("ACPI Namespace (from Namespace Root):", ""),
            &names
        ));
        // A name with no evaluation.
        let mut more = names.clone();
        more.push(canonical("ZZ"));
        assert!(refused(SHOWN.to_string(), &more));
        // Lengths and counts that are not what was dumped.
        assert!(refused(SHOWN.replace("Length 12", "Length 13"), &names));
        assert!(refused(
            SHOWN.replace("Length 03 = \"a\"b\"", "Length 04 = \"a\"b\""),
            &names
        ));
        assert!(refused(
            SHOWN.replace("Contains 4 Elements", "Contains 5 Elements"),
            &names
        ));
        // A reference to an address the listing does not hold is refused.
        assert!(refused(
            SHOWN.replace("= 0x0000000000001300 <Node>", "= 0x0000000000009999 <Node>"),
            &names
        ));
        // No line saying the table loaded is refused: no failed load was ever seen.
        assert!(refused(
            SHOWN.replace(
                "ACPI: 1 ACPI AML tables successfully acquired and loaded",
                ""
            ),
            &names
        ));
        // A node count that is not the number of nodes listed.
        assert!(refused(
            SHOWN.replace("Namespace node count: 10", "Namespace node count: 11"),
            &names
        ));
        // A reference whose node is not the one it names.
        assert!(refused(
            SHOWN.replace("Name DX__ Device", "Name VX__ Device"),
            &names
        ));
        // A Null Object in another form is kept as printed.
        let null = ok(parse_acpiexec(
            &SHOWN.replace("[Null Object] (Type=0)", "[Null Object] (Type=5)"),
            &names,
        ));
        let kept = "shown \"[Null Object] (Type=5)\"";
        assert!(
            matches!(&null.evals[3].1, Eval::Value(v) if v.contains(kept)),
            "{:?}",
            null.evals[3]
        );
        // A kind of object the control run did not show is kept as printed.
        let other = ok(parse_acpiexec(
            &SHOWN.replace(
                "[Integer] = 0000000000000005",
                "[Object Reference] = something",
            ),
            &names,
        ));
        assert_eq!(
            other.evals[0].1,
            Eval::Value("shown \"[Object Reference] = something\"".into())
        );
    }

    fn acpi(names: &[(&str, Kind)], evals: &[(&str, Eval)]) -> Acpiexec {
        Acpiexec {
            load: Load::Loaded,
            names: names
                .iter()
                .map(|(p, k)| ((*p).to_string(), k.clone()))
                .collect(),
            elements: BTreeMap::new(),
            evals: evals
                .iter()
                .map(|(p, e)| ((*p).to_string(), e.clone()))
                .collect(),
        }
    }

    #[test]
    fn agreeing_results_give_no_disagreement_and_a_left_out_evaluation_is_counted() {
        let origin = ok(parse_intuence(
            "width 64\nload loaded\nname \\AX__ 0\nname \\IX__ 1\neval \\IX__ int 0x5\n\
             eval \\RX__ left-out region\neval \\TX__ left-out table\n",
        ));
        let theirs = acpi(
            &[("\\AX__", Kind::Alias), ("\\IX__", Kind::Code(1))],
            &[
                ("\\IX__", Eval::Value("int 0x5".into())),
                ("\\RX__", Eval::Value("int 0x0".into())),
            ],
        );
        let (found, t) = ok(compare_block("b", &origin, &theirs, &[]));
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(
            t,
            Tally {
                blocks: 1,
                loads_agree: 1,
                names: 2,
                names_agree: 2,
                evals: 1,
                evals_agree: 1,
                left_region: 1,
                left_table: 1,
                ..Tally::default()
            }
        );
    }

    #[test]
    fn each_difference_is_a_disagreement_with_both_results() {
        let origin = ok(parse_intuence(
            "width 64\nload loaded\nname \\A___ 1\nname \\B___ 8\neval \\A___ int 0x1\n\
             eval \\B___ failed\neval \\C___ nothing\n",
        ));
        let theirs = acpi(
            &[
                ("\\A___", Kind::Code(2)),
                ("\\C___", Kind::Shown("Processor".into())),
            ],
            &[
                ("\\A___", Eval::Value("int 0x2".into())),
                ("\\B___", Eval::Failed),
                ("\\C___", Eval::Value("int 0x0".into())),
            ],
        );
        let (found, t) = ok(compare_block("b", &origin, &theirs, &[]));
        let seen: Vec<(Aspect, &str, &str, &str)> = found
            .iter()
            .map(|d| {
                (
                    d.aspect,
                    d.path.as_str(),
                    d.origin.as_str(),
                    d.acpiexec.as_str(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (Aspect::Name, "\\A___", "type 1", "type 2"),
                (Aspect::Name, "\\B___", "type 8", "absent"),
                (
                    Aspect::Name,
                    "\\C___",
                    "absent",
                    "acpiexec's type Processor"
                ),
                (Aspect::Eval, "\\A___", "int 0x1", "int 0x2"),
                (Aspect::Eval, "\\C___", "nothing", "int 0x0"),
            ]
        );
        assert_eq!((t.names_agree, t.evals, t.evals_agree), (0, 3, 1));
    }

    #[test]
    fn a_load_that_differs_or_was_left_out_stops_the_block_s_comparison() {
        let theirs = acpi(&[("\\A___", Kind::Code(1))], &[]);
        let failed = ok(parse_intuence(
            "width 64\nload failed\neval \\A___ failed\n",
        ));
        let (found, t) = ok(compare_block("b", &failed, &theirs, &[]));
        assert_eq!(found.len(), 1);
        assert_eq!(
            (
                found[0].aspect,
                found[0].origin.as_str(),
                found[0].acpiexec.as_str()
            ),
            (Aspect::Load, "failed", "loaded")
        );
        assert_eq!((t.loads_agree, t.names, t.evals), (0, 0, 0));
        let left = ok(parse_intuence("width 64\nload left-out region\n"));
        let (found, t) = ok(compare_block("b", &left, &theirs, &[]));
        assert!(found.is_empty());
        assert_eq!(t.blocks_left_out, 1);
        // An evaluation Intuence Operating System made and `acpiexec`'s output does not hold is refused.
        let more = ok(parse_intuence(
            "width 64\nload loaded\nname \\A___ 1\neval \\A___ int 0x1\n",
        ));
        assert!(compare_block("b", &more, &theirs, &[]).is_err());
    }

    #[test]
    fn a_listed_disagreement_is_expected_exactly_and_one_that_changed_or_went_is_stale() {
        let listed = [Listed {
            finding: "F9",
            block: "b",
            aspect: Aspect::Eval,
            path: "\\A___",
            origin: "int 0x1",
            acpiexec: "int 0x2",
        }];
        let d = Disagreement {
            block: "b".into(),
            aspect: Aspect::Eval,
            path: "\\A___".into(),
            origin: "int 0x1".into(),
            acpiexec: "int 0x2".into(),
        };
        assert_eq!(listed_as(&d, &listed), Some("F9"));
        assert!(stale(std::slice::from_ref(&d), &listed).is_empty());
        for changed in [
            Disagreement {
                acpiexec: "int 0x3".into(),
                ..d.clone()
            },
            Disagreement {
                origin: "int 0x4".into(),
                ..d.clone()
            },
            Disagreement {
                block: "c".into(),
                ..d.clone()
            },
        ] {
            assert_eq!(listed_as(&changed, &listed), None);
            assert_eq!(stale(&[changed], &listed).len(), 1);
        }
        assert_eq!(stale(&[], &listed).len(), 1);
    }

    /// A directory with one block's three files, for `compare`, removed when dropped.
    struct Dir(std::path::PathBuf);

    impl Dir {
        fn new(tag: &str, origin: &str, acpiexec: &str) -> Self {
            let d =
                std::env::temp_dir().join(format!("xtask-aml-oracle-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            ok(fs::create_dir_all(&d));
            let mut names = shown_names().join("\n");
            names.push('\n');
            ok(fs::write(d.join("01-shown.origin"), origin));
            ok(fs::write(d.join("01-shown.names"), names));
            ok(fs::write(d.join("01-shown.acpiexec"), acpiexec));
            Self(d)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn compare_passes_on_agreement_and_fails_on_an_unlisted_disagreement_or_unread_output() {
        let origin = "width 64\nload loaded\nname \\AX__ 0\nname \\BK__ 5\nname \\IX__ 1\n\
                      name \\MX__ 8\nname \\SX__ 2\nname \\_SB_.DX__ 6\nname \\_SB_.DX__.VX__ 1\n\
                      eval \\IX__ int 0x5\neval \\SX__ str \"a\\x22b\"\n\
                      eval \\BX__ buf [00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 2f 2f]\n\
                      eval \\PX__ pkg [int 0x1, pkg [uninit, buf [09]], str \"\", \
                      ref \\_SB_.DX__]\n\
                      eval \\FX__ failed\neval \\NX__ nothing\neval \\WX__ int 0x100000000\n";
        let without_qx: String = SHOWN
            .replace("Namespace node count: 10", "Namespace node count: 9")
            .lines()
            .filter(|l| !l.contains("QX__ Processor"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_ne!(without_qx, SHOWN);
        let agree = Dir::new("agree", origin, &without_qx);
        assert!(compare_with(&agree.0, &[], &[]).is_ok());
        // An object listed as too long for the debugger: left out if it is, and stale if not.
        let long = shown_with_a_long_object()
            .replace("Namespace node count: 10", "Namespace node count: 9")
            .lines()
            .filter(|l| !l.contains("QX__ Processor"))
            .map(|l| format!("{l}\n"))
            .collect::<String>();
        let too_long = Dir::new("too-long", origin, &long);
        assert!(compare_with(&too_long.0, &[], &[("shown", "\\IX__")]).is_ok());
        assert!(compare_with(&too_long.0, &[], &[]).is_err());
        assert!(compare_with(&agree.0, &[], &[("shown", "\\IX__")]).is_err());
        // The Processor is a name Intuence Operating System does not list.
        let differ = Dir::new("differ", origin, SHOWN);
        assert!(compare_with(&differ.0, &[], &[]).is_err());
        let unread = Dir::new("unread", origin, "(no output)");
        assert!(compare_with(&unread.0, &[], &[]).is_err());
        // A listed finding the directory does not hold fails the comparison, as one gone stale.
        let listed = [Listed {
            finding: "F9",
            block: "shown",
            aspect: Aspect::Eval,
            path: "\\IX__",
            origin: "int 0x5",
            acpiexec: "int 0x6",
        }];
        assert!(compare_with(&agree.0, &listed, &[]).is_err());
    }

    #[test]
    fn a_listed_timer_evaluation_is_left_out_and_a_listed_name_the_block_lacks_is_refused() {
        let body = || vec![returns("TM", timer()), returns("PL", byte(7))];
        let mut r = origin(IntegerWidth::Bits64, body(), &["TM", "PL"]);
        let list = [("b", "\\TM__"), ("other", "\\TM__")];
        assert_eq!(ok(mark_timer("b", &mut r, &list)), 1);
        assert_eq!(*eval_of(&r, "\\TM__"), Eval::LeftOut(Touch::Clock));
        assert_eq!(*eval_of(&r, "\\PL__"), Eval::Value("int 0x7".into()));
        assert_eq!(r.left_out(), (0, 0, 0, 1));
        // Still given to `acpiexec`, so that both run the same sequence.
        assert_eq!(r.acpiexec_names(), ["\\TM__", "\\PL__"]);
        assert_eq!(ok(parse_intuence(&r.render())), r);
        let mut r = origin(IntegerWidth::Bits64, body(), &["TM", "PL"]);
        assert!(mark_timer("b", &mut r, &[("b", "\\ZZ__")]).is_err());
    }

    #[test]
    fn each_entry_of_a_finding_is_stale_by_itself() {
        let listed = [
            Listed {
                finding: "F9",
                block: "b",
                aspect: Aspect::Eval,
                path: "\\A___",
                origin: "int 0x1",
                acpiexec: "int 0x2",
            },
            Listed {
                finding: "F9",
                block: "b",
                aspect: Aspect::Eval,
                path: "\\B___",
                origin: "int 0x3",
                acpiexec: "int 0x4",
            },
        ];
        let a = Disagreement {
            block: "b".into(),
            aspect: Aspect::Eval,
            path: "\\A___".into(),
            origin: "int 0x1".into(),
            acpiexec: "int 0x2".into(),
        };
        // `\B___` agreed this time: its entry is stale though F9's other entry still occurs.
        let gone = stale(&[a], &listed);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].path, "\\B___");
    }

    #[test]
    fn a_path_evaluated_twice_is_paired_by_occurrence() {
        let origin = ok(parse_intuence(
            "width 64\nload loaded\nname \\F___ 8\neval \\F___ int 0x7\neval \\F___ int 0x7\n",
        ));
        let theirs = |second: Eval| {
            acpi(
                &[("\\F___", Kind::Code(8))],
                &[
                    ("\\F___", Eval::Value("int 0x7".into())),
                    ("\\F___", second),
                ],
            )
        };
        // The second evaluation differs: found, not hidden by the first.
        let (found, t) = ok(compare_block("b", &origin, &theirs(Eval::Failed), &[]));
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].origin.as_str(), found[0].acpiexec.as_str()),
            ("int 0x7", "failed")
        );
        assert_eq!((t.evals, t.evals_agree), (2, 1));
        // Both agree in order: nothing found.
        let (found, t) = ok(compare_block(
            "b",
            &origin,
            &theirs(Eval::Value("int 0x7".into())),
            &[],
        ));
        assert!(found.is_empty());
        assert_eq!((t.evals, t.evals_agree), (2, 2));
        // A BreakPoint's evaluation is not given to `acpiexec`, so it takes no place in the
        // pairing.
        let skipped = ok(parse_intuence(
            "width 64\nload loaded\nname \\F___ 8\neval \\F___ left-out breakpoint\n\
             eval \\F___ int 0x7\n",
        ));
        let only = acpi(
            &[("\\F___", Kind::Code(8))],
            &[("\\F___", Eval::Value("int 0x7".into()))],
        );
        let (found, t) = ok(compare_block("b", &skipped, &only, &[]));
        assert!(found.is_empty());
        assert_eq!((t.evals_agree, t.left_breakpoint), (1, 1));
    }

    #[test]
    fn an_integer_wider_than_the_block_s_width_differs() {
        let origin = ok(parse_intuence(
            "width 32\nload loaded\nname \\W___ 8\neval \\W___ int 0xffffffff\n",
        ));
        let theirs = acpi(
            &[("\\W___", Kind::Code(8))],
            &[("\\W___", Eval::Value("int 0x1ffffffff".into()))],
        );
        let (found, _) = ok(compare_block("b", &origin, &theirs, &[]));
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn a_breakpoint_ranks_before_a_region_so_acpiexec_is_not_given_the_name() {
        let r = origin(
            IntegerWidth::Bits64,
            vec![
                op_region("OR0", 1, word(0x80), byte(4)),
                field("OR0", 0x01, &[Fe::Named("FD0", 8)]),
                encode::method("BR", 0, &[breakpoint(), ret(nm("FD0"))]),
            ],
            &["BR"],
        );
        assert_eq!(*eval_of(&r, "\\BR__"), Eval::LeftOut(Touch::Breakpoint));
        assert!(r.acpiexec_names().is_empty());
    }

    #[test]
    fn each_listed_finding_is_in_the_ledger() {
        if LISTED.is_empty() {
            return;
        }
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/research/2026-11-29-aml-oracle.md");
        let ledger = ok(fs::read_to_string(&path));
        for l in LISTED {
            assert!(
                ledger.contains(&format!("### {}.", l.finding)),
                "{} is not a finding of {}",
                l.finding,
                path.display()
            );
        }
    }
}
