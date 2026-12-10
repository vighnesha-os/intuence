# Research ledger: the AML interpreter against ACPICA's `acpiexec` (TASKS items 162 and 216)

| | |
|---|---|
| Date | Started 2026-11-29 (UTC) with the item's contract; the control runs' findings ruled 2026-11-30, and the fourth run passed the same day. QEMU's own tables were added on 2026-12-03 (TASKS item 216, §6). |
| For | TASKS item 162 (owner item 378; ADR-0019, row A19-A3): ACPICA's `acpiexec` as a test oracle for `intuence-aml`. The comparison is `cargo xtask aml-oracle compare` (`developer-tools/xtask/src/aml_oracle.rs`), run by CI's job `aml-oracle`. |
| Requires | CLAUDE.md §3 and §4 (approved external test tooling), §16; owner item 378 ("a disagreement is resolved from ACPI 6.6, never by matching ACPICA"); the coordinating session's rulings of 2026-11-29 (Q1 to Q10) and 2026-11-30 (F1 to F3 and Q-A to Q-C on the first control run; F1 to F12, P1 to P4, Q-D and Q-E on the second; F13 and Timer on the third) |
| Oracle | ACPICA release **20260930**, `acpica-unix-20260930.tar.gz` (1,533,616 bytes; SHA-256 `aa18901b92e30749be0edc3081c8d550c61fce4fa37546fc6a65d367a4ae71a5`, GitHub's published digest, which `ci.yml` pins). It was the newest release on 2026-11-29 and again on 2026-11-30. It is built and run on CI's runners only, and never distributed; its licence is the unix archive's BSD-3-Clause or GPL-2.0. |
| Method | `acpiexec`'s output was read in the job's log only, as ruling Q5 allows. No source of ACPICA was read, and nothing of the archive was unpacked or run on a developer's machine. ACPI 6.6 is the owner's local copy, cited by section and PDF page, paraphrased. |
| Rules kept | Each disagreement is a finding, put to the coordinating session with its input and both results, and resolved from ACPI 6.6. An "Intuence Operating System wrong" finding goes to `intuence-aml`'s owner, and nothing here changes `intuence-aml`. |

## 1. How a disagreement is listed

- **The list:** each ruled disagreement is an entry of `LISTED` in `aml_oracle.rs`, under its finding's number here.
- **What an entry holds:** the block, by its slug; what is compared (the load, a name or an evaluation); the name; and both results as ruled (ruling Q-B). `acpiexec`'s result is kept to its result line's kind and value, without a failure's status.
- **What the job fails on:**
  - a disagreement no entry lists;
  - a listed one whose results changed, or which no longer occurs;
  - output it cannot read.

## 2. The runs

- **The first control run,** 2026-11-29: run `46317517473`, on `ci-control/t162` at `f89dd88d4a65f2b94728face617754a1f77edae8`. It succeeded in 72 s.
  - **The build:** the archive matched its digest. bison 3.8.2 and flex 2.6.4 were already on `ubuntu-24.04`, and `acpiexec` built.
  - **What ran:** of the 23 blocks, `acpiexec` ran on three (`01-data`, `03-namespace`, `04-failures`). Its help text and its raw output went into the log, and the parser was written from that output.
- **The second control run,** 2026-11-30: run `46333130433`, on `ci-control/t162` at `974f4810e7d2ee23d7aa330e6e772708a07e37ce`, the job's final form on all 23 blocks.
  - **Its result:** it failed at the comparison, as it had to with new disagreements. Every other step passed.
  - **What `compare` read:** 21 blocks, and every load agrees. Of the names, 278 of 282 agree. Of the evaluations, 186 of 203 compared agree, and 5 were left out as region reads.
  - **What it found:** F1 exactly as listed, 20 disagreements no entry listed, and 2 blocks it could not read.
  - **Where the 20 went:** 15 are findings, ruled below. 5 were the oracle's own, fixed (§4).
  - **None of the 20 is "Intuence Operating System wrong".**
- **The third control run,** 2026-11-30: run `46343584226`, on `ci-control/t162` at `3b88e466037ab5cab9b0ee23d111be5b9c646721`, after the second run's rulings.
  - **What `compare` read:** all 23 blocks. Of the names, 310 of 311 agree. Of the evaluations, 206 of 223 compared agree.
  - **What it found:** every disagreement listed but two, both of which the independent review of the same day predicted:
    - `what-reaches-the-host`'s `\EXT0`, ruled as F13;
    - its `\H9__`, a `Timer`, now left out (§5).
  - **The same output, read again:** run locally through the oracle as fixed after the review, with F13 listed, the output passes. Every disagreement is listed, with both results.
- **The fourth control run,** 2026-11-30: run `46376557657`, on `ci-control/t162` at `bc377df66929f773a089633cee2b63023e68dcd5`, after the review's fixes, the `Timer` list and F13. It passed in 88 s.
  - **What `compare` read:** all 23 blocks, and every load agrees. Of the names, 310 of 311 agree. Of the evaluations, 206 of 222 compared agree.
  - **Left out:** 11 evaluations, 5 for regions, 3 for tables, 2 for BreakPoints and 1 for `Timer`.
  - **What it found:** the one name and 16 evaluations that differ, each listed, with both results as ruled. Nothing new.
- **TASKS item 216's first control run,** 2026-12-03: run `47008753271`, on `ci-control/t216` at `7c287ef6845b1c1cdd4d7ef308c2319416f8d310`, with QEMU's own tables as two blocks more (§6). It failed at the comparison, after 7 minutes.
  - **The 23 blocks** were as in the fourth run.
  - **QEMU's two were not read:** `acpiexec` refused each block's batch of commands, as "The length of command line (4009) exceeded maximum (1023)", and 4,609 for the large one. `compare` failed on both, as it does on any output it cannot read.
  - **What changed:** a block's names are given in as many runs of `acpiexec` as they need, each from the block as it loads, on both sides.
- **Its second control run,** 2026-12-03: run `47013363543`, on `ci-control/t216` at `ff149cbb40fd1f00a0225bf095bff5b9c7c80982`. It failed at the comparison, after 7.5 minutes, with one finding (§6).
  - **What `compare` read:** all 25 blocks, and every load agrees. Of the names, 33,076 of 33,077 agree. Of the evaluations, 476 of 498 compared agree; 16 of the others are the listed ones, and 6 are new.
  - **The 6:** three objects on each of QEMU's blocks, which `acpiexec`'s debugger cannot show. Neither interpreter is wrong, and they are left out since, from a list that fails closed (§5).
  - **The same commands on `acpiexec`'s standard input,** in one process and one state, gave the same evaluations as the batches: one state and fresh states gave no different evaluation on either block. So the batches stay.
- **Its third control run,** 2026-12-03: run `47021737241`, on `ci-control/t216` at `b9d3751bb23c96ca8b21783148d28b83e2762158`. It passed, in 9.5 minutes.
  - **What `compare` read:** all 25 blocks, and every load agrees. Of the names, 33,076 of 33,077 agree. Of 492 evaluations compared, 476 agree, and the 16 others are the listed ones, with both results as ruled.
  - **Left out:** 81 evaluations. 69 touched a region, 3 asked for a table, 2 reached a BreakPoint, 1 read the clock, and 6 gave an object that `acpiexec`'s debugger cannot show (§5). The values of those 6 are not compared.
## 3. The findings

Each entry of `LISTED` pins both results exactly, as `compare` prints them.

### F1. `Revision`, in `data`'s and `constants`'s `\C7__`: listed

- **Results:** `intuence-aml` gives `int 0x1`, and `acpiexec` gives `int 0x20260930`.
- **ACPI 6.6 §19.6.121 (PDF page 1105):** Revision gives an Integer holding the current revision of the AML interpreter. Each interpreter's own value is correct.
- **The pair changes with either side's revision.** A new release of either changes these entries.

### F2. A Device returned by name: listed, resting on no plain text of ACPI 6.6

- **The cases:**

  | Block | Name | Its body | `intuence-aml` | `acpiexec` |
  |---|---|---|---|---|
  | `data` | `\R0__` | `Return (DV0)` | `ref \DV0_` | `failed` |
  | `data` | `\R1__` | `Store (R0 (), Local0); Return (ObjectType (Local0))` | `int 0x6` | `failed` |
  | `load-time-code-and-multi-segment-names` | `\MN1_` | `Return (\_SB.D1)` | `ref \_SB_.D1__` | `failed` |

- **What ACPI 6.6 says, and leaves open:**
  - **§19.6.120 (page 1105):** Return gives back a copy of the object its argument names.
  - **The grammar, §19.2 (page 911) and §20.2.5.3 (page 1138):** Return's argument is a `TermArg => DataRefObject`, which is a DataObject or an ObjectReference (page 1132). A Device named directly is neither.
  - Nothing says whether returning a Device by name gives a reference to it, the Device object, or an error.
- **The two readings:**
  - **The system's:** a reference to the Device. `Store` takes it, and `ObjectType` of it gives 6 (§19.6.97).
  - **ACPICA's:** the Device object itself. Its own `Store` refuses it, saying it needed an Integer, Buffer, String, Package, reference or DDB handle and found a Device (`R1`). So the difference is in the interpreters, not only at the evaluation interface.
- **An open question for `intuence-aml`'s owner:** whether the reference reading is intended. Nothing is changed.

### F3. `namespace`'s `\AL0_`, an `Alias` of `\V0__`: the oracle's error, fixed (ruled 2026-11-30)

- **Results:** the oracle listed the alias's type as 0 on the system's side, and `acpiexec` lists the node as an alias.
- **ACPI 6.6 §19.6.97 (page 1080):** ObjectType of an object reference, such as an Alias produces, gives the base object's type. §19.6.4 (page 1023): an alias refers to its source object and acts exactly as it does.
- **The 0 was the oracle's, not `intuence-aml`'s:**
  - the oracle took the type from `Interpreter::object_type`, which gives a node's own object's type;
  - The system's public interface reports the alias node itself, by design. Its `lookup` stops at an alias at a path's last segment, and only `plain` follows one. A namespace walk that followed aliases would count each target twice. The coordinating session confirmed this in `value.rs` at `9962573e`.
- **The fix:**
  - **In the namespace,** a name `acpiexec` lists as an alias is compared by its presence.
  - **Its type and target are compared inside AML,** by the block's evaluations:
    - of `\AL0_` itself, whose value 5 is no other name's in the block, so it shows the target;
    - of `\OT0_`, `ObjectType (AL0)`.

  In the second run both agreed: the alias gives 5, and `OT0` gives 1 on both sides.

### F4. `data`'s `\R2__`, `Return (RefOf (DV0))`: listed, `acpiexec`'s evaluation-interface limit

- **Results:** `intuence-aml` gives `ref \DV0_`, and `acpiexec` gives `failed`.
- **Why `acpiexec` fails:** its evaluate says it cannot convert a reference made by RefOf to an external object. Inside a Package it shows one (§4, P3).
- **ACPI 6.6 §19.6.120:** Return's argument can be any valid object or reference.
- **Ruling:** Intuence Operating System right.

### F5. A Device concatenated, `concatenation`'s `\K5__` and `\K6__`: listed, Intuence Operating System right

- **The cases:** `Concatenate ("x", DVX)` and `Concatenate (DVX, "y")`, where `DVX` is a Device.
- **Results:** `intuence-aml` gives `"x[Device]"` and `"[Device]y"`, and `acpiexec` gives `"x[Device Object]"` and `"[Device Object]y"`.
- **ACPI 6.6 §19.6.12 and Table 19.31 (pages 1027–1028):** an object of another type is concatenated as a string naming its type, and a Device's is "[Device]".

### F6. ConcatenateResTemplate's end tag, `concatenation`'s `\K7__` and `\K9__`: listed, both valid

- **The cases:**
  - **`K7`:** a template with an IRQ descriptor and an end tag, then one with an I/O descriptor and an end tag. The results differ only in the new end tag's checksum byte: `intuence-aml` gives 0x01, and `acpiexec` gives 0x00.
  - **`K9`:** two empty buffers. `intuence-aml` gives `79 87`, and `acpiexec` gives `79 00`.
- **ACPI 6.6:**
  - **§19.6.13 (page 1029):** a new end tag and checksum are appended.
  - **§6.4.2.9 (page 504):** the checksum makes the bytes sum to zero, and a zero checksum is treated as one that succeeded.
- **The two sides:** Intuence Operating System computes the checksum, and both its sums are zero. ACPICA writes zero.

### F7. A Store into `DerefOf`, `references`'s `\RA__`: listed, Intuence Operating System right, by the grammar

- **The case:** `Store (1, DerefOf (RefOf (IR0))); Return (IR0)`.
- **Results:** `intuence-aml` gives `int 0x1`. `acpiexec` gives `failed`: its Store needed a reference as its target and found an Integer.
- **The grammar decides:** Store's target is a SuperName, `SuperName := SimpleName | DebugObj | ReferenceTypeOpcode`, and `ReferenceTypeOpcode := DefRefOf | DefDerefOf | DefIndex | UserTermObj` (§20.2.2, page 1132; §20.2.5.4, page 1139).
- **§19.6.30 (page 1035)** describes DerefOf as a source only: it gives the object its reference refers to. So Intuence Operating System stores into `IR0`.

### F8. SizeOf of an Integer, `sizes-and-types`'s `\S4__`: listed, Intuence Operating System right

- **Results:** `intuence-aml` gives `failed`, and `acpiexec` gives `int 0x8`.
- **ACPI 6.6 §19.6.126 (page 1107):** SizeOf's argument must be a Buffer, String or Package, or a reference to one, and other data types cause a fatal run-time error.

### F9. ObjectType of `\_SB`, `sizes-and-types`'s `\YG__`: listed, Intuence Operating System right

- **Results:** `intuence-aml` gives `int 0x0`, and `acpiexec` gives `int 0x6`.
- **ACPI 6.6 §19.6.97 (page 1080):** a typeless object such as a predefined scope name, `\_SB` among them, gives type 0.

### F10. An 8-bit CreateField field read, `buffer-fields`'s `\G3__`: listed, Intuence Operating System right

- **The case:** `ODD0` is `CreateField (FB, 4, 8, ODD0)`.
- **Results:** `intuence-aml` gives the Integer `int 0xf`, and `acpiexec` gives the Buffer `buf [0f]`.
- **ACPI 6.6 §19.3.5.7, Table 19.7 (pages 1008–1009):** a buffer field no wider than an Integer is treated as an Integer, and otherwise as a Buffer.

### F11. ObjectType of a GenericSerialBus field, `regions-and-fields-read-and-written-thro`'s `\FT2_`: listed, Intuence Operating System right

- **The case:** `SB1` is a field in a GenericSerialBus region (space 9), behind a `Connection`.
- **Results:** `intuence-aml` gives `int 0x5`. `acpiexec` gives `failed`: it reports the field's node unresolved or uninitialized.
- **ACPI 6.6 §19.6.97 and Table 19.36:** ObjectType gives a field's type, FieldUnit (5). That needs no access, and the system's host saw none.
- **ACPICA's cause** is unknown without its source.

### F12. `\_OS`, `predefined-objects`'s `\O4__`: listed, both valid

- **Results:** `intuence-aml` gives `"Intuence Operating System"`, and `acpiexec` gives `"Microsoft Windows NT"`.
- **ACPI 6.6 §5.7.3 (page 428):** `\_OS` evaluates to a string that identifies the operating system. The system's is owner item 315's choice.

### F13. An External's name, `what-reaches-the-host`'s `\EXT0`: listed, resting on no plain text of ACPI 6.6

- **Results:** `intuence-aml` creates no `\EXT0`, so it is `absent`. `acpiexec` lists it as an untyped node of the table's.
- **What ACPI 6.6 says, and leaves open:**
  - **The grammar, §20.2.5.2 (PDF page 1134):** `DefExternal` is one of the `NamedObj` forms, and is encoded as `ExternalOp NameString ObjectType ArgumentCount` (page 1136).
  - **§19.6.46 (pages 1049–1050):** External tells the ASL compiler that the object is declared outside the table, so that no error is raised for it, and the compiler places it in its own namespace. The opcode's information may be used by AML disassemblers.
  - Nothing says whether an interpreter creates a namespace object for it.
- **The two readings:** Intuence Operating System creates no name, and ACPICA creates an untyped one.

## 4. The oracle's own errors in the second run, fixed (not findings)

- **P1. A Processor's type:** `acpiexec` lists "Processor", for which the parser had no code. It now maps to 12. `ObjectType` of a Processor gives 12 on both sides (`sizes-and-types`'s `YB`). Table 19.36 marks 12 reserved in ACPI 6.6.
- **P2. Bank and index fields:** `acpiexec` lists "BankField" and "IndexField". Both now map to 5, FieldUnit, the table's only field type. `ObjectType` of a bank field gives 5 on both sides (`regions-and-fields-read-and-written-thro`'s `FT`).
- **P3. A reference inside a Package** (`buffers-and-packages`'s `\P3__`, whose second element refers to `\DV1_`):
  - **How `acpiexec` shows it:** as an object reference naming the node by its address in the namespace listing.
  - **How the parser reads it now:** as a reference to the node at that address. An address the listing does not hold is the parser's failure, never a pass.
  - **No address** of `acpiexec`'s is kept in this ledger, in a fixture or in other committed text.
- **P4. A BreakPoint** (`control-flow`'s `\F3__` and `what-reaches-the-host`'s `\HE__`):
  - **What happened:** `acpiexec` broke into its debugger and refused the rest of its batch, so neither block could be read.
  - **ACPI 6.6 §19.6.9 (page 1026):** BreakPoint enters the AML debugger, and is a Noop in an interpreter that is not one.
  - **The fix:** The system's host now counts each BreakPoint. An evaluation that reaches one is left out (ruling Q-D), and `write` does not give its name to `acpiexec`.

## 5. Limits

- **`-di` and `-dr`:** `acpiexec` runs with both (ruling Q-A), so it runs no `_STA` or `_INI` at initialization and repairs no method's returned value. The comparison says nothing about ACPICA's repair of predefined names' results.
- **Left out:** an evaluation during which the system's host refused a region access or a table request is left out, and counted beside the compared ones (ruling Q4).
- **BreakPoint:** an evaluation that reaches one is left out too (ruling Q-D).
  - **What could change that:** ACPI 6.6 makes BreakPoint a Noop outside a debugger, so these could be compared once `acpiexec` can run without stopping there. That is not this item.
  - **What a left-out method could hide:** if it changed state that a later name reads, the later comparison would show a disagreement, not hide one. `\F3__` and `\HE__` change nothing.
  - **A method that reads a region before its BreakPoint:** The system's side stops at the refused read and never reaches the BreakPoint, while `acpiexec` emulates the read and breaks. The block is then reported unread, and the job fails: it fails closed. None does today.
- **Timer is never compared.** The system's clock is its host's count, and `acpiexec`'s is the time of day.
  - **What is left out:** each evaluation the oracle's `TIMER` list names, counted as "it read the clock (Timer)" (the ruling on the review's finding 3). Today that is one, `what-reaches-the-host`'s `\H9__`.
  - **Why a list:** The system's interpreter reads its host's clock for its time limit on every load and evaluation, so the host cannot tell a `Timer` apart.
  - **It fails closed:** a result that depends on `Timer` and is not listed differs from run to run, and fails the job. A listed name its block does not hold fails `write`.
  - **What covers Timer instead:** `semantics.rs`'s `every_case_holds`, which checks `H9`'s value lies above 0 and no later than its host's clock. `random.rs` emits Timer, but checks no value of it.
- **What a check evaluates itself:** only the names a `semantics.rs` check reads through its helpers, with no arguments, are recorded and compared. Its own calls with arguments, such as `F0` with 5, 15 and 25, are not.
- **The blocks:** the oracle's own four, and the cases of `intuence-aml`'s `semantics.rs`.
  - **Not `random.rs`'s:** they need `intuence-aml`'s private modules (TASKS item 201).
  - **QEMU's tables** are blocks too since TASKS item 216, with limits of their own (§6).
- **An object longer than `acpiexec`'s debugger can show.** The values of three objects on each of QEMU's two blocks are not compared; only their number of elements is: `\_SB_.PCI0.PRTP`, `\_SB_.PCI0.PRTA` and `\_SB_.PCI0._PRT`, the PCI interrupt routing of QEMU 11.1.3 (the ruling of 2026-12-03).
  - **Why:** the debugger's buffer holds 0x4000 bytes (16,384), and each of these objects needs 0x4418 (17,432). `acpiexec` prints that, and gives no value.
  - **Neither interpreter is wrong,** and no sentence of ACPI 6.6 decides it. ACPICA's interpreter makes the object and reports nothing of it.
  - **The number of elements:** `acpiexec`'s namespace gives 0x80 for `PRTP` and for `PRTA`, and the system's values have 128. `compare` checks both. It gives none for `_PRT`, a method, which returns one of the two, so nothing of what `_PRT` gives is compared but that it gives an object.
  - **It fails closed:** an evaluation is left out only if the oracle's `TOO_LONG` list names it, `acpiexec` printed its two lines for that object, and Intuence Operating System gave a value. Any other is a disagreement, and an entry that is not left out for this fails the comparison.
- **The parser** knows only the forms the control runs showed. Any other form fails the job, or is kept as printed and shown as a disagreement. It is never guessed.

## 6. QEMU's own tables (TASKS item 216)

**What they are.** The ACPI tables QEMU 11.1.3 makes for two of `boot-test`'s machines, with the firmware those boots use. `cargo xtask aml-oracle qemu` boots each machine until the kernel has printed the RSDP's address, stops it, and reads each table out of its memory through QEMU's monitor, one `pmemsave` a table.

- **Where they are found:** as ACPI 6.6 §5.2 has an operating system find them. From the RSDP (§5.2.5.3) to the XSDT, to each table it lists, and from the FADT to the DSDT. Each table's signature, length and checksum are checked, and one that fails refuses the run.
- **What a block is:** the DSDT, then each SSDT in the XSDT's order (§5.2.11). Neither machine has an SSDT, and the job refuses a block that has one until it can load one into `acpiexec`.
- **Where they stay:** under `target/`, on the machine that read them. No table is committed or uploaded. The log holds each table's signature, length and SHA-256.

| | `qemu-two` | `qemu-listed` |
|---|---|---|
| The machine | `boot-test`'s own, two processors | the discovery machine, whose MADT lists 4,096 |
| DSDT | 8,557 bytes, SHA-256 `e0f6c206a5b4d00db6ed3113cbbf1f4a605aa4467981949ddda9a3a2ba033c49` | 496,594 bytes, SHA-256 `ffdb76a0444ee19315d10e9280cbf199240c5c087a255c9429aa93ea42f42b51` |
| The load | agrees | agrees |
| Names made | 260, and all agree | 32,506, and all agree |
| Evaluations | 157 | 183 |
| … compared, and agree | 125 | 145 |
| … left out, as they touched a region | 29 | 35 |
| … values not compared, as `acpiexec`'s debugger cannot show the object (§5) | 3 | 3 |
| … left out for a table or a BreakPoint | 0 | 0 |
| Methods not evaluated, as they take arguments | 32 | 44 |
| Processors' names not evaluated | 0 | 28,114 |

Both DSDTs had these digests on the CI runner and on the development Mac. A disagreement is of one version of QEMU: another version's tables are other blocks.

**The limits.** The comparison does not cover every object of these tables.

- **The evaluations left out for a region** are 29 and 35: every method that reads or writes a hardware register the system's host refuses.
  - They are the interrupt links' `_STA`, `_CRS` and `_DIS` (24 on each), each evaluated processor's `_STA` (2 and 8), `\_SB_.CPUS.CSCN`, `\_SB_.HPET._STA` and `\_GPE._E02`.
  - What `acpiexec`'s emulation of a region answers is not the system's to match (ruling Q4).
  - On these two blocks neither interpreter makes such an evaluation before the others, so none can leave a name in one state there and in another here.
- **Methods that take arguments** are not evaluated: none is invented for them (ruling Q4).
- **The processors:** QEMU makes one object for each processor the MADT lists, of two patterns. The first 255 are `Processor` objects, and the others are `Device` objects. The first four of each form have their names evaluated, which is the two there are on the small machine. Every processor's names are in the namespace's comparison.
- **The evaluations' order:** by path, in 4 and 5 runs of `acpiexec`, each from the block as it loads on both sides. So no evaluation sees what one of another run stored.
- **QEMU's tables only.** They say nothing of a real machine's firmware.
