//! 960×360 屏显纯设计感矢量原语与程序化质感底面（零外部位图依赖）。
use crate::canvas::{Canvas, Ink, mix, rgb};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Point, SpreadMode, Stroke, Transform,
};

/// 4 套纯净高级材质程序化底面（供一屏总览默认底图使用，用户仍可自由导入任意自定义背景）：
/// 0: 墨曜深岩, 1: 暖瓷浅纸, 2: 曜黑拉丝金, 3: 深海航电蓝
pub fn studio_surface(id: usize) -> Canvas {
    let mut b = Canvas::frame(0);
    let (base_a, base_b, glow_c, glow_x, glow_y, glow_s, grain_amp) = match id {
        1 => (
            0xf4f2ec, 0xe9e6de, 0xffffff, 0.25_f32, 0.15_f32, 0.22_f32, 1.8_f32,
        ),
        2 => (0x0c0c0f, 0x121114, 0x3b2e1c, 0.82, 0.18, 0.34, 2.2),
        3 => (0x080d16, 0x0e1624, 0x16324d, 0.50, 0.08, 0.42, 2.2),
        _ => (0x0d0f13, 0x12151b, 0x1c2838, 0.18, 0.15, 0.34, 2.0),
    };
    for (i, p) in b.0.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % 960) as f32 / 960.;
        let y = (i / 960) as f32 / 360.;
        let mut c = mix(base_a, base_b, (x * 0.35 + y * 0.65).clamp(0., 1.));
        let dx = (x - glow_x) * 1.4;
        let dy = y - glow_y;
        let g = (-(dx * dx + dy * dy) * 3.8).exp() * glow_s;
        c = mix(c, glow_c, g);
        // 细腻微颗粒纸/阳极氧化铝质感
        let n = (i as u32).wrapping_mul(0x9e3779b9);
        let h = ((n ^ (n >> 16)).wrapping_mul(0x7feb352d) & 255) as f32 / 255. - 0.5;
        let [r, gr, bl] = rgb(c);
        let d = h * grain_amp;
        p[0] = (r as f32 + d).clamp(0., 255.) as u8;
        p[1] = (gr as f32 + d).clamp(0., 255.) as u8;
        p[2] = (bl as f32 + d).clamp(0., 255.) as u8;
    }
    b
}

pub fn rgba_paint(c: Ink, alpha: u8) -> Paint<'static> {
    let [r, g, b] = rgb(c);
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, alpha);
    p
}

pub fn rounded_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.);
    let (a, b) = (x + w, y + h);
    let d = r * 0.448;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(a - r, y);
    p.cubic_to(a - d, y, a, y + d, a, y + r);
    p.line_to(a, b - r);
    p.cubic_to(a, b - d, a - d, b, a - r, b);
    p.line_to(x + r, b);
    p.cubic_to(x + d, b, x, b - d, x, b - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + d, x + d, y, x + r, y);
    p.close();
    p.finish()
}

pub fn fill_path_alpha(b: &mut Canvas, path: &Path, c: Ink, alpha: u8) {
    b.0.fill_path(
        path,
        &rgba_paint(c, alpha),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

pub fn stroke_path_alpha(b: &mut Canvas, path: &Path, w: f32, c: Ink, alpha: u8) {
    b.0.stroke_path(
        path,
        &rgba_paint(c, alpha),
        &Stroke {
            width: w,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn fill_path_grad(
    b: &mut Canvas,
    path: &Path,
    p0: (f32, f32),
    p1: (f32, f32),
    c0: Ink,
    a0: u8,
    c1: Ink,
    a1: u8,
) {
    let [r0, g0, b0] = rgb(c0);
    let [r1, g1, b1] = rgb(c1);
    if let Some(shader) = LinearGradient::new(
        Point::from_xy(p0.0, p0.1),
        Point::from_xy(p1.0, p1.1),
        vec![
            GradientStop::new(0., Color::from_rgba8(r0, g0, b0, a0)),
            GradientStop::new(1., Color::from_rgba8(r1, g1, b1, a1)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        b.0.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn fill_rounded_alpha(b: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, c: Ink, a: u8) {
    if let Some(path) = rounded_path(x, y, w, h, r) {
        fill_path_alpha(b, &path, c, a);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn glass_card(
    b: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    c_top: Ink,
    a_top: u8,
    c_bot: Ink,
    a_bot: u8,
    border: Ink,
    border_a: u8,
) {
    if let Some(path) = rounded_path(x, y, w, h, r) {
        fill_path_grad(b, &path, (x, y), (x, y + h), c_top, a_top, c_bot, a_bot);
        stroke_path_alpha(b, &path, 1.0, border, border_a);
    }
}

pub fn arc_path(cx: f32, cy: f32, r: f32, start_deg: f32, sweep_deg: f32) -> Option<Path> {
    let steps = (sweep_deg.abs() * 0.65).ceil().max(6.) as u32;
    let mut p = PathBuilder::new();
    for i in 0..=steps {
        let a = (start_deg + sweep_deg * i as f32 / steps as f32).to_radians();
        let (si, co) = a.sin_cos();
        let (px, py) = (cx + r * co, cy + r * si);
        if i == 0 {
            p.move_to(px, py);
        } else {
            p.line_to(px, py);
        }
    }
    p.finish()
}

#[allow(clippy::too_many_arguments)]
pub fn ring_arc(
    b: &mut Canvas,
    cx: f32,
    cy: f32,
    r: f32,
    thick: f32,
    ratio: f32,
    start_deg: f32,
    sweep_deg: f32,
    fg: Ink,
    track: Ink,
    track_a: u8,
) {
    if let Some(bg) = arc_path(cx, cy, r, start_deg, sweep_deg) {
        stroke_path_alpha(b, &bg, thick, track, track_a);
    }
    let ratio = ratio.clamp(0., 1.);
    if ratio <= 0.004 {
        return;
    }
    if let Some(p) = arc_path(cx, cy, r, start_deg, sweep_deg * ratio) {
        stroke_path_alpha(b, &p, thick, fg, 250);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn segmented_bar(
    b: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pct: f32,
    segments: usize,
    fg: Ink,
    lead: Ink,
    track: Ink,
) {
    let gap = 2.5;
    let sw = (w - gap * (segments as f32 - 1.)) / segments as f32;
    let lit = ((pct.clamp(0., 100.) / 100.) * segments as f32).round() as usize;
    for i in 0..segments {
        let sx = x + i as f32 * (sw + gap);
        let col = if lit > 0 && i + 1 == lit {
            lead
        } else if i < lit {
            fg
        } else {
            track
        };
        fill_rounded_alpha(b, sx, y, sw, h, 1.5, col, 255);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn gradient_bar(
    b: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pct: f32,
    c0: Ink,
    c1: Ink,
    track: Ink,
    track_a: u8,
) {
    let r = h * 0.5;
    fill_rounded_alpha(b, x, y, w, h, r, track, track_a);
    let fill_w = (w * pct.clamp(0., 100.) / 100.).max(0.);
    if fill_w >= 2.
        && let Some(path) = rounded_path(x, y, fill_w.max(h), h, r)
    {
        fill_path_grad(b, &path, (x, y), (x + w, y), c0, 255, c1, 255);
    }
}

pub fn thermo_icon(b: &mut Canvas, x: f32, y: f32, c: Ink, inner: Ink) {
    b.line(x, y - 7.5, x, y + 3.5, 5.2, c);
    b.disk(x, y + 4.8, 4.4, c);
    b.line(x, y - 7.5, x, y + 3.5, 2.1, inner);
    b.disk(x, y + 4.8, 2.4, inner);
    b.line(x, y - 1.5, x, y + 4.8, 1.5, c);
    b.disk(x, y + 4.8, 1.4, c);
}

pub fn bolt_icon(b: &mut Canvas, x: f32, y: f32, c: Ink) {
    let mut p = PathBuilder::new();
    p.move_to(x + 1.8, y - 8.5);
    for (dx, dy) in [
        (-5.5, 0.8),
        (-0.8, 0.8),
        (-2.4, 8.8),
        (5.5, -1.5),
        (0.8, -1.5),
    ] {
        p.line_to(x + dx, y + dy);
    }
    p.close();
    b.fill(p, c);
}

pub fn wave_icon(b: &mut Canvas, x: f32, y: f32, c: Ink) {
    let mut p = PathBuilder::new();
    p.move_to(x - 8.5, y + 1.);
    for (dx, dy) in [
        (-4.8, 1.),
        (-2.4, -5.8),
        (1.0, 5.8),
        (4.0, -2.0),
        (5.8, 1.),
        (8.5, 1.),
    ] {
        p.line_to(x + dx, y + dy);
    }
    b.outline(p, 1.8, c);
}
