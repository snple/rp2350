# rp2350

[English](README.md) | [简体中文](README.zh-CN.md)

Hardware abstraction layer for RP2350 microcontrollers.

`rp2350` provides a `no_std` HAL for RP2350-based boards (Raspberry Pi Pico 2
family), together with the runtime and PAC re-exports needed to bring up a
bare-metal application.

## What it includes

- Drivers for GPIO/SIO, UART, SPI, I2C, PWM, ADC, DMA, TIMER, SysTick, watchdog,
  TRNG, SHA-256, DCP, PIO, interpolator, multicore, QSPI/XIP, OTP, POWMAN/AON
  timer and the clock tree
- `Pins` / `Pin<N>` GPIO API with compile-time pin numbers
- Re-exports of `rp2350-pac` as `rp2350::pac` and `rp2350-rt` as `rp2350::rt`
  (plus `CorePeripherals`)
- Attribute and function-like macros: `#[main]`, `#[exception]`, `#[bind]`,
  `#[ramfunc]`, `pio_asm!`
- `rp2350::kit`: `StaticCell` storage and interrupt-safe event queues for
  interrupt-driven firmware
- Optional `defmt` integration and a built-in panic handler for bare-metal
  targets

## Features

| Feature | Default | Effect |
|---------|---------|--------|
| `defmt` | yes | `defmt` logging support |
| `rp2350a` | yes | RP2350A, GPIO 0-29 |
| `rp2350b` | no | RP2350B, GPIO 0-47 (mutually exclusive with `rp2350a`) |
| `critical-section-impl` | yes | Register this crate as the `critical-section` provider |
| `panic-handler` | yes | Built-in `#[panic_handler]` for bare-metal binaries |
| `run-from-ram` | no | Copy `.text` and `.rodata` to RAM at startup |
| `boot2` | no | Bare switch for the optional boot2 stage below |
| `boot2-w25q80` | no | Link boot2 for W25Q80-family quad flash |
| `boot2-generic-03h` | no | Link boot2 for flash that only supports `03h` serial reads |

Default features: `defmt`, `rp2350a`, `critical-section-impl`, `panic-handler`.

### Flash boot and boot2

RP2350 does not need a second stage boot loader to start. The boot ROM
configures XIP well enough by itself and enters the image through the
`IMAGE_DEF` boot block that `#[main]` emits. What the ROM does not do is make
XIP fast.

The `boot2-w25q80` feature links an optional 256-byte XIP setup function from
`rp2350-boot2`. `rp2350-rt` copies it onto the stack and calls it before
`.data` is initialised, because it rewrites the QMI timing registers that
govern instruction fetch. It raises the interface clock, sets an RX sampling
delay and switches the flash to quad continuous reads (`EBh` with mode bits)
instead of single-bit `03h` reads. `boot2-generic-03h` does everything except
the quad switch, for flash that cannot do it.

The features are split in two layers: `boot2` is the bare switch (`rp2350-rt`
then calls the blob from `Reset`), and each `boot2-<part>` feature selects the
flash part and implies the switch. Feature names carry the part number, so
further variants can be added later; enabling `boot2` without a part is a
compile error rather than a silently empty `.boot2`.

Both are off by default. Enable one per application:

```toml
rp2350 = { version = "0.2", features = ["boot2-w25q80"] }
```

See [`docs/boot2.md`](../docs/boot2.md) for what the blob does, the 256-byte
limit and how to verify a build.

## Quick start

Add the HAL to your embedded crate. If you want the same `defmt` logging setup
as the workspace blink example, add `defmt-rtt` as well:

```toml
[dependencies]
rp2350 = "0.2"
defmt = "1.2"
defmt-rtt = "1.3"
```

Complete blink example:

```rust
#![no_std]
#![no_main]

use defmt::*;
use defmt_rtt as _;

use rp2350::clocks::ClockBuilder;
use rp2350::gpio::Pins;
use rp2350::main;
use rp2350::pac::Peripherals;
use rp2350::rt::peripheral::Peripherals as CorePeripherals;

#[main]
fn main() -> ! {
    info!("RP2350 started!");

    // Device peripherals: clocks and GPIO.
    let dp = Peripherals::take().unwrap();
    let clocks = ClockBuilder::new().build(dp.CLOCKS, dp.XOSC, dp.PLL_SYS, dp.PLL_USB);
    let pins = Pins::init(dp.IO_BANK0, dp.PADS_BANK0);

    // GPIO 25 is the on-board LED on a Pico 2.
    let mut led = pins.pin::<25>();
    led.into_output();

    // Core peripherals (NVIC, SCB, SYST, MPU, FPU, SAU).
    let cp = CorePeripherals::take().unwrap();
    let delay = rp2350::Delay::init(cp.SYST, &clocks);

    loop {
        led.toggle();
        info!("LED toggled");
        delay.delay_ms(500);
    }
}
```

`Delay::init` takes `&Clocks` and uses the configured `clk_sys`, so the delay
matches what `ClockBuilder` actually programmed. If the clock tree is not
configured through this HAL, use `Delay::from_freq(syst, freq_hz)` and pass the
frequency yourself.

`#[main]` emits the `IMAGE_DEF` boot block, clears all hardware spinlocks and
enables the DCP and GPIO co-processors. To supply your own image definition,
opt out with `#[main(no_image_def)]` and place an `IMAGE_DEF` static in
`.start_block` yourself.

## Common imports

`rp2350` re-exports the most commonly used types from the HAL root, so simple
applications can import directly from the crate:

```rust
use rp2350::{Clocks, Delay, Dma, Pins, Pwm, Timer0, Uart0, Watchdog};
```

Lower-level access is available through:

```rust
use rp2350::pac;
use rp2350::rt;
```

`Delay` and `SysTick` are deliberately separate types: `SysTick` is the bare
counter and interrupt control (no clock frequency), while `Delay` owns the
frequency and is the type that implements `DelayUs`.

## Notes

- This crate targets bare-metal RP2350 (`thumbv8m.main-none-eabihf`).
- If your final binary defines its own `#[panic_handler]`, disable the
  `panic-handler` feature.
- To target RP2350B, disable the default chip feature and enable `rp2350b`
  instead. `--no-default-features` also removes the other defaults, so list
  them explicitly.

## Examples

The workspace contains 70 runnable binaries in the `rp2350-examples` crate,
covering GPIO, clocks, DMA, PIO, PWM, timers, ADC, USB, BLDC control, CAN,
displays and more. See [`rp2350-examples/`](../rp2350-examples/) and the
workspace README.

## License

Licensed under either of MIT or Apache-2.0, at your option.
