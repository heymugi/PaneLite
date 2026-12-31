#![allow(unsafe_op_in_unsafe_fn)]
use crate::{
    device,
    editor::*,
    layout::{HEIGHT, WIDTH},
};
use anyhow::{Result, ensure};
use std::{
    cell::RefCell,
    ffi::OsString,
    mem::zeroed,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::*,
        UI::{
            Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

thread_local! {static EDITOR:RefCell<Option<Editor>>=const{RefCell::new(None)};}
fn edit<R>(f: impl FnOnce(&mut Editor) -> R) -> R {
    EDITOR.with_borrow_mut(|e| f(e.as_mut().unwrap()))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
static EXPLORER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const UPDATE: usize = 1;
const ICON_RETRY: usize = 2;
const TRAY: u32 = WM_APP + 7;
const OPEN: u32 = WM_APP + 8;
pub const STATUS: u32 = WM_APP + 9;
pub const FRAME: u32 = WM_APP + 10;
pub const TOUCH: u32 = WM_APP + 11;
const TOUCH_TIMER: usize = 3;
const CLIP_TIMER: usize = 4;

unsafe fn touch_timer(h: HWND) {
    if edit(|e| e.touch.timer()) {
        let interval = if edit(|e| e.touch.page() == crate::touch::Page::Theme) {
            500
        } else {
            80
        };
        SetTimer(h, TOUCH_TIMER, interval, None);
    } else {
        KillTimer(h, TOUCH_TIMER);
    }
}
fn mouse_surface(l: LPARAM) -> Option<(i32, i32)> {
    let (x, y) = client_point(l);
    edit(|e| crate::touch_ui::point(e.layout, x, y))
}
unsafe fn mouse_sample(h: HWND, sample: crate::touch_hid::Sample) {
    edit(|e| e.touch_input(sample, false, std::time::Instant::now()));
    touch_timer(h);
    InvalidateRect(h, null(), 0);
}

/// 根据深色/米白亮色模式同步调整 Windows 10/11 原生标题栏与边框色彩。
unsafe fn apply_window_chrome(h: HWND, light: bool) {
    type DwmSetAttr = unsafe extern "system" fn(HWND, u32, *const u32, u32) -> i32;
    let dll = LoadLibraryExW(w!("dwmapi.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    if dll.is_null() {
        return;
    }
    if let Some(raw) = GetProcAddress(dll, c"DwmSetWindowAttribute".as_ptr().cast()) {
        let set: DwmSetAttr = std::mem::transmute(raw);
        let dark: u32 = u32::from(!light);
        let _ = set(h, 20, &dark, 4);
        let _ = set(h, 19, &dark, 4);
        // COLORREF 格式 0x00BBGGRR：匹配深色 0x0c0e14 或米白 0xefeae0
        let (caption, text, border) = if light {
            (0x00e0eaefu32, 0x002b221eu32, 0x00cedae1u32)
        } else {
            (0x00140e0cu32, 0x00f9f5f3u32, 0x003a2923u32)
        };
        let _ = set(h, 35, &caption, 4);
        let _ = set(h, 36, &text, 4);
        let _ = set(h, 34, &border, 4);
    }
    FreeLibrary(dll);
}

unsafe fn tray(h: HWND, cmd: u32) -> bool {
    let mut data: NOTIFYICONDATAW = zeroed();
    data.cbSize = size_of_val(&data) as u32;
    data.hWnd = h;
    data.uID = 1;
    data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    data.hIcon = GetClassLongPtrW(h, GCLP_HICON) as HICON;
    data.uCallbackMessage = TRAY;
    let tip = edit(|e| format!("PaneLite  ·  {}", e.hub.get().status));
    for (d, v) in data.szTip.iter_mut().take(126).zip(tip.encode_utf16()) {
        *d = v;
    }
    if cmd == NIM_MODIFY && IsWindowVisible(h) == 0 && tip.contains("已停止") {
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_WARNING;
        for (d, v) in data.szInfo.iter_mut().take(255).zip(tip.encode_utf16()) {
            *d = v;
        }
        for (d, v) in data.szInfoTitle.iter_mut().zip("PaneLite".encode_utf16()) {
            *d = v;
        }
    }
    Shell_NotifyIconW(cmd, &data) != 0
}
unsafe fn restore(h: HWND) {
    if IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
        SetForegroundWindow(h);
        return;
    }
    edit(Editor::begin_restore);
    // The timer also checks for a ready frame if the notification queue was full.
    SetTimer(h, UPDATE, 1000, None);
    finish_restore(h);
}

unsafe fn finish_restore(h: HWND) {
    let iconic = IsIconic(h) != 0;
    let mut rect: RECT = zeroed();
    let size = (!iconic && GetClientRect(h, &mut rect) != 0).then_some((rect.right, rect.bottom));
    if !edit(|e| e.prepare_restore(size)) {
        return;
    }
    // ShowWindow can synchronously send WM_SIZE/WM_PAINT on a different DPI.
    // Never hold an editor borrow here. Keep the compositor from exposing the
    // window until the final size has been painted and flushed to GDI.
    const DWMWA_CLOAK: u32 = 13;
    type SetAttr = unsafe extern "system" fn(HWND, u32, *const u32, u32) -> i32;
    let dwm = crate::system_library("dwmapi.dll");
    let set = dwm
        .as_ref()
        .ok()
        .and_then(|dll| dll.get::<SetAttr>(b"DwmSetWindowAttribute\0").ok());
    let cloak = set.filter(|set| set(h, DWMWA_CLOAK, &1, 4) >= 0);
    ShowWindow(h, if iconic { SW_RESTORE } else { SW_SHOW });
    let painted = RedrawWindow(
        h,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_NOERASE | RDW_UPDATENOW,
    );
    let flushed = GdiFlush();
    if let Some(set) = cloak {
        let hr = set(h, DWMWA_CLOAK, &0, 4);
        if hr < 0 {
            hide(h);
            alert(&format!("恢复窗口显示失败（0x{hr:08X}），请从托盘重试。"));
            return;
        }
    }
    if painted == 0 || flushed == 0 {
        note(h, "窗口首帧提交失败，正在重新绘制。".into());
    }
    SetForegroundWindow(h);
}
unsafe fn hide(h: HWND) {
    if !tray(h, NIM_MODIFY) && !tray(h, NIM_ADD) {
        note(h, "托盘不可用，窗口已保留".into());
        return;
    }
    KillTimer(h, UPDATE);
    ShowWindow(h, SW_HIDE);
    edit(Editor::hide);
}
unsafe fn note(h: HWND, s: String) {
    edit(|e| {
        e.note = s;
        e.dirty = true;
    });
    InvalidateRect(h, null(), 0);
}
unsafe fn file(h: HWND, video: bool) {
    let mut buf = vec![0u16; 32768];
    let mut f: OPENFILENAMEW = zeroed();
    f.lStructSize = size_of_val(&f) as u32;
    f.hwndOwner = h;
    f.lpstrFilter = if video {
        w!("H.264 MP4 · 建议 960×360 / 10 秒内\0*.mp4\0")
    } else {
        w!("背景图片或短视频\0*.png;*.jpg;*.jpeg;*.webp;*.mp4\0")
    };
    f.lpstrFile = buf.as_mut_ptr();
    f.nMaxFile = buf.len() as u32;
    f.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
    if GetOpenFileNameW(&mut f) != 0 {
        import(
            h,
            PathBuf::from(OsString::from_wide(buf.split(|c| *c == 0).next().unwrap())),
        );
    } else {
        let code = CommDlgExtendedError();
        if code != 0 {
            note(h, format!("文件选择器错误 {code}"));
        }
    }
}
unsafe fn import(h: HWND, path: PathBuf) {
    if let Err(e) = edit(|v| v.import(path)) {
        note(h, format!("导入失败 · {e}"))
    } else if edit(|e| e.loading.is_some()) {
        SetTimer(h, CLIP_TIMER, 125, None);
    }
    InvalidateRect(h, null(), 0);
}
// TrackPopupMenu runs a nested message loop. Release all editor and hub
// borrows before showing it so redraws and device notifications can proceed.
unsafe fn output_menu(h: HWND, action: Action) -> Result<()> {
    let (values, current, right, bottom, style) = edit(|e| -> Result<_> {
        let s = e.hub.get();
        let id = s.theme.id;
        if action == TimeMode {
            let (_, x, y, w, h) = e
                .mode_button()
                .ok_or_else(|| anyhow::anyhow!("当前主题不支持时段"))?;
            let values = crate::daylight::Mode::choices(id)
                .iter()
                .map(|&mode| {
                    let label = if mode == crate::daylight::Mode::Auto {
                        "自动 · 跟随本机时间"
                    } else {
                        mode.label()
                    };
                    (mode as u8, label.to_owned())
                })
                .collect::<Vec<_>>();
            Ok((values, e.mode(id) as u8, x + w, y + h, id))
        } else if action == Rate {
            let values = RATES.iter().map(|&v| (v, format!("{v} 秒"))).collect();
            Ok((values, s.interval as u8, 186, 382, id))
        } else {
            let values = LIGHTS.iter().map(|&v| (v, format!("{v}%"))).collect();
            Ok((values, s.theme.light, 186, 422, id))
        }
    })?;
    let layout = edit(|e| e.layout);
    let mut at = POINT {
        x: layout.px(right),
        y: layout.px(bottom),
    };
    ensure!(ClientToScreen(h, &mut at) != 0, "无法定位下拉菜单");
    let menu = CreatePopupMenu();
    ensure!(!menu.is_null(), "无法创建下拉菜单");
    for (value, label) in values {
        let flags = if value == current {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        if AppendMenuW(menu, flags, value as usize, wide(&label).as_ptr()) == 0 {
            DestroyMenu(menu);
            anyhow::bail!("无法创建下拉选项")
        }
    }
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTALIGN,
        at.x,
        at.y,
        0,
        h,
        null(),
    );
    DestroyMenu(menu);
    if choice != 0 && (action != TimeMode || edit(|e| e.hub.get().theme.id == style)) {
        edit(|e| e.select_output(action, choice as u8))?;
    }
    Ok(())
}
unsafe fn run_action(h: HWND, a: Action) {
    if !edit(|e| e.enabled(a)) {
        return;
    }
    match a {
        Tray => hide(h),
        File | ImportClip => file(h, a == ImportClip),
        Rate | Light | TimeMode => {
            if let Err(err) = output_menu(h, a) {
                note(h, err.to_string());
            }
        }
        Manage | FanSession if a == Manage || edit(|e| e.service && crate::thermal::legacy()) => {
            use crate::thermal::Setup;
            let action = if a == FanSession {
                Setup::Upgrade
            } else if edit(|e| e.service) {
                Setup::Remove
            } else {
                Setup::Install
            };
            let (prompt, success) = match action {
                Setup::Install => (
                    w!(
                        "安装只读 CPU 温度服务？\n\n确认一次管理员授权后，轻屏会按需读取温度、功耗和支持的 CPU 风扇。不会调节转速。"
                    ),
                    "服务已安装，温度和风扇将按需读取。",
                ),
                Setup::Upgrade => (
                    w!(
                        "升级现有温度服务以读取 CPU 风扇？\n\n系统将请求一次管理员授权。保留原服务名称、启动方式和旧程序副本。升级后无需单独授权风扇。"
                    ),
                    "温度服务已升级，风扇将自动采样。",
                ),
                Setup::Remove => (
                    w!(
                        "卸载 CPU 温度服务？\n\n将停止采样并移除当前服务和配套文件。保留 PawnIO 以及升级前的旧副本。"
                    ),
                    "已卸载温度服务。仍可单次授权使用。",
                ),
            };
            if MessageBoxW(h, prompt, w!("PaneLite"), MB_OKCANCEL | MB_ICONINFORMATION) != IDOK {
                return;
            }
            match crate::thermal::configure(action) {
                Ok(()) => {
                    edit(|e| e.service = action != Setup::Remove);
                    note(h, success.into());
                }
                Err(err) => note(h, err.to_string()),
            }
        }
        RunOnce => match crate::thermal::start() {
            Ok(()) => note(h, "温度助手正在读取传感器…".into()),
            Err(err) => note(h, err.to_string()),
        },
        FanSession => {
            let (installed, shared) =
                edit(|e| (e.service, e.hub.get().stats.cooling.shared_data_ready));
            match crate::fan::toggle(installed, shared) {
                Ok(()) => {
                    edit(|e| {
                        e.hub.change(|s| {
                            if s.stats.cooling.from_lhm {
                                s.stats.cooling.cpu_fan = None;
                                s.stats.cooling.from_lhm = false;
                            }
                        });
                    });
                    note(h, String::new());
                }
                Err(err) => note(h, err.to_string()),
            }
        }
        _ => {
            if let Err(e) = edit(|v| v.activate(a)) {
                note(h, e.to_string());
            } else if a == ToggleUiMode {
                let light = edit(|v| v.ui_light);
                apply_window_chrome(h, light);
            }
        }
    }
    touch_timer(h);
    InvalidateRect(h, null(), 0);
}
fn client_point(l: LPARAM) -> (i32, i32) {
    (l as i16 as i32, (l >> 16) as i16 as i32)
}
fn locate(l: LPARAM) -> Option<Action> {
    edit(|e| {
        let (x, y) = client_point(l);
        let (x, y) = e.layout.logical(x, y);
        e.action_at(x, y)
    })
}

const STYLE: WINDOW_STYLE = WS_OVERLAPPEDWINDOW;

unsafe fn frame_size(dpi: u32) -> (i32, i32) {
    let mut r: RECT = zeroed();
    if AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi) == 0 {
        AdjustWindowRect(&mut r, STYLE, 0);
    }
    (r.right - r.left, r.bottom - r.top)
}

fn window_size(scale: f32, frame: (i32, i32), work: RECT) -> (i32, i32) {
    let width = (work.right - work.left - frame.0 - 24).max(1);
    let height = (work.bottom - work.top - frame.1 - 24).max(1);
    let scale = scale
        .min(width as f32 / WIDTH as f32)
        .min(height as f32 / HEIGHT as f32);
    (
        (WIDTH as f32 * scale).round() as i32 + frame.0,
        (HEIGHT as f32 * scale).round() as i32 + frame.1,
    )
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_GETMINMAXINFO => {
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of_val(&info) as u32;
            let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return DefWindowProcW(h, msg, w, l);
            }
            let dpi = GetDpiForWindow(h).max(96);
            let (x, y) = window_size(0.75 * dpi as f32 / 96., frame_size(dpi), info.rcWork);
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x, y };
        }
        // Keep the original client size and maximized state when minimizing to tray.
        WM_SYSCOMMAND if w as u32 & 0xfff0 == SC_MINIMIZE => hide(h),
        WM_SIZE if w == SIZE_MINIMIZED as usize => hide(h),
        WM_SIZE => {
            let mut rect: RECT = zeroed();
            if GetClientRect(h, &mut rect) != 0 && rect.right > 0 && rect.bottom > 0 {
                edit(|e| e.resize(rect.right, rect.bottom));
                InvalidateRect(h, null(), 0);
            }
        }
        WM_DPICHANGED => {
            let suggested = &*(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            edit(|e| e.dirty = true);
            InvalidateRect(h, null(), 0);
            return 0;
        }
        WM_POWERBROADCAST => {
            match w as u32 {
                PBT_APMSUSPEND => edit(|e| {
                    e.cancel_touch();
                    e.hub.power(true)
                }),
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMECRITICAL => edit(|e| e.hub.power(false)),
                PBT_APMRESUMESUSPEND => edit(|e| {
                    let suspended = e.hub.get().sleeping;
                    if suspended {
                        e.hub.power(false)
                    }
                }),
                _ => {}
            }
            return 1;
        }
        WM_DEVICECHANGE if w as u32 == DBT_DEVICEARRIVAL && l != 0 => {
            let head = &*(l as *const DEV_BROADCAST_HDR);
            if head.dbch_devicetype == DBT_DEVTYP_DEVICEINTERFACE {
                let size = head.dbch_size as usize;
                let offset = std::mem::offset_of!(DEV_BROADCAST_DEVICEINTERFACE_W, dbcc_name);
                if size > offset && size < 65536 {
                    let path = std::slice::from_raw_parts(
                        (l as *const u8).add(offset).cast::<u16>(),
                        (size - offset) / 2,
                    );
                    if device::matches_hid(path) {
                        edit(|e| e.hub.reconnect(false));
                    }
                }
            }
            return 1;
        }
        WM_QUERYENDSESSION => return 1,
        WM_ENDSESSION if w != 0 => {
            DestroyWindow(h);
        }
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            if IsWindowVisible(h) == 0 {
                EndPaint(h, &ps);
                return 0;
            }
            let mut r: RECT = zeroed();
            GetClientRect(h, &mut r);
            if r.right > 0 && r.bottom > 0 {
                edit(|e| {
                    if e.changed() || e.surface_size() != (r.right, r.bottom) {
                        e.paint_scaled(r.right, r.bottom);
                    }
                    let (bw, bh) = e.surface_size();
                    let mut bi: BITMAPINFO = zeroed();
                    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                    bi.bmiHeader.biWidth = bw;
                    bi.bmiHeader.biHeight = -bh;
                    bi.bmiHeader.biBitCount = 32;
                    bi.bmiHeader.biPlanes = 1;
                    // 严格 1:1 物理像素直接输出，彻底杜绝 StretchDIBits 拉伸发糊！
                    SetDIBitsToDevice(
                        dc,
                        0,
                        0,
                        bw as u32,
                        bh as u32,
                        0,
                        0,
                        0,
                        bh as u32,
                        e.bgra.as_ptr().cast(),
                        &bi,
                        DIB_RGB_COLORS,
                    );
                });
            }
            EndPaint(h, &ps);
        }
        WM_TIMER if w == ICON_RETRY => {
            if tray(h, NIM_ADD) || tray(h, NIM_MODIFY) {
                KillTimer(h, ICON_RETRY);
            }
        }
        WM_TIMER if w == CLIP_TIMER => {
            if edit(|e| e.loading.as_ref().is_none_or(|j| j.is_finished())) {
                KillTimer(h, CLIP_TIMER);
                if let Err(err) = edit(|e| e.finish_import()) {
                    note(h, format!("视频导入失败 · {err}"));
                }
                InvalidateRect(h, null(), 0);
            }
        }
        TOUCH | WM_TIMER if msg == TOUCH || w == TOUCH_TIMER => {
            let was_home = edit(|e| e.touch.page() == crate::touch::Page::Theme);
            edit(|e| e.touch_tick(h as usize));
            if !edit(|e| e.touch.timer())
                || was_home != edit(|e| e.touch.page() == crate::touch::Page::Theme)
            {
                touch_timer(h);
            }
            if IsWindowVisible(h) != 0 && edit(|e| e.changed()) {
                InvalidateRect(h, null(), 0);
            }
        }
        FRAME | WM_TIMER if (msg == FRAME || w == UPDATE) && edit(|e| e.restoring()) => {
            finish_restore(h);
        }
        FRAME | WM_TIMER => {
            if IsWindowVisible(h) != 0
                && edit(|e| {
                    if e.view != View::Gallery && msg == WM_TIMER {
                        e.dirty = true;
                    }
                    e.changed()
                })
            {
                InvalidateRect(h, null(), 0);
            }
        }
        WM_SETCURSOR if (l & 0xffff) == HTCLIENT as isize => {
            SetCursor(LoadCursorW(
                null_mut(),
                if edit(|e| e.hover.is_some()) {
                    IDC_HAND
                } else {
                    IDC_ARROW
                },
            ));
            return 1;
        }
        WM_LBUTTONDOWN if edit(|e| e.view == View::Touch) => {
            if let Some((x, y)) = mouse_surface(l) {
                SetCapture(h);
                edit(|e| e.touch.mouse = true);
                mouse_sample(h, crate::touch_hid::Sample::Finger(u32::MAX, x, y));
            } else {
                return DefWindowProcW(h, msg, w, l);
            }
        }
        WM_MOUSEMOVE if edit(|e| e.touch.mouse) => {
            if let Some((x, y)) = mouse_surface(l) {
                mouse_sample(h, crate::touch_hid::Sample::Finger(u32::MAX, x, y));
            } else {
                mouse_sample(h, crate::touch_hid::Sample::Reject);
            }
        }
        WM_CAPTURECHANGED | WM_CANCELMODE if edit(|e| e.touch.mouse) => {
            edit(|e| e.touch.mouse = false);
            mouse_sample(h, crate::touch_hid::Sample::Reject);
            mouse_sample(h, crate::touch_hid::Sample::Up);
        }
        WM_MOUSEMOVE | 0x02a3 => {
            let a = if msg == WM_MOUSEMOVE { locate(l) } else { None };
            if edit(|e| {
                if e.hover == a {
                    return false;
                }
                e.hover = a;
                e.dirty = true;
                true
            }) {
                let mut t: TRACKMOUSEEVENT = zeroed();
                t.cbSize = size_of_val(&t) as u32;
                t.dwFlags = TME_LEAVE;
                t.hwndTrack = h;
                TrackMouseEvent(&mut t);
                InvalidateRect(h, null(), 0);
            }
        }
        WM_LBUTTONUP if edit(|e| e.touch.mouse) => {
            edit(|e| e.touch.mouse = false);
            ReleaseCapture();
            if let Some((x, y)) = mouse_surface(l) {
                mouse_sample(h, crate::touch_hid::Sample::Finger(u32::MAX, x, y));
            } else {
                mouse_sample(h, crate::touch_hid::Sample::Reject);
            }
            mouse_sample(h, crate::touch_hid::Sample::Up);
        }
        WM_LBUTTONUP => {
            if let Some(a) = locate(l) {
                edit(|e| e.focus = None);
                run_action(h, a);
            }
        }
        WM_MOUSEWHEEL => {
            let wheel = (w >> 16) as i16;
            if wheel != 0 && edit(|e| e.view == View::Gallery) {
                let step = if wheel > 0 { -52 } else { 52 };
                if edit(|e| e.scroll_gallery(step)) {
                    InvalidateRect(h, null(), 0);
                }
            }
            return 0;
        }
        WM_KEYDOWN => {
            let key = w as u16;
            match key {
                VK_TAB => {
                    edit(|e| {
                        let buttons: Vec<_> =
                            e.buttons().map(|b| b.0).filter(|a| e.enabled(*a)).collect();
                        let n = buttons.len();
                        let i = buttons.iter().position(|a| Some(*a) == e.focus);
                        let j = if GetKeyState(VK_SHIFT as i32) < 0 {
                            (i.unwrap_or(0) + n - 1) % n
                        } else {
                            i.map_or(0, |v| (v + 1) % n)
                        };
                        e.focus = Some(buttons[j]);
                        e.dirty = true;
                    });
                    InvalidateRect(h, null(), 0);
                }
                VK_RETURN | VK_SPACE if l & (1 << 30) == 0 => {
                    if let Some(a) = edit(|e| e.focus) {
                        run_action(h, a);
                    }
                }
                VK_F4 | VK_DOWN if l & (1 << 30) == 0 => {
                    if let Some(a @ (Rate | Light | TimeMode)) = edit(|e| e.focus) {
                        run_action(h, a);
                    }
                }
                VK_LEFT | VK_RIGHT if edit(|e| e.view == View::Gallery) => {
                    if let Err(err) = edit(|e| e.step_theme(key == VK_RIGHT)) {
                        note(h, err.to_string());
                    }
                    InvalidateRect(h, null(), 0);
                }
                VK_PRIOR | VK_NEXT if edit(|e| e.view == View::Gallery) => {
                    let row = edit(|e| e.layout.gallery.row_step());
                    let delta = if key == VK_NEXT { row } else { -row };
                    if edit(|e| e.scroll_gallery(delta)) {
                        InvalidateRect(h, null(), 0);
                    }
                }
                VK_ESCAPE if edit(|e| e.view == View::Gallery) => run_action(h, Devices),
                VK_ESCAPE if edit(|e| e.view != View::Home) => run_action(h, Home),
                VK_ESCAPE => hide(h),
                VK_O if GetKeyState(VK_CONTROL as i32) < 0 => run_action(h, File),
                _ => {}
            }
        }
        WM_DROPFILES => {
            let drop = w as HDROP;
            let mut buf = vec![0; 32768];
            let n = DragQueryFileW(drop, 0, buf.as_mut_ptr(), buf.len() as u32);
            DragFinish(drop);
            if n > 0 && n < buf.len() as u32 {
                import(h, PathBuf::from(OsString::from_wide(&buf[..n as usize])));
            }
        }
        TRAY => match l as u32 {
            WM_LBUTTONUP => restore(h),
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, 1, w!("打开 PaneLite"));
                AppendMenuW(menu, MF_STRING, 4, w!("常驻设置"));
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                let (push, status) = edit(|e| {
                    let s = e.hub.get();
                    (s.push, s.status.clone())
                });
                AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&status).as_ptr());
                AppendMenuW(
                    menu,
                    MF_STRING,
                    3,
                    if push {
                        w!("停止推屏")
                    } else {
                        w!("开始推屏")
                    },
                );
                AppendMenuW(
                    menu,
                    MF_STRING,
                    5,
                    if push {
                        w!("立即重新连接")
                    } else {
                        w!("只读检测设备")
                    },
                );
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                AppendMenuW(menu, MF_STRING, 2, w!("退出"));
                let mut p = zeroed();
                GetCursorPos(&mut p);
                SetForegroundWindow(h);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    p.x,
                    p.y,
                    0,
                    h,
                    null(),
                );
                DestroyMenu(menu);
                match cmd {
                    1 => restore(h),
                    2 => {
                        DestroyWindow(h);
                    }
                    3 => {
                        run_action(h, Push);
                        if edit(|e| !e.note.is_empty()) {
                            restore(h);
                        }
                    }
                    4 => {
                        run_action(h, Settings);
                        restore(h);
                    }
                    5 => {
                        run_action(h, Check);
                    }
                    _ => {}
                }
            }
            _ => {}
        },
        OPEN => restore(h),
        STATUS => {
            if !tray(h, NIM_MODIFY) && !tray(h, NIM_ADD) {
                SetTimer(h, ICON_RETRY, 2000, None);
            }
            if IsWindowVisible(h) != 0 {
                InvalidateRect(h, null(), 0);
            }
        }
        WM_CLOSE => {
            if edit(|e| e.options.close_to_tray || e.hub.get().push) {
                hide(h);
            } else {
                DestroyWindow(h);
            }
        }
        WM_DESTROY => {
            edit(|e| {
                e.cancel_touch();
                e.hub.notify_window(0);
                e.hub.stop();
            });
            tray(h, NIM_DELETE);
            PostQuitMessage(0);
        }
        _ if msg != 0 && msg == EXPLORER.load(std::sync::atomic::Ordering::Relaxed) => {
            if !tray(h, NIM_ADD) && !tray(h, NIM_MODIFY) {
                SetTimer(h, ICON_RETRY, 2000, None);
            }
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}
unsafe fn icon() -> HICON {
    let mut b = crate::canvas::Canvas::new(38, 38, 0x111316);
    logo(&mut b, 0, 0);
    let mut png = vec![];
    use image::ImageEncoder;
    if image::codecs::png::PngEncoder::new(&mut png)
        .write_image(b.bytes(), 38, 38, image::ExtendedColorType::Rgba8)
        .is_ok()
    {
        let icon = CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x30000, 32, 32, 0);
        if !icon.is_null() {
            return icon;
        }
    }
    LoadIconW(null_mut(), IDI_APPLICATION)
}
pub fn run(login_start: bool) -> Result<()> {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        }
        let class = w!("VKLightRustV13");
        let old = FindWindowW(class, null());
        if !old.is_null() {
            if !login_start {
                PostMessageW(old, OPEN, 0, 0);
            }
            return Ok(());
        }
        let _gate = device::gate(w!("Local\\VKLight-Rust-V13"))?;
        let inst = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = inst;
        wc.lpszClassName = class;
        wc.hIcon = icon();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        ensure!(RegisterClassW(&wc) != 0, "窗口注册失败");
        let mut e = Editor::new();
        let mut good = match e.restore() {
            Ok(()) => e.note.is_empty(),
            Err(err) => {
                e.note = format!("恢复屏显失败 · {err}");
                false
            }
        };
        match crate::resident::Options::load() {
            Ok(o) => e.options = o,
            Err(err) => {
                e.note = format!("常驻设置读取失败 · {err}");
                good = false;
            }
        }
        match crate::thermal::installed() {
            Ok(on) => {
                e.service = on;
                crate::thermal::enable_service(on);
            }
            Err(rc) => {
                e.note = format!("温度服务状态查询失败 {rc}");
            }
        }
        EXPLORER.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            std::sync::atomic::Ordering::Relaxed,
        );
        let hub = e.hub.clone();
        if !login_start && good {
            e.view = View::Touch
        }
        EDITOR.with_borrow_mut(|v| *v = Some(e));
        let mut work: RECT = zeroed();
        ensure!(
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) != 0,
            "读取工作区尺寸失败"
        );
        let dpi = GetDpiForSystem().max(96);
        let (wd, ht) = window_size(dpi as f32 / 96., frame_size(dpi), work);
        let h = CreateWindowExW(
            0,
            class,
            wide(concat!("PaneLite ", env!("CARGO_PKG_VERSION"))).as_ptr(),
            STYLE,
            (work.left + work.right - wd) / 2,
            (work.top + work.bottom - ht) / 2,
            wd,
            ht,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        ensure!(!h.is_null(), "创建窗口失败 {}", GetLastError());
        apply_window_chrome(h, edit(|e| e.ui_light));
        DragAcceptFiles(h, 1);
        let mut filter: DEV_BROADCAST_DEVICEINTERFACE_W = zeroed();
        filter.dbcc_size = size_of_val(&filter) as u32;
        filter.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        filter.dbcc_classguid = device::HID_GUID;
        let notification = RegisterDeviceNotificationW(
            h,
            std::ptr::from_ref(&filter).cast(),
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        let icon = tray(h, NIM_ADD);
        if !icon {
            SetTimer(h, ICON_RETRY, 2000, None);
        }
        let (push, silent) = edit(|e| e.options.launch(good, icon));
        // 仅在开机自启（--login）时静默收至托盘；手动双击启动始终弹出主窗口。
        let hidden = silent && login_start;
        if hidden {
            edit(Editor::hide);
        }
        hub.notify_window(h as usize);
        if push && login_start {
            hub.change(|s| s.switch(true));
        }
        let workers = hub.start(None);
        if !hidden {
            SetTimer(h, UPDATE, 1000, None);
            ShowWindow(h, SW_SHOW);
        }
        let mut m = zeroed();
        loop {
            let rc = GetMessageW(&mut m, null_mut(), 0, 0);
            if rc <= 0 {
                break;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if !notification.is_null() {
            UnregisterDeviceNotification(notification);
        }
        hub.stop();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1400);
        while workers.iter().any(|v| !v.is_finished()) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Ok(())
    }
}
#[test]
fn initial_window_and_tracking_size_fit_the_work_area() {
    let work = RECT {
        left: 100,
        top: 100,
        right: 1124,
        bottom: 820,
    };
    for scale in [0.75, 1., 1.25, 1.5, 2.] {
        let (w, h) = window_size(scale, (16, 39), work);
        assert!(w <= 1024 && h <= 720);
        assert!(((w - 16) * HEIGHT - (h - 39) * WIDTH).abs() < WIDTH);
    }
    assert_ne!(STYLE & WS_THICKFRAME, 0);
    assert_ne!(STYLE & WS_MAXIMIZEBOX, 0);
}

pub fn alert(error: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(error).as_ptr(),
            w!("PaneLite"),
            MB_ICONERROR,
        );
    }
}
