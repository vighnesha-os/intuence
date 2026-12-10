//! Fuzz target `tftp_packet` (TASKS item 285, the ring-0 network parsers): a TFTP packet through `tftp::parse` and a fresh download (`harness/src/tftp.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::tftp::packet(data);
});
