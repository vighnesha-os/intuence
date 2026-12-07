//! The kernel's network parsers on the frames QEMU's user network sends the boot's proof (TASKS
//! item 285; the Chief Security Architect's finding G1): Ethernet II, IPv4, ICMP echo, UDP and
//! ARP (`framekernel::net`), through the kernel library's host build, called as `virtionet`'s
//! receive thread calls them. Targets `net_echo`, `net_udp` and `net_arp`; [`crate::dhcp`] and
//! [`crate::tftp`] hold the DHCP and TFTP targets, which use what this module shares.
//!
//! An input's first byte is its mode. With bit 0 clear, the rest is the frame exactly as the
//! receive ring hands it over. With bit 0 set, the harness first writes the right checksums into
//! the frame ([`seal`]): the IPv4 header's, then the ICMP message's or the UDP datagram's, each
//! where the lengths the frame carries leave room for it. A mutation past a checksum then still
//! reaches the code behind it, and the kernel checks every checksum as it always does; nothing
//! in the kernel is built differently for fuzzing. A UDP checksum of zero is left zero, "not
//! computed" (RFC 768), so both of `Udp::parse`'s paths stay reachable in this mode too.
//!
//! A frame is at most [`FRAME_MAX`] bytes, what a receive buffer holds after the virtio-net
//! header; anything longer is cut there, since the ring never delivers more.
//!
//! Each run is judged by rules read again here from the RFCs and the parsers' documentation, not
//! imported (the one's-complement sum is this module's own, [`ones_sum`]):
//!
//! - **N1:** nothing panics.
//! - **N2:** `EthFrame::parse` accepts exactly a frame of 14 bytes or more, and gives its
//!   destination, source, EtherType and the bytes after the header (Ethernet II).
//! - **N3:** `Ipv4Packet::parse` accepts exactly a header of version 4 and five words whose sum
//!   is all ones, with neither More Fragments nor a fragment offset, and a total length from 20
//!   to the bytes there; it gives the protocol, the addresses, the TTL and the bytes from 20 to
//!   the total length (RFC 791 §3.1; RFC 1071).
//! - **N4:** `IcmpEcho::parse` accepts exactly a message of 8 bytes or more, of type 0 or 8 and
//!   code 0, whose sum is all ones, and gives its type, identifier, sequence and the bytes after
//!   its header (RFC 792).
//! - **N5:** `Udp::parse` accepts exactly a datagram whose length field is from 8 to the bytes
//!   there and whose checksum is zero or sums to all ones over the pseudo-header and the bytes
//!   the length gives; it gives the ports and the bytes from 8 to that length (RFC 768).
//! - **N6:** `Arp::parse` accepts exactly 28 bytes or more of hardware type 1, protocol type
//!   0x0800 and address lengths 6 and 4, and gives the operation and the four addresses (RFC
//!   826). `Arp::answer_in`, asked with the proof's own request, gives a MAC exactly when the
//!   frame is that request's reply: an ARP frame sent to the requester's MAC, operation 2, from
//!   the address asked for, to the requester's MAC and address, whose sender MAC is the frame's
//!   source and a unicast address other than zero; and then it gives that MAC.

use framekernel::net::{Arp, EthFrame, IcmpEcho, Ipv4, Ipv4Packet, Mac, Udp};

/// The largest frame the receive ring hands over: `virtionet`'s receive buffer (`RX_BUF`, 2048
/// bytes) less the virtio-net header in front of each frame.
pub const FRAME_MAX: usize = 2048 - framekernel::virtio::NET_HDR_LEN;
/// The Ethernet II header's length.
pub const ETH: usize = 14;
/// The IPv4 header's length without options.
pub const IP: usize = 20;
/// The EtherTypes and IPv4 protocol numbers the proof reads.
pub const IPV4: u16 = 0x0800;
pub const ARP: u16 = 0x0806;
pub const ICMP: u8 = 1;
pub const UDP: u8 = 17;

/// The proof's MAC: the one `xtask` gives the virtio-net card (`emulator.rs`).
pub const MAC: [u8; 6] = [0x52, 0x54, 0x00, 0xaa, 0xbb, 0xcc];
/// QEMU's user-network gateway, which the proof resolves, pings and fetches from
/// (`virtionet::GATEWAY`).
pub const GATEWAY: [u8; 4] = [10, 0, 2, 2];
/// The address QEMU's user network gives its first guest: the proof's ARP request names it as
/// its sender (`virtionet::ARP_REQUEST_SENDER`), and the lease is for it.
pub const OURS: [u8; 4] = [10, 0, 2, 15];
/// A MAC for the gateway in the seeds: one of the unicast addresses RFC 7042 §2.1.1 sets aside
/// for documentation.
pub const GATEWAY_MAC: [u8; 6] = [0x00, 0x00, 0x5e, 0x00, 0x53, 0x01];

/// The proof's ARP request for the gateway (`virtionet::arp_request`, sent by `net_thread`).
pub fn proof_request() -> Arp {
    Arp {
        operation: 1,
        sender_mac: Mac(MAC),
        sender_ip: Ipv4(OURS),
        target_mac: Mac([0; 6]),
        target_ip: Ipv4(GATEWAY),
    }
}

/// The 16-bit one's-complement sum of `bytes` as big-endian words, an odd last byte padded with
/// a zero (RFC 1071 §1). A block that carries its right checksum sums to `0xFFFF`.
pub fn ones_sum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    for pair in bytes.chunks(2) {
        let word = (u32::from(pair[0]) << 8) | u32::from(pair.get(1).copied().unwrap_or(0));
        sum += word;
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    (sum & 0xFFFF) as u16
}

/// The UDP pseudo-header (RFC 768) followed by `datagram`, for the sum.
fn with_pseudo(src: [u8; 4], dst: [u8; 4], datagram: &[u8]) -> Vec<u8> {
    let mut all = Vec::with_capacity(12 + datagram.len());
    all.extend(src);
    all.extend(dst);
    all.extend([0, UDP]);
    all.extend(
        u16::try_from(datagram.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    all.extend(datagram);
    all
}

pub fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn mac_at(b: &[u8], at: usize) -> Mac {
    Mac(b[at..at + 6].try_into().unwrap())
}

fn ip_at(b: &[u8], at: usize) -> Ipv4 {
    Ipv4(b[at..at + 4].try_into().unwrap())
}

/// Writes the right checksums into an IPv4 frame: the header's, then, within the total length
/// the header gives, the ICMP message's or (unless it is zero) the UDP datagram's, where the
/// datagram's own length field fits. Any other frame is left as it is.
pub fn seal(frame: &mut [u8]) {
    if frame.len() < ETH + IP || be16(frame, 12) != IPV4 {
        return;
    }
    let ip = &mut frame[ETH..];
    ip[10..12].fill(0);
    let sum = !ones_sum(&ip[..IP]);
    ip[10..12].copy_from_slice(&sum.to_be_bytes());
    let (protocol, total) = (ip[9], usize::from(be16(ip, 2)));
    let src: [u8; 4] = ip[12..16].try_into().unwrap();
    let dst: [u8; 4] = ip[16..20].try_into().unwrap();
    let Some(body) = ip.get_mut(IP..total) else {
        return;
    };
    if body.len() < 8 {
        return;
    }
    if protocol == ICMP {
        body[2..4].fill(0);
        let sum = !ones_sum(body);
        body[2..4].copy_from_slice(&sum.to_be_bytes());
    } else if protocol == UDP && be16(body, 6) != 0 {
        let length = usize::from(be16(body, 4));
        if let Some(datagram) = body.get_mut(..length).filter(|d| d.len() >= 8) {
            datagram[6..8].fill(0);
            let sum = match !ones_sum(&with_pseudo(src, dst, datagram)) {
                0 => 0xFFFF,
                s => s,
            };
            datagram[6..8].copy_from_slice(&sum.to_be_bytes());
        }
    }
}

/// The frame an input gives: its bytes after the mode byte, cut at [`FRAME_MAX`], sealed if the
/// mode says so.
pub fn frame_of(data: &[u8]) -> Vec<u8> {
    let (mode, rest) = data.split_first().map_or((0, &[][..]), |(m, r)| (*m, r));
    let mut frame = rest[..rest.len().min(FRAME_MAX)].to_vec();
    if mode & 1 == 1 {
        seal(&mut frame);
    }
    frame
}

/// The frames of a sequence target's input, in order, as its waits receive them. Each record
/// is a little-endian `u16` length and that many bytes (or what is left); a length of zero is a
/// wait whose deadline passes with no frame. Each frame is cut at [`FRAME_MAX`] and sealed if
/// the input's mode says so, as [`frame_of`] does.
pub struct Records<'a> {
    rest: &'a [u8],
    sealed: bool,
}

impl<'a> Records<'a> {
    pub fn new(rest: &'a [u8], sealed: bool) -> Self {
        Self { rest, sealed }
    }
}

impl Iterator for Records<'_> {
    /// `None` within: a deadline passed.
    type Item = Option<Vec<u8>>;

    fn next(&mut self) -> Option<Self::Item> {
        let (&low, after) = self.rest.split_first()?;
        let high = after.first().copied().unwrap_or(0);
        let body = after.get(1..).unwrap_or(&[]);
        let len = usize::from(u16::from_le_bytes([low, high]));
        let (frame, rest) = body.split_at(len.min(body.len()));
        self.rest = rest;
        if len == 0 {
            return Some(None);
        }
        let mut frame = frame[..frame.len().min(FRAME_MAX)].to_vec();
        if self.sealed {
            seal(&mut frame);
        }
        Some(Some(frame))
    }
}

/// One record of a sequence target's input: `frame`, or a deadline passing if it is empty.
pub fn record(frame: &[u8]) -> Vec<u8> {
    let mut r = u16::try_from(frame.len()).unwrap().to_le_bytes().to_vec();
    r.extend(frame);
    r
}

/// N2 for `frame` and what `EthFrame::parse` gave for it.
pub fn check_eth<'a>(frame: &[u8], got: Option<EthFrame<'a>>) -> Option<EthFrame<'a>> {
    assert_eq!(
        got.is_some(),
        frame.len() >= ETH,
        "N2: EthFrame::parse on {} bytes",
        frame.len()
    );
    if let Some(e) = &got {
        assert!(
            e.dst == mac_at(frame, 0)
                && e.src == mac_at(frame, 6)
                && e.ethertype == be16(frame, 12)
                && e.payload == &frame[ETH..],
            "N2: EthFrame::parse gave fields the frame does not hold"
        );
    }
    got
}

/// Whether N3 has `Ipv4Packet::parse` accept `buf`.
pub fn ipv4_accepts(buf: &[u8]) -> bool {
    let Some(h) = buf.get(..IP) else {
        return false;
    };
    let total = usize::from(be16(h, 2));
    h[0] == 0x45
        && ones_sum(h) == 0xFFFF
        && be16(h, 6) & 0x3FFF == 0
        && (IP..=buf.len()).contains(&total)
}

/// N3 for `buf` and what `Ipv4Packet::parse` gave for it.
pub fn check_ipv4<'a>(buf: &[u8], got: Option<Ipv4Packet<'a>>) -> Option<Ipv4Packet<'a>> {
    assert_eq!(
        got.is_some(),
        ipv4_accepts(buf),
        "N3: Ipv4Packet::parse on a header {:02x?}",
        &buf[..buf.len().min(IP)]
    );
    if let Some(p) = &got {
        let total = usize::from(be16(buf, 2));
        assert!(
            p.protocol == buf[9]
                && p.ttl == buf[8]
                && p.src == ip_at(buf, 12)
                && p.dst == ip_at(buf, 16)
                && p.payload == &buf[IP..total],
            "N3: Ipv4Packet::parse gave fields the header does not hold"
        );
    }
    got
}

/// N4 for `buf` and what `IcmpEcho::parse` gave for it.
pub fn check_icmp<'a>(buf: &[u8], got: Option<IcmpEcho<'a>>) -> Option<IcmpEcho<'a>> {
    let accepts =
        buf.len() >= 8 && (buf[0] == 0 || buf[0] == 8) && buf[1] == 0 && ones_sum(buf) == 0xFFFF;
    assert_eq!(
        got.is_some(),
        accepts,
        "N4: IcmpEcho::parse on {} bytes",
        buf.len()
    );
    if let Some(e) = &got {
        assert!(
            e.kind == buf[0]
                && e.identifier == be16(buf, 4)
                && e.sequence == be16(buf, 6)
                && e.data == &buf[8..],
            "N4: IcmpEcho::parse gave fields the message does not hold"
        );
    }
    got
}

/// Whether N5 has `Udp::parse` accept `buf` from `src` to `dst`.
pub fn udp_accepts(buf: &[u8], src: [u8; 4], dst: [u8; 4]) -> bool {
    if buf.len() < 8 {
        return false;
    }
    let length = usize::from(be16(buf, 4));
    (8..=buf.len()).contains(&length)
        && (be16(buf, 6) == 0 || ones_sum(&with_pseudo(src, dst, &buf[..length])) == 0xFFFF)
}

/// N5 for `buf` from `src` to `dst` and what `Udp::parse` gave for it.
pub fn check_udp<'a>(
    buf: &[u8],
    src: [u8; 4],
    dst: [u8; 4],
    got: Option<Udp<'a>>,
) -> Option<Udp<'a>> {
    assert_eq!(
        got.is_some(),
        udp_accepts(buf, src, dst),
        "N5: Udp::parse on {} bytes",
        buf.len()
    );
    if let Some(u) = &got {
        let length = usize::from(be16(buf, 4));
        assert!(
            u.src_port == be16(buf, 0)
                && u.dst_port == be16(buf, 2)
                && u.payload == &buf[8..length],
            "N5: Udp::parse gave fields the datagram does not hold"
        );
    }
    got
}

/// N6 for `buf` and what `Arp::parse` gave for it.
pub fn check_arp(buf: &[u8], got: Option<Arp>) {
    let accepts =
        buf.len() >= 28 && be16(buf, 0) == 1 && be16(buf, 2) == IPV4 && buf[4] == 6 && buf[5] == 4;
    assert_eq!(
        got.is_some(),
        accepts,
        "N6: Arp::parse on {} bytes",
        buf.len()
    );
    if let Some(a) = got {
        assert!(
            a.operation == be16(buf, 6)
                && a.sender_mac == mac_at(buf, 8)
                && a.sender_ip == ip_at(buf, 14)
                && a.target_mac == mac_at(buf, 18)
                && a.target_ip == ip_at(buf, 24),
            "N6: Arp::parse gave fields the packet does not hold"
        );
    }
}

/// The MAC N6 has `Arp::answer_in` give for `frame`, asked with [`proof_request`].
pub fn proof_answer(frame: &[u8]) -> Option<Mac> {
    let a = frame.get(ETH..ETH + 28)?;
    let sender = mac_at(a, 8);
    let unicast = sender.0 != [0; 6] && sender.0[0] & 1 == 0;
    let answers = frame[..6] == MAC
        && be16(frame, 12) == ARP
        && be16(a, 0) == 1
        && be16(a, 2) == IPV4
        && a[4] == 6
        && a[5] == 4
        && be16(a, 6) == 2
        && a[14..18] == GATEWAY
        && a[18..24] == MAC
        && a[24..28] == OURS
        && a[8..14] == frame[6..12]
        && unicast;
    answers.then_some(sender)
}

/// N6 for `frame` and what the proof's request's `answer_in` gave for it.
pub fn check_answer(frame: &[u8], got: Option<Mac>) -> Option<Mac> {
    assert_eq!(
        got,
        proof_answer(frame),
        "N6: Arp::answer_in on a frame of {} bytes",
        frame.len()
    );
    got
}

/// Target `net_echo`: the chain `virtionet::await_echo_reply` runs on each frame, Ethernet, then
/// IPv4, then ICMP echo, here on every frame whatever its addresses.
pub fn echo(data: &[u8]) {
    let frame = frame_of(data);
    let Some(eth) = check_eth(&frame, EthFrame::parse(&frame)) else {
        return;
    };
    if eth.ethertype != IPV4 {
        return;
    }
    let Some(packet) = check_ipv4(eth.payload, Ipv4Packet::parse(eth.payload)) else {
        return;
    };
    if packet.protocol == ICMP {
        check_icmp(packet.payload, IcmpEcho::parse(packet.payload));
    }
}

/// Target `net_udp`: the chain `virtionet::await_udp` runs on each frame, Ethernet, then IPv4,
/// then UDP with its checksum over the packet's own addresses, here whatever they are.
pub fn udp(data: &[u8]) {
    let frame = frame_of(data);
    let Some(eth) = check_eth(&frame, EthFrame::parse(&frame)) else {
        return;
    };
    if eth.ethertype != IPV4 {
        return;
    }
    let Some(packet) = check_ipv4(eth.payload, Ipv4Packet::parse(eth.payload)) else {
        return;
    };
    if packet.protocol == UDP {
        let (src, dst) = (packet.src, packet.dst);
        check_udp(
            packet.payload,
            src.0,
            dst.0,
            Udp::parse(packet.payload, src, dst),
        );
    }
}

/// Target `net_arp`: what `virtionet::await_arp_reply` asks of each frame, the proof's request's
/// `answer_in`, and `Arp::parse` on any ARP frame's payload.
pub fn arp(data: &[u8]) {
    let frame = frame_of(data);
    check_answer(&frame, proof_request().answer_in(&frame));
    if let Some(eth) = check_eth(&frame, EthFrame::parse(&frame))
        && eth.ethertype == ARP
    {
        check_arp(eth.payload, Arp::parse(eth.payload));
    }
}

/// An Ethernet II frame from `src` to `dst`, padded to the 60 bytes a frame has at least on the
/// wire (IEEE 802.3 §3.2.8, less the frame check sequence the card strips).
pub fn eth_frame(dst: [u8; 6], src: [u8; 6], ethertype: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(ETH + payload.len());
    f.extend(dst);
    f.extend(src);
    f.extend(ethertype.to_be_bytes());
    f.extend(payload);
    if f.len() < 60 {
        f.resize(60, 0);
    }
    f
}

/// An IPv4 packet with a right header checksum, TTL 64 and `flags` in header bytes 6–7.
pub fn ipv4_packet(
    src: [u8; 4],
    dst: [u8; 4],
    protocol: u8,
    flags: u16,
    payload: &[u8],
) -> Vec<u8> {
    let total = u16::try_from(IP + payload.len()).unwrap();
    let mut p = vec![0x45, 0];
    p.extend(total.to_be_bytes());
    p.extend([0x00, 0x01]);
    p.extend(flags.to_be_bytes());
    p.extend([64, protocol, 0, 0]);
    p.extend(src);
    p.extend(dst);
    let sum = !ones_sum(&p);
    p[10..12].copy_from_slice(&sum.to_be_bytes());
    p.extend(payload);
    p
}

/// An ICMP echo message of `kind` with a right checksum.
pub fn icmp_echo(kind: u8, identifier: u16, sequence: u16, data: &[u8]) -> Vec<u8> {
    let mut m = vec![kind, 0, 0, 0];
    m.extend(identifier.to_be_bytes());
    m.extend(sequence.to_be_bytes());
    m.extend(data);
    let sum = !ones_sum(&m);
    m[2..4].copy_from_slice(&sum.to_be_bytes());
    m
}

/// A UDP datagram from `src`:`sport` to `dst`:`dport` with a right checksum, or with none (zero)
/// if `checksum` is false.
pub fn udp_datagram(
    (src, sport): ([u8; 4], u16),
    (dst, dport): ([u8; 4], u16),
    payload: &[u8],
    checksum: bool,
) -> Vec<u8> {
    let length = u16::try_from(8 + payload.len()).unwrap();
    let mut d = Vec::new();
    d.extend(sport.to_be_bytes());
    d.extend(dport.to_be_bytes());
    d.extend(length.to_be_bytes());
    d.extend([0, 0]);
    d.extend(payload);
    if checksum {
        let sum = match !ones_sum(&with_pseudo(src, dst, &d)) {
            0 => 0xFFFF,
            s => s,
        };
        d[6..8].copy_from_slice(&sum.to_be_bytes());
    }
    d
}

/// A whole UDP frame from the gateway's MAC to `dst_mac`, as QEMU's user network sends one.
pub fn udp_frame(
    dst_mac: [u8; 6],
    from: ([u8; 4], u16),
    to: ([u8; 4], u16),
    payload: &[u8],
    checksum: bool,
) -> Vec<u8> {
    let datagram = udp_datagram(from, to, payload, checksum);
    let packet = ipv4_packet(from.0, to.0, UDP, 0, &datagram);
    eth_frame(dst_mac, GATEWAY_MAC, IPV4, &packet)
}

/// An ARP packet for IPv4 over Ethernet.
pub fn arp_packet(
    operation: u16,
    sender: ([u8; 6], [u8; 4]),
    target: ([u8; 6], [u8; 4]),
) -> Vec<u8> {
    let mut a = vec![0, 1, 0x08, 0x00, 6, 4];
    a.extend(operation.to_be_bytes());
    a.extend(sender.0);
    a.extend(sender.1);
    a.extend(target.0);
    a.extend(target.1);
    a
}

/// The gateway's ARP reply to the proof's request, as a whole frame.
pub fn proof_arp_reply() -> Vec<u8> {
    let reply = arp_packet(2, (GATEWAY_MAC, GATEWAY), (MAC, OURS));
    eth_frame(MAC, GATEWAY_MAC, ARP, &reply)
}

fn with_mode(mode: u8, frame: &[u8]) -> Vec<u8> {
    let mut s = vec![mode];
    s.extend(frame);
    s
}

/// The data the seeds' echo messages carry: fixed bytes, not the proof's own.
fn echo_data(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(7)).collect()
}

/// The committed seeds of `net_echo`: the gateway's echo replies to the proof's pings, a request,
/// one without data in a padded frame, and one sealed by the harness.
pub fn echo_seeds() -> Vec<Vec<u8>> {
    let reply = |sequence, flags, data: &[u8]| {
        let message = icmp_echo(0, 0x4F52, sequence, data);
        eth_frame(
            MAC,
            GATEWAY_MAC,
            IPV4,
            &ipv4_packet(GATEWAY, OURS, ICMP, flags, &message),
        )
    };
    let request = icmp_echo(8, 0x4F52, 1, &echo_data(32));
    let request = eth_frame(
        GATEWAY_MAC,
        MAC,
        IPV4,
        &ipv4_packet(OURS, GATEWAY, ICMP, 0x4000, &request),
    );
    let mut broken = reply(3, 0, &echo_data(32));
    broken[ETH + IP + 2] ^= 0xFF;
    vec![
        with_mode(0, &reply(1, 0, &echo_data(32))),
        with_mode(0, &reply(2, 0x4000, &echo_data(32))),
        with_mode(0, &request),
        with_mode(0, &reply(4, 0, &[])),
        with_mode(1, &broken),
    ]
}

/// The committed seeds of `net_udp`: datagrams like the DHCP server's broadcast and the TFTP
/// server's data, one without a checksum, and one of odd length sealed by the harness.
pub fn udp_seeds() -> Vec<Vec<u8>> {
    let broadcast = [255; 4];
    vec![
        with_mode(
            0,
            &udp_frame(
                [0xFF; 6],
                (GATEWAY, 67),
                (broadcast, 68),
                &echo_data(48),
                true,
            ),
        ),
        with_mode(
            0,
            &udp_frame(MAC, (GATEWAY, 69), (OURS, 49152), &echo_data(516), true),
        ),
        with_mode(
            0,
            &udp_frame(MAC, (GATEWAY, 69), (OURS, 49153), &echo_data(20), false),
        ),
        with_mode(
            1,
            &udp_frame(MAC, (GATEWAY, 69), (OURS, 49154), &echo_data(33), true),
        ),
    ]
}

/// The committed seeds of `net_arp`: the gateway's reply to the proof's request, its own request
/// for the proof's address, and its gratuitous announcement.
pub fn arp_seeds() -> Vec<Vec<u8>> {
    let request = arp_packet(1, (GATEWAY_MAC, GATEWAY), ([0; 6], OURS));
    let announce = arp_packet(1, (GATEWAY_MAC, GATEWAY), ([0; 6], GATEWAY));
    vec![
        with_mode(0, &proof_arp_reply()),
        with_mode(0, &eth_frame([0xFF; 6], GATEWAY_MAC, ARP, &request)),
        with_mode(0, &eth_frame([0xFF; 6], GATEWAY_MAC, ARP, &announce)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sum_is_rfc_1071_s() {
        // RFC 1071 §3's example: these eight bytes sum to 0xDDF2.
        assert_eq!(
            ones_sum(&[0x00, 0x01, 0xF2, 0x03, 0xF4, 0xF5, 0xF6, 0xF7]),
            0xDDF2
        );
        // An odd last byte is padded with a zero; a carry wraps around.
        assert_eq!(ones_sum(&[0x01]), 0x0100);
        assert_eq!(ones_sum(&[0xFF, 0xFF, 0x00, 0x02]), 0x0002);
        assert_eq!(
            framekernel::net::checksum(&[0x00, 0x01, 0xF2, 0x03]),
            !ones_sum(&[0x00, 0x01, 0xF2, 0x03])
        );
    }

    #[test]
    fn the_committed_seeds_are_current() {
        crate::devices::check_seeds("net_echo", &echo_seeds());
        crate::devices::check_seeds("net_udp", &udp_seeds());
        crate::devices::check_seeds("net_arp", &arp_seeds());
    }

    #[test]
    fn every_seed_runs_clean_and_reaches_its_last_parser() {
        for seed in echo_seeds() {
            echo(&seed);
            let frame = frame_of(&seed);
            let packet = Ipv4Packet::parse(&frame[ETH..]).unwrap();
            assert!(IcmpEcho::parse(packet.payload).is_some());
        }
        for seed in udp_seeds() {
            udp(&seed);
            let frame = frame_of(&seed);
            let packet = Ipv4Packet::parse(&frame[ETH..]).unwrap();
            assert!(Udp::parse(packet.payload, packet.src, packet.dst).is_some());
        }
        let seeds = arp_seeds();
        for seed in &seeds {
            arp(seed);
            assert!(Arp::parse(&frame_of(seed)[ETH..]).is_some());
        }
        assert_eq!(
            proof_request().answer_in(&frame_of(&seeds[0])),
            Some(Mac(GATEWAY_MAC))
        );
        assert_eq!(proof_request().answer_in(&frame_of(&seeds[1])), None);
    }

    #[test]
    fn a_broken_checksum_is_refused_raw_and_sealed_right() {
        let seed = &echo_seeds()[4];
        let raw = frame_of(&[&[0u8][..], &seed[1..]].concat());
        let packet = Ipv4Packet::parse(&raw[ETH..]).unwrap();
        assert!(IcmpEcho::parse(packet.payload).is_none());
        let sealed = frame_of(seed);
        let packet = Ipv4Packet::parse(&sealed[ETH..]).unwrap();
        assert!(IcmpEcho::parse(packet.payload).is_some());
        // Sealing leaves a UDP checksum of zero as it is, and repairs any other.
        let mut none = udp_seeds()[2].clone();
        none[0] = 1;
        let frame = frame_of(&none);
        assert_eq!(be16(&frame, ETH + IP + 6), 0);
        let mut wrong = udp_seeds()[1].clone();
        wrong[0] = 1;
        wrong[1 + ETH + IP + 8] ^= 0x55;
        let frame = frame_of(&wrong);
        let packet = Ipv4Packet::parse(&frame[ETH..]).unwrap();
        assert!(Udp::parse(packet.payload, packet.src, packet.dst).is_some());
    }

    #[test]
    fn short_long_and_empty_inputs_are_whole_ones() {
        for f in [echo, udp, arp] {
            f(&[]);
            f(&[1]);
            f(&[1; 5000]);
            for seed in echo_seeds().iter().chain(&udp_seeds()).chain(&arp_seeds()) {
                for n in 0..seed.len() {
                    f(&seed[..n]);
                }
            }
        }
    }

    #[test]
    #[should_panic(expected = "N2")]
    fn a_frame_given_a_wrong_ethertype_fails_n2() {
        let frame = frame_of(&echo_seeds()[0]);
        let mut got = EthFrame::parse(&frame).unwrap();
        got.ethertype ^= 1;
        check_eth(&frame, Some(got));
    }

    #[test]
    #[should_panic(expected = "N3")]
    fn a_header_taken_with_a_wrong_sum_fails_n3() {
        let frame = frame_of(&echo_seeds()[0]);
        let mut header = frame[ETH..].to_vec();
        let right = Ipv4Packet::parse(&frame[ETH..]);
        header[10] ^= 1;
        check_ipv4(&header, right);
    }

    #[test]
    #[should_panic(expected = "N4")]
    fn an_echo_given_a_wrong_identifier_fails_n4() {
        let frame = frame_of(&echo_seeds()[0]);
        let packet = Ipv4Packet::parse(&frame[ETH..]).unwrap();
        let mut got = IcmpEcho::parse(packet.payload).unwrap();
        got.identifier ^= 1;
        check_icmp(packet.payload, Some(got));
    }

    #[test]
    #[should_panic(expected = "N5")]
    fn a_datagram_given_a_wrong_payload_fails_n5() {
        let frame = frame_of(&udp_seeds()[1]);
        let packet = Ipv4Packet::parse(&frame[ETH..]).unwrap();
        let mut got = Udp::parse(packet.payload, packet.src, packet.dst);
        if let Some(u) = &mut got {
            u.payload = &u.payload[1..];
        }
        check_udp(packet.payload, packet.src.0, packet.dst.0, got);
    }

    #[test]
    #[should_panic(expected = "N6")]
    fn an_answer_from_a_group_mac_fails_n6() {
        let mut frame = frame_of(&arp_seeds()[0]);
        frame[6] |= 1;
        frame[ETH + 8] |= 1;
        check_answer(&frame, Some(Mac(GATEWAY_MAC)));
    }
}
