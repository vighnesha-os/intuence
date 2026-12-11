# After the alpha: typing, text and an installer

The developer alpha ([the plan](ALPHA_PLAN.md)) starts in QEMU, checks itself and stops. This page says what comes after it, in order, as the fewest tasks: first typed input, then text and simple controls, then an installer that writes to a virtual disk. Each task says what must be decided before it starts. None of the seven tasks is started.

**How to read it:**

- Everything here runs in QEMU. No physical machine in the declared scope exists to test on ([ADR-0009](adr/ADR-0009-hardware-targets.md)).
- A decision on an interface that programs depend on, or on a format, needs the approval of the owner, or of the Founder session under item 440, before anything is built on it (`CLAUDE.md` §1 and §84).
- Each task's size is given in batches. A batch is one merged set of changes, and from 30 November to 7 December 2026 the project merged about one a day. **Each size is an estimate, not a promise,** and none is measured.
- The coordinating session gives each task its number when it is assigned.

## 1. Typed input

**Built today:** a decoder of the PC keyboard's PS/2 codes with a US layout, tested on the development computer, and a driver that starts the keyboard controller and checks that it answers. The keyboard's interrupt is not connected, so no key reaches the kernel while it runs.

**To decide first:**

- **How a program receives keys:** a kernel interface, reached through `system.core` with a right given at a program's start, as the display is ([ADR-0021](adr/ADR-0021-graphics-path.md) G2). A program without the right receives no key. As a kernel interface, it does not come before Diagnostics, the first service that the SDK builds from end to end (ADR-0011 N14 step 4). If its ADR makes input a service instead, Diagnostics is built first. This is a binary-interface decision, so it is the owner's, or the Founder session's under item 440.
- **What a key event carries:** the key's number from the keyboard page of the USB HID Usage Tables, never a PS/2 code, so that a USB keyboard later changes no interface. The layout, US first, is applied above the driver, not in the kernel's interface.
- **The secure attention key,** the key that only the system ever receives, so that no program can fake a password prompt (`CLAUDE.md` §52): the ADR says how it is kept from every program, though the screen that answers it comes with the compositor. It also says who may hold the right, and what happens to keys when a program loses the keyboard or ends (§58).
- **Which keyboard first:** PS/2, which QEMU's machine has and which the decoder already reads. A physical machine's keyboard is usually on USB, which waits for the USB driver (milestone M10).

**Decided on 7 December 2026:** [ADR-0022](adr/ADR-0022-typed-input.md), accepted by the Founder session under item 440 (decision items 501 to 509), with ADR-0005 Amendment 14. Task 1 is TASKS item 289. The owner answered item 510, how the Usage Tables' notice is read, the same day: yes.

**Task 1, keys to a program** (1 to 2 batches, estimate, not a promise). The keyboard's interrupt is connected, its codes are decoded, and the key events go through the new interface to the one program that holds the right. A boot test has QEMU type a fixed sequence of keys, and the program must receive exactly that sequence. A control runs a program without the right, which must receive nothing.

## 2. Text and simple controls

**Built today:** the kernel draws its own pages with one font, 8 by 16 pixels, of the printable ASCII characters, drawn by hand for this project. Programs have a software renderer, a library that fills and blends rectangles, and one program uses it to draw a frame on a screen the kernel lends it. No program can show text yet.

**To decide first, in one ADR:**

- **The font,** with its licence and source recorded (`CLAUDE.md` §4 and §51). It must cover Latin, Devanagari for Hindi, and Telugu from the start: Hindi and Telugu are built with English, not after it, and the installer's first screen offers all three ([INTERACTION.md](design/INTERACTION.md) §4 and §5; the three languages in full at the first release are owner item 457). Drawing our own, as the console font was drawn, is practical only for Latin at one size. An openly licensed font is the other way: `CLAUDE.md` §4 permits it as a non-code asset.
- **The Unicode 18.0 data** and its licence, recorded the same way.
- **Where the text engine runs:** as a library inside each program, or as a service.
- **What shaping is checked against:** Unicode's own test files, the font's own data, and a person who reads Hindi and one who reads Telugu (INTERACTION.md §5), whom the owner arranges.
- **The first form of the controls and their events** (`CLAUDE.md` §50). Programs will depend on it, so it is the owner's decision, or the Founder session's under item 440.
- **Arabic and text that runs right to left** are designed in from the start, though they are built with M8: Unicode's bidirectional algorithm (UAX #9), and Arabic's joining and shaping. The font, or its family, covers Arabic too.

**Task 2, Unicode's rules** (2 to 3 batches, estimate, not a promise). Normalization, the division of text into what a reader sees as one letter and into words, and line breaking. Each is tested on the development computer against Unicode's own test files.

**Task 3, fonts, and Latin text on the screen** (2 to 3 batches, estimate, not a promise). A reader for the chosen font's files and a rasterizer that draws its letters. A font file is untrusted input, so the reader is fuzzed. A program shows a line of English.

**Task 4, Hindi and Telugu** (2 to 4 batches, estimate, not a promise). Shaping for Devanagari and Telugu from the font's tables. The cursor, the delete key and line breaks go by what a reader sees as one letter. A program shows a line of each, and a person who reads the language checks it. Arabic, with text that runs right to left, comes with M8.

**Task 5, the first controls** (2 to 3 batches, estimate, not a promise). A label, a button and a text field with its cursor and a selection, moved between by the keyboard, in one program on a lent screen. Tests drive them through QEMU's keyboard, as task 1 does.

## 3. An installer that writes to a virtual disk

**Built today:** a driver that writes to QEMU's NVMe disk and reads it back, a reader of a disk's partition table (GPT), and a filesystem format for tests, with a reader tested on the development computer. No filesystem is mounted, and nothing is written to one.

**To decide first:**

- **The system partition's format:** for task 6's first version, FAT16 from ECMA-107 (section 4). For physical machines it is decided later.
- **How a program writes to a disk:** the SDK's storage interface, a first version that lists the disks and reads, writes and flushes the blocks of one. Formatting a disk is a dangerous operation, so it needs a right of its own (`CLAUDE.md` §31). Both are binary-interface decisions, so they are the owner's, or the Founder session's under item 440.
- **Diagnostics first, if storage is a service:** if the storage interface is a service, Diagnostics (`intuence.diagnostics` 0.1, which serves the boot report) is built before it, as ADR-0011 N14 step 4 orders.

**Task 6, writers for GPT and the system partition** (1 to 2 batches, estimate, not a promise). Its first test is whether QEMU's firmware starts from a GPT disk whose system partition is FAT16 and marked with the system partition's type. If it does not, the task stops and reports. Each writer is tested on the development computer. The partition table is read back by the project's own GPT reader, and both by QEMU's firmware, which must start from them.

**Task 7, the installer, onto a virtual disk** (2 to 3 batches, estimate, not a promise). A program that holds the right to format shows the empty disk and warns that everything on it will be lost. It waits for a confirmation typed on the keyboard, writes the partition table and the system partition with the loader and the kernel, flushes, and reads it all back. Then QEMU starts the machine from that disk alone, without the package's folder. A control cuts the install off halfway: the next start must see an unfinished disk and say so, and a second install must finish it.

**Not on this page; each comes with M9:** the guided installer of INTERACTION.md §4, which five or so people try on paper before it is built; the installed system's own filesystem, because today's format is for tests only and never ships ([ADR-0006](adr/ADR-0006-intuencefs.md) F7), so a format that can ship needs an ADR of its own; accounts, encryption, recovery, and Secure Boot with the project's own keys. A person who cannot see must be able to install alone before the first public release with an installer (owner item 457), so sound and speech, which are planned for M10, must come before that release.

**All seven tasks together:** 12 to 20 batches, estimate, not a promise, after their decisions.

## 4. For the owner: the system partition's format

**The question.** A UEFI computer starts from a system partition in FAT32 (UEFI 2.11 §13.3). The document that defines FAT32, and FAT's long file names, is Microsoft's "EFI FAT32 File System Specification", version 1.03. It opens with an agreement. Nobody in the project has accepted it, and accepting it is the owner's act. Below are what it asks and what else is possible. **None of this is legal advice.**

**What the agreement asks, in plain words.** This summary is made from the text that lane B's session read on 3 December 2026, a file whose history says that its agreement was updated on 30 March 2011. Nothing after the agreement was read, then or now, and nothing was downloaded for this page.

- **Who is bound:** anyone who downloads, copies or otherwise uses the document. Doing any of those is the acceptance; nothing is signed. The agreement is made with one person or one organisation, and the project has no organisation yet.
- **What it gives:** leave to copy the document only to make parts of products that follow it unchanged, with nothing changed, added or extended. And a promise that Microsoft will not sue over its patents, those filed by the end of 2010, that such a part cannot avoid. The promise does not cover what was not needed to follow the document, or what had a reasonable alternative.
- **Its main limit:** both cover only parts that only the firmware uses while the computer starts, and only for listed purposes. The purposes are: changing an operating system as far as it needs to work directly with UEFI firmware; imitating UEFI firmware; and firmware, programs and drivers that install, repair or maintain what the computer uses while it starts, give an operating system UEFI's runtime services, diagnose and correct failures, identify a computer or take its inventory, or manufacture, install and set up hardware, firmware or an operating system. Reading or writing FAT disks for anything else, such as a USB stick with a person's files, is not on the list.
- **It cannot be passed on:** neither the leave nor the promise can be transferred or given to others. The project publishes its code under MIT or Apache-2.0 for anyone to reuse. What that means for code written from the document is a question for an attorney.
- **When it ends:** at once for whoever starts a patent suit, over a product that follows the document, against Microsoft, its customers or its distributors, or against others who hold the same promise or their customers. Microsoft may also end it if its terms are broken, and then every copy must be destroyed.
- **Export:** whoever accepts agrees to follow the United States' export rules for the document and for anything made directly from it, and declares that no US agency has taken away their right to export.
- **The rest:** it covers that one version only. Microsoft gives no warranty, and its liability is at most what was paid or US$5, whichever is more. The law of Washington State applies if the document was obtained in the United States.
- **Copies on other websites** are the same document, with the same agreement at their start.

**What else is possible:**

1. **Accept the agreement.** A session then reads the document and writes the system partition's FAT32 within the agreement's limits. A FAT reader for a person's own disks would be a separate question.
2. **FAT16 from ECMA-107, for an installation medium.** ECMA-107 (1995) describes FAT12 and FAT16 with short names only, and lane B's reading found no terms of use in it. UEFI names FAT12 and FAT16 for removable media, and its firmware must find a boot volume on a CD by El Torito (UEFI 2.11 §13.3.2). Short names are enough, since the file a removable medium starts from on x86-64 is `\EFI\BOOT\BOOTX64.EFI` (§13.3.1.3). So a CD image is possible: ISO 9660, which Ecma publishes free as ECMA-119, holding a FAT16 boot image. That image could also start other virtual machine programs. The terms of ECMA-119 and of El Torito's document are read when that task starts.
3. **FAT16 for the installed disk's system partition too.** UEFI says that a system partition is FAT32, but also that every UEFI firmware must read FAT12, FAT16 and FAT32, and that the size of the medium chooses among them, by rules that are in Microsoft's document (§13.3 and §13.3.1.1). **What is seen:** QEMU 11.1.3, given a folder the way the alpha's start file gives it one, shows its firmware a disk with an old-style (MBR) partition table and one FAT16 partition of about 504 MiB. The alpha's loader starts from such a disk. That was checked on 7 December 2026 by reading the disk that QEMU makes. **What is not seen:** any physical machine's firmware, a GPT disk, or a partition marked with the system partition's own type. So this way would be tried firmware by firmware, and the machines in the declared scope cannot be tried yet.
4. **Not checked:** the SD Association's file system specification also describes FAT, and its site offers specifications under terms of their own. Nobody in the project has read those terms.

**The CTO session's recommendation:**

- **Use FAT16 from ECMA-107 now,** because it needs no agreement: for an installation medium (way 2), and for task 6's first version on QEMU's virtual disk (way 3). Whether QEMU's firmware starts from a GPT disk whose system partition is FAT16 is that task's first test.
- **Let an attorney read the agreement before it is accepted,** because the project has no organisation, publishes its code for anyone, and the agreement limits what the code may be used for.
- **Decide the system partition for physical machines after that,** between ways 1 and 3.

**Decided by the Founder session on 7 December 2026, under item 440:** this recommendation is accepted. Accepting Microsoft's agreement stays the owner's legal act, after an attorney has read it. Until then no session downloads the document, copies it, or reads past its agreement.

An AI session wrote this page on 7 December 2026, and the Founder session accepted it the same day under item 440, with changes. No person has reviewed it.
