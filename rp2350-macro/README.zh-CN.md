# rp2350-macro

[English](README.md) | [简体中文](README.zh-CN.md)

[`rp2350`](https://crates.io/crates/rp2350) HAL 的过程宏。

## 宏

- `#[main]`：程序入口。在调用用户函数之前生成 PICOBIN `IMAGE_DEF` boot block、
  释放硬件 spinlock，并使能 DCP 与 GPIO 协处理器。若自行提供 boot block，
  可用 `#[main(no_image_def)]` 关闭自动生成。
- `#[exception]`：Cortex-M 异常处理函数（`HardFault`、`SysTick`、
  `DefaultHandler` 等）。`HardFault` 默认带 `ExceptionFrame` trampoline；
  `#[exception(trampoline = false)]` 可关闭。
- `#[bind(IRQ)]`：把 `fn()` 绑定到中断。函数本身成为向量表项
  （`export_name = "IRQ_NAME"`），因此不需要 trampoline，也可以直接加
  `#[ramfunc]`。
- `#[ramfunc]`：把函数放进 `.ramfunc`，运行时拷贝到 RAM 后从 RAM 执行。
  隐含 `#[inline(never)]`。
- `pio_asm!`：在编译期把 PIO 汇编编译成 `PioProgram`。

## 用法

宏由 HAL 重新导出，因此依赖 HAL 并从它导入：

```rust
use rp2350::main;

#[main]
fn main() -> ! {
    loop {}
}
```

绑定中断处理函数：

```rust
use rp2350::bind;

#[bind(TIMER0_IRQ_0)]
fn on_timer() {
    // 清除定时器中断源，然后处理
}
```

## 许可证

本项目采用 MIT 或 Apache-2.0 双许可，二选一。
