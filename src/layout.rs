//! One logical coordinate system for drawing, pointer input and native menus.
use crate::{
    editor::{Action::*, Button},
    skins::THEMES,
};

pub const WIDTH: i32 = 1168;
pub const HEIGHT: i32 = 668;
const GAP: i32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub scale: f32,
    pub width: i32,
    pub height: i32,
    pub gallery: Gallery,
}

impl Layout {
    pub fn new(w: i32, h: i32) -> Self {
        let scale = (w as f32 / WIDTH as f32).min(h as f32 / HEIGHT as f32);
        let width = (w as f32 / scale).round() as i32;
        let height = (h as f32 / scale).round() as i32;
        Self {
            scale,
            width,
            height,
            gallery: Gallery::new(width, height),
        }
    }
    pub fn logical(self, x: i32, y: i32) -> (i32, i32) {
        let unit = |n| ((n as f32 + 0.5) / self.scale).floor() as i32;
        (unit(x), unit(y))
    }
    pub fn px(self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    pub fn right(self) -> (i32, i32) {
        (self.width - WIDTH, 0)
    }
    pub fn bottom(self) -> (i32, i32) {
        (0, self.height - HEIGHT)
    }
    pub fn body(self) -> (i32, i32) {
        ((self.width - WIDTH) / 2, (self.height - HEIGHT) / 2)
    }
    pub fn button(self, (action, x, y, w, h): Button) -> Button {
        let (dx, dy) = match action {
            Push => self.bottom(),
            _ if x < 212 => (0, 0),
            // The gallery's back button stays with its breadcrumb.
            _ if y < 54 && x < 400 => (0, 0),
            _ if y < 54 => self.right(),
            _ => self.body(),
        };
        (action, x + dx, y + dy, w, h)
    }
    pub fn touch_preview(self) -> Rect {
        let (dx, dy) = self.body();
        Rect {
            x: self.px(254 + dx),
            y: self.px(88 + dy),
            w: self.px(872),
            h: self.px(327),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gallery {
    pub preview: Rect,
    pub flow: Rect,
    pub columns: usize,
    pub card_w: i32,
    pub card_h: i32,
}

impl Gallery {
    fn new(width: i32, height: i32) -> Self {
        let available = width - 268;
        let side_by_side = width >= 1560;
        let (preview, flow, columns) = if side_by_side {
            // Wide clients have enough space to put the theme list next to the panel.
            let list = (available / 3).min(900);
            let w = ((available - list - 32).min(1392) / 8) * 8;
            let h = w * 3 / 8;
            let x = 234 + (available - w - list - 24) / 2;
            (
                Rect {
                    x,
                    y: (height - h) / 2,
                    w,
                    h,
                },
                Rect {
                    x: x + w + 24,
                    y: 72,
                    w: list,
                    h: height - 144,
                },
                if list >= 570 { 3 } else { 2 },
            )
        } else {
            let w = ((available - 28).min(976) / 8) * 8;
            let h = w * 3 / 8;
            let y = 64 + h + 17;
            let flow = Rect {
                x: 234,
                y,
                w: available,
                h: height - 62 - y,
            };
            let columns = if flow.h >= 460 {
                3
            } else if available >= 1040 {
                5
            } else {
                4
            };
            (
                Rect {
                    x: 212 + (width - 212 - w) / 2,
                    y: 64,
                    w,
                    h,
                },
                flow,
                columns,
            )
        };
        let card_w = (flow.w + GAP) / columns as i32 - GAP;
        let card_h = (card_w - 12) * 3 / 8 + 38;
        let mut gallery = Self {
            preview,
            flow,
            columns,
            card_w,
            card_h,
        };
        let content = gallery.content_height();
        if flow.h > content {
            if side_by_side {
                gallery.flow.y += (flow.h - content) / 2;
            }
            gallery.flow.h = content;
        }
        gallery
    }
    pub fn card(self, i: usize) -> Rect {
        Rect {
            x: (i % self.columns) as i32 * (self.card_w + GAP),
            y: (i / self.columns) as i32 * self.row_step(),
            w: self.card_w,
            h: self.card_h,
        }
    }
    pub fn row_step(self) -> i32 {
        self.card_h + GAP
    }
    pub fn content_height(self) -> i32 {
        THEMES.len().div_ceil(self.columns) as i32 * self.row_step() - GAP + 4
    }
    pub fn max_scroll(self) -> i32 {
        (self.content_height() - self.flow.h).max(0)
    }
}
