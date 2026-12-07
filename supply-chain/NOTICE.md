# The cargo-vet stores: what they quote, and from whom

This folder holds one cargo-vet store for each lock file in the repository (owner item 422; TASKS item 214):

- `repository/` for `Cargo.lock`;
- `fuzz/` for `tests/fuzz/Cargo.lock`;
- `loom/` for `developer-tools/xtask/src/loom.lock`.

CI's job `audits (cargo-vet)` checks every third-party crate in those locks against them. Every one of those crates is host-only: it runs on the development machine and on CI, and nothing of it ships in ORIGINS (CLAUDE.md §5).

## The audit sets imported

Each store's `imports.lock` copies, word for word, the audits of these sets that its crates use. cargo-vet writes the file, and no one edits it by hand. The audits are the organisations' own work, under each set's licence. ORIGINS has audited none of these crates: an exemption in `config.toml` says so where no imported audit covers a crate.

| Set | Address | Licence | Imported |
|---|---|---|---|
| `bytecode-alliance` | https://raw.githubusercontent.com/bytecodealliance/wasmtime/main/supply-chain/audits.toml | Apache-2.0 WITH LLVM-exception | when the stores are first written |
| `embark-studios` | https://raw.githubusercontent.com/EmbarkStudios/rust-ecosystem/main/audits.toml | Apache-2.0 | when the stores are first written |
| `google` | https://raw.githubusercontent.com/google/supply-chain/main/audits.toml | Apache-2.0 | when the stores are first written |
| `mozilla` | https://raw.githubusercontent.com/mozilla/supply-chain/main/audits.toml | Apache-2.0 | when the stores are first written |
| `zcash` | https://raw.githubusercontent.com/zcash/rust-ecosystem/main/supply-chain/audits.toml | Apache-2.0 | when the stores are first written |

The Bytecode Alliance's set is licensed under Apache-2.0 with the LLVM exception. The exception's text is given here, as its licence file has it, when the stores are first written.

Sets under another licence are not imported. Adding one is a new decision.

## Reviewers' names

The audits name their reviewers, and some name crates.io accounts. cargo-vet copies these fields into `imports.lock` as it imports the audits:

- `who`: a name, often with an e-mail address;
- `user-id`, `user-login` and `user-name`: a publisher's account.

They stand in the `imports.lock` files of this folder and nowhere else in the repository (owner item 514). The one list of where they may stand is `IDENTIFIER_EXCEPTIONS`, and `cargo xtask vet-gate` holds the tree to it. They are third-party data under each set's licence, as published by its organisation for other projects to import.

**To be removed.** A person named here may ask to be removed. Please do not open a public issue. Use the private route in [SECURITY.md](../SECURITY.md). The project's owner reads each request.

For a request that is accepted:
- a reviewed pull request drops that person's audits from the stores, or the whole set if cargo-vet cannot drop single audits;
- every crate left without an audit becomes an exemption;
- the repository's history is not rewritten.
