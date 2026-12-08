//! 协作式任务调度器（`coop-task`）示例。
//!
//! 三个任务 + 一个 1 ms 时基：
//!
//! | 任务 | 优先级 | 行为 |
//! |---|---|---|
//! | `blink` | 1 | 每 500 ms 翻转 LED（`sleep` 让出） |
//! | `pulse` | 2 | 阻塞在信号量上，由 TIMER0 中断每 100 ms `give_from_isr` 唤醒 |
//! | `monitor` | 0 | 每 3 s 打印一次任务表（状态与有效优先级） |
//!
//! 调度器不碰定时器：`TIMER0_IRQ_0` 每 1 ms 调一次 `coop_task::tick()`，`start()`
//! 的回调只负责使能这个中断。
//!
//! Run with:
//! ```text
//! cargo run --bin coop_task --no-default-features \
//!     --features defmt,rp2350b,critical-section-impl,panic-handler,coop_task
//! ```

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(feature = "defmt")]
use defmt_rtt as _;
use rp2350::bind;
use rp2350::clocks::ClockBuilder;
use rp2350::gpio::Pins;
use rp2350::interrupt;
use rp2350::main;
use rp2350::pac::{Interrupt, Peripherals};
use rp2350::ticks::Ticks;
use rp2350::timer::Timer0;
use rp2350_examples::log::*;

use coop_task::sync::Semaphore;
use coop_task::{sleep, task};

/// 板载 LED。
const LED: u32 = 25;
/// 调度器时基：1 ms。
const TICK_US: u32 = 1_000;

/// 中断 → 任务的唤醒通道。
static SEM: Semaphore = Semaphore::new(0);
/// 已过去的 tick 数，用于把 1 ms 时基分频成 100 ms。
static TICKS: AtomicU32 = AtomicU32::new(0);

/// 1 ms 时基。任务表初始化完成后，`start()` 的回调才会使能这个中断。
#[bind(TIMER0_IRQ_0)]
fn timer0_irq_0() {
    let timer = unsafe { Timer0::steal() };
    timer.clear_alarm_interrupt(0);
    timer.set_alarm(0, timer.time_us_32() + TICK_US);

    // 推进调度器时间：唤醒到期的 sleep / 超时。
    coop_task::tick();

    // 每 100 ms 从"中断上下文"唤醒一次等待任务。
    if TICKS.fetch_add(1, Ordering::Relaxed) % 100 == 99 {
        SEM.give_from_isr();
    }
}

#[task(priority = 1, name = "blink", stack = 1024)]
fn blink() -> ! {
    let mut on = false;
    loop {
        on = !on;
        // SAFETY: 引脚已在 main 中配成 SIO 输出。
        unsafe { rp2350::gpio::set(LED, on) };
        info!("blink: LED {}", on);
        sleep(500);
    }
}

#[task(priority = 2, name = "pulse", stack = 1024)]
fn pulse() -> ! {
    loop {
        if SEM.take(Some(2000)) {
            info!("pulse: woken from ISR");
        } else {
            error!("pulse: semaphore timeout (tick source stalled?)");
        }
    }
}

#[task(priority = 0, name = "monitor", stack = 1536)]
fn monitor() -> ! {
    loop {
        sleep(3000);
        for (i, slot) in coop_task::task_infos().iter().enumerate() {
            if let Some(t) = slot {
                info!(
                    "task[{}] {} state={} prio={}",
                    i,
                    t.name,
                    state_name(t.state),
                    t.cur_prio
                );
            }
        }
    }
}

fn state_name(state: coop_task::task::TaskState) -> &'static str {
    match state {
        coop_task::task::TaskState::Ready => "ready",
        coop_task::task::TaskState::Running => "running",
        coop_task::task::TaskState::BlockedSleep => "sleep",
        coop_task::task::TaskState::BlockedSem => "blocked",
    }
}

#[main]
fn main() -> ! {
    info!("coop-task example");

    let dp = Peripherals::take().unwrap();
    let clocks = ClockBuilder::new().build(dp.CLOCKS, dp.XOSC, dp.PLL_SYS, dp.PLL_USB);

    let pins = Pins::init(dp.IO_BANK0, dp.PADS_BANK0);
    let mut led = pins.pin::<{ LED }>();
    led.into_output();
    led.set_low();

    // TIMER0 的 1 µs 时基来自 TICKS，必须先打开，否则 time_us_32() 不走、alarm 不响。
    let mut ticks = Ticks::init(dp.TICKS, &clocks);
    ticks.init_timer0();

    // 配置 1 ms 时基，但先不使能中断：任务表还没初始化。
    let timer0 = Timer0::init(dp.TIMER0);
    timer0.clear_alarm_interrupt(0);
    timer0.set_alarm(0, timer0.time_us_32() + TICK_US);
    timer0.enable_alarm_interrupt(0);
    unsafe { interrupt::set_priority(Interrupt::TIMER0_IRQ_0, 0x80) };

    info!("starting scheduler (sys {} Hz)", clocks.sys_freq());
    coop_task::start(|| unsafe { interrupt::enable(Interrupt::TIMER0_IRQ_0) })
}
