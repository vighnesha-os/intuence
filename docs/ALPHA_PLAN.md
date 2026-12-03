# The developer alpha: what is there, what is missing

TASKS item 252, 2026-12-03, by an AI session, from `main` at `1e653aa3` and batch 15 at `a75a3397` (not on `main`). No person has reviewed it. All evidence is QEMU, on its software processor or on real ones through KVM. The kernel has run on no physical machine.

| Promise | There today | Missing | Closed by |
|---|---|---|---|
| **Boot package with instructions** | `cargo xtask run` boots from the source tree, with Rust and QEMU installed and no window | A file that starts without Rust. Nothing has been started on Windows | 253 |
| **Diagnostic console** | Every line goes to the screen and the serial port, and ends in a verdict on 78 checks (79 in batch 15) | No key press or serial input is handled, and the kernel halts after its last line | **No small task.** A smaller true promise: "a diagnostic report, on screen and in a log file" (255) |
| **Native example programs** | `tests/kernel/first-program`, in Rust, runs in ring 3 at every boot. Three of its six runs break a memory rule and are ended. Two processes exchange 1,000 messages, but they are assembly | Examples written to be read, and two Rust programs that talk | 256 |
| **Storage and networking demonstrations** | Inside the kernel, at every boot, checked by `cargo xtask boot-test`: a write to QEMU's NVMe disk, flushed and read back; DHCP, a ping and a file by TFTP from QEMU's own network | The network check is not in the verdict. No filesystem is mounted, and TCP runs only in memory | 255, as "the kernel's storage and network checks" |
| **Published limits** | `PROGRESS.md`, `docs/STATUS.md`, `DEMO_RUNBOOK.md` | One page for a tester | 257 |

## The fewest tasks, in order

1. **253, lane B: the package.** It starts a machine that `boot-test` also boots, and CI starts the finished file on Linux, macOS and Windows.
2. **255, lane B, with 253: a first and a last page in plain words.** The first gives the limits; the last gives what ran, what failed and why, and where the log is. The network check joins the verdict, which changes ADR-0013's table.
3. **256, lane D, after 241: two small Rust examples, carried in the kernel.** One program breaks a memory rule and is ended while another goes on; two programs exchange messages. I expect no new kernel call.
4. **257, the CTO session, against the finished package: the tester's page.** Requirements, steps, the configurations CI ran, limits, and how to report a fault.

**Estimate, not a promise:** 1 to 2 weeks with both lanes at work, on TASKS item 230's basis.

**Do not hold the alpha for the signed program** (238, 241, 244 to 248): no promise needs it. The first frame (239, 242, 240) is not promised either, but it is what a person will remember. Include it if it has landed: in the alpha's build it stays for about 8 seconds after the verdict, then the last page comes and stays.

## What needs an interface that does not exist

The examples use `origin.core` alone (§48), and print through `debug_write`, a call for developer builds. These wait until after the alpha:

- **System information for a program:** `origin.diagnostics` (ADR-0011 L10), accepted and not started. I would build it next.
- **A console to type into:** that, and an interface for keyboard input, which needs a decision.
- **Files, storage and networking from a program:** rows S49-06 to S49-08, not started.

## Before publishing

- **The owner's word, and the name** (item 432; §76's trademark search).
- **The key: the owner's decision,** with the word to publish. The loader trusts a test key whose seed is in this repository, and says at each boot that it "must never ship". The owner's item 268 wants the project's own key before the first public release. I recommend a development snapshot (build 0), not a release: its first page says that anyone can make that signature, and the file's SHA-256 is published beside it.
- **The licences:** ours, and the notices of anything else in the package. I recommend leaving QEMU out, for testers to install.
- **The Sponsors text,** if "console" becomes "report": the owner's, through the CEO session.
