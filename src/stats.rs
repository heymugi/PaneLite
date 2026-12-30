use libloading::Library;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    System::{SystemInformation::*, Threading::*},
};

pub type Value = Option<u32>;
#[derive(Debug, Default, Copy, Clone, PartialEq)]
pub struct Stats {
    pub cpu: Value,
    pub ram: Value,
    pub gpu: Value,
    pub temp: Value,
    pub power: Value,
    pub vram: Value,
    pub core: Value,
    pub cpu_temp: Value,
    pub cpu_w: Value,
    pub ia_w: Value,
    pub p_temp: Value,
    pub e_temp: Value,
    pub tjmax: Value,
    pub throttle: Value,
    pub vid: Value,
    pub cpu_mhz: Value,
    pub p_mhz: Value,
    pub e_mhz: Value,
    pub p_load: Value,
    pub e_load: Value,
    pub ram_used: Value,
    pub ram_total: Value,
    pub ram_speed: Value,
    pub commit: Value,
    pub vram_used: Value,
    pub vram_total: Value,
    pub mem_clock: Value,
    pub mem_busy: Value,
    pub mem_temp: Value,
    pub fan: Value,
    pub rpm: Value,
    pub rpm2: Value,
    pub power_limit: Value,
    pub encode: Value,
    pub decode: Value,
    pub rx: Value,
    pub tx: Value,
    pub disk_read: Value,
    pub disk_write: Value,
    pub cooling: crate::external::Cooling,
}
#[derive(Debug, Default, Copy, Clone, PartialEq)]
pub struct Time {
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub day: u16,
    pub month: u16,
    pub weekday: u16,
}
impl Time {
    pub fn now() -> Self {
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut t) };
        Self {
            hour: t.wHour,
            minute: t.wMinute,
            second: t.wSecond,
            day: t.wDay,
            month: t.wMonth,
            weekday: t.wDayOfWeek,
        }
    }
    pub fn clock(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
    pub fn current_year() -> u16 {
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut t) };
        t.wYear
    }
    #[allow(dead_code)]
    pub fn date(self) -> String {
        format!(
            "{:02} 月 {:02} 日    星期{}",
            self.month,
            self.day,
            ["日", "一", "二", "三", "四", "五", "六"][self.weekday as usize]
        )
    }
}
pub fn ticks(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) + t.dwLowDateTime as u64
}
#[derive(Default)]
pub struct System {
    last: Option<(u64, u64)>,
    counters: Option<crate::counters::Counters>,
}
impl System {
    pub fn read(&mut self) -> Stats {
        let mut result = self
            .counters
            .get_or_insert_with(crate::counters::Counters::new)
            .read();
        let [cpu_temp, cpu_w, ia_w, p_temp, e_temp, tjmax, throttle, vid] = crate::thermal::read();
        result = Stats {
            cpu_temp,
            cpu_w,
            ia_w,
            p_temp,
            e_temp,
            tjmax,
            throttle,
            vid,
            ..result
        };
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = size_of_val(&m) as _;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                result.ram = Some(m.dwMemoryLoad);
                result.ram_used = Some(((m.ullTotalPhys - m.ullAvailPhys) >> 20) as u32);
                result.ram_total = Some((m.ullTotalPhys >> 20) as u32);
                result.commit =
                    Some((m.ullTotalPageFile.saturating_sub(m.ullAvailPageFile) >> 20) as u32);
            }
            let mut i = std::mem::zeroed();
            let mut k = i;
            let mut u = i;
            if GetSystemTimes(&mut i, &mut k, &mut u) == 0 {
                return result;
            }
            let all = ticks(k) + ticks(u);
            let cpu = self
                .last
                .replace((ticks(i), all))
                .and_then(|(idle, total)| {
                    let dt = all.checked_sub(total)?;
                    (dt != 0).then(|| {
                        (100. - 100. * ticks(i).saturating_sub(idle) as f64 / dt as f64)
                            .clamp(0., 100.)
                            .round() as u32
                    })
                });
            result.cpu = cpu;
            result
        }
    }
}

type Device = *mut std::ffi::c_void;
type Basic = unsafe extern "C" fn() -> i32;
type Read = unsafe extern "C" fn(Device, *mut u32) -> i32;
type Query = unsafe extern "C" fn(Device, u32, *mut u32) -> i32;
type Util = unsafe extern "C" fn(Device, *mut u32, *mut u32) -> i32;
type Field = unsafe extern "C" fn(Device, i32, *mut FieldValue) -> i32;
#[repr(C)]
#[derive(Default)]
struct FieldValue {
    id: u32,
    scope: u32,
    time: i64,
    latency: i64,
    kind: u32,
    rc: i32,
    data: u64,
}
impl Stats {
    pub fn set_gpu(&mut self, v: Stats) {
        *self = Self {
            gpu: v.gpu,
            temp: v.temp,
            power: v.power,
            vram: v.vram,
            core: v.core,
            vram_used: v.vram_used,
            vram_total: v.vram_total,
            mem_clock: v.mem_clock,
            mem_busy: v.mem_busy,
            mem_temp: v.mem_temp,
            fan: v.fan,
            rpm: v.rpm,
            rpm2: v.rpm2,
            power_limit: v.power_limit,
            encode: v.encode,
            decode: v.decode,
            ..*self
        };
    }
    /// 直连源（Intel 温度服务 / NVIDIA NVML）优先；仅在对应指标缺失时使用 HWiNFO SM2 补齐。
    pub fn apply_hwinfo_fallback(&mut self) {
        let c = self.cooling;
        if !c.shared_data_ready {
            return;
        }
        self.cpu_temp = self.cpu_temp.or(c.cpu);
        self.cpu_w = self.cpu_w.or(c.cpu_w);
        self.ia_w = self.ia_w.or(c.ia_w);
        self.temp = self.temp.or(c.gpu_temp);
        self.gpu = self.gpu.or(c.gpu_load);
        self.power = self.power.or(c.gpu_power);
        self.core = self.core.or(c.gpu_clock);
        self.mem_clock = self.mem_clock.or(c.gpu_mem_clock);
        self.vram_used = self.vram_used.or(c.gpu_vram_used);
        self.vram = self.vram.or(c.gpu_vram_pct);
        self.fan = self.fan.or(c.gpu_fan_pct);
        self.rpm = self.rpm.or(c.gpu_fan_rpm);
    }
}
static GPU_MODEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
pub fn gpu_model() -> &'static str {
    GPU_MODEL.get().map(String::as_str).unwrap_or("GPU")
}
fn short_cpu(name: &str) -> String {
    let mut words = name.trim_matches(char::from(0)).split_whitespace();
    while let Some(word) = words.next() {
        if word.starts_with('i') && word.contains('-') {
            return word.to_owned();
        }
        if matches!(word, "Ryzen" | "Ultra") {
            let mut parts = words
                .take_while(|part| {
                    part.as_bytes().first().is_some_and(u8::is_ascii_digit)
                        && part.bytes().all(|b| b.is_ascii_alphanumeric())
                })
                .take(2);
            if let Some(first) = parts.next() {
                let id = parts.next().unwrap_or(first);
                return format!("{word} {id}");
            }
            break;
        }
    }
    "Processor".into()
}
#[test]
fn cpu_names_are_not_assumed_to_be_intel_core_i() {
    assert_eq!(short_cpu("Intel(R) Core(TM) i5-14600KF"), "i5-14600KF");
    assert_eq!(
        short_cpu("AMD Ryzen 7 9800X3D 8-Core Processor"),
        "Ryzen 9800X3D"
    );
    assert_eq!(short_cpu("Intel(R) Core(TM) Ultra 9 285K"), "Ultra 285K");
    assert_eq!(short_cpu(""), "Processor");
}
pub fn cpu_model() -> &'static str {
    static MODEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    MODEL.get_or_init(|| {
        let mut data = Vec::new();
        for leaf in 0x80000002..=0x80000004 {
            let reg = std::arch::x86_64::__cpuid(leaf);
            for part in [reg.eax, reg.ebx, reg.ecx, reg.edx] {
                data.extend(part.to_le_bytes());
            }
        }
        short_cpu(&String::from_utf8_lossy(&data))
    })
}
pub struct Nvidia {
    _lib: Library,
    card: Device,
    shutdown: Basic,
    temp: Query,
    clock: Query,
    usage: Read,
    watts: Read,
    mem: unsafe extern "C" fn(Device, *mut u64) -> i32,
    fan: Option<Read>,
    rpm: Option<Read>,
    limit: Option<Read>,
    encoder: Option<Util>,
    decoder: Option<Util>,
    field: Option<Field>,
}
impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
        }
    }
}
impl Nvidia {
    pub fn open() -> anyhow::Result<Self> {
        unsafe {
            let lib = crate::system_library("nvml.dll")?;
            let init = *lib.get::<Basic>(b"nvmlInit_v2")?;
            let get = *lib.get::<unsafe extern "C" fn(u32, *mut Device) -> i32>(
                b"nvmlDeviceGetHandleByIndex_v2",
            )?;
            let mut n = Self {
                shutdown: *lib.get(b"nvmlShutdown")?,
                temp: *lib.get(b"nvmlDeviceGetTemperature")?,
                clock: *lib.get(b"nvmlDeviceGetClockInfo")?,
                usage: *lib.get(b"nvmlDeviceGetUtilizationRates")?,
                watts: *lib.get(b"nvmlDeviceGetPowerUsage")?,
                mem: *lib.get(b"nvmlDeviceGetMemoryInfo")?,
                fan: lib.get(b"nvmlDeviceGetFanSpeed").ok().map(|f| *f),
                rpm: lib.get(b"nvmlDeviceGetFanSpeedRPM").ok().map(|f| *f),
                limit: lib
                    .get(b"nvmlDeviceGetPowerManagementLimit")
                    .ok()
                    .map(|f| *f),
                encoder: lib.get(b"nvmlDeviceGetEncoderUtilization").ok().map(|f| *f),
                decoder: lib.get(b"nvmlDeviceGetDecoderUtilization").ok().map(|f| *f),
                field: lib.get(b"nvmlDeviceGetFieldValues").ok().map(|f| *f),
                card: null_mut(),
                _lib: lib,
            };
            let rc = init();
            anyhow::ensure!(rc == 0, "NVML 初始化失败 {rc}");
            let rc = get(0, &mut n.card);
            anyhow::ensure!(rc == 0 && !n.card.is_null(), "NVML 显卡不可用 {rc}");
            type Name = unsafe extern "C" fn(Device, *mut u8, u32) -> i32;
            if let Ok(name) = n._lib.get::<Name>(b"nvmlDeviceGetName") {
                let mut raw = [0u8; 128];
                if name(n.card, raw.as_mut_ptr(), 128) == 0 {
                    let text = String::from_utf8_lossy(&raw);
                    let model = text
                        .trim_matches(char::from(0))
                        .trim_start_matches("NVIDIA ")
                        .trim_start_matches("GeForce ");
                    if !model.is_empty() {
                        let _ = GPU_MODEL.set(model.chars().take(17).collect());
                    }
                }
            }
            Ok(n)
        }
    }
    pub fn read(&self) -> Stats {
        let mut t = 0;
        let mut p = 0;
        let mut u = [0; 2];
        let mut mem = [0u64; 3];
        let mut c = 0;
        let mut mc = 0;
        unsafe {
            let memory =
                (self.mem)(self.card, mem.as_mut_ptr()) == 0 && mem[0] > 0 && mem[2] <= mem[0];
            let utilization = (self.usage)(self.card, u.as_mut_ptr()) == 0;
            let read = |f: Option<Read>| {
                let mut v = 0;
                (f?(self.card, &mut v) == 0).then_some(v)
            };
            let video = |f: Option<Util>| {
                let mut v = 0;
                let mut period = 0;
                (f?(self.card, &mut v, &mut period) == 0 && v <= 100).then_some(v)
            };
            let rpm = |fan| {
                let mut info = [0x100000c, fan, 0];
                (self.rpm?(self.card, info.as_mut_ptr()) == 0 && info[2] < 20000).then_some(info[2])
            };
            let mut field = FieldValue {
                id: 82,
                ..FieldValue::default()
            };
            let mem_temp = self.field.and_then(|get| {
                if get(self.card, 1, &mut field) != 0 || field.rc != 0 {
                    return None;
                }
                let value = match field.kind {
                    0 => f64::from_bits(field.data).round() as u32,
                    1..=5 => field.data as u32,
                    6 => field.data as u16 as u32,
                    _ => return None,
                };
                (1..=125).contains(&value).then_some(value)
            });
            Stats {
                temp: ((self.temp)(self.card, 0, &mut t) == 0 && t < 125).then_some(t),
                gpu: (utilization && u[0] <= 100).then_some(u[0]),
                mem_busy: (utilization && u[1] <= 100).then_some(u[1]),
                vram_used: memory.then_some((mem[2] >> 20) as u32),
                vram_total: memory.then_some((mem[0] >> 20) as u32),
                mem_clock: ((self.clock)(self.card, 2, &mut mc) == 0 && mc < 50000).then_some(mc),
                mem_temp,
                fan: read(self.fan).filter(|f| *f <= 100),
                rpm: rpm(0),
                rpm2: rpm(1),
                power_limit: read(self.limit)
                    .filter(|v| *v < 2_000_000)
                    .map(|v| v / 1000),
                encode: video(self.encoder),
                decode: video(self.decoder),
                power: ((self.watts)(self.card, &mut p) == 0 && p < 1_000_000)
                    .then_some((p + 500) / 1000),
                vram: memory.then(|| (mem[2] as f64 * 100. / mem[0] as f64).round() as u32),
                core: ((self.clock)(self.card, 0, &mut c) == 0 && c < 10000).then_some(c),
                ..Stats::default()
            }
        }
    }
}
