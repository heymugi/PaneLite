//! Compact, silent cache for the overview background. The main process never loads the decoder.
use crate::{canvas::Canvas, clip_format::*};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::Command,
    sync::Arc,
};
pub struct Clip {
    bytes: Vec<u8>,
}
pub fn is_mp4(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
}
impl Clip {
    fn from_bytes(mut bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            (2 * FRAME..=FRAME * MAX_FRAMES).contains(&bytes.len())
                && bytes.len().is_multiple_of(FRAME),
            "背景视频缓存不完整，请重新导入"
        );
        bytes.shrink_to_fit();
        Ok(Self { bytes })
    }
    pub fn decode(path: &Path) -> Result<Self> {
        ensure!(is_mp4(path) && path.is_file(), "请选本地 MP4");
        let exe = std::env::current_exe()?.with_file_name("PaneLite-Video.exe");
        let output = Command::new(exe)
            .arg(path)
            .creation_flags(0x08000000)
            .output()
            .context("无法启动 PaneLite-Video.exe")?;
        ensure!(
            output.status.success(),
            "视频导入失败 · {}",
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .next()
                .unwrap_or("请检查 Windows 媒体组件")
        );
        Self::from_bytes(output.stdout)
    }
    pub fn store(&self, path: &Path) -> Result<()> {
        let dir = crate::resident::home()?;
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("touch-beta.rgb.new");
        let mut f = fs::File::create(&tmp)?;
        let key = path.to_string_lossy();
        f.write_all(&(key.len() as u32).to_le_bytes())?;
        f.write_all(key.as_bytes())?;
        f.write_all(&self.bytes)?;
        drop(f);
        fs::rename(tmp, dir.join("touch-beta.rgb"))?;
        Ok(())
    }
    pub fn restore(path: &Path) -> Result<Self> {
        let mut f = fs::File::open(crate::resident::home()?.join("touch-beta.rgb"))
            .context("请重新导入背景视频")?;
        let mut n = [0; 4];
        f.read_exact(&mut n)?;
        let key = path.to_string_lossy();
        ensure!(
            u32::from_le_bytes(n) as usize == key.len(),
            "视频缓存不匹配，请重新导入"
        );
        let mut name = vec![0; key.len()];
        f.read_exact(&mut name)?;
        ensure!(name == key.as_bytes(), "视频已变更，请重新导入");
        let mut bytes = Vec::new();
        f.take((FRAME * MAX_FRAMES + 1) as u64)
            .read_to_end(&mut bytes)?;
        Self::from_bytes(bytes)
    }
    pub fn poster(&self) -> Arc<Canvas> {
        let mut b = Canvas::new(WIDTH as u32, HEIGHT as u32, 0);
        for (p, rgb) in
            b.0.data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(self.bytes[..FRAME].as_chunks::<3>().0)
        {
            p[..3].copy_from_slice(rgb);
        }
        Arc::new(b)
    }
    pub fn len(&self) -> usize {
        self.bytes.len() / FRAME
    }
    pub fn paint(&self, index: usize, dst: &mut Canvas, mask: Option<&Canvas>) {
        let offset = index % self.len() * FRAME;
        let src = &self.bytes[offset..offset + FRAME];
        for (y, out) in dst
            .0
            .data_mut()
            .as_chunks_mut::<3840>()
            .0
            .iter_mut()
            .enumerate()
        {
            let input = &src[y / 3 * WIDTH * 3..][..WIDTH * 3];
            let overlay = mask.map(|m| &m.bytes()[y * 3840..][..3840]);
            for (i, p) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let rgb = &input[i / 3 * 3..][..3];
                if let Some(m) = overlay {
                    let a = 256 - u16::from(m[i * 4 + 3]);
                    for c in 0..3 {
                        p[c] = m[i * 4 + c] + ((u16::from(rgb[c]) * a) >> 8) as u8
                    }
                } else {
                    p[..3].copy_from_slice(rgb)
                }
                p[3] = 255;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_cache_and_loop() {
        assert!(Clip::from_bytes(vec![0; FRAME - 1]).is_err());
        assert!(Clip::from_bytes(vec![0; FRAME * (MAX_FRAMES + 1)]).is_err());
        let mut b = vec![3; FRAME * 2];
        b[FRAME..].fill(23);
        let clip = Clip::from_bytes(b).unwrap();
        let mut frame = Canvas::frame(0);
        for i in 0..5 {
            clip.paint(i, &mut frame, None);
            let n = if i % 2 == 0 { 3 } else { 23 };
            assert!(
                frame
                    .bytes()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [n, n, n, 255])
            );
        }
    }
}
