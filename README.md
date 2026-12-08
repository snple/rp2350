# rp2350

[English](README.md) | [简体中文](README.zh-CN.md)

> `no_std` Rust support for the RP2350 (Raspberry Pi Pico 2 / Pico 2 W): HAL, PAC,
> runtime, boot2, procedural macros, a USB device stack and board-level examples.

[![CI](https://github.com/snple/rp2350/actions/workflows/ci.yml/badge.svg)](https://github.com/snple/rp2350/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rp2350.svg)](https://crates.io/crates/rp2350)
[![docs.rs](https://docs.rs/rp2350/badge.svg)](https://docs.rs/rp2350)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

## Features

- **Peripheral coverage** — GPIO/SIO, UART, SPI, I2C, PWM, ADC, DMA, timers,
  SysTick, watchdog, TRNG, SHA-256, DCP, PIO, interpolator, multicore, QSPI/XIP,
  OTP, power management (POWMAN / AON timer) and the clock tree.
- **PAC generated from a YAML register map** — register definitions track the
  RP2350 datasheet; `cargo xtask gen-pac` regenerates them in one step.
- **Zero-cost ownership model** — every peripheral is owned by a HAL struct;
  `steal()` and, where a driver exposes it, `regs()` are the explicit escape
  hatches.
- **Optional boot2** — a 256-byte XIP setup blob that switches flash from
  single-bit `03h` reads to fast quad reads. Off by default.
- **USB device stack** — CDC ACM, CDC NCM, HID (keyboard, mouse, power device),
  GS_USB, i2c-tiny-usb, UAC 1.0 and UAC 2.0.
- **Utility kit** — `StaticCell` storage and interrupt-safe event queues for
  interrupt-driven firmware (`rp2350::kit`).
- **Board-level examples** — 70 runnable binaries, including BLDC control
  (DRV8323 / MCT8316Z), TCAN4550, ST7789 and TPS92201.
- Supports both `rp2350a` (30 GPIO) and `rp2350b` (48 GPIO) chip variants.

## Crates

The repository is a workspace with one responsibility per crate:

| Crate | Purpose |
|-------|---------|
| [`rp2350`](rp2350/) | **HAL**: hand-written high-level API; one module per PAC peripheral |
| [`rp2350-pac`](rp2350-pac/) | **PAC**: generated from `RP2350.yaml`; register blocks, field constants and accessors. Do not edit by hand |
| [`rp2350-rt`](rp2350-rt/) | **Runtime**: `Reset`, vector table, `link.x` / `link_ram.x`, core registers and instruction wrappers |
| [`rp2350-boot2`](rp2350-boot2/) | **Optional boot2**: a position-independent XIP setup blob (≤ 256 bytes), copied to RAM and executed from there |
| [`rp2350-macro`](rp2350-macro/) | **Procedural macros**: `#[main]`, `#[exception]`, `#[bind]`, `#[ramfunc]`, `pio_asm!` |
| [`rp2350-usb`](rp2350-usb/) | **USB device stack**: bus driver and RP2350 classes; the MCU-independent core lives in the external [`usb-stack`](../usb-stack/) crate |
| [`rp2350-examples`](rp2350-examples/) | Standalone example binaries |
| [`xtask`](xtask/) | Build helpers: `cargo xtask gen-pac` (generate the PAC from `RP2350.yaml`) and `cargo xtask svd-to-yaml` (rebuild the YAML from a vendor SVD) |

Dependency direction:

- `rp2350-examples` depends on `rp2350` and `rp2350-usb`.
- `rp2350` depends on `rp2350-pac`, `rp2350-rt` and `rp2350-macro`.
- `rp2350-usb` depends on `rp2350-pac`, `rp2350-rt` and the external `usb-stack`.
- `rp2350-pac` depends on `rp2350-rt` for the `InterruptNumber` implementation.
- `rp2350-rt` optionally links `rp2350-boot2`.

## Quick start

```toml
[dependencies]
rp2350 = "0.1"
defmt = "1.2"
defmt-rtt = "1.3"
```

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
    let dp = Peripherals::take().unwrap();
    let clocks = ClockBuilder::new().build(dp.CLOCKS, dp.XOSC, dp.PLL_SYS, dp.PLL_USB);
    let pins = Pins::init(dp.IO_BANK0, dp.PADS_BANK0);

    let mut led = pins.pin::<25>();
    led.into_output();

    let cp = CorePeripherals::take().unwrap();
    let delay = rp2350::Delay::init(cp.SYST, &clocks);

    loop {
        led.toggle();
        info!("LED toggled");
        delay.delay_ms(500);
    }
}
```

`#[main]` emits the `IMAGE_DEF` boot block the boot ROM expects, clears all
hardware spinlocks and enables the DCP and GPIO co-processors. No hand-written
`.start_block` is needed.

Your own project needs three scaffolding files, which you can copy from
[`rp2350-examples`](rp2350-examples/):

- `memory.x` — flash / RAM layout
- `build.rs` — copies `memory.x` into `OUT_DIR` and adds `-Tdefmt.x` when `defmt` is enabled
- `.cargo/config.toml` — default target and runner; the linker flags (`-Tlink.x`,
  `--nmagic`, `target-cpu=cortex-m33`) are defined once in the
  [workspace `.cargo/config.toml`](.cargo/config.toml), so an independent
  project has to add them itself

## Building and flashing examples

You need the `thumbv8m.main-none-eabihf` target (declared in
`rust-toolchain.toml`) and [`probe-rs`](https://probe.rs/):

```bash
rustup target add thumbv8m.main-none-eabihf
cargo install probe-rs-tools

cd rp2350-examples
cargo run --bin blink
```

`rp2350-examples/.cargo/config.toml` configures the runner as
`probe-rs run --chip RP235x --protocol swd`; change that line to use
`rp2350tool` instead.

### Chip variant

`rp2350a` (GPIO 0-29) and `rp2350b` (GPIO 0-47) are mutually exclusive;
`rp2350a` is the default. `--no-default-features` also turns off `defmt` and the
other defaults, so list every feature you need explicitly when switching to
RP2350B:

```bash
cargo build -p rp2350-examples --no-default-features \
  --features rp2350b,defmt,critical-section-impl,panic-handler
```

### Optional boot2

boot2 speeds up XIP; it is off by default. Enable one variant per application:

```bash
cargo run --bin blink --features boot2-w25q80
# or, for flash that cannot do quad reads:
cargo run --bin blink --features boot2-generic-03h
```

See [`docs/boot2.md`](docs/boot2.md) for what the blob changes and how to
verify it.

## Regenerating the PAC

After `RP2350.yaml` changes:

```bash
cargo xtask gen-pac            # regenerate rp2350-pac/src/generated
cargo xtask gen-pac --check    # verify the committed output matches the register map (used by CI)
```

## Documentation

| Document | Contents |
|----------|----------|
| [`docs/boot2.md`](docs/boot2.md) | What boot2 does, why it is optional, the 256-byte limit, how to verify it |
| [`docs/pwm.md`](docs/pwm.md) | PWM hardware model: frequency, duty cycle and tachometer math for output/input modes |
| [`docs/usb_servo_protocol.md`](docs/usb_servo_protocol.md) | Host protocol for the two-servo USB controller |
| [`docs/style-guide.md`](docs/style-guide.md) | Project conventions: module skeleton, ownership model, error handling |
| [`rp2350/README.md`](rp2350/README.md) | HAL feature list and a complete example |
| [`rp2350-pac/README.md`](rp2350-pac/README.md) | What the PAC provides and how it is generated |
| [`rp2350-rt/README.md`](rp2350-rt/README.md) | Startup sequence, features and linker scripts |
| [`rp2350-boot2/README.md`](rp2350-boot2/README.md) | boot2 variants and their feature flags |
| [`rp2350-macro/README.md`](rp2350-macro/README.md) | The procedural macros |
| [`rp2350-usb/README.md`](rp2350-usb/README.md) | USB stack layout and class usage |

Each README also has a Chinese translation (`README.zh-CN.md` in the same
directory). API documentation is on [docs.rs](https://docs.rs/rp2350).

## Development

```bash
cargo fmt --all -- --check
cargo build --workspace --target thumbv8m.main-none-eabihf --exclude xtask
cargo clippy --workspace --target thumbv8m.main-none-eabihf --exclude xtask -- -D warnings
cargo clippy -p xtask -- -D warnings
```

CI additionally runs `cargo xtask gen-pac --check` and builds the examples for
the RP2350B variant; see [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## License

Licensed under either of MIT or Apache-2.0, at your option:

- [LICENSE-MIT](LICENSE-MIT)
- [LICENSE-APACHE](LICENSE-APACHE)
