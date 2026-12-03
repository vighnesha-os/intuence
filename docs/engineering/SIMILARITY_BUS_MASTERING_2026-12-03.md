# Similarity check 4: bus mastering and PCI, against the six references read for them (2026-12-03)

| | |
|---|---|
| Required by | CLAUDE.md §3 and §6; TASKS item 224, check 4 |
| Checked | On `main` at `742b3759`: `framekernel/frame/src/pci.rs` and `dma.rs`, and `framekernel/src/pcie.rs` (3,717 lines). Also the same files at `36d664a0` (2026-11-08), where bus mastering was first handled, and every document of the repository that speaks of bus mastering, against the `linux-support` file |
| Against | QEMU v11.1.0 (commit `84f07211cc5b`), `hw/pci/pci.c` and `hw/pci/pcie.c`; Linux commit `4444f8541dad`, "efi: Allow disabling PCI busmastering on bridges during boot"; two EDK II changes of 2017, `831556328571` and `6fb8ddd36bde`; and `pci_express/configuration_space/Command.rs` of the `linux-support` crate, as it stood when version 0.0.25 was published. 5,607 lines |
| Checked by | The CTO session, an AI. It writes no project code, now or later. **The owner has read this report and signed it. No person has repeated the comparison** |
| The download | Allowed by the owner on 2026-12-03; `SIMILARITY_IOMMU_2026-12-03.md` has the details |
| Result | **No copied code, names or structure was found in the files compared, and no copied sentence.** Four points where the two agree are listed below. The AGPL-3.0 file has its own section |
| Sign-off | **Signed by the owner on 2026-12-03,** once for checks 1 to 6 together: "Read them, I sign". The last section says what that means and what it does not |

The limits are those of check 1's report: finding no marks of copying does not prove independent authorship. Two more apply here. The Linux patch was read as posted to a mailing list in December 2019, and the version compared is the one that was merged. The `linux-support` file was read on docs.rs, and the records do not say which version was shown; 0.0.25 is the newest.

## The AGPL-3.0 file

`Command.rs` declares the bits of one PCI register, with long comments that follow the PCI Express specification. It was read on 2026-11-08 for what the Bus Master Enable bit does, because the specification is not public.

- **Code:** the file has six constants and no functions. The project's `pci.rs` has the same register's bits 0 to 2, under other names. Their positions are fixed by the standard.
- **Wording:** no run of six words or more is shared with the project's code or with any of its documents. Two runs of five words are shared with one comment in `pci.rs`: "issue memory and I/O" and "memory and I/O requests". Four runs of five words are shared with the research ledger.
- **That comment** says in three lines what the file says in about fourteen: an endpoint may issue requests, a bridge may forward them, and interrupt messages stop because they are memory writes. These are the standard's facts, in the project's words.

## Controls

The aids are check 1's. One QEMU function, `pci_bar_address`, was planted in four forms, and compared with 6,579 real pairs.

| Planted | Shape | Names | Numbers |
|---|---|---|---|
| The function as it is | 4.83, caught | 4.94, caught | missed |
| With every name changed | 4.75, caught | 0.00, missed | missed |
| With its statements reordered | 3.09, caught | 4.94, caught | missed |
| Translated closely into Rust, with other names | 4.10, caught | 0.32, missed | missed |
| **Best score of any real pair** | **2.46** | **1.11** | **1.10** |

The numbers aid has nothing to work with here: the function has no distinctive constant.

## What the aids found

- **Code runs of eight words:** none shared, in 11,243. Comments share no run of seven words, and five of five words: the two above, two parts of "is not a power of two", and a list of capability names.
- **Names of two words or more in both:** `memory_region` and `memory_space`.
- **The version of `36d664a0`** scores no higher and shares the same five runs.
- **With test code included,** one test that builds masks for sizes scores 3.00 on names against a QEMU function, for the words "assert", "memory" and "size".

## Where the two agree

1. **The facts about the Bus Master Enable bit,** described above.
2. **Reading the register, testing the bit, clearing it and writing it back.** EDK II's removed function does that for each device, and so does `clear_bus_master`. Any code that clears a bit does. The project also writes zeros to the status half, reads the register back to see whether the bit stuck, and reports both; EDK II does not.
3. **The purpose:** stopping devices before the operating system's IOMMU is on. The records say it was taken from the Linux discussion "for reasoning only". The designs differ. Linux asks the firmware for its PCI devices and clears the bit on bridges, sparing bus 0 and graphics; the project walks configuration space itself in the kernel, clears the bit on every function, and waits for pending transactions.
4. **The way a bridge's bus numbers are read,** which the standard fixes.

## Read side by side

`pci.rs`'s bus-mastering part, and the first half of `pcie.rs`'s `quiesce`. Beside them: the whole `Command.rs`, the two EDK II changes, most of the Linux change, and five QEMU functions that the ledger names. The rest was covered by the aids.

## Licences, read from the files

| File | Licence |
|---|---|
| `hw/pci/pci.c` | MIT |
| `hw/pci/pcie.c` | GPL, version 2 or later |
| The Linux change | The file it adds says GPL version 2 |
| The two EDK II changes | None stated in the changes. The project's other files read for TASKS item 224 say BSD-2-Clause-Patent |
| `Command.rs` | Its header points to the project's `COPYRIGHT` file. crates.io gives AGPL-3.0 |

## The downloaded files

The six files, joined in the order of their names in the scratch folder, have the SHA-256 `7b611ed35fbe3359202101d3946141a1d989d83b6953eed54442913b51f70b8b`. They, the planted controls and the copies of the earlier versions are deleted. This report quotes two phrases of five words from comments, and no code.

## Sign-off (CLAUDE.md §3, decision item 121)

| | |
|---|---|
| Checked by | The CTO session (an AI that writes no project code), 2026-12-03 |
| Signed off by a person | The owner, 2026-12-03, in the coordinating session. Asked "After reading them, do you sign the six similarity reports in PR 118?", the owner answered "Read them, I sign" |
| What was signed | The six reports as they stood at commit `eec7f5c1`. Since then only the lines about the signature have changed |
| What the signature means | The owner has read the reports and accepts them as the project's check |
| What it does not mean | It does not say that the code is proven original, and it is not a legal opinion. It is not a review of the code: no person has made one |
| What the owner was told first | `SIMILARITY_IOMMU_2026-12-03.md` has the list, for all six reports |
