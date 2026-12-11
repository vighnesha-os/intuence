# alpha-qa

QA's driver for the alpha's package (TASKS items 258 and 302). It starts a package that is
already built as a tester starts it, with the package's own `start.sh`, and writes each test of
[`docs/engineering/QA.md`](../../docs/engineering/QA.md) as passed, FAILED, not run, or for a
person, with what it saw.

It is a host tool, never part of Intuence Operating System. It is std only: no third-party crate
and no first-party one. It builds nothing, and `cargo xtask` never calls it. It runs on macOS and
on Linux. Elsewhere it compiles, says so, and exits non-zero.

## What it does

- It unpacks the ZIP file with the system's own tool (`ditto` on macOS, `unzip` on Linux), and
  names files by SHA-256 from the system's own tool (`shasum` or `sha256sum`).
- It starts `start.sh` with a stand-in for `qemu-system-x86_64` first in `PATH`. The stand-in is
  this program under QEMU's name. It records QEMU's command line and process number. It replaces
  `-monitor none` with a monitor on a Unix socket in the tool's own temporary folder. It makes at
  most one change the test asks for, and then it becomes the real QEMU, which keeps its process
  number.
- It reads the machine's screen four times a second through that monitor (`screendump`), and
  reads it into letters with the font's glyphs in
  [`tests/fixtures/letters.txt`](tests/fixtures/letters.txt). It compares the two pages with
  [`docs/design/ALPHA_SCREENS.md`](../../docs/design/ALPHA_SCREENS.md) letter by letter. Only the
  numbers and the words the page gives as cases may differ.
- It reads `intuence-log.txt`, and holds the pages against it.
- A last page counts once it stands still: two readings in a row the same, or one taken after
  the record has its last line, which the kernel writes only once it has drawn that page. QEMU's
  picture can be taken while a page is being drawn, with rows half there.
- It times page 1, the marks, the picture and the last page. The picture is timed as the
  longest it stood unchanged, from its first reading to the first that differed: before it, the
  screen can stand in one colour for a time while the test program holds the display. C2 lists
  each screen between page 1 and the last page, with the record's last line at the time.
- A start whose last page must be read is made as `sh start.sh` makes it, in a window, with
  the stand-in keeping QEMU's window off the screen (`-display none`). A headless start ends
  within a second of its last page; this one stays on it until the tool ends it through the
  monitor.

## What it never does

- **C1.** The stand-in never runs itself. The real QEMU's path is resolved before the stand-in
  goes into `PATH`. A path that is the stand-in, by its canonical path or by device and inode, is
  refused.
- **C2.** It changes no setting of the computer: not its network, sleep, display, firewall or
  privacy settings. B7 takes the network away from the start's own processes only, with
  `sandbox-exec`. Nothing is woken, unlocked, clicked or photographed, and F4 is never run.
- **C3.** D7 reads only QEMU's window, found by the process number that the stand-in recorded.
  Only its width and height in points, and the main display's size, leave `osascript`. No
  window's name is read. If the screen is locked, asleep or not on the console, D7 is "not run".
- **C4.** It signals only the process groups that it started itself. It never kills or looks
  for a process by its name, so another QEMU on the computer is never touched.
- **C5.** A plant's anchor must stand exactly once in its file, or the plant is refused by its
  name. Plants go only into a `git archive` copy outside every worktree, from a clean tree.
- **C6.** The fixtures hold no value of the computer they were made on. The person's own values
  (user name, home folder, computer names, network addresses, serial number) are read into
  memory to be looked for, and a result names only the kind of value found, never the value.
  They are not looked for inside the project's own public address, which the package's source
  of `START-HERE.txt` gives (`developer-tools/alpha-package/src/START-HERE.txt`, read from the
  folder the tool runs in): a user name can stand in the name of a GitHub organisation.
- **C7.** Results go to `--out`, which must be outside every worktree. Neither `results.txt` nor
  the pictures it keeps are ever committed.
- It opens no network port and uses no network. It writes nothing outside `--out`,
  `--into` and the system's temporary folder, where its own folders begin with `alpha-qa-` and
  are deleted.

## Running it

```bash
cargo build --release -p alpha-qa
```

```bash
target/release/alpha-qa run --package <file>.zip --out <folder outside the repository> start window
```

Build it optimised: unoptimised, a reading of the screen takes longer than the quarter of a
second between readings, and a headless start's last page, which stands less than a second,
can fall between two. Each result of C1 says how often the screen was read at least. Even
optimised, page 1's last marks come less than a reading apart before the picture, so the
marks page 1 shows are held against the record only as far as they were seen.

Run it from the repository's root. It reads `docs/design/ALPHA_SCREENS.md` there when it runs,
or the file `--screens` gives. Nothing compiles the document in: the merge rule (TASKS item 229)
keeps documents out of programs, since a change to a document alone runs only `check`. This
crate's tests read the document too, and `check` runs them.

`alpha-qa help` gives every option, and `alpha-qa list` every group, its tests and the plants.
A real run belongs inside `cargo xtask exclusive`, with each step given a time limit.

## The groups

| Group | Tests |
|---|---|
| `file` | A1 (against the `.lines.txt` file beside the package, if there is one), A3, A5 |
| `start` | One headless start: B1 and B4 without a window, E8, E9, H1 to H3, and its pages where a reading falls on them. Three starts in a window kept off the screen: C1 to C3, D1 to D5 each, G1. Then G2 and F3 |
| `window` | B1 in a window, D7 at the window's first size, F1 ended from outside, F2 both ways, G3, G4 |
| `machine` | B2, B3 with made-up versions, B4 as user 0, B5, B6, B7, D9, E1 to E5 |
| `long` | D6: the last page watched for ten minutes, with QEMU's window kept off the screen |
| `faults` | E6, E7, E11 and the last page's other cases, on a package built from a planted copy |
| `compare` | A4: the SHA-256 of two files built from one commit |

## The plants

`alpha-qa plant --source <clean checkout> --into <new folder> <names>` copies the checkout's
commit with `git archive`, applies the plants named, and writes `QA-PLANTS.txt`. Build that copy
with `cargo xtask package`, and run the `faults` group on its file with the same `--plant`.
`alpha-qa plant --check <checkout>` says whether every anchor stands exactly once.

| Plant | Test | What |
|---|---|---|
| `fail-one` | E6 | the rasterizer's check fails |
| `fail-seven` | E6 | seven checks fail, the two examples among them |
| `fail-isolation`, `fail-messages` | E6 | one example's check fails |
| `remapped-fails` | E6 | the remapped interrupt's check fails |
| `panic-starting` | E7 | a panic while page 1 is up |
| `panic-page-two` | E7 | a panic once the last page is up |
| `never-ending` | E11 | the rasterizer's check never ends |
| `kvm` | D3 | the record and the pages as if under KVM |

## For a person

The tool does not run these. Each result says so:

- **A2**: whether the unpacked folder plainly shows the one thing to start.
- **C4**: the time from opening the tester's page to the last page.
- **D7**: making the window larger and smaller. The tool reads its first size only.
- **D8**: clicking into the window and out again.
- **E10**: reporting a fault as the page says.
- **F1**: closing the window by its button and answering QEMU's question. The tool ends it from
  outside, through QEMU's monitor.
- **F4**: letting the computer sleep. The tool never does this.
- **The paste lines (item 472)**: the tool opens no port to fetch from, so these are "not run".

The timer and full-screen groups come in a later commit. No real full screen is ever made.

## What its results are not

Each result is what one start on one computer showed. A run in QEMU qualifies no hardware
(CLAUDE.md §74). One AI session wrote this tool, and no person has reviewed it.
