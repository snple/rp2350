# rp2350

[English](README.md) | [简体中文](README.zh-CN.md)

RP2350 单片机的硬件抽象层。

`rp2350` 为 RP2350 板卡（Raspberry Pi Pico 2 系列）提供 `no_std` HAL，并重新
导出裸机应用所需的运行时与 PAC。

## 包含内容

- GPIO/SIO、UART、SPI、I2C、PWM、ADC、DMA、TIMER、SysTick、Watchdog、TRNG、
  SHA-256、DCP、PIO、插值器、Multicore、QSPI/XIP、OTP、POWMAN/AON timer 与
  时钟树的驱动
- `Pins` / `Pin<N>` GPIO API，引脚编号在编译期确定
- 将 `rp2350-pac` 重新导出为 `rp2350::pac`、将 `rp2350-rt` 重新导出为
  `rp2350::rt`（以及 `CorePeripherals`）
- 属性宏与函数式宏：`#[main]`、`#[exception]`、`#[bind]`、`#[ramfunc]`、
  `pio_asm!`
- `rp2350::kit`：面向中断驱动固件的 `StaticCell` 存储与中断安全事件队列
- 可选的 `defmt` 集成，以及裸机目标上的内置 panic handler

## 特性

| 特性 | 默认 | 作用 |
|------|------|------|
| `defmt` | 是 | `defmt` 日志支持 |
| `rp2350a` | 是 | RP2350A，GPIO 0-29 |
| `rp2350b` | 否 | RP2350B，GPIO 0-47（与 `rp2350a` 互斥） |
| `critical-section-impl` | 是 | 把本 crate 注册为 `critical-section` 提供者 |
| `panic-handler` | 是 | 为裸机二进制启用内置 `#[panic_handler]` |
| `run-from-ram` | 否 | 启动时把 `.text` 与 `.rodata` 拷到 RAM |
| `boot2` | 否 | 下方可选 boot2 的裸开关 |
| `boot2-w25q80` | 否 | 为 W25Q80 系列 quad flash 链接 boot2 |
| `boot2-generic-03h` | 否 | 为只支持 `03h` 串行读的 flash 链接 boot2 |

默认特性：`defmt`、`rp2350a`、`critical-section-impl`、`panic-handler`。

### Flash 启动与 boot2

RP2350 不需要第二阶段引导程序就能启动。boot ROM 自己就能完成可用的 XIP 配置，
并通过 `#[main]` 生成的 `IMAGE_DEF` boot block 进入用户映像。ROM 没做的是让 XIP
变快。

`boot2-w25q80` 会从 `rp2350-boot2` 链接一个可选的 256 字节 XIP 配置函数。
`rp2350-rt` 在 `.data` 初始化之前把它拷到栈上调用，因为它会改写控制取指的 QMI
时序寄存器。它提高接口时钟、设置 RX 采样延迟，并把 flash 从单比特 `03h` 读切换到
quad 连续读（`EBh` 加 mode bits）。`boot2-generic-03h` 除 quad 切换外其余相同，
用于不支持 quad 的 flash。

特性分两层：`boot2` 是裸开关（`rp2350-rt` 随后在 `Reset` 中调用 blob），每个
`boot2-<part>` 特性选择 flash 型号并隐含该开关。特性名带型号，后续可以继续添加
变体；只启用 `boot2` 而不选型号会编译报错，而不是静默链接一个空的 `.boot2`。

两者默认都关闭。每个应用只启用一个：

```toml
rp2350 = { version = "0.1", features = ["boot2-w25q80"] }
```

blob 做了什么、256 字节限制以及如何验证构建，见
[`docs/boot2.md`](../docs/boot2.md)。

## 快速开始

在嵌入式 crate 中加入 HAL。如果需要与 workspace 的 blink 示例相同的 `defmt`
日志配置，再加上 `defmt-rtt`：

```toml
[dependencies]
rp2350 = "0.1"
defmt = "1.2"
defmt-rtt = "1.3"
```

完整的 blink 示例：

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

    // 设备外设：时钟与 GPIO。
    let dp = Peripherals::take().unwrap();
    let clocks = ClockBuilder::new().build(dp.CLOCKS, dp.XOSC, dp.PLL_SYS, dp.PLL_USB);
    let pins = Pins::init(dp.IO_BANK0, dp.PADS_BANK0);

    // Pico 2 板载 LED 接在 GPIO 25。
    let mut led = pins.pin::<25>();
    led.into_output();

    // 核心外设（NVIC、SCB、SYST、MPU、FPU、SAU）。
    let cp = CorePeripherals::take().unwrap();
    let delay = rp2350::Delay::init(cp.SYST, &clocks);

    loop {
        led.toggle();
        info!("LED toggled");
        delay.delay_ms(500);
    }
}
```

`Delay::init` 接收 `&Clocks` 并使用配置好的 `clk_sys`，因此延时与
`ClockBuilder` 实际写入的时钟一致。如果时钟树不是由本 HAL 配置的，改用
`Delay::from_freq(syst, freq_hz)` 自行传入频率。

`#[main]` 会生成 `IMAGE_DEF` boot block、清空所有硬件 spinlock，并使能 DCP 与
GPIO 协处理器。若要提供自己的 image definition，使用 `#[main(no_image_def)]`
退出自动生成，并在 `.start_block` 中自行放置 `IMAGE_DEF` 静态量。

## 常用导入

`rp2350` 在 crate 根重新导出了最常用的类型，简单应用可以直接从 crate 导入：

```rust
use rp2350::{Clocks, Delay, Dma, Pins, Pwm, Timer0, Uart0, Watchdog};
```

更底层的访问：

```rust
use rp2350::pac;
use rp2350::rt;
```

`Delay` 与 `SysTick` 被刻意拆成两个类型：`SysTick` 是裸计数器与中断控制（不带
时钟频率），`Delay` 拥有频率，并实现 `DelayUs`。

## 说明

- 本 crate 面向裸机 RP2350（`thumbv8m.main-none-eabihf`）。
- 如果最终二进制定义了自己的 `#[panic_handler]`，请关闭 `panic-handler` 特性。
- 目标芯片为 RP2350B 时，关闭默认芯片特性并启用 `rp2350b`。注意
  `--no-default-features` 也会去掉其他默认特性，需要显式列出。

## 示例

workspace 的 `rp2350-examples` crate 中有 70 个可运行二进制，覆盖 GPIO、时钟、
DMA、PIO、PWM、定时器、ADC、USB、BLDC 控制、CAN、显示等。见
[`rp2350-examples/`](../rp2350-examples/) 与 workspace README。

## 许可证

本项目采用 MIT 或 Apache-2.0 双许可，二选一。
