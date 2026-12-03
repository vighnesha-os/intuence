# Similarity check 5: the loader and the boot info, against the three EDK II headers read for them (2026-12-03)

| | |
|---|---|
| Required by | CLAUDE.md §3 and §6; TASKS item 224, check 5 |
| Checked | On `main` at `742b3759`: all 21 source files of `boot/uefi` and `boot/info` (14,246 lines). Also the first published versions of `uefi.rs`, `protocols.rs`, `memmap.rs` and `framebuffer.rs` (`87f50fd9`, `6a9c6a7e` and `06022d51`, 2026-11-07 and 2026-11-08) |
| Against | EDK II's `MdePkg/Include/Protocol/GraphicsOutput.h`, `MdePkg/Include/Uefi/UefiSpec.h` and `UefiMultiPhase.h`, as each stood on the day it was read (last changed at `7835e580`, `33663d6d` and `21e021ff`). 2,817 lines |
| Checked by | The CTO session, an AI. It writes no project code, now or later. **The owner has read this report and signed it. No person has repeated the comparison** |
| The download | Allowed by the owner on 2026-12-03; `SIMILARITY_IOMMU_2026-12-03.md` has the details |
| Result | **No copied code or wording was found in the files compared.** Both describe the same binary interface, so the names, values and order of its fields are the same by necessity. For the graphics protocol, the records say those came from the header ("Control") |
| Sign-off | **Signed by the owner on 2026-12-03,** once for checks 1 to 6 together: "Read them, I sign". The last section says what that means and what it does not |

The limits are those of check 1's report. One more matters here: **for an interface, this check can say little about layouts.** UEFI fixes each structure's fields, their order and their values, and its names are the specification's. Two independent descriptions must agree on all of that, and so would a copy. What can differ is the wording, what is left out, and how it is grouped.

## Control

Two comments of `GraphicsOutput.h` were planted in the project's form. They share 25 runs of eight words with the header. The loader's own files share none.

**Why there is one control and not four.** The task's contract asks for a reference function planted in four forms: as it is, with its names changed, with its parts reordered, and translated closely into Rust. The three headers declare an interface. They hold no function to plant in any of those forms, so only their wording could be.

**What that leaves untested.** No control shows that a structure or a list of values translated closely from a header would be caught, and none could: a close translation and an independent description of the same UEFI structure have the same fields, order and values. The paragraph on layouts, above, says why. So this check speaks to wording and to code, and not to where the layouts came from.

**For the layouts, the records say this.** UEFI's page on the graphics protocol could not be opened on 2026-11-08, so `GraphicsOutput.h` supplied that protocol's identifier, its field order and its pixel formats, and the boot under OVMF then confirmed them (`origin-boot-uefi`'s row in `SOURCE_PROVENANCE.md`; `docs/research/2026-11-08-early-console.md`). Two memory-attribute values were checked against `UefiSpec.h` for the same reason. These are facts of the interface that EDK II's header states, taken from it knowingly and recorded at the time. The headers' licence is BSD-2-Clause-Patent.

## What the aids found

- **Comments and messages:** no run of six words or more is shared, and seven of five words. Four are names of UEFI protocols. Three are short phrases: "physical address of the first", and "the active console input device" with its output twin, which is how UEFI's own text describes those two handles.
- **Code runs of eight words:** one, in 36,673. It is the last eight bytes of the graphics protocol's identifier, which is the protocol's identity.
- **Names of two words or more in both:** 55. They are the specification's names in Rust's style, such as `get_memory_map` for `GetMemoryMap`.
- **The first published versions** share no run of six words, and no code run.

## Where the two differ

- **The loader declares only what it uses.** Its boot-services table stops at the last member it needs, and groups the members it never calls into arrays; EDK II's header gives each one a type and a page of comments.
- **Its comments are a line each.** They name the specification's member and, where it matters, what the loader does with it.
- **It knows two of the memory attributes,** for specific-purpose and hot-pluggable memory, which the records say were confirmed against this header. The values are the specification's.
- **The pixel formats become colour masks** in `framebuffer.rs`, which has no counterpart in the headers.

## Licences, read from the files

All three say BSD-2-Clause-Patent.

## The downloaded files

The three files, joined in the order of their names in the scratch folder, have the SHA-256 `5d49a8e0a31d5f6693d9ac0c309dc45342a2a4aeabe2a4211ac2634629228d2e`. They, the planted control and the copies of the first versions are deleted. This report quotes three phrases of five words from comments, and no code.

## Sign-off (CLAUDE.md §3, decision item 121)

| | |
|---|---|
| Checked by | The CTO session (an AI that writes no project code), 2026-12-03 |
| Signed off by a person | The owner, 2026-12-03, in the coordinating session. Asked "After reading them, do you sign the six similarity reports in PR 118?", the owner answered "Read them, I sign" |
| What was signed | The six reports as they stood at commit `eec7f5c1`. Since then only the lines about the signature have changed |
| What the signature means | The owner has read the reports and accepts them as the project's check |
| What it does not mean | It does not say that the code is proven original, and it is not a legal opinion. It is not a review of the code: no person has made one |
| What the owner was told first | `SIMILARITY_IOMMU_2026-12-03.md` has the list, for all six reports |
