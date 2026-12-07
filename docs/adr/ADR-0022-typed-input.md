# ADR-0022: Typed input from the keyboard

| | |
|---|---|
| Status | **Proposed**, 2026-12-07. Written by one AI session (the HCI Architect, holding `CLAUDE.md` §1's roles 14 and 61 for it), from the coordinating session's brief, under the Founder session's ruling on TASKS item 260 (R260-4 and R260-8). No person has reviewed it. Not decided: the coordinating session reads the interface and the kernel's side, the Chief Security Architect rules on the threats, and then the Founder session decides under item 440 |
| Decides | How a program in ring 3 receives keys; who may hold that right, and what happens to keys when it is taken back; what a key event carries; the secure attention key until the compositor exists; the first keyboard |
| Leaves | Text, layouts other than US, input methods and the text engine (§51; the text ADR, R260-5); focus between windows, which is the compositor's (M8, ADR-0011 T3); pointing devices; USB HID keyboards (M10); virtio-input; a physical machine's keyboard |
| Requires | `CLAUDE.md` §1 (roles 14, 20, 61 and 65; "Deny by default"), §10, §16, §31, §48, §52, §56, §58, §61; ADR-0005 (handles, rights, the start record) and its Amendment 12; ADR-0011 N1 and N14; ADR-0013 (the boot proof); ADR-0018 V3; ADR-0021 G1, G2 and G4 |
| Performance cost | Unmeasured, owed. The model is in "Cost": one interrupt and one port read for each byte the keyboard sends, a table look-up, a write to a bounded queue, and a wake-up of the holder. Nothing changes on the switch, tick or system-call paths except one new call. The budget (row B?? in `PERFORMANCE_BUDGETS.md`) and the ledger row (CL??) take their numbers from the coordinating session |
| Code | None changed. Its build tasks, K1 to K3 below, are numbered after acceptance |
| Evidence | `framekernel/src/i8042.rs` (the controller's start, at `main` `2643bb5a`); `framekernel/src/ps2.rs` (the scan code decoder and its US layout); USB-IF, *HID Usage Tables for USB*, version 1.7, issued 26 January 2026, §10 "Keyboard/Keypad Page (0x07)", read on 2026-12-07 from usb.org (below) |

## Context

The kernel starts the PS/2 controller and checks that it answers (`i8042.rs`). A pure decoder turns scan code set 1 into keys and, through a US layout, into characters (`ps2.rs`, tested on the host). The keyboard's interrupt is not connected, so no key reaches the kernel while it runs, and no program can receive one. "After the alpha" makes typed input its first task: a program receives keys, and a boot test has QEMU type a fixed sequence that the program must receive exactly (`docs/AFTER_THE_ALPHA.md`, task 1).

Two facts found while writing this:

- **The controller's translation is turned off, but the decoder reads set 1.** `i8042.rs` clears the bit that makes the controller translate the keyboard's codes into set 1 ("for now"), and `ps2.rs` decodes set 1. With translation off, a keyboard in its default state sends another set. Nothing shows this today, since no key is read. I5 settles it.
- **The Pause key is not decoded, and its bytes would be misread.** The Pause key sends a longer sequence that begins with `E1`. `ps2.rs` drops only the `E1`, so the bytes after it would be read as other keys, presses and releases of keys nobody touched. I5 settles it.
- **The Usage Tables' text and table differ on the modifiers' numbers.** §10's opening paragraph gives the modifier keys as "0x224" to "0x231". Its table gives them as E0 to E7 (224 to 231 in decimal). This ADR follows the table.

**The source.** The Usage Tables are a free USB-IF document with no click-through. Their notice (PDF page 5, read on 2026-12-07) grants a licence to reproduce them for internal use only, forbids republishing them, and grants a licence to use them as reasonably necessary to implement them. So the repository holds no copy and no table copied out of them: this ADR cites them by section and states their facts in its own words, and the code will hold the usage numbers it needs, which is implementing them (question 10 below).

## Decisions

### I1. Keys reach a program only through `origin.core`, from a kernel object, with a right given at the program's start

Typed input is a kernel interface, not a service domain (R260-3 (a)). The kernel owns the keyboard's controller, its interrupt and its decoder, as it owns the display (ADR-0021 G1). A program reads key events through a call in `origin.core` (ADR-0011 N1) on a **keyboard handle**. There is no other door (§48). So typed input does not come before Diagnostics, the first service domain (ADR-0011 N14 step 4).

- The handle is given at a program's start, in its start record, only to a program whose manifest declares the keyboard capability, by a launcher that holds it (deny by default, as ADR-0021 G2). A process without it is refused, and nothing it does can reach a key.
- **Until the compositor exists, the only granter is the boot proof,** as for the display (ADR-0021 G4).
- **The handle's rights are `read` and `wait`, and no other.** It can be neither duplicated nor sent (ADR-0005's rights; the display handle's precedent). So a holder cannot pass keys to another process, or keep reading after it has lost the loan through a copy.

### I2. One holder at a time, by the kernel, and the keyboard follows the display

- **The kernel lends the keyboard to one process at a time.** Only the handle of the present loan receives new events. A handle to a loan that has ended stays until it is closed, and receives nothing new: it reads the events queued for it during its loan, and then an answer that says the loan has ended.
- **Until the compositor exists, the keyboard is lent only to the process that holds the display** (ADR-0021 G1), and it is taken back whenever the display is. What a person types then goes to the program whose picture they see, and to no program in the background. When the compositor comes, focus is its decision (M8), and this rule becomes its rule.
- **Taken back without the holder's help.** The kernel ends the loan when the holder exits, closes its handle, is ended or crashes, when the display is taken back, and at the secure attention key (I4). A hung holder does not keep the keyboard.

### I3. A key event names a key by its HID usage, never by a scan code

Each event names the key by its **usage page and usage ID** from the USB HID Usage Tables: page 0x07, the keyboard and keypad page (§10). A usage names a key's position, not the character on it: the Tables say that a keyboard for another language uses the same usage for the key in the same place, and the host maps it. So the layout belongs above the driver. A USB keyboard (M10) reports these same usages, and a virtio keyboard can be mapped to them, so neither changes the interface.

**The event, version 1:** 16 bytes, little-endian, aligned to 8, every field fixed:

| Offset | Field | Type | Meaning |
|---|---|---|---|
| 0 | `time` | `u64` | The monotonic clock at the interrupt, in microseconds |
| 8 | `page` | `u16` | The usage page: `0x07` in this version. Other values are reserved, for a later page such as consumer keys |
| 10 | `usage` | `u16` | The usage ID on that page. On page 0x07: `0x04` to `0xE7`. The kernel never sends `0x00` to `0x03`, which the Tables reserve or give to keyboard errors that are not keys |
| 12 | `kind` | `u8` | `1` pressed, `2` released, `3` repeated. Any other value is never sent |
| 13 | `modifiers` | `u8` | Which of the eight modifier keys (usages `0xE0` to `0xE7`) are down after this event, bit *n* for usage `0xE0 + n`, counting only those pressed during this loan (I6) |
| 14 | `flags` | `u8` | Bit 0: events were dropped since the last one read (I7). Bits 1 to 7 are zero |
| 15 | `reserved` | `u8` | Zero |

- **No boolean crosses the boundary as a Rust `bool`.** The flag is a bit in a `u8` whose other bits are checked to be zero, as §10 asks.
- **Characters are not in the event.** The US layout (today `ps2::to_char`) moves out of the kernel into a library above it, with its host tests. The text ADR (R260-5) decides the rest.
- **Repeat is its own kind.** A program that does not want repeats ignores kind 3. Who makes the repeats is I5's business, not the interface's.

### I4. The secure attention key never reaches a program

The secure attention key (§52, decision item 116) is the chord **Control, Alt and Delete**: either Control (`0xE0` or `0xE4`), either Alt (`0xE2` or `0xE6`), and Delete (`0x4C`, "Delete Forward"). The keypad's Delete (`0x63`) is left out: it is the same key as the keypad's full stop, so the chord would then depend on Num Lock. It is hard to press by accident, and the people who will use this system already know it.

- **The kernel looks for it in the decoder's output, before any queue.** When the Delete of the chord is pressed, that press, its repeats and its release go to no program. Control and Alt were already delivered, since nothing shows that a chord is coming until Delete. They are ordinary keys.
- **No program can make it.** No interface lets a program put a key into the queue. Synthetic input will be a capability of its own (§52), and the chord will be refused there too.
- **Until the compositor and its trusted path exist,** the chord ends the loans of the keyboard and the display (I2), and the kernel's console takes the screen back and says so, on the screen and on serial. That is the person's way out of a program that has the screen. When the compositor comes, the trusted path answers the chord instead, and the filter stays in the kernel.

### I5. The first keyboard: PS/2 on QEMU's q35 machine

- **The controller translates.** Its start sets the translation bit, so that set 1 arrives, which `ps2.rs` decodes, in place of clearing it. K3's boot test shows which set arrives, since it sends known keys.
- **The interrupt is connected.** The keyboard's interrupt (ISA IRQ 1, through any override the firmware's tables give) goes through the I/O APIC to a vector on the boot processor, which alone touches the controller's ports. The handler reads at most one byte for each interrupt, and only while the status register says a byte from the keyboard is waiting.
- **The decoder maps to usages.** `ps2.rs` keeps its scan code tables and gains one table from its keys to page 0x07's usages. The extended (`E0`) forms are decoded as they are today. The Pause key's whole sequence becomes one key, Pause (`0x48`), from the published set-1 assignments that `ps2.rs` was written from. None of its bytes is read as another key. A byte or sequence it does not know becomes no event, and is counted.
- **Repeats come from the keyboard.** A PS/2 keyboard sends a key's code again while it is held. The kernel sends a code for a key that is already down as kind 3. A USB keyboard does not repeat, so at M10 the kernel makes repeats itself, with the same kind, and the interface does not change.

### I6. Keys held across a loan's end

Each loan keeps its own record of the keys pressed during it (256 bits: page 0x07's usages fit in one byte).

- **A new holder never sees a key it did not see pressed.** A release or a repeat of a key that was down when the loan began goes to nobody. The next press of that key starts a new pair.
- **The `modifiers` byte counts only modifiers pressed during this loan.** So a new holder does not learn that the person was holding Shift for the program before it.
- **The old holder gets nothing after its loan ends:** no release of a key it saw pressed. A program must treat the end of its loan as the release of every key, and the library above the kernel does this for it.

### I7. The queue is bounded, and nothing is lost in a way that leaves a key down

Each loan has a queue of **64 events** (1 KiB), filled by the interrupt and emptied by the holder.

- **Repeats give way first:** a repeat is dropped when the queue is half full.
- **Then presses give way:** a press is dropped when the free places are no more than the keys that the holder was told are down. So every press that is delivered has room for its release. A release of a press that was dropped is dropped too.
- **The holder is told.** The next event it reads has bit 0 of `flags` set. The kernel counts every dropped event, and counts them in its record, but never says which keys they were.
- **No key is ever written to a log.** The kernel's record holds counts and nothing a person typed (§61). The boot proof's line names only the test keys that xtask sent.

## Alternatives

| Alternative | For | Against | Migration if chosen later |
|---|---|---|---|
| Input as a service: a keyboard service that reads the device and sends events to clients over IPC | The service model of §48, and a driver outside the kernel | It needs the service machinery first, so Diagnostics (S4-5) would be built before it (R260-3 (a)). The secure attention key must still be filtered below every program, so the kernel keeps part of the job anyway | The service becomes the only holder of this ADR's handle, and its clients receive the same events. The format does not change |
| PS/2 scan codes in the interface | Nothing to map | A USB keyboard (M10) would change the interface (R260-4) | Every program changes |
| Characters in the interface, with the layout in the kernel | Simple for the first program | Layouts, dead keys and input methods belong above the driver (§51), and a layout change would be a kernel change | The layout moves out, and every program changes |
| A queue mapped into the holder's memory, with no system call for each read | Cheaper when many keys come | More interface to fix now, for a rate of tens of keys a second | Possible later, with the same 16-byte event |
| Several holders at once, each with its own copy of the events | A program in the background could react to keys | Any program with the right could read what a person types into another, a keylogger by design (§58) | Not planned. The compositor's global shortcuts are a capability of their own (§52) |
| Another secure attention key: SysReq (usage `0x9A`), or a key no keyboard has by default | Not used by anything else | Few keyboards have SysReq on its own. A person cannot press a key their keyboard lacks | Only the chord's definition in the kernel's filter changes |

## Cost

Unmeasured, owed (ADR-0018 V3). The model: each byte from the keyboard costs one interrupt, one read of the status port and one of the data port, a look-up in two small tables, one write into the queue and, if the holder waits, one wake-up. A key's press and release are two to six bytes. People type at most tens of keys a second, and a held key repeats at the keyboard's rate, so the load is a few hundred interrupts a second at most. The hypothesis for the budget: from the keyboard's interrupt to the holder's read returning the event, 100 µs at p99 on an idle machine (row B??, a hypothesis until it is measured). Under QEMU's software processor that figure judges nothing (ADR-0018 V9). Nothing here touches the scheduler's switch, the tick or the system-call entry.

## Threats

| Threat | Cover | Test |
|---|---|---|
| A program without the right reads keys | No handle without the manifest's capability and the launcher's grant, and the boot proof is the only granter (I1) | K3: a process without it is refused |
| A holder that lost the keyboard, ended or crashed reads new keys | Only the present loan receives. A dead handle reads only what was queued during its loan (I2) | K3: after the loan ends, a key sent reaches nobody |
| A handle passed or copied to another process | No `duplicate` or `transfer` right (I1) | K3: both are refused |
| A key held across a loan's end reaches the new holder, or tells it what the person held | Per-loan record of keys down, and modifiers counted per loan (I6) | K2 on the host; K3 with a key held across a hand-over |
| A program shows a fake password prompt and reads what is typed | The secure attention key never reaches a program and ends the loans (I4). The trusted path itself is the compositor's (§52) | K3: the chord sent reaches no program and takes the loans back |
| A program fakes the secure attention key, or any key | No interface puts keys into the queue (I4) | Review: the queue has one writer, the interrupt handler |
| A flood of keys fills the queue, or leaves a key down | 64 events, the drop order, the flag and the count (I7) | K2 on the host |
| Malformed or unknown bytes from the controller, or an interrupt with no byte | The decoder is pure and has a bounded state. Unknown sequences become no event and are counted. At most one byte is read per interrupt, and only when one is waiting (I5) | K1 on the host, and a fuzz target of the decoder |
| What a person types ends up in a log or in a crash report | Counts only (I7) | Review, and K3's log checked for the test keys' usages outside the proof's own line |
| Timing: other programs learn when keys are pressed from the interrupts' effect on shared processors | **Out of scope for this ADR,** and named for the system threat model (§58). Only the holder receives the time of each event. Pinning the interrupt or adding noise is left to a later decision with a measurement |  |
| A hostile hypervisor or QEMU, a hardware keylogger, a USB keyboard's firmware | **Out of scope:** the machine is trusted to deliver the keys it is given. USB comes at M10 with its own threats |  |

## Tests and controls (built in K1 to K3)

- **K1, the mapping (host):** every key `ps2.rs` knows, in its one-byte and `E0` forms, gives its page 0x07 usage. The Pause sequence gives Pause and nothing else. An unknown byte or a broken sequence gives no event and leaves the decoder ready for the next key. A fuzz target feeds it any bytes, and it neither panics nor loops. The US layout, moved above the kernel, keeps its tests.
- **K2, the queue and the loan (host):** the bound of 64; repeats dropped first; a press dropped when only its release would fit; every delivered press can be followed by its release; the flag on the next event; a release or repeat of a key down before the loan goes to nobody; the modifiers byte counts only this loan's keys; the chord's Delete never enters a queue.
- **K3, the boot proof (ADR-0013):** a carried program that holds the display and the keyboard receives, in order, a fixed sequence of keys that xtask types through QEMU's monitor (`sendkey`, from QEMU's manual), with the usages expected. A process without the right is refused. The handle cannot be duplicated or sent. When the display is taken back, the keyboard is too, and a key sent then reaches nobody. A key held across a new loan gives the new holder no release. The chord reaches no program, and the console says that it took the screen back.
- **Controls, each planted, compiled, Clippy-clean and caught by the test meant for it:** the capability check removed (K3's refusal fails); the per-loan record removed (K2's held-key test and K3's hand-over fail); the chord's filter removed (K2's and K3's chord steps fail); the drop order changed so that a press takes a release's place (K2 fails); one usage in the mapping changed (K1 and K3 fail); the translation bit left clear (K3's sequence fails).

## Migration consequences

- **ADR-0005's start record gains a role,** "the keyboard, lent to this process", whose entry has the rights `read` and `wait`. Its number is the owner's, or the Founder session's under item 440 (question 8). Until the start record changes, only the boot proof grants it.
- **`origin.core` gains one call to read events and the handle's wait,** both in ADR-0011 N1's form.
- **`ps2.rs` keeps the scan codes and gains the usage table.** `to_char` and the US layout move to a library above the kernel.
- **M8, the compositor:** it becomes the keyboard's only holder, decides focus, and gives its clients the same events through its own protocol (ADR-0011 T3). I2's rule that the keyboard follows the display becomes the compositor's. The chord's filter stays in the kernel, and the trusted path takes over what the chord does.
- **M10, USB HID:** a boot keyboard already reports page 0x07's usages, so the event does not change. The kernel makes repeats itself (I5).

## Questions for the Founder session

The coordinating session sends these, with this draft's recommendations, once it and the Chief Security Architect have read it.

1. **A kernel interface, not a service (I1)?** Recommended: yes, as R260-3 (a) expects.
2. **One holder, and the keyboard follows the display until the compositor (I2)?** Recommended: yes.
3. **The event, version 1: 16 bytes, with the usage page kept, and time in microseconds for the holder alone (I3)?** Recommended: yes.
4. **Repeats from the keyboard for PS/2, and from the kernel for USB at M10, as one kind (I5)?** Recommended: yes.
5. **The secure attention key is Control, Alt and Delete, and until the compositor it takes back the keyboard and the display (I4)?** Recommended: yes.
6. **A queue of 64 events, repeats dropped first, and room always kept for releases (I7)?** Recommended: yes.
7. **After its loan ends, a holder can still read what was queued for it (I2)?** Recommended: yes, since those keys were typed to it. The other way, everything unread is dropped at the loan's end.
8. **The start record's role number for the keyboard.** Recommended: 7, the next after `DISPLAY = 6`.
9. **The controller translates, so set 1 arrives (I5)?** Recommended: yes, since the decoder reads set 1 and is tested.
10. **The Usage Tables' terms (Context):** the code holds the usage numbers it needs, as "use as reasonably necessary to implement", and the repository holds no copy. Recommended: accept that reading. If the owner keeps that reading for themself (item 440 part 4(b)), the build waits for their word.
