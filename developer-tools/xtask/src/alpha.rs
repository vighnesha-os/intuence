//! TASKS items 240 and 255: `cargo xtask boot-alpha`, the developer alpha's kernel, booted twice.
//!
//! The build is the kernel with one more flag, `--cfg origin_alpha` ([`CFG`]), given by
//! `toolchain::alpha_config` alone, into `target/alpha` ([`target`]). It does all that the normal one does,
//! up to the verdict. It then launches the program that draws the first frame once more, and its picture
//! stays for 8 seconds, for a person to see. Its screen shows two pages in plain words
//! (`docs/design/ALPHA_SCREENS.md`), and the log that every other build draws there is drawn into memory, until
//! something ends the boot before the last page. The build is held apart from the normal image as the
//! stack-overflow boot's is ([`crate::stack_overflow`], whose build and Clippy it shares): its text, "alpha: the
//! picture" ([`MARKER`]), by F2 (`reproducible::gate`), which [`build`] shows can see it, and its flag's name,
//! with the one function that gives it, by F1 (`bench::gate`).
//!
//! **The first boot** must say all that the kernel's boot says, in its order, with the picture's lines between
//! the verdict and the last one. QEMU is asked for what is on the screen four times, and the letters are read
//! back from its pixels:
//! - early, and after the programs that were lent the display have ended, the first page must be there, whole,
//!   with a dot or an X for each check that had ended by then, as the boot's verdict says they ended, and more
//!   of them the second time ([`check_first`]);
//! - while the picture stays, every pixel is compared with the frame this command draws itself, with the same
//!   crate as the kernel and the program ([`check_picture`]). At the size the frame's CRC is published for,
//!   which is QEMU's own, the CRC is asked of QEMU's picture too: a frame that had changed in that crate would
//!   be the same on both sides, and is not the same there;
//! - once the boot is over, the last page must be there, with what the verdict says ([`shows_last`]).
//!
//! The pages' text is `framekernel::alpha_page`'s on both sides, and its own tests hold it to the document.
//!
//! **The second boot** is the same kernel on a processor without AVX2, which it must refuse: the screen must
//! then show the log, as any other build's does.
//!
//! `boot-matrix` runs it.

use framekernel::alpha_page::{self, Disk, Found, Page, Picture};
use framekernel::bootproof::{Proof, Tally};
use framekernel::raster::{
    FIRST_FRAME_CRC, FIRST_FRAME_HEIGHT, FIRST_FRAME_WIDTH, Surface, first_frame,
};

use crate::settings::Settings;
use crate::{
    Completed, HALT_LINE, Look, Looks, Result, Scenario, boot_scenario, check_kernel_log,
    check_screen, disk, run_scenario, screen, stack_overflow, toolchain, verdict_failed_beyond,
};

/// The text every line this build adds holds, and no other image may (F2).
pub(crate) const MARKER: &[u8] = b"alpha: the picture";

/// The flag's name, which only [`FILES`] may hold (F1).
pub(crate) const CFG: &str = "origin_alpha";

/// The files that may name the flag, each for a reason (F1, as for the bench flag).
pub(crate) const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "the flag's check-cfg declaration"),
    (
        "framekernel/src/lib.rs",
        "the module with the alpha's screen",
    ),
    ("framekernel/src/alpha.rs", "the alpha's screen"),
    (
        "framekernel/src/kernel.rs",
        "the last page, and the ends before it",
    ),
    ("framekernel/src/frame_proof.rs", "the picture's launch"),
    ("framekernel/src/bootproof.rs", "a check's dot"),
    (
        "framekernel/src/console.rs",
        "what the console draws on, and two ends",
    ),
    ("framekernel/src/last_report.rs", "a report that fails"),
    (
        "framekernel/src/display.rs",
        "whether the display was lent since",
    ),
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

/// When the screen is looked at while the boot goes on, and what accepts the picture.
const DURING: [Look; 3] = [
    ("origin-kernel: clock: one RTC second lasted ", shows_first),
    (
        "origin-kernel: first frame: every launched process and all they held are gone: heap ",
        shows_first,
    ),
    (STAYS, check_picture),
];

/// Where this build goes, apart from every other build.
pub(crate) fn target() -> std::path::PathBuf {
    crate::target_dir().join("alpha")
}

/// `cargo xtask boot-alpha`: Clippy on the build, the build, and its boots on the machine the settings give.
pub(crate) fn boot(base: &Settings) -> Result {
    stack_overflow::clippy_with(&target(), toolchain::alpha_config()?)?;
    let kernel = build()?;
    run_scenario(&scenario(base), &kernel, base, None).map_err(|e| format!("boot-alpha: {e}"))?;
    let old = Settings {
        cpu: format!("{},-avx2", base.cpu),
        ..base.clone()
    };
    run_scenario(&refused(base), &kernel, &old, None).map_err(|e| format!("boot-alpha: {e}"))?;
    println!(
        "xtask: boot-alpha passed: the first page was on the screen with the checks that had ended; after the verdict a program's picture stayed for 8 s, with every pixel of the frame; then the last page said what the verdict says; and a processor the kernel refuses left the log on the screen"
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
        picture: Some(Looks {
            during: &DURING,
            end: shows_last,
        }),
        check: Some(check),
        built: Some(target()),
        ..scenario
    }
}

/// The boot on a processor below the baseline: nothing comes after the line that says so, and the screen is the
/// console's.
fn refused(settings: &Settings) -> Scenario {
    const REFUSED: &str = ": CPU baseline failed";
    let mut scenario = boot_scenario(settings);
    scenario.failures.retain(|failure| *failure != REFUSED);
    Scenario {
        label: "the alpha's kernel on a processor it refuses",
        markers: vec![
            "origin-boot: exiting boot services; entering the Framekernel".into(),
            "origin-kernel: console: framebuffer ".into(),
            "origin-kernel: this CPU is below the x86-64-v3 baseline ".into(),
            " AVX2".into(),
            REFUSED.into(),
        ],
        check: Some(|done, _| check_screen(done)),
        quiet: Some(std::time::Duration::from_secs(2)),
        built: Some(target()),
        ..scenario
    }
}

/// The whole boot: the kernel's own checks, and what was on the screen each time it was looked at.
fn check(done: &Completed, settings: &Settings) -> Result {
    check_kernel_log(done, settings)?;
    let [early, late, picture] = done.pictures.as_slice() else {
        return Err(format!(
            "the screen was looked at {} times while the boot went on, and not {}",
            done.pictures.len(),
            DURING.len()
        ));
    };
    let tally = tally(&done.serial)?;
    let early = check_first(early, tally).map_err(|e| format!("the first page, early: {e}"))?;
    let late = check_first(late, tally).map_err(|e| format!("the first page, later: {e}"))?;
    if !(0 < early && early < late && late < Proof::ALL.len()) {
        return Err(format!(
            "the first page had {early} checks early and {late} later, of {}",
            Proof::ALL.len()
        ));
    }
    println!("xtask: the first page had {early} checks early, and {late} later");
    check_picture(picture)?;
    let last = done.screen.as_ref().ok_or("no screen dump was taken")?;
    shows_last(last, &done.serial)
}

/// What a whole boot's checks came to, by its verdict.
fn tally(serial: &str) -> Result<Tally> {
    let failed = verdict_failed_beyond(serial, &[])?;
    if let Some(name) = failed
        .iter()
        .find(|name| Proof::ALL.iter().all(|proof| proof.name() != **name))
    {
        return Err(format!("the verdict names {name:?}, which is no check"));
    }
    let mut tally = Tally::new();
    for &proof in Proof::ALL {
        tally.record(proof, !failed.contains(&proof.name()));
    }
    Ok(tally)
}

/// The rows of the page that `write` writes, as [`screen::page_rows`] gives them.
fn rows(write: impl FnOnce(&mut Page) -> std::fmt::Result) -> Result<Vec<String>> {
    let mut page = Page::new();
    write(&mut page).map_err(|e| format!("the page: {e}"))?;
    let rows = page.cells().iter().take(page.rows());
    Ok(rows
        .map(|row| String::from_utf8_lossy(row).trim_end().to_string())
        .collect())
}

/// Fails unless `shown` is `expected`, and names the first row that is not.
fn same_rows(shown: &[String], expected: &[String]) -> Result {
    let row = (0..shown.len().max(expected.len())).find(|&k| shown.get(k) != expected.get(k));
    row.map_or(Ok(()), |k| {
        Err(format!(
            "the page's row {k} is not what it must be:\n  on the screen: {:?}\n  expected:      {:?}",
            shown.get(k),
            expected.get(k)
        ))
    })
}

/// Whether the first page is on the screen: every cell a letter, and every row above its progress what it must
/// be. What the progress says is for [`check_first`], once the verdict is known.
fn shows_first(image: &screen::Image) -> Result {
    let fixed = rows(|page| alpha_page::write_first(page, Tally::new()))?;
    let shown = screen::page_rows(image)?;
    same_rows(shown.get(..fixed.len()).unwrap_or(&shown), &fixed)
}

/// The first page of a boot whose checks came to `tally` in the end: how many of them it had. Each row of the
/// progress must be there from its first check on, and have the marks of some of its checks, in their order.
fn check_first(image: &screen::Image, tally: Tally) -> Result<usize> {
    /// Where a row's marks begin.
    const MARKS: usize = 23;
    shows_first(image)?;
    let fixed = rows(|page| alpha_page::write_first(page, Tally::new()))?.len();
    let whole = rows(|page| alpha_page::write_first(page, tally))?;
    let shown = screen::page_rows(image)?;
    let mut marks = 0;
    for (row, whole) in shown.iter().zip(&whole).skip(fixed) {
        let of = |row: &str| {
            let (name, marks) = row.split_at_checked(MARKS)?;
            Some((name.to_string(), marks.to_string()))
        };
        let (Some((name, some)), Some((expected, all))) = (of(row), of(whole)) else {
            return Err(format!("no row of the progress: {row:?}"));
        };
        // Each of `some` found in what follows the one before it: a subsequence.
        let mut all = all.chars();
        if name != expected || some.is_empty() || !some.chars().all(|c| all.any(|a| a == c)) {
            return Err(format!(
                "the progress has {row:?}, and the boot's checks come to {whole:?}"
            ));
        }
        marks += some.len();
    }
    if shown.len() > whole.len() {
        return Err(format!("{} rows, of {}", shown.len(), whole.len()));
    }
    Ok(marks)
}

/// The last page, for the boot's verdict on the machine `boot-test` boots: a prepared disk, QEMU's own network,
/// and a screen.
fn shows_last(image: &screen::Image, serial: &str) -> Result {
    let found = Found {
        disk: Disk::Written,
        network_card: true,
        picture: Picture::Worked,
    };
    let tally = tally(serial)?;
    let expected = rows(|page| alpha_page::write_last(page, tally, found))?;
    same_rows(&screen::page_rows(image)?, &expected).map_err(|e| format!("the last page: {e}"))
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
        let looks = alpha
            .picture
            .expect("the alpha's screen is not the console's");
        assert_eq!(looks.during.last().map(|(line, _)| *line), Some(STAYS));
        // Each of the lines is one the boot must say, and they come in this order.
        let mut markers = alpha.markers.iter();
        for (line, _) in looks.during {
            assert!(markers.any(|m| m.starts_with(line)), "{line}");
        }
    }

    /// The screen with what `write` writes, drawn by the kernel's own code at QEMU's size.
    fn page(write: impl FnOnce(&mut Page) -> std::fmt::Result) -> Vec<u32> {
        let (width, height) = SIZE;
        let display = origin_boot_info::Framebuffer {
            base: 0x1000,
            size: u64::from(width) * 4 * u64::from(height),
            virtual_base: 0,
            width,
            height,
            stride: width * 4,
            red_mask: 0x00FF_0000,
            green_mask: 0x0000_FF00,
            blue_mask: 0x0000_00FF,
        };
        struct Pixels(Vec<u32>);
        impl framekernel::fbconsole::PixelSink for Pixels {
            fn write32(&mut self, offset: usize, value: u32) {
                self.0[offset / 4] = value;
            }
        }
        let mut pixels = Pixels(vec![0; (width * height) as usize]);
        let screen = framekernel::fbconsole::Screen::new(&display).unwrap();
        let screen = screen.for_page(80, 25).unwrap();
        assert!(screen.blank(&mut pixels, 256, &mut || true));
        let mut page = Page::new();
        write(&mut page).unwrap();
        for (row, cells) in (0..).zip(page.cells()) {
            for (column, &byte) in (0..).zip(cells) {
                assert!(screen.put(&mut pixels, (column, row), byte, 256, &mut || true));
            }
        }
        pixels.0
    }

    fn image(pixels: &[u32]) -> screen::Image {
        dump(SIZE.0, SIZE.1, |x, y| pixels[(y * SIZE.0 + x) as usize])
    }

    /// A boot that has come to its check number `ended`, the speculation controls having failed.
    fn until(ended: usize) -> Tally {
        let mut tally = Tally::new();
        for &proof in &Proof::ALL[..ended] {
            tally.record(proof, proof != Proof::SpeculationControls);
        }
        tally
    }

    #[test]
    fn the_first_page_is_read_back_with_the_checks_it_had() {
        let whole = until(Proof::ALL.len());
        for ended in [0, 1, 20, 60, Proof::ALL.len()] {
            let image = image(&page(|p| alpha_page::write_first(p, until(ended))));
            assert_eq!(shows_first(&image), Ok(()));
            assert_eq!(check_first(&image, whole), Ok(ended));
        }
        // A check that ended before one in front of it in the table is only a mark of its row.
        let mut early = until(3);
        early.record(Proof::ALL[7], true);
        let image = image(&page(|p| alpha_page::write_first(p, early)));
        assert_eq!(check_first(&image, whole), Ok(4));
    }

    #[test]
    fn a_first_page_that_is_not_the_boots_fails() {
        let whole = until(Proof::ALL.len());
        let judged = |pixels: &[u32]| check_first(&image(pixels), whole);
        let good = page(|p| alpha_page::write_first(p, until(40)));
        assert_eq!(judged(&good), Ok(40));
        // One pixel of a letter, one beside the page's letters, and the console's bar.
        for at in [40 * 1280 + 60, 799 * 1280 + 1279] {
            let mut pixels = good.clone();
            pixels[at] ^= 1;
            assert!(judged(&pixels).is_err(), "{at}");
        }
        // A check that passed and is shown as failed, and the other way round.
        let mut wrong = Tally::new();
        for &proof in &Proof::ALL[..40] {
            wrong.record(
                proof,
                proof != Proof::Heap && proof != Proof::SpeculationControls,
            );
        }
        for tally in [wrong, {
            let mut all = Tally::new();
            Proof::ALL[..40].iter().for_each(|&p| all.record(p, true));
            all
        }] {
            let problem = judged(&page(|p| alpha_page::write_first(p, tally))).unwrap_err();
            assert!(problem.contains("the boot's checks come to"), "{problem}");
        }
        // The last page, a page without its first limit, and the console's own text.
        let found = Found {
            disk: Disk::Written,
            network_card: true,
            picture: Picture::Worked,
        };
        assert!(judged(&page(|p| alpha_page::write_last(p, whole, found))).is_err());
        assert!(judged(&vec![0x000B_111A; good.len()]).is_err());
    }

    #[test]
    fn the_last_page_must_say_what_the_verdict_says() {
        let verdict = |failed: &str| {
            format!(
                "origin-kernel: boot verdict: degraded: some of {} proofs passed; failed: {failed}\n",
                Proof::ALL.len()
            )
        };
        let shown = |tally, found| image(&page(|p| alpha_page::write_last(p, tally, found)));
        let found = Found {
            disk: Disk::Written,
            network_card: true,
            picture: Picture::Worked,
        };
        let whole = until(Proof::ALL.len());
        let image = shown(whole, found);
        assert_eq!(shows_last(&image, &verdict("speculation controls")), Ok(()));
        // Another verdict, one that names no check, and none at all.
        assert!(shows_last(&image, &verdict("speculation controls, NVMe (no storage)")).is_err());
        assert!(shows_last(&image, &verdict("gremlins")).is_err());
        assert!(shows_last(&image, "").is_err());
        // Another page for the same verdict: the row is named.
        let no_disk = Found {
            disk: Disk::None,
            ..found
        };
        let problem = shows_last(&shown(whole, no_disk), &verdict("speculation controls"));
        let problem = problem.unwrap_err();
        assert!(
            problem.contains("on the screen: Some(\"  Disk      Not tested."),
            "{problem}"
        );
        assert!(
            problem.contains("expected:      Some(\"  Disk      Worked."),
            "{problem}"
        );
    }

    #[test]
    fn the_refused_boot_ends_at_the_line_that_refuses_it() {
        let refused = refused(&Settings::default());
        assert!(refused.picture.is_none());
        assert_eq!(
            refused.markers.last().map(String::as_str),
            Some(": CPU baseline failed")
        );
        assert!(!refused.failures.contains(&": CPU baseline failed"));
        assert!(refused.failures.contains(&"origin-kernel: panic:"));
    }
}
