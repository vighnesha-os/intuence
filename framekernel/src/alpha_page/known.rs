//! When a failed check is no fault of this machine's (owner item 472): the rule behind "expected" on the
//! alpha's pages.
//!
//! Two checks fail on machines that the alpha is made for, and always in the same way:
//! - **"speculation controls",** on QEMU's software processor, which offers none of them, and under KVM where not
//!   all of them are offered. VERW_CLEAR, against the Transient Scheduler Attacks on AMD's processors, is apart
//!   (ADR-0017 Amendment 3, decision item 482, condition F): under any hypervisor, as CPUID leaf 1 ECX bit 31
//!   says, a host that does not pass it on leaves its guest without it, and where it is all that is missing the
//!   failure is expected there. With no hypervisor it never is. The page's text then has rows of its own: on AMD's
//!   family 1AH or later, that it is not confirmed and that an update of the computer's firmware may add it; on
//!   family 19H, that it can never be confirmed, since the family never reports it, even after an update (the
//!   Founder session's words under owner item 472, 2026-12-07). Where anything else is missing as well, the text
//!   is the one for every failure, with no remedy in it;
//! - **"remapped I/O APIC",** under KVM, which lets the interrupts of one kind past the filter and records
//!   nothing (ADR-0013's table).
//!
//! The rule asks what the kernel recorded, and nobody's name for the machine: whether a hypervisor runs the
//! processor, what it says it is, what each processor offers and whether it took what the kernel set, and what
//! the filter's check saw. Whatever is not known makes a failure one that should be reported. Nothing here
//! changes a check, the count or the verdict (ADR-0013).
//!
//! The word of a hypervisor is all there is on who it is, and it can say what it likes ([`crate::cpuident`] has
//! the same limit). So this is a help for a person who reads the page, and no security decision rests on it.
//!
//! The rule can be fooled in one more way. That the filter was told to stop the interrupts is the kernel's own word
//! ([`Stopped::told`]). A kernel that never told it, by a fault of its own, sees what it sees under KVM: they come
//! through, and nothing is recorded. Under KVM the pages would call that failure expected.
#![forbid(unsafe_code)]

use origin_frame::speculation::{Lack, Plan};

use crate::bootproof::{Proof, Tally};

/// CPUID leaf 1, ECX: a hypervisor runs this processor.
const HYPERVISOR: u32 = 1 << 31;
/// The leaf in which a hypervisor says who it is, if there is one.
const SIGNATURE: u32 = 0x4000_0000;
/// KVM's word for itself there, in EBX, ECX and EDX: "KVMKVMKVM" and three zeros (the Linux kernel's document on
/// KVM's CPUID leaves, `docs.kernel.org/virt/kvm/x86/cpuid.html`, as of 2026-12-04).
const KVM: [u32; 3] = [0x4B4D_564B, 0x564B_4D56, 0x4D];
/// The word of QEMU's software processor: "TCGTCGTCGTCG". No document of QEMU's says it, so it rests on what that
/// processor answered: `cargo xtask boot-alpha` and `package-test` fail if it answers anything else.
const SOFTWARE: [u32; 3] = [0x5447_4354, 0x4354_4743, 0x4743_5447];

/// Who runs the processor the kernel is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// No hypervisor that says so.
    Nobody,
    /// KVM, as it says itself.
    Kvm,
    /// QEMU's software processor, as it says itself.
    Software,
    /// Another hypervisor.
    Other,
}

impl Host {
    /// By what `cpuid` answers for a leaf. The second leaf is asked for only where the first says that there is
    /// one.
    #[must_use]
    pub fn of(cpuid: impl Fn(u32) -> [u32; 4]) -> Self {
        let [_, _, features, _] = cpuid(1);
        if features & HYPERVISOR == 0 {
            return Self::Nobody;
        }
        let [_, words @ ..] = cpuid(SIGNATURE);
        match words {
            KVM => Self::Kvm,
            SOFTWARE => Self::Software,
            _ => Self::Other,
        }
    }
}

/// What the processors have of the speculation controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controls {
    /// All of them, and each is on.
    All,
    /// Some of them, and what the kernel sets of those is on. It does not set every one that is offered: AMD's
    /// STIBP, for one, only where the processor recommends it (ADR-0017).
    Some,
    /// None is offered.
    None,
    /// All of them but VERW_CLEAR, on AMD's family 1AH or later: only AMD's family 19H and later are open to TSA
    /// (`origin_frame::speculation::Tsa`), and family 19H is the next one. An update of the computer's firmware may
    /// add it (ADR-0017 Amendment 3).
    AllButVerwClear,
    /// All of them but VERW_CLEAR, on AMD's family 19H, which never reports it whatever the update.
    AllButVerwClearNever,
    /// One that is offered did not take what the kernel set, a processor left no record, or two of them differ:
    /// never expected.
    Wrong,
}

impl Controls {
    /// Of one processor, by its record: its plan, and whether its registers read back as planned.
    #[must_use]
    pub const fn of(record: Option<(Plan, bool)>) -> Self {
        match record {
            None | Some((_, false)) => Self::Wrong,
            Some((plan, true)) if plan.complete() => Self::All,
            Some((plan, true)) if plan.lacks_only(Lack::VerwClear) => {
                if plan.tsa.never() {
                    Self::AllButVerwClearNever
                } else {
                    Self::AllButVerwClear
                }
            }
            // The plan names the register wherever a processor offers any bit of it.
            Some((plan, true))
                if plan.spec_ctrl.is_none() && !plan.automatic_ibrs && !plan.ibpb =>
            {
                Self::None
            }
            Some((_, true)) => Self::Some,
        }
    }

    /// Of a machine with `processors`, by `each` one's record. QEMU and KVM give all processors of the package's
    /// machine the same, so every one must have a record, and the same one: a difference is a fault, of the machine
    /// or of the kernel that read it.
    #[must_use]
    pub fn of_all(each: impl IntoIterator<Item = Option<(Plan, bool)>>, processors: usize) -> Self {
        let mut each = each.into_iter();
        let Some(first) = each.next() else {
            return Self::Wrong;
        };
        let mut records = 1;
        for other in each {
            if other != first {
                return Self::Wrong;
            }
            records += 1;
        }
        if records == processors {
            Self::of(first)
        } else {
            Self::Wrong
        }
    }
}

/// What the check saw of interrupts that the filter had to stop for a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// The filter was told to stop them, and its entry read back so.
    pub told: bool,
    /// How many came through all the same.
    pub arrived: u64,
    /// The filter recorded a fault for them, or lost one.
    pub recorded: bool,
    /// They came again once it was told to let them through.
    pub back: bool,
}

/// What the check of the filter for the I/O APIC's interrupts saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Nothing yet.
    NotAsked,
    /// All that KVM does, and all that it leaves undone ([`Filter::of`]).
    AsUnderKvm,
    /// Anything else.
    Otherwise,
}

impl Filter {
    /// By whether every `other` step of the check held, and what it saw in the two in which the interrupts had to
    /// be stopped: KVM lets them through both times, and records nothing.
    #[must_use]
    pub fn of(other: bool, stopped: [Stopped; 2]) -> Self {
        let as_kvm = |one: &Stopped| one.told && one.arrived != 0 && !one.recorded && one.back;
        if other && stopped.iter().all(as_kvm) {
            Self::AsUnderKvm
        } else {
            Self::Otherwise
        }
    }
}

/// What is known of this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    /// Who runs it.
    pub host: Host,
    /// What its processors have.
    pub controls: Controls,
    /// What its filter did.
    pub filter: Filter,
}

impl Known {
    /// Nothing: no failure is expected.
    pub const NOTHING: Self = Self {
        host: Host::Nobody,
        controls: Controls::Wrong,
        filter: Filter::NotAsked,
    };

    /// By what was collected of this machine. What never was is not known, and no failure is expected by it.
    #[must_use]
    pub fn of(host: Option<Host>, controls: Option<Controls>, filter: Option<Filter>) -> Self {
        Self {
            host: host.unwrap_or(Self::NOTHING.host),
            controls: controls.unwrap_or(Self::NOTHING.controls),
            filter: filter.unwrap_or(Self::NOTHING.filter),
        }
    }

    /// Whether `proof`, which failed, fails on a machine like this one without a fault of anybody's.
    #[must_use]
    pub const fn expects(self, proof: Proof) -> bool {
        match proof {
            Proof::SpeculationControls => matches!(
                (self.host, self.controls),
                (Host::Software | Host::Kvm, Controls::None)
                    | (Host::Kvm, Controls::Some)
                    | (
                        Host::Software | Host::Kvm | Host::Other,
                        Controls::AllButVerwClear | Controls::AllButVerwClearNever
                    )
            ),
            Proof::IoApicRemapped => {
                matches!((self.host, self.filter), (Host::Kvm, Filter::AsUnderKvm))
            }
            _ => false,
        }
    }

    /// Whether `proof` will fail here, as far as that is known before it ran: a person reads the note about it
    /// before they see the X.
    #[must_use]
    pub const fn foretells(self, proof: Proof) -> bool {
        let known = Self {
            filter: Filter::AsUnderKvm,
            ..self
        };
        known.expects(proof)
    }

    /// Whether one X is expected among the checks `row`, of which `tally` has those that ended: one failed, or
    /// will, as expected, and none failed otherwise. A check that could not be measured has no X (TASKS item 278), nor
    /// has one that could not check what it is for (TASKS item 288).
    #[must_use]
    pub fn expects_in(self, row: impl IntoIterator<Item = Proof>, tally: Tally) -> bool {
        let mut one = false;
        for proof in row {
            if !tally.ran(proof) {
                one |= self.foretells(proof);
            } else if !tally.passed(proof) && !tally.unmeasured(proof) && !tally.unchecked(proof) {
                if !self.expects(proof) {
                    return false;
                }
                one = true;
            }
        }
        one
    }

    /// Whether `tally` is a whole boot's with a failure, and each of its failures is expected. One more failure,
    /// or a check that did not run, and no failure is called expected at all.
    #[must_use]
    pub fn explains(self, tally: Tally) -> bool {
        tally.failures().next().is_some()
            && tally.failures().all(|proof| self.expects(proof))
            && Proof::ALL.iter().all(|&proof| tally.ran(proof))
    }
}

#[cfg(test)]
mod tests {
    use origin_frame::speculation::Reported;

    use super::*;

    const HOSTS: [Host; 4] = [Host::Nobody, Host::Kvm, Host::Software, Host::Other];
    const CONTROLS: [Controls; 6] = [
        Controls::All,
        Controls::Some,
        Controls::None,
        Controls::AllButVerwClear,
        Controls::AllButVerwClearNever,
        Controls::Wrong,
    ];
    const FILTERS: [Filter; 3] = [Filter::NotAsked, Filter::AsUnderKvm, Filter::Otherwise];

    fn bits(positions: &[u32]) -> u32 {
        positions.iter().fold(0, |word, n| word | 1 << n)
    }

    /// The plan for a processor of the maker's `name` that offers what `offers` adds.
    fn plan(name: &[u8; 12], offers: impl FnOnce(&mut Reported)) -> Plan {
        let word = |at: usize| u32::from_le_bytes(name[at..at + 4].try_into().unwrap());
        let mut reported = Reported {
            // EBX, ECX and EDX hold the first, the third and the second four letters.
            leaf0: [0x10, word(0), word(8), word(4)],
            leaf1: [0x000C_06C2, HYPERVISOR],
            ..Reported::default()
        };
        offers(&mut reported);
        Plan::decide(&reported)
    }

    const INTEL: &[u8; 12] = b"GenuineIntel";

    /// Adds what a processor offers.
    type Offers = fn(&mut Reported);

    /// Everything that Intel's recent processors offer, as the two lines of a KVM boot on GitHub show it.
    fn all(reported: &mut Reported) {
        reported.leaf7[0][3] = bits(&[26, 27, 29, 31]);
        reported.leaf7[2][3] = bits(&[4]);
        reported.arch_capabilities = 1 << 1;
    }

    #[test]
    fn the_host_is_who_it_says_it_is() {
        let kvm = [0x4000_0001, 0x4B4D_564B, 0x564B_4D56, 0x4D];
        let software = [0x4000_0001, 0x5447_4354, 0x4354_4743, 0x4743_5447];
        let cpuid = |hypervisor, signature| {
            move |leaf| match leaf {
                1 => [0, 0, hypervisor, 0],
                SIGNATURE => signature,
                _ => panic!("leaf {leaf:#x}"),
            }
        };
        assert_eq!(Host::of(cpuid(HYPERVISOR, kvm)), Host::Kvm);
        assert_eq!(Host::of(cpuid(HYPERVISOR, software)), Host::Software);
        // Their names, as the letters are in memory.
        for (words, name) in [(KVM, b"KVMKVMKVM\0\0\0"), (SOFTWARE, b"TCGTCGTCGTCG")] {
            let letters: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            assert_eq!(letters, name);
        }
        // What an old one gives in EAX does not matter, and each letter does.
        assert_eq!(
            Host::of(cpuid(u32::MAX, [0, kvm[1], kvm[2], kvm[3]])),
            Host::Kvm
        );
        for name in [kvm, software] {
            for (word, bit) in (1..4).flat_map(|word| (0..32).map(move |bit| (word, bit))) {
                let mut other = name;
                other[word] ^= 1 << bit;
                assert_eq!(Host::of(cpuid(HYPERVISOR, other)), Host::Other);
            }
        }
        assert_eq!(Host::of(cpuid(HYPERVISOR, [0; 4])), Host::Other);
        // Without the bit there is nobody, and the other leaf is not asked for.
        let alone = |leaf| match leaf {
            1 => [u32::MAX, u32::MAX, !HYPERVISOR, u32::MAX],
            _ => panic!("leaf {leaf:#x}"),
        };
        assert_eq!(Host::of(alone), Host::Nobody);
    }

    #[test]
    fn what_a_processor_has_is_what_it_recorded() {
        let none = plan(INTEL, |_| ());
        let some = plan(INTEL, |r| r.leaf7[0][3] = bits(&[26]));
        let whole = plan(INTEL, all);
        assert_eq!(Controls::of(Some((none, true))), Controls::None);
        assert_eq!(Controls::of(Some((some, true))), Controls::Some);
        assert_eq!(Controls::of(Some((whole, true))), Controls::All);
        // A control that is offered and did not take what was set, whatever else there is.
        for plan in [none, some, whole] {
            assert_eq!(Controls::of(Some((plan, false))), Controls::Wrong);
        }
        assert_eq!(Controls::of(None), Controls::Wrong);
    }

    /// One control alone is offered, each of them in turn: never "none".
    #[test]
    fn one_control_that_is_offered_is_not_none() {
        let offers: [(&str, Offers); 9] = [
            ("IBRS and IBPB", |r| r.leaf7[0][3] = 1 << 26),
            ("STIBP", |r| r.leaf7[0][3] = 1 << 27),
            ("SSBD", |r| r.leaf7[0][3] = 1 << 31),
            ("AMD's IBPB", |r| r.ext8_ebx = 1 << 12),
            ("AMD's IBRS", |r| r.ext8_ebx = 1 << 14),
            ("AMD's STIBP", |r| r.ext8_ebx = 1 << 15),
            ("AMD's SSBD", |r| r.ext8_ebx = 1 << 24),
            ("automatic IBRS", |r| r.ext21[0] = 1 << 8),
            ("all", all),
        ];
        for name in [INTEL, b"AuthenticAMD"] {
            assert_eq!(
                Controls::of(Some((plan(name, |_| ()), true))),
                Controls::None
            );
            for (what, offers) in offers {
                let has = Controls::of(Some((plan(name, offers), true)));
                assert_ne!(has, Controls::None, "{what}");
                assert_ne!(has, Controls::Wrong, "{what}");
            }
        }
    }

    /// The processors of one machine must be alike: what any of them has that another does not is wrong, also where
    /// both have some of the controls.
    #[test]
    fn a_machine_whose_processors_differ_is_wrong() {
        let machine = |each: &[_]| Controls::of_all(each.iter().copied(), each.len());
        let records = [
            (Some((plan(INTEL, |_| ()), true)), Controls::None),
            (
                Some((plan(INTEL, |r| r.leaf7[0][3] = 1 << 26), true)),
                Controls::Some,
            ),
            (
                Some((plan(INTEL, |r| r.leaf7[0][3] = 1 << 31), true)),
                Controls::Some,
            ),
            (Some((plan(INTEL, all), true)), Controls::All),
            (Some((plan(INTEL, all), false)), Controls::Wrong),
            (None, Controls::Wrong),
        ];
        for (at, &(one, has)) in records.iter().enumerate() {
            assert_eq!(machine(&[one]), has);
            assert_eq!(machine(&[one, one, one]), has);
            for (_, &(other, _)) in records.iter().enumerate().filter(|&(n, _)| n != at) {
                for each in [&[one, other][..], &[one, one, other], &[other, one, one]] {
                    assert_eq!(machine(each), Controls::Wrong, "{each:?}");
                }
            }
        }
    }

    /// A machine is known by all of its processors or not at all.
    #[test]
    fn a_record_for_each_processor_or_nothing_is_known() {
        let none = Some((plan(INTEL, |_| ()), true));
        assert_eq!(Controls::of_all([none, none], 2), Controls::None);
        // The first processor alone, or one too many for the machine there is.
        assert_eq!(Controls::of_all([none], 2), Controls::Wrong);
        assert_eq!(Controls::of_all([none, none, none], 2), Controls::Wrong);
        // No processor is no knowledge, whatever the machine is said to have.
        for processors in 0..3 {
            assert_eq!(Controls::of_all([], processors), Controls::Wrong);
        }
    }

    /// Each fact that was never collected, and the failure that it would have explained is none to expect.
    #[test]
    fn what_was_never_collected_explains_nothing() {
        use Proof::{IoApicRemapped, SpeculationControls};
        let (host, controls) = (Some(Host::Kvm), Some(Controls::None));
        let filter = Some(Filter::AsUnderKvm);
        let expects =
            |known: Known| [SpeculationControls, IoApicRemapped].map(|p| known.expects(p));
        assert_eq!(expects(Known::of(host, controls, filter)), [true, true]);
        assert_eq!(expects(Known::of(None, controls, filter)), [false, false]);
        assert_eq!(expects(Known::of(host, None, filter)), [false, true]);
        assert_eq!(expects(Known::of(host, controls, None)), [true, false]);
        assert_eq!(Known::of(None, None, None), Known::NOTHING);
    }

    /// Every machine there is, for every check: what is expected, written out.
    #[test]
    fn nothing_is_expected_but_the_two_where_they_are_known() {
        let mut expected = Vec::new();
        for host in HOSTS {
            for controls in CONTROLS {
                for filter in FILTERS {
                    let known = Known {
                        host,
                        controls,
                        filter,
                    };
                    for &proof in Proof::ALL {
                        if known.expects(proof) {
                            expected.push((host, controls, filter, proof));
                        }
                    }
                }
            }
        }
        let mut written = Vec::new();
        let mut speculation = vec![
            (Host::Kvm, Controls::Some),
            (Host::Kvm, Controls::None),
            (Host::Software, Controls::None),
        ];
        for host in [Host::Software, Host::Kvm, Host::Other] {
            for controls in [Controls::AllButVerwClear, Controls::AllButVerwClearNever] {
                speculation.push((host, controls));
            }
        }
        for (host, controls) in speculation {
            for filter in FILTERS {
                written.push((host, controls, filter, Proof::SpeculationControls));
            }
        }
        for controls in CONTROLS {
            let filter = Filter::AsUnderKvm;
            written.push((Host::Kvm, controls, filter, Proof::IoApicRemapped));
        }
        let key = |one: &(Host, Controls, Filter, Proof)| format!("{one:?}");
        expected.sort_by_key(key);
        written.sort_by_key(key);
        assert_eq!(expected, written);
        for &proof in Proof::ALL {
            assert!(!Known::NOTHING.expects(proof) && !Known::NOTHING.foretells(proof));
        }
    }

    /// One failure beside an expected one, or a check that did not run, and nothing is.
    #[test]
    fn a_boot_is_explained_whole_or_not_at_all() {
        let of = |failed: &[Proof], ran: &[Proof]| {
            let mut tally = Tally::new();
            for &proof in ran {
                tally.record(proof, !failed.contains(&proof));
            }
            tally
        };
        let speculation = Proof::SpeculationControls;
        let remapped = Proof::IoApicRemapped;
        let software = Known {
            host: Host::Software,
            controls: Controls::None,
            filter: Filter::Otherwise,
        };
        let kvm = Known {
            host: Host::Kvm,
            controls: Controls::Some,
            filter: Filter::AsUnderKvm,
        };
        for &beside in Proof::ALL {
            let whole = |failed: &[Proof]| of(failed, Proof::ALL);
            let alone = beside == speculation;
            assert_eq!(software.explains(whole(&[speculation, beside])), alone);
            let both = alone || beside == remapped;
            assert_eq!(kvm.explains(whole(&[speculation, beside])), both);
            assert_eq!(kvm.explains(whole(&[remapped, beside])), both);
            assert_eq!(kvm.explains(whole(&[speculation, remapped, beside])), both);
            // Without one check.
            let short: Vec<Proof> = Proof::ALL
                .iter()
                .copied()
                .filter(|&proof| proof != beside)
                .collect();
            assert!(!software.explains(of(&[speculation], &short)));
            assert!(!kvm.explains(of(&[speculation, remapped], &short)));
        }
        // No failure is nothing to explain.
        assert!(!software.explains(of(&[], Proof::ALL)) && !kvm.explains(Tally::new()));
        assert!(!Known::NOTHING.explains(of(&[speculation], Proof::ALL)));
    }

    /// What KVM does with the interrupts that the filter has to stop, and each way in which something else would
    /// be another machine's.
    #[test]
    fn the_filter_is_kvms_only_if_both_interrupts_came_through_unrecorded() {
        let kvm = Stopped {
            told: true,
            arrived: 10,
            recorded: false,
            back: true,
        };
        assert_eq!(Filter::of(true, [kvm; 2]), Filter::AsUnderKvm);
        assert_eq!(Filter::of(false, [kvm; 2]), Filter::Otherwise);
        let once = Stopped { arrived: 1, ..kvm };
        assert_eq!(Filter::of(true, [once; 2]), Filter::AsUnderKvm);
        for other in [
            Stopped { told: false, ..kvm },
            // Stopped, as it had to be, and no fault was read for it.
            Stopped { arrived: 0, ..kvm },
            Stopped {
                recorded: true,
                ..kvm
            },
            Stopped { back: false, ..kvm },
            // What it does where it works.
            Stopped {
                arrived: 0,
                recorded: true,
                ..kvm
            },
        ] {
            for stopped in [[other, kvm], [kvm, other], [other, other]] {
                assert_eq!(Filter::of(true, stopped), Filter::Otherwise, "{stopped:?}");
            }
        }
    }

    /// The first page's note stands before the check ran, and after it only if it failed in the way that was
    /// expected. Nothing else may have failed beside it.
    #[test]
    fn one_x_is_expected_only_while_it_is_the_one() {
        use Proof::{IoApicRemapped, Nvme, Pcie};
        let known = |host, filter| Known {
            host,
            controls: Controls::Some,
            filter,
        };
        let row = [Pcie, IoApicRemapped, Nvme];
        let notes = |known: Known, ended: &[(Proof, bool)]| {
            let mut tally = Tally::new();
            for &(proof, passed) in ended {
                tally.record(proof, passed);
            }
            known.expects_in(row, tally)
        };
        let before = known(Host::Kvm, Filter::NotAsked);
        let as_kvm = known(Host::Kvm, Filter::AsUnderKvm);
        assert!(notes(before, &[]) && notes(before, &[(Pcie, true)]));
        assert!(notes(as_kvm, &[(Pcie, true), (IoApicRemapped, false)]));
        let whole = [(Pcie, true), (IoApicRemapped, false), (Nvme, true)];
        assert!(notes(as_kvm, &whole));
        // Another check of the row failed: before this one, so that this one never ran, or after it.
        assert!(!notes(before, &[(Pcie, false)]));
        assert!(!notes(as_kvm, &[(IoApicRemapped, false), (Nvme, false)]));
        // It failed otherwise, or before it asked the filter. Or it passed, and no X will come.
        for filter in [Filter::Otherwise, Filter::NotAsked] {
            assert!(!notes(known(Host::Kvm, filter), &[(IoApicRemapped, false)]));
        }
        assert!(!notes(before, &[(IoApicRemapped, true)]));
        for host in [Host::Nobody, Host::Software, Host::Other] {
            assert!(!notes(known(host, Filter::NotAsked), &[]));
            assert!(!notes(known(host, Filter::AsUnderKvm), &whole));
        }
    }

    /// AMD's family 1AH, open to every variant of TSA, with VERW_CLEAR or without, and the controls that a KVM
    /// guest on such a host is given.
    fn tsa(verw_clear: bool) -> impl FnOnce(&mut Reported) {
        move |reported| {
            reported.leaf1[0] = 0x00B4_0F00;
            // IBPB, IBRS, STIBP, StibpAlwaysOn, IBPB_RET.
            reported.ext8_ebx = bits(&[12, 14, 15, 17, 30]);
            // LFenceAlwaysSerializing, AutomaticIBRS, and VERW_CLEAR if asked.
            reported.ext21[0] = bits(&[2, 8]) | if verw_clear { 1 << 5 } else { 0 };
        }
    }

    #[test]
    fn tsa_without_verw_clear_is_expected_only_under_a_hypervisor() {
        const AMD: &[u8; 12] = b"AuthenticAMD";
        let with = plan(AMD, tsa(true));
        assert!(with.complete(), "{with}");
        assert_eq!(Controls::of(Some((with, true))), Controls::All);
        let without = plan(AMD, tsa(false));
        assert!(without.lacks_only(Lack::VerwClear), "{without}");
        let controls = Controls::of(Some((without, true)));
        assert_eq!(controls, Controls::AllButVerwClear);
        // Family 19H, which never reports the bit, is told apart.
        let zen3 = plan(AMD, |reported| {
            tsa(false)(reported);
            // Base family 0FH and extended family 0AH: family 19H.
            reported.leaf1[0] = 0x00A0_0F00;
        });
        assert!(zen3.lacks_only(Lack::VerwClear), "{zen3}");
        assert_eq!(
            Controls::of(Some((zen3, true))),
            Controls::AllButVerwClearNever
        );
        // Under any hypervisor, as the bit says, and never without one (condition F).
        for controls in [Controls::AllButVerwClear, Controls::AllButVerwClearNever] {
            let known = |host| Known {
                host,
                controls,
                filter: Filter::NotAsked,
            };
            for host in [Host::Kvm, Host::Software, Host::Other] {
                assert!(known(host).expects(Proof::SpeculationControls), "{host:?}");
            }
            assert!(!known(Host::Nobody).expects(Proof::SpeculationControls));
        }
    }

    /// Family 1AH with VERW_CLEAR, but with another control missing: not VERW_CLEAR alone, so not told apart, and the
    /// page has the text of every failure (the Founder session's words under owner item 472, 2026-12-07).
    #[test]
    fn tsa_with_another_control_missing_is_not_told_apart() {
        const AMD: &[u8; 12] = b"AuthenticAMD";
        let without_ibpb = plan(AMD, |reported| {
            tsa(true)(reported);
            reported.ext8_ebx &= !(1 << 12);
        });
        assert!(without_ibpb.lacks(Lack::Ibpb), "{without_ibpb}");
        assert!(!without_ibpb.lacks(Lack::VerwClear), "{without_ibpb}");
        assert_eq!(Controls::of(Some((without_ibpb, true))), Controls::Some);
        // And without VERW_CLEAR as well.
        let without_both = plan(AMD, |reported| {
            tsa(false)(reported);
            reported.ext8_ebx &= !(1 << 12);
        });
        assert!(without_both.lacks(Lack::VerwClear), "{without_both}");
        assert_eq!(Controls::of(Some((without_both, true))), Controls::Some);
    }
}
