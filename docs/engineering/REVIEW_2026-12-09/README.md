# The whole repository read by the project's own AI sessions (TASKS item 287)

Owner item 487 gave the one ultrareview run to the root of trust and the rest of the repository to the project's own sessions. TASKS item 287 is the contract. **Every finding here is AI sessions' work. No person has reviewed any of it.**

| Area | What | State | Record |
|---|---|---|---|
| A | The privileged core: `framekernel/frame`, `paging`, `syscalls` and the scheduler | Read on 2026-12-11 at `4f1fe3c3`, except about 30,000 lines the record names | [A.md](A.md) |
| E | The kernel's drivers and parsers in `framekernel/src` | Read on 2026-12-11 at `4f1fe3c3`, except the callers-only files the record names | [E.md](E.md) |
| C | The SDK, services, `xtask`'s gates, VIDL, the alpha package, tests and CI | Read in part on 2026-12-11 at `4f1fe3c3`; most of it is not read yet, as the record says | [C.md](C.md) |
| B | Boot and the formats | Not started. Its findings on either native-format parser or the N-version corpus stay outside the repository until every clean-room task has ended (condition C1). The ultrareview run on the root of trust (draft PR 287, 2026-12-07) found one nit, kept the same way | — |
| D | Designs and documents against the code | Not started | — |

**Who read A, E and C.** Cloud threads in the owner's Claude Project, each with first readers and second readers that tried to refute every finding. The threads cannot message a local session, so the Founder session copied their files from the previews on 2026-12-11. The coordinating session read the findings against the pinned commit and numbered them, as each record's last section says.

**What is left.** Whether the cloud threads read the rest of A, C and E is the Founder session's to put to the owner (its ruling 8 of 2026-12-11).

## The numbers (the Founder session's rulings of 2026-12-11, owner item 440)

| TASKS | Findings | Severity | Owner | When |
|---|---|---|---|---|
| 305 | A-1: a #DB at `syscall_entry` halts the processor | High | Lane A | After items 261 and 264, once the Chief Researcher has checked the premise against the SDM. Before any build that runs a program not built from this repository, and before the first real machine. It does not hold the alpha |
| 306 | C287-C1: the package test's path lists | Low | Lane C | After item 303, before the alpha if lane C is free |
| 307 | C287-C2: the PS/2 decoder's fuzz target (ADR-0022 KB11) and control C289-3 | Low to Medium | Lane D | After item 302 and QA's sixth report |
| 308 | A-4: firmware addresses bounded to the direct map | Medium | Lane A | After the alpha, first |
| 309 | A-2: the tick charge, with ADR-0020 S12 and S14 in view | Medium | Lane A | After item 308 |
| 310 | A-5: the VT-d invalidation queue | Medium (latent) | Lane A | After item 309 |
| 311 | A-3: VT-d without interrupt remapping | Medium | The Chief Security Architect proposes the policy; then a lane | Policy first |
| 312 | E-2: the planted loss can become "no checksum" | Medium (false failure) | Lane A | After the alpha, unless QA meets it first |
| 313 | E-1 and E-3: the secure attention key after a lost byte or a resync | Medium and low | Lane B, with the Founder session, which decided ADR-0022 | After the alpha |
| 314 | C287-C3: the merge rule's judge holds its own job list | Low | Lane C | After item 306 |
| 315 | C287-C4: `cargo-fuzz` pinned like `cargo-deny`, or a ruling like R143-13 | Info to Low | Lane C | After item 314 |
| 316 | A-6, A-7, A-9 to A-15; E-4 to E-17; the info and latent items of A and E | Low to low–medium | The coordinating session gives units to free lanes | Normal priority |
| — | A-8: a nested NMI or #MC overwrites its IST frame | Low | Already SF-4 in `SECURITY_FINDINGS.md` (ADR-0017 Z12) | With SF-4 |

**The security register.** The Chief Security Architect adds the security findings to `docs/engineering/SECURITY_FINDINGS.md` (the contract's rule) and adds A-8's two paths to SF-4's row. Those rows land through the coordinating session's records pull requests.
