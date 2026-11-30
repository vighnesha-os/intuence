//! The product-name module's tests (TASKS item 215). Kept whole by the table's own entry: its
//! fixtures hold the old forms, which the rename must never touch.

use super::*;

fn text<'a>(path: &'a str, bytes: &'a [u8]) -> Text<'a> {
    Text {
        path,
        bytes,
        regions: regions(path, bytes).unwrap(),
    }
}

/// The verdicts on every occurrence of `s` in a file at `path`.
fn judged(path: &str, s: &str) -> Vec<Verdict> {
    let t = text(path, s.as_bytes());
    verdicts(&t).unwrap().into_iter().map(|(_, v)| v).collect()
}

/// The kinds the gate would name in `s`, at `path`: what a planted control must produce.
fn refused(path: &str, s: &str) -> Vec<Kind> {
    judged(path, s)
        .into_iter()
        .filter_map(|v| match v {
            Verdict::Renamed { kind, .. } => Some(kind),
            _ => None,
        })
        .collect()
}

/// `s`, renamed as a file at `path`, with the table's fixes and notes.
fn renamed(path: &str, s: &str) -> String {
    let change = change_text(path, s.as_bytes(), &mut Used::default()).unwrap();
    String::from_utf8(change.new.unwrap_or_else(|| s.as_bytes().to_vec())).unwrap()
}

#[test]
fn the_new_name_and_english_words_are_not_the_old_name() {
    for s in [
        "ORIGINS OS",
        "origins-kernel:",
        "original",
        "Originally",
        "originates",
        "origination",
        "Origins",
    ] {
        assert_eq!(judged("a.md", s), vec![Verdict::NotTheName], "{s}");
    }
}

#[test]
fn each_form_becomes_the_new_name() {
    for (old, new) in [
        ("the Origin OS kernel", "the ORIGINS OS kernel"),
        ("ORIGIN OS — DIRECTIVE", "ORIGINS OS — DIRECTIVE"),
        (
            "Origin Server and Origin SDK",
            "ORIGINS Server and ORIGINS SDK",
        ),
        (
            "the Origin Native Binary Format",
            "the ORIGINS Native Binary Format",
        ),
        (
            "Origin's loader, Origin\u{2019}s kernel",
            "ORIGINS' loader, ORIGINS\u{2019} kernel",
        ),
        ("Origin-owned keys", "ORIGINS-owned keys"),
        ("OriginFS, version 0", "ORIGINSFS, version 0"),
        ("magic `\"ORIGINFS\"`", "magic `\"ORIGINSF\"`"),
        ("OriginFirmware-1.zip", "ORIGINSFirmware-1.zip"),
        ("use origin_frame::stack;", "use origins_frame::stack;"),
        ("origin-frame = { path }", "origins-frame = { path }"),
        ("`origin.core`'s stubs", "`origins.core`'s stubs"),
        ("origin::install", "origins::install"),
        ("#include <origin/kernel.h>", "#include <origins/kernel.h>"),
        ("liborigin_core.so", "liborigins_core.so"),
        (
            "origin_kernel_handle_close(h)",
            "origins_kernel_handle_close(h)",
        ),
        ("ORIGIN_KAT_SCALE=1", "ORIGINS_KAT_SCALE=1"),
        ("\\EFI\\ORIGIN\\KERNEL.ONBF", "\\EFI\\ORIGINS\\KERNEL.ONBF"),
        (
            "\\\\EFI\\\\ORIGIN\\\\KERNEL.ONBF",
            "\\\\EFI\\\\ORIGINS\\\\KERNEL.ONBF",
        ),
        ("/boot/efi/EFI/ORIGIN/x", "/boot/efi/EFI/ORIGINS/x"),
        (
            "origin-kernel: boot verdict: 1 of 1",
            "origins-kernel: boot verdict: 1 of 1",
        ),
        ("origin-boot: read x", "origins-boot: read x"),
        ("serial=ORIGIN0001", "serial=ORIGINS0001"),
        ("b\"origin udp\"", "b\"origins udp\""),
        ("PR vighnesha-os/origin-os#2", "PR vighnesha-os/origins#2"),
        ("\"/work/origin-os\"", "\"/work/origins\""),
        ("hostname origin-os\\n", "hostname origins\\n"),
        (
            "origin-os-atom-horizontal-4k.png",
            "origins-os-atom-horizontal-4k.png",
        ),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
}

#[test]
fn a_mangled_name_gets_its_length_raised() {
    for (old, new) in [
        (
            "_RNvNtCs1_16origin_boot_uefi4uefi10char16_len",
            "_RNvNtCs1_17origins_boot_uefi4uefi10char16_len",
        ),
        (
            "_ZN12origin_frame5stack17STACK_REGION_BASE17h4567E",
            "_ZN13origins_frame5stack17STACK_REGION_BASE17h4567E",
        ),
        (
            "contains(\"11origin_boot7measure\")",
            "contains(\"12origins_boot7measure\")",
        ),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
    // A number that does not count the identifier after it is not a length.
    assert_eq!(renamed("x/a.rs", "1origin_x"), "1origins_x");
    assert_eq!(mangled_length(b"99origin_x", 2), None);
}

#[test]
fn a_second_run_changes_nothing() {
    let once = renamed(
        "framekernel/src/testfill.rs",
        "Origin OS; origin_frame; *b\"ORIGIN TEST FILL\"; 16origin_boot_uefi; Origin's",
    );
    assert_eq!(renamed("framekernel/src/testfill.rs", &once), once);
    assert!(once.contains("*b\"ORIGINS TESTFILL\""), "{once}");
    assert!(once.contains("17origins_boot_uefi"), "{once}");
}

#[test]
fn the_kept_forms_stay() {
    for (path, s) in [
        ("docs/a.md", "`origin/main` and origin/land/batch-12"),
        ("docs/a.md", "vivo has shipped \"OriginOS\""),
        (
            "docs/a.md",
            "kernel signature verified: origin-kernel, Ed25519",
        ),
        ("docs/a.md", "the context origin/onbf/1/origin-release"),
        (
            "boot/uefi/trust/README.md",
            "TEST-ONLY-origin-kernel.ed25519",
        ),
        ("docs/a.md", "a package of unknown origin"),
        (
            "framekernel/src/pin.rs",
            "fn judge(origin: CallOrigin) { match origin {} }",
        ),
        (
            "framekernel/src/process.rs",
            "syscall_origin: (u64, u64), self.origin.0",
        ),
        (
            "framekernel/src/process.rs",
            "let mapped = self.origin.mapped_at(base).ok_or(Error::InvalidArgs)?;",
        ),
        (
            "docs/engineering/TASKS.md",
            "\"Always refer ORIGINS or ORIGINS OS not Origin OS, update everywhere\"",
        ),
        (
            "docs/adr/ADR-0019-acpi.md",
            "(\"Use Origin's own name\", decision sheet item 315)",
        ),
        (
            "docs/engineering/ROLES_CHECK_2026-11-11.md",
            "> 52. Compute and AI Accelerator Architect. Own the Origin Compute API, accelerator",
        ),
        (
            "docs/research/2026-11-20-rental-b-findings.md",
            "`read \\EFI\\ORIGIN\\KERNEL.ONBF (1925512 bytes)`",
        ),
        (
            "docs/toolchain/VERIFICATION.md",
            "00000000 T _RNvNtCs7bMe39j7wgH_16origin_boot_uefi4uefi10char16_len",
        ),
        (
            "docs/research/2026-11-20-rental-b-findings.md",
            "under the owner's `~/.local/state/origin-bench/`.",
        ),
        (
            "developer-tools/bench/latitude.py",
            "OLD_STATE = Path.home() / \".local\" / \"state\" / \"origin-bench\"",
        ),
        ("docs/a.md", "the system-call origin before it"),
        (
            "boot/uefi/src/bench.rs",
            "t[10..16].copy_from_slice(b\"ORIGIN\");",
        ),
        (
            "firmware/acpi/aml/src/tests/load.rs",
            "load_table_of(\"OEMT\", \"ORIGIN7\", \"\")",
        ),
        (
            "developer-tools/xtask/src/turns.rs",
            "const FILE_NAME: &str = \"origin-xtask-turn.lock\";",
        ),
        (
            "developer-tools/xtask/src/turns.rs",
            "pub(crate) const HELD: &str = \"ORIGIN_XTASK_LOCK_HELD\";",
        ),
        (
            "developer-tools/xtask/src/main.rs",
            "  ORIGIN_XTASK_LOCK_HELD              set by a run that holds the turn",
        ),
        (
            "developer-tools/bench/latitude.py",
            "((\"origin-kernel:\", KERNEL_LINE),)",
        ),
        (
            "docs/engineering/CLAUDE-v7.1.md",
            "# ORIGIN OS — Origin's directive",
        ),
        ("docs/hardware/records/a.log", "origin-kernel: boot verdict"),
        (
            "security/crypto/tools/ed25519_reference.py",
            "hashlib.sha512(f\"origin-crypto/ed25519/{label}/{counter}\".encode())",
        ),
        (
            "security/crypto/tools/mldsa_reference.py",
            "hashlib.sha512(f\"origin-crypto/mldsa/{label}/{counter}\".encode())",
        ),
        (
            "security/crypto/tools/ed25519_reference.py",
            "b\"abc\", b\"Origin OS\",",
        ),
        (
            "security/crypto/tools/mldsa_reference.py",
            "(b\"Origin OS\", b\"origin/onbf/1/publisher\"),",
        ),
    ] {
        assert!(
            refused(path, s).is_empty(),
            "{path}: {s}: {:?}",
            judged(path, s)
        );
        assert!(
            judged(path, s)
                .iter()
                .any(|v| matches!(v, Verdict::Kept(_))),
            "{path}: {s}"
        );
    }
}

#[test]
fn a_kept_form_applies_only_where_it_is_listed() {
    // The six-byte field outside its files, the bench's kept prefix outside the bench tool, the
    // kernel's English word outside the kernel's files, and a role followed by a colon (a log
    // prefix) are each renamed.
    assert_eq!(
        refused("docs/a.md", "copy_from_slice(b\"ORIGIN\")"),
        vec![Kind::Capitals]
    );
    assert_eq!(
        refused("x/a.py", "\"origin-kernel:\""),
        vec![Kind::LogPrefix]
    );
    assert_eq!(refused("x/a.rs", "fn f(origin: u8)"), vec![Kind::Word]);
    assert_eq!(
        refused("docs/a.md", "origin-kernel: x"),
        vec![Kind::LogPrefix]
    );
    // The kernel's files keep the English word, but not the product in sample text or a name.
    assert_eq!(
        refused("framekernel/src/ipc_proof.rs", "b\"origin ipc proof\""),
        vec![Kind::Word]
    );
    assert_eq!(
        refused(
            "framekernel/src/pin.rs",
            "`origin.core`'s offsets; Origin's pin"
        ),
        vec![Kind::Interface, Kind::Possessive]
    );
    // A dashed name longer than a role is not the role.
    assert_eq!(
        refused("docs/a.md", "origin-kernel-client"),
        vec![Kind::Identifier]
    );
}

#[test]
fn a_marked_region_keeps_what_it_holds_and_nothing_else() {
    let s = format!("Origin OS {REGION_OPEN}`origin-kernel: boot verdict`{REGION_CLOSE} Origin OS");
    assert_eq!(
        refused("docs/a.md", &s),
        vec![Kind::FullName, Kind::FullName]
    );
    assert_eq!(
        renamed("docs/a.md", &s),
        format!("ORIGINS OS {REGION_OPEN}`origin-kernel: boot verdict`{REGION_CLOSE} ORIGINS OS")
    );
}

#[test]
fn a_region_left_open_or_closed_twice_is_an_error() {
    let open = format!("a {REGION_OPEN} Origin");
    assert!(
        regions("docs/a.md", open.as_bytes())
            .unwrap_err()
            .contains("never closes")
    );
    let nested = format!("{REGION_OPEN} {REGION_OPEN} {REGION_CLOSE}");
    assert!(
        regions("docs/a.md", nested.as_bytes())
            .unwrap_err()
            .contains("inside another")
    );
    let stray = format!("a {REGION_CLOSE}");
    assert!(
        regions("docs/a.md", stray.as_bytes())
            .unwrap_err()
            .contains("never opened")
    );
}

#[test]
fn the_sheet_keeps_its_cells_and_the_renames_record() {
    let sheet = "docs/engineering/OWNER_DECISIONS.md";
    let s = "## Items\n\nOrigin OS prose.\n\n| # | Question | Answer |\n|---|---|---|\n| 315, answered | Origin's own name, \"Origin OS\"? | **Origin's own name** |\n\n### The product is ORIGINS (items 423 and 424): 2026-11-30\n\nInstead of Origin OS.\n\n### Next\n\nOrigin again.\n";
    let kinds = refused(sheet, s);
    assert_eq!(
        kinds,
        vec![Kind::FullName, Kind::ShortName],
        "{:?}",
        judged(sheet, s)
    );
    // The same text in another file keeps nothing: five are renamed, and the one after "of" is
    // left for a person.
    assert_eq!(refused("docs/a.md", s).len(), 5);
    assert_eq!(left("docs/a.md", s), vec!["after \"of\""]);
}

#[test]
fn a_kept_section_runs_to_a_heading_of_its_level_or_higher() {
    let sheet = "docs/engineering/OWNER_DECISIONS.md";
    let s = "### The rename's open points, the mirror's timing and A24's wording (items 425 to 429): Accepted\n\nIn place of OriginFS's magic.\n\n#### Inside\n\nOrigin OS still kept.\n\n## Next part\n\nOrigin renamed.\n";
    assert_eq!(
        refused(sheet, s),
        vec![Kind::ShortName],
        "{:?}",
        judged(sheet, s)
    );
    // ADR-0006's amendment, under the file's name before the rename and after it.
    let adr = "# ADR-0006\n\nOriginFS.\n\n## Amendment 1 (Accepted, 2026-11-30): the magic\n\nIn place of `\"ORIGINFS\"`.\n";
    for path in [
        "docs/adr/ADR-0006-originfs.md",
        "docs/adr/ADR-0006-originsfs.md",
    ] {
        assert_eq!(refused(path, adr), vec![Kind::Filesystem], "{path}");
    }
}

#[test]
fn code_that_names_the_markers_opens_no_region() {
    let s =
        format!("const A: &str = \"{REGION_OPEN}\"; Origin; const B: &str = \"{REGION_CLOSE}\";");
    assert!(regions("x/a.rs", s.as_bytes()).unwrap().is_empty());
    assert_eq!(refused("x/a.rs", &s), vec![Kind::ShortName]);
}

#[test]
fn a_hand_fix_applies_once_and_then_finds_its_work_done() {
    let path = "framekernel/src/ipc_proof.rs";
    let once = renamed(path, "const TEXT: &[u8; 16] = b\"origin ipc proof\";");
    assert_eq!(once, "const TEXT: &[u8; 16] = b\"origins ipcproof\";");
    assert_eq!(renamed(path, &once), once);
    // A fix whose text is gone and whose work is not there is an error, not a silent pass.
    let err = change_text(path, b"nothing here", &mut Used::default())
        .err()
        .unwrap();
    assert!(err.contains("finds its old text 0 times"), "{err}");
}

#[test]
fn a_kept_document_gets_its_note_once() {
    let path = "docs/hardware/records/2026-11-20-x.md";
    let once = renamed(path, "# Rental A\n\nOrigin booted.\n");
    let note = table::NOTES[1].1;
    assert_eq!(once, format!("# Rental A\n\n{note}\n\nORIGINS booted.\n"));
    assert_eq!(renamed(path, &once), once);
}

/// A ustar archive of `members`, as the initramfs is built: mode, owner and time zero.
fn tar(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, data) in members {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..108].copy_from_slice(b"0000000\0");
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[148..156].fill(b' ');
        h[156] = b'0';
        h[257..263].copy_from_slice(b"ustar\0");
        let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        let mut block = data.to_vec();
        block.resize(data.len().div_ceil(512) * 512, 0);
        out.extend_from_slice(&block);
    }
    out.extend_from_slice(&[0; 1024]);
    out
}

#[test]
fn the_initramfs_is_rebuilt_in_place() {
    let old = tar(&[
        ("etc/hostname", b"origin-os\n"),
        ("etc/motd", b"Welcome to Origin OS.\n"),
    ]);
    let (new, counts) = rebuild_tar(
        "framekernel/assets/initramfs.tar",
        &old,
        &mut Used::default(),
    )
    .unwrap();
    assert_eq!(new.len(), old.len());
    assert_eq!(
        new,
        tar(&[
            ("etc/hostname", b"origins\n"),
            ("etc/motd", b"Welcome to ORIGINS OS.\n")
        ])
    );
    assert_eq!(counts.values().sum::<usize>(), 2);
    // Rebuilt again, it does not change.
    assert_eq!(
        rebuild_tar(
            "framekernel/assets/initramfs.tar",
            &new,
            &mut Used::default()
        )
        .unwrap()
        .0,
        new
    );
}

#[test]
fn a_member_that_would_outgrow_its_blocks_is_refused() {
    let full = vec![b'x'; 506];
    let mut data = full.clone();
    data.extend_from_slice(b"origin");
    let old = tar(&[("a", &data)]);
    let err = rebuild_tar("t.tar", &old, &mut Used::default()).unwrap_err();
    assert!(err.contains("no longer fits"), "{err}");
}

#[test]
fn paths_are_renamed_by_the_same_rules() {
    let mut used = Used::default();
    for (old, new) in [
        (
            "framekernel/syscalls/src/origin_kernel/mod.rs",
            Some("framekernel/syscalls/src/origins_kernel/mod.rs"),
        ),
        (
            "sdk/interfaces/origin.kernel.oidl",
            Some("sdk/interfaces/origins.kernel.oidl"),
        ),
        ("origin-version.toml", Some("origins-version.toml")),
        (
            "docs/adr/ADR-0006-originfs.md",
            Some("docs/adr/ADR-0006-originsfs.md"),
        ),
        ("boot/uefi/trust/TEST-ONLY-origin-kernel.mldsa87", None),
        (
            "docs/requirements/directive-02-original-source-policy.md",
            None,
        ),
    ] {
        assert_eq!(
            renamed_path(old, &mut used).unwrap().as_deref(),
            new,
            "{old}"
        );
    }
}

#[test]
fn mixed_case_is_an_error_with_its_place() {
    let t = text("x/a.rs", b"\nfoo oRiGiN");
    let err = verdicts(&t).unwrap_err();
    assert!(
        err.contains("x/a.rs:2:") && err.contains("mixed case"),
        "{err}"
    );
}

#[test]
fn the_table_holds_together() {
    for keep in table::KEPT {
        if let Scope::Form { text, .. } = &keep.scope {
            assert!(
                !occurrences(text.as_bytes()).is_empty(),
                "{}: {text}",
                keep.name
            );
        }
    }
    for special in table::SPECIAL {
        assert!(
            !occurrences(special.old.as_bytes()).is_empty(),
            "{}",
            special.old
        );
        assert!(
            occurrences(special.new.as_bytes()).iter().all(|&i| {
                special
                    .new
                    .as_bytes()
                    .get(i + LETTERS.len())
                    .is_some_and(|b| b.eq_ignore_ascii_case(&b's'))
            }),
            "{}",
            special.new
        );
    }
    for fix in table::FIXES {
        assert_ne!(fix.old, fix.new, "{}", fix.why);
        assert!(
            !fix.new.contains(fix.old),
            "{}: a second run would apply it again",
            fix.why
        );
    }
    assert!(table::NOTES.iter().all(|(_, note)| {
        occurrences(note.as_bytes())
            .iter()
            .all(|&i| note.as_bytes().get(i + LETTERS.len()) == Some(&b'S'))
    }));
}

#[test]
fn matches_path_takes_one_star() {
    assert!(matches_path("docs/a.md", "docs/a.md"));
    assert!(matches_path(
        "docs/engineering/CLAUDE-v7.*.md",
        "docs/engineering/CLAUDE-v7.10.md"
    ));
    assert!(matches_path(
        "firmware/acpi/*.rs",
        "firmware/acpi/aml/src/tests/load.rs"
    ));
    assert!(!matches_path(
        "firmware/acpi/*.rs",
        "firmware/acpi/aml/README.md"
    ));
    assert!(!matches_path(
        "docs/engineering/CLAUDE-v7.*.md",
        "CLAUDE.md"
    ));
}

/// The gate's negative controls (contract §4): each planted form, alone in a file, fails the
/// gate with its named kind; KN0, with nothing planted, passes.
#[test]
fn each_planted_form_fails_the_gate_with_its_kind() {
    assert!(
        refused(
            "docs/adr/ADR-0001.md",
            "ORIGINS OS, origins-kernel:, original"
        )
        .is_empty(),
        "KN0"
    );
    for (control, path, plant, kind) in [
        (
            "KN1",
            "docs/adr/ADR-0001.md",
            "the Origin OS loader",
            Kind::FullName,
        ),
        ("KN2", "x/a.rs", "// Origin's comment", Kind::Possessive),
        ("KN3", "docs/a.md", "# ORIGIN OS", Kind::FullName),
        ("KN4", "x/a.rs", "\"origin-kernel: boot\"", Kind::LogPrefix),
        ("KN5", "x/a.rs", "use origin_frame::x;", Kind::Identifier),
        (
            "KN6",
            "sdk/interfaces/a.oidl",
            "library origin.core;",
            Kind::Interface,
        ),
        ("KN7", "x/a.rs", "liborigin_core", Kind::Identifier),
        (
            "KN8",
            ".github/workflows/ci.yml",
            "ORIGIN_KAT_SCALE: 1",
            Kind::Variable,
        ),
        (
            "KN9",
            "x/a.rs",
            "\"\\\\EFI\\\\ORIGIN\\\\KERNEL.ONBF\"",
            Kind::BootPath,
        ),
        ("KN10", "docs/a.md", "OriginFS", Kind::Filesystem),
        ("KN11", "x/a.rs", "16origin_boot_uefi", Kind::Mangled),
        ("KN12", "x/a.rs", "let origin = 1;", Kind::Word),
        (
            "KN13",
            "docs/a.md",
            "the Origin Server",
            Kind::EditionOrComponent,
        ),
        (
            "KN14",
            "docs/a.md",
            "the Origin Shared Library",
            Kind::FormatExpansion,
        ),
        (
            "KN15",
            "docs/a.md",
            "vighnesha-os/origin-os#9",
            Kind::OldRepositoryName,
        ),
        (
            "KN16",
            "x/a.rs",
            "b\"Origin OS random root, 1\"",
            Kind::Label,
        ),
    ] {
        assert_eq!(refused(path, plant), vec![kind], "{control}: {plant}");
    }
}

#[test]
fn binary_bytes_are_found_and_kept_only_where_listed() {
    let mut used = Used::default();
    let seed = b"\0\x0dSSDT\0\x0dORIGIN\0\x0dFUZZ\0";
    assert!(
        binary_findings("tests/fuzz/seeds/aml/seed-01", seed, &mut used)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        binary_findings("x/a.bin", seed, &mut used).unwrap().len(),
        1
    );
    let corpus = b"\0korigin-test\0";
    assert_eq!(
        binary_findings("tests/onbf-nversion/corpus/made/a.onbf", corpus, &mut used)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn only_the_old_names_of_the_variables_xtask_reads_are_refused() {
    let names = |v: &[&str]| {
        v.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .into_iter()
    };
    let listed = ["ORIGINS_LOOM_DEEP", "ORIGINS_XTASK_LOCK_HELD"];
    let read = |name: &str| listed.contains(&name);
    let families = ["ORIGINS_LOOM_"];
    // One old name refused, its new one named.
    let err = refuse_old_names(names(&["ORIGIN_LOOM_DEEP", "HOME"]), &read, &families).unwrap_err();
    assert!(
        err.contains("ORIGIN_LOOM_DEEP is now ORIGINS_LOOM_DEEP"),
        "{err}"
    );
    // A member of a family xtask reads whole, refused the same way.
    let err = refuse_old_names(names(&["ORIGIN_LOOM_SPINS"]), &read, &families).unwrap_err();
    assert!(
        err.contains("ORIGIN_LOOM_SPINS is now ORIGINS_LOOM_SPINS"),
        "{err}"
    );
    // An unrelated variable with the same first letters passes, as do the new names.
    let others = names(&["ORIGIN_FOO", "ORIGINS_LOOM_DEEP", "ORIGINAL"]);
    assert!(refuse_old_names(others, &read, &families).is_ok());
}

#[test]
fn the_turn_locks_variable_is_not_refused_until_step_2() {
    // The old tree's `exclusive` gives its children the turn lock's variable under the name it
    // has kept, and the rename's own run is such a child: the guard must let it through.
    let set = ["ORIGIN_XTASK_LOCK_HELD".to_string()].into_iter();
    assert!(refuse_old_names(set, &reads_variable, &[crate::loom::SEARCH_FAMILY]).is_ok());
    assert!(reads_variable(crate::turns::HELD));
}

#[test]
fn the_guard_asks_each_module_that_reads_variables() {
    // The boot settings keep their names private and answer for them; the guard holds none.
    assert!(reads_variable(crate::loom::DEEP));
    assert!(reads_variable(crate::loom::EXPERIMENT));
    assert!(!reads_variable("HOME"));
    assert!(!reads_variable(crate::loom::SEARCH_FAMILY));
}

/// What the judgement rule leaves for a person in `s`, at `path`.
fn left(path: &str, s: &str) -> Vec<&'static str> {
    judged(path, s)
        .into_iter()
        .filter_map(|v| match v {
            Verdict::Judge(why) => Some(why),
            _ => None,
        })
        .collect()
}

#[test]
fn another_bodys_name_is_kept_and_a_doubtful_one_left_for_a_person() {
    // The Developer Certificate of Origin is the Linux Foundation's, not the product's.
    let dco = "certify the [Developer Certificate of Origin, version 1.1](https://developercertificate.org/)";
    assert_eq!(
        judged("CONTRIBUTING.md", dco),
        vec![Verdict::Kept("another body's name (part 14)")]
    );
    assert_eq!(renamed("CONTRIBUTING.md", dco), dco);
    // Not renamed, and refused by the gate, until a person decides.
    for (s, why) in [
        ("a Certificate of Origin for the goods", "after \"of\""),
        ("the Certificate Origin field", "after \"Certificate\""),
        ("the country of origin of a part", "after \"of\""),
        ("the scope of Origin is wide", "after \"of\""),
        ("an Acme Origin cloud", "after a capitalised word"),
    ] {
        assert_eq!(left("docs/a.md", s), vec![why], "{s}");
        assert_eq!(renamed("docs/a.md", s), s, "{s}");
    }
    // A context a person judged the product's is renamed, and sentence starts pass.
    for (old, new) in [
        ("no mark of Origin's tests", "no mark of ORIGINS' tests"),
        ("/// The Origin region kind", "/// The ORIGINS region kind"),
        ("(d) Have Origin set it", "(d) Have ORIGINS set it"),
        ("| Touches Origin |", "| Touches ORIGINS |"),
        (
            "It ran. Then Origin halted.",
            "It ran. Then ORIGINS halted.",
        ),
    ] {
        assert!(left("docs/a.md", old).is_empty(), "{old}");
        assert_eq!(renamed("docs/a.md", old), new);
    }
}

#[test]
fn the_gate_refuses_what_is_left_for_a_person() {
    // A finding, not a pass: the dry run reports it, and the gate names it.
    let mut used = Used::default();
    let change = change_text("docs/a.md", b"the scope of Origin", &mut used).unwrap();
    assert!(change.new.is_none());
    assert_eq!(change.judged.len(), 1);
}

#[test]
fn a_plain_copy_is_read_with_its_hidden_directories_but_git() {
    // The end-to-end controls run the gate on `git archive`'s export, which is no checkout:
    // its CI workflows and cargo's settings must be read there as they are in git.
    let dir = crate::target_dir()
        .join("xtask")
        .join("product-name-plain-copy");
    let _ = std::fs::remove_dir_all(&dir);
    for path in [
        "README.md",
        ".github/workflows/ci.yml",
        ".cargo/config.toml",
        ".git/HEAD",
        ".github/.hidden/x",
        "target/x",
    ] {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "x").unwrap();
    }
    let hidden = hidden_paths(&dir).unwrap();
    std::fs::remove_dir_all(dir.join(".git")).unwrap();
    let all = all_paths(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(hidden, [".cargo/config.toml", ".github/workflows/ci.yml"]);
    assert_eq!(
        all,
        [
            ".cargo/config.toml",
            ".github/workflows/ci.yml",
            "README.md"
        ]
    );
}

#[test]
fn the_reference_scripts_keep_only_their_labels_and_messages() {
    // A printed header names the crate, as its committed file does after the rename.
    let script = "security/crypto/tools/ed25519_reference.py";
    assert_eq!(
        renamed(
            script,
            "print(\"# vectors for origin-crypto. Generated by\")"
        ),
        "print(\"# vectors for origins-crypto. Generated by\")"
    );
    assert_eq!(
        renamed(script, "msg = b\"Origin OS\"  # not Origin OS's name"),
        "msg = b\"Origin OS\"  # not ORIGINS OS's name"
    );
    // The same forms in another file are renamed.
    assert_eq!(
        renamed("security/crypto/src/a.rs", "f\"origin-crypto/ed25519/{x}\""),
        "f\"origins-crypto/ed25519/{x}\""
    );
}

#[test]
fn a_kept_fields_method_call_stays_and_the_library_is_still_renamed() {
    // The field reads like an interface's name before a method; only its receiver tells.
    let p = "framekernel/src/process.rs";
    assert_eq!(
        renamed(p, "self.origin.mapped_at(base) /// maps `origin.core`"),
        "self.origin.mapped_at(base) /// maps `origins.core`"
    );
    assert_eq!(
        renamed("framekernel/src/other.rs", "self.origin.mapped_at(base)"),
        "self.origins.mapped_at(base)"
    );
}

#[test]
fn the_owners_quoted_words_are_kept_only_where_they_are_quoted() {
    // TASKS line 215 is the rename's own record (ruling Q9): the owner's words stay as given.
    let quote = "\"Always refer ORIGINS or ORIGINS OS not Origin OS, update everywhere\"";
    assert_eq!(renamed("docs/engineering/TASKS.md", quote), quote);
    // The same words in another file are renamed, and so is the product's name in TASKS.md.
    assert_eq!(
        renamed("docs/a.md", quote),
        "\"Always refer ORIGINS or ORIGINS OS not ORIGINS OS, update everywhere\""
    );
    assert_eq!(
        renamed("docs/engineering/TASKS.md", "Origin OS boots"),
        "ORIGINS OS boots"
    );
    // A record's prose is renamed beside its kept quotation.
    let roles = "the NPU with the Origin Compute API (§37); Own the Origin Compute API";
    assert_eq!(
        renamed("docs/engineering/ROLES_CHECK_2026-11-11.md", roles),
        "the NPU with the ORIGINS Compute API (§37); Own the Origin Compute API"
    );
}
