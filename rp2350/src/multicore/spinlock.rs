//! Hardware spinlocks.
//!
//! RP2350 provides 32 hardware spinlocks for inter-core synchronization.
//! Reading a spinlock register returns 0 if it is already held, or non-zero if
//! it was free (and atomically claims it). Writing any value releases it.
//!
//! ```ignore
//! use rp2350::multicore::spinlock::Spinlock;
//!
//! {
//!     let _guard = Spinlock::<0>::acquire();
//!     // Critical section protected by spinlock 0.
//! } // Released automatically on drop.
//! ```

use crate::sio::sio;
use pastey::paste;

/// Number of hardware spinlocks.
pub const COUNT: usize = 32;

/// Get the state of all 32 spinlocks as a bitmap.
///
/// Each bit represents a spinlock: 1 = locked, 0 = unlocked.
#[inline]
pub fn state() -> u32 {
    sio().spinlock_st.read_bits()
}

/// Check if a specific spinlock is locked.
#[inline]
pub fn is_locked(lock_num: u8) -> bool {
    assert!(lock_num < 32, "Spinlock number must be 0-31");
    (state() & (1 << lock_num)) != 0
}

/// Release every hardware spinlock.
///
/// Used during startup to leave all locks in a known state.
#[inline]
pub(crate) fn release_all() {
    let r = sio();

    macro_rules! release {
        ($($reg:ident),+ $(,)?) => {
            paste! {
                $(
                    r.$reg.[<write_ $reg>](1);
                )+
            }
        };
    }

    release!(
        spinlock0, spinlock1, spinlock2, spinlock3, spinlock4, spinlock5, spinlock6, spinlock7,
        spinlock8, spinlock9, spinlock10, spinlock11, spinlock12, spinlock13, spinlock14,
        spinlock15, spinlock16, spinlock17, spinlock18, spinlock19, spinlock20, spinlock21,
        spinlock22, spinlock23, spinlock24, spinlock25, spinlock26, spinlock27, spinlock28,
        spinlock29, spinlock30, spinlock31,
    );
}

/// A hardware spinlock.
///
/// The lock is acquired by reading its register and released by writing any
/// value. [`SpinlockGuard`] handles the release on drop.
pub struct Spinlock<const N: u8>;

/// Guard that releases the spinlock when dropped.
///
/// `!Send` and `!Sync` because spinlock guards are core-local.
pub struct SpinlockGuard<const N: u8> {
    _marker: core::marker::PhantomData<*const ()>,
}

impl<const N: u8> Drop for SpinlockGuard<N> {
    fn drop(&mut self) {
        Spinlock::<N>::release();
    }
}

macro_rules! impl_spinlock_access {
    ($($num:literal => $spinlock:ident),+ $(,)?) => {
        paste! {
            impl<const N: u8> Spinlock<N> {
                const _ASSERT: () = assert!(N < 32, "Spinlock number must be 0-31");

                /// Try to acquire the spinlock (non-blocking).
                ///
                /// Returns `Some(SpinlockGuard)` if acquired, `None` if already held.
                #[inline]
                pub fn try_acquire() -> Option<SpinlockGuard<N>> {
                    let _ = Self::_ASSERT;
                    let r = sio();
                    let result = match N {
                        $(
                            $num => r.$spinlock.[<$spinlock>](),
                        )+
                        _ => unreachable!(),
                    };
                    if result != 0 {
                        Some(SpinlockGuard { _marker: core::marker::PhantomData })
                    } else {
                        None
                    }
                }

                /// Acquire the spinlock (blocking).
                #[inline]
                pub fn acquire() -> SpinlockGuard<N> {
                    loop {
                        if let Some(guard) = Self::try_acquire() {
                            return guard;
                        }
                        core::hint::spin_loop();
                    }
                }

                /// Release the spinlock.
                ///
                /// # Safety
                ///
                /// This should only be called if the lock is held by the current
                /// core. Normally [`SpinlockGuard`] handles this via `Drop`.
                #[inline]
                pub fn release() {
                    let _ = Self::_ASSERT;
                    let r = sio();
                    match N {
                        $(
                            $num => r.$spinlock.[<write_ $spinlock>](1),
                        )+
                        _ => unreachable!(),
                    }
                }

                /// Check if the spinlock is currently locked.
                #[inline]
                pub fn is_locked() -> bool {
                    (sio().spinlock_st.read_bits() & (1u32 << N)) != 0
                }
            }
        }
    };
}

impl_spinlock_access!(
    0 => spinlock0, 1 => spinlock1, 2 => spinlock2, 3 => spinlock3,
    4 => spinlock4, 5 => spinlock5, 6 => spinlock6, 7 => spinlock7,
    8 => spinlock8, 9 => spinlock9, 10 => spinlock10, 11 => spinlock11,
    12 => spinlock12, 13 => spinlock13, 14 => spinlock14, 15 => spinlock15,
    16 => spinlock16, 17 => spinlock17, 18 => spinlock18, 19 => spinlock19,
    20 => spinlock20, 21 => spinlock21, 22 => spinlock22, 23 => spinlock23,
    24 => spinlock24, 25 => spinlock25, 26 => spinlock26, 27 => spinlock27,
    28 => spinlock28, 29 => spinlock29, 30 => spinlock30, 31 => spinlock31,
);
