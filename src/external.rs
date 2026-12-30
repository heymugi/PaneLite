//! Read-only HWiNFO SM2 universal sensor fallback and optional LHM fan reader.
use crate::stats::Value;
use std::{
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Memory::*,
    },
    core::w,
};

#[derive(Debug, Default, Copy, Clone, PartialEq)]
pub struct Cooling {
    pub shared_data_ready: bool,
    pub from_lhm: bool,
    pub cpu_fan: Value,
    pub pump: Value,
    pub board: Value,
    pub chipset: Value,
    pub dimm: Value,
    pub drive: Value,
    pub hotspot: Value,
    pub junction: Value,
    pub case_fan: Value,
    pub cpu: Value,
    pub cpu_w: Value,
    pub ia_w: Value,
    pub gpu_temp: Value,
    pub gpu_load: Value,
    pub gpu_power: Value,
    pub gpu_clock: Value,
    pub gpu_mem_clock: Value,
    pub gpu_vram_used: Value,
    pub gpu_vram_pct: Value,
    pub gpu_fan_pct: Value,
    pub gpu_fan_rpm: Value,
    pub gpu_mv: Value,
    pub vcore: Value,
}

impl Cooling {
    pub fn cpu_rpm(self) -> String {
        self.cpu_fan
            .map_or_else(|| "– RPM".into(), |rpm| format!("{rpm} RPM"))
    }
}

fn word(b: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(offset..offset + 4)?.try_into().ok()?) as usize)
}

fn cstr(slice: &[u8]) -> Option<&str> {
    let text = slice.split(|b| *b == 0).next()?;
    std::str::from_utf8(text).ok()
}

fn layout(data: &[u8], now: u64) -> Option<(usize, usize, usize)> {
    if !matches!(data.get(..4)?, b"SiWH" | b"HWiS") {
        return None;
    }
    for p in [12usize, 16] {
        let timestamp = u64::from_le_bytes(data.get(p..p + 8)?.try_into().ok()?);
        if timestamp.abs_diff(now) > 12 {
            continue;
        }
        let start = word(data, p + 20)?;
        let stride = word(data, p + 24)?;
        let count = word(data, p + 28)?;
        if start >= p + 32
            && (316..=4096).contains(&stride)
            && count <= 16384
            && start + stride * count <= 16 * 1024 * 1024
        {
            return Some((start, stride, count));
        }
    }
    None
}

fn match_slot<'a>(c: &'a mut Cooling, kind: usize, key: &str) -> Option<&'a mut Value> {
    let slot = match (kind, key) {
        (
            1,
            "cpu package" | "cpu (tctl/tdie)" | "cpu die (average)" | "cpu tdie"
            | "cpu temperature" | "core max",
        ) => &mut c.cpu,
        (
            1,
            "gpu temperature"
            | "gpu thermal diode"
            | "gpu core temperature"
            | "gpu vr soc"
            | "gpu edge temperature",
        ) => &mut c.gpu_temp,
        (1, "gpu hot spot temperature") => &mut c.hotspot,
        (1, "gpu memory junction temperature" | "gpu memory temperature") => &mut c.junction,
        (1, "motherboard" | "system" | "system temperature" | "mainboard") => &mut c.board,
        (1, "pch temperature" | "pch") => &mut c.chipset,
        (1, n) if n.starts_with("drive temperature") => &mut c.drive,
        (1, n) if n.starts_with("dimm") && n.contains("temp") => &mut c.dimm,
        (2, "gpu core voltage") => &mut c.gpu_mv,
        (2, "vcore" | "cpu core voltage") => &mut c.vcore,
        (
            3,
            "cpu" | "cpu1" | "cpu fan" | "cpu fan1" | "cpu fan 1" | "cpu fan #1" | "cpu_fan"
            | "cpu_fan1" | "cpufan" | "cpufan1" | "cpu 风扇" | "cpu风扇",
        ) => &mut c.cpu_fan,
        (3, "gpu fan" | "gpu fan1" | "gpu fan 1" | "gpu fan #1" | "gpu1") => &mut c.gpu_fan_rpm,
        (3, n) if n.contains("pump") => &mut c.pump,
        (3, n) if n.starts_with("system") || n.starts_with("chassis") => &mut c.case_fan,
        (5, "cpu package power" | "cpu ppt" | "cpu total power") => &mut c.cpu_w,
        (5, "ia cores power" | "cpu core power" | "cpu cores power") => &mut c.ia_w,
        (
            5,
            "gpu power"
            | "gpu total board power"
            | "gpu asic power"
            | "gpu chip power"
            | "gpu core power"
            | "gpu package power"
            | "gpu ppt",
        ) => &mut c.gpu_power,
        (6, "gpu clock" | "gpu core clock" | "gpu effective clock") => &mut c.gpu_clock,
        (6, "gpu memory clock") => &mut c.gpu_mem_clock,
        (7, "gpu core load" | "gpu d3d usage" | "gpu utilization" | "gpu usage") => &mut c.gpu_load,
        (7, "gpu memory usage" | "gpu d3d memory dedicated") => &mut c.gpu_vram_pct,
        (7, "gpu fan" | "gpu fan1" | "gpu fan 1" | "gpu fan #1") => &mut c.gpu_fan_pct,
        (8, "gpu memory allocated" | "gpu d3d memory dedicated" | "gpu memory used") => {
            &mut c.gpu_vram_used
        }
        _ => return None,
    };
    Some(slot)
}

fn convert(kind: usize, unit: &str, value: f64) -> Option<u32> {
    if !value.is_finite() {
        return None;
    }
    match kind {
        1 => (1.0..=125.0).contains(&value).then(|| value.round() as u32),
        2 => (0.1..=2.0)
            .contains(&value)
            .then(|| (value * 1000.).round() as u32),
        3 => (0.0..=20000.0)
            .contains(&value)
            .then(|| value.round() as u32),
        5 => (0.0..=1000.0)
            .contains(&value)
            .then(|| value.round() as u32),
        6 => (10.0..=50000.0)
            .contains(&value)
            .then(|| value.round() as u32),
        7 => (0.0..=100.0).contains(&value).then(|| value.round() as u32),
        8 => match unit {
            "gb" | "gib" => (0.0..=256.0)
                .contains(&value)
                .then(|| (value * 1024.).round() as u32),
            "mb" | "mib" | "" => (0.0..=262144.0)
                .contains(&value)
                .then(|| value.round() as u32),
            _ => None,
        },
        _ => None,
    }
}

fn parse(data: &[u8], now: u64) -> Option<Cooling> {
    let (start, stride, count) = layout(data, now)?;
    let mut c = Cooling {
        shared_data_ready: true,
        ..Cooling::default()
    };
    for row in data
        .get(start..start + stride * count)?
        .chunks_exact(stride)
    {
        let kind = word(row, 0)?;
        if !matches!(kind, 1..=3 | 5..=8) {
            continue;
        }
        let orig = cstr(&row[12..140]).map(|s| s.trim().to_ascii_lowercase());
        let user = cstr(&row[140..268]).map(|s| s.trim().to_ascii_lowercase());
        let unit = cstr(&row[268..284])
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let value = f64::from_le_bytes(row[284..292].try_into().ok()?);
        let Some(converted) = convert(kind, &unit, value) else {
            continue;
        };
        if let Some(slot) = orig.as_deref().and_then(|k| match_slot(&mut c, kind, k)) {
            *slot = Some(slot.unwrap_or(0).max(converted));
        } else if let Some(slot) = user.as_deref().and_then(|k| match_slot(&mut c, kind, k)) {
            *slot = Some(slot.unwrap_or(0).max(converted));
        }
    }
    Some(c)
}

fn snapshot_sm2() -> Option<Vec<u8>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    unsafe {
        let handle = OpenFileMappingW(FILE_MAP_READ, 0, w!("Global\\HWiNFO_SENS_SM2"));
        if handle.is_null() {
            return None;
        }
        let copy = |h: HANDLE, len: usize| -> Option<Vec<u8>> {
            let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, len);
            if view.Value.is_null() {
                return None;
            }
            let mut bytes = vec![0u8; len];
            std::ptr::copy_nonoverlapping(view.Value.cast(), bytes.as_mut_ptr(), len);
            UnmapViewOfFile(view);
            Some(bytes)
        };
        let result = copy(handle, 48).and_then(|h| {
            let (a, b, c) = layout(&h, now)?;
            let full = copy(handle, a + b * c)?;
            (full.get(..48) == Some(&h)).then_some(full)
        });
        CloseHandle(handle);
        result
    }
}

pub fn read(want_fan: bool) -> Cooling {
    let mut out = read_sm2();
    if want_fan && let Some(rpm) = crate::fan::reading(!out.shared_data_ready) {
        out.cpu_fan = Some(rpm);
        out.from_lhm = true;
    }
    out
}

fn read_sm2() -> Cooling {
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return Cooling::default();
    };
    snapshot_sm2()
        .and_then(|full| parse(&full, now.as_secs()))
        .unwrap_or_default()
}

/// 只读导出当前 HWiNFO SM2 共享内存中的传感器条目清单（不含路径、主机名或序列号）。
pub fn dump_sm2(out: &mut impl Write) -> std::io::Result<()> {
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        writeln!(out, "无法读取系统时间戳。")?;
        return Ok(());
    };
    let Some(full) = snapshot_sm2() else {
        writeln!(out, "未检测到有效的 Global\\HWiNFO_SENS_SM2 共享内存。")?;
        writeln!(
            out,
            "请先启动 HWiNFO64（仅传感器模式即可），在设置 → 常规中勾选「Shared Memory Support」。"
        )?;
        return Ok(());
    };
    let now_s = now.as_secs();
    let Some((start, stride, count)) = layout(&full, now_s) else {
        writeln!(out, "HWiNFO SM2 头部校验未通过或数据已过期。")?;
        return Ok(());
    };
    let parsed = parse(&full, now_s).unwrap_or_default();
    writeln!(
        out,
        "HWiNFO SM2 已连接 · 条目数 {count} · 每条步长 {stride} 字节"
    )?;
    writeln!(
        out,
        "已命中回退指标: CPU={:?}°C / {:?}W, GPU={:?}°C / {:?}% / {:?}W / {:?}MHz / VRAM {:?}MB ({:?}%) / 风扇 {:?}% ({:?} RPM), CPU_FAN={:?} RPM",
        parsed.cpu,
        parsed.cpu_w,
        parsed.gpu_temp,
        parsed.gpu_load,
        parsed.gpu_power,
        parsed.gpu_clock,
        parsed.gpu_vram_used,
        parsed.gpu_vram_pct,
        parsed.gpu_fan_pct,
        parsed.gpu_fan_rpm,
        parsed.cpu_fan
    )?;
    writeln!(out, "--- 传感器明细 (kind | orig_label | unit | value) ---")?;
    if let Some(body) = full.get(start..start + stride * count) {
        for row in body.chunks_exact(stride) {
            let Some(kind) = word(row, 0) else {
                continue;
            };
            if !matches!(kind, 1..=8) {
                continue;
            }
            let orig = cstr(&row[12..140]).unwrap_or("").trim();
            let unit = cstr(&row[268..284]).unwrap_or("").trim();
            let value = f64::from_le_bytes(row[284..292].try_into().unwrap_or([0; 8]));
            if orig.is_empty() || !value.is_finite() {
                continue;
            }
            writeln!(out, "[{kind}] {orig} | {unit} | {value:.2}")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sm2(entries: &[(u32, &str, &str, f64)]) -> Vec<u8> {
        let stride = 316usize;
        let mut b = vec![0u8; 48 + stride * entries.len()];
        b[..4].copy_from_slice(b"SiWH");
        b[12..20].copy_from_slice(&1000u64.to_le_bytes());
        b[32..36].copy_from_slice(&48u32.to_le_bytes());
        b[36..40].copy_from_slice(&(stride as u32).to_le_bytes());
        b[40..44].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        for (i, &(kind, label, unit, val)) in entries.iter().enumerate() {
            let off = 48 + i * stride;
            b[off..off + 4].copy_from_slice(&kind.to_le_bytes());
            let lb = label.as_bytes();
            b[off + 12..off + 12 + lb.len()].copy_from_slice(lb);
            let ub = unit.as_bytes();
            b[off + 268..off + 268 + ub.len()].copy_from_slice(ub);
            b[off + 284..off + 292].copy_from_slice(&val.to_le_bytes());
        }
        b
    }

    #[test]
    fn mapped_readings_are_bounded_and_expire() {
        let b = make_sm2(&[(3, "CPU Fan", "RPM", 1350.0)]);
        assert_eq!(parse(&b, 1000).unwrap().cpu_fan, Some(1350));
        let b2 = make_sm2(&[(3, "CPU_FAN1", "RPM", 1350.0)]);
        assert_eq!(parse(&b2, 1000).unwrap().cpu_rpm(), "1350 RPM");
        let b3 = make_sm2(&[(3, "AIO PUMP", "RPM", 1350.0)]);
        let pump = parse(&b3, 1000).unwrap();
        assert!(pump.shared_data_ready);
        assert_eq!(pump.pump, Some(1350));
        assert_eq!(pump.cpu_rpm(), "– RPM");
        assert!(parse(&b, 1013).is_none());
        assert!(parse(&b[..156], 1000).is_none());
    }

    #[test]
    fn universal_amd_cpu_and_gpu_fallback_fields_parse_cleanly() {
        let b = make_sm2(&[
            (1, "CPU (Tctl/Tdie)", "C", 68.4),
            (5, "CPU PPT", "W", 84.6),
            (1, "GPU Temperature", "C", 61.2),
            (7, "GPU Core Load", "%", 73.0),
            (5, "GPU Total Board Power", "W", 195.4),
            (6, "GPU Clock", "MHz", 2480.0),
            (6, "GPU Memory Clock", "MHz", 2250.0),
            (8, "GPU Memory Allocated", "GB", 6.5),
            (7, "GPU Memory Usage", "%", 54.0),
            (7, "GPU Fan1", "%", 42.0),
            (3, "GPU Fan1", "RPM", 1620.0),
        ]);
        let c = parse(&b, 1000).unwrap();
        assert_eq!(c.cpu, Some(68));
        assert_eq!(c.cpu_w, Some(85));
        assert_eq!(c.gpu_temp, Some(61));
        assert_eq!(c.gpu_load, Some(73));
        assert_eq!(c.gpu_power, Some(195));
        assert_eq!(c.gpu_clock, Some(2480));
        assert_eq!(c.gpu_mem_clock, Some(2250));
        assert_eq!(c.gpu_vram_used, Some(6656));
        assert_eq!(c.gpu_vram_pct, Some(54));
        assert_eq!(c.gpu_fan_pct, Some(42));
        assert_eq!(c.gpu_fan_rpm, Some(1620));
    }
}
