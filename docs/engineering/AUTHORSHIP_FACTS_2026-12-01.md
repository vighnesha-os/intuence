# Facts for the authorship statement, 2026-12-01

| | |
|---|---|
| Task | TASKS item 233 |
| Compiled | 2026-12-01, by an AI session, from `main` at `c4868dd7` |
| Review | No person has checked these facts |
| Published | On the owner's word, 2026-12-01. The Founder session reports that it asked "Publish the CTO's authorship facts in the public repository?". The owner's answer, read in that session's transcript, was "Yes, publish" |
| What ran | Only the commands named below. Nothing was built |

**Corrected on 2026-12-03:** sections 3 and 4 were incomplete. See "Corrections" at the end.

This is an engineering record of facts about who and what wrote this repository. It lists the weak points as they are. The statement on authorship is written from it, by someone else: it is [`docs/AUTHORSHIP.md`](../AUTHORSHIP.md), signed by the owner on 2026-12-03.

## 1. Commits

| Fact | Figure | Command or file |
|---|---|---|
| Commits on `main` | 2,658, from 2026-11-07 to 2026-12-01 | `git rev-list --count origin/main` |
| Ordinary commits and merges | 2,229 and 429 | the same, with `--no-merges` and `--merges` |
| Commits with a `Co-Authored-By` line naming Claude | 2,522: 2,201 of the 2,229 ordinary commits (98.7%) and 321 of the 429 merges | `git log origin/main --format=%B`, matched on `^Co-Authored-By:` with "Claude" or "anthropic" |
| The names in those lines | Claude Opus 5.5 (2,044), Claude (261), Claude Fable 5.2 (154), Claude Opus 4.8 (63) | the same |
| Commits with a `Signed-off-by` line | 4, listed below | the same, matched on `^Signed-off-by:` |
| Commit authors | Every commit is authored under the owner's account, in three spellings of its name. No commit names another human author | `git log origin/main --format=%an` |

**The 28 ordinary commits with no AI co-author line:**

- 1 is the initial commit (2026-11-07).
- 12 are the public file index and its workflow (2026-11-24). The provenance record says another AI tool wrote it: "Codex, original host-side Python" (`docs/engineering/SOURCE_PROVENANCE.md`, "Public source and documentation index (2026-11-24)"). So these are AI-written commits that carry no AI co-author line.
- 11 are the logo, its image files and the README banner (2026-11-24 to 2026-11-28).
- 2 name the maintainer in the documents (2026-11-25).
- 1 labels the CI workflow (2026-11-24).
- 1 adds `CODE_OF_CONDUCT.md`, the Contributor Covenant 2.1 (owner item 372).

For the last 15 I found no statement of who wrote them. I did not search every record.

**Added on 2026-12-03, from the owner's signed statement ([`docs/AUTHORSHIP.md`](../AUTHORSHIP.md)):** the four logo and banner commits of 2026-11-28 were made with ChatGPT, and ChatGPT was used for some of the other 12 commits without an AI line (the rest of these 15, and the initial commit). The records do not show which of them.

**The four commits with a `Signed-off-by` line:**

| Commit | Date | AI co-author line | What it changes |
|---|---|---|---|
| `e515ff09` | 2026-11-28 | No | The README's logo |
| `ad36171b` | 2026-11-28 | No | The README's banner |
| `6a13c4fa` | 2026-11-28 | No | The README's banner |
| `68f2aa43` | 2026-11-28 | No | The logo's proportions |

- Each sign-off names a person. The commits do not say whether a person or a tool wrote them.
- All four reached `main` with pull request 88 (`f15329ea`, 2026-11-30 15:21 UTC).
- Decision item 415 says no agent adds a `Signed-off-by` line for a person. Its record reached `main` later the same day, with pull request 94 (`abb61a54`, 18:11 UTC). The four commits are dated two days before that, so none was added after the item.
- The sheet's note under item 415 says "no commit on `main` carries a `Signed-off-by` line" (`docs/engineering/OWNER_DECISIONS.md`). That was not true of `main` when the note was merged: these four were already there. The note needs correcting.

**What the provenance record says of the code:** "Every crate's authors are Claude Code sessions, an AI, working on the development Mac. They committed under the owner's account, and the narrative names no other author." (`SOURCE_PROVENANCE.md`, line 25)

## 2. The gates

Each runs in `cargo xtask check`. The descriptions are from each gate's own source comments.

| Rule | Gate | Where | What it checks |
|---|---|---|---|
| `unsafe` only in listed files (CLAUDE.md §13) | `unsafe-gate` | `developer-tools/xtask/src/unsafety.rs` | Only the files on its two lists may hold `unsafe`: 25 files of the kernel's privileged framework (16,131 code lines, 391 lines with `unsafe`), and 7 files of the user-mode runtime and test programs (478 code lines, 79 lines with `unsafe`) |
| No third-party code in what ships (§5) | `dependency_check` | `developer-tools/xtask/src/main.rs` | The root `Cargo.lock` holds only this workspace's packages. The one third-party set is the host-only Loom workspace, checked by source and checksum |
| No Linux API (§11) | `cfg-lint` | `developer-tools/xtask/src/targetcfg.rs` | Code may not ask the compiler whether its target is Linux or Unix |
| A provenance row for every crate (§6) | `provenance-gate` | `developer-tools/xtask/src/provenance.rs` | The table has a row for each crate, with §6's eleven fields. It does not read the narrative entries, and it cannot check that a row is true |
| No specification files in the tree (§17) | `document-gate` | `developer-tools/xtask/src/documents.rs` | No document such as a PDF is tracked or was ever committed |

**No gate checks that code is original.** That rule rests on the split between reading and writing (§3), the provenance record, and similarity checks.

## 3. Similarity checks

Two exist.

1. **`docs/engineering/SIMILARITY_T63_B5_2026-11-19.md`.**
   - Covered: step B5 of the AML interpreter, 25 files with 4,973 lines added and 406 removed.
   - Against: the 48 ACPICA source files read for TASKS item 64 (release 20260930, under its BSD-3-Clause option).
   - Checked by: an AI session that read those files and writes no project code.
   - Result, in its words: "No similarity to fix in any of the 25 files."
   - Signed off by the owner on 2026-11-19, on the coordinating session's summary of the report (its "Sign-off" section).
   - Its own stated limits: matching C against Rust is weak; the writer is a model trained on public code; only those 48 files were compared.
2. **A check with no file of its own,** for the test-only crate `origin-test-reserved-memory`: "an independent AI reviewer's similarity check, which found nothing carried over", accepted by the owner as decision item 292 (the provenance table's row for that crate).

Nothing else has been checked. TASKS item 224, numbered on 2026-12-01, is the wider check, starting with the IOMMU code. It has not started.

## 4. Reference sources read, and the split rule

The rule that the session which reads reference code does not write the code is CLAUDE.md §3 (decision items 91 to 93), in revision 7.3 of 2026-11-10.

These are from the last column of the provenance table. It has 35 rows, and 27 list no reference.

**Read before the rule (2026-11-08 and 2026-11-09):**

| Crate | What was read | Licence, as recorded |
|---|---|---|
| `framekernel` | QEMU 11.1.0 `hw/rtc/mc146818rtc.c` and `hw/timer/i8254.c`, to explain two clock proofs. QEMU v11.1.0 `hw/i386/intel_iommu.c`, `acpi-build.c`, `hw/intc/ioapic.c` and `hw/i386/amd_iommu.c`, "to learn what the emulator implements and why a source-ID check is skipped" | "Not recorded for any of them: the licence; for most, the commit and the date" |
| `origin-boot-uefi`, `origin-boot-info` | EDK II `GraphicsOutput.h`, `UefiSpec.h` and `UefiMultiPhase.h` | "Not recorded: the licence, and master's commit" |
| `origin-sync` | Loom 0.7.2's source, to say what its model leaves unproved | MIT |

The `framekernel` row also lists, without dates in the cell: a comment in EDK II's OVMF; two Linux mailing-list threads and Linux commit `c8c40767` with its discussion, "for reasoning only"; and QEMU v11.1.3 `target/i386/cpu.c` and QEMU 11.1.0 `hw/i386/x86-common.c` and `hw/intc/apic.c`, "per their ledgers".

**Read after the rule:**

| Crate | What was read | Was the split kept? |
|---|---|---|
| `origin-test-reserved-memory` (test only, never shipped) | QEMU `hw/i386/acpi-build.c` at tag `v11.1.3`, GPL-2.0-or-later, on 2026-11-12 | No: "the same session wrote this crate". The AI similarity check above stands in for it (owner item 292) |
| `origin-aml` | ACPICA release 20260930, BSD-3-Clause option, on 2026-11-19 | Yes: read by TASKS item 64's session, which writes no project code |

**Two points for the statement:**

- QEMU is recorded as GPL-2.0-or-later where its licence is recorded at all. For the readings of 2026-11-08 the licence is one of the missing fields.
- The table does not say which session made the readings of 2026-11-08. The CEO's report of 2026-11-26 says code-writing sessions did. I did not read the narrative entries to check.

## 5. Review

The table's code-review column reads "No person" in all 35 rows. Every review so far is by an AI session.

## Not verified

- I read the provenance table and the top of the file, not its 7,556 lines of narrative entries.
- The co-author counts match a pattern in commit messages. A commit written with AI help and no such line is not counted, as the 12 public-index commits show.
- I did not look for who made the logo, or who wrote the other 14 commits listed above.
- I did not run any gate. Their descriptions are from their source comments.

## Corrections, 2026-12-03

Found by the sweep for TASKS item 224 (its entry in `docs/engineering/TASKS.md`), which searched every tracked text file and not only the provenance table this record was made from. Made by the same AI session; no person has checked them.

1. **Section 4 listed fewer reference files than were read.** The provenance table's rows do not carry these, though the research ledgers do:
   - nine more QEMU files: `amd_iommu.h`, `x86-iommu.c`, `virtio-bus.c`, `virtio.c`, `acpi-common.c`, `target/i386/cpu.h`, `include/hw/i386/topology.h`, `pci.c` and `pcie.c`, all in ledgers dated 2026-11-08;
   - two Linux files, `arch/x86/include/asm/intel-family.h` and `arch/x86/kernel/cpu/amd.c`, read on 2026-11-10 for processor numbers. The ledger that records it says nothing from them is used;
   - one file of a third-party Rust crate, `linux-support`'s `Command.rs`, read on docs.rs for what the PCI Command register does. crates.io gives the crate's licence as AGPL-3.0;
   - two EDK II changes of 2017 about bus mastering.
2. **Section 3's second check does have a written report:** the section "The similarity check (§3, §6)" of `docs/engineering/REVIEW_T40_2026-11-13.md`.
3. **The Linux commit `c8c40767`** is about the 8254 timer. The two mailing-list threads are about bus mastering at boot.

4. **One more QEMU header was most likely read and not recorded:** `hw/i386/intel_iommu_internal.h`. Check 1 of TASKS item 224 says why. *(Withdrawn the same day: point 5 below.)*

**Since then, the same day:** every file named in section 4 and in this section that could be identified was compared with this project's code, in six checks (TASKS item 224). No copied code was found in the files compared. The six reports are `SIMILARITY_IOMMU`, `SIMILARITY_INTERRUPTS_CPU`, `SIMILARITY_CLOCKS`, `SIMILARITY_BUS_MASTERING`, `SIMILARITY_LOADER` and `SIMILARITY_LOOM`, each dated 2026-12-03. An AI session made them. The owner read and signed them on 2026-12-03, and no person has repeated the comparisons.

### Corrections from the session logs, 2026-12-03

The points above came from searching the repository. Later the same day, the logs that Claude Code keeps of every session on the development Mac were searched too (TASKS item 224, "Open again"). By the same AI session. No person has checked these points either.

5. **Point 4 is withdrawn.** No logged call opened `intel_iommu_internal.h`. The values that only that header defines are in the session's own notes at 05:05 UTC on 2026-11-08, and in nothing it had received by then. So they came from what the AI model already knew. **That is not evidence of independent work:** the model was trained on public code, which likely includes QEMU.
6. **`SIMILARITY_IOMMU_2026-12-03.md` says the same in three places,** and the owner signed it, so its text stays as it was signed. Its header table and its section "The two headers" say that the header was "most likely read", and that the evidence "supports the first" explanation. They also say that the test constants "could not" have been recalled. That was too strong, and this point replaces it. What the report says about the code, the two lists and their correction stands.
7. **36 of QEMU's code files were opened,** by the sessions that wrote project code or by an agent reading for one of them, all first opened on 2026-11-08. Section 4 and point 1 together name 18. By the files' own licence lines:

   | Licence | Files |
   |---|--:|
   | GPL, version 2, or version 2 or later | 17 |
   | LGPL, version 2 or later, or version 2.1 or later | 7 |
   | MIT | 10 |
   | No licence line in the file (`include/hw/pci/pci_device.h`) | 1 |
   | Not compared, so its licence line was not read (`hw/i386/trace-events`, searched for event names only) | 1 |

8. **Eight checks have now been made, in seven reports.** Check 8 compared the 17 files that were missing. Check 7 compared Asterinas's framework, which no log shows as opened; the owner chose to have it made (owner item 458). Both are in `SIMILARITY_QEMU_REST_AND_ASTERINAS_2026-12-03.md`. No copied code was found. The closest resemblance, to Asterinas, is how a request to flush the TLB is packed into one word. *(The owner signed that report the same day.)*
9. **`docs/AUTHORSHIP.md` repeats points 4 and 7's old figures:** "18 files", "most likely read", and "six comparisons". The owner signed it, so it changes only with their signature. A corrected text is drafted for them. *(Signed the same day: "I read, I sign".)*
10. **Section 4 names three EDK II headers. The records name five, and a build file.** `docs/research/2026-11-10-kernel-random-numbers.md` §12 lists `MdePkg/Include/Protocol/Rng.h`, `MdePkg/Include/Guid/Rng.h` and `OvmfPkg/Include/Dsc/OvmfRngComponents.dsc.inc` (BSD-2-Clause-Patent), read on 2026-11-10 by a session that then wrote project code. The headers describe the firmware's random-number protocol. No Rust file on `main` or in batch 15 names that protocol, so they were not compared. The check belongs to TASKS item 18c, when the call is written.
