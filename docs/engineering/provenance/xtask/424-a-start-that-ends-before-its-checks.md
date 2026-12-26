# TASKS item 424: a boot test for a start that ends before its checks

- **Files:** `developer-tools/xtask/src/early_stop.rs` (new): the check of `boot-little-memory`'s third machine, and its tests; xtask's main file: that machine, its scenario, and the rule on two lines that ran together as a function of its own; `developer-tools/xtask/src/package.rs`: one test changed
- **Authoring agent or contributor:** lane A (Claude Opus 5.6), 2026-12-26
- **Applicable specifications:** none
- **Architecture decision:** none; the plan, accepted by the Founder session (owner item 440), which also said yes to the changed test and to the check's second form (owner items 440 and 615)
- **Source dependencies:** unchanged
- **Toolchain requirements:** unchanged
- **Code review:** the coordinating session, an AI session, read the code, the tests and the records, 2026-12-26. No person has reviewed it
- **Licensing status:** unchanged
- **Test evidence:** seven new tests; sixteen planted faults in the boot test's own part and two in the kernel's lines, each caught by the tests that were named for it (2026-12-26); 1,515 host tests of xtask passed (2026-12-26); `boot-little-memory` passed in 376 s, with the early ending on QEMU 11.2.0 (2026-12-26); the whole `cargo xtask check` on the commit that lands, named in its pull request
- **Known external firmware/data dependencies:** QEMU's firmware decides which of the two endings comes at 64 MiB
- **Open-source references consulted (§3):** none

## Narrative

Which ending comes at 64 MiB is the firmware's doing, so the test takes both and names no QEMU version. The early ending was demanded once, by the script of one turn on 2026-12-26, on QEMU 11.2.0.

The check's first form asked both endings for the lines of the console's proof and for the memory's figures, which a record that ends at the first tables never has. So it refused the right early ending in its first real start, on 2026-12-26. Its test had run only the part that tells the two endings apart. The whole check runs in the tests now, over a record of each ending. The early record is that very start's, and the later one's lines are those of a real start of 2026-12-23. The 80 lines of the console's proof are made by a loop in the form that the kernel gave them.

Which line has to stand before the kernel's reason isn't written in the check. It takes the marker from the list that the boot itself was held to.

The older test `the_words_on_memory_are_the_kernel_s_and_the_loader_s` looked for the later line's words in the text of the kernel's source. The kernel builds that line from the constant now, so the test calls the kernel's own function. It holds all that it held, and the early line too.
