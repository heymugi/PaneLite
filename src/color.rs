//! 副屏输出色彩校准（3×256 RGB 查找表 + UYVY 饱和度与信号范围）。
//! 仅作用于推屏信号，不影响桌面主题预览的原色呈现。
use serde_json::{Value, json};

pub const GAIN_MIN: u8 = 60;
pub const GAIN_MAX: u8 = 140;
pub const SAT_MIN: u8 = 50;
pub const SAT_MAX: u8 = 150;
pub const GAMMA_MIN: u8 = 70;
pub const GAMMA_MAX: u8 = 140;
pub const STEP: i8 = 5;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ColorProfile {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub sat: u8,
    pub gamma: u8,
    pub full_range: bool,
}

impl Default for ColorProfile {
    fn default() -> Self {
        Self {
            r: 100,
            g: 100,
            b: 100,
            sat: 100,
            gamma: 100,
            full_range: false,
        }
    }
}

pub const PRESETS: [(&str, ColorProfile); 5] = [
    (
        "标准",
        ColorProfile {
            r: 100,
            g: 100,
            b: 100,
            sat: 100,
            gamma: 100,
            full_range: false,
        },
    ),
    (
        "暖白补偿",
        ColorProfile {
            r: 105,
            g: 100,
            b: 90,
            sat: 100,
            gamma: 100,
            full_range: false,
        },
    ),
    (
        "冷白补偿",
        ColorProfile {
            r: 90,
            g: 100,
            b: 105,
            sat: 100,
            gamma: 100,
            full_range: false,
        },
    ),
    (
        "去偏绿",
        ColorProfile {
            r: 105,
            g: 90,
            b: 105,
            sat: 100,
            gamma: 100,
            full_range: false,
        },
    ),
    (
        "通透增强",
        ColorProfile {
            r: 100,
            g: 100,
            b: 100,
            sat: 110,
            gamma: 115,
            full_range: true,
        },
    ),
];

impl ColorProfile {
    pub fn is_default(self) -> bool {
        self == Self::default()
    }
    pub fn preset_index(self) -> Option<usize> {
        PRESETS.iter().position(|(_, p)| *p == self)
    }
    pub fn summary(self) -> &'static str {
        if let Some(i) = self.preset_index() {
            PRESETS[i].0
        } else {
            "自定义"
        }
    }
    pub fn clamped(self) -> Self {
        Self {
            r: self.r.clamp(GAIN_MIN, GAIN_MAX),
            g: self.g.clamp(GAIN_MIN, GAIN_MAX),
            b: self.b.clamp(GAIN_MIN, GAIN_MAX),
            sat: self.sat.clamp(SAT_MIN, SAT_MAX),
            gamma: self.gamma.clamp(GAMMA_MIN, GAMMA_MAX),
            full_range: self.full_range,
        }
    }
    pub fn to_json(self) -> Value {
        json!({
            "r": self.r,
            "g": self.g,
            "b": self.b,
            "sat": self.sat,
            "gamma": self.gamma,
            "full_range": self.full_range,
        })
    }
    pub fn from_json(v: &Value) -> Self {
        let Some(obj) = v.as_object() else {
            return Self::default();
        };
        let get_u8 = |key: &str, default: u8| {
            obj.get(key)
                .and_then(Value::as_u64)
                .and_then(|n| u8::try_from(n).ok())
                .unwrap_or(default)
        };
        Self {
            r: get_u8("r", 100),
            g: get_u8("g", 100),
            b: get_u8("b", 100),
            sat: get_u8("sat", 100),
            gamma: get_u8("gamma", 100),
            full_range: obj
                .get("full_range")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
        .clamped()
    }
}

pub struct ColorLut {
    pub r: [u8; 256],
    pub g: [u8; 256],
    pub b: [u8; 256],
    pub sat: i32,
    pub full_range: bool,
    pub identity: bool,
}

impl ColorLut {
    pub fn from_profile(profile: ColorProfile) -> Self {
        let p = profile.clamped();
        let build = |gain: u8| -> [u8; 256] {
            let mut lut = [0u8; 256];
            let g = gain as f64 / 100.0;
            let exp = p.gamma as f64 / 100.0;
            for (i, slot) in lut.iter_mut().enumerate() {
                let norm = (i as f64 / 255.0).powf(exp);
                let val = (norm * g * 255.0).round().clamp(0.0, 255.0) as u8;
                *slot = val;
            }
            lut
        };
        Self {
            r: build(p.r),
            g: build(p.g),
            b: build(p.b),
            sat: p.sat as i32,
            full_range: p.full_range,
            identity: p.is_default(),
        }
    }
    #[inline(always)]
    pub fn map_rgb(&self, rgb: [u8; 3]) -> [u8; 3] {
        [
            self.r[rgb[0] as usize],
            self.g[rgb[1] as usize],
            self.b[rgb[2] as usize],
        ]
    }
    /// 用于调色页的小色卡预览：在 sRGB 域近似展示增益、Gamma 与饱和度变化。
    pub fn preview_ink(&self, color: u32) -> u32 {
        let [r, g, b] = self.map_rgb([
            ((color >> 16) & 255) as u8,
            ((color >> 8) & 255) as u8,
            (color & 255) as u8,
        ]);
        let (r, g, b) = if self.sat == 100 {
            (r, g, b)
        } else {
            let luma = (77 * r as i32 + 150 * g as i32 + 29 * b as i32) >> 8;
            let adj =
                |c: u8| -> u8 { (luma + ((c as i32 - luma) * self.sat) / 100).clamp(0, 255) as u8 };
            (adj(r), adj(g), adj(b))
        };
        ((r as u32) << 16) | ((g as u32) << 8) | b as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_lut_is_exact_identity() {
        let lut = ColorLut::from_profile(ColorProfile::default());
        assert!(lut.identity);
        for i in 0..=255u8 {
            assert_eq!(lut.map_rgb([i, i, i]), [i, i, i]);
        }
    }

    #[test]
    fn json_roundtrip_clamps_out_of_range_values() {
        let parsed = ColorProfile::from_json(&json!({
            "r": 250,
            "g": 10,
            "b": 95,
            "sat": 200,
            "gamma": 50,
            "full_range": true
        }));
        assert_eq!(
            parsed,
            ColorProfile {
                r: GAIN_MAX,
                g: GAIN_MIN,
                b: 95,
                sat: SAT_MAX,
                gamma: GAMMA_MIN,
                full_range: true,
            }
        );
        assert_eq!(ColorProfile::from_json(&parsed.to_json()), parsed);
    }
}
