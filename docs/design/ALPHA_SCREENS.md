# The alpha's screens: the exact words

TASKS item 259, part 1, for item 255. 2026-12-03, by an AI session, against batch 15 at `d9b23ca0`. No person has reviewed it. Nothing in it has been tested with people; **(A)** marks each guess about them.

**Size:** 80 columns by 25 rows of printable ASCII. The text uses rows 1 to 24; the console's cursor bar needs row 25. It is drawn from the top left corner, at the largest whole-number scale that fits: on QEMU's usual 1280 by 800 pixels that is exactly 80 by 25, in letters twice today's size. A larger screen stays empty around it. One below 640 by 400 pixels shows today's screen instead.

## Page 1: the limits, with the progress under them

Drawn before the first check, and left there until the last has ended. So it can be read in peace, and a person whose start hangs still sees how to leave.

```text
  Arnava OS 0.1.0-dev, build 0                        A development snapshot

  This is an early test version of a new operating system, not a product.
  * Use it only in a virtual machine. It has never fully started elsewhere.
  * Never use it for real data.
  * AI tools wrote almost all of it. No person has reviewed the code line
    by line.
  * Its signature uses a test key that anyone can use. To check your copy,
    compare the file's SHA-256 with the published one.

  It will start, check itself, show the result and stop. Nothing you type
  or click does anything yet. How long it takes depends on your computer.
  Before the result, a test program draws a picture for about 8 seconds.

  The full record is in arnava-log.txt, in the folder you unpacked.
  To leave at any time, close this window.

  Running 79 checks. A dot means passed. An X means FAILED: see the result.
  1 Memory             .....
  2 Clocks             ......
  3 Processors         ....X..........
  4 Programs           ............
```

Rows `5 Disk and network` and `6 Other parts` follow. A row appears when its first check begins, and a dot is added as each check ends, so the console only appends. The sentence about the picture is there only if the build draws one (item 240).

## Page 2: the result, which stays until the window is closed

```text
  Arnava OS 0.1.0-dev, build 0                        A development snapshot

  Arnava OS has started, checked itself and finished. This page stays here.
  79 checks: 78 passed, 1 FAILED.
  The full record calls this result "degraded", and has the details.

  FAILED: speculation controls
    These guards keep one program from learning another's secrets by timing.
    At least one is missing here, or could not be confirmed, so programs are
    not fully protected from each other. QEMU's software processor has none
    of them: there, this check always fails. Arnava OS went on.

  Programs  Worked. Programs that broke a memory rule on purpose were ended.
  Isolation Worked. One example program could not change another's memory.
  Messages  Worked. Two example programs talked, and every answer was right.
  Disk      Worked. Test data was written to a virtual disk and read back.
  Network   Worked. It got an address, its pings were answered and a small
            file arrived. It talked only to the virtual machine program.
  Picture   Worked. A test program drew the picture you saw.

  The full record is in arnava-log.txt, in the folder you unpacked.
  To leave, close this window. If you are asked whether to quit, say yes.
  Never use this version for real data.
```

### When "remapped I/O APIC" failed (2026-12-04)

On Linux with KVM this check fails at every start, so it needs a text too. It has two rows, whether it failed alone or with one other check:

```
  FAILED: remapped I/O APIC
    The filter for one kind of device signal did not show all that it must.
    With KVM, on Linux, that is expected. Without KVM, please report it.
```

If both checks that have a text failed, the long text of "speculation controls" does not fit under it, so that one has two rows here. The page then has 24 rows, and the rest of it stays as above:

```text
  FAILED: remapped I/O APIC
    The filter for one kind of device signal did not show all that it must.
    With KVM, on Linux, that is expected. Without KVM, please report it.
  FAILED: speculation controls
    Programs are not fully protected here from learning each other's secrets
    by timing. At least one guard is missing, or could not be confirmed.
```

- **What the check does:** it sends a timer's interrupts through the filter that the IOMMU has for interrupts (ADR-0007 I8), and looks whether the filter stops those that it must stop. KVM does not filter this one kind (ADR-0013's table).
- **Why the text is so general:** the page does not know where it runs, and the check can also fail in other ways, for example if the interrupts never arrive.
- **Why "did not show", and not "did not do":** the check also fails if a signal sent before the block is taken more than 5 ms late. The filter then did its part, and only the proof is missing (TASKS 266).
- **How a tester knows whether it was KVM:** the start file says so in the terminal. **(A)** That a tester looks there.

## What the kernel fills in. Every other word is fixed

| On the page | From |
|---|---|
| `Arnava OS` | One constant, written once and used everywhere on both pages. Not `origin_version::PRODUCT`: the files still carry the earlier names, and the name's last word is the owner's |
| `0.1.0-dev`, `0` | `origin_version::VERSION` and `BUILD` |
| `79` and the counts | `Proof::ALL.len()`, and the tally: passed, failed and, if any, `, 6 did not run`. They add up to the total. If all passed: `79 checks: all passed.`, and no row about "degraded" |
| Dots and X | Each `Tally::record`. Row 1 starts at `Backtrace`, 2 at `ApicTimer`, 3 at `Iommu`, 4 at `Preemption`, 5 at `Pcie`, 6 at `Vfs` |
| Each failure | One row, with what is withheld in brackets, as the log has it: `FAILED: NVMe (no storage)`. From `Proof::name` and `Consequence::Withdraw`, in boot order, `speculation controls` last. Only that one and `remapped I/O APIC` have a text. Both are left out when more than two checks failed. `speculation controls` has its short text only if `remapped I/O APIC` failed too |
| More than six failures | The sixth row is `And 4 more FAILED. The end of the full record names them all.` |

| Line | What it says, and when |
|---|---|
| Programs | `Worked.` with its text: `RustProgram` passed. If it fails, the boot is refused |
| Isolation, Messages | `Worked.` with its text: the proofs "the isolation example" and "the messages example" passed, each for its own line (item 256). Failed: `FAILED. It did not show what it should. Arnava OS went on.` |
| Disk | `Worked.` with its text: `Nvme` passed, and `storage::on_pattern_disk` and `storage::writable` both say yes. If only `Nvme` passed: `Read only. It is not a prepared test disk, so nothing was written.`, or, with no `storage::geometry`, `Not tested. No disk of a kind it knows was found.` |
| Network | `Worked.` with its text: item 255's new result says so, and the launcher gives the card QEMU's own network alone. With no card, which is not a failure: `Not tested. No network card of a kind it knows was found.` So that result needs three answers, not two |
| Picture | `Worked.` with its text: item 240's check read the picture back from the screen. No picture in the build: no line |
| Any of them | It did not run: `Not run, because an earlier check failed.` Disk, Network or Picture failed: `FAILED. Arnava OS went on without it.` |

**When it cannot go on:** a panic, a refused boot and an unrecoverable exception clear the page and show today's lines, with nothing added, and at today's size only if that puts no report at risk. The loader's lines, before page 1, stay as they are.

**English only.** The font has no other letters. Telugu and Hindi need fonts we may ship and a text engine that joins and places their letters (`CLAUDE.md` §51), and neither exists. Their letters drawn one to a cell would be wrong.

## As built (TASKS item 255, 2026-12-03)

By the AI session that built both pages. The words are the ones above: the kernel's own tests compare them with the two blocks of this document, kept word for word in `framekernel/src/alpha_page/` (`cargo xtask limits-gate` holds those files to this document), and one more sentence was the coordinating session's. What the page says or does that this document left open, or that is now otherwise:

- **The checks are 84,** not 79: more came before this was built, and the network card's is one of them. The counts come from the table, as above. On QEMU's software processor a whole start says "84 checks: 83 passed, 1 FAILED."
- **Which screens:** at least 640 by 400 pixels and at most 1280 by 800, since the hidden log has a place in memory for every pixel of it. Any other shows today's screen. QEMU's own size, which every boot test has, is 1280 by 800.
- **No cursor bar.** Row 25 is empty.
- **When a row appears:** when the first check of its part ends, not when it begins.
- **The kernel's own lines are never seen,** not even for a moment: from its first line the log is drawn into memory. The loader's lines stay on the screen until the kernel draws page 1 over them.
- **A check that draws on the screen** (question 2): the console's checks draw into the hidden log. After a program had the display, the page is drawn whole again with the next check that ends.
- **The last page comes after the picture,** and waits for the screen if a processor is late in giving it back.
- **Picture, not tested:** "Not tested. It has no screen that this picture can be drawn on."
- **When it cannot go on:** the whole log takes the page's place, at today's size, once the reason is on the serial port. One case leaves page 1: a report that fails in its turn on a processor that has no number yet.
- **What the log says of drawing** (the times and sections of the console's checks) is of memory in this version, and not of a screen.
- **The limits** are in one file, `framekernel/src/alpha_limits.txt`, each with the rows of the requirements matrix it rests on and their states. `cargo xtask limits-gate`, part of `check`, fails when one of those states changes, until a person or a session has read the sentence again.

## Seen on the screen (2026-12-04)

The session that wrote these pages looked at three pictures of them as built, from QEMU at 1280 by 800: page 1 with four rows of progress, the test program's picture, and page 2. Both pages say what is written above, in the places it gives them.

**One change, on row 18.** The Founder session saw an X under "Processors" and nothing that said why. On the development Mac, by item 255's timings, about 20 seconds of checks and then the picture come before the result. So the row now sends the reader there. It is as wide as the old one, and no row moves. It is true on every machine: the result names each failed check or, past six rows, says where they all are. It promises no reason, since only one check has a text. If the start cannot go on, the log takes the page's place, as before.

**What may still confuse a first-time tester, worst first (A).** None of it holds up the package:

1. **The window may be taller than the screen.** It needs 800 rows of pixels and its frame, and a common laptop has 768. The progress and "To leave" are at the bottom. Try it on such a screen (QA's D7), or have QEMU fit its window.
2. **Is a FAILED normal here?** It depends on the processor that the start file chose, which the terminal shows. For the tester's page: "On a Mac and on Windows, a normal start shows one X, in the row Processors, and ends with 1 FAILED: speculation controls. On Linux, look at the line "Processor:" in the terminal. With KVM, a normal start shows one X in the row Disk and network, for remapped I/O APIC. It can show a second one in the row Processors, for speculation controls. Without KVM it is as on a Mac. Please report any other X." *(Changed on 2026-12-04. It said that Linux can show one or none, before the package had been started there. In CI run 47278680600, under KVM, 83 of 84 checks passed with QEMU 11.1.3 on an Intel processor, and 82 of 84 with Ubuntu's 8.2.2 on an AMD one. So the run does not show whether QEMU or the processor makes the difference for speculation controls.)*
3. **The picture can pass for the desktop,** and then it is gone. For the tester's page: "A sunset over water fills the window for about 8 seconds. It is a test picture, and nothing in it can be clicked."
4. **Nobody can see how much is left.** "Programs" takes most of the time and is one long row of dots. The tester's page gives QA's two times (question 5). In a later version, the row could also show how many checks are still to come.
5. **"Isolation Worked" reads as one phrase,** because a single space separates them. One more column before every "Worked" fits, if the page is touched again.

## Questions and needs, with what I recommend

1. **Answered.** The Founder session read what the pages claim in public and accepted it on 2026-12-03, under item 440, for building and for our own testing: who wrote the system, the test key (until item 268 is decided), the failed check shown and explained, and the name. It changed page 1's first sentence. Publishing stays the owner's word.
2. **Lane B:** some checks draw on the screen (the console's own, and item 239's). Draw the current page again, whole, after each.
3. **Lane B:** a click in QEMU's window can capture the mouse; its help gives Ctrl+Alt+G to free it. I recommend a launcher that never captures it; otherwise both pages need a row.
4. **Lane B:** the log's name is yours, if the launcher and both pages use the same one.
5. **QA (258) and the tester's page (257):** how long a start takes, and after how long without a new dot it is stuck. The screen says neither.

## Why

- **Show what is happening, and how much is done once a wait passes 10 seconds:** Nielsen, [heuristic 1](https://www.nngroup.com/articles/ten-usability-heuristics/) (1994, reviewed 2024) and [response times](https://www.nngroup.com/articles/response-times-3-important-limits/) (1993, updated 2014). The dots count checks, not time.
- **No meaning by colour alone, no text that times out, strong contrast:** [WCAG 2.2](https://www.w3.org/TR/WCAG22/) (2024-12-12), criteria 1.4.1, 2.2.1 and 1.4.3. The console's text has 14.1 to 1, and 4.5 is the least. WCAG is for the web: it guides this, and no conformance is claimed.
- **(A)** That newcomers read page 1, follow the dots, know "pings" and "SHA-256", are not alarmed by one or two `FAILED` in a normal start, and take the picture for what page 1 said it is.

All read on 2026-12-03. No other system's screens were looked at.
