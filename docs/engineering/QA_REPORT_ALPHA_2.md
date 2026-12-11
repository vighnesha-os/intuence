# QA report 2: the alpha's package with step P4, on macOS

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

| | |
|---|---|
| **File** | `arnava-os-0.1.0-dev-15da0a7588d8-not-for-publication.zip`, 19,640,057 bytes. SHA-256 `007faccf17268c8bf5842678d68864fa42cf7926fadfda2884d7a74bc34c727c` |
| **Result** | **No pass.** The test that failed the first package, the window's size (D7), **was not run on this one**: the Mac's screen was locked while the tests ran. Of the other tests that were repeated, only E5 failed, as before |
| **Still failed, as before** | E2 (TASKS item 261), E5 and E11 (TASKS item 264), and D9 on a large screen. The kernel is the first package's, byte for byte. A start as the texts describe it makes none of these machines. E11 needs a check that hangs |
| **Not run** | **Linux, Windows and VirtualBox.** The new `start.cmd` was read and never run. Windows runs on GitHub's server are another table, and are not Windows 11 |
| Built from | `15da0a7588d8e4f351b5bfafe1c7b4df264c5a81`, with `cargo xtask package`, in two clean folders: the same file both times |
| System | macOS 27.0.1 (26A434), Apple M1 Max, QEMU 11.1.3 from Homebrew, on mains power. QEMU emulates the processor on this Mac, so no time here says anything about a real one |
| Who and when | TASKS item 258, part 2, on 2026-12-04: one AI session (lane D), by scripts, in 16 starts. **No person has tried the package, and no person has reviewed this report** |
| Not independent | The two example programs (TASKS item 256) are lane D's own |

The tests are those of [`QA.md`](QA.md). The first report is [`QA_REPORT_ALPHA_1.md`](QA_REPORT_ALPHA_1.md), and its finding numbers are used here.

## What was repeated, and what was not

`QA.md` asks for the whole list on a changed file. For this one, the coordinating session asked for the failed and the changed tests. **What was not repeated rests on this comparison:**

- **The same, byte for byte:** the loader, the kernel, the test disk, the file for the network check, `start.command`, the licences and the notices.
- **Changed:** `START-HERE.txt`, `start.sh` and, with them, `MANIFEST.txt`. **New:** `start.cmd`.
- **The command that `start.sh` gives QEMU** differs in one word: `-display cocoa,zoom-to-fit=on` is now `-display cocoa`.

So the machine inside the window is the first report's machine.

## The first report's findings

| # | Now |
|---|---|
| 1, the window (D7) | **Changed, and not measured on this file.** See below |
| 2, the double-click | **The texts are right.** `START-HERE.txt` gives the Terminal first. The double-click is second, with the reason why macOS may refuse it. With a download's mark on every file, `sh start.sh` came to its end in 33.8 s. `spctl` still rejects `start.command`. The words macOS shows are for a person |
| 3, a start that cannot go on | **Repaired.** `START-HERE.txt` says what it looks like and what to do. The terminal says it too, after the window is closed. Seen with a processor without AVX2 and with 64 MiB of memory |
| 4, no network card (E2) | As before: TASKS item 261 |
| 5, where to report, how long, one FAILED | **Repaired.** All three are in `START-HERE.txt`. The address for reports opens without an account |
| 6, the oldest QEMU (B3) | **Named, and held to.** With a QEMU that says it is 8.2.2, the start file stops before the start and says which version it needs. With 9.0.4 and 10.2.1 it goes on. These were made-up answers to `--version`: **no real older QEMU was run** |
| 7, a check that never ends (E11) | As before: TASKS item 264 |
| 8, small things | As before |

### The window (D7)

- **Measured:** 576 by 390 points, in all six starts with a window.
- **That is not its size.** The Mac's display went off six minutes before the first of them, and its session was locked when I looked afterwards. macOS opens a window with a short movement that begins at nine tenths of its size, and on the locked screen it stayed there: the first size was 288 by 246, where the first report has 320 by 272.
- **What to expect:** 640 by 432 points, with letters 8 points wide. The first report measured that with the same QEMU and the same `-display cocoa`. It is no measurement of this file.
- **2026-12-04: D7 was not run on this file, and will not be.** The screen was locked, and before it was open again the package was to be changed once more: its first runs on GitHub's Linux and Mac computers had failed. D7 is measured on the file that follows, which gets a report of its own.

## New, and small

Nothing here stopped a start. All four are in the texts.

1. **`START-HERE.txt`, macOS: a click is missing.** It says to drag `start.sh` into Terminal's window and press Enter. The testers' page, and the lines for Windows in the same file, say to click in that window first. As I know macOS, the Finder is still in front after the drag, and Enter there begins to rename the file. This was not seen here.
2. **What if someone does not choose "Allow"?** `START-HERE.txt` does not say. If macOS lets Terminal read `start.sh` alone, the start file says it well: "Move it to your home folder, and start it there." If not even that, only the shell speaks: "Operation not permitted". The testers' page has the way out for both. A sandbox stood in for macOS's own refusal.
3. **A start whose dots stopped:** after the window is closed, the terminal asks "Did it end by itself, or had its page given way to small technical lines?" It was neither. `START-HERE.txt` has the case.
4. **The terminal must stay open:** closing it ends the start, and the result comes there. The testers' page says to leave it open. `START-HERE.txt` does not.

## The times

| | First report | This file |
|---|---|---|
| Page 1 | 2.3 to 2.8 s | 2.1 s |
| The longest stretch without a new dot | 4.2 s | 4.1 s |
| The test picture | 8 s | 8 s |
| The last line of the record, in a window | 33.2 to 34.5 s | 33.1 to 34.2 s, with the screen off |

**The two times in the texts hold:** half a minute to a minute, and stuck after 2 minutes without a new dot. Both are from this Mac alone.

## Every test

"As before" means not repeated, with the first report's result, by the comparison above.

| # | Result | What was seen |
|---|---|---|
| A1 | **passed** | `shasum -a 256` gives the number above. None is published yet |
| A2 | **for a person** | One folder, with `START-HERE.txt` in it |
| A3 | **passed** | Eleven checksums that match, the licences and the notices. None of nine things about this person and computer that were looked for, outside the project's own public address |
| A4 | **not run** on Linux | On macOS, the same file from two folders |
| A5 | **passed** | It starts from a folder named `పరీక్ష, కొత్త` |
| B1 | **passed** but for D7 | One line starts it, and its window is there after half a second to a second |
| B2 | **passed** | Without QEMU, and without its firmware: one plain message each, and nothing started |
| B3 | **not run** with a real 9.0 | Finding 6, above. 11.1.3: as B1 |
| B4 | **passed** | No password, no open port. With a made-up user number of 0 it refuses, in words |
| B5 | **passed** | One bit changed in each of the twelve files in turn, and the kernel taken away: each time a file is named, and nothing starts |
| B6 | as before: passed | |
| B7 | **passed** | With no network allowed to it: the same result, in 34 s |
| C1 to C3 | **passed** | The times above |
| C4 | **for a person** | |
| D1 to D3 | **passed** | Both pages, letter by letter, in the pictures of three starts: no difference but the counts |
| D4 to D6 | as before: passed | *(D5: lane D's own programs.)* Page 2 again has "Worked" for both |
| D7 | **not run** | The screen was locked. Above |
| D8 | **for a person** | |
| D9 | as before: **failed** on a large screen | |
| E1 | as before: passed | |
| E2 | as before: **failed** | TASKS item 261 |
| E3 | **passed** | "missing: AVX2", and now the terminal's words |
| E4 | as before: passed | |
| E5 | **failed** on its words | With 64 MiB it stops and names the checks that failed, but not the memory. TASKS item 264 |
| E6, E7 | as before: passed | |
| E8, E9 | **passed** | Complete, with the release in it, and none of the nine things |
| E10 | **for a person** | |
| E11 | as before: **failed** on the record | TASKS item 264 |
| F1 | **for a person** | Asked to quit, QEMU puts up its question and runs on until it is answered. Ended from outside: nothing is left |
| F2 | **passed** | Ctrl+C with a window and without one, and the terminal closed: nothing runs on |
| F3 | **passed** | Nothing of ours or of QEMU's outside the folder |
| F4 | **not run** | It would have put the Mac to sleep under other work |
| G1 to G4 | **passed** | The same pages each time, the record of the start before kept whole, a start after two that were broken off, and one from a moved folder |
| H1 to H3 | **passed** | No new port, no file but the package's own and QEMU's firmware, nothing sent |

`start.command`, run from another folder: to its end both times, in 33.6 and 33.3 s.

## The testers' page

`docs/ALPHA_TEST_GUIDE.md` at `4112795c872da5a69fe5f5b7f9974eca8f95e196`, which is not on `main` yet. Only what it says of this package was held against it. Two places:

- **"What has been tried"** has to follow this report.
- **Its QEMU "9.0 or newer"** is the start file's limit. Nobody here has run 9.0.

## For a person

The eight steps of the first report hold, with three changes:

1. **The double-click** is now the second way in both texts. Please try both, and write down macOS's words.
2. **The drag:** after dropping `start.sh` into Terminal, press Enter **without** clicking first. What happens?
3. **The window:** can page 1 be read as it opens? Then choose Zoom To Fit in the View menu and drag a corner. Does the picture follow, and is it sharp?

## How it was done

As in the first report, with the same scripts. Two things went otherwise:

- **The screen was locked,** as D7 says. The scripts now look whether the screen is on before they measure a window.
- **The letters** were to be learnt again from the first start. Its last picture of page 1 was taken while the page was being drawn, so a few letters were missing. The kept pictures were read with the first run's letters instead.
