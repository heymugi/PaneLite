//! 零常驻开销的本机硬件静态信息一次性采集（纯 Win32 API / SMBIOS / 注册表只读，无 WMI 与外部进程）。
use std::{
    collections::BTreeSet,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    Storage::FileSystem::*,
    System::{Registry::*, SystemInformation::*},
};

#[derive(Debug, Clone)]
pub struct HardwareInfo {
    pub cpu_name: String,
    pub cpu_sub: String,
    pub gpu_name: String,
    pub board_name: String,
    pub board_sub: String,
    pub ram_summary: String,
    pub ram_sticks: Vec<String>,
    pub display_name: String,
    pub display_sub: String,
    pub disks: Vec<String>,
    pub storage_summary: String,
}

static INFO: OnceLock<HardwareInfo> = OnceLock::new();

pub fn hardware() -> &'static HardwareInfo {
    INFO.get_or_init(collect)
}

fn collect() -> HardwareInfo {
    let (cpu_name, cpu_sub) = read_cpu();
    let (board_name, board_sub, ram_summary, ram_sticks) = read_smbios();
    let (gpu_name, display_name, display_sub) = read_display_and_gpu();
    let (disks, storage_summary) = read_disks();
    HardwareInfo {
        cpu_name,
        cpu_sub,
        gpu_name,
        board_name,
        board_sub,
        ram_summary,
        ram_sticks,
        display_name,
        display_sub,
        disks,
        storage_summary,
    }
}

fn clean_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn read_cpu() -> (String, String) {
    let mut raw = Vec::with_capacity(48);
    for leaf in 0x80000002..=0x80000004 {
        let reg = std::arch::x86_64::__cpuid(leaf);
        for part in [reg.eax, reg.ebx, reg.ecx, reg.edx] {
            raw.extend(part.to_le_bytes());
        }
    }
    let cleaned = clean_spaces(
        String::from_utf8_lossy(&raw)
            .trim_matches(char::from(0))
            .replace("(R)", "")
            .replace("(TM)", "")
            .as_str(),
    );
    let name = cleaned
        .split_once(" Gen ")
        .map_or(cleaned.as_str(), |(_, tail)| tail)
        .trim()
        .to_owned();
    let name = if name.is_empty() {
        "x64 处理器".into()
    } else {
        name
    };

    // 通过 GetSystemCpuSetInformation 读取物理核、逻辑线程与 P/E 拓扑
    let mut n = 0;
    let mut logical = Vec::new();
    unsafe {
        GetSystemCpuSetInformation(null_mut(), 0, &mut n, null_mut(), 0);
        if n > 0 && n <= 1024 * 1024 {
            let mut buf = vec![0u64; (n as usize).div_ceil(8)];
            if GetSystemCpuSetInformation(buf.as_mut_ptr().cast(), n, &mut n, null_mut(), 0) != 0 {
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
                        logical.push((v.Group, v.CoreIndex, v.EfficiencyClass));
                    }
                    off += item.Size as usize;
                }
            }
        }
    }
    let mut unique_cores: BTreeSet<(u16, u8, u8)> = BTreeSet::new();
    for item in &logical {
        unique_cores.insert(*item);
    }
    let sub = if unique_cores.is_empty() {
        "x86_64 架构".into()
    } else {
        let max_eff = unique_cores.iter().map(|c| c.2).max().unwrap_or(0);
        let min_eff = unique_cores.iter().map(|c| c.2).min().unwrap_or(0);
        if max_eff > min_eff {
            let p = unique_cores.iter().filter(|c| c.2 == max_eff).count();
            let e = unique_cores.len().saturating_sub(p);
            format!(
                "{} 核 {} 线程  ·  {}P + {}E 异构",
                unique_cores.len(),
                logical.len(),
                p,
                e
            )
        } else {
            format!("{} 核 {} 线程", unique_cores.len(), logical.len())
        }
    };
    (name, sub)
}

fn smbios_str(strings: &[u8], index: u8) -> &str {
    if index == 0 {
        return "";
    }
    strings
        .split(|&b| b == 0)
        .nth((index - 1) as usize)
        .and_then(|s| std::str::from_utf8(s).ok())
        .map(str::trim)
        .unwrap_or("")
}

fn ddr_kind(code: u8) -> &'static str {
    match code {
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1E => "LPDDR4",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        _ => "RAM",
    }
}

fn valid_vendor(s: &str) -> bool {
    let low = s.to_ascii_lowercase();
    !s.is_empty()
        && !low.contains("unknown")
        && !low.contains("to be filled")
        && !low.contains("default string")
        && !low.contains("0000")
}

fn read_smbios() -> (String, String, String, Vec<String>) {
    let buf = unsafe {
        let size = GetSystemFirmwareTable(RSMB, 0, null_mut(), 0);
        if !(12..=8_000_000).contains(&size) {
            return ("未知主板".into(), String::new(), "—".into(), vec![]);
        }
        let mut buf = vec![0u8; size as usize];
        if GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr(), size) != size {
            return ("未知主板".into(), String::new(), "—".into(), vec![]);
        }
        buf
    };

    let mut bios_ver = String::new();
    let mut board_vendor = String::new();
    let mut board_model = String::new();
    let mut sticks: Vec<(u32, &'static str, u32, String)> = Vec::new();

    let mut p = match buf.get(8..) {
        Some(slice) => slice,
        None => return ("未知主板".into(), String::new(), "—".into(), vec![]),
    };
    while p.len() > 4 {
        let kind = p[0];
        let len = p[1] as usize;
        if len < 4 || len > p.len() {
            break;
        }
        let rest = &p[len..];
        let Some(end) = rest.windows(2).position(|w| w == [0, 0]) else {
            break;
        };
        let strings = &rest[..end];
        match kind {
            0 if len >= 8 => {
                let v = smbios_str(strings, p[5]);
                if valid_vendor(v) {
                    bios_ver = v.to_owned();
                }
            }
            2 if len >= 8 => {
                let m = smbios_str(strings, p[4]);
                let prod = smbios_str(strings, p[5]);
                if valid_vendor(m) {
                    board_vendor = m.to_owned();
                }
                if valid_vendor(prod) {
                    board_model = prod.to_owned();
                }
            }
            17 if len >= 21 => {
                let raw_size = u16::from_le_bytes([p[12], p[13]]);
                let mb: u32 = if raw_size == 0 || raw_size == 0xFFFF {
                    0
                } else if raw_size == 0x7FFF && len >= 32 {
                    u32::from_le_bytes([p[28], p[29], p[30], p[31]]) & 0x7FFF_FFFF
                } else if raw_size & 0x8000 != 0 {
                    (raw_size & 0x7FFF) as u32 / 1024
                } else {
                    raw_size as u32
                };
                if mb >= 256 {
                    let kind_str = ddr_kind(p[18]);
                    let cfg_speed = if len >= 34 {
                        u16::from_le_bytes([p[32], p[33]]) as u32
                    } else {
                        0
                    };
                    let max_speed = if len >= 23 {
                        u16::from_le_bytes([p[21], p[22]]) as u32
                    } else {
                        0
                    };
                    let mt = if (400..=20000).contains(&cfg_speed) {
                        cfg_speed
                    } else if (400..=20000).contains(&max_speed) {
                        max_speed
                    } else {
                        0
                    };
                    let mfg = if len >= 24 {
                        smbios_str(strings, p[23])
                    } else {
                        ""
                    };
                    let brand = if valid_vendor(mfg) {
                        mfg.to_owned()
                    } else {
                        String::new()
                    };
                    sticks.push((mb, kind_str, mt, brand));
                }
            }
            _ => {}
        }
        p = &rest[end + 2..];
    }

    let board_name = if board_model.is_empty() {
        "未知主板".into()
    } else {
        board_model
    };
    let board_sub = match (board_vendor.is_empty(), bios_ver.is_empty()) {
        (false, false) => format!("{board_vendor}  ·  BIOS {bios_ver}"),
        (false, true) => board_vendor,
        (true, false) => format!("BIOS {bios_ver}"),
        (true, true) => String::new(),
    };

    let total_mb: u32 = sticks.iter().map(|s| s.0).sum();
    let total_gb = if total_mb > 0 {
        total_mb.div_ceil(1024)
    } else {
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = size_of_val(&m) as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
            ((m.ullTotalPhys >> 30) as u32).max(1)
        } else {
            0
        }
    };
    let main_mt = sticks.iter().map(|s| s.2).find(|&mt| mt > 0);
    let main_ddr = sticks.first().map(|s| s.1).unwrap_or("RAM");
    let ram_summary = match (sticks.len(), main_mt) {
        (n, Some(mt)) if n > 0 => format!("{total_gb} GB {main_ddr} · {mt} MT/s"),
        (n, None) if n > 0 => format!("{total_gb} GB {main_ddr} · {n} 条"),
        _ if total_gb > 0 => format!("{total_gb} GB"),
        _ => "—".into(),
    };
    let ram_sticks = sticks
        .into_iter()
        .take(4)
        .enumerate()
        .map(|(i, (mb, ddr, mt, brand))| {
            let gb = mb.div_ceil(1024);
            let spec = if mt > 0 {
                format!("{ddr}-{mt}")
            } else {
                ddr.into()
            };
            if brand.is_empty() {
                format!("插槽{} · {}GB {spec}", i + 1, gb)
            } else {
                format!("插槽{} · {brand} {}GB {spec}", i + 1, gb)
            }
        })
        .collect();
    (board_name, board_sub, ram_summary, ram_sticks)
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn from_wide_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_owned()
}

fn reg_read_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let sk = wide_z(subkey);
    let val = wide_z(value);
    let mut buf = [0u16; 512];
    let mut len = size_of_val(&buf) as u32;
    let rc = unsafe {
        RegGetValueW(
            root,
            sk.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    (rc == 0 && len >= 2).then(|| from_wide_z(&buf[..(len as usize / 2)]))
}

fn reg_read_edid_monitor_name(device_id: &str) -> Option<String> {
    // DeviceID 形如 MONITOR\XMI3425\{4d36e96e-e325-11ce-bfc1-08002be10318}\0001
    let code = device_id.split('\\').nth(1)?;
    let parent_path = format!("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{code}");
    let parent_w = wide_z(&parent_path);
    let mut hkey: HKEY = null_mut();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            parent_w.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        )
    } != 0
    {
        return None;
    }
    let mut out = None;
    for idx in 0..8u32 {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        if unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        } != 0
        {
            break;
        }
        let inst = from_wide_z(&name_buf[..name_len as usize]);
        let edid_path = format!("{parent_path}\\{inst}\\Device Parameters");
        let ep_w = wide_z(&edid_path);
        let edid_val = wide_z("EDID");
        let mut edid = [0u8; 256];
        let mut edid_len = edid.len() as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                ep_w.as_ptr(),
                edid_val.as_ptr(),
                RRF_RT_REG_BINARY,
                null_mut(),
                edid.as_mut_ptr().cast(),
                &mut edid_len,
            )
        };
        if rc == 0
            && edid_len >= 128
            && let Some(parsed) = parse_edid_name(&edid[..128])
        {
            out = Some(parsed);
            break;
        }
    }
    unsafe {
        RegCloseKey(hkey);
    }
    out
}

fn parse_edid_name(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 || edid[..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return None;
    }
    for block in 0..4 {
        let off = 54 + block * 18;
        if edid[off] == 0 && edid[off + 1] == 0 && edid[off + 2] == 0 && edid[off + 3] == 0xFC {
            let raw = &edid[off + 5..off + 18];
            let s: String = raw
                .iter()
                .take_while(|&&b| b != 0x0A && b != 0x00)
                .filter(|&&b| (0x20..=0x7E).contains(&b))
                .map(|&b| b as char)
                .collect();
            let s = s.trim();
            if !s.is_empty() {
                return Some(s.to_owned());
            }
        }
    }
    None
}

fn read_display_and_gpu() -> (String, String, String) {
    let mut gpu = String::new();
    let mut mon_name = String::new();
    let mut mode_sub = String::new();

    unsafe {
        for idx in 0..16u32 {
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(null(), idx, &mut dd, 0) == 0 {
                break;
            }
            let primary = dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0;
            let attached = dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0;
            if !attached {
                continue;
            }
            let card = from_wide_z(&dd.DeviceString);
            if (gpu.is_empty() || primary) && !card.is_empty() {
                gpu = card;
            }
            if primary || mode_sub.is_empty() {
                let mut dm: DEVMODEW = std::mem::zeroed();
                dm.dmSize = size_of::<DEVMODEW>() as u16;
                if EnumDisplaySettingsW(dd.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) != 0
                    && dm.dmPelsWidth > 0
                    && dm.dmPelsHeight > 0
                {
                    mode_sub = if dm.dmDisplayFrequency > 0 {
                        format!(
                            "{} × {}  ·  {} Hz",
                            dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency
                        )
                    } else {
                        format!("{} × {}", dm.dmPelsWidth, dm.dmPelsHeight)
                    };
                }
                let mut mon: DISPLAY_DEVICEW = std::mem::zeroed();
                mon.cb = size_of::<DISPLAY_DEVICEW>() as u32;
                if EnumDisplayDevicesW(dd.DeviceName.as_ptr(), 0, &mut mon, 0) != 0 {
                    let dev_id = from_wide_z(&mon.DeviceID);
                    if let Some(edid_name) = reg_read_edid_monitor_name(&dev_id) {
                        mon_name = edid_name;
                    } else {
                        let fallback = from_wide_z(&mon.DeviceString);
                        if !fallback.is_empty() {
                            mon_name = fallback;
                        }
                    }
                }
                if primary {
                    break;
                }
            }
        }
    }

    if gpu.is_empty() {
        gpu = crate::stats::gpu_model().to_owned();
    }
    if mon_name.is_empty() {
        mon_name = "主显示器".into();
    }
    if mode_sub.is_empty() {
        mode_sub = "分辨率未知".into();
    }
    (gpu, mon_name, mode_sub)
}

fn read_disks() -> (Vec<String>, String) {
    let mut disks = Vec::new();
    let enum_key = "SYSTEM\\CurrentControlSet\\Services\\disk\\Enum";
    for idx in 0..8u32 {
        let Some(dev_path) = reg_read_string(HKEY_LOCAL_MACHINE, enum_key, &idx.to_string()) else {
            break;
        };
        let full = format!("SYSTEM\\CurrentControlSet\\Enum\\{dev_path}");
        if let Some(name) = reg_read_string(HKEY_LOCAL_MACHINE, &full, "FriendlyName") {
            let trimmed = clean_spaces(&name);
            if !trimmed.is_empty() && !disks.contains(&trimmed) {
                disks.push(trimmed);
            }
        }
    }

    let mut total_bytes: u64 = 0;
    let mut free_bytes: u64 = 0;
    let mut vol_count = 0u32;
    let mut buf = [0u16; 256];
    let n = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
    if n > 0 && n <= buf.len() {
        for part in buf[..n].split(|&c| c == 0) {
            if part.is_empty() {
                continue;
            }
            let mut z = part.to_vec();
            z.push(0);
            if unsafe { GetDriveTypeW(z.as_ptr()) } != 3 {
                // DRIVE_FIXED = 3
                continue;
            }
            let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
            if unsafe { GetDiskFreeSpaceExW(z.as_ptr(), &mut avail, &mut total, &mut free) } != 0
                && total > 0
            {
                total_bytes = total_bytes.saturating_add(total);
                free_bytes = free_bytes.saturating_add(free);
                vol_count += 1;
            }
        }
    }
    let storage_summary = if total_bytes > 0 {
        let used_gb = total_bytes.saturating_sub(free_bytes) as f64 / 1_073_741_824.0;
        let total_gb = total_bytes as f64 / 1_073_741_824.0;
        if total_gb >= 1024.0 {
            format!(
                "已用 {:.2} / {:.2} TB（{vol_count} 分区）",
                used_gb / 1024.0,
                total_gb / 1024.0
            )
        } else {
            format!("已用 {used_gb:.0} / {total_gb:.0} GB（{vol_count} 分区）")
        }
    } else {
        String::new()
    };
    (disks, storage_summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edid_monitor_name_extracts_ascii_title() {
        let mut edid = [0u8; 128];
        edid[..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
        edid[54 + 3] = 0xFC;
        let name = b"Xiaomi Mi\n   ";
        edid[54 + 5..54 + 5 + name.len()].copy_from_slice(name);
        assert_eq!(parse_edid_name(&edid).as_deref(), Some("Xiaomi Mi"));
    }

    #[test]
    fn hardware_info_collects_without_panicking() {
        let info = hardware();
        assert!(!info.cpu_name.is_empty());
        assert!(!info.display_name.is_empty());
    }
}
