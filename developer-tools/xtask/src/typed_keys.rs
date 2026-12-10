//! TASKS item 289, K3 (ADR-0022; ruling Q4): the keyboard's typed boot. `cargo xtask boot-typed-keys` runs it
//! alone, and `boot-test` runs it as one of its scenarios, so it is in CI's default set.
//!
//! The build is the kernel with one more flag, `--cfg intuence_typed_keys` ([`CFG`]), given by
//! `toolchain::typed_keys_config` alone, into `target/typed-keys` ([`target`]). The flag adds only the
//! keyboard proof's steps that wait for keys (`framekernel/src/keyboard_proof/typed.rs`), so the interrupt,
//! the decoder, the queue and the read are the same code in both builds. F1 (`bench::gate`) holds the flag's
//! name to [`FILES`]. F2 (`reproducible::gate`) keeps its text, "typed keys boot" ([`MARKER`]), out of every
//! other image, and [`build`] shows that it is in this one. Clippy runs on the build each time it is made,
//! since no other command compiles the typed part.
//!
//! The boot is `boot-test`'s kernel boot, with the typed proof's lines in place of the line of the boot that
//! types nothing ([`scenario`]). xtask types through QEMU's second monitor, a unix socket of its own
//! (ADR-0022 KB7; never TCP), at five of the kernel's lines ([`TYPING`]): the sequence, x held for
//! [`HOLD`] ms, control, alt and delete, y, which its holder leaves unread, and z, which its holder reads
//! before the keyboard thread's round (TASKS item 289's U1). On a machine whose keyboard
//! has nothing to prove (no 8042, or IRQ 1 not routed, as under AMD's IOMMU) the kernel prints none of
//! those lines, nothing is typed, and the boot is judged as `boot-test`'s own.

use std::path::PathBuf;
use std::time::Instant;

use crate::settings::Settings;
use crate::{Looks, Result, Scenario, Typing, stack_overflow, toolchain};

/// The text every line of the typed part holds and no other image may (F2).
pub(crate) const MARKER: &[u8] = b"typed keys boot";

/// The flag's name, which only [`FILES`] may hold (F1).
pub(crate) const CFG: &str = "intuence_typed_keys";

/// The files that may name the flag, each for a reason (F1).
pub(crate) const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "the flag's check-cfg declaration"),
    (
        "framekernel/src/keyboard_proof.rs",
        "the typed part's module, and the stand-in every other build has",
    ),
    (
        "framekernel/src/keyboard_proof/typed.rs",
        "the typed part, which says how it is built",
    ),
    (
        "developer-tools/xtask/src/toolchain.rs",
        "the one place the flag is given",
    ),
    ("developer-tools/xtask/src/typed_keys.rs", "this command"),
];

/// The function that gives the flag, which only [`CONFIG_FILES`] may name (F1): a build that called it would
/// carry the flag without naming it.
pub(crate) const CONFIG_FN: &str = "typed_keys_config";

/// The files that may name [`CONFIG_FN`].
pub(crate) const CONFIG_FILES: &[(&str, &str)] = &[
    ("developer-tools/xtask/src/toolchain.rs", "its definition"),
    ("developer-tools/xtask/src/typed_keys.rs", "its one caller"),
];

/// The scenario's label, which `INTUENCE_BOOT_TEST_ONLY` chooses by.
pub(crate) const LABEL: &str = "typed keys";

/// How long x is held, in milliseconds: the kernel's `HOLD_MS`, copied (ruling Q15: not lengthened without a
/// ruling). The next loan must begin within it.
const HOLD: u64 = 3_000;

/// The pause after each key typed alone, in milliseconds: longer than QEMU's own hold of a key, so that no
/// two of them cross.
const GAP: u64 = 300;

/// The kernel's lines that xtask types at.
const READY_LINE: &str =
    "intuence-kernel: keyboard: typed keys boot: typed_keys is ready; type the sequence";
const HOLD_LINE: &str = "intuence-kernel: keyboard: typed keys boot: hold x";
const CHORD_LINE: &str = "intuence-kernel: keyboard: typed keys boot: the secure attention key";
/// A holder reads nothing more: y, typed now, is still queued when its loan ends (TASKS item 289's control 11).
const UNREAD_LINE: &str = "intuence-kernel: keyboard: typed keys boot: one key unread";
/// The keyboard thread's rounds are held off: z, typed now, is queued, and its holder reads its press before any
/// round (TASKS item 289's U1, (a)).
const BEFORE_LINE: &str =
    "intuence-kernel: keyboard: typed keys boot: one key read before the thread's round";

/// What xtask types, and at which line: QEMU's `sendkey` names (QEMU's manual), each with the pause after
/// it. The burst, 1 to 5, has none. x is held for [`HOLD`] ms.
const TYPING: &[Typing] = &[
    (
        READY_LINE,
        &[
            ("sendkey a", GAP),
            ("sendkey b", GAP),
            ("sendkey shift-c", GAP),
            ("sendkey ret", GAP),
            ("sendkey delete", GAP),
            ("sendkey kp_enter", GAP),
            ("sendkey 1", 0),
            ("sendkey 2", 0),
            ("sendkey 3", 0),
            ("sendkey 4", 0),
            ("sendkey 5", 0),
        ],
    ),
    (HOLD_LINE, &[("sendkey x 3000", 0)]),
    (CHORD_LINE, &[("sendkey ctrl-alt-delete", 0)]),
    (UNREAD_LINE, &[("sendkey y", 0)]),
    (BEFORE_LINE, &[("sendkey z", 0)]),
];

/// Where the typed kernel is built.
pub(crate) fn target() -> PathBuf {
    crate::target_dir().join("typed-keys")
}

/// Clippy on the typed build, then the build, packed and signed.
pub(crate) fn build() -> Result<Vec<u8>> {
    stack_overflow::clippy_with(&target(), toolchain::typed_keys_config()?)?;
    stack_overflow::build_with(
        &target(),
        &toolchain::typed_keys_config()?,
        MARKER,
        "KERNEL.typed-keys.VNBF",
    )
}

/// Whether `boot-test`'s filter `only` chooses the typed boot, as `select_scenarios` would: its kernel is
/// built only then.
pub(crate) fn chosen(only: &str) -> bool {
    only.is_empty() || only.split(',').any(|part| LABEL.contains(part))
}

/// `cargo xtask boot-typed-keys`: the build and the boot, on the machine `base` describes.
pub(crate) fn boot(base: &Settings) -> Result {
    let started = Instant::now();
    let kernel = build()?;
    crate::run_scenario(&scenario(base), &kernel, base, None)
        .map_err(|e| format!("boot-typed-keys: {e}"))?;
    println!(
        "xtask: boot-typed-keys passed in {} s",
        started.elapsed().as_secs()
    );
    Ok(())
}

/// The boot: `boot-test`'s kernel boot on the machine `settings` describes, its screen judged as that boot's,
/// with the second monitor for the typing and the typed proof's lines.
pub(crate) fn scenario(settings: &Settings) -> Scenario {
    let mut scenario = crate::boot_scenario(settings);
    scenario.label = LABEL;
    scenario.built = Some(target());
    scenario.picture = Some(Looks {
        during: &[],
        end: crate::check_screen_text,
        typed: TYPING,
    });
    if let Some(at) = scenario
        .markers
        .iter()
        .position(|m| m == crate::KEYBOARD_LENT)
    {
        scenario.markers.splice(at..=at, markers());
    }
    scenario
}

/// The typed proof's lines, in order, in place of the program's line in a boot that types nothing. The
/// numbers the kernel measures (its waits each way, the time to the next loan, the process's number) are
/// left out; the kernel judges them.
fn markers() -> Vec<String> {
    vec![
        READY_LINE.into(),
        "intuence-kernel: keyboard: typed keys boot: typed_keys read 24 events: a, b, shift with c, return, delete and keypad enter, in order, each pressed then released, shift's bit on c: true; 1 to 5 at once, each pressed before it was released: true".into(),
        HOLD_LINE.into(),
        "intuence-kernel: keyboard: typed_keys was lent the display and the keyboard, with read and wait alone, and its first read was told to wait and its copy and its send of the handle refused: true; taken back with the display, its read answered loan_ended after ".into(),
        " through a port: true; it ended with its own code: true; the console had the screen again: true".into(),
        CHORD_LINE.into(),
        "intuence-kernel: keyboard: the secure attention key: process ".into(),
        "'s loan ended, and it is lent nothing more in this boot".into(),
        "intuence-kernel: keyboard: typed keys boot: the first holder waited through wait_one and through a port: true; x, held from its loan into the next one's, which began ".into(),
        format!(
            " ms after the press, within the hold of {HOLD} ms: true; the new holder's first read was told to wait, and it read no release of x: true; at the secure attention key it read left control and left alt pressed, and nothing of delete, then loan_ended: true; it is lent neither the display nor the keyboard again: true; it ended with its own code: true; the console had the screen again: true"
        ),
        UNREAD_LINE.into(),
        "intuence-kernel: keyboard: typed keys boot: a holder that read nothing after it was ready had y typed, and the display was taken back with y queued: true; the next holder's first read was told to wait, and it read nothing of y: true; taken back with the display, its read answered loan_ended: true; both ended with their own code: true; the console had the screen again: true".into(),
        BEFORE_LINE.into(),
        "intuence-kernel: keyboard: typed keys boot: a holder that read z's press before the keyboard thread's round, its release still queued, was woken through its port by that round: true; it ended with its own code: true; the console had the screen again: true".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hold xtask types is the one the markers name, and each key typed alone is followed by a pause.
    #[test]
    fn the_typing_holds_x_for_the_hold_and_pauses_between_keys() {
        let hold = TYPING
            .iter()
            .flat_map(|(_, keys)| keys.iter())
            .find(|(k, _)| k.starts_with("sendkey x "));
        assert_eq!(
            hold.map(|(k, _)| *k),
            Some(format!("sendkey x {HOLD}").as_str())
        );
        let (line, keys) = TYPING[0];
        assert_eq!(line, READY_LINE);
        assert!(keys.iter().take(6).all(|&(_, pause)| pause == GAP));
        assert!(keys.iter().skip(6).all(|&(_, pause)| pause == 0));
        assert!(
            TYPING
                .iter()
                .all(|(_, keys)| keys.iter().all(|(k, _)| k.starts_with("sendkey ")))
        );
    }

    /// The filter chooses the typed boot as `select_scenarios` would choose its scenario.
    #[test]
    fn the_filter_chooses_by_label() {
        assert!(chosen(""));
        assert!(chosen("typed"));
        assert!(chosen("kernel boot,typed keys"));
        assert!(!chosen("kernel boot"));
    }

    /// Whether the boot types is the machine's description, not the kernel's answer: on a machine that routes
    /// IRQ 1, the typed scenario expects every typed line and not the keyboard's "not supported", so a kernel
    /// that answered "not supported" there would fail on the first typed line it never printed, and xtask,
    /// which types only at those lines, would type nothing. Only a machine described as unable to route IRQ 1
    /// (AMD-Vi) drops the typed lines, and then expects the "not supported" answer in their place.
    #[test]
    fn only_a_machine_that_cannot_route_irq_1_boots_without_typing() {
        let typed = scenario(&Settings::default());
        for line in markers() {
            assert!(typed.markers.contains(&line), "{line:?}");
        }
        assert!(
            !typed
                .markers
                .iter()
                .any(|m| m.contains("keyboard: not supported"))
        );
        let amd = scenario(&Settings {
            iommu: crate::Iommu::Amd,
            ..Settings::default()
        });
        assert!(!amd.markers.iter().any(|m| markers().contains(m)));
        assert!(
            amd.markers
                .iter()
                .any(|m| m.contains("keyboard: not supported: IRQ 1 is not routed"))
        );
    }
}
