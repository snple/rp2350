//! Runtime-indexed GPIO interrupt access.
//!
//! [`Pin<N>`](super::Pin) specialises each operation for a compile-time pin
//! number, so register selection is resolved entirely at compile time.
//! Interrupt handlers often only have a pin number at runtime (for example,
//! one obtained from a board table), so this module provides the same
//! operations indexed by a `u32` pin number. It trades the constant folding
//! for runtime dispatch: prefer `Pin<N>` when the pin is known at compile time.
//!
//! # Status vs. acknowledgement
//!
//! - [`flags`] and [`status`] read `PROC0_INTS`, which is `INTR` masked by the
//!   processor-0 enables (`PROC0_INTE`). This is what the NVIC interrupt is
//!   derived from.
//! - [`clear`] and [`clear_all`] write to the raw `INTR` register. `INTR` is
//!   write-1-to-clear, and these functions do not test the bits first, so they
//!   also discard edges that arrived while the condition was disabled.
//!
//! Only processor 0 is handled, matching the [`Pin<N>`](super::Pin) methods.
//! The bank registers are shared, so clearing a pin clears it for any other
//! consumer of the same pin (for example the other core); callers must
//! coordinate that themselves.
//!
//! # Example
//!
//! ```ignore
//! use rp2350::gpio::{irq, EdgeLevel};
//!
//! #[bind(IO_IRQ_BANK0)]
//! fn io_irq_bank0() {
//!     if irq::check_and_clear(16, EdgeLevel::EdgeHigh) {
//!         // Handle the rising edge on GPIO 16.
//!     }
//! }
//! ```

use super::{EdgeLevel, assert_pin, io_bank};

/// Map an edge/level condition to its bit position within a pin's 4-bit field.
#[inline(always)]
const fn condition_bit(edge: EdgeLevel) -> u32 {
    match edge {
        EdgeLevel::LevelLow => 0,
        EdgeLevel::LevelHigh => 1,
        EdgeLevel::EdgeLow => 2,
        EdgeLevel::EdgeHigh => 3,
    }
}

/// Bit mask for one condition of one pin in the bank-wide registers.
#[inline(always)]
fn bit_mask(pin: u32, edge: EdgeLevel) -> u32 {
    1 << ((pin % 8) * 4 + condition_bit(edge))
}

/// Read all pending (enabled) conditions for `pin`.
///
/// Returns bits `[3:0] = EDGE_HIGH | EDGE_LOW | LEVEL_HIGH | LEVEL_LOW`.
#[inline]
pub fn flags(pin: u32) -> u32 {
    assert_pin(pin);
    let io = io_bank();
    let status = match pin / 8 {
        0 => io.proc0_ints0.read_bits(),
        1 => io.proc0_ints1.read_bits(),
        2 => io.proc0_ints2.read_bits(),
        3 => io.proc0_ints3.read_bits(),
        4 => io.proc0_ints4.read_bits(),
        5 => io.proc0_ints5.read_bits(),
        _ => 0,
    };
    (status >> ((pin % 8) * 4)) & 0xF
}

/// Return whether one condition of `pin` is pending and enabled.
#[inline]
pub fn status(pin: u32, edge: EdgeLevel) -> bool {
    flags(pin) & (1 << condition_bit(edge)) != 0
}

/// Acknowledge one condition of `pin` by writing the raw `INTR` bit.
///
/// This does not read the status first, so it also clears an edge that was
/// latched while the condition was disabled.
#[inline]
pub fn clear(pin: u32, edge: EdgeLevel) {
    assert_pin(pin);
    let bit = bit_mask(pin, edge);
    let io = io_bank();
    match pin / 8 {
        0 => io.intr0.write_bits(bit),
        1 => io.intr1.write_bits(bit),
        2 => io.intr2.write_bits(bit),
        3 => io.intr3.write_bits(bit),
        4 => io.intr4.write_bits(bit),
        5 => io.intr5.write_bits(bit),
        _ => {}
    }
}

/// Acknowledge all four conditions of `pin`.
///
/// Level bits are read-only in `INTR`, so writing them has no effect.
#[inline]
pub fn clear_all(pin: u32) {
    assert_pin(pin);
    let mask = 0xF << ((pin % 8) * 4);
    let io = io_bank();
    match pin / 8 {
        0 => io.intr0.write_bits(mask),
        1 => io.intr1.write_bits(mask),
        2 => io.intr2.write_bits(mask),
        3 => io.intr3.write_bits(mask),
        4 => io.intr4.write_bits(mask),
        5 => io.intr5.write_bits(mask),
        _ => {}
    }
}

/// Check and acknowledge one condition in a single call.
///
/// Returns `true` if the condition was pending (and is now cleared).
#[inline]
pub fn check_and_clear(pin: u32, edge: EdgeLevel) -> bool {
    if status(pin, edge) {
        clear(pin, edge);
        true
    } else {
        false
    }
}

/// Disable all four conditions of `pin` for processor 0.
#[inline]
pub fn disable_all(pin: u32) {
    assert_pin(pin);
    let mask = 0xF << ((pin % 8) * 4);
    let io = io_bank();
    match pin / 8 {
        0 => io.proc0_inte0.clr_bits(mask),
        1 => io.proc0_inte1.clr_bits(mask),
        2 => io.proc0_inte2.clr_bits(mask),
        3 => io.proc0_inte3.clr_bits(mask),
        4 => io.proc0_inte4.clr_bits(mask),
        5 => io.proc0_inte5.clr_bits(mask),
        _ => {}
    }
}

/// Enable one interrupt condition of `pin` for processor 0.
#[inline]
pub fn enable(pin: u32, edge: EdgeLevel) {
    assert_pin(pin);
    let bit = bit_mask(pin, edge);
    let io = io_bank();
    match pin / 8 {
        0 => io.proc0_inte0.set_bits(bit),
        1 => io.proc0_inte1.set_bits(bit),
        2 => io.proc0_inte2.set_bits(bit),
        3 => io.proc0_inte3.set_bits(bit),
        4 => io.proc0_inte4.set_bits(bit),
        5 => io.proc0_inte5.set_bits(bit),
        _ => {}
    }
}

/// Disable one interrupt condition of `pin` for processor 0.
#[inline]
pub fn disable(pin: u32, edge: EdgeLevel) {
    assert_pin(pin);
    let bit = bit_mask(pin, edge);
    let io = io_bank();
    match pin / 8 {
        0 => io.proc0_inte0.clr_bits(bit),
        1 => io.proc0_inte1.clr_bits(bit),
        2 => io.proc0_inte2.clr_bits(bit),
        3 => io.proc0_inte3.clr_bits(bit),
        4 => io.proc0_inte4.clr_bits(bit),
        5 => io.proc0_inte5.clr_bits(bit),
        _ => {}
    }
}
