# Research ledger: Loom's `skip_branch`, AMD's SMCA banks, and IA32_HWP_STATUS bits 4 and 5

| | |
|---|---|
| Date | 2026-12-11 |
| Questions | The premises of three findings of TASKS item 287's review, area A's second pass (`docs/engineering/REVIEW_2026-12-09_A.md`), which items 326 and 327 must settle before any code: (1) does Loom's `skip_branch` abandon the execution, or run it to its end with every check (A-37, item 326); (2) how many machine-check banks AMD's SMCA range allows, and does any in-scope part report more than 32 (A-20, item 327); (3) may IA32_HWP_STATUS bits 4 and 5 be written as 1, and does that depend on CPUID.06H:EAX[16] (A-34, item 327) |
| Method | Read by the Chief Researcher session on 2026-12-11 and written here by the coordinating session, in the project's words, from that session's note. Loom from the local cargo registry, with no download. AMD's APM Vol. 2 from the project's local copy. Intel's SDM and five AMD PPRs read in memory from the makers' own servers, with nothing saved, under the owner's standing rule for free public documents. Vendor text is paraphrased; nothing is quoted. Nothing was run: no Loom model, no machine and no QEMU |
| Rulings | The Founder session's of 2026-12-11 (owner item 440), in §4 |
| Reviewed by | **No person has reviewed this ledger.** |
| Other sources | None. No source of QEMU, OVMF, KVM or any operating system was opened (CLAUDE.md §3). Loom is a test tool, which the Founder session ruled may be read |

## 1. Loom's `skip_branch` (item 326; A-18, A-37)

**Which Loom.** `developer-tools/xtask/src/loom.lock` pins loom 0.7.2, and `developer-tools/xtask/src/loom.rs` asks for exactly that version. The cached `loom-0.7.2.crate`'s SHA-256 equals the lock's checksum, and its `.cargo_vcs_info.json` names commit `a7033ee06a97c52eb2f8131c095fbea6c6eecba3`. crates.io dates the release 2024-04-23.

**What it does.**
- `loom::skip_branch` sets two flags on the running execution's path: exploring off, skipping on. It does not panic, unwind or return early, and the calling thread carries on.
- Every branch point recorded after the call, by any thread, is stored as not exploring: schedule choices, the values atomic loads return, and spurious wake-ups. When Loom picks the next execution it passes over those points, so none of their alternatives is tried.
- **The execution still runs to its end.** The scheduler runs until every thread finishes, the model loop runs its leak check, and Loom's checks during the run (the deadlock check among them) and the model's own assertions run unchanged, since only the two path flags changed.
- The flags reset when the next execution starts. While skipping, `explore` and `stop_exploring` do nothing; the models call neither.

**What that means for the models' bound.**
- **Scope.** Exploration stops from the call onward, for all threads. Branch points recorded before the call keep their untried alternatives, so the part of the execution before the bound is still explored.
- **Wider than spin points.** Every later branch point of any kind in that execution goes unexplored, not only spin points.
- **The one schedule after the bound.** At each later choice Loom keeps the running thread if it can run, and otherwise the runnable thread that has yielded least; each later atomic load returns the first value recorded.
- **The branch limit still applies.** Branch points after the call count against Loom's limit, 1,000 by default, which the models leave unchanged. A tail that spins too long fails the model; it never passes silently.
- A race found after the bound can still add a backtrack point to an earlier branch point that is still exploring. That is a code reading only.

**The newest release.** crates.io lists 0.7.3, published 2026-11-08 (commit `9d549cd5357a5485900f4c53951fc1726319659f`). Its path, model and scheduler code is unchanged from 0.7.2, so it does not change `skip_branch`. Whether to move to it is not decided here.

## 2. AMD's SMCA machine-check banks (item 327; A-20)

**The architecture.** AMD64 Architecture Programmer's Manual Vol. 2, revision 3.46 (local copy):
- legacy MCA allows up to 32 banks, and MCG_CAP's bits 7:0 give the count (§3.2.6, §9.3.1);
- the scalable range (MCAX, called SMCA in the kernel's records) exists when CPUID Fn8000_0007_EBX's ScalableMca bit is set, and allows up to 64 banks per thread, at MSRs C000_2000h to C000_23FFh (§9.3.3, pp. 316-317);
- MCAX bank n aliases legacy bank n for banks 0 to 31 only, so banks 32 to 63 can be reached only through the MCAX range.

**The in-scope parts.** The public Processor Programming References on docs.amd.com, read on 2026-12-11:

| PPR | Parts, as AMD lists them | Revision and date | Banks its register entries name |
|---|---|---|---|
| 57238 | Family 1Ah Models 00h–0Fh, C1 | 0.49, 2026-03-06 | 0 to 31, not 4 |
| 57883 | Family 1Ah Model 11h, B0 | 0.51, 2024-09-29 | 0 to 31, not 4 |
| 57930 | Family 1Ah Model 70h, A0 | 3.00, 2025-04-30 | 0 to 29, not 4 |
| 58655 | Family 1Ah Model C0h, A0 | 0.47, 2026-11-06 | 0 to 31, not 4 |
| 58264 | Family 1Ah Model 51h, B0 | 0.50, 2026-11-05 | 0 to 31, not 4 |

- No register entry in the five names a bank from 32 to 63.
- No PPR fixes the count: MCG_CAP's count is set at reset to the banks visible to that core, and can differ between cores.
- PPR 57238 also says that the MCAX features cannot be reached through the legacy range, that AMD recommends operating systems use the MCAX range, and that bank 4 always reads as zero.
- **Not found:** a public PPR for the desktop and laptop Zen 5 parts (family 1Ah models 20h–2Fh, 40h–4Fh and 60h). Their bank counts are unknown.

**Intel.** SDM -093 Vol. 4 Table 2-2 lists the legacy banks' registers up to bank 31 (47CH to 47FH), and the next address is another register, so the legacy range holds at most 32 banks. That comes from the address table; no sentence states the limit. A-20's Intel side is right.

## 3. IA32_HWP_STATUS bits 4 and 5 (item 327; A-34)

From Intel's SDM -093 (September 2026):
- **Vol. 3B §17.4.5, HWP Feedback (pp. 17-13, 17-14).** IA32_HWP_STATUS has five status bits, each cleared by software writing 0: bits 0, 2, 3, 4 and 5. Bit 1 and bits 63:6 are reserved. Only the *interrupts* for bit 3 and for bits 4 and 5 are tied to CPUID bits (06H:EAX[15] and EAX[16]); the status bits themselves are not.
- **Vol. 4 Table 2-2 (p. 2-57), register 777H.** It lists bits 0 and 2, reserves bit 1, and reserves **bits 63:3**.
- **Vol. 2D, WRMSR.** Setting a bit that is reserved in the MSR raises #GP(0).

So the two volumes disagree:
- writing 0 to bits 4 and 5 is within both;
- writing 1 to them is allowed by Vol. 3 on any processor with HWP, but faults by Vol. 4's reading, on every processor, whatever EAX[16] says.

The documents do not settle which reading a given in-scope processor follows; that needs a run on the hardware, or Intel's word. A search the same day found nothing that settles it (§6). The kernel's write goes through `probe_wrmsr`, so a fault is reported, not fatal.

## 4. The Founder session's rulings (2026-12-11, owner item 440)

1. **A-37: verified.** The premise holds: loom 0.7.2 at `a7033ee0` runs the execution to its end with every check. The models' own wording is corrected as §1 says: after the bound every branch point goes unexplored, not only spin points, and the part before the bound is still explored. A-18's controls and `IrqCpu` model stand (item 326).
2. **A-20: SMCA bank reading is built from APM Vol. 2 r3.46 §9.3.3, up to 64 banks, before the first real AMD machine.** Until then the kernel fails closed: if MCG_CAP reports more banks than it reads, no machine check is resumed. That is a small change, lane A's own, right after item 305 and before item 22 (item 327).
3. **A-34: only what both volumes allow.** The acknowledgement never writes 1 to bits 4 and 5 unless CPUID.06H:EAX[16] is set, and every write still goes through `probe_wrmsr`, with a fault reported (item 327).
4. **The documents.** The SDM and the PPRs read in memory follow the standing rule for free public documents, so no local copy is needed; records cite each document's number, revision and date.

## 5. The documents

| Document | Revision | How held |
|---|---|---|
| AMD64 Architecture Programmer's Manual Vol. 2 (24593) | 3.46 | Local copy, `specifications/24593_APM_v2-r3.46.pdf` |
| Intel 64 and IA-32 Architectures Software Developer's Manual, Vols. 1 to 4 | -093, September 2026 | Read in memory from Intel's site; not saved |
| AMD PPRs 57238, 57883, 57930, 58655 and 58264 | As in §2's table | Read in memory from docs.amd.com; not saved |
| loom | 0.7.2 (`a7033ee0`), and 0.7.3 (`9d549cd5`) for comparison | The local cargo registry; 0.7.3 read in memory, its SHA-256 matching crates.io |

## 6. What this does not show

- Nothing was run: no Loom model, no machine and no QEMU.
- §1 rests on the Loom runtime files named in the Chief Researcher's note, not on the rest of Loom.
- §2 rests on register entries in public PPRs. No document gives the count for a real part, and the desktop and laptop Zen 5 parts are not covered.
- §3: nothing settles the disagreement. The Chief Researcher searched later on 2026-12-11:
  - Intel's addresses still serve SDM -093;
  - no erratum on it, and no current list of the manual's documentation changes, was found;
  - two 2026 Intel specification updates (914196 revision 003 and 913965 revision 001) refused the request, so they were not read. No download is needed, since the ruling keeps to what both volumes allow.
  - Vol. 4's model tables refer back to Vol. 3 §17.4.5, which suggests Table 2-2 is the one that lags. That is an inference, not a finding.
- The kernel was read at `4f1fe3c3` at the lines the findings cite, not reviewed.
