# Threat model: the system

| | |
|---|---|
| Required by | CLAUDE.md §58 ("Keep a system threat model"), decision item 112, finding 7 of `DESIGN_REVIEW_2026-11-10.md` |
| Covers | Origin Desktop and Origin Server as whole systems: who attacks them, what they hold, what each edition defends, and which component is answerable for each attacker. The three component models stay the authority for their own boundaries: `THREAT_MODEL_SYSCALLS.md`, `THREAT_MODEL_IOMMU.md`, `THREAT_MODEL_ADDRESS_SPACES.md` |
| Written | 2026-11-10, by TASKS item 19a. Most of what it points at is not built: it is written now so that each component is designed against a stated attacker, as §58 and §83 expect |
| Evidence | None of its own. Where a row says **Proven**, the proof is the component model's, under QEMU only. Nothing has run on hardware (§74). Statements about a processor come from `docs/research/2026-11-10-speculation-processor-hardening.md` |
| Checked | Against `main` at `2643bb5a` on 2026-12-07, by the Chief Security Architect session (CLAUDE.md §1, role 16). It corrected the rows that had gone stale and added the tenth attacker, EX13 to EX16, and DS1 and DS2, which record the Founder session's rulings of the same day on the network proof and the test keys. The same day it added EX17 and the rows on typed input, from its ruling on ADR-0022 (Proposed; conditions KB1 to KB13). Each correction names the file and line it was read at, at that commit. One AI session wrote the corrections, and no person has reviewed them |
| Status | The coverage tables record what the documents and the code say today. **The owner accepted the nine acceptances at the end on 2026-11-10, as recommended** ("Accept all", to one question that covered them and ADR-0017's nine; decision sheet items 133 to 141). Accepting them built nothing: every state below is unchanged |

## Words used for state

| Word | Meaning |
|---|---|
| **Proven** | A boot proof or boot test with a negative control exists, under QEMU. The component model or `SOURCE_PROVENANCE.md` records it |
| **Boot-tested** | A boot proof exists; no control is recorded |
| **Built** | Code exists and runs in the boots; no proof is aimed at this attacker |
| **Designed** | An accepted ADR or a rule of CLAUDE.md says what to build; nothing is built |
| **Nothing** | No design and no code |

## What is being protected

| # | Asset | Held where |
|---|---|---|
| S1 | What people store: files, settings, mail, keys they keep | Storage; nothing encrypts it yet |
| S2 | What programs hold while they run: memory, open objects, messages in transit | The kernel's address spaces, handles and channels |
| S3 | Secrets that open other things: passwords, storage keys, recovery keys, session tokens | Not designed (§57, §59) |
| S4 | The system's own integrity: the loader, the kernel, services, installed software, their configuration | Signed images (ONBF); the boot chain (ADR-0002) |
| S5 | Authority: what each principal may do | Handles and their rights; capabilities; the administrator's elevation |
| S6 | Availability: the machine starts, runs and can be repaired | Boot proofs (ADR-0013); recovery (§65), not built |
| S7 | Trust in what Origin and publishers ship: root, release and kernel keys; publisher identities | Not created yet; signing tools exist for test keys |
| S8 | Privacy: what the machine tells anyone else | §61's rules; no telemetry exists |
| S9 | On a server: its workloads, each administrator's actions, and the record of them | Not designed |

## Who the attackers are

| Name | Who | Can | Cannot, by assumption |
|---|---|---|---|
| **A network peer** | Anything that can send the machine a packet or answer one: a host on its network, a router on the path, a client of a service it runs | Send anything, at any rate; replay, drop and reorder; pose as any address | Break the cryptography the profile chooses |
| **A hostile program** | Code running in ring 3 with whatever its manifest was granted: a malicious application, one from an unverified publisher, a first-party service that has been taken over | Run any instruction ring 3 allows, with any timing, on every processor it is given; make any call; time anything it can see | Run in ring 0; hold a handle it was not given |
| **A hostile or compromised device** | A device inside the machine with altered firmware, or one somebody plugs in | Issue any bus transfer and any interrupt; answer its driver with anything; claim to be another kind of device | Change the processor or the platform firmware |
| **A thief, machine off** | Holds the hardware, powered off or hibernated, for as long as they like | Remove and copy every storage device; change what is on them; replace parts | Know a secret that is in nobody's possession but the owner's |
| **A thief, machine locked** | Holds a machine that is running with its session locked, or asleep in memory | All of the above, and attach devices, press keys, restart it, and reach its memory with equipment | Unlock the session |
| **Someone with brief access** | Minutes alone with a machine that then goes back to its owner | Start it from other media, change firmware settings, add or swap hardware, alter the boot partition | Stay to watch |
| **A stolen publisher key** | Whoever holds a registered publisher's signing key | Sign anything in that publisher's name and identifier space | Sign as Origin, as another publisher, or attest a driver |
| **A compromised update server** | Whoever controls what the distribution point sends, and when | Serve old, altered or mixed files; serve different machines different things; withhold; watch who asks | Sign as a release key |
| **A server's own administrator** | A person with administrative authority on an Origin Server, acting in bad faith, or whoever took their account | Everything the role allows | Act as another administrator without that person's credential |
| **A hostile contribution or build environment** | Whoever sends a pull request to this public repository (CLAUDE.md §6), or controls a dependency, the toolchain or a CI runner | Propose any code, test, document or workflow file. A pull request's own workflow files are the ones that judge it (`CONTEXT_PROTOCOL.md:46`, TASKS item 229) | Merge into `main` without the merge rule's check and the word item 441 requires; sign as a release key |

Two parties are not attackers here because nothing defends against them: the platform firmware, and for a virtual machine the hypervisor under it. Acceptance AC1 names them.

## What each edition defends

**Defends** means the design intends to stop it. **Limits** means it bounds the damage or makes it visible. **Accepts** means it does not try, and says so by name below.

| Attacker | Origin Desktop | Origin Server |
|---|---|---|
| A network peer | **Defends.** Nothing listens by default. Every packet is parsed as hostile. Today the kernel's NIC proof exchanges packets in ring 0 at every boot. The alpha's launcher holds those packets to QEMU's isolated user network, and a virtual machine rewired to another network brings any peer within reach until the proof holds itself to QEMU's own network (EX13, DS2) | **Defends.** The remote administration endpoint and remote desktop are the only listeners, and both authenticate every connection (ADR-0014 S5). **Limits** a flood: a server stays up as far as its quotas reach |
| A hostile program | **Defends** other programs' memory, objects and authority, and the kernel. **Limits** what leaks through timing and speculation | The same. Its programs are fewer and chosen by an administrator, and they include services that face the network |
| A hostile device | **Defends** memory and interrupts from any device. An external device gets nothing until it is authorized | The same. The devices a baseboard controller presents are its console, and are trusted as the console is (AC1) |
| A thief, machine off | **Defends** what is stored, once storage encryption exists. **Accepts** the loss of the hardware | **Defends** the same: disks leave data centres |
| A thief, machine locked | **Limits.** The session stays locked. This model asks one thing of §32's design: a device attached to a locked machine gets no DMA and no driver. **Accepts** that secrets in memory can be read with equipment (AC2) | A running server in someone else's building is that operator's (AC8) |
| Someone with brief access | **Limits.** A changed boot chain does not start, or starts and is seen to have changed. **Accepts** added hardware (AC3) | The same, and a baseboard controller is a standing form of this access (AC1) |
| A stolen publisher key | **Limits.** The software can do only what its manifest declares and the user or administrator grants; revocation quarantines it | The same |
| A compromised update server | **Defends** what is installed, its freshness and its direction: only signed, unexpired and never older. **Accepts** that updates can be withheld for a while (AC9) | The same |
| A server's own administrator | Not an attacker: on a desktop the owner is the administrator | **Defends** two things: every action is tied to the person who took it, and the rules for signed code hold against an administrator too. **Accepts** that an administrator can read what the system can read (AC7) |
| A hostile contribution or build environment | **Limits,** with the gates of `cargo xtask check` and the merge rule. No person reviews code yet | The same |

## Which component covers each attacker

| Attacker | Comes in through | Covered by | State |
|---|---|---|---|
| A network peer | Packets to the machine | The network stack and a firewall (§54). Today the kernel's own NIC proof runs in ring 0 at every boot that finds a virtio-net card, the alpha's kernel among them (`framekernel/src/kernel.rs:538-541`). It takes a DHCP lease from whatever server answers, sends ARP and an ICMP echo, and downloads a file over TFTP (`virtionet.rs:1290`, `:915`, `:1186`), with `net.rs`, `dhcp.rs` and `tftp.rs` parsing what comes back. It checks only the card's vendor (`virtionet.rs:1426-1440`), not that the network is QEMU's own. `tcp.rs` runs on loopback only (`kernel.rs:1099`), and `dns.rs`, `json.rs` and `deflate.rs` are not called. The alpha's launcher gives QEMU's isolated user network, `-netdev user,id=net0,restrict=on,tftp=net` (`developer-tools/alpha-package/src/launcher.rs:418, 455`), and a test of the package's start script holds that line (`developer-tools/alpha-package/tests/start_script.rs:547`). Where the stack belongs is TASKS item 23. The proof is to hold itself to QEMU's own network (TASKS item 288: role 16's ruling R1 to R6, accepted by the Founder session under item 440 on 2026-12-07; `SECURITY_FINDINGS.md`, SF-1). Fuzz targets for these parsers are TASKS item 285 | **Built** as proof code, with host tests. Not yet fuzzed, and not yet held to QEMU's network. Under the alpha's launcher, its only peer is QEMU's own network. A developer's boot, or a rewired machine, is reachable from any peer until R1 to R3 are built (DS2). No model of a hostile peer. No firewall |
| | A service that listens | On a server: the remote administration endpoint and remote desktop, each with an ADR and a threat model of its own (ADR-0014 S4, Amendment 1) | **Designed** in outline |
| | A protected connection | The cryptographic profile's transport (TASKS item 27) | **Nothing** |
| A hostile program | System calls | `THREAT_MODEL_SYSCALLS.md` | **Proven** or boot-tested row by row. Open: E11, E12, V2, I2 (Partly), O10, C10, C12, C13, D8 and D11 (`THREAT_MODEL_SYSCALLS.md:47, 48, 96, 105, 88, 201, 203, 204, 221, 224`). Accepted there: I3 and W12 (`:106, :151`). E8 is **Proven** for every pinned process (`:44`). O2 is closed for step 4 by absence (`:80, :300`) |
| | Its own address space | `THREAT_MODEL_ADDRESS_SPACES.md` | **Proven** and modelled. Open: T16's per-initiator part (`THREAT_MODEL_ADDRESS_SPACES.md:71`); T44, a kernel bug writing a sealed or executable frame through the direct map (`:72`, TASKS item 51); and the closure list's T3, T10 and PCID rule (`:139-146`). T15 is *Limited* by the system-call model's M8 (`:70`). Accepted there: T49 (`:92`) |
| | The services it can reach | The directory its launcher builds; the kernel's stamp on every message (ADR-0011 N9; the system-call model's D and W rows) | **Proven** in part. Open: D11 |
| | Starting other programs | The launch capability, a base image with no command interpreter, an empty environment (ADR-0011 Amendment 1) | **Designed** |
| | Other programs' windows, input and clipboard | The compositor's rules (CLAUDE.md §52, decision item 116) | **Designed** as rules. No compositor. Since TASKS items 239 and 242, the kernel lends the whole screen to one boot-proof program at a time (ADR-0021 G1 to G4; `THREAT_MODEL_SYSCALLS.md` S1 to S15, `:272-294`). That program can draw a false report or a false prompt (EX14). **No key reaches the kernel or any program today:** the keyboard's interrupt is not connected, and the controller's start clears it (`framekernel/src/i8042.rs:12-13, 139-142`). ADR-0022 (Proposed, 2026-12-07) would lend the keyboard with the display, to the same one program, with Control+Alt+Delete filtered in the kernel before any queue. Role 16 approved its threats with conditions KB1 to KB13 (the Founder session decides) |
| | The processor's speculation, and timing | `ADR-0017`, accepted on 2026-11-10, and its Amendment 3 (the Transient Scheduler Attacks, decision item 482) | **Built:** Z1, Z2, Z3, Z5, Z9 and Z10 (task 19b; ADR-0017, its status, line 5), and Amendment 3's VERW (TASKS item 272; `framekernel/frame/src/cpu.rs:1275, 1328, 1349, 2525`). They run under QEMU's software processor and as KVM guests, and no control has been read back on a processor in scope (row I2 stays Partly). **Not built:** Z4, Z6, Z7, Z8 and Z12 |
| | Its package, and what it asks for when installed | ONBF's tiers, declared capabilities and sandbox (ADR-0001 Decision 4; `ONBF.md` §7.7) | **Designed**. The container's parsers are built and host-tested; nothing installs a package |
| | Code it makes executable | The Code Integrity Table, built once at boot from the images the loader verified, with no call that adds to it (ADR-0002 Amendment 8, F4 and F5; `framekernel/src/cit.rs:1-13`). Only the listed pages of a sealed image can be mapped executable, and each is checked against its page hash the first time it is filled (`THREAT_MODEL_SYSCALLS.md` M1 and E13; TASKS items 244 and 245) | **Proven** under QEMU, by the component rows. Open: T44, a kernel bug writing such a frame through the direct map (`THREAT_MODEL_ADDRESS_SPACES.md:72`) |
| | Devices, through the SDK | Rights for dangerous operations (ADR-0015 D3) | **Designed** |
| | Using everything up | Quotas (ADR-0005 P11) | **Boot-tested** for channels and queued messages (O1). Open: O2 |
| A hostile device | DMA and interrupts | `THREAT_MODEL_IOMMU.md` | **Proven** for confinement and for remapped interrupts. Open: T5, T6, T8, T9, T11, T15, T19, T23 |
| | What it tells its driver | Each driver's checks; mutation runs over the parsers (TASKS item 3); third-party drivers in user mode only (ADR-0001 Decision 2) | **Built** for NVMe, virtio-net and PCI. No user-mode driver exists |
| | Being plugged in | External-device authorization (§32; decision item 9) | **Nothing**. No hot-plug exists |
| A thief, machine off | The storage devices | Storage encryption with keys that are not on the disk (§21, §40; TASKS item 27) | **Nothing** |
| A thief, machine locked | The lock screen | The session and the compositor (§52, §57) | **Nothing** |
| | Ports | External-device authorization; the IOMMU model | As above |
| | Memory | Nothing (AC2) | **Nothing** |
| Someone with brief access | The boot chain | Secure Boot with Origin's keys (ADR-0002 B7, Amendment 1); the loader's check of the kernel's signature (B2) | The loader's check is **Proven**, with a test key: Origin's own keys do not exist yet. Keys in firmware and a first stage: **Designed**. The only trust store that boots anything holds two test keys, one for the kernel's role and one for the first program's, whose private halves are derived from public text (`boot/uefi/src/trust.rs:3-12`). The alpha's package uses that loader (`developer-tools/xtask/src/package.rs:233`), and a loader that holds them can only be build 0 (`trust.rs:63-66`). So no image built today stops this attacker (DS1) |
| | A boot chain changed all the same | Measured boot, and secrets sealed to what was measured (ADR-0002 Amendment 2, TASKS item 28) | **Nothing**; the amendment is not written |
| | Firmware settings, added hardware | Nothing (AC1, AC3) | |
| A stolen publisher key | A signed package or update | Capabilities and tiers bound what the software may do; revocation is signed data with an expiry; a driver also needs Origin's attestation (`ONBF.md` §7.4 to §7.7) | **Designed**. No record yet shows a user that a key signed something unexpected: the transparency log is reserved for a later phase |
| A compromised update server | The update channel | Signed manifests under a threshold of release keys; expiry against freezing; a security version against rollback (CLAUDE.md §64; `ONBF.md` §7.6, §8.1) | **Designed**. The security version is not checked yet (decision item 120) |
| A server's own administrator | The management interfaces | A process for each remote session under that administrator's principal (ADR-0014 Amendment 1, A3); elevation (ADR-0014 S5); rights for dangerous operations (ADR-0015 D3) | **Designed** |
| | Unsigned code in ring 0 | Third-party drivers never run in the kernel; only verified code is mapped executable (ADR-0001 Decision 2; ONBF-R4) | **Designed**; the loader's half is **Proven**. In ring 3, the Code Integrity Table above |
| | The record of what they did | An audit record an administrator cannot quietly change | **Nothing** |
| A hostile contribution or build environment | The source, its dependencies and the build | `cargo xtask deny` and the supply-chain gate (`developer-tools/xtask/src/supply_chain.rs`); a `Cargo.lock` holding only this workspace's packages (`AGENTS.md` §3); the reproducible loader (item 31); workflows with no `pull_request_target`, no secrets and no self-hosted runner (checked by search of `.github/workflows/` at `2643bb5a`); the merge rule (TASKS item 229); branch protection (item 439) | **Built** in part. Open: review by a person (§1), and release signing with the key ceremony (§60) |

## What the component models put out of scope

Each of the three models excludes physical attacks, firmware and side channels, and a kernel already compromised. For the product, each exclusion is either covered somewhere or accepted by name.

| # | Excluded | By | For the product |
|---|---|---|---|
| EX1 | Physical attack with the machine off | All three | **To be covered** by storage encryption, and by a verified boot chain for what cannot be encrypted. Not an acceptance: it is a requirement before M9. Until then whoever holds the disk reads everything on it |
| EX2 | Physical attack on memory while the machine runs or sleeps | All three; the IOMMU model names memory | **Not covered.** Two possible covers, neither designed: dropping storage keys from memory when the session locks or the machine sleeps, and memory encryption where firmware turns it on. **Accepted by name** for now: AC2, to be decided again with the storage-encryption ADR |
| EX3 | Debug ports; hardware added or swapped; signals measured at the machine | The IOMMU model names debug ports | **Accepted by name:** AC3. No software sees or closes a hardware debug port |
| EX4 | DMA through an external port | The system-call and address-space models point to the IOMMU model | **Covered there** (T1, T4 to T9), with that model's open rows. Nothing exists for external devices yet |
| EX5 | A boot chain or firmware setting changed by brief access | All three, as "physical" | **Covered in part:** Secure Boot (Designed) and measured boot (Nothing). What is left is AC3 |
| EX6 | Faults a program induces in memory hardware by how it reads and writes | Named by none of them | **Not covered.** It is a hostile program's attack on a physical weakness. AMD lists a 2025 bulletin on such attacks against DDR5 (AMD-SB-7048; its title and date only were read). **Accepted by name:** AC4 |
| EX7 | Malicious firmware; system management mode; a baseboard controller; a hypervisor under a guest | The system-call and IOMMU models | **Buggy firmware is covered:** its tables are parsed as hostile input (the IOMMU model's T21 and T22; TASKS item 3). **Malicious firmware is accepted by name:** AC1. Measured boot will make a changed firmware visible to whoever checks. Calls into firmware after boot are for ADR-0002's Amendment 2 |
| EX8 | Malicious microcode | The system-call and IOMMU models | Origin loads none today. When it does: only from the signed release (§38), and by the kernel alone; loading it belongs in ADR-0015 D3's list of dangerous operations. Microcode that the firmware loaded is accepted with the firmware (AC1). A vendor's own check can fail: AMD-SB-7033, 2025 |
| EX9 | A kernel already compromised another way | All three | **Accepted with the design:** in a framekernel everything in ring 0 is one trust domain (ADR-0011 N6). What reduces the chance: less code in ring 0 (TASKS item 23), the `unsafe` and no-panic gates; shadow stacks (ADR-0017 Z8) once they are built, though neither the programs' (E11) nor the kernel's are built today. What limits the aftermath: a change on disk fails verification at the next boot (ONBF-R2). A change in memory is not detected; T44 of the address-space model is one such path, and it is open |
| EX10 | Speculative execution | The system-call model lists it as open (I2) | **Covered by ADR-0017**, which the owner accepted on 2026-11-10. Z1, Z2, Z3, Z5, Z9 and Z10 are built; Z4, Z6, Z7, Z8 and Z12 are not. Until its controls are read back on a processor in the declared scope, this stays open for any program that is not first-party (item 213; the system-call model's I2). The toolchain's prebuilt `core`, `alloc` and `compiler_builtins` are outside Z10's rules, accepted by name (ADR-0017 Amendment 1, item 152). Its Amendment 3 (decision item 482, 2026-12-06; TASKS item 272) adds the Transient Scheduler Attacks on AMD's processors: a VERW at every return to ring 3, at the end of every NMI and machine check, and before idle, where the processor needs it; a processor that does not report VERW_CLEAR fails the speculation proof, and the boot names the remedy, or on AMD's family 19H says that it is never reported, even after an update |
| EX11 | Speculative use of a stale translation before a shootdown completes | The address-space model | **Covered by that model's own rule,** by design. A frame is released only after every processor that could hold its translation has answered (T1). So a stale translation, followed for real or on a wrong guess, reaches a frame that still belongs to the space giving it up, or to one that still maps it. No boot can show this: QEMU's processor does not speculate. PCIDs (ADR-0004 H5) would change the argument and reopen it. The argument also needs each IPI to arrive only after the stores it announces are visible. In x2APIC mode the write that sends an IPI is not serializing, so since TASKS item 281 the kernel puts MFENCE then LFENCE before it (owner item 481; `framekernel/frame/src/timer.rs:197-214`; the ledger `docs/research/2026-12-06-x2apic-icr-ordering.md`). QEMU's software processor cannot show that reordering either |
| EX12 | Other side channels: caches and timing, contention between the two threads of a core, power | The IOMMU and address-space models | **Covered in part.** Code that handles secrets must be constant-time (§59). The one such code today, the kernel's generator, keeps to it (ADR-0016 T13), and the cryptographic profile (TASKS item 27) is not written. Sibling threads cannot steer each other's branches (ADR-0017 Z5). Energy counters are not given to unprivileged programs (ADR-0017 Z11). **The rest is accepted by name:** AC5, with TSA-FILL between two busy threads of one core, for which AMD asks nothing (ADR-0017 Amendment 3, decision item 482) |
| EX13 | A hostile peer on whatever network the virtual machine has | Named by none of them: their attackers stop at ring 3 and at devices | **Open, and reachable today.** The NIC proof parses received frames in ring 0 at every boot that finds a virtio-net card (the network peer's row above). The alpha's launcher gives QEMU's isolated user network (the row above). Before QA's final pass on the alpha, the proof holds itself to QEMU's own network (R1 to R6), and TASKS item 285 fuzzes the parsers. What then remains for build 0 is DS2. The hostile-peer model (TASKS item 23) is owed before any build can meet a real network: before any driver for a physical network card, and before any document tells a user to bridge (§54) |
| EX14 | A program that holds the display draws a false report or a false prompt | The system-call model, after S15 (`THREAT_MODEL_SYSCALLS.md:294`) | **Accepted there by name,** while only a boot proof's program holds the display. It ends when the compositor's threat model names a holder (ADR-0021 G4; §52's trusted path), and it is required before any program that is not a boot proof is lent the display. ADR-0022's chord (Proposed) gives the person a way out, not a trusted path: until the compositor's trusted path exists, no first-party program asks a person for a secret through the keyboard (role 16's condition KB6) |
| EX15 | Devices go on after a panic: a command already given to a disk or a network controller completes after the kernel has stopped its processors | The same line (`THREAT_MODEL_SYSCALLS.md:294`) | **Not covered.** §1 asks that device access stop before memory used by the device is released. A panic releases nothing, but leaves DMA running into memory nobody watches, confined by the IOMMU (EX4). Open, for the driver framework (§31) |
| EX16 | A restored snapshot or a cloned virtual machine replays the generator's state, so two machines give the same values | ADR-0016 T10 | **Open,** not reachable today (ADR-0016 R6). The Server's first platform is a guest (ADR-0014 S3). AC8 covers the host's operator reading the guest, not two guests that give the same values. Owed before Origin Server ships |
| EX17 | Keystroke timing: another program sees the keyboard interrupt's effect on a processor it shares, and infers when keys are pressed and, sometimes, what was typed | Named by none of them; ADR-0022 (Proposed) names it out of its own scope | **Not reachable today:** no key is read (the input row above). Once ADR-0022 is built it falls under AC5, which already accepts timing between programs; the system-call model's K15 notes that RDTSC runs in ring 3. Only the holder receives each event's time. **To be decided** in the compositor's threat model, before any prompt for a secret exists |

## Acceptances, by name

Each says what the product does not promise, so each was the owner's to make. **The owner accepted all nine on 2026-11-10, as recommended** ("Accept all"). The last column is the decision sheet's item.

| # | What is accepted | Accepted as | Why | Item |
|---|---|---|---|---|
| AC1 | The platform firmware, system management mode and the processor's microcode are trusted. So is the hypervisor under an Origin guest, and the baseboard controller of a server | **Accepted** | Nothing above them can check them. Measured boot is the answer to a changed firmware, and it detects without preventing | 133 |
| AC2 | While a machine is locked or asleep, its secrets are in memory, and someone who can read memory with equipment gets them | **Accepted for now; decided again in the storage-encryption ADR** | The two covers each have a price: a locked machine that cannot touch its own encrypted data, or a requirement on the hardware. Neither has been researched | 134 |
| AC3 | Tampering with tools: implants, debug ports, bus probes, chips rewritten off the board, and anything measured at the machine | **Accepted** | No software defence exists | 135 |
| AC4 | A program that induces faults in memory hardware | **Accepted; revisited when the list of declared machines exists** | The defences are in the memory and the platform. Whether declared server machines must have error-correcting memory is a hardware decision (ADR-0009) | 136 |
| AC5 | Timing and contention channels between programs, the two threads of one core included. A program can time what it shares with others | **Accepted for programs in general.** First-party code that handles secrets must be constant-time, and that is not waived | AMD's 2026 bulletins on such channels recommend exactly this and no other change, and Intel's guidance for code that handles secrets is of the same kind (the ledger, §3.5 and §3.13) | 137 |
| AC6 | On a processor that lacks the controls ADR-0017 needs, programs are not protected from each other's speculation | **Accepted, for bench machines only** | ADR-0009 already lets no claim rest on such a machine. ADR-0017's question 8 is the same decision (item 131). Step 4's first-party programs run under this acceptance, under QEMU and as KVM guests (item 213). It covers AMD's family 19h, which never reports VERW_CLEAR, so that with no hypervisor it always reads "TSA not mitigated" (ADR-0017 Amendment 3, condition G) | 138, 213, 482 |
| AC7 | An administrator of an Origin Server can read whatever the system can read | **Accepted, with attribution and an audit record as the defence** | The alternative is storage keys held by each user and not by the system, which is a decision for the storage and accounts designs | 139 |
| AC8 | Whoever operates the host of an Origin Server guest, or the building a server stands in, can read and change everything | **Accepted** | The first server platform is a virtual machine (ADR-0014 S3). Guests the host cannot read would need an ADR and hardware Origin does not target yet | 140 |
| AC9 | A compromised update server can withhold updates until the signed metadata it serves has expired | **Accepted** | It cannot be prevented from outside, only noticed | 141 |

## Residuals accepted for development snapshots only

Decided by the Founder session under item 440 on 2026-12-07, as the Chief Security Architect (role 16) proposed them in its rulings on gaps G1 and G2. These are not the owner's own acceptances, and the owner may overturn either. Both hold for images of build 0 only: the alpha, which is a development snapshot and not a release, and developer boots. A loader holding the test keys can only be build 0 (`boot/uefi/src/trust.rs:63-66`).

| # | What is accepted | On these conditions | It ends when |
|---|---|---|---|
| DS1 | Anyone can sign a kernel or a first program that a test-key loader accepts. The private halves of both test keys are derived from public text (`trust.rs:3-12`), and the alpha's package uses that loader (`developer-tools/xtask/src/package.rs:233`). The signature check therefore proves its code path and nothing about who built the image. A secret key would not change that today: the loader is not anchored in firmware (ADR-0002 B7, Amendment 1), so whoever can change the image can change the loader too | Every boot says that the loader trusts a development key (`boot/uefi/src/main.rs:300-304`). The tester page (TASKS item 257) says that this build trusts test keys anyone can sign with, and the file's SHA-256 is published (`docs/ALPHA_PLAN.md`, "Before publishing"). No text calls the snapshot's boot verified, or its signature evidence of where it came from | ORIGINS' own keys exist, with a loader anchored in firmware: item 268's key ceremony (ADR-0002 B7, Amendment 1). The key the alpha ships with stays the owner's decision |
| DS2 | A peer's frames are parsed in ring 0 while the NIC proof runs. That covers the frames that arrive before R1's check can judge the network, and all of them when a peer answers as QEMU's network would and so passes that check, which is no boundary (R4). The parsers are safe Rust, since `framekernel/src` forbids `unsafe` (`framekernel/src/lib.rs:113`) | R1 to R6 are built, TASKS item 285's fuzz targets run, and any crash they find is fixed, all before QA's final pass on the alpha. The alpha's launcher gives QEMU's isolated user network, and the tester page (TASKS item 257) says not to change QEMU's command line | The hostile-peer model and the stack's placement (TASKS item 23) are done, which comes before any physical network card's driver and before any document tells a user to bridge |

## What must exist, and when

| Before | What |
|---|---|
| The first program that is not a boot proof runs in ring 3 (ADR-0011 N14 step 4) | ADR-0017's Z2, Z3, Z5, Z9 and Z10 built (task 19b; under QEMU and as KVM guests in CI, neither of which offers the controls, so no control has been read back on a processor that has it, which item 213 accepts for step 4's first-party programs). The system-call model's own list: D11 (E8 is built and **Proven**: `THREAT_MODEL_SYSCALLS.md:44`). O2 is closed for step 4 by absence: no call creates a thread or a process (item 206) |
| A program that is not first-party runs in ring 3 | ADR-0017's controls read back as written on a processor in the declared scope: row I2 of the system-call model (item 213) |
| The alpha is published | The proof holds itself to QEMU's own network (R1 to R6). TASKS item 285's targets run in CI, and every crash they found is fixed. The tester page (TASKS item 257) says what DS1 and DS2 ask |
| Any build can meet a real network (a driver for a physical network card, or a document that tells a user to bridge), or anything but a boot proof uses the network | A decision on where the stack runs (TASKS item 23), and a model of a hostile peer (EX13) |
| A program that is not a boot proof is lent the display | The compositor's threat model (EX14) |
| A first-party program asks a person for a password or other secret through the keyboard | The compositor's trusted path (§52, decision item 116) and its threat model, with EX17 decided (ADR-0022, condition KB6) |
| Any page tells a person to press Control+Alt+Delete | How each host the alpha's launcher supports sends it into QEMU's window, shown by QA on each, or the page says to close QEMU's window instead (ADR-0022, condition KB7) |
| The compositor is designed (M8) | A threat model for §52's four rules |
| Origin can be installed (M9) | Storage encryption designed and built (EX1), and AC2 decided again with it; accounts and credentials (§57); the Secure Boot keys |
| Any claim about real hardware | The IOMMU model's list; ADR-0017's proofs on a processor in scope |
| Origin Server ships | The remote administration and remote desktop ADRs, each with a threat model; the audit record AC7 rests on; an answer to EX16 |
| The first public release | The update path (M12) with its threat model; the key ceremony (§60) |

## What this does not prove

- **Anything by itself.** It is a map of who is answerable for what. The proofs are the component models', and they are QEMU's.
- That the list of attackers is complete. It is the attackers the design review named, the server's administrator, and a hostile contribution or build environment (added 2026-12-07), with two trusted parties stated.
- That a component marked Designed will meet its attacker. Each needs its own model when it is built (§58).
- Anything about a processor. Those statements come from vendors' documents (the ledger), and no processor in scope has been run.

## References

- `docs/research/2026-11-10-speculation-processor-hardening.md`, for every statement about a processor, and for the two AMD bulletins named above (its §6).
- `docs/adr/ADR-0017-speculation-processor-hardening.md` (accepted on 2026-11-10; not built).
- The three component models, and the ADRs and sections named in each row.
