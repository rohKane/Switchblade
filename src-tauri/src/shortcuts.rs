use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

use crate::steam;
use crate::util::{backup_shortcuts_dir, exe_path, icons_dir, sanitize_filename};

pub fn start_menu_app_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Switchblade")
}

pub fn desktop_dir() -> PathBuf {
    let profile = std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    profile.join("Desktop")
}

pub fn steam_start_menu_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Steam")
}

/// Converts a Steam game's cached icon image into a crisp .ico in %LOCALAPPDATA%\AutoAccSwitcher\icons\<appid>.ico.
pub fn ensure_game_ico(app_id: u32) -> Option<PathBuf> {
    let out_path = icons_dir().join(format!("{app_id}.ico"));
    if out_path.is_file() {
        return Some(out_path);
    }
    let steam_path = steam::steam_dir().ok()?;
    let src = steam::find_icon_image(&steam_path, app_id)?;
    let img = image::open(&src).ok()?;

    // Center-crop to square if the fallback was a wide header image
    let (w, h) = (img.width(), img.height());
    let square = if w != h {
        let side = w.min(h);
        img.crop_imm((w - side) / 2, (h - side) / 2, side, side)
    } else {
        img
    };

    let resized = square.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
    resized
        .save_with_format(&out_path, image::ImageFormat::Ico)
        .ok()?;
    Some(out_path)
}

pub fn create_lnk(
    lnk_path: &Path,
    target: &Path,
    arguments: &str,
    description: &str,
    icon_path: Option<&Path>,
) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating shortcut directory: {e}"))?;
    }

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let com_inited = hr.is_ok();

        let res: Result<(), String> = (|| {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(ShellLink) failed: {e}"))?;

            let target_h = HSTRING::from(target.as_os_str());
            link.SetPath(&target_h)
                .map_err(|e| format!("SetPath failed: {e}"))?;

            if !arguments.is_empty() {
                let args_h = HSTRING::from(arguments);
                link.SetArguments(&args_h)
                    .map_err(|e| format!("SetArguments failed: {e}"))?;
            }

            if let Some(dir) = target.parent() {
                let dir_h = HSTRING::from(dir.as_os_str());
                let _ = link.SetWorkingDirectory(&dir_h);
            }

            if !description.is_empty() {
                let desc_h = HSTRING::from(description);
                let _ = link.SetDescription(&desc_h);
            }

            let ico = icon_path.unwrap_or(target);
            let ico_h = HSTRING::from(ico.as_os_str());
            let _ = link.SetIconLocation(&ico_h, 0);

            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("Cast to IPersistFile failed: {e}"))?;
            let path_h = HSTRING::from(lnk_path.as_os_str());
            persist
                .Save(&path_h, true)
                .map_err(|e| format!("Failed saving shortcut {}: {e}", lnk_path.display()))?;
            Ok(())
        })();

        if com_inited {
            CoUninitialize();
        }
        res
    }
}

pub fn shortcut_filename(game_name: &str) -> String {
    format!("{}.lnk", sanitize_filename(game_name))
}

pub fn start_menu_shortcut_path(game_name: &str) -> PathBuf {
    start_menu_app_dir().join(shortcut_filename(game_name))
}

pub fn desktop_shortcut_path(game_name: &str) -> PathBuf {
    desktop_dir().join(shortcut_filename(game_name))
}

pub fn sync_game_shortcuts(
    app_id: u32,
    game_name: &str,
    account_name: Option<&str>,
    start_menu: bool,
    desktop: bool,
    hide_duplicates: bool,
) -> Result<(), String> {
    let exe = exe_path();
    let ico = ensure_game_ico(app_id);
    let args = format!("--launch {app_id}");
    let desc = match account_name {
        Some(acc) => format!("Launch {game_name} via Steam ({acc})"),
        None => format!("Launch {game_name} via Steam"),
    };

    let sm_path = start_menu_shortcut_path(game_name);
    if start_menu {
        create_lnk(&sm_path, &exe, &args, &desc, ico.as_deref())?;
    } else if sm_path.is_file() {
        let _ = std::fs::remove_file(&sm_path);
    }

    let dt_path = desktop_shortcut_path(game_name);
    if desktop {
        create_lnk(&dt_path, &exe, &args, &desc, ico.as_deref())?;
    } else if dt_path.is_file() {
        let _ = std::fs::remove_file(&dt_path);
    }

    if hide_duplicates && (start_menu || desktop) {
        if start_menu {
            hide_steam_url_shortcut(&steam_start_menu_dir(), "startmenu", app_id);
        }
        if desktop {
            hide_steam_url_shortcut(&desktop_dir(), "desktop", app_id);
        }
    } else if !start_menu || !desktop {
        if !start_menu {
            restore_steam_url_shortcut(&steam_start_menu_dir(), "startmenu", app_id);
        }
        if !desktop {
            restore_steam_url_shortcut(&desktop_dir(), "desktop", app_id);
        }
    }

    Ok(())
}

fn is_steam_url_for_app(path: &Path, app_id: u32) -> bool {
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| e.eq_ignore_ascii_case("url"))
        .unwrap_or(false)
    {
        return false;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let needle = format!("steam://rungameid/{app_id}");
    text.lines().any(|line| {
        let l = line.trim().to_lowercase();
        l == format!("url={needle}") || l.ends_with(&needle)
    })
}

fn hide_steam_url_shortcut(dir: &Path, kind: &str, app_id: u32) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let bak_dir = backup_shortcuts_dir().join(kind);
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && is_steam_url_for_app(&p, app_id) {
            let _ = std::fs::create_dir_all(&bak_dir);
            if let Some(fname) = p.file_name() {
                let dst = bak_dir.join(fname);
                let _ = std::fs::rename(&p, &dst);
            }
        }
    }
}

fn restore_steam_url_shortcut(dir: &Path, kind: &str, app_id: u32) {
    let bak_dir = backup_shortcuts_dir().join(kind);
    let Ok(entries) = std::fs::read_dir(&bak_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && is_steam_url_for_app(&p, app_id) {
            if let Some(fname) = p.file_name() {
                let dst = dir.join(fname);
                if !dst.exists() {
                    let _ = std::fs::rename(&p, &dst);
                }
            }
        }
    }
}

pub fn restore_all_steam_url_shortcuts() {
    for (dir, kind) in [
        (steam_start_menu_dir(), "startmenu"),
        (desktop_dir(), "desktop"),
    ] {
        let bak_dir = backup_shortcuts_dir().join(kind);
        let Ok(entries) = std::fs::read_dir(&bak_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(fname) = p.file_name() {
                    let dst = dir.join(fname);
                    if !dst.exists() {
                        let _ = std::fs::rename(&p, &dst);
                    }
                }
            }
        }
    }
}

/// Creates a Start Menu shortcut for Switchblade itself so it's searchable via Windows Search.
pub fn create_self_start_menu_shortcut() -> Result<PathBuf, String> {
    let appdata = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let programs = appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs");
    let legacy = programs.join("Auto Acc Switcher.lnk");
    if legacy.is_file() {
        let _ = std::fs::remove_file(legacy);
    }
    let lnk = programs.join("Switchblade.lnk");
    let exe = exe_path();
    create_lnk(
        &lnk,
        &exe,
        "",
        "Switchblade — Steam Auto Account Switcher & Game Launcher",
        Some(&exe),
    )?;
    Ok(lnk)
}
