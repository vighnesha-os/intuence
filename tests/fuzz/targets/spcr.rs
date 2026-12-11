//! Fuzz target `spcr` (TASKS item 153): an SPCR as raw bytes, through the header check and `intuence-spcr`'s parser (`harness/src/spcr.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::spcr::raw(data);
});
