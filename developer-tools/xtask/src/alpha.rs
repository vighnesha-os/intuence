//! TASKS item 240: `cargo xtask boot-alpha`, the developer alpha's kernel, booted once.
//!
//! The build is the kernel with one more flag, `--cfg origin_alpha` ([`CFG`]), given by
//! `toolchain::alpha_config` alone, into `target/alpha` ([`target`]). It does all that the normal one does,
//! up to the verdict. It then launches the program that draws the first frame once more, and its picture
//! stays for 8 seconds, for a person to see. Nothing else of the flag's is in it. It is held apart from the
//! normal image as the stack-overflow boot's is ([`crate::stack_overflow`], whose build and Clippy it
//! shares): its text, "alpha: the picture" ([`MARKER`]), by F2 (`reproducible::gate`), which [`build`]
//! shows can see it, and its flag's name, with the one function that gives it, by F1 (`bench::gate`).
//!
//! The boot must say all that the kernel's boot says, in its order, with the picture's lines between the
//! verdict and the last one. While the picture stays, QEMU is asked for what is on the screen, and every
//! pixel of that is compared with the frame this command draws itself, with the same crate as the kernel and
//! the program ([`check_picture`]). At the size the frame's CRC is published for, which is QEMU's own, the CRC
//! is asked of QEMU's picture too: a frame that had changed in that crate would be the same on both sides, and
//! is not the same there. Once the boot is over, the screen must hold the console's text again.
//!
//! `boot-matrix` runs it.

use framekernel::raster::{
    FIRST_FRAME_CRC, FIRST_FRAME_HEIGHT, FIRST_FRAME_WIDTH, Surface, first_frame,
};

use crate::settings::Settings;
use crate::{
    Completed, HALT_LINE, Result, Scenario, boot_scenario, check_kernel_boot, disk, run_scenario,
    screen, stack_overflow, toolchain,
};

/// The text every line this build adds holds, and no other image may (F2).
pub(crate) const MARKER: &[u8] = b"alpha: the picture";

/// The flag's name, which only [`FILES`] may hold (F1).
pub(crate) const CFG: &str = "origin_alpha";

/// The files that may name the flag, each for a reason (F1, as for the bench flag).
pub(crate) const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "the flag's check-cfg declaration"),
    ("framekernel/src/kernel.rs", "the call"),
    ("framekernel/src/frame_proof.rs", "the launch"),
    (
        "framekernel/src/sched.rs",
        "the boot processor's scheduler, started once more",
    ),
    (
        "developer-tools/xtask/src/toolchain.rs",
        "the one place the flag is given",
    ),
    ("developer-tools/xtask/src/alpha.rs", "this command"),
];

/// The function that gives the flag, which only [`CONFIG_FILES`] may name (F1): a build that called
/// it would carry the flag without naming it.
pub(crate) const CONFIG_FN: &str = "alpha_config";

/// The files that may name [`CONFIG_FN`].
pub(crate) const CONFIG_FILES: &[(&str, &str)] = &[
    ("developer-tools/xtask/src/toolchain.rs", "its definition"),
    ("developer-tools/xtask/src/alpha.rs", "its one caller"),
];

/// How the kernel's line begins that says the picture is on the screen, and stays: the screen is looked at
/// as soon as it is there.
const STAYS: &str = "origin-kernel: alpha: the picture is on the screen for 8 s: ";

/// Where this build goes, apart from every other build.
pub(crate) fn target() -> std::path::PathBuf {
    crate::target_dir().join("alpha")
}

/// `cargo xtask boot-alpha`: Clippy on the build, the build, and its boot on the machine the settings give.
pub(crate) fn boot(base: &Settings) -> Result {
    stack_overflow::clippy_with(&target(), toolchain::alpha_config()?)?;
    let kernel = build()?;
    run_scenario(&scenario(base), &kernel, base, None).map_err(|e| format!("boot-alpha: {e}"))?;
    println!(
        "xtask: boot-alpha passed: after the verdict a program's picture stayed on the screen for 8 s; QEMU's own picture of it had every pixel of the frame, and then the console's text again"
    );
    Ok(())
}

/// Builds, packs and signs the kernel with the flag, and returns the signed image. Fails unless
/// the unsigned image holds [`MARKER`] (F2's control).
pub(crate) fn build() -> Result<Vec<u8>> {
    stack_overflow::build_with(
        &target(),
        &toolchain::alpha_config()?,
        MARKER,
        "KERNEL.alpha.ONBF",
    )
}

/// The kernel's boot, with what this build adds between the verdict and the last line.
fn scenario(settings: &Settings) -> Scenario {
    let mut scenario = boot_scenario(settings);
    let halt = scenario.markers.iter().rposition(|m| m == HALT_LINE);
    let at = halt.unwrap_or(scenario.markers.len());
    scenario.markers.splice(
        at..at,
        [
            format!(
                "{STAYS}{} pixels of {FIRST_FRAME_WIDTH} by {FIRST_FRAME_HEIGHT} read back, 0 of them not the frame's, and 0 words beside them not zero",
                FIRST_FRAME_WIDTH * FIRST_FRAME_HEIGHT
            ),
            format!(" ended; {}", crate::SCREEN_AGAIN),
            "origin-kernel: alpha: the picture: worked".into(),
        ],
    );
    Scenario {
        label: "the alpha's kernel",
        picture: Some(STAYS),
        check: Some(check),
        built: Some(target()),
        ..scenario
    }
}

/// The whole boot: the kernel's own checks, with the console's text on the screen at the end, and the picture
/// that was there before it.
fn check(done: &Completed, settings: &Settings) -> Result {
    check_kernel_boot(done, settings)?;
    let picture = done.picture.as_ref();
    check_picture(picture.ok_or("no picture was taken while the frame stayed")?)
}

/// `image` against the frame, drawn here for its size, and its CRC against the published one.
fn check_picture(image: &screen::Image) -> Result {
    let size = |n: u32| i32::try_from(n).map_err(|e| format!("the picture's size: {e}"));
    let (width, height) = (size(image.width)?, size(image.height)?);
    if (width, height) != (FIRST_FRAME_WIDTH, FIRST_FRAME_HEIGHT) {
        return Err(format!(
            "the picture is {width} by {height}, and the frame's CRC is published for {FIRST_FRAME_WIDTH} by {FIRST_FRAME_HEIGHT}"
        ));
    }
    let mut frame = vec![0u32; image.width as usize * image.height as usize];
    let mut surface = Surface::new(&mut frame, width, height, width).ok_or("no such surface")?;
    first_frame(&mut surface);
    // Every pixel of the frame is opaque, so QEMU's three bytes of one are all there is to it.
    let shown: Vec<u32> = (0..image.height)
        .flat_map(|y| (0..image.width).map(move |x| (x, y)))
        .map(|(x, y)| 0xFF00_0000 | image.pixel(x, y))
        .collect();
    let wrong = || frame.iter().zip(&shown).enumerate();
    if let Some((at, (drawn, shown))) = wrong().find(|(_, (drawn, shown))| drawn != shown) {
        return Err(format!(
            "{} of QEMU's {} pixels are not the frame's; the first, at {}, {}, is {shown:#010x} and not {drawn:#010x}",
            wrong().filter(|(_, (drawn, shown))| drawn != shown).count(),
            frame.len(),
            at % image.width as usize,
            at / image.width as usize,
        ));
    }
    let bytes: Vec<u8> = shown.iter().flat_map(|pixel| pixel.to_le_bytes()).collect();
    let crc = disk::crc32(&bytes);
    if crc != FIRST_FRAME_CRC {
        return Err(format!(
            "the CRC of QEMU's picture is {crc:#010x}, and the frame's published one is {FIRST_FRAME_CRC:#010x}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen dump of `width` by `height` pixels, each of `colour`.
    fn dump(width: u32, height: u32, mut colour: impl FnMut(u32, u32) -> u32) -> screen::Image {
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        for (y, x) in (0..height).flat_map(|y| (0..width).map(move |x| (y, x))) {
            ppm.extend_from_slice(&colour(x, y).to_be_bytes()[1..]);
        }
        screen::parse_ppm(&ppm).unwrap()
    }

    /// The frame at its published size.
    fn frame() -> Vec<u32> {
        let mut frame = vec![0; (FIRST_FRAME_WIDTH * FIRST_FRAME_HEIGHT) as usize];
        let (width, height) = (FIRST_FRAME_WIDTH, FIRST_FRAME_HEIGHT);
        first_frame(&mut Surface::new(&mut frame, width, height, width).unwrap());
        frame
    }

    const SIZE: (u32, u32) = (FIRST_FRAME_WIDTH as u32, FIRST_FRAME_HEIGHT as u32);

    #[test]
    fn the_frame_passes_and_one_wrong_pixel_does_not() {
        let frame = frame();
        let at = |x: u32, y: u32| frame[(y * SIZE.0 + x) as usize];
        assert_eq!(check_picture(&dump(SIZE.0, SIZE.1, at)), Ok(()));
        let last = dump(SIZE.0, SIZE.1, |x, y| {
            at(x, y) ^ u32::from((x, y) == (SIZE.0 - 1, SIZE.1 - 1))
        });
        let problem = check_picture(&last).unwrap_err();
        assert!(problem.starts_with("1 of QEMU's "), "{problem}");
        assert!(problem.contains("at 1279, 799, is "), "{problem}");
    }

    #[test]
    fn a_screen_without_its_last_line_or_with_its_colours_reversed_fails() {
        let frame = frame();
        let at = |x: u32, y: u32| frame[(y * SIZE.0 + x) as usize];
        let short = dump(
            SIZE.0,
            SIZE.1,
            |x, y| {
                if y == SIZE.1 - 1 { 0 } else { at(x, y) }
            },
        );
        assert!(check_picture(&short).is_err());
        let reversed = dump(SIZE.0, SIZE.1, |x, y| at(x, y).swap_bytes() >> 8);
        assert!(check_picture(&reversed).is_err());
        // Another size than the published one is no frame to judge.
        assert!(check_picture(&dump(64, 48, |_, _| 0)).is_err());
    }

    #[test]
    fn the_boot_is_the_kernels_with_the_picture_before_its_last_line() {
        let settings = Settings::default();
        let (alpha, kernel) = (scenario(&settings), boot_scenario(&settings));
        let n = kernel.markers.len();
        assert_eq!(alpha.markers.len(), n + 3);
        assert_eq!(alpha.markers[..n - 1], kernel.markers[..n - 1]);
        assert_eq!(alpha.markers.last(), kernel.markers.last());
        assert!(alpha.markers[n - 1].starts_with(STAYS));
        assert_eq!(alpha.picture, Some(STAYS));
    }
}
