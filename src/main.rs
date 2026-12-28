//! Monitor ultraligero de batería para mouse inalámbrico ATK 8k dongle-L1 (VID_373B:PID_1155).
//! - 100% user-mode Win32 puro (`Shell_NotifyIconW` + GDI32 + `hidapi`), 0 MB VRAM, < 4 MB RAM.
//! - Polling seguro cada 90 segundos (solo MI_03 `0xFF05`) + refresco inmediato al clic izquierdo.
//! - Conserva el último porcentaje atenuado cuando el mouse entra en suspensión o se desconecta.
//! - Notificación discreta única cuando la batería baja a <= 15% (se resetea solo al subir > 15%).

#![windows_subsystem = "windows"]

mod hid;
mod icon;

use crate::hid::BatteryStatus;
use crate::icon::{DestroyIcon, Hicon, IconMode, create_tray_icon};
use std::ffi::c_void;
use std::mem;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;

type Bool = i32;
type Uint = u32;
type Dword = u32;
type Handle = *mut c_void;
type Hinstance = *mut c_void;
type Hwnd = *mut c_void;
type Hcursor = *mut c_void;
type Hbrush = *mut c_void;
type Hmenu = *mut c_void;
type Wparam = usize;
type Lparam = isize;
type Lresult = isize;

const ERROR_ALREADY_EXISTS: Dword = 183;
const WM_DESTROY: Uint = 0x0002;
const WM_CLOSE: Uint = 0x0010;
const WM_NULL: Uint = 0x0000;
const WM_TIMER: Uint = 0x0113;
const WM_COMMAND: Uint = 0x0111;
const WM_LBUTTONUP: Uint = 0x0202;
const WM_RBUTTONUP: Uint = 0x0205;
const WM_APP: Uint = 0x8000;
const WM_TRAYICON: Uint = WM_APP + 1;
const WM_POLL_RESULT: Uint = WM_APP + 2;

const TIMER_POLL_ID: usize = 1;
const POLL_INTERVAL_MS: Uint = 90_000; // 90 segundos (seguro para polling 8K en juegos)

const ID_MENU_STATUS: usize = 1000;
const ID_MENU_TOGGLE_STYLE: usize = 1001;
const ID_MENU_REFRESH: usize = 1002;
const ID_MENU_EXIT: usize = 1003;

const MF_STRING: Uint = 0x0000_0000;
const MF_GRAYED: Uint = 0x0000_0001;
const MF_SEPARATOR: Uint = 0x0000_0800;
const TPM_RIGHTBUTTON: Uint = 0x0002;
const TPM_BOTTOMALIGN: Uint = 0x0020;

const NIM_ADD: Dword = 0x0000_0000;
const NIM_MODIFY: Dword = 0x0000_0001;
const NIM_DELETE: Dword = 0x0000_0002;

const NIF_MESSAGE: Uint = 0x0000_0001;
const NIF_ICON: Uint = 0x0000_0002;
const NIF_TIP: Uint = 0x0000_0004;
const NIF_INFO: Uint = 0x0000_0010;

const NIIF_WARNING: Dword = 0x0000_0002;
const NIIF_NOSOUND: Dword = 0x0000_0010;

const TRAY_UID: Uint = 1;
const MUTEX_NAME: &str = r"Local\MouseBatt_ATK_Tray_Mutex";
const WND_CLASS: &str = "MouseBatt_ATK_TrayHost";
const LOW_BATTERY_THRESHOLD: u8 = 15;

type WndProc = unsafe extern "system" fn(Hwnd, Uint, Wparam, Lparam) -> Lresult;

#[repr(C)]
struct WndClassW {
    style: Uint,
    lpfn_wnd_proc: WndProc,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Hicon,
    h_cursor: Hcursor,
    hbr_background: Hbrush,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: Uint,
    w_param: Wparam,
    l_param: Lparam,
    time: Dword,
    pt: Point,
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: Dword,
    h_wnd: Hwnd,
    u_id: Uint,
    u_flags: Uint,
    u_callback_message: Uint,
    h_icon: Hicon,
    sz_tip: [u16; 128],
    dw_state: Dword,
    dw_state_mask: Dword,
    sz_info: [u16; 256],
    u_timeout_or_version: Uint,
    sz_info_title: [u16; 64],
    dw_info_flags: Dword,
    guid_item: Guid,
    h_balloon_icon: Hicon,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *mut c_void,
        b_initial_owner: Bool,
        lp_name: *const u16,
    ) -> Handle;
    fn CloseHandle(h_object: Handle) -> Bool;
    fn GetLastError() -> Dword;
    fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
    fn RegisterWindowMessageW(lp_string: *const u16) -> Uint;
    fn CreateWindowExW(
        dw_ex_style: Dword,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: Dword,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: Hwnd,
        h_menu: Handle,
        h_instance: Hinstance,
        lp_param: *mut c_void,
    ) -> Hwnd;
    fn DestroyWindow(h_wnd: Hwnd) -> Bool;
    fn DefWindowProcW(h_wnd: Hwnd, msg: Uint, w_param: Wparam, l_param: Lparam) -> Lresult;
    fn GetMessageW(
        lp_msg: *mut Msg,
        h_wnd: Hwnd,
        w_msg_filter_min: Uint,
        w_msg_filter_max: Uint,
    ) -> Bool;
    fn TranslateMessage(lp_msg: *const Msg) -> Bool;
    fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
    fn PostMessageW(h_wnd: Hwnd, msg: Uint, w_param: Wparam, l_param: Lparam) -> Bool;
    fn PostQuitMessage(n_exit_code: i32);
    fn SetTimer(h_wnd: Hwnd, n_id_event: usize, u_elapse: Uint, lp_timer_func: *const c_void)
        -> usize;
    fn KillTimer(h_wnd: Hwnd, u_id_event: usize) -> Bool;
    fn GetCursorPos(lp_point: *mut Point) -> Bool;
    fn SetForegroundWindow(h_wnd: Hwnd) -> Bool;
    fn CreatePopupMenu() -> Hmenu;
    fn AppendMenuW(h_menu: Hmenu, u_flags: Uint, u_id_new_item: usize, lp_new_item: *const u16)
        -> Bool;
    fn TrackPopupMenu(
        h_menu: Hmenu,
        u_flags: Uint,
        x: i32,
        y: i32,
        n_reserved: i32,
        h_wnd: Hwnd,
        prc_rect: *const c_void,
    ) -> Bool;
    fn DestroyMenu(h_menu: Hmenu) -> Bool;
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(dw_message: Dword, lp_data: *const NotifyIconDataW) -> Bool;
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn write_fixed_wide<const N: usize>(dst: &mut [u16; N], text: &str) {
    dst.fill(0);
    for (i, unit) in text.encode_utf16().take(N - 1).enumerate() {
        dst[i] = unit;
    }
}

struct AppState {
    last_known_pct: Option<u8>,
    last_status: BatteryStatus,
    icon_mode: IconMode,
    low_notified: bool,
    current_icon: isize,
    tray_added: bool,
    taskbar_created_msg: Uint,
}

impl AppState {
    fn new(taskbar_created_msg: Uint) -> Self {
        Self {
            last_known_pct: None,
            last_status: BatteryStatus::Sleeping,
            icon_mode: IconMode::Battery,
            low_notified: false,
            current_icon: 0,
            tray_added: false,
            taskbar_created_msg,
        }
    }

    fn is_dimmed(&self) -> bool {
        !matches!(self.last_status, BatteryStatus::Awake(_))
    }

    fn toggle_menu_label(&self) -> &'static str {
        match self.icon_mode {
            IconMode::Battery => "Mostrar porcentaje",
            IconMode::Numeric => "Mostrar batería",
        }
    }

    fn tooltip_text(&self) -> String {
        match (self.last_status, self.last_known_pct) {
            (BatteryStatus::Awake(p), _) => format!("ATK 8K — Batería: {p}% (activo)"),
            (BatteryStatus::Sleeping, Some(p)) => {
                format!("ATK 8K — Última lectura: {p}% (en reposo)")
            }
            (BatteryStatus::Sleeping, None) => "ATK 8K — En reposo (mueve el mouse)".to_string(),
            (BatteryStatus::DongleDisconnected, Some(p)) => {
                format!("ATK 8K — Última lectura: {p}% (dongle desconectado)")
            }
            (BatteryStatus::DongleDisconnected, None) => {
                "ATK 8K — Dongle desconectado".to_string()
            }
        }
    }

    fn menu_status_text(&self) -> String {
        match (self.last_status, self.last_known_pct) {
            (BatteryStatus::Awake(p), _) => format!("ATK 8K: {p}% (Activo)"),
            (BatteryStatus::Sleeping, Some(p)) => format!("ATK 8K: {p}% (En reposo)"),
            (BatteryStatus::Sleeping, None) => "ATK 8K: En reposo".to_string(),
            (BatteryStatus::DongleDisconnected, Some(p)) => {
                format!("ATK 8K: {p}% (Sin dongle)")
            }
            (BatteryStatus::DongleDisconnected, None) => "ATK 8K: Dongle desconectado".to_string(),
        }
    }
}

enum PollReq {
    Query,
    Shutdown,
}

static STATE: OnceLock<Mutex<AppState>> = OnceLock::new();
static POLL_TX: OnceLock<Sender<PollReq>> = OnceLock::new();

fn make_nid(hwnd: Hwnd) -> NotifyIconDataW {
    let mut nid: NotifyIconDataW = unsafe { mem::zeroed() };
    nid.cb_size = mem::size_of::<NotifyIconDataW>() as Dword;
    nid.h_wnd = hwnd;
    nid.u_id = TRAY_UID;
    nid.u_callback_message = WM_TRAYICON;
    nid
}

fn update_tray(hwnd: Hwnd, st: &mut AppState, notify_low_pct: Option<u8>, force_add: bool) {
    let new_icon = create_tray_icon(st.icon_mode, st.last_known_pct, st.is_dimmed());

    let icon_to_use = if let Some(h) = new_icon {
        let old = st.current_icon;
        st.current_icon = h as isize;
        if old != 0 {
            unsafe {
                DestroyIcon(old as Hicon);
            }
        }
        h
    } else {
        st.current_icon as Hicon
    };

    let mut nid = make_nid(hwnd);
    nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.h_icon = icon_to_use;
    write_fixed_wide(&mut nid.sz_tip, &st.tooltip_text());

    if let Some(pct) = notify_low_pct {
        nid.u_flags |= NIF_INFO;
        nid.dw_info_flags = NIIF_WARNING | NIIF_NOSOUND;
        write_fixed_wide(&mut nid.sz_info_title, "Batería baja del mouse");
        write_fixed_wide(
            &mut nid.sz_info,
            &format!("ATK 8K al {pct}%. Conecta el cable pronto."),
        );
    }

    let op = if force_add || !st.tray_added {
        NIM_ADD
    } else {
        NIM_MODIFY
    };
    let ok = unsafe { Shell_NotifyIconW(op, &nid) };
    if ok != 0 {
        st.tray_added = true;
    } else if op == NIM_MODIFY {
        // Si Explorer se reinició y perdió el ícono, reintentamos con NIM_ADD.
        if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } != 0 {
            st.tray_added = true;
        }
    }
}

fn remove_tray(hwnd: Hwnd, st: &mut AppState) {
    if st.tray_added {
        let nid = make_nid(hwnd);
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        st.tray_added = false;
    }
    if st.current_icon != 0 {
        unsafe {
            DestroyIcon(st.current_icon as Hicon);
        }
        st.current_icon = 0;
    }
}

fn show_context_menu(hwnd: Hwnd, status_line: &str, toggle_label: &str) {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }

    let status_w = to_wide_null(status_line);
    let toggle_w = to_wide_null(toggle_label);
    let refresh_w = to_wide_null("Actualizar ahora");
    let exit_w = to_wide_null("Salir");

    unsafe {
        AppendMenuW(menu, MF_STRING | MF_GRAYED, ID_MENU_STATUS, status_w.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, ID_MENU_TOGGLE_STYLE, toggle_w.as_ptr());
        AppendMenuW(menu, MF_STRING, ID_MENU_REFRESH, refresh_w.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, ID_MENU_EXIT, exit_w.as_ptr());

        let mut pt = Point { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

fn encode_status(s: BatteryStatus) -> (Wparam, Lparam) {
    match s {
        BatteryStatus::Awake(pct) => (1, pct as Lparam),
        BatteryStatus::Sleeping => (2, 0),
        BatteryStatus::DongleDisconnected => (3, 0),
    }
}

fn decode_status(w: Wparam, l: Lparam) -> BatteryStatus {
    match w {
        1 => BatteryStatus::Awake((l as u8).min(100)),
        2 => BatteryStatus::Sleeping,
        _ => BatteryStatus::DongleDisconnected,
    }
}

fn request_poll() {
    if let Some(tx) = POLL_TX.get() {
        let _ = tx.send(PollReq::Query);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: Hwnd,
    msg: Uint,
    w_param: Wparam,
    l_param: Lparam,
) -> Lresult {
    // Re-añadir ícono automáticamente si explorer.exe se reinicia
    if let Some(lock) = STATE.get() {
        if let Ok(mut st) = lock.lock() {
            if st.taskbar_created_msg != 0 && msg == st.taskbar_created_msg {
                update_tray(hwnd, &mut st, None, true);
                return 0;
            }
        }
    }

    match msg {
        WM_TIMER if w_param == TIMER_POLL_ID => {
            request_poll();
            0
        }
        WM_POLL_RESULT => {
            let reading = decode_status(w_param, l_param);
            if let Some(lock) = STATE.get() {
                if let Ok(mut st) = lock.lock() {
                    st.last_status = reading;
                    let mut notify_pct: Option<u8> = None;

                    if let BatteryStatus::Awake(pct) = reading {
                        st.last_known_pct = Some(pct);
                        if pct <= LOW_BATTERY_THRESHOLD {
                            if !st.low_notified {
                                st.low_notified = true;
                                notify_pct = Some(pct);
                            }
                        } else {
                            // Solo se vuelve a armar la alerta cuando la batería sube por encima de 15%.
                            st.low_notified = false;
                        }
                    }

                    update_tray(hwnd, &mut st, notify_pct, false);
                }
            }
            0
        }
        WM_TRAYICON => {
            let event = (l_param & 0xFFFF) as Uint;
            if event == WM_LBUTTONUP {
                request_poll();
            } else if event == WM_RBUTTONUP {
                let (status_line, toggle_label) = STATE
                    .get()
                    .and_then(|l| l.lock().ok())
                    .map(|st| (st.menu_status_text(), st.toggle_menu_label()))
                    .unwrap_or_else(|| ("ATK 8K".to_string(), "Mostrar porcentaje"));
                show_context_menu(hwnd, &status_line, toggle_label);
            }
            0
        }
        WM_COMMAND => {
            let cmd_id = w_param & 0xFFFF;
            match cmd_id {
                ID_MENU_TOGGLE_STYLE => {
                    if let Some(lock) = STATE.get() {
                        if let Ok(mut st) = lock.lock() {
                            st.icon_mode = match st.icon_mode {
                                IconMode::Battery => IconMode::Numeric,
                                IconMode::Numeric => IconMode::Battery,
                            };
                            update_tray(hwnd, &mut st, None, false);
                        }
                    }
                }
                ID_MENU_REFRESH => request_poll(),
                ID_MENU_EXIT => unsafe {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                },
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            unsafe {
                KillTimer(hwnd, TIMER_POLL_ID);
            }
            if let Some(lock) = STATE.get() {
                if let Ok(mut st) = lock.lock() {
                    remove_tray(hwnd, &mut st);
                }
            }
            unsafe {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) },
    }
}

fn main() {
    // 1. Mutex de instancia única para no duplicar íconos en la bandeja
    let mutex_w = to_wide_null(MUTEX_NAME);
    let mutex_handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, mutex_w.as_ptr()) };
    if mutex_handle.is_null() {
        return;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(mutex_handle);
        }
        return;
    }

    // DPI Per-Monitor V2 para icono numérico nítido en pantallas 100%-200%
    unsafe {
        SetProcessDpiAwarenessContext(-4isize);
    }

    let taskbar_msg_w = to_wide_null("TaskbarCreated");
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_msg_w.as_ptr()) };
    let _ = STATE.set(Mutex::new(AppState::new(taskbar_created_msg)));

    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let cls_w = to_wide_null(WND_CLASS);
    let wc = WndClassW {
        style: 0,
        lpfn_wnd_proc: wnd_proc,
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: std::ptr::null_mut(),
        h_cursor: std::ptr::null_mut(),
        hbr_background: std::ptr::null_mut(),
        lpsz_menu_name: std::ptr::null(),
        lpsz_class_name: cls_w.as_ptr(),
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls_w.as_ptr(),
            cls_w.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        )
    };
    if hwnd.is_null() {
        unsafe {
            CloseHandle(mutex_handle);
        }
        return;
    }

    // 2. Hilo dedicado ultraligero para consultas HID (evita bloquear el menú del tray)
    let (tx, rx) = mpsc::channel::<PollReq>();
    let _ = POLL_TX.set(tx.clone());
    let hwnd_raw = hwnd as isize;
    let poll_thread = thread::Builder::new()
        .name("atk-hid-poll".into())
        .spawn(move || {
            while let Ok(req) = rx.recv() {
                match req {
                    PollReq::Shutdown => break,
                    PollReq::Query => {
                        // Vacía solicitudes redundantes si el usuario hizo varios clics rápidos
                        while let Ok(next) = rx.try_recv() {
                            if matches!(next, PollReq::Shutdown) {
                                return;
                            }
                        }
                        let status = hid::query_battery();
                        let (w, l) = encode_status(status);
                        unsafe {
                            PostMessageW(hwnd_raw as Hwnd, WM_POLL_RESULT, w, l);
                        }
                    }
                }
            }
        })
        .ok();

    // 3. Registrar ícono inicial y lanzar lectura inmediata + timer cada 90 segundos
    if let Some(lock) = STATE.get() {
        if let Ok(mut st) = lock.lock() {
            update_tray(hwnd, &mut st, None, true);
        }
    }
    request_poll();
    unsafe {
        SetTimer(hwnd, TIMER_POLL_ID, POLL_INTERVAL_MS, std::ptr::null());
    }

    // 4. Bucle Win32 puro (bloquea en GetMessageW -> 0.0% CPU en reposo)
    let mut msg: Msg = unsafe { mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let _ = tx.send(PollReq::Shutdown);
    if let Some(h) = poll_thread {
        let _ = h.join();
    }
    unsafe {
        CloseHandle(mutex_handle);
    }
}
