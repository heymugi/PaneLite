//! Decorative animation stays independent of sensor polling and the clock.
use crate::canvas::{Canvas, Ink, rgb};
use std::time::Instant;

pub const FPS: u64 = 25;

pub fn supported(id: usize) -> bool {
    matches!(id, 12..=24)
}

#[derive(Default)]
pub struct Phase {
    at: Option<Instant>,
    seconds: f64,
}
impl Phase {
    pub fn advance(&mut self, now: Instant) -> f32 {
        let dt = self
            .at
            .replace(now)
            .map_or(0., |then| now.saturating_duration_since(then).as_secs_f64());
        // Do not jump across a pause, a stalled USB transfer or a whole sensor interval.
        self.seconds += dt.min(0.08);
        self.seconds as f32
    }
}

fn intensity(c: Ink, light: u8) -> Ink {
    if light == 100 {
        return c;
    }
    let [r, g, b] = rgb(c).map(|v| u32::from(v) * u32::from(light) / 100);
    (r << 16) | (g << 8) | b
}
fn glow(b: &mut Canvas, x: f32, y: f32, r: i32, color: Ink, alpha: f32) {
    let [red, green, blue] = rgb(color);
    let (cx, cy) = (x as i32, y as i32);
    for j in (cy - r).max(0)..=(cy + r).min(359) {
        for i in (cx - r).max(0)..=(cx + r).min(959) {
            let q = 1. - ((i as f32 - x).powi(2) + (j as f32 - y).powi(2)) / (r * r) as f32;
            if q <= 0. {
                continue;
            }
            let a = q * q * alpha;
            let k = (j * 960 + i) as usize * 4;
            let pixels = &mut b.0.data_mut()[k..k + 3];
            for (v, target) in pixels.iter_mut().zip([red, green, blue]) {
                *v = (*v as f32 + (target as f32 - *v as f32) * a) as u8;
            }
        }
    }
}

fn sparkle(b: &mut Canvas, x: f32, y: f32, c: Ink, a: f32) {
    if a < 0.025 {
        return;
    }
    glow(b, x, y, 8, c, a * 0.28);
    for d in -4i32..=4 {
        let z = d as f32;
        let falloff = (1. - z.abs() / 5.).powi(2) * a;
        glow(b, x + z, y, 2, c, falloff * 0.50);
        glow(b, x, y + z * 1.32, 2, c, falloff * 0.64);
    }
}

// Pixel-step silhouettes sit in front of the moving sun, below the date.
fn cloud(b: &mut Canvas, x: i32, y: i32, color: Ink, alpha: f32, far: bool) {
    let widths = if far {
        [8, 14, 20, 24, 28]
    } else {
        [10, 16, 23, 29, 35]
    };
    let color = rgb(color);
    for (j, half) in widths.into_iter().enumerate() {
        let weight = ((if j == 4 { 0.55 } else { 1. }) * alpha * 256.) as u16;
        let cx = x + [0, -1, 2, 0, 3][j];
        for row in 0..2 {
            let start = (((y + j as i32 * 2 + row) * 960 + cx - half) * 4) as usize;
            for p in b.0.data_mut()[start..start + half as usize * 8]
                .as_chunks_mut::<4>()
                .0
            {
                for k in 0..3 {
                    p[k] = ((u16::from(p[k]) * (256 - weight) + u16::from(color[k]) * weight + 128)
                        >> 8) as u8;
                }
            }
        }
    }
}

fn valley(b: &mut Canvas, id: usize, hour: f32, t: f32, light: u8) {
    let (x0, y0, _, _) = crate::morandi::window(id);
    let scene = crate::morandi::Sky::new(hour);
    let night = !(5.9..18.65).contains(&hour);
    let (ox, oy) = (x0 as f32, y0 as f32);
    let lit = |c| intensity(c, light);
    let gold = lit(0xffc35c);
    let cream = lit(0xfff4bd);
    let sky = lit(if night { 0xeaf6ff } else { 0xfff7da });
    let drift = |speed: f32, travel: f32| (travel * (speed * t).sin()).round() as i32;
    cloud(
        b,
        x0 as i32 + 74 + drift(0.18, 24.),
        y0 as i32 + 46,
        lit(scene.cloud),
        0.9 - 0.42 * scene.night,
        false,
    );
    cloud(
        b,
        x0 as i32 + 204 + drift(0.26, 17.),
        y0 as i32 + 54,
        lit(scene.cloud),
        0.71 - 0.32 * scene.night,
        true,
    );
    let (mx, my) = if night { scene.moon } else { scene.sun };
    if (25..=77).contains(&my) {
        glow(
            b,
            ox + mx as f32,
            oy + my as f32,
            22,
            sky,
            0.10 + 0.035 * (t * 0.88).sin(),
        );
    }
    for i in 0..2 {
        let u = ox + (if id == 18 { 238. } else { 242. }) + 14. * i as f32;
        let pulse =
            0.67 + 0.19 * (t * 2.2 + i as f32).sin() + 0.09 * (3.7 * t + 2. * i as f32).sin();
        glow(
            b,
            u,
            oy + 101.,
            14,
            gold,
            pulse * (0.04 + 0.5 * scene.night),
        );
        glow(
            b,
            u,
            oy + 101.,
            6,
            cream,
            pulse * (0.08 + 0.48 * scene.night),
        );
    }
    for i in 0..5 {
        let f = (i as f32 * 0.2 + t * 0.21).fract();
        let x = ox + 256. + f * 24. + (t * 1.7 + f * 9.).sin() * f * 5.;
        let y = oy + 73. - 32. * f;
        glow(b, x, y, 3 + (f * 4.) as i32, sky, 0.32 * (1. - f * f));
        glow(b, x, y, 2, sky, 0.38 * (1. - f));
    }
    for i in 0..17 {
        let n = i as f32;
        let x = ox + 10. + (n * 73.3 + 37.) % 210.;
        let y = oy + 8. + (n * 12.7 + 11.) % 31.;
        if id == 18 && x < ox + 152. && y < oy + 29. {
            continue;
        }
        let a = (0.5 + 0.5 * (n * 2.4 + t * (1.1 + (i % 4) as f32 * 0.26)).sin()).powi(5);
        sparkle(b, x, y, sky, a * scene.night.powi(5));
    }
    if night {
        // Only one meteor on the horizon, with a fading tapered tail.
        let u = (t + 7.4) % 8.4;
        if u < 1.65 {
            for i in 0..30 {
                let f = i as f32 / 30.;
                let a = (u - f * 0.4) / 1.25;
                if !(0. ..1.).contains(&a) {
                    continue;
                }
                glow(
                    b,
                    ox + 216. - 161. * a,
                    oy + (if id == 18 { 30. } else { 6. }) + 32. * a,
                    2,
                    sky,
                    (1. - f) * (a * std::f32::consts::PI).sin(),
                );
            }
        }
    } else {
        // Tiny swallows over the hills, with independent wing beats.
        for i in 0..4 {
            let n = i as f32;
            let u = (0.13 + 0.058 * t + 0.058 * n).fract();
            let x = ox + 15. + 252. * u;
            let y = oy + 72. + 6. * (t * 0.68 + n * 1.8).sin() - 22. * u;
            let wing = 1.9 * (t * 7.4 + n * 2.7).sin();
            let a = (u.min(1. - u) * 8.).min(1.) * 0.78;
            for k in -4i32..=4 {
                let d = k.unsigned_abs() as f32 / 4.;
                glow(
                    b,
                    x + k as f32,
                    y + d * wing - 1.6 * (3. * d).sin(),
                    2,
                    lit(0x4b4243),
                    a * 0.88,
                );
            }
        }
    }
    // Fireflies meander in the field. Their light fades before the trajectory wraps.
    for i in 0..22 {
        let n = i as f32;
        let s = (t * (0.056 + (i % 5) as f32 * 0.008) + n * 0.618).fract();
        let x = ox + 24. + (n * 59.7) % 243. + 10. * (n + t * 0.65).sin() + 12. * s;
        let y = oy + 114. - 30. * s + 7. * (n * 2.13 + t * 1.46).cos();
        let a = (s * std::f32::consts::PI).sin().powi(2)
            * (0.62 + 0.36 * (t * 2.3 + n).sin())
            * (0.12 + 0.88 * scene.night);
        glow(b, x, y, 7, gold, a * 0.42);
        glow(b, x, y, 2 + i % 2, cream, a);
    }
}

pub fn draw(b: &mut Canvas, id: usize, t: f32, light: u8, hour: f32) {
    let color = |c| intensity(c, light);
    match id {
        18 | 19 => valley(b, id, hour, t, light),
        14 | 15 => {
            let c = color(if id == 14 { 0xffda99 } else { 0xb35e27 });
            for (i, x) in [184., 776.].into_iter().enumerate() {
                let a = (t * 0.066 + i as f32 * 0.5).fract() * std::f32::consts::TAU;
                for tick in 0..60 {
                    let theta = tick as f32 * std::f32::consts::TAU / 60.;
                    let shine = ((theta - a).cos() * 22. - 21.).max(0.);
                    if shine > 0. {
                        let (s, co) = theta.sin_cos();
                        for k in 0..5 {
                            let r = 83. + k as f32;
                            glow(b, x + r * co, 128. + r * s, 2, c, shine * 0.46);
                        }
                    }
                }
                for k in 0..26 {
                    let (s, co) = (a - k as f32 * 0.018).sin_cos();
                    glow(
                        b,
                        x + 91. * co,
                        128. + 91. * s,
                        4,
                        c,
                        (26 - k) as f32 * 0.013,
                    );
                }
                let (s, co) = a.sin_cos();
                glow(b, x + 91. * co, 128. + 91. * s, 9, c, 0.48);
                glow(b, x + 91. * co, 128. + 91. * s, 3, c, 1.);
            }
        }
        16 => {
            for (x, y, r) in [(681., 104., 34.), (876., 65., 66.), (586., 8., 27.)] {
                glow(
                    b,
                    x,
                    y,
                    r as i32,
                    color(0xffca57),
                    0.17 + 0.11 * (t * 1.9 + x).sin(),
                );
                for i in 0..29 {
                    let a = i as f32 * 2.4 + t * (0.19 + 0.024 * (i % 4) as f32);
                    let d = r * (0.52 + (i % 6) as f32 * 0.13);
                    let (s, co) = a.sin_cos();
                    let (u, v) = (x + d * co, y + d * s * 0.82);
                    if u < 580. || v > 144. {
                        continue;
                    }
                    let k = 0.5 + 0.45 * (t * 2.1 + i as f32).sin();
                    let stroke_color = if i % 4 == 0 {
                        color(0x9cdbf8)
                    } else {
                        color(0xffdb72)
                    };
                    for j in 1..=8 {
                        let q = j as f32 / 8.;
                        let (sy, sx) = (a - q * 0.29).sin_cos();
                        let r = d * (1. + q * 0.08);
                        glow(
                            b,
                            x + r * sx,
                            y + r * sy * 0.82,
                            2,
                            stroke_color,
                            k * (1. - q) * 0.63,
                        );
                    }
                    if i % 7 == 0 {
                        sparkle(b, u, v, color(0xfff6d3), k);
                    }
                    glow(b, u, v, 6, color(0xffbc35), 0.41 * k);
                    glow(b, u, v, 3, color(0xfff9cc), k);
                }
            }
        }
        17 => {
            let x = 54. + (t * 0.053).fract() * 976.;
            for i in 0..42 {
                let xx = x - i as f32 * 3.;
                if (54. ..904.).contains(&xx) {
                    glow(b, xx, 318., 5, color(0x57ffd8), (42 - i) as f32 * 0.012)
                }
            }
            let row = 54 + (t * 28. % 256.) as usize;
            for y in 0..8 {
                let weight = ([2u16, 3, 5, 10, 18, 9, 4, 2][y] * u16::from(light) / 100) as u8;
                for pixel in b.0.data_mut()[((row + y) * 960 + 38) * 4..((row + y) * 960 + 922) * 4]
                    .as_chunks_mut::<4>()
                    .0
                {
                    pixel[1] = pixel[1].saturating_add(weight);
                    pixel[2] = pixel[2].saturating_add(weight);
                }
            }
        }
        12 | 13 => {
            let palette = if id == 12 {
                [0xb68b51, 0x879dbe, 0xce9367]
            } else {
                [0x9dc8ff, 0x8ef0db, 0xffce8a]
            };
            for i in 0..44 {
                let n = i as f32;
                let u = (n * 0.618034 + t * (0.083 + (i % 7) as f32 * 0.012)).fract();
                let x = 18. + (n * 167.315) % 914. + 19. * (n + t * 0.68).sin() + 58. * (u - 0.5);
                let h = 2. + u * 13. + 3. * (t + n).sin();
                let y = if i % 2 == 0 { h } else { 359. - h };
                let alpha = (std::f32::consts::PI * u).sin().powi(2);
                let tint = color(palette[i % 3]);
                if i % 5 == 0 {
                    sparkle(b, x, y, tint, alpha * 0.84)
                } else {
                    glow(b, x, y, 5 + (i % 6) as i32, tint, alpha * 0.20);
                    glow(b, x, y, 2 + (i % 2) as i32, tint, alpha * 0.73);
                }
            }
        }
        20 => {
            // Subtle out-of-focus glass bokeh breathers anchored over real city light zones.
            for (i, (x, y, r, tint)) in [
                (118., 96., 18, 0x80cde0),
                (368., 188., 22, 0xb7a0db),
                (548., 194., 18, 0x7098d0),
                (762., 278., 16, 0xe8b474),
                (834., 232., 14, 0xd48c58),
            ]
            .into_iter()
            .enumerate()
            {
                let pulse = 0.5 + 0.5 * (t * (0.52 + i as f32 * 0.08) + i as f32 * 1.4).sin();
                glow(b, x, y, r, color(tint), 0.025 + 0.045 * pulse);
            }
            // Light catches the two glass beads in the clock.
            for y in [126., 156.] {
                glow(
                    b,
                    480.,
                    y,
                    12,
                    color(0xfbd5e8),
                    0.08 + 0.05 * (t * 2.4).sin(),
                );
            }
        }
        21 => {
            // Restrained Blade Runner calibration sweep along the two divider rails.
            for (i, (x, tint)) in [(318., 0x67d0de), (634., 0xf29a4a)].into_iter().enumerate() {
                let head = 32. + ((t * 22. + i as f32 * 150.) % 296.);
                for k in 0..18 {
                    let y = head - k as f32 * 2.5;
                    if (28. ..=330.).contains(&y) {
                        glow(b, x, y, 2, color(tint), (18 - k) as f32 * 0.022);
                    }
                }
                glow(b, x, head, 4, color(tint), 0.34);
                glow(b, x, head, 2, color(0xf4efe6), 0.52);
            }
            let pulse = 0.5 + 0.5 * (t * 1.25).sin();
            for (x, y, tint) in [
                (18.5, 22., 0x67d0de),
                (303.5, 337., 0x67d0de),
                (650.5, 22., 0xf29a4a),
                (941.5, 337., 0xf29a4a),
            ] {
                glow(b, x, y, 4, color(tint), 0.06 + 0.12 * pulse);
            }
        }
        22 => {
            // Warm light follows the inset below the bumper.
            let sweep = 403. + ((t * 42.) % 154.);
            glow(b, sweep, 310., 5, color(0xf0b892), 0.11);
            let p = 0.5 + 0.5 * (t * 1.1).sin();
            for (x, phase) in crate::sunset_ebony::LIP_CENTRES
                .into_iter()
                .zip([p, 1. - p])
            {
                glow(
                    b,
                    x,
                    crate::sunset_ebony::LIP_Y - 36.,
                    6,
                    color(0xf2a67c),
                    0.05 + 0.07 * phase,
                );
            }
        }
        23 => {
            // Cozy tungsten filament breathing in the twin Hi-Fi VU lightboxes + jewel pilot dot.
            let p1 = 0.5 + 0.5 * (t * 1.35).sin();
            let p2 = 0.5 + 0.5 * (t * 1.35 + 1.1).sin();
            glow(b, 681., 86., 24, color(0xffcf88), 0.035 + 0.045 * p1);
            glow(b, 826., 86., 24, color(0xffcf88), 0.035 + 0.045 * p2);
            glow(b, 81., 24., 6, color(0xf66c4e), 0.09 + 0.10 * p1);
        }
        24 => {
            // A very low amber backlight stays inside the RAM strip. No moving glare.
            let pulse = 0.018 + 0.012 * (t * 1.2).sin();
            for x in (454..544).step_by(10) {
                glow(b, x as f32, 325., 7, color(0xef9847), pulse);
            }
        }
        _ => {}
    }
}
#[test]
fn effects_animate_only_the_supported_themes() {
    for (id, _) in crate::skins::variants() {
        let mut a = Canvas::frame(0x181c24);
        let mut b = Canvas::frame(0x181c24);
        draw(&mut a, id, 0., 100, 9.);
        draw(&mut b, id, 1., 100, 9.);
        if matches!(id, 0 | 1 | 9) {
            assert!(!supported(id));
            let original = Canvas::frame(0x181c24);
            assert!(
                a.bytes() == original.bytes() && b.bytes() == original.bytes(),
                "{id}"
            );
        } else {
            assert!(supported(id));
            assert!(a.bytes() != b.bytes(), "{id}");
        }
    }
}

#[test]
fn animation_time_is_independent_of_sensor_intervals() {
    let mut phase = Phase::default();
    let origin = Instant::now();
    let mut previous = phase.advance(origin);
    for i in 1..=125 {
        let next = phase.advance(origin + std::time::Duration::from_millis(i * 40));
        assert!((next - previous - 0.04).abs() < 0.0001);
        previous = next;
    }
    let after = phase.advance(origin + std::time::Duration::from_secs(25));
    assert!(after - previous <= 0.081);
}
#[test]
fn scenery_stays_inside_the_picture() {
    for (id, x, y) in [(18, 632, 20), (19, 29, 62)] {
        let mut picture = crate::themes_v16::background(id);
        let before = picture.bytes().to_vec();
        for t in [0., 1.4, 3.9, 9.5, 18., 25., 36.] {
            picture.0.data_mut().copy_from_slice(&before);
            draw(&mut picture, id, t, 100, if id == 18 { 9. } else { 22. });
            for (i, (src, dst)) in before
                .as_chunks::<4>()
                .0
                .iter()
                .zip(picture.bytes().as_chunks::<4>().0)
                .enumerate()
            {
                if src != dst {
                    assert!(
                        (x..x + 304).contains(&(i % 960)) && (y..y + 129).contains(&(i / 960)),
                        "{id} at {} {}",
                        i % 960,
                        i / 960
                    );
                }
            }
        }
    }
}
