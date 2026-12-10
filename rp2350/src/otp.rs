//! OTP (One-Time Programmable memory) HAL for RP2350
//!
//! The RP2350 stores a fixed set of factory-programmed and user-programmed
//! values in OTP. This module provides read-only access to the *predefined*
//! data layout ([`rp2350_pac::OTP_DATA`]), which includes the unique chip
//! identifier and the package GPIO count.
//!
//! Programming OTP is deliberately out of scope here — use the raw
//! [`rp2350_pac::OTP`] / [`rp2350_pac::OTP_DATA_RAW`] registers for that.
//!
//! ## Example
//!
//! ```ignore
//! use rp2350::otp;
//!
//! let id = otp::chip_id();
//! let gpios = otp::num_gpios();
//! ```

#[inline(always)]
const fn otp() -> rp2350_pac::OTP_DATA {
    // SAFETY: OTP_DATA is a read-only, always-present register block.
    unsafe { rp2350_pac::OTP_DATA::steal() }
}

/// The 64-bit unique chip identifier, assembled from the four `CHIPID`
/// rows (each holding 16 bits).
#[inline]
pub fn chip_id() -> u64 {
    let d = otp();
    (d.chipid0.chipid0() as u64)
        | ((d.chipid1.chipid1() as u64) << 16)
        | ((d.chipid2.chipid2() as u64) << 32)
        | ((d.chipid3.chipid3() as u64) << 48)
}

/// Number of GPIOs on the package, as recorded in OTP.
#[inline]
pub fn num_gpios() -> u16 {
    otp().num_gpios.num_gpios() as u16
}
