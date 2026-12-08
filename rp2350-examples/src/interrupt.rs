//! 使用 #[bind] 宏的中断绑定示例
//!
//! 展示如何使用 #[bind] 宏简化中断处理器的定义。

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "defmt")]
use defmt_rtt as _;
use rp2350_examples::log::info;

use rp2350::bind;
use rp2350::gpio::Pins;
use rp2350::interrupt::Spare;
use rp2350::kit::task::{Event, EventQueue};
use rp2350::main;
use rp2350::pac::Peripherals;

// Boot block// ============================================================================
// 事件定义
// ============================================================================

const EVT_LED_ON: u16 = 1;
const EVT_LED_OFF: u16 = 2;

// ============================================================================
// 全局状态
// ============================================================================

static EVENTS: EventQueue = EventQueue::new();
static LED_STATE: AtomicBool = AtomicBool::new(false);

// ============================================================================
// 使用 #[bind] 宏定义中断处理器
// ============================================================================

/// 高优先级任务 - LED 开启
#[bind(SPARE_IRQ_0)]
fn high_priority_task() {
    // 进入处理函数时 pending 位已被硬件清掉，这里不用再 unpend
    info!("High priority task running!");
    EVENTS.push(Event::new(EVT_LED_ON, 0));
}

/// 低优先级任务 - LED 关闭
#[bind(SPARE_IRQ_1)]
fn low_priority_task() {
    info!("Low priority task running!");
    EVENTS.push(Event::new(EVT_LED_OFF, 0));
}

// ============================================================================
// 主程序
// ============================================================================

#[main]
fn main() -> ! {
    info!("Bind macro example starting...");

    // Take device peripherals
    let dp = Peripherals::take().unwrap();

    // 初始化 GPIO
    let pins = Pins::init(dp.IO_BANK0, dp.PADS_BANK0);

    // 获取 LED 引脚 (GPIO 25) 并配置为输出
    let mut led = pins.pin::<25>();
    led.into_output();

    // 初始化 spare IRQs：`init` 会设优先级、清 pending 并启用
    // Irq0 优先级更高（数字小），可抢占 Irq1
    unsafe {
        Spare::Irq0.init(64);
        Spare::Irq1.init(128);
    }

    let mut counter: u32 = 0;

    info!("Starting main loop...");

    loop {
        // 处理事件
        while let Some(event) = EVENTS.pop() {
            match event.id {
                EVT_LED_ON => {
                    led.set_high();
                    LED_STATE.store(true, Ordering::Relaxed);
                    info!("LED ON");
                }
                EVT_LED_OFF => {
                    led.set_low();
                    LED_STATE.store(false, Ordering::Relaxed);
                    info!("LED OFF");
                }
                _ => {}
            }
        }

        // 模拟周期性触发
        counter = counter.wrapping_add(1);

        if counter.is_multiple_of(1_000_000) {
            // 触发高优先级任务
            Spare::Irq0.trigger();
        }

        if counter.is_multiple_of(2_000_000) {
            // 触发低优先级任务
            Spare::Irq1.trigger();
        }

        // 短暂延迟
        rp2350::rt::asm::nop();
    }
}
