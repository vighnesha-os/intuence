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
/// The interfaces the system itself serves, after `origin.` (item 528 (10)).
pub(super) const SYSTEM_INTERFACES: &[&str] = &["kernel", "directory", "core"];
/// The two whose names the generator turns into a module, symbols, a C header and C macros
/// (`origin_kernel`, `origin/kernel.h`, `ORIGIN_KERNEL_`): `origin.core` is a library with no
/// generated module of its own.
pub(super) const SYSTEM_DERIVED: &[&str] = &["kernel", "directory"];
/// Crates named after the interfaces, which keep ruling 3 like every other crate.
pub(super) const SYSTEM_CRATES: &[&str] = &[
    "origin_kernel_client",
    "origin_directory_service",
    "ORIGIN_KERNEL_CLIENT",
];
/// What `origin` becomes in front of them: a word that names no product.
pub(super) const SYSTEM_WORD: &str = "system";

/// The short form item 522 forbids, which the gate refuses outside [`SHORT_FORM_ALLOWED`].
pub(super) const SHORT_FORM: &str = "Intuence OS";
/// What the gate refuses outside [`SHORT_FORM_ALLOWED`]: the short form, and the name with "OS"
/// in an identifier (item 528 (6)). The identifiers' forms are built here, so that this file
/// holds them only as parts.
pub(super) const SHORT_FORMS: &[&str] = &[
    SHORT_FORM,
    concat!("INTUENCE", "_OS"),
    concat!("intuence", "_os"),
];
/// Where the short forms may stand: the decision sheet, whose entries for items 522 and 528 quote
/// the words that forbid them, and this tool. The directive states the rule without them (7.11,
/// the Founder session's reading of 2026-12-10), and so does the matrix.
pub(super) const SHORT_FORM_ALLOWED: &[&str] = &[
    "docs/engineering/OWNER_DECISIONS.md",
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

/// One fixed-width form that item 528 (5) makes brand-free, chosen by function: the old text
/// around the name, what it becomes (the same length where the bytes have a fixed width), and
/// the files it is in (none listed: every file).
pub(super) struct ByFunction {
    pub(super) old: &'static str,
    pub(super) new: &'static str,
    pub(super) files: &'static [&'static str],
    /// What the value is, for the map of the earlier names.
    pub(super) what: &'static str,
}

/// The bench breadcrumb's six bytes in RSI's high 48 bits (owner item 428): `BCRUMB`, for
/// breadcrumb (item 528 (5)). TASKS.md names it too, in lines its records keep.
const BREADCRUMB: &[&str] = &[
    "boot/info/src/bench.rs",
    "docs/engineering/SOURCE_PROVENANCE.md",
];

/// The fixed-width bytes item 528 (5) makes brand-free, chosen by function, in order: the first
/// whose files and text match an occurrence is used. Values chosen by lane C on 2026-12-10 and
/// listed for the pull request: no company's or product's name, and not QEMU's `BOCHS ` or
/// `OEMID `.
pub(super) const BY_FUNCTION: &[ByFunction] = &[
    // The breadcrumb before the OEM ID: the same quoted six bytes in boot/info's bench.rs.
    ByFunction {
        old: "`\"ORIGIN\"`",
        new: "`\"BCRUMB\"`",
        files: BREADCRUMB,
        what: "the bench breadcrumb in RSI's high 48 bits",
    },
    ByFunction {
        old: "`\"ORIGIN\" << 16",
        new: "`\"BCRUMB\" << 16",
        files: BREADCRUMB,
        what: "the bench breadcrumb in RSI's high 48 bits",
    },
    // ACPI's six-byte OEM ID in the tables the tests build and inject: TSTOEM, a test OEM.
    ByFunction {
        old: "slice(b\"ORIGIN\")",
        new: "slice(b\"TSTOEM\")",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "*b\"ORIGIN\"",
        new: "*b\"TSTOEM\"",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "string(\"ORIGIN\")",
        new: "string(\"TSTOEM\")",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "\"ORIGIN\",",
        new: "\"TSTOEM\",",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "\\\"ORIGIN\\\"",
        new: "\\\"TSTOEM\\\"",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "`\"ORIGIN\"`",
        new: "`\"TSTOEM\"`",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "(`ORIGIN`,",
        new: "(`TSTOEM`,",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "oem_id=\"ORIGIN\"",
        new: "oem_id=\"TSTOEM\"",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    ByFunction {
        old: "\"ORIGIN7\"",
        new: "\"TSTOEM7\"",
        files: SIX_BYTE_FILES,
        what: "ACPI's OEM ID in the tables the tests build",
    },
    // The SPCR test table's 8-byte OEM table ID beside its OEM ID: TSTSPCR and a space.
    ByFunction {
        old: "slice(b\"ORIGINSP\")",
        new: "slice(b\"TSTSPCR \")",
        files: &["firmware/acpi/spcr/src/lib.rs"],
        what: "the SPCR test table's OEM table ID",
    },
    ByFunction {
        old: "ORIGINFUZZTBL",
        new: "TSTOEMFUZZTBL",
        files: SIX_BYTE_FILES,
        what: "the fuzz seeds' OEM ID and table ID",
    },
    ByFunction {
        // An AML string, LoadTable's OEM ID between its signature and its table ID.
        old: "ORIGIN\u{0}\u{d}FUZZ",
        new: "TSTOEM\u{0}\u{d}FUZZ",
        files: SIX_BYTE_FILES,
        what: "LoadTable's OEM ID, in an AML string",
    },
    // Sixteen bytes each: the kernel's IPC proof text and the reserved-memory test's fill.
    ByFunction {
        old: "origin ipc proof",
        new: "kernel ipc proof",
        files: &["framekernel/src/ipc_proof.rs"],
        what: "the kernel's IPC proof text, 16 bytes",
    },
    ByFunction {
        old: "ORIGIN TEST FILL",
        new: "MEMORY TEST FILL",
        files: &[],
        what: "the reserved-memory test's fill, 16 bytes",
    },
    // The block cache's 25-byte disk pattern: the blocks of the marked partition.
    ByFunction {
        old: "ORIGIN NVME LBA",
        new: "MARKED NVME LBA",
        files: &[],
        what: "the marked partition's block pattern",
    },
    // The GPT partitions' names (36 UTF-16 units). "System B" has no partition yet.
    ByFunction {
        old: "Origin system A",
        new: "System A",
        files: &[],
        what: "a GPT partition's name",
    },
    ByFunction {
        old: "Origin boot-proof scratch",
        new: "Boot-proof scratch",
        files: &[],
        what: "a GPT partition's name",
    },
    ByFunction {
        old: "Origin data",
        new: "User data",
        files: &[],
        what: "a GPT partition's name",
    },
    ByFunction {
        old: "Origin \\u{263A} data",
        new: "User \\u{263A} data",
        files: &[],
        what: "a GPT partition's name",
    },
    // The bench's control loader, named by ADR-0002 Amendment 7's term (item 528 (6)).
    ByFunction {
        old: "ORIGIN_OS_TYPES_CONTROL",
        new: "OS_MEMORY_TYPES_CONTROL",
        files: &[],
        what: "the bench's control loader (ADR-0002 Amendment 7's term)",
    },
];

/// The words after a possessive (with "own" allowed between) that make it the project's work, not
/// the system's (item 528 (7)): "in Origin's own words" is the project's.
pub(super) const PROJECT_WORDS: &[&str] = &[
    "words",
    "code",
    "specification",
    "specifications",
    "structure",
    "documents",
    "decisions",
    "work",
    "text",
    "keys",
    "repository",
    "provenance",
    "research",
];

/// The nouns the old name modifies as the project's act (item 528 (7) and the 7.11 reading):
/// "signed with ORIGINS attestation" becomes "signed with the project's attestation".
pub(super) const PROJECT_NOUNS: &[&str] = &["attestation"];

/// The words after the name with which an article before it is simply dropped (item 528 (7)):
/// the name stands alone, as a subject or an object. Any other word after it makes the name a
/// modifier ("the Origin runtime"), which a person rewords.
pub(super) const AFTER_THE_NAME: &[&str] = &[
    "is", "are", "was", "were", "has", "have", "had", "does", "do", "did", "can", "could", "will",
    "would", "must", "may", "might", "should", "shall", "and", "or", "but", "in", "on", "at", "to",
    "for", "with", "from", "by", "as", "of", "that", "which", "who", "itself", "under", "into",
    "over", "uses", "runs", "needs", "gives", "keeps", "takes", "itself",
];

/// Where the possessives are listed for a person to read (item 528 (7)).
pub(super) const POSSESSIVES_READ: &[&str] = &["docs/engineering/*", "docs/research/*"];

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
        name: "the map from the earlier names to the new, which the dated records point to (item 528 (4))",
        scope: Scope::Files(&[MAP_FILE]),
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
    // requirements matrix quotes that statement. 7.11 says it on its Product line and at the head
    // of its Revision line, with each earlier name (the coordinating session's hand parts,
    // 2026-12-10). A form keeps the occurrence its first name stands on, so each name has a form
    // of its own. One entry name for 7.10's line and 7.11's, so neither is stale without the other.
    Keep {
        name: "the directive's lines on the earlier names (part 4; 7.11)",
        scope: Scope::Form {
            text: "was called Origin OS until 2026-11-30",
            files: &["CLAUDE.md", "docs/requirements/directive-00-header.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "the directive's lines on the earlier names (part 4; 7.11)",
        scope: Scope::Form {
            text: "and ORIGINS OS until 2026-12-09",
            files: &["CLAUDE.md", "docs/requirements/directive-00-header.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "the directive's lines on the earlier names (part 4; 7.11)",
        scope: Scope::Form {
            text: "public pages used Arnava OS from 2026-12-02 (owner items",
            files: &["CLAUDE.md", "docs/requirements/directive-00-header.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "the directive's lines on the earlier names (part 4; 7.11)",
        scope: Scope::Form {
            text: "named the product ORIGINS OS, in place of",
            files: &["CLAUDE.md", "docs/requirements/directive-00-header.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "the directive's lines on the earlier names (part 4; 7.11)",
        scope: Scope::Form {
            text: "in place of Origin OS (items 423 and 424",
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
    // names there (the rehearsal, 2026-12-10). Pull request 328 reworded the sentence with the
    // public pages' name, and the index's README says when the pages used it (item 528 (4) (c)).
    // A form keeps the occurrence its first name stands on, so each name has a form of its own.
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "first called Origin OS, then ORIGINS",
            files: &["developer-tools/public-index/build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "then ORIGINS, and its public pages",
            files: &["developer-tools/public-index/build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "public pages used Arnava OS.",
            files: &["developer-tools/public-index/build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "Arnava OS from 2026-12-02 (item 449)",
            files: &["developer-tools/public-index/README.md"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "Origin OS\"), home.count(\"ORIGINS\")",
            files: &["developer-tools/public-index/test_build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "ORIGINS\"), home.count(\"Arnava\")",
            files: &["developer-tools/public-index/test_build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "Arnava\")), (1, 1, 1))",
            files: &["developer-tools/public-index/test_build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "Origin OS\", shown)",
            files: &["developer-tools/public-index/test_build.py"],
            end: End::Any,
        },
    },
    Keep {
        name: "the public index's sentence on the earlier names, and its test (ruling 6; item 528 (4) (c))",
        scope: Scope::Form {
            text: "Arnava\", shown)",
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
    // Item 427's magic for the filesystem, which never landed: a record of a decision that item
    // 528 (5) replaced (ADR-0006 Amendment 1 and its rows).
    Keep {
        name: "item 427's filesystem magic, never built: a record (item 528 (5) replaced it)",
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
    // The repository's old addresses (item 524): they forward and are never made again. The
    // address moved in a pull request of its own (327); the QA reports' links to CI runs keep the
    // address they were written with in the dated records' kept lines. The decision sheet is
    // kept whole.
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
/// The alpha's pages, which the design document shows again: each fix applies wherever its old
/// text is, in every file it names. The new name is 16 columns longer than "Arnava OS", and a
/// page is 80 (`framekernel/src/alpha_page.rs`): the title's gap is computed from the name, and
/// the sentence the writer draws in one piece (fixed in `FIXES`) loses its second half, which the
/// last rows already say ("To leave, close this window"). The KVM page has no row to spare.
pub(super) const PAGE_FIXES: &[(&[&str], Fix)] = &[
    // Round 15 (the coordinator's ruling of 2026-12-10, check A): the kernel image's ID is
    // brand-free by function. The second side and the comparer name it once each; lane C never
    // reads them, so the run rewrites them here, unseen.
    (
        &[
            "tests/vnbf-nversion/compare/src/sweep.rs",
            "tests/vnbf-nversion/second/src/tests.rs",
        ],
        Fix {
            path: "",
            old: "intuence.framekernel",
            new: "system.framekernel",
            why: "the kernel image's ID, brand-free by function (round 15), where lane C does not read",
        },
    ),
    (
        &[
            "framekernel/src/alpha_page/first.txt",
            "framekernel/src/alpha_page/last.txt",
            "framekernel/src/alpha_page/last-kvm.txt",
            "docs/design/ALPHA_SCREENS.md",
        ],
        Fix {
            path: "",
            old: concat!(
                "Intuence Operating System 0.1.0-dev, build 0",
                "                        A development snapshot"
            ),
            new: concat!(
                "Intuence Operating System 0.1.0-dev, build 0",
                "        A development snapshot"
            ),
            why: "the pages' title, its gap computed from the longer name (ending at column 76)",
        },
    ),
    (
        &[
            "framekernel/src/alpha_page/last.txt",
            "framekernel/src/alpha_page/last-kvm.txt",
            "docs/design/ALPHA_SCREENS.md",
        ],
        Fix {
            path: "",
            old: "Intuence Operating System has started, checked itself and finished. This page stays here.",
            new: "Intuence Operating System has started, checked itself and finished.",
            why: "the last page's second row of text, within 80 columns",
        },
    ),
    // Two kernel lines whose widest form, every figure at its cap, stays under the console's
    // 160-byte line (the review's T66-R7) only if the longer `intuence-kernel:` prefix is paid
    // for inside them: a word each, chosen from what no other reader of the log looks for.
    // The calibration line, 161 bytes at its widest, gives "least" for "min".
    (
        &[
            "framekernel/frame/src/apic.rs",
            "developer-tools/xtask/src/package_test.rs",
        ],
        Fix {
            path: "",
            old: "); least ",
            new: "); min ",
            why: "the calibration line's least widths, within the console's 160 bytes",
        },
    ),
    // The timer's count line, 160 bytes at its widest, says "spoilt" for "spoiled".
    (
        &["framekernel/frame/src/apic.rs"],
        Fix {
            path: "",
            old: "us; spoiled: ",
            new: "us; spoilt: ",
            why: "the count line's spoiled edges, within the console's 160 bytes",
        },
    ),
    // The alpha page's row for an example that showed the wrong thing: with the full name it
    // ran to 87 columns of the page's 80. The row keeps its first sentence, and "The system
    // went on" stands for the name: 72 columns. ("Wrong" is a word a failure page may not use:
    // the package test's CALMING.)
    (
        &[
            "framekernel/src/alpha_page/tests.rs",
            "docs/design/ALPHA_SCREENS.md",
        ],
        Fix {
            path: "",
            old: "FAILED. It did not show what it should. Intuence Operating System went on.",
            new: "FAILED. It did not show what it should. The system went on.",
            why: "the alpha page's row for a wrong output, within 80 columns",
        },
    ),
    // The file system's test writes a hostname of 10 bytes and reads from offset 7, then
    // overwrites its first 6 bytes: words of the old lengths that name nothing.
    (
        &["framekernel/src/vfs.rs"],
        Fix {
            path: "",
            old: "b\"intuence\\n\"",
            new: "b\"sample-os\\n\"",
            why: "the file system test's 10-byte text",
        },
    ),
];

pub(super) const FIXES: &[Fix] = &[
    // The interface language's two pinned values (item 528 (11)). The directory's interface ID
    // was computed again outside the crate, the two ways its comment gives, which agree:
    // SHA-256 of "vidl.interface.v1\0system.directory.directory", its first 8 bytes read
    // little-endian. The pinned fingerprint moved because the description's first line names
    // the format, now vidl-fingerprint 2; the new value is the code's, as the test's comment
    // says a format change is.
    Fix {
        path: "developer-tools/oidl/src/tests/fingerprints.rs",
        old: "moved it from 74a42979…505d, format 1's.\n",
        new: "moved it from 74a42979…505d, format 1's. The format's new name,\n    // vidl-fingerprint (item 528 (9)), moved it from b7bb3cbe…ebc2.\n",
        why: "the pinned fingerprint's history",
    },
    Fix {
        path: "developer-tools/oidl/src/tests/fingerprints.rs",
        old: "\"b7bb3cbe175f3059d7e018f5d97ef1cdd80cf47b08f57072a97db745a8e0ebc2\"",
        new: "\"ae3270e3433816d3a8526df0a4b1c6f949a53a9bbb0834b18f124b24231bd283\"",
        why: "the pinned fingerprint, with the format's new name",
    },
    Fix {
        path: "developer-tools/oidl/src/tests/fingerprints.rs",
        old: "Computed on 2026-12-01 with",
        new: "Computed again on 2026-12-10 with",
        why: "the directory's interface ID: when it was computed",
    },
    Fix {
        path: "developer-tools/oidl/src/tests/fingerprints.rs",
        old: "/// 0x64b90f06950b5a55\n",
        new: "/// 0x2cb4a8d449ba87e2\n",
        why: "the directory's interface ID, computed outside the crate with Python",
    },
    Fix {
        path: "developer-tools/oidl/src/tests/fingerprints.rs",
        old: "/// 555a0b95060fb964\n",
        new: "/// e287ba49d4a8b42c\n",
        why: "the directory's interface ID, computed outside the crate with shasum",
    },
    Fix {
        path: "developer-tools/oidl/src/tests/fingerprints.rs",
        old: "0x64b9_0f06_950b_5a55",
        new: "0x2cb4_a8d4_49ba_87e2",
        why: "the directory's interface ID, its known answer",
    },
    // The generator lists a crate's files in path order, and the new names sort differently:
    // `intuence_…` before `lib.rs`, `system_…` and `vidl_rt.rs` after it.
    Fix {
        path: "developer-tools/oidl/tests/generated.rs",
        old: "            \"lib.rs\",\n            \"vidl_rt.rs\",\n            \"intuence_fixture_other/mod.rs\",\n            \"intuence_fixture_other/other/client.rs\",\n            \"intuence_fixture_other/other/mod.rs\",\n            \"intuence_fixture_other/other/server.rs\",\n            \"intuence_fixture_other/types.rs\",\n            \"system_kernel/mod.rs\",\n            \"system_kernel/types.rs\",\n",
        new: "            \"intuence_fixture_other/mod.rs\",\n            \"intuence_fixture_other/other/client.rs\",\n            \"intuence_fixture_other/other/mod.rs\",\n            \"intuence_fixture_other/other/server.rs\",\n            \"intuence_fixture_other/types.rs\",\n            \"lib.rs\",\n            \"system_kernel/mod.rs\",\n            \"system_kernel/types.rs\",\n            \"vidl_rt.rs\",\n",
        why: "the generated crate's files, in the order the generator lists them",
    },
    // The start record's test: its first argument's 6 bytes are counted into the record's size
    // and offsets, so it takes a word of the same length that names nothing.
    Fix {
        path: "runtime/abi/src/lib.rs",
        old: "[b\"intuence\", b\"\", b\"seven b\"]",
        new: "[b\"sample\", b\"\", b\"seven b\"]",
        why: "the start record test's first argument, brand-free at its old length",
    },
    Fix {
        path: "runtime/abi/src/lib.rs",
        old: "first_arg + 10], b\"intuence\");",
        new: "first_arg + 10], b\"sample\");",
        why: "where the start record test finds its first argument",
    },
    // The count line's widest form in its test, where the string breaks before the word.
    Fix {
        path: "framekernel/frame/src/apic.rs",
        old: "\n             spoiled: 99+ gap,",
        new: "\n             spoilt: 99+ gap,",
        why: "the count line's widest form, pinned in its test",
    },
    // The alpha page's const for that row, where the name is a placeholder.
    Fix {
        path: "framekernel/src/alpha_page.rs",
        old: "\"FAILED. It did not show what it should. <name> went on.\"",
        new: "\"FAILED. It did not show what it should. The system went on.\"",
        why: "the alpha page's row for a wrong output, within 80 columns",
    },
    // The page's module must not hold the name it takes from the one constant (its test says so).
    Fix {
        path: "framekernel/src/alpha_page.rs",
        old: "since Intuence Operating System loads no microcode itself",
        new: "since the system loads no microcode itself",
        why: "the alpha page's module, which takes the name only from the constant",
    },
    // The tree's name and the name a tester sees were two names until the rename (owner items
    // 432 and 449); now they are one, and the page shows it.
    Fix {
        path: "framekernel/src/alpha_page/tests.rs",
        old: "        assert!(!text(&page).contains(intuence_version::PRODUCT));\n",
        new: "",
        why: "the alpha page test's check that the tree's other name is not shown: it is one name now",
    },
    Fix {
        path: "framekernel/src/vfs.rs",
        old: "fs.write(\"/etc/hostname\", 0, b\"Intuence Operating System\").unwrap();",
        new: "fs.write(\"/etc/hostname\", 0, b\"SAMPLE\").unwrap();",
        why: "the file system test's 6-byte overwrite",
    },
    Fix {
        path: "framekernel/src/vfs.rs",
        old: "b\"ORIGIN-os\\n",
        new: "b\"SAMPLE-os\\n",
        why: "the file system test's text after the overwrite",
    },
    // Two payloads the kernel's network proofs send. The boot checker pins the lengths they
    // give (a 65-byte echo frame, a 30-byte TCP payload), and the old texts began `origin-os`:
    // `sample-os` keeps both lengths, as in the file system's test. Round 12's boot found them.
    Fix {
        path: "framekernel/src/kernel.rs",
        old: "let payload = b\"intuence tcp loopback payload\";",
        new: "let payload = b\"sample-os tcp loopback payload\";",
        why: "the TCP loopback proof's payload, at the 30 bytes the boot checker pins",
    },
    Fix {
        path: "framekernel/src/kernel.rs",
        old: "let payload = b\"intuence over the wire\";",
        new: "let payload = b\"sample-os over the wire\";",
        why: "the ICMP echo proof's payload, for the 65-byte frame the boot checker pins",
    },
    // The packer's test program: its read-only data keeps its 21 bytes (exe.rs counts them),
    // with a word that names nothing.
    Fix {
        path: "developer-tools/onbf-pack/src/tests/elf_writer.rs",
        old: "b\"intuence read-only data\"",
        new: "b\"sample read-only data\"",
        why: "the packer's test data, brand-free at its old length",
    },
    // The export list's test edits its names by their first word, which is the generator's
    // `origin_kernel_*` and so follows it to `system` (item 528 (10)); alone, the tool reads it
    // as the English word.
    Fix {
        path: "developer-tools/onbf-pack/src/tests/corelib.rs",
        old: "replacen(\"0 origin\", \"x origin\", 1)",
        new: "replacen(\"0 system\", \"x system\", 1)",
        why: "the export list test's first entry, by its new first word",
    },
    Fix {
        path: "developer-tools/onbf-pack/src/tests/corelib.rs",
        old: "replacen(\"0 origin\", \"4294967296 origin\", 1)",
        new: "replacen(\"0 system\", \"4294967296 system\", 1)",
        why: "the export list test's number past 32 bits",
    },
    Fix {
        path: "developer-tools/onbf-pack/src/tests/corelib.rs",
        old: "replacen(\"7 origin\", \"0 origin\", 1)",
        new: "replacen(\"7 system\", \"0 system\", 1)",
        why: "the export list test's numbers out of order",
    },
    // The last page's sentence, which the writer draws in one piece: with the longer name it
    // would run past the page's 80 columns (see `PAGE_FIXES`).
    Fix {
        path: "framekernel/src/alpha_page.rs",
        old: "has started, checked itself and finished. This page stays here.\"",
        new: "has started, checked itself and finished.\"",
        why: "the last page's sentence, within 80 columns with the longer name",
    },
    // The bench breadcrumb's hex (item 528 (5)): "BCRUMB" in ASCII, and the tests' wrong magic
    // one letter off it, as "ORIGIO" was.
    Fix {
        path: "boot/info/src/bench.rs",
        old: "pub const MAGIC: u64 = 0x4F52_4947_494E;",
        new: "pub const MAGIC: u64 = 0x4243_5255_4D42;",
        why: "the breadcrumb's magic, BCRUMB (item 528 (5))",
    },
    Fix {
        path: "boot/info/src/bench.rs",
        old: "0x4F52_4947_494E_02F8)",
        new: "0x4243_5255_4D42_02F8)",
        why: "the breadcrumb test's register value",
    },
    Fix {
        path: "boot/info/src/bench.rs",
        old: "0x4F52_4947_494F_02F8,",
        new: "0x4243_5255_4D43_02F8,",
        why: "the breadcrumb test's wrong magic",
    },
    Fix {
        path: "boot/info/src/bench.rs",
        old: "0x4F52_4947_494E_0000,",
        new: "0x4243_5255_4D42_0000,",
        why: "the breadcrumb test's magic with port 0",
    },
    Fix {
        path: "boot/info/src/bench.rs",
        old: "            0x4F52_4947_494E,\n",
        new: "            0x4243_5255_4D42,\n",
        why: "the breadcrumb test's magic unshifted",
    },
    // Every other fixed-width value that spells an old name when decoded, chosen by function
    // (the Founder's reading of item 528 (5), 2026-12-10).
    Fix {
        path: "framekernel/frame/src/early.rs",
        old: "let pattern = 0x4F52_4947_494E_0000 | i as u64;",
        new: "let pattern = 0x4D45_4D50_4154_0000 | i as u64;",
        why: "the frame proof's RAM pattern, MEMPAT for memory pattern (item 528 (5))",
    },
    Fix {
        path: "security/random/src/tests/world.rs",
        old: "    0x4F52_4947_494E_0000 + u64::from(cpu) * 0x100 + instruction",
        new: "    0x5453_5452_4E47_0000 + u64::from(cpu) * 0x100 + instruction",
        why: "the random test world's seed base, TSTRNG for the test's generator instructions (item 528 (5))",
    },
    Fix {
        path: "security/random/tools/seed_reference.py",
        old: "self.seed = 0x4F524947494E0000 + cpu * 0x100 + which",
        new: "self.seed = 0x545354524E470000 + cpu * 0x100 + which",
        why: "the seed reference's seed base, the test world's (seed_reference.txt is made again)",
    },
    Fix {
        path: "developer-tools/onbf-pack/tests/rustc_kernel.rs",
        old: "    magic: 0x4F52_4947_494E_5442,",
        new: "    magic: 0x5245_4C4F_4354_424C,",
        why: "the relocation test's table magic, RELOCTBL (item 528 (5))",
    },
    Fix {
        path: "developer-tools/onbf-pack/tests/rustc_kernel.rs",
        old: "const MAGIC: u64 = 0x4F52_4947_494E_5442;",
        new: "const MAGIC: u64 = 0x5245_4C4F_4354_424C;",
        why: "the relocation test's table magic, as the program writes it",
    },
    // The loader's 16-bit strings in UCS-2: "Loader" in place of the old name, six units as before
    // (the wcslen regression test counts them).
    Fix {
        path: "tests/toolchain/uefi_smoke.rs",
        old: "/// \"Intuence Operating System\" as UCS-2, NUL-terminated.\nstatic NAME: [u16; 7] = [0x4F, 0x72, 0x69, 0x67, 0x69, 0x6E, 0];",
        new: "/// \"Loader\" as UCS-2, NUL-terminated.\nstatic NAME: [u16; 7] = [0x4C, 0x6F, 0x61, 0x64, 0x65, 0x72, 0];",
        why: "the wcslen test's six-unit string, Loader (item 528 (5))",
    },
    Fix {
        path: "boot/uefi/src/uefi.rs",
        old: "// \"Intuence Operating System\", then a second string after the first NUL that must not be counted.\n        let s: [u16; 10] = [0x4F, 0x72, 0x69, 0x67, 0x69, 0x6E, 0, 0x4F, 0x53, 0];",
        new: "// \"Loader\", then a second string after the first NUL that must not be counted.\n        let s: [u16; 10] = [0x4C, 0x6F, 0x61, 0x64, 0x65, 0x72, 0, 0x4F, 0x53, 0];",
        why: "char16_len's test string, Loader (item 528 (5))",
    },
    Fix {
        path: "boot/uefi/src/uefi.rs",
        old: "let s: [u16; 5] = [0x4F, 0x72, 0x69, 0, 0x67];",
        new: "let s: [u16; 5] = [0x4C, 0x6F, 0x61, 0, 0x64];",
        why: "copy_char16_string's test string, cut from Loader as it was from the old name",
    },
    Fix {
        path: "boot/uefi/src/uefi.rs",
        old: "assert_eq!(&buf[..n], &[0x4F, 0x72, 0x69]);",
        new: "assert_eq!(&buf[..n], &[0x4C, 0x6F, 0x61]);",
        why: "copy_char16_string's test string, as copied",
    },
    // The NHLT test's table as the fuzz harness's writer makes it: the OEM ID it writes now,
    // TSTOEM, and the checksum sealed again (0x2C becomes 0x18).
    Fix {
        path: "firmware/acpi/tables/src/nhlt.rs",
        old: "0xFF, 0x2C, 0x4F, 0x52, 0x49, 0x47,\n            0x49, 0x4E, 0x46,",
        new: "0xFF, 0x18, 0x54, 0x53, 0x54, 0x4F,\n            0x45, 0x4D, 0x46,",
        why: "the NHLT test's built table: the OEM ID TSTOEM, sealed again (item 528 (5))",
    },
    // The initramfs's banner, display text like the motd (the Founder, 2026-12-10).
    Fix {
        path: "framekernel/assets/initramfs.tar:boot/banner.txt",
        old: "Origin OS Origin OS Origin OS Origin OS \n",
        new: "Intuence Operating System\n",
        why: "the initramfs's banner, the full name written once",
    },
    // The kind is a bare word in the list's cells and its key, which the English rule keeps, and
    // a quoted word in the code, which is renamed (the rehearsal, 2026-12-10).
    Fix {
        path: "docs/requirements/specifications.md",
        old: "`origin`, the project's own specification",
        new: "`intuence`, the project's own specification",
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
/// kept, the headings whose sections are kept whole, what keeps them). A section ends at the next
/// heading of its level or higher (ruling Q9 and its extension of 2026-11-30: each quotes the old
/// forms only as what they replace).
pub(super) const SHAPED: &[(&str, bool, &[&str], &str)] = &[
    // ADR-0006, under its name before the rename and after it.
    (
        "docs/adr/ADR-0006-*.md",
        false,
        &["## Amendment 1 "],
        "the rename's own record (ruling Q9)",
    ),
    // ADR-0001's Amendment 1, heading included, as accepted: a dated record, which Amendment 2
    // replaces and whose first lines say so (the Founder session, 2026-12-10, on item 528 (4)'s
    // reading).
    (
        "docs/adr/ADR-0001-*.md",
        false,
        &["## Amendment 1 "],
        "ADR-0001's Amendment 1 as accepted (item 463), which Amendment 2 replaces (item 528 (4)'s reading)",
    ),
];

/// The dated records (ruling 6, narrowed by item 528 (4)'s reading of 2026-12-10): the task list,
/// the QA reports and the dated reviews keep the names their entries were written with, but not
/// whole. The run lists the lines that hold an earlier name in [`KEPT_LINES_FILE`], once, and the
/// gate keeps exactly those lines and checks every other, so a new or changed line cannot bring
/// an earlier name back.
pub(super) const DATED: &[&str] = &[
    "docs/engineering/TASKS.md",
    "docs/engineering/QA_REPORT_ALPHA_*.md",
    "docs/engineering/*REVIEW_*.md",
];
/// The name the dated records' kept lines are counted under.
pub(super) const DATED_LINES: &str =
    "the dated records' lines written before the rename (ruling 6; item 528 (4))";
/// The hashes of the dated records' kept lines, per file: written by the run, read by the gate.
pub(super) const KEPT_LINES_FILE: &str = "developer-tools/xtask/src/product_name/kept-lines.txt";
/// The map from the earlier names to the new, which the dated records' head line points to: the
/// run writes it from this table and the set, and the gate holds it to them.
pub(super) const MAP_FILE: &str = "docs/engineering/EARLIER_NAMES.md";
/// The dated records' head line.
const DATED_NOTE: &str = "> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.";

/// Part 14's dated note, added once after a kept document's first line, and the dated records'
/// head line (item 528 (4)).
pub(super) const NOTES: &[(&str, &str)] = &[
    (
        "docs/engineering/CLAUDE-v7.*.md",
        "> The product's name has been Intuence Operating System since 2026-12-09 (owner items 519 to 522). This archived revision keeps the names it was written with.",
    ),
    (
        "docs/hardware/records/*.md",
        "> The product's name has been Intuence Operating System since 2026-12-09 (owner items 519 to 522). The console log beside this record keeps the earlier name as the machine printed it.",
    ),
    (DATED[0], DATED_NOTE),
    (DATED[1], DATED_NOTE),
    (DATED[2], DATED_NOTE),
    // The research note whose command block stays as written, in a marked region (the Founder
    // session's reading of 2026-12-10, round 14's third question): it takes the dated records' head
    // line too.
    (
        "docs/research/2026-11-12-first-bare-metal-boot.md",
        DATED_NOTE,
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
        what: "the interface compiler's fingerprint label, which drops the product's name when the set names the language (item 528 (9))",
        files: &[],
        forms: &["origin.oidl.interface.v1"],
        vectors: "every interface fingerprint and the locks (`--update`); one independent AI review (item 528 (11))",
    },
    Bytes {
        what: "the system's own interfaces and the core library's name, now system.kernel, system.directory and system.core, which the interface IDs hash (item 528 (10))",
        files: &[],
        forms: &[
            "\"origin.core\"",
            "\"origin.kernel\"",
            "\"origin.directory\"",
        ],
        vectors: "every interface ID and fingerprint, the locks (`--update`), the core library's export listing, and the images that import from it: the N-version corpus, fixtures and fuzz seeds; one independent AI review (item 528 (11))",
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
        what: "brand-free by function: the GPT partitions' names, System A, Boot-proof scratch and User data (item 528 (5))",
        files: &[],
        forms: &[
            "Origin system A",
            "Origin data",
            "Origin \\u{263A} data",
            "Origin boot-proof scratch",
        ],
        vectors: "the test disk image (xtask writes it at each boot) and the GPT tests' expectations, which the run renames",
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
        what: "brand-free by function: ACPI's six-byte OEM ID in the test tables, TSTOEM, and the bench breadcrumb, BCRUMB (item 528 (5))",
        files: SIX_BYTE_FILES,
        forms: &["\"ORIGIN\"", "ORIGIN7", "ORIGINFUZZTBL", "ORIGIN\\0"],
        vectors: "the ACPI fuzz seeds that hold the OEM ID (binary, made by tests/fuzz/harness/examples/seeds.rs), the tables the boot proofs inject, and the census's expected lines",
    },
    Bytes {
        what: "brand-free by function: the IPC proof's text, kernel ipc proof, and the test fill, MEMORY TEST FILL (16 bytes each, item 528 (5))",
        files: &[],
        forms: &["origin ipc proof", "ORIGIN TEST FILL"],
        vectors: "the IPC proof's boot lines if they print the text; the reserved-memory proof's fill",
    },
    Bytes {
        what: "brand-free by function: the block cache's 25-byte disk pattern, MARKED NVME LBA (item 528 (5))",
        files: &[],
        forms: &["ORIGIN NVME LBA"],
        vectors: "the test disk's pattern blocks, which xtask writes at each boot",
    },
    Bytes {
        what: "brand-free: IntuenceFS's 8-byte magic, the set's magic.filesystem (item 528 (5); the owner chose NATIVEFS, item 529)",
        files: &[],
        forms: &["ORIGINFS"],
        vectors: "IntuenceFS's images and tests, and ADR-0006's amendment for the new magic (item 529)",
    },
    Bytes {
        what: "fixed-width values that spell the old name when decoded, each given a value by function by a hand fix (item 528 (5)): the bench breadcrumb, BCRUMB; the frame proof's RAM pattern, MEMPAT; the random test world's seed base, TSTRNG; the relocation test's magic, RELOCTBL; the loader tests' UCS-2 strings, Loader; the NHLT test's OEM ID, TSTOEM",
        files: &[],
        forms: &[
            "4F52_4947_494E",
            "4F524947494E",
            "0x4F, 0x72, 0x69, 0x67, 0x69, 0x6E",
            "0x4F, 0x52, 0x49, 0x47",
        ],
        vectors: "security/random's seed_reference.txt (seed_reference.py); the rest are tests' own values",
    },
];

/// A form the byte views look for (round 15; lane C's plan of 2026-12-10).
#[derive(Debug)]
pub(super) struct ByteForm {
    /// The form's letters.
    pub(super) form: &'static str,
    /// Matched in any case (the six letters), or as written.
    pub(super) any_case: bool,
    /// Letters that, right after the form, make it another word (`ORIG` before `IN`).
    pub(super) not_before: &'static str,
    /// Looked for in plain text too: a tag the product's name led, which no word rule reads.
    pub(super) tag: bool,
    /// The set's key whose value replaces the form byte for byte (`acronym`, or an `abbr.`
    /// key), or none: a person renames it by function.
    pub(super) set_key: Option<&'static str>,
}

/// The forms the byte views look for: both names' six letters, the container's and the formats'
/// old letters, and the tags the product's name led (the AI review of round 14's labels file).
/// Three-letter tags such as `OKC` are left out: too many unrelated constants would match them,
/// and the set's rules read them where they stand as words.
pub(super) const BYTE_FORMS: &[ByteForm] = &[
    ByteForm {
        form: "origin",
        any_case: true,
        not_before: "",
        tag: false,
        set_key: None,
    },
    ByteForm {
        form: "arnava",
        any_case: true,
        not_before: "",
        tag: false,
        set_key: None,
    },
    ByteForm {
        form: "ONBF",
        any_case: false,
        not_before: "",
        tag: false,
        set_key: Some("acronym"),
    },
    // OCBOR's first four letters: a four-byte constant spells only them (the contract's
    // `4F43424F`), and a longer spelling holds them too.
    ByteForm {
        form: "OCBO",
        any_case: false,
        not_before: "",
        tag: false,
        set_key: Some("cbor"),
    },
    ByteForm {
        form: "OIDL",
        any_case: false,
        not_before: "",
        tag: false,
        set_key: Some("idl"),
    },
    ByteForm {
        form: "OSUITE",
        any_case: false,
        not_before: "",
        tag: false,
        set_key: Some("suite"),
    },
    ByteForm {
        form: "ORIG",
        any_case: false,
        not_before: "IN",
        tag: true,
        set_key: None,
    },
    ByteForm {
        form: "ORGN",
        any_case: false,
        not_before: "",
        tag: true,
        set_key: None,
    },
    ByteForm {
        form: "ORRV",
        any_case: false,
        not_before: "",
        tag: true,
        set_key: None,
    },
];

/// A byte-view hit that is not the product's name: a form, the files, and a text its line holds.
pub(super) struct ByteKeep {
    /// The name the report counts it under, with its reason.
    pub(super) name: &'static str,
    pub(super) form: &'static str,
    pub(super) files: &'static [&'static str],
    /// A text the hit's line must hold (none: any line).
    pub(super) line: &'static str,
}

/// The byte views' false matches, each with its reason. One that keeps nothing is stale.
pub(super) const BYTE_KEEPS: &[ByteKeep] = &[ByteKeep {
    // Round 15 (the coordinator's ruling of 2026-12-10): `verify.sh` now expects CTRL's bytes.
    name: "a dated record of an observed verify.sh run, whose kept crash input began with the fuzz control's old magic: it stays as observed",
    form: "ORGN",
    files: &["docs/toolchain/VERIFICATION.md"],
    line: "its first four bytes 4f52474e (4f52474e is ORGN)",
}];

/// The header that holds the container's magic: every other spelling of it must equal this one
/// (check B, the Founder session's, 2026-12-10).
pub(super) const MAGIC_SOURCE: &str = "runtime/vnbf/format/src/header.rs";

/// The files whose lines the tool never prints, only their places: the N-version comparison's
/// clean room, and xtask's main.rs, whose signing and tamper functions lane C does not read.
pub(super) const UNSHOWN: &[&str] = &[
    "tests/vnbf-nversion/compare/*",
    "tests/vnbf-nversion/second/*",
    "tests/onbf-nversion/compare/*",
    "tests/onbf-nversion/second/*",
    "*known-disagreements*",
    "*-check.raw",
    "*disagreements*.txt",
    "*lcov*",
    "*coverage*",
    "developer-tools/xtask/src/main.rs",
];

/// The tool's own files, which the table keeps whole for the old forms they hold, but which the
/// gate's article rule reads like any other file.
pub(super) const TOOL_FILES: &[&str] = &[
    "developer-tools/xtask/src/product_name.rs",
    "developer-tools/xtask/src/product_name/*.rs",
];
