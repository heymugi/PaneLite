//! VK轻屏 v1.6 精选主题族（6 套全新高定主题，静态复杂底板一次性预烘至 `Renderer::base`，每帧仅绘实时数据与曲线，约 1.0–1.6 ms/帧）：
//! - 14: 精工 · 曜黑（现代哑光建筑双表盘 + 凹陷微点双曲线舱）
//! - 15: 精工 · 暖石（博朗暖石双表盘 + 凹陷微点双曲线舱）
//! - 16: 星夜 · 画室（梵高厚涂油画 × 300g 手撕棉纸横向标本单 + 洒金蓝染棉纸双层叠卡）
//! - 17: 荧光 · ES03（索尼 ES 拉丝黑铝内嵌烟熏玻璃 VFD + 7 段细字筋荧光管 + 双声道 VU 峰值电平仪）
//! - 18: 莫兰迪 · 燕麦（960×360 原生 Hi-Bit 浅色莫兰迪高精像素 + 32 柱阶梯实时波 + 手绘像素窗景）
//! - 19: 莫兰迪 · 暮灰（960×360 原生 Hi-Bit 深色莫兰迪高精像素 + 暮夜弯月小屋小猫 + 双栏 32 格进度块）
use crate::{canvas::*, gfx, motion::Motion, panorama::History, stats::*};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Point, SpreadMode, Transform,
};

const DIAL_OBSIDIAN_BYTES: &[u8] = include_bytes!("../assets/dial_obsidian.jpg");
const DIAL_STONE_BYTES: &[u8] = include_bytes!("../assets/dial_stone.jpg");
const ART_VANGOGH_BYTES: &[u8] = include_bytes!("../assets/art_vangogh_atelier.jpg");
const VFD_SONY_ES_BYTES: &[u8] = include_bytes!("../assets/vfd_sony_es03.jpg");
const PIXEL_OATMEAL_BYTES: &[u8] = include_bytes!("../assets/pixel_morandi_oatmeal.png");
const PIXEL_DUSK_BYTES: &[u8] = include_bytes!("../assets/pixel_morandi_dusk.png");

pub fn background(id: usize) -> Canvas {
    match id {
        14 => Canvas::from_embedded(DIAL_OBSIDIAN_BYTES, 0x151618),
        15 => Canvas::from_embedded(DIAL_STONE_BYTES, 0xefebe2),
        16 => Canvas::from_embedded(ART_VANGOGH_BYTES, 0x131e33),
        17 => Canvas::from_embedded(VFD_SONY_ES_BYTES, 0x181a1e),
        18 => Canvas::from_embedded(PIXEL_OATMEAL_BYTES, 0xe8e1d5),
        19 => Canvas::from_embedded(PIXEL_DUSK_BYTES, 0x25272c),
        _ => Canvas::frame(0x111316),
    }
}

pub fn draw(b: &mut Canvas, id: usize, s: Stats, t: Time, m: Motion, history: &History) {
    match id {
        14 => draw_dial_luxury(b, s, t, m, history, DIAL_OBSIDIAN),
        15 => draw_dial_luxury(b, s, t, m, history, DIAL_STONE),
        16 => draw_vangogh_atelier(b, s, t, m),
        17 => draw_vfd_sony_es(b, s, t, m, history),
        18 => draw_morandi_oatmeal(b, s, t, m, history),
        19 => draw_morandi_dusk(b, s, t, m),
        _ => {}
    }
}

// ============================================================================
// 共用格式化辅助
// ============================================================================

fn fmt_val(v: Value, suffix: &str) -> String {
    v.map_or_else(|| "–".into(), |n| format!("{n}{suffix}"))
}

fn fmt_rate_spaced(v: Value) -> String {
    match v {
        None => "–".into(),
        Some(n) if n < 1024 => format!("{n} K/s"),
        Some(n) if n < 102400 => format!("{:.1} M/s", n as f64 / 1024.),
        Some(n) => format!("{:.0} M/s", n as f64 / 1024.),
    }
}

fn fmt_rate_short(v: Value) -> String {
    match v {
        None => "-".into(),
        Some(n) if n < 1024 => format!("{n}K"),
        Some(n) if n < 102400 => format!("{:.1}M", n as f64 / 1024.),
        Some(n) => format!("{:.0}M", n as f64 / 1024.),
    }
}

fn weekday_cn(w: u16) -> &'static str {
    ["日", "一", "二", "三", "四", "五", "六"][(w as usize) % 7]
}

fn cpu_fan_text(s: Stats) -> String {
    s.cooling.cpu_rpm()
}

fn gpu_fan_text(s: Stats) -> String {
    if let Some(r) = s.rpm {
        format!("{r} RPM")
    } else if let Some(f) = s.fan {
        format!("{f}%")
    } else {
        "– RPM".into()
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_gb_split(
    b: &mut Canvas,
    used: Value,
    total: Value,
    right_x: i32,
    y: i32,
    size: i32,
    used_col: Ink,
    tot_col: Ink,
    round_total: bool,
) {
    match (used, total) {
        (Some(u), Some(tot)) => {
            let tot_txt = if round_total {
                format!("/ {:.0} GB", tot as f64 / 1024.)
            } else {
                format!("/ {:.1} GB", tot as f64 / 1024.)
            };
            let used_txt = format!("{:.1}", u as f64 / 1024.);
            let tw = b.text(&tot_txt, right_x, y, size, DIN_LIGHT, 400, tot_col, 1);
            b.text(
                &used_txt,
                right_x - tw - 5,
                y,
                size,
                DIN_SEMI,
                600,
                used_col,
                1,
            );
        }
        _ => {
            b.text("– / – GB", right_x, y, size, DIN_LIGHT, 400, tot_col, 1);
        }
    }
}

// ============================================================================
// 14 & 15：精工 · 曜黑 & 精工 · 暖石（现代哑光建筑双表盘 + 凹陷微点双曲线舱）
// ============================================================================

#[derive(Clone, Copy)]
struct DialPalette {
    ink: Ink,
    body: Ink,
    sub: Ink,
    faint: Ink,
    slot_bg: Ink,
    slot_hi: Ink,
    cpu_col: Ink,
    gpu_col: Ink,
    accent: Ink,
    pointer: Ink,
    area_cpu: u8,
    area_gpu: u8,
}

const DIAL_OBSIDIAN: DialPalette = DialPalette {
    ink: 0xf2efe8,
    body: 0xd0cbc2,
    sub: 0x87837c,
    faint: 0x5e5b55,
    slot_bg: 0x0b0c0e,
    slot_hi: 0x24262b,
    cpu_col: 0xede9e0,
    gpu_col: 0xc9a66b,
    accent: 0xe04b2d,
    pointer: 0xffffff,
    area_cpu: 34,
    area_gpu: 36,
};

const DIAL_STONE: DialPalette = DialPalette {
    ink: 0x161614,
    body: 0x2e2c28,
    sub: 0x736e64,
    faint: 0x979084,
    slot_bg: 0xcfc8ba,
    slot_hi: 0xfaf7f1,
    cpu_col: 0x181816,
    gpu_col: 0x8f6d45,
    accent: 0xd93b22,
    pointer: 0x161614,
    area_cpu: 28,
    area_gpu: 34,
};

#[allow(clippy::too_many_arguments)]
fn draw_dial_arc(
    b: &mut Canvas,
    cx: f32,
    cy: f32,
    r: f32,
    thick: f32,
    ratio: f32,
    col: Ink,
    pointer: Option<Ink>,
) {
    let f = ratio.clamp(0., 1.);
    if f <= 0.004 {
        return;
    }
    let sweep = 270.0 * f;
    if let Some(p) = gfx::arc_path(cx, cy, r, 135.0, sweep) {
        gfx::stroke_path_alpha(b, &p, thick, col, 255);
    }
    if let Some(pc) = pointer {
        let a_end = (135.0 + sweep).to_radians();
        let (sa, ca) = a_end.sin_cos();
        let r0 = r - thick * 0.85;
        let r1 = r + thick * 0.95;
        b.line(
            cx + r0 * ca,
            cy + r0 * sa,
            cx + r1 * ca,
            cy + r1 * sa,
            2.0,
            pc,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_dial_curve(
    b: &mut Canvas,
    x0: f32,
    y0: f32,
    w: f32,
    h: f32,
    data: &[Value; 32],
    fallback: Value,
    col: Ink,
    fill_alpha: u8,
    thick: f32,
    t: f32,
) {
    let base = y0 + h;
    let step = w / 30.0;
    let mut pts = [(0f32, 0f32); 32];
    let mut n = 0;
    for (i, v) in data.iter().enumerate() {
        let Some(val) = v else { continue };
        let mut vv = *val as f32;
        let mut px = x0 + step * (i as f32 - t);
        if i == 0 {
            if let Some(v2) = data[1] {
                vv += t * (v2 as f32 - vv);
            } else {
                continue;
            }
            px = x0;
        } else if i == 31 {
            if let Some(prev) = data[30] {
                vv = prev as f32 * (1. - t) + vv * t;
            }
            px = x0 + w;
        }
        if px < x0 || px > x0 + w + 0.1 {
            continue;
        }
        pts[n] = (px, base - h * (vv / 100.0).clamp(0.02, 0.98));
        n += 1;
    }
    if n < 2 {
        if let Some(v) = fallback {
            let py = base - h * (v as f32 / 100.0).clamp(0.02, 0.98);
            pts[0] = (x0, py);
            pts[1] = (x0 + w, py);
            n = 2;
        } else {
            return;
        }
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
        let [r, g, bl] = rgb(col);
        if let (Some(area), Some(sh)) = (
            fill.finish(),
            LinearGradient::new(
                Point::from_xy(0., y0),
                Point::from_xy(0., base),
                vec![
                    GradientStop::new(0., Color::from_rgba8(r, g, bl, fill_alpha)),
                    GradientStop::new(1., Color::from_rgba8(r, g, bl, 2)),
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
        gfx::stroke_path_alpha(b, &line, thick, col, 255);
        b.disk(pts[n - 1].0, pts[n - 1].1, 2.6, col);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_slot_bar(
    b: &mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    ratio: f32,
    slot_bg: Ink,
    slot_hi: Ink,
    fill_col: Ink,
    tip_col: Ink,
) {
    b.rect(x, y, w, h, slot_bg);
    b.rect(x, y + h, w, 1, slot_hi);
    let fw = (w as f32 * ratio.clamp(0., 1.)).round() as i32;
    if fw > 0 {
        let fw = fw.max(6).min(w);
        b.rect(x, y, fw, h, fill_col);
        b.rect(x + fw - 5, y, 5, h, tip_col);
    }
}

pub fn draw_dial_transition(
    b: &mut Canvas,
    t: Time,
    m: Motion,
    history: &History,
    tones: crate::transition::Tones,
) {
    let day = DIAL_STONE;
    let night = DIAL_OBSIDIAN;
    let p = if tones.dark() { night } else { day };
    let palette = DialPalette {
        ink: tones.ink(p.ink),
        body: tones.ink(p.body),
        sub: tones.ink(p.sub),
        faint: tones.ink(p.faint),
        cpu_col: tones.ink(p.cpu_col),
        pointer: tones.ink(p.pointer),
        gpu_col: tones.contrast(p.gpu_col, 0x38230d, 0xffe9bf),
        accent: tones.accent(p.accent),
        slot_bg: tones.surface(day.slot_bg, night.slot_bg),
        slot_hi: tones.surface(day.slot_hi, night.slot_hi),
        ..p
    };
    draw_dial_luxury(b, m.values(), t, m, history, palette);
}

fn draw_dial_luxury(
    b: &mut Canvas,
    s: Stats,
    t: Time,
    m: Motion,
    history: &History,
    p: DialPalette,
) {
    // 1) 双表盘动态同心弧（外环占用 + 精工刻度指针，内环徕卡朱红温度）
    let cpu_f = m.blend(m.from.cpu, m.to.cpu) / 100.0;
    let cpu_tf = m.blend(m.from.cpu_temp, m.to.cpu_temp) / 100.0;
    draw_dial_arc(b, 184., 128., 72.5, 5.2, cpu_f, p.cpu_col, Some(p.pointer));
    draw_dial_arc(b, 184., 128., 61.5, 3.6, cpu_tf, p.accent, None);

    let gpu_f = m.blend(m.from.gpu, m.to.gpu) / 100.0;
    let gpu_tf = m.blend(m.from.temp, m.to.temp) / 100.0;
    draw_dial_arc(b, 776., 128., 72.5, 5.2, gpu_f, p.gpu_col, Some(p.pointer));
    draw_dial_arc(b, 776., 128., 61.5, 3.6, gpu_tf, p.accent, None);

    // 2) 中央凹陷微点舱实时双曲线（x=372..588, y=152..218）
    draw_dial_curve(
        b,
        372.,
        152.,
        216.,
        66.,
        history.series(1),
        s.gpu,
        p.gpu_col,
        p.area_gpu,
        1.6,
        m.t,
    );
    draw_dial_curve(
        b,
        372.,
        152.,
        216.,
        66.,
        history.series(0),
        s.cpu,
        p.cpu_col,
        p.area_cpu,
        2.0,
        m.t,
    );

    // 3) 左区：CPU 表盘及明细
    b.text("01 / CPU", 28, 30, 11, DIN_SEMI, 600, p.ink, -1);
    b.text(cpu_model(), 332, 30, 11, DIN_LIGHT, 400, p.sub, 1);

    b.text("CPU", 184, 83, 9, SANS_MED, 600, p.sub, 0);
    let c_big = m.from.cpu.unwrap_or(0) >= 100 || m.to.cpu.unwrap_or(0) >= 100;
    let cw = b.rolling_w(
        m,
        m.from.cpu,
        m.to.cpu,
        178,
        120,
        if c_big { 46 } else { 58 },
        DIN_LIGHT,
        300,
        p.ink,
        0,
    );
    b.text("%", 178 + cw / 2 + 10, 132, 17, DIN_LIGHT, 300, p.sub, 0);
    b.text(
        &fmt_val(s.cpu_temp, "°C"),
        184,
        162,
        22,
        DIN_SEMI,
        600,
        p.accent,
        0,
    );
    b.text(
        &format!(
            "{} · {}",
            fmt_val(s.cpu_mhz, " MHz"),
            fmt_val(s.cpu_w, " W")
        ),
        184,
        196,
        11,
        DIN_SEMI,
        600,
        p.sub,
        0,
    );

    b.text("P-CORE", 28, 258, 10, SANS_MED, 600, p.sub, -1);
    b.text(
        &fmt_val(s.p_load, "%"),
        180,
        258,
        13,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );
    b.text(
        &fmt_val(s.p_mhz.or(s.cpu_mhz), " MHz"),
        332,
        258,
        13,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );

    b.text("E-CORE", 28, 293, 10, SANS_MED, 600, p.sub, -1);
    b.text(
        &fmt_val(s.e_load, "%"),
        180,
        293,
        13,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );
    b.text(
        &fmt_val(s.e_mhz, " MHz"),
        332,
        293,
        13,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );

    b.text("FAN", 28, 326, 10, SANS_MED, 600, p.faint, -1);
    b.text(&cpu_fan_text(s), 332, 326, 13, DIN_SEMI, 600, p.body, 1);

    // 4) 右区：GPU 表盘及明细
    b.text("02 / GPU", 632, 30, 11, DIN_SEMI, 600, p.ink, -1);
    b.text(gpu_model(), 932, 30, 11, DIN_LIGHT, 400, p.sub, 1);

    b.text("GPU", 776, 83, 9, SANS_MED, 600, p.sub, 0);
    let g_big = m.from.gpu.unwrap_or(0) >= 100 || m.to.gpu.unwrap_or(0) >= 100;
    let gw = b.rolling_w(
        m,
        m.from.gpu,
        m.to.gpu,
        770,
        120,
        if g_big { 46 } else { 58 },
        DIN_LIGHT,
        300,
        p.ink,
        0,
    );
    b.text("%", 770 + gw / 2 + 10, 132, 17, DIN_LIGHT, 300, p.sub, 0);
    b.text(
        &fmt_val(s.temp, "°C"),
        776,
        162,
        22,
        DIN_SEMI,
        600,
        p.accent,
        0,
    );
    b.text(
        &format!("{} · {}", fmt_val(s.core, " MHz"), fmt_val(s.power, " W")),
        776,
        196,
        11,
        DIN_SEMI,
        600,
        p.sub,
        0,
    );

    b.text("VRAM", 632, 258, 10, SANS_MED, 600, p.sub, -1);
    b.text(&fmt_val(s.vram, "%"), 784, 258, 13, DIN_SEMI, 600, p.ink, 1);
    draw_gb_split(
        b,
        s.vram_used,
        s.vram_total,
        932,
        258,
        13,
        p.ink,
        p.sub,
        false,
    );

    b.text("MEM", 632, 293, 10, SANS_MED, 600, p.sub, -1);
    b.text(
        &fmt_val(s.mem_busy, "%"),
        784,
        293,
        13,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );
    b.text(
        &fmt_val(s.mem_clock, " MHz"),
        932,
        293,
        13,
        DIN_SEMI,
        600,
        p.ink,
        1,
    );

    b.text("FAN", 632, 326, 10, SANS_MED, 600, p.faint, -1);
    b.text(&gpu_fan_text(s), 932, 326, 13, DIN_SEMI, 600, p.body, 1);

    // 5) 中央控制台：中文日期 + 建筑大时钟 + 曲线图例 + DRAM / I/O / NET
    let date_cn = format!("{:02}月{:02}日", t.month, t.day);
    let week_cn = format!("星期{}", weekday_cn(t.weekday));
    b.text(&date_cn, 362, 30, 13, SANS_MED, 500, p.ink, -1);
    b.text(&week_cn, 598, 30, 12, SANS_MED, 500, p.accent, 1);

    let full_clock = format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    b.text(&full_clock, 480, 77, 58, DISPLAY_COND, 300, p.ink, 0);
    draw_slot_bar(
        b,
        362,
        114,
        236,
        3,
        (t.second as f32 / 59.0).clamp(0.02, 1.0),
        p.slot_bg,
        p.slot_hi,
        p.accent,
        p.accent,
    );

    b.text("100", 369, 144, 9, DIN_LIGHT, 400, p.faint, -1);
    b.text("50", 369, 180, 9, DIN_LIGHT, 400, p.faint, -1);

    let g_leg = format!("GPU {}", fmt_val(s.gpu, "%"));
    let g_w = b.text(&g_leg, 590, 144, 9, SANS_MED, 600, p.sub, 1);
    b.disk((590 - g_w - 7) as f32, 144., 3., p.gpu_col);
    let c_right = 590 - g_w - 16;
    let c_leg = format!("CPU {}", fmt_val(s.cpu, "%"));
    let c_w = b.text(&c_leg, c_right, 144, 9, SANS_MED, 600, p.sub, 1);
    b.disk((c_right - c_w - 7) as f32, 144., 3., p.cpu_col);

    b.text("DRAM", 362, 258, 10, SANS_MED, 600, p.sub, -1);
    b.text(&fmt_val(s.ram, "%"), 468, 258, 13, DIN_SEMI, 600, p.ink, 1);
    draw_gb_split(b, s.ram_used, s.ram_total, 598, 258, 13, p.ink, p.sub, true);
    draw_slot_bar(
        b,
        362,
        275,
        236,
        3,
        m.blend(m.from.ram, m.to.ram) / 100.0,
        p.slot_bg,
        p.slot_hi,
        p.ink,
        p.accent,
    );

    b.text("I/O", 362, 293, 10, SANS_MED, 600, p.sub, -1);
    let r_str = fmt_rate_spaced(s.disk_read);
    let r_px = b.text(&r_str, 490, 293, 13, DIN_SEMI, 600, p.ink, 1);
    b.text("R", 490 - r_px - 5, 293, 9, SANS_MED, 600, p.accent, 1);
    let w_str = fmt_rate_spaced(s.disk_write);
    let w_px = b.text(&w_str, 598, 293, 13, DIN_SEMI, 600, p.body, 1);
    b.text("W", 598 - w_px - 5, 293, 9, SANS_MED, 600, p.sub, 1);

    b.text("NET", 362, 326, 10, SANS_MED, 600, p.faint, -1);
    let u_str = fmt_rate_spaced(s.tx);
    let u_px = b.text(&u_str, 490, 326, 13, DIN_SEMI, 600, p.body, 1);
    b.text("↑", 490 - u_px - 5, 325, 11, UI, 700, p.accent, 1);
    let dn_str = fmt_rate_spaced(s.rx);
    let dn_px = b.text(&dn_str, 598, 326, 13, DIN_SEMI, 600, p.body, 1);
    b.text("↓", 598 - dn_px - 5, 325, 11, UI, 700, p.gpu_col, 1);
}

// ============================================================================
// 16：星夜 · 画室（梵高厚涂油画 × 300g 手撕棉纸横向标本单 + 洒金蓝染棉纸叠卡）
// ============================================================================

fn draw_vangogh_atelier(b: &mut Canvas, s: Stats, t: Time, m: Motion) {
    const INK: Ink = 0x1e1b18;
    const INK_SEC: Ink = 0x574f44;
    const INK_MUT: Ink = 0x887e6e;
    const PRUSSIAN: Ink = 0x1d3f73;
    const SIENNA: Ink = 0xc24822;
    const GOLD_L: Ink = 0xa67d2c;

    const CREAM: Ink = 0xfaf3e3;
    const GOLD_D: Ink = 0xecc870;
    const WARM: Ink = 0xf5844a;
    const MIST: Ink = 0xc6d3e6;
    const FAINT: Ink = 0x90a4c2;

    // ---- 左侧手撕水彩棉纸：上栏 CPU 横向标本 ----
    b.text("CPU", 67, 58, 11, DIN_SEMI, 600, CREAM, 0);
    b.text(cpu_model(), 94, 58, 11, DIN_LIGHT, 400, INK_SEC, -1);

    let c_big = m.from.cpu.unwrap_or(0) >= 100 || m.to.cpu.unwrap_or(0) >= 100;
    let cw = b.rolling_w(
        m,
        m.from.cpu,
        m.to.cpu,
        46,
        121,
        if c_big { 62 } else { 78 },
        SERIF_SC_LIGHT,
        300,
        INK,
        -1,
    );
    b.text("%", 50 + cw, 139, 22, SERIF_SC_LIGHT, 400, GOLD_L, -1);

    b.text("TEMP", 225, 65, 9, SANS_MED, 600, SIENNA, -1);
    b.text(
        &fmt_val(s.cpu_temp, "°C"),
        316,
        64,
        30,
        DIN_SEMI,
        700,
        SIENNA,
        1,
    );

    b.text("CLOCK", 348, 56, 9, SANS_MED, 600, INK_MUT, -1);
    b.text(
        &fmt_val(s.cpu_mhz, " MHz"),
        348,
        72,
        14,
        DIN_SEMI,
        600,
        INK,
        -1,
    );

    b.text("POWER", 470, 56, 9, SANS_MED, 600, INK_MUT, -1);
    b.text(&fmt_val(s.cpu_w, " W"), 470, 72, 14, DIN_SEMI, 600, INK, -1);

    let cf = (334.0 * (m.blend(m.from.cpu, m.to.cpu) / 100.0).clamp(0., 1.)).round() as i32;
    if cf > 0 {
        let w = cf.max(8);
        b.rect(216, 98, w, 5, PRUSSIAN);
        b.rect(216 + w - 5, 98, 5, 5, SIENNA);
    }

    b.text("P-CORE", 216, 134, 9, SANS_MED, 600, INK_MUT, -1);
    let pw = b.text(
        &fmt_val(s.p_load, "%"),
        216,
        152,
        13,
        DIN_SEMI,
        600,
        INK,
        -1,
    );
    b.text(
        &fmt_val(s.p_mhz.or(s.cpu_mhz), "M"),
        216 + pw + 8,
        152,
        13,
        DIN_LIGHT,
        400,
        INK_SEC,
        -1,
    );

    b.text("E-CORE", 348, 134, 9, SANS_MED, 600, INK_MUT, -1);
    let ew = b.text(
        &fmt_val(s.e_load, "%"),
        348,
        152,
        13,
        DIN_SEMI,
        600,
        INK,
        -1,
    );
    b.text(
        &fmt_val(s.e_mhz, "M"),
        348 + ew + 8,
        152,
        13,
        DIN_LIGHT,
        400,
        INK_SEC,
        -1,
    );

    b.text("FAN", 470, 134, 9, SANS_MED, 600, INK_MUT, -1);
    b.text(&cpu_fan_text(s), 470, 152, 13, DIN_SEMI, 600, INK_SEC, -1);

    // ---- 左侧手撕水彩棉纸：下栏 GPU 横向标本 ----
    b.text("GPU", 67, 204, 11, DIN_SEMI, 600, CREAM, 0);
    b.text(gpu_model(), 94, 204, 11, DIN_LIGHT, 400, INK_SEC, -1);

    let g_big = m.from.gpu.unwrap_or(0) >= 100 || m.to.gpu.unwrap_or(0) >= 100;
    let gw = b.rolling_w(
        m,
        m.from.gpu,
        m.to.gpu,
        46,
        268,
        if g_big { 62 } else { 78 },
        SERIF_SC_LIGHT,
        300,
        INK,
        -1,
    );
    b.text("%", 50 + gw, 286, 22, SERIF_SC_LIGHT, 400, GOLD_L, -1);

    b.text("TEMP", 225, 213, 9, SANS_MED, 600, SIENNA, -1);
    b.text(
        &fmt_val(s.temp, "°C"),
        316,
        212,
        30,
        DIN_SEMI,
        700,
        SIENNA,
        1,
    );

    b.text("CLOCK", 348, 204, 9, SANS_MED, 600, INK_MUT, -1);
    b.text(
        &fmt_val(s.core, " MHz"),
        348,
        220,
        14,
        DIN_SEMI,
        600,
        INK,
        -1,
    );

    b.text("POWER", 470, 204, 9, SANS_MED, 600, INK_MUT, -1);
    b.text(
        &fmt_val(s.power, " W"),
        470,
        220,
        14,
        DIN_SEMI,
        600,
        INK,
        -1,
    );

    let gf = (334.0 * (m.blend(m.from.gpu, m.to.gpu) / 100.0).clamp(0., 1.)).round() as i32;
    if gf > 0 {
        let w = gf.max(8);
        b.rect(216, 246, w, 5, PRUSSIAN);
        b.rect(216 + w - 5, 246, 5, 5, SIENNA);
    }

    b.text(
        &format!("VRAM · {}", fmt_val(s.vram, "%")),
        216,
        282,
        9,
        SANS_MED,
        600,
        INK_MUT,
        -1,
    );
    match (s.vram_used, s.vram_total) {
        (Some(u), Some(tot)) => {
            let u_s = format!("{:.1}", u as f64 / 1024.);
            let uw = b.text(&u_s, 216, 300, 13, DIN_SEMI, 600, INK, -1);
            b.text(
                &format!("/{:.1}G", tot as f64 / 1024.),
                216 + uw + 2,
                300,
                13,
                DIN_LIGHT,
                400,
                INK_SEC,
                -1,
            );
        }
        _ => {
            b.text("– / –G", 216, 300, 13, DIN_LIGHT, 400, INK_SEC, -1);
        }
    }

    b.text(
        &format!("MEM · {}", fmt_val(s.mem_busy, "%")),
        348,
        282,
        9,
        SANS_MED,
        600,
        INK_MUT,
        -1,
    );
    b.text(
        &fmt_val(s.mem_clock, " MHz"),
        348,
        300,
        13,
        DIN_SEMI,
        600,
        INK,
        -1,
    );

    b.text("FAN", 470, 282, 9, SANS_MED, 600, INK_MUT, -1);
    b.text(&gpu_fan_text(s), 470, 300, 13, DIN_SEMI, 600, INK_SEC, -1);

    // ---- 右下洒金蓝染手工棉纸便签（严格避开上方金色新月） ----
    let date_cn = format!("{:02}月{:02}日", t.month, t.day);
    let week_cn = format!("星期{}", weekday_cn(t.weekday));
    b.text(&date_cn, 630, 176, 12, SERIF_SC_MED, 500, CREAM, -1);
    b.text(&week_cn, 902, 176, 11, SANS_MED, 500, GOLD_D, 1);

    let full_clock = format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    b.text(&full_clock, 766, 211, 44, DISPLAY_COND, 300, CREAM, 0);

    let sw = ((t.second as f32 / 59.0).clamp(0.02, 1.0) * 272.0).round() as i32;
    b.rect(630, 236, sw.max(6), 3, GOLD_D);

    b.text("DRAM", 630, 254, 10, SANS_MED, 600, MIST, -1);
    b.text(&fmt_val(s.ram, "%"), 756, 254, 13, DIN_SEMI, 600, CREAM, 1);
    draw_gb_split(b, s.ram_used, s.ram_total, 902, 254, 13, CREAM, MIST, true);

    let rw = (272.0 * (m.blend(m.from.ram, m.to.ram) / 100.0).clamp(0., 1.)).round() as i32;
    if rw > 0 {
        let w = rw.max(6);
        b.rect(630, 267, w, 3, CREAM);
        b.rect(630 + w - 5, 267, 5, 3, GOLD_D);
    }

    b.text("I/O", 630, 286, 10, SANS_MED, 600, MIST, -1);
    let r_str = fmt_rate_spaced(s.disk_read);
    let r_px = b.text(&r_str, 790, 286, 13, DIN_SEMI, 600, CREAM, 1);
    b.text("R", 790 - r_px - 6, 286, 9, SANS_MED, 600, GOLD_D, 1);
    let w_str = fmt_rate_spaced(s.disk_write);
    let w_px = b.text(&w_str, 902, 286, 13, DIN_SEMI, 600, MIST, 1);
    b.text("W", 902 - w_px - 6, 286, 9, SANS_MED, 600, FAINT, 1);

    b.text("NET", 630, 311, 10, SANS_MED, 600, FAINT, -1);
    let u_str = fmt_rate_spaced(s.tx);
    let u_px = b.text(&u_str, 790, 311, 13, DIN_SEMI, 600, CREAM, 1);
    b.text("↑", 790 - u_px - 6, 310, 11, UI, 700, WARM, 1);
    let dn_str = fmt_rate_spaced(s.rx);
    let dn_px = b.text(&dn_str, 902, 311, 13, DIN_SEMI, 600, MIST, 1);
    b.text("↓", 902 - dn_px - 6, 310, 11, UI, 700, GOLD_D, 1);
}

// ============================================================================
// 17：荧光 · ES03（索尼 ES 拉丝黑铝 × 烟熏玻璃荧光管 VFD + 立体声峰值电平仪）
// ============================================================================

fn seg_bits(ch: char) -> [bool; 7] {
    match ch {
        '0' => [true, true, true, true, true, true, false],
        '1' => [false, true, true, false, false, false, false],
        '2' => [true, true, false, true, true, false, true],
        '3' => [true, true, true, true, false, false, true],
        '4' => [false, true, true, false, false, true, true],
        '5' => [true, false, true, true, false, true, true],
        '6' => [true, false, true, true, true, true, true],
        '7' => [true, true, true, false, false, false, false],
        '8' => [true, true, true, true, true, true, true],
        '9' => [true, true, true, true, false, true, true],
        '-' => [false, false, false, false, false, false, true],
        _ => [false; 7],
    }
}

fn seg_path(pts: [(f32, f32); 6]) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    for p in &pts[1..] {
        pb.line_to(p.0, p.1);
    }
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
fn draw_vfd_digit(
    b: &mut Canvas,
    ch: char,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    lit: Ink,
    core: Ink,
) {
    let bits = seg_bits(ch);
    let slant = 0.06f32;
    let gap = (t * 0.27).max(1.1);
    let pt =
        |px_l: f32, py_l: f32| -> (f32, f32) { (x + px_l + (h * 0.5 - py_l) * slant, y + py_l) };

    let make_segs = |thick: f32, g: f32| -> [[(f32, f32); 6]; 7] {
        let ht = thick * 0.5;
        let mh = h * 0.5;
        let hseg = |xl: f32, xr: f32, yc: f32| {
            [
                pt(xl + g, yc),
                pt(xl + g + ht, yc - ht),
                pt(xr - g - ht, yc - ht),
                pt(xr - g, yc),
                pt(xr - g - ht, yc + ht),
                pt(xl + g + ht, yc + ht),
            ]
        };
        let vseg = |xc: f32, yt: f32, yb: f32| {
            [
                pt(xc, yt + g),
                pt(xc + ht, yt + g + ht),
                pt(xc + ht, yb - g - ht),
                pt(xc, yb - g),
                pt(xc - ht, yb - g - ht),
                pt(xc - ht, yt + g + ht),
            ]
        };
        let half_t = t * 0.5;
        [
            hseg(half_t, w - half_t, half_t),
            vseg(w - half_t, half_t, mh),
            vseg(w - half_t, mh, h - half_t),
            hseg(half_t, w - half_t, h - half_t),
            vseg(half_t, mh, h - half_t),
            vseg(half_t, half_t, mh),
            hseg(half_t, w - half_t, mh),
        ]
    };

    let main_segs = make_segs(t, gap);
    let core_segs = make_segs(t * 0.44, gap * 1.35);

    for i in 0..7 {
        if !bits[i] {
            continue;
        }
        // 1) 2mm 悬空荧光阳极基板微影
        let mut sh = main_segs[i];
        for p in &mut sh {
            p.0 += 2.0;
            p.1 += 2.5;
        }
        if let Some(p) = seg_path(sh) {
            gfx::fill_path_alpha(b, &p, 0x010404, 150);
        }
        // 2) 双层轻盈烟熏玻璃荧光辉晕 + 实心荧光段
        if let Some(p) = seg_path(main_segs[i]) {
            gfx::stroke_path_alpha(b, &p, 5.2, lit, 34);
            gfx::stroke_path_alpha(b, &p, 2.2, lit, 72);
            gfx::fill_path_alpha(b, &p, lit, 255);
        }
        // 3) 炽白荧光灯芯中脊
        if let Some(p) = seg_path(core_segs[i]) {
            gfx::fill_path_alpha(b, &p, core, 185);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_vfd_str(
    b: &mut Canvas,
    text: &str,
    x0: f32,
    y0: f32,
    dw: f32,
    dh: f32,
    thick: f32,
    spacing: f32,
    lit: Ink,
    core: Ink,
    align: i32,
) {
    let mut total = 0.0f32;
    let chars: Vec<char> = text.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        total += if ch == ':' { dw * 0.34 } else { dw };
        if idx + 1 < chars.len() {
            total += if ch == ':' { spacing * 0.6 } else { spacing };
        }
    }
    let mut cx = match align {
        0 => x0 - total * 0.5,
        1 => x0 - total,
        _ => x0,
    };
    let slant = 0.06f32;
    for ch in chars {
        if ch == ':' {
            let cw = dw * 0.34;
            let mid_x = cx + cw * 0.5;
            let r = thick * 0.62;
            for frac in [0.30f32, 0.70] {
                let py = y0 + dh * frac;
                let sx = mid_x + dh * (0.5 - frac) * slant;
                let mut g = PathBuilder::new();
                g.push_circle(sx, py, r + 2.5);
                if let Some(p) = g.finish() {
                    gfx::fill_path_alpha(b, &p, lit, 58);
                }
                b.disk(sx, py, r, lit);
                b.disk(sx, py, r * 0.55, core);
            }
            cx += cw + spacing * 0.6;
        } else {
            draw_vfd_digit(b, ch, cx, y0, dw, dh, thick, lit, core);
            cx += dw + spacing;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_vfd_vu(
    b: &mut Canvas,
    x0: f32,
    y0: i32,
    total_w: f32,
    seg_h: i32,
    count: usize,
    pct: f32,
    peak_pct: f32,
) {
    let gap = 3.0f32;
    let seg_w = (total_w - (count as f32 - 1.0) * gap) / count as f32;
    let lit_n = ((pct.clamp(0., 100.) / 100.0) * count as f32).round() as usize;
    let peak_idx = if peak_pct > 1.0 {
        Some(
            (((peak_pct.clamp(0., 100.) / 100.0) * count as f32).round() as usize)
                .saturating_sub(1)
                .min(count - 1),
        )
    } else {
        None
    };

    for i in 0..count {
        if i >= lit_n && peak_idx != Some(i) {
            continue;
        }
        let sx = (x0 + i as f32 * (seg_w + gap)).round() as i32;
        let sw = seg_w.round().max(2.) as i32;
        let pos = (i + 1) as f32 / count as f32;
        let col = if pos > 0.86 {
            0xff663a
        } else if pos > 0.70 {
            0xffb848
        } else {
            0x4af6ce
        };
        gfx::fill_rounded_alpha(
            b,
            sx as f32 - 1.0,
            y0 as f32 - 1.0,
            sw as f32 + 2.0,
            seg_h as f32 + 2.0,
            1.5,
            col,
            48,
        );
        b.rect(sx, y0, sw, seg_h, col);
        if seg_h >= 6 && sw >= 4 {
            gfx::fill_rounded_alpha(
                b,
                sx as f32 + 1.0,
                (y0 + seg_h / 2 - 1) as f32,
                (sw - 2) as f32,
                2.0,
                0.5,
                0xeefff8,
                130,
            );
        }
    }
}

fn fmt_vfd_2(v: Value) -> String {
    match v {
        None => "--".into(),
        Some(n) if n >= 100 => n.to_string(),
        Some(n) => format!("{n:>2}"),
    }
}

fn draw_vfd_sony_es(b: &mut Canvas, s: Stats, t: Time, m: Motion, history: &History) {
    const MINT_LIT: Ink = 0x48f8d0;
    const MINT_CORE: Ink = 0xe4fff8;
    const AMBER_LIT: Ink = 0xff8a42;
    const AMBER_CORE: Ink = 0xffecd0;
    const ICE_LIT: Ink = 0xcefcf6;
    const ICE_CORE: Ink = 0xfaffff;

    const GOLD_ES: Ink = 0xceb886;
    const SILK_HI: Ink = 0xb6bcc4;
    const SILK_LO: Ink = 0x727882;

    const PHOS_MINT: Ink = 0x72f2ce;
    const PHOS_DIM: Ink = 0x52ae98;
    const PHOS_FAINT: Ink = 0x387a6c;
    const PHOS_AMB: Ink = 0xff904a;
    const PHOS_ICE: Ink = 0xd6faf4;

    // 1) 顶部喷砂阳极铝面板丝印（严格 y = 24 安全区内！）
    b.text("VALKYRIE", 48, 24, 11, DIN_SEMI, 600, GOLD_ES, -1);
    b.text(
        "ES-03  ·  VACUUM FLUORESCENT MONITOR",
        116,
        24,
        10,
        DIN_LIGHT,
        400,
        SILK_LO,
        -1,
    );
    let date_cn = format!(
        "{:02}月{:02}日 · 星期{}",
        t.month,
        t.day,
        weekday_cn(t.weekday)
    );
    b.text(&date_cn, 928, 24, 11, SANS_MED, 500, SILK_HI, 1);

    // 2) 点亮 7 段荧光管大数字（自适应 2 位 / 3 位绝不溢出）
    let cpu_str = fmt_vfd_2(s.cpu);
    let (cdw, csp) = if cpu_str.len() >= 3 {
        (30., 7.)
    } else {
        (42., 11.)
    };
    draw_vfd_str(
        b, &cpu_str, 56., 94., cdw, 74., 6.6, csp, MINT_LIT, MINT_CORE, -1,
    );

    let ctmp_str = fmt_vfd_2(s.cpu_temp);
    let (ctdw, ctsp) = if ctmp_str.len() >= 3 {
        (16., 4.)
    } else {
        (23., 6.)
    };
    draw_vfd_str(
        b, &ctmp_str, 292., 92., ctdw, 40., 4.0, ctsp, AMBER_LIT, AMBER_CORE, 1,
    );

    let gpu_str = fmt_vfd_2(s.gpu);
    let (gdw, gsp) = if gpu_str.len() >= 3 {
        (30., 7.)
    } else {
        (42., 11.)
    };
    draw_vfd_str(
        b, &gpu_str, 360., 94., gdw, 74., 6.6, gsp, MINT_LIT, MINT_CORE, -1,
    );

    let gtmp_str = fmt_vfd_2(s.temp);
    let (gtdw, gtsp) = if gtmp_str.len() >= 3 {
        (16., 4.)
    } else {
        (23., 6.)
    };
    draw_vfd_str(
        b, &gtmp_str, 594., 92., gtdw, 40., 4.0, gtsp, AMBER_LIT, AMBER_CORE, 1,
    );

    let clock_str = format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    draw_vfd_str(
        b, &clock_str, 780., 102., 25., 46., 4.4, 6.5, ICE_LIT, ICE_CORE, 0,
    );

    // 3) 玻璃管内铭牌与核心副读数
    b.text("CPU", 72, 70, 10, DIN_SEMI, 600, PHOS_MINT, 0);
    b.text(cpu_model(), 316, 70, 12, DIN_LIGHT, 400, PHOS_DIM, 1);
    b.text("%", 164, 156, 18, DIN_SEMI, 600, PHOS_DIM, -1);
    b.text("°C", 298, 122, 13, DIN_SEMI, 600, PHOS_AMB, -1);
    b.text(
        &fmt_val(s.cpu_mhz, " MHz"),
        316,
        148,
        13,
        DIN_SEMI,
        600,
        PHOS_ICE,
        1,
    );
    b.text(
        &fmt_val(s.cpu_w, " W"),
        316,
        166,
        12,
        DIN_LIGHT,
        400,
        PHOS_DIM,
        1,
    );

    b.text("GPU", 376, 70, 10, DIN_SEMI, 600, PHOS_MINT, 0);
    b.text(gpu_model(), 614, 70, 12, DIN_LIGHT, 400, PHOS_DIM, 1);
    b.text("%", 468, 156, 18, DIN_SEMI, 600, PHOS_DIM, -1);
    b.text("°C", 600, 122, 13, DIN_SEMI, 600, PHOS_AMB, -1);
    b.text(
        &fmt_val(s.core, " MHz"),
        614,
        148,
        13,
        DIN_SEMI,
        600,
        PHOS_ICE,
        1,
    );
    b.text(
        &fmt_val(s.power, " W"),
        614,
        166,
        12,
        DIN_LIGHT,
        400,
        PHOS_DIM,
        1,
    );

    b.text("CLOCK", 675, 70, 10, DIN_SEMI, 600, PHOS_ICE, 0);
    b.text("SYNC · 24H", 908, 70, 9, DIN_SEMI, 600, PHOS_FAINT, 1);
    b.text("PEAK HOLD  ON", 652, 172, 9, DIN_SEMI, 600, PHOS_FAINT, -1);
    let ram_cap = match (s.ram_used, s.ram_total) {
        (Some(u), Some(tot)) => format!("{:.1} / {:.0} GB", u as f64 / 1024., tot as f64 / 1024.),
        _ => "– / – GB".into(),
    };
    b.text(&ram_cap, 908, 172, 12, DIN_LIGHT, 400, PHOS_DIM, 1);

    // 4) 立体声 L/R 荧光 VU 峰值电平仪（自动从真实 history 取近期峰值作为 Peak-Hold 亮块！）
    let cpu_now = m.blend(m.from.cpu, m.to.cpu);
    let gpu_now = m.blend(m.from.gpu, m.to.gpu);
    let cpu_peak = history
        .series(0)
        .iter()
        .flatten()
        .max()
        .copied()
        .map_or(cpu_now, |v| (v as f32).max(cpu_now));
    let gpu_peak = history
        .series(1)
        .iter()
        .flatten()
        .max()
        .copied()
        .map_or(gpu_now, |v| (v as f32).max(gpu_now));

    draw_vfd_vu(b, 102., 206, 510., 10, 36, cpu_now, cpu_peak);
    draw_vfd_vu(b, 102., 242, 510., 10, 36, gpu_now, gpu_peak);

    let ram_now = m.blend(m.from.ram, m.to.ram);
    let vram_now = m.blend(m.from.vram, m.to.vram);
    draw_vfd_vu(b, 700., 206, 166., 10, 14, ram_now, ram_now);
    draw_vfd_vu(b, 700., 242, 166., 10, 14, vram_now, vram_now);

    b.text("CPU", 54, 211, 10, DIN_SEMI, 600, PHOS_MINT, -1);
    b.text("GPU", 54, 247, 10, DIN_SEMI, 600, PHOS_MINT, -1);
    for (pct_s, lbl) in [
        (0.0f32, "0"),
        (0.2, "20"),
        (0.4, "40"),
        (0.6, "60"),
        (0.8, "80"),
        (1.0, "PEAK"),
    ] {
        let sx = (102.0 + 510.0 * pct_s).round() as i32;
        let al = if pct_s == 0.0 {
            -1
        } else if pct_s == 1.0 {
            1
        } else {
            0
        };
        let col = if pct_s >= 0.8 { PHOS_AMB } else { PHOS_FAINT };
        b.text(lbl, sx, 229, 9, DIN_SEMI, 600, col, al);
    }

    b.text("DRAM", 652, 211, 10, DIN_SEMI, 600, PHOS_DIM, -1);
    b.text(
        &fmt_val(s.ram, "%"),
        908,
        211,
        13,
        DIN_SEMI,
        600,
        PHOS_ICE,
        1,
    );
    b.text("VRAM", 652, 247, 10, DIN_SEMI, 600, PHOS_DIM, -1);
    b.text(
        &fmt_val(s.vram, "%"),
        908,
        247,
        13,
        DIN_SEMI,
        600,
        PHOS_ICE,
        1,
    );
    b.text("0", 700, 229, 9, DIN_SEMI, 600, PHOS_FAINT, -1);
    b.text("50", 783, 229, 9, DIN_SEMI, 600, PHOS_FAINT, 0);
    b.text("100%", 866, 229, 9, DIN_SEMI, 600, PHOS_FAINT, 1);

    // 5) 管内底部安静副遥测行
    b.text("P-CORE", 54, 284, 9, SANS_MED, 600, PHOS_FAINT, -1);
    b.text(
        &fmt_val(s.p_load, "%"),
        108,
        284,
        13,
        DIN_SEMI,
        600,
        PHOS_ICE,
        -1,
    );
    b.text(
        &fmt_val(s.p_mhz.or(s.cpu_mhz), "M"),
        148,
        284,
        12,
        DIN_LIGHT,
        400,
        PHOS_DIM,
        -1,
    );

    b.text("E-CORE", 54, 304, 9, SANS_MED, 600, PHOS_FAINT, -1);
    b.text(
        &fmt_val(s.e_load, "%"),
        108,
        304,
        13,
        DIN_SEMI,
        600,
        PHOS_ICE,
        -1,
    );
    b.text(
        &fmt_val(s.e_mhz, "M"),
        148,
        304,
        12,
        DIN_LIGHT,
        400,
        PHOS_DIM,
        -1,
    );

    b.text("VRAM", 236, 284, 9, SANS_MED, 600, PHOS_FAINT, -1);
    let vr_txt = match (s.vram_used, s.vram_total) {
        (Some(u), Some(tot)) => format!("{:.1} / {:.1}G", u as f64 / 1024., tot as f64 / 1024.),
        _ => "– / –G".into(),
    };
    b.text(&vr_txt, 280, 284, 12, DIN_LIGHT, 400, PHOS_ICE, -1);

    b.text("MEM", 236, 304, 9, SANS_MED, 600, PHOS_FAINT, -1);
    b.text(
        &format!(
            "{} · {}",
            fmt_val(s.mem_busy, "%"),
            fmt_val(s.mem_clock, "M")
        ),
        280,
        304,
        12,
        DIN_LIGHT,
        400,
        PHOS_DIM,
        -1,
    );

    b.text("CPU FAN", 454, 284, 9, SANS_MED, 600, PHOS_FAINT, -1);
    b.text(&cpu_fan_text(s), 614, 284, 13, DIN_SEMI, 600, PHOS_DIM, 1);

    b.text("GPU FAN", 454, 304, 9, SANS_MED, 600, PHOS_FAINT, -1);
    b.text(&gpu_fan_text(s), 614, 304, 13, DIN_SEMI, 600, PHOS_DIM, 1);

    b.text("I/O", 652, 284, 9, SANS_MED, 600, PHOS_FAINT, -1);
    b.text(
        &format!("R {}", fmt_rate_spaced(s.disk_read)),
        782,
        284,
        13,
        DIN_SEMI,
        600,
        PHOS_ICE,
        1,
    );
    b.text(
        &format!("W {}", fmt_rate_spaced(s.disk_write)),
        908,
        284,
        12,
        DIN_LIGHT,
        400,
        PHOS_DIM,
        1,
    );

    b.text("NET", 652, 304, 9, SANS_MED, 600, PHOS_FAINT, -1);
    let up_s = fmt_rate_spaced(s.tx);
    let up_w = b.text(&up_s, 782, 304, 13, DIN_SEMI, 600, PHOS_ICE, 1);
    b.text("↑", 782 - up_w - 5, 303, 11, UI, 700, PHOS_AMB, 1);
    let dn_s = fmt_rate_spaced(s.rx);
    let dn_w = b.text(&dn_s, 908, 304, 12, DIN_LIGHT, 400, PHOS_DIM, 1);
    b.text("↓", 908 - dn_w - 5, 303, 11, UI, 700, PHOS_MINT, 1);
}

// ============================================================================
// 18 & 19：莫兰迪 · 燕麦 & 莫兰迪 · 暮灰（960×360 原生 Hi-Bit 高精像素字体与控件）
// 纯整数内存像素绘制，零模糊抗锯齿，零滤镜，~1.0 ms/帧极致性能！
// ============================================================================

fn px_rect(b: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, col: Ink) {
    let w = x1 - x0 + 1;
    let h = y1 - y0 + 1;
    if w <= 0 || h <= 0 {
        return;
    }
    let cw = b.0.width() as i32;
    let ch = b.0.height() as i32;
    let rx0 = x0.max(0);
    let ry0 = y0.max(0);
    let rx1 = (x1 + 1).min(cw);
    let ry1 = (y1 + 1).min(ch);
    if rx0 >= rx1 || ry0 >= ry1 {
        return;
    }
    let c = rgb(col);
    let data = b.0.data_mut();
    for y in ry0..ry1 {
        let row = (y * cw) as usize * 4;
        for x in rx0..rx1 {
            let off = row + x as usize * 4;
            data[off..off + 3].copy_from_slice(&c);
        }
    }
}

fn hero_glyph(ch: char) -> &'static [&'static str] {
    match ch {
        '0' => &[
            "..#####..",
            ".#######.",
            "###...###",
            "##.....##",
            "##....###",
            "##...####",
            "##..##.##",
            "##.##..##",
            "####...##",
            "###....##",
            "###...###",
            ".#######.",
            "..#####..",
        ],
        '1' => &[
            "...###...",
            "..####...",
            ".#####...",
            "###.##...",
            "....##...",
            "....##...",
            "....##...",
            "....##...",
            "....##...",
            "....##...",
            "....##...",
            ".#######.",
            ".#######.",
        ],
        '2' => &[
            ".######..",
            "########.",
            "##....###",
            "......###",
            "......##.",
            ".....###.",
            "....###..",
            "...###...",
            "..###....",
            ".###.....",
            "###...##.",
            "#########",
            "#########",
        ],
        '3' => &[
            ".######..",
            "########.",
            "##....###",
            ".......##",
            "......###",
            "..######.",
            "..######.",
            "......###",
            ".......##",
            ".......##",
            "##....###",
            "########.",
            ".######..",
        ],
        '4' => &[
            ".....###.",
            "....####.",
            "...#####.",
            "..###.##.",
            ".###..##.",
            "###...##.",
            "##....##.",
            "#########",
            "#########",
            "......##.",
            "......##.",
            "......##.",
            "......##.",
        ],
        '5' => &[
            "########.",
            "########.",
            "##.......",
            "##.......",
            "#######..",
            "########.",
            "......###",
            ".......##",
            ".......##",
            ".......##",
            "##....###",
            "########.",
            ".######..",
        ],
        '6' => &[
            "..######.",
            ".#######.",
            "###......",
            "##.......",
            "#######..",
            "########.",
            "###...###",
            "##.....##",
            "##.....##",
            "##.....##",
            "###...###",
            ".#######.",
            "..#####..",
        ],
        '7' => &[
            "#########",
            "#########",
            "##....###",
            "......##.",
            ".....###.",
            "....###..",
            "....##...",
            "...###...",
            "...##....",
            "..###....",
            "..##.....",
            "..##.....",
            "..##.....",
        ],
        '8' => &[
            "..#####..",
            ".#######.",
            "###...###",
            "##.....##",
            "###...###",
            ".#######.",
            ".#######.",
            "###...###",
            "##.....##",
            "##.....##",
            "###...###",
            ".#######.",
            "..#####..",
        ],
        '9' => &[
            "..#####..",
            ".#######.",
            "###...###",
            "##.....##",
            "##.....##",
            "###...###",
            ".########",
            "..#######",
            ".......##",
            "......###",
            "##...###.",
            ".######..",
            ".#####...",
        ],
        ':' => &[
            "...", "...", "...", ".##", ".##", ".##", "...", "...", ".##", ".##", ".##", "...",
            "...",
        ],
        '%' => &[
            ".##....#.",
            "####..##.",
            "####.##..",
            ".##.##...",
            "...##....",
            "..##.....",
            ".##..##..",
            "##..####.",
            "#...####.",
            ".....##..",
            ".........",
            ".........",
            ".........",
        ],
        '°' => &[
            ".###.", "##.##", "##.##", ".###.", ".....", ".....", ".....", ".....", ".....",
            ".....", ".....", ".....", ".....",
        ],
        'C' => &[
            "..######.",
            ".########",
            "###....##",
            "##.......",
            "##.......",
            "##.......",
            "##.......",
            "##.......",
            "##.......",
            "##.......",
            "###....##",
            ".########",
            "..######.",
        ],
        '-' | '–' => &[
            ".......", ".......", ".......", ".......", ".......", "#######", "#######", ".......",
            ".......", ".......", ".......", ".......", ".......",
        ],
        _ => &[
            "....", "....", "....", "....", "....", "....", "....", "....", "....", "....", "....",
            "....", "....",
        ],
    }
}

fn body_glyph(ch: char) -> &'static [&'static str] {
    match ch.to_ascii_uppercase() {
        'A' => &[
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#", ".....",
        ],
        'B' => &[
            "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####.", ".....",
        ],
        'C' => &[
            ".####", "#....", "#....", "#....", "#....", "#....", ".####", ".....",
        ],
        'D' => &[
            "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####.", ".....",
        ],
        'E' => &[
            "#####", "#....", "#....", "####.", "#....", "#....", "#####", ".....",
        ],
        'F' => &[
            "#####", "#....", "#....", "####.", "#....", "#....", "#....", ".....",
        ],
        'G' => &[
            ".####", "#....", "#....", "#.###", "#...#", "#...#", ".####", ".....",
        ],
        'H' => &[
            "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#", ".....",
        ],
        'I' => &["###", ".#.", ".#.", ".#.", ".#.", ".#.", "###", "..."],
        'J' => &[
            "..###", "...#.", "...#.", "...#.", "#..#.", "#..#.", ".##..", ".....",
        ],
        'K' => &[
            "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#", ".....",
        ],
        'L' => &[
            "#....", "#....", "#....", "#....", "#....", "#....", "#####", ".....",
        ],
        'M' => &[
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#", ".....",
        ],
        'N' => &[
            "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#", ".....",
        ],
        'O' => &[
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.", ".....",
        ],
        'P' => &[
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....", ".....",
        ],
        'Q' => &[
            ".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#", ".....",
        ],
        'R' => &[
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#", ".....",
        ],
        'S' => &[
            ".####", "#....", "#....", ".###.", "....#", "....#", "####.", ".....",
        ],
        'T' => &[
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..", ".....",
        ],
        'U' => &[
            "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.", ".....",
        ],
        'V' => &[
            "#...#", "#...#", "#...#", "#...#", ".#.#.", ".#.#.", "..#..", ".....",
        ],
        'W' => &[
            "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#", ".....",
        ],
        'X' => &[
            "#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#", ".....",
        ],
        'Y' => &[
            "#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..", ".....",
        ],
        'Z' => &[
            "#####", "....#", "...#.", "..#..", ".#...", "#....", "#####", ".....",
        ],
        '0' => &[
            ".###.", "#..##", "#.#.#", "#.#.#", "##..#", "#...#", ".###.", ".....",
        ],
        '1' => &[
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.", ".....",
        ],
        '2' => &[
            ".###.", "#...#", "....#", "..##.", ".#...", "#....", "#####", ".....",
        ],
        '3' => &[
            ".###.", "#...#", "....#", "..##.", "....#", "#...#", ".###.", ".....",
        ],
        '4' => &[
            "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.", ".....",
        ],
        '5' => &[
            "#####", "#....", "####.", "....#", "....#", "#...#", ".###.", ".....",
        ],
        '6' => &[
            ".###.", "#....", "####.", "#...#", "#...#", "#...#", ".###.", ".....",
        ],
        '7' => &[
            "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...", ".....",
        ],
        '8' => &[
            ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.", ".....",
        ],
        '9' => &[
            ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##..", ".....",
        ],
        '-' | '–' => &[
            ".....", ".....", ".....", "#####", ".....", ".....", ".....", ".....",
        ],
        '.' => &["..", "..", "..", "..", "..", "##", "##", ".."],
        '/' => &[
            "....#", "...#.", "...#.", "..#..", ".#...", ".#...", "#....", ".....",
        ],
        ':' => &["..", "..", "##", "..", "..", "##", "..", ".."],
        '%' => &[
            "##..#", "##.#.", "...#.", "..#..", ".#...", ".#.##", "#..##", ".....",
        ],
        '°' => &[
            ".##.", "#..#", ".##.", "....", "....", "....", "....", "....",
        ],
        '·' => &["..", "..", "..", "##", "..", "..", "..", ".."],
        '↑' => &[
            "..#..", ".###.", "#.#.#", "..#..", "..#..", "..#..", "..#..", ".....",
        ],
        '↓' => &[
            "..#..", "..#..", "..#..", "..#..", "#.#.#", ".###.", "..#..", ".....",
        ],
        _ => &["...", "...", "...", "...", "...", "...", "...", "..."],
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_px_hero(
    b: &mut Canvas,
    text: &str,
    x: i32,
    y: i32,
    scale: i32,
    col: Ink,
    shadow: Option<Ink>,
    hi_top: Option<Ink>,
    align: i32,
    spacing: i32,
) -> i32 {
    let chars: Vec<char> = text.chars().collect();
    let mut tw = 0i32;
    for (i, &ch) in chars.iter().enumerate() {
        tw += hero_glyph(ch)[0].len() as i32 * scale;
        if i + 1 < chars.len() {
            tw += spacing * scale;
        }
    }
    let mut cx = match align {
        0 => x - tw / 2,
        1 => x - tw,
        _ => x,
    };
    let sh_off = scale / 2 + 1;
    for ch in chars {
        let g = hero_glyph(ch);
        let gw = g[0].len() as i32;
        for (ry, row) in g.iter().enumerate() {
            for (rx, byte) in row.bytes().enumerate() {
                if byte != b'#' {
                    continue;
                }
                let rx = rx as i32;
                let ry = ry as i32;
                if let Some(sc) = shadow {
                    px_rect(
                        b,
                        cx + rx * scale + sh_off,
                        y + ry * scale + sh_off,
                        cx + (rx + 1) * scale + sh_off - 1,
                        y + (ry + 1) * scale + sh_off - 1,
                        sc,
                    );
                }
                px_rect(
                    b,
                    cx + rx * scale,
                    y + ry * scale,
                    cx + (rx + 1) * scale - 1,
                    y + (ry + 1) * scale - 1,
                    col,
                );
                if let Some(hc) = hi_top
                    && (ry == 0 || g[(ry - 1) as usize].as_bytes()[rx as usize] != b'#')
                {
                    px_rect(
                        b,
                        cx + rx * scale,
                        y + ry * scale,
                        cx + (rx + 1) * scale - 1,
                        y + ry * scale,
                        hc,
                    );
                }
            }
        }
        cx += (gw + spacing) * scale;
    }
    tw
}

#[allow(clippy::too_many_arguments)]
fn draw_px_body(
    b: &mut Canvas,
    text: &str,
    x: i32,
    y: i32,
    col: Ink,
    scale: i32,
    align: i32,
) -> i32 {
    let chars: Vec<char> = text.chars().collect();
    let mut tw = 0i32;
    for (i, &ch) in chars.iter().enumerate() {
        tw += body_glyph(ch)[0].len() as i32 * scale;
        if i + 1 < chars.len() {
            tw += scale;
        }
    }
    let mut cx = match align {
        0 => x - tw / 2,
        1 => x - tw,
        _ => x,
    };
    for ch in chars {
        let g = body_glyph(ch);
        let gw = g[0].len() as i32;
        for (ry, row) in g.iter().enumerate() {
            for (rx, byte) in row.bytes().enumerate() {
                if byte == b'#' {
                    let rx = rx as i32;
                    let ry = ry as i32;
                    px_rect(
                        b,
                        cx + rx * scale,
                        y + ry * scale,
                        cx + (rx + 1) * scale - 1,
                        y + (ry + 1) * scale - 1,
                        col,
                    );
                }
            }
        }
        cx += (gw + 1) * scale;
    }
    tw
}

#[allow(clippy::too_many_arguments)]
fn draw_px_bar(
    b: &mut Canvas,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    blocks: usize,
    pct: f32,
    fill_col: Ink,
    hi_col: Ink,
    dk_col: Ink,
    empty_col: Ink,
    empty_sh: Ink,
    border_col: Ink,
) {
    px_rect(b, x0 + 1, y0, x0 + w - 1, y0 + h, border_col);
    px_rect(b, x0, y0 + 1, x0 + w, y0 + h - 1, border_col);
    px_rect(b, x0 + 1, y0 + 1, x0 + w - 1, y0 + h - 1, empty_col);
    px_rect(b, x0 + 2, y0 + 1, x0 + w - 2, y0 + 1, empty_sh);
    let inner_w = (w - 4) as f32;
    let gap = 2.0f32;
    let bw = (inner_w - (blocks as f32 - 1.0) * gap) / blocks as f32;
    let lit = if pct > 0.0 {
        (((pct.clamp(0., 100.) / 100.0) * blocks as f32).round() as usize).max(1)
    } else {
        0
    };
    for i in 0..lit.min(blocks) {
        let bx0 = (x0 as f32 + 2.0 + i as f32 * (bw + gap)).round() as i32;
        let bx1 = (bx0 as f32 + bw - 1.0).round() as i32;
        px_rect(b, bx0, y0 + 2, bx1, y0 + h - 2, fill_col);
        px_rect(b, bx0, y0 + 2, bx1, y0 + 2, hi_col);
        px_rect(b, bx0, y0 + h - 2, bx1, y0 + h - 2, dk_col);
    }
}

fn fmt_px_int(v: Value) -> String {
    v.map_or_else(|| "--".into(), |n| n.to_string())
}

fn draw_morandi_oatmeal(b: &mut Canvas, s: Stats, t: Time, m: Motion, history: &History) {
    const CARD_HI: Ink = 0xfdfbf6;
    const BORDER: Ink = 0x544b44;
    const INK: Ink = 0x3b342e;
    const INK_HI: Ink = 0x5a5149;
    const INK_SH: Ink = 0xe4dacb;
    const INK_M: Ink = 0x70665c;
    const INK_L: Ink = 0x988d81;
    const SAGE: Ink = 0x889c89;
    const SAGE_HI: Ink = 0xa6b9a7;
    const SAGE_DK: Ink = 0x5b6f5c;
    const HAZE: Ink = 0x7b90a3;
    const HAZE_HI: Ink = 0x9bb0c4;
    const HAZE_DK: Ink = 0x51687d;
    const CLAY: Ink = 0xc67b66;
    const CLAY_HI: Ink = 0xdc9783;
    const CLAY_DK: Ink = 0xa35d4a;
    const SAND: Ink = 0xd3b37c;
    const SAND_HI: Ink = 0xe8cd9e;
    const SAND_DK: Ink = 0xac8c56;
    const TRACK: Ink = 0xe8dfd2;
    const TRACK_SH: Ink = 0xddd3c3;

    // ---- 卡 1：CPU 莫兰迪豆绿高精像素卡 ----
    draw_px_body(b, "CPU", 68, 28, CARD_HI, 2, -1);
    draw_px_body(b, cpu_model(), 304, 28, 0xedf2ec, 2, 1);

    let c_txt = fmt_px_int(s.cpu);
    let c_sc = if c_txt.len() >= 3 { 3 } else { 4 };
    let cw = draw_px_hero(
        b,
        &c_txt,
        44,
        if c_sc == 3 { 74 } else { 66 },
        c_sc,
        INK,
        Some(INK_SH),
        Some(INK_HI),
        -1,
        2,
    );
    draw_px_hero(b, "%", 44 + cw + 6, 94, 2, SAGE_DK, None, None, -1, 1);

    let ct_txt = format!("{}°C", fmt_px_int(s.cpu_temp));
    if ct_txt.chars().count() >= 5 {
        draw_px_body(b, &ct_txt, 245, 74, CARD_HI, 2, 0);
    } else {
        draw_px_hero(b, &ct_txt, 245, 70, 2, CARD_HI, Some(CLAY_DK), None, 0, 1);
    }
    draw_px_body(
        b,
        &format!("{} · {}", fmt_val(s.cpu_mhz, "M"), fmt_val(s.cpu_w, "W")),
        304,
        108,
        INK_M,
        2,
        1,
    );

    draw_px_bar(
        b,
        44,
        130,
        260,
        14,
        24,
        m.blend(m.from.cpu, m.to.cpu),
        SAGE,
        SAGE_HI,
        SAGE_DK,
        TRACK,
        TRACK_SH,
        BORDER,
    );
    draw_px_body(
        b,
        &format!("P-CORE {}", fmt_val(s.p_load, "%")),
        44,
        155,
        INK,
        2,
        -1,
    );
    draw_px_body(
        b,
        &fmt_val(s.p_mhz.or(s.cpu_mhz), "M"),
        304,
        155,
        INK_M,
        2,
        1,
    );
    draw_px_body(
        b,
        &format!("E-CORE {}", fmt_val(s.e_load, "%")),
        44,
        177,
        INK,
        2,
        -1,
    );
    draw_px_body(b, &fmt_val(s.e_mhz, "M"), 304, 177, INK_M, 2, 1);
    draw_px_body(b, "FAN", 44, 198, INK_L, 2, -1);
    draw_px_body(b, &cpu_fan_text(s), 304, 198, INK_M, 2, 1);

    // ---- 卡 2：GPU 莫兰迪雾霾蓝高精像素卡 ----
    draw_px_body(b, "GPU", 370, 28, CARD_HI, 2, -1);
    draw_px_body(b, gpu_model(), 606, 28, 0xecf1f6, 2, 1);

    let g_txt = fmt_px_int(s.gpu);
    let g_sc = if g_txt.len() >= 3 { 3 } else { 4 };
    let gw = draw_px_hero(
        b,
        &g_txt,
        346,
        if g_sc == 3 { 74 } else { 66 },
        g_sc,
        INK,
        Some(INK_SH),
        Some(INK_HI),
        -1,
        2,
    );
    draw_px_hero(b, "%", 346 + gw + 6, 94, 2, HAZE_DK, None, None, -1, 1);

    let gt_txt = format!("{}°C", fmt_px_int(s.temp));
    if gt_txt.chars().count() >= 5 {
        draw_px_body(b, &gt_txt, 547, 74, CARD_HI, 2, 0);
    } else {
        draw_px_hero(b, &gt_txt, 547, 70, 2, CARD_HI, Some(CLAY_DK), None, 0, 1);
    }
    draw_px_body(
        b,
        &format!("{} · {}", fmt_val(s.core, "M"), fmt_val(s.power, "W")),
        606,
        108,
        INK_M,
        2,
        1,
    );

    draw_px_bar(
        b,
        346,
        130,
        260,
        14,
        24,
        m.blend(m.from.gpu, m.to.gpu),
        HAZE,
        HAZE_HI,
        HAZE_DK,
        TRACK,
        TRACK_SH,
        BORDER,
    );
    draw_px_body(
        b,
        &format!("VRAM {}", fmt_val(s.vram, "%")),
        346,
        155,
        INK,
        2,
        -1,
    );
    let vr_s = match (s.vram_used, s.vram_total) {
        (Some(u), Some(tot)) => format!("{:.1}/{:.1}G", u as f64 / 1024., tot as f64 / 1024.),
        _ => "-/-G".into(),
    };
    draw_px_body(b, &vr_s, 606, 155, INK_M, 2, 1);
    draw_px_body(
        b,
        &format!("MEM {}", fmt_val(s.mem_busy, "%")),
        346,
        177,
        INK,
        2,
        -1,
    );
    draw_px_body(b, &fmt_val(s.mem_clock, "M"), 606, 177, INK_M, 2, 1);
    draw_px_body(b, "FAN", 346, 198, INK_L, 2, -1);
    draw_px_body(b, &gpu_fan_text(s), 606, 198, INK_M, 2, 1);

    // ---- 卡 3：左下通栏 32 柱莫兰迪 Bayer 抖动阶梯实时负载波 ----
    draw_px_body(b, "LOAD WAVEFORM", 44, 240, INK_M, 2, -1);
    draw_px_body(
        b,
        &format!("CPU {}", fmt_val(s.cpu, "%")),
        416,
        240,
        SAGE_DK,
        2,
        -1,
    );
    draw_px_body(
        b,
        &format!("GPU {}", fmt_val(s.gpu, "%")),
        530,
        240,
        HAZE_DK,
        2,
        -1,
    );

    let (gx0, gy0, gx1, gy1) = (44, 260, 604, 326);
    let slot = 17;
    let tot_w = 32 * slot - 3;
    let sx_start = gx0 + (gx1 - gx0 - tot_w) / 2;
    let gh = (gy1 - gy0 - 3) as f32;
    let cpu_ser = history.series(0);
    let gpu_ser = history.series(1);
    let cw_i = b.0.width() as i32;
    let haze_rgb = rgb(HAZE);
    let haze_lt_rgb = rgb(0xc2cfd9);
    let haze_dk_rgb = rgb(HAZE_DK);
    for i in 0..32 {
        let bx0 = sx_start + i as i32 * slot;
        let bx1 = bx0 + slot - 4;
        if let Some(gv) = gpu_ser[i] {
            let gy_top = gy1 - ((gh * (gv as f32 / 100.0).clamp(0.04, 1.0)).round() as i32).max(4);
            let data = b.0.data_mut();
            for yy in gy_top..gy1 {
                let row = (yy * cw_i) as usize * 4;
                for xx in bx0..=bx1 {
                    let col = if yy <= gy_top + 1 {
                        &haze_dk_rgb
                    } else if ((xx / 2 + yy / 2) & 1) == 0 {
                        &haze_rgb
                    } else {
                        &haze_lt_rgb
                    };
                    let off = row + xx as usize * 4;
                    data[off..off + 3].copy_from_slice(col);
                }
            }
        }
        if let Some(cv) = cpu_ser[i] {
            let cy_top = gy1 - ((gh * (cv as f32 / 100.0).clamp(0.04, 1.0)).round() as i32).max(4);
            px_rect(b, bx0 + 2, cy_top, bx1 - 2, gy1 - 1, SAGE);
            px_rect(b, bx0 + 2, cy_top, bx1 - 2, cy_top, SAGE_DK);
            px_rect(b, bx0 + 2, cy_top + 1, bx1 - 2, cy_top + 1, SAGE_HI);
        }
    }

    // ---- 卡 4：右窗日期随窗景绘制，时钟始终采用真实本机时间。 ----
    let clk = format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    draw_px_hero(b, &clk, 782, 160, 3, INK, Some(INK_SH), Some(INK_HI), 0, 1);

    draw_px_bar(
        b,
        648,
        208,
        268,
        10,
        30,
        (t.second as f32 / 59.0) * 100.0,
        CLAY,
        CLAY_HI,
        CLAY_DK,
        TRACK,
        TRACK_SH,
        BORDER,
    );

    draw_px_body(
        b,
        &format!("DRAM {}", fmt_val(s.ram, "%")),
        678,
        232,
        INK,
        2,
        -1,
    );
    let ram_s = match (s.ram_used, s.ram_total) {
        (Some(u), Some(tot)) => format!("{:.1}/{:.0}G", u as f64 / 1024., tot as f64 / 1024.),
        _ => "-/-G".into(),
    };
    draw_px_body(b, &ram_s, 916, 232, INK_M, 2, 1);
    draw_px_bar(
        b,
        648,
        252,
        268,
        12,
        24,
        m.blend(m.from.ram, m.to.ram),
        SAND,
        SAND_HI,
        SAND_DK,
        TRACK,
        TRACK_SH,
        BORDER,
    );

    draw_px_body(b, "I/O", 648, 286, INK_L, 2, -1);
    draw_px_body(
        b,
        &format!("R {}", fmt_rate_short(s.disk_read)),
        812,
        286,
        INK,
        2,
        1,
    );
    draw_px_body(
        b,
        &format!("W {}", fmt_rate_short(s.disk_write)),
        916,
        286,
        INK_M,
        2,
        1,
    );

    draw_px_body(b, "NET", 648, 310, INK_L, 2, -1);
    draw_px_body(
        b,
        &format!("↑ {}", fmt_rate_short(s.tx)),
        812,
        310,
        CLAY_DK,
        2,
        1,
    );
    draw_px_body(
        b,
        &format!("↓ {}", fmt_rate_short(s.rx)),
        916,
        310,
        SAGE_DK,
        2,
        1,
    );
}

fn draw_morandi_dusk(b: &mut Canvas, s: Stats, t: Time, m: Motion) {
    const BORDER: Ink = 0x16181c;
    const CREAM: Ink = 0xede5d8;
    const CREAM_HI: Ink = 0xfaf5ec;
    const SH: Ink = 0x1d1f24;
    const MIST: Ink = 0xb8b4ac;
    const DIM: Ink = 0x868580;
    const SAGE: Ink = 0x95ad96;
    const SAGE_HI: Ink = 0xb5cbb6;
    const SAGE_DK: Ink = 0x6d866e;
    const HAZE: Ink = 0x8aa0b5;
    const HAZE_HI: Ink = 0xabc1d6;
    const HAZE_DK: Ink = 0x647b91;
    const CLAY_HI: Ink = 0xe8ac9a;
    const OCHRE: Ink = 0xd9bc84;
    const OCHRE_HI: Ink = 0xefe0bc;
    const OCHRE_DK: Ink = 0xaa8e5a;
    const TRACK: Ink = 0x25282e;
    const TRACK_SH: Ink = 0x1d2025;

    // 1) 顶部像素 OS 状态条
    draw_px_body(b, "MORANDI PIXEL · VK03", 68, 27, CREAM, 2, -1);
    draw_px_body(
        b,
        &format!("{} / {}", cpu_model(), gpu_model()),
        548,
        27,
        DIM,
        2,
        0,
    );
    let date_cn = format!(
        "{:02}月{:02}日 星期{}",
        t.month,
        t.day,
        weekday_cn(t.weekday)
    );
    b.text_pixel(&date_cn, 916, 33, 16, SIMSUN, CREAM, 1);

    // 2) 左侧暮夜弯月小屋窗景 + 时钟 + DRAM / I/O / NET
    let clk = format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    draw_px_hero(b, &clk, 180, 200, 3, CREAM, Some(SH), Some(CREAM_HI), 0, 1);

    draw_px_body(
        b,
        &format!("DRAM {}", fmt_val(s.ram, "%")),
        44,
        250,
        CREAM,
        2,
        -1,
    );
    let ram_s = match (s.ram_used, s.ram_total) {
        (Some(u), Some(tot)) => format!("{:.1}/{:.0}G", u as f64 / 1024., tot as f64 / 1024.),
        _ => "-/-G".into(),
    };
    draw_px_body(b, &ram_s, 316, 250, MIST, 2, 1);
    draw_px_bar(
        b,
        44,
        268,
        272,
        12,
        24,
        m.blend(m.from.ram, m.to.ram),
        OCHRE,
        OCHRE_HI,
        OCHRE_DK,
        TRACK,
        TRACK_SH,
        BORDER,
    );

    draw_px_body(b, "I/O", 44, 296, DIM, 2, -1);
    draw_px_body(
        b,
        &format!(
            "R {}  W {}",
            fmt_rate_short(s.disk_read),
            fmt_rate_short(s.disk_write)
        ),
        316,
        296,
        MIST,
        2,
        1,
    );
    draw_px_body(b, "NET", 44, 316, DIM, 2, -1);
    draw_px_body(
        b,
        &format!("↑{}  ↓{}", fmt_rate_short(s.tx), fmt_rate_short(s.rx)),
        316,
        316,
        CLAY_HI,
        2,
        1,
    );

    // 3) 右上横向宽幅 CPU 像素仪
    draw_px_body(b, "01 / CPU", 386, 67, SAGE_HI, 2, -1);
    draw_px_body(
        b,
        &format!(
            "{} · {} · {}",
            cpu_model(),
            fmt_val(s.cpu_mhz, " MHZ"),
            fmt_val(s.cpu_w, "W")
        ),
        916,
        67,
        0xc8d6c9,
        2,
        1,
    );

    let c_txt = fmt_px_int(s.cpu);
    let c_sc = if c_txt.len() >= 3 { 3 } else { 4 };
    let cw = draw_px_hero(
        b,
        &c_txt,
        368,
        if c_sc == 3 { 116 } else { 108 },
        c_sc,
        CREAM,
        Some(SH),
        Some(CREAM_HI),
        -1,
        2,
    );
    draw_px_hero(b, "%", 368 + cw + 6, 136, 2, SAGE, None, None, -1, 1);

    let ct_txt = format!("{}°C", fmt_px_int(s.cpu_temp));
    if ct_txt.chars().count() >= 5 {
        draw_px_body(b, &ct_txt, 600, 112, 0x261b18, 2, 0);
    } else {
        draw_px_hero(
            b,
            &ct_txt,
            600,
            108,
            2,
            0x261b18,
            None,
            Some(0x3e2c27),
            0,
            1,
        );
    }

    draw_px_body(
        b,
        &format!("P-CORE {}", fmt_val(s.p_load, "%")),
        678,
        103,
        CREAM,
        2,
        -1,
    );
    draw_px_body(
        b,
        &fmt_val(s.p_mhz.or(s.cpu_mhz), "M"),
        916,
        103,
        MIST,
        2,
        1,
    );
    draw_px_body(
        b,
        &format!("E-CORE {}", fmt_val(s.e_load, "%")),
        678,
        122,
        MIST,
        2,
        -1,
    );
    draw_px_body(b, &fmt_val(s.e_mhz, "M"), 916, 122, DIM, 2, 1);

    draw_px_bar(
        b,
        540,
        146,
        376,
        14,
        32,
        m.blend(m.from.cpu, m.to.cpu),
        SAGE,
        SAGE_HI,
        SAGE_DK,
        TRACK,
        TRACK_SH,
        BORDER,
    );
    draw_px_body(
        b,
        &format!("FAN {}", cpu_fan_text(s)),
        570,
        168,
        MIST,
        2,
        -1,
    );
    let c_state = match s.cpu {
        None => "LOAD N/A",
        Some(0..=55) => "LOAD NOMINAL",
        Some(56..=85) => "LOAD ACTIVE",
        Some(_) => "LOAD HIGH",
    };
    draw_px_body(b, c_state, 916, 168, SAGE, 2, 1);

    // 4) 右下横向宽幅 GPU 像素仪
    draw_px_body(b, "02 / GPU", 386, 213, HAZE_HI, 2, -1);
    draw_px_body(
        b,
        &format!(
            "{} · {} · {}",
            gpu_model(),
            fmt_val(s.core, " MHZ"),
            fmt_val(s.power, "W")
        ),
        916,
        213,
        0xc8d4e0,
        2,
        1,
    );

    let g_txt = fmt_px_int(s.gpu);
    let g_sc = if g_txt.len() >= 3 { 3 } else { 4 };
    let gw = draw_px_hero(
        b,
        &g_txt,
        368,
        if g_sc == 3 { 262 } else { 254 },
        g_sc,
        CREAM,
        Some(SH),
        Some(CREAM_HI),
        -1,
        2,
    );
    draw_px_hero(b, "%", 368 + gw + 6, 282, 2, HAZE, None, None, -1, 1);

    let gt_txt = format!("{}°C", fmt_px_int(s.temp));
    if gt_txt.chars().count() >= 5 {
        draw_px_body(b, &gt_txt, 600, 258, 0x261b18, 2, 0);
    } else {
        draw_px_hero(
            b,
            &gt_txt,
            600,
            254,
            2,
            0x261b18,
            None,
            Some(0x3e2c27),
            0,
            1,
        );
    }

    draw_px_body(
        b,
        &format!("VRAM {}", fmt_val(s.vram, "%")),
        678,
        249,
        CREAM,
        2,
        -1,
    );
    let vr_s = match (s.vram_used, s.vram_total) {
        (Some(u), Some(tot)) => format!("{:.1}/{:.1}G", u as f64 / 1024., tot as f64 / 1024.),
        _ => "-/-G".into(),
    };
    draw_px_body(b, &vr_s, 916, 249, MIST, 2, 1);
    draw_px_body(
        b,
        &format!("MEM {}", fmt_val(s.mem_busy, "%")),
        678,
        268,
        MIST,
        2,
        -1,
    );
    draw_px_body(b, &fmt_val(s.mem_clock, "M"), 916, 268, DIM, 2, 1);

    draw_px_bar(
        b,
        540,
        292,
        376,
        14,
        32,
        m.blend(m.from.gpu, m.to.gpu),
        HAZE,
        HAZE_HI,
        HAZE_DK,
        TRACK,
        TRACK_SH,
        BORDER,
    );
    draw_px_body(
        b,
        &format!("FAN {}", gpu_fan_text(s)),
        570,
        314,
        MIST,
        2,
        -1,
    );
    let g_state = match s.temp {
        None => "TEMP N/A",
        Some(0..=68) => "TEMP OPTIMAL",
        Some(69..=82) => "TEMP WARM",
        Some(_) => "TEMP HIGH",
    };
    draw_px_body(b, g_state, 916, 314, HAZE, 2, 1);
}
