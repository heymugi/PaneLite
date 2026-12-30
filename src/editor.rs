use crate::{
    canvas::*,
    engine::*,
    import,
    panorama::{self, Desk, FIRST},
    skins::*,
    stats::*,
    ui_kit::*,
};
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{fs, path::PathBuf, sync::Arc};

pub const WIDTH: i32 = 1168;
pub const HEIGHT: i32 = 668;
const PREVIEW_X: i32 = 254;
const PREVIEW_Y: i32 = 64;
const PREVIEW_W: i32 = 872;
const PREVIEW_H: i32 = 327;

// 瀑布流主题网格视口与卡片参数（4 列，支持任意主题数量垂直滚轮浏览）
pub const FLOW_X: i32 = 234;
pub const FLOW_Y: i32 = 408;
pub const FLOW_W: i32 = 900;
pub const FLOW_H: i32 = 198;
const FLOW_COLS: usize = 4;
const CARD_W: i32 = 216;
const CARD_H: i32 = 114;
const CARD_GAP: i32 = 12;

pub const RATES: &[u8] = &[1, 2, 5];
pub const LIGHTS: &[u8] = &[100, 80, 60, 40];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Home,
    Devices,
    Gallery,
    Resident,
    Temperature,
    Color,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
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

const SHARED: [Button; 12] = [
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
    Ok(crate::resident::home()?.join("preferences-1.6.json"))
}

// 1.3 through 1.7 wrote the same file. Removed overview palettes (8/10/11) migrate cleanly to 9.
fn restore_id(theme: usize, palette: usize, legacy: bool, v12: bool) -> Result<(usize, bool)> {
    if theme == 2 {
        return Ok((0, true));
    }
    if matches!(theme, 8 | 10 | 11) && !legacy {
        return Ok((FIRST, true));
    }
    if !legacy {
        ensure!(THEMES.iter().any(|&(id, _)| id == theme), "无效主题");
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
}
pub struct Editor {
    pub view: View,
    pub ui_light: bool,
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
    last: u64,
    last_status: String,
    wall: Option<Wallpaper>,
    desk: Desk,
    selected: usize,
    thumbs: Vec<Canvas>,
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
            view: View::Home,
            ui_light: false,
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
            thumbs: vec![],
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
        THEMES[self.selected].1
    }
    fn full(&self) -> bool {
        panorama::active(THEMES[self.selected].0)
    }
    pub fn flow_content_height() -> i32 {
        let rows = THEMES.len().div_ceil(FLOW_COLS) as i32;
        rows * CARD_H + (rows - 1).max(0) * CARD_GAP + 4
    }
    pub fn max_scroll() -> i32 {
        (Self::flow_content_height() - FLOW_H).max(0)
    }
    pub fn scroll_gallery(&mut self, delta: i32) -> bool {
        let next = (self.gallery_scroll + delta).clamp(0, Self::max_scroll());
        if next == self.gallery_scroll {
            return false;
        }
        self.gallery_scroll = next;
        self.dirty = true;
        true
    }
    fn ensure_selected_visible(&mut self) {
        let row = (self.selected / FLOW_COLS) as i32;
        let top = row * (CARD_H + CARD_GAP);
        let bottom = top + CARD_H;
        if top < self.gallery_scroll {
            self.gallery_scroll = top;
        } else if bottom > self.gallery_scroll + FLOW_H {
            self.gallery_scroll = (bottom - FLOW_H).min(Self::max_scroll());
        }
    }
    fn card_rect(idx: usize) -> (i32, i32, i32, i32) {
        let col = (idx % FLOW_COLS) as i32;
        let row = (idx / FLOW_COLS) as i32;
        (
            col * (CARD_W + CARD_GAP),
            row * (CARD_H + CARD_GAP),
            CARD_W,
            CARD_H,
        )
    }
    pub fn restore(&mut self) -> Result<()> {
        let path = prefs()?;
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
        self.hub.change(|s| {
            s.flip = j["flip"] == true;
            s.motion = j["motion"] != false;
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
            .position(|i| i.0 == id)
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
            } else {
                self.wall = Some(Wallpaper {
                    art: import::load(&path)?,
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
    fn save(&self) -> Result<()> {
        let p = prefs()?;
        fs::create_dir_all(p.parent().unwrap())?;
        let data = {
            let s = self.hub.get();
            json!({"theme":THEMES[self.selected].0,"motion":s.motion,"flip":s.flip,
                "seconds":s.interval,"light":s.theme.light,"color":s.color.to_json(),
                "ui_light":self.ui_light,"blur":self.desk.soft,"shade":self.desk.shade,
                "wallpaper":self.wall.as_ref().map(|w|&w.path)})
        };
        let tmp = p.with_extension("json.new");
        fs::write(&tmp, serde_json::to_vec(&data)?)?;
        fs::rename(tmp, p)?;
        Ok(())
    }
    pub fn import(&mut self, path: PathBuf) -> Result<()> {
        ensure!(self.enabled(File), "请先选择一屏总览主题");
        self.wall = Some(Wallpaper {
            art: import::load(&path)?,
            path,
        });
        self.thumbs.clear();
        self.note.clear();
        self.select();
        self.save().context("未能保存背景")
    }
    fn apply_theme(&mut self) {
        self.dirty = true;
        let id = THEMES[self.selected].0;
        self.hub.change(|s| {
            s.theme.id = id;
            s.theme.desk = self.desk;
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
    pub fn select_output(&mut self, action: Action, value: u8) -> Result<()> {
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
            Tray | RunOnce | FanSession | File | Manage | Rate | Light => return Ok(()),
        }
        self.save().context("无法保存设置")
    }
    pub fn show(&mut self, visible: bool) {
        self.hub.change(|s| {
            s.visible = visible;
            if !visible {
                s.preview = None;
            }
            s.revision += 1;
        });
        if !visible {
            self.thumbs.clear();
            self.canvas = None;
            self.bgra = vec![];
            clear_cache();
        }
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
            let mut b = Canvas::new(416, 156, DARK.stage_bg);
            let art = if panorama::active(id) {
                self.wall.as_ref().map(|w| w.art.clone())
            } else {
                None
            };
            let mut r = Renderer::new(Theme {
                id,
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
    pub fn buttons(&self) -> impl Iterator<Item = &'static Button> {
        let group: &[Button] = match self.view {
            View::Home => &crate::resident_ui::HOME_CONTROLS,
            View::Devices => &crate::resident_ui::DEVICE_CONTROLS,
            View::Resident => &crate::resident_ui::CONTROLS,
            View::Temperature => &crate::resident_ui::SENSOR_CONTROLS,
            View::Color => &crate::resident_ui::COLOR_CONTROLS,
            View::Gallery => &GALLERY_TOOLS,
        };
        SHARED.iter().chain(group)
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
        if self.view == View::Gallery
            && (FLOW_X..FLOW_X + FLOW_W).contains(&x)
            && (FLOW_Y..FLOW_Y + FLOW_H).contains(&y)
        {
            let rx = x - FLOW_X;
            let ry = y - FLOW_Y + self.gallery_scroll;
            for idx in 0..THEMES.len() {
                let (cx, cy, cw, ch) = Self::card_rect(idx);
                if rx >= cx && rx < cx + cw && ry >= cy && ry < cy + ch {
                    return Some(Pick(idx));
                }
            }
        }
        None
    }
    pub fn enabled(&self, a: Action) -> bool {
        match a {
            File | Shade | Blur | ClearWall => self.view == View::Gallery && self.full(),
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
            || self.view == View::Gallery && s.redraw != self.last
            || s.status != self.last_status
            || self.thermal_live != s.stats.cpu_temp.is_some()
    }
    /// 离线预览默认使用 1.5× HiDPI（1752×1002）展示真实清晰度。
    pub fn paint(&mut self) {
        self.paint_scaled((WIDTH as f32 * 1.5) as i32, (HEIGHT as f32 * 1.5) as i32);
    }
    pub fn paint_scaled(&mut self, phys_w: i32, phys_h: i32) {
        let phys_w = phys_w.max(320);
        let phys_h = phys_h.max(200);
        let scale = (phys_w as f32 / WIDTH as f32)
            .min(phys_h as f32 / HEIGHT as f32)
            .max(0.5);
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
                View::Home => crate::resident_ui::paint_home(self, &mut b, scale),
                View::Devices => crate::resident_ui::paint_devices(self, &mut b, scale),
                View::Temperature => crate::resident_ui::paint_temperature(self, &mut b, scale),
                View::Color => crate::resident_ui::paint_color(self, &mut b, scale),
                View::Resident => crate::resident_ui::paint(self, &mut b, scale),
                View::Gallery => unreachable!(),
            }
            {
                let s = self.hub.get();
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
        self.thumbnails(stats, Time::now());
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
        if full {
            let mut u = Ui::new(&mut b, scale, self.ui_light);
            let p = u.p;
            u.backdrop();
            draw_sidebar(self, &mut u);
            u.hline(212., 54., 956., p.border);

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
                &format!("·  {}", THEMES[self.selected].1),
                474.,
                27.5,
                12.5,
                UI,
                400,
                p.text_sub,
                -1,
            );

            // 一屏总览壁纸快捷工具（位于顶栏，不占用瀑布流垂直空间）
            for &(action, x, y, w, h) in &GALLERY_TOOLS[1..] {
                if !self.enabled(action) {
                    continue;
                }
                let (label, on) = match action {
                    File => ("更换背景".into(), false),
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
            tray_button(self, &mut u);

            // 居中副屏预览舞台
            u.box_card(
                PREVIEW_X as f32 - 5.,
                PREVIEW_Y as f32 - 5.,
                PREVIEW_W as f32 + 10.,
                PREVIEW_H as f32 + 10.,
                12.,
                p.stage_bg,
                if live { p.accent } else { p.border_strong },
            );

            // 离屏渲染完整 12 套主题瀑布流画布，按 gallery_scroll 精确无溢出裁剪拷贝
            let flow_pw = (FLOW_W as f32 * scale).round().max(1.) as u32;
            let flow_ph = (Self::flow_content_height() as f32 * scale).round().max(1.) as u32;
            let mut flow_canvas = Canvas::new(flow_pw, flow_ph, p.main_bg);
            {
                let mut fu = Ui::new(&mut flow_canvas, scale, self.ui_light);
                for idx in 0..THEMES.len() {
                    let (x, y, w, h) = Self::card_rect(idx);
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
                    let tw = fu.pxi(204).max(1) as u32;
                    let th = fu.pxi(76).max(1) as u32;
                    fu.b.blit(tx, ty, tw, th, &self.thumbs[idx]);
                    fu.stroke_round(xf + 6., yf + 6., 204., 76., 5., 1.0, p.border);

                    let name = THEMES[idx].1;
                    fu.text(
                        name,
                        xf + 11.,
                        yf + 98.,
                        12.5,
                        UI,
                        if active { 600 } else { 400 },
                        if active { p.text } else { p.text_sub },
                        -1,
                    );
                    if active {
                        fu.disk(xf + wf - 14., yf + 98., 3.8, p.brand);
                    }
                }
            }
            let dst_x = u.pxi(FLOW_X);
            let dst_y = u.pxi(FLOW_Y);
            let src_y = u.pxi(self.gallery_scroll);
            let view_h = u.pxi(FLOW_H);
            u.b.copy_slice(dst_x, dst_y, &flow_canvas, src_y, view_h);

            // 瀑布流极简圆角滚动条
            let max_s = Self::max_scroll();
            if max_s > 0 {
                let track_x = (FLOW_X + FLOW_W + 7) as f32;
                let track_y = FLOW_Y as f32 + 2.;
                let track_h = FLOW_H as f32 - 4.;
                u.fill_round(track_x, track_y, 5., track_h, 2.5, p.surface_tile);
                let total_h = Self::flow_content_height() as f32;
                let thumb_h = (track_h * (FLOW_H as f32 / total_h)).clamp(28., track_h);
                let ratio = self.gallery_scroll as f32 / max_s as f32;
                let thumb_y = track_y + (track_h - thumb_h) * ratio;
                u.fill_round(track_x, thumb_y, 5., thumb_h, 2.5, p.border_strong);
            }

            // 底部细状态栏
            u.hline(212., 616., 956., p.border);
            let (hint, hcol) = if !self.note.is_empty() {
                (&*self.note, p.warn)
            } else if !live && self.last_status != "仅预览" {
                (&*self.last_status, p.warn)
            } else if let Some(error) = crate::thermal::problem() {
                (error, p.warn)
            } else if live {
                ("正在推屏，关闭窗口将自动收至系统托盘。", p.accent)
            } else {
                ("鼠标滚轮浏览全部 12 套主题，点击即切换。", p.text_sub)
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
                "滚轮  瀑布流浏览     ·     ← →  切换主题     ·     Esc  返回设备列表",
                1146.,
                642.,
                11.5,
                UI,
                400,
                p.text_muted,
                1,
            );
        }
        // 实时副屏画面输出到预览区
        let px = (PREVIEW_X as f32 * scale).round() as i32;
        let py = (PREVIEW_Y as f32 * scale).round() as i32;
        let pw = (PREVIEW_W as f32 * scale).round().max(1.) as u32;
        let ph = (PREVIEW_H as f32 * scale).round().max(1.) as u32;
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
        for (d, s) in self
            .bgra
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(b.bytes().as_chunks::<4>().0.iter())
        {
            d.copy_from_slice(&[s[2], s[1], s[0], 255]);
        }
        self.canvas = Some(b);
        self.dirty = false;
    }
}

#[test]
fn migrate_theme_groups_only_when_needed() -> Result<()> {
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
    assert!(restore_id(20, 9, false, false).is_err());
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
        assert!(!matches!(id, 2 | 4..=8 | 10 | 11));
    }
    assert_eq!(seen.len(), 12);
    assert!(e.scroll_gallery(-500));
    assert_eq!(e.gallery_scroll, 0);
    assert_eq!(e.action_at(FLOW_X + 20, FLOW_Y + 20), Some(Pick(0)));
    assert!(e.scroll_gallery(500));
    assert_eq!(e.gallery_scroll, Editor::max_scroll());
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
