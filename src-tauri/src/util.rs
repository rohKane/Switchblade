use std::path::{Path, PathBuf};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("Switchblade");
    let legacy = base.join("AutoAccSwitcher");
    if !dir.exists() && legacy.is_dir() {
        let _ = std::fs::rename(&legacy, &dir);
    }
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn icons_dir() -> PathBuf {
    let dir = data_dir().join("icons");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn backup_shortcuts_dir() -> PathBuf {
    let dir = data_dir().join("steam-shortcuts-backup");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Switchblade.exe"))
}

pub fn open_path(path: &Path, select: bool) {
    use std::os::windows::process::CommandExt;
    let arg = if select {
        format!("/select,\"{}\"", path.display())
    } else {
        format!("\"{}\"", path.display())
    };
    let _ = std::process::Command::new("explorer.exe").raw_arg(arg).spawn();
}

pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|&c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f'))
        .map(|c| match c {
            '®' | '™' | '©' => ' ',
            _ => c,
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|c| c == '.' || c == ' ').to_string();
    if trimmed.is_empty() {
        "Steam Game".to_string()
    } else {
        trimmed
    }
}

/// Windows 11 look for our frameless window: rounded corners, dark border, immersive dark mode.
pub fn style_window_hwnd(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::*;
    if hwnd == 0 {
        return;
    }
    let hwnd = hwnd as HWND;
    unsafe {
        let corner = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            &corner as *const _ as *const _,
            4,
        );
        let border: u32 = 0x002E2A26;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as _,
            &border as *const _ as *const _,
            4,
        );
        let dark: i32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            &dark as *const _ as *const _,
            4,
        );
    }
}

pub fn trim_memory() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    unsafe {
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
