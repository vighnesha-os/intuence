//! Fuzz target `net_echo` (TASKS item 285, the ring-0 network parsers): an Ethernet frame through IPv4 to an ICMP echo message, as the proof's ping waits read it (`harness/src/network.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::network::echo(data);
});
