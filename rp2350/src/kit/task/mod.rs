//! Interrupt-based task system
//!
//! Provides event-driven multi-tasking that leverages RP2350's interrupt
//! system for efficient task scheduling.
//!
//! ## Design philosophy
//!
//! ```text
//! ┌─────────────────────────────────────┐
//! │         hardware interrupts (GPIO, UART...)  │  ← highest priority
//! └──────────────┬──────────────────────┘
//!                │ send event
//!                ▼
//! ┌─────────────────────────────────────┐
//! │           event queue                │  ← bridge between ISR and main loop
//! └──────────────┬──────────────────────┘
//!                │ consume event
//!                ▼
//! ┌─────────────────────────────────────┐
//! │           main loop                 │  ← handles events
//! │   while let Some(e) = queue.pop()   │
//! │   cortex_m::asm::wfi()              │  ← power saving
//! └─────────────────────────────────────┘
//! ```
//!
//! ## Software interrupts
//!
//! RP2350 provides 6 Spare IRQs (SPARE_IRQ_0 ~ SPARE_IRQ_5) that can be used
//! to implement software-triggered deferred tasks.
//!
//! ```ignore
//! use rp2350::interrupt::Spare;
//!
//! const TASK: Spare = Spare::Irq0;
//!
//! // Set the priority (multiples of 16, 240 = lowest) and enable it.
//! // This must happen before the first trigger.
//! unsafe { TASK.init(200) };
//!
//! // Raise it by setting the pending bit. Already-pending does not stack.
//! TASK.trigger();
//!
//! // Bind the handler into the vector table; on entry the hardware has
//! // already cleared the pending bit.
//! #[bind(SPARE_IRQ_0)]
//! fn spare_irq_0() {
//!     // handle the deferred task
//! }
//! ```
//!
//! ## Complete example
//!
//! ```ignore
//! use rp2350::interrupt::Spare;
//! use rp2350::kit::task::{Event, EventQueue};
//! use rp2350::{bind, main};
//!
//! const EVT_BUTTON: u16 = 1;
//! const EVT_WORK_DONE: u16 = 2;
//!
//! /// Spare IRQs only do deferred work, so they take a low priority and let
//! /// hardware interrupts preempt them at any time.
//! const WORK: Spare = Spare::Irq0;
//!
//! static EVENTS: EventQueue = EventQueue::new();
//!
//! #[main]
//! fn main() -> ! {
//!     unsafe { WORK.init(200) };
//!
//!     loop {
//!         while let Some(event) = EVENTS.pop() {
//!             match event.id {
//!                 // The main loop only schedules work; the long part runs
//!                 // in the spare IRQ.
//!                 EVT_BUTTON => WORK.trigger(),
//!                 EVT_WORK_DONE => { /* update state from event.data */ }
//!                 _ => {}
//!             }
//!         }
//!         rp2350::rt::asm::wfi();
//!     }
//! }
//!
//! // Hardware interrupt: high priority, only fetches data and posts an event.
//! #[bind(IO_IRQ_BANK0)]
//! fn io_irq_bank0() {
//!     // clear the interrupt flags ...
//!     EVENTS.push(Event::new(EVT_BUTTON, 0));
//! }
//!
//! // Spare IRQ: low-priority background task, reports back through the queue.
//! #[bind(SPARE_IRQ_0)]
//! fn spare_irq_0() {
//!     let result = do_heavy_work();
//!     EVENTS.push(Event::new(EVT_WORK_DONE, result));
//! }
//! ```

mod event;

pub use event::MpscQueue;
pub use event::{DEFAULT_QUEUE_SIZE, Event, EventQueue, GenericQueue};
