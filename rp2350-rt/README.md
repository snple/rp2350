# rp2350-rt

[English](README.md) | [简体中文](README.zh-CN.md)

Runtime support for RP2350 Cortex-M33 microcontrollers.

`rp2350-rt` is the small layer between `cargo`, the linker and an application:
it provides the reset handler and vector table, core register and instruction
wrappers, and the linker scripts.

## What it provides

- Low-level assembly helpers (`WFI`, `WFE`, `SEV`, `NOP`, barriers, saturating
  arithmetic, …)
- Core register access (`PRIMASK`, `BASEPRI`, `FAULTMASK`, `CONTROL`, `MSP`,
  `PSP`, `MSPLIM`, `PSPLIM`, `NSACR`)
- Core peripherals (`NVIC`, `SCB`, `SysTick`, `MPU`, `FPU`, `SAU`)
- Interrupt helpers: global enable/disable, `is_enabled`, and BASEPRI priority
  masking
- Runtime startup code (`Reset`, vector table) and `link.x` / `link_ram.x`
- `ExceptionFrame`, used by `#[exception]` HardFault handlers

## Features

| Feature | Default | Effect |
|---------|---------|--------|
| `rt` | yes | Startup code, vector table and linker script |
| `run-from-ram` | no | Copy `.text` and `.rodata` into RAM at startup |
| `boot2` | no | Call a linked `rp2350-boot2` blob from `Reset`; the `boot2-<part>` features imply it |

`boot2-w25q80` and `boot2-generic-03h` select the flash part. Enabling `boot2`
without a variant is a compile error in `rp2350-boot2`, not an empty section.

## Startup sequence

`Reset` runs, in order:

1. `run-from-ram`: copy `.text` into RAM
2. `run-from-ram`: copy `.rodata` into RAM and synchronise the pipeline
3. copy `.ramfunc` into RAM, so `#[ramfunc]` code is callable from the
   remaining steps and from fault handlers
4. `boot2`: copy the linked XIP setup blob onto the stack and run it
5. call `__pre_init`
6. copy `.data` from flash
7. zero `.bss`
8. set `MSPLIM` and enable the FPU
9. call `main`

## Linker scripts

The crate ships `link.x` and `link_ram.x`; the build script copies the one
selected by the `run-from-ram` feature into `OUT_DIR` as `link.x` and adds that
directory to the linker search path.

Both scripts `INCLUDE device.x`, which is **not** provided here but by
`rp2350-pac`'s build script, so any binary using these scripts must also depend
on `rp2350-pac`. The `rp2350` HAL does that automatically.

Both scripts also define the `.boot2` output section that `rp2350-boot2` fills,
bounded by `__boot2_start__` / `__boot2_end__` and asserted to fit in 256 bytes.

## Usage

```toml
[dependencies]
rp2350-rt = "0.1"
```

Most applications use the [`rp2350`](https://crates.io/crates/rp2350) HAL, which
re-exports this crate as `rp2350::rt`.

## Target

`no_std`, Cortex-M33 (`thumbv8m.main-none-eabihf`).

## License

Licensed under either of MIT or Apache-2.0, at your option.
