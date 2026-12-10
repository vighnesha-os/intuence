//! Fuzz target `dhcp_client` (TASKS item 285, the ring-0 network parsers): the proof's ARP wait and DHCP client fed frames in the proof's own order (`harness/src/dhcp.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::dhcp::client(data);
});
