//! Interrupt Management HAL for RP2350
//!
//! This module provides safe and ergonomic interrupt management for the RP2350
//! microcontroller. It wraps the Cortex-M33 NVIC (Nested Vectored Interrupt Controller)
//! and provides additional utilities for RP2350-specific interrupt handling.
//!
//! ## Dual-Core Interrupt Architecture
//!
//! RP2350 has two Cortex-M33 cores, each with its own **independent NVIC**. The NVIC
//! registers reside on the Private Peripheral Bus (PPB), so reads and writes to
//! `0xE000_E100` always access the *current core's* NVIC — there is no way to
//! directly poke another core's NVIC from software.
//!
//! **Key implications:**
//!
//! - `enable()` / `disable()` / `set_priority()` etc. only affect the **calling core**.
//! - Which core receives an interrupt depends on which core's NVIC enabled it.
//! - If both cores enable the same IRQ, both receive it (for level-triggered
//!   interrupts, the first to acknowledge wins).
//! - To route an interrupt exclusively to one core, enable it only on that
//!   core and leave it disabled on the other.
//!
//! ## Recommended Dual-Core Interrupt Pattern
//!
//! Each core configures its own NVIC in its own initialization code:
//!
//! ```ignore
//! // Core 0 main — handles USB and UART
//! #[main]
//! fn main() -> ! {
//!     unsafe {
//!         interrupt::enable(Interrupt::USBCTRL_IRQ);
//!         interrupt::enable(Interrupt::UART0_IRQ);
//!     }
//!     // launch Core 1...
//! }
//!
//! // Core 1 entry — handles DMA and PIO
//! fn core1_main() -> ! {
//!     unsafe {
//!         interrupt::enable(Interrupt::DMA_IRQ_0);
//!         interrupt::enable(Interrupt::PIO0_IRQ_0);
//!     }
//!     loop { rp2350_rt::asm::wfe(); }
//! }
//! ```
//!
//! ## Cross-Core Interrupt Triggering
//!
//! There is no need to remotely poke another core's NVIC. To trigger an
//! interrupt on the other core, use the hardware mechanisms:
//!
//! - **Doorbell** (`SIO_IRQ_BELL`): 8-bit flag bits; writing one triggers the
//!   other core's interrupt
//! - **FIFO** (`SIO_IRQ_FIFO`): sending data also triggers the other core's interrupt
//! - **Spare IRQ**: 6 software interrupts, triggered on the current core via `pend()`
//!
//! ```ignore
//! use rp2350::multicore::Doorbell;
//!
//! // Core 0: notify Core 1 that there is work to do
//! Doorbell::new().signal(0);
//!
//! // Core 1: handle in the SIO_IRQ_BELL handler
//! #[unsafe(no_mangle)]
//! fn SIO_IRQ_BELL() {
//!     let db = Doorbell::new();
//!     db.clear_local(1);
//!     // handle requests from Core 0...
//! }
//! ```
//!
//! ## Priority System (RP2350)
//!
//! RP2350's Cortex-M33 implements priority in the **high 4 bits** of each
//! 8-bit IPR register field, providing **16 effective levels**. Lower numbers
//! mean higher priority.
//!
//! | Level | 8-bit write value | Hex |
//! |------|-------------|---------|
//! |  0   |   0         | 0x00    | ← highest priority (reset default for all interrupts)
//! |  1   |  16         | 0x10    |
//! |  2   |  32         | 0x20    |
//! |  3   |  48         | 0x30    |
//! |  4   |  64         | 0x40    |
//! |  5   |  80         | 0x50    |
//! |  6   |  96         | 0x60    |
//! |  7   | 112         | 0x70    |
//! |  8   | 128         | 0x80    | ← common mid-range value
//! |  9   | 144         | 0x90    |
//! | 10   | 160         | 0xA0    |
//! | 11   | 176         | 0xB0    |
//! | 12   | 192         | 0xC0    |
//! | 13   | 208         | 0xD0    |
//! | 14   | 224         | 0xE0    |
//! | 15   | 240         | 0xF0    | ← lowest priority
//!
//! **Important details:**
//! - Writing a non-aligned value (e.g. 100) is silently truncated by the
//!   hardware to `value & 0xF0` (i.e. 96). Always use multiples of 16 to
//!   avoid ambiguity.
//! - After reset, all interrupt priority registers are **0x00** (highest).
//! - **`set_priority()` must be called before `enable()`**, otherwise the
//!   first trigger of the interrupt still runs at priority 0 (highest).
//!
//! ## Preemption Behavior
//!
//! Cortex-M33 defaults to PRIGROUP=0 (AIRCR register), meaning all 4 priority
//! bits are used for **preemption priority**, with no sub-priority bits.
//! Effects:
//!
//! - An interrupt with a numerically smaller priority can **preempt** a
//!   running interrupt with a larger value.
//! - Interrupts of equal priority **cannot preempt each other** (they are
//!   handled only after the current ISR returns).
//!
//! ```ignore
//! // Typical priority assignment example:
//! // USBCTRL_IRQ  → 0   (highest, ensures timely USB bus response)
//! // DMA_IRQ_0    → 32  (high, data streaming)
//! // TIMER0_IRQ_0 → 64  (medium)
//! // SPARE_IRQ_0  → 128 (low, application event handling)
//! // SysTick priority is configured separately via SCB's SHPR3 register, same range
//!
//! interrupt::set_priority(Interrupt::USBCTRL_IRQ, 0);
//! interrupt::set_priority(Interrupt::SPARE_IRQ_0, 128);
//! // set the priority before enabling so the first trigger runs at the right priority
//! unsafe {
//!     interrupt::enable(Interrupt::USBCTRL_IRQ);
//!     interrupt::enable(Interrupt::SPARE_IRQ_0);
//! }
//! ```
//!
//! ## Binding Interrupts with the `#[bind]` Macro
//!
//! The `bind` macro binds a function to the specified interrupt vector,
//! generating a `#[no_mangle]` ISR entry point:
//!
//! ```ignore
//! use rp2350::bind;
//!
//! #[bind(SPARE_IRQ_0)]
//! fn event_handler() {
//!     // handle application events
//! }
//! ```
//!
//! **Priority must be set separately before `enable()`** (the macro does not
//! handle it):
//!
//! ```ignore
//! interrupt::set_priority(Interrupt::SPARE_IRQ_0, 128); // set priority first
//! unsafe { interrupt::enable(Interrupt::SPARE_IRQ_0); } // then enable
//! ```
//!
//! ## Features
//!
//! - NVIC control (enable, disable, pend, clear, priority)
//! - Critical sections for interrupt-safe code
//! - Re-export of interrupt numbers from PAC
//!
//! ## Example
//!
//! ```ignore
//! use rp2350::interrupt::{self, Interrupt};
//! use rp2350::pac::Interrupt as IrqNum;
//!
//! // Enable a specific interrupt (on the current core)
//! // must set priority before enabling, otherwise the first trigger runs at priority 0
//! interrupt::set_priority(IrqNum::TIMER0_IRQ_0, 64); // priority level 4
//! unsafe { interrupt::enable(IrqNum::TIMER0_IRQ_0); }
//!
//! // Run code in a critical section (all interrupts disabled)
//! interrupt::free(|_| {
//!     // Interrupt-safe code here
//! });
//! ```
//!
//! ## Interrupt Handler Example
//!
//! ```ignore
//!
//! #[unsafe(no_mangle)]
//! fn TIMER0_IRQ_0() {
//!     // Handle timer0 alarm 0 interrupt
//!     // Remember to clear the interrupt flag!
//! }
//! ```

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU8, Ordering};
use rp2350_rt::peripheral::NVIC;

// Re-export the interrupt enum from PAC for convenience
pub use crate::pac::Interrupt;

// ============================================================================
// NVIC Operations
// ============================================================================

/// Enable an interrupt in the **current core's** NVIC
///
/// This allows the interrupt to be triggered on the calling core only.
/// Note that the peripheral must also have its interrupt enabled
/// (e.g., timer alarm interrupt).
///
/// # Safety
/// Enabling an interrupt can cause the interrupt handler to run at any time.
/// Make sure the handler is properly set up before enabling.
///
/// # Example
/// ```ignore
/// use rp2350::interrupt::{self, Interrupt};
/// use rp2350::pac::Interrupt as IrqNum;
///
/// // Enable timer0 alarm 0 interrupt on whichever core calls this
/// unsafe { interrupt::enable(IrqNum::TIMER0_IRQ_0); }
/// ```
#[inline]
pub unsafe fn enable(interrupt: Interrupt) {
    unsafe {
        NVIC::enable(interrupt as u16);
    }
}

/// Disable an interrupt in the **current core's** NVIC
///
/// This prevents the interrupt from triggering on the calling core.
/// The interrupt remains pending if it was triggered while disabled.
///
/// # Example
/// ```ignore
/// use rp2350::interrupt::{self, Interrupt};
/// use rp2350::pac::Interrupt as IrqNum;
///
/// interrupt::disable(IrqNum::TIMER0_IRQ_0);
/// ```
#[inline]
pub fn disable(interrupt: Interrupt) {
    NVIC::disable(interrupt as u16);
}

/// Check if an interrupt is enabled in the **current core's** NVIC
#[inline]
pub fn is_enabled(interrupt: Interrupt) -> bool {
    NVIC::is_enabled(interrupt as u16)
}

/// Check if an interrupt is pending in the **current core's** NVIC
#[inline]
pub fn is_pending(interrupt: Interrupt) -> bool {
    NVIC::is_pending(interrupt as u16)
}

/// Set an interrupt as pending in the **current core's** NVIC
///
/// This will cause the interrupt handler to run when the interrupt
/// is enabled and has higher priority than the current execution.
#[inline]
pub fn pend(interrupt: Interrupt) {
    NVIC::pend(interrupt as u16);
}

/// Clear a pending interrupt in the **current core's** NVIC
#[inline]
pub fn unpend(interrupt: Interrupt) {
    NVIC::unpend(interrupt as u16);
}

/// Set the priority of an interrupt in the **current core's** NVIC
///
/// RP2350's Cortex-M33 implements **4-bit priority** (the high 4 bits are
/// effective), giving 16 levels total. Lower numbers mean higher priority.
/// The written value is truncated to `value & 0xF0`, so **use multiples of 16**.
///
/// | 8-bit value | Level | Description |
/// |---------|------|------|
/// |   0     |  0   | highest priority (reset default) |
/// |  16     |  1   | |
/// |  32     |  2   | |
/// |  48     |  3   | |
/// |  64     |  4   | |
/// |  80     |  5   | |
/// |  96     |  6   | |
/// | 112     |  7   | |
/// | 128     |  8   | common mid-range value |
/// | 144..224|9..14 | |
/// | 240     | 15   | lowest priority |
///
/// **Must be called before `enable()`**, otherwise the interrupt's first
/// trigger runs at the reset default (0).
///
/// # Arguments
/// * `interrupt` - the interrupt to configure
/// * `priority`  - priority value, use multiples of 16 (0 = highest, 240 = lowest)
///
/// # Safety
/// This function accesses the NVIC registers of the current core. The caller must ensure
/// that setting the priority does not cause any timing or stability issues. Additionally,
/// it is recommended to call this function before `enable()` to ensure the interrupt is
/// triggered with the correct priority from its first occurrence.
///
/// # Example
/// ```ignore
/// use rp2350::interrupt::{self, Interrupt};
///
/// // set priority first, then enable
/// interrupt::set_priority(Interrupt::SPARE_IRQ_0, 128); // level 8
/// unsafe { interrupt::enable(Interrupt::SPARE_IRQ_0); }
/// ```
#[inline]
pub unsafe fn set_priority(interrupt: Interrupt, priority: u8) {
    unsafe {
        NVIC::set_priority(interrupt as u16, priority);
    }
}

/// Get the priority of an interrupt from the **current core's** NVIC
#[inline]
pub fn priority(interrupt: Interrupt) -> u8 {
    NVIC::priority(interrupt as u16)
}

// ============================================================================
// Additional Utilities
// ============================================================================

/// Check if we are currently in an interrupt handler
#[inline]
pub fn in_interrupt() -> bool {
    // Read the IPSR (Interrupt Program Status Register)
    // If non-zero, we're in an exception/interrupt handler
    let ipsr: u32;
    #[allow(asm_sub_register)]
    unsafe {
        core::arch::asm!("mrs {0}, IPSR", out(reg) ipsr, options(nomem, nostack, preserves_flags));
    }
    (ipsr & 0x1FF) != 0
}

// ============================================================================
// Interrupt Groups
// ============================================================================

// NOTE: PAC's `Interrupt` enum already names every IRQ by peripheral (e.g.
// `Interrupt::TIMER0_IRQ_0`, `Interrupt::PWM_IRQ_WRAP_0`). The per-peripheral
// alias modules that previously lived here were pure re-exports with no extra
// value (and one had an incorrect `ALL` array), so they were removed.
// The software-triggered spare IRQs still need a type of their own, so that a
// value can only ever name one of the six: [`Spare`].

/// The six spare (software-triggered) NVIC interrupts, `SPARE_IRQ_0..5`.
///
/// RP2350 exposes six interrupt lines that are not wired to any peripheral;
/// they can only be raised in software with [`pend`]. That makes them a good
/// fit for deferred work / bottom halves: schedule the job from a hardware ISR
/// or from the main loop, and run the time-consuming part here, where higher
/// priority interrupts can still preempt it.
///
/// This is an enum rather than a `usize` index: there are only six legal
/// values, so an out-of-range IRQ cannot be expressed and there is no runtime
/// check or panic path. The variants are constants, so `Spare::Irq5` can be
/// stored in a `const`; `Irq0` is `SPARE_IRQ_0`, and [`index`](Spare::index)
/// can be used directly as an array index.
///
/// # Example
///
/// ```ignore
/// use rp2350::bind;
/// use rp2350::interrupt::Spare;
///
/// /// Deferred work runs at the lowest priority, so hardware interrupts such
/// /// as USB can preempt it at any time.
/// const JOB: Spare = Spare::Irq5;
///
/// #[main]
/// fn main() -> ! {
///     unsafe { JOB.init(240) }; // 4-bit priority, 240 = lowest
///     // ...
///     JOB.trigger(); // schedule one round of the bottom half
///     // ...
/// }
///
/// #[bind(SPARE_IRQ_5)]
/// fn spare_irq_5() {
///     // The hardware cleared the pending bit on entry, so there is no
///     // unpend here. Do one slice of work only; if more is left, trigger
///     // again so the main loop gets a window in between.
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Spare {
    /// `SPARE_IRQ_0`
    Irq0 = 0,
    /// `SPARE_IRQ_1`
    Irq1 = 1,
    /// `SPARE_IRQ_2`
    Irq2 = 2,
    /// `SPARE_IRQ_3`
    Irq3 = 3,
    /// `SPARE_IRQ_4`
    Irq4 = 4,
    /// `SPARE_IRQ_5`
    Irq5 = 5,
}

impl Spare {
    /// Number of spare interrupts.
    pub const COUNT: usize = 6;

    /// All spare interrupts, in ascending order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Irq0,
        Self::Irq1,
        Self::Irq2,
        Self::Irq3,
        Self::Irq4,
        Self::Irq5,
    ];

    /// The matching NVIC interrupt number.
    ///
    /// `const`, so it can be used wherever an `Interrupt` constant expression
    /// is required.
    pub const fn interrupt(self) -> Interrupt {
        match self {
            Self::Irq0 => Interrupt::SPARE_IRQ_0,
            Self::Irq1 => Interrupt::SPARE_IRQ_1,
            Self::Irq2 => Interrupt::SPARE_IRQ_2,
            Self::Irq3 => Interrupt::SPARE_IRQ_3,
            Self::Irq4 => Interrupt::SPARE_IRQ_4,
            Self::Irq5 => Interrupt::SPARE_IRQ_5,
        }
    }

    /// The index in `0..COUNT`, usable as an array index.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Recover a `Spare` from its index.
    ///
    /// Only needed when the index comes from run-time data (configuration,
    /// protocol); out of range returns `None` instead of panicking.
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Irq0),
            1 => Some(Self::Irq1),
            2 => Some(Self::Irq2),
            3 => Some(Self::Irq3),
            4 => Some(Self::Irq4),
            5 => Some(Self::Irq5),
            _ => None,
        }
    }

    /// Set the priority, drop any stale pending bit, and enable the interrupt.
    ///
    /// Only the top 4 bits of `priority` are effective; use multiples of 16,
    /// `0` being the highest and `240` the lowest. Spare interrupts do
    /// deferred work, so they normally take a mid/low priority (128..=240) and
    /// leave the high priorities to real hardware interrupts.
    ///
    /// # Safety
    ///
    /// Same contract as [`set_priority`]: changing a priority changes
    /// preemption relations, so the caller must not break existing timing
    /// assumptions. A matching `#[bind(SPARE_IRQ_n)]` handler must exist as
    /// well, otherwise the interrupt lands in the default handler.
    pub unsafe fn init(self, priority: u8) {
        let irq = self.interrupt();
        unsafe { set_priority(irq, priority) };
        unpend(irq);
        unsafe { enable(irq) };
    }

    /// Raise the interrupt by setting its pending bit.
    ///
    /// Triggering an already pending interrupt does not stack: the handler
    /// still runs only once.
    #[inline]
    pub fn trigger(self) {
        pend(self.interrupt());
    }

    /// Drop a trigger that has not been serviced yet.
    ///
    /// The hardware clears the pending bit when the handler is entered, so a
    /// handler does not need this; it is for the case where work was scheduled
    /// and then cancelled.
    #[inline]
    pub fn cancel(self) {
        unpend(self.interrupt());
    }

    /// Whether a trigger is pending (scheduled but not serviced yet).
    #[inline]
    pub fn is_pending(self) -> bool {
        is_pending(self.interrupt())
    }

    /// Whether the interrupt is enabled on the current core.
    #[inline]
    pub fn is_enabled(self) -> bool {
        is_enabled(self.interrupt())
    }
}

impl From<Spare> for Interrupt {
    #[inline]
    fn from(spare: Spare) -> Self {
        spare.interrupt()
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for Spare {
    fn format(&self, f: defmt::Formatter) {
        defmt::write!(f, "Spare::Irq{}", self.index())
    }
}

// ============================================================================
// Helper Functions
// ============================================================================

/// Disable all interrupts and return a guard that re-enables them on drop
///
/// This is useful for RAII-style critical sections.
///
/// # Example
/// ```ignore
/// use rp2350::interrupt;
///
/// {
///     let _guard = interrupt::disable_all();
///     // All interrupts disabled here
///     // ...
/// } // Interrupts automatically restored here
/// ```
pub fn disable_all() -> InterruptGuard {
    let was_enabled = rp2350_rt::interrupt::is_enabled();
    rp2350_rt::interrupt::disable();
    InterruptGuard { was_enabled }
}

/// Guard that re-enables interrupts when dropped
pub struct InterruptGuard {
    was_enabled: bool,
}

impl Drop for InterruptGuard {
    fn drop(&mut self) {
        if self.was_enabled {
            unsafe { rp2350_rt::interrupt::enable() };
        }
    }
}

// ============================================================================
// Processor ID Detection
// ============================================================================

/// Get the ID of the currently executing core
///
/// Useful in interrupt handlers to determine which core the current code is
/// running on.
#[inline]
pub fn current_core() -> crate::multicore::CoreId {
    crate::multicore::core_id()
}

/// Token proving code is running in a critical section (interrupts disabled).
///
/// The lifetime ties any borrow taken through the token to the [`free`] call
/// that created it, so a reference cannot escape the critical section.
#[derive(Clone, Copy)]
pub struct CriticalSection<'a> {
    _marker: core::marker::PhantomData<(&'a (), *const ())>,
}

impl<'a> CriticalSection<'a> {
    /// Create a new critical section token.
    ///
    /// # Safety
    ///
    /// Must only be called when interrupts are actually disabled.
    #[inline(always)]
    pub(crate) unsafe fn new() -> Self {
        Self {
            _marker: core::marker::PhantomData,
        }
    }
}

/// A cell that can only be reached from an interrupt-disabled critical section.
///
/// This is the common primitive used by both the RP2350 and ESP32-P4 HALs. It is
/// deliberately not a blocking `Mutex`: access is granted by the
/// [`CriticalSection`] token.
///
/// On the ESP32-P4, [`free`] only disables interrupts on the calling hart, so a
/// `CriticalCell` there must stay on one core. On the RP2350, `free` also takes
/// spinlock-31, so a cell shared between the two cores is serialized.
///
/// # Example
///
/// ```ignore
/// use core::cell::Cell;
/// use rp2350_rt::interrupt::{self, CriticalCell};
///
/// static COUNTER: CriticalCell<Cell<u32>> = CriticalCell::new(Cell::new(0));
///
/// fn main() {
///     interrupt::free(|cs| {
///         COUNTER.borrow(cs).set(COUNTER.borrow(cs).get() + 1);
///     });
/// }
/// ```
pub struct CriticalCell<T> {
    data: UnsafeCell<T>,
}

// SAFETY: the only way to reach `data` is through a `CriticalSection` token,
// which proves the caller holds the critical section. On the P4 that excludes
// only the calling core's handlers, so a P4 cell stays on one core; on the
// RP2350 `free`'s spinlock excludes both cores.
unsafe impl<T> Sync for CriticalCell<T> {}

impl<T> CriticalCell<T> {
    /// Create a new cell containing `value`.
    #[inline(always)]
    pub const fn new(value: T) -> Self {
        Self {
            data: UnsafeCell::new(value),
        }
    }

    /// Borrow the data immutably.
    ///
    /// Requires a [`CriticalSection`] token proving interrupts are disabled.
    #[inline(always)]
    pub fn borrow<'a>(&'a self, _cs: CriticalSection<'a>) -> &'a T {
        // SAFETY: see the `Sync` implementation.
        unsafe { &*self.data.get() }
    }

    /// Mutate the data with interrupts disabled.
    ///
    /// The closure cannot leak a `&mut` out of the critical section; prefer this
    /// over raw pointer access when mutation is needed.
    #[inline(always)]
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        free(|_| f(unsafe { &mut *self.data.get() }))
    }

    /// Get a raw pointer to the contained data.
    #[inline(always)]
    pub fn as_ptr(&self) -> *mut T {
        self.data.get()
    }
}

/// Compatibility alias for the old name of [`CriticalCell`].
pub type Mutex<T> = CriticalCell<T>;

/// Execute a closure with interrupts disabled
///
/// This is a critical section - the closure runs atomically with respect
/// to all configurable interrupts. After the closure returns, the previous
/// interrupt state is restored.
///
/// Implemented directly via the same spinlock-31 and per-core nesting counter
/// used by `critical_section::Impl`, so nesting between `interrupt::free` and
/// `critical_section::with` (e.g. from `defmt`) is fully coherent and
/// deadlock-free.
///
/// # Example
///
/// ```ignore
/// use rp2350_rt::interrupt;
///
/// static mut COUNTER: u32 = 0;
///
/// let value = interrupt::free(|_cs| {
///     // Safe to access COUNTER - interrupts are disabled
///     unsafe {
///         COUNTER += 1;
///         COUNTER
///     }
/// });
/// ```
#[inline]
pub fn free<F, R>(f: F) -> R
where
    F: for<'a> FnOnce(CriticalSection<'a>) -> R,
{
    // Call the low-level implementation directly; it shares the same
    // CS_NESTING counters and spinlock-31 with critical_section::Impl (when
    // enabled), so both paths are fully coherent and deadlock-free.
    let primask = cs_acquire();
    let result = f(unsafe { CriticalSection::new() });
    unsafe { cs_release(primask) };
    result
}

// ============================================================================
// Critical Section Core — spinlock-31 + per-core nesting counter
//
// This lives here so that `free()` can call the same logic directly,
// and `critical_section_impl` (when enabled) is just a thin wrapper that
// registers the same acquire/release pair as the `critical_section::Impl`.
// ============================================================================

/// Per-core critical-section nesting counter (indexed by core ID 0/1)
pub(crate) static CS_NESTING: [AtomicU8; 2] = [AtomicU8::new(0), AtomicU8::new(0)];

#[inline]
fn cs_spinlock_acquire() {
    // Read SIO spinlock-31: a non-zero return means acquisition succeeded
    // (the hardware guarantees atomicity)
    while unsafe { &*crate::sio::REGS }.spinlock31.spinlock31() == 0 {
        core::hint::spin_loop();
    }
}

#[inline]
fn cs_spinlock_release() {
    // Write any value to release spinlock-31
    unsafe { &*crate::sio::REGS }.spinlock31.write_spinlock31(1);
}

/// Enter a critical section: disable the local core's interrupts and acquire
/// spinlock-31 (nesting supported)
///
/// Returns the PRIMASK value before the call, for [`cs_release`] to restore.
#[inline]
pub(crate) fn cs_acquire() -> u32 {
    // 1. Save the current interrupt state
    let primask = rp2350_rt::register::primask::read_raw();
    // 2. Disable the local core's interrupts
    rp2350_rt::interrupt::disable();
    // 3. Update the nesting counter; only acquire spinlock-31 when it goes
    //    0 → 1
    let core = unsafe { &*crate::sio::REGS }.cpuid.cpuid() as usize;
    let prev = CS_NESTING[core].fetch_add(1, Ordering::Acquire);
    if prev == 0 {
        cs_spinlock_acquire();
    }
    primask
}

/// Exit a critical section: release spinlock-31 and restore interrupt state
/// (nesting supported)
///
/// # Safety
/// `primask` must be the value returned by the matching [`cs_acquire`] call.
#[inline]
pub(crate) unsafe fn cs_release(primask: u32) {
    // 1. Update the nesting counter; only release spinlock-31 when it goes
    //    1 → 0
    let core = unsafe { &*crate::sio::REGS }.cpuid.cpuid() as usize;
    let prev = CS_NESTING[core].fetch_sub(1, Ordering::Release);
    if prev == 1 {
        cs_spinlock_release();
    }
    // 2. Restore the previous interrupt state
    unsafe { rp2350_rt::register::primask::write_raw(primask) };
}
