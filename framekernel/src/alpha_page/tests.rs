use super::*;

/// The two pages as `docs/design/ALPHA_SCREENS.md` shows them, and the last page's rows where both checks
/// that have a text failed. `cargo xtask limits-gate` holds the three files to the document: compiled in from
/// there, a change to the document alone would change this crate's tests, and a change to documents alone
/// runs no other job than `check` (TASKS item 229).
const FIRST: &str = include_str!("first.txt");
const LAST: &str = include_str!("last.txt");
const BOTH: &str = include_str!("remapped.txt");

/// `page` as the document shows it, with the two numbers that have grown since it was written.
fn shown(page: &str) -> String {
    let total = Proof::ALL.len();
    page.replace("79 checks", &format!("{total} checks"))
        .replace(": 78 passed", &format!(": {} passed", total - 1))
}

/// A page's rows, each without the blanks at its end.
fn text(page: &Page) -> String {
    let mut text = String::new();
    for row in page.cells().iter().take(page.rows()) {
        text.push_str(std::str::from_utf8(row).unwrap().trim_end());
        text.push('\n');
    }
    text
}

fn first(tally: Tally) -> Page {
    let mut page = Page::new();
    write_first(&mut page, tally).unwrap();
    page
}

fn last(tally: Tally, found: Found) -> Page {
    let mut page = Page::new();
    write_last(&mut page, tally, found).unwrap();
    page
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
};

#[test]
fn the_first_page_is_the_documents() {
    // The document's is a boot that has come to the twelfth check of "Programs".
    let end = Proof::Preemption as usize + 12;
    let mut tally = Tally::new();
    for &proof in &Proof::ALL[..end] {
        tally.record(proof, proof != Proof::SpeculationControls);
    }
    assert_eq!(text(&first(tally)), shown(FIRST));
}

#[test]
fn the_last_page_is_the_documents() {
    let tally = all_but(&[Proof::SpeculationControls]);
    assert_eq!(text(&last(tally, WORKED)), shown(LAST));
}

#[test]
fn a_dot_is_a_check_that_ended_and_a_row_appears_with_its_first() {
    let rows = |page: &Page| -> Vec<String> {
        text(page)
            .lines()
            .skip_while(|line| !line.contains(" checks. A dot means "))
            .skip(1)
            .map(str::to_string)
            .collect()
    };
    let mut tally = Tally::new();
    assert!(rows(&first(tally)).is_empty());
    let mut dots = 0;
    for &proof in Proof::ALL {
        tally.record(proof, true);
        dots += 1;
        let shown = rows(&first(tally));
        assert_eq!(shown.len(), part(proof) + 1, "{proof:?}");
        let now: usize = shown.iter().map(|row| row.matches('.').count()).sum();
        assert_eq!(now, dots, "{proof:?}");
    }
    // The six rows, and what begins each.
    let rows = rows(&first(tally));
    let names: Vec<&str> = rows.iter().map(|row| row[..23].trim()).collect();
    assert_eq!(
        names,
        [
            "1 Memory",
            "2 Clocks",
            "3 Processors",
            "4 Programs",
            "5 Disk and network",
            "6 Other parts"
        ]
    );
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
            if !line.starts_with("            ") {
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
    assert!(page.contains(&format!("\n  {} checks: all passed.\n", Proof::ALL.len())));
    for absent in ["degraded", "FAILED", "did not run"] {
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
        "\n  {total} checks: 9 passed, 1 FAILED, {} did not run.\n",
        total - 10
    )));
    assert!(page.contains("\n  FAILED: clock sources\n"), "{page}");
    for name in ["Programs", "Isolation", "Messages", "Disk", "Network"] {
        let rows = rows(&last(tally, WORKED), name);
        assert_eq!(rows, [format!("  {name:<10}{NOT_RUN}")]);
    }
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
        (Picture::Failed, "FAILED. Arnava OS went on without it."),
    ] {
        assert!(line(Found { picture, ..WORKED }, "Picture").contains(says));
    }
    // What failed says so, whatever else was found.
    for (proof, name, says) in [
        (
            Proof::IsolationExample,
            "Isolation",
            "FAILED. It did not show what it should. Arnava OS went on.",
        ),
        (
            Proof::MessagesExample,
            "Messages",
            "FAILED. It did not show what it should. Arnava OS went on.",
        ),
        (Proof::Nvme, "Disk", "FAILED. Arnava OS went on without it."),
        (
            Proof::NetworkCard,
            "Network",
            "FAILED. Arnava OS went on without it.",
        ),
    ] {
        let row = rows(&last(all_but(&[proof]), WORKED), name);
        assert_eq!(row, [format!("  {name:<10}{says}")]);
    }
}

#[test]
fn the_two_texts_are_the_documents_and_stand_only_where_they_fit() {
    use Proof::{IoApicRemapped, Nvme, Raster, SpeculationControls};
    // The rows between the two empty ones that the failed checks stand between.
    let failures = |failed: &[Proof]| -> String {
        let text = text(&last(all_but(failed), WORKED));
        let rows = text.lines().skip_while(|row| !row.contains("FAILED: "));
        rows.take_while(|row| !row.is_empty())
            .flat_map(|row| [row, "\n"])
            .collect()
    };
    assert_eq!(failures(&[IoApicRemapped, SpeculationControls]), BOTH);
    // Alone it has the same rows, and so it has with another check that has no text.
    let alone = &BOTH[..BOTH.find("  FAILED: speculation").unwrap()];
    assert_eq!(failures(&[IoApicRemapped]), alone);
    assert_eq!(
        failures(&[Nvme, IoApicRemapped]),
        format!("  FAILED: NVMe (no storage)\n{alone}")
    );
    // The short text of the speculation controls is for that pair alone.
    for failed in [
        &[SpeculationControls][..],
        &[Nvme, SpeculationControls],
        &[Raster, SpeculationControls],
    ] {
        let rows = failures(failed);
        assert!(
            rows.contains("QEMU's software processor has none"),
            "{rows}"
        );
        assert!(!rows.contains("Programs are not fully"), "{rows}");
    }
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
    for page in [first(worst), first(all_but(&[]))] {
        assert!(!page.lost());
        assert_eq!(page.rows(), 24);
    }
    let found = [Disk::Written, Disk::ReadOnly, Disk::None]
        .into_iter()
        .flat_map(|disk| [true, false].map(|network_card| (disk, network_card)))
        .flat_map(|(disk, network_card)| {
            [
                Picture::Worked,
                Picture::NotRun,
                Picture::NotTested,
                Picture::Failed,
            ]
            .map(|picture| Found {
                disk,
                network_card,
                picture,
            })
        });
    for found in found {
        let mut tallies = vec![worst, all_but(&[]), Tally::new()];
        // Each check failed alone, and with each of the two that have a text of their own.
        for &proof in Proof::ALL {
            tallies.push(all_but(&[proof]));
            tallies.push(all_but(&[proof, Proof::SpeculationControls]));
            tallies.push(all_but(&[proof, Proof::IoApicRemapped]));
        }
        for tally in tallies {
            let page = last(tally, found);
            assert!(!page.lost(), "{}", text(&page));
            assert!(page.rows() <= 24, "{}", text(&page));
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
        assert!(!text(&page).contains(origin_version::PRODUCT));
    }
    // Not in this module's own text: the pages take it from the one constant.
    let source = include_str!("../alpha_page.rs");
    assert!(!source.contains(PUBLIC_NAME));
}
