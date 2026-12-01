use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;

#[derive(Clone, Copy, Debug)]
pub enum TrayEvent {
    ShowMain,
    NewDownload,
    ToggleQueue,
    OpenSettings,
    Exit,
}

#[derive(Clone, Copy, Debug)]
pub struct TrayTheme {
    pub bg_elevated: (u8, u8, u8),
    pub bg_hover: (u8, u8, u8),
    pub border: (u8, u8, u8),
    pub text_primary: (u8, u8, u8),
    pub accent: (u8, u8, u8),
    pub danger: (u8, u8, u8),
    pub queue_running: bool,
}

impl Default for TrayTheme {
    fn default() -> Self {
        Self {
            bg_elevated: (30, 34, 44),
            bg_hover: (46, 52, 68),
            border: (68, 76, 98),
            text_primary: (236, 240, 248),
            accent: (96, 165, 250),
            danger: (248, 113, 113),
            queue_running: false,
        }
    }
}

pub struct TrayHandle {
    pub rx: Receiver<TrayEvent>,
    #[cfg(windows)]
    hwnd: isize,
    #[cfg(windows)]
    main_hwnd: Arc<AtomicIsize>,
    #[cfg(windows)]
    theme: Arc<Mutex<TrayTheme>>,
}

impl TrayHandle {
    pub fn start(ctx: egui::Context, really_exit: Arc<AtomicBool>) -> Self {
        let (tx, rx) = mpsc::channel();
        #[cfg(windows)]
        {
            let main_hwnd = Arc::new(AtomicIsize::new(0));
            let theme = Arc::new(Mutex::new(TrayTheme::default()));
            let main_hwnd_cl = Arc::clone(&main_hwnd);
            let theme_cl = Arc::clone(&theme);
            let (hwnd_tx, hwnd_rx) = mpsc::channel();
            thread::spawn(move || {
                win_tray_thread(ctx, tx, hwnd_tx, main_hwnd_cl, really_exit, theme_cl);
            });
            let hwnd = hwnd_rx.recv().unwrap_or(0);
            Self {
                rx,
                hwnd,
                main_hwnd,
                theme,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (ctx, tx, really_exit);
            Self { rx }
        }
    }

    pub fn capture_main_hwnd_if_unset(&self) {
        #[cfg(windows)]
        if self.main_hwnd.load(Ordering::Relaxed) == 0 {
            let active = unsafe { GetActiveWindow() };
            if active != 0 {
                self.main_hwnd.store(active, Ordering::Relaxed);
            }
        }
    }

    pub fn update_theme(&self, theme: TrayTheme) {
        #[cfg(windows)]
        if let Ok(mut guard) = self.theme.lock() {
            *guard = theme;
        }
    }

    pub fn destroy(&self) {
        #[cfg(windows)]
        if self.hwnd != 0 {
            unsafe {
                const WM_CLOSE: u32 = 0x0010;
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
const WM_USER: u32 = 0x0400;
#[cfg(windows)]
const WM_TRAYICON: u32 = WM_USER + 100;
#[cfg(windows)]
const WM_SHOW_EXISTING_INSTANCE: u32 = WM_USER + 101;
#[cfg(windows)]
const WM_DESTROY: u32 = 0x0002;
#[cfg(windows)]
const WM_CLOSE: u32 = 0x0010;
#[cfg(windows)]
const WM_ACTIVATE: u32 = 0x0006;
#[cfg(windows)]
const WM_PAINT: u32 = 0x000F;
#[cfg(windows)]
const WM_KEYDOWN: u32 = 0x0100;
#[cfg(windows)]
const WM_MOUSEMOVE: u32 = 0x0200;
#[cfg(windows)]
const WM_LBUTTONUP: u32 = 0x0202;
#[cfg(windows)]
const WM_LBUTTONDBLCLK: u32 = 0x0203;
#[cfg(windows)]
const WM_RBUTTONUP: u32 = 0x0205;
#[cfg(windows)]
const WM_MOUSELEAVE: u32 = 0x02A3;

#[cfg(windows)]
const NIM_ADD: u32 = 0x00000000;
#[cfg(windows)]
const NIM_DELETE: u32 = 0x00000002;
#[cfg(windows)]
const NIF_MESSAGE: u32 = 0x00000001;
#[cfg(windows)]
const NIF_ICON: u32 = 0x00000002;
#[cfg(windows)]
const NIF_TIP: u32 = 0x00000004;

#[cfg(windows)]
const SW_HIDE: i32 = 0;
#[cfg(windows)]
const SW_SHOW: i32 = 5;
#[cfg(windows)]
const SW_RESTORE: i32 = 9;

#[cfg(windows)]
const MENU_W: i32 = 216;
#[cfg(windows)]
const MENU_H: i32 = 204;
#[cfg(windows)]
const ITEM_Y_START: i32 = 38;
#[cfg(windows)]
const ITEM_H: i32 = 30;

#[cfg(windows)]
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
#[repr(C)]
struct PaintStruct {
    hdc: isize,
    f_erase: i32,
    rc_paint: Rect,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[cfg(windows)]
#[repr(C)]
struct TrackMouseEventStruct {
    cb_size: u32,
    dw_flags: u32,
    hwnd_track: isize,
    dw_hover_time: u32,
}

#[cfg(windows)]
#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
}

#[cfg(windows)]
#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: isize,
}

#[cfg(windows)]
#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    h_wnd: isize,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: isize,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: [u8; 16],
    h_balloon_icon: isize,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowExW(
        h_wnd_parent: isize,
        h_wnd_child_after: isize,
        lpsz_class: *const u16,
        lpsz_window: *const u16,
    ) -> isize;
    fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: isize,
        h_menu: isize,
        h_instance: isize,
        lp_param: isize,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn PostQuitMessage(n_exit_code: i32);
    fn GetMessageW(lp_msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(lp_msg: *const Msg) -> i32;
    fn DispatchMessageW(lp_msg: *const Msg) -> isize;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn GetCursorPos(lp_point: *mut Point) -> i32;
    fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
    fn LoadIconW(h_instance: isize, lp_icon_name: usize) -> isize;
    fn LoadCursorW(h_instance: isize, lp_cursor_name: usize) -> isize;
    fn DestroyIcon(h_icon: isize) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        hwnd_insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn GetActiveWindow() -> isize;
    fn BeginPaint(hwnd: isize, lp_paint: *mut PaintStruct) -> isize;
    fn EndPaint(hwnd: isize, lp_paint: *const PaintStruct) -> i32;
    fn InvalidateRect(hwnd: isize, lp_rect: *const Rect, b_erase: i32) -> i32;
    fn FillRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
    fn FrameRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
    fn DrawTextW(
        hdc: isize,
        lpch_text: *const u16,
        cch_text: i32,
        lprc: *mut Rect,
        format: u32,
    ) -> i32;
    fn TrackMouseEvent(lp_event_track: *mut TrackMouseEventStruct) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateSolidBrush(color: u32) -> isize;
    fn CreatePen(i_style: i32, c_width: i32, color: u32) -> isize;
    fn SelectObject(hdc: isize, h: isize) -> isize;
    fn DeleteObject(ho: isize) -> i32;
    fn RoundRect(
        hdc: isize,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> i32;
    fn SetBkMode(hdc: isize, mode: i32) -> i32;
    fn SetTextColor(hdc: isize, color: u32) -> u32;
    fn CreateFontW(
        c_height: i32,
        c_width: i32,
        c_escapement: i32,
        c_orientation: i32,
        c_weight: i32,
        b_italic: u32,
        b_underline: u32,
        b_strike_out: u32,
        i_char_set: u32,
        i_out_precision: u32,
        i_clip_precision: u32,
        i_quality: u32,
        i_pitch_and_family: u32,
        psz_face_name: *const u16,
    ) -> isize;
}

#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, val: *const u32, size: u32) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    fn CreateMutexW(
        lp_mutex_attributes: *const std::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> isize;
    fn GetLastError() -> u32;
}

/// Ensures only one instance of Stable Download Manager runs at a time.
/// If an existing instance is already running (including minimized to tray),
/// signals it to restore & focus its window and returns `true`.
pub fn try_activate_existing_instance() -> bool {
    #[cfg(windows)]
    unsafe {
        const ERROR_ALREADY_EXISTS: u32 = 183;
        const HWND_MESSAGE: isize = -3;
        let mutex_name = to_wide("Local\\StableDownloadManagerSingleInstanceMutex");
        let handle = CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr());
        if handle != 0 && GetLastError() == ERROR_ALREADY_EXISTS {
            let cls = to_wide("StableDownloadManagerTrayClass");
            let existing = FindWindowExW(HWND_MESSAGE, 0, cls.as_ptr(), std::ptr::null());
            if existing != 0 {
                PostMessageW(existing, WM_SHOW_EXISTING_INSTANCE, 0, 0);
            }
            return true;
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
    fn ExtractIconW(h_inst: isize, lpsz_exe_file_name: *const u16, n_icon_index: u32) -> isize;
}

#[cfg(windows)]
fn rgb(c: (u8, u8, u8)) -> u32 {
    (c.0 as u32) | ((c.1 as u32) << 8) | ((c.2 as u32) << 16)
}

#[cfg(windows)]
struct TrayContext {
    ctx: egui::Context,
    tx: mpsc::Sender<TrayEvent>,
    main_hwnd: Arc<AtomicIsize>,
    really_exit: Arc<AtomicBool>,
    theme: Arc<Mutex<TrayTheme>>,
    menu_hwnd: isize,
    hover_idx: i32,
}

#[cfg(windows)]
fn restore_main(tc: &TrayContext) {
    let mh = tc.main_hwnd.load(Ordering::Relaxed);
    if mh != 0 {
        unsafe {
            ShowWindow(mh, SW_RESTORE);
            ShowWindow(mh, SW_SHOW);
            SetForegroundWindow(mh);
        }
    }
    tc.ctx.request_repaint();
}

#[cfg(windows)]
fn item_rect(idx: i32) -> Rect {
    let extra_gap = if idx == 4 { 8 } else { 0 };
    let top = ITEM_Y_START + idx * ITEM_H + extra_gap;
    Rect {
        left: 8,
        top,
        right: MENU_W - 8,
        bottom: top + ITEM_H - 2,
    }
}

#[cfg(windows)]
fn hit_test_item(y: i32) -> i32 {
    for idx in 0..5 {
        let r = item_rect(idx);
        if y >= r.top && y <= r.bottom {
            return idx;
        }
    }
    -1
}

#[cfg(windows)]
unsafe extern "system" fn tray_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    const GWLP_USERDATA: i32 = -21;
    if msg == WM_TRAYICON {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut TrayContext;
        if !ptr.is_null() {
            let tc = unsafe { &mut *ptr };
            let ev_id = (lparam as u32) & 0xFFFF;
            match ev_id {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    let _ = tc.tx.send(TrayEvent::ShowMain);
                    restore_main(tc);
                }
                WM_RBUTTONUP => {
                    if tc.menu_hwnd != 0 {
                        let mut pt = Point { x: 0, y: 0 };
                        unsafe { GetCursorPos(&mut pt) };
                        let scr_w = unsafe { GetSystemMetrics(0) }.max(800);
                        let scr_h = unsafe { GetSystemMetrics(1) }.max(600);
                        let x = (pt.x - MENU_W / 2).clamp(8, scr_w - MENU_W - 8);
                        let y = if pt.y - MENU_H - 8 >= 8 {
                            pt.y - MENU_H - 8
                        } else {
                            (pt.y + 8).clamp(8, scr_h - MENU_H - 8)
                        };
                        tc.hover_idx = -1;
                        const HWND_TOPMOST: isize = -1;
                        const SWP_SHOWWINDOW: u32 = 0x0040;
                        unsafe {
                            SetWindowPos(
                                tc.menu_hwnd,
                                HWND_TOPMOST,
                                x,
                                y,
                                MENU_W,
                                MENU_H,
                                SWP_SHOWWINDOW,
                            );
                            SetForegroundWindow(tc.menu_hwnd);
                            InvalidateRect(tc.menu_hwnd, std::ptr::null(), 1);
                        }
                    }
                }
                _ => {}
            }
        }
        return 0;
    } else if msg == WM_SHOW_EXISTING_INSTANCE {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut TrayContext;
        if !ptr.is_null() {
            let tc = unsafe { &mut *ptr };
            let _ = tc.tx.send(TrayEvent::ShowMain);
            restore_main(tc);
        }
        return 0;
    } else if msg == WM_CLOSE {
        unsafe { DestroyWindow(hwnd) };
        return 0;
    } else if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(windows)]
unsafe extern "system" fn menu_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    const GWLP_USERDATA: i32 = -21;
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut TrayContext;
    match msg {
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) == 0 {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
            }
            return 0;
        }
        WM_KEYDOWN => {
            if wparam == 0x1B {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let tc = unsafe { &mut *ptr };
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let new_hover = hit_test_item(y);
                if new_hover != tc.hover_idx {
                    tc.hover_idx = new_hover;
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                let mut tme = TrackMouseEventStruct {
                    cb_size: std::mem::size_of::<TrackMouseEventStruct>() as u32,
                    dw_flags: 0x00000002, // TME_LEAVE
                    hwnd_track: hwnd,
                    dw_hover_time: 0,
                };
                unsafe { TrackMouseEvent(&mut tme) };
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            if !ptr.is_null() {
                let tc = unsafe { &mut *ptr };
                if tc.hover_idx != -1 {
                    tc.hover_idx = -1;
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                let tc = unsafe { &mut *ptr };
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let idx = hit_test_item(y);
                unsafe { ShowWindow(hwnd, SW_HIDE) };
                match idx {
                    0 => {
                        let _ = tc.tx.send(TrayEvent::ShowMain);
                        restore_main(tc);
                    }
                    1 => {
                        let _ = tc.tx.send(TrayEvent::NewDownload);
                        restore_main(tc);
                    }
                    2 => {
                        let _ = tc.tx.send(TrayEvent::ToggleQueue);
                        tc.ctx.request_repaint();
                    }
                    3 => {
                        let _ = tc.tx.send(TrayEvent::OpenSettings);
                        restore_main(tc);
                    }
                    4 => {
                        tc.really_exit.store(true, Ordering::SeqCst);
                        let _ = tc.tx.send(TrayEvent::Exit);
                        let mh = tc.main_hwnd.load(Ordering::Relaxed);
                        if mh != 0 {
                            unsafe {
                                ShowWindow(mh, SW_SHOW);
                                PostMessageW(mh, WM_CLOSE, 0, 0);
                            }
                        }
                        tc.ctx.request_repaint();
                    }
                    _ => {}
                }
            }
            return 0;
        }
        WM_PAINT => {
            let mut ps: PaintStruct = unsafe { std::mem::zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            if hdc != 0 {
                let (theme, hover_idx) = if !ptr.is_null() {
                    let tc = unsafe { &*ptr };
                    let t = tc.theme.lock().map(|g| *g).unwrap_or_default();
                    (t, tc.hover_idx)
                } else {
                    (TrayTheme::default(), -1)
                };

                unsafe {
                    let full = Rect {
                        left: 0,
                        top: 0,
                        right: MENU_W,
                        bottom: MENU_H,
                    };
                    let bg_brush = CreateSolidBrush(rgb(theme.bg_elevated));
                    FillRect(hdc, &full, bg_brush);
                    DeleteObject(bg_brush);

                    let border_brush = CreateSolidBrush(rgb(theme.border));
                    FrameRect(hdc, &full, border_brush);
                    DeleteObject(border_brush);

                    let font_face = to_wide("Segoe UI");
                    let font_hdr = CreateFontW(
                        15,
                        0,
                        0,
                        0,
                        600,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        5,
                        0,
                        font_face.as_ptr(),
                    );
                    let font_item = CreateFontW(
                        15,
                        0,
                        0,
                        0,
                        400,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        5,
                        0,
                        font_face.as_ptr(),
                    );

                    SetBkMode(hdc, 1); // TRANSPARENT
                    let old_font = SelectObject(hdc, font_hdr);
                    SetTextColor(hdc, rgb(theme.accent));
                    let mut hdr_r = Rect {
                        left: 14,
                        top: 8,
                        right: MENU_W - 12,
                        bottom: 30,
                    };
                    let hdr_w = to_wide("Stable Download Manager");
                    DrawTextW(hdc, hdr_w.as_ptr(), -1, &mut hdr_r, 0x00000024);

                    let sep_brush = CreateSolidBrush(rgb(theme.border));
                    let sep1 = Rect {
                        left: 10,
                        top: 32,
                        right: MENU_W - 10,
                        bottom: 33,
                    };
                    FillRect(hdc, &sep1, sep_brush);

                    let sep2 = Rect {
                        left: 10,
                        top: ITEM_Y_START + 4 * ITEM_H + 2,
                        right: MENU_W - 10,
                        bottom: ITEM_Y_START + 4 * ITEM_H + 3,
                    };
                    FillRect(hdc, &sep2, sep_brush);
                    DeleteObject(sep_brush);

                    SelectObject(hdc, font_item);
                    let queue_label = if theme.queue_running {
                        "Stop Queue"
                    } else {
                        "Start Queue"
                    };
                    let labels = [
                        "Show Window",
                        "New Download",
                        queue_label,
                        "Settings",
                        "Exit",
                    ];

                    for (i, label) in labels.iter().enumerate() {
                        let r = item_rect(i as i32);
                        let hovered = hover_idx == i as i32;
                        let is_exit = i == 4;
                        if hovered {
                            let h_col = if is_exit {
                                (
                                    ((theme.danger.0 as u16 + theme.bg_elevated.0 as u16 * 3) / 4) as u8,
                                    ((theme.danger.1 as u16 + theme.bg_elevated.1 as u16 * 3) / 4) as u8,
                                    ((theme.danger.2 as u16 + theme.bg_elevated.2 as u16 * 3) / 4) as u8,
                                )
                            } else {
                                theme.bg_hover
                            };
                            let hb = CreateSolidBrush(rgb(h_col));
                            let hp = CreatePen(0, 1, rgb(h_col));
                            let ob = SelectObject(hdc, hb);
                            let op = SelectObject(hdc, hp);
                            RoundRect(hdc, r.left, r.top, r.right, r.bottom, 8, 8);
                            SelectObject(hdc, ob);
                            SelectObject(hdc, op);
                            DeleteObject(hb);
                            DeleteObject(hp);
                        }
                        let fg = if is_exit {
                            theme.danger
                        } else if hovered {
                            theme.accent
                        } else {
                            theme.text_primary
                        };
                        SetTextColor(hdc, rgb(fg));
                        let mut tr = Rect {
                            left: r.left + 10,
                            top: r.top,
                            right: r.right - 8,
                            bottom: r.bottom,
                        };
                        let lw = to_wide(label);
                        DrawTextW(hdc, lw.as_ptr(), -1, &mut tr, 0x00000024);
                    }

                    SelectObject(hdc, old_font);
                    DeleteObject(font_hdr);
                    DeleteObject(font_item);
                }
            }
            unsafe { EndPaint(hwnd, &ps) };
            return 0;
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn win_tray_thread(
    ctx: egui::Context,
    tx: mpsc::Sender<TrayEvent>,
    hwnd_tx: mpsc::Sender<isize>,
    main_hwnd: Arc<AtomicIsize>,
    really_exit: Arc<AtomicBool>,
    theme: Arc<Mutex<TrayTheme>>,
) {
    unsafe {
        let h_inst = GetModuleHandleW(std::ptr::null());
        let hand_cursor = LoadCursorW(0, 32649); // IDC_HAND

        let tray_cls = to_wide("StableDownloadManagerTrayClass");
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: tray_wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: 0,
            h_cursor: 0,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: tray_cls.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc);

        let menu_cls = to_wide("StableDownloadManagerTrayMenu");
        let wc_menu = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0x00020000, // CS_DROPSHADOW
            lpfn_wnd_proc: menu_wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: 0,
            h_cursor: hand_cursor,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: menu_cls.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc_menu);

        const HWND_MESSAGE: isize = -3;
        let hwnd = CreateWindowExW(
            0,
            tray_cls.as_ptr(),
            tray_cls.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            0,
            h_inst,
            0,
        );
        let _ = hwnd_tx.send(hwnd);
        if hwnd == 0 {
            return;
        }

        const WS_POPUP: u32 = 0x80000000;
        const WS_EX_TOPMOST: u32 = 0x00000008;
        const WS_EX_TOOLWINDOW: u32 = 0x00000080;
        let menu_hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            menu_cls.as_ptr(),
            menu_cls.as_ptr(),
            WS_POPUP,
            0,
            0,
            MENU_W,
            MENU_H,
            0,
            0,
            h_inst,
            0,
        );
        if menu_hwnd != 0 {
            let pref: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(menu_hwnd, 33, &pref as *const u32, 4);
        }

        let tc = Box::new(TrayContext {
            ctx,
            tx,
            main_hwnd,
            really_exit,
            theme,
            menu_hwnd,
            hover_idx: -1,
        });
        let tc_ptr = Box::into_raw(tc);
        const GWLP_USERDATA: i32 = -21;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, tc_ptr as isize);
        if menu_hwnd != 0 {
            SetWindowLongPtrW(menu_hwnd, GWLP_USERDATA, tc_ptr as isize);
        }

        let exe_w = std::env::current_exe()
            .ok()
            .map(|p| to_wide(&p.to_string_lossy()));
        let mut h_icon = exe_w
            .as_ref()
            .map(|w| ExtractIconW(h_inst, w.as_ptr(), 0))
            .unwrap_or(0);
        let extracted = h_icon != 0 && h_icon != 1;
        if !extracted {
            const IDI_APPLICATION: usize = 32512;
            h_icon = LoadIconW(0, IDI_APPLICATION);
        }

        let mut nid: NotifyIconDataW = std::mem::zeroed();
        nid.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
        nid.h_wnd = hwnd;
        nid.u_id = 1;
        nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.u_callback_message = WM_TRAYICON;
        nid.h_icon = h_icon;
        let tip = "Stable Download Manager";
        for (i, u) in tip.encode_utf16().take(127).enumerate() {
            nid.sz_tip[i] = u;
        }
        Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        Shell_NotifyIconW(NIM_DELETE, &nid);
        if menu_hwnd != 0 {
            DestroyWindow(menu_hwnd);
        }
        if extracted {
            DestroyIcon(h_icon);
        }
        drop(Box::from_raw(tc_ptr));
    }
}
