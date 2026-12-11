use super::*;

/// The pages as `docs/design/ALPHA_SCREENS.md` shows them: on QEMU's software processor, what is different under
/// KVM, and what is different where a failure is not expected. `cargo xtask limits-gate` holds the files to the
/// document: compiled in from there, a change to the document alone would change this crate's tests, and a change
/// to documents alone runs no other job than `check` (TASKS item 229).
const FIRST: &str = include_str!("first.txt");
const FIRST_KVM: &str = include_str!("first-kvm.txt");
const LAST: &str = include_str!("last.txt");
const LAST_KVM: &str = include_str!("last-kvm.txt");
const LAST_REPORT: &str = include_str!("last-report.txt");

/// The count of checks that the documents and this file's texts were written at.
const WRITTEN_AT: usize = 84;

/// `page` as the document shows it, with the number that grows with the kernel. "83 of 84" keeps the 1 that did not
/// pass, whatever the count, and is read first: "83 of 84 checks" holds "84 checks" too (TASKS item 253, a correction).
fn shown(page: &str) -> String {
    let total = Proof::ALL.len();
    let of = format!(" of {WRITTEN_AT}");
    let mut shown = String::new();
    let mut rest = page;
    while let Some(at) = rest.find(&of) {
        let before = rest[..at].trim_end_matches(|c: char| c.is_ascii_digit());
        let passed: usize = rest[before.len()..at]
            .parse()
            .expect("a number before \"of\"");
        shown += before;
        shown += &format!("{} of {total}", total - (WRITTEN_AT - passed));
        rest = &rest[at + of.len()..];
    }
    shown += rest;
    shown.replace(&format!("{WRITTEN_AT} checks"), &format!("{total} checks"))
}

/// QEMU's software processor, as the kernel knows it at the end.
const SOFTWARE: Known = Known {
    host: Host::Software,
    controls: Controls::None,
    filter: Filter::Otherwise,
};
/// A machine under KVM whose processor offers some of the controls.
const KVM: Known = Known {
    host: Host::Kvm,
    controls: Controls::Some,
    filter: Filter::AsUnderKvm,
};

/// A page's rows, each without the blanks at its end.
fn text(page: &Page) -> String {
    let mut text = String::new();
    for row in page.cells().iter().take(page.rows()) {
        text.push_str(std::str::from_utf8(row).unwrap().trim_end());
        text.push('\n');
    }
    text
}

fn first_on(tally: Tally, known: Known) -> Page {
    let mut page = Page::new();
    write_first(&mut page, tally, known).unwrap();
    page
}

/// The first page where nothing is expected.
fn first(tally: Tally) -> Page {
    first_on(tally, Known::NOTHING)
}

fn last_on(tally: Tally, found: Found, known: Known) -> Page {
    let mut page = Page::new();
    write_last(&mut page, tally, found, known).unwrap();
    page
}

/// The last page where nothing is expected.
fn last(tally: Tally, found: Found) -> Page {
    last_on(tally, found, Known::NOTHING)
}

/// `tally` with the timed waits not measured, as a boot records it, where they did not fail (TASKS item 278).
fn unmeasured(mut tally: Tally) -> Tally {
    if tally.passed(Proof::WaitTiming) {
        tally.record_unmeasured(Proof::WaitTiming);
    }
    tally
}

/// `tally` with the network card's check not checked, as a boot on a network that is not QEMU's own records it, where
/// it did not fail (TASKS item 288).
fn unchecked(mut tally: Tally) -> Tally {
    if tally.passed(Proof::NetworkCard) {
        tally.record_unchecked(Proof::NetworkCard);
    }
    tally
}

/// A boot whose every check passed, but for `failed`.
fn all_but(failed: &[Proof]) -> Tally {
    let mut tally = Tally::new();
    for &proof in Proof::ALL {
        tally.record(proof, !failed.contains(&proof));
    }
    tally
}

/// What the package's own machine comes to.
const WORKED: Found = Found {
    disk: Disk::Written,
    network_card: true,
    picture: Picture::Worked,
    others: Others::ALL,
    memory: None,
};

/// The machine without one of the parts that the last page has no row for, and that part's name in the record.
fn without_one() -> [(Others, &'static str); 7] {
    let all = Others::ALL;
    [
        (
            Others {
                protection: false,
                ..all
            },
            "device protection",
        ),
        (
            Others {
                second_processor: false,
                ..all
            },
            "second processor",
        ),
        (
            Others {
                device_interrupts: false,
                ..all
            },
            "device interrupts",
        ),
        (
            Others {
                disk_interrupts: false,
                ..all
            },
            "disk interrupts",
        ),
        (
            Others {
                firmware_tables: false,
                ..all
            },
            "firmware tables",
        ),
        (
            Others {
                loader_value: false,
                ..all
            },
            "random value from the loader",
        ),
        (
            Others {
                record: false,
                ..all
            },
            "full record",
        ),
    ]
}

/// The machine without any of them.
const NO_OTHERS: Others = Others {
    protection: false,
    second_processor: false,
    device_interrupts: false,
    disk_interrupts: false,
    firmware_tables: false,
    loader_value: false,
    record: false,
};

/// A boot that has come to the `ended`th check of the row that begins with `row`, `failed` having failed.
fn until(row: Proof, ended: usize, failed: &[Proof]) -> Tally {
    let mut tally = Tally::new();
    for &proof in &Proof::ALL[..row as usize + ended] {
        tally.record(proof, !failed.contains(&proof));
    }
    tally
}

#[test]
fn the_first_page_is_the_documents() {
    // The document's is a boot that has come to the twelfth check of "Programs".
    let tally = until(Proof::Preemption, 12, &[Proof::SpeculationControls]);
    assert_eq!(text(&first_on(tally, SOFTWARE)), shown(FIRST));
}

/// The rows of the progress.
fn progress(page: &Page) -> Vec<String> {
    let rows: Vec<String> = text(page).lines().map(str::to_string).collect();
    rows[rows.len() - PARTS.len()..].to_vec()
}

#[test]
fn the_first_page_under_kvm_is_the_documents() {
    // The document's is a boot that has come to the seventh check of "Disk and network".
    let failed = [Proof::SpeculationControls, Proof::IoApicRemapped];
    let tally = until(Proof::Pcie, 7, &failed);
    let rows = progress(&first_on(tally, KVM));
    let shown: Vec<&str> = FIRST_KVM.lines().collect();
    assert_eq!(rows[2], shown[0]);
    assert_eq!(rows[4], shown[2]);
    assert!(rows[3].starts_with(shown[1]), "{}", rows[3]);
    // A processor that has all of them: the note stands beside the one row.
    let all = Known {
        controls: Controls::All,
        ..KVM
    };
    let rows = progress(&first_on(until(Proof::Pcie, 7, &failed[1..]), all));
    assert!(!rows[2].contains("expected"), "{}", rows[2]);
    assert_eq!(rows[4], shown[2]);
}

/// The note is there before the first dot, in no other row, and never where no failure is expected.
#[test]
fn the_note_stands_beside_its_row_from_the_start() {
    let notes = |known| -> Vec<usize> {
        let rows = progress(&first_on(Tally::new(), known));
        (0..rows.len())
            .filter(|&row| rows[row].contains("One X is expected in this row."))
            .collect()
    };
    let early = |known| Known {
        filter: Filter::NotAsked,
        ..known
    };
    assert_eq!(notes(early(SOFTWARE)), [2]);
    assert_eq!(notes(early(KVM)), [2, 4]);
    assert!(notes(Known::NOTHING).is_empty());
    // A whole row of marks leaves the note its place, where a row has one.
    let failed = [Proof::SpeculationControls, Proof::IoApicRemapped];
    let whole = progress(&first_on(all_but(&failed), KVM));
    for row in [2, 4] {
        let line = &whole[row];
        assert_eq!(line.find("One X is expected"), Some(NOTE), "{line}");
        assert!(line[..NOTE].ends_with("   "), "{line}");
    }
}

/// The note goes with an X that it does not mean, and with the check that it means, if that one passed. The other
/// row keeps its own.
#[test]
fn the_note_stands_beside_no_other_x() {
    use Proof::{IoApicRemapped, Iommu, Pcie, SpeculationControls};
    let notes = |failed: &[Proof], known| -> Vec<usize> {
        let rows = progress(&first_on(all_but(failed), known));
        (0..rows.len())
            .filter(|&row| rows[row].contains("expected"))
            .collect()
    };
    let both = [SpeculationControls, IoApicRemapped];
    assert_eq!(notes(&both, KVM), [2, 4]);
    assert_eq!(notes(&both[..1], KVM), [2]);
    assert_eq!(notes(&both[1..], KVM), [4]);
    assert!(notes(&[], KVM).is_empty());
    assert_eq!(notes(&[both[0], both[1], Pcie], KVM), [2]);
    assert_eq!(notes(&[both[0], both[1], Iommu], KVM), [4]);
    let otherwise = Known {
        filter: Filter::Otherwise,
        ..KVM
    };
    assert_eq!(notes(&both, otherwise), [2]);
}

#[test]
fn the_last_page_is_the_documents() {
    let tally = all_but(&[Proof::SpeculationControls]);
    assert_eq!(text(&last_on(tally, WORKED, SOFTWARE)), shown(LAST));
    let tally = all_but(&[Proof::SpeculationControls, Proof::IoApicRemapped]);
    assert_eq!(text(&last_on(tally, WORKED, KVM)), shown(LAST_KVM));
}

/// With one failure under KVM, the page has that one's rows, and the count is one.
#[test]
fn the_last_page_under_kvm_has_the_failures_there_were() {
    let shown = shown(LAST_KVM);
    let (remapped, speculation) = {
        let from = shown.find("  FAILED: remapped").unwrap();
        let to = shown.find("  FAILED: speculation").unwrap();
        let end = to + shown[to..].find("\n\n").unwrap() + 1;
        (&shown[from..to], &shown[to..end])
    };
    for (proof, other) in [
        (Proof::IoApicRemapped, speculation),
        (Proof::SpeculationControls, remapped),
    ] {
        let total = Proof::ALL.len();
        let one = shown.replace(other, "").replace(
            &format!("{} of {total} checks passed. 2 FAILED", total - 2),
            &format!("{} of {total} checks passed. 1 FAILED", total - 1),
        );
        assert_eq!(text(&last_on(all_but(&[proof]), WORKED, KVM)), one);
    }
}

/// What fails where it is not expected: the document's rows, and the word "expected" nowhere on the page.
#[test]
fn a_failure_that_is_not_expected_is_to_be_reported() {
    let offered = Known {
        controls: Controls::Wrong,
        ..SOFTWARE
    };
    let tally = all_but(&[Proof::SpeculationControls]);
    for known in [Known::NOTHING, offered, KVM_ELSEWHERE] {
        let page = text(&last_on(tally, WORKED, known));
        assert!(!page.contains("expected"), "{page}");
        let blocks: Vec<String> = shown(LAST_REPORT).split("\n\n").map(Into::into).collect();
        let [result, failure, record] = blocks.as_slice() else {
            panic!("{blocks:?}");
        };
        assert!(page.contains(&format!("\n\n{result}\n\n")), "{page}");
        assert!(
            page.contains(&format!("\n\n{failure}\n\n{record}")),
            "{page}"
        );
        // Everything else is the page's of a boot that has an explanation.
        let rest = |page: &str| -> Vec<String> {
            let rows = page.lines().filter(|row| !row.starts_with("    "));
            rows.filter(|row| !row.contains("RESULT") && !row.contains("FAILED"))
                .filter(|row| !row.contains("degraded"))
                .map(Into::into)
                .collect()
        };
        assert_eq!(rest(&page), rest(&shown(LAST)));
    }
    // One failure more: the one that is expected keeps its mark, the other has none, and the result asks for a report
    // (TASKS item 282).
    for known in [SOFTWARE, KVM] {
        for &beside in Proof::ALL {
            if known.expects(beside) {
                continue;
            }
            let tally = all_but(&[Proof::SpeculationControls, beside]);
            let [shown, _] = results(tally, WORKED, known);
            let page = text(&last_on(tally, WORKED, known));
            if not_worked(tally, WORKED).next().is_some() {
                // The disk or the network did not work, which takes every mark away (TASKS item 253).
                assert!(!page.contains("expected"), "{page}");
                assert!(shown.ends_with(". 2 FAILED. Please report it."), "{shown}");
                continue;
            }
            assert!(
                shown.ends_with(". 2 FAILED (1 of them expected here). Please report it."),
                "{shown}"
            );
            let marked: Vec<&str> = page
                .lines()
                .filter(|row| row.starts_with("  FAILED: ") && row.contains("expected"))
                .collect();
            assert_eq!(
                marked,
                ["  FAILED: speculation controls (expected here)"],
                "{page}"
            );
        }
    }
}

/// With no hypervisor, a lack of VERW_CLEAR alone has rows of its own: on AMD's family 1AH or later, the firmware that
/// may add it; on family 19H, that it can never be confirmed. Anything else missing, and the text of every failure
/// (the Founder session's words under owner item 472, 2026-12-07). The word "expected" stands nowhere.
#[test]
fn a_lack_of_verw_clear_alone_has_rows_of_its_own() {
    let rows_1ah = [
        "These guards keep one program from learning another's secrets by timing.",
        "One is not confirmed: the processor does not report it. An update of the",
        "computer's firmware may add it.",
    ];
    let rows_19h = [
        "These guards keep one program from learning another's secrets by timing.",
        "One cannot be confirmed: this family of processors never reports it,",
        "even after an update. This system is not made for this family.",
    ];
    let generic = shown(LAST_REPORT);
    let rows_generic: Vec<&str> = generic
        .lines()
        .filter_map(|row| row.strip_prefix("    "))
        .collect();
    assert_eq!(rows_generic.len(), 3, "{generic}");
    let tally = all_but(&[Proof::SpeculationControls]);
    for (controls, rows) in [
        (Controls::AllButVerwClear, &rows_1ah[..]),
        (Controls::AllButVerwClearNever, &rows_19h[..]),
        (Controls::Some, &rows_generic[..]),
    ] {
        let known = Known {
            controls,
            ..Known::NOTHING
        };
        let page = text(&last_on(tally, WORKED, known));
        let block: String = rows.iter().map(|row| format!("    {row}\n")).collect();
        assert!(
            page.contains(&format!("  FAILED: speculation controls\n{block}\n")),
            "{controls:?}: {page}"
        );
        assert!(!page.contains("expected"), "{page}");
    }
}

/// The picture comes after the verdict, and fails nowhere without a fault: no other failure is expected beside it,
/// and it is to be reported where it is the only one.
#[test]
fn a_picture_that_failed_is_to_be_reported() {
    let found = Found {
        picture: Picture::Failed,
        ..WORKED
    };
    let total = Proof::ALL.len();
    let speculation = [Proof::SpeculationControls];
    for (failed, known, result, record) in [
        (
            &speculation[..],
            SOFTWARE,
            format!(
                "{} of {total} checks passed. 1 FAILED. Please report it.",
                total - 1
            ),
            "It calls this result \"degraded\". START-HERE.txt says how to report it.",
        ),
        (
            &[],
            Known {
                controls: Controls::All,
                ..KVM
            },
            format!("all {total} checks passed, but the picture FAILED. Please report it."),
            "START-HERE.txt says how to report it.",
        ),
    ] {
        let page = text(&last_on(all_but(failed), found, known));
        assert!(
            page.contains(&format!("\n\n  RESULT: {result}\n\n")),
            "{page}"
        );
        assert!(
            page.contains("\n  Picture    FAILED. Intuence Operating System went on without it.\n")
        );
        assert!(page.contains(&format!("\n  {record}\n")), "{page}");
        assert!(!page.contains("expected"), "{page}");
    }
}

/// The disk, the network and the picture, each with every other thing that it can come to: never all that is expected
/// of the package's machine.
fn not_whole() -> Vec<Found> {
    let mut not_whole = Vec::new();
    for disk in [Disk::Written, Disk::ReadOnly, Disk::None] {
        for network_card in [true, false] {
            for picture in [
                Picture::Worked,
                Picture::NotRun,
                Picture::NotTested,
                Picture::Failed,
            ] {
                not_whole.push(Found {
                    disk,
                    network_card,
                    picture,
                    others: Others::ALL,
                    memory: None,
                });
            }
        }
    }
    not_whole.retain(|found| *found != WORKED);
    let others = without_one().map(|(others, _)| others);
    for others in others.into_iter().chain([NO_OTHERS]) {
        not_whole.push(Found { others, ..WORKED });
    }
    assert_eq!(not_whole.len(), 23 + 8);
    not_whole
}

/// Nothing is expected beside a disk, a network card or a picture that was not found, only read, or not tested, nor on a
/// machine without one of the others, and nobody is told that every check passed and no more: the package's machine has
/// them all.
#[test]
fn a_part_that_did_not_work_is_to_be_reported() {
    let total = Proof::ALL.len();
    let speculation = [Proof::SpeculationControls];
    let both = [Proof::SpeculationControls, Proof::IoApicRemapped];
    for found in not_whole() {
        for (failed, known) in [
            (&speculation[..], SOFTWARE),
            (&speculation, KVM),
            (&both, KVM),
        ] {
            let page = text(&last_on(all_but(failed), found, known));
            let result = format!(
                "\n\n  RESULT: {} of {total} checks passed. {} FAILED. Please report it.\n\n",
                total - failed.len(),
                failed.len()
            );
            assert!(page.contains(&result), "{page}");
            assert!(!page.contains("expected"), "{page}");
            assert!(
                page.contains(
                    "\n  It calls this result \"degraded\". START-HERE.txt says how to report it.\n"
                ),
                "{page}"
            );
        }
        let but = if found.picture == Picture::Failed {
            "the picture FAILED"
        } else {
            "a part was not tested"
        };
        for known in [Known::NOTHING, SOFTWARE, KVM] {
            let page = text(&last_on(all_but(&[]), found, known));
            let result = format!(
                "\n\n  RESULT: all {total} checks passed, but {but}. Please report it.\n\n"
            );
            assert!(page.contains(&result), "{page}");
            assert!(
                page.contains("\n  START-HERE.txt says how to report it.\n"),
                "{page}"
            );
        }
    }
}

/// The result that the last page shows, and the record's. The record names the parts that did not work, as the last
/// page has them: those whose row does not begin with that they did. After them it names those that have no row.
fn results(tally: Tally, found: Found, known: Known) -> [String; 2] {
    let page = text(&last_on(tally, found, known));
    let rows: Vec<&str> = page.lines().collect();
    let at = rows
        .iter()
        .position(|row| row.starts_with("  RESULT: "))
        .unwrap();
    // A result too long for one row goes on in the rows under it, behind the same margin (TASKS item 278).
    let mut shown = rows[at].strip_prefix("  RESULT: ").unwrap().to_string();
    for row in &rows[at + 1..] {
        match row.strip_prefix("          ") {
            Some(more) if !more.is_empty() && !more.starts_with(' ') => {
                shown.push(' ');
                shown.push_str(more);
            }
            _ => break,
        }
    }
    assert_eq!(page.matches("  RESULT: ").count(), 1);
    let mut record = String::new();
    write_recorded(&mut record, tally, found, known).unwrap();
    let mut lines = record.strip_suffix('\n').unwrap().split('\n').peekable();
    let recorded = lines.next().unwrap().strip_prefix(RECORDED).unwrap();
    let results = [shown.as_str(), recorded].map(String::from);
    // Each failure has its line, in the page's order, and each row that the page names is that line's start, which
    // goes on only with the failure's text (TASKS item 264).
    let failed: Vec<&str> = core::iter::from_fn(|| {
        lines
            .next_if(|line| line.starts_with(RECORDED_FAILED))
            .map(|line| line.strip_prefix(RECORDED_FAILED).unwrap())
    })
    .collect();
    assert_eq!(failed.len(), tally.failures().count(), "{record}");
    let named = page
        .lines()
        .filter_map(|row| row.strip_prefix("  FAILED: "));
    let mut at = 0;
    for row in named {
        let line = failed[at..]
            .iter()
            .position(|line| line.starts_with(row))
            .map(|i| at + i);
        let line = line.unwrap_or_else(|| panic!("{row:?} is not in the record: {record}"));
        let rest = &failed[line][row.len()..];
        assert!(rest.is_empty() || rest.starts_with(". "), "{record}");
        at = line + 1;
    }
    let parts = ["Disk", "Network", "Picture"].map(|name| {
        let mut rows = page.lines().filter(|row| {
            row.strip_prefix("  ")
                .and_then(|row| row.strip_prefix(name))
                .is_some_and(|rest| rest.starts_with(' '))
        });
        let worked = rows.next().unwrap()[13..].starts_with("Worked. ");
        assert_eq!(rows.next(), None, "{page}");
        (!worked).then(|| name.to_lowercase())
    });
    let others = without_one()
        .into_iter()
        .filter(|&(without, _)| lacks(found.others, without))
        .map(|(_, name)| name.to_string());
    let parts: Vec<String> = parts.into_iter().flatten().chain(others).collect();
    let said = lines
        .next_if(|line| line.starts_with(RECORDED_PARTS))
        .map(|line| line.strip_prefix(RECORDED_PARTS).unwrap());
    assert_eq!(said.unwrap_or(""), parts.join(", "), "{page}");
    assert_eq!(said.is_some(), !parts.is_empty());
    // The checks that could not be measured, named as the last page names them (TASKS item 278).
    let unmeasured: Vec<&str> = tally.unmeasured_ones().map(Proof::name).collect();
    let named = lines
        .next()
        .map(|line| line.strip_prefix(RECORDED_UNMEASURED).unwrap());
    assert_eq!(named.unwrap_or(""), unmeasured.join(", "), "{record}");
    assert_eq!(named.is_some(), !unmeasured.is_empty());
    let row = format!("  NOT MEASURED: {}", unmeasured.join(", "));
    assert_eq!(
        page.lines().any(|line| line == row),
        !unmeasured.is_empty(),
        "{page}"
    );
    // And those that could not check what they are for, in a row of their own (TASKS item 288).
    let unchecked: Vec<&str> = tally.unchecked_ones().map(Proof::name).collect();
    let row = format!("  NOT CHECKED: {}", unchecked.join(", "));
    assert_eq!(
        page.lines().any(|line| line == row),
        !unchecked.is_empty(),
        "{page}"
    );
    assert_eq!(lines.next(), None, "{record}");
    results
}

/// Whether `others` is without the one part that `without` is without.
fn lacks(others: Others, without: Others) -> bool {
    let each = |o: Others| {
        [
            o.protection,
            o.second_processor,
            o.device_interrupts,
            o.disk_interrupts,
            o.firmware_tables,
            o.loader_value,
            o.record,
        ]
    };
    let missing = |(has, one): (bool, bool)| !has && !one;
    each(others).into_iter().zip(each(without)).any(missing)
}

/// The last page's row on memory (TASKS item 264): under the parts, only where the boot had too little and a check
/// failed, word for word, and within the page's rows.
#[test]
fn the_last_page_says_when_memory_was_too_little() {
    let short = Found {
        memory: crate::quota::Shortfall::of(79 << 20),
        ..WORKED
    };
    let need = crate::quota::Shortfall::need_mib();
    let row = format!(
        "\n  Picture    Worked. A test program drew the picture you saw.\n  Memory     Too little: 79 MiB free as the checks began, and they need {need} MiB.\n"
    );
    let failed = all_but(&[Proof::Memory, Proof::SpeculationControls]);
    let page = text(&last_on(failed, short, SOFTWARE));
    assert!(page.contains(&row), "{page}");
    assert!(
        last_on(failed, short, SOFTWARE).rows() <= LAST_ROWS,
        "{page}"
    );
    // The software processor's expected X alone brings no row (the coordinating session's ruling on M2), nor a failure
    // with memory enough.
    let speculation = all_but(&[Proof::SpeculationControls]);
    for (tally, found) in [(speculation, short), (failed, WORKED)] {
        let page = text(&last_on(tally, found, SOFTWARE));
        assert!(!page.contains("  Memory "), "{page}");
    }
    // The same X where nothing expects it does.
    let page = text(&last_on(speculation, short, Known::NOTHING));
    assert!(page.contains("\n  Memory     Too little: "), "{page}");
    assert!(!fails_unexpectedly(speculation, short, SOFTWARE));
    assert!(fails_unexpectedly(speculation, short, Known::NOTHING));
    assert!(fails_unexpectedly(failed, short, SOFTWARE));
}

/// The record's failure rows, word for word: QA's test D9 at 1920 by 1080, where the kernel's lines are the screen and
/// these rows give the reason (TASKS item 264). A failure that is not expected has its row and its own text.
#[test]
fn the_record_says_why_each_check_failed() {
    let rows = |tally, known| {
        let mut record = String::new();
        write_recorded(&mut record, tally, WORKED, known).unwrap();
        record
            .lines()
            .filter(|line| line.starts_with(RECORDED_FAILED))
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let speculation = all_but(&[Proof::SpeculationControls]);
    assert_eq!(
        rows(speculation, SOFTWARE),
        [
            "intuence-kernel: alpha: FAILED: speculation controls (expected here). QEMU's software processor has none of the guards that keep one program from learning another's secrets by timing. So this check always fails on it, and programs are not fully protected from each other."
        ]
    );
    assert_eq!(
        rows(speculation, Known::NOTHING),
        [
            "intuence-kernel: alpha: FAILED: speculation controls. These guards keep one program from learning another's secrets by timing. At least one is missing here, or could not be confirmed, so programs are not fully protected from each other."
        ]
    );
    // Two failures: the one not expected first, each once, as the page has them.
    let two = all_but(&[Proof::SpeculationControls, Proof::Tlb]);
    let both = rows(two, SOFTWARE);
    assert_eq!(both.len(), 2, "{both:?}");
    assert_eq!(both[0], format!("{RECORDED_FAILED}{}", Proof::Tlb.name()));
    assert!(both[1].starts_with(&format!(
        "{RECORDED_FAILED}speculation controls (expected here). "
    )));
    assert!(rows(all_but(&[]), SOFTWARE).is_empty());
}

/// The record's line about the parts, word for word, and none where each of them worked.
#[test]
fn the_record_names_the_parts_that_did_not_work() {
    let line = |tally, found| {
        let mut record = String::new();
        write_recorded(&mut record, tally, found, SOFTWARE).unwrap();
        let rest = record.split_once('\n').unwrap().1;
        rest.lines()
            .filter(|line| !line.starts_with(RECORDED_FAILED))
            .map(|line| format!("{line}\n"))
            .collect::<String>()
    };
    let speculation = all_but(&[Proof::SpeculationControls]);
    assert_eq!(line(speculation, WORKED), "");
    let nothing = Found {
        disk: Disk::None,
        network_card: false,
        picture: Picture::NotTested,
        others: NO_OTHERS,
        memory: None,
    };
    assert_eq!(
        line(speculation, nothing),
        "intuence-kernel: alpha: did not work, or was not tested: disk, network, picture, device protection, second processor, device interrupts, disk interrupts, firmware tables, random value from the loader, full record\n"
    );
    for (others, name) in without_one() {
        let found = Found { others, ..WORKED };
        assert_eq!(
            line(speculation, found),
            format!("{RECORDED_PARTS}{name}\n")
        );
    }
    let only_read = Found {
        disk: Disk::ReadOnly,
        ..WORKED
    };
    assert_eq!(
        line(speculation, only_read),
        format!("{RECORDED_PARTS}disk\n")
    );
    // What its check did not pass is no part that worked, whatever was found before.
    let failed = all_but(&[Proof::Nvme, Proof::NetworkCard]);
    assert_eq!(
        line(failed, WORKED),
        format!("{RECORDED_PARTS}disk, network\n")
    );
    assert_eq!(
        line(Tally::new(), WORKED),
        format!("{RECORDED_PARTS}disk, network\n")
    );
}

/// Every result ends in one of the three ways that the start files and the boot tests know: with the words that ask for a
/// report, or with one of the two that say something good. No other has them anywhere.
#[test]
fn a_result_asks_for_a_report_in_one_way() {
    for (tally, found, known, asks) in [
        (all_but(&[]), WORKED, KVM, false),
        (
            all_but(&[Proof::SpeculationControls]),
            WORKED,
            SOFTWARE,
            false,
        ),
        (
            all_but(&[Proof::SpeculationControls]),
            WORKED,
            KVM_ELSEWHERE,
            true,
        ),
        (Tally::new(), WORKED, SOFTWARE, true),
        (all_but(Proof::ALL), WORKED, KVM, true),
        (all_but(&[]), not_whole()[0], KVM, true),
    ] {
        for result in results(tally, found, known) {
            assert_eq!(result.ends_with(REPORT), asks, "{result}");
            assert_eq!(result.contains("report"), asks, "{result}");
            assert_eq!(is_good(&result), !asks, "{result}");
            // No beginning of it says anything good, which is what is left of one that was cut.
            for end in 0..result.len() {
                assert!(
                    !is_good(&result[..end]),
                    "{result}, cut to {end} characters"
                );
            }
        }
    }
}

/// The record says what the last page says, in each case that there is (`every_page_of_every_boot_fits` compares
/// them in every boot).
#[test]
fn the_record_has_the_last_pages_result() {
    let failed_picture = Found {
        picture: Picture::Failed,
        ..WORKED
    };
    let no_disk = Found {
        disk: Disk::None,
        ..WORKED
    };
    let speculation = all_but(&[Proof::SpeculationControls]);
    let both = all_but(&[Proof::SpeculationControls, Proof::IoApicRemapped]);
    let mut short = Tally::new();
    for &proof in &Proof::ALL[2..] {
        short.record(proof, proof != Proof::Raster);
    }
    for (tally, found, known, result) in [
        (all_but(&[]), WORKED, KVM, "all 84 checks passed."),
        (
            all_but(&[]),
            failed_picture,
            KVM,
            "all 84 checks passed, but the picture FAILED. Please report it.",
        ),
        (
            speculation,
            WORKED,
            SOFTWARE,
            "83 of 84 checks passed. 1 FAILED, as expected here.",
        ),
        (
            both,
            WORKED,
            KVM,
            "82 of 84 checks passed. 2 FAILED, as expected here.",
        ),
        (
            both,
            WORKED,
            KVM_ELSEWHERE,
            "82 of 84 checks passed. 2 FAILED. Please report it.",
        ),
        (
            speculation,
            failed_picture,
            SOFTWARE,
            "83 of 84 checks passed. 1 FAILED. Please report it.",
        ),
        (
            speculation,
            no_disk,
            SOFTWARE,
            "83 of 84 checks passed. 1 FAILED. Please report it.",
        ),
        (
            all_but(&[]),
            no_disk,
            KVM,
            "all 84 checks passed, but a part was not tested. Please report it.",
        ),
        (
            short,
            WORKED,
            SOFTWARE,
            "81 of 84 checks passed. 1 FAILED, 2 did not run. Please report it.",
        ),
    ] {
        let result = shown(result);
        assert_eq!(results(tally, found, known), [result.clone(), result]);
    }
}

/// Another hypervisor, which offers what a machine under KVM does.
const KVM_ELSEWHERE: Known = Known {
    host: Host::Other,
    ..KVM
};

#[test]
fn a_dot_is_a_check_that_ended_and_every_row_is_there_from_the_start() {
    let names = [
        "1 Memory",
        "2 Clocks",
        "3 Processors",
        "4 Programs",
        "5 Disk and network",
        "6 Other parts",
    ];
    let mut tally = Tally::new();
    assert_eq!(
        progress(&first(tally)),
        names.map(|name| format!("  {name}"))
    );
    let mut dots = 0;
    for &proof in Proof::ALL {
        let before: Vec<usize> = progress(&first(tally)).iter().map(String::len).collect();
        tally.record(proof, true);
        dots += 1;
        let shown = progress(&first(tally));
        for (row, (shown, name)) in shown.iter().zip(names).enumerate() {
            assert_eq!(shown.get(..MARKS).unwrap_or(shown).trim(), name);
            assert_eq!(shown.len() != before[row], row == part(proof), "{proof:?}");
        }
        let now: usize = shown.iter().map(|row| row.matches('.').count()).sum();
        assert_eq!(now, dots, "{proof:?}");
    }
    // A second result of a check is no second dot.
    let before = first(tally);
    tally.record(Proof::Heap, true);
    assert_eq!(first(tally), before);
}

/// The rows below the limits that begin with `name`.
fn rows(page: &Page, name: &str) -> Vec<String> {
    let text = text(page);
    let mut rows: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with(&format!("  {name}")) {
            rows.push(line.to_string());
        } else if !rows.is_empty() {
            if !line.starts_with("             ") {
                break;
            }
            rows.push(line.to_string());
        }
    }
    rows
}

#[test]
fn a_boot_with_no_failure_says_so_and_nothing_of_degraded() {
    let page = text(&last(all_but(&[]), WORKED));
    let total = Proof::ALL.len();
    assert!(page.contains(&format!("\n\n  RESULT: all {total} checks passed.\n\n")));
    for absent in ["degraded", "FAILED", "did not run", "expected", "report"] {
        assert!(!page.contains(absent), "{absent}: {page}");
    }
}

#[test]
fn the_counts_add_up_when_checks_did_not_run() {
    let mut tally = Tally::new();
    for &proof in &Proof::ALL[..10] {
        tally.record(proof, proof != Proof::Clocks);
    }
    let page = text(&last(tally, WORKED));
    let total = Proof::ALL.len();
    assert!(page.contains(&format!(
        "\n  RESULT: 9 of {total} checks passed. 1 FAILED, {} did not run. Please report it.\n",
        total - 10
    )));
    assert!(page.contains("\n  FAILED: clock sources\n"), "{page}");
    for name in ["Programs", "Isolation", "Messages", "Disk", "Network"] {
        let rows = rows(&last(tally, WORKED), name);
        assert_eq!(rows, [format!("  {name:<11}{NOT_RUN}")]);
    }
    // None failed, and some did not run: that too is to be reported, on every machine.
    let mut tally = Tally::new();
    for &proof in &Proof::ALL[..10] {
        tally.record(proof, true);
    }
    let page = text(&last_on(tally, WORKED, SOFTWARE));
    assert!(page.contains(&format!(
        "\n  RESULT: 10 of {total} checks passed. {} did not run. Please report it.\n",
        total - 10
    )));
    assert!(page.contains("START-HERE.txt says how to report it."));
}

#[test]
fn each_line_says_what_the_boot_found() {
    let passed = all_but(&[]);
    let line = |found, name| rows(&last(passed, found), name).join("\n");
    for (disk, says) in [
        (
            Disk::Written,
            "Worked. Test data was written to a virtual disk",
        ),
        (Disk::ReadOnly, "Read only. It is not a prepared test disk"),
        (Disk::None, "Not tested. No disk of a kind it knows"),
    ] {
        assert!(line(Found { disk, ..WORKED }, "Disk").contains(says));
    }
    let no_card = Found {
        network_card: false,
        ..WORKED
    };
    assert!(line(no_card, "Network").contains("Not tested. No network card of a kind it knows"));
    for (picture, says) in [
        (Picture::Worked, "Worked. A test program drew"),
        (Picture::NotRun, NOT_RUN),
        (
            Picture::NotTested,
            "Not tested. It has no screen that this picture can be drawn on.",
        ),
        (
            Picture::Failed,
            "FAILED. Intuence Operating System went on without it.",
        ),
    ] {
        assert!(line(Found { picture, ..WORKED }, "Picture").contains(says));
    }
    // What failed says so, whatever else was found.
    for (proof, name, says) in [
        (
            Proof::IsolationExample,
            "Isolation",
            "FAILED. It did not show what it should. The system went on.",
        ),
        (
            Proof::MessagesExample,
            "Messages",
            "FAILED. It did not show what it should. The system went on.",
        ),
        (
            Proof::Nvme,
            "Disk",
            "FAILED. Intuence Operating System went on without it.",
        ),
        (
            Proof::NetworkCard,
            "Network",
            "FAILED. Intuence Operating System went on without it.",
        ),
    ] {
        let row = rows(&last(all_but(&[proof]), WORKED), name);
        assert_eq!(row, [format!("  {name:<11}{says}")]);
    }
}

#[test]
fn the_two_texts_stand_only_where_they_fit() {
    use Proof::{IoApicRemapped, Nvme, SpeculationControls};
    // The rows between the two empty ones that the failed checks stand between.
    let failures = |failed: &[Proof]| -> String {
        let text = text(&last(all_but(failed), WORKED));
        let rows = text.lines().skip_while(|row| !row.contains("FAILED: "));
        rows.take_while(|row| !row.is_empty())
            .flat_map(|row| [row, "\n"])
            .collect()
    };
    let speculation: String = LAST_REPORT
        .lines()
        .skip(2)
        .take(4)
        .flat_map(|row| [row, "\n"])
        .collect();
    let remapped = format!("  FAILED: remapped I/O APIC\n    {REMAPPED}\n");
    assert_eq!(failures(&[SpeculationControls]), speculation);
    assert_eq!(failures(&[IoApicRemapped]), remapped);
    // Two of them, in the order of the boot, but for the one that comes last.
    assert_eq!(
        failures(&[IoApicRemapped, SpeculationControls]),
        format!("{remapped}{speculation}")
    );
    assert_eq!(
        failures(&[Nvme, IoApicRemapped]),
        format!("  FAILED: NVMe (no storage)\n{remapped}")
    );
    // With a third, no text.
    assert_eq!(
        failures(&[Nvme, IoApicRemapped, SpeculationControls]),
        "  FAILED: NVMe (no storage)\n  FAILED: remapped I/O APIC\n  FAILED: speculation controls\n"
    );
}

/// The rows that name failed checks.
fn named(page: &Page) -> Vec<String> {
    text(page)
        .lines()
        .filter(|line| line.contains("FAILED: ") || line.contains("more FAILED"))
        .map(|line| line.trim().to_string())
        .collect()
}

#[test]
fn failures_are_in_boot_order_with_the_speculation_controls_last_and_explained() {
    let one = last(all_but(&[Proof::SpeculationControls, Proof::Nvme]), WORKED);
    assert_eq!(
        named(&one),
        ["FAILED: NVMe (no storage)", "FAILED: speculation controls"]
    );
    assert!(text(&one).contains("    These guards keep one program"));
    // With more than one other the explanation is left out.
    let two = last(
        all_but(&[Proof::SpeculationControls, Proof::Nvme, Proof::Raster]),
        WORKED,
    );
    assert_eq!(named(&two).len(), 3);
    assert!(!text(&two).contains("These guards"));
    let six: Vec<Proof> = Proof::ALL[..6].to_vec();
    assert_eq!(named(&last(all_but(&six), WORKED)).len(), 6);
    assert!(!text(&last(all_but(&six), WORKED)).contains("more FAILED"));
    let nine: Vec<Proof> = Proof::ALL[..9].to_vec();
    let nine = named(&last(all_but(&nine), WORKED));
    assert_eq!(nine.len(), 6);
    assert_eq!(
        nine[5],
        "And 4 more FAILED. The end of the full record names them all."
    );
}

#[test]
fn every_page_of_every_boot_fits() {
    let worst = all_but(Proof::ALL);
    let every = [Known::NOTHING, SOFTWARE, KVM];
    for known in every {
        for tally in [Tally::new(), worst, all_but(&[]), unchecked(all_but(&[]))] {
            let page = first_on(tally, known);
            assert!(!page.lost());
            // 24 of 25 since TASKS item 278's row under the legend, and still with TASKS item 269's row for a Mac's full
            // screen, for which the empty row above the record's line went.
            assert_eq!(page.rows(), 24);
        }
    }
    // The longest list of failed checks beside six results that did not fail, each of which takes one row whatever it
    // says, here with the longest texts, on a machine without any of the parts that only the record names. That page
    // has as many rows as any can (TASKS item 269): six of results, six of failures, and the report's line.
    let rows = [
        Proof::RustProgram,
        Proof::IsolationExample,
        Proof::MessagesExample,
        Proof::Nvme,
        Proof::NetworkCard,
    ];
    let rest: Vec<Proof> = Proof::ALL
        .iter()
        .copied()
        .filter(|proof| !rows.contains(proof))
        .collect();
    let nothing = Found {
        disk: Disk::ReadOnly,
        network_card: false,
        picture: Picture::NotTested,
        others: NO_OTHERS,
        memory: None,
    };
    assert_eq!(last(all_but(&rest), nothing).rows(), 24);
    for found in not_whole().into_iter().chain([WORKED, nothing]) {
        let mut tallies = vec![worst, all_but(&[]), Tally::new(), all_but(&rest)];
        // Two digits in each of the three counts.
        let mut half = Tally::new();
        for &proof in &Proof::ALL[..Proof::ALL.len() / 2] {
            half.record(proof, (proof as usize).is_multiple_of(2));
        }
        tallies.push(half);
        // Each check failed alone, and with each of the two that have a text of their own.
        for &proof in Proof::ALL {
            tallies.push(all_but(&[proof]));
            tallies.push(all_but(&[proof, Proof::SpeculationControls]));
            tallies.push(all_but(&[proof, Proof::IoApicRemapped]));
        }
        // Each of them again with the timed waits not measured, where they ran (TASKS item 278).
        let unmeasured: Vec<Tally> = tallies
            .iter()
            .filter(|tally| tally.ran(Proof::WaitTiming))
            .map(|&tally| unmeasured(tally))
            .collect();
        tallies.extend(unmeasured);
        // And all of them on a network that is not QEMU's own, where the network card's check passed (TASKS item 288).
        let unchecked: Vec<Tally> = tallies
            .iter()
            .filter(|tally| tally.passed(Proof::NetworkCard))
            .map(|&tally| unchecked(tally))
            .collect();
        tallies.extend(unchecked);
        for tally in tallies {
            for known in every {
                let page = last_on(tally, found, known);
                assert!(!page.lost(), "{}", text(&page));
                assert!(page.rows() <= 24, "{}", text(&page));
                let [shown, recorded] = results(tally, found, known);
                assert_eq!(shown, recorded);
                assert_ne!(is_good(&shown), shown.ends_with(REPORT), "{shown}");
            }
        }
    }
}

/// A Mac hides the window's buttons in full screen, and the kernel cannot know that its screen is filled. So both pages
/// name the way out that works there, right below the one for a window, on every machine and whatever the boot came to
/// (TASKS item 269).
#[test]
fn both_pages_name_the_way_out_of_a_mac_s_full_screen() {
    let row = "  In a Mac's full screen: press Command+Tab, then Control+C in the terminal.";
    for known in [Known::NOTHING, SOFTWARE, KVM] {
        for tally in [Tally::new(), all_but(Proof::ALL), all_but(&[])] {
            let first = text(&first_on(tally, known));
            let below = format!("  To leave at any time, close this window.\n{row}\n\n  Running ");
            assert!(first.contains(&below), "{first}");
        }
        for found in not_whole().into_iter().chain([WORKED]) {
            for tally in [
                all_but(Proof::ALL),
                all_but(&[]),
                all_but(&[Proof::SpeculationControls]),
            ] {
                let last = text(&last_on(tally, found, known));
                let below = format!(
                    "  To leave, close this window. If you are asked whether to quit, say yes.\n{row}\n  NEVER "
                );
                assert!(last.contains(&below), "{last}");
            }
        }
    }
}

#[test]
fn what_does_not_fit_is_said_to_be_lost() {
    let mut page = Page::new();
    write!(page, "{:80}", "").unwrap();
    assert!(!page.lost());
    page.write_str("x").unwrap();
    assert!(page.lost());
    let mut page = Page::new();
    page.write_str(&"\n".repeat(ROWS)).unwrap();
    assert!(!page.lost());
    page.write_str("x").unwrap();
    assert!(page.lost());
    for other in ["\t", "é"] {
        let mut page = Page::new();
        page.write_str(other).unwrap();
        assert!(page.lost(), "{other:?}");
    }
}

#[test]
fn the_name_is_written_once() {
    for page in [first(all_but(&[])), last(all_but(&[]), WORKED)] {
        assert!(!text(&page).contains(NAME));
        assert!(text(&page).contains(PUBLIC_NAME));
    }
    // Not in this module's own text: the pages take it from the one constant.
    let source = include_str!("../alpha_page.rs");
    assert!(!source.contains(PUBLIC_NAME));
}

#[test]
fn a_check_not_measured_is_neither_a_dot_nor_an_x_and_asks_for_a_report() {
    // TASKS item 278: the package's machine under QEMU's software processor, its timed waits not measured.
    let tally = unmeasured(all_but(&[Proof::SpeculationControls]));
    let total = Proof::ALL.len();
    let first = first_on(tally, SOFTWARE);
    let marks: usize = progress(&first)
        .iter()
        .map(|row| row.matches(UNMEASURED_MARK).count())
        .sum();
    assert_eq!(marks, 1, "{}", text(&first));
    assert!(progress(&first)[3].contains(UNMEASURED_MARK));
    // The failure that QEMU's software processor expects keeps its mark beside it (TASKS item 282).
    let [shown, recorded] = results(tally, WORKED, SOFTWARE);
    assert_eq!(
        shown,
        format!(
            "{} of {total} checks passed. 1 FAILED (expected here), 1 not measured. Please report it.",
            total - 2
        )
    );
    assert_eq!(shown, recorded);
    assert!(!is_good(&shown));
    // Where nothing is expected the result takes one row, and the rows under NOT MEASURED stand on the page.
    let page = text(&last_on(tally, WORKED, Known::NOTHING));
    assert!(
        page.contains(&format!(
            "\n  NOT MEASURED: wait timing\n    {}\n",
            UNMEASURED_TEXT.replace('\n', "\n    ")
        )),
        "{page}"
    );
    assert!(!page.contains("expected"), "{page}");
    // With the mark the result takes two, and those rows give way (TASKS item 269's step 2); the terminal has them.
    let page = text(&last_on(tally, WORKED, SOFTWARE));
    assert!(
        page.contains("\n  FAILED: speculation controls (expected here)\n"),
        "{page}"
    );
    assert!(
        page.contains("\n  NOT MEASURED: wait timing\n  The full record is in "),
        "{page}"
    );
    let mut record = String::new();
    write_recorded(&mut record, tally, WORKED, SOFTWARE).unwrap();
    assert!(
        record.ends_with(&format!("\n{RECORDED_UNMEASURED}wait timing\n")),
        "{record}"
    );
    // A result too long for its row goes on in the next, and the record has it whole.
    let mut long = Tally::new();
    for &proof in Proof::ALL.iter().take(Proof::WaitTiming as usize + 3) {
        long.record(
            proof,
            proof != Proof::Tlb && proof != Proof::SpeculationControls,
        );
    }
    let long = unmeasured(long);
    let [shown, recorded] = results(long, WORKED, SOFTWARE);
    assert_eq!(shown, recorded);
    assert!(
        shown.ends_with(" not measured, 46 did not run. Please report it."),
        "{shown}"
    );
    let page = last_on(long, WORKED, SOFTWARE);
    assert!(!page.lost(), "{}", text(&page));
}

/// A check that could not check what it is for (TASKS item 288, in the HCI Architect's words): a ? on the first page,
/// counted apart and never as passed, named in a row of its own with no text under it, never marked as expected, and
/// the result asks for a report on every machine. Only the network card's check can come to it, on a network that is
/// not QEMU's own, and then the package's whole machine was not there, so every mark goes.
#[test]
fn a_check_not_checked_is_never_passed_and_asks_for_a_report() {
    let total = Proof::ALL.len();
    // The package's machine under QEMU's software processor, its network card on a network that is not QEMU's own.
    let tally = unchecked(all_but(&[Proof::SpeculationControls]));
    assert!(tally.ran(Proof::NetworkCard) && !tally.passed(Proof::NetworkCard));
    let first = first_on(tally, SOFTWARE);
    let rows = progress(&first);
    let marks: Vec<&str> = rows
        .iter()
        .map(|row| row.get(MARKS..).unwrap_or("").split(' ').next().unwrap())
        .collect();
    let unclear: usize = marks
        .iter()
        .map(|row| row.matches(UNMEASURED_MARK).count())
        .sum();
    assert_eq!(unclear, 1, "{}", text(&first));
    // Row 5 has it: neither a dot nor an X, and its other checks passed.
    let of_row_5 = Proof::ALL.iter().filter(|&&proof| part(proof) == 4).count();
    assert_eq!(
        marks[4].matches(UNMEASURED_MARK).count(),
        1,
        "{}",
        text(&first)
    );
    assert_eq!(
        marks[4].matches('.').count(),
        of_row_5 - 1,
        "{}",
        text(&first)
    );
    assert!(!marks[4].contains('X'), "{}", text(&first));
    let page = text(&first);
    for row in [
        "  click does anything yet. Its network check runs only on QEMU's own network.",
        "  A ? means not measured or not checked: see the result.",
    ] {
        assert!(page.lines().any(|line| line == row), "{row:?}: {page}");
    }
    // The result: counted apart, after "not measured" and before "did not run".
    let [shown, recorded] = results(tally, WORKED, SOFTWARE);
    assert_eq!(
        shown,
        format!(
            "{} of {total} checks passed. 1 FAILED, 1 not checked. Please report it.",
            total - 2
        )
    );
    assert_eq!(shown, recorded);
    assert!(!is_good(&shown));
    let [alone, _] = results(unchecked(all_but(&[])), WORKED, SOFTWARE);
    assert_eq!(
        alone,
        format!(
            "{} of {total} checks passed. 1 not checked. Please report it.",
            total - 1
        )
    );
    let with_unmeasured = unchecked(unmeasured(all_but(&[Proof::SpeculationControls])));
    let [shown, _] = results(with_unmeasured, WORKED, SOFTWARE);
    assert_eq!(
        shown,
        format!(
            "{} of {total} checks passed. 1 FAILED, 1 not measured, 1 not checked. Please report it.",
            total - 3
        )
    );
    let last_one = Proof::ALL[total - 1];
    assert_ne!(last_one, Proof::NetworkCard);
    let mut short = Tally::new();
    for &proof in &Proof::ALL[..total - 1] {
        short.record(proof, true);
    }
    short.record_unchecked(Proof::NetworkCard);
    let [shown, _] = results(short, WORKED, SOFTWARE);
    assert_eq!(
        shown,
        format!(
            "{} of {total} checks passed. 1 not checked, 1 did not run. Please report it.",
            total - 2
        )
    );
    // The last page: the row Network says why, and the list names it in one row with no text under it.
    let page = text(&last_on(tally, WORKED, SOFTWARE));
    assert!(
        page.contains(
            "\n  Network    Not checked. Not QEMU's own network, so it sent nothing more.\n"
        ),
        "{page}"
    );
    let rows: Vec<&str> = page.lines().collect();
    let at = rows
        .iter()
        .position(|&row| row == "  NOT CHECKED: network card")
        .unwrap();
    assert!(!rows[at + 1].starts_with("    "), "{page}");
    assert!(
        page.contains(
            "  It calls this result \"degraded\". START-HERE.txt says how to report it.\n"
        ),
        "{page}"
    );
    // No machine calls anything expected beside it, and every result asks for a report.
    for known in [Known::NOTHING, SOFTWARE, KVM, KVM_ELSEWHERE] {
        let failures: [&[Proof]; 3] = [
            &[],
            &[Proof::SpeculationControls],
            &[Proof::SpeculationControls, Proof::IoApicRemapped],
        ];
        for failed in failures {
            let tally = unchecked(all_but(failed));
            let [shown, recorded] = results(tally, WORKED, known);
            assert_eq!(shown, recorded);
            assert!(!is_good(&shown), "{shown}");
            assert!(
                shown.starts_with(&format!(
                    "{} of {total} checks passed. ",
                    total - failed.len() - 1
                )),
                "{shown}"
            );
            assert!(
                shown.ends_with(" 1 not checked. Please report it."),
                "{shown}"
            );
            let page = text(&last_on(tally, WORKED, known));
            assert!(!page.contains("expected"), "{page}");
            // Nor on the first page: its note goes from every row once the ? has come, and the X stays (owner
            // item 513).
            let first = first_on(tally, known);
            assert!(!text(&first).contains("expected"), "{}", text(&first));
            let xs: usize = progress(&first)
                .iter()
                .map(|row| row[MARKS..].split(' ').next().unwrap().matches('X').count())
                .sum();
            assert_eq!(xs, failed.len(), "{}", text(&first));
        }
    }
    // Before the network card's check has ended, the notes stand as they did.
    let mut before = Tally::new();
    for &proof in Proof::ALL {
        if proof != Proof::NetworkCard {
            before.record(proof, proof != Proof::SpeculationControls);
        }
    }
    assert!(text(&first_on(before, SOFTWARE)).contains("One X is expected in this row."));
}

/// A last page as it would be with nothing given way, and as [`write_last`] draws it: with what gave way.
fn as_drawn(tally: Tally, found: Found, known: Known, rows: usize) -> (Page, Page, GiveWay) {
    let mut whole = Page::new();
    write_last_as(&mut whole, tally, found, known, GiveWay::NOTHING).unwrap();
    let mut drawn = Page::new();
    let give = write_last_within(&mut drawn, tally, found, known, rows).unwrap();
    (whole, drawn, give)
}

/// Step 1 (TASKS item 269): a page one row too long, with "speculation controls" failed where nothing is expected of
/// it and "wait timing" not measured, loses only the empty row above the record's.
#[test]
fn a_full_last_page_gives_up_the_row_above_the_record_first() {
    let tally = unmeasured(all_but(&[Proof::SpeculationControls]));
    let (whole, drawn, give) = as_drawn(tally, WORKED, Known::NOTHING, LAST_ROWS);
    assert_eq!(whole.rows(), 25, "{}", text(&whole));
    assert_eq!(drawn.rows(), 24, "{}", text(&drawn));
    assert_eq!(
        give,
        GiveWay {
            gap: true,
            ..GiveWay::NOTHING
        }
    );
    let drawn = text(&drawn);
    let rows: String = UNMEASURED_TEXT
        .lines()
        .map(|row| format!("    {row}\n"))
        .collect();
    let block = format!("  NOT MEASURED: wait timing\n{rows}  The full record is in ");
    assert!(drawn.contains(&block), "{drawn}");
    assert!(
        drawn.contains("  FAILED: speculation controls\n    These guards"),
        "{drawn}"
    );
    assert_eq!(text(&whole).replace(&format!("{rows}\n"), &rows), drawn);
}

/// Step 2: with the result in two rows as well, the rows under NOT MEASURED go next, and the failure's text stays.
#[test]
fn then_the_rows_under_not_measured() {
    let unrun: Vec<Proof> = Proof::ALL
        .iter()
        .rev()
        .copied()
        .filter(|&proof| proof != Proof::SpeculationControls && proof != Proof::WaitTiming)
        .take(3)
        .collect();
    let mut tally = Tally::new();
    for &proof in Proof::ALL.iter().filter(|proof| !unrun.contains(proof)) {
        tally.record(proof, proof != Proof::SpeculationControls);
    }
    let (whole, drawn, give) = as_drawn(unmeasured(tally), WORKED, SOFTWARE, LAST_ROWS);
    assert_eq!(whole.rows(), 26, "{}", text(&whole));
    assert_eq!(drawn.rows(), 23, "{}", text(&drawn));
    assert_eq!(
        give,
        GiveWay {
            gap: true,
            unmeasured_text: true,
            ..GiveWay::NOTHING
        }
    );
    let drawn = text(&drawn);
    assert!(drawn.contains("not measured, 3 did not run.\n"), "{drawn}");
    assert!(
        drawn.contains("  NOT MEASURED: wait timing\n  The full record is in "),
        "{drawn}"
    );
    assert!(
        drawn.contains("  FAILED: speculation controls\n    These guards"),
        "{drawn}"
    );
    // The tester's likeliest page that does not fit, on QEMU's software processor, since TASKS item 282: its result
    // takes two rows, and "speculation controls" keeps its mark and its text.
    let likeliest = unmeasured(all_but(&[Proof::SpeculationControls]));
    let (whole, drawn, give) = as_drawn(likeliest, WORKED, SOFTWARE, LAST_ROWS);
    assert_eq!(whole.rows(), 26, "{}", text(&whole));
    assert_eq!(drawn.rows(), 23, "{}", text(&drawn));
    assert_eq!(
        give,
        GiveWay {
            gap: true,
            unmeasured_text: true,
            ..GiveWay::NOTHING
        }
    );
    let drawn = text(&drawn);
    assert!(
        drawn.contains("1 FAILED (expected here), 1 not measured.\n"),
        "{drawn}"
    );
    let rows: String = SPECULATION_SOFTWARE
        .lines()
        .map(|row| format!("    {row}\n"))
        .collect();
    let block = format!(
        "  FAILED: speculation controls (expected here)\n{rows}  NOT MEASURED: wait timing\n  The full record is in "
    );
    assert!(drawn.contains(&block), "{drawn}");
}

/// Steps 3 and 4: the texts under failures marked "(expected here)" go before those under the others, and the marks
/// stay. Step 4 in fewer rows than a page has, since no boot's page reaches it in 24. Step 3 is reached in 24 since
/// TASKS item 282, by KVM's filter expected beside "speculation controls" not expected.
#[test]
fn then_the_texts_of_the_expected_failures_and_then_of_the_others() {
    let both = all_but(&[Proof::SpeculationControls, Proof::IoApicRemapped]);
    let (whole, drawn, give) = as_drawn(both, WORKED, KVM, 22);
    assert_eq!(whole.rows(), 24, "{}", text(&whole));
    assert_eq!(drawn.rows(), 19, "{}", text(&drawn));
    let third = GiveWay {
        gap: true,
        unmeasured_text: true,
        expected_texts: true,
        ..GiveWay::NOTHING
    };
    assert_eq!(give, third);
    let drawn = text(&drawn);
    assert!(
        drawn.contains("  FAILED: remapped I/O APIC (expected here)\n  FAILED: speculation controls (expected here)\n  The full record is in "),
        "{drawn}"
    );
    // KVM whose processors offer every control: the filter's failure is expected, and the result takes two rows.
    let offers_all = Known {
        controls: Controls::All,
        ..KVM
    };
    let (whole, drawn, give) = as_drawn(both, WORKED, offers_all, LAST_ROWS);
    assert_eq!(whole.rows(), 26, "{}", text(&whole));
    assert_eq!(drawn.rows(), 23, "{}", text(&drawn));
    assert_eq!(give, third);
    let drawn = text(&drawn);
    assert!(
        drawn.contains("  FAILED: remapped I/O APIC (expected here)\n  FAILED: speculation controls\n    These guards"),
        "{drawn}"
    );
    let (whole, drawn, give) = as_drawn(both, WORKED, Known::NOTHING, 22);
    assert_eq!(whole.rows(), 24, "{}", text(&whole));
    assert_eq!(drawn.rows(), 19, "{}", text(&drawn));
    assert_eq!(
        give,
        GiveWay {
            other_texts: true,
            ..third
        }
    );
    let drawn = text(&drawn);
    assert!(
        drawn.contains(
            "  FAILED: remapped I/O APIC\n  FAILED: speculation controls\n  The full record is in "
        ),
        "{drawn}"
    );
}

/// Step 5, and what never gives way: the names fold into "And N more FAILED", one by one, and nothing else of the page
/// goes, however few rows there are.
#[test]
fn then_the_names_and_nothing_else() {
    let rows = [
        Proof::RustProgram,
        Proof::IsolationExample,
        Proof::MessagesExample,
        Proof::Nvme,
        Proof::NetworkCard,
    ];
    let rest: Vec<Proof> = Proof::ALL
        .iter()
        .copied()
        .filter(|proof| !rows.contains(proof))
        .collect();
    let tally = all_but(&rest);
    let (whole, drawn, give) = as_drawn(tally, WORKED, Known::NOTHING, 21);
    assert_eq!(whole.rows(), 24, "{}", text(&whole));
    assert_eq!(drawn.rows(), 21, "{}", text(&drawn));
    assert_eq!(give.names, 3);
    let count = tally.failures().count();
    let drawn = text(&drawn);
    let more = format!(
        "  And {} more FAILED. The end of the full record names them all.\n",
        count - 3
    );
    assert!(drawn.contains(&more), "{drawn}");
    assert_eq!(drawn.matches("  FAILED: ").count(), 3, "{drawn}");
    // Nothing more can give way at last: what is left is the result, the six rows, the record's row, the row on
    // reporting, the rows on leaving and "NEVER".
    let (_, least, give) = as_drawn(tally, WORKED, Known::NOTHING, 1);
    assert_eq!(give.names, 0);
    let least = text(&least);
    assert!(!least.contains("  FAILED: "), "{least}");
    let all = format!(
        "  And {count} more FAILED. The end of the full record names them all.\n  The full record is in "
    );
    assert!(least.contains(&all), "{least}");
    let whole = text(&whole);
    for row in whole
        .lines()
        .filter(|row| !row.starts_with("  FAILED: ") && !row.starts_with("  And "))
    {
        assert!(least.contains(row), "{row:?}: {least}");
    }
}

/// Every last page of the boots that the fit test draws, on every machine that [`Known`] can name: one that fits as it
/// is stays exactly as it is, and one that does not gives way and fits (TASKS item 269). Counted again with TASKS
/// item 282's results in two rows and item 288's checks not checked: how many pages each step of giving way takes.
#[test]
fn a_last_page_that_fits_stays_as_it_is_and_one_that_does_not_gives_way() {
    let hosts = [Host::Nobody, Host::Kvm, Host::Software, Host::Other];
    let controls = [
        Controls::All,
        Controls::Some,
        Controls::None,
        Controls::AllButVerwClear,
        Controls::AllButVerwClearNever,
        Controls::Wrong,
    ];
    let filters = [Filter::NotAsked, Filter::AsUnderKvm, Filter::Otherwise];
    let mut knowns = Vec::new();
    for host in hosts {
        for controls in controls {
            for filter in filters {
                knowns.push(Known {
                    host,
                    controls,
                    filter,
                });
            }
        }
    }
    let rows = [
        Proof::RustProgram,
        Proof::IsolationExample,
        Proof::MessagesExample,
        Proof::Nvme,
        Proof::NetworkCard,
    ];
    let rest: Vec<Proof> = Proof::ALL
        .iter()
        .copied()
        .filter(|proof| !rows.contains(proof))
        .collect();
    let mut tallies = vec![
        all_but(Proof::ALL),
        all_but(&[]),
        Tally::new(),
        all_but(&rest),
    ];
    let mut half = Tally::new();
    for &proof in &Proof::ALL[..Proof::ALL.len() / 2] {
        half.record(proof, (proof as usize).is_multiple_of(2));
    }
    tallies.push(half);
    for &proof in Proof::ALL {
        tallies.push(all_but(&[proof]));
        tallies.push(all_but(&[proof, Proof::SpeculationControls]));
        tallies.push(all_but(&[proof, Proof::IoApicRemapped]));
        tallies.push(all_but(&[
            proof,
            Proof::SpeculationControls,
            Proof::IoApicRemapped,
        ]));
    }
    let unmeasured_too: Vec<Tally> = tallies
        .iter()
        .filter(|tally| tally.ran(Proof::WaitTiming))
        .map(|&tally| unmeasured(tally))
        .collect();
    tallies.extend(unmeasured_too);
    tallies.push(unmeasured(all_but(&rest)));
    // Each of them again on a network that is not QEMU's own, where the network card's check passed (TASKS item 288).
    let unchecked_too: Vec<Tally> = tallies
        .iter()
        .filter(|tally| tally.passed(Proof::NetworkCard))
        .map(|&tally| unchecked(tally))
        .collect();
    tallies.extend(unchecked_too);
    let nothing = Found {
        disk: Disk::ReadOnly,
        network_card: false,
        picture: Picture::NotTested,
        others: NO_OTHERS,
        memory: None,
    };
    let founds: Vec<Found> = not_whole().into_iter().chain([WORKED, nothing]).collect();
    // Nothing given way, and each step with all those before it. A page that folds names is counted last.
    let step_1 = GiveWay {
        gap: true,
        ..GiveWay::NOTHING
    };
    let step_2 = GiveWay {
        unmeasured_text: true,
        ..step_1
    };
    let step_3 = GiveWay {
        expected_texts: true,
        ..step_2
    };
    let step_4 = GiveWay {
        other_texts: true,
        ..step_3
    };
    let steps = [GiveWay::NOTHING, step_1, step_2, step_3, step_4];
    // Each machine on a thread of its own: there are some millions of pages, each drawn twice.
    let counts: Vec<[usize; 6]> = std::thread::scope(|scope| {
        let each: Vec<_> = knowns
            .iter()
            .map(|&known| {
                let (tallies, founds) = (&tallies, &founds);
                scope.spawn(move || {
                    let mut counts = [0; 6];
                    for &found in founds {
                        for &tally in tallies {
                            let (whole, drawn, give) = as_drawn(tally, found, known, LAST_ROWS);
                            assert!(
                                !drawn.lost() && drawn.rows() <= LAST_ROWS,
                                "{}",
                                text(&drawn)
                            );
                            if !whole.lost() && whole.rows() <= LAST_ROWS {
                                assert_eq!(give, GiveWay::NOTHING);
                                assert_eq!(drawn, whole);
                            } else {
                                assert_ne!(give, GiveWay::NOTHING, "{}", text(&whole));
                            }
                            let step = steps.iter().position(|&step| step == give);
                            counts[step.unwrap_or(steps.len())] += 1;
                        }
                    }
                    counts
                })
            })
            .collect();
        each.into_iter().map(|one| one.join().unwrap()).collect()
    });
    let counts = counts.iter().fold([0; 6], |mut sum, each| {
        for (sum, each) in sum.iter_mut().zip(each) {
            *sum += each;
        }
        sum
    });
    let pages: usize = counts.iter().sum();
    println!(
        "{pages} pages: {counts:?} fit as they are, gave way at steps 1 to 4, and folded names"
    );
    assert_eq!(pages, knowns.len() * founds.len() * tallies.len());
    assert_eq!(pages, 3_324_024);
    // Step 3's are the eight of KVM's filter expected beside "speculation controls" not expected: the boot's two
    // failures, in four of the tallies, on KVM whose processors offer every control or a wrong mix of them.
    assert_eq!(counts, [3_297_745, 21_501, 4_770, 8, 0, 0]);
}

/// The result follows each failure that this machine expects (TASKS item 282, in the HCI Architect's words): the four
/// forms of before unchanged, a mark in brackets where the result asks for a report, and no mark at all where one of
/// TASKS item 253's four conditions holds.
#[test]
fn the_result_marks_each_failure_that_is_expected_here() {
    use Proof::{IoApicRemapped, SpeculationControls};
    let total = Proof::ALL.len();
    let passed = |n: usize| format!("{} of {total} checks passed. ", total - n);
    let cases = [
        (
            all_but(&[]),
            SOFTWARE,
            format!("all {total} checks passed."),
        ),
        (
            unmeasured(all_but(&[])),
            SOFTWARE,
            format!("{}1 not measured. Please report it.", passed(1)),
        ),
        (
            all_but(&[SpeculationControls]),
            SOFTWARE,
            format!("{}1 FAILED, as expected here.", passed(1)),
        ),
        (
            all_but(&[SpeculationControls, IoApicRemapped]),
            KVM,
            format!("{}2 FAILED, as expected here.", passed(2)),
        ),
        (
            unmeasured(all_but(&[SpeculationControls])),
            SOFTWARE,
            format!(
                "{}1 FAILED (expected here), 1 not measured. Please report it.",
                passed(2)
            ),
        ),
        (
            unmeasured(all_but(&[SpeculationControls, IoApicRemapped])),
            KVM,
            format!(
                "{}2 FAILED (expected here), 1 not measured. Please report it.",
                passed(3)
            ),
        ),
        (
            all_but(&[SpeculationControls, IoApicRemapped]),
            SOFTWARE,
            format!(
                "{}2 FAILED (1 of them expected here). Please report it.",
                passed(2)
            ),
        ),
        (
            unmeasured(all_but(&[SpeculationControls, IoApicRemapped])),
            SOFTWARE,
            format!(
                "{}2 FAILED (1 of them expected here), 1 not measured. Please report it.",
                passed(3)
            ),
        ),
        (
            all_but(&[IoApicRemapped]),
            SOFTWARE,
            format!("{}1 FAILED. Please report it.", passed(1)),
        ),
        (
            unmeasured(all_but(&[IoApicRemapped])),
            SOFTWARE,
            format!("{}1 FAILED, 1 not measured. Please report it.", passed(2)),
        ),
    ];
    for (tally, known, result) in cases {
        let [shown, recorded] = results(tally, WORKED, known);
        assert_eq!(shown, result);
        assert_eq!(recorded, result);
        assert_eq!(is_good(&shown), !shown.ends_with(REPORT), "{shown}");
        // No new form ends as a good one does, which the start files and `is_good` read.
        assert!(
            is_good(&shown) || !shown.ends_with("expected here."),
            "{shown}"
        );
        let page = text(&last_on(tally, WORKED, known));
        // Each failure that this machine expects keeps its mark and its machine's text; no other has either.
        for proof in tally.failures() {
            let expected = known.expects(proof);
            let row = format!("  FAILED: {} (expected here)\n", proof.name());
            assert_eq!(page.contains(&row), expected, "{page}");
            if expected && tally.failures().count() + tally.unmeasured_ones().count() <= 2 {
                let text = explanation(proof, Some(known.host), known.controls).unwrap();
                let first = text.lines().next().unwrap();
                assert!(page.contains(&format!("{row}    {first}\n")), "{page}");
            }
        }
        // A result that asks for a report keeps the row that says how.
        assert_eq!(
            page.contains("START-HERE.txt says how to report it."),
            shown.ends_with(REPORT),
            "{page}"
        );
    }
    // TASKS item 253's conditions take every mark away: a part that did not work, or a check that did not run.
    let mixed = unmeasured(all_but(&[SpeculationControls, IoApicRemapped]));
    let mut unrun = Tally::new();
    for &proof in Proof::ALL.iter().filter(|&&proof| proof != IoApicRemapped) {
        unrun.record(proof, proof != SpeculationControls);
    }
    for (tally, found) in not_whole()
        .into_iter()
        .map(|found| (mixed, found))
        .chain([(unmeasured(unrun), WORKED)])
    {
        let page = text(&last_on(tally, found, SOFTWARE));
        assert!(!page.contains("expected"), "{page}");
    }
}
