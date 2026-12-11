//! Fuzz target `vcbor_built` (TASKS item 144): VCBOR-1 documents and KRN manifests written from the fuzzer's choices (`harness/src/vcbor.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::vcbor::built(data);
});
