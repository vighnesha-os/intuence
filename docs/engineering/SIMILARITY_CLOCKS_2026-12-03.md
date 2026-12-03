# Similarity check 3: the clocks, against the QEMU files and the Linux change read for them (2026-12-03)

| | |
|---|---|
| Required by | CLAUDE.md §3 and §6; TASKS item 224, check 3 |
| Checked | On `main` at `742b3759`: `framekernel/src/rtc.rs` and `time.rs`, and `framekernel/frame/src/timer.rs` and `apic.rs` (5,834 lines). Also the first published versions of `rtc.rs` and `time.rs` (`2d08b378`, 2026-11-07) |
| Against | QEMU v11.1.0 (commit `84f07211cc5b`), `hw/rtc/mc146818rtc.c` and `hw/timer/i8254.c`; and Linux commit `c8c4076723da`, "x86/timer: Skip PIT initialization on modern chipsets" (2019). 1,640 lines |
| Checked by | The CTO session, an AI. It writes no project code, now or later. **The owner has read this report and signed it. No person has repeated the comparison** |
| The download | Allowed by the owner on 2026-12-03; `SIMILARITY_IOMMU_2026-12-03.md` has the details |
| Result | **No copied code, names, structure or wording was found in the files compared.** Four points where the two agree are listed below |
| Sign-off | **Signed by the owner on 2026-12-03,** once for checks 1 to 6 together: "Read them, I sign". The last section says what that means and what it does not |

The limits are those of check 1's report: finding no marks of copying does not prove independent authorship.

## Controls

The aids are check 1's. One QEMU function, `rtc_get_time`, was planted in four forms, and compared with 2,268 real pairs. A control is caught when it scores above every real pair.

| Planted | Shape | Names | Numbers |
|---|---|---|---|
| The function as it is | 4.84, caught | 4.37, caught | 1.79, caught |
| With every name changed | 4.84, caught | 0.00, missed | 1.79, caught |
| With its statements reordered | 3.70, caught | 4.37, caught | 1.79, caught |
| Translated closely into Rust, with other names | 2.66, caught | 0.44, missed | 1.79, caught |
| **Best score of any real pair** | **2.58** | **1.84** | **1.21** |

The translation clears the shape aid only narrowly here (2.66 against 2.58), because the function is short. The numbers aid catches it more clearly.

## What the aids found

- **Code runs of eight words:** none shared, in 16,511. Comments and messages share no run of five words.
- **Names of two words or more in both:** one, `update_in_progress`, which is the data sheets' name of the bit.
- **The first published versions** score no higher, and share no run. Two more names appear in them, `cmos_index` and `cmos_data`: the clock's index and data ports there, and fields of the emulated device in QEMU. They were written on 2026-11-07. The records date the first reading of QEMU's clock model to 2026-11-08.

## Read side by side

`rtc.rs` up to its measurement of a second; `time.rs`'s reading and timing of the clock; the 8254 code in `timer.rs` and `apic.rs`. Beside them: eight QEMU functions of the two device models, and the whole Linux change.

## Where the two agree

1. **Turning a 12-hour reading into a 24-hour one.** Both take the hour without its top bit, reduce it modulo 12, and add 12 if the bit is set. It is the ordinary way to do it. The project first refuses an hour outside 1 to 12, and any digit that is not decimal. QEMU's function does not check the hour's range.
2. **Register numbers and bits** of the clock and the 8254, which their data sheets fix.
3. **244 microseconds.** The project trusts a reading taken within 244 µs of a clear update flag, and its records give ST's data sheet as the source. QEMU's model sets the flag for the last 244 µs of each second, and was read to explain a proof that failed under load, as the records say.
4. **The fact that some chipsets stop the 8254,** which the Linux change describes and the project's records cite. The answers differ. Linux decides from what the processor reports about its own clocks; the project reads the counter twice, a millisecond apart, and reports whether it moved.

## Licences, read from the files

`mc146818rtc.c` and `i8254.c`: MIT. The Linux change states no licence of its own; the files it changes are the kernel's, under GPL version 2.

## The downloaded files

The three files, joined in the order of their names in the scratch folder, have the SHA-256 `da71e927915c1a13fac9d05ee76b21a65095b2dae29855686a3623499caa4cb2`. They, the planted controls and the copies of the first versions are deleted. This report quotes no code.

## Sign-off (CLAUDE.md §3, decision item 121)

| | |
|---|---|
| Checked by | The CTO session (an AI that writes no project code), 2026-12-03 |
| Signed off by a person | The owner, 2026-12-03, in the coordinating session. Asked "After reading them, do you sign the six similarity reports in PR 118?", the owner answered "Read them, I sign" |
| What was signed | The six reports as they stood at commit `eec7f5c1`. Since then only the lines about the signature have changed |
| What the signature means | The owner has read the reports and accepts them as the project's check |
| What it does not mean | It does not say that the code is proven original, and it is not a legal opinion. It is not a review of the code: no person has made one |
| What the owner was told first | `SIMILARITY_IOMMU_2026-12-03.md` has the list, for all six reports |
