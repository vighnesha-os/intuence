# TASKS item 287, area E: the kernel's drivers and parsers in `framekernel/src`

> 2026-12-09: the product's name became Intuence Operating System (owner items 519 to 522), and its formats took new names (owner items 523 and 526 to 529). Entries written before the rename keep the earlier names; [EARLIER_NAMES.md](EARLIER_NAMES.md) gives each one's new form.

| | |
|---|---|
| Pinned commit | `4f1fe3c3bc41417dea75574a061a3c8d0f1ffa82` (`main`, 2026-12-11, the merge of PR 344) |
| Who read it | AI sessions only, in a cloud thread of the owner's Claude Project. One thread session split the area into five units, each read by an AI reviewer, and every candidate was then read by a second AI reader that tried to refute it |
| Review | **No person reviewed it** |
| What was not done | Nothing was built, booted, run or changed. The excluded paths were not opened (`tests/vnbf-nversion`'s compare and second, `xtask`'s `main.rs`, and coverage files). No other system's source was read |
| Line numbers | The second reader's corrected lines at the pinned commit |
| How it came here | The cloud thread cannot message a local session. The Founder session copied its findings file from the thread's preview on 2026-12-11, wording unchanged and the markdown marks lost. The coordinating session restored the tables and lists. The words are the reviewers' |
| Numbered by | The coordinating session, on 2026-12-11, after reading the findings against the cited lines (the last section), under the Founder session's rulings of that day (owner item 440) |

## Summary

- No critical or high finding. The crate is `forbid(unsafe_code)`, so the readers looked for input-driven panics (release overflow checks, indexing, unwraps), hangs, and logic faults.
- On the code the boot path runs, none of those panics or hangs was found in the network, storage, keyboard, payload or firmware-table parsers. The device's ring indexes, completion IDs, GPT sizes, ACPI lengths, DHCP options, TFTP blocks and scancodes were all found bounded.
- One medium finding is reachable: the secure attention key can be defeated by one lost keyboard byte (E-1).
- One medium-rated false failure of the boot proof: the planted packet loss can turn into a valid "no checksum" datagram (E-2).
- The rest are low or info.

## Findings

Paths are under `framekernel/src/`.

| Id | Sev. | File:line | Finding | Second reader | TASKS |
|---|---|---|---|---|---|
| E-1 | medium | `keyboard.rs:166, :174-180, :208-211`; `keystroke.rs:35-37`; `ps2.rs:382, :412` | Secure attention key defeated after one lost byte (below) | Confirmed, and widened | 313 |
| E-2 | medium | `virtionet.rs:967-969, :1266-1269`; `net.rs:428-432`; checks at `virtionet.rs:2026, :2144` | Planted loss can become a valid "no checksum" datagram (below) | Confirmed (the kernel side; QEMU's side was not read) | 312 |
| E-3 | low | `keyboard.rs:344-356` (`forget_down`), `:243` | After a resync, `held` keeps Ctrl and Alt while `down` does not. A Delete press is then delivered to the holder as `Pressed` with Ctrl+Alt modifiers, and no chord fires, so a program can imitate the secure prompt. Documented trade-off; the doc does not mention this effect | Confirmed (raised from info) | 313 |
| E-4 | low | `virtionet.rs:1439-1446, :1993-1997` | After the network thread finishes (`Failed`, code 2, or `Bound`), nothing resets the card or clears bus mastering. It stays `DRIVER_OK` with receive buffers posted and keeps writing into them, with no IOMMU under `DeviceDma::Direct`. The pages are never freed, so this is not unsafe | Partly confirmed: the comment limits "stops the card" to `Stopped`, so no comment is contradicted; the live, undriven card is real | 316 |
| E-5 | low | `storage.rs:185-252` (`await_csts`), `nvme.rs:194-207`; awaited at `storage.rs:934` and `:960` | A controller with CRTO.CRWMT = FFFFh that never sets RDY makes the boot processor spin about 9.1 h, twice, with interrupts off. Announced each minute and designed so | Partly confirmed: a liveness policy point (cap the boot wait), not a correctness defect | 316 |
| E-6 | low | `storage.rs:2841, :2869, :2547-2553` | `prove_blocked_interrupt` restores MSI-X entry 1 from the device's own readback, against the doc at `storage.rs:36-38`. Second reader, new: `msix_point` always unmasks, so the vector-control word is not restored. No new power for the device | Partly confirmed | 316 |
| E-7 | low | `blockcache.rs:182-201, :216-229, :252-266` | A dirty page whose write-back the guard refuses stays dirty, and as the oldest slot it makes every later miss fail: the cache wedges. Only `block::prove` uses the cache today, and a too-small partition already fails there by plan. A defect for any production use | Confirmed | 316 |
| E-8 | low | `storage.rs:3036-3069` (read leg about `:3041`); doc `:2948-2954` | On a marked test disk with an RMRR or IVMD span, the reserved-memory proof's read leg copies up to 4 firmware-reserved pages per span to the disk, filled or not. Matches its doc, but firmware memory leaves the machine | Confirmed | 316 |
| E-9 | low | `storage.rs:1694-1696, :1711-1720`; `gpt.rs:133-142, :212-216` | The GPT proof accepts a backup header that is not at the last block, against `gpt.rs:12-13` and UEFI. The write gate (`BackupNotLast`) still refuses such a disk, so only the report is affected | Confirmed | 316 |
| E-10 | low | `aml_proof.rs:888-897, :601`; reached from `kernel.rs:434-441` | The rule "run AML in the kernel only on QEMU's tables" rests on the DSDT's OEM IDs `"BOCHS "`/`"BXPC "`, which any firmware can write. Mitigations: `BootHost` refuses all hardware access, and the run is bounded. A policy weakness (ADR-0019 A2), not a privilege boundary | Confirmed | 316 |
| E-11 | low | `kernel.rs:1380-1404`; `cache.rs` | On AMD, CPUID leaf 04h is reserved and reads 0, so the cache line says "0 caches … consistent true", a pass with nothing behind it on Zen 5. There is no 8000_001Dh path. Report only; the scheduler uses `frame/topology.rs` | Confirmed (real-hardware behaviour unverified) | 316 |
| E-12 | low | `acpi_census.rs:470-491, :547-554, :612-625`; comment `:537-538` | A changing structure (FACS, FBPT and similar) listed directly in the XSDT is copied but never pushed to `own`, so the guard test does not cover it as the comment says | Confirmed | 316 |
| E-13 | low | `i8042.rs:156-158, :170-172`, and bare command writes at `:150-213` | A `READ_CONFIG` timeout writes the guessed byte 0xFE (reserved bits set), and the readback checks only bits 0 and 6. Commands are written without waiting for the input buffer. Second reader, new: the `bool` results of `command_arg` at `:158` and `:167` are dropped. These fail safe as timeouts | Partly confirmed | 316 |
| E-14 | low | `i8042.rs:200-219` | `enable_interrupt` makes about 4M polled reads inside `without_interrupts`, so a controller that wedges after bring-up holds interrupts off on the boot processor for seconds | Confirmed | 316 |
| E-15 | low | `semver.rs:188-191` | `Comparator::upper` adds 1 to a `u64::MAX` component and panics, for example `^18446744073709551615.0.0` matched against the same version. No kernel caller today | Confirmed (latent) | 316 |
| E-16 | low | `json.rs:192-193` | Each unescaped character re-validates the whole rest of the input as UTF-8, so a string costs O(n²). No caller today | Confirmed (latent) | 316 |
| E-17 | low | `hashmap.rs:61-62, :134-137` | Tombstones count toward growth and grow always doubles, so insert/remove churn grows capacity with the number of operations, not live entries. No caller today | Confirmed (latent) | 316 |

### E-1 in full

**What goes wrong.** The secure attention key can be defeated by one lost keyboard byte.
- `repeat = pressed && down.contains(DELETE)`, and the chord needs `!repeat`.
- A lone `D3` (the `E0` lost) decodes as KeypadPeriod's release, and `D3` is not a prefix, so no resync happens and Delete stays in `down`.
- The user's next Ctrl+Alt+Delete is then not a chord.
  - If Delete was pressed under the present loan, the press goes to the loan holder as a `Repeated` Delete carrying the Ctrl+Alt modifiers.
  - Otherwise it is swallowed.
  - Either way, the loan does not end.

**The same root.** If Delete's break is lost after a chord, `chord_delete` stays set, and the next chord returns `ChordKey` instead of `Chord`.

**Recovery.** The user's next Delete release recovers.

### E-2 in full

**What goes wrong.** The planted loss flips only the low byte of the UDP checksum. A real checksum of 0x00FF becomes 0x0000, which RFC 768 reads as "no checksum". The datagram can then be answered, the retransmit count is 0, not 1, and the proof fails.

**How often.** The xid and the client port are random per boot, so about 1 in 65,536 per damaged datagram, and there are two per boot.

**The fix needs care.** XOR with 0xFFFF is not enough, because a sent 0xFFFF would become 0. Use a value that can never be 0.

**Severity.** A false failure, not a bypass.

## Info (confirmed, not proposed for numbering)

- `virtionet.rs:1937-1942`: the MAC and status config fields are read without checking that `NET_MAC` and `NET_STATUS` were negotiated. The proof then fails rather than passing falsely.
- `rtc.rs:340-341` against `:362-363`: a stall of 60 s or more is counted modulo 60, against the doc. The budget is 5.2 s.
- `kbd.rs:326` against `:329-335`: the display-holder check runs outside the section that begins the keyboard loan. No current caller can reach the window (`launch.rs:254-260` lends both before the child runs). Fix: check under the same lock.
- `console.rs:1708-1712`: a line of exactly 160 bytes gets no newline. No current line is that long; the longest is about 139 bytes.
- `deflate.rs:96-120, :346-394`: no Kraft check, and no requirement for an end-of-block code. Non-conformance only, and no caller.
- `program.rs:115`: "The build never writes one; check makes sure" overstates `check`. `fill_page` catches the overflow.

**Interoperability and latent items:**
- `Ipv4Packet::parse` drops IPv4 options.
- `dns::parse` can expand a message about 40x (host-only).
- `tcp::Tcb::on_segment` trusts any ACK and must not meet a real network as it stands.
- `base64` accepts non-canonical trailing bits.
- `json` accepts duplicate keys.
- `ustar` skips GNU and pax long names, and the traversal guard still holds.

## Coverage: what was read and not read

- **E1, the network.** Read fully, without their tests: `virtionet.rs`, `qemunet.rs`, `dhcp.rs`, `dns.rs`, `net.rs`, `tcp.rs`, `tftp.rs`, `route.rs`, `txproof.rs`, `virtio.rs`, `virtqueue.rs`. Not read: their test modules.
- **E2, storage.** Read fully: `block.rs`, `pcie.rs`. Read without their tests: `nvme.rs`, `blockcache.rs`, `gpt.rs`, `intuencefs.rs`. Read except about lines 2420-2446: `storage.rs`.
- **E3, input and console.**
  - Read fully: `ps2.rs`, `keystroke.rs`, `keyboard.rs`, `keyboard/queue.rs`, `keyboard/keys.rs`, `kbd.rs`, `i8042.rs`, `linequeue.rs`, `ring.rs`.
  - Read without their tests: `fbconsole.rs`, `editbuffer.rs`, `klog.rs`, `serial.rs`.
  - Read partly: `console.rs` (lines 1-1000 and 1610-1830, the rest by grep only) and `font.rs`.
  - Not read: `ps2/`, `keystroke/` and `keyboard/tests.rs`, `keyboard_proof.rs` and `keyboard_proof/`.
- **E4, payload parsers.** Read without their tests: `deflate`, `ustar`, `initramfs`, `vfs`, `json`, `base64`, `semver`, `glob`, `utf16`, `text`, `hashmap`, `sealed`, `cit`, `program`, `core_image`. Not read: the generated `include!` files, `intuence_boot_info::check_cit_roots`, `vnbf_merkle`.
- **E5, firmware tables.** Read fully or without their tests: `hpet`, `spcr` (the `intuence-spcr` crate itself was not read), `cpc`, `cache`, `numa`, `ioapic`, `rtc`, `acpi_text`, `acpi_census`, `display`, `aml_proof.rs` and `aml_proof/fallible.rs`. Not read: `aml_proof/tests.rs`.

**Not given a unit in area E** (read only where they were callers):
- `kernel.rs`, `launch.rs`, `process.rs`, `ipc.rs`, `handles`, `channel.rs`, `memory_object.rs`, `aspace.rs`, `mapping`, `lending.rs`, `pin`, `quota.rs`, `threads.rs`, `wait.rs`, `event.rs`, `port.rs`, `timers.rs`, `time.rs`, `irq.rs`, `hpet`'s caller `pcie.rs`, `dma.rs`, `stacks.rs`, `percpu.rs`, `late_ap.rs`, `user.rs`, `numa`'s callers.
- Every `*_proof.rs` other than `aml_proof.rs`.
- `alpha_page` and `alpha.rs`.
- `examples_proof.rs`, `migration_proof.rs`, `settled.rs`, `measured_stack.rs`, `stack_overflow.rs`, `panic_boot.rs`, `last_report.rs`, `report.rs`, `bootproof.rs`, `testfill.rs`, `glob` callers.

Many of these are kernel objects or scheduler code, which may belong to area A. The scheduler files (`sched.rs`, `sched/`, `runqueue.rs`, `runqueue/`, `balance.rs`, `affinity.rs`) were left to area A.

## The coordinating session's reading (2026-12-11)

No person has reviewed this reading.

- **E-1: confirmed.** In `keyboard.rs` (about 166-181), `repeat` is `pressed && down.contains(usage)`, and the chord needs `!repeat`; a Delete left in `down` turns the next chord's Delete into a repeat.
- **E-2: confirmed.** Both damage sites flip the low byte (`udp[7] ^= 0xFF`), and `net.rs` never sends a computed 0 (it sends 0xFFFF), so only a real checksum of 0x00FF is turned into 0. The rate is as the reviewers give it.
- **E-3: confirmed** from `forget_down`'s own doc (344-356), which keeps `held` and clears `down`.
- **E-5, E-7, E-9 to E-11, E-13 and E-15 to E-17:** read at their cited lines, and each holds as the second reader left it. E-13's guess is 0xFF with port 1's interrupt bit cleared and translation set, which is 0xFE.
- **E-4, E-12 and E-14** were read in part (`Stopped`'s codes; the census's `own` list; the start of `enable_interrupt`), and **E-6 and E-8** were not read. They go into TASKS item 316 as the reviewers left them, to be read again when built. So do the info and latent items.
- **E-11** bears on CLAUDE.md §1's rule to report capabilities truthfully. The coordinating session adds one condition to item 316: E-11 is fixed before any report from an AMD machine is published.

## Second pass: the units the first pass did not read (E-18 to E-32)

| | |
|---|---|
| Pinned commit | `4f1fe3c3bc41417dea75574a061a3c8d0f1ffa82`, the same as the first pass. The numbering continues from E-17 |
| Who read it | AI sessions only. Four unit readers (E6 to E9) read the code. A separate second AI reader then tried to refute every finding |
| Review | **No person reviewed it** |
| What was not done | Nothing was built, booted, run or changed. These were not opened: the excluded paths (`tests/vnbf-nversion`'s compare and second, `xtask`'s `main.rs` and its signing and tamper functions, coverage and lcov files), `vnbf-pack` and `vnbf-sign`, and any other system's source |
| How it came here | Copied by the Founder session on 2026-12-11 from the thread's preview, wording unchanged. Line numbers are the second reader's corrections |

**Units read in this pass:**
- **E6, the kernel objects that user programs reach:** `process`, `ipc`, `handles`, `channel`, `memory_object`, `aspace`, `mapping`, `lending`, `pin`, `quota`, `port`, `event`, `wait`, `user`. Today only the programs carried in the kernel image, launched by the boot proofs, can reach them. There is no general loader, and no system call creates a thread.
- **E7, time and interrupts:** `time`, `timers`, `irq`, `threads`, `stacks`, `dma`, `late_ap`.
- **E8, the IPC boot proof:** `ipc_proof.rs` and everything under `ipc_proof/`.
- **E9, the other boot proofs:** migration, balance (with phase), affinity, accounting, frame, keyboard (with typed), program, classes and examples. It also read the Kani harnesses `handles/proofs.rs` and `mapping/proofs.rs`, which build only under `cfg(kani)`.

**Summary.**
- Nothing critical or high. Nothing a user program controls was found that panics the kernel, overflows, indexes out of bounds or grows without bound in E6. Handle generations, rights, channel transfer cycles, mapping limits and W^X, quota refunds, and waits with no lost wake-up were all traced and held.
- One medium finding: a server with more than 4 I/O APICs gets no keyboard, and the boot still passes (E-18).
- The proof findings concern lines that claim more than they test. No proof was found to pass a broken kernel in the exposed way, because the heap and frame leak checks back most of the clauses.

| Id | Sev. | File:line | Finding | Second reader | TASKS |
|---|---|---|---|---|---|
| E-18 | medium | `irq.rs:258-270, :295-301, :313-316`; `frame/src/acpi.rs:1183-1187, :1214-1227`; `kbd.rs:453-460` | The MADT lists are fixed at 4 I/O APICs and 16 overrides, and both list readers return `Err(TooManyProcessors)` when full. On a MADT with 5 or more I/O APICs, as on multi-socket servers, `irq::prove` prints "invalid MADT: I/O APIC failed" for a valid table. No PIT or keyboard pin is routed, and `kbd::start` prints "not supported: IRQ 1 is not routed" and returns true, so the boot passes with no keyboard. Only the first I/O APIC is ever used: if IRQ 0's GSI is on another one, the result is a failure, and if IRQ 1's is, the keyboard pin is silently not recorded. `pcie.rs:606` already sizes the same list at 128 | Confirmed. Medium for the Server edition. The I/O APIC counts of real hardware are unverified | 318 |
| E-19 | low | `memory_object.rs:257-263, :356, :366`; `process.rs:1057-1080, :1111-1114`; doc `process.rs:21-31` | A process A holding B's process handle with write maps into B while B's last thread exits. If `reserve` lands before `close_out` closes B's mapping record, A's pages are entered into B's dying space and `map` returns success for a mapping no record holds, possibly after `TERMINATED`. The doc's list of what keeps a space past `TERMINATED` omits map, unmap and protect on another process (:257, :432, :485). Nothing crosses processes | Confirmed | 321 |
| E-20 | low | `launch.rs:505-510`; `memory_object.rs:385-388`; `mapping.rs:289-292` | The stack's guard pages are checked as unmapped only at launch, and nothing reserves them afterwards. A later `FIXED` map at `stack_low - 4096` succeeds, and so, by chance, can a random-placement map. A stack overflow then writes into that object instead of faulting | Confirmed, and the second reader added random placement | 321 |
| E-21 | low | `wait.rs:44-45`; `frame/sync/src/wait.rs:146-187`; reached from `ipc.rs:897-901` | Each waitable object queues 16 waiters. Further waiters on a shared object (termination, event, keyboard) poll with `yield_now` until their deadline, each a CPU spinner. Documented; no wake-up is lost | Confirmed (the same as A-11) | 316, with A-11 |
| E-22 | low | `time.rs:615-760`; `sched.rs:3725-3728, :2729` | The TSC turn-takers on application processors compare their own TSC with a deadline taken from the boot processor's TSC, and the kernel does not adjust the TSCs. With TSCs more than about 10 s apart, a turn-taker outlives the boot processor's patience, and `prove_consistent` fails correctly. `prove_monotonic` still runs, and its `run_turns` resets the shared statics while the old thread writes them, so that proof is corrupted. The spawn-failure and not-ready paths (:706-729) also return without waiting for threads already started | Partly confirmed: needs gross TSC skew; hardware behaviour unverified | 321 |
| E-23 | low | `time.rs:326-365` | The HPET cross-check takes `c1.wrapping_sub(c0)` with no `COUNT_SIZE_CAP` check. A 32-bit counter that wraps inside the 20 ms window gives "HPET failed", about 7e-5 to 5e-4 per boot depending on its rate. There is no panic | Confirmed (how often 32-bit HPETs occur is unverified) | 321 |
| E-24 | low | `balance_proof.rs:1427-1435, :1544-1551`; `sched/pull.rs:1503-1504, :1739-1740` | "hot only" passes on `hot_taken == 0`, but the counter moves only for `!candidate.cold`. So a wrong cold judgement, a hot thread marked cold, is pulled unseen. The case measures `moved` and `lie_after` but does not judge them. Add `moved == 0` | Confirmed (lowered from medium) | 321 |
| E-25 | low | `classes_proof.rs:171-180, :250`; doc :13-15 | The Background counter is spawned on an idle processor before the Normal one, and the pass is `background > 0` with the counts zeroed before both spawns. A scheduler that starves Background once Normal is queued still prints "never starved" | Confirmed (low to medium) | 321 |
| E-26 | low | `ipc_proof.rs:2639-2651`; `sched.rs:550-576`; `process.rs:925, :1039-1041` | In "memory goes with the last thread", the second thread is movable. `reap` frees only the current processor's zombies, and `TERMINATED` is raised before the reap, so `while_running` can be read before the reap it judges. A kernel that frees at the wrong moment but counts correctly could pass. Pin the thread to the boot processor | Partly confirmed: narrower than first claimed | 321 |
| E-27 | low | `ipc_proof.rs:551-600` | `check_groups` never compares the steps walked with `reports.len()`, unlike `first_wrong` (:630), `statuses_right` (:325) and `ready.rs:94`. Extra trailing reports pass, in nine proofs | Confirmed | 321 |
| E-28 | low | `ipc_proof/kernel_bound.rs:330, :334, :380, :527`; also :367-380 and :505-527 | Plain subtractions panic under the accounting bugs the proof exists to report, instead of printing a failure line. At :380 and :527 this includes a root that grew from a late, unsettled refund, which is a false-failure risk | Partly confirmed (:257 and :390 refuted). Whether overflow checks are on was not seen from readable files | 22 (built with it) |
| E-29 | low | `ipc_proof/directory.rs:52, :632, :736-745` | Client, service and directory all run under `PRINCIPAL_LAUNCHER`, so the clause "stamped with the client's principal, not the directory's" can only tell processes apart, not principals | Confirmed | 321 |
| E-30 | low | `keyboard_proof/typed.rs:309-312, :338-345` (typed-keys build only); `kbd.rs:521-523` | "the display was taken back with y queued" judges `kbd::bytes()`, the controller bytes taken, not an event in the holder's queue. So the negative control for "a loan's end empties its queue" does not show that y was ever queued | Confirmed | 321 |
| E-31 | low | `memory_objects.rs:271-277, :313-319`; `events_ports.rs:248-262`; `ready.rs:49-66`; `display.rs:417, :437, :518, :564, :605, :669`; `process.rs:1080-1085` | A proof process granted a handle to itself returns through `?` without `abandon()` when its start fails (and, new, when `write_slot` fails), so it lives for the rest of the boot. Other proofs do call `abandon()`. Failure paths only | Confirmed | 321 |
| E-32 | low | `classes_proof.rs:125-136, :145-146, :175-176, :186-187`; `migration_proof.rs:1104-1116`; `program_proof.rs:227` | After a failed or timed-out step, threads keep spinning or blocked for the rest of the boot: `stop()` clears `STOP` and `ENDED` whatever ended, a failed second spawn returns before `stop()`, fillers stay on `fill_queue`, and an unended child is left running. The proof has already failed, but later measurements in the same boot run on a changed kernel | Partly confirmed | 321 |

**Info (confirmed, not proposed for numbering):**
- The I/O APIC pins are left as firmware set them. Only IRQ 0's and IRQ 1's entries are written, and other pins and other I/O APICs are never masked (`irq.rs`). A storm needs firmware to leave a level pin unmasked, which is unverified (reset state is masked).
- A timers comment claims more than the code does. `timers.rs:4-5` says the kernel drives the timer queue from the monotonic clock, but only the boot proof (`kernel.rs:1042-1060`) uses `TimerQueue`.
- "Its handles close (0 left)" cannot fail. At `ipc_proof.rs:1664-1681`, `close_out` swaps in an empty table before `ending` is set. The peer's `PEER_CLOSED` is the real evidence.
- Three of four events clause lines carry no failure marker. At `ipc_proof/events_ports.rs:598-614` only the last line has the marker. No gate that reads lines one by one was found in readable files, and `xtask`'s `main.rs` was not opened.
- Two Kani harnesses have weak spots. `handles/proofs.rs:611-614` has a cover that is trivially true for R = 0. In `handles/proofs.rs:543-565`, the `Ok` branch does not assert the live count.
- The kick case's "placed" check cannot fail by design. `balance_proof/phase.rs:26-37` says so itself.
- Small items: the wall clock's 0 sentinel (`time.rs:469-470`); an unchecked multiply in the test-only `late_ap` build (`late_ap.rs:133, :170`); a misleading error text on the Direct DMA path (`dma.rs:52`); machine-dependent passes that are printed honestly (no UMIP, no generator, no sealed image, display not lendable, one processor).

**Refuted:**
- The `ipc.rs:29-30` lock-order comment against `inside()`: the holder lock is a temporary, never nested.
- `kernel_bound.rs:257` and `:390`: these cannot underflow.

**Still unread in area E after both passes:**
- E6 test modules: `handles.rs` ~650-727, `channel.rs` 204-523, `mapping.rs` 667-1523, `lending.rs` 222-429, `quota.rs` 715-1493, and `pin/tests.rs`.
- Read only in outline: `quota.rs` 260-714 (`Purse`, `Payment`, `Figure`, by grep), `wait.rs` 400-663 and `aspace.rs` 140-834 (both boot proofs), and `user.rs` 140-396.
- E9 gaps: `migration_proof.rs` 1000-1061, `balance_proof.rs` 176-195 (constants, by grep only), and `aml_proof/tests.rs`.
- From the first pass: `console.rs` 1000-1610 and 1830-2281 (by grep only), `storage.rs` ~2420-2446, and the test modules listed above.
- Never given a unit in area E: `kernel.rs` (read only in parts, as a caller), `launch.rs` (in parts), `alpha_page/` and `alpha.rs`, `settled.rs`, `measured_stack.rs`, `stack_overflow.rs`, `panic_boot.rs`, `last_report.rs`, `report.rs`, `bootproof.rs`, `testfill.rs`, `percpu.rs`, `tlb.rs`, `syscall.rs` (left to area A's syscall layer), and `frame/src/proof_programs.rs` beyond the lines quoted.
- Left to area A: the scheduler (`sched.rs`, `sched/`, `runqueue.rs`, `runqueue/`, `balance.rs`, `affinity.rs`), read only where a proof called it.

### The coordinating session's reading of the second pass (2026-12-11)

No person has reviewed this reading.
- **E-18: confirmed.** `irq.rs` keeps `[IoApic::default(); 4]` and `[SourceOverride::default(); 16]` (about 258-259). TASKS item 318 sizes them as `pcie.rs:606` does, and says whether "IRQ 1 is not routed" should still count as a pass (the Founder session's ruling 3).
- **E-28's open question** is answered by C287-C27: the release profile turns no overflow checks on, so in a release build those subtractions wrap rather than panic. Once TASKS item 22 turns the checks on, they would panic, so E-28's fix is built with item 22. E-28 itself was not read by the coordinating session.
- **E-21** is A-11 seen from the callers. It joins A-11 in item 316.
- **E-19, E-20, E-22 to E-27 and E-29 to E-32** were not read by the coordinating session. They go into TASKS item 321 as the reviewers left them, to be read again when built, with the info items.
