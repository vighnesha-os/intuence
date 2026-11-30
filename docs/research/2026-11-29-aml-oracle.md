# Research ledger: the AML interpreter against ACPICA's `acpiexec` (TASKS item 162)

| | |
|---|---|
| Date | Started 2026-11-29 (UTC) with the item's contract; the control run's findings ruled 2026-11-30. |
| For | TASKS item 162 (owner item 378; ADR-0019, row A19-A3): ACPICA's `acpiexec` as a test oracle for `origin-aml`. The comparison is `cargo xtask aml-oracle compare` (`developer-tools/xtask/src/aml_oracle.rs`), run by CI's job `aml-oracle`. |
| Requires | CLAUDE.md §3 and §4 (approved external test tooling), §16; owner item 378 ("a disagreement is resolved from ACPI 6.6, never by matching ACPICA"); the coordinating session's rulings of 2026-11-29 (Q1 to Q10) and 2026-11-30 (F1 to F3, Q-A to Q-C) |
| Oracle | ACPICA release **20260930**, `acpica-unix-20260930.tar.gz` (1,533,616 bytes; SHA-256 `aa18901b92e30749be0edc3081c8d550c61fce4fa37546fc6a65d367a4ae71a5`, GitHub's published digest, which `ci.yml` pins). It was the newest release on 2026-11-29 and again on 2026-11-30. It is built and run on CI's runners only, and never distributed; its licence is the unix archive's BSD-3-Clause or GPL-2.0. |
| Method | `acpiexec`'s output was read in the job's log only, as ruling Q5 allows. No source of ACPICA was read, and nothing of the archive was unpacked or run on a developer's machine. ACPI 6.6 is the owner's local copy, cited by section and PDF page, paraphrased. |
| Rules kept | Each disagreement is a finding, put to the coordinating session with its input and both results, and resolved from ACPI 6.6. An "Origin wrong" finding goes to `origin-aml`'s owner, and nothing here changes `origin-aml`. |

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

## 3. The findings

### F1. `data`'s `\C7__`, which returns `Revision`: listed

- **Results:** `origin-aml` gives `int 0x1`, and `acpiexec` gives `int 0x20260930`.
- **ACPI 6.6 §19.6.121 (PDF page 1105):** Revision gives an Integer holding the current revision of the AML interpreter. Each interpreter's own value is correct.
- **The pair changes with either side's revision.** A new release of either changes this entry.

### F2. `data`'s `\R0__`, which is `Return (DV0)` of a Device: not yet ruled

- **Results:** `origin-aml` gives a reference to `\DV0_`, and `acpiexec`'s evaluate reports a failure.
- **ACPI 6.6 does not settle it plainly:**
  - **§19.6.120 (page 1105):** Return gives back a copy of the object its argument names.
  - **The grammar, §19.2 (page 911) and §20.2.5.3 (page 1138):** Return's argument is a `TermArg => DataRefObject`, which is a DataObject or an ObjectReference (page 1132). A Device named directly is neither.
- **Why `acpiexec` fails is unknown,** without its source.
- **Two probes in the same block:**
  - `\R1__` gives ObjectType of what `R0` returns (§19.6.97);
  - `\R2__` gives `RefOf (DV0)`.

  On Origin's side these give 6 and a reference to `\DV0_`. The ruling waits for the second control run. If `R0` is then listed, its entry says it rests on no plain text of ACPI 6.6.

### F3. `namespace`'s `\AL0_`, an `Alias` of `\V0__`: the oracle's error, fixed (ruled 2026-11-30)

- **Results:** the oracle listed the alias's type as 0 on Origin's side, and `acpiexec` lists the node as an alias.
- **ACPI 6.6 §19.6.97 (page 1080):** ObjectType of an object reference, such as an Alias produces, gives the base object's type. §19.6.4 (page 1023): an alias refers to its source object and acts exactly as it does.
- **The 0 was the oracle's, not `origin-aml`'s:**
  - the oracle took the type from `Interpreter::object_type`, which gives a node's own object's type;
  - Origin's public interface reports the alias node itself, by design. Its `lookup` stops at an alias at a path's last segment, and only `plain` follows one. A namespace walk that followed aliases would count each target twice. The coordinating session confirmed this in `value.rs` at `9962573e`.
- **The fix:**
  - **In the namespace,** a name `acpiexec` lists as an alias is compared by its presence.
  - **Its type and target are compared inside AML,** by the block's evaluations:
    - of `\AL0_` itself, whose value 5 is no other name's in the block, so it shows the target;
    - of `\OT0_`, `ObjectType (AL0)`, which `origin-aml` gives as 1.

  If Origin's side gave 0 there, it would be an "Origin wrong" finding for `origin-aml`'s owner.

## 4. Limits

- **`-di` and `-dr`:** `acpiexec` runs with both (ruling Q-A), so it runs no `_STA` or `_INI` at initialization and repairs no method's returned value. The comparison says nothing about ACPICA's repair of predefined names' results.
- **Left out:** an evaluation during which Origin's host refused a region access or a table request is left out, and counted beside the compared ones (ruling Q4).
- **The blocks:** the oracle's own four, and the cases of `origin-aml`'s `semantics.rs`.
  - **Not `random.rs`'s:** they need `origin-aml`'s private modules (TASKS item 201).
  - **Not QEMU's tables:** a second step of their own (ruling Q1 (b)).
- **The parser** knows only the forms the control run showed. Any other form fails the job, or is kept as printed and shown as a disagreement. It is never guessed.
