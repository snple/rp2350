# rp2350-boot2

[English](README.md) | [简体中文](README.zh-CN.md)

RP2350 第二阶段引导程序（"boot2"）——可选的 XIP 配置函数。

在 RP2350 上，boot ROM 已能完成足够好的 XIP 配置，所以 boot2 不是必需的。
ROM 没做的是让 XIP 变快。本 crate 提供一个位置无关、最多 256 字节的配置函数，
由映像在启动早期调用，把 ROM 的保守配置换成激进配置：更高的接口时钟、调好的
RX 采样延迟，以及在支持 quad 的 flash 上使用 quad 连续读代替单比特 `03h` 读。

该函数会改写控制取指的 QMI 时序寄存器，因此不能在从 XIP 取指时执行：
[`init`] 把它拷到栈上再从那里调用，Pico SDK 的 `crt0` 也是这么做的。

## 特性

必须且只能选择一个变体：

- `generic-03h`（默认）——适用于任何响应普通 `03h` 串行读的 flash。约慢三倍，
  但最安全，且不需要写状态寄存器。
- `w25q80` —— W25Q80 系列 quad-SPI flash，以及 Pico SDK 的
  `boot2_w25q080.S` 列为兼容的型号（W25Q16JV、W25Q32JV、AT25SF081、
  S25FL132K0）。

供 `rp2350-rt` 的变体配方使用的附加特性：

- `program-status-reg`（仅 `w25q80`）——在切换到 quad 读之前检查状态寄存器 2，
  并在需要时于状态寄存器 1 中写入 quad-enable 位。没有它，全新的 flash 可能
  在 quad 读时返回错误数据。
- `binary-info` —— 生成 `BINARY_INFO_ID_RP_BOOT2_NAME` 条目，让 `picotool`
  能报告所用变体。

默认特性只是为了单独构建本 crate（IDE、`cargo doc`）能通过。需要特定变体的
使用方（例如 `rp2350-rt`）会关闭默认特性并显式选择。

## 要求

`.boot2` 输出段与 `__boot2_start__` / `__boot2_end__` 符号来自 `rp2350-rt`
的链接脚本（`link.x`、`link_ram.x`）。该段必须不超过 256 字节；超出时链接器
会让构建失败。

## 用法

在 HAL 上启用特性即可——`rp2350-rt` 会在复位处理中、`.data` 初始化之前调用
`init`：

```toml
[dependencies]
rp2350 = { version = "0.2", features = ["boot2-w25q80"] }
```

也可以手动调用（例如从 `__pre_init` 钩子中），当 `.boot2` 没有链接任何内容时
它是空操作：

```rust
rp2350_boot2::init();
```

## API

- `init()`：把已链接的 blob 拷到栈上并执行
- `MAX_SIZE`：blob 最大尺寸（256 字节）
- `NAME`：已链接变体的名称，用于报告与 `BINARY_INFO`
- `SPI_CLKDIV` / `SPI_RX_DELAY`：已链接变体写入的时序值

## 目标

`no_std`，Cortex-M33（`thumbv8m.main-none-eabihf`）。

## 另见

仓库中的 [`docs/boot2.md`](../docs/boot2.md) 说明了 RP2350 为什么不需要
boot2，以及如何验证构建。

## 许可证

本项目采用 MIT 或 Apache-2.0 双许可，二选一。
