//! Fuzz target `dhcp_frame` (TASKS item 285, the ring-0 network parsers): an Ethernet frame through `dhcp::message_in_frame` to `dhcp::parse` (`harness/src/dhcp.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::dhcp::frame(data);
});
