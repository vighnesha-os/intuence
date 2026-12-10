# QA report 3: the alpha's package of batch 17, on macOS

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

| | |
|---|---|
| **File** | `arnava-os-0.1.0-dev-bf5825c4ef8d-not-for-publication.zip`, 19,645,615 bytes. SHA-256 `319c2d17828a6f984fc829ec688a978ac1d4b2531b08a656c188e3131be76551` |
| **Result** | **No pass by `QA.md`'s rule, which asks for every test on macOS, Linux and Windows.** The whole list was run, on macOS alone. E2, E5, E11 and D9 (on a large screen) failed, as before. Linux, Windows, VirtualBox, a real QEMU 9.0 and F4 were not run, and six tests wait for a person |
| **The failed four** | E2 is TASKS item 261. E5 and E11 are item 264. A start as the texts describe it has a network card, 512 MiB of memory and a small screen, so it meets none of E2, E5 and D9. E11 needs a check that hangs |
| **Repaired** | **The window (D7)** now opens at a size that can be read. So are the second report's four findings in the texts |
| **Read by QA, and not run** | `start.cmd`, and the lines for KVM in `start.sh`. GitHub's runs of them are below, and are not QA's |
| Built from | `bf5825c4ef8d9628db9cc7652edd885a197a060e`, with `cargo xtask package`, in two clean folders: the same file both times, and the same as the batch keeper's |
| System | macOS 27.0.1 (26A434), Apple M1 Max, QEMU 11.1.3 from Homebrew, on mains power. QEMU emulates the processor on this Mac, so no time here says anything about a real one |
| Who and when | TASKS item 258, part 2, on 2026-12-04: one AI session (lane D), by scripts, in 43 starts. Seven of them were of files built for a fault. **No person has tried the package, and no person has reviewed this report** |
| Not independent | The two example programs (TASKS item 256) are lane D's own |

The tests are those of [`QA.md`](QA.md). **The whole list was run,** because the kernel has changed: the earlier reports' results hold for their files only. Those are [`QA_REPORT_ALPHA_1.md`](QA_REPORT_ALPHA_1.md) and [`QA_REPORT_ALPHA_2.md`](QA_REPORT_ALPHA_2.md).

## What is different from the second file

- **Changed:** the kernel, `START-HERE.txt`, `start.sh`, `start.cmd` and, with them, `MANIFEST.txt`.
- **The same, byte for byte:** the loader, the test disk, the file for the network check, `start.command`, the licences and the notices. The command that `start.sh` gives QEMU is the same too.

### The window (D7)

- **Measured:** 640 by 432 points, in all nine starts with a window of their own. The screen was on and unlocked before, between and after the first two, and again after the next four.
- **What that means:** the machine's whole picture is in it, one of its dots for each dot of this screen. A letter is 8 points wide. In the first report it was 4.
- **For a person:** whether it reads well, and what happens with Zoom To Fit. A screen of another kind was not measured: on one that is not a Retina screen, the window should be twice as wide and high in points.

### A computer that gives the timer's signals late (TASKS item 266)

This is the package as it is, and not a planted fault. A script stopped QEMU and let it go on, again and again, until the kernel had judged its timer.

| Stopped, then let go | What came |
|---|---|
| 15 ms, then 5 ms | **It started.** The kernel measured its timer four times, with 50 signals in 1.07 to 1.29 s instead of 0.5 and the rate right, and went on. The result was the usual one. The terminal added: "Your computer was probably busy or slow, so some checks took longer. That is no fault." |
| 55 ms, then 5 ms | **It stopped, and said so:** "25 ticks in 2072427 us, not 50 in 500000 … APIC timer is wrong", in small technical lines. `START-HERE.txt` and the terminal prepare for that. Neither says that a computer can be too slow |

### The last page's new texts

On this Mac, "remapped I/O APIC" does not fail. So two kernels were built in which it does: once beside the speculation controls, and once alone, with those recorded as passed. Both last pages are, letter by letter, what [`ALPHA_SCREENS.md`](../design/ALPHA_SCREENS.md) has, with every row on the screen. The record names the two checks in the order that `start.sh` looks for. **How it looks under KVM itself was not seen here.**

## Every test

| # | Result | What was seen |
|---|---|---|
| A1 | **passed** | `shasum -a 256` gives the number above. None is published yet |
| A2 | **for a person** | One folder, with `START-HERE.txt` in it. macOS's own check rejects `start.command` with a download's mark, as the text warns. `sh start.sh` came to its end with every file marked so |
| A3 | **passed** | Eleven checksums that match, the licences and the notices. None of nine things about this person and computer that were looked for, outside the project's own public address |
| A4 | **not run** on Linux | On macOS, the same file from two folders |
| A5 | **passed** | It starts from a folder named `పరీక్ష, కొత్త` |
| B1 | **passed** | One line starts it, and its window is there after half a second to a second |
| B2 | **passed** | Without QEMU, and without its firmware: one plain message each, and nothing started |
| B3 | **not run** with a real 9.0 | A QEMU that says it is 8.2.2 is refused, with the version it needs. With made-up 9.0.4 and 10.2.1 it goes on. 11.1.3: as B1 |
| B4 | **passed** | No password, no open port. With a made-up user number of 0 it refuses, in words |
| B5 | **passed** | One bit changed in each of the twelve files in turn, and the kernel taken away: each time a file is named, and nothing starts |
| B6 | **passed** | Two at once from two folders: both end as they should. A second from one folder is refused, and the first goes on |
| B7 | **passed** | With no network allowed to it: the same result, in 34 s |
| C1 | **passed** | Page 1 after 2.0 to 2.3 s |
| C2 | **passed** | At most 4.2 s without a new dot. The picture: 8 s |
| C3 | **passed** | At most 34.7 s |
| C4 | **for a person** | |
| D1 to D3 | **passed** | Both pages, letter by letter, in the first start: no difference but the counts. Page 2 reads the same in the two starts after it |
| D4 | **passed** | Each statement of page 2 has its line in the record. 83 dots and one X make 84 |
| D5 | **passed** | *(Lane D's own programs.)* Both results, whole and once, and "Worked" for both |
| D6 | **passed** | 605 s on page 2: it had not changed once, and the record had not grown |
| D7 | **passed** as it opens | Above. Larger and smaller: **for a person** |
| D8 | **for a person** | |
| D9 | **failed** on a large screen | 640 by 480 and 800 by 600: both pages, whole. 1920 by 1080: no pages, today's lines. The start file always gives 1280 by 800 |
| E1 | **passed** | No disk: "Not tested." A blank one: "Read only.", and it is still blank |
| E2 | **failed** | Without a network card, "IOMMU proofs through NVMe" counts as failed. TASKS item 261 |
| E3 | **passed** | "missing: AVX2", and with an older processor the whole list |
| E4 | **passed** | "SMAP false", and it stops |
| E5 | **failed** on its words | With 64 and with 96 MiB it stops and names the checks that failed, but not the memory. From 128 MiB on it starts. TASKS item 264 |
| E6 | **passed** | One failure, and seven with both examples among them: the rows, the counts and the record agree |
| E7 | **passed** | A panic while it starts, and one while page 2 is up: its lines take the screen, and the record has them |
| E8, E9 | **passed** | Complete, with the release in it, and none of the nine things |
| E10 | **for a person** | |
| E11 | **failed** on the record | The dots stop, page 1 still says how to leave, and Ctrl+C ends it. `START-HERE.txt` says to give up after 2 minutes. The record does not name the check that began last. TASKS item 264 |
| F1 | **for a person** | Asked to quit, QEMU puts up its question and runs on until it is answered. Ended from outside: nothing is left |
| F2 | **passed** | Ctrl+C, and the terminal closed: nothing runs on |
| F3 | **passed** | Nothing of ours or of QEMU's outside the folder |
| F4 | **not run** | It would have put the Mac to sleep while it was in use |
| G1 to G4 | **passed** | The same pages each time, the record of the start before kept whole, a start after two that were broken off, and one from a moved folder |
| H1 to H3 | **passed** | No new port, no file but the package's own and QEMU's firmware, nothing sent |

`start.command`, run from another folder: to its end all three times, in 34.0 to 34.7 s.

**The two times in the texts hold:** half a minute to a minute, and stuck after 2 minutes without a new dot. Both are from this Mac alone.

## GitHub's runs on this commit, which are not QA's

[Run 47297710429](https://github.com/vighnesha-os/origins/actions/runs/47297710429) of "Test the package", on 2026-12-04, with all five jobs green. They are the project's own test, `cargo xtask package-test`, and not this list.

| System | QEMU | Processor |
|---|---|---|
| Ubuntu 24.04 | 11.1.3, as the boot tests pin it | The computer's own, through KVM, and then QEMU's software processor |
| Ubuntu 24.04 | Ubuntu's own 8.2.2 | The computer's own, through KVM. Its software processor was refused, in words |
| macOS 26 | 11.1.3 from Homebrew | QEMU's software processor |
| Windows Server 2025 | 11.1.0 | QEMU's software processor. This is not Windows 10 or 11 |

**It is not the file above.** Each job builds its own file, from the commit that would merge this one into `main`. That gave SHA-256 `417dce627b62fc454bfa099734062eaf7f5e82951d38a3565b9d2d0ada2de3fb` on both Linux jobs and on the Mac. **The file built on Windows was another one** (`faed7f94dd59db6bc6c906e2896615d007028861cbc8202440bcf4265450a523`). The job "the same bytes on each host" allows that, since nobody is given a file built there. So neither this run nor QA has started on Windows the bytes that Linux and the Mac make.

## The testers' page has to follow

`docs/ALPHA_TEST_GUIDE.md` at `4112795c872da5a69fe5f5b7f9974eca8f95e196`, which is not on `main` yet, is wrong for this file in one place that matters. On Linux it says that a start "can show one or none", and asks to report an X in the row "Disk and network". With KVM that X always comes, and `START-HERE.txt` and the last page call it expected. `ALPHA_SCREENS.md` has the words for it. "What has been tried" has to follow this report.

## For a person

The eight steps of the first report hold, with the second report's three changes.

## How it was done

As in the first two reports, with the same scripts. Two things are new:

- **The letters** of the first run were given to the scripts, so that a letter drawn otherwise would count as a difference.
- **A first try at the far too slow computer** was thrown away: it held QEMU up from its first moment, and the kernel had not begun after 40 s. The second try began with the kernel's first line.
