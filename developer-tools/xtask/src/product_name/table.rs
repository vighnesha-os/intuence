//! The table `rename-product` and `product-name-gate` share (TASKS items 215 and 263). Kept whole
//! by its own entry: it holds the old forms it keeps and rewrites (item 424 part 14, ruling Q9).
//!
//! Every entry names its reason: a part of item 424, a ruling on 215's contract (`Q1` to `Q16`),
//! or a ruling on 263's (`ruling 1` to `ruling 7`, the Founder session's under item 440, with the
//! owner's items 519 to 524), each of which is one entry or rule here so that another answer
//! changes one line.

/// The first old name's six letters, in lower case; they are matched in any case.
pub(super) const LOWER: &[u8; 6] = b"origin";
/// The second old name's six letters, in lower case: the name the public pages used from
/// 2026-12-02 (owner item 449).
pub(super) const ARNAVA: &[u8; 6] = b"arnava";

/// The product's full name, wherever the product is meant (owner item 522, ruling 1).
pub(super) const NEW_FULL: &str = "Intuence Operating System";
/// The short form item 522 forbids, which the gate refuses outside [`SHORT_FORM_ALLOWED`].
pub(super) const SHORT_FORM: &str = "Intuence OS";
/// Where the short form may stand: item 522's quote and its rule, and this tool.
pub(super) const SHORT_FORM_ALLOWED: &[&str] = &[
    "docs/engineering/OWNER_DECISIONS.md",
    "docs/requirements/README.md",
    "developer-tools/xtask/src/product_name.rs",
    "developer-tools/xtask/src/product_name/*.rs",
];
/// The prefix of the six components' names (ruling 1).
pub(super) const COMPONENT_PREFIX: &str = "Intuence";
/// The filesystem (ruling 2).
pub(super) const NEW_FILESYSTEM: &str = "IntuenceFS";
/// The new name as an identifier, in lower case, in capitals and in title case (ruling 3).
pub(super) const NEW_LOWER: &str = "intuence";
/// In capitals.
pub(super) const NEW_UPPER: &str = "INTUENCE";
/// In title case.
pub(super) const NEW_TITLE: &str = "Intuence";
/// The repository's address until item 524's step, which `--address` takes alone.
pub(super) const ADDRESS: &str = "vighnesha-os/origins";

/// The signing contexts' common start before the rename (ONBF §7.1). Item 527 (1) makes them
/// `<acronym>/1/<role>`: the product's part goes, and the set's acronym stays.
pub(super) const OLD_CONTEXT: &str = "origin/onbf/1/";

/// The signing roles named for the product (ONBF §7.1), after `origin-`. Item 527 (1) gives them
/// the set's `roles` word (`system-kernel`). `origin-kernel:` is the kernel's log prefix, not the
/// role, and a longer dashed name (`origin-kernel-client`) is a crate's.
pub(super) const SIGNING_ROLES: &[&str] = &["boot-program", "driver-attest", "release", "kernel"];

/// What may follow a form for it to apply.
#[derive(Clone, Copy, Debug)]
pub(super) enum End {
    /// Anything.
    Any,
    /// Not a byte of an identifier.
    NotWord,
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

/// Bytes of a fixed width that the new name does not fit (ruling 5): kept as they are, listed
/// with the bytes, and changed only by a decision of their own (owner item 428 re-pointed).
const FIXED_WIDTH: &str = "fixed-width bytes the new name does not fit: kept, listed with the bytes for a decision (ruling 5)";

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
        name: "the tool's own module, which holds the old forms it renames (ruling Q9)",
        scope: Scope::Files(&[
            "developer-tools/xtask/src/product_name.rs",
            "developer-tools/xtask/src/product_name/*.rs",
        ]),
    },
    Keep {
        name: "the owner's signed texts (ruling 6)",
        scope: Scope::Files(&[
            "docs/AUTHORSHIP.md",
            "docs/engineering/AUTHORSHIP_FACTS_2026-12-01.md",
            "docs/engineering/SIMILARITY_*.md",
        ]),
    },
    Keep {
        name: "the decision sheet: past entries and quoted words (ruling 6)",
        scope: Scope::Files(&["docs/engineering/OWNER_DECISIONS.md"]),
    },
    Keep {
        name: "hand-overs (ruling 6)",
        scope: Scope::Files(&["docs/engineering/handoffs/*"]),
    },
    Keep {
        name: "the old names' image files, by path (ruling 6)",
        scope: Scope::Files(&[
            "assets/branding/arnava-icon.png",
            "assets/branding/arnava-wordmark.webp",
            "assets/branding/origin-os-atom-horizontal-4k.png",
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
    // The AML oracle calls its own results `origin`, beside acpiexec's: the bare declarations
    // read as the word, so the field uses stay with them, or the oracle would not build (the
    // rehearsal, 2026-12-10). A person renames the side whole.
    Keep {
        name: "the AML oracle's own results, whose declarations read as the word",
        scope: Scope::Form {
            text: "origin.",
            files: &["developer-tools/xtask/src/aml_oracle.rs"],
            end: End::Any,
        },
    },
    // And the extension its results are read back under, which its writer spells as the word.
    Keep {
        name: "the AML oracle's own results, whose declarations read as the word",
        scope: Scope::Form {
            text: "\"origin\")",
            files: &["developer-tools/xtask/src/aml_oracle.rs"],
            end: End::Any,
        },
    },
    // The public index says once what the project was called before, and its test counts those
    // names there (the rehearsal, 2026-12-10).
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6)",
        scope: Scope::Form {
            text: "Origin OS and then ORIGINS.",
            files: &["developer-tools/public-index/build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6)",
        scope: Scope::Form {
            text: "ORIGINS. The repository's address",
            files: &["developer-tools/public-index/build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6)",
        scope: Scope::Form {
            text: "Origin OS\"), home.count(\"ORIGINS\")",
            files: &["developer-tools/public-index/test_build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6)",
        scope: Scope::Form {
            text: "ORIGINS\")), (1, 1))",
            files: &["developer-tools/public-index/test_build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6)",
        scope: Scope::Form {
            text: "Origin OS\", shown)",
            files: &["developer-tools/public-index/test_build.py"],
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
    // Owner item 428, recommended answer: a six-byte field keeps the new name cut to six.
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "slice(b\"ORIGIN\")",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "*b\"ORIGIN\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "string(\"ORIGIN\")",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "\"ORIGIN\",",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "\\\"ORIGIN\\\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "`\"ORIGIN\"`",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "(`ORIGIN`,",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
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
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "oem_id=\"ORIGIN\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "\"ORIGIN7\"",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "ORIGINFUZZTBL",
            files: SIX_BYTE_FILES,
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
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
    // Another body's name (part 14: words that are not the product's name; the coordinating
    // session's finding of 2026-11-30).
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "origin ipc proof",
            files: &["framekernel/src/ipc_proof.rs"],
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "ORIGIN TEST FILL",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "ORIGIN NVME LBA",
            files: &[],
            end: End::Any,
        },
    },
    // The GPT partitions' names, 36 UTF-16 units: "Origin system A" cannot take the full name
    // ("system" twice), and "Origin boot-proof scratch" with it would not fit (the rehearsal,
    // 2026-12-10). The three are named together, by a decision.
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "Origin system A",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "Origin data",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "Origin \\u{263A} data",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "Origin boot-proof scratch",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "ORIGINFS",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: FIXED_WIDTH,
        scope: Scope::Form {
            text: "ORIGINSF",
            files: &[],
            end: End::NotWord,
        },
    },
    // The old names' image files stay (ruling 6), and so do the references to them until the
    // site moves to the new files in item 524's pull request.
    Keep {
        name: "the old names' image files, by path (ruling 6)",
        scope: Scope::Form {
            text: "arnava-icon",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "the old names' image files, by path (ruling 6)",
        scope: Scope::Form {
            text: "arnava-wordmark",
            files: &[],
            end: End::Any,
        },
    },
    Keep {
        name: "the old names' image files, by path (ruling 6)",
        scope: Scope::Form {
            text: "origin-os-atom",
            files: &[],
            end: End::Any,
        },
    },
    // The repository's addresses (item 524): today's moves in a pull request of its own
    // (`--address`), and the old ones forward and are never made again.
    Keep {
        name: "the repository's address, until item 524's step",
        scope: Scope::Form {
            text: "vighnesha-os/origins",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "the repository's address, until item 524's step",
        scope: Scope::Form {
            text: "vighnesha-os.github.io/origins",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "the repository's old addresses, which forward (item 524)",
        scope: Scope::Form {
            text: "vighnesha-os/arnava",
            files: &[],
            end: End::NotWord,
        },
    },
    Keep {
        name: "the repository's old addresses, which forward (item 524)",
        scope: Scope::Form {
            text: "vighnesha-os/origin-os",
            files: &[],
            end: End::NotWord,
        },
    },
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
    // The QA reports name the alpha packages they tested, by file name and SHA-256: a record of
    // what was tested, as the logs are (ruling 6).
    Keep {
        name: "the alpha packages' file names in the QA reports (ruling 6)",
        scope: Scope::Form {
            text: "arnava-os-0.1.0-dev-",
            files: &["docs/engineering/QA_REPORT_ALPHA_*.md"],
            end: End::Any,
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

/// The matrix files whose rows quote CLAUDE.md's statements word for word, and the name their
/// quotes are kept under. CLAUDE.md is not this tool's (7.11 is its own pull request), and the
/// requirements gate holds each quote to it, so the quotes change with it (the rehearsal,
/// 2026-12-10).
pub(super) const QUOTES: &[&str] = &["docs/requirements/directive-*.md"];
pub(super) const QUOTES_NAME: &str =
    "the directive's statements, quoted in the matrix: they change with CLAUDE.md 7.11";

/// The hand fixes (215's contract §2.4): tests and texts that assert letters or lengths of the
/// name. TASKS item 263 starts with none: 215's were written for ORIGINS' lengths, and each is
/// made again from the rehearsal's failures.
pub(super) const FIXES: &[Fix] = &[
    // The kind is a bare word in the list's cells and its key, which the English rule keeps, and
    // a quoted word in the code, which is renamed (the rehearsal, 2026-12-10).
    Fix {
        path: "docs/requirements/specifications.md",
        old: "`origin`, Intuence Operating System's own specification",
        new: "`intuence`, Intuence Operating System's own specification",
        why: "the specifications' kind for the system's own, as the list in specifications.rs now spells it: the key",
    },
    Fix {
        path: "docs/requirements/specifications.md",
        old: "| origin | CLAUDE.md, header; ADR-0001 |",
        new: "| intuence | CLAUDE.md, header; ADR-0001 |",
        why: "the specifications' kind for the system's own, as the list in specifications.rs now spells it: the container's row",
    },
    Fix {
        path: "docs/requirements/specifications.md",
        old: "| origin | ADR-0011 |",
        new: "| intuence | ADR-0011 |",
        why: "the specifications' kind for the system's own, as the list in specifications.rs now spells it: the interface language's row",
    },
    // The prefixes the package test compares are cut at a width that held the old prefix.
    Fix {
        path: "developer-tools/xtask/src/package_test.rs",
        old: "m.get(..38).unwrap_or(m.as_str())",
        new: "m.get(..40).unwrap_or(m.as_str())",
        why: "the package test's marker prefixes, two bytes longer with the name",
    },
    Fix {
        path: "developer-tools/xtask/src/package_test.rs",
        old: "HALT_LINE.get(..38).unwrap()",
        new: "HALT_LINE.get(..40).unwrap()",
        why: "the package test's halt line, cut at the same width",
    },
];

/// Regions found by a file's shape: (a file or a pattern, whether its numbered rows' cells are
/// kept, the headings whose sections are kept whole). A section ends at the next heading of its
/// level or higher (ruling Q9 and its extension of 2026-11-30: each quotes the old forms only as
/// what they replace).
pub(super) const SHAPED: &[(&str, bool, &[&str])] = &[
    // ADR-0006, under its name before the rename and after it.
    ("docs/adr/ADR-0006-*.md", false, &["## Amendment 1 "]),
];

/// Part 14's dated note, added once after a kept document's first line.
pub(super) const NOTES: &[(&str, &str)] = &[
    (
        "docs/engineering/CLAUDE-v7.*.md",
        "> The product has been called the Intuence Operating System since 2026-12-09 (owner items 519 to 522). This archived revision keeps the names it was written with.",
    ),
    (
        "docs/hardware/records/*.md",
        "> The product has been called the Intuence Operating System since 2026-12-09 (owner items 519 to 522). The console log beside this record keeps the earlier name as the machine printed it.",
    ),
];

/// The archives the command rebuilds in place.
pub(super) const ARCHIVES: &[&str] = &["framekernel/assets/initramfs.tar"];

/// The six components whose names take the prefix (ruling 1): any other name after the product's
/// is left for a person.
pub(super) const COMPONENTS: &[&str] = &["Desktop", "Server", "SDK", "UI", "Compositor", "Setup"];

/// Bytes that carry the name, which the report lists with what must be made again (ruling 5).
pub(super) struct Bytes {
    pub(super) what: &'static str,
    /// The files searched (none listed: every file).
    pub(super) files: &'static [&'static str],
    /// The old forms counted.
    pub(super) forms: &'static [&'static str],
    pub(super) vectors: &'static str,
}

/// The bytes that carry the name (ruling 5; items 218, 219 and 315). None is made here.
pub(super) const BYTES: &[Bytes] = &[
    Bytes {
        what: "ACPI's `\\_OS` answer becomes \"Intuence Operating System\" (item 315, ruling 5)",
        files: &["firmware/acpi/aml/src/*"],
        forms: &["b\"Origin OS\"", "\"Origin OS\""],
        vectors: "the AML interpreter's semantics tests and the AML oracle's expectations",
    },
    Bytes {
        what: "the product's name in the version crate, which the banner prints",
        files: &["runtime/version/*"],
        forms: &["\"Origin OS\"", "\"Arnava OS\""],
        vectors: "every test and boot marker that reads the banner, and the alpha's two pages (80 columns by 25 rows), laid out again for the longer name",
    },
    Bytes {
        what: "the random-number generator's two seeding labels (ADR-0016; items 218 and 219)",
        files: &["security/random/*"],
        forms: &["Origin OS random root", "Origin OS random processor"],
        vectors: "seed_reference.py's vectors, the start tests and plant_faults.py's planted labels; one independent AI review of the labels",
    },
    Bytes {
        what: "the interface compiler's fingerprint label",
        files: &[],
        forms: &["origin.oidl.interface.v1"],
        vectors: "every interface fingerprint and the oidl locks (`--update`)",
    },
    Bytes {
        what: "the ML-DSA signing contexts, which become `<acronym>/1/<role>`, and the signing roles named for the product, which take the set's word (item 527 (1))",
        files: &[],
        forms: &[
            "origin/onbf/1/",
            "\"origin-kernel\"",
            "\"origin-release\"",
            "\"origin-boot-program\"",
            "\"origin-driver-attest\"",
        ],
        vectors: "the signed vectors, make_fixture.py's kernel block, the ML-DSA negative vectors, the N-version corpus and the fuzz seeds; one independent AI review",
    },
    Bytes {
        what: "the test keys' seed labels, which name the signing role, and the trust store's files named after them",
        files: &[],
        forms: &[
            "TEST-ONLY origin-kernel key",
            "TEST-ONLY origin-boot-program key",
            "TEST-ONLY-origin-",
        ],
        vectors: "boot/uefi/trust's test public keys and every image they sign (the seeds change, so the keys do)",
    },
    Bytes {
        what: "the Merkle tree's domain label, by the set's acronym",
        files: &[],
        forms: &["ONBF-MERKLE-1"],
        vectors: "the Merkle vectors (merkle_reference.py) and every signed image",
    },
    Bytes {
        what: "the container's magics, by the set: the header's and the three 8-byte ones (item 526)",
        files: &[],
        forms: &["\\x89ONBF", "ONBFSIG1", "ONBFKEY1", "ONBFTKEY"],
        vectors: "every ONBF file: the N-version corpus, fixtures, fuzz seeds and signed vectors (the binary files below)",
    },
    Bytes {
        what: "the soak tests' seeds, whose hex spells the old acronym: a seed may keep its value, but the comment beside it names an old magic (ONBFVER1, ONBFLOAD and ONBFIMG1 are left for a person; ONBFSIG1's comment is renamed and its hex is not)",
        files: &["runtime/onbf/*"],
        forms: &["0x4F4E_4246"],
        vectors: "none: the seeds' comments, by hand",
    },
    Bytes {
        what: "the reference scripts' derivation labels and signed messages",
        files: &["security/crypto/tools/*"],
        forms: &["origin-crypto/", "b\"Origin OS\""],
        vectors: "the committed Ed25519 and ML-DSA vectors made from them; one independent AI review",
    },
    Bytes {
        what: "kept, fixed width: the GPT partitions' names (36 UTF-16 units)",
        files: &[],
        forms: &[
            "Origin system A",
            "Origin data",
            "Origin \\u{263A} data",
            "Origin boot-proof scratch",
        ],
        vectors: "none until a decision (\"system\" twice, and 36 units); then the disk images and the GPT tests",
    },
    Bytes {
        what: "the boot volume's directory",
        files: &[],
        forms: &["EFI\\ORIGIN", "EFI\\\\ORIGIN", "EFI/ORIGIN"],
        vectors: "boot-test, boot-matrix, package-test and the bench's paths",
    },
    Bytes {
        what: "the boot log's prefixes and their matchers",
        files: &[],
        forms: &["origin-boot:", "origin-kernel:"],
        vectors: "CI's matchers and check_kernel_log; the kept consoles keep the old prefix, which the bench reads",
    },
    Bytes {
        what: "the system's hostname and its other `origin-os` strings, which lose their \"-os\"",
        files: &["framekernel/*", "developer-tools/xtask/src/evidence.rs"],
        forms: &["origin-os"],
        vectors: "the initramfs (the tool rebuilds it), the VFS tests' lengths and the boot proof's byte count",
    },
    Bytes {
        what: "kept, fixed width: ACPI's six-byte OEM IDs and the bench breadcrumb (item 428)",
        files: SIX_BYTE_FILES,
        forms: &["\"ORIGIN\"", "ORIGIN7", "ORIGINFUZZTBL", "ORIGIN\\0"],
        vectors: "none until a decision: six bytes",
    },
    Bytes {
        what: "kept, fixed width: the IPC proof's text and the test fill's magic (16 bytes each)",
        files: &[],
        forms: &["origin ipc proof", "ORIGIN TEST FILL"],
        vectors: "none until a decision: sixteen bytes",
    },
    Bytes {
        what: "kept, fixed width: the block cache's disk pattern",
        files: &[],
        forms: &["ORIGIN NVME LBA"],
        vectors: "none until a decision: a 25-byte unit",
    },
    Bytes {
        what: "kept, fixed width: the filesystem's 8-byte magic (ADR-0006; item 427's ORIGINSF never landed)",
        files: &[],
        forms: &["ORIGINFS"],
        vectors: "none until a decision: IntuenceFS is ten bytes",
    },
];
