//! QEMU's own user network, to which the network card's proof is held (TASKS item 288; ADR-0013 Amendment 5, owner
//! item 496). `virtionet` drives the card; this decides what the proof takes from the network and judges how it
//! stopped, so that the host tests the decisions, and so that the boot test's own tests read the very line the kernel
//! writes.
//!
//! - **R1.** The exchange goes on only while every DHCP OFFER the client takes as its own is QEMU's plan
//!   ([`is_plan`]): the address 10.0.2.15, the mask 255.255.255.0, the server 10.0.2.2, and the router 10.0.2.2 or
//!   none, as `dhcp::parse` reads it. QEMU's `restrict=on` network sends no router. The ACK must then give the
//!   OFFER's address, mask and server, with the router 10.0.2.2 or none ([`ack_matches`]). Until the first OFFER has
//!   been checked, the card sends only the DISCOVER and its retransmissions, and the proof parses only Ethernet, IPv4,
//!   UDP and DHCP. Every later unicast goes to 10.0.2.2 only.
//! - **R2.** When a reply differs, or no OFFER comes in time, nothing more is sent and the card is stopped
//!   ([`Stop`]). A reply that differs means that the receive path worked and the network is another, so the proof
//!   was not checked: never passed, never failed. No OFFER at all cannot be told from a broken receive path, so it
//!   stays a failure.
//! - **R3.** Nothing unsolicited. A frame addressed neither to the card nor to broadcast is dropped once its
//!   Ethernet header is read ([`addressed_to`]). Each step takes only the reply it waits for ([`echo_reply_in`],
//!   [`udp_in`], `dhcp::message_in_frame`, `Arp::answer_in`), and nothing in the proof answers a frame: it sends no
//!   echo reply and no ARP reply, and nothing to a port it did not open.
//! - **R4.** This is not a security boundary. A peer that answers as QEMU's network would passes R1, so R1 says only
//!   on which network the proof's results mean what they say.
#![forbid(unsafe_code)]

use core::fmt;

use crate::dhcp::Lease;
use crate::net::{self, EthFrame, Ipv4, Mac, ethertype};

/// The address QEMU's user network gives its first guest.
pub const GUEST: Ipv4 = Ipv4([10, 0, 2, 15]);
/// The mask of QEMU's user network.
pub const MASK: Ipv4 = Ipv4([255, 255, 255, 0]);
/// QEMU's user-network gateway: its router, its DHCP server and its TFTP server.
pub const GATEWAY: Ipv4 = Ipv4([10, 0, 2, 2]);

/// Whether the lease a DHCP OFFER or ACK gives is QEMU's plan (R1): [`GUEST`] with [`MASK`], [`GATEWAY`] as the
/// server identifier (option 54), and the router (option 3) either [`GATEWAY`] or none. A reply that leaves out the
/// mask or the server is not, and neither is one whose router is any other address.
///
/// The router is `Lease::router` as `dhcp::parse` leaves it (dhcp.rs:212; the Chief Security Architect's ruling on
/// question 5): an option shorter than 4 bytes reads as none (it is skipped, so an earlier router stays); a list
/// gives its first address; and a repeated option replaces the earlier one. The proof sends to [`GATEWAY`] alone,
/// never to the router read here, so these cases are harmless (R4).
pub fn is_plan(lease: &Lease) -> bool {
    lease.address == GUEST
        && lease.subnet_mask == Some(MASK)
        && lease.server == Some(GATEWAY)
        && lease.router.is_none_or(|router| router == GATEWAY)
}

/// Whether the lease an ACK gives matches the `offer` the client took (R1): the ACK is itself QEMU's plan, and its
/// address, mask and server are the OFFER's. The ACK's router, as `dhcp::parse` reads it, is [`GATEWAY`] or none,
/// whatever the OFFER's was.
pub fn ack_matches(offer: &Lease, ack: &Lease) -> bool {
    is_plan(ack)
        && ack.address == offer.address
        && ack.subnet_mask == offer.subnet_mask
        && ack.server == offer.server
}

/// Whether the Ethernet frame whose header starts `header` is addressed to the card's own `mac` or to broadcast
/// (R3). Only the destination is read; a header too short to hold one is not addressed to anyone.
pub fn addressed_to(header: &[u8], mac: Mac) -> bool {
    header
        .get(..6)
        .is_some_and(|dst| dst == mac.0 || dst == Mac::BROADCAST.0)
}

/// Whether `eth` is the echo reply from `from` to `to` that carries `identifier`, `sequence` and `data`, with valid
/// IPv4 and ICMP checksums: the only frame the ping waits for.
pub fn echo_reply_in(
    eth: &[u8],
    (from, to): (Ipv4, Ipv4),
    (identifier, sequence): (u16, u16),
    data: &[u8],
) -> bool {
    EthFrame::parse(eth).is_some_and(|frame| {
        frame.ethertype == ethertype::IPV4
            && net::Ipv4Packet::parse(frame.payload).is_some_and(|packet| {
                packet.protocol == net::protocol::ICMP
                    && packet.src == from
                    && packet.dst == to
                    && net::IcmpEcho::parse(packet.payload).is_some_and(|echo| {
                        echo.kind == net::icmp_type::ECHO_REPLY
                            && echo.identifier == identifier
                            && echo.sequence == sequence
                            && echo.data == data
                    })
            })
    })
}

/// The UDP datagram in `eth` from `from` to `to`:`port`, with valid IPv4 and UDP checksums, or `None`: the only
/// frames the TFTP fetch takes.
pub fn udp_in(eth: &[u8], (from, to, port): (Ipv4, Ipv4, u16)) -> Option<net::Udp<'_>> {
    let frame = EthFrame::parse(eth)?;
    if frame.ethertype != ethertype::IPV4 {
        return None;
    }
    let packet = net::Ipv4Packet::parse(frame.payload)?;
    if packet.protocol != net::protocol::UDP || packet.src != from || packet.dst != to {
        return None;
    }
    let udp = net::Udp::parse(packet.payload, from, to)?;
    (udp.dst_port == port).then_some(udp)
}

/// Why the DHCP exchange stopped before the proof went on (R2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// An OFFER or ACK the client took as its own was not QEMU's plan: the network is another.
    NotQemus,
    /// No OFFER came in time.
    NoOffer,
}

/// What R2's stop found: what the card was given before it, and whether the card stopped. It holds no value the peer
/// sent, so the line names none (owner item 496, N2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    pub why: Stopped,
    /// Frames the card was given, and how many of them were DISCOVERs and REQUESTs.
    pub sent: u64,
    pub discovers: u64,
    pub requests: u64,
    /// The device status read back 0 after the reset (virtio 1.1 §2.1.2).
    pub reset: bool,
    /// Both MSI-X entries read back masked.
    pub masked: bool,
}

impl Stop {
    /// Whether the card was given nothing but DHCP messages.
    pub fn only_dhcp(&self) -> bool {
        self.discovers.checked_add(self.requests) == Some(self.sent)
    }

    /// Whether the stop holds: nothing but DHCP was sent, and the card stopped with its interrupts masked.
    pub fn holds(&self) -> bool {
        self.only_dhcp() && self.reset && self.masked
    }

    /// Whether the proof was not checked, rather than failed: the network was shown to be another, and the stop held.
    pub fn not_checked(&self) -> bool {
        self.why == Stopped::NotQemus && self.holds()
    }
}

/// The line, without the kernel's name in front.
impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            sent,
            discovers,
            requests,
            reset,
            masked,
            ..
        } = self;
        let why = match self.why {
            Stopped::NotQemus => NOT_QEMUS,
            Stopped::NoOffer => NO_OFFER,
        };
        write!(
            f,
            "virtio-net: {why}; {sent} frames sent, {discovers} DISCOVERs and {requests} REQUESTs, only DHCP {}; the card stopped: status 0 read back {reset}, both MSI-X entries masked {masked}: virtio-net {}",
            self.only_dhcp(),
            if self.not_checked() {
                crate::bootproof::NOT_CHECKED
            } else {
                "failed"
            }
        )
    }
}

/// What the line says when a reply showed that the network is another. "QEMU's own network" is the alpha pages'
/// phrase too (TASKS item 282's words, owner item 497).
pub const NOT_QEMUS: &str =
    "a DHCP reply is not QEMU's own network's, so this network was not checked";
/// What the line says when no OFFER came in time.
pub const NO_OFFER: &str = "no DHCP offer came in time";

#[cfg(test)]
mod tests {
    extern crate alloc;
    use alloc::format;
    use alloc::string::ToString;
    use alloc::vec::Vec;

    use super::*;
    use crate::dhcp;
    use crate::net::{Arp, arp_op};

    const CARD: Mac = Mac([0x52, 0x54, 0x00, 0xAA, 0xBB, 0xCC]);
    const SLIRP: Mac = Mac([0x52, 0x55, 0x0A, 0x00, 0x02, 0x02]);

    fn plan() -> Lease {
        Lease {
            address: GUEST,
            subnet_mask: Some(MASK),
            router: Some(GATEWAY),
            dns: Vec::new(),
            lease_secs: Some(86_400),
            server: Some(GATEWAY),
        }
    }

    /// A BOOTREPLY of `kind` (option 53) for the card's `xid`, with `options` after the message type.
    fn reply(kind: u8, xid: u32, yiaddr: Ipv4, options: &[(u8, &[u8])]) -> Vec<u8> {
        let mut m = alloc::vec![0u8; 236];
        m[0] = 2;
        m[1] = 1;
        m[2] = 6;
        m[4..8].copy_from_slice(&xid.to_be_bytes());
        m[16..20].copy_from_slice(&yiaddr.0);
        m[28..34].copy_from_slice(&CARD.0);
        m.extend_from_slice(&[99, 130, 83, 99, 53, 1, kind]);
        for (code, value) in options {
            m.push(*code);
            m.push(value.len() as u8);
            m.extend_from_slice(value);
        }
        m.push(255);
        m
    }

    /// An Ethernet frame from `src` to `dst` carrying `payload` as `ethertype`.
    fn frame(dst: Mac, src: Mac, kind: u16, payload: &[u8]) -> Vec<u8> {
        let mut out = alloc::vec![0u8; net::ETH_HEADER + payload.len()];
        EthFrame::write_header(dst, src, kind, &mut out).unwrap();
        out[net::ETH_HEADER..].copy_from_slice(payload);
        out
    }

    /// An IPv4 packet from `src` to `dst` of `protocol`.
    fn ipv4(src: Ipv4, dst: Ipv4, protocol: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = alloc::vec![0u8; net::IPV4_HEADER + payload.len()];
        let n = net::Ipv4Packet::write(src, dst, protocol, 64, 0, payload, &mut out).unwrap();
        out.truncate(n);
        out
    }

    fn echo(kind: u8, sequence: u16, data: &[u8]) -> Vec<u8> {
        let mut out = alloc::vec![0u8; net::ICMP_HEADER + data.len()];
        let n = net::IcmpEcho::write(kind, 0x4F52, sequence, data, &mut out).unwrap();
        out.truncate(n);
        out
    }

    fn arp(operation: u16, sender: (Mac, Ipv4), target: (Mac, Ipv4)) -> Vec<u8> {
        let mut out = [0u8; net::ARP_LEN];
        Arp {
            operation,
            sender_mac: sender.0,
            sender_ip: sender.1,
            target_mac: target.0,
            target_ip: target.1,
        }
        .write(&mut out)
        .unwrap();
        out.to_vec()
    }

    #[test]
    fn qemus_plan_is_accepted_and_each_field_that_differs_is_refused() {
        assert!(is_plan(&plan()));
        // The lease time and the DNS servers are not part of the plan.
        assert!(is_plan(&Lease {
            lease_secs: None,
            dns: alloc::vec![Ipv4([10, 0, 2, 3])],
            ..plan()
        }));
        // QEMU's `restrict=on` network names no router.
        assert!(is_plan(&Lease {
            router: None,
            ..plan()
        }));
        let differing: [(&str, Lease); 9] = [
            (
                "another address",
                Lease {
                    address: Ipv4([10, 0, 2, 16]),
                    ..plan()
                },
            ),
            (
                "another network's address",
                Lease {
                    address: Ipv4([192, 0, 2, 15]),
                    ..plan()
                },
            ),
            (
                "no mask",
                Lease {
                    subnet_mask: None,
                    ..plan()
                },
            ),
            (
                "another mask",
                Lease {
                    subnet_mask: Some(Ipv4([255, 255, 0, 0])),
                    ..plan()
                },
            ),
            (
                "another router on QEMU's network",
                Lease {
                    router: Some(Ipv4([10, 0, 2, 1])),
                    ..plan()
                },
            ),
            (
                "a router on another network",
                Lease {
                    router: Some(Ipv4([192, 0, 2, 2])),
                    ..plan()
                },
            ),
            (
                "no server",
                Lease {
                    server: None,
                    ..plan()
                },
            ),
            (
                "another server",
                Lease {
                    server: Some(Ipv4([10, 0, 2, 3])),
                    ..plan()
                },
            ),
            (
                "QEMU's network moved to 192.0.2.0/24, as R5 (a) boots it",
                Lease {
                    address: Ipv4([192, 0, 2, 15]),
                    subnet_mask: Some(MASK),
                    router: Some(Ipv4([192, 0, 2, 2])),
                    server: Some(Ipv4([192, 0, 2, 2])),
                    ..plan()
                },
            ),
        ];
        for (what, lease) in differing {
            assert!(!is_plan(&lease), "{what}");
        }
    }

    #[test]
    fn the_check_reads_the_offer_as_the_client_parses_it() {
        let xid = 0x1234_5678;
        let (mask, gateway) = (MASK.0, GATEWAY.0);
        let offer = reply(2, xid, GUEST, &[(1, &mask), (3, &gateway), (54, &gateway)]);
        let parsed = dhcp::parse(&offer).unwrap();
        assert!(is_plan(&parsed.lease));
        // The client takes it as the answer to its DISCOVER: the check is made on the reply it takes.
        let mut client = dhcp::Client::new(CARD.0);
        client.start(xid);
        assert!(matches!(client.on_receive(&offer), dhcp::Action::Send(_)));
        // One field off each time, through the parser.
        let other = Ipv4([10, 0, 2, 3]).0;
        let wide = [255, 255, 0, 0];
        for options in [
            [(1, &wide[..]), (3, &gateway[..]), (54, &gateway[..])],
            [(1, &mask[..]), (3, &other[..]), (54, &gateway[..])],
            [(1, &mask[..]), (3, &gateway[..]), (54, &other[..])],
        ] {
            let offer = reply(2, xid, GUEST, &options);
            assert!(!is_plan(&dhcp::parse(&offer).unwrap().lease), "{options:?}");
        }
        let elsewhere = reply(
            2,
            xid,
            Ipv4([10, 0, 2, 16]),
            &[(1, &mask), (3, &gateway), (54, &gateway)],
        );
        assert!(!is_plan(&dhcp::parse(&elsewhere).unwrap().lease));
        let no_router = reply(2, xid, GUEST, &[(1, &mask), (54, &gateway)]);
        assert!(is_plan(&dhcp::parse(&no_router).unwrap().lease));
    }

    #[test]
    fn the_router_is_the_one_the_parser_reads() {
        let xid = 0x1234_5678;
        let (mask, gateway) = (MASK.0, GATEWAY.0);
        let elsewhere = Ipv4([192, 0, 2, 2]).0;
        let router_of = |router: &[(u8, &[u8])]| {
            let mut options = alloc::vec![(1, &mask[..]), (54, &gateway[..])];
            options.extend_from_slice(router);
            dhcp::parse(&reply(2, xid, GUEST, &options)).unwrap().lease
        };
        // An option under 4 bytes is not read: no router.
        let short = router_of(&[(3, &gateway[..3])]);
        assert_eq!(short.router, None);
        assert!(is_plan(&short));
        // A list gives its first address.
        let ours_first: Vec<u8> = gateway.iter().chain(&elsewhere).copied().collect();
        assert!(is_plan(&router_of(&[(3, &ours_first)])));
        let theirs_first: Vec<u8> = elsewhere.iter().chain(&gateway).copied().collect();
        assert!(!is_plan(&router_of(&[(3, &theirs_first)])));
        // A later option replaces an earlier one.
        assert!(!is_plan(&router_of(&[(3, &gateway), (3, &elsewhere)])));
        assert!(is_plan(&router_of(&[(3, &elsewhere), (3, &gateway)])));
    }

    /// The lease the client binds when it takes `offer` and then `ack`, as `virtionet` does.
    fn bound_by(xid: u32, offer: &[u8], ack: &[u8]) -> Lease {
        let mut client = dhcp::Client::new(CARD.0);
        client.start(xid);
        assert!(matches!(client.on_receive(offer), dhcp::Action::Send(_)));
        match client.on_receive(ack) {
            dhcp::Action::Bound(lease) => lease,
            other => panic!("the client did not bind: {other:?}"),
        }
    }

    #[test]
    fn an_ack_is_held_to_the_offer_the_client_took() {
        let xid = 0x1234_5678;
        let (mask, gateway) = (MASK.0, GATEWAY.0);
        // As QEMU's `restrict=on` network sends it: no router.
        let offer = reply(2, xid, GUEST, &[(1, &mask), (54, &gateway)]);
        let offered = dhcp::parse(&offer).unwrap().lease;
        assert!(is_plan(&offered));
        let ack = |options: &[(u8, &[u8])]| bound_by(xid, &offer, &reply(5, xid, GUEST, options));
        assert!(ack_matches(&offered, &ack(&[(1, &mask), (54, &gateway)])));
        assert!(ack_matches(
            &offered,
            &ack(&[(1, &mask), (3, &gateway), (54, &gateway)])
        ));
        // An ACK that adds another router, which the client itself would bind.
        for router in [Ipv4([10, 0, 2, 1]), Ipv4([192, 0, 2, 2])] {
            let added = ack(&[(1, &mask), (3, &router.0), (54, &gateway)]);
            assert_eq!(added.router, Some(router));
            assert!(!ack_matches(&offered, &added), "{router:?}");
        }
        let wide = [255, 255, 0, 0];
        assert!(!ack_matches(&offered, &ack(&[(1, &wide), (54, &gateway)])));
        // An OFFER with the router, and an ACK without it.
        assert!(ack_matches(
            &plan(),
            &Lease {
                router: None,
                ..plan()
            }
        ));
        // The address, the mask and the server are the OFFER's, field by field.
        for differing in [
            Lease {
                address: Ipv4([10, 0, 2, 16]),
                ..plan()
            },
            Lease {
                subnet_mask: None,
                ..plan()
            },
            Lease {
                server: Some(Ipv4([10, 0, 2, 3])),
                ..plan()
            },
            Lease {
                server: None,
                ..plan()
            },
        ] {
            assert!(!ack_matches(&plan(), &differing), "{differing:?}");
        }
    }

    #[test]
    fn only_frames_to_the_card_or_to_broadcast_are_read_past_their_header() {
        let payload = [0u8; 46];
        assert!(addressed_to(
            &frame(CARD, SLIRP, ethertype::IPV4, &payload),
            CARD
        ));
        assert!(addressed_to(
            &frame(Mac::BROADCAST, SLIRP, ethertype::ARP, &payload),
            CARD
        ));
        for other in [
            Mac([0x52, 0x54, 0x00, 0xAA, 0xBB, 0xCD]),
            SLIRP,
            // IPv4 and IPv6 multicast, and a group address one bit from broadcast.
            Mac([0x01, 0x00, 0x5E, 0x00, 0x00, 0x01]),
            Mac([0x33, 0x33, 0x00, 0x00, 0x00, 0x01]),
            Mac([0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE]),
        ] {
            assert!(
                !addressed_to(&frame(other, SLIRP, ethertype::IPV4, &payload), CARD),
                "{other:?}"
            );
        }
        // Only the destination is read: a header cut short after it still has one, and one before it has none.
        assert!(addressed_to(&CARD.0, CARD));
        assert!(!addressed_to(&CARD.0[..5], CARD));
        assert!(!addressed_to(&[], CARD));
    }

    /// R3's host test: an echo request, and an ARP request from any address, are taken by no step of the proof. Every
    /// frame the proof sends is its own step's, sent first or after the reply that step waits for; so a frame that no
    /// step takes causes no transmit. The proof has no echo or ARP responder at all, so the request from 10.0.2.2 is
    /// taken by none either.
    #[test]
    fn an_echo_request_or_an_arp_request_is_taken_by_no_step() {
        let data = [7u8; 32];
        let our_request = Arp {
            operation: arp_op::REQUEST,
            sender_mac: CARD,
            sender_ip: GUEST,
            target_mac: Mac([0; 6]),
            target_ip: GATEWAY,
        };
        let mut frames = Vec::new();
        // Echo requests to the card, from the gateway and from elsewhere, unicast and broadcast.
        for (dst, src) in [
            (CARD, GATEWAY),
            (CARD, Ipv4([10, 0, 2, 3])),
            (Mac::BROADCAST, GATEWAY),
        ] {
            let packet = ipv4(
                src,
                GUEST,
                net::protocol::ICMP,
                &echo(net::icmp_type::ECHO_REQUEST, 1, &data),
            );
            frames.push(frame(dst, SLIRP, ethertype::IPV4, &packet));
        }
        // ARP requests for the card's address from every address of QEMU's network and from another network.
        for last in 0..=255u8 {
            for sender in [Ipv4([10, 0, 2, last]), Ipv4([192, 0, 2, last])] {
                let request = arp(arp_op::REQUEST, (SLIRP, sender), (Mac([0; 6]), GUEST));
                frames.push(frame(Mac::BROADCAST, SLIRP, ethertype::ARP, &request));
                frames.push(frame(CARD, SLIRP, ethertype::ARP, &request));
            }
        }
        for eth in &frames {
            assert!(addressed_to(eth, CARD));
            assert_eq!(dhcp::message_in_frame(eth, CARD.0), None);
            assert_eq!(our_request.answer_in(eth), None);
            assert!(!echo_reply_in(eth, (GATEWAY, GUEST), (0x4F52, 1), &data));
            for port in [dhcp::CLIENT_PORT, 69, 1024, 0xFFFF] {
                assert!(udp_in(eth, (GATEWAY, GUEST, port)).is_none());
            }
        }
        // The controls: the replies those steps wait for are taken.
        let reply_packet = ipv4(
            GATEWAY,
            GUEST,
            net::protocol::ICMP,
            &echo(net::icmp_type::ECHO_REPLY, 1, &data),
        );
        assert!(echo_reply_in(
            &frame(CARD, SLIRP, ethertype::IPV4, &reply_packet),
            (GATEWAY, GUEST),
            (0x4F52, 1),
            &data
        ));
        let arp_reply = arp(arp_op::REPLY, (SLIRP, GATEWAY), (CARD, GUEST));
        assert_eq!(
            our_request.answer_in(&frame(CARD, SLIRP, ethertype::ARP, &arp_reply)),
            Some(SLIRP)
        );
        let mut datagram = [0u8; net::UDP_HEADER + 4];
        let n = net::Udp::write(GATEWAY, GUEST, 4000, 5000, &[0, 3, 0, 1], &mut datagram).unwrap();
        let packet = ipv4(GATEWAY, GUEST, net::protocol::UDP, &datagram[..n]);
        let udp_frame = frame(CARD, SLIRP, ethertype::IPV4, &packet);
        let udp = udp_in(&udp_frame, (GATEWAY, GUEST, 5000)).unwrap();
        assert_eq!((udp.src_port, udp.payload), (4000, &[0, 3, 0, 1][..]));
    }

    const HELD: Stop = Stop {
        why: Stopped::NotQemus,
        sent: 2,
        discovers: 2,
        requests: 0,
        reset: true,
        masked: true,
    };

    #[test]
    fn a_network_that_is_not_qemus_is_not_checked_only_when_the_stop_held() {
        assert!(HELD.holds() && HELD.not_checked());
        assert_eq!(
            HELD.to_string(),
            "virtio-net: a DHCP reply is not QEMU's own network's, so this network was not checked; 2 frames sent, 2 DISCOVERs and 0 REQUESTs, only DHCP true; the card stopped: status 0 read back true, both MSI-X entries masked true: virtio-net not checked"
        );
        // An ACK that differs comes after the REQUEST: still only DHCP.
        let after_ack = Stop {
            requests: 1,
            sent: 3,
            ..HELD
        };
        assert!(after_ack.not_checked());
        // A stop that did not hold is a failure: a frame that was not DHCP, a status that did not read back 0
        // (C288-2's plant), or an entry that did not mask.
        for broken in [
            Stop { sent: 3, ..HELD },
            Stop {
                reset: false,
                ..HELD
            },
            Stop {
                masked: false,
                ..HELD
            },
            Stop {
                discovers: u64::MAX,
                requests: 1,
                ..HELD
            },
        ] {
            assert!(!broken.not_checked(), "{broken:?}");
            assert!(
                broken.to_string().ends_with(": virtio-net failed"),
                "{broken}"
            );
        }
    }

    #[test]
    fn no_offer_is_a_failure_whatever_the_stop_found() {
        let none = Stop {
            why: Stopped::NoOffer,
            sent: 4,
            discovers: 4,
            ..HELD
        };
        assert!(none.holds() && !none.not_checked());
        assert_eq!(
            none.to_string(),
            "virtio-net: no DHCP offer came in time; 4 frames sent, 4 DISCOVERs and 0 REQUESTs, only DHCP true; the card stopped: status 0 read back true, both MSI-X entries masked true: virtio-net failed"
        );
    }

    /// N2: the line names no address, mask, router or MAC: it has no field for one, and neither a dotted quad nor a
    /// colon-separated MAC can be written without a '.' or a hex pair after a ':'.
    #[test]
    fn the_line_names_nothing_the_peer_sent() {
        for why in [Stopped::NotQemus, Stopped::NoOffer] {
            let line = format!("{}", Stop { why, ..HELD });
            assert!(!line.contains('.'), "{line}");
            let after_colons = line.split(':').skip(1);
            for part in after_colons {
                let head: alloc::string::String = part.chars().take(2).collect();
                assert!(!head.chars().all(|c| c.is_ascii_hexdigit()), "{line}");
            }
        }
    }
}
