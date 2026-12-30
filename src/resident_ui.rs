//! 硬件概览、设备管理、副屏调色、CPU 温度服务与常驻设置页（全面支持深色 & 米白亮色双主题）。
use crate::{
    canvas::*,
    editor::{
        Action::{self, *},
        Button, Editor, View,
    },
    resident, thermal,
    ui_kit::*,
};
use std::time::Instant;

pub const HOME_CONTROLS: [Button; 1] = [(Devices, 854, 12, 100, 30)];

pub const DEVICE_CONTROLS: [Button; 2] =
    [(Check, 1010, 82, 118, 32), (OpenDevice, 236, 146, 312, 344)];

pub const CONTROLS: [Button; 6] = [
    (Login, 236, 118, 512, 76),
    (Auto, 236, 194, 512, 76),
    (Silent, 236, 270, 512, 76),
    (CloseTray, 236, 346, 512, 76),
    (SensorDetails, 620, 474, 108, 34),
    (Check, 788, 366, 336, 36),
];

pub const SENSOR_CONTROLS: [Button; 3] = [
    (Manage, 980, 314, 136, 36),
    (RunOnce, 826, 314, 138, 36),
    (FanSession, 980, 490, 136, 36),
];

pub const COLOR_CONTROLS: [Button; 17] = [
    (ColorPreset(0), 256, 94, 122, 34),
    (ColorPreset(1), 388, 94, 122, 34),
    (ColorPreset(2), 520, 94, 122, 34),
    (ColorPreset(3), 652, 94, 122, 34),
    (ColorPreset(4), 784, 94, 122, 34),
    (ColorReset, 1014, 94, 110, 34),
    (ColorStep(0, false), 896, 178, 36, 30),
    (ColorStep(0, true), 1088, 178, 36, 30),
    (ColorStep(1, false), 896, 226, 36, 30),
    (ColorStep(1, true), 1088, 226, 36, 30),
    (ColorStep(2, false), 896, 274, 36, 30),
    (ColorStep(2, true), 1088, 274, 36, 30),
    (ColorStep(3, false), 896, 322, 36, 30),
    (ColorStep(3, true), 1088, 322, 36, 30),
    (ColorStep(4, false), 896, 370, 36, 30),
    (ColorStep(4, true), 1088, 370, 36, 30),
    (ColorRange, 256, 422, 868, 46),
];

fn draw_hw_icon(u: &mut Ui<'_>, kind: u8, x: f32, y: f32, tint: Ink) {
    let p = u.p;
    let bg = if p.light {
        mix(tint, p.surface, 0.86)
    } else {
        mix(tint, p.main_bg, 0.84)
    };
    let bd = if p.light {
        mix(tint, p.border, 0.68)
    } else {
        mix(tint, p.border, 0.65)
    };
    u.box_card(x, y, 28., 28., 8., bg, bd);
    let (cx, cy) = (x + 14., y + 14.);
    match kind {
        0 => {
            u.stroke_round(cx - 4.5, cy - 4.5, 9., 9., 1.8, 1.2, tint);
            u.fill_round(cx - 1.8, cy - 1.8, 3.6, 3.6, 0.8, tint);
            for d in [-2.2, 2.2] {
                u.line(cx + d, cy - 7., cx + d, cy - 4.5, 1.1, tint);
                u.line(cx + d, cy + 4.5, cx + d, cy + 7., 1.1, tint);
                u.line(cx - 7., cy + d, cx - 4.5, cy + d, 1.1, tint);
                u.line(cx + 4.5, cy + d, cx + 7., cy + d, 1.1, tint);
            }
        }
        1 => {
            u.stroke_round(cx - 7., cy - 4.5, 14., 9., 2., 1.2, tint);
            u.disk(cx - 2.5, cy, 2.2, tint);
            u.disk(cx + 3., cy, 2.2, p.text_sub);
        }
        2 => {
            u.stroke_round(cx - 6.5, cy - 6.5, 13., 13., 2., 1.2, tint);
            u.stroke_round(cx - 3.5, cy - 3.5, 5., 5., 1., 1.1, p.text);
            u.line(cx + 3.5, cy - 3.5, cx + 3.5, cy + 3.5, 1.3, tint);
        }
        3 => {
            u.stroke_round(cx - 7., cy - 3.5, 14., 7., 1.5, 1.2, tint);
            for dx in [-4., -1.3, 1.4, 4.] {
                u.line(cx + dx, cy - 1.2, cx + dx, cy + 1.2, 1.4, p.text);
            }
        }
        4 => {
            u.stroke_round(cx - 7., cy - 5.5, 14., 9., 1.8, 1.2, tint);
            u.line(cx, cy + 3.5, cx, cy + 6.2, 1.3, tint);
            u.line(cx - 3.5, cy + 6.2, cx + 3.5, cy + 6.2, 1.3, tint);
        }
        _ => {
            u.stroke_round(cx - 6.5, cy - 5.5, 13., 11., 2., 1.2, tint);
            u.line(cx - 6., cy + 1.5, cx + 6., cy + 1.5, 1.1, p.border_strong);
            u.disk(cx + 3.5, cy + 3.6, 1.3, p.accent);
        }
    }
}

/// 设备管理页（类似 Myth.Cool 的多设备卡片入口，点击设备卡片进入对应主题瀑布流配置）。
pub fn paint_devices(e: &Editor, b: &mut Canvas, scale: f32) {
    let (status, push, waiting) = {
        let s = e.hub.get();
        (s.status.clone(), s.push, s.parked)
    };
    let live = push && !waiting && status == "正在推屏";
    let mut u = Ui::new(b, scale, e.ui_light);
    let p = u.p;
    u.backdrop();
    draw_sidebar(e, &mut u);
    u.hline(212., 54., 956., p.border);
    u.text("设备管理", 236., 27., 15.5, UI, 600, p.text, -1);
    u.text(
        "选择屏显设备以管理主题、壁纸与输出参数",
        316.,
        27.5,
        12.,
        UI,
        400,
        p.text_muted,
        -1,
    );
    tray_button(e, &mut u);

    // 顶部设备状态与只读检测横幅条
    u.glass_card(236., 72., 908., 52., 12.);
    u.disk(258., 98., 3.5, if live { p.accent } else { p.brand });
    let banner = if live {
        "Valkyrie VK03 正在推屏中 · 点击下方设备卡片可随时切换主题或壁纸"
    } else if status != "仅预览" {
        &status
    } else {
        "当前支持瓦尔基里 VK03（MCVKC03 360×960），未接副屏也可离线预览全部主题"
    };
    u.text(&clip(banner, 58), 270., 98., 12.5, UI, 400, p.text_sub, -1);
    {
        let (_, x, y, w, h) = DEVICE_CONTROLS[0];
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let hov = e.hover == Some(Check);
        if e.focus == Some(Check) {
            u.stroke_round(x - 2., y - 2., w + 4., h + 4., 9., 1.5, p.focus);
        }
        u.box_card(
            x,
            y,
            w,
            h,
            8.,
            if hov {
                mix(p.brand_dark, 0xffffff, 0.08)
            } else {
                p.brand_dark
            },
            p.brand_border,
        );
        u.text(
            if push {
                "立即重连"
            } else {
                "只读检测设备"
            },
            x + w * 0.5,
            y + h * 0.5,
            12.,
            UI,
            600,
            p.brand_text,
            0,
        );
    }

    // 主设备大卡片：Valkyrie VK03 (360×960)
    {
        let (_, x, y, w, h) = DEVICE_CONTROLS[1];
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let hov = e.hover == Some(OpenDevice);
        let foc = e.focus == Some(OpenDevice);
        if foc {
            u.stroke_round(x - 2., y - 2., w + 4., h + 4., 16., 1.5, p.focus);
        }
        if hov {
            u.fill_round_vgrad(x, y, w, h, 14., p.active_top, p.active_bot);
            u.stroke_round(x + 0.5, y + 0.5, w - 1., h - 1., 14., 1.5, p.brand);
        } else {
            u.glass_card(x, y, w, h, 14.);
        }

        // 状态小胶囊（右上角）
        let (st_col, st_txt, st_bg) = if live {
            (p.accent, "推屏中", mix(p.accent, p.surface, 0.85))
        } else if waiting {
            (p.warn, "等待重连", mix(p.warn, p.surface, 0.85))
        } else {
            (p.brand_text, "就绪 / 预览", p.brand_dark)
        };
        u.fill_round(x + w - 98., y + 18., 80., 24., 12., st_bg);
        u.disk(x + w - 84., y + 30., 3., st_col);
        u.text(st_txt, x + w - 50., y + 30., 11., UI, 600, st_col, 0);

        // 副屏精致线框示意图（8:3 宽屏机身轮廓）
        let (mx, my, mw, mh) = (x + 56., y + 72., 200., 84.);
        u.box_card(mx, my, mw, mh, 12., p.stage_bg, p.border_strong);
        u.stroke_round(
            mx + 6.,
            my + 6.,
            mw - 12.,
            mh - 12.,
            7.,
            1.0,
            p.brand_border,
        );
        u.text(
            "960 × 360",
            mx + mw * 0.5,
            my + 34.,
            15.,
            NUM,
            600,
            0xf3f5f9,
            0,
        );
        u.text(
            e.current_theme_name(),
            mx + mw * 0.5,
            my + 58.,
            11.5,
            UI,
            500,
            DARK.accent,
            0,
        );

        // 设备型号与参数
        u.text(
            "Valkyrie VK03 显示设备",
            x + 24.,
            y + 190.,
            16.,
            UI,
            600,
            p.text,
            -1,
        );
        u.text(
            "6.2 英寸副屏  ·  MCVKC03  ·  360×960 UYVY",
            x + 24.,
            y + 216.,
            11.5,
            NUM,
            400,
            p.text_sub,
            -1,
        );
        u.hline(x + 24., y + 242., w - 48., p.border);
        u.text(
            "当前主题",
            x + 24.,
            y + 264.,
            11.5,
            UI,
            400,
            p.text_muted,
            -1,
        );
        u.text(
            e.current_theme_name(),
            x + w - 24.,
            y + 264.,
            12.,
            UI,
            600,
            p.text,
            1,
        );
        u.text(
            "内置主题库",
            x + 24.,
            y + 288.,
            11.5,
            UI,
            400,
            p.text_muted,
            -1,
        );
        u.text(
            "12 套 · 瀑布流管理",
            x + w - 24.,
            y + 288.,
            12.,
            UI,
            500,
            p.text_sub,
            1,
        );

        // 底部进入配置 CTA 胶囊
        u.fill_round(x + 24., y + h - 46., w - 48., 32., 8., p.brand_dark);
        u.text(
            "进入主题与画面配置  →",
            x + w * 0.5,
            y + h - 30.,
            12.5,
            UI,
            600,
            p.brand_text,
            0,
        );
    }

    // 扩展占位卡片：更多屏显设备（为多设备开源路线预留清晰位置）
    {
        let (x, y, w, h) = (566., 146., 312., 344.);
        u.box_card(x, y, w, h, 14., p.surface_tile, p.border);
        let (cx, cy) = (x + w * 0.5, y + 114.);
        u.box_card(cx - 28., cy - 28., 56., 56., 16., p.surface, p.border);
        u.line(cx - 10., cy, cx + 10., cy, 2.0, p.text_muted);
        u.line(cx, cy - 10., cx, cy + 10., 2.0, p.text_muted);
        u.text(
            "更多屏显设备扩展中",
            cx,
            y + 190.,
            15.,
            UI,
            600,
            p.text_sub,
            0,
        );
        u.text(
            "规划兼容更多 345F:9132 尺寸变体、",
            cx,
            y + 220.,
            12.,
            UI,
            400,
            p.text_muted,
            0,
        );
        u.text(
            "瓦尔基里水冷屏与 WinUSB 设备。",
            cx,
            y + 242.,
            12.,
            UI,
            400,
            p.text_muted,
            0,
        );
        u.text(
            "开源社区欢迎提交设备 --probe 报告",
            cx,
            y + 292.,
            11.5,
            UI,
            500,
            p.brand_text,
            0,
        );
    }

    u.hline(212., 616., 956., p.border);
    if e.note.is_empty() {
        u.text(
            "点击 Valkyrie VK03 卡片即可进入瀑布流主题管理；左侧栏可随时启停推屏与调色。",
            236.,
            642.,
            12.,
            UI,
            400,
            p.text_muted,
            -1,
        );
    } else {
        u.text(&clip(&e.note, 68), 236., 642., 12., UI, 500, p.warn, -1);
    }
}

pub fn paint_home(e: &Editor, b: &mut Canvas, scale: f32) {
    let hw = crate::sysinfo::hardware();
    let stats = e.hub.get().stats;
    let mut u = Ui::new(b, scale, e.ui_light);
    let p = u.p;
    u.backdrop();
    draw_sidebar(e, &mut u);
    u.hline(212., 54., 956., p.border);
    u.text("硬件概览", 236., 27., 15.5, UI, 600, p.text, -1);
    u.text(
        "本机配置一览与实时温度监控",
        316.,
        27.5,
        12.,
        UI,
        400,
        p.text_muted,
        -1,
    );

    // 顶栏右侧快捷入口：进入设备管理
    {
        let (_, x, y, w, h) = HOME_CONTROLS[0];
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let hover = e.hover == Some(Devices);
        if e.focus == Some(Devices) {
            u.stroke_round(x - 2., y - 2., w + 4., h + 4., 9., 1.5, p.focus);
        }
        u.box_card(
            x,
            y,
            w,
            h,
            8.,
            if hover {
                mix(p.brand_dark, 0xffffff, 0.08)
            } else {
                p.brand_dark
            },
            p.brand_border,
        );
        u.text(
            "设备管理",
            x + w * 0.5,
            y + h * 0.5,
            12.5,
            UI,
            600,
            p.brand_text,
            0,
        );
    }
    tray_button(e, &mut u);

    // 左侧 2×3 现代 Bento 硬件配置瓷砖网格（x = 236..776, y = 74..598）
    let gpu_sub = match (stats.vram_total, stats.core) {
        (Some(v), Some(mhz)) => format!("显存 {:.1} GiB  ·  核心 {mhz} MHz", v as f64 / 1024.0),
        (Some(v), None) => format!("显存 {:.1} GiB", v as f64 / 1024.0),
        (None, Some(mhz)) => format!("当前核心 {mhz} MHz"),
        (None, None) if stats.cooling.shared_data_ready => "HWiNFO 通用传感器已连".into(),
        _ => "系统显示适配器".into(),
    };
    let tile_w = 264.;
    let tile_h = 166.;
    let gap = 12.;

    // 0: CPU
    {
        let (x, y) = (236., 74.);
        u.glass_card(x, y, tile_w, tile_h, 12.);
        draw_hw_icon(&mut u, 0, x + 18., y + 18., p.brand);
        u.text("处理器", x + 56., y + 32., 12., UI, 600, p.text_sub, -1);
        u.text(
            "CPU",
            x + tile_w - 18.,
            y + 32.,
            11.,
            NUM,
            500,
            p.text_muted,
            1,
        );
        u.text(
            &clip(&hw.cpu_name, 26),
            x + 18.,
            y + 80.,
            14.5,
            UI,
            600,
            p.text,
            -1,
        );
        u.text(
            &clip(&hw.cpu_sub, 30),
            x + 18.,
            y + 108.,
            12.,
            UI,
            400,
            p.text_sub,
            -1,
        );
        let freq_line = match (stats.cpu_mhz, stats.cpu) {
            (Some(m), Some(u_pct)) => format!("实时 {m} MHz  ·  负载 {u_pct}%"),
            (Some(m), None) => format!("实时频率 {m} MHz"),
            _ => "原生只读 · 零轮询".into(),
        };
        u.text(
            &freq_line,
            x + 18.,
            y + 140.,
            11.5,
            NUM,
            500,
            p.text_muted,
            -1,
        );
    }

    // 1: GPU
    {
        let (x, y) = (236. + tile_w + gap, 74.);
        u.glass_card(x, y, tile_w, tile_h, 12.);
        draw_hw_icon(&mut u, 1, x + 18., y + 18., p.accent);
        u.text("图形处理器", x + 56., y + 32., 12., UI, 600, p.text_sub, -1);
        u.text(
            "GPU",
            x + tile_w - 18.,
            y + 32.,
            11.,
            NUM,
            500,
            p.text_muted,
            1,
        );
        u.text(
            &clip(&hw.gpu_name, 26),
            x + 18.,
            y + 80.,
            14.5,
            UI,
            600,
            p.text,
            -1,
        );
        u.text(
            &clip(&gpu_sub, 30),
            x + 18.,
            y + 108.,
            12.,
            UI,
            400,
            p.text_sub,
            -1,
        );
        let gpu_line = match (stats.gpu, stats.power) {
            (Some(g), Some(w)) => format!("负载 {g}%  ·  实时功耗 {w} W"),
            (Some(g), None) => format!("当前负载 {g}%"),
            _ => "NVML / HWiNFO 自动采集".into(),
        };
        u.text(
            &gpu_line,
            x + 18.,
            y + 140.,
            11.5,
            NUM,
            500,
            p.text_muted,
            -1,
        );
    }

    // 2: 主板
    {
        let (x, y) = (236., 74. + tile_h + gap);
        u.glass_card(x, y, tile_w, tile_h, 12.);
        draw_hw_icon(&mut u, 2, x + 18., y + 18., 0x8b5cf6);
        u.text("主板", x + 56., y + 32., 12., UI, 600, p.text_sub, -1);
        u.text(
            "BOARD",
            x + tile_w - 18.,
            y + 32.,
            11.,
            NUM,
            500,
            p.text_muted,
            1,
        );
        let (line1, line2) = if hw.board_name.chars().count() > 24 {
            let cut = hw
                .board_name
                .char_indices()
                .nth(24)
                .map(|(i, _)| i)
                .unwrap_or(hw.board_name.len());
            let split = hw.board_name[..cut].rfind(' ').unwrap_or(cut);
            (hw.board_name[..split].trim(), hw.board_name[split..].trim())
        } else {
            (hw.board_name.as_str(), "")
        };
        u.text(line1, x + 18., y + 76., 13.5, UI, 600, p.text, -1);
        if !line2.is_empty() {
            u.text(&clip(line2, 26), x + 18., y + 98., 13., UI, 600, p.text, -1);
        }
        u.text(
            &clip(&hw.board_sub, 34),
            x + 18.,
            y + 138.,
            11.5,
            UI,
            400,
            p.text_muted,
            -1,
        );
    }

    // 3: 内存
    {
        let (x, y) = (236. + tile_w + gap, 74. + tile_h + gap);
        u.glass_card(x, y, tile_w, tile_h, 12.);
        draw_hw_icon(&mut u, 3, x + 18., y + 18., p.warn);
        u.text("系统内存", x + 56., y + 32., 12., UI, 600, p.text_sub, -1);
        u.text(
            "RAM",
            x + tile_w - 18.,
            y + 32.,
            11.,
            NUM,
            500,
            p.text_muted,
            1,
        );
        u.text(
            &clip(&hw.ram_summary, 28),
            x + 18.,
            y + 76.,
            14.,
            UI,
            600,
            p.text,
            -1,
        );
        for (i, stick) in hw.ram_sticks.iter().take(3).enumerate() {
            u.text(
                &clip(stick, 32),
                x + 18.,
                y + 104. + i as f32 * 20.,
                11.5,
                NUM,
                400,
                p.text_sub,
                -1,
            );
        }
    }

    // 4: 显示器
    {
        let (x, y) = (236., 74. + (tile_h + gap) * 2.);
        u.glass_card(x, y, tile_w, tile_h, 12.);
        draw_hw_icon(&mut u, 4, x + 18., y + 18., 0x0ea5e9);
        u.text("主显示器", x + 56., y + 32., 12., UI, 600, p.text_sub, -1);
        u.text(
            "DISPLAY",
            x + tile_w - 18.,
            y + 32.,
            11.,
            NUM,
            500,
            p.text_muted,
            1,
        );
        u.text(
            &clip(&hw.display_name, 26),
            x + 18.,
            y + 80.,
            14.5,
            UI,
            600,
            p.text,
            -1,
        );
        u.text(
            &clip(&hw.display_sub, 30),
            x + 18.,
            y + 110.,
            13.,
            NUM,
            500,
            p.brand_text,
            -1,
        );
        u.text(
            "副屏目标 · VK03 960×360",
            x + 18.,
            y + 140.,
            11.5,
            NUM,
            400,
            p.text_muted,
            -1,
        );
    }

    // 5: 存储设备
    {
        let (x, y) = (236. + tile_w + gap, 74. + (tile_h + gap) * 2.);
        u.glass_card(x, y, tile_w, tile_h, 12.);
        draw_hw_icon(&mut u, 5, x + 18., y + 18., 0x0284c7);
        u.text("存储设备", x + 56., y + 32., 12., UI, 600, p.text_sub, -1);
        u.text(
            "DISK",
            x + tile_w - 18.,
            y + 32.,
            11.,
            NUM,
            500,
            p.text_muted,
            1,
        );
        let sum = if hw.storage_summary.is_empty() {
            "本地固定磁盘"
        } else {
            &hw.storage_summary
        };
        u.text(&clip(sum, 28), x + 18., y + 74., 12.5, UI, 600, p.text, -1);
        for (i, disk) in hw.disks.iter().take(3).enumerate() {
            let dy = y + 102. + i as f32 * 20.;
            u.disk(x + 22., dy, 2.2, p.accent);
            u.text(&clip(disk, 28), x + 32., dy, 11.5, NUM, 400, p.text_sub, -1);
        }
    }

    // 右上卡：实时传感器
    u.glass_card(792., 74., 354., 256., 12.);
    u.text("实时传感器", 812., 96., 13., UI, 600, p.text, -1);
    let src_tag = if stats.cooling.shared_data_ready {
        ("HWiNFO 已连", p.accent)
    } else if e.service && stats.cpu_temp.is_some() {
        ("只读服务直连", p.accent)
    } else {
        ("系统计数", p.text_muted)
    };
    u.text(src_tag.0, 1126., 96., 11., UI, 500, src_tag.1, 1);

    let fmt_opt =
        |v: Option<u32>, unit: &str| v.map_or_else(|| "—".into(), |n| format!("{n} {unit}"));
    let vcore_str = stats
        .vid
        .or(stats.cooling.vcore)
        .map_or_else(|| "—".into(), |mv| format!("{:.3} V", mv as f64 / 1000.0));
    let sensors = [
        ("CPU 频率", fmt_opt(stats.cpu_mhz, "MHz")),
        ("CPU 占用", fmt_opt(stats.cpu, "%")),
        ("CPU 功耗", fmt_opt(stats.cpu_w, "W")),
        ("CPU 电压", vcore_str),
        ("GPU 频率", fmt_opt(stats.core, "MHz")),
        ("显存频率", fmt_opt(stats.mem_clock, "MHz")),
        ("GPU 功耗", fmt_opt(stats.power, "W")),
        ("内存占用", fmt_opt(stats.ram, "%")),
    ];
    for (i, (label, val)) in sensors.into_iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let bx = 810. + col as f32 * 164.;
        let by = 118. + row as f32 * 50.;
        u.fill_round(bx, by, 154., 42., 8., p.surface_tile);
        u.text(label, bx + 12., by + 13., 10.5, UI, 400, p.text_muted, -1);
        let has = val != "—";
        u.text(
            &val,
            bx + 12.,
            by + 30.,
            13.5,
            NUM,
            600,
            if has { p.text } else { p.text_muted },
            -1,
        );
    }

    // 右下卡：温度监控
    u.glass_card(792., 344., 354., 254., 12.);
    u.text("温度监控", 812., 366., 13., UI, 600, p.text, -1);
    let fan_text = match (stats.cooling.cpu_fan, stats.rpm) {
        (Some(c), Some(g)) => format!("CPU {c} · GPU {g} RPM"),
        (Some(c), None) => format!("CPU 风扇 {c} RPM"),
        (None, Some(g)) => format!("GPU 风扇 {g} RPM"),
        (None, None) => "安全只读采样".into(),
    };
    u.text(&fan_text, 1126., 366., 11., NUM, 500, p.text_muted, 1);

    let (fourth_label, fourth_val) = if stats.cooling.drive.is_some() {
        ("硬盘温度", stats.cooling.drive)
    } else if stats.mem_temp.is_some() {
        ("显存温度", stats.mem_temp)
    } else if stats.cooling.hotspot.is_some() {
        ("显卡热点", stats.cooling.hotspot)
    } else {
        ("硬盘温度", None)
    };
    let temps = [
        ("处理器温度", stats.cpu_temp, 100.0f32),
        ("显卡温度", stats.temp, 100.0f32),
        ("主板温度", stats.cooling.board, 90.0f32),
        (fourth_label, fourth_val, 90.0f32),
    ];
    for (i, (label, val, max_c)) in temps.into_iter().enumerate() {
        let ty = 398. + i as f32 * 49.;
        u.text(label, 812., ty + 6., 12.5, UI, 500, p.text_sub, -1);
        let (left_c, right_c, vstr, ratio) = match val {
            Some(t) => {
                let (l, r) = if t >= 78 {
                    (0xf59e0b, 0xdc2626)
                } else if t >= 60 {
                    (p.accent, p.warn)
                } else {
                    (p.brand, p.accent)
                };
                (l, r, format!("{t} °C"), (t as f32 / max_c).clamp(0.08, 1.0))
            }
            None => (p.text_muted, p.text_muted, "—".into(), 0.0),
        };
        u.text(&vstr, 1126., ty + 6., 14., NUM, 600, right_c, 1);
        let (bx, by, bw, bh) = (812., ty + 24., 314., 8.);
        u.fill_round(bx, by, bw, bh, 4., p.surface_tile);
        if ratio > 0.0 {
            let fw = (bw * ratio).max(12.);
            u.fill_round_hgrad(bx, by, fw, bh, 4., left_c, right_c);
        }
    }

    u.hline(212., 616., 956., p.border);
    if e.note.is_empty() {
        let hint = if stats.cooling.shared_data_ready {
            "HWiNFO 共享内存已就绪。点左侧「设备管理」进入副屏主题配置，或直接左下角开始推屏。"
        } else {
            "开启 HWiNFO64 Shared Memory Support 可补充主板、硬盘温度与 AMD/核显读数。"
        };
        u.text(hint, 236., 642., 12., UI, 400, p.text_muted, -1);
    } else {
        u.text(&clip(&e.note, 68), 236., 642., 12., UI, 500, p.warn, -1);
    }
}

fn sensor_button(e: &Editor, u: &mut Ui<'_>, button: Button, label: &str, danger: bool) {
    let p = u.p;
    let (action, x, y, w, h) = button;
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    if e.focus == Some(action) {
        u.stroke_round(x - 2., y - 2., w + 4., h + 4., 9., 1.5, p.focus);
    }
    let (bg, border, text) = if danger {
        (p.danger_bg, p.danger_border, p.danger_fg)
    } else {
        (p.brand_dark, p.brand_border, p.brand_text)
    };
    let bg = if e.hover == Some(action) {
        mix(bg, if p.light { 0x000000 } else { 0xffffff }, 0.06)
    } else {
        bg
    };
    u.box_card(x, y, w, h, 8., bg, border);
    u.text(label, x + w * 0.5, y + h * 0.5, 12.5, UI, 600, text, 0);
}

pub fn paint_temperature(e: &Editor, b: &mut Canvas, scale: f32) {
    let stats = e.hub.get().stats;
    let mut u = Ui::new(b, scale, e.ui_light);
    let p = u.p;
    u.backdrop();
    draw_sidebar(e, &mut u);
    u.hline(212., 54., 956., p.border);
    u.text("CPU 温度服务", 236., 27., 15., UI, 600, p.text, -1);
    u.text(
        "传感器读数与服务管理",
        369.,
        27.,
        12.,
        UI,
        400,
        p.text_muted,
        -1,
    );
    tray_button(e, &mut u);

    let cards = [
        ("CPU 封装温度", stats.cpu_temp, "°C"),
        ("CPU 封装功耗", stats.cpu_w, "W"),
        ("CPU 风扇转速", stats.cooling.cpu_fan, "RPM"),
    ];
    for (i, (label, value, unit)) in cards.into_iter().enumerate() {
        let x = 236. + i as f32 * 308.;
        u.glass_card(x, 78., 292., 128., 12.);
        u.text(label, x + 20., 108., 13., UI, 500, p.text_sub, -1);
        let text = value.map_or_else(|| "—".into(), |n| n.to_string());
        u.text(&text, x + 20., 160., 34., NUM, 600, p.text, -1);
        u.text(
            unit,
            x + 270.,
            166.,
            14.,
            NUM,
            600,
            if value.is_some() {
                p.accent
            } else {
                p.text_muted
            },
            1,
        );
    }

    u.glass_card(236., 228., 908., 160., 12.);
    u.text("温度与功耗", 256., 257., 15., UI, 600, p.text, -1);
    let problem = thermal::problem();
    let state = if let Some(error) = problem {
        error
    } else if e.service && stats.cpu_temp.is_some() {
        "已安装，正在读取 CPU 温度。"
    } else if e.service {
        "已安装，等待传感器读数。"
    } else if stats.cooling.shared_data_ready && stats.cpu_temp.is_some() {
        "已通过 HWiNFO 共享内存读取温度与功耗（通用只读回退）。"
    } else if stats.cpu_temp.is_some() {
        "单次授权已启用，退出轻屏后结束。"
    } else {
        "未安装服务。可单次授权、安装服务，或开启 HWiNFO 共享内存通用读取。"
    };
    u.text(
        state,
        256.,
        287.,
        13.,
        UI,
        500,
        if problem.is_some() {
            p.warn
        } else {
            p.text_sub
        },
        -1,
    );
    u.text(
        "内置温度服务仅支持 Intel + PawnIO；AMD 处理器与其他显卡可配合 HWiNFO 共享内存读取。",
        256.,
        326.,
        12.,
        UI,
        400,
        p.text_sub,
        -1,
    );
    u.text(
        "单次启用、安装或卸载都需要管理员确认。",
        256.,
        350.,
        12.,
        UI,
        400,
        p.text_muted,
        -1,
    );
    sensor_button(
        e,
        &mut u,
        SENSOR_CONTROLS[0],
        if e.service {
            "卸载服务"
        } else {
            "安装服务"
        },
        e.service,
    );
    if !e.service && stats.cpu_temp.is_none() {
        sensor_button(e, &mut u, SENSOR_CONTROLS[1], "本次启用", false);
    }

    u.glass_card(236., 410., 908., 152., 12.);
    u.text("主板风扇", 256., 440., 15., UI, 600, p.text, -1);
    let running = crate::fan::running();
    let service = thermal::fan_service();
    let (status, color) = if stats.cooling.from_lhm && service && !crate::fan::paused() {
        (
            "温度服务正在读取 NCT6687D 的 CPU Fan，无需单独授权。",
            p.accent,
        )
    } else if stats.cooling.from_lhm && running {
        (
            "正在通过 LibreHardwareMonitor 读取 NCT6687D 的 CPU Fan。",
            p.accent,
        )
    } else if stats.cooling.shared_data_ready && stats.cooling.cpu_fan.is_some() {
        ("已从 HWiNFO 共享数据读取 CPU 风扇转速。", p.accent)
    } else if stats.cooling.shared_data_ready {
        (
            "已连接 HWiNFO，但没有匹配到 CPU 风扇。请检查传感器列表中的 CPU FAN 或 CPU_FAN1。",
            p.warn,
        )
    } else {
        (crate::fan::status(), p.warn)
    };
    u.text(status, 256., 474., 13., UI, 500, color, -1);
    u.text(
        if service {
            "支持 MSI MS-7D97。暂停仅对本次运行有效，温度采样不受影响。"
        } else if e.service {
            "保留已安装的温度服务。升级需要一次管理员确认。"
        } else {
            "安装温度服务后自动采样。也可仅为本次读取授权。"
        },
        256.,
        508.,
        12.,
        UI,
        400,
        p.text_sub,
        -1,
    );
    u.text(
        "只读转速，退出轻屏时结束。无有效读数时显示横线。",
        256.,
        532.,
        12.,
        UI,
        400,
        p.text_sub,
        -1,
    );
    sensor_button(
        e,
        &mut u,
        SENSOR_CONTROLS[2],
        if e.service && !service {
            "升级温度服务"
        } else if service && crate::fan::paused() {
            "恢复风扇采样"
        } else if service {
            "暂停风扇采样"
        } else if running {
            "停止风扇助手"
        } else {
            "本次读取风扇"
        },
        !e.service && running,
    );
    u.hline(212., 616., 956., p.border);
    if e.note.is_empty() {
        u.text(
            "按 Esc 返回硬件概览。",
            236.,
            642.,
            12.,
            UI,
            400,
            p.text_muted,
            -1,
        );
    } else {
        u.text(&clip(&e.note, 68), 236., 642., 12., UI, 500, p.warn, -1);
    }
}

pub fn paint_color(e: &Editor, b: &mut Canvas, scale: f32) {
    use crate::color::{
        ColorLut, GAIN_MAX, GAIN_MIN, GAMMA_MAX, GAMMA_MIN, PRESETS, SAT_MAX, SAT_MIN,
    };
    let color = e.hub.get().color;
    let lut = ColorLut::from_profile(color);
    let mut u = Ui::new(b, scale, e.ui_light);
    let p = u.p;
    u.backdrop();
    draw_sidebar(e, &mut u);
    u.hline(212., 54., 956., p.border);
    u.text("副屏色彩校准", 236., 27., 15., UI, 600, p.text, -1);
    u.text(
        "仅校准推屏信号，桌面预览保持设计原色",
        356.,
        27.5,
        12.,
        UI,
        400,
        p.text_muted,
        -1,
    );
    tray_button(e, &mut u);

    u.glass_card(236., 74., 908., 72., 12.);
    for (i, (label, preset)) in PRESETS.iter().enumerate() {
        let (_, x, y, w, h) = COLOR_CONTROLS[i];
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let active = color == *preset;
        let hover = e.hover == Some(ColorPreset(i));
        if e.focus == Some(ColorPreset(i)) {
            u.stroke_round(x - 2., y - 2., w + 4., h + 4., 9., 1.5, p.focus);
        }
        let (bg, bd, fg) = if active {
            (p.brand_dark, p.brand_border, p.brand_text)
        } else if hover {
            (p.surface_hover, p.border_strong, p.text)
        } else {
            (p.surface_tile, p.border, p.text_sub)
        };
        u.box_card(x, y, w, h, 8., bg, bd);
        u.text(label, x + w * 0.5, y + h * 0.5, 12.5, UI, 500, fg, 0);
    }
    {
        let (_, x, y, w, h) = COLOR_CONTROLS[5];
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let hover = e.hover == Some(ColorReset);
        if e.focus == Some(ColorReset) {
            u.stroke_round(x - 2., y - 2., w + 4., h + 4., 9., 1.5, p.focus);
        }
        u.box_card(
            x,
            y,
            w,
            h,
            8.,
            if hover {
                p.surface_hover
            } else {
                p.surface_tile
            },
            if hover { p.border_strong } else { p.border },
        );
        u.text(
            "恢复默认",
            x + w * 0.5,
            y + h * 0.5,
            12.5,
            UI,
            500,
            if color.is_default() {
                p.text_muted
            } else {
                p.text
            },
            0,
        );
    }

    u.glass_card(236., 160., 908., 324., 12.);
    let rows = [
        (
            0u8,
            "红通道增益 (R)",
            color.r,
            GAIN_MIN,
            GAIN_MAX,
            100u8,
            format!("{}%", color.r),
            0xe05d68,
        ),
        (
            1u8,
            "绿通道增益 (G)",
            color.g,
            GAIN_MIN,
            GAIN_MAX,
            100u8,
            format!("{}%", color.g),
            p.accent,
        ),
        (
            2u8,
            "蓝通道增益 (B)",
            color.b,
            GAIN_MIN,
            GAIN_MAX,
            100u8,
            format!("{}%", color.b),
            p.brand,
        ),
        (
            3u8,
            "色彩饱和度",
            color.sat,
            SAT_MIN,
            SAT_MAX,
            100u8,
            format!("{}%", color.sat),
            0x10b981,
        ),
        (
            4u8,
            "暗部反差 (Gamma)",
            color.gamma,
            GAMMA_MIN,
            GAMMA_MAX,
            100u8,
            format!("{:.2}", color.gamma as f32 / 100.0),
            p.warn,
        ),
    ];
    for (i, (ch, name, val, lo, hi, mid, text_val, bar_col)) in rows.into_iter().enumerate() {
        let y = 178. + i as f32 * 48.;
        u.text(name, 256., y + 15., 13., UI, 500, p.text, -1);
        let (tx, ty, tw, th) = (448., y + 12., 416., 6.);
        u.fill_round(tx, ty, tw, th, 3., p.surface_tile);
        let ratio = (val.saturating_sub(lo)) as f32 / (hi - lo) as f32;
        let fill_w = (tw * ratio).max(6.);
        u.fill_round(tx, ty, fill_w, th, 3., bar_col);
        let mid_x = tx + tw * ((mid - lo) as f32 / (hi - lo) as f32);
        u.vline(mid_x, ty - 4., th + 8., p.border_strong);
        u.disk(tx + tw * ratio, ty + th * 0.5, 5.5, p.text);

        for (up, bx, sym) in [(false, 896., "−"), (true, 1088., "+")] {
            let act = ColorStep(ch, up);
            let hov = e.hover == Some(act);
            if e.focus == Some(act) {
                u.stroke_round(bx - 2., y - 2., 40., 34., 8., 1.5, p.focus);
            }
            u.box_card(
                bx,
                y,
                36.,
                30.,
                7.,
                if hov { p.surface_hover } else { p.surface_tile },
                if hov { p.border_strong } else { p.border },
            );
            u.text(sym, bx + 18., y + 15., 15., NUM, 600, p.text, 0);
        }
        u.text(
            &text_val,
            1010.,
            y + 15.,
            13.5,
            NUM,
            600,
            if val == mid { p.text_sub } else { p.text },
            0,
        );
        u.hline(256., y + 39., 868., p.border);
    }

    {
        let hov = e.hover == Some(ColorRange);
        let foc = e.focus == Some(ColorRange);
        if hov || foc {
            u.fill_round(248., 422., 884., 46., 8., p.surface_hover);
            if foc {
                u.stroke_round(248., 422., 884., 46., 8., 1.5, p.focus);
            }
        }
        u.text(
            "YUV 全范围输出（0–255）",
            256.,
            438.,
            13.,
            UI,
            600,
            p.text,
            -1,
        );
        u.text(
            "默认按 BT.601 限幅（16–235）输出；若副屏画面发灰泛白，可尝试开启此项。",
            256.,
            458.,
            11.5,
            UI,
            400,
            p.text_muted,
            -1,
        );
        u.toggle(1084., 435., color.full_range);
    }

    u.glass_card(236., 498., 908., 102., 12.);
    u.text("参考色卡", 256., 522., 12.5, UI, 600, p.text_sub, -1);
    u.text(
        "上排原色 · 下排校准预览（实时推屏时可直接观察副屏观感）",
        332.,
        522.,
        11.5,
        UI,
        400,
        p.text_muted,
        -1,
    );
    let swatches = [
        0xffffff, 0xc8ccd4, 0x80848e, 0x383c44, 0xe05252, 0x3ecf8e, 0x4f8ff7, 0xe8ab58,
    ];
    for (i, orig) in swatches.into_iter().enumerate() {
        let sx = 256. + i as f32 * 109.;
        u.fill_round(sx, 538., 100., 22., 5., orig);
        u.stroke_round(sx + 0.5, 538.5, 99., 21., 5., 1.0, p.border);
        u.fill_round(sx, 564., 100., 22., 5., lut.preview_ink(orig));
        u.stroke_round(sx + 0.5, 564.5, 99., 21., 5., 1.0, p.border);
    }

    u.hline(212., 616., 956., p.border);
    if e.note.is_empty() {
        u.text(
            "调色仅作用于推屏信号，修改后自动保存。按 Esc 返回硬件概览。",
            236.,
            642.,
            12.,
            UI,
            400,
            p.text_muted,
            -1,
        );
    } else {
        u.text(&clip(&e.note, 68), 236., 642., 12., UI, 500, p.warn, -1);
    }
}

fn age(t: Option<Instant>) -> String {
    match t {
        None => "—".into(),
        Some(t) if t.elapsed().as_millis() < 1000 => format!("{} ms 前", t.elapsed().as_millis()),
        Some(t) => format!("{} 秒前", t.elapsed().as_secs()),
    }
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        format!(
            "{}…",
            s.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    }
}

pub fn paint(e: &Editor, b: &mut Canvas, scale: f32) {
    let (status, push, waiting, error, frames, replaced, ping, frame, retry, reading) = {
        let s = e.hub.get();
        (
            s.status.clone(),
            s.push,
            s.parked,
            s.last_error.clone(),
            s.sent,
            s.replaced,
            s.last_ping,
            s.last_frame,
            s.retries,
            s.stats.cpu_temp,
        )
    };
    let connected = push && !waiting && status == "正在推屏";
    let stale = connected
        && (frame.is_none_or(|t| t.elapsed().as_secs() > 6)
            || ping.is_some_and(|p| p.elapsed().as_millis() > 1100));

    let mut u = Ui::new(b, scale, e.ui_light);
    let p = u.p;
    let color = if waiting || stale || status.contains("失败") || status.contains("已停止") {
        p.warn
    } else if connected {
        p.accent
    } else {
        p.text_muted
    };

    u.backdrop();
    draw_sidebar(e, &mut u);
    u.hline(212., 54., 956., p.border);
    u.text("常驻与设备设置", 236., 27., 15., UI, 600, p.text, -1);
    u.text(
        "开机自启、托盘策略、CPU 温度服务与连接诊断",
        356.,
        27.5,
        12.,
        UI,
        400,
        p.text_muted,
        -1,
    );
    tray_button(e, &mut u);

    u.glass_card(236., 76., 512., 480., 12.);
    u.text("启动与托盘", 256., 97., 12.5, UI, 600, p.text_sub, -1);
    u.hline(236., 118., 512., p.border);

    let login_desc = match e.login_state {
        resident::LoginState::OtherVkLight => "检测到旧版自启项，开启开关即可切换为当前版本。",
        resident::LoginState::Conflict => "存在指向其他程序的同名登录项，已保留原值。",
        _ => "仅为当前账户添加登录项，不修改全局系统配置。",
    };
    let options = e.options;
    let rows = [
        (Login, "登录 Windows 时启动", login_desc, e.login),
        (
            Auto,
            "启动后自动推屏",
            "载入上次保存的屏显配置，等待 VK03 设备就绪。",
            options.auto_push,
        ),
        (
            Silent,
            "开机自启时收至托盘",
            "仅开机自启时静默在托盘运行；手动双击打开仍显示主窗口。",
            options.tray,
        ),
        (
            CloseTray,
            "关闭窗口时留在托盘",
            "仅预览态关闭窗口也保留托盘图标；推屏态始终保留。",
            options.close_to_tray,
        ),
    ];
    for (i, (act, title, desc, on)) in rows.into_iter().enumerate() {
        let y = 118. + i as f32 * 76.;
        let hov = e.hover == Some(act);
        let foc = e.focus == Some(act);
        if hov || foc {
            u.rect(237., y + 1., 510., 74., p.surface_hover);
            if foc {
                u.fill_round(237., y + 16., 3., 44., 1.5, p.focus);
            }
        }
        u.text(title, 256., y + 26., 14., UI, 600, p.text, -1);
        u.text(desc, 256., y + 50., 12., UI, 400, p.text_muted, -1);
        u.toggle(688., y + 28., on);
        u.hline(256., y + 76., 472., p.border);
    }

    u.text("CPU 温度只读服务", 256., 466., 14., UI, 600, p.text, -1);
    let code = thermal::service_error();
    let svc_text = if !e.service {
        "未安装，可按需启用并免除后续重复 UAC 授权。".into()
    } else if code >= 100 {
        format!("服务启动失败，系统代码 {}", code - 100)
    } else if let Some(v) = reading {
        format!("已安装 · 当前封装温度 {v} °C · 按需自动启停")
    } else if let Some(err) = thermal::problem() {
        err.into()
    } else {
        "已安装，等待传感器读数。".into()
    };
    let svc_col = if code != 0 {
        p.warn
    } else if e.service {
        p.accent
    } else {
        p.text_muted
    };
    u.disk(261., 494., 3.2, svc_col);
    u.text(&clip(&svc_text, 34), 272., 494., 12.5, UI, 400, svc_col, -1);
    u.text(
        "通过 PawnIO 只读采集温度、功耗与支持的 CPU 风扇。",
        256.,
        524.,
        11.5,
        UI,
        400,
        p.text_muted,
        -1,
    );
    sensor_button(e, &mut u, CONTROLS[4], "查看详情", false);

    u.glass_card(768., 76., 378., 346., 12.);
    u.text("设备连接状态", 788., 97., 12.5, UI, 600, p.text_sub, -1);
    u.text(
        "VK03 · 960×360",
        1126.,
        97.,
        11.5,
        NUM,
        600,
        p.text_muted,
        1,
    );
    u.hline(768., 118., 378., p.border);

    u.disk(794., 150., 4.5, color);
    let st_label = if stale {
        "响应延迟"
    } else if waiting {
        "等待重连"
    } else if connected {
        "正在推屏"
    } else if push {
        "正在连接"
    } else {
        "仅预览"
    };
    u.text(st_label, 809., 150., 17., UI, 600, color, -1);

    let metrics = [
        ("最近一帧", age(frame)),
        ("HID 保活心跳", age(ping)),
        ("已发送 / 覆盖帧", format!("{frames} / {replaced}")),
        (
            "自动重连",
            if waiting {
                format!("连续失败 {retry} 次")
            } else {
                "已启用".into()
            },
        ),
    ];
    for (i, (k, v)) in metrics.iter().enumerate() {
        let y = 196. + i as f32 * 38.;
        u.hline(788., y - 18., 338., p.border);
        u.text(k, 788., y, 13., UI, 400, p.text_sub, -1);
        u.text(
            v,
            1126.,
            y,
            13.,
            NUM,
            600,
            if i == 3 && waiting { p.warn } else { p.text },
            1,
        );
    }

    let c_hov = e.hover == Some(Check);
    let c_foc = e.focus == Some(Check);
    if c_foc {
        u.stroke_round(786., 364., 340., 40., 9., 1.5, p.focus);
    }
    u.box_card(
        788.,
        366.,
        336.,
        36.,
        8.,
        if c_hov {
            p.surface_hover
        } else {
            p.surface_tile
        },
        if c_hov { p.border_strong } else { p.border },
    );
    u.text(
        if push {
            "立即重新连接"
        } else {
            "只读检测设备"
        },
        956.,
        384.,
        13.,
        UI,
        600,
        p.text,
        0,
    );

    u.glass_card(768., 438., 378., 118., 12.);
    let desc = if !push && status == "仅预览" {
        "可随时检查本机控制器与 USB 接口。"
    } else {
        &status
    };
    u.text(&clip(desc, 26), 788., 472., 13.5, UI, 600, color, -1);
    let second = if !error.is_empty() && connected {
        format!("上次异常：{}", clip(&error, 24))
    } else if waiting {
        "设备重新接入后会自动恢复推屏，可随时手动停止。".into()
    } else if !push {
        "只读检测不会向副屏写入画面，也不会重置 USB。".into()
    } else {
        "休眠唤醒后会自动重新核对设备身份再恢复推屏。".into()
    };
    u.text(&second, 788., 502., 12., UI, 400, p.text_muted, -1);
    u.text(
        "操作提示：左侧底栏可随时启停推屏。",
        788.,
        530.,
        11.5,
        UI,
        400,
        p.text_muted,
        -1,
    );

    u.hline(212., 616., 956., p.border);
    if e.note.is_empty() {
        u.text(
            "所有设置更改均实时保存至本地配置文件。右键系统托盘图标可停止推屏或完全退出。",
            236.,
            642.,
            12.,
            UI,
            400,
            p.text_muted,
            -1,
        );
    } else {
        u.text(&clip(&e.note, 68), 236., 642., 12., UI, 500, p.warn, -1);
    }
}

pub fn change(e: &mut Editor, a: Action) -> anyhow::Result<()> {
    match a {
        Settings | Sensors | SensorDetails => {
            e.view = if a == Settings {
                View::Resident
            } else {
                View::Temperature
            };
            e.focus = None;
            e.hover = None;
            let installed = thermal::installed()
                .map_err(|rc| anyhow::anyhow!("无法查询温度服务，系统代码 {rc}"))?;
            if installed != e.service {
                e.service = installed;
                thermal::enable_service(installed);
            }
            if e.view == View::Resident {
                e.login_state = resident::login_state()?;
                e.login = e.login_state == resident::LoginState::Current;
            }
        }
        Login => {
            let next = !e.login;
            resident::set_login(next)?;
            e.login = next;
            e.login_state = if next {
                resident::LoginState::Current
            } else {
                resident::LoginState::Off
            };
        }
        Silent | Auto | CloseTray => {
            let mut next = e.options;
            match a {
                Silent => next.tray = !next.tray,
                Auto => next.auto_push = !next.auto_push,
                _ => next.close_to_tray = !next.close_to_tray,
            }
            next.save()?;
            e.options = next;
            if a == Auto && next.auto_push {
                e.note = "下次启动时自动推屏。当前推屏状态不变。".into();
            }
        }
        Check => e.hub.reconnect(true),
        _ => anyhow::bail!("未知常驻选项"),
    }
    Ok(())
}
