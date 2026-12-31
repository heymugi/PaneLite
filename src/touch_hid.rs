//! VK03 touch is a separate HID device. No reports are ever sent to it.
use crate::device::{HID_GUID, Handle};
use anyhow::{Context, Result, ensure};
use std::{
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, sync_channel},
    },
    time::Instant,
};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
    Foundation::*,
    Storage::FileSystem::*,
    System::{IO::*, Threading::CreateEventW},
    UI::WindowsAndMessaging::PostMessageW,
};
use windows_sys::core::w;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Finger(u32, i32, i32),
    Up,
    Reject,
}

fn usb_parent(ids: &[u16], prefix: &str) -> Result<u32> {
    let mut matches = ids.split(|v| *v == 0).filter(|id| {
        String::from_utf16_lossy(id)
            .to_ascii_lowercase()
            .starts_with(prefix)
    });
    let mut id = matches.next().context("未找到配套的 USB 设备")?.to_vec();
    ensure!(matches.next().is_none(), "发现多个同型号设备，已暂停触控");
    id.push(0);
    let (mut node, mut parent) = (0, 0);
    unsafe {
        ensure!(
            CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) == 0
                && CM_Get_Parent(&mut parent, node, 0) == 0,
            "无法确认 USB 连接关系"
        );
    }
    Ok(parent)
}

fn path() -> Result<Vec<u16>> {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut n = 0;
    unsafe {
        ensure!(
            CM_Get_Device_ID_List_SizeW(&mut n, w!("USB"), flags) == 0,
            "无法枚举 USB"
        );
        let mut ids = vec![0; n as usize];
        ensure!(
            CM_Get_Device_ID_ListW(w!("USB"), ids.as_mut_ptr(), n, flags) == 0,
            "USB 列表变化"
        );
        ensure!(
            usb_parent(&ids, "usb\\vid_374a&pid_a401\\")?
                == usb_parent(&ids, "usb\\vid_345f&pid_9132\\")?,
            "触控设备和 VK03 不在同一集线器"
        );
        ensure!(
            CM_Get_Device_Interface_List_SizeW(&mut n, &HID_GUID, null(), 0) == 0,
            "无法枚举触控接口"
        );
        let mut list = vec![0; n as usize];
        ensure!(
            CM_Get_Device_Interface_ListW(&HID_GUID, null(), list.as_mut_ptr(), n, 0) == 0,
            "触控接口列表变化"
        );
        let mut items = list.split(|v| *v == 0).filter(|id| {
            String::from_utf16_lossy(id)
                .split('#')
                .nth(1)
                .is_some_and(|v| v.eq_ignore_ascii_case("vid_374a&pid_a401"))
        });
        let mut path = items.next().context("未找到 VK03 触摸屏")?.to_vec();
        ensure!(items.next().is_none(), "触控接口不唯一");
        path.push(0);
        Ok(path)
    }
}

struct PanelTouch {
    file: Handle,
    descriptor: PHIDP_PREPARSED_DATA,
}
impl Drop for PanelTouch {
    fn drop(&mut self) {
        unsafe {
            HidD_FreePreparsedData(self.descriptor);
        }
    }
}
impl PanelTouch {
    fn open() -> Result<Self> {
        let path = path()?;
        unsafe {
            let h = CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            );
            ensure!(
                h != INVALID_HANDLE_VALUE,
                "触控接口打开失败 ({})",
                GetLastError()
            );
            let file = Handle(h);
            let mut attr: HIDD_ATTRIBUTES = std::mem::zeroed();
            attr.Size = size_of_val(&attr) as u32;
            ensure!(
                HidD_GetAttributes(h, &mut attr) != 0
                    && (attr.VendorID, attr.ProductID) == (0x374a, 0xa401),
                "触摸屏身份不匹配"
            );
            let mut descriptor = 0;
            ensure!(
                HidD_GetPreparsedData(h, &mut descriptor) != 0,
                "无法读取触控描述符"
            );
            let panel = Self { file, descriptor };
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            ensure!(
                HidP_GetCaps(descriptor, &mut caps) == HIDP_STATUS_SUCCESS
                    && (
                        caps.UsagePage,
                        caps.Usage,
                        caps.InputReportByteLength,
                        caps.NumberInputButtonCaps,
                        caps.NumberInputValueCaps
                    ) == (13, 4, 32, 5, 16),
                "不支持该触控报告格式"
            );
            panel.check_descriptor()?;
            Ok(panel)
        }
    }
    fn parse(&self, buf: &mut [u8; 32]) -> Result<Sample> {
        ensure!(buf[0] == 1, "触控报告编号不支持");
        let report = buf.as_ptr();
        let value = |page, link, usage| -> Result<u32> {
            let mut v = 0;
            ensure!(
                unsafe {
                    HidP_GetUsageValue(
                        HidP_Input,
                        page,
                        link,
                        usage,
                        &mut v,
                        self.descriptor,
                        report,
                        32,
                    )
                } == HIDP_STATUS_SUCCESS,
                "缺少触控字段 {usage:#x}"
            );
            Ok(v)
        };
        let count = value(13, 0, 0x54)?;
        if count > 1 {
            return Ok(Sample::Reject);
        }
        let mut finger = None;
        for link in 1..=5 {
            let mut buttons = [0u16; 5];
            let mut n = buttons.len() as u32;
            let status = unsafe {
                HidP_GetUsages(
                    HidP_Input,
                    13,
                    link,
                    buttons.as_mut_ptr(),
                    &mut n,
                    self.descriptor,
                    buf.as_mut_ptr(),
                    32,
                )
            };
            ensure!(
                status == HIDP_STATUS_SUCCESS,
                "触点按压状态读取失败 ({status:#x})"
            );
            if buttons[..n as usize].contains(&0x42) {
                if finger.is_some() {
                    return Ok(Sample::Reject);
                }
                let (id, x, y) = (
                    value(13, link, 0x51)?,
                    value(1, link, 0x30)?,
                    value(1, link, 0x31)?,
                );
                if x > 4096 || y > 4096 {
                    return Ok(Sample::Reject);
                }
                finger = Some(Sample::Finger(id, x as i32, y as i32));
            }
        }
        Ok(finger.unwrap_or(Sample::Up))
    }
    // Construct local reports with the OS parser, never write them to the device.
    fn check_descriptor(&self) -> Result<()> {
        for link in 1..=5 {
            let mut buf = [0; 32];
            buf[0] = 1;
            ensure!(self.parse(&mut buf)? == Sample::Up, "空报告状态异常");
            unsafe {
                for (page, col, usage, val) in [
                    (13, 0, 0x54, 1),
                    (13, link, 0x51, 7),
                    (1, link, 0x30, 3400),
                    (1, link, 0x31, 780),
                ] {
                    ensure!(
                        HidP_SetUsageValue(
                            HidP_Input,
                            page,
                            col,
                            usage,
                            val,
                            self.descriptor,
                            buf.as_mut_ptr(),
                            32
                        ) == HIDP_STATUS_SUCCESS,
                        "触控描述符字段不兼容"
                    );
                }
                let mut tip = 0x42;
                let mut n = 1;
                ensure!(
                    HidP_SetUsages(
                        HidP_Input,
                        13,
                        link,
                        &mut tip,
                        &mut n,
                        self.descriptor,
                        buf.as_mut_ptr(),
                        32
                    ) == HIDP_STATUS_SUCCESS,
                    "缺少触控按压字段"
                );
            }
            ensure!(
                self.parse(&mut buf)? == Sample::Finger(7, 3400, 780),
                "触点 {link} 离线解码失败"
            );
        }
        Ok(())
    }
    fn read(&self, stop: &AtomicBool, mut publish: impl FnMut(Sample) -> Result<()>) -> Result<()> {
        unsafe {
            let h = self.file.0;
            let event = CreateEventW(null(), 1, 0, null());
            ensure!(!event.is_null(), "触控事件创建失败");
            let event = Handle(event);
            let mut buf = [0u8; 32];
            while !stop.load(Ordering::Acquire) {
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = event.0;
                let mut n = 0;
                if ReadFile(h, buf.as_mut_ptr(), 32, &mut n, &mut ov) == 0 {
                    let error = GetLastError();
                    ensure!(error == ERROR_IO_PENDING, "触控读取失败 ({error})");
                    loop {
                        if GetOverlappedResultEx(h, &ov, &mut n, 250, 0) != 0 {
                            break;
                        }
                        let error = GetLastError();
                        if error == WAIT_TIMEOUT && !stop.load(Ordering::Acquire) {
                            continue;
                        }
                        // Keep both buffer and OVERLAPPED alive until cancellation completes.
                        CancelIoEx(h, &ov);
                        GetOverlappedResult(h, &ov, &mut n, 1);
                        if stop.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        anyhow::bail!("触控连接中断 ({error})")
                    }
                }
                ensure!(n == 32, "触控报告长度异常 {n}");
                publish(self.parse(&mut buf)?)?;
            }
        }
        Ok(())
    }
}

pub fn probe() -> Result<()> {
    PanelTouch::open().map(drop)
}
pub enum Event {
    Ready,
    Data(Instant, Sample),
    Failed(String),
}
pub struct Reader {
    pub session: u64,
    pub rx: Receiver<Event>,
    stop: Arc<AtomicBool>,
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}
impl Reader {
    pub fn start(session: u64, hwnd: usize) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let (tx, rx) = sync_channel(128);
        std::thread::Builder::new()
            .name("vk03-touch".into())
            .spawn(move || {
                let send = |ev| -> Result<()> {
                    tx.try_send(ev)
                        .map_err(|_| anyhow::anyhow!("触控队列已关闭或积压"))?;
                    ensure!(
                        unsafe { PostMessageW(hwnd as _, crate::window::TOUCH, 0, 0) } != 0,
                        "触控消息发送失败"
                    );
                    Ok(())
                };
                let result = (|| {
                    let dev = PanelTouch::open()?;
                    send(Event::Ready)?;
                    let mut last = None;
                    dev.read(&quit, |sample| {
                        if last != Some(sample) {
                            last = Some(sample);
                            send(Event::Data(Instant::now(), sample))?;
                        }
                        Ok(())
                    })
                })();
                if let Err(error) = result {
                    // The UI also handles a disconnected or full channel as a cancelled gesture.
                    let _ = send(Event::Failed(error.to_string()));
                }
            })?;
        Ok(Self { session, rx, stop })
    }
}
