//! Writes the committed seeds of TASKS item 285's network targets, `net_echo`, `net_udp`,
//! `net_arp`, `dhcp_frame`, `dhcp_client`, `tftp_packet` and `tftp_download`, into
//! `<seeds>/<target>/seed-NN`. Run by hand, from the repository's root:
//!
//! ```text
//! cargo run --manifest-path tests/fuzz/Cargo.toml -p intuence-fuzz-harness --example seeds_network -- tests/fuzz/seeds
//! ```
//!
//! Every seed is built here from QEMU's user network as `xtask` sets it up: the 10.0.2.0/24
//! addresses, the MAC `xtask` gives the card, and a documentation MAC (RFC 7042 §2.1.1) for the
//! gateway; the data the seeds carry are fixed bytes. None is a capture. The harness's tests
//! `the_committed_seeds_are_current` (in `network.rs`, `dhcp.rs` and `tftp.rs`) check that what is
//! committed is what this writes.

use intuence_fuzz_harness::{dhcp, network, tftp};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let Some(root) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: seeds_network <seeds directory>");
        std::process::exit(2);
    };
    for (target, seeds) in [
        ("net_echo", network::echo_seeds()),
        ("net_udp", network::udp_seeds()),
        ("net_arp", network::arp_seeds()),
        ("dhcp_frame", dhcp::frame_seeds()),
        ("dhcp_client", dhcp::client_seeds()),
        ("tftp_packet", tftp::packet_seeds()),
        ("tftp_download", tftp::download_seeds()),
    ] {
        let dir = root.join(target);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        for (n, seed) in seeds.iter().enumerate() {
            std::fs::write(dir.join(format!("seed-{n:02}")), seed)?;
        }
        println!("{target}: {} seeds", seeds.len());
    }
    Ok(())
}
