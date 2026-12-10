//! Fuzz target `acpi_tables` (TASKS item 153): an ACPI table as raw bytes, sealed if the first byte asks, through every reader of `intuence-acpi-tables` (`harness/src/acpi.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::acpi::raw(data);
});
