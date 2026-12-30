use crate::canvas::Canvas;
use anyhow::{Context, Result, ensure};
use image::{
    ImageReader,
    imageops::{self, FilterType},
};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};
const LIMIT: u64 = 16_000_000;
pub fn load(path: &Path) -> Result<Arc<Canvas>> {
    let file = File::open(path).context("无法打开背景图片")?;
    ensure!(file.metadata()?.len() <= LIMIT, "单张图片不能超过 16 MB");
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT, "单张图片不能超过 16 MB");
    decode(&bytes)
}
fn decode(bytes: &[u8]) -> Result<Arc<Canvas>> {
    let mut r = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    r.limits(limits);
    let (w, h) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(
        w > 0 && h > 0 && w as u64 * h as u64 <= LIMIT,
        "图片尺寸无效"
    );
    let mut img = r.decode()?.into_rgba8();
    if w < h {
        img = imageops::rotate270(&img);
    }
    let (w, h) = img.dimensions();
    let (cw, ch) = if w * 3 > h * 8 {
        ((h * 8 / 3).max(1), h)
    } else {
        (w, (w * 3 / 8).max(1))
    };
    let crop = imageops::crop_imm(&img, (w - cw) / 2, (h - ch) / 2, cw, ch);
    let im = imageops::resize(&*crop, 960, 360, FilterType::Triangle);
    let mut b = Canvas::frame(0);
    for (p, v) in
        b.0.data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(im.pixels())
    {
        for i in 0..3 {
            p[i] = (v[i] as u16 * v[3] as u16 / 255) as u8;
        }
    }
    Ok(Arc::new(b))
}
