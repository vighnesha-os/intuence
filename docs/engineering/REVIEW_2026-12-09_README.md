# The whole repository read by the project's own AI sessions (TASKS item 287)

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

Owner item 487 gave the one ultrareview run to the root of trust and the rest of the repository to the project's own sessions. TASKS item 287 is the contract. **Every finding here is AI sessions' work. No person has reviewed any of it.**

| Area | What | State | Record |
|---|---|---|---|
| A | The privileged core: `framekernel/frame`, `paging`, `syscalls` and the scheduler | First pass read on 2026-12-11 at `4f1fe3c3`, except about 30,000 lines the record names. A second pass was still running when this was written | [REVIEW_2026-12-09_A.md](REVIEW_2026-12-09_A.md) |
| E | The kernel's drivers and parsers in `framekernel/src` | Two passes read on 2026-12-11 at `4f1fe3c3`, except what the record names | [REVIEW_2026-12-09_E.md](REVIEW_2026-12-09_E.md) |
| C | The SDK, services, `xtask`'s gates, VIDL, the alpha package, tests and CI | Two passes read on 2026-12-11 at `4f1fe3c3`; what is still unread is named in the record | [REVIEW_2026-12-09_C.md](REVIEW_2026-12-09_C.md) |
| B | Boot and the formats | Not started. Its findings on either native-format parser or the N-version corpus stay outside the repository until every clean-room task has ended (condition C1). The ultrareview run on the root of trust (draft PR 287, 2026-12-07) found one nit, kept the same way | — |
| D | Designs and documents against the code | Not started | — |

**Who read A, E and C.** Cloud threads in the owner's Claude Project, each with first readers and second readers that tried to refute every finding. The threads cannot message a local session, so the Founder session copied their files from the previews on 2026-12-11. The coordinating session read the findings against the pinned commit and numbered them, as each record's last sections say, including what it did not read.

**What is left.** Whether the cloud threads read the rest of A, C and E is the Founder session's to put to the owner (its ruling 8 of 2026-12-11).

## The numbers (the Founder session's rulings of 2026-12-11, owner item 440)

| TASKS | Findings | Severity | Owner | When |
|---|---|---|---|---|
| 305 | A-1: TF set with `popfq`, then `syscall`, halts the processor (corrected the same day: MOV SS plays no part) | High | Lane A | After items 261 and 264. Before any build that runs a program not built from this repository, and before the first real machine. It does not hold the alpha |
| 22 | C287-C27 and E-28: overflow checks in the kernel's and loader's release builds, as CLAUDE.md §14 requires | Info (the ADR over-claimed) | Lane A | Right after item 305, its cost measured under ADR-0018 first. It does not hold the alpha |
| 306 | C287-C1: the package test's path lists | Low | Lane C | After item 303, before the alpha if lane C is free |
| 317 | C287-C5 and C287-C14: two gaps that let a bad change through CI today | Low | Lane C | Right after item 306, before the alpha if lane C is free |
| 314 | C287-C3: the merge rule's judge holds its own job list | Low | Lane C | After item 317 |
| 315 | C287-C4: `cargo-fuzz` pinned like `cargo-deny`, or a ruling like R143-13 | Info to Low | Lane C | After item 314 |
| 307 | C287-C2: the PS/2 decoder's fuzz target (ADR-0022 KB11) and control C289-3 | Low to Medium | Lane D | After item 302 and QA's sixth report |
| 319 | C287-C6 and C287-C10: signature controls that cannot fail where it matters | Low | Lane D | After item 307 |
| 320 | C287-C9: the loader's fuzz path never judges what `verify` accepts | Low | A lane on neither side of the clean room; never lane D | When one is free |
| 308 | A-4: firmware addresses bounded to the direct map | Medium | Lane A | After the alpha, first |
| 311 | A-3: VT-d without interrupt remapping. Decided the same day: a dated note under owner item 9 | Medium | Lane A | After item 308 |
| 318 | E-18: more than four I/O APICs, no keyboard, and the boot passes | Medium for the Server edition | Lane A | After item 311 |
| 309 | A-2: the tick charge, with ADR-0020 S12 and S14 in view | Medium | Lane A | After item 318 |
| 310 | A-5: the VT-d invalidation queue | Medium (latent) | Lane A | After item 309 |
| 312 | E-2: the planted loss can become "no checksum" | Medium (false failure) | Lane A | After the alpha, unless QA meets it first |
| 313 | E-1 and E-3: the secure attention key after a lost byte or a resync | Medium and low | Lane B, with the Founder session, which decided ADR-0022 | After the alpha |
| 316 | A-6 (a records fix and a check), A-7, A-9 to A-15; E-4 to E-17, E-21; the first pass's info and latent items of A and E | Low to low–medium | The coordinating session gives units to free lanes | Normal priority |
| 321 | The rest of the second pass: E-19, E-20, E-22 to E-27, E-29 to E-32; C287-C7, C8, C11 to C13, C15 to C26, C28 to C30; their info items | Info to low | The coordinating session gives units to free lanes | Normal priority, after the alpha |
| — | A-8: a nested NMI or #MC overwrites its IST frame | Low | Already SF-4 in `SECURITY_FINDINGS.md` (ADR-0017 Z12) | With SF-4 |

**The security register** (`docs/engineering/SECURITY_FINDINGS.md`, kept by the Chief Security Architect, which read each code premise again at `4f1fe3c3`):
- SF-19 (A-1, TASKS 305), SF-20 (A-3, 311), SF-21 (A-4, 308), SF-22 (E-1, 313) and SF-23 (E-3, 313), with A-8's two paths under SF-4.
- SF-24 (A-5, 310), SF-25 (A-12 with A-13, 316), SF-26 (the keyboard lend's order, from area E's info items, 316), SF-27 (E-8, 316), SF-28 (C287-C2, 307), SF-29 (C287-C3, 314) and SF-30 (C287-C4, 315).
- Its Rulings row says why the other findings are not entered.

**Records fixes the review asked for:** ADR-0007 A2 cites 48882 §2.2.2 (A-6); ADR-0007 I8 cites the A-3 decision; ADR-0017 Z10 is corrected on overflow checks (C287-C27); TASKS item 289's Landed line is corrected and item 285's added (C287-C2). Each is a dated note.
