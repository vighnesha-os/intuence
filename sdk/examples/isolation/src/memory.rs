//! The two things in this example that ordinary Rust does not allow, so each is marked `unsafe`
//! and says why it is here: a read the compiler may not answer by itself, and the write that
//! breaks the rule.

use core::sync::atomic::AtomicU64;

/// Where `number` is in this process's memory.
pub(crate) fn address_of(number: &AtomicU64) -> u64 {
    number.as_ptr().expose_provenance() as u64
}

/// Reads `number` from memory, really.
///
/// A compiler may skip a read when it can work out the answer: nothing in this program ever
/// changes the number, so it could print "42" without looking, and "still 42" would prove
/// nothing. A **volatile** read must be made, each time, from the memory itself.
pub(crate) fn read(number: &AtomicU64) -> u64 {
    // SAFETY: the pointer is the number's own, so it is valid and aligned for as long as the
    // reference is. Nothing in this process writes to it.
    unsafe { number.as_ptr().read_volatile() }
}

/// Writes `value` at `address`, whatever is there. This breaks the rule on purpose.
pub(crate) fn write_at(address: u64, value: u64) {
    let target = core::ptr::with_exposed_provenance_mut::<u64>(address as usize);
    // SAFETY: none is claimed. The address is in another process's memory, and this process has
    // nothing there, so the write is meant to fail: the processor stops it, and the kernel ends
    // this process before anything is written.
    unsafe { target.write_volatile(value) }
}
