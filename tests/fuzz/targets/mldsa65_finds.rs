//! The control of `mldsa65` (TASKS item 153): the same target with a planted failure, which the
//! fuzzer must reach within `cargo xtask fuzz`'s limit (`harness/src/mldsa.rs`,
//! `exercise_planted`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::mldsa::exercise_planted(data);
});
