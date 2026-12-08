# rp2350-rt

[English](README.md) | [简体中文](README.zh-CN.md)

RP2350 Cortex-M33 单片机的运行时支持。

`rp2350-rt` 是 `cargo`、链接器与应用之间的薄层：提供复位处理与向量表、核心
寄存器与指令封装，以及链接脚本。

## 提供的内容

- 底层汇编辅助（`WFI`、`WFE`、`SEV`、`NOP`、屏障、饱和运算等）
- 核心寄存器访问（`PRIMASK`、`BASEPRI`、`FAULTMASK`、`CONTROL`、`MSP`、
  `PSP`、`MSPLIM`、`PSPLIM`、`NSACR`）
- 核心外设（`NVIC`、`SCB`、`SysTick`、`MPU`、`FPU`、`SAU`）
- 中断辅助：全局开关、`is_enabled`，以及 BASEPRI 优先级屏蔽
- 运行时启动代码（`Reset`、向量表）与 `link.x` / `link_ram.x`
- `ExceptionFrame`，供 `#[exception]` 的 HardFault 处理函数使用

## 特性

| 特性 | 默认 | 作用 |
|------|------|------|
| `rt` | 是 | 启动代码、向量表与链接脚本 |
| `run-from-ram` | 否 | 启动时把 `.text` 与 `.rodata` 拷到 RAM |
| `boot2` | 否 | 在 `Reset` 中调用已链接的 `rp2350-boot2` blob；`boot2-<part>` 特性会隐含它 |

`boot2-w25q80` 与 `boot2-generic-03h` 选择 flash 型号。只启用 `boot2` 而不选
型号时，`rp2350-boot2` 会编译报错，而不是留下空 section。

## 启动流程

`Reset` 按以下顺序执行：

1. `run-from-ram`：把 `.text` 拷到 RAM
2. `run-from-ram`：把 `.rodata` 拷到 RAM，并同步流水线
3. 把 `.ramfunc` 拷到 RAM，使 `#[ramfunc]` 代码在后续步骤与 fault handler 中可用
4. `boot2`：把链接进来的 XIP 配置 blob 拷到栈上并执行
5. 调用 `__pre_init`
6. 从 flash 拷贝 `.data`
7. 清零 `.bss`
8. 设置 `MSPLIM` 并使能 FPU
9. 调用 `main`

## 链接脚本

本 crate 提供 `link.x` 与 `link_ram.x`；构建脚本按 `run-from-ram` 特性选择其中
一个，以 `link.x` 为名放进 `OUT_DIR`，并把该目录加入链接器搜索路径。

两个脚本都 `INCLUDE device.x`。`device.x` **不是**本 crate 提供，而是由
`rp2350-pac` 的构建脚本生成，因此任何使用这些脚本的二进制也必须依赖
`rp2350-pac`。`rp2350` HAL 已自动处理这一点。

两个脚本还定义了 `rp2350-boot2` 填充的 `.boot2` 输出段，以
`__boot2_start__` / `__boot2_end__` 为边界，并断言不超过 256 字节。

## 用法

```toml
[dependencies]
rp2350-rt = "0.1"
```

大多数应用使用 [`rp2350`](https://crates.io/crates/rp2350) HAL，它把本 crate
重新导出为 `rp2350::rt`。

## 目标

`no_std`，Cortex-M33（`thumbv8m.main-none-eabihf`）。

## 许可证

本项目采用 MIT 或 Apache-2.0 双许可，二选一。
