# QA report 5: the alpha's package of `main` after batch 20, on macOS

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

| | |
|---|---|
| **File** | `arnava-os-0.1.0-dev-2643bb5aa0f3-not-for-publication.zip`, 19,800,839 bytes. SHA-256 `36e1cbf9a5ee47352faa8371a30d9408ad6267cf6b11e8cb3fd4ce1fff2f7938` |
| **Its `MANIFEST.txt`** | SHA-256 `0292cf3fa7716e45193e1a3d6ee3e11859bfdb1383d2d2fa644cbf7b8fa13f5f` |
| **Compared first** | Built here from `2643bb5aa0f31b5803db2ec3f012e13f1d4218ec` with `cargo xtask package`, in two clean folders: the same file and the same lines for the page both times, and both numbers the ones that GitHub's jobs on Linux and macOS built at the same commit ([run 47740414995](https://github.com/vighnesha-os/origins/actions/runs/47740414995)). Windows built another file there, `1447c9e5cbc691b21acbc83be13f0015a7ff1beb79803d3cf46468d17f5d388b`, as it did at batch 20's head. **The file tested is the one built here** |
| **Result** | **No pass by `QA.md`'s rule, which asks for every test on macOS, Linux and Windows.** The whole list was run on macOS alone, because the kernel changed in batches 19 and 20. **No regression was found:** every test has the result of the fourth report but for the number of checks, now 85, and two tests that went better. D7 was measured, since the screen was on, and all five starts that were held back from QEMU's first moment finished, where four of five were refused before (TASKS item 267). E2, E5, E11 and D9 on a large screen failed, as in the fourth report. Linux and Windows by a person, VirtualBox, a real QEMU 9.0, F4 and a real full screen were not run, and five tests wait for a person: A2, C4, D8, E10 and F1 |
| **Not the final file** | TASKS items 269 and 282, and the advice in the result's line, change the testers' page later. The whole list is run again on that file |
| System | macOS 27.0.1 (26A434), Apple M1 Max, QEMU 11.1.3 from Homebrew, on mains power. QEMU emulates the processor on this Mac, so no time here says anything about a real one. **The screen was on and unlocked at every look,** and nobody woke it. No start filled the screen |
| Who and when | TASKS item 258, part 2, on 2026-12-07, 03:41 to 04:46 UTC: one AI session (lane D), by scripts, in six turns of the Mac. 45 starts left a record. Eight files were built for a fault. **No person has tried the package, and no person has reviewed this report** |
| Not independent | The two example programs (TASKS item 256) are lane D's own |

The tests are those of [`QA.md`](QA.md). The earlier reports hold for their files only. The fourth, [`QA_REPORT_ALPHA_4.md`](QA_REPORT_ALPHA_4.md), is the one compared with here.

## What is different from the fourth file

- **Changed:** the kernel, the loader, `start.sh`, `start.cmd` and, with them, `MANIFEST.txt`.
- **The same, byte for byte:** `START-HERE.txt`, the test disk, the file for the network check, the licences and the notices.
- **In the kernel:**
  - 85 checks: TASKS item 244's "sealed image" is the new one, in row 4, "Programs".
  - TASKS item 278's "not measured": a row under page 1's legend, `A ? means not measured: see the result.`, and a line `NOT MEASURED:` in the start files.
  - VERW against TSA (TASKS item 272).
  - The framebuffer mapped write-combining (TASKS item 274).
  - TASKS items 267, 276, 280 and 281.

## What the kernel's changes did here

### Nothing that the fourth report saw has changed, but for the count

- **The pages, letter by letter.** The first start's page 1 matches the screens' page, its new row included, and so does its page 2. Only the number of checks differs, which the list allows.
  - The last pages of 19 starts were held against [`ALPHA_SCREENS.md`](../design/ALPHA_SCREENS.md), each start as it should read: the package as it is (three), the four machines without a part, the two without all three parts, the blank disk, the KVM kernel, the two with "remapped I/O APIC", and five held back (below). With 85 put in for 84, there was no difference.
  - **Page 1 after the two checks that draw on the screen**, at 8.6 and 25.1 s: its 18 fixed rows and six names are whole, and nothing stands below them.
- **The result's sentence** was the same in the window, the record and the terminal in 28 starts. In the other starts that ended with a result, where no window was read, the record and the terminal agreed. Three differed, as in the fourth report:
  - the window with seven failures, where the reading script has not learnt the 7;
  - a panic while page 2 is up;
  - Control+C after the last line.
- **"Expected", and the parts named as missing:**

| Start | The result | Named as missing |
|---|---|---|
| The package as it is, in every way it was started | "84 of 85 checks passed. 1 FAILED, as expected here." | Nothing |
| Without the test disk, or with a blank disk without our mark (still blank afterwards) | "84 of 85 checks passed. 1 FAILED. Please report it." | disk |
| Without the IOMMU | The same | device protection |
| With one processor | The same | second processor |
| Without the HPET | The same | firmware tables |
| Without the test disk, the IOMMU and the second processor at once, twice | The same, at 19.6 and 19.7 s | disk, device protection, second processor |
| Without the network card, or on another network | "83 of 85 checks passed. 2 FAILED. Please report it." | network |
| A kernel told that it runs under KVM *(built for it)* | "83 of 85 checks passed. 2 FAILED, as expected here." | Nothing |
| "remapped I/O APIC" failing beside the controls, or alone *(built for it)* | "… Please report it." | Nothing |
| One more check failing *(built for it)* | "83 of 85 … 2 FAILED. Please report it." | disk, for the NVMe check |

### What was new, and what could not be seen here

- **"Not measured"** stood in none of the 45 records, and in no terminal. By the screens' page it comes only where a hypervisor runs the processor and an earlier check found the computer slow. Even the eight starts held back below that finished measured "wait timing". So the `?` mark, the `NOT MEASURED:` line and its two rows below it were never drawn here. They are not tested by this report. Only the legend's row is.
- **TSA:** QEMU's software processor names itself AuthenticAMD, family 6. The record says "TSA: open to nothing", and page 2 has the same text for the failed controls as before. **The new texts for AMD's families 1AH and 19H need such a processor, and were not seen.**
- **Write-combining:** the record says that the framebuffer's 1,000 pages are write-combining through PAT entry 1, on both processors. Nothing on the screen differs.

### The timer (TASKS item 267)

This is the package as it is, and not a planted fault. A script stopped QEMU and let it go on, again and again, from the moment named.

| Stopped, then let go | From | Starts | What came |
|---|---|---|---|
| 15 ms, then 5 ms | Once the kernel had measured its timer's rate | 3, one of them without the test disk | **It started, each time,** as in the fourth report. Four measurements, each "late under a hypervisor" and with the rate right. The last line came at 37.2 to 37.3 s. Where the result is good, the terminal adds "Your computer was probably busy or slow, so some checks took longer. That is no fault." Without the disk, the result asks for a report and names "disk", and that sentence is left out |
| 15 ms, then 5 ms | QEMU's first moment | 5, one of them without the test disk | **It started, all five times,** where four of five were refused in the fourth report. The kernel threw away 8 to 413 disturbed windows, then kept a clean one of 50 ms, and measured 62,501 to 62,508 kHz, where 62,500 is right. Then came four late measurements with the rate right, and the usual last page, at 44.4 to 58.6 s. The sentence about a busy computer was in the four good results and not in the one that asks for a report |
| 55 ms, then 5 ms | Once the kernel had measured its timer's rate | 1 | It refused: "35 ticks in 2038225 us, not 50 in 500000 … APIC timer is wrong", as in the fourth report |
| 55 ms, then 5 ms | The kernel's first line | 1 | **It refused, otherwise than before.** The kernel threw away 710 windows, then kept one that it calls "disturbed", and measured 76,960 kHz, 23% too high. Then it judged "26 ticks in 2016915 us, not 50 in 500000 … APIC timer is wrong". Page 1 had five dots. The terminal said "It ended before Arnava OS had finished", with what to do. In the fourth report the same start measured the right rate and then wrote nothing for 40 s |

**For a tester,** a computer that is busy from the start no longer stops Arnava OS in these starts. It costs 11 to 25 seconds here, and the busy sentence is shown under a good result.

**A computer that gives QEMU 5 ms in every 60** is far slower than anything that the texts promise, so QA does not count the last row against the list. **One question is TASKS item 267's to answer, for lane A:** the kernel keeps a rate from a window that it calls disturbed itself. Is that meant? Here the timer's own check then refused, so nothing wrong was said to the tester.

## Every test

| # | Result | What was seen |
|---|---|---|
| A1 | **passed** | `shasum -a 256` gives the number above |
| A2 | **for a person** | One folder, with `START-HERE.txt` in it, and `start.sh` the only file that can be run |
| A3 | **passed** | Ten checksums that match, the licences and the notices. None of nine things about this person and computer that were looked for, outside the project's own public address |
| A4 | **not run** on Linux by QA | On macOS, the same file from two folders. GitHub's Linux jobs built the same number, which is not QA's run |
| A5 | **passed** | It starts from a folder named `పరీక్ష, కొత్త` |
| B1 | **passed** | One line starts it. The window is there after half a second |
| B2 | **passed** | Without QEMU, and without its firmware: one plain message each, and nothing started |
| B3 | **not run** with a real 9.0 | A QEMU that says it is 8.2.2 is refused, with the version it needs. With made-up 9.0.4 and 10.2.1 it goes on |
| B4 | **passed** | No password, no open port. With a made-up user number of 0 it refuses, in words |
| B5 | **passed** | One bit changed in each of the eleven files in turn, and the kernel taken away: each time a file is named, and nothing starts. A changed kernel with its number in the manifest is refused by the loader |
| B6 | **passed** | Two at once from two folders: both end as they should. A second from one folder is refused, and the first goes on |
| B7 | **passed** | With no network allowed to it: the same result, in 34 s |
| C1 | **passed** | Page 1 after 2.1 to 2.4 s |
| C2 | **passed** | At most 4.2 s without a new dot. The picture: 8.0 to 8.1 s |
| C3 | **passed** | 33.2 to 35.6 s, in a window or without |
| C4 | **for a person** | |
| D1 to D3 | **passed** | Both pages, letter by letter, in the first start, with the new row. Page 2 reads the same in every start of the package as it is that was read |
| D4 | **passed** | Each statement of page 2 has its line in the record. 84 dots and one X make 85 |
| D5 | **passed** | *(Lane D's own programs.)* Both results, whole and once, and "Worked" for both |
| D6 | **passed** | 605 s on page 2, while other starts ran: it had not changed once, and the record had not grown |
| D7 | **passed** | 640 by 432 points on a screen of 1920 by 1080, with the screen on and unlocked, as in the third report |
| D8 | **for a person** | QEMU names the pointer "QEMU Virtio Tablet (absolute)", which takes no hold of it |
| D9 | **failed** on a large screen | 640 by 480 and 800 by 600: both pages, whole. 1920 by 1080: no pages, but the kernel's plain lines, and a result that asks for a report without naming why. The start file always gives 1280 by 800, so no start as the texts describe it meets this |
| E1 | **passed** | No disk: "Not tested.", a request for a report, and "disk" named. A blank one: "Read only.", the same request, and it is still blank |
| E2 | **failed** | Without a network card, "IOMMU proofs through NVMe" counts as failed. TASKS item 261. "network" is named |
| E3 | **passed** | "missing: AVX2", and with an older processor the whole list |
| E4 | **passed** | "SMAP false", and it stops |
| E5 | **failed** on its words | With 64 and with 96 MiB it stops and names the checks that failed, but not the memory. From 128 MiB on it starts |
| E6 | **passed** | One failure, and seven with both examples among them: the rows, the counts and the record agree |
| E7 | **passed** | A panic while it starts, and one while page 2 is up: its lines take the screen, and the record has them |
| E8, E9 | **passed** | Complete, with the release in it, and none of the nine things |
| E10 | **for a person** | |
| E11 | **failed** on the record | The dots stop, page 1 still says how to leave, and Control+C ends it. The record does not name the check that began last |
| F1 | **for a person** | Asked to quit, QEMU puts up its question and runs on until it is answered. Ended from outside: nothing is left |
| F2 | **passed** | Control+C, and the terminal closed: nothing runs on |
| F3 | **passed** | Nothing of ours or of QEMU's outside the folder |
| F4 | **not run** | It would put the Mac to sleep |
| G1 to G4 | **passed** | The same pages each time, the record of the start before kept whole, a start after two that were broken off, and one from a moved folder |
| H1 to H3 | **passed** | No new port, no file but the package's own and QEMU's firmware, nothing sent |

**The times, beside the fourth report's.** Each is from this Mac alone, where QEMU emulates the processor.

| | Report 4 | This report |
|---|---|---|
| Page 1 | 2.1 s | 2.1 to 2.4 s |
| The longest stretch without a new dot, the picture left out | 4.1 s | 4.2 s |
| The last line of the record | 33.1 to 34.3 s | 33.2 to 35.6 s |
| Without the disk, the IOMMU and the second processor | 19.6 and 19.8 s | 19.6 and 19.7 s |

**The two times in the texts hold:** half a minute to a minute, and stuck after 2 minutes without a new dot.

## GitHub's runs, which are not QA's

[Run 47740414995](https://github.com/vighnesha-os/origins/actions/runs/47740414995) of "Test the package", at `2643bb5a`, all five jobs green. It is the project's own test, `cargo xtask package-test`, and not this list.

| System | QEMU | Processor | Finished in | Without disk, IOMMU and second processor |
|---|---|---|---|---|
| Ubuntu 24.04 | 11.1.3, as the boot tests pin it | Through KVM, and then the software processor | 36.8 s and 33.8 s | "all 85 checks passed, but a part was not tested. Please report it." |
| Ubuntu 24.04 | Ubuntu's own 8.2.2 | Through KVM. Its software processor was refused, in words | 35.9 s | "84 of 85 checks passed. 1 FAILED. Please report it." |
| macOS | 11.1.3 from Homebrew | Software | 41.5 s | The same |
| Windows Server | 11.1.0 | Software. This is not Windows 10 or 11 | 38.5 s | The same |

In all four, `--full-screen` was refused where there can be none, the lines for a tester fetched and compared the file, and a changed kernel was refused twice. On Windows the job could not test ending a start, since that system sends a start file no signal.

## Not run, and not shown

- **The `?` mark and the lines for "not measured"**, and the texts for AMD's families 1AH and 19H (above).
- **QEMU's own full screen** on this Mac, by the coordinating session's rule. Command and Tab by a person in a filled screen.
- **A desktop Windows or Linux,** with a person at it. GitHub's servers are another table, and are not Windows 10 or 11.
- **KVM.** This Mac has none, so its last page was seen here only from a kernel built to believe it, and otherwise in GitHub's logs.
- **A real QEMU 9.0,** VirtualBox, and F4.
- **No person has reviewed the code,** or this report.

## What a stranger would stumble over

The eight points of the fourth report stand. `START-HERE.txt` is the same file, and the start files' words differ only by the lines for "not measured".

- The testers' page, `docs/ALPHA_TEST_GUIDE.md`, gained one sentence on the `?` mark, and is otherwise as it was.
- The filled screen's "close this window", "APIC timer is wrong" without the sentence about a busy computer, and the folder line that calls a folder with an added file "published" are TASKS item 269's, which is not in this file. The folder line still says so here.
- "APIC timer is wrong" now came only on a computer twelve times too slow.

## How it was done

As in the fourth report, with the same scripts, in groups, each with its own turn of the Mac. What changed:

- **The reading script finds page 1's rows** instead of counting them, since the legend has a second row, and it takes `?` as a mark.
- **The fault planted in the record of checks** is placed in the function that records a pass or a failure, since the new one for "not measured" begins with the same two lines.
- **The last pages** were compared with the count of this build put in for the screens' page's 84.
