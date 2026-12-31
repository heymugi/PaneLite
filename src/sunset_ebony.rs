//! Retro sunset drive × hand-rubbed black ebony instrument themes:
//! - 22: 落日 · 台沿（全幅落日公路 + 克制低矮曲线黑檀台沿与双微缩机械表）
//! - 23: 落日 · 声浪（80s 旗舰黑檀侧耳 Hi-Fi 主机 + 复古滤镜宽屏 + 双暖钨丝实体 VU 摆针）
//! - 24: 落日 · 座舱（油润黑檀大视窗双弧座舱 + 双放射拉丝瑞士剑针机械表）
use crate::{
    canvas::{Canvas, DIN, DIN_SEMI, Ink, rgb},
    gfx,
    motion::Motion,
    rain_glass,
    stats::{Stats, Time, Value, cpu_model, gpu_model},
};
use std::sync::{Arc, Mutex};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Stroke, Transform};

pub const LIP: usize = 22;
pub const HIFI: usize = 23;
pub const COCKPIT: usize = 24;

const FRAME_W: usize = 960;
const FRAME_H: usize = 360;
const CLIP_FILE: &str = "sunset_drive.pclip";

const LIP_BYTES: &[u8] = include_bytes!("../assets/sunset_ebony_lip.png");
const HIFI_BYTES: &[u8] = include_bytes!("../assets/sunset_ebony_hifi.png");
const COCKPIT_BYTES: &[u8] = include_bytes!("../assets/sunset_ebony_cockpit.png");

const HIFI_VP: (usize, usize, usize, usize) = (96, 76, 586, 317);
const COCKPIT_TOP: usize = 33;
const COCKPIT_BOTTOM: usize = 260;
const COCKPIT_VP: (usize, usize, usize, usize) = (254, 20, 706, 276);

pub fn is_sunset(id: usize) -> bool {
    matches!(id, LIP | HIFI | COCKPIT)
}

static POSTER_CACHE: Mutex<Option<Arc<Canvas>>> = Mutex::new(None);
static OVERLAY_CACHE: Mutex<[Option<Arc<Canvas>>; 3]> = Mutex::new([None, None, None]);

/// Release cached poster and decoded studio overlay buffers when hiding to the tray.
pub fn clear_cache() {
    *POSTER_CACHE.lock().unwrap() = None;
    *OVERLAY_CACHE.lock().unwrap() = [None, None, None];
}

pub fn open_player() -> Option<rain_glass::Player> {
    rain_glass::Player::open_file(CLIP_FILE)
}

/// Procedural warm synthwave sunset fallback when optional `sunset_drive.pclip` is absent.
pub fn fallback_bg() -> Canvas {
    let mut b = Canvas::frame(0);
    for (i, px) in b.0.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % FRAME_W) as f32 / FRAME_W as f32;
        let y = (i / FRAME_W) as f32 / FRAME_H as f32;
        let (r, g, bl) = if y < 0.39 {
            let t = y / 0.39;
            let dx = (x - 0.5) * 2.667;
            let dy = y - 0.35;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 0.34 {
                let st = ((y - 0.04) / 0.34).clamp(0., 1.);
                (252., 184. - 96. * st, 118. + 24. * st)
            } else {
                (76. + 128. * t, 26. + 32. * t, 128. + 26. * t)
            }
        } else {
            let t = (y - 0.39) / 0.61;
            let road_glow = (-((x - 0.5) / (0.14 + 0.25 * t)).powi(2)).exp();
            (
                24. + 146. * road_glow * (1. - 0.45 * t),
                16. + 52. * road_glow * (1. - 0.55 * t),
                48. + 38. * road_glow * (1. - 0.4 * t),
            )
        };
        px[0] = r.clamp(0., 255.) as u8;
        px[1] = g.clamp(0., 255.) as u8;
        px[2] = bl.clamp(0., 255.) as u8;
        px[3] = 255;
    }
    b
}

pub fn poster() -> Arc<Canvas> {
    if let Some(cached) = POSTER_CACHE.lock().unwrap().as_ref() {
        return cached.clone();
    }
    let decoded = rain_glass::poster_for_file(CLIP_FILE).unwrap_or_else(fallback_bg);
    let arc = Arc::new(decoded);
    *POSTER_CACHE.lock().unwrap() = Some(arc.clone());
    arc
}

/// Decode and premultiply the studio RGBA bezel overlay once per theme, cached until tray hide.
pub fn overlay(id: usize) -> Arc<Canvas> {
    let slot = match id {
        LIP => 0,
        HIFI => 1,
        _ => 2,
    };
    if let Some(cached) = OVERLAY_CACHE.lock().unwrap()[slot].as_ref() {
        return cached.clone();
    }
    let bytes = match id {
        LIP => LIP_BYTES,
        HIFI => HIFI_BYTES,
        _ => COCKPIT_BYTES,
    };
    let mut c = Canvas::new(FRAME_W as u32, FRAME_H as u32, 0);
    if let Ok(img) = image::load_from_memory(bytes) {
        let rgba = img.to_rgba8();
        if rgba.width() as usize == FRAME_W && rgba.height() as usize == FRAME_H {
            for (dst, src) in
                c.0.data_mut()
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(rgba.as_raw().as_chunks::<4>().0)
            {
                let a = u16::from(src[3]);
                dst[0] = ((u16::from(src[0]) * a + 127) / 255) as u8;
                dst[1] = ((u16::from(src[1]) * a + 127) / 255) as u8;
                dst[2] = ((u16::from(src[2]) * a + 127) / 255) as u8;
                dst[3] = src[3];
            }
        }
    }
    match id {
        LIP => raised_lip(&mut c),
        HIFI => glass_display(&mut c, 784., 9., 122., 30., 4.),
        COCKPIT => {
            matte_cockpit(&mut c);
            taller_windscreen(&mut c);
            for cx in DIAL_CENTRES {
                cockpit_scale(&mut c, cx);
                inset_display(&mut c, cx - 95., 297., 190., 46., 5.);
            }
        }
        _ => {}
    }
    let arc = Arc::new(c);
    OVERLAY_CACHE.lock().unwrap()[slot] = Some(arc.clone());
    arc
}

/// Composite 960×360 source video frame into the theme's viewport + premultiplied studio bezel overlay.
pub fn composite(id: usize, dst: &mut Canvas, video: &Canvas, ov: &Canvas) {
    match id {
        LIP => composite_full(dst, video, ov),
        _ => composite_viewport(dst, video, ov, id),
    }
}

fn composite_full(dst: &mut Canvas, video: &Canvas, ov: &Canvas) {
    for ((out, bg), top) in dst
        .0
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(video.bytes().as_chunks::<4>().0)
        .zip(ov.bytes().as_chunks::<4>().0)
    {
        let a = top[3];
        if a == 255 {
            out.copy_from_slice(top);
        } else if a == 0 {
            out.copy_from_slice(bg);
        } else {
            let inv = 256 - u16::from(a);
            for k in 0..3 {
                out[k] = top[k].saturating_add(((u16::from(bg[k]) * inv) >> 8) as u8);
            }
            out[3] = 255;
        }
    }
}

/// Center-crop and scale the 960×360 sunset highway cleanly into a sub-viewport,
/// optionally applying a cohesive 1980s warm analog film/CRT grade (for Hi-Fi VU theme).
fn composite_viewport(dst: &mut Canvas, video: &Canvas, ov: &Canvas, id: usize) {
    let (vx0, vy0, vx1, vy1) = if id == HIFI { HIFI_VP } else { COCKPIT_VP };
    let vintage_filter = id == HIFI;
    // Fit the full height of the road, including the 3 px feather on each edge.
    let h = (vy1 - vy0 + 6) as u32;
    // The taller cockpit keeps the original horizontal field of view.
    let width_basis = if id == COCKPIT {
        (COCKPIT_BOTTOM - COCKPIT_TOP + 6) as u32
    } else {
        h
    };
    let w = (width_basis * FRAME_W as u32 + FRAME_H as u32 / 2) / FRAME_H as u32;
    // Bilinear SourceOver can retain one channel level from the preceding
    // frame even with an opaque source. Reset just the visible sampling area.
    let rows = dst.0.data_mut().as_chunks_mut::<{ FRAME_W * 4 }>().0;
    for row in &mut rows[vy0 - 3..vy1 + 3] {
        row[(vx0 - 3) * 4..(vx1 + 3) * 4].fill(0);
    }
    dst.blit(
        (vx0 as i32 + vx1 as i32 - w as i32) / 2,
        vy0 as i32 - 3,
        w,
        h,
        video,
    );
    let out = dst.0.data_mut();
    let ov_bytes = ov.bytes();
    for y in 0..FRAME_H {
        let start = y * FRAME_W * 4;
        let end = start + FRAME_W * 4;
        if y < vy0 - 3 || y >= vy1 + 3 {
            out[start..end].copy_from_slice(&ov_bytes[start..end]);
            continue;
        }
        let first = start + (vx0 - 3) * 4;
        let last = start + (vx1 + 3) * 4;
        out[start..first].copy_from_slice(&ov_bytes[start..first]);
        out[last..end].copy_from_slice(&ov_bytes[last..end]);
        let scan = if vintage_filter && (y & 1) == 1 {
            246
        } else {
            256
        };
        for (px, top) in out[first..last]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(ov_bytes[first..last].as_chunks::<4>().0)
        {
            if top[3] == 255 {
                *px = *top;
                continue;
            }
            if vintage_filter {
                for ((c, gain), bias) in px[..3].iter_mut().zip([260u32, 246, 228]).zip([0, 4, 6]) {
                    let graded = (((u32::from(*c) * gain) >> 8) + bias).min(255);
                    *c = ((graded * scan) >> 8) as u8;
                }
            }
            let inv = 256 - u16::from(top[3]);
            for k in 0..3 {
                px[k] = top[k].saturating_add(((u16::from(px[k]) * inv) >> 8) as u8);
            }
            px[3] = 255;
        }
    }
}

pub fn static_base(id: usize) -> Canvas {
    let mut b = Canvas::frame(0);
    let bg = poster();
    let ov = overlay(id);
    composite(id, &mut b, &bg, &ov);
    b
}

pub fn draw(b: &mut Canvas, id: usize, s: Stats, t: Time, m: Motion) {
    match id {
        LIP => draw_lip(b, s, t, m),
        HIFI => draw_hifi(b, s, t, m),
        _ => draw_cockpit(b, s, t, m),
    }
}

// ============================================================================
// Shared precision formatting & vector needle helpers
// ============================================================================

const IVORY: Ink = 0xfff2df;
const AMBER: Ink = 0xffc281;
const SILK: Ink = 0xd6c8b8;
const RED: Ink = 0xff7251;
pub const LIP_CENTRES: [f32; 2] = [54.5, 209.5];
pub const LIP_Y: f32 = 286.5;
const DIAL_CENTRES: [f32; 2] = [116.5, 838.5];
const DIAL_Y: f32 = 145.5;

fn percent(n: Value) -> String {
    n.map_or_else(|| "–".into(), |p| format!("{}%", p.min(100)))
}

fn vram_load(s: Stats) -> Value {
    s.vram.or_else(|| {
        let (used, total) = (s.vram_used?, s.vram_total?);
        (total > 0).then(|| (100. * used as f64 / total as f64).round().min(100.) as u32)
    })
}

fn network(s: Stats) -> String {
    format!("↓ {}    ↑ {}", fmt_rate_short(s.rx), fmt_rate_short(s.tx))
}

// Hold the same start and end angles for screen-printed graduations and moving pointers.
fn angle(pct: f32, sweep: f32) -> f32 {
    (270. + sweep * (pct.clamp(0., 100.) / 100. - 0.5)).to_radians()
}

fn engraved(b: &mut Canvas, text: &str, x: i32, y: i32, size: i32, ink: Ink, align: i32) {
    b.text_alpha(text, x, y + 1, size, DIN, 400, 0x030203, align, 200);
    b.text(text, x, y, size, DIN, 400, ink, align);
}

// Cut a narrow metal lip into the static bezel.
fn inset_display(b: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32) {
    for (padding, top, bottom, alpha) in [
        (3., 0x050403, 0xad967d, 92),
        (2., 0x060506, 0x211e1c, 245),
        (1., 0x5e5652, 0x292426, 210),
        (0., 0x080708, 0x171314, 250),
    ] {
        if let Some(path) = gfx::rounded_path(
            x - padding,
            y - padding,
            w + 2. * padding,
            h + 2. * padding,
            r + padding,
        ) {
            gfx::fill_path_grad(b, &path, (x, y), (x, y + h), top, alpha, bottom, alpha);
        }
    }
}

fn glass_display(b: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32) {
    inset_display(b, x, y, w, h, r);
    if let Some(path) = gfx::rounded_path(x + 1., y + 1., w - 2., h - 2., r - 1.) {
        gfx::fill_path_grad(
            b,
            &path,
            (x, y),
            (x + w * 0.17, y + h),
            0xfff4e8,
            30,
            0xfff4e8,
            0,
        );
    }
}

fn recessed_bar(b: &mut Canvas, x: f32, y: f32, w: f32, pct: f32, color: Ink) {
    gfx::fill_rounded_alpha(b, x - 1., y, w + 2., 6., 3., 0x726253, 158);
    gfx::fill_rounded_alpha(b, x - 1., y - 1., w + 2., 6., 3., 0x080709, 245);
    if pct > 0. {
        let width = (w * pct.clamp(0., 100.) / 100.).max(2.);
        if let Some(p) = gfx::rounded_path(x, y, width, 4., 2.) {
            gfx::fill_path_grad(b, &p, (x, y), (x, y + 4.), IVORY, 255, color, 245);
        }
    }
}

fn weekday_en(w: u16) -> &'static str {
    ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][(w as usize) % 7]
}

fn fmt_temp(v: Value) -> String {
    v.map_or_else(|| "–".into(), |n| format!("{n}°C"))
}

fn fmt_watt(v: Value) -> String {
    v.map_or_else(|| "–".into(), |n| format!("{n} W"))
}

fn fmt_ghz(v: Value) -> String {
    v.map_or_else(|| "–".into(), |n| format!("{:.2} GHz", n as f64 / 1000.))
}

fn fmt_mhz(v: Value) -> String {
    v.map_or_else(|| "–".into(), |n| format!("{n} MHz"))
}

fn fmt_rate_short(v: Value) -> String {
    match v {
        None => "–".into(),
        Some(n) if n < 1024 => format!("{n}K"),
        Some(n) if n < 102400 => format!("{:.1}M", n as f64 / 1024.),
        Some(n) if n < 1048576 => format!("{:.0}M", n as f64 / 1024.),
        Some(n) => format!("{:.1}G", n as f64 / 1048576.),
    }
}

fn fmt_gb_pair(used: Value, total: Value) -> String {
    match (used, total) {
        (Some(u), Some(tot)) => format!("{:.1}/{:.0}G", u as f64 / 1024., tot as f64 / 1024.),
        _ => "–".into(),
    }
}

fn fmt_gb_spaced(used: Value, total: Value) -> String {
    match (used, total) {
        (Some(u), Some(tot)) => format!("{:.1} / {:.0} GB", u as f64 / 1024., tot as f64 / 1024.),
        _ => "–".into(),
    }
}

fn short_model(model: &str) -> String {
    model.trim().chars().take(14).collect()
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded(b: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, lw: f32, c: Ink, a: u8) {
    if let Some(path) = gfx::rounded_path(x, y, w, h, r) {
        gfx::stroke_path_alpha(b, &path, lw, c, a);
    }
}

fn fill_poly(b: &mut Canvas, pts: &[(f32, f32)], c: Ink, alpha: u8) {
    let Some(&(x0, y0)) = pts.first() else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    for &(x, y) in &pts[1..] {
        pb.line_to(x, y);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let [r, g, bl] = rgb(c);
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(r, g, bl, alpha);
        b.0.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_line(b: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Ink, alpha: u8) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(path) = pb.finish() {
        let [r, g, bl] = rgb(c);
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(r, g, bl, alpha);
        let stroke = Stroke {
            width: w,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        b.0.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

/// Swiss haute-horlogerie dual-faceted Dauphine needle with offset shadow, crimson lacquer tip & pinion cap.
#[allow(clippy::too_many_arguments)]
fn draw_dauphine_needle(
    b: &mut Canvas,
    cx: f32,
    cy: f32,
    angle_rad: f32,
    tip_len: f32,
    tail_len: f32,
    half_w: f32,
    cap_r: f32,
) {
    let (ux, uy) = (angle_rad.cos(), angle_rad.sin());
    let (px, py) = (-uy, ux);
    let tip = (cx + ux * tip_len, cy + uy * tip_len);
    let tail_l = (
        cx - ux * tail_len + px * (half_w * 0.9),
        cy - uy * tail_len + py * (half_w * 0.9),
    );
    let tail_r = (
        cx - ux * tail_len - px * (half_w * 0.9),
        cy - uy * tail_len - py * (half_w * 0.9),
    );
    let base_l = (cx + px * half_w, cy + py * half_w);
    let base_r = (cx - px * half_w, cy - py * half_w);

    let (sx, sy) = (2.4, 3.6);
    fill_poly(
        b,
        &[
            (tip.0 + sx, tip.1 + sy),
            (base_l.0 + sx, base_l.1 + sy),
            (tail_l.0 + sx, tail_l.1 + sy),
            (tail_r.0 + sx, tail_r.1 + sy),
            (base_r.0 + sx, base_r.1 + sy),
        ],
        0x040306,
        125,
    );

    if tail_len > 0.5 {
        fill_poly(b, &[base_l, tail_l, tail_r, base_r], 0x2e2b30, 255);
    }

    let mid_split = (cx + ux * (tip_len * 0.66), cy + uy * (tip_len * 0.66));
    let mid_w = half_w * 0.36;
    let mid_l = (mid_split.0 + px * mid_w, mid_split.1 + py * mid_w);
    let mid_r = (mid_split.0 - px * mid_w, mid_split.1 - py * mid_w);

    fill_poly(b, &[(cx, cy), base_l, mid_l, mid_split], 0xf2ebe4, 255);
    fill_poly(b, &[(cx, cy), mid_split, mid_r, base_r], 0x8d8684, 255);

    fill_poly(b, &[mid_split, mid_l, tip], 0xf66b52, 255);
    fill_poly(b, &[mid_split, tip, mid_r], 0xb8382e, 255);

    let mut sh = PathBuilder::new();
    sh.push_circle(cx + 1.2, cy + 2.0, cap_r + 1.2);
    if let Some(p) = sh.finish() {
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(6, 5, 8, 150);
        b.0.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
    b.disk(cx, cy, cap_r, 0x9e9792);
    b.disk(cx, cy, cap_r * 0.78, 0x262328);
    b.disk(cx - cap_r * 0.12, cy - cap_r * 0.14, cap_r * 0.36, 0xebe4de);
}

// ============================================================================
// ID 22: 落日 · 台沿
// ============================================================================
// Shape the edge once when the bezel is decoded. The two plateaus hold the
// instruments, with a deeper notch across the entire width of the car.
fn lip_profile(x: usize) -> (f32, f32) {
    let edge = x.min(FRAME_W - 1 - x) as f32;
    let ease = |t: f32| {
        let u = t.clamp(0., 1.);
        u * u * (3. - 2. * u)
    };
    let original = 286.2 + 27.3 * ease((edge - 282.) / 104.);
    let target = 234.2 + 73.3 * ease((edge - 300.) / 98.);
    (original, target)
}

fn raised_lip(b: &mut Canvas) {
    let pixels = b.0.data_mut().as_chunks_mut::<4>().0;
    // Reuse unmarked wood under the old dials and clock before moving the edge.
    for y in 296..FRAME_H {
        let row = &mut pixels[y * FRAME_W..(y + 1) * FRAME_W];
        for (start, end, offset, top) in [(72, 288, 596, 296), (389, 572, 298, 318)] {
            if y < top {
                continue;
            }
            for x in start..end {
                let blend = (x - start).min(end - x).min(16) as u16;
                let source = row[x + offset];
                for (dst, src) in row[x][..3].iter_mut().zip(source) {
                    *dst =
                        ((u16::from(*dst) * (16 - blend) + u16::from(src) * blend + 8) / 16) as u8;
                }
            }
        }
    }
    // Only the metal trim follows the curve. Keep the grain horizontal
    // further down the board, using the clean wood below the old clock.
    const TOP: usize = 232;
    for x in 0..FRAME_W {
        let (original, target) = lip_profile(x);
        let shift = original - target;
        let mut column = [[0u8; 4]; FRAME_H - TOP];
        for (i, pixel) in column.iter_mut().enumerate() {
            *pixel = pixels[(i + TOP) * FRAME_W + x];
        }
        for y in TOP..FRAME_H {
            let wood = ((y as f32 - target - 6.) / 13.).clamp(0., 1.);
            let source = (y - TOP) as f32 + shift;
            let last = (column.len() - 1) as f32;
            let sy = last - (last - source).abs();
            let first = sy as usize;
            let a = column[first];
            let c = column[(first + 1).min(column.len() - 1)];
            // Mirror the lower 36 px of clean wood around the instrument row.
            const GRAIN_ROWS: usize = 36;
            let grain_row = (y.abs_diff(297) % (2 * GRAIN_ROWS)).abs_diff(GRAIN_ROWS);
            let grain = column[FRAME_H - TOP - 1 - grain_row];
            let shade = 1. - 0.52 * ((y as f32 - 318.) / 42.).clamp(0., 1.);
            pixels[y * FRAME_W + x] = std::array::from_fn(|k| {
                let v = a[k] as f32 + sy.fract() * (c[k] as f32 - a[k] as f32);
                (if k == 3 {
                    v
                } else {
                    (v + (grain[k] as f32 - v) * wood) * shade
                })
                .round() as u8
            });
        }
    }
    for cx in LIP_CENTRES {
        lip_scale(b, cx);
    }
    inset_display(b, 646., 249., 295., 36., 6.);
    inset_display(b, 383., 320., 194., 30., 5.);
}

fn lip_scale(b: &mut Canvas, cx: f32) {
    // Closed polished bezel, with a highlight running over the upper left edge.
    let cy = LIP_Y;
    for (radius, top, bottom) in [
        (38., 0x030304, 0x493b32),
        (36.5, 0xb3a392, 0x362c25),
        (35., 0x352b25, 0x8a7660),
        (33.5, 0x0b0a0c, 0x1d1818),
    ] {
        let mut ring = PathBuilder::new();
        ring.push_circle(cx, cy, radius);
        if let Some(path) = ring.finish() {
            gfx::fill_path_grad(
                b,
                &path,
                (cx - 16., cy - 32.),
                (cx + 16., cy + 32.),
                top,
                255,
                bottom,
                255,
            );
        }
    }

    for i in 0..=20 {
        let (sin, cos) = angle(i as f32 * 5., 218.).sin_cos();
        let major = i % 5 == 0;
        let inner = if major { 24. } else { 27. };
        let color = if i >= 16 { RED } else { SILK };
        stroke_line(
            b,
            cx + cos * inner,
            LIP_Y + sin * inner,
            cx + cos * 30.,
            LIP_Y + sin * 30.,
            if major { 1.6 } else { 1. },
            color,
            if major { 246 } else { 165 },
        );
    }
}

fn draw_lip(b: &mut Canvas, s: Stats, t: Time, m: Motion) {
    for (cx, name, pct, load) in [
        (LIP_CENTRES[0], "CPU", s.cpu, m.blend(m.from.cpu, m.to.cpu)),
        (LIP_CENTRES[1], "GPU", s.gpu, m.blend(m.from.gpu, m.to.gpu)),
    ] {
        if pct.is_some() {
            let (sin, cos) = angle(load, 218.).sin_cos();
            let tip = (cx + cos * 31., LIP_Y + sin * 31.);
            stroke_line(
                b,
                cx + cos * 25.5,
                LIP_Y + sin * 25.5,
                tip.0,
                tip.1,
                2.5,
                RED,
                255,
            );
            b.light(tip.0, tip.1, RED, 0.38);
        }
        b.text(name, cx as i32, LIP_Y as i32 - 7, 12, DIN, 600, AMBER, 0);
        b.text(
            &percent(pct),
            cx as i32,
            LIP_Y as i32 + 9,
            17,
            DIN,
            600,
            IVORY,
            0,
        );
    }
    // Keep each sensor stack beside its own dial, including at full load.
    for (cx, temp, mhz, power, rpm, label) in [
        (
            LIP_CENTRES[0],
            s.cpu_temp,
            s.cpu_mhz,
            s.cpu_w,
            s.cooling.cpu_fan,
            "CPU FAN",
        ),
        (LIP_CENTRES[1], s.temp, s.core, s.power, s.rpm, "GPU FAN"),
    ] {
        let x = cx as i32 + 75;
        if temp.is_none() && power.is_none() {
            engraved(b, &fmt_ghz(mhz), x, 287, 17, IVORY, 0);
        } else {
            engraved(b, &fmt_temp(temp), x, 263, 20, IVORY, 0);
            engraved(b, &fmt_ghz(mhz), x, 287, 15, SILK, 0);
            engraved(b, &fmt_watt(power), x, 310, 15, SILK, 0);
        }
        let start = x - 111;
        engraved(b, label, start, 338, 13, AMBER, -1);
        let fan = rpm.map_or_else(|| "–".into(), |n| format!("{n} RPM"));
        engraved(b, &fan, x + 28, 338, 14, IVORY, 1);
    }

    // The wide right shelf accommodates the time and date in one line.
    b.text(&t.clock(), 665, 267, 28, DIN, 400, IVORY, -1);
    b.text(
        &format!("{:02}", t.second),
        742,
        270,
        17,
        DIN,
        400,
        AMBER,
        -1,
    );
    b.rect(786, 258, 1, 18, 0x5c4835);
    let date = format!("{:02} / {:02}    {}", t.month, t.day, weekday_en(t.weekday));
    b.text(&date, 922, 267, 17, DIN, 400, SILK, 1);
    for (y, label, value, ratio, pair, ink) in [
        (
            303,
            "RAM",
            s.ram,
            m.blend(m.from.ram, m.to.ram),
            fmt_gb_pair(s.ram_used, s.ram_total),
            AMBER,
        ),
        (
            334,
            "VRAM",
            vram_load(s),
            m.blend(vram_load(m.from), vram_load(m.to)),
            fmt_gb_pair(s.vram_used, s.vram_total),
            RED,
        ),
    ] {
        engraved(b, label, 644, y, 15, SILK, -1);
        recessed_bar(b, 697., y as f32 - 2., 84., ratio, ink);
        engraved(b, &percent(value), 838, y, 17, IVORY, 1);
        engraved(b, &pair, 937, y, 15, SILK, 1);
    }

    // Only the compact network pair sits under the bumper.
    b.rect(480, 328, 1, 14, 0x504238);
    for (x, dir, speed) in [(395, 1., s.rx), (492, -1., s.tx)] {
        let cx = x as f32 + 4.;
        let tip = 335. + dir * 5.;
        stroke_line(b, cx, 335. - dir * 5., cx, tip, 1.6, AMBER, 255);
        for side in [-4., 4.] {
            stroke_line(b, cx + side, 335. + dir, cx, tip, 1.6, AMBER, 255);
        }
        let rate = speed.map_or_else(|| "–".into(), |n| format!("{}/s", fmt_rate_short(Some(n))));
        b.text(&rate, x + 72, 335, 15, DIN, 400, IVORY, 1);
    }
}

// ============================================================================
// ID 23: 落日 · 声浪
// ============================================================================
// The VU cards have a shallow, nearly elliptical scale. Follow the printed ticks
// rather than assuming a fixed length needle rotating around the visible hinge.
fn vu_tip(cx: f32, pct: f32) -> (f32, f32) {
    let u = pct.clamp(0., 100.) / 50. - 1.;
    (cx - 1. + 39. * u, 103.5 + 8. * u * u)
}

fn draw_hifi_vu(b: &mut Canvas, cx: f32, load: f32, pct: Value, temp: Value) {
    if pct.is_some() {
        let (tx, ty) = vu_tip(cx, load);
        stroke_line(b, cx + 2., 133., tx + 2., ty + 1., 2.3, 0x301e10, 85);
        stroke_line(b, cx, 133., tx, ty, 1.65, 0x2a1b13, 255);
        stroke_line(
            b,
            cx + (tx - cx) * 0.62,
            133. + (ty - 133.) * 0.62,
            tx,
            ty,
            1.5,
            0xc83b21,
            255,
        );
    }
    b.disk(cx, 132.5, 3.6, 0x241c16);
    b.disk(cx, 132.5, 1.5, 0xa89478);
    let x = cx as i32;
    if temp.is_some() {
        b.text(&percent(pct), x - 26, 146, 17, DIN, 600, 0xffddad, 0);
        b.rect(x, 141, 1, 10, 0x735238);
        b.text(&fmt_temp(temp), x + 27, 146, 16, DIN, 400, AMBER, 0);
    } else {
        b.text(&percent(pct), x, 146, 17, DIN, 600, 0xffddad, 0);
    }
}

fn draw_hifi_led_bar(b: &mut Canvas, x: f32, y: f32, ratio: f32) {
    const SEGS: usize = 28;
    let lit = (ratio.clamp(0., 1.) * SEGS as f32).round() as usize;
    let total_w = 272.0;
    let step = total_w / SEGS as f32;
    let seg_w = step - 2.4;
    gfx::fill_rounded_alpha(b, x - 3., y - 3., total_w + 6., 15., 3., 0x0a090c, 235);
    stroke_rounded(b, x - 3., y - 3., total_w + 6., 15., 3., 1., 0x4a4648, 150);
    for i in 0..SEGS {
        let sx = x + i as f32 * step;
        if i < lit {
            let col = if i >= 22 {
                0xee5c42
            } else if i >= 16 {
                0xf08c46
            } else {
                0xeca958
            };
            gfx::fill_rounded_alpha(b, sx - 1.8, y - 2., seg_w + 3.6, 13., 2., col, 42);
            gfx::fill_rounded_alpha(b, sx, y, seg_w, 9., 1.2, col, 245);
            gfx::fill_rounded_alpha(b, sx + 0.5, y + 0.8, seg_w - 1., 2., 0.6, 0xfff0d8, 85);
        } else {
            gfx::fill_rounded_alpha(b, sx, y, seg_w, 9., 1.2, 0x221d1c, 220);
        }
    }
}

fn draw_hifi(b: &mut Canvas, s: Stats, t: Time, m: Motion) {
    let clk = format!("{}:{:02}", t.clock(), t.second);
    let dt = format!("{}   {:02} / {:02}", weekday_en(t.weekday), t.month, t.day);
    engraved(b, &dt, 766, 25, 16, SILK, 1);
    b.text(&clk, 845, 24, 24, DIN, 400, AMBER, 0);

    draw_hifi_vu(b, 681., m.blend(m.from.cpu, m.to.cpu), s.cpu, s.cpu_temp);
    draw_hifi_vu(b, 826., m.blend(m.from.gpu, m.to.gpu), s.gpu, s.temp);
    for (y, model, clock, power) in [
        (200, short_model(cpu_model()), fmt_ghz(s.cpu_mhz), s.cpu_w),
        (223, short_model(gpu_model()), fmt_mhz(s.core), s.power),
    ] {
        b.text(&model, 620, y, 16, DIN_SEMI, 600, IVORY, -1);
        engraved(b, &clock, 829, y, 15, SILK, 1);
        engraved(b, &fmt_watt(power), 892, y, 15, AMBER, 1);
    }

    for (y, label, pct, pair, load) in [
        (
            246,
            "RAM",
            s.ram,
            fmt_gb_spaced(s.ram_used, s.ram_total),
            m.blend(m.from.ram, m.to.ram),
        ),
        (
            285,
            "VRAM",
            vram_load(s),
            fmt_gb_spaced(s.vram_used, s.vram_total),
            m.blend(vram_load(m.from), vram_load(m.to)),
        ),
    ] {
        engraved(b, label, 620, y, 14, SILK, -1);
        engraved(b, &pair, 756, y, 14, IVORY, 0);
        b.text(&percent(pct), 892, y, 16, DIN, 600, AMBER, 1);
        draw_hifi_led_bar(b, 620., y as f32 + 13., load / 100.);
    }
    if s.cooling.cpu_fan.is_some() {
        engraved(
            b,
            &format!("FAN   {}", s.cooling.cpu_rpm()),
            620,
            328,
            14,
            SILK,
            -1,
        );
    } else {
        engraved(b, "NET", 620, 328, 14, SILK, -1);
    }
    engraved(b, &network(s), 892, 328, 14, SILK, 1);
}

// ============================================================================
// ID 24: 落日 · 座舱
// ============================================================================
// The photographed plate has a broad white reflection on the left. Correct
// the opaque wood and trim once, before the dial markings and live data.
fn matte_cockpit(b: &mut Canvas) {
    for row in b.0.data_mut().as_chunks_mut::<{ FRAME_W * 4 }>().0 {
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if px[3] != 255 {
                continue;
            }
            let t = (x as f32 / 700.).min(1.);
            let left = 1. - t * t * (3. - 2. * t);
            let neutral = f32::from(px[0].min(px[1]).min(px[2]));
            // Retain the timber grain and take the white cast out of the bronze trim.
            let veil = left * neutral;
            for (channel, amount) in px[..3].iter_mut().zip([0.65, 0.72, 0.77]) {
                let v = f32::from(*channel) - veil * amount;
                *channel = (v.min(48.) + (v - 48.).max(0.) * 0.18).round() as u8;
            }
        }
    }
}

// Remap the middle window once in premultiplied RGBA. The side gauges and
// the bottom clock keep their exact pixel positions. Keep the trim thickness.
fn taller_windscreen(b: &mut Canvas) {
    const CLOCK_TOP: usize = 305;
    let (_, top, _, bottom) = COCKPIT_VP;
    let pixels = b.0.data_mut().as_chunks_mut::<4>().0;
    for x in 225..FRAME_W - 225 {
        let side = ((x.min(FRAME_W - 1 - x) - 225) as f32 / 16.).min(1.);
        let mut column = [[0u8; 4]; CLOCK_TOP + 1];
        for (y, px) in column.iter_mut().enumerate() {
            *px = pixels[y * FRAME_W + x];
        }
        for y in 0..CLOCK_TOP {
            let v = ((y as f32 + 0.5 - top as f32) / (bottom - top) as f32).clamp(0., 1.);
            let shift = (COCKPIT_TOP as f32 - top as f32) * (1. - v)
                + (COCKPIT_BOTTOM as f32 - bottom as f32) * v;
            let fade = ((CLOCK_TOP - y) as f32 / 9.).min(1.);
            let sy = y as f32 + shift * side * fade;
            let (lo, f) = (sy as usize, sy.fract());
            let (a, next) = (column[lo], column[lo + 1]);
            pixels[y * FRAME_W + x] = std::array::from_fn(|k| {
                (f32::from(a[k]) * (1. - f) + f32::from(next[k]) * f).round() as u8
            });
        }
    }
}

fn cockpit_scale(b: &mut Canvas, cx: f32) {
    let cy = DIAL_Y;
    let (x, y) = (cx as i32, cy as i32);
    // The rings in the source photograph centre on (116.5,145.5) and (838.5,145.5).
    // Replace the whole old face, including its off-centre recess and printed highlights.
    let pixels = b.0.data_mut().as_chunks_mut::<4>().0;
    for j in -94..=94 {
        for i in -94..=94 {
            let dx = i as f32;
            let dy = j as f32;
            let r = dx.hypot(dy);
            let coverage = (94.5 - r).clamp(0., 1.);
            if coverage == 0. {
                continue;
            }
            let ny = dy / r.max(1.);
            // Matte black dial. Narrow bevels define its depth without a bright
            // diagonal reflection across the face or a white arc on the bezel.
            let brush = 0.009 * (r * 4.8).cos() + 0.006 * (r * 2.7).sin();
            let peak = |at: f32, width: f32| (1. - (r - at).abs() / width).max(0.);
            let face = 0.145 - 0.066 * (r / 55.).min(1.) - 0.018 * ny + brush;
            let scale = 0.062 - 0.012 * ny + brush;
            let mut tone = face + (scale - face) * (r - 53.).clamp(0., 1.);
            tone += 0.13 * peak(53.8, 1.15) - 0.06 * peak(55.1, 1.);
            let rim = 0.14 - 0.022 * ny + brush;
            tone += (rim - tone) * (r - 85.3).clamp(0., 1.);
            tone += 0.20 * peak(85.2, 0.96) - 0.10 * peak(86.4, 1.) + 0.15 * peak(87.5, 1.)
                - 0.12 * peak(92.5, 1.);
            let metal = crate::canvas::mix(0x0c0b0d, 0xc3aa8f, tone);
            let px = &mut pixels[(y + j) as usize * FRAME_W + (x + i) as usize];
            for (v, ink) in px.iter_mut().zip(rgb(metal)) {
                *v = (*v as f32 + (ink as f32 - *v as f32) * coverage).round() as u8;
            }
        }
    }
    for i in 0..=50 {
        let pct = i * 2;
        let (sin, cos) = angle(pct as f32, 244.).sin_cos();
        let major = i % 10 == 0;
        let half = i % 5 == 0;
        let ink = if pct >= 80 { RED } else { IVORY };
        let inner = if major {
            55.5
        } else if half {
            58.
        } else {
            61.5
        };
        stroke_line(
            b,
            cx + cos * inner,
            cy + sin * inner,
            cx + cos * 65.,
            cy + sin * 65.,
            if major {
                2.
            } else if half {
                1.5
            } else {
                1.1
            },
            ink,
            if half { 255 } else { 192 },
        );
        if major {
            engraved(
                b,
                &pct.to_string(),
                (cx + cos * 73.).round() as i32,
                (cy + sin * 73.).round() as i32,
                13,
                ink,
                0,
            );
        }
    }
    if let Some(path) = gfx::arc_path(cx, cy, 82.5, 148. + 244. * 0.8 + 6., 244. * 0.2 - 13.) {
        gfx::stroke_path_alpha(b, &path, 2.5, RED, 200);
    }
    inset_display(b, cx - 39., cy + 44., 78., 29., 4.);
}

fn draw_cockpit(b: &mut Canvas, s: Stats, t: Time, m: Motion) {
    for (cx, title, model, pct, load, temp, clock, aux) in [
        (
            DIAL_CENTRES[0],
            "CPU",
            short_model(cpu_model()),
            s.cpu,
            m.blend(m.from.cpu, m.to.cpu),
            s.cpu_temp,
            fmt_ghz(s.cpu_mhz),
            match (s.cpu_w, s.cooling.cpu_fan) {
                (Some(_), Some(_)) => {
                    format!("{}    ·    {}", fmt_watt(s.cpu_w), s.cooling.cpu_rpm())
                }
                (Some(_), None) => fmt_watt(s.cpu_w),
                (None, Some(_)) => s.cooling.cpu_rpm(),
                _ if s.p_load.is_some() && s.e_load.is_some() => {
                    format!("P  {}    ·    E  {}", percent(s.p_load), percent(s.e_load))
                }
                _ => String::new(),
            },
        ),
        (
            DIAL_CENTRES[1],
            "GPU",
            short_model(gpu_model()),
            s.gpu,
            m.blend(m.from.gpu, m.to.gpu),
            s.temp,
            fmt_mhz(s.core),
            format!(
                "{}   ·   VRAM  {}",
                fmt_watt(s.power),
                fmt_gb_pair(s.vram_used, s.vram_total)
            ),
        ),
    ] {
        let x = cx as i32;
        if pct.is_some() {
            draw_dauphine_needle(b, cx, DIAL_Y, angle(load, 244.), 65., 15., 3.3, 8.2);
        } else {
            b.disk(cx, DIAL_Y, 8.2, 0x837a73);
            b.disk(cx, DIAL_Y, 6., 0x292426);
        }
        engraved(b, title, x, DIAL_Y as i32 + 29, 15, IVORY, 0);
        b.text(&percent(pct), x, DIAL_Y as i32 + 59, 25, DIN, 400, AMBER, 0);

        engraved(b, &model, x, 279, 17, IVORY, 0);
        let specs = if temp.is_some() {
            format!("{}    ·    {clock}", fmt_temp(temp))
        } else {
            clock
        };
        engraved(
            b,
            &specs,
            x,
            if aux.is_empty() { 320 } else { 310 },
            16,
            AMBER,
            0,
        );
        engraved(b, &aux, x, 331, 14, SILK, 0);
    }
    let clk = format!("{}:{:02}", t.clock(), t.second);
    let dt = format!("{:02}/{:02}", t.month, t.day);
    b.text(&clk, 304, 325, 22, DIN, 400, IVORY, -1);
    b.text("RAM", 407, 326, 14, DIN, 400, SILK, -1);
    recessed_bar(b, 448., 323., 96., m.blend(m.from.ram, m.to.ram), AMBER);
    b.text(&percent(s.ram), 593, 325, 17, DIN, 400, AMBER, 1);
    b.text(&dt, 655, 325, 16, DIN, 400, IVORY, 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raised_lip_keeps_the_sun_and_car_clear() {
        let ov = overlay(LIP);
        let road = Canvas::frame(0x703349);
        let mut result = Canvas::frame(0);
        let s = Stats {
            cpu: Some(100),
            gpu: Some(100),
            ..Default::default()
        };
        composite(LIP, &mut result, &road, &ov);
        draw(&mut result, LIP, s, Time::default(), Motion::still(s));
        crate::effects::draw(&mut result, LIP, 2., 100, 0.);
        for y in 0..291 {
            let x = if y < 150 { 330 } else { 370 };
            let span = (y * FRAME_W + x) * 4..((y + 1) * FRAME_W - x) * 4;
            assert!(
                result.bytes()[span.clone()] == road.bytes()[span],
                "covered at y={y}"
            );
        }
        assert_eq!(ov.bytes()[(275 * FRAME_W + 40) * 4 + 3], 255);
    }

    #[test]
    fn lip_rises_at_the_sides_without_flattening_the_car_recess() {
        let bezel = overlay(LIP);
        let edge = |x: usize| {
            (0..FRAME_H)
                .find(|&y| bezel.bytes()[(y * FRAME_W + x) * 4 + 3] > 0)
                .unwrap()
        };
        assert_eq!(edge(40), 233);
        assert_eq!(edge(920), 233);
        assert_eq!(edge(480), 307);
        for x in 370..590 {
            assert!(edge(x) >= 291);
        }
    }

    #[test]
    fn lip_clock_and_network_have_separate_readouts() {
        let render = |s, t| {
            let mut image = Canvas::frame(0);
            draw_lip(&mut image, s, t, Motion::still(s));
            image
        };
        let baseline = render(Stats::default(), Time::default());
        let time = Time {
            hour: 23,
            minute: 59,
            second: 58,
            month: 12,
            day: 31,
            weekday: 4,
        };
        let network = Stats {
            rx: Some(1023),
            tx: Some(52178),
            ..Default::default()
        };
        for (frame, col, row) in [
            (render(Stats::default(), time), 646..941, 249..285),
            (render(network, Time::default()), 383..577, 320..350),
        ] {
            let mut changed = 0;
            for (i, (p, q)) in frame
                .bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(baseline.bytes().as_chunks::<4>().0)
                .enumerate()
            {
                if p != q {
                    assert!(col.contains(&(i % FRAME_W)) && row.contains(&(i / FRAME_W)));
                    changed += 1;
                }
            }
            assert!(changed > 50);
        }
    }

    #[test]
    fn taller_cockpit_changes_only_vertical_framing() {
        let mut video = Canvas::frame(0);
        video.rect(420, 0, 120, 360, 0xff0000);
        video.rect(0, 8, 960, 12, 0xff0000);
        // Both the bumper and the road below it must be visible.
        video.rect(0, 279, 960, 6, 0xff0000);
        video.rect(0, 338, 960, 12, 0xff0000);
        let mut out = Canvas::frame(0);
        composite(COCKPIT, &mut out, &video, &overlay(COCKPIT));
        let lit = |x, y| out.bytes()[(y * FRAME_W + x) * 4] > 180;
        // Compare the horizontal marker edges with the old bilinear sampling
        // grid rather than rounding a geometric width to whole pixels.
        let mut previous = Canvas::frame(0);
        previous.blit(169, 30, 621, 233, &video);
        for x in 300..660 {
            assert_eq!(lit(x, 145), previous.bytes()[(145 * FRAME_W + x) * 4] > 180);
        }
        // Probe outside the vertical stripe, above and below the old opening.
        assert!(!lit(395, 145) && lit(395, 28) && lit(395, 267));
        // Match the accepted 621 x 262 composition, including subpixel
        // coverage at both edges of the bumper and the road below it.
        let mut road = Canvas::frame(0);
        road.blit(169, 17, 621, 262, &video);
        let mut accepted = Canvas::frame(0);
        composite_full(&mut accepted, &road, &overlay(COCKPIT));
        for y in 210..275 {
            let row = (y * FRAME_W + 395) * 4..(y * FRAME_W + 565) * 4;
            assert!(out.bytes()[row.clone()] == accepted.bytes()[row], "row {y}");
        }
    }

    #[test]
    fn textured_cockpit_frames_are_independent_of_prior_pixels() {
        let mut video = Canvas::frame(0);
        for (i, p) in video
            .0
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let bits = (i as u32).wrapping_mul(0x9e3779b9).to_le_bytes();
            p[..3].copy_from_slice(&bits[..3]);
        }
        let bezel = overlay(COCKPIT);
        let mut a = Canvas::frame(0);
        let mut b = Canvas::frame(0xffffff);
        composite(COCKPIT, &mut a, &video, &bezel);
        composite(COCKPIT, &mut b, &video, &bezel);
        assert!(a.bytes() == b.bytes());
    }

    #[test]
    fn cockpit_bezels_are_matte_and_do_not_catch_the_animation() {
        let plate = overlay(COCKPIT);
        let mut frame = Canvas(plate.0.clone());
        crate::effects::draw(&mut frame, COCKPIT, 0., 100, 0.);
        for cx in DIAL_CENTRES {
            for dy in -93i32..=93 {
                for dx in -93i32..=93 {
                    if (85 * 85..=93 * 93).contains(&(dx * dx + dy * dy)) {
                        let off = 4
                            * ((DIAL_Y as i32 + dy) as usize * FRAME_W + (cx as i32 + dx) as usize);
                        let rim = &plate.bytes()[off..off + 3];
                        assert!(rim.iter().all(|channel| *channel <= 90));
                        assert_eq!(rim, &frame.bytes()[off..off + 3]);
                    }
                }
            }
        }
    }

    #[test]
    fn cockpit_faces_share_the_same_axis_and_radius_on_both_sides() {
        let ov = overlay(COCKPIT);
        let pixels = ov.bytes().as_chunks::<4>().0;
        // Check both the gauge face and the polished lip but exclude the photographed wood.
        let [left, right] = DIAL_CENTRES.map(|x| x as i32);
        for dy in -93i32..=93 {
            for dx in -93i32..=93 {
                if dx * dx + dy * dy <= 93 * 93 {
                    let point = |x: i32| {
                        pixels[(DIAL_Y as i32 + dy) as usize * FRAME_W + (x + dx) as usize]
                    };
                    assert_eq!(point(left), point(right), "face mismatch at {dx}, {dy}");
                }
            }
        }
    }

    #[test]
    fn dials_follow_the_full_printed_scale() {
        assert_eq!(vu_tip(681., 0.), (641., 111.5));
        assert_eq!(vu_tip(681., 50.), (680., 103.5));
        assert_eq!(vu_tip(681., 100.), (719., 111.5));
        for sweep in [218., 244.] {
            assert!((angle(50., sweep).to_degrees() - 270.).abs() < 0.001);
            assert!((angle(100., sweep) - angle(0., sweep) - sweep.to_radians()).abs() < 0.001);
            assert_eq!(angle(101., sweep), angle(100., sweep));
        }
    }

    #[test]
    fn unknown_load_is_distinct_from_zero() {
        assert_eq!(percent(Some(0)), "0%");
        assert_eq!(percent(None), "–");
        let mut stats = Stats {
            vram_used: Some(2),
            vram_total: Some(0),
            ..Default::default()
        };
        assert_eq!(vram_load(stats), None);
        stats.vram_total = Some(8);
        assert_eq!(vram_load(stats), Some(25));
        stats.vram = Some(47);
        assert_eq!(vram_load(stats), Some(47));
    }

    #[test]
    fn scaled_windows_do_not_retain_the_previous_frame() {
        for id in [HIFI, COCKPIT] {
            let ov = overlay(id);
            let video = Canvas::frame(0xffcc88);
            let mut black = Canvas::frame(0);
            let mut white = Canvas::frame(0xffffff);
            composite(id, &mut black, &video, &ov);
            composite(id, &mut white, &video, &ov);
            assert!(black.bytes() == white.bytes());
            assert!(black.bytes().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        }
    }

    #[test]
    fn all_three_sunset_themes_render_opaque_and_differ() {
        let s = Stats {
            cpu: Some(52),
            cpu_temp: Some(56),
            cpu_mhz: Some(4690),
            cpu_w: Some(64),
            gpu: Some(68),
            temp: Some(61),
            power: Some(168),
            core: Some(2835),
            ram: Some(62),
            ram_used: Some(20275),
            ram_total: Some(32768),
            vram_used: Some(7680),
            vram_total: Some(12288),
            rx: Some(4300),
            tx: Some(128),
            ..Default::default()
        };
        let t = Time {
            month: 12,
            day: 31,
            weekday: 4,
            hour: 18,
            minute: 42,
            second: 15,
        };
        let mut outs = Vec::new();
        for id in [LIP, HIFI, COCKPIT] {
            let mut c = static_base(id);
            draw(&mut c, id, s, t, Motion::still(s));
            assert!(c.bytes().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            outs.push(c.bytes().to_vec());
        }
        assert_ne!(outs[0], outs[1]);
        assert_ne!(outs[1], outs[2]);
        assert_ne!(outs[0], outs[2]);
    }
}
