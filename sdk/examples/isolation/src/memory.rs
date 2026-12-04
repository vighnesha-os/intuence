//! The two things in this example that ordinary Rust does not allow, so each is marked `unsafe`
//! and says why it is here: a read the compiler may not answer by itself, and the write that
//! breaks the rule.

use core::sync::atomic::AtomicU64;

/// Where `number` is in this process's memory.
pub(crate) fn address_of(number: &AtomicU64) -> u64 {
    number.as_ptr().addr() as u64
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

/// Writes `value` at `address`, an address of another process. This breaks the rule on purpose.
///
/// The address must be a multiple of 8, and this process must have nothing there. B calls this
/// once, with the address of A's number, for which both are so.
pub(crate) fn write_at(address: u64, value: u64) {
    let target = core::ptr::without_provenance_mut::<u64>(address as usize);
    // SAFETY: Rust allows a volatile write to an address where the program has nothing of its
    // own, and allows it to be stopped there, if that ends the program at once (the documentation
    // of `write_volatile`). Both are so: this process has nothing at the address, the processor
    // stops the write before anything is written, and the kernel ends this process. The address is
    // aligned.
    unsafe { target.write_volatile(value) }
}
