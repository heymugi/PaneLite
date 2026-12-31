//! The physical digitizer and the desktop test surface share this gesture machine.
use crate::{
    audio::{self, Levels, Request},
    editor::*,
    touch_hid::{Event, Reader, Sample},
};
use anyhow::Result;
use std::{
    sync::mpsc::TryRecvError,
    thread::JoinHandle,
    time::{Duration as D, Instant},
};

pub type Point = (i32, i32);
pub const TARGETS: [Point; 2] = [(128, 72), (832, 72)];
pub const POWER: [&str; 3] = ["睡眠", "重启", "关机"];
pub const IDLE: D = D::from_secs(10);
const HOLD: D = D::from_millis(1500);
const COUNT: D = D::from_secs(5);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Theme,
    Calibrate(usize),
    Controls,
    Power,
    Hold(usize),
    Countdown(usize),
    Done(usize),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlay {
    pub page: Page,
    pub levels: Levels,
    pub percent: u8,
    pub light: Option<u8>,
    pub audio_error: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Volume,
    Brightness,
    Speaker,
    Mic,
    Power,
    Choice(usize),
    Cancel,
    Confirm,
}
fn hit(page: Page, (x, y): Point) -> Option<Key> {
    match page {
        Page::Controls => match (x, y) {
            (24..=546, 82..=154) => Some(Key::Volume),
            (24..=546, 244..=316) => Some(Key::Brightness),
            (570..=744, 20..=180) => Some(Key::Speaker),
            (762..=936, 20..=180) => Some(Key::Mic),
            (570..=936, 196..=316) => Some(Key::Power),
            _ => None,
        },
        Page::Power
            if (64..=288).contains(&y) && (24..=935).contains(&x) && (x - 24) % 308 < 296 =>
        {
            Some(Key::Choice(((x - 24) / 308) as usize))
        }
        Page::Hold(_) if (180..=288).contains(&y) && (484..=842).contains(&x) => Some(Key::Confirm),
        Page::Hold(_) if (180..=288).contains(&y) && (118..=460).contains(&x) => Some(Key::Cancel),
        Page::Countdown(_) if (180..=288).contains(&y) && (250..=710).contains(&x) => {
            Some(Key::Cancel)
        }
        _ => None,
    }
}

// Map either physical axis and either sign to landscape, storing the unflipped orientation.
fn orient((x, y): Point, code: u8, flip: bool) -> Point {
    let (a, b) = if code & 1 != 0 { (y, x) } else { (x, y) };
    let axis = |v, bit, n| {
        ((if (code & bit != 0) ^ flip {
            4096 - v
        } else {
            v
        }) * n
            + 2048)
            / 4096
    };
    (axis(a, 2, 959), axis(b, 4, 359))
}
fn calibration(a: Point, b: Point, flip: bool) -> Option<u8> {
    (0..8).find(|&code| {
        [a, b].into_iter().zip(TARGETS).all(|(pt, (x, y))| {
            let (u, v) = orient(pt, code, flip);
            (x - u).abs() < 110 && (y - v).abs() < 62
        })
    })
}

#[derive(Clone, Copy)]
struct Drag {
    id: u32,
    start: Point,
    last: Point,
    since: Instant,
    key: Option<Key>,
    moved: bool,
    left: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    Step(bool),
    Save,
    Light(u8),
    Sound(Request),
}
#[derive(Default)]
struct Gestures {
    overlay: Overlay,
    orientation: Option<u8>,
    first: Option<Point>,
    drag: Option<Drag>,
    blocked: bool,
    since: Option<Instant>,
}
impl Gestures {
    fn page(&mut self, page: Page, now: Instant) {
        self.abort();
        self.overlay.page = page;
        self.since = Some(now);
        self.first = None;
        self.overlay.percent = if matches!(page, Page::Countdown(_)) {
            5
        } else {
            0
        };
    }
    fn abort(&mut self) {
        self.drag = None;
        self.overlay.light = None;
        if matches!(self.overlay.page, Page::Hold(_)) {
            self.overlay.percent = 0
        }
    }
    fn update(&mut self, now: Instant) {
        let Some(since) = self.since else { return };
        let elapsed = now.saturating_duration_since(since);
        match self.overlay.page {
            Page::Countdown(i) => {
                if elapsed >= COUNT {
                    self.page(Page::Done(i), now)
                } else {
                    self.overlay.percent = 5 - elapsed.as_secs() as u8
                }
            }
            Page::Done(_) if elapsed >= D::from_millis(1700) => self.page(Page::Controls, now),
            Page::Theme | Page::Calibrate(_) => {}
            _ if elapsed >= IDLE && self.drag.is_none() => self.page(Page::Theme, now),
            _ => {}
        }
        if let Some(d) = self.drag {
            let held = now.saturating_duration_since(d.since);
            if held >= IDLE {
                self.abort();
                self.blocked = true
            } else if d.key == Some(Key::Confirm) && !d.left {
                self.overlay.percent = (held.as_millis() * 100 / HOLD.as_millis()).min(100) as u8;
            }
        }
    }
    fn sample(
        &mut self,
        sample: Sample,
        physical: bool,
        flip: bool,
        now: Instant,
    ) -> Option<Effect> {
        let page = self.overlay.page;
        let calibrating = matches!(page, Page::Calibrate(_));
        if calibrating && !physical {
            return None;
        }
        if sample == Sample::Reject {
            self.abort();
            self.blocked = true;
            return None;
        }
        if self.blocked {
            if sample == Sample::Up {
                self.blocked = false
            }
            return None;
        }
        if sample == Sample::Up && self.drag.is_none() {
            return None;
        }
        self.since = if matches!(page, Page::Countdown(_) | Page::Done(_)) {
            self.since
        } else {
            Some(now)
        };
        if let Sample::Finger(id, x, y) = sample {
            let point = if physical && !calibrating {
                orient((x, y), self.orientation?, flip)
            } else {
                (x, y)
            };
            let d = self.drag.get_or_insert_with(|| Drag {
                id,
                start: point,
                last: point,
                since: now,
                key: hit(page, point),
                moved: false,
                left: false,
            });
            if d.id != id {
                self.abort();
                self.blocked = true;
                return None;
            }
            d.last = point;
            let dx = (point.0 - d.start.0).abs();
            let dy = (point.1 - d.start.1).abs();
            d.moved |= dx.max(dy) > if calibrating { 230 } else { 20 };
            d.left |= d.key != hit(page, point);
            if dy < 46 && dx > 10 {
                let pct = level(point.0);
                match d.key {
                    Some(Key::Volume) if self.overlay.levels.volume.is_some() => {
                        self.overlay.levels.volume = Some(pct)
                    }
                    Some(Key::Brightness) => self.overlay.light = Some(brightness(pct)),
                    _ => {}
                }
            }
            return None;
        }
        let d = self.drag.take()?;
        self.abort();
        let dt = now.saturating_duration_since(d.since);
        let (dx, dy) = (d.last.0 - d.start.0, d.last.1 - d.start.1);
        if calibrating {
            if d.moved {
                return None;
            }
            if let Some(a) = self.first {
                if let Some(code) = calibration(a, d.last, flip) {
                    self.orientation = Some(code);
                    self.page(Page::Theme, now);
                    return Some(Effect::Save);
                }
                self.page(Page::Calibrate(0), now);
            } else {
                self.page(Page::Calibrate(1), now);
                self.first = Some(d.last);
            }
            return None;
        }
        if dt <= D::from_millis(1400) {
            if page == Page::Theme && dx.abs() >= 115 && dx.abs() * 2 > dy.abs() * 3 {
                return Some(Effect::Step(dx < 0));
            }
            if dy.abs() >= 72 && dy.abs() * 2 > dx.abs() * 3 {
                if dy < 0 && page == Page::Theme {
                    self.page(Page::Controls, now)
                }
                if dy > 0 {
                    self.page(
                        match page {
                            Page::Power => Page::Controls,
                            Page::Countdown(_) | Page::Hold(_) => Page::Power,
                            _ => Page::Theme,
                        },
                        now,
                    )
                }
                return None;
            }
        }
        let key = d.key?;
        if key == Key::Confirm {
            if let Page::Hold(i) = page
                && !d.left
                && dt >= HOLD
                && dt < IDLE
            {
                self.page(Page::Countdown(i), now)
            }
        } else if matches!(key, Key::Volume | Key::Brightness) {
            if dy.abs() > 46 || !(0..960).contains(&d.last.0) {
                return None;
            }
            let pct = level(d.last.0);
            if key == Key::Brightness {
                return Some(Effect::Light(brightness(pct)));
            }
            if self.overlay.levels.volume.is_some() {
                return Some(Effect::Sound(Request::Volume(pct)));
            }
        } else if !d.moved && !d.left && dt < D::from_millis(900) {
            match key {
                Key::Speaker if self.overlay.levels.speaker.is_some() => {
                    return Some(Effect::Sound(Request::Speaker));
                }
                Key::Mic if self.overlay.levels.mic.is_some() => {
                    return Some(Effect::Sound(Request::Microphone));
                }
                Key::Power => self.page(Page::Power, now),
                Key::Choice(i) => self.page(Page::Hold(i), now),
                Key::Cancel => self.page(Page::Controls, now),
                _ => {}
            }
        }
        None
    }
}
fn level(x: i32) -> u8 {
    (((x - 62).clamp(0, 446) * 100 + 223) / 446) as u8
}
fn brightness(pct: u8) -> u8 {
    40 + 20 * ((pct as u16 * 3 + 50) / 100) as u8
}

#[derive(Default)]
pub struct Controller {
    g: Gestures,
    pub enabled: bool,
    pub status: String,
    pub reports: u64,
    pub mouse: bool,
    pub reader: Option<Reader>,
    pub ready: bool,
    audio: Option<JoinHandle<Result<Levels>>>,
    pending: Option<Request>,
    refresh: Option<Instant>,
    failed: Option<u64>,
    flip: bool,
}
impl Controller {
    pub fn orientation(&self) -> Option<u8> {
        self.g.orientation
    }
    pub fn restore(&mut self, value: Option<u64>) {
        self.g.orientation = value.filter(|v| *v < 8).map(|v| v as u8)
    }
    pub fn page(&self) -> Page {
        self.g.overlay.page
    }
    pub fn timer(&self) -> bool {
        self.enabled || self.page() != Page::Theme || self.audio.is_some() || self.pending.is_some()
    }
    fn sound(&mut self, request: Request) {
        if self.audio.is_some() {
            self.pending = Some(request);
            return;
        }
        self.refresh = Some(Instant::now());
        self.audio = Some(std::thread::spawn(move || audio::apply(request)));
    }
    fn poll_audio(&mut self) {
        if self.audio.as_ref().is_some_and(|j| j.is_finished()) {
            let result = self
                .audio
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("音频线程退出")));
            self.g.overlay.audio_error = result.is_err();
            if self.g.drag.is_none() {
                self.g.overlay.levels = result.unwrap_or_default();
            }
            if let Some(command) = self.pending.take() {
                self.sound(command)
            }
        }
        if self.page() == Page::Controls
            && self.audio.is_none()
            && self.g.drag.is_none()
            && self.refresh.is_none_or(|t| t.elapsed() >= D::from_secs(1))
        {
            self.sound(Request::Read);
        }
    }
    fn detach(&mut self) {
        self.reader = None;
        self.ready = false;
        self.pending = None;
        self.g.page(Page::Theme, Instant::now());
        self.g.blocked = false;
        self.mouse = false;
    }
}

impl Editor {
    pub fn overlay_sync(&mut self) {
        let overlay = self.touch.g.overlay;
        if self.hub.get().overlay != overlay {
            self.hub.change(|s| {
                s.overlay = overlay;
                s.revision += 1;
            });
            self.dirty = true;
        }
    }
    pub fn touch_action(&mut self, a: Action) {
        let t = &mut self.touch;
        match a {
            TouchOn => {
                t.enabled = !t.enabled;
                t.failed = None;
                t.detach();
                t.status.clear();
                t.reports = 0;
            }
            Calibrate => {
                if !t.ready || t.reports == 0 {
                    t.detach();
                    t.failed = None;
                    t.status.clear();
                } else {
                    t.g.page(Page::Calibrate(0), Instant::now());
                }
                t.g.blocked = false;
            }
            TouchBack => {
                t.g.page(Page::Theme, Instant::now());
            }
            TouchControls => {
                t.g.page(Page::Controls, Instant::now());
                t.refresh = None;
            }
            _ => {}
        }
        self.overlay_sync();
    }
    pub fn touch_input(&mut self, sample: Sample, physical: bool, now: Instant) {
        if !physical && matches!(self.touch.page(), Page::Calibrate(_)) {
            self.note = "请点机箱副屏上的绿点。要用鼠标试手势，可点「回到主题」。".into();
            self.dirty = true;
            return;
        }
        if physical
            && matches!(sample, Sample::Finger(..))
            && self.touch.orientation().is_none()
            && !matches!(self.touch.page(), Page::Calibrate(_))
        {
            self.touch.g.page(Page::Calibrate(0), now);
            self.touch.g.blocked = true;
            self.note.clear();
        }
        let flip = self.hub.get().flip;
        let effect = self.touch.g.sample(sample, physical, flip, now);
        let result = match effect {
            Some(Effect::Step(next)) => self.swipe_theme(next),
            Some(Effect::Save) => self.save(),
            Some(Effect::Light(n)) => self.select_output(Light, n),
            Some(Effect::Sound(cmd)) => {
                self.touch.sound(cmd);
                Ok(())
            }
            None => Ok(()),
        };
        if let Err(err) = result {
            self.note = format!("触控设置失败 · {err}");
            self.dirty = true;
        }
        self.overlay_sync();
    }
    pub fn touch_tick(&mut self, hwnd: usize) {
        let (session, flip) = {
            let s = self.hub.get();
            (s.touch_session(), s.flip)
        };
        let t = &mut self.touch;
        if t.reader
            .as_ref()
            .is_some_and(|r| Some(r.session) != session || t.flip != flip)
        {
            t.detach();
            t.status.clear();
            self.dirty = true;
        }
        if t.enabled
            && let Some(id) = session
            && t.reader.is_none()
            && t.failed != Some(id)
        {
            t.flip = flip;
            t.status = "正在打开触控接口…".into();
            match Reader::start(id, hwnd) {
                Ok(r) => t.reader = Some(r),
                Err(e) => {
                    t.failed = Some(id);
                    t.status = e.to_string()
                }
            }
            self.dirty = true;
        }
        while let Some(r) = self.touch.reader.as_ref() {
            let ev = match r.rx.try_recv() {
                Ok(ev) => ev,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    Event::Failed("触控读取已中断，请关闭再开启触控".into())
                }
            };
            if self.hub.get().touch_session() != Some(r.session) {
                self.touch.detach();
                break;
            }
            match ev {
                Event::Ready => {
                    self.touch.status = "已打开接口 · 等待首次实体点按".into();
                    self.touch.reports = 0;
                    self.touch.ready = true;
                    self.touch.g.blocked = false;
                    self.touch.g.page(
                        if self.touch.orientation().is_none() {
                            Page::Calibrate(0)
                        } else {
                            Page::Theme
                        },
                        Instant::now(),
                    );
                    self.dirty = true;
                }
                Event::Failed(err) => {
                    self.touch.failed = Some(r.session);
                    self.touch.status = err;
                    self.touch.detach();
                    self.dirty = true;
                    break;
                }
                Event::Data(at, sample) => {
                    if let Sample::Finger(..) = sample {
                        if self.touch.reports == 0 {
                            self.touch.status = "触点正常 · 374A:A401".into();
                            self.note.clear();
                            self.dirty = true;
                        }
                        self.touch.reports += 1;
                    }
                    if self.touch.mouse {
                        continue;
                    }
                    if at.elapsed() > D::from_millis(450) {
                        self.touch.g.abort();
                        self.touch.g.blocked = sample != Sample::Up;
                        continue;
                    }
                    self.touch_input(sample, true, at);
                    if sample == Sample::Up {
                        self.dirty = true
                    }
                }
            }
        }
        if matches!(self.touch.page(), Page::Calibrate(_))
            && self
                .touch
                .g
                .since
                .is_some_and(|t| t.elapsed() >= D::from_secs(10))
            && self.touch.g.drag.is_none()
        {
            self.touch.g.page(Page::Theme, Instant::now());
            self.touch.status = if self.touch.reports == 0 {
                "未收到触点 · 已退出校准，可重新连接触控"
            } else {
                "校准超时 · 可重新校准"
            }
            .into();
            self.note.clear();
            self.dirty = true;
        }
        self.touch.g.update(Instant::now());
        self.touch.poll_audio();
        self.overlay_sync();
    }
    pub fn cancel_touch(&mut self) {
        self.touch.detach();
        self.touch.status.clear();
        self.overlay_sync();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stroke(g: &mut Gestures, a: Point, b: Point, dt: u64) -> Option<Effect> {
        let now = Instant::now();
        for (x, y) in [a, b] {
            assert_eq!(g.sample(Sample::Finger(1, x, y), false, false, now), None);
        }
        g.sample(Sample::Up, false, false, now + D::from_millis(dt))
    }
    #[test]
    fn physical_calibration_and_flip() {
        for code in 0..8 {
            for flip in [true, false] {
                let raw = |(x, y): Point| {
                    let inv = |v, bit, max| {
                        let q = v * 4096 / max;
                        if (code & bit != 0) ^ flip {
                            4096 - q
                        } else {
                            q
                        }
                    };
                    let a = inv(x, 2, 959);
                    let b = inv(y, 4, 359);
                    if code & 1 != 0 { (b, a) } else { (a, b) }
                };
                let now = Instant::now();
                let mut g = Gestures::default();
                g.page(Page::Calibrate(0), now);
                for (i, pt) in TARGETS.into_iter().enumerate() {
                    let (x, y) = raw(pt);
                    g.sample(Sample::Finger(8, x, y), true, flip, now);
                    let result = g.sample(Sample::Up, true, flip, now);
                    assert_eq!(result, (i == 1).then_some(Effect::Save));
                }
                assert_eq!(g.orientation, Some(code));
                for pt in [(850, 159), (130, 160)] {
                    let (x, y) = raw(pt);
                    g.sample(Sample::Finger(3, x, y), true, flip, now);
                }
                assert_eq!(
                    g.sample(Sample::Up, true, flip, now),
                    Some(Effect::Step(true))
                );
                assert_eq!(orient(raw((120, 80)), code, !flip), (839, 279));
            }
        }
        assert_eq!(calibration((2000, 2000), (2000, 2000), false), None);
    }
    #[test]
    fn swipe_slider_and_return() {
        let mut g = Gestures::default();
        assert_eq!(
            stroke(&mut g, (450, 162), (810, 145), 120),
            Some(Effect::Step(false))
        );
        assert_eq!(stroke(&mut g, (120, 220), (140, 222), 60), None);
        assert_eq!(stroke(&mut g, (50, 80), (250, 280), 220), None);
        assert_eq!(stroke(&mut g, (734, 302), (734, 120), 140), None);
        assert_eq!(g.overlay.page, Page::Controls);
        g.overlay.levels.volume = Some(80);
        assert_eq!(
            stroke(&mut g, (460, 114), (285, 109), 200),
            Some(Effect::Sound(Request::Volume(50)))
        );
        assert_eq!(
            stroke(&mut g, (320, 285), (62, 278), 280),
            Some(Effect::Light(40))
        );
        assert_eq!(stroke(&mut g, (829, 70), (829, 70), 80), None);
        assert_eq!(stroke(&mut g, (410, 98), (414, 260), 140), None);
        assert_eq!(g.overlay.page, Page::Theme);
        g.page(Page::Controls, Instant::now());
        g.update(Instant::now() + IDLE);
        assert_eq!(g.overlay.page, Page::Theme);
    }
    #[test]
    fn reject_multitouch_and_contact_changes() {
        for end in [Sample::Reject, Sample::Finger(4, 240, 180)] {
            let mut g = Gestures::default();
            for s in [
                Sample::Finger(1, 820, 180),
                end,
                Sample::Finger(1, 220, 180),
                Sample::Up,
            ] {
                assert_eq!(g.sample(s, false, false, Instant::now()), None);
            }
            assert_eq!(
                stroke(&mut g, (520, 185), (250, 185), 500),
                Some(Effect::Step(true))
            );
        }
    }
    #[test]
    fn power_is_a_cancellable_rehearsal() {
        let mut g = Gestures::default();
        g.page(Page::Controls, Instant::now());
        for (x, y) in [(763, 235), (810, 150)] {
            assert_eq!(stroke(&mut g, (x, y), (x, y), 100), None);
        }
        assert_eq!(g.overlay.page, Page::Hold(2));
        for (b, dt) in [((600, 230), 1499), ((370, 250), 2100)] {
            assert_eq!(stroke(&mut g, (600, 230), b, dt), None);
            assert_eq!(g.overlay.page, Page::Hold(2));
        }
        assert_eq!(stroke(&mut g, (602, 230), (601, 229), 1500), None);
        assert_eq!(g.overlay.page, Page::Countdown(2));
        assert_eq!(stroke(&mut g, (408, 240), (410, 242), 100), None);
        assert_eq!(g.overlay.page, Page::Controls);
        let now = Instant::now();
        g.page(Page::Countdown(2), now);
        g.update(now + COUNT);
        assert_eq!(g.overlay.page, Page::Done(2));
    }
    #[test]
    fn swipe_keeps_the_desktop_on_its_current_page() -> Result<()> {
        let mut e = Editor::new();
        e.view = View::Touch;
        let first = e.current_theme_name();
        for i in 0..crate::skins::THEMES.len() {
            e.swipe_theme(true)?;
            assert_eq!(e.view, View::Touch);
            if i == 0 {
                assert_ne!(e.current_theme_name(), first)
            }
        }
        assert_eq!(first, e.current_theme_name());
        Ok(())
    }
}
