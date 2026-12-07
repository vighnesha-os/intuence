# The framebuffer mapped write-combining: the R&D Lead's experiment (2026-12-05)

| | |
|---|---|
| Why | The kernel mapped the firmware's framebuffer uncached, and CI's logs showed the screen costing seconds of every boot on AMD's guests (`2026-12-05-rnd-boot-phase1.md`, finding 3). The Founder session asked the R&D Lead session for an experiment on 2026-12-05 |
| Who and when | The R&D Lead session, an AI session (Claude), on 2026-12-05. No person has reviewed it. Kept here by the coordinating session on 2026-12-07, with the dated notes in §8 |
| What it is | An experiment, never production qualification. Branch `rnd/wc-framebuffer` at `9a1034d9`, draft PR 272 ("R&D, never to merge"), closed unmerged once its runs were read. CI: "Test x86-64" run 47499127291, attempts 1 to 6, and "Test the package" run 47499127360 |
| Labels | Every KVM figure is `virt`, GitHub's runner, with its processor; none is hardware. QEMU's software processor does not model memory types |
| Result | On AMD's guests the screen became 96 to 99.7% cheaper, and a kernel boot of `boot-matrix` 11 to 12% shorter. On Intel's guest nothing changed, since nothing there was slow. Every proof passed. Production took it up as TASKS item 274, with changes (§8) |

## 1. Hypothesis

With the framebuffer mapped uncached, every pixel written is a bus transaction of its own. Mapped write-combining, a console line, a hand-over's clear and a whole frame should be tens to hundreds of times faster wherever the guest's memory type takes effect.

## 2. What was built (13 files, +99 −10)

- **The PAT.** Entry 1 was set to write-combining on every processor: on the boot processor before its CR3 switch, and on each AP before its global-page toggle. Each write was followed by WBINVD and a TLB flush, global entries included. That follows Intel SDM Vol. 3A §14.12.4 and AMD APM Vol. 2 §7.8.7, which ask, for a change of a PAT entry's type, that the old mappings go and that the TLBs and the caches be flushed. `check_pat` also required entry 1 to be write-combining on every processor.
- **The mapping.** A new `paging::Cache::WriteCombining` (PWT alone, which selects PAT entry 1) mapped the kernel's console mapping and the display holder's pages, so the kernel's own tables never mapped a page with two types. The loader's mapping stayed uncached under the firmware's PAT. Uncached beside write-combining is allowed (APM §7.8.7, where both are kinds of non-cacheable memory), and the loader's tables are left behind at the CR3 switch.
- **Ordering.** An SFENCE after each console section, before the lock is released, so that another processor drawing the same pixels next is not overtaken by a late write-combining buffer; after the urgent draw and the clear on the panic path, so that a report reaches the screen before a halt; after each piece of the display's clear; and after the alpha's drawing and its copy of the log.
- **Checks.** The display proof required the holder's mapping to be write-combining, where it had required uncached, and xtask's marker text changed with it.

## 3. Correctness

These proofs ran unchanged on every boot and passed in every job:

- the display's holder reads zero in each of the 1,024,000 words it looks at after the hand-over's clear, through its write-combining mapping;
- the kernel reads back the holder's value in each of those words, through its own write-combining mapping, after a line it printed meanwhile;
- the first-frame proof compares the drawn frame with the reference, pixel by pixel, and takes a CRC.

Every job failed the same proofs as `main` on the same processor: on AMD the speculation controls (expected under QEMU), NVMe once and the remapped I/O APIC; on Intel, NVMe once and the remapped I/O APIC. No display or first-frame proof failed, in any of the six KVM jobs (about 300 kernel boots) or in the software processor's job.

**Where the buffers are emptied,** from the vendors' documents read on 2026-12-05 and paraphrased:

- **AMD APM Vol. 2, revision 3.46 (October 2026), §7.5.2:** the write-combining buffers are written to memory on an SFENCE, a serializing instruction, an I/O instruction, an uncached access, a locked instruction, XCHG, or an interrupt or exception.
- **Intel SDM 325384-093 (September 2026):** §14.3.1 says the write-combining buffer is apart from the store buffer and is not snooped, so software must empty it on purpose. §10.3 says a serializing instruction completes every memory transaction still pending, and lists INVLPG, a move to a control register, WRMSR and IRET among them.
- **At a take-back,** then, the shootdown's interrupt and its INVLPG on the holder's processor empty the holder's last writes before the console draws again. On Intel that rests on reading §10.3's pending transactions as including the write-combining buffers, which the SDM does not say in those words. The report advised an explicit SFENCE on the holder's processor's way out, rather than that reading.

## 4. Figures

Each figure is the median over a job's boots, with the least and the most, in microseconds. The uncached figures are from earlier runs on the same processor model (`main` at `136db4c2`, run 47474111783, and `land/batch-18` at `0d83b4b8`, run 47462307200); the write-combining figures are from run 47499127291. There are 41 to 50 boots in each job, one job a row.

| `virt`, GitHub's runner | one console line | clear of 4000 KiB at a hand-over | one frame by the holder | first frame copied to the screen | the display taken back | largest message copied from the screen |
|---|---|---|---|---|---|---|
| AMD EPYC 9V74 (Zen 4), uncached | 5,061 (48 to 5,569) | 99,962 (99,078 to 101,420) | 99,694 | 99,738 | 110,406 | 9,534 |
| AMD EPYC 9V74 (Zen 4), **write-combining** | **179** (50 to 188) | **822** (782 to 1,357) | **262** | **562** | **4,362** | **334** |
| AMD EPYC 7763 (Zen 3), uncached | 5,313 (60 to 5,720) | 105,242 (102,717 to 108,773) | 105,178 | 105,115 | 117,292 | 8,283 |
| AMD EPYC 7763 (Zen 3), **write-combining** | **231** (65 to 396) | **958** (921 to 1,680) | **348** | **650** | **5,132** | **264** |
| Intel Xeon 6975P-C, uncached (two jobs) | 115 and 116 | 489 and 484 | 592 and 610 | 736 and 717 | 4,226 and 4,275 | 15 and 16 |
| Intel Xeon 6975P-C, **write-combining** | **116** (43 to 124) | **490** (448 to 826) | **614** | **709** | **4,232** | **16** |

- **Repeats.** The 9V74 was drawn four times; its write-combining medians stayed within 177 to 179 µs a line, 806 to 830 µs a clear, 258 to 262 µs a frame and 516 to 562 µs for the first frame's copy. Six KVM jobs ran in all: the 9V74 four times, the 7763 once and the 6975P-C once. No EPYC 9V45 (Zen 5) and no Xeon 8370C was drawn.
- **Whole boots** (`boot-matrix`'s kernel boots, 1 to 4 processors, 23 a job, medians): the 9V74 43.2 s uncached and 38.3 s write-combining; the 7763 43.9 s and 38.6 s. That is 4.9 to 5.3 s, 11 to 12%. The 6975P-C's boots did not change: 37.9 s write-combining, against 38.9 s and 37.9 s uncached. The AMD guests' boots, 38.1 to 38.6 s, then matched the Intel guest's. The screen's own time fell from 3.9 to 4.1 s a boot to 0.14 to 0.18 s. One-processor boots, two of each: 29.4 to 24.7 s, and 30.0 to 25.1 s.

## 5. On which hosts the mapping takes effect

- **AMD's guests (Zen 3, Zen 4): yes.** Uncached costs 5 ms a line and 100 ms a frame there, and write-combining removes 96 to 99.7% of it. That fits KVM on AMD combining the guest's PAT type with the host's.
- **Intel's guest (Xeon 6975P-C): no change, since nothing was slow.** Uncached already ran at memory speed (0.11 ms a line), and write-combining gives the same figures within noise. The guest's memory type does not seem to take effect for this memory on that host, which fits KVM on Intel ignoring the guest's PAT for memory backed by the host's RAM; that is not proven here. The change was neutral there, and every proof passed.
- **QEMU's software processor: not at all.** Its job ran on an EPYC 7763 host, and the earlier runs' on Intel hosts, so they cannot be paired. Its framebuffer figures were 1.6 to 2 times `main`'s while its other figures were not, which fits a cost for each of the 4,000 SFENCEs a clear made; that is not proven. "Test the package" run 47499127360's macOS host also failed "wait timing" there, a case TASKS item 278 later took up; it is not evidence about plain `main`.

## 6. Risks it named

1. **Ordering between processors.** Two processors that draw the same pixels in turn need an SFENCE before the lock is released, and any new writer must do the same. A gate could require it.
2. **The hand-over.** The holder's last writes must be visible before the console clears and draws; see §3.
3. **A panic or a halt.** Writes left in a buffer before HLT with interrupts off may never reach the screen, so every path to the screen before a halt must fence.
4. **The PAT's consistency across processors** (APM §7.8.6). An AP ran with the firmware's PAT, whose entry 1 is write-through, between loading the kernel's tables and writing its own PAT. It touched no framebuffer page then, and its WBINVD removed what a speculative fill may have left; production should write the PAT before an AP loads the kernel's tables.
5. **The MTRRs.** The effective type also depends on the firmware's MTRR for the framebuffer's range (SDM Table 14-7, APM Table 7-11). The experiment did not read them.
6. **Hardware.** Nothing here was measured on hardware.

## 7. Not shown

- One Intel processor model only, in one job; no Zen 5 guest; no hardware.
- No p99: 41 to 50 boots a job are too few.
- The uncached and write-combining figures come from different runs on the same processor model, not from the same machine.
- No pairing for QEMU's software processor.

## 8. Afterwards (the coordinating session, 2026-12-07)

- **Production.** The Founder session decided on 2026-12-05 (item 440) to build it, as TASKS item 274 with owner item 476, from this branch as a starting point only. The rules are ADR-0021 Amendment 1, and TASKS item 274's entry gives what was built. Among the differences: each AP writes its PAT in its trampoline before paging; a clear ends with one SFENCE; every processor answering a take-back executes SFENCE before its answer (risks 2 and 4); the boot reads the firmware's MTRRs for the framebuffer and reports the effective type (risk 5), and a range of mixed types on a machine in scope is TASKS item 279.
- **An EPYC 9V45, at last.** At batch 19's head `0b53ad25`, CI run 47693779102 drew an AMD EPYC 9V45 (family 1Ah) in both of its real-CPU jobs: a frame through the holder's mapping in 209 and 211 µs, a clear in 487 and 486 µs, a take-back in 3.8 ms. Every figure is in the cost ledger's rows CL8, CL14 and CL65 (`docs/engineering/PERFORMANCE_BUDGETS.md`). §4's table has no 9V45 row, so those figures have no uncached counterpart here.
- **Still not shown:** any hardware; an Intel guest on which the guest's type takes effect.
