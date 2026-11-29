//! `cargo xtask aml-oracle`: ACPICA's `acpiexec` as an oracle for Origin's AML interpreter,
//! `origin-aml` (TASKS item 162; owner item 378; ADR-0019, row A19-A3).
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
//! **Origin's host refuses every region access and every table request,** as the kernel's boot
//! proof's host does (Q4), and counts each. An evaluation during which it refused one is left out
//! of the comparison and counted, and so is a load: what `acpiexec`'s emulation of a region
//! answers is not Origin's to match.
//!
//! **A disagreement is resolved from ACPI 6.6, never by matching ACPICA** (owner item 378). Each
//! is a finding for the coordinating session. Once ruled, it is listed in the ledger
//! (`docs/research/2026-11-29-aml-oracle.md`), and the comparison fails on any it does not list
//! (Q6). Nothing here changes `origin-aml`.
//!
//! **xtask starts no third-party program** (Q7). CI's job `aml-oracle` downloads ACPICA's
//! release 20260930, checks it against the digest `ci.yml` pins, builds `acpiexec` and runs it on
//! the blocks this module writes. Nothing of ACPICA is unpacked, built or run on a developer's
//! machine, and nothing from it is committed or uploaded (Q2).
//!
//! **The blocks** (Q1, and the coordinating session's ruling of 2026-11-29 on it, option A) are
//! made here and on the runner, never committed:
//!
//! - the oracle's own few ([`own_blocks`]), which show each kind of result and of named object,
//!   and which this module's host tests use;
//! - each case of `origin-aml`'s test of what each opcode does (`semantics.rs`), with the names its
//!   check evaluates, in its order. The file is taken by `#[path]`, with the shims below for its
//!   `super::` helpers and the five names xtask's root imports for its `crate::` paths. It is
//!   compiled only outside xtask's tests: its `#[test]`s are `origin-aml`'s. `random.rs`'s blocks
//!   are not here: that file needs `origin-aml`'s private modules (TASKS item 201).
//!
//! Both are written with `origin-aml`'s test encoder (`encode.rs`, from ACPI 6.6 chapter 20
//! alone), taken by `#[path]` as the kernel's boot proof takes it.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use origin_aml::{
    BridgeBus, BufferAccess, Config, DefinitionBlock, Host, HostError, IntegerWidth, Interpreter,
    Limits, Node, RegionAccess, Report, TableKey, Value,
};

use crate::Result;

// The encoder's every construct is here; the oracle's blocks use some of them.
#[allow(dead_code)]
#[path = "../../../firmware/acpi/aml/src/tests/encode.rs"]
mod encode;

// `origin-aml`'s test of each opcode's meaning, for its cases (see the module's documentation).
// Its runner and its coverage test are not used here.
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../../../firmware/acpi/aml/src/tests/semantics.rs"]
mod semantics;

use encode::B;

/// The command's usage, for its errors.
const USAGE: &str = "usage: cargo xtask aml-oracle write <new or empty directory>";

/// `cargo xtask aml-oracle …`.
pub(crate) fn run(args: &[&str]) -> Result {
    match args {
        ["write", dir] => write(Path::new(dir)),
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
            "{own} of the oracle's own and {} of semantics.rs's cases, whose checks passed under \
             the case host but for {}",
            cases.len(),
            if failed.is_empty() {
                "none".to_string()
            } else {
                failed.join(", ")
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
                name("S0", string("Origin")),
                name("B0", buffer(byte(4), &[1, 2, 0xFE, 0xFF])),
                name(
                    "P0",
                    package(3, &[one(), string("x"), package(2, &[byte(7)])]),
                ),
                returns("M0", package(2, &[word(0x1234), buffer(byte(1), &[9])])),
                device("DV0", &[]),
                returns("R0", nm("DV0")),
                method("N0", 0, &[]),
            ],
            &[
                "C0", "C1", "C2", "C3", "C4", "C5", "C6", "C7", "S0", "B0", "P0", "M0", "R0", "N0",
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
            ],
            &["\\_SB.D1.V", "AL0", "BFB0"],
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
// both sides. Whether the check's assertions hold is `origin-aml`'s test, not the oracle's.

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
fn load(i: &mut Interp, body: &[B]) -> origin_aml::Result<u32> {
    let revision = match i.width() {
        IntegerWidth::Bits32 => 1,
        IntegerWidth::Bits64 => 2,
    };
    let table = encode::table(b"DSDT", revision, body);
    i.load(DefinitionBlock {
        signature: *b"DSDT",
        oem_id: *b"ORIGIN",
        oem_table_id: *b"AMLTEST ",
        aml: table.get(36..).unwrap_or_default(),
    })
}

/// `semantics.rs`'s name for evaluating an AML object: `origin-aml` looks `path` up in its own
/// namespace and runs or reads what is there. Nothing is executed as text. The path is recorded.
#[cfg(not(test))]
fn eval(i: &mut Interp, path: &str) -> origin_aml::Result<Option<Value>> {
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

// --- Origin's side ---------------------------------------------------------------------------

/// What the host refused during a load or an evaluation, which leaves it out of the comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touch {
    /// A region access, a buffer-protocol transaction or a bridge's bus number.
    Region,
    /// A table `LoadTable` or `DataTableRegion` asked for.
    Table,
}

impl Touch {
    const fn word(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Table => "table",
        }
    }
}

/// Origin's host for the comparison: it refuses every region access and every table request, as
/// the kernel's boot proof's host does (Q4), and counts each. It grants the Global Lock, as that
/// host does. Its clock is a count, 1 µs a reading, so that the same block gives the same results.
#[derive(Debug, Default)]
struct OracleHost {
    clock: u64,
    regions: u64,
    tables: u64,
}

impl OracleHost {
    const fn counts(&self) -> (u64, u64) {
        (self.regions, self.tables)
    }

    /// What it refused since [`OracleHost::counts`] gave `before`.
    const fn touched_since(&self, before: (u64, u64)) -> Option<Touch> {
        if self.regions > before.0 {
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

    fn report(&mut self, _report: &Report<'_>) {}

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
        out.push_str(match self.load {
            Load::Loaded => "load loaded\n",
            Load::Failed => "load failed\n",
            Load::LeftOut(Touch::Region) => "load left-out region\n",
            Load::LeftOut(Touch::Table) => "load left-out table\n",
        });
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

    /// How many evaluations were left out, as they touched a region and as they asked for a table.
    fn left_out(&self) -> (usize, usize) {
        let count = |t: Touch| {
            self.evals
                .iter()
                .filter(|(_, e)| *e == Eval::LeftOut(t))
                .count()
        };
        (count(Touch::Region), count(Touch::Table))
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
        Value::String(s) => {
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
        Value::Buffer(b) => {
            out.push_str("buf [");
            for (k, byte) in b.iter().enumerate() {
                if k > 0 {
                    out.push(' ');
                }
                let _ = write!(out, "{byte:02x}");
            }
            out.push(']');
        }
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

/// Origin's results on `table`: a fresh interpreter, its load, its namespace, then each of
/// `names` evaluated with no arguments, in order.
fn run_origin(table: &[u8], names: &[String]) -> std::result::Result<Results, String> {
    let h = header(table)?;
    let width = IntegerWidth::from_dsdt_revision(h.revision);
    let config = Config {
        limits: Limits::SERVICE,
    };
    let mut i = Interpreter::new(OracleHost::default(), config, width)
        .map_err(|e| format!("the interpreter: {e:?}"))?;
    let before = i.host().counts();
    let loaded = i.load(DefinitionBlock {
        signature: h.signature,
        oem_id: h.oem_id,
        oem_table_id: h.oem_table_id,
        aml: h.aml,
    });
    let load = match (i.host().touched_since(before), loaded) {
        (Some(t), _) => Load::LeftOut(t),
        (None, Ok(_)) => Load::Loaded,
        (None, Err(_)) => Load::Failed,
    };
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
        width: width.bits(),
        load,
        names: names_made,
        evals,
    })
}

// --- The command -----------------------------------------------------------------------------

/// `write <dir>`: each block as `NN-slug.aml`, its names as `NN-slug.names` (one path a line),
/// and Origin's results as `NN-slug.origin`, into `dir`, which must be new or empty so that no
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
    let (mut evals, mut regions, mut tables) = (0, 0, 0);
    for (k, block) in blocks.iter().enumerate() {
        let stem = format!("{:02}-{}", k + 1, block.slug);
        let table = block.table();
        let results = run_origin(&table, &block.names).map_err(|e| format!("{stem}: {e}"))?;
        let mut names = block.names.join("\n");
        names.push('\n');
        for (file, bytes) in [
            (format!("{stem}.aml"), table),
            (format!("{stem}.names"), names.into_bytes()),
            (format!("{stem}.origin"), results.render().into_bytes()),
        ] {
            let path = dir.join(file);
            fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        let (r, t) = results.left_out();
        evals += results.evals.len();
        regions += r;
        tables += t;
    }
    println!(
        "xtask: aml-oracle: {} blocks written to {} ({note}), with origin-aml's results: {evals} \
         evaluations, of which {regions} are left out as they touched a region and {tables} as \
         they asked for a table",
        blocks.len(),
        dir.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::encode::*;
    use super::*;

    fn origin(width: IntegerWidth, body: Vec<B>, names: &[&str]) -> Results {
        let block = Block::new("test", width, body, names);
        match run_origin(&block.table(), &block.names) {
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
        assert_eq!(r.left_out(), (1, 0));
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
        assert_eq!(r.left_out(), (0, 1));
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
            let r = match run_origin(&block.table(), &block.names) {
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
}
