//! Fuzz target `loader_place` (TASKS item 144): raw bytes resealed as a VNBF image, then the UEFI loader's verification and placement (`harness/src/vnbf.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::vnbf::exercise_loader(data);
});
