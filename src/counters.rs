use crate::stats::{Stats, Value};
use std::{
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    NetworkManagement::IpHelper::*,
    System::{Performance::*, SystemInformation::*},
};

// MHz is Windows' nominal MHz × % Processor Performance. Do not cap turbo at 100%.
const NOCAP100: u32 = 0x8000;
struct Logical {
    e: bool,
    id: usize,
    rate: isize,
}
type NetSample = (Instant, Vec<(u32, u64, u64)>);
pub struct Counters {
    query: isize,
    base: isize,
    perf: isize,
    read: isize,
    write: isize,
    cores: Vec<Logical>,
    speed: Value,
    net: Option<NetSample>,
    previous: [Option<(i64, i64)>; 2],
}
impl Drop for Counters {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}
fn add(q: isize, path: &str) -> isize {
    let s: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut h = 0;
    if q != 0 && unsafe { PdhAddEnglishCounterW(q, s.as_ptr(), 0, &mut h) } == 0 {
        h
    } else {
        0
    }
}
fn get(h: isize) -> Option<f64> {
    if h == 0 {
        return None;
    }
    unsafe {
        let mut value: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
        if PdhGetFormattedCounterValue(h, PDH_FMT_DOUBLE | NOCAP100, null_mut(), &mut value) != 0
            || value.CStatus > 1
        {
            return None;
        }
        let v = value.Anonymous.doubleValue;
        (v.is_finite() && v >= 0.).then_some(v)
    }
}
pub fn topology() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let threads = logical();
        let unique: std::collections::BTreeSet<_> = threads.iter().map(|v| (v.0, v.3)).collect();
        if unique.is_empty() {
            return "温度未启用".into();
        }
        format!("{} 核  {} 线程", unique.len(), threads.len())
    })
}
fn logical() -> Vec<(u16, u8, u8, u8)> {
    let mut n = 0;
    let mut out = Vec::new();
    unsafe {
        GetSystemCpuSetInformation(null_mut(), 0, &mut n, null_mut(), 0);
        if n == 0 || n > 1024 * 1024 {
            return out;
        }
        let mut buf = vec![0u64; (n as usize).div_ceil(8)];
        if GetSystemCpuSetInformation(buf.as_mut_ptr().cast(), n, &mut n, null_mut(), 0) == 0 {
            return out;
        }
        let mut off = 0;
        while off + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= n as usize {
            let item = buf
                .as_ptr()
                .byte_add(off)
                .cast::<SYSTEM_CPU_SET_INFORMATION>()
                .read_unaligned();
            if item.Size == 0 {
                break;
            }
            if item.Type == 0 {
                let v = item.Anonymous.CpuSet;
                out.push((
                    v.Group,
                    v.LogicalProcessorIndex,
                    v.EfficiencyClass,
                    v.CoreIndex,
                ));
            }
            off += item.Size as usize;
        }
    }
    out
}
fn ram_speed() -> Value {
    let buf = unsafe {
        let size = GetSystemFirmwareTable(RSMB, 0, null_mut(), 0);
        if !(12..=8_000_000).contains(&size) {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr(), size) != size {
            return None;
        }
        buf
    };
    let mut p = buf.get(8..)?;
    while p.len() > 4 {
        let len = p[1] as usize;
        if len < 4 || len > p.len() {
            break;
        }
        if p[0] == 17 && len >= 34 && (p[12] != 0 || p[13] != 0) {
            let mt = u16::from_le_bytes([p[32], p[33]]) as u32;
            if (400..=20000).contains(&mt) {
                return Some(mt);
            }
        }
        let strings = &p[len..];
        let end = strings.windows(2).position(|v| v == [0, 0])?;
        p = &strings[end + 2..];
    }
    None
}
impl Counters {
    pub fn new() -> Self {
        let mut q = 0;
        unsafe {
            PdhOpenQueryW(null(), 0, &mut q);
        }
        let list = logical();
        let fastest = list.iter().map(|t| t.2).max().unwrap_or(0);
        let cores = list
            .into_iter()
            .map(|(g, i, k, _)| {
                let name = format!(r"\Processor Information({g},{i})\");
                Logical {
                    e: k < fastest,
                    id: g as usize * 64 + i as usize,
                    rate: add(q, &format!("{name}% Processor Performance")),
                }
            })
            .collect();
        Self {
            query: q,
            base: add(q, r"\Processor Information(_Total)\Processor Frequency"),
            perf: add(q, r"\Processor Information(_Total)\% Processor Performance"),
            read: add(q, r"\PhysicalDisk(_Total)\Disk Read Bytes/sec"),
            write: add(q, r"\PhysicalDisk(_Total)\Disk Write Bytes/sec"),
            cores,
            previous: [None; 2],
            speed: ram_speed(),
            net: None,
        }
    }
}
impl Counters {
    fn network(&mut self, s: &mut Stats) {
        let mut table = null_mut();
        if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
            self.net = None;
            return;
        }
        let mut list = Vec::new();
        unsafe {
            let rows =
                std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            for r in rows {
                if r.OperStatus == 1
                    && matches!(r.Type, 6 | 71)
                    && r.InterfaceAndOperStatusFlags._bitfield & 1 != 0
                {
                    list.push((r.InterfaceIndex, r.InOctets, r.OutOctets));
                }
            }
            FreeMibTable(table.cast());
        }
        let now = Instant::now();
        let mut down = 0;
        let mut up = 0;
        let mut matched = false;
        if let Some((prev, old)) = &self.net {
            for &(id, rx, tx) in &list {
                if let Some(&(_, old_rx, old_tx)) = old.iter().find(|v| v.0 == id)
                    && rx >= old_rx
                    && tx >= old_tx
                {
                    down += rx - old_rx;
                    up += tx - old_tx;
                    matched = true;
                }
            }
            let dt = now.duration_since(*prev).as_secs_f64();
            if matched && (0.05..12.).contains(&dt) {
                s.rx = Some((down as f64 / dt / 1024.).round() as u32);
                s.tx = Some((up as f64 / dt / 1024.).round() as u32);
            }
        }
        self.net = Some((now, list));
    }
    pub fn read(&mut self) -> Stats {
        let mut s = Stats {
            ram_speed: self.speed,
            ..Stats::default()
        };
        self.network(&mut s);
        if self.query == 0 || unsafe { PdhCollectQueryData(self.query) } != 0 {
            return s;
        }
        let base = get(self.base);
        let freq = |p: f64| {
            let hz = p * base? / 100.;
            (10.0..10000.).contains(&hz).then(|| hz.round() as u32)
        };
        s.cpu_mhz = get(self.perf).and_then(freq);
        // Aggregate idle/kernel/user ticks before dividing. A per-thread formatted PDH
        // counter can reject an idle thread and bias the average towards busy ones.
        if !self.cores.is_empty() {
            use windows_sys::{
                Wdk::System::SystemInformation::{
                    NtQuerySystemInformation, SystemProcessorPerformanceInformation,
                },
                Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION as CpuTime,
            };
            let mut rows: [CpuTime; 64] = unsafe { std::mem::zeroed() };
            let mut size = 0;
            let ok = unsafe {
                NtQuerySystemInformation(
                    SystemProcessorPerformanceInformation,
                    rows.as_mut_ptr().cast(),
                    size_of_val(&rows) as u32,
                    &mut size,
                )
            } >= 0;
            let n = (size as usize / size_of::<CpuTime>()).min(rows.len());
            let mut group = |e: bool| {
                let mut peak = 0.0_f64;
                let (mut idle, mut total) = (0, 0);
                for c in self.cores.iter().filter(|c| c.e == e) {
                    if let Some(hz) = get(c.rate) {
                        peak = peak.max(hz);
                    }
                    if ok && let Some(t) = rows[..n].get(c.id) {
                        idle += t.IdleTime;
                        total += t.KernelTime + t.UserTime;
                    }
                }
                let load = self.previous[usize::from(e)]
                    .replace((idle, total))
                    .and_then(|(pi, pt)| {
                        (pt > 0 && total > pt && idle >= pi).then(|| {
                            (100. - 100. * (idle - pi) as f64 / (total - pt) as f64)
                                .clamp(0., 100.)
                                .round() as u32
                        })
                    });
                (load, freq(peak))
            };
            (s.p_load, s.p_mhz) = group(false);
            (s.e_load, s.e_mhz) = group(true);
        }
        s.disk_read = get(self.read).map(|v| (v / 1024.).round() as u32);
        s.disk_write = get(self.write).map(|v| (v / 1024.).round() as u32);
        s
    }
}
