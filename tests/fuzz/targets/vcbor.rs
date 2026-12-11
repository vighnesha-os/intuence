//! Fuzz target `vcbor` (TASKS item 144): VCBOR-1 as raw bytes: the validator, the cursor and the KRN manifest decoder (`harness/src/vcbor.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::vcbor::exercise(data);
});
