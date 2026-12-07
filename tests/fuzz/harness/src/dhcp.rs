//! The kernel's DHCP client on the frames QEMU's user network sends the boot's proof (TASKS item
//! 285): `dhcp::message_in_frame` and `dhcp::parse` on one frame (target `dhcp_frame`), and
//! `dhcp::Client` fed whole frames in the proof's own order (target `dhcp_client`), through the
//! kernel library's host build.
//!
//! `dhcp_frame`'s input is a mode byte and a frame, as [`crate::network`]'s targets take them.
//! `dhcp_client`'s is a mode byte, four transaction IDs as little-endian `u32`s (the one the
//! acquisition starts with, then one for each restart, which the proof draws from the kernel's
//! generator), and then [`Records`]: the frames the proof's waits receive, in order. The proof
//! (`virtionet::net_thread` and `dhcp_lease`) first waits for the gateway's ARP reply, frame by
//! frame through the proof's request's `answer_in`, until one answers or a deadline passes;
//! then it starts the client and hands it each frame `message_in_frame` takes, acting on what
//! the client answers: a REQUEST is sent, a bound lease ends the exchange, and a NAK starts it
//! over with a new transaction ID until `restart` refuses. A deadline passing makes the proof
//! send its last message again, which does not touch the client.
//!
//! Each run is judged by [`crate::network`]'s rules for the layers below DHCP, and by rules read
//! again here from RFC 2131, RFC 2132, RFC 1122 §3.2.1.3 (D3's addresses) and the module's
//! documentation, not imported:
//!
//! - **D1:** `message_in_frame` gives a message exactly when the frame is an IPv4 frame to the
//!   proof's MAC or to the broadcast MAC whose header N3 accepts, carrying UDP that N5 accepts
//!   over the packet's addresses, from port 67 to port 68, and sent to the limited broadcast
//!   address or to the address the message offers (bytes 16 to 20 of it, when it has them); and
//!   then exactly the datagram's payload.
//! - **D2:** `parse` accepts exactly a message whose first byte is 2 (BOOTREPLY), with the
//!   magic cookie at byte 236, whose options, walked from byte 240 (a pad has no length, the end
//!   option stops the walk), are each whole within the message. What it accepts gives the
//!   transaction ID from bytes 4 to 8, and the address from bytes 16 to 20 as both
//!   `your_address` and the lease's address. Each option field it gives comes from an option
//!   that carries it: the message type from an option 53 of length 1, the subnet mask, lease
//!   time and server from an option 1, 51 or 54 of length 4, the router from the first address
//!   of an option 3 of 4 bytes or more; when exactly one such option carries a field, the field
//!   is its value, and when none does, the field is empty. The DNS servers are every whole four
//!   bytes of every option 6, in order.
//! - **D3:** `on_receive` follows RFC 2131 §4.4's states as its documentation gives them. It
//!   answers only a message `parse` accepts that echoes the proof's MAC at byte 28. While
//!   selecting, an OFFER of the transaction that names its server, for an address a host can
//!   use and from a server that can be one, gets a REQUEST for that address from that server.
//!   While requesting, the ACK of the transaction for the requested address from that server,
//!   for an address a host can use, binds its lease; a NAK of the transaction from that server
//!   or naming none starts over. Anything else is ignored. An address a host can use is not in
//!   0.0.0.0/8 or 127.0.0.0/8 or at 224.0.0.0 and up, and, under a mask wider than a /31, is
//!   neither its subnet's network nor its broadcast address (RFC 1122 §3.2.1.3).
//! - **D4:** `start` and `restart` give a DISCOVER of the new transaction from the proof's MAC,
//!   and the REQUEST that D3 has the client send is a REQUEST of the transaction from the proof's
//!   MAC naming the address and server it requests. `restart` succeeds only after a NAK, at
//!   most `MAX_RESTARTS` times in one acquisition.
//! - **D5:** `lease` gives a lease exactly once the client has bound one, the lease it bound.

use crate::devices::Cursor;
use crate::network::{
    ETH, GATEWAY, IP, IPV4, MAC, OURS, Records, UDP, be16, check_answer, check_eth, check_ipv4,
    check_udp, frame_of, ipv4_accepts, proof_arp_reply, proof_request, record, udp_accepts,
    udp_frame,
};
use framekernel::dhcp::{self, Action, Client, Lease, MAX_RESTARTS, MessageType, Reply};
use framekernel::net::{EthFrame, Ipv4Packet, Udp};

/// The DHCP magic cookie (RFC 2131 §3).
const MAGIC: [u8; 4] = [99, 130, 83, 99];

/// The code RFC 2132 §9.6 gives a message type.
fn code(t: MessageType) -> u8 {
    match t {
        MessageType::Discover => 1,
        MessageType::Offer => 2,
        MessageType::Request => 3,
        MessageType::Decline => 4,
        MessageType::Ack => 5,
        MessageType::Nak => 6,
        MessageType::Release => 7,
        MessageType::Inform => 8,
    }
}

/// The message D1 has `message_in_frame` give for `frame`.
fn message_expected(frame: &[u8]) -> Option<&[u8]> {
    if frame.len() < ETH || be16(frame, 12) != IPV4 {
        return None;
    }
    if frame[..6] != MAC && frame[..6] != [0xFF; 6] {
        return None;
    }
    let ip = &frame[ETH..];
    if !ipv4_accepts(ip) || ip[9] != UDP {
        return None;
    }
    let body = &ip[IP..usize::from(be16(ip, 2))];
    let src: [u8; 4] = ip[12..16].try_into().unwrap();
    let dst: [u8; 4] = ip[16..20].try_into().unwrap();
    if !udp_accepts(body, src, dst) || be16(body, 0) != 67 || be16(body, 2) != 68 {
        return None;
    }
    let payload = &body[8..usize::from(be16(body, 4))];
    let addressed = dst == [255; 4] || payload.get(16..20).is_some_and(|y| y == dst);
    addressed.then_some(payload)
}

/// D1 for `frame` and what `message_in_frame` gave for it; the layers below are judged by
/// N2, N3 and N5 on the way.
fn check_message<'a>(frame: &[u8], got: Option<&'a [u8]>) -> Option<&'a [u8]> {
    if let Some(eth) = check_eth(frame, EthFrame::parse(frame))
        && eth.ethertype == IPV4
        && let Some(p) = check_ipv4(eth.payload, Ipv4Packet::parse(eth.payload))
        && p.protocol == UDP
    {
        check_udp(
            p.payload,
            p.src.0,
            p.dst.0,
            Udp::parse(p.payload, p.src, p.dst),
        );
    }
    assert_eq!(
        got,
        message_expected(frame),
        "D1: message_in_frame on a frame of {} bytes",
        frame.len()
    );
    got
}

/// The options of `msg` walked from byte 240, or `None` if one is not whole.
fn options(msg: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let mut out = Vec::new();
    let mut at = 240;
    while let Some(&c) = msg.get(at) {
        match c {
            255 => break,
            0 => at += 1,
            _ => {
                let len = usize::from(*msg.get(at + 1)?);
                out.push((c, msg.get(at + 2..at + 2 + len)?));
                at += 2 + len;
            }
        }
    }
    Some(out)
}

/// The values of the options `code` whose length `fits`.
fn values<'a>(opts: &[(u8, &'a [u8])], code: u8, fits: fn(usize) -> bool) -> Vec<&'a [u8]> {
    opts.iter()
        .filter(|(c, v)| *c == code && fits(v.len()))
        .map(|(_, v)| *v)
        .collect()
}

/// D2's rule for one field: given only from an option that carries it, the option's value when
/// exactly one does, and empty when none does.
fn check_field<T: PartialEq + std::fmt::Debug>(
    field: Option<T>,
    from: &[&[u8]],
    read: fn(&[u8]) -> Option<T>,
    name: &str,
) {
    let carried: Vec<Option<T>> = from.iter().map(|v| read(v)).collect();
    match &field {
        Some(f) => assert!(
            carried.iter().any(|c| c.as_ref() == Some(f)),
            "D2: parse gave a {name} {f:?} no option carries"
        ),
        None => assert!(
            from.len() != 1 || carried[0].is_none(),
            "D2: parse dropped the {name} its one option carries"
        ),
    }
    if from.is_empty() {
        assert!(
            field.is_none(),
            "D2: parse gave a {name} with no option for it"
        );
    }
}

fn be32(v: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(v.get(..4)?.try_into().ok()?))
}

fn ip4(v: &[u8]) -> Option<framekernel::net::Ipv4> {
    Some(framekernel::net::Ipv4(v.get(..4)?.try_into().ok()?))
}

fn message_type(v: &[u8]) -> Option<MessageType> {
    Some(match v.first()? {
        1 => MessageType::Discover,
        2 => MessageType::Offer,
        3 => MessageType::Request,
        4 => MessageType::Decline,
        5 => MessageType::Ack,
        6 => MessageType::Nak,
        7 => MessageType::Release,
        8 => MessageType::Inform,
        _ => return None,
    })
}

/// D2 for `msg` and what `parse` gave for it.
fn check_reply(msg: &[u8], got: Option<Reply>) -> Option<Reply> {
    let opts = (msg.first() == Some(&2) && msg.get(236..240) == Some(&MAGIC[..]))
        .then(|| options(msg))
        .flatten();
    assert_eq!(
        got.is_some(),
        opts.is_some(),
        "D2: parse on a message of {} bytes",
        msg.len()
    );
    if let (Some(r), Some(opts)) = (&got, &opts) {
        check_fields(msg, r, opts);
    }
    got
}

/// D2 for the fields of `r`, which `parse` gave for `msg`, whose options are `opts`.
fn check_fields(msg: &[u8], r: &Reply, opts: &[(u8, &[u8])]) {
    assert!(
        r.xid == be32(&msg[4..]).unwrap()
            && r.your_address == ip4(&msg[16..]).unwrap()
            && r.lease.address == r.your_address,
        "D2: parse gave a transaction or address the message does not hold"
    );
    let l = &r.lease;
    check_field(
        r.message_type,
        &values(opts, 53, |n| n == 1),
        message_type,
        "message type",
    );
    check_field(
        l.subnet_mask,
        &values(opts, 1, |n| n == 4),
        ip4,
        "subnet mask",
    );
    check_field(l.router, &values(opts, 3, |n| n >= 4), ip4, "router");
    check_field(
        l.lease_secs,
        &values(opts, 51, |n| n == 4),
        be32,
        "lease time",
    );
    check_field(l.server, &values(opts, 54, |n| n == 4), ip4, "server");
    let dns: Vec<_> = values(opts, 6, |_| true)
        .iter()
        .flat_map(|v| {
            v.as_chunks::<4>()
                .0
                .iter()
                .map(|a| framekernel::net::Ipv4(*a))
        })
        .collect();
    assert_eq!(
        l.dns, dns,
        "D2: parse gave DNS servers the options do not hold"
    );
}

/// Target `dhcp_frame`: one frame through `message_in_frame`, and what it gives through `parse`.
pub fn frame(data: &[u8]) {
    let frame = frame_of(data);
    if let Some(msg) = check_message(&frame, dhcp::message_in_frame(&frame, MAC)) {
        check_reply(msg, dhcp::parse(msg));
    }
}

/// Whether D3 counts `address` as one a host can use under `mask`. RFC 1122 §3.2.1.3 gives
/// network 0 to "this network" and network 127 to loopback; class D (224 to 239) is multicast,
/// and class E (240 and up) is reserved. A host part of all zeros names the subnet itself, and
/// one of all ones its broadcast, so no host takes either; a /31 or a /32 sets no address
/// aside for them, and every address in it is a host's.
fn usable(address: [u8; 4], mask: Option<[u8; 4]>) -> bool {
    if matches!(address[0], 0 | 127 | 224..=255) {
        return false;
    }
    match mask.map(u32::from_be_bytes) {
        None | Some(0xFFFF_FFFE..=u32::MAX) => true,
        Some(m) => {
            let a = u32::from_be_bytes(address);
            let all_zeros = a & !m == 0;
            let all_ones = a | m == u32::MAX;
            !all_zeros && !all_ones
        }
    }
}

/// The client's state as D3 follows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Selecting {
        xid: u32,
    },
    Requesting {
        xid: u32,
        offered: [u8; 4],
        server: [u8; 4],
    },
}

/// What D3 has the client answer.
#[derive(Debug, PartialEq, Eq)]
enum Expected {
    Ignore,
    Send {
        xid: u32,
        offered: [u8; 4],
        server: [u8; 4],
    },
    Bound,
    Restart,
}

fn expected(state: State, msg: &[u8], reply: Option<&Reply>) -> Expected {
    let Some(r) = reply else {
        return Expected::Ignore;
    };
    if msg[28..34] != MAC {
        return Expected::Ignore;
    }
    let mask = r.lease.subnet_mask.map(|m| m.0);
    match (state, r.message_type) {
        (State::Selecting { xid }, Some(MessageType::Offer)) if xid == r.xid => {
            match r.lease.server {
                Some(server) if usable(r.your_address.0, mask) && usable(server.0, None) => {
                    Expected::Send {
                        xid,
                        offered: r.your_address.0,
                        server: server.0,
                    }
                }
                _ => Expected::Ignore,
            }
        }
        (
            State::Requesting {
                xid,
                offered,
                server,
            },
            Some(MessageType::Ack),
        ) if xid == r.xid
            && r.your_address.0 == offered
            && r.lease.server.map(|s| s.0) == Some(server)
            && usable(offered, mask) =>
        {
            Expected::Bound
        }
        (State::Requesting { xid, server, .. }, Some(MessageType::Nak))
            if xid == r.xid && r.lease.server.is_none_or(|s| s.0 == server) =>
        {
            Expected::Restart
        }
        _ => Expected::Ignore,
    }
}

/// D4 for a message the client built: a BOOTREQUEST of `xid` from the proof's MAC, with the
/// magic cookie, of type `kind`, and carrying `carries` among its options.
fn check_built(msg: &[u8], xid: u32, kind: MessageType, carries: &[(u8, &[u8])]) {
    let opts = (msg.len() >= 240 && msg[236..240] == MAGIC)
        .then(|| options(msg))
        .flatten();
    let well_formed = opts.is_some_and(|opts| {
        msg[0] == 1
            && be32(&msg[4..]) == Some(xid)
            && msg[28..34] == MAC
            && opts.contains(&(53, &[code(kind)][..]))
            && carries.iter().all(|c| opts.contains(c))
    });
    assert!(
        well_formed,
        "D4: the client built a {kind:?} that is not one of {xid:#x}"
    );
}

/// D4 for the restart after `done` restarts: `restart` gives a DISCOVER exactly while fewer than
/// `MAX_RESTARTS` are done.
fn check_restart(given: bool, done: u32) {
    assert_eq!(
        given,
        done < MAX_RESTARTS,
        "D4: restart number {} of {MAX_RESTARTS}",
        done + 1
    );
}

/// D5 for the lease the client bound, `bound`: the ACK's lease, `ack`, and what `lease` then
/// gives, `held`.
fn check_lease(bound: &Lease, ack: Option<&Lease>, held: Option<&Lease>) {
    assert!(
        ack == Some(bound) && held == Some(bound),
        "D5: the client bound a lease other than the ACK's"
    );
}

/// D5 while the client has bound nothing: `lease` gives nothing.
fn check_unbound(held: Option<&Lease>) {
    assert!(held.is_none(), "D5: a lease before the client bound one");
}

/// D3 for the client's `action` on `msg`, whose reply `parse` gave as `reply`, in `state`, and
/// D4 and D5 for what the action gives. Returns the state that follows, or `None` once the
/// exchange has ended. A restart takes the next of `xids` after the `restarts` done.
fn judge(
    client: &mut Client,
    state: State,
    msg: &[u8],
    reply: Option<&Reply>,
    action: &Action,
    xids: &[u32; 4],
    restarts: &mut u32,
) -> Option<State> {
    let want = expected(state, msg, reply);
    match (action, &want) {
        (Action::Ignore, Expected::Ignore) => Some(state),
        (
            Action::Send(p),
            &Expected::Send {
                xid,
                offered,
                server,
            },
        ) => {
            check_built(
                p,
                xid,
                MessageType::Request,
                &[(50, &offered[..]), (54, &server[..])],
            );
            Some(State::Requesting {
                xid,
                offered,
                server,
            })
        }
        (Action::Bound(lease), Expected::Bound) => {
            check_lease(lease, reply.map(|r| &r.lease), client.lease());
            None
        }
        (Action::Restart, Expected::Restart) => {
            let xid = xids[(*restarts as usize + 1).min(xids.len() - 1)];
            let again = client.restart(xid);
            check_restart(again.is_some(), *restarts);
            let discover = again?;
            check_built(&discover, xid, MessageType::Discover, &[]);
            *restarts += 1;
            Some(State::Selecting { xid })
        }
        _ => panic!("D3: the client answered {action:?} where {want:?} was due in {state:?}"),
    }
}

/// Target `dhcp_client`: the proof's ARP wait, then the DHCP client fed the frames that follow.
pub fn client(data: &[u8]) {
    let mut c = Cursor::new(data);
    let mode = c.u8();
    let xids = [c.u32(), c.u32(), c.u32(), c.u32()];
    let mut records = Records::new(c.rest(), mode & 1 == 1);

    // The gateway's ARP reply, first in the proof's order (`virtionet::net_thread`).
    let request = proof_request();
    while let Some(Some(frame)) = records.next() {
        if check_answer(&frame, request.answer_in(&frame)).is_some() {
            break;
        }
    }

    let mut client = Client::new(MAC);
    check_built(&client.start(xids[0]), xids[0], MessageType::Discover, &[]);
    let mut state = State::Selecting { xid: xids[0] };
    let mut restarts: u32 = 0;
    for frame in records.flatten() {
        let Some(msg) = check_message(&frame, dhcp::message_in_frame(&frame, MAC)) else {
            continue;
        };
        let reply = check_reply(msg, dhcp::parse(msg));
        let action = client.on_receive(msg);
        let next = judge(
            &mut client,
            state,
            msg,
            reply.as_ref(),
            &action,
            &xids,
            &mut restarts,
        );
        let Some(next) = next else {
            return;
        };
        state = next;
        check_unbound(client.lease());
    }
}

/// A server's reply of type `kind` (RFC 2131 §2) to the proof's MAC, padded to BOOTP's 300 bytes.
pub fn server_reply(kind: u8, xid: u32, yiaddr: [u8; 4], options: &[(u8, &[u8])]) -> Vec<u8> {
    let mut m = vec![0u8; 236];
    m[..3].copy_from_slice(&[2, 1, 6]);
    m[4..8].copy_from_slice(&xid.to_be_bytes());
    m[16..20].copy_from_slice(&yiaddr);
    m[20..24].copy_from_slice(&GATEWAY);
    m[28..34].copy_from_slice(&MAC);
    m.extend(MAGIC);
    m.extend([53, 1, kind]);
    for (code, value) in options {
        m.push(*code);
        m.push(u8::try_from(value.len()).unwrap());
        m.extend(*value);
    }
    m.push(255);
    if m.len() < 300 {
        m.resize(300, 0);
    }
    m
}

/// The options QEMU's user network's offers and acknowledgements carry, from its documented
/// defaults: the server, a /24 mask, the gateway as router, its DNS address and a day's lease.
fn lease_options() -> Vec<(u8, Vec<u8>)> {
    vec![
        (54, GATEWAY.to_vec()),
        (1, vec![255, 255, 255, 0]),
        (3, GATEWAY.to_vec()),
        (6, vec![10, 0, 2, 3]),
        (51, 86_400u32.to_be_bytes().to_vec()),
    ]
}

/// A server reply of type `kind` offering the proof's address, with `options`.
fn reply_to_proof(kind: u8, xid: u32, options: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let options: Vec<(u8, &[u8])> = options.iter().map(|(c, v)| (*c, &v[..])).collect();
    server_reply(kind, xid, OURS, &options)
}

/// A frame carrying a server reply of type `kind` offering the proof's address, with `options`.
fn reply_frame(kind: u8, xid: u32, broadcast: bool, options: &[(u8, Vec<u8>)]) -> Vec<u8> {
    frame_for(&reply_to_proof(kind, xid, options), broadcast)
}

/// A frame carrying `msg` from the server: broadcast at both layers, or to the proof's MAC and
/// the offered address.
fn frame_for(msg: &[u8], broadcast: bool) -> Vec<u8> {
    let (mac, to) = if broadcast {
        ([0xFF; 6], [255; 4])
    } else {
        (MAC, OURS)
    };
    udp_frame(mac, (GATEWAY, 67), (to, 68), msg, true)
}

/// The transaction IDs of the seeds.
const XIDS: [u32; 4] = [0x0000_1001, 0x0000_2002, 0x0000_3003, 0x0000_4004];

/// Another client's MAC, for the OFFER to it among a seed's frames: the next of the unicast
/// addresses RFC 7042 §2.1.1 sets aside for documentation after the gateway's.
const OTHER_CLIENT: [u8; 6] = [0x00, 0x00, 0x5e, 0x00, 0x53, 0x02];

/// The committed seeds of `dhcp_frame`: an OFFER broadcast, an ACK to the offered address, a NAK
/// that names no server, and an OFFER with pads and a broken checksum sealed by the harness.
pub fn frame_seeds() -> Vec<Vec<u8>> {
    let with_mode = |mode: u8, f: Vec<u8>| [vec![mode], f].concat();
    let mut padded = lease_options();
    padded.insert(1, (0, Vec::new()));
    let mut sealed = reply_frame(2, XIDS[0], true, &padded);
    sealed[ETH + IP + 6] ^= 0x5A;
    vec![
        with_mode(0, reply_frame(2, XIDS[0], true, &lease_options())),
        with_mode(0, reply_frame(5, XIDS[0], false, &lease_options())),
        with_mode(0, reply_frame(6, XIDS[0], true, &[])),
        with_mode(1, sealed),
    ]
}

/// A `dhcp_client` input: the mode, [`XIDS`] and the records.
fn client_input(mode: u8, records: &[Vec<u8>]) -> Vec<u8> {
    let mut s = vec![mode];
    for xid in XIDS {
        s.extend(xid.to_le_bytes());
    }
    for r in records {
        s.extend(r);
    }
    s
}

/// The committed seeds of `dhcp_client`: the exchange as QEMU's user network runs it; the same
/// after a lost ARP reply, with another client's OFFER among the frames; a NAK and the exchange
/// again under the next transaction ID; and deadlines passing between the steps, sealed.
pub fn client_seeds() -> Vec<Vec<u8>> {
    let opts = lease_options();
    let offer = |xid| record(&reply_frame(2, xid, true, &opts));
    let ack = |xid| record(&reply_frame(5, xid, false, &opts));
    let mut other = reply_to_proof(2, XIDS[0], &opts);
    other[28..34].copy_from_slice(&OTHER_CLIENT);
    let other = frame_for(&other, true);
    let timeout = record(&[]);
    vec![
        client_input(
            0,
            &[record(&proof_arp_reply()), offer(XIDS[0]), ack(XIDS[0])],
        ),
        client_input(
            0,
            &[
                timeout.clone(),
                record(&other),
                offer(XIDS[0]),
                ack(XIDS[0]),
            ],
        ),
        client_input(
            0,
            &[
                record(&proof_arp_reply()),
                offer(XIDS[0]),
                record(&reply_frame(6, XIDS[0], true, &[])),
                offer(XIDS[1]),
                ack(XIDS[1]),
            ],
        ),
        client_input(
            1,
            &[
                record(&proof_arp_reply()),
                timeout.clone(),
                offer(XIDS[0]),
                timeout,
                ack(XIDS[0]),
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_seeds_are_current() {
        crate::devices::check_seeds("dhcp_frame", &frame_seeds());
        crate::devices::check_seeds("dhcp_client", &client_seeds());
        let largest = frame_seeds().iter().map(|s| s.len() - 1).max().unwrap();
        assert!(largest <= crate::network::FRAME_MAX);
    }

    #[test]
    fn every_frame_seed_reaches_parse() {
        let types = [
            MessageType::Offer,
            MessageType::Ack,
            MessageType::Nak,
            MessageType::Offer,
        ];
        for (seed, t) in frame_seeds().iter().zip(types) {
            frame(seed);
            let f = frame_of(seed);
            let reply = dhcp::parse(dhcp::message_in_frame(&f, MAC).unwrap()).unwrap();
            assert_eq!(reply.message_type, Some(t));
        }
    }

    /// Runs `seed`'s DHCP phase again and gives the lease the client ends with.
    fn bound(seed: &[u8]) -> Option<framekernel::net::Ipv4> {
        client(seed);
        let mut c = Cursor::new(seed);
        let mode = c.u8();
        let xids = [c.u32(), c.u32(), c.u32(), c.u32()];
        let mut client = Client::new(MAC);
        let mut restarts = 0;
        client.start(xids[0]);
        for f in Records::new(c.rest(), mode & 1 == 1).flatten() {
            let Some(msg) = dhcp::message_in_frame(&f, MAC) else {
                continue;
            };
            match client.on_receive(msg) {
                Action::Bound(l) => return Some(l.address),
                Action::Restart => {
                    restarts += 1;
                    client.restart(xids[restarts.min(xids.len() - 1)])?;
                }
                _ => {}
            }
        }
        None
    }

    #[test]
    fn every_client_seed_binds_the_lease() {
        for seed in client_seeds() {
            assert_eq!(bound(&seed), Some(framekernel::net::Ipv4(OURS)));
        }
    }

    #[test]
    fn short_long_and_empty_inputs_are_whole_ones() {
        for f in [frame, client] {
            f(&[]);
            f(&[1; 3000]);
            f(&[0, 0, 0, 0, 0, 0xFF, 0xFF]);
        }
        for seed in frame_seeds() {
            for n in 0..seed.len() {
                frame(&seed[..n]);
            }
        }
        for seed in client_seeds() {
            for n in (0..seed.len()).step_by(7) {
                client(&seed[..n]);
            }
        }
    }

    #[test]
    fn usable_addresses_are_rfc_1122_s() {
        assert!(usable([10, 0, 2, 15], Some([255, 255, 255, 0])));
        assert!(!usable([10, 0, 2, 0], Some([255, 255, 255, 0])));
        assert!(!usable([10, 0, 2, 255], Some([255, 255, 255, 0])));
        assert!(usable([10, 0, 2, 0], Some([255, 255, 255, 254])));
        assert!(!usable([127, 0, 0, 1], None) && !usable([0, 1, 2, 3], None));
        assert!(!usable([224, 0, 0, 1], None) && !usable([255, 255, 255, 255], None));
    }

    #[test]
    #[should_panic(expected = "D1")]
    fn a_message_for_another_mac_fails_d1() {
        let right = frame_of(&frame_seeds()[1]);
        let mut f = right.clone();
        f[5] ^= 1;
        check_message(&f, message_expected(&right));
    }

    #[test]
    #[should_panic(expected = "D2")]
    fn a_router_no_option_carries_fails_d2() {
        let msg = server_reply(2, 1, OURS, &[]);
        let mut r = dhcp::parse(&msg).unwrap();
        r.lease.router = Some(framekernel::net::Ipv4(GATEWAY));
        check_reply(&msg, Some(r));
    }

    #[test]
    #[should_panic(expected = "D3")]
    fn an_offer_ignored_while_selecting_fails_d3() {
        let msg = reply_to_proof(2, XIDS[0], &lease_options());
        let mut client = Client::new(MAC);
        client.start(XIDS[0]);
        judge(
            &mut client,
            State::Selecting { xid: XIDS[0] },
            &msg,
            dhcp::parse(&msg).as_ref(),
            &Action::Ignore,
            &XIDS,
            &mut 0,
        );
    }

    #[test]
    #[should_panic(expected = "D4")]
    fn a_discover_of_another_transaction_fails_d4() {
        let discover = Client::new(MAC).start(XIDS[0]);
        check_built(&discover, XIDS[1], MessageType::Discover, &[]);
    }

    #[test]
    #[should_panic(expected = "D4")]
    fn a_restart_past_the_last_fails_d4() {
        check_restart(true, MAX_RESTARTS);
    }

    #[test]
    #[should_panic(expected = "D5")]
    fn a_lease_other_than_the_ack_s_fails_d5() {
        let ack = dhcp::parse(&reply_to_proof(5, XIDS[0], &lease_options())).unwrap();
        let mut other = ack.lease.clone();
        other.lease_secs = Some(1);
        check_lease(&other, Some(&ack.lease), Some(&other));
    }

    #[test]
    #[should_panic(expected = "D5")]
    fn a_lease_before_one_is_bound_fails_d5() {
        let ack = dhcp::parse(&reply_to_proof(5, XIDS[0], &lease_options())).unwrap();
        check_unbound(Some(&ack.lease));
    }

    #[test]
    fn an_offer_of_its_subnet_s_broadcast_address_is_passed_over() {
        let opts = [(54u8, &GATEWAY[..]), (1, &[255, 255, 255, 0][..])];
        let msg = server_reply(2, 7, [10, 0, 2, 255], &opts);
        let want = expected(
            State::Selecting { xid: 7 },
            &msg,
            dhcp::parse(&msg).as_ref(),
        );
        assert_eq!(want, Expected::Ignore);
        let mut client = Client::new(MAC);
        client.start(7);
        assert_eq!(client.on_receive(&msg), Action::Ignore);
        let opts = [(54u8, &GATEWAY[..]), (1, &[255, 255, 255, 0][..])];
        let msg = server_reply(2, 7, OURS, &opts);
        let want = expected(
            State::Selecting { xid: 7 },
            &msg,
            dhcp::parse(&msg).as_ref(),
        );
        assert!(matches!(want, Expected::Send { .. }));
    }
}
