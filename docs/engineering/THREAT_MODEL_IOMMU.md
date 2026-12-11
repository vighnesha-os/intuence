# Threat model: DMA and interrupt remapping

| | |
|---|---|
| Required by | CLAUDE.md §58 ("Threat-model every privileged interface"), §32, §47 |
| Covers | In `framekernel/frame/src/`: `iommu.rs`, `iommu/amd.rs`, `dma.rs`, `pci.rs`, `vtd.rs`, `amdvi.rs`, `dmar.rs`, `ivrs.rs` and `reserved.rs`. In `framekernel/src/`: `dma.rs` and `pcie.rs`. ADR-0007 |
| Written | 2026-11-08, **after** the implementation. §58 and §83 step 12 expect this during design. |
| Evidence | QEMU only. "Proven" below means a boot proof with a negative control under QEMU 11.1. Nothing has run on hardware (§74). Every VT-d encoding has been checked against Rev 5.20 (research ledger, last section). |

## What is being protected

- Kernel memory, other processes' memory and other devices' DMA buffers.
- The IOMMU's own structures: root, context and device tables, page tables, interrupt remapping tables, invalidation queues, command buffers and event logs.
- The CPUs' interrupt state: nothing outside the kernel should choose a vector, a destination or a delivery mode.

## Who the attackers are

| Actor | Can | Today |
|---|---|---|
| A hostile or compromised internal PCIe device (for example, malicious NVMe or NIC firmware) | Issue any DMA or MSI, reply to the driver with anything | The main threat. |
| A hostile external device (Thunderbolt, USB4, hot-plug; compare Thunderclap, NDSS 2019) | All of the above, and it is attached by whoever holds the machine | No external or hot-plug support exists yet. |
| A buggy first-party kernel driver (kernel-mode drivers are first-party only, ADR-0001) | Program a device with a wrong address | In scope, as error rather than malice. |
| A third-party user-mode driver (§47) | Would ask for DMA mappings | No such interface exists yet. It needs its own ADR. |
| Firmware | Supplies the DMAR/IVRS and may leave devices or units running | Trusted to describe the platform, but its tables are validated. |

**Out of scope:** physical attacks on memory or debug ports, malicious CPU microcode, a kernel already compromised some other way, and side channels.

## Threats

Status: **Proven** (boot proof and control, QEMU), **By design** (no proof), **Open**.

### DMA

| # | Threat | Defence | Status |
|---|---|---|---|
| T1 | A device reads or writes memory it was not given | Default deny; one domain per device; only the driver's own pages are mapped. Rests on T25 | **Proven** |
| T2 | A device keeps using a page after it is unmapped | The unmap invalidates, drains and waits before returning (I5). No driver unmaps yet, and no DMA page is ever freed, including one whose map failed | **Proven** (control C1) |
| T3 | A device reaches the IOMMU's own tables | They are never mapped in any domain | By design |
| T4 | **Early-boot DMA.** A device the firmware left bus-mastering writes memory before translation is on | `pcie::quiesce` clears Bus Master Enable on every function (bridges too) as soon as the kernel can reach configuration space, before the IOMMU, the timer or any other processor; the IOMMU then comes up before SMP start. Drivers set the bit again only through `DeviceDma::enable_bus_master`, after attaching. | **Partly.** Proven in QEMU for a function that honours the bit: boot proof and controls C1–C10, ledger `docs/research/2026-11-08-bus-master-quiesce.md`. Two windows remain (below) |
| T5 | **A unit the firmware left enabled** (pre-boot DMA protection). Bring-up refuses it, which leads to T6 | None | **Open** |
| T6 | **Fail-open.** If bring-up fails, or no DMAR/IVRS exists, DMA runs unconfined. That includes a unit with no second-stage translation (`SSTS` clear). It is reported, and the boot test fails. On a unit with `ECAP.IRREQ`, turning remapping off also blocks every MSI | A present IOMMU that fails, an unreadable DMAR or a failed quiesce refuses every driver (`DeviceDma::attach`). With no DMAR or IVRS at all, internal devices still bind (sheet item 9) | **Partly** |
| T7 | A device claims its addresses are already translated, through ATS (Thunderclap's Linux bypass) | ATS is never enabled. VT-d context entries use translation type 0, which blocks Translated and Translation Requests (Rev 5.20 §9.3). AMD device table entries leave `I` clear, which the decoder enforces | By design |
| T8 | **Peer-to-peer.** Traffic between devices under a shared switch, or between the functions of one device, never reaches the IOMMU | None: no file in `framekernel` names ACS (TASKS item 287, finding A-22). Peer traffic that passes through the root complex is translated first (VT-d Rev 5.20 §3.17). QEMU cannot show this | **Open.** Settled before any claim about real hardware (the Founder session's ruling on TASKS item 324, 2026-12-11). What closing it needs: ACS1 to ACS6, below |
| T9 | **Requester-ID spoofing.** Isolation assumes the source ID is genuine | None: needs ACS's check of requester IDs on the ports above the device, which VT-d advises software to turn on in root ports (Rev 5.20 §3.12.3). QEMU cannot show this | **Open.** As T8: ACS1 to ACS6, below |
| T10 | A device behind a PCIe-to-PCI bridge carries a different source ID | VT-d: not handled, so its DMA faults (fails closed). AMD-Vi: the IVRS alias is used | Partly |
| T11 | A device overwrites a page it only needed to read | None: every mapping is read/write (I4) | **Open** |
| T12 | A device reaches kernel data that shares a page with its buffer (compare Markuze et al., ASPLOS 2016) | `DeviceDma::page` allocates whole pages. But `iommu::map` is crate-visible, so kernel code could misuse it | By design |
| T13 | A device changes shared memory after the driver checked it | Drivers validate what a device supplies, and hostile-ring tests exercise it. Virtio rings are read with volatile accesses and received frames are copied once before parsing. Most kernel-side refusals are host-tested only | Partly |
| T14 | Firmware requires a device to reach reserved memory (RMRR, IVMD) | Since TASKS item 40 (2026-11-12): when a driver attaches the device, its domain identity-maps every range the firmware names for it, with the firmware's permissions, before the device's entry turns present. An IVMD's read-only range stays read-only. An exclusion range is identity-mapped, read and write, and never let through the exclusion registers. The IOVA window keeps clear of these pages, and they are never unmapped. A range is mapped only if T26's checks pass; otherwise the devices it names are still refused at attach (fails closed). A device with no driver still gets no entry (I2), and its bus mastering is cleared at enumeration (I12). So a firmware-owned device still stops when translation comes up: USB legacy emulation under SMM, or an integrated GPU scanning out the firmware framebuffer (ADR-0010's console goes dark there). Research ledger `docs/research/2026-11-12-reserved-memory-identity-maps.md`; R1–R5 accepted by the owner on 2026-11-13 (ADR-0007 Amendment 1, decision items 247 to 251). The boot proof writes only into pages the test-only step filled, so on a real machine it never writes memory the firmware keeps for itself (TASKS item 40's review, M2) | **Proven** for attached devices (QEMU, both IOMMUs, with ranges a test-only firmware step plants; boot proofs and controls, `SOURCE_PROVENANCE.md`, "Identity maps for firmware-reserved memory"). **Open** for firmware-owned devices without a driver: R1's option (b) together with I12's exceptions, at hardware qualification |
| T15 | IOVAs run out: 1 GiB per device, and they are not reused | None. No driver maps per request yet | **Open** |

### Interrupts

| # | Threat | Defence | Status |
|---|---|---|---|
| T16 | A device writes to the interrupt range to raise any vector or delivery mode (compare Wojtczuk and Rutkowska, 2011) | Interrupt remapping: only an IRTE decides, with fixed delivery. Compatibility format stays blocked (`CFI` clear), which QEMU does not enforce | **Proven** for remapped messages; needs hardware for compatibility format. **No cover where remapping is off**, by the firmware's INTR_REMAP flag or a unit without ECAP.IR. A device's write to the interrupt range is then an interrupt in compatibility format, with the vector, destination and delivery mode it wrote (VT-d Rev 5.20 §3.15, §5.1.4). Today drivers still bind there, and a machine with both kinds of unit loses interrupts behind a remapping unit (SF-20; TASKS item 311). **Decided, not built** (the decision sheet's dated note under item 9, 2026-12-11): such a machine is outside the declared scope and is named so at boot; external and hot-plugged devices are refused bus mastering there, with M10's authorization; remapping is on in every unit or in none; and a unit that reports IRREQ must remap. **Accepted by name** (RM7): on such a machine, an internal device with hostile firmware can raise any vector, NMI or INIT on any processor. CI and the alpha boot with remapping on, AC-11 excepted (role 16, 2026-12-11) |
| T17 | A device uses another device's IRTE | VT-d: every IRTE checks the source ID. AMD-Vi: a device reaches only its own table | **Proven** (controls C6, C7) |
| T18 | A forged source ID on an I/O APIC interrupt | VT-d: the IRTE checks the DMAR's source ID, but QEMU's I/O APIC sends none, so the check cannot run. AMD-Vi (TASKS item 296): only the I/O APIC's DeviceID, from its IVRS special device entry, reaches its interrupt table, and a PCI function that shares a special device's DeviceID is refused attach and interrupts. The boot proof lends the table to another DeviceID, with the I/O APIC's own entry on a copy without the PIT's IRTE, and no PIT interrupt arrives. Limits: for those 100 ms the lent table, with IRTEs 65 and 69 present, hangs off a DeviceID no attached function holds, so a device that forges requester IDs could raise 0x41 or 0x45, on every image that runs the proof on an AMD machine with an IOMMU; the redirection entry's destination field is 0, unused under IntCtl 10b but APIC ID 0 were the entry ever passed unremapped, with 0x41 or 0x45, vectors the kernel handles; the pass bits for NMI, INIT, ExtInt, LINT0 and LINT1 are the firmware's, read back at boot (0 under QEMU) | VT-d: needs hardware. AMD-Vi: **proven** under QEMU's software processor (TCG) only (TASKS item 296's controls). Under KVM the I/O APIC's interrupts bypass QEMU's AMD-Vi, so its steps 3 and 4 show only the lend, the guard, the return and the read-back, as for VT-d (`ci-control/t296`, run 48543370117, jobs 149140981144 (ubuntu-24.04) and 149140981492 (ubuntu-26.04)). The fault records, the forged-ID window and each machine's pass bits need hardware |
| T19 | A device floods its own interrupt vectors | None: no rate limit | **Open** |
| T20 | A torn IRTE is read while being written | Present is written last on the normal path. Only the boot proofs rewrite a present entry | By design |

### Firmware and operation

| # | Threat | Defence | Status |
|---|---|---|---|
| T21 | A malformed DMAR or IVRS | Validated whole before use; mutation soaks | **Proven** (host) |
| T22 | Firmware over-reports capabilities | AMD-Vi requires both the register and the IVRS to agree. VT-d trusts `CAP` | Partly |
| T23 | **An attack goes unnoticed.** Faults are blocked and recorded, but `take_faults` is only called by the boot proofs, so a runtime fault is never read or logged (§69) | None | **Open** |
| T24 | A stuck unit stalls the kernel | Each invalidation waits at most 100 ms with interrupts off, then fails. A failed unmap never hands the page back, so it cannot be reused. An NVMe poll no longer holds the driver lock with interrupts off | Partly. On VT-d, after about 128 timed-out invalidations, the queue's tail laps its head, since IQH is never read and no broken latch is set. A later invalidation can then report success for one that never ran, so an unmap could hand back a page that a device still reaches. Latent: nothing unmaps today (SF-24, Medium; TASKS item 310; role 16, 2026-12-11) |
| T25 | A device reports BAR values that aim the kernel's own register writes at RAM, at ECAM or at an IOMMU's registers | A memory BAR is used only if non-zero, naturally aligned, at most 1 GiB and clear of RAM, of the platform's reserved ranges and of other BARs; `map_mmio` refuses RAM. A BAR moved after sizing is not noticed | **Proven** (host controls and one boot control). Limit: a refused BAR is not turned off. A function the firmware left decoding keeps answering the refused range, and its driver's `enable_memory` turns decoding on for the whole function; the expansion ROM BAR is neither read nor checked. A misplaced range is refused for the kernel's own use, but the function still answers it. A hostile device ignores its Command register anyway, so this is defence in depth (A-22; TASKS item 324, lane A, after item 308) |
| T26 | **Firmware names "reserved" memory a device should not reach**: RAM the kernel allocates or reclaims, the IOMMU's own registers or another platform register range, the interrupt range, or more than the domain can address. An identity map would then hand a device that memory | `reserved::check`, once at bring-up, for every range. Every page must lie in memory the memory map calls Reserved, RuntimeCode or RuntimeData (VT-d §8.4 asks firmware for exactly that). The range must lie outside the interrupt range and, under AMD-Vi, outside the special range of 48882 Table 3. It must be clear of the IOMMUs', the APICs', the HPET's and every ECAM window's registers, inside the domain's address width, and at most 4 GiB long. If devices may write it, it must also be clear of every firmware table the kernel already holds as a Rust reference (the DMAR, the IVRS and the rest `vm::firmware_bytes` has lent; TASKS item 40's review, M1). A range that fails is reported by name and never mapped. Its devices are refused at attach. A device's ranges that ask for one page to be both mapped and never mapped refuse the device too, and so do ranges that add up to more than 4 GiB for one device. A device that shares an AMD-Vi alias with one attached first must find all of its ranges already mapped there. Memory a device may write is never handed out as a Rust reference, in either order: `vm` keeps lent and device-writable memory under one lock, `firmware_bytes` refuses memory a device may write, and a grant of writes over a lent table is refused; the proof reads such memory with volatile reads. No device's BAR may sit inside an accepted identity range (review L3) | **Proven** (host tests at every boundary, of both orders of lending and granting, and of a BAR inside an identity range; at boot, a range in RAM, one in the interrupt range and one over the table copy the kernel holds refused by name; controls that skip the memory-map check or the record of lent tables fail the boot) |

### T4 in detail: what remains

- **From ExitBootServices to the end of the clearing**, any device the firmware left bus-mastering can write all of memory. In QEMU that is about 18 ms after kernel entry (the loader's own time after ExitBootServices was not measured; most of the 18 ms is the boot report going to a serial port under TCG). The kernel cannot shorten this past the point where it can map configuration space; only the firmware can close it (pre-boot DMA protection, which is T5's problem), or a loader that clears bus mastering before ExitBootServices (rejected for now, ADR-0007 I12).
- **Against a device that ignores its Bus Master Enable** (hostile, or broken) clearing the bit does nothing: only a bridge above it, or the IOMMU, stops it. Translation is on 2.3–2.4 s after kernel entry in QEMU, before any application processor starts and before the loader's memory is reclaimed. Before it, such a device can still write memory, including the root table and queues the kernel builds in ordinary memory just before enabling translation. VT-d's Abort DMA Mode (`ECAP.ADMS`, Rev 5.20 §3.4.4) can enable remapping before those tables exist, but QEMU cannot prove it; bringing translation up earlier otherwise needs a time base the IOMMU code does not have before the RTC proof (ledger §7).
- A function that keeps Transactions Pending set past the 100 ms deadline is named in the report; its outstanding requests can only return data to the device itself.

**QEMU cannot show** a bridge's Bus Master Enable stopping traffic (the bridge's bit is not on the DMA path in QEMU's model) or a real Transactions Pending bit (it never reads set): ledger §3. The bit-level behaviour rests on the vendor datasheets and memory of the specification (ledger §2); **hardware qualification must check it.**

### T8 and T9: what closing them needs (role 16, 2026-12-11)

The Founder session ruled on 2026-12-11, under item 440, that ACS is settled before any claim about real hardware (TASKS item 324, finding A-22). Nothing in `framekernel` names ACS at `4f1fe3c3`. Intel's VT-d specification, Rev 5.20, read in memory on 2026-12-11, says the following, paraphrased:
- With remapping on, a peer request that passes through the root complex is translated first, and its peer target is decoded from the translated address (§3.17). What escapes the IOMMU is traffic routed below the root complex: by a switch between its ports, or inside a device with several functions.
- Software is advised to turn ACS on in PCIe root ports, so that the devices below them cannot forge other devices' requester IDs (§3.12.3). Every root-complex integrated device must carry a requester ID of its own, so each can have a domain (§3.12.4).
- Root ports, and root-complex integrated endpoints with several functions, may offer further peer controls through ACS (§3.17). A root port's ACS can also block translated requests before they reach the IOMMU (§4.2.2); the IOMMU already refuses them (T7).

A search of AMD's IOMMU specification 48882, revision 3.11, finds no mention of ACS. The ACS capability's registers are defined in the PCIe Base Specification, which the project does not hold: it is PCI-SIG's, and the project spends nothing (CLAUDE.md §3).

- **ACS1. A source first.** Before lane A builds, the Chief Researcher finds a free, legitimate source for the registers: the vendors' own datasheets for their root ports and switches. Without one, ACS is reported "not supported" (§3), and T8 and T9 stay open.
- **ACS2. Turn it on.** On every root port, switch downstream port and multi-function device that has the capability, turn on the controls that check requester IDs, block translated requests, and send peer requests and completions up toward the root complex. Leave off every control that permits direct peer traffic. Read each one back.
- **ACS3. Groups.** One pure function, from the topology and the controls read back, puts functions that nothing separates into one group. A function stands alone only if every port above it has those controls on, and its own device separates its functions where it has several. A single-function root-complex integrated endpoint stands alone (§3.12.4, §3.17); one with several functions stands alone only if its own ACS separates them. Host tests cover each shape. A control plants a switch without ACS, whose functions today's code would treat as separate.
- **ACS4. Report.** The boot names every group of more than one function, and says that per-device isolation does not hold inside it. No claim of per-device isolation on a real machine rests on a function in such a group.
- **ACS5. External devices.** With M10's authorization (sheet item 9, with SF-20's RM5), an external or hot-plugged device may master the bus only in a group of its own.
- **ACS6. Internal devices in a shared group: role 16's proposal.** They bind, as item 9 and SF-20's (a2) let internal devices bind, and the residual is accepted by name: a device with hostile firmware can reach the registers of the other devices in its group, and, by forging their requester IDs, their DMA buffers. The alternative is to refuse them, which costs a machine whose ports lack ACS those devices. The Founder session decides when item 324's ACS half is taken. Until then the residual is open.

Today, CI's QEMU machine puts each device on the root bus or alone behind one root port (`developer-tools/xtask/src/emulator.rs:151-200` at `4f1fe3c3`), so no group holds more than one function, and QEMU could not show peer traffic anyway.

## What must be closed before real hardware

1. **T4** (the windows above), **T5 and T6.** Today confinement can be absent exactly when firmware or bring-up misbehaves, and is always absent before translation turns on.
2. **T8 and T9.** The per-device isolation claim is unproven on any machine with a PCIe switch, or with a device of several functions that ACS does not separate. The Founder session's ruling on TASKS item 324 (2026-12-11) puts ACS here: ACS1 to ACS5 built, and ACS6 decided.
3. **T14.** Identity maps exist for attached devices (TASKS item 40, 2026-11-12), so a USB or integrated-graphics driver can attach a device that needs one. Still open: firmware-owned devices with no driver, which I12 stops at enumeration. Their exceptions are a hardware-qualification decision (R1 (b)).
4. **T23.** Blocked attacks should at least be logged.
5. **T16 where remapping is off.** SF-20's decision built: RM1 to RM4, and RM6's code side (TASKS item 311).

**Accepted for bench boots on rented servers only** (decision item 230, 2026-11-12): T4's two windows, T5, T6, T8, T9 and T23, by name. Such a server holds no device of an attacker's and no data of value. The acceptance does not reach a volunteer's machine, a release, or any claim about hardware, and T14 is not accepted: identity maps close it, and the deadline of items 8 and 12 holds for rented servers too (item 229). The plan is `docs/research/2026-11-12-first-bare-metal-boot.md`.

Before external devices are supported: T8, T9, and §32's external-device authorization (sheet item 9), with SF-20's RM5: no external or hot-plugged device masters the bus while remapping is off. Before third-party drivers: a capability-checked DMA interface, under its own ADR and threat model.

## References

- Markettos et al., *Thunderclap: Exploring Vulnerabilities in Operating System IOMMU Protection via DMA from Untrustworthy Peripherals*, NDSS 2019: <https://www.csl.sri.com/~neumann/ndss-iommu.pdf>
- Wojtczuk and Rutkowska, *Following the White Rabbit: Software Attacks Against Intel VT-d Technology*, 2011: <https://theinvisiblethings.blogspot.com/2011/05/following-white-rabbit-software-attacks.html>
- Markuze, Morrison, Tsafrir, *True IOMMU Protection from DMA Attacks: When Copy Is Faster Than Zero Copy*, ASPLOS 2016: <https://www.cs.tau.ac.il/%7Emad/publications/asplos2016-iommu.pdf>
- Peleg, Morrison, Serebrin, Tsafrir, *Utilizing the IOMMU Scalably*, USENIX ATC 2015: <https://www.usenix.org/conference/atc15/technical-session/presentation/peleg>
- Intel, *Virtualization Technology for Directed I/O Architecture Specification*, Rev. 5.20 (D51397-019), §3.12.3, §3.12.4, §3.17 and §4.2.2, on ACS and peer requests. Read in memory from the specifications folder on 2026-12-11 by role 16, and paraphrased above.
- On ACS and peer-to-peer isolation (secondary source; the PCIe specification was not read): <https://docs.redhat.com/en/documentation/red_hat_enterprise_linux/7/html/virtualization_deployment_and_administration_guide/sect-iommu-deep-dive>
