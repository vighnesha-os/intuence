//! Fuzz target `pci` (TASKS item 153, the device parsers): PCIe configuration space for up to four functions, and an MCFG (`harness/src/pci.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: origins_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    origins_fuzz_harness::pci::exercise(data);
});
