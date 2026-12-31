//! 统一使用不透明 RGBA。仅用内存 DC 栅格化系统字体，屏显和桌面共用绘制路径。
use std::{cell::RefCell, collections::HashMap, ptr::null_mut};
use tiny_skia::*;
use windows_sys::Win32::Graphics::Gdi as g;

pub const UI: &str = "Microsoft YaHei UI";
pub const UI_LIGHT: &str = "Segoe UI Light";
pub const NUM: &str = "Segoe UI";
pub const GEOM: &str = "Century Gothic";
pub const SERIF: &str = "Georgia";
pub const SERIF_SC: &str = "Noto Serif SC";
pub const SERIF_SC_LIGHT: &str = "Noto Serif SC Light";
pub const SERIF_SC_MED: &str = "Noto Serif SC Medium";
pub const DISPLAY_COND: &str = "Bahnschrift Light Condensed";
pub const DIN_LIGHT: &str = "Bahnschrift Light";
pub const DIN_SEMI: &str = "Bahnschrift SemiBold";
pub const SANS_MED: &str = "Noto Sans SC Medium";
pub const SIMSUN: &str = "SimSun";
pub const MONO: &str = "Consolas";
pub const DIN: &str = "Bahnschrift";
pub type Ink = u32;
pub fn rgb(c: Ink) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}
pub fn mix(a: Ink, b: Ink, f: f32) -> Ink {
    let [r, g, h] = rgb(a);
    let [x, y, z] = rgb(b);
    let m = |i: u8, j: u8| (i as f32 + (j as f32 - i as f32) * f.clamp(0., 1.)) as u32;
    (m(r, x) << 16) | (m(g, y) << 8) | m(h, z)
}
fn paint(c: Ink) -> Paint<'static> {
    let mut p = Paint::default();
    let [r, g, b] = rgb(c);
    p.set_color_rgba8(r, g, b, 255);
    p
}
pub struct Canvas(pub Pixmap);
impl Canvas {
    pub fn new(w: u32, h: u32, c: Ink) -> Self {
        let mut p = Pixmap::new(w, h).unwrap();
        let [r, g, b] = rgb(c);
        p.fill(Color::from_rgba8(r, g, b, 255));
        Self(p)
    }
    pub fn frame(c: Ink) -> Self {
        Self::new(960, 360, c)
    }
    /// 解码内置 960×360 静态主题底板（仅在切换主题构造 Renderer::base 时一次性调用）。
    pub fn from_embedded(bytes: &[u8], fallback: Ink) -> Self {
        let Ok(img) = image::load_from_memory(bytes) else {
            return Self::frame(fallback);
        };
        let rgba = img.to_rgba8();
        if rgba.width() == 960 && rgba.height() == 360 {
            let mut b = Self::frame(fallback);
            b.0.data_mut().copy_from_slice(rgba.as_raw());
            b
        } else {
            let resized =
                image::imageops::resize(&rgba, 960, 360, image::imageops::FilterType::CatmullRom);
            let mut b = Self::frame(fallback);
            b.0.data_mut().copy_from_slice(resized.as_raw());
            b
        }
    }
    /// 1-bit 非抗锯齿点阵文字渲染（专供高精像素主题中文日期使用，杜绝糊边）。
    #[allow(clippy::too_many_arguments)]
    pub fn text_pixel(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        size: i32,
        face: &'static str,
        c: Ink,
        align: i32,
    ) -> i32 {
        if s.is_empty() || size <= 0 {
            return 0;
        }
        PX_CACHE.with_borrow_mut(|cache| {
            if cache.len() > 160 {
                cache.clear();
            }
            let key = (s.to_owned(), face, size, 0i32, false);
            let m = cache.entry(key).or_insert_with(|| px_mask(s, face, size));
            let x = x - m.w * (align + 1) / 2;
            let y = y - m.h / 2;
            let w = self.0.width() as i32;
            let h = self.0.height() as i32;
            let data = self.0.data_mut();
            let color = rgb(c);
            for j in 0.max(-y)..m.h.min(h - y) {
                let start = 0.max(-x);
                let end = m.w.min(w - x);
                if start >= end {
                    continue;
                }
                let dst = ((y + j) * w + x + start) as usize * 4;
                let off = (j * m.w + start) as usize;
                for (i, &a) in m.p[off..off + (end - start) as usize].iter().enumerate() {
                    if a >= 128 {
                        data[dst + i * 4..dst + i * 4 + 3].copy_from_slice(&color);
                    }
                }
            }
            m.w
        })
    }
    pub fn bytes(&self) -> &[u8] {
        self.0.data()
    }
    /// 将离屏画布 `src` 从 `src_y` 起的 `view_h` 行 1:1 无缩放拷贝到目标 `(dst_x, dst_y)`，用于瀑布流视口严格裁剪。
    pub fn copy_slice(&mut self, dst_x: i32, dst_y: i32, src: &Canvas, src_y: i32, view_h: i32) {
        let dw = self.0.width() as i32;
        let dh = self.0.height() as i32;
        let sw = src.0.width() as i32;
        let sh = src.0.height() as i32;
        let copy_w = sw.min(dw - dst_x);
        if copy_w <= 0 || view_h <= 0 || dst_x < 0 {
            return;
        }
        let sdata = src.bytes();
        let ddata = self.0.data_mut();
        for row in 0..view_h {
            let sy = src_y + row;
            let dy = dst_y + row;
            if sy < 0 || sy >= sh || dy < 0 || dy >= dh {
                continue;
            }
            let soff = (sy * sw) as usize * 4;
            let doff = (dy * dw + dst_x) as usize * 4;
            let len = copy_w as usize * 4;
            ddata[doff..doff + len].copy_from_slice(&sdata[soff..soff + len]);
        }
    }
    pub fn save(&self, path: impl AsRef<std::path::Path>) -> anyhow::Result<()> {
        image::save_buffer(
            path,
            self.bytes(),
            self.0.width(),
            self.0.height(),
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(())
    }
    pub fn blit(&mut self, x: i32, y: i32, w: u32, h: u32, src: &Canvas) {
        let t = Transform::from_scale(
            w as f32 / src.0.width() as f32,
            h as f32 / src.0.height() as f32,
        )
        .post_translate(x as f32, y as f32);
        let p = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        self.0.draw_pixmap(0, 0, src.0.as_ref(), &p, t, None);
    }
    pub fn fill(&mut self, p: PathBuilder, c: Ink) {
        if let Some(path) = p.finish() {
            self.0.fill_path(
                &path,
                &paint(c),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    pub fn outline(&mut self, p: PathBuilder, w: f32, c: Ink) {
        if let Some(path) = p.finish() {
            self.0.stroke_path(
                &path,
                &paint(c),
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
    }
    pub fn line(&mut self, x: f32, y: f32, u: f32, v: f32, w: f32, c: Ink) {
        let mut p = PathBuilder::new();
        p.move_to(x, y);
        p.line_to(u, v);
        self.outline(p, w, c)
    }
    pub fn disk(&mut self, x: f32, y: f32, r: f32, c: Ink) {
        let mut p = PathBuilder::new();
        p.push_circle(x, y, r);
        self.fill(p, c)
    }
    /// Subpixel light with a tight white centre and a coloured halo, composited on the
    /// actual layer underneath. This also works on images with a nonuniform background.
    pub fn light(&mut self, x: f32, y: f32, c: Ink, scale: f32) {
        let r = (17. * scale).ceil() as i32;
        let (w, h) = (self.0.width() as i32, self.0.height() as i32);
        let data = self.0.data_mut();
        let tint = rgb(c);
        for j in (y as i32 - r).max(0)..(y as i32 + r + 1).min(h) {
            for i in (x as i32 - r).max(0)..(x as i32 + r + 1).min(w) {
                let dx = (i as f32 + 0.5 - x) / scale;
                let dy = (j as f32 + 0.5 - y) / scale;
                let d = dx * dx + dy * dy;
                if d > 289. {
                    continue;
                }
                let alpha = 0.54 * (1. - d / 289.).powi(4) + 0.46 * (1. - d / 60.).max(0.).powi(2);
                let off = ((j * w + i) * 4) as usize;
                for k in 0..3 {
                    let src = data[off + k] as f32;
                    data[off + k] = (src + (255. - src) * alpha * tint[k] as f32 / 255.) as u8;
                }
            }
        }
        self.disk(x, y, 4.6 * scale, mix(c, 0xffffff, 0.36));
        self.disk(x, y, 2.65 * scale, 0xffffff);
    }
    #[cfg(test)]
    pub fn meter(&mut self, x: i32, y: i32, w: i32, v: f32, c: Ink, track: Ink) {
        let (left, right, mid) = (x as f32 + 3., (x + w) as f32 - 3., y as f32 + 3.5);
        let end = left + (right - left) * v.clamp(0., 100.) / 100.;
        self.rounded(x, y, w, 7, 3, track);
        if end > left {
            self.line(left, mid, end, mid, 6., c);
        }
        self.light(end, mid, c, 1.);
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Ink) {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            self.0.fill_rect(r, &paint(c), Transform::identity(), None);
        }
    }
    pub fn rounded(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: Ink) {
        let (x, y, a, b, r) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32, r as f32);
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
        self.fill(p, c);
    }
    /// align: -1 左，0 中，1 右。y 是墨迹中心，数字使用等宽字形。
    #[allow(clippy::too_many_arguments)] // 文本、锚点、字号、字形和对齐。
    pub fn text(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        size: i32,
        face: &'static str,
        weight: i32,
        c: Ink,
        align: i32,
    ) -> i32 {
        self.ink(s, x, y, size, face, weight, false, c, align, 255, None)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text_alpha(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        size: i32,
        face: &'static str,
        weight: i32,
        c: Ink,
        align: i32,
        opacity: u32,
    ) -> i32 {
        self.ink(s, x, y, size, face, weight, false, c, align, opacity, None)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text_italic_alpha(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        size: i32,
        face: &'static str,
        weight: i32,
        c: Ink,
        align: i32,
        opacity: u32,
    ) -> i32 {
        self.ink(s, x, y, size, face, weight, true, c, align, opacity, None)
    }
    /// Small changes slide vertically through a fixed aperture. Larger changes count through
    /// the eased samples. Units and labels never move with the digits.
    #[allow(clippy::too_many_arguments)]
    pub fn rolling(
        &mut self,
        m: crate::motion::Motion,
        from: Option<u32>,
        to: Option<u32>,
        x: i32,
        y: i32,
        size: i32,
        face: &'static str,
        c: Ink,
        align: i32,
    ) -> i32 {
        self.rolling_w(m, from, to, x, y, size, face, 600, c, align)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn rolling_w(
        &mut self,
        m: crate::motion::Motion,
        from: Option<u32>,
        to: Option<u32>,
        x: i32,
        y: i32,
        size: i32,
        face: &'static str,
        weight: i32,
        c: Ink,
        align: i32,
    ) -> i32 {
        let Some(end) = to else {
            return self.text("–", x, y, size, face, weight, c, align);
        };
        if let Some(start) = from
            && m.t < 1.
            && start != end
            && start.abs_diff(end) <= 3
        {
            let delta = if start < end { -1. } else { 1. } * size as f32 * 0.48;
            let edge = (size as f32 * 0.41).ceil() as i32;
            let clip = Some((y - edge, y + edge + 1));
            let a = self.ink(
                &start.to_string(),
                x,
                y + (m.t * delta).round() as i32,
                size,
                face,
                weight,
                false,
                c,
                align,
                (255. * (1. - m.t)) as u32,
                clip,
            );
            let b = self.ink(
                &end.to_string(),
                x,
                y + ((m.t - 1.) * delta).round() as i32,
                size,
                face,
                weight,
                false,
                c,
                align,
                (255. * m.t) as u32,
                clip,
            );
            return (a as f32 + (b - a) as f32 * m.t).round() as i32;
        }
        self.text(
            &(m.blend(from, to).round() as u32).to_string(),
            x,
            y,
            size,
            face,
            weight,
            c,
            align,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn ink(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        size: i32,
        face: &'static str,
        weight: i32,
        italic: bool,
        c: Ink,
        align: i32,
        opacity: u32,
        clip: Option<(i32, i32)>,
    ) -> i32 {
        if s.is_empty() {
            return 0;
        }
        CACHE.with_borrow_mut(|cache| {
            if cache.len() > 320 {
                cache.clear();
            }
            let key = (s.to_owned(), face, size, weight, italic);
            let m = cache
                .entry(key)
                .or_insert_with(|| mask(s, face, size, weight, italic));
            let x = x - m.w * (align + 1) / 2;
            let y = y - m.h / 2;
            let w = self.0.width() as i32;
            let h = self.0.height() as i32;
            let data = self.0.data_mut();
            let color = rgb(c);
            let (top, bottom) = clip.unwrap_or((0, h));
            for j in 0.max(top.max(0) - y)..m.h.min(bottom.min(h) - y) {
                let start = 0.max(-x);
                let end = m.w.min(w - x);
                if start >= end {
                    continue;
                }
                let dst = ((y + j) * w + x + start) as usize * 4;
                let off = (j * m.w + start) as usize;
                for (i, &a) in m.p[off..off + (end - start) as usize].iter().enumerate() {
                    let a = if opacity == 255 {
                        a
                    } else {
                        (a as u32 * opacity / 255) as u8
                    };
                    if a == 0 {
                        continue;
                    }
                    let pixel = &mut data[dst + i * 4..dst + i * 4 + 3];
                    if a == 255 {
                        pixel.copy_from_slice(&color)
                    } else {
                        for k in 0..3 {
                            pixel[k] = ((pixel[k] as u32 * (255 - a as u32)
                                + color[k] as u32 * a as u32
                                + 127)
                                / 255) as u8;
                        }
                    }
                }
            }
            m.w
        })
    }
    /// 桌面端专用的真 1:1 物理像素 ClearType 次像素锐利渲染（按字体度量基线居中，不发糊、不跳行）。
    #[allow(clippy::too_many_arguments)]
    pub fn text_crisp(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        px_size: i32,
        face: &'static str,
        weight: i32,
        c: Ink,
        align: i32,
    ) -> i32 {
        if s.is_empty() || px_size <= 0 {
            return 0;
        }
        CT_CACHE.with_borrow_mut(|cache| {
            if cache.len() > 420 {
                cache.clear();
            }
            let key = (s.to_owned(), face, px_size, weight);
            let m = cache
                .entry(key)
                .or_insert_with(|| ct_mask(s, face, px_size, weight));
            let x = x - m.w * (align + 1) / 2;
            let y = y - m.center_y;
            let w = self.0.width() as i32;
            let h = self.0.height() as i32;
            let data = self.0.data_mut();
            let color = rgb(c);
            for j in 0.max(-y)..m.h.min(h - y) {
                let start = 0.max(-x);
                let end = m.w.min(w - x);
                if start >= end {
                    continue;
                }
                let dst = ((y + j) * w + x + start) as usize * 4;
                let off = (j * m.w + start) as usize * 3;
                let row = &m.rgb[off..off + (end - start) as usize * 3];
                for i in 0..(end - start) as usize {
                    let ar = row[i * 3] as u32;
                    let ag = row[i * 3 + 1] as u32;
                    let ab = row[i * 3 + 2] as u32;
                    if (ar | ag | ab) == 0 {
                        continue;
                    }
                    let px = &mut data[dst + i * 4..dst + i * 4 + 3];
                    px[0] = ((px[0] as u32 * (255 - ar) + color[0] as u32 * ar + 127) / 255) as u8;
                    px[1] = ((px[1] as u32 * (255 - ag) + color[1] as u32 * ag + 127) / 255) as u8;
                    px[2] = ((px[2] as u32 * (255 - ab) + color[2] as u32 * ab + 127) / 255) as u8;
                }
            }
            m.w
        })
    }
}
struct Mask {
    w: i32,
    h: i32,
    p: Vec<u8>,
}
struct CtMask {
    w: i32,
    h: i32,
    center_y: i32,
    rgb: Vec<u8>,
}
type Masks = HashMap<(String, &'static str, i32, i32, bool), Mask>;
type CtMasks = HashMap<(String, &'static str, i32, i32), CtMask>;
thread_local! {
    static CACHE: RefCell<Masks> = RefCell::new(HashMap::new());
    static CT_CACHE: RefCell<CtMasks> = RefCell::new(HashMap::new());
    static PX_CACHE: RefCell<Masks> = RefCell::new(HashMap::new());
}
pub fn clear_cache() {
    CACHE.with_borrow_mut(|m| m.clear());
    CT_CACHE.with_borrow_mut(|m| m.clear());
    PX_CACHE.with_borrow_mut(|m| m.clear());
}
fn px_mask(s: &str, face: &str, size: i32) -> Mask {
    let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
    let txt: Vec<u16> = s.encode_utf16().collect();
    unsafe {
        let dc = g::CreateCompatibleDC(null_mut());
        let font = g::CreateFontW(
            -size,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            g::DEFAULT_CHARSET as u32,
            0,
            0,
            g::NONANTIALIASED_QUALITY as u32,
            0,
            name.as_ptr(),
        );
        let old = g::SelectObject(dc, font);
        let mut sz = std::mem::zeroed();
        g::GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as i32, &mut sz);
        let (w, h) = (sz.cx.max(1) + 4, sz.cy.max(1) + 4);
        let mut info: g::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = g::BITMAPINFOHEADER {
            biSize: std::mem::size_of::<g::BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..std::mem::zeroed()
        };
        let mut ptr = null_mut();
        let bmp = g::CreateDIBSection(dc, &info, g::DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        let prev = g::SelectObject(dc, bmp);
        let mut m = Mask {
            w: 0,
            h: 0,
            p: vec![],
        };
        if !ptr.is_null() && !prev.is_null() {
            g::PatBlt(dc, 0, 0, w, h, g::BLACKNESS);
            g::SetBkMode(dc, g::TRANSPARENT as i32);
            g::SetTextColor(dc, 0xffffff);
            g::TextOutW(dc, 2, 2, txt.as_ptr(), txt.len() as i32);
            g::GdiFlush();
            let a = std::slice::from_raw_parts(ptr.cast::<u32>(), (w * h) as usize);
            let mut top = h;
            let mut bottom = 0;
            for (row, v) in a.chunks_exact(w as usize).enumerate() {
                if v.iter().any(|n| n & 255 != 0) {
                    top = top.min(row as i32);
                    bottom = row as i32 + 1;
                }
            }
            if bottom > top {
                m.w = sz.cx.max(1);
                m.h = bottom - top;
                m.p.reserve((m.w * m.h) as usize);
                for y in 0..m.h {
                    for x in 0..m.w {
                        let i = ((top + y) * w + 2 + x) as usize;
                        m.p.push((a[i] & 255) as u8);
                    }
                }
            }
        }
        g::SelectObject(dc, prev);
        g::SelectObject(dc, old);
        g::DeleteObject(bmp);
        g::DeleteObject(font);
        g::DeleteDC(dc);
        m
    }
}
fn ct_mask(s: &str, face: &str, px_size: i32, weight: i32) -> CtMask {
    let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
    let txt: Vec<u16> = s.encode_utf16().collect();
    unsafe {
        let dc = g::CreateCompatibleDC(null_mut());
        let font = g::CreateFontW(
            -px_size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            g::DEFAULT_CHARSET as u32,
            0,
            0,
            g::CLEARTYPE_QUALITY as u32,
            0,
            name.as_ptr(),
        );
        let old = g::SelectObject(dc, font);
        let mut tm: g::TEXTMETRICW = std::mem::zeroed();
        g::GetTextMetricsW(dc, &mut tm);
        let mut sz = std::mem::zeroed();
        g::GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as i32, &mut sz);
        let mut slots = vec![];
        if (face == DIN || face == NUM) && s.is_ascii() && s.bytes().any(|b| b.is_ascii_digit()) {
            let mut slot = std::mem::zeroed();
            g::GetTextExtentPoint32W(dc, &48, 1, &mut slot);
            let mut x = 0;
            for &ch in &txt {
                let mut glyph = std::mem::zeroed();
                g::GetTextExtentPoint32W(dc, &ch, 1, &mut glyph);
                let advance = if (48..=57).contains(&ch) {
                    slot.cx
                } else {
                    glyph.cx
                };
                slots.push(x + (advance - glyph.cx) / 2);
                x += advance;
            }
            sz.cx = x;
        }
        let pad_x = 2;
        let pad_y = 2;
        let w = (sz.cx + pad_x * 2).max(1);
        let h = (sz.cy + pad_y * 2).max(1);
        let mut info: g::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = g::BITMAPINFOHEADER {
            biSize: std::mem::size_of::<g::BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..std::mem::zeroed()
        };
        let mut ptr = null_mut();
        let bmp = g::CreateDIBSection(dc, &info, g::DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        let prev = g::SelectObject(dc, bmp);
        let mut m = CtMask {
            w: 0,
            h: 0,
            // 按光学字高（tmInternalLeading..tmAscent）的中点定位，整行所有字完全齐平
            center_y: pad_y + (tm.tmInternalLeading + tm.tmAscent) / 2,
            rgb: vec![],
        };
        if !ptr.is_null() && !prev.is_null() {
            g::PatBlt(dc, 0, 0, w, h, g::BLACKNESS);
            g::SetBkMode(dc, g::TRANSPARENT as i32);
            g::SetTextColor(dc, 0xffffff);
            if slots.is_empty() {
                g::TextOutW(dc, pad_x, pad_y, txt.as_ptr(), txt.len() as i32);
            } else {
                for (x, ch) in slots.iter().zip(&txt) {
                    g::TextOutW(dc, pad_x + x, pad_y, ch, 1);
                }
            }
            g::GdiFlush();
            let a = std::slice::from_raw_parts(ptr.cast::<u32>(), (w * h) as usize);
            m.w = w;
            m.h = h;
            m.rgb.reserve((w * h * 3) as usize);
            for &px in a {
                m.rgb.push(((px >> 16) & 255) as u8);
                m.rgb.push(((px >> 8) & 255) as u8);
                m.rgb.push((px & 255) as u8);
            }
        }
        g::SelectObject(dc, prev);
        g::SelectObject(dc, old);
        g::DeleteObject(bmp);
        g::DeleteObject(font);
        g::DeleteDC(dc);
        m
    }
}
fn mask(s: &str, face: &str, size: i32, weight: i32, italic: bool) -> Mask {
    let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
    let txt: Vec<u16> = s.encode_utf16().collect();
    // 内存 DIB 只在 GdiFlush 后读取，并在销毁 DC 前恢复原对象。
    unsafe {
        let dc = g::CreateCompatibleDC(null_mut());
        let font = g::CreateFontW(
            -2 * size,
            0,
            0,
            0,
            weight,
            u32::from(italic),
            0,
            0,
            g::DEFAULT_CHARSET as u32,
            0,
            0,
            g::ANTIALIASED_QUALITY as u32,
            0,
            name.as_ptr(),
        );
        let old = g::SelectObject(dc, font);
        let mut sz = std::mem::zeroed();
        g::GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as i32, &mut sz);
        // 数字各自居中到固定宽度，11:11 和 00:00 的冒号保持在同一位置。
        let mut slots = vec![];
        if (face == DIN || face == NUM) && s.is_ascii() && s.bytes().any(|b| b.is_ascii_digit()) {
            let mut slot = std::mem::zeroed();
            g::GetTextExtentPoint32W(dc, &48, 1, &mut slot);
            let mut x = 0;
            for &ch in &txt {
                let mut glyph = std::mem::zeroed();
                g::GetTextExtentPoint32W(dc, &ch, 1, &mut glyph);
                let advance = if (48..=57).contains(&ch) {
                    slot.cx
                } else {
                    glyph.cx
                };
                slots.push(x + (advance - glyph.cx) / 2);
                x += advance;
            }
            sz.cx = x;
        }
        let (w, h) = (sz.cx + 10, sz.cy + 10);
        let mut info: g::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = g::BITMAPINFOHEADER {
            biSize: std::mem::size_of::<g::BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..std::mem::zeroed()
        };
        let mut ptr = null_mut();
        let bmp = g::CreateDIBSection(dc, &info, g::DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        let prev = g::SelectObject(dc, bmp);
        let mut m = Mask {
            w: 0,
            h: 0,
            p: vec![],
        };
        if !ptr.is_null() && !prev.is_null() {
            g::PatBlt(dc, 0, 0, w, h, g::BLACKNESS);
            g::SetBkMode(dc, g::TRANSPARENT as i32);
            g::SetTextColor(dc, 0xffffff);
            if slots.is_empty() {
                g::TextOutW(dc, 4, 4, txt.as_ptr(), txt.len() as i32);
            } else {
                for (x, ch) in slots.iter().zip(&txt) {
                    g::TextOutW(dc, 4 + x, 4, ch, 1);
                }
            }
            g::GdiFlush();
            let a = std::slice::from_raw_parts(ptr.cast::<u32>(), (w * h) as usize);
            let mut top = h;
            let mut bottom = 0;
            for (row, v) in a.chunks_exact(w as usize).enumerate() {
                if v.iter().any(|n| n & 255 != 0) {
                    top = top.min(row as i32);
                    bottom = row as i32 + 1;
                }
            }
            if bottom > top {
                m.w = (sz.cx + 1) / 2;
                m.h = (bottom - top + 1) / 2;
                m.p.reserve((m.w * m.h) as usize);
                for y in 0..m.h {
                    for x in 0..m.w {
                        let i = ((top + y * 2) * w + 4 + x * 2) as usize;
                        let j = i + w as usize;
                        m.p.push(
                            (((a[i] & 255)
                                + (a[i + 1] & 255)
                                + (a[j] & 255)
                                + (a[j + 1] & 255)
                                + 2)
                                / 4) as u8,
                        );
                    }
                }
            }
        }
        g::SelectObject(dc, prev);
        g::SelectObject(dc, old);
        g::DeleteObject(bmp);
        g::DeleteObject(font);
        g::DeleteDC(dc);
        m
    }
}
