//! Fuzz target `tftp_download` (TASKS item 285, the ring-0 network parsers): the proof's TFTP transfer fed frames in its own order (`harness/src/tftp.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::tftp::download(data);
});
