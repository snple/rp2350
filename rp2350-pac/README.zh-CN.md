# rp2350-pac

[English](README.md) | [简体中文](README.zh-CN.md)

RP2350 单片机（Raspberry Pi Pico 2）的外设访问层（PAC）。

RP2350 datasheet 中的每个外设都以带类型的寄存器块暴露，配有安全访问器和对应的
位域类型。代码由 `RP2350.yaml` 寄存器表生成，因此跟随芯片的寄存器定义，而不是
手写副本。YAML 是唯一事实来源：修改后运行 `cargo xtask gen-pac`。

## 提供的内容

- 所有 RP2350 外设的寄存器块（`IO_BANK0`、`PADS_BANK0`、`UART0`、`SPI0`、
  `I2C0`、`PWM`、`ADC`、`DMA`、`PIO0`/`PIO1`、`TIMER0`、`USBCTRL_REGS` 等）
- `Peripherals::take()` 提供外设的独占单例所有权，以及 `unsafe Peripherals::steal()`
- `Interrupt` 枚举与 `__INTERRUPTS` 向量表，供 `rp2350-rt` 使用
- 构建脚本根据中断表生成的 `device.x`，供 `rp2350-rt` 的链接脚本解析中断处理
  函数符号
- 面向 `rp2350-rt` NVIC 辅助函数的 `InterruptNumber` 实现

## 用法

```toml
[dependencies]
rp2350-pac = "0.1"
```

```rust
use rp2350_pac::Peripherals;

let dp = Peripherals::take().unwrap();
// 把 GPIO25 路由到 SIO 功能（RP2350 上 FUNCSEL 5 为 SIO）。
dp.IO_BANK0.gpio25_ctrl.write_funcsel(5);
```

大多数应用改用 [`rp2350`](https://crates.io/crates/rp2350) HAL，它把本 crate
重新导出为 `rp2350::pac`。

## 重新生成

生成代码位于 `src/generated`，禁止手改。修改 workspace 根目录的
`RP2350.yaml` 后：

```bash
cargo xtask gen-pac            # 重新生成 PAC
cargo xtask gen-pac --check    # 校验已提交的生成代码是否最新
```

## 目标

`no_std`，Cortex-M33（`thumbv8m.main-none-eabihf`）。本 crate 没有特性；芯片
型号由 HAL（`rp2350a` / `rp2350b`）选择。

## 许可证

本项目采用 MIT 或 Apache-2.0 双许可，二选一。
