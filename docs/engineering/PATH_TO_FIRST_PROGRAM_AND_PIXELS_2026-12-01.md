# The fewest tasks to a signed program and to first pixels

| | |
|---|---|
| Task | TASKS item 230: the CTO session's first report to the Founder session |
| Written | 2026-12-01, by an AI session, from `main` at `a2c333d5` |
| Review | No person has reviewed this file |
| Basis | The roadmap's exit tests for M6 and M8, their matrix rows, `docs/spec/VNBF.md` §8, and searches of the tree. Nothing was built or run |
| Estimates | Every figure of time below is an estimate, and its basis is in the last section. None is a promise |

## The answer in short

| Goal | Decisions first | Build tasks | Estimate of one lane's time |
|---|---|--:|---|
| (a) A signed `.program` program started in ring 3 | One round, five questions | 6 | 2 to 4 weeks |
| (b) The first pixels drawn by the UI's software renderer under QEMU | One round, three questions | 3 | 1 to 2 weeks |

- **Neither goal needs the other.** Neither needs M3's remaining tasks (TASKS items 102 to 105) or the storage work. This is my reading of what each task touches, not something a record states.
- **Goal (b) is the shorter one,** and it is the one a person can see.
- **Goal (a)'s wording needs one correction.** It was put to me as a program "started by the kernel's own loader". The accepted specification says "The kernel never parses VNBF for userspace" (VNBF §8.2), and gives process launch to the Loader Service, in user mode (§8.3). The tasks below follow the specification. Having the kernel parse a `.program` would be a change to an accepted format decision.
- Under both goals every row stays "built" at most. "Done" needs a physical machine in scope (exit tests M6-6 and M8-6).

## Where `main` stands

| Fact | Where it was read |
|---|---|
| Programs run in ring 3 today. Each is carried inside the kernel's image, which the kernel's signature covers, and is launched by kernel code. No `.program` is parsed at run time | `framekernel/src/launch.rs` ("Until the Loader Service exists (VNBF §8.3), only kernel code launches"); VNBF §8.3's interim rule (decision item 197); `framekernel/src/program_proof.rs` |
| The container's parsers and verifier exist and the boot loader uses them for the kernel's image. "The EXE profile and the Loader Service do not exist" | Matrix row S43-01's limitation; `runtime/vnbf/`; `developer-tools/vnbf-pack`, `developer-tools/vnbf-sign` |
| The loader's rows: 10 partial and 4 not started (S43). The ABI's rows: 9 partial, 7 not started, 1 not verified (S42). The runtime's rows: 17 not started (S44) | `docs/requirements/directive-09-native-application-system.md` |
| Sealed objects and the Code Integrity Table are not in the kernel | A search of `framekernel/` for either name: nothing |
| The boot loader reads no SYS image, the release manifest the table is to be initialized from | A search of `boot/uefi/src`: nothing |
| M6 as a whole: 125 requirements, none done, 11.2% built, 28.8% in progress, 60.0% not started | `PROGRESS.md`, "By milestone" |
| The kernel has a rasterizer of its own, with a scene checked by CRC at boot. The boot console draws on the firmware's framebuffer. The build tool can read the screen | `framekernel/src/raster.rs`; the boot proofs "rasterizer" and "console screen sections" (`framekernel/src/bootproof.rs`); `developer-tools/xtask/src/screen.rs` |
| There is no `ui/` and no `compositor/` directory, and no ADR for the graphics API, which CLAUDE.md §18 asks for | `ls`; `docs/adr/` holds ADR-0001 to ADR-0020 |
| M8 as a whole: 89 requirements, none done or built, 2 in progress, both in the text engine (S51-01 and S51-15) | `PROGRESS.md`; the matrix rows |

## (a) A signed `.program` program started in ring 3

**What it would show:** part of exit test M6-2 ("The `.program` loader verifies and loads a VNBF executable, refuses malformed and hostile images") and VNBF §13's obligation 7 (W^X enforced, and executing from an unregistered root denied), for one program under QEMU.

**Decisions first.** Each is a format or ABI decision, so each needs its item before code:

1. **Where the first `.program` lives** until a filesystem path exists: carried as a file inside the kernel's image, which extends item 197's interim rule, or in the initramfs.
2. **How the Code Integrity Table is initialized** until the boot loader reads a SYS image: from a table the build writes into the kernel's image.
3. **Who checks the `.program`'s own signature** until the Package Service exists. If nobody does, the program is covered only by the kernel's signature, as carried programs are today, and the goal's word "signed" adds nothing new. For it to mean something, the Loader Service must verify the signature and hold `cit.grant` for the time being.
4. **The kernel calls a user-mode loader needs:** creating a child process, mapping a sealed object into it and starting it, behind the capability to start a program (CLAUDE.md §48; exit test M6-5).
5. **The goal's wording,** as said above.

**Build tasks, in order:**

| # | Task | What it rests on |
|--:|---|---|
| A1 | `vnbf-pack` writes the EXE profile and it is signed with the test key, with host tests, a round trip and the existing fuzz target extended | Rows S43-01 to S43-08, S43-11, S43-13, S43-14; VNBF §13 obligations 1 to 3 |
| A2 | Sealed objects in the kernel: unchangeable content with a Merkle root, each page verified when it is filled, and an integrity fault when one fails | VNBF §8.2 |
| A3 | The Code Integrity Table and the mapping rule: read-execute only from a sealed object whose root is in the table, with an unlisted root refused | VNBF §8.2; §13 obligation 7 |
| A4 | The launch calls for a user-mode loader, in VIDL, the kernel and `system.core`, with a process that lacks the capability refused | Decision 4; exit test M6-5 |
| A5 | The Loader Service as a carried program: VNBF §8.3's steps for one image, with the signature check decision 3 gives it | VNBF §8.3 |
| A6 | The first `.program` program and its boot proof, with a changed page, an unlisted root and a bad signature each refused | Exit test M6-2; ADR-0013 (boot proofs) |

**Estimate:** 6 tasks and one round of decisions, 2 to 4 weeks of one lane's time.

## (b) The first pixels from the UI's software renderer

**What it would show:** one program in ring 3 draws a frame with the UI's renderer, and the boot proof reads that frame back from the screen. It is a first step toward exit tests M8-1 and M8-3 and completes neither.

**Decisions first:**

1. **An ADR for the graphics path,** which §18 requires: which process holds the display, the pixel formats, and how a program in ring 3 reaches the framebuffer. The shortest design I see is a memory object over the framebuffer's pages, granted by a display capability.
2. **The compositor's threat model.** Exit test M8-3 asks for it "before it is designed". The question is whether a single program holding the display counts as the compositor's first form, which would need the threat model first, or as a proof that comes before it.
3. **Where the renderer starts:** from the kernel's `raster.rs`, moved into a crate both can use, or written new for the UI.

**Build tasks, in order:**

| # | Task | What it rests on |
|--:|---|---|
| U1 | The renderer as a library, tested on the host against known frames | Rows S50 and S52; decision 3 |
| U2 | The framebuffer as a memory object one process may map, behind a display capability, with a process that lacks it refused | Decision 1; ADR-0005's memory objects |
| U3 | A carried program that draws a frame through U1 into U2's mapping, and a boot proof that reads the frame from the screen | The build tool's screen capture; ADR-0013 |

**Estimate:** 3 tasks and one round of decisions, 1 to 2 weeks of one lane's time.

## What I recommend

- **Put both rounds of decisions now.** They are documents, they cost little, and no code can start without them.
- **Build (b) first if the aim is something a person can see.** It is half the size of (a). U1 runs on the host, so it does not wait for the Mac's turn.
- **Build (a) as the specification has it,** with a user-mode Loader Service. It is the larger property and the one a security reviewer will ask about.

## The estimates' basis, and what was not checked

**Basis.** A task is taken as 1 to 3 days of one lane's time, and a batch's landing as 1 to 3 days more.

- The three tasks of ADR-0011 N14 step 4, which are of this kind, were each built in about a day, on 2026-11-12 and 2026-11-13 (TASKS items 41, 47 and 55), and landed by pull requests 21 and 27 on 2026-11-13 and 2026-11-14.
- The last four batches merged on 2026-11-23, 2026-11-28, 2026-11-30 and 2026-12-01 (pull requests 57, 67, 90 and 101).
- The weekly usage limit and the one build machine bound both figures and can stretch either. A decision that comes back changed adds its own time.

**Not checked:**

- I did not read ADR-0001 and ADR-0005 in full for what they already decide about a user process creating another. Decision 4 under (a) may be partly made.
- The runtime's rows (S44) read "not started" while `runtime/rt` and `runtime/rt-mem` exist and the carried programs use them. The rows may be behind the tree; I did not compare them.
- I did not read `raster.rs`, or check what `vnbf-sign` can already sign.
- That neither goal needs M3's remaining tasks is my judgement from what each task touches.
