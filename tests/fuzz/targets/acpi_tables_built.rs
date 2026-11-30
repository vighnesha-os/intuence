//! Fuzz target `acpi_tables_built` (TASKS item 153): ACPI tables written from the fuzzer's choices, through every reader of `origins-acpi-tables` (`harness/src/acpi.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: origins_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    origins_fuzz_harness::acpi::built(data);
});
