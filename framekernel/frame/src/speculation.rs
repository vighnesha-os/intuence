//! What each processor reports about speculation, and what the kernel does with it
//! (ADR-0017 Z1, Z2, Z3, Z5 and the form of Z9).
//!
//! This file is the decision and the record, in safe code a host can test:
//!
//! - [`Reported`] is what a processor was asked: CPUID leaf 07H and its subleaves,
//!   Fn8000_0008, Fn8000_0021, and `IA32_ARCH_CAPABILITIES` where it exists.
//! - [`Plan::decide`] turns that into what the kernel sets on that processor. Every setting
//!   follows a bit the processor reports, never its name, with one exception the ADR makes:
//!   the form of [`crate::nospec`], which no bit reports. That comes from the CPU
//!   identification table ([`crate::cpuident`], ADR-0009 A2), which ADR-0017 makes its home.
//! - Each processor's plan, and whether its registers read back as planned, is kept per
//!   processor ([`record`], [`recorded`]): the cores of one machine may differ.
//! - [`Ledger`] counts changes of process on a processor, for the IBPB of Z3.
//! - [`Tsa`] is what a processor of AMD's reports of the Transient Scheduler Attacks, and whether
//!   the kernel executes VERW for them (ADR-0017 Amendment 3, decision item 482).
//!
//! `cpu.rs` reads the registers and writes them. The kernel never refuses to boot on what it
//! finds here (Z1): it prints it.
//!
//! The bit positions are the vendors', as read on 2026-11-10 into
//! `docs/research/2026-11-10-speculation-processor-hardening.md` (§3.1 and §3.2): Intel SDM
//! 335592-093 and Intel's guidance pages, AMD's APM Volume 3 (24594, Rev. 3.39) and Volume 2
//! (24593, Rev. 3.46), and AMD's white paper on managing speculation (revision 5.09.23).

#![forbid(unsafe_code)]

use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};

use crate::cpuident::{self, Maker, Signature};
use crate::nospec::Form;
use crate::percpu::PerCpu;

/// `IA32_SPEC_CTRL` bit 0: with enhanced IBRS, set once and left.
pub const IBRS: u64 = 1 << 0;
/// `IA32_SPEC_CTRL` bit 1: no sibling thread steers this one's indirect branches.
pub const STIBP: u64 = 1 << 1;
/// `IA32_SPEC_CTRL` bit 6: no alternate predictor for returns in ring 0.
pub const RRSBA_DIS_S: u64 = 1 << 6;
/// `IA32_SPEC_CTRL` bit 10: branch history from ring 3 does not pick ring 0's targets.
pub const BHI_DIS_S: u64 = 1 << 10;

/// CPUID Fn8000_0021_ECX[1], TSA_SQ_NO: not affected by TSA-SQ (AMD's *Technical Guidance for
/// Mitigating Transient Scheduler Attacks*, Rev. 3.0, §6).
const TSA_SQ_NO: u32 = 1 << 1;
/// Fn8000_0021_ECX[2], TSA_L1_NO: not affected by TSA-L1 (the same, §6).
const TSA_L1_NO: u32 = 1 << 2;
/// Fn8000_0021_ECX[7], TSA_FILL_NO: not affected by TSA-FILL (the same, §6).
const TSA_FILL_NO: u32 = 1 << 7;
/// Fn8000_0021_EAX[5], VERW_CLEAR: VERW clears what TSA uses (the same, §6).
const VERW_CLEAR: u32 = 1 << 5;

/// `IA32_ARCH_CAPABILITIES` bit 1: enhanced IBRS.
const IBRS_ALL: u64 = 1 << 1;
/// `IA32_ARCH_CAPABILITIES` bit 19: returns may use the alternate predictor.
const RRSBA: u64 = 1 << 19;
/// `IA32_ARCH_CAPABILITIES` bit 20: not affected by branch history injection.
const BHI_NO: u64 = 1 << 20;

const fn bit(value: u32, n: u32) -> bool {
    value & (1 << n) != 0
}

/// What a processor reports. A leaf it does not have is all zeros.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reported {
    /// CPUID leaf 0: the highest basic leaf, then the maker's name in EBX, ECX and EDX.
    pub leaf0: [u32; 4],
    /// CPUID leaf 1, EAX (family, model, stepping) and ECX (bit 31: a hypervisor).
    pub leaf1: [u32; 2],
    /// CPUID leaf 07H, subleaves 0, 1 and 2.
    pub leaf7: [[u32; 4]; 3],
    /// CPUID Fn8000_0008, EBX.
    pub ext8_ebx: u32,
    /// CPUID Fn8000_0021.
    pub ext21: [u32; 4],
    /// `IA32_ARCH_CAPABILITIES`, where CPUID.07H.00H:EDX[29] says it exists; else 0.
    pub arch_capabilities: u64,
}

impl Reported {
    /// The maker, from the name in leaf 0.
    #[must_use]
    pub fn maker(&self) -> Maker {
        Maker::of(self.leaf0)
    }

    /// The family: the base family, plus the extended family where the base is 0FH.
    #[must_use]
    pub const fn family(&self) -> u32 {
        cpuident::family_of(self.leaf1[0])
    }

    /// The maker, family, model and stepping, as the CPU identification table reads them.
    #[must_use]
    pub fn signature(&self) -> Signature {
        Signature::new(self.leaf0, self.leaf1[0], self.leaf1[1])
    }

    /// CPUID.01H:ECX[31]: a hypervisor runs this processor.
    const fn hosted(&self) -> bool {
        bit(self.leaf1[1], 31)
    }
}

/// What the kernel knows about LFENCE on a processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lfence {
    /// It is a barrier: Intel says always; AMD reports it (Fn8000_0021_EAX[2]), or the
    /// family is one AMD says always serializes.
    Barrier,
    /// AMD, not reported: the kernel sets MSR C001_1029 bit 1, which AMD says every family
    /// from 10H on has but 11H.
    KernelSets,
    /// Not reported, and not the kernel's to set: a hypervisor owns that register, or no
    /// document read says anything about this maker.
    Unknown,
}

/// What ADR-0017 needs and a processor does not offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    /// Neither enhanced IBRS nor automatic IBRS.
    Isolation,
    /// Affected by branch history injection, and no `BHI_DIS_S`.
    BhiControl,
    /// Returns use the alternate predictor, and no `RRSBA_DIS_S`.
    RrsbaControl,
    /// No IBPB.
    Ibpb,
    /// An IBPB that leaves return predictions in place.
    IbpbReturns,
    /// Nothing that keeps a sibling thread from steering this one's branches.
    SiblingIsolation,
    /// An LFENCE that is not known to be a barrier.
    Lfence,
    /// Open to a variant of TSA, and no VERW_CLEAR: VERW may clear nothing (ADR-0017
    /// Amendment 3).
    VerwClear,
}

impl Lack {
    /// Every lack, in the order the boot line names them.
    pub const ALL: [Self; 8] = [
        Self::Isolation,
        Self::BhiControl,
        Self::RrsbaControl,
        Self::Ibpb,
        Self::IbpbReturns,
        Self::SiblingIsolation,
        Self::Lfence,
        Self::VerwClear,
    ];

    const fn mask(self) -> u64 {
        1 << (self as u64)
    }

    /// The name the boot line gives it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Isolation => "enhanced or automatic IBRS",
            Self::BhiControl => "BHI_DIS_S",
            Self::RrsbaControl => "RRSBA_DIS_S",
            Self::Ibpb => "IBPB",
            Self::IbpbReturns => "an IBPB that clears return predictions",
            Self::SiblingIsolation => "branch isolation between sibling threads",
            Self::Lfence => "an LFENCE known to be a barrier",
            Self::VerwClear => "VERW_CLEAR, against TSA",
        }
    }
}

/// What a processor reports of the Transient Scheduler Attacks (ADR-0017 Amendment 3), from the
/// bits of AMD's guidance (Rev. 3.0, §6) and the two rules by family it gives there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tsa {
    /// The variants it is open to: [`Tsa::SQ`], [`Tsa::L1`], [`Tsa::FILL`].
    open: u8,
    /// Whether it reports VERW_CLEAR.
    verw_clear: bool,
    /// Whether it is AMD's family 19H, which AMD says never reports VERW_CLEAR, so that no update
    /// of firmware or microcode changes what it reports (the review of TASKS item 272, its sixth
    /// finding).
    never: bool,
    /// Whether a hypervisor runs it (CPUID.01H:ECX[31]), read where it may be open to TSA. A
    /// guest cannot tell a host without AMD's microcode from a hypervisor that hides VERW_CLEAR,
    /// so the boot line says there that the mitigation cannot be confirmed (TASKS item 292). Only
    /// the line's words depend on it: nothing the kernel does.
    hosted: bool,
}

/// What a processor does to the system-wide word ([`Tsa::update`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// Store this value: the boot processor alone, before any other processor starts.
    Store(u8),
    /// Set it to execute (1) with an atomic OR, so that no other processor's update is lost.
    SetExecute,
    /// Store nothing.
    Leave,
}

impl Tsa {
    /// TSA-SQ, through the store queue.
    pub const SQ: u8 = 1;
    /// TSA-L1, through the L1 data cache's microtag.
    pub const L1: u8 = 2;
    /// TSA-FILL, through an L1 entry whose fill is pending.
    pub const FILL: u8 = 4;

    /// From what `reported` says. Only AMD's processors of family 19H and above are open to any
    /// variant: the guidance is AMD's, and says that older families are not affected though
    /// they set none of the bits. Family 19H is not affected by TSA-FILL though it does not set
    /// TSA_FILL_NO. Every other processor is open to none, whatever its leaf holds.
    #[must_use]
    pub fn of(reported: &Reported) -> Self {
        let family = reported.family();
        if reported.maker() != Maker::Amd || family < 0x19 {
            return Self {
                open: 0,
                verw_clear: false,
                never: false,
                hosted: false,
            };
        }
        let ecx = reported.ext21[2];
        let mut open = 0;
        if ecx & TSA_SQ_NO == 0 {
            open |= Self::SQ;
        }
        if ecx & TSA_L1_NO == 0 {
            open |= Self::L1;
        }
        if family != 0x19 && ecx & TSA_FILL_NO == 0 {
            open |= Self::FILL;
        }
        Self {
            open,
            verw_clear: reported.ext21[0] & VERW_CLEAR != 0,
            never: family == 0x19,
            hosted: reported.hosted(),
        }
    }

    /// The variants it is open to.
    #[must_use]
    pub const fn open(self) -> u8 {
        self.open
    }

    /// Whether it reports VERW_CLEAR.
    #[must_use]
    pub const fn verw_clear(self) -> bool {
        self.verw_clear
    }

    /// Whether the kernel executes VERW on this processor: wherever it is open to a variant,
    /// VERW_CLEAR or not (item 482, question 2).
    #[must_use]
    pub const fn verw(self) -> bool {
        self.open != 0
    }

    /// Whether it is protected: open to nothing, or VERW clears what it is open to. Never true
    /// where it has not said that VERW can.
    #[must_use]
    pub const fn mitigated(self) -> bool {
        self.open == 0 || self.verw_clear
    }

    /// Whether no update of firmware or microcode can make it report VERW_CLEAR: AMD's family
    /// 19H, where it is open to a variant.
    #[must_use]
    pub const fn never(self) -> bool {
        self.never
    }

    /// What processor `boot` or another does to the system-wide word (1: execute VERW, 0: skip)
    /// once it has decided with this plan. The boot processor decides before any other processor
    /// starts and stores the word, skip included. Any other only sets it to execute, with an
    /// atomic OR, where it needs VERW, and otherwise stores nothing, so no processor's update can
    /// be lost to another's (the review of TASKS item 272, its third finding). A later path that
    /// decides again, such as a resume, must keep this rule.
    #[must_use]
    pub const fn update(self, boot: bool) -> Word {
        if boot {
            Word::Store(if self.verw() { 1 } else { 0 })
        } else if self.verw() {
            Word::SetExecute
        } else {
            Word::Leave
        }
    }
}

/// What the kernel sets on one processor, and what that processor lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The value of `IA32_SPEC_CTRL`, where the processor has the register. The kernel
    /// writes it once and never clears a bit of it (Z2, Z5).
    pub spec_ctrl: Option<u64>,
    /// Whether to set EFER.AIBRSE: AMD's automatic IBRS (Z2).
    pub automatic_ibrs: bool,
    /// Whether the processor takes the IBPB command (Z3).
    pub ibpb: bool,
    /// LFENCE on this processor (Z9).
    pub lfence: Lfence,
    /// The form of `nospec` for this processor (Z9), from the CPU identification table.
    pub form: Form,
    /// What it reports of TSA, and whether the kernel executes VERW (Amendment 3).
    pub tsa: Tsa,
    lacks: u64,
}

impl Plan {
    /// The plan for a processor that reports `reported`.
    #[must_use]
    pub fn decide(reported: &Reported) -> Self {
        let maker = reported.maker();
        let family = reported.family();
        let seven = reported.leaf7[0][3];
        let controls = reported.leaf7[2][3];
        let amd = reported.ext8_ebx;
        let capabilities = reported.arch_capabilities;

        // The register exists if any bit of it is enumerated, by either vendor's leaf.
        let register = bit(seven, 26)
            || bit(seven, 27)
            || bit(seven, 31)
            || bit(amd, 14)
            || bit(amd, 15)
            || bit(amd, 24);
        // Enhanced IBRS: the IBRS bit exists, and the capability register says it may stay
        // set. That register is read only where CPUID.07H.00H:EDX[29] reports it.
        let enhanced = bit(seven, 26) && bit(seven, 29) && capabilities & IBRS_ALL != 0;
        let automatic = bit(reported.ext21[0], 8);
        // AMD: STIBP exists, and Fn8000_0008_EBX[17] recommends leaving it on.
        let stibp = bit(amd, 15) && bit(amd, 17);
        let affected_by_history = enhanced && capabilities & BHI_NO == 0;
        let alternate_returns = enhanced && capabilities & RRSBA != 0;

        let mut value = 0;
        if enhanced {
            value |= IBRS;
        }
        if affected_by_history && bit(controls, 4) {
            value |= BHI_DIS_S;
        }
        if alternate_returns && bit(controls, 2) {
            value |= RRSBA_DIS_S;
        }
        if stibp {
            value |= STIBP;
        }

        let ibpb = bit(seven, 26) || bit(amd, 12);
        // Intel defines IBPB as clearing return predictions too. AMD reports it: IBPB_RET.
        let clears_returns = match maker {
            Maker::Intel => bit(seven, 26),
            Maker::Amd | Maker::Other => bit(amd, 30),
        };

        let lfence = match maker {
            Maker::Intel => Lfence::Barrier,
            Maker::Amd if bit(reported.ext21[0], 2) => Lfence::Barrier,
            Maker::Amd if reported.hosted() => Lfence::Unknown,
            // AMD's mitigation G-2: families 0FH and 11H always serialize and have no such
            // register; every family from 10H on has it.
            Maker::Amd if family == 0x0F || family == 0x11 => Lfence::Barrier,
            Maker::Amd if family >= 0x10 => Lfence::KernelSets,
            Maker::Amd | Maker::Other => Lfence::Unknown,
        };

        let mut lacks = 0;
        if !enhanced && !automatic {
            lacks |= Lack::Isolation.mask();
        }
        if affected_by_history && !bit(controls, 4) {
            lacks |= Lack::BhiControl.mask();
        }
        if alternate_returns && !bit(controls, 2) {
            lacks |= Lack::RrsbaControl.mask();
        }
        if !ibpb {
            lacks |= Lack::Ibpb.mask();
        } else if !clears_returns {
            lacks |= Lack::IbpbReturns.mask();
        }
        // Intel: enhanced IBRS also keeps a sibling thread out. AMD: STIBP does.
        if !enhanced && !stibp {
            lacks |= Lack::SiblingIsolation.mask();
        }
        if matches!(lfence, Lfence::Unknown) {
            lacks |= Lack::Lfence.mask();
        }
        let tsa = Tsa::of(reported);
        if !tsa.mitigated() {
            lacks |= Lack::VerwClear.mask();
        }

        Self {
            spec_ctrl: if register { Some(value) } else { None },
            automatic_ibrs: automatic,
            ibpb,
            lfence,
            form: cpuident::identify(reported.signature()).form(),
            tsa,
            lacks,
        }
    }

    /// Whether the processor lacks `lack`.
    #[must_use]
    pub const fn lacks(&self, lack: Lack) -> bool {
        self.lacks & lack.mask() != 0
    }

    /// Whether `lack` is the only thing the processor lacks.
    #[must_use]
    pub const fn lacks_only(&self, lack: Lack) -> bool {
        self.lacks == lack.mask()
    }

    /// Whether the processor offers everything ADR-0017 needs.
    #[must_use]
    pub const fn complete(&self) -> bool {
        self.lacks == 0
    }

    /// The plan as one word, for an atomic. Never 0.
    const fn to_bits(self) -> u64 {
        let (present, value) = match self.spec_ctrl {
            Some(value) => (1, value & 0xFFFF),
            None => (0, 0),
        };
        let lfence = match self.lfence {
            Lfence::Barrier => 0,
            Lfence::KernelSets => 1,
            Lfence::Unknown => 2,
        };
        let form = match self.form {
            Form::Mask => 0,
            Form::Fence => 1,
        };
        RECORDED
            | value
            | present << 16
            | (self.automatic_ibrs as u64) << 17
            | (self.ibpb as u64) << 18
            | lfence << 19
            | form << 21
            | (self.lacks & 0xFF) << 24
            | (self.tsa.open as u64 & 7) << 32
            | (self.tsa.verw_clear as u64) << 35
            | (self.tsa.never as u64) << 36
            | (self.tsa.hosted as u64) << 37
    }

    const fn from_bits(bits: u64) -> Self {
        Self {
            spec_ctrl: if bits & (1 << 16) != 0 {
                Some(bits & 0xFFFF)
            } else {
                None
            },
            automatic_ibrs: bits & (1 << 17) != 0,
            ibpb: bits & (1 << 18) != 0,
            lfence: match (bits >> 19) & 3 {
                0 => Lfence::Barrier,
                1 => Lfence::KernelSets,
                _ => Lfence::Unknown,
            },
            form: if bits & (1 << 21) == 0 {
                Form::Mask
            } else {
                Form::Fence
            },
            tsa: Tsa {
                open: ((bits >> 32) & 7) as u8,
                verw_clear: bits & (1 << 35) != 0,
                never: bits & (1 << 36) != 0,
                hosted: bits & (1 << 37) != 0,
            },
            lacks: (bits >> 24) & 0xFF,
        }
    }
}

/// The plan as the boot line prints it: what is on, then what the processor lacks.
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = self.spec_ctrl.unwrap_or(0);
        let on = [
            (value & IBRS != 0, "enhanced IBRS"),
            (value & BHI_DIS_S != 0, "BHI_DIS_S"),
            (value & RRSBA_DIS_S != 0, "RRSBA_DIS_S"),
            (self.automatic_ibrs, "automatic IBRS"),
            (value & STIBP != 0, "STIBP"),
            (self.ibpb, "IBPB at each change of process"),
            (
                matches!(self.lfence, Lfence::KernelSets),
                "LFENCE made a barrier",
            ),
        ];
        f.write_str("on: ")?;
        let mut any = false;
        for (_, name) in on.iter().filter(|(set, _)| *set) {
            if any {
                f.write_str(", ")?;
            }
            f.write_str(name)?;
            any = true;
        }
        if !any {
            f.write_str("nothing")?;
        }
        f.write_str(match self.form {
            Form::Mask => "; lookups: mask",
            Form::Fence => "; lookups: fence",
        })?;
        f.write_str("; not offered: ")?;
        let mut any = false;
        for lack in Lack::ALL.iter().filter(|lack| self.lacks(**lack)) {
            if any {
                f.write_str(", ")?;
            }
            f.write_str(lack.name())?;
            any = true;
        }
        if !any {
            f.write_str("nothing")?;
        }
        // Amendment 3: what it is open to of TSA, and what the kernel does about it. Where VERW
        // cannot be shown to work, it says so and names the remedy (item 482, condition F). Under a
        // hypervisor, family 1AH's missing VERW_CLEAR may be hidden, not absent: the line says that
        // it cannot be confirmed, never that it is not mitigated (TASKS item 292).
        let tsa = self.tsa;
        f.write_str("; TSA: open to")?;
        let variants = [(Tsa::SQ, " SQ"), (Tsa::L1, " L1"), (Tsa::FILL, " FILL")];
        for (_, name) in variants.iter().filter(|(v, _)| tsa.open & v != 0) {
            f.write_str(name)?;
        }
        if !tsa.verw() {
            f.write_str(" nothing")?;
        }
        f.write_str(match (tsa.verw(), tsa.verw_clear) {
            (false, false) => "",
            (false, true) => ", VERW_CLEAR reported",
            (true, true) => {
                ", VERW_CLEAR reported: VERW at each return to ring 3, at each exit of an NMI or a \
                 machine check, and before idle"
            }
            (true, false) if tsa.never => {
                ", VERW_CLEAR not reported: NOT mitigated, VERW executed all the same; family 19H \
                 never reports it, so no update changes this, and the family is outside the \
                 declared scope"
            }
            (true, false) if tsa.hosted => {
                ", VERW_CLEAR not reported: cannot be confirmed, as the hypervisor may hide the \
                 bit; VERW executed all the same; if the host lacks AMD's microcode, the remedy is \
                 the host's"
            }
            (true, false) => {
                ", VERW_CLEAR not reported: NOT mitigated, VERW executed all the same; the remedy \
                 is the machine's firmware or AMD's microcode, or under a hypervisor its host"
            }
        })
    }
}

/// Set in every recorded word, so a recorded plan is never 0.
const RECORDED: u64 = 1 << 62;
/// Set where the processor's registers read back as the plan says.
const HELD: u64 = 1 << 61;

/// Each processor's plan, as [`Plan::to_bits`], with [`HELD`]. 0: nothing recorded.
pub(crate) static RECORDS: PerCpu<AtomicU64> = PerCpu::new(
    "intuence_frame::speculation::RECORDS",
    AtomicU64::new(0),
    || AtomicU64::new(0),
);

/// Records what processor `cpu` decided and whether its registers read back that way. Each
/// processor does it on itself, once, as it starts.
pub fn record(cpu: usize, plan: Plan, held: bool) {
    if let Some(slot) = RECORDS.get(cpu) {
        let bits = plan.to_bits() | if held { HELD } else { 0 };
        slot.store(bits, Ordering::Relaxed);
    }
}

/// What processor `cpu` recorded: its plan, and whether its registers read back as planned.
#[must_use]
pub fn recorded(cpu: usize) -> Option<(Plan, bool)> {
    let bits = RECORDS.get(cpu)?.load(Ordering::Relaxed);
    (bits & RECORDED != 0).then(|| (Plan::from_bits(bits), bits & HELD != 0))
}

/// What one processor has counted of the processes it ran in ring 3 (Z3). The first two
/// wrap together after 2^32.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// Times it took up a process other than the last one it ran.
    pub changes: u32,
    /// IBPBs it was told to issue.
    pub barriers: u32,
    /// Times it took the same process up again.
    pub resumes: u64,
}

/// One processor's memory of the last process it ran in ring 3, and its counts.
#[derive(Debug)]
pub struct Ledger {
    /// The last process's ID plus one. 0: none yet.
    last: AtomicU64,
    /// Changes in the low half and barriers in the high half, in one word: another processor
    /// that reads it sees a change and its barrier together or not at all.
    changes_and_barriers: AtomicU64,
    resumes: AtomicU64,
}

impl Ledger {
    /// A processor that has run no process.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            last: AtomicU64::new(0),
            changes_and_barriers: AtomicU64::new(0),
            resumes: AtomicU64::new(0),
        }
    }

    /// Notes that the processor is about to run `process` in ring 3, and says whether it
    /// must issue an IBPB first: when the process is not the last one it ran, and the
    /// processor has the command (`offered`). Kernel threads in between change nothing, and
    /// nor does another thread of the same process.
    ///
    /// Only the processor itself calls this, with interrupts off: it is the one writer, so
    /// a load and a store are enough.
    pub fn enters(&self, process: u64, offered: bool) -> bool {
        let tagged = process.wrapping_add(1);
        if self.last.swap(tagged, Ordering::Relaxed) == tagged {
            self.resumes.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let Count {
            changes, barriers, ..
        } = self.count();
        let changes = changes.wrapping_add(1);
        let barriers = barriers.wrapping_add(u32::from(offered));
        self.changes_and_barriers.store(
            u64::from(changes) | u64::from(barriers) << 32,
            Ordering::Relaxed,
        );
        offered
    }

    /// The counts so far.
    #[must_use]
    pub fn count(&self) -> Count {
        let both = self.changes_and_barriers.load(Ordering::Relaxed);
        Count {
            changes: both as u32,
            barriers: (both >> 32) as u32,
            resumes: self.resumes.load(Ordering::Relaxed),
        }
    }
}

impl Default for Ledger {
    fn default() -> Self {
        Self::new()
    }
}

/// Each processor's ledger of process changes.
pub(crate) static LEDGERS: PerCpu<Ledger> = PerCpu::new(
    "intuence_frame::speculation::LEDGERS",
    Ledger::new(),
    Ledger::new,
);

/// [`Ledger::enters`] for processor `cpu`, with what that processor recorded about IBPB.
/// False for a processor that recorded nothing: it has not said the command exists.
pub fn enters(cpu: usize, process: u64) -> bool {
    let offered = recorded(cpu).is_some_and(|(plan, _)| plan.ibpb);
    LEDGERS
        .get(cpu)
        .is_some_and(|ledger| ledger.enters(process, offered))
}

/// What processor `cpu` has counted.
#[must_use]
pub fn count(cpu: usize) -> Count {
    LEDGERS.get(cpu).map(Ledger::count).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::{String, ToString};

    const INTEL: [u32; 4] = [0x23, 0x756E_6547, 0x6C65_746E, 0x4965_6E69];
    const AMD: [u32; 4] = [0x10, 0x6874_7541, 0x444D_4163, 0x6974_6E65];

    /// Leaf 1 EAX for a family and model.
    fn signature(family: u32, model: u32) -> u32 {
        let (base, extended) = if family >= 0xF {
            (0xF, family - 0xF)
        } else {
            (family, 0)
        };
        extended << 20 | (model >> 4) << 16 | base << 8 | (model & 0xF) << 4
    }

    fn bits(positions: &[u32]) -> u32 {
        positions.iter().fold(0, |word, n| word | 1 << n)
    }

    /// AMD Family 1AH Model 51H, Revision B0, as its Processor Programming Reference gives
    /// the registers (publication 58264, Rev 0.45, 2026-09-23).
    fn amd_model_51h() -> Reported {
        Reported {
            leaf0: AMD,
            leaf1: [signature(0x1A, 0x51), 0],
            leaf7: [[1, 0, bits(&[7]), 0], [bits(&[17, 18]), 0, 0, 0], [0; 4]],
            // IBPB, IBRS, STIBP, StibpAlwaysOn, IbrsPreferred, IbrsSameMode, SSBD, PSFD,
            // BTC_NO, IBPB_RET.
            ext8_ebx: bits(&[12, 14, 15, 17, 18, 19, 24, 28, 29, 30]),
            ext21: [
                // LFenceAlwaysSerializing, AutomaticIBRS, ERAPS, SBPB, IBPB_BRTYPE,
                // SRSO_USER_KERNEL_NO.
                bits(&[2, 8, 24, 27, 28, 30]),
                0x08 << 16,
                // TSA_SQ_NO, TSA_L1_NO, BtbCtxIsolation.
                bits(&[1, 2, 8]),
                0,
            ],
            arch_capabilities: 0,
        }
    }

    /// AMD Family 1AH Model 02H, Revision C1: Zen 5 in a server (publication 57238, Rev
    /// 0.49, 2026-03-06). SRSO_MSR_FIX is 1, and no Fn8000_0021_ECX is documented.
    fn amd_model_02h() -> Reported {
        let mut reported = amd_model_51h();
        reported.leaf1[0] = signature(0x1A, 0x02);
        reported.leaf7[1] = [0; 4];
        reported.ext21[0] |= 1 << 31;
        reported.ext21[2] = 0;
        reported
    }

    /// An Intel processor with enhanced IBRS, built from the SDM's bit positions: no
    /// processor's own values were read. `capabilities` is `IA32_ARCH_CAPABILITIES`.
    fn intel(family: u32, capabilities: u64, subleaf2: u32) -> Reported {
        Reported {
            leaf0: INTEL,
            leaf1: [signature(family, 0xC5), 0],
            // IBRS and IBPB, STIBP, ARCH_CAPABILITIES, SSBD.
            leaf7: [
                [2, 0, 0, bits(&[26, 27, 29, 31])],
                [0; 4],
                [0, 0, 0, subleaf2],
            ],
            ext8_ebx: 0,
            ext21: [0; 4],
            arch_capabilities: capabilities,
        }
    }

    #[test]
    fn the_maker_and_family_are_read_from_leaves_0_and_1() {
        assert_eq!(amd_model_51h().maker(), Maker::Amd);
        assert_eq!(amd_model_51h().family(), 0x1A);
        assert_eq!(amd_model_51h().leaf1[0], 0x00B5_0F10);
        assert_eq!(intel(6, 0, 0).maker(), Maker::Intel);
        assert_eq!(intel(6, 0, 0).family(), 6);
        // Nova Lake and Diamond Rapids: base family 0FH and an extended family.
        assert_eq!(intel(18, 0, 0).family(), 18);
        assert_eq!(intel(19, 0, 0).family(), 19);
        assert_eq!(Reported::default().maker(), Maker::Other);
        // One letter off is not the maker.
        let mut near = amd_model_51h();
        near.leaf0[2] ^= 1;
        assert_eq!(near.maker(), Maker::Other);
    }

    #[test]
    fn amd_s_published_values_give_automatic_ibrs_stibp_and_the_mask() {
        // Neither reference documents VERW_CLEAR, nor TSA_FILL_NO, which came after both
        // (AMD's TSA guidance, Rev. 3.0): by the bits alone, both are open to TSA and lack it.
        let remedy = ", VERW_CLEAR not reported: NOT mitigated, VERW executed all the same; the \
                      remedy is the machine's firmware or AMD's microcode, or under a hypervisor its \
                      host";
        // Family 19H has its own words: no update makes it report the bit.
        let zen3 = Plan::decide(&amd_tsa(0x19, 0, 0));
        assert!(zen3.tsa.never() && zen3.lacks(Lack::VerwClear), "{zen3}");
        assert!(zen3.to_string().ends_with(
            ", VERW_CLEAR not reported: NOT mitigated, VERW executed all the same; family 19H never \
             reports it, so no update changes this, and the family is outside the declared scope"
        ), "{zen3}");
        for (reported, open) in [(amd_model_51h(), " FILL"), (amd_model_02h(), " SQ L1 FILL")] {
            let plan = Plan::decide(&reported);
            assert_eq!(plan.spec_ctrl, Some(STIBP));
            assert!(plan.automatic_ibrs && plan.ibpb);
            assert_eq!(plan.lfence, Lfence::Barrier);
            assert_eq!(plan.form, Form::Mask);
            assert!(plan.lacks(Lack::VerwClear) && plan.tsa.verw(), "{plan}");
            assert_eq!(
                plan.to_string(),
                alloc::format!(
                    "on: automatic IBRS, STIBP, IBPB at each change of process; lookups: mask; \
                     not offered: VERW_CLEAR, against TSA; TSA: open to{open}{remedy}"
                )
            );
            // With VERW_CLEAR, nothing is lacking.
            let mut cleared = reported;
            cleared.ext21[0] |= VERW_CLEAR;
            let plan = Plan::decide(&cleared);
            assert!(plan.complete(), "{plan}");
            assert!(plan.to_string().ends_with(&alloc::format!(
                "not offered: nothing; TSA: open to{open}, VERW_CLEAR reported: VERW at each \
                 return to ring 3, at each exit of an NMI or a machine check, and before idle"
            )));
        }
    }

    #[test]
    fn enhanced_ibrs_is_set_with_the_two_controls_only_where_they_apply() {
        // Affected by branch history, returns on the alternate predictor, both controls.
        let plan = Plan::decide(&intel(6, IBRS_ALL | RRSBA, bits(&[2, 4])));
        assert_eq!(plan.spec_ctrl, Some(IBRS | BHI_DIS_S | RRSBA_DIS_S));
        assert!(!plan.automatic_ibrs && plan.ibpb && plan.complete());
        assert_eq!((plan.lfence, plan.form), (Lfence::Barrier, Form::Mask));
        // Not affected by either: the controls exist and stay clear.
        let plan = Plan::decide(&intel(6, IBRS_ALL | BHI_NO, bits(&[2, 4])));
        assert_eq!(plan.spec_ctrl, Some(IBRS));
        assert!(plan.complete());
        // Affected, and the processor has neither control: it says so.
        let plan = Plan::decide(&intel(6, IBRS_ALL | RRSBA, 0));
        assert_eq!(plan.spec_ctrl, Some(IBRS));
        assert!(plan.lacks(Lack::BhiControl) && plan.lacks(Lack::RrsbaControl));
        assert_eq!(
            plan.to_string(),
            "on: enhanced IBRS, IBPB at each change of process; lookups: mask; \
             not offered: BHI_DIS_S, RRSBA_DIS_S; TSA: open to nothing"
        );
    }

    #[test]
    fn a_newer_intel_family_gets_the_fence() {
        let plan = Plan::decide(&intel(18, IBRS_ALL | BHI_NO, 0));
        assert_eq!(plan.form, Form::Fence);
        assert_eq!(plan.spec_ctrl, Some(IBRS));
        assert!(plan.complete());
    }

    #[test]
    fn the_capability_register_counts_only_where_cpuid_reports_it() {
        // IBRS without enhanced IBRS: the register exists and the kernel sets nothing in
        // it. Writing IBRS on every entry is not built (Z2).
        let mut old = intel(6, 0, 0);
        let plan = Plan::decide(&old);
        assert_eq!(plan.spec_ctrl, Some(0));
        assert!(plan.lacks(Lack::Isolation) && plan.lacks(Lack::SiblingIsolation));
        assert!(plan.ibpb && !plan.lacks(Lack::Ibpb) && !plan.lacks(Lack::IbpbReturns));
        // A value in the field with CPUID.07H.00H:EDX[29] clear is not a capability.
        old.leaf7[0][3] &= !(1 << 29);
        old.arch_capabilities = IBRS_ALL;
        assert_eq!(Plan::decide(&old).spec_ctrl, Some(0));
    }

    #[test]
    fn a_processor_that_reports_nothing_gets_no_write_and_says_what_it_lacks() {
        let mut bare = Reported {
            leaf0: AMD,
            leaf1: [signature(0x0F, 0x6B), 0],
            ..Reported::default()
        };
        let plan = Plan::decide(&bare);
        assert_eq!(plan.spec_ctrl, None);
        assert!(!plan.automatic_ibrs && !plan.ibpb);
        // AMD's family 0FH always serializes LFENCE and has no register for it.
        assert_eq!(plan.lfence, Lfence::Barrier);
        assert_eq!(
            plan.to_string(),
            "on: nothing; lookups: mask; not offered: enhanced or automatic IBRS, IBPB, \
             branch isolation between sibling threads; TSA: open to nothing"
        );
        // A maker no document read speaks for: the fence, and an LFENCE nobody vouches for.
        bare.leaf0 = [0; 4];
        let plan = Plan::decide(&bare);
        assert_eq!((plan.form, plan.lfence), (Form::Fence, Lfence::Unknown));
        assert!(plan.lacks(Lack::Lfence));
    }

    #[test]
    fn amd_s_lfence_is_reported_set_by_the_kernel_or_left_to_a_host() {
        // Family 17H that does not report it: the kernel sets the register's bit.
        let mut zen = amd_model_51h();
        zen.leaf1[0] = signature(0x17, 0x31);
        zen.ext21[0] &= !(1 << 2);
        let plan = Plan::decide(&zen);
        assert_eq!(plan.lfence, Lfence::KernelSets);
        assert!(plan.complete());
        assert!(plan.to_string().contains("LFENCE made a barrier"));
        // The same under a hypervisor: the register is the host's.
        zen.leaf1[1] = 1 << 31;
        let plan = Plan::decide(&zen);
        assert_eq!(plan.lfence, Lfence::Unknown);
        assert!(plan.lacks(Lack::Lfence));
        // Family 11H has no such register and always serializes.
        zen.leaf1 = [signature(0x11, 0x03), 0];
        assert_eq!(Plan::decide(&zen).lfence, Lfence::Barrier);
    }

    #[test]
    fn an_ibpb_that_leaves_return_predictions_is_named() {
        let mut zen = amd_model_51h();
        zen.ext8_ebx &= !(1 << 30);
        let plan = Plan::decide(&zen);
        assert!(plan.ibpb && plan.lacks(Lack::IbpbReturns) && !plan.lacks(Lack::Ibpb));
        // STIBP that AMD does not recommend leaving on is not set.
        zen.ext8_ebx &= !(1 << 17);
        let plan = Plan::decide(&zen);
        assert_eq!(plan.spec_ctrl, Some(0));
        assert!(plan.lacks(Lack::SiblingIsolation));
    }

    #[test]
    fn settings_follow_the_bits_whatever_the_name_says() {
        // An emulator can give one maker's name to the other's processor. Each setting still
        // follows its own bit; only the form and LFENCE follow the name, as nothing else can.
        let mut mixed = amd_model_51h();
        mixed.leaf0 = INTEL;
        let plan = Plan::decide(&mixed);
        assert!(plan.automatic_ibrs);
        assert_eq!(plan.spec_ctrl, Some(STIBP));
        assert_eq!(plan.form, Form::Fence, "Intel, family 26");
    }

    #[test]
    fn a_plan_survives_its_record() {
        let plans = [
            Plan::decide(&amd_model_51h()),
            Plan::decide(&intel(6, IBRS_ALL | RRSBA, bits(&[2, 4]))),
            Plan::decide(&intel(18, IBRS_ALL | BHI_NO, 0)),
            Plan::decide(&intel(6, 0, 0)),
            Plan::decide(&Reported::default()),
        ];
        for plan in plans {
            assert_ne!(plan.to_bits(), 0);
            assert_eq!(Plan::from_bits(plan.to_bits()), plan, "{plan}");
        }
        // The top of the processor table, which no other test uses.
        let cpu = sized_tables() - 1;
        assert_eq!(recorded(cpu), None);
        record(cpu, plans[0], true);
        assert_eq!(recorded(cpu), Some((plans[0], true)));
        record(cpu, plans[3], false);
        assert_eq!(recorded(cpu), Some((plans[3], false)));
        assert_eq!(recorded(cpu + 1), None, "past the table");
        record(cpu + 1, plans[0], true);
    }

    #[test]
    fn one_barrier_for_each_change_of_process_and_none_without() {
        let ledger = Ledger::new();
        // The first process on a processor is a change: what ran before is unknown.
        assert!(ledger.enters(7, true));
        // The same process again, as another of its threads or after kernel threads.
        assert!(!ledger.enters(7, true));
        assert!(!ledger.enters(7, true));
        assert!(ledger.enters(8, true));
        assert!(ledger.enters(7, true));
        // Process 0 is a process like any other.
        assert!(ledger.enters(0, true));
        assert!(!ledger.enters(0, true));
        assert_eq!(
            ledger.count(),
            Count {
                changes: 4,
                barriers: 4,
                resumes: 3,
            }
        );
    }

    #[test]
    fn a_processor_without_ibpb_counts_changes_and_issues_nothing() {
        let ledger = Ledger::new();
        assert!(!ledger.enters(1, false));
        assert!(!ledger.enters(2, false));
        assert!(!ledger.enters(2, false));
        assert_eq!(
            ledger.count(),
            Count {
                changes: 2,
                barriers: 0,
                resumes: 1,
            }
        );
        // A processor that recorded nothing has not said it has the command.
        let cpu = sized_tables() - 2;
        assert!(!enters(cpu, 1));
        assert_eq!(count(cpu).barriers, 0);
        record(cpu, Plan::decide(&amd_model_51h()), true);
        assert!(enters(cpu, 2));
        assert!(!enters(cpu, 2));
        assert_eq!(count(cpu).barriers, 1);
        assert_eq!(count(cpu + 2), Count::default(), "past the table");
    }

    /// This module's tables sized for a test machine of 64 processors, once for every test
    /// (ADR-0008 Amendment 1, D5: host tests keep small fixed machines of their own). Returns 64.
    fn sized_tables() -> usize {
        const TEST_MACHINE: usize = 64;
        // Once for every test: a table is sized once, and a second sizing that ran beside the
        // first would see it sized before its slice is published.
        static SIZED: std::sync::Once = std::sync::Once::new();
        SIZED.call_once(|| {
            let _ = RECORDS.size(TEST_MACHINE);
            let _ = LEDGERS.size(TEST_MACHINE);
        });
        assert_eq!(
            (RECORDS.indexes(), LEDGERS.indexes()),
            (TEST_MACHINE, TEST_MACHINE)
        );
        TEST_MACHINE
    }

    /// AMD's processor of `family` with Fn8000_0021's `ecx` and `eax`, and nothing else.
    fn amd_tsa(family: u32, ecx: u32, eax: u32) -> Reported {
        Reported {
            leaf0: AMD,
            leaf1: [signature(family, 0x02), 0],
            ext21: [eax, 0, ecx, 0],
            ..Reported::default()
        }
    }

    #[test]
    fn tsa_follows_amd_s_bits_and_its_two_rules_by_family() {
        let all = Tsa::SQ | Tsa::L1 | Tsa::FILL;
        // Family 1AH: each bit that is clear leaves its variant open.
        for (ecx, open) in [
            (0, all),
            (TSA_SQ_NO, Tsa::L1 | Tsa::FILL),
            (TSA_L1_NO, Tsa::SQ | Tsa::FILL),
            (TSA_FILL_NO, Tsa::SQ | Tsa::L1),
            (TSA_SQ_NO | TSA_L1_NO | TSA_FILL_NO, 0),
        ] {
            for eax in [0, VERW_CLEAR] {
                let plan = Plan::decide(&amd_tsa(0x1A, ecx, eax));
                assert_eq!(plan.tsa.open(), open);
                assert_eq!(plan.tsa.verw(), open != 0);
                assert_eq!(plan.tsa.mitigated(), open == 0 || eax != 0);
                assert_eq!(plan.lacks(Lack::VerwClear), open != 0 && eax == 0);
            }
        }
        // Family 19H is not open to TSA-FILL, whatever TSA_FILL_NO says, and never reports
        // VERW_CLEAR: VERW all the same, and never called mitigated.
        let plan = Plan::decide(&amd_tsa(0x19, 0, 0));
        assert_eq!(plan.tsa.open(), Tsa::SQ | Tsa::L1);
        assert!(plan.tsa.verw() && !plan.tsa.mitigated() && plan.lacks(Lack::VerwClear));
        // Older families are not affected though they set no bit; nor is any other maker.
        for reported in [
            amd_tsa(0x17, 0, 0),
            amd_tsa(0x18, 0, 0),
            intel(6, 0, 0),
            intel(18, 0, 0),
        ] {
            let plan = Plan::decide(&reported);
            assert_eq!(plan.tsa.open(), 0);
            assert!(!plan.tsa.verw() && plan.tsa.mitigated() && !plan.lacks(Lack::VerwClear));
        }
        let mut other = amd_tsa(0x1A, 0, 0);
        other.leaf0 = [0; 4];
        assert_eq!(Plan::decide(&other).tsa.open(), 0);
    }

    #[test]
    fn only_the_boot_processor_lets_the_word_skip_verw() {
        let open = Plan::decide(&amd_tsa(0x1A, 0, VERW_CLEAR)).tsa;
        let closed = Plan::decide(&amd_tsa(0x1A, TSA_SQ_NO | TSA_L1_NO | TSA_FILL_NO, 0)).tsa;
        assert_eq!(open.update(true), Word::Store(1));
        assert_eq!(open.update(false), Word::SetExecute);
        assert_eq!(closed.update(true), Word::Store(0));
        // Another processor that needs nothing stores nothing.
        assert_eq!(closed.update(false), Word::Leave);
    }

    /// The word as the processors leave it: the boot processor's update first, then the others'
    /// in `order`, each applied as `cpu::apply` applies it.
    fn word_after(boot: Tsa, others: &[Tsa]) -> u8 {
        let apply = |word: u8, update| match update {
            Word::Store(value) => value,
            Word::SetExecute => word | 1,
            Word::Leave => word,
        };
        let first = apply(1, boot.update(true));
        others
            .iter()
            .fold(first, |word, tsa| apply(word, tsa.update(false)))
    }

    #[test]
    fn once_any_processor_needs_verw_the_word_stays_execute() {
        let open = Plan::decide(&amd_tsa(0x1A, 0, VERW_CLEAR)).tsa;
        let closed = Plan::decide(&amd_tsa(0x1A, TSA_SQ_NO | TSA_L1_NO | TSA_FILL_NO, 0)).tsa;
        // Every order of up to three other processors, after either boot processor.
        for boot in [open, closed] {
            for count in 0..=3usize {
                for mask in 0..(1u32 << count) {
                    let others: alloc::vec::Vec<Tsa> = (0..count)
                        .map(|i| if mask & (1 << i) != 0 { open } else { closed })
                        .collect();
                    let needs = boot.verw() || others.iter().any(|t| t.verw());
                    assert_eq!(
                        word_after(boot, &others),
                        u8::from(needs),
                        "{boot:?} {others:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn tsa_survives_its_record() {
        for (ecx, eax) in [
            (0, 0),
            (0, VERW_CLEAR),
            (TSA_SQ_NO, 0),
            (TSA_FILL_NO, VERW_CLEAR),
        ] {
            for family in [0x19, 0x1A] {
                for hosted in [false, true] {
                    let plan = Plan::decide(&tsa_line(family, hosted, ecx, eax));
                    assert_eq!(Plan::from_bits(plan.to_bits()), plan);
                }
            }
        }
    }

    /// AMD's family `family`, under a hypervisor if `hosted` (CPUID.01H:ECX[31]).
    fn tsa_line(family: u32, hosted: bool, ecx: u32, eax: u32) -> Reported {
        let mut reported = amd_tsa(family, ecx, eax);
        if hosted {
            reported.leaf1[1] = 1 << 31;
        }
        reported
    }

    /// The boot line of `reported`'s plan, as the kernel prints it: from its record.
    fn line_of(reported: &Reported) -> String {
        Plan::from_bits(Plan::decide(reported).to_bits()).to_string()
    }

    /// What the kernel does about TSA, and its verdict, which the hypervisor bit must not change
    /// (TASKS item 292). The bit changes other facts of the plan already, such as LFENCE's.
    fn does(reported: &Reported) -> (u8, bool, bool, Word, Word, bool) {
        let plan = Plan::decide(reported);
        let tsa = plan.tsa;
        let lacks = plan.lacks(Lack::VerwClear);
        (
            tsa.open(),
            tsa.verw(),
            tsa.mitigated(),
            tsa.update(true),
            tsa.update(false),
            lacks,
        )
    }

    const CANNOT_BE_CONFIRMED: &str = ", VERW_CLEAR not reported: cannot be confirmed, as the \
        hypervisor may hide the bit; VERW executed all the same; if the host lacks AMD's \
        microcode, the remedy is the host's";
    const NOT_MITIGATED: &str = ", VERW_CLEAR not reported: NOT mitigated, VERW executed all the \
        same; the remedy is the machine's firmware or AMD's microcode, or under a hypervisor its \
        host";
    const REPORTED: &str = ", VERW_CLEAR reported: VERW at each return to ring 3, at each exit of \
        an NMI or a machine check, and before idle";
    const NEVER: &str = ", VERW_CLEAR not reported: NOT mitigated, VERW executed all the same; \
        family 19H never reports it, so no update changes this, and the family is outside the \
        declared scope";

    #[test]
    fn tsa_on_family_1ah_under_a_hypervisor_without_the_bit_cannot_be_confirmed() {
        // A guest cannot tell a host without AMD's microcode from a hypervisor that hides
        // VERW_CLEAR (the Chief Researcher's ledger of 2026-12-05, §5): only "not reported".
        for ecx in [0, TSA_SQ_NO, TSA_FILL_NO] {
            let guest = tsa_line(0x1A, true, ecx, 0);
            let line = line_of(&guest);
            assert!(line.ends_with(CANNOT_BE_CONFIRMED), "{line}");
            assert!(!line.contains("NOT mitigated"), "{line}");
            // Only the words differ: the kernel does what it does on bare metal.
            assert_eq!(does(&guest), does(&tsa_line(0x1A, false, ecx, 0)));
            assert!(Plan::decide(&guest).tsa.verw() && !Plan::decide(&guest).tsa.mitigated());
        }
    }

    #[test]
    fn tsa_on_family_1ah_on_bare_metal_without_the_bit_is_not_mitigated() {
        for ecx in [0, TSA_SQ_NO, TSA_FILL_NO] {
            let line = line_of(&tsa_line(0x1A, false, ecx, 0));
            assert!(line.ends_with(NOT_MITIGATED), "{line}");
        }
    }

    #[test]
    fn tsa_on_family_1ah_with_the_bit_is_the_same_under_a_hypervisor() {
        for hosted in [false, true] {
            let reported = tsa_line(0x1A, hosted, 0, VERW_CLEAR);
            let line = line_of(&reported);
            assert!(line.ends_with(REPORTED), "{line}");
            assert_eq!(
                does(&reported),
                does(&tsa_line(0x1A, !hosted, 0, VERW_CLEAR))
            );
        }
        // Open to nothing: nothing to confirm, hypervisor or not.
        let all = TSA_SQ_NO | TSA_L1_NO | TSA_FILL_NO;
        for hosted in [false, true] {
            let line = line_of(&tsa_line(0x1A, hosted, all, 0));
            assert!(line.ends_with("; TSA: open to nothing"), "{line}");
        }
    }

    #[test]
    fn tsa_on_family_19h_keeps_condition_g_under_a_hypervisor() {
        for hosted in [false, true] {
            let reported = tsa_line(0x19, hosted, 0, 0);
            let line = line_of(&reported);
            assert!(line.ends_with(NEVER), "{line}");
            assert_eq!(does(&reported), does(&tsa_line(0x19, !hosted, 0, 0)));
        }
    }
}
