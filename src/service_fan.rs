//! The demand-start temperature service owns this child. No user-supplied
//! command, executable path, DLL directory or register crosses the mapping.
use crate::thermal_link::*;
use std::{
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

macro_rules! runtime {
    ($($name:literal),+ $(,)?) => {
        &[$(($name, include_bytes!(concat!(env!("VKLIGHT_FAN_STAGE"), "/", $name)) as &[u8])),+]
    };
}
pub const FILES: &[(&str, &[u8])] = runtime!(
    "VKLight-Fan.exe",
    "LibreHardwareMonitorLib.dll",
    "HidSharp.dll",
    "System.Memory.dll",
    "System.Buffers.dll",
    "System.Numerics.Vectors.dll",
    "System.Runtime.CompilerServices.Unsafe.dll",
);

pub struct Worker {
    link: Link,
    child: Option<Child>,
    retry: Option<Instant>,
}
impl Worker {
    pub fn new(link: Link) -> Self {
        link.put(FAN_RPM, EMPTY);
        Self {
            link,
            child: None,
            retry: None,
        }
    }
    fn failed(&mut self, code: u32) {
        self.link.put(FAN_RPM, EMPTY);
        self.link.put(FAN_STATUS, code);
        // A permanently unsupported board should not spawn a process every second.
        self.retry = Some(Instant::now() + Duration::from_secs(if code == 2 { 3600 } else { 15 }));
    }
    pub fn poll(&mut self) {
        self.poll_with(Self::spawn);
    }
    fn poll_with(&mut self, launch: impl FnOnce() -> std::io::Result<Child>) {
        let wanted = self.link.fresh(FAN_REQUEST);
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(None) => {
                    if !wanted {
                        self.link.put(FAN_STOP, 1);
                    }
                    return;
                }
                Ok(Some(exit)) => {
                    self.child = None;
                    self.link.put(FAN_RPM, EMPTY);
                    if !exit.success() {
                        self.failed(exit.code().unwrap_or(7) as u32);
                        return;
                    }
                }
                Err(_) => {
                    self.link.put(FAN_STOP, 1);
                    self.link.put(FAN_STATUS, 7);
                    return;
                }
            }
        }
        if !wanted || self.retry.is_some_and(|at| at > Instant::now()) {
            return;
        }
        // Clear old data before reusing the mapping after a stop or crash.
        self.link.put(FAN_RPM, EMPTY);
        self.link.put(FAN_STATUS, 0);
        self.link.put(FAN_STOP, 0);
        match launch() {
            Ok(child) => self.child = Some(child),
            Err(_) => self.failed(7),
        }
    }
    fn spawn() -> std::io::Result<Child> {
        let dir = program_files()
            .map_err(|rc| std::io::Error::from_raw_os_error(rc as i32))?
            .join(SERVICE_DIR);
        Command::new(dir.join(FILES[0].0))
            .current_dir(dir)
            .arg("--service")
            .arg(std::process::id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.link.put(FAN_STOP, 1);
        if let Some(child) = &mut self.child {
            // The reader also watches this process handle. Do not block SCM
            // indefinitely on a slow hardware operation.
            for _ in 0..50 {
                if !matches!(child.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

#[test]
fn installed_payload_is_fixed_and_idle_poll_never_launches() {
    assert_eq!(FILES[0].0, "VKLight-Fan.exe");
    assert_eq!(FILES.len(), 7);
    for &(name, bytes) in FILES {
        assert!(!name.contains(['/', '\\', ':']));
        assert!(bytes.starts_with(b"MZ"));
    }
    let link = Link::local("FanIdleTest", std::process::id(), true).unwrap();
    let mut worker = Worker::new(link);
    worker.poll_with(|| panic!("no demand"));
    assert!(worker.child.is_none());
    assert_eq!(worker.link.get(FAN_RPM), EMPTY);
    worker.failed(2);
    worker.link.put(FAN_REQUEST, tick());
    worker.poll_with(|| panic!("unsupported motherboard"));
    assert!(worker.child.is_none());
    assert_eq!(worker.link.get(FAN_STATUS), 2);
}

#[test]
fn pause_resume_and_reader_failure() {
    // Only spawn this offline test binary. The service and hardware are never opened.
    const TEST_PID: &str = "VKLIGHT_TEST_FAN_PARENT";
    if let Ok(pid) = std::env::var(TEST_PID) {
        let link = Link::local("FanChildTest", pid.parse().unwrap(), false).unwrap();
        link.put(FAN_RPM, 913);
        let start = Instant::now();
        while link.get(FAN_STOP) == 0 {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        return;
    }
    let pid = std::process::id();
    let link = Link::local("FanChildTest", pid, true).unwrap();
    let mut worker = Worker::new(link);
    for _ in 0..2 {
        worker.link.put(FAN_REQUEST, tick());
        worker.poll_with(|| {
            Command::new(std::env::current_exe()?)
                .args(["--exact", "service_fan::pause_resume_and_reader_failure"])
                .env(TEST_PID, pid.to_string())
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .spawn()
        });
        let started = Instant::now();
        while worker.link.get(FAN_RPM) != 913 {
            assert!(started.elapsed() < Duration::from_secs(4));
            std::thread::sleep(Duration::from_millis(10));
        }
        worker.link.put(FAN_REQUEST, 0);
        worker.poll_with(|| panic!("paused"));
        assert_eq!(worker.link.get(FAN_STOP), 1);
        assert!(worker.child.as_mut().unwrap().wait().unwrap().success());
        worker.poll_with(|| panic!("still paused"));
        assert_eq!(worker.link.get(FAN_RPM), EMPTY);
    }
    worker.link.put(FAN_REQUEST, tick());
    worker.poll_with(|| Err(std::io::ErrorKind::NotFound.into()));
    assert_eq!(worker.link.get(FAN_STATUS), 7);
    worker.poll_with(|| panic!("retry must be delayed"));
}
