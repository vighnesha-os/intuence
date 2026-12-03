# Similarity check 2: interrupt routing, topology and processor identity, against the QEMU and Linux files read for them (2026-12-03)

| | |
|---|---|
| Required by | CLAUDE.md §3 (the rules for reading reference code) and §6; TASKS item 224, check 2 |
| Checked | On `main` at `742b3759`: `framekernel/src/ioapic.rs` and `irq.rs`; `framekernel/frame/src/apic.rs`, `topology.rs`, `cpumap.rs` and `cpuident.rs`; `firmware/acpi/tables/src/madt.rs` and `srat.rs` (8,428 lines). Also the first published versions of the first six, and the first MADT reader |
| Against | Seven QEMU files: `hw/intc/ioapic.c`, `hw/intc/apic.c`, `hw/i386/x86-common.c` and `hw/i386/acpi-common.c` at v11.1.0 (commit `84f07211cc5b`), and `target/i386/cpu.c`, `target/i386/cpu.h` and `include/hw/i386/topology.h` at v11.1.3 (commit `005c61c0ef6f`). Two Linux files: `arch/x86/include/asm/intel-family.h` and `arch/x86/kernel/cpu/amd.c`, as each stood on 2026-11-10. 19,073 lines. QEMU's `acpi-build.c`, which also builds the SRAT, is check 1's |
| Checked by | The CTO session, an AI. It writes no project code, now or later. **The owner has read this report and signed it. No person has repeated the comparison** |
| The download | Allowed by the owner on 2026-12-03 ("Yes, allow the downloads"); `SIMILARITY_IOMMU_2026-12-03.md` has the details |
| Result | **No copied code, names, structure, arrangement or list was found in the files compared.** Four points where the two agree are listed below |
| Sign-off | **Signed by the owner on 2026-12-03,** once for checks 1 to 6 together: "Read them, I sign". The last section says what that means and what it does not |

## What a similarity check cannot prove

The limits are those of check 1's report: finding no marks of copying does not prove independent authorship, text does not match well between C and Rust, and the code's author is an AI model trained on public code that likely includes these projects. Two points differ here.

- **The Linux files are partly lists.** A copied list of numbers would leave no trace in the shape of a function, so this check adds an aid for the order of lists.
- **The Linux commit read on 2026-11-10 was not recorded.** The files compared are each file's last version before the end of that day.

## Method and controls

The four aids of check 1, with the same thresholds, and one more: the longest order in which two lists share their entries.

One QEMU function of 56 lines, `encode_topo_cpuid1f`, was planted in four forms. Of the project's 159 functions and 291 reference functions, those long enough give 12,025 pairs. A control is caught when it scores above every real pair.

| Planted | Shape | Names | Numbers |
|---|---|---|---|
| The function as it is | 4.63, caught | 4.86, caught | 1.39, missed |
| With every name changed | 4.63, caught | 0.00, missed | 1.39, missed |
| With its parts reordered | 3.24, caught | 4.86, caught | 1.39, missed |
| Translated closely into Rust, with other names | 3.39, caught | 0.21, missed | 1.39, missed |
| **Best score of any real pair** | **2.49** | **1.96** | **1.61** |

Every control was caught by the shape aid, and the translation only by it. The numbers aid caught none: the function holds too few distinctive constants. The list aid's control is Linux's own list in the project's form, which by construction shares its whole order.

**Read side by side:** `cpuident.rs`'s decoding, table and errata; `topology.rs`'s decoders; `ioapic.rs` without its tests; the first entries of the MADT reader; and the APIC timer's divider. Beside them: nine QEMU functions and its APIC ID arithmetic, the whole of Linux's Intel list, and the lines of `amd.c` that hold model ranges.

## What the aids found

- **Code runs of eight words:** none shared, in 22,895.
- **Names of two words or more in both:** four (`acpi_table`, `cpu_index`, `initial_count`, `threads_per_core`).
- **Comments and messages:** no run of seven words, and none of five.
- **The highest-scoring pairs** join functions that do different things, such as a formatter for the timer's figures and QEMU's processor hot-plug.
- **The first published versions** (`c9e63d2e`, `351e630d`, `b4c3fde7`, `1fa3aa9b`, `50c790c5` and `cc676065`, 2026-11-07 to 2026-11-12) share no code run either. Their highest name score is 2.89, above today's. It joins a five-line function that splits an APIC ID into package, core and thread with QEMU's whole CPUID function, which is long enough to hold each of those words. Two runs of five words are the names of two ACPI structures.

## The processor table and Linux's list

`cpuident.rs` names Intel's generations by family-6 model. Linux's `intel-family.h` does too, and was read two days before the table was built, so this is where copying would matter most.

| Compared with | Models in common | In the same order |
|---|--:|--:|
| Linux's `intel-family.h` | 33 | 5 |
| The same, reversed | 33 | 14 |
| Intel's own list: SDM Volume 4 (335592-093), Table 2-1, as far as it was read here | 29 | 22 |

- **The table follows Intel's list,** newest first, and groups models as Intel does: for example `BA, B7, BF` for Raptor Lake, in Intel's order and not Linux's.
- **Linux lists models the table does not have,** such as `AC`, `D7`, `7D` and `9D`. A copied list would have them.
- **Linux's names for parts are absent.** The project calls model `E5` "Panther Lake's cores (Intel names no product)"; Linux gives it a product-like name.
- **None of `amd.c`'s model ranges is in the project's code.** The table tells AMD's generations apart by family alone.
- The table cites an Intel or AMD document for each named generation.

## Where the two agree

1. **The order of Arrow Lake's three models.** The table has `C5, C6, B5`, for the H, S and U parts. Linux's list has the same order; Intel's Table 2-1 has `C6, C5, B5`. H, S, U is also alphabetical. The order by itself shows nothing, but Intel's table does not explain it, so it is listed here.
2. **Numbers and generation names** that Intel publishes.
3. **Arithmetic the manuals fix:** how family and model are decoded from CPUID, the bits of an I/O APIC entry, and the APIC timer's divider code, which the project encodes and QEMU decodes.
4. **The fields of the MADT and the SRAT,** which the ACPI specification defines. QEMU writes them and the project reads them.

## What was not read

`irq.rs`, `cpumap.rs`, `srat.rs`, most of `apic.rs` and most of `madt.rs` were covered by the aids and not read beside the reference. So were most of `cpu.c`, `apic.c`, `x86-common.c` and `amd.c`.

## Licences, read from the files

| File | Licence its header states |
|---|---|
| `hw/intc/ioapic.c`, `hw/intc/apic.c`, `target/i386/cpu.c`, `target/i386/cpu.h` | LGPL, version 2.1 or later |
| `hw/i386/acpi-common.c` | GPL, version 2 or later |
| `hw/i386/x86-common.c`, `include/hw/i386/topology.h` | MIT |
| `arch/x86/include/asm/intel-family.h`, `arch/x86/kernel/cpu/amd.c` | GPL, version 2 only |

## The downloaded files

They were deleted on 2026-12-03 at 01:14 UTC, after the last of checks 1 to 5, with the planted controls and the copies of the first versions. The nine files, joined in the order of their names in that folder, have the SHA-256 `68ff335c67dc60fcabdeaf646950786b0ceed5488b5fcd0a95db416cf3eee6c6`. This report names short identifiers and quotes no code.

## Sign-off (CLAUDE.md §3, decision item 121)

| | |
|---|---|
| Checked by | The CTO session (an AI that writes no project code), 2026-12-03 |
| Signed off by a person | The owner, 2026-12-03, in the coordinating session. Asked "After reading them, do you sign the six similarity reports in PR 118?", the owner answered "Read them, I sign" |
| What was signed | The six reports as they stood at commit `eec7f5c1`. Since then only the lines about the signature have changed |
| What the signature means | The owner has read the reports and accepts them as the project's check |
| What it does not mean | It does not say that the code is proven original, and it is not a legal opinion. It is not a review of the code: no person has made one |
| What the owner was told first | `SIMILARITY_IOMMU_2026-12-03.md` has the list, for all six reports |
