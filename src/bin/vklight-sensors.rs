#![windows_subsystem = "windows"]
// Only this helper requests elevated access. It loads a pinned, signed Intel sensor module
// through the installed PawnIOLib, never installs a driver or accepts a register from IPC.
#[path = "../sensor_host.rs"]
mod sensor_host;
#[path = "../service_fan.rs"]
mod service_fan;
#[path = "../thermal_link.rs"]
mod thermal_link;
use libloading::Library;
use std::{ptr::null_mut, sync::atomic::Ordering::SeqCst, time::Instant};
use thermal_link::*;
use windows_sys::Win32::{Foundation::*, System::Threading::*};

type Exec = unsafe extern "system" fn(
    HANDLE,
    *const u8,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
struct Intel {
    _lib: Library,
    h: HANDLE,
    exec: Exec,
    close: unsafe extern "system" fn(HANDLE) -> i32,
    target: u32,
    unit: Option<f64>,
}
impl Drop for Intel {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.h);
        }
    }
}
impl Intel {
    fn new() -> Result<Self, u32> {
        unsafe {
            if !intel_cpu() {
                return Err(1);
            }
            use libloading::os::windows::{
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
                Library as WinLibrary,
            };
            let lib: Library = WinLibrary::load_with_flags(
                pawnio().map_err(|_| 2u32)?,
                LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
            )
            .map_err(|_| 2u32)?
            .into();
            let open = *lib
                .get::<unsafe extern "system" fn(*mut HANDLE) -> i32>(b"pawnio_open")
                .map_err(|_| 2u32)?;
            let load = *lib
                .get::<unsafe extern "system" fn(HANDLE, *const u8, usize) -> i32>(b"pawnio_load")
                .map_err(|_| 2u32)?;
            let exec = *lib.get::<Exec>(b"pawnio_execute").map_err(|_| 2u32)?;
            let close = *lib.get(b"pawnio_close").map_err(|_| 2u32)?;
            let mut h = null_mut();
            if open(&mut h) < 0 || h.is_null() {
                return Err(3);
            }
            let mut dev = Self {
                _lib: lib,
                h,
                exec,
                close,
                target: 0,
                unit: None,
            };
            let blob = include_bytes!("../../third-party/pawnio/IntelMSR.bin");
            if load(h, blob.as_ptr(), blob.len()) < 0 {
                return Err(4);
            }
            dev.target = ((dev.read(0x1a2).ok_or(5u32)? >> 16) & 255) as u32;
            if !(65..=125).contains(&dev.target) {
                return Err(5);
            }
            dev.unit = dev
                .read(0x606)
                .map(|v| 1. / (1u64 << ((v >> 8) & 31)) as f64);
            Ok(dev)
        }
    }
    fn read(&self, reg: u64) -> Option<u64> {
        let mut output = 0;
        let mut count = 0;
        let rc = unsafe {
            (self.exec)(
                self.h,
                c"ioctl_read_msr".as_ptr().cast(),
                &reg,
                1,
                &mut output,
                1,
                &mut count,
            )
        };
        (rc >= 0 && count == 1).then_some(output)
    }
    fn temp(&self, raw: u64) -> Option<u32> {
        self.target
            .checked_sub(((raw >> 16) & 127) as u32)
            .filter(|t| *t > 0)
    }
    fn cores(&self) -> [u32; 2] {
        let mut hot = [EMPTY; 2];
        unsafe {
            let thread = GetCurrentThread();
            let mut mask = 0;
            let mut system = 0;
            if GetProcessAffinityMask(GetCurrentProcess(), &mut mask, &mut system) == 0 {
                return hot;
            }
            for i in 0..64 {
                let bit = 1usize << i;
                if mask & bit == 0 {
                    continue;
                }
                let old = SetThreadAffinityMask(thread, bit);
                if old == 0 {
                    continue;
                }
                let kind = std::arch::x86_64::__cpuid(0x1a).eax >> 24;
                let v = self.read(0x19c);
                SetThreadAffinityMask(thread, old);
                if let Some(t) = v.filter(|n| n & (1 << 31) != 0).and_then(|x| self.temp(x)) {
                    let j = usize::from(kind == 0x20);
                    if hot[j] == EMPTY || t > hot[j] {
                        hot[j] = t;
                    }
                }
            }
        }
        hot
    }
}
fn run(
    link: &Link,
    parent: Option<HANDLE>,
    mut fan: Option<service_fan::Worker>,
) -> Result<(), u32> {
    let mut last_request = Instant::now();
    let dev = Intel::new()?;
    let mut energy: Option<(Instant, Option<u64>, Option<u64>)> = None;
    while !sensor_host::stopping() {
        if let Some(worker) = &mut fan {
            worker.poll();
        }
        if link.fresh(0) {
            last_request = Instant::now();
            let now = Instant::now();
            let pkg = dev.read(0x611);
            let cores = dev.read(0x639);
            let watts = |val: Option<u64>, last: Option<u64>, dt: f64| -> Option<u32> {
                let w = (val? as u32).wrapping_sub(last? as u32) as f64 * dev.unit? / dt;
                (w.is_finite() && (0.25..=4.).contains(&dt) && (0.0..=600.).contains(&w))
                    .then(|| w.round() as u32)
            };
            let mut row = [EMPTY; LEN];
            let raw = dev.read(0x1b1);
            if let Some(v) = raw {
                row[0] = dev.temp(v).unwrap_or(EMPTY);
                row[6] = (v & 1) as u32;
            }
            if let Some((ts, p, c)) = energy {
                let dt = now.duration_since(ts).as_secs_f64();
                row[1] = watts(pkg, p, dt).unwrap_or(EMPTY);
                row[2] = watts(cores, c, dt).unwrap_or(EMPTY);
            }
            energy = Some((now, pkg, cores));
            let [p, e] = dev.cores();
            row[3] = p;
            row[4] = e;
            row[5] = dev.target;
            row[7] = dev
                .read(0x198)
                .map(|v| (((v >> 32) & 0xffff) * 1000 / 8192) as u32)
                .filter(|v| (350..=1750).contains(v))
                .unwrap_or(EMPTY);
            let seq = link.get(1).wrapping_add(2) & !1;
            link.put(1, seq | 1);
            for (i, v) in row.into_iter().enumerate() {
                link.put(i + 4, v);
            }
            link.put(2, tick());
            let status = if row[0] == EMPTY {
                6
            } else if parent.is_none() && fan.is_none() {
                FAN_CHANNEL_FAILED
            } else {
                0
            };
            link.put(3, status);
            link.word(1).store(seq, SeqCst);
        } else {
            energy = None;
        }
        if let Some(h) = parent {
            if unsafe { WaitForSingleObject(h, 1000) } != WAIT_TIMEOUT {
                break;
            }
        } else {
            if last_request.elapsed().as_secs() >= 15 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    Ok(())
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if let Some(mode) = args.get(1).and_then(|x| x.to_str()) {
        let rc = match mode {
            "--install-service" if args.len() == 2 => sensor_host::install(),
            "--upgrade-service" if args.len() == 2 => sensor_host::upgrade(),
            "--remove-service" if args.len() == 2 => sensor_host::remove(),
            "--serve" if args.len() == 3 => sensor_host::dispatch(),
            _ => return single(),
        };
        if let Err(code) = rc {
            std::process::exit(code as i32);
        }
    }
}
fn single() {
    let Some(pid) = std::env::args().nth(1).and_then(|s| s.parse::<u32>().ok()) else {
        return;
    };
    let Ok(link) = Link::open(pid, false) else {
        return;
    };
    let h = unsafe { OpenProcess(SYNCHRONIZE_ACCESS, 0, pid) };
    if h.is_null() {
        link.put(3, 7);
        return;
    }
    if let Err(err) = run(&link, Some(h), None) {
        link.put(3, err);
    }
    unsafe {
        CloseHandle(h);
    }
}
const SYNCHRONIZE_ACCESS: u32 = 0x00100000;
