//! Multicore support for RP2350
//!
//! RP2350 has two ARM Cortex-M33 cores. Core 0 starts first and can launch Core 1.
//! This module provides functionality for:
//!
//! - Launching code on Core 1
//! - Inter-core communication via FIFO
//! - Doorbell interrupts for signaling between cores
//! - Spinlocks for synchronization
//!
//! ## Example: Launch Core 1
//!
//! ```ignore
//! use rp2350::multicore::{Multicore, Stack};
//!
//! // Define a stack for Core 1
//! static mut CORE1_STACK: Stack<4096> = Stack::new();
//!
//! fn core1_main() -> ! {
//!     // Core 1 code runs here
//!     loop {
//!         rp2350_rt::asm::wfe();
//!     }
//! }
//!
//! fn main() {
//!     let mut mc = Multicore::init(psm, ppb);
//!
//!     // Launch Core 1 (automatically resets it first)
//!     unsafe {
//!         mc.launch_core1(core1_main, &raw mut CORE1_STACK);
//!     }
//!
//!     // Core 0 continues here
//! }
//! ```
//!
//! ## Example: Inter-core Communication
//!
//! ```ignore
//! use rp2350::multicore;
//!
//! // On Core 0:
//! multicore::fifo::write(0x12345678);  // Send to Core 1
//!
//! // On Core 1:
//! let value = multicore::fifo::read();  // Receive from Core 0
//! ```

use core::sync::atomic::{Ordering, compiler_fence};

use crate::Steal;
use crate::sio::sio;

pub mod doorbell;
pub mod fifo;
pub mod spinlock;

// ============================================================================
// Core ID
// ============================================================================

/// RP2350 core identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u32)]
pub enum CoreId {
    /// Core 0 (default boot core)
    Core0 = 0,
    /// Core 1 (must be started manually)
    Core1 = 1,
}

impl CoreId {
    /// Convert from a raw value; returns `None` for anything other than 0/1
    #[inline]
    pub const fn from_raw(val: u32) -> Option<Self> {
        match val {
            0 => Some(Self::Core0),
            1 => Some(Self::Core1),
            _ => None,
        }
    }

    /// Convert to `usize`, suitable for array indexing
    #[inline]
    pub const fn as_index(self) -> usize {
        self as usize
    }

    /// Return the other core
    #[inline]
    pub const fn other(self) -> Self {
        match self {
            Self::Core0 => Self::Core1,
            Self::Core1 => Self::Core0,
        }
    }
}

impl core::fmt::Display for CoreId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Core0 => write!(f, "Core 0"),
            Self::Core1 => write!(f, "Core 1"),
        }
    }
}

// ============================================================================
// Stack Definition
// ============================================================================

/// A stack for use by Core 1
///
/// The stack must be statically allocated and have at least 256 bytes.
/// The generic parameter `N` specifies the stack size in bytes.
///
/// # Example
///
/// ```ignore
/// static mut CORE1_STACK: Stack<4096> = Stack::new();
/// ```
#[repr(C, align(8))]
pub struct Stack<const N: usize> {
    data: [u8; N],
}

impl<const N: usize> Stack<N> {
    /// Create a new uninitialized stack
    pub const fn new() -> Self {
        Self { data: [0; N] }
    }

    /// Get the top of the stack (end address)
    ///
    /// ARM uses a full descending stack, so SP starts at the top.
    #[inline]
    pub fn top(&self) -> *mut u32 {
        // Stack pointer must be 8-byte aligned
        let end = self.data.as_ptr() as usize + N;
        (end & !7) as *mut u32
    }
}

impl<const N: usize> Default for Stack<N> {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Core Identification
// ============================================================================

/// Get the ID of the current core
#[inline]
pub fn core_id() -> CoreId {
    match sio().cpuid.cpuid() {
        0 => CoreId::Core0,
        _ => CoreId::Core1,
    }
}

/// Whether the current core is Core 0
#[inline]
pub fn is_core0() -> bool {
    core_id() == CoreId::Core0
}

/// Whether the current core is Core 1
#[inline]
pub fn is_core1() -> bool {
    core_id() == CoreId::Core1
}

// ============================================================================
// Multicore Controller
// ============================================================================

/// Multicore controller for launching and managing Core 1
///
/// Core 1 is automatically reset before launching, so there is no need to
/// call [`reset_core1()`](Self::reset_core1) separately (unless you want to
/// hold Core 1 in reset without launching it immediately).
pub struct Multicore {
    psm: rp2350_pac::PSM,
    ppb: rp2350_pac::PPB,
}

impl Multicore {
    /// Initialize the Multicore driver.
    ///
    /// Should only be called from Core 0.
    pub fn init(psm: rp2350_pac::PSM, ppb: rp2350_pac::PPB) -> Self {
        debug_assert!(is_core0(), "Multicore should be created on Core 0");
        Self { psm, ppb }
    }

    /// Obtain a Multicore handle without ownership checks.
    ///
    /// # Safety
    ///
    /// The caller must ensure [`Multicore::init()`] has been called first
    /// and that no data races occur. This should only be used from Core 0.
    #[inline]
    pub unsafe fn steal() -> Steal<Self> {
        debug_assert!(is_core0(), "Multicore should be created on Core 0");
        Steal(Self {
            psm: unsafe { rp2350_pac::PSM::steal() },
            ppb: unsafe { rp2350_pac::PPB::steal() },
        })
    }

    /// Launch code on Core 1
    ///
    /// Resets Core 1 (if it was previously running), then starts it executing
    /// the given entry function with the provided stack.  Core 1 uses the
    /// same vector table as Core 0.
    ///
    /// # Safety
    ///
    /// - The stack must have a static lifetime and not be used elsewhere
    /// - The entry function must never return
    /// - This function should only be called once (call [`reset_core1()`](Self::reset_core1) + launch again to restart)
    ///
    /// # Example
    ///
    /// ```ignore
    /// static mut CORE1_STACK: Stack<4096> = Stack::new();
    ///
    /// fn core1_entry() -> ! {
    ///     loop { rp2350_rt::asm::wfe(); }
    /// }
    ///
    /// let mut mc = Multicore::init(psm, ppb);
    /// unsafe { mc.launch_core1(core1_entry, &raw mut CORE1_STACK); }
    /// ```
    #[inline(never)]
    pub unsafe fn launch_core1<const N: usize>(&mut self, entry: fn() -> !, stack: *mut Stack<N>) {
        // Ensure stack is large enough (minimum 256 bytes)
        assert!(N >= 256, "Core 1 stack must be at least 256 bytes");

        // Reset Core 1 to a known state before launching.
        // This is safe to call even if Core 1 was never launched —
        // the bootrom handshake ensures both sides agree on the state.
        self.reset_core1();

        // SAFETY: The caller guarantees that stack points to valid memory
        let stack_ptr = unsafe { (*stack).top() as u32 };
        let entry_ptr = entry as *const () as u32;
        let vector_table = self.ppb.vtor.read_bits();

        // SAFETY: Parameters are validated above, Core 1 is in reset state
        unsafe {
            self.launch_core1_raw(stack_ptr, entry_ptr, vector_table);
        }
    }

    /// Launch Core 1 with raw parameters.
    ///
    /// Lower-level than [`launch_core1()`](Self::launch_core1) — expects
    /// Core 1 to already be in reset state (call [`reset_core1()`](Self::reset_core1)
    /// first unless using [`launch_core1()`](Self::launch_core1) which does it for you).
    ///
    /// # Safety
    ///
    /// - All parameters must be valid
    /// - The stack pointer must point to valid memory
    /// - The entry point must be a valid function address
    /// - The vector table must be properly aligned
    pub unsafe fn launch_core1_raw(&mut self, stack_ptr: u32, entry: u32, vector_table: u32) {
        // The launch sequence sends commands in this order:
        // 0, 0, 1, vector_table, stack_ptr, entry
        //
        // Core 1's boot ROM waits for this sequence and then:
        // 1. Sets VTOR to vector_table
        // 2. Sets SP to stack_ptr
        // 3. Jumps to entry
        let cmd_sequence: [u32; 6] = [0, 0, 1, vector_table, stack_ptr, entry];

        let mut seq = 0usize;
        loop {
            let cmd = cmd_sequence[seq];

            // For sync commands (0), drain the FIFO first and send SEV
            if cmd == 0 {
                fifo::drain();
                // Execute a SEV as core 1 may be waiting for FIFO space via WFE
                rp2350_rt::asm::sev();
            }

            // Send the command (blocking)
            fifo::write(cmd);

            // Wait for response (blocking)
            let response = fifo::read();

            // Move to next state on correct response (echo'd value)
            // otherwise start over from the beginning
            if cmd == response {
                seq += 1;
            } else {
                seq = 0;
            }

            if seq >= cmd_sequence.len() {
                break;
            }
        }

        // Ensure all writes are complete before continuing
        compiler_fence(Ordering::SeqCst);
    }

    /// Reset Core 1
    ///
    /// This forces Core 1 into reset state. After calling this,
    /// Core 1 can be relaunched with `launch_core1`.
    ///
    /// The function blocks until Core 1 has completed reset and is ready
    /// to accept launch commands.
    pub fn reset_core1(&mut self) {
        // Force PROC1 into reset by setting FRCE_OFF
        self.psm.frce_off.set_proc1();

        // Wait for Core 1 to be in reset (done bit goes low)
        while self.psm.done.proc1() {
            rp2350_rt::asm::nop();
        }

        // Clear the force-off to bring Core 1 out of reset
        self.psm.frce_off.clr_proc1();

        // Core 1 will now:
        // 1. Boot from ROM
        // 2. Drain its own FIFO
        // 3. Push a 0 to our FIFO to signal it's ready

        // Wait for Core 1's ready signal (blocking read of 0)
        let response = fifo::read();
        debug_assert_eq!(response, 0, "Core 1 should send 0 after reset");
    }

    /// Check if Core 1 is running (not in reset)
    #[inline]
    pub fn is_core1_running(&self) -> bool {
        self.psm.done.proc1()
    }
}

// ============================================================================
// Utility Functions
// ============================================================================

/// Execute a closure on the current core while holding a spinlock
///
/// This provides a simple way to protect shared data between cores.
///
/// # Type Parameters
///
/// * `N` - The spinlock number (0-31)
/// * `F` - The closure type
/// * `R` - The return type
///
/// # Example
///
/// ```ignore
/// let result = multicore::with_spinlock::<0, _, _>(|| {
///     // Critical section protected by spinlock 0
///     shared_data.modify()
/// });
/// ```
#[inline]
pub fn with_spinlock<const N: u8, F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    let _guard = spinlock::Spinlock::<N>::acquire();
    f()
}
