//! Fuzz target `net_arp` (TASKS item 285, the ring-0 network parsers): an Ethernet frame as the proof's ARP wait reads it, and its ARP packet (`harness/src/network.rs`).
#![no_main]

libfuzzer_sys::fuzz_target!(init: intuence_fuzz_harness::require_overflow_checks(), |data: &[u8]| {
    intuence_fuzz_harness::network::arp(data);
});
