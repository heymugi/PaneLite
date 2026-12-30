//! One page of local, fixed-width sensor readings. No commands, paths, or register numbers.
use std::{
    ptr::null,
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Memory::*, Services::*, SystemInformation::GetTickCount64},
};
pub const EMPTY: u32 = u32::MAX;
pub const LEN: usize = 8;
pub const SERVICE_DIR: &str = "VKLight CPU 1.4";
pub const LEGACY_DIR: &str = "VKLight CPU 1.3";
pub const SENSOR_EXE: &str = "PaneLite-Sensors.exe";
pub const LEGACY_SENSOR_EXE: &str = "VKLight-Sensors.exe";
pub const FAN_REQUEST: usize = 0;
pub const FAN_STATUS: usize = 3;
pub const FAN_RPM: usize = 4;
pub const FAN_STOP: usize = 5;
pub const FAN_CHANNEL_FAILED: u32 = 8;

// Keep the service name and original temperature ABI. Only a matching, quoted
// Program Files command is eligible for setup, and setup also checks the SID.
fn service_command_with(dir: &str, exe: &str, sid: &str) -> Result<String, u32> {
    let file = program_files()?.join(dir).join(exe);
    Ok(format!(
        "\"{}\" --serve {sid}",
        file.to_str().ok_or(ERROR_BAD_PATHNAME)?
    ))
}
pub fn service_command(dir: &str, sid: &str) -> Result<String, u32> {
    let exe = if dir == LEGACY_DIR {
        LEGACY_SENSOR_EXE
    } else {
        SENSOR_EXE
    };
    service_command_with(dir, exe, sid)
}
pub fn service_version(service: SC_HANDLE, owner: Option<&str>) -> Result<bool, u32> {
    let mut data = [0usize; 1024];
    let mut length = 0;
    let config = data.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
    unsafe {
        if QueryServiceConfigW(service, config, size_of_val(&data) as u32, &mut length) == 0 {
            return Err(GetLastError());
        }
        let binary = (*config).lpBinaryPathName;
        if binary.is_null()
            || (*config).dwServiceType != SERVICE_WIN32_OWN_PROCESS
            || (*config).dwStartType != SERVICE_DEMAND_START
        {
            return Err(ERROR_INVALID_DATA);
        }
        let mut n = 0;
        while *binary.add(n) != 0 {
            n += 1;
        }
        let command = String::from_utf16(std::slice::from_raw_parts(binary, n))
            .map_err(|_| ERROR_INVALID_DATA)?;
        classify(&command, owner)
    }
}
fn classify(command: &str, owner: Option<&str>) -> Result<bool, u32> {
    let sid = command
        .rsplit_once(" --serve ")
        .ok_or(ERROR_INVALID_DATA)?
        .1;
    if !valid_sid(sid) || owner.is_some_and(|expected| sid != expected) {
        return Err(ERROR_INVALID_SID);
    }
    if command == service_command(SERVICE_DIR, sid)?
        || command == service_command_with(SERVICE_DIR, LEGACY_SENSOR_EXE, sid)?
    {
        Ok(true)
    } else if command == service_command(LEGACY_DIR, sid)? {
        Ok(false)
    } else {
        Err(ERROR_INVALID_DATA)
    }
}
pub fn valid_sid(s: &str) -> bool {
    s.starts_with("S-1-")
        && s.len() < 184
        && s[4..]
            .split('-')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}
#[test]
fn only_our_two_service_versions_and_owner_are_allowed() {
    let sid = "S-1-5-21-42";
    let old = service_command(LEGACY_DIR, sid).unwrap();
    let new = service_command(SERVICE_DIR, sid).unwrap();
    assert_eq!(classify(&old, Some(sid)), Ok(false));
    assert_eq!(classify(&new, Some(sid)), Ok(true));
    assert_eq!(classify(&old, Some("S-1-5-21-43")), Err(ERROR_INVALID_SID));
    assert!(classify(&new.replace(SENSOR_EXE, "other.exe"), None).is_err());
    assert!(classify(&format!("{old} --extra"), None).is_err());
}
pub fn intel_cpu() -> bool {
    let id = std::arch::x86_64::__cpuid(0);
    [id.ebx, id.edx, id.ecx] == [0x756e6547, 0x49656e69, 0x6c65746e]
}
// Both elevated and normal processes must resolve the same OS-known directory.
pub fn program_files() -> Result<std::path::PathBuf, u32> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_ProgramFilesX64, SHGetKnownFolderPath},
    };
    unsafe {
        let mut raw = null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, 0, null_mut(), &mut raw);
        if hr < 0 || raw.is_null() {
            CoTaskMemFree(raw.cast());
            return Err(ERROR_PATH_NOT_FOUND);
        }
        let mut n = 0;
        while *raw.add(n) != 0 {
            n += 1;
        }
        let dir = std::path::PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, n)));
        CoTaskMemFree(raw.cast());
        if !dir.is_absolute() {
            return Err(ERROR_BAD_PATHNAME);
        }
        Ok(dir)
    }
}
pub fn pawnio() -> Result<std::path::PathBuf, u32> {
    Ok(program_files()?.join(r"PawnIO\PawnIOLib.dll"))
}
#[test]
fn sensor_runtime_uses_the_system_folder() {
    let root = program_files().unwrap();
    assert!(root.is_dir() && root.is_absolute());
    assert_eq!(pawnio().unwrap(), root.join("PawnIO").join("PawnIOLib.dll"));
}
pub fn tick() -> u32 {
    unsafe { GetTickCount64() as u32 }
}
pub struct Link {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    handle: HANDLE,
}
impl Drop for Link {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.handle);
        }
    }
}
// Both sides use aligned atomics, with a generation counter bracketing multi-word updates.
unsafe impl Send for Link {}
unsafe impl Sync for Link {}
impl Link {
    pub fn open(pid: u32, creator: bool) -> Result<Self, u32> {
        Self::local("CPU1", pid, creator)
    }
    pub fn local(channel: &str, pid: u32, creator: bool) -> Result<Self, u32> {
        let name: Vec<u16> = format!("Local\\VKLight-{channel}-{pid}")
            .encode_utf16()
            .chain([0])
            .collect();
        Self::map(&name, creator, null())
    }
    pub fn service(
        attributes: Option<&windows_sys::Win32::Security::SECURITY_ATTRIBUTES>,
    ) -> Result<Self, u32> {
        Self::global(r"Global\VKLight.Cpu.Readings.13", attributes)
    }
    pub fn fan_service(
        attributes: Option<&windows_sys::Win32::Security::SECURITY_ATTRIBUTES>,
    ) -> Result<Self, u32> {
        Self::global(r"Global\VKLight.Fan.Readings.1", attributes)
    }
    fn global(
        name: &str,
        attributes: Option<&windows_sys::Win32::Security::SECURITY_ATTRIBUTES>,
    ) -> Result<Self, u32> {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        Self::map(
            &name,
            attributes.is_some(),
            attributes.map_or(null(), std::ptr::from_ref),
        )
    }
    fn map(
        name: &[u16],
        creator: bool,
        attributes: *const windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
    ) -> Result<Self, u32> {
        let bytes = (LEN + 4) * 4;
        unsafe {
            let h = if creator {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    attributes,
                    PAGE_READWRITE,
                    0,
                    bytes as u32,
                    name.as_ptr(),
                )
            } else {
                OpenFileMappingW(FILE_MAP_READ | FILE_MAP_WRITE, 0, name.as_ptr())
            };
            if h.is_null() {
                return Err(GetLastError());
            }
            if creator && GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                return Err(ERROR_ALREADY_EXISTS);
            }
            let view = MapViewOfFile(h, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, bytes);
            let err = GetLastError();
            if view.Value.is_null() {
                CloseHandle(h);
                return Err(err);
            }
            Ok(Self { view, handle: h })
        }
    }
    pub fn word(&self, n: usize) -> &AtomicU32 {
        assert!(n < LEN + 4);
        unsafe { &*self.view.Value.cast::<AtomicU32>().add(n) }
    }
    pub fn get(&self, n: usize) -> u32 {
        self.word(n).load(SeqCst)
    }
    pub fn put(&self, n: usize, v: u32) {
        self.word(n).store(v, SeqCst)
    }
    pub fn fresh(&self, n: usize) -> bool {
        let t = self.get(n);
        t != 0 && tick().wrapping_sub(t) < 6500
    }
}
