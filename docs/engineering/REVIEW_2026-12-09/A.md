# TASKS item 287, area A: the privileged core (frame, paging, syscalls, scheduler)

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

| | |
|---|---|
| Pinned commit | `4f1fe3c3bc41417dea75574a061a3c8d0f1ffa82` (`main`, the merge of PR 344). Read on 2026-12-11 |
| Who read it | AI sessions only, in a cloud thread of the owner's Claude Project. A thread session coordinated the work and read the system-call layer itself. Five first-reader subagents each read one unit. Four second-reader subagents, given the code and the claims, tried to refute every finding |
| Review | **No person reviewed it** |
| What was not done | Nothing was built, booted or changed, and no other system's source was read. None of the excluded paths was opened |
| How it came here | The cloud thread cannot message a local session. The Founder session copied its findings file from the thread's preview on 2026-12-11, wording unchanged and the markdown marks lost. The coordinating session restored the tables and lists. The words are the reviewers' |
| Numbered by | The coordinating session, on 2026-12-11, after reading each finding against the cited lines at the pinned commit (the last section), under the Founder session's rulings of that day (owner item 440) |

## Findings (severity after the second reader)

| Id | Severity | Where (at `4f1fe3c3`) | Second reader | TASKS |
|---|---|---|---|---|
| A-1 | high | `frame/src/cpu.rs:41-42, 737, 3287-3297`, `dispatch` 1422-1690 | Confirmed | 305 |
| A-2 | medium | `src/runqueue.rs:1552-1617, 1687/1714/1766`; `src/sched.rs:1046` | Confirmed | 309 |
| A-3 | medium | `frame/src/iommu.rs:781, 1001, 1024, 1087, 1574-1588`; `pci.rs:550-557` | Confirmed | 311 |
| A-4 | medium | `frame/src/vm.rs:216-238, 665-731`; `phys.rs:27` | Confirmed in part | 308 |
| A-5 | medium (latent) | `frame/src/iommu.rs:615-649, 1325-1327` | Confirmed in part | 310 |
| A-6 | low–medium; not a defect (the dated correction) | `frame/src/iommu/amd.rs:489-492` | Confirmed (hardware behaviour unverified) | 316 (a records fix and one check) |
| A-7 | low–medium (fails closed) | `amd.rs:1050-1066` against 1626-1631 | Confirmed | 316 |
| A-8 | low | `frame/src/cpu.rs:821-823, 1570-1572, 1745-1747` | Confirmed | SF-4 (no new number) |
| A-9 | low (latent) | `frame/irq.rs:14-17, 46-61` against `cpu.rs:203-227, 1194-1206` | Confirmed in part | 316 |
| A-10 | low (latent) | `src/sched.rs:2113-2140` | Confirmed in part | 316 |
| A-11 | low | `frame/sync/src/wait.rs:120-187`; `src/wait.rs:45` | Confirmed in part | 316 |
| A-12 | low | `amd.rs:1247-1262` | Confirmed | 316 |
| A-13 | low | `iommu.rs:1625-1639` | Confirmed, not reachable today | 316 |
| A-14 | low | `frame/sync/src/floor.rs:72-88` | Confirmed | 316 |
| A-15 | low | `frame/src/heap.rs:197-215` | Confirmed, only reachable by `GlobalAlloc` misuse | 316 |

Paths are under `framekernel/`.

### A-1. A kernel-mode #DB at `syscall_entry` halts the processor. Any program can raise it

**Evidence.**
- FMASK (`cpu.rs:713-726`) clears TF on SYSCALL.
- The comment at `cpu.rs:41-42` itself expects a pending #DB "on the first instruction of `syscall_entry`".
- That #DB arrives on IST4 with the kernel's CS. Because CS is ring 0, `exception_common` (3287) does not swap GS.
- In `dispatch`, vector 1 with ring-0 CS misses the user-fault branch (1586), both #PF branches and `recover_msr_probe`. It reaches `report_exception`, the last-report path, and then `halt()`.
- No code recognises `rip == syscall_entry`, and nothing writes DR6.

**Failure.** Ring 3 sets TF (with `pushfq`/`popfq`) and then runs `mov ss, ax` (ax = 0x2B) followed by `syscall`. MOV SS holds back the single-step trap past SYSCALL, so it is delivered at CPL 0 at LSTAR. The processor halts with interrupts off. The machine may hang if others then wait on it, for example in a shootdown; this was not verified.

**Caveat.** The architectural premise, a TF trap held across MOV SS and SYSCALL, comes from the readers' memory of the SDM. Their confidence was about 75%; it was not re-read today. Check it against the current SDM before fixing. Data-breakpoint triggers are not reachable, because DR7 is cleared.

**Correction by the second reader.** The `halt()` is deliberate. The stop does not come from a GS fault, as the first reader said.

**Fix direction.** Recognise a ring-0 #DB at `syscall_entry`, clear DR6 and resume. No GS access is needed for that.

*A dated correction, 2026-12-11 (the Chief Researcher's reading, the Founder session's ruling under owner item 440). The words above are the cloud readers'. The mechanism they give is not what the Intel SDM says, and the outcome still holds by a simpler route:*
- *Intel's SDM, revision 093 (September 2026), Vol. 3A §7.8.3 and Vol. 3B §20.3.1.4: after an instruction that loads SS with TF set, the single-step trap is dropped, not held past the next instruction. Only a data breakpoint the SS load hits is held back, and DR7 is cleared here.*
- *Vol. 3A §8.3.3 says that with FRED no single-step trap is pending after a SYSCALL run with TF set. Read with §20.3.1.4's general rule, that implies that without FRED one is: it is delivered in ring 0 at LSTAR, before `syscall_entry`'s first instruction. That is an inference; no sentence states the case without FRED. The kernel uses no FRED at the pinned commit.*
- *So the route is `popfq` with TF set, then `syscall`, with no MOV SS. It matches the comment at `cpu.rs:41-42`.*
- *AMD's manuals (APM Vol. 2 revision 3.46 §8.1.4 and §13.1.4; Vol. 3 revision 3.39) describe neither case.*
- *No program tests TF across SYSCALL today: the single-step proof (`proof_programs.rs:496-508`) runs a `nop` under TF, and the trap ends the program in ring 3 before its SYSCALL.*
- *A-1 stays high. TASKS item 305's boot proof is also the evidence for the inference, on CI's KVM runs and under TCG. If KVM shows no #DB there, that is recorded, the fix stays as defence, and the severity is lowered with the evidence.*

### A-2. A thread can avoid the scheduler's tick charge and starve an equal-weight thread

**Evidence.**
- Pass is charged only in `switch(.., charge=true)`, which runs at tick and yield.
- Sleep, block and exit switch with `charge=false`.
- TSC accounting never feeds pass.
- A due sleeper is admitted at the floor, which after the tick is the victim's freshly charged pass. `lowest_pass` breaks ties from current+1, so the sleeper wins the tie.
- `block_until` rounds a wait up to at least one tick.

**Failure.**
- Thread A learns the tick phase from `clock_read`.
- A runs until just before the tick, then calls `wait_one` on its own event with a deadline a few µs ahead. (With now+1 ns the deadline may already be past.)
- The tick charges victim V, then A is admitted and wins.

A gets about 99% of the processor against an expected 50%. A variant uses `preempt_for_wake` (`runqueue.rs:1647`).

### A-3. VT-d interrupt remapping is optional, and drivers bind without it

**Evidence.**
- Interrupt remapping (IR) is enabled only if DMAR `INTR_REMAP` is set and `ECAP.IR` is present (`iommu.rs:781` and 1001; `dmar.rs:450`).
- The status `Translating` depends on translation alone (1087).
- `pci::dma_path` maps that status to `Domain` (`pci.rs:550-557`), and nothing refuses bus mastering without IR.

**Failure.**
- (a) With the firmware flag clear, every DMA-capable device can raise any vector by writing to `0xFEEx_xxxx`. The kernel does print "interrupt remapping off", so it does not over-claim; what is missing is a policy. CLAUDE.md §32 lists interrupt remapping as required.
- (b) On a mixed platform, remapping is false, so every device gets compatibility-format MSIs. The IR-capable unit has CFI clear and blocks them, so the devices behind it lose their interrupts.

### A-4. `map_firmware` does not bound a firmware address to the direct map

**Evidence.**
- `to_virt` is a `wrapping_add` (`phys.rs:27`).
- `is_firmware_data` passes any range that no region covers.
- `firmware::bytes` checks only for 0, for wrap and for MMIO.
- `map_at` checks only that phys < 2^52 and that the address is canonical.

**Failure.** A malicious or broken firmware pointer, such as an XSDT entry or an RMRR, can cause:
- (a) An address past the end of RAM lands in the stack, MMIO or image window. If that page is mapped, `firmware_bytes` returns a `&'static [u8]` over live kernel memory. If it is not mapped, a global read-only leaf is planted in a guard gap.
- (b) A pointer of about 64–256 TiB wraps into the lower half and plants a global supervisor leaf there. On a 52-bit part the leaf works; otherwise it gives a panic on first read.

**Refuted part.** The 4 GiB length case is refuted: every caller caps the length at 16 MiB.

**Fix direction.** Refuse any range beyond the direct map's span or outside every memory-map region.

### A-5. The VT-d invalidation queue never reads IQH

**Evidence.** In `iommu.rs:615-649` the tail advances modulo 256 with no free-space check, and no broken latch is set on timeout. The AMD path has both.

**Failure.** After about 128 timed-out calls the tail laps the head and overwrites descriptors that were never fetched. A later call can then return `Ok`.

**Correction by the second reader.** After an IQE every later call returns `Err`, so the false `Ok` arises only in the timeout case.

**Related.** `unmap` clears the PTE and decrements `mapped` before the `?` at 1345. Impact today is small, because `dma.rs` never unmaps.

### A-6. The AMD device table is sized to the highest DeviceID the IVRS names

**Evidence.** `amd.rs:489-492` sizes the table that way; it has the full 64K entries only when the IVRS has an "all" entry.

**Failure.** A requester above that DeviceID (a hot-plugged device, a tunnelled device or a forged ID) has no DTE written by this kernel. ADR-0007 A2 and the research ledger say the hardware denies such a request, but cite no section of AMD's IOMMU specification (48882) for it. The second reader recalls abort-and-log behaviour, at about 60% confidence.

**Next step.** Verify against 48882 §3.3.1, or size the table at 64K entries (2 MiB).

*A dated correction, 2026-12-11 (the Chief Researcher's reading, the Founder session's ruling under owner item 440): A-6 is not a security defect.*
- *AMD's IOMMU specification 48882, revision 3.11, §2.2.2: while the IOMMU is enabled, a DeviceID past the end of the device table has no access. The IOMMU target-aborts its requests, and logs each one when event logging is on.*
- *An ATS translation request from it is master-aborted instead (Table 51).*
- *Page requests are the exception: they are not checked against the table. The kernel enables none at the pinned commit.*
- *The kernel rounds the table up to whole pages and writes a blocking entry in every slot, so no valid-bit-clear entry inside the table passes requests through.*
- *So A-6 becomes a records fix: ADR-0007 A2 cites §2.2.2 in a dated note. TASKS item 316 keeps one check at low priority: the kernel never enables page requests for a device, and if it ever does, the table covers every DeviceID first.*

### A-7. An aliased AMD function is refused bus mastering

`attach` gives the shared domain to the second function (`amd.rs:1050-1066`), but `attached` compares `dom.at` with the first function's address (1626-1631). So `dma.rs:51` refuses the second function, and `pcie.rs:507` leaves it out of the allowed list. The VT-d path compares requesters instead. This fails closed: it costs availability, not security.

### A-8. A nested NMI can overwrite the first NMI's IST frame

There is one IST stack each for NMI and #MC, with no nesting guard. A recoverable #MC taken inside the NMI handler returns by IRETQ (`cpu.rs:1570-1572`), which unblocks NMIs; a second NMI then reuses the top of IST2. `machine_check` also clears MCIP before its own IRETQ (1745-1747), which opens the same window for a second #MC. A program cannot trigger this.

### A-9. Device vectors 0x46-0x4F can be registered but have no IDT gate

The frame's `irq.rs` accepts 0x40-0x4F, but the IDT has gates only for 0x40-0x45. An interrupt on a missing gate raises #NP: in ring 3 that ends an innocent thread, and in ring 0 it halts. The #NP path also never sends an EOI, so the APIC's in-service bit may stay set (about 80% confidence), which would block lower-priority vectors. Nothing uses 0x46-0x4F today.

### A-10. A full zombie list leaks the process reference

When no zombie slot is free, `on_exit` (`sched.rs:2113-2140`) calls `mem::forget` on the process reference. `unreaped` then never falls, so waiters on the process hang and its space and handles leak. This needs 17 exits on one processor with no reap in between. Faults do not reap. The user ABI has no thread-creation call yet, so this is latent; it becomes medium once such a call exists.

### A-11. More than 16 waiters on one object fall back to yield-polling

With more than 16 waiters (`WAITERS = 16`), a waiter yields and re-checks instead of blocking. No wake-up is lost, and each yield is charged. But the poller burns time the processor would otherwise idle, and it keeps that processor's idle-flow reap from running. Reaching 16 waiters needs threads that programs cannot create today, or several processes sharing the object.

### A-12. A failed AMD `route()` leaves a live IRTE

The IRTE is written with `RemapEn` set before submit. On a submit failure the bitmap slot is freed while the entry stays present (`amd.rs:1258`), and the slot is then reused. `route_ioapic_pin` clears the entry first.

### A-13. VT-d `release_interrupt` checks neither owner nor range

For an index of 256 or more, the write is silently dropped and the call returns `Ok`. An in-range index belonging to another device is cleared. The current callers in `storage.rs` pass only indexes they own.

### A-14. One far-future TSC reading freezes the monotonic clock

`MonotonicFloor::advance` accepts any higher reading. One transient far-future value makes every processor return the floor until its own counter catches up, and timed waits do not expire meanwhile. A trigger needs firmware, SMM, a hypervisor or faulty hardware.

### A-15. A heap run free trusts the layout's page count

No length is recorded per run, so a wrong `dealloc` layout frees another owner's frames. That is already undefined behaviour under `GlobalAlloc`, and every call site checked rebuilds the layout it allocated with. Recording each run's length would make this defence in depth.

## Refuted or informational (no finding)

- Failed `protect` leaks a claimed alias count (`userspace.rs:766-784`). Reachable only with corrupt tables. A defensive unclaim is cheap.
- `reclaim_except` keeps a frame that is free (`frames.rs:283-303`). This breaks the function's documented precondition, and the only caller keeps the frames in use. Had it been broken, `SealedImage::new` would trust `is_run_kept`; an assert there would close it.
- Shootdown service can pair generation g+1 with request R(g+2) (`shootdown.rs:714-731`). The race exists, but no reader treats `served` as proof, and a stall always forces a fresh shoot.
- `RwLock` has no writer-pending bit. Its one writer is boot enumeration in `pcie.rs`.
- `RefCount::retain` does not undo on `TooMany`. That is the safe choice, and the caller panics.
- `SpinLock` does not mask interrupts itself. Every caller checked wraps it.
- Thread generation is a wrapping `u32`, and a failed `Lent` put-back is only a `debug_assert`. No path found that reaches either.

## Checked and found sound (summary)

- **System-call layer.** The thread session read `src/syscall.rs` in full, `vidl_rt`'s `UserSlice` and `UserBuffer`, `ReadSizes`' sizes, and `memory_object::map`. Each value is copied in once and checked before use, `nospec` clamps every count, out pointers are checked before anything is consumed, and the sized-struct limits cannot underflow (`accepts_result_size` is at least `BASE_SIZE`).
- **Entry and exit.** SYSCALL entry and the IRETQ-only exit, FMASK, register clearing, SWAPGS with LFENCE, SMAP/AC handling, user-copy fault recovery, and IDT gates at DPL 0.
- **Memory.** Unmap/protect ordering against shootdowns, W^X alias counting, sealed pages, display take-back, the user/supervisor bit and NX at every level, the frame bitmap and the heap slabs.
- **Scheduler.** Lock order, no lost wake-up, no thread run on two processors, exit and stack reuse, bounded loops in interrupt context.
- **IOMMU.** Map and unmap ordering on both vendors, default deny, and the DMAR, IVRS and ACPI parser bounds.

## Units not read in full

- `cpu.rs`: 1700-2070, 2080-2490 and 2640-3180.
- `trap.rs`: 1-340.
- `speculation.rs`: 330-1243.
- `stack.rs`: 1-260 and 640-1004.
- `stop.rs`: 330-804.
- `sched.rs`: 1-254, 600-685, 1170-1340 and 2580-3935 (boot proofs).
- `sched/pull.rs`: 1-925, 1105-1255 and 1760-1840.
- `runqueue.rs`: 1-700, 786-1095 and 1954-5311.
- `iommu.rs`: 1-79, 215-500 and 1880-2183.
- `iommu/amd.rs`: 1-79, 130-240, 700-940 and 1600-1856.
- `acpi.rs`: 240-420, 1000-1340 and 1700-4028.
- `amdvi.rs`: most of it.
- `ivrs.rs`, `dmar.rs`, `vtd.rs`: their test modules.

**Not opened at all:**
- `paging`'s `proofs.rs` and `reference.rs`;
- `sync`'s `models.rs` and `moves_models.rs` (Loom models);
- every `mod tests` block in the `sync` crate;
- the frame's `smp.rs`, `apic.rs`, `apstart.rs`, `percpu.rs`, `timer.rs`, `clock.rs`, `random.rs`, `topology.rs`, `hfi.rs`, `cpuident.rs`, `features.rs`, `pci.rs`, `early.rs`, `boot.rs`, `capacity.rs`, `domains.rs`, `reserved.rs`, `cpumap.rs` and `sealedpage.rs` (beyond its callers);
- the generated `syscalls/src/system_kernel/kernel/server.rs` decoder (only its types were sampled).

The unread files are about 30,000 lines. They are the next units if area A is to be finished. Whether the cloud threads read them is the Founder session's to put to the owner (its ruling 8 of 2026-12-11).

## The coordinating session's reading (2026-12-11)

Each finding was read against its cited lines in this checkout at the pinned commit. No person has reviewed this reading.

- **A-1: confirmed on the code side.** `dispatch` takes a ring-0 vector 1 past the user-fault branch (the test at about 1583 needs `cs & 3 == 3`) to `report_exception` and `halt()` (1640-1668). Nothing compares the saved `rip` with `syscall_entry`, though the comment at 41-42 expects a #DB there. The premise, checked the same day, is in the dated correction under A-1: the route is `popfq` then `syscall`, and MOV SS plays no part.
- **A-3: decided.** The Founder session accepted the Chief Security Architect's policy the same day (decision sheet, a dated note under owner item 9; SF-20). TASKS item 311 builds it.
- **A-6: not a defect.** See the dated correction under A-6.
- **A-2: confirmed.** `switch` (1551-1601) adds a stride only when `charge` is true. A due sleeper is admitted at `lowest_ready`, which after the tick's charge is the victim's new pass, and `lowest_pass` (1605-1617) visits the current context last, so the sleeper wins the tie. `block_until` (`sched.rs:1046-1050`) waits at least one tick.
- **A-3: confirmed.** Remapping is set up only when `remap && unit.ecap.interrupt_remapping` (about 781). `dma_path` (`pci.rs:550-560`) gives `Domain` for `Translating` alone. Whether that is acceptable is a policy, which the Chief Security Architect proposes first.
- **A-4: confirmed.** `is_firmware_data` (`vm.rs:648-668`) answers true for a range no region covers, and `map_firmware` (209-229) keeps whatever mapping is already at `to_virt(page)`, so a range past the direct map can be returned as a `&'static [u8]` over other kernel memory.
- **A-5: confirmed.** `invalidate` (615-649) never reads IQH and keeps no broken latch after a timeout.
- **A-8: already in the register as SF-4** (ADR-0017 Z12's nesting guard, not built). This finding adds two paths to it: a recoverable #MC inside the NMI handler, and `machine_check` clearing MCIP before its IRETQ. No new TASKS number. The Chief Security Architect adds the paths to SF-4's row.
- **A-6, A-7, A-9 to A-15:** read at their cited lines, and each holds as the second reader left it.
  - A-9: the IDT's generic loop fills only the 32 exception vectors (`STUBS` has 32 entries), and the named device gates end at `KEYBOARD_VECTOR`, 0x45, so 0x46 to 0x4F have no gate.
  - A-11: `src/wait.rs:45` sets `WAITERS` to 16, and the frame's wait falls back to `yield_now`.
  - They are TASKS item 316, one batch at normal priority (the Founder session's ruling 7).
- **The informational items** were not read by the coordinating session. They go into item 316 as the reviewers left them, to be read again when built. One exception: `shootdown.rs` stays unchanged by standing rule, so its item is recorded and not built.
