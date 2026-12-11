//! Fuzz target `vnbf_image` (TASKS item 144): a VNBF container as raw bytes, parsed under each option set and judged against VNBF §4 (`harness/src/vnbf.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::vnbf::exercise(data);
});
