# TASKS item 287, area C: the SDK, services, `xtask`'s gates, VIDL, the alpha package, tests and CI

| | |
|---|---|
| Pinned commit | `4f1fe3c3bc41417dea75574a061a3c8d0f1ffa82` (`main`, 2026-12-11) |
| Who read it | AI sessions only, in a cloud thread of the owner's Claude Project: one primary reader and two independent second readers, each of which tried to refute the findings |
| Review | **No person reviewed it.** Nothing was built, booted or changed |
| Not read, as the contract requires | `tests/vnbf-nversion/compare` and `tests/vnbf-nversion/second`, the signing and tamper functions in `developer-tools/xtask/src/main.rs`, and every coverage or lcov file. No other system's source was read |
| How it came here | The cloud thread cannot message a local session. The Founder session copied its findings file from the thread's preview on 2026-12-11, wording unchanged and the markdown and code marks lost. The coordinating session restored the lists and the code marks. The words are the reviewers' |
| Numbered by | The coordinating session, on 2026-12-11, after reading each finding against the cited lines (the last section), under the Founder session's rulings of that day (owner item 440) |

| Id | Severity | TASKS |
|---|---|---|
| C287-C1 | Low, confirmed | 306 |
| C287-C2 | Low to Medium, confirmed | 307, and the records of items 285 and 289 |
| C287-C3 | Low, confirmed in part | 314 |
| C287-C4 | Info to Low, confirmed for `cargo-fuzz` | 315 |

## C287-C1. The package test misses changes to the kernel's and the loader's crates outside `framekernel/` and `boot/` (Low, confirmed)

**Where:** `.github/workflows/package.yml:20-40` and `:45-65`. Also `developer-tools/xtask/src/package_test.rs:2179-2215`.

**Evidence:**
- The only crate globs in the two path lists are `framekernel/**` and `boot/**`.
- The kernel and the loader also link these crates, none of which the lists name:
  - `runtime/abi` and `runtime/version`;
  - `firmware/acpi/{tables,aml,spcr}`;
  - `runtime/vnbf/{format,merkle,verify}`;
  - `security/crypto` and `security/random`;
  - `sdk/directory`;
  - `ui/rendering`.
- The lists also leave out the root `Cargo.toml`, `Cargo.lock`, `developer-tools/vnbf-sign`, and `xtask`'s `image.rs`, `settings.rs` and `main.rs`, which build the package.
- The dependencies are declared in `framekernel/Cargo.toml:24-44`, `boot/uefi/Cargo.toml` `[dependencies]`, and the root `Cargo.toml:111-121`.
- The host test checks only that the two lists are equal and that they name the two globs.

**Failure:**
- A pull request that changes only `security/crypto` (the loader's signature checks) or `ui/rendering` (the alpha's page) merges without the package being started on the macOS or Windows hosts.
- This goes against TASKS item 293's promise: "a change of the kernel or the loader is started on every host".

**Mitigation:** `ci.yml` has no path filter. Its Linux boots and its macOS image comparison still run on every pull request.

**Second reader:**
- Confirmed.
- Corrected one point: `runtime/keys` is only a dev-dependency.
- Found no record that this gap was accepted.

## C287-C2. TASKS item 289's PS/2 decoder fuzz target never landed, and nothing shows it as owed (Low to Medium, confirmed)

**Where:**
- `docs/engineering/TASKS.md:1507`: K1 is to come "with its fuzz target in CI's matrix".
- `TASKS.md:1511`: item 289 is recorded as Landed.
- `TASKS.md:16357`: the target and control C289-3 are deferred to "K1's second hand-over".
- `.github/workflows/ci.yml:453-476` and `tests/fuzz/targets/`.

**Evidence:**
- There is no PS/2, scancode or keyboard target in the targets folder, in `tests/fuzz/Cargo.toml`, in `fuzz.rs`, or in the CI matrix.
- The deferral's conditions are met: item 290 landed (PR 305), and item 285's targets are in the matrix.
- No other document mentions C289-3 or the second hand-over.
- The second reader found more: ADR-0022's threat table (about lines 187, 197 and 222) names a CI fuzz target of the decoder (KB11) and its planted-fault control as the check for malformed controller bytes.

**Failure:**
- An accepted ADR's threat check does not exist, while the decoder runs in ring 0 on keyboard bytes since K3 landed.
- The records say the item landed whole, which over-claims.

**Mitigation:**
- `framekernel/src/ps2/tests.rs:258` covers all 65,536 two-byte prefixes.
- `ps2/tests.rs:276` is a seeded mutation property test.
- The decoder's state is bounded, so these tests cover most of what fuzzing would find.

The second reader suggests Low, or Medium if the records' accuracy is weighted heavily.

**Side note from the second reader:** item 285's TASKS entry has no "Landed" line, although its targets are on `main`.

## C287-C3. The judge of the required "merge rule" check does not hold the job list (Low, confirmed in part)

**Where:** `developer-tools/xtask/src/merge_rule.rs:245-260` (`refusals`), with `JOBS` at `:191-212`. Also `.github/ci/merge-rule.sh:31-46`.

**Evidence:**
- The judge is built from the base branch's tip.
- It requires results only for the `Always` jobs, `changes` and `check`.
- It never compares the jobs it receives in `NEEDS` with its own `JOBS`.
- The only check of `ci.yml` against `JOBS` is `gate()`. That runs inside `check`, from the pull request's own tree.

**Failure:**
- A pull request can delete the fuzz job from `ci.yml` and from `JOBS` in its own `merge_rule.rs`.
- The base tip's judge then still passes it.
- So the claim that "a change to the rule does not judge itself" is wider than what the judge protects.

**Already documented and accepted:** GitHub runs a pull request's own workflow file, so such a pull request can replace the judge altogether. `merge_rule.rs:13-15` says so, and so do TASKS item 229's Limits.

**Remedy:** have `refusals` require a result for every job in its own `JOBS`. It is cheap.

## C287-C4. `cargo-fuzz` is installed with a version pin only (Info to Low, confirmed for `cargo-fuzz`)

**Where:** `ci.yml` (the fuzz job, about line 487): `cargo install --locked cargo-fuzz --version 0.13.2`.

**Evidence:**
- `install-cargo-deny.sh` and `install-cargo-vet.sh` pin the `.crate` file's SHA-256 and check where its lock's crates come from.
- Nothing comparable is done for `cargo-fuzz`, and no ruling records why it is treated differently.
- `fuzz.rs:1061-1073` checks only the version string the installed tool reports.

**Failure:** only a compromise of the crates.io registry or its index after review would matter here. Cargo's own index checksum and crates.io's immutable versions cover the rest.

**Refuted for `kani-verifier`:** its version-only pin is accepted on record, in `REVIEW_T143_2026-11-26.md:175` and finding R143-13.

**Remedy:** pin `cargo-fuzz` the way `cargo-deny` is pinned, or record a ruling like R143-13.

## Read, with no finding

- `services/directory`, all of it.
- `sdk/directory`: `vidl_rt.rs`; the directory's generated server and client; the decoders in `system_kernel/types.rs` (`ReadSizes`, `ReceivedHandle`, the bit sets and the enums).
- VIDL: the semantic checks for methods that do not return and for capabilities, and the code that generates the kernel's dispatcher, in part.
- The alpha package: `start.sh`, `start.cmd`, and the template filling in `launcher.rs`.
- `xtask`'s gates: `merge_rule.rs`; `unsafety.rs` (its scan and its layers); `mnemonics.rs`; `provenance.rs` (its design); `issues.rs` (planning and apply); `fuzz.rs` (its run, the hidden log and the order of the seal).
- CI:
  - `issues.yml`, `public-index.yml`, `advisories.yml` and `package.yml`;
  - `ci.yml`'s triggers, permissions, `changes`, processors, fuzz and merge-rule jobs;
  - the CI scripts `install-rust`, `install-qemu`, `install-qemu-windows`, `install-cargo-deny`, `install-kani`, `last-passed`, `merge-rule` and `checkout-unchanged`;
  - `public-index/build.py` (its boundaries);
  - `deny.toml`.

## Not read (units still owed)

- `xtask`: `main.rs`, apart from the excluded functions; `bench`, `kani`, `loom`, `requirements`, `product_name`, `aml_oracle`, `progress`, `package_test`, `turns`, `reproducible`, `supply_chain` and `vet`, `stack_depth`, `image` and `image_inputs`, `host_tools`, `costs`, `alpha`, `toolchain`, `corestubs`, `fences`, `asmflags`, `per_cpu`, `settle`, `icr`, `tsa`, `interfaces`, `documents` and the rest.
- VIDL: most of `codegen/rust.rs`; `codegen/c.rs` and `doc.rs`; most of `sema.rs`; the parser and `fingerprint.rs`; its tests.
- The alpha package: `download.rs`, `zip.rs`, `contents.rs`, `machine.rs`, `manifest.rs`, `notices.rs`, `emulator.rs`, and its tests.
- Tests: the fuzz harness (`tests/fuzz/harness`, about 16,000 lines), `tests/emulator`, `tests/kernel` and `tests/toolchain`.
- Other developer tools: `bench` (Python), `toolchain/verify.sh`, `vnbf-pack` and `vnbf-sign` (area B's signing tools).
- CI: `processor-sweep.yml`; the rest of `ci.yml`'s jobs; the CI scripts `boot-step-durations`, `processor-report`, `processor-coverage`, `enable-kvm`, `install-cargo-vet` and `package-test`.
- SDK: `sdk/examples` and the `.iface` files, beyond the directory's.

## The coordinating session's reading (2026-12-11)

No person has reviewed this reading.

- **C287-C1: confirmed.** Both path lists in `package.yml` (20-41 and 46-67) name `framekernel/**` and `boot/**` and no other crate, nor the root `Cargo.toml` or `Cargo.lock`.
- **C287-C2: confirmed.** `tests/fuzz/targets/` holds no PS/2, scan-code or keyboard target, and TASKS item 289's contract still says the target and C289-3 wait for K1's second hand-over, which never came. Item 289's Landed line is corrected and item 285's added in the same records pull request as this file.
- **C287-C3: confirmed.** `refusals` (`merge_rule.rs:246-260`) requires a result only for `always()`'s jobs, and checks the results it is given against nothing else.
- **C287-C4: confirmed.** `ci.yml:486-487` installs `cargo-fuzz` 0.13.2 with `--locked` and a version alone.
