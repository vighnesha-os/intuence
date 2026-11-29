use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::*;

// ------------------------------------------------------------------ the list and check's steps

/// The list matches the test steps `check` runs in this tree, with the same tests: the gate's
/// comparison with `check`, on the real `main.rs`, without `cargo metadata`.
#[test]
fn the_list_matches_checks_test_steps() {
    let main = xtask_source("main.rs").unwrap();
    let ring = xtask_source("ring3.rs").unwrap();
    let consts = host_tools::string_consts(&[&main, &ring]);
    let steps = check_steps(&main, &consts, &check_lists()).unwrap();
    let places = places();
    let names: Vec<String> = places.iter().map(|(p, _)| (*p).to_string()).collect();
    assert_eq!(problems(&places, &names, &steps), Vec::<String>::new());
    // The kernel's doctests are a step of their own, which coverage does not run.
    assert!(steps.contains(&Step {
        package: KERNEL_PACKAGE.to_string(),
        tests: None
    }));
    // Every library the kernel and the loader embed is covered, as check tests each.
    for library in FREESTANDING_LIBS {
        assert!(
            places.contains(&(*library, Place::Covered(Tests::All))),
            "{library}"
        );
    }
}

#[test]
fn the_ring3_crates_are_placed_as_not_covered_and_rt_mem_as_covered() {
    let places = places();
    for package in ring3::CRATES {
        let place = places
            .iter()
            .find(|(p, _)| p == package)
            .map(|(_, place)| *place);
        if *package == ring3::MEM_PACKAGE {
            assert_eq!(place, Some(Place::Covered(Tests::All)));
        } else {
            assert_eq!(place, Some(Place::NotCovered(RING3)), "{package}");
        }
    }
}

/// A `main.rs` in small: steps written each way `check` writes them, and steps that are not
/// read.
const CHECK_FIXTURE: &str = r#"
const A_PACKAGE: &str = "a";
const LIBS: &[&str] = &["l1", "l2"];
fn check() -> Result {
    let steps: &[&[&str]] = &[
        &["clippy", "--package", A_PACKAGE],
        &["test", "--package", "lit"],
        &["test", "--package", A_PACKAGE, "--lib"],
    ];
    for &package in LIBS {
        run_step(cargo().args(["clippy", "--package", package]))?;
        run_step(cargo().args(["test", "--package", package]))?;
    }
    run_step(cargo().args(["test", "--package", ring3::MEM, "--doc"]))?;
    run_step(cargo().args(["test", "--release", "--package", "rel", "--lib"]))?;
    Ok(())
}
fn other() {
    run_step(cargo().args(["test", "--package", "outside"]));
}
"#;

fn fixture_consts() -> BTreeMap<String, String> {
    host_tools::string_consts(&[CHECK_FIXTURE, "const MEM: &str = \"mem\";"])
}

fn step(package: &str, tests: Option<Tests>) -> Step {
    Step {
        package: package.to_string(),
        tests,
    }
}

#[test]
fn checks_steps_are_read_from_literals_constants_paths_and_loops() {
    let lists: BTreeMap<&str, &[&str]> = BTreeMap::from([("LIBS", &["l1", "l2"][..])]);
    let steps = check_steps(CHECK_FIXTURE, &fixture_consts(), &lists).unwrap();
    assert_eq!(
        steps,
        vec![
            step("lit", Some(Tests::All)),
            step("a", Some(Tests::Lib)),
            step("l1", Some(Tests::All)),
            step("l2", Some(Tests::All)),
            step("mem", None),
        ]
    );
}

#[test]
fn a_loop_over_a_list_coverage_does_not_read_stops_the_gate() {
    let error = check_steps(CHECK_FIXTURE, &fixture_consts(), &BTreeMap::new()).unwrap_err();
    assert!(
        error.contains("`LIBS`, a list coverage does not read"),
        "{error}"
    );
}

#[test]
fn a_package_that_is_neither_a_constant_nor_a_loops_variable_stops_the_gate() {
    let source = r#"fn check() { run_step(cargo().args(["test", "--package", unknown])); }"#;
    let error = check_steps(source, &BTreeMap::new(), &BTreeMap::new()).unwrap_err();
    assert!(error.contains("`unknown`"), "{error}");
}

#[test]
fn a_source_without_fn_check_stops_the_gate() {
    assert!(check_steps("fn other() {}", &BTreeMap::new(), &BTreeMap::new()).is_err());
}

// ------------------------------------------------------------------ the gate

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn a_placed_and_tested_workspace_passes() {
    let places = [
        ("a", Place::Covered(Tests::All)),
        ("k", Place::Covered(Tests::Lib)),
        ("r", Place::NotCovered("ring 3")),
    ];
    let steps = [
        step("a", Some(Tests::All)),
        step("k", Some(Tests::Lib)),
        step("k", None),
    ];
    assert_eq!(
        problems(&places, &names(&["a", "k", "r"]), &steps),
        Vec::<String>::new()
    );
}

/// KC5's test: a member that is not placed stops the gate.
#[test]
fn a_member_that_is_not_placed_stops_the_gate() {
    let places = [("a", Place::Covered(Tests::All))];
    let steps = [step("a", Some(Tests::All))];
    let found = problems(&places, &names(&["a", "new"]), &steps);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`new` is not placed"), "{found:?}");
}

#[test]
fn each_wrong_placing_is_refused() {
    let steps = [
        step("a", Some(Tests::All)),
        step("b", Some(Tests::Lib)),
        step("c", Some(Tests::All)),
    ];
    let places = [
        ("a", Place::Covered(Tests::All)),
        ("a", Place::Covered(Tests::All)),
        ("b", Place::Covered(Tests::All)),
        ("c", Place::NotCovered("why")),
        ("d", Place::Covered(Tests::All)),
        ("e", Place::NotCovered(" ")),
        ("gone", Place::NotCovered("why")),
    ];
    let found = problems(&places, &names(&["a", "b", "c", "d", "e"]), &steps);
    let expect = [
        "`a` is placed twice",
        "`e` is not covered, and no reason is given",
        "`gone` is placed but is not a workspace member",
        "check tests `b` with `--lib`, and coverage with `--tests`",
        "check tests `c` on the host, and coverage says it is not covered",
        "coverage covers `d`, which check does not test",
    ];
    for text in expect {
        assert!(found.iter().any(|p| p.contains(text)), "{text}: {found:?}");
    }
    assert_eq!(found.len(), expect.len(), "{found:?}");
}

#[test]
fn a_doctest_step_alone_does_not_make_a_package_tested() {
    let places = [("k", Place::Covered(Tests::Lib))];
    let found = problems(&places, &names(&["k"]), &[step("k", None)]);
    assert!(
        found.iter().any(|p| p.contains("check does not test")),
        "{found:?}"
    );
}

#[test]
fn members_are_read_from_cargo_metadata() {
    let metadata = r#"{"packages":[{"name":"a","manifest_path":"/w/a/Cargo.toml"},{"name":"b","manifest_path":"/w/a/b/Cargo.toml"}],"version":1}"#;
    assert_eq!(
        members(metadata).unwrap(),
        vec![
            ("a".to_string(), PathBuf::from("/w/a")),
            ("b".to_string(), PathBuf::from("/w/a/b"))
        ]
    );
    assert!(members(r#"{"packages":[{"name":"a"}]}"#).is_err());
    assert!(members("not json").is_err());
}

// ------------------------------------------------------------------ the commands

fn arguments(command: &Command) -> Vec<String> {
    command
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn environment(command: &Command) -> BTreeMap<String, Option<String>> {
    command
        .get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect()
}

/// KC6's test.
#[test]
fn the_flag_is_on_cargos_command_line_and_not_in_the_environment() {
    for profiles in [None, Some(Path::new("/p/a"))] {
        let command = test_command(
            "a",
            Tests::All,
            "x86_64-unknown-linux-gnu",
            Path::new("/b"),
            profiles,
        );
        let args = arguments(&command);
        let at = args.iter().position(|a| a == "--config").unwrap();
        assert_eq!(
            args[at + 1],
            r#"target.x86_64-unknown-linux-gnu.rustflags=["-C", "instrument-coverage"]"#
        );
        for (name, _) in environment(&command) {
            assert!(
                !name.contains("RUSTFLAGS") && !name.starts_with("RUSTC"),
                "{name}"
            );
        }
    }
}

/// KC7's test.
#[test]
fn the_tests_are_built_for_the_hosts_triple_named() {
    let command = test_command(
        "k",
        Tests::Lib,
        "aarch64-apple-darwin",
        Path::new("/b"),
        None,
    );
    let args = arguments(&command);
    assert_eq!(
        args[..8],
        [
            "test",
            "--package",
            "k",
            "--lib",
            "--target",
            "aarch64-apple-darwin",
            "--target-dir",
            "/b"
        ]
    );
    assert!(args.ends_with(&[
        "--no-run".to_string(),
        "--message-format=json-render-diagnostics".to_string()
    ]));
    assert!(!environment(&command).contains_key("LLVM_PROFILE_FILE"));
}

/// KC1's test.
#[test]
fn each_process_writes_a_profile_of_its_own() {
    let command = test_command(
        "a",
        Tests::All,
        "h",
        Path::new("/b"),
        Some(Path::new("/p/a")),
    );
    assert!(arguments(&command).contains(&"--no-fail-fast".to_string()));
    let file = environment(&command)
        .get("LLVM_PROFILE_FILE")
        .cloned()
        .flatten()
        .unwrap();
    assert_eq!(Path::new(&file).parent(), Some(Path::new("/p/a")));
    let name = Path::new(&file)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap();
    assert!(
        name.contains("%p") && name.contains("%m") && name.ends_with(".profraw"),
        "{name}"
    );
}

#[test]
fn the_programs_are_the_artifacts_with_an_executable_build_scripts_apart() {
    let stdout = concat!(
        r#"{"reason":"compiler-artifact","target":{"kind":["lib"],"name":"a"},"profile":{"test":false},"executable":null}"#,
        "\n",
        r#"{"reason":"compiler-artifact","target":{"kind":["lib"],"name":"a"},"profile":{"test":true},"executable":"/b/h/debug/deps/a-1"}"#,
        "\n",
        r#"{"reason":"compiler-artifact","target":{"kind":["bin"],"name":"a"},"profile":{"test":false},"executable":"/b/h/debug/a"}"#,
        "\n",
        r#"{"reason":"compiler-artifact","target":{"kind":["custom-build"],"name":"build-script-build"},"profile":{"test":false},"executable":"/b/debug/build/a-2/build-script-build"}"#,
        "\n",
        r#"{"reason":"compiler-message","message":{"level":"warning"}}"#,
        "\n",
        r#"{"reason":"build-finished","success":true}"#,
        "\n",
    );
    assert_eq!(
        executables(stdout).unwrap(),
        vec![
            PathBuf::from("/b/h/debug/a"),
            PathBuf::from("/b/h/debug/deps/a-1")
        ]
    );
    assert!(executables("Compiling a\n").is_err());
}

/// KC3's test.
#[test]
fn a_crates_own_figure_reads_its_own_programs_and_profiles() {
    let programs: BTreeMap<&str, Vec<PathBuf>> = BTreeMap::from([
        ("a", vec![PathBuf::from("/b/a-1"), PathBuf::from("/b/a-2")]),
        ("b", vec![PathBuf::from("/b/b-1")]),
    ]);
    assert_eq!(
        programs_of(&programs, Some("a")),
        vec![PathBuf::from("/b/a-1"), PathBuf::from("/b/a-2")]
    );
    assert_eq!(programs_of(&programs, Some("c")), Vec::<PathBuf>::new());
    assert_eq!(programs_of(&programs, None).len(), 3);
    assert_eq!(
        profiles_of(Path::new("/p"), Some("a")),
        PathBuf::from("/p/a")
    );
    assert_eq!(profiles_of(Path::new("/p"), None), PathBuf::from("/p"));
    // The test run writes where the own figure reads.
    let run = test_command(
        "a",
        Tests::All,
        "h",
        Path::new("/b"),
        Some(&profiles_of(Path::new("/p"), Some("a"))),
    );
    let file = environment(&run)
        .get("LLVM_PROFILE_FILE")
        .cloned()
        .flatten()
        .unwrap();
    assert!(Path::new(&file).starts_with("/p/a"), "{file}");
}

// ------------------------------------------------------------------ lcov

const LCOV: &str = "\
SF:/w/a/src/lib.rs
FN:3,_RNvCs_a_f
FN:9,_RNvCs_a_g
FNDA:2,_RNvCs_a_f
FNDA:0,_RNvCs_a_g
FNF:2
FNH:1
DA:3,2
DA:4,1
DA:9,0
DA:10,0
BRF:0
BRH:0
LF:4
LH:2
end_of_record
SF:/w/a/src/other.rs
DA:1,1
end_of_record
";

#[test]
fn lcov_records_are_read() {
    let records = read_lcov(LCOV).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].file, PathBuf::from("/w/a/src/lib.rs"));
    assert_eq!(
        records[0].lines,
        BTreeMap::from([(3, 2), (4, 1), (9, 0), (10, 0)])
    );
    assert_eq!(
        records[0].functions,
        BTreeMap::from([
            ("_RNvCs_a_f".to_string(), (3, 2)),
            ("_RNvCs_a_g".to_string(), (9, 0))
        ])
    );
    assert!(records[0].text.starts_with("SF:/w/a/src/lib.rs\n"));
    assert!(records[0].text.ends_with("end_of_record\n"));
    assert_eq!(
        records[1].text,
        "SF:/w/a/src/other.rs\nDA:1,1\nend_of_record\n"
    );
}

#[test]
fn an_lcov_text_this_does_not_read_is_refused() {
    for text in [
        "DA:1,1\n",
        "SF:a\nXY:1\nend_of_record\n",
        "SF:a\nDA:1,many\nend_of_record\n",
        "SF:a\nFNDA:1,f\nend_of_record\n",
        "SF:a\nDA:1,1\n",
        "SF:a\nSF:b\nend_of_record\n",
        "SF:a\nFN:x,f\nend_of_record\n",
    ] {
        assert!(read_lcov(text).is_err(), "{text:?}");
    }
}

fn no_test_code(_: &Path) -> TestCode {
    TestCode::Lines(Vec::new())
}

/// KC4's test.
#[test]
fn a_line_that_ran_once_is_covered() {
    let records = read_lcov(LCOV).unwrap();
    let first = [&records[0]];
    let figure = figure(&first, &mut no_test_code);
    assert_eq!(
        figure.lines,
        Count {
            covered: 2,
            counted: 4
        }
    );
    assert_eq!(
        figure.functions,
        Count {
            covered: 1,
            counted: 2
        }
    );
    assert_eq!(figure.left_out, 0);
}

/// KC2's test.
#[test]
fn test_code_is_left_out_and_counted_apart() {
    let records = read_lcov(LCOV).unwrap();
    let all: Vec<&Record> = records.iter().collect();
    let mut test = |file: &Path| {
        if file.ends_with("other.rs") {
            TestCode::File
        } else {
            TestCode::Lines(vec![(9, 10)])
        }
    };
    let figure = figure(&all, &mut test);
    assert_eq!(
        figure.lines,
        Count {
            covered: 2,
            counted: 2
        }
    );
    assert_eq!(
        figure.functions,
        Count {
            covered: 1,
            counted: 1
        }
    );
    assert_eq!(figure.left_out, 3);
}

#[test]
fn a_file_in_two_records_and_a_function_in_two_instantiations_count_once() {
    let text = "\
SF:/w/a/src/lib.rs
FN:5,_RINvCs_a_gen_j
FN:5,_RINvCs_a_gen_m
FNDA:0,_RINvCs_a_gen_j
FNDA:3,_RINvCs_a_gen_m
DA:5,0
DA:6,0
end_of_record
SF:/w/a/src/lib.rs
DA:5,3
DA:6,0
end_of_record
";
    let records = read_lcov(text).unwrap();
    let all: Vec<&Record> = records.iter().collect();
    let figure = figure(&all, &mut no_test_code);
    assert_eq!(
        figure.lines,
        Count {
            covered: 1,
            counted: 2
        }
    );
    assert_eq!(
        figure.functions,
        Count {
            covered: 1,
            counted: 1
        }
    );
}

// ------------------------------------------------------------------ test code

#[test]
fn test_files_are_known_by_their_names() {
    for (path, test) in [
        ("src/tests.rs", true),
        ("src/foo/tests.rs", true),
        ("tests/round_trip.rs", true),
        ("src/tests/load.rs", true),
        ("src/lib.rs", false),
        ("src/testsuite.rs", false),
        ("src/attests/x.rs", false),
        ("src/main.rs", false),
    ] {
        assert_eq!(is_test_file(Path::new(path)), test, "{path}");
    }
}

const SOURCE: &str = r##"fn real() {}
#[cfg(test)]
mod tests {
    fn s() { let _ = "}"; let _ = '}'; /* } */ let _ = r#"}"#; }
}
fn after() {}
#[cfg(test)]
fn helper() {}
#[cfg(test)]
mod tests;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
#[path = "elsewhere.rs"]
mod tests;
fn last() {}
"##;

#[test]
fn cfg_test_items_are_test_code_whatever_their_braces_hide() {
    let code = TestCode::Lines(test_lines(SOURCE));
    let held: Vec<usize> = (1..=16).filter(|&line| code.holds(line)).collect();
    assert_eq!(held, vec![2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
}

#[test]
fn a_path_is_normalized_by_its_text() {
    assert_eq!(
        normalize(Path::new(
            "/w/framekernel/src/../../developer-tools/xtask/src/./disk.rs"
        )),
        PathBuf::from("/w/developer-tools/xtask/src/disk.rs")
    );
    assert_eq!(normalize(Path::new("a/../../b")), PathBuf::from("../b"));
}

#[test]
fn declarations_carry_their_path_and_their_inline_modules() {
    let source = r#"
mod plain;
#[cfg(test)]
#[path = "../shared.rs"]
pub(crate) mod shared;
pub mod outer {
    #[allow(dead_code)]
    pub mod inner;
    mod body { fn f() {} }
}
macro_rules! m { ($n:ident) => { mod $n; } }
mod after;
"#;
    let found: Vec<(String, Option<String>, Vec<String>)> = declarations(&lex::tokens(source))
        .into_iter()
        .map(|d| (d.name, d.path, d.inside))
        .collect();
    assert_eq!(
        found,
        vec![
            ("plain".to_string(), None, vec![]),
            (
                "shared".to_string(),
                Some("../shared.rs".to_string()),
                vec![]
            ),
            ("inner".to_string(), None, vec!["outer".to_string()]),
            ("after".to_string(), None, vec![]),
        ]
    );
}

#[test]
fn a_declared_file_is_found_as_rustc_finds_it() {
    let declaration = |name: &str, path: Option<&str>, inside: &[&str]| Declaration {
        name: name.to_string(),
        path: path.map(str::to_string),
        inside: inside.iter().map(|s| (*s).to_string()).collect(),
        at: 0,
    };
    let flat = |p: &Path| !p.ends_with("mod.rs");
    let nested = |p: &Path| p.ends_with("mod.rs");
    let lib = Path::new("/w/a/src/lib.rs");
    let leaf = Path::new("/w/a/src/foo.rs");
    assert_eq!(
        declared_file(lib, true, &declaration("x", None, &[]), &flat),
        PathBuf::from("/w/a/src/x.rs")
    );
    assert_eq!(
        declared_file(lib, true, &declaration("x", None, &[]), &nested),
        PathBuf::from("/w/a/src/x/mod.rs")
    );
    assert_eq!(
        declared_file(leaf, false, &declaration("x", None, &[]), &flat),
        PathBuf::from("/w/a/src/foo/x.rs")
    );
    assert_eq!(
        declared_file(lib, true, &declaration("x", None, &["m"]), &flat),
        PathBuf::from("/w/a/src/m/x.rs")
    );
    assert_eq!(
        declared_file(
            leaf,
            false,
            &declaration("x", Some("../../b/src/s.rs"), &[]),
            &flat
        ),
        PathBuf::from("/w/b/src/s.rs")
    );
    assert_eq!(
        declared_file(leaf, false, &declaration("x", Some("s.rs"), &["m"]), &flat),
        PathBuf::from("/w/a/src/foo/m/s.rs")
    );
}

/// KC8's test, KC9's and KC12's: a file is test code only when no path reaches it as code,
/// whichever path the walk takes first.
#[test]
fn a_file_is_test_code_only_when_no_path_reaches_it_as_code() {
    let files: BTreeMap<&str, &str> = BTreeMap::from([
        (
            "/w/a/src/lib.rs",
            "mod real;\n#[cfg(test)]\nmod testing;\n#[cfg(test)]\nmod tests;\n#[cfg(test)]\n#[path = \"../../b/src/shared.rs\"]\nmod shared;\npub mod inline { pub mod deep; }\n#[cfg(test)]\nmod t { mod inner; }\n",
        ),
        ("/w/a/src/real.rs", "pub fn f() {}\n"),
        ("/w/a/src/testing.rs", "pub fn h() {}\n"),
        ("/w/a/src/tests.rs", "mod load;\n"),
        ("/w/a/src/tests/load.rs", "fn l() {}\n"),
        ("/w/a/src/inline/deep.rs", "fn d() {}\n"),
        ("/w/a/src/t/inner.rs", "fn i() {}\n"),
        ("/w/a/tests/it.rs", "mod helper;\n"),
        ("/w/a/tests/helper.rs", "fn x() {}\n"),
        ("/w/b/src/lib.rs", "pub(crate) mod shared;\n"),
        ("/w/b/src/shared.rs", "pub fn s() {}\n"),
    ]);
    let read = |p: &Path| {
        p.to_str()
            .and_then(|p| files.get(p))
            .map(|s| (*s).to_string())
    };
    // The walk pops its last root first. In the first order it takes `a`'s test-only path to
    // `shared.rs` before `b`'s path as code; in the second, `b`'s first.
    let b = (PathBuf::from("/w/b/src/lib.rs"), false);
    let a = (PathBuf::from("/w/a/src/lib.rs"), false);
    let it = (PathBuf::from("/w/a/tests/it.rs"), true);
    let expect = [
        ("/w/a/src/lib.rs", Reach::Code),
        ("/w/a/src/real.rs", Reach::Code),
        ("/w/a/src/testing.rs", Reach::Test),
        ("/w/a/src/tests.rs", Reach::Test),
        ("/w/a/src/tests/load.rs", Reach::Test),
        ("/w/a/src/inline/deep.rs", Reach::Code),
        ("/w/a/src/t/inner.rs", Reach::Test),
        ("/w/a/tests/it.rs", Reach::Test),
        ("/w/a/tests/helper.rs", Reach::Test),
        ("/w/b/src/lib.rs", Reach::Code),
        ("/w/b/src/shared.rs", Reach::Code),
    ];
    for roots in [[b.clone(), a.clone(), it.clone()], [a, b, it]] {
        let reached = reach(&roots, &read);
        for (file, how) in expect {
            assert_eq!(
                reached.get(Path::new(file)),
                Some(&how),
                "{file}, {roots:?}"
            );
        }
        assert_eq!(reached.len(), expect.len());
    }
}

#[test]
fn targets_are_read_with_whether_each_is_a_test() {
    let metadata = r#"{"packages":[{"name":"a","manifest_path":"/w/a/Cargo.toml","targets":[
        {"kind":["lib"],"src_path":"/w/a/src/lib.rs"},
        {"kind":["bin"],"src_path":"/w/a/src/main.rs"},
        {"kind":["custom-build"],"src_path":"/w/a/build.rs"},
        {"kind":["test"],"src_path":"/w/a/tests/it.rs"},
        {"kind":["bench"],"src_path":"/w/a/benches/b.rs"}]}]}"#;
    assert_eq!(
        targets(metadata).unwrap(),
        vec![
            (PathBuf::from("/w/a/src/lib.rs"), false),
            (PathBuf::from("/w/a/src/main.rs"), false),
            (PathBuf::from("/w/a/build.rs"), false),
            (PathBuf::from("/w/a/tests/it.rs"), true),
            (PathBuf::from("/w/a/benches/b.rs"), true),
        ]
    );
    assert!(targets(r#"{"packages":[{"name":"a","targets":[{"kind":["lib"]}]}]}"#).is_err());
}

/// The real tree: test modules in files of their own are test code, and a file another
/// package reaches as code stays code.
#[test]
fn the_trees_test_modules_are_test_code_and_shared_code_is_code() {
    let root = repo_root();
    let manifest = |dir: &str, roots: &[(&str, bool)]| -> Vec<(PathBuf, bool)> {
        roots
            .iter()
            .map(|(r, t)| (root.join(dir).join(r), *t))
            .collect()
    };
    let mut roots = manifest("runtime/onbf/merkle", &[("src/lib.rs", false)]);
    roots.extend(manifest("runtime/version", &[("src/lib.rs", false)]));
    roots.extend(manifest("developer-tools/xtask", &[("src/main.rs", false)]));
    let reached = reach(&roots, &|p: &Path| std::fs::read_to_string(p).ok());
    let how = |file: &str| reached.get(&normalize(&root.join(file))).copied();
    assert_eq!(
        how("runtime/onbf/merkle/src/tests_soak.rs"),
        Some(Reach::Test)
    );
    assert_eq!(how("runtime/onbf/format/src/testing.rs"), Some(Reach::Test));
    assert_eq!(how("runtime/version/manifest.rs"), Some(Reach::Code));
    assert_eq!(
        how("developer-tools/xtask/src/coverage/tests.rs"),
        Some(Reach::Test)
    );
    assert_eq!(
        how("developer-tools/xtask/src/coverage.rs"),
        Some(Reach::Code)
    );
}

#[test]
fn a_file_belongs_to_the_deepest_package_that_holds_it() {
    let directories = vec![
        ("k".to_string(), PathBuf::from("/w/k")),
        ("f".to_string(), PathBuf::from("/w/k/f")),
        ("s".to_string(), PathBuf::from("/w/k/f/s")),
    ];
    let name = |file: &str| owner(Path::new(file), &directories).map(|(n, _)| n);
    assert_eq!(name("/w/k/src/main.rs"), Some("k"));
    assert_eq!(name("/w/k/f/src/a.rs"), Some("f"));
    assert_eq!(name("/w/k/f/s/src/b.rs"), Some("s"));
    assert_eq!(name("/w/other/x.rs"), None);
    assert_eq!(name("/rustc/abc/library/core/src/lib.rs"), None);
}

// ------------------------------------------------------------------ the report

fn figure_of(lines: (usize, usize), functions: (usize, usize), left_out: usize) -> Figure {
    Figure {
        lines: Count {
            covered: lines.0,
            counted: lines.1,
        },
        functions: Count {
            covered: functions.0,
            counted: functions.1,
        },
        left_out,
    }
}

fn rows() -> Vec<Row> {
    vec![
        Row {
            package: "a".into(),
            own: Some(figure_of((3, 4), (1, 2), 5)),
            all: Some(figure_of((4, 4), (2, 2), 5)),
        },
        Row {
            package: "b".into(),
            own: None,
            all: Some(figure_of((0, 0), (0, 0), 0)),
        },
    ]
}

#[test]
fn the_report_is_a_table_of_figures_byte_for_byte() {
    let text = report(&rows(), &[], &[], "`c0ffee`", "x86_64-unknown-linux-gnu");
    let expect = concat!(
        "**Every build, test and tool step passed.**\n",
        "\n",
        "What the host tests cover, crate by crate, at `c0ffee` on `x86_64-unknown-linux-gnu` (`cargo xtask coverage`, TASKS item 161). ",
        "Lines and functions, from stable `-C instrument-coverage`, by each crate's own tests and by all the host tests, ",
        "with test code left out (the last column counts its instrumented lines in each crate's own test build). ",
        "Branches are not measured: stable Rust 1.100.0 has no branch counters. ",
        "Only code compiled for this host counts. No figure fails anything.\n",
        "\n",
        "| Crate | Lines, own tests | Functions, own tests | Lines, all host tests | Functions, all host tests | Test lines left out |\n",
        "|---|---|---|---|---|---|\n",
        "| `a` | 75.0% (3 of 4) | 50.0% (1 of 2) | 100.0% (4 of 4) | 100.0% (2 of 2) | 5 |\n",
        "| `b` | — | — | no code | no code | 0 |\n",
        "| **All 2 crates** | 75.0% (3 of 4) | 50.0% (1 of 2) | 100.0% (4 of 4) | 100.0% (2 of 2) | 5 |\n",
        "\n",
        "— : not measured (no test program, or a step failed).\n",
    );
    assert_eq!(text, expect);
}

#[test]
fn the_reports_first_line_says_plainly_what_failed() {
    let failures = ["`a` (its tests)".to_string(), "`b` (its build)".to_string()];
    let text = report(&rows(), &failures, &[], "`c0ffee`", "h");
    assert_eq!(
        text.lines().next(),
        Some(
            "**A build, a test or a tool step failed: `a` (its tests), `b` (its build).** The figures count only what ran."
        )
    );
}

#[test]
fn the_report_carries_the_notes_at_its_end() {
    let notes = ["`src/lib.rs` declares the test module `x`".to_string()];
    let text = report(&rows(), &[], &notes, "c", "h");
    assert!(
        text.ends_with("\n`src/lib.rs` declares the test module `x`\n"),
        "{text}"
    );
}

#[test]
fn a_percentage_is_rounded_to_a_tenth() {
    assert_eq!(
        Count {
            covered: 1,
            counted: 3
        }
        .cell(),
        "33.3% (1 of 3)"
    );
    assert_eq!(
        Count {
            covered: 2,
            counted: 3
        }
        .cell(),
        "66.7% (2 of 3)"
    );
    assert_eq!(
        Count {
            covered: 1999,
            counted: 2000
        }
        .cell(),
        "99.9% (1999 of 2000)"
    );
    assert_eq!(
        Count {
            covered: 2000,
            counted: 2000
        }
        .cell(),
        "100.0% (2000 of 2000)"
    );
    assert_eq!(
        Count {
            covered: 1,
            counted: 3000
        }
        .cell(),
        "0.1% (1 of 3000)"
    );
    assert_eq!(
        Count {
            covered: 0,
            counted: 7
        }
        .cell(),
        "0.0% (0 of 7)"
    );
    assert_eq!(
        Count {
            covered: 0,
            counted: 0
        }
        .cell(),
        "no code"
    );
}

// ------------------------------------------------------------------ the review's answers

fn predicate(text: &str) -> bool {
    requires_test(&lex::tokens(text))
}

/// KC10's test.
#[test]
fn a_cfg_requires_test_when_test_must_hold() {
    for (text, test) in [
        ("test", true),
        ("all(test, not(loom))", true),
        ("all(not(loom), test)", true),
        ("all(x, all(test, y))", true),
        ("any(test, test)", true),
        ("any(test, origin_bench)", false),
        ("not(test)", false),
        ("all(not(test), loom)", false),
        ("loom", false),
        ("all()", false),
        ("any()", false),
        ("feature = \"test\"", false),
    ] {
        assert_eq!(predicate(text), test, "{text}");
    }
}

#[test]
fn test_spans_take_every_predicate_that_requires_test_and_end_with_their_item() {
    let source = r#"fn a() {}
#[cfg(all(test, not(loom)))]
mod tests {
    fn t() {}
}
#[cfg(any(test, origin_bench))]
fn shared() {}
#[cfg(not(test))]
fn real() {}
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn helper<A, B>(a: A, b: B) -> Result<(), (A, B)> {
    Err((a, b))
}
struct S {
    a: u8,
    #[cfg(test)]
    b: u8,
    c: u8,
}
fn z() {}
"#;
    let code = TestCode::Lines(test_lines(source));
    let held: Vec<usize> = (1..=21).filter(|&line| code.holds(line)).collect();
    assert_eq!(held, vec![2, 3, 4, 5, 10, 11, 12, 13, 14, 17, 18]);
}

#[test]
fn an_inner_cfg_test_makes_the_whole_file_test_code() {
    let source =
        "//! A module of tests.\n#![cfg(all(test, not(loom)))]\nuse super::*;\nfn t() {}\n";
    let code = TestCode::Lines(test_lines(source));
    assert!((2..=4).all(|line| code.holds(line)));
}

/// KC11's test.
#[test]
fn a_files_test_code_is_decided_by_its_reach_then_its_name() {
    let source = "fn a() {}\n#[cfg(test)]\nfn t() {}\n";
    let lines = TestCode::Lines(vec![(2, 3)]);
    assert_eq!(
        test_code_of(Some(Reach::Test), false, Some(source)),
        TestCode::File
    );
    assert_eq!(test_code_of(Some(Reach::Code), true, Some(source)), lines);
    assert_eq!(test_code_of(None, true, Some(source)), TestCode::File);
    assert_eq!(test_code_of(None, false, Some(source)), lines);
    assert_eq!(
        test_code_of(Some(Reach::Code), false, None),
        TestCode::Lines(Vec::new())
    );
}

/// KC13's test.
#[test]
fn a_test_step_with_an_argument_coverage_does_not_reproduce_stops_the_gate() {
    let lists = BTreeMap::new();
    for (source, says) in [
        (
            r#"fn check() { x(["test", "--package", "a", "--features", "f"]); }"#,
            "the argument `--features`",
        ),
        (
            r#"fn check() { x(["test", "--package", "a", "tests::one"]); }"#,
            "the argument `tests::one`",
        ),
        (
            r#"fn check() { x(["test", "--package", "a", FLAG]); }"#,
            "the argument this cannot read",
        ),
        (
            r#"fn check() { x(["test", "-p", "a"]); }"#,
            "after `test` it takes `--package`",
        ),
        (
            r#"fn check() { x(["test", "--locked", "--package", "a"]); }"#,
            "after `test` it takes `--package`",
        ),
    ] {
        let error = check_steps(source, &BTreeMap::new(), &lists).unwrap_err();
        assert!(error.contains(says), "{source}: {error}");
    }
    // A const holding `--lib`, a trailing comma, and a release-only run with a filter, which is
    // not read.
    let consts = BTreeMap::from([("LIB".to_string(), "--lib".to_string())]);
    let source = r#"fn check() {
        x(["test", "--package", "a", LIB,]);
        x(["test", "--release", "--package", "b", "--lib", "proof::"]);
    }"#;
    assert_eq!(
        check_steps(source, &consts, &lists).unwrap(),
        vec![step("a", Some(Tests::Lib))]
    );
}
