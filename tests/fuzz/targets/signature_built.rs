//! Fuzz target `signature_built` (TASKS item 144): signature blocks written from the fuzzer's choices (`harness/src/signature.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: origins_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    origins_fuzz_harness::signature::built(data);
});
