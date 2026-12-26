// Native Windows 11 system tray icon and owner-drawn right-click popup menu.
// Modeled directly on StatsBar (StatsHelper/src/tray.rs): roomy 28px rows, rounded hover pills,
// Windows 11 DWM rounded corners, dark/light system theme sync, submenus with MDL2 chevrons,
// and live gray status lines.
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;

use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::AppConfig;
use crate::steam;
use crate::util::wide;

pub const TRAY_CLASS_NAME: &str = "SwitchbladeTrayWindow";
pub const WM_OPEN_MAIN: u32 = WM_APP + 2;
const WM_TRAY: u32 = WM_APP + 1;

const ID_OPEN: usize = 100;
const ID_EXIT: usize = 101;
const ID_ACC_BASE: usize = 1000;
const ID_GAME_BASE: usize = 2000;

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static mut TASKBAR_CREATED: u32 = 0;
static mut ICON: HICON = std::ptr::null_mut();

pub fn is_exit_requested() -> bool {
    EXIT_REQUESTED.load(Ordering::SeqCst)
}

pub fn request_exit() {
    crate::flush_window_bounds();
    EXIT_REQUESTED.store(true, Ordering::SeqCst);
    let h = TRAY_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_CLOSE, 0, 0);
        }
    }
    if let Some(app) = APP_HANDLE.get() {
        app.exit(0);
    }
}

/// Checks if another instance is already running; if so, asks it to open its main window.
pub fn notify_existing_instance() -> bool {
    unsafe {
        let hwnd = FindWindowW(wide(TRAY_CLASS_NAME).as_ptr(), std::ptr::null());
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_OPEN_MAIN, 0, 0);
            return true;
        }
    }
    false
}

fn copy_into(dst: &mut [u16], s: &str) {
    for (i, c) in s.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = c;
    }
}

unsafe fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid
}

unsafe fn add_icon(hwnd: HWND) {
    let mut nid = notify_data(hwnd);
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = ICON;
    copy_into(&mut nid.szTip, "Switchblade — Steam account switcher");
    Shell_NotifyIconW(NIM_ADD, &nid);
}

pub unsafe fn show_balloon(title: &str, text: &str) {
    let h = TRAY_HWND.load(Ordering::Relaxed);
    if h == 0 {
        return;
    }
    let mut nid = notify_data(h as HWND);
    nid.uFlags = NIF_INFO;
    copy_into(&mut nid.szInfo, text);
    copy_into(&mut nid.szInfoTitle, title);
    nid.dwInfoFlags = NIIF_INFO;
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

/// Razor-sharp HiDPI tray icon decoded directly from our embedded 64x64 app logo PNG.
unsafe fn make_icon() -> HICON {
    let target_w = GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as u32;
    let target_h = GetSystemMetrics(SM_CYSMICON).clamp(16, 64) as u32;
    let size = target_w.max(target_h);

    let mut bgra: Vec<u32> = vec![0; (size * size) as usize];
    if let Ok(img) = image::load_from_memory(include_bytes!("../icons/64x64.png")) {
        let resized = img
            .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        for (i, p) in resized.pixels().enumerate() {
            let [r, g, b, a] = p.0;
            bgra[i] = ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        }
    }

    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = size as i32;
    bi.bmiHeader.biHeight = -(size as i32);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let color = CreateDIBSection(
        std::ptr::null_mut(),
        &bi,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u32, bgra.len());
    let mask_bytes = vec![0u8; ((size + 7) / 8 * size) as usize];
    let mask = CreateBitmap(size as i32, size as i32, 1, 1, mask_bytes.as_ptr() as *const _);
    let info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: color,
    };
    let icon = CreateIconIndirect(&info);
    DeleteObject(color);
    DeleteObject(mask);
    icon
}

// ---- Owner-drawn Windows 11 tray menu (exact StatsBar / Claude Desktop styling) ----

struct Entry {
    text: Vec<u16>,
    sub: bool,
    spacer: bool,
}

const ROW: i32 = 28;
const SEPARATOR: i32 = 17;
const SPACER: i32 = 11;
const TEXT_X: i32 = 28;
const CHECK_X: i32 = 10;
const RIGHT: i32 = 22;
const SUB_ARROW: i32 = 18;

#[derive(Clone, Copy)]
struct Look {
    dark: bool,
    font: HFONT,
    icons: HFONT,
    dpi: i32,
}

thread_local! {
    static ENTRIES: std::cell::RefCell<Vec<Entry>> = const { std::cell::RefCell::new(Vec::new()) };
    static LOOK: std::cell::Cell<Option<Look>> = const { std::cell::Cell::new(None) };
}

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

fn px(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}

struct Colors {
    back: u32,
    hover: u32,
    text: u32,
    gray: u32,
    line: u32,
    accent: u32,
}

fn colors(dark: bool) -> Colors {
    if dark {
        Colors {
            back: rgb(31, 31, 31),
            hover: rgb(50, 50, 50),
            text: rgb(227, 227, 227),
            gray: rgb(154, 160, 166),
            line: rgb(62, 62, 62),
            accent: rgb(56, 205, 196),
        }
    } else {
        Colors {
            back: rgb(249, 249, 249),
            hover: rgb(234, 234, 234),
            text: rgb(26, 26, 26),
            gray: rgb(95, 99, 104),
            line: rgb(218, 218, 218),
            accent: rgb(18, 138, 131),
        }
    }
}

unsafe fn fill(dc: HDC, r: &RECT, color: u32) {
    let b = CreateSolidBrush(color);
    FillRect(dc, r, b);
    DeleteObject(b);
}

unsafe fn measure_item(
    hwnd: HWND,
    mi: &mut windows_sys::Win32::UI::Controls::MEASUREITEMSTRUCT,
) {
    let Some(look) = LOOK.get() else { return };
    ENTRIES.with(|e| {
        let e = e.borrow();
        let Some(entry) = e.get(mi.itemData) else {
            return;
        };
        if entry.text.is_empty() {
            mi.itemWidth = 0;
            mi.itemHeight = px(if entry.spacer { SPACER } else { SEPARATOR }, look.dpi) as u32;
            return;
        }
        let dc = GetDC(hwnd);
        let old = SelectObject(dc, look.font);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, entry.text.as_ptr(), entry.text.len() as i32, &mut size);
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        let extra = TEXT_X + RIGHT + if entry.sub { SUB_ARROW } else { 0 };
        let windows_adds = GetSystemMetrics(SM_CXMENUCHECK) - 1;
        mi.itemWidth = (size.cx + px(extra, look.dpi) - windows_adds).max(0) as u32;
        mi.itemHeight = px(ROW, look.dpi) as u32;
    });
}

unsafe fn draw_item(di: &windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT) {
    use windows_sys::Win32::UI::Controls::{
        ODS_CHECKED, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED,
    };
    let Some(look) = LOOK.get() else { return };
    let c = colors(look.dark);
    let (dc, r, dpi) = (di.hDC, di.rcItem, look.dpi);
    ENTRIES.with(|e| {
        let e = e.borrow();
        let Some(entry) = e.get(di.itemData) else {
            return;
        };
        fill(dc, &r, c.back);
        if entry.spacer {
            // blank vertical breathing room
        } else if entry.text.is_empty() {
            let y = (r.top + r.bottom) / 2;
            fill(
                dc,
                &RECT {
                    left: r.left,
                    top: y,
                    right: r.right,
                    bottom: y + px(1, dpi).max(1),
                },
                c.line,
            );
        } else {
            let grayed = di.itemState & (ODS_GRAYED | ODS_DISABLED) != 0;
            if di.itemState & ODS_SELECTED != 0 && !grayed {
                let brush = CreateSolidBrush(c.hover);
                let pen = CreatePen(PS_SOLID, 1, c.hover);
                let (ob, op) = (SelectObject(dc, brush), SelectObject(dc, pen));
                let round = px(8, dpi);
                RoundRect(
                    dc,
                    r.left + px(5, dpi),
                    r.top + px(1, dpi),
                    r.right - px(5, dpi),
                    r.bottom - px(1, dpi),
                    round,
                    round,
                );
                SelectObject(dc, ob);
                SelectObject(dc, op);
                DeleteObject(brush);
                DeleteObject(pen);
            }
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, if grayed { c.gray } else { c.text });
            let old = SelectObject(dc, look.font);
            let mut tr = RECT {
                left: r.left + px(TEXT_X, dpi),
                right: r.right - px(if entry.sub { RIGHT + SUB_ARROW } else { RIGHT }, dpi),
                ..r
            };
            let mut text = entry.text.clone();
            DrawTextW(
                dc,
                text.as_mut_ptr(),
                text.len() as i32,
                &mut tr,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, look.icons);
            if di.itemState & ODS_CHECKED != 0 {
                SetTextColor(dc, c.accent);
                let mut check: Vec<u16> = vec![0xE73E]; // CheckMark in Segoe MDL2 Assets
                let mut cr = RECT {
                    left: r.left + px(CHECK_X, dpi),
                    right: r.left + px(TEXT_X, dpi),
                    ..r
                };
                DrawTextW(
                    dc,
                    check.as_mut_ptr(),
                    1,
                    &mut cr,
                    DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX,
                );
            }
            if entry.sub {
                SetTextColor(dc, c.gray);
                let mut chevron: Vec<u16> = vec![0xE76C]; // ChevronRight
                let mut cr = RECT {
                    right: r.right - px(RIGHT - 6, dpi),
                    ..r
                };
                DrawTextW(
                    dc,
                    chevron.as_mut_ptr(),
                    1,
                    &mut cr,
                    DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_NOPREFIX,
                );
            }
            SelectObject(dc, old);
        }
    });
    ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
}

unsafe extern "system" fn menu_window_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    if code >= 0 {
        let cw = &*(lp as *const CWPSTRUCT);
        if cw.message == WM_CREATE {
            let mut class = [0u16; 16];
            let n = GetClassNameW(cw.hwnd, class.as_mut_ptr(), class.len() as i32) as usize;
            let expected: Vec<u16> = "#32768".encode_utf16().collect();
            if class[..n] == expected[..] {
                let corner = DWMWCP_ROUND;
                DwmSetWindowAttribute(
                    cw.hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as _,
                    &corner as *const _ as *const _,
                    4,
                );
                if let Some(look) = LOOK.get() {
                    let border: u32 = if look.dark {
                        rgb(46, 46, 46)
                    } else {
                        rgb(222, 222, 222)
                    };
                    DwmSetWindowAttribute(
                        cw.hwnd,
                        DWMWA_BORDER_COLOR as _,
                        &border as *const _ as *const _,
                        4,
                    );
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
}

unsafe fn apply_menu_theme() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut light: u32 = 1;
    let mut size = 4u32;
    RegGetValueW(
        HKEY_CURRENT_USER,
        wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
        wide("AppsUseLightTheme").as_ptr(),
        RRF_RT_REG_DWORD,
        std::ptr::null_mut(),
        &mut light as *mut u32 as *mut _,
        &mut size,
    );
    let dark = light == 0;
    let ux = LoadLibraryW(wide("uxtheme.dll").as_ptr());
    if ux.is_null() {
        return dark;
    }
    if let Some(f) = GetProcAddress(ux, 135usize as *const u8) {
        let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
        set_mode(if dark { 2 } else { 3 });
    }
    if let Some(f) = GetProcAddress(ux, 136usize as *const u8) {
        let flush: unsafe extern "system" fn() = std::mem::transmute(f);
        flush();
    }
    dark
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

unsafe fn show_menu(hwnd: HWND, at: Option<POINT>) {
    let status = steam::get_status().ok();
    let accounts = steam::get_accounts().unwrap_or_default();
    let games = steam::get_installed_games(&accounts).unwrap_or_default();
    let cfg = AppConfig::load();

    // Build quick-launch game list: pinned games first, or fallback to up to 10 non-tool games
    let mut quick_games: Vec<(u32, String, String)> = Vec::new();
    let mut pinned: Vec<_> = games
        .iter()
        .filter(|g| !g.is_tool && cfg.get_game(g.app_id).pinned_to_tray)
        .collect();
    if pinned.is_empty() {
        pinned = games.iter().filter(|g| !g.is_tool).take(10).collect();
    }
    for g in pinned {
        let gc = cfg.get_game(g.app_id);
        let acc = gc
            .account_name
            .or_else(|| g.last_owner_account.clone())
            .or_else(|| cfg.default_account.clone())
            .or_else(|| accounts.first().map(|a| a.account_name.clone()))
            .unwrap_or_default();
        if !acc.is_empty() {
            let label = gc.custom_name.unwrap_or_else(|| g.name.clone());
            quick_games.push((g.app_id, label, acc));
        }
    }

    let dark = apply_menu_theme();
    let screen = GetDC(std::ptr::null_mut());
    let dpi = GetDeviceCaps(screen, LOGPIXELSY as _);
    ReleaseDC(std::ptr::null_mut(), screen);
    let font = CreateFontW(
        -px(12, dpi),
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
        wide("Segoe UI").as_ptr(),
    );
    let icons = CreateFontW(
        -px(10, dpi),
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
        wide("Segoe MDL2 Assets").as_ptr(),
    );
    LOOK.set(Some(Look {
        dark,
        font,
        icons,
        dpi,
    }));
    ENTRIES.with(|e| e.borrow_mut().clear());

    let m = CreatePopupMenu();
    let add = |menu: HMENU, flags: u32, id: usize, text: &str| {
        let index = ENTRIES.with(|e| {
            let mut e = e.borrow_mut();
            let spacer = text == " ";
            let text_w = if spacer {
                Vec::new()
            } else {
                text.encode_utf16().collect()
            };
            e.push(Entry {
                text: text_w,
                sub: flags & MF_POPUP != 0,
                spacer,
            });
            e.len() - 1
        });
        AppendMenuW(menu, flags | MF_OWNERDRAW, id, index as *const u16);
    };
    let spacer = |menu: HMENU| add(menu, MF_SEPARATOR, 0, " ");

    spacer(m);
    add(m, 0, ID_OPEN, "Open Switchblade...");
    add(m, MF_SEPARATOR, 0, "");

    // Submenu: Switch Account
    let acc_sub = CreatePopupMenu();
    spacer(acc_sub);
    if accounts.is_empty() {
        add(acc_sub, MF_GRAYED, 0, "No Steam accounts detected");
    } else {
        for (i, acc) in accounts.iter().enumerate() {
            let label = if acc.persona_name.eq_ignore_ascii_case(&acc.account_name) {
                acc.account_name.clone()
            } else {
                format!("{}  ({})", acc.account_name, shorten(&acc.persona_name, 18))
            };
            let flags = if acc.is_active { MF_CHECKED } else { 0 };
            add(acc_sub, flags, ID_ACC_BASE + i, &label);
        }
    }
    spacer(acc_sub);
    add(m, MF_POPUP, acc_sub as usize, "Switch Account");

    // Submenu: Quick Launch
    let game_sub = CreatePopupMenu();
    spacer(game_sub);
    if quick_games.is_empty() {
        add(game_sub, MF_GRAYED, 0, "No games detected");
    } else {
        for (i, (_, name, acc)) in quick_games.iter().enumerate() {
            let label = format!("{}  —  {}", shorten(name, 26), acc);
            add(game_sub, 0, ID_GAME_BASE + i, &label);
        }
    }
    spacer(game_sub);
    add(m, MF_POPUP, game_sub as usize, "Quick Launch");

    add(m, MF_SEPARATOR, 0, "");

    // Gray status rows (StatsBar style)
    let active_line = match &status {
        Some(s) if s.is_running => match (&s.active_account_name, &s.active_persona_name) {
            (Some(a), Some(p)) if !a.eq_ignore_ascii_case(p) => {
                format!("Active: {a} ({})", shorten(p, 16))
            }
            (Some(a), _) => format!("Active: {a}"),
            _ => "Steam: signing in...".to_string(),
        },
        Some(s) if !s.auto_login_user.is_empty() => {
            format!("Steam: closed (next: {})", s.auto_login_user)
        }
        _ => "Steam: not running".to_string(),
    };
    let shortcut_count = cfg
        .games
        .values()
        .filter(|g| g.start_menu_shortcut || g.desktop_shortcut)
        .count();
    let count_line = format!(
        "Accounts: {} · Smart shortcuts: {}",
        accounts.len(),
        shortcut_count
    );

    add(m, MF_GRAYED, 1, &active_line);
    add(m, MF_GRAYED, 2, &count_line);

    add(m, MF_SEPARATOR, 0, "");
    add(m, 0, ID_EXIT, "Exit");
    spacer(m);

    // Apply uniform dark/light menu background to main menu + submenus
    let back = CreateSolidBrush(colors(dark).back);
    let mut info: MENUINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND | MIM_APPLYTOSUBMENUS;
    info.hbrBack = back;
    SetMenuInfo(m, &info);

    let mut pt = POINT { x: 0, y: 0 };
    match at {
        Some(p) => pt = p,
        None => {
            GetCursorPos(&mut pt);
        }
    }
    SetForegroundWindow(hwnd);
    let hook = SetWindowsHookExW(
        WH_CALLWNDPROC,
        Some(menu_window_hook),
        std::ptr::null_mut(),
        windows_sys::Win32::System::Threading::GetCurrentThreadId(),
    );
    let cmd = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    ) as usize;
    if !hook.is_null() {
        UnhookWindowsHookEx(hook);
    }
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(m);
    LOOK.set(None);
    DeleteObject(back);
    DeleteObject(font);
    DeleteObject(icons);

    if cmd == ID_OPEN {
        open_main_window();
    } else if cmd == ID_EXIT {
        request_exit();
    } else if cmd >= ID_ACC_BASE && cmd < ID_GAME_BASE {
        let idx = cmd - ID_ACC_BASE;
        if let Some(acc) = accounts.get(idx) {
            let name = acc.account_name.clone();
            let silent = cfg.silent_steam_launch;
            std::thread::spawn(move || {
                match steam::switch_and_launch(&name, None, silent) {
                    Ok(msg) => unsafe { show_balloon("Switchblade", &msg) },
                    Err(err) => unsafe { show_balloon("Switch failed", &err) },
                }
                if let Some(app) = APP_HANDLE.get() {
                    let _ = app.emit("steam-state-changed", ());
                }
            });
        }
    } else if cmd >= ID_GAME_BASE {
        let idx = cmd - ID_GAME_BASE;
        if let Some((app_id, game_name, acc)) = quick_games.get(idx).cloned() {
            let silent = cfg.silent_steam_launch;
            std::thread::spawn(move || {
                match steam::switch_and_launch(&acc, Some(app_id), silent) {
                    Ok(_) => unsafe {
                        show_balloon(
                            "Switchblade",
                            &format!("Launching {game_name} on {acc}"),
                        )
                    },
                    Err(err) => unsafe { show_balloon("Launch failed", &err) },
                }
                if let Some(app) = APP_HANDLE.get() {
                    let _ = app.emit("steam-state-changed", ());
                }
            });
        }
    }
}

fn open_main_window() {
    if let Some(app) = APP_HANDLE.get() {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            crate::show_or_create_main_window(&handle);
        });
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            let ev = (lp & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                open_main_window();
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                show_menu(hwnd, None);
            }
            0
        }
        WM_OPEN_MAIN => {
            open_main_window();
            0
        }
        WM_MEASUREITEM if wp == 0 => {
            measure_item(
                hwnd,
                &mut *(lp as *mut windows_sys::Win32::UI::Controls::MEASUREITEMSTRUCT),
            );
            1
        }
        WM_DRAWITEM if wp == 0 => {
            draw_item(&*(lp as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT));
            1
        }
        WM_DESTROY => {
            let nid = notify_data(hwnd);
            Shell_NotifyIconW(NIM_DELETE, &nid);
            PostQuitMessage(0);
            0
        }
        _ if msg == TASKBAR_CREATED && msg != 0 => {
            add_icon(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn create_window() -> HWND {
    let class = wide(TRAY_CLASS_NAME);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = GetModuleHandleW(std::ptr::null());
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    CreateWindowExW(
        0,
        class.as_ptr(),
        class.as_ptr(),
        0,
        0,
        0,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        wc.hInstance,
        std::ptr::null(),
    )
}

pub fn start(app: AppHandle) {
    let _ = APP_HANDLE.set(app);
    let _ = std::thread::Builder::new()
        .name("win32-tray".into())
        .spawn(|| unsafe {
            TASKBAR_CREATED = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            ICON = make_icon();
            let hwnd = create_window();
            TRAY_HWND.store(hwnd as isize, Ordering::Relaxed);
            add_icon(hwnd);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
}
