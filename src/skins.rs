//! 15 fixed themes. Keep the on-disk IDs stable across UI changes.
use crate::{canvas::*, gfx, motion::Motion, panorama::History, stats::*};
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Point,
    SpreadMode, Stroke, Transform,
};

pub const THEMES: [(usize, &str); 12] = [
    (12, "刊格 · 暖纸"),
    (13, "刊格 · 墨岩"),
    (14, "精工 · 曜黑"),
    (15, "精工 · 暖石"),
    (16, "星夜 · 画室"),
    (17, "荧光 · ES03"),
    (18, "莫兰迪 · 燕麦"),
    (19, "莫兰迪 · 暮灰"),
    (9, "暖瓷 · 浅灰"),
    (0, "瑞格 · 暗岩"),
    (1, "白瓷 · 刊物"),
    (3, "墨金 · 奢雅"),
];

pub fn tracks_history(id: usize) -> bool {
    matches!(id, 3 | 9 | 14 | 15 | 17 | 18)
}

#[derive(Clone, Default)]
pub struct Theme {
    pub id: usize,
    pub art: Option<Arc<Canvas>>,
    pub light: u8,
    pub desk: crate::panorama::Desk,
}

pub struct Renderer {
    pub theme: Theme,
    base: Canvas,
    pub history: History,
}

impl Renderer {
    pub fn new(theme: Theme) -> Self {
        let base = match theme.id {
            0 => base_swiss_dark(),
            1 => base_editorial_paper(),
            3 => base_bento_brass(),
            9 => crate::panorama::background(&theme),
            12 => base_poster_v5(POSTER_PAPER),
            13 => base_poster_v5(POSTER_DARK),
            14..=19 => crate::themes_v16::background(theme.id),
            _ => unreachable!("invalid theme"),
        };
        Self {
            theme,
            base,
            history: Default::default(),
        }
    }
    pub fn render(&self, b: &mut Canvas, s: Stats, t: Time) {
        self.animate(b, Motion::still(s), t)
    }
    pub fn animate(&self, b: &mut Canvas, m: Motion, t: Time) {
        let s = m.values();
        b.0.data_mut().copy_from_slice(self.base.bytes());
        match self.theme.id {
            0 => draw_swiss_dark(b, s, t, m),
            1 => draw_editorial_paper(b, s, t, m),
            3 => draw_bento_brass(b, s, t, m, &self.history),
            9 => crate::panorama::draw(b, &self.theme, &self.history, m, t),
            12 => draw_poster_v5(b, s, t, m, POSTER_PAPER),
            13 => draw_poster_v5(b, s, t, m, POSTER_DARK),
            14..=19 => crate::themes_v16::draw(b, self.theme.id, s, t, m, &self.history),
            _ => unreachable!("invalid theme"),
        }
        if self.theme.light < 100 {
            let gain = self.theme.light as u16;
            for p in b.0.data_mut().as_chunks_mut::<4>().0.iter_mut() {
                for v in &mut p[..3] {
                    *v = (*v as u16 * gain / 100) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn dusk() -> Canvas {
    gfx::studio_surface(0)
}

fn fmt_val(v: Value, suffix: &str) -> String {
    v.map_or_else(|| "–".into(), |n| format!("{n}{suffix}"))
}

fn fmt_gb_pair(used: Value, total: Value) -> String {
    match (used, total) {
        (Some(u), Some(t)) => format!("{:.1}/{:.0}G", u as f64 / 1024., t as f64 / 1024.),
        _ => "–".into(),
    }
}

fn fmt_rate_compact(v: Value) -> String {
    match v {
        None => "–".into(),
        Some(n) if n < 1024 => format!("{n}K/s"),
        Some(n) if n < 102400 => format!("{:.1}M/s", n as f64 / 1024.),
        Some(n) => format!("{:.0}M/s", n as f64 / 1024.),
    }
}

fn month_en(m: u16) -> &'static str {
    [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ][(m.saturating_sub(1) as usize) % 12]
}

fn weekday_en(w: u16) -> &'static str {
    ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][(w as usize) % 7]
}

fn weekday_cn(w: u16) -> &'static str {
    ["日", "一", "二", "三", "四", "五", "六"][(w as usize) % 7]
}

/// 墨金主题的 CPU 与 GPU 历史负载曲线。
#[allow(clippy::too_many_arguments)]
fn draw_area_wave(
    b: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    data: &[Value; 32],
    c: Ink,
    fill_alpha: u8,
    thick: f32,
    t: f32,
) {
    let base = y + h;
    let peak = data.iter().flatten().max().copied().unwrap_or(15).max(15) as f32;
    let step = w / 30.;
    let mut pts = [(0f32, 0f32); 32];
    let mut n = 0;
    for (i, v) in data.iter().enumerate() {
        let Some(val) = v else { continue };
        let mut vv = *val as f32;
        let mut px = x + step * (i as f32 - t);
        if i == 0 {
            if let Some(v2) = data[1] {
                vv += t * (v2 as f32 - vv);
            } else {
                continue;
            }
            px = x;
        } else if i == 31 {
            if let Some(prev) = data[30] {
                vv = prev as f32 * (1. - t) + vv * t;
            }
            px = x + w;
        }
        if px < x || px > x + w + 0.1 {
            continue;
        }
        pts[n] = (px, base - h * (vv / peak).clamp(0., 1.));
        n += 1;
    }
    if n < 2 {
        return;
    }
    let mut p = PathBuilder::new();
    p.move_to(pts[0].0, pts[0].1);
    for pair in pts[..n].windows(2) {
        let mid = (pair[0].0 + pair[1].0) * 0.5;
        p.cubic_to(mid, pair[0].1, mid, pair[1].1, pair[1].0, pair[1].1);
    }
    if fill_alpha > 0 {
        let mut fill = p.clone();
        fill.line_to(pts[n - 1].0, base);
        fill.line_to(pts[0].0, base);
        fill.close();
        let [r, g, bl] = rgb(c);
        if let (Some(area), Some(sh)) = (
            fill.finish(),
            LinearGradient::new(
                Point::from_xy(0., y),
                Point::from_xy(0., base),
                vec![
                    GradientStop::new(0., Color::from_rgba8(r, g, bl, fill_alpha)),
                    GradientStop::new(1., Color::from_rgba8(r, g, bl, 4)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ),
        ) {
            b.0.fill_path(
                &area,
                &Paint {
                    shader: sh,
                    anti_alias: true,
                    ..Default::default()
                },
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    if let Some(line) = p.finish() {
        b.0.stroke_path(
            &line,
            &gfx::rgba_paint(c, 240),
            &Stroke {
                width: thick,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
        b.disk(pts[n - 1].0, pts[n - 1].1, 2.4, c);
    }
}

// ============================================================================
// 0：瑞格 · 暗岩 — 瑞士工业巨字三极排版（无曲线！空间 100% 让给超大 占用% + 温度°C + 时间）
// ============================================================================

fn base_swiss_dark() -> Canvas {
    let mut b = Canvas::frame(0x0e0f12);
    // 严格三列瑞士网格：左 CPU (0..332) | 中 GPU (332..664) | 右 时间与内存 (664..960)
    b.rect(332, 0, 1, 360, 0x22252d);
    b.rect(664, 0, 1, 360, 0x22252d);

    // 水平精密分阶线（明确隔离 L1 霸主区 / L2 主参数区 / L3 边缘微项区）
    b.rect(22, 206, 288, 1, 0x22252d);
    b.rect(354, 206, 288, 1, 0x22252d);
    b.rect(22, 292, 288, 1, 0x1b1e25);
    b.rect(354, 292, 288, 1, 0x1b1e25);

    b.rect(684, 152, 254, 1, 0x22252d);
    b.rect(684, 292, 254, 1, 0x1b1e25);

    // 顶栏色标微块
    b.rect(22, 22, 8, 8, 0xff5a1f);
    b.rect(354, 22, 8, 8, 0x7b9cf5);
    b
}

fn swiss_ticks(b: &mut Canvas, x: f32, y: f32, w: f32, pct: f32, accent: Ink) {
    let total = 32;
    let active = ((pct.clamp(0., 100.) / 100.) * total as f32).round() as usize;
    let step = w / (total - 1) as f32;
    for i in 0..total {
        let tx = (x + i as f32 * step).round() as i32;
        let tall = i % 8 == 0 || i == total - 1;
        let h = if tall { 14 } else { 8 };
        let ty = y as i32 + (14 - h);
        let col = if active > 0 && i + 1 == active {
            accent
        } else if i < active {
            0xe8eaee
        } else {
            0x252932
        };
        b.rect(tx, ty, 2, h, col);
    }
}

fn draw_swiss_dark(b: &mut Canvas, s: Stats, t: Time, m: Motion) {
    const BONE: Ink = 0xf5f5f2;
    const SUB: Ink = 0x8e94a3;
    const DIM: Ink = 0x5c6270;
    const ORANGE: Ink = 0xff5a1f;
    const AMBER: Ink = 0xffb347;
    const STEEL: Ink = 0x7b9cf5;

    // ================== 左列：CPU 绝对主角区 ==================
    b.text("01 / CPU", 38, 26, 12, MONO, 700, SUB, -1);
    b.text(cpu_model(), 310, 26, 11, MONO, 400, DIM, 1);

    // L1 霸主双大字：左超大占用率(88px) + 右醒目大温度(58px 信号橙!)
    let c_big = m.from.cpu.unwrap_or(0) >= 100 || m.to.cpu.unwrap_or(0) >= 100;
    let cw = b.rolling(
        m,
        m.from.cpu,
        m.to.cpu,
        18,
        104,
        if c_big { 70 } else { 88 },
        GEOM,
        BONE,
        -1,
    );
    b.text("%", 22 + cw, 124, 22, GEOM, 700, ORANGE, -1);

    let ct_txt = fmt_val(s.cpu_temp, "°");
    b.text(&ct_txt, 310, 102, 58, DIN, 700, ORANGE, 1);
    b.text("TEMP °C", 310, 144, 10, MONO, 600, DIM, 1);

    // 32 格瑞士微刻度尺
    swiss_ticks(b, 22., 172., 288., m.blend(m.from.cpu, m.to.cpu), ORANGE);

    // 频率、CPU 风扇与功耗共用同一组基线，底栏仍显示 P/E 核。
    b.text("CLOCK", 22, 226, 10, MONO, 600, DIM, -1);
    b.text(&fmt_val(s.cpu_mhz, " MHz"), 22, 256, 22, DIN, 700, BONE, -1);
    b.text("FAN", 176, 226, 10, MONO, 600, DIM, 0);
    b.text(&s.cooling.cpu_rpm(), 176, 256, 17, DIN, 600, BONE, 0);
    b.text("POWER", 310, 226, 10, MONO, 600, DIM, 1);
    b.text(&fmt_val(s.cpu_w, " W"), 310, 256, 22, DIN, 700, BONE, 1);

    // L3 底部安静辅项：P/E 核细节
    b.text(
        &format!("P  {} · {}", fmt_val(s.p_load, "%"), fmt_val(s.p_mhz, "M")),
        22,
        322,
        12,
        MONO,
        400,
        SUB,
        -1,
    );
    b.text(
        &format!("E  {} · {}", fmt_val(s.e_load, "%"), fmt_val(s.e_mhz, "M")),
        310,
        322,
        12,
        MONO,
        400,
        DIM,
        1,
    );

    // ================== 中列：GPU 绝对主角区 ==================
    b.text("02 / GPU", 370, 26, 12, MONO, 700, SUB, -1);
    b.text(gpu_model(), 642, 26, 11, MONO, 400, DIM, 1);

    // L1 霸主双大字：左超大占用率(88px) + 右醒目大温度(58px 琥珀金!)
    let g_big = m.from.gpu.unwrap_or(0) >= 100 || m.to.gpu.unwrap_or(0) >= 100;
    let gw = b.rolling(
        m,
        m.from.gpu,
        m.to.gpu,
        350,
        104,
        if g_big { 70 } else { 88 },
        GEOM,
        BONE,
        -1,
    );
    b.text("%", 354 + gw, 124, 22, GEOM, 700, STEEL, -1);

    let gt_txt = fmt_val(s.temp, "°");
    b.text(&gt_txt, 642, 102, 58, DIN, 700, AMBER, 1);
    b.text("TEMP °C", 642, 144, 10, MONO, 600, DIM, 1);

    swiss_ticks(b, 354., 172., 288., m.blend(m.from.gpu, m.to.gpu), STEEL);

    // L2 强伴随读数：核心频率 + 功耗
    b.text("CLOCK", 354, 226, 10, MONO, 600, DIM, -1);
    b.text(&fmt_val(s.core, " MHz"), 354, 256, 22, DIN, 700, BONE, -1);
    b.text("POWER", 642, 226, 10, MONO, 600, DIM, 1);
    b.text(&fmt_val(s.power, " W"), 642, 256, 22, DIN, 700, BONE, 1);

    // L3 底部安静辅项：风扇 + 显存频
    b.text(
        &format!("FAN  {} · {}", fmt_val(s.fan, "%"), fmt_val(s.rpm, "R")),
        354,
        322,
        12,
        MONO,
        400,
        SUB,
        -1,
    );
    b.text(
        &format!(
            "MEM  {} · {}",
            fmt_val(s.mem_busy, "%"),
            fmt_val(s.mem_clock, "M")
        ),
        642,
        322,
        12,
        MONO,
        400,
        DIM,
        1,
    );

    // ================== 右列：巨型时间霸主 + 边缘内存与吞吐 ==================
    b.text(
        &format!("{} {:02}", month_en(t.month), t.day),
        684,
        26,
        12,
        MONO,
        600,
        SUB,
        -1,
    );
    b.rounded(894, 17, 44, 18, 3, ORANGE);
    b.text(weekday_en(t.weekday), 916, 26, 11, MONO, 700, 0x0e0f12, 0);

    // L1 霸主时间 (72px!)
    let tw = b.text(&t.clock(), 680, 90, 72, GEOM, 700, BONE, -1);
    b.text(
        &format!(":{:02}", t.second),
        684 + tw,
        76,
        22,
        MONO,
        700,
        ORANGE,
        -1,
    );

    // L2 内存与显存 LED 块（紧凑利落）
    b.text("RAM", 684, 176, 11, MONO, 700, SUB, -1);
    b.text(
        &fmt_gb_pair(s.ram_used, s.ram_total),
        872,
        176,
        11,
        MONO,
        400,
        DIM,
        1,
    );
    b.text(&fmt_val(s.ram, "%"), 938, 176, 18, DIN, 700, BONE, 1);
    gfx::segmented_bar(
        b,
        684.,
        196.,
        254.,
        9.,
        m.blend(m.from.ram, m.to.ram),
        20,
        BONE,
        ORANGE,
        0x20232b,
    );

    let vram_sub = match (s.vram_total, s.mem_clock) {
        (Some(tot), Some(clk)) => format!("{:.0}G · {clk}M", tot as f64 / 1024.),
        (Some(tot), None) => format!("{:.0}G", tot as f64 / 1024.),
        _ => fmt_val(s.mem_clock, "M"),
    };
    b.text("VRAM", 684, 236, 11, MONO, 700, SUB, -1);
    b.text(&vram_sub, 872, 236, 11, MONO, 400, DIM, 1);
    b.text(&fmt_val(s.vram, "%"), 938, 236, 18, DIN, 700, BONE, 1);
    gfx::segmented_bar(
        b,
        684.,
        256.,
        254.,
        9.,
        m.blend(m.from.vram, m.to.vram),
        20,
        STEEL,
        ORANGE,
        0x20232b,
    );

    // L3 底部极简吞吐双行
    b.text("↓", 684, 314, 11, UI, 700, ORANGE, -1);
    b.text(&fmt_rate_compact(s.rx), 798, 314, 12, MONO, 600, SUB, 1);
    b.text("↑", 820, 314, 11, UI, 700, STEEL, -1);
    b.text(&fmt_rate_compact(s.tx), 938, 314, 12, MONO, 600, SUB, 1);
    b.text("R", 684, 336, 11, MONO, 600, DIM, -1);
    b.text(
        &fmt_rate_compact(s.disk_read),
        798,
        336,
        12,
        MONO,
        400,
        DIM,
        1,
    );
    b.text("W", 820, 336, 11, MONO, 600, DIM, -1);
    b.text(
        &fmt_rate_compact(s.disk_write),
        938,
        336,
        12,
        MONO,
        400,
        DIM,
        1,
    );
}

// ============================================================================
// 1：白瓷 · 刊物 — 浅色暖白出版物（完整保留 v1.3 原版）
// ============================================================================

fn base_editorial_paper() -> Canvas {
    let mut b = gfx::studio_surface(1);
    gfx::glass_card(
        &mut b, 18., 18., 306., 324., 10., 0xfcfbf7, 255, 0xf8f6f0, 255, 0xd4cfc4, 255,
    );
    gfx::glass_card(
        &mut b, 336., 18., 306., 324., 10., 0xfcfbf7, 255, 0xf8f6f0, 255, 0xd4cfc4, 255,
    );
    b.rect(36, 206, 270, 1, 0xe4e0d6);
    b.rect(354, 206, 270, 1, 0xe4e0d6);
    b.rect(36, 286, 270, 1, 0xedeae2);
    b.rect(354, 286, 270, 1, 0xedeae2);
    b.rect(664, 158, 276, 1, 0xd4cfc4);
    b.rect(664, 286, 276, 1, 0xd4cfc4);
    b.rect(36, 34, 10, 10, 0xd93c28);
    b.rect(354, 34, 10, 10, 0x2b59c3);
    b
}

fn draw_editorial_paper(b: &mut Canvas, s: Stats, t: Time, m: Motion) {
    const INK: Ink = 0x1a1c20;
    const SUB: Ink = 0x5c5e63;
    const MUTE: Ink = 0x8a867d;
    const RED: Ink = 0xd93c28;
    const BLUE: Ink = 0x2b59c3;

    b.text("CPU", 54, 39, 13, GEOM, 700, INK, -1);
    b.text(cpu_model(), 306, 39, 11, MONO, 400, MUTE, 1);

    let ct_ratio = s.cpu_temp.map_or(0., |v| (v as f32 / 100.).clamp(0.05, 1.));
    gfx::ring_arc(
        b, 96., 124., 50., 11., ct_ratio, 135., 270., RED, 0xe8e3d9, 255,
    );
    let ctw = b.text(&fmt_val(s.cpu_temp, ""), 90, 122, 42, SERIF, 400, INK, 0);
    b.text("°C", 90 + ctw / 2 + 12, 128, 13, GEOM, 700, RED, 0);

    let c_big = m.from.cpu.unwrap_or(0) >= 100 || m.to.cpu.unwrap_or(0) >= 100;
    let cw = b.rolling(
        m,
        m.from.cpu,
        m.to.cpu,
        174,
        108,
        if c_big { 52 } else { 66 },
        SERIF,
        INK,
        -1,
    );
    b.text("%", 178 + cw, 122, 18, SERIF, 400, RED, -1);
    b.text(&fmt_val(s.cpu_w, " W"), 176, 166, 20, DIN, 700, SUB, -1);

    b.text("主频", 36, 226, 11, UI, 500, MUTE, -1);
    b.text(&fmt_val(s.cpu_mhz, " MHz"), 36, 254, 22, DIN, 700, INK, -1);
    b.text("风扇转速", 306, 226, 11, UI, 500, MUTE, 1);
    b.text(&s.cooling.cpu_rpm(), 306, 254, 20, DIN, 700, RED, 1);

    b.text(
        &format!(
            "P {}% / {}M  ·  E {}% / {}M",
            fmt_val(s.p_load, ""),
            fmt_val(s.p_mhz, ""),
            fmt_val(s.e_load, ""),
            fmt_val(s.e_mhz, "")
        ),
        36,
        314,
        11,
        MONO,
        400,
        MUTE,
        -1,
    );

    b.text("GPU", 372, 39, 13, GEOM, 700, INK, -1);
    b.text(gpu_model(), 624, 39, 11, MONO, 400, MUTE, 1);

    let gt_ratio = s.temp.map_or(0., |v| (v as f32 / 100.).clamp(0.05, 1.));
    gfx::ring_arc(
        b, 414., 124., 50., 11., gt_ratio, 135., 270., BLUE, 0xe8e3d9, 255,
    );
    let gtw = b.text(&fmt_val(s.temp, ""), 408, 122, 42, SERIF, 400, INK, 0);
    b.text("°C", 408 + gtw / 2 + 12, 128, 13, GEOM, 700, BLUE, 0);

    let g_big = m.from.gpu.unwrap_or(0) >= 100 || m.to.gpu.unwrap_or(0) >= 100;
    let gw = b.rolling(
        m,
        m.from.gpu,
        m.to.gpu,
        492,
        108,
        if g_big { 52 } else { 66 },
        SERIF,
        INK,
        -1,
    );
    b.text("%", 496 + gw, 122, 18, SERIF, 400, BLUE, -1);
    b.text(&fmt_val(s.power, " W"), 494, 166, 20, DIN, 700, SUB, -1);

    b.text("核心频率", 354, 226, 11, UI, 500, MUTE, -1);
    b.text(&fmt_val(s.core, " MHz"), 354, 254, 22, DIN, 700, INK, -1);
    b.text("风扇转速", 624, 226, 11, UI, 500, MUTE, 1);
    b.text(&fmt_val(s.rpm, " RPM"), 624, 254, 20, DIN, 700, BLUE, 1);

    b.text(
        &format!(
            "FAN {}%  ·  VRAM {}% / {}M",
            fmt_val(s.fan, ""),
            fmt_val(s.mem_busy, ""),
            fmt_val(s.mem_clock, "")
        ),
        354,
        314,
        11,
        MONO,
        400,
        MUTE,
        -1,
    );

    let date_cn = format!(
        "{:02}月{:02}日  ·  星期{}",
        t.month,
        t.day,
        weekday_cn(t.weekday)
    );
    b.text(&date_cn, 664, 34, 13, SERIF_SC, 600, SUB, -1);
    let tw = b.text(&t.clock(), 660, 96, 74, SERIF, 400, INK, -1);
    b.text(
        &format!(":{:02}", t.second),
        664 + tw,
        82,
        22,
        SERIF,
        400,
        RED,
        -1,
    );

    for (idx, (lbl, pair, a, z, val, col)) in [
        (
            "RAM",
            fmt_gb_pair(s.ram_used, s.ram_total),
            m.from.ram,
            m.to.ram,
            s.ram,
            RED,
        ),
        (
            "VRAM",
            fmt_gb_pair(s.vram_used, s.vram_total),
            m.from.vram,
            m.to.vram,
            s.vram,
            BLUE,
        ),
    ]
    .iter()
    .enumerate()
    {
        let y = 182 + idx as i32 * 54;
        b.text(lbl, 664, y, 12, GEOM, 700, INK, -1);
        b.text(pair, 876, y, 11, MONO, 400, MUTE, 1);
        b.text(&fmt_val(*val, "%"), 940, y, 18, DIN, 700, *col, 1);
        gfx::segmented_bar(
            b,
            664.,
            (y + 18) as f32,
            276.,
            7.,
            m.blend(*a, *z),
            22,
            *col,
            INK,
            0xd9d4ca,
        );
    }

    b.text("↓", 664, 308, 12, UI, 700, RED, -1);
    b.text(&fmt_rate_compact(s.rx), 788, 308, 13, DIN, 600, INK, 1);
    b.text("↑", 812, 308, 12, UI, 700, BLUE, -1);
    b.text(&fmt_rate_compact(s.tx), 940, 308, 13, DIN, 600, INK, 1);
    b.text("读", 664, 332, 11, UI, 500, MUTE, -1);
    b.text(
        &fmt_rate_compact(s.disk_read),
        788,
        332,
        12,
        DIN,
        500,
        SUB,
        1,
    );
    b.text("写", 812, 332, 11, UI, 500, MUTE, -1);
    b.text(
        &fmt_rate_compact(s.disk_write),
        940,
        332,
        12,
        DIN,
        500,
        SUB,
        1,
    );
}

// ============================================================================
// 13 & 14 (v1.5 定稿新增)：刊格 · 暖纸 & 刊格 · 墨岩
// 去卡片化三列完全齐平平面海报（0 圆角框 · 0 胶囊 · 顶缘三标齐平 · 三列地平线进度条
// P/E 同级镜像 VRAM/MEM · 中文日期大时钟 · DRAM + 系统 I/O · 底部双 FAN 与网速齐平）
// ============================================================================

#[derive(Clone, Copy)]
struct PosterPalette {
    l_top: Ink,
    l_bot: Ink,
    l_amp: f32,
    r_top: Ink,
    r_bot: Ink,
    r_amp: f32,
    ink: Ink,
    body: Ink,
    sub: Ink,
    faint: Ink,
    rule: Ink,
    rule_soft: Ink,
    track: Ink,
    accent: Ink,
    r_ink: Ink,
    r_stone: Ink,
    r_sub: Ink,
    r_rule: Ink,
    r_track: Ink,
    r_accent: Ink,
}

const POSTER_PAPER: PosterPalette = PosterPalette {
    l_top: 0xf2eee6,
    l_bot: 0xeae5da,
    l_amp: 2.2,
    r_top: 0x151513,
    r_bot: 0x10100e,
    r_amp: 1.6,
    ink: 0x141413,
    body: 0x262522,
    sub: 0x746e63,
    faint: 0x999286,
    rule: 0xd4cec2,
    rule_soft: 0xe2ddd2,
    track: 0xd8d2c6,
    accent: 0xd93b22,
    r_ink: 0xf4f0e8,
    r_stone: 0xb8b2a6,
    r_sub: 0x8e8980,
    r_rule: 0x272624,
    r_track: 0x2b2a27,
    r_accent: 0xe84d35,
};

const POSTER_DARK: PosterPalette = PosterPalette {
    l_top: 0x131312,
    l_bot: 0x0f0f0e,
    l_amp: 1.6,
    r_top: 0x1d1c1a,
    r_bot: 0x181715,
    r_amp: 1.8,
    ink: 0xf3efe7,
    body: 0xd5cfc4,
    sub: 0x8a857c,
    faint: 0x666159,
    rule: 0x2b2a27,
    rule_soft: 0x201f1d,
    track: 0x2a2926,
    accent: 0xe84d35,
    r_ink: 0xf5f1e9,
    r_stone: 0xa8a296,
    r_sub: 0x878279,
    r_rule: 0x2f2d2a,
    r_track: 0x33312e,
    r_accent: 0xe84d35,
};

fn base_poster_v5(p: PosterPalette) -> Canvas {
    let mut b = Canvas::frame(0);
    for (i, px) in b.0.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i % 960;
        let y = (i / 960) as f32 / 360.;
        let n = (i as u32).wrapping_mul(0x9e3779b9);
        let h = ((n ^ (n >> 16)).wrapping_mul(0x7feb352d) & 255) as f32 / 255. - 0.5;
        let (base, amp) = if x < 648 {
            (mix(p.l_top, p.l_bot, y), p.l_amp)
        } else {
            (mix(p.r_top, p.r_bot, y), p.r_amp)
        };
        let [r, gr, bl] = rgb(base);
        let d = h * amp;
        px[0] = (r as f32 + d).clamp(0., 255.) as u8;
        px[1] = (gr as f32 + d).clamp(0., 255.) as u8;
        px[2] = (bl as f32 + d).clamp(0., 255.) as u8;
    }

    // 三列顶部统一国际朱红套印标（严格内缩至 VK03 物理边框安全区 y = 14..17！）
    b.rect(32, 14, 44, 3, p.accent);
    b.rect(350, 14, 44, 3, p.accent);
    b.rect(678, 14, 44, 3, p.r_accent);

    // 左/中列中缝细线
    b.rect(327, 26, 1, 310, p.rule);

    // 三列贯通顶栏底线 (y = 50)
    b.rect(32, 50, 274, 1, p.rule);
    b.rect(350, 50, 274, 1, p.rule);
    b.rect(678, 50, 252, 1, p.r_rule);

    // 左右规格区内部微细分隔线（y = 113 / 148）
    for x0 in [196, 514] {
        b.rect(x0, 113, 110, 1, p.rule_soft);
        b.rect(x0, 148, 110, 1, p.rule_soft);
    }

    // 下区双行微细分隔线（P/E 与 VRAM/MEM 严格齐平于 y = 252）
    b.rect(32, 252, 274, 1, p.rule_soft);
    b.rect(350, 252, 274, 1, p.rule_soft);

    // 三列贯通底栏分隔线 (y = 296)
    b.rect(32, 296, 274, 1, p.rule);
    b.rect(350, 296, 274, 1, p.rule);
    b.rect(678, 296, 252, 1, p.r_rule);
    b
}

fn fmt_rate_spaced(v: Value) -> String {
    match v {
        None => "–".into(),
        Some(n) if n < 1024 => format!("{n} K/s"),
        Some(n) if n < 102400 => format!("{:.1} M/s", n as f64 / 1024.),
        Some(n) => format!("{:.0} M/s", n as f64 / 1024.),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_gb_split(
    b: &mut Canvas,
    used: Value,
    total: Value,
    right_x: i32,
    y: i32,
    used_col: Ink,
    tot_col: Ink,
    round_total: bool,
) {
    match (used, total) {
        (Some(u), Some(t)) => {
            let tot_txt = if round_total {
                format!("/ {:.0} GB", t as f64 / 1024.)
            } else {
                format!("/ {:.1} GB", t as f64 / 1024.)
            };
            let used_txt = format!("{:.1}", u as f64 / 1024.);
            let tw = b.text(&tot_txt, right_x, y, 14, DIN_LIGHT, 400, tot_col, 1);
            b.text(
                &used_txt,
                right_x - tw - 5,
                y,
                14,
                DIN_SEMI,
                600,
                used_col,
                1,
            );
        }
        _ => {
            b.text("– / – GB", right_x, y, 14, DIN_LIGHT, 400, tot_col, 1);
        }
    }
}

fn draw_poster_v5(b: &mut Canvas, s: Stats, t: Time, m: Motion, p: PosterPalette) {
    // ================== BAND 1 (y = 33)：三列统一索引头（安全区套印标正下方） ==================
    b.text("01 / CPU", 32, 33, 11, DIN_SEMI, 600, p.ink, -1);
    b.text(cpu_model(), 306, 33, 12, DIN_LIGHT, 400, p.sub, 1);

    b.text("02 / GPU", 350, 33, 11, DIN_SEMI, 600, p.ink, -1);
    b.text(gpu_model(), 624, 33, 12, DIN_LIGHT, 400, p.sub, 1);

    b.text("03 / TIME", 678, 33, 11, DIN_SEMI, 600, p.r_ink, -1);
    b.text(
        &Time::current_year().to_string(),
        930,
        33,
        12,
        DIN_LIGHT,
        400,
        p.r_sub,
        1,
    );

    // ================== BAND 2 (y = 50..202)：三列齐平主舞台 ==================
    // --- 左列 CPU 主角 ---
    let c_big = m.from.cpu.unwrap_or(0) >= 100 || m.to.cpu.unwrap_or(0) >= 100;
    let cw = b.rolling_w(
        m,
        m.from.cpu,
        m.to.cpu,
        30,
        126,
        if c_big { 82 } else { 108 },
        SERIF_SC_LIGHT,
        300,
        p.ink,
        -1,
    );
    b.text("%", 35 + cw, 152, 26, SERIF_SC_LIGHT, 300, p.sub, -1);

    b.rect(196, 82, 4, 4, p.accent);
    b.text("TMP", 204, 84, 9, SANS_MED, 600, p.accent, -1);
    b.text(
        &fmt_val(s.cpu_temp, "°C"),
        306,
        84,
        28,
        DIN_SEMI,
        700,
        p.accent,
        1,
    );

    b.text("CLK", 196, 131, 9, SANS_MED, 600, p.faint, -1);
    b.text(
        &fmt_val(s.cpu_mhz, " MHz"),
        306,
        131,
        14,
        DIN_SEMI,
        600,
        p.body,
        1,
    );

    b.text("PWR", 196, 166, 9, SANS_MED, 600, p.faint, -1);
    b.text(
        &fmt_val(s.cpu_w, " W"),
        306,
        166,
        14,
        DIN_SEMI,
        600,
        p.body,
        1,
    );

    // --- 中列 GPU 主角（与 CPU 逐行镜像齐平）---
    let g_big = m.from.gpu.unwrap_or(0) >= 100 || m.to.gpu.unwrap_or(0) >= 100;
    let gw = b.rolling_w(
        m,
        m.from.gpu,
        m.to.gpu,
        348,
        126,
        if g_big { 82 } else { 108 },
        SERIF_SC_LIGHT,
        300,
        p.ink,
        -1,
    );
    b.text("%", 353 + gw, 152, 26, SERIF_SC_LIGHT, 300, p.sub, -1);

    b.rect(514, 82, 4, 4, p.accent);
    b.text("TMP", 522, 84, 9, SANS_MED, 600, p.accent, -1);
    b.text(
        &fmt_val(s.temp, "°C"),
        624,
        84,
        28,
        DIN_SEMI,
        700,
        p.accent,
        1,
    );

    b.text("CLK", 514, 131, 9, SANS_MED, 600, p.faint, -1);
    b.text(
        &fmt_val(s.core, " MHz"),
        624,
        131,
        14,
        DIN_SEMI,
        600,
        p.body,
        1,
    );

    b.text("PWR", 514, 166, 9, SANS_MED, 600, p.faint, -1);
    b.text(
        &fmt_val(s.power, " W"),
        624,
        166,
        14,
        DIN_SEMI,
        600,
        p.body,
        1,
    );

    // --- 右列 中文日期星期 + 80px 建筑大时钟 ---
    let date_cn = format!("{:02}月{:02}日", t.month, t.day);
    let week_cn = format!("星期{}", weekday_cn(t.weekday));
    b.text(&date_cn, 678, 82, 17, SERIF_SC_MED, 500, p.r_ink, -1);
    b.text(&week_cn, 930, 82, 14, SANS_MED, 500, p.r_accent, 1);

    let full_clock = format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    b.text(&full_clock, 804, 148, 80, DISPLAY_COND, 300, p.r_ink, 0);

    // ================== BAND 3 (y = 204)：三列齐平地平线进度条 ==================
    b.rect(32, 203, 274, 3, p.track);
    let cpu_w = (274. * (m.blend(m.from.cpu, m.to.cpu) / 100.).clamp(0., 1.)).round() as i32;
    if cpu_w > 0 {
        let w = cpu_w.max(6);
        b.rect(32, 203, w, 3, p.ink);
        b.rect(32 + w - 5, 203, 5, 3, p.accent);
    }

    b.rect(350, 203, 274, 3, p.track);
    let gpu_w = (274. * (m.blend(m.from.gpu, m.to.gpu) / 100.).clamp(0., 1.)).round() as i32;
    if gpu_w > 0 {
        let w = gpu_w.max(6);
        b.rect(350, 203, w, 3, p.ink);
        b.rect(350 + w - 5, 203, 5, 3, p.accent);
    }

    b.rect(678, 203, 252, 3, p.r_track);
    let sec_w = ((t.second as f32 / 59.0).clamp(0.02, 1.0) * 252.).round() as i32;
    b.rect(678, 203, sec_w.max(6), 3, p.r_accent);

    // ================== BAND 4 (y = 216..294)：三列严密对称次级区 ==================
    // 左列：P-CORE / E-CORE 同级上下并列
    b.text("P-CORE", 32, 232, 10, SANS_MED, 600, p.sub, -1);
    b.text(
        &fmt_val(s.p_load, "%"),
        164,
        232,
        14,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );
    b.text(
        &fmt_val(s.p_mhz.or(s.cpu_mhz), " MHz"),
        306,
        232,
        14,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );

    b.text("E-CORE", 32, 273, 10, SANS_MED, 600, p.sub, -1);
    b.text(
        &fmt_val(s.e_load, "%"),
        164,
        273,
        14,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );
    b.text(
        &fmt_val(s.e_mhz, " MHz"),
        306,
        273,
        14,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );

    // 中列：VRAM / MEM 与左列严格 3 列 × 2 行镜像对齐
    b.text("VRAM", 350, 232, 10, SANS_MED, 600, p.sub, -1);
    b.text(&fmt_val(s.vram, "%"), 482, 232, 14, DIN_SEMI, 600, p.ink, 1);
    draw_gb_split(b, s.vram_used, s.vram_total, 624, 232, p.ink, p.sub, false);

    b.text("MEM", 350, 273, 10, SANS_MED, 600, p.sub, -1);
    b.text(
        &fmt_val(s.mem_busy, "%"),
        482,
        273,
        14,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );
    b.text(
        &fmt_val(s.mem_clock, " MHz"),
        624,
        273,
        14,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );

    // 右列：DRAM + 3px 内存标尺 + 系统磁盘 I/O（读/写）
    b.text("DRAM", 678, 232, 10, SANS_MED, 600, p.r_sub, -1);
    b.text(
        &fmt_val(s.ram, "%"),
        784,
        232,
        14,
        DIN_SEMI,
        600,
        p.r_ink,
        1,
    );
    draw_gb_split(b, s.ram_used, s.ram_total, 930, 232, p.r_ink, p.r_sub, true);

    b.rect(678, 251, 252, 3, p.r_track);
    let ram_w = (252. * (m.blend(m.from.ram, m.to.ram) / 100.).clamp(0., 1.)).round() as i32;
    if ram_w > 0 {
        let w = ram_w.max(6);
        b.rect(678, 251, w, 3, p.r_ink);
        b.rect(678 + w - 5, 251, 5, 3, p.r_accent);
    }

    b.text("I/O", 678, 273, 10, SANS_MED, 600, p.r_sub, -1);
    let r_str = fmt_rate_spaced(s.disk_read);
    let rw_px = b.text(&r_str, 820, 273, 14, DIN_SEMI, 600, p.r_ink, 1);
    b.text("R", 820 - rw_px - 6, 273, 9, SANS_MED, 600, p.r_accent, 1);
    let w_str = fmt_rate_spaced(s.disk_write);
    let ww_px = b.text(&w_str, 930, 273, 14, DIN_SEMI, 600, p.r_stone, 1);
    b.text("W", 930 - ww_px - 6, 273, 9, SANS_MED, 600, p.r_sub, 1);

    // ================== BAND 5 (y = 320)：三列齐平底栏 ==================
    let cpu_fan_txt = s.cooling.cpu_rpm();
    b.text("FAN", 32, 320, 10, SANS_MED, 600, p.faint, -1);
    b.text(&cpu_fan_txt, 306, 320, 14, DIN_SEMI, 600, p.body, 1);

    let gpu_fan_txt = if let Some(r) = s.rpm {
        format!("{r} RPM")
    } else if let Some(f) = s.fan {
        format!("{f}%")
    } else {
        "– RPM".into()
    };
    b.text("FAN", 350, 320, 10, SANS_MED, 600, p.faint, -1);
    b.text(&gpu_fan_txt, 624, 320, 14, DIN_SEMI, 600, p.body, 1);

    b.text("↑", 678, 319, 12, UI, 700, p.r_accent, -1);
    b.text(
        &fmt_rate_spaced(s.tx),
        694,
        320,
        14,
        DIN_LIGHT,
        400,
        p.r_ink,
        -1,
    );

    let rx_str = fmt_rate_spaced(s.rx);
    let rx_w = b.text(&rx_str, 930, 320, 14, DIN_LIGHT, 400, p.r_ink, 1);
    b.text("↓", 930 - rx_w - 14, 319, 12, UI, 700, p.r_stone, 0);
}

// ============================================================================
// 3：墨金 · 奢雅 — Apple Bento × 黑金奢表（78px 铂金占用 + 48px 拉丝金温度 + 74px 雕塑时钟）
// ============================================================================

fn base_bento_brass() -> Canvas {
    let mut b = Canvas::frame(0x090a0c);
    let cards = [
        (16., 16., 312., 232.),   // CPU 主角卡
        (336., 16., 312., 232.),  // GPU 主角卡
        (656., 16., 288., 146.),  // 雕塑时钟主角卡
        (656., 170., 288., 174.), // 内存与显存双储卡
        (16., 256., 312., 88.),   // 边缘核心与散热卡
        (336., 256., 312., 88.),  // 边缘吞吐卡
    ];
    for (x, y, w, h) in cards {
        gfx::glass_card(
            &mut b, x, y, w, h, 14., 0x15161a, 255, 0x101114, 255, 0x292a30, 255,
        );
    }
    b.rect(674, 257, 252, 1, 0x24252b);
    b.rect(172, 270, 1, 60, 0x24252b);
    b.rect(492, 270, 1, 60, 0x24252b);
    b
}

fn draw_bento_brass(b: &mut Canvas, s: Stats, t: Time, m: Motion, history: &History) {
    const PLATINUM: Ink = 0xf5f6f8;
    const GOLD: Ink = 0xe2c28a;
    const SILVER: Ink = 0xa8b8d0;
    const MUTE: Ink = 0x767982;

    // ================== Bento 1：CPU 霸主卡（78px 占用 + 48px 拉丝金温度） ==================
    b.disk(34., 36., 3.5, GOLD);
    b.text("CPU", 46, 36, 12, GEOM, 700, GOLD, -1);
    b.text(cpu_model(), 310, 36, 11, MONO, 400, MUTE, 1);

    let c_big = m.from.cpu.unwrap_or(0) >= 100 || m.to.cpu.unwrap_or(0) >= 100;
    let cw = b.rolling(
        m,
        m.from.cpu,
        m.to.cpu,
        28,
        102,
        if c_big { 62 } else { 78 },
        LIGHT,
        PLATINUM,
        -1,
    );
    b.text("%", 32 + cw, 118, 20, GEOM, 600, GOLD, -1);

    // 右侧醒目 48px 拉丝金温度 + 紧贴下方的功耗/频率
    b.text(&fmt_val(s.cpu_temp, "°"), 310, 92, 48, GEOM, 600, GOLD, 1);
    b.text(
        &format!("{}  ·  {}", fmt_val(s.cpu_w, "W"), fmt_val(s.cpu_mhz, "M")),
        310,
        138,
        12,
        MONO,
        400,
        SILVER,
        1,
    );
    draw_area_wave(
        b,
        30.,
        170.,
        280.,
        62.,
        history.series(0),
        GOLD,
        48,
        1.7,
        m.t,
    );

    // ================== Bento 2：GPU 霸主卡（78px 占用 + 48px 拉丝金温度） ==================
    b.disk(354., 36., 3.5, SILVER);
    b.text("GPU", 366, 36, 12, GEOM, 700, SILVER, -1);
    b.text(gpu_model(), 630, 36, 11, MONO, 400, MUTE, 1);

    let g_big = m.from.gpu.unwrap_or(0) >= 100 || m.to.gpu.unwrap_or(0) >= 100;
    let gw = b.rolling(
        m,
        m.from.gpu,
        m.to.gpu,
        348,
        102,
        if g_big { 62 } else { 78 },
        LIGHT,
        PLATINUM,
        -1,
    );
    b.text("%", 352 + gw, 118, 20, GEOM, 600, SILVER, -1);

    b.text(&fmt_val(s.temp, "°"), 630, 92, 48, GEOM, 600, GOLD, 1);
    b.text(
        &format!("{}  ·  {}", fmt_val(s.power, "W"), fmt_val(s.core, "M")),
        630,
        138,
        12,
        MONO,
        400,
        SILVER,
        1,
    );
    draw_area_wave(
        b,
        350.,
        170.,
        280.,
        62.,
        history.series(1),
        SILVER,
        48,
        1.7,
        m.t,
    );

    // ================== Bento 3：74px 雕塑时钟主角卡 ==================
    let tw = b.text(&t.clock(), 672, 74, 72, LIGHT, 300, PLATINUM, -1);
    b.text(
        &format!(":{:02}", t.second),
        676 + tw,
        58,
        22,
        LIGHT,
        400,
        GOLD,
        -1,
    );
    let date_s = format!(
        "{:02}月{:02}日  ·  星期{}",
        t.month,
        t.day,
        weekday_cn(t.weekday)
    );
    b.text(&date_s, 676, 134, 12, UI, 500, MUTE, -1);

    // ================== Bento 4：内存与显存 ==================
    b.text("RAM", 674, 194, 11, GEOM, 700, GOLD, -1);
    b.text(
        &fmt_gb_pair(s.ram_used, s.ram_total),
        720,
        194,
        11,
        MONO,
        400,
        MUTE,
        -1,
    );
    b.text(&fmt_val(s.ram, "%"), 926, 196, 24, GEOM, 600, PLATINUM, 1);
    gfx::gradient_bar(
        b,
        674.,
        226.,
        252.,
        6.,
        m.blend(m.from.ram, m.to.ram),
        GOLD,
        0xf6e2bc,
        0x24252b,
        255,
    );

    b.text("VRAM", 674, 280, 11, GEOM, 700, SILVER, -1);
    b.text(
        &fmt_gb_pair(s.vram_used, s.vram_total),
        724,
        280,
        11,
        MONO,
        400,
        MUTE,
        -1,
    );
    b.text(&fmt_val(s.vram, "%"), 926, 282, 24, GEOM, 600, PLATINUM, 1);
    gfx::gradient_bar(
        b,
        674.,
        312.,
        252.,
        6.,
        m.blend(m.from.vram, m.to.vram),
        SILVER,
        PLATINUM,
        0x24252b,
        255,
    );

    // ================== Bento 5 & 6：底部克制 L3 辅项 ==================
    b.text("P 核", 32, 282, 11, UI, 600, GOLD, -1);
    b.text(
        &format!("{}% · {}M", fmt_val(s.p_load, ""), fmt_val(s.p_mhz, "")),
        158,
        282,
        11,
        MONO,
        400,
        PLATINUM,
        1,
    );
    b.text("E 核", 32, 316, 11, UI, 500, MUTE, -1);
    b.text(
        &format!("{}% · {}M", fmt_val(s.e_load, ""), fmt_val(s.e_mhz, "")),
        158,
        316,
        11,
        MONO,
        400,
        MUTE,
        1,
    );

    b.text("风扇", 188, 282, 11, UI, 600, SILVER, -1);
    b.text(
        &format!("{}% · {}R", fmt_val(s.fan, ""), fmt_val(s.rpm, "")),
        312,
        282,
        11,
        MONO,
        400,
        PLATINUM,
        1,
    );
    b.text("显存", 188, 316, 11, UI, 500, MUTE, -1);
    b.text(
        &format!(
            "{}% · {}M",
            fmt_val(s.mem_busy, ""),
            fmt_val(s.mem_clock, "")
        ),
        312,
        316,
        11,
        MONO,
        400,
        MUTE,
        1,
    );

    b.text("下载", 352, 282, 11, UI, 500, MUTE, -1);
    b.text(&fmt_rate_compact(s.rx), 478, 282, 13, DIN, 600, GOLD, 1);
    b.text("读取", 352, 316, 11, UI, 500, MUTE, -1);
    b.text(
        &fmt_rate_compact(s.disk_read),
        478,
        316,
        12,
        DIN,
        500,
        MUTE,
        1,
    );

    b.text("上传", 508, 282, 11, UI, 500, MUTE, -1);
    b.text(&fmt_rate_compact(s.tx), 632, 282, 13, DIN, 600, SILVER, 1);
    b.text("写入", 508, 316, 11, UI, 500, MUTE, -1);
    b.text(
        &fmt_rate_compact(s.disk_write),
        632,
        316,
        12,
        DIN,
        500,
        MUTE,
        1,
    );
}
