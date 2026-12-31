//! Rain-glass live loop themes:
//! - 20: 雨窗 · 暮霓（中央雨景时钟，两侧独立负载曲线与内存读数）
//! - 21: 雨窗 · 银翼（克制银翼 2049：45° 倒角锚框 + 钠灯琥珀/冷雨青 + 分段精密刻度条 + 阶梯示波）
use crate::{
    canvas::{Canvas, DIN, DISPLAY_COND, Ink, MONO, SERIF, SERIF_SC_LIGHT, UI, UI_LIGHT, mix, rgb},
    gfx,
    motion::Motion,
    panorama::History,
    stats::{Stats, Time, Value},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Point,
    SpreadMode, Stroke, Transform,
};

pub const MUNI: usize = 20;
pub const YINYI: usize = 21;
pub const FPS: u64 = 25;

const FRAME_W: usize = 960;
const FRAME_H: usize = 360;
const PIXELS: usize = FRAME_W * FRAME_H;
const HEADER_LEN: usize = 20;
const MAX_CLIP_FRAMES: usize = 600;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const CLIP_FILE: &str = "rain_glass.pclip";
const SAMPLES: usize = 32;

pub fn is_rain(id: usize) -> bool {
    matches!(id, MUNI | YINYI)
}

static POSTER_CACHE: Mutex<Option<Arc<Canvas>>> = Mutex::new(None);

/// Clear cached poster canvas when hiding to the system tray.
pub fn clear_cache() {
    *POSTER_CACHE.lock().unwrap() = None;
}

fn candidate_paths_for(filename: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        paths.push(dir.join("assets").join(filename));
        paths.push(dir.join(filename));
    }
    if let Ok(home) = crate::resident::home() {
        paths.push(home.join("assets").join(filename));
    }
    #[cfg(test)]
    paths.push(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(filename),
    );
    paths
}

fn read_clip_bytes_for(filename: &str) -> Option<Vec<u8>> {
    for path in candidate_paths_for(filename) {
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES || meta.len() < HEADER_LEN as u64 {
            continue;
        }
        if let Ok(bytes) = fs::read(&path) {
            return Some(bytes);
        }
    }
    None
}

pub fn poster_for_file(filename: &str) -> Option<Canvas> {
    let bytes = read_clip_bytes_for(filename)?;
    let header = parse_header(&bytes).ok()?;
    decode_keyframe(header.key_png).ok()
}

struct ClipHeader<'a> {
    frames: usize,
    fps: u64,
    key_png: &'a [u8],
    payload: &'a [u8],
}

fn parse_header(bytes: &[u8]) -> Result<ClipHeader<'_>> {
    ensure!(bytes.len() >= HEADER_LEN, "雨窗资产过短");
    ensure!(&bytes[..4] == b"PGC1", "雨窗资产标识无效");
    let w = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let h = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
    let frames = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    let fps = u16::from_le_bytes([bytes[10], bytes[11]]) as u64;
    let key_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let payload_len = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    ensure!(w == FRAME_W && h == FRAME_H, "雨窗资产尺寸无效");
    ensure!((2..=MAX_CLIP_FRAMES).contains(&frames), "雨窗帧数越界");
    ensure!((1..=60).contains(&fps), "雨窗帧率越界");
    let payload_start = HEADER_LEN
        .checked_add(key_len)
        .context("雨窗关键帧长度溢出")?;
    let total = payload_start
        .checked_add(payload_len)
        .context("雨窗差分长度溢出")?;
    ensure!(bytes.len() == total, "雨窗资产长度不匹配");
    Ok(ClipHeader {
        frames,
        fps,
        key_png: &bytes[HEADER_LEN..payload_start],
        payload: &bytes[payload_start..total],
    })
}

fn index_deltas(payload: &[u8], frames: usize) -> Result<Vec<(usize, usize)>> {
    let mut ranges = Vec::with_capacity(frames.saturating_sub(1));
    let mut cursor = 0usize;
    for _ in 1..frames {
        let header_end = cursor.checked_add(4).context("雨窗差分记录截断")?;
        ensure!(header_end <= payload.len(), "雨窗差分记录越界");
        let count = u32::from_le_bytes([
            payload[cursor],
            payload[cursor + 1],
            payload[cursor + 2],
            payload[cursor + 3],
        ]) as usize;
        ensure!(count <= PIXELS, "雨窗单帧变化像素超限");
        let data_len = count.checked_mul(6).context("雨窗差分像素溢出")?;
        let end = header_end
            .checked_add(data_len)
            .context("雨窗差分数据截断")?;
        ensure!(end <= payload.len(), "雨窗差分数据越界");
        for entry in payload[header_end..end].as_chunks::<6>().0 {
            let idx = entry[0] as usize | ((entry[1] as usize) << 8) | ((entry[2] as usize) << 16);
            ensure!(idx < PIXELS, "雨窗像素索引越界");
        }
        ranges.push((header_end, end));
        cursor = end;
    }
    ensure!(cursor == payload.len(), "雨窗资产包含多余尾部数据");
    Ok(ranges)
}

fn decode_keyframe(png: &[u8]) -> Result<Canvas> {
    let img = image::load_from_memory(png).context("雨窗关键帧解码失败")?;
    let rgba = img.to_rgba8();
    ensure!(
        rgba.width() as usize == FRAME_W && rgba.height() as usize == FRAME_H,
        "雨窗关键帧尺寸无效"
    );
    let mut c = Canvas::frame(0);
    c.0.data_mut().copy_from_slice(rgba.as_raw());
    for px in c.0.data_mut().as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    Ok(c)
}

/// Procedural fallback backdrop when optional `rain_glass.pclip` is absent.
pub fn fallback_bg() -> Canvas {
    let mut b = Canvas::frame(0);
    for (i, px) in b.0.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % FRAME_W) as f32 / FRAME_W as f32;
        let y = (i / FRAME_W) as f32 / FRAME_H as f32;
        let mut c = mix(0x16242d, 0x0f0e11, (x * 0.72 + y * 0.48).clamp(0., 1.));
        for (cx, cy, sx, sy, col, strength) in [
            (
                0.14_f32,
                0.22_f32,
                0.22_f32,
                0.45_f32,
                0x45697a_u32,
                0.62_f32,
            ),
            (0.37, 0.42, 0.08, 0.42, 0x67557f, 0.48),
            (0.56, 0.34, 0.14, 0.38, 0x3b537a, 0.42),
            (0.76, 0.80, 0.22, 0.36, 0x5c3b24, 0.56),
        ] {
            let dx = (x - cx) / sx;
            let dy = (y - cy) / sy;
            let g = (-(dx * dx + dy * dy)).exp() * strength;
            c = mix(c, col, g);
        }
        let n = (i as u32).wrapping_mul(0x9e3779b9);
        let h = ((n ^ (n >> 16)).wrapping_mul(0x7feb352d) & 255) as f32 / 255. - 0.5;
        let [r, g, bl] = rgb(c);
        px[0] = (r as f32 + h * 1.8).clamp(0., 255.) as u8;
        px[1] = (g as f32 + h * 1.8).clamp(0., 255.) as u8;
        px[2] = (bl as f32 + h * 1.8).clamp(0., 255.) as u8;
        px[3] = 255;
    }
    b
}

pub fn poster() -> Arc<Canvas> {
    if let Some(cached) = POSTER_CACHE.lock().unwrap().as_ref() {
        return cached.clone();
    }
    let decoded = poster_for_file(CLIP_FILE).unwrap_or_else(fallback_bg);
    let arc = Arc::new(decoded);
    *POSTER_CACHE.lock().unwrap() = Some(arc.clone());
    arc
}

/// Sparse-delta player kept solely on the render thread and dropped when hidden or switched away.
pub struct Player {
    keyframe: Canvas,
    payload: Vec<u8>,
    ranges: Vec<(usize, usize)>,
    frame_count: usize,
    fps: u64,
    current: usize,
    buf: Canvas,
}

impl Player {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let header = parse_header(bytes)?;
        let ranges = index_deltas(header.payload, header.frames)?;
        let keyframe = decode_keyframe(header.key_png)?;
        let mut buf = Canvas::frame(0);
        buf.0.data_mut().copy_from_slice(keyframe.bytes());
        Ok(Self {
            keyframe,
            payload: header.payload.to_vec(),
            ranges,
            frame_count: header.frames,
            fps: header.fps,
            current: 0,
            buf,
        })
    }

    pub fn open_file(filename: &str) -> Option<Self> {
        let bytes = read_clip_bytes_for(filename)?;
        Self::from_bytes(&bytes).ok()
    }

    pub fn open() -> Option<Self> {
        Self::open_file(CLIP_FILE)
    }

    pub fn fps(&self) -> u64 {
        self.fps
    }

    pub fn frame_at(&mut self, index: usize) -> &Canvas {
        let target = index % self.frame_count;
        if target == self.current {
            return &self.buf;
        }
        if target > self.current && target - self.current <= 24 {
            for step in (self.current + 1)..=target {
                self.apply_delta(step - 1);
            }
        } else {
            self.buf.0.data_mut().copy_from_slice(self.keyframe.bytes());
            for step in 1..=target {
                self.apply_delta(step - 1);
            }
        }
        self.current = target;
        &self.buf
    }

    fn apply_delta(&mut self, delta_idx: usize) {
        let (start, end) = self.ranges[delta_idx];
        let out = self.buf.0.data_mut();
        for entry in self.payload[start..end].as_chunks::<6>().0 {
            let idx = entry[0] as usize | ((entry[1] as usize) << 8) | ((entry[2] as usize) << 16);
            let off = idx * 4;
            out[off] = entry[3];
            out[off + 1] = entry[4];
            out[off + 2] = entry[5];
            out[off + 3] = 255;
        }
    }
}

/// Pre-bake premultiplied optical feathering & static hairline guides once per theme selection.
pub fn overlay(id: usize) -> Canvas {
    let cyber = id == YINYI;
    let mut ov = Canvas::new(FRAME_W as u32, FRAME_H as u32, 0);
    let (top_h, top_max, bot_max, l_edge, l_max, r_edge, r_max) = if cyber {
        (58., 0.44_f32, 0.60_f32, 332., 0.50_f32, 614., 0.44_f32)
    } else {
        (112., 0.54, 0.66, 366., 0.59, 594., 0.54)
    };
    for (i, px) in
        ov.0.data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
    {
        let x = (i % FRAME_W) as f32;
        let y = (i / FRAME_W) as f32;
        let top_a = ((top_h - y) / top_h).clamp(0., 1.).powf(1.45) * top_max;
        let bot_a = ((y - 246.) / 114.).clamp(0., 1.).powf(1.28) * bot_max;
        let l_a = ((l_edge - x) / 128.).clamp(0., 1.).powf(1.2) * l_max;
        let r_a = ((x - r_edge) / 132.).clamp(0., 1.).powf(1.2) * r_max;
        let a = 1. - (1. - top_a) * (1. - bot_a) * (1. - l_a) * (1. - r_a);
        let mix_r = ((x - 480.) / 480.).clamp(0., 1.);
        let r = 6. * (1. - mix_r) + 12. * mix_r;
        let g = 11. * (1. - mix_r) + 9. * mix_r;
        let bl = 18. * (1. - mix_r) + 11. * mix_r;
        px[0] = (r * a).round() as u8;
        px[1] = (g * a).round() as u8;
        px[2] = (bl * a).round() as u8;
        px[3] = (a * 255.).round() as u8;
    }

    if cyber {
        draw_yinyi_chrome(&mut ov);
    } else {
        draw_muni_chrome(&mut ov);
    }
    ov
}

fn blend_px(b: &mut Canvas, x: i32, y: i32, c: Ink, a: u8) {
    if !(0..FRAME_W as i32).contains(&x) || !(0..FRAME_H as i32).contains(&y) {
        return;
    }
    let off = (y as usize * FRAME_W + x as usize) * 4;
    let [r, g, bl] = rgb(c);
    let data = b.0.data_mut();
    let inv = 255 - a as u32;
    data[off] = ((data[off] as u32 * inv + r as u32 * a as u32 + 127) / 255) as u8;
    data[off + 1] = ((data[off + 1] as u32 * inv + g as u32 * a as u32 + 127) / 255) as u8;
    data[off + 2] = ((data[off + 2] as u32 * inv + bl as u32 * a as u32 + 127) / 255) as u8;
    data[off + 3] = (data[off + 3] as u32 + (255 - data[off + 3] as u32) * a as u32 / 255) as u8;
}

fn draw_muni_chrome(ov: &mut Canvas) {
    for x in [LEFT, RIGHT] {
        for dx in 0..WING_W {
            blend_px(ov, x + dx, 184, 0xe7eafe, 55);
        }
    }
    // Frosted seconds scale, interrupted at the centre for the numeric readout.
    for n in 0..60 {
        let x = second_x(n);
        let h = if n % 5 == 0 { 3 } else { 1 };
        for dy in -h..=h {
            blend_px(ov, x, 217 + dy, 0xffe4f0, if h == 3 { 155 } else { 82 });
        }
    }
}

fn second_x(n: u16) -> i32 {
    366 + i32::from(n) * 3 + if n >= 30 { 51 } else { 0 }
}

fn chamfer_bracket(ov: &mut Canvas, x: f32, y: f32, w: f32, h: f32, c: Ink, a: u8) {
    let arm = 14.;
    let ch = 6.;
    let stroke = Stroke {
        width: 1.,
        line_cap: LineCap::Square,
        line_join: LineJoin::Miter,
        ..Default::default()
    };
    let paint = gfx::rgba_paint(c, a);
    for pts in [
        [(x, y + arm), (x, y + ch), (x + ch, y), (x + arm + ch, y)],
        [
            (x + w - arm - ch, y),
            (x + w - ch, y),
            (x + w, y + ch),
            (x + w, y + arm),
        ],
        [
            (x, y + h - arm),
            (x, y + h - ch),
            (x + ch, y + h),
            (x + arm + ch, y + h),
        ],
        [
            (x + w - arm - ch, y + h),
            (x + w - ch, y + h),
            (x + w, y + h - ch),
            (x + w, y + h - arm),
        ],
    ] {
        let mut p = PathBuilder::new();
        p.move_to(pts[0].0, pts[0].1);
        for &(px, py) in &pts[1..] {
            p.line_to(px, py);
        }
        if let Some(path) = p.finish() {
            ov.0.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
}

fn draw_yinyi_chrome(ov: &mut Canvas) {
    const CYAN: Ink = 0x67d0de;
    const AMBER: Ink = 0xf29a4a;
    chamfer_bracket(ov, 18.5, 16.5, 285., 327., CYAN, 72);
    chamfer_bracket(ov, 650.5, 16.5, 291., 327., AMBER, 72);
    for (x, c) in [(318, CYAN), (634, AMBER)] {
        for y in (28..332).step_by(6) {
            blend_px(ov, x, y, c, 44);
            blend_px(ov, x, y + 1, c, 44);
            blend_px(ov, x, y + 2, c, 44);
        }
        for d in -4..=4 {
            blend_px(ov, x + d, 180, c, 102);
            blend_px(ov, x, 180 + d, c, 102);
        }
    }
    for (tx, dir) in [(338, 1), (614, -1)] {
        for k in 0..=12 {
            blend_px(ov, tx + dir * k, 16, 0xd2dee2, 48);
        }
        for k in 0..=8 {
            blend_px(ov, tx, 16 + k, 0xd2dee2, 48);
        }
    }
    for x in 29..=292 {
        blend_px(ov, x, 188, 0xdce2e2, 26);
        if x <= 56 {
            blend_px(ov, x, 188, CYAN, 58);
        }
    }
    for x in 662..=930 {
        blend_px(ov, x, 166, 0xdce2e2, 26);
        blend_px(ov, x, 282, 0xdce2e2, 26);
        if x <= 690 {
            blend_px(ov, x, 166, AMBER, 58);
        }
        if x >= 902 {
            blend_px(ov, x, 282, AMBER, 58);
        }
    }
    for x in 338..=614 {
        blend_px(ov, x, 322, 0xffffff, 36);
        if (x - 338) % 10 < 4 {
            blend_px(ov, x, 296, CYAN, 28);
        }
    }
    for y in 268..=275 {
        blend_px(ov, 338, y, CYAN, 68);
        blend_px(ov, 614, y, AMBER, 68);
    }
}

/// Composite a premultiplied `overlay` over an opaque `glass` frame into `dst`.
pub fn composite(dst: &mut Canvas, glass: &Canvas, overlay: &Canvas, seconds: f64) {
    for (out, (bg, fg)) in dst.0.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(
        glass
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(overlay.bytes().as_chunks::<4>().0),
    ) {
        let a = fg[3] as u16;
        if a == 0 {
            *out = [bg[0], bg[1], bg[2], 255];
        } else if a == 255 {
            *out = [fg[0], fg[1], fg[2], 255];
        } else {
            let inv = 255 - a;
            out[0] = fg[0].saturating_add(((bg[0] as u16 * inv + 127) / 255) as u8);
            out[1] = fg[1].saturating_add(((bg[1] as u16 * inv + 127) / 255) as u8);
            out[2] = fg[2].saturating_add(((bg[2] as u16 * inv + 127) / 255) as u8);
            out[3] = 255;
        }
    }
    rain_on_glass(dst, glass, overlay, seconds);
}

// The PGC1 layer contains the distant city and fine condensation. Refract only
// the footprint of each near drop, before drawing any typography on the glass.
struct Droplet {
    x: f32,
    y: f32,
    radius: f32,
    stretch: f32,
    tilt: f32,
}

fn rain_on_glass(dst: &mut Canvas, glass: &Canvas, overlay: &Canvas, seconds: f64) {
    let scene = glass.bytes().as_chunks::<4>().0;
    let shade = overlay.bytes().as_chunks::<4>().0;
    let screen = dst.0.data_mut().as_chunks_mut::<4>().0;
    // Stable seeds keep droplets in place during still frames and frame skips.
    let mut seed = 0x7e38ab41u32;
    let mut sample = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    for index in 0..176 {
        let lane = sample() * FRAME_W as f32;
        let phase = sample();
        let size = sample();
        let tilt = (sample() - 0.5) * 0.42;
        let drop = if index < 156 {
            Droplet {
                x: lane,
                y: phase * FRAME_H as f32,
                radius: 1.05 + 3.3 * size.powi(3),
                stretch: 0.95 + 0.30 * sample(),
                tilt,
            }
        } else {
            // Gravity overcomes surface tension intermittently. Larger drops travel
            // further between pauses. Their paths are independent of clip wrap.
            let t = f64::from(phase) * 460. + seconds * f64::from(16. + 48. * size);
            let (wave, slope) = (t * 0.142 + f64::from(lane)).sin_cos();
            let y = (t + 6.2 * wave).rem_euclid(460.) as f32 - 18.;
            let speed = 1. + 0.88 * slope as f32;
            let x_at = |h: f32| lane + 1.2 * (h * 0.063 + lane).sin() + h * tilt * 0.08;
            let radius = 2.4 + size * 3.5;
            // A faint wet track bends the blurred city lights, then evaporates.
            let length = 20. + size * 44.;
            for row in ((y - length).max(0.) as usize)..(y.max(0.) as usize).min(FRAME_H) {
                let centre = x_at(row as f32);
                let wet = (1. - (y - row as f32) / length).max(0.);
                let width = radius * (0.2 + 0.42 * wet);
                for col in
                    (centre - width).max(0.) as usize..((centre + width + 1.) as usize).min(FRAME_W)
                {
                    let u = (col as f32 + 0.5 - centre) / width;
                    let amount = (1. - u * u).max(0.) * wet * 0.42;
                    let idx = row * FRAME_W + col;
                    let source =
                        row * FRAME_W + (centre - 16. * u).clamp(0., (FRAME_W - 1) as f32) as usize;
                    let exposure = 1. - shade[idx][3] as f32 / 255.;
                    for (k, out) in screen[idx][..3].iter_mut().enumerate() {
                        let refracted =
                            shade[idx][k] as f32 + exposure * (scene[source][k] as f32 + 18.);
                        *out = (*out as f32 + (refracted - *out as f32) * amount).round() as u8;
                    }
                }
            }
            Droplet {
                x: x_at(y),
                y,
                radius,
                stretch: 1.14 + 0.27 * speed,
                tilt: tilt * 0.6,
            }
        };
        let Droplet {
            x,
            y,
            radius,
            stretch,
            tilt,
        } = drop;
        let h = radius * stretch;
        for row in (y - h - 1.).max(0.) as usize..((y + h + 1.) as usize).min(FRAME_H) {
            let v = (row as f32 + 0.5 - y) / h;
            let cx = x + radius * v * tilt;
            let w = radius * (1. + v * 0.14);
            for col in (cx - w - 1.).max(0.) as usize..((cx + w + 1.) as usize).min(FRAME_W) {
                let u = (col as f32 + 0.5 - cx) / w;
                let d = u * u + v * v;
                let coverage = ((1. - d) * radius * 0.65 + 0.45).clamp(0., 1.);
                if coverage <= 0. {
                    continue;
                }
                let idx = row * FRAME_W + col;
                let exposure = 1. - shade[idx][3] as f32 / 255.;
                let reach = 28. + radius * 9.;
                let sx = (x - u * reach).clamp(0., (FRAME_W - 1) as f32) as usize;
                let sy = (y - v * reach * 1.45).clamp(0., (FRAME_H - 1) as f32) as usize;
                let refracted = scene[sy * FRAME_W + sx];
                let rim = (1. - (d - 0.66).abs() * 3.2).max(0.);
                let glint = (1. - ((u + 0.37).powi(2) * 14. + (v + 0.54).powi(2) * 24.)).max(0.);
                let highlight = 172. * glint + 128. * rim * (v + 0.41 * u).max(0.) + 18. * rim;
                let gain = (0.87 + v * 0.47 - 0.49 * d).max(0.18);
                for (k, c) in screen[idx][..3].iter_mut().enumerate() {
                    let lens = shade[idx][k] as f32
                        + exposure * (refracted[k] as f32 * gain + highlight * [0.80, 0.92, 1.][k]);
                    *c = (*c as f32 + (lens - *c as f32) * coverage * 0.81).round() as u8;
                }
            }
        }
    }
}

/// Build static thumbnail/idle base: poster frame + pre-baked overlay.
pub fn static_base(id: usize) -> Canvas {
    let glass = poster();
    let ov = overlay(id);
    let mut dst = Canvas::frame(0);
    composite(&mut dst, &glass, &ov, 0.);
    dst
}

fn fmt_val(v: Value, suffix: &str) -> String {
    v.map_or_else(|| "–".into(), |n| format!("{n}{suffix}"))
}

fn fmt_rate(v: Value) -> String {
    match v {
        None => "–".into(),
        Some(n) if n < 1024 => format!("{n} K/s"),
        Some(n) if n < 102400 => format!("{:.1} M/s", n as f64 / 1024.),
        Some(n) => format!("{:.0} M/s", n as f64 / 1024.),
    }
}

fn fmt_gb(used: Value, total: Value) -> String {
    match (used, total) {
        (Some(u), Some(t)) => format!("{:.1} / {:.0}G", u as f64 / 1024., t as f64 / 1024.),
        _ => "–".into(),
    }
}

fn weekday_cn(w: u16) -> &'static str {
    ["日", "一", "二", "三", "四", "五", "六"][(w as usize) % 7]
}

fn weekday_en(w: u16) -> &'static str {
    ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][(w as usize) % 7]
}

fn temp_ink(temp: Value, base: Ink, warm: Ink, hot: Ink) -> Ink {
    match temp {
        Some(t) if t >= 85 => hot,
        Some(t) if t >= 75 => warm,
        Some(t) if t >= 68 => mix(base, warm, (t - 68) as f32 / 7.),
        _ => base,
    }
}

#[allow(clippy::too_many_arguments)]
fn shadow_text(
    b: &mut Canvas,
    s: &str,
    x: i32,
    y: i32,
    size: i32,
    face: &'static str,
    weight: i32,
    c: Ink,
    align: i32,
    shadow_a: u32,
) -> i32 {
    b.text_alpha(s, x, y + 1, size, face, weight, 0x04080c, align, shadow_a);
    b.text(s, x, y, size, face, weight, c, align)
}

#[allow(clippy::too_many_arguments)]
fn film_rule_bar(b: &mut Canvas, x: f32, y: f32, w: f32, ratio: f32, c0: Ink, c1: Ink) {
    gfx::fill_rounded_alpha(b, x, y, w, 1., 0., 0xffffff, 36);
    let f = ratio.clamp(0., 1.);
    if f <= 0.004 {
        return;
    }
    let fw = (w * f).max(2.);
    if let Some(bar) = gfx::rounded_path(x, y - 1., fw, 2.5, 0.5) {
        gfx::fill_path_grad(b, &bar, (x, y), (x + w, y), c0, 242, c1, 242);
    }
    // Crisp vertical optical needle tick at current reading position.
    let cx = x + fw;
    gfx::fill_rounded_alpha(b, cx - 0.5, y - 4., 1., 9., 0., 0xffffff, 222);
}

#[allow(clippy::too_many_arguments)]
fn segmented_bar(
    b: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ratio: f32,
    c_mid: Ink,
    c_hi: Ink,
    tip: Ink,
) {
    const N: usize = 30;
    let gap = 2.;
    let sw = ((w - gap * (N - 1) as f32) / N as f32).max(2.);
    let active = (ratio.clamp(0., 1.) * N as f32).round() as usize;
    for i in 0..N {
        let bx = x + i as f32 * (sw + gap);
        let (col, alpha) = if active > 0 && i + 1 == active {
            (tip, 250)
        } else if i < active {
            (mix(c_mid, c_hi, i as f32 / (N - 1) as f32), 235)
        } else {
            (0xffffff, 28)
        };
        gfx::fill_rounded_alpha(b, bx, y, sw, h, 0.5, col, alpha);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_trace(
    b: &mut Canvas,
    x0: f32,
    base: f32,
    w: f32,
    h: f32,
    data: &[Value; SAMPLES],
    col: Ink,
    fill_a: u8,
    stepped: bool,
    t: f32,
) {
    let step = w / (SAMPLES - 2) as f32;
    let mut pts = [(0f32, 0f32); SAMPLES];
    let mut n = 0usize;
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
        } else if i == SAMPLES - 1 {
            if let Some(prev) = data[i - 1] {
                vv = prev as f32 * (1. - t) + vv * t;
            }
            px = x0 + w;
        }
        if px < x0 || px > x0 + w + 0.1 {
            continue;
        }
        pts[n] = (px, base - h * (vv / 100.).clamp(0.02, 0.98));
        n += 1;
    }
    if n < 2 {
        return;
    }
    let mut line = PathBuilder::new();
    line.move_to(pts[0].0, pts[0].1);
    for pair in pts[..n].windows(2) {
        if stepped {
            line.line_to(pair[1].0, pair[0].1);
            line.line_to(pair[1].0, pair[1].1);
        } else {
            let mid = (pair[0].0 + pair[1].0) * 0.5;
            line.cubic_to(mid, pair[0].1, mid, pair[1].1, pair[1].0, pair[1].1);
        }
    }
    let mut fill = line.clone();
    fill.line_to(pts[n - 1].0, base);
    fill.line_to(pts[0].0, base);
    fill.close();
    let [r, g, bl] = rgb(col);
    if let Some(shader) = LinearGradient::new(
        Point::from_xy(0., base - h),
        Point::from_xy(0., base),
        vec![
            GradientStop::new(0., Color::from_rgba8(r, g, bl, fill_a)),
            GradientStop::new(1., Color::from_rgba8(r, g, bl, 3)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) && let Some(area) = fill.finish()
    {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        b.0.fill_path(
            &area,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    if let Some(path) = line.finish() {
        if !stepped {
            gfx::stroke_path_alpha(b, &path, 5., col, 24);
        }
        gfx::stroke_path_alpha(b, &path, 1.8, col, 228);
    }
    let (lx, ly) = pts[n - 1];
    if stepped {
        b.light(lx, ly, col, 0.48);
    } else {
        b.disk(lx, ly, 2.4, col);
    }
}

fn gpu_fan_compact(s: Stats) -> String {
    match (s.rpm, s.fan) {
        (Some(r), Some(f)) => format!("{r} RPM · {f}%"),
        (Some(r), None) => format!("{r} RPM"),
        (None, Some(f)) => format!("FAN {f}%"),
        (None, None) => "–".into(),
    }
}

pub fn draw(b: &mut Canvas, id: usize, s: Stats, t: Time, m: Motion, history: &History) {
    if id == YINYI {
        draw_yinyi(b, s, t, m, history, false);
    } else {
        draw_muni(b, s, t, m, history);
    }
}

pub fn draw_live(
    b: &mut Canvas,
    id: usize,
    s: Stats,
    t: Time,
    m: Motion,
    history: &History,
    animated: bool,
) {
    if id == YINYI {
        draw_yinyi(b, s, t, m, history, animated);
    } else {
        draw_muni(b, s, t, m, history);
    }
}

const ICE: Ink = 0x93e1f1;
const PEACH: Ink = 0xffbc97;
const PEARL: Ink = 0xfff9f2;
const MIST: Ink = 0xd5dae5;
const WING_W: i32 = 248;
const LEFT: i32 = 34;
const RIGHT: i32 = 960 - LEFT - WING_W;

// Both sides have the same baselines. A trace belongs to a single sensor, even at idle.
fn draw_muni_side(b: &mut Canvas, gpu: bool, s: Stats, m: Motion, history: &History) {
    let (x, title, model, col, from, to, temp, mhz, watts) = if gpu {
        (
            RIGHT,
            "GPU",
            crate::stats::gpu_model(),
            PEACH,
            m.from.gpu,
            m.to.gpu,
            s.temp,
            s.core,
            s.power,
        )
    } else {
        (
            LEFT,
            "CPU",
            crate::stats::cpu_model(),
            ICE,
            m.from.cpu,
            m.to.cpu,
            s.cpu_temp,
            s.cpu_mhz,
            s.cpu_w,
        )
    };
    let end = x + WING_W;
    shadow_text(b, title, x, 42, 20, DIN, 600, col, -1, 145);
    for dx in 0..44 {
        blend_px(b, x + 55 + dx, 42, col, 132 - 3 * dx as u8);
    }
    if model != title {
        let size = if model.chars().count() > 14 { 14 } else { 16 };
        shadow_text(b, model, end, 42, size, DIN, 400, MIST, 1, 155);
    }

    let w = b.rolling_w(m, from, to, x - 2, 102, 69, UI_LIGHT, 300, PEARL, -1);
    if to.is_some() {
        b.text("%", x + w + 3, 118, 24, DIN, 400, col, -1);
    }
    let show_main_frequency = temp.is_none() && mhz.is_some();
    let freq = |n: u32| format!("{:.2}", n as f64 / 1000.);
    if let Some(n) = temp {
        let c = temp_ink(temp, col, 0xffb272, 0xff796e);
        shadow_text(b, &n.to_string(), end - 23, 110, 39, DIN, 400, c, 1, 152);
        shadow_text(b, "°C", end, 103, 19, DIN, 400, c, 1, 152);
    } else if let Some(n) = mhz {
        shadow_text(b, &freq(n), end - 33, 112, 33, DIN, 400, col, 1, 152);
        shadow_text(b, "GHz", end, 117, 15, DIN, 400, col, 1, 152);
    }

    draw_trace(
        b,
        x as f32,
        184.,
        WING_W as f32,
        43.,
        history.series(usize::from(gpu)),
        col,
        80,
        false,
        m.t,
    );
    let rpm = if gpu { s.rpm } else { s.cooling.cpu_fan };
    let detail = |b: &mut Canvas, text: &str, at, y, align| {
        let (size, ink) = if y == 210 { (16, PEARL) } else { (14, MIST) };
        shadow_text(b, text, at, y, size, DIN, 400, ink, align, 160);
    };
    let cores = [("P", s.p_load, s.p_mhz), ("E", s.e_load, s.e_mhz)];
    if !gpu && show_main_frequency && watts.is_none() && rpm.is_none() {
        for ((label, load, speed), y) in cores.into_iter().zip([210, 235]) {
            if load.is_some() || speed.is_some() {
                shadow_text(
                    b,
                    &format!("{label}-CORE"),
                    x,
                    y,
                    14,
                    DIN,
                    400,
                    MIST,
                    -1,
                    155,
                );
                shadow_text(
                    b,
                    &fmt_val(speed, " MHz"),
                    x + 120,
                    y,
                    15,
                    DIN,
                    400,
                    PEARL,
                    0,
                    155,
                );
                shadow_text(b, &fmt_val(load, "%"), end, y, 15, DIN, 400, PEARL, 1, 155);
            }
        }
    } else {
        if let Some(n) = mhz.filter(|_| !show_main_frequency) {
            detail(b, &format!("{} GHz", freq(n)), x, 210, -1);
        }
        if watts.is_some() {
            let (at, align) = if show_main_frequency {
                (x, -1)
            } else {
                (x + 118, 0)
            };
            detail(b, &fmt_val(watts, " W"), at, 210, align);
        }
        if rpm.is_some() {
            detail(b, &fmt_val(rpm, " RPM"), end, 210, 1);
        }
        if gpu {
            if s.mem_busy.is_some() || s.mem_clock.is_some() {
                detail(
                    b,
                    &format!(
                        "MEM   {}   ·   {}",
                        fmt_val(s.mem_busy, "%"),
                        fmt_val(s.mem_clock, " MHz")
                    ),
                    x,
                    235,
                    -1,
                );
            }
            if s.fan.is_some() {
                detail(b, &format!("FAN   {}", fmt_val(s.fan, "%")), end, 235, 1);
            }
        } else {
            for ((label, load, speed), at, align) in [(cores[0], x, -1), (cores[1], end, 1)] {
                if load.is_some() || speed.is_some() {
                    let clock = speed.map_or_else(|| "–".into(), |n| format!("{} GHz", freq(n)));
                    detail(
                        b,
                        &format!("{label}  {}   {clock}", fmt_val(load, "%")),
                        at,
                        235,
                        align,
                    );
                }
            }
        }
    }

    let (name, used, total, pct, ratio, shade) = if gpu {
        (
            "VRAM",
            s.vram_used,
            s.vram_total,
            s.vram,
            m.blend(m.from.vram, m.to.vram),
            0xff8fa0,
        )
    } else {
        (
            "RAM",
            s.ram_used,
            s.ram_total,
            s.ram,
            m.blend(m.from.ram, m.to.ram),
            0xa0acfa,
        )
    };
    shadow_text(b, name, x, 290, 16, DIN, 600, col, -1, 160);
    shadow_text(
        b,
        &fmt_gb(used, total),
        x + 116,
        290,
        15,
        DIN,
        400,
        MIST,
        0,
        160,
    );
    shadow_text(b, &fmt_val(pct, "%"), end, 289, 24, DIN, 400, PEARL, 1, 160);
    film_rule_bar(b, x as f32, 316., WING_W as f32, ratio / 100., col, shade);
}

fn muni_rate(v: Value) -> String {
    if let Some(n) = v.filter(|n| *n >= 1048576) {
        format!("{:.1} G/s", n as f64 / 1048576.)
    } else {
        fmt_rate(v)
    }
}

fn draw_muni(b: &mut Canvas, s: Stats, t: Time, m: Motion, history: &History) {
    for gpu in [false, true] {
        draw_muni_side(b, gpu, s, m, history);
    }
    let date = format!(
        "{:02} 月 {:02} 日     星期{}",
        t.month,
        t.day,
        weekday_cn(t.weekday)
    );
    shadow_text(b, &date, 480, 62, 17, SERIF_SC_LIGHT, 400, PEARL, 0, 165);
    // Separate the two pairs to keep the luminous colon fixed at the optical centre.
    for (cx, n) in [(409, t.hour), (551, t.minute)] {
        shadow_text(
            b,
            &format!("{n:02}"),
            cx,
            141,
            100,
            SERIF_SC_LIGHT,
            300,
            PEARL,
            0,
            165,
        );
    }
    for y in [126., 156.] {
        b.disk(480., y, 3.8, 0xf9e4e0);
    }
    let cursor = second_x(t.second);
    b.light(cursor as f32 + 0.5, 217.5, 0xffc0ec, 0.47);
    b.rect(cursor, 212, 1, 11, PEARL);
    let seconds = format!("{:02}", t.second);
    b.text_italic_alpha(&seconds, 480, 217, 20, SERIF, 400, 0xf6e5ff, 0, 250);
    for (x, label, value, y) in [
        (358, "↓", s.rx, 290),
        (498, "↑", s.tx, 290),
        (358, "读", s.disk_read, 316),
        (498, "写", s.disk_write, 316),
    ] {
        let net = y == 290;
        shadow_text(
            b,
            label,
            x,
            y,
            if net { 17 } else { 13 },
            UI,
            400,
            if x < 480 { ICE } else { PEACH },
            -1,
            170,
        );
        shadow_text(
            b,
            &muni_rate(value),
            x + 100,
            y,
            if net { 16 } else { 14 },
            DIN,
            400,
            if net { PEARL } else { MIST },
            1,
            170,
        );
    }
}

fn thermal_state(s: Stats) -> (&'static str, Ink) {
    let peak = [s.cpu_temp, s.temp].into_iter().flatten().max();
    match peak {
        None => ("STANDBY", 0x9aa8ae),
        Some(t) if t >= 85 => ("THERMAL", 0xda5e48),
        Some(t) if t >= 75 => ("WARM", 0xf29a4a),
        Some(_) => ("NOMINAL", 0x67d0de),
    }
}

fn draw_yinyi(b: &mut Canvas, s: Stats, t: Time, m: Motion, history: &History, animated: bool) {
    const BONE: Ink = 0xf4efe6;
    const CYAN: Ink = 0x67d0de;
    const CYAN_DIM: Ink = 0x3a808e;
    const AMBER: Ink = 0xf29a4a;
    const AMBER_DIM: Ink = 0x9e5c2a;
    const CORAL: Ink = 0xda5e48;
    const SUB: Ink = 0xbcc8cc;
    const DIM: Ink = 0x8e9ca2;
    const DIM_R: Ink = 0xa29486;

    // Left 01 // CPU
    b.rect(29, 28, 3, 12, CYAN);
    shadow_text(b, "01 // CPU", 39, 34, 11, MONO, 700, CYAN, -1, 145);
    shadow_text(
        b,
        crate::stats::cpu_model(),
        292,
        34,
        11,
        MONO,
        400,
        SUB,
        1,
        155,
    );

    let cw = b.rolling_w(
        m,
        m.from.cpu,
        m.to.cpu,
        29,
        96,
        62,
        DISPLAY_COND,
        400,
        BONE,
        -1,
    );
    shadow_text(b, "%", 34 + cw, 112, 18, DIN, 400, CYAN, -1, 145);
    let ct_col = temp_ink(s.cpu_temp, CYAN, AMBER, CORAL);
    shadow_text(
        b,
        &fmt_val(s.cpu_temp, "°"),
        292,
        86,
        34,
        DIN,
        400,
        ct_col,
        1,
        150,
    );
    shadow_text(
        b,
        &format!("PWR  {}", fmt_val(s.cpu_w, " W")),
        292,
        114,
        11,
        MONO,
        400,
        DIM,
        1,
        145,
    );

    segmented_bar(
        b,
        29.,
        132.,
        263.,
        7.,
        m.blend(m.from.cpu, m.to.cpu) / 100.,
        CYAN_DIM,
        CYAN,
        BONE,
    );
    shadow_text(
        b,
        &format!("CLK  {}", fmt_val(s.cpu_mhz, " MHz")),
        29,
        154,
        11,
        MONO,
        400,
        SUB,
        -1,
        145,
    );
    shadow_text(
        b,
        &format!("FAN  {}", s.cooling.cpu_rpm()),
        292,
        154,
        11,
        MONO,
        400,
        DIM,
        1,
        145,
    );
    shadow_text(
        b,
        &format!("P  {} · {}", fmt_val(s.p_load, "%"), fmt_val(s.p_mhz, "M")),
        29,
        171,
        11,
        MONO,
        400,
        DIM,
        -1,
        145,
    );
    shadow_text(
        b,
        &format!("E  {} · {}", fmt_val(s.e_load, "%"), fmt_val(s.e_mhz, "M")),
        292,
        171,
        11,
        MONO,
        400,
        DIM,
        1,
        145,
    );

    // Left 02 // GPU
    b.rect(29, 200, 3, 12, AMBER);
    shadow_text(b, "02 // GPU", 39, 206, 11, MONO, 700, AMBER, -1, 145);
    shadow_text(
        b,
        crate::stats::gpu_model(),
        292,
        206,
        11,
        MONO,
        400,
        SUB,
        1,
        145,
    );

    let gw = b.rolling_w(
        m,
        m.from.gpu,
        m.to.gpu,
        29,
        266,
        62,
        DISPLAY_COND,
        400,
        BONE,
        -1,
    );
    shadow_text(b, "%", 34 + gw, 282, 18, DIN, 400, AMBER, -1, 145);
    let gt_col = temp_ink(s.temp, AMBER, 0xf2823a, CORAL);
    shadow_text(
        b,
        &fmt_val(s.temp, "°"),
        292,
        256,
        34,
        DIN,
        400,
        gt_col,
        1,
        150,
    );
    shadow_text(
        b,
        &format!("PWR  {}", fmt_val(s.power, " W")),
        292,
        284,
        11,
        MONO,
        400,
        DIM,
        1,
        145,
    );

    segmented_bar(
        b,
        29.,
        300.,
        263.,
        7.,
        m.blend(m.from.gpu, m.to.gpu) / 100.,
        AMBER_DIM,
        AMBER,
        BONE,
    );
    shadow_text(
        b,
        &format!("CLK  {}", fmt_val(s.core, " MHz")),
        29,
        320,
        11,
        MONO,
        400,
        SUB,
        -1,
        145,
    );
    shadow_text(b, &gpu_fan_compact(s), 292, 320, 11, MONO, 400, DIM, 1, 145);
    shadow_text(
        b,
        &format!(
            "MEM  {} · {}",
            fmt_val(s.mem_busy, "%"),
            fmt_val(s.mem_clock, "M")
        ),
        29,
        336,
        11,
        MONO,
        400,
        DIM,
        -1,
        145,
    );

    // Center lower floating stepped oscilloscope
    draw_trace(
        b,
        338.,
        322.,
        276.,
        52.,
        history.series(1),
        AMBER,
        34,
        true,
        m.t,
    );
    draw_trace(
        b,
        338.,
        322.,
        276.,
        52.,
        history.series(0),
        CYAN,
        38,
        true,
        m.t,
    );
    shadow_text(b, "TELEMETRY // 32S", 344, 260, 11, MONO, 400, SUB, -1, 110);
    b.rect(534, 257, 6, 6, CYAN);
    shadow_text(b, "CPU", 545, 260, 11, MONO, 400, SUB, -1, 110);
    b.rect(578, 257, 6, 6, AMBER);
    shadow_text(b, "GPU", 589, 260, 11, MONO, 400, SUB, -1, 110);
    shadow_text(
        b,
        if animated {
            "RAIN LOOP · 25.0 FPS"
        } else {
            "RAIN GLASS · STILL"
        },
        338,
        336,
        11,
        MONO,
        400,
        0xa2b2b8,
        -1,
        105,
    );
    let (status_label, status_col) = thermal_state(s);
    shadow_text(b, status_label, 614, 336, 11, MONO, 700, status_col, 1, 105);

    // Right 03 // Date, Hero Clock, MEM, IO
    b.rect(662, 28, 3, 12, CORAL);
    shadow_text(
        b,
        &format!("03 // {:02}.{:02}", t.month, t.day),
        672,
        34,
        11,
        MONO,
        700,
        AMBER,
        -1,
        140,
    );
    shadow_text(
        b,
        &format!("{} · LOCAL", weekday_en(t.weekday)),
        930,
        34,
        11,
        MONO,
        400,
        DIM_R,
        1,
        140,
    );
    let tw = shadow_text(
        b,
        &t.clock(),
        660,
        108,
        84,
        DISPLAY_COND,
        300,
        BONE,
        -1,
        160,
    );
    shadow_text(
        b,
        &format!("[:{:02}]", t.second),
        669 + tw,
        80,
        22,
        DIN,
        600,
        AMBER,
        -1,
        125,
    );
    shadow_text(
        b,
        &format!("星期{}", weekday_cn(t.weekday)),
        930,
        142,
        12,
        UI,
        400,
        DIM_R,
        1,
        115,
    );

    shadow_text(b, "RAM", 662, 190, 11, MONO, 700, CYAN, -1, 135);
    shadow_text(
        b,
        &fmt_gb(s.ram_used, s.ram_total),
        852,
        190,
        11,
        MONO,
        400,
        DIM_R,
        1,
        135,
    );
    shadow_text(
        b,
        &fmt_val(s.ram, "%"),
        930,
        190,
        20,
        DIN,
        500,
        BONE,
        1,
        135,
    );
    segmented_bar(
        b,
        662.,
        204.,
        268.,
        6.,
        m.blend(m.from.ram, m.to.ram) / 100.,
        CYAN_DIM,
        CYAN,
        BONE,
    );

    shadow_text(b, "VRAM", 662, 236, 11, MONO, 700, AMBER, -1, 135);
    shadow_text(
        b,
        &fmt_gb(s.vram_used, s.vram_total),
        852,
        236,
        11,
        MONO,
        400,
        DIM_R,
        1,
        135,
    );
    shadow_text(
        b,
        &fmt_val(s.vram, "%"),
        930,
        236,
        20,
        DIN,
        500,
        BONE,
        1,
        135,
    );
    segmented_bar(
        b,
        662.,
        250.,
        268.,
        6.,
        m.blend(m.from.vram, m.to.vram) / 100.,
        AMBER_DIM,
        AMBER,
        BONE,
    );

    shadow_text(b, "RX", 662, 306, 11, MONO, 700, CYAN, -1, 130);
    shadow_text(b, &fmt_rate(s.rx), 782, 306, 12, MONO, 400, SUB, 1, 130);
    shadow_text(b, "TX", 806, 306, 11, MONO, 700, AMBER, -1, 130);
    shadow_text(b, &fmt_rate(s.tx), 930, 306, 12, MONO, 400, SUB, 1, 130);

    shadow_text(b, "RD", 662, 328, 11, MONO, 700, DIM_R, -1, 130);
    shadow_text(
        b,
        &fmt_rate(s.disk_read),
        782,
        328,
        12,
        MONO,
        400,
        DIM_R,
        1,
        130,
    );
    shadow_text(b, "WR", 806, 328, 11, MONO, 700, DIM_R, -1, 130);
    shadow_text(
        b,
        &fmt_rate(s.disk_write),
        930,
        328,
        12,
        MONO,
        400,
        DIM_R,
        1,
        130,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn make_synthetic_pgc1() -> Vec<u8> {
        let img =
            image::RgbImage::from_pixel(FRAME_W as u32, FRAME_H as u32, image::Rgb([10, 20, 30]));
        let mut key_png = Vec::new();
        img.write_to(&mut Cursor::new(&mut key_png), image::ImageFormat::Png)
            .unwrap();
        let mut payload = Vec::new();
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&[0, 0, 0, 200, 100, 50]);
        let last = (PIXELS - 1) as u32;
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&[
            (last & 0xff) as u8,
            ((last >> 8) & 0xff) as u8,
            ((last >> 16) & 0xff) as u8,
            12,
            34,
            56,
        ]);
        let mut out = Vec::new();
        out.extend_from_slice(b"PGC1");
        out.extend_from_slice(&(FRAME_W as u16).to_le_bytes());
        out.extend_from_slice(&(FRAME_H as u16).to_le_bytes());
        out.extend_from_slice(&3u16.to_le_bytes());
        out.extend_from_slice(&(FPS as u16).to_le_bytes());
        out.extend_from_slice(&(key_png.len() as u32).to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&key_png);
        out.extend_from_slice(&payload);
        out
    }

    #[test]
    fn pgc1_rejects_corrupt_headers_and_out_of_bounds_pixels() {
        assert!(Player::from_bytes(b"NOPE0123456789012345").is_err());
        let mut bad = make_synthetic_pgc1();
        bad[4] = 0;
        assert!(Player::from_bytes(&bad).is_err());
        let mut bad_idx = make_synthetic_pgc1();
        let len = bad_idx.len();
        bad_idx[len - 6] = 0xff;
        bad_idx[len - 5] = 0xff;
        bad_idx[len - 4] = 0xff;
        assert!(Player::from_bytes(&bad_idx).is_err());
        let truncated = &make_synthetic_pgc1()[..HEADER_LEN + 2];
        assert!(Player::from_bytes(truncated).is_err());
    }

    #[test]
    fn pgc1_reconstructs_and_wraps_cleanly() {
        let data = make_synthetic_pgc1();
        let mut player = Player::from_bytes(&data).unwrap();
        let f0 = player.frame_at(0).bytes();
        assert_eq!(&f0[..4], &[10, 20, 30, 255]);
        let f1 = player.frame_at(1).bytes();
        assert_eq!(&f1[..4], &[200, 100, 50, 255]);
        let f2 = player.frame_at(2).bytes();
        assert_eq!(&f2[..4], &[200, 100, 50, 255]);
        assert_eq!(&f2[(PIXELS - 1) * 4..PIXELS * 4], &[12, 34, 56, 255]);
        let wrapped = player.frame_at(3).bytes();
        assert_eq!(&wrapped[..4], &[10, 20, 30, 255]);
        assert_eq!(&wrapped[(PIXELS - 1) * 4..PIXELS * 4], &[10, 20, 30, 255]);
    }

    #[test]
    fn near_drops_are_time_based_and_leave_the_clip_untouched() {
        let glass = Canvas::frame(0x384858);
        for id in [MUNI, YINYI] {
            let ov = overlay(id);
            let mut a = Canvas::frame(0);
            let mut b = Canvas::frame(0);
            composite(&mut a, &glass, &ov, 0.);
            composite(&mut b, &glass, &ov, 6.44);
            assert!(
                a.bytes() != b.bytes(),
                "near drops must not restart at clip wrap"
            );
            composite(&mut b, &glass, &ov, 0.);
            assert!(a.bytes() == b.bytes(), "seeking must not accumulate trails");
            composite(&mut a, &glass, &ov, 864000.);
            composite(&mut b, &glass, &ov, 864000.04);
            assert!(
                a.bytes() != b.bytes(),
                "long sessions still advance at 25 fps"
            );
            assert!(a.bytes().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        }
        assert!(glass.bytes() == Canvas::frame(0x384858).bytes());
    }

    #[test]
    fn muni_history_changes_only_its_own_graph() {
        let stats = Stats {
            cpu: Some(3),
            gpu: Some(3),
            ..Default::default()
        };
        let render = |h: &History| {
            let mut b = Canvas::frame(0);
            draw_muni(&mut b, stats, Time::default(), Motion::still(stats), h);
            b
        };
        let empty = render(&History::default());
        for (sample, x) in [
            (
                Stats {
                    cpu: Some(3),
                    ..Default::default()
                },
                LEFT,
            ),
            (
                Stats {
                    gpu: Some(3),
                    ..Default::default()
                },
                RIGHT,
            ),
        ] {
            let mut h = History::default();
            for _ in 0..SAMPLES {
                h.append(sample);
            }
            let b = render(&h);
            let mut changed = 0;
            for (i, (before, after)) in empty
                .bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.bytes().as_chunks::<4>().0)
                .enumerate()
            {
                if before != after {
                    assert!((x - 4..=x + WING_W + 4).contains(&((i % FRAME_W) as i32)));
                    assert!((137..=188).contains(&(i / FRAME_W)));
                    changed += 1;
                }
            }
            assert!(changed > WING_W as usize);
        }
    }

    #[test]
    fn seconds_skip_the_number_in_the_middle() {
        for second in 0..60 {
            assert!((second_x(second) - 480).abs() >= 26);
            assert_eq!(second_x(second) + second_x(59 - second), 960);
        }
    }

    #[test]
    fn both_rain_themes_render_opaque_and_differ() {
        let s = Stats {
            cpu: Some(42),
            gpu: Some(68),
            cpu_temp: Some(54),
            temp: Some(61),
            ram: Some(45),
            vram: Some(34),
            ..Default::default()
        };
        let t = Time {
            hour: 23,
            minute: 48,
            second: 9,
            month: 12,
            day: 31,
            weekday: 4,
        };
        let mut a = static_base(MUNI);
        let mut b = static_base(YINYI);
        draw(&mut a, MUNI, s, t, Motion::still(s), &History::default());
        draw(&mut b, YINYI, s, t, Motion::still(s), &History::default());
        assert!(a.bytes().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert!(b.bytes().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert!(a.bytes() != b.bytes());
    }
}
