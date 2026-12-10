# The developer alpha: what is there, what is missing

TASKS item 252, 2026-12-03, by an AI session, from `main` at `1e653aa3` and batch 15 at `a75a3397` (not on `main`). No person has reviewed it. All evidence is QEMU, on its software processor or on real ones through KVM; the kernel has run on no physical machine.

| Promise | There today | Missing | Closed by |
|---|---|---|---|
| **Boot package with instructions** | `cargo xtask run` boots from the source tree, with Rust and QEMU installed and no window | A file that starts without Rust, and a first start on Windows | 253 |
| **Diagnostic console** | Every line goes to the screen and the serial port, and ends in a verdict on 78 checks (79 in batch 15) | No typed input is handled, and the kernel halts after its last line | **No small task.** Smaller and true: "a diagnostic report", on screen and in a log (255) |
| **Native example programs** | `tests/kernel/first-program`, in Rust, runs in ring 3 at every boot. Three of its six runs break a memory rule and are ended. Two processes exchange 1,000 messages, but they are assembly | Examples written to be read, and two Rust programs that talk | 256 |
| **Storage and networking demonstrations** | Inside the kernel, at every boot, checked by `cargo xtask boot-test`: a write to QEMU's NVMe disk, flushed and read back; DHCP, a ping and a file by TFTP from QEMU's own network | The network check is not in the verdict. No filesystem is mounted, and TCP runs only in memory | 255, as "the kernel's storage and network checks" |
| **Published limits** | `PROGRESS.md`, `docs/STATUS.md`, `DEMO_RUNBOOK.md` | One page for a tester | 257 |

**Since 2026-12-04 the public Sponsors profile says the smaller, true promise for two of these rows** (item 466): "a diagnostic report, on screen and in a log", and "storage and network checks that the kernel runs at every boot". The table keeps the words it was checked against on 2026-12-03.

## The fewest tasks, in order

1. **253, lane B: the package.** Its machine is one `boot-test` boots, and CI starts the finished file on Linux, macOS and Windows.
2. **255, lane B, with 253: the alpha's screens, in plain words.** The first page gives the limits. While the system starts, the screen shows short, calm progress, and the whole log goes to the file. The last page says what ran, what failed and why, and where the log is. The HCI Architect writes what the screens say before lane B builds them (259). The network check joins the verdict (ADR-0013).
3. **256, lane D, before 241: two small Rust examples, carried in the kernel.** In one, a program breaks a memory rule and is ended while another goes on; in the other, two exchange messages. I expect no new kernel call.
4. **257, the CTO session, against the finished package: the tester's page.** Needs, steps, limits, and how to report a fault.
5. **258, lane D: QA.** One list of tests for a build as a user meets it, run on the finished package. No package goes further without its written pass.

**Estimate, not a promise:** 1 to 2 weeks, on TASKS item 230's basis. The first four go first, beside lane A's first frame (239, 242, 240). If that has landed, it stays for about 8 seconds after the verdict in the alpha's build, then the last page comes and stays. No promise needs the signed program (238, 241, 244 to 248); it goes on at normal priority.

## When the alpha is ready

**We test it ourselves first** (item 456), in this order:

1. **QA passes the finished package** on a Mac, on Linux and on Windows, in writing, and names the file by its SHA-256 (258).
2. **The Founder session starts it** from the tester's page alone.
3. **The owner starts it,** in under ten minutes, and can then say what it did and cannot do.

CI can show only that it starts. A changed package begins again at 1.

**Three people outside who have never seen the project** are asked only before a public release.

## After the alpha: what needs an interface that does not exist

Until then the examples use `system.core` alone (§48), and print through `debug_write`, a call for developer builds.

- **System information for a program:** `intuence.diagnostics` (ADR-0011 L10), accepted, not started, and my next choice.
- **A console to type into** needs that, and a keyboard interface, not decided. **Files, storage and networking** from a program: rows S49-06 to S49-08, not started.

## Before publishing

- **The owner's word, and the name** (item 432; §76's trademark search).
- **The key: the owner's decision, still open,** and asked for once the package exists. The plan is a development snapshot, build 0, not a release. The loader trusts a test key whose seed is in this repository and says that it "must never ship"; item 268 wants the project's own key before the first public release. So the first page says that anyone can make that signature, and the file's SHA-256 is published.
- **The licences:** ours, and those of anything else in the package. I recommend that testers install QEMU themselves.
- **Fuzz findings stay private** (TASKS item 290's FZ5). No build goes to anyone, a tester, another machine or a release, until TASKS item 290 is on `main`. Before it reports the alpha ready to the Founder session, the coordinating session checks that 290 has landed and that no finding of any fuzz target is open.
