//! QEMU's own user network, to which the network card's proof is held (TASKS item 288; ADR-0013 Amendment 5, owner
//! item 496). `virtionet` drives the card; this decides what the proof takes from the network and judges how it
//! stopped, so that the host tests the decisions, and so that the boot test's own tests read the very line the kernel
//! writes.
//!
//! - **R1.** The exchange goes on only while every DHCP OFFER the client takes as its own is QEMU's plan
//!   ([`is_plan`]): the address 10.0.2.15, the mask 255.255.255.0, the server 10.0.2.2, and the router 10.0.2.2 or
//!   none, as `dhcp::parse` reads it. QEMU's `restrict=on` network sends no router. The ACK must then give the
//!   OFFER's address, mask and server, with the router 10.0.2.2 or none ([`ack_matches`]). While the REQUEST is out,
//!   every reply for its transaction is judged before the client sees it ([`while_requesting`]): a second OFFER that
//!   is the first one again is passed over, as QEMU answers each retransmitted DISCOVER; any other OFFER, and an ACK
//!   that does not match, end the exchange. Until the first OFFER has been checked, the card sends only the DISCOVER
//!   and its retransmissions, and the proof parses only Ethernet, IPv4, UDP and DHCP. Every later unicast goes to
//!   10.0.2.2 only.
//! - **R2.** When a reply differs, or no OFFER comes in time, nothing more is sent and the card is stopped
//!   ([`Stop`]). A reply that differs means that the receive path worked and the network is another, so the proof
//!   was not checked: never passed, never failed. No OFFER at all cannot be told from a broken receive path, so it
//!   stays a failure, and so does a receive thread that does not finish in time, after which the card is stopped
//!   too.
//! - **R3.** Nothing unsolicited. A frame addressed neither to the card nor to broadcast is dropped once its
//!   Ethernet header is read, and so is one that does not carry IPv4 until the ACK has matched ([`read_past_header`]).
//!   Each step takes only the reply it waits for ([`echo_reply_in`],
//!   [`udp_in`], `dhcp::message_in_frame`, `Arp::answer_in`), and nothing in the proof answers a frame: it sends no
//!   echo reply and no ARP reply, and nothing to a port it did not open.
//! - **R4.** This is not a security boundary. A peer that answers as QEMU's network would passes R1, so R1 says only
//!   on which network the proof's results mean what they say.
#![forbid(unsafe_code)]

use core::fmt;

use crate::dhcp::{Lease, MessageType, Reply};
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
/// whatever the OFFER's was. A second OFFER is held to the same test ([`while_requesting`]).
pub fn ack_matches(offer: &Lease, ack: &Lease) -> bool {
    is_plan(ack)
        && ack.address == offer.address
        && ack.subnet_mask == offer.subnet_mask
        && ack.server == offer.server
}

/// What the exchange does with a DHCP reply that comes while its REQUEST is out (R1; TASKS item 288, the review's
/// ruling 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhileRequesting {
    /// The client decides, as it does for any reply: a NAK starts it over, and anything else is passed over.
    GoOn,
    /// The ACK matches the OFFER the client took: the exchange binds.
    Bind,
    /// An OFFER or ACK that is not the one the client took: the network is another, and the exchange stops.
    NotQemus,
}

/// Judges `reply`, parsed from a message that came while the REQUEST for `offer` (the lease of the OFFER the client
/// took) is out under transaction `xid`. A reply for another transaction, a NAK, and one of any other type are the
/// client's to decide ([`WhileRequesting::GoOn`]). An OFFER that is QEMU's plan with the taken OFFER's address, mask
/// and server is passed over too: QEMU answers each retransmitted DISCOVER, so under a slow processor a second,
/// equal OFFER can come after the REQUEST. Any other OFFER is the network showing that it is another, and so is an
/// ACK that fails [`ack_matches`]. The matching ACK binds.
pub fn while_requesting(offer: &Lease, xid: u32, reply: &Reply) -> WhileRequesting {
    if reply.xid != xid {
        return WhileRequesting::GoOn;
    }
    let matches = ack_matches(offer, &reply.lease);
    match reply.message_type {
        Some(MessageType::Offer) if matches => WhileRequesting::GoOn,
        Some(MessageType::Ack) if matches => WhileRequesting::Bind,
        Some(MessageType::Offer | MessageType::Ack) => WhileRequesting::NotQemus,
        _ => WhileRequesting::GoOn,
    }
}

/// Whether the Ethernet frame whose header starts `header` is addressed to the card's own `mac` or to broadcast
/// (R3). Only the destination is read; a header too short to hold one is not addressed to anyone.
pub fn addressed_to(header: &[u8], mac: Mac) -> bool {
    header
        .get(..6)
        .is_some_and(|dst| dst == mac.0 || dst == Mac::BROADCAST.0)
}

/// Whether the receive path reads past the Ethernet header `header` (R3; the review's ruling 5): the frame is
/// [`addressed_to`] the card's `mac` or to broadcast and, until the ACK has matched (`bound`), it carries IPv4, the
/// only protocol the DHCP exchange reads. So ARP's replies are read only after the exchange has bound.
pub fn read_past_header(header: &[u8], mac: Mac, bound: bool) -> bool {
    addressed_to(header, mac)
        && (bound || header.get(12..14) == Some(&ethertype::IPV4.to_be_bytes()[..]))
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

/// Why the card was stopped before the proof's own line (R2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// An OFFER or ACK the client took as its own, or one that came while its REQUEST was out, was not QEMU's plan
    /// or not the taken OFFER's: the network is another.
    NotQemus,
    /// No OFFER came in time.
    NoOffer,
    /// The receive thread did not finish in time, wherever it was (the review's ruling 4).
    Unfinished,
}

/// What became of the card's bus mastering at the stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusMastering {
    /// Left on: the reset read back 0 and the device broke no ring's rules, and a reset card does no DMA (the
    /// coordinating session's ruling on question 3).
    LeftOn,
    /// Cleared, after a reset that did not read back 0 or a device fault (the review's ruling 2).
    Cleared,
    /// Clearing it was needed and did not take.
    StillOn,
}

/// What R2's stop found: what the card was given before it, the kernel's own counts of its interrupts, and whether
/// the card stopped. It holds no value the peer sent, so the line names none (owner item 496, N2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    pub why: Stopped,
    /// Frames queued for the card, and how many of them were DISCOVERs and REQUESTs. A queued frame is the card's
    /// from then on, kicked or not: a device may read its ring without a kick.
    pub queued: u64,
    pub discovers: u64,
    pub requests: u64,
    /// The NIC's receive interrupts, and how many of them woke the receive thread.
    pub interrupts: u64,
    pub wakes: u64,
    /// The device broke a ring's rules.
    pub faulted: bool,
    /// The device status read back 0 after the reset (virtio 1.1 §2.1.2).
    pub reset: bool,
    /// Both MSI-X entries read back masked.
    pub masked: bool,
    pub bus_mastering: BusMastering,
}

/// A DHCP message the card is given, counted with its frame (TASKS item 291, S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dhcp {
    Discover,
    Request,
}

/// What the transmit ring has queued: its frames, and how many of them were DHCP DISCOVERs and REQUESTs. It lives in
/// the ring, under the ring's lock, and each frame is counted with its kind in the step that queues it (TASKS item
/// 291, S3). So the stop, which takes the ring, reads the three together, and no DHCP message is counted that is not
/// among the frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    pub frames: u64,
    pub discovers: u64,
    pub requests: u64,
}

impl Sent {
    /// Counts one frame queued, as a DHCP message of kind `dhcp` if it is one. Saturating: a boot's frames cannot
    /// come near it.
    pub fn queued(&mut self, dhcp: Option<Dhcp>) {
        self.frames = self.frames.saturating_add(1);
        match dhcp {
            Some(Dhcp::Discover) => self.discovers = self.discovers.saturating_add(1),
            Some(Dhcp::Request) => self.requests = self.requests.saturating_add(1),
            None => {}
        }
    }
}

/// The steps of the card's stop (R2; TASKS item 291, S1), which [`stop_in_order`] runs in their one order.
pub trait StopSteps {
    /// Marks the card stopped: a receive that reads the mark, on entry or after its wait, takes no frame.
    fn mark_stopped(&mut self);
    /// Takes the rings out of every sender's reach and out of both of the receive side's posts, its first and each
    /// re-post ([`post_while_ring`]), and returns what the transmit ring had queued, read in the same hold of its lock
    /// as the take.
    fn take_rings(&mut self) -> Sent;
    /// Writes device status 0 and reads the reset back: whether it read back 0.
    fn reset(&mut self) -> bool;
    /// Masks both MSI-X entries: whether both read back masked.
    fn mask(&mut self) -> bool;
}

/// What [`stop_in_order`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopping {
    pub sent: Sent,
    pub reset: bool,
    pub masked: bool,
}

/// Runs the card's stop in its one order (TASKS item 291, S1): the card is marked stopped, then its rings are taken,
/// so that nothing more can be queued to it and neither of the receive side's posts, its first or a re-post, can
/// publish a buffer ([`post_while_ring`]); only then is it reset and are its interrupts masked. The card is told
/// nothing after the take.
pub fn stop_in_order(steps: &mut impl StopSteps) -> Stopping {
    steps.mark_stopped();
    let sent = steps.take_rings();
    let reset = steps.reset();
    let masked = steps.mask();
    Stopping {
        sent,
        reset,
        masked,
    }
}

/// The transmit ring's lock, as the receive side's posts take it (TASKS item 291, R291-1).
pub trait RingLock {
    /// Runs `f` in one hold of the transmit ring's lock, with interrupts off, and tells it whether the ring is still
    /// there, not yet taken by the stop.
    fn hold<R>(&self, f: impl FnOnce(bool) -> R) -> R;
}

/// Where the receive side gives the card its buffers: the receive queue's available ring, and its notification.
pub trait RxAvail {
    /// Makes descriptor `id`, written before, available to the card.
    fn push(&mut self, id: u16);
    /// Tells the card that the queue has buffers.
    fn notify(&mut self);
}

/// Posts the receive buffers `ids` to the card and notifies it once, in one hold of the transmit ring's lock and only
/// while the ring is there (TASKS item 291, S1 and R291-1). Both of the receive side's posts come here: its first, of
/// every buffer, and each re-post of a buffer it has read. The stop takes the ring under that lock before it resets the
/// card, so a post either completes before the take, and so before the reset, or publishes nothing and notifies
/// nothing. Whether it posted.
pub fn post_while_ring(
    lock: &impl RingLock,
    avail: &mut impl RxAvail,
    ids: impl IntoIterator<Item = u16>,
) -> bool {
    lock.hold(|present| {
        if present {
            for id in ids {
                avail.push(id);
            }
            avail.notify();
        }
        present
    })
}

impl Stop {
    /// Whether the card was given nothing but DHCP messages.
    pub fn only_dhcp(&self) -> bool {
        self.discovers.checked_add(self.requests) == Some(self.queued)
    }

    /// Whether the stop holds: the device broke no ring's rules, it stopped with its interrupts masked and its bus
    /// mastering where it must be, and, when the DHCP exchange stopped it, nothing but DHCP was queued. A receive
    /// thread that did not finish may have gone on past a lease that was QEMU's plan, so what it sent is not held
    /// to DHCP.
    pub fn holds(&self) -> bool {
        self.shortfalls().next().is_none()
    }

    /// What the stop could not do, in the line's words.
    fn shortfalls(&self) -> impl Iterator<Item = &'static str> {
        let exchange = self.why != Stopped::Unfinished;
        [
            (self.faulted, "the device broke a ring's rules"),
            (
                exchange && !self.only_dhcp(),
                "the card was given more than DHCP",
            ),
            (!self.reset, "status 0 did not read back"),
            (!self.masked, "an MSI-X entry did not read back masked"),
            (
                self.bus_mastering == BusMastering::StillOn,
                "bus mastering stayed on",
            ),
        ]
        .into_iter()
        .filter_map(|(short, what)| short.then_some(what))
    }

    /// Whether the proof was not checked, rather than failed: the network was shown to be another, and the stop held.
    pub fn not_checked(&self) -> bool {
        self.why == Stopped::NotQemus && self.holds()
    }
}

/// The line, without the kernel's name in front. One that ends "failed" says what the stop could not do, if
/// anything, and never that the network was not checked (the review's ruling 6).
impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            queued,
            discovers,
            requests,
            interrupts,
            wakes,
            reset,
            masked,
            ..
        } = self;
        let why = match self.why {
            Stopped::NotQemus => NOT_QEMUS,
            Stopped::NoOffer => NO_OFFER,
            Stopped::Unfinished => UNFINISHED,
        };
        let fault = if self.faulted { FAULT_NOTE } else { "" };
        let bus = match self.bus_mastering {
            BusMastering::LeftOn => "left on",
            BusMastering::Cleared => "cleared",
            BusMastering::StillOn => "still on",
        };
        write!(
            f,
            "virtio-net: {why}; receive thread woken by the NIC's interrupt {wakes} (of {interrupts} MSI-X interrupts){fault}; {queued} frames queued, {discovers} DISCOVERs and {requests} REQUESTs, only DHCP {}; the card stopped: status 0 read back {reset}, both MSI-X entries masked {masked}, bus mastering {bus}",
            self.only_dhcp(),
        )?;
        if self.not_checked() {
            return write!(
                f,
                "; so this network was not checked: virtio-net {}",
                crate::bootproof::NOT_CHECKED
            );
        }
        for (i, what) in self.shortfalls().enumerate() {
            let lead = if i == 0 {
                "; the stop did not hold, as "
            } else {
                ", "
            };
            write!(f, "{lead}{what}")?;
        }
        f.write_str(": virtio-net failed")
    }
}

/// What the line says when a reply showed that the network is another. "QEMU's own network" is the alpha pages'
/// phrase too (TASKS item 282's words, owner item 497).
pub const NOT_QEMUS: &str = "a DHCP reply is not QEMU's own network's";
/// What the line says when no OFFER came in time.
pub const NO_OFFER: &str = "no DHCP offer came in time";
/// What the line says when the receive thread did not finish in time.
pub const UNFINISHED: &str = "the receive thread did not finish in time";
/// What the card's lines add after a device fault.
pub const FAULT_NOTE: &str = "; device fault: a ring's used index ran past the ring";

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

    /// TASKS item 291, S1: the stop takes the rings after it marks the card stopped and before it resets the card.
    #[test]
    fn the_stop_takes_the_rings_before_it_resets_the_card() {
        struct Card {
            steps: Vec<&'static str>,
            sent: Sent,
        }
        impl StopSteps for Card {
            fn mark_stopped(&mut self) {
                self.steps.push("mark");
            }
            fn take_rings(&mut self) -> Sent {
                self.steps.push("take");
                core::mem::take(&mut self.sent)
            }
            fn reset(&mut self) -> bool {
                self.steps.push("reset");
                true
            }
            fn mask(&mut self) -> bool {
                self.steps.push("mask");
                true
            }
        }
        let mut sent = Sent::default();
        sent.queued(Some(Dhcp::Discover));
        let mut card = Card {
            steps: Vec::new(),
            sent,
        };
        let stopping = stop_in_order(&mut card);
        assert_eq!(card.steps, ["mark", "take", "reset", "mask"]);
        assert_eq!(
            (stopping.sent.frames, stopping.reset, stopping.masked),
            (1, true, true)
        );
        assert_eq!(card.sent, Sent::default(), "taken");
    }

    /// TASKS item 291, R291-1 and R291-2: a post publishes its buffers and notifies, in one hold of the ring's lock,
    /// while the ring is there; after the take, neither the first post nor a re-post publishes or notifies anything.
    #[test]
    fn a_post_after_the_take_publishes_nothing() {
        use core::cell::Cell;
        struct Lock {
            ring: Cell<bool>,
            held: Cell<bool>,
        }
        impl RingLock for Lock {
            fn hold<R>(&self, f: impl FnOnce(bool) -> R) -> R {
                assert!(!self.held.replace(true), "one hold at a time");
                let r = f(self.ring.get());
                self.held.set(false);
                r
            }
        }
        /// Each push as its id, each notify as `None`.
        struct Avail<'a> {
            lock: &'a Lock,
            log: Vec<Option<u16>>,
        }
        impl RxAvail for Avail<'_> {
            fn push(&mut self, id: u16) {
                assert!(self.lock.held.get(), "pushed outside the lock");
                self.log.push(Some(id));
            }
            fn notify(&mut self) {
                assert!(self.lock.held.get(), "notified outside the lock");
                self.log.push(None);
            }
        }
        let lock = Lock {
            ring: Cell::new(true),
            held: Cell::new(false),
        };
        let mut avail = Avail {
            lock: &lock,
            log: Vec::new(),
        };
        // The first post, of every buffer, then a re-post, while the ring is there.
        assert!(post_while_ring(&lock, &mut avail, 0..8));
        let first: Vec<Option<u16>> = (0..8).map(Some).chain([None]).collect();
        assert_eq!(avail.log, first);
        assert!(post_while_ring(&lock, &mut avail, [3]));
        assert_eq!(avail.log[first.len()..], [Some(3), None]);
        // The stop takes the ring: after it, neither post publishes or notifies anything.
        lock.ring.set(false);
        let before = avail.log.len();
        assert!(!post_while_ring(&lock, &mut avail, 0..8));
        assert!(!post_while_ring(&lock, &mut avail, [3]));
        assert_eq!(avail.log.len(), before, "nothing after the take");
        assert!(!lock.held.get());
    }

    /// TASKS item 291, S3: each frame is counted with its kind in one step, so every reading of a ring's counts has
    /// each DHCP message it counts among its frames, and counts each one queued.
    #[test]
    fn a_dhcp_message_is_counted_with_its_frame() {
        let kinds = [
            None,
            Some(Dhcp::Discover),
            None,
            Some(Dhcp::Request),
            Some(Dhcp::Discover),
        ];
        let mut sent = Sent::default();
        for (n, kind) in kinds.into_iter().enumerate() {
            sent.queued(kind);
            let so_far = &kinds[..=n];
            let dhcp = so_far.iter().filter(|kind| kind.is_some()).count();
            assert_eq!(sent.frames, u64::try_from(so_far.len()).unwrap());
            assert_eq!(sent.discovers + sent.requests, u64::try_from(dhcp).unwrap());
        }
        assert_eq!(
            sent,
            Sent {
                frames: 5,
                discovers: 2,
                requests: 1
            }
        );
    }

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

    /// A DHCP reply from QEMU's server to the card, in a whole frame as the card receives it.
    fn dhcp_frame(message: &[u8], to: Ipv4) -> Vec<u8> {
        let mut datagram = alloc::vec![0u8; net::UDP_HEADER + message.len()];
        let n = net::Udp::write(
            GATEWAY,
            to,
            dhcp::SERVER_PORT,
            dhcp::CLIENT_PORT,
            message,
            &mut datagram,
        )
        .unwrap();
        let packet = ipv4(GATEWAY, to, net::protocol::UDP, &datagram[..n]);
        frame(Mac::BROADCAST, SLIRP, ethertype::IPV4, &packet)
    }

    /// What the exchange does with `message`, sent as a whole frame, while the REQUEST for `offer` is out under
    /// `xid`: the frame passes through `message_in_frame` and `parse`, as the receive thread passes it.
    fn judged(offer: &Lease, xid: u32, message: &[u8]) -> WhileRequesting {
        let eth = dhcp_frame(message, Ipv4([255; 4]));
        let message = dhcp::message_in_frame(&eth, CARD.0).unwrap();
        while_requesting(offer, xid, &dhcp::parse(message).unwrap())
    }

    /// The review's ruling 1: while the REQUEST is out, an OFFER equal to the one taken is passed over, any other
    /// OFFER and any ACK that differs end the exchange, and the matching ACK binds.
    #[test]
    fn while_the_request_is_out_a_reply_that_differs_ends_the_exchange() {
        let xid = 0x1234_5678;
        let (mask, gateway) = (MASK.0, GATEWAY.0);
        let taken = reply(2, xid, GUEST, &[(1, &mask), (54, &gateway)]);
        let offer = dhcp::parse(&taken).unwrap().lease;
        assert!(is_plan(&offer));
        // The client takes it and sends its REQUEST.
        let mut client = dhcp::Client::new(CARD.0);
        client.start(xid);
        assert!(matches!(client.on_receive(&taken), dhcp::Action::Send(_)));

        // QEMU's answer to a retransmitted DISCOVER, with or without its router: passed over.
        assert_eq!(judged(&offer, xid, &taken), WhileRequesting::GoOn);
        let routed = reply(2, xid, GUEST, &[(1, &mask), (3, &gateway), (54, &gateway)]);
        assert_eq!(judged(&offer, xid, &routed), WhileRequesting::GoOn);
        // The matching ACK binds, and the client binds it too.
        let ack = reply(5, xid, GUEST, &[(1, &mask), (54, &gateway)]);
        assert_eq!(judged(&offer, xid, &ack), WhileRequesting::Bind);

        // Each of the four, off in an OFFER and in an ACK.
        let other = Ipv4([10, 0, 2, 3]).0;
        let wide = [255, 255, 0, 0];
        let differing = [
            (
                "address",
                Ipv4([10, 0, 2, 16]),
                alloc::vec![(1, &mask[..]), (54, &gateway[..])],
            ),
            (
                "mask",
                GUEST,
                alloc::vec![(1, &wide[..]), (54, &gateway[..])],
            ),
            (
                "server",
                GUEST,
                alloc::vec![(1, &mask[..]), (54, &other[..])],
            ),
            (
                "router",
                GUEST,
                alloc::vec![(1, &mask[..]), (3, &other[..]), (54, &gateway[..])],
            ),
        ];
        for (what, yiaddr, options) in &differing {
            for kind in [2, 5] {
                let message = reply(kind, xid, *yiaddr, options);
                assert_eq!(
                    judged(&offer, xid, &message),
                    WhileRequesting::NotQemus,
                    "{what}, type {kind}"
                );
            }
        }
        // An ACK the client would bind itself (same address and server) but with another router or mask: ended here,
        // before the client sees it.
        let wide_ack = reply(5, xid, GUEST, &[(1, &wide), (54, &gateway)]);
        assert!(matches!(
            client.clone().on_receive(&wide_ack),
            dhcp::Action::Bound(_)
        ));
        assert_eq!(judged(&offer, xid, &wide_ack), WhileRequesting::NotQemus);

        // A NAK is the client's: it starts over.
        let nak = reply(6, xid, Ipv4([0; 4]), &[(54, &gateway)]);
        assert_eq!(judged(&offer, xid, &nak), WhileRequesting::GoOn);
        assert!(matches!(
            client.clone().on_receive(&nak),
            dhcp::Action::Restart
        ));
        // Another transaction's replies are the client's too, and it passes them over.
        for kind in [2, 5] {
            let stray = reply(
                kind,
                xid ^ 1,
                Ipv4([10, 0, 2, 16]),
                &[(1, &wide), (54, &other)],
            );
            assert_eq!(judged(&offer, xid, &stray), WhileRequesting::GoOn);
            assert!(matches!(
                client.clone().on_receive(&stray),
                dhcp::Action::Ignore
            ));
        }
        // Last, the matching ACK through the client.
        assert!(matches!(client.on_receive(&ack), dhcp::Action::Bound(_)));
    }

    /// The review's ruling 5: before the ACK has matched, only IPv4 is read past the header; after it, ARP too.
    #[test]
    fn until_the_exchange_binds_only_ipv4_is_read_past_the_header() {
        let payload = [0u8; 46];
        let ipv4_frame = frame(CARD, SLIRP, ethertype::IPV4, &payload);
        let arp_frame = frame(Mac::BROADCAST, SLIRP, ethertype::ARP, &payload);
        let ipv6_frame = frame(CARD, SLIRP, 0x86DD, &payload);
        for bound in [false, true] {
            assert!(read_past_header(&ipv4_frame, CARD, bound));
            assert!(!read_past_header(
                &frame(SLIRP, CARD, ethertype::IPV4, &payload),
                CARD,
                bound
            ));
        }
        assert!(!read_past_header(&arp_frame, CARD, false));
        assert!(read_past_header(&arp_frame, CARD, true));
        assert!(!read_past_header(&ipv6_frame, CARD, false));
        assert!(read_past_header(&ipv6_frame, CARD, true));
        // A header cut short before its type is never read past before the exchange binds.
        assert!(!read_past_header(&ipv4_frame[..13], CARD, false));
    }

    const HELD: Stop = Stop {
        why: Stopped::NotQemus,
        queued: 2,
        discovers: 2,
        requests: 0,
        interrupts: 3,
        wakes: 2,
        faulted: false,
        reset: true,
        masked: true,
        bus_mastering: BusMastering::LeftOn,
    };

    #[test]
    fn a_network_that_is_not_qemus_is_not_checked_only_when_the_stop_held() {
        assert!(HELD.holds() && HELD.not_checked());
        assert_eq!(
            HELD.to_string(),
            "virtio-net: a DHCP reply is not QEMU's own network's; receive thread woken by the NIC's interrupt 2 (of 3 MSI-X interrupts); 2 frames queued, 2 DISCOVERs and 0 REQUESTs, only DHCP true; the card stopped: status 0 read back true, both MSI-X entries masked true, bus mastering left on; so this network was not checked: virtio-net not checked"
        );
        // An ACK that differs comes after the REQUEST: still only DHCP.
        let after_ack = Stop {
            requests: 1,
            queued: 3,
            ..HELD
        };
        assert!(after_ack.not_checked());
        // A stop that did not hold is a failure, and its line says what did not hold and not that the network was
        // not checked: a frame that was not DHCP, a device fault, a status that did not read back 0 (C288-2's
        // plant), an entry that did not mask, bus mastering that would not clear.
        for (broken, what) in [
            (
                Stop { queued: 3, ..HELD },
                "the card was given more than DHCP",
            ),
            (
                Stop {
                    discovers: u64::MAX,
                    requests: 1,
                    ..HELD
                },
                "the card was given more than DHCP",
            ),
            (
                Stop {
                    faulted: true,
                    bus_mastering: BusMastering::Cleared,
                    ..HELD
                },
                "the device broke a ring's rules",
            ),
            (
                Stop {
                    reset: false,
                    bus_mastering: BusMastering::Cleared,
                    ..HELD
                },
                "status 0 did not read back",
            ),
            (
                Stop {
                    masked: false,
                    ..HELD
                },
                "an MSI-X entry did not read back masked",
            ),
            (
                Stop {
                    reset: false,
                    bus_mastering: BusMastering::StillOn,
                    ..HELD
                },
                "status 0 did not read back, bus mastering stayed on",
            ),
        ] {
            assert!(!broken.not_checked(), "{broken:?}");
            let line = broken.to_string();
            assert!(
                line.ends_with(&format!(
                    "; the stop did not hold, as {what}: virtio-net failed"
                )),
                "{line}"
            );
            assert!(!line.contains("not checked"), "{line}");
        }
        let faulted = Stop {
            faulted: true,
            bus_mastering: BusMastering::Cleared,
            ..HELD
        }
        .to_string();
        assert!(
            faulted.contains(
                "(of 3 MSI-X interrupts); device fault: a ring's used index ran past the ring; 2 frames queued"
            ),
            "{faulted}"
        );
        assert!(faulted.contains("bus mastering cleared;"), "{faulted}");
    }

    #[test]
    fn no_offer_is_a_failure_whatever_the_stop_found() {
        let none = Stop {
            why: Stopped::NoOffer,
            queued: 4,
            discovers: 4,
            ..HELD
        };
        assert!(none.holds() && !none.not_checked());
        assert_eq!(
            none.to_string(),
            "virtio-net: no DHCP offer came in time; receive thread woken by the NIC's interrupt 2 (of 3 MSI-X interrupts); 4 frames queued, 4 DISCOVERs and 0 REQUESTs, only DHCP true; the card stopped: status 0 read back true, both MSI-X entries masked true, bus mastering left on: virtio-net failed"
        );
    }

    /// The review's ruling 4: a receive thread that did not finish in time is a failure, and its stop is not held to
    /// DHCP alone, as the thread may have gone on past a lease that was QEMU's plan.
    #[test]
    fn a_thread_that_did_not_finish_is_a_failure_after_the_stop() {
        let late = Stop {
            why: Stopped::Unfinished,
            queued: 9,
            discovers: 2,
            requests: 1,
            interrupts: 0,
            wakes: 0,
            ..HELD
        };
        assert!(late.holds() && !late.not_checked());
        assert_eq!(
            late.to_string(),
            "virtio-net: the receive thread did not finish in time; receive thread woken by the NIC's interrupt 0 (of 0 MSI-X interrupts); 9 frames queued, 2 DISCOVERs and 1 REQUESTs, only DHCP false; the card stopped: status 0 read back true, both MSI-X entries masked true, bus mastering left on: virtio-net failed"
        );
        let unmasked = Stop {
            masked: false,
            ..late
        };
        assert!(unmasked.to_string().ends_with(
            "; the stop did not hold, as an MSI-X entry did not read back masked: virtio-net failed"
        ));
    }

    /// N2: the line names no address, mask, router or MAC: it has no field for one, and neither a dotted quad nor a
    /// colon-separated MAC can be written without a '.' or a hex pair after a ':'.
    #[test]
    fn the_line_names_nothing_the_peer_sent() {
        for why in [Stopped::NotQemus, Stopped::NoOffer, Stopped::Unfinished] {
            for faulted in [false, true] {
                let line = format!(
                    "{}",
                    Stop {
                        why,
                        faulted,
                        ..HELD
                    }
                );
                assert!(!line.contains('.'), "{line}");
                let after_colons = line.split(':').skip(1);
                for part in after_colons {
                    let head: alloc::string::String = part.chars().take(2).collect();
                    assert!(!head.chars().all(|c| c.is_ascii_hexdigit()), "{line}");
                }
            }
        }
    }
}
