# rp2350

[English](README.md) | [简体中文](README.zh-CN.md)

> RP2350（Raspberry Pi Pico 2 / Pico 2 W）的 Rust `no_std` 嵌入式支持：HAL、PAC、
> 运行时、boot2、过程宏、USB 设备栈与板级示例。

[![CI](https://github.com/snple/rp2350/actions/workflows/ci.yml/badge.svg)](https://github.com/snple/rp2350/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rp2350.svg)](https://crates.io/crates/rp2350)
[![docs.rs](https://docs.rs/rp2350/badge.svg)](https://docs.rs/rp2350)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#许可证)

## 特性

- **外设覆盖**：GPIO/SIO、UART、SPI、I2C、PWM、ADC、DMA、定时器、SysTick、
  Watchdog、TRNG、SHA-256、DCP、PIO、插值器、Multicore、QSPI/XIP、OTP、
  电源管理（POWMAN / AON timer）以及时钟树。
- **PAC 由 YAML 寄存器表生成**：寄存器定义与 RP2350 datasheet 同步，
  `cargo xtask gen-pac` 一条命令即可重新生成。
- **零成本所有权模型**：每个外设由 HAL 结构体独占，`steal()` 与（驱动提供时的）
  `regs()` 是显式的逃生口。
- **可选 boot2**：256 字节的 XIP 配置 blob，把 flash 从单比特 `03h` 读切到高速 quad 读。
  默认关闭。
- **USB 设备栈**：CDC ACM、CDC NCM、HID（键盘 / 鼠标 / 电源设备）、GS_USB、
  i2c-tiny-usb、UAC 1.0 与 UAC 2.0。
- **通用工具集**：面向中断驱动固件的 `StaticCell` 存储与中断安全事件队列
  （`rp2350::kit`）。
- **板级示例**：70 个可运行的二进制，包括 BLDC 控制（DRV8323 / MCT8316Z）、
  TCAN4550、ST7789 与 TPS92201。
- 支持 `rp2350a`（30 GPIO）与 `rp2350b`（48 GPIO）两种芯片型号。

## Crate 结构

本仓库是一个 workspace，每个 crate 只负责一件事：

| Crate | 说明 |
|-------|------|
| [`rp2350`](rp2350/) | **HAL**：手写的高层 API，每个 PAC 外设对应一个 HAL 模块 |
| [`rp2350-pac`](rp2350-pac/) | **PAC**：由 `RP2350.yaml` 生成，提供寄存器块、字段常量与访问器。勿手改 |
| [`rp2350-rt`](rp2350-rt/) | **运行时**：`Reset`、向量表、`link.x` / `link_ram.x`、核心寄存器与指令封装 |
| [`rp2350-boot2`](rp2350-boot2/) | **可选 boot2**：位置无关的 XIP 配置 blob（≤ 256 字节），拷到 RAM 执行 |
| [`rp2350-macro`](rp2350-macro/) | **过程宏**：`#[main]`、`#[exception]`、`#[bind]`、`#[ramfunc]`、`pio_asm!` |
| [`rp2350-usb`](rp2350-usb/) | **USB 设备栈**：总线驱动与 RP2350 专属类；与 MCU 无关的核心在仓库外的 [`usb-stack`](../usb-stack/) crate |
| [`rp2350-examples`](rp2350-examples/) | 各外设的独立示例二进制 |
| [`xtask`](xtask/) | 构建辅助：`cargo xtask gen-pac`（从 `RP2350.yaml` 生成 PAC）、`cargo xtask svd-to-yaml`（由厂商 SVD 重建 YAML） |

依赖方向：

- `rp2350-examples` 依赖 `rp2350` 与 `rp2350-usb`。
- `rp2350` 依赖 `rp2350-pac`、`rp2350-rt` 与 `rp2350-macro`。
- `rp2350-usb` 依赖 `rp2350-pac`、`rp2350-rt` 与仓库外的 `usb-stack`。
- `rp2350-pac` 依赖 `rp2350-rt`（用于 `InterruptNumber` 实现）。
- `rp2350-rt` 可选链接 `rp2350-boot2`。

## 快速开始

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

`#[main]` 会自动生成 boot ROM 需要的 `IMAGE_DEF` boot block，清空所有硬件
spinlock，并使能 DCP 与 GPIO 协处理器，因此用户代码不需要手写 `.start_block`。

自己的工程还需要三份脚手架文件，可直接从 [`rp2350-examples`](rp2350-examples/) 拷贝：

- `memory.x`：flash / RAM 布局
- `build.rs`：把 `memory.x` 放进 `OUT_DIR`，并在启用 `defmt` 时加上 `-Tdefmt.x`
- `.cargo/config.toml`：默认 target 与 runner；链接参数（`-Tlink.x`、`--nmagic`、
  `target-cpu=cortex-m33`）统一定义在 [workspace 的 `.cargo/config.toml`](.cargo/config.toml)，
  独立工程需要自行补上

## 构建与烧写示例

需要 `thumbv8m.main-none-eabihf` target（`rust-toolchain.toml` 已声明）与
[`probe-rs`](https://probe.rs/)：

```bash
rustup target add thumbv8m.main-none-eabihf
cargo install probe-rs-tools

cd rp2350-examples
cargo run --bin blink
```

`rp2350-examples/.cargo/config.toml` 已把 runner 配成
`probe-rs run --chip RP235x --protocol swd`；换用 `rp2350tool` 时改那一行即可。

### 芯片型号

`rp2350a`（GPIO 0-29）与 `rp2350b`（GPIO 0-47）互斥，默认 `rp2350a`。
`--no-default-features` 会一并关掉 `defmt` 等默认特性，所以切到 RP2350B 时要把
需要的特性全部显式列出：

```bash
cargo build -p rp2350-examples --no-default-features \
  --features rp2350b,defmt,critical-section-impl,panic-handler
```

### 可选 boot2

boot2 用于提升 XIP 速度，默认关闭。每个应用只启用一个变体：

```bash
cargo run --bin blink --features boot2-w25q80
# 或不支持 quad 读的 flash：
cargo run --bin blink --features boot2-generic-03h
```

blob 改了什么、如何验证，见 [`docs/boot2.md`](docs/boot2.md)。

## 重新生成 PAC

`RP2350.yaml` 更新后：

```bash
cargo xtask gen-pac            # 重新生成 rp2350-pac/src/generated
cargo xtask gen-pac --check    # 校验已提交的生成代码是否与寄存器表一致（CI 用）
```

## 文档

| 文档 | 内容 |
|------|------|
| [`docs/boot2.md`](docs/boot2.md) | boot2 做了什么、为什么可选、256 字节限制、如何验证 |
| [`docs/pwm.md`](docs/pwm.md) | PWM 硬件模型，输出/输入模式的频率、占空比、测速换算 |
| [`docs/usb_servo_protocol.md`](docs/usb_servo_protocol.md) | 双舵机控制器上位机协议 |
| [`docs/style-guide.md`](docs/style-guide.md) | 项目设计约定：模块骨架、所有权模型、错误处理 |
| [`rp2350/README.md`](rp2350/README.md) | HAL 的特性列表与完整示例 |
| [`rp2350-pac/README.md`](rp2350-pac/README.md) | PAC 提供的内容与生成方式 |
| [`rp2350-rt/README.md`](rp2350-rt/README.md) | 启动流程、特性与链接脚本 |
| [`rp2350-boot2/README.md`](rp2350-boot2/README.md) | boot2 变体与对应特性 |
| [`rp2350-macro/README.md`](rp2350-macro/README.md) | 各过程宏的用法 |
| [`rp2350-usb/README.md`](rp2350-usb/README.md) | USB 栈的模块划分与类用法 |

每份 README 都有同目录下的英文原版（`README.md`）。API 文档见
[docs.rs](https://docs.rs/rp2350)。

## 开发

```bash
cargo fmt --all -- --check
cargo build --workspace --target thumbv8m.main-none-eabihf --exclude xtask
cargo clippy --workspace --target thumbv8m.main-none-eabihf --exclude xtask -- -D warnings
cargo clippy -p xtask -- -D warnings
```

CI 还会额外运行 `cargo xtask gen-pac --check`，并针对 RP2350B 变体构建示例，
见 [`.github/workflows/ci.yml`](.github/workflows/ci.yml)。

## 许可证

本项目采用 MIT 或 Apache-2.0 双许可，二选一：

- [LICENSE-MIT](LICENSE-MIT)
- [LICENSE-APACHE](LICENSE-APACHE)
