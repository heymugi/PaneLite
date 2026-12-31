use crate::{
    canvas::*,
    editor::{Action::*, Button, Editor},
    touch::{Overlay, POWER, Page, Point, TARGETS},
    ui_kit::*,
};
pub const BUTTONS: [Button; 6] = [
    (Accents, 700, 12, 117, 30),
    (ImportClip, 827, 12, 123, 30),
    (TouchOn, 246, 469, 202, 40),
    (Calibrate, 459, 469, 145, 40),
    (TouchControls, 788, 469, 164, 40),
    (TouchBack, 964, 469, 164, 40),
];
pub fn point(layout: crate::layout::Layout, x: i32, y: i32) -> Option<Point> {
    let r = layout.touch_preview();
    r.contains(x, y)
        .then(|| ((x - r.x) * 960 / r.w, (y - r.y) * 360 / r.h))
}
pub fn draw_preview(e: &Editor, u: &mut Ui<'_>) {
    let s = e.hub.get();
    if let Some(v) = s.preview.as_ref() {
        let r = e.layout.touch_preview();
        u.b.blit(r.x, r.y, r.w as u32, r.h as u32, v);
    }
}
pub fn desktop(e: &Editor, b: &mut Canvas, scale: f32) {
    let mut u = Ui::new(b, scale, e.ui_light);
    let p = u.p;
    u.backdrop(e);
    e.draw_mode_button(&mut u);
    u.text("触控测试", 240., 28., 18., UI, 600, p.text, -1);
    u.text(
        "VK03    /    960 × 360",
        340.,
        29.,
        13.,
        NUM,
        500,
        p.text_muted,
        -1,
    );
    u.origin(e.layout.body());
    let t = &e.touch;
    let current = match t.page() {
        Page::Theme => e.current_theme_name(),
        Page::Calibrate(_) => "请在实体屏上依次点按两个圆心",
        Page::Controls => "控制中心",
        _ => "电源演练 · 不执行系统操作",
    };
    u.text(current, 690., 71., 13., UI, 500, p.text_sub, 0);
    u.box_card(248., 82., 884., 339., 11., p.stage_bg, p.border_strong);
    draw_preview(e, &mut u);
    let status = if !t.enabled {
        "实体触控未开启"
    } else if t.status.is_empty() {
        "等待推屏成功后连接触控"
    } else {
        &t.status
    };
    let c = if t.ready && t.reports > 0 {
        p.accent
    } else if t.enabled {
        p.warn
    } else {
        p.text_sub
    };
    u.disk(252., 445., 4., c);
    u.text(
        &status.chars().take(44).collect::<String>(),
        265.,
        445.,
        13.,
        UI,
        500,
        c,
        -1,
    );
    u.text(
        &format!("触点变化   {}    ·    本次启动有效", t.reports),
        1128.,
        445.,
        12.,
        UI,
        400,
        p.text_muted,
        1,
    );
    u.origin((0, 0));
    for (action, x, y, w, h) in BUTTONS.map(|b| e.layout.button(b)) {
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let label = match action {
            Accents if !e.enabled(Accents) => "本主题无特效",
            Accents if e.hub.get().accents => "主题特效 · 开",
            Accents => "主题特效 · 关",
            ImportClip if e.loading.is_some() => "正在处理…",
            ImportClip => "导入 MP4",
            TouchOn if t.enabled => "关闭实体触控",
            TouchOn => "启用实体触控",
            Calibrate if t.reports == 0 || !t.ready => "重新连接触控",
            Calibrate => "重新校准",
            TouchControls => "打开控制中心",
            _ => "回到主题",
        };
        let active = action == TouchOn && !t.enabled
            || action == Accents && e.enabled(Accents) && e.hub.get().accents;
        let over = e.hover == Some(action) && e.enabled(action);
        let bg = if active {
            p.brand_dark
        } else if over {
            p.surface_hover
        } else {
            p.surface
        };
        let c = if !e.enabled(action) {
            p.text_muted
        } else if active {
            p.brand_text
        } else {
            p.text
        };
        u.box_card(
            x,
            y,
            w,
            h,
            9.,
            bg,
            if e.focus == Some(action) {
                p.focus
            } else if active {
                p.brand_border
            } else {
                p.border
            },
        );
        u.text(label, x + w / 2., y + h / 2., 14., UI, 500, c, 0);
    }
    u.origin(e.layout.body());
    u.glass_card(246., 527., 882., 83., 12.);
    u.text("左右滑动切换主题      /      上滑进入控制中心      /      下滑返回      /      10 秒无操作自动收起",267.,552.,14.,UI,550,p.text,-1);
    u.text(
        "按住鼠标拖动预览也能试用。音量、静音与亮度会实际调整，睡眠、重启和关机只演练。",
        267.,
        584.,
        13.,
        UI,
        400,
        p.text_sub,
        -1,
    );
    let suspended = {
        let s = e.hub.get();
        e.enabled(Accents) && s.accents && !s.motion
    };
    let (message, ink) = if !e.note.is_empty() {
        (e.note.clone(), p.warn)
    } else if matches!(t.page(), Page::Calibrate(_)) {
        (
            "请点机箱副屏上的绿点。电脑预览不能代替实体校准，可点「回到主题」退出。".into(),
            p.warn,
        )
    } else if t.enabled && t.ready && t.reports == 0 {
        (
            "尚未收到实际触点。请在机箱副屏上轻点，也可继续使用鼠标预览。".into(),
            p.warn,
        )
    } else if suspended {
        ("主题特效已暂停，打开左侧「动效」可恢复。".into(), p.warn)
    } else if t.ready && t.orientation().is_some() {
        (
            "校准已保存。滑动方向异常时可点「重新校准」。".into(),
            p.accent,
        )
    } else {
        let s = e.hub.get();
        if s.push && s.status != "正在推屏" {
            (s.status.clone(), p.warn)
        } else {
            (
                "首次使用请点「开始推屏」和「启用实体触控」，再按副屏提示校准。".into(),
                p.text_sub,
            )
        }
    };
    u.footer(e);
    u.text(
        &message.chars().take(67).collect::<String>(),
        248.,
        638.,
        13.,
        UI,
        400,
        ink,
        -1,
    );
}

const BG: Ink = 0x0e151e;
const TILE: Ink = 0x1b2633;
const FG: Ink = 0xf2f6fa;
const SUB: Ink = 0x9baec1;
const GREEN: Ink = 0x67e2c0;
const YELLOW: Ink = 0xffcf82;
const RED: Ink = 0xff9387;

fn slider(u: &mut Ui<'_>, y: f32, label: &str, n: Option<u8>, color: Ink) {
    u.fill_round_vgrad(24., y, 522., 136., 22., 0x212f3f, TILE);
    u.text(label, 60., y + 41., 26., UI, 550, FG, -1);
    let txt = n.map_or_else(|| "不可用".into(), |v| format!("{v}%"));
    u.text(&txt, 510., y + 42., 32., UI, 600, color, 1);
    u.fill_round(62., y + 91., 446., 12., 6., 0x3c4d60);
    if let Some(n) = n {
        let fraction = if label == "副屏亮度" {
            (n.saturating_sub(40)) as f32 / 60.
        } else {
            n as f32 / 100.
        };
        let w = fraction * 446.;
        if w > 0. {
            u.fill_round(62., y + 91., w, 12., 6., color)
        }
        u.disk(62. + w, y + 97., 16., TILE);
        u.disk(62. + w, y + 97., 13., color);
    }
}
fn audio_icon(u: &mut Ui<'_>, x: f32, mic: bool, muted: Option<bool>) {
    let c = match muted {
        Some(true) => YELLOW,
        Some(false) => GREEN,
        None => SUB,
    };
    u.fill_round(x - 87., 20., 174., 160., 22., TILE);
    if mic {
        u.stroke_round(x - 9., 48., 18., 33., 9., 3.5, c);
        u.line(x, 91., x, 100., 3., c);
        u.line(x - 9., 100., x + 9., 100., 3., c);
        u.stroke_round(x - 17., 51., 34., 40., 16., 3., c);
        u.rect(x - 21., 45., 42., 22., TILE);
        u.stroke_round(x - 9., 48., 18., 33., 9., 3.5, c);
    } else {
        for ((a, b), (d, e)) in [
            ((-23., 66.), (-14., 66.)),
            ((-14., 66.), (0., 53.)),
            ((0., 53.), (0., 95.)),
            ((0., 95.), (-14., 82.)),
            ((-14., 82.), (-23., 82.)),
            ((-23., 82.), (-23., 66.)),
            ((9., 64.), (14., 74.)),
            ((14., 74.), (9., 84.)),
            ((18., 57.), (25., 74.)),
            ((25., 74.), (18., 91.)),
        ] {
            u.line(x + a, b, x + d, e, 3.5, c);
        }
    }
    if muted == Some(true) {
        u.line(x - 24., 49., x + 24., 97., 5., c)
    }
    let title = match (mic, muted) {
        (true, None) => "无麦克风",
        (false, None) => "无输出",
        (true, Some(true)) => "麦已静音",
        (false, Some(true)) => "已静音",
        (true, _) => "麦克风",
        _ => "扬声器",
    };
    u.text(title, x, 138., 23., UI, 500, c, 0);
}
pub fn panel(b: &mut Canvas, s: Overlay, light: u8) {
    let mut u = Ui::new(b, 1., false);
    u.rect(0., 0., 960., 360., BG);
    let mut hint = "下滑返回   ·   10 秒后自动收起";
    match s.page {
        Page::Theme => return,
        Page::Calibrate(step) => {
            for (i, (x, y)) in TARGETS.into_iter().enumerate() {
                let c = if step == i { GREEN } else { 0x3d4a58 };
                u.disk(x as f32, y as f32, 43., c);
                u.disk(x as f32, y as f32, 38., BG);
                u.disk(x as f32, y as f32, 15., c);
            }
            u.text(
                &format!("触控校准     {} / 2", step + 1),
                480.,
                75.,
                23.,
                UI,
                500,
                SUB,
                0,
            );
            u.text(
                if step == 0 {
                    "轻点左上方绿点"
                } else {
                    "轻点右上方绿点"
                },
                480.,
                189.,
                45.,
                UI,
                600,
                FG,
                0,
            );
            u.text("请用一根手指轻点后抬起", 480., 256., 23., UI, 400, SUB, 0);
            hint = "方向不对时，可在电脑端重新校准";
        }
        Page::Controls => {
            slider(&mut u, 20., "系统音量", s.levels.volume, GREEN);
            slider(
                &mut u,
                180.,
                "副屏亮度",
                Some(s.light.unwrap_or(light)),
                YELLOW,
            );
            audio_icon(&mut u, 657., false, s.levels.speaker);
            audio_icon(&mut u, 849., true, s.levels.mic);
            u.fill_round(570., 196., 366., 120., 22., TILE);
            u.disk(633., 256., 19., RED);
            u.disk(633., 256., 15., TILE);
            u.rect(625., 230., 16., 17., TILE);
            u.line(633., 232., 633., 251., 4., RED);
            u.text("电源演练", 763., 256., 28., UI, 600, FG, 0);
            u.line(885., 245., 896., 256., 3., SUB);
            u.line(896., 256., 885., 267., 3., SUB);
            if s.audio_error {
                hint = "音频操作失败，请检查默认设备"
            }
        }
        Page::Power => {
            u.text("电源演练   /   仅模拟", 480., 33., 23., UI, 500, SUB, 0);
            for (i, label) in POWER.iter().enumerate() {
                let x = 172. + 308. * i as f32;
                let c = [GREEN, YELLOW, RED][i];
                u.fill_round(x - 148., 64., 296., 224., 24., TILE);
                u.disk(x, 139., 29., c);
                u.disk(x, 139., 24., TILE);
                match i {
                    0 => u.disk(x + 13., 126., 26., TILE),
                    1 => {
                        u.line(x + 28., 127., x + 36., 108., 4., c);
                        u.line(x + 28., 127., x + 12., 115., 4., c);
                    }
                    _ => {
                        u.rect(x - 10., 102., 20., 19., TILE);
                        u.line(x, 104., x, 137., 5., c);
                    }
                }
                u.text(label, x, 228., 34., UI, 550, FG, 0);
            }
        }
        Page::Hold(i) => {
            u.text(
                &format!("模拟{}？", POWER[i]),
                480.,
                99.,
                43.,
                UI,
                600,
                FG,
                0,
            );
            u.fill_round(118., 180., 342., 108., 21., TILE);
            u.text("取消", 289., 234., 30., UI, 500, FG, 0);
            u.fill_round(484., 180., 358., 108., 21., 0x44262a);
            if s.percent > 0 {
                u.fill_round(484., 180., 3.58 * s.percent as f32, 108., 18., 0x843c41)
            }
            u.text(
                if s.percent >= 100 {
                    "松开确认"
                } else {
                    "长按 1.5 秒"
                },
                663.,
                234.,
                30.,
                UI,
                600,
                FG,
                0,
            );
            hint = "仅演练   ·   不会改变电脑电源状态";
        }
        Page::Countdown(i) => {
            u.text(
                &format!("模拟{}   ·   {} 秒", POWER[i], s.percent),
                480.,
                99.,
                42.,
                UI,
                600,
                FG,
                0,
            );
            u.fill_round(250., 180., 460., 108., 18., TILE);
            u.text("取消演练", 480., 234., 30., UI, 500, GREEN, 0);
            hint = "仅演练   ·   不会改变电脑电源状态";
        }
        Page::Done(i) => {
            u.text(
                &format!("模拟{}完成", POWER[i]),
                480.,
                163.,
                45.,
                UI,
                550,
                GREEN,
                0,
            );
            hint = "电脑没有执行电源操作";
        }
    }
    u.text(hint, 480., 338., 18., UI, 400, SUB, 0);
    crate::skins::dim(b, light);
}
