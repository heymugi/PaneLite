//! Only the sensor executable links the installer and service dispatcher.
//! The elevated entry points accept no paths or commands from the UI.
use crate::{service_fan, thermal_link::*};
use std::{
    io::Write,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::CreateDirectoryW,
        System::{Services::*, Threading::*},
    },
    core::w,
};
const NAME: *const u16 = w!("VKLightCpu13");
type Win<T> = Result<T, u32>;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn last() -> u32 {
    unsafe { GetLastError() }.max(1)
}
fn io(e: std::io::Error) -> u32 {
    e.raw_os_error().unwrap_or(1) as u32
}
struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
fn manager(access: u32) -> Win<Sc> {
    let h = unsafe { OpenSCManagerW(null(), null(), access) };
    if h.is_null() { Err(last()) } else { Ok(Sc(h)) }
}
struct Descriptor(PSECURITY_DESCRIPTOR);
impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}
impl Descriptor {
    fn parse(text: &str) -> Win<Self> {
        let mut p = null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(text).as_ptr(),
                1,
                &mut p,
                null_mut(),
            )
        } == 0
        {
            return Err(last());
        }
        Ok(Self(p))
    }
    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}
fn owner() -> Win<String> {
    unsafe {
        let mut h = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h) == 0 {
            return Err(last());
        }
        let mut info = [0usize; 64];
        let mut used = 0;
        let ok = GetTokenInformation(
            h,
            TokenUser,
            info.as_mut_ptr().cast(),
            size_of_val(&info) as u32,
            &mut used,
        );
        let err = last();
        CloseHandle(h);
        if ok == 0 {
            return Err(err);
        }
        let user = &*info.as_ptr().cast::<TOKEN_USER>();
        let mut sid = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid) == 0 {
            return Err(last());
        }
        let mut n = 0;
        while *sid.add(n) != 0 {
            n += 1
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(sid, n));
        LocalFree(sid.cast());
        Ok(text)
    }
}
fn check_prerequisites() -> Win<()> {
    if !intel_cpu() {
        return Err(ERROR_NOT_SUPPORTED);
    }
    if !pawnio()?.is_file() {
        return Err(ERROR_MOD_NOT_FOUND);
    }
    Ok(())
}
fn write_new(path: &Path, bytes: &[u8]) -> Win<()> {
    let mut f = std::fs::File::create_new(path).map_err(io)?;
    f.write_all(bytes).map_err(io)?;
    f.sync_all().map_err(io)
}
fn stage(dir: &Path) -> Win<()> {
    // Every file is either this elevated binary or one of its embedded assets.
    // Never copy sibling DLLs from a writable application folder as SYSTEM.
    let bytes = std::fs::read(std::env::current_exe().map_err(io)?).map_err(io)?;
    let folder =
        Descriptor::parse("O:BAG:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;BU)")?;
    if unsafe {
        CreateDirectoryW(
            wide(dir.to_str().ok_or(ERROR_BAD_PATHNAME)?).as_ptr(),
            &folder.attributes(),
        )
    } == 0
    {
        return Err(last());
    }
    if let Err(rc) = write_payload(dir, &bytes) {
        cleanup(dir, true)?;
        return Err(rc);
    }
    Ok(())
}
fn write_payload(dir: &Path, bytes: &[u8]) -> Win<()> {
    write_new(&dir.join(SENSOR_EXE), bytes)?;
    for &(name, data) in service_fan::FILES {
        write_new(&dir.join(name), data)?;
    }
    Ok(())
}
fn files(dir: &Path, current: bool) -> impl Iterator<Item = PathBuf> + '_ {
    std::iter::once(dir.join(LEGACY_SENSOR_EXE))
        .chain(current.then(|| dir.join(SENSOR_EXE)))
        .chain(
            service_fan::FILES
                .iter()
                .filter(move |_| current)
                .map(|(name, _)| dir.join(name)),
        )
}
fn validate_dir(dir: &Path, current: bool) -> Win<()> {
    use std::os::windows::fs::MetadataExt;
    let regular = |path: &Path, directory: bool| -> Win<()> {
        let meta = std::fs::symlink_metadata(path).map_err(io)?;
        if meta.file_attributes() & 0x400 != 0 || meta.is_dir() != directory {
            return Err(ERROR_INVALID_DATA);
        }
        Ok(())
    };
    regular(dir, true)?;
    let has_exe = dir.join(SENSOR_EXE).try_exists().map_err(io)?
        || dir.join(LEGACY_SENSOR_EXE).try_exists().map_err(io)?;
    if !has_exe {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    for path in files(dir, current) {
        if path.try_exists().map_err(io)? {
            regular(&path, false)?;
        }
    }
    Ok(())
}
fn cleanup(dir: &Path, current: bool) -> Win<()> {
    // Never recurse or remove an unlisted file.
    for file in files(dir, current) {
        for i in 0..25 {
            match std::fs::remove_file(&file) {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) if i == 24 => return Err(io(e)),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
    std::fs::remove_dir(dir).map_err(io)
}

pub fn install() -> Win<()> {
    let sid = owner()?;
    if !valid_sid(&sid) {
        return Err(ERROR_INVALID_SID);
    }
    check_prerequisites()?;
    let dir = program_files()?.join(SERVICE_DIR);
    let command = service_command(SERVICE_DIR, &sid)?;
    let scm = manager(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?;
    let acl = Descriptor::parse(&format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;CCLCRP;;;{sid})"))?;
    stage(&dir)?;
    let raw = unsafe {
        CreateServiceW(
            scm.0,
            NAME,
            w!("PaneLite · CPU 温度与风扇 (1.4)"),
            SERVICE_ALL_ACCESS,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_DEMAND_START,
            SERVICE_ERROR_NORMAL,
            wide(&command).as_ptr(),
            null(),
            null_mut(),
            null(),
            null(),
            null(),
        )
    };
    if raw.is_null() {
        let rc = last();
        cleanup(&dir, true)?;
        return Err(rc);
    }
    let service = Sc(raw);
    if unsafe { SetServiceObjectSecurity(service.0, DACL_SECURITY_INFORMATION, acl.0) } == 0 {
        let rc = last();
        if unsafe { DeleteService(service.0) } == 0 {
            return Err(last());
        }
        cleanup(&dir, true)?;
        return Err(rc);
    }
    Ok(())
}

fn our_service() -> Win<(Sc, bool)> {
    let scm = manager(SC_MANAGER_CONNECT)?;
    let raw = unsafe { OpenServiceW(scm.0, NAME, SERVICE_ALL_ACCESS) };
    if raw.is_null() {
        return Err(last());
    }
    let handle = Sc(raw);
    let current = service_version(handle.0, Some(&owner()?))?;
    let dir = program_files()?.join(if current { SERVICE_DIR } else { LEGACY_DIR });
    validate_dir(&dir, current)?;
    Ok((handle, current))
}
fn stop_service(service: &Sc) -> Win<()> {
    let raw = service.0;
    let mut status: SERVICE_STATUS = unsafe { std::mem::zeroed() };
    unsafe {
        if QueryServiceStatus(raw, &mut status) == 0 {
            return Err(last());
        }
        if status.dwCurrentState != SERVICE_STOPPED
            && status.dwCurrentState != SERVICE_STOP_PENDING
            && ControlService(raw, SERVICE_CONTROL_STOP, &mut status) == 0
            && GetLastError() != ERROR_SERVICE_NOT_ACTIVE
        {
            return Err(last());
        }
        let start = Instant::now();
        while status.dwCurrentState != SERVICE_STOPPED {
            if start.elapsed() > Duration::from_secs(10) {
                return Err(ERROR_TIMEOUT);
            }
            std::thread::sleep(Duration::from_millis(120));
            if QueryServiceStatus(raw, &mut status) == 0 {
                return Err(last());
            }
        }
    }
    Ok(())
}
pub fn upgrade() -> Win<()> {
    check_prerequisites()?;
    let (service, current) = our_service()?;
    if current {
        return Err(ERROR_ALREADY_EXISTS);
    }
    let dir = program_files()?.join(SERVICE_DIR);
    let command = wide(&service_command(SERVICE_DIR, &owner()?)?);
    // Stage first. The old installation and SCM permissions remain intact.
    stage(&dir)?;
    let result = stop_service(&service).and_then(|()| {
        if unsafe {
            ChangeServiceConfigW(
                service.0,
                SERVICE_NO_CHANGE,
                SERVICE_NO_CHANGE,
                SERVICE_NO_CHANGE,
                command.as_ptr(),
                null(),
                null_mut(),
                null(),
                null(),
                null(),
                w!("PaneLite · CPU 温度与风扇 (1.4)"),
            )
        } == 0
        {
            return Err(last());
        }
        Ok(())
    });
    if result.is_err() {
        cleanup(&dir, true)?;
    }
    result
}
pub fn remove() -> Win<()> {
    let (service, current) = our_service()?;
    let dir = program_files()?.join(if current { SERVICE_DIR } else { LEGACY_DIR });
    stop_service(&service)?;
    if unsafe { DeleteService(service.0) } == 0 {
        return Err(last());
    }
    drop(service);
    cleanup(&dir, current)
}

#[test]
fn setup_payload_is_exclusive_and_cleanup_only_removes_known_files() {
    let dir = std::env::temp_dir().join(format!("VKLight-payload-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    write_payload(&dir, b"test sensor").unwrap();
    validate_dir(&dir, true).unwrap();
    assert!(write_payload(&dir, b"replacement").is_err());
    assert_eq!(std::fs::read(dir.join(SENSOR_EXE)).unwrap(), b"test sensor");
    for &(name, expected) in service_fan::FILES {
        assert_eq!(std::fs::read(dir.join(name)).unwrap().as_slice(), expected);
    }
    assert_eq!(files(&dir, false).count(), 1);
    let other = dir.join("unrelated.txt");
    write_new(&other, b"keep").unwrap();
    assert!(cleanup(&dir, true).is_err());
    assert_eq!(std::fs::read(&other).unwrap(), b"keep");
    std::fs::remove_file(other).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
static STOP: AtomicBool = AtomicBool::new(false);
pub fn stopping() -> bool {
    STOP.load(Ordering::Acquire)
}
unsafe extern "system" fn control(code: u32) {
    if matches!(code, SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN) {
        STOP.store(true, Ordering::Release);
    }
}
fn report(h: SERVICE_STATUS_HANDLE, state: u32, exit: u32) {
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        },
        dwWin32ExitCode: if exit == 0 {
            0
        } else {
            ERROR_SERVICE_SPECIFIC_ERROR
        },
        dwServiceSpecificExitCode: exit,
        dwCheckPoint: 0,
        dwWaitHint: if state == SERVICE_START_PENDING {
            4000
        } else {
            0
        },
    };
    unsafe {
        SetServiceStatus(h, &status);
    }
}
unsafe extern "system" fn service_main(_: u32, _: *mut *mut u16) {
    let h = unsafe { RegisterServiceCtrlHandlerW(NAME, Some(control)) };
    if h.is_null() {
        return;
    }
    report(h, SERVICE_START_PENDING, 0);
    let result = (|| {
        let sid = std::env::args().nth(2).ok_or(ERROR_INVALID_SID)?;
        if !valid_sid(&sid) {
            return Err(ERROR_INVALID_SID);
        }
        // Only SYSTEM and the consenting user. No IPC field selects an MSR or file.
        let acl = Descriptor::parse(&format!("D:P(A;;GA;;;SY)(A;;0x00000006;;;{sid})"))?;
        let link = Link::service(Some(&acl.attributes()))?;
        // A failed or occupied fan mapping must not take down Intel telemetry.
        let fan = match Link::fan_service(Some(&acl.attributes())) {
            Ok(channel) => Some(service_fan::Worker::new(channel)),
            Err(_) => {
                link.put(3, FAN_CHANNEL_FAILED);
                None
            }
        };
        report(h, SERVICE_RUNNING, 0);
        let rc = crate::run(&link, None, fan);
        if let Err(code) = rc {
            link.put(3, code);
            // Let the regular client collect the error before the mapping disappears.
            for _ in 0..24 {
                if stopping() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        rc
    })();
    report(h, SERVICE_STOPPED, result.err().unwrap_or(0));
}
pub fn dispatch() -> Win<()> {
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: NAME.cast_mut(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: null_mut(),
            lpServiceProc: None,
        },
    ];
    if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0 {
        Err(last())
    } else {
        Ok(())
    }
}
