//! Fuzz target `vnbf_image_built` (TASKS item 144): VNBF images written from the fuzzer's choices with their digests sealed, then every reader of them and the loader's paths (`harness/src/vnbf.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::vnbf::built(data);
});
