# QA report 1: the alpha's package on macOS

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

| | |
|---|---|
| **File** | `arnava-os-0.1.0-dev-6d59c44cb346-not-for-publication.zip`, 19,626,305 bytes. SHA-256 `41591908af3c3fd2911f94e1a82d2b7638dfe1dab2a594bfdd99f068ae04878c` |
| **Result** | **It does not pass.** A tester meets one of the failed tests: the window is too small to read (D7) |
| **Not run** | **Linux, Windows and VirtualBox.** Windows runs on GitHub's server are another table, and are not Windows 11 |
| Built from | `6d59c44cb34650acde8da7b7a5e0ea3b5ca151df`, with `cargo xtask package`, in two clean folders: the same file both times |
| System | macOS 27.0.1 (26A434), Apple M1 Max, QEMU 11.1.3 from Homebrew, on mains power. QEMU emulates the processor on this Mac, so no time here says anything about a real one |
| Who and when | TASKS item 258, part 2, on 2026-12-04: one AI session (lane D), by scripts, in 37 starts. It read the machine's screen through QEMU's monitor, and the records. **No person has tried the package, and no person has reviewed this report** |
| Not independent | The two example programs (TASKS item 256) are lane D's own. The Founder session's start covers them too |

The tests are those of [`QA.md`](QA.md), and "the screens' page" is [`ALPHA_SCREENS.md`](../design/ALPHA_SCREENS.md). "Not run" is never a pass, and a changed file is tested again.

## What was found, worst first

### 1. The window is too small to read (D7)

- **A tester sees:** a window of 320 by 232 points in the middle of a screen of 1920 by 1080, from the first second to the last page. The picture in it is 320 by 200 points, and a letter is 4 points wide. `START-HERE.txt` then advises the opposite of what helps: "If your screen is smaller, make the window smaller."
- **Steps:** unpack the file, type `sh start.sh`, look at the window. Measured with the sizes macOS gives, in all eight starts that used the package's own window.
- **Where it comes from:** the start file's `-display cocoa,zoom-to-fit=on`. With `-display cocoa` alone, in the same package, the window grew to 640 by 432 points as soon as the machine's picture did. That is one dot of the machine for each dot of this screen.
- **Not seen:** the window itself, and what happens when its corner is dragged. This session may not photograph windows or click. See "For a person", 2.

### 2. macOS will very likely refuse the double-click (A2)

- **A tester sees:** after a download with a browser, a message that macOS will not open `start.command`. Its own check rejects the file once it has a download's mark: "rejected, source=no usable signature" (`spctl`). The message itself was not seen. See "For a person", 1.
- **The second way works.** With every file marked as a download, `sh start.sh` came to its end in 33.9 s.
- **For the texts:** both give the double-click first and the line to type second. The other way round, a Mac tester would meet no warning at all.

### 3. Nothing prepares a tester for a start that cannot go on (E3, E4, E5, E7)

- **A tester sees:** the calm page goes away, and small technical lines fill the window. They go round: the newest stand above a blue bar, and older ones below it. The reason is a few lines among up to 50. Nothing says that it has stopped, and the terminal says nothing until the window is closed.
- **Steps:** a panic planted in a kernel built for it, while it starts and while page 2 is up; a processor without AVX2; one without SMAP; 64 and 96 MiB of memory. The start file gives no such machine.
- **The design is kept.** The screens' page says that the log takes the page's place, and the record has every line.
- **For the texts,** one sentence in both, for example: "If the page goes away and small technical lines fill the window, it could not go on. Close the window, keep `arnava-log.txt`, and report it."

### 4. Without a network card, a check that held is counted as failed (E2): TASKS item 261, known

- **Seen:** page 2 rightly says "Network   Not tested. No network card of a kind it knows was found." It also says "82 passed, 2 FAILED" and "FAILED: IOMMU proofs through NVMe".
- **Steps:** the package's own command without `-netdev` and `-device virtio-net-pci`.
- **In the record:** "3 of 3 MSI-X entries (NVMe 3, virtio-net 0) … consistent false: IOMMU failed". The proof's other lines say "consistent true".
- **Who meets it:** no tester, since the start file always gives a card. Every machine without a virtio card does.

### 5. `START-HERE.txt` does not say where to report a fault

It says "Please keep arnava-log.txt" and no more, and has no link to the testers' page. Who has only the ZIP file cannot report anything. It also does not say how long a start takes, or that one FAILED is normal. Page 2 and the terminal do explain that one.

### 6. No text names the oldest QEMU that works (B3)

Both say: "tested with QEMU 11.1.3. Another version may work". Ubuntu brings its own version, which is most likely another one. Only 11.1.3 is on this Mac, so no other was tried.

### 7. When a check never ends, the record does not name it (E11)

- **A tester sees:** the dots stop. Page 1 still says how to leave, and that works.
- **In the record:** the last line belongs to the check before, since a check writes its lines as it ends. The order of the checks is fixed, so a developer can find the one that hangs. The record alone does not say it.
- **Steps:** a file built for it, in which the first check of the row "Other parts" never ends. The row does not appear either, because it comes with its first dot.
- **For the kernel, later:** one line as each check begins (TASKS item 264).

### 8. Small things

- **The record's first bytes are codes for a terminal,** 15 of them, from the firmware. `cat arnava-log.txt` clears the terminal's window first, and an editor shows signs like `[2J`.
- **Before page 1,** for about half a second, the loader's lines stand over the firmware's picture. One says: "TEST trust store: this loader trusts a development key and must never ship". It is true, and the testers' page prepares for "some technical lines". Some will still ask.
- **About 23 seconds in, the window goes black** for a fifth of a second, once or twice, while a check has the screen. Then page 1 is back, whole.
- **A kernel that was changed together with its number in `MANIFEST.txt`** passes the start file, as both texts warn. The loader refuses it: "kernel rejected: section 2 does not match its digest". But that line is in the record alone. The window ends at the firmware's own prompt, `Shell>`, with no word of Arnava OS. Only someone who changes both files gets there.

## The two times the testers' page waits for

They follow the rule in `QA.md`, part C. **They are from this Mac alone.** The rule wants all three systems, so both can only grow.

| | |
|---|---|
| **How long a start takes** | **Half a minute to a minute,** on a Mac with an Apple M1 Max. Eight starts of the unchanged package came to the last page after 33.2 to 34.5 s |
| **After how long without a new dot it is stuck** | **2 minutes,** the least the rule allows. The longest stretch without a new dot was 4.2 s. While the picture is up, for 8 s, no dot can be seen |

Page 1 stands after 2.3 to 2.8 s.

## The testers' page, from its first line to its last

`docs/ALPHA_TEST_GUIDE.md` at `e20bb072221344270d48e87afc296e497265f982`, read as someone who knows nothing else, and held against what was seen. Neither that text nor the package's was changed.

### To change

| Place | What is wrong, unclear or different |
|---|---|
| "What you will see", 2 | "If the window is too small or too large, change its size, and the picture should follow". On this Mac it is always too small (finding 1). Whether the picture follows is for a person |
| "What you will see" | Nothing on a start that cannot go on (finding 3) |
| "Report a fault": "the dots stopped and never went on" | After how long? **2 minutes** |
| "How long it takes" | "About 35 seconds" is right. By the rule: half a minute to a minute |
| "Start it", 1 and 2 | As it comes, Safari unpacks a ZIP file itself after the download and puts it in the Bin. Then there is no ZIP file to check. **That is what I know of Safari, and was not seen here** |
| "Start it", 3 | The double-click comes first, and macOS will very likely refuse it (finding 2). Once a person has seen the message, the page can give its words |
| "What you will see", 1 | "Leave that window open" has no reason beside it. The reason: the result also comes there, after the system's window is closed |
| "What you need" | No oldest QEMU (finding 6) |
| `START-HERE.txt`, "How to remove it" | "Delete this folder. Nothing else is left." The ZIP file is left, as the page says |
| "What has been tried" | To be brought up to date |

### Seen as it says

- `shasum -a 256` with the file dragged behind it. No published number exists yet to compare with.
- `sh` with `start.sh` dragged behind it, from another folder.
- In the terminal: the limits, QEMU's version and the line "Processor:".
- One X in the row "Processors", and "FAILED: speculation controls" on the last page.
- The picture, for 8 seconds.
- On a network without the start file's own server: the two rows the page gives, word for word.
- The next start renames the record to `arnava-log-before.txt`.
- The record has the date, the time and the processor that QEMU made up, and says Origin OS. It has no name of the person, the computer or a folder.
- The commit in the second line of `MANIFEST.txt`, and the six field names of the report form.
- QEMU took about 330 MiB of memory, so "about 1 GB" is enough.
- The message about missing firmware names folders, and so the user's name. The page warns of it.

**Not followed:** the form in a browser, and installing QEMU, which was here already.

## Every test

| # | Result | What was seen |
|---|---|---|
| A1 | **passed** | `shasum -a 256` gives the number above. None is published yet |
| A2 | **for a person** | One folder, with `START-HERE.txt` and `start.command` in it. macOS's question is finding 2 |
| A3 | **passed** | Both licences and `THIRD-PARTY.txt`, ten checksums that match, and in no file any of nine things about this person and computer that were looked for |
| A4 | **not run** on Linux | On macOS, the same file from two folders |
| A5 | **passed** | It starts from a folder named `పరీక్ష, కొత్త`, and writes only there |
| B1 | **passed** | One line starts it, and its window is there after half a second to a second. Finding 1 is on its size |
| B2 | **passed** | Without QEMU, and with QEMU but not its firmware: one plain message each, and nothing started |
| B3 | **not run** | No oldest version is named (finding 6). 11.1.3: as B1 |
| B4 | **passed** | No password, and no open port that a firewall could ask about. With a made-up user number of 0 it refuses, in words |
| B5 | **passed** | One bit changed in each of the eleven files in turn, and the kernel taken away: each time a file is named, "Unpack the ZIP file again", and no start. For `MANIFEST.txt` itself it names the file whose number was damaged |
| B6 | **passed** | Two at once from two folders: both end as they should. A second from one folder: "It is already running from this folder", and the first goes on |
| B7 | **passed** | With no network allowed to it at all: the same result, in 34 s |
| C1 | **passed** | Page 1 after 2.3 to 2.8 s. Before it: QEMU's window, the firmware's picture, the loader's lines |
| C2 | **passed** | At most 4.2 s without a new dot. The picture: 8 s |
| C3 | **passed** | At most 34.5 s |
| C4 | **for a person** | The machine's part is under a minute. The rest is reading |
| D1 | **passed** | Page 1, letter by letter: no difference |
| D2 | **passed** | The six rows come one after another, and no line of the log is seen. For the black window, see finding 8 |
| D3 | **passed** | Page 2, letter by letter: no difference but the counts |
| D4 | **passed** | Each statement has its line in the record. 83 dots and one X make 84. "speculation controls" stands last on page 2 whatever the record's order, as the screens' page wants and `QA.md` does not |
| D5 | **passed** | *(Lane D's own programs.)* Both results, whole and once, and "Worked" for both |
| D6 | **passed** | 605 s after page 2 came, it had not changed once, and the record had not grown |
| D7 | **failed** | Finding 1 |
| D8 | **for a person** | The machine has no mouse, so nothing should be caught |
| D9 | **failed** on a large screen | At 640 by 480 and at 800 by 600, both pages are whole. At 1920 by 1080 there are no pages: today's lines, and at the end three of them. The screens' page allows that and `QA.md` does not. The start file always gives 1280 by 800. Below 640 by 400: **not run,** since the firmware has no such picture |
| E1 | **passed** | No disk: "Not tested." A blank one: "Read only.", and it is still blank |
| E2 | **failed** | Finding 4, TASKS item 261 |
| E3 | **passed** | It stops, and says "missing: AVX2". The kernel says so in its first lines, and not the loader before it, as `QA.md` has it. Finding 3 |
| E4 | **passed** | It stops, and says "SMAP false". Finding 3 |
| E5 | **failed** on its words | With 64 and with 96 MiB it stops and names the checks that failed, but not the memory. From 128 MiB on it starts as it should, and the start file gives 512 |
| E6 | **passed** | One failure: an X, a row with "(no storage)", and counts that add up. Seven, both examples among them: five rows, "And 2 more FAILED.", and all seven at the end of the record |
| E7 | **passed** | Both times the panic's lines take the screen, and the record has them. Finding 3 |
| E8 | **passed** | Complete from the first line to the last, with the release in it. For its first bytes, see finding 8 |
| E9 | **passed** | None of the nine things of A3. Its network addresses are QEMU's own |
| E10 | **for a person** | The field names match. The form was not opened. Finding 5 |
| E11 | **failed** on the record | The dots stopped, and for 45 s nothing more came. Page 1 still said how to leave, and Ctrl+C ended it with nothing left. The record does not name the check that began last (finding 7), and the testers' page does not say after how long to give up: 2 minutes |
| F1 | **for a person** | Asked to quit, QEMU puts up a question and runs on until it is answered, as page 2 says. Ended from outside: nothing is left |
| F2 | **passed** | With Ctrl+C, and by closing the terminal: nothing runs on, and the record goes up to there. The window's own button is for a person |
| F3 | **passed** | After five starts in a window: nothing of ours or of QEMU's outside the folder |
| F4 | **not run** | It would have put the Mac to sleep under other work |
| G1 | **passed** | The same pages, the same result |
| G2 | **passed** | The record of the start before is kept whole |
| G3 | **passed** | After F2: the same result |
| G4 | **passed** | Moved, it starts. Deleted, nothing is left |
| H1 | **passed** | No new port |
| H2 | **passed** | No file but the package's own and QEMU's firmware |
| H3 | **passed** | Nothing sent |

`start.command` itself, run from another folder: to its end both times, in 34.4 and 34.2 s.

## For a person, with the exact steps

On a Mac with QEMU. The file can be made again from its commit with `cargo xtask package`, with the same SHA-256.

1. **The double-click.** Put the ZIP file where a browser can download it, and download it. Unpack it in the Finder and double-click `start.command`. **Write down** every word and button of what macOS says. If it does not start, use the second way of `START-HERE.txt`.
2. **The window.** Start it. Can page 1 be read? Drag a corner: does the picture follow, is it sharp, is any word cut off?
3. **The end.** On page 1, and in another start on page 2, click the window's close button. **Write down** the question, and say yes. Is it gone at once? What does the terminal say?
4. **The pointer.** Click into the window and move out again.
5. **The look** of page 1, the picture and page 2.
6. **The clock,** from opening the testers' page to the last page, with everything read.
7. **Sleep.** Put the Mac to sleep while page 1 is up. Wake it after a few minutes. What does it say?
8. **The report form,** up to its last step, without sending it.

## How it was done

- **Each group of starts** had the file unpacked afresh, and every start went through the package's own start file.
- **For a changed machine,** a small program stood before QEMU in the PATH. It took one option away or changed it, and wrote down the command.
- **For E6, E7 and E11,** the fault was planted in a scratch copy of the source and packaged there. Those files have numbers of their own and were given to nobody.
- **The letters** were learnt from page 2 and the names of page 1's rows, and then read on every picture. A letter changed on purpose was found.
- **Mistakes of the scripts:** the first fifth start in a window read the record of the start before it and ended too early, and E11 went wrong twice, once in building its file and once in watching it. Each was done again, and only the later runs are in the table.
