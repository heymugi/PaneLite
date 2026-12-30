use crate::{canvas::Canvas, device, protocol::*, skins::*, stats::*};
use anyhow::{Result, ensure};
use std::{
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
type D = Duration;
pub const BEAT: D = D::from_millis(180);
use crate::motion::{FRAME_MS, Motion, SPAN_MS};
#[derive(Default)]
pub struct Measurements {
    pub writes: usize,
    pub beats: Vec<Instant>,
    pub gaps: Vec<f64>,
    pub blocked: bool,
    pub offline: bool,
    pub injected: bool,
    pub recovered: bool,
    pub stalled: Option<(Instant, Instant)>,
}
pub struct State {
    pub visible: bool,
    pub push: bool,
    pub sleeping: bool,
    pub parked: bool,
    pub probing: bool,
    panel: Option<Panel>,
    pub retries: u32,
    pub last_error: String,
    pub last_frame: Option<Instant>,
    pub last_ping: Option<Instant>,
    resume_count: u64,
    pub quit: bool,
    pub interval: u64,
    pub flip: bool,
    pub motion: bool,
    pub color: crate::color::ColorProfile,
    sys_at: Option<Instant>,
    pub theme: Theme,
    pub revision: u64,
    pub epoch: u64,
    pub status: String,
    pub stats: Stats,
    pub history: crate::panorama::History,
    gpu_at: Option<Instant>,
    pub preview: Option<Canvas>,
    pub redraw: u64,
    packet: Vec<u8>,
    version: u64,
    pub drawn: u64,
    pub replaced: u64,
    pub sent: u64,
}
impl State {
    fn active(&self) -> bool {
        !self.sleeping && (self.visible || (self.push && !self.parked))
    }
    pub fn switch(&mut self, on: bool) {
        self.panel = None;
        self.push = on;
        self.parked = false;
        self.probing = false;
        self.retries = 0;
        self.last_frame = None;
        self.last_ping = None;
        if on {
            self.last_error.clear();
        }
        self.epoch += 1;
        self.revision += 1;
        self.version = 0;
        self.status = if on {
            "正在连接 VK03…"
        } else {
            "仅预览"
        }
        .into();
    }
    fn accept_panel(&mut self, epoch: u64, panel: Panel) -> Result<()> {
        ensure!(
            self.epoch == epoch && self.push && !self.sleeping && !self.quit,
            "已停止"
        );
        ensure!(
            *self.panel.get_or_insert(panel) == panel,
            Refused("重连时面板已更换，请重新开始推屏")
        );
        Ok(())
    }
}
pub struct Hub {
    state: Mutex<State>,
    cv: Condvar,
    notify: std::sync::atomic::AtomicUsize,
}
impl Hub {
    pub fn new(theme: Theme, visible: bool) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                visible,
                push: false,
                sleeping: false,
                parked: false,
                probing: false,
                panel: None,
                retries: 0,
                last_error: String::new(),
                last_frame: None,
                last_ping: None,
                resume_count: 0,
                quit: false,
                interval: 1,
                flip: false,
                motion: true,
                color: Default::default(),
                sys_at: None,
                theme,
                revision: 1,
                epoch: 0,
                status: "仅预览".into(),
                stats: Stats::default(),
                history: Default::default(),
                gpu_at: None,
                preview: None,
                redraw: 0,
                packet: vec![],
                version: 0,
                drawn: 0,
                replaced: 0,
                sent: 0,
            }),
            cv: Condvar::new(),
            notify: 0.into(),
        })
    }
    pub fn get(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    pub fn notify_window(&self, h: usize) {
        self.notify.store(h, Ordering::Release);
    }
    pub fn change(&self, f: impl FnOnce(&mut State)) {
        let h = self.notify.load(Ordering::Acquire);
        let mut s = self.get();
        let before = (h != 0).then(|| s.status.clone());
        let prev = s.redraw;
        f(&mut s);
        let changed = before.is_some_and(|t| t != s.status);
        let painted = h != 0 && s.visible && prev != s.redraw;
        drop(s);
        self.cv.notify_all();
        if painted {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    h as _,
                    crate::window::FRAME,
                    0,
                    0,
                );
            }
        }
        if changed {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    h as _,
                    crate::window::STATUS,
                    0,
                    0,
                );
            }
        }
    }
    fn pause(&self, dt: D, while_: impl Fn(&State) -> bool) {
        let _result = self
            .cv
            .wait_timeout_while(self.get(), dt, |s| !s.quit && while_(s))
            .unwrap();
    }
    fn running(&self, e: u64) -> bool {
        let s = self.get();
        !s.quit && !s.sleeping && s.push && s.epoch == e
    }
    pub fn power(&self, sleeping: bool) {
        self.change(|s| {
            if sleeping && s.sleeping {
                return;
            }
            s.sleeping = sleeping;
            s.parked = false;
            s.epoch += 1;
            s.revision += 1;
            s.version = 0;
            s.last_frame = None;
            s.last_ping = None;
            s.stats = Stats::default();
            s.sys_at = None;
            s.gpu_at = None;
            s.history = Default::default();
            s.resume_count += 1;
            s.probing = false;
            if s.push {
                s.status = if sleeping {
                    "休眠中，已暂停推屏"
                } else {
                    "唤醒中，重新连接 VK03…"
                }
                .into();
            }
        });
    }
    pub fn reconnect(&self, manual: bool) {
        self.change(|s| {
            if s.sleeping || s.quit {
                return;
            }
            if s.push && (manual || s.parked) {
                s.epoch += 1;
                s.version = 0;
                s.revision += 1;
                s.parked = false;
                s.last_ping = None;
                s.last_frame = None;
                s.status = "重新连接 VK03…".into();
            } else if !s.push && manual && !s.probing {
                s.probing = true;
                s.status = "正在只读检测…".into();
            }
        })
    }
    fn status(&self, e: u64, text: String) {
        self.change(|s| {
            if s.epoch == e {
                s.status = text
            }
        });
    }
    pub fn start(self: &Arc<Self>, sim: Option<Arc<Mutex<Measurements>>>) -> Vec<JoinHandle<()>> {
        let mut workers = vec![];
        for job in [Self::system, Self::gpu, Self::render] {
            let h = self.clone();
            workers.push(thread::spawn(move || job(&h)));
        }
        let h = self.clone();
        workers.push(thread::spawn(move || h.output(sim)));
        workers
    }
    pub fn stop(&self) {
        self.change(|s| {
            s.quit = true;
            s.push = false;
        });
    }
    fn awake(&self) -> bool {
        let mut s = self.get();
        while !s.quit && !s.active() {
            s = self.cv.wait(s).unwrap();
        }
        !s.quit
    }
    fn sampled(&self) {
        let period = self.get().interval;
        self.pause(D::from_secs(period), |s| s.active() && s.interval == period);
    }
    fn system(&self) {
        let mut cpu = System::default();
        let mut generation = 0;
        while self.awake() {
            let (id, cycle, visible) = {
                let s = self.get();
                (s.theme.id, s.resume_count, s.visible)
            };
            if generation != cycle {
                cpu = System::default();
                generation = cycle;
            }
            let mut data = cpu.read();
            let want_fan = matches!(id, 0 | 1 | 12..=19) || visible;
            data.cooling = crate::external::read(want_fan);
            self.change(|s| {
                if s.sleeping || cycle != s.resume_count {
                    return;
                }
                data.set_gpu(s.stats);
                data.apply_hwinfo_fallback();
                if s.sys_at
                    .is_some_and(|at| at.elapsed() > D::from_secs(2 * s.interval + 2))
                {
                    s.history = Default::default();
                }
                s.history.append(data);
                s.stats = data;
                s.sys_at = Some(Instant::now());
            });
            let interval = self.get().interval;
            self.pause(D::from_secs(interval), |s| {
                s.active() && s.interval == interval && s.theme.id == id && s.resume_count == cycle
            });
        }
    }
    fn gpu(&self) {
        let mut n = None;
        let mut generation = 0;
        while self.awake() {
            let cycle = self.get().resume_count;
            if generation != cycle {
                n = None;
                generation = cycle;
            }
            if n.is_none() {
                n = Nvidia::open().ok();
            }
            let v = n.as_ref().map(Nvidia::read).unwrap_or_default();
            let bad = v == Stats::default();
            if bad {
                n = None;
            }
            self.change(|s| {
                if s.sleeping || cycle != s.resume_count {
                    return;
                }
                s.stats.set_gpu(v);
                s.stats.apply_hwinfo_fallback();
                s.gpu_at = Some(Instant::now());
            });
            if bad {
                self.pause(D::from_secs(10), |s| s.active());
            } else {
                self.sampled();
            }
        }
    }
    fn render(&self) {
        let mut last: Option<(u64, Stats, Time)> = None;
        let mut last_history = crate::panorama::History::default();
        let mut r: Option<Renderer> = None;
        let mut frame = Canvas::frame(0);
        let mut packet = vec![0; LENGTH];
        let mut next = Instant::now();
        while self.awake() {
            let (rev, theme, visible, push, flip, color, stats, period, motion, history) = {
                let s = self.get();
                let stale = D::from_secs(2 * s.interval + 2);
                let mut v = s.stats;
                if s.sys_at.is_none_or(|t| t.elapsed() > stale) {
                    v = Stats::default();
                    v.set_gpu(s.stats);
                }
                if s.gpu_at.is_none_or(|t| t.elapsed() > stale) {
                    v.set_gpu(Stats::default());
                    v.apply_hwinfo_fallback();
                }
                (
                    s.revision,
                    s.theme.clone(),
                    s.visible,
                    s.push && !s.parked,
                    s.flip,
                    s.color,
                    v.shown(s.theme.id),
                    s.interval,
                    s.motion,
                    s.history,
                )
            };
            let now = Instant::now();
            if now < next && last.is_some_and(|(r, _, _)| r == rev) {
                self.pause(next - now, |s| s.revision == rev && s.active());
                continue;
            }
            next = now + D::from_secs(period);
            let time = Time::now();
            let shifted = tracks_history(theme.id) && last_history != history;
            last_history = history;
            let key = (rev, stats, time);
            if last == Some(key) && !shifted {
                continue;
            }
            if r.as_ref().is_none_or(|p| {
                p.theme.id != theme.id || !same_art(&p.theme, &theme) || p.theme.desk != theme.desk
            }) {
                r = Some(Renderer::new(theme.clone()));
            }
            let painter = r.as_mut().unwrap();
            painter.theme = theme;
            painter.history = history;
            let from = last
                .filter(|(id, _, _)| *id == rev)
                .map_or(stats, |(_, s, _)| s);
            let tween = motion
                && (from != stats
                    || shifted && history.moving() && last.is_some_and(|(id, _, _)| id == rev));
            let start = Instant::now();
            // Use elapsed time, not a frame counter. Missed intermediate frames are never replayed.
            loop {
                let elapsed = start.elapsed().as_millis() as u64;
                let done = !tween || elapsed >= SPAN_MS;
                let state = if done {
                    Motion::still(stats)
                } else {
                    Motion::at(from, stats, elapsed)
                };
                if done || elapsed > 0 {
                    painter.animate(&mut frame, state, time);
                    if push {
                        pack_calibrated(frame.bytes(), &mut packet, flip, color);
                    }
                    self.change(|s| {
                        if s.revision != rev || s.quit {
                            return;
                        }
                        s.drawn += 1;
                        if visible && s.visible {
                            let old = s.preview.get_or_insert_with(|| Canvas::frame(0));
                            std::mem::swap(old, &mut frame);
                            s.redraw += 1;
                        }
                        if push && s.push {
                            if s.version != 0 {
                                s.replaced += 1;
                            }
                            if s.packet.is_empty() {
                                s.packet.resize(LENGTH, 0);
                            }
                            std::mem::swap(&mut s.packet, &mut packet);
                            s.version = s.drawn;
                        }
                    });
                }
                if done {
                    break;
                }
                let due =
                    (((start.elapsed().as_millis() as u64 / FRAME_MS) + 1) * FRAME_MS).min(SPAN_MS);
                self.pause(D::from_millis(due).saturating_sub(start.elapsed()), |s| {
                    s.revision == rev && s.active()
                });
                let s = self.get();
                if s.revision != rev || s.quit || !s.active() {
                    break;
                }
            }
            last = Some(key);
        }
    }
    fn output(self: &Arc<Self>, sim: Option<Arc<Mutex<Measurements>>>) {
        loop {
            let epoch = {
                let mut s = self.get();
                while (!s.push && !s.probing || s.sleeping) && !s.quit {
                    s = self.cv.wait(s).unwrap();
                }
                if s.quit {
                    return;
                }
                if s.probing && !s.push {
                    let revision = s.epoch;
                    drop(s);
                    let result = if sim.is_some() {
                        Ok(())
                    } else {
                        device::probe().and_then(|_| device::idle())
                    };
                    self.change(|s| {
                        if s.epoch == revision && !s.push {
                            s.probing = false;
                            match result {
                                Ok(()) => {
                                    s.status = "接口就绪 · 开始推屏时核对面板".into();
                                    s.last_error.clear();
                                }
                                Err(e) => {
                                    s.last_error = e.to_string();
                                    s.status = format!("检测失败 · {e}");
                                }
                            }
                        }
                    });
                    continue;
                }
                s.epoch
            };
            let mut failures = 0u32;
            loop {
                if !self.running(epoch) {
                    break;
                }
                self.pause(D::from_secs(3), |s| s.epoch == epoch && s.version == 0);
                if !self.running(epoch) {
                    break;
                }
                let before = self.get().sent;
                let res = if self.get().version == 0 {
                    Err(anyhow::anyhow!("首帧尚未就绪"))
                } else if let Some(m) = sim.as_ref() {
                    self.session(
                        epoch,
                        |part| {
                            let stall = {
                                let mut m = m.lock().unwrap();
                                if m.offline {
                                    return Ok(-19);
                                }
                                if m.blocked && !m.injected && m.writes == 1 {
                                    m.injected = true;
                                    true
                                } else {
                                    false
                                }
                            };
                            if stall {
                                let start = Instant::now();
                                thread::sleep(D::from_millis(2650));
                                m.lock().unwrap().stalled = Some((start, Instant::now()));
                            }
                            if part.is_empty() {
                                let mut m = m.lock().unwrap();
                                m.writes += 1;
                                if m.blocked && m.writes == 3 {
                                    return Ok(-7);
                                }
                                if m.injected && m.writes > 3 {
                                    m.recovered = true;
                                }
                            }
                            Ok(part.len() as i32)
                        },
                        {
                            let m = m.clone();
                            move |cmd| {
                                if cmd == PING {
                                    let mut z = m.lock().unwrap();
                                    let now = Instant::now();
                                    if let Some(t) = z.beats.last() {
                                        let gap = now.duration_since(*t).as_secs_f64() * 1000.;
                                        z.gaps.push(gap);
                                    }
                                    z.beats.push(now);
                                }
                                Ok(())
                            }
                        },
                        false,
                    )
                } else {
                    device::Bulk::open(
                        || self.running(epoch),
                        |panel| self.get().accept_panel(epoch, panel),
                    )
                    .and_then(|(mut bulk, mut hid)| {
                        self.session(
                            epoch,
                            |p| Ok(bulk.write(p)),
                            move |cmd| hid.feature(cmd).map(|_| ()),
                            true,
                        )
                    })
                };
                match res {
                    Ok(()) => break,
                    Err(err) => {
                        if !self.running(epoch) {
                            break;
                        }
                        // Only identity failures stop the user's request. A disconnected cable
                        // or an occupied interface can become available arbitrarily late.
                        let stop = err.is::<Refused>();
                        if self.get().sent > before {
                            failures = 0;
                        }
                        let delay = retry_delay(failures);
                        failures = failures.saturating_add(1);
                        self.change(|s| {
                            if s.epoch != epoch {
                                return;
                            }
                            s.last_error = err.to_string();
                            if stop {
                                s.switch(false);
                                s.status = format!("已停止 · {err}");
                            } else {
                                s.retries = failures;
                                s.parked = true;
                                s.version = 0;
                                s.revision += 1;
                                s.status = format!("{err} · {} 秒后重试", delay.as_secs());
                            }
                        });
                        if stop {
                            break;
                        }
                        self.pause(delay, |s| s.epoch == epoch);
                        self.change(|s| {
                            if s.epoch == epoch && !s.quit && s.push {
                                s.parked = false;
                                s.version = 0;
                                s.revision += 1;
                                s.status = "重新连接 VK03…".into();
                            }
                        });
                    }
                }
            }
        }
    }
    fn session(
        self: &Arc<Self>,
        epoch: u64,
        mut write: impl FnMut(&[u8]) -> Result<i32>,
        hid: impl FnMut(&[u8]) -> Result<()> + Send + 'static,
        real: bool,
    ) -> Result<()> {
        let mut buf = vec![0; LENGTH];
        let mut last = None;
        let mut check = Instant::now();
        let done = Arc::new(AtomicBool::new(false));
        let mut keep: Option<JoinHandle<Result<()>>> = None;
        let mut control = Some(hid);
        let heartbeat = Arc::new(Mutex::new(Instant::now()));
        let result = (|| -> Result<()> {
            while self.running(epoch) {
                if keep.as_ref().is_some_and(|h| h.is_finished()) {
                    break;
                }
                ensure!(
                    keep.is_none() || heartbeat.lock().unwrap().elapsed() < D::from_millis(1100),
                    "HID 保活超时"
                );
                if real && Instant::now() >= check {
                    device::idle()?;
                    check = Instant::now() + D::from_secs(1);
                }
                {
                    let mut s = self.get();
                    if s.epoch != epoch || s.quit {
                        break;
                    }
                    if s.version != 0 {
                        std::mem::swap(&mut s.packet, &mut buf);
                        s.version = 0;
                    } else if last.is_none_or(|t: Instant| t.elapsed() < D::from_secs(3)) {
                        drop(s);
                        self.pause(D::from_secs(1), |s| s.epoch == epoch && s.version == 0);
                        continue;
                    }
                }
                transfer(&buf, |part| {
                    ensure!(self.running(epoch), "已停止");
                    write(part)
                })?;
                if let Some(mut feature) = control.take() {
                    for c in AFTER {
                        ensure!(self.running(epoch), "已停止");
                        feature(c)?;
                    }
                    let end = done.clone();
                    let h = self.clone();
                    *heartbeat.lock().unwrap() = Instant::now();
                    let beat = heartbeat.clone();
                    keep = Some(thread::spawn(move || {
                        while !end.load(Ordering::Acquire) && h.running(epoch) {
                            let begin = Instant::now();
                            feature(PING)?;
                            let now = Instant::now();
                            *beat.lock().unwrap() = now;
                            let mut s = h.get();
                            if s.epoch == epoch {
                                s.last_ping = Some(now);
                            }
                            drop(s);
                            thread::park_timeout(BEAT.saturating_sub(begin.elapsed()));
                        }
                        Ok(())
                    }));
                    self.status(epoch, "正在推屏".into());
                }
                last = Some(Instant::now());
                let mut state = self.get();
                if state.epoch == epoch {
                    state.sent += 1;
                    state.retries = 0;
                    state.last_frame = last;
                }
            }
            Ok(())
        })();
        done.store(true, Ordering::Release);
        if let Some(h) = keep {
            h.thread().unpark();
            if real && !h.is_finished() {
                use std::os::windows::io::AsRawHandle;
                // 只尝试取消本程序保活线程的同步 I/O。等待旧句柄释放后才允许重连。
                unsafe {
                    windows_sys::Win32::System::IO::CancelSynchronousIo(h.as_raw_handle());
                }
            }
            h.join().map_err(|_| anyhow::anyhow!("保活线程异常"))??;
        }
        result
    }
}
fn retry_delay(failures: u32) -> D {
    D::from_secs([1, 2, 4, 8, 15, 30][failures.min(5) as usize])
}
fn same_art(a: &Theme, b: &Theme) -> bool {
    match (&a.art, &b.art) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod resident_tests {
    use super::*;
    #[test]
    fn bounded_retry_and_stop() {
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6, u32::MAX].map(|i| retry_delay(i).as_secs()),
            [1, 2, 4, 8, 15, 30, 30, 30]
        );
        let h = Hub::new(Theme::default(), false);
        h.change(|s| {
            s.switch(true);
            s.parked = true;
            s.version = 88;
        });
        let epoch = h.get().epoch;
        h.reconnect(false);
        assert!(!h.running(epoch));
        {
            let s = h.get();
            assert!(s.active() && s.push && !s.parked && s.version == 0);
        }
        h.power(true);
        assert!(!h.get().active());
        h.change(|s| s.switch(false));
        h.power(false);
        h.reconnect(false);
        let s = h.get();
        assert!(!s.push && !s.active() && !s.probing);
    }
    #[test]
    fn reconnection_cannot_change_panel_until_user_restarts() {
        let panel = |digit| {
            let mut record = *b"\x5a\xa5\x1aMCVKC030360*0960S000000001\0\0\0";
            record[28] = digit;
            identify(|cmd| {
                let i = (cmd[3] - 0xe0) as usize;
                Ok(record[i..i + 8].try_into()?)
            })
            .unwrap()
        };
        let h = Hub::new(Theme::default(), false);
        h.change(|s| {
            s.switch(true);
            s.accept_panel(s.epoch, panel(b'1')).unwrap();
        });
        h.power(true);
        h.power(false);
        h.change(|s| {
            s.accept_panel(s.epoch, panel(b'1')).unwrap();
            assert!(
                s.accept_panel(s.epoch, panel(b'2'))
                    .is_err_and(|e| e.is::<Refused>())
            );
            s.switch(false);
            s.switch(true);
            s.accept_panel(s.epoch, panel(b'2')).unwrap();
        });
    }
    #[test]
    fn passive_probe_is_not_a_session() {
        let h = Hub::new(Theme::default(), false);
        h.reconnect(true);
        let s = h.get();
        assert!(s.probing && !s.push && !s.active());
    }
    #[test]
    fn match_only_this_hid() {
        let m = |s: &str| device::matches_hid(&s.encode_utf16().collect::<Vec<_>>());
        assert!(m("HID#VID_345F&PID_9132&MI_00#"));
        assert!(!m("HID#VID_345F&PID_9132&MI_03#"));
        assert!(!m("HID#VID_345F&PID_9133&MI_00#"));
    }
}
