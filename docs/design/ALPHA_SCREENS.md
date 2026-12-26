# The alpha's screens: the exact words

TASKS item 259, part 1, for item 255. 2026-12-03, by an AI session, against batch 15 at `d9b23ca0`. No person has reviewed it. Nothing in it has been tested with people; **(A)** marks each guess about them.

**These are the pages of the next package** (owner item 472), as the Founder session accepted them and as they are built. Those of the first package are in this file's history, up to `24071ccd`. The five files in `framekernel/src/alpha_page/` are the five blocks marked `text` below, word for word, and `cargo xtask limits-gate` holds them to it.

**Size:** 80 columns by 25 rows of printable ASCII. The text uses rows 1 to 24. Row 25 is empty but for one row of page 1, which comes only while the keyboard's check waits for a key to be let go (TASKS item 429, below). It is drawn from the top left corner, at the largest whole-number scale that fits: on QEMU's usual 1280 by 800 pixels that is exactly 80 by 25, in letters twice today's size. One below 640 by 400 pixels shows today's screen instead. **So does one larger than 1280 by 800,** whole: the kernel draws the hidden log at the largest screen that shows the pages, and no larger (`LARGEST` in `framekernel/src/alpha.rs`). The start file's firmware always gives 1280 by 800, and full screen does not change that size, so no start that the texts describe meets it. *(A published limit, decided by the Founder session on 2026-12-11 under owner item 440. Until then this page said that a larger screen stays empty around the pages. Why the result asks for a report there is TASKS item 264's.)*

## Three cases, and what the kernel must know for each

| Case | When | What the pages say |
|---|---|---|
| **(a) QEMU's software processor** | The hypervisor's own CPUID leaf names it. The processor offers none of the controls, on every processor of the machine. "speculation controls" is the only check that failed, every check ran, and every part of the package's machine was there and worked (below) | One X is expected |
| **(b) KVM** | That leaf names KVM. Only these failed, and every check ran: "remapped I/O APIC", by the two steps that KVM always fails and no other; and "speculation controls", where something is not offered, everything that the kernel sets there read back as set, and all processors are alike in it. It does not set every control that a processor offers (ADR-0017). If "remapped I/O APIC" failed alone, nothing is asked of those controls, since their own check passed. Every part of the package's machine was there and worked (below) | One X is expected, or two |
| **(c) Anything else** | No hypervisor, another one (but for VERW_CLEAR alone, below), one more failure, a check that did not run, a control that the kernel set and that did not read back, two processors that differ in a failed "speculation controls", or a part of the package's machine that failed, was not found, was only read or was not tested | The word "expected" stands nowhere on the last page, and the person is asked to report it |

The leaf chooses words and nothing else. The verdict, the counts and the record stay as they are, and a machine that names itself wrongly gets a wrong sentence and no better result.

*Accepted, not built yet (TASKS item 282, 2026-12-07):* one more failure, or a check not measured, will no longer take "expected" away from a failure that this machine expects. Case (c) then keeps that failure's mark, and still asks for a report. A network that is not QEMU's own (TASKS item 288) is case (c), with no mark at all. The words are under "Accepted, not built yet", after case (c).

## Page 1: the limits, with the progress under them

Drawn before the first check, and left there until one second after the last has ended (TASKS item 426), so that its last marks can be seen. So it can be read in peace, and a person whose start hangs still sees how to leave. Here in case (a), while it runs:

```text
  Intuence Operating System, Alpha 1                  A development snapshot

  This is an early test version of a new operating system, not a product.
  * NEVER use it for real data.
  * Use it only in QEMU. It has never fully started elsewhere.
  * AI tools wrote almost all of it. No person has reviewed it line by line.
  * Its signature uses a test key that anyone can use. To check your copy,
    compare the file's SHA-256 with the published one.

  It will start, check itself, show the result and stop. Nothing you type or
  click does anything yet. Its network check runs only on QEMU's own network.
  Before the result, a test program draws a picture for about 8 seconds.
  The full record is in intuence-log.txt, in the folder you unpacked.
  To leave at any time, close this window.
  In a Mac's full screen: press Command+Tab, then Control+C in the terminal.

  Running 84 checks. A dot means passed. An X means FAILED: see the result.
  A ? means not measured or not checked: see the result.
  1 Memory             .....
  2 Clocks             ......
  3 Processors         ....X..........   One X is expected in this row.
  4 Programs           ............
  5 Disk and network
  6 Other parts
```

- **The note stands beside its row,** where the X will be and where the owner looked. It is there before the first dot of that row.
- **All six names stand there from the start,** and no longer one by one. So the note can be there early, and a person sees how many rows are still to come.
- **In case (b)** the same note stands beside row 5, in the same column. It stands beside row 3 too if the first processor's record says that something is not offered. Then that X must come, and the note never says "may":

```text
  3 Processors         ....X..........   One X is expected in this row.
  4 Programs           .........................................
  5 Disk and network   .....X.           One X is expected in this row.
```

- **In case (c)** there is no note. If page 1 had one and something else fails as well, the last page is that of case (c).
- **The note promises one X and no more.** It goes once another check of its row has failed, once the check that it means has passed, and once any check has ended not checked. So it never stands beside an X that it does not mean, and never promises what the last page will not say.
- **The second limit says "only in QEMU"** (TASKS item 376, 2026-12-17), in place of "only in a virtual machine", so that page 1 agrees with START-HERE.txt and the guide since TASKS item 334. Its second sentence stays: it has never fully started outside QEMU.
- **While the keyboard's check waits for the keys,** page 1 is there, and after 3 seconds it has one row more ("Keys that kept coming", below).

## The last page: the result, which stays until the window is closed

### In case (a)

```text
  Intuence Operating System, Alpha 1                  A development snapshot

  RESULT: 83 of 84 checks passed. 1 FAILED, as expected here.

  Intuence Operating System has started, checked itself and finished.
  Programs   Worked. Programs that broke a memory rule on purpose were ended.
  Isolation  Worked. One example program could not change another's memory.
  Messages   Worked. Two example programs talked, and every answer was right.
  Disk       Worked. Test data was written to a virtual disk and read back.
  Network    Worked. It got a small file, from QEMU and not the internet.
  Picture    Worked. A test program drew the picture you saw.

  FAILED: speculation controls (expected here)
    QEMU's software processor has none of the guards that keep one program
    from learning another's secrets by timing. So this check always fails on
    it, and programs are not fully protected from each other.

  The full record is in intuence-log.txt, in the folder you unpacked.
  It calls this result "degraded", because not every check passed.
  To leave, close this window. If you are asked whether to quit, say yes.
  In a Mac's full screen: press Command+Tab, then Control+C in the terminal.
  NEVER use this version for real data.
```

### In case (b), with both failures

This is one of the longest pages: 24 rows, as many as a last page can have. With one failure, only that one's rows stand there, and the first line says `83 of 84` and `1 FAILED`.

```text
  Intuence Operating System, Alpha 1                  A development snapshot

  RESULT: 82 of 84 checks passed. 2 FAILED, as expected here.

  Intuence Operating System has started, checked itself and finished.
  Programs   Worked. Programs that broke a memory rule on purpose were ended.
  Isolation  Worked. One example program could not change another's memory.
  Messages   Worked. Two example programs talked, and every answer was right.
  Disk       Worked. Test data was written to a virtual disk and read back.
  Network    Worked. It got a small file, from QEMU and not the internet.
  Picture    Worked. A test program drew the picture you saw.

  FAILED: remapped I/O APIC (expected here)
    With KVM, QEMU's filter for one kind of device signal lets through what
    it should stop. So this check always fails with KVM.
  FAILED: speculation controls (expected here)
    At least one guard that keeps a program from learning another's secrets
    by timing is missing here, so programs are not fully protected.

  The full record is in intuence-log.txt, in the folder you unpacked.
  It calls this result "degraded", because not every check passed.
  To leave, close this window. If you are asked whether to quit, say yes.
  In a Mac's full screen: press Command+Tab, then Control+C in the terminal.
  NEVER use this version for real data.
```

### In case (c)

The page is the same but for these rows, here with "speculation controls" as the only failure:

```text
  RESULT: 83 of 84 checks passed. 1 FAILED. Please report it.

  FAILED: speculation controls
    These guards keep one program from learning another's secrets by timing.
    At least one is missing here, or could not be confirmed, so programs are
    not fully protected from each other.

  The full record is in intuence-log.txt, in the folder you unpacked.
  It calls this result "degraded". START-HERE.txt says how to report it.
```

- **That text names no remedy:** a processor that lacks a control in hardware gets nothing from an update (the Founder session's words under owner item 472, 2026-12-07).
- **With no hypervisor, VERW_CLEAR alone has a text of its own on AMD's family 1AH or later** (decision item 482, condition F; the same words under item 472). Such a processor that does not report VERW_CLEAR fails "speculation controls" against the Transient Scheduler Attacks (ADR-0017 Amendment 3). Where VERW_CLEAR is all that is missing, the text's three rows are `These guards keep one program from learning another's secrets by timing.`, `One is not confirmed: the processor does not report it. An update of the` and `computer's firmware may add it.` They name firmware alone, since Intuence Operating System loads no microcode itself. Where anything else is missing as well, the text is the one above. Under any hypervisor, as CPUID leaf 1 says, whose host may not pass VERW_CLEAR on, the failure is expected where VERW_CLEAR is all that is missing: on QEMU's software processor the text is its own, and under KVM or any other hypervisor it is the KVM one above (the review of TASKS item 272, its seventh finding, 2026-12-06). With no hypervisor it is never expected.
- **AMD's family 19H has its own text** (the same review, its sixth finding; the same words under item 472): AMD says that family never reports VERW_CLEAR, even after an update, so whether its VERW clears anything cannot be confirmed, and the family is outside the declared scope. With no hypervisor, and VERW_CLEAR all that is missing, the text's three rows are `These guards keep one program from learning another's secrets by timing.`, `One cannot be confirmed: this family of processors never reports it,` and `even after an update. This system is not made for this family.` The Founder session accepted these words and the 1AH ones above for the owner; no person has read them.
- **"remapped I/O APIC" has one row here:** `The filter for one kind of device signal did not show all that it must.`
- **More than two failures:** no check has a text, and the list is as it is today, with six rows at most.
- **Checks that did not run:** `RESULT: 70 of 84 checks passed. 2 FAILED, 12 did not run. Please report it.`
- **All passed, in every case:** `RESULT: all 84 checks passed.` There is no failure, no row about "degraded" and no request to report.
- **The picture failed.** It comes after the checks and is not one of them, and it fails nowhere without a fault. So no failure is expected beside it. If every check passed, the row is `RESULT: all 84 checks passed, but the picture FAILED. Please report it.`, and the one about the record is `START-HERE.txt says how to report it.` *(The building session's words, after the review. The Founder session has not read them.)*
- **The picture was ended from the keyboard** (TASKS item 427, 2026-12-25; the HCI Architect's words, by rules that the Founder session decided). The secure attention key gives the screen back to the system. A person who presses it during the picture ends it early, and that is no fault. Its row is `Picture    Ended early from the keyboard. That is no fault.` The result stays what it was, a good one too, and the picture is not among the parts that did not work. The row names no keys. A fault stays a fault, whether the key came or not: a wrong pixel that was read while the program still had the screen, a program that ended in any way that losing the screen does not explain, or a screen that the console did not get back. The four ends that count as "ended early" are in the table of `framekernel/src/picture.rs`, each with all its limits.
- **A part that was not tested.** A check passes on a machine that has nothing for it to test, and the picture needs a screen. The package's machine always has every part, so there it is a fault, and nothing is expected beside it. The parts are the disk, the network and the picture, which have rows of their own, and seven that have none: device protection (the IOMMU), a second processor, device interrupts, disk interrupts, the firmware's tables, the loader's random value, and the full record itself. TASKS item 253's sixth part lists every check that passes untested, and why each is one of these or not. With a failed check the result is as above, with "Please report it." If every check passed: `RESULT: all 84 checks passed, but a part was not tested. Please report it.`, and the same row about the record. The part's own row says which and why, as below. The seven have their names in the record and in the terminal alone, as the result asks for the report. *(The coordinating session's words, after QA's second and third readings on 2026-12-04. The seven names are the building session's.)*

### An expected failure beside another one (TASKS item 282)

*The HCI Architect's words, which the Founder session accepted under item 440 on 2026-12-07. Lane B built them the same day, after TASKS item 269 (`marked_by` and `expected_here` in `framekernel/src/alpha_page.rs`).*

Before, one switch decided both the mark "(expected here)" on the rows and ", as expected here." in the result, and anything else that was wrong turned it off. Take a slow Mac: "speculation controls" fails, as it always does on QEMU's software processor, and "wait timing" is not measured. The first page had said "One X is expected in this row", but the last page said nothing of it and asked for a report.

- **The rule.** A failed check keeps "(expected here)", on its row and in the result, whenever this machine expects it. Another failure, or a check not measured, no longer takes the mark away. Four things still take every mark away, as in case (c): the package's whole machine was not there, a part did not work, a check did not run, or a fact was never collected. Every result in which anything else is wrong still ends "Please report it.", but for one: keys kept coming while the keyboard was checked (TASKS item 429, below).
- **The result.** Only a part in brackets is added after the count. Every other word stays as it is. With 85 checks:

| What failed | The result |
|---|---|
| Nothing | `all 85 checks passed.` (as today) |
| Nothing, and 1 check not measured | `84 of 85 checks passed. 1 not measured. Please report it.` (as today) |
| Only expected checks | `84 of 85 checks passed. 1 FAILED, as expected here.` (as today). Under KVM: `83 of 85 checks passed. 2 FAILED, as expected here.` |
| Only expected checks, and 1 not measured | `83 of 85 checks passed. 1 FAILED (expected here), 1 not measured. Please report it.` Under KVM: `82 of 85 checks passed. 2 FAILED (expected here), 1 not measured. Please report it.` |
| One expected check and one not | `83 of 85 checks passed. 2 FAILED (1 of them expected here). Please report it.` |
| The same, and 1 not measured | `82 of 85 checks passed. 2 FAILED (1 of them expected here), 1 not measured. Please report it.` |
| Only checks that are not expected | `84 of 85 checks passed. 1 FAILED. Please report it.` (as today) |
| The same, and 1 not measured | `83 of 85 checks passed. 1 FAILED, 1 not measured. Please report it.` (as today) |

- **The rows under it.** A failed check that this machine expects has "(expected here)" after its name, and its machine's text (QEMU's software processor's, or KVM's), even when the result asks for a report. The row about the record follows the result. One that asks for a report keeps `It calls this result "degraded". START-HERE.txt says how to report it.`
- **Why brackets.** They repeat the mark of the rows just below, so the eye matches the two. "Please report it" then means the result as a whole. A sentence of its own, such as "The failure was expected here.", would stand just before "Please report it." and make "it" read as the expected failure. **(A)** That a person reads the brackets so, and still reports.
- **Why "here",** and not "on this computer": the failure is expected of the virtual machine, not of the person's computer. "On this computer" would tell a Mac's owner that their own Mac lacks the guards.
- **No new result ends with `expected here.`** The start files and `is_good` take a result that ends with `as expected here.` as one that needs no report. `was expected here.` ends with the same letters.
- **The four new results are longer than their row:** up to 103 columns with `  RESULT: ` before them. So each goes on in the next row, and the page must still fit in its 24 rows.
- **Not changed:** "did not run", and the words for a failed picture or a part that was not tested, stand without "expected", as above. So does AMD's family 1AH or 19H with no hypervisor: nothing is expected there, and the result asks for a report, since the project wants to hear of a start on a real computer.
- **Where "expected here" may stand** (owner item 500): only as "(expected here)" or "(N of them expected here)", in the result or on a failure's row, and only in a result that ends "Please report it." or, since TASKS item 429, "Please start it again." The calming-words test (`nobody_who_is_asked_to_report_hears_that_nothing_is_wrong`) takes out those two forms there and nowhere else, so the word anywhere else on a page that asks for a report still fails it.

### A network that is not QEMU's own, and pages that fit their 24 rows (TASKS items 288, 269 and 282)

*The HCI Architect's words, which the Founder session accepted under item 440 on 2026-12-07, the legend's change included. Lane B built the pages' part with TASKS item 282 the same day, on lane A's tally (TASKS item 288's "not checked"), held the first page to its 24 rows with the new sentence and legend, and counted every variant of the last page again. What finds such a network and records the check as not checked is TASKS item 288's, in the same batch.*

TASKS item 288 holds the network card's check to QEMU's own network. On any other network the kernel stops after the first DHCP offer, sends nothing more, and does not count the check as passed. Two things follow for the pages: each must say so, and each is already full.

**The first page.** It has 24 rows, after TASKS item 269 gave back the empty row above "The full record is in...". So the network's sentence takes the place of "How long it takes depends on your computer.", and its paragraph keeps three rows:

```
  It will start, check itself, show the result and stop. Nothing you type or
  click does anything yet. Its network check runs only on QEMU's own network.
  Before the result, a test program draws a picture for about 8 seconds.
```

- **The sentence that goes was the weakest one on the page.** The dots show how far the start has come, and START-HERE.txt gives the times. The row about the picture stays word for word.
- **"QEMU's own network"** is the same phrase on both pages and in the kernel's line. START-HERE.txt says it as "no network but the one QEMU makes for it".
- **The legend under "Running":** `  A ? means not measured or not checked: see the result.` A check that was not checked has the same mark as one not measured, since the page has no row for a new mark's legend.

**A check not checked.** It has its own words, and not "not measured", whose text ("The computer had too much else to do...") is untrue of a network that is not QEMU's. It is counted as TASKS item 278 counts "not measured": never as passed, never as failed, and named.

- **The result:** `84 of 85 checks passed. 1 not checked. Please report it.` It comes after "not measured" and before "did not run": `... 1 FAILED, 1 not measured, 1 not checked. Please report it.`
- **The row Network:** `Not checked. Not QEMU's own network, so it sent nothing more.` "Nothing more" is true: the DISCOVER went out before the check, and nothing after it.
- **The failure list:** `  NOT CHECKED: network card`, one row with no text under it, because the row Network above says why.
- **No "(expected here)" beside it.** A network that is not QEMU's means that the package's whole machine was not there, which takes every mark away, as in case (c). The result asks for a report in any case.
- **No note on the first page either.** Once a check has ended not checked, "One X is expected in this row." goes from every row when the ? appears. The last page will call nothing expected, so the first page does not promise it. The X stays, and the ? and its legend send the person to the result.

**When the last page would pass 24 rows,** it gives way as TASKS item 269's section below says (owner item 497). The likeliest page that does not fit, on QEMU's software processor, has "speculation controls" expected and "wait timing" not measured. With TASKS item 282's result in two rows it has 26 rows, after step 1 it has 25, and after step 2 it has 23. So the person still reads why "speculation controls" was expected. The row NOT CHECKED never gives way: it is one row, and it names what the result counts.

**(A)** That a person who meets a full page misses nothing they need: what gave way is in the terminal or the record. **(A)** That "not checked" and "not measured" read as two different things that both ask for a report. **(A)** That a person who sees the note go as the ? appears waits for the result, and does not take the X for a new fault.

### Keys that kept coming while the keyboard was checked (TASKS item 429)

*The HCI Architect's words, version 4, which the Founder session accepted under owner items 440 and 615 on 2026-12-23. Lane B built them. No usability test has been run with them.*

The keyboard's check lends the keyboard to programs of its own, one after another, and some of them must hear no key. A person sits in front of the window and may press one. A key excuses only what a key can cause (ADR-0013 Amendment 7): the part of the check in which it came is then tried again, with 3 new tries for the whole check. If keys came in the last try too, the check is not checked, like the network card's on another network, but with another request: to start again, and not to report.

**While the check waits for the keys to be let go,** 10 seconds at most before each new try, page 1 is on the screen, because lending the screen had cleared it. For the first 3 seconds it says nothing new, since after a single key the wait is over in about a second. After that it has one row more, right under the six rows of dots. That is its 25th row, and it goes when the wait ends:

```
  Please let go of all keys for a moment. The start goes on by itself.
```

**The result.** "Please start it again." is the keyboard's alone, and no other result ends so. With 85 checks:

| What else happened | The result |
|---|---|
| Nothing | `84 of 85 checks passed. 1 not checked. Please start it again.` |
| Only checks failed that this machine expects | `83 of 85 checks passed. 1 FAILED (expected here), 1 not checked. Please start it again.` Under KVM: `82 of 85 checks passed. 2 FAILED (expected here), 1 not checked. Please start it again.` |
| Anything that asks for a report | As for the network card: `… 1 FAILED, 1 not checked. Please report it.` |

- **One rule for all of it:** if the keyboard's check is the only thing that keeps the result from being a good one, the marks "(expected here)" stay, and the last sentence is "Please start it again." In every other case it does what the network card's check does.
- **The last page** has the reason beside the check's name, since no row above says why, and what to do under it:

```
  NOT CHECKED: keyboard (keys kept coming)
    If you pressed keys, that is no fault. Please start it again, and
    press no key until the picture comes.
```

- **"If",** because the kernel cannot know who sent the keys. A keyboard can send some by itself, and that would be a fault.
- **With "Please report it." the first of these rows stands alone,** so no page asks for both.
- **The row on the record** is the one of a good result: `It calls this result "degraded", because not every check passed.` The other one names the way to report.
- **Page 1** has a `?` for the check, and its notes go, as for the network card's.

**The record.** For each new try, and at the end if none was quiet:

```
intuence-kernel: keyboard: keys came during this check, so it is tried again (1 of 3)
intuence-kernel: keyboard: not checked, because keys came in the last try too
```

Under the result's own lines, one line for each check that was not checked, the network card's too, and one for the person, which comes only with "Please start it again.":

```
intuence-kernel: alpha: not checked: keyboard (keys kept coming)
intuence-kernel: alpha: not checked: network card (not QEMU's own network)
intuence-kernel: alpha: if a key was pressed, that is no fault: please start it again, and press no key until the picture comes
```

No line names a key.

**The start files, with a window,** after the rows on failures and on checks not measured. The two rows under it come only where the result ends "Please start it again.". The network card's row has nothing under it:

```
  Not checked: keyboard (keys kept coming)
    If you pressed keys, that is no fault. Please start it again, and
    press no key until the picture comes.
```

**The start files, without a window.** They alone know that there is none, and nobody can have pressed a key there. So they say "Please report it." in place of "Please start it again." at the end of the result, and these rows under every such line, also where the result asks for a report anyway:

```
  Not checked: keyboard (keys kept coming)
    This start has no window, so nobody can have pressed a key.
    That is a fault. Please keep intuence-log.txt and report it.
    START-HERE.txt says how.
```

**The status** is 1 with a window and without one.

**(A)** That a black window makes people press keys, and that page 1 and its extra row stop them. **(A)** That 3 seconds are not too long to wait for that row. **(A)** That somebody who leaned on the keyboard, or left something on it, understands "keys kept coming". **(A)** That people tell the two endings apart, "Please report it." and "Please start it again."

### What a start was doing, too little memory, and a screen above 1280 by 800 (TASKS item 264)

*Lane A's words, which the Founder session accepted under item 440 on 2026-12-11 with two changes: the start files' third sentence, and the need rounded up to a whole MiB. Lane A built them the same day (`begins` and the memory lines in `framekernel/src/bootproof.rs`, the record's rows in `framekernel/src/alpha_page.rs`, and `start.sh` and `start.cmd`).*

QA's first report (`QA_REPORT_ALPHA_1.md`) found that a check writes its lines when it ends, so a start that stops inside one names the check before it; that a start with 64 or 96 MiB names the checks that failed and not that the memory was too little (E5); and that on a screen above 1280 by 800 the result asks for a report without saying why (D9).

- **As each check begins,** the record has one line, and the page none: `intuence-kernel: begins: NVMe`. Where one run decides several checks, one line names them all, joined by "; ": `intuence-kernel: begins: preemption; scheduler fairness`. A start that stops inside a check names it last. The line is written before the check's clock starts, so no figure changes.
- **Too little memory.** As the checks begin, where the memory free then is below what they need:

  `intuence-kernel: memory: too little for the checks: 79 MiB free as they begin, and they need 104 MiB`

  Where the start then stops, or a check fails that is not expected here, the record's last line says it again, after the refusal or the record's other lines. The software processor's expected X alone never brings it:

  `intuence-kernel: too little memory: 79 MiB free as the checks began, and they need 104 MiB`

  The need is measured, not derived: the free memory of the least machine with which every check passed, compared to the KiB, so that machine is never called short. It is printed rounded up to a whole MiB, and the figure free rounded down, so a shortfall never reads as enough.
- **The terminal,** for a start that ended so, in place of the rows for a start that ended early, as for a refused timer (TASKS item 269; since TASKS item 424 in the HCI Architect's words, which the Founder session accepted under item 440 on 2026-12-23):

```
It ended before Intuence Operating System had finished. Its record,
intuence-log.txt, says it had too little memory: 79 MiB free as its checks
began, where they need 104 MiB.
```

  A system that stops before it knows what it had for its checks can only say what it could use at most. Both start files know that line too, `intuence-kernel: too little memory: 50 MiB at most, and the checks need 104 MiB`. The system writes it since the second part of TASKS item 424, where it stops before it has measured its memory and could never have enough of it:

```
It ended before Intuence Operating System had finished. Its record,
intuence-log.txt, says it had too little memory: it could use 50 MiB at most,
where its checks need 104 MiB.
```

  Where the line has neither form, or a figure of more than 4 digits, the sentence ends after "too little memory." and has no figures. What to do comes under it. Where the start file gave the 512 MiB that it came with, that is a fault to report:

```
The start file gave it 512 MiB, which should be enough. Please keep
intuence-log.txt and report it, with your QEMU's version, 9.2.0.
START-HERE.txt says how.
```

  Where the start file's `-m` was changed, the two rows of the next section's rule for a changed start file come in their place. The package refuses a start file whose hash in `MANIFEST.txt` has changed, so a tester meets them only by changing both.
- **The last page,** where such a start reaches it and a check failed that is not expected here: one row under the parts' rows, and the result asks for a report as before.

```
  Memory     Too little: 79 MiB free as the checks began, and they need 104 MiB.
```

- **A screen above 1280 by 800** (QA's D9). There the kernel's lines are the screen, a limit this page publishes. The result now calls the software processor's failed "speculation controls" expected, as the pages do: `86 of 87 checks passed. 1 FAILED, as expected here.` The record has each failed check's row of the last page, with its text, one line each, written by the function that writes the page's rows: `intuence-kernel: alpha: FAILED: speculation controls (expected here). QEMU's software processor has none of the guards …`. On that screen this is the reason, as the last lines. The start files print the result and the parts, as before, and not these rows.
- **(A)** That a tester who changed the start file's memory and reads "too little memory" starts the package again as it came, and does not report it.

### A start without a window that stops before its result (TASKS item 338)

*Lane C's words, which the Founder session accepted under item 440 on 2026-12-12 with six conditions:*
- *the loader's row asks for a report if the start ends so again;*
- *QEMU's version in a row is always the person's own;*
- *TASKS item 22's refusal of a processor maps to the processor's rows;*
- *a fault's row is the fault's words, then its place, on one row, cut to 76 characters with "...";*
- *the 2-minute rule is measured first on the slowest host;*
- *the HCI Architect reads this section.*

*The HCI Architect asked for nine changes the same day. The Founder session accepted them, with two rulings of its own:*
- *the fault's words come before its place;*
- *the first memory map's refusals and an invalid boot info join the stop lines.*

*It then accepted lane C's row for those lines, and the HCI Architect's three points on it: QEMU's version in it, the window after an invalid boot info, and TASKS item 264's row where the memory was changed.*

*Lane C built them in `start.sh` and `start.cmd`. `start.cmd` has never been run on Windows: its tests read its text.*

QA's sixth report found two faults:
- A start without a window never ended by itself when the system stopped before its result: a kernel that refused its processor (E3), or had too little memory (E5).
- Ctrl+C then said only "Stopped.".

In a window, closing it gave the right rows. The record's last line had the reason in both cases.

- **Why it did not end.** The system never turns the machine off. Where it stops early, it writes why in the record and halts, and QEMU goes on running. Where the loader refuses before the system starts, it writes why and two closing lines, and holds the machine (TASKS item 373). QEMU goes on running there too.
- **How the start file knows now.** It looks in the record, once a second, for a line after which neither the system nor its loader goes on. Three seconds after one comes, it ends QEMU, prints the rows below, and ends with status 1. The lines are these. Each is also a failure of every boot test, but for the loader's closing lines, which it writes in place of starting the system (TASKS item 428). So no start that passes has one:

| What happened | The line |
|---|---|
| A check the system cannot go on without failed, its memory or its timer among them | `intuence-kernel: boot refused: ` |
| The processor lacks what the system needs (E3) | `: CPU baseline failed` |
| The processor, refused by the loader before the system starts (TASKS item 22) | `; the kernel is not started`, the end of the loader's line, which names what is missing after `missing:` as the system's does |
| The system cannot keep itself from user pages: the processor lacks SMEP or SMAP, or a test of that protection failed (TASKS item 374) | `intuence-kernel: supervisor protection from user pages is not in force`. Where the processor lacks one, the line before it is `intuence-kernel: SMEP false, SMAP true: supervisor isolation from user pages incomplete`, with each `true` or `false` |
| A fault in the system's own code | `intuence-kernel: panic: `, and an exception's `intuence-kernel: rsp `. A halt with no place to name, said whole as its row (TASKS item 378): `intuence-kernel: the kernel did not start on the boot flow` |
| The memory map, or the start-up information, that the loader handed it could not be used | `intuence-kernel: the memory map needs more page tables than can be counted`, `intuence-kernel: no usable region can hold the `, `intuence-kernel: frame allocator: TooManyReserved`, `intuence-kernel: frame allocator: BitmapTooSmall`, `intuence-kernel: invalid boot info: `, and the kernel's image whose relocations the loader did not apply, `intuence-kernel: invalid image: ` (TASKS item 378) |
| The loader refused the kernel that it was given | `intuence-boot: kernel rejected` |
| The loader refused for any reason (TASKS item 428) | A part of the line that it writes under the reason: `for the reason above. Nothing more will happen here.`, or `for the reason above. The firmware` where it gives the machine back |
| A fault in the loader's own code | `intuence-boot: panic: ` |

- **Nothing new for 2 minutes.** A record that has not grown for 2 minutes is of a start that is stuck, by START-HERE.txt's own rule: "no new dot has come for 2 minutes". Without a window nobody can see the dots, so the start file ends it.
  - It is one figure, which START-HERE.txt and both start files take from one place.
  - A stop with none of the lines above ends this way, with those rows.
  - A start that is stuck but still writes lines does not end by itself, and Ctrl+C still ends it.
- **The figures.** `cargo xtask package-test` measures the longest time a normal start's record stays the same, sampled once a second, and prints it.
  - **On this Mac,** an Apple M1 Max with QEMU 11.1.3's software processor, it was 7 seconds, against the 2 minutes.
  - **CI's macOS arm64 package job** is the slowest host, and its figure is read from the pull request's own run. It must be 30 seconds or less, by the Founder session's condition.
  - No one has measured it on every computer the package is for, and a slower one may be ended early.
- **A window is never ended by the start file.** In a window, the system shows its record when it stops, and the person reads why there. Where its loader refuses, its reason and its two closing lines stay on the screen until the window is closed (TASKS item 373). After an invalid boot info, the system stops before it can draw, so the window shows no page and only the record says why. So it does after TASKS item 378's two halts, an image whose relocations were not applied and a kernel off its boot flow: both come before the system has a screen. Either way the person closes the window, and the rows below then come in the terminal, as they do without a window.
- **The status** (TASKS item 428, the Founder session's rule) is 0 only where there is a whole result that asks for no report and no new start. It is 130 exactly where the start file says "Stopped." and there is no result: after Ctrl+C or Ctrl+\, when its terminal closes or another program ends it, and for any answer but Enter alone at the full screen's question. It is 1 for everything else: any other result, a window that closed before one, and every stop. Where Windows itself ends start.cmd, after Y at its own question, the status is Windows' choice.
  - The start files know the two good results, `all N checks passed.`, whole, and one that ends with `as expected here.` They know no bad one, so a result that a later version brings gives 1 from its first day.
  - The result is the first one before the checks' last line. What comes after that line can be a program's in the machine.
- **Ctrl+C,** in start.sh, in a window, in a full screen and without a window: the result, if the start had one, with the status that it has without Ctrl+C, or else "Stopped." and the rows below, with status 130. The start file ends QEMU too, and a second Ctrl+C does not take the rows away. Ctrl+\ does the same (TASKS item 424). On Windows, without a window, `cmd.exe` may first ask a question of its own, "Terminate batch job (Y/N)?" in English. After Y, start.cmd prints no row of its own. After N, it prints "Stopped." and "It had not finished. Its record, intuence-log.txt, says how far it came.", and its status is 130. Two CI jobs on Windows Server 2025 showed this without a window, and nothing of a start still ran 5 seconds after it ended (TASKS item 400).

**The terminal.** Where the record has the timer's or the memory's line, their rows come, and not these. After Ctrl+C, "Stopped." comes first. The names, the words of a fault and QEMU's version are the record's and the person's own.

**Where the start file's `-m` was changed,** and there is no result, the rows that say what happened stay, and everything after them goes. In its place come these two, for every ending on this page (TASKS item 424, in the HCI Architect's words). So nobody is asked to report a package that was changed, and there is one thing to do and not two. Ctrl+C without a window, where the record gives no reason, keeps its own two rows, which ask for nothing. After an error of QEMU's, which can refuse a changed memory, they come after the row on its version (TASKS item 443). They say MiB also where the file has the number in GiB. The two rows:

```
It was started with 256 MiB. The start file gives it 512 MiB: start it again
from the start file, unchanged.
```

They don't come where the start file can't read the amount, such as `1T`. There the usual rows stay, and they can ask for a report. Only after too little memory does no row come in their place.

The processor (E3), with the same rows whether the system or its loader refused it. For one without NX the start files name `NX` themselves, since the loader's line, `intuence-boot: the processor has no NX bit`, has no names after `missing:` (TASKS item 428). Under KVM:

```
It ended before Intuence Operating System had finished. Its record,
intuence-log.txt, says the processor it was given lacks what
Intuence Operating System needs: AVX2 FMA.
That is your computer's own processor, through KVM. Start it again as before,
with --software after start.sh. If that ends so too, please keep
intuence-log.txt and report it. START-HERE.txt says how.
```

and with QEMU's software processor, in place of the last three rows:

```
It was given QEMU's software processor, which should have all that
Intuence Operating System needs. Please keep intuence-log.txt and report it,
with your QEMU's version, 9.2.0. START-HERE.txt says how.
```

Where the system cannot keep itself from user pages (TASKS item 374), the rows are ones above or below, with no new words. Where the line before its stop names SMEP or SMAP as `false`, they are the processor's, naming what it lacks: "…needs: SMAP.". Where the processor has both and a test of the protection failed, they are those of another check it cannot go on without, naming "user isolation".

Another check it cannot go on without:

```
It ended before Intuence Operating System had finished. Its record,
intuence-log.txt, says what failed that it cannot go on without:
kernel heap.
So it stopped. Please keep intuence-log.txt and report it.
START-HERE.txt says how.
```

A fault in its own code. The row from the record has the fault's words first and then its place, as "panic: <words> (at <file:line:col>)". Rust writes the words on the line after the place, and only that one line is joined, unless it is the system's or the loader's own. Without words, the row is the fault's own line: "panic: panicked at <file:line:col>". The row is cut to 76 characters with "...". For an exception, the row is the line that names it.

```
It ended before Intuence Operating System had finished: it stopped on an error
in its own code. Its record, intuence-log.txt, says:
  panic: index out of bounds: the len is 3 but the index is 7 (at framekern...
Please keep intuence-log.txt and report it. START-HERE.txt says how.
```

```
  exception 14 (#PF page fault) at rip 0x77, error code 0x2
```

The memory map, or the start-up information, could not be used. Where the record also has the system's line on too little memory, that line's rows come, and not these (TASKS item 424):

```
It ended before Intuence Operating System had finished: it could not use
what its loader handed it. Its record, intuence-log.txt, says:
  no usable region can hold the 1234-page frame bitmap and table pool
Please keep intuence-log.txt and report it, with your QEMU's version, 9.2.0.
START-HERE.txt says how.
```

The loader found no kernel that it can use (TASKS item 428, in the HCI Architect's words). It refused the one it was given, or its file is missing or not whole: `intuence-boot: kernel rejected`, `intuence-boot: no Framekernel image at ` or `intuence-boot: the kernel file cannot be used: `. The rows quote nothing, since there is one thing to do:

```
It ended before Intuence Operating System had started: its loader found no
kernel that it can use. Unpack the ZIP file again.
If it ends so again, please report it. START-HERE.txt says how.
```

A fault in the loader's own code: as for the system's, with "It ended before Intuence Operating System had started: its loader stopped on an error in its own code."

The loader could not get memory (TASKS item 424, in the HCI Architect's words). The start file knows it by the loader's own line, which begins with `intuence-boot: cannot allocate `, or with `intuence-boot: cannot read ` and then has `EFI_OUT_OF_RESOURCES` in it. That word alone is not enough: another line of the loader's can hold it, and the start goes on after that one. The loader's closing line under it ends a start without a window, as it does under every refusal (TASKS item 428):

```
It ended before Intuence Operating System had started: its loader could not
get the memory it needs. Its record, intuence-log.txt, says:
  cannot allocate 1738 pages for the kernel
The start file gave it 512 MiB, which should be enough. Please keep
intuence-log.txt and report it, with your QEMU's version, 9.2.0.
START-HERE.txt says how.
```

Every other refusal of the loader's has one set of rows, which quote its last own line without its first word (TASKS item 428, in the HCI Architect's words). The start files know it by the closing line alone, once they have looked for everything above. So a refusal that a later loader brings has rows from its first day:

````
It ended before Intuence Operating System had started: its loader could not go
on. Its record, intuence-log.txt, says:
  cannot place the kernel: NotWritable(4096)
Please keep intuence-log.txt and report it, with your QEMU's version, 9.2.0.
START-HERE.txt says how.
````

The test `every_refusal_of_the_loader_has_rows` in `developer-tools/xtask/src/package.rs` counts the refusals in the loader's source and sorts them by the start files' own marks: the processor 2, memory 7, the kernel's file 3, and all others 23.

Under the reason for a refusal before the system starts, on the screen and in the record, the loader writes two closing lines, and then nothing more (TASKS item 373, in the HCI Architect's words). The first ends a start without a window, 3 seconds after it comes (TASKS item 428). They do not begin with the loader's first word, so its last own line is the refusal's reason:

```
This start has stopped, for the reason above. Nothing more will happen here.
Close this window, or leave full screen. The start file then says what to do.
```

Where the loader cannot stay, because the firmware's watchdog could not be turned off or the reason could not be written, it writes one line in their place, also without its first word, and gives the machine back to the firmware, as before TASKS item 373. This line ends a start without a window too, since nothing in that machine starts the system any more (TASKS item 428):

```
This start has stopped, for the reason above. The firmware's own lines follow.
```

Nothing new for 2 minutes, without a window only. Where the record has a line of the system's or its loader's own, the last of them is said whole, with its first word, two spaces in and cut to 76 characters with "...", so that a stop without rows of its own does not end bare (TASKS item 374, in the HCI Architect's words). `start.sh` says it as printable ASCII:

```
It ended before Intuence Operating System had finished: nothing new came in its
record, intuence-log.txt, for 2 minutes, so the start file ended it.
The last line it wrote there was:
  intuence-kernel: begins: memory objects
Please keep intuence-log.txt, which says how far it came, and try again:
each start is a new one.
If it happens again, please report it. START-HERE.txt says how.
```

Where the record has text, but no such line, nothing of ours ever ran (TASKS item 424, in the HCI Architect's words). The rows quote nothing, since the firmware's lines are not ours, and they name no memory, since the firmware's lines are the same for any reason:

```
It ended before Intuence Operating System had started: QEMU's firmware never
started it. Nothing new came for 2 minutes, so the start file ended it.
Please try again: each start is a new one.
If it happens again, please keep intuence-log.txt and report it, with your
QEMU's version, 9.2.0. START-HERE.txt says how.
```

Where the record is empty, nobody can say what the firmware did:

```
It ended before Intuence Operating System had finished: it wrote no record in
2 minutes, so the start file ended it.
Please try again: each start is a new one.
If it happens again, please report it, with your QEMU's version, 9.2.0.
START-HERE.txt says how.
```

Ctrl+C without a window, where the record gives no reason. Before there was a record, the second row is "It had not finished, and had written no record yet." (TASKS item 428):

```
Stopped.
It had not finished. Its record, intuence-log.txt, says how far it came.
```

A window that closed before the result came, where the record gives no reason (TASKS item 428, in the HCI Architect's words). Somebody who closed it to leave did nothing wrong, so the second row says that first. The status is 1, since there is no result:

````
There is no result, because the window closed before it came.
If you closed it to leave, nothing is wrong.
Did it close by itself, had no new dot come for 2 minutes, or had its page
given way to small technical lines? Then please keep intuence-log.txt, which
says how far it came, and try again: each start is a new one.
If that happens again, please report it. START-HERE.txt says how.
````

Before there was a record, these take the place of the last four:

````
It had written no record yet. If it closed by itself, or had shown nothing
for 2 minutes, please start it again: each start is a new one.
If that happens again, please report it. START-HERE.txt says how.
````

Ctrl+C, or Ctrl+\, in a window or a full screen, where the record gives no reason, with status 130:

````
Stopped.
There is no result, because you left before it came.
If you only wanted to leave, nothing is wrong.
Had no new dot come for 2 minutes, or had its page given way to small
technical lines? Then please keep intuence-log.txt, which says how far it
came, and try again: each start is a new one.
If that happens again, please report it. START-HERE.txt says how.
````

Before there was a record, these take the place of the last four:

````
It had written no record yet. If it had shown nothing for 2 minutes,
please start it again: each start is a new one.
If that happens again, please report it. START-HERE.txt says how.
````

"Nothing is wrong" never stands where the record says why the system stopped. That reason's rows come there, in a window too.

The system stopped after its checks had finished: the record has their last line, and one of the lines above after which the system does not go on (TASKS item 428, in the HCI Architect's words). The result is not said, so nobody takes it for the outcome. The stop's own line is not quoted, since the person may have typed just before, and people copy these rows into public reports. The status is 1:

````
Intuence Operating System finished its checks, and then it stopped by itself.
That is a fault, even if every check passed.
What it said last is at the end of its record, intuence-log.txt.
Please keep that file and report it. START-HERE.txt says how.
````

QEMU did not quit when the start file asked it to (TASKS items 399 and 443). The start file waits 15 seconds for it, and then ends that one QEMU itself, and never another program. `start.cmd` does so without a window, by the number QEMU wrote in `run\qemu.pid`, and says the row on the error output. `start.sh` does so in every start that somebody stops, and in one without a window that it ends itself, once `ps` shows that the number is this folder's QEMU. This row comes before the rows above for how the start ended (the HCI Architect's words):

```
QEMU did not quit when asked, so after 15 seconds the start file made it quit.
```

Where `start.cmd` could not end it, it says so in this row, and the start waits for Ctrl+C, which then gives "Stopped." and the rows above:

```
QEMU did not quit, and the start file could not make it quit. Press Ctrl+C.
```

macOS and Linux only: QEMU has not been seen to end 10 seconds after that either, or `ps` does not show that the number is this folder's QEMU, and then the start file ended nothing (TASKS item 443, in the HCI Architect's words). These rows come in place of the one on making it quit. The start then ends as above, and `run/machine` keeps the number for the next start:

````
QEMU may still be running: the start file could not make sure that it ended.
If you see its window, close it. If it stays, or you see none, nothing is
urgent: QEMU ends at the latest when you restart your computer.
It ran as process 4711. Another program can have that number by now, so
do not end that process unless you know what it is.
````

macOS and Linux only: an earlier start file was killed, and its QEMU still runs (TASKS item 424, in the HCI Architect's words). `start.sh` keeps that QEMU's number in `run/machine` from before QEMU runs until it has ended. The next start looks there first, starts no second QEMU beside it, and ends no process itself. Where `ps` shows that the number is this folder's QEMU:

```
An earlier start still runs, from this folder or from a copy of it: QEMU, as
process 4711.
If you see its window, close it. If you see none, type this line here,
and press Enter. It ends that QEMU and nothing else:
  kill 4711
Then start this again.

Intuence Operating System was not started.
```

Where `ps` says nothing about that process, the rows never tell a person to end it:

```
An earlier start may still run, from this folder or from a copy of it, as
process 4711.
The start file cannot see what that is: it may be another program of yours.
If an earlier start's window is still open, close it, and start this again.
If you see none, do not end that process unless you know what it is.
You can unpack the ZIP file into a new folder and start it there.

Intuence Operating System was not started.
```

Where the number is another program's by now, the start goes on. A copy of the folder gives its QEMU the same words, so where a copy's QEMU has the number by now, nobody can tell it from this folder's, and the rows speak of both (TASKS item 443).

`start.cmd` says every value of the record's in printable ASCII, each other character made a "?", as `start.sh` says the quiet ending's line (TASKS item 385). On a console of code page 65001, a character of two bytes is one "?", where `start.sh` gives two.

**Where QEMU stops with an error** (TASKS item 390). Both start files say what QEMU said, and the version that was tested:

````
QEMU stopped with an error. It said:
qemu-system-x86_64: (QEMU's own words)

Intuence Operating System was tested with QEMU 11.2.0. Yours is 11.2.10.
````

Where QEMU wrote nothing, as one does that something else ended, one row takes the place of the first two. Nothing asks for a report there (TASKS item 443, in the HCI Architect's words):

````
QEMU stopped with an error, and did not say why.
````

`start.cmd` says QEMU's words only where the record has no line of the system's or its loader's. Where it has one, a program in the machine may have caused some of QEMU's words, and `start.cmd` cannot take out of them what a terminal would act on. So these rows take the place of the first row and QEMU's words:

````
QEMU stopped with an error. What it said is in run\qemu-said.txt.
If you did not end it yourself, please copy that file and intuence-log.txt to
another folder before you start again, since the next start replaces them.
Then report it, with both files. START-HERE.txt says how.
````

`start.sh` says QEMU's words in both cases, since its filter has been over them: each byte that is no printable ASCII is a "?" (SF-47), and the person's home folder is "~". Every line that it quotes from the record goes through the same filter.

Every file that a start file hands to QEMU comes from the package's folder, a copy of its firmware's code too, since QEMU's words name the files that it is given. QEMU can still name its own program or its own files, and those can lie in a folder with the person's name. So START-HERE.txt says what to look for before a report.

**The last start's record could not be renamed** (TASKS item 454, in the HCI Architect's words). The start ends before QEMU, so it can't take that record for its own. The system's own error stands above these rows, and the status is 1:

````
The last start's record, intuence-log.txt, could not be renamed to
intuence-log-before.txt. Is one of them locked, or open in another program?
Please unlock or close it, and start this again. If that does not help,
unpack the ZIP file into a new folder and start it there.

Intuence Operating System was not started.
````

**How wide a row is** (TASKS item 391). No row of a start file's own has more than 79 characters, with the longest value that it can have, so a window of 80 columns breaks none of them. Where this page quotes a sentence inside a paragraph, the start files may print it on two rows. A value without a limit, such as a path or the names of failed checks, has a row of its own or ends one. The test `every_row_of_the_start_files_fits_a_window_of_80_columns` in `developer-tools/xtask/src/package.rs` finds the rows of both files, as the package fills them, by itself.

**The first two rows of a start without a window:** "It is running without a window, and ends when it has finished or has stopped." and "To leave before, press Ctrl+C." On Windows two rows follow them (TASKS item 400): "Windows may then ask you to confirm, for example "Terminate batch job (Y/N)?"." and "It may ask more than once. Each time, type the letter for Yes and press Enter." **(A)** That a person sees that these rows speak of the question in front of them, also where Windows asks it in another language. No person has tried it.

**START-HERE.txt:**
- in the row for `--headless`: "without a window. It ends by itself, with its result or with why it stopped.";
- in "If something goes wrong": "Close the window, or leave the full screen as in 3. Without a window, it ends by itself after 2 minutes with nothing new in its record. Then start again: the next start is a new try.";
- **at most 80 characters wide as testers read it** (QA's seventh report, at the Founder session's word under item 440). The name, which alpha it is (or that it is none) and the version have the title's line to themselves, and "A development snapshot" is the next line, with ", not for publication" at its end in every build that is not an alpha (TASKS item 403). The rule under them is as long as the longer of the two. The paragraph on QEMU's version is wrapped again, with no word changed.

All three are written on top of PR 396's change to that file.

- **(A)** That a person who reads the processor's rows under KVM tries `--software` before reporting it.
- **(A)** That a fault's one row is enough for a report, since the record has the rest.
- **(A)** That a person whose start was ended after 2 minutes tries again before reporting it.
- **(A)** That "and nothing else" takes the fear out of typing `kill`.
- **(A)** That a person who reads "locked" knows where their system unlocks a file. Whoever does not has the new folder.

### A QEMU with no template for the firmware's variables (TASKS item 389)

QEMU 11.2 has the firmware's code for x86-64, and no template for its variables, though its list of firmware still names one (`docs/research/2026-12-19-qemu-11-2-firmware.md`). The start files refused such a QEMU, with "QEMU is here, but not its UEFI firmware". Homebrew gives 11.2 to anyone who installs QEMU now.

- **Where QEMU has a template,** nothing changes.
- **Where it has none,** the start file copies the package's one store, `firmware-variables/528k.fd` (the HCI Architect's name), into `run/`, for each start, if the code file is 3,653,632 bytes. The store is QEMU 11.1.3's own empty template, EDK2's data, which the package carries under its licence (choice 2b): the firmware does not start from an erased store.
  - The terminal says nothing of it: the start is like any other.
  - `run/firmware-variables-from.txt` names what was copied, for a report: `QEMU's own template, ` and its file's name, or the store's name in the package. It is a name and never a path, since a path can hold the person's own name (the coordinating session's condition).
- **A code file of any other length** is refused, with one refusal for every such length. The words are the HCI Architect's for choice 2b (`t389-2b-size-refusal-2.md`), accepted by the Founder session on 2026-12-19. Here they are with QEMU 11.2.0 and a code file of the 2 MB layout's 1,966,080 bytes, a size nobody has seen a QEMU ship:

```
QEMU's UEFI firmware for x86-64 is here, but not the file for its settings.
This folder has one of its own, but only for firmware of 3653632 bytes,
and yours is 1966080 bytes. Please get QEMU the way START-HERE.txt says.
If yours came that way, please report it, with your QEMU's version, 11.2.0.
START-HERE.txt says how.

Intuence Operating System was not started.
```

  No usability test has been run with these words.

- **On Windows,** the refusal for a missing firmware said the folder "does not have both edk2-x86_64-code.fd and edk2-i386-vars.fd". It now names the code file alone, since only that is needed. That is a change of words for the HCI Architect to read.

## What the kernel fills in. Every other word is fixed

| On the page | From |
|---|---|
| `Intuence Operating System` | One constant, written once and used everywhere on both pages. Not `intuence_version::PRODUCT`: the files still carry the earlier names, and the name's last word is the owner's |
| `Alpha 1` | `intuence_version::STAGE`, which reads the version: `0.1.0-alpha.1` in these blocks. An alpha's first row ends with `A development snapshot`, and its version is not on the page (TASKS item 403) |
| `  Intuence Operating System, not an alpha                  0.1.0-alpha.1.dev` | The first row of both pages in every build that is not an alpha, such as those after Alpha 1. It ends with the build's own version, in the column where an alpha's row ends |
| `84` and the counts | `Proof::ALL.len()`, and the tally: passed, failed and, if any, `, 6 did not run`. They add up to the total |
| "expected", and the notes on page 1 | `alpha_page::known`: who runs the processor, what each processor recorded of the speculation controls, and what the filter's check saw (TASKS item 253, the sixth part). Never the name of the machine, and never a person's word |
| Dots and X | Each `Tally::record`. Row 1 starts at `Backtrace`, 2 at `ApicTimer`, 3 at `Iommu`, 4 at `Preemption`, 5 at `Pcie`, 6 at `Vfs` |
| Each failure | One row, with what is withheld in brackets, as the log has it: `FAILED: NVMe (no storage)`. From `Proof::name` and `Consequence::Withdraw`, in boot order, `speculation controls` last. Only that one and `remapped I/O APIC` have a text, for each case its own. Both are left out when more than two checks failed |
| More than six failures | The sixth row is `And 4 more FAILED. The end of the full record names them all.` |

| Line | What it says, and when |
|---|---|
| Programs | `Worked.` with its text: `RustProgram` passed. If it fails, the boot is refused |
| Isolation, Messages | `Worked.` with its text: the proofs "the isolation example" and "the messages example" passed, each for its own line (item 256). Failed: `FAILED. It did not show what it should. The system went on.` |
| Disk | `Worked.` with its text: `Nvme` passed, and `storage::on_pattern_disk` and `storage::writable` both say yes. If only `Nvme` passed: `Read only. It is not a prepared test disk, so nothing was written.`, or, with no `storage::geometry`, `Not tested. No disk of a kind it knows was found.` |
| Network | `Worked.` with its text: item 255's new result says so, and the launcher gives the card QEMU's own network alone. With no card, which is not a failure: `Not tested. No network card of a kind it knows was found.` So that result needs three answers, not two |
| Picture | `Worked.` with its text: item 240's check read the picture back from the screen. Ended from the keyboard, and nothing else wrong: `Ended early from the keyboard. That is no fault.` No picture in the build: no line |
| Any of them | It did not run: `Not run, because an earlier check failed.` Disk, Network or Picture failed: `FAILED. Intuence Operating System went on without it.` |

**When it cannot go on:** a panic, a refused boot and an unrecoverable exception clear the page and show today's lines, with nothing added, and at today's size only if that puts no report at risk. Before page 1, the loader asks the firmware to clear the screen once, and then shows its lines, except a panic's words, in rows of at most 79 columns, broken at spaces (TASKS item 386). The record keeps each line whole. Where the loader cannot write to the screen and the record apart, the screen shows its lines as before (ADR-0002, its section on TASKS item 386).

**English only.** The font has no other letters. Telugu and Hindi need fonts we may ship and a text engine that joins and places their letters (`CLAUDE.md` §51), and neither exists. Their letters drawn one to a cell would be wrong.

## As built (TASKS item 255, 2026-12-03, and item 253's sixth part, 2026-12-04)

By the AI sessions that built the pages. The words are the ones above: the kernel's own tests compare them with the five blocks of this document, kept word for word in `framekernel/src/alpha_page/` (`cargo xtask limits-gate` holds those files to this document), and one more sentence was the coordinating session's. What the page says or does that this document left open, or that is now otherwise:

- **The checks are 84:** the counts come from the table, as above.
- **Which screens:** at least 640 by 400 pixels and at most 1280 by 800, since the hidden log has a place in memory for every pixel of it. Any other shows today's screen. QEMU's own size, which every boot test has, is 1280 by 800.
- **No cursor bar.** Row 25 is empty, but while the keyboard's check waits for a key to be let go (TASKS item 429).
- **When a row appears:** all six names and the notes stand there before the first mark. A mark comes when its check ends.
- **The kernel's own lines are never seen,** not even for a moment: from its first line the log is drawn into memory. The loader's lines stay on the screen until the kernel draws page 1 over them.
- **A check that draws on the screen** (question 2): the console's checks draw into the hidden log. After a program had the display, the page is drawn whole again with the next check that ends.
- **The last page comes after the picture,** and waits for the screen if a processor is late in giving it back.
- **The last page's result is in the record too,** in the same sentence from the same function, on a line of its own before the record's last one: `intuence-kernel: alpha: RESULT: 83 of 84 checks passed. 1 FAILED, as expected here.` The start files print it in the terminal at the end, with the names of the checks that failed under it, and judge nothing themselves. So a person whose window is closed, or who started without one, reads the same as on the page. The verdict in the record comes before the picture, and cannot say that the picture failed.
- **The parts that did not work are in the record too,** on a line of their own under the result's, only if there is one: `intuence-kernel: alpha: did not work, or was not tested: disk, second processor`. First come the rows Disk, Network and Picture that do not begin with "Worked", as `disk`, `network` and `picture`. A picture that was ended from the keyboard is not one of them, though its row begins otherwise. After them come those without a row: `device protection`, `second processor`, `device interrupts`, `disk interrupts`, `firmware tables`, `random value from the loader` and `full record`. The start files print it under the failed checks: `Did not work, or was not tested: disk, second processor`.
- **A late timer in the terminal.** `Your computer was probably busy or slow, so some checks took longer. That is no fault.` stands under the two results that say that nothing is wrong, and under no other: `all 84 checks passed.`, whole, and one that ends with `as expected here.` A result that asks for a report has nothing beside it that calms, and neither has one that is cut or mixed with another line.
- **A check not measured** *(TASKS item 278, 2026-12-06, under owner item 478's amendment A: the building session's words, which the Founder session accepted the same day)*. Three checks can be one: "wait timing", "CPU accounting" (TASKS item 103) and "scheduler weights" (TASKS item 394). "Wait timing" and "scheduler weights" can be one only where a hypervisor runs the processor and the start showed earlier that its computer was slow. Its mark on the first page is `?`, and the row under the legend says what it means: `A ? means not measured: see the result.` (since TASKS item 288, `A ? means not measured or not checked: see the result.`, above). The Founder session chose that row: the legend's own row has no room for it within 80 columns, so it stays word for word. The result counts it apart and asks for a report: `RESULT: 83 of 85 checks passed. 1 FAILED, 1 not measured. Please report it.` A result longer than its row goes on in the next one. Under it, with the failures, stands `NOT MEASURED: wait timing`. When no more than two checks failed or were not measured, two rows follow it: `The computer had too much else to do at the time to measure this check.` and `It is not counted as passed. A start on an idle computer may measure it.` The record has `intuence-kernel: alpha: not measured: wait timing` under its result, and the start files print the same row and its two rows under theirs. Nothing calming stands beside it, so the word "busy" is not used.
- **The row on a Mac's full screen** is on both pages, because a Mac hides the window's buttons there and "close this window" cannot be done as it stands. It speaks only of a Mac, where Command and Tab are right. (A): that a person finds it in time, and that the two keys work when a person presses them; only a program has pressed them (CI).
- **Picture, not tested:** "Not tested. It has no screen that this picture can be drawn on."
- **Picture, ended early** (TASKS item 427): the record says `intuence-kernel: alpha: the picture: taken back`. The start files print nothing about it.
- **When it cannot go on:** the whole log takes the page's place, at today's size, once the reason is on the serial port. One case leaves page 1: a report that fails in its turn on a processor that has no number yet.
- **What the log says of drawing** (the times and sections of the console's checks) is of memory in this version, and not of a screen.
- **The limits** are in one file, `framekernel/src/alpha_limits.txt`, each with the rows of the requirements matrix it rests on and their states. `cargo xtask limits-gate`, part of `check`, fails when one of those states changes, until a person or a session has read the sentence again.

## Seen on the screen (2026-12-04)

The session that wrote these pages looked at three pictures of them as built, from QEMU at 1280 by 800: page 1 with four rows of progress, the test program's picture, and page 2. Both pages say what is written above, in the places it gives them.

**One change, on row 18.** The Founder session saw an X under "Processors" and nothing that said why. On the development Mac, by item 255's timings, about 20 seconds of checks and then the picture come before the result. So the row now sends the reader there. It is as wide as the old one, and no row moves. It is true on every machine: the result names each failed check or, past six rows, says where they all are. It promises no reason, since only one check has a text. If the start cannot go on, the log takes the page's place, as before.

**What may still confuse a first-time tester, worst first (A).** None of it holds up the package:

1. **The window may be taller than the screen.** It needs 800 rows of pixels and its frame, and a common laptop has 768. The progress and "To leave" are at the bottom. Try it on such a screen (QA's D7), or have QEMU fit its window.
2. **Is a FAILED normal here?** *(Answered in the next version: the pages themselves say it, above.)* It depends on the processor that the start file chose, which the terminal shows. For the tester's page: "On a Mac and on Windows, a normal start shows one X, in the row Processors, and ends with 1 FAILED: speculation controls. On Linux, look at the line "Processor:" in the terminal. With KVM, a normal start shows one X in the row Disk and network, for remapped I/O APIC. It can show a second one in the row Processors, for speculation controls. Without KVM it is as on a Mac. Please report any other X." *(Changed on 2026-12-04. It said that Linux can show one or none, before the package had been started there. In CI run 47278680600, under KVM, 83 of 84 checks passed with QEMU 11.1.3 on an Intel processor, and 82 of 84 with Ubuntu's 8.2.2 on an AMD one. So the run does not show whether QEMU or the processor makes the difference for speculation controls.)*
3. **The picture can pass for the desktop,** and then it is gone. For the tester's page: "A sunset over water fills the window for about 8 seconds. It is a test picture, and nothing in it can be clicked."
4. **Nobody can see how much is left.** "Programs" takes most of the time and is one long row of dots. The tester's page gives QA's two times (question 5). In a later version, the row could also show how many checks are still to come.
5. **"Isolation Worked" reads as one phrase,** because a single space separates them. *(It has one more column in the next version.)*

## The words that the owner's start asked for (owner item 472, 2026-12-04)

**Why:** on 2026-12-04 the owner started the package twice. Both starts were as they should be, 83 of 84, and the owner asked whether we know that a check fails under "Processors". So an X that must come looked like a fault. A click in the window also took the mouse pointer, and nothing in the window said how to get it back. That is one person's start and no usability test.

### What went, and why

| What | Why |
|---|---|
| Page 1: "the code" became "it", and a limit may be 76 columns wide, not 75 | "by line." stood alone on a row. It freed a row |
| Page 1: the limit on real data is first, with NEVER in capitals. The last page has the capitals too | It looked like any other line. It stays one sentence in `alpha_limits.txt`, so `START-HERE.txt` gets the same |
| Last page: the result is alone between two empty rows, and the programs, disk and network come before the failure | "1 FAILED" drew the eye before anything that worked |
| Last page: the network's address and pings, and that it talked only to the virtual machine program | One row, not two. What a person may worry about stays: it did not reach the internet. The record has the rest |
| Last page: "Intuence Operating System went on." | "has started, checked itself and finished" says it, above |
| Last page: the row about "degraded" moved down, to the record that uses the word | Near the top it was one more bad word without a reason. Now it has one |
| Last page: one more space before every "Worked" | "Isolation Worked" read as one phrase |

### The mark stays an X

I looked for another mark for "not offered by this processor", and recommend none. The check did fail, and the last page, the record and the count all say FAILED. A softer mark would need a third sign in the row that explains the marks, and would make a missing protection look like a small thing. Whether a failure was expected is a separate fact, and words say it better than a sign.

### The pointer's row, which went

The accepted words had a row on both pages, `Mouse pointer gone? Press Control+Option+G (Mac) or Ctrl+Alt+G (PC).`, to go if the package's machine never takes the pointer. The Founder session ruled when that is shown: the pointer is free and visible on all three systems. It went on 2026-12-04, and nothing else changed.

**What was seen,** in QEMU's own windows on GitHub's runners, with the firmware alone in them (runs 47323334485, 47325823565 and 47327712674). On each, the same clicks and movements came from a program:

| System and window | The machine as it was | With the tablet that the package's machine has now |
|---|---|---|
| macOS 26, QEMU 11.1.3's own window | The second click took the pointer: it was hidden and stayed where it was. Control, Option and G gave it back | It left the window freely. It was hidden inside, and `show-cursor=on`, which the start file now gives, showed it there too |
| Ubuntu, QEMU 8.2.2, GTK's window | The first click took it and hid it. Ctrl, Alt and G gave it back | Free and visible |
| Windows Server, QEMU 11.1.0, GTK's window | The same | Free and visible |
| Ubuntu, QEMU 8.2.2, SDL's window, which a start file takes where QEMU has no GTK | The first click took it and hid it. Ctrl, Alt and G gave it back in one run, and not in the one before | Free. Hidden inside, and visible with `show-cursor=on`, which the start files give SDL too |

- **On a Mac the window's title still speaks of releasing the pointer** while it is inside, and so does SDL's, which a start file takes where QEMU has no GTK. So the start file says in its own window that the pointer can leave, whatever the title says, and names the keys for a QEMU that takes it all the same.
- **Larger, and back.** GTK's window changes by a quarter with each Ctrl, Alt and plus or minus. On a Mac, Zoom To Fit and then the green button fill the screen, the pointer stays free and visible, and a second press of the green button leaves the full screen. In that run (47327712674) a program pressed it through macOS's accessibility interface, as a screen reader does, with the pointer in the middle of the screen. No mouse was on it, and nobody looked whether it could be seen. So it does not say that the buttons come back for a mouse. Two later runs tried that, and they did not (item 473, below). The window is small then (640 by 432 on that runner's screen), and a drag at its corner sizes it. SDL's window did not change with those keys. Ctrl, Alt and F filled the screen with it, in one run at the first press and in the other only after the second, and no run showed it come back. So the start files name no way for SDL. *(Since item 473 a Mac's start file names another start in place of the View menu, below.)*
- **No person's hand was in it.** That is the owner's step on the new file, and QA's D8.

### A start that fills a Mac's screen (item 473)

In the owner's full screen the page stayed small in the middle, with the file before and with this one. So a Mac has a start of its own for it, `sh start.sh --full-screen`, and no text names the View menu any more. The window stays the default.

- **Before it fills the screen,** in the terminal, which it then hides. These are the last lines there while it waits for Enter, with no timer. Only an empty line is Enter:

  - `In full screen, a Mac hides the window's buttons.`
  - `To leave, press Command+Tab to come back to this window, and then Control+C.`
  - `Press Enter, and it fills your screen. To stop now, press Control+C.`

- **Stopped before Enter:** `Stopped. Intuence Operating System was not started.` Every refusal ends in the same words. start.sh says this row wherever it is stopped before its machine runs, with status 130 (TASKS item 428).
- **Control+C once the screen is filled:** the result, as after closing the window. If the system had not finished: `Stopped.`, and under it the rows for somebody who left before the result came (TASKS item 428). `Stopped.` and `Stopped. Intuence Operating System was not started.` must stay different, because only the second one says that nothing was started.
- **The normal start on a Mac,** in place of the View menu's line: `To see it fill your screen, close that window and start it again, with --full-screen after start.sh.`, `It keeps its shape, so a wider screen, such as 16:9, shows black bands at the sides.` (TASKS item 387, in the HCI Architect's words) and `Please do not click its green button: it does not make the page larger, and it hides the window's buttons.` Whoever presses the green button no longer sees the terminal, and has to know it before. The line is a request alone and names no way back, since nobody has shown one from there (the Founder session, 2026-12-05). The HCI Architect would give one as soon as it has been seen to work: Command and Tab back to the terminal, and then Control and C.
- **Where no screen can be filled,** one sentence each, which says what to do:
  - with `--headless`: `Please leave one out: --full-screen fills the screen, and --headless has no window.`
  - in another window than the Mac's: `Please start this without --full-screen, which has been tried only in QEMU's own window on a Mac.`
  - without a terminal: `Please start this in Terminal: --full-screen waits until you press Enter there.`
  - on Windows: `Please start this without --full-screen, which has been tried only on a Mac.`
- **`START-HERE.txt`** says the same in its point 3 and in its list of options.

**One way to leave, and not two.** The texts first had a second one: the mouse at the very top of the screen until the buttons come back, and then the red one. On GitHub's Mac a program's mouse brought Terminal's buttons back in that way, and not QEMU's, so it was taken out on 2026-12-05. Command and Tab, and then Control and C, worked there twice, by a program's keys. Both runs are in TASKS item 253's seventh part. No text sends a person to the red button now, and a test holds that.

The words are the HCI Architect's, and nobody has tested them with people. Nobody has pressed Command and Tab there by hand in a test. That is a person's step, as the pointer is.

### The system's pages in a filled screen (TASKS item 269)

Both pages said only "close this window", where a Mac hides the window's buttons (QA's fourth report, point 2). The kernel cannot know whether QEMU's window fills the screen: the start files give QEMU nothing that says so, and the machine is the same in both starts. So one row stands below the line for a window on both pages, and speaks only of the case that it names:

`  In a Mac's full screen: press Command+Tab, then Control+C in the terminal.`

- **In a window,** and on Linux and Windows, it names a case that is not there. "Mac's" keeps it off GTK's full screen, where Command+Tab would be wrong.
- **The keys are written as the terminal writes them** before Enter, so a person sees them a second time. The words are the HCI Architect's (2026-12-05).
- **Rows:** the first page has 24, as it had with TASKS item 278's row under the legend: the empty row above the record's line went, so the description, the record and both ways out stand together (layout (A), which the coordinating session ruled on the HCI Architect's reading, 2026-12-07). A last page would have 25 in 7,128 of the 1,639,440 variants that the tests draw, among them the likeliest one on QEMU's software processor: "speculation controls" failed and "wait timing" not measured. Those give way, as below, and the tests hold every page to 24.
- **Not shown:** Command+Tab pressed by a person. The row says nothing of a normal start after the green button, and no text or record claims it as a way back from there.

**What gives way on a full last page** (owner item 497, which the Founder session ruled under item 440 on the HCI Architect's reading, 2026-12-07; `GiveWay` in `framekernel/src/alpha_page.rs`). The words are the HCI Architect's. These give way, first to last, and only as far as the page needs:

1. The empty row between the failure list and "The full record is in...". Without it, that row reads a little as part of the list, so it goes only where a row is needed.
2. The two rows under NOT MEASURED. The terminal prints them anyway.
3. The text under a failure marked "(expected here)". The mark, which stays, says what the text would.
4. The text under a failure that is not expected.
5. The names, which fold into "And N more FAILED".

These never give way: the result, the six rows of what worked, the marks, the row NOT CHECKED with what to do under it, the row about the record, the row that says how to report, the rows on leaving, and "NEVER use this version for real data."

- **A page that fits stays exactly as it is.** A test draws each variant as it would be with nothing given way and as the kernel draws it, and finds the two the same wherever the first fits.
- **With TASKS item 269 alone, step 1 was enough** for every one of the 1,639,440 variants that the tests then drew: 7,128 had 25 rows and lost only the empty row above the record's line.
- **Counted again with TASKS items 282 and 288** (2026-12-07): 3,247,992 variants, those of before and each again with the network card's check not checked where it passed. 3,221,713 fit as they are, 21,501 give way at step 1, 4,770 at step 2 and 8 at step 3. None reaches step 4 or 5, which only tests that give a page fewer rows reach.
- **Step 2** is reached by a result in two rows beside a failure and a check not measured, as on the likeliest page above. The person still reads the failure's text; the terminal has the rows under NOT MEASURED.
- **Step 3's eight** are one page: KVM whose processors offer every control, or a wrong mix of them, with the filter's check failed as expected beside "speculation controls" not expected. Its result takes two rows: `2 FAILED (1 of them expected here). Please report it.` The filter's two rows of text give way, and its mark stays. The text under "speculation controls", which is to be reported, stays.
- **After keys kept coming** (TASKS item 429), step 3 is reached beside each failure that the machine expects: on QEMU's software processor 26 rows become 22, and under KVM with both failures 28 become 23. The marks and what to do stay.

### What lane B had to know or measure, and the answers

1. **Is the first processor's record there before row 3 begins?** Yes: the boot processor records what it offers while it loads its tables, before the first check ends. Only the very first drawing, with no mark on it, can come before that.
2. **Does `irq::prove_remapped` say that only KVM's two steps failed?** It does now, to these pages alone: every other step held, the interrupts came through both times that they had to be stopped, no fault was recorded, and they came back (`Filter::of`). Its verdict and its lines in the log stay as they were.
3. **The long page had 24 rows,** and has 23 without the pointer's. It has 24 again since TASKS item 269, with the row for a Mac's full screen.

**(A)** That people read a note beside the row they look at; that "expected" calms them and hides nothing; that they read "+" between keys as "together", and "PC" as Linux and Windows.

## Questions and needs, with what I recommend

1. **Answered.** The Founder session read what the pages claim in public and accepted it on 2026-12-03, under item 440, for building and for our own testing: who wrote the system, the test key (until item 268 is decided), the failed check shown and explained, and the name. It changed page 1's first sentence. Publishing stays the owner's word.
2. **Lane B:** some checks draw on the screen (the console's own, and item 239's). Draw the current page again, whole, after each.
3. **Answered on 2026-12-04:** the machine has a tablet, and the pointer is never taken (above). **Lane B:** a click in QEMU's window can capture the mouse; its help gives Ctrl+Alt+G to free it. I recommend a launcher that never captures it; otherwise both pages need a row.
4. **Lane B:** the log's name is yours, if the launcher and both pages use the same one.
5. **QA (258) and the tester's page (257):** how long a start takes, and after how long without a new dot it is stuck. The screen says neither.

## Why

- **Show what is happening, and how much is done once a wait passes 10 seconds:** Nielsen, [heuristic 1](https://www.nngroup.com/articles/ten-usability-heuristics/) (1994, reviewed 2024) and [response times](https://www.nngroup.com/articles/response-times-3-important-limits/) (1993, updated 2014). The dots count checks, not time.
- **No meaning by colour alone, no text that times out, strong contrast:** [WCAG 2.2](https://www.w3.org/TR/WCAG22/) (2024-12-12), criteria 1.4.1, 2.2.1 and 1.4.3. The console's text has 14.1 to 1, and 4.5 is the least. WCAG is for the web: it guides this, and no conformance is claimed.
- **(A)** That newcomers read page 1, follow the dots, know "pings" and "SHA-256", are not alarmed by one or two `FAILED` in a normal start, and take the picture for what page 1 said it is.

All read on 2026-12-03. No other system's screens were looked at.
