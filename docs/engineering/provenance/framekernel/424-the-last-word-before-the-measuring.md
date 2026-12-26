# TASKS item 424: a system that stops before it has measured its memory names the most that it could have

- **Files:** `framekernel/src/quota.rs`: `NeverEnough`; `framekernel/src/bootproof.rs`: `write_never_enough` and `write_memory_at_a_stop`, and the later line built from its constant; `framekernel/src/kernel.rs`: `say_memory_at_a_stop` and its two calls; `framekernel/src/report.rs`: its tests; `docs/design/ALPHA_SCREENS.md`: one sentence
- **Authoring agent or contributor:** lane A (Claude Opus 5.6), 2026-12-26, from its plan of 2026-12-23. The line's words are the HCI Architect session's
- **Applicable specifications:** none
- **Architecture decision:** none; the plan and the words, accepted by the Founder session (owner items 440 and 615)
- **Source dependencies:** unchanged
- **Toolchain requirements:** unchanged
- **Code review:** the coordinating session, an AI session, read the code, the tests and the records, 2026-12-26; the changed rows and the kernel source behind them were read by the Chief Security Architect's session (one AI review). No person has reviewed it
- **Licensing status:** unchanged
- **Test evidence:** two new host tests; six planted faults, each caught by the test that was named for it (2026-12-26); planted starts in QEMU, by name at TASKS item 424 (2026-12-26); 918 host tests of the kernel passed (2026-12-26); the whole `cargo xtask check` on the commit that lands, named in its pull request
- **Known external firmware/data dependencies:** none
- **Open-source references consulted (§3):** none

## Narrative

The later line on memory comes first where it is known, and the early one only where it isn't. If the most that there can be is below the need, what is free later is below it too, so no start needs both.

The early line follows two things alone: the refusal for want of room, and a check that ends the start before the measuring. Every other stop on that stretch has another cause and keeps its own words.
