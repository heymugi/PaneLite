//! Change only the surface beneath the instruments. Text is always drawn once.
use crate::{
    canvas::{Canvas, Ink, mix},
    effects,
    motion::Motion,
    skins::Renderer,
    stats::Time,
};
use std::time::{Duration, Instant};

pub const DURATION: Duration = Duration::from_millis(800);

pub fn paired(old: usize, new: usize) -> bool {
    matches!((old, new), (12, 13) | (13, 12) | (14, 15) | (15, 14))
}

pub struct PaletteChange {
    previous: Renderer,
    initial: Motion,
    pub start: Instant,
}

impl PaletteChange {
    pub fn new(previous: Renderer, initial: Motion) -> Self {
        Self {
            previous,
            initial,
            start: Instant::now(),
        }
    }

    pub fn duration(&self) -> Duration {
        if matches!(self.previous.theme.id, 18 | 19) {
            Duration::from_millis(1600)
        } else {
            DURATION
        }
    }

    pub fn render(
        &self,
        frame: &mut Canvas,
        current: &Renderer,
        time: Time,
        elapsed: Duration,
        phase: Option<f32>,
    ) {
        // Complete pending data motion without restarting a settled history curve.
        let mut state = self.initial;
        if state.t < 1. {
            let progress = Motion::at(state.from, state.to, elapsed.as_millis() as u64).t;
            state.t += (1. - state.t) * progress;
        }
        let mut hour = current.theme.mode.hour(time);
        let id = if matches!(current.theme.id, 18 | 19) {
            let t = (elapsed.as_secs_f32() / self.duration().as_secs_f32()).min(1.);
            let start = self.previous.theme.mode.hour(time);
            hour = crate::morandi::interpolate_hour(start, hour, t);
            current.animate_at(frame, state, time, hour);
            current.theme.id
        } else {
            let tones = Tones::at(elapsed, matches!(current.theme.id, 13 | 14));
            current.draw_transition(frame, &self.previous, tones, state, time)
        };
        if let Some(t) = phase {
            effects::draw(frame, id, t, current.theme.light, hour);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Tones {
    // 0 = day, 256 = night. Reverse playback follows exactly the same palette.
    night: u32,
}

impl Tones {
    fn at(elapsed: Duration, to_night: bool) -> Self {
        let t = elapsed.min(DURATION).as_secs_f32() / DURATION.as_secs_f32();
        let step = ((1. - (std::f32::consts::PI * t).cos()) * 128.).round() as u32;
        Self {
            night: if to_night { step } else { 256 - step },
        }
    }

    pub fn dark(self) -> bool {
        // The paper and stone backgrounds both reach RGB ~117 here.
        self.night >= 138
    }

    pub fn surface(self, day: Ink, night: Ink) -> Ink {
        mix(day, night, self.night as f32 / 256.)
    }

    // Near mid-grey, increase contrast instead of dissolving opposite ink colors.
    pub fn contrast(self, color: Ink, on_light: Ink, on_dark: Ink) -> Ink {
        let k = if self.dark() {
            (256 - self.night) as f32 / 118.
        } else {
            self.night as f32 / 138.
        };
        mix(color, if self.dark() { on_dark } else { on_light }, k * k)
    }

    pub fn ink(self, color: Ink) -> Ink {
        self.contrast(color, 0x070706, 0xfffdf7)
    }

    pub fn accent(self, color: Ink) -> Ink {
        self.contrast(color, 0x650f06, 0xffd3b8)
    }

    pub fn background(self, out: &mut Canvas, day: &Canvas, night: &Canvas) {
        // Both bases are opaque, including the printed rules and dial engravings.
        let n = self.night;
        for ((dst, &a), &b) in out
            .0
            .data_mut()
            .iter_mut()
            .zip(day.bytes())
            .zip(night.bytes())
        {
            *dst = ((u32::from(a) * (256 - n) + u32::from(b) * n + 128) >> 8) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{skins::Theme, stats::Stats};

    #[test]
    fn only_poster_and_dial_can_transition_between_their_own_palettes() {
        for (a, b) in [(12, 13), (14, 15)] {
            assert!(paired(a, b) && paired(b, a));
        }
        for (a, b) in [
            (18, 19),
            (19, 18),
            (12, 12),
            (13, 14),
            (15, 12),
            (0, 1),
            (9, 12),
        ] {
            assert!(!paired(a, b));
        }
    }

    #[test]
    fn background_is_uniform_and_reversible_with_exact_endpoints() {
        let paper = Canvas::frame(0xf2eee6);
        let rock = Canvas::frame(0x131312);
        let mut out = Canvas::frame(0);
        let mut last = 0;
        for step in 0..=20 {
            let elapsed = Duration::from_millis(step * 40);
            let tones = Tones::at(elapsed, true);
            assert_eq!(tones.night, Tones::at(DURATION - elapsed, false).night);
            assert!(tones.night >= last);
            last = tones.night;
            tones.background(&mut out, &paper, &rock);
            let pixel = &out.bytes()[..4];
            assert_eq!(pixel[3], 255);
            assert!(out.bytes().as_chunks::<4>().0.iter().all(|p| p == pixel));
            if step == 0 {
                assert!(out.bytes() == paper.bytes());
            }
            if step == 20 {
                assert!(out.bytes() == rock.bytes());
            }
        }
        assert_eq!(Tones::at(DURATION * 2, true).night, 256);
        assert_eq!(Tones::at(DURATION * 2, false).night, 0);
    }

    #[test]
    fn foreground_keeps_contrast_as_the_background_changes() {
        for night in 0..=256 {
            let tones = Tones { night };
            let ink = tones.ink(if tones.dark() { 0x87837c } else { 0x736e64 });
            let background = tones.surface(0xede8df, 0x141517);
            let green = |c: Ink| ((c >> 8) & 255) as u8;
            assert!(green(ink).abs_diff(green(background)) > 70);
        }
    }

    #[test]
    fn both_directions_match_the_original_themes_and_share_the_same_midpoint() {
        let stats = Stats {
            cpu: Some(42),
            gpu: Some(57),
            cpu_temp: Some(49),
            ..Default::default()
        };
        let time = Time {
            hour: 7,
            day: 1,
            month: 1,
            ..Default::default()
        };
        let render = |id| {
            Renderer::new(Theme {
                id,
                light: 80,
                ..Default::default()
            })
        };
        let mut actual = Canvas::frame(0);
        let mut expected = Canvas::frame(0);
        for (day, night) in [(12, 13), (15, 14)] {
            let dusk = PaletteChange::new(render(day), Motion::still(stats));
            let dawn = PaletteChange::new(render(night), Motion::still(stats));
            let paper = &dusk.previous;
            let dark = &dawn.previous;
            for (change, target, original) in [(&dusk, dark, paper), (&dawn, paper, dark)] {
                change.render(&mut actual, target, time, Duration::ZERO, None);
                original.render(&mut expected, stats, time);
                assert!(actual.bytes() == expected.bytes());
                change.render(&mut actual, target, time, DURATION, None);
                target.render(&mut expected, stats, time);
                assert!(actual.bytes() == expected.bytes());
            }
            dusk.render(&mut actual, dark, time, DURATION / 2, None);
            dawn.render(&mut expected, paper, time, DURATION / 2, None);
            assert!(actual.bytes() == expected.bytes());
        }
    }
}
