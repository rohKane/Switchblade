#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod shortcuts;
mod steam;
mod tray;
mod util;

use serde::Serialize;
use std::sync::Mutex;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, Position, RunEvent, Size, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use config::{AppConfig, GameConfig, WindowBounds};
use steam::{InstalledGame, SteamAccount, SteamStatus};

static LAST_WINDOW_BOUNDS: Mutex<Option<WindowBounds>> = Mutex::new(None);

fn point_on_any_monitor(x: i32, y: i32) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
    unsafe { !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_null() }
}

fn capture_window_bounds(win: &WebviewWindow) {
    if !win.is_visible().unwrap_or(false) || win.is_minimized().unwrap_or(false) {
        return;
    }
    let maximized = win.is_maximized().unwrap_or(false);
    let mut guard = LAST_WINDOW_BOUNDS.lock().unwrap();
    if maximized {
        if let Some(ref mut prev) = *guard {
            prev.maximized = true;
        } else {
            let existing = AppConfig::load().window.unwrap_or(WindowBounds {
                width: 1060.0,
                height: 700.0,
                x: None,
                y: None,
                maximized: true,
            });
            *guard = Some(WindowBounds {
                maximized: true,
                ..existing
            });
        }
        return;
    }

    let Ok(size) = win.inner_size() else { return };
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    let width = (size.width as f64 / scale).round();
    let height = (size.height as f64 / scale).round();
    if width < 800.0 || height < 500.0 {
        return;
    }
    let pos = win.outer_position().ok();
    *guard = Some(WindowBounds {
        width,
        height,
        x: pos.map(|p| p.x),
        y: pos.map(|p| p.y),
        maximized: false,
    });
}

pub fn flush_window_bounds() {
    let bounds = LAST_WINDOW_BOUNDS.lock().unwrap().clone();
    if let Some(wb) = bounds {
        let mut cfg = AppConfig::load();
        cfg.window = Some(wb);
        let _ = cfg.save();
    }
}

fn apply_saved_window_bounds(win: &WebviewWindow) {
    let saved = LAST_WINDOW_BOUNDS
        .lock()
        .unwrap()
        .clone()
        .or_else(|| AppConfig::load().window);

    let Some(wb) = saved else {
        let _ = win.center();
        return;
    };

    let w = wb.width.clamp(860.0, 3840.0);
    let h = wb.height.clamp(560.0, 2160.0);
    let _ = win.set_size(Size::Logical(LogicalSize::new(w, h)));

    if let (Some(x), Some(y)) = (wb.x, wb.y) {
        // Verify at least the top-left corner (+40px inset) sits on an active display
        if point_on_any_monitor(x + 40, y + 40) {
            let _ = win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
        } else {
            let _ = win.center();
        }
    } else {
        let _ = win.center();
    }

    if wb.maximized {
        let _ = win.maximize();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameView {
    #[serde(flatten)]
    game: InstalledGame,
    assigned_account: Option<String>,
    is_custom_assignment: bool,
    pinned_to_tray: bool,
    start_menu_shortcut: bool,
    desktop_shortcut: bool,
    custom_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppStatePayload {
    status: Option<SteamStatus>,
    steam_error: Option<String>,
    accounts: Vec<SteamAccount>,
    games: Vec<GameView>,
    config: AppConfig,
    exe_path: String,
    start_menu_dir: String,
}

fn build_app_state() -> AppStatePayload {
    let cfg = AppConfig::load();
    let exe_path = util::exe_path().to_string_lossy().into_owned();
    let start_menu_dir = shortcuts::start_menu_app_dir()
        .to_string_lossy()
        .into_owned();

    let status = match steam::get_status() {
        Ok(s) => s,
        Err(e) => {
            return AppStatePayload {
                status: None,
                steam_error: Some(e),
                accounts: Vec::new(),
                games: Vec::new(),
                config: cfg,
                exe_path,
                start_menu_dir,
            };
        }
    };

    let accounts = steam::get_accounts().unwrap_or_default();
    let installed = steam::get_installed_games(&accounts).unwrap_or_default();

    let games = installed
        .into_iter()
        .map(|g| {
            let gc = cfg.get_game(g.app_id);
            let is_custom = gc.account_name.is_some();
            let assigned = gc
                .account_name
                .clone()
                .or_else(|| g.last_owner_account.clone())
                .or_else(|| cfg.default_account.clone());

            let display_name = gc.custom_name.clone().unwrap_or_else(|| g.name.clone());
            let sm_exists = shortcuts::start_menu_shortcut_path(&display_name).is_file();
            let dt_exists = shortcuts::desktop_shortcut_path(&display_name).is_file();

            GameView {
                game: g,
                assigned_account: assigned,
                is_custom_assignment: is_custom,
                pinned_to_tray: gc.pinned_to_tray,
                start_menu_shortcut: gc.start_menu_shortcut || sm_exists,
                desktop_shortcut: gc.desktop_shortcut || dt_exists,
                custom_name: gc.custom_name,
            }
        })
        .collect();

    AppStatePayload {
        status: Some(status),
        steam_error: None,
        accounts,
        games,
        config: cfg,
        exe_path,
        start_menu_dir,
    }
}

#[tauri::command]
fn get_app_state() -> AppStatePayload {
    build_app_state()
}

#[tauri::command]
async fn switch_account(account_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let silent = AppConfig::load().silent_steam_launch;
        steam::switch_and_launch(&account_name, None, silent)
    })
    .await
    .map_err(|e| format!("Task error: {e}"))?
}

#[tauri::command]
async fn launch_game(app_id: u32, account_name: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let silent = AppConfig::load().silent_steam_launch;
        let target = resolve_account_for_app(app_id, account_name)?;
        steam::switch_and_launch(&target, Some(app_id), silent)
    })
    .await
    .map_err(|e| format!("Task error: {e}"))?
}

#[tauri::command]
fn update_game_config(
    app_id: u32,
    game_name: String,
    account_name: Option<String>,
    pinned_to_tray: bool,
    start_menu_shortcut: bool,
    desktop_shortcut: bool,
    custom_name: Option<String>,
) -> Result<AppStatePayload, String> {
    let mut cfg = AppConfig::load();
    let old_gc = cfg.get_game(app_id);

    // Clean up old shortcut filenames if custom_name changed
    let old_display = old_gc.custom_name.unwrap_or_else(|| game_name.clone());
    let cleaned_custom = custom_name.and_then(|s| {
        let t = s.trim().to_string();
        if t.is_empty() { None } else { Some(t) }
    });
    let new_display = cleaned_custom.clone().unwrap_or_else(|| game_name.clone());
    if old_display != new_display {
        let old_sm = shortcuts::start_menu_shortcut_path(&old_display);
        let old_dt = shortcuts::desktop_shortcut_path(&old_display);
        if old_sm.is_file() {
            let _ = std::fs::remove_file(old_sm);
        }
        if old_dt.is_file() {
            let _ = std::fs::remove_file(old_dt);
        }
    }

    let gc = GameConfig {
        account_name: account_name.filter(|s| !s.trim().is_empty()),
        pinned_to_tray,
        start_menu_shortcut,
        desktop_shortcut,
        custom_name: cleaned_custom,
    };
    let effective_account = gc
        .account_name
        .clone()
        .or_else(|| {
            let accounts = steam::get_accounts().unwrap_or_default();
            steam::get_installed_games(&accounts)
                .ok()
                .and_then(|list| list.into_iter().find(|g| g.app_id == app_id))
                .and_then(|g| g.last_owner_account)
        })
        .or_else(|| cfg.default_account.clone());

    shortcuts::sync_game_shortcuts(
        app_id,
        &new_display,
        effective_account.as_deref(),
        start_menu_shortcut,
        desktop_shortcut,
        cfg.hide_duplicate_steam_shortcuts,
    )?;

    cfg.set_game(app_id, gc);
    cfg.save()?;
    Ok(build_app_state())
}

#[tauri::command]
fn sync_all_shortcuts(include_desktop: bool) -> Result<AppStatePayload, String> {
    let mut cfg = AppConfig::load();
    let accounts = steam::get_accounts().unwrap_or_default();
    let games = steam::get_installed_games(&accounts)?;

    for g in games.into_iter().filter(|g| !g.is_tool) {
        let mut gc = cfg.get_game(g.app_id);
        let effective_acc = gc
            .account_name
            .clone()
            .or_else(|| g.last_owner_account.clone())
            .or_else(|| cfg.default_account.clone());
        let display_name = gc.custom_name.clone().unwrap_or_else(|| g.name.clone());
        gc.start_menu_shortcut = true;
        if include_desktop {
            gc.desktop_shortcut = true;
        }
        shortcuts::sync_game_shortcuts(
            g.app_id,
            &display_name,
            effective_acc.as_deref(),
            gc.start_menu_shortcut,
            gc.desktop_shortcut,
            cfg.hide_duplicate_steam_shortcuts,
        )?;
        cfg.set_game(g.app_id, gc);
    }

    cfg.save()?;
    Ok(build_app_state())
}

#[tauri::command]
fn remove_all_shortcuts() -> Result<AppStatePayload, String> {
    let mut cfg = AppConfig::load();
    let sm_dir = shortcuts::start_menu_app_dir();
    if sm_dir.is_dir() {
        let _ = std::fs::remove_dir_all(&sm_dir);
    }
    let accounts = steam::get_accounts().unwrap_or_default();
    if let Ok(games) = steam::get_installed_games(&accounts) {
        for g in games {
            let gc = cfg.get_game(g.app_id);
            let display = gc.custom_name.unwrap_or_else(|| g.name.clone());
            let dt = shortcuts::desktop_shortcut_path(&display);
            if dt.is_file() {
                let _ = std::fs::remove_file(dt);
            }
        }
    }
    for gc in cfg.games.values_mut() {
        gc.start_menu_shortcut = false;
        gc.desktop_shortcut = false;
    }
    shortcuts::restore_all_steam_url_shortcuts();
    cfg.save()?;
    Ok(build_app_state())
}

#[tauri::command]
fn update_settings(
    minimize_to_tray: bool,
    start_with_windows: bool,
    show_tools: bool,
    hide_duplicate_steam_shortcuts: bool,
    silent_steam_launch: bool,
) -> Result<AppStatePayload, String> {
    let mut cfg = AppConfig::load();
    if cfg.start_with_windows != start_with_windows {
        config::set_startup_enabled(start_with_windows)?;
    }
    cfg.minimize_to_tray = minimize_to_tray;
    cfg.start_with_windows = start_with_windows;
    cfg.show_tools = show_tools;
    cfg.hide_duplicate_steam_shortcuts = hide_duplicate_steam_shortcuts;
    cfg.silent_steam_launch = silent_steam_launch;
    if !hide_duplicate_steam_shortcuts {
        shortcuts::restore_all_steam_url_shortcuts();
    }
    cfg.save()?;
    Ok(build_app_state())
}

#[tauri::command]
fn create_app_start_menu_shortcut() -> Result<String, String> {
    let p = shortcuts::create_self_start_menu_shortcut()?;
    Ok(format!("Created shortcut at {}", p.display()))
}

#[tauri::command]
fn open_folder(which: String) {
    match which.as_str() {
        "shortcuts" => {
            let dir = shortcuts::start_menu_app_dir();
            let _ = std::fs::create_dir_all(&dir);
            util::open_path(&dir, false);
        }
        "steam" => {
            if let Ok(dir) = steam::steam_dir() {
                util::open_path(&dir, false);
            }
        }
        "data" => {
            util::open_path(&util::data_dir(), false);
        }
        _ => {}
    }
}

#[tauri::command]
fn exit_app() {
    tray::request_exit();
}

// ------------------------------------------------------------------ Helpers

fn resolve_account_for_app(app_id: u32, explicit: Option<String>) -> Result<String, String> {
    if let Some(acc) = explicit.filter(|s| !s.trim().is_empty()) {
        return Ok(acc);
    }
    let cfg = AppConfig::load();
    if let Some(acc) = cfg.get_game(app_id).account_name {
        return Ok(acc);
    }
    let accounts = steam::get_accounts()?;
    if let Ok(games) = steam::get_installed_games(&accounts) {
        if let Some(owner) = games
            .into_iter()
            .find(|g| g.app_id == app_id)
            .and_then(|g| g.last_owner_account)
        {
            return Ok(owner);
        }
    }
    if let Some(def) = cfg.default_account {
        return Ok(def);
    }
    accounts
        .first()
        .map(|a| a.account_name.clone())
        .ok_or_else(|| "No Steam accounts found to launch this game.".into())
}

pub fn show_or_create_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    if let Ok(win) = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Switchblade")
        .inner_size(1060.0, 700.0)
        .min_inner_size(860.0, 560.0)
        .decorations(false)
        .resizable(true)
        .visible(false)
        .build()
    {
        if let Ok(hwnd) = win.hwnd() {
            util::style_window_hwnd(hwnd.0 as isize);
        }
        apply_saved_window_bounds(&win);
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// Pure headless Rust CLI fast-path (no WebView2 or Tauri ever initialized).
fn try_handle_cli_fast_path() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return None;
    }

    let mut launch_id: Option<u32> = None;
    let mut switch_acc: Option<String> = None;
    let mut explicit_acc: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--launch" if i + 1 < args.len() => {
                launch_id = args[i + 1].parse::<u32>().ok();
                i += 2;
            }
            "--account" if i + 1 < args.len() => {
                explicit_acc = Some(args[i + 1].clone());
                i += 2;
            }
            "--switch" if i + 1 < args.len() => {
                switch_acc = Some(args[i + 1].clone());
                i += 2;
            }
            _ => i += 1,
        }
    }

    let silent = AppConfig::load().silent_steam_launch;

    if let Some(app_id) = launch_id {
        let res = resolve_account_for_app(app_id, explicit_acc)
            .and_then(|acc| steam::switch_and_launch(&acc, Some(app_id), silent));
        if let Err(err) = res {
            show_error_dialog("Switchblade", &err);
            return Some(1);
        }
        return Some(0);
    }

    if let Some(acc) = switch_acc {
        if let Err(err) = steam::switch_and_launch(&acc, None, silent) {
            show_error_dialog("Switchblade", &err);
            return Some(1);
        }
        return Some(0);
    }

    None
}

fn show_error_dialog(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            util::wide(text).as_ptr(),
            util::wide(title).as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn serve_steam_art(uri: &str) -> tauri::http::Response<Vec<u8>> {
    let not_found = || {
        tauri::http::Response::builder()
            .status(404)
            .body(Vec::new())
            .unwrap()
    };

    let Ok(steam_path) = steam::steam_dir() else {
        return not_found();
    };

    // URI looks like: http://steamart.localhost/header/3059520 or steamart://localhost/header/3059520
    let path_part = uri
        .split("://")
        .nth(1)
        .and_then(|rest| rest.find('/').map(|idx| &rest[idx + 1..]))
        .unwrap_or("");
    let path_part = path_part.split('?').next().unwrap_or("");
    let mut parts = path_part.split('/');
    let kind = parts.next().unwrap_or("");
    let id = parts.next().unwrap_or("");

    let img_path = match kind {
        "header" => id
            .parse::<u32>()
            .ok()
            .and_then(|app_id| steam::find_header_image(&steam_path, app_id)),
        "icon" => id
            .parse::<u32>()
            .ok()
            .and_then(|app_id| steam::find_icon_image(&steam_path, app_id)),
        "avatar" => steam::find_avatar_image(&steam_path, id),
        _ => None,
    };

    let Some(img_path) = img_path else {
        return not_found();
    };
    let Ok(bytes) = std::fs::read(&img_path) else {
        return not_found();
    };
    let mime = match img_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };

    tauri::http::Response::builder()
        .status(200)
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "public, max-age=3600")
        .body(bytes)
        .unwrap()
}

fn main() {
    // 1. Pure Rust CLI fast-path for smart shortcuts (--launch <appid>, --switch <acc>)
    if let Some(code) = try_handle_cli_fast_path() {
        std::process::exit(code);
    }

    let start_in_background = std::env::args()
        .skip(1)
        .any(|a| a == "--background" || a == "--minimized");

    // 2. Single-instance check: if already running in tray, focus/open its window and exit
    if tray::notify_existing_instance() {
        return;
    }

    let app = tauri::Builder::default()
        .register_uri_scheme_protocol("steamart", |_ctx, req| {
            serve_steam_art(&req.uri().to_string())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            switch_account,
            launch_game,
            update_game_config,
            sync_all_shortcuts,
            remove_all_shortcuts,
            update_settings,
            create_app_start_menu_shortcut,
            open_folder,
            exit_app,
        ])
        .setup(move |app| {
            tray::start(app.handle().clone());

            if let Some(win) = app.get_webview_window("main") {
                if start_in_background {
                    // Destroy initial WebView window so background startup uses pure Rust (~5 MB RAM)
                    let _ = win.destroy();
                    util::trim_memory();
                } else {
                    if let Ok(hwnd) = win.hwnd() {
                        util::style_window_hwnd(hwnd.0 as isize);
                    }
                    apply_saved_window_bounds(&win);
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                match event {
                    WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                        if let Some(win) = window.app_handle().get_webview_window("main") {
                            capture_window_bounds(&win);
                        }
                    }
                    WindowEvent::CloseRequested { .. } => {
                        if let Some(win) = window.app_handle().get_webview_window("main") {
                            capture_window_bounds(&win);
                        }
                        flush_window_bounds();
                        let cfg = AppConfig::load();
                        if cfg.minimize_to_tray && !tray::is_exit_requested() {
                            // Allow the WebView window to close & release all WebView2 RAM;
                            // RunEvent::ExitRequested keeps the native Rust tray alive!
                            util::trim_memory();
                        } else {
                            tray::request_exit();
                        }
                    }
                    _ => {}
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Switchblade");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            if !tray::is_exit_requested() {
                api.prevent_exit();
                util::trim_memory();
            }
        }
    });
}
