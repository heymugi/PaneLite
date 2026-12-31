use crate::{
    canvas::*,
    engine::*,
    import,
    layout::{HEIGHT, Layout, WIDTH},
    panorama::{self, Desk, FIRST},
    skins::*,
    stats::*,
    ui_kit::*,
};
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{fs, path::PathBuf, sync::Arc};

pub const RATES: &[u8] = &[1, 2, 5];
pub const LIGHTS: &[u8] = &[100, 80, 60, 40];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Touch,
    Home,
    Devices,
    Gallery,
    Resident,
    Temperature,
    Color,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    TouchPage,
    TouchOn,
    TouchControls,
    TouchBack,
    ImportClip,
    Accents,
    TimeMode,
    Calibrate,
    Home,
    Devices,
    OpenDevice,
    ToggleUiMode,
    Settings,
    Login,
    Auto,
    Silent,
    CloseTray,
    Manage,
    Check,
    Push,
    File,
    Shade,
    Blur,
    ClearWall,
    Sensors,
    RunOnce,
    FanSession,
    SensorDetails,
    Smooth,
    Rate,
    Light,
    Flip,
    Color,
    ColorPreset(usize),
    ColorStep(u8, bool),
    ColorRange,
    ColorReset,
    Tray,
    Pick(usize),
}
pub use Action::*;
pub type Button = (Action, i32, i32, i32, i32);

const SHARED: [Button; 13] = [
    (TouchPage, 12, 65, 188, 32),
    (Home, 12, 106, 188, 32),
    (Devices, 12, 140, 188, 32),
    (Settings, 12, 194, 188, 34),
    (Sensors, 12, 230, 188, 34),
    (Smooth, 12, 304, 188, 38),
    (Rate, 12, 344, 188, 38),
    (Light, 12, 384, 188, 38),
    (Flip, 12, 424, 188, 38),
    (Color, 12, 464, 188, 38),
    (Push, 24, 598, 164, 38),
    (ToggleUiMode, 962, 12, 76, 30),
    (Tray, 1046, 12, 100, 30),
];

// 设备主题页顶栏工具（面包屑返回设备管理 + 一屏总览壁纸控制）
const GALLERY_TOOLS: [Button; 5] = [
    (Devices, 234, 12, 102, 30),
    (File, 606, 12, 82, 30),
    (Shade, 694, 12, 86, 30),
    (Blur, 786, 12, 76, 30),
    (ClearWall, 868, 12, 82, 30),
];

pub fn logo(b: &mut Canvas, x: i32, y: i32) {
    b.rounded(x, y, 38, 38, 10, ACCENT);
    for (dx, dy, w, h) in [(8, 12, 5, 14), (16, 8, 5, 22), (24, 14, 5, 10)] {
        b.rounded(x + dx, y + dy, w, h, 2, 0x111316);
    }
}

#[cfg(test)]
fn prefs() -> Result<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tmp/tests/checks");
    Ok(dir.join(format!(
        "layout-{}-{:?}.json",
        std::process::id(),
        std::thread::current().id()
    )))
}
#[cfg(not(test))]
fn prefs() -> Result<PathBuf> {
    Ok(crate::resident::home()?.join("preferences-touch-beta.json"))
}

// 1.3 through 1.7 wrote the same file. Removed overview palettes (8/10/11) migrate cleanly to 9.
fn restore_id(theme: usize, palette: usize, legacy: bool, v12: bool) -> Result<(usize, bool)> {
    if theme == 2 {
        return Ok((0, true));
    }
    // A retired layout needs review before automatic streaming can resume.
    if theme == 3 {
        return Ok((FIRST, true));
    }
    if matches!(theme, 8 | 10 | 11) && !legacy {
        return Ok((FIRST, true));
    }
    if !legacy {
        ensure!(
            THEMES.iter().any(|&(id, _)| id == style_id(theme)),
            "无效主题"
        );
        return Ok((theme, false));
    }
    ensure!(
        theme < 20 && (8..=12).contains(&palette),
        "旧版主题或配色无效"
    );
    let old = v12 || palette == 12 || (theme == 8 && palette != 8);
    let review = !old && palette != 8 && (9..=14).contains(&theme) && theme != 12;
    let (mapped, need_review) = match theme {
        4..=7 => (FIRST, true),
        8 if old => (FIRST, true),
        9..=14 if old => (theme - 1, false),
        _ => (theme, review),
    };
    if matches!(mapped, 8 | 10 | 11) {
        Ok((FIRST, true))
    } else {
        Ok((mapped, need_review))
    }
}

struct Wallpaper {
    path: PathBuf,
    art: Arc<Canvas>,
    clip: Option<Arc<crate::clip::Clip>>,
}
type ImportJob = std::thread::JoinHandle<Result<(PathBuf, crate::clip::Clip)>>;
pub struct Editor {
    pub loading: Option<ImportJob>,
    pub touch: crate::touch::Controller,
    pub view: View,
    pub ui_light: bool,
    pub layout: Layout,
    pub gallery_scroll: i32,
    pub service: bool,
    pub login: bool,
    pub login_state: crate::resident::LoginState,
    pub options: crate::resident::Options,
    pub hover: Option<Action>,
    pub focus: Option<Action>,
    pub note: String,
    pub dirty: bool,
    pub hub: Arc<Hub>,
    pub canvas: Option<Canvas>,
    pub bgra: Vec<u8>,
    // While hidden keep only the last usable client dimensions, never a screenshot.
    client_size: (i32, i32),
    restoring: bool,
    last: u64,
    last_status: String,
    wall: Option<Wallpaper>,
    desk: Desk,
    selected: usize,
    thumbs: Vec<Canvas>,
    clock: Time,
    modes: std::collections::BTreeMap<usize, u8>,
    thumbs_live: bool,
    thermal_live: bool,
}

impl Editor {
    pub fn new() -> Self {
        let theme = Theme {
            id: FIRST,
            light: 100,
            ..Default::default()
        };
        let selected = THEMES.iter().position(|item| item.0 == FIRST).unwrap();
        Self {
            hub: Hub::new(theme, true),
            loading: None,
            touch: Default::default(),
            view: View::Home,
            ui_light: false,
            layout: Layout::new(WIDTH, HEIGHT),
            gallery_scroll: 0,
            service: false,
            login: false,
            login_state: crate::resident::LoginState::Off,
            options: Default::default(),
            wall: None,
            desk: Desk::default(),
            hover: None,
            focus: None,
            note: String::new(),
            dirty: true,
            last: 0,
            last_status: String::new(),
            canvas: None,
            bgra: vec![],
            client_size: (WIDTH, HEIGHT),
            restoring: false,
            thumbs: vec![],
            clock: Time::now(),
            modes: Default::default(),
            selected,
            thumbs_live: false,
            thermal_live: false,
        }
    }
    pub fn thermal_live(&self) -> bool {
        self.thermal_live
    }
    pub fn surface_size(&self) -> (i32, i32) {
        self.canvas
            .as_ref()
            .map_or((0, 0), |c| (c.0.width() as i32, c.0.height() as i32))
    }
    pub fn current_theme_name(&self) -> &'static str {
        let (id, name) = THEMES[self.selected];
        timed_variant(id, self.mode(id).resolve(id, self.clock) == Mode::Day).map_or(name, |v| v.1)
    }
    pub fn mode(&self, id: usize) -> Mode {
        self.modes
            .get(&id)
            .and_then(|&code| Mode::from_code(id, code))
            .unwrap_or_default()
    }
    pub fn mode_button(&self) -> Option<Button> {
        if Mode::choices(THEMES[self.selected].0).is_empty() {
            return None;
        }
        let x = match self.view {
            View::Gallery => 788,
            View::Touch => 528,
            _ => return None,
        };
        Some(self.layout.button((TimeMode, x, 12, 162, 30)))
    }
    pub fn draw_mode_button(&self, u: &mut Ui<'_>) {
        let Some((_, x, y, w, h)) = self.mode_button() else {
            return;
        };
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let id = THEMES[self.selected].0;
        let mode = self.mode(id);
        let label = format!(
            "{} · {}",
            if mode == Mode::Auto {
                "跟随时间"
            } else {
                "手动锁定"
            },
            mode.resolve(id, self.clock).label()
        );
        let p = u.p;
        let hover = self.hover == Some(TimeMode);
        u.box_card(
            x,
            y,
            w,
            h,
            8.,
            if hover { p.surface_hover } else { p.brand_dark },
            if self.focus == Some(TimeMode) {
                p.focus
            } else {
                p.brand_border
            },
        );
        u.text(
            &label,
            x + w / 2. - 8.,
            y + h / 2.,
            12.5,
            UI,
            500,
            p.brand_text,
            0,
        );
        u.line(
            x + w - 23.,
            y + 13.,
            x + w - 19.,
            y + 17.,
            1.4,
            p.brand_text,
        );
        u.line(
            x + w - 19.,
            y + 17.,
            x + w - 15.,
            y + 13.,
            1.4,
            p.brand_text,
        );
    }
    fn new_period(&self, now: Time) -> bool {
        self.clock.hour != now.hour || self.clock.minute / 5 != now.minute / 5
    }
    fn full(&self) -> bool {
        panorama::active(THEMES[self.selected].0)
    }
    pub fn resize(&mut self, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        self.client_size = (width, height);
        let next = Layout::new(width, height);
        if self.layout != next {
            let old = self.layout.gallery;
            let card = old.card(self.selected);
            let visible =
                card.y + card.h > self.gallery_scroll && card.y < self.gallery_scroll + old.flow.h;
            self.layout = next;
            self.gallery_scroll = self.gallery_scroll.min(next.gallery.max_scroll());
            if visible || old.columns != next.gallery.columns {
                self.ensure_selected_visible();
            }
            self.hover = None;
            self.dirty = true;
        }
    }
    pub fn scroll_gallery(&mut self, delta: i32) -> bool {
        let next = (self.gallery_scroll + delta).clamp(0, self.layout.gallery.max_scroll());
        if next == self.gallery_scroll {
            return false;
        }
        self.gallery_scroll = next;
        self.dirty = true;
        true
    }
    fn ensure_selected_visible(&mut self) {
        let g = self.layout.gallery;
        let card = g.card(self.selected);
        self.gallery_scroll = self
            .gallery_scroll
            .clamp(card.y + card.h - g.flow.h, card.y);
    }
    pub fn restore(&mut self) -> Result<()> {
        let mut path = prefs()?;
        if !cfg!(test) && !path.try_exists()? {
            path.set_file_name("preferences-1.6.json");
        }
        let legacy = !path.try_exists()?;
        let prev = path.with_file_name("preferences-1.3.json");
        let v12 = legacy && !prev.try_exists()?;
        let mut file = if v12 {
            path.with_file_name("preferences-1.2.json")
        } else if legacy {
            prev
        } else {
            path
        };
        let first = !file.try_exists()?;
        if first {
            file.set_file_name("preferences.json");
        }
        if !file.try_exists()? {
            return Ok(());
        }
        let j: serde_json::Value = serde_json::from_slice(&fs::read(file)?)?;
        ensure!(j.is_object(), "无效屏显设置");
        self.ui_light = j["ui_light"] == true;
        for &(id, _) in &THEMES {
            if let Some(value) = j["time_modes"]
                .get(id.to_string())
                .and_then(|v| v.as_u64())
                .and_then(|n| u8::try_from(n).ok())
                .filter(|&v| Mode::from_code(id, v).is_some())
            {
                self.modes.insert(id, value);
            }
        }
        self.touch.restore(j["touch_orientation"].as_u64());
        self.hub.change(|s| {
            s.flip = j["flip"] == true;
            s.motion = j["motion"] != false;
            s.accents = j["accents"] != false;
            if let Some(v) = j["seconds"]
                .as_u64()
                .filter(|v| RATES.iter().any(|n| u64::from(*n) == *v))
            {
                s.interval = v;
            }
            if let Some(v) = j["light"]
                .as_u64()
                .and_then(|v| u8::try_from(v).ok())
                .filter(|v| LIGHTS.contains(v))
            {
                s.theme.light = v;
            }
            if let Some(v) = j.get("color") {
                s.color = crate::color::ColorProfile::from_json(v);
            }
        });
        if first {
            return Ok(());
        }
        let (id, mut review) = restore_id(
            j["theme"].as_u64().context("主题编号无效")? as usize,
            j["palette"].as_u64().unwrap_or(FIRST as u64) as usize,
            legacy,
            v12,
        )?;
        self.selected = THEMES
            .iter()
            .position(|i| i.0 == style_id(id))
            .context("无法恢复主题")?;
        self.desk.soft = j["blur"] == true;
        self.desk.shade = j["shade"].as_u64().unwrap_or(45).min(85) as u8;
        self.apply_theme();
        self.ensure_selected_visible();
        if let Some(src) = j["wallpaper"].as_str() {
            let path = PathBuf::from(src);
            if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("gpk"))
            {
                review = true;
            } else if crate::clip::is_mp4(&path) {
                let clip = Arc::new(crate::clip::Clip::restore(&path)?);
                self.wall = Some(Wallpaper {
                    art: clip.poster(),
                    path,
                    clip: Some(clip),
                });
                self.apply_theme();
            } else {
                self.wall = Some(Wallpaper {
                    art: import::load(&path)?,
                    clip: None,
                    path,
                });
                self.apply_theme();
            }
        }
        if review {
            self.view = View::Gallery;
            self.note = "旧设置有变化，请确认主题并重新选择一次以保存。".into();
        }
        Ok(())
    }
    pub(crate) fn save(&self) -> Result<()> {
        let p = prefs()?;
        fs::create_dir_all(p.parent().unwrap())?;
        let data = {
            let s = self.hub.get();
            json!({"theme":THEMES[self.selected].0,"motion":s.motion,"flip":s.flip,
                "seconds":s.interval,"light":s.theme.light,"color":s.color.to_json(),
                "touch_orientation":self.touch.orientation(),
                "accents":s.accents,
                "time_modes":self.modes,
                "ui_light":self.ui_light,"blur":self.desk.soft,"shade":self.desk.shade,
                "wallpaper":self.wall.as_ref().map(|w|&w.path)})
        };
        let tmp = p.with_extension("json.new");
        fs::write(&tmp, serde_json::to_vec(&data)?)?;
        fs::rename(tmp, p)?;
        Ok(())
    }
    pub fn import(&mut self, path: PathBuf) -> Result<()> {
        if crate::clip::is_mp4(&path) {
            ensure!(self.loading.is_none(), "视频正在处理");
            self.loading = Some(
                std::thread::Builder::new()
                    .name("prepare-clip".into())
                    .spawn(move || {
                        let clip = crate::clip::Clip::decode(&path)?;
                        Ok((path, clip))
                    })?,
            );
            self.note = "正在预处理 MP4，完成后将切换到暖瓷 · 浅灰…".into();
            self.dirty = true;
            return Ok(());
        }
        ensure!(self.enabled(File), "请先选择一屏总览主题");
        self.wall = Some(Wallpaper {
            art: import::load(&path)?,
            clip: None,
            path,
        });
        self.thumbs.clear();
        self.note.clear();
        self.select();
        self.save().context("未能保存背景")
    }
    pub fn finish_import(&mut self) -> Result<()> {
        let task = self.loading.take().context("未找到视频任务")?;
        let (path, clip) = task.join().map_err(|_| anyhow::anyhow!("视频线程异常"))??;
        clip.store(&path)?;
        self.wall = Some(Wallpaper {
            art: clip.poster(),
            clip: Some(Arc::new(clip)),
            path,
        });
        self.selected = THEMES.iter().position(|t| t.0 == FIRST).unwrap();
        self.thumbs.clear();
        self.ensure_selected_visible();
        self.apply_theme();
        if self.view != View::Touch {
            self.view = View::Gallery;
        }
        self.note = if self.hub.get().motion {
            "视频已导入 · 关闭动效可暂停播放"
        } else {
            "视频已导入 · 打开左侧动效开始播放"
        }
        .into();
        self.save()
    }
    fn apply_theme(&mut self) {
        self.dirty = true;
        let id = THEMES[self.selected].0;
        let mode = self.mode(id);
        self.hub.change(|s| {
            s.theme.id = id;
            s.theme.mode = mode;
            s.theme.desk = self.desk;
            s.clip = self
                .wall
                .as_ref()
                .filter(|_| panorama::active(id))
                .and_then(|w| w.clip.clone());
            s.theme.art = if panorama::active(id) {
                self.wall.as_ref().map(|w| w.art.clone())
            } else {
                None
            };
            s.revision += 1;
        });
    }
    fn select(&mut self) {
        self.view = View::Gallery;
        self.apply_theme();
        self.ensure_selected_visible();
    }
    pub fn step_theme(&mut self, right: bool) -> Result<()> {
        let n = THEMES.len();
        let next = (self.selected + if right { 1 } else { n - 1 }) % n;
        self.focus = Some(Pick(next));
        self.activate(Pick(next))
    }
    pub fn swipe_theme(&mut self, next: bool) -> Result<()> {
        let n = THEMES.len();
        self.selected = (self.selected + if next { 1 } else { n - 1 }) % n;
        self.apply_theme();
        self.ensure_selected_visible();
        if self.view == View::Gallery {
            self.focus = Some(Pick(self.selected))
        }
        self.save().context("无法保存切换后的主题")
    }
    pub fn select_output(&mut self, action: Action, value: u8) -> Result<()> {
        if action == TimeMode {
            ensure!(self.enabled(action), "当前主题没有时段设置");
            let id = THEMES[self.selected].0;
            let mode = Mode::from_code(id, value).context("无效时段")?;
            if self.mode(id) == mode {
                return Ok(());
            }
            self.modes.insert(id, value);
            self.thumbs.clear();
            self.note.clear();
            self.apply_theme();
            return self.save().context("无法保存主题时段");
        }
        let already_set = {
            let s = self.hub.get();
            match action {
                Rate if RATES.contains(&value) => s.interval == u64::from(value),
                Light if LIGHTS.contains(&value) => s.theme.light == value,
                _ => anyhow::bail!("无效的输出选项"),
            }
        };
        if already_set {
            return Ok(());
        }
        self.hub.change(|s| {
            if action == Rate {
                s.interval = u64::from(value);
            } else {
                s.theme.light = value;
            }
            s.revision += 1;
        });
        self.note.clear();
        self.dirty = true;
        self.save().context("无法保存屏幕输出设置")
    }
    pub fn activate(&mut self, a: Action) -> Result<()> {
        ensure!(self.enabled(a), "当前操作不可用");
        self.note.clear();
        self.dirty = true;
        match a {
            Accents => self.hub.change(|s| {
                s.accents = !s.accents;
                s.revision += 1;
            }),
            ImportClip => return Ok(()),
            TouchPage => {
                self.view = View::Touch;
                self.focus = None;
                self.hover = None;
                return Ok(());
            }
            TouchOn | Calibrate | TouchControls | TouchBack => {
                self.touch_action(a);
                return Ok(());
            }
            Settings | Sensors | SensorDetails | Login | Auto | Silent | CloseTray | Check => {
                return crate::resident_ui::change(self, a);
            }
            Home => {
                self.view = View::Home;
                self.focus = None;
                self.hover = None;
                return Ok(());
            }
            Devices => {
                self.view = View::Devices;
                self.focus = None;
                self.hover = None;
                return Ok(());
            }
            OpenDevice => {
                self.view = View::Gallery;
                self.focus = None;
                self.hover = None;
                self.ensure_selected_visible();
                return Ok(());
            }
            Push => {
                self.cancel_touch();
                self.hub.change(|s| s.switch(!s.push));
                return Ok(());
            }
            ToggleUiMode => {
                self.ui_light = !self.ui_light;
            }
            Color => {
                self.view = View::Color;
                self.focus = None;
                self.hover = None;
                return Ok(());
            }
            ColorPreset(i) => {
                let (_, preset) = *crate::color::PRESETS.get(i).context("无效调色预设")?;
                let changed = {
                    let s = self.hub.get();
                    s.color != preset
                };
                if !changed {
                    return Ok(());
                }
                self.hub.change(|s| {
                    s.color = preset;
                    s.revision += 1;
                });
            }
            ColorStep(ch, up) => {
                let delta = if up {
                    crate::color::STEP
                } else {
                    -crate::color::STEP
                };
                let step = |v: u8, lo: u8, hi: u8| -> u8 {
                    (v as i16 + delta as i16).clamp(lo as i16, hi as i16) as u8
                };
                let mut changed = false;
                self.hub.change(|s| {
                    let mut c = s.color;
                    match ch {
                        0 => c.r = step(c.r, crate::color::GAIN_MIN, crate::color::GAIN_MAX),
                        1 => c.g = step(c.g, crate::color::GAIN_MIN, crate::color::GAIN_MAX),
                        2 => c.b = step(c.b, crate::color::GAIN_MIN, crate::color::GAIN_MAX),
                        3 => c.sat = step(c.sat, crate::color::SAT_MIN, crate::color::SAT_MAX),
                        4 => {
                            c.gamma =
                                step(c.gamma, crate::color::GAMMA_MIN, crate::color::GAMMA_MAX)
                        }
                        _ => return,
                    }
                    if c != s.color {
                        s.color = c;
                        s.revision += 1;
                        changed = true;
                    }
                });
                if !changed {
                    return Ok(());
                }
            }
            ColorRange => self.hub.change(|s| {
                s.color.full_range = !s.color.full_range;
                s.revision += 1;
            }),
            ColorReset => {
                if self.hub.get().color.is_default() {
                    return Ok(());
                }
                self.hub.change(|s| {
                    s.color = crate::color::ColorProfile::default();
                    s.revision += 1;
                });
            }
            Pick(i) => {
                self.selected = i;
                self.select();
            }
            Shade | Blur | ClearWall => {
                match a {
                    Shade => {
                        self.desk.shade = match self.desk.shade {
                            0 => 25,
                            25 => 45,
                            45 => 60,
                            60 => 75,
                            75 => 85,
                            _ => 0,
                        }
                    }
                    Blur => self.desk.soft = !self.desk.soft,
                    _ => {
                        self.wall = None;
                        self.desk = Desk::default();
                    }
                }
                self.thumbs.clear();
                self.select();
            }
            Smooth | Flip => self.hub.change(|s| {
                if a == Smooth {
                    s.motion = !s.motion;
                } else {
                    s.flip = !s.flip;
                }
                s.revision += 1;
            }),
            Tray | RunOnce | FanSession | File | Manage | Rate | Light | TimeMode => return Ok(()),
        }
        self.save().context("无法保存设置")
    }
    pub fn begin_restore(&mut self) {
        if self.restoring {
            return;
        }
        self.restoring = true;
        self.set_visible(true);
    }
    pub fn restoring(&self) -> bool {
        self.restoring
    }
    pub fn desktop_buffers_released(&self) -> bool {
        self.canvas.is_none()
            && self.bgra.capacity() == 0
            && self.thumbs.capacity() == 0
            && self.hub.get().preview.is_none()
    }
    // Called on the UI thread with the native window still hidden. Our ordinary
    // render worker posts FRAME when the current theme/overlay is available.
    pub fn prepare_restore(&mut self, size: Option<(i32, i32)>) -> bool {
        if !self.restoring {
            return false;
        }
        if matches!(self.view, View::Touch | View::Gallery) && self.hub.get().preview.is_none() {
            return false;
        }
        let (width, height) = size
            .filter(|&(w, h)| w > 0 && h > 0)
            .unwrap_or(self.client_size);
        self.paint_scaled(width, height);
        self.restoring = false;
        true
    }
    pub fn hide(&mut self) {
        self.restoring = false;
        self.set_visible(false);
        self.hover = None;
        self.thumbs = Vec::new();
        self.canvas = None;
        self.bgra = Vec::new();
        crate::rain_glass::clear_cache();
        crate::sunset_ebony::clear_cache();
        clear_cache();
    }
    fn set_visible(&mut self, visible: bool) {
        self.hub.change(|s| {
            s.visible = visible;
            if !visible {
                s.preview = None;
            }
            s.revision += 1;
        });
        self.dirty = true;
    }
    fn thumbnails(&mut self, v: Stats, t: Time) {
        if !self.thumbs_live && v.cpu.is_some() {
            self.thumbs.clear();
            self.dirty = true;
            self.thumbs_live = true;
        }
        if self.thumbs.len() == THEMES.len() {
            return;
        }
        self.thumbs.clear();
        let history = self.hub.get().history;
        for &(id, _) in &THEMES {
            let mode = self.mode(id);
            let id = render_id(id, mode, t);
            let mut b = Canvas::new(416, 156, DARK.stage_bg);
            let art = if panorama::active(id) {
                self.wall.as_ref().map(|w| w.art.clone())
            } else {
                None
            };
            let mut r = Renderer::new(Theme {
                id,
                mode,
                art,
                desk: self.desk,
                light: 100,
            });
            r.history = history;
            let mut f = Canvas::frame(0);
            r.render(&mut f, v, t);
            b.blit(0, 0, 416, 156, &f);
            self.thumbs.push(b);
        }
    }
    pub fn buttons(&self) -> impl Iterator<Item = Button> {
        let group: &[Button] = match self.view {
            View::Touch => &crate::touch_ui::BUTTONS,
            View::Home => &crate::resident_ui::HOME_CONTROLS,
            View::Devices => &crate::resident_ui::DEVICE_CONTROLS,
            View::Resident => &crate::resident_ui::CONTROLS,
            View::Temperature => &crate::resident_ui::SENSOR_CONTROLS,
            View::Color => &crate::resident_ui::COLOR_CONTROLS,
            View::Gallery => &GALLERY_TOOLS,
        };
        SHARED
            .iter()
            .chain(group)
            .map(|&b| self.layout.button(b))
            .chain(self.mode_button())
    }
    pub fn action_at(&self, x: i32, y: i32) -> Option<Action> {
        if let Some(hit) = self
            .buttons()
            .find(|(a, u, v, w, h)| {
                self.enabled(*a) && x >= *u && x < *u + w && y >= *v && y < *v + h
            })
            .map(|b| b.0)
        {
            return Some(hit);
        }
        let g = self.layout.gallery;
        if self.view == View::Gallery && g.flow.contains(x, y) {
            let rx = x - g.flow.x;
            let ry = y - g.flow.y + self.gallery_scroll;
            return (0..THEMES.len())
                .find(|&i| g.card(i).contains(rx, ry))
                .map(Pick);
        }
        None
    }
    pub fn enabled(&self, a: Action) -> bool {
        match a {
            TimeMode => self.mode_button().is_some(),
            TouchOn => self.view == View::Touch,
            ImportClip => self.view == View::Touch && self.loading.is_none(),
            Accents => {
                self.view == View::Touch && crate::effects::supported(THEMES[self.selected].0)
            }
            Calibrate => self.view == View::Touch && self.touch.enabled,
            TouchControls | TouchBack => self.view == View::Touch,
            File | Shade | Blur | ClearWall => {
                self.view == View::Gallery
                    && self.full()
                    && self.loading.is_none()
                    && (a != Blur || self.hub.get().clip.is_none())
            }
            Pick(i) => self.view == View::Gallery && i < THEMES.len(),
            OpenDevice => self.view == View::Devices,
            Check => matches!(self.view, View::Resident | View::Devices),
            Login | Auto | Silent | CloseTray | SensorDetails => self.view == View::Resident,
            Manage | FanSession => self.view == View::Temperature,
            RunOnce => self.view == View::Temperature && !self.service && !self.thermal_live,
            ColorPreset(i) => self.view == View::Color && i < crate::color::PRESETS.len(),
            ColorStep(ch, _) => self.view == View::Color && ch < 5,
            ColorRange | ColorReset => self.view == View::Color,
            _ => true,
        }
    }
    pub fn changed(&self) -> bool {
        let s = self.hub.get();
        self.dirty
            || matches!(self.view, View::Gallery | View::Touch | View::Devices)
                && self.new_period(Time::now())
            || matches!(self.view, View::Gallery | View::Touch) && s.redraw != self.last
            || s.status != self.last_status
            || self.thermal_live != s.stats.cpu_temp.is_some()
    }
    /// 离线预览默认使用 1.5× HiDPI（1752×1002）展示真实清晰度。
    pub fn paint(&mut self) {
        self.paint_scaled((WIDTH as f32 * 1.5) as i32, (HEIGHT as f32 * 1.5) as i32);
    }
    pub fn paint_scaled(&mut self, phys_w: i32, phys_h: i32) {
        self.paint_at(phys_w, phys_h, Time::now());
    }
    fn paint_at(&mut self, phys_w: i32, phys_h: i32, now: Time) {
        self.resize(phys_w, phys_h);
        let scale = self.layout.scale;
        if self.new_period(now) {
            self.thumbs.clear();
            self.dirty = true;
        }
        self.clock = now;
        let resized = self.surface_size() != (phys_w, phys_h);
        let pal = palette(self.ui_light);

        if self.view != View::Gallery {
            let mut b = if resized {
                Canvas::new(phys_w as u32, phys_h as u32, pal.sidebar_bg)
            } else {
                self.canvas
                    .take()
                    .unwrap_or_else(|| Canvas::new(phys_w as u32, phys_h as u32, pal.sidebar_bg))
            };
            match self.view {
                View::Touch
                    if !self.dirty && !resized && self.hub.get().status == self.last_status =>
                {
                    crate::touch_ui::draw_preview(self, &mut Ui::new(&mut b, scale, self.ui_light));
                }
                View::Touch => crate::touch_ui::desktop(self, &mut b, scale),
                View::Home => crate::resident_ui::paint_home(self, &mut b, scale),
                View::Devices => crate::resident_ui::paint_devices(self, &mut b, scale),
                View::Temperature => crate::resident_ui::paint_temperature(self, &mut b, scale),
                View::Color => crate::resident_ui::paint_color(self, &mut b, scale),
                View::Resident => crate::resident_ui::paint(self, &mut b, scale),
                View::Gallery => unreachable!(),
            }
            {
                let s = self.hub.get();
                self.last = s.redraw;
                self.last_status = s.status.clone();
                self.thermal_live = s.stats.cpu_temp.is_some();
            }
            self.finish(b);
            return;
        }

        let stats = self.hub.get().stats;
        if self.thermal_live != stats.cpu_temp.is_some() {
            self.thermal_live = stats.cpu_temp.is_some();
            self.thumbs.clear();
            self.dirty = true;
        }
        self.thumbnails(stats, now);
        let full = resized
            || self.dirty
            || self.canvas.is_none()
            || self.hub.get().status != self.last_status;
        let mut b = if resized {
            Canvas::new(phys_w as u32, phys_h as u32, pal.sidebar_bg)
        } else {
            self.canvas
                .take()
                .unwrap_or_else(|| Canvas::new(phys_w as u32, phys_h as u32, pal.sidebar_bg))
        };

        let push = {
            let s = self.hub.get();
            self.last = s.redraw;
            self.last_status = s.status.clone();
            s.push
        };
        let live = push && self.last_status == "正在推屏";
        let gallery = self.layout.gallery;
        let preview = gallery.preview;
        let flow = gallery.flow;
        if full {
            let mut u = Ui::new(&mut b, scale, self.ui_light);
            let p = u.p;
            u.backdrop(self);

            // 顶栏面包屑返回：← 设备管理  /  Valkyrie VK03 · 当前主题
            {
                let (_, x, y, w, h) = GALLERY_TOOLS[0];
                let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
                let hover = self.hover == Some(Devices);
                u.box_card(
                    x,
                    y,
                    w,
                    h,
                    8.,
                    if hover { p.surface_hover } else { p.surface },
                    if hover { p.border_strong } else { p.border },
                );
                u.text(
                    "‹ 设备管理",
                    x + w * 0.5,
                    y + h * 0.5,
                    12.5,
                    UI,
                    500,
                    p.text,
                    0,
                );
            }
            u.text("/", 348., 27., 13., NUM, 400, p.text_muted, 0);
            u.text("Valkyrie VK03", 362., 27., 14.5, UI, 600, p.text, -1);
            u.text(
                &format!("·  {}", self.current_theme_name()),
                474.,
                27.5,
                12.5,
                UI,
                400,
                p.text_sub,
                -1,
            );

            self.draw_mode_button(&mut u);
            for (action, x, y, w, h) in GALLERY_TOOLS[1..].iter().map(|&b| self.layout.button(b)) {
                if !self.enabled(action) {
                    continue;
                }
                let (label, on) = match action {
                    File => ("图片 / MP4".into(), false),
                    Shade => (format!("遮罩 {}%", self.desk.shade), false),
                    Blur => (
                        if self.desk.soft {
                            "柔焦 开"
                        } else {
                            "柔焦 关"
                        }
                        .into(),
                        self.desk.soft,
                    ),
                    ClearWall => ("恢复底图".into(), false),
                    _ => unreachable!(),
                };
                let (xf, yf, wf, hf) = (x as f32, y as f32, w as f32, h as f32);
                let hover = self.hover == Some(action);
                if self.focus == Some(action) {
                    u.stroke_round(xf - 2., yf - 2., wf + 4., hf + 4., 9., 1.5, p.focus);
                }
                let (bg, fg, bd) = if on {
                    (p.brand_dark, p.brand_text, p.brand_border)
                } else if hover {
                    (p.surface_hover, p.text, p.border_strong)
                } else {
                    (p.surface, p.text_sub, p.border)
                };
                u.box_card(xf, yf, wf, hf, 8., bg, bd);
                u.text(&label, xf + wf * 0.5, yf + hf * 0.5, 11.5, UI, 500, fg, 0);
            }

            // 居中副屏预览舞台
            u.box_card(
                preview.x as f32 - 5.,
                preview.y as f32 - 5.,
                preview.w as f32 + 10.,
                preview.h as f32 + 10.,
                12.,
                p.stage_bg,
                if live { p.accent } else { p.border_strong },
            );

            // 离屏绘制后按视口裁剪，滚动时不覆盖预览和状态栏。
            let flow_pw = u.pxi(flow.w).max(1) as u32;
            let flow_ph = u.pxi(gallery.content_height()).max(1) as u32;
            let mut flow_canvas = Canvas::new(flow_pw, flow_ph, p.main_bg);
            {
                let mut fu = Ui::new(&mut flow_canvas, scale, self.ui_light);
                for (idx, &(id, name)) in THEMES.iter().enumerate() {
                    let crate::layout::Rect { x, y, w, h } = gallery.card(idx);
                    let (xf, yf, wf, hf) = (x as f32, y as f32, w as f32, h as f32);
                    let active = idx == self.selected;
                    let hov = self.hover == Some(Pick(idx));
                    let foc = self.focus == Some(Pick(idx));
                    if foc {
                        fu.stroke_round(xf - 1.5, yf - 1.5, wf + 3., hf + 3., 11., 1.5, p.focus);
                    }
                    let card_bd = if active {
                        p.brand
                    } else if hov {
                        p.border_strong
                    } else {
                        p.border
                    };
                    if active {
                        fu.fill_round_vgrad(xf, yf, wf, hf, 10., p.active_top, p.active_bot);
                    } else if hov {
                        fu.fill_round_vgrad(xf, yf, wf, hf, 10., p.surface_hover, p.surface_bot);
                    } else {
                        fu.fill_round_vgrad(xf, yf, wf, hf, 10., p.surface_top, p.surface_bot);
                    }
                    fu.stroke_round(
                        xf + 0.5,
                        yf + 0.5,
                        wf - 1.,
                        hf - 1.,
                        10.,
                        if active { 1.6 } else { 1.0 },
                        card_bd,
                    );
                    let tx = fu.pxi(x + 6);
                    let ty = fu.pxi(y + 6);
                    let tw = fu.pxi(w - 12).max(1) as u32;
                    let th = fu.pxi(h - 38).max(1) as u32;
                    fu.b.blit(tx, ty, tw, th, &self.thumbs[idx]);
                    fu.stroke_round(xf + 6., yf + 6., wf - 12., hf - 38., 5., 1.0, p.border);

                    let label_y = yf + hf - 16.;
                    fu.text(
                        name,
                        xf + 11.,
                        label_y,
                        12.5,
                        UI,
                        if active { 600 } else { 400 },
                        if active { p.text } else { p.text_sub },
                        -1,
                    );
                    if !Mode::choices(id).is_empty() {
                        fu.text(
                            self.mode(id).label(),
                            xf + wf - 28.,
                            label_y,
                            11.5,
                            UI,
                            500,
                            p.brand_text,
                            1,
                        );
                    }
                    if active {
                        fu.disk(xf + wf - 14., label_y, 3.8, p.brand);
                    }
                }
            }
            let dst_x = u.pxi(flow.x);
            let dst_y = u.pxi(flow.y);
            let src_y = u.pxi(self.gallery_scroll);
            let view_h = u.pxi(flow.h);
            u.b.copy_slice(dst_x, dst_y, &flow_canvas, src_y, view_h);

            // 瀑布流极简圆角滚动条
            let max_s = gallery.max_scroll();
            if max_s > 0 {
                let track_x = (flow.x + flow.w + 7) as f32;
                let track_y = flow.y as f32 + 2.;
                let track_h = flow.h as f32 - 4.;
                u.fill_round(track_x, track_y, 5., track_h, 2.5, p.surface_tile);
                let total_h = gallery.content_height() as f32;
                let thumb_h = (track_h * (flow.h as f32 / total_h)).clamp(28., track_h);
                let ratio = self.gallery_scroll as f32 / max_s as f32;
                let thumb_y = track_y + (track_h - thumb_h) * ratio;
                u.fill_round(track_x, thumb_y, 5., thumb_h, 2.5, p.border_strong);
            }

            // 底部细状态栏
            u.footer(self);
            let (hint, hcol) = if !self.note.is_empty() {
                (&*self.note, p.warn)
            } else if !live && self.last_status != "仅预览" {
                (&*self.last_status, p.warn)
            } else if let Some(error) = crate::thermal::problem() {
                (error, p.warn)
            } else if live {
                ("正在推屏，关闭窗口将自动收至系统托盘。", p.accent)
            } else {
                (
                    "刊格、精工和莫兰迪可在顶栏手动选择时段，选「自动」恢复跟随时间。",
                    p.text_sub,
                )
            };
            u.disk(239., 642., 3., hcol);
            u.text(
                &hint.chars().take(48).collect::<String>(),
                249.,
                642.,
                12.,
                UI,
                400,
                hcol,
                -1,
            );
            u.text(
                if max_s > 0 {
                    "滚轮  浏览     ·     ← →  切换主题     ·     Esc  返回设备列表"
                } else {
                    "← →  切换主题     ·     Esc  返回设备列表"
                },
                (self.layout.width - 22) as f32,
                642.,
                11.5,
                UI,
                400,
                p.text_muted,
                1,
            );
        }
        // 实时副屏画面输出到预览区
        let px = self.layout.px(preview.x);
        let py = self.layout.px(preview.y);
        let pw = self.layout.px(preview.w).max(1) as u32;
        let ph = self.layout.px(preview.h).max(1) as u32;
        {
            let s = self.hub.get();
            if let Some(v) = s.preview.as_ref() {
                b.blit(px, py, pw, ph, v);
            } else {
                b.rect(px, py, pw as i32, ph as i32, pal.stage_bg);
                b.text_crisp(
                    "等待画面…",
                    px + pw as i32 / 2,
                    py + ph as i32 / 2,
                    (14. * scale).round() as i32,
                    UI,
                    400,
                    pal.text_muted,
                    0,
                );
            }
        }
        self.finish(b);
    }
    fn finish(&mut self, b: Canvas) {
        self.bgra.resize(b.bytes().len(), 0);
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("ssse3") {
            // Every pixel in the desktop surface is opaque. Shuffle four at a time.
            use std::arch::x86_64::*;
            let (dst, tail) = self.bgra.as_chunks_mut::<16>();
            let (src, rest) = b.bytes().as_chunks::<16>();
            unsafe {
                let order = _mm_setr_epi8(2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11, 14, 13, 12, 15);
                for (d, s) in dst.iter_mut().zip(src) {
                    let pixels = _mm_loadu_si128(s.as_ptr().cast());
                    _mm_storeu_si128(
                        d.as_mut_ptr().cast(),
                        _mm_or_si128(_mm_shuffle_epi8(pixels, order), _mm_set1_epi32(-16777216)),
                    );
                }
            }
            copy_bgra(tail, rest);
        } else {
            copy_bgra(&mut self.bgra, b.bytes());
        }
        #[cfg(not(target_arch = "x86_64"))]
        copy_bgra(&mut self.bgra, b.bytes());
        self.canvas = Some(b);
        self.dirty = false;
    }
}

fn copy_bgra(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<4>().0)
    {
        *d = [s[2], s[1], s[0], 255];
    }
}

#[test]
fn restore_waits_for_preview_and_drops_pixels_again_on_hide() {
    for view in [View::Gallery, View::Touch] {
        let mut e = Editor::new();
        e.view = view;
        e.resize(1201, 709);
        e.hide();
        e.begin_restore();
        let rev = e.hub.get().revision;
        e.begin_restore();
        assert_eq!(e.hub.get().revision, rev);
        assert!(!e.prepare_restore(None));
        assert!(e.restoring() && e.desktop_buffers_released());
        e.hub.change(|s| {
            s.preview = Some(Canvas::frame(0x2589bc));
            s.redraw += 1;
        });
        assert!(e.prepare_restore(Some((0, 0))));
        assert!(!e.restoring());
        assert_eq!(e.surface_size(), (1201, 709));
        let (x, y) = if view == View::Touch {
            let r = e.layout.touch_preview();
            (r.x + r.w / 2, r.y + r.h / 2)
        } else {
            assert_eq!(e.thumbs.len(), THEMES.len());
            let r = e.layout.gallery.preview;
            (e.layout.px(r.x + r.w / 2), e.layout.px(r.y + r.h / 2))
        };
        let start = ((y * 1201 + x) * 4) as usize;
        assert_eq!(&e.bgra[start..start + 4], &[0xbc, 0x89, 0x25, 255]);
        assert!(!e.prepare_restore(None));
        e.hide();
        assert!(e.desktop_buffers_released());
        e.begin_restore();
        e.hide();
        assert!(!e.restoring() && !e.prepare_restore(None));
    }
}

#[test]
fn restore_non_preview_pages_without_waiting_for_a_frame() {
    let mut e = Editor::new();
    for view in [
        View::Resident,
        View::Devices,
        View::Home,
        View::Temperature,
        View::Color,
    ] {
        e.hide();
        e.view = view;
        e.begin_restore();
        assert!(e.prepare_restore(Some((1395, 744))));
        assert_eq!(e.surface_size(), (1395, 744));
        assert_eq!(e.bgra.len(), 1395 * 744 * 4);
        assert!(!e.changed());
    }
}

#[test]
fn old_palettes_share_one_selection_and_save_stable_ids() -> Result<()> {
    let path = prefs()?;
    fs::create_dir_all(path.parent().unwrap())?;
    let mut ids = std::collections::BTreeSet::new();
    for (id, _) in variants() {
        assert!(ids.insert(id));
        fs::write(
            &path,
            serde_json::to_vec(&json!({"theme":id, "light":60, "motion":false}))?,
        )?;
        let mut e = Editor::new();
        e.restore()?;
        assert!(e.note.is_empty());
        let selected = match id {
            13 => 12,
            15 => 14,
            _ => id,
        };
        assert_eq!(e.hub.get().theme.id, selected);
        e.save()?;
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(saved["theme"], selected);
        assert_eq!(saved["light"], 60);
        assert_eq!(saved["motion"], false);
    }
    assert_eq!(ids.len(), 16);
    assert!(!ids.contains(&3));
    Ok(())
}

#[test]
fn retired_brass_opens_the_overview_for_review() -> Result<()> {
    let file = prefs()?;
    fs::create_dir_all(file.parent().unwrap())?;
    let original = serde_json::to_vec(&json!({"theme":3,"light":80,"accents":false}))?;
    fs::write(&file, &original)?;
    let mut e = Editor::new();
    e.restore()?;
    assert!(e.full() && !e.note.is_empty());
    assert_eq!(e.view, View::Gallery);
    assert_eq!(e.hub.get().theme.id, FIRST);
    assert_eq!(e.hub.get().theme.light, 80);
    assert!(!e.hub.get().accents);
    assert_eq!(fs::read(&file)?, original);
    Ok(())
}

#[test]
fn quiet_themes_keep_the_effect_preference_for_other_themes() {
    let mut e = Editor::new();
    e.view = View::Touch;
    for (i, &(id, _)) in THEMES.iter().enumerate() {
        e.selected = i;
        e.apply_theme();
        assert_eq!(e.enabled(Accents), !matches!(id, 0 | 1 | 9));
        if !e.enabled(Accents) {
            assert!(e.activate(Accents).is_err());
        }
        let s = e.hub.get();
        assert!(s.motion && s.accents);
    }
}

#[test]
fn time_modes_follow_each_layout_across_restart_and_swipes() -> Result<()> {
    let mut e = Editor::new();
    e.activate(OpenDevice)
        .expect_err("device list must be open first");
    e.activate(Devices)?;
    e.activate(OpenDevice)?;
    for (id, mode) in [
        (12, Mode::Night),
        (14, Mode::Day),
        (19, Mode::Sunrise),
        (18, Mode::Sunset),
    ] {
        let i = THEMES.iter().position(|v| v.0 == id).unwrap();
        e.activate(Pick(i))?;
        let (_, x, y, w, h) = e.mode_button().unwrap();
        assert_eq!(e.action_at(x + w / 2, y + h / 2), Some(TimeMode));
        assert!(e.select_output(TimeMode, 0).is_err());
        e.select_output(TimeMode, mode as u8)?;
        assert_eq!(e.hub.get().theme.mode, mode);
    }
    let mut restored = Editor::new();
    restored.restore()?;
    assert_eq!(restored.mode(12), Mode::Night);
    assert_eq!(restored.mode(14), Mode::Day);
    assert_eq!(restored.hub.get().theme.id, 18);
    assert_eq!(restored.hub.get().theme.mode, Mode::Sunset);
    restored.activate(TouchPage)?;
    restored.resize(1600, 660);
    let (_, x, y, w, h) = restored.mode_button().unwrap();
    assert_eq!(restored.action_at(x + w / 2, y + h / 2), Some(TimeMode));
    restored.swipe_theme(false)?;
    assert_eq!(restored.hub.get().theme.id, 19);
    assert_eq!(restored.hub.get().theme.mode, Mode::Sunrise);
    restored.select_output(TimeMode, Mode::Auto as u8)?;
    let mut check = Editor::new();
    check.restore()?;
    assert_eq!(check.hub.get().theme.id, 19);
    assert_eq!(check.mode(19), Mode::Auto);
    assert_eq!(check.mode(18), Mode::Sunset);
    Ok(())
}

#[test]
fn gallery_updates_timed_thumbnails_at_dusk() {
    let mut e = Editor::new();
    e.selected = THEMES.iter().position(|v| v.0 == 14).unwrap();
    e.select();
    let mut time = Time {
        hour: 18,
        minute: 59,
        month: 1,
        day: 1,
        ..Time::default()
    };
    e.paint_at(WIDTH, HEIGHT, time);
    assert_eq!(e.current_theme_name(), "精工 · 暖石");
    let old: Vec<_> = e.thumbs.iter().map(|v| v.bytes().to_vec()).collect();
    time.hour = 19;
    time.minute = 0;
    e.paint_at(WIDTH, HEIGHT, time);
    assert_eq!(e.current_theme_name(), "精工 · 曜黑");
    for (i, &(id, _)) in THEMES.iter().enumerate() {
        if matches!(id, 12 | 14 | 18 | 19) {
            assert!(old[i] != e.thumbs[i].bytes());
        }
    }
    assert_eq!(e.hub.get().theme.id, 14);
}

#[test]
fn resize_keeps_controls_preview_and_scrolled_cards_aligned() {
    let mut e = Editor::new();
    for (w, h) in [
        (876, 501),
        (1168, 668),
        (1308, 668),
        (1560, 668),
        (2160, 720),
        (933, 970),
        (1497, 803),
        (1752, 1002),
    ] {
        e.resize(w, h);
        let l = e.layout;
        let hit = |e: &Editor, x, y| {
            let (x, y) = l.logical(l.px(x), l.px(y));
            e.action_at(x, y)
        };
        for view in [
            View::Touch,
            View::Home,
            View::Devices,
            View::Resident,
            View::Color,
            View::Temperature,
            View::Gallery,
        ] {
            e.view = view;
            for (a, x, y, bw, bh) in e.buttons() {
                assert!(x >= 0 && y >= 0 && x + bw <= l.width && y + bh <= l.height);
                if e.enabled(a) {
                    assert_eq!(hit(&e, x + bw / 2, y + bh / 2), Some(a));
                }
            }
            assert_eq!(hit(&e, l.width - 72, 27), Some(Tray));
            assert_eq!(hit(&e, 106, l.height - 51), Some(Push));
        }
        let r = l.touch_preview();
        assert_eq!(crate::touch_ui::point(l, r.x - 1, r.y), None);
        assert_eq!(crate::touch_ui::point(l, r.x + r.w, r.y), None);
        assert_eq!(crate::touch_ui::point(l, r.x, r.y), Some((0, 0)));
        let (x, y) = crate::touch_ui::point(l, r.x + r.w / 2, r.y + r.h / 2).unwrap();
        assert!((479..=480).contains(&x) && (179..=180).contains(&y));
        let g = l.gallery;
        assert_eq!(g.preview.w * 3, g.preview.h * 8);
        assert!(g.preview.x + g.preview.w < g.flow.x || g.preview.y + g.preview.h < g.flow.y);
        assert!(g.flow.y + g.flow.h <= l.height - 52);
        for i in (0..THEMES.len()).rev() {
            e.selected = i;
            e.ensure_selected_visible();
            let card = g.card(i);
            assert!((0..=g.max_scroll()).contains(&e.gallery_scroll));
            assert_eq!(
                hit(
                    &e,
                    g.flow.x + card.x + card.w / 2,
                    g.flow.y + card.y + card.h / 2 - e.gallery_scroll
                ),
                Some(Pick(i))
            );
        }
    }
}

#[test]
fn responsive_pages_render_at_client_resolution() -> Result<()> {
    let mut e = Editor::new();
    let stats = Stats {
        cpu: Some(37),
        gpu: Some(64),
        cpu_temp: Some(52),
        temp: Some(61),
        cpu_w: Some(65),
        power: Some(150),
        cpu_mhz: Some(4600),
        core: Some(2475),
        ram: Some(50),
        ram_used: Some(16384),
        ram_total: Some(32768),
        vram: Some(25),
        vram_used: Some(3072),
        vram_total: Some(12288),
        ..Default::default()
    };
    let export = std::env::var_os("PANELITE_LAYOUT_PREVIEWS").is_some();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("reports")
        .join(env!("CARGO_PKG_VERSION"))
        .join("adaptive");
    if export {
        fs::create_dir_all(&path)?;
    }
    e.hub.get().stats = stats;
    for (view, w, h, hour, style) in [
        (View::Gallery, 1168, 668, 9, 12),
        (View::Gallery, 876, 501, 20, 14),
        (View::Gallery, 1600, 660, 20, 18),
        (View::Gallery, 1040, 902, 9, 18),
        (View::Touch, 1453, 703, 9, 14),
        (View::Touch, 905, 753, 20, 12),
        (View::Home, 1280, 670, 9, 9),
        (View::Devices, 920, 750, 9, 9),
        (View::Color, 1319, 611, 20, 9),
        (View::Temperature, 1024, 720, 20, 9),
        (View::Resident, 1017, 685, 9, 9),
    ] {
        let t = Time {
            hour,
            minute: 28,
            day: 31,
            month: 12,
            weekday: 4,
            ..Time::default()
        };
        e.ui_light = Mode::Auto.resolve(12, t) == Mode::Day;
        e.selected = THEMES.iter().position(|v| v.0 == style).unwrap();
        e.apply_theme();
        e.view = view;
        e.resize(w, h);
        e.ensure_selected_visible();
        let theme = Theme {
            id: render_id(style, Mode::Auto, t),
            light: 100,
            ..Default::default()
        };
        let mut preview = Canvas::frame(0);
        Renderer::new(theme).render(&mut preview, stats, t);
        e.hub.get().preview = Some(preview);
        e.paint_at(w, h, t);
        assert_eq!(e.surface_size(), (w, h));
        assert_eq!(e.bgra.len(), (w * h * 4) as usize);
        if export {
            e.canvas
                .as_ref()
                .unwrap()
                .save(path.join(format!("{view:?}-{w}x{h}.png")))?;
        }
    }
    Ok(())
}

#[test]
fn preview_conversion_matches_for_odd_widths() {
    let mut e = Editor::new();
    for width in [7, 960, 1751] {
        let mut b = Canvas::new(width, 9, 0x25a472);
        for (i, v) in b.0.data_mut().iter_mut().enumerate() {
            *v = (17 * i + 7) as u8;
        }
        let mut expected = vec![0; b.bytes().len()];
        copy_bgra(&mut expected, b.bytes());
        e.finish(b);
        assert_eq!(e.bgra, expected);
    }
}

#[test]
fn migrate_theme_groups_only_when_needed() -> Result<()> {
    assert_eq!(restore_id(3, 9, false, false)?, (FIRST, true));
    assert_eq!(restore_id(3, 8, true, false)?, (FIRST, true));
    assert_eq!(restore_id(2, 8, false, false)?, (0, true));
    assert_eq!(restore_id(2, 9, true, false)?, (0, true));
    assert_eq!(restore_id(8, 8, false, false)?, (FIRST, true));
    assert_eq!(restore_id(10, 8, false, false)?, (FIRST, true));
    assert_eq!(restore_id(11, 8, false, false)?, (FIRST, true));
    assert_eq!(restore_id(13, 9, true, true)?, (12, false));
    assert_eq!(restore_id(8, 9, true, false)?, (FIRST, true));
    assert_eq!(restore_id(9, 9, true, false)?, (9, true));
    assert_eq!(restore_id(14, 12, true, false)?, (13, false));
    assert_eq!(restore_id(19, 10, true, false)?, (19, false));
    assert_eq!(restore_id(12, 9, false, false)?, (12, false));
    assert_eq!(restore_id(12, 9, true, false)?, (12, false));
    assert_eq!(restore_id(20, 9, false, false)?, (20, false));
    assert_eq!(restore_id(21, 9, false, false)?, (21, false));
    assert_eq!(restore_id(22, 9, false, false)?, (22, false));
    assert_eq!(restore_id(23, 9, false, false)?, (23, false));
    assert_eq!(restore_id(24, 9, false, false)?, (24, false));
    assert!(restore_id(25, 9, false, false).is_err());
    assert!(restore_id(5, 99, true, false).is_err());
    for old in 4..=7 {
        assert_eq!(restore_id(old, 9, true, false)?, (FIRST, true));
    }
    Ok(())
}
#[test]
fn dropdowns_save_only_changed_choices() -> Result<()> {
    let mut e = Editor::new();
    let baseline = e.hub.get().revision;
    e.select_output(Rate, 1)?;
    e.select_output(Light, 100)?;
    assert!(e.select_output(Rate, 3).is_err());
    assert!(e.select_output(Light, 20).is_err());
    assert_eq!(e.hub.get().revision, baseline);
    e.select_output(Light, 40)?;
    for &rate in RATES {
        e.select_output(Rate, rate)?;
        for &light in LIGHTS {
            e.select_output(Light, light)?;
            let mut restored = Editor::new();
            restored.restore()?;
            let s = restored.hub.get();
            assert_eq!(s.interval, u64::from(rate));
            assert_eq!(s.theme.light, light);
        }
    }
    Ok(())
}
#[test]
fn temperature_controls_have_independent_targets() {
    let mut e = Editor::new();
    for view in [
        View::Home,
        View::Devices,
        View::Gallery,
        View::Resident,
        View::Temperature,
    ] {
        e.view = view;
        assert_eq!(e.action_at(100, 247), Some(Sensors));
    }
    e.view = View::Resident;
    assert_eq!(e.action_at(674, 491), Some(SensorDetails));
    assert!(!e.enabled(FanSession));
    e.view = View::Temperature;
    assert_eq!(e.action_at(880, 330), Some(RunOnce));
    e.service = true;
    assert_eq!(e.action_at(880, 330), None);
    assert_eq!(e.action_at(1040, 330), Some(Manage));
    assert_eq!(e.action_at(1040, 510), Some(FanSession));
}
#[test]
fn device_management_and_waterfall_gallery_work_seamlessly() -> Result<()> {
    let mut e = Editor::new();
    e.activate(Devices)?;
    assert_eq!(e.view, View::Devices);
    e.activate(OpenDevice)?;
    assert_eq!(e.view, View::Gallery);
    let mut seen = std::collections::BTreeSet::new();
    for idx in 0..THEMES.len() {
        e.activate(Pick(idx))?;
        let id = e.hub.get().theme.id;
        assert!(seen.insert(id));
        assert_eq!(e.enabled(File), panorama::active(id));
        assert!(!matches!(id, 2..=8 | 10 | 11));
    }
    assert_eq!(
        seen,
        [0, 1, 9, 12, 14, 16, 17, 18, 19, 20, 21, 22, 23, 24]
            .into_iter()
            .collect()
    );
    assert!(e.scroll_gallery(-500));
    assert_eq!(e.gallery_scroll, 0);
    let flow = e.layout.gallery.flow;
    assert_eq!(e.action_at(flow.x + 20, flow.y + 20), Some(Pick(0)));
    assert!(e.scroll_gallery(500));
    assert_eq!(e.gallery_scroll, e.layout.gallery.max_scroll());
    assert!(e.activate(Pick(THEMES.len())).is_err());
    e.step_theme(true)?;
    assert_eq!(e.selected, 0);
    assert_eq!(e.gallery_scroll, 0);
    e.step_theme(false)?;
    assert_eq!(e.selected, THEMES.len() - 1);
    e.view = View::Resident;
    assert!(e.action_at(300, 480).is_none() && !e.enabled(Pick(0)));
    Ok(())
}
#[test]
fn fixed_overview_keeps_background_and_preferences() -> Result<()> {
    let mut e = Editor::new();
    e.activate(Devices)?;
    e.activate(OpenDevice)?;
    let file = prefs()?;
    fs::create_dir_all(file.parent().unwrap())?;
    let path = file.with_extension("png");
    crate::skins::dusk().save(&path)?;
    e.import(path)?;
    e.activate(Blur)?;
    e.activate(Shade)?;
    e.activate(ToggleUiMode)?;
    let mut restored = Editor::new();
    restored.restore()?;
    assert!(restored.full() && restored.desk.soft && restored.wall.is_some());
    assert!(restored.ui_light);
    assert_eq!(restored.desk.shade, 60);
    assert_eq!(restored.hub.get().theme.id, FIRST);
    restored.activate(Devices)?;
    restored.activate(OpenDevice)?;
    restored.activate(ClearWall)?;
    assert!(restored.wall.is_none());
    assert_eq!(restored.desk.shade, 45);
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&file)?)?;
    assert!(saved.get("slots").is_none() && saved.get("hidden").is_none());
    Ok(())
}
#[test]
fn color_calibration_persists_and_clamps() -> Result<()> {
    let mut e = Editor::new();
    e.activate(Color)?;
    assert_eq!(e.view, View::Color);
    e.activate(ColorPreset(1))?;
    assert_eq!(e.hub.get().color, crate::color::PRESETS[1].1);
    e.activate(ColorStep(0, true))?;
    e.activate(ColorRange)?;
    let expected = e.hub.get().color;
    assert_eq!(expected.r, 110);
    assert!(expected.full_range);
    let mut restored = Editor::new();
    restored.restore()?;
    assert_eq!(restored.hub.get().color, expected);
    e.activate(ColorReset)?;
    assert!(e.hub.get().color.is_default());
    Ok(())
}
