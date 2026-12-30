//! 只针对 MCVKC03。协议依据和授权见 README 与 THIRD-PARTY.txt。
use anyhow::{Result, ensure};
// Identity and ambiguous-device failures must never be treated as a cable disconnect.
#[derive(Debug)]
pub struct Refused(pub &'static str);
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Refused {}
pub const LENGTH: usize = 691216;
pub const CHUNK: usize = 65536;
pub const PING: &[u8] = &[0xb5, 0, 0x32];
pub const AFTER: [&[u8]; 4] = [
    &[0xb5, 0xf5, 7],
    &[0xb6, 0xf5, 7, 0],
    &[0xa6, 5, 1, 0],
    &[0xb5, 0xc5, 0x55],
];
pub fn reads(c: &[u8]) -> bool {
    matches!(c[0], 0xb5 | 0xf5)
}
// The controller VID/PID is shared with unrelated displays. Only request the
// four identity blocks before any power, source or timing changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Panel([u8; 26]);

pub fn identify(mut feature: impl FnMut(&[u8]) -> Result<[u8; 8]>) -> Result<Panel> {
    let mut flash = [0; 32];
    for (i, part) in flash.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        part.copy_from_slice(&feature(&[0xf5, 0, 0x1f, 0xe0 + 8 * i as u8])?);
    }
    ensure!(
        flash.starts_with(b"\x5a\xa5\x1aMCVKC030360*0960")
            && flash[19..29].iter().all(u8::is_ascii_alphanumeric),
        Refused("无法确认 MCVKC03 360×960 面板，已停止")
    );
    Ok(Panel(flash[3..29].try_into()?))
}

pub fn cold(panel: Panel, mut feature: impl FnMut(&[u8]) -> Result<[u8; 8]>) -> Result<()> {
    const SELECT: &[&[u8]] = &[
        &[0xa6, 3, 3],
        &[0xb5, 0xc5, 0x58],
        &[0xb6, 0xde, 0xee, 1],
        &[0xa6, 7, 1, 2],
        &[0xb5, 0xc4, 0x54],
        &[0xa6, 5, 0],
        &[0xb5, 0xc5, 0x55],
        &[0xb5, 0xf0, 4],
        &[0xb6, 0xf0, 4, 0x6d],
    ];
    const SETUP: &[&[u8]] = &[
        &[0xb5, 0xc4, 0x24],
        &[0xb5, 0xc6, 0x50],
        &[0xb5, 0xc3, 0xf],
        &[0xb5, 0xff, 0],
        &[0xb5, 0xf0, 0],
        &[0xb5, 0, 0x31],
        &[0xb5, 0, 0x30],
        PING,
        PING,
    ];
    const ENABLE: &[&[u8]] = &[
        PING,
        &[0xa6, 5, 0],
        &[0xb5, 0xc5, 0x55],
        &[0xb5, 0xf5, 7],
        &[0xb6, 0xf5, 7, 2],
        &[0xa6, 4, 0],
        &[0xb5, 0xc5, 0x55],
        PING,
        &[0xa6, 3, 3],
        &[0xb5, 0xc5, 0x58],
        &[0xa6, 1, 1, 0x68, 3, 0xc0, 0x22, 0],
        &[0xb5, 0xc5, 0x55],
        &[0xa6, 2, 0xa0, 0, 1, 0x68, 3, 0xc0],
        &[0xb5, 0xc5, 0x57],
        &[0xa6, 4, 1, 0],
        &[0xb5, 0xc5, 0x55],
        &[0xb6, 0xf2, 0x4e, 0],
        PING,
        &[0xb5, 0xf2, 0x42, 0],
    ];
    for c in SELECT {
        feature(c)?;
    }
    for pass in 0..2 {
        ensure!(
            identify(&mut feature)? == panel,
            Refused("面板身份变化，已中止初始化")
        );
        if pass == 0 {
            for c in SETUP {
                feature(c)?;
            }
            for v in (0..=124).step_by(4) {
                feature(&[0xb5, 0xc0, v])?;
            }
        }
    }
    for c in ENABLE {
        feature(c)?;
    }
    Ok(())
}
pub fn transfer(data: &[u8], mut write: impl FnMut(&[u8]) -> Result<i32>) -> Result<()> {
    ensure!(data.len() == LENGTH, "帧长度错误");
    for (i, part) in data
        .chunks(CHUNK)
        .chain(std::iter::once(&[][..]))
        .enumerate()
    {
        let n = write(part)?;
        ensure!(
            n == part.len() as i32,
            "USB 第 {} 块写入异常 {n}/{}",
            i + 1,
            part.len()
        );
    }
    Ok(())
}
#[inline(always)]
fn pair(p: &[u8], q: &[u8]) -> [u8; 4] {
    let y = |p: &[u8]| {
        16 + ((66 * p[0] as i32 + 129 * p[1] as i32 + 25 * p[2] as i32 + 128) >> 8) as u8
    };
    let r = p[0] as i32 + q[0] as i32;
    let g = p[1] as i32 + q[1] as i32;
    let b = p[2] as i32 + q[2] as i32;
    [
        (128 + ((-38 * r - 74 * g + 112 * b + 256) >> 9)) as u8,
        y(p),
        (128 + ((112 * r - 94 * g - 18 * b + 256) >> 9)) as u8,
        y(q),
    ]
}
#[inline(always)]
fn pair_calibrated(p: &[u8], q: &[u8], lut: &crate::color::ColorLut) -> [u8; 4] {
    let a = lut.map_rgb([p[0], p[1], p[2]]);
    let b = lut.map_rgb([q[0], q[1], q[2]]);
    let r = a[0] as i32 + b[0] as i32;
    let g = a[1] as i32 + b[1] as i32;
    let bl = a[2] as i32 + b[2] as i32;
    if lut.full_range {
        let y = |c: [u8; 3]| {
            ((77 * c[0] as i32 + 150 * c[1] as i32 + 29 * c[2] as i32 + 128) >> 8).clamp(0, 255)
                as u8
        };
        let ud = (-43 * r - 85 * g + 128 * bl + 256) >> 9;
        let vd = (128 * r - 107 * g - 21 * bl + 256) >> 9;
        [
            (128 + (ud * lut.sat) / 100).clamp(0, 255) as u8,
            y(a),
            (128 + (vd * lut.sat) / 100).clamp(0, 255) as u8,
            y(b),
        ]
    } else {
        let y = |c: [u8; 3]| {
            16 + ((66 * c[0] as i32 + 129 * c[1] as i32 + 25 * c[2] as i32 + 128) >> 8) as u8
        };
        let ud = (-38 * r - 74 * g + 112 * bl + 256) >> 9;
        let vd = (112 * r - 94 * g - 18 * bl + 256) >> 9;
        [
            (128 + (ud * lut.sat) / 100).clamp(16, 240) as u8,
            y(a),
            (128 + (vd * lut.sat) / 100).clamp(16, 240) as u8,
            y(b),
        ]
    }
}
pub fn pack(src: &[u8], out: &mut [u8], flip: bool) {
    pack_calibrated(src, out, flip, crate::color::ColorProfile::default());
}
pub fn pack_calibrated(src: &[u8], out: &mut [u8], flip: bool, color: crate::color::ColorProfile) {
    assert_eq!(src.len(), 960 * 360 * 4);
    assert_eq!(out.len(), LENGTH);
    let lut = crate::color::ColorLut::from_profile(color);
    out[..8].copy_from_slice(&[255, 0, 0, 0, 0, 0x16, 0x83, 0xc0]);
    out[LENGTH - 8..].copy_from_slice(&[255, 192, 0, 0, 0, 0, 0, 0]);
    for (x, row) in out[8..LENGTH - 8]
        .as_chunks_mut::<720>()
        .0
        .iter_mut()
        .enumerate()
    {
        let col = if flip { 959 - x } else { x };
        for (i, d) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let a = 4 * ((if flip { 2 * i } else { 359 - 2 * i }) * 960 + col);
            let b = if flip { a + 3840 } else { a - 3840 };
            let px = if lut.identity {
                pair(&src[a..], &src[b..])
            } else {
                pair_calibrated(&src[a..], &src[b..], &lut)
            };
            d.copy_from_slice(&px);
        }
    }
}
