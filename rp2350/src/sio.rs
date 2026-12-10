//! Single-cycle IO (SIO) driver for RP2350
//!
//! The SIO provides core-local and inter-core hardware for the two processors,
//! with single-cycle access. This includes:
//!
//! - GPIO input/output with atomic set/clear/xor
//! - Inter-core FIFOs (see [`crate::multicore::fifo`])
//! - Inter-core doorbells (see [`crate::multicore::doorbell`])
//! - Hardware spinlocks (see [`crate::multicore::spinlock`])
//! - Interpolators for fast hardware-accelerated math (see [`crate::interp`])
//!
//! ## Security Mode
//!
//! RP2350 has two SIO register sets:
//! - **SIO** (`0xd000_0000`): Secure access — full control of all GPIOs
//! - **SIO_NS** (`0xd002_0000`): Non-Secure access — Secure-only GPIOs are hidden
//!
//! This module always uses Secure mode (`SIO` at `0xd000_0000`).
//!
//! ## Usage
//!
//! SIO is a stateless, shared, core-local peripheral. It is always mapped
//! and requires no ownership or initialization:
//!
//! ```ignore
//! use rp2350::gpio::{Gpio, Pins};
//! use rp2350::Peripherals;
//! use rp2350::interp;
//! use rp2350::multicore::spinlock::Spinlock;
//! use rp2350::sio;
//!
//! let dp = Peripherals::take().unwrap();
//! let pins = Pins::init(dp.IO_BANK0, dp.PADS_BANK0);
//! pins.pin::<25>().into_output();
//!
//! // Read current core ID
//! let core = sio::core_id();
//!
//! // GPIO operations use the runtime-indexed GPIO accessor.
//! // SAFETY: GPIO 25 was configured for SIO output above.
//! let gpio = unsafe { Gpio::steal() };
//! gpio.set_high(25);      // Set GPIO 25 high
//! gpio.set_low(25);       // Set GPIO 25 low
//! let input = gpio.get(25);
//!
//! // Mask-level operations for batch control
//! gpio.set_mask_low(1 << 25); // Set GPIO 25 high (low bank mask)
//!
//! // Spinlock
//! {
//!     let _lock = Spinlock::<0>::acquire();
//!     // Critical section protected by spinlock 0
//! }
//!
//! // Interpolators live in their own module
//! let interp0 = interp::interp0();
//! interp0.lane0().set_accumulator(100);
//! ```

#![allow(clippy::identity_op)]

/// Steal the SIO register block.
///
/// SIO is always mapped, shared and core-local; there is no owner and no
/// initialization step, so every accessor goes through this one handle.
#[inline(always)]
pub(crate) const fn sio() -> rp2350_pac::SIO {
    unsafe { rp2350_pac::SIO::steal() }
}

// ============================================================================
// Core information
// ============================================================================

/// Get the current core's ID (0 or 1).
#[inline]
pub fn core_id() -> u32 {
    sio().cpuid.cpuid()
}
