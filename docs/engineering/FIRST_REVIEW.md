# A first human review: where to start

| | |
|---|---|
| Task | TASKS item 225 |
| Written | 2026-12-01, by an AI session, from `main` at `c4868dd7` |
| Review | No person has reviewed this file |
| Counts | Made by a script over the files at that commit. A code line is a line that is neither blank nor only a comment, and an `unsafe` line is a line holding the keyword, a comment included. They are sizes for planning and measure nothing else |

**No person has reviewed any of this project's code.** Every crate was written by AI sessions (`docs/engineering/SOURCE_PROVENANCE.md`), and the "Code review" column of that file's table reads "No person" in all 35 rows. The 78 review records in `docs/engineering/` (`REVIEW_*.md` and `PRE_MERGE_REVIEW_2026-11-09.md`) were written by AI sessions too. They are not a substitute for a person's review, and this file does not claim that one has happened.

This file is for the first person who reviews the code. It says what to read first, how to build and boot the system in one sitting, and where findings go.

## What to read first

Three parts, in this order. The order is a suggestion.

### 1. The files that may hold `unsafe`

A gate, `cargo xtask unsafe-gate`, allows `unsafe` only in the files on two lists, and refuses it everywhere else in the kernel and in the programs that run in ring 3 (`developer-tools/xtask/src/unsafety.rs`; CLAUDE.md §13).

Each `unsafe` block should have its invariants written beside it. Checking that each one is stated, and that it is true, is the heart of this review.

**The kernel's list** has 25 files, all in the kernel's privileged framework. The kernel's memory safety rests on them. They hold 16,131 code lines and 391 lines with `unsafe`. The five with the most `unsafe` lines are `framekernel/frame/src/cpu.rs` (153), `framekernel/frame/src/timer.rs` (29), `framekernel/frame/src/early.rs` (25), `framekernel/frame/src/smp.rs` (19), `framekernel/frame/src/hfi.rs` (17).

In the gate's order, with the gate's own reason for each file:

| File | Why it is on the list | Code lines | `unsafe` lines |
|---|---|--:|--:|
| `framekernel/frame/entry/main.rs` | the kernel image's link root: `_start`, the symbol the boot loader jumps to | 13 | 3 |
| `framekernel/frame/src/cpu.rs` | the processor: descriptor tables, control registers, MSRs, trap entry, FPU state, probes | 1,909 | 153 |
| `framekernel/frame/src/dma.rs` | pages a device reads and writes: allocation, and volatile access to memory a device shares | 122 | 3 |
| `framekernel/frame/src/early.rs` | early boot: the loader's boot information, read through the pointer it hands over | 508 | 25 |
| `framekernel/frame/src/hfi.rs` | the thermal LVT's sources: HFI, thermal and performance-capability MSRs, and the table the processor writes | 1,106 | 17 |
| `framekernel/frame/src/iommu.rs` | Intel VT-d: remapping structures the hardware reads, and their cache-line flushes | 1,622 | 10 |
| `framekernel/frame/src/iommu/amd.rs` | AMD-Vi: remapping structures the hardware reads | 1,154 | 4 |
| `framekernel/frame/src/irq.rs` | device interrupt handlers kept in atomics: one function pointer made from its stored bits | 71 | 1 |
| `framekernel/frame/src/memory.rs` | the kernel's `GlobalAlloc`, and heap addresses turned into pointers | 156 | 6 |
| `framekernel/frame/src/mmio.rs` | device registers: volatile access to mapped device memory | 138 | 10 |
| `framekernel/frame/src/objref.rs` | a reference-counted object with a fallible constructor: raw allocation, `Send` and `Sync` | 84 | 11 |
| `framekernel/frame/src/once.rs` | a value set once and read without a lock: `UnsafeCell`, `Sync` | 75 | 4 |
| `framekernel/frame/src/port.rs` | x86 port I/O: `in` and `out` | 173 | 14 |
| `framekernel/frame/src/proof_programs.rs` | the ring-3 proof programs: assembly carried as data, and the linker's symbols around it | 447 | 2 |
| `framekernel/frame/src/random.rs` | the random-number generator: RDSEED and RDRAND, its own stack for each step, volatile overwrites | 609 | 15 |
| `framekernel/frame/src/smp.rs` | application-processor start-up: the real-mode trampoline, its data page, the AP entry | 832 | 19 |
| `framekernel/frame/src/stack.rs` | kernel stacks and FPU areas: raw allocation, guard pages, first frames, a closure run on a painted stack | 568 | 12 |
| `framekernel/frame/src/timer.rs` | the local APIC and the timers: MSRs, ports, interrupt-controller registers | 696 | 29 |
| `framekernel/frame/src/tlb.rs` | TLB shootdown on the machine: IPIs, global pages | 190 | 5 |
| `framekernel/frame/src/userspace.rs` | user address spaces: page-table frames reached through the direct map, user copies | 816 | 9 |
| `framekernel/frame/src/vm.rs` | the kernel's own address space: installing and changing live page tables | 522 | 11 |
| `framekernel/frame/sync/src/lib.rs` | the locks: `UnsafeCell`, `Send` and `Sync` for the guards | 388 | 9 |
| `framekernel/frame/sync/src/models.rs` | the Loom models (tests only): a frame written through Loom's cell | 3,766 | 9 |
| `framekernel/frame/sync/tests/ports_allocation.rs` | a host test's own global allocator, which counts and refuses on demand | 140 | 5 |
| `framekernel/frame/tests/objref_out_of_memory.rs` | a host test's own global allocator, which refuses on demand | 26 | 5 |
| **Total** | | **16,131** | **391** |

**The ring-3 list** has 7 files: the user-mode runtime and the kernel's test programs. They hold 478 code lines and 79 lines with `unsafe`.

| File | Why it is on the list | Code lines | `unsafe` lines |
|---|---|--:|--:|
| `runtime/rt/src/entry.rs` | the runtime's entry: `_start`, the start record read where RDI points, and the program's `main` by its one name | 67 | 10 |
| `runtime/rt/src/mem.rs` | `memcpy`, `memmove`, `memset`, `memcmp` and `bcmp`, which the compiler calls and no C library supplies | 24 | 16 |
| `runtime/rt-mem/src/lib.rs` | the bodies of those five functions: `rep movsb`, `rep stosb` and the byte reads of a comparison, on raw pointers | 109 | 24 |
| `runtime/rt-mem/src/tests.rs` | the host tests of those bodies, which are unsafe to call, against `core::ptr::copy`, and the direction flag read after a copy down | 136 | 10 |
| `tests/kernel/first-program/src/faults.rs` | the proof's deliberate faults: a write to its own code, a jump into its own data and a write to its relocated read-only data | 27 | 4 |
| `tests/kernel/pin-program/src/calls.rs` | each entry point of `system.core` declared with six whole registers, so that the pin proof's scripts can pass a stub any register values, hostile ones among them | 54 | 3 |
| `tests/kernel/pin-program/src/raw.rs` | the pin proof's script and scratch memory at the kernel's fixed addresses; its entry, which reads RFLAGS first; and the two calls the pin must stop: its one `syscall` of its own, and a jump into a stub | 61 | 12 |
| **Total** | | **478** | **79** |

### 2. The boot path

The UEFI loader is `boot/uefi`: 19 source files and 10,041 code lines. It reads the kernel image, verifies its signature, builds the page tables, leaves the firmware's boot services and jumps to the kernel.

- Start at `boot/uefi/src/main.rs`, whose steps are labelled in comments (for example "B2: verify it").
- `boot/uefi/src/kernel.rs` holds the image's verification and each refusal.
- `boot/uefi/src/bench.rs` is for bench builds, which are never signed or shipped; leave it for last.
- The kernel's first instruction is in `framekernel/frame/entry/main.rs`, the first file of the kernel's list above.

The loader's files, largest first:

| File | Code lines |
|---|--:|
| `boot/uefi/src/main.rs` | 2,158 |
| `boot/uefi/src/fch.rs` | 2,091 |
| `boot/uefi/src/bench.rs` | 1,533 |
| `boot/uefi/src/memmap.rs` | 724 |
| `boot/uefi/src/spcr/tests.rs` | 455 |
| `boot/uefi/src/uefi.rs` | 425 |
| `boot/uefi/src/stackdepth.rs` | 388 |
| `boot/uefi/src/place.rs` | 373 |
| `boot/uefi/src/spcr.rs` | 352 |
| `boot/uefi/src/kernel/tests.rs` | 294 |
| `boot/uefi/src/random.rs` | 240 |
| `boot/uefi/src/protocols.rs` | 225 |
| `boot/uefi/src/uart.rs` | 210 |
| `boot/uefi/src/kernel.rs` | 189 |
| `boot/uefi/src/text.rs` | 154 |
| `boot/uefi/src/framebuffer.rs` | 144 |
| `boot/uefi/src/console.rs` | 44 |
| `boot/uefi/src/trust.rs` | 24 |
| `boot/uefi/src/lib.rs` | 18 |

### 3. One driver

Read the NVMe driver, because it moves data to and from a device through the IOMMU.

| File | What it holds | Code lines |
|---|---|--:|
| `framekernel/src/nvme.rs` | The formats and the pure decisions, with their host tests | 2,066 |
| `framekernel/src/storage.rs` | The driver, and the boot proofs that read and write through it, among them the IOMMU's translated and blocked DMA | 2,551 |

Neither file is on either list, so neither may hold `unsafe`: the driver reaches the device only through the framework.

## How long it may take

These are estimates. They rest on the counts above and on an assumed rate of 150 to 300 code lines an hour for careful review of low-level code. The rate is an assumption, not a measurement.

| Scope | Estimate |
|---|---|
| Each `unsafe` site on both lists, with its invariant and its callers | 25 to 40 hours (a judgement, from the 470 lines) |
| All 25 files of the kernel's list | 55 to 110 hours |
| The loader | 35 to 65 hours |

Useful background: `unsafe` Rust; x86-64 kernel work (paging, interrupts and the APIC, starting processors, context switches, the IOMMU); and UEFI for the loader. The signature code (Ed25519 and ML-DSA) needs a cryptography reviewer and is a separate review.

## Build and boot in one sitting

From `README.md`, "Building and running". You need rustup, and QEMU with its EDK2 x86-64 firmware. The project is developed on macOS on Apple Silicon, and CI builds and boots it on Linux.

```bash
bash developer-tools/toolchain/verify.sh --install   # first time: install and verify the pinned toolchain
cargo xtask check                                    # formatting, Clippy, host tests, concurrency models and the repository's gates
cargo xtask build                                    # build the UEFI loader and the kernel image
cargo xtask boot-test                                # boot under QEMU + OVMF, and check what is printed
cargo xtask run                                      # boot with the serial console on this terminal (Ctrl-A X quits)
```

What to expect:

- `cargo xtask boot-test` prints every line the loader and the kernel write, and keeps each boot's lines under `target/xtask/`.
- Under QEMU's software processor each boot ends `boot verdict: degraded: 77 of 78 proofs passed; failed: speculation controls`. That processor offers no speculation controls, and the kernel says so on purpose (decision item 154).
- `cargo xtask run` uses the developer-mode loader, which accepts an unsigned kernel. The main boot of `boot-test` verifies a signed kernel, with a development key.
- Everything runs in a virtual machine. Nothing has been qualified on physical hardware (`docs/STATUS.md`, the Rule row).

## Where findings go

- **A vulnerability:** report it privately, as [`SECURITY.md`](../../SECURITY.md) says, through the repository's private vulnerability reporting. Do not put its details in a public issue or pull request.
- **Anything else:** write it down with the commit you read, the file and line, what you think is wrong, and how sure you are. Say also what you read and what you did not.
- **How the project records it:** a review is kept as a file under `docs/engineering/`, and the provenance table's "Code review" column names it. A person's review would be the first entry in that column that is not "No person". You are named only if you agree to be.

**Not decided yet:** the form of a human reviewer's record, and how a reviewer who is not a contributor sends findings that are not vulnerabilities. Until that is decided, send them to the owner.
