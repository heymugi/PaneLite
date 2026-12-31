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
    #[cfg(target_arch = "x86_64")]
    if lut.identity {
        if flip {
            pack_standard::<true>(src, &mut out[8..LENGTH - 8]);
        } else {
            pack_standard::<false>(src, &mut out[8..LENGTH - 8]);
        }
        return;
    }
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

/// The packet already contains the clean instrument layer. Each UYVY group
/// represents two vertically adjacent RGBA pixels, including after rotation.
pub fn patch_effects(
    src: &[u8],
    clean: &[u8],
    packet: &mut [u8],
    flip: bool,
    lut: &crate::color::ColorLut,
) {
    assert_eq!(src.len(), 960 * 360 * 4);
    assert_eq!(clean.len(), src.len());
    assert_eq!(packet.len(), LENGTH);
    for (y, (a, b)) in src
        .as_chunks::<7680>()
        .0
        .iter()
        .zip(clean.as_chunks::<7680>().0)
        .enumerate()
    {
        if a == b {
            continue;
        }
        let row = if flip { y } else { 179 - y };
        for base in (0..960).step_by(16) {
            let offset = base * 4;
            if a[offset..offset + 64] == b[offset..offset + 64]
                && a[offset + 3840..offset + 3904] == b[offset + 3840..offset + 3904]
            {
                continue;
            }
            for x in base..base + 16 {
                let start = 4 * x;
                if a[start..start + 4] == b[start..start + 4]
                    && a[start + 3840..start + 3844] == b[start + 3840..start + 3844]
                {
                    continue;
                }
                let col = if flip { 959 - x } else { x };
                let off = 8 + 720 * col + 4 * row;
                let (p, q) = if flip {
                    (&a[start..], &a[start + 3840..])
                } else {
                    (&a[start + 3840..], &a[start..])
                };
                let value = if lut.identity {
                    pair(p, q)
                } else {
                    pair_calibrated(p, q, lut)
                };
                packet[off..off + 4].copy_from_slice(&value);
            }
        }
    }
}

#[test]
fn changed_pairs_match_full_frames() {
    let mut result = vec![0; LENGTH];
    let mut expected = vec![0; LENGTH];
    for id in [18, 19, 14, 16, 17, 12] {
        let base = crate::canvas::Canvas::frame(0x28313a);
        let mut scene = crate::canvas::Canvas::frame(0x28313a);
        crate::effects::draw(&mut scene, id, 1.55, 100, 22.);
        for flip in [false, true] {
            for (_, profile) in crate::color::PRESETS {
                pack_calibrated(base.bytes(), &mut result, flip, profile);
                pack_calibrated(scene.bytes(), &mut expected, flip, profile);
                patch_effects(
                    scene.bytes(),
                    base.bytes(),
                    &mut result,
                    flip,
                    &crate::color::ColorLut::from_profile(profile),
                );
                assert!(result == expected, "theme {id} flip {flip} {profile:?}");
            }
        }
    }
}

#[test]
fn changing_live_data_never_leaves_old_colors() {
    use crate::{
        canvas::Canvas,
        color::{ColorLut, PRESETS},
        skins::{Renderer, Theme},
        stats::{Stats, Time},
    };
    let r = Renderer::new(Theme {
        id: 18,
        light: 80,
        ..Default::default()
    });
    let mut initial = Canvas::frame(0);
    let mut next = Canvas::frame(0);
    let mut changed = vec![0; LENGTH];
    let mut expected = vec![0; LENGTH];
    for flip in [false, true] {
        let color = PRESETS[4].1;
        let lut = ColorLut::from_profile(color);
        r.render(&mut initial, Stats::default(), Time::default());
        pack_calibrated(initial.bytes(), &mut changed, flip, color);
        for second in 0..10 {
            let time = Time {
                second,
                ..Default::default()
            };
            let data = Stats {
                cpu: Some(9 * second as u32),
                ..Default::default()
            };
            r.render(&mut next, data, time);
            patch_effects(next.bytes(), initial.bytes(), &mut changed, flip, &lut);
            pack_calibrated(next.bytes(), &mut expected, flip, color);
            assert!(changed == expected);
            std::mem::swap(&mut initial, &mut next);
        }
    }
}

// Process four neighboring columns together, using the same integer BT.601
// coefficients as pair(). SSE2 is part of the Windows x64 baseline.
#[cfg(target_arch = "x86_64")]
fn pack_standard<const FLIP: bool>(src: &[u8], dst: &mut [u8]) {
    use std::arch::x86_64::*;
    let rows = src.as_chunks::<3840>().0;
    let columns = dst.as_chunks_mut::<2880>().0;
    assert_eq!((rows.len(), columns.len()), (360, 240));
    // Each _mm_loadu reads exactly four RGBA pixels from a bounded 16-byte block.
    unsafe {
        let mask = _mm_set1_epi32(0x00ff00ff);
        let dot = |rb, g, r: i16, green: i16, b: i16, bias: i32| {
            let rbk = _mm_set1_epi32(((b as i32) << 16) | i32::from(r as u16));
            _mm_add_epi32(
                _mm_add_epi32(
                    _mm_madd_epi16(rb, rbk),
                    _mm_madd_epi16(g, _mm_set1_epi32(i32::from(green as u16))),
                ),
                _mm_set1_epi32(bias),
            )
        };
        for (block, out) in columns.iter_mut().enumerate() {
            let x = if FLIP { 239 - block } else { block };
            for (i, pair_rows) in rows.as_chunks::<2>().0.iter().enumerate() {
                let load = |row: &[u8; 3840]| {
                    let p = _mm_loadu_si128(row.as_chunks::<16>().0[x].as_ptr().cast());
                    (
                        _mm_and_si128(p, mask),
                        _mm_and_si128(_mm_srli_epi32::<8>(p), _mm_set1_epi32(255)),
                    )
                };
                let (rb0, g0) = load(&pair_rows[usize::from(!FLIP)]);
                let (rb1, g1) = load(&pair_rows[usize::from(FLIP)]);
                let rb = _mm_add_epi32(rb0, rb1);
                let g = _mm_add_epi32(g0, g1);
                let y0 = _mm_and_si128(dot(rb0, g0, 66, 129, 25, 4224), _mm_set1_epi32(0xff00));
                let y1 = _mm_slli_epi32::<16>(dot(rb1, g1, 66, 129, 25, 4224));
                let u = _mm_srli_epi32::<9>(dot(rb, g, -38, -74, 112, 65792));
                let v = _mm_slli_epi32::<16>(_mm_srli_epi32::<9>(dot(rb, g, 112, -94, -18, 65792)));
                let bytes = _mm_or_si128(
                    _mm_or_si128(u, y0),
                    _mm_or_si128(v, _mm_and_si128(y1, _mm_set1_epi32(-16777216))),
                );
                let pixels: [[u8; 4]; 4] = std::mem::transmute(bytes);
                let offset = if FLIP { i * 4 } else { (179 - i) * 4 };
                for (j, p) in pixels.iter().enumerate() {
                    let start = offset + 720 * if FLIP { 3 - j } else { j };
                    out[start..start + 4].copy_from_slice(p);
                }
            }
        }
    }
}

#[test]
fn packed_columns_are_byte_identical_to_scalar() {
    let mut seed = 512u32;
    let pixels: Vec<_> = (0..960 * 360 * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        })
        .collect();
    let mut output = vec![0; LENGTH];
    for flip in [false, true] {
        pack(&pixels, &mut output, flip);
        for x in 0..960 {
            for y in 0..180 {
                let a = if flip {
                    2 * y * 960 + 959 - x
                } else {
                    (359 - 2 * y) * 960 + x
                };
                let b = if flip { a + 960 } else { a - 960 };
                let off = 8 + x * 720 + y * 4;
                assert_eq!(
                    output[off..off + 4],
                    pair(&pixels[a * 4..], &pixels[b * 4..])
                );
            }
        }
    }
}
