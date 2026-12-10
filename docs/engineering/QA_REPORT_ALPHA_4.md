# QA report 4: the alpha's package of batch 18, on macOS

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

| | |
|---|---|
| **File** | `arnava-os-0.1.0-dev-0d83b4b8c5cd-not-for-publication.zip`, 19,663,601 bytes. SHA-256 `942bbaa6ed31ecaf655f16df6d4bf8d7928709be5c7ffb6c45ead9c3280e6143` |
| **Its `MANIFEST.txt`** | SHA-256 `d0394b29e7af165798fe5a21dff9fb6c56709bf51f38b7f8386d3ee1532e74df` |
| **Compared first** | Both numbers, on the copy that was tested, before anything else. Both are the ones the coordinating session named, and the ones in the lines for the page |
| **Result** | **No pass by `QA.md`'s rule, which asks for every test on macOS, Linux and Windows.** The whole list was run, on macOS alone. E2, E5, E11 and D9 (on a large screen) failed, as in the third report. **One failure is new to QA, though not to the project:** on a computer that holds QEMU back from its first moment, the kernel can measure its timer wrong and refuse to start, as it did in four starts of five (below; TASKS item 267). Linux and Windows by a person, VirtualBox, a real QEMU 9.0 and F4 were not run, and six tests wait for a person: A2, C4, D7, D8, E10 and F1 |
| **What item 472 and item 473 asked for** | Passed, each as the texts describe it: "expected" only where it is, the missing parts named, the result's sentence the same in the record, the terminal and the window, `--full-screen` with its question and its refusals, and the lines to paste. Below |
| Built from | `0d83b4b8c5cd2bfa60d072fefd08dcc6d3d1d20f`, with `cargo xtask package`, in two clean folders: the same file both times, and the same as the batch keeper's. The lines for the page too |
| System | macOS 27.0.1 (26A434), Apple M1 Max, QEMU 11.1.3 from Homebrew, on mains power. QEMU emulates the processor on this Mac, so no time here says anything about a real one. **The screen was asleep and locked the whole time,** and nobody woke it |
| Who and when | TASKS item 258, part 2, on 2026-12-05, 02:42 to 03:30 UTC: one AI session (lane D), by scripts. Seven files were built for a fault. **No person has tried the package, and no person has reviewed this report** |
| Not independent | The two example programs (TASKS item 256) are lane D's own |

The tests are those of [`QA.md`](QA.md). **The whole list was run,** since the kernel and the start files have changed. The earlier reports hold for their files only: [`QA_REPORT_ALPHA_1.md`](QA_REPORT_ALPHA_1.md), [`QA_REPORT_ALPHA_2.md`](QA_REPORT_ALPHA_2.md) and [`QA_REPORT_ALPHA_3.md`](QA_REPORT_ALPHA_3.md).

## What is different from the third file

- **Changed:** the kernel, `START-HERE.txt`, `start.sh`, `start.cmd` and, with them, `MANIFEST.txt`.
- **Gone:** `start.command`. Nothing in the folder can be run by itself but `start.sh`.
- **The same, byte for byte:** the loader, the test disk, the file for the network check, the licences and the notices.

## What item 472 asked for

### "Expected", and the result in three places

| Start | The result on the last page | Named as missing, in the record and the terminal |
|---|---|---|
| The package as it is, in every way it was started | "83 of 84 checks passed. 1 FAILED, as expected here." | Nothing |
| Without the test disk | "83 of 84 checks passed. 1 FAILED. Please report it." | disk |
| With a blank disk without our mark | The same, and the blank disk is still blank | disk |
| Without the IOMMU | The same | device protection |
| With one processor | The same | second processor |
| Without the HPET (`hpet=off`) | The same | firmware tables |
| Without the test disk, the IOMMU and the second processor at once, twice, as GitHub's jobs start it | The same | disk, device protection, second processor |
| Without the network card | "82 of 84 checks passed. 2 FAILED. Please report it." ("IOMMU proofs through NVMe" fails too: E2) | network |
| Another network, with no file to fetch | "82 of 84 … 2 FAILED. Please report it." ("network card" fails) | network |
| A kernel told that it runs under KVM *(built for it)* | "82 of 84 checks passed. 2 FAILED, as expected here.", both rows with "(expected here)" | Nothing |
| "remapped I/O APIC" failing beside the controls, or alone *(built for it)* | "… Please report it." | Nothing |
| One more check failing, or seven *(built for it)* | "… Please report it." | disk, for the NVMe check |

- **In 24 starts the window was read,** and its sentence was the record's and the terminal's, letter for letter. In 15 more, where no window was read, the record and the terminal agreed. In the start with seven failures the window could not be read whole, since its last page has a 7, a letter that the reading script had not learnt; the record and the terminal agree. **Not the same, as they should not be:** a panic while page 2 is up, after which the terminal says that the start did not finish, and a start ended with Control+C in a normal window, after which the terminal says nothing (below, "What a stranger would stumble over", 4).
- **The last pages** of 19 starts were held letter by letter against [`ALPHA_SCREENS.md`](../design/ALPHA_SCREENS.md): the package as it is (three), the four machines without a part, the two without all three parts, the blank disk, the KVM kernel, the two with "remapped I/O APIC", and four with the late timer below. No difference.
- **The two pages of the first start**, every row of page 1 included, are letter for letter the screens' page.

### The timer (TASKS items 266 and 267)

This is the package as it is, and not a planted fault. A script stopped QEMU and let it go on, again and again, from the moment named.

| Stopped, then let go | From | Starts | What came |
|---|---|---|---|
| 15 ms, then 5 ms | Once the kernel had measured its timer's rate | 3, one of them without the test disk | **It started, each time.** Four measurements of 50 signals, each in 0.84 to 0.99 s instead of 0.5, "late under a hypervisor" and with the rate right, and then the usual last page, at 37.0 to 37.3 s. The terminal added "Your computer was probably busy or slow, so some checks took longer. That is no fault." Without the disk, the result asked for a report and named "disk", and that sentence was left out, as `start.sh` says it must be |
| 15 ms, then 5 ms | QEMU's first moment | 5, one of them without the test disk | **It refused in four, and started in one.** In all five the kernel threw away every one of its 1,024 windows of 10 ms for measuring the timer against the PIT, and kept a rate all the same. Once it was the right one, and that start finished at 72.3 s. In the other four it was 2.1 to 2.3 times too high (132,790 to 140,897 kHz, where 62,500 is right). With that rate it counted "50 ticks in 785928 us, not 50 in 500000" or the like (0.79 to 0.86 s), judged "APIC timer is wrong", and stopped at "Clocks", with an X there, 37 to 47 s after the start. The page gave way to small technical lines, and the terminal said "It ended before Arnava OS had finished", with what to do |
| 55 ms, then 5 ms | Once the kernel had measured its timer's rate | 1 | It refused: "27 ticks in 2053995 us, not 50 in 500000 … APIC timer is wrong". The same as in the third report |
| 55 ms, then 5 ms | The kernel's first line | 1 | It measured the right rate, with 711 windows thrown away, and then wrote nothing for 40 s, when the script ended it |

**What this means for a tester.** A computer that is busy only once Arnava OS runs costs a few seconds and a sentence that says it is no fault. A computer that is busy from the start can stop Arnava OS before page 1 has its second row, in four of five starts here. The third report's one start of this kind went through, so that was chance. The texts ask to keep the record and to try again, which is right, but none says that a busy computer is the likely cause.

**The cause is in the kernel's measurement,** which keeps a rate after it has thrown away every window it took. Lane A's TASKS item 267 changes that measurement, and it is not in this file. QA does not judge item 267 here: it is to be tested on the file that holds it.

**The late-timer count.** This run kept 45 records whole. In 31 the timer was on time: every one in which QEMU was not held back on purpose, the changed machines and the built faults included. The 4 that were late and the 5 refused for the timer are the starts above, each held back on purpose. In 5 the timer was not reached: the forged kernel and the three processors that are refused before it (B5, E3, E4), and the start that the script ended. On GitHub, neither job of "Test the package" nor either boot on a real processor wrote "late under a hypervisor" (the coordinating session's reading).

## What item 473 asked for: `--full-screen`

None of these starts filled this Mac's screen. QEMU's window was replaced by none at all, so everything but the window itself ran as written. The real full screen ran only on GitHub's Mac (below).

| What | What came |
|---|---|
| The words before it waits | The three lines of [`ALPHA_SCREENS.md`](../design/ALPHA_SCREENS.md), and nothing after them |
| Enter | The machine starts, with `-display cocoa,show-cursor=on,zoom-to-fit=on,full-screen=on`. Every other word that QEMU is given is the normal start's |
| Control+C, Control+Backslash, "no" and Enter, the input's end, a closed terminal (HUP), TERM, all at the question | "Stopped. Arnava OS was not started.", status 130, no QEMU started, and every file of the folder as it was, the record of the start before included |
| `--full-screen --headless`, either order | "Please leave one out: …", nothing started |
| A QEMU with another window | "Please start this without --full-screen, which has been tried only in QEMU's own window on a Mac." |
| The input or the output not a terminal | "Please start this in Terminal: --full-screen waits until you press Enter there." |
| Control+C 12 s after Enter, before the last page | "Stopped.", and the three lines that ask to keep the record. Status 130, nothing left running |
| The terminal closed 12 s after Enter | The same |
| Control+C on the last page | The result, as after a closed window. Status 0 |
| Control+C twice on the last page, with `--software` | The same. The second does not take the result away |
| Control+Backslash on the last page | The same |

**No text for the person names the red button or the top of a screen:** not `START-HERE.txt`, `start.sh`, `start.cmd` or the lines for the page, and neither of the system's pages. The testers' page does not either.

## The lines to paste (item 472)

An address on this Mac stood for the real one, with nothing else in the lines changed. Each case ran in zsh, as Terminal pastes it, and in bash.

| What | What came, in both shells |
|---|---|
| The right file | "arnava.zip: OK", "This is the published file, and it is unpacked. You can start it." |
| The same lines again, over what the first time left | The same, without a question from `unzip` |
| A file with one changed byte | "FAILED", "Do NOT start it. …", and nothing unpacked |
| No file at that address (404) | curl's error, then "Do NOT start it. …" |
| Nobody answers at that address | The same |
| The line for a folder, as it was made | "This is the published folder. You can start it." |
| … with one file changed, or one missing | "Do NOT start it. A file in this folder is missing, damaged or not the published one." |
| … with a changed `MANIFEST.txt` | The same, after "MANIFEST.txt: FAILED" |
| … **with a file added** | **"This is the published folder. You can start it."** |
| The line that starts it | It started, and came to its last line |

**The added file:** `START-HERE.txt` says that the line compares "every other file with MANIFEST.txt". It compares the files that `MANIFEST.txt` names, so an added one is not seen. Nothing that starts reads it, but whoever adds a file to a folder can also tell a person to open it. One sentence should say what the line shows, or the line should count the files. This is a finding for lane B, and no fault of what starts.

## Every test

| # | Result | What was seen |
|---|---|---|
| A1 | **passed** | `shasum -a 256` gives the number above |
| A2 | **for a person** | One folder, with `START-HERE.txt` in it, and `start.sh` the only file that can be run. A file marked as a download starts as any other with `sh start.sh` |
| A3 | **passed** | Ten checksums that match, the licences and the notices. None of nine things about this person and computer that were looked for, outside the project's own public address |
| A4 | **not run** on Linux | On macOS, the same file from two folders |
| A5 | **passed** | It starts from a folder named `పరీక్ష, కొత్త` |
| B1 | **passed** | One line starts it. The window is there after half a second |
| B2 | **passed** | Without QEMU, and without its firmware: one plain message each, and nothing started |
| B3 | **not run** with a real 9.0 | A QEMU that says it is 8.2.2 is refused, with the version it needs. With made-up 9.0.4 and 10.2.1 it goes on. 11.1.3: as B1 |
| B4 | **passed** | No password, no open port. With a made-up user number of 0 it refuses, in words |
| B5 | **passed** | One bit changed in each of the eleven files in turn, and the kernel taken away: each time a file is named, and nothing starts. A kernel changed together with its number in `MANIFEST.txt` is refused by the loader, and the window then shows the firmware's own prompt |
| B6 | **passed** | Two at once from two folders: both end as they should. A second from one folder is refused, and the first goes on |
| B7 | **passed** | With no network allowed to it: the same result, in 34 s |
| C1 | **passed** | Page 1 after 2.1 s |
| C2 | **passed** | At most 4.1 s without a new dot. The picture: 8.0 to 8.1 s |
| C3 | **passed** | 33.1 to 34.3 s, in a window or without |
| C4 | **for a person** | |
| D1 to D3 | **passed** | Both pages, letter by letter, in the first start. Page 2 reads the same in every start of the package as it is that was read |
| D4 | **passed** | Each statement of page 2 has its line in the record. 83 dots and one X make 84 |
| D5 | **passed** | *(Lane D's own programs.)* Both results, whole and once, and "Worked" for both |
| D6 | **passed** | 605 s on page 2, while 21 other starts ran: it had not changed once, and the record had not grown |
| D7 | **not run** | The screen was locked. Behind the lock the window measured 576 by 390 points on a screen of 1920 by 1080, where the third report measured 640 by 432 with the screen on. What a person sees is theirs to say |
| D8 | **for a person** | QEMU names the pointer "QEMU Virtio Tablet (absolute)", which takes no hold of it. A person's hand is the owner's step |
| D9 | **failed** on a large screen | 640 by 480 and 800 by 600: both pages, whole. 1920 by 1080: no pages, but the kernel's plain lines as before them, and a result that asks for a report without naming why. The start file always gives 1280 by 800, so no start as the texts describe it meets this |
| E1 | **passed** | No disk: "Not tested.", a request for a report, and "disk" named. A blank one: "Read only.", the same request, and it is still blank |
| E2 | **failed** | Without a network card, "IOMMU proofs through NVMe" counts as failed. TASKS item 261. "network" is named |
| E3 | **passed** | "missing: AVX2", and with an older processor the whole list |
| E4 | **passed** | "SMAP false", and it stops |
| E5 | **failed** on its words | With 64 and with 96 MiB it stops and names the checks that failed, but not the memory. From 128 MiB on it starts. TASKS item 264 |
| E6 | **passed** | One failure, and seven with both examples among them: the rows, the counts and the record agree |
| E7 | **passed** | A panic while it starts, and one while page 2 is up: its lines take the screen, and the record has them |
| E8, E9 | **passed** | Complete, with the release in it, and none of the nine things |
| E10 | **for a person** | |
| E11 | **failed** on the record | The dots stop, page 1 still says how to leave, and Control+C ends it. The record does not name the check that began last. TASKS item 264 |
| F1 | **for a person** | Asked to quit, QEMU puts up its question and runs on until it is answered. Ended from outside: nothing is left |
| F2 | **passed** | Control+C, and the terminal closed: nothing runs on |
| F3 | **passed** | Nothing of ours or of QEMU's outside the folder |
| F4 | **not run** | It would put the Mac to sleep |
| G1 to G4 | **passed** | The same pages each time, the record of the start before kept whole, a start after two that were broken off, and one from a moved folder |
| H1 to H3 | **passed** | No new port, no file but the package's own and QEMU's firmware, nothing sent |

**The times, beside the earlier reports'.** Each is from this Mac alone, where QEMU emulates the processor.

| | Report 1 | Report 2 | Report 3 | This report |
|---|---|---|---|---|
| Page 1 | 2.3 to 2.8 s | 2.1 s | 2.0 to 2.3 s | 2.1 s |
| The longest stretch without a new dot, the picture left out | 4.2 s | 4.1 s | 4.2 s | 4.1 s |
| The last line of the record | at most 34.5 s | 33.1 to 34.2 s | at most 34.7 s | 33.1 to 34.3 s |
| Without the disk, the IOMMU and the second processor | | | | 19.6 and 19.8 s |

The last line came after 33.1 to 34.3 s in every start of the package as it is that nobody held back: three in the first group, two in a window, two dragged into a terminal, one without a window, one with a download's mark and one without a network. With one processor it is quicker, since the second processor's checks are left out.

**The two times in the texts hold:** half a minute to a minute, and stuck after 2 minutes without a new dot. A computer that is busy from the start is the exception (above).

## GitHub's runs, which are not QA's

### On this commit

[Run 47462307382](https://github.com/vighnesha-os/origins/actions/runs/47462307382) of "Test the package", all five jobs green. It is the project's own test, `cargo xtask package-test`, and not this list. Each job built its own file, from the commit that would merge this one into `main`: SHA-256 `8db7acf19bbd9bf65ba120406c4b1873f35eada3792fc81a36f76aa19303fce7` on both Linux jobs and on the Mac, `ad432e31a53d313581dc0bd29d99ee29410ce6756bde746847c2fa07c3df4055` on Windows. **Neither is the file above.**

| System | QEMU | Processor | Finished in |
|---|---|---|---|
| Ubuntu 24.04 | 11.1.3, as the boot tests pin it | Through KVM, and then the software processor | 47.0 s and 33.8 s |
| Ubuntu 24.04 | Ubuntu's own 8.2.2 | Through KVM. Its software processor was refused, in words | 46.9 s |
| macOS 26 | 11.1.3 from Homebrew | Software | 41.8 s |
| Windows Server 2025 | 11.1.0 | Software. This is not Windows 10 or 11 | 36.4 s |

In all four the start without disk, IOMMU and second processor asked for a report, `--full-screen` was refused where there can be none, the lines for a tester fetched and compared the file, and a changed kernel was refused twice. With KVM and the pinned QEMU that start said "all 84 checks passed, but a part was not tested. Please report it."

[Run 47462307200](https://github.com/vighnesha-os/origins/actions/runs/47462307200), "Test x86-64", was still running when it was read, with both boots on a real processor green. There the alpha's kernel said "82 of 84 checks passed. 2 FAILED, as expected here." under KVM, on Ubuntu 24.04 and 26.04. Under a hypervisor that does not say who it is, the same failures asked for a report, as they must.

### The real full screen, on other files

Two runs on the branch `ci-control/t253`, which never reaches `main`. A program with its own keys and mouse started the package there, on the runner's desktop of 1024 by 768 points, with QEMU 11.1.3 and macOS 26.7.2. **Each built its own file, at another commit, whose terminal still named two ways to leave:** at `67500204`, SHA-256 `61bc05e052c8d64293a62f871c04140fcfb02102b7d7c7410991690de022f4ea`, and at `1cedb6e4`, `b062d1796a2d27b5b80a291aa82389b1108d6cf91cccfa8e918928c21b040995`. So they show what the start does, and not the words of this file.

| What | [Run 47453628959](https://github.com/vighnesha-os/origins/actions/runs/47453628959) | [Run 47454813950](https://github.com/vighnesha-os/origins/actions/runs/47454813950) |
|---|---|---|
| The normal start's window | Not found, by the script's own mistake | 1280 by 832 points, larger than the screen |
| `--full-screen`, once it had settled, and at the last page | 1024 by 640, in full screen | The same |
| The page in a picture of the screen | 1024 by 640, as large as that screen has room for | The same |
| Command and Tab, then Control and C, at the last page | Terminal came to the front, and the start ended: status 0, its result, the record named, nothing left running | The same |
| The mouse at the very top of Terminal's own full screen | Not tried | Terminal's buttons came back |
| The mouse at the very top over the filled screen | QEMU's did not come back | The same |

**GitHub marks both runs as failed.** The step fails as soon as one line of its own is "WRONG". In the first that was its own script, which did not find the normal window. It could not judge the red button there either ("NOT SHOWN"). In the second it was the red button alone: QEMU's buttons stayed away where Terminal's came back. That is why the second way to leave was taken out of the texts. The way that the texts name now worked in both.

**What they did not show:** why QEMU's buttons stayed away, whether a person's mouse brings them back, what QEMU asks at the red button, a way back after the green button in the normal start, and anything that a person's hands or eyes would find.

## Not run, and not shown

- **Command and Tab by a person** in a filled screen. A program pressed them, on GitHub's Mac.
- **A way back after the green button** in the normal start. The texts ask not to click it, and name none.
- **The mouse pointer:** whether a person's click takes it. QEMU's own list is above.
- **A desktop Windows or Linux,** with a person at it. GitHub's servers are another table and are not Windows 10 or 11.
- **A real download address.** An address on this Mac stood for it.
- **The window as a person sees it.** The screen was locked, and nobody woke it.
- **KVM.** This Mac has none, so its last page was seen here only from a kernel built to believe it, and otherwise in GitHub's logs.
- **A real QEMU 9.0,** VirtualBox, and F4.
- **No person has reviewed the code,** or this report.

## What a stranger would stumble over

None of these is a fault of what starts. Each is something a person could take wrongly.

1. **The testers' page is for an older file.** `docs/ALPHA_TEST_GUIDE.md` at this commit names `start.command`, Zoom To Fit in the View menu and a click that takes the pointer, and says nothing of `--full-screen`. Its own last lines say that it changes with the package. It has to, before anyone is sent there.
2. **The filled screen says "close this window"**, on both pages, where a Mac hides the button. The terminal says the right way before the screen is filled. It is the kernel's text, left for a later file.
3. **Two names.** The window, the texts and the terminal say Arnava OS. The record, the loader's first lines, a folder of the package (`boot/EFI/ORIGIN`) and the address for a report say Origin OS or ORIGINS. `START-HERE.txt` does not say why. The testers' page does, in one sentence.
4. **Control+C in the normal window's terminal** ends the machine and says nothing, not even a result that it had. Lane B named that as a limit.
5. **A computer too slow for the timer** shows small technical lines that end in "APIC timer is wrong". `START-HERE.txt` and the terminal ask to keep the record and to try again. Nothing says that the computer may be too busy, which is the likely cause (above).
6. **A kernel that the loader refuses** leaves the firmware's own prompt in the window, after five seconds of "Press ESC". `START-HERE.txt`'s "small technical lines" covers it only loosely.
7. **The line for a folder** calls a folder with an added file "the published folder" (above).
8. **If macOS keeps Terminal out of the folder,** the shell says only "Operation not permitted", since the start file cannot be read at all. `START-HERE.txt` prepares for that in its point 2.

## For a person

The steps of the first report hold, with the second and third reports' changes, and these:

1. **`--full-screen`:** read the lines, press Enter, and leave by Command and Tab and then Control and C, as the terminal says. Was it clear? Did it work?
2. **The green button** in the normal start, only to see what a person can do then. Write down every step that brought the window back.
3. **The pointer** in both: click, and move out.

## How it was done

As in the third report, with the same scripts, in groups, each with its own turn of the Mac. What is new:

- **QEMU's own full screen was not started on this Mac,** by the coordinating session's rule. The starts with `--full-screen` ran with QEMU's window replaced by none.
- **The lines to paste** ran in a terminal of their own, in zsh with bracketed paste as Terminal pastes, and in bash, against a small web server on this Mac.
- **The last pages** were read letter by letter from the kept pictures, with the letters learnt from the first start's page 1.
