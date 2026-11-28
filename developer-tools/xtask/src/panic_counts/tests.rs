use super::*;

fn configuration(package: &str) -> &'static Configuration {
    CONFIGURATIONS
        .iter()
        .find(|c| c.package == package)
        .unwrap_or_else(|| panic!("no configuration for {package}"))
}

/// A compiler message for `lint` in `manifest`, shaped as Cargo writes one, with the primary
/// span at `file`:`line`:`column` and, if `expansion` is given, that span inside a macro's
/// expansion called at it.
fn message(
    lint: &str,
    manifest: &str,
    file: &str,
    line: u64,
    column: u64,
    expansion: Option<&str>,
) -> String {
    let expansion = match expansion {
        Some(call) => format!(
            r#"{{"span":{{"file_name":"{call}","byte_start":1,"byte_end":2,"line_start":9,"line_end":9,"column_start":5,"column_end":20,"is_primary":false,"text":[],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}},"macro_decl_name":"m!","def_site_span":{{"file_name":"{file}","byte_start":0,"byte_end":1,"line_start":1,"line_end":1,"column_start":1,"column_end":2,"is_primary":false,"text":[],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}}}}"#
        ),
        None => "null".into(),
    };
    format!(
        r#"{{"reason":"compiler-message","package_id":"path+file:///w/x#0.1.0","manifest_path":"{manifest}","target":{{"kind":["lib"],"crate_types":["lib"],"name":"x","src_path":"/w/x/src/lib.rs","edition":"2024","doctest":true,"test":true}},"message":{{"rendered":"warning: x\n","$message_type":"diagnostic","children":[{{"children":[],"code":null,"level":"help","message":"see","rendered":null,"spans":[{{"file_name":"other.rs","byte_start":0,"byte_end":1,"line_start":1,"line_end":1,"column_start":1,"column_end":2,"is_primary":true,"text":[],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}}]}}],"code":{{"code":"{lint}","explanation":null}},"level":"warning","message":"a finding","spans":[{{"file_name":"decoy.rs","byte_start":0,"byte_end":1,"line_start":77,"line_end":77,"column_start":7,"column_end":8,"is_primary":false,"text":[],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}},{{"file_name":"{file}","byte_start":10,"byte_end":20,"line_start":{line},"line_end":{line},"column_start":{column},"column_end":30,"is_primary":true,"text":[{{"text":"    x.unwrap()","highlight_start":5,"highlight_end":15}}],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":{expansion}}}]}}}}"#
    )
}

const FRAME_MANIFEST: &str = "/w/framekernel/frame/Cargo.toml";

#[test]
fn the_reader_reads_each_kind_of_value() {
    let value = Json::parse(
        r#" { "a" : [1, -2.5e+3, 0, true, false, null], "b": {"c": "d\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00"}, "e": [] , "f": {} } "#,
    )
    .unwrap();
    let a = value.get("a").and_then(Json::as_array).unwrap();
    assert_eq!(a.len(), 6);
    assert_eq!(a[0].as_u64(), Some(1));
    assert_eq!(a[1], Json::Number("-2.5e+3".into()));
    assert_eq!(a[1].as_u64(), None);
    assert_eq!(a[3].as_bool(), Some(true));
    assert_eq!(a[4].as_bool(), Some(false));
    assert_eq!(a[5], Json::Null);
    assert_eq!(
        value
            .get("b")
            .and_then(|b| b.get("c"))
            .and_then(Json::as_str),
        Some("d\"\\/\u{8}\u{c}\n\r\t\u{e9}\u{1F600}")
    );
    assert_eq!(value.get("e"), Some(&Json::Array(vec![])));
    assert_eq!(value.get("f"), Some(&Json::Object(vec![])));
    assert_eq!(value.get("missing"), None);
    assert_eq!(
        Json::parse("\"é, not escaped\"").unwrap().as_str(),
        Some("é, not escaped")
    );
}

#[test]
fn the_reader_refuses_what_is_not_json() {
    for bad in [
        "",
        "{",
        "{\"a\":1,}",
        "[1,]",
        "[1 2]",
        "{\"a\" 1}",
        "{a:1}",
        "\"no end",
        "\"a\u{1}b\"",
        "\"\\x\"",
        "\"\\u12\"",
        "\"\\u12g4\"",
        "\"\\ud83d\"",
        "\"\\ud83d\\u0041\"",
        "\"\\udc00\"",
        "01",
        "-",
        "1.",
        "1e",
        "+1",
        "tru",
        "nul",
        "{} {}",
        "[] x",
        "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\"",
    ] {
        assert!(Json::parse(bad).is_err(), "accepted {bad:?}");
    }
    let deep = "[".repeat(DEPTH + 1) + &"]".repeat(DEPTH + 1);
    assert!(
        Json::parse(&deep).is_err(),
        "accepted nesting deeper than {DEPTH}"
    );
    let shallow = "[".repeat(DEPTH - 1) + &"]".repeat(DEPTH - 1);
    assert!(Json::parse(&shallow).is_ok());
}

#[test]
fn a_malformed_line_fails_the_count() {
    let frame = configuration(FRAMEWORK_PACKAGE);
    let line = message(
        "clippy::unwrap_used",
        FRAME_MANIFEST,
        "framekernel/frame/src/a.rs",
        3,
        9,
        None,
    );
    let cut = &line[..line.len() - 3];
    assert!(read(cut, frame).is_err());
    assert!(read("Checking origin-frame v0.1.0", frame).is_err());
}

#[test]
fn a_finding_is_read_at_its_primary_span() {
    let frame = configuration(FRAMEWORK_PACKAGE);
    let line = message(
        "clippy::unwrap_used",
        FRAME_MANIFEST,
        "framekernel/frame/src/a.rs",
        3,
        9,
        None,
    );
    assert_eq!(
        read(&line, frame).unwrap(),
        Message::Finding(Finding {
            lint: "clippy::unwrap_used",
            file: "framekernel/frame/src/a.rs".into(),
            line: 3,
            column: 9,
            end_line: 3,
            end_column: 30,
            expanded: false,
        })
    );
    // Inside a macro's expansion: still the primary span's place, marked expanded; neither the
    // call site nor the macro's definition is taken for it.
    let line = message(
        "clippy::indexing_slicing",
        FRAME_MANIFEST,
        "framekernel/frame/src/m.rs",
        12,
        4,
        Some("framekernel/frame/src/call.rs"),
    );
    assert_eq!(
        read(&line, frame).unwrap(),
        Message::Finding(Finding {
            lint: "clippy::indexing_slicing",
            file: "framekernel/frame/src/m.rs".into(),
            line: 12,
            column: 4,
            end_line: 12,
            end_column: 30,
            expanded: true,
        })
    );
}

#[test]
fn every_other_message_fails_the_count() {
    let frame = configuration(FRAMEWORK_PACKAGE);
    // A lint not counted.
    let other = message(
        "clippy::needless_return",
        FRAME_MANIFEST,
        "framekernel/frame/src/a.rs",
        1,
        1,
        None,
    );
    assert!(matches!(
        read(&other, frame).unwrap(),
        Message::Unexpected(_)
    ));
    // A counted lint's warning in another package is not this build's: ignored, not failed.
    let elsewhere = message(
        "clippy::unwrap_used",
        "/w/framekernel/paging/Cargo.toml",
        "framekernel/paging/src/a.rs",
        1,
        1,
        None,
    );
    assert_eq!(read(&elsewhere, frame).unwrap(), Message::Ignored);
    // The same denied there is an error: it fails the count.
    let denied_elsewhere = elsewhere.replace(
        r#""level":"warning","message":"a finding""#,
        r#""level":"error","message":"a finding""#,
    );
    assert!(matches!(
        read(&denied_elsewhere, frame).unwrap(),
        Message::Unexpected(_)
    ));
    // A counted lint at another level.
    let denied = message(
        "clippy::unwrap_used",
        FRAME_MANIFEST,
        "framekernel/frame/src/a.rs",
        1,
        1,
        None,
    )
    .replace(
        r#""level":"warning","message":"a finding""#,
        r#""level":"error","message":"a finding""#,
    );
    assert!(matches!(
        read(&denied, frame).unwrap(),
        Message::Unexpected(_)
    ));
    // No primary span.
    let unplaced = message(
        "clippy::unwrap_used",
        FRAME_MANIFEST,
        "framekernel/frame/src/a.rs",
        1,
        1,
        None,
    )
    .replace(
        r#""is_primary":true,"text":[{"#,
        r#""is_primary":false,"text":[{"#,
    );
    assert!(matches!(
        read(&unplaced, frame).unwrap(),
        Message::Unexpected(_)
    ));
    // An error with no code, and an unknown lint's warning.
    let error = r#"{"reason":"compiler-message","manifest_path":"/w/framekernel/frame/Cargo.toml","message":{"code":null,"level":"error","message":"cannot find value `x`","spans":[]}}"#;
    assert!(matches!(
        read(error, frame).unwrap(),
        Message::Unexpected(_)
    ));
    let unknown = r#"{"reason":"compiler-message","manifest_path":"/w/framekernel/frame/Cargo.toml","message":{"code":{"code":"unknown_lints","explanation":null},"level":"warning","message":"unknown lint: `clippy::unwarp_used`","spans":[]}}"#;
    assert!(matches!(
        read(unknown, frame).unwrap(),
        Message::Unexpected(_)
    ));
    // A warning with no code and no span that is neither a summary nor the expected warning.
    let uncoded = r#"{"reason":"compiler-message","manifest_path":"/w/framekernel/frame/Cargo.toml","message":{"code":null,"level":"warning","message":"unused doc comment","spans":[]}}"#;
    assert!(matches!(
        read(uncoded, frame).unwrap(),
        Message::Unexpected(_)
    ));
    // The expected warning on the UEFI target, where it is not expected.
    let loader = configuration(LOADER_PACKAGE);
    let harden_uefi = format!(
        r#"{{"reason":"compiler-message","manifest_path":"/w/boot/uefi/Cargo.toml","message":{{"code":null,"level":"warning","message":"{}","spans":[]}}}}"#,
        harden_sls()
    );
    assert!(matches!(
        read(&harden_uefi, loader).unwrap(),
        Message::Unexpected(_)
    ));
    // What is let through: other reasons, a summary, the expected warning.
    for ignored in [
        r#"{"reason":"compiler-artifact","package_id":"x","manifest_path":"/w/framekernel/frame/Cargo.toml"}"#.to_string(),
        r#"{"reason":"build-finished","success":true}"#.to_string(),
        r#"{"reason":"compiler-message","manifest_path":"/w/framekernel/frame/Cargo.toml","message":{"code":null,"level":"warning","message":"3 warnings emitted","spans":[]}}"#.to_string(),
        format!(r#"{{"reason":"compiler-message","manifest_path":"/w/framekernel/paging/Cargo.toml","message":{{"code":null,"level":"warning","message":"{}","spans":[]}}}}"#, harden_sls()),
    ] {
        assert_eq!(read(&ignored, frame).unwrap(), Message::Ignored, "{ignored}");
    }
}

#[test]
fn only_a_crates_own_summary_is_let_through() {
    for summary in [
        "1 warning emitted",
        "12 warnings emitted",
        "12 warnings emitted (3 duplicates)",
        "2 warnings emitted (1 duplicate)",
    ] {
        assert!(is_summary(summary), "{summary}");
    }
    for not in [
        "warnings emitted",
        "x warnings emitted",
        "12 warnings emitted (3 duplicates",
        "12 warnings emitted (x duplicates)",
        "12 warnings emitted ( duplicates)",
        "12 warnings emitted and more",
        "12 errors emitted",
        "",
    ] {
        assert!(!is_summary(not), "{not}");
    }
}

#[test]
fn a_finding_two_builds_report_counts_once() {
    let mut counts = Counts::default();
    let finding = |line, end_column| Finding {
        lint: "clippy::indexing_slicing",
        file: "framekernel/paging/src/a.rs".into(),
        line,
        column: 5,
        end_line: line,
        end_column,
        expanded: false,
    };
    counts.add(2, "origin-paging", finding(10, 12));
    counts.add(3, "origin-paging", finding(10, 12));
    counts.add(3, "origin-paging", finding(11, 12));
    assert_eq!(counts.count("origin-paging", "clippy::indexing_slicing"), 2);
    // `t[i][j]`: the outer and the inner indexing start at one place and end at two.
    let mut nested = Counts::default();
    nested.add(
        0,
        "framekernel",
        Finding {
            file: "framekernel/src/a.rs".into(),
            ..finding(5, 16)
        },
    );
    nested.add(
        0,
        "framekernel",
        Finding {
            file: "framekernel/src/a.rs".into(),
            ..finding(5, 13)
        },
    );
    assert_eq!(nested.count("framekernel", "clippy::indexing_slicing"), 2);
    assert_eq!(counts.count("origin-paging", "clippy::unwrap_used"), 0);
    assert_eq!(counts.count("framekernel", "clippy::indexing_slicing"), 0);
    assert_eq!(counts.reported(2, "clippy::indexing_slicing"), 1);
    assert_eq!(counts.reported(3, "clippy::indexing_slicing"), 2);
    let report = counts.report();
    assert!(
        report.contains("| `origin-paging` | 0 | 0 | 0 | 2 | 0 | 0 | 0 | 0 | 2 |"),
        "{report}"
    );
    assert!(
        report.contains("| All | 0 | 0 | 0 | 2 | 0 | 0 | 0 | 0 | 2 |"),
        "{report}"
    );
    assert!(report.contains("- origin-paging for x86_64-unknown-uefi: unwrap_used 0, expect_used 0, panic 0, indexing_slicing 2,"), "{report}");
    assert!(report.contains("expansion: 0."), "{report}");
    assert!(
        report.contains("- `origin-paging`, most findings: framekernel/paging/src/a.rs 2"),
        "{report}"
    );
    let locations = counts.locations();
    assert_eq!(locations.lines().count(), 2);
    assert!(locations.contains("origin-paging\tclippy::indexing_slicing\tframekernel/paging/src/a.rs:10:5-10:12\tdirect\torigin-paging for x86_64-unknown-none; origin-paging for x86_64-unknown-uefi"), "{locations}");
}

#[test]
fn the_table_labels_each_lints_stage() {
    let report = Counts::default().report();
    let header = report.lines().next().unwrap();
    assert_eq!(
        header,
        "| Crate | `unwrap_used` (stage 1) | `expect_used` (stage 1) | `panic` (stage 1) | \
         `indexing_slicing` (stage 2) | `arithmetic_side_effects` (counted only, with TASKS item 22) | \
         `unreachable` (counted only) | `todo` (counted only) | `unimplemented` (counted only) | All |"
    );
    for package in CRATES {
        assert!(
            report.contains(&format!(
                "| `{package}` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |"
            )),
            "{report}"
        );
    }
}

#[test]
fn the_configurations_are_the_four_crates_on_their_machine_targets() {
    let root = crate::repo_root();
    let mut seen = Vec::new();
    for c in CONFIGURATIONS {
        // The directory is the package's: its manifest names it.
        let manifest = std::fs::read_to_string(root.join(c.directory).join("Cargo.toml")).unwrap();
        assert!(
            manifest.contains(&format!("name = \"{}\"", c.package)),
            "{}",
            c.directory
        );
        assert!(CRATES.contains(&c.package));
        assert!(c.target == KERNEL_TARGET || c.target == UEFI_TARGET);
        let arguments = c.arguments();
        assert!(
            !arguments.iter().any(|a| a.contains("test")) || c.features == Some("test-trust-store")
        );
        assert!(
            !arguments
                .iter()
                .any(|a| a == "--tests" || a == "--all-targets")
        );
        assert_eq!(arguments.iter().filter(|a| *a == "-W").count(), LINTS.len());
        seen.push((c.package, c.target, c.features));
    }
    assert_eq!(
        seen,
        [
            (KERNEL_PACKAGE, KERNEL_TARGET, None),
            (FRAMEWORK_PACKAGE, KERNEL_TARGET, None),
            ("origin-paging", KERNEL_TARGET, None),
            ("origin-paging", UEFI_TARGET, None),
            (LOADER_PACKAGE, UEFI_TARGET, None),
            (LOADER_PACKAGE, UEFI_TARGET, Some("test-trust-store")),
            (LOADER_PACKAGE, UEFI_TARGET, Some("developer-mode")),
        ]
    );
    assert_eq!(
        configuration(KERNEL_PACKAGE).arguments(),
        [
            "clippy",
            "--package",
            "framekernel",
            "--lib",
            "--bins",
            "--target",
            "x86_64-unknown-none",
            "--message-format=json",
            "--",
            "-W",
            "clippy::unwrap_used",
            "-W",
            "clippy::expect_used",
            "-W",
            "clippy::panic",
            "-W",
            "clippy::indexing_slicing",
            "-W",
            "clippy::arithmetic_side_effects",
            "-W",
            "clippy::unreachable",
            "-W",
            "clippy::todo",
            "-W",
            "clippy::unimplemented",
        ]
    );
}

#[test]
fn the_lints_are_the_eight_and_their_stages() {
    let names: Vec<(&str, Stage)> = LINTS.to_vec();
    assert_eq!(
        names,
        [
            ("clippy::unwrap_used", Stage::First),
            ("clippy::expect_used", Stage::First),
            ("clippy::panic", Stage::First),
            ("clippy::indexing_slicing", Stage::Second),
            ("clippy::arithmetic_side_effects", Stage::Counted),
            ("clippy::unreachable", Stage::Counted),
            ("clippy::todo", Stage::Counted),
            ("clippy::unimplemented", Stage::Counted),
        ]
    );
}

/// Five lines of Cargo's output, captured from `cargo clippy --package origin-frame --lib
/// --target x86_64-unknown-none --message-format=json` with the eight lints, on the pinned
/// toolchain on 2026-11-28, at `8012810d`. The worktree's path is replaced by `/w`; nothing else
/// is changed.
const CAPTURED: &str = include_str!("clippy-messages.jsonl");

#[test]
fn captured_clippy_messages_are_read_as_cargo_wrote_them() {
    let frame = configuration(FRAMEWORK_PACKAGE);
    let lines: Vec<&str> = CAPTURED.lines().collect();
    assert_eq!(lines.len(), 5);
    let read_all: Vec<Message> = lines.iter().map(|l| read(l, frame).unwrap()).collect();
    assert_eq!(
        read_all,
        [
            // `panic!` in origin-frame's own code.
            Message::Finding(Finding {
                lint: "clippy::panic",
                file: "framekernel/frame/src/memory.rs".into(),
                line: 232,
                column: 13,
                end_line: 232,
                end_column: 75,
                expanded: false,
            }),
            // A slice in origin-frame's own code.
            Message::Finding(Finding {
                lint: "clippy::indexing_slicing",
                file: "framekernel/frame/src/topology.rs".into(),
                line: 936,
                column: 12,
                end_line: 936,
                end_column: 21,
                expanded: false,
            }),
            // Arithmetic in origin-paging, which origin-frame depends on: its own build counts it.
            Message::Ignored,
            // The warning `cargo xtask` expects on the kernel's target.
            Message::Ignored,
            // `build-finished`.
            Message::Ignored,
        ]
    );
    // The same lines read for origin-paging's build: its finding counts there, and origin-frame's
    // two do not.
    let paging = configuration("origin-paging");
    let findings = lines
        .iter()
        .filter(|l| matches!(read(l, paging).unwrap(), Message::Finding(_)))
        .count();
    assert_eq!(findings, 1);
    // A captured line cut short fails the count.
    assert!(read(&lines[0][..lines[0].len() / 2], frame).is_err());
}

#[test]
fn the_expected_warning_is_expected_warnings_own() {
    assert_eq!(
        harden_sls(),
        "unknown and unstable feature specified for `-Ctarget-feature`: `harden-sls-ret`"
    );
    assert_eq!(
        crate::expected_warning::BLOCK[0],
        format!("warning: {}", harden_sls())
    );
}

#[test]
fn a_path_outside_the_workspace_never_names_the_home_folder() {
    assert_eq!(place("framekernel/src/a.rs"), "framekernel/src/a.rs");
    let inside = crate::repo_root().join("framekernel/src/b.rs");
    assert_eq!(place(&inside.display().to_string()), "framekernel/src/b.rs");
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/someone".into());
    let outside =
        format!("{home}/.rustup/toolchains/x/lib/rustlib/src/rust/library/core/src/option.rs");
    assert_eq!(place(&outside), "<outside the repository>/option.rs");
    assert_eq!(place("/"), "<outside the repository>/");
}
