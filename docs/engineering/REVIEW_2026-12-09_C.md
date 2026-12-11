# TASKS item 287, area C: the SDK, services, `xtask`'s gates, VIDL, the alpha package, tests and CI

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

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

## Second pass: C287-C5 to C287-C30

| | |
|---|---|
| Pinned commit | `4f1fe3c3bc41417dea75574a061a3c8d0f1ffa82`, the same as the first pass |
| Who read it | AI sessions only. Six primary readers each read one group of units. Three second readers then tried to refute every finding |
| Review | **No person reviewed it.** It built, ran, booted and changed nothing. No other system's source was read |
| What it never opened | `tests/vnbf-nversion/compare` and `tests/vnbf-nversion/second`; `developer-tools/vnbf-pack` and `developer-tools/vnbf-sign`, which belong to area B; any coverage or lcov file, which here includes `xtask/src/coverage.rs` and `xtask/src/coverage/`; the signing and tamper functions in `xtask/src/main.rs`: `tamper_scenario`, lines 7893 to 8100, and lines 8900 to 9100 |
| **Two lines seen from inside the exclusions** | Two greps printed a single line from inside those exclusions: `main.rs:8093`, and the file name `tests/vnbf-nversion/second/src/build.rs`. Neither was opened or used. The cloud readers are on neither side of the clean room, so no writer is exposed. Later cloud briefs say to grep with the excluded ranges filtered out (the Founder session's ruling 5 of 2026-12-11) |
| How it came here | Copied by the Founder session on 2026-12-11 from the thread's preview, wording unchanged and the markdown and code marks lost. The coordinating session restored the code marks and the lists |
| Severity | Each finding gives the severity the second reader settled on. Almost every finding is latent: nothing in the tree triggers it today. The exceptions are C287-C5, C287-C14 and C287-C27 |

| Id | Severity | TASKS |
|---|---|---|
| C287-C5 | Low; can pass a bad change today | 317 |
| C287-C6 | Low | 319 |
| C287-C7, C8 | Low | 321 |
| C287-C9 | Low | 320 |
| C287-C10 | Low | 319 |
| C287-C11 to C13 | Low; C12 info to low | 321 |
| C287-C14 | Low; can pass a bad change today | 317 |
| C287-C15 to C26, C28 to C30 | Info to low | 321 |
| C287-C27 | Info; the ADR over-claims | A records fix; TASKS item 22 builds what it claims |

### The boot test's judge (`developer-tools/xtask/src/main.rs`)

**C287-C5. A failure to build the scheduling domains passes CI's KVM boots.** Low. Confirmed; the second reader found its scope wider than first claimed.
- **Where:** `boot_failures` (`main.rs:4485-4603`), `domain_markers` (1688-1712), `check_kernel_boot` (3873-3904), and `framekernel/src/kernel.rs:1769-1772, 1838, 1851-1858`.
- **Evidence:**
  - The kernel ends its domains line with ": scheduling domains failed". That phrase is not in `boot_failures`.
  - Under KVM, the "from:" and capacity lines are matched by their start only.
  - The default verdict marker, " of N proofs passed", matches a degraded verdict too.
- **How it fails:** in a KVM boot the kernel can refuse the PPTT. Its domains line then reads "PPTT not used: <rule>", the findings show no fault, and the proof fails. The boot still passes. This covers CI's KVM job (`ci.yml:301`) as well as machines that need `INTUENCE_BOOT_MATRIX_ANY_COUNT`.
- **What limits it:** under TCG the exact capacity line catches the failure.
- **Fix:** add the phrase to `boot_failures`. A check that every Report or Withdraw proof's failure phrase is listed would stop the next gap of this kind.

**C287-C6. The signature-refusal controls stop reading at the rejection line, so they never show that the kernel was not entered.** Low. Confirmed; the primary reader claimed Medium.
- **Where:** `refusal_scenario` (`main.rs:5211-5241`), the judge loop (9681-9712), `verdict_so_far` (4704-4717). The refusal scenarios in `first_program.rs:252` and `:261` have the same gap.
- **Evidence:** these scenarios have neither `quiet` nor `check`. The loop stops once "intuence-boot: kernel rejected: …" appears, and QEMU is then killed. The failure words, such as "intuence-kernel:", are searched only in the text read so far.
- **How it fails:** suppose a loader regression logs the rejection and then enters the kernel anyway. Every refusal control would still pass.
- **What limits it:** today's loader returns at once on a rejection (`boot/uefi/src/main.rs:309-315`).

**C287-C7. The alpha's refused-processor scenario does not judge output that arrives during its quiet window.** Low. Confirmed in part.
- **Where:** the quiet loop (`main.rs:9735-9751`) and `alpha.rs:218-235`.
- **Evidence:** output that arrives in the quiet window is only appended to what was read; the failure list is never applied to it. `panic_boot` and `stack_overflow` cover this with their own checks. The alpha's refused scenario has only `check_screen` (`main.rs:5117-5160`), which compares the screen with the serial log.
- **How it fails:** a failure line printed after the refusal passes. That goes against the scenario's own documentation: "nothing comes after the line".

**C287-C8. The no-generator machine accepts its verdict by substrings, and forgives the failure words of other proofs.** Low. Confirmed in part.
- **Where:** `main.rs:1951-2008` and `serial.rs:51-60`.
- **Evidence:** the markers are matched in order, as substrings anywhere in the log. The scenario drops four failure phrases and has no `check`. The marker "; 9 did not run; failed: " pins only the number of proofs that did not run.
- **How it fails:** any further Report proof that fails without one of the listed failure phrases still passes. Scheduling domains is one (C287-C5), and so are virtio-net's other failure modes.
- **Correction:** the network card already fails on this machine, so the first reader's example does not apply.
- **Fix:** match the whole verdict line.

### The fuzz harness (`tests/fuzz/harness`)

**C287-C9. The loader's fuzz path never judges what `kernel::verify` accepts.** Low. Confirmed in part; the primary reader claimed Medium.
- **Where:** `vnbf.rs:761-771`. Over-claimed in `lib.rs:13-16`.
- **Evidence:** when `verify` returns `Ok` with developer mode off, the harness only places the image. It never checks that the image has a signer, or that its signature block verifies.
- **How it fails:** a loader change that accepts a badly signed KRN outside developer mode is not caught by `loader_place` or `vnbf_image_built`.
- **What limits it:** `boot/uefi/src/kernel/tests.rs:121, 158, 237`, and the boot refusal scenarios.

**C287-C10. The signature fuzz targets throw away every verifier's result.** Low. Confirmed.
- **Where:** `signature.rs:278-281` and `316-336`.
- **Evidence:** every verifier call is wrapped in `let _ =`. The module itself states that "a fuzzed signature never verifies", which would make an assertion free.
- **How it fails:** an Ed25519 or ML-DSA-87 verifier that accepts a forged signature passes the `signature`, `signature_built` and `vnbf_image` targets.
- **What limits it:** the Wycheproof and ACVP known-answer tests in `security/crypto/tests/kat`.

**C287-C11. The network fuzz targets do not follow the kernel's real order, and skip `qemunet`.** Low. Confirmed.
- **Where:** `dhcp.rs:3, 8-15, 455-494`; `tftp.rs:190-206`; `network.rs`. Compare `framekernel/src/virtionet.rs:1583-1614`.
- **Evidence:** the harness runs ARP before DHCP; the kernel runs DHCP first. No harness calls `qemunet`'s checks on received frames: `udp_in`, `echo_reply_in`, `read_past_header`, `while_requesting`, `is_plan` and `ack_matches`. `tftp::datagram_for` is a hand copy of `udp_in`.
- **How it fails:** a defect in that code, which reads device input, is never fuzzed.
- **Records:** "in the proof's own order" over-claims. It appears in `dhcp.rs:3`, `lib.rs:27`, `tests/fuzz/Cargo.toml:201` and `targets/dhcp_client.rs:1`.

**C287-C12. Four harnesses have no negative control.** Info to Low. Confirmed in part.
- **Evidence:** no test shows that the assertions in `vnbf`, `vcbor`, `signature` or `aml` can fire. There is no `#[should_panic]` test and no `catch_unwind` control, except for ML-DSA-65's (`harness/src/tests.rs:311-346`).
- **Context:** those four harnesses do have positive tests in `tests.rs`. Other harnesses carry 3 to 15 `should_panic` tests each.

### `xtask`'s source gates

**C287-C13. The AML allocation gate misses several forms that allocate.** Low (Medium if this gate is the only control). Confirmed; latent.
- **Where:** `amlalloc.rs:52-95` and `121-177`.
- **Evidence:** the gate does not refuse `From::from(..)`, `Vec::<T>::from` and `<Vec<T>>::from`; `Into::into(..)`, since only `.into(` is caught; `partition` and `unzip`; `str::to_lowercase`, `to_uppercase`, `replace` and `replacen`.
- **How it fails:** each of these allocates infallibly, outside the interpreter's charged memory, while it runs firmware AML.
- **No backstop:** the no-panic check's allowance of `handle_error` for this crate covers these calls too.
- **Records:** "refuses every growing form" over-claims.

**C287-C14. In CI the document gate's history half reads only one commit.** Low. Confirmed.
- **Where:** `documents.rs:306-339` and `ci.yml:116-119`.
- **Evidence:** the check job's checkout has no `fetch-depth`, so it is one commit deep. Nothing detects a shallow clone. Merges are merge commits (`REVIEW_T137_2026-11-23.md:186`, `TASKS.md:6744`).
- **How it fails:** a pull request that adds a forbidden file and deletes it in a later commit passes CI, and the file is then in `main`'s history.
- **Fix:** use `fetch-depth: 0` in that job, or fail when the clone is shallow.

**C287-C15. The TSA gate does not see an instruction given as bytes.** Low. Confirmed.
- **Where:** `tsa.rs:297-302`.
- **How it fails:** `.byte 0xf4` (HLT without VERW), or SYSRETQ given as bytes, passes. The gate's "cannot see" list (:29-30) does not say so, although `mnemonics.rs:18` documents the same gap for its own gate.
- **No backstop:** the image's disassembly check does not cover it either.

**C287-C16. The `preserves_flags` gate and the TSA gate split assembly statements only at `\n` and `;`.** Low to Info. Confirmed for the gates.
- **Where:** `asmflags.rs:250, 307` and `tsa.rs:198`.
- **How it fails:** `"cli\ror eax, 1"` is read as `cli`.
- **Not checked here:** whether LLVM ends a statement at a bare `\r`.

**C287-C17. The §11 lint does not refuse `CARGO_CFG_TARGET_OS` or `TARGET` in a build script.** Low to Info. Confirmed; latent.
- **Where:** `targetcfg.rs:35-37` and `110-118`.
- **Context:** no build script exists in the tree today.

**C287-C18. The listed-names gate can be passed with renames, glob imports and functions used as values.** Low. Confirmed; latent.
- **Where:** `listed_names.rs:316-379`.
- **Forms that pass:** `use intuence_abi::*;`; `use … as …`; `let f = UserSpace::write_frame;`; a type alias for `Process`.
- **What limits it:** the kernel's per-call pin backs up the system-call numbers. `write_frame` has no run-time backstop.

**C287-C19. The per-CPU gate misses a renamed `PerCpu` and a static made by a macro.** Info. Confirmed in part.
- **Where:** `per_cpu.rs:270-276` and `321-332`.
- **Already accepted:** the run-time stop (`framekernel/frame/src/percpu.rs:18-22`).

**C287-C20. The host-tools gate does not follow `#[path]` or `include!` out of `src`, nor a tests module that is not `cfg(test)`.** Info. Confirmed in part; latent.
- **Where:** `host_tools.rs:1066-1074`. Its "cannot see" list (:110-141) does not name these.

**C287-C21. The interface freshness gate compares only the generated `src/`.** Info. Confirmed in part.
- **Where:** `interfaces.rs:64-84`.
- **How it fails:** a hand edit to a generated crate's `Cargo.toml` (features, or a build key) is not caught.

### VIDL

**C287-C22. A used library's handle types are fingerprinted by name only.** Low. Confirmed.
- **Where:** `fingerprint.rs:94-99`, `sema.rs:229-265` and `codegen/rust.rs:2504-2520`.
- **How it fails:** renumbering the transfer right or the channel object in `system.kernel` changes the checks that `system.directory`'s server makes, but `system.directory.lock` stays the same.
- **Records it contradicts:** `fingerprint.rs:33-36`, `VIDL.md` §13 and `interfaces.rs:7-9`.
- **What limits it:** `system.kernel.lock` changes, and the regenerated `sdk/directory/src` shows up in the same commit.
- **Refuted:** the primary reader's other point. `vidl fingerprint --lock` without `--update` exiting 0 at major 0 is what `VIDL.md` §13 specifies, and `xtask`'s `interfaces::recorded` is the gate.

### Supply chain, builds and records

**C287-C23. A hand-added audit in `imports.lock` passes the vet gate.** Low. Confirmed in part; the primary reader claimed Medium.
- **Where:** `supply_chain/vet.rs:444-450` and `1084-1131`.
- **Evidence:** `--locked --frozen` trusts the committed lock, and `lock_problems` checks only its shape. The rule "never edited by hand" is written down only (Q14-1).
- **How it fails:** a forged audit entry makes an unaudited host-only crate count as vetted.
- **What limits it:** the daily `--propose` report shows "imports.lock changed" and "new: <crate>". It does not fail.

**C287-C24. No gate refuses a source replacement or `[patch]` in `.cargo/config.toml`.** Low. Confirmed.
- **Where:** `supply_chain.rs:1057-1059` refuses `deny.exceptions.toml` because it widens the policy. Nothing reads `[source.*]`, `replace-with` or `[patch]`.
- **How it fails:** a replacement source would keep crates.io as the lock's source, so cargo-deny's and vet's checks of sources would still pass.
- **Not checked here:** Cargo's own behaviour with a vendored source.
- **What limits it:** a vendored tree would be visible in review.

**C287-C25. The reproducible-build gate does not build the alpha's kernel.** Info. Confirmed in part.
- **Where:** `package.rs:9-12`, `reproducible.rs:77-83` and `alpha.rs:167-169`.
- **What limits it:** `package.yml`'s same-bytes job compares the whole package across hosts.
- **What remains:** that job is not one a merge needs, it runs only when its paths change (C287-C1), and nothing builds the alpha twice on one host.

**C287-C26. The host's disk check needs only one changed block.** Low. Confirmed in part.
- **Where:** `disk.rs:273-300`, called from `package_test.rs:353` and `main.rs:3850`.
- **Evidence:** the blocks the guest says it wrote (CACHE, RESERVED, per-CPU, POLLED) are checked only by the guest's own markers.
- **Not an over-claim:** the code's documentation is accurate.

**C287-C27. ADR-0017 Z10 records overflow checks as on, but the release build has none.** Info. Confirmed.
- **Where:** `docs/adr/ADR-0017-speculation-processor-hardening.md:135`, and the root `Cargo.toml` `[profile.release]` at 177-180.
- Already tracked as not started (TASKS item 22, line 235). Only the ADR over-claims.

**C287-C28. A done physical-hardware row can point at a directory instead of a record.** Low to Info. Confirmed; latent.
- **Where:** `requirements.rs:1166-1172, 1394-1400` and `1747-1769`.
- **How it fails:** `file:docs/hardware/records/` passes the existence check. Reading it as text fails, and a failed read counts as "nothing missing". A non-UTF-8 record passes the same way.
- **Context:** no row has the environment `hw` today.

**C287-C29. A newer run of the processor sweep can replace the weekly one while it waits.** Info. Confirmed in part.
- **Where:** `processor-sweep.yml:12-26`.
- **Evidence:** the schedule, manual starts and pull requests share one concurrency group.
- **How it fails:** the replaced run shows as cancelled, and nothing alerts on it.

**C287-C30. The fuzz seal's pin is documented as OpenSSL's output but compared as lower-case hex.** Info. Confirmed. It fails closed.
- **Where:** `fuzz/seal.rs:23-24` and `214-215`.

**Noted but not checked by a second reader (no finding):**
- The VIDL hostile corpus does not drive the dispatchers' own refusals: capability, minor, no hello, and the hello itself. `tests/programs` does.
- In `seal.rs:362-367` the modulus bit count can over-count a non-minimal INTEGER. The pin is checked first.
- `manifest_version_lint` (`main.rs:8552-8597`) misses a section header that has a trailing comment.

### Units still unread after both passes

- **`xtask/src/main.rs`:** lines 1-78, 94-530, 1001-1369, 1401-1643, 1761-1834, 2511-2637, 2742-3045, 3076-3599, 3713-3818, 5246-5722, 6801-7418, and its tests at 10118-13201. The excluded ranges stay unread by rule.
- **`xtask`, test modules:** the tests of `supply_chain`, `vet`, `settings`, `json`, `corestubs`, `host_tools`, `panic_counts`, `listed_names`, `reproducible`, `image`, `package_test`, `kani`, `loom` and `requirements`.
- **`xtask`, in part:** `fences.rs` 560-2115; `stack_depth.rs` 140-540 and 816 on; `host_tools.rs` 200-783, 962-1060 and 1240 on; `corestubs.rs` 520 on; `doctests.rs` most of it; `process_tree.rs` 200 on; `panic_boot.rs` 80 on; `late_ap.rs`, `specifications.rs` and `expected_warning.rs` everything past the header; `image_inputs.rs` 420 on; `toolchain.rs` parts; `scratch.rs` 200 on; `disk.rs` 340 on; `turns.rs` locking; `evidence.rs`, `screen.rs` and `second_monitor.rs` parts; `typed_keys.rs` all.
- **`xtask`, read only in part:** `kani.rs` and `loom.rs` (their `CONTROLS` tables and their middles); `requirements.rs` lines 130-887; `aml_oracle.rs`, `aml_oracle/qemu.rs` and `bench.rs`, mostly unread; `progress.rs`, `costs.rs`, `product_name.rs` and `product_name/*` past their headers; `roadmap.rs` 440 on.
- **The coverage gate:** `coverage.rs` and `coverage/` were excluded by caution as possible coverage files.
- **VIDL:** `parse.rs`, `ast.rs`, `model.rs`, `diag.rs`, `codegen/doc.rs`; `codegen/rust.rs` at 1200-1245, 2880-3140 and 3340-3466, which hold the channel client and the crate assembly; the rest of `c.rs`, `lex.rs`, `wire.rs` and `corpus.rs`; parts of `sema.rs`; `src/tests/*`, most of `tests/generated.rs`, `tests/programs/*` and `tests/fixtures/*`.
- **The fuzz harness:** `pci.rs`, `virtio.rs`, `virtqueue.rs` and `vcbor.rs`; the writers in `acpi.rs` and `aml.rs`; the rest of `nvme.rs`, `spcr.rs`, `signature.rs`, `dhcp.rs` and `tftp.rs`; `examples/*`; the contents of the seeds and dictionaries.
- **Other tests:** `tests/emulator/reserved-memory`: `lib.rs` 620 on, and most of `main.rs`. The `Cargo.toml` files of `tests/kernel`'s `first-frame`, `pin-program` and `typed-keys`.
- **The alpha package:** `tests/start_script.rs`.
- **The SDK:** `sdk/examples/messages/*`; `sdk/interfaces/*.iface`, read only through the VIDL reader's checks.
- **Developer tools:** `developer-tools/bench`: `test_latitude.py`, `collect-firmware.ps1` and most of `latitude.py`; `developer-tools/toolchain/verify.sh`: about lines 140-220, 300-540 and 760 on.

### The coordinating session's reading of the second pass (2026-12-11)

No person has reviewed this reading.
- **C287-C5: confirmed.** ": scheduling domains failed" is in `framekernel/src/kernel.rs` (about 1857) and nowhere in `boot_failures` (`main.rs:4485-4603`, read by that range alone).
- **C287-C14: confirmed.** The `check` job's checkout (`ci.yml:121-123`) sets `persist-credentials` and no `fetch-depth`.
- **C287-C27: confirmed.** The root `Cargo.toml`'s `[profile.release]` turns no overflow checks on. Frame pointers, the row's other half, are on through `.cargo/config.toml`'s `-C force-frame-pointers=yes`. ADR-0017 Z10 gains a dated note.
- **C287-C9 does not go to lane D.** `tests/fuzz/harness/src/vnbf.rs` is the harness behind the `vnbf_image` and `vnbf_image_built` targets (and `loader_place`), which lane D's clean room closes. So C9 is TASKS item 320, for a lane on neither side of the clean room. C6 and C10 go to lane D (TASKS item 319), with lane D's usual rule for `main.rs`: grep the function boundaries first, and stop if a fix needs a signing or tamper body.
- **The coverage gate** (`coverage.rs` and `coverage/`): when area C's remaining units are read, a local session on neither side of the clean room reads them, and is then never given a task on either side, as the 287 contract says of any reviewer who reads both sides. Until then they are named here as not read.
- **The other findings** were not read by the coordinating session. They are TASKS item 321, one batch at normal priority after the alpha, to be read again when built.
