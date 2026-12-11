use super::*;

const REPOSITORY: &str = "owner/repository";
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// The committed workflow, which [`workflow_problems`] must pass.
const WORKFLOW_TEXT: &str = include_str!("../../../../.github/workflows/issues.yml");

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

### 143, step 3. Kani's proofs of `vnbf-format`'s parts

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
    assert!(entry_numbers("1.5 GHz parts. Measured").is_empty());
    assert!(entry_numbers("012. A leading zero").is_empty());
    assert!(entry_numbers("No number at all").is_empty());
}

#[test]
fn a_number_is_digits_with_no_sign_and_no_leading_zero() {
    assert_eq!(strict_number("150"), Some(150));
    assert_eq!(strict_number("0"), Some(0));
    for bad in ["", "+12", "012", "-1", "1 2", "x", "99999999999"] {
        assert_eq!(strict_number(bad), None, "{bad:?}");
    }
    assert_eq!(numbered("012. **A line.**"), None);
    assert_eq!(numbered("12. **A line.**"), Some(12));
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
    let body = body(2, &items[&2]);
    assert!(
        body.starts_with("<!-- tasks-issue v1 item=2 -->\n"),
        "{body}"
    );
    assert_eq!(marker_item(&body), Some(2));
    assert!(
        body.contains("](../blob/main/docs/engineering/TASKS.md)"),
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
    assert!(
        body.contains("with `<code>` and a &lt;placeholder> outside it"),
        "{body}"
    );
    let with_entry = super::body(160, &items[&160]);
    assert!(
        with_entry.contains("- 160\\. Panic lints for the kernel and the loader: the first step"),
        "{with_entry}"
    );
    let entry_only = super::body(54, &items[&54]);
    assert!(
        entry_only.contains("It has no line in the backlog's list"),
        "{entry_only}"
    );
}

#[test]
fn a_body_names_no_line_number_and_no_repository() {
    let here = item(&["5. **Five.**", "    - a point"]);
    let mut there = here.clone();
    for (at, _) in &mut there.block {
        *at += 400;
    }
    assert_eq!(body(5, &here), body(5, &there));
    assert!(!body(5, &here).contains("github.com"));
}

#[test]
fn the_generators_own_lines_pass_the_scan() {
    for line in [PREAMBLE, MARKER, "**Its entries in `TASKS.md`:** none."] {
        assert!(
            private_kinds(line).is_empty(),
            "{line}: {:?}",
            private_kinds(line)
        );
    }
}

#[test]
fn code_is_left_as_it_is_and_fences_follow_commonmark() {
    let lines = |text: &[&str]| -> Vec<String> { text.iter().map(|l| (*l).to_string()).collect() };
    assert_eq!(
        escape_outside_code(&lines(&[
            "a <b> `<c>`",
            "```",
            "<d>",
            "```",
            "``x `<e>` y`` <f>"
        ])),
        "a &lt;b> `<c>`\n```\n<d>\n```\n``x `<e>` y`` &lt;f>"
    );
    assert_eq!(
        escape_outside_code(&lines(&["an `unclosed <span"])),
        "an `unclosed &lt;span"
    );
    // A line that opens with an inline triple-backtick span is no fence: its info string holds a
    // backtick.
    assert_eq!(
        escape_outside_code(&lines(&["```x``` is a name", "<after>"])),
        "```x``` is a name\n&lt;after>"
    );
    // A fence closes only on its own character, at least as long.
    assert_eq!(
        escape_outside_code(&lines(&["~~~", "```", "<in>", "~~~", "<out>"])),
        "~~~\n```\n<in>\n~~~\n&lt;out>"
    );
    assert_eq!(
        escape_outside_code(&lines(&["````", "```", "<in>", "````", "<out>"])),
        "````\n```\n<in>\n````\n&lt;out>"
    );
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
        (table("| +2 | completed | PR 1 |\n"), "is not a number"),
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
        (
            format!("{}\n{}", table(""), table("")),
            "a second `## Closed items` section",
        ),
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
    let desired = desired(BACKLOG_TEXT).unwrap();
    let state = |n: u32| desired.iter().find(|d| d.item == n).unwrap().state;
    assert_eq!(desired.len(), 7);
    assert_eq!(state(1), State::Open);
    assert_eq!(state(2), State::Closed(Reason::Completed));
    assert_eq!(state(54), State::Closed(Reason::Completed));
    assert!(desired.iter().all(|d| d.labels == ["task"]));
}

#[test]
fn the_plan_refuses_a_closed_row_for_no_item() {
    let text = BACKLOG_TEXT.replace("| 54 | completed | PR 27 |", "| 999 | completed | PR 27 |");
    let problems = desired(&text).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("TASKS item 999, which TASKS.md does not hold")),
        "{problems:?}"
    );
}

#[test]
fn a_body_over_githubs_limit_is_refused() {
    let long = format!("    - {}", "x".repeat(BODY_LIMIT));
    let text = BACKLOG_TEXT.replace("    - **Why:** the parser crates deny `unwrap`.", &long);
    let problems = desired(&text).unwrap_err();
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

#[test]
fn private_and_outward_text_is_found() {
    for (line, kind) in [
        ("under /Users/alice/.rustup", "home folder"),
        ("`/home/bob/work`", "home folder"),
        ("C:\\Users\\carol\\Desktop", "home folder"),
        ("c:\\users\\carol\\desktop", "home folder"),
        ("~/.claude/projects/-Users-dave-work/memory", "home folder"),
        ("/private/tmp/claude-501/-home-erin-x/", "home folder"),
        ("~/Library/Application Support/Claude/x", "notes folder"),
        ("the side-session-notes folder", "notes folder"),
        ("session local_0a1b2c3d-9cfc", "notes folder"),
        ("write to a.b+c@example.com", "email"),
        ("QEMU's 10.0.2.15.", "IPv4"),
        ("`52:54:00:12:34:56`", "MAC"),
        ("aa-bb-cc-dd-ee-ff", "MAC"),
        ("fe80::1 on the link", "IPv6"),
        ("1:2:3:4:5:6:7:8", "IPv6"),
        ("-----BEGIN OPENSSH PRIVATE KEY-----", "key"),
        ("ghp_0123456789abcdefghijABCD", "key"),
        ("ghu_0123456789abcdefghijABCD", "key"),
        ("ghr_0123456789abcdefghijABCD", "key"),
        ("AKIAABCDEFGHIJKLMNOP", "key"),
        ("github_pat_x", "key"),
        ("sk-ant-api03-0123456789abcdefghij", "key"),
        ("xoxb-0123456789-abc", "key"),
        ("AIzaSyA0123456789abcdefghijklmnopqr", "key"),
        ("glpat-0123456789abcdefghij", "key"),
        ("ask @someone", "mention"),
        ("(@someone)", "mention"),
        ("item 12.@owner", "mention"),
        ("x-@owner", "mention"),
        ("with `@mention` inside code", "mention"),
        ("see #12", "reference"),
        ("`#12` inside code", "reference"),
        ("owner/repo#12", "reference"),
        ("GH-12", "reference"),
        ("https://github.com/o/r/issues/3", "reference"),
        ("https://github.com/o/r/pull/3", "reference"),
        ("an entity &#64;owner", "character reference"),
        ("&#x23;12", "character reference"),
        ("&commat;owner and &NUM;12", "character reference"),
    ] {
        let found = private_kinds(line);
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
        "`intuence_frame::random`, `u8::is_ascii_digit`, `a::b`",
        "the documentation addresses 192.0.2.1, 198.51.100.7 and 203.0.113.9",
        "00-00-5E-00-53-01 and 2001:db8::1",
        "x86-64-v3 and ADR-0018 V8, a non-users-list, a re-home-d word",
        "`#[cfg(test)]` and `#![no_std]`",
        "https://github.com/actions/runner-images",
        "item 34, PR 67, TASKS item 160, &amp; and &lt;",
        "the scratch-partition type GUID 8d4070b7-7072-4d27-9689-81467d6a5735",
        "a task card, `task_0a1b2c3d`, which names nothing about a person",
    ] {
        assert!(
            private_kinds(line).is_empty(),
            "{line:?}: {:?}",
            private_kinds(line)
        );
    }
}

#[test]
fn a_problem_names_the_line_and_never_the_matched_text() {
    let private = item(&[
        "34. **The logs.**",
        "    - at `~/Library/Application Support/Claude/side-session-notes/local_0a1b2c3d-1/`",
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
    let refused = desired(&text).unwrap_err();
    assert!(
        refused
            .iter()
            .any(|p| p.contains("TASKS item 160's text names the coordination notes folder")),
        "{refused:?}"
    );
}

#[test]
fn a_fence_hides_no_mention_and_an_entry_is_scanned_too() {
    let mut fenced = item(&["9. **Nine.**", "    ```", "    @inside-a-fence", "    ```"]);
    assert_eq!(private_text(9, &fenced).len(), 1);
    fenced.block.truncate(1);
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
            "repository_url".into(),
            Json::String(format!("https://api.github.com/repos/{REPOSITORY}")),
        ),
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

fn with(mut issue: Json, key: &str, value: Json) -> Json {
    if let Json::Object(fields) = &mut issue {
        fields.retain(|(k, _)| k != key);
        fields.push((key.into(), value));
    }
    issue
}

fn marker(item: u32) -> String {
    format!("{MARKER}{item}{MARKER_END}\n")
}

#[test]
fn a_listing_keeps_only_this_tools_issues() {
    let pull = with(
        issue_json(5, BOT, &marker(1), "open", &[]),
        "pull_request",
        Json::Object(vec![("url".into(), Json::String("x".into()))]),
    );
    let null_pull = with(
        issue_json(7, BOT, &marker(4), "open", &[]),
        "pull_request",
        Json::Null,
    );
    let null_body = with(issue_json(6, BOT, "", "open", &[]), "body", Json::Null);
    let duplicate = with(
        issue_json(8, BOT, &marker(1), "closed", &[]),
        "state_reason",
        Json::String("duplicate".into()),
    );
    let unmarked = with(
        issue_json(9, BOT, "a body without its marker", "open", &[]),
        "title",
        Json::String("TASKS 3: a title".into()),
    );
    let page = Json::Array(vec![
        issue_json(1, BOT, &(marker(1) + "text"), "open", &["task"]),
        issue_json(2, "a-person", &marker(1), "open", &[]),
        issue_json(3, BOT, &marker(2), "closed", &["task"]),
        issue_json(4, "a-person", "a report", "open", &["bug"]),
        pull,
        null_body,
        null_pull,
        duplicate,
        unmarked,
    ])
    .to_text();
    let mut listing = Listing::default();
    assert_eq!(read_issues(&page, &mut listing).unwrap(), 9);
    let numbers: Vec<u64> = listing.ours.iter().map(|i| i.number).collect();
    assert_eq!(numbers, [1, 3, 7]);
    assert!(listing.ours[0].open && !listing.ours[1].open);
    assert_eq!(listing.ours[1].item, 2);
    assert_eq!(listing.people_with_marker, 1);
    assert_eq!(listing.pull_requests, 1);
    assert_eq!(listing.duplicates, 1);
    assert_eq!(listing.unmarked, [9]);
    // The same entries again, as a page that repeats them would: read once.
    assert_eq!(read_issues(&page, &mut listing).unwrap(), 9);
    assert_eq!(listing.ours.len(), 3);
    assert!(read_issues("{}", &mut listing).is_err());
    assert!(read_issues("[{\"number\":1", &mut listing).is_err());
}

#[test]
fn labels_are_read_as_objects_or_as_strings() {
    let page = Json::Array(vec![with(
        issue_json(1, BOT, &marker(1), "open", &[]),
        "labels",
        Json::Array(vec![
            Json::String("task".into()),
            Json::Object(vec![("name".into(), Json::String("area: kernel".into()))]),
        ]),
    )])
    .to_text();
    let mut listing = Listing::default();
    read_issues(&page, &mut listing).unwrap();
    assert_eq!(listing.ours[0].labels, ["task", "area: kernel"]);
}

#[test]
fn a_marker_must_open_the_body() {
    assert_eq!(marker_item(&marker(17)), Some(17));
    assert_eq!(marker_item(&format!("text\n{}", marker(17))), None);
    assert_eq!(marker_item(&format!("{MARKER}x{MARKER_END}")), None);
    assert_eq!(marker_item(&format!("{MARKER}+17{MARKER_END}")), None);
    assert_eq!(marker_item(&format!("{MARKER}017{MARKER_END}")), None);
    assert_eq!(marker_item(&format!("{MARKER}17")), None);
}

// ------------------------------------------------------------------ the plan

fn want(item: u32, state: State) -> Desired {
    Desired {
        item,
        title: format!("TASKS {item}: title"),
        body: format!("{}body {item}\n", marker(item)),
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
        earlier: false,
    }
}

fn edits(changes: &[Change]) -> Vec<&Edit> {
    changes
        .iter()
        .filter_map(|c| match c {
            Change::Edit(e) => Some(e),
            _ => None,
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
    issue.labels = vec!["area: kernel".into(), "Task".into()];
    assert!(plan(&wanted, &[issue]).unwrap().is_empty());
}

#[test]
fn the_plan_edits_what_changed_and_only_adds_its_label() {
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
    assert_eq!(edit.state, None);
    assert!(changes.contains(&Change::Label {
        number: 10,
        item: 1,
        add: vec!["task".into()],
    }));
    // The edit carries no labels at all, so it cannot remove a person's.
    let (_, _, patch) = request(&Change::Edit(edit.clone()));
    assert!(!patch.contains("labels"), "{patch}");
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
    assert!(problems[0].contains("as a duplicate"), "{problems:?}");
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
    let label = Change::Label {
        number: 7,
        item: 1,
        add: vec!["task".into()],
    };
    assert_eq!(
        request(&label),
        (
            "POST",
            "issues/7/labels".to_string(),
            r#"{"labels":["task"]}"#.to_string()
        )
    );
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
fn the_live_modes_refuse_outside_github_actions_and_with_a_stored_login() {
    let ok = Environment {
        actions: Some("true"),
        repository: Some(REPOSITORY),
        installation_token: true,
        host_set: false,
    };
    assert_eq!(guard(ok).unwrap(), REPOSITORY);
    for bad in [
        Environment {
            actions: None,
            ..ok
        },
        Environment {
            actions: Some("false"),
            ..ok
        },
        Environment {
            repository: None,
            ..ok
        },
        Environment {
            repository: Some("not a repository"),
            ..ok
        },
        Environment {
            installation_token: false,
            ..ok
        },
        Environment {
            host_set: true,
            ..ok
        },
    ] {
        assert!(guard(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_summary_counts_each_kind_of_change() {
    let changes = [
        Change::Create(want(1, State::Open)),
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
        Change::Label {
            number: 5,
            item: 4,
            add: vec!["task".into()],
        },
    ];
    assert_eq!(
        summary(&changes),
        "1 to create, 2 to edit (1 closing, 1 reopening), 1 to label"
    );
    let text = describe(&changes);
    assert!(text.contains("=== create: TASKS 1: title ==="), "{text}");
    assert!(text.contains("=== edit: #3 (TASKS 2) ==="), "{text}");
    assert!(text.contains("=== label: #5 (TASKS 4) ==="), "{text}");
}

// ------------------------------------------------------------------ the workflow

#[test]
fn the_committed_workflow_keeps_its_rules() {
    assert_eq!(workflow_problems(WORKFLOW_TEXT), Vec::<String>::new());
}

#[test]
fn a_workflow_that_could_write_beyond_its_rules_is_refused() {
    for (from, to, says) in [
        (
            "  workflow_dispatch:\n",
            "  workflow_dispatch:\n  pull_request:\n",
            "the triggers",
        ),
        (
            "    branches: [main]\n",
            "    branches: ['**']\n",
            "the triggers",
        ),
        (
            "permissions: {}\n",
            "permissions: write-all\n",
            "the triggers",
        ),
        (
            "  cancel-in-progress: false\n",
            "  cancel-in-progress: true\n",
            "one run at a time",
        ),
        (
            "vars.INTUENCE_ISSUES_APPLY == 'true' && ",
            "",
            "`apply`'s conditions",
        ),
        (
            "      issues: read\n",
            "      issues: write\n",
            "once, to `apply` alone",
        ),
        (
            "      contents: read\n      issues: write\n",
            "      contents: write\n      issues: write\n",
            "`contents: write`",
        ),
        (
            "run: cargo --locked xtask issues --apply",
            "run: cargo --locked xtask issues --apply ${{ github.sha }}",
            "an expression in a `run:` line",
        ),
        (
            "- uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n        with:\n          persist-credentials: false\n      - name: Install the pinned Rust toolchain\n        run: bash .github/ci/install-rust.sh\n      - name: Build xtask, without the token\n        run: cargo --locked build --package xtask\n      - name: The plan against",
            "- uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n      - name: Install the pinned Rust toolchain\n        run: bash .github/ci/install-rust.sh\n      - name: Build xtask, without the token\n        run: cargo --locked build --package xtask\n      - name: The plan against",
            "not pinned by commit",
        ),
        (
            "      - name: Build xtask, without the token\n        run: cargo --locked build --package xtask\n      - name: The plan against",
            "      - name: The plan against",
            "before the step that holds the token",
        ),
    ] {
        assert_eq!(WORKFLOW_TEXT.matches(from).count(), 1, "{from:?}");
        let planted = WORKFLOW_TEXT.replacen(from, to, 1);
        let problems = workflow_problems(&planted);
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
}

// ------------------------------------------------------------------ against a fake GitHub

/// GitHub's issues and labels in memory, answering only the calls `live_with` makes for
/// [`REPOSITORY`], and refusing any other path. It can fail the write numbered `fail_at` (from 1),
/// drop the labels it is asked to add, report `main` at another commit, and leave the two newest
/// issues out of its next `lagging` listings made after a write, as GitHub's list did on
/// 2026-12-05 (TASKS item 271), and on 2026-12-06 and 2026-12-07 (TASKS item 283). A listing made
/// after a write in an earlier run counts too. One issue read by its number is never left out:
/// it answers 410 for a number in `gone`, and with `endless`, a pull request for any number it
/// does not hold. With `no_numbers`, the answer to a create holds no number. A number in
/// `find_errors` fails its direct read, and one in `find_late` answers 404 so many times first.
#[derive(Debug, Default)]
struct FakeGithub {
    issues: Vec<Json>,
    labels: Vec<String>,
    writes: usize,
    pauses: Vec<Duration>,
    gets: Vec<String>,
    fail_at: Option<usize>,
    drop_labels: bool,
    main: Option<String>,
    lagging: usize,
    /// The listings of issues made after the first write.
    readings: usize,
    /// The issue numbers read one by one, in order.
    finds: Vec<u64>,
    gone: BTreeSet<u64>,
    endless: bool,
    no_numbers: bool,
    /// Numbers whose direct read fails, as a 403, 429 or 5xx would.
    find_errors: BTreeSet<u64>,
    /// Numbers whose direct reads answer 404 so many times before they show the issue.
    find_late: BTreeMap<u64, usize>,
}

impl FakeGithub {
    fn with_labels(labels: &[&str]) -> Self {
        Self {
            labels: labels.iter().map(|l| (*l).to_string()).collect(),
            main: Some(HEAD.to_string()),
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

    fn of(issue: &Json, item: u32) -> bool {
        issue
            .get("body")
            .and_then(Json::as_str)
            .and_then(marker_item)
            == Some(item)
    }
}

impl Api for FakeGithub {
    fn get(&mut self, path: &str) -> Result<String> {
        self.gets.push(path.to_string());
        let base = format!("repos/{REPOSITORY}/");
        let rest = path
            .strip_prefix(&base)
            .ok_or_else(|| format!("the fake serves only {REPOSITORY}, not {path}"))?;
        let (route, query) = rest.split_once('?').unwrap_or((rest, ""));
        match route {
            "issues" => {
                let state = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("state="))
                    .unwrap_or("open");
                let mut listed: Vec<Json> = self
                    .issues
                    .iter()
                    .filter(|i| {
                        state == "all" || i.get("state").and_then(Json::as_str) == Some(state)
                    })
                    .cloned()
                    .collect();
                if self.writes > 0 {
                    self.readings += 1;
                    if self.lagging > 0 {
                        self.lagging -= 1;
                        listed.truncate(listed.len().saturating_sub(2));
                    }
                }
                Ok(Self::page_of(&listed, query))
            }
            "labels" => {
                let labels: Vec<Json> = self
                    .labels
                    .iter()
                    .map(|l| Json::Object(vec![("name".into(), Json::String(l.clone()))]))
                    .collect();
                Ok(Self::page_of(&labels, query))
            }
            "git/ref/heads/main" => {
                let sha = self.main.clone().ok_or("no main")?;
                Ok(format!("{{\"object\":{{\"sha\":\"{sha}\"}}}}"))
            }
            _ => Err(format!("the fake does not serve {path}")),
        }
    }

    fn find(&mut self, path: &str) -> Result<Lookup> {
        let number: u64 = path
            .strip_prefix(&format!("repos/{REPOSITORY}/issues/"))
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("the fake finds only issues of {REPOSITORY}, not {path}"))?;
        self.finds.push(number);
        if self.find_errors.contains(&number) {
            return Err(format!(
                "gh api {path} failed (exit status: 1): gh: API rate limit exceeded (HTTP 403)"
            ));
        }
        if let Some(late) = self.find_late.get_mut(&number)
            && *late > 0
        {
            *late -= 1;
            return Ok(Lookup::NotFound);
        }
        if self.gone.contains(&number) {
            return Ok(Lookup::Gone);
        }
        if let Some(issue) = self.issue_mut(number) {
            return Ok(Lookup::Found(Json::Object(issue.clone()).to_text()));
        }
        if self.endless {
            let pull = with(
                issue_json(number, "a-person", "a change", "open", &[]),
                "pull_request",
                Json::Object(vec![]),
            );
            return Ok(Lookup::Found(pull.to_text()));
        }
        Ok(Lookup::NotFound)
    }

    fn send(&mut self, method: &str, path: &str, body: &str) -> Result<String> {
        self.writes += 1;
        if self.fail_at == Some(self.writes) {
            return Err("HTTP 403: secondary rate limit".into());
        }
        let base = format!("repos/{REPOSITORY}/issues");
        let rest = path
            .strip_prefix(&base)
            .ok_or_else(|| format!("the fake takes writes to {base} only, not {path}"))?;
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
        let names = |value: Option<Json>| -> Vec<String> {
            value
                .and_then(|l| {
                    l.as_array().map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                })
                .unwrap_or_default()
        };
        let segments: Vec<&str> = rest.trim_start_matches('/').split('/').collect();
        match (method, segments.as_slice()) {
            ("POST", [""]) => {
                let number = self.issues.len() as u64 + 1;
                let labels = names(field("labels"));
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                let body = field("body");
                let issue = issue_json(
                    number,
                    BOT,
                    body.as_ref().and_then(Json::as_str).unwrap_or(""),
                    "open",
                    &labels,
                );
                let issue = with(issue, "title", field("title").ok_or("no title")?);
                self.issues.push(issue);
                if self.no_numbers {
                    return Ok("{}".into());
                }
                Ok(format!("{{\"number\":{number}}}"))
            }
            ("PATCH", [number]) => {
                let number: u64 = number.parse().map_err(|_| "no number in the path")?;
                if fields.iter().any(|(k, _)| k == "labels") {
                    return Err("this tool's PATCH must carry no labels".into());
                }
                let issue = self.issue_mut(number).ok_or("no such issue")?;
                for (key, value) in fields {
                    issue.retain(|(k, _)| *k != key);
                    issue.push((key, value));
                }
                Ok(format!("{{\"number\":{number}}}"))
            }
            ("POST", [number, "labels"]) => {
                let number: u64 = number.parse().map_err(|_| "no number in the path")?;
                let add = names(field("labels"));
                let drop_labels = self.drop_labels;
                let issue = self.issue_mut(number).ok_or("no such issue")?;
                if !drop_labels {
                    let mut labels: Vec<Json> = issue
                        .iter()
                        .find(|(k, _)| k == "labels")
                        .and_then(|(_, v)| v.as_array().map(<[Json]>::to_vec))
                        .unwrap_or_default();
                    labels.extend(
                        add.into_iter()
                            .map(|l| Json::Object(vec![("name".into(), Json::String(l))])),
                    );
                    issue.retain(|(k, _)| k != "labels");
                    issue.push(("labels".into(), Json::Array(labels)));
                }
                Ok("[]".into())
            }
            _ => Err(format!("the fake does not take {method} {path}")),
        }
    }

    fn pause(&mut self, how_long: Duration) {
        self.pauses.push(how_long);
    }
}

/// One `--apply` run against the fake: how many changes it planned, and how many items it wrote.
fn run(github: &mut FakeGithub, text: &str) -> Result<(usize, usize)> {
    let report = live_with(github, REPOSITORY, text, Some(HEAD))?;
    Ok((report.changes.len(), report.written.len()))
}

#[test]
fn a_second_run_plans_nothing() {
    let mut github = FakeGithub::with_labels(&["task", "bug"]);
    github.issues.push(issue_json(
        1,
        "a-person",
        "a report from the form",
        "open",
        &["bug"],
    ));
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    assert_eq!(
        github.issues[0].get("body").and_then(Json::as_str),
        Some("a report from the form")
    );
    let listings: Vec<&String> = github
        .gets
        .iter()
        .filter(|g| g.contains("/issues?"))
        .collect();
    assert!(!listings.is_empty());
    assert!(
        listings
            .iter()
            .all(|g| g.contains("state=all") && g.contains("sort=created&direction=asc")),
        "{listings:?}"
    );
}

#[test]
fn the_plan_alone_writes_nothing() {
    let mut github = FakeGithub::with_labels(&["task"]);
    let report = live_with(&mut github, REPOSITORY, BACKLOG_TEXT, None).unwrap();
    assert_eq!(report.changes.len(), 5);
    assert_eq!(github.writes, 0);
    assert!(github.gets.iter().all(|g| !g.contains("git/ref")));
}

#[test]
fn a_closed_generated_issue_is_found_and_not_made_again() {
    let mut github = FakeGithub::with_labels(&["task"]);
    run(&mut github, BACKLOG_TEXT).unwrap();
    let text = BACKLOG_TEXT.replace(
        "| 2 | completed | PR 21 |",
        "| 1 | completed | PR 9 |\n| 2 | completed | PR 21 |",
    );
    assert_eq!(run(&mut github, &text).unwrap(), (1, 1));
    assert_eq!(run(&mut github, &text).unwrap(), (0, 0));
    // The item comes back to the backlog: its closed issue is found and reopened, not made again,
    // which needs the closed issues listed (`state=all`).
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (1, 1));
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    let ours: Vec<&Json> = github
        .issues
        .iter()
        .filter(|i| FakeGithub::of(i, 1))
        .collect();
    assert_eq!(ours.len(), 1);
    assert_eq!(ours[0].get("state").and_then(Json::as_str), Some("open"));
}

#[test]
fn a_duplicate_closed_as_one_is_left_alone() {
    let mut github = FakeGithub::with_labels(&["task"]);
    run(&mut github, BACKLOG_TEXT).unwrap();
    // A second issue for item 1, as a race might make: the plan refuses until a person closes it
    // as a duplicate, and then goes on.
    let copy = github
        .issues
        .iter()
        .find(|i| FakeGithub::of(i, 1))
        .cloned()
        .unwrap();
    let extra = github.issues.len() as u64 + 1;
    github
        .issues
        .push(with(copy, "number", Json::Number(extra.to_string())));
    assert!(
        run(&mut github, BACKLOG_TEXT)
            .unwrap_err()
            .contains("as a duplicate")
    );
    let issue = github.issue_mut(extra).unwrap();
    issue.retain(|(k, _)| k != "state");
    issue.push(("state".into(), Json::String("closed".into())));
    issue.push(("state_reason".into(), Json::String("duplicate".into())));
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
}

#[test]
fn a_person_with_the_marker_is_left_alone_and_gets_no_edit() {
    let mut github = FakeGithub::with_labels(&["task"]);
    let pasted = format!("{}I pasted the marker", marker(1));
    github
        .issues
        .push(issue_json(1, "a-person", &pasted, "open", &[]));
    run(&mut github, BACKLOG_TEXT).unwrap();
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
fn an_issue_whose_marker_was_edited_out_stops_the_run() {
    let mut github = FakeGithub::with_labels(&["task"]);
    run(&mut github, BACKLOG_TEXT).unwrap();
    let issue = github.issue_mut(1).unwrap();
    issue.retain(|(k, _)| k != "body");
    issue.push(("body".into(), Json::String("a person rewrote this".into())));
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(
        refused.contains("#1") && refused.contains("no marker"),
        "{refused}"
    );
}

#[test]
fn a_missing_label_stops_the_run_before_any_write() {
    let mut github = FakeGithub::with_labels(&["bug"]);
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(refused.contains("task"), "{refused}");
    assert_eq!(github.writes, 0);
    assert!(missing_labels(&[], &BTreeSet::from(["task".to_string()])).is_empty());
}

#[test]
fn an_older_commit_writes_nothing() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.main = Some("f".repeat(40));
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(refused.contains("main has moved on"), "{refused}");
    assert_eq!(github.writes, 0);
}

#[test]
fn a_write_github_did_not_keep_fails_the_run() {
    let mut github = FakeGithub::with_labels(&["task"]);
    run(&mut github, BACKLOG_TEXT).unwrap();
    // A person takes the label off one issue; the next run adds it, and GitHub drops it.
    let issue = github.issue_mut(1).unwrap();
    issue.retain(|(k, _)| k != "labels");
    issue.push(("labels".into(), Json::Array(vec![])));
    github.drop_labels = true;
    (github.readings, github.pauses, github.finds) = (0, Vec::new(), Vec::new());
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(
        refused.contains(&format!(
            "did not keep what was written for TASKS items 1, in {READINGS} readings 3 s apart, each with a direct read"
        )),
        "{refused}"
    );
    // The run's own first listing, then three read-backs, each after a pause, before it called the
    // write lost. Each read-back read the issue directly too, and that reading lacked the label
    // as well: a direct read settles nothing for the list (TASKS item 283).
    assert_eq!(github.readings, 1 + READINGS);
    assert_eq!(github.pauses, [PACE; READINGS]);
    assert_eq!(github.finds, [6, 7, 8, 1, 1, 1]);
}

/// The items of the two newest issues, as their markers name them.
fn newest_two(github: &FakeGithub) -> Vec<u32> {
    github.issues[github.issues.len() - 2..]
        .iter()
        .filter_map(|i| i.get("body").and_then(Json::as_str).and_then(marker_item))
        .collect()
}

/// TASKS items 271 and 283: GitHub's list left out the last two issues written, for one reading.
/// The run reads them directly, finds them as written, and passes in that one reading; the next
/// run plans nothing.
#[test]
fn a_list_that_lags_for_one_reading_is_not_called_a_loss() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.lagging = 1;
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    assert_eq!((github.lagging, github.readings), (0, 1));
    // Four pauses between the five writes, and one before the reading.
    assert_eq!(github.pauses, [PACE; 5]);
    // Before the plan, numbers 1 to 3 do not exist; in the reading, the two the list left out.
    assert_eq!(github.finds, [1, 2, 3, 4, 5]);
    let (pauses, readings) = (github.pauses.len(), github.readings);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    // A run that wrote nothing reads nothing back, and does not wait.
    assert_eq!(
        (github.pauses.len(), github.readings),
        (pauses, readings + 1)
    );
}

/// TASKS item 283's control: the list leaves out the last two issues written in every reading
/// this run makes, as main's runs of 2026-12-06 and 2026-12-07 met it. The direct reads find both
/// as written, so the run passes, and the next run, whose own listing still lags, makes no second
/// issue: it finds both past the end of the list before it plans.
#[test]
fn a_list_that_lags_for_every_reading_fails_nothing_and_doubles_nothing() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.lagging = READINGS + 1;
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    assert_eq!(newest_two(&github).len(), 2);
    assert_eq!(github.readings, 1);
    assert_eq!(github.finds, [1, 2, 3, 4, 5]);
    github.finds.clear();
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    assert_eq!(github.finds, [4, 5, 6, 7, 8]);
    // Five issues, each for another item.
    let items: Vec<u32> = github
        .issues
        .iter()
        .filter_map(|i| i.get("body").and_then(Json::as_str).and_then(marker_item))
        .collect();
    let distinct: BTreeSet<u32> = items.iter().copied().collect();
    assert_eq!((items.len(), distinct.len()), (5, 5));
}

/// TASKS item 283: the listing a run plans against leaves out the last two issues the run before
/// it made. Read one by one past the end of the list, they join the plan, and nothing is made a
/// second time.
#[test]
fn a_listing_that_lags_behind_the_last_run_makes_no_second_issue() {
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    github.lagging = 1;
    github.finds.clear();
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    assert_eq!(
        (github.lagging, github.finds.as_slice()),
        (0, [4, 5, 6, 7, 8].as_slice())
    );
    assert_eq!(github.issues.len(), 5);
}

/// TASKS item 283: a deleted issue past the end of the list is passed over, and the search goes
/// on to the first number never made.
#[test]
fn the_search_past_the_list_passes_over_a_deleted_issue() {
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    // Issue 5 is made again as 7, after two that were deleted.
    let last = github.issues.pop().unwrap();
    github
        .issues
        .push(with(last, "number", Json::Number("7".into())));
    github.gone = BTreeSet::from([5, 6]);
    github.lagging = 1;
    github.finds.clear();
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    assert_eq!(github.finds, [4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(github.issues.len(), 5);
}

/// TASKS item 283: if every number the search may read exists, the list lags too far behind to
/// plan against, and the run refuses before it writes.
#[test]
fn a_list_too_far_behind_is_refused_before_any_write() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.endless = true;
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(
        refused.contains(&format!(
            "up to #0, and #{PROBES}, the last of the {PROBES} numbers read after it, still exists"
        )),
        "{refused}"
    );
    assert_eq!(github.writes, 0);
    assert_eq!(github.finds.len() as u64, PROBES);
}

/// TASKS items 271 and 283: a create whose answer gave no number can be read back only through
/// the list. If the list leaves it out in every reading, the run fails, naming the items, and the
/// next run, with the list caught up, writes nothing twice.
#[test]
fn a_create_without_a_number_rests_on_the_list() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.no_numbers = true;
    github.lagging = READINGS;
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    let items: Vec<String> = newest_two(&github).iter().map(u32::to_string).collect();
    assert_eq!(items.len(), 2);
    assert!(
        refused.contains(&format!(
            "GitHub did not keep what was written for TASKS items {}, in {READINGS} readings 3 s apart",
            items.join(", ")
        )),
        "{refused}"
    );
    assert_eq!((github.lagging, github.readings), (0, READINGS));
    assert_eq!(github.finds, [1, 2, 3]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    assert_eq!(github.issues.len(), 5);
}

/// What a failed `gh api` GET says GitHub answered, read from its last words: `gh` printed "gh:
/// Not Found (HTTP 404)" for an issue number never made, on 2026-12-07 (TASKS item 283).
#[test]
fn a_missing_issue_is_read_from_the_end_of_gh_s_words() {
    let error = gh_stand_in(
        "echo '{\"message\":\"Not Found\",\"status\":\"404\"}'; echo 'gh: Not Found (HTTP 404)' >&2; exit 1",
        None,
    )
    .expect_err("a 404 is a failed gh");
    assert_eq!(lookup_failure(&error), Some(Lookup::NotFound));
    assert_eq!(
        lookup_failure("gh api x failed (exit status: 1): gh: Gone (HTTP 410)\n"),
        Some(Lookup::Gone)
    );
    for other in [
        "gh api x failed (exit status: 1): gh: Forbidden (HTTP 403)",
        "gh api x failed (exit status: 1): HTTP 404 and then more",
        "cannot start gh: no such file",
    ] {
        assert_eq!(lookup_failure(other), None, "{other}");
    }
}

#[test]
fn the_writes_are_paced_and_capped_and_the_next_run_finishes() {
    let mut text = String::from("## Next, in order\n\n");
    for n in 1..=250 {
        let _ = writeln!(text, "{n}. **Item {n}.**");
    }
    text.push_str("\n## Closed items\n\n| Item | Closed | Where |\n|---|---|---|\n");
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, &text).unwrap(), (250, CAP));
    // One pause between two writes, and one before GitHub is read back (TASKS item 271).
    assert_eq!(github.pauses.len(), CAP);
    assert!(github.pauses.iter().all(|p| *p == PACE));
    assert_eq!(run(&mut github, &text).unwrap(), (100, 100));
    assert_eq!(run(&mut github, &text).unwrap(), (0, 0));
    assert_eq!(github.issues.len(), 250);
}

#[test]
fn the_first_error_stops_the_writes() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.fail_at = Some(3);
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(
        refused.contains("after 2 of the 5 writes this run makes"),
        "{refused}"
    );
    assert_eq!(github.issues.len(), 2);
    github.fail_at = None;
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (3, 3));
}

#[test]
fn a_listing_longer_than_this_tool_reads_is_refused() {
    let mut github = FakeGithub::with_labels(&["task"]);
    for n in 1..=(PAGES * 100) as u64 {
        github
            .issues
            .push(issue_json(n, "a-person", "a report", "open", &[]));
    }
    let refused = read_live(&mut github, REPOSITORY).unwrap_err();
    assert!(refused.contains("more than this tool reads"), "{refused}");
}

/// `script` run by `sh` in place of `gh`, with `input` on its standard input. Never `gh` itself.
fn gh_stand_in(script: &str, input: Option<&str>) -> Result<String> {
    run_gh(
        Command::new("sh").args(["-c", script]),
        "gh api things",
        input,
    )
}

/// A body larger than any pipe holds, so that a `gh` that does not read it fails the write.
fn large_body() -> String {
    "b".repeat(1_000_000)
}

/// When `gh` ends before it has taken the body, the error holds its status and its own words,
/// and not only the failed write (TASKS item 222).
#[test]
fn a_gh_that_ends_early_is_heard() {
    let error = gh_stand_in(
        "exec <&-; echo 'HTTP 422: no such label' >&2; exit 4",
        Some(&large_body()),
    )
    .expect_err("a gh that failed is an error");
    assert!(
        error.starts_with("cannot write to gh: ")
            && error.contains("gh api things ended (exit status: 4): HTTP 422: no such label"),
        "{error}"
    );
}

/// A body that was not all taken was not all sent, even if `gh` says that it succeeded (TASKS
/// item 222).
#[test]
fn a_body_not_taken_is_an_error_whatever_gh_says() {
    let error = gh_stand_in("exec <&-; echo '{}'", Some(&large_body()))
        .expect_err("a body that was not sent is an error");
    assert!(error.starts_with("cannot write to gh: "), "{error}");
}

/// A `gh` that takes the body and succeeds gives its answer, one that fails gives its words, and
/// one that is given no body reads none.
#[test]
fn a_gh_read_to_its_end_gives_its_answer() {
    assert_eq!(
        gh_stand_in("wc -c | tr -d ' '", Some(&large_body())),
        Ok("1000000\n".to_string())
    );
    assert_eq!(gh_stand_in("cat; echo '[]'", None), Ok("[]\n".to_string()));
    assert_eq!(
        gh_stand_in("echo 'HTTP 404' >&2; exit 1", None),
        Err("gh api things failed (exit status: 1): HTTP 404".to_string())
    );
}

/// An issue read by its number stands only if the answer is for that number: an issue moved to
/// another repository answers with its new number there (TASKS item 283).
#[test]
fn a_direct_read_stands_only_for_its_own_number() {
    let issue = issue_json(8, BOT, &marker(1), "open", &[]).to_text();
    assert_eq!(
        one_issue(&issue, 8, REPOSITORY)
            .unwrap()
            .and_then(|i| i.get("number").and_then(Json::as_u64)),
        Some(8)
    );
    assert_eq!(one_issue(&issue, 9, REPOSITORY).unwrap(), None);
    assert_eq!(one_issue(&issue, 8, "owner/elsewhere").unwrap(), None);
    let moved = with(
        issue_json(8, BOT, &marker(1), "open", &[]),
        "repository_url",
        Json::String("https://api.github.com/repos/owner/elsewhere".into()),
    );
    assert_eq!(one_issue(&moved.to_text(), 8, REPOSITORY).unwrap(), None);
    assert!(one_issue("{\"number\":", 8, REPOSITORY).is_err());
}

/// The review's ruling R3: a direct read that fails in the search past the list, as a 403, 429 or
/// 5xx does, ends the run with that failure, and nothing is written.
#[test]
fn a_failed_read_in_the_search_stops_the_run_before_any_write() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.find_errors = BTreeSet::from([2]);
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(refused.ends_with("(HTTP 403)"), "{refused}");
    assert_eq!(
        (github.writes, github.finds.as_slice()),
        (0, [1, 2].as_slice())
    );
}

/// The review's ruling R3: a direct read that fails in the read-back ends the run with that
/// failure, and does not call the write lost.
#[test]
fn a_failed_read_in_the_read_back_is_an_error_not_a_lost_write() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.lagging = 1;
    github.find_errors = BTreeSet::from([4]);
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(refused.ends_with("(HTTP 403)"), "{refused}");
    assert!(!refused.contains("did not keep"), "{refused}");
    assert_eq!(github.issues.len(), 5);
}

/// The review's ruling R1: one number that answers 404, as a discussion's may, does not end the
/// search, and the issue past it is found.
#[test]
fn a_single_number_not_found_does_not_end_the_search() {
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    // Issue 5 is made again as 6, past a number that answers 404.
    let last = github.issues.pop().unwrap();
    github
        .issues
        .push(with(last, "number", Json::Number("6".into())));
    github.lagging = 1;
    github.finds.clear();
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    assert_eq!(github.finds, [4, 5, 6, 7, 8, 9]);
    assert_eq!(github.issues.len(), 5);
}

/// The review's ruling R2: deleted numbers do not count toward the refusal. Thirty of them past a
/// list that is current end the search, and the run goes on.
#[test]
fn deleted_numbers_past_the_list_do_not_refuse() {
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    github.gone = (6..6 + PROBES).collect();
    github.finds.clear();
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    assert_eq!(github.finds.len() as u64, PROBES);
}

/// The review's ruling R3: a direct read that answers 404 for an issue just made does not end the
/// read-back. The next reading reads it again, finds the write, and the run passes.
#[test]
fn a_direct_read_that_shows_the_write_late_passes() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.lagging = 2;
    github.find_late = BTreeMap::from([(5, 1)]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    assert_eq!(github.readings, 2);
    assert_eq!(github.finds, [1, 2, 3, 4, 5, 4, 5]);
    assert_eq!(github.issues.len(), 5);
}

/// The review's nit on `highest + PROBES`: a number so high that the search cannot count past it
/// refuses the run before any write.
#[test]
fn a_number_too_high_to_read_past_is_refused() {
    let mut github = FakeGithub::with_labels(&["task"]);
    github.issues.push(issue_json(
        u64::MAX - 5,
        "a-person",
        "a report",
        "open",
        &[],
    ));
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(refused.contains("too high to read past"), "{refused}");
    assert_eq!((github.writes, github.finds.len()), (0, 0));
}

// ------------------------------------------------------------------ the earlier marker (TASKS item 300)

/// `body`, as this tool wrote it, with the marker it carried before the product's rename.
fn with_earlier_marker(body: &str) -> String {
    let rest = body.strip_prefix(MARKER).expect("a body this tool wrote");
    format!("{EARLIER_MARKER}{rest}")
}

/// The bodies this tool wrote in `github`, as they stood before the rename.
fn as_before_the_rename(github: &mut FakeGithub) {
    for issue in &mut github.issues {
        if let Json::Object(fields) = issue {
            for (key, value) in fields.iter_mut() {
                if key == "body"
                    && let Json::String(body) = value
                    && body.starts_with(MARKER)
                {
                    *body = with_earlier_marker(body);
                }
            }
        }
    }
}

/// The marker the earlier one became, without its `<!-- `: what a request names when it names it.
fn earlier_name() -> &'static str {
    EARLIER_MARKER.strip_prefix("<!-- ").unwrap()
}

#[test]
fn the_earlier_marker_is_read_only_where_it_opens_the_body() {
    let earlier = with_earlier_marker(&marker(17));
    assert_eq!(earlier_marker_item(&earlier), Some(17));
    assert_eq!(marker_item(&earlier), None);
    assert_eq!(earlier_marker_item(&marker(17)), None);
    assert_eq!(earlier_marker_item(&format!("text\n{earlier}")), None);
    assert_eq!(
        earlier_marker_item(&format!("{EARLIER_MARKER}017{MARKER_END}")),
        None
    );
    assert_eq!(earlier_marker_item(&format!("{EARLIER_MARKER}17")), None);
    // The generator never writes it.
    for (number, item) in &items() {
        let body = body(*number, item);
        assert!(body.starts_with(MARKER), "{body}");
        assert!(!body.contains(earlier_name()), "{body}");
    }
}

#[test]
fn the_bots_issue_with_the_earlier_marker_is_its_own_and_a_persons_is_not() {
    let page = Json::Array(vec![
        issue_json(
            1,
            BOT,
            &with_earlier_marker(&(marker(1) + "text")),
            "open",
            &["task"],
        ),
        issue_json(2, "a-person", &with_earlier_marker(&marker(1)), "open", &[]),
        with(
            issue_json(3, BOT, "a body with neither marker", "open", &[]),
            "title",
            Json::String("TASKS 3: a title".into()),
        ),
        issue_json(4, BOT, &marker(4), "closed", &["task"]),
    ])
    .to_text();
    let mut listing = Listing::default();
    assert_eq!(read_issues(&page, &mut listing).unwrap(), 4);
    let ours: Vec<(u64, u32, bool)> = listing
        .ours
        .iter()
        .map(|i| (i.number, i.item, i.earlier))
        .collect();
    assert_eq!(ours, [(1, 1, true), (4, 4, false)]);
    assert_eq!(listing.people_with_marker, 1);
    assert_eq!(listing.unmarked, [3]);
}

#[test]
fn the_plan_edits_an_earlier_marker_to_the_new_one_and_says_why() {
    let wanted = [
        want(1, State::Open),
        want(2, State::Closed(Reason::Completed)),
    ];
    let mut marker_only = have(10, &wanted[0], true);
    marker_only.body = with_earlier_marker(&marker_only.body);
    marker_only.earlier = true;
    let mut and_text = have(11, &wanted[1], false);
    and_text.body = with_earlier_marker(&format!("{}an older text\n", marker(2)));
    and_text.earlier = true;
    let changes = plan(&wanted, &[marker_only, and_text]).unwrap();
    // Two edits: no create, no label and no change of state.
    assert_eq!(changes.len(), 2, "{changes:?}");
    let edits = edits(&changes);
    assert_eq!(edits.len(), 2);
    assert_eq!(edits[0].number, 10);
    assert_eq!(edits[0].body.as_deref(), Some(wanted[0].body.as_str()));
    assert_eq!(
        edits[0].why,
        ["its marker is the one from before the rename (TASKS item 300)"]
    );
    assert_eq!(edits[0].title, None);
    assert_eq!(edits[0].state, None);
    assert_eq!(edits[1].number, 11);
    assert_eq!(
        edits[1].why,
        [
            "its marker is the one from before the rename (TASKS item 300)",
            "its text changed in TASKS.md"
        ]
    );
    assert_eq!(edits[1].state, None);
    for change in &changes {
        let (method, _, patch) = request(change);
        assert_eq!(method, "PATCH");
        assert!(!patch.contains(earlier_name()), "{patch}");
        assert!(patch.contains("tasks-issue v1 item="), "{patch}");
    }
}

#[test]
fn the_first_apply_moves_every_earlier_marker_and_the_next_plans_nothing() {
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    as_before_the_rename(&mut github);
    // A person's issue with the earlier marker: never touched.
    let persons = with_earlier_marker(&marker(1));
    let number = github.issues.len() as u64 + 1;
    github
        .issues
        .push(issue_json(number, "a-person", &persons, "open", &["task"]));
    let report = live_with(&mut github, REPOSITORY, BACKLOG_TEXT, None).unwrap();
    assert_eq!(edits(&report.changes).len(), 5);
    assert_eq!(report.changes.len(), 5, "{:?}", report.changes);
    assert!(
        report.line.starts_with("5 generated issues on GitHub (5 with the marker from before the rename); left alone: 0 pull requests, 1 issues a person opened with the marker,"),
        "{}",
        report.line
    );
    assert_eq!(github.writes, 5);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (0, 0));
    for issue in &github.issues {
        let body = issue.get("body").and_then(Json::as_str).unwrap();
        if issue.get("number").and_then(Json::as_u64) == Some(number) {
            assert_eq!(body, persons);
        } else {
            assert!(body.starts_with(MARKER), "{body}");
        }
    }
}

#[test]
fn a_bots_body_with_neither_marker_still_refuses() {
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, BACKLOG_TEXT).unwrap(), (5, 5));
    as_before_the_rename(&mut github);
    let number = github.issues.len() as u64 + 1;
    github.issues.push(with(
        issue_json(number, BOT, "a body with neither marker", "open", &["task"]),
        "title",
        Json::String("TASKS 7: a title".into()),
    ));
    let refused = run(&mut github, BACKLOG_TEXT).unwrap_err();
    assert!(
        refused.contains("have a TASKS title and no marker"),
        "{refused}"
    );
    assert_eq!(github.writes, 5);
}

#[test]
fn a_hundred_and_fifty_eight_marker_edits_take_two_paced_runs() {
    let mut text = String::from("## Next, in order\n\n");
    for n in 1..=158 {
        let _ = writeln!(text, "{n}. **Item {n}.**");
    }
    text.push_str("\n## Closed items\n\n| Item | Closed | Where |\n|---|---|---|\n");
    let mut github = FakeGithub::with_labels(&["task"]);
    assert_eq!(run(&mut github, &text).unwrap(), (158, CAP));
    assert_eq!(run(&mut github, &text).unwrap(), (8, 8));
    as_before_the_rename(&mut github);
    github.pauses.clear();
    // One pause between two writes, and one before GitHub is read back: 150 writes take 447 s
    // at least, 20 a minute.
    assert_eq!(run(&mut github, &text).unwrap(), (158, CAP));
    assert_eq!(github.pauses.len(), CAP);
    assert!(github.pauses.iter().all(|p| *p == PACE));
    assert_eq!(run(&mut github, &text).unwrap(), (8, 8));
    assert_eq!(run(&mut github, &text).unwrap(), (0, 0));
    assert!(github.issues.iter().all(|i| {
        i.get("body")
            .and_then(Json::as_str)
            .is_some_and(|b| b.starts_with(MARKER))
    }));
}
