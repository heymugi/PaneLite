//! 一屏总览。两格大仪表和八格小读数共用同一组固定坐标。
use crate::{canvas::*, gfx, motion::Motion, skins::Theme, stats::*};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Point,
    SpreadMode, Stroke, Transform,
};

const LEGACY_FIRST: usize = 8;
pub const FIRST: usize = 9;
pub fn active(id: usize) -> bool {
    id == FIRST
}
const SAMPLES: usize = 32;
const POSITIONS: [(i32, i32); 10] = [
    (0, 0),
    (320, 0),
    (640, 0),
    (640, 90),
    (640, 180),
    (0, 180),
    (320, 180),
    (0, 270),
    (320, 270),
    (640, 270),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Desk {
    pub shade: u8,
    pub soft: bool,
}
impl Default for Desk {
    fn default() -> Self {
        Self {
            shade: 45,
            soft: false,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct History {
    lines: [[Value; SAMPLES]; 2],
}
impl History {
    pub fn append(&mut self, s: Stats) {
        for (series, v) in self.lines.iter_mut().zip([s.cpu, s.gpu]) {
            series.rotate_left(1);
            series[SAMPLES - 1] = v.filter(|n| *n <= 100);
        }
    }
    pub fn moving(&self) -> bool {
        self.lines
            .iter()
            .any(|v| v.windows(2).any(|w| w[0] != w[1]))
    }
    pub fn series(&self, idx: usize) -> &[Value; SAMPLES] {
        &self.lines[idx.min(1)]
    }
}

#[derive(Clone, Copy)]
struct Palette {
    accents: [Ink; 2],
    text: Ink,
    muted: Ink,
    track: Ink,
    card_top: Ink,
    card_bot: Ink,
    card_a_top: u8,
    card_a_bot: u8,
    border: Ink,
    border_a: u8,
    light_mode: bool,
}

fn palette(theme: &Theme) -> Palette {
    let idx = theme.id.saturating_sub(LEGACY_FIRST);
    let paper_light = idx == 1 && theme.art.is_none() && theme.desk.shade <= 55;
    if paper_light {
        return Palette {
            accents: [0xd93c28, 0x2b59c3],
            text: 0x1c1e22,
            muted: 0x6f6e69,
            track: 0xd9d5cb,
            card_top: 0xfbfaf6,
            card_bot: 0xf4f1ea,
            card_a_top: 235,
            card_a_bot: 235,
            border: 0xd5d0c6,
            border_a: 220,
            light_mode: true,
        };
    }
    match idx {
        1 => Palette {
            accents: [0xff785a, 0x7ba4ff],
            text: 0xf4f5f7,
            muted: 0x9aa2b1,
            track: 0x2b303a,
            card_top: 0x191b20,
            card_bot: 0x14161a,
            card_a_top: 210,
            card_a_bot: 205,
            border: 0xffffff,
            border_a: 28,
            light_mode: false,
        },
        2 => Palette {
            accents: [0xdfc08b, 0x98b4d8],
            text: 0xf6f4ef,
            muted: 0x9a968e,
            track: 0x2a2926,
            card_top: 0x171618,
            card_bot: 0x111113,
            card_a_top: 215,
            card_a_bot: 210,
            border: 0xdfc08b,
            border_a: 42,
            light_mode: false,
        },
        3 => Palette {
            accents: [0x36d6e7, 0x3de09a],
            text: 0xedf4fc,
            muted: 0x8094b0,
            track: 0x1f2b3d,
            card_top: 0x111927,
            card_bot: 0x0c121d,
            card_a_top: 215,
            card_a_bot: 210,
            border: 0x36d6e7,
            border_a: 42,
            light_mode: false,
        },
        _ => Palette {
            accents: [0x3ecf8e, 0x7da4f8],
            text: 0xf2f4f8,
            muted: 0x8e96a6,
            track: 0x262a34,
            card_top: 0x17191f,
            card_bot: 0x121419,
            card_a_top: 215,
            card_a_bot: 210,
            border: 0xffffff,
            border_a: 26,
            light_mode: false,
        },
    }
}

pub fn background(theme: &Theme) -> Canvas {
    let mut b = if let Some(p) = &theme.art {
        if p.0.width() == 960 && p.0.height() == 360 {
            Canvas(p.0.clone())
        } else {
            let mut enlarged = Canvas::frame(0);
            enlarged.blit(0, 0, 960, 360, p);
            enlarged
        }
    } else {
        gfx::studio_surface(theme.id.saturating_sub(LEGACY_FIRST))
    };
    if theme.desk.soft {
        let mut small = Canvas::new(160, 60, 0);
        let w = small.0.width() as usize;
        for (i, p) in small
            .0
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let mut sum = [0u32; 3];
            for y in 0..6 {
                for x in 0..6 {
                    let a = ((i / w * 6 + y) * 960 + (i % w) * 6 + x) * 4;
                    for (j, v) in sum.iter_mut().enumerate() {
                        *v += b.bytes()[a + j] as u32;
                    }
                }
            }
            for j in 0..3 {
                p[j] = (sum[j] / 36) as u8;
            }
        }
        b.blit(0, 0, 960, 360, &small);
    }
    let pal = palette(theme);
    let shade = theme.desk.shade as f32 / 100.;
    let tint = if pal.light_mode {
        [244., 242., 236.]
    } else {
        match theme.id.saturating_sub(LEGACY_FIRST) {
            2 => [10., 10., 12.],
            3 => [6., 11., 19.],
            _ => [10., 12., 16.],
        }
    };
    let scale = if theme.art.is_none() {
        0.15
    } else if pal.light_mode {
        0.34
    } else {
        0.62
    };
    for (i, p) in b.0.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let v = (i / 960) as f32 / 360.;
        let strength = (shade * scale * (0.88 + 0.22 * v)).clamp(0., 0.88);
        for j in 0..3 {
            p[j] = (p[j] as f32 * (1. - strength) + tint[j] * strength) as u8;
        }
    }
    for (i, &(x, y)) in POSITIONS.iter().enumerate() {
        module_card(&mut b, x, y, i < 2, pal);
    }
    b
}

// Premultiplied cover baked once for the movie. Keep glass controls legible on bright footage.
pub fn film_cover(theme: &Theme) -> Canvas {
    let mut b = Canvas::frame(0);
    let tint = theme.desk.shade as u32 * 158 / 100;
    for px in b.0.data_mut().as_chunks_mut::<4>().0 {
        *px = [
            (10 * tint / 255) as u8,
            (12 * tint / 255) as u8,
            (16 * tint / 255) as u8,
            tint as u8,
        ];
    }
    let mut pal = palette(theme);
    pal.card_a_top = 148;
    pal.card_a_bot = 164;
    for (i, &(x, y)) in POSITIONS.iter().enumerate() {
        module_card(&mut b, x, y, i < 2, pal);
    }
    b
}
fn module_card(b: &mut Canvas, x: i32, y: i32, tall: bool, pal: Palette) {
    let h = if tall { 168. } else { 78. };
    gfx::glass_card(
        b,
        x as f32 + 7.,
        y as f32 + 6.,
        306.,
        h,
        13.,
        pal.card_top,
        pal.card_a_top,
        pal.card_bot,
        pal.card_a_bot,
        pal.border,
        pal.border_a,
    );
}

fn label(b: &mut Canvas, name: &str, x: i32, y: i32, c: Ink) {
    b.text(name, x, y, 17, UI, 500, c, -1);
}
fn right(b: &mut Canvas, v: &str, x: i32, y: i32, size: i32, c: Ink) {
    b.text(v, x, y, size, DIN, 600, c, 1);
}
fn fmt(v: Value, suffix: &str) -> String {
    v.map_or("–".into(), |v| format!("{v}{suffix}"))
}

fn path_arc(x: f32, y: f32, r: f32, ratio: f32) -> (PathBuilder, f32, f32) {
    let mut p = PathBuilder::new();
    let (mut px, mut py) = (x, y);
    let segments = (60. * ratio).ceil().max(1.) as u32;
    for i in 0..=segments {
        let angle = (130. + 280. * ratio * i as f32 / segments as f32).to_radians();
        let (si, co) = angle.sin_cos();
        px = x + r * co;
        py = y + r * si;
        if i == 0 {
            p.move_to(px, py);
        } else {
            p.line_to(px, py);
        }
    }
    (p, px, py)
}

fn halo_path(b: &mut Canvas, p: &tiny_skia::Path, c: Ink, width: f32, light_mode: bool) {
    let [r, g, blue] = rgb(c);
    let mut paint = Paint::default();
    let layers: [(f32, u8); 3] = if light_mode {
        [(width + 5., 26), (width + 2., 55), (width, 245)]
    } else {
        [(width + 9., 18), (width + 4., 38), (width, 245)]
    };
    for (size, alpha) in layers {
        paint.set_color_rgba8(r, g, blue, alpha);
        b.0.stroke_path(
            p,
            &paint,
            &Stroke {
                width: size,
                line_join: LineJoin::Round,
                line_cap: LineCap::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn gauge(b: &mut Canvas, x: i32, y: i32, c: Ink, pal: Palette, m: Motion, a: Value, z: Value) {
    let cx = x as f32;
    let cy = y as f32;
    b.outline(path_arc(cx, cy, 50., 1.).0, 5.5, pal.track);
    if z.is_some() {
        let f = (m.blend(a, z) / 100.).clamp(0., 1.);
        let (p, px, py) = path_arc(cx, cy, 50., f);
        if f > 0.
            && let Some(p) = p.finish()
        {
            halo_path(b, &p, c, 5.5, pal.light_mode);
        }
        if pal.light_mode {
            b.disk(px, py, 4.4, c);
            b.disk(px, py, 2.0, 0xffffff);
        } else {
            b.light(px, py, c, 1.05);
        }
    }
    let big = a.unwrap_or(0) >= 100 || z.unwrap_or(0) >= 100;
    b.rolling(
        m,
        a,
        z,
        x,
        y - 4,
        if big { 44 } else { 56 },
        DIN,
        pal.text,
        0,
    );
    b.text("%", x, y + 35, 19, DIN, 600, c, 0);
}

fn icon(b: &mut Canvas, x: i32, y: i32, id: usize, c: Ink, inner: Ink) {
    let (x, y) = (x as f32, y as f32);
    match id {
        0 => gfx::thermo_icon(b, x, y, c, inner),
        1 => gfx::bolt_icon(b, x, y, c),
        _ => gfx::wave_icon(b, x, y, c),
    }
}

#[allow(clippy::too_many_arguments)]
fn sensor(b: &mut Canvas, x: i32, y: i32, c: Ink, pal: Palette, cpu: bool, m: Motion, s: Stats) {
    let (a, z, temp, watts, hz, model) = if cpu {
        (
            m.from.cpu,
            m.to.cpu,
            s.cpu_temp,
            s.cpu_w,
            s.cpu_mhz,
            cpu_model(),
        )
    } else {
        (m.from.gpu, m.to.gpu, s.temp, s.power, s.core, gpu_model())
    };
    gfx::fill_rounded_alpha(b, x as f32 + 18., y as f32 + 20., 3.5, 17., 1.7, c, 250);
    b.text(
        if cpu { "CPU" } else { "GPU" },
        x + 28,
        y + 28,
        22,
        DIN,
        700,
        c,
        -1,
    );
    right(b, model, x + 296, y + 28, 17, pal.muted);
    gauge(b, x + 84, y + 111, c, pal, m, a, z);
    if cpu && temp.is_none() {
        label(b, crate::counters::topology(), x + 162, y + 73, pal.muted);
    } else {
        icon(b, x + 164, y + 73, 0, c, pal.card_top);
        right(b, &fmt(temp, " °C"), x + 296, y + 73, 27, pal.text);
    }
    if cpu && watts.is_none() {
        b.text("内存", x + 158, y + 110, 15, UI, 500, pal.muted, -1);
        right(
            b,
            &fmt(s.ram_speed, " MT/s"),
            x + 296,
            y + 110,
            18,
            pal.text,
        );
    } else {
        icon(b, x + 164, y + 110, 1, c, pal.card_top);
        right(b, &fmt(watts, " W"), x + 296, y + 110, 26, pal.text);
    }
    icon(b, x + 164, y + 146, 2, c, pal.card_top);
    right(b, &fmt(hz, " MHz"), x + 296, y + 146, 22, pal.text);
}

#[allow(clippy::too_many_arguments)]
fn wave(
    b: &mut Canvas,
    x: i32,
    y: i32,
    c: Ink,
    pal: Palette,
    data: &[Value; SAMPLES],
    t: f32,
    cpu: bool,
) {
    let left = (x + 22) as f32;
    let right = (x + 296) as f32;
    let base = (y + 72) as f32;
    let height = 38.;
    let peak = data.iter().flatten().max().copied().unwrap_or(0);
    let max = match peak {
        0..=10 => 10.,
        11..=25 => 25.,
        26..=50 => 50.,
        _ => 100.,
    };
    let step = (right - left) / (SAMPLES - 2) as f32;
    b.text(
        if cpu { "CPU 曲线" } else { "GPU 曲线" },
        x + 22,
        y + 19,
        13,
        UI,
        600,
        c,
        -1,
    );
    if data.iter().any(Option::is_some) {
        b.text(
            &format!("峰值 {peak}%"),
            x + 296,
            y + 19,
            13,
            UI,
            500,
            pal.muted,
            1,
        );
    }
    let [r, g, blue] = rgb(c);
    let mut grid = Paint::default();
    grid.set_color_rgba8(r, g, blue, if pal.light_mode { 55 } else { 36 });
    if let Some(rect) = tiny_skia::Rect::from_xywh(left, base + 3., right - left, 1.) {
        b.0.fill_rect(rect, &grid, Transform::identity(), None);
    }
    let mut points = [(0., 0.); SAMPLES];
    let mut n = 0;
    for (i, v) in data.iter().enumerate() {
        let Some(v) = v else {
            if n > 0 {
                trace(b, &points[..n], c, base, pal.light_mode);
                n = 0;
            }
            continue;
        };
        let mut val = *v as f32;
        let mut px = left + step * (i as f32 - t);
        if i == 0 {
            if let Some(v2) = data[1] {
                val += t * (v2 as f32 - val);
            } else {
                continue;
            }
            px = left;
        } else if i == SAMPLES - 1 {
            if let Some(prev) = data[i - 1] {
                val = (prev as f32) * (1. - t) + val * t;
            }
            px = right;
        }
        if px > right + 0.01 {
            continue;
        }
        let py = base - height * val / max;
        if n > 0 && px - points[n - 1].0 < 0.01 {
            n -= 1;
        }
        points[n] = (px, py);
        n += 1;
    }
    if n > 0 {
        trace(b, &points[..n], c, base, pal.light_mode);
        if data[SAMPLES - 1].is_some() {
            let (px, py) = points[n - 1];
            if pal.light_mode {
                b.disk(px, py, 3.6, c);
                b.disk(px, py, 1.6, 0xffffff);
            } else {
                b.light(px, py, c, 0.85);
            }
        }
    }
    if data.iter().flatten().count() < 2 {
        b.text("等待采样", x + 22, y + 48, 15, UI, 400, pal.muted, -1);
    } else {
        let mut p = Paint::default();
        p.set_color_rgba8(r, g, blue, if pal.light_mode { 55 } else { 42 });
        for j in 0..27 {
            if let Some(rect) =
                tiny_skia::Rect::from_xywh(left + j as f32 * 10., base - height * 0.5, 3., 1.)
            {
                b.0.fill_rect(rect, &p, Transform::identity(), None);
            }
        }
    }
}

fn trace(b: &mut Canvas, points: &[(f32, f32)], c: Ink, base: f32, light_mode: bool) {
    if points.len() < 2 {
        return;
    }
    let mut p = PathBuilder::new();
    p.move_to(points[0].0, points[0].1);
    for pair in points.windows(2) {
        let ((x, y), (x2, y2)) = (pair[0], pair[1]);
        let mid = (x + x2) * 0.5;
        p.cubic_to(mid, y, mid, y2, x2, y2);
    }
    let mut fill = p.clone();
    let Some(line) = p.finish() else { return };
    let [red, green, blue] = rgb(c);
    fill.line_to(points.last().unwrap().0, base + 3.);
    fill.line_to(points[0].0, base + 3.);
    fill.close();
    let mut paint = Paint::default();
    if let Some(shader) = LinearGradient::new(
        Point::from_xy(0., base - 46.),
        Point::from_xy(0., base + 3.),
        vec![
            GradientStop::new(
                0.,
                Color::from_rgba8(red, green, blue, if light_mode { 95 } else { 115 }),
            ),
            GradientStop::new(1., Color::from_rgba8(red, green, blue, 6)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        paint.shader = shader;
        if let Some(area) = fill.finish() {
            b.0.fill_path(
                &area,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    halo_path(b, &line, c, 2., light_mode);
}

#[allow(clippy::too_many_arguments)]
fn pair_row(
    b: &mut Canvas,
    x: i32,
    y: i32,
    c: Ink,
    pal: Palette,
    labels: [&str; 2],
    values: [[String; 3]; 2],
) {
    for (i, parts) in values.iter().enumerate() {
        let yy = y + 27 + i as i32 * 33;
        b.text(labels[i], x + 22, yy, 16, UI, 600, c, -1);
        let short = parts[2].is_empty() || parts[2] == "–";
        right(
            b,
            &parts[0],
            x + if short { 144 } else { 110 },
            yy,
            19,
            pal.text,
        );
        right(
            b,
            &parts[1],
            x + if short { 296 } else { 224 },
            yy,
            18,
            pal.text,
        );
        if !short {
            right(b, &parts[2], x + 296, yy, 18, pal.muted);
        }
    }
}

fn clock(b: &mut Canvas, x: i32, y: i32, t: Time, c: Ink, pal: Palette) {
    b.text(&t.clock(), x + 22, y + 46, 56, DIN, 700, pal.text, -1);
    b.text(
        &format!("{:02}", t.second),
        x + 174,
        y + 38,
        28,
        DIN,
        600,
        c,
        -1,
    );
    right(
        b,
        &format!("{:02}.{:02}", t.month, t.day),
        x + 296,
        y + 32,
        22,
        pal.text,
    );
    b.text(
        ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][t.weekday as usize],
        x + 296,
        y + 58,
        16,
        DIN,
        600,
        c,
        1,
    );
}

#[allow(clippy::too_many_arguments)]
fn capacity(b: &mut Canvas, x: i32, y: i32, c: Ink, pal: Palette, ram: bool, s: Stats, m: Motion) {
    let (a, z, used, total) = if ram {
        (m.from.ram, m.to.ram, s.ram_used, s.ram_total)
    } else {
        (m.from.vram, m.to.vram, s.vram_used, s.vram_total)
    };
    b.text(
        if ram { "RAM" } else { "VRAM" },
        x + 22,
        y + 25,
        19,
        DIN,
        700,
        c,
        -1,
    );
    if ram
        && s.cpu_w.is_some()
        && let Some(mt) = s.ram_speed
    {
        b.text(&mt.to_string(), x + 74, y + 26, 15, DIN, 500, pal.muted, -1);
    }
    let amounts = match (used, total) {
        (Some(a), Some(t)) => format!("{:.1} / {:.1} GiB", a as f64 / 1024., t as f64 / 1024.),
        _ => "–".into(),
    };
    right(b, &amounts, x + 296, y + 25, 19, pal.text);
    if z.is_some() {
        if pal.light_mode {
            gfx::segmented_bar(
                b,
                (x + 22) as f32,
                (y + 50) as f32,
                206.,
                8.,
                m.blend(a, z),
                20,
                c,
                c,
                pal.track,
            );
        } else {
            let end_c = mix(c, pal.accents[1], 0.25);
            gfx::gradient_bar(
                b,
                (x + 22) as f32,
                (y + 52) as f32,
                206.,
                7.,
                m.blend(a, z),
                c,
                end_c,
                pal.track,
                180,
            );
        }
    } else {
        b.rounded(x + 22, y + 52, 206, 7, 3, pal.track);
    }
    right(
        b,
        &fmt(if ram { s.ram } else { s.vram }, "%"),
        x + 296,
        y + 55,
        23,
        pal.text,
    );
}

fn rate(v: Value) -> String {
    match v {
        None => "–".into(),
        Some(n) if n < 1024 => format!("{n} KiB/s"),
        Some(n) if n < 102400 => format!("{:.1} MiB/s", n as f64 / 1024.),
        Some(n) if n < 1048576 => format!("{:.0} MiB/s", n as f64 / 1024.),
        Some(n) => format!("{:.1} GiB/s", n as f64 / 1048576.),
    }
}

fn io(b: &mut Canvas, x: i32, y: i32, pal: Palette, s: Stats) {
    for (i, (label1, a, label2, d)) in [
        ("下载", s.rx, "上传", s.tx),
        ("读取", s.disk_read, "写入", s.disk_write),
    ]
    .iter()
    .enumerate()
    {
        let yy = y + 27 + i as i32 * 33;
        b.text(label1, x + 22, yy, 15, UI, 600, pal.accents[0], -1);
        right(b, &rate(*a), x + 153, yy, 17, pal.text);
        b.text(label2, x + 170, yy, 15, UI, 600, pal.accents[1], -1);
        right(b, &rate(*d), x + 296, yy, 17, pal.text);
    }
}

pub fn draw(b: &mut Canvas, theme: &Theme, series: &History, m: Motion, t: Time) {
    let s = m.values();
    let pal = palette(theme);
    let colors = pal.accents;
    for (i, &(x, y)) in POSITIONS.iter().enumerate() {
        match i {
            0 | 1 => sensor(b, x, y, colors[i], pal, i == 0, m, s),
            2 => clock(b, x, y, t, colors[0], pal),
            3 | 4 => capacity(b, x, y, colors[i - 3], pal, i == 3, s, m),
            5 | 6 => wave(
                b,
                x,
                y,
                colors[i - 5],
                pal,
                &series.lines[i - 5],
                m.t,
                i == 5,
            ),
            7 => pair_row(
                b,
                x,
                y,
                colors[0],
                pal,
                ["P 核", "E 核"],
                [
                    [
                        fmt(s.p_load, "%"),
                        fmt(s.p_mhz, " MHz"),
                        fmt(s.p_temp, " °C"),
                    ],
                    [
                        fmt(s.e_load, "%"),
                        fmt(s.e_mhz, " MHz"),
                        fmt(s.e_temp, " °C"),
                    ],
                ],
            ),
            8 => pair_row(
                b,
                x,
                y,
                colors[1],
                pal,
                ["风扇", "显存"],
                [
                    [fmt(s.fan, "%"), fmt(s.rpm, " RPM"), "".into()],
                    [
                        fmt(s.mem_busy, "%"),
                        fmt(s.mem_clock, " MHz"),
                        fmt(s.mem_temp, " °C"),
                    ],
                ],
            ),
            _ => io(b, x, y, pal, s),
        }
    }
}

#[test]
fn live_series_does_not_invent_or_bridge_missing_samples() {
    let mut hist = History::default();
    assert!(!hist.moving());
    for n in 0..42 {
        hist.append(Stats {
            cpu: Some(n),
            gpu: if n == 40 { None } else { Some(5) },
            ..Stats::default()
        });
    }
    assert_eq!(hist.lines[0][0], Some(10));
    assert_eq!(hist.lines[1][30], None);
    assert_eq!(hist.lines[0][31], Some(41));
}
#[test]
fn highlighted_tip_follows_levels() {
    for f in [0., 25., 50., 75., 100.] {
        let mut b = Canvas::new(130, 36, 0);
        b.meter(12, 14, 106, f, 0x00aaca, 0x141414);
        let x = 15 + f as usize;
        let offset = (17 * 130 + x) * 4;
        assert_eq!(b.bytes()[offset..offset + 3], [255, 255, 255]);
    }
}
