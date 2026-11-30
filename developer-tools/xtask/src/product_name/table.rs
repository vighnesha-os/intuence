//! The table `rename-origins` and `product-name-gate` share (TASKS item 215). Kept whole by its
//! own entry: it holds the old forms it keeps and rewrites (item 424 part 14, ruling Q9).
//!
//! Every entry names its reason: a part of item 424, or a ruling on the contract (`Q1` to `Q16`,
//! `t215-rulings.md`), or an owner item still open (427 to 429), each of which is one entry or
//! rule here so that another answer changes one line.

use super::Kind;

/// The old name's six letters, in lower case, in capitals, and in title case.
pub(super) const LOWER: &[u8; 6] = b"origin";
/// In capitals.
pub(super) const UPPER: &[u8; 6] = b"ORIGIN";
/// In title case.
pub(super) const TITLE: &[u8; 6] = b"Origin";

/// What may follow a form for it to apply.
#[derive(Clone, Copy, Debug)]
pub(super) enum End {
    /// Anything.
    Any,
    /// Not a byte of an identifier.
    NotWord,
    /// Not a byte of an identifier, nor `-` or `:`: a whole dashed name, not a longer one and
    /// not a log prefix.
    NotName,
}

/// What an entry keeps.
pub(super) enum Scope {
    /// Every occurrence in these files: a path, or a pattern with one `*`.
    Files(&'static [&'static str]),
    /// This exact text around an occurrence (its first six letters, in any case, on the
    /// occurrence), followed by what `end` allows, in these files (none listed: any file).
    Form {
        text: &'static str,
        files: &'static [&'static str],
        end: End,
    },
    /// The bare English word in these files: nothing of an identifier, `-` or `/` touching it,
    /// and not `word.letters`.
    Word(&'static [&'static str]),
}

/// An entry of the allowlist.
pub(super) struct Keep {
    /// The name the report and the gate count it under, with its reason.
    pub(super) name: &'static str,
    pub(super) scope: Scope,
}

/// A form renamed otherwise than by adding `s`.
pub(super) struct Special {
    pub(super) old: &'static str,
    pub(super) new: &'static str,
    pub(super) end: End,
    pub(super) kind: Kind,
}

/// A test or text that cannot follow a substitution: after the rename, `old` (exactly once in
/// the file) becomes `new`. A second run finds `new` and does nothing.
pub(super) struct Fix {
    pub(super) path: &'static str,
    pub(super) old: &'static str,
    pub(super) new: &'static str,
    pub(super) why: &'static str,
}

/// The kernel's code where "origin" is the English word: where a process's system calls may come
/// from (ADR-0005 A6, ONBF §6.1's syscall-origin pinning).
const SYSCALL_ORIGIN_FILES: &[&str] = &[
    "framekernel/src/pin.rs",
    "framekernel/src/pin/tests.rs",
    "framekernel/src/process.rs",
    "framekernel/src/syscall.rs",
    "framekernel/src/ipc_proof.rs",
    "framekernel/src/ipc_proof/*.rs",
];

/// The files where `"ORIGIN"` and its like are a six-byte ACPI OEM ID, or the bench breadcrumb in
/// RSI's high 48 bits (owner item 428).
const SIX_BYTE_FILES: &[&str] = &[
    "boot/info/src/bench.rs",
    "boot/uefi/src/bench.rs",
    "boot/uefi/src/spcr/tests.rs",
    "developer-tools/xtask/src/aml_oracle.rs",
    "developer-tools/xtask/src/bench.rs",
    "developer-tools/xtask/src/main.rs",
    "firmware/acpi/*.rs",
    "framekernel/frame/src/acpi.rs",
    "framekernel/src/acpi_census.rs",
    "framekernel/src/aml_proof/tests.rs",
    "tests/emulator/reserved-memory/src/lib.rs",
    "tests/fuzz/dicts/acpi.dict",
    "tests/fuzz/harness/*.rs",
    "tests/fuzz/seeds/*",
];

/// The allowlist (item 424 part 14 and the rulings). The order matters only for which name an
/// occurrence two entries would keep is counted under.
pub(super) const KEPT: &[Keep] = &[
    Keep {
        name: "the archived directives (part 14)",
        scope: Scope::Files(&["docs/engineering/CLAUDE-v7.*.md"]),
    },
    Keep {
        name: "machine output in the hardware records' logs (part 14)",
        scope: Scope::Files(&["docs/hardware/records/*.log"]),
    },
    Keep {
        name: "the bench fixture, a copy of rental G's console (part 14, ruling Q7)",
        scope: Scope::Files(&["developer-tools/bench/fixtures/rental-g-console.log"]),
    },
    Keep {
        name: "this table and its tests (ruling Q9)",
        scope: Scope::Files(&[
            "developer-tools/xtask/src/product_name/table.rs",
            "developer-tools/xtask/src/product_name/tests.rs",
        ]),
    },
    Keep {
        name: "the licences' own text (ruling Q10)",
        scope: Scope::Files(&[
            "LICENSE-APACHE",
            "security/crypto/tests/vectors/wycheproof/LICENSE",
        ]),
    },
    // The machine's turn lock, in the common git directory that every worktree shares: a
    // renamed xtask and one not yet renamed must take the same lock, or two turns could run at
    // once (the coordinating session's ruling of 2026-11-30). TASKS item 215's step 2 renames its
    // three files once every open branch has run the rename.
    Keep {
        name: "the turn lock, shared by trees before and after the rename, until TASKS 215 step 2",
        scope: Scope::Form {
            text: "origin-xtask-turn",
            files: &["developer-tools/xtask/src/turns.rs"],
            end: End::Any,
        },
    },
    // The turn lock's variable: a holder gives it to its children, so a child that runs the
    // other tree's xtask inside the turn must read the name its parent set. Renamed in one tree
    // only, the child would queue behind its own parent, and the rename's own run (the old
    // tree's `exclusive` running the new tree's xtask) would wait for ever. Step 2 renames it
    // with the lock's three files. The provenance record names it while describing the turn lock
    // as it is, so it keeps the name there too until then.
    Keep {
        name: "the turn lock's variable, passed between trees before and after the rename, until TASKS 215 step 2",
        scope: Scope::Form {
            text: "ORIGIN_XTASK_LOCK_HELD",
            files: &[
                "developer-tools/xtask/src/turns.rs",
                "developer-tools/xtask/src/main.rs",
                "developer-tools/xtask/src/loom.rs",
                "docs/engineering/SOURCE_PROVENANCE.md",
            ],
            end: End::Any,
        },
    },
    // Item 424 part 4: the directive says once what the product was called, and the
    // requirements matrix quotes that statement.
    Keep {
        name: "the directive's line on the old name (part 4)",
        scope: Scope::Form {
            text: "was called Origin OS until 2026-11-30",
            files: &["CLAUDE.md", "docs/requirements/directive-00-header.md"],
            end: End::Any,
        },
    },
    // The owner's own words, quoted where they are recorded: TASKS line 215 is the rename's own
    // record, kept word for word (ruling Q9), and item 315's answer is quoted in the sheet's prose,
    // in ADR-0019 and in the AML interpreter's research (part 13's review, F14; the sweep of
    // 2026-12-01).
    Keep {
        name: "the owner's words, quoted (ruling Q9)",
        scope: Scope::Form {
            text: "not Origin OS, update everywhere",
            files: &["docs/engineering/TASKS.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "the owner's words, quoted (ruling Q9)",
        scope: Scope::Form {
            text: "\"Use Origin's own name\"",
            files: &[
                "docs/engineering/OWNER_DECISIONS.md",
                "docs/adr/ADR-0019-acpi.md",
                "docs/research/2026-11-14-aml-interpreter.md",
            ],
            end: End::Any,
        },
    },
    // What a record quotes as it stood on its date (ruling Q6): `_OS`'s value before item 424
    // changed it; the roles text of CLAUDE.md 7.5 and the owner's text, as the check of
    // 2026-11-11 quotes them (7.5 is archived whole); and a line rental B's console printed.
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "provisional, as \"Origin OS\"",
            files: &["docs/engineering/OWNER_DECISIONS.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "`_OS` = \"Origin OS\"",
            files: &["docs/research/2026-11-14-aml-interpreter.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "writing of Origin code",
            files: &["docs/engineering/ROLES_CHECK_2026-11-11.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "Own the Origin Compute API",
            files: &["docs/engineering/ROLES_CHECK_2026-11-11.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "the Origin runtime library",
            files: &["docs/engineering/ROLES_CHECK_2026-11-11.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "the Origin interface language",
            files: &["docs/engineering/ROLES_CHECK_2026-11-11.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "Own Origin UI:",
            files: &["docs/engineering/ROLES_CHECK_2026-11-11.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "interface with Origin UI,",
            files: &["docs/engineering/ROLES_CHECK_2026-11-11.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a record's quotation, as it stood on its date (ruling Q6)",
        scope: Scope::Form {
            text: "ORIGIN\\KERNEL.ONBF (1925512 bytes)",
            files: &["docs/research/2026-11-20-rental-b-findings.md"],
            end: End::Any,
        },
    },
    // The dated records name the directory the bench's data was written to, and it is still there
    // under that name; the bench tool reads the new name from now on (part 10's owner list).
    Keep {
        name: "the bench's data, where it was written and still is (ruling Q6)",
        scope: Scope::Form {
            text: "state/origin-bench/",
            files: &["docs/engineering/TASKS.md", "docs/research/*-findings.md"],
            end: End::Any,
        },
    },
    // The bench tool names those directories too, to refuse to start while either exists (TASKS
    // item 215): two lines of its own, which no run before it held; they share the name above, so
    // a run on a tree before them finds the name used.
    Keep {
        name: "the bench's data, where it was written and still is (ruling Q6)",
        scope: Scope::Form {
            text: "OLD_CONFIG = Path.home() / \".config\" / \"origin-bench\"",
            files: &["developer-tools/bench/latitude.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the bench's data, where it was written and still is (ruling Q6)",
        scope: Scope::Form {
            text: "OLD_STATE = Path.home() / \".local\" / \"state\" / \"origin-bench\"",
            files: &["developer-tools/bench/latitude.py"],
            end: End::Any,
        },
    },
    // The PS/2 test types its sentence from a table of keys, which the rename leaves alone, so
    // the record of what it types keeps the old spelling.
    Keep {
        name: "the PS/2 test's typed sentence, whose keys the rename leaves",
        scope: Scope::Form {
            text: "\"Origin OS!\"",
            files: &["docs/engineering/SOURCE_PROVENANCE.md"],
            end: End::Any,
        },
    },
    // A build's recorded name beside the hash that name made (the sweep of 2026-12-01): a crate's
    // hash and a mangled name follow its old name, and an image's digest was taken under it.
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin_core.60f35d21e16fe251",
            files: &["docs/engineering/REVIEW_S4-2-R1_2026-11-13.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin_core.so` `6e32409d",
            files: &["docs/engineering/REVIEW_S4-2-R1_2026-11-13.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin_core.0.bin` `b317288a",
            files: &["docs/engineering/REVIEW_S4-2-R1_2026-11-13.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin_core.0.bin`, whose SHA-256 (`b317288a",
            files: &["docs/engineering/REVIEW_S4-2-R2_2026-11-13.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin-boot.efi`, no feature | `d6b62ba2",
            files: &["docs/engineering/SOURCE_PROVENANCE.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin-boot.efi`, `test-trust-store` | `7b9a7207",
            files: &["docs/engineering/SOURCE_PROVENANCE.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin-boot.efi`, `developer-mode` | `9e4ebbc8",
            files: &["docs/engineering/SOURCE_PROVENANCE.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin_boot_uefi-f423d4c5b66e6798",
            files: &["docs/toolchain/VERIFICATION.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "origin_boot_uefi.53bef814f9477525",
            files: &["docs/toolchain/VERIFICATION.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "a build's recorded name beside its hash",
        scope: Scope::Form {
            text: "_16origin_boot_uefi4uefi10char16_len",
            files: &["docs/toolchain/VERIFICATION.md"],
            end: End::Any,
        },
    },
    // The bench tool reads the kept consoles, which carry the old prefixes (ruling Q7).
    Keep {
        name: "the bench tool reads the kept consoles (ruling Q7)",
        scope: Scope::Form {
            text: "origin-kernel:",
            files: &[
                "developer-tools/bench/latitude.py",
                "developer-tools/bench/test_latitude.py",
            ],
            end: End::Any,
        },
    },
    Keep {
        name: "the bench tool reads the kept consoles (ruling Q7)",
        scope: Scope::Form {
            text: "origin-boot:",
            files: &[
                "developer-tools/bench/latitude.py",
                "developer-tools/bench/test_latitude.py",
            ],
            end: End::Any,
        },
    },
    // The Ed25519 and ML-DSA reference scripts derive their keys, seeds and messages from these
    // bytes, and each committed vector file is a script's output, byte for byte. Renamed, a
    // rerun would make other vectors than the files hold (the final run's survey, 2026-11-30).
    Keep {
        name: "the reference scripts' derivation labels and messages, which their committed vectors were made from",
        scope: Scope::Form {
            text: "origin-crypto/ed25519/",
            files: &["security/crypto/tools/ed25519_reference.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the reference scripts' derivation labels and messages, which their committed vectors were made from",
        scope: Scope::Form {
            text: "origin-crypto/mldsa/",
            files: &["security/crypto/tools/mldsa_reference.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the reference scripts' derivation labels and messages, which their committed vectors were made from",
        scope: Scope::Form {
            text: "b\"Origin OS\"",
            files: &[
                "security/crypto/tools/ed25519_reference.py",
                "security/crypto/tools/mldsa_reference.py",
            ],
            end: End::Any,
        },
    },
    // ONBF's format bytes (part 6, ruling Q4): its signatures' contexts and its role names, and
    // what is named after a role.
    Keep {
        name: "ONBF's ML-DSA contexts (part 6, ruling Q4)",
        scope: Scope::Form {
            text: "origin/onbf/",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "ONBF's role names (part 6, ruling Q4)",
        scope: Scope::Form {
            text: "origin-kernel",
            files: &[],
            end: End::NotName,
        },
    },
    Keep {
        name: "ONBF's role names (part 6, ruling Q4)",
        scope: Scope::Form {
            text: "origin-release",
            files: &[],
            end: End::NotName,
        },
    },
    Keep {
        name: "ONBF's role names (part 6, ruling Q4)",
        scope: Scope::Form {
            text: "origin-driver-attest",
            files: &[],
            end: End::NotName,
        },
    },
    Keep {
        name: "ONBF's role names (part 6, ruling Q4)",
        scope: Scope::Form {
            text: "origin-kernel-as-publisher",
            files: &[],
            end: End::NotName,
        },
    },
    Keep {
        name: "ONBF's role names (part 6, ruling Q4)",
        scope: Scope::Form {
            text: "origin-release-as-publisher",
            files: &[],
            end: End::NotName,
        },
    },
    Keep {
        name: "ONBF's role names (part 6, ruling Q4)",
        scope: Scope::Form {
            text: "origin-driver-attest-as-publisher",
            files: &[],
            end: End::NotName,
        },
    },
    // Owner item 428, recommended answer: a six-byte field keeps the new name cut to six.
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "slice(b\"ORIGIN\")",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "*b\"ORIGIN\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "string(\"ORIGIN\")",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "\"ORIGIN\",",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "\\\"ORIGIN\\\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "`\"ORIGIN\"`",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "(`ORIGIN`,",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            // The bench breadcrumb, as the records describe it.
            text: "`\"ORIGIN\" << 16",
            files: &[
                "docs/engineering/SOURCE_PROVENANCE.md",
                "docs/engineering/TASKS.md",
            ],
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "oem_id=\"ORIGIN\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "\"ORIGIN7\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            text: "ORIGINFUZZTBL",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "six-byte fields: ORIGINS cut to six (owner item 428)",
        scope: Scope::Form {
            // An AML string, LoadTable's OEM ID between its signature and its table ID.
            text: "ORIGIN\u{0}\u{d}FUZZ",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    // Git's remote (part 14).
    Keep {
        name: "git's remote (part 14)",
        scope: Scope::Form {
            text: "origin/main",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "git's remote (part 14)",
        scope: Scope::Form {
            text: "origin/land/",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "git's remote (part 14)",
        scope: Scope::Form {
            text: "origin/docs/",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "git's remote (part 14)",
        scope: Scope::Form {
            text: "origin/m0/",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "git's remote (part 14)",
        scope: Scope::Form {
            text: "branch of `origin`",
            files: &[],
            end: End::Any,
        },
    },
    // The old prefix of xtask's variables, in the guard that refuses them (the coordinating
    // session's ruling of 2026-11-30).
    Keep {
        name: "refuses the old names, so a setting is never silently ignored",
        scope: Scope::Form {
            text: "OLD_PREFIX: &str = \"ORIGIN_\"",
            files: &["developer-tools/xtask/src/product_name.rs"],
            end: End::Any,
        },
    },
    // Another body's name (part 14: words that are not the product's name; the coordinating
    // session's finding of 2026-11-30).
    Keep {
        name: "another body's name (part 14)",
        scope: Scope::Form {
            text: "Developer Certificate of Origin",
            files: &[],
            end: End::NotWord,
        },
    },
    // vivo's product (part 14, item 77).
    Keep {
        name: "vivo's product (part 14)",
        scope: Scope::Form {
            text: "OriginOS",
            files: &[],
            end: End::NotWord,
        },
    },
    // The development machine's own working folder (part 14).
    Keep {
        name: "the development machine's working folder (part 14)",
        scope: Scope::Form {
            text: "~/work/origin-os",
            files: &[],
            end: End::NotWord,
        },
    },
    // The English word (part 14, ruling Q10).
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Word(SYSCALL_ORIGIN_FILES),
    },
    // A field access that calls the field's method, as `self.origin.mapped_at(base)`: the word
    // rule above stops at "origin." before a letter, which is how an interface's name reads, so
    // the field is kept by its receiver here (the final run's check, 2026-11-30).
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "self.origin.",
            files: SYSCALL_ORIGIN_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "CallOrigin",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "syscall_origin",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "call_origin",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "with_origin",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "syscall-origin",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "system-call origin",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "syscall origin",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "process's origin",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "judges the origin",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "`origin` is a plain field",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "`origin` cannot change",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "`origin` field",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "`syscall`-origin",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English: the system-call origin (ruling Q10)",
        scope: Scope::Form {
            text: "proof(limits, origin,",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "English (ruling Q10)",
        scope: Scope::Form {
            text: "unknown origin",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English (ruling Q10)",
        scope: Scope::Form {
            text: "origin nodes",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English (ruling Q10)",
        scope: Scope::Form {
            text: "Authors and origin",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English (ruling Q10)",
        scope: Scope::Form {
            text: "its origin is",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "English: the provenance table's column (ruling Q10)",
        scope: Scope::Form {
            text: "| Origin |",
            files: &["docs/engineering/SOURCE_PROVENANCE.md"],
            end: End::Any,
        },
    },
];

/// Capitalised words that may stand before the name inside a sentence and are ours, not part of
/// another body's name: the judgement rule passes them.
pub(super) const OURS_BEFORE: &[&str] = &[];

/// Contexts a person judged the product's, which the judgement rule would otherwise stop: the
/// six letters at the form's first occurrence are renamed as usual. Each is a whole phrase, never
/// a bare "of" and the name, so another body's name in a new context still stops for a person.
/// Judged on 2026-11-30 from the dry run on the tree before the run (60 occurrences, each the
/// product: "the mark of Origin's tests" alone is 28 of them).
pub(super) const JUDGED_OURS: &[&str] = &[
    "mark of Origin",
    "much of Origin",
    "nothing of Origin",
    "locations of Origin",
    "source of Origin",
    "chain of Origin",
    "each of Origin",
    "place of Origin",
    "// of Origin",
    "pages of Origin",
    "part of Origin",
    "boots of Origin",
    "Out of Origin",
    "said of Origin",
    "release of Origin",
    "none of Origin",
    "says of Origin",
    "writing of Origin",
    "program of Origin",
    "trade-offs\" of Origin",
    "body of Origin",
    "same of Origin",
    "true of Origin",
    "entry of Origin",
    "reading of Origin",
    "policy of Origin",
];

/// The forms renamed otherwise than by adding `s`.
pub(super) const SPECIAL: &[Special] = &[
    // The repository's old name: the repository is `origins` (part 14, ruling Q11).
    Special {
        old: "origin-os",
        new: "origins",
        end: End::NotName,
        kind: Kind::OldRepositoryName,
    },
    // The possessive (part 3).
    Special {
        old: "Origin's",
        new: "ORIGINS'",
        end: End::Any,
        kind: Kind::Possessive,
    },
    Special {
        old: "Origin\u{2019}s",
        new: "ORIGINS\u{2019}",
        end: End::Any,
        kind: Kind::Possessive,
    },
    // Owner item 427, recommended answer: ORIGINSFS's 8-byte magic is the new name cut to eight,
    // in an ADR-0006 amendment.
    Special {
        old: "ORIGINFS",
        new: "ORIGINSF",
        end: End::NotWord,
        kind: Kind::Filesystem,
    },
];

/// The hand fixes (contract §2.4): tests and texts that assert letters or lengths of the name.
pub(super) const FIXES: &[Fix] = &[
    // The disk pattern's unit grows by a byte: its digits move, and the test reads 26 bytes.
    Fix {
        path: "framekernel/src/blockcache.rs",
        old: "for i in (16..24).rev() {",
        new: "for i in (17..25).rev() {",
        why: "the disk pattern's digits after the longer name",
    },
    Fix {
        path: "developer-tools/xtask/src/disk.rs",
        old: "&d[lba * 512..lba * 512 + 25], b\"ORIGINS NVME LBA 00002048 \"",
        new: "&d[lba * 512..lba * 512 + 26], b\"ORIGINS NVME LBA 00002048 \"",
        why: "the disk pattern's unit, one byte longer",
    },
    // The VFS test's hostname is now `origins\n`, two bytes shorter than before.
    Fix {
        path: "framekernel/src/vfs.rs",
        old: "b\"origins\\n\").unwrap();\n        assert_eq!(n, 10);",
        new: "b\"origins\\n\").unwrap();\n        assert_eq!(n, 8);",
        why: "the VFS test's hostname length",
    },
    Fix {
        path: "framekernel/src/vfs.rs",
        old: "fs.read(\"/etc/../etc/./hostname\", 0, &mut buf).unwrap(), 10);",
        new: "fs.read(\"/etc/../etc/./hostname\", 0, &mut buf).unwrap(), 8);",
        why: "the VFS test's read through `..`",
    },
    Fix {
        path: "framekernel/src/vfs.rs",
        old: "fs.read(\"/etc/hostname\", 7, &mut buf).unwrap();\n        assert_eq!(&buf[..got], b\"os\\n\");",
        new: "fs.read(\"/etc/hostname\", 5, &mut buf).unwrap();\n        assert_eq!(&buf[..got], b\"ns\\n\");",
        why: "the VFS test's partial read",
    },
    Fix {
        path: "framekernel/src/vfs.rs",
        old: "b\"ORIGINS-os\\n\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0!\"",
        new: "b\"ORIGINS\\n\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0!\"",
        why: "the VFS test's overwrite and gap",
    },
    // The start record's first argument is seven bytes now.
    Fix {
        path: "runtime/abi/src/lib.rs",
        old: "then 4 + 6 bytes padded to 16, 4 to 8",
        new: "then 4 + 7 bytes padded to 16, 4 to 8",
        why: "the start record test's first argument, described",
    },
    Fix {
        path: "runtime/abi/src/lib.rs",
        old: "first_arg + 4..first_arg + 10], b\"origins\");\n        assert_eq!(&buf[first_arg + 10..first_arg + 16], &[0; 6]);",
        new: "first_arg + 4..first_arg + 11], b\"origins\");\n        assert_eq!(&buf[first_arg + 11..first_arg + 16], &[0; 5]);",
        why: "the start record test's first argument and its padding",
    },
    // The UCS-2 samples, spelt in code units (contract §2.4); §10's loop is unchanged.
    Fix {
        path: "boot/uefi/src/uefi.rs",
        old: "let s: [u16; 10] = [0x4F, 0x72, 0x69, 0x67, 0x69, 0x6E, 0, 0x4F, 0x53, 0];\n        // SAFETY: `s` is an aligned array with a NUL at unit 6.\n        assert_eq!(unsafe { char16_len(s.as_ptr()) }, 6);\n        // SAFETY: the string that starts at unit 5 ends at the same NUL.\n        assert_eq!(unsafe { char16_len(s[5..].as_ptr()) }, 1);\n        // SAFETY: unit 6 is the NUL itself: an empty string.\n        assert_eq!(unsafe { char16_len(s[6..].as_ptr()) }, 0);\n        // SAFETY: the string that starts at unit 7 ends at the NUL at unit 9.\n        assert_eq!(unsafe { char16_len(s[7..].as_ptr()) }, 2);",
        new: "let s: [u16; 11] = [0x4F, 0x52, 0x49, 0x47, 0x49, 0x4E, 0x53, 0, 0x4F, 0x53, 0];\n        // SAFETY: `s` is an aligned array with a NUL at unit 7.\n        assert_eq!(unsafe { char16_len(s.as_ptr()) }, 7);\n        // SAFETY: the string that starts at unit 5 ends at the same NUL.\n        assert_eq!(unsafe { char16_len(s[5..].as_ptr()) }, 2);\n        // SAFETY: unit 7 is the NUL itself: an empty string.\n        assert_eq!(unsafe { char16_len(s[7..].as_ptr()) }, 0);\n        // SAFETY: the string that starts at unit 8 ends at the NUL at unit 10.\n        assert_eq!(unsafe { char16_len(s[8..].as_ptr()) }, 2);",
        why: "char16_len's test sample, in code units",
    },
    Fix {
        path: "tests/toolchain/uefi_smoke.rs",
        old: "static NAME: [u16; 7] = [0x4F, 0x72, 0x69, 0x67, 0x69, 0x6E, 0];",
        new: "static NAME: [u16; 8] = [0x4F, 0x52, 0x49, 0x47, 0x49, 0x4E, 0x53, 0];",
        why: "§10's wcslen test's sample, in code units",
    },
    Fix {
        path: "tests/toolchain/uefi_smoke.rs",
        old: "if len == 6 { 0 } else { 1 }",
        new: "if len == 7 { 0 } else { 1 }",
        why: "§10's wcslen test's expected length",
    },
    // Ruling Q5: the two 16-byte texts, reworded to fit.
    Fix {
        path: "framekernel/src/ipc_proof.rs",
        old: "b\"origins ipc proof\"",
        new: "b\"origins ipcproof\"",
        why: "the IPC proof's 16-byte text (ruling Q5)",
    },
    Fix {
        path: "framekernel/src/testfill.rs",
        old: "*b\"ORIGINS TEST FILL\"",
        new: "*b\"ORIGINS TESTFILL\"",
        why: "the test fill's 16-byte magic (ruling Q5)",
    },
    Fix {
        path: "tests/emulator/reserved-memory/src/lib.rs",
        old: "*b\"ORIGINS TEST FILL\"",
        new: "*b\"ORIGINS TESTFILL\"",
        why: "the test fill's 16-byte magic, the application's copy (ruling Q5)",
    },
    // Owner item 429, recommended answer: the logo's file is renamed by the path rule, and
    // README's alt text names the logo. Keyed on the text of main f15329ea (PR 88), whose
    // "Origins" the rename leaves alone; the width and height stay as they are.
    Fix {
        path: "README.md",
        old: "alt=\"Origins Operating System — atom logo\"",
        new: "alt=\"ORIGINS OS logo\"",
        why: "README's logo alt text (owner item 429)",
    },
    // The kernel's network proofs send payloads that name the product, which become two bytes
    // shorter (Q11); the boot markers and their description give the packets' sizes (the final
    // run's pre-flight boot, 2026-12-01).
    Fix {
        path: "developer-tools/xtask/src/main.rs",
        old: "origins-kernel: net: 65-byte Ethernet/IPv4/ICMP echo built",
        new: "origins-kernel: net: 63-byte Ethernet/IPv4/ICMP echo built",
        why: "the echo proof's boot marker, its request two bytes shorter",
    },
    Fix {
        path: "developer-tools/xtask/src/main.rs",
        old: "origins-kernel: tcp: loopback connection established, 30-byte payload delivered",
        new: "origins-kernel: tcp: loopback connection established, 28-byte payload delivered",
        why: "the TCP proof's boot marker, its payload two bytes shorter",
    },
    Fix {
        path: "docs/engineering/SOURCE_PROVENANCE.md",
        old: "a 65-byte Ethernet/IPv4/ICMP echo request is built",
        new: "a 63-byte Ethernet/IPv4/ICMP echo request is built",
        why: "the echo proof's description, its request two bytes shorter",
    },
    Fix {
        path: "docs/engineering/SOURCE_PROVENANCE.md",
        old: "tcp: loopback connection established, 30-byte payload delivered",
        new: "tcp: loopback connection established, 28-byte payload delivered",
        why: "the TCP proof's description, its payload two bytes shorter",
    },
    // TASKS item 39's dated record gives the kernel library's digest of 2026-11-12, beside the
    // library's name, which the rename changes along with every digest (part 13's review, F15).
    Fix {
        path: "docs/engineering/SOURCE_PROVENANCE.md",
        old: "0.6 and 0.7 still share `d270a7a5…`.",
        new: "0.6 and 0.7 still share `d270a7a5…` (`c4dc751d…` since TASKS item 215 renamed the libraries).",
        why: "TASKS item 39's record of a digest the rename changed",
    },
];

/// Regions found by a file's shape: (a file or a pattern, whether its numbered rows' cells are
/// kept, the headings whose sections are kept whole). A section ends at the next heading of its
/// level or higher (ruling Q9 and its extension of 2026-11-30: each quotes the old forms only as
/// what they replace).
pub(super) const SHAPED: &[(&str, bool, &[&str])] = &[
    (
        "docs/engineering/OWNER_DECISIONS.md",
        true,
        &[
            "### The product is ORIGINS (items 423 and 424)",
            "### The rename's open points, the mirror's timing and A24's wording (items 425 to 429)",
        ],
    ),
    // ADR-0006, under its name before the rename and after it.
    ("docs/adr/ADR-0006-*.md", false, &["## Amendment 1 "]),
];

/// Part 14's dated note, added once after a kept document's first line.
pub(super) const NOTES: &[(&str, &str)] = &[
    (
        "docs/engineering/CLAUDE-v7.*.md",
        "> The product has been called ORIGINS since 2026-11-30 (decision items 423 and 424). This archived revision keeps the old name as it was written.",
    ),
    (
        "docs/hardware/records/*.md",
        "> The product has been called ORIGINS since 2026-11-30 (decision items 423 and 424). The console log beside this record keeps the old name as the machine printed it.",
    ),
];

/// The archives the command rebuilds in place.
pub(super) const ARCHIVES: &[&str] = &["framekernel/assets/initramfs.tar"];

/// What follows the name in a format's expansion (part 6), for the report.
pub(super) const FORMAT_EXPANSIONS: &[&str] = &[
    " Native Binary Format",
    " System Executable",
    " Software Installer",
    " Application Bundle",
    " Driver Package",
    " Shared Library",
    " Interface Definition Language",
    " Key Certificate",
];

/// What follows the name in an edition's or a component's (part 2), for the report.
pub(super) const COMPONENTS: &[&str] = &[
    " Desktop",
    " Server",
    " SDK",
    " UI",
    " Setup",
    " Compositor",
    " Compute API",
    " Driver ABI",
    " ABI",
];
