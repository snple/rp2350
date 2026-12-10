//! Inter-core doorbells.
//!
//! RP2350 provides 8 doorbell bits (0-7) in each direction. Doorbells are
//! accumulative: they can be posted multiple times but only need to be handled
//! once.
//!
//! Hardware model:
//!
//! - `out` registers are written by this core and visible on the other core.
//! - `in` registers are written by the other core and read by this core.
//! - Writing to `DOORBELL_OUT_SET` asserts the corresponding bits in the other
//!   core's `DOORBELL_IN_CLR`, raising its `SIO_IRQ_BELL` if enabled.
//!
//! The typical interrupt-handler flow is:
//!
//! 1. Read [`status()`] (the pending mask).
//! 2. Process the asserted bits.
//! 3. Acknowledge with [`clear_local()`].
//!
//! ```ignore
//! use rp2350::multicore::doorbell;
//!
//! // Core 0: signal Core 1
//! doorbell::signal(0);
//!
//! // Core 1: wait, then acknowledge
//! doorbell::wait(0);
//! ```

use crate::sio::sio;

/// Number of available doorbell bits.
pub const COUNT: u8 = 8;

/// Assert doorbell bits on the **other** core.
///
/// Writing `1` to a bit in `mask` sets the corresponding doorbell on the
/// remote core and raises its `SIO_IRQ_BELL` interrupt if enabled.
#[inline]
pub fn set_remote(mask: u8) {
    sio().doorbell_out_set.write_bits(mask as u32);
    // Wake a core blocked in `wait()` even without the IRQ.
    rp2350_rt::asm::sev();
}

/// De-assert doorbell bits previously posted to the other core.
///
/// This is intended for debugging and initialisation only: the normal flow is
/// for the receiving core to acknowledge via [`clear_local`].
#[inline]
pub fn clear_remote(mask: u8) {
    sio().doorbell_out_clr.write_bits(mask as u32);
}

/// Read the status of doorbells currently posted to the other core.
#[inline]
pub fn remote_status() -> u8 {
    sio().doorbell_out_set.read_bits() as u8
}

/// Assert doorbell bits on this core (self-trigger).
#[inline]
pub fn set_local(mask: u8) {
    sio().doorbell_in_set.write_bits(mask as u32);
}

/// De-assert doorbell bits on this core.
#[inline]
pub fn clear_local(mask: u8) {
    sio().doorbell_in_clr.write_bits(mask as u32);
}

/// Read the pending doorbell status on this core.
#[inline]
pub fn status() -> u8 {
    sio().doorbell_in_clr.read_bits() as u8
}

/// Check if a specific doorbell index is pending on this core.
#[inline]
pub fn is_pending(doorbell: u8) -> bool {
    debug_assert!(doorbell < COUNT);
    (status() & (1 << doorbell)) != 0
}

/// Signal the other core on a specific doorbell.
#[inline]
pub fn signal(doorbell: u8) {
    debug_assert!(doorbell < COUNT);
    set_remote(1 << doorbell);
}

/// Wait for a signal from the other core on a specific doorbell, then clear it.
#[inline]
pub fn wait(doorbell: u8) {
    debug_assert!(doorbell < COUNT);
    while !is_pending(doorbell) {
        rp2350_rt::asm::wfe();
    }
    clear_local(1 << doorbell);
}
