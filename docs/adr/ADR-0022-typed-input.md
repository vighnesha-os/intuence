# ADR-0022: Typed input from the keyboard

| | |
|---|---|
| Status | **Accepted**, 2026-12-07, decided by the Founder session under item 440 (decision sheet items 501 to 509: questions 1 to 9, as recommended). Question 10, how the USB-IF Usage Tables' notice is read, was the owner's as item 510, and the owner answered it the same day: yes ("Yes, use them"). Proposed the same day, and revised before acceptance: for the coordinating session's reading of the interface and the kernel's side (its points P1 to P11), for the Chief Security Architect's ruling on the threats, "approved, with conditions KB1 to KB13" (`csa-ruling-adr-0022-2026-12-07.md` in the Founder session's notes, its records at `a5de080d`), and for three changes from its reading of `48dbafee`: one keyboard object per loan, every escaped process marked for good, and the take-back by process ID. Written by one AI session (the HCI Architect, holding `CLAUDE.md` §1's roles 14 and 61 for it), from the coordinating session's brief, under the Founder session's ruling on TASKS item 260 (R260-4 and R260-8). Confirmed by the Chief Security Architect at `be4ec5a4` (its records at `56efb44b`). No person has reviewed it. Amendment 1, 2026-12-10: where the loan's record may be dropped (decision item 525, decided by the Founder session under item 440). |
| Decides | How a program in ring 3 receives keys: the keyboard object, its read and its wait; who may hold that right, and what happens to keys when it is taken back; what a key event carries; the secure attention key until the compositor exists; the first keyboard |
| Leaves | Text, layouts other than US, input methods and the text engine (§51; the text ADR, R260-5); focus between windows, which is the compositor's (M8, ADR-0011 T3); the trusted path (§52); pointing devices; USB HID keyboards (M10); virtio-input; a physical machine's keyboard |
| Requires | `CLAUDE.md` §1 (roles 14, 20, 61 and 65; "Deny by default"), §10, §16, §31, §32, §42, §48, §52, §56, §58, §61, §72; ADR-0005 (handles, rights, signals P9, the clock C13, the start record) and its Amendments 7 (F2) and 12; ADR-0007 I8; ADR-0011 N1 and N14; ADR-0012; ADR-0013 (the boot proof); ADR-0018 V3; ADR-0021 G1, G2 and G4; `THREAT_MODEL_SYSTEM.md` (AC1, AC3, AC5; EX14 and EX17 in the security records at `a5de080d`); `THREAT_MODEL_SYSCALLS.md` (K15, S7 to S11, S13) |
| Performance cost | Unmeasured, owed. The model is in "Cost": one interrupt and one port read for each byte the keyboard sends, a table look-up, a write to a bounded queue, and a wake-up of the holder. Nothing changes on the switch, tick or system-call paths except one new call. Its budget is row **B27** in `PERFORMANCE_BUDGETS.md` and its ledger row is **CL73**, numbered by the coordinating session. Both rows are there, as owed |
| Code | None changed. K1 to K3 below are TASKS item 289, which starts on a kernel lane free after TASKS item 288 and weekly usage below 80%; the owner's word on item 510 came on 2026-12-07 |
| Evidence | At `main` `2643bb5a`: `framekernel/src/i8042.rs` (the controller's start); `framekernel/src/ps2.rs` (the scan code decoder and its US layout); `framekernel/src/display.rs` (the display's loan, its close and its way back); `sdk/interfaces/system.kernel.iface` (statuses, rights, signals, object types, start roles, `wait_one`, `object_wait_async`, `clock_read`); `framekernel/src/irq.rs` and `intuence_frame::iommu::route_ioapic_pin` (the I/O APIC's route); `intuence_frame::cpu` (the table of vectors); `intuence_frame::monotonic` (the clock); `intuence_sync` (its rule for a lock shared with an interrupt handler, its `WaitQueue`, and `ports.rs`'s rules on delivering); `framekernel/src/event.rs`, `ipc.rs` and `process.rs` (where signals are delivered today) and `virtionet.rs` (an interrupt handler that wakes a kernel thread); `developer-tools/xtask/src/listed_names.rs` (the names gate); `developer-tools/alpha-package/src/launcher.rs` and `developer-tools/xtask/src/second_monitor.rs` (QEMU's monitor). USB-IF, *HID Usage Tables for USB*, version 1.7, issued 26 January 2026, §10 "Keyboard/Keypad Page (0x07)", read on 2026-12-07 from usb.org (below) |

## Context

The kernel starts the PS/2 controller and checks that it answers (`i8042.rs`). A pure decoder turns scan code set 1 into keys and, through a US layout, into characters (`ps2.rs`, tested on the host). The keyboard's interrupt is not connected, so no key reaches the kernel while it runs, and no program can receive one. "After the alpha" makes typed input its first task: a program receives keys, and a boot test has QEMU type a fixed sequence that the program must receive exactly (`docs/AFTER_THE_ALPHA.md`, task 1).

Three facts found while writing this:

- **The controller's translation is turned off, but the decoder reads set 1.** `i8042.rs` clears the bit that makes the controller translate the keyboard's codes into set 1 ("for now"), and `ps2.rs` decodes set 1. With translation off, a keyboard in its default state sends another set. Nothing shows this today, since no key is read. I5 settles it.
- **The Pause key is not decoded, and its bytes would be misread.** The Pause key sends a longer sequence that begins with `E1`. `ps2.rs` drops only the `E1`, so the bytes after it would be read as other keys, presses and releases of keys nobody touched. I5 settles it.
- **The Usage Tables' text and table differ on the modifiers' numbers.** §10's opening paragraph gives the modifier keys as "0x224" to "0x231". Its table gives them as E0 to E7 (224 to 231 in decimal). This ADR follows the table.

**The source.** The Usage Tables are a free USB-IF document with no click-through. Their notice (PDF page 5, read on 2026-12-07) grants a licence to reproduce them for internal use only, forbids republishing them, and grants a licence to use them as reasonably necessary to implement them. So the repository holds no copy and no table copied out of them: this ADR cites them by section and states their facts in its own words, and the code will hold the usage numbers it needs, which is implementing them (question 10 below). They were read in memory, and no copy of them or of any part of them is kept anywhere.

## Decisions

### I1. Keys reach a program only through `system.core`, from a kernel object, with a right given at the program's start

Typed input is a kernel interface, not a service domain (R260-3 (a)). The kernel owns the keyboard's controller, its interrupt and its decoder, as it owns the display (ADR-0021 G1). A program reads key events through a call in `system.core` (ADR-0011 N1) on a **keyboard handle**. There is no other door (§48). So typed input does not come before Diagnostics, the first service domain (ADR-0011 N14 step 4).

- **The handle names a new kind of kernel object, the keyboard, and each loan has its own.** The lender makes one keyboard object for each loan, as `lend_display` makes one display object for each loan (`display.rs`), and it is made and charged the way that one is. The object carries its loan's number. No call makes one. Signals belong to an object (ADR-0005 Amendment 7, F14), so one object shared by every loan would let a past holder's handle watch the next holder's keys: it would wake on each key typed to another program, which is exact keystroke timing for keys it has no right to.
- The handle is given at a program's start, in its start record, only to a program whose manifest declares the keyboard capability, by a launcher that holds it (deny by default, as ADR-0021 G2). A process without it is refused, and nothing it does can reach a key.
- **Until the compositor exists, the only granter is the boot proof,** as for the display (ADR-0021 G4). So a process is given at most one keyboard handle, at its start.
- **Only the display's present holder can be lent the keyboard, and the kernel and a gate hold that, not review (KB2).**
  - The keyboard's lender refuses any process that does not hold the display's open loan.
  - The names gate (`listed_names.rs`) holds the lender to the same files as `lend_display`, and no others (S7).
  - A launch whose keyboard entry names no loan is refused, as for the display (S13). No process can put its keyboard handle into a child's start record: lending is the kernel's alone.
- **The handle's rights are `read` and `wait`, and no other.** It can be neither duplicated nor sent (ADR-0005's rights; the display handle's precedent). So a holder cannot pass keys to another process, or keep reading after it has lost the loan through a copy.
- **A program waits on it as on any other object,** with `wait_one`, or through a port with `object_wait_async` (ADR-0005 P9; Amendment 7, F2), so it can wait on its keys and its other handles in one place. The object raises one signal, `readable`, which already exists. The present loan's object has it raised while the queue holds an event. At its loan's end the keyboard's thread raises it once, so that a waiter learns of the end, and nothing touches it after. So an ended loan's handle never wakes for a key typed to the next holder. There is no new blocking call.
- **One new call reads: `keyboard_read`,** defined once in `system.kernel`'s interface definition and generated as every `system.core` call is (§1 role 19; ADR-0011 N1). It takes up to *n* events out of the queue, oldest first, into a kernel buffer of at most 64 events (1 KiB), under the queue's lock. The buffer is the read's own stack frame, so nothing is allocated. That frame is on the calling thread's kernel stack, 16 KiB (`sched::THREAD_STACK`), with unmapped space below it, so an overflow faults and writes nothing past the stack. No measured bound covers a system call's stack depth yet (`measured_stack.rs`: nothing uses a measured depth), so K3's build records the read's depth. It copies them to the caller's buffer only after the lock is released, since the lock is held with interrupts off and a copy to a program's memory can fault (KB10; S11). It never blocks. Its answers:
  - `ok`, with 1 to *n* events.
  - `should_wait`: the loan is on, and nothing is queued.
  - `loan_ended`, a new status appended to the list: this handle's loan has ended. Nothing is read after that (I2).
  - `invalid_args`: *n* is 0 or more than 64.
  - `fault`: the buffer is refused under the rules every call has for user memory. If the copy faults after events were taken out, those events are lost, to that caller only.
  - `bad_handle`, `wrong_type` or `access_denied`: not a keyboard handle, or one without `read`.

  System-call numbers stay private to each release (§42).

### I2. One holder at a time, by the kernel, and the keyboard follows the display

- **The kernel lends the keyboard to one process at a time.** Only the handle of the present loan receives events. When a loan ends, every event still queued for it is dropped. The old handle stays until it is closed: its `readable` signal stays raised, and its read answers `loan_ended`. (Question 7 puts the other way, in which the old holder can still read what was queued for it, beside this one.)
- **Until the compositor exists, the keyboard is lent only to the process that holds the display** (ADR-0021 G1), and it is taken back whenever the display is. What a person types then goes to the program whose picture they see, and to no program in the background. When the compositor comes, focus is its decision (M8), and this rule becomes its rule.
- **The keys are taken back when the display's loan closes, not when the console has the screen (KB1).** The display's way back can take seconds, or strand, when a processor does not answer its shootdown or the holder keeps changing its own address space (`display.rs`; S8 and S10). So the keyboard's loan ends in the same section that closes the display's loan (`loan.close()` in `display.rs`'s `take_back`), before that way back begins. From then on the interrupt gives that loan nothing, whether the way back ends, waits or strands.
- **Each keyboard loan has a number of its own,** never used again in a boot, as the display's loans have (S9), and its object carries it. `keyboard_read` compares the handle's object's loan number with the present loan's, under the queue's lock, and never goes by the caller's process. So a handle left from an earlier loan stands for nothing.
- **The kernel's record of the present loan's object** (an object reference) is the keyboard thread's, kept apart from the queue, and dropped on that thread, or, when a loan begins before the thread's round after the last loan's end, by the lender once its locks are released (TASKS item 289, U1 (c); Amendment 1). The interrupt handler never takes or drops one. The queue and the handler know only the loan's number (I4, P11).
- **Taken back without the holder's help.** The kernel ends the loan when the holder exits, closes its handle, is ended or crashes, when the display is taken back, and at the secure attention key (I4). A hung holder does not keep the keyboard.

### I3. A key event names a key by its HID usage, never by a scan code

Each event names the key by its **usage page and usage ID** from the USB HID Usage Tables: page 0x07, the keyboard and keypad page (§10). A usage names a key's position, not the character on it: the Tables say that a keyboard for another language uses the same usage for the key in the same place, and the host maps it. So the layout belongs above the driver. A USB keyboard (M10) reports these same usages, and a virtio keyboard can be mapped to them, so neither changes the interface.

**The event, version 1:** 16 bytes, little-endian, aligned to 8, every field fixed:

| Offset | Field | Type | Meaning |
|---|---|---|---|
| 0 | `time` | `u64` | When the key's last byte arrived, in microseconds: the kernel's monotonic clock (the clock `clock_read` gives; ADR-0005 C13, ADR-0012), read in that byte's interrupt and divided by 1,000, rounding down. Two events can have the same time. A later event never has an earlier time |
| 8 | `page` | `u16` | The usage page: `0x07` in this version. Other values are reserved, for a later page such as consumer keys |
| 10 | `usage` | `u16` | The usage ID on that page. On page 0x07: `0x04` to `0xE7`. The kernel never sends `0x00` to `0x03`, which the Tables reserve or give to keyboard errors that are not keys |
| 12 | `kind` | `u8` | `1` pressed, `2` released, `3` repeated. Any other value is never sent |
| 13 | `modifiers` | `u8` | Which of the eight modifier keys (usages `0xE0` to `0xE7`) are down after this event, bit *n* for usage `0xE0 + n`, counting only those pressed during this loan (I6) |
| 14 | `flags` | `u8` | Bit 0: events were dropped since the last one read (I7). Bits 1 to 7 are zero |
| 15 | `reserved` | `u8` | Zero |

- **No boolean crosses the boundary as a Rust `bool`.** The flag is a bit in a `u8` whose other bits are checked to be zero, as §10 asks.
- **The kernel writes every byte of each event, `reserved` included (KB9).** The layout has no padding, so no byte of kernel memory reaches the holder.
- **Characters are not in the event.** The US layout (today `ps2::to_char`) moves out of the kernel into a library above it, with its host tests. The text ADR (R260-5) decides the rest.
- **Repeat is its own kind.** A program that does not want repeats ignores kind 3. Who makes the repeats is I5's business, not the interface's.

### I4. The secure attention key never reaches a program

The secure attention key (§52, decision item 116) is the chord **Control, Alt and Delete**: either Control (`0xE0` or `0xE4`), either Alt (`0xE2` or `0xE6`), and Delete (`0x4C`, "Delete Forward"). The keypad's Delete (`0x63`) is left out: it is the same key as the keypad's full stop, so the chord would then depend on Num Lock. It is hard to press by accident, and the people who will use this system already know it.

- **The kernel looks for it in the decoder's output, before any queue and before any drop decision,** so a full queue never hides it. When the Delete of the chord is pressed, that press, its repeats and its release go to no program. Control and Alt were already delivered, since nothing shows that a chord is coming until Delete. They are ordinary keys.
- **The filter keeps its own record** of which Control and Alt keys are down (KB5). It counts them from every key the decoder gives, whichever loan they were pressed under and when nothing is lent. It is the kernel's, apart from I6's record of the present loan, so a new loan cannot change it.
- **Only the interrupt puts keys in the queue, and nothing reaches the device (KB4).**
  - Only the interrupt handler writes the queue. The names gate holds the queue's write function to the handler's file.
  - In this version, no interface lets a program add a key, send the keyboard or the controller a command, or set the keyboard's lights. Synthetic input will be a capability of its own (§52), and the chord will be refused there too.
  - While nothing is lent, keys are decoded for the chord and then dropped. No kernel code reads them for any other purpose: no console input, no shell.
- **Until the compositor exists, the chord is a way out, not a trusted path (KB6).**
  - It ends the loans of the keyboard and the display (I2). That is the person's way out of a program that has the screen.
  - **The handler ends the keyboard's loan at once,** under the queue's lock, so nothing typed after the chord's Delete reaches the holder. Taking the display back can wait on other processors, and the console's line is a print, so neither runs in the handler: the keyboard's thread does both (I7).
  - **What the handler does at the chord is a change of state only (P11).** In one section under the queue's lock, it clears the keyboard's present loan number, empties the queue, and marks the escaped process by its process ID, which the kernel never uses twice in a boot (ADR-0005 C1). It takes and drops no reference. So the queue's own record of the holder is the loan's number and the holder's process ID, never an object reference, unlike the display's record of its holder (`display.rs`'s `Holder`). Any reference the keyboard's loan needs is held by the handle or by the keyboard thread's record, and is dropped on a thread.
  - **The mark closes the window before the thread runs.** Until the thread's `take_back`, the escaped process still holds the display's open loan, so KB2's check alone would let a lender lend it the keyboard again. Both lenders, the keyboard's and the display's, read the mark under the same lock, and refuse a marked process.
  - **Every process escaped in a boot stays refused, not only the last, and the mark fails closed.** The handler's mark is one place. The keyboard's thread moves it onto the process, as a flag that both lenders read.
    - While that place holds a mark that has not yet moved, both lenders refuse every lend, to anyone. The escaped process's display loan can close before the thread runs: it can close its own display handle (`display::closed`), or the kernel can take the display back after S14's bounded wait. Without this refusal, another process could then be lent the display and the keyboard, and a second chord would write over the first mark while the first process lives.
    - The thread clears the place only after it has set the process's flag.
    - If the process has already ended, the move sets nothing, which is safe: it can be lent nothing, and its ID is never used again in the boot (ADR-0005 C1).
  - **The thread takes the display back from the escaped process by its process ID,** as `display::ended` does, and not with `display::recall`, which takes it from whoever holds it at that moment.
  - **Ending twice does nothing.** The thread's `take_back` then closes the display's loan and ends the keyboard's loan in that section (KB1, I2). Ending a keyboard loan that has already ended changes nothing, so the handler's way and KB1's never conflict.
  - **The program it escapes from does not get them back (KB5).** No keyboard or display loan goes to that process again in that boot. The kernel refuses it by the mark the handler set (P11, above), so a boot proof or a launcher that lends again at once cannot undo the person's escape.
  - The console says the screen is its own only once the display's way back has ended. When the way back waits or strands, its line on serial says what `display.rs` already says then: the screen is not the console's, and the program may still be able to draw on it. The screen cannot vouch for itself then.
  - **With nothing lent,** the chord ends no loan: the console writes its line, and nothing else happens.
  - **Until the compositor's trusted path exists, no first-party program asks a person to type a password or any other secret** (§52, decision item 116). Before then, the chord has nothing to protect a secret with. No record, comment or page calls the chord a trusted path. EX14 stays accepted by name, while only a boot proof's program holds the display.
  - When the compositor comes, its trusted path answers the chord instead, and the filter stays in the kernel.
- **How a person sends the chord into QEMU's window is owed, before any page tells them to press it (KB7).** On Windows, the operating system keeps Control, Alt and Delete for itself, so no program receives it, and QEMU's window is a program like any other. When K3 is built, this ADR is amended to say how a person sends the chord on each host the alpha's launcher supports, and QA shows it on each (TASKS item 258). Where a host cannot send it, the page says that the way out is to close QEMU's window. The tester's pages do not change now.

### I5. The first keyboard: PS/2 on QEMU's q35 machine

- **The controller translates.** Its start sets the translation bit, so that set 1 arrives, which `ps2.rs` decodes, in place of clearing it. K3's boot test shows which set arrives, since it sends known keys.
- **The interrupt takes the route that exists.** The keyboard's interrupt (ISA IRQ 1, through any override the firmware's tables give) takes the same I/O APIC route as the kernel's other I/O APIC interrupts, which `irq.rs` proves with the timer's IRQ 0: once a VT-d unit remaps interrupts, a remappable entry through `iommu::route_ioapic_pin` (ADR-0007 I8), and before that, a compatibility-format entry. It takes no route of its own. Under AMD-Vi the I/O APIC's pins are not routed yet (`iommu::routes_ioapic_pins`), so there the keyboard's interrupt waits for that work; `boot-test`'s q35 machine has a VT-d unit.

  *Note (2026-12-10; TASKS item 296; owner item 533, Q6).* AMD-Vi now routes the I/O APIC's pins (ADR-0007 Amendment 3):
  - The keyboard's IRQ 1 goes through IRTE 69 of the I/O APIC's own interrupt table. 69 is its vector, 0x45, and the table belongs to the I/O APIC's DeviceID, taken from its IVRS special device entry.
  - Its redirection entry stays in compatibility format, with that index in its vector field.
  - `iommu::routes_ioapic_pins` is now true wherever interrupts are remapped, under either IOMMU.
  - `INTUENCE_QEMU_IOMMU=amd boot-test` therefore runs the typed boot and types the same keys as the VT-d boot.
  - The pin proof leaves IRQ 1 live. While its step 4 lends the I/O APIC's table to another DeviceID, the I/O APIC's own entry remaps through a copy of the table that keeps IRTE 69 (form (a) of item 533's F2).

  The sentence above, "Under AMD-Vi the I/O APIC's pins are not routed yet …", described the state before that task.

- **Its vector is fixed in the kernel's table of vectors,** `intuence_frame::cpu`, as a constant of its own beside `NET_VECTOR` (`0x45` is the next free value on every branch on 2026-12-07). It goes to the boot processor, which alone touches the controller's ports. The handler reads at most one byte for each interrupt, and only while the status register says a byte is waiting. A byte that the status register marks as coming from the controller's second port, the mouse's, is never decoded as a key (KB4).
- **The decoder maps to usages.** `ps2.rs` keeps its scan code tables and gains one table from its keys to page 0x07's usages. The extended (`E0`) forms are decoded as they are today. The Pause key's whole sequence becomes one key, Pause (`0x48`), from the published set-1 assignments that `ps2.rs` was written from. None of its bytes is read as another key. A byte or sequence it does not know becomes no event, and is counted. Its state stays bounded: the six-byte Pause sequence is the longest it holds (KB11).
- **Repeats come from the keyboard.** A PS/2 keyboard sends a key's code again while it is held. The kernel sends a code for a key that is already down as kind 3. A USB keyboard does not repeat, so at M10 the kernel makes repeats itself, with the same kind, and the interface does not change.

### I6. Keys held across a loan's end

The kernel keeps a record of the keys pressed during the present loan (256 bits: page 0x07's usages fit in one byte), cleared when a loan begins.

- **A new holder never sees a key it did not see pressed.** A release or a repeat of a key that was down when the loan began goes to nobody. The next press of that key starts a new pair.
- **The `modifiers` byte counts only modifiers pressed during this loan.** So a new holder does not learn that the person was holding Shift for the program before it.
- **The old holder gets nothing after its loan ends:** no release of a key it saw pressed. A program must treat the end of its loan as the release of every key, and the library above the kernel does this for it.

### I7. The queue is bounded, and nothing is lost in a way that leaves a key down

- **One queue, made at boot.** There is one keyboard and one holder at a time, so the kernel keeps one queue of **64 events** (1 KiB), of fixed size, made at boot, and empties it when a loan ends. The interrupt handler fills it and the holder's read takes events out of it, each under one lock (`intuence_sync`'s `SpinLock`) that is only ever held with interrupts off on that processor, as that crate requires of a lock an interrupt handler shares. The read copies to the program only after the lock is released (I1).
- **Nothing on the interrupt path allocates, sleeps or prints, so the handler raises no signal (P10).** No interrupt handler raises a signal today: each call that delivers one runs on a thread (`event.rs`, `ipc.rs`, `process.rs`). Delivering can drop a reference to a port, which can free memory (`ports.rs`'s own rules). So:
  - the handler writes the queue under its lock, then wakes one kernel thread, the keyboard's, made at boot, through a `WaitQueue`, as the network card's handler wakes its receive thread;
  - that thread reads the queue's state under the lock and sets the present loan's object's `readable` from it, then, holding no lock, wakes the waiters and calls `deliver`. At a loan's end it raises the ended object's `readable` once;
  - the read clears `readable` under the same lock when it empties the queue.

  So a raise cannot be lost against a clear. It costs one wake of the keyboard's thread for each burst of keys, within B27's hypothesis.
- **The drop rule is an invariant (KB8).** Let *D* be the number of keys whose press is in the queue or was read, and whose release is not yet queued. After every press or repeat is let in, the free places must be at least *D*, counting that press itself.
  - So a press needs *D* + 2 free places, or it is dropped.
  - A repeat needs *D* + 1 free places, and the queue less than half full, or it is dropped. So repeats give way first.
  - A release of a key counted in *D* always fits. A release of a press that was dropped is dropped too.
  - The invariant caps *D* at 63. No PS/2 keyboard holds that many keys down, but QEMU's `sendkey` could, and a press past the cap is dropped.
- **The holder is told.** The next event it reads has bit 0 of `flags` set. The kernel counts every dropped event, and counts them in its record, but never says which keys they were.
- **Nothing a person typed leaves the queue except to the holder (KB9).**
  - No key is ever written to a log. The kernel's record holds counts and nothing a person typed (§61). The boot proof's line names only the test keys that xtask sent.
  - The queue, the loan's record of keys down, the filter's state and the decoder's state neither derive nor implement `Debug` or `Display` in the kernel's build. No print, panic message, last report or kernel record names them or a decoded event.

## Alternatives

| Alternative | For | Against | Migration if chosen later |
|---|---|---|---|
| Input as a service: a keyboard service that reads the device and sends events to clients over IPC | The service model of §48, and a driver outside the kernel | It needs the service machinery first, so Diagnostics (S4-5) would be built before it (R260-3 (a)). The secure attention key must still be filtered below every program, so the kernel keeps part of the job anyway | The service becomes the only holder of this ADR's handle, and its clients receive the same events. The format does not change |
| PS/2 scan codes in the interface | Nothing to map | A USB keyboard (M10) would change the interface (R260-4) | Every program changes |
| Characters in the interface, with the layout in the kernel | Simple for the first program | Layouts, dead keys and input methods belong above the driver (§51), and a layout change would be a kernel change | The layout moves out, and every program changes |
| A queue mapped into the holder's memory, with no system call for each read | Cheaper when many keys come | More interface to fix now, for a rate of tens of keys a second | Possible later, with the same 16-byte event |
| A blocking read call of its own | One call in place of a wait and a read | A second way to wait, which cannot wait on other handles at the same time; ADR-0005's waits already cover it (I1) | A library wraps the wait and the read |
| Several holders at once, each with its own copy of the events | A program in the background could react to keys | Any program with the right could read what a person types into another, a keylogger by design (§58) | Not planned. The compositor's global shortcuts are a capability of their own (§52) |
| Another secure attention key: SysReq (usage `0x9A`), or a key no keyboard has by default | Not used by anything else | Few keyboards have SysReq on its own. A person cannot press a key their keyboard lacks | Only the chord's definition in the kernel's filter changes |

## Cost

Unmeasured, owed (ADR-0018 V3). The model: each byte from the keyboard costs one interrupt, one read of the status port and one of the data port, a look-up in two small tables, one write into the queue under its lock and one wake of the keyboard's thread, which then sets `readable` and, if the holder waits, wakes it: one wake of each for a burst of keys (P10). A key's press and release are two to six bytes. People type at most tens of keys a second, and a held key repeats at the keyboard's rate, so the load is a few hundred interrupts a second at most. The hypothesis for the budget, row B27: from the keyboard's interrupt to the holder's read returning the event, 100 µs at p99 on an idle machine, a hypothesis until it is measured. Under QEMU's software processor that figure judges nothing (ADR-0018 V9). Nothing here touches the scheduler's switch, the tick or the system-call entry. The ledger row is CL73.

## Threats

| Threat | Cover | Test |
|---|---|---|
| A program without the right reads keys | No handle without the manifest's capability and the launcher's grant, and the boot proof is the only granter (I1) | K3: a process without it is refused |
| Kernel code lends the keyboard to a process that does not hold the display, or a launch names a keyboard entry with no loan (KB2) | The lender refuses any process without the display's open loan. The names gate holds the lender to `lend_display`'s files. A launch whose entry names no loan is refused (S7, S13) | The names gate's own failing case; K3: a lend to a process without the display, and a launch with an entry naming no loan, are both refused; S13's control repeated for the new role |
| A holder that lost the keyboard, ended or crashed reads keys | Only the present loan receives. At a loan's end the queue is emptied, and the old handle reads only `loan_ended`. Each loan has a number of its own, and the read compares the handle's object's number with the present loan's (I2) | K2; K3: after the loan ends, a key sent reaches nobody |
| An ended loan's handle learns when keys are typed to the next holder, by waiting on it | One keyboard object per loan. An ended loan's `readable` is raised once at its end and never touched after (I1, I7) | K2 or K3: an ended loan's handle, waited on with `wait_one` and through a port while bursts are sent to the next holder, gets no wake and no packet after its end |
| Keys reach a holder while the display's way back waits or strands (KB1) | The keyboard's loan ends in the section that closes the display's loan, before the way back begins (I2) | K3: a key sent while the way back waits reaches nobody. If no boot can hold the way back open, the hand-over says so, and K2 shows it on the host |
| A handle passed or copied to another process | No `duplicate` or `transfer` right (I1) | K3: both are refused |
| A key held across a loan's end reaches the new holder, or tells it what the person held | The record of keys down is cleared at each loan, and modifiers are counted per loan (I6) | K2 on the host; K3 with a key held across a hand-over |
| The chord is missed after a hand-over or a full queue, or the program it escaped from is lent the keys or the screen again, also in the window before the keyboard's thread takes the display back (KB5, P11) | The filter's own record of Control and Alt, apart from the loan's, checked before any drop decision. The handler marks the escaped process by its ID in the same section that ends its loan, and both lenders read the mark under the same lock. While the mark has not yet moved onto the process, both lenders refuse every lend; the keyboard's thread clears it only after setting the process's flag, so every process escaped in a boot stays refused. The thread takes the display back by that process's ID. No loan again to that process in that boot. Ending a loan twice changes nothing (I4) | K2: the chord is caught across a hand-over and with a full queue; a lend to the escaped process between the chord and the take-back is refused; ending twice leaves the same state; two escapes in a row, and both processes are refused; the escaped process closing its display before the mark has moved, and every lend refused until it has. K3: a lend to the escaped process is refused |
| A program shows a fake password prompt and reads what is typed (KB6) | Until the compositor's trusted path, no first-party program asks for a secret. The chord is a way out and ends the loans; the console does not say it has the screen until the way back has ended (I4). The trusted path itself is the compositor's (§52) | K3: the chord sent reaches no program and takes the loans back; review: no first-party prompt for a secret; EX14 |
| A person on a host that keeps the chord for itself cannot escape (KB7) | Before any page tells a person to press the chord, this ADR says how to send it on each host the launcher supports; otherwise the page says to close QEMU's window (I4) | QA on each host (TASKS item 258), when K3 is built |
| A program fakes the secure attention key, or any key, or sends the device a command (KB4) | Only the interrupt handler writes the queue. No interface adds a key, commands the keyboard or the controller, or sets its lights (I4) | The names gate's own failing case for the queue's write function |
| A flood of keys fills the queue, or leaves a key down (KB8) | 64 events, the drop invariant, the flag and the count (I7) | K2 on the host, as a property (below) |
| An interrupt handler that waits, allocates or deadlocks with the read, or a copy that faults under the lock (KB10) | One queue made at boot; one lock, held only with interrupts off; nothing on the interrupt path allocates, sleeps or prints; the copy to the program after the lock is released (I1, I7) | Review; K3 reads while keys arrive |
| A signal raised in the handler frees memory there, or a wake-up is lost when a raise and a clear cross (P10) | The handler raises no signal: it wakes the keyboard's thread, which sets `readable` from the queue's state under the lock and delivers holding no lock. The read clears it under the same lock when it empties the queue (I7) | K3: the holder, waiting through `wait_one` and through a port, receives every key of bursts that arrive while it reads |
| Malformed or unknown bytes from the controller, a byte from its second port, or an interrupt with no byte | The decoder is pure and has a bounded state. Unknown sequences become no event and are counted. At most one byte is read per interrupt, only when one is waiting, and never one from the second port (I5) | K1 on the host, and a fuzz target of the decoder in CI (KB11) |
| What a person typed reaches a log, a crash report, or the holder through padding (KB9) | Counts only; no `Debug` or `Display` on the queue, the records or the decoder's state; every byte of an event written (I3, I7) | Review; K3's log checked for the test keys' usages outside the proof's own line |
| Timing: other programs learn when keys are pressed from the interrupts' effect on shared processors | **Covered by AC5** (timing between programs, accepted), and recorded as EX17. The system-call model's K15 already notes that RDTSC runs in ring 3. Only the holder receives the time of each event. The compositor's threat model decides EX17 before any prompt for a secret exists |  |
| A hostile hypervisor or QEMU, and the firmware's own handling of the controller's ports on a physical machine (system management mode) | **Covered by AC1** (the firmware, system management mode and the hypervisor are trusted) |  |
| A hardware keylogger | **Covered by AC3** (tampering with tools, accepted) |  |
| A USB keyboard (M10), which can type anything | **Out of scope here.** At M10 it needs external-device authorization (§32, decision item 9) and threat rows of its own |  |
| A physical machine's keyboard, and an interrupt storm from a broken controller | **Out of scope here.** Before a physical machine's keyboard is used, this table is read again with that storm added |  |

## Tests and controls (built in K1 to K3)

- **K1, the mapping (host):** every key `ps2.rs` knows, in its one-byte and `E0` forms, gives its page 0x07 usage. The Pause sequence gives Pause and nothing else. An unknown byte or a broken sequence gives no event and leaves the decoder ready for the next key. The US layout, moved above the kernel, keeps its tests. **Fuzzing (KB11):** a fuzz target feeds the decoder any bytes, and it neither panics nor loops. The target joins CI's `fuzz` matrix, as TASKS item 285's targets do. It has a planted fault past the decoder's first state, which CI's 180 seconds find (285's S3), and any input it finds is handled as 285's S4 says.
- **K2, the queue and the loan (host):** the bound of 64; the drop invariant of I7, shown as a property over every sequence of presses, repeats and releases up to a stated length, or over every sequence for a smaller queue with the same rule; *D* capped at 63; the flag on the next event; the queue emptied at a loan's end, and the old handle's read answering `loan_ended`; `readable` raised while an event is queued and after the loan's end, and not otherwise; a release or repeat of a key down before the loan goes to nobody; the modifiers byte counts only this loan's keys; the chord's Delete never enters the queue, and is caught across a hand-over and with a full queue; after the chord, a lend of the keyboard or the display to the escaped process is refused, also before the keyboard's thread has taken the display back, and ending the keyboard's loan a second time leaves the same state (P11); after two escapes in a row, both processes are refused; the chord, then the escaped process closing its display handle, then a lend to another process refused until the mark has moved, and a lend to the escaped process refused for the rest of the boot; an ended loan's handle gets no wake and no packet for keys sent to the next holder.
- **K3, the boot proof (ADR-0013):** a carried program that holds the display and the keyboard receives, in order, a fixed sequence of keys that xtask types with QEMU's `sendkey` (from QEMU's manual). It waits once with `wait_one` and once through a port with `object_wait_async`, and receives every key of bursts sent while it reads (P10). Then:
  - a process without the right is refused, and so are a lend to a process without the display and a launch whose keyboard entry names no loan;
  - the handle cannot be duplicated or sent;
  - when the display is taken back, the keyboard is too: the old handle reads `loan_ended`, and a key sent while the way back waits reaches nobody;
  - a key held across a new loan gives the new holder no release;
  - the chord reaches no program, the console says what it has, and a lend again to the process it escaped from is refused.

  **QEMU's monitor (KB7):** `sendkey` goes through xtask's own monitor on a Unix socket (`second_monitor.rs`). The alpha's launcher keeps `-monitor none`. No change made for this ADR opens a monitor in the launcher, and none ever puts a monitor on a TCP port.
- **Controls, each planted, compiled, Clippy-clean and caught by the test meant for it:**
  - the capability check removed (K3's refusal fails);
  - the lender's display check removed (K3's lend refusal fails), and the lender named in a file the gate does not list (the names gate fails);
  - the queue's write function named outside the handler's file (the names gate fails);
  - the per-loan record removed (K2's held-key test and K3's hand-over fail);
  - the chord's filter removed (K2's and K3's chord steps fail);
  - the refusal of the escaped process removed (K3's lend again succeeds, and the test fails);
  - the escaped process marked after its loan has ended, outside the handler's section (K2's lend in the window succeeds, and the test fails);
  - one keyboard object shared by every loan (K2's or K3's test of an ended loan's handle wakes, and fails);
  - the mark left in its one place, not moved onto the process (K2's two escapes: the first process is lent again, and the test fails);
  - lends not refused while the place holds an unmoved mark (K2's sequence: another process is lent after the escaped one closes its display, a second chord writes over the mark, the first process is lent again, and the test fails);
  - the queue not emptied at a loan's end (K2's and K3's end steps fail);
  - the drop order changed so that a press takes a release's place (K2 fails);
  - one usage in the mapping changed (K1 and K3 fail);
  - the translation bit left clear (K3's sequence fails);
  - the decoder's planted fault (CI's fuzzing finds it).

## Migration consequences

- **ADR-0005 and `system.kernel` change, by one amendment to ADR-0005 that the Founder session decides with this ADR** (14 is the next free number on every branch on 2026-12-07). It adds, each at the next free value on every branch on that date (question 8):
  - the object type `keyboard` (8, after `timer`), one object for each loan;
  - the rights `keyboard_rights`, `read | wait`, generated as `KEYBOARD_RIGHTS` in the kernel's `types.rs` and held equal to `intuence-abi`'s by the existing test;
  - the start record's role `keyboard`, "the keyboard, lent to this process" (8, since 7 is `image`, TASKS item 244);
  - the status `loan_ended` (-15), appended, as new statuses always are;
  - the call `keyboard_read`, and the keyboard among the objects that `object_wait_async` watches.

  Together they are one step of `user-abi` (0.9 on `main` at `2643bb5a`): an ABI decision, which item 440 part 1 gives to the Founder session. Until the start record changes, only the boot proof grants the handle.
- **The kernel gains one thread, the keyboard's,** made at boot. It sets `readable`, delivers the signal, holds the present loan's object, moves the chord's mark onto the escaped process, while both lenders refuse every lend, takes the display back from it at the chord and writes the console's line (I2, I4, I7).
- **The names gate gains two names:** the keyboard's lender, held to `lend_display`'s files, and the queue's write function, held to the interrupt handler's file (KB2, KB4).
- **The threat models (KB13).** `THREAT_MODEL_SYSTEM.md` gains, in the Chief Security Architect's records at `a5de080d`: the input row's state today and under this ADR, EX14 as a way out and not a trusted path, EX17 (keystroke timing), and two rows in "What must exist": the trusted path before any prompt for a secret, and KB7 before any page tells a person to press the chord. The system-call model gains the keyboard's rows when K3 lands, as the display's S rows did.
- **The tester's pages (KB7):** owed when K3 is built, by the HCI Architect and lane B. Nothing on them changes now.
- **`ps2.rs` keeps the scan codes and gains the usage table.** `to_char` and the US layout move to a library above the kernel.
- **M8, the compositor:** it becomes the keyboard's only holder, decides focus, and gives its clients the same events through its own protocol (ADR-0011 T3). I2's rule that the keyboard follows the display becomes the compositor's, and so does what happens to keys typed just before a change of focus. The chord's filter stays in the kernel, and the trusted path takes over what the chord does.
- **M10, USB HID:** a boot keyboard already reports page 0x07's usages, so the event does not change. The kernel makes repeats itself (I5). The device needs external-device authorization first (§32).

## Questions for the Founder session

The coordinating session sends these, with this draft's recommendations and the readings of the coordinating session and the Chief Security Architect.

**Answered on 2026-12-07 by the Founder session under item 440:** questions 1 to 9 yes, as recommended (decision sheet items 501 to 509). On question 5 it added that KB7's owed text covers a Mac keyboard too, where Delete is Backspace and forward Delete needs fn. Question 10 was the owner's (item 510), and the owner answered yes the same day.

1. **A kernel interface, not a service (I1)?** Recommended: yes, as R260-3 (a) expects.
2. **One holder, and the keyboard follows the display until the compositor (I2)?** Recommended: yes.
3. **The event, version 1: 16 bytes, with the usage page kept, and time in microseconds for the holder alone (I3)?** Recommended: yes.
4. **Repeats from the keyboard for PS/2, and from the kernel for USB at M10, as one kind (I5)?** Recommended: yes.
5. **The secure attention key is Control, Alt and Delete. Until the compositor it is a way out, not a trusted path: it takes back the keyboard and the display, the program it escaped from is not lent them again in that boot, and no first-party program asks for a secret (I4)?** Recommended: yes.
6. **One queue of 64 events, repeats dropped first, and the drop invariant that keeps room for every release (I7)?** Recommended: yes.
7. **When a loan ends, what becomes of the events still queued for it (I2)?** Three readings:
   - **The coordinating session: dropped,** and the old handle's read answers `loan_ended`. There is one queue and no storage for ended loans, so there are fewer states to get wrong. Nothing typed stays readable by a program the person has just left with the chord. A program has to treat its loan's end as losing its keys anyway (I6). The cost: a few keys typed just before a hand-over are lost to the program they were typed to.
   - **The Chief Security Architect: either way is safe, and dropping is preferred.** Taking back is then total and immediate, like the display's, and one test shows it. There are fewer states, and KB1 has no dead queue to reason about while the display's way back waits. What a person typed while a program hung is not handed to it when it wakes. It also notes that the escape gains less than the first reason suggests: a hostile program reads its keys as fast as they arrive, and what protects against a false prompt is that no first-party program asks for a secret before the trusted path exists (I4).
   - **This draft's first view: kept,** and the old holder can still read them, since they were typed to it. Then the Chief Security Architect's conditions apply: each ended loan's queue stays bounded at 64 events (1 KiB) and receives nothing after the loan's end; it is charged to the old holder's quota (ADR-0005) and freed when the handle is closed or the process ends; and the console's line after the chord does not say that the keys were withdrawn. A process has at most one such handle, since the handle comes only in a start record (I1).

   Recommended: dropped. All three readings now agree on that. This draft changed its view: until the compositor exists, a holder that is still running loses its loan only at the chord or when the display is taken back, so few keys are at stake. At M8 the compositor's focus rules replace this rule either way.
8. **The numbers that the amendment to ADR-0005 adds (Migration):** the object type `keyboard` 8, the start role `keyboard` 8, the status `loan_ended` -15, and one step of `user-abi`. Recommended: these, the next free value of each. The first draft and the coordinating session's first reading said role 7, which `image` has held since `system.kernel` 0.9; the Chief Security Architect found it (KB3).
9. **The controller translates, so set 1 arrives (I5)?** Recommended: yes, since the decoder reads set 1 and is tested.
10. **The Usage Tables' terms (Context):** the code holds the usage numbers it needs, as "use as reasonably necessary to implement", and the repository holds no copy. Recommended: accept that reading. If the owner keeps that reading for themself (item 440 part 4(b)), the build waits for their word.

## Amendment 1 (Accepted, 2026-12-10, by the Founder session under item 440, as decision item 525): where the loan's record may be dropped

**Context.** This comes from TASKS item 289's U1 (c), which was found while fixing U1, the AI review's finding of a lost wake-up. A loan can begin before the keyboard thread's round that follows the last loan's end. That loan then takes the place of the ended loan's record. Unless the lend closes that record, the ended loan's object never has its `readable` raised, and a waiter on it never wakes. An independent AI reading of the fix, commissioned by the coordinating session, found that I2's text said the record is dropped on the thread, which the fix does not always do.

**Decision.** I2's sentence on the record now reads as written above. The record is dropped on the keyboard thread or, when a loan begins before the thread's round after the last loan's end, by the lender once its locks are released. In that case the lender takes the ended loan's record out in the same section that begins the new loan. After its locks it raises that object's `readable` for good, wakes the object's waiters if that raised it, and drops the reference (`lend_keyboard` and `close_record` in `framekernel/src/kbd.rs`).
- **Before:** at `aac69892` the lend already dropped a replaced record off the thread. It overwrote the record inside `RECORD`'s and `CORE`'s locks, with interrupts off, and did not raise its `readable`. It now drops it after its locks, with interrupts on.
- **Kept:** the substance of I2 and P11. The interrupt handler never takes or drops a reference, and the queue and the handler know only the loan's number.
- **Scope:** it narrows where a record may be dropped. It does not reverse the owner's yes (item 510) or items 501 to 509.

**Evidence.**
- `lend_keyboard` and `close_record` in `framekernel/src/kbd.rs`.
- The keyboard proof's case (c), on every boot where the keyboard is up: a holder whose read answered `loan_ended` before the next loan began, with both before any round, is woken through its port by that beginning.
- Control U1c, which removes only the lend's close and fails (c) alone (TASKS item 289, K3's "The review and its fixes").

**Performance cost (ADR-0018 V3).** None, by construction. Each ended loan's record is closed once, by whichever of the thread's round and the next loan's lend takes it out, with the same store and wake (`close_record`). The lend's close runs at most once for each loan that begins before that round, after its locks are released. Nothing is added to the interrupt handler, the system-call entry, the scheduler's switch or the tick, so CL73 is unchanged.

**Review.** It was found by an independent AI reading, and the Founder session (AI) read the change. No person has reviewed this change.

**Migration.** None. No interface, number or byte layout changes.
