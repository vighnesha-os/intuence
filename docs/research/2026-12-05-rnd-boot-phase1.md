# Where a boot's time goes, read from CI's logs: the R&D Lead's phase 1 (2026-12-05)

| | |
|---|---|
| Why | The Founder session asked the R&D Lead session on 2026-12-05 where a boot's time goes, with "under 1 s" as the hypothesis to test |
| Who and when | The R&D Lead session, an AI session (Claude), on 2026-12-05. No person has reviewed it. Kept here by the coordinating session on 2026-12-07, with the dated notes in §7 |
| Method | Nothing was built, run or pushed. CI logs that already existed were read with two small Python scripts of the R&D Lead session, which are not in the repository; §2 says what they looked for |
| Labels | "`virt`, GitHub's runner" is a KVM guest on the named processor; "TCG, GitHub's runner" is QEMU's software processor on a GitHub runner. None of this is hardware (CLAUDE.md §74), and no processor here is a machine in the declared scope |
| Result | The APIC timer's calibration was a third of every KVM boot; the proofs wait on purpose for 6 to 7 s on one processor; the screen cost 3.5 s a boot on AMD's guests. The "under 1 s" hypothesis does not hold on these guests |

## 1. What was read

| Run | Tree | Job | Environment | Processor |
|---|---|---|---|---|
| 47474111783 | `main` at `136db4c2` (2026-12-05) | 145529653334 | `virt`, GitHub's runner | AMD EPYC 9V45 (family 1Ah, Zen 5) |
| 47474111783 | the same | 145529653369 | `virt`, GitHub's runner | Intel Xeon 6975P-C (family 6, model ADh) |
| 47474111783 | the same | 145529653396 | TCG, GitHub's runner | |
| 47462307200 | `land/batch-18` at `0d83b4b8` | 145490875274 | `virt`, GitHub's runner | AMD EPYC 7763 (family 19h, model 1, Zen 3) |
| 47462307200 | the same | 145490875386 | `virt`, GitHub's runner | AMD EPYC 9V74 (family 19h, model 11h, Zen 4) |
| 47462307200 | the same | 145490875175 | TCG, GitHub's runner | |
| 47451375064 | `land/batch-18` at `afdb8fa1` | 145454045188 | `virt`, GitHub's runner | Intel Xeon Platinum 8370C (family 6, model 6Ah) |
| 47451375064 | the same | 145454045214 | `virt`, GitHub's runner | Intel Xeon 6975P-C |
| 47451375064 | the same | 145454045230 | TCG, GitHub's runner | |
| 47297710429 | 2026-12-04 | 144921691015 | `virt`, GitHub's runner | AMD EPYC 9V45 |

That is 233 kernel boots of `boot-matrix`, 10 boots of the alpha's kernel, and 900 boots that the loader refuses.

## 2. How the phases were found

- **GitHub's line times give no phase times.** xtask prints a boot's serial log when the boot ends, so every line of one boot carries the same time.
- **The kernel stamps two moments itself:** the end of the bus-mastering quiesce ("finished N us after kernel entry", `pcie.rs`), and "IOMMU: translating N ms after kernel entry" (`kernel.rs`). Many proofs also state their own durations.
- **Before the kernel:** the loader refuses a tampered, unsigned or wrongly keyed kernel after reading and checking it, and QEMU then stops. Those boots' totals (90 in each job) give QEMU's start, the firmware, the loader's read and its checks. The figure is a little low for a boot that goes on, which still places the kernel, builds its tables and exits boot services.
- **After the IOMMU stamp:** the total, less the part before the kernel and the stamp. Inside it, the durations the proofs' lines state (their deliberate waits), and the console's own counts: lines drawn times the average time a line, and UART sections times the average time with interrupts off. The console's counts cover the whole boot from the timer's start, not only this phase.

## 3. One boot on one processor, median (least to most)

| Phase | `virt`, AMD (4 jobs, 8 boots) | `virt`, Intel (3 jobs, 6 boots) | TCG (3 jobs, 6 boots) |
|---|---|---|---|
| **Whole boot**, QEMU's start to the verdict | **29.4 s** (29.0 to 30.2) | **26.2 s** (24.6 to 26.8) | **13.4 s** (12.9 to 14.9) |
| Before the kernel: QEMU, the firmware, the loader and its checks, from the refused boots | 1.7 s (1.6 to 2.3) | 2.0 s (2.0 to 2.1) | 2.2 s (2.1 to 2.9) |
| Kernel entry to the quiesce's end | 1.10 s (1.07 to 1.18) | 1.58 s (1.57 to 2.20) | 0.12 s |
| … of which the quiesce of bus mastering | 0.81 s (0.77 to 0.88) | 1.50 s (1.50 to 2.12) | 0.03 s |
| Kernel entry to "IOMMU: translating" | 14.3 s (14.0 to 14.3) | 14.0 s (13.9 to 15.1) | 2.6 s (2.1 to 2.7) |
| … of which the APIC timer's calibration | at least 10.24 s: 1,024 windows of 10 ms discarded in every boot | the same | none discarded |
| … of which the RTC second, the APIC timer's proof, the I/O APIC's proof, the HPET and the PM timer | 1.0 + 0.5 + 0.2 + 0.04 s | the same | the same |
| The IOMMU stamp to the verdict | 13.3 s (12.9 to 13.9) | 9.1 s (8.6 to 10.7) | 8.5 s (8.1 to 9.9) |
| … of which the proofs' stated waits | 5.2 s (4.9 to 5.4) | 4.6 s (4.4 to 4.9) | 5.1 s (4.8 to 5.6) |
| The console on the screen, whole boot | 3.5 s (5.3 ms a line) | 0.08 s (0.11 ms a line) | 1.1 s |
| The console on the UART, whole boot, interrupts off | 1.3 s | 2.0 s | 0.06 s |
| Left, stated by no line, after the IOMMU stamp | about 3 s | about 2.5 s | about 2.3 s |

**The stated waits after the IOMMU stamp, one processor:** the weights proof (2.0 s), two scheduler windows (0.5 s each), two network retransmissions after their 500 ms timeouts (DHCP and TFTP, 1.0 s), the remapped I/O APIC's three tests (0.4 s), the IPC proof (0.4 s), the display's hand-overs and frames (about 0.4 s), and the timed wait (about 0.08 s).

## 4. The alpha's kernel, two processors, median (least to most)

| | `virt`, AMD (4) | `virt`, Intel (3) | TCG (3) |
|---|---|---|---|
| Whole boot | 47.1 s (46.8 to 47.4) | 46.6 s (45.6 to 47.6) | 32.9 s (32.8 to 34.9) |
| Kernel entry to "IOMMU: translating" | 13.5 s | 14.4 s | 2.2 s |
| The IOMMU stamp to the verdict | 31.8 s | 30.2 s | 28.6 s |
| … of which the proofs' stated waits | 17.1 s | 17.0 s | 17.2 s |
| Screen | 0.04 s (it draws dots, not lines) | 0.04 s | 0.3 s |
| UART | 1.5 s | 2.3 s | 0.1 s |

These match TASKS item 267's 48.5 s and 36.2 s for the package.

**Across all 233 kernel boots,** with 1 to 4 processors online:

| | `virt`, AMD (92) | `virt`, Intel (69) | TCG (72) |
|---|---|---|---|
| Whole boot, median (least to most), p95 | 43.2 s (26.2 to 61.8), 55.2 | 39.4 s (22.3 to 53.3), 50.6 | 26.7 s (11.7 to 41.3), 38.9 |
| "IOMMU: translating" | 14.2 s, p95 14.4 | 14.0 s, p95 15.2 | 2.6 s, p95 3.4 |
| Starting the other processors, one at a time | 16 ms median, 50 ms at most (4 processors) | 13 ms, 44 ms | 15 ms, 50 ms |

## 5. What the logs show

1. **The calibration was a third of a KVM boot,** at least 10.24 s of 26 to 30 s. In run 47297710429 one KVM boot that calibrated against the PM timer discarded one window and reached the IOMMU stamp at 5.1 s, against about 14.2 s for the others. In the three newer runs the PM timer's KVM boots discarded 1,024 windows too.
2. **The development proofs wait on purpose for 6 to 7 s on one processor:** 1.7 s before the IOMMU stamp and 5 s after it. On the alpha's two processors they wait 17 s.
3. **The screen cost 3.5 s of every boot on AMD's guests and 0.08 s on Intel's:** 5.3 ms against 0.11 ms a line, from the same kernel, 47 times slower. That fits the guest's uncached mapping taking effect on AMD's hosts and not on Intel's, though nothing here proves it. It was the evidence for the write-combining experiment (`2026-12-05-rnd-wc-framebuffer.md`), with the advice to measure on AMD's runners.
4. **The quiesce of bus mastering takes 0.8 s on AMD's guests, 1.5 to 2.1 s on Intel's and 0.03 s on TCG.** It probes all 65,536 addresses of buses 0 to 255, by design (threat T4). That is 12 to 32 µs a probe, which fits one exit from the guest for each; not proven. It is a security step, it stays in a production profile, and its cost on hardware is unknown.
5. **The UART costs 1.3 to 2.0 s under KVM,** with interrupts off for about 0.25 ms a section.
6. **Starting processors one at a time costs 11 to 16 ms each.** That is small at 4 processors, and would be about 0.35 s at 32 and 2.7 s at 256 if the figure held on hardware.

## 6. A production profile without the development proofs: an estimate, not a measurement

What it keeps: everything before the kernel; the kernel's start up to the quiesce's end, the quiesce included; a calibration as TASKS item 267 repairs it; a source for the TSC's rate; the processors' start; the IOMMU, ACPI, the drivers and a first frame. What it drops: the proofs, most console lines, and the network's waits on the path.

| Part, one processor | `virt`, AMD | `virt`, Intel | TCG |
|---|---|---|---|
| Before the kernel (measured, as above) | 1.7 s | 2.0 s | 2.2 s |
| Kernel entry to the quiesce's end (measured) | 1.1 s | 1.6 s | 0.1 s |
| The calibration after TASKS item 267 (estimate) | 0.1 to 0.5 s | 0.1 to 0.5 s | 0.1 to 0.5 s |
| The TSC's rate: nothing if another source is decided, 1 to 2 s while it is one RTC second with its wait for the edge (estimate) | 0 to 2 s | 0 to 2 s | 0 to 2 s |
| The IOMMU, ACPI, the drivers, one frame: not separable in the logs (estimate) | 0.3 to 0.6 s | 0.3 to 0.6 s | 0.3 to 0.6 s |
| **Total, estimate** | **3.2 to 5.9 s** | **4.0 to 6.7 s** | **2.7 to 5.4 s** |
| Today, one processor (measured) | 29.4 s | 26.2 s | 13.4 s |

Against the alpha's 47 s under KVM, the saving would be about 41 to 44 s, an estimate.

**"Under 1 s" does not hold on these guests.** The firmware and the loader alone take 1.7 to 2.2 s, and the quiesce 0.8 to 1.5 s. Under 1 s from the kernel's entry is in reach only on TCG here, or on hardware if its quiesce is cheap, which nobody has measured.

**Not shown.** No line gives the loader's own time or the firmware's; the part before the kernel comes from boots that stop early. "Left, stated by no line" is a difference of other figures, not a measurement. The console's counts overlap the phases and are not subtracted from them. In job 145490875274 the runner split the alpha's IOMMU line, which was read by hand: 13,329 ms. The one-processor and alpha rows have fewer than 20 boots a group, so no p95 is given there.

**What would make phase 2 cheap.** If each check's "begins" line that TASKS item 264 adds also carried the milliseconds since the kernel's entry, every CI run would give every phase, with no kernel branch for R&D.

## 7. Afterwards (the coordinating session, 2026-12-07)

- **The calibration (finding 1)** is TASKS item 267's, which landed with batch 18's second part.
- **The screen (finding 3)** led to the write-combining experiment, and from it to TASKS item 274, on `main` since batch 19; see that report's §8.
- **The milliseconds in TASKS item 264's lines** are not in that item's text yet. They are for its contract, when lane A takes it up.
