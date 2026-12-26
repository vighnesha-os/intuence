//! What a failed boot proof means for the boot (ADR-0013).
//!
//! Every proof the kernel runs at boot has a row in the table below, which says what its
//! failure means on a real machine:
//!
//! - [`Consequence::Refuse`]: the kernel stops. Nothing can run without what the proof covers,
//!   or it covers a P0 property and a correct kernel cannot fail it through timing, load or a
//!   difference between machines.
//! - [`Consequence::Withdraw`]: the boot goes on without one capability, which is withheld at
//!   the point where it would be used (`DeviceDma::attach`, for instance).
//! - [`Consequence::Report`]: the boot goes on and says so. Nothing relies on the result yet,
//!   or the proof can fail on a correct kernel.
//!
//! The table is the policy, and a test pins it: changing a row means changing the ADR.
//! `kernel_main` records each result in a [`Tally`], stops when the tally says to, and prints
//! the tally's verdict before it halts.

use core::fmt::{self, Write};

use crate::quota::{NeverEnough, Shortfall};
use crate::report::PREFIX;

/// What failing a proof means for the rest of the boot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consequence {
    /// The kernel stops: the proof covers something it must not run without.
    Refuse,
    /// The boot goes on without a capability; the text says what is gone.
    Withdraw(&'static str),
    /// The boot goes on; nothing relies on the proof's result.
    Report,
}

use Consequence::{Refuse, Report, Withdraw};

/// Generates [`Proof`] from one table, so a new proof cannot be added without saying what its
/// failure means, and [`Proof::ALL`] cannot leave one out.
macro_rules! proofs {
    ($($variant:ident $name:literal => $consequence:expr;)+) => {
        /// The proofs a boot runs, in the order it runs them.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Proof {
            $($variant,)+
        }

        impl Proof {
            /// Every proof, in boot order.
            pub const ALL: &'static [Proof] = &[$(Proof::$variant,)+];

            /// The proof's name, as the boot's last lines give it.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Proof::$variant => $name,)+
                }
            }

            /// What its failure means for the rest of the boot (ADR-0013).
            #[must_use]
            pub const fn consequence(self) -> Consequence {
                match self {
                    $(Proof::$variant => $consequence,)+
                }
            }
        }
    };
}

proofs! {
    // The kernel's own memory: everything after them runs on these.
    Backtrace "frame-pointer backtrace" => Report;
    PageTables "kernel page tables" => Refuse;
    FrameAllocator "frame allocator" => Refuse;
    BusMasterQuiesce "bus-master quiesce" => Withdraw("no device drivers");
    Heap "kernel heap" => Refuse;
    // The time base and interrupts.
    ApicTimer "APIC timer" => Refuse;
    BusMastersSettled "bus transactions settled" => Report;
    NmiDelivery "NMI delivery" => Report;
    NmiStack "NMI stack" => Refuse;
    Clocks "clock sources" => Report;
    IoApic "I/O APIC routing" => Report;
    // Processors and what the firmware says about them.
    Iommu "IOMMU bring-up" => Withdraw("no device drivers");
    Processors "application processors" => Withdraw("fewer processors");
    CpuState "per-processor control state" => Refuse;
    FpuFormat "FPU format" => Withdraw("thread moves to or from that processor");
    SpeculationControls "speculation controls" => Report;
    Nospec "index and address clamps" => Refuse;
    BootSteps "boot steps run once" => Refuse;
    Topology "CPU topology" => Report;
    Numa "NUMA affinities" => Report;
    NumaDistances "NUMA distances" => Report;
    Domains "scheduling domains" => Report;
    AcpiTables "ACPI tables" => Report;
    MeasuredStackBoot "measured stack at boot" => Report;
    AmlInterpreter "AML interpreter" => Report;
    Random "random-number generator" => Withdraw("no randomness");
    // Threads, and what runs in ring 3.
    Preemption "preemption" => Refuse;
    Fairness "scheduler fairness" => Report;
    Weights "scheduler weights" => Report;
    SimdState "SIMD state across switches" => Refuse;
    ThreadLifecycle "thread lifecycle" => Report;
    SpawnRefusal "refused spawns" => Report;
    UserIsolation "ring-3 isolation" => Refuse;
    TscConsistency "TSC consistency" => Report;
    ClockMonotonic "monotonic clock" => Report;
    ConsoleLines "concurrent console" => Report;
    Tlb "TLB shootdown" => Refuse;
    WaitQueues "wait queues" => Refuse;
    WaitTiming "wait timing" => Report;
    Ipc "IPC and handles" => Refuse;
    Objects "process and thread objects" => Refuse;
    KernelHalf "kernel half fixed at boot" => Refuse;
    AddressSpaces "live address spaces" => Refuse;
    Identity "a message's writer" => Refuse;
    Launch "process start" => Refuse;
    RustProgram "a Rust program in ring 3" => Refuse;
    CorePin "system.core and the call pin" => Refuse;
    EntryFlags "the flags at a thread's entry" => Refuse;
    Directory "the service directory" => Refuse;
    Memory "memory objects" => Refuse;
    EventsPorts "events and ports" => Refuse;
    UserClock "the clock as ring 3 reads it" => Report;
    // The image the boot loader verified, mapped page by page (ADR-0005 K5, K6; TASKS items 244, 245).
    SealedImage "sealed image" => Withdraw("no image is executable");
    Stacks "kernel stacks" => Refuse;
    ThreadsReaped "thread reaping" => Report;
    MeasuredStackThread "measured stack in a thread" => Report;
    KernelBound "the kernel-wide bound" => Refuse;
    // Moves between processors (ADR-0020 S6, S20, S23; TASKS item 96), after every proof above.
    // Since TASKS item 100 those proofs' user threads may move too, but for the ones each names
    // pinned.
    MigrationIntegrity "thread migration: integrity" => Refuse;
    MigrationDelivery "thread migration: delivery" => Withdraw("no thread moves");
    // What the idle pull, the idle kick and the ask do with threads declared for balancing
    // (ADR-0020 S7, Amendment 1; TASKS item 98, the ruling R2): after the migration proofs.
    LoadBalancing "load balancing" => Report;
    // Hard affinity (ADR-0020 S11, S23; TASKS item 100): no thread of the proof switched in outside
    // its hard affinity, directed moves into a new one, the movers' refusals.
    Affinity "affinity" => Refuse;
    // Classes and levels (ADR-0020 S12, S13; TASKS item 102): B23's case by its structure, a
    // Background thread's share, a move, and a class above the ceiling refused.
    Classes "scheduling classes" => Report;
    // CPU accounting (ADR-0020 S14; TASKS item 103): every processor's stretches charged once, a
    // thread's wait the other's run, switches by their kind, moves counted; B25 as a trend.
    CpuAccounting "CPU accounting" => Report;
    // The display, lent to programs in ring 3 (ADR-0021 G1 to G3; TASKS item 239): after the proofs
    // above, whose lines the screen loses when it is lent.
    Display "display" => Withdraw("the display is never lent");
    // The first frame a program draws on the screen (ADR-0021 G2, G4, G5; TASKS item 240): it needs
    // a display that can be lent, and a generator to be launched.
    FirstFrame "first frame" => Withdraw("the display is never lent");
    Ibpb "IBPB at each change of process" => Refuse;
    // The example programs of `sdk/examples/` (TASKS item 256): what they show is refused a boot
    // for by "ring-3 isolation" and "IPC and handles".
    IsolationExample "the isolation example" => Report;
    MessagesExample "the messages example" => Report;
    HardwareCapacity "hardware capacity" => Report;
    // The keyboard (ADR-0022; TASKS item 289, K3): the controller's bring-up, then its interrupt,
    // its thread and a program that reads its keys, while the boot processor still runs threads.
    I8042 "i8042" => Report;
    Keyboard "keyboard" => Withdraw("the keyboard is never lent");
    // Devices.
    Pcie "PCIe enumeration" => Withdraw("no device drivers");
    BusMastersQuiet "bus masters quiet" => Withdraw("no device drivers");
    Nvme "NVMe" => Withdraw("no storage");
    NetworkCard "network card" => Report;
    IommuDevices "IOMMU proofs through NVMe" => Report;
    IoApicRemapped "remapped I/O APIC" => Report;
    BusMastering "bus mastering after the drivers" => Report;
    // Libraries, on the heap.
    Vfs "VFS" => Report;
    Initramfs "initramfs" => Report;
    Raster "rasterizer" => Report;
    Net "network packets" => Report;
    Tcp "TCP" => Report;
    TimerQueue "timer queue" => Report;
    Sysfs "/sys" => Report;
    ConsoleUartSections "console UART sections" => Report;
    ConsoleSections "console screen sections" => Report;
}

// A proof's bit in the tally's two words: 128 proofs at most.
const _: () = assert!(Proof::ALL.len() <= u128::BITS as usize);

/// The words that say a proof ran and could not be measured (TASKS item 278): the boot verdict's list of such
/// proofs, the timed waits' line and the alpha's record have them. Only the timed-wait proof can come to it,
/// under a hypervisor, in a boot that showed by another measure that its host was slow. It is never a pass.
/// `cargo xtask`'s gating boots fail on these words; only its `package-test` lets them pass, and only where the
/// record has such a sign as well.
pub const NOT_MEASURED: &str = "not measured";

/// The words that say a proof ran and could not check what it is for (TASKS item 288; ADR-0013 Amendment 5, owner
/// item 496): the boot verdict's list of such proofs and the proof's own line have them. Two proofs can come to it: the
/// network card's, when a DHCP reply showed that the network is not QEMU's own, and the keyboard's, when somebody
/// pressed keys in every one of its tries (TASKS item 429; ADR-0013 Amendment 7). It is never a pass, and never
/// a failure. `cargo xtask` fails every boot of its default scenario on these words; only the boots that put the card
/// on another network, or that type during the keyboard's proof, expect them.
pub const NOT_CHECKED: &str = "not checked";

/// How the line begins that a run of checks writes before it starts (TASKS item 264). The names of the checks that the
/// run decides follow, as the verdict and the alpha's last page give them, in the table's order and joined by
/// [`BEGINS_BETWEEN`].
pub const BEGINS: &str = "intuence-kernel: begins: ";

/// What stands between two names of one begin line ([`BEGINS`]). No check's name has it.
pub const BEGINS_BETWEEN: &str = "; ";

/// Writes the line that says `proofs` begin, which one run decides together (TASKS item 264). It is written before the
/// run's work, and so before any clock of it starts, which leaves every figure the run measures as it was. A check
/// that never ends is then the last one that the record names.
pub fn begins(out: &mut impl Write, proofs: &[Proof]) {
    let _ = writeln!(out, "{BEGINS}{}", Names(proofs));
}

/// Names of checks, joined by [`BEGINS_BETWEEN`].
struct Names<'a>(&'a [Proof]);

impl fmt::Display for Names<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut between = "";
        for proof in self.0 {
            write!(f, "{between}{}", proof.name())?;
            between = BEGINS_BETWEEN;
        }
        Ok(())
    }
}

/// How the line begins that says, as the root is sized, that the checks will have too little memory (TASKS item 264).
/// The start files look for it.
pub const SHORT_MEMORY: &str = "intuence-kernel: memory: too little for the checks: ";

/// How the boot's last word on memory begins, where it had too little for its checks ([`write_short_memory`],
/// [`write_never_enough`]).
pub const TOO_LITTLE_MEMORY: &str = "intuence-kernel: too little memory: ";

/// What stands between that line's two figures where the boot stopped before it had sized its root: the first is all the
/// memory it could ever use ([`write_never_enough`]; TASKS item 424). The start files tell the line's two forms apart by
/// it.
pub const TOO_LITTLE_AT_MOST: &str = " MiB at most, and the checks need ";

/// What stands between them where the root was sized: the first is what was free as the checks began
/// ([`write_short_memory`]; TASKS item 424).
pub const TOO_LITTLE_FREE: &str = " MiB free as the checks began, and they need ";

/// Writes the line that says, as the root is sized, that the checks will have too little memory: what was free, and what
/// they need.
///
/// # Errors
///
/// What `out` returns.
pub fn write_short_memory_early(out: &mut impl Write, short: Shortfall) -> fmt::Result {
    writeln!(
        out,
        "{SHORT_MEMORY}{} MiB free as they begin, and they need {} MiB",
        short.free_mib(),
        Shortfall::need_mib()
    )
}

/// Writes the boot's last word on memory, after its refusal or its verdict: only where it had too little for its checks
/// (`short`) and `failed`, which is that the boot stopped, or that a check failed that this machine does not expect, a
/// failure without the alpha's mark "(expected here)" (TASKS item 264; the coordinating session's ruling on M2,
/// 2026-12-11). Where every check passed, or only expected ones failed, the line written as the root was sized says it
/// alone.
///
/// # Errors
///
/// What `out` returns.
pub fn write_short_memory(
    out: &mut impl Write,
    short: Option<Shortfall>,
    failed: bool,
) -> fmt::Result {
    match short {
        Some(short) if failed => writeln!(
            out,
            "{TOO_LITTLE_MEMORY}{}{TOO_LITTLE_FREE}{} MiB",
            short.free_mib(),
            Shortfall::need_mib()
        ),
        _ => Ok(()),
    }
}

/// Writes the last word on memory of a boot that stopped before its root was sized, on a machine that can never have
/// enough for the checks: the most it could use, and what they need (TASKS item 424).
///
/// # Errors
///
/// What `out` returns.
pub fn write_never_enough(out: &mut impl Write, never: NeverEnough) -> fmt::Result {
    writeln!(
        out,
        "{TOO_LITTLE_MEMORY}{}{TOO_LITTLE_AT_MOST}{} MiB",
        never.most_mib(),
        Shortfall::need_mib()
    )
}

/// Writes the last word on memory of a boot that stops, after its refusal: one line at most (TASKS item 424). What was
/// free as the checks began comes first, where the root was sized with too little (`short`). Before then nobody knows
/// that figure, and the line says what the machine could have at most, if that is never enough (`never`). A root that
/// was sized with enough leaves neither, since what is free is never more than the most there can be.
///
/// # Errors
///
/// What `out` returns.
pub fn write_memory_at_a_stop(
    out: &mut impl Write,
    short: Option<Shortfall>,
    never: Option<NeverEnough>,
) -> fmt::Result {
    match (short, never) {
        (Some(_), _) => write_short_memory(out, short, true),
        (None, Some(never)) => write_never_enough(out, never),
        (None, None) => Ok(()),
    }
}

/// Which proofs have run, which of them failed, which could not be measured, and which could not check what they are
/// for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    ran: u128,
    failed: u128,
    unmeasured: u128,
    unchecked: u128,
}

impl Tally {
    /// A boot that has run no proof yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            ran: 0,
            failed: 0,
            unmeasured: 0,
            unchecked: 0,
        }
    }

    /// Records that `proof` ran, and whether it passed. A failure stays recorded.
    pub fn record(&mut self, proof: Proof, passed: bool) {
        let bit = 1u128 << (proof as u32);
        self.ran |= bit;
        if !passed {
            self.failed |= bit;
        }
        // The alpha's first page has a dot or an X for it (TASKS item 255).
        #[cfg(intuence_alpha)]
        crate::alpha::recorded(*self);
    }

    /// Records that `proof` ran and could not be measured ([`NOT_MEASURED`]): neither a pass nor a failure. A
    /// failure recorded for it stays one.
    pub fn record_unmeasured(&mut self, proof: Proof) {
        let bit = 1u128 << (proof as u32);
        self.ran |= bit;
        self.unmeasured |= bit;
        // The alpha's first page has a mark of its own for it (TASKS item 278).
        #[cfg(intuence_alpha)]
        crate::alpha::recorded(*self);
    }

    /// Records that `proof` ran and could not check what it is for ([`NOT_CHECKED`]): neither a pass nor a failure.
    /// A failure recorded for it stays one.
    pub fn record_unchecked(&mut self, proof: Proof) {
        let bit = 1u128 << (proof as u32);
        self.ran |= bit;
        self.unchecked |= bit;
        #[cfg(intuence_alpha)]
        crate::alpha::recorded(*self);
    }

    /// Whether `proof` ran, and passed.
    #[must_use]
    pub const fn passed(self, proof: Proof) -> bool {
        let bit = 1u128 << (proof as u32);
        self.ran & bit != 0 && (self.failed | self.unmeasured | self.unchecked) & bit == 0
    }

    /// Whether `proof` ran and could not be measured, and did not fail.
    #[must_use]
    pub const fn unmeasured(self, proof: Proof) -> bool {
        let bit = 1u128 << (proof as u32);
        self.unmeasured & !self.failed & bit != 0
    }

    /// The proofs that could not be measured, in boot order.
    pub(crate) fn unmeasured_ones(self) -> impl Iterator<Item = Proof> {
        Proof::ALL
            .iter()
            .copied()
            .filter(move |&p| self.unmeasured(p))
    }

    /// Whether `proof` ran and could not check what it is for, and neither failed nor was left not measured.
    #[must_use]
    pub const fn unchecked(self, proof: Proof) -> bool {
        let bit = 1u128 << (proof as u32);
        self.unchecked & !self.unmeasured & !self.failed & bit != 0
    }

    /// The proofs that could not check what they are for, in boot order.
    pub(crate) fn unchecked_ones(self) -> impl Iterator<Item = Proof> {
        Proof::ALL
            .iter()
            .copied()
            .filter(move |&p| self.unchecked(p))
    }

    /// Whether `proof` ran, whatever it found.
    #[must_use]
    pub const fn ran(self, proof: Proof) -> bool {
        self.ran & (1u128 << (proof as u32)) != 0
    }

    /// The proofs that have failed, in boot order.
    pub(crate) fn failures(self) -> impl Iterator<Item = Proof> {
        Proof::ALL
            .iter()
            .copied()
            .filter(move |&p| self.failed & (1u128 << (p as u32)) != 0)
    }

    /// The failed proofs whose failure stops the boot, in boot order.
    fn refusals(self) -> impl Iterator<Item = Proof> {
        self.failures()
            .filter(|p| p.consequence() == Consequence::Refuse)
    }

    /// Whether a recorded failure means the kernel must stop.
    #[must_use]
    pub fn must_stop(self) -> bool {
        self.refusals().next().is_some()
    }

    /// Prints why the kernel is stopping: the line a real machine's operator reads last.
    pub fn write_refusal<W: Write>(self, out: &mut W) -> fmt::Result {
        write!(out, "{PREFIX}boot refused: ")?;
        let mut count = 0;
        for proof in self.refusals() {
            if count != 0 {
                out.write_str(", ")?;
            }
            out.write_str(proof.name())?;
            count += 1;
        }
        let what = if count == 1 { "it" } else { "them" };
        writeln!(
            out,
            " failed; the kernel stops rather than run without {what} (ADR-0013)"
        )
    }

    /// Prints what the boot's proofs found, after the last of them. It claims only what the
    /// tally recorded.
    ///
    /// The proofs that could not be measured are listed before the failed ones, and those that could not check what
    /// they are for between the two, so that the failed are still all that follows "failed: ". A proof recorded as
    /// both is counted once, as not measured.
    pub fn write_verdict<W: Write>(self, out: &mut W) -> fmt::Result {
        let ran = self.ran.count_ones();
        let failed = self.failed.count_ones();
        let unmeasured = (self.unmeasured & !self.failed).count_ones();
        let unchecked = (self.unchecked & !self.unmeasured & !self.failed).count_ones();
        let skipped = Proof::ALL.len() as u32 - ran;
        write!(out, "{PREFIX}boot verdict: ")?;
        if failed != 0 || skipped != 0 || unmeasured != 0 || unchecked != 0 {
            out.write_str("degraded: ")?;
        }
        write!(
            out,
            "{} of {ran} proofs passed",
            ran - failed - unmeasured - unchecked
        )?;
        if skipped != 0 {
            write!(out, "; {skipped} did not run")?;
        }
        write_list(out, NOT_MEASURED, self.unmeasured_ones())?;
        write_list(out, NOT_CHECKED, self.unchecked_ones())?;
        if failed != 0 {
            out.write_str("; failed: ")?;
            for (i, proof) in self.failures().enumerate() {
                if i != 0 {
                    out.write_str(", ")?;
                }
                out.write_str(proof.name())?;
                if let Consequence::Withdraw(what) = proof.consequence() {
                    write!(out, " ({what})")?;
                }
            }
        }
        writeln!(out)
    }
}

/// "; `words`: " and the names of `proofs`, if there is any.
fn write_list<W: Write>(
    out: &mut W,
    words: &str,
    proofs: impl Iterator<Item = Proof>,
) -> fmt::Result {
    for (i, proof) in proofs.enumerate() {
        if i == 0 {
            write!(out, "; {words}: ")?;
        } else {
            out.write_str(", ")?;
        }
        out.write_str(proof.name())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;

    #[test]
    fn a_begin_line_names_its_checks_in_the_order_given() {
        let mut out = String::new();
        begins(&mut out, &[Proof::Nvme]);
        begins(&mut out, &[Proof::Preemption, Proof::Fairness]);
        assert_eq!(
            out,
            "intuence-kernel: begins: NVMe\nintuence-kernel: begins: preemption; scheduler fairness\n"
        );
        assert!(
            Proof::ALL
                .iter()
                .all(|proof| !proof.name().contains(BEGINS_BETWEEN))
        );
    }

    /// M2 of TASKS item 264: the last word on memory comes only where the boot had too little and it stopped or a check
    /// failed that is not expected. Below the need otherwise, the early line says it alone.
    #[test]
    fn the_last_word_on_memory_comes_only_with_a_failure() {
        let short = Shortfall::of(79 << 20);
        let last = |short, failed| {
            let mut out = String::new();
            write_short_memory(&mut out, short, failed).unwrap();
            out
        };
        let need = Shortfall::need_mib();
        assert_eq!(
            last(short, true),
            alloc::format!(
                "intuence-kernel: too little memory: 79 MiB free as the checks began, and they need {need} MiB\n"
            )
        );
        assert_eq!(last(short, false), "");
        assert_eq!(last(None, true), "");
        assert_eq!(last(Shortfall::of(crate::quota::CHECKS_NEED), true), "");
        let mut early = String::new();
        write_short_memory_early(&mut early, short.unwrap()).unwrap();
        assert_eq!(
            early,
            alloc::format!(
                "intuence-kernel: memory: too little for the checks: 79 MiB free as they begin, and they need {need} MiB\n"
            )
        );
    }

    /// TASKS item 424: a boot that stops says one thing of its memory at most. The later figure comes first, and the
    /// most there can be where nobody knows the later one yet. The start files read both lines, so each is pinned
    /// letter for letter, and neither has the words that they know the other by.
    #[test]
    fn a_boot_that_stops_says_one_thing_of_its_memory_at_most() {
        let last = |short, never| {
            let mut out = String::new();
            write_memory_at_a_stop(&mut out, short, never).unwrap();
            out
        };
        let (short, never) = (Shortfall::of(47 << 20), NeverEnough::of((50 << 20) + 4096));
        assert!(short.is_some() && never.is_some());
        let need = Shortfall::need_mib();
        let later = alloc::format!(
            "intuence-kernel: too little memory: 47 MiB free as the checks began, and they need {need} MiB\n"
        );
        let early = alloc::format!(
            "intuence-kernel: too little memory: 50 MiB at most, and the checks need {need} MiB\n"
        );
        assert_eq!(last(short, never), later);
        assert_eq!(last(short, None), later);
        assert_eq!(last(None, never), early);
        assert_eq!(last(None, None), "");
        for (line, own, other) in [
            (&later, TOO_LITTLE_FREE, TOO_LITTLE_AT_MOST),
            (&early, TOO_LITTLE_AT_MOST, TOO_LITTLE_FREE),
        ] {
            assert!(line.starts_with(TOO_LITTLE_MEMORY), "{line}");
            assert!(line.contains(own) && !line.contains(other), "{line}");
        }
    }

    /// Every proof whose failure stops the boot (ADR-0013 R1). Changing this list changes
    /// what a real machine does: change the ADR with it.
    const REFUSING: [Proof; 30] = [
        Proof::PageTables,
        Proof::FrameAllocator,
        Proof::Heap,
        Proof::ApicTimer,
        Proof::NmiStack,
        Proof::CpuState,
        Proof::Nospec,
        Proof::BootSteps,
        Proof::Preemption,
        Proof::SimdState,
        Proof::UserIsolation,
        Proof::Tlb,
        Proof::WaitQueues,
        Proof::Ipc,
        Proof::Objects,
        Proof::KernelHalf,
        Proof::AddressSpaces,
        Proof::Identity,
        Proof::Launch,
        Proof::RustProgram,
        Proof::CorePin,
        Proof::EntryFlags,
        Proof::Directory,
        Proof::Memory,
        Proof::EventsPorts,
        Proof::Stacks,
        Proof::KernelBound,
        Proof::MigrationIntegrity,
        Proof::Affinity,
        Proof::Ibpb,
    ];

    /// Every proof whose failure withholds a capability (ADR-0013 R2, Amendment 1).
    const WITHDRAWING: [Proof; 13] = [
        Proof::BusMasterQuiesce,
        Proof::Iommu,
        Proof::Processors,
        Proof::FpuFormat,
        Proof::Random,
        Proof::SealedImage,
        Proof::MigrationDelivery,
        Proof::Display,
        Proof::Keyboard,
        Proof::FirstFrame,
        Proof::Pcie,
        Proof::BusMastersQuiet,
        Proof::Nvme,
    ];

    fn passed_all() -> Tally {
        let mut tally = Tally::new();
        for &proof in Proof::ALL {
            tally.record(proof, true);
        }
        tally
    }

    fn verdict(tally: Tally) -> String {
        let mut out = String::new();
        tally.write_verdict(&mut out).unwrap();
        out
    }

    fn refusal(tally: Tally) -> String {
        let mut out = String::new();
        tally.write_refusal(&mut out).unwrap();
        out
    }

    #[test]
    fn the_table_has_one_row_per_proof_in_order() {
        assert_eq!(Proof::ALL.len(), 87);
        for (i, &proof) in Proof::ALL.iter().enumerate() {
            assert_eq!(proof as usize, i, "{proof:?} is out of order");
            assert!(!proof.name().is_empty(), "{proof:?} has no name");
        }
        let names: std::collections::BTreeSet<_> = Proof::ALL.iter().map(|p| p.name()).collect();
        assert_eq!(names.len(), Proof::ALL.len(), "two proofs share a name");
        // ADR-0022 I4 (TASKS item 427): the two checks that lend the screen without the keyboard come before the
        // keyboard starts, so no secure attention key can end one of their loans.
        for lends in [Proof::Display, Proof::FirstFrame] {
            assert!(
                (lends as usize) < Proof::I8042 as usize,
                "{lends:?} lends the screen once the keyboard is up"
            );
        }
    }

    #[test]
    fn the_policy_is_exactly_the_adr() {
        for &proof in Proof::ALL {
            let refuses = proof.consequence() == Consequence::Refuse;
            assert_eq!(refuses, REFUSING.contains(&proof), "{proof:?}");
            let withdraws = matches!(proof.consequence(), Consequence::Withdraw(_));
            assert_eq!(withdraws, WITHDRAWING.contains(&proof), "{proof:?}");
        }
        for p in [
            Proof::BusMasterQuiesce,
            Proof::Iommu,
            Proof::Pcie,
            Proof::BusMastersQuiet,
        ] {
            assert_eq!(p.consequence(), Consequence::Withdraw("no device drivers"));
        }
        assert_eq!(
            Proof::Nvme.consequence(),
            Consequence::Withdraw("no storage")
        );
        assert_eq!(
            Proof::Processors.consequence(),
            Consequence::Withdraw("fewer processors")
        );
        // ADR-0013 Amendment 1 and ADR-0016 R8: with no generator, randomness is withheld.
        assert_eq!(
            Proof::Random.consequence(),
            Consequence::Withdraw("no randomness")
        );
        assert_eq!(Proof::Random.name(), "random-number generator");
        // ADR-0020 S20 (TASKS item 96): a failed delivery withdraws moves, and the boot goes on.
        assert_eq!(
            Proof::MigrationDelivery.consequence(),
            Consequence::Withdraw("no thread moves")
        );
        assert_eq!(Proof::MigrationIntegrity.consequence(), Consequence::Refuse);
        // ADR-0021 G1, G2 (TASKS item 239): the console keeps the screen, and the boot goes on.
        for p in [Proof::Display, Proof::FirstFrame] {
            assert_eq!(
                p.consequence(),
                Consequence::Withdraw("the display is never lent")
            );
        }
        // ADR-0005 K5 and K6 (TASKS item 244): the table then lists nothing to a map, and the boot goes on.
        assert_eq!(
            Proof::SealedImage.consequence(),
            Consequence::Withdraw("no image is executable")
        );
        // ADR-0020 S6 (TASKS items 94 and 96): the mover withholds a processor whose FPU format
        // differs (`sched::Unmoved::FpuFormat`), so a failure withdraws moves to and from it, as
        // ADR-0013's row foresaw (the review of TASKS item 96, R96-14).
        assert_eq!(
            Proof::FpuFormat.consequence(),
            Consequence::Withdraw("thread moves to or from that processor")
        );
        assert_eq!(Proof::FpuFormat.name(), "FPU format");
        // ADR-0013 Amendment 4 (TASKS item 255): nothing relies on the network yet.
        assert_eq!(Proof::NetworkCard.consequence(), Consequence::Report);
        assert_eq!(Proof::NetworkCard as u32, Proof::Nvme as u32 + 1);
    }

    #[test]
    fn a_machine_with_no_generator_reaches_a_verdict_that_names_it() {
        // ADR-0016 R8: the boot goes on, the eight proofs that launch a process and the one
        // that maps memory objects at addresses chosen at random do not run, and the verdict
        // names the generator.
        let mut tally = Tally::new();
        for &proof in Proof::ALL {
            if !matches!(
                proof,
                Proof::Launch
                    | Proof::RustProgram
                    | Proof::CorePin
                    | Proof::EntryFlags
                    | Proof::Directory
                    | Proof::Memory
                    | Proof::IsolationExample
                    | Proof::MessagesExample
                    | Proof::FirstFrame
            ) {
                tally.record(proof, proof != Proof::Random);
            }
        }
        assert!(!tally.must_stop());
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 77 of 78 proofs passed; 9 did not run; failed: random-number generator (no randomness)\n"
        );
    }

    #[test]
    fn only_a_refusing_proof_stops_the_boot() {
        for &proof in Proof::ALL {
            let mut tally = passed_all();
            assert!(!tally.must_stop());
            tally.record(proof, false);
            assert_eq!(tally.must_stop(), REFUSING.contains(&proof), "{proof:?}");
        }
    }

    #[test]
    fn a_passing_or_absent_proof_stops_nothing() {
        let mut tally = Tally::new();
        assert!(!tally.must_stop());
        tally.record(Proof::PageTables, true);
        assert!(!tally.must_stop());
    }

    #[test]
    fn a_proof_that_did_not_run_has_not_passed() {
        let mut tally = Tally::new();
        assert!(!tally.passed(Proof::FirstFrame));
        tally.record(Proof::FirstFrame, true);
        assert!(tally.passed(Proof::FirstFrame));
        assert!(!tally.passed(Proof::Display));
        tally.record(Proof::FirstFrame, false);
        tally.record(Proof::FirstFrame, true);
        assert!(!tally.passed(Proof::FirstFrame));
    }

    #[test]
    fn a_failure_cannot_be_recorded_away() {
        let mut tally = Tally::new();
        tally.record(Proof::Tlb, false);
        tally.record(Proof::Tlb, true);
        assert!(tally.must_stop());
        assert_eq!(
            refusal(tally),
            "intuence-kernel: boot refused: TLB shootdown failed; the kernel stops rather than run without it (ADR-0013)\n"
        );
    }

    #[test]
    fn a_refusal_names_every_refusing_failure_and_no_other() {
        let mut tally = passed_all();
        tally.record(Proof::Heap, false);
        tally.record(Proof::I8042, false);
        tally.record(Proof::Iommu, false);
        tally.record(Proof::Tlb, false);
        assert_eq!(
            refusal(tally),
            "intuence-kernel: boot refused: kernel heap, TLB shootdown failed; the kernel stops rather than run without them (ADR-0013)\n"
        );
    }

    #[test]
    fn the_verdict_of_a_clean_boot_is_exact() {
        assert_eq!(
            verdict(passed_all()),
            "intuence-kernel: boot verdict: 87 of 87 proofs passed\n"
        );
    }

    #[test]
    fn the_verdict_says_what_failed_and_what_is_withdrawn() {
        let mut tally = passed_all();
        tally.record(Proof::Iommu, false);
        tally.record(Proof::I8042, false);
        tally.record(Proof::Nvme, false);
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 84 of 87 proofs passed; failed: IOMMU bring-up (no device drivers), i8042, NVMe (no storage)\n"
        );
    }

    #[test]
    fn the_verdict_says_how_many_proofs_never_ran() {
        let mut tally = Tally::new();
        tally.record(Proof::Backtrace, true);
        tally.record(Proof::PageTables, true);
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 2 of 2 proofs passed; 85 did not run\n"
        );
    }

    #[test]
    fn the_verdict_counts_a_failure_once() {
        let mut tally = passed_all();
        tally.record(Proof::Raster, false);
        tally.record(Proof::Raster, false);
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 86 of 87 proofs passed; failed: rasterizer\n"
        );
    }

    #[test]
    fn a_proof_not_measured_is_listed_apart_and_never_passed() {
        // TASKS item 278: the verdict's three lists, the one not measured before the failed ones.
        let mut tally = Tally::new();
        for &proof in Proof::ALL {
            if proof == Proof::WaitTiming {
                tally.record_unmeasured(proof);
            } else {
                tally.record(proof, true);
            }
        }
        assert!(tally.ran(Proof::WaitTiming));
        assert!(!tally.passed(Proof::WaitTiming));
        assert!(tally.unmeasured(Proof::WaitTiming));
        assert_eq!(tally.failures().count(), 0);
        assert!(!tally.must_stop());
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 86 of 87 proofs passed; not measured: wait timing\n"
        );
        tally.record(Proof::SpeculationControls, false);
        tally.record(Proof::IoApicRemapped, false);
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 84 of 87 proofs passed; not measured: wait timing; failed: speculation controls, remapped I/O APIC\n"
        );
        // A failure recorded for it stays one, and it is counted once.
        tally.record(Proof::WaitTiming, false);
        assert!(!tally.unmeasured(Proof::WaitTiming));
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 84 of 87 proofs passed; failed: speculation controls, wait timing, remapped I/O APIC\n"
        );
    }

    #[test]
    fn a_proof_not_checked_is_listed_apart_and_never_passed() {
        // TASKS item 288 (ADR-0013 Amendment 5): between "not measured" and "failed", never a pass or a failure.
        let mut tally = Tally::new();
        for &proof in Proof::ALL {
            if proof == Proof::NetworkCard {
                tally.record_unchecked(proof);
            } else {
                tally.record(proof, true);
            }
        }
        assert!(tally.ran(Proof::NetworkCard));
        assert!(!tally.passed(Proof::NetworkCard));
        assert!(tally.unchecked(Proof::NetworkCard));
        assert!(!tally.unmeasured(Proof::NetworkCard));
        assert_eq!(
            tally.unchecked_ones().collect::<Vec<_>>(),
            [Proof::NetworkCard]
        );
        assert_eq!(tally.failures().count(), 0);
        assert!(!tally.must_stop());
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 86 of 87 proofs passed; not checked: network card\n"
        );
        tally.record_unmeasured(Proof::WaitTiming);
        tally.record(Proof::SpeculationControls, false);
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 84 of 87 proofs passed; not measured: wait timing; not checked: network card; failed: speculation controls\n"
        );
        // A failure recorded for it stays one, and it is counted once.
        tally.record(Proof::NetworkCard, false);
        assert!(!tally.unchecked(Proof::NetworkCard));
        assert_eq!(tally.unchecked_ones().count(), 0);
        assert_eq!(
            verdict(tally),
            "intuence-kernel: boot verdict: degraded: 84 of 87 proofs passed; not measured: wait timing; failed: speculation controls, network card\n"
        );
        // A proof recorded as not measured and as not checked is counted once, as not measured.
        let mut both = Tally::new();
        both.record_unmeasured(Proof::WaitTiming);
        both.record_unchecked(Proof::WaitTiming);
        assert!(both.unmeasured(Proof::WaitTiming) && !both.unchecked(Proof::WaitTiming));
        assert_eq!(
            verdict(both),
            "intuence-kernel: boot verdict: degraded: 0 of 1 proofs passed; 86 did not run; not measured: wait timing\n"
        );
    }

    #[test]
    fn the_verdict_and_the_refusal_are_kernel_lines() {
        let mut tally = passed_all();
        tally.record(Proof::PageTables, false);
        for line in [verdict(tally), refusal(tally)] {
            assert!(line.starts_with(PREFIX), "{line}");
            assert!(line.ends_with('\n'), "{line}");
            assert_eq!(line.matches('\n').count(), 1, "{line}");
        }
    }
}
