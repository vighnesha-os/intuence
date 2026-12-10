use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use super::super::NEVER_BUILT;
use super::identifiers::{
    ENTRIES, Entry, LIST, excepted_lines, list_problems, matches, published, read_list, scan,
};
use super::{
    CHECK, CHECK_OPTIONS, CONTROLS, CRITERIA, EXEMPTION_NOTE, Expect, FMT, IMPORTS, REGENERATE,
    Tree, Verdict, Workspace, audits_problems, config_problems, exemptions, fits, guard,
    header_matches, lock_problems, missed, noted, problems, read_report, removed, tables, unread,
    vet,
};

/// A made-up address, put together at run time so that no address stands in this file: the
/// keeper's scan would refuse one here, since this path is not on the list.
fn address() -> String {
    format!("planted{}example.invalid", '@')
}

/// The list as it is committed: a comment, then [`ENTRIES`].
fn list_text() -> String {
    let mut text = String::from("# Owner item 514 (Q14-6).\n");
    for (pattern, key) in ENTRIES {
        text.push_str(&format!("{pattern}\t{key}\n"));
    }
    text
}

fn entries() -> Vec<Entry> {
    read_list(&list_text()).unwrap()
}

const LOCK: &str = "supply-chain/fuzz/imports.lock";

/// An `imports.lock` in cargo-vet's shape: a publisher entry, then an audit whose `who` is
/// `who_line` and whose `notes` holds `notes`.
fn lock(who_line: &str, notes: &str) -> String {
    format!(
        "# cargo-vet imports lock\n\n\
         [[publisher.planted]]\n\
         version = \"1.0.0\"\n\
         when = \"2026-01-01\"\n\
         user-id = 1234\n\
         user-login = \"planted-login\"\n\
         user-name = \"Planted Name\"\n\n\
         [[audits.set.audits.planted]]\n\
         {who_line}\n\
         criteria = \"safe-to-run\"\n\
         version = \"1.0.0\"\n\
         notes = \"{notes}\"\n"
    )
}

fn who_array(people: &[String]) -> String {
    let mut text = String::from("who = [\n");
    for person in people {
        text.push_str(&format!("    \"{person}\",\n"));
    }
    text.push(']');
    text
}

#[test]
fn the_committed_list_is_well_formed_and_exactly_the_entries() {
    assert_eq!(list_problems(&list_text()), Vec::<String>::new());
    assert_eq!(entries().len(), ENTRIES.len());
}

#[test]
fn a_pattern_s_star_is_one_folder_name_and_nothing_else() {
    assert!(matches("supply-chain/*/imports.lock", LOCK));
    assert!(matches(
        "supply-chain/*/imports.lock",
        "supply-chain/loom/imports.lock"
    ));
    for path in [
        "supply-chain/imports.lock",
        "supply-chain/a/b/imports.lock",
        "supply-chain//imports.lock",
        "supply-chain/fuzz/audits.toml",
        "other/fuzz/imports.lock",
        "/supply-chain/fuzz/imports.lock",
    ] {
        assert!(!matches("supply-chain/*/imports.lock", path), "{path}");
    }
}

/// Control (a): an address in an element of a `who` array is excepted, and counted.
#[test]
fn control_a_an_address_in_a_who_array_is_excepted() {
    let text = lock(
        &who_array(&[format!("Planted Person <{}>", address())]),
        "none",
    );
    let scanned = scan(LOCK, &text, &entries());
    assert_eq!(scanned.refused, Vec::<usize>::new());
    assert_eq!(scanned.excepted, 1);
    // A `who` on one line is too.
    let text = lock(&format!("who = \"Planted Person <{}>\"", address()), "none");
    assert_eq!(scan(LOCK, &text, &entries()).excepted, 1);
}

/// Control (a2): several reviewers in one inline array, as cargo-vet writes them below 80
/// characters, are excepted.
#[test]
fn control_a2_an_address_in_a_one_line_array_is_excepted() {
    let line = format!("who = [\"Person 1\", \"Planted <{}>\"]", address());
    let scanned = scan(LOCK, &lock(&line, "none"), &entries());
    assert_eq!(scanned.refused, Vec::<usize>::new());
    assert_eq!(scanned.excepted, 1);
}

/// Control (b): the same address in the lock's `notes` is refused, and named by its line.
#[test]
fn control_b_an_address_in_a_lock_s_notes_is_refused() {
    let text = lock("who = \"Planted Person\"", &format!("ask {}", address()));
    let scanned = scan(LOCK, &text, &entries());
    let at = text
        .lines()
        .position(|line| line.starts_with("notes"))
        .unwrap()
        + 1;
    assert_eq!(scanned.refused, vec![at]);
    assert_eq!(scanned.excepted, 0);
}

/// Control (c): the same `who` in `audits.toml`, a path not on the list, is refused.
#[test]
fn control_c_a_who_in_a_path_not_listed_is_refused() {
    let text = lock(&format!("who = \"Planted Person <{}>\"", address()), "none");
    let scanned = scan("supply-chain/fuzz/audits.toml", &text, &entries());
    assert_eq!(scanned.refused.len(), 1);
    assert_eq!(scanned.excepted, 0);
}

/// Control (d): an address in an exemption's notes in `config.toml` is refused.
#[test]
fn control_d_an_address_in_config_s_notes_is_refused() {
    let text = format!(
        "[[exemptions.planted]]\nversion = \"1.0.0\"\ncriteria = \"safe-to-run\"\nnotes = \"{}\"\n",
        address()
    );
    assert_eq!(
        scan("supply-chain/fuzz/config.toml", &text, &entries()).refused,
        vec![4]
    );
}

/// Control (e): a fifth line on the list, or a line of another form, is refused.
#[test]
fn control_e_the_list_widened_or_malformed_is_refused() {
    let wider = format!("{}supply-chain/*/imports.lock\tnotes\n", list_text());
    assert_eq!(list_problems(&wider).len(), 1);
    let fewer = list_text().replace("supply-chain/*/imports.lock\tuser-id\n", "");
    assert_eq!(list_problems(&fewer).len(), 1);
    // As many lines, one of them another key.
    let swapped = list_text().replace(
        "supply-chain/*/imports.lock\tuser-id\n",
        "supply-chain/*/imports.lock\tnotes\n",
    );
    assert_eq!(list_problems(&swapped).len(), 1);
    for line in [
        "supply-chain/**/imports.lock\twho",
        "supply-chain/*.lock\twho",
        "supply-chain/*/*\twho",
        "/supply-chain/*/imports.lock\twho",
        "supply-chain/../imports.lock\twho",
        "supply-chain/*/imports.lock who",
        "supply-chain/*/imports.lock\t\"who\"",
        "supply-chain/*/imports.lock\tx.who",
        "",
    ] {
        let text = format!("{}{line}\n", list_text());
        assert!(read_list(&text).is_err(), "{line:?}");
        assert!(!list_problems(&text).is_empty(), "{line:?}");
    }
}

/// Control (f): an address in a late element of a long array is excepted, since the whole file
/// is read. The same lines taken alone, starting inside the array as a hunk would, are refused.
#[test]
fn control_f_an_element_far_from_its_key_is_judged_in_the_whole_file() {
    let mut people: Vec<String> = (0..6).map(|n| format!("Person {n}")).collect();
    people.push(format!("Planted Person <{}>", address()));
    let text = lock(&who_array(&people), "none");
    let scanned = scan(LOCK, &text, &entries());
    assert_eq!(scanned.refused, Vec::<usize>::new());
    assert_eq!(scanned.excepted, 1);
    let hunk: String = text
        .lines()
        .skip_while(|line| !line.contains("Person 4"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(scan(LOCK, &hunk, &entries()).refused.len(), 1);
}

/// Control (g), and every other shape the rule does not except (the keeper's point 2).
#[test]
fn control_g_other_shapes_of_who_are_refused() {
    let a = address();
    let shapes = [
        // An inline table, and a multi-line and a literal string.
        format!("who = {{ name = \"Planted <{a}>\" }}"),
        format!("who = \"\"\"\nPlanted <{a}>\n\"\"\""),
        format!("who = '''Planted <{a}>'''"),
        format!("who = 'Planted <{a}>'"),
        // A quoted, a dotted and an indented key.
        format!("\"who\" = \"Planted <{a}>\""),
        format!("x.who = \"Planted <{a}>\""),
        format!("  who = \"Planted <{a}>\""),
        // Something after the value: a comment, a second value.
        format!("who = \"Planted <{a}>\" # note"),
        format!("who = \"Planted <{a}>\", \"x\""),
        // A backslash in the string, before a quote and alone.
        format!("who = \"Planted \\\" <{a}>\""),
        format!("who = \"Planted \\\\ <{a}>\""),
        // Control (g2): one-line arrays in other forms: something after the `]`, an element that
        // is not a basic string, another separator, an empty element.
        format!("who = [\"Planted <{a}>\"] # note"),
        format!("who = [\"Planted <{a}>\", 'x']"),
        format!("who = [\"Planted <{a}>\",\"x\"]"),
        format!("who = [\"Planted <{a}>\", ]"),
        format!("who = [\"Planted <{a}>\", {{ x = 1 }}]"),
        // Fewer than two elements, a space inside a bracket, a trailing comma, two spaces, and a
        // space after the `]` (the keeper's two tightenings).
        format!("who = [\"Planted <{a}>\"]"),
        format!("who = [ \"Planted <{a}>\", \"x\"]"),
        format!("who = [\"Planted <{a}>\", \"x\" ]"),
        format!("who = [\"Planted <{a}>\", \"x\",]"),
        format!("who = [\"Planted <{a}>\",  \"x\"]"),
        format!("who = [\"Planted <{a}>\", \"x\"] "),
        // An array that does not close before another key, and one with a comment inside.
        format!("who = [\n    \"Planted <{a}>\",\ncriteria = \"x\""),
        format!("who = [\n    # a comment\n    \"Planted <{a}>\",\n]"),
        // An element not indented, and one with something after it.
        format!("who = [\n\"Planted <{a}>\",\n]"),
        format!("who = [\n    \"Planted <{a}>\", # note\n]"),
        // A key not on the list.
        format!("reviewer = \"Planted <{a}>\""),
    ];
    for shape in &shapes {
        let text = lock(shape, "none");
        let scanned = scan(LOCK, &text, &entries());
        assert_eq!(scanned.excepted, 0, "{shape}");
        assert!(!scanned.refused.is_empty(), "{shape}");
    }
}

/// A one-line array is excepted only with two elements or more: cargo-vet writes one as a plain
/// string, and none not at all.
#[test]
fn a_one_line_array_holds_two_strings_or_more() {
    let text = "who = []\nwho = [\"a\"]\nwho = [\"a\", \"b\"]\n";
    let lines = excepted_lines(text, &["who"]);
    assert_eq!(lines.into_iter().collect::<Vec<_>>(), vec![3]);
}

/// `user-id` is an integer, and an integer value is a value.
#[test]
fn an_integer_value_is_one_value() {
    let lines = excepted_lines("user-id = 1234\nuser-id = 12x\nuser-id = \n", &["user-id"]);
    assert_eq!(lines.into_iter().collect::<Vec<_>>(), vec![1]);
}

/// Control (h): the site's list publishing a path on the list is refused (R5).
#[test]
fn control_h_a_lock_on_the_site_s_list_is_refused() {
    let site = |extra: &str| {
        format!(
            "{{\"repository\": \"x\", \"images\": {{\"a.png\": \"assets/a.png\"}}, \"files\": [\"README.md\"{extra}]}}"
        )
    };
    assert_eq!(published(&site(""), &entries()), Ok(Vec::new()));
    assert_eq!(
        published(&site(&format!(", \"{LOCK}\"")), &entries()),
        Ok(vec![LOCK.to_string()])
    );
    // A lock among the images is published too.
    let in_images = format!("{{\"images\": {{\"a.png\": \"{LOCK}\"}}, \"files\": []}}");
    assert_eq!(
        published(&in_images, &entries()),
        Ok(vec![LOCK.to_string()])
    );
    assert!(published("{\"files\": [1]}", &entries()).is_err());
    assert!(published("{}", &entries()).is_err());
    // The committed file's name is what the gate reads.
    assert!(LIST.starts_with("supply-chain/"));
}

// ------------------------------------------------------------------ vet.rs's own parts

/// The success report's shape, as cargo-vet 0.10.3's snapshot `trusted_full_audit_locked`
/// has it.
const SUCCESS: &str = r#"{
  "conclusion": "success",
  "vetted_fully": [
    {
      "name": "a",
      "version": "1.0.0"
    }
  ],
  "vetted_partially": [],
  "vetted_with_exemptions": [
    {
      "name": "b",
      "version": "2.0.0"
    }
  ]
}"#;

#[test]
fn a_success_names_every_package_of_its_three_lists() {
    let want: BTreeSet<String> = ["a 1.0.0", "b 2.0.0"].map(String::from).into();
    assert_eq!(read_report(SUCCESS), Verdict::Vetted(want));
    // A list left out is no report.
    let short = SUCCESS.replace("\"vetted_partially\": [],\n", "");
    assert!(matches!(read_report(&short), Verdict::Error(_)));
}

#[test]
fn a_vetting_failure_names_each_package_and_the_criteria_it_lacks() {
    let text = r#"{
  "conclusion": "fail (vetting)",
  "failures": [
    {
      "name": "smallvec",
      "version": "0.6.13",
      "missing_criteria": [
        "safe-to-run"
      ]
    }
  ],
  "suggest": null
}"#;
    assert_eq!(
        read_report(text),
        Verdict::Unvetted(vec![("smallvec 0.6.13".into(), vec!["safe-to-run".into()])])
    );
}

#[test]
fn a_violation_names_its_packages() {
    let text = r#"{
  "conclusion": "fail (violation)",
  "violations": {
    "third-party1:10.0.0": [
      {
        "UnauditedConflict": {
          "violation_source": null
        }
      }
    ]
  }
}"#;
    assert_eq!(
        read_report(text),
        Verdict::Violation(vec!["third-party1:10.0.0".into()])
    );
}

/// An error is one line on standard output, miette's object under `error`, with its related
/// errors nested (KV5's words are in one).
#[test]
fn an_error_gives_its_messages_and_the_related_ones() {
    let text = "{\"error\": {\"message\": \"outer\", \"severity\": \"error\", \"causes\": [], \
                \"labels\": [], \"related\": [{\"message\": \"imports.lock is out-of-date\", \
                \"severity\": \"error\", \"causes\": [], \"labels\": [], \"related\": []}]}}\n";
    assert_eq!(
        read_report(text),
        Verdict::Error("outer; imports.lock is out-of-date".into())
    );
}

/// Anything but one JSON value is an error: cargo-vet exits with 255 both when a crate is not
/// vetted and on an error, so the judge never reads the exit code.
#[test]
fn anything_but_one_report_is_an_error() {
    for text in [
        String::new(),
        "error: no".into(),
        format!("{SUCCESS}\n{{\"error\": {{\"message\": \"x\"}}}}\n"),
        SUCCESS.replace("\"success\"", "\"maybe\""),
        "{\"error\": {}}".into(),
        "[]".into(),
    ] {
        assert!(matches!(read_report(&text), Verdict::Error(_)), "{text}");
    }
}

/// A store's `config.toml` as cargo-vet writes one for `workspace`, with `exempted` exemptions.
fn config(workspace: Workspace, exempted: &[(&str, &str)]) -> String {
    let mut text = String::from("\n# cargo-vet config file\n\n[cargo-vet]\nversion = \"0.10\"\n");
    if workspace != Workspace::Repository {
        for (name, url) in IMPORTS {
            text.push_str(&format!("\n[imports.{name}]\nurl = \"{url}\"\n"));
        }
    }
    if workspace == Workspace::Fuzz {
        for name in ["intuence-fuzz", "intuence-fuzz-harness"] {
            text.push_str(&format!("\n[policy.{name}]\ncriteria = \"{CRITERIA}\"\n"));
        }
    }
    for (name, version) in exempted {
        text.push_str(&format!(
            "\n[[exemptions.{name}]]\nversion = \"{version}\"\ncriteria = \"{CRITERIA}\"\nnotes = \"{EXEMPTION_NOTE}\"\n"
        ));
    }
    text
}

/// A `Cargo.lock` holding `packages` from crates.io.
fn cargo_lock(packages: &[(&str, &str)]) -> String {
    let mut text = String::from("version = 4\n");
    for (name, version) in packages {
        text.push_str(&format!(
            "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"00\"\n"
        ));
    }
    text
}

#[test]
fn a_store_s_configuration_as_ruled_passes() {
    let lock = cargo_lock(&[("libfuzzer-sys", "0.4.13")]);
    for workspace in Workspace::ALL {
        assert_eq!(
            config_problems(workspace, &config(workspace, &[]), &lock, ""),
            Vec::<String>::new(),
            "{workspace:?}"
        );
    }
    let exempted = config(Workspace::Fuzz, &[("libfuzzer-sys", "0.4.13")]);
    assert_eq!(
        config_problems(Workspace::Fuzz, &exempted, &lock, ""),
        Vec::<String>::new()
    );
}

#[test]
fn a_store_s_configuration_otherwise_is_refused() {
    let lock = cargo_lock(&[("libfuzzer-sys", "0.4.13")]);
    let good = config(Workspace::Fuzz, &[("libfuzzer-sys", "0.4.13")]);
    let note = format!("notes = \"{EXEMPTION_NOTE}\"\n");
    let (zcash, _) = removed(&good, "[imports.zcash]");
    let changes = [
        // An exemption without Q5's note, at other criteria, of a crate not in the lock, or
        // with a key more.
        good.replace(&note, ""),
        good.replace(
            "criteria = \"safe-to-run\"\nnotes",
            "criteria = \"safe-to-deploy\"\nnotes",
        ),
        good.replace("0.4.13", "0.4.12"),
        good.replace(&note, &format!("suggest = false\n{note}")),
        // An import with another address, one left out, one more, or two in another order.
        good.replace("google/supply-chain/main", "google/supply-chain/other"),
        zcash,
        format!("{good}\n[imports.other]\nurl = \"https://example.invalid/audits.toml\"\n"),
        good.replace("[imports.google]", "[imports.x]")
            .replace("[imports.mozilla]", "[imports.google]")
            .replace("[imports.x]", "[imports.mozilla]"),
        // A policy at other criteria, with a key more, or one more policy.
        good.replacen(
            "[policy.intuence-fuzz]\ncriteria = \"safe-to-run\"",
            "[policy.intuence-fuzz]\ncriteria = \"safe-to-deploy\"",
            1,
        ),
        good.replace(
            "[policy.intuence-fuzz]\n",
            "[policy.intuence-fuzz]\naudit-as-crates-io = true\n",
        ),
        format!("{good}\n[policy.other]\ncriteria = \"safe-to-run\"\n"),
        // Another version of the format, a key outside any table, and a table not allowed.
        good.replace("version = \"0.10\"", "version = \"0.9\""),
        format!("x = 1\n{good}"),
        format!("{good}\n[criteria.reviewed]\ndescription = \"x\"\n"),
    ];
    for (at, text) in changes.iter().enumerate() {
        assert_ne!(text, &good, "change {at} changed nothing");
        assert!(
            !config_problems(Workspace::Fuzz, text, &lock, "").is_empty(),
            "change {at}:\n{text}"
        );
    }
    // The repository's store imports nothing.
    assert!(
        !config_problems(
            Workspace::Repository,
            &config(Workspace::Loom, &[]),
            &cargo_lock(&[]),
            ""
        )
        .is_empty()
    );
}

/// An exemption at a version the lock does not hold stands only as the base of an imported delta
/// of a crate the lock holds from crates.io (the Founder session's ruling of 2026-12-08).
#[test]
fn an_exemption_at_an_older_version_stands_only_where_an_imported_delta_starts() {
    let lock = cargo_lock(&[("libfuzzer-sys", "0.4.13"), ("r-efi", "6.0.0")]);
    let delta = |set: &str, krate: &str, delta: &str| {
        format!(
            "\n[[audits.{set}.audits.{krate}]]\nwho = \"Planted Person\"\ncriteria = \"safe-to-run\"\ndelta = \"{delta}\"\n"
        )
    };
    let config = config(
        Workspace::Fuzz,
        &[("libfuzzer-sys", "0.4.13"), ("r-efi", "5.2.0")],
    );
    let good = delta("mozilla", "r-efi", "5.2.0 -> 6.0.0");
    assert_eq!(
        config_problems(Workspace::Fuzz, &config, &lock, &good),
        Vec::<String>::new()
    );
    let refused = [
        // No delta at all, one that ends at the version, one of another crate, and one in a
        // table that is not an imported audit.
        String::new(),
        delta("mozilla", "r-efi", "4.0.0 -> 5.2.0"),
        delta("mozilla", "other", "5.2.0 -> 6.0.0"),
        good.replace(".audits.r-efi]]", ".wildcard-audits.r-efi]]"),
        good.replace("delta = \"5.2.0 -> 6.0.0\"", "delta = 5.2.0"),
    ];
    for imports in &refused {
        assert!(
            !config_problems(Workspace::Fuzz, &config, &lock, imports).is_empty(),
            "{imports}"
        );
    }
    // A crate the lock does not hold, though a delta starts at the version.
    assert!(
        !config_problems(
            Workspace::Fuzz,
            &config,
            &cargo_lock(&[("libfuzzer-sys", "0.4.13")]),
            &good
        )
        .is_empty()
    );
}

#[test]
fn a_store_s_audits_are_its_empty_table_and_nothing_else() {
    let empty = "\n# cargo-vet audits file\n\n[audits]\n";
    assert_eq!(
        audits_problems(Workspace::Fuzz, empty),
        Vec::<String>::new()
    );
    for more in [
        "\n[[audits.loom]]\nwho = \"Planted Person\"\ncriteria = \"safe-to-run\"\nversion = \"0.7.2\"\n",
        "\n[[wildcard-audits.loom]]\nwho = \"Planted Person\"\n",
        "\n[[trusted.loom]]\ncriteria = \"safe-to-run\"\n",
        "\n[criteria.reviewed]\ndescription = \"x\"\n",
    ] {
        assert!(
            !audits_problems(Workspace::Fuzz, &format!("{empty}{more}")).is_empty(),
            "{more}"
        );
    }
    assert!(!audits_problems(Workspace::Fuzz, "\n# cargo-vet audits file\n").is_empty());
}

/// An `imports.lock` in cargo-vet's shape, with what Q14-7 lets stand in it.
const IMPORTS_LOCK: &str = "\n# cargo-vet imports lock\n\n[[publisher.loom]]\nversion = \"0.7.2\"\nwhen = \"2024-01-01\"\nuser-id = 1234\nuser-login = \"planted-login\"\nuser-name = \"Planted Name\"\n\n[audits.google.audits]\n\n[[audits.mozilla.audits.matchers]]\nwho = [\n    \"Planted Person\",\n    \"Another Person\",\n]\ncriteria = \"safe-to-deploy\"\ndelta = \"0.1.0 -> 0.2.0\"\nnotes = \"\"\"\nTwo lines\nof notes.\n\"\"\"\naggregated-from = \"https://example.invalid/supply-chain/audits.toml\"\n";

#[test]
fn a_lock_of_imports_with_what_q14_7_allows_passes() {
    assert_eq!(
        lock_problems(Workspace::Loom, IMPORTS_LOCK),
        Vec::<String>::new()
    );
    assert_eq!(
        lock_problems(Workspace::Loom, "\n# cargo-vet imports lock\n"),
        Vec::<String>::new()
    );
}

/// Each of Q14-7's stops: a field not on the list, a wildcard audit, an unpublished entry, a
/// comment after a value, and a set the store does not import.
#[test]
fn a_lock_of_imports_with_anything_else_is_refused() {
    let changes = [
        "\n[[audits.google.wildcard-audits.loom]]\nwho = \"Planted Person\"\ncriteria = \"safe-to-run\"\nuser-id = 1234\nstart = \"2020-01-01\"\nend = \"2030-01-01\"\n",
        "\n[[unpublished.loom]]\nversion = \"0.7.3\"\naudited_as = \"0.7.2\"\n",
        "\n[[audits.google.audits.loom]]\nwho = \"Planted Person\"\ncriteria = \"safe-to-run\"\nversion = \"0.7.2\"\nimported-from = \"https://example.invalid/audits.toml\"\n",
        "\n[[audits.google.audits.loom]]\ncriteria = \"safe-to-run\"\nviolation = \"=0.7.2\"\n",
        "\n[[audits.other.audits.loom]]\ncriteria = \"safe-to-run\"\nversion = \"0.7.2\"\n",
        "\n[[publisher.loom]]\nversion = \"0.7.2\"\nrenew = true\n",
        "\n[audits.google.criteria.reviewed]\ndescription = \"x\"\n",
        "\n[[trusted.loom]]\ncriteria = \"safe-to-run\"\n",
    ];
    for more in changes {
        assert!(
            !lock_problems(Workspace::Loom, &format!("{IMPORTS_LOCK}{more}")).is_empty(),
            "{more}"
        );
    }
    let commented = IMPORTS_LOCK.replace("user-id = 1234", "user-id = 1234 # Planted Name");
    assert!(!lock_problems(Workspace::Loom, &commented).is_empty());
    // The repository's store imports nothing, so no set may stand in its lock.
    assert!(!lock_problems(Workspace::Repository, IMPORTS_LOCK).is_empty());
}

/// `aggregated-from` as the Founder session cleared it on 2026-12-08: one string, an https address
/// with no `@`, no fragment, and no query but exactly `format=TEXT`.
#[test]
fn aggregated_from_is_an_https_address_and_nothing_else() {
    let planted = "aggregated-from = \"https://example.invalid/supply-chain/audits.toml\"";
    assert_eq!(IMPORTS_LOCK.matches(planted).count(), 1);
    let with = |value: &str| IMPORTS_LOCK.replace(planted, &format!("aggregated-from = {value}"));
    for allowed in [
        "\"https://raw.githubusercontent.com/mozilla/cargo-vet/main/supply-chain/audits.toml\"",
        "\"https://chromium.googlesource.com/chromiumos/third_party/rust_crates/+/refs/heads/main/cargo-vet/audits.toml?format=TEXT\"",
    ] {
        assert_eq!(
            lock_problems(Workspace::Loom, &with(allowed)),
            Vec::<String>::new(),
            "{allowed}"
        );
    }
    let mut refused: Vec<String> = [
        // Not an https address.
        "\"not an address\"",
        "\"http://example.invalid/audits.toml\"",
        "\"https://\"",
        "\"https:///audits.toml\"",
        "\"https://localhost/audits.toml\"",
        "\"https://example.invalid/a b.toml\"",
        "\"https://example.invalid/a\\\\b.toml\"",
        "https://example.invalid/audits.toml",
        "\"\"",
        "[\n    \"https://example.invalid/audits.toml\",\n]",
        "1",
        // A fragment, or a query other than exactly `format=TEXT`.
        "\"https://example.invalid/audits.toml#x\"",
        "\"https://example.invalid/audits.toml?format=JSON\"",
        "\"https://example.invalid/audits.toml?format=TEXT&x=1\"",
        "\"https://example.invalid/audits.toml?x=1&format=TEXT\"",
        "\"https://example.invalid/audits.toml?format=TEXT?x\"",
        "\"https://example.invalid/audits.toml?format=text\"",
        "\"https://example.invalid/audits.toml?\"",
    ]
    .map(String::from)
    .into();
    // An `@` anywhere: an e-mail address in the path, or a user before the host.
    refused.push(format!(
        "\"https://example.invalid/{}/audits.toml\"",
        address()
    ));
    refused.push(format!("\"https://{}/audits.toml\"", address()));
    for value in &refused {
        assert!(
            !lock_problems(Workspace::Loom, &with(value)).is_empty(),
            "{value}"
        );
    }
}

#[test]
fn a_star_in_a_header_is_one_name_without_a_dot() {
    assert!(fits(
        "[[audits.*.audits.*]]",
        "[[audits.google.audits.loom]]"
    ));
    assert!(fits("[audits.*.audits]", "[audits.zcash.audits]"));
    assert!(fits("[[publisher.*]]", "[[publisher.loom]]"));
    for header in [
        "[[audits.google.audits.]]",
        "[[audits..audits.loom]]",
        "[[audits.google.x.audits.loom]]",
        "[[audits.google.audits.a.b]]",
        "[[audits.google.wildcard-audits.loom]]",
        "[audits.google.audits.loom]",
        "[[audits.google.audits.loom]] ",
    ] {
        assert!(!fits("[[audits.*.audits.*]]", header), "{header}");
    }
    assert!(!fits("[audits.*.audits]", "[audits.a.b.audits]"));
}

#[test]
fn a_plant_takes_out_every_table_its_header_matches() {
    let good = config(
        Workspace::Fuzz,
        &[("libfuzzer-sys", "0.4.13"), ("arbitrary", "1.4.2")],
    );
    let (text, found) = removed(&good, "[[exemptions.libfuzzer-sys]]");
    assert_eq!(found, 1);
    assert!(!text.contains("libfuzzer-sys"));
    assert!(text.contains("[[exemptions.arbitrary]]\nversion = \"1.4.2\""));
    let lock = format!(
        "{IMPORTS_LOCK}\n[[audits.google.audits.matchers]]\ncriteria = \"safe-to-run\"\nversion = \"0.2.0\"\n"
    );
    let (text, found) = removed(&lock, "[[audits.*.audits.matchers]]");
    assert_eq!(found, 2);
    assert!(!text.contains("matchers"));
    assert!(text.contains("[[publisher.loom]]"));
    assert!(header_matches(
        "[[audits.*.audits.matchers]]",
        "[[audits.zcash.audits.matchers]]"
    ));
    assert!(!header_matches(
        "[[audits.*.audits.matchers]]",
        "[[audits.zcash.audits.xmatchers]]"
    ));
    assert_eq!(removed(&good, "[[exemptions.none]]").1, 0);
}

#[test]
fn a_value_over_several_lines_is_one_value() {
    let read = tables(IMPORTS_LOCK);
    let audit = read
        .iter()
        .find(|(header, _)| header == "[[audits.mozilla.audits.matchers]]")
        .unwrap();
    let keys: Vec<&str> = audit.1.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        ["who", "criteria", "delta", "notes", "aggregated-from"]
    );
    assert_eq!(
        audit.1[0].1,
        "[\n    \"Planted Person\",\n    \"Another Person\",\n]"
    );
    assert_eq!(audit.1[3].1, "\"\"\"\nTwo lines\nof notes.\n\"\"\"");
}

#[test]
fn the_proposal_notes_each_exemption_once() {
    let regenerated = "[cargo-vet]\nversion = \"0.10\"\n\n[[exemptions.a]]\nversion = \"1.0.0\"\ncriteria = \"safe-to-run\"\n\n[[exemptions.b]]\nversion = \"2.0.0\"\ncriteria = \"safe-to-run\"\nnotes = \"kept\"\n\n[[exemptions.c]]\nversion = \"3.0.0\"\ncriteria = \"safe-to-run\"\n";
    let text = noted(regenerated);
    let note = format!("notes = \"{EXEMPTION_NOTE}\"\n");
    assert_eq!(text.matches(&note).count(), 2);
    assert!(text.contains(&format!(
        "version = \"1.0.0\"\ncriteria = \"safe-to-run\"\n{note}\n"
    )));
    assert!(text.contains("notes = \"kept\""));
    assert!(text.ends_with(&format!(
        "version = \"3.0.0\"\ncriteria = \"safe-to-run\"\n{note}"
    )));
    assert_eq!(noted(&text), text);
    let found: Vec<String> = exemptions(&text).into_iter().collect();
    assert_eq!(found, ["a 1.0.0", "b 2.0.0", "c 3.0.0"]);
}

/// Every crates.io package of a lock must be in the vetted graph. cargo-vet vets them whether or
/// not they are built, so item 212's `NEVER_BUILT` excuses none: one it lists, left unvetted, is
/// refused like any other.
#[test]
fn a_vetted_graph_must_hold_every_locked_package_from_crates_io() {
    let never: Vec<&str> = NEVER_BUILT
        .iter()
        .filter(|(workspace, _)| *workspace == Workspace::Loom)
        .map(|(_, package)| *package)
        .collect();
    assert!(!never.is_empty());
    let mut locked = vec![("loom", "0.7.2"), ("matchers", "0.2.0")];
    locked.extend(never.iter().map(|package| package.split_once(' ').unwrap()));
    let lock = cargo_lock(&locked);
    let mut all: BTreeSet<String> = ["loom 0.7.2", "matchers 0.2.0"].map(String::from).into();
    all.extend(never.iter().map(|package| package.to_string()));
    assert_eq!(unread(&lock, &all), Vec::<String>::new());
    let mut built_left_out = all.clone();
    built_left_out.remove("matchers 0.2.0");
    assert_eq!(
        unread(&lock, &built_left_out),
        ["matchers 0.2.0 is in the lock and was not vetted"]
    );
    let mut never_built_left_out = all.clone();
    never_built_left_out.remove(never[0]);
    assert_eq!(
        unread(&lock, &never_built_left_out),
        [format!("{} is in the lock and was not vetted", never[0])]
    );
}

#[test]
fn each_control_is_caught_only_by_what_it_expects() {
    for control in CONTROLS {
        let caught = match control.expect {
            Expect::Unvetted(krate) => {
                Verdict::Unvetted(vec![(krate.into(), vec![CRITERIA.into()])])
            }
            Expect::Error(words) => Verdict::Error(format!("outer; {words}")),
        };
        assert_eq!(missed(control, &caught), None, "{}", control.name);
        for blind in [
            Verdict::Vetted(BTreeSet::new()),
            Verdict::Unvetted(vec![("other 1.0.0".into(), vec![CRITERIA.into()])]),
            Verdict::Error("other".into()),
            Verdict::Violation(vec!["x:1.0.0".into()]),
        ] {
            assert!(missed(control, &blind).is_some(), "{}", control.name);
        }
    }
}

/// Each call of cargo-vet, as xtask builds it: the subcommand, a nested one included, before every
/// option. cargo-vet 0.10.3 refuses an option before a subcommand (`args_conflicts_with_subcommands`
/// in its `src/cli.rs`, line 21), as CI run 48026109140 showed. cargo-vet is never installed on the
/// development Mac (item 422 (2)), so this holds the lists; CI runs them.
#[test]
fn each_cargo_vet_call_names_its_subcommand_before_any_option() {
    let (manifest, store) = (Path::new("w/Cargo.toml"), Path::new("s"));
    let args = |command: Command| -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    };
    let places = ["--manifest-path", "w/Cargo.toml", "--store-path", "s"];
    let calls = [
        (
            args(vet(manifest, store, CHECK, CHECK_OPTIONS)),
            [
                &["vet", "check"][..],
                &places,
                &[
                    "--locked",
                    "--frozen",
                    "--no-minimize-exemptions",
                    "--output-format",
                    "json",
                ],
            ]
            .concat(),
        ),
        (
            args(vet(manifest, store, REGENERATE[0], &[])),
            [&["vet", "regenerate", "imports"][..], &places].concat(),
        ),
        (
            args(vet(manifest, store, REGENERATE[1], &[])),
            [&["vet", "regenerate", "exemptions"][..], &places].concat(),
        ),
        (
            args(vet(manifest, store, FMT, &[])),
            [&["vet", "fmt"][..], &places].concat(),
        ),
    ];
    for (built, want) in calls {
        assert_eq!(built, want);
    }
}

#[test]
fn the_run_refuses_outside_github_actions() {
    assert_eq!(guard(Some("true")), Ok(()));
    for value in [None, Some(""), Some("1"), Some("TRUE")] {
        assert!(guard(value).is_err(), "{value:?}");
    }
}

/// `check`'s gate holds the committed tree.
#[test]
fn the_tree_passes_the_vet_gate() {
    let tree = Tree::read(&crate::repo_root()).unwrap();
    assert_eq!(problems(&tree), Vec::<String>::new());
}

/// One change to the tree that the gate holds.
type Change = Box<dyn Fn(&mut Tree)>;

/// The gate's own controls: each change to the tree it holds is caught.
#[test]
fn the_vet_gate_catches_each_change() {
    let tree = Tree::read(&crate::repo_root()).unwrap();
    let fuzz = Workspace::ALL
        .iter()
        .position(|workspace| *workspace == Workspace::Fuzz)
        .unwrap();
    let config_at = |name: &str| {
        tree.store_folder
            .iter()
            .position(|(path, _)| path == name)
            .unwrap()
    };
    let list = config_at(LIST);
    let fuzz_config = config_at("supply-chain/fuzz/config.toml");
    let loom_imports = config_at("supply-chain/loom/imports.lock");
    let loom = Workspace::ALL
        .iter()
        .position(|workspace| *workspace == Workspace::Loom)
        .unwrap();
    let changes: Vec<(&str, Change)> = vec![
        (
            "the installer's version",
            Box::new(|t: &mut Tree| {
                t.installer = t.installer.replace("version=0.10.3", "version=0.10.2")
            }),
        ),
        (
            "the installer's digest",
            Box::new(|t: &mut Tree| {
                t.installer = t.installer.replace("digest=173c", "digest=073c")
            }),
        ),
        (
            "the provenance",
            Box::new(|t: &mut Tree| {
                t.provenance = t.provenance.replace("cargo-vet 0.10.3", "cargo-vet")
            }),
        ),
        (
            "the CI job's check",
            Box::new(|t: &mut Tree| {
                t.ci =
                    t.ci.replace("run: cargo --locked xtask vet\n", "run: true\n")
            }),
        ),
        (
            "the CI job's condition",
            Box::new(|t: &mut Tree| {
                t.ci = t.ci.replace(
                    "  audits:\n    name: audits (cargo-vet)\n    needs: changes\n    if:",
                    "  audits:\n    name: audits (cargo-vet)\n    needs: changes\n    if: false &&",
                )
            }),
        ),
        (
            "the proposal's condition",
            Box::new(|t: &mut Tree| {
                t.advisories = t
                    .advisories
                    .replace("if: ${{ github.event_name != 'pull_request' }}", "if: true")
            }),
        ),
        (
            "the notice's rows",
            Box::new(|t: &mut Tree| t.notice = t.notice.replace("| `zcash` |", "| zcash |")),
        ),
        (
            "a file more in the folder",
            Box::new(|t: &mut Tree| {
                t.store_folder
                    .push(("supply-chain/extra.toml".into(), String::new()))
            }),
        ),
        (
            "the list widened",
            Box::new(move |t: &mut Tree| {
                t.store_folder[list]
                    .1
                    .push_str("supply-chain/*/config.toml\tnotes\n")
            }),
        ),
        (
            "an address in a store's notes",
            Box::new(move |t: &mut Tree| {
                t.store_folder[fuzz_config]
                    .1
                    .push_str(&format!("\n# {}\n", address()))
            }),
        ),
        (
            "the site's list",
            Box::new(|t: &mut Tree| {
                t.published = t.published.replace(
                    "\"files\": [",
                    "\"files\": [\"supply-chain/fuzz/imports.lock\", ",
                )
            }),
        ),
        (
            "KV3's line",
            Box::new(|t: &mut Tree| {
                t.member = t.member.replace("intuence-crypto.workspace = true\n", "")
            }),
        ),
        (
            "KV5's import",
            Box::new(move |t: &mut Tree| {
                t.stores[fuzz].2[0] = removed(&t.stores[fuzz].2[0], "[imports.zcash]").0
            }),
        ),
        (
            "an audit in the system's name",
            Box::new(move |t: &mut Tree| {
                t.stores[fuzz].2[1].push_str(
                    "\n[[audits.loom]]\ncriteria = \"safe-to-run\"\nversion = \"0.7.2\"\n",
                )
            }),
        ),
        // Item 514 as clarified on 2026-12-08: an address in an imported note is still refused
        // (Q14-6), in a note of one line and in one of several.
        (
            "an address in an imported note of one line",
            Box::new(move |t: &mut Tree| {
                let lock = &mut t.store_folder[loom_imports].1;
                *lock = planted_in_note(lock, false, &address());
            }),
        ),
        (
            "an address in an imported note of several lines",
            Box::new(move |t: &mut Tree| {
                let lock = &mut t.store_folder[loom_imports].1;
                *lock = planted_in_note(lock, true, &address());
            }),
        ),
        // `aggregated-from` as cleared on 2026-12-08.
        (
            "an address in an aggregated-from",
            Box::new(move |t: &mut Tree| {
                t.stores[loom].2[2] = t.stores[loom].2[2].replacen(
                    "aggregated-from = \"https://",
                    &format!("aggregated-from = \"https://{}/", address()),
                    1,
                )
            }),
        ),
        (
            "an aggregated-from that is not https",
            Box::new(move |t: &mut Tree| {
                t.stores[loom].2[2] = t.stores[loom].2[2].replacen(
                    "aggregated-from = \"https://",
                    "aggregated-from = \"http://",
                    1,
                )
            }),
        ),
        (
            "an aggregated-from with another query",
            Box::new(move |t: &mut Tree| {
                t.stores[loom].2[2] =
                    t.stores[loom].2[2].replacen("?format=TEXT\"", "?format=TEXT&x=1\"", 1)
            }),
        ),
        (
            "an unknown key in an imported audit",
            Box::new(move |t: &mut Tree| {
                t.stores[loom].2[2] = t.stores[loom].2[2].replacen(
                    "\ncriteria = ",
                    "\nviolation = \"=0.1.0\"\ncriteria = ",
                    1,
                )
            }),
        ),
        // The base-version rule: an exemption moved to a version no imported delta starts at.
        (
            "an exemption at an older version no delta starts at",
            Box::new(move |t: &mut Tree| {
                t.stores[fuzz].2[0] = t.stores[fuzz].2[0].replace(
                    "[[exemptions.r-efi]]\nversion = \"5.2.0\"",
                    "[[exemptions.r-efi]]\nversion = \"5.1.0\"",
                )
            }),
        ),
    ];
    for (what, change) in changes {
        let mut changed = tree.clone();
        change(&mut changed);
        assert!(!problems(&changed).is_empty(), "{what}");
    }
}

/// `lock` with `planted` put at the start of its first note of several lines, or of one line.
fn planted_in_note(lock: &str, several: bool, planted: &str) -> String {
    let mut done = false;
    let mut out = String::new();
    for line in lock.split_inclusive('\n') {
        let opens_several = line == "notes = \"\"\"\n";
        let one_line = line.starts_with("notes = \"") && !line.starts_with("notes = \"\"\"");
        if !done && several && opens_several {
            out.push_str(line);
            out.push_str(planted);
            out.push('\n');
            done = true;
        } else if !done && !several && one_line {
            out.push_str("notes = \"");
            out.push_str(planted);
            out.push(' ');
            out.push_str(&line["notes = \"".len()..]);
            done = true;
        } else {
            out.push_str(line);
        }
    }
    assert!(done, "no note to plant in");
    out
}
