# rp2350-pac

[English](README.md) | [简体中文](README.zh-CN.md)

Peripheral Access Crate (PAC) for the RP2350 microcontroller (Raspberry Pi
Pico 2).

Every peripheral in the RP2350 datasheet is exposed as a typed register block
with safe accessors and matching bit-field types. The code is generated from
the `RP2350.yaml` register map, so it tracks the register definitions of the
chip instead of hand-written copies. The YAML is the source of truth: edit it
and run `cargo xtask gen-pac`.

## What it provides

- Register blocks for all RP2350 peripherals (`IO_BANK0`, `PADS_BANK0`, `UART0`,
  `SPI0`, `I2C0`, `PWM`, `ADC`, `DMA`, `PIO0`/`PIO1`, `TIMER0`, `USBCTRL_REGS`, …)
- `Peripherals::take()` for exclusive, singleton ownership of each peripheral,
  plus `unsafe Peripherals::steal()`
- The `Interrupt` enum and `__INTERRUPTS` vector table, used by `rp2350-rt`
- `device.x`, emitted by the build script from the interrupt table, so that
  `rp2350-rt`'s linker script can resolve the interrupt handler symbols
- `InterruptNumber` implementations for `rp2350-rt`'s NVIC helpers

## Usage

```toml
[dependencies]
rp2350-pac = "0.1"
```

```rust
use rp2350_pac::Peripherals;

let dp = Peripherals::take().unwrap();
// Route GPIO25 to the SIO function (FUNCSEL 5 is SIO on RP2350).
dp.IO_BANK0.gpio25_ctrl.write_funcsel(5);
```

Most applications use the [`rp2350`](https://crates.io/crates/rp2350) HAL
instead, which re-exports this crate as `rp2350::pac`.

## Regenerating

The generated code lives in `src/generated` and must not be edited by hand.
After changing `RP2350.yaml` in the workspace root:

```bash
cargo xtask gen-pac            # regenerate the PAC
cargo xtask gen-pac --check    # verify the committed output is up to date
```

## Target

`no_std`, Cortex-M33 (`thumbv8m.main-none-eabihf`). The crate has no features;
the chip variant is selected by the HAL (`rp2350a` / `rp2350b`).

## License

Licensed under either of MIT or Apache-2.0, at your option.
