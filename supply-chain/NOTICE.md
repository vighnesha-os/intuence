# The cargo-vet stores: what they quote, and from whom

This folder holds one cargo-vet store for each lock file in the repository (owner item 422; TASKS item 214):

- `repository/` for `Cargo.lock`;
- `fuzz/` for `tests/fuzz/Cargo.lock`;
- `loom/` for `developer-tools/xtask/src/loom.lock`.

CI's job `audits (cargo-vet)` checks every third-party crate in those locks against them. Every one of those crates is host-only: it runs on the development machine and on CI, and nothing of it ships in Intuence Operating System (CLAUDE.md §5).

## The audit sets imported

Each store's `imports.lock` copies, word for word, the audits of these sets that its crates use. cargo-vet writes the file, and no one edits it by hand. The audits are the organisations' own work, under each set's licence. Intuence Operating System has audited none of these crates: an exemption in `config.toml` says so where no imported audit covers a crate.

| Set | Address | Licence | Imported |
|---|---|---|---|
| `bytecode-alliance` | https://raw.githubusercontent.com/bytecodealliance/wasmtime/main/supply-chain/audits.toml | Apache-2.0 WITH LLVM-exception | 2026-12-08 |
| `embark-studios` | https://raw.githubusercontent.com/EmbarkStudios/rust-ecosystem/main/audits.toml | Apache-2.0 | 2026-12-08 |
| `google` | https://raw.githubusercontent.com/google/supply-chain/main/audits.toml | Apache-2.0 | 2026-12-08 |
| `mozilla` | https://raw.githubusercontent.com/mozilla/supply-chain/main/audits.toml | Apache-2.0 | 2026-12-08 |
| `zcash` | https://raw.githubusercontent.com/zcash/rust-ecosystem/main/supply-chain/audits.toml | Apache-2.0 | 2026-12-08 |

The licence in the table is the one each organisation publishes its own audits file under, as its repository's licence files said on 2026-12-08. Intuence Operating System relies on that Apache-2.0 grant.
- `embark-studios`, `mozilla` and `zcash` also offer MIT.
- `google`'s address now redirects to its repository's new name, `google/rust-crate-audits`.
- The stores were written from the imports as they stood on 2026-12-08, by CI's `--propose` run 48027768249.

The Bytecode Alliance's set is licensed under Apache-2.0 with the LLVM exception. The Apache License 2.0's text is in this repository's `LICENSE-APACHE`. The exception only adds permissions. Its text closes wasmtime's `LICENSE`: https://github.com/bytecodealliance/wasmtime/blob/5fdd7a904a8bc40d1e37aec6f2bf7c7a532d70ea/LICENSE

A set whose own file is under another licence is not imported. Adding one is a new decision.

## Aggregated sets

Three of the sets are aggregates. Each organisation gathers the audits of several projects into its one file, and cargo-vet records in each imported entry's `aggregated-from` the upstream file it came from. Intuence Operating System relies on the aggregator's grant in the table above.

The upstream files that the stores' entries come from, each with its own licence as found on 2026-12-08:

- **`google`,** aggregated in `google/rust-crate-audits` under Apache-2.0:
  - https://chromium.googlesource.com/chromiumos/third_party/rust_crates/+/refs/heads/main/cargo-vet/audits.toml?format=TEXT: **no licence stated.** The repository has no licence file at its root or beside the file, and its READMEs state none.
- **`mozilla`,** aggregated in `mozilla/supply-chain` under Apache-2.0, with an MIT licence file beside it:
  - https://raw.githubusercontent.com/mozilla-firefox/firefox/main/supply-chain/audits.toml: **no licence identified.** GitHub reports NOASSERTION, and the repository's `LICENSE` points to its licence page. The repository's default licence is MPL-2.0.
  - https://raw.githubusercontent.com/mozilla/glean/main/supply-chain/audits.toml: **MPL-2.0.**
  - https://raw.githubusercontent.com/mozilla/cargo-vet/main/supply-chain/audits.toml: Apache-2.0 or MIT.
- **`zcash`,** aggregated in `zcash/rust-ecosystem` under Apache-2.0 or MIT:
  - https://raw.githubusercontent.com/zcash/librustzcash/main/supply-chain/audits.toml: MIT or Apache-2.0.

**A stated limit.** Some entries in the `mozilla` and `google` aggregates come from upstream files under MPL-2.0 or with no stated licence. Entries that people outside those organisations wrote under MPL-2.0 may not have been the aggregator's to relicense. Intuence Operating System accepts that risk for this data: only CI reads it, and nothing of it ships (the Founder session's ruling of 2026-12-08).

**If a rights holder objects,** or the project's owner or attorney rules otherwise, the `mozilla` and `google` imports are dropped. The stores are regenerated without them, read again before they are committed, and committed through a reviewed pull request.

## Reviewers' names

The `imports.lock` files hold the imported audits' text as published. cargo-vet copies it as it imports the audits, and no one edits it:

- `who`: a reviewer's name, often with an e-mail address;
- `user-id`, `user-login` and `user-name`: a publisher's crates.io account;
- `notes`: the audit's own words, which in a few places name other people.

These stand in the `imports.lock` files of this folder and nowhere else in the repository (owner item 514). The one list of where they may stand is `IDENTIFIER_EXCEPTIONS`, and `cargo xtask vet-gate` holds the tree to it. They are third-party data under each set's licence, as published by its organisation for other projects to import.

**To be removed.** A person named here may ask to be removed, and a rights holder may object to the licence of what is quoted. Please do not open a public issue. Use the private route in [SECURITY.md](../SECURITY.md). The project's owner reads each request.

For a request that is accepted:
- a reviewed pull request drops that person's audits from the stores, or the whole set if cargo-vet cannot drop single audits;
- every crate left without an audit becomes an exemption;
- the repository's history is not rewritten.
