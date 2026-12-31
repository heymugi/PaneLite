use crate::stats::Time;

// Nonzero values serve both as saved preferences and Win32 menu command IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    #[default]
    Auto = 1,
    Day = 2,
    Night = 3,
    Sunrise = 4,
    Noon = 5,
    Sunset = 6,
}

impl Mode {
    pub fn choices(style: usize) -> &'static [Self] {
        use Mode::*;
        match style {
            12 | 14 => &[Auto, Day, Night],
            18 | 19 => &[Auto, Sunrise, Day, Noon, Sunset, Night],
            _ => &[],
        }
    }
    pub fn from_code(style: usize, code: u8) -> Option<Self> {
        Self::choices(style)
            .iter()
            .copied()
            .find(|m| *m as u8 == code)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::Sunrise => "日出",
            Self::Day => "白天",
            Self::Noon => "正午",
            Self::Sunset => "日落",
            Self::Night => "夜晚",
        }
    }
    pub fn resolve(self, style: usize, t: Time) -> Self {
        if self != Self::Auto {
            return self;
        }
        if !matches!(style, 18 | 19) {
            return if (7..19).contains(&t.hour) {
                Self::Day
            } else {
                Self::Night
            };
        }
        match t.hour * 60 + t.minute {
            330..420 => Self::Sunrise,
            420..660 | 840..1020 => Self::Day,
            660..840 => Self::Noon,
            1020..1140 => Self::Sunset,
            _ => Self::Night,
        }
    }
    // Only the scene uses a virtual solar hour. Clocks always receive local Time.
    pub fn hour(self, t: Time) -> f32 {
        match self {
            Self::Auto => t.hour as f32 + t.minute as f32 / 60. + t.second as f32 / 3600.,
            Self::Sunrise => 6.25,
            Self::Day => 9.,
            Self::Noon => 12.5,
            Self::Sunset => 18.,
            Self::Night => 22.,
        }
    }
}

#[test]
fn solar_periods_and_overrides_cover_a_local_day() {
    use Mode::*;
    for (minute, expected) in [
        (0, Night),
        (329, Night),
        (330, Sunrise),
        (419, Sunrise),
        (420, Day),
        (659, Day),
        (660, Noon),
        (839, Noon),
        (840, Day),
        (1019, Day),
        (1020, Sunset),
        (1139, Sunset),
        (1140, Night),
        (1439, Night),
    ] {
        let t = Time {
            hour: minute / 60,
            minute: minute % 60,
            ..Time::default()
        };
        for style in [18, 19] {
            assert_eq!(Auto.resolve(style, t), expected);
            for &m in &Mode::choices(style)[1..] {
                assert_eq!(m.resolve(style, t), m);
                assert_eq!(
                    Auto.resolve(
                        style,
                        Time {
                            hour: m.hour(t) as u16,
                            minute: ((m.hour(t).fract() * 60.).round()) as u16,
                            ..t
                        }
                    ),
                    m
                );
            }
        }
        for style in [12, 14] {
            assert_eq!(
                Auto.resolve(style, t),
                if (420..1140).contains(&minute) {
                    Day
                } else {
                    Night
                }
            );
            assert_eq!(Mode::from_code(style, Noon as u8), None);
        }
    }
}
