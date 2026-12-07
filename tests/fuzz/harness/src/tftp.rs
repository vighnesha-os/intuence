//! The kernel's TFTP reader on what QEMU's user network sends the boot's proof (TASKS item 285):
//! `tftp::parse` on one packet (target `tftp_packet`), and `tftp::Download` fed whole frames in
//! the proof's own order (target `tftp_download`), through the kernel library's host build.
//!
//! `tftp_packet`'s input is the UDP payload exactly as the proof hands it over; a fresh download
//! takes it too. `tftp_download`'s is a mode byte, a little-endian `u64` that stands for the
//! generator's bits the proof picks its client port from (`tftp::client_port`), a little-endian
//! `u16` limit, and then [`Records`]: the frames the proof's wait receives. Mode bit 0 seals each
//! frame, as in [`crate::network`]; with bit 1 clear the download refuses a file past the proof's
//! own limit, and with it set, past the input's limit, so the refusal is reached without a file
//! that large. Each frame goes through `virtionet::await_udp`'s chain: Ethernet, IPv4 from the
//! gateway to the proof's address, UDP to the client port, and a payload of at most 516 bytes,
//! copied out; anything else is passed over. The first datagram fixes the server's port, and one
//! from any other port is passed over (RFC 1350 §4). The download takes each of the rest, and
//! the transfer ends at its final block or its failure. A deadline passing makes the proof send
//! its last packet again, which does not touch the download.
//!
//! Each run is judged by [`crate::network`]'s rules for the layers below TFTP, and by rules read
//! again here from RFC 1350 and the module's documentation, not imported:
//!
//! - **T1:** `parse` refuses a packet shorter than its two-byte opcode; a DATA packet (opcode 3)
//!   shorter than four bytes or carrying more than 512; and an ERROR packet (opcode 5) shorter
//!   than four bytes or whose message has no NUL. It gives a DATA packet's block number and the
//!   bytes after its header, an ERROR's code and its message up to the first NUL, and any other
//!   opcode as it is.
//! - **T2:** `Download::on_packet` follows the module's documentation. While receiving, it
//!   ignores what T1 refuses, fails on an ERROR with its code, takes the expected block (1 first,
//!   then each next) and acknowledges it, the last one when it is shorter than 512 bytes, after
//!   which the file is complete; a block that would take the file past the limit fails it
//!   instead. The block before the expected one, if there is one, is acknowledged again and
//!   taken no more. Anything else is ignored. A complete file acknowledges its final block again
//!   and ignores the rest. A failed one keeps its failure: it ignores a packet or repeats the
//!   failure.
//! - **T3:** `data` is exactly the blocks taken, in order; `blocks` is how many; `is_complete`
//!   and `failure` say what T2 says the download is; the data never passes the limit.
//!
//! The proof stops at the final block's acknowledgement or at a failure, and so does
//! `tftp_download`; `tftp_packet` gives its one packet to a fresh download. So no target
//! reaches T2's last two clauses, what a complete or a failed download does with a later
//! packet: the model holds them, and nothing here exercises them.

use crate::devices::Cursor;
use crate::network::{
    ETH, GATEWAY, IP, IPV4, MAC, OURS, Records, UDP, check_eth, check_ipv4, check_udp, record,
    udp_frame,
};
use framekernel::net::{EthFrame, Ipv4, Ipv4Packet, Udp};
use framekernel::tftp::{self, BLOCK, Download, Failure, Packet, Step};

/// The largest file the proof fetches (`virtionet::TFTP_LIMIT`).
pub const PROOF_LIMIT: usize = 64 * 1024;

/// What T1 has `parse` give for `buf`.
fn packet_expected(buf: &[u8]) -> Option<Packet<'_>> {
    let op = u16::from_be_bytes([*buf.first()?, *buf.get(1)?]);
    let header = |b: &[u8]| (b.len() >= 4).then(|| u16::from_be_bytes([b[2], b[3]]));
    match op {
        3 => {
            let block = header(buf)?;
            (buf.len() - 4 <= BLOCK).then(|| Packet::Data {
                block,
                data: &buf[4..],
            })
        }
        5 => {
            let code = header(buf)?;
            let end = buf[4..].iter().position(|&b| b == 0)?;
            Some(Packet::Error {
                code,
                message: &buf[4..4 + end],
            })
        }
        other => Some(Packet::Other(other)),
    }
}

/// T1 for `buf` and what `parse` gave for it.
fn check_packet<'a>(buf: &'a [u8], got: Option<Packet<'a>>) -> Option<Packet<'a>> {
    assert_eq!(
        got,
        packet_expected(buf),
        "T1: parse on a packet of {} bytes",
        buf.len()
    );
    got
}

/// A download as T2 and T3 follow it.
struct Model {
    limit: usize,
    data: Vec<u8>,
    taken: u16,
    state: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Receiving,
    Complete,
    Failed(Failure),
}

impl Model {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            data: Vec::new(),
            taken: 0,
            state: State::Receiving,
        }
    }

    /// T2 for `buf` and the step the download took on it, and T3 for the download after it.
    fn check(&mut self, buf: &[u8], step: Step, download: &Download) {
        let next = self.taken.wrapping_add(1);
        let want = match (self.state, packet_expected(buf)) {
            (State::Failed(f), _) => {
                assert!(
                    step == Step::Ignore || step == Step::Failed(f),
                    "T2: a download failed with {f:?} took {step:?}"
                );
                step
            }
            (_, None) => Step::Ignore,
            (State::Receiving, Some(Packet::Error { code, .. })) => {
                self.state = State::Failed(Failure::Server(code));
                Step::Failed(Failure::Server(code))
            }
            (State::Receiving, Some(Packet::Data { block, data })) if block == next => {
                if self.data.len() + data.len() > self.limit {
                    self.state = State::Failed(Failure::TooLarge);
                    Step::Failed(Failure::TooLarge)
                } else {
                    self.data.extend_from_slice(data);
                    self.taken = next;
                    let last = data.len() < BLOCK;
                    if last {
                        self.state = State::Complete;
                    }
                    Step::Ack { block, last }
                }
            }
            (State::Receiving, Some(Packet::Data { block, .. }))
                if block != 0 && block == self.taken =>
            {
                Step::Ack { block, last: false }
            }
            (State::Complete, Some(Packet::Data { block, .. })) if block == self.taken => {
                Step::Ack { block, last: true }
            }
            _ => Step::Ignore,
        };
        assert_eq!(
            step,
            want,
            "T2: on_packet on {} bytes in {:?}",
            buf.len(),
            self.state
        );
        let failure = match self.state {
            State::Failed(f) => Some(f),
            _ => None,
        };
        assert!(
            download.data() == self.data
                && download.blocks() == self.taken
                && download.is_complete() == (self.state == State::Complete)
                && download.failure() == failure
                && self.data.len() <= self.limit,
            "T3: the download holds {} bytes in {} blocks, complete {}, failure {:?}",
            download.data().len(),
            download.blocks(),
            download.is_complete(),
            download.failure()
        );
    }
}

/// Target `tftp_packet`: one payload through `parse`, and through a fresh download.
pub fn packet(data: &[u8]) {
    check_packet(data, tftp::parse(data));
    let mut download = Download::new(PROOF_LIMIT);
    let step = download.on_packet(data);
    Model::new(PROOF_LIMIT).check(data, step, &download);
}

/// What `virtionet::await_udp` takes from `frame` for the client port `port`: the server's port
/// and the payload's length, copied into `out`; the layers on the way are judged by N2, N3 and
/// N5.
fn datagram_for(frame: &[u8], port: u16, out: &mut [u8]) -> Option<(u16, usize)> {
    let eth = check_eth(frame, EthFrame::parse(frame))?;
    if eth.ethertype != IPV4 {
        return None;
    }
    let p = check_ipv4(eth.payload, Ipv4Packet::parse(eth.payload))?;
    if p.protocol != UDP || p.src != Ipv4(GATEWAY) || p.dst != Ipv4(OURS) {
        return None;
    }
    let parsed = Udp::parse(p.payload, Ipv4(GATEWAY), Ipv4(OURS));
    let u = check_udp(p.payload, GATEWAY, OURS, parsed)?;
    if u.dst_port != port {
        return None;
    }
    out.get_mut(..u.payload.len())?.copy_from_slice(u.payload);
    Some((u.src_port, u.payload.len()))
}

/// Target `tftp_download`: the proof's transfer, fed the frames its wait receives.
pub fn download(data: &[u8]) {
    let mut c = Cursor::new(data);
    let mode = c.u8();
    let port = tftp::client_port(c.u64());
    let small = c.u16();
    let limit = if mode & 2 == 0 {
        PROOF_LIMIT
    } else {
        usize::from(small)
    };
    let mut download = Download::new(limit);
    let mut model = Model::new(limit);
    let mut server_port = None;
    let mut packet = [0u8; 4 + BLOCK];
    for frame in Records::new(c.rest(), mode & 1 == 1).flatten() {
        let Some((from, len)) = datagram_for(&frame, port, &mut packet) else {
            continue;
        };
        if *server_port.get_or_insert(from) != from {
            continue;
        }
        let step = download.on_packet(&packet[..len]);
        model.check(&packet[..len], step, &download);
        if matches!(step, Step::Ack { last: true, .. } | Step::Failed(_)) {
            return;
        }
    }
}

/// A DATA packet.
pub fn data_packet(block: u16, data: &[u8]) -> Vec<u8> {
    [&[0, 3][..], &block.to_be_bytes(), data].concat()
}

/// An ERROR packet with its message and the NUL that ends it.
pub fn error_packet(code: u16, message: &[u8]) -> Vec<u8> {
    [&[0, 5][..], &code.to_be_bytes(), message, &[0]].concat()
}

/// The committed seeds of `tftp_packet`: a whole block, a short one, an empty one, a server's
/// "file not found", an option acknowledgement (RFC 2347) and an acknowledgement.
pub fn packet_seeds() -> Vec<Vec<u8>> {
    vec![
        data_packet(1, &crate::fixed_bytes(1, BLOCK)),
        data_packet(10, &crate::fixed_bytes(2, 100)),
        data_packet(11, &[]),
        error_packet(1, b"File not found"),
        [&[0, 6][..], b"blksize\x00512\x00"].concat(),
        vec![0, 4, 0, 1],
    ]
}

/// A frame from the gateway's TFTP server port `from` to the proof's client port.
fn from_server(from: u16, packet: &[u8]) -> Vec<u8> {
    udp_frame(
        MAC,
        (GATEWAY, from),
        (OURS, tftp::client_port(0)),
        packet,
        true,
    )
}

/// A `tftp_download` input: the mode, no generator bits (so the client port is the first
/// dynamic port), `limit`, and the records.
fn download_input(mode: u8, limit: u16, records: &[Vec<u8>]) -> Vec<u8> {
    let mut s = vec![mode];
    s.extend(0u64.to_le_bytes());
    s.extend(limit.to_le_bytes());
    for r in records {
        s.extend(r);
    }
    s
}

/// The committed seeds of `tftp_download`: a file of three whole blocks and the empty block that
/// ends it, as QEMU's server sends a file of a multiple of 512 bytes; a block repeated, then the
/// short last block; a server's "file not found"; a datagram to another client port, a deadline
/// passing, a block with a broken checksum and one from another server port, sealed; and a file
/// past a small limit.
pub fn download_seeds() -> Vec<Vec<u8>> {
    let block = |n: u16, len: usize| {
        record(&from_server(
            69,
            &data_packet(n, &crate::fixed_bytes(u64::from(n), len)),
        ))
    };
    let mut stray_port = udp_frame(
        MAC,
        (GATEWAY, 69),
        (OURS, 50_000),
        &data_packet(1, &[1; 8]),
        true,
    );
    stray_port[ETH + IP + 6] ^= 0x33;
    let mut broken = from_server(69, &data_packet(1, &crate::fixed_bytes(9, BLOCK)));
    broken[ETH + IP + 6] ^= 0x33;
    vec![
        download_input(
            0,
            0,
            &[
                block(1, BLOCK),
                block(2, BLOCK),
                block(3, BLOCK),
                block(4, 0),
            ],
        ),
        download_input(0, 0, &[block(1, BLOCK), block(1, BLOCK), block(2, 100)]),
        download_input(
            0,
            0,
            &[record(&from_server(
                69,
                &error_packet(1, b"File not found"),
            ))],
        ),
        download_input(
            1,
            0,
            &[
                record(&stray_port),
                record(&[]),
                record(&broken),
                record(&from_server(70, &data_packet(2, &[2; 8]))),
                block(2, 300),
            ],
        ),
        download_input(2, 600, &[block(1, BLOCK), block(2, BLOCK)]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_seeds_are_current() {
        crate::devices::check_seeds("tftp_packet", &packet_seeds());
        crate::devices::check_seeds("tftp_download", &download_seeds());
    }

    #[test]
    fn every_packet_seed_parses() {
        for seed in packet_seeds() {
            packet(&seed);
            assert!(tftp::parse(&seed).is_some());
        }
    }

    /// The download `seed` ends with.
    fn ended(seed: &[u8]) -> Download {
        download(seed);
        let mut c = Cursor::new(seed);
        let mode = c.u8();
        let port = tftp::client_port(c.u64());
        let limit = match c.u16() {
            l if mode & 2 == 2 => usize::from(l),
            _ => PROOF_LIMIT,
        };
        let mut d = Download::new(limit);
        let mut out = [0u8; 4 + BLOCK];
        let mut server = None;
        for frame in Records::new(c.rest(), mode & 1 == 1).flatten() {
            if let Some((from, len)) = datagram_for(&frame, port, &mut out)
                && *server.get_or_insert(from) == from
            {
                d.on_packet(&out[..len]);
            }
        }
        d
    }

    #[test]
    fn every_download_seed_ends_as_it_should() {
        let s = download_seeds();
        let whole = ended(&s[0]);
        assert!(whole.is_complete() && whole.data().len() == 3 * BLOCK && whole.blocks() == 4);
        let repeated = ended(&s[1]);
        assert!(repeated.is_complete() && repeated.data().len() == BLOCK + 100);
        assert_eq!(ended(&s[2]).failure(), Some(Failure::Server(1)));
        let sealed = ended(&s[3]);
        assert!(sealed.is_complete() && sealed.data().len() == BLOCK + 300);
        assert_eq!(ended(&s[4]).failure(), Some(Failure::TooLarge));
    }

    #[test]
    fn short_long_and_empty_inputs_are_whole_ones() {
        for f in [packet, download] {
            f(&[]);
            f(&[0]);
            f(&[3; 2000]);
        }
        for seed in packet_seeds() {
            for n in 0..seed.len() {
                packet(&seed[..n]);
            }
        }
        for seed in download_seeds() {
            for n in (0..seed.len()).step_by(11) {
                download(&seed[..n]);
            }
        }
    }

    #[test]
    #[should_panic(expected = "T1")]
    fn an_error_without_its_nul_taken_fails_t1() {
        check_packet(
            &[0, 5, 0, 1, b'x'],
            Some(Packet::Error {
                code: 1,
                message: b"x",
            }),
        );
    }

    #[test]
    #[should_panic(expected = "T2")]
    fn a_block_out_of_order_taken_fails_t2() {
        let d = Download::new(PROOF_LIMIT);
        let p = data_packet(2, &[0; 10]);
        Model::new(PROOF_LIMIT).check(
            &p,
            Step::Ack {
                block: 2,
                last: true,
            },
            &d,
        );
    }

    #[test]
    #[should_panic(expected = "T3")]
    fn data_the_model_did_not_take_fails_t3() {
        let mut d = Download::new(PROOF_LIMIT);
        let p = data_packet(1, &[7; 10]);
        let step = d.on_packet(&p);
        Model::new(PROOF_LIMIT).check(&data_packet(1, &[8; 10]), step, &d);
    }
}
