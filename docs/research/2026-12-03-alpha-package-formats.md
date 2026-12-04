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
- **QEMU refuses an option of `-display` that the window does not have,** so it is given only where that QEMU's own help lists it. `zoom-to-fit` makes the picture follow the window's size. Cocoa and GTK have it, off by default, and SDL does not. **P4 gives it to no window:** they then open too small to read (the part on P4, below).
- **A folder shown as a disk** (`fat:`) is read only unless the option says otherwise. The manual warns against names outside ASCII in it, and against a change of the folder while the machine uses it. The package's two names are ASCII, and nothing writes there. With `readonly=on`, a SATA disk refuses it at the start ("Block node is read-only") and a virtio disk takes it. That was tried with 11.1.3 on the development Mac, and is not from a document.

## For P4: where a tester on Windows gets QEMU (2026-12-04)

Read by lane B's session on the day it wrote the Windows job. Nothing was downloaded onto the development Mac but these texts.

| Source | Identity | What it gave |
|---|---|---|
| QEMU's download page, its part on Windows, and the folder of installers it leads to (`qemu.weilnetz.de/w64/`) | The pages of 2026-12-04 | The newest release there is 11.1.0, `2026/qemu-w64-setup-20260811.exe`. Its SHA-512 is beside it, and no SHA-256. The folder has releases and release candidates, and none of the later fixes of a release, so no 11.1.3 |
| `microsoft/winget-pkgs`, the installer manifest of QEMU 11.1.0 | Commit `02c9c16f7669b3683e8dae6db8addcaccd141209` | The same address, its SHA-256, that the installer is of NSIS's kind (whose option for no window is `/S`), and the folder it installs to, `%ProgramFiles%\qemu` |
| `ScoopInstaller/Main`, the manifest of `qemu` | Commit `7259c27edf1321e36af7274aa24ca634a75cd292`, the newest for that file on 2026-12-04 | The same address, with the same SHA-512 as the site's |

- **Three separate places agree on the file,** so the job pins both hashes and checks both before it runs the installer.
- **The firmware is beside QEMU there,** in its folder `share`, under the same names as in the Mac's QEMU (control run 47250051033 listed them). The lists that come with it name paths of the computer that built it, so `start.cmd` does not read them.
- **Which QEMU has x2APIC in its software processor:** 9.0.0 and later. QEMU's commit `774204cf9874e58dc7fc13394a505452357750ad` (2024-02-14) adds it to what that processor shows. Its message was read on GitHub, with those of the two commits before it, and not their code. GitHub's comparison says that v9.0.0 has the commit and v8.2.0 has not. QEMU's own change logs are on its wiki, which refuses automated readers, and they were not read.
- **The way to another size:** QEMU's manual ("Keys in the graphical frontends" in its System Emulation part, the pages of 2026-12-04) has Ctrl+Alt+- for "Shrink the screen" and Ctrl+Alt++ for "Enlarge the screen". It names no menu. The words "View" and "Zoom To Fit" are in the Mac's QEMU 11.1.3 itself, read from the installed program and not from its source.
- **The windows' sizes** were measured and are from no document. On the development Mac, with QEMU 11.1.3 and the firmware alone, from the window's top to its bottom: Cocoa 640 by 432 points, and with `zoom-to-fit=on` 320 by 232, on a screen of 1920 by 1080 points with 2 pixels a point. On Windows: control run 47250051033 on GitHub's `windows-2025`, with QEMU 11.1.0, its firmware alone in the window and no system. Run 47264499085 pressed Ctrl, Alt and minus: GTK's became 960 by 625 and then 640 by 425, and SDL's stayed. Inside the window, after 10 s: GTK 1280 by 825, GTK with `zoom-to-fit=on` 640 by 505, SDL 1280 by 800, on a screen of 1024 by 768 and on one of 1920 by 1080 alike.
- **Filling a Mac's screen:** QEMU's published reference of its management interface (<https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html>, read on 2026-12-04) has `zoom-to-fit` among a Mac's window's own settings (`DisplayCocoa`), since 8.2 and off by default. `full-screen` is in `DisplayOptions`, for every window, which is there since 2.12 and gives that member no later version. `show-cursor` is since 5.0. The addresses of older versions' references that were tried (9.0 to 10.0) do not exist, so this is from today's, which names the versions.
- **Ubuntu 24.04's QEMU** is 8.2.2 (`1:8.2.2+ds-0ubuntu1.20`), by Launchpad's list of published packages on 2026-12-04.

## For the sixth part: the mouse pointer, and who runs the processor (2026-12-04)

Read by lane B's session on the day it wrote them (owner item 472).

| Source | Identity | What it gave |
|---|---|---|
| QEMU's manual, "USB emulation", on `usb-tablet`, and "Keys in the graphical frontends" | The pages of `master` at www.qemu.org, 2026-12-04 | A pointing device that reports where it is lets QEMU know the mouse's place without taking it. And the keys that give a taken mouse back: Ctrl, Alt and G |
| The Linux kernel's published document on KVM's CPUID leaves, `docs.kernel.org/virt/kvm/x86/cpuid.html` | The page of 2026-12-04 | What KVM answers for leaf 4000_0000H: the word by which it names itself. It is documentation, and no source of Linux's was read |

- **That QEMU's software processor answers "TCGTCGTCGTCG" there** is from no document. It is what it answered on the development Mac, and `boot-alpha` and `package-test` fail if it changes.
- **Whether QEMU takes the pointer** was tried, and is in TASKS item 253's entry, its sixth part.
