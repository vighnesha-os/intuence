# TASKS item 424: the memory map says the most memory that the kernel can ever have

- **Files:** `framekernel/frame/src/boot.rs`: `MemorySummary::most_bytes`, `summarize` and their tests; `framekernel/frame/src/early.rs`: `NoFrames`, which `Early::init_memory` returns; `framekernel/frame/src/frames.rs`: one test
- **Authoring agent or contributor:** lane A (Claude Opus 5.6), 2026-12-26, from its plan of 2026-12-23
- **Applicable specifications:** none
- **Architecture decision:** none; the plan, accepted by the Founder session (owner item 440)
- **Source dependencies:** unchanged
- **Toolchain requirements:** unchanged
- **Code review:** the coordinating session, an AI session, read the code, the tests and the records, 2026-12-26; the changed rows and the kernel source behind them were read by the Chief Security Architect's session (one AI review). No person has reviewed it
- **Licensing status:** unchanged
- **Test evidence:** two new host tests; four planted faults, each caught by the test that was named for it (2026-12-26); 526 host tests of `intuence-frame` passed (2026-12-26); the whole `cargo xtask check` on the commit that lands, named in its pull request
- **Known external firmware/data dependencies:** none
- **Open-source references consulted (§3):** none

## Narrative

The kernel's frames come from two kinds of region alone: those that are usable from the start, and those that the boot loader gives back. Their sum is therefore never less than what is free at any moment. What the kernel keeps for itself only makes the real figure smaller.

`init_memory` said "no" and nothing more. It now says which refusal it was, so that a memory map that can't be used isn't taken for too little memory.
