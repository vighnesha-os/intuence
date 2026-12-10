//! Fuzz target `nvme` (TASKS item 153, the device parsers): an NVMe controller's registers, Identify pages and completions, and the guard every command passes (`harness/src/nvme.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::nvme::exercise(data);
});
