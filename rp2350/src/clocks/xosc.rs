//! Crystal Oscillator (XOSC) HAL for RP2350
//!
//! This module provides a safe interface for controlling the crystal oscillator.
//! The XOSC provides a stable clock source derived from an external crystal or,
//! alternatively, from a single-ended CMOS clock driven into XIN.
//!
//! ## Crystal example
//!
//! ```ignore
//! use rp2350::clocks::xosc::{Xosc, FrequencyRange};
//! use rp2350_pac::XOSC;
//!
//! // Get XOSC peripheral
//! let xosc_pac = unsafe { XOSC::steal() };
//!
//! // Initialize XOSC with a 12 MHz crystal (default for Pico 2)
//! let xosc = Xosc::init(xosc_pac, 12_000_000);
//!
//! // Wait for XOSC to stabilize
//! xosc.wait_stable();
//!
//! // Check if stable
//! if xosc.is_stable() {
//!     // XOSC is ready to use
//! }
//! ```
//!
//! ## Active oscillator (external clock) example
//!
//! An active oscillator can drive XIN directly instead of a crystal:
//!
//! - connect the oscillator output to XIN,
//! - leave XOUT unconnected,
//! - remove the crystal and its load capacitors,
//! - drive a single-ended CMOS square wave at IOVDD level, 50 MHz maximum.
//!
//! The PLLs require at least 5 MHz, and `clk_ref` is limited to 25 MHz; use
//! the `clk_ref` divider when feeding a faster reference.
//!
//! RP2350 has no separate "XIN bypass" bit. Enabling the XOSC cell
//! (`CTRL.ENABLE`) is what passes XIN through to the clock tree, so the
//! datasheet's "configure the XOSC to pass through the XIN signal" means the
//! normal enable sequence. `CTRL.FREQ_RANGE` is not required for a CMOS input
//! (datasheet section 8.2.2), but setting it is harmless and keeps
//! `STATUS.FREQ_RANGE` consistent.
//!
//! The register sequence is identical to the crystal case, so the same
//! [`Xosc::init`] is used:
//!
//! ```ignore
//! // 12 MHz active oscillator wired to XIN
//! let xosc = Xosc::init(xosc_pac, 12_000_000);
//! ```
//!
//! The BOOTSEL bootrom assumes a 12 MHz XOSC. If the external clock runs at a
//! different frequency and USB/UART boot is required, the PLL and XOSC
//! parameters must be programmed into OTP (`BOOTSEL_PLL_CFG` /
//! `BOOTSEL_XOSC_CFG`).

use rp2350_pac::{
    XOSC,
    xosc::{Ctrl, Dormant},
};

use crate::Steal;

/// Default XOSC frequency for Pico 2 board (12 MHz)
pub const XOSC_HZ: u32 = 12_000_000;

/// Startup delay multiplier (1 = normal, increase for noisy environments)
pub const STARTUP_DELAY_MULTIPLIER: u32 = 1;

/// Generous spin bound for XOSC stabilization waits.
///
/// The hardware asserts STABLE after `startup_delay` XOSC cycles, which scales
/// with [`STARTUP_DELAY_MULTIPLIER`] and the crystal frequency, so the default
/// [`crate::spin::SPIN_TIMEOUT`] could false-trigger on a raised multiplier.
/// This bound (~2 s at the boot-time 12 MHz clock) covers any realistic
/// startup delay while still guarding against a dead oscillator.
const XOSC_STABLE_TIMEOUT_SPINS: u32 = 8_000_000;

/// Crystal oscillator frequency range selection
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum FrequencyRange {
    /// 1-15 MHz (default for 12 MHz crystal)
    Range1_15MHz = 0,
    /// 10-30 MHz
    Range10_30MHz = 1,
    /// 25-60 MHz
    Range25_60MHz = 2,
    /// 40-100 MHz
    Range40_100MHz = 3,
}

impl FrequencyRange {
    /// Get the register value for this frequency range
    #[inline]
    pub const fn to_bits(self) -> u32 {
        match self {
            FrequencyRange::Range1_15MHz => 0xaa0,   // 2720
            FrequencyRange::Range10_30MHz => 0xaa1,  // 2721
            FrequencyRange::Range25_60MHz => 0xaa2,  // 2722
            FrequencyRange::Range40_100MHz => 0xaa3, // 2723
        }
    }

    /// Determine the appropriate frequency range for a given frequency in Hz
    #[inline]
    pub const fn from_frequency(freq_hz: u32) -> Self {
        if freq_hz < 10_000_000 {
            FrequencyRange::Range1_15MHz
        } else if freq_hz < 25_000_000 {
            FrequencyRange::Range10_30MHz
        } else if freq_hz < 40_000_000 {
            FrequencyRange::Range25_60MHz
        } else {
            FrequencyRange::Range40_100MHz
        }
    }
}

/// Crystal Oscillator (XOSC) peripheral wrapper
pub struct Xosc {
    xosc: XOSC,
    /// Reference frequency the oscillator was initialised with (Hz).
    freq_hz: u32,
}

impl Xosc {
    /// Initialize the XOSC and wait for it to stabilize
    ///
    /// This configures the XOSC with the appropriate frequency range and startup
    /// delay, enables it, and waits for it to stabilize.
    ///
    /// The same register sequence is used whether XIN is driven by a passive
    /// crystal across XIN/XOUT or by a single-ended CMOS clock from an active
    /// oscillator. For an external clock, leave XOUT unconnected and remove the
    /// crystal and its load capacitors.
    ///
    /// # Arguments
    /// * `xosc` - The XOSC peripheral from PAC
    /// * `freq_hz` - Reference frequency in Hz (1-50 MHz; typically 12 MHz for
    ///   Pico 2; the PLLs require at least 5 MHz)
    ///
    /// # Example
    /// ```ignore
    /// // Passive crystal or 12 MHz active oscillator on XIN
    /// let xosc = Xosc::init(xosc_pac, 12_000_000);
    /// ```
    pub fn init(xosc: XOSC, freq_hz: u32) -> Self {
        // Determine frequency range
        let range = FrequencyRange::from_frequency(freq_hz);

        // Calculate startup delay
        // delay = ((freq_khz + 128) / 256) * multiplier
        // The delay is in units of 256 xosc cycles
        let freq_khz = freq_hz / 1000;
        let startup_delay = ((freq_khz + 128) / 256) * STARTUP_DELAY_MULTIPLIER;

        // Set frequency range (this must be done before enabling).
        // Note: write_freq_range expects the raw value (e.g., 0xaa0), not shifted.
        // The field is not required for a CMOS input, but setting it keeps
        // STATUS_FREQ_RANGE consistent with the actual reference frequency.
        xosc.ctrl.write_freq_range(range.to_bits());

        // Set startup delay
        xosc.startup.write_delay(startup_delay);

        // Enable the oscillator
        // Note: ENABLE_ENABLE is already shifted (4011 << 12), but write_enable expects unshifted value
        // So we need to pass 4011 (0xFAB) directly, not the pre-shifted constant
        const ENABLE_VALUE: u32 = 0xFAB; // "ENABLE" magic value
        xosc.ctrl.write_enable(ENABLE_VALUE);

        // Wait for XOSC to stabilize (bounded, generous for raised startup delay)
        crate::spin::spin_wait_max(
            "XOSC stable",
            || xosc.status.stable(),
            XOSC_STABLE_TIMEOUT_SPINS,
        );

        Self { xosc, freq_hz }
    }

    /// Obtain an Xosc handle without ownership checks.
    ///
    /// # Safety
    ///
    /// The caller must ensure [`Xosc::init()`] has been called first
    /// and that no data races occur.
    #[inline]
    pub unsafe fn steal() -> Steal<Self> {
        Steal(Self {
            xosc: unsafe { XOSC::steal() },
            freq_hz: XOSC_HZ,
        })
    }

    /// The reference frequency this oscillator was initialised with (Hz).
    #[inline]
    pub fn freq_hz(&self) -> u32 {
        self.freq_hz
    }

    /// Get reference to the underlying register block
    ///
    /// # Safety
    /// Direct register access can bypass the HAL's safety guarantees.
    /// The caller must ensure operations do not conflict with the HAL state.
    #[inline]
    pub unsafe fn regs(&self) -> &rp2350_pac::xosc::RegisterBlock {
        &self.xosc
    }

    /// Release the XOSC peripheral
    #[inline]
    pub fn release(self) -> XOSC {
        self.xosc
    }

    /// Initialize XOSC with default 12 MHz crystal frequency
    ///
    /// # Arguments
    /// * `xosc` - The XOSC peripheral from PAC
    #[inline]
    pub fn init_default(xosc: XOSC) -> Self {
        Self::init(xosc, XOSC_HZ)
    }

    /// Check if the XOSC is running and stable
    #[inline]
    pub fn stable(&self) -> bool {
        self.xosc.status.stable()
    }

    /// Check if the XOSC is enabled
    #[inline]
    pub fn is_enabled(&self) -> bool {
        self.xosc.status.enabled()
    }

    /// Wait for the XOSC to become stable
    ///
    /// # Panics
    ///
    /// Panics if the oscillator does not stabilize within
    /// [`XOSC_STABLE_TIMEOUT_SPINS`] iterations (a generous bound that scales
    /// past the default [`crate::spin::SPIN_TIMEOUT`] to allow for a raised
    /// [`STARTUP_DELAY_MULTIPLIER`]).
    #[inline]
    pub fn wait_stable(&self) {
        crate::spin::spin_wait_max("XOSC stable", || self.stable(), XOSC_STABLE_TIMEOUT_SPINS);
    }

    /// Enable the crystal oscillator
    ///
    /// Note: You should call `wait_stable()` after enabling to ensure
    /// the oscillator is ready for use.
    #[inline]
    pub fn enable(&self) {
        // write_enable shifts the value by ENABLE_OFFSET internally, so the
        // un-shifted `_VAL` constant must be passed here.
        self.xosc.ctrl.write_enable(Ctrl::ENABLE_ENABLE_VAL);
    }

    /// Disable the crystal oscillator
    ///
    /// Warning: Make sure no clocks are depending on XOSC before disabling!
    pub fn disable(&self) {
        self.xosc.ctrl.write_enable(Ctrl::ENABLE_DISABLE_VAL);

        // Wait for stable to go away (bounded)
        crate::spin::spin_wait("XOSC disable", || !self.stable());
    }

    /// Enter dormant mode
    ///
    /// This puts the XOSC into a low-power dormant state. The oscillator will
    /// be woken up by an interrupt or by calling `wake()`.
    ///
    /// # Warning
    /// This will stop the XOSC until woken by an IRQ. Make sure you have
    /// configured wake sources before calling this!
    pub fn dormant(&self) {
        self.xosc.dormant.write_dormant(Dormant::DORMANT_DORMANT);

        // Wait for it to become stable once woken up
        self.wait_stable();
    }

    /// Wake the XOSC from dormant mode
    #[inline]
    pub fn wake(&mut self) {
        self.xosc.dormant.write_dormant(Dormant::DORMANT_WAKE);
    }

    /// Get the current frequency range setting from hardware.
    ///
    /// This returns the raw hardware register value, which encodes the
    /// configured frequency range (1-15 MHz, 10-30 MHz, etc.). The exact
    /// reference frequency is known only at [`init()`](Self::init) time.
    #[inline]
    pub fn current_freq_range(&self) -> u32 {
        self.xosc.status.freq_range()
    }

    /// Check if a bad write has occurred
    ///
    /// This flag is set when an invalid value has been written to
    /// CTRL_ENABLE, CTRL_FREQ_RANGE, or DORMANT registers.
    #[inline]
    pub fn bad_write(&self) -> bool {
        self.xosc.status.badwrite()
    }

    /// Clear the bad write flag
    #[inline]
    pub fn clear_bad_write(&mut self) {
        self.xosc.status.set_badwrite();
    }

    /// Set the startup delay
    ///
    /// The delay is in units of 256 XOSC cycles. Increasing this value
    /// provides more time for the reference to stabilize.
    ///
    /// # Arguments
    /// * `delay` - Delay value (0-8191)
    /// * `multiply_by_4` - If true, multiply the delay by 4
    #[inline]
    pub fn set_startup_delay(&mut self, delay: u16, multiply_by_4: bool) {
        self.xosc.startup.write_delay(delay as u32);
        if multiply_by_4 {
            self.xosc.startup.set_x4();
        } else {
            self.xosc.startup.clr_x4();
        }
    }

    /// Start a short delay using the XOSC counter
    ///
    /// The counter counts down from the specified value to 0 at the XOSC
    /// frequency. Minimum count value is 4.
    ///
    /// # Arguments
    /// * `count` - Number of XOSC cycles to delay (minimum 4)
    #[inline]
    pub fn start_count(&mut self, count: u16) {
        self.xosc.count.write_count(count as u32);
    }

    /// Check if the count delay is complete
    ///
    /// Returns true when the counter has reached 0.
    #[inline]
    pub fn count_done(&self) -> bool {
        self.xosc.count.count() == 0
    }

    /// Perform a short delay using the XOSC counter
    ///
    /// This blocks until the specified number of XOSC cycles have elapsed.
    ///
    /// # Arguments
    /// * `cycles` - Number of XOSC cycles to delay (minimum 4)
    pub fn delay_cycles(&mut self, cycles: u16) {
        self.start_count(cycles.max(4));
        while !self.count_done() {
            core::hint::spin_loop();
        }
    }
}
