# The alpha's package: the formats it is written in (2026-12-03)

Read for TASKS item 253 by lane B's session, each document's terms first (CLAUDE.md §3, §16 and §17). What follows is in this project's words.

## Which documents

| Document | Identity | What was read | Its terms |
|---|---|---|---|
| UEFI Specification 2.11 | The owner's local copy | §13.3 to §13.3.4.5 (printed pages 462 to 467) | Read and paraphrased, not redistributed |
| PKWARE's .ZIP File Format Specification (APPNOTE), 6.3.10 of 2022-11-01 | SHA-256 `0b993022a7d320a0bf704e6980bea36fafd17a6066ab994db0a0c16278a50cd6`, read in memory from PKWARE's site | §1, §4.1, §4.2, §4.3.1 to §4.3.8, §4.3.12, §4.3.16, §4.4.1 to §4.4.7, §4.4.15 to §4.4.24, and the start of Appendix D | §1 permits its use for products that read and write ZIP files. The document itself may not be reproduced |
| ECMA-107, 2nd edition, June 1995 | SHA-256 `afecc9c9d5cd2eca8030101f1bf1f2a21f6e72ba0337857bb0f3ecdef8b8e25b`, read in memory from Ecma's site | The front pages, the contents, and §11.3.5 and §11.3.6 (a file's time and date) | None found in it |
| Microsoft's FAT32 File System Specification, 1.03 of 2000-12-06 | SHA-256 `b17d66c796d9cd3070adf4ccbc00add5a8b6b6f5491fe8ea949df778fce60172` | **Its cover, contents and licence agreement only** | Using it means accepting an agreement. Nobody has accepted it, and nothing after the agreement was read |

## What was found

- **UEFI's file system** is FAT32 for a system partition, and FAT12 or FAT16 for removable media. Firmware must support all three. The size of the medium decides the variant, as Microsoft's document defines it, and UEFI sends the reader there.
- **ECMA-107 does not cover that.** It has FAT12 and FAT16 with short names only.
- **So there is no FAT writer yet.** The coordinating session ruled on 2026-12-03 that nobody accepts Microsoft's agreement, and that the first package holds the boot partition as a folder of two files, which QEMU presents as a disk. A disk image waits for M9 and the owner.
- **ZIP:** a file that stores its members as they are needs three records: one before each member, one for each in the central directory, and one at the end. The sizes and the CRC-32 stand in the first record too when they are known before it is written, so no record has to follow the data.
- **The time fields** are MS-DOS's. Their range begins in 1980, so the package's fixed time is the first day of 1980.
- **An execute bit is a convention.** The APPNOTE leaves the external attributes to the host system that "version made by" names. For UNIX, programs put the file's mode in the upper 16 bits. That is from general knowledge and not from the document, so a test unpacks the file with the system's own tool and reads the modes.

## For P3: where a QEMU's firmware is, and what its window can do (2026-12-04)

Read by lane B's session on the day it wrote the start file. Both are descriptions of an interface, published for the programs that start QEMU. Nothing was copied from them but the names that the interface has.

| Document | Identity | What was read | Its terms |
|---|---|---|---|
| QEMU's `docs/interop/firmware.json`, the form of the lists that say where firmware is | The text of `master`, SHA-256 `a3f5a6a69ffc9ea673fae4832fadd2adf08d8efd98c63c5a8f0e45eee0b30381`, at qemu.googlesource.com. Release 11.1.3's says the same in other line breaks | All of the part on the lists' fields and on the order of the folders. It describes a form and has no program in it | GPL 2.0 or later |
| QEMU's manual: "Invocation", `-display`, and "Disk Images", its part on FAT | The pages of `master` at www.qemu.org, and `qemu-system-x86_64 -help` of the installed 11.1.3 | The options of the Cocoa, GTK and SDL windows, and the part on a folder shown as a disk | GPL 2 |

- **A list names one firmware:** its interface (`uefi`), the processor and the machines it is for, its features, and how it is loaded: a file of code and a file of variables to copy, each with its format.
- **Three folders hold lists:** QEMU's own share folder, the computer's, and the person's. A file in a later one hides the file of the same name in an earlier one, and an empty file hides it with nothing in its place. The files are tried in the order of their names.
- **Two features rule a firmware out here:** one with Secure Boot keys already in it refuses a loader that is not signed with them, and one that needs system management mode needs a machine that this one is not.
- **QEMU refuses an option of `-display` that the window does not have,** so it is given only where that QEMU's own help lists it. `zoom-to-fit` makes the picture follow the window's size. Cocoa and GTK have it, off by default, and SDL does not.
- **A folder shown as a disk** (`fat:`) is read only unless the option says otherwise. The manual warns against names outside ASCII in it, and against a change of the folder while the machine uses it. The package's two names are ASCII, and nothing writes there. With `readonly=on`, a SATA disk refuses it at the start ("Block node is read-only") and a virtio disk takes it. That was tried with 11.1.3 on the development Mac, and is not from a document.
