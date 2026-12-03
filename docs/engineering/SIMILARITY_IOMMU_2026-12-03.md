# Similarity check 1: the IOMMU drivers, against the QEMU files read for them (2026-12-03)

| | |
|---|---|
| Required by | CLAUDE.md §3 (the rules for reading reference code) and §6; TASKS item 224, check 1 |
| Checked | On `main` at `742b3759`: `framekernel/frame/src/` `vtd.rs`, `amdvi.rs`, `dmar.rs`, `ivrs.rs`, `iommu.rs`, `iommu/amd.rs` and `reserved.rs`, and `framekernel/src/virtio.rs` (12,243 lines). Also the first published versions of the first six, and the test-only crate `origin-test-reserved-memory` |
| Against | Nine files of QEMU v11.1.0, commit `84f07211cc5b4fc6a371559bf8a5de4fb068e648`, 17,699 lines: the seven that the research ledgers say were read on 2026-11-08, and two headers that `intel_iommu.c` relies on and no record lists |
| Checked by | The CTO session, an AI. It writes no project code, now or later (the coordinating session's ruling, 2026-12-03). **The owner has read this report and signed it. No person has repeated the comparison** |
| The download | The owner allowed it in that session on 2026-12-03 ("Yes, allow the downloads"), for the 28 files listed in TASKS item 224's entry. All 28 matched the list's size, and its Git blob where the list gives one. The two headers were allowed separately the same day: asked "Allow two more QEMU header files (about 47 KB)?" in the Founder session, the owner answered "Yes, allow them". Both matched the listed size and blob |
| Result | **No copied code, structure or wording was found in the files compared.** Eight points where the two agree are listed. Two of them are in the first published version only: two short lists, of register bits and of fault codes, that have the same entries in the same order as QEMU's header. The entries are Intel's, and both lists were corrected against Intel's specification the same day |
| What the records missed | `intel_iommu_internal.h` was most likely read on 2026-11-08 and not recorded ("The two headers") |
| Sign-off | **Signed by the owner on 2026-12-03,** once for checks 1 to 6 together: "Read them, I sign". The last section says what that means and what it does not |

## What a similarity check cannot prove

It looks for the marks that copying leaves. Finding none does not prove independent authorship (CLAUDE.md §6).

- **C against Rust.** Text does not match across two languages, so the aids compare names, numbers and the shape of functions, and the side-by-side reading carries more weight.
- **The writer's training.** The code was written by an AI model trained on public code, which likely includes QEMU. And for these modules §3's split did not exist yet: the sessions that wrote them had read QEMU's files.
- **The role differs.** QEMU's files are the device: they read the structures a driver writes. The project's are the driver. That makes close copying less likely and also harder to see.
- **Only these files** were compared, and no other project's.

## Method

1. **Four aids,** short scripts kept in a scratch folder outside the repository. They read files as data and run nothing from them.
   - **Shape:** each function reduced to its control flow, operators and numbers, and each pair scored by how much of that sequence they share, weighted by length.
   - **Names:** the words inside identifiers, weighted by how rare they are.
   - **Numbers:** constants and masks, weighted the same way.
   - **Runs:** runs of eight code words, and runs of five and seven words of comments and messages, found in both.
2. **Controls,** to see what the aids can catch. One QEMU function of about 100 lines, `vtd_irte_get`, was planted in four forms in a scratch folder, which was deleted afterwards.
3. **Reading side by side.** In full, leaving out tests: `vtd.rs`, `amdvi.rs` from its capability header on, and `dmar.rs` up to its `parse`. In part: `ivrs.rs` (its blocks, its `parse` and how an entry covers a device), and ten functions of the two drivers, among them those in the highest-scoring pairs. Beside them, 38 of QEMU's functions, its DMAR and IVRS builders among them.

## Controls

There were 329 project functions and 604 of QEMU's. Of the project's, 161 are long enough to score, which gives 65,366 pairs. A control is caught when it scores above every real pair.

| Planted | Shape | Names | Numbers | Eight-word code runs |
|---|---|---|---|---|
| The function as it is | 5.62, caught | 5.51, caught | 1.79, caught | 322 of 322 |
| With every name changed | 5.62, caught | 0.04, missed | 1.79, caught | 0 of 235 |
| With its parts reordered | 3.20, caught | 4.91, caught | 0.69, missed | 239 of 322 |
| Translated closely into Rust, with other names | 3.29, caught | 0.21, missed | 1.79, caught | 0 of 191 |
| **Best score of any real pair** | **2.70** | **1.95** | **1.61** | **0 of 35,618** |

Each control was caught by at least two aids. The margin for the translation is not wide (3.29 against 2.70), so a looser adaptation could pass below it. That is why the reading matters.

## What the aids found

- **Code runs:** none shared, in 35,618.
- **Names:** 11 identifiers of two words or more are in both: `snoop_control`, `scalable_mode`, `context_entry`, `memory_region`, `caching_mode`, `requester_id`, `entry_size`, `acpi_table`, `source_id`, `dma_remap` and `device_id`. They are the specifications' terms or ordinary words.
- **Comments and messages:** three runs of seven words, all parts of the title of Intel's specification. Fourteen runs of five words: that title, names of registers and structures, the file name `hw/i386/intel_iommu.c`, which the project's comments cite, and two ordinary phrases.
- **The highest-scoring pairs** join functions that do different things. For example, `map`, which allocates an address and writes a page-table entry, scores beside QEMU's loop that notifies listeners of an unmapped range.
- **The first published versions** (commits `6a39520b`, `38c288e3`, `313fa35d` and `6e2426af`, 2026-11-08) were checked too, in case closer code was rewritten later. They score no higher: 2.69, 1.95 and 1.61, with no shared run in 19,491.
- **With the project's test code included:** 2.70, 2.20 and 1.61. The 2.20 is a test of the global command register, whose bits have the specification's names.
- **The reserved-memory fixture:** 2.61, 1.44 and 1.39, with no shared run in 6,760. This agrees with the verdict of `REVIEW_T40_2026-11-13.md`, which compared it with one of these files.

## Where the two agree

1. **The order of three checks.** `vtd.rs`'s `interrupt_index` and QEMU's `vtd_interrupt_remap_msi` both decode a remappable interrupt message. Both refuse an address with upper bits set, then one without the `0xFEE` prefix, and then look at the format bit. This is the closest resemblance found. Each check is the specification's, and going from the top of the address down is the natural order, but the order is not forced. After that they differ: the project refuses reserved data bits before it adds the subhandle, and refuses an index past 16 bits; QEMU adds first, lets the index wrap, and checks the reserved bits later.
2. **Permissions combined at every level** of a page walk, and the arithmetic that turns an address into a table index. Both specifications require the first, and the second is the only way to write it.
3. **Two test constants,** `QEMU_CAP` and `QEMU_ECAP` in `vtd.rs`'s tests, describe the capability registers QEMU offers. Their comment names QEMU's `vtd_cap_init` as the source. They list the fields from the lowest bit up, which is not QEMU's order.
4. **A test table,** `qemu_q35()` in `dmar.rs`'s tests, describes the DMAR that QEMU builds, and its comment names `build_dmar_q35`. It is built with the test's own helpers, and puts the I/O APIC's entry first, as QEMU's table does.
5. **A captured table,** `QEMU_IVRS` in `ivrs.rs`'s tests, is 192 bytes that the kernel read from QEMU's firmware at run time. It is QEMU's output, kept as test data.
6. **A fact about the emulator** in `framekernel/src/irq.rs`: QEMU's I/O APIC sends no requester ID, so its VT-d model records `0xFFFF`. The comment names the two QEMU functions that show it.

7. **The first published list of global-command bits,** nine names in the header's order. Not in today's code in that form.
8. **The first published set of fault codes,** which ended where QEMU's list ends. Today's is longer.

Points 3 to 5 are in test code only and never ship. Point 6 is a constant and its comment. Points 7 and 8 are lists of Intel's names and numbers, explained under "The two headers".

## The two headers

`intel_iommu.c` includes `hw/i386/intel_iommu_internal.h` and uses the types of `include/hw/i386/intel_iommu.h`. They hold QEMU's register offsets, bit names, fault codes and entry layouts, and no functions to compare. So the comparison is of names, comments and lists.

- **Names:** six identifiers of two words or more are in both, all the specification's terms. Comments and messages share no run of five words, and seven of four words, such as "write 1 to clear".
- **The fault table, today.** `fault_reason` in `vtd.rs` has 25 codes. QEMU lists 20 of them in its first two groups, and one the project does not have (`0E`). The project's other five (`27` to `2B`) are not in QEMU's list. The descriptions are the project's own: QEMU's "Encountered compatible IR request while disabled" is "compatibility-format interrupt blocked" here. Where they share words, the words are the specification's, such as "context" and "reserved".

**Was the header read?** The Founder session asked which of two explanations the evidence supports: that the header was read and not recorded, or that the values were measured. **It supports the first,** though it does not prove it.

- **The test constants** `QEMU_CAP` and `QEMU_ECAP` hold values that only the header defines: the fault records at `0x220`, one fault record, an address-mask limit of 18. They are in the first commit of the encodings (`6a39520b`), and the ledger records no experiment that could have supplied them.
- **The first published fault table** (the same commit) had exactly QEMU's codes for these two groups except `0E`: `01` to `0D` and `20` to `26`. It stopped where QEMU's list stops, although Intel defines `27` to `2B`.
- **The first published list of global-command bits** had nine names: `TE`, `SRTP`, `SFL`, `EAFL`, `WBF`, `QIE`, `IRE`, `SIRTP` and `CFI`. They are the header's nine, in its order. They are Intel's names in Intel's bit order, but Intel's current revision no longer defines `SFL` and `EAFL`.

The second and third points could also come from an older edition of Intel's specification, which the author, an AI model, may have recalled. The first could not. The ledger says the specification's text could not be read when that commit was written, and that the structures were taken "as implemented by QEMU".

**What happened to the lists.** Commit `50563b8c`, about four and a half hours later, compared every encoding with Intel's Rev 5.20, removed `SFL` and `EAFL`, and added codes `27` to `2B`. Today's two lists follow the specification and not the header.

## What was not read

- `iommu.rs`, `iommu/amd.rs`, `reserved.rs` and `virtio.rs` were not read in full. The aids covered all of them. QEMU has no driver to compare the two drivers with.
- Of QEMU's 604 functions, 38 were read. The aids covered the rest.
- The parts of QEMU's files that deal with scalable mode, nested translation and virtio queues have no counterpart in the project's code.

## Licences, read from the files

| File | Licence its header states |
|---|---|
| `hw/i386/intel_iommu.c`, `intel_iommu_internal.h`, `amd_iommu.c`, `amd_iommu.h`, `x86-iommu.c`, `acpi-build.c`; `include/hw/i386/intel_iommu.h`; `hw/virtio/virtio-bus.c` | GPL, version 2 or later |
| `hw/virtio/virtio.c` | GPL, version 2, with no "or later" |

These fill the fields that `framekernel`'s row in `SOURCE_PROVENANCE.md` gives as not recorded. The row itself is edited once the batch that is landing has changed it.

## The downloaded files

They were kept in a read-only scratch folder outside the repository and deleted on 2026-12-03 at 01:14 UTC, after the last of checks 1 to 5. The planted controls and the copies of the first versions are deleted too. The nine files, joined in the order of their names in that folder, have the SHA-256 `68028ece7d37b8821a287dc5fd28262b656951fe4e9d127ed93f3d61ab842ed2`; the seven without the two headers, `9fa862f2887bdf56d1249bc28740add33b0f69df1c007b917062cf9148c3c4f1`. Nothing of QEMU's is added to the repository by this check: this report names short identifiers where a match needed naming, and quotes no code.

## Sign-off (CLAUDE.md §3, decision item 121)

| | |
|---|---|
| Checked by | The CTO session (an AI that writes no project code), 2026-12-03 |
| Signed off by a person | The owner, 2026-12-03, in the coordinating session. Asked "After reading them, do you sign the six similarity reports in PR 118?", the owner answered "Read them, I sign" |
| What was signed | The six reports as they stood at commit `eec7f5c1`. Since then only the lines about the signature have changed |
| What the signature means | The owner has read the reports and accepts them as the project's check |
| What it does not mean | It does not say that the code is proven original, and it is not a legal opinion. It is not a review of the code: no person has made one |
| What the owner was told first | The list below, for all six reports |

**What the owner was told before signing,** beside each report's result:

- Check 1: `intel_iommu_internal.h` was most likely read on 2026-11-08 and not recorded. Two short lists in the first published version had the same entries, until they were corrected from Intel's manual that day.
- Check 2: the order of Arrow Lake's three model numbers is the one in Linux's list, and not the one in Intel's table.
- Check 5: some facts of the graphics protocol came from EDK II's header, and this was recorded at the time.
- An AI made the checks, and no person had reviewed them.
- What signing means: the owner has read the reports and accepts them as the project's check. It does not say that the code is proven original, and it is not a legal opinion.
