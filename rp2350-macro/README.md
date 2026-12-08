# rp2350-macro

[English](README.md) | [简体中文](README.zh-CN.md)

Procedural macros for the [`rp2350`](https://crates.io/crates/rp2350) HAL.

## Macros

- `#[main]` — program entry point. Emits the PICOBIN `IMAGE_DEF` boot block,
  releases the hardware spinlocks and enables the DCP and GPIO co-processors
  before calling the user function. Use `#[main(no_image_def)]` to suppress the
  generated boot block when you provide your own.
- `#[exception]` — exception handler for Cortex-M exceptions (`HardFault`,
  `SysTick`, `DefaultHandler`, …). `HardFault` gets an `ExceptionFrame`
  trampoline by default; `#[exception(trampoline = false)]` turns it off.
- `#[bind(IRQ)]` — bind a `fn()` to an interrupt. The function becomes the
  vector-table entry (`export_name = "IRQ_NAME"`), so it runs without a
  trampoline and can itself be `#[ramfunc]`.
- `#[ramfunc]` — place a function in `.ramfunc` so it executes from RAM after
  the runtime copies it there. Implies `#[inline(never)]`.
- `pio_asm!` — compile PIO assembly into a `PioProgram` at build time.

## Usage

The macros are re-exported by the HAL, so depend on that crate and import from
it:

```rust
use rp2350::main;

#[main]
fn main() -> ! {
    loop {}
}
```

Binding an interrupt handler:

```rust
use rp2350::bind;

#[bind(TIMER0_IRQ_0)]
fn on_timer() {
    // clear the timer interrupt source, then handle it
}
```

## License

Licensed under either of MIT or Apache-2.0, at your option.
