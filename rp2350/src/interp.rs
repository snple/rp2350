//! Hardware Interpolator (INTERP) driver for RP2350
//!
//! Each core has two interpolators (INTERP0 and INTERP1) that accelerate
//! fixed-point linear interpolation in hardware. Each interpolator has two
//! lanes that can operate independently or together.
//!
//! The interpolators are part of SIO. They have no state to initialize, so
//! handles are obtained through [`interp0()`] / [`interp1()`].
//!
//! # Data Path
//!
//! Each lane computes per cycle:
//!
//! ```text
//! raw     = (accumulator >>> SHIFT) & mask[MASK_LSB..MASK_MSB]
//! result  = BASE + sign_extend(raw)
//! ```
//!
//! The **POP** operation writes both lane results back to the accumulators,
//! enabling iterative computation without CPU intervention.
//!
//! # Special Modes
//!
//! - **INTERP0 lane 0**: BLEND mode — linear interpolation between BASE0 and
//!   BASE1, controlled by lane 1's low 8 bits.
//! - **INTERP1 lane 0**: CLAMP mode — result is clamped to `[BASE0, BASE1]`.
//!
//! # Usage
//!
//! ```ignore
//! use rp2350::interp::{self, Config};
//!
//! let interp0 = interp::interp0();
//!
//! // Configure lane 0: no shift, all bits pass, signed.
//! let mut cfg = Config::new();
//! cfg.set_shift(0).set_mask(0, 31).set_signed(true);
//! interp0.lane0().configure(&cfg);
//!
//! // Set up a linear ramp.
//! interp0.set_base0(0);
//! interp0.lane0().set_accumulator(0);
//!
//! // Each POP advances via result feedback.
//! let v0 = interp0.lane0().pop(); // -> 0
//! let v1 = interp0.lane0().pop(); // -> 1
//! ```

use crate::sio::sio;
use pastey::paste;

// ============================================================================
// Handles
// ============================================================================

/// Handle to INTERP0.
pub struct Interp0 {
    _private: (),
}

/// Handle to INTERP1.
pub struct Interp1 {
    _private: (),
}

/// Access interpolator 0.
#[inline]
pub const fn interp0() -> Interp0 {
    Interp0 { _private: () }
}

/// Access interpolator 1.
#[inline]
pub const fn interp1() -> Interp1 {
    Interp1 { _private: () }
}

// ============================================================================
// Saved state
// ============================================================================

/// Snapshot of an interpolator's complete register state.
#[derive(Clone, Debug)]
pub struct State {
    pub accum: [u32; 2],
    pub base: [u32; 3],
    pub ctrl: [u32; 2],
}

// ============================================================================
// Lane
// ============================================================================

/// One lane of an interpolator.
///
/// Constructed through [`Interp0::lane0()`], [`Interp0::lane1()`],
/// [`Interp1::lane0()`] or [`Interp1::lane1()`]. The const parameters select
/// the register set at compile time.
pub struct Lane<const INTERP: usize, const LANE: usize> {
    _private: (),
}

macro_rules! impl_lane {
    (
        $interp:literal, $lane:literal,
        $accum:ident, $add:ident, $peek:ident, $pop:ident,
        $ctrl:ident, $overf_ctrl:ident, $overf:ident
    ) => {
        impl Lane<$interp, $lane> {
            /// Lane index (0 or 1).
            #[inline]
            pub fn index(&self) -> usize {
                $lane
            }

            /// Read this lane's accumulator.
            #[inline]
            pub fn accumulator(&self) -> u32 {
                sio().$accum.read_bits()
            }

            /// Write this lane's accumulator.
            #[inline]
            pub fn set_accumulator(&self, value: u32) {
                sio().$accum.write_bits(value);
            }

            /// Atomically add to this lane's accumulator.
            #[inline]
            pub fn add_accumulator(&self, value: u32) -> u32 {
                let r = sio();
                paste! { r.$add.[<write_ $add>](value); }
                paste! { r.$add.[<$add>]() }
            }

            /// Peek this lane's result without feeding it back.
            #[inline]
            pub fn peek(&self) -> u32 {
                sio().$peek.read_bits()
            }

            /// Pop this lane's result and feed both results back to the
            /// accumulators.
            #[inline]
            pub fn pop(&self) -> u32 {
                sio().$pop.read_bits()
            }

            /// Apply a complete lane configuration.
            #[inline]
            pub fn configure(&self, config: &Config) {
                sio().$ctrl.write_bits(config.ctrl);
            }

            /// Read the raw lane control register.
            #[inline]
            pub fn read_ctrl(&self) -> u32 {
                sio().$ctrl.read_bits()
            }

            /// Write the raw lane control register.
            #[inline]
            pub fn write_ctrl(&self, value: u32) {
                sio().$ctrl.write_bits(value);
            }

            /// Set the FORCE_MSB bits for this lane.
            #[inline]
            pub fn set_force_bits(&self, bits: u8) {
                assert!(bits <= 3);
                sio().$ctrl.modify_val(|v| v.with_force_msb(bits as u32));
            }

            /// Check this lane's accumulator overflow flag.
            #[inline]
            pub fn overf(&self) -> bool {
                sio().$overf_ctrl.$overf()
            }
        }
    };
}

impl_lane!(
    0,
    0,
    interp0_accum0,
    interp0_accum0_add,
    interp0_peek_lane0,
    interp0_pop_lane0,
    interp0_ctrl_lane0,
    interp0_ctrl_lane0,
    overf0
);
impl_lane!(
    0,
    1,
    interp0_accum1,
    interp0_accum1_add,
    interp0_peek_lane1,
    interp0_pop_lane1,
    interp0_ctrl_lane1,
    interp0_ctrl_lane0,
    overf1
);
impl_lane!(
    1,
    0,
    interp1_accum0,
    interp1_accum0_add,
    interp1_peek_lane0,
    interp1_pop_lane0,
    interp1_ctrl_lane0,
    interp1_ctrl_lane0,
    overf0
);
impl_lane!(
    1,
    1,
    interp1_accum1,
    interp1_accum1_add,
    interp1_peek_lane1,
    interp1_pop_lane1,
    interp1_ctrl_lane1,
    interp1_ctrl_lane0,
    overf1
);

// ============================================================================
// Interpolator methods
// ============================================================================

macro_rules! impl_interp {
    ($Type:ident, $n:literal, $mode:ident, $set_mode:ident, $get_mode:ident) => {
        paste! {
            impl $Type {
                /// Access lane 0.
                #[inline]
                pub fn lane0(&self) -> Lane<$n, 0> {
                    Lane { _private: () }
                }

                /// Access lane 1.
                #[inline]
                pub fn lane1(&self) -> Lane<$n, 1> {
                    Lane { _private: () }
                }

                /// Read base 0.
                #[inline]
                pub fn base0(&self) -> u32 {
                    sio().[<interp $n _base0>].read_bits()
                }

                /// Write base 0.
                #[inline]
                pub fn set_base0(&self, value: u32) {
                    sio().[<interp $n _base0>].write_bits(value);
                }

                /// Read base 1.
                #[inline]
                pub fn base1(&self) -> u32 {
                    sio().[<interp $n _base1>].read_bits()
                }

                /// Write base 1.
                #[inline]
                pub fn set_base1(&self, value: u32) {
                    sio().[<interp $n _base1>].write_bits(value);
                }

                /// Read base 2.
                #[inline]
                pub fn base2(&self) -> u32 {
                    sio().[<interp $n _base2>].read_bits()
                }

                /// Write base 2.
                #[inline]
                pub fn set_base2(&self, value: u32) {
                    sio().[<interp $n _base2>].write_bits(value);
                }

                /// Write base 0 (lower 16 bits) and base 1 (upper 16 bits)
                /// simultaneously.
                #[inline]
                pub fn set_base_1and0(&self, base0: u16, base1: u16) {
                    sio()
                        .[<interp $n _base_1and0>]
                        .[<write_ interp $n _base_1and0>](
                            (base0 as u32) | ((base1 as u32) << 16),
                        );
                }

                /// Peek the full result without feeding it back.
                #[inline]
                pub fn peek_full(&self) -> u32 {
                    sio().[<interp $n _peek_full>].read_bits()
                }

                /// Pop the full result and feed both lane results back to the
                /// accumulators.
                #[inline]
                pub fn pop_full(&self) -> u32 {
                    sio().[<interp $n _pop_full>].read_bits()
                }

                /// Read the raw lane 0 control register.
                #[inline]
                pub fn ctrl_lane0(&self) -> u32 {
                    sio().[<interp $n _ctrl_lane0>].read_bits()
                }

                /// Write the raw lane 0 control register.
                #[inline]
                pub fn set_ctrl_lane0(&self, value: u32) {
                    sio().[<interp $n _ctrl_lane0>].write_bits(value);
                }

                /// Configure lane 0 shift, mask and signedness.
                #[inline]
                pub fn config_lane0(&self, shift: u8, mask_lsb: u8, mask_msb: u8, signed: bool) {
                    sio().[<interp $n _ctrl_lane0>].modify_val(|v| {
                        v.with_shift(shift as u32)
                            .with_mask_lsb(mask_lsb as u32)
                            .with_mask_msb(mask_msb as u32)
                            .with_signed(signed)
                    });
                }

                /// Enable or disable this interpolator's lane-0 mode
                /// (BLEND on INTERP0, CLAMP on INTERP1).
                #[inline]
                pub fn $set_mode(&self, enable: bool) {
                    sio()
                        .[<interp $n _ctrl_lane0>]
                        .modify_val(|v| v.[<with_ $mode>](enable));
                }

                /// Check if this interpolator's lane-0 mode is enabled.
                #[inline]
                pub fn $get_mode(&self) -> bool {
                    sio().[<interp $n _ctrl_lane0>].$mode()
                }

                /// Read the raw lane 1 control register.
                #[inline]
                pub fn ctrl_lane1(&self) -> u32 {
                    sio().[<interp $n _ctrl_lane1>].read_bits()
                }

                /// Write the raw lane 1 control register.
                #[inline]
                pub fn set_ctrl_lane1(&self, value: u32) {
                    sio().[<interp $n _ctrl_lane1>].write_bits(value);
                }

                /// Configure lane 1 shift, mask and signedness.
                #[inline]
                pub fn config_lane1(&self, shift: u8, mask_lsb: u8, mask_msb: u8, signed: bool) {
                    sio().[<interp $n _ctrl_lane1>].modify_val(|v| {
                        v.with_shift(shift as u32)
                            .with_mask_lsb(mask_lsb as u32)
                            .with_mask_msb(mask_msb as u32)
                            .with_signed(signed)
                    });
                }

                /// Check if accumulator 0 has overflowed.
                #[inline]
                pub fn overf0(&self) -> bool {
                    sio().[<interp $n _ctrl_lane0>].overf0()
                }

                /// Check if accumulator 1 has overflowed.
                #[inline]
                pub fn overf1(&self) -> bool {
                    sio().[<interp $n _ctrl_lane0>].overf1()
                }

                /// Check if either accumulator has overflowed.
                #[inline]
                pub fn overf(&self) -> bool {
                    sio().[<interp $n _ctrl_lane0>].overf()
                }

                /// Save the complete interpolator state.
                #[inline]
                pub fn save(&self) -> State {
                    State {
                        accum: [
                            self.lane0().accumulator(),
                            self.lane1().accumulator(),
                        ],
                        base: [self.base0(), self.base1(), self.base2()],
                        ctrl: [self.ctrl_lane0(), self.ctrl_lane1()],
                    }
                }

                /// Restore a previously saved state.
                #[inline]
                pub fn restore(&self, state: &State) {
                    self.lane0().set_accumulator(state.accum[0]);
                    self.lane1().set_accumulator(state.accum[1]);
                    self.set_base0(state.base[0]);
                    self.set_base1(state.base[1]);
                    self.set_base2(state.base[2]);
                    self.set_ctrl_lane0(state.ctrl[0]);
                    self.set_ctrl_lane1(state.ctrl[1]);
                }
            }
        }
    };
}

impl_interp!(Interp0, 0, blend, set_blend, blend);
impl_interp!(Interp1, 1, clamp, set_clamp, clamp);

// ============================================================================
// Configuration
// ============================================================================

/// Lane control-register configuration.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    ctrl: u32,
}

impl Config {
    /// Create a configuration with all bits clear except a full 32-bit mask.
    #[inline]
    pub fn new() -> Self {
        let mut c = Config { ctrl: 0 };
        c.set_mask(0, 31);
        c
    }

    /// Set the right-rotate shift applied to the accumulator before masking.
    ///
    /// RP2350 uses right **rotate** (not logical shift like RP2040).
    #[inline]
    pub fn set_shift(&mut self, shift: u8) -> &mut Self {
        assert!(shift < 32);
        let mask = rp2350_pac::sio::Interp0CtrlLane0::SHIFT_MASK;
        let offset = rp2350_pac::sio::Interp0CtrlLane0::SHIFT_OFFSET;
        self.ctrl = (self.ctrl & !mask) | (((shift as u32) << offset) & mask);
        self
    }

    /// Set the mask bit range applied after shifting.
    #[inline]
    pub fn set_mask(&mut self, mask_lsb: u8, mask_msb: u8) -> &mut Self {
        assert!(mask_msb < 32 && mask_lsb <= mask_msb);
        let lsb_mask = rp2350_pac::sio::Interp0CtrlLane0::MASK_LSB_MASK;
        let lsb_offset = rp2350_pac::sio::Interp0CtrlLane0::MASK_LSB_OFFSET;
        let msb_mask = rp2350_pac::sio::Interp0CtrlLane0::MASK_MSB_MASK;
        let msb_offset = rp2350_pac::sio::Interp0CtrlLane0::MASK_MSB_OFFSET;
        self.ctrl = (self.ctrl & !(lsb_mask | msb_mask))
            | (((mask_lsb as u32) << lsb_offset) & lsb_mask)
            | (((mask_msb as u32) << msb_offset) & msb_mask);
        self
    }

    /// Sign-extend the masked result.
    #[inline]
    pub fn set_signed(&mut self, signed: bool) -> &mut Self {
        if signed {
            self.ctrl |= rp2350_pac::sio::Interp0CtrlLane0::SIGNED;
        } else {
            self.ctrl &= !rp2350_pac::sio::Interp0CtrlLane0::SIGNED;
        }
        self
    }

    /// Feed the other lane's accumulator into this lane.
    #[inline]
    pub fn set_cross_input(&mut self, cross: bool) -> &mut Self {
        if cross {
            self.ctrl |= rp2350_pac::sio::Interp0CtrlLane0::CROSS_INPUT;
        } else {
            self.ctrl &= !rp2350_pac::sio::Interp0CtrlLane0::CROSS_INPUT;
        }
        self
    }

    /// Feed the other lane's result into this lane.
    #[inline]
    pub fn set_cross_result(&mut self, cross: bool) -> &mut Self {
        if cross {
            self.ctrl |= rp2350_pac::sio::Interp0CtrlLane0::CROSS_RESULT;
        } else {
            self.ctrl &= !rp2350_pac::sio::Interp0CtrlLane0::CROSS_RESULT;
        }
        self
    }

    /// Add the raw shifted value instead of the masked value.
    #[inline]
    pub fn set_add_raw(&mut self, add_raw: bool) -> &mut Self {
        if add_raw {
            self.ctrl |= rp2350_pac::sio::Interp0CtrlLane0::ADD_RAW;
        } else {
            self.ctrl &= !rp2350_pac::sio::Interp0CtrlLane0::ADD_RAW;
        }
        self
    }

    /// Enable BLEND mode (**INTERP0 lane 0 only**).
    #[inline]
    pub fn set_blend(&mut self, blend: bool) -> &mut Self {
        if blend {
            self.ctrl |= rp2350_pac::sio::Interp0CtrlLane0::BLEND;
        } else {
            self.ctrl &= !rp2350_pac::sio::Interp0CtrlLane0::BLEND;
        }
        self
    }

    /// Enable CLAMP mode (**INTERP1 lane 0 only**).
    #[inline]
    pub fn set_clamp(&mut self, clamp: bool) -> &mut Self {
        if clamp {
            self.ctrl |= rp2350_pac::sio::Interp1CtrlLane0::CLAMP;
        } else {
            self.ctrl &= !rp2350_pac::sio::Interp1CtrlLane0::CLAMP;
        }
        self
    }

    /// Set FORCE_MSB bits (ORed into result bits 29:28 on the bus).
    #[inline]
    pub fn set_force_bits(&mut self, bits: u8) -> &mut Self {
        assert!(bits <= 3);
        let mask = rp2350_pac::sio::Interp0CtrlLane0::FORCE_MSB_MASK;
        let offset = rp2350_pac::sio::Interp0CtrlLane0::FORCE_MSB_OFFSET;
        self.ctrl = (self.ctrl & !mask) | (((bits as u32) << offset) & mask);
        self
    }
}

impl Default for Config {
    #[inline]
    fn default() -> Self {
        Config::new()
    }
}
