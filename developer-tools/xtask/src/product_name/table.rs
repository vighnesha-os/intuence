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
    // once. Kept until every open branch has run the rename (a question to the coordinating
    // session, in the hand-over).
    Keep {
        name: "the machine's turn lock, shared by every worktree's xtask",
        scope: Scope::Form {
            text: "origin-xtask-turn",
            files: &[],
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
    // README's alt text names the logo.
    Fix {
        path: "README.md",
        old: "alt=\"ORIGINS Operating System — atom logo\"",
        new: "alt=\"ORIGINS OS logo\"",
        why: "README's logo alt text (owner item 429)",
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
