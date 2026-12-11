//! A modern virtio-net driver bring-up (virtio 1.1; CLAUDE.md §31 driver framework, §54
//! networking). It finds the virtio-net PCI function, discovers its capability structures
//! (`virtio::find_caps`), maps the common/notify/device-config regions, runs the status and
//! feature handshake to `DRIVER_OK`, programs MSI-X so the receive queue's used-buffer
//! interrupts reach a chosen processor (`cpu::NET_VECTOR`), sets up the receive and transmit
//! virtqueues with DMA rings (`virtqueue`), and reads the device MAC. A receive thread on that
//! processor then drives a live datapath over the link — it posts receive buffers, obtains a
//! DHCP lease, and goes on only if the lease is QEMU's own network's plan (`qemunet`, TASKS item
//! 288): then it resolves QEMU's gateway by ARP, pings it and fetches a file from it by TFTP
//! (transmit and receive of real Ethernet/IPv4/UDP frames). Receive is interrupt-driven: for
//! every frame the thread sleeps on a wait queue that only the NIC's interrupt handler wakes.
//!
//! The ring memory is zeroed DMA pages (`dma::DeviceDma`). When the device offers
//! `VIRTIO_F_ACCESS_PLATFORM` its DMA goes through the IOMMU: the driver accepts the feature,
//! attaches the device to a domain of its own and gives it IOVAs (ADR-0007); otherwise the
//! device uses physical addresses (virtio 1.1 §6). x86 DMA is cache-coherent. The MSI-X
//! entries are programmed through `iommu::msi_message` (remappable handles when interrupts
//! are remapped). The device can write its DMA pages at any moment, so no reference ever covers
//! them and a received frame is copied out once, into kernel memory, before anything parses it
//! (the framework's `DmaFrame` accessors).
#![forbid(unsafe_code)]

use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};

use crate::net::{self, Arp, EthFrame, Ipv4, Mac, arp_op, ethertype};
use crate::pci::{self, Address};
use crate::virtio::{self, feature, status};
use crate::virtqueue::{self, Descriptor, F_WRITE, RingMemory};
use intuence_frame::addr::PhysAddr;
use intuence_frame::dma::{DmaFrame, DmaPage};
use intuence_frame::mmio::MmioRegion;
use intuence_frame::sync::SpinLock;

use crate::console::Console;
use crate::dma::DeviceDma;
use crate::qemunet::{self, BusMastering, Dhcp, Sent, Stop, StopSteps, Stopped, WhileRequesting};
use crate::txproof::{self, Transmit};
use crate::wait::WaitQueue;

const VIRTIO_VENDOR: u16 = 0x1AF4;
const Q_RX: u16 = 0;
const Q_TX: u16 = 1;
/// The MAC the boot sets on the device (QEMU `-device virtio-net-pci,mac=…`).
const EXPECTED_MAC: [u8; 6] = [0x52, 0x54, 0x00, 0xAA, 0xBB, 0xCC];
/// The MSI-X table entry the receive queue's interrupts use. Entry 0 is left masked.
const RX_MSIX_ENTRY: u16 = 1;
/// The MSI-X table entry the transmit queue's completion interrupts use.
const TX_MSIX_ENTRY: u16 = 2;
/// virtio's "no MSI-X vector" sentinel.
const NO_VECTOR: u16 = 0xFFFF;

/// The device, its MSI-X table (mapped) and the x2APIC ID its entries target, once set up.
static NET_MSIX: SpinLock<Option<(Address, MmioRegion, u32)>> = SpinLock::new(None);

/// How many MSI-X entries this driver programs: [`RX_MSIX_ENTRY`] and [`TX_MSIX_ENTRY`], which
/// [`msix_routes`] gives once the driver has recorded them.
pub(crate) const MSIX_ROUTES: usize = 2;

/// The messages in the NIC's receive and transmit MSI-X entries, each with the vector and
/// the processor it must reach (for the interrupt-remapping proof); empty before bring-up.
pub(crate) fn msix_routes() -> alloc::vec::Vec<(Address, crate::vtd::MsiMessage, u8, u32)> {
    let Some((at, table, target)) = crate::cpu::without_interrupts(|| *NET_MSIX.lock()) else {
        return alloc::vec::Vec::new();
    };
    let word =
        |entry: u16, w: u64| table.read32((u64::from(entry) * pci::MSIX_ENTRY + 4 * w) as usize);
    [
        (RX_MSIX_ENTRY, crate::cpu::NET_VECTOR),
        (TX_MSIX_ENTRY, crate::cpu::NET_TX_VECTOR),
    ]
    .into_iter()
    .map(|(entry, vector)| {
        let message = crate::vtd::MsiMessage {
            address: u64::from(word(entry, 0)) | u64::from(word(entry, 1)) << 32,
            data: word(entry, 2),
        };
        (at, message, vector, target)
    })
    .collect()
}

/// Counts the virtio-net MSI-X interrupts the device has raised.
static NET_IRQS: AtomicU64 = AtomicU64::new(0);
/// The CPU index the last NIC interrupt arrived on, plus one (0: none yet).
static NET_IRQ_CPU: AtomicU64 = AtomicU64::new(0);
/// The receive thread sleeps here until a used-buffer interrupt wakes it.
static NET_WAIT: WaitQueue = WaitQueue::new();
/// NIC interrupts that found the receive thread asleep and woke it.
static NET_WAKES: AtomicU64 = AtomicU64::new(0);

/// The NIC's interrupt vector (`cpu::NET_VECTOR`), registered at bring-up: records the
/// used-buffer interrupt and wakes the receive thread, which then reads the used ring itself. The
/// processor it records is read under the trap entry's witness (ADR-0020 S3; TASKS item 93).
fn on_interrupt(here: intuence_frame::trap::Here<'_>) -> intuence_frame::irq::Action {
    NET_IRQS.fetch_add(1, Ordering::Relaxed);
    NET_IRQ_CPU.store(
        (crate::cpu::this_cpu(here).index().get() as u64).saturating_add(1),
        Ordering::Relaxed,
    );
    if NET_WAIT.wake_one() {
        NET_WAKES.fetch_add(1, Ordering::Relaxed);
    }
    intuence_frame::irq::Action::Reschedule
}

/// The bytes of the common configuration structure this driver uses: through the 64-bit
/// device-area address at 30h.
const COMMON_CONFIG_LEN: u32 = 56;
/// The bytes of the device configuration it reads: the MAC and the status word.
const DEVICE_CONFIG_LEN: u32 = 8;

// Common-configuration register offsets (virtio 1.1 §4.1.4.3).
mod reg {
    pub(super) const DEVICE_FEATURE_SELECT: usize = 0;
    pub(super) const DEVICE_FEATURE: usize = 4;
    pub(super) const DRIVER_FEATURE_SELECT: usize = 8;
    pub(super) const DRIVER_FEATURE: usize = 12;
    pub(super) const CONFIG_MSIX_VECTOR: usize = 16;
    pub(super) const DEVICE_STATUS: usize = 20;
    pub(super) const QUEUE_SELECT: usize = 22;
    pub(super) const QUEUE_SIZE: usize = 24;
    pub(super) const QUEUE_MSIX_VECTOR: usize = 26;
    pub(super) const QUEUE_ENABLE: usize = 28;
    pub(super) const QUEUE_NOTIFY_OFF: usize = 30;
    pub(super) const QUEUE_DESC: usize = 32;
    pub(super) const QUEUE_DRIVER: usize = 40;
    pub(super) const QUEUE_DEVICE: usize = 48;
}

/// The bytes of one DMA page.
const DMA_PAGE: usize = 4096;

/// One DMA page the device may write at any moment: a ring, or a frame buffer. The kernel
/// touches it only through the framework's volatile accessors, so no Rust reference ever covers
/// device-writable memory. A ring field is one aligned load or store of its own width, so it
/// cannot tear; frame bytes are copied once, into or out of kernel memory. `None` until the
/// page is allocated.
#[derive(Clone, Copy)]
struct DeviceMem {
    frame: Option<DmaFrame>,
}

impl DeviceMem {
    const EMPTY: Self = Self { frame: None };

    /// The page `DeviceDma::page` handed out (kept for ever, so the address stays valid).
    fn of(page: DmaPage) -> Self {
        Self {
            frame: Some(page.frame()),
        }
    }

    /// Copies `out.len()` bytes from offset `at` into `out` with volatile reads; `false` if
    /// they are not all inside the page.
    fn copy_out(self, at: usize, out: &mut [u8]) -> bool {
        self.frame.is_some_and(|f| f.copy_out(at, out))
    }

    /// Copies `bytes` to offset `at` with volatile writes; `false` if they do not fit.
    fn copy_in(self, at: usize, bytes: &[u8]) -> bool {
        self.frame.is_some_and(|f| f.copy_in(at, bytes))
    }
}

impl RingMemory for DeviceMem {
    fn byte_len(&self) -> usize {
        DMA_PAGE
    }
    fn read_u16(&self, at: usize) -> u16 {
        u16::from_le(self.frame.map_or(0, |f| f.read16(at)))
    }
    fn read_u32(&self, at: usize) -> u32 {
        u32::from_le(self.frame.map_or(0, |f| f.read32(at)))
    }
    fn read_u64(&self, at: usize) -> u64 {
        u64::from_le(self.frame.map_or(0, |f| f.read64(at)))
    }
    fn write_u16(&mut self, at: usize, value: u16) {
        if let Some(f) = self.frame {
            f.write16(at, value.to_le());
        }
    }
    fn write_u32(&mut self, at: usize, value: u32) {
        if let Some(f) = self.frame {
            f.write32(at, value.to_le());
        }
    }
    fn write_u64(&mut self, at: usize, value: u64) {
        if let Some(f) = self.frame {
            f.write64(at, value.to_le());
        }
    }
}

/// One set-up virtqueue.
#[derive(Clone, Copy)]
struct Queue {
    size: usize,
    desc: DeviceMem,
    avail: DeviceMem,
    used: DeviceMem,
    notify_off: u16,
}

/// What the receive thread needs from the bring-up, handed over before it is spawned. (It
/// transmits through [`TX`].)
#[derive(Clone, Copy)]
struct Setup {
    notify_base: MmioRegion,
    mul: u32,
    rx: Queue,
    mac: [u8; 6],
    /// How the device reaches memory: the receive buffers are mapped through it.
    dma: DeviceDma,
}
static SETUP: SpinLock<Option<Setup>> = SpinLock::new(None);

/// Transmit descriptors in use. Each has one buffer page allocated at bring-up and kept: a
/// small pool, recycled as the device completes frames.
const N_TX: usize = 4;
/// Gratuitous ARP announcements of the leased address the receive thread sends as one
/// batch: one more than the ring holds, so that a card with nothing else to do leaves the batch
/// to fill it, and the last frame must wait for a completion ([`announce`]).
const ANNOUNCEMENTS: usize = N_TX + 1;
/// The timer ticks the card is left alone before a batch: over 10 ms, and at most 20.
const PAUSE_TICKS: u64 = 2;

/// The transmit ring: descriptors `0..N_TX`, each with a fixed buffer, recycled through a
/// free list as the device reports them completed in the used ring.
struct TxRing {
    q: Queue,
    notify_base: MmioRegion,
    mul: u32,
    /// Each descriptor's buffer: (where the kernel reaches it, bus address).
    bufs: [(DeviceMem, u64); N_TX],
    free: virtqueue::FreeList,
    in_flight: [bool; N_TX],
    /// The used ring is consumed up to here.
    last_used: u16,
    /// The device broke the ring's rules: nothing more is sent or reclaimed.
    fault: bool,
    /// Frames are queued that the device was not told of yet.
    unkicked: bool,
    /// Its frames queued, each DHCP message counted with its frame, under [`TX`]'s lock (TASKS item 291, S3).
    sent: Sent,
    reclaimed: u64,
}
/// The NIC's transmit ring, shared by the boot flow and the receive thread. Locked with
/// interrupts disabled, never across a wait; the TX-completion handler does not take it.
static TX: SpinLock<Option<TxRing>> = SpinLock::new(None);
/// A transmitter sleeps here (for a free descriptor, or to flush) until a TX-completion
/// interrupt wakes it. Separate from [`NET_WAIT`], so a TX completion never wakes the
/// receive thread in place of the receive interrupt.
static TX_WAIT: WaitQueue = WaitQueue::new();
/// Counts the NIC's TX-completion interrupts.
static TX_IRQS: AtomicU64 = AtomicU64::new(0);
/// TX-completion interrupts that found a transmitter asleep and woke it.
static TX_WAKES: AtomicU64 = AtomicU64::new(0);
/// How often a transmit found every descriptor in flight.
static TX_FULL: AtomicU64 = AtomicU64::new(0);
/// How often a transmitter blocked on [`TX_WAIT`].
static TX_SLEPT: AtomicU64 = AtomicU64::new(0);
/// How often a transmitter's wait lasted until its deadline.
static TX_LEFT_WAITING: AtomicU64 = AtomicU64::new(0);
/// Batches [`announce`] queued, and whether one of them showed the wait for a full ring.
static TX_TRIES: AtomicU64 = AtomicU64::new(0);
static TX_WAIT_SHOWN: AtomicBool = AtomicBool::new(false);
/// How often the device claimed more completions than a ring holds.
static DEVICE_FAULTS: AtomicU64 = AtomicU64::new(0);
/// Set by the stop ([`stop_card`]) before it takes the rings and resets the card (TASKS item 288, the
/// review's ruling 4; TASKS item 291). What holds, exactly: a receive that reads it after its wait
/// takes no frame, and one whose read came just before the store may take one frame more, completed
/// by the card before the stop began; no buffer is posted after the take, as both of the receive
/// side's posts, its first and each re-post, publish only while the ring is there, in one hold of
/// [`TX`]'s lock ([`qemunet::post_while_ring`]); and the sends find no ring.
static CARD_STOPPED: AtomicBool = AtomicBool::new(false);

/// The NIC's TX-completion vector (`cpu::NET_TX_VECTOR`), registered at bring-up: counts it
/// and wakes a transmitter waiting for a descriptor, which then reclaims the completions
/// itself.
fn on_tx_interrupt(_: intuence_frame::trap::Here<'_>) -> intuence_frame::irq::Action {
    TX_IRQS.fetch_add(1, Ordering::Relaxed);
    if TX_WAIT.wake_one() {
        TX_WAKES.fetch_add(1, Ordering::Relaxed);
    }
    intuence_frame::irq::Action::Reschedule
}

/// Set by the receive thread once its buffers are posted, just before it sends the first
/// DISCOVER. A thread whose first post found the ring already taken (the stop came first; TASKS item
/// 291, R291-1) posts nothing and leaves it 0, and ends as one that found no setup does. Nothing
/// reads it then: the boot flow read the thread's state before it stopped the card, and returned with
/// the stop's line.
static RX_ARMED: AtomicU64 = AtomicU64::new(0);
/// The receive thread's results. `RX_DONE` is stored last (Release), after the others.
static RX_DONE: AtomicU64 = AtomicU64::new(0);
/// The gateway's MAC, packed big-endian into the low 48 bits (0: unresolved).
static RX_GATEWAY: AtomicU64 = AtomicU64::new(0);
/// The leased address in the low 32 bits, with bit 32 set once a lease is bound (0: none).
static RX_LEASE: AtomicU64 = AtomicU64::new(0);
/// How often the receive thread blocked waiting for a frame.
static RX_BLOCKED: AtomicU64 = AtomicU64::new(0);

/// The device's BARs, each mapped at most once: its structures can share a BAR, and a range
/// of device registers has one owner (`vm::map_mmio`).
struct Bars<'a> {
    dev: &'a crate::pcie::Device,
    mapped: [Option<MmioRegion>; 6],
}

impl<'a> Bars<'a> {
    fn new(dev: &'a crate::pcie::Device) -> Self {
        Self {
            dev,
            mapped: [None; 6],
        }
    }

    /// BAR `index`, mapped.
    fn region(&mut self, index: usize) -> Option<MmioRegion> {
        let bar = self.dev.bars.get(index)?.as_ref()?;
        let slot = self.mapped.get_mut(index)?;
        if slot.is_none() {
            *slot = Some(crate::vm::map_mmio(PhysAddr::new(bar.address), bar.size).ok()?);
        }
        *slot
    }

    /// The structure a capability names, inside its memory BAR and at least `min` bytes long:
    /// the offset and length are the device's, and the driver reads and writes through this
    /// region. It covers the structure's whole `length`.
    fn map_structure(&mut self, loc: virtio::CfgLocation, min: u32) -> Option<MmioRegion> {
        let bar = self.dev.bars.get(usize::from(loc.bar))?.as_ref()?;
        let address = loc.address_in(bar, min)?;
        let region = self.region(usize::from(loc.bar))?;
        region.slice((address - bar.address) as usize, loc.length as usize)
    }
}

/// Sets up queue `q`: a smaller-of device size and 256 ring in three DMA pages (from `dma`),
/// with their bus addresses programmed, its MSI-X `vector` assigned (`NO_VECTOR` for none), and
/// the queue enabled. MSI-X must already be enabled on the function for a real vector to
/// take. `None` if the device offers no queue, one whose size is not a power of two, or a
/// notification register outside its notification structure `notify`.
fn setup_queue(
    common: MmioRegion,
    q: u16,
    vector: u16,
    dma: DeviceDma,
    notify: virtio::CfgLocation,
    mul: u32,
) -> Option<Queue> {
    common.write16(reg::QUEUE_SELECT, q);
    let size = virtqueue::queue_size(common.read16(reg::QUEUE_SIZE), 256)?;
    common.write16(reg::QUEUE_SIZE, size as u16);
    let notify_off = common.read16(reg::QUEUE_NOTIFY_OFF);
    notify.notify_offset(notify_off, mul)?;
    let (d, a, u) = (dma.page()?, dma.page()?, dma.page()?);
    write64(common, reg::QUEUE_DESC, d.bus().raw());
    write64(common, reg::QUEUE_DRIVER, a.bus().raw());
    write64(common, reg::QUEUE_DEVICE, u.bus().raw());
    common.write16(reg::QUEUE_MSIX_VECTOR, vector);
    common.write16(reg::QUEUE_ENABLE, 1);
    Some(Queue {
        size,
        desc: DeviceMem::of(d),
        avail: DeviceMem::of(a),
        used: DeviceMem::of(u),
        notify_off,
    })
}

/// Programs the MSI-X table so entries [`RX_MSIX_ENTRY`] and [`TX_MSIX_ENTRY`] target
/// processor `target` (an x2APIC ID) at `cpu::NET_VECTOR` and `cpu::NET_TX_VECTOR` (every
/// other entry masked), and turns MSI-X on for the function. Returns whether MSI-X is enabled
/// and unmasked. Mirrors the NVMe driver's setup.
fn enable_msix_table(dev: &crate::pcie::Device, bars: &mut Bars<'_>, target: u32) -> bool {
    let Some(msix) = crate::pcie::msix(dev.function.at) else {
        return false;
    };
    if msix.entries <= RX_MSIX_ENTRY.max(TX_MSIX_ENTRY) {
        return false;
    }
    let Some(bar) = dev.bars.get(usize::from(msix.table_bar)).copied().flatten() else {
        return false;
    };
    let table_len = u64::from(msix.entries) * pci::MSIX_ENTRY;
    let Some(table_address) = msix.table_address(&bar) else {
        return false;
    };
    // The table lives inside its BAR, which may also hold virtio structures: one mapping.
    let Some(table) = bars.region(usize::from(msix.table_bar)).and_then(|region| {
        region.slice((table_address - bar.address) as usize, table_len as usize)
    }) else {
        return false;
    };
    let at = dev.function.at;
    let (Ok(rx_message), Ok(tx_message)) = (
        crate::iommu::msi_message(at, target, crate::cpu::NET_VECTOR),
        crate::iommu::msi_message(at, target, crate::cpu::NET_TX_VECTOR),
    ) else {
        return false;
    };
    let entry = |i: u64, word: u64, value: u32| {
        table.write32((i * pci::MSIX_ENTRY + 4 * word) as usize, value);
    };
    for i in 0..u64::from(msix.entries) {
        entry(i, 3, pci::MSIX_MASKED);
    }
    // Receive completions on `NET_VECTOR`, transmit completions on `NET_TX_VECTOR`, both to
    // `target`; every other entry stays masked.
    for (index, message) in [(RX_MSIX_ENTRY, rx_message), (TX_MSIX_ENTRY, tx_message)] {
        let i = u64::from(index);
        entry(i, 0, message.address as u32);
        entry(i, 1, (message.address >> 32) as u32);
        entry(i, 2, message.data);
        entry(i, 3, 0); // unmask
    }
    crate::cpu::without_interrupts(|| {
        *NET_MSIX.lock() = Some((at, table, target));
    });
    let Some(control) = crate::pcie::enable_msix(dev.function.at, &msix) else {
        return false;
    };
    control & pci::MSIX_ENABLE != 0 && control & pci::MSIX_FUNCTION_MASK == 0
}

/// A 64-bit register, as two 32-bit writes, low half first (virtio 1.1 §4.1.3.1).
fn write64(region: MmioRegion, offset: usize, value: u64) {
    region.write32(offset, value as u32);
    region.write32(offset + 4, (value >> 32) as u32);
}

/// Writes the notify address for queue `q`'s notify offset.
fn notify(notify_base: MmioRegion, off: u16, mul: u32, q: u16) {
    fence(Ordering::SeqCst); // the ring writes must be visible before the notification
    notify_base.write16((u64::from(off) * u64::from(mul)) as usize, q);
}

/// How many receive buffers to post.
const N_RX: usize = 8;
/// The size of each receive buffer (a virtio-net header plus a full frame).
const RX_BUF: usize = 2048;

/// Allocates [`N_RX`] device-writable receive buffers and writes their descriptors on the RX queue
/// (descriptor `i` → buffer `i`), returning those buffers. Nothing is made available to the device
/// here: [`post_first`] does that, under [`TX`]'s lock (TASKS item 291, R291-1).
fn prepare_rx(rx: &Queue, dma: DeviceDma) -> Option<[DeviceMem; N_RX]> {
    // The queue's size is the device's: a shorter ring has no descriptor `i` for every buffer.
    if rx.size < N_RX {
        return None;
    }
    let mut pages = [DeviceMem::EMPTY; N_RX];
    let mut desc = rx.desc;
    for (i, slot) in pages.iter_mut().enumerate() {
        let page = dma.page()?;
        *slot = DeviceMem::of(page);
        Descriptor {
            addr: page.bus().raw(),
            len: RX_BUF as u32,
            flags: F_WRITE,
            next: 0,
        }
        .write(&mut desc, i);
    }
    Some(pages)
}

/// The receive thread's first post: makes every buffer [`prepare_rx`] wrote available to the device
/// and notifies it, in one hold of [`TX`]'s lock and only while the ring is there (TASKS item 291,
/// R291-1). False when the stop took the ring first: then nothing is made available and the device
/// is not notified; the pages stay allocated, as all of this driver's do.
fn post_first(s: &Setup) -> bool {
    let mut avail = s.rx.avail;
    let mut post = RxPost {
        avail: &mut avail,
        size: s.rx.size,
        notify_base: s.notify_base,
        notify_off: s.rx.notify_off,
        mul: s.mul,
    };
    qemunet::post_while_ring(&TxLock, &mut post, (0..N_RX).map(|i| i as u16))
}

/// [`TX`]'s lock as the receive side's posts take it: held with interrupts disabled, as every holder
/// of [`TX`] holds it (TASKS item 291, R291-1).
struct TxLock;

impl qemunet::RingLock for TxLock {
    fn hold<R>(&self, f: impl FnOnce(bool) -> R) -> R {
        crate::cpu::without_interrupts(|| {
            let ring = TX.lock();
            f(ring.is_some())
        })
    }
}

/// The receive queue's available ring and its notification, as [`qemunet::post_while_ring`] uses
/// them.
struct RxPost<'a> {
    avail: &'a mut DeviceMem,
    size: usize,
    notify_base: MmioRegion,
    notify_off: u16,
    mul: u32,
}

impl qemunet::RxAvail for RxPost<'_> {
    fn push(&mut self, id: u16) {
        virtqueue::avail_push(self.avail, self.size, id);
    }

    fn notify(&mut self) {
        notify(self.notify_base, self.notify_off, self.mul, Q_RX);
    }
}

impl TxRing {
    /// A ring over `q` with one buffer page, allocated now and kept, for each of its first
    /// [`N_TX`] descriptors.
    fn new(q: Queue, notify_base: MmioRegion, mul: u32, dma: DeviceDma) -> Option<Self> {
        if q.size < N_TX {
            return None;
        }
        let mut bufs = [(DeviceMem::EMPTY, 0); N_TX];
        for buf in &mut bufs {
            let page = dma.page()?;
            *buf = (DeviceMem::of(page), page.bus().raw());
        }
        Some(Self {
            q,
            notify_base,
            mul,
            bufs,
            free: virtqueue::FreeList::new(N_TX),
            in_flight: [false; N_TX],
            last_used: 0,
            fault: false,
            unkicked: false,
            sent: Sent::default(),
            reclaimed: 0,
        })
    }

    /// Whether the device has completed frames that are not reclaimed yet.
    fn completion_pending(&self) -> bool {
        virtqueue::used_idx(&self.q.used) != self.last_used
    }

    /// Returns completed frames' descriptors to the free list: at most a ring's worth per
    /// call, however the device moves its index, since this runs with interrupts off. The
    /// device reports the ids: one out of range or not in flight is consumed but never freed
    /// (so never twice). An index that claims more than the ring holds is a device fault, and
    /// the ring is finished.
    fn reclaim(&mut self) {
        if self.fault {
            return;
        }
        let reaped = virtqueue::reap(
            &self.q.used,
            self.q.size,
            &mut self.last_used,
            |id, _len| {
                if let Some(busy) = self.in_flight.get_mut(id as usize)
                    && *busy
                {
                    *busy = false;
                    self.free.free(id as u16);
                    self.reclaimed += 1;
                }
            },
        );
        if reaped.is_err() {
            self.fault = true;
            DEVICE_FAULTS.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Tells the device that frames are available (the TX queue's notify register).
    fn kick(&mut self) {
        self.unkicked = false;
        notify(self.notify_base, self.q.notify_off, self.mul, Q_TX);
    }

    /// Kicks the device if frames are queued that it was not told of.
    fn kick_queued(&mut self) {
        if self.unkicked {
            self.kick();
        }
    }

    /// Copies `frame` behind a virtio-net header into a free descriptor's buffer and makes
    /// it available to the device, kicking the device when `kick` (a batch kicks once, at
    /// its end or when the ring is full). `false` when every descriptor is in flight. A frame queued
    /// is counted in [`TxRing::sent`], as the DHCP message `dhcp` if it is one, in the same step.
    fn enqueue(&mut self, frame: &[u8], kick: bool, dhcp: Option<Dhcp>) -> bool {
        let Some(id) = self.free.alloc() else {
            return false;
        };
        let i = usize::from(id);
        let Some(&(buffer, bus)) = self.bufs.get(i) else {
            self.free.free(id); // cannot happen: the free list holds only 0..N_TX
            return false;
        };
        // The descriptor is free, so the device is done with this buffer.
        let hdr = virtio::NetHeader::plain().encode();
        let total = hdr.len() + frame.len();
        if !(buffer.copy_in(0, &hdr) && buffer.copy_in(hdr.len(), frame)) {
            self.free.free(id); // cannot happen: `transmit_with` checked the frame fits
            return false;
        }
        Descriptor {
            addr: bus,
            len: total as u32,
            flags: 0,
            next: 0,
        }
        .write(&mut self.q.desc, i);
        if let Some(busy) = self.in_flight.get_mut(i) {
            *busy = true;
        }
        virtqueue::avail_push(&mut self.q.avail, self.q.size, id);
        self.sent.queued(dhcp);
        if kick {
            self.kick();
        } else {
            self.unkicked = true;
        }
        true
    }
}

/// The condition a transmitter sleeps on: true once the device has completed frames that
/// are not reclaimed yet; otherwise it kicks the device (so frames queued without a kick
/// get sent) and returns false. It runs inside [`WaitQueue::wait_until`] with interrupts
/// disabled, before the sleeper registers, and the TX-completion interrupt is routed to the
/// sender's processor: so the completion's interrupt can arrive only after the sender is
/// registered, and cannot be missed.
fn tx_kick_then_pending() -> bool {
    TX.lock().as_mut().is_some_and(|ring| {
        if ring.completion_pending() {
            return true;
        }
        ring.kick();
        false
    })
}

/// Sleeps on [`TX_WAIT`] until a TX completion is pending (see [`tx_kick_then_pending`]);
/// `false` once `deadline` (monotonic nanoseconds) has passed. Checked first as well as inside
/// the wait, so a device that always reports another completion cannot hold a transmitter past
/// it. A wait that ended only with its deadline is counted: that sender was left waiting. If the
/// interrupt never woke it, it finds the completion then, and the wait itself says nothing.
fn tx_sleep_for_completion(deadline: u64) -> bool {
    let in_time = || crate::time::monotonic_nanos() < deadline;
    let pending = in_time()
        && TX_WAIT
            .wait_until_deadline(tx_kick_then_pending, deadline)
            .inspect(|&blocked| {
                TX_SLEPT.fetch_add(blocked, Ordering::Relaxed);
            })
            .is_ok();
    if !(pending && in_time()) {
        TX_LEFT_WAITING.fetch_add(1, Ordering::Relaxed);
    }
    pending
}

/// Transmits `frame` (a complete Ethernet frame) through the TX ring, kicking the device now
/// when `kick`, or leaving it queued for a later kick (a batch). It reclaims completed
/// descriptors first, and while every descriptor is in flight sleeps on [`TX_WAIT`] until
/// the NIC's TX-completion interrupt reports one done (a kernel thread sleeps; the boot flow
/// yields), for at most [`REPLY_TIMEOUT_NS`]. Returns whether the frame was queued.
fn transmit_with(frame: &[u8], kick: bool) -> bool {
    transmit_counted(frame, kick, None)
}

/// [`transmit_with`], counting the frame as the DHCP message `dhcp` if it is one, in the same hold of
/// [`TX`]'s lock that queues it (TASKS item 291, S3).
fn transmit_counted(frame: &[u8], kick: bool, dhcp: Option<Dhcp>) -> bool {
    if virtio::NET_HDR_LEN + frame.len() > DMA_PAGE {
        return false;
    }
    let deadline = reply_deadline();
    loop {
        let queued = crate::cpu::without_interrupts(|| {
            let mut ring = TX.lock();
            let ring = ring.as_mut()?;
            ring.reclaim();
            (!ring.fault).then(|| ring.enqueue(frame, kick, dhcp))
        });
        match queued {
            None => return false,
            Some(true) => return true,
            Some(false) => {
                TX_FULL.fetch_add(1, Ordering::Relaxed);
                if !tx_sleep_for_completion(deadline) {
                    return false;
                }
            }
        }
    }
}

/// Transmits `frame` and kicks the device at once.
fn transmit(frame: &[u8]) -> bool {
    transmit_with(frame, true)
}

/// Kicks the device and sleeps on [`TX_WAIT`] until every queued frame has completed and
/// its descriptor is back in the pool, or [`REPLY_TIMEOUT_NS`] has passed (or the device has
/// faulted): what is still in flight then shows in the TX report.
fn tx_flush() {
    let deadline = reply_deadline();
    loop {
        let idle = crate::cpu::without_interrupts(|| {
            TX.lock().as_mut().is_none_or(|ring| {
                ring.reclaim();
                ring.fault || ring.free.available() == N_TX
            })
        });
        if idle || !tx_sleep_for_completion(deadline) {
            return;
        }
    }
}

/// Announces the leased address `ip` with gratuitous ARPs (back to back here, not RFC 5227's
/// two-second spacing; nothing answers them), as a batch queued without kicking the device and one
/// frame larger than the ring. A card that has nothing to do takes none of it until the last
/// frame's sender finds the ring full, kicks the card and sleeps until the TX-completion interrupt
/// frees a descriptor, which is then used again.
///
/// A card may still be awake from the last kick, and then take the frames as they come: QEMU's runs
/// in a thread of its own. So each batch starts with every earlier frame taken back and the card
/// left alone for [`PAUSE_TICKS`], and a batch that did not show the wait is followed by another, at
/// most [`txproof::TRIES`] in all (ADR-0013 Amendment 4, owner item 464). It ends as soon as a
/// sender was left waiting, which fails the proof. Only this thread sends by now, so the counts it
/// compares are its own.
fn announce(mac: Mac, ip: Ipv4) {
    let counts = || [&TX_FULL, &TX_SLEPT, &TX_WAKES].map(|count| count.load(Ordering::Relaxed));
    for _ in 0..txproof::TRIES {
        tx_flush();
        if TX_LEFT_WAITING.load(Ordering::Relaxed) != 0 {
            return;
        }
        crate::sched::sleep(PAUSE_TICKS);
        let before = counts();
        if !(0..ANNOUNCEMENTS).all(|_| send_arp(mac, ip, ip, false)) {
            return;
        }
        TX_TRIES.fetch_add(1, Ordering::Relaxed);
        if counts().iter().zip(before).all(|(now, then)| *now > then) {
            TX_WAIT_SHOWN.store(true, Ordering::Relaxed);
            return;
        }
    }
}

/// The receive ring: buffers `0..N_RX` (kept DMA pages, written by [`prepare_rx`] and posted once
/// by [`post_first`]) that the device fills, recycled one at a time — the buffer holding the frame
/// [`RxRing::recv`] returned goes back to the device at the next `recv`, so the ring never runs dry.
struct RxRing {
    q: Queue,
    pages: [DeviceMem; N_RX],
    notify_base: MmioRegion,
    mul: u32,
    /// The used ring is consumed up to here.
    last_used: u16,
    /// Each buffer is the device's to fill (posted) or the driver's (returned, not yet
    /// re-posted): a device-reported id that is not posted is refused, never re-posted twice.
    posted: [bool; N_RX],
    /// The buffer holding the frame the last `recv` returned.
    held: Option<u16>,
    /// Where each received frame is copied, once, for everything after `recv` to parse: the
    /// device cannot write here.
    frame: [u8; RX_BUF],
    /// The device broke the ring's rules: nothing more is read from it.
    fault: bool,
    /// The card's own MAC: a frame addressed neither to it nor to broadcast is dropped once its Ethernet header is
    /// read (TASKS item 288, R3).
    mac: Mac,
    /// Set when the DHCP exchange binds, its ACK matched: until then a frame that is not IPv4 is dropped once its
    /// Ethernet header is read, so ARP's replies are taken only after it (`qemunet::read_past_header`; the review's
    /// ruling 5).
    bound: bool,
    received: u64,
    recycled: u64,
}

impl RxRing {
    /// The ring over `q` whose buffers `prepare_rx` wrote at `pages` and `post_first` posted, for the
    /// card whose MAC is `mac`.
    fn new(
        q: Queue,
        pages: [DeviceMem; N_RX],
        notify_base: MmioRegion,
        mul: u32,
        mac: Mac,
    ) -> Self {
        Self {
            q,
            pages,
            notify_base,
            mul,
            mac,
            bound: false,
            last_used: 0,
            posted: [true; N_RX],
            held: None,
            frame: [0; RX_BUF],
            fault: false,
            received: 0,
            recycled: 0,
        }
    }

    /// Hands the previous frame's buffer back to the device, then sleeps until the next
    /// received frame, copies it once into kernel memory and returns its Ethernet bytes (the
    /// virtio-net header stripped), or `None` by `deadline` (monotonic nanoseconds), whether
    /// nothing came or the device keeps reporting frames, and from then on if the device
    /// breaks the ring's rules or the card was stopped ([`CARD_STOPPED`]). The slice is valid
    /// until the next `recv` (the borrow of `self` enforces it). An empty slice means a frame the
    /// caller should skip: a malformed completion, or one of which only the Ethernet header was
    /// read, because it is addressed neither to the card nor to broadcast, or because it is not
    /// IPv4 and the DHCP exchange has not bound (TASKS item 288, R3 and the review's ruling 5). The
    /// header is copied out of device memory once, and the rest of the frame after it.
    ///
    /// The running kernel thread blocks on [`NET_WAIT`]; the NIC's used-buffer interrupt
    /// (`on_interrupt`) wakes it as a frame arrives, and the deadline is only a backstop for
    /// a frame that never comes (a timer wake-up, within one 10 ms tick of it). The condition
    /// reads the used ring itself, so a frame that arrived before the thread registered is
    /// seen at once and no wake-up is lost.
    ///
    /// A frame queued without a kick goes out from inside the condition, which kicks the
    /// transmit queue whenever frames are queued unkicked, whether or not a frame has arrived,
    /// so a stream of frames that are dropped cannot hold them back (the review's ruling 3). It
    /// runs with interrupts disabled and under the wait queue's lock, before the thread
    /// registers, and the receive interrupt is routed to this thread's processor. So the
    /// interrupt of the reply to that frame comes only once the thread is registered, and wakes
    /// it: the first DHCP OFFER's does on every boot, as the boot flow's ARP request's did before
    /// TASKS item 288. The condition takes [`TX`]'s lock inside [`NET_WAIT`]'s; nothing takes
    /// them the other way.
    fn recv(&mut self, deadline: u64) -> Option<&[u8]> {
        if self.fault || CARD_STOPPED.load(Ordering::Acquire) {
            return None;
        }
        if let Some(id) = self.held.take() {
            // Its descriptor still describes the same page, so publishing the id is enough. Posted
            // only while [`TX`] still holds a ring, in one hold of its lock, as the first post is
            // ([`qemunet::post_while_ring`]): the stop takes the ring under that lock after it sets
            // [`CARD_STOPPED`], so a buffer is posted before the take, and so before the card is
            // reset, or not at all (TASKS item 291, S1 and R291-1). `posted` is this thread's own.
            let mut post = RxPost {
                avail: &mut self.q.avail,
                size: self.q.size,
                notify_base: self.notify_base,
                notify_off: self.q.notify_off,
                mul: self.mul,
            };
            if !qemunet::post_while_ring(&TxLock, &mut post, [id]) {
                self.held = Some(id);
                return None;
            }
            if let Some(posted) = self.posted.get_mut(usize::from(id)) {
                *posted = true;
            }
            self.recycled += 1;
        }
        // Checked first as well as inside the wait: otherwise a device whose index always
        // shows another frame would keep a caller looping past its deadline.
        if crate::time::monotonic_nanos() >= deadline {
            return None;
        }
        let (used, last) = (self.q.used, self.last_used);
        let arrived_or_kick = || {
            if let Some(ring) = TX.lock().as_mut() {
                ring.kick_queued();
            }
            virtqueue::used_idx(&used) != last
        };
        let blocked = NET_WAIT
            .wait_until_deadline(arrived_or_kick, deadline)
            .ok()?;
        RX_BLOCKED.fetch_add(blocked, Ordering::Relaxed);
        // Read again after the wait (TASKS item 291, S2): a receive that wakes after the stop takes
        // no frame. One whose read came just before the stop's store may still take one frame, which
        // the card completed before the stop began; its buffer is then held, never posted after the
        // take.
        if CARD_STOPPED.load(Ordering::Acquire) {
            return None;
        }
        // The index moved, so a conforming device is now between 1 and a ring's worth ahead.
        if !matches!(
            virtqueue::used_advance(virtqueue::used_idx(&used), last, self.q.size),
            Ok(1..)
        ) {
            self.fault = true;
            DEVICE_FAULTS.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        fence(Ordering::SeqCst);
        let slot = usize::from(self.last_used) % self.q.size;
        let (id, len) = virtqueue::used_elem(&used, slot);
        self.last_used = self.last_used.wrapping_add(1);
        self.received += 1;
        let (i, len) = (id as usize, len as usize);
        let (Some(posted), Some(&buffer)) = (self.posted.get_mut(i), self.pages.get(i)) else {
            return Some(&[]); // an id we never posted: nothing to read or recycle
        };
        if !*posted {
            return Some(&[]); // a buffer the device already returned: refuse it
        }
        *posted = false;
        self.held = Some(id as u16);
        // A frame too short for an Ethernet header is skipped like any malformed one.
        if !(virtio::NET_HDR_LEN + net::ETH_HEADER..=RX_BUF).contains(&len) {
            return Some(&[]);
        }
        // R3 and the review's ruling 5: the header first, copied once into the frame's place and
        // judged there, and nothing more of a frame the proof does not read.
        let frame = self.frame.get_mut(..len - virtio::NET_HDR_LEN)?;
        // Never short: the length was checked above.
        let Some((header, rest)) = frame.split_at_mut_checked(net::ETH_HEADER) else {
            return Some(&[]);
        };
        if !(buffer.copy_out(virtio::NET_HDR_LEN, header)
            && qemunet::read_past_header(header, self.mac, self.bound))
        {
            return Some(&[]);
        }
        buffer
            .copy_out(virtio::NET_HDR_LEN + net::ETH_HEADER, rest)
            .then_some(&*frame)
    }
}

/// Builds a broadcast Ethernet frame into `out` and returns its length.
fn build_frame(
    out: &mut [u8],
    dst: Mac,
    our_mac: Mac,
    ethertype: u16,
    payload: &[u8],
) -> Option<usize> {
    EthFrame::write_header(dst, our_mac, ethertype, out)?;
    let end = net::ETH_HEADER + payload.len();
    out.get_mut(net::ETH_HEADER..end)?.copy_from_slice(payload);
    Some(end)
}

/// Queues a DHCP message (broadcast), wrapped in UDP (68 → 67), IPv4 and Ethernet, without a kick:
/// the wait for its reply sends it ([`RxRing::recv`]). Counted as `kind` with its frame, under the ring's lock
/// (TASKS item 291, S3).
fn transmit_dhcp(our_mac: Mac, dhcp: &[u8], damage: bool, kind: Dhcp) -> bool {
    let any = Ipv4([0, 0, 0, 0]);
    let bcast = Ipv4([255, 255, 255, 255]);
    let mut udp = [0u8; 640];
    let Some(un) = net::Udp::write(
        any,
        bcast,
        crate::dhcp::CLIENT_PORT,
        crate::dhcp::SERVER_PORT,
        dhcp,
        &mut udp,
    ) else {
        return false;
    };
    if damage {
        // A deliberately corrupted UDP checksum: the server must discard the datagram.
        udp[7] ^= 0xFF;
    }
    let mut ip = [0u8; 680];
    let Some(ipn) =
        net::Ipv4Packet::write(any, bcast, net::protocol::UDP, 64, 0, &udp[..un], &mut ip)
    else {
        return false;
    };
    let mut frame = [0u8; 720];
    let Some(fl) = build_frame(
        &mut frame,
        Mac::BROADCAST,
        our_mac,
        ethertype::IPV4,
        &ip[..ipn],
    ) else {
        return false;
    };
    transmit_counted(&frame[..fl], false, Some(kind))
}

/// QEMU's user-networking gateway, the address the datapath resolves by ARP once the lease is
/// QEMU's plan, and the only one it sends to by unicast (TASKS item 288, R1).
const GATEWAY: Ipv4 = qemunet::GATEWAY;

/// The ARP request (operation 1) from `sender_ip` for `target_ip`.
fn arp_request(our_mac: Mac, sender_ip: Ipv4, target_ip: Ipv4) -> Arp {
    Arp {
        operation: arp_op::REQUEST,
        sender_mac: our_mac,
        sender_ip,
        target_mac: Mac([0; 6]),
        target_ip,
    }
}

/// Transmits an ARP request (a broadcast Ethernet frame) asking for `target_ip`, from
/// `sender_ip`, kicking the device at once when `kick` (else it joins a batch). With both
/// addresses equal it is a gratuitous announcement (RFC 5227 §2.3).
fn send_arp(our_mac: Mac, sender_ip: Ipv4, target_ip: Ipv4, kick: bool) -> bool {
    let mut req = [0u8; net::ARP_LEN];
    if arp_request(our_mac, sender_ip, target_ip)
        .write(&mut req)
        .is_none()
    {
        return false;
    }
    let mut frame = [0u8; net::ETH_HEADER + net::ARP_LEN];
    let Some(fl) = build_frame(&mut frame, Mac::BROADCAST, our_mac, ethertype::ARP, &req) else {
        return false;
    };
    transmit_with(&frame[..fl], kick)
}

/// Sleeps for received frames until the reply to `request` arrives, however many others
/// come first, or its deadline passes; returns the MAC it gives. `Arp::answer_in` checks the
/// reply against the request.
fn await_arp_reply(rx: &mut RxRing, request: &Arp) -> Option<Mac> {
    let deadline = reply_deadline();
    loop {
        let Some(eth) = rx.recv(deadline) else {
            timed_out(waiting::ARP, 0);
            return None;
        };
        if let Some(mac) = request.answer_in(eth) {
            return Some(mac);
        }
    }
}

/// The identifier our echo requests carry ("OR").
const PING_ID: u16 = 0x4F52;
/// Echo requests the receive thread sends the gateway once it holds a lease.
const PINGS: u16 = 4;

/// Echo replies received that matched their request, and their round trips in TSC cycles.
static PING_REPLIES: AtomicU64 = AtomicU64::new(0);
static PING_MIN: AtomicU64 = AtomicU64::new(u64::MAX);
static PING_MAX: AtomicU64 = AtomicU64::new(0);
static PING_TOTAL: AtomicU64 = AtomicU64::new(0);

/// The data echo request `sequence` carries: 32 bytes that differ per request.
fn ping_data(sequence: u16) -> [u8; 32] {
    let mut data = [0u8; 32];
    for (i, b) in data.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(7) ^ (sequence as u8);
    }
    data
}

/// Transmits an ICMP echo request from `src` to `dst`, unicast to `dst_mac`.
fn send_ping(our_mac: Mac, dst_mac: Mac, src: Ipv4, dst: Ipv4, sequence: u16) -> bool {
    let data = ping_data(sequence);
    let mut icmp = [0u8; net::ICMP_HEADER + 32];
    let Some(il) = net::IcmpEcho::write(
        net::icmp_type::ECHO_REQUEST,
        PING_ID,
        sequence,
        &data,
        &mut icmp,
    ) else {
        return false;
    };
    let mut ip = [0u8; net::IPV4_HEADER + net::ICMP_HEADER + 32];
    let Some(ipl) = net::Ipv4Packet::write(
        src,
        dst,
        net::protocol::ICMP,
        64,
        sequence,
        &icmp[..il],
        &mut ip,
    ) else {
        return false;
    };
    let mut frame = [0u8; net::ETH_HEADER + net::IPV4_HEADER + net::ICMP_HEADER + 32];
    let Some(fl) = build_frame(&mut frame, dst_mac, our_mac, ethertype::IPV4, &ip[..ipl]) else {
        return false;
    };
    transmit(&frame[..fl])
}

/// Sleeps for received frames until the echo reply to request `sequence` arrives from
/// `from` to `to`, however many others come first, or its deadline passes. The reply must
/// carry our identifier, the sequence and the request's data, with valid IPv4 and ICMP
/// checksums.
fn await_echo_reply(rx: &mut RxRing, from: Ipv4, to: Ipv4, sequence: u16) -> bool {
    let data = ping_data(sequence);
    let deadline = reply_deadline();
    loop {
        let Some(eth) = rx.recv(deadline) else {
            timed_out(waiting::ECHO, u64::from(sequence));
            return false;
        };
        if qemunet::echo_reply_in(eth, (from, to), (PING_ID, sequence), &data) {
            return true;
        }
    }
}

/// Pings the gateway [`PINGS`] times from the leased address `ours`, unicast to the MAC the
/// ARP exchange resolved, sleeping on the receive interrupt for each reply, and records the
/// replies that matched and their round-trip times.
fn ping_gateway(rx: &mut RxRing, our_mac: Mac, gateway_mac: Mac, ours: Ipv4) {
    for sequence in 1..=PINGS {
        let start = crate::cpu::rdtsc();
        if !(send_ping(our_mac, gateway_mac, ours, GATEWAY, sequence)
            && await_echo_reply(rx, GATEWAY, ours, sequence))
        {
            // No reply (the wait timed out, or nothing matched): stop pinging a gateway that
            // is not answering, and let the datapath go on.
            break;
        }
        let rtt = crate::cpu::rdtsc().wrapping_sub(start);
        PING_REPLIES.fetch_add(1, Ordering::Relaxed);
        PING_MIN.fetch_min(rtt, Ordering::Relaxed);
        PING_MAX.fetch_max(rtt, Ordering::Relaxed);
        PING_TOTAL.fetch_add(rtt, Ordering::Relaxed);
    }
}

/// The file fetched over TFTP: `xtask` points slirp's built-in TFTP server (`tftp=`) at
/// `framekernel/assets`, the directory the kernel's own initramfs image comes from.
const TFTP_FILE: &str = "initramfs.tar";
/// The largest file the fetch accepts.
const TFTP_LIMIT: usize = 64 * 1024;
/// How long the reader waits for each packet before retransmitting what it sent last, and
/// how many attempts it makes before giving up: together the 2 s budget of any other reply.
const TFTP_ATTEMPT_NS: u64 = 500_000_000;
const TFTP_ATTEMPTS: u32 = 4;
/// The whole transfer's budget: far more than the largest file needs, and short of the boot
/// flow's 10 s wait, so a server that keeps a transfer alive with repeats still ends it.
const TFTP_TRANSFER_NS: u64 = 8_000_000_000;
/// The boot proof drops the first read request on purpose — it goes out with a corrupted UDP
/// checksum, which the server discards — so the reader's timeout-and-retransmit path runs on
/// every boot, and the file must still arrive whole.
const TFTP_INJECT_LOST_REQUEST: bool = true;
/// Packets the reader retransmitted after a timeout.
static TFTP_RETRANSMITS: AtomicU64 = AtomicU64::new(0);

/// The fetch's results: bytes and blocks accepted, whether it completed and matched the
/// embedded image (1), and the server's error code plus one (0: none).
static TFTP_BYTES: AtomicU64 = AtomicU64::new(0);
static TFTP_BLOCKS: AtomicU64 = AtomicU64::new(0);
static TFTP_COMPLETE: AtomicU64 = AtomicU64::new(0);
static TFTP_IDENTICAL: AtomicU64 = AtomicU64::new(0);
static TFTP_ERROR: AtomicU64 = AtomicU64::new(0);
/// Frames the receive ring delivered and buffers it handed back, as the thread finished.
static RX_FRAMES: AtomicU64 = AtomicU64::new(0);
static RX_RECYCLED: AtomicU64 = AtomicU64::new(0);
/// The file the TFTP fetch completed, handed to the boot flow, which unpacks it.
static FETCHED: SpinLock<Option<alloc::vec::Vec<u8>>> = SpinLock::new(None);

/// How long the receive thread waits for each expected reply before giving up on it. A
/// reply normally takes well under a millisecond (QEMU TCG), so this only ends a wait for
/// a reply that is not coming — quickly, and saying which.
const REPLY_TIMEOUT_NS: u64 = 2_000_000_000;

/// What the receive thread was waiting for when a wait timed out, or why it stopped short of
/// a wait: the step in the high half, a detail (an echo sequence, a TFTP block) in the low
/// half; 0 when neither happened. The first one wins.
static TIMED_OUT: AtomicU64 = AtomicU64::new(0);

/// The steps whose replies the receive thread waits for.
mod waiting {
    pub(super) const ARP: u64 = 1;
    pub(super) const DHCP: u64 = 2;
    pub(super) const ECHO: u64 = 3;
    pub(super) const TFTP: u64 = 4;
    /// Not a wait: no random value for a transaction ID or port (the kernel has no generator,
    /// ADR-0016 R8).
    pub(super) const NO_RANDOM: u64 = 5;
    /// Not a wait: the DHCP server refused every restart.
    pub(super) const DHCP_REFUSED: u64 = 6;
}

/// How long the DHCP exchange waits for each reply before retransmitting its last message,
/// and how many attempts it makes before giving up: together the 2 s budget of any other
/// reply. (RFC 2131 §4.1 asks for randomized exponential backoff from 4 s; a fixed short
/// attempt suits a boot-time proof on an emulated link.)
const DHCP_ATTEMPT_NS: u64 = 500_000_000;
const DHCP_ATTEMPTS: u32 = 4;
/// The boot proof drops the first DISCOVER on purpose — it goes out with a corrupted UDP
/// checksum, which the server discards — so the exchange's retransmit path runs on every
/// boot, and the lease must still be bound.
const DHCP_INJECT_LOST_DISCOVER: bool = true;
/// DHCP messages retransmitted after a timeout.
static DHCP_RETRANSMITS: AtomicU64 = AtomicU64::new(0);
/// How the DHCP exchange ended ([`Exchange::code`]), stored by the receive thread before `RX_DONE`.
static RX_EXCHANGE: AtomicU64 = AtomicU64::new(0);

/// The deadline for a reply awaited from now.
fn reply_deadline() -> u64 {
    crate::time::monotonic_nanos().saturating_add(REPLY_TIMEOUT_NS)
}

/// Records why the receive thread stopped waiting for `step` (with `detail`), unless an
/// earlier one did.
fn timed_out(step: u64, detail: u64) {
    let _ = TIMED_OUT.compare_exchange(
        0,
        (step << 32) | (detail & 0xFFFF_FFFF),
        Ordering::Relaxed,
        Ordering::Relaxed,
    );
}

/// The note a report line carries when the wait for `step` timed out (else empty).
fn timeout_note(step: u64) -> alloc::string::String {
    let t = TIMED_OUT.load(Ordering::Relaxed);
    if t >> 32 != step {
        return alloc::string::String::new();
    }
    let detail = t & 0xFFFF_FFFF;
    let what = match step {
        waiting::ARP => alloc::string::String::from("the gateway's ARP reply"),
        waiting::DHCP => {
            return alloc::format!(
                "; timed out after {DHCP_ATTEMPTS} attempts of {} ms waiting for a DHCP reply",
                DHCP_ATTEMPT_NS / 1_000_000
            );
        }
        waiting::ECHO => alloc::format!("the reply to echo request {detail}"),
        waiting::NO_RANDOM => {
            return alloc::string::String::from("; no random value for a transaction ID or port");
        }
        waiting::DHCP_REFUSED => {
            return alloc::format!(
                "; the DHCP server refused the lease through {} restarts",
                crate::dhcp::MAX_RESTARTS
            );
        }
        _ => {
            return alloc::format!(
                "; timed out after {TFTP_ATTEMPTS} attempts of {} ms waiting for TFTP block {detail}",
                TFTP_ATTEMPT_NS / 1_000_000
            );
        }
    };
    alloc::format!(
        "; timed out after {} ms waiting for {what}",
        REPLY_TIMEOUT_NS / 1_000_000
    )
}

/// Transmits a UDP datagram from `src`:`sport` to `dst`:`dport` (with its checksum), unicast
/// to `dst_mac`; with `damage`, its checksum is corrupted on purpose (a loss injected for a
/// proof).
fn send_udp(
    our_mac: Mac,
    dst_mac: Mac,
    (src, sport): (Ipv4, u16),
    (dst, dport): (Ipv4, u16),
    payload: &[u8],
    damage: bool,
) -> bool {
    let mut udp = [0u8; net::UDP_HEADER + 600];
    let Some(un) = net::Udp::write(src, dst, sport, dport, payload, &mut udp) else {
        return false;
    };
    if damage {
        // A deliberately corrupted UDP checksum: the receiver must discard the datagram.
        udp[7] ^= 0xFF;
    }
    let mut ip = [0u8; net::IPV4_HEADER + net::UDP_HEADER + 600];
    let Some(ipn) =
        net::Ipv4Packet::write(src, dst, net::protocol::UDP, 64, 0, &udp[..un], &mut ip)
    else {
        return false;
    };
    let mut frame = [0u8; net::ETH_HEADER + net::IPV4_HEADER + net::UDP_HEADER + 600];
    let Some(fl) = build_frame(&mut frame, dst_mac, our_mac, ethertype::IPV4, &ip[..ipn]) else {
        return false;
    };
    transmit(&frame[..fl])
}

/// Sleeps for received frames until a UDP datagram from `from` to `to`:`port` arrives,
/// however many others come first, copies its payload into `out` and returns its source port
/// and length; `None` once `deadline` (monotonic nanoseconds) passes. The IPv4 header
/// checksum and the UDP checksum are verified; a datagram whose payload does not fit `out`
/// is skipped.
fn await_udp(
    rx: &mut RxRing,
    (from, to, port): (Ipv4, Ipv4, u16),
    out: &mut [u8],
    deadline: u64,
) -> Option<(u16, usize)> {
    loop {
        let eth = rx.recv(deadline)?;
        if let Some(udp) = qemunet::udp_in(eth, (from, to, port))
            && let Some(dst) = out.get_mut(..udp.payload.len())
        {
            dst.copy_from_slice(udp.payload);
            return Some((udp.src_port, udp.payload.len()));
        }
    }
}

/// Fetches [`TFTP_FILE`] from the TFTP server on the gateway (`tftp::Download` drives the
/// protocol): a read request to port 69 from the leased address and a random client port,
/// then each DATA block acknowledged to the port the server answers from, until the short
/// final block — the thread sleeping on the receive interrupt for every block. Records the
/// outcome and whether the file matches the image built into the kernel; only then is it
/// handed on to be unpacked.
fn fetch_tftp(rx: &mut RxRing, our_mac: Mac, server_mac: Mac, ours: Ipv4) {
    use crate::tftp;

    let mut request = [0u8; 64];
    let Some(n) = tftp::read_request(TFTP_FILE, &mut request) else {
        return;
    };
    let Ok(random) = intuence_frame::random::next_u64() else {
        timed_out(waiting::NO_RANDOM, 0);
        return;
    };
    let client_port = tftp::client_port(random);
    let ours_port = (ours, client_port);
    // What was sent last and to which port: retransmitted when nothing comes back in time
    // (RFC 1350: the side waiting for a packet times out and retransmits its last one).
    let (mut last, mut last_len, mut last_port) = (request, n, tftp::PORT);
    if !send_udp(
        our_mac,
        server_mac,
        ours_port,
        (GATEWAY, last_port),
        &last[..last_len],
        TFTP_INJECT_LOST_REQUEST,
    ) {
        return;
    }
    let mut download = tftp::Download::new(TFTP_LIMIT);
    let mut server_port = None;
    let mut packet = [0u8; 4 + tftp::BLOCK];
    let attempt = || crate::time::monotonic_nanos().saturating_add(TFTP_ATTEMPT_NS);
    let transfer = crate::time::monotonic_nanos().saturating_add(TFTP_TRANSFER_NS);
    // A packet that gets an answer (new data, or a repeat of a block, which must be acknowledged
    // again) buys a new attempt; anything else (a stray, a packet from the wrong port) only uses
    // up the current one. The whole transfer is bounded by `TFTP_TRANSFER_NS` either way.
    let (mut deadline, mut misses) = (attempt(), 0);
    while crate::time::monotonic_nanos() < transfer {
        let Some((port, len)) = await_udp(rx, (GATEWAY, ours, client_port), &mut packet, deadline)
        else {
            misses += 1;
            if misses >= TFTP_ATTEMPTS {
                timed_out(waiting::TFTP, u64::from(download.blocks()) + 1);
                break;
            }
            TFTP_RETRANSMITS.fetch_add(1, Ordering::Relaxed);
            send_udp(
                our_mac,
                server_mac,
                ours_port,
                (GATEWAY, last_port),
                &last[..last_len],
                false,
            );
            deadline = attempt();
            continue;
        };
        // The transfer continues with the port the server first answered from (its TID).
        if *server_port.get_or_insert(port) != port {
            continue;
        }
        match download.on_packet(&packet[..len]) {
            tftp::Step::Ack {
                block,
                last: final_block,
            } => {
                (deadline, misses) = (attempt(), 0);
                if let Some(an) = tftp::ack(block, &mut last) {
                    (last_len, last_port) = (an, port);
                    send_udp(
                        our_mac,
                        server_mac,
                        ours_port,
                        (GATEWAY, port),
                        &last[..an],
                        false,
                    );
                }
                if final_block {
                    break;
                }
            }
            tftp::Step::Failed(_) => break,
            tftp::Step::Ignore => {}
        }
    }
    TFTP_BYTES.store(download.data().len() as u64, Ordering::Relaxed);
    TFTP_BLOCKS.store(u64::from(download.blocks()), Ordering::Relaxed);
    TFTP_COMPLETE.store(u64::from(download.is_complete()), Ordering::Relaxed);
    let identical = download.is_complete() && download.data() == crate::INITRAMFS_IMAGE;
    TFTP_IDENTICAL.store(u64::from(identical), Ordering::Relaxed);
    if let Some(tftp::Failure::Server(code)) = download.failure() {
        TFTP_ERROR.store(u64::from(code) + 1, Ordering::Relaxed);
    }
    // Only bytes identical to the expected image go on to be parsed as an initramfs.
    if identical {
        let file = download.into_data();
        crate::cpu::without_interrupts(|| *FETCHED.lock() = Some(file));
    }
}

/// How the DHCP exchange ended (TASKS item 288).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exchange {
    /// Bound to QEMU's plan: the leased address, which is [`qemunet::GUEST`].
    Bound(Ipv4),
    /// It stopped before the proof went on (R2): nothing more is sent, and the boot flow stops
    /// the card.
    Stopped(Stopped),
    /// Any other end, recorded in [`TIMED_OUT`]: no random value for a transaction ID, a server
    /// that refused every restart, or no ACK in time after an OFFER that was QEMU's plan.
    Failed,
}

impl Exchange {
    /// The code [`RX_EXCHANGE`] holds: 0 until the exchange has ended.
    fn code(self) -> u64 {
        match self {
            Self::Bound(_) => 1,
            Self::Failed => 2,
            Self::Stopped(Stopped::NotQemus) => 3,
            Self::Stopped(Stopped::NoOffer) => 4,
            // Never an exchange's end: the boot flow's, when the thread did not finish.
            Self::Stopped(Stopped::Unfinished) => 5,
        }
    }

    /// Why the exchange that `code` records stopped before the proof went on, if it did.
    fn stopped(code: u64) -> Option<Stopped> {
        match code {
            3 => Some(Stopped::NotQemus),
            4 => Some(Stopped::NoOffer),
            5 => Some(Stopped::Unfinished),
            _ => None,
        }
    }
}

/// Obtains a DHCP lease over the NIC: DISCOVER → OFFER → REQUEST → ACK with QEMU's built-in
/// server. The transaction ID is random. A NAK starts over as a new transaction, a bounded
/// number of times; every wait is bounded by its attempt deadline, and an attempt is renewed
/// only by a retransmission or a step forward, whatever else arrives.
///
/// Until an OFFER has been taken, the card sends only the DISCOVER and its retransmissions, and
/// only DHCP is parsed (`dhcp::message_in_frame`). Every OFFER the client takes as its own must
/// be QEMU's plan, and the ACK must match that OFFER, before anything else is sent (TASKS item
/// 288, R1); a reply that does not stops the exchange, as does an OFFER that never comes (R2).
/// While the REQUEST is out, every reply for its transaction is judged before the client sees
/// it (`qemunet::while_requesting`, the review's ruling 1): an OFFER equal to the taken one is
/// passed over, any other OFFER or an ACK that does not match stops the exchange, and a NAK
/// starts it over. R1 is not a security boundary: a peer that answers as QEMU's network would
/// passes it (R4).
fn dhcp_lease(rx: &mut RxRing, our_mac: Mac) -> Exchange {
    use crate::dhcp::{self, Action};

    /// A new transaction ID, or `None` (recorded) with no generator to ask for one.
    fn new_xid() -> Option<u32> {
        let random = intuence_frame::random::next_u64().ok();
        if random.is_none() {
            timed_out(waiting::NO_RANDOM, 0);
        }
        random.map(|r| r as u32)
    }

    let mut client = dhcp::Client::new(our_mac.0);
    let Some(mut xid) = new_xid() else {
        return Exchange::Failed;
    };
    // The message sent last (the DISCOVER, then the REQUEST), and the count it goes into:
    // retransmitted when no reply comes within an attempt. `offered` holds the OFFER's lease
    // while the last message is the REQUEST.
    let mut last = client.start(xid);
    let mut counted = Dhcp::Discover;
    let mut offered: Option<dhcp::Lease> = None;
    transmit_dhcp(our_mac, &last, DHCP_INJECT_LOST_DISCOVER, counted);
    let attempt = || crate::time::monotonic_nanos().saturating_add(DHCP_ATTEMPT_NS);
    let (mut deadline, mut misses) = (attempt(), 0);
    loop {
        let Some(eth) = rx.recv(deadline) else {
            misses += 1;
            if misses >= DHCP_ATTEMPTS {
                timed_out(waiting::DHCP, 0);
                // Waiting for an OFFER is R2's case; waiting for the ACK is not.
                return if offered.is_some() {
                    Exchange::Failed
                } else {
                    Exchange::Stopped(Stopped::NoOffer)
                };
            }
            DHCP_RETRANSMITS.fetch_add(1, Ordering::Relaxed);
            transmit_dhcp(our_mac, &last, false, counted);
            deadline = attempt();
            continue;
        };
        let Some(message) = dhcp::message_in_frame(eth, our_mac.0) else {
            continue;
        };
        // While the REQUEST is out, the reply is judged first (the review's ruling 1).
        let judged = offered.as_ref().and_then(|offer| {
            dhcp::parse(message).map(|reply| qemunet::while_requesting(offer, xid, &reply))
        });
        if judged == Some(WhileRequesting::NotQemus) {
            return Exchange::Stopped(Stopped::NotQemus);
        }
        match client.on_receive(message) {
            Action::Send(request) => {
                // The OFFER the client took: QEMU's plan, its router 10.0.2.2 or none as
                // `dhcp::parse` reads it, or nothing more is sent.
                let Some(offer) = dhcp::parse(message)
                    .map(|offer| offer.lease)
                    .filter(qemunet::is_plan)
                else {
                    return Exchange::Stopped(Stopped::NotQemus);
                };
                (counted, offered) = (Dhcp::Request, Some(offer));
                transmit_dhcp(our_mac, &request, false, counted);
                last = request;
                (deadline, misses) = (attempt(), 0);
            }
            Action::Bound(lease) => {
                // The ACK that was judged to match: QEMU's plan, its router 10.0.2.2 or none, with
                // the OFFER's address, mask and server. From here on ARP is read too.
                if judged != Some(WhileRequesting::Bind) {
                    return Exchange::Stopped(Stopped::NotQemus);
                }
                rx.bound = true;
                return Exchange::Bound(lease.address);
            }
            Action::Restart => {
                let Some((next, discover)) =
                    new_xid().and_then(|next| Some((next, client.restart(next)?)))
                else {
                    timed_out(waiting::DHCP_REFUSED, 0);
                    return Exchange::Failed;
                };
                xid = next;
                (counted, offered) = (Dhcp::Discover, None);
                transmit_dhcp(our_mac, &discover, false, counted);
                last = discover;
                (deadline, misses) = (attempt(), 0);
            }
            Action::Ignore => {}
        }
    }
}

/// Resolves the gateway's MAC by ARP from the leased address `ours`: the request is queued
/// without a kick, and the wait for its reply sends it.
fn resolve_gateway(rx: &mut RxRing, our_mac: Mac, ours: Ipv4) -> Option<Mac> {
    if !send_arp(our_mac, ours, GATEWAY, false) {
        return None;
    }
    await_arp_reply(rx, &arp_request(our_mac, ours, GATEWAY))
}

/// The receive thread: runs the live datapath over the queues the bring-up handed over,
/// sleeping on [`NET_WAIT`] for every frame until the NIC's used-buffer interrupt wakes it.
/// It posts its receive buffers, only while the transmit ring is there (TASKS item 291, R291-1), and
/// says so (`RX_ARMED`), then takes a DHCP lease, sending each
/// message from inside the wait for its reply, so that the first OFFER's interrupt is what wakes
/// it ([`RxRing::recv`]). Only on a lease that is QEMU's plan does it go on (TASKS item 288):
/// it resolves the gateway by ARP, announces the lease, pings the gateway and fetches a file by
/// TFTP. Records what it found (`RX_DONE` last), then exits.
extern "sysv64" fn net_thread(_: u64) -> ! {
    let setup = crate::cpu::without_interrupts(|| *SETUP.lock());
    if let Some(s) = setup
        && let Some(rx_pages) = prepare_rx(&s.rx, s.dma)
        && post_first(&s)
    {
        let mac = Mac(s.mac);
        let mut rx = RxRing::new(s.rx, rx_pages, s.notify_base, s.mul, mac);
        RX_ARMED.store(1, Ordering::Release);
        let exchange = dhcp_lease(&mut rx, mac);
        RX_EXCHANGE.store(exchange.code(), Ordering::Relaxed);
        // R2: an exchange that stopped sends nothing more, not even a flush's kick: the boot flow
        // stops the card.
        if !matches!(exchange, Exchange::Stopped(_)) {
            let lease = match exchange {
                Exchange::Bound(address) => Some(address),
                _ => None,
            };
            let mut gateway = None;
            if let Some(lease) = lease {
                let address = u64::from(u32::from_be_bytes(lease.0));
                RX_LEASE.store((1 << 32) | address, Ordering::Relaxed);
                gateway = resolve_gateway(&mut rx, mac, lease);
                if let Some(gateway) = gateway {
                    let packed = gateway.0.iter().fold(0u64, |a, &b| (a << 8) | u64::from(b));
                    RX_GATEWAY.store(packed, Ordering::Relaxed);
                }
                // `announce`'s gratuitous broadcasts, the one exception to "unicast only to
                // 10.0.2.2": transmits only, after the ACK matched, of the leased address from the
                // card's own MAC, at most one frame more than the ring per batch and at most
                // `txproof::TRIES` batches; nothing that answers them is read.
                announce(mac, lease);
            }
            // Kick whatever the batch left queued, and sleep until every frame has completed and
            // its descriptor is back in the pool.
            tx_flush();
            // Use the lease: ping the gateway from the leased address, unicast to the MAC the
            // ARP exchange resolved, fetch a file from its TFTP server, then flush those frames.
            if let (Some(gateway), Some(lease)) = (gateway, lease) {
                ping_gateway(&mut rx, mac, gateway, lease);
                fetch_tftp(&mut rx, mac, gateway, lease);
                tx_flush();
            }
        }
        RX_FRAMES.store(rx.received, Ordering::Relaxed);
        RX_RECYCLED.store(rx.recycled, Ordering::Relaxed);
    }
    crate::sched::finish(|| RX_DONE.store(1, Ordering::Release))
}

/// R2's stop (TASKS item 288), in the order of TASKS item 291's S1 ([`qemunet::stop_in_order`]):
/// [`CARD_STOPPED`] is set; the rings the card was given are taken out of [`TX`] and [`SETUP`], with
/// the ring's counts read in the same hold of its lock (S3), so that nothing more is queued or posted
/// to the card: every send path finds no ring and returns false at once, a sender already asleep
/// for a full ring finds none at its deadline, and the receive thread posts no buffer, neither its
/// first post nor a re-post (both under [`TX`]'s lock, only while the ring is there); only then is
/// the card reset, the reset read back, and both of its MSI-X entries masked. The card is told
/// nothing after the take.
///
/// Bus mastering stays on when the reset read back 0 and the device broke no ring's rules (the
/// coordinating session's ruling on question 3): the bus-mastering proof after the drivers holds
/// it on for every attached function. Otherwise it is cleared at `at`, as the fallback for a card
/// nothing drives clears it (the review's ruling 2). What holds after a stop that left it on
/// depends on the card's DMA path (`dma::DeviceDma`):
/// - translated: the card stays confined by its IOMMU domain, which reaches only the pages mapped
///   for it, and the reset card does no DMA;
/// - `DeviceDma::Direct`, only on a platform with no IOMMU at all: nothing confines the card. What
///   holds is the reset, as a reset virtio card does no DMA, and pages that are never freed:
///   `DeviceDma::page` keeps each page for ever (dma.rs:61-64), and a frame has no `Drop`. That
///   rests on QEMU being trusted (AC1); the system model names the missing domain (SF-9, T6).
fn stop_card(common: MmioRegion, at: Address, why: Stopped) -> Stop {
    let stopping = qemunet::stop_in_order(&mut CardStop { common });
    let faulted = DEVICE_FAULTS.load(Ordering::Relaxed) != 0;
    let bus_mastering = if stopping.reset && !faulted {
        BusMastering::LeftOn
    } else if crate::pcie::clear_bus_master(at).is_ok() {
        BusMastering::Cleared
    } else {
        BusMastering::StillOn
    };
    Stop {
        why,
        queued: stopping.sent.frames,
        discovers: stopping.sent.discovers,
        requests: stopping.sent.requests,
        interrupts: NET_IRQS.load(Ordering::Relaxed),
        wakes: NET_WAKES.load(Ordering::Relaxed),
        faulted,
        reset: stopping.reset,
        masked: stopping.masked,
        bus_mastering,
    }
}

/// The card's stop, step by step, which [`qemunet::stop_in_order`] runs in its one order (TASKS item
/// 291, S1).
struct CardStop {
    common: MmioRegion,
}

impl StopSteps for CardStop {
    fn mark_stopped(&mut self) {
        CARD_STOPPED.store(true, Ordering::Release);
    }

    /// Takes [`TX`] and [`SETUP`] with interrupts disabled, reading the ring's counts in the same
    /// hold of its lock: after this no sender finds a ring, and neither of the receive side's posts
    /// makes a buffer available ([`post_first`], [`RxRing::recv`]).
    fn take_rings(&mut self) -> Sent {
        crate::cpu::without_interrupts(|| {
            let sent = TX.lock().take().map_or(Sent::default(), |ring| ring.sent);
            *SETUP.lock() = None;
            sent
        })
    }

    fn reset(&mut self) -> bool {
        self.common.write8(reg::DEVICE_STATUS, 0);
        reset_completed(self.common)
    }

    fn mask(&mut self) -> bool {
        mask_msix()
    }
}

/// Masks the receive and transmit MSI-X entries; returns whether both read back masked.
fn mask_msix() -> bool {
    let Some((_, table, _)) = crate::cpu::without_interrupts(|| *NET_MSIX.lock()) else {
        return false;
    };
    let mask = |entry: u16| {
        let control = (u64::from(entry) * pci::MSIX_ENTRY + 12) as usize;
        table.write32(control, pci::MSIX_MASKED);
        table.read32(control) & pci::MSIX_MASKED != 0
    };
    let rx = mask(RX_MSIX_ENTRY);
    let tx = mask(TX_MSIX_ENTRY);
    rx && tx
}

/// Polls the status register for 0 after a reset, with a bound: a device may take a moment, and
/// one that never finishes must not hang the boot.
fn reset_completed(common: MmioRegion) -> bool {
    const POLLS: u32 = 1 << 20;
    (0..POLLS).any(|_| {
        core::hint::spin_loop();
        common.read8(reg::DEVICE_STATUS) == 0
    })
}

/// What the network card's proof found (ADR-0013 Amendment 4; TASKS item 255).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Network {
    /// The card came up and all five results hold: the lease with the receive path, the transmit
    /// ring, the ping, the file fetched by TFTP, and that file unpacked.
    Worked,
    /// A virtio card is there, and it did not come up or one of the five does not hold.
    Failed,
    /// No network card, or one that is not virtio.
    NothingToTest,
    /// A DHCP reply showed that the network is not QEMU's own, and the card was stopped after the
    /// DHCP exchange, so nothing was checked (TASKS item 288; ADR-0013 Amendment 5, owner item
    /// 496). Never passed and never failed: the verdict names it apart.
    NotChecked,
}

impl Network {
    /// Whether the verdict counts it as passed: no card to prove is no failure (ADR-0013 R6). A
    /// card on another network is not passed.
    pub(crate) fn passed(self) -> bool {
        matches!(self, Self::Worked | Self::NothingToTest)
    }

    /// Whether the proof found a virtio network card, whatever became of it: every result but
    /// [`Network::NothingToTest`] is one card's (TASKS item 261).
    pub(crate) fn card(self) -> Card {
        match self {
            Self::Worked | Self::Failed | Self::NotChecked => Card::Virtio,
            Self::NothingToTest => Card::NoVirtio,
        }
    }
}

/// Whether the network card's proof found a virtio card, which this driver programs
/// [`MSIX_ROUTES`] interrupt entries for, or none: no network card at all, or one of another kind
/// (TASKS item 261).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Card {
    /// A virtio network card is there.
    Virtio,
    /// No network card, or one that is not virtio.
    NoVirtio,
}

/// Brings up the virtio-net device, hands its queues to a receive thread on another
/// processor (the boot one when there is no other), and reports the result (CLAUDE.md §54).
/// Every line of it that ends in "virtio-net failed" goes with [`Network::Failed`], and the one
/// that ends "virtio-net not checked" with [`Network::NotChecked`].
pub(crate) fn prove(
    flow: intuence_frame::trap::Pinned<'_>,
    com1: &mut Console,
    cpus: &[crate::cpu::CpuIndex],
    tsc_hz: u64,
) -> Network {
    let Some(dev) = crate::pcie::find(0x02, 0x00, 0x00) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: no network device (none to bring up)"
        );
        return Network::NothingToTest;
    };
    if dev.function.vendor != VIRTIO_VENDOR {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: network device {:04x}:{:04x} is not virtio",
            dev.function.vendor, dev.function.device
        );
        return Network::NothingToTest;
    }
    let at: Address = dev.function.at;
    // Its two interrupts reach this driver: registered before the device can send them.
    if intuence_frame::irq::register(crate::cpu::NET_VECTOR, on_interrupt).is_err()
        || intuence_frame::irq::register(crate::cpu::NET_TX_VECTOR, on_tx_interrupt).is_err()
    {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: its interrupt vectors are taken: virtio-net failed"
        );
        return Network::Failed;
    }
    // Memory-space decoding for the registers. Bus mastering waits until the device has a
    // DMA path (ADR-0007 I12).
    if crate::pcie::enable_memory(at).is_none() {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: memory decoding did not turn on: virtio-net failed"
        );
        return Network::Failed;
    }

    // Only structures in a memory BAR and inside it: this driver has no port I/O paths, and
    // a device may list an I/O-BAR instance first (virtio 1.1 §4.1.4.1).
    let bars = dev.bars;
    let caps = virtio::find_caps(
        |off| crate::pcie::read_config32(at, off).unwrap_or(0),
        |loc| {
            bars.get(usize::from(loc.bar))
                .copied()
                .flatten()
                .is_some_and(|bar| loc.address_in(&bar, 1).is_some())
        },
    );
    let (Some(common_loc), Some(notify_loc), Some(dev_loc)) =
        (caps.common, caps.notify, caps.device)
    else {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: modern capabilities missing: virtio-net failed"
        );
        return Network::Failed;
    };
    let mut bars = Bars::new(&dev);
    let (Some(common), Some(notify_base), Some(devcfg)) = (
        bars.map_structure(common_loc, COMMON_CONFIG_LEN),
        bars.map_structure(notify_loc, 2),
        bars.map_structure(dev_loc, DEVICE_CONFIG_LEN),
    ) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: cannot map BARs: virtio-net failed"
        );
        return Network::Failed;
    };

    // Status handshake: reset, acknowledge, driver. A device that does not read back 0 has not
    // finished resetting (virtio 1.1 §2.1.2) and cannot be called idle below.
    common.write8(reg::DEVICE_STATUS, 0);
    if !reset_completed(common) {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: the device did not finish its reset: virtio-net failed"
        );
        return Network::Failed;
    }
    let mut st = status::ACKNOWLEDGE;
    common.write8(reg::DEVICE_STATUS, st);
    st |= status::DRIVER;
    common.write8(reg::DEVICE_STATUS, st);

    // Read the device features (two 32-bit banks) and negotiate.
    common.write32(reg::DEVICE_FEATURE_SELECT, 0);
    let flo = common.read32(reg::DEVICE_FEATURE);
    common.write32(reg::DEVICE_FEATURE_SELECT, 1);
    let fhi = common.read32(reg::DEVICE_FEATURE);
    let device_features = u64::from(fhi) << 32 | u64::from(flo);
    let wanted =
        feature::VERSION_1 | feature::NET_MAC | feature::NET_STATUS | feature::ACCESS_PLATFORM;
    let Some(accepted) = virtio::negotiate(device_features, wanted) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: no VIRTIO_F_VERSION_1: virtio-net failed"
        );
        return Network::Failed;
    };
    common.write32(reg::DRIVER_FEATURE_SELECT, 0);
    common.write32(reg::DRIVER_FEATURE, accepted as u32);
    common.write32(reg::DRIVER_FEATURE_SELECT, 1);
    common.write32(reg::DRIVER_FEATURE, (accepted >> 32) as u32);

    st |= status::FEATURES_OK;
    common.write8(reg::DEVICE_STATUS, st);
    let features_ok = common.read8(reg::DEVICE_STATUS) & status::FEATURES_OK != 0;
    if !features_ok {
        // A device that refuses the features is unusable (virtio 1.1 §3.1.1): no bus mastering.
        let _ = writeln!(
            com1,
            "intuence-kernel: virtio-net: the device refused the negotiated features: virtio-net failed"
        );
        return Network::Failed;
    }

    // Behind the IOMMU (ACCESS_PLATFORM accepted), the device gets a domain of its own
    // before its first DMA page; otherwise it uses physical addresses (virtio 1.1 §6).
    let dma = if accepted & feature::ACCESS_PLATFORM != 0 {
        match DeviceDma::attach(at) {
            Ok(d) => d,
            Err(why) => {
                let _ = writeln!(
                    com1,
                    "intuence-kernel: virtio-net: {why}: virtio-net failed"
                );
                return Network::Failed;
            }
        }
    } else {
        DeviceDma::Direct
    };
    // Bus mastering only now (ADR-0007 I12): the driver reset the device above, so it is idle
    // and owns no queue yet. A device without VIRTIO_F_ACCESS_PLATFORM behind a translating
    // IOMMU is refused here: it could not be confined.
    match dma.enable_bus_master(at) {
        Ok(command) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: virtio-net: bus mastering on after the device got its DMA path: command register {command:#06x}"
            );
        }
        Err(why) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: virtio-net: {why}: virtio-net failed"
            );
            return Network::Failed;
        }
    }

    // The receive thread runs on another processor when there is one (as the NVMe interrupt
    // proof does), and the NIC's MSI-X message is routed to that processor, so it idles until
    // the interrupt wakes it. Turn MSI-X on (so the queues can take vectors), with no
    // config-change interrupt, then set up the receive queue (interrupt on entry
    // RX_MSIX_ENTRY) and the transmit queue (no interrupt; its completion is polled).
    // The boot flow's processor, a value read under its witness (TASKS item 93).
    let bsp = crate::cpu::this_cpu(flow.here()).index();
    let target = cpus.iter().copied().find(|&c| c != bsp).unwrap_or(bsp);
    let msix_enabled = target
        .apic_id()
        .is_some_and(|apic_id| enable_msix_table(&dev, &mut bars, apic_id));
    common.write16(reg::CONFIG_MSIX_VECTOR, NO_VECTOR);
    let mul = caps.notify_off_multiplier;
    let rx = setup_queue(common, Q_RX, RX_MSIX_ENTRY, dma, notify_loc, mul);
    let tx = setup_queue(common, Q_TX, TX_MSIX_ENTRY, dma, notify_loc, mul);
    let queues_ok = rx.is_some() && tx.is_some();
    // Confirm each queue kept its vector (NO_VECTOR back means none was available).
    common.write16(reg::QUEUE_SELECT, Q_RX);
    let rx_vector_ok = msix_enabled && common.read16(reg::QUEUE_MSIX_VECTOR) == RX_MSIX_ENTRY;
    common.write16(reg::QUEUE_SELECT, Q_TX);
    let tx_vector_ok = msix_enabled && common.read16(reg::QUEUE_MSIX_VECTOR) == TX_MSIX_ENTRY;

    st |= status::DRIVER_OK;
    common.write8(reg::DEVICE_STATUS, st);
    let driver_ok = common.read8(reg::DEVICE_STATUS) & status::DRIVER_OK != 0;

    // Read the MAC and the link status from the device config.
    let mut mac = [0u8; 6];
    for (i, b) in mac.iter_mut().enumerate() {
        *b = devcfg.read8(i);
    }
    let status_word = devcfg.read16(6);
    let link_up = status_word & 1 != 0;

    // Live datapath over the NIC, interrupt-driven: hand the queues to a receive thread on
    // `target`, which takes a DHCP lease itself, each message sent from inside the wait for its
    // reply, so that the first OFFER's interrupt is what wakes the sleeping thread. The boot flow
    // sends nothing (TASKS item 288), and waits for the thread, bounded, so a NIC whose interrupt
    // never wakes the thread fails here instead of hanging.
    let mut spawned = false;
    if let (Some(rxq), Some(txq)) = (rx, tx)
        && let Some(ring) = TxRing::new(txq, notify_base, mul, dma)
    {
        crate::cpu::without_interrupts(|| {
            *TX.lock() = Some(ring);
            *SETUP.lock() = Some(Setup {
                notify_base,
                mul,
                rx: rxq,
                mac,
                dma,
            });
        });
        spawned = crate::sched::spawn(target, net_thread, 0).is_ok();
        if spawned {
            crate::sched::yield_until(|| RX_DONE.load(Ordering::Acquire) != 0, tsc_hz, 10);
        }
    }
    let finished = RX_DONE.load(Ordering::Acquire) != 0;
    // R2 (TASKS item 288): an exchange that stopped before the proof went on stops the card, and
    // so does a receive thread that did not finish in time, wherever it was (the review's ruling
    // 4). Its line is the proof's only line after the bring-up's, and names nothing the peer sent.
    let stopped = if finished {
        Exchange::stopped(RX_EXCHANGE.load(Ordering::Relaxed))
    } else {
        spawned.then_some(Stopped::Unfinished)
    };
    if let Some(why) = stopped {
        let stop = stop_card(common, at, why);
        let _ = writeln!(com1, "intuence-kernel: {stop}");
        return if stop.not_checked() {
            Network::NotChecked
        } else {
            Network::Failed
        };
    }
    let gateway = RX_GATEWAY.load(Ordering::Relaxed);
    let lease = RX_LEASE.load(Ordering::Relaxed);
    let blocked = RX_BLOCKED.load(Ordering::Relaxed);
    let wakes = NET_WAKES.load(Ordering::Relaxed);
    let device_faults = DEVICE_FAULTS.load(Ordering::Relaxed);
    let unarmed = RX_ARMED.load(Ordering::Acquire) == 0;
    if !spawned || (finished && (device_faults != 0 || unarmed)) {
        // Nothing drives the device: reset it and take bus mastering away again (I12).
        common.write8(reg::DEVICE_STATUS, 0);
        let _ = crate::pcie::clear_bus_master(at);
    }
    let dhcp_retransmits = DHCP_RETRANSMITS.load(Ordering::Relaxed);
    let irqs = NET_IRQS.load(Ordering::Relaxed);
    let on = NET_IRQ_CPU.load(Ordering::Relaxed).saturating_sub(1);
    let last = if irqs == 0 {
        alloc::string::String::from("none arrived")
    } else {
        match usize::try_from(on).ok().and_then(crate::cpu::CpuIndex::new) {
            Some(c) => alloc::format!("the last on {}", c.named()),
            None => alloc::string::String::from("the last on a processor without a CPU index"),
        }
    };

    let mac_ok = mac == EXPECTED_MAC;
    let consistent = features_ok
        && queues_ok
        && driver_ok
        && mac_ok
        && link_up
        && rx_vector_ok
        && spawned
        && finished
        && gateway != 0
        && lease & (1 << 32) != 0
        && blocked > 0
        && wakes > 0
        && irqs > 0
        && on == target.get() as u64
        && device_faults == 0
        && dhcp_retransmits == u64::from(DHCP_INJECT_LOST_DISCOVER);
    let g = gateway.to_be_bytes();
    let dhcp_ms = DHCP_ATTEMPT_NS / 1_000_000;
    let fault_note = if device_faults != 0 {
        qemunet::FAULT_NOTE
    } else {
        ""
    };
    let rx_note = alloc::format!(
        "{}{}{}{}{fault_note}",
        timeout_note(waiting::ARP),
        timeout_note(waiting::DHCP),
        timeout_note(waiting::DHCP_REFUSED),
        timeout_note(waiting::NO_RANDOM)
    );
    let ip = (lease as u32).to_be_bytes();
    let _ = writeln!(
        com1,
        "intuence-kernel: virtio-net: {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}, features_ok {features_ok}, link_up {link_up}, DRIVER_OK {driver_ok}; ARP 10.0.2.2 -> {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}; DHCP lease {}.{}.{}.{} ({dhcp_retransmits} retransmitted after a {dhcp_ms} ms timeout, the first DISCOVER dropped on purpose); receive thread on {}: slept {blocked}, woken by the NIC's interrupt {wakes} (of {irqs} MSI-X interrupts, {last}){rx_note}; consistent {}{}",
        mac[0],
        mac[1],
        mac[2],
        mac[3],
        mac[4],
        mac[5],
        g[2],
        g[3],
        g[4],
        g[5],
        g[6],
        g[7],
        ip[0],
        ip[1],
        ip[2],
        ip[3],
        target.named(),
        consistent,
        if consistent {
            ""
        } else {
            ": virtio-net failed"
        }
    );

    // The transmit ring: every frame sent was taken back and the whole pool is free again, no
    // sender was left waiting, and whether a batch showed a sender wait for a full ring.
    let (sent, reclaimed, free, ring_fault) = crate::cpu::without_interrupts(|| {
        TX.lock().as_ref().map_or((0, 0, 0, false), |ring| {
            (
                ring.sent.frames,
                ring.reclaimed,
                ring.free.available(),
                ring.fault,
            )
        })
    });
    let transmit = Transmit {
        driven: finished && tx_vector_ok && !ring_fault,
        descriptors: N_TX,
        free,
        sent,
        reclaimed,
        left_waiting: TX_LEFT_WAITING.load(Ordering::Relaxed),
        full: TX_FULL.load(Ordering::Relaxed),
        slept: TX_SLEPT.load(Ordering::Relaxed),
        woken: TX_WAKES.load(Ordering::Relaxed),
        interrupts: TX_IRQS.load(Ordering::Relaxed),
        tries: TX_TRIES.load(Ordering::Relaxed),
        wait_shown: TX_WAIT_SHOWN.load(Ordering::Relaxed),
    };
    let tx_ok = transmit.holds();
    let _ = writeln!(com1, "intuence-kernel: {transmit}");

    // Traffic on the lease: echo requests from the leased address to the gateway, unicast to
    // the MAC ARP resolved; every reply matched its request.
    let replies = PING_REPLIES.load(Ordering::Relaxed);
    let per_us = (tsc_hz / 1_000_000).max(1);
    let (min, avg, max) = match PING_TOTAL.load(Ordering::Relaxed).checked_div(replies) {
        Some(mean) => (
            PING_MIN.load(Ordering::Relaxed) / per_us,
            mean / per_us,
            PING_MAX.load(Ordering::Relaxed) / per_us,
        ),
        None => (0, 0, 0),
    };
    let ping_note = timeout_note(waiting::ECHO);
    let ping_ok = finished && gateway != 0 && lease & (1 << 32) != 0 && replies == u64::from(PINGS);
    let _ = writeln!(
        com1,
        "intuence-kernel: virtio-net ping: {}.{}.{}.{} -> 10.0.2.2 ({:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}): {replies} of {PINGS} echo replies (identifier, sequence and data matched); round trip min/avg/max {min}/{avg}/{max} us{ping_note}; consistent {}{}",
        ip[0],
        ip[1],
        ip[2],
        ip[3],
        g[2],
        g[3],
        g[4],
        g[5],
        g[6],
        g[7],
        ping_ok,
        if ping_ok { "" } else { ": virtio-net failed" }
    );

    // A file over the lease: the kernel's own initramfs image fetched from the gateway's
    // TFTP server must arrive whole and identical to the copy built into the kernel; and the
    // receive ring, which posts only N_RX buffers, must have recycled them to carry it.
    let bytes = TFTP_BYTES.load(Ordering::Relaxed);
    let blocks = TFTP_BLOCKS.load(Ordering::Relaxed);
    let complete = TFTP_COMPLETE.load(Ordering::Relaxed) != 0;
    let identical = TFTP_IDENTICAL.load(Ordering::Relaxed) != 0;
    let server_error = TFTP_ERROR.load(Ordering::Relaxed);
    let frames = RX_FRAMES.load(Ordering::Relaxed);
    let recycled = RX_RECYCLED.load(Ordering::Relaxed);
    let retransmits = TFTP_RETRANSMITS.load(Ordering::Relaxed);
    let tftp_ok = finished
        && complete
        && identical
        && retransmits == u64::from(TFTP_INJECT_LOST_REQUEST)
        && bytes == crate::INITRAMFS_IMAGE.len() as u64
        && frames > N_RX as u64
        && recycled > 0;
    let tftp_note = timeout_note(waiting::TFTP);
    let outcome = if identical {
        alloc::string::String::from("identical to the embedded image")
    } else if server_error != 0 {
        alloc::format!("server error {}", server_error - 1)
    } else if complete {
        alloc::string::String::from("differs from the embedded image")
    } else {
        alloc::string::String::from("incomplete")
    };
    let _ = writeln!(
        com1,
        "intuence-kernel: virtio-net TFTP: {TFTP_FILE} from 10.0.2.2: {bytes} bytes in {blocks} blocks{}, {outcome}; {retransmits} retransmitted after a {} ms timeout (the first read request is dropped on purpose); the receive ring's {N_RX} buffers carried {frames} frames ({recycled} recycled){tftp_note}; consistent {}{}",
        if complete && bytes.is_multiple_of(crate::tftp::BLOCK as u64) {
            " (the last empty)"
        } else {
            ""
        },
        TFTP_ATTEMPT_NS / 1_000_000,
        tftp_ok,
        if tftp_ok { "" } else { ": virtio-net failed" }
    );

    // The first filesystem content from the network: the fetched file — the downloaded
    // bytes, not the embedded copy — unpacked as an initramfs into a fresh VFS and read back,
    // by the same checks as the embedded image's.
    let fetched = crate::cpu::without_interrupts(|| FETCHED.lock().take());
    let check = crate::check_initramfs(fetched.as_deref().unwrap_or(&[]));
    let unpacked_ok = fetched.is_some() && check.ok;
    let _ = writeln!(
        com1,
        "intuence-kernel: virtio-net initramfs: the fetched image extracted into a fresh VFS: {} entries; /etc/hostname {}, implicit /boot dir {}; consistent {}{}",
        check.entries,
        check.hostname,
        check.implicit_dir,
        unpacked_ok,
        if unpacked_ok {
            ""
        } else {
            ": virtio-net failed"
        }
    );
    if consistent && tx_ok && ping_ok && tftp_ok && unpacked_ok {
        Network::Worked
    } else {
        Network::Failed
    }
}
