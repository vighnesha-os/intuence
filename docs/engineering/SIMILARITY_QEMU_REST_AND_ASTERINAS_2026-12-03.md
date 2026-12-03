# Similarity checks 7 and 8: Asterinas's framework, and the QEMU files the first checks missed (2026-12-03)

| | |
|---|---|
| Required by | CLAUDE.md §3 and §6, and TASKS item 224, for check 8. Check 7 was the owner's choice: no log and no record shows that any Asterinas source was read |
| Checked | `main` at `9a8cc2cc`. Check 8: 25 files of `framekernel` and `firmware` (34,998 lines), and `virtionet.rs`. Check 7: all of the project's Rust (560 files, 359,035 lines), and hardest `origin-frame` and `origin-sync` (`framekernel/frame`, 69,579 lines). For both, earlier published versions too |
| Against | **Check 8:** 17 QEMU files, 22,915 lines, that the session logs show were opened and no earlier check compared. **Check 7:** Asterinas's `ostd` folder in two versions, 461 files |
| Checked by | The CTO session, an AI. It writes no project code, now or later. **No person has repeated the comparison** |
| The download | Allowed by the owner on 2026-12-03 in the Founder session ("Yes, compare all"; owner item 458), for exactly the files listed in TASKS item 224's entry. All 478 matched the list's size and Git blob |
| Result | **No copied code, names, comments or file structure was found.** Two design choices agree with Asterinas's: how a request to flush the TLB is packed into one word, and the names of a wait queue's methods. "Where the project and Asterinas agree" describes both, and what cannot be known about them |
| What it corrects | Earlier records counted 18 QEMU files as read, and said that one header was "most likely read". The session logs show 36, and no opening of that header: `AUTHORSHIP_FACTS_2026-12-01.md`, "Corrections from the session logs, 2026-12-03" |
| Sign-off | **Signed by the owner on 2026-12-03,** once for this report and the corrected `docs/AUTHORSHIP.md`: "I read, I sign". The last section says what that means and what it does not |

## What a similarity check cannot prove

The limits are those of checks 1 to 6: finding no marks of copying does not prove independent authorship. Two points matter more here.

- **The code's author is an AI model trained on public code,** which likely includes Asterinas. An idea can come from training without any file being opened. A comparison can show that two designs agree. It cannot show where the writer got one.
- **Asterinas and this project do the same job in the same language.** QEMU is the device and this project is the driver, so closeness would be odd there. Here some is to be expected, so each agreement is listed with its likely source.

## Method and controls

The four aids of check 1: the shape of a function, its names, its numbers, and runs of words found in both. For check 7 there are four more: names defined in both, the methods of types with the same name, runs of assembly instructions, and the constants each side chose. Then reading side by side. A control is caught when it scores above every real pair.

**A first result about the method.** Over the whole tree, one unrelated pair scores high enough to hide a short or loosely rewritten function. So both checks were repeated subject by subject, where the best unrelated pair scores lower. The tables give the figures by subject.

### Check 8: controls

| Subject (pairs) | Planted function | As it is | Every name changed | Parts reordered | Rewritten closely in Rust | Best real pair |
|---|---|---|---|---|---|---|
| virtio (27,918) | `virtio_pci_common_read` | 5.67 / 5.52 | 5.66 / missed | 3.56 / 4.84 | 3.13 / missed | 2.60 / 1.86 |
| PCI (12,267) | `msi_write_config` | 5.54 / 5.66 | 5.52 / missed | missed / 5.66 | 2.78 / missed | 2.68 / 1.10 |

The first number is shape and the second is names. Each control was caught by at least one aid. The last one of the second row was caught narrowly, and over all 210,654 pairs together it would be missed (2.78 against 3.06). The numbers aid caught none.

### Check 7: controls

| Subject (pairs) | Planted function | As it is | Every name changed | Parts reordered | Rewritten closely, other names | Best real pair |
|---|---|---|---|---|---|---|
| Locks, waiting, references (6,588) | `wake_all` | 3.37 / 3.22 | 3.37 / missed | 3.37 / 3.22 | 2.74 / missed | 2.61 / 1.38 |
| Threads and scheduling (9,590) | `park_current` | 3.99 / 4.22 | 3.99 / missed | 3.99 / 4.22 | 3.25 / missed | 2.92 / 1.42 |
| Memory (106,932) | `find_next_impl` | 4.65 / 4.68 | 4.65 / missed | 4.19 / 4.68 | 3.69 / missed | 2.82 / 1.95 |
| IOMMU (9,360) | `enable_queued_invalidation` | 4.42 / 4.53 | 4.42 / missed | 3.30 / 4.53 | 2.98 / missed | 2.78 / 2.20 |
| Processors, interrupts, start (57,200) | `init_periodic_mode_config` | 4.85 / 5.12 | 4.80 / missed | 3.37 / 5.12 | 4.13 / missed | 3.10 / 3.28 |
| Devices, ports, logs (20,992) | the UART's `init` | 3.61 / 3.76 | 3.56 / missed | missed / 3.76 | 3.42 / missed | 2.89 / 1.78 |

Every control was caught by at least one aid. The names aid missed every rewritten form. Shape caught them all, narrowly for locks and for the IOMMU, where the numbers aid caught it too. **What this does not cover:** a function of fewer than 14 steps, and an idea written in a different shape. The first agreement below is one of the second kind. Reading found it, and no aid did.

## Check 8: the 17 QEMU files

- **Code runs of eight words:** none shared, in 97,484, nor in the 5,455 of `virtionet.rs`.
- **Comments and messages:** no shared run of seven words. Seven of five words: general phrases such as "is not a multiple of", and address ranges that AMD's documents define.
- **Names of two words or more in both:** twelve, among them `config_read`, `msix_table`, `threads_per_core` and `notify_off_multiplier`, which is the virtio standard's own word.
- **The highest-scoring pairs** join functions that do different things. Best of all pairs: shape 3.06, names 1.88, numbers 1.55.
- **The versions published right after the reading** (`36d664a0` and `e06e4c95`, both 2026-11-08 UTC) share no code run either. Best: 2.79, 1.87 and 1.55 for each.
- **Read side by side:** `virtio.rs` and the queue set-up of `virtionet.rs` with `virtio_pci_common_read`; the first 194 lines of `ioapic.rs` with `ioapic_internal.h`; the items of `iommu.rs` with `x86-iommu.h`; and `msi_write_config` and the test device's DMA function on QEMU's side. What agrees is names and bit positions from Intel's data sheet and the virtio standard. `ioapic.rs` was in Git before the first request for any other project's source.

**The research agent's note.** One agent read QEMU's AMD IOMMU code for the session that wrote the AMD driver. Its note, which was never in the repository, quotes 358 lines (340 without the blank ones). **None of them is in the public repository or its history.** All 550,983 lines that any commit on any published branch ever added were searched: no whole line of the note is there. Of its runs of ten code words and signs, two are: a QEMU command-line option (`-device amd-iommu,pci-id=`) in `ADR-0007-iommu.md`, and a row of dots in a test tool.

## Check 7: Asterinas's `ostd`

Two versions were compared: the `main` branch on 2026-11-06 (commit `dc583d659489`), the last before this project's first code, and v0.18.0 of 2026-06-03, the last release before the AI model's own knowledge ends. They differ in 122 files. Identical functions were counted once.

**What the aids found:**

- **Code runs of eight words or more:** 363 places, 1,102 of 1,006,059 windows, the longest 17 words. Those read are the forms Rust itself asks for: formatting a type, a guard's `deref`, `GlobalAlloc`'s signatures, `len` beside `is_empty`, imports, and the header of a test module. The three with any content are the fields `bus`, `device` and `function` of a PCI address, and the first bytes of a gzip file.
- **Comments and messages:** three runs of nine words, 14 of seven and 35 of six. The longest are the name Intel gives a CPUID leaf ("Time Stamp Counter and Nominal Core Crystal Clock Information") and the title of a section of its manual. The others read are ordinary phrases, such as "is not aligned to the page size".
- **Names:** of the 1,764 names of two words or more that `origin-frame` and `origin-sync` give to things, 47 are also among `ostd`'s 2,999. They are the specifications' words (`context_table`, `fault_reason`, `host_address_width`), Rust's (`into_inner`, `get_mut`), or ordinary kernel words (`page_table`, `send_ipi`, `yield_now`). The rest of the kernel shares 24 of 2,866.
- **Types with the same name** (`Dmar`, `Capability`, `ContextEntry`, `CpuLocal`, `Scheduler`, `Segment`, `UserContext` and others) have different methods and mostly different meanings: `Scheduler` is what a wait queue needs from the kernel here, and the run queues there; `Segment` is a TCP segment here, and a run of page frames there. The exceptions are the locks (`new`, `lock`, `try_lock`, `read`, `write`) and the wait queue, below.
- **Module layout:** `origin-frame` is a flat list of almost 60 modules, named mostly after the hardware or the table they handle. `ostd` is a tree of about 20 (`mm`, `task`, `sync`, `irq`, `io`, `boot`). Where both have a module (`sync`, `smp`, `tlb`, `heap`), its contents are arranged differently.
- **The public interface.** `ostd` offers tasks, typed page frames with reference counts and metadata, address spaces changed through a cursor, locks with a type for what they disable, and read-copy-update. `origin-frame` has none of these: page frames come from a bitmap and have one owner, address spaces have a bounded number of page tables, and its locks disable nothing.
- **Assembly:** 1,025 lines here and 1,962 there. With the registers counted, one run of six instructions is shared: four compare-and-jump pairs in a test program. The entry from user mode differs in which registers it saves, in what order and where.
- **Function pairs:** 2,431,924 over the kernel, the loader and the firmware crates. The highest-scoring pairs of each subject were looked at, and six were read line by line. They do different things, or program the same register in different ways.
- **Earlier versions:** `a03df129` (2026-11-07, with the first wait queue), `9efadd2e` (2026-11-08, when that moved into `origin-sync`) and `8358beb1` (2026-11-09, when `origin-frame` was made). They are no closer: best 3.46, 2.98 and 3.33, and the code runs they share are the same kinds of Rust form.
- **No `.rs` file on any branch has ever named Asterinas or `ostd`.**

**Read side by side.** Here: the wait queue, the spin lock, the first half of the reader-writer lock, the flush request, the heap, the entry assembly, the VT-d register names and the functions that enable a unit, and parts of the stack, serial, user-memory and ACPI code. There: `sync/wait.rs`, `sync/spin.rs`, `sync/guard.rs`, `user.rs`, the entry and switch assembly, most of `heap/slab.rs` and `tlb.rs`, about half of the IOMMU registers and faults, and some ten more functions.

## Where the project and Asterinas agree

1. **How a TLB flush request is packed.** This is the closest resemblance found. Both sides put a request into one 64-bit word: the address of a page, with the number of pages in the low 12 bits, which a page's address leaves free, and all ones for "flush everything". Both stop listing pages at 32. Here it is `Request` in `origin-sync`'s `shootdown.rs` (`e2b04e8d`, 2026-11-09).
   - **What differs:** the code, the names and the comments. This project stores the count less one, and has a second special value, for "everything but global pages". Its reason is to publish a request by one store; Asterinas's is to save memory. This project sends one request at a time and waits for every answer by its number. Asterinas keeps a list of requests for each processor and an answer flag.
   - **What the log shows:** before it wrote the file, the session had opened only this project's files and Loom's, and had made no web request since it began that morning.
   - **A published source for the technique:** Microsoft's specification of its hypervisor's interface defines the same packing for [flushing a list of addresses](https://learn.microsoft.com/en-us/virtualization/hyper-v-on-windows/tlfs/hypercalls/hvcallflushvirtualaddresslist), with the count less one, as here. The log does not show the session opening that either.
   - **What cannot be known:** whether the AI model knew the idea, or the number 32, from Asterinas, from that specification, or from elsewhere. No specification sets the number.
2. **A wait queue's names:** `WaitQueue` with `wait_until`, `wake_one` and `wake_all`, since `a03df129` (2026-11-07, 16:54 UTC). The code differs throughout: a fixed array of thread names under one lock here; a list of shared wakers, each with its own flag, there. The session's log shows no other project's source before the next day. Here too, the model may have known the names from Asterinas or from another kernel.
3. **The VT-d interrupt table's size field.** Both check that the number of entries is a power of two, count its trailing zeros, take one away, and check that the result is at most 15. The field is defined as "2 to the power S+1 entries" in four bits, and this is the direct way to write that in Rust.
4. **Two addresses.** Both start the other processors at `0x8000`, and both end user memory one page below 2^47. The first is a free choice that many kernels make. The second avoids a known trap of returning to an address at the very top, and this project's comment gives that reason.
5. **The spin lock's two steps:** an exchange with "acquire" order, and a store with "release" order. It is the textbook form.

**The idea of a framekernel itself** comes from Asterinas's published work. The README credits it.

## What was not read

The aids covered everything listed under "Checked". The rest of Asterinas (its services, its drivers and its other crates) was not downloaded, and neither were the parts of `ostd` for processors this project does not support. Most of `ostd`'s memory code (its page-table cursor, frame metadata and `dma`), its read-copy-update and its boot code were not read beside this project's, beyond the functions named above.

## Licences, read from the files

| Files | Licence the header states |
|---|---|
| QEMU: `hw/i386/pc.c`, `pc_q35.c` and `x86.c`; `hw/pci-host/q35.c`; `hw/timer/i8254_common.c` | MIT |
| QEMU: `hw/intc/ioapic_internal.h`, `hw/timer/hpet.c` | LGPL, version 2.1 or later |
| QEMU: `target/i386/tcg/tcg-cpu.c` | LGPL, version 2 or later |
| QEMU: `hw/misc/iommu-testdev.c` and its header, `tests/qtest/amd-iommu-test.c`, `tests/qtest/bios-tables-test.c`, `hw/pci/msi.c`, `include/hw/i386/x86-iommu.h`, `hw/nvme/ctrl.c` | GPL, version 2 or later |
| QEMU: `hw/virtio/virtio-pci.c` | GPL, version 2; contributions after 2012-01-13, version 2 or later |
| QEMU: `include/hw/pci/pci_device.h` | None stated in the file |
| Asterinas: all 461 files | MPL-2.0. Four trap files in each version say "MPL-2.0 OR MIT", because they began as another project's MIT code |

## The downloaded files

| Set | Files | Bytes | SHA-256 of the files joined in the order of their names or paths |
|---|--:|--:|---|
| QEMU: 16 files at v11.1.0 (commit `84f07211cc5b`), and `tcg-cpu.c` at v11.1.3 (`005c61c0ef6f`) | 17 | 719,722 | `922b17a2185459e6596988988e36d09d73cf5d321c66ec603ac647c6088accab` |
| Asterinas, `main` on 2026-11-06 | 242 | 1,597,006 | `86636ec4eb4e74236a331237a569298d91fdbf0fc8569364be3d3fe3b48863eb` |
| Asterinas, v0.18.0 | 219 | 1,388,771 | `2453ab1a5b649a332d714535b4dfce9b553d0e128fa0e1a82a4ca985ce852918` |

They were kept in a read-only scratch folder outside the repository, never run, and deleted on 2026-12-03 at 04:39 UTC, with the planted controls and the copies of earlier versions. This report names short identifiers and quotes no code. The CTO session's own log, on the development Mac, still holds the parts that session printed to read them. A session that writes code must not open that log.

## Sign-off (CLAUDE.md §3, decision item 121)

| | |
|---|---|
| Checked by | The CTO session (an AI that writes no project code), 2026-12-03 |
| Signed off by a person | The owner, 2026-12-03, in the Founder session. Asked "Have you read the new statement and the report, and do you sign them?", the owner answered "I read, I sign" |
| What was signed | This report as it stood at commit `aeed3558`, and the statement as it stood at `8ab894e8`. Since then only the lines about the signature have changed |
| What the signature means | The owner has read this report and accepts it as the project's check |
| What it does not mean | That the code is proven original, or a legal opinion. It is not a review of the code: no person has made one |
