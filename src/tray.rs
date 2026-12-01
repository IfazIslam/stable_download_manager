use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{self, Pos2};

#[derive(Clone, Copy, Debug)]
pub enum TrayEvent {
    ShowMain,
    OpenMenu(Pos2),
}

pub struct TrayHandle {
    pub rx: Receiver<TrayEvent>,
    #[cfg(windows)]
    hwnd: isize,
}

impl TrayHandle {
    pub fn start(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        #[cfg(windows)]
        {
            let (hwnd_tx, hwnd_rx) = mpsc::channel();
            thread::spawn(move || {
                win_tray_thread(ctx, tx, hwnd_tx);
            });
            let hwnd = hwnd_rx.recv().unwrap_or(0);
            Self { rx, hwnd }
        }
        #[cfg(not(windows))]
        {
            let _ = (ctx, tx);
            Self { rx }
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
const WM_DESTROY: u32 = 0x0002;
#[cfg(windows)]
const WM_CLOSE: u32 = 0x0010;
#[cfg(windows)]
const WM_LBUTTONUP: u32 = 0x0202;
#[cfg(windows)]
const WM_LBUTTONDBLCLK: u32 = 0x0203;
#[cfg(windows)]
const WM_RBUTTONUP: u32 = 0x0205;
#[cfg(windows)]
const WM_CONTEXTMENU: u32 = 0x007B;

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
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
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
    fn DestroyIcon(h_icon: isize) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
}

#[cfg(windows)]
#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
    fn ExtractIconW(h_inst: isize, lpsz_exe_file_name: *const u16, n_icon_index: u32) -> isize;
}

#[cfg(windows)]
struct TrayContext {
    ctx: egui::Context,
    tx: mpsc::Sender<TrayEvent>,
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
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const TrayContext;
        if !ptr.is_null() {
            let tc = unsafe { &*ptr };
            let ev_id = (lparam as u32) & 0xFFFF;
            match ev_id {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    let _ = tc.tx.send(TrayEvent::ShowMain);
                    tc.ctx.request_repaint();
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let mut pt = Point { x: 0, y: 0 };
                    unsafe { GetCursorPos(&mut pt) };
                    let ppp = tc.ctx.pixels_per_point().max(1.0);
                    let pos = Pos2::new(pt.x as f32 / ppp, pt.y as f32 / ppp);
                    let _ = tc.tx.send(TrayEvent::OpenMenu(pos));
                    tc.ctx.request_repaint();
                }
                _ => {}
            }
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
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn win_tray_thread(
    ctx: egui::Context,
    tx: mpsc::Sender<TrayEvent>,
    hwnd_tx: mpsc::Sender<isize>,
) {
    unsafe {
        let h_inst = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide("StableDownloadManagerTrayClass");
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
            lpsz_class_name: cls_name.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc);

        const HWND_MESSAGE: isize = -3;
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            cls_name.as_ptr(),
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

        let tc = Box::new(TrayContext { ctx, tx });
        let tc_ptr = Box::into_raw(tc);
        const GWLP_USERDATA: i32 = -21;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, tc_ptr as isize);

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
        if extracted {
            DestroyIcon(h_icon);
        }
        drop(Box::from_raw(tc_ptr));
    }
}
