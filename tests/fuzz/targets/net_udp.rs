//! Fuzz target `net_udp` (TASKS item 285, the ring-0 network parsers): an Ethernet frame through IPv4 to a UDP datagram and its checksum, as the proof's UDP wait reads it (`harness/src/network.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::network::udp(data);
});
