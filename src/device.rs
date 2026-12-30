//! libusb-win32 仅由一个发送线程拥有，HID 句柄在初始化后交给保活线程。
use crate::protocol::*;
use anyhow::{Context, Result, ensure};
use libloading::Library;

use std::{
    ffi::c_void,
    ptr::{null, null_mut, read_unaligned},
};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
        Foundation::*,
        Storage::FileSystem::*,
        System::{Diagnostics::ToolHelp::*, Threading::*},
    },
    core::{GUID, w},
};
type Ptr = *mut c_void;
pub struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub fn gate(name: *const u16) -> Result<Handle> {
    unsafe {
        let h = CreateMutexW(null(), 0, name);
        ensure!(!h.is_null(), "无法创建单实例锁");
        let h = Handle(h);
        ensure!(
            GetLastError() != ERROR_ALREADY_EXISTS,
            "轻屏已运行，请先检查托盘或退出旧版轻屏"
        );
        Ok(h)
    }
}
pub fn idle() -> Result<()> {
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        ensure!(list != INVALID_HANDLE_VALUE, "无法检查设备占用");
        let list = Handle(list);
        let mut info: PROCESSENTRY32W = std::mem::zeroed();
        info.dwSize = size_of_val(&info) as u32;
        ensure!(Process32FirstW(list.0, &mut info) != 0, "无法读取进程列表");
        loop {
            let name = String::from_utf16_lossy(info.szExeFile.split(|v| *v == 0).next().unwrap())
                .to_ascii_lowercase();
            ensure!(
                !matches!(&*name, "mythcool.exe" | "myth.cool.exe" | "libre-panel.exe"),
                "请先从托盘退出 Myth.Cool 或其他推屏软件"
            );
            if Process32NextW(list.0, &mut info) == 0 {
                ensure!(GetLastError() == ERROR_NO_MORE_FILES, "检查进程被中断");
                break;
            }
        }
    }
    Ok(())
}
pub const HID_GUID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
pub fn matches_hid(p: &[u16]) -> bool {
    let path = String::from_utf16_lossy(p).to_ascii_lowercase();
    path.split('#').nth(1).is_some_and(|part| {
        part == "vid_345f&pid_9132&mi_00" || part.starts_with("vid_345f&pid_9132&mi_00&col")
    })
}

// libusb-win32 sees only devices bound to its driver. Count physical USB
// parents too, so two controllers with different drivers cannot be paired.
fn one_controller(ids: &[u16]) -> Result<()> {
    let count = ids
        .split(|c| *c == 0)
        .filter(|id| {
            String::from_utf16_lossy(id)
                .to_ascii_lowercase()
                .starts_with("usb\\vid_345f&pid_9132\\")
        })
        .count();
    ensure!(count != 0, "未检测到 MS USB Display 控制器");
    ensure!(count == 1, Refused("多个同编号 USB 控制器，请只连接一台"));
    Ok(())
}
fn check_controllers() -> Result<()> {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut size = 0;
    unsafe {
        ensure!(
            CM_Get_Device_ID_List_SizeW(&mut size, w!("USB"), flags) == 0,
            "无法获取 USB 列表"
        );
        let mut ids = vec![0; size as usize];
        ensure!(
            CM_Get_Device_ID_ListW(w!("USB"), ids.as_mut_ptr(), size, flags) == 0,
            "USB 列表变化"
        );
        one_controller(&ids)?;
        let mut interfaces = ids.split(|c| *c == 0).filter(|id| {
            String::from_utf16_lossy(id)
                .to_ascii_lowercase()
                .starts_with("usb\\vid_345f&pid_9132&mi_03\\")
        });
        let mut display = interfaces.next().context("找不到 MI_03 显示接口")?.to_vec();
        ensure!(
            interfaces.next().is_none(),
            Refused("存在多个 MI_03 显示接口")
        );
        display.push(0);
        let mut node = 0;
        ensure!(
            CM_Locate_DevNodeW(&mut node, display.as_ptr(), 0) == 0,
            "MI_03 列表变化"
        );
        let mut service = [0u16; 128];
        let mut length = size_of_val(&service) as u32;
        ensure!(
            CM_Get_DevNode_Registry_PropertyW(
                node,
                CM_DRP_SERVICE,
                null_mut(),
                service.as_mut_ptr().cast(),
                &mut length,
                0
            ) == 0,
            "未找到 MI_03 显示驱动，请检查原厂驱动"
        );
        let name = String::from_utf16_lossy(&service);
        ensure!(
            name.trim_end_matches('\0').eq_ignore_ascii_case("libusb0"),
            Refused("MI_03 驱动不兼容，需要 libusb-win32")
        );
        Ok(())
    }
}
fn path() -> Result<Vec<u16>> {
    check_controllers()?;
    let g = HID_GUID;
    let mut size = 0;
    unsafe {
        ensure!(
            CM_Get_Device_Interface_List_SizeW(&mut size, &g, null(), 0) == 0,
            "HID 枚举失败"
        );
        let mut buf = vec![0; size as usize];
        ensure!(
            CM_Get_Device_Interface_ListW(&g, null(), buf.as_mut_ptr(), size, 0) == 0,
            "HID 列表变化"
        );
        let mut it = buf.split(|v| *v == 0).filter(|p| matches_hid(p));
        let mut p = it.next().context("未找到 VK03 的 MI_00")?.to_vec();
        p.push(0);
        ensure!(it.next().is_none(), Refused("存在多个匹配的 HID 设备"));
        Ok(p)
    }
}
pub struct Hid(Handle);
// 句柄只移动一次，整个生命周期内均为独占访问。
unsafe impl Send for Hid {}
impl Hid {
    fn open(path: &[u16], access: u32) -> Result<Self> {
        unsafe {
            let h = CreateFileW(
                path.as_ptr(),
                access,
                3,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            ensure!(h != INVALID_HANDLE_VALUE, "HID 打开失败 {}", GetLastError());
            let h = Handle(h);
            let mut attr: HIDD_ATTRIBUTES = std::mem::zeroed();
            attr.Size = size_of_val(&attr) as u32;
            ensure!(HidD_GetAttributes(h.0, &mut attr) != 0, "HID 属性读取失败");
            ensure!(
                attr.VendorID == 0x345f && attr.ProductID == 0x9132,
                Refused("HID 控制器不匹配")
            );
            let mut preparsed = 0;
            ensure!(
                HidD_GetPreparsedData(h.0, &mut preparsed) != 0,
                "HID 描述符读取失败"
            );
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            let status = HidP_GetCaps(preparsed, &mut caps);
            HidD_FreePreparsedData(preparsed);
            ensure!(
                status == HIDP_STATUS_SUCCESS && caps.FeatureReportByteLength == 9,
                Refused("HID Feature 报告格式不兼容")
            );
            Ok(Self(h))
        }
    }
    pub fn feature(&mut self, c: &[u8]) -> Result<[u8; 8]> {
        let mut buf = [0u8; 9];
        buf[1..=c.len()].copy_from_slice(c);
        unsafe {
            ensure!(
                HidD_SetFeature(self.0.0, buf.as_mut_ptr().cast(), 9) != 0,
                "HID SET 失败 {}",
                GetLastError()
            );
            if reads(c) {
                buf.fill(0);
                ensure!(
                    HidD_GetFeature(self.0.0, buf.as_mut_ptr().cast(), 9) != 0,
                    "HID GET 失败 {}",
                    GetLastError()
                );
            }
        }
        Ok(buf[1..].try_into().unwrap())
    }
}
struct UsbApi {
    lib: Library,
    device: Ptr,
}
impl UsbApi {
    fn find() -> Result<Self> {
        // libusb0.dll 的 packed x64 ABI：bus.devices @528，device.descriptor.idVendor @544。
        const _: () = assert!(size_of::<Ptr>() == 8);
        unsafe {
            let lib = crate::system_library("libusb0.dll")
                .context("无法加载系统 libusb0.dll，请检查原厂驱动")?;
            lib.get::<unsafe extern "C" fn()>(b"usb_init")?();
            for sym in [b"usb_find_busses".as_slice(), b"usb_find_devices"] {
                ensure!(
                    lib.get::<unsafe extern "C" fn() -> i32>(sym)?() >= 0,
                    "USB 枚举失败"
                );
            }
            let mut bus = lib.get::<unsafe extern "C" fn() -> Ptr>(b"usb_get_busses")?();
            let mut device: Ptr = null_mut();
            while !bus.is_null() {
                let mut d = read_unaligned(bus.byte_add(528).cast::<Ptr>());
                while !d.is_null() {
                    if read_unaligned(d.byte_add(544).cast::<u32>()) == 0x9132345f {
                        ensure!(device.is_null(), Refused("存在多个同型号设备"));
                        device = d;
                    }
                    d = read_unaligned(d.cast::<Ptr>());
                }
                bus = read_unaligned(bus.cast::<Ptr>());
            }
            ensure!(!device.is_null(), "未找到 MS USB Display 设备");
            Ok(Self { lib, device })
        }
    }
}
type Interface = unsafe extern "C" fn(Ptr, i32) -> i32;
pub struct Bulk {
    _api: UsbApi,
    _gate: Handle,
    h: Ptr,
    claimed: bool,
    release: Interface,
    close: unsafe extern "C" fn(Ptr) -> i32,
    write: unsafe extern "C" fn(Ptr, i32, *const u8, i32, i32) -> i32,
}
impl Drop for Bulk {
    fn drop(&mut self) {
        unsafe {
            if self.claimed {
                (self.release)(self.h, 3);
            }
            if !self.h.is_null() {
                (self.close)(self.h);
            }
        }
    }
}
pub fn probe() -> Result<()> {
    let _hid = Hid::open(&path()?, 0)?;
    let _usb = UsbApi::find()?;
    Ok(())
}
fn candidate() -> Result<(Handle, Hid, UsbApi)> {
    idle()?;
    let gate = gate(w!("Local\\VKLight-MCVKC03"))?;
    let hid = Hid::open(&path()?, GENERIC_READ | GENERIC_WRITE)?;
    let api = UsbApi::find()?;
    check_controllers()?;
    idle()?;
    Ok((gate, hid, api))
}
pub fn check_model() -> Result<()> {
    let (_gate, mut hid, _api) = candidate()?;
    identify(|cmd| hid.feature(cmd))?;
    Ok(())
}
impl Bulk {
    pub fn open(
        active: impl Fn() -> bool,
        accept: impl FnOnce(Panel) -> Result<()>,
    ) -> Result<(Self, Hid)> {
        let (gate, mut hid, api) = candidate()?;
        let panel = identify(|cmd| {
            ensure!(active(), "已停止");
            hid.feature(cmd)
        })?;
        accept(panel)?;
        check_controllers()?;
        ensure!(active(), "已停止");
        let mut b = unsafe {
            let mut b = Self {
                _gate: gate,
                h: null_mut(),
                claimed: false,
                release: *api.lib.get(b"usb_release_interface")?,
                close: *api.lib.get(b"usb_close")?,
                write: *api.lib.get(b"usb_bulk_write")?,
                _api: api,
            };
            b.h = b
                ._api
                .lib
                .get::<unsafe extern "C" fn(Ptr) -> Ptr>(b"usb_open")?(
                b._api.device
            );
            ensure!(!b.h.is_null(), "USB 打开失败");
            let rc = b._api.lib.get::<Interface>(b"usb_claim_interface")?(b.h, 3);
            ensure!(rc >= 0, "MI_03 占用或不可用 {rc}");
            b
        };
        b.claimed = true;
        idle()?;
        cold(panel, |c| {
            ensure!(active(), "已停止");
            hid.feature(c)
        })?;
        Ok((b, hid))
    }
    pub fn write(&mut self, data: &[u8]) -> i32 {
        let zero = 0u8;
        unsafe {
            (self.write)(
                self.h,
                4,
                if data.is_empty() {
                    &zero
                } else {
                    data.as_ptr()
                },
                data.len() as i32,
                350,
            )
        }
    }
}

#[test]
fn physical_device_count_is_independent_of_port_and_driver() {
    let check = |ids: &str| one_controller(&ids.encode_utf16().collect::<Vec<_>>());
    let a = "USB\\VID_345F&PID_9132\\port-a\0";
    let b = "usb\\vid_345f&pid_9132\\port-b\0";
    let child = "USB\\VID_345F&PID_9132&MI_03\\port-a\0";
    assert!(check(child).is_err());
    assert!(check(&format!("{a}{child}")).is_ok());
    assert!(check(b).is_ok());
    assert!(check(&format!("{a}{b}")).is_err_and(|e| e.is::<Refused>()));
}
