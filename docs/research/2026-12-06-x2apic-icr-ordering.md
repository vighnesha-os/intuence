# Research ledger: whether an IPI can overtake the stores it announces

| | |
|---|---|
| Date | 2026-12-06 |
| Question | The kernel sends every IPI by writing the x2APIC's interrupt command register (ICR, MSR 830H) with WRMSR. May that WRMSR complete before the sender's earlier stores are globally visible, so that the destination takes the interrupt before it can see what the interrupt announces? If so, what does each maker's manual ask software to do, and does the kernel have any other way to send one (TASKS item 281, owner item 481)? |
| Method | Both manuals read on the day, in memory, at the sections below. The kernel read at `0b53ad25` (`land/batch-19` with TASKS item 276) for every write to the ICR, and the release kernel `cargo xtask build` makes at `f84feb21` disassembled with `llvm-objdump` for every WRMSR whose ECX is 830H. |
| Follows | `docs/research/2026-11-21-apic-timer-period.md`, which read the same sections for RDMSR (its rows I2 and A1) |
| Reviewed by | Nobody yet: the coordinating session commissions one AI reviewer for the read and the change. **No person has reviewed this ledger.** |
| Other sources | None. No source of QEMU, OVMF, KVM or any operating system was opened (CLAUDE.md §3). |

## 1. Sources

| ID | Document | Revision and date | How read | SHA-256 |
|---|---|---|---|---|
| I2 | Intel SDM, Volumes 3A to 3D (325384) | -093, September 2026, still the newest on 2026-12-06. 9,589,981 bytes | `cdrdv2-public.intel.com/929358/325384-093-sdm-vol-3abcd.pdf`, in memory: §13.12.3 (PDF pages 463 and 464) | `77919be320f35da2782771ef2cb65a868cf68e62c8f8279f2ca61199cb70d1f8`, as the period ledger's I2 |
| A1 | AMD, *AMD64 Architecture Programmer's Manual Volume 2: System Programming* (24593) | Rev. 3.46, 2026-10-28 | the local copy in the specifications folder, in memory: §7.6.4's note (PDF page 278) and §16.11.2 (PDF page 755) | `e4130d5aa26227b6a116d75af9e0f6e5adb4c034ff0d49a3c0fe73c3f49794cf`, as the period ledger's A1 |
| K1 | The kernel | `0b53ad25` and `f84feb21`, 2026-12-06 | read in the worktree; the release kernel disassembled | — |

## 2. What the manuals say (paraphrased)

- **Intel (I2, §13.12.3).** In x2APIC mode, WRMSR loses its serializing nature when it writes an APIC register, for speed, and software is told not to count on it as a serializing instruction. Accesses to the APIC registers keep program order among themselves. A WRMSR to an APIC register may finish before all the stores in front of it are globally visible; to prevent that, software puts a serializing instruction, or MFENCE followed by LFENCE, before the WRMSR. The same section's note says the xAPIC's memory-mapped interface is mapped uncached, so its reads and writes are serializing in xAPIC mode.
- **AMD (A1, §16.11.2).** WRMSR, normally serializing, is relaxed for x2APIC registers, so a write to one may complete before older stores have completed and become globally visible. Where a write must be ordered after the memory operations before it, software inserts a serializing instruction, MFENCE being AMD's example, before the WRMSR. WRMSR and RDMSR to x2APIC registers stay in program order with one another. §7.6.4's note lists writes to every x2APIC MSR among the WRMSRs that do not serialize.
- **So both makers allow it.** An IPI written with a bare WRMSR may reach its destination before what the sender stored for it: a shootdown's request, a woken thread's queue, a stop's word, a start-up's data page. Neither manual promises that a locked instruction is enough. Intel names a serializing instruction or MFENCE then LFENCE; AMD names a serializing instruction such as MFENCE.

## 3. What the kernel did, at `0b53ad25`

- **Four places wrote the ICR**, all in `origin-frame`'s `timer.rs`: `X2Apic::send_ipi`, which the start-up IPIs, the shootdowns (`tlb.rs`), the late processors' NMIs, the self-interrupt and the thermal vector use; `send_reschedule_ipi`, the kick and the balancing interrupt; `send_nmi_to_self`; and `NmiSender::send`, the stop's NMIs. Each was a bare WRMSR.
- **What stood before them** was at most `fence(Ordering::SeqCst)`, as in `smp::hand_over` and the shootdown's protocol (`origin-sync`'s `shootdown.rs`). On the kernel's target, which gives the compiler no SSE2, that is `lock orl $0x0, (%rsp)` (read in the late kernel's disassembly at `97f12bdc`, TASKS item 276): a locked instruction, which neither manual names for this. And not every store came before it: the shootdown marks each processor it asks (`asked`, a relaxed store) after its fence and right before that processor's IPI.
- **No xAPIC path.** The kernel sends IPIs only in x2APIC mode: `X2Apic::here` and `NmiSender::here` check it, and the memory-mapped APIC page appears only as a reserved range and an MSI address. The SELF IPI register (83FH) is not used.

## 4. The decision, as built at `f84feb21`

- **One place.** `X2Apic::send_ipi` runs MFENCE, LFENCE and WRMSR in one `asm!` block that does not say `nomem`, so neither the processor nor the compiler lets an earlier store fall behind the write. The other three go through it.
- **One sequence on both makers' processors** (the contract's addition B). It is Intel's, and it begins with the instruction AMD names, so AMD does need a fence and this one serves; its LFENCE is Intel's.
- **Read in the built kernel:** 14 places load 830H into ECX, and each runs MFENCE, LFENCE, WRMSR; they are the kernel's only MFENCEs.
- **Held by a gate,** `cargo xtask icr-gate`, part of `cargo xtask check` (ADR-0013's controls C281-1 and C281-2).

## 5. What is not known

- **Whether any processor in scope reorders this in practice.** No run can show it under QEMU's software processor, which completes stores in order; under KVM the write may be handled by the hypervisor's APIC virtualization, which these manuals do not describe. No physical machine has run it.
- **The cost.** Ledger row CL70, owed: CI's shootdown and kick trends at the batch head.
