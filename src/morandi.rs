//! The two pixel layouts share a solar clock. Palette and sky never select a layout.
use crate::{
    canvas::{Canvas, Ink, SIMSUN, mix, rgb},
    stats::Time,
};

pub fn interpolate_hour(start: f32, end: f32, progress: f32) -> f32 {
    if progress >= 1. {
        return end;
    }
    // A manual day → night change should go through sunset, even from 09:00.
    let delta = if (5.5..19.).contains(&start) != (5.5..19.).contains(&end) {
        (end - start).rem_euclid(24.)
    } else {
        (end - start + 12.).rem_euclid(24.) - 12.
    };
    (start + delta * (0.5 - 0.5 * (std::f32::consts::PI * progress).cos())).rem_euclid(24.)
}

// Each row holds the zenith, middle sky, horizon, illuminated cloud, distant hills,
// near hills, grass, paper, card, cool and warm card headers, and night strength.
type Swatches = [Ink; 12];
const NIGHT: Swatches = [
    0x1e273c, 0x35435d, 0x65607a, 0x9692ab, 0x424f61, 0x34444b, 0x253335, 0x242730, 0x333741,
    0x405368, 0x465b52, 255,
];
const DAWN: Swatches = [
    0x76769c, 0xd99c9c, 0xffd598, 0xffe1bd, 0xa78e92, 0x867d80, 0x595c5b, 0xd9beb3, 0xf7e1d2,
    0x827f9b, 0x848c7c, 0,
];
const DAY: Swatches = [
    0x7395b0, 0xaac0c5, 0xf3ceae, 0xfff5e6, 0x99aaa5, 0x829485, 0x5e6f62, 0xe8e1d5, 0xf6f0e6,
    0x7b90a3, 0x889c89, 0,
];
const NOON: Swatches = [
    0x528cac, 0x86bed1, 0xd9e7d2, 0xfffef5, 0x89ada9, 0x739d84, 0x537b68, 0xd7e5df, 0xf4f8ef,
    0x648ea6, 0x70988b, 0,
];
const DUSK: Swatches = [
    0x655984, 0xc57b85, 0xffb069, 0xffc790, 0x886d80, 0x64586a, 0x3b404b, 0x3b303b, 0x53424b,
    0x615772, 0x62655d, 210,
];
const STOPS: [(f32, Swatches); 11] = [
    (5.5, NIGHT),
    (6.25, DAWN),
    (7.25, DAY),
    (10.5, DAY),
    (12., NOON),
    (13., NOON),
    (14.5, DAY),
    (16.75, DAY),
    (18., DUSK),
    (19., NIGHT),
    (24., NIGHT),
];

fn swatches(hour: f32) -> Swatches {
    let mut prev = (0., NIGHT);
    for &(end, colors) in &STOPS {
        if hour <= end {
            let t = ((hour - prev.0) / (end - prev.0)).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            return std::array::from_fn(|i| mix(prev.1[i], colors[i], t));
        }
        prev = (end, colors);
    }
    NIGHT
}

#[derive(Clone, Copy)]
pub struct Sky {
    colors: Swatches,
    pub night: f32,
    pub sun: (i32, i32),
    pub moon: (i32, i32),
    pub cloud: Ink,
}

impl Sky {
    pub fn new(hour: f32) -> Self {
        let colors = swatches(hour);
        // Keep the high part of the arc clear of the right window's date.
        let path: [(f32, f32, f32); 10] = [
            (5.5, 50., 119.),
            (6.25, 65., 71.),
            (7.25, 86., 55.),
            (9., 118., 45.),
            (11., 169., 29.),
            (12.5, 185., 23.),
            (15., 213., 36.),
            (17., 223., 53.),
            (18., 230., 72.),
            (19., 245., 119.),
        ];
        let mut sun = (50, 119);
        for pair in path.windows(2) {
            let [(a, x, y), (b, u, v)] = [pair[0], pair[1]];
            if (a..=b).contains(&hour) {
                let t = (hour - a) / (b - a);
                sun = (
                    (x + (u - x) * t).round() as i32,
                    (y + (v - y) * t).round() as i32,
                );
                break;
            }
        }
        let m = (hour - 18. + 24.).rem_euclid(24.);
        let moon = if m <= 12.25 {
            let arc = (m * std::f32::consts::PI / 12.25).sin();
            (
                (258. - m * 6.).round() as i32,
                (103. - 80. * arc).round() as i32,
            )
        } else {
            (250, 125)
        };
        Self {
            night: colors[11] as f32 / 255.,
            sun,
            moon,
            cloud: colors[3],
            colors,
        }
    }

    // Both source PNGs and the bitmap lettering use exact, un-antialiased inks.
    fn panel(self, c: Ink) -> Ink {
        let [_, _, _, _, _, _, _, paper, card, blue, sage, _] = self.colors;
        let shade = |a, b| mix(a, b, self.night);
        let text = |light, dark| {
            if self.night < 0.5 {
                mix(light, 0x100e10, self.night * 2.)
            } else {
                mix(0xfff7ed, dark, self.night * 2. - 1.)
            }
        };
        match c {
            0xe8e1d5 | 0x25272c => paper,
            0xe3dbcd | 0x212328 => mix(paper, 0x15171f, 0.055),
            0xf6f0e6 | 0x31343b => card,
            0xeee7da => mix(card, paper, 0.62),
            0xcfc5b4 | 0x1a1c21 => mix(paper, 0x100f15, 0.22),
            0x544b44 | 0x16181c => shade(0x544b44, 0x16181c),
            0xe2d9cb | 0x3e424b | 0xd4cbb9 => shade(0xddd3c3, 0x484d57),
            0xeae1d3 | 0x272a30 | 0xe4dacb | 0x1d1f24 => mix(card, 0x14151b, 0.11),
            0x889c89 | 0x475549 => sage,
            0x7b90a3 | 0x3f4b58 => blue,
            0x3b342e | 0xede5d8 => text(0x3b342e, 0xede5d8),
            0x5a5149 | 0xfaf5ec => text(0x5a5149, 0xfaf5ec),
            0x70665c | 0xb8b4ac => text(0x70665c, 0xc4c1b9),
            0x988d81 | 0x868580 => text(0x82776c, 0xa7a59f),
            0x5b6f5c | 0x95ad96 => text(0x516b54, 0x9fbca2),
            0x51687d | 0x8aa0b5 => text(0x486581, 0xa2bcd2),
            0xe8dfd2 | 0x25282e => mix(card, paper, 0.88),
            0xddd3c3 | 0x1d2025 => mix(paper, 0x151520, 0.1),
            0x41454f => mix(card, 0xffffff, 0.12),
            0xa35d4a | 0xe8ac9a => text(0x995342, 0xf5b09a),
            0xb5cbb6 | 0xabc1d6 => shade(0xfffbf4, 0xcbdfdb),
            0xc8d6c9 | 0xc8d4e0 | 0xedf2ec | 0xecf1f6 => 0xfffaf0,
            0xd3b37c | 0xd9bc84 => shade(0xc79f67, 0xe4c188),
            0xc67b66 | 0xd28e79 => shade(0xbe705b, 0xd99178),
            _ => c,
        }
    }

    fn land(self, c: Ink, x: i32, y: i32) -> Option<Ink> {
        let [_, _, _, _, far, hill, grass, ..] = self.colors;
        let shade = |a, b| mix(a, b, self.night);
        Some(match c {
            0x9aa5a4 | 0x3b4552 => far,
            0x97a899 | 0x435354 => mix(far, hill, 0.32),
            0x829485 | 0x334041 => hill,
            0x728476 | 0x334243 => mix(hill, grass, 0.55),
            0x5e6f62 | 0x253031 => grass,
            0x425147 | 0x1b2426 => mix(grass, 0x0c141b, 0.41),
            0x5b6e60 | 0x2d3b3c => mix(hill, grass, 0.85),
            0x4c443e | 0x20232b => shade(0x54453e, 0x22222c),
            0x6d524a | 0x3d3236 => shade(0x80554b, 0x44333e),
            0x8a6a60 | 0x58474d => shade(0xa37059, 0x745259),
            0x635951 | 0x303540 => shade(0x66594e, 0x40404b),
            0x3b342e | 0x16191f => shade(0x373029, 0x151721),
            0x595048 => 0x736755,
            0xf4cd7e if x < 110 => 0xf3cf81,
            0xfae0a2 | 0xf4cd7e => shade(0xffe8ac, 0xffcc69),
            0xe8b972 | 0xb98d4e => shade(0xe2af66, 0xc28d52),
            // A thin bank of cloud behind the two drifting clouds.
            0xcfaf9f | 0x3e4354 if y > 60 => mix(self.colors[2], self.cloud, 0.37),
            _ => return None,
        })
    }
}

pub fn window(id: usize) -> (usize, usize, usize, usize) {
    if id == 18 {
        (634, 22, 297, 125)
    } else {
        (30, 62, 301, 127)
    }
}

const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

fn scenery(b: &mut Canvas, base: &Canvas, id: usize, sky: Sky) {
    let (ox, oy, w, h) = window(id);
    let [top, mid, horizon, ..] = sky.colors;
    let sun_color = mix(
        0xfff9dd,
        0xffb875,
        ((sky.sun.1 as f32 - 46.) / 30.).clamp(0., 1.),
    );
    let data = b.0.data_mut();
    for y in 0..h {
        let at = ((oy + y) * 960 + ox) * 4;
        let band = (y as f32 / 88.).min(1.) * 6.;
        let step = band.floor() as i32;
        let grade = |i: i32| {
            if i <= 3 {
                mix(top, mid, i as f32 / 3.)
            } else {
                mix(mid, horizon, (i - 3).min(3) as f32 / 3.)
            }
        };
        let pair = [grade(step), grade(step + 1)];
        let strength = ((band.fract() * 16.).round()) as i32;
        for x in 0..w {
            let p = at + x * 4;
            let c = u32::from_be_bytes(base.bytes()[p..p + 4].try_into().unwrap()) >> 8;
            let (u, v) = (x as i32, y as i32);
            let pattern = BAYER[((y / 2) % 4) * 4 + (x / 2) % 4];
            let mut ink = pair[usize::from(pattern < strength)];
            if let Some(land) = sky.land(c, u, v) {
                ink = land;
            } else {
                let (dx, dy) = (u - sky.sun.0, v - sky.sun.1);
                let d = dx * dx + dy * dy;
                if d <= 16 * 16 {
                    ink = 0xfff9e4;
                } else if d < 44 * 44 {
                    let halo = (1. - d as f32 / 1936.).powi(2);
                    ink = mix(
                        ink,
                        sun_color,
                        halo * (if pattern < 7 { 0.73 } else { 0.47 }),
                    );
                }
                let (dx, dy) = (u - sky.moon.0, v - sky.moon.1);
                if dx * dx + dy * dy <= 16 * 16 && (dx - 7).pow(2) + (dy + 5).pow(2) > 14 * 14 {
                    ink = mix(ink, 0xffedd0, sky.night);
                }
                if sky.night > 0. && v < 66 && ((u * 197 + v * 89 + u * v * 13) % 877 == 23) {
                    ink = mix(ink, 0xf4ecdb, sky.night);
                }
            }
            data[p..p + 3].copy_from_slice(&rgb(ink));
        }
    }
}

pub fn paint(b: &mut Canvas, base: &Canvas, id: usize, t: Time, hour: f32) {
    let sky = Sky::new(hour);
    // A small direct-mapped cache handles both the original artwork and dynamic pixel text.
    let rim = rgb(mix(sky.colors[8], 0xffffff, 0.12));
    let mut lut = [(u32::MAX, [0u8; 3]); 256];
    for (i, p) in b.0.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let c = u32::from_be_bytes(*p) >> 8;
        if c == 0xfdfbf6 && id == 18 {
            let x = i % 960;
            let y = i / 960;
            // The pale card rim shares its ink with lettering on the header/temperature tiles.
            let lettering = (22..48).contains(&y) && x < 618
                || (65..98).contains(&y) && ((187..305).contains(&x) || (489..607).contains(&x));
            if !lettering {
                p[..3].copy_from_slice(&rim);
            }
            continue;
        }
        let slot = &mut lut[(c.wrapping_mul(0x9e37_79b9) >> 24) as usize];
        if slot.0 != c {
            *slot = (c, rgb(sky.panel(c)));
        }
        p[..3].copy_from_slice(&slot.1);
    }
    scenery(b, base, id, sky);
    if id == 18 {
        let day = ["日", "一", "二", "三", "四", "五", "六"][t.weekday as usize % 7];
        let label = format!("{:02}月{:02}日 星期{day}", t.month, t.day);
        b.text_pixel(&label, 651, 39, 16, SIMSUN, 0x3c4b60, -1);
        b.text_pixel(&label, 650, 38, 16, SIMSUN, 0xfff9ed, -1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        daylight::Mode,
        skins::{Renderer, Theme},
        stats::Stats,
    };

    #[test]
    fn sun_rises_then_sets_and_night_wraps() {
        assert!(Sky::new(6.25).sun.1 > Sky::new(9.).sun.1);
        assert!(Sky::new(9.).sun.1 > Sky::new(12.5).sun.1);
        assert!(Sky::new(12.5).sun.1 < Sky::new(18.).sun.1);
        assert_eq!(swatches(24.), swatches(0.));
        assert!(interpolate_hour(9., 22., 0.5) > 12.);
        assert!(interpolate_hour(22., 9., 0.5) < 6.);
        assert_eq!(interpolate_hour(22., 6.25, 1.), 6.25);
    }

    #[test]
    fn both_layouts_change_scene_and_panel_but_preserve_local_clock() {
        let t = Time {
            hour: 16,
            minute: 28,
            second: 7,
            month: 3,
            day: 9,
            weekday: 3,
        };
        for id in [18, 19] {
            let mut r = Renderer::new(Theme {
                id,
                light: 100,
                ..Default::default()
            });
            let mut frame = Canvas::frame(0);
            let mut panels = std::collections::BTreeSet::new();
            let mut skies = std::collections::BTreeSet::new();
            let (ox, oy, _, _) = window(id);
            for &mode in &Mode::choices(id)[1..] {
                r.theme.mode = mode;
                r.render(&mut frame, Stats::default(), t);
                panels.insert(frame.bytes()[..3].to_vec());
                let p = ((oy + 5) * 960 + ox + 9) * 4;
                skies.insert(frame.bytes()[p..p + 3].to_vec());
                let mut later = Canvas::frame(0);
                r.render(&mut later, Stats::default(), Time { hour: 2, ..t });
                let (x, y) = if id == 18 { (665, 160) } else { (63, 200) };
                assert!((y..y + 39).any(|j| {
                    let q = (j * 960 + x) * 4;
                    frame.bytes()[q..q + 840] != later.bytes()[q..q + 840]
                }));
                assert!(frame.bytes().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            }
            assert_eq!(panels.len(), 5);
            assert_eq!(skies.len(), 5);
        }
    }
}
