//! Windows Media Foundation, local H.264 only. Audio streams remain deselected.
mod clip_format;
use anyhow::{Context, Result, ensure};
use clip_format::*;
use std::io::Write;
use std::path::Path;
use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::*},
    core::HSTRING,
};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
pub fn is_video(p: &Path) -> bool {
    p.extension().is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
}

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
struct Media;
impl Drop for Media {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

pub struct Decoder {
    source: IMFSourceReader,
    width: usize,
    height: usize,
    pitch: i32,
    _mf: Media,
    _com: Com,
}
impl Decoder {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(is_video(path) && path.is_file(), "仅支持本地 MP4 文件");
        let url = HSTRING::from(path.as_os_str());
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let com = Com;
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)?;
            let mf = Media;
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.context("视频属性初始化失败")?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let source =
                MFCreateSourceReaderFromURL(&url, &attrs).context("Windows 无法打开该 MP4")?;
            source.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            source.SetStreamSelection(STREAM, true)?;
            let native = source.GetNativeMediaType(STREAM, 0)?;
            ensure!(
                native.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_H264,
                "请使用 H.264 编码的 MP4"
            );
            let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (width, height) = ((size >> 32) as usize, size as u32 as usize);
            ensure!(
                (16..=3840).contains(&width) && (16..=2160).contains(&height) && width >= height,
                "视频请用横屏，推荐 960×360"
            );
            let rate = native.GetUINT64(&MF_MT_FRAME_RATE)?;
            let (num, den) = (rate >> 32, rate as u32 as u64);
            ensure!(
                den > 0 && num >= den && num <= 60 * den,
                "视频帧率需在 1–60 fps"
            );

            let format = MFCreateMediaType()?;
            format.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            format.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            source
                .SetCurrentMediaType(STREAM, None, &format)
                .context("请使用 8 位 H.264 / YUV 4:2:0")?;
            let output = source.GetCurrentMediaType(STREAM)?;
            ensure!(
                output.GetUINT64(&MF_MT_FRAME_SIZE)? == size
                    && output.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_RGB32,
                "视频解码尺寸或格式异常"
            );
            let pitch = match output.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
                Ok(p) => p as i32,
                Err(_) => MFGetStrideForBitmapInfoHeader(MFVideoFormat_RGB32.data1, width as u32)?,
            };
            ensure!(pitch.unsigned_abs() as usize >= width * 4, "视频行宽无效");
            Ok(Self {
                source,
                width,
                height,
                pitch,
                _mf: mf,
                _com: com,
            })
        }
    }
    fn encode(&mut self, mut out: impl Write) -> Result<()> {
        let mut frames = 0;
        let mut start = None;
        let mut ended = false;
        for _ in 0..680 {
            let (mut flags, mut timestamp, mut sample) = (0, 0, None);
            unsafe {
                self.source.ReadSample(
                    STREAM,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )?;
                ensure!(
                    flags & MF_SOURCE_READERF_ERROR.0 as u32 == 0,
                    "视频解码失败"
                );
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    let format = self.source.GetCurrentMediaType(STREAM)?;
                    let wh = format.GetUINT64(&MF_MT_FRAME_SIZE)?;
                    let w = (wh >> 32) as usize;
                    let h = wh as u32 as usize;
                    ensure!(
                        format.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_RGB32
                            && w == self.width
                            && h >= self.height
                            && h - self.height < 16,
                        "视频尺寸发生变化 {w} × {h}"
                    );
                    if let Ok(p) = format.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
                        ensure!(
                            p.cast_signed().unsigned_abs() as usize >= w * 4,
                            "视频行宽异常"
                        );
                        self.pitch = p as i32;
                    }
                }
                if let Some(frame) = sample {
                    let elapsed = timestamp.saturating_sub(*start.get_or_insert(timestamp));
                    ensure!(elapsed < 100_000_000, "视频请控制在 10 秒以内");
                    let wanted = (elapsed * FPS as i64 / 10_000_000) as usize;
                    if wanted >= frames {
                        let buf = frame.ConvertToContiguousBuffer()?;
                        let mut ptr = std::ptr::null_mut();
                        let mut length = 0;
                        buf.Lock(&mut ptr, None, Some(&mut length))?;
                        let result = if ptr.is_null() {
                            Err(anyhow::anyhow!("空视频帧"))
                        } else {
                            self.convert(std::slice::from_raw_parts(ptr, length as usize))
                        };
                        buf.Unlock()?;
                        let pixels = result?;
                        while frames <= wanted {
                            ensure!(frames < MAX_FRAMES, "视频请控制在 10 秒以内");
                            out.write_all(&pixels)?;
                            frames += 1;
                        }
                    }
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    ended = true;
                    break;
                }
            }
        }
        ensure!(ended && frames >= 2, "未获得足够画面或视频过长");
        Ok(())
    }
    fn convert(&self, src: &[u8]) -> Result<Vec<u8>> {
        let (w, h) = (self.width, self.height);
        let stride = self.pitch.unsigned_abs() as usize;
        ensure!(src.len() >= stride * (h - 1) + w * 4, "视频帧不完整");
        let (cw, ch) = if w * 3 > h * 8 {
            (h * 8 / 3, h)
        } else {
            (w, w * 3 / 8)
        };
        let mut frame = vec![0; FRAME];
        for (y, row) in frame
            .as_chunks_mut::<{ WIDTH * 3 }>()
            .0
            .iter_mut()
            .enumerate()
        {
            let sy = (h - ch) / 2 + (2 * y + 1) * ch / (HEIGHT * 2);
            let start = if self.pitch < 0 { h - 1 - sy } else { sy } * stride;
            let line = &src[start..start + w * 4];
            for (i, dst) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let x = 4 * ((w - cw) / 2 + (2 * i + 1) * cw / (WIDTH * 2));
                dst.copy_from_slice(&[line[x + 2], line[x + 1], line[x]]);
            }
        }
        Ok(frame)
    }
}
fn main() -> Result<()> {
    let path = std::env::args_os().nth(1).context("需要本地 MP4")?;
    let mut decoder = Decoder::open(Path::new(&path))?;
    decoder.encode(std::io::stdout().lock())
}
