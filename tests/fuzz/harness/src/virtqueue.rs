//! The kernel's split virtqueue (`framekernel::virtqueue`; virtio 1.1 §2.6; CLAUDE.md §31, §54),
//! with its descriptor table, available ring and used ring as a device may leave them (TASKS
//! item 153, the device parsers).
//!
//! The input's first two bytes are the queue size the device offers. The next byte chooses the
//! memory: bit 0, rings the size of a 4 KiB page each, as `virtionet`'s DMA pages are, rather than
//! exactly the size their queue needs (`desc_bytes`, `avail_bytes`, `used_bytes`); bit 1, a free
//! list of 4 descriptors, as `virtionet`'s transmit ring has (`N_TX`), rather than the queue
//! size. The rest is a run of steps, each chosen by its first byte:
//! - the driver adds a chain of one to four buffers and makes it available (the library's chain
//!   API, which the kernel does not use yet), or one descriptor, as `virtionet` does;
//! - the device returns a chain in flight, once, as a conforming device would;
//! - the device writes any bytes anywhere in the three rings, as a hostile one may;
//! - the driver reaps the used ring, freeing chains as the library's `free_chain` does, or single
//!   descriptors still in flight, as `virtionet` does;
//! - the driver reads a descriptor, an available entry and a used advance, at places the input
//!   gives.
//!
//! Each run is judged by rules read again here, not imported:
//!
//! - **R1:** nothing panics.
//! - **R2:** every access the ring code makes through `RingMemory` lies inside the memory's
//!   `byte_len` and is aligned to its width. The kernel's own `RingMemory` is volatile access to
//!   DMA memory, which needs both. The target's memory records a broken one, rather than
//!   panicking in a slice index.
//! - **R3:** `reap` consumes exactly the entries the device published past `last_used`, at
//!   most the queue size, in order. If more are claimed, it returns `DeviceFault`, consumes
//!   nothing and leaves `last_used` as it was.
//! - **R4:** the free list holds exactly the descriptors the driver has not handed out: as many,
//!   and each of them refused when freed again. `add_chain` takes exactly the descriptors it
//!   writes, only free ones, and changes no other entry. `free_chain` frees exactly what its
//!   documented walk reaches: from the head, following `F_NEXT`, stopping at an index the table
//!   does not hold, at one the free list does not hold or that is free, or after the queue size.
//! - **R5:** `queue_size` is `None` exactly when the device's maximum is not a power of two, and
//!   is otherwise the smaller of it and 256, as `virtionet` calls it. `Descriptor::get` reads an
//!   entry exactly when the table holds it.

use crate::devices::{Cursor, le};
use framekernel::virtqueue::{
    self, Buffer, DESC_SIZE, Descriptor, DeviceFault, F_NEXT, F_WRITE, FreeList, RingMemory,
};
use std::cell::Cell;

/// The limit `virtionet` runs its queues at (`virtionet.rs`, `setup_queue`).
const LIMIT: u16 = 256;
/// The most steps one input runs.
const STEPS: usize = 512;

/// A ring's memory, which records the first access the ring code makes outside it.
pub struct Memory {
    bytes: Vec<u8>,
    outside: Cell<Option<(usize, usize)>>,
}

impl Memory {
    pub fn new(len: usize) -> Self {
        Self {
            bytes: vec![0; len],
            outside: Cell::new(None),
        }
    }

    fn inside(&self, at: usize, width: usize) -> bool {
        let fits = at.is_multiple_of(width)
            && at
                .checked_add(width)
                .is_some_and(|end| end <= self.bytes.len());
        if !fits && self.outside.get().is_none() {
            self.outside.set(Some((at, width)));
        }
        fits
    }

    fn read(&self, at: usize, width: usize) -> u64 {
        if self.inside(at, width) {
            le(&self.bytes, at, width)
        } else {
            0
        }
    }

    fn write(&mut self, at: usize, value: &[u8]) {
        if self.inside(at, value.len()) {
            self.bytes[at..at + value.len()].copy_from_slice(value);
        }
    }
}

impl RingMemory for Memory {
    fn byte_len(&self) -> usize {
        self.bytes.len()
    }
    fn read_u16(&self, at: usize) -> u16 {
        self.read(at, 2) as u16
    }
    fn read_u32(&self, at: usize) -> u32 {
        self.read(at, 4) as u32
    }
    fn read_u64(&self, at: usize) -> u64 {
        self.read(at, 8)
    }
    fn write_u16(&mut self, at: usize, value: u16) {
        self.write(at, &value.to_le_bytes());
    }
    fn write_u32(&mut self, at: usize, value: u32) {
        self.write(at, &value.to_le_bytes());
    }
    fn write_u64(&mut self, at: usize, value: u64) {
        self.write(at, &value.to_le_bytes());
    }
}

pub fn check_inside(rings: [&Memory; 3], what: &str) {
    for (name, ring) in ["descriptor table", "available ring", "used ring"]
        .iter()
        .zip(rings)
    {
        if let Some((at, width)) = ring.outside.get() {
            panic!(
                "R2: {what} reached {width} bytes at {at} of the {name}, which holds {}, or not on a {width}-byte boundary",
                ring.bytes.len()
            );
        }
    }
}

pub fn check_queue_size(device_max: u16, got: Option<usize>) {
    let expected = device_max
        .is_power_of_two()
        .then(|| usize::from(device_max.min(LIMIT)));
    assert_eq!(
        got, expected,
        "R5: the queue size for a device maximum of {device_max}"
    );
}

/// What a descriptor-table entry holds (virtio 1.1 §2.6.5): the address, the length, the flags
/// and the next index, little-endian.
fn entry(table: &[u8], i: usize) -> Descriptor {
    let at = i * DESC_SIZE;
    Descriptor {
        addr: le(table, at, 8),
        len: le(table, at + 8, 4) as u32,
        flags: le(table, at + 12, 2) as u16,
        next: le(table, at + 14, 2) as u16,
    }
}

pub fn check_get(table: &[u8], i: usize, got: Option<Descriptor>) {
    let held = i
        .checked_add(1)
        .and_then(|n| n.checked_mul(DESC_SIZE))
        .is_some_and(|end| end <= table.len());
    assert_eq!(
        got,
        held.then(|| entry(table, i)),
        "R5: descriptor {i} of a {}-byte table",
        table.len()
    );
}

pub fn check_advance(published: u16, last: u16, size: usize, got: Result<u16, DeviceFault>) {
    let advance = published.wrapping_sub(last);
    let expected = if usize::from(advance) <= size {
        Ok(advance)
    } else {
        Err(DeviceFault)
    };
    assert_eq!(
        got, expected,
        "R3: the advance from {last} to {published} in a ring of {size}"
    );
}

/// Who holds each descriptor: the driver's free list, or the chain whose head it names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Owner {
    Free,
    Chain(u16),
}

/// The bytes of a 4 KiB DMA page, which `virtionet` gives each ring.
const PAGE: usize = 4096;
/// `virtionet`'s transmit ring's descriptors (`N_TX`).
const N_TX: usize = 4;

/// `free_chain`'s documented walk, written again here: from `head`, following `F_NEXT`, stopping
/// at an index the table does not hold, at one the free list does not hold or that is free, at
/// one already reached, or after `size` steps.
fn chain_walk(table: &[u8], owners: &[Owner], size: usize, head: u16) -> Vec<u16> {
    let mut reached = Vec::new();
    let mut i = head;
    for _ in 0..size {
        let at = usize::from(i);
        let held = (at + 1) * DESC_SIZE <= table.len();
        if !held || owners.get(at).is_none_or(|o| *o == Owner::Free) || reached.contains(&i) {
            break;
        }
        reached.push(i);
        let d = entry(table, at);
        if d.flags & F_NEXT == 0 {
            break;
        }
        i = d.next;
    }
    reached
}

fn check_freed(table: &[u8], owners: &[Owner], size: usize, head: u16, freed: usize) {
    let reached = chain_walk(table, owners, size, head);
    assert_eq!(
        freed,
        reached.len(),
        "R4: free_chain from {head} freed {freed}, where its walk reaches {reached:?}"
    );
}

/// What `reap` must have done, from the used ring as the device left it before the call.
pub fn check_reap(
    used: &[u8],
    size: usize,
    last: u16,
    now: u16,
    result: Result<usize, DeviceFault>,
    got: &[(u32, u32)],
) {
    let published = le(used, 2, 2) as u16;
    let advance = published.wrapping_sub(last);
    if usize::from(advance) > size {
        assert!(
            result == Err(DeviceFault) && got.is_empty() && now == last,
            "R3: an advance of {advance} in a ring of {size} was consumed"
        );
        return;
    }
    let expected: Vec<(u32, u32)> = (0..advance)
        .map(|k| {
            let slot = usize::from(last.wrapping_add(k)) % size;
            (
                le(used, 4 + 8 * slot, 4) as u32,
                le(used, 8 + 8 * slot, 4) as u32,
            )
        })
        .collect();
    assert!(
        result == Ok(usize::from(advance)) && got == expected && now == last.wrapping_add(advance),
        "R3: reaping {advance} from {last}: {result:?}, {got:?}"
    );
}

/// What `add_chain` must have written: each buffer in a free descriptor, linked in order, and
/// nothing else in the table changed.
fn check_added(
    before: &[u8],
    after: &[u8],
    owners: &[Owner],
    buffers: &[Buffer],
    head: u16,
) -> Vec<u16> {
    let mut chain = Vec::new();
    let mut i = head;
    for (k, buf) in buffers.iter().enumerate() {
        let at = usize::from(i);
        assert!(
            owners.get(at) == Some(&Owner::Free) && !chain.contains(&i),
            "R4: add_chain wrote descriptor {i}, which is not free"
        );
        chain.push(i);
        let d = entry(after, at);
        let last = k + 1 == buffers.len();
        let flags =
            (if buf.device_writable { F_WRITE } else { 0 }) | (if last { 0 } else { F_NEXT });
        assert!(
            d.addr == buf.addr && d.len == buf.len && d.flags == flags && (!last || d.next == 0),
            "R4: descriptor {i} of chain {head} holds {d:?} for {buf:?}"
        );
        i = d.next;
    }
    for (n, (was, now)) in before
        .chunks(DESC_SIZE)
        .zip(after.chunks(DESC_SIZE))
        .enumerate()
    {
        assert!(
            was == now || chain.iter().any(|&c| usize::from(c) == n),
            "R4: add_chain changed descriptor {n}, outside its chain {chain:?}"
        );
    }
    chain
}

struct Queue {
    size: usize,
    /// The descriptors the free list holds: the queue size, or `N_TX`.
    descs: usize,
    table: Memory,
    avail: Memory,
    used: Memory,
    free: FreeList,
    owners: Vec<Owner>,
    /// Each chain's length, by its head.
    lengths: Vec<usize>,
    /// Whether the device has returned each chain in flight, by its head.
    returned: Vec<bool>,
    last_used: u16,
}

impl Queue {
    fn new(size: usize, mode: u8) -> Self {
        let page = mode & 1 != 0;
        let descs = if mode & 2 != 0 { N_TX.min(size) } else { size };
        let ring = |bytes: usize| Memory::new(if page { PAGE.max(bytes) } else { bytes });
        Self {
            size,
            descs,
            table: ring(virtqueue::desc_bytes(size)),
            avail: ring(virtqueue::avail_bytes(size)),
            used: ring(virtqueue::used_bytes(size)),
            free: FreeList::new(descs),
            owners: vec![Owner::Free; descs],
            lengths: vec![0; descs],
            returned: vec![false; descs],
            last_used: 0,
        }
    }

    fn free_count(&self) -> usize {
        self.owners.iter().filter(|o| **o == Owner::Free).count()
    }

    fn check(&self, what: &str) {
        check_inside([&self.table, &self.avail, &self.used], what);
        assert!(
            self.free.available() == self.free_count() && self.free.available() <= self.descs,
            "R4: after {what}, the free list holds {} of {}, and {} are free",
            self.free.available(),
            self.descs,
            self.free_count()
        );
    }

    /// R4's members: every descriptor the driver has not handed out is in the free list, so
    /// freeing it again is refused. With the count `check` compares, the list holds exactly them.
    fn check_members(&mut self, what: &str) {
        self.check(what);
        for i in 0..self.descs {
            if self.owners[i] == Owner::Free {
                assert!(
                    !self.free.free(i as u16),
                    "R4: after {what}, free descriptor {i} was not in the free list"
                );
            }
        }
    }

    /// Makes `head` available (§2.7.13): the entry at the old index, then the index moved on.
    fn publish(&mut self, head: u16) {
        let idx = le(&self.avail.bytes, 2, 2) as u16;
        virtqueue::avail_push(&mut self.avail, self.size, head);
        let slot = usize::from(idx) % self.size;
        assert_eq!(
            (
                le(&self.avail.bytes, 2, 2) as u16,
                le(&self.avail.bytes, 4 + 2 * slot, 2) as u16
            ),
            (idx.wrapping_add(1), head),
            "R4: chain {head} made available at slot {slot}"
        );
        self.check("avail_push");
    }

    fn add_chain(&mut self, c: &mut Cursor) {
        let n = 1 + usize::from(c.u8() % 4);
        let buffers: Vec<Buffer> = (0..n)
            .map(|_| Buffer {
                addr: c.u64(),
                len: c.u32(),
                device_writable: c.u8() & 1 != 0,
            })
            .collect();
        let before = self.table.bytes.clone();
        let free_before = self.free.available();
        let got = virtqueue::add_chain(&mut self.free, &mut self.table, &buffers);
        check_inside([&self.table, &self.avail, &self.used], "add_chain");
        let Some(head) = got else {
            assert!(
                n > free_before
                    && self.table.bytes == before
                    && self.free.available() == free_before,
                "R4: add_chain refused {n} buffers with {free_before} free, or changed the table"
            );
            return;
        };
        assert!(
            n <= free_before,
            "R4: a chain of {n} from {free_before} free"
        );
        for i in check_added(&before, &self.table.bytes, &self.owners, &buffers, head) {
            self.owners[usize::from(i)] = Owner::Chain(head);
        }
        self.lengths[usize::from(head)] = n;
        self.returned[usize::from(head)] = false;
        self.check_members("add_chain");
        self.publish(head);
    }

    /// One descriptor, as `virtionet` posts a buffer: taken from the free list, written, made
    /// available.
    fn add_one(&mut self, c: &mut Cursor) {
        let (addr, len, writable) = (c.u64(), c.u32(), c.u8() & 1 != 0);
        let any_free = self.free_count() > 0;
        let got = self.free.alloc();
        let Some(id) = got else {
            assert!(
                !any_free,
                "R4: the free list gave nothing with descriptors free"
            );
            return;
        };
        let at = usize::from(id);
        assert!(
            self.owners.get(at) == Some(&Owner::Free),
            "R4: the free list gave descriptor {id}, which is not free or not in it"
        );
        self.owners[at] = Owner::Chain(id);
        self.lengths[at] = 1;
        self.returned[at] = false;
        Descriptor {
            addr,
            len,
            flags: if writable { F_WRITE } else { 0 },
            next: 0,
        }
        .write(&mut self.table, at);
        self.check_members("Descriptor::write");
        self.publish(id);
    }

    /// The device returns a chain in flight that it has not returned, as a conforming device
    /// does.
    fn complete(&mut self, c: &mut Cursor) {
        let heads: Vec<u16> = (0..self.descs as u16)
            .filter(|&h| {
                let at = usize::from(h);
                self.owners[at] == Owner::Chain(h) && !self.returned[at]
            })
            .collect();
        let (pick, len) = (c.u8(), c.u32());
        if let Some(&head) = heads.get(usize::from(pick) % heads.len().max(1)) {
            let index = virtqueue::used_idx(&self.used);
            virtqueue::used_push(&mut self.used, self.size, index, head, len);
            self.returned[usize::from(head)] = true;
            self.check("used_push");
        }
    }

    /// The device writes up to eight bytes anywhere in one of the three rings.
    fn tamper(&mut self, c: &mut Cursor) {
        let which = c.u8() % 3;
        let at = usize::from(c.u16());
        let bytes: [u8; 8] = c.bytes();
        let n = 1 + usize::from(c.u8() % 8);
        let ring = match which {
            0 => &mut self.table,
            1 => &mut self.avail,
            _ => &mut self.used,
        };
        let at = at % ring.bytes.len();
        let end = (at + n).min(ring.bytes.len());
        ring.bytes[at..end].copy_from_slice(&bytes[..end - at]);
    }

    /// Reaps the used ring and checks R3 against what the device left, before the call.
    fn reap(&mut self) -> Vec<(u32, u32)> {
        let used = self.used.bytes.clone();
        let last = self.last_used;
        let mut got = Vec::new();
        let result = virtqueue::reap(&self.used, self.size, &mut self.last_used, |id, len| {
            got.push((id, len));
        });
        check_inside([&self.table, &self.avail, &self.used], "reap");
        check_reap(&used, self.size, last, self.last_used, result, &got);
        got
    }

    /// The library's chain path: each completed id freed with `free_chain`.
    fn reap_chains(&mut self) {
        for (id, _) in self.reap() {
            let Ok(head) = u16::try_from(id) else {
                continue;
            };
            let reached = chain_walk(&self.table.bytes, &self.owners, self.size, head);
            let freed = virtqueue::free_chain(&mut self.free, &self.table, self.size, head);
            check_freed(&self.table.bytes, &self.owners, self.size, head, freed);
            for &i in &reached {
                self.owners[usize::from(i)] = Owner::Free;
            }
            self.check_members("free_chain");
        }
    }

    /// `virtionet`'s path: an id frees its descriptor only if that descriptor is in flight as
    /// one; any other id is consumed and freed nowhere.
    fn reap_singles(&mut self) {
        for (id, _) in self.reap() {
            let Some(at) = usize::try_from(id).ok().filter(|&at| at < self.descs) else {
                continue;
            };
            if self.owners[at] == Owner::Chain(at as u16) && self.lengths[at] == 1 {
                assert!(
                    self.free.free(at as u16),
                    "R4: descriptor {at}, in flight, could not be freed"
                );
                self.owners[at] = Owner::Free;
            } else {
                // Freeing what is free must be refused, so nothing enters the list twice.
                let free = self.owners[at] == Owner::Free;
                if free {
                    assert!(
                        !self.free.free(at as u16),
                        "R4: descriptor {at} was freed twice"
                    );
                }
            }
            self.check_members("FreeList::free");
        }
    }

    fn read_at(&mut self, c: &mut Cursor) {
        let i = c.u32() as usize;
        check_get(&self.table.bytes, i, Descriptor::get(&self.table, i));
        let slot = usize::from(c.u16()) % self.size;
        assert_eq!(
            virtqueue::avail_ring(&self.avail, slot),
            le(&self.avail.bytes, 4 + 2 * slot, 2) as u16,
            "R5: available entry {slot}"
        );
        let (published, last) = (c.u16(), c.u16());
        check_advance(
            published,
            last,
            self.size,
            virtqueue::used_advance(published, last, self.size),
        );
        self.check("a read");
    }
}

/// One input.
pub fn exercise(data: &[u8]) {
    let mut c = Cursor::new(data);
    let device_max = c.u16();
    let size = virtqueue::queue_size(device_max, LIMIT);
    check_queue_size(device_max, size);
    let Some(size) = size else {
        return;
    };
    let mut q = Queue::new(size, c.u8());
    for _ in 0..STEPS {
        if c.is_empty() {
            break;
        }
        match c.u8() % 8 {
            0 => q.add_chain(&mut c),
            1 | 2 => q.add_one(&mut c),
            3 => q.complete(&mut c),
            4 => q.tamper(&mut c),
            5 => q.reap_chains(),
            6 => q.reap_singles(),
            _ => q.read_at(&mut c),
        }
    }
}

// --- Seeds ---

fn step_one(s: &mut Vec<u8>, addr: u64, len: u32, writable: bool) {
    s.push(1);
    s.extend(addr.to_le_bytes());
    s.extend(len.to_le_bytes());
    s.push(u8::from(writable));
}

fn step_chain(s: &mut Vec<u8>, buffers: &[(u64, u32, bool)]) {
    s.push(0);
    s.push(buffers.len() as u8 - 1);
    for &(addr, len, writable) in buffers {
        s.extend(addr.to_le_bytes());
        s.extend(len.to_le_bytes());
        s.push(u8::from(writable));
    }
}

fn step_complete(s: &mut Vec<u8>, pick: u8, len: u32) {
    s.push(3);
    s.push(pick);
    s.extend(len.to_le_bytes());
}

/// The device writes `n` bytes of `value` at `at` of ring `which` (0 the descriptor table, 1
/// the available ring, 2 the used ring).
fn step_tamper(s: &mut Vec<u8>, which: u8, at: u16, value: u64, n: u8) {
    s.extend([4, which]);
    s.extend(at.to_le_bytes());
    s.extend(value.to_le_bytes());
    s.push(n - 1);
}

/// The committed seeds: queues of 1, 2, 256 and 1,024 offered (256 run), and none (3); singles
/// posted and returned as `virtionet` does; chains returned through `free_chain`; a device that
/// rewrites the used index and a descriptor's link; and reads at the tables' ends.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut seeds = Vec::new();
    // 256 offered: post four receive buffers, the device returns two, reap them.
    let mut s = 256u16.to_le_bytes().to_vec();
    s.push(1); // page-sized rings, as virtionet's
    for k in 0..4u64 {
        step_one(&mut s, 0x10_0000 + k * 0x1000, 1526, true);
    }
    step_complete(&mut s, 0, 60);
    step_complete(&mut s, 1, 1526);
    s.push(6);
    seeds.push(s);
    // 2 offered: chains, completed and freed, and one too many.
    let mut s = 2u16.to_le_bytes().to_vec();
    s.push(0);
    step_chain(&mut s, &[(0x2000, 12, false), (0x3000, 1514, false)]);
    step_chain(&mut s, &[(0x4000, 12, false)]);
    step_complete(&mut s, 0, 0);
    s.push(5);
    step_chain(&mut s, &[(0x4000, 12, false)]);
    seeds.push(s);
    // 1 offered: one descriptor, round and round.
    let mut s = 1u16.to_le_bytes().to_vec();
    s.push(0);
    for _ in 0..3 {
        step_one(&mut s, 0x5000, 64, true);
        step_complete(&mut s, 0, 64);
        s.push(6);
    }
    seeds.push(s);
    // 1,024 offered, run at 256: a hostile device moves the used index far ahead (a fault),
    // puts it back, then links the first chain's middle descriptor to the second chain's head
    // before it returns the first.
    let mut s = 1024u16.to_le_bytes().to_vec();
    s.push(0);
    step_chain(
        &mut s,
        &[(0x6000, 16, false), (0x7000, 16, true), (0x8000, 16, true)],
    );
    step_chain(&mut s, &[(0x9000, 16, false), (0xA000, 16, true)]);
    step_tamper(&mut s, 2, 2, 0x0200, 2);
    s.push(5);
    step_tamper(&mut s, 2, 2, 0, 2);
    step_tamper(&mut s, 0, 30, 3, 2);
    step_complete(&mut s, 0, 0);
    s.push(5);
    seeds.push(s);
    // Reads at the tables' ends.
    let mut s = 4u16.to_le_bytes().to_vec();
    s.push(0);
    s.push(7);
    s.extend(3u32.to_le_bytes());
    s.extend(3u16.to_le_bytes());
    s.extend(4u16.to_le_bytes());
    s.extend(0u16.to_le_bytes());
    s.push(7);
    s.extend(4u32.to_le_bytes());
    s.extend(0u16.to_le_bytes());
    s.extend(5u16.to_le_bytes());
    s.extend(0u16.to_le_bytes());
    seeds.push(s);
    seeds.push(3u16.to_le_bytes().to_vec());
    // virtionet's transmit ring: a queue of 256 in page-sized rings, with 4 descriptors. A fifth
    // buffer finds none free; the device returns two; the driver reaps them.
    let mut s = 256u16.to_le_bytes().to_vec();
    s.push(3);
    for k in 0..5u64 {
        step_one(&mut s, 0x20_0000 + k * 0x1000, 1526, false);
    }
    step_complete(&mut s, 1, 0);
    step_complete(&mut s, 0, 0);
    s.push(6);
    seeds.push(s);
    seeds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_seeds_are_current() {
        crate::devices::check_seeds("virtqueue", &seeds());
    }

    #[test]
    fn every_seed_runs_clean() {
        for seed in seeds() {
            exercise(&seed);
        }
        exercise(&[]);
        exercise(&[0xFF; 64]);
    }

    #[test]
    fn the_hostile_seed_reaches_the_fault_and_the_relinked_chain() {
        let s = &seeds()[3];
        let mut c = Cursor::new(s);
        let size = virtqueue::queue_size(c.u16(), LIMIT).unwrap();
        assert_eq!(size, 256);
        let mut q = Queue::new(size, c.u8());
        for _ in 0..2 {
            assert_eq!(c.u8(), 0);
            q.add_chain(&mut c);
        }
        assert_eq!(c.u8(), 4);
        q.tamper(&mut c);
        assert_eq!(le(&q.used.bytes, 2, 2), 0x200);
        assert_eq!(c.u8(), 5);
        q.reap_chains();
        assert_eq!(q.last_used, 0, "the fault consumed nothing");
        for _ in 0..2 {
            assert_eq!(c.u8(), 4);
            q.tamper(&mut c);
        }
        assert_eq!(c.u8(), 3);
        q.complete(&mut c);
        assert_eq!(c.u8(), 5);
        let free = q.free.available();
        q.reap_chains();
        // The walk from the first chain's head follows the device's link into the second chain:
        // descriptors 0, 1, 3 and 4. Descriptor 2 is left behind, and the second chain's
        // descriptors are freed while it is in flight; the library promises only that the walk
        // ends and frees nothing twice.
        assert_eq!(q.free.available(), free + 4);
        assert_eq!(q.owners[2], Owner::Chain(0));
    }

    #[test]
    #[should_panic(expected = "R2")]
    fn an_access_past_the_ring_fails_r2() {
        let m = Memory::new(8);
        let _ = m.read_u32(6);
        check_inside([&m, &Memory::new(1), &Memory::new(1)], "a test");
    }

    #[test]
    #[should_panic(expected = "R3")]
    fn an_advance_past_the_ring_taken_fails_r3() {
        check_advance(10, 0, 8, Ok(10));
    }

    #[test]
    #[should_panic(expected = "R5")]
    fn a_queue_size_that_is_not_a_power_of_two_fails_r5() {
        check_queue_size(100, Some(100));
    }

    #[test]
    #[should_panic(expected = "R5")]
    fn a_descriptor_read_past_the_table_fails_r5() {
        let table = vec![0u8; 32];
        check_get(&table, 2, Some(entry(&table, 1)));
    }

    #[test]
    #[should_panic(expected = "R4")]
    fn a_free_list_that_has_lost_a_descriptor_fails_r4() {
        let mut q = Queue::new(4, 0);
        let _ = q.free.alloc();
        q.check("a test");
    }

    #[test]
    #[should_panic(expected = "R4")]
    fn a_free_list_holding_the_wrong_descriptor_fails_r4() {
        let mut q = Queue::new(4, 0);
        // The list gives descriptor 0, but the model believes 3 was handed out instead.
        let _ = q.free.alloc();
        q.owners[3] = Owner::Chain(3);
        q.check_members("a test");
    }

    #[test]
    fn the_transmit_seed_runs_out_of_descriptors() {
        let s = seeds().pop().unwrap();
        let mut c = Cursor::new(&s);
        let size = virtqueue::queue_size(c.u16(), LIMIT).unwrap();
        let mut q = Queue::new(size, c.u8());
        assert_eq!(
            (q.descs, q.table.bytes.len(), q.used.bytes.len()),
            (4, PAGE, PAGE)
        );
        for _ in 0..5 {
            assert_eq!(c.u8(), 1);
            q.add_one(&mut c);
        }
        assert_eq!(q.free.available(), 0);
    }

    #[test]
    #[should_panic(expected = "R2")]
    fn a_misaligned_access_fails_r2() {
        let m = Memory::new(16);
        let _ = m.read_u32(2);
        check_inside([&m, &Memory::new(1), &Memory::new(1)], "a test");
    }

    #[test]
    #[should_panic(expected = "R3")]
    fn a_reap_that_skipped_an_entry_fails_r3() {
        let mut used = vec![0u8; virtqueue::used_bytes(4)];
        used[2] = 2; // two entries published
        check_reap(&used, 4, 0, 2, Ok(2), &[(0, 0)]);
    }

    #[test]
    #[should_panic(expected = "R4")]
    fn a_chain_freed_short_fails_r4() {
        let mut table = vec![0u8; virtqueue::desc_bytes(4)];
        let link = |table: &mut Vec<u8>, i: usize, next: u16| {
            table[16 * i + 12..16 * i + 14].copy_from_slice(&F_NEXT.to_le_bytes());
            table[16 * i + 14..16 * i + 16].copy_from_slice(&next.to_le_bytes());
        };
        link(&mut table, 0, 1);
        let owners = [Owner::Chain(0), Owner::Chain(0), Owner::Free, Owner::Free];
        check_freed(&table, &owners, 4, 0, 1);
    }

    #[test]
    #[should_panic(expected = "R4")]
    fn a_chain_that_wrote_outside_itself_fails_r4() {
        let before = vec![0u8; virtqueue::desc_bytes(4)];
        let mut after = before.clone();
        after[0..8].copy_from_slice(&0x1000u64.to_le_bytes());
        after[48] = 1; // descriptor 3, which is not in the chain
        let buffer = Buffer {
            addr: 0x1000,
            len: 0,
            device_writable: false,
        };
        check_added(&before, &after, &[Owner::Free; 4], &[buffer], 0);
    }
}
