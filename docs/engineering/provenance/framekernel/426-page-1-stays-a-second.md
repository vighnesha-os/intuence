# TASKS item 426: the alpha's first page stays one second after its last mark

- **Files:** `framekernel/src/alpha.rs`: `first_page_stays` and its call; `framekernel/src/alpha_page.rs`: `PAGE_STAYS_SECONDS`; `docs/design/ALPHA_SCREENS.md`: one sentence
- **Authoring agent or contributor:** lane A (Claude Opus 5.6), 2026-12-26, from its plan of 2026-12-23
- **Applicable specifications:** none
- **Architecture decision:** none; the plan, accepted by the Founder session (owner items 440 and 615)
- **Source dependencies:** unchanged
- **Toolchain requirements:** unchanged
- **Code review:** the coordinating session, an AI session, read the code, the tests and the records, 2026-12-26; the changed rows and the kernel source behind them were read by the Chief Security Architect's session (one AI review). No person has reviewed it
- **Licensing status:** unchanged
- **Test evidence:** three starts in QEMU with the wait and three without it: 1.114 to 1.121 s against 0.100 to 0.112 s from the verdict's line to the picture's (2026-12-26); `boot-alpha` passed in 300 s (2026-12-26); the whole `cargo xtask check` on the commit that lands, named in its pull request. No host test holds it, since it stands in the alpha's own part of the kernel, which draws on a real screen
- **Known external firmware/data dependencies:** none
- **Open-source references consulted (§3):** none

## Narrative

The boot processor's scheduler has stopped by then, so there is nobody to give the processor to. The wait looks at the processor's time counter and takes the interrupts that are due, as between two sections of a page. Only the alpha's build has it.
