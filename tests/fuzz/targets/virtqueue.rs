//! Fuzz target `virtqueue` (TASKS item 153, the device parsers): a split virtqueue's rings, driven by the driver and written by a device (`harness/src/virtqueue.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::virtqueue::exercise(data);
});
