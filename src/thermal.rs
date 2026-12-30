use crate::thermal_link::*;
use anyhow::{Context, Result, ensure};
use std::{
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::{
    Win32::{
        Foundation::GetLastError,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_HIDE},
    },
    core::w,
};
static LINK: OnceLock<Result<Link, u32>> = OnceLock::new();
static REQUEST: AtomicBool = AtomicBool::new(false);
fn link() -> Result<&'static Link> {
    LINK.get_or_init(|| Link::open(std::process::id(), true))
        .as_ref()
        .map_err(|code| anyhow::anyhow!("无法建立温度通道 {code}"))
}
fn path() -> Result<PathBuf> {
    let dir = std::env::current_exe()?
        .parent()
        .context("传感器路径错误")?
        .to_path_buf();
    let modern = dir.join(SENSOR_EXE);
    if modern.is_file() {
        return Ok(modern);
    }
    Ok(dir.join(LEGACY_SENSOR_EXE))
}
fn prerequisites() -> Result<()> {
    ensure!(intel_cpu(), "当前 CPU 温度助手仅支持 Intel，其他读数仍可用");
    let dll = pawnio().map_err(|code| anyhow::anyhow!("无法定位系统程序目录 {code}"))?;
    ensure!(dll.is_file(), "未找到已安装的 PawnIO，CPU 温度不可用");
    Ok(())
}
pub fn start() -> Result<()> {
    let m = link()?;
    ensure!(!m.fresh(2), "温度助手正在运行");
    let exe = path()?;
    ensure!(
        exe.is_file(),
        "请将 PaneLite-Sensors.exe 和主程序放在同一目录"
    );
    prerequisites()?;
    ensure!(!REQUEST.swap(true, Ordering::AcqRel), "正在等待系统授权");
    m.put(0, tick());
    m.put(3, 0);
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let args: Vec<u16> = std::process::id()
        .to_string()
        .encode_utf16()
        .chain([0])
        .collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("runas"),
            file.as_ptr(),
            args.as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        ) as isize
    };
    let error = unsafe { GetLastError() };
    REQUEST.store(false, Ordering::Release);
    ensure!(result > 32, "无法启动温度助手，系统代码 {error}");
    Ok(())
}
pub fn problem() -> Option<&'static str> {
    let rc = SERVICE_ERROR.load(Ordering::Relaxed);
    if rc >= 100 {
        return Some("温度服务不可用，请打开常驻设置查看详情");
    }
    let code = if rc != 0 { rc } else { link().ok()?.get(3) };
    Some(match code {
        1 => "本版温度助手仅适用于 Intel",
        2 => "无法加载系统 PawnIO 组件",
        3 => "无法打开 PawnIO，请检查权限",
        4 => "驱动未接受签名传感器模块",
        5 => "处理器温度基准无效",
        6 => "未获取到 CPU 封装温度",
        7 => "温度助手无法连接主程序",
        _ => return None,
    })
}
fn snapshot(m: &Link) -> [Option<u32>; LEN] {
    let blank = [None; LEN];
    m.put(0, tick());
    for _ in 0..3 {
        let before = m.get(1);
        if before & 1 != 0 || !m.fresh(2) {
            continue;
        }
        let values = std::array::from_fn(|i| {
            let v = m.get(i + 4);
            (v != EMPTY && v <= [125, 600, 600, 125, 125, 125, 1, 1750][i]).then_some(v)
        });
        if before == m.get(1) {
            return values;
        }
    }
    blank
}
pub fn wait_ready() -> Result<()> {
    start()?;
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let data = read();
        if data[0].is_some() && data[1].is_some() {
            return Ok(());
        }
        if let Some(e) = problem() {
            anyhow::bail!("{e}")
        }
    }
    ensure!(read()[0].is_some(), "未收到 CPU 温度，请检查助手");
    Ok(())
}

use std::ptr::null;
use std::sync::atomic::AtomicU32;
use windows_sys::Win32::{
    Foundation::*,
    System::{Services::*, Threading::*},
    UI::Shell::*,
};
static ENABLED: AtomicBool = AtomicBool::new(false);
static CURRENT: AtomicBool = AtomicBool::new(false);
pub fn fan_service() -> bool {
    ENABLED.load(Ordering::Acquire) && CURRENT.load(Ordering::Acquire)
}
pub fn legacy() -> bool {
    ENABLED.load(Ordering::Acquire) && !CURRENT.load(Ordering::Acquire)
}
static SERVICE_ERROR: AtomicU32 = AtomicU32::new(0);
static TRIED: AtomicU32 = AtomicU32::new(0);
pub fn service_error() -> u32 {
    SERVICE_ERROR.load(Ordering::Relaxed)
}
pub fn enable_service(on: bool) {
    ENABLED.store(on, Ordering::Release);
    if on {
        crate::fan::stop_single();
    }
    TRIED.store(0, Ordering::Relaxed);
    SERVICE_ERROR.store(0, Ordering::Relaxed);
}
pub fn installed() -> Result<bool, u32> {
    service(false)
}
fn service(start: bool) -> Result<bool, u32> {
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return Err(GetLastError());
        }
        let access =
            SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS | if start { SERVICE_START } else { 0 };
        let svc = OpenServiceW(manager, w!("VKLightCpu13"), access);
        let code = GetLastError();
        CloseServiceHandle(manager);
        if svc.is_null() {
            return if code == ERROR_SERVICE_DOES_NOT_EXIST {
                Ok(false)
            } else {
                Err(code)
            };
        }
        match service_version(svc, None) {
            Ok(current) => CURRENT.store(current, Ordering::Release),
            Err(rc) => {
                CloseServiceHandle(svc);
                return Err(rc);
            }
        }
        let mut state: SERVICE_STATUS = std::mem::zeroed();
        let mut result = Ok(true);
        if QueryServiceStatus(svc, &mut state) == 0 {
            result = Err(GetLastError());
        } else if start
            && state.dwCurrentState == SERVICE_STOPPED
            && StartServiceW(svc, 0, null()) == 0
        {
            let rc = GetLastError();
            if rc != ERROR_SERVICE_ALREADY_RUNNING {
                result = Err(rc);
            }
        }
        CloseServiceHandle(svc);
        result
    }
}
fn service_sample() -> [Option<u32>; LEN] {
    // Never retain the mapping across a service restart. A fresh open also avoids
    // keeping the previous data alive after a user has closed the app.
    if let Ok(m) = Link::service(None) {
        let row = snapshot(&m);
        SERVICE_ERROR.store(m.get(3), Ordering::Relaxed);
        return row;
    }
    let last = TRIED.load(Ordering::Relaxed);
    if last == 0 || tick().wrapping_sub(last) > 10_000 {
        TRIED.store(tick(), Ordering::Relaxed);
        match service(true) {
            Ok(true) => {
                if let Ok(m) = Link::service(None) {
                    return snapshot(&m);
                }
            }
            Ok(false) => enable_service(false),
            Err(rc) => SERVICE_ERROR.store(100 + rc, Ordering::Relaxed),
        }
    }
    [None; LEN]
}
pub fn read() -> [Option<u32>; LEN] {
    if ENABLED.load(Ordering::Acquire) {
        return service_sample();
    }
    link().map_or([None; LEN], snapshot)
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    Install,
    Upgrade,
    Remove,
}
pub fn configure(action: Setup) -> Result<()> {
    // Do not race a service stop with a demand-start from a sampling tick.
    enable_service(false);
    let result = run_setup(action);
    if result.is_err()
        && let Ok(active) = installed()
    {
        enable_service(active);
    }
    result
}
fn run_setup(action: Setup) -> Result<()> {
    if action != Setup::Remove {
        prerequisites()?;
    }
    let helper = path()?;
    ensure!(helper.is_file(), "缺少同目录的温度助手");
    let file: Vec<u16> = helper.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = w!("runas");
        info.lpFile = file.as_ptr();
        info.lpParameters = match action {
            Setup::Install => w!("--install-service"),
            Setup::Upgrade => w!("--upgrade-service"),
            Setup::Remove => w!("--remove-service"),
        };
        info.nShow = SW_HIDE;
        ensure!(
            ShellExecuteExW(&mut info) != 0,
            "管理员授权未完成，系统代码 {}",
            GetLastError()
        );
        ensure!(!info.hProcess.is_null(), "未获得安装程序状态");
        let process = crate::device::Handle(info.hProcess);
        let mut rc = 0;
        ensure!(
            WaitForSingleObject(process.0, 30000) == WAIT_OBJECT_0
                && GetExitCodeProcess(process.0, &mut rc) != 0,
            "等待安装程序超时，请重新检查服务"
        );
        ensure!(rc == 0, "温度服务设置未完成，系统代码 {rc}");
    }
    let on = installed().map_err(|e| anyhow::anyhow!("服务状态查询失败 {e}"))?;
    ensure!(on == (action != Setup::Remove), "服务状态尚未更新");
    ensure!(
        !on || CURRENT.load(Ordering::Acquire),
        "仍为旧版温度服务，请核对助手版本"
    );
    enable_service(on);
    Ok(())
}
pub fn service_check(out: &mut std::fs::File) -> Result<()> {
    use std::io::Write;
    ensure!(installed() == Ok(true), "未安装只读温度服务");
    enable_service(true);
    if fan_service() {
        writeln!(out, "温度服务已集成主板风扇，当前检查仅请求处理器读数。")?;
    } else {
        writeln!(out, "旧版温度服务，升级后可自动读取主板风扇。")?;
    }
    let mut valid = 0;
    let mut prev = 0;
    for _ in 0..16 {
        let values = read();
        let tick = Link::service(None).map_or(0, |m| m.get(2));
        if let (Some(deg), Some(watt)) = (values[0], values[1])
            && tick != 0
            && tick != prev
        {
            prev = tick;
            ensure!((1..=125).contains(&deg), "温度不在有效范围");
            writeln!(out, "普通权限读取 CPU 封装 {deg} °C / {watt} W")?;
            valid += 1;
            if valid >= 2 {
                return Ok(());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(550));
    }
    anyhow::bail!("未收到完整读数，服务代码 {}", service_error())
}
