//! 桌面后台管理器专属的 1:1 物理像素 HiDPI 控件库（支持深色 Obsidian 与米白 Warm Cream 双主题）。
use crate::{
    canvas::*,
    editor::{Action, Action::*, Editor, View},
};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Point, SpreadMode, Stroke, Transform,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub sidebar_bg: Ink,
    pub main_bg: Ink,
    pub glow_top: Ink,
    pub glow_mid: Ink,
    pub glow_a_top: u8,
    pub glow_a_mid: u8,
    pub stage_bg: Ink,
    pub surface: Ink,
    pub surface_top: Ink,
    pub surface_bot: Ink,
    pub surface_tile: Ink,
    pub surface_hover: Ink,
    pub surface_active: Ink,
    pub active_top: Ink,
    pub active_bot: Ink,
    pub active_border: Ink,
    pub border: Ink,
    pub border_light: Ink,
    pub border_strong: Ink,
    pub text: Ink,
    pub text_sub: Ink,
    pub text_muted: Ink,
    pub brand: Ink,
    pub brand_top: Ink,
    pub brand_bot: Ink,
    pub brand_dark: Ink,
    pub brand_border: Ink,
    pub brand_text: Ink,
    pub accent: Ink,
    pub focus: Ink,
    pub danger_bg: Ink,
    pub danger_border: Ink,
    pub danger_fg: Ink,
    pub warn: Ink,
    pub toggle_off: Ink,
    pub toggle_knob_on: Ink,
    pub ink_dark: Ink,
}

pub const DARK: Palette = Palette {
    light: false,
    sidebar_bg: 0x0c0e14,
    main_bg: 0x11141c,
    glow_top: 0x1b243b,
    glow_mid: 0x151b2c,
    glow_a_top: 125,
    glow_a_mid: 45,
    stage_bg: 0x090b10,
    surface: 0x171b26,
    surface_top: 0x1c2130,
    surface_bot: 0x151923,
    surface_tile: 0x131722,
    surface_hover: 0x22283a,
    surface_active: 0x1d253a,
    active_top: 0x222c46,
    active_bot: 0x182034,
    active_border: 0x2a395c,
    border: 0x23293a,
    border_light: 0x2f374d,
    border_strong: 0x3a445e,
    text: 0xf3f5f9,
    text_sub: 0x9aa4b8,
    text_muted: 0x646e84,
    brand: 0x5b8cff,
    brand_top: 0x6d9bff,
    brand_bot: 0x4777eb,
    brand_dark: 0x182544,
    brand_border: 0x325294,
    brand_text: 0x6d9bff,
    accent: 0x34d399,
    focus: 0x73a0ff,
    danger_bg: 0x2e171c,
    danger_border: 0x722d39,
    danger_fg: 0xf88492,
    warn: 0xf5b156,
    toggle_off: 0x1a1f2e,
    toggle_knob_on: 0xf3f5f9,
    ink_dark: 0x0a0d14,
};

/// 温润米白亮色主题（Warm Cream / Editorial Light）：零刺眼纯白，柔纸层次与高对比墨字。
pub const LIGHT: Palette = Palette {
    light: true,
    sidebar_bg: 0xefeae0,
    main_bg: 0xf7f3eb,
    glow_top: 0xfffcf6,
    glow_mid: 0xfaf6ee,
    glow_a_top: 210,
    glow_a_mid: 90,
    stage_bg: 0x141720,
    surface: 0xfefcf8,
    surface_top: 0xfffdf9,
    surface_bot: 0xfaf6ee,
    surface_tile: 0xf1ece1,
    surface_hover: 0xe8e2d5,
    surface_active: 0xe6edf9,
    active_top: 0xeaf1fc,
    active_bot: 0xdfe9fa,
    active_border: 0xbcd0f7,
    border: 0xe1dace,
    border_light: 0xffffff,
    border_strong: 0xc9c0b0,
    text: 0x1e222b,
    text_sub: 0x575e6e,
    text_muted: 0x898f9d,
    brand: 0x3b6ef5,
    brand_top: 0x4f7ff7,
    brand_bot: 0x2c5ce0,
    brand_dark: 0xe5edfc,
    brand_border: 0xb8cef8,
    brand_text: 0x2956d1,
    accent: 0x139467,
    focus: 0x3b6ef5,
    danger_bg: 0xfcecef,
    danger_border: 0xf0b5c0,
    danger_fg: 0xc4283c,
    warn: 0xc77708,
    toggle_off: 0xddd6c9,
    toggle_knob_on: 0xffffff,
    ink_dark: 0x141720,
};

pub fn palette(light: bool) -> Palette {
    if light { LIGHT } else { DARK }
}

pub const ACCENT: Ink = DARK.accent;

pub struct Ui<'a> {
    pub b: &'a mut Canvas,
    pub s: f32,
    pub p: Palette,
    dx: f32,
    dy: f32,
}

impl<'a> Ui<'a> {
    pub fn new(b: &'a mut Canvas, scale: f32, light: bool) -> Self {
        Self {
            b,
            s: scale,
            p: palette(light),
            dx: 0.,
            dy: 0.,
        }
    }
    pub fn origin(&mut self, (x, y): (i32, i32)) {
        self.dx = x as f32;
        self.dy = y as f32;
    }
    fn x(&self, x: f32) -> f32 {
        self.px(self.dx + x)
    }
    fn y(&self, y: f32) -> f32 {
        self.px(self.dy + y)
    }
    #[inline]
    pub fn px(&self, v: f32) -> f32 {
        v * self.s
    }
    #[inline]
    pub fn pxi(&self, v: i32) -> i32 {
        (v as f32 * self.s).round() as i32
    }
    fn paint(c: Ink, alpha: u8) -> Paint<'static> {
        let [r, g, bl] = rgb(c);
        let mut p = Paint::default();
        p.set_color_rgba8(r, g, bl, alpha);
        p
    }
    fn color(c: Ink, alpha: u8) -> Color {
        let [r, g, b] = rgb(c);
        Color::from_rgba8(r, g, b, alpha)
    }
    fn rpath(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
        let (x, y, w, h) = (self.x(x), self.y(y), self.px(w), self.px(h));
        let r = self.px(r).min(w * 0.5).min(h * 0.5).max(0.);
        let (a, z) = (x + w, y + h);
        let d = r * 0.448;
        let mut p = PathBuilder::new();
        p.move_to(x + r, y);
        p.line_to(a - r, y);
        p.cubic_to(a - d, y, a, y + d, a, y + r);
        p.line_to(a, z - r);
        p.cubic_to(a, z - d, a - d, z, a - r, z);
        p.line_to(x + r, z);
        p.cubic_to(x + d, z, x, z - d, x, z - r);
        p.line_to(x, y + r);
        p.cubic_to(x, y + d, x + d, y, x + r, y);
        p.close();
        p.finish()
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Ink) {
        let (px, py) = (self.x(x).round() as i32, self.y(y).round() as i32);
        let (pw, ph) = (
            self.x(x + w).round() as i32 - px,
            self.y(y + h).round() as i32 - py,
        );
        if pw > 0 && ph > 0 {
            self.b.rect(px, py, pw, ph, c);
        }
    }
    /// 主工作区背景：支持深空暗色与米白亮色双模式氛围渐变。
    pub fn backdrop(&mut self, e: &Editor) {
        let p = self.p;
        let width = self.b.0.width() as f32 / self.s - 212.;
        self.rect(
            212.,
            0.,
            width,
            self.b.0.height() as f32 / self.s,
            p.main_bg,
        );
        if let Some(path) = self.rpath(212., 0., width, 240., 0.)
            && let Some(shader) = LinearGradient::new(
                Point::from_xy(self.px(500.), 0.),
                Point::from_xy(self.px(500.), self.px(240.)),
                vec![
                    GradientStop::new(0.0, Self::color(p.glow_top, p.glow_a_top)),
                    GradientStop::new(0.55, Self::color(p.glow_mid, p.glow_a_mid)),
                    GradientStop::new(1.0, Self::color(p.main_bg, 0)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )
        {
            let paint = Paint {
                shader,
                ..Default::default()
            };
            self.b.0.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        draw_sidebar(e, self);
        self.hline(212., 54., width, p.border);
        tray_button(e, self);
    }
    pub fn footer(&mut self, e: &Editor) {
        self.origin(e.layout.bottom());
        self.hline(212., 616., (e.layout.width - 212) as f32, self.p.border);
    }
    pub fn hline(&mut self, x: f32, y: f32, w: f32, c: Ink) {
        let px = self.x(x).round() as i32;
        let py = self.y(y).round() as i32;
        let pw = self.x(x + w).round() as i32 - px;
        let thick = (self.s.round() as i32).max(1);
        if pw > 0 {
            self.b.rect(px, py, pw, thick, c);
        }
    }
    pub fn vline(&mut self, x: f32, y: f32, h: f32, c: Ink) {
        let px = self.x(x).round() as i32;
        let py = self.y(y).round() as i32;
        let ph = self.y(y + h).round() as i32 - py;
        let thick = (self.s.round() as i32).max(1);
        if ph > 0 {
            self.b.rect(px, py, thick, ph, c);
        }
    }
    pub fn fill_round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Ink) {
        if let Some(p) = self.rpath(x, y, w, h, r) {
            self.b.0.fill_path(
                &p,
                &Self::paint(c, 255),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn fill_round_vgrad(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, top: Ink, bot: Ink) {
        if let Some(p) = self.rpath(x, y, w, h, r)
            && let Some(shader) = LinearGradient::new(
                Point::from_xy(self.x(x), self.y(y)),
                Point::from_xy(self.x(x), self.y(y + h)),
                vec![
                    GradientStop::new(0.0, Self::color(top, 255)),
                    GradientStop::new(1.0, Self::color(bot, 255)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )
        {
            let paint = Paint {
                shader,
                ..Default::default()
            };
            self.b
                .0
                .fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn fill_round_hgrad(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        left: Ink,
        right: Ink,
    ) {
        if let Some(p) = self.rpath(x, y, w, h, r)
            && let Some(shader) = LinearGradient::new(
                Point::from_xy(self.x(x), self.y(y)),
                Point::from_xy(self.x(x + w), self.y(y)),
                vec![
                    GradientStop::new(0.0, Self::color(left, 255)),
                    GradientStop::new(1.0, Self::color(right, 255)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )
        {
            let paint = Paint {
                shader,
                ..Default::default()
            };
            self.b
                .0
                .fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, c: Ink) {
        if let Some(p) = self.rpath(x, y, w, h, r) {
            self.b.0.stroke_path(
                &p,
                &Self::paint(c, 255),
                &Stroke {
                    width: (width * self.s).max(1.0),
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn box_card(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, bg: Ink, border: Ink) {
        self.fill_round(x, y, w, h, r, bg);
        self.stroke_round(x + 0.5, y + 0.5, w - 1., h - 1., r, 1.0, border);
    }
    /// 微光玻璃浮层卡片（微纵向渐变 + 柔和外框 + 顶部 1px 轻高光）。
    pub fn glass_card(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let p = self.p;
        self.fill_round_vgrad(x, y, w, h, r, p.surface_top, p.surface_bot);
        self.stroke_round(x + 0.5, y + 0.5, w - 1., h - 1., r, 1.0, p.border);
        self.hline(x + r, y + 1., (w - r * 2.).max(0.), p.border_light);
    }
    pub fn disk(&mut self, cx: f32, cy: f32, r: f32, c: Ink) {
        self.b.disk(self.x(cx), self.y(cy), self.px(r), c);
    }
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Ink) {
        self.b.line(
            self.x(x0),
            self.y(y0),
            self.x(x1),
            self.y(y1),
            (w * self.s).max(1.0),
            c,
        );
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        size: f32,
        face: &'static str,
        weight: i32,
        c: Ink,
        align: i32,
    ) -> i32 {
        let px_size = (size * self.s).round().max(9.) as i32;
        // Tiny CJK bitmap strikes lose strokes at compact window sizes.
        if px_size < 13 && !s.is_ascii() {
            return self.b.text(
                s,
                self.x(x).round() as i32,
                self.y(y).round() as i32,
                px_size.max(10),
                face,
                weight,
                c,
                align,
            );
        }
        self.b.text_crisp(
            s,
            self.x(x).round() as i32,
            self.y(y).round() as i32,
            px_size,
            face,
            weight,
            c,
            align,
        )
    }
    /// 现代精致拨片开关（40×20 逻辑像素）。
    pub fn toggle(&mut self, x: f32, y: f32, on: bool) {
        let p = self.p;
        if on {
            self.fill_round_hgrad(x, y, 40., 20., 10., p.brand_bot, p.brand_top);
            self.disk(x + 30., y + 10., 6.8, p.toggle_knob_on);
        } else {
            self.fill_round(x, y, 40., 20., 10., p.toggle_off);
            self.stroke_round(x + 0.5, y + 0.5, 39., 19., 9.5, 1.0, p.border_strong);
            self.disk(x + 10., y + 10., 6.0, p.text_sub);
        }
    }
    /// 极简线性矢量图标（14×14 逻辑尺寸，高分屏下锐利不发虚）。
    pub fn icon(&mut self, kind: Action, cx: f32, cy: f32, c: Ink) {
        let bg = self.p.sidebar_bg;
        match kind {
            TouchPage => {
                self.stroke_round(cx - 6., cy - 5., 12., 10., 3., 1.2, c);
                self.disk(cx, cy, 2.3, c);
            }
            Home => {
                self.stroke_round(cx - 4.2, cy - 4.2, 8.4, 8.4, 1.8, 1.2, c);
                self.fill_round(cx - 1.8, cy - 1.8, 3.6, 3.6, 0.8, c);
                for d in [-2.2, 2.2] {
                    self.line(cx + d, cy - 6.4, cx + d, cy - 4.2, 1.1, c);
                    self.line(cx + d, cy + 4.2, cx + d, cy + 6.4, 1.1, c);
                    self.line(cx - 6.4, cy + d, cx - 4.2, cy + d, 1.1, c);
                    self.line(cx + 4.2, cy + d, cx + 6.4, cy + d, 1.1, c);
                }
            }
            Devices => {
                // 副屏设备管理图标
                self.stroke_round(cx - 6.2, cy - 4.6, 12.4, 8.2, 1.8, 1.2, c);
                self.line(cx - 3.2, cy + 5.6, cx + 3.2, cy + 5.6, 1.2, c);
                self.line(cx, cy + 3.6, cx, cy + 5.6, 1.2, c);
            }
            Settings => {
                self.line(cx - 6., cy - 3.2, cx + 6., cy - 3.2, 1.2, c);
                self.disk(cx + 2., cy - 3.2, 2.0, c);
                self.line(cx - 6., cy + 3.2, cx + 6., cy + 3.2, 1.2, c);
                self.disk(cx - 2., cy + 3.2, 2.0, c);
            }
            Sensors => {
                self.line(cx, cy - 5.5, cx, cy + 2.5, 3.0, c);
                self.disk(cx, cy + 3.8, 3.0, c);
                self.line(cx, cy - 5.0, cx, cy + 2.0, 1.2, bg);
            }
            _ => {}
        }
    }
    /// 品牌微标（28×28 逻辑像素，极光蓝→青玉渐变底）。
    pub fn brand_mark(&mut self, x: f32, y: f32) {
        let p = self.p;
        self.fill_round_vgrad(x, y, 28., 28., 8., p.brand_top, DARK.accent);
        for (dx, dy, w, h) in [
            (6., 9., 3.5, 10.),
            (12.2, 6., 3.5, 16.),
            (18.5, 10.5, 3.5, 7.),
        ] {
            self.fill_round(x + dx, y + dy, w, h, 1.5, p.ink_dark);
        }
    }
}

/// 顶栏右侧：明暗外观切换按钮（x=962..1038） + 收至托盘按钮（x=1046..1146）。
fn tray_button(e: &Editor, u: &mut Ui<'_>) {
    u.origin(e.layout.right());
    let p = u.p;
    // 1) 亮色（米白）/ 深色 模式切换按钮
    {
        if e.focus == Some(ToggleUiMode) {
            u.stroke_round(960., 10., 80., 34., 9., 1.5, p.focus);
        }
        let hover = e.hover == Some(ToggleUiMode);
        u.box_card(
            962.,
            12.,
            76.,
            30.,
            8.,
            if hover { p.surface_hover } else { p.surface },
            if hover { p.border_strong } else { p.border },
        );
        if e.ui_light {
            // 当前米白亮色 -> 显示月亮图标提示切深色
            u.disk(981., 27., 5., p.brand);
            u.disk(
                983.5,
                25.5,
                4.2,
                if hover { p.surface_hover } else { p.surface },
            );
            u.text("深色", 1013., 27., 12., UI, 500, p.text, 0);
        } else {
            // 当前深色 -> 显示太阳图标提示切米白亮色
            u.disk(981., 27., 3.6, p.warn);
            for (dx, dy) in [
                (0., -6.2),
                (0., 6.2),
                (-6.2, 0.),
                (6.2, 0.),
                (-4.4, -4.4),
                (4.4, 4.4),
                (-4.4, 4.4),
                (4.4, -4.4),
            ] {
                u.disk(981. + dx, 27. + dy, 0.9, p.warn);
            }
            u.text("亮色", 1013., 27., 12., UI, 500, p.text, 0);
        }
    }
    // 2) 收至托盘
    if e.focus == Some(Tray) {
        u.stroke_round(1044., 10., 104., 34., 9., 1.5, p.focus);
    }
    let hover = e.hover == Some(Tray);
    u.box_card(
        1046.,
        12.,
        100.,
        30.,
        8.,
        if hover { p.surface_hover } else { p.surface },
        if hover { p.border_strong } else { p.border },
    );
    u.text("收至托盘", 1096., 27., 12.5, UI, 500, p.text, 0);
    u.origin((0, 0));
}

/// 左侧固定导航栏与底部设备推屏控制卡（x = 0..212）。
fn draw_sidebar(e: &Editor, u: &mut Ui<'_>) {
    let p = u.p;
    let (status, push, waiting, cpu_temp) = {
        let s = e.hub.get();
        (s.status.clone(), s.push, s.parked, s.stats.cpu_temp)
    };
    let live = push && !waiting && status == "正在推屏";

    let height = u.b.0.height() as f32 / u.s;
    u.rect(0., 0., 212., height, p.sidebar_bg);
    u.vline(212., 0., height, p.border);

    // 品牌头
    u.brand_mark(20., 20.);
    u.text("PaneLite", 58., 29., 15., UI, 600, p.text, -1);
    u.text(
        concat!("v", env!("CARGO_PKG_VERSION")),
        58.,
        46.,
        11.,
        NUM,
        400,
        p.text_muted,
        -1,
    );

    draw_nav_item(
        e,
        u,
        TouchPage,
        12.,
        65.,
        188.,
        32.,
        "触控测试",
        e.view == View::Touch,
        Some(if e.touch.ready { p.accent } else { p.brand }),
    );
    draw_nav_item(
        e,
        u,
        Home,
        12.,
        106.,
        188.,
        32.,
        "硬件概览",
        e.view == View::Home,
        None,
    );
    let dev_active = matches!(e.view, View::Devices | View::Gallery);
    draw_nav_item(
        e,
        u,
        Devices,
        12.,
        140.,
        188.,
        32.,
        "设备管理",
        dev_active,
        None,
    );
    u.fill_round(
        168.,
        147.,
        24.,
        18.,
        9.,
        if dev_active { p.brand_dark } else { p.surface },
    );
    u.text(
        "1",
        180.,
        156.,
        11.,
        NUM,
        600,
        if dev_active { p.brand_text } else { p.text_sub },
        0,
    );

    u.text("系统与设置", 20., 183., 11., UI, 600, p.text_muted, -1);
    let sensor_dot = if e.thermal_live() {
        Some(p.accent)
    } else if e.service {
        Some(p.warn)
    } else {
        None
    };
    draw_nav_item(
        e,
        u,
        Settings,
        12.,
        194.,
        188.,
        34.,
        "常驻与设置",
        e.view == View::Resident,
        None,
    );
    draw_nav_item(
        e,
        u,
        Sensors,
        12.,
        230.,
        188.,
        34.,
        "CPU 温度服务",
        e.view == View::Temperature,
        sensor_dot,
    );

    u.text("屏幕输出", 20., 286., 11., UI, 600, p.text_muted, -1);
    let (motion, interval, light, flip, color) = {
        let s = e.hub.get();
        (s.motion, s.interval, s.theme.light, s.flip, s.color)
    };
    for (i, (act, label)) in [
        (Smooth, "动效"),
        (Rate, "刷新间隔"),
        (Light, "屏幕亮度"),
        (Flip, "翻转 180°"),
        (Color, "屏幕调色"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 304. + i as f32 * 40.;
        let active = act == Color && e.view == View::Color;
        if e.focus == Some(act) {
            u.stroke_round(12., y, 188., 38., 8., 1.5, p.focus);
        }
        if active {
            u.fill_round(12., y, 188., 38., 8., p.surface_active);
            u.fill_round(14., y + 9., 3., 20., 1.5, p.brand);
        } else if e.hover == Some(act) {
            u.fill_round(14., y + 1., 184., 36., 7., p.surface_hover);
        }
        u.text(
            label,
            24.,
            y + 19.,
            13.,
            UI,
            if active { 600 } else { 500 },
            if active { p.text } else { p.text_sub },
            -1,
        );
        match act {
            Smooth | Flip => u.toggle(146., y + 9., if act == Smooth { motion } else { flip }),
            Color => {
                let custom = !color.is_default();
                let (bg, bd, fg) = if custom {
                    (p.brand_dark, p.brand_border, p.brand_text)
                } else {
                    (p.surface, p.border, p.text_sub)
                };
                u.box_card(119., y + 5., 67., 28., 7., bg, bd);
                u.text(color.summary(), 152.5, y + 19., 11.5, UI, 500, fg, 0);
            }
            _ => {
                let val = if act == Rate {
                    format!("{interval} 秒")
                } else {
                    format!("{light}%")
                };
                u.box_card(119., y + 5., 67., 28., 7., p.surface, p.border);
                u.text(&val, 147., y + 19., 12., UI, 500, p.text, 0);
                u.line(171., y + 17., 175., y + 21., 1.3, p.text_sub);
                u.line(175., y + 21., 179., y + 17., 1.3, p.text_sub);
            }
        }
    }

    // 底部设备推屏卡片
    u.origin(e.layout.bottom());
    u.glass_card(12., 520., 188., 134., 12.);
    let (st_col, st_txt) = if live {
        (p.accent, "正在推屏")
    } else if waiting {
        (p.warn, "等待重连")
    } else if push {
        (p.brand, "正在连接")
    } else {
        (p.text_muted, "仅预览")
    };
    u.disk(28., 542., 3.8, st_col);
    u.text(
        st_txt,
        40.,
        542.,
        13.,
        UI,
        600,
        if live { p.accent } else { p.text },
        -1,
    );
    u.text("VK03", 186., 542., 11., NUM, 600, p.text_muted, 1);

    let sub = match cpu_temp {
        Some(t) => format!("960×360 · CPU {t}°C"),
        None => "960×360 · USB 副屏".into(),
    };
    u.text(&sub, 24., 566., 12., NUM, 400, p.text_sub, -1);

    // 侧边栏主推屏按钮 (Push: 24, 598, 164, 38)
    let p_hover = e.hover == Some(Push);
    let p_focus = e.focus == Some(Push);
    if p_focus {
        u.stroke_round(21., 595., 170., 44., 11., 1.5, p.focus);
    }
    if push {
        let bg = if p_hover {
            mix(p.danger_bg, 0xffffff, 0.08)
        } else {
            p.danger_bg
        };
        u.box_card(24., 598., 164., 38., 9., bg, p.danger_border);
        u.fill_round(61., 612., 10., 10., 2.5, p.danger_fg);
        u.text("停止推屏", 114., 617., 13.5, UI, 600, p.danger_fg, 0);
    } else {
        let (top, bot) = if p_hover {
            (
                mix(p.brand_top, 0xffffff, 0.1),
                mix(p.brand_bot, 0xffffff, 0.1),
            )
        } else {
            (p.brand_top, p.brand_bot)
        };
        u.fill_round_vgrad(24., 598., 164., 38., 9., top, bot);
        u.stroke_round(24.5, 598.5, 163., 37., 9., 1.0, p.brand_top);
        let mut pb = PathBuilder::new();
        pb.move_to(u.x(63.), u.y(611.));
        pb.line_to(u.x(73.), u.y(617.));
        pb.line_to(u.x(63.), u.y(623.));
        pb.close();
        u.b.fill(pb, 0xffffff);
        u.text("开始推屏", 114., 617., 13.5, UI, 600, 0xffffff, 0);
    }
    u.origin((0, 0));
}

#[allow(clippy::too_many_arguments)]
fn draw_nav_item(
    e: &Editor,
    u: &mut Ui<'_>,
    action: Action,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    active: bool,
    dot: Option<Ink>,
) {
    let p = u.p;
    let hover = e.hover == Some(action);
    let focus = e.focus == Some(action);
    if focus {
        u.stroke_round(x - 2., y - 2., w + 4., h + 4., 9., 1.5, p.focus);
    }
    if active {
        u.fill_round(x, y, w, h, 8., p.surface_active);
        u.stroke_round(x + 0.5, y + 0.5, w - 1., h - 1., 8., 1.0, p.active_border);
        u.fill_round(x + 2.5, y + 8., 3., h - 16., 1.5, p.brand);
    } else if hover {
        u.fill_round(x, y, w, h, 8., p.surface_hover);
    }
    let ic = if active {
        p.brand_text
    } else if hover {
        p.text
    } else {
        p.text_sub
    };
    let fg = if active || hover { p.text } else { p.text_sub };
    u.icon(action, x + 22., y + h * 0.5, ic);
    u.text(
        label,
        x + 40.,
        y + h * 0.5,
        13.5,
        UI,
        if active { 600 } else { 400 },
        fg,
        -1,
    );
    if let Some(dc) = dot {
        u.disk(x + w - 16., y + h * 0.5, 3.2, dc);
    }
}
