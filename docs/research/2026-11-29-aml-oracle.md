# Research ledger: the AML interpreter against ACPICA's `acpiexec` (TASKS item 162)

| | |
|---|---|
| Date | Started 2026-11-29 (UTC) with the item's contract; the control runs' findings ruled 2026-11-30, and the fourth run passed the same day. |
| For | TASKS item 162 (owner item 378; ADR-0019, row A19-A3): ACPICA's `acpiexec` as a test oracle for `origins-aml`. The comparison is `cargo xtask aml-oracle compare` (`developer-tools/xtask/src/aml_oracle.rs`), run by CI's job `aml-oracle`. |
| Requires | CLAUDE.md §3 and §4 (approved external test tooling), §16; owner item 378 ("a disagreement is resolved from ACPI 6.6, never by matching ACPICA"); the coordinating session's rulings of 2026-11-29 (Q1 to Q10) and 2026-11-30 (F1 to F3 and Q-A to Q-C on the first control run; F1 to F12, P1 to P4, Q-D and Q-E on the second; F13 and Timer on the third) |
| Oracle | ACPICA release **20260930**, `acpica-unix-20260930.tar.gz` (1,533,616 bytes; SHA-256 `aa18901b92e30749be0edc3081c8d550c61fce4fa37546fc6a65d367a4ae71a5`, GitHub's published digest, which `ci.yml` pins). It was the newest release on 2026-11-29 and again on 2026-11-30. It is built and run on CI's runners only, and never distributed; its licence is the unix archive's BSD-3-Clause or GPL-2.0. |
| Method | `acpiexec`'s output was read in the job's log only, as ruling Q5 allows. No source of ACPICA was read, and nothing of the archive was unpacked or run on a developer's machine. ACPI 6.6 is the owner's local copy, cited by section and PDF page, paraphrased. |
| Rules kept | Each disagreement is a finding, put to the coordinating session with its input and both results, and resolved from ACPI 6.6. An "ORIGINS wrong" finding goes to `origins-aml`'s owner, and nothing here changes `origins-aml`. |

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
  - **None of the 20 is "ORIGINS wrong".**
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

## 3. The findings

Each entry of `LISTED` pins both results exactly, as `compare` prints them.

### F1. `Revision`, in `data`'s and `constants`'s `\C7__`: listed

- **Results:** `origins-aml` gives `int 0x1`, and `acpiexec` gives `int 0x20260930`.
- **ACPI 6.6 §19.6.121 (PDF page 1105):** Revision gives an Integer holding the current revision of the AML interpreter. Each interpreter's own value is correct.
- **The pair changes with either side's revision.** A new release of either changes these entries.

### F2. A Device returned by name: listed, resting on no plain text of ACPI 6.6

- **The cases:**

  | Block | Name | Its body | `origins-aml` | `acpiexec` |
  |---|---|---|---|---|
  | `data` | `\R0__` | `Return (DV0)` | `ref \DV0_` | `failed` |
  | `data` | `\R1__` | `Store (R0 (), Local0); Return (ObjectType (Local0))` | `int 0x6` | `failed` |
  | `load-time-code-and-multi-segment-names` | `\MN1_` | `Return (\_SB.D1)` | `ref \_SB_.D1__` | `failed` |

- **What ACPI 6.6 says, and leaves open:**
  - **§19.6.120 (page 1105):** Return gives back a copy of the object its argument names.
  - **The grammar, §19.2 (page 911) and §20.2.5.3 (page 1138):** Return's argument is a `TermArg => DataRefObject`, which is a DataObject or an ObjectReference (page 1132). A Device named directly is neither.
  - Nothing says whether returning a Device by name gives a reference to it, the Device object, or an error.
- **The two readings:**
  - **ORIGINS':** a reference to the Device. `Store` takes it, and `ObjectType` of it gives 6 (§19.6.97).
  - **ACPICA's:** the Device object itself. Its own `Store` refuses it, saying it needed an Integer, Buffer, String, Package, reference or DDB handle and found a Device (`R1`). So the difference is in the interpreters, not only at the evaluation interface.
- **An open question for `origins-aml`'s owner:** whether the reference reading is intended. Nothing is changed.

### F3. `namespace`'s `\AL0_`, an `Alias` of `\V0__`: the oracle's error, fixed (ruled 2026-11-30)

- **Results:** the oracle listed the alias's type as 0 on ORIGINS' side, and `acpiexec` lists the node as an alias.
- **ACPI 6.6 §19.6.97 (page 1080):** ObjectType of an object reference, such as an Alias produces, gives the base object's type. §19.6.4 (page 1023): an alias refers to its source object and acts exactly as it does.
- **The 0 was the oracle's, not `origins-aml`'s:**
  - the oracle took the type from `Interpreter::object_type`, which gives a node's own object's type;
  - ORIGINS' public interface reports the alias node itself, by design. Its `lookup` stops at an alias at a path's last segment, and only `plain` follows one. A namespace walk that followed aliases would count each target twice. The coordinating session confirmed this in `value.rs` at `9962573e`.
- **The fix:**
  - **In the namespace,** a name `acpiexec` lists as an alias is compared by its presence.
  - **Its type and target are compared inside AML,** by the block's evaluations:
    - of `\AL0_` itself, whose value 5 is no other name's in the block, so it shows the target;
    - of `\OT0_`, `ObjectType (AL0)`.

  In the second run both agreed: the alias gives 5, and `OT0` gives 1 on both sides.

### F4. `data`'s `\R2__`, `Return (RefOf (DV0))`: listed, `acpiexec`'s evaluation-interface limit

- **Results:** `origins-aml` gives `ref \DV0_`, and `acpiexec` gives `failed`.
- **Why `acpiexec` fails:** its evaluate says it cannot convert a reference made by RefOf to an external object. Inside a Package it shows one (§4, P3).
- **ACPI 6.6 §19.6.120:** Return's argument can be any valid object or reference.
- **Ruling:** ORIGINS right.

### F5. A Device concatenated, `concatenation`'s `\K5__` and `\K6__`: listed, ORIGINS right

- **The cases:** `Concatenate ("x", DVX)` and `Concatenate (DVX, "y")`, where `DVX` is a Device.
- **Results:** `origins-aml` gives `"x[Device]"` and `"[Device]y"`, and `acpiexec` gives `"x[Device Object]"` and `"[Device Object]y"`.
- **ACPI 6.6 §19.6.12 and Table 19.31 (pages 1027–1028):** an object of another type is concatenated as a string naming its type, and a Device's is "[Device]".

### F6. ConcatenateResTemplate's end tag, `concatenation`'s `\K7__` and `\K9__`: listed, both valid

- **The cases:**
  - **`K7`:** a template with an IRQ descriptor and an end tag, then one with an I/O descriptor and an end tag. The results differ only in the new end tag's checksum byte: `origins-aml` gives 0x01, and `acpiexec` gives 0x00.
  - **`K9`:** two empty buffers. `origins-aml` gives `79 87`, and `acpiexec` gives `79 00`.
- **ACPI 6.6:**
  - **§19.6.13 (page 1029):** a new end tag and checksum are appended.
  - **§6.4.2.9 (page 504):** the checksum makes the bytes sum to zero, and a zero checksum is treated as one that succeeded.
- **The two sides:** ORIGINS computes the checksum, and both its sums are zero. ACPICA writes zero.

### F7. A Store into `DerefOf`, `references`'s `\RA__`: listed, ORIGINS right, by the grammar

- **The case:** `Store (1, DerefOf (RefOf (IR0))); Return (IR0)`.
- **Results:** `origins-aml` gives `int 0x1`. `acpiexec` gives `failed`: its Store needed a reference as its target and found an Integer.
- **The grammar decides:** Store's target is a SuperName, `SuperName := SimpleName | DebugObj | ReferenceTypeOpcode`, and `ReferenceTypeOpcode := DefRefOf | DefDerefOf | DefIndex | UserTermObj` (§20.2.2, page 1132; §20.2.5.4, page 1139).
- **§19.6.30 (page 1035)** describes DerefOf as a source only: it gives the object its reference refers to. So ORIGINS stores into `IR0`.

### F8. SizeOf of an Integer, `sizes-and-types`'s `\S4__`: listed, ORIGINS right

- **Results:** `origins-aml` gives `failed`, and `acpiexec` gives `int 0x8`.
- **ACPI 6.6 §19.6.126 (page 1107):** SizeOf's argument must be a Buffer, String or Package, or a reference to one, and other data types cause a fatal run-time error.

### F9. ObjectType of `\_SB`, `sizes-and-types`'s `\YG__`: listed, ORIGINS right

- **Results:** `origins-aml` gives `int 0x0`, and `acpiexec` gives `int 0x6`.
- **ACPI 6.6 §19.6.97 (page 1080):** a typeless object such as a predefined scope name, `\_SB` among them, gives type 0.

### F10. An 8-bit CreateField field read, `buffer-fields`'s `\G3__`: listed, ORIGINS right

- **The case:** `ODD0` is `CreateField (FB, 4, 8, ODD0)`.
- **Results:** `origins-aml` gives the Integer `int 0xf`, and `acpiexec` gives the Buffer `buf [0f]`.
- **ACPI 6.6 §19.3.5.7, Table 19.7 (pages 1008–1009):** a buffer field no wider than an Integer is treated as an Integer, and otherwise as a Buffer.

### F11. ObjectType of a GenericSerialBus field, `regions-and-fields-read-and-written-thro`'s `\FT2_`: listed, ORIGINS right

- **The case:** `SB1` is a field in a GenericSerialBus region (space 9), behind a `Connection`.
- **Results:** `origins-aml` gives `int 0x5`. `acpiexec` gives `failed`: it reports the field's node unresolved or uninitialized.
- **ACPI 6.6 §19.6.97 and Table 19.36:** ObjectType gives a field's type, FieldUnit (5). That needs no access, and ORIGINS' host saw none.
- **ACPICA's cause** is unknown without its source.

### F12. `\_OS`, `predefined-objects`'s `\O4__`: listed, both valid

- **Results:** `origins-aml` gives `"ORIGINS OS"`, and `acpiexec` gives `"Microsoft Windows NT"`.
- **ACPI 6.6 §5.7.3 (page 428):** `\_OS` evaluates to a string that identifies the operating system. ORIGINS' is owner item 315's choice.

### F13. An External's name, `what-reaches-the-host`'s `\EXT0`: listed, resting on no plain text of ACPI 6.6

- **Results:** `origins-aml` creates no `\EXT0`, so it is `absent`. `acpiexec` lists it as an untyped node of the table's.
- **What ACPI 6.6 says, and leaves open:**
  - **The grammar, §20.2.5.2 (PDF page 1134):** `DefExternal` is one of the `NamedObj` forms, and is encoded as `ExternalOp NameString ObjectType ArgumentCount` (page 1136).
  - **§19.6.46 (pages 1049–1050):** External tells the ASL compiler that the object is declared outside the table, so that no error is raised for it, and the compiler places it in its own namespace. The opcode's information may be used by AML disassemblers.
  - Nothing says whether an interpreter creates a namespace object for it.
- **The two readings:** ORIGINS creates no name, and ACPICA creates an untyped one.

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
  - **The fix:** ORIGINS' host now counts each BreakPoint. An evaluation that reaches one is left out (ruling Q-D), and `write` does not give its name to `acpiexec`.

## 5. Limits

- **`-di` and `-dr`:** `acpiexec` runs with both (ruling Q-A), so it runs no `_STA` or `_INI` at initialization and repairs no method's returned value. The comparison says nothing about ACPICA's repair of predefined names' results.
- **Left out:** an evaluation during which ORIGINS' host refused a region access or a table request is left out, and counted beside the compared ones (ruling Q4).
- **BreakPoint:** an evaluation that reaches one is left out too (ruling Q-D).
  - **What could change that:** ACPI 6.6 makes BreakPoint a Noop outside a debugger, so these could be compared once `acpiexec` can run without stopping there. That is not this item.
  - **What a left-out method could hide:** if it changed state that a later name reads, the later comparison would show a disagreement, not hide one. `\F3__` and `\HE__` change nothing.
  - **A method that reads a region before its BreakPoint:** ORIGINS' side stops at the refused read and never reaches the BreakPoint, while `acpiexec` emulates the read and breaks. The block is then reported unread, and the job fails: it fails closed. None does today.
- **Timer is never compared.** ORIGINS' clock is its host's count, and `acpiexec`'s is the time of day.
  - **What is left out:** each evaluation the oracle's `TIMER` list names, counted as "it read the clock (Timer)" (the ruling on the review's finding 3). Today that is one, `what-reaches-the-host`'s `\H9__`.
  - **Why a list:** ORIGINS' interpreter reads its host's clock for its time limit on every load and evaluation, so the host cannot tell a `Timer` apart.
  - **It fails closed:** a result that depends on `Timer` and is not listed differs from run to run, and fails the job. A listed name its block does not hold fails `write`.
  - **What covers Timer instead:** `semantics.rs`'s `every_case_holds`, which checks `H9`'s value lies above 0 and no later than its host's clock. `random.rs` emits Timer, but checks no value of it.
- **What a check evaluates itself:** only the names a `semantics.rs` check reads through its helpers, with no arguments, are recorded and compared. Its own calls with arguments, such as `F0` with 5, 15 and 25, are not.
- **The blocks:** the oracle's own four, and the cases of `origins-aml`'s `semantics.rs`.
  - **Not `random.rs`'s:** they need `origins-aml`'s private modules (TASKS item 201).
  - **Not QEMU's tables:** a second step of their own (ruling Q1 (b)).
- **The parser** knows only the forms the control runs showed. Any other form fails the job, or is kept as printed and shown as a disagreement. It is never guessed.
