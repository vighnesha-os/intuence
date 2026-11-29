use super::*;

const REPOSITORY: &str = "owner/repository";

/// A small `TASKS.md` in the real file's shapes: an old-style line, one marked done, a paragraph
/// between items, a new-style line, the closed list, and entries naming one item, two items, a
/// step and a named task.
const BACKLOG_TEXT: &str = "# Engineering backlog

## Done (branch `m0/toolchain-verification`)

| Task | Result |
|---|---|
| M0 toolchain | Rust pinned |

## Next, in order

1. **NVMe interrupts:** the PCI capability list, MSI-X, and completions that wake a wait queue.
2. **IOMMU (§32):** VT-d under QEMU — **done 2026-11-08**.
    - a sub-bullet, with `<code>` and a <placeholder> outside it
      continued

**A paragraph between items, which belongs to none.**

160. **Panic lints for the kernel and the loader (owner item 376; CLAUDE.md §13; row S13-12). Numbered by the coordinating session on 2026-11-27; not started.**
    - **Why:** the parser crates deny `unwrap`.

## Waiting on the owner

| # | Decision |
|---|---|

## Closed items

One row for each backlog item whose work is finished.

| Item | Closed | Where |
|---|---|---|
| 2 | completed | PR 21 |
| 54 | completed | PR 27 |

## Task contracts

### 18a. The kernel's random-number generator

### 54. The cost ledger's first fill, and ADR-0018 V8's gate

### 76 and 80. `ExceptionReport`'s `Debug`, and a silent refusal

### 143, step 3. Kani's proofs of `onbf-format`'s parts

### 160. Panic lints for the kernel and the loader: the first step, the counts
";

fn items() -> BTreeMap<u32, Item> {
    read_backlog(BACKLOG_TEXT).unwrap()
}

fn lines(text: &[&str]) -> Vec<Line> {
    text.iter()
        .enumerate()
        .map(|(i, l)| (i + 1, (*l).to_string()))
        .collect()
}

fn item(block: &[&str]) -> Item {
    Item {
        block: lines(block),
        entries: Vec::new(),
    }
}

// ------------------------------------------------------------------ the backlog

#[test]
fn the_backlog_is_read_in_its_real_shapes() {
    let items = items();
    let numbers: Vec<u32> = items.keys().copied().collect();
    assert_eq!(numbers, [1, 2, 54, 76, 80, 143, 160]);
    let two = &items[&2];
    assert_eq!(two.block.len(), 3, "{:?}", two.block);
    assert!(two.block[0].1.starts_with("2. **IOMMU"));
    assert_eq!(two.block[2].1, "      continued");
    assert!(
        items
            .values()
            .all(|i| i.block.iter().all(|(_, l)| !l.contains("belongs to none")))
    );
    assert_eq!(items[&160].block.len(), 2);
    assert_eq!(items[&160].entries.len(), 1);
    assert!(items[&54].block.is_empty());
    assert_eq!(items[&76].entries, items[&80].entries);
    assert_eq!(items[&143].entries.len(), 1);
    // A line's number in TASKS.md, from 1.
    let at = BACKLOG_TEXT
        .lines()
        .position(|l| l.starts_with("160. "))
        .unwrap();
    assert_eq!(items[&160].block[0].0, at + 1);
}

#[test]
fn an_entry_names_its_items_and_no_others() {
    assert_eq!(entry_numbers("160. Panic lints"), [160]);
    assert_eq!(entry_numbers("76 and 80. `ExceptionReport`"), [76, 80]);
    assert_eq!(
        entry_numbers("75, 77 and 81. A refused spawn"),
        [75, 77, 81]
    );
    assert_eq!(
        entry_numbers("75, 77, and 81. A refused spawn"),
        [75, 77, 81]
    );
    assert_eq!(entry_numbers("134 and 135. Two checks"), [134, 135]);
    assert_eq!(entry_numbers("143, step 3. Kani's proofs"), [143]);
    assert_eq!(entry_numbers("143, closing note. CI's three jobs"), [143]);
    assert!(entry_numbers("18a. The generator").is_empty());
    assert!(entry_numbers("S3-6. Events, ports").is_empty());
    assert!(entry_numbers("S4-0. 64-bit handles (TASKS item 38)").is_empty());
    assert!(entry_numbers("No number at all").is_empty());
}

#[test]
fn the_backlog_refuses_what_it_cannot_read() {
    assert!(read_backlog("# Engineering backlog\n\n1. **A line outside the list.**\n").is_err());
    let twice = "## Next, in order\n\n7. **One.**\n7. **Two.**\n";
    let problems = read_backlog(twice).unwrap_err();
    assert!(problems[0].contains("two numbered lines"), "{problems:?}");
}

// ------------------------------------------------------------------ titles and bodies

#[test]
fn a_title_is_the_first_sentence_of_the_bold_text() {
    let items = items();
    assert_eq!(title(1, &items[&1]).unwrap(), "TASKS 1: NVMe interrupts");
    assert_eq!(
        title(160, &items[&160]).unwrap(),
        "TASKS 160: Panic lints for the kernel and the loader (owner item 376; CLAUDE.md §13; row S13-12)"
    );
    assert_eq!(
        title(54, &items[&54]).unwrap(),
        "TASKS 54: The cost ledger's first fill, and ADR-0018 V8's gate"
    );
    let dotted = item(&["9. **Reads `a.b` (and §1. x) first. Numbered by the session.**"]);
    assert_eq!(
        title(9, &dotted).unwrap(),
        "TASKS 9: Reads `a.b` (and §1. x) first"
    );
    let plain = item(&["9. No bold text here. And more."]);
    assert_eq!(title(9, &plain).unwrap(), "TASKS 9: No bold text here");
    assert!(title(9, &item(&["9. **Opens and never closes"])).is_err());
    assert!(title(9, &item(&["9. **.**"])).is_err());
    assert!(title(9, &Item::default()).is_err());
}

#[test]
fn a_long_title_is_cut_at_a_word_to_githubs_limit() {
    let words = "word ".repeat(80);
    let long = item(&[&format!("9. **{words}end.**")]);
    let title = title(9, &long).unwrap();
    assert!(
        title.chars().count() <= TITLE_LIMIT,
        "{}",
        title.chars().count()
    );
    assert!(title.ends_with("word…"), "{title}");
    let exact = "x".repeat(TITLE_LIMIT - "TASKS 9: ".len());
    assert_eq!(
        super::title(9, &item(&[&format!("9. **{exact}**")]))
            .unwrap()
            .chars()
            .count(),
        TITLE_LIMIT
    );
}

#[test]
fn a_body_holds_the_marker_the_entries_and_the_text() {
    let items = items();
    let body = body(2, &items[&2], REPOSITORY);
    assert!(
        body.starts_with("<!-- origin-tasks-issue v1 item=2 -->\n"),
        "{body}"
    );
    assert_eq!(marker_item(&body), Some(2));
    assert!(
        body.contains("https://github.com/owner/repository/blob/main/docs/engineering/TASKS.md"),
        "{body}"
    );
    assert!(
        body.contains("**Its entries in `TASKS.md`:** none."),
        "{body}"
    );
    assert!(
        body.contains("2. **IOMMU (§32):** VT-d under QEMU"),
        "{body}"
    );
    // `<` outside code is escaped, and kept inside it.
    assert!(
        body.contains("with `<code>` and a &lt;placeholder> outside it"),
        "{body}"
    );
    let with_entry = super::body(160, &items[&160], REPOSITORY);
    assert!(
        with_entry.contains("- 160\\. Panic lints for the kernel and the loader: the first step"),
        "{with_entry}"
    );
    let entry_only = super::body(54, &items[&54], REPOSITORY);
    assert!(
        entry_only.contains("It has no line in the backlog's list"),
        "{entry_only}"
    );
}

#[test]
fn a_body_names_no_line_number_so_moving_an_item_changes_nothing() {
    let here = item(&["5. **Five.**", "    - a point"]);
    let mut there = here.clone();
    for (at, _) in &mut there.block {
        *at += 400;
    }
    assert_eq!(body(5, &here, REPOSITORY), body(5, &there, REPOSITORY));
}

#[test]
fn code_is_left_as_it_is_and_fences_carry_from_line_to_line() {
    let lines: Vec<String> = ["a <b> `<c>`", "```", "<d>", "```", "``x `<e>` y`` <f>"]
        .iter()
        .map(|l| (*l).to_string())
        .collect();
    assert_eq!(
        escape_outside_code(&lines),
        "a &lt;b> `<c>`\n```\n<d>\n```\n``x `<e>` y`` &lt;f>"
    );
    let open: Vec<String> = vec!["an `unclosed <span".into()];
    assert_eq!(escape_outside_code(&open), "an `unclosed &lt;span");
}

// ------------------------------------------------------------------ the closed list

#[test]
fn the_closed_list_is_read_and_its_mistakes_refused() {
    let closed = read_closed(BACKLOG_TEXT).unwrap();
    assert_eq!(closed.len(), 2);
    assert_eq!(closed[&2], Reason::Completed);
    let table =
        |rows: &str| format!("## Closed items\n\n| Item | Closed | Where |\n|---|---|---|\n{rows}");
    assert_eq!(
        read_closed(&table("| 9 | not planned | withdrawn |\n")).unwrap()[&9],
        Reason::NotPlanned
    );
    assert!(read_closed(&table("")).unwrap().is_empty());
    for (text, says) in [
        ("# No section\n".to_string(), "no `## Closed items` section"),
        ("## Closed items\n\nNo table.\n".to_string(), "has no table"),
        (
            "## Closed items\n\n| Item | State |\n|---|---|\n".to_string(),
            "must open with",
        ),
        (
            "## Closed items\n\n| Item | Closed | Where |\n| 2 | completed | PR 1 |\n".to_string(),
            "needs `|---|---|---|`",
        ),
        (table("| x | completed | PR 1 |\n"), "is not a number"),
        (
            table("| 2 | done | PR 1 |\n"),
            "neither `completed` nor `not planned`",
        ),
        (table("| 2 | completed |  |\n"), "says nothing of where"),
        (
            table("| 2 | completed | PR 1 |\n| 2 | completed | PR 2 |\n"),
            "two rows",
        ),
        (table("| 2 | completed |\n"), "without three cells"),
    ] {
        let problems = read_closed(&text).unwrap_err();
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
}

// ------------------------------------------------------------------ each item's issue

#[test]
fn each_item_gets_its_issue_and_closed_ones_are_closed() {
    let desired = desired(BACKLOG_TEXT, REPOSITORY).unwrap();
    let state = |n: u32| desired.iter().find(|d| d.item == n).unwrap().state;
    assert_eq!(desired.len(), 7);
    assert_eq!(state(1), State::Open);
    assert_eq!(state(2), State::Closed(Reason::Completed));
    assert_eq!(state(54), State::Closed(Reason::Completed));
    assert!(desired.iter().all(|d| d.labels == ["task"]));
}

#[test]
fn the_plan_refuses_a_closed_row_for_no_item_and_a_bad_repository() {
    let text = BACKLOG_TEXT.replace("| 54 | completed | PR 27 |", "| 999 | completed | PR 27 |");
    let problems = desired(&text, REPOSITORY).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("TASKS item 999, which TASKS.md does not hold")),
        "{problems:?}"
    );
    assert!(desired(BACKLOG_TEXT, "no-slash").is_err());
    assert!(desired(BACKLOG_TEXT, "owner/name with space").is_err());
}

#[test]
fn a_body_over_githubs_limit_is_refused() {
    let long = format!("    - {}", "x".repeat(BODY_LIMIT));
    let text = BACKLOG_TEXT.replace("    - **Why:** the parser crates deny `unwrap`.", &long);
    let problems = desired(&text, REPOSITORY).unwrap_err();
    assert!(
        problems.iter().any(|p| p.contains("over GitHub's 65536")),
        "{problems:?}"
    );
}

#[test]
fn a_label_outside_the_list_is_refused() {
    assert!(unknown_labels(1, &["task".to_string()]).is_empty());
    let problems = unknown_labels(1, &["area: kernel".to_string(), "task".to_string()]);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("`area: kernel`"), "{problems:?}");
    assert_eq!(LABELS, ["task"]);
}

// ------------------------------------------------------------------ private text

fn kinds(line: &str) -> Vec<&'static str> {
    let mut fence = false;
    let outside: String = segments(line, &mut fence)
        .into_iter()
        .map(|(code, part)| {
            if code {
                " ".repeat(part.len())
            } else {
                part.to_string()
            }
        })
        .collect();
    private_kinds(line, &outside)
}

#[test]
fn private_and_outward_text_is_found() {
    for (line, kind) in [
        ("under /Users/alice/.rustup", "home folder"),
        ("`/home/bob/work`", "home folder"),
        ("C:\\Users\\carol\\Desktop", "home folder"),
        ("~/Library/Application Support/Claude/x", "notes folder"),
        ("the side-session-notes folder", "notes folder"),
        ("session local_ae64ddf9-9cfc", "notes folder"),
        ("write to a.b+c@example.com", "email"),
        ("QEMU's 10.0.2.15.", "IPv4"),
        ("`52:54:00:12:34:56`", "MAC"),
        ("aa-bb-cc-dd-ee-ff", "MAC"),
        ("fe80::1 on the link", "IPv6"),
        ("1:2:3:4:5:6:7:8", "IPv6"),
        ("-----BEGIN OPENSSH PRIVATE KEY-----", "key"),
        ("ghp_0123456789abcdefghijABCD", "key"),
        ("AKIAABCDEFGHIJKLMNOP", "key"),
        ("github_pat_x", "key"),
        ("ask @someone", "mention"),
        ("(@someone)", "mention"),
        ("see #12", "reference"),
        ("owner/repo#12", "reference"),
        ("GH-12", "reference"),
        ("https://github.com/o/r/issues/3", "reference"),
        ("https://github.com/o/r/pull/3", "reference"),
    ] {
        let found = kinds(line);
        assert!(
            found.iter().any(|k| k.contains(kind)),
            "{line:?} should be refused as {kind}: {found:?}"
        );
    }
}

#[test]
fn ordinary_text_is_not_refused() {
    for line in [
        "`/Users/<account>/.rustup/toolchains/1.99.1/lib`",
        "under /Users/ on macOS",
        "/home/someone/x",
        "`~/.rustup`, `/var/folders/...`",
        "Rust 1.100.0 and QEMU 11.1.3, on 2026-11-29 at 22:13:20",
        "`origin_frame::random`, `u8::is_ascii_digit`, `a::b`",
        "the documentation addresses 192.0.2.1, 198.51.100.7 and 203.0.113.9",
        "00-00-5E-00-53-01 and 2001:db8::1",
        "x86-64-v3 and ADR-0018 V8, with `@mention` and `#12` inside code",
        "an HTML entity &#64; and `owner/repo#12` in code",
        "https://github.com/actions/runner-images",
        "noreply mail is not written here",
        "item 34, PR 67, TASKS item 160",
    ] {
        assert!(kinds(line).is_empty(), "{line:?}: {:?}", kinds(line));
    }
}

#[test]
fn a_problem_names_the_line_and_never_the_matched_text() {
    let private = item(&[
        "34. **The logs.**",
        "    - at `~/Library/Application Support/Claude/side-session-notes/local_ae64ddf9-1/`",
        "    - and /Users/alice/x",
    ]);
    let problems = private_text(34, &private);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("TASKS.md line 2"), "{problems:?}");
    assert!(problems[1].contains("TASKS.md line 3"), "{problems:?}");
    for problem in &problems {
        assert!(
            !problem.contains("alice") && !problem.contains("ae64"),
            "{problem}"
        );
    }
    let text = BACKLOG_TEXT.replace(
        "the parser crates deny `unwrap`.",
        "the logs are at ~/Library/Application Support/Claude/side-session-notes/.",
    );
    let refused = desired(&text, REPOSITORY).unwrap_err();
    assert!(
        refused
            .iter()
            .any(|p| p.contains("TASKS item 160's text names the coordination notes folder")),
        "{refused:?}"
    );
}

#[test]
fn a_fence_in_the_block_does_not_hide_an_entry() {
    let mut fenced = item(&["9. **Nine.**", "    ```", "    @inside-a-fence"]);
    assert!(private_text(9, &fenced).is_empty());
    fenced.entries = vec![(40, "9. Nine, asking @someone".to_string())];
    let problems = private_text(9, &fenced);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("line 40"), "{problems:?}");
}

// ------------------------------------------------------------------ GitHub's lists

fn issue_json(number: u64, author: &str, body: &str, state: &str, labels: &[&str]) -> Json {
    Json::Object(vec![
        ("number".into(), Json::Number(number.to_string())),
        ("title".into(), Json::String(format!("title {number}"))),
        ("body".into(), Json::String(body.into())),
        ("state".into(), Json::String(state.into())),
        (
            "user".into(),
            Json::Object(vec![("login".into(), Json::String(author.into()))]),
        ),
        (
            "labels".into(),
            Json::Array(
                labels
                    .iter()
                    .map(|l| Json::Object(vec![("name".into(), Json::String((*l).into()))]))
                    .collect(),
            ),
        ),
    ])
}

#[test]
fn a_listing_keeps_only_this_tools_issues() {
    let mut pull = issue_json(5, BOT, &format!("{MARKER}1{MARKER_END}\n"), "open", &[]);
    if let Json::Object(fields) = &mut pull {
        fields.push((
            "pull_request".into(),
            Json::Object(vec![("url".into(), Json::String("x".into()))]),
        ));
    }
    let mut null_body = issue_json(6, BOT, "", "open", &[]);
    if let Json::Object(fields) = &mut null_body {
        fields.retain(|(k, _)| k != "body");
        fields.push(("body".into(), Json::Null));
    }
    let page = Json::Array(vec![
        issue_json(
            1,
            BOT,
            &format!("{MARKER}1{MARKER_END}\ntext"),
            "open",
            &["task"],
        ),
        issue_json(
            2,
            "a-person",
            &format!("{MARKER}1{MARKER_END}\n"),
            "open",
            &[],
        ),
        issue_json(
            3,
            BOT,
            &format!("{MARKER}2{MARKER_END}\n"),
            "closed",
            &["task"],
        ),
        issue_json(4, "a-person", "a report", "open", &["bug"]),
        pull,
        null_body,
    ])
    .to_text();
    let mut listing = Listing::default();
    assert_eq!(read_issues(&page, &mut listing).unwrap(), 6);
    let numbers: Vec<u64> = listing.ours.iter().map(|i| i.number).collect();
    assert_eq!(numbers, [1, 3]);
    assert!(listing.ours[0].open && !listing.ours[1].open);
    assert_eq!(listing.ours[1].item, 2);
    assert_eq!(listing.people_with_marker, 1);
    assert_eq!(listing.pull_requests, 1);
    assert!(read_issues("{}", &mut listing).is_err());
    assert!(read_issues("[{\"number\":1", &mut listing).is_err());
}

#[test]
fn a_marker_must_open_the_body() {
    assert_eq!(marker_item(&format!("{MARKER}17{MARKER_END}\n")), Some(17));
    assert_eq!(marker_item(&format!("text\n{MARKER}17{MARKER_END}")), None);
    assert_eq!(marker_item(&format!("{MARKER}x{MARKER_END}")), None);
    assert_eq!(marker_item(&format!("{MARKER}17")), None);
}

// ------------------------------------------------------------------ the plan

fn want(item: u32, state: State) -> Desired {
    Desired {
        item,
        title: format!("TASKS {item}: title"),
        body: format!("{MARKER}{item}{MARKER_END}\nbody {item}\n"),
        labels: vec!["task".into()],
        state,
    }
}

fn have(number: u64, of: &Desired, open: bool) -> Existing {
    Existing {
        number,
        item: of.item,
        title: of.title.clone(),
        body: of.body.clone(),
        open,
        labels: of.labels.clone(),
    }
}

fn edits(changes: &[Change]) -> Vec<&Edit> {
    changes
        .iter()
        .filter_map(|c| match c {
            Change::Edit(e) => Some(e),
            Change::Create(_) => None,
        })
        .collect()
}

#[test]
fn the_plan_creates_open_items_only() {
    let wanted = [
        want(1, State::Open),
        want(2, State::Closed(Reason::Completed)),
    ];
    let changes = plan(&wanted, &[]).unwrap();
    assert_eq!(changes, [Change::Create(wanted[0].clone())]);
}

#[test]
fn the_plan_leaves_a_matching_issue_alone() {
    let wanted = [want(1, State::Open)];
    let mut issue = have(10, &wanted[0], true);
    issue.body = issue.body.replace('\n', "\r\n") + "  \n";
    issue.labels.push("area: kernel".into());
    assert!(plan(&wanted, &[issue]).unwrap().is_empty());
}

#[test]
fn the_plan_edits_what_changed_and_keeps_a_persons_labels() {
    let wanted = [want(1, State::Open)];
    let mut issue = have(10, &wanted[0], true);
    issue.title = "TASKS 1: an old title".into();
    issue.body = "an old body".into();
    issue.labels = vec!["area: kernel".into()];
    let changes = plan(&wanted, &[issue]).unwrap();
    let edit = edits(&changes)[0];
    assert_eq!(edit.number, 10);
    assert_eq!(edit.title.as_deref(), Some("TASKS 1: title"));
    assert!(edit.body.is_some());
    assert_eq!(
        edit.labels.as_deref(),
        Some(["area: kernel".to_string(), "task".to_string()].as_slice())
    );
    assert_eq!(edit.state, None);
}

#[test]
fn the_plan_closes_reopens_and_closes_what_left_the_backlog() {
    let closed = want(1, State::Closed(Reason::NotPlanned));
    let open = want(2, State::Open);
    let gone = want(3, State::Open);
    let wanted = [closed.clone(), open.clone()];
    let changes = plan(
        &wanted,
        &[
            have(10, &closed, true),
            have(11, &open, false),
            have(12, &gone, true),
        ],
    )
    .unwrap();
    let edits = edits(&changes);
    assert_eq!(edits.len(), 3);
    assert_eq!(edits[0].state, Some(State::Closed(Reason::NotPlanned)));
    assert_eq!(edits[1].state, Some(State::Open));
    assert!(
        edits[1].why[0].contains("the backlog decides"),
        "{:?}",
        edits[1].why
    );
    assert_eq!(
        (edits[2].number, edits[2].state),
        (12, Some(State::Closed(Reason::NotPlanned)))
    );
    // A closed issue whose item is closed stays as it is.
    assert!(
        plan(std::slice::from_ref(&closed), &[have(10, &closed, false)])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn two_generated_issues_for_one_item_refuse_the_plan() {
    let wanted = [want(1, State::Open), want(2, State::Open)];
    let problems = plan(
        &wanted,
        &[have(10, &wanted[0], true), have(14, &wanted[0], false)],
    )
    .unwrap_err();
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("#10, #14"), "{problems:?}");
}

#[test]
fn each_change_is_one_request() {
    let created = want(1, State::Open);
    let (method, path, body) = request(&Change::Create(created.clone()));
    assert_eq!((method, path.as_str()), ("POST", "issues"));
    let body = Json::parse(&body).unwrap();
    assert_eq!(
        body.get("title").and_then(Json::as_str),
        Some(created.title.as_str())
    );
    assert_eq!(
        body.get("body").and_then(Json::as_str),
        Some(created.body.as_str())
    );
    assert_eq!(
        body.get("labels"),
        Some(&Json::Array(vec![Json::String("task".into())]))
    );
    let close = Change::Edit(Edit {
        number: 7,
        item: 1,
        state: Some(State::Closed(Reason::Completed)),
        ..Edit::default()
    });
    let (method, path, body) = request(&close);
    assert_eq!((method, path.as_str()), ("PATCH", "issues/7"));
    assert_eq!(body, r#"{"state":"closed","state_reason":"completed"}"#);
    let reopen = Change::Edit(Edit {
        number: 7,
        item: 1,
        state: Some(State::Open),
        ..Edit::default()
    });
    assert_eq!(
        request(&reopen).2,
        r#"{"state":"open","state_reason":"reopened"}"#
    );
    let not_planned = Change::Edit(Edit {
        number: 7,
        item: 1,
        state: Some(State::Closed(Reason::NotPlanned)),
        ..Edit::default()
    });
    assert!(request(&not_planned).2.contains("\"not_planned\""));
}

#[test]
fn gh_is_asked_one_request_at_a_time() {
    assert_eq!(
        gh_arguments(None, "repos/o/r/labels?page=1"),
        ["api", "repos/o/r/labels?page=1"]
    );
    assert_eq!(
        gh_arguments(Some("PATCH"), "repos/o/r/issues/7"),
        [
            "api",
            "--method",
            "PATCH",
            "repos/o/r/issues/7",
            "--input",
            "-"
        ]
    );
}

#[test]
fn the_live_modes_refuse_outside_github_actions() {
    assert!(guard(None, Some(REPOSITORY)).is_err());
    assert!(guard(Some("false"), Some(REPOSITORY)).is_err());
    assert!(guard(Some("true"), None).is_err());
    assert!(guard(Some("true"), Some("not a repository")).is_err());
    assert_eq!(guard(Some("true"), Some(REPOSITORY)).unwrap(), REPOSITORY);
}

#[test]
fn the_dry_run_names_the_repository_of_the_origin_remote() {
    for url in [
        "https://github.com/owner/repository.git",
        "https://github.com/owner/repository",
        "git@github.com:owner/repository.git",
        "ssh://git@github.com/owner/repository.git",
    ] {
        assert_eq!(remote_repository(url).as_deref(), Some(REPOSITORY), "{url}");
    }
    assert_eq!(
        remote_repository("https://example.com/owner/repository"),
        None
    );
    assert_eq!(remote_repository("https://github.com/owner"), None);
}

#[test]
fn the_summary_counts_each_kind_of_change() {
    let one = want(1, State::Open);
    let changes = [
        Change::Create(one.clone()),
        Change::Edit(Edit {
            number: 3,
            item: 2,
            state: Some(State::Open),
            why: vec!["reopened"],
            ..Edit::default()
        }),
        Change::Edit(Edit {
            number: 4,
            item: 3,
            state: Some(State::Closed(Reason::Completed)),
            why: vec!["closed"],
            ..Edit::default()
        }),
    ];
    assert_eq!(
        summary(&changes),
        "1 to create, 2 to edit (1 closing, 1 reopening)"
    );
    let text = describe(&changes);
    assert!(text.contains("=== create: TASKS 1: title ==="), "{text}");
    assert!(text.contains("=== edit: #3 (TASKS 2) ==="), "{text}");
}

// ------------------------------------------------------------------ against a fake GitHub

/// GitHub's issues and labels in memory, answering the calls `read_live` and `apply` make, and
/// failing the write numbered `fail_at` (from 1) if it is set.
#[derive(Debug, Default)]
struct FakeGithub {
    issues: Vec<Json>,
    labels: Vec<String>,
    writes: usize,
    pauses: Vec<Duration>,
    gets: Vec<String>,
    fail_at: Option<usize>,
}

impl FakeGithub {
    fn with_labels(labels: &[&str]) -> Self {
        Self {
            labels: labels.iter().map(|l| (*l).to_string()).collect(),
            ..Self::default()
        }
    }

    fn page_of(entries: &[Json], query: &str) -> String {
        let field = |name: &str| {
            query
                .split('&')
                .find_map(|kv| kv.strip_prefix(&format!("{name}=")))
                .and_then(|v| v.parse::<usize>().ok())
        };
        let per_page = field("per_page").unwrap_or(30);
        let page = field("page").unwrap_or(1);
        Json::Array(
            entries
                .iter()
                .skip((page - 1) * per_page)
                .take(per_page)
                .cloned()
                .collect(),
        )
        .to_text()
    }

    fn issue_mut(&mut self, number: u64) -> Option<&mut Vec<(String, Json)>> {
        self.issues.iter_mut().find_map(|issue| match issue {
            Json::Object(fields)
                if fields
                    .iter()
                    .any(|(k, v)| k == "number" && v.as_u64() == Some(number)) =>
            {
                Some(fields)
            }
            _ => None,
        })
    }
}

impl Api for FakeGithub {
    fn get(&mut self, path: &str) -> Result<String> {
        self.gets.push(path.to_string());
        let (route, query) = path.split_once('?').unwrap_or((path, ""));
        if route.ends_with("/issues") {
            let state = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("state="))
                .unwrap_or("open");
            let listed: Vec<Json> = self
                .issues
                .iter()
                .filter(|i| state == "all" || i.get("state").and_then(Json::as_str) == Some(state))
                .cloned()
                .collect();
            Ok(Self::page_of(&listed, query))
        } else if route.ends_with("/labels") {
            let labels: Vec<Json> = self
                .labels
                .iter()
                .map(|l| Json::Object(vec![("name".into(), Json::String(l.clone()))]))
                .collect();
            Ok(Self::page_of(&labels, query))
        } else {
            Err(format!("the fake does not know {path}"))
        }
    }

    fn send(&mut self, method: &str, path: &str, body: &str) -> Result<String> {
        self.writes += 1;
        if self.fail_at == Some(self.writes) {
            return Err("HTTP 403: secondary rate limit".into());
        }
        let fields = match Json::parse(body).map_err(|e| e.to_string())? {
            Json::Object(fields) => fields,
            _ => return Err("not an object".into()),
        };
        let field = |name: &str| {
            fields
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        };
        match method {
            "POST" => {
                let number = self.issues.len() as u64 + 1;
                let labels: Vec<String> = field("labels")
                    .and_then(|l| {
                        l.as_array().map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                    })
                    .unwrap_or_default();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                let mut issue = issue_json(
                    number,
                    BOT,
                    field("body").as_ref().and_then(Json::as_str).unwrap_or(""),
                    "open",
                    &labels,
                );
                if let (Json::Object(f), Some(title)) = (&mut issue, field("title")) {
                    f.retain(|(k, _)| k != "title");
                    f.push(("title".into(), title));
                }
                self.issues.push(issue);
                Ok(format!("{{\"number\":{number}}}"))
            }
            "PATCH" => {
                let number: u64 = path
                    .rsplit('/')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("no number in the path")?;
                let issue = self.issue_mut(number).ok_or("no such issue")?;
                for (key, value) in fields {
                    if key == "state_reason" {
                        continue;
                    }
                    let value = if key == "labels" {
                        Json::Array(
                            value
                                .as_array()
                                .unwrap_or(&[])
                                .iter()
                                .map(|l| Json::Object(vec![("name".into(), l.clone())]))
                                .collect(),
                        )
                    } else {
                        value
                    };
                    issue.retain(|(k, _)| *k != key);
                    issue.push((key, value));
                }
                Ok(format!("{{\"number\":{number}}}"))
            }
            other => Err(format!("the fake does not know {other}")),
        }
    }

    fn pause(&mut self, how_long: Duration) {
        self.pauses.push(how_long);
    }
}

/// One run of the live mode against the fake: read, plan, refuse missing labels, apply.
fn run(github: &mut FakeGithub, desired: &[Desired]) -> Result<(usize, usize)> {
    let (listing, labels) = read_live(&mut *github, REPOSITORY)?;
    let changes = plan(desired, &listing.ours).map_err(|p| p.join("; "))?;
    let missing = missing_labels(&changes, &labels);
    if !missing.is_empty() {
        return Err(format!("missing labels {missing:?}"));
    }
    let made = apply(&mut *github, REPOSITORY, &changes)?;
    Ok((changes.len(), made))
}

#[test]
fn a_second_run_plans_nothing() {
    let desired = desired(BACKLOG_TEXT, REPOSITORY).unwrap();
    let mut github = FakeGithub::with_labels(&["task", "bug"]);
    github.issues.push(issue_json(
        1,
        "a-person",
        "a report from the form",
        "open",
        &["bug"],
    ));
    assert_eq!(run(&mut github, &desired).unwrap(), (5, 5));
    assert_eq!(run(&mut github, &desired).unwrap(), (0, 0));
    // The person's issue is as it was.
    assert_eq!(
        github.issues[0].get("body").and_then(Json::as_str),
        Some("a report from the form")
    );
    assert!(
        github
            .gets
            .iter()
            .all(|g| !g.contains("/issues?") || g.contains("state=all"))
    );
}

#[test]
fn a_closed_generated_issue_is_found_and_not_made_again() {
    let desired = desired(BACKLOG_TEXT, REPOSITORY).unwrap();
    let mut github = FakeGithub::with_labels(&["task"]);
    run(&mut github, &desired).unwrap();
    // Item 1 closes in the backlog: its issue is closed, and stays the only one.
    let text = BACKLOG_TEXT.replace(
        "| 2 | completed | PR 21 |",
        "| 1 | completed | PR 9 |\n| 2 | completed | PR 21 |",
    );
    let closed = super::desired(&text, REPOSITORY).unwrap();
    assert_eq!(run(&mut github, &closed).unwrap(), (1, 1));
    assert_eq!(run(&mut github, &closed).unwrap(), (0, 0));
    let issues_for_one = github
        .issues
        .iter()
        .filter(|i| i.get("body").and_then(Json::as_str).and_then(marker_item) == Some(1))
        .count();
    assert_eq!(issues_for_one, 1);
}

#[test]
fn a_person_with_the_marker_is_left_alone_and_gets_no_edit() {
    let desired = desired(BACKLOG_TEXT, REPOSITORY).unwrap();
    let mut github = FakeGithub::with_labels(&["task"]);
    let pasted = format!("{MARKER}1{MARKER_END}\nI pasted the marker");
    github
        .issues
        .push(issue_json(1, "a-person", &pasted, "open", &[]));
    run(&mut github, &desired).unwrap();
    assert_eq!(
        github.issues[0].get("body").and_then(Json::as_str),
        Some(pasted.as_str())
    );
    assert_eq!(
        github.issues[0].get("title").and_then(Json::as_str),
        Some("title 1")
    );
}

#[test]
fn a_missing_label_stops_the_run_before_any_write() {
    let desired = desired(BACKLOG_TEXT, REPOSITORY).unwrap();
    let mut github = FakeGithub::with_labels(&["bug"]);
    let refused = run(&mut github, &desired).unwrap_err();
    assert!(refused.contains("task"), "{refused}");
    assert_eq!(github.writes, 0);
    assert!(missing_labels(&[], &BTreeSet::from(["task".to_string()])).is_empty());
}

#[test]
fn the_writes_are_paced_and_capped_and_the_next_run_finishes() {
    let mut text = String::from("## Next, in order\n\n");
    for n in 1..=250 {
        let _ = writeln!(text, "{n}. **Item {n}.**");
    }
    text.push_str("\n## Closed items\n\n| Item | Closed | Where |\n|---|---|---|\n");
    let desired = desired(&text, REPOSITORY).unwrap();
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, &desired).unwrap(), (250, CAP));
    assert_eq!(github.pauses.len(), CAP - 1);
    assert!(github.pauses.iter().all(|p| *p == PACE));
    // 150 issues: two pages of 100 are read.
    assert_eq!(run(&mut github, &desired).unwrap(), (100, 100));
    assert_eq!(run(&mut github, &desired).unwrap(), (0, 0));
    assert_eq!(github.issues.len(), 250);
}

#[test]
fn the_first_error_stops_the_writes() {
    let desired = desired(BACKLOG_TEXT, REPOSITORY).unwrap();
    let mut github = FakeGithub::with_labels(&["task"]);
    github.fail_at = Some(3);
    let refused = run(&mut github, &desired).unwrap_err();
    assert!(refused.contains("after 2 of 5 writes"), "{refused}");
    assert_eq!(github.issues.len(), 2);
    github.fail_at = None;
    assert_eq!(run(&mut github, &desired).unwrap(), (3, 3));
}
