//! Fuzz target `virtio` (TASKS item 153, the device parsers): a virtio-net function's configuration space, BARs, features, net configuration and packet header (`harness/src/virtio.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::virtio::exercise(data);
});
