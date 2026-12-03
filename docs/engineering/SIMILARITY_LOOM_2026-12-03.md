# Similarity check 6: the lock library and its models, against Loom (2026-12-03)

| | |
|---|---|
| Required by | CLAUDE.md §3 and §6; TASKS item 224, check 6 |
| Checked | On `main` at `742b3759`: the 15 source files of `origin-sync`, `framekernel/frame/sync` (18,751 lines), its models and tests included |
| Against | Loom 0.7.2, whole: the 46 source files of its `src` and the 20 of its `tests`, as Cargo unpacked the approved dependency on this machine. MIT |
| Checked by | The CTO session, an AI. It writes no project code, now or later. **No person has reviewed this check** |
| The download | None. Loom is the approved, host-only build dependency of the models (CLAUDE.md §5) |
| Result | **No copied code or wording was found.** The models call Loom, so its names appear in them by design |
| Sign-off | Not asked for yet. The owner is asked once, for checks 1 to 6 together |

The limits are those of check 1's report. One is smaller here: both sides are Rust, so text can be compared directly.

## Controls

One Loom test, `fence_hazard_pointer`, was planted in three forms, and compared with 72,007 real pairs. No translation was needed, since the language is the same.

| Planted | Shape | Names | Runs of 8 code words | Runs of 12 |
|---|---|---|---|---|
| The test as it is | 4.08, caught | 4.03, caught | 62 of 65 | 58 of 61 |
| With every name changed | 4.08, caught | 0.00, missed | 0 | 0 |
| With its statements reordered | 3.39, caught | 4.03, caught | 27 of 65 | 18 of 61 |
| **The project's files** | **3.11 at best** | **2.59 at best** | **12 of 40,590** | **0 of 43,507** |

## What the aids found

- **The 12 shared runs of eight words** are the ordinary Rust for importing Loom's types, for `use`-ing atomic orderings, and for the signatures of `Deref` and `DerefMut`. None is longer than eleven words.
- **Comments and messages:** no run of five words is shared.
- **The highest-scoring pairs** are tests that share a form: make shared values, start a thread, check what each side saw. They test different things.

## Read side by side

Two pairs of tests: the project's `wait_queue_boot_flow_polls` beside Loom's `fence_hazard_pointer`, and `rwlock_writer_excludes_readers` beside `rwlock_read_one`. Also the part of `src/sync/atomic/bool.rs` that the records name. Everything else was covered by the aids.

The file the records name was read on 2026-11-08 to say what Loom's model leaves unproved. It wraps Loom's own atomic type. The project's lock library has no such wrapper: it uses the standard atomics, and Loom's in its models.

## Sign-off (CLAUDE.md §3, decision item 121)

| | |
|---|---|
| Checked by | The CTO session (an AI that writes no project code), 2026-12-03 |
| Signed off by a person | Not yet |
