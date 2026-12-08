# rp2350-usb

[English](README.md) | [简体中文](README.zh-CN.md)

RP2350 单片机（Raspberry Pi Pico 2）的 USB 设备栈。包含片上 USB 外设的全速
USB 2.0 设备驱动、带标准控制传输的设备状态机，以及类实现层：CDC ACM、
CDC NCM、HID（键盘、鼠标、电源设备）、GS_USB、i2c-tiny-usb、UAC 1.0 与
UAC 2.0。

`no_std`，不使用分配器。依赖 `rp2350-pac`、`rp2350-rt` 与共享的 `usb-stack`
crate；`defmt` 特性（默认开启）提供日志。

## 模块划分

与 MCU 无关的协议栈位于共享的 [`usb-stack`](../../usb-stack) crate（0.4 版，
`ch32x035-usb` 与 `esp32p4-usb` 也在使用），并在此重新导出，因此
`rp2350_usb::bus::…`、`rp2350_usb::class::…` 等路径保持不变。本 crate 额外
提供 RP2350 外设驱动与 RP2350 专属的 `reset` 接口。

`usb-stack` 还包含主机侧协议栈，本 crate 没有导出：RP2350 的 USB 外设仅支持
设备模式。

| 模块 | 内容 |
|------|------|
| `bus` | `UsbBus`（硬件抽象）与 `UsbBusAllocator`，分配接口、端点与字符串索引 *(共享)* |
| `rp2350` | `Rp2350Bus`，`UsbBus` 的 RP2350 实现 *(本 crate)* |
| `dpram`、`ep_regs` | DPRAM 分配器与端点寄存器辅助 *(本 crate)* |
| `device` | `UsbDeviceBuilder` / `UsbDevice`：设备状态机、描述符响应、控制传输分发 *(共享)* |
| `control` | `ControlPipe`（EP0 状态机）与类用来应答请求的 `ControlIn` / `ControlOut` *(共享)* |
| `descriptor` | 描述符类型、类代码与语言 ID *(共享)* |
| `device::descriptor` | `DescriptorWriter`，设备与类用它输出描述符 *(共享)* |
| `endpoint` | `Endpoint`、`EndpointAddress`、`EndpointType`、方向标记 *(共享)* |
| `error` | `UsbError` / `UsbResult` *(共享)* |
| `class` | `UsbClass` trait、CDC ACM、CDC NCM、HID（含电源设备）、GS_USB、i2c-tiny-usb、UAC 1.0 与 UAC 2.0 *(共享)*，以及 RP2350 的 `reset` 接口 *(本 crate)* |

类在构造函数中从 `UsbBusAllocator` 分配所需的全部资源。构建设备会冻结分配器
并使能外设，因此必须先创建所有类。

## 快速开始

```rust
use rp2350_usb::{UsbBusAllocator, UsbDeviceBuilder};
use rp2350_usb::class::cdc_acm::CdcAcm;
use rp2350_usb::rp2350::Rp2350Bus;

// 1. 包装硬件驱动。
let alloc = UsbBusAllocator::new(unsafe { Rp2350Bus::steal() });

// 2. 创建类：分配端点、接口与字符串。
let mut serial = CdcAcm::new(&alloc);

// 3. 构建设备：冻结分配器并使能外设。
let mut usb_dev = UsbDeviceBuilder::new(&alloc, 0x2E8A, 0x000A)
    .manufacturer("Raspberry Pi")
    .product("Pico USB Serial")
    .serial_number("123456")
    .build();

// 4. 接上 D+ 上拉，向主机表明设备已连接。
usb_dev.bus().connect();

loop {
    // 驱动状态机，至少每 10 ms 调用一次。
    usb_dev.poll(&mut [&mut serial]);

    let mut buf = [0u8; 64];
    if let Ok(n) = serial.read(&mut buf) {
        let _ = serial.write(&buf[..n]);
    }
}
```

当某个类可能有数据可读或可写时，`poll` 返回 `true`，因此循环体也可以写成
`if usb_dev.poll(&mut [&mut serial]) { … }`。

## CDC ACM

`CdcAcm::new(&alloc)` 分配两个接口（控制与数据）、一个用于通知的中断 IN
端点以及两个批量端点。类会声明一个把两个接口组合起来的 IAD；
`.composite_with_iads()` 让设备真正输出它。独立 CDC 设备没有 IAD 也能枚举，
但当设备还暴露其他功能时应使用它。

```rust
use rp2350_usb::UsbError;
use rp2350_usb::class::cdc_acm::CdcAcm;

let mut serial = CdcAcm::new(&alloc);

// 读：没有数据时返回 WouldBlock，未配置时返回 InvalidState。
let mut buf = [0u8; 64];
match serial.read(&mut buf) {
    Ok(n) => { /* 收到 n 字节 */ }
    Err(UsbError::WouldBlock) => {}
    Err(e) => { /* … */ }
}

// 写：最多发送一个批量包，主机取走前返回 WouldBlock。
let _ = serial.write(b"hello\r\n");
```

`Set Line Coding` 会被解析并保存，主机控制线状态也可读取：

| 方法 | 含义 |
|------|------|
| `port_open()` | 主机已配置且 DTR 置位 |
| `dtr()`、`rts()` | 原始控制线状态 |
| `configured()` | 主机发送过 `Set Configuration` |
| `line_coding()` | 主机请求的 `LineCoding { baud_rate, stop_bits, parity, data_bits }` |

主机发送 `Set Line Coding` 只是配置一个抽象 UART；这些值不会作用到任何硬件，
需要应用自行解释。

## CDC NCM

`Ncm` 使用 CDC NCM 呈现一个以太网接口。主机与设备在 NCM Transfer Block
（NTB）中交换以太网帧；Linux（`cdc_ncm`）与 Windows 10/11（`usbncm.sys`）
无需安装驱动。类会分配一个通信接口、一个带 alternate setting 0/1 的数据接口，
以及中断/批量端点。

NTB 缓冲区由调用方提供，因此 RAM 开销在调用点可见。两块缓冲区都至少要有
`MIN_NTB_SIZE`（2048 字节）。构建设备时使用 `.composite_with_iads()` 让两个
接口组成一个功能，并使用 `.usb_rev(0x0210)` 使 BOS/MS OS 2.0 描述符在
Windows 上有效。

```rust
use rp2350_usb::class::ncm::{Ncm, NcmBuffers, NcmConfig};

static mut NCM_BUFFERS: NcmBuffers<2048, 2048> = NcmBuffers::new();

let alloc = UsbBusAllocator::new(unsafe { Rp2350Bus::steal() });

// SAFETY: 这两块缓冲区只由该类的实例使用，且贯穿整个运行期。
let buffers = unsafe { &mut *core::ptr::addr_of_mut!(NCM_BUFFERS) };
let mut ncm = Ncm::new(&alloc, buffers, NcmConfig::default());

let mut dev = UsbDeviceBuilder::new(&alloc, 0x2E8A, 0x000B)
    .product("USB Ethernet")
    .composite_with_iads()
    .usb_rev(0x0210)
    .build();

loop {
    dev.poll(&mut [&mut ncm]);

    let mut frame = [0u8; 1514];
    if let Ok(n) = ncm.read(&mut frame) {
        // ncm.write() 把一帧交给主机；上一个 NTB 未被取走时返回 WouldBlock。
        let _ = ncm.write(&frame[..n]);
    }
}
```

`NcmConfig` 包含 MAC 地址（默认 `02:00:00:00:00:01`）、最大段长度、通告的
能力位以及每个 NTB 的数据报数量。链路状态通过 `set_link_state()` 报告给主机；
`link_up()`、`stats()` 与 `data_alt_setting()` 暴露当前状态。

## HID

`hid` 分为两半：

- `HidClass` 是 USB 侧。它拥有接口、用于输入报告的中断 IN 端点，以及（当功能
  需要时）中断 OUT 端点；写出接口/HID/端点描述符，响应 `Get Descriptor
  (HID Report)` 的报告描述符请求，并处理 `Get/Set Report`、`Get/Set Idle` 与
  `Get/Set Protocol`。
- `HidDevice` 是 HID 侧：报告描述符、端点几何参数，以及功能与主机交换的报告。

类拥有功能对象，因此通过 `device_mut()` 访问其状态。

```rust
use rp2350_usb::class::hid::HidClass;
use rp2350_usb::class::hid::keyboard::{Keyboard, KeyboardReport};

let mut kbd = HidClass::new(&alloc, Keyboard::new());

loop {
    usb_dev.poll(&mut [&mut kbd]);

    let report = KeyboardReport { keys: [0x04, 0, 0, 0, 0, 0], ..Default::default() };
    let _ = kbd.send_input(&report.to_bytes());   // 主机较慢时返回 WouldBlock

    let leds = kbd.device().leds();               // 主机发来的 LED 报告
}
```

`send_input` 接收原始报告——当描述符使用 report ID 时，首字节就是 report ID。
功能在内部排队的报告（见 `power::PowerDevice`）由 `HidClass::flush` 推送，
`poll` 也会调用它。

现成的功能实现：

| 功能 | 报告 |
|------|------|
| `keyboard::Keyboard` | boot 键盘：8 字节输入、1 字节 LED 输出 |
| `mouse::Mouse` | boot 鼠标：4 字节输入 |
| `custom::CustomHid` | 调用方提供报告描述符，主机报告缓存在内部供读取 |
| `power::PowerDevice` | HID 电源设备，见下文 |

`custom::CustomHid` 对应「使用自己的描述符」的场景：

```rust
use rp2350_usb::class::hid::{HidClass, HidSpec, custom::CustomHid};

let spec = HidSpec::new(MY_REPORT_DESCRIPTOR, 8)   // 描述符、IN 端点大小
    .out_report_size(8)                            // 分配中断 OUT 端点
    .report_ids(true)                              // 描述符声明 report ID
    .poll_interval_ms(8);

let mut hid = HidClass::new(&alloc, CustomHid::new(spec));
hid.send_input(&[0x01, 0x00]);

let mut buf = [0u8; 8];
if let Some(len) = hid.device_mut().read_report(&mut buf) {
    // 主机写入的报告，首字节为 report ID
}
```

编写新功能就是实现 `HidDevice`：`spec()`，按需实现报告钩子（`get_report`、
`set_report`、`output_report`）与生命周期钩子（`configure`、`deconfigure`、
`reset`、`poll`）。功能未覆盖的钩子都是空操作，未应答的请求由设备层 stall。
`HidSpec` 携带报告描述符、端点大小以及无法从描述符推导的值：subclass、
protocol 以及报告是否带 ID 字节。注意 `Set Report` 把 report ID 放在
`wValue`，而中断 OUT 包把它放在首字节；类会把两者统一成 `(report_id, data)`。

## HID 电源设备

`power::PowerDevice` 实现 *USB Usage Tables for HID Power Devices*（Power
Device 页 `0x84`、Battery System 页 `0x85`）。它是 UPS 或电源，报告状态、测量
值、电池状态、配置与开关控制：

| Report ID | 类型 | 方向 | 负载 |
|-----------|------|------|------|
| 1 | Input | 设备 → 主机 | `PowerStatus` 当前状态 + 变化标志 |
| 2 | Input | 设备 → 主机 | `PowerMeasures` 电压、电流、频率、负载、温度 |
| 3 | Input | 设备 → 主机 | `BatteryState` 电池标志、电量、续航 |
| 4 | Feature | 双向 | `PowerConfig` 额定值与切换阈值 |
| 5 | Output | 主机 → 设备 | `PowerControls` 开 / 关 / 切换 / 声音告警 |

测量值由应用拥有并推送；只有内容变化时设备才重发输入报告，并重试端点暂时
无法接收的报告。

```rust
use rp2350_usb::class::hid::HidClass;
use rp2350_usb::class::hid::power::{
    BatteryState, BatteryStatus, PowerConfig, PowerControls, PowerDevice, PowerMeasures,
    PowerStatus,
};

let mut power = HidClass::new(&alloc, PowerDevice::ups());   // 或 ::power_supply()

power.device_mut().set_config(PowerConfig {
    voltage_cv: 23_000,
    current_ca: 650,
    frequency_hz: 50,
    low_voltage_transfer_cv: 19_000,
    high_voltage_transfer_cv: 25_000,
    delay_before_shutdown_s: 30,
    temperature_k: 320,
});

loop {
    usb_dev.poll(&mut [&mut power]);

    power.device_mut().set_status(
        PowerStatus::PRESENT | PowerStatus::GOOD | PowerStatus::USED,
        PowerStatus::NONE,
    );
    power.device_mut().set_measures(PowerMeasures {
        voltage_cv: 23_000,
        current_ca: 150,
        frequency_hz: 50,
        percent_load: 35,
        temperature_k: 300,
    });
    power.device_mut().set_battery(BatteryState {
        status: BatteryStatus::AC_PRESENT | BatteryStatus::BATTERY_PRESENT,
        ..Default::default()
    });

    if let Some(controls) = power.device_mut().take_controls() {
        // 主机写入了 output report 5
    }
    if let Some(config) = power.device_mut().take_config_write() {
        // 主机写入了 feature report 4；应用后通过 set_config 公布
    }
}
```

`set_status` 同时接收变化标志——`PowerStatus::diff` 会与上一次的值比较计算，
从而每个变化只报告一次，并在下一次报告时清除标志。数值遵循规范的单位表
（厘伏、厘安、赫兹、百分比、开尔文，续航用分钟），并会被钳制到描述符声明的
逻辑范围内。feature 读取返回 `set_config` 公布的值，即设备实际应用的值，
而不是主机请求的值。

## GS_USB

`GsUsbClass::new(&alloc)` 是使用 candleLight 协议的厂商自定义（class `0xFF`）
CAN 适配器，Linux 的 `gs_usb` 驱动可以直接绑定。

```rust
use rp2350_usb::class::gs_usb::{GsDeviceConfig, GsHostFrame, GsUsbClass};

let mut can = GsUsbClass::new(&alloc);
can.set_device_config(GsDeviceConfig { icount: 1, ..Default::default() });

loop {
    usb_dev.poll(&mut [&mut can]);

    match can.try_recv() {
        Ok(Some(frame)) => { /* 主机 → CAN：发送该帧 */ }
        Ok(None) => {}
        Err(_) => {}
    }

    let frame = GsHostFrame { can_id: 0x123, can_dlc: 8, ..Default::default() };
    let _ = can.try_send(&frame);          // CAN → 主机
}
```

主机的 CAN 配置通过控制请求到达，可通过 `can.mode()`、`can.mode_flags()`、
`can.bit_timing()` 读取；`set_bt_const` 通告固件支持的能力。Linux 驱动绑定
`0x1D50:0x606F`（candleLight）；固件开发阶段请使用其他 VID/PID，以免驱动在
设备尚未处理完所有请求时就探测它。

## i2c-tiny-usb

`i2c_tiny_usb::I2cTinyUsb` 把一个普通 I2C 主机桥接到 USB，使用 Till Harbaum
的 i2c-tiny-usb 适配器协议：Linux 的 `i2c-tiny-usb` 驱动绑定捐赠的
`0x0403:0xC631` 对，总线以普通的 `/dev/i2c-N` 适配器出现。所有传输都走控制
传输，因此接口不声明任何端点。

总线通过实现 `I2cBus` 提供，类会把主机的 `i2c_msg` 标志映射到它：单条消息
变成 `write` 或 `read`，先写后读变成 `write_read`（重复起始），这是 SMBus
模拟（以及 `i2cdetect`、`i2cget`、`i2cdump`）所需要的。`Set Delay` 会被转发
为位延时，驱动默认值是 10 µs（100 kHz）。

```rust
use rp2350_usb::class::i2c_tiny_usb::{I2cBus, I2cError, I2cTinyUsb};

impl I2cBus for HalI2c {
    fn write(&mut self, address: u8, data: &[u8]) -> Result<(), I2cError> {
        self.i2c.write(address, data).map_err(|_| I2cError::NoAcknowledge)
    }
    fn read(&mut self, address: u8, data: &mut [u8]) -> Result<(), I2cError> {
        self.i2c.read(address, data).map_err(|_| I2cError::NoAcknowledge)
    }
    fn write_read(&mut self, address: u8, data: &[u8], buffer: &mut [u8]) -> Result<(), I2cError> {
        self.i2c.write_read(address, data, buffer).map_err(|_| I2cError::NoAcknowledge)
    }
}

let mut adapter = I2cTinyUsb::new(&alloc, hal_i2c);

let mut dev = UsbDeviceBuilder::new(&alloc, 0x0403, 0xC631)
    .device_release(0x0100)
    .product("i2c-tiny-usb")
    .build();

loop {
    dev.poll(&mut [&mut adapter]);

    // 可选：类会统计主机操作的结果。
    if adapter.failures() > 0 {
        // 有设备未应答，主机侧看到的是 -EREMOTEIO
    }
}
```

硬件外设无法在事务中途暂停，因此没有 `I2C_IO_END` 的消息会被缓存（最多
16 字节），并与结束事务的消息一起重放。读必须是事务的最后一条消息；
不支持 10 位地址与 SMBus 块读，这些请求会被 stall 而不是错误转换——
`func::DEFAULT` 只通告真正支持的能力。类会应答任意接口索引的厂商请求，
因为协议把 I2C 地址放在 `wIndex`，所以它应当是该设备中唯一的厂商自定义功能。

## UAC 1.0

`AudioClassBuilder` 构建带输入和/或输出流的 UAC 1.0 功能：S16le 或 S24le
采样、离散或连续速率、单声道或多声道。音频使用等时端点。

```rust
use rp2350_usb::class::uac1::{AudioClassBuilder, Format, StreamConfig, TerminalType};

static RATES_48K: [u32; 1] = [48_000];

let mut audio = AudioClassBuilder::new()
    .output(
        StreamConfig::new_discrete(Format::S16le, 2, &RATES_48K, TerminalType::OutSpeaker).unwrap(),
    )
    .input(
        StreamConfig::new_discrete(Format::S16le, 1, &RATES_48K, TerminalType::InMicrophone).unwrap(),
    )
    .build(&alloc);

let mut dev = UsbDeviceBuilder::new(&alloc, 0x1209, 0x1561)
    .product("USB Audio")
    .build();

loop {
    dev.poll(&mut [&mut audio]);

    // 播放：来自主机的 PCM，每次调用一个打包帧（1 ms）。
    let mut buf = [0u8; 192];
    if let Ok(n) = audio.read(&mut buf) {
        // 把采样写入 DAC
    }

    // 采集：发往主机的 PCM；上一个包未取走时返回 WouldBlock。
    let pcm = [0u8; 192];
    let _ = audio.write(&pcm);
}
```

主机只在选择对应 alternate setting 时传输：`input_active()` /
`output_active()` 报告该状态，`input_alt_setting()` / `output_alt_setting()`
返回当前设置，`is_configured()` 报告设备是否已配置。当音频功能与其他功能
共存于同一设备时，使用 `.composite_with_iads()` 以组合这些接口。

## UAC 2.0

`Uac2ClassBuilder` 构建带播放（主机 → 设备）和/或采集（设备 → 主机）流的
UAC 2.0 功能。UAC 2.0 把采样率信息移入 Clock Source 实体：类用配置的离散
速率应答 `GET_RANGE`，并且只接受这些速率的 `SET_CUR`。它还暴露静音与音量
控制。

```rust
use rp2350_usb::class::uac2::{Format, StreamConfig, TerminalType, Uac2ClassBuilder};

static RATES_48K: [u32; 1] = [48_000];

let mut audio = Uac2ClassBuilder::new()
    .playback(
        StreamConfig::new_discrete(Format::S16le, 2, &RATES_48K, TerminalType::OutSpeaker).unwrap(),
    )
    .capture(
        StreamConfig::new_discrete(Format::S16le, 1, &RATES_48K, TerminalType::InMicrophone).unwrap(),
    )
    .build(&alloc);

let mut dev = UsbDeviceBuilder::new(&alloc, 0x1209, 0x1562)
    .product("USB Audio 2.0")
    .build();

loop {
    dev.poll(&mut [&mut audio]);

    // 播放：每次调用一个包，主机 → 设备。
    let mut packet = [0u8; 192];
    if let Ok(n) = audio.read(&mut packet) {
        // 把 packet[..n] 写入 DAC
    }

    // 采集：每次调用一个包，设备 → 主机。
    let mic = [0u8; 96];
    let _ = audio.write(&mic);

    if let Some(change) = audio.take_control_change() {
        // 主机修改了静音和/或音量
    }
}
```

`playback_active()` / `capture_active()` 报告主机是否选择了流式 alternate
setting；`playback_packet_size()` / `capture_packet_size()` 返回端点包大小；
`muted()` 与 `volume()`（1/256 dB）暴露当前控制值。`read` 与 `write` 每次
移动一个包：`write` 对超过端点包长的数据返回 `BufferOverflow` 而不是截断，
因为过短的等时包会让主机失步。

## 设备构建器

```rust
let mut usb_dev = UsbDeviceBuilder::new(&alloc, 0x1234, 0x5678)   // VID、PID
    .device_release(0x0100)          // bcdDevice
    .usb_rev(0x0200)                 // bcdUSB，默认 USB 2.0
    .device_class(0)                 // 0 = 类定义在接口层
    .max_packet_size_0(64)           // EP0 包大小：8、16、32 或 64
    .manufacturer("Company")
    .product("Product")
    .serial_number("SN001")
    .self_powered(false)
    .supports_remote_wakeup(false)
    .max_power_ma(100)               // 按 USB 规范存为 mA/2，上限 500 mA
    .composite_with_iads()           // 设备类 0xEF、子类 0x02、协议 0x01
    .build();
```

只有设置过的字符串才会被响应；`composite_with_iads()` 用于把跨多个接口的
类（CDC ACM/NCM、UAC）组合成一个功能（当设备还包含其他功能时），其他情况下
无害。

## 设备状态

```rust
match usb_dev.state() {
    DeviceState::Default   => { /* 已复位，无地址 */ }
    DeviceState::Addressed => { /* 已分配地址，未配置 */ }
    DeviceState::Configured => { /* 可以传输数据 */ }
    DeviceState::Suspend   => { /* 总线挂起 */ }
}
```

`is_configured()` 是 `Configured` 状态的简写，`remote_wakeup_enabled()` 报告
主机是否允许远程唤醒，`force_reset()` 在支持的总线上断开并重新枚举。挂起与
恢复由 `poll` 处理；类通过 `UsbClass` 钩子感知配置/取消配置与复位。

## 端点

```rust
use rp2350_usb::{In, Out};

let iface = alloc.interface();                    // 分配接口号
let str_idx = alloc.string();                     // 分配字符串索引
let ep_in = alloc.interrupt::<In>(16, 10);        // 16 字节中断 IN，10 ms 轮询
let ep_out = alloc.bulk::<Out>(64);               // 64 字节批量 OUT
```

`control`、`bulk`、`interrupt` 与 `isochronous` 都按方向（`In` / `Out`）
泛型化；`interrupt` 与 `isochronous` 还接收轮询间隔与等时同步/用途属性
（`EndpointType`、`IsoSynchronization`、`IsoUsage`）。限制：16 个端点
（`MAX_ENDPOINTS`）、全速下控制与批量/中断包最大 64 字节、4 KiB DPRAM
（`DPRAM_SIZE`），驱动按 64 字节对齐分配。DPRAM 用尽或端点不足时，分配返回
`EndpointMemoryOverflow` / `EndpointOverflow`。

## 错误

可能失败的操作返回 `UsbResult<T>`：

| 变体 | 含义 |
|------|------|
| `WouldBlock` | 暂无数据，或上一个包尚未被取走——稍后重试 |
| `InvalidState` | 在主机配置设备之前调用，或处于其他无效状态 |
| `InvalidEndpoint` | 端点地址未分配 |
| `EndpointOverflow` | 没有所请求类型的空闲端点 |
| `EndpointMemoryOverflow` | DPRAM 耗尽 |
| `BufferOverflow` | 缓冲区不足以容纳数据，或数据超过端点包长 |
| `ParseError` | SETUP 包或描述符解析失败 |
| `Unsupported` | 总线未实现该操作 |

## 特性

| 特性 | 作用 |
|------|------|
| `defmt`（默认） | `defmt::Format` 实现，以及经由 `rp2350` 的 `defmt` 调试日志 |

`rp2350-usb` 本身与芯片型号无关；应用在其 `rp2350` 依赖上选择
`rp2350a` / `rp2350b`。

## 示例

`rp2350-examples` 包中每个示例对应一个二进制。它们都配置了 `probe-rs`
runner，因此在 `rp2350-examples/` 下：

```console
$ cargo run --release --bin usb_hid_power
```

| 二进制 | 内容 |
|--------|------|
| `usb_cdc_acm` | CDC 串口，回显收到的字节，并每秒打印一行 |
| `usb_cdc_acm_interrupt` | 同上，但由 `USBCTRL_IRQ` 驱动，主循环停在 `wfi` |
| `usb_hid_keyboard` | HID boot 键盘，按键后输入 "Hello!" |
| `usb_hid_power` | HID 电源设备（UPS），模拟市电掉电并使用片内温度传感器 |
| `usb_gs_can` | GS_USB CAN 适配器，回显收到的帧；CAN 驱动部分留作桩 |
| `usb_i2c_tiny` | I2C0（GP4/GP5）上的 i2c-tiny-usb 适配器，可用 `i2cdetect` 等工具 |
| `usb_audio_speaker` | UAC 1.0 扬声器，接收 48 kHz 立体声 PCM |
| `usb_servo` | 基于 CDC ACM 的双舵机控制器，使用 ASCII 行协议 |
| `usb_servo_irq` | 同上，但由 `USBCTRL_IRQ` 驱动 |

舵机协议见 [`docs/usb_servo_protocol.md`](../docs/usb_servo_protocol.md)。

## VID / PID

- pid.codes：`0x1209:0x0001`（开源项目可免费使用）
- 量产请使用自己注册的 VID/PID

使用他人的 VID/PID 违反 USB 规范。

## 许可证

MIT OR Apache-2.0
