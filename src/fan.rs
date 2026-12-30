//! Prefer the demand-start CPU service. Only the explicit portable action uses runas.
use crate::thermal_link::{
    EMPTY, FAN_CHANNEL_FAILED, FAN_REQUEST as REQUEST, FAN_RPM as RPM, FAN_STATUS as STATUS,
    FAN_STOP as STOP, Link, pawnio, tick,
};
use anyhow::{Context, Result, ensure};
use std::{
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::{
    Win32::{
        Foundation::{GetLastError, WAIT_TIMEOUT},
        System::Threading::{GetExitCodeProcess, WaitForSingleObject},
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
    core::w,
};

// Shared with fan/FanReader.cs. The UI requests samples, the parent controls shutdown.
const SEQUENCE: usize = 1;
const PRODUCED: usize = 2;
static STARTING: AtomicBool = AtomicBool::new(false);
static PAUSED: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

struct Session {
    process: OwnedHandle,
    link: Link,
}
impl Session {
    fn running(&self) -> bool {
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }
}

pub fn running() -> bool {
    SESSION
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(Session::running)
}

pub fn stop_single() {
    if let Some(s) = SESSION.lock().unwrap().as_ref() {
        s.link.put(STOP, 1);
    }
}
pub fn paused() -> bool {
    PAUSED.load(Ordering::Acquire)
}
pub fn toggle(installed: bool, shared: bool) -> Result<()> {
    if installed {
        ensure!(crate::thermal::fan_service(), "请先升级温度服务");
        let previous = PAUSED.fetch_xor(true, Ordering::AcqRel);
        if let Ok(m) = Link::fan_service(None) {
            m.put(REQUEST, if previous && !shared { tick() } else { 0 });
        }
        return Ok(());
    }
    {
        let mut session = SESSION.lock().unwrap();
        if let Some(s) = session.as_ref().filter(|s| s.running()) {
            s.link.put(STOP, 1);
            return Ok(());
        }
        *session = None;
    }
    ensure!(!shared, "HWiNFO 正在共享数据，请避免同时访问主板。");
    ensure!(!STARTING.swap(true, Ordering::AcqRel), "正在等待系统授权");
    // ShellExecuteEx pumps window messages. Do not hold the session lock across UAC.
    let result = start();
    STARTING.store(false, Ordering::Release);
    result
}

fn start() -> Result<()> {
    let exe = std::env::current_exe()?
        .parent()
        .context("无法定位轻屏目录")?
        .join(r"fan\VKLight-Fan.exe");
    ensure!(exe.is_file(), "缺少 fan 目录中的 VKLight-Fan.exe");
    ensure!(
        pawnio().is_ok_and(|p| p.is_file()),
        "未找到已安装的 PawnIO，无法读取主板风扇。"
    );
    let pid = std::process::id();
    let link = Link::local("Fan1", pid, true)
        .map_err(|rc| anyhow::anyhow!("无法创建风扇通道，系统代码 {rc}"))?;
    link.put(REQUEST, tick());
    link.put(RPM, EMPTY);
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let args: Vec<u16> = pid.to_string().encode_utf16().chain([0]).collect();
    let process = unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = w!("runas");
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_HIDE;
        ensure!(
            ShellExecuteExW(&mut info) != 0,
            "风扇助手未启动，系统代码 {}",
            GetLastError()
        );
        ensure!(!info.hProcess.is_null(), "未获得风扇助手进程");
        OwnedHandle::from_raw_handle(info.hProcess)
    };
    link.put(REQUEST, tick());
    *SESSION.lock().unwrap() = Some(Session { process, link });
    Ok(())
}

fn snapshot(link: &Link, now: u32) -> Option<u32> {
    let seq = link.get(SEQUENCE);
    let stamp = link.get(PRODUCED);
    let rpm = link.get(RPM);
    (seq & 1 == 0
        && stamp != 0
        && now.wrapping_sub(stamp) < 3500
        && rpm <= 20_000
        && link.get(STATUS) == 0
        && link.get(STOP) == 0
        && seq == link.get(SEQUENCE))
    .then_some(rpm)
}

pub fn reading(requested: bool) -> Option<u32> {
    if crate::thermal::fan_service() {
        if crate::thermal::service_error() == FAN_CHANNEL_FAILED {
            return None;
        }
        let m = Link::fan_service(None).ok()?;
        // A previous portable session may still be finishing a read.
        return request(&m, requested && !paused() && !running());
    }
    let session = SESSION.lock().unwrap();
    let s = session.as_ref().filter(|s| s.running())?;
    request(&s.link, requested)
}
fn request(link: &Link, requested: bool) -> Option<u32> {
    if !requested {
        link.put(REQUEST, 0);
        return None;
    }
    let now = tick();
    link.put(REQUEST, now);
    snapshot(link, now)
}

pub fn status() -> &'static str {
    if crate::thermal::legacy() {
        return "当前服务仅支持温度和功耗。升级一次即可自动读取 CPU 风扇。";
    }
    if crate::thermal::fan_service() {
        if crate::thermal::service_error() == FAN_CHANNEL_FAILED {
            return "服务无法建立风扇通道，温度和功耗仍可单独读取。";
        }
        if paused() {
            return "本次已暂停风扇采样，温度和功耗继续采集。";
        }
        let Ok(m) = Link::fan_service(None) else {
            return "等待温度服务建立风扇通道。若一直无读数，请检查服务状态。";
        };
        return problem(m.get(STATUS)).unwrap_or("等待温度服务返回 CPU 风扇转速。");
    }
    if STARTING.load(Ordering::Acquire) {
        return "正在等待管理员确认。";
    }
    let session = SESSION.lock().unwrap();
    if let Some(s) = session.as_ref() {
        let mut code = s.link.get(STATUS);
        if s.running() {
            if s.link.get(STOP) != 0 {
                return "正在停止风扇助手。";
            }
            if code == 0 {
                return "等待主板返回 CPU 风扇转速。";
            }
        } else {
            if unsafe { GetExitCodeProcess(s.process.as_raw_handle(), &mut code) } == 0 {
                return "风扇助手已退出，无法读取退出状态。";
            }
            if code == 5 {
                return "主板正忙，风扇助手未能启动。请稍后重试。";
            }
        }
        if let Some(message) = problem(code) {
            return message;
        }
    }
    "未启用风扇助手，也没有可用的 HWiNFO 共享数据。"
}
fn problem(code: u32) -> Option<&'static str> {
    Some(match code {
        0 => return None,
        1 => "风扇采集器无法连接，请检查传感器组件。",
        2 => "主板或监控芯片与已验证的 MS-7D97 和 NCT6687D 不匹配。",
        3 => "无法打开 PawnIO 或加载签名模块，请检查权限与驱动版本。",
        4 => "检测到其他监控程序，已暂停主板采样。",
        5 => "主板正在忙，已跳过本次采样。",
        6 => "未找到唯一、有效的 CPU Fan 读数。",
        _ => "风扇采集器启动失败或异常退出，请检查传感器组件。",
    })
}

#[test]
fn fan_samples_must_be_current_complete_and_in_range() {
    let m = Link::local("FanTest", std::process::id(), true).unwrap();
    assert_eq!(request(&m, true), None);
    assert!(m.fresh(REQUEST));
    assert_eq!(request(&m, false), None);
    assert_eq!(m.get(REQUEST), 0);
    assert_eq!(snapshot(&m, 100), None);
    m.put(PRODUCED, u32::MAX - 10);
    m.put(RPM, 907);
    assert_eq!(snapshot(&m, 100), Some(907));
    assert_eq!(snapshot(&m, 3500), None);
    m.put(RPM, 0);
    assert_eq!(snapshot(&m, 100), Some(0));
    for (word, value) in [
        (SEQUENCE, 1),
        (STATUS, 5),
        (STOP, 1),
        (RPM, 20001),
        (RPM, EMPTY),
    ] {
        m.put(word, value);
        assert_eq!(snapshot(&m, 100), None);
        m.put(word, 0);
    }
}
