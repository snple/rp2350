//! SysTick timer driver for Cortex-M33
//!
//! The SysTick timer is a 24-bit down counter built into all Cortex-M processors.
//! This module provides a safe interface using the rp2350-rt SYST peripheral.
//!
//! # Two types, because the clock frequency is not part of the peripheral
//!
//! A SysTick counter knows nothing about the frequency it is clocked at — that
//! is a property of the system clock (see `clocks.sys_freq()`). Keeping the
//! frequency inside [`SysTick`] forced [`SysTick::steal`] to invent a value,
//! and a zero frequency made `delay()` and `max_chunk_us()` panic while
//! `ticks_per_us()` silently returned 0. Worse, the blanket
//! `impl<T: DelayUs> DelayUs for Steal<T>` in [`crate::delay`] made
//! `SysTick::steal()` satisfy `DelayUs`, so the bogus zero travelled into
//! drivers and only blew up at the deepest call site.
//!
//! So the two roles are separate types:
//!
//! - [`SysTick`] — counter and interrupt control. Needs **no** frequency, so
//!   `init` and `steal` cannot lie. Use it for periodic interrupts or to read
//!   the counter.
//! - [`Delay`] — busy-wait delays. The frequency is required for the
//!   conversion, so [`Delay`] owns it as a [`NonZeroU32`] and is the only type
//!   that implements [`DelayUs`] (imported above).
//!
//! # Example
//!
//! ```ignore
//! use rp2350_rt::Peripherals;
//! use rp2350::systick::{Delay, SysTick};
//! use rp2350::time::Duration;
//!
//! // Busy-wait delays need the clock frequency.
//! let delay = Delay::init(Peripherals::take().unwrap().SYST, 150_000_000);
//! delay.delay(Duration::from_millis(500));
//! delay.delay_ms(100);
//! delay.delay_us(500);
//!
//! // A periodic interrupt does not — the caller sets the reload directly.
//! let mut systick = SysTick::init(Peripherals::take().unwrap().SYST);
//! systick.set_reload(150_000_000 / 100); // 100 Hz
//! systick.enable_interrupt();
//! systick.enable();
//! ```

use core::num::NonZeroU32;

use crate::Steal;
use crate::clocks::Clocks;
use crate::delay::DelayUs;
use crate::time::Duration;
use rp2350_rt::peripheral::syst::{self, SYST, SystClkSource};

/// Maximum reload value (24-bit counter)
const SYSTICK_MAX_RELOAD: u32 = syst::MAX_RELOAD;

/// SysTick counter and interrupt control.
///
/// Deliberately carries no clock frequency: the counter is a plain
/// load-and-count-down device, and periodic-interrupt users compute their own
/// reload value. Use [`Delay`] when you need busy-wait delays.
pub struct SysTick {
    /// The underlying SYST peripheral
    syst: SYST,
}

impl SysTick {
    /// Initialize the SysTick counter.
    ///
    /// Sets the reload to the 24-bit maximum and starts counting from the
    /// processor clock. No clock frequency is needed: for a periodic
    /// interrupt, call [`set_reload`](SysTick::set_reload) afterwards.
    ///
    /// # Example
    /// ```ignore
    /// let cp = Peripherals::take().unwrap();
    /// let systick = SysTick::init(cp.SYST);
    /// ```
    pub fn init(mut syst: SYST) -> Self {
        // Configure SysTick
        syst.disable_counter();
        syst.disable_interrupt();
        syst.set_clock_source(SystClkSource::Core);
        syst.clear_current();
        syst.set_reload(SYSTICK_MAX_RELOAD);
        syst.enable_counter();

        Self { syst }
    }

    /// Obtain a SysTick handle without re-initializing.
    ///
    /// # Safety
    ///
    /// The caller must ensure the SysTick counter has already been initialized
    /// (e.g. via [`SysTick::init`]) before use.
    ///
    /// Unlike the previous design this needs no clock frequency, so a stolen
    /// handle is indistinguishable from an owned one — every method on
    /// [`SysTick`] stays correct.
    #[inline]
    pub unsafe fn steal() -> Steal<Self> {
        Steal(Self {
            syst: unsafe { SYST::steal() },
        })
    }

    /// Read the current counter value (counts down from reload value)
    #[inline]
    pub fn read_counter(&self) -> u32 {
        SYST::current()
    }

    /// Read the reload value
    #[inline]
    pub fn read_reload(&self) -> u32 {
        SYST::reload()
    }

    /// Check if the counter has reached zero since last check
    #[inline]
    pub fn has_wrapped(&mut self) -> bool {
        // Read CSR - the COUNTFLAG bit is cleared by reading it
        self.syst.has_wrapped()
    }

    /// Get the calibration value in ticks per 10 ms (if available).
    #[inline]
    pub fn ticks_per_10ms(&self) -> Option<u32> {
        SYST::ticks_per_10ms()
    }

    /// Enable the SysTick counter
    #[inline]
    pub fn enable(&mut self) {
        self.syst.enable_counter();
    }

    /// Disable the SysTick counter
    #[inline]
    pub fn disable(&mut self) {
        self.syst.disable_counter();
    }

    /// Check if the counter is enabled
    #[inline]
    pub fn is_enabled(&self) -> bool {
        self.syst.is_counter_enabled()
    }

    /// Enable the SysTick interrupt
    #[inline]
    pub fn enable_interrupt(&mut self) {
        self.syst.enable_interrupt();
    }

    /// Disable the SysTick interrupt
    #[inline]
    pub fn disable_interrupt(&mut self) {
        self.syst.disable_interrupt();
    }

    /// Check if the interrupt is enabled
    #[inline]
    pub fn is_interrupt_enabled(&self) -> bool {
        self.syst.is_interrupt_enabled()
    }

    /// Set the clock source
    #[inline]
    pub fn set_clock_source(&mut self, source: SystClkSource) {
        self.syst.set_clock_source(source);
    }

    /// Set the reload value
    #[inline]
    pub fn set_reload(&mut self, value: u32) {
        self.syst.set_reload(value.min(SYSTICK_MAX_RELOAD));
    }

    /// Release the SYST peripheral
    #[inline]
    pub fn release(mut self) -> SYST {
        self.disable();
        self.syst
    }
}

/// Busy-wait delays driven by SysTick.
///
/// Owns the clock frequency because converting a duration into ticks needs it.
/// The frequency is stored as [`NonZeroU32`], so "a delay source that cannot
/// compute a delay" is not representable.
pub struct Delay {
    systick: SysTick,
    freq_hz: NonZeroU32,
}

impl Delay {
    /// Initialize a delay source, reading the clock frequency from hardware.
    ///
    /// The frequency is decoded from the clock-tree registers by
    /// [`Clocks::read_sys_freq`], so it reflects what the hardware is actually
    /// doing rather than a value someone remembered to pass in. If the source
    /// in use cannot be resolved from registers (ROSC, LPOSC, external GPIN),
    /// the frequency tracked by `Clocks` is used instead.
    ///
    /// # Panics
    ///
    /// Panics if the frequency is zero or cannot be determined at all — the
    /// tick conversion would be meaningless, so this fails at construction
    /// instead of in the middle of a delay.
    ///
    /// # Example
    /// ```ignore
    /// let clocks = ClockBuilder::new().build(dp.CLOCKS, dp.XOSC, dp.PLL_SYS, dp.PLL_USB);
    /// let delay = Delay::init(cp.SYST, &clocks);
    /// delay.delay_ms(500);
    /// ```
    pub fn init(syst: SYST, clocks: &Clocks) -> Self {
        let freq_hz = clocks
            .read_sys_freq()
            .or_else(|| Some(clocks.sys_freq()).filter(|hz| *hz > 0))
            .expect(
                "cannot determine clk_sys frequency: the selected clock source is not \
                 readable from registers and no value was tracked",
            );
        Self::from_freq(syst, freq_hz)
    }

    /// Initialize a delay source with an explicit frequency.
    ///
    /// Use this when there is no [`Clocks`] instance at hand, or when the
    /// clock tree is driven by something this HAL cannot decode.
    ///
    /// # Panics
    ///
    /// Panics if `freq_hz` is zero.
    pub fn from_freq(syst: SYST, freq_hz: u32) -> Self {
        let freq_hz = NonZeroU32::new(freq_hz).expect("SysTick clock frequency must be non-zero");
        Self {
            systick: SysTick::init(syst),
            freq_hz,
        }
    }

    /// Obtain a delay handle without re-initializing.
    ///
    /// # Safety
    ///
    /// The caller must ensure the SysTick counter has already been initialized
    /// (e.g. via [`SysTick::init`]) before use. The frequency is supplied by
    /// the caller because the peripheral itself cannot report it.
    #[inline]
    pub unsafe fn steal(freq_hz: NonZeroU32) -> Steal<Self> {
        Steal(Self {
            systick: unsafe { SysTick::steal().0 },
            freq_hz,
        })
    }

    /// Get the clock frequency
    #[inline]
    pub fn freq_hz(&self) -> u32 {
        self.freq_hz.get()
    }

    /// Get the (truncated) number of ticks per microsecond.
    ///
    /// Note: the delay implementation computes ticks in 64-bit arithmetic and
    /// is more accurate than this truncated value.
    #[inline]
    pub fn ticks_per_us(&self) -> u32 {
        self.freq_hz.get() / 1_000_000
    }

    /// Delay for a duration (busy-wait).
    pub fn delay(&self, duration: Duration) {
        let mut remaining_us = duration.as_micros();
        while remaining_us > 0 {
            // Longest delay that fits in one 24-bit reload cycle.
            let chunk_us = remaining_us.min(self.max_chunk_us());
            self.delay_us_internal(chunk_us as u32);
            remaining_us -= chunk_us;
        }
    }

    /// Delay for a number of milliseconds.
    #[inline]
    pub fn delay_ms(&self, ms: u32) {
        self.delay(Duration::from_millis(ms as u64));
    }

    /// Delay for a number of microseconds.
    #[inline]
    pub fn delay_us(&self, us: u32) {
        self.delay(Duration::from_micros(us as u64));
    }

    /// Longest single-shot delay (in microseconds) that fits in one reload
    /// cycle at the configured clock rate.
    #[inline]
    fn max_chunk_us(&self) -> u64 {
        SYSTICK_MAX_RELOAD as u64 * 1_000_000 / self.freq_hz.get() as u64
    }

    /// Busy-wait for up to one reload cycle.
    fn delay_us_internal(&self, us: u32) {
        // Round up so we never return early.
        let ticks = (us as u64 * self.freq_hz.get() as u64).div_ceil(1_000_000);
        let ticks = ticks.min(SYSTICK_MAX_RELOAD as u64) as u32;
        if ticks == 0 {
            return;
        }

        let reload = SYST::reload();

        // Track the previous counter value to detect wraps.
        let mut last = SYST::current();
        let mut elapsed: u32 = 0;

        loop {
            let current = SYST::current();

            // SysTick counts down; accumulate the ticks that passed since the
            // previous read. `current > last` means the counter wrapped:
            // last -> 0 -> reload -> current.
            let delta = if current <= last {
                last - current
            } else {
                last + (reload - current) + 1
            };

            elapsed = elapsed.saturating_add(delta);
            last = current;

            if elapsed >= ticks {
                break;
            }

            // Yield to prevent tight spinning.
            rp2350_rt::asm::nop();
        }
    }

    /// Borrow the underlying counter (read its value, change the reload, ...).
    #[inline]
    pub fn systick(&self) -> &SysTick {
        &self.systick
    }

    /// Mutably borrow the underlying counter.
    #[inline]
    pub fn systick_mut(&mut self) -> &mut SysTick {
        &mut self.systick
    }

    /// Release the underlying SYST peripheral
    #[inline]
    pub fn release(self) -> SYST {
        self.systick.release()
    }
}

// ============================================================================
// DelayUs trait implementation
// ============================================================================

// Only `Delay` implements `DelayUs`. `SysTick` cannot, because it has no
// clock frequency; implementing it there would also make the blanket
// `impl<T: DelayUs> DelayUs for Steal<T>` accept a stolen counter, which was
// exactly how the zero-frequency bug reached driver code.
impl DelayUs for Delay {
    /// Busy-wait delay in microseconds, delegating to `Delay::delay_us`
    #[inline]
    fn delay_us(&self, us: u32) {
        Delay::delay_us(self, us);
    }
}
