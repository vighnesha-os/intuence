# TASKS item 287, area E: the kernel's drivers and parsers in `framekernel/src`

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
