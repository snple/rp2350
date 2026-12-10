//! SYSINFO (System Information) HAL for RP2350
//!
//! This module provides read-only access to chip identification and platform
//! information for the RP2350.
//!
//! ## Features
//!
//! - Chip ID (JEDEC JEP-106 compliant)
//! - Package selection
//! - Platform identification (ASIC, FPGA, simulation)
//! - Chip git reference
//!
//! ## Example
//!
//! ```ignore
//! use rp2350::sysinfo::{self, Platform};
//!
//! // Get chip ID information
//! let chip_id = sysinfo::chip_id();
//! let part = sysinfo::part();
//! let revision = sysinfo::revision();
//!
//! // Check platform
//! if sysinfo::platform() == Some(Platform::Asic) {
//!     // Running on real hardware
//! }
//! ```

/// The package variant of this chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Package {
    /// RP2350A (QFN-60)
    Rp2350a,
    /// RP2350B (QFN-80)
    Rp2350b,
}

/// The environment the code is running on.
///
/// Post-production chips always report [`Platform::Asic`]; the simulation
/// variants are only meaningful during pre-production development.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Platform {
    /// Real silicon.
    Asic,
    /// FPGA build.
    Fpga,
    /// HDL (RTL) simulation.
    HdlSim,
    /// Batch simulation.
    BatchSim,
    /// Gate-level simulation.
    GateSim,
}

#[inline(always)]
const fn sysinfo() -> rp2350_pac::SYSINFO {
    // SAFETY: SYSINFO is a read-only, always-present register block.
    unsafe { rp2350_pac::SYSINFO::steal() }
}

/// Get the raw chip ID register value
#[inline]
pub fn chip_id() -> u32 {
    sysinfo().chip_id.read_bits()
}

/// Get the chip revision (bits 31:28)
#[inline]
pub fn revision() -> u8 {
    sysinfo().chip_id.revision() as u8
}

/// Get the chip part number (bits 27:12)
#[inline]
pub fn part() -> u16 {
    sysinfo().chip_id.part() as u16
}

/// Get the manufacturer ID (bits 11:1)
#[inline]
pub fn manufacturer() -> u16 {
    sysinfo().chip_id.manufacturer() as u16
}

// ========================================================================
// Package Selection
// ========================================================================

/// Get the package variant of this chip.
///
/// `PACKAGE_SEL[0]` is `0` for RP2350A (QFN-60) and `1` for
/// RP2350B (QFN-80).
#[inline]
pub fn package() -> Package {
    if sysinfo().package_sel.package_sel() {
        Package::Rp2350b
    } else {
        Package::Rp2350a
    }
}

// ========================================================================
// Platform
// ========================================================================

/// Get the environment this code is running on.
///
/// Returns `None` if the `PLATFORM` register holds no known value (all
/// five platform bits clear); use [`platform_raw`] to inspect the raw
/// bits in that case.
#[inline]
pub fn platform() -> Option<Platform> {
    let s = sysinfo();
    let p = &s.platform;
    if p.asic() {
        Some(Platform::Asic)
    } else if p.fpga() {
        Some(Platform::Fpga)
    } else if p.hdlsim() {
        Some(Platform::HdlSim)
    } else if p.batchsim() {
        Some(Platform::BatchSim)
    } else if p.gatesim() {
        Some(Platform::GateSim)
    } else {
        None
    }
}

/// Get the raw platform register value.
#[inline]
pub fn platform_raw() -> u32 {
    sysinfo().platform.read_bits()
}

// ========================================================================
// Git Reference
// ========================================================================

/// Get the chip source git hash
///
/// This is used to identify the chip version.
#[inline]
pub fn gitref() -> u32 {
    sysinfo().gitref_rp2350.read_bits()
}
