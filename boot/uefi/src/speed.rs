//! R&D item 4 (never merged): what each verification primitive costs in the boot's integer code.
//!
//! The loader's target compiles as the kernel's does, with `fxsr` as its only feature: no SSE, no
//! BMI2, no SHA extensions. So the figures here are those of the integer code the kernel would
//! run too. Each primitive runs alone, over fixed inputs, between two `lfence; rdtsc; lfence`
//! stamps, with the interrupts as the firmware leaves them. The figures are in ticks only: the
//! counter's rate is the kernel's "TSC N Hz" line in the same boot.
//!
//! The inputs:
//! - SHA-256 over what `vnbf_merkle::leaf_hash` hashes for a page: 0x00, the index (8 bytes,
//!   little-endian) and 4,096 bytes, in one update;
//! - SHA-512 over 4,096 bytes;
//! - one valid vector each for Ed25519, ML-DSA-65 and ML-DSA-87, from the project's own
//!   differential files ([`vectors`]).
//!
//! Under QEMU's software processor, which CPUID's hypervisor leaf names, each runs
//! [`UNDER_TCG`] times only: a check that the code runs, never a figure.

use core::arch::asm;
use core::fmt::Write;
use core::hint::black_box;

use intuence_boot_uefi::console::ConOut;
use intuence_crypto::{Sha256, Sha512, ed25519_verify, mldsa65_verify, mldsa87_verify};

#[path = "speed_vectors.rs"]
mod vectors;

/// Room for the samples of one primitive.
const MOST: usize = 1_000;
/// Samples of each hash.
const HASHES: usize = 1_000;
/// Samples of each signature's verification.
const SIGNATURES: usize = 100;
/// Samples of each under QEMU's software processor.
const UNDER_TCG: usize = 3;

/// One hex digit's value. Only [`unhex`] calls it, at compile time.
const fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => panic!("not a lowercase hex digit"),
    }
}

/// `hex`, two lowercase digits a byte, as `N` bytes. Only the constants of [`vectors`] call it,
/// so a wrong length or digit stops the build.
pub(crate) const fn unhex<const N: usize>(hex: &str) -> [u8; N] {
    let digits = hex.as_bytes();
    assert!(digits.len() == 2 * N, "the hex is not N bytes long");
    let mut bytes = [0u8; N];
    let mut i = 0;
    while i < N {
        bytes[i] = (nibble(digits[2 * i]) << 4) | nibble(digits[2 * i + 1]);
        i += 1;
    }
    bytes
}

/// The time-stamp counter, with no earlier instruction left to finish and no later one started.
fn stamp() -> u64 {
    let (low, high): (u32, u32);
    // SAFETY: LFENCE and RDTSC read no memory and write EAX and EDX only, and the loader runs at
    // CPL 0, where RDTSC is always allowed. No `preserves_flags`: the flags gate does not list
    // LFENCE.
    unsafe {
        asm!(
            "lfence",
            "rdtsc",
            "lfence",
            out("eax") low,
            out("edx") high,
            options(nomem, nostack),
        );
    }
    (u64::from(high) << 32) | u64::from(low)
}

/// Whether the hypervisor CPUID names is QEMU's software processor ("TCGTCGTCGTCG").
fn under_tcg() -> bool {
    let [_, _, ecx, _] = super::cpuid(1);
    if ecx & (1 << 31) == 0 {
        return false;
    }
    let [_, b, c, d] = super::cpuid(0x4000_0000);
    let mut name = [0u8; 12];
    for (at, word) in name.as_chunks_mut::<4>().0.iter_mut().zip([b, c, d]) {
        at.copy_from_slice(&word.to_le_bytes());
    }
    &name == b"TCGTCGTCGTCG"
}

/// Times `run` `count` times into `samples` and prints the spread. `run` says whether what it
/// verified was good.
fn time(
    out: &mut ConOut,
    name: &str,
    count: usize,
    samples: &mut [u32; MOST],
    mut run: impl FnMut() -> bool,
) {
    let count = count.clamp(1, MOST);
    let mut good = true;
    for slot in samples.iter_mut().take(count) {
        let start = stamp();
        good &= black_box(run());
        let ticks = stamp().wrapping_sub(start);
        *slot = u32::try_from(ticks).unwrap_or(u32::MAX);
    }
    let taken = samples.get_mut(..count).unwrap_or(&mut []);
    taken.sort_unstable();
    let at = |per_thousand: usize| {
        let rank = (taken.len() * per_thousand).div_ceil(1000).max(1);
        taken.get(rank - 1).copied().unwrap_or(0)
    };
    let _ = writeln!(
        out,
        "intuence-boot: speed: {name}: {count} samples; ticks p50 {} p95 {} p99 {} min {} max {}; every one good: {good}",
        at(500),
        at(950),
        at(990),
        taken.first().copied().unwrap_or(0),
        taken.last().copied().unwrap_or(0),
    );
}

/// Times each primitive and prints what it found.
pub(crate) fn time_primitives(out: &mut ConOut) {
    let tcg = under_tcg();
    let (hashes, signatures) = if tcg {
        (UNDER_TCG, UNDER_TCG)
    } else {
        (HASHES, SIGNATURES)
    };
    let _ = writeln!(
        out,
        "intuence-boot: speed: R&D item 4, never merged: each primitive alone in the loader's integer code; under QEMU's software processor: {tcg}"
    );
    let mut samples = [0u32; MOST];
    time(out, "nothing (the stamps)", hashes, &mut samples, || true);

    // The leaf of page 0 of a 4 KiB pattern, as `vnbf_merkle::leaf_hash` lays it out.
    let mut leaf = [0u8; 1 + 8 + 4096];
    for (i, byte) in leaf.iter_mut().enumerate().skip(9) {
        *byte = (i as u8).wrapping_mul(31).wrapping_add(7);
    }
    let leaf_digest = Sha256::digest(&leaf);
    time(
        out,
        "SHA-256 over one page's leaf (4105 bytes)",
        hashes,
        &mut samples,
        || Sha256::digest(black_box(&leaf)) == leaf_digest,
    );
    let page = leaf.get(9..).unwrap_or(&[]);
    let page_digest = Sha512::digest(page);
    time(out, "SHA-512 over 4096 bytes", hashes, &mut samples, || {
        Sha512::digest(black_box(page)) == page_digest
    });
    time(
        out,
        "Ed25519, one 128-byte message",
        signatures,
        &mut samples,
        || {
            ed25519_verify(
                black_box(&vectors::ED25519_PUBLIC_KEY),
                black_box(&vectors::ED25519_MESSAGE),
                black_box(&vectors::ED25519_SIGNATURE),
            )
            .is_ok()
        },
    );
    time(
        out,
        "ML-DSA-65, one 135-byte message",
        signatures,
        &mut samples,
        || {
            mldsa65_verify(
                black_box(&vectors::MLDSA65_PUBLIC_KEY),
                black_box(&vectors::MLDSA65_MESSAGE),
                black_box(&vectors::MLDSA65_CONTEXT),
                black_box(&vectors::MLDSA65_SIGNATURE),
            )
            .is_ok()
        },
    );
    time(
        out,
        "ML-DSA-87, one 135-byte message",
        signatures,
        &mut samples,
        || {
            mldsa87_verify(
                black_box(&vectors::MLDSA87_PUBLIC_KEY),
                black_box(&vectors::MLDSA87_MESSAGE),
                black_box(&vectors::MLDSA87_CONTEXT),
                black_box(&vectors::MLDSA87_SIGNATURE),
            )
            .is_ok()
        },
    );
}
