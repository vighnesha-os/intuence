//! The product-name module's tests (TASKS items 215 and 263). Kept whole by the table's own
//! entry: its fixtures hold the old forms, which the rename must never touch. The format set here
//! is a placeholder, a test's and nobody's choice (owner item 523).

use super::*;

/// A placeholder set: every field the parser asks for, none a choice.
const PLACEHOLDER: &str = r#"
# A placeholder set for the tests: not a choice.
status = "placeholder"
acronym = "QNBF"
expansion = "Placeholder Binary Format"
ext.exe = "qexe"
ext.lib = "qlib"
ext.app = "qapp"
ext.pkg = "qpkg"
ext.drv = "qdrv"
ext.sym = "qsym"
ext.container = "qnbf"
ext.interface = "qidl"
roles = "qsys"
name.exe = "Placeholder Executable"
name.lib = "Placeholder Library"
name.app = "Placeholder Application"
name.pkg = "Placeholder Installer"
name.drv = "Placeholder Driver"
name.key_certificate = "Placeholder Key Certificate"
magic.signature = "QNBFSIG1"
magic.key = "QNBFKEY1"
magic.test_key = "QNBFTKEY"
magic.filesystem = "QFSMAGIC"
abbr.cbor = "QCBOR"
abbr.key_certificate = "QKC"
abbr.suite = "QSUITE"
"#;

fn set() -> FormatSet {
    formats::parse(PLACEHOLDER).unwrap()
}

fn text<'a>(path: &'a str, bytes: &'a [u8]) -> Text<'a> {
    Text {
        path,
        bytes,
        regions: regions(path, bytes).unwrap(),
        set: None,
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

/// What the rules leave for a person in `s`, at `path`: the reword list.
fn left(path: &str, s: &str) -> Vec<&'static str> {
    judged(path, s)
        .into_iter()
        .filter_map(|v| match v {
            Verdict::Judge(why) => Some(why),
            _ => None,
        })
        .collect()
}

/// `s`, renamed as a file at `path` with the placeholder set, with the table's fixes and notes.
fn renamed(path: &str, s: &str) -> String {
    let set = set();
    let change = change_text(path, s.as_bytes(), &mut Used::default(), Some(&set), None).unwrap();
    String::from_utf8(change.new.unwrap_or_else(|| s.as_bytes().to_vec())).unwrap()
}

#[test]
fn english_words_gits_remote_and_inner_words_are_not_the_old_name() {
    for s in [
        "original",
        "Originally",
        "originates",
        "origination",
        "ORIGINAL",
        "the origin of a call",
        "point of origin",
        "git push origin main",
        "git diff origin/main",
        "refs/remotes/origin/land/batch-25",
        "TheOrigin",
    ] {
        // Not the old name, by a rule or by the table's entry for git's remote.
        assert!(
            refused("x/a.md", s).is_empty(),
            "{s}: {:?}",
            judged("x/a.md", s)
        );
        assert!(left("x/a.md", s).is_empty(), "{s}");
        assert_eq!(renamed("x/a.md", s), s);
    }
}

#[test]
fn each_form_becomes_the_new_name() {
    for (old, new) in [
        // No article before the full name (item 528 (7)): dropped where the name stands alone.
        ("the Origin OS.", "Intuence Operating System."),
        (
            "The ORIGINS OS is ours",
            "Intuence Operating System is ours",
        ),
        (
            "ORIGINS OS — a directive",
            "Intuence Operating System — a directive",
        ),
        (
            "Origin, ORIGINS and Arnava.",
            "Intuence Operating System, Intuence Operating System and Intuence Operating System.",
        ),
        ("ARNAVA OS", "Intuence Operating System"),
        (
            "Origin Server and ORIGINS SDK",
            "Intuence Server and Intuence SDK",
        ),
        (
            "Arnava Desktop, Origin OS UI",
            "Intuence Desktop, Intuence UI",
        ),
        (
            "Origin Compositor and Origin Setup",
            "Intuence Compositor and Intuence Setup",
        ),
        ("Origin's kernel", "The system's kernel"),
        ("Origin\u{2019}s kernel", "The system\u{2019}s kernel"),
        ("ORIGINS' kernel", "The system's kernel"),
        ("Arnava's page", "The system's page"),
        ("OriginFS and OriginFs", "IntuenceFS and IntuenceFS"),
        (
            "`origin-kernel: boot verdict`",
            "`intuence-kernel: boot verdict`",
        ),
        ("use origin_frame::random;", "use intuence_frame::random;"),
        ("origin.core.v1", "system.core.v1"),
        ("origin.input.v1", "intuence.input.v1"),
        (
            "ORIGIN_LOOM_DEEP and ORIGINS_X",
            "INTUENCE_LOOM_DEEP and INTUENCE_X",
        ),
        ("origins-version.toml", "intuence-version.toml"),
        ("OriginFirmware", "IntuenceFirmware"),
        ("arnava-site", "intuence-site"),
        ("origin-os-x and origin-osx", "intuence-x and intuence-osx"),
        ("b\"origin-os\\n\"", "b\"intuence\\n\""),
        ("\\EFI\\ORIGIN\\FIRST.OSE", "\\EFI\\INTUENCE\\FIRST.QEXE"),
        (
            "Origin OS random root",
            "Intuence Operating System random root",
        ),
        (
            "the origin.oidl.interface.v1 label",
            "the intuence.oidl.interface.v1 label",
        ),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
}

#[test]
fn a_formats_name_for_people_comes_from_the_set() {
    for (old, new) in [
        (
            "the Origin Native Binary Format (ONBF)",
            "the Placeholder Binary Format (QNBF)",
        ),
        (
            "ORIGINS System Executable (`.ose`)",
            "Placeholder Executable (`.qexe`)",
        ),
        ("the Origin OS Shared Library", "the Placeholder Library"),
        ("Origin Key Certificates", "Placeholder Key Certificate"),
        (
            "Origin Software Installer and Origin Driver Package",
            "Placeholder Installer and Placeholder Driver",
        ),
    ] {
        let got = renamed("x/a.md", old);
        // The plural `s` stays where it was: the set's name is singular.
        let want = if old.ends_with("Certificates") {
            format!("{new}s")
        } else {
            new.to_string()
        };
        assert_eq!(got, want, "{old}");
    }
    // The gate, which has no set, still finds the old name there.
    assert_eq!(
        refused("x/a.md", "Origin Application Bundle"),
        vec![Kind::FormatExpansion]
    );
}

#[test]
fn the_formats_tokens_follow_the_set_and_their_boundaries() {
    for (old, new) in [
        ("ONBFSIG1 and ONBFTKEY", "QNBFSIG1 and QNBFTKEY"),
        ("b\"\\x89ONBF\\r\\n\\x1a\"", "b\"\\x89QNBF\\r\\n\\x1a\""),
        (
            "onbf-pack, onbf_first, onbf/format",
            "qnbf-pack, qnbf_first, qnbf/format",
        ),
        ("OnbfHeader and ParsedOnbf", "QnbfHeader and ParsedQnbf"),
        ("two ONBFs", "two QNBFs"),
        ("ONBF-R3 and ONBF-MERKLE-1", "QNBF-R3 and QNBF-MERKLE-1"),
        ("KERNEL.ONBF and a.onbf", "KERNEL.QNBF and a.qnbf"),
        (
            "a.ose, b.osl, c.oapp, d.osi, e.od, f.osym",
            "a.qexe, b.qlib, c.qapp, d.qpkg, e.qdrv, f.qsym",
        ),
        ("x.osem and y.odt", "x.osem and y.odt"),
        (
            "\"[dependencies]\\nonbf-pack = 1\"",
            "\"[dependencies]\\nqnbf-pack = 1\"",
        ),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
    // What the boundaries refuse is listed for a person, not renamed.
    let set = set();
    let s = b"onbfdump and the `ose` profile; ACPI's _OSI, OSI_STRINGS and Self::Osi";
    let change = change_text("x/a.md", s, &mut Used::default(), Some(&set), None).unwrap();
    assert!(change.new.is_none());
    let forms: Vec<&str> = change.left.iter().map(|(_, form, _)| *form).collect();
    assert_eq!(forms, ["ONBF", "ose"]);
}

#[test]
fn an_extension_is_renamed_only_where_a_files_name_ends() {
    for (old, new) in [
        ("boots FIRST.OSE.", "boots FIRST.QEXE."),
        (
            "sdk/interfaces/origin.kernel.oidl",
            "sdk/interfaces/system.kernel.qidl",
        ),
        (
            "the label origin.oidl.interface.v1",
            "the label intuence.oidl.interface.v1",
        ),
        ("[profile.dev.package.oidl]", "[profile.dev.package.oidl]"),
        (
            "[profile.dev.package.onbf-merkle]",
            "[profile.dev.package.qnbf-merkle]",
        ),
        ("let v = self.osi(args)?;", "let v = self.osi(args)?;"),
        ("x.ose_loader and y.od-z", "x.ose_loader and y.od-z"),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
}

#[test]
fn the_signing_contexts_and_roles_follow_item_527() {
    for (old, new) in [
        (
            "b\"origin/onbf/1/origin-kernel\"",
            "b\"qnbf/1/qsys-kernel\"",
        ),
        (
            "\"origin/onbf/1/origin-boot-program\"",
            "\"qnbf/1/qsys-boot-program\"",
        ),
        (
            "\"origin/onbf/1/publisher\" and \"origin/onbf/1/\"",
            "\"qnbf/1/publisher\" and \"qnbf/1/\"",
        ),
        (
            "the role `origin-kernel`'s key",
            "the role `qsys-kernel`'s key",
        ),
        (
            "sign(\"KRN\", \"origin-release\")",
            "sign(\"KRN\", \"qsys-release\")",
        ),
        (
            "TEST-ONLY-origin-driver-attest.ed25519",
            "TEST-ONLY-qsys-driver-attest.ed25519",
        ),
        (
            "\"TEST-ONLY origin-kernel key 1\"",
            "\"TEST-ONLY qsys-kernel key 1\"",
        ),
        // The kernel's log prefix and a longer dashed name are not roles.
        (
            "origin-kernel: boot verdict",
            "intuence-kernel: boot verdict",
        ),
        (
            "origin-kernel-client and origin-releases",
            "intuence-kernel-client and intuence-releases",
        ),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
    // Without a set, the gate still finds the old name in each.
    assert_eq!(
        refused("x/a.rs", "\"origin/onbf/1/origin-kernel\""),
        vec![Kind::SigningContext]
    );
    assert_eq!(
        refused("x/a.rs", "role origin-release,"),
        vec![Kind::SigningRole]
    );
}

#[test]
fn a_sentence_that_cannot_take_the_full_name_is_left_for_a_person() {
    for (s, why) in [
        ("the scope of Origin", "after \"of\""),
        (
            "a Origin machine",
            "after \"a\" or \"an\": the full name takes no article",
        ),
        // No article before the full name (the Founder session's ruling under item 527 (6)): a
        // person rewords these by function, "a process on the system", "the system's kernel".
        (
            "an Origin OS process",
            "after \"a\" or \"an\": the full name takes no article",
        ),
        (
            "an Origin OS kernel",
            "after \"a\" or \"an\": the full name takes no article",
        ),
        ("a Origin SDK", "after \"a\": the new name takes \"an\""),
        (
            "an Origin Shared Library",
            "an article before a format's name: the set's name decides it",
        ),
        ("Origin-owned code", "a hyphenated compound"),
        ("Origin OS-owned code", "a hyphenated compound"),
        (
            "the Origin Compute API",
            "before a name that is not one of the six components",
        ),
        (
            "Origin Driver ABI",
            "before a name that is not one of the six components",
        ),
        (
            "ORIGIN KERNEL LOG",
            "in capitals among capitals: fixed-width bytes or a heading",
        ),
        (
            "the Origin system tools",
            "before \"system\": the full name would say it twice",
        ),
        (
            "Origins",
            "\"Origins\" in title case: the English word or the old name",
        ),
        ("Originfoo", "the name joined to a word"),
        (
            "a licence compatible with ORIGINS': BSD",
            "a possessive with its noun left out, or a closing quote",
        ),
        // ORIGINFS standing alone takes the set's magic.filesystem; joined, it is left.
        (
            "the ORIGINFSx magic",
            "the filesystem in capitals (ORIGINSFS, or the magic joined to a word): a person decides",
        ),
        (
            "the Origin OS kernel",
            "after \"the\", before a word: the full name takes no article",
        ),
    ] {
        assert_eq!(left("x/a.md", s), [why], "{s}");
        assert_eq!(renamed("x/a.md", s), s, "{s}: not renamed");
    }
}

#[test]
fn a_mangled_name_gets_its_length_raised() {
    assert_eq!(
        renamed("x/a.txt", "_ZN16origin_boot_uefi4mainE"),
        "_ZN18intuence_boot_uefi4mainE"
    );
    assert_eq!(
        renamed("x/a.txt", "17origins_boot_uefi"),
        "18intuence_boot_uefi"
    );
    assert_eq!(renamed("x/a.txt", "14OriginFirmware"), "16IntuenceFirmware");
    // Two old names in one identifier: the length grows by both.
    assert_eq!(renamed("x/a.txt", "13origin_origin"), "17intuence_intuence");
    // Digits that cannot count the identifier are not its length.
    assert_eq!(renamed("x/a.txt", "99origin_x"), "99intuence_x");
}

#[test]
fn a_second_run_changes_nothing() {
    let s = "Origin OS, ORIGINS SDK, Arnava's page, origin_frame, ORIGIN_X, OriginFS, \
             the Origin Native Binary Format (ONBF), a.ose, ONBFSIG1, the scope of Origin";
    let once = renamed("x/a.md", s);
    assert_ne!(once, s);
    assert_eq!(renamed("x/a.md", &once), once);
}

#[test]
fn the_kept_forms_stay() {
    for (path, s) in [
        ("x/a.md", "the Developer Certificate of Origin"),
        ("x/a.md", "vivo's OriginOS"),
        (
            "x/a.md",
            "github.com/vighnesha-os/origin-os.git and vighnesha-os/arnava",
        ),
        ("x/a.py", "icon = \"assets/branding/arnava-icon.png\""),
        (
            "x/a.md",
            "![logo](assets/branding/origin-os-atom-horizontal-4k.png)",
        ),
        ("framekernel/src/syscall.rs", "the call's origin"),
        ("x/a.rs", "let o = CallOrigin::Range;"),
        (
            "developer-tools/public-index/build.py",
            "first called Origin OS, then ORIGINS, and its public pages used Arnava OS. Many of the",
        ),
        (
            "developer-tools/public-index/README.md",
            "Public pages used\n  Arnava OS from 2026-12-02 (item 449). The repository's files",
        ),
        (
            "developer-tools/public-index/test_build.py",
            "self.assertEqual((home.count(\"Origin OS\"), home.count(\"ORIGINS\"), home.count(\"Arnava\")), (1, 1, 1))",
        ),
        (
            "developer-tools/public-index/test_build.py",
            "self.assertNotIn(\"Origin OS\", shown)",
        ),
        (
            "developer-tools/public-index/test_build.py",
            "self.assertNotIn(\"Arnava\", shown)",
        ),
        (
            "CLAUDE.md",
            "The product was called Origin OS until 2026-11-30 and ORIGINS OS until 2026-12-09; public pages used Arnava OS from 2026-12-02 (owner items 423, 424, 449 and 519 to 522).",
        ),
        (
            "CLAUDE.md",
            "Revision 7.10 (2026-11-30) named the product ORIGINS OS, in place of Origin OS (items 423 and 424; TASKS item 215).",
        ),
    ] {
        assert!(refused(path, s).is_empty(), "{s}: {:?}", judged(path, s));
        assert!(left(path, s).is_empty(), "{s}");
        assert_eq!(renamed(path, s), s, "{s}");
    }
}

#[test]
fn a_file_kept_whole_keeps_the_formats_names_too() {
    for path in [
        "docs/engineering/OWNER_DECISIONS.md",
        "docs/AUTHORSHIP.md",
        "docs/engineering/SIMILARITY_LOADER_2026-12-03.md",
        "docs/engineering/handoffs/2026-11-07-handoff.md",
        "docs/hardware/records/2026-11-20-x.log",
    ] {
        let s = "Origin OS and ONBF's .ose";
        assert!(refused(path, s).is_empty(), "{path}");
        assert_eq!(renamed(path, s), s, "{path}");
    }
}

#[test]
fn a_kept_form_applies_only_where_it_is_listed() {
    assert_eq!(
        renamed("x/a.rs", "b\"origin ipc proof\""),
        "b\"intuence ipc proof\""
    );
    // The six-byte OEM ID is kept only in the files that hold such fields.
    assert_eq!(refused("x/a.rs", "*b\"ORIGIN\""), vec![Kind::ShortName]);
    // A field read through `origin.` is an identifier. The AML oracle's own results were kept
    // under that name until they were renamed by function, to `ours`; no keep is left for them.
    assert_eq!(
        renamed("x/a.rs", "match origin.load {"),
        "match intuence.load {"
    );
    assert_eq!(
        renamed(
            "developer-tools/xtask/src/aml_oracle.rs",
            "match origin.load {"
        ),
        "match intuence.load {"
    );
}

#[test]
fn the_directives_quoted_statements_wait_for_its_own_change() {
    let s = "| ID | Requirement | Kind | Implementation |\n\
             |---|---|---|---|\n\
             | S3-02 | ORIGINS-owned implementations of Origin's loader. | rule | src/originfs.rs |\n";
    let matrix = "docs/requirements/directive-02-original-source-policy.md";
    assert!(left(matrix, s).is_empty(), "{:?}", judged(matrix, s));
    let out = renamed(matrix, s);
    assert!(
        out.contains("| ORIGINS-owned implementations of Origin's loader. |"),
        "{out}"
    );
    assert!(out.contains("| src/intuencefs.rs |"), "{out}");
    // Elsewhere the same sentence is the reword list's.
    assert!(!left("docs/requirements/adr-0001.md", s).is_empty());
}

#[test]
fn the_package_tests_prefixes_grow_with_the_name() {
    // The calibration line's sample takes the kernel's word for its least widths, a hand fix.
    let s = ".map(|m| m.get(..38).unwrap_or(m.as_str()))\n\"origin-kernel: x\"\n\
             HALT_LINE.get(..38).unwrap(),\n(limit 100); least 43\n";
    let out = renamed("developer-tools/xtask/src/package_test.rs", s);
    assert_eq!(
        out,
        ".map(|m| m.get(..40).unwrap_or(m.as_str()))\n\"intuence-kernel: x\"\n\
         HALT_LINE.get(..40).unwrap(),\n(limit 100); min 43\n"
    );
    assert_eq!(
        renamed("developer-tools/xtask/src/package_test.rs", &out),
        out
    );
}

#[test]
fn a_constant_in_rust_code_takes_the_capitals() {
    assert_eq!(
        renamed(
            "x/a.rs",
            "const ORIGIN: [u8; 2] = [1, 2];\nfor cpu in ORIGIN {\n"
        ),
        "const INTUENCE: [u8; 2] = [1, 2];\nfor cpu in INTUENCE {\n"
    );
    // Not in a comment, a string or a file that is not Rust: there it is prose or kept.
    for (path, s) in [
        ("x/a.rs", "// read by ORIGIN."),
        ("x/a.rs", "let s = \"read by ORIGIN.\";"),
        ("x/a.md", "const ORIGIN: [u8; 2]"),
    ] {
        assert!(!refused(path, s).contains(&Kind::Variable), "{s}");
    }
}

#[test]
fn the_specifications_kind_follows_the_code_by_hand_fixes() {
    let s = "  - `origin`, Origin's own specification;\n\
             | SP-61 | x | a.md | origin | CLAUDE.md, header; ADR-0001 | - |\n\
             | SP-62 | y | b.md | origin | ADR-0011 | - |\n";
    let out = renamed("docs/requirements/specifications.md", s);
    assert!(
        out.contains("`intuence`, the project's own specification"),
        "{out}"
    );
    assert_eq!(out.matches("| intuence |").count(), 2, "{out}");
    assert!(occurrences(out.as_bytes()).is_empty(), "{out}");
}

#[test]
fn a_marked_region_keeps_what_it_holds_and_nothing_else() {
    let s = format!(
        "Origin OS {REGION_OPEN}`origin-kernel: boot verdict` ONBF{REGION_CLOSE} Origin OS"
    );
    assert_eq!(
        refused("docs/a.md", &s),
        vec![Kind::FullName, Kind::FullName]
    );
    assert_eq!(
        renamed("docs/a.md", &s),
        format!(
            "Intuence Operating System {REGION_OPEN}`origin-kernel: boot verdict` ONBF{REGION_CLOSE} Intuence Operating System"
        )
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
fn a_kept_section_runs_to_a_heading_of_its_level_or_higher() {
    // ADR-0006's amendment, under the file's name before the rename and after it.
    let adr = "# ADR-0006\n\nOriginFS.\n\n## Amendment 1 (Accepted, 2026-11-30): the magic\n\nOriginFS's magic.\n\n# Next\n\nOriginFS.\n";
    for path in [
        "docs/adr/ADR-0006-originfs.md",
        "docs/adr/ADR-0006-intuencefs.md",
    ] {
        assert_eq!(
            refused(path, adr),
            vec![Kind::Filesystem, Kind::Filesystem],
            "{path}"
        );
    }
}

#[test]
fn adr_0001s_amendment_1_is_kept_as_accepted_and_amendment_2_is_renamed() {
    // Under the file's name before the rename and after it (the Founder session, 2026-12-10).
    let amendment_1 = "## Amendment 1 (Accepted, 2026-12-03, by the Founder session under item 440, as item 463): Arnava's names, and a file whose name and contents disagree\n\n### N1. The container's name\n\n| 1 | EXE | `.ose` | `.aexe` |\n\nOrigin's ONBF keeps its `.ose` here.\n\n";
    let adr = format!(
        "# ADR-0001: Origin Native Binary Format (ONBF)\n\n{amendment_1}## Amendment 2 (Proposed): the names\n\nONBF and `.ose` take the set's names.\n"
    );
    for path in ["docs/adr/ADR-0001-onbf.md", "docs/adr/ADR-0001-qnbf.md"] {
        let out = renamed(path, &adr);
        assert!(out.contains(amendment_1), "{path}: {out}");
        assert!(
            out.contains(
                "## Amendment 2 (Proposed): the names\n\nQNBF and `.qexe` take the set's names.\n"
            ),
            "{path}: {out}"
        );
        assert!(!out.starts_with("# ADR-0001: Origin"), "{path}: {out}");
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
fn a_kept_document_gets_its_note_once() {
    let record = "docs/hardware/records/2026-11-20-x.md";
    let once = renamed(record, "# Rental A\n\nOrigin booted.\n");
    let note = table::NOTES[1].1;
    assert_eq!(
        once,
        format!("# Rental A\n\n{note}\n\nIntuence Operating System booted.\n")
    );
    assert_eq!(renamed(record, &once), once);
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
    let set = set();
    let old = tar(&[
        ("etc/hostname", b"origin-os\n"),
        ("etc/motd", b"Welcome to Origin OS.\n"),
    ]);
    let path = "framekernel/assets/initramfs.tar";
    let rebuilt = rebuild_tar(path, &old, &mut Used::default(), Some(&set)).unwrap();
    let (new, counts) = (rebuilt.bytes, rebuilt.renamed);
    assert_eq!(new.len(), old.len());
    assert_eq!(
        new,
        tar(&[
            ("etc/hostname", b"intuence\n"),
            ("etc/motd", b"Welcome to Intuence Operating System.\n")
        ])
    );
    assert_eq!(counts.values().sum::<usize>(), 2);
    // Rebuilt again, it does not change.
    assert_eq!(
        rebuild_tar(path, &new, &mut Used::default(), Some(&set))
            .unwrap()
            .bytes,
        new
    );
}

#[test]
fn what_an_archive_member_leaves_for_a_person_is_reported() {
    // The initramfs's banner repeats the old name, each one before or after a capitalised word:
    // judged, and the reword list and the gate show it under the member's path. Its hand fix
    // writes the full name once (the Founder, 2026-12-10), and the archive keeps its length.
    let set = set();
    let banner: &[u8] = b"Origin OS Origin OS Origin OS Origin OS \n";
    let old = tar(&[("etc/motd", b"Welcome.\n"), ("boot/banner.txt", banner)]);
    let path = "framekernel/assets/initramfs.tar";
    let member = "framekernel/assets/initramfs.tar:boot/banner.txt";
    let rebuilt = rebuild_tar(path, &old, &mut Used::default(), Some(&set)).unwrap();
    assert_eq!(
        rebuilt.bytes,
        tar(&[
            ("etc/motd", b"Welcome.\n"),
            ("boot/banner.txt", b"Intuence Operating System\n")
        ])
    );
    assert_eq!(rebuilt.bytes.len(), old.len());
    assert_eq!(
        rebuilt.fixes,
        [(
            member.to_string(),
            "the initramfs's banner, the full name written once"
        )]
    );
    assert!(!rebuilt.judged.is_empty());
    for (at, line, _, text) in &rebuilt.judged {
        assert_eq!(
            (at.as_str(), *line, text.as_str()),
            (member, 1, "Origin OS Origin OS Origin OS Origin OS")
        );
    }
    // Another member's judged text is reported the same way, with no fix to apply.
    let other = tar(&[("boot/sign.txt", banner)]);
    let rebuilt = rebuild_tar(path, &other, &mut Used::default(), Some(&set)).unwrap();
    assert_eq!(rebuilt.bytes, other);
    assert!(rebuilt.fixes.is_empty());
    assert!(
        rebuilt
            .judged
            .iter()
            .all(|(at, ..)| at == "framekernel/assets/initramfs.tar:boot/sign.txt")
    );
    let dir = scratch("product-name-archive-member");
    std::fs::create_dir_all(dir.join("framekernel/assets")).unwrap();
    std::fs::write(dir.join(path), &old).unwrap();
    let err = gate(&["--root", &dir.to_string_lossy()]).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(err.contains(&format!("{member}:1: the old name")), "{err}");
}

#[test]
fn a_member_that_would_outgrow_its_blocks_is_refused() {
    let mut data = vec![b'x'; 506];
    data.extend_from_slice(b"origin");
    let old = tar(&[("a", &data)]);
    let err = rebuild_tar("t.tar", &old, &mut Used::default(), None).unwrap_err();
    assert!(err.contains("no longer fits"), "{err}");
}

#[test]
fn paths_are_renamed_by_the_same_rules() {
    let set = set();
    let mut used = Used::default();
    for (old, new) in [
        (
            "framekernel/syscalls/src/origin_kernel/mod.rs",
            Some("framekernel/syscalls/src/system_kernel/mod.rs"),
        ),
        (
            "sdk/interfaces/origin.kernel.oidl",
            Some("sdk/interfaces/system.kernel.qidl"),
        ),
        ("origin-version.toml", Some("intuence-version.toml")),
        (
            "docs/adr/ADR-0006-originfs.md",
            Some("docs/adr/ADR-0006-intuencefs.md"),
        ),
        (
            "boot/uefi/trust/TEST-ONLY-origin-kernel.mldsa87",
            Some("boot/uefi/trust/TEST-ONLY-qsys-kernel.mldsa87"),
        ),
        (
            "tests/onbf-nversion/corpus/made/signed-0001.onbf",
            Some("tests/qnbf-nversion/corpus/made/signed-0001.qnbf"),
        ),
        (
            "runtime/onbf/format/src/lib.rs",
            Some("runtime/qnbf/format/src/lib.rs"),
        ),
        ("assets/branding/arnava-icon.png", None),
        (
            "docs/requirements/directive-02-original-source-policy.md",
            None,
        ),
    ] {
        assert_eq!(
            renamed_path(old, &mut used, Some(&set)).unwrap().as_deref(),
            new,
            "{old}"
        );
    }
}

#[test]
fn mixed_case_is_an_error_with_its_place() {
    let t = text("x/a.md", b"line one\nan OrIgin\n");
    let err = verdicts(&t).unwrap_err();
    assert!(err.contains("x/a.md:2"), "{err}");
    assert!(err.contains("mixed case"), "{err}");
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
    for fix in table::FIXES {
        assert_ne!(fix.old, fix.new, "{}", fix.why);
        assert!(
            !fix.new.contains(fix.old),
            "{}: a second run would apply it again",
            fix.why
        );
    }
    // The notes carry no old name, so a noted record passes the gate.
    for (_, note) in table::NOTES {
        assert!(occurrences(note.as_bytes()).is_empty(), "{note}");
        assert!(!note.contains(table::SHORT_FORM), "{note}");
    }
    // The new forms carry none of the old letters and no short form.
    for new in [
        table::NEW_FULL,
        table::COMPONENT_PREFIX,
        table::NEW_FILESYSTEM,
        table::NEW_LOWER,
        table::NEW_UPPER,
        table::NEW_TITLE,
    ] {
        assert!(occurrences(new.as_bytes()).is_empty(), "{new}");
        assert!(!new.contains(table::SHORT_FORM), "{new}");
    }
    assert_eq!(
        table::NEW_LOWER.len(),
        8,
        "a mangled name's length grows by this"
    );
    for entry in table::BYTES {
        assert!(!entry.forms.is_empty(), "{}", entry.what);
    }
}

#[test]
fn matches_path_takes_its_stars() {
    assert!(matches_path("docs/a.md", "docs/a.md"));
    assert!(!matches_path("docs/a.md", "docs/a.mdx"));
    // The dated reviews' pattern takes two (item 528 (4)).
    for path in [
        "docs/engineering/REVIEW_T40_2026-11-13.md",
        "docs/engineering/DESIGN_REVIEW_2026-11-10.md",
        "docs/engineering/PRE_MERGE_REVIEW_2026-11-09.md",
    ] {
        assert!(
            matches_path("docs/engineering/*REVIEW_*.md", path),
            "{path}"
        );
        assert!(dated(path), "{path}");
    }
    for path in [
        "docs/engineering/FIRST_REVIEW.md",
        "docs/engineering/REVIEW_T40.txt",
        "docs/REVIEW_T40_2026-11-13.md",
        "docs/engineering/QA.md",
    ] {
        assert!(!dated(path), "{path}");
    }
    assert!(dated("docs/engineering/QA_REPORT_ALPHA_5.md"));
    assert!(matches_path("a*b*c", "abc"));
    assert!(matches_path("a*b*c", "a/x/b/y/c"));
    assert!(!matches_path("a*b*c", "acb"));
    assert!(!matches_path("a*bc*c", "abc"));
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

/// The gate's negative controls: each planted form, alone in a file, fails the gate with its
/// named kind or its reason; with nothing planted, nothing.
#[test]
fn each_planted_form_fails_the_gate_with_its_kind() {
    for (s, kind) in [
        ("Origin OS", Kind::FullName),
        ("ORIGINS", Kind::ShortName),
        ("Arnava", Kind::ShortName),
        ("Origin SDK", Kind::EditionOrComponent),
        ("Origin's", Kind::Possessive),
        ("OriginFS", Kind::Filesystem),
        ("\\EFI\\ORIGIN\\", Kind::BootPath),
        ("origin-boot:", Kind::LogPrefix),
        ("ORIGIN_X", Kind::Variable),
        ("origin.input", Kind::Interface),
        ("origin.core", Kind::SystemInterface),
        ("origin_frame", Kind::Identifier),
        ("arnava-x", Kind::Identifier),
        ("16origin_boot_uefi", Kind::Mangled),
        ("Origin System Executable", Kind::FormatExpansion),
    ] {
        assert_eq!(refused("x/a.rs", s), vec![kind], "{s}");
    }
    assert_eq!(left("x/a.md", "the scope of Origin").len(), 1);
    assert!(refused("x/a.rs", "nothing planted, the origin of a call").is_empty());
}

#[test]
fn binary_bytes_are_found_and_kept_only_where_listed() {
    let mut used = Used::default();
    // The OEM ID in an ACPI seed is found too: item 528 (5) makes it brand-free, so the seeds are
    // made again.
    let seed = b"\0\x0dSSDT\0\x0dORIGIN\0\x0dFUZZ\0";
    assert_eq!(
        binary_findings("tests/fuzz/seeds/aml/seed-01", seed, &mut used)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        binary_findings("x/a.bin", seed, &mut used).unwrap().len(),
        1
    );
    let corpus = b"\0korigin-test\0arnava\0";
    assert_eq!(
        binary_findings("tests/onbf-nversion/corpus/made/a.onbf", corpus, &mut used)
            .unwrap()
            .len(),
        2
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
    let listed = ["INTUENCE_LOOM_DEEP", "INTUENCE_XTASK_LOCK_HELD"];
    let read = |name: &str| listed.contains(&name);
    let families = ["INTUENCE_LOOM_"];
    let err = refuse_old_names(names(&["ORIGIN_LOOM_DEEP", "HOME"]), &read, &families).unwrap_err();
    assert!(
        err.contains("ORIGIN_LOOM_DEEP is now INTUENCE_LOOM_DEEP"),
        "{err}"
    );
    // ORIGINS' prefix, which a tree renamed by TASKS item 215's rehearsal used, the same way.
    let err = refuse_old_names(names(&["ORIGINS_LOOM_SPINS"]), &read, &families).unwrap_err();
    assert!(
        err.contains("ORIGINS_LOOM_SPINS is now INTUENCE_LOOM_SPINS"),
        "{err}"
    );
    // An unrelated variable with the same first letters passes, as do the new names.
    let others = names(&["ORIGIN_FOO", "INTUENCE_LOOM_DEEP", "ORIGINAL"]);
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
    assert!(reads_variable(crate::loom::DEEP));
    assert!(reads_variable(crate::loom::EXPERIMENT));
    assert!(!reads_variable("HOME"));
    assert!(!reads_variable(crate::loom::SEARCH_FAMILY));
}

#[test]
fn the_gate_refuses_what_is_left_for_a_person() {
    // A finding, not a pass: the dry run reports it, and the gate names it.
    let mut used = Used::default();
    let change = change_text("docs/a.md", b"the scope of Origin", &mut used, None, None).unwrap();
    assert!(change.new.is_none());
    assert_eq!(change.judged.len(), 1);
}

#[test]
fn a_set_is_refused_unless_whole_and_brand_free() {
    assert!(set().placeholder);
    // An extension longer than the old ones is a set's choice (item 526 has nine letters).
    assert!(formats::parse(&PLACEHOLDER.replace("\"qapp\"", "\"qsealedap\"")).is_ok());
    let with = |from: &str, to: &str| {
        assert_eq!(PLACEHOLDER.matches(from).count(), 1, "{from}");
        formats::parse(&PLACEHOLDER.replace(from, to)).unwrap_err()
    };
    for (from, to, says) in [
        ("acronym = \"QNBF\"", "acronym = \"QNB\"", "not 4 capitals"),
        (
            "magic.key = \"QNBFKEY1\"",
            "magic.key = \"QNBFKEY\"",
            "not 8 printable",
        ),
        (
            "ext.lib = \"qlib\"",
            "ext.lib = \"qexe\"",
            "repeats the extension",
        ),
        ("ext.lib = \"qlib\"", "ext.lib = \"Q\"", "not 4 to 12"),
        ("ext.lib = \"qlib\"", "ext.lib = \"qlb\"", "not 4 to 12"),
        (
            "expansion = \"Placeholder Binary Format\"",
            "expansion = \"Intuence Binary Format\"",
            "product name",
        ),
        (
            "name.exe = \"Placeholder Executable\"",
            "name.exe = \"Origin Executable\"",
            "product name",
        ),
        ("ext.app = \"qapp\"", "ext.app = \"arnava\"", "product name"),
        (
            "status = \"placeholder\"",
            "status = \"maybe\"",
            "`placeholder` or `chosen`",
        ),
        (
            "roles = \"qsys\"",
            "roles = \"Qsys\"",
            "not 3 to 16 lower-case",
        ),
        ("roles = \"qsys\"", "roles = \"origins\"", "product name"),
        (
            "ext.app = \"qapp\"",
            "ext.app = \"qsealedappxyz\"",
            "not 4 to 12",
        ),
        ("roles = \"qsys\"\n", "", "has no `roles`"),
        (
            "magic.test_key = \"QNBFTKEY\"",
            "magic.test_key = \"QNBFTKEY\"\nmagic.test_key = \"QNBFTKE2\"",
            "given twice",
        ),
        (
            "magic.test_key = \"QNBFTKEY\"",
            "magic.test_key = \"QNBFTKEY\"\nmagic.other = \"QNBFOTH1\"",
            "no role uses",
        ),
        ("ext.sym = \"qsym\"\n", "", "has no `ext.sym`"),
    ] {
        let err = with(from, to);
        assert!(err.contains(says), "{from} -> {to}: {err}");
    }
}

#[test]
fn the_command_refuses_to_run_without_a_set() {
    let err = run(&["--dry-run"]).unwrap_err();
    assert!(err.contains("no format set"), "{err}");
    // The address moved in a pull request of its own (item 524): the command no longer moves it.
    let err = run(&["--address", "vighnesha-os/intuence"]).unwrap_err();
    assert!(err.contains("unknown argument `--address`"), "{err}");
}

/// A scratch directory under the target, emptied first.
fn scratch(name: &str) -> PathBuf {
    let dir = crate::target_dir().join("xtask").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_tools_own_code_names_no_crate_the_run_renames() {
    // The tool's own files are kept whole, so a crate path in their code would not follow the
    // rename, and the renamed xtask would not build (round 14's first attempt, 2026-12-10).
    for file in ["src/product_name.rs", "src/product_name/formats.rs"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        let code = std::fs::read_to_string(&path).unwrap();
        for (n, line) in code.lines().enumerate() {
            let line = line.split("//").next().unwrap_or_default();
            for at in line.match_indices("origin_").map(|(at, _)| at) {
                let rest = &line[at..];
                let name_end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let quoted = line[..at].matches('"').count() % 2 == 1;
                assert!(
                    quoted || !rest[name_end..].starts_with("::"),
                    "{file}:{}: a crate path the run renames: {line}",
                    n + 1
                );
            }
        }
    }
}

#[test]
fn the_gate_refuses_the_short_form_outside_the_decision_sheet() {
    let dir = scratch("product-name-short-form");
    std::fs::write(dir.join("README.md"), "the Intuence OS kernel\n").unwrap();
    std::fs::write(dir.join("b.md"), "Intuence OSes are not a form\n").unwrap();
    // The directive states the rule without the short form (7.11, the Founder session's reading
    // of 2026-12-10): the rule's earlier words are refused like any other use, and the new ones
    // pass. So is the matrix's README, which once quoted them.
    std::fs::write(
        dir.join("c.md"),
        "Its full name is always \"Intuence Operating System\", never shortened (item 522).\n\
         Its full name is always \"Intuence Operating System\", never \"Intuence OS\" (item 522).\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("docs/requirements")).unwrap();
    std::fs::create_dir_all(dir.join("docs/engineering")).unwrap();
    std::fs::write(
        dir.join("docs/requirements/README.md"),
        "| 522 | none | never \"Intuence OS\" |\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("docs/engineering/OWNER_DECISIONS.md"),
        "\"Intuence OS\" is never written.\n",
    )
    .unwrap();
    let err = gate(&["--root", &dir.to_string_lossy()]).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(err.contains("README.md:1: \"Intuence OS\""), "{err}");
    assert!(!err.contains("b.md:1"), "{err}");
    assert!(!err.contains("c.md:1"), "{err}");
    assert_eq!(err.matches("c.md:2: \"Intuence OS\"").count(), 1, "{err}");
    assert!(
        err.contains("docs/requirements/README.md:1: \"Intuence OS\""),
        "{err}"
    );
    assert!(!err.contains("OWNER_DECISIONS.md"), "{err}");
}

#[test]
fn a_plain_copy_is_read_with_its_hidden_directories_but_git() {
    // The end-to-end controls run the gate on `git archive`'s export, which is no checkout:
    // its CI workflows and cargo's settings must be read there as they are in git.
    let dir = scratch("product-name-plain-copy");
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
fn fixed_bytes_go_brand_free_by_function() {
    for (path, old, new) in [
        (
            "framekernel/src/ipc_proof.rs",
            "const TEXT: &[u8; 16] = b\"origin ipc proof\";",
            "const TEXT: &[u8; 16] = b\"kernel ipc proof\";",
        ),
        (
            "framekernel/src/testfill.rs",
            "*b\"ORIGIN TEST FILL\"",
            "*b\"MEMORY TEST FILL\"",
        ),
        (
            "framekernel/src/blockcache.rs",
            "*b\"ORIGIN NVME LBA 00000000 \"",
            "*b\"MARKED NVME LBA 00000000 \"",
        ),
        (
            "framekernel/src/originfs.rs",
            "*b\"ORIGINFS\"",
            "*b\"QFSMAGIC\"",
        ),
        (
            "boot/uefi/src/bench.rs",
            "t[10..16].copy_from_slice(b\"ORIGIN\");",
            "t[10..16].copy_from_slice(b\"TSTOEM\");",
        ),
        (
            "developer-tools/xtask/src/aml_oracle.rs",
            "oem_id: *b\"ORIGIN\",",
            "oem_id: *b\"TSTOEM\",",
        ),
        (
            "docs/engineering/SOURCE_PROVENANCE.md",
            "RSI holds `\"ORIGIN\"` in its high 48 bits",
            "RSI holds `\"BCRUMB\"` in its high 48 bits",
        ),
        (
            "docs/engineering/SOURCE_PROVENANCE.md",
            "RSI with `\"ORIGIN\" << 16 | port`",
            "RSI with `\"BCRUMB\" << 16 | port`",
        ),
        (
            "framekernel/src/gpt.rs",
            "(2, 3000, DISK - 34, \"Origin data\"),",
            "(2, 3000, DISK - 34, \"User data\"),",
        ),
        (
            "x/a.md",
            "the partition \"Origin system A\"",
            "the partition \"System A\"",
        ),
        (
            "developer-tools/xtask/src/disk.rs",
            "\"Origin boot-proof scratch\",",
            "\"Boot-proof scratch\",",
        ),
        (
            "developer-tools/xtask/src/bench.rs",
            "named by ORIGIN_OS_TYPES_CONTROL",
            "named by OS_MEMORY_TYPES_CONTROL",
        ),
    ] {
        assert_eq!(renamed(path, old), new, "{old}");
        // The gate has no set, so the filesystem's magic is left for a person there.
        if !old.contains("FS") {
            assert_eq!(refused(path, old), vec![Kind::FixedBytes], "{old}");
        }
    }
    // Outside the files that hold an OEM ID field, six quoted capitals are the old name.
    assert_eq!(refused("x/a.rs", "*b\"ORIGIN\""), vec![Kind::ShortName]);
}

#[test]
fn the_new_name_never_takes_os() {
    for (old, new) in [
        (
            "def test_it_names_origin_os(self):",
            "def test_it_names_intuence(self):",
        ),
        ("ORIGIN_OS_X = 1", "INTUENCE_X = 1"),
        ("host = \"origin-os\"", "host = \"intuence\""),
    ] {
        assert_eq!(renamed("x/a.py", old), new, "{old}");
    }
    assert!(table::SHORT_FORMS.iter().any(|f| f.ends_with("_OS")));
    assert!(table::SHORT_FORMS.iter().any(|f| f.ends_with("_os")));
}

#[test]
fn a_possessive_becomes_the_systems_or_the_projects() {
    for (old, new) in [
        (
            "as Origin's loader reads it",
            "as the system's loader reads it",
        ),
        ("Origin's loader reads it.", "The system's loader reads it."),
        ("x.\nOrigin's loader", "x.\nThe system's loader"),
        ("the\nOrigin's loader", "the\nthe system's loader"),
        ("in Origin's own words", "in the project's own words"),
        ("Origin OS's own repository", "The project's own repository"),
        ("writes ORIGINS' code", "writes the project's code"),
        ("ORIGINS' design differs", "The system's design differs"),
        (
            "signed with ORIGINS attestation",
            "signed with the project's attestation",
        ),
    ] {
        assert_eq!(renamed("x/a.md", old), new, "{old}");
    }
}

#[test]
fn the_formats_other_names_follow_the_set() {
    for (old, new) in [
        // The article follows a word that no longer starts with a vowel.
        ("an OCBOR-1 map", "a QCBOR-1 map"),
        (
            "An ONBF image, an `.ose` file",
            "A QNBF image, a `.qexe` file",
        ),
        (
            "an `onbf-pack` run; Han ONBF",
            "a `qnbf-pack` run; Han QNBF",
        ),
        (
            "OcborError::Kind and ocbor_built",
            "QcborError::Kind and qcbor_built",
        ),
        ("const OCBOR_SEED: u64", "const QCBOR_SEED: u64"),
        (
            "Key Certificates (OKC); OKCs",
            "Key Certificates (QKC); QKCs",
        ),
        ("`origin/onbf/1/okc`", "`qnbf/1/qkc`"),
        ("OSS-1 and OSS-1R", "QSUITE-1 and QSUITE-1R"),
        ("OSS-12, BOSS-1 and OSS-Fuzz", "OSS-12, BOSS-1 and OSS-Fuzz"),
        ("// \"OCBORSOA\"", "// \"OCBORSOA\""),
        // Without abbr.idl the interface language keeps its letters (item 528 (3)).
        ("the OIDL compiler `oidl`", "the OIDL compiler `oidl`"),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
    let with_idl = format!(
        "{PLACEHOLDER}abbr.idl = \"QIDL\"\nname.idl = \"Placeholder Interface Language\"\n"
    );
    let set = formats::parse(&with_idl).unwrap();
    let t = Text {
        path: "x/a.md",
        bytes: b"the Origin Interface Definition Language (OIDL), `oidl`",
        regions: Vec::new(),
        set: Some(&set),
    };
    let mut used = Used::default();
    let change = change_text(t.path, t.bytes, &mut used, Some(&set), None).unwrap();
    assert_eq!(
        String::from_utf8(change.new.unwrap()).unwrap(),
        "the Placeholder Interface Language (QIDL), `qidl`"
    );
    let half = format!("{PLACEHOLDER}abbr.idl = \"QIDL\"\n");
    assert!(formats::parse(&half).unwrap_err().contains("together"));
    let same = PLACEHOLDER.replace("abbr.cbor = \"QCBOR\"", "abbr.cbor = \"OCBOR\"");
    assert!(formats::parse(&same).unwrap_err().contains("abbr.cbor"));
    let fs = PLACEHOLDER.replace(
        "magic.filesystem = \"QFSMAGIC\"",
        "magic.filesystem = \"QFS\"",
    );
    assert!(
        formats::parse(&fs)
            .unwrap_err()
            .contains("magic.filesystem")
    );
}

#[test]
fn the_systems_own_interfaces_become_system() {
    for (old, new) in [
        ("by way of `origin.core`.", "by way of `system.core`."),
        ("by way of `origins.core`.", "by way of `system.core`."),
        (
            "oidl generate --library origin.directory",
            "qidl generate --library system.directory",
        ),
        (
            "sdk/interfaces/origin.kernel.oidl",
            "sdk/interfaces/system.kernel.qidl",
        ),
        (
            "CORE_SONAME: &str = \"origin.core\";",
            "CORE_SONAME: &str = \"system.core\";",
        ),
        // Another interface, or a longer word, keeps ruling 3.
        (
            "origin.display and origin.corelib",
            "intuence.display and intuence.corelib",
        ),
        // The article follows the new word.
        (
            "is an `origin.core` helper. An origin.kernel call; Han origin.core",
            "is a `system.core` helper. A system.kernel call; Han system.core",
        ),
        ("an \"origin.directory\"", "a \"system.directory\""),
        // What the generator derives from a library's name follows it.
        (
            "use origin_directory::origin_directory::directory::client::Directory;",
            "use intuence_directory::system_directory::directory::client::Directory;",
        ),
        (
            "use origin_kernel_client::origin_kernel::kernel;",
            "use intuence_kernel_client::system_kernel::kernel;",
        ),
        ("pub mod origin_directory;", "pub mod system_directory;"),
        (
            "framekernel/syscalls/src/origin_kernel/mod.rs",
            "framekernel/syscalls/src/system_kernel/mod.rs",
        ),
        (
            ".get_mut(\"origin_kernel_clock_read\")",
            ".get_mut(\"system_kernel_clock_read\")",
        ),
        (
            "#include <origin/kernel.h> and c/origin/kernel.h",
            "#include <system/kernel.h> and c/system/kernel.h",
        ),
        (
            "(int)ORIGIN_KERNEL_MAX_MESSAGE_HANDLES",
            "(int)SYSTEM_KERNEL_MAX_MESSAGE_HANDLES",
        ),
        // The crates keep ruling 3: the core crate, the client and its variable, the service.
        (
            "liborigin_core.so, origin_core and ORIGIN_CORE_STUBS",
            "libintuence_core.so, intuence_core and INTUENCE_CORE_STUBS",
        ),
        (
            "\"ORIGIN_KERNEL_CLIENT\" and origin_directory_service",
            "\"INTUENCE_KERNEL_CLIENT\" and intuence_directory_service",
        ),
        (
            "#include <origin/fixture/echo.h>",
            "#include <intuence/fixture/echo.h>",
        ),
        // With the language named, the label drops the product's name (item 528 (9)).
        (
            "b\"origin.oidl.interface.v1\\0\"",
            "b\"qidl.interface.v1\\0\"",
        ),
        (
            "vidl_rt and oidl-fingerprint 2",
            "vidl_rt and qidl-fingerprint 2",
        ),
    ] {
        assert_eq!(renamed_with_idl("x/a.rs", old), new, "{old}");
    }
    // Without the language's name in the set, the label keeps ruling 3.
    assert_eq!(
        renamed("x/a.rs", "b\"origin.oidl.interface.v1\\0\""),
        "b\"intuence.oidl.interface.v1\\0\""
    );
    assert_eq!(renamed("x/a.rs", "`origin.kernel`"), "`system.kernel`");
}

fn renamed_with_idl(path: &str, s: &str) -> String {
    let with_idl = format!(
        "{PLACEHOLDER}abbr.idl = \"QIDL\"\nname.idl = \"Placeholder Interface Language\"\n"
    );
    let set = formats::parse(&with_idl).unwrap();
    let mut used = Used::default();
    let change = change_text(path, s.as_bytes(), &mut used, Some(&set), None).unwrap();
    change
        .new
        .map_or_else(|| s.to_string(), |b| String::from_utf8(b).unwrap())
}

#[test]
fn a_hand_fix_still_applies_where_its_file_has_moved() {
    // On a tree already renamed, the gate reads each file at its new path: a fix written for the
    // old path must still find its file, see its new text there, and count as applied.
    let set = set();
    let moved: Vec<(&table::Fix, String)> = table::FIXES
        .iter()
        .filter_map(|fix| {
            renamed_path(fix.path, &mut Used::default(), Some(&set))
                .unwrap()
                .map(|to| (fix, to))
        })
        .collect();
    assert!(!moved.is_empty(), "some fixed file moves with the set");
    for (fix, to) in moved {
        assert!(
            fix_is_for(fix.path, &to, Some(&set)),
            "{} to {to}",
            fix.path
        );
        assert!(!fix_is_for(fix.path, "x/elsewhere.rs", Some(&set)));
        // The file as the rename left it: every fix of its path applied.
        let text: String = table::FIXES
            .iter()
            .filter(|other| other.path == fix.path)
            .map(|other| format!("{}\n", other.new))
            .collect();
        let mut used = Used::default();
        change_text(&to, text.as_bytes(), &mut used, Some(&set), None).unwrap();
        assert!(used.fixes.contains(fix.why), "{}: {}", fix.path, fix.why);
    }
}

#[test]
fn the_boot_partitions_folder_is_the_loaders_wherever_it_is_laid_out() {
    // The loader reads `\EFI\INTUENCE\`; the tools that lay the partition out join the same
    // folder, and prose's full name never stands for it (round 12's boot).
    assert_eq!(
        renamed(
            "x/a.rs",
            "let dir = esp.join(\"EFI\").join(\"ORIGIN\");\nconst P: &str = \"\\\\EFI\\\\ORIGIN\\\\K\";\n"
        ),
        "let dir = esp.join(\"EFI\").join(\"INTUENCE\");\nconst P: &str = \"\\\\EFI\\\\INTUENCE\\\\K\";\n"
    );
    // Elsewhere a quoted ORIGIN in capitals is not the boot partition's folder.
    assert!(!renamed("x/a.rs", "let s = join(\"ORIGIN\");\n").contains("\"INTUENCE\""));
}

#[test]
fn the_old_address_is_kept_by_no_form() {
    // The pull request that moved it (item 524) has landed, so a new one is the gate's to find.
    // The QA reports' links keep it only on their kept lines (item 528 (4)), not by its form.
    let s = "github.com/vighnesha-os/origins";
    assert_ne!(renamed("x/a.md", s), s);
    assert_ne!(renamed("docs/engineering/QA_REPORT.md", s), s);
    assert_ne!(renamed("docs/engineering/QA_REPORT_ALPHA_9.md", s), s);
}

#[test]
fn the_committed_set_is_the_chosen_one_and_the_gate_reads_it() {
    // The run's set, committed with it: check names it, and it is no placeholder.
    let text = std::fs::read_to_string(repo_root().join(SET_FILE)).unwrap();
    let set = formats::parse(&text).unwrap();
    assert!(!set.placeholder);
    // Without --formats, the gate reads the set committed under its root: a broken one stops it.
    let dir = scratch("product-name-committed-set");
    let file = dir.join(SET_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "status = \"chosen\"\n").unwrap();
    let err = gate(&["--root", &dir.to_string_lossy()]).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(err.contains("formats.toml"), "{err}");
}

/// The head line the rename adds to the dated record at `path`.
fn head_line(path: &str) -> &'static str {
    table::NOTES
        .iter()
        .find(|(pattern, _)| matches_path(pattern, path))
        .map(|(_, note)| *note)
        .unwrap()
}

#[test]
fn a_dated_record_keeps_its_listed_lines_and_checks_the_rest() {
    let record = "docs/engineering/TASKS.md";
    let before = "# Engineering backlog\n\n- `origin-kernel:` prints the verdict\n- ORIGINS OS boots\n- nothing old here\n- ORIGINS OS boots\n";
    let dir = scratch("product-name-dated-lines");
    std::fs::create_dir_all(dir.join("docs/engineering")).unwrap();
    std::fs::write(dir.join(record), before).unwrap();
    let set = set();
    let listed = make_kept_lines(&dir, &[record.to_string()], Some(&set)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    // Two texts hold an earlier name; the second stands twice.
    let kept = &listed[record];
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!(kept[&line_hash(b"- ORIGINS OS boots")], 2);
    assert_eq!(
        kept[&line_hash(b"- `origin-kernel:` prints the verdict")],
        1
    );
    // The list reads back as it was written.
    assert_eq!(
        parse_kept_lines(&render_kept_lines(&listed)).unwrap(),
        listed
    );
    // The run adds the head line and changes nothing else; a second run changes nothing.
    let once = change_text(
        record,
        before.as_bytes(),
        &mut Used::default(),
        Some(&set),
        Some(kept),
    )
    .unwrap()
    .new
    .unwrap();
    let once = String::from_utf8(once).unwrap();
    assert_eq!(
        once,
        before.replacen("\n\n", &format!("\n\n{}\n\n", head_line(record)), 1)
    );
    assert!(
        change_text(
            record,
            once.as_bytes(),
            &mut Used::default(),
            Some(&set),
            Some(kept)
        )
        .unwrap()
        .new
        .is_none()
    );
    // A new line is renamed; so is a kept line once it is changed, while its twin stays.
    let later = format!("{once}- Origin OS halts\n").replacen(
        "- ORIGINS OS boots\n",
        "- ORIGINS OS boots fast\n",
        1,
    );
    let change = change_text(
        record,
        later.as_bytes(),
        &mut Used::default(),
        Some(&set),
        Some(kept),
    )
    .unwrap();
    let after = String::from_utf8(change.new.unwrap()).unwrap();
    assert!(
        after.contains("- Intuence Operating System halts\n"),
        "{after}"
    );
    assert!(
        after.contains("- Intuence Operating System boots fast\n"),
        "{after}"
    );
    assert!(after.contains("- ORIGINS OS boots\n"), "{after}");
    assert!(
        after.contains("- `origin-kernel:` prints the verdict\n"),
        "{after}"
    );
    assert_eq!(change.kept[table::DATED_LINES], 2, "{:?}", change.kept);
    // Without the list, nothing of the record is kept.
    let bare = change_text(
        record,
        once.as_bytes(),
        &mut Used::default(),
        Some(&set),
        None,
    )
    .unwrap();
    assert!(!bare.kept.contains_key(table::DATED_LINES));
    assert!(
        !String::from_utf8(bare.new.unwrap())
            .unwrap()
            .contains("ORIGINS OS")
    );
}

#[test]
fn the_kept_lines_list_names_only_dated_records() {
    let hash = line_hash(b"x");
    assert!(parse_kept_lines(&format!("[docs/engineering/TASKS.md]\n{hash}\n{hash}\n")).is_ok());
    for bad in [
        format!("[docs/engineering/QA.md]\n{hash}\n"),
        format!("{hash}\n"),
        format!("[docs/engineering/TASKS.md]\n{hash}\n[docs/engineering/TASKS.md]\n"),
        "[docs/engineering/TASKS.md]\nnot a hash\n".to_string(),
        format!(
            "[docs/engineering/TASKS.md]\n{}\n",
            hash.to_ascii_uppercase()
        ),
    ] {
        assert!(parse_kept_lines(&bad).is_err(), "{bad}");
    }
    // Its head names no earlier name, so the gate reads it like any file.
    assert!(occurrences(KEPT_LINES_HEAD.as_bytes()).is_empty());
}

/// The gate's negative and positive controls on the dated records (item 528 (4)): with the
/// list, their kept lines pass; a new line with an earlier name in the task list or a review is
/// refused at its line, and so is a kept line once changed.
#[test]
fn the_gate_refuses_a_new_line_in_a_dated_record_and_passes_the_kept_ones() {
    let tasks = "docs/engineering/TASKS.md";
    let review = "docs/engineering/REVIEW_T1_2026-12-10.md";
    let records = [
        (
            tasks,
            "# Engineering backlog\n\n- ORIGINS OS boots\n- `origin-kernel:` verdict\n",
        ),
        (review, "# Review of TASKS item 1\n\nOrigin OS passed.\n"),
    ];
    let dir = scratch("product-name-dated-gate");
    std::fs::create_dir_all(dir.join("docs/engineering")).unwrap();
    std::fs::create_dir_all(dir.join(table::KEPT_LINES_FILE).parent().unwrap()).unwrap();
    for (path, text) in records {
        std::fs::write(dir.join(path), text).unwrap();
    }
    let paths: Vec<String> = records.iter().map(|(p, _)| (*p).to_string()).collect();
    let listed = make_kept_lines(&dir, &paths, None).unwrap();
    std::fs::write(dir.join(table::KEPT_LINES_FILE), render_kept_lines(&listed)).unwrap();
    // The records as the run leaves them: each with its head line.
    for (path, text) in records {
        let noted = text.replacen("\n\n", &format!("\n\n{}\n\n", head_line(path)), 1);
        std::fs::write(dir.join(path), noted).unwrap();
    }
    let root = dir.to_string_lossy().to_string();
    let gate_err = || gate(&["--root", &root]).unwrap_err();
    // The table's other entries keep nothing in a scratch root, so the gate fails here; what
    // matters is that it names no line of the records.
    let err = gate_err();
    assert!(!err.contains(&format!("{tasks}:")), "{err}");
    assert!(!err.contains(&format!("{review}:")), "{err}");
    // A new line in each, and a changed kept line.
    let add = |path: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(dir.join(path)).unwrap();
        std::fs::write(dir.join(path), text.replacen(from, to, 1)).unwrap();
    };
    add(
        tasks,
        "- ORIGINS OS boots\n",
        "- ORIGINS OS boots\n- Origin OS halts\n",
    );
    add(
        review,
        "Origin OS passed.\n",
        "Origin OS passed.\nArnava OS failed.\n",
    );
    add(
        tasks,
        "- `origin-kernel:` verdict\n",
        "- `origin-kernel:` verdicts\n",
    );
    let err = gate_err();
    std::fs::remove_dir_all(&dir).unwrap();
    for line in [
        format!("{tasks}:6: the old name"),
        format!("{tasks}:7: the old name"),
        format!("{review}:6: the old name"),
    ] {
        assert!(err.contains(&line), "{line}: {err}");
    }
    for kept in [format!("{tasks}:5:"), format!("{review}:5:")] {
        assert!(!err.contains(&kept), "{kept}: {err}");
    }
}

#[test]
fn the_map_of_the_earlier_names_is_committed_as_the_table_and_set_give_it() {
    let root = repo_root();
    let text = std::fs::read_to_string(root.join(SET_FILE)).unwrap();
    let chosen = formats::parse(&text).unwrap();
    let map = earlier_names(&chosen);
    let committed = std::fs::read_to_string(root.join(table::MAP_FILE)).unwrap_or_default();
    assert!(
        committed == map,
        "{} is not what `rename-product --formats {SET_FILE} --print {}` gives",
        table::MAP_FILE,
        table::MAP_FILE
    );
    // The head line points to it, beside the records.
    for pattern in table::DATED {
        let note = head_line(&pattern.replace('*', "X"));
        let (dir, name) = table::MAP_FILE.rsplit_once('/').unwrap();
        assert!(note.contains(&format!("]({name})")), "{note}");
        assert!(pattern.starts_with(&format!("{dir}/")), "{pattern}");
    }
    assert!(!map.contains(table::SHORT_FORM));
    assert!(map.contains("| `.ose`, ORIGINS System Executable | `.program`, Program | programs |"));
    // The gate holds it to the set: another set's map is a finding.
    let other = earlier_names(&set());
    assert_ne!(other, map);
}

#[test]
fn the_map_shows_the_value_a_form_changes() {
    for (old, new, part) in [
        (
            "slice(b\"ORIGINSP\")",
            "slice(b\"TSTSPCR \")",
            ("ORIGINSP", "TSTSPCR "),
        ),
        (
            "`\"ORIGIN\" << 16",
            "`\"BCRUMB\" << 16",
            ("ORIGIN", "BCRUMB"),
        ),
        ("\\\"ORIGIN\\\"", "\\\"TSTOEM\\\"", ("ORIGIN", "TSTOEM")),
        ("\"ORIGIN7\"", "\"TSTOEM7\"", ("ORIGIN7", "TSTOEM7")),
        (
            "ORIGIN\u{0}\u{d}FUZZ",
            "TSTOEM\u{0}\u{d}FUZZ",
            ("ORIGIN", "TSTOEM"),
        ),
        (
            "Origin system A",
            "System A",
            ("Origin system A", "System A"),
        ),
        (
            "ORIGIN_OS_TYPES_CONTROL",
            "OS_MEMORY_TYPES_CONTROL",
            ("ORIGIN_OS_TYPES_CONTROL", "OS_MEMORY_TYPES_CONTROL"),
        ),
    ] {
        assert_eq!(changed_part(old, new), part, "{old}");
    }
    // Every by-function form says what it is.
    for f in table::BY_FUNCTION {
        assert!(!f.what.is_empty(), "{}", f.old);
    }
}

/// The (view, form) of every byte-view hit in `s`, at `path`.
/// A plant for the views: its path, its text, and what must be found there.
type Plant<'a> = (&'a str, &'a str, &'a [(bytes::View, &'a str)]);

fn byte_hits(path: &str, s: &str) -> Vec<(bytes::View, &'static str)> {
    bytes::text_hits(path, s.as_bytes())
        .into_iter()
        .map(|h| (h.view, h.form.form))
        .collect()
}

/// Standard Base64 with padding, written here so that the view is checked against an encoder of
/// the test's own (the delta review's N2).
fn base64_of(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |v, (i, &b)| v | (u32::from(b) << (16 - 8 * i)));
        for k in 0..4 {
            out.push(if k <= chunk.len() {
                char::from(ALPHABET[((n >> (18 - 6 * k)) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

#[test]
fn every_form_is_found_in_base64_at_each_alignment() {
    // The delta review's N2 (2026-12-10): every form, in each spelling the view reads (small
    // letters, a capital first and capitals for a form read in any case), at each of the three
    // alignments, after zero bytes and after 0xFF bytes and before bytes that spell nothing. Its
    // control, the same bytes with the form's first byte changed, gives no Base64 hit.
    assert_eq!(base64_of(b"\0\0ONBF\x01"), "AABPTkJGAQ==");
    let mut planted = 0;
    for form in table::BYTE_FORMS {
        let spellings = if form.any_case {
            let lower = form.form.to_ascii_lowercase();
            let title = format!("{}{}", lower[..1].to_ascii_uppercase(), &lower[1..]);
            vec![lower, title, form.form.to_ascii_uppercase()]
        } else {
            vec![form.form.to_string()]
        };
        for spelling in &spellings {
            for align in 0..3 {
                for fill in [0x00u8, 0xff] {
                    let mut data = vec![fill; align];
                    data.extend_from_slice(spelling.as_bytes());
                    data.extend_from_slice(&[1, 2, 3]);
                    let plant = format!("Base64: {}", base64_of(&data));
                    let base64: Vec<_> = byte_hits("x/b.txt", &plant)
                        .into_iter()
                        .filter(|(view, _)| *view == bytes::View::Base64)
                        .collect();
                    assert_eq!(
                        base64,
                        [(bytes::View::Base64, form.form)],
                        "{spelling} at {align}: {plant}"
                    );
                    data[align] = b'#';
                    let control = format!("Base64: {}", base64_of(&data));
                    assert!(
                        byte_hits("x/b.txt", &control)
                            .iter()
                            .all(|(view, _)| *view != bytes::View::Base64),
                        "{control}"
                    );
                    planted += 1;
                }
            }
        }
    }
    // Nine forms, two of them read in any case: 13 spellings, 3 alignments, 2 fills.
    assert_eq!(planted, 78);
}

#[test]
fn names_spelled_as_bytes_are_found_in_each_view() {
    use bytes::View::{Base64, Constant, Decimal, Escapes, HexText, Items, Prose, Tag};
    // One plant per shape (lane C's plan for round 15, B1 to B5, and the tags), each with a
    // control of the same shape that must pass.
    let found: &[Plant] = &[
        (
            "x/h.rs",
            "[0x89, b'O', b'N', b'B', b'F', 0x0D, 0x0A, 0x1A]",
            &[(Items, "ONBF")],
        ),
        ("x/h.rs", "[0x4f, 0x4e, 0x42, 0x46]", &[(Items, "ONBF")]),
        ("x/h.py", "(0x4F, 0x49, 0x44, 0x4C)", &[(Items, "OIDL")]),
        (
            "x/c.rs",
            "const A: u64 = 0x4F52_4947_494E;",
            &[(Constant, "origin")],
        ),
        (
            "x/c.rs",
            "const B: u32 = 0x4E47_524F;",
            &[(Constant, "ORGN")],
        ),
        (
            "x/c.rs",
            "const C: u32 = 0x4F43424F;",
            &[(Constant, "OCBO")],
        ),
        ("x/s.rs", "// 4f4e4246494d4731", &[(HexText, "ONBF")]),
        ("x/s.txt", "a4f4e4246494d4731b", &[(HexText, "ONBF")]),
        ("x/s.txt", "seed=4F49444C", &[(HexText, "OIDL")]),
        (
            "x/VNBF.md",
            "| magic | 89 4F 4E 42 46 0D 0A 1A |",
            &[(HexText, "ONBF")],
        ),
        (
            "x/e.rs",
            r#"let s = b"\r\nOrigin\x1b[0m OS\r\n";"#,
            &[(Escapes, "origin")],
        ),
        ("x/e.rs", r#"concat!("Ori", "gin")"#, &[(Escapes, "origin")]),
        ("x/e.py", r#"x = b"\x89ONBF\r\n\x1a""#, &[(Escapes, "ONBF")]),
        ("x/t.rs", r#"*b"ORIGBOOT""#, &[(Tag, "ORIG")]),
        ("x/t.rs", r#"*b"ORGN""#, &[(Tag, "ORGN")]),
        ("x/t.rs", r#"*b"ORRV""#, &[(Tag, "ORRV")]),
        // The independent review of the decoders (2026-12-10): a sequence at a literal's edge,
        // escapes in a comment or a document, and a suffixed byte item.
        (
            "x/e.rs",
            r#"println!("\x1b[1mOrigin\x1b[0m");"#,
            &[(Escapes, "origin")],
        ),
        (
            "x/e.rs",
            r#"concat!("\x1b[1m", "ONBF", "\x1b[0m")"#,
            &[(Escapes, "ONBF")],
        ),
        (
            "x/d.rs",
            r#"/// The header begins with `b"\x89ONBF\r\n\x1a"`."#,
            &[(Prose, "ONBF")],
        ),
        (
            "x/d.md",
            r"Escaped: `\x4f\x4e\x42\x46`.",
            &[(Prose, "ONBF")],
        ),
        ("x/h.rs", "[0x4Fu8, 0x4E, 0x42, 0x46]", &[(Items, "ONBF")]),
        // The coordinator's word of 2026-12-10, after check B: decimal lists, and each form's
        // Base64 at each of its three alignments (the encoded bytes "ONBF\0\1\2\3",
        // "\0ONBF\1\2" and "\0\0ONBF\1").
        (
            "x/f.rs",
            "let magic = [137, 79, 78, 66, 70, 13, 10, 26];",
            &[(Decimal, "ONBF")],
        ),
        (
            "x/f.rs",
            "let seed = [79u8, 82, 71, 78, 0];",
            &[(Decimal, "ORGN")],
        ),
        ("x/b.txt", "Base64: T05CRgABAgM=", &[(Base64, "ONBF")]),
        ("x/b.txt", "Base64: AE9OQkYBAg==", &[(Base64, "ONBF")]),
        ("x/b.txt", "Base64: AABPTkJGAQ==", &[(Base64, "ONBF")]),
        (
            "x/b.rs",
            r#"let input = "b3JpZ2luIG9z";"#,
            &[(Base64, "origin")],
        ),
        // ORIG is not read where the Base64 of ORIGIN stands (its `not_before`).
        ("x/b.txt", "Base64: T1JJR0lO", &[(Base64, "origin")]),
        // The name with its first letter a capital, at each alignment (the delta review's N2):
        // "Origin\1\2", "\0Origin\1\2" and "\0\0Origin\1\2".
        ("x/b.txt", "Base64: T3JpZ2luAQI=", &[(Base64, "origin")]),
        ("x/b.txt", "Base64: AE9yaWdpbgEC", &[(Base64, "origin")]),
        ("x/b.txt", "Base64: AABPcmlnaW4BAg==", &[(Base64, "origin")]),
    ];
    for (path, plant, want) in found {
        assert_eq!(byte_hits(path, plant), *want, "{plant}");
    }
    for (path, control) in [
        ("x/h.rs", "[0x89, b'V', b'N', b'B', b'F', 0x0D, 0x0A, 0x1A]"),
        ("x/h.rs", "[0x4f, 0x4e, 0x00, 0x46]"),
        ("x/c.rs", "const A: u64 = 0x4F52_0000_494E;"),
        ("x/s.rs", "// 4f4e4247494d4731"),
        ("x/VNBF.md", "| magic | 89 56 4E 42 46 0D 0A 1A |"),
        ("x/e.rs", r#"let s = b"\r\nOri\x1b[0m gin\r\n";"#),
        ("x/e.rs", r#"let payload = b"hello origin";"#),
        ("x/e.py", r#"x = b"\x89VNBF\r\n\x1a""#),
        ("x/t.rs", "ORIGINAL ORIGINS ORIGIN"),
        ("x/t.md", "\"Ori\" \"gin\" in prose"),
        ("x/e.rs", r#"println!("\x1b[1mVNBF\x1b[0m");"#),
        (
            "x/d.rs",
            r#"/// The header begins with `b"\x89VNBF\r\n\x1a"`."#,
        ),
        ("x/d.md", r"A path C:\ORIGIN\x and a pattern \bORGN"),
        ("x/h.rs", "[0x56u8, 0x4E, 0x42, 0x46]"),
        ("x/f.rs", "let magic = [137, 86, 78, 66, 70, 13, 10, 26];"),
        (
            "x/f.rs",
            "let v = [1.79, 78, 66, 70]; let w = [-79, 78, 66, 70];",
        ),
        ("x/b.txt", "Base64: Vk5CRgABAgM= AFZOQkYBAg== AABWTkJGAQ=="),
    ] {
        assert_eq!(byte_hits(path, control), [], "{control}");
    }
    // A binary file's bytes (B6): the old magic is found, the new one is not.
    let old = bytes::binary_hits(b"\x89ONBF\r\n\x1a\0\0");
    assert_eq!(
        old.iter()
            .map(|h| (h.view, h.form.form))
            .collect::<Vec<_>>(),
        [(bytes::View::Binary, "ONBF")]
    );
    assert!(bytes::binary_hits(b"\x89VNBF\r\n\x1a\0\0").is_empty());
}

#[test]
fn the_run_writes_the_sets_letters_where_they_are_spelled_as_bytes() {
    for (old, new) in [
        (
            "const MAGIC: [u8; 8] = [0x89, b'O', b'N', b'B', b'F', 0x0D, 0x0A, 0x1A];",
            "const MAGIC: [u8; 8] = [0x89, b'Q', b'N', b'B', b'F', 0x0D, 0x0A, 0x1A];",
        ),
        ("[0x4f, 0x4e, 0x42, 0x46]", "[0x51, 0x4e, 0x42, 0x46]"),
        (
            "const S: u64 = 0x4F4E_4246_494D_4731;",
            "const S: u64 = 0x514E_4246_494D_4731;",
        ),
        ("const L: u32 = 0x4642_4E4F;", "const L: u32 = 0x4642_4E51;"),
        ("const C: u32 = 0x4F43_424F;", "const C: u32 = 0x5143_424F;"),
        ("// 4f4e4246494d4731", "// 514e4246494d4731"),
        ("// a4f4e4246494d4731b", "// a514e4246494d4731b"),
        (r#"let m = b"\x4fNBF";"#, r#"let m = b"\x51NBF";"#),
        ("| 89 4F 4E 42 46 0D 0A 1A |", "| 89 51 4E 42 46 0D 0A 1A |"),
        ("[137, 79, 78, 66, 70]", "[137, 81, 78, 66, 70]"),
        ("[79u8, 78, 66, 70]", "[81u8, 78, 66, 70]"),
    ] {
        assert_eq!(renamed("x/a.rs", old), new, "{old}");
    }
    // What the set does not rename is left for a person: the tags, the six letters as bytes.
    let set = set();
    let s = "static A: [u8; 8] = *b\"ORIGBOOT\";\nlet b = b\"\\r\\nOrigin\\x1b[0m OS\";\n";
    let change = change_text(
        "x/a.rs",
        s.as_bytes(),
        &mut Used::default(),
        Some(&set),
        None,
    )
    .unwrap();
    assert!(change.new.is_none());
    let why: Vec<(usize, &str)> = change.judged.iter().map(|(l, w, _)| (*l, *w)).collect();
    assert_eq!(why.len(), 2, "{why:?}");
    assert!(why[0].0 == 1 && why[0].1.starts_with("a tag the product's name led"));
    assert!(why[1].0 == 2 && why[1].1.starts_with("the old name spelled as bytes"));
}

#[test]
fn the_gate_refuses_an_article_before_the_full_name() {
    let n = table::NEW_FULL;
    let dir = scratch("product-name-article");
    for (path, text) in [
        ("a.md", format!("Try the {n} alpha\n")),
        ("b.md", format!("an {n} kernel\n")),
        ("c.md", format!("The {n} kernel\n")),
        ("d.rs", format!("/// one of the\n/// {n} crates\n")),
        ("h.md", format!("part of the **{n}** runtime\n")),
        ("e.md", format!("# Try {n}'s alpha: a guide for testers\n")),
        (
            "f.md",
            "a process on the system, one of the system's crates, the system's kernel\n".into(),
        ),
        (
            "docs/engineering/OWNER_DECISIONS.md",
            format!("the {n} was named\n"),
        ),
        ("g.md", format!("{REGION_OPEN}the {n}{REGION_CLOSE}\n")),
    ] {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    let err = gate(&["--root", &dir.to_string_lossy()]).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    for refused in ["a.md:1:", "b.md:1:", "c.md:1:", "d.rs:1:", "h.md:1:"] {
        assert!(
            err.contains(&format!("{refused} an article before the full name")),
            "{refused}: {err}"
        );
    }
    for passed in ["e.md", "f.md", "OWNER_DECISIONS.md", "g.md"] {
        assert!(!err.contains(passed), "{passed}: {err}");
    }
}

#[test]
fn the_gate_finds_names_spelled_as_bytes_and_a_magic_unlike_the_headers() {
    let dir = scratch("product-name-bytes");
    let files: &[(&str, &[u8])] = &[
        (
            table::MAGIC_SOURCE,
            b"pub const MAGIC: [u8; 8] = [0x89, b'V', b'N', b'B', b'F', 0x0D, 0x0A, 0x1A];\n",
        ),
        ("a.py", b"KERNEL = b\"\\x89VNBF\\r\\n\\x1a\"\n"),
        ("b.md", b"| 89 56 4E 42 46 0D 0A 1A |\n"),
        ("c.md", b"| 89 51 4E 42 46 0D 0A 1A |\n"),
        (
            "d.rs",
            b"const M: [u8; 8] = [0x89, b'O', b'N', b'B', b'F', 0x0D, 0x0A, 0x1A];\n",
        ),
        ("e.bin", b"\x89ONBF\r\n\x1a\0\0"),
        ("f.bin", b"\x89VNBF\r\n\x1a\0\0"),
        ("g.rs", b"static T: [u8; 8] = *b\"ORIGBOOT\";\n"),
        ("h.rs", b"// ORIGINAL\n"),
        ("i.rs", b"const U: u64 = 0x1A0A_0D46_424E_4F89;\n"),
    ];
    // A magic in a kept region is kept as written (ADR-0001's Amendment 1 as accepted).
    let kept = format!("{REGION_OPEN}\n| 89 41 4E 42 46 0D 0A 1A |\n{REGION_CLOSE}\n");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("j.md"), kept).unwrap();
    for (path, data) in files {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, data).unwrap();
    }
    let err = gate(&["--root", &dir.to_string_lossy()]).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    for found in [
        "c.md:1: a spelling of the container's magic that is not",
        "d.rs:1: a spelling of the container's magic that is not",
        "d.rs:1: the old name the formats' old letters spelled as bytes",
        "e.bin: byte 1: `ONBF` in a binary file",
        "g.rs:1: the old name a tag the product's name led",
        "i.rs:1: a spelling of the container's magic that is not",
    ] {
        assert!(err.contains(found), "{found}: {err}");
    }
    for passed in ["a.py:", "b.md:", "f.bin:", "h.rs:", "header.rs:", "j.md:"] {
        assert!(!err.contains(passed), "{passed} {err}");
    }
}

#[test]
fn every_spelling_of_the_magic_is_the_headers() {
    // Check B (the Founder session's, 2026-12-10): one source for the container's magic. The
    // header spells it once, as the set's acronym between the fixed bytes; every other spelling
    // this list names equals it; latitude.py's test builds its header from latitude.py's.
    let root = repo_root();
    let read = |path: &str| read_file(&root.join(path)).unwrap();
    let header = bytes::magics(table::MAGIC_SOURCE, &read(table::MAGIC_SOURCE));
    let set = formats::parse(&String::from_utf8(read(SET_FILE)).unwrap()).unwrap();
    let mut magic = vec![0x89];
    magic.extend(set.acronym.as_bytes());
    magic.extend([0x0d, 0x0a, 0x1a]);
    // The constant, and its doc comment, which spells it the same way.
    assert!(!header.is_empty());
    for (_, spelled) in &header {
        assert_eq!(*spelled, magic, "{}", table::MAGIC_SOURCE);
    }
    for path in [
        "runtime/vnbf/format/src/proofs.rs",
        "runtime/vnbf/format/src/error.rs",
        "tests/fuzz/harness/src/vnbf.rs",
        "docs/spec/VNBF.md",
        "developer-tools/bench/latitude.py",
    ] {
        let found = bytes::magics(path, &read(path));
        assert!(!found.is_empty(), "{path}: no spelling of the magic");
        for (_, spelled) in found {
            assert_eq!(spelled, magic, "{path}");
        }
    }
    let test = "developer-tools/bench/test_latitude.py";
    let text = read(test);
    assert!(bytes::magics(test, &text).is_empty());
    assert!(
        String::from_utf8(text)
            .unwrap()
            .contains("self.lat.VNBF_MAGIC")
    );
}
