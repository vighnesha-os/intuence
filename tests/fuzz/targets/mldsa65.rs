//! Fuzz target `mldsa65` (TASKS item 153): `intuence-crypto`'s ML-DSA-65 verifier under the committed real test keys, with its oracle (`harness/src/mldsa.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    let _ = intuence_fuzz_harness::mldsa::exercise(data);
});
