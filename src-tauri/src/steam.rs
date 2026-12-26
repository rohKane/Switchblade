use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::util::{from_wide, wide};

const STEAM_ID64_BASE: u64 = 76561197960265728;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Known non-game Steam runtimes / redistributables hidden by default.
const TOOL_APP_IDS: &[u32] = &[
    228980,  // Steamworks Common Redistributables
    250820,  // SteamVR
    1070560, // Steam Linux Runtime - Soldier
    1391110, // Steam Linux Runtime - Sniper (alt)
    1628350, // Steam Linux Runtime - Sniper
    1493710, // Proton Experimental
    1887720, // Proton 7
    2180100, // Proton Hotfix
    2348590, // Proton 8
    2805730, // Proton 9
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamStatus {
    pub steam_path: String,
    pub steam_exe: String,
    pub is_running: bool,
    pub steam_pid: u32,
    pub active_user_id3: u32,
    pub active_account_name: Option<String>,
    pub active_persona_name: Option<String>,
    pub auto_login_user: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamAccount {
    pub steam_id64: String,
    pub account_id3: u32,
    pub account_name: String,
    pub persona_name: String,
    pub remember_password: bool,
    pub wants_offline_mode: bool,
    pub auto_login: bool,
    pub timestamp: u64,
    pub is_active: bool,
    pub has_avatar: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledGame {
    pub app_id: u32,
    pub name: String,
    pub install_dir: String,
    pub library_path: String,
    pub size_on_disk: u64,
    pub last_played: u64,
    pub last_owner_steam_id64: Option<String>,
    pub last_owner_account: Option<String>,
    pub is_tool: bool,
    pub has_header: bool,
    pub has_icon: bool,
}

// ------------------------------------------------------------------ Registry helpers

fn reg_get_string(subkey: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::*;
    let mut size: u32 = 0;
    let wkey = wide(subkey);
    let wval = wide(value);
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wkey.as_ptr(),
            wval.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if rc != 0 || size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize / 2) + 1];
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wkey.as_ptr(),
            wval.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    Some(from_wide(&buf))
}

fn reg_get_dword(subkey: &str, value: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::*;
    let mut data: u32 = 0;
    let mut size: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut _,
            &mut size,
        )
    };
    if rc == 0 { Some(data) } else { None }
}

fn reg_set_string(subkey: &str, value: &str, data: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc != 0 {
            return Err(format!("Cannot open registry key {subkey} (error {rc})"));
        }
        let wdata = wide(data);
        let res = RegSetValueExW(
            hkey,
            wide(value).as_ptr(),
            0,
            REG_SZ,
            wdata.as_ptr() as *const u8,
            (wdata.len() * 2) as u32,
        );
        RegCloseKey(hkey);
        if res == 0 {
            Ok(())
        } else {
            Err(format!("Failed to write {value} (error {res})"))
        }
    }
}

fn reg_set_dword(subkey: &str, value: &str, data: u32) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc != 0 {
            return Err(format!("Cannot open registry key {subkey} (error {rc})"));
        }
        let res = RegSetValueExW(
            hkey,
            wide(value).as_ptr(),
            0,
            REG_DWORD,
            &data as *const u32 as *const u8,
            4,
        );
        RegCloseKey(hkey);
        if res == 0 {
            Ok(())
        } else {
            Err(format!("Failed to write {value} (error {res})"))
        }
    }
}

// ------------------------------------------------------------------ Process helpers

pub fn find_steam_pids() -> Vec<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    let mut pids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return pids;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let name = from_wide(&entry.szExeFile);
                if name.eq_ignore_ascii_case("steam.exe") {
                    pids.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    pids
}

fn terminate_pids(pids: &[u32]) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    for &pid in pids {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                TerminateProcess(h, 0);
                CloseHandle(h);
            }
        }
    }
}

// ------------------------------------------------------------------ VDF / ACF parser

#[derive(Debug, Clone)]
enum VdfValue {
    Str(String),
    Map(Vec<(String, VdfValue)>),
}

impl VdfValue {
    fn as_str(&self) -> Option<&str> {
        match self {
            VdfValue::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_map(&self) -> Option<&[(String, VdfValue)]> {
        match self {
            VdfValue::Map(m) => Some(m),
            _ => None,
        }
    }

    fn get_ci(&self, key: &str) -> Option<&VdfValue> {
        self.as_map()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    fn get_str_ci(&self, key: &str) -> Option<String> {
        self.get_ci(key)?.as_str().map(|s| s.to_string())
    }
}

struct VdfParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> VdfParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else if b == b'/' && self.pos + 1 < self.bytes.len() && self.bytes[self.pos + 1] == b'/' {
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn next_token(&mut self) -> Option<String> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return None;
        }
        let b = self.bytes[self.pos];
        if b == b'{' || b == b'}' {
            self.pos += 1;
            return Some((b as char).to_string());
        }
        if b == b'"' {
            self.pos += 1;
            let mut out = Vec::new();
            while self.pos < self.bytes.len() {
                let c = self.bytes[self.pos];
                if c == b'\\' && self.pos + 1 < self.bytes.len() {
                    let next = self.bytes[self.pos + 1];
                    match next {
                        b'"' => {
                            out.push(b'"');
                            self.pos += 2;
                        }
                        b'\\' => {
                            out.push(b'\\');
                            self.pos += 2;
                        }
                        b'n' => {
                            out.push(b'\n');
                            self.pos += 2;
                        }
                        b't' => {
                            out.push(b'\t');
                            self.pos += 2;
                        }
                        _ => {
                            out.push(c);
                            self.pos += 1;
                        }
                    }
                } else if c == b'"' {
                    self.pos += 1;
                    break;
                } else {
                    out.push(c);
                    self.pos += 1;
                }
            }
            return Some(String::from_utf8_lossy(&out).into_owned());
        }
        // unquoted token
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let c = self.bytes[self.pos];
            if c.is_ascii_whitespace() || c == b'{' || c == b'}' || c == b'"' {
                break;
            }
            self.pos += 1;
        }
        Some(String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned())
    }

    fn parse_map(&mut self) -> Vec<(String, VdfValue)> {
        let mut entries = Vec::new();
        while let Some(tok) = self.next_token() {
            if tok == "}" {
                break;
            }
            let Some(val_tok) = self.next_token() else {
                break;
            };
            if val_tok == "{" {
                let map = self.parse_map();
                entries.push((tok, VdfValue::Map(map)));
            } else {
                entries.push((tok, VdfValue::Str(val_tok)));
            }
        }
        entries
    }
}

fn parse_vdf(input: &str) -> VdfValue {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut p = VdfParser::new(input);
    VdfValue::Map(p.parse_map())
}

// ------------------------------------------------------------------ Discovery

pub fn steam_dir() -> Result<PathBuf, String> {
    if let Some(p) = reg_get_string(r"Software\Valve\Steam", "SteamPath") {
        let pb = PathBuf::from(p.replace('/', "\\"));
        if pb.is_dir() {
            return Ok(pb);
        }
    }
    let fallback = PathBuf::from(r"C:\Program Files (x86)\Steam");
    if fallback.is_dir() {
        return Ok(fallback);
    }
    Err("Steam installation was not found in the Windows Registry.".into())
}

pub fn steam_exe() -> Result<PathBuf, String> {
    if let Some(p) = reg_get_string(r"Software\Valve\Steam", "SteamExe") {
        let pb = PathBuf::from(p.replace('/', "\\"));
        if pb.is_file() {
            return Ok(pb);
        }
    }
    let exe = steam_dir()?.join("steam.exe");
    if exe.is_file() {
        Ok(exe)
    } else {
        Err("steam.exe could not be located.".into())
    }
}

pub fn steam_id64_to_id3(id64: &str) -> u32 {
    id64.parse::<u64>()
        .ok()
        .and_then(|v| v.checked_sub(STEAM_ID64_BASE))
        .map(|v| v as u32)
        .unwrap_or(0)
}

pub fn get_accounts() -> Result<Vec<SteamAccount>, String> {
    let dir = steam_dir()?;
    let vdf_path = dir.join("config").join("loginusers.vdf");
    let text = std::fs::read_to_string(&vdf_path)
        .map_err(|e| format!("Could not read loginusers.vdf: {e}"))?;
    let root = parse_vdf(&text);
    let users = root
        .get_ci("users")
        .and_then(|v| v.as_map())
        .ok_or_else(|| "No \"users\" section found in loginusers.vdf".to_string())?;

    let live_pids = find_steam_pids();
    let active_uid = if !live_pids.is_empty() {
        reg_get_dword(r"Software\Valve\Steam\ActiveProcess", "ActiveUser").unwrap_or(0)
    } else {
        0
    };

    let mut accounts = Vec::new();
    for (id64, val) in users {
        let Some(account_name) = val.get_str_ci("AccountName") else {
            continue;
        };
        let persona_name = val
            .get_str_ci("PersonaName")
            .unwrap_or_else(|| account_name.clone());
        let remember_password = val.get_str_ci("RememberPassword").as_deref() == Some("1");
        let wants_offline_mode = val.get_str_ci("WantsOfflineMode").as_deref() == Some("1");
        let auto_login = val.get_str_ci("AutoLogin").as_deref() == Some("1")
            || val.get_str_ci("AllowAutoLogin").as_deref() == Some("1");
        let timestamp = val
            .get_str_ci("timestamp")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let account_id3 = steam_id64_to_id3(id64);
        let is_active = active_uid != 0 && account_id3 == active_uid;
        let has_avatar = find_avatar_image(&dir, id64).is_some();

        accounts.push(SteamAccount {
            steam_id64: id64.clone(),
            account_id3,
            account_name,
            persona_name,
            remember_password,
            wants_offline_mode,
            auto_login,
            timestamp,
            is_active,
            has_avatar,
        });
    }

    accounts.sort_by(|a, b| {
        b.is_active
            .cmp(&a.is_active)
            .then_with(|| b.timestamp.cmp(&a.timestamp))
    });
    Ok(accounts)
}

pub fn get_status() -> Result<SteamStatus, String> {
    let dir = steam_dir()?;
    let exe = steam_exe()?;
    let pids = find_steam_pids();
    let is_running = !pids.is_empty();
    let reg_pid = reg_get_dword(r"Software\Valve\Steam\ActiveProcess", "pid").unwrap_or(0);
    let steam_pid = if is_running {
        if pids.contains(&reg_pid) {
            reg_pid
        } else {
            pids[0]
        }
    } else {
        0
    };
    let active_user_id3 = if is_running {
        reg_get_dword(r"Software\Valve\Steam\ActiveProcess", "ActiveUser").unwrap_or(0)
    } else {
        0
    };
    let auto_login_user =
        reg_get_string(r"Software\Valve\Steam", "AutoLoginUser").unwrap_or_default();

    let accounts = get_accounts().unwrap_or_default();
    let active_acc = accounts
        .iter()
        .find(|a| active_user_id3 != 0 && a.account_id3 == active_user_id3);

    Ok(SteamStatus {
        steam_path: dir.to_string_lossy().into_owned(),
        steam_exe: exe.to_string_lossy().into_owned(),
        is_running,
        steam_pid,
        active_user_id3,
        active_account_name: active_acc.map(|a| a.account_name.clone()),
        active_persona_name: active_acc.map(|a| a.persona_name.clone()),
        auto_login_user,
    })
}

pub fn get_library_paths(steam_path: &Path) -> Vec<PathBuf> {
    let mut libs = Vec::new();
    let vdf_path = steam_path.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(&vdf_path) {
        let root = parse_vdf(&text);
        if let Some(entries) = root.get_ci("libraryfolders").and_then(|v| v.as_map()) {
            for (_, val) in entries {
                if let Some(p) = val.get_str_ci("path") {
                    let pb = PathBuf::from(p.replace('/', "\\"));
                    if pb.is_dir() && !libs.iter().any(|x: &PathBuf| x.eq(&pb)) {
                        libs.push(pb);
                    }
                } else if let Some(p) = val.as_str() {
                    let pb = PathBuf::from(p.replace('/', "\\"));
                    if pb.is_dir() && !libs.iter().any(|x: &PathBuf| x.eq(&pb)) {
                        libs.push(pb);
                    }
                }
            }
        }
    }
    if libs.is_empty() {
        libs.push(steam_path.to_path_buf());
    }
    libs
}

pub fn get_installed_games(accounts: &[SteamAccount]) -> Result<Vec<InstalledGame>, String> {
    let dir = steam_dir()?;
    let id_to_account: HashMap<&str, &str> = accounts
        .iter()
        .map(|a| (a.steam_id64.as_str(), a.account_name.as_str()))
        .collect();

    let mut games = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for lib in get_library_paths(&dir) {
        let apps_dir = lib.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&apps_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let root = parse_vdf(&text);
            let Some(app) = root.get_ci("AppState") else {
                continue;
            };
            let Some(app_id) = app.get_str_ci("appid").and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            if !seen.insert(app_id) {
                continue;
            }
            let name = app
                .get_str_ci("name")
                .unwrap_or_else(|| format!("App {app_id}"));
            let install_dir = app.get_str_ci("installdir").unwrap_or_default();
            let size_on_disk = app
                .get_str_ci("SizeOnDisk")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let last_played = app
                .get_str_ci("LastPlayed")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let last_owner_steam_id64 = app
                .get_str_ci("LastOwner")
                .filter(|s| !s.is_empty() && s != "0");
            let last_owner_account = last_owner_steam_id64
                .as_deref()
                .and_then(|id| id_to_account.get(id).copied())
                .map(|s| s.to_string());

            let lower_name = name.to_lowercase();
            let is_tool = TOOL_APP_IDS.contains(&app_id)
                || lower_name.contains("steamworks common redistributables")
                || lower_name.contains("steam linux runtime")
                || lower_name.starts_with("proton ");

            let has_header = find_header_image(&dir, app_id).is_some();
            let has_icon = find_icon_image(&dir, app_id).is_some();

            games.push(InstalledGame {
                app_id,
                name,
                install_dir,
                library_path: lib.to_string_lossy().into_owned(),
                size_on_disk,
                last_played,
                last_owner_steam_id64,
                last_owner_account,
                is_tool,
                has_header,
                has_icon,
            });
        }
    }

    games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(games)
}

// ------------------------------------------------------------------ Artwork discovery

fn collect_cache_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            files.push(p);
        } else if p.is_dir() {
            if let Ok(sub) = std::fs::read_dir(&p) {
                for se in sub.flatten() {
                    let sp = se.path();
                    if sp.is_file() {
                        files.push(sp);
                    }
                }
            }
        }
    }
    files
}

pub fn find_header_image(steam_path: &Path, app_id: u32) -> Option<PathBuf> {
    let cache = steam_path.join("appcache").join("librarycache");
    // New Steam layout: librarycache/<appid>/...
    let app_dir = cache.join(app_id.to_string());
    if app_dir.is_dir() {
        let files = collect_cache_files(&app_dir);
        let priorities = [
            "library_header.jpg",
            "header.jpg",
            "library_header.png",
            "header.png",
            "library_hero.jpg",
            "library_capsule.jpg",
            "library_600x900.jpg",
        ];
        for wanted in priorities {
            if let Some(found) = files.iter().find(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.eq_ignore_ascii_case(wanted))
                    .unwrap_or(false)
            }) {
                return Some(found.clone());
            }
        }
    }
    // Legacy Steam layout: librarycache/<appid>_header.jpg
    for name in [
        format!("{app_id}_header.jpg"),
        format!("{app_id}_library_hero.jpg"),
        format!("{app_id}_library_600x900.jpg"),
    ] {
        let p = cache.join(&name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn find_icon_image(steam_path: &Path, app_id: u32) -> Option<PathBuf> {
    let cache = steam_path.join("appcache").join("librarycache");
    let app_dir = cache.join(app_id.to_string());
    if app_dir.is_dir() {
        // Direct hex-named .jpg in librarycache/<appid>/<40-hex>.jpg is Steam's crisp square icon
        if let Ok(entries) = std::fs::read_dir(&app_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
                if stem.len() >= 32
                    && stem.chars().all(|c| c.is_ascii_hexdigit())
                    && (ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("png"))
                {
                    return Some(p);
                }
            }
        }
        // Fallback to logo.png or header
        let files = collect_cache_files(&app_dir);
        for wanted in ["logo.png", "library_header.jpg", "header.jpg"] {
            if let Some(found) = files.iter().find(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.eq_ignore_ascii_case(wanted))
                    .unwrap_or(false)
            }) {
                return Some(found.clone());
            }
        }
    }
    let legacy_icon = cache.join(format!("{app_id}_icon.jpg"));
    if legacy_icon.is_file() {
        return Some(legacy_icon);
    }
    find_header_image(steam_path, app_id)
}

pub fn find_avatar_image(steam_path: &Path, steam_id64: &str) -> Option<PathBuf> {
    let dir = steam_path.join("config").join("avatarcache");
    for ext in ["png", "jpg"] {
        let p = dir.join(format!("{steam_id64}.{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

// ------------------------------------------------------------------ loginusers.vdf updater

fn update_loginusers_vdf(steam_path: &Path, target_id64: &str) -> Result<(), String> {
    let vdf_path = steam_path.join("config").join("loginusers.vdf");
    let content = std::fs::read_to_string(&vdf_path)
        .map_err(|e| format!("Could not read loginusers.vdf: {e}"))?;

    // Save one-time backup if none exists yet
    let bak = vdf_path.with_extension("vdf.aas.bak");
    if !bak.exists() {
        let _ = std::fs::write(&bak, &content);
    }

    let now_ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        .to_string();

    let mut out_lines: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut current_user_id: Option<String> = None;
    let mut seen_autologin = false;
    let mut seen_mostrecent = false;
    let mut last_quoted_key: Option<String> = None;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();

        // Track opening braces to detect depth-1 user blocks ("users" -> "<steamid64>")
        if trimmed == "{" {
            depth += 1;
            if depth == 2 {
                current_user_id = last_quoted_key.clone();
                seen_autologin = false;
                seen_mostrecent = false;
            }
            out_lines.push(raw_line.to_string());
            continue;
        }

        if trimmed == "}" {
            if depth == 2 {
                if let Some(ref uid) = current_user_id {
                    let is_target = uid == target_id64;
                    if !seen_autologin {
                        out_lines.push(format!(
                            "\t\t\"AutoLogin\"\t\t\"{}\"",
                            if is_target { "1" } else { "0" }
                        ));
                    }
                    if !seen_mostrecent && is_target {
                        out_lines.push("\t\t\"MostRecent\"\t\t\"1\"".to_string());
                    }
                }
                current_user_id = None;
            }
            depth -= 1;
            out_lines.push(raw_line.to_string());
            continue;
        }

        // Parse simple `"key"   "value"` or `"key"` lines
        let quoted = extract_quoted_tokens(trimmed);
        if quoted.len() == 1 {
            last_quoted_key = Some(quoted[0].clone());
            out_lines.push(raw_line.to_string());
            continue;
        }

        if depth == 2 && quoted.len() >= 2 {
            if let Some(ref uid) = current_user_id {
                let is_target = uid == target_id64;
                let key = &quoted[0];
                if key.eq_ignore_ascii_case("AutoLogin")
                    || key.eq_ignore_ascii_case("AllowAutoLogin")
                {
                    seen_autologin = true;
                    out_lines.push(format!(
                        "\t\t\"{key}\"\t\t\"{}\"",
                        if is_target { "1" } else { "0" }
                    ));
                    continue;
                }
                if key.eq_ignore_ascii_case("MostRecent") {
                    seen_mostrecent = true;
                    out_lines.push(format!(
                        "\t\t\"{key}\"\t\t\"{}\"",
                        if is_target { "1" } else { "0" }
                    ));
                    continue;
                }
                if key.eq_ignore_ascii_case("timestamp") && is_target {
                    out_lines.push(format!("\t\t\"{key}\"\t\t\"{now_ts}\""));
                    continue;
                }
                if key.eq_ignore_ascii_case("RememberPassword") && is_target {
                    out_lines.push(format!("\t\t\"{key}\"\t\t\"1\""));
                    continue;
                }
            }
        }

        out_lines.push(raw_line.to_string());
    }

    let final_text = out_lines.join("\n") + "\n";
    let tmp = vdf_path.with_extension("vdf.tmp");
    std::fs::write(&tmp, &final_text)
        .map_err(|e| format!("Failed writing temp loginusers.vdf: {e}"))?;
    std::fs::rename(&tmp, &vdf_path)
        .map_err(|e| format!("Failed updating loginusers.vdf: {e}"))?;
    Ok(())
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut s = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(next) = chars.next() {
                        s.push(next);
                    }
                } else if ch == '"' {
                    break;
                } else {
                    s.push(ch);
                }
            }
            tokens.push(s);
        }
    }
    tokens
}

// ------------------------------------------------------------------ Switcher & Launcher

pub fn switch_and_launch(
    target_account_name: &str,
    app_id: Option<u32>,
    silent: bool,
) -> Result<String, String> {
    let dir = steam_dir()?;
    let exe = steam_exe()?;
    let accounts = get_accounts()?;

    let target = accounts
        .iter()
        .find(|a| a.account_name.eq_ignore_ascii_case(target_account_name))
        .ok_or_else(|| format!("Steam account \"{target_account_name}\" not found in loginusers.vdf"))?
        .clone();

    let status = get_status()?;

    // Fast path: Steam is already running and logged into the exact target account!
    if status.is_running && status.active_user_id3 == target.account_id3 && target.account_id3 != 0 {
        if let Some(id) = app_id {
            std::process::Command::new(&exe)
                .args(["-applaunch", &id.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Failed to launch Steam game: {e}"))?;
            return Ok(format!(
                "Launching game on {} (already active)",
                target.account_name
            ));
        }
        return Ok(format!("Already signed in as {}", target.account_name));
    }

    // Need to switch account (or start Steam)
    if status.is_running {
        // 1. Ask Steam to shut down cleanly (syncs Steam Cloud saves!)
        let _ = std::process::Command::new(&exe)
            .arg("-shutdown")
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();

        let deadline = Instant::now() + Duration::from_secs(12);
        while Instant::now() < deadline {
            if find_steam_pids().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }

        // 2. Fallback if Steam hung during shutdown
        let leftover = find_steam_pids();
        if !leftover.is_empty() {
            terminate_pids(&leftover);
            let kill_deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < kill_deadline {
                if find_steam_pids().is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // Small settle delay so Steam releases file locks on loginusers.vdf
        std::thread::sleep(Duration::from_millis(250));
    }

    // 3. Update Windows Registry AutoLoginUser + RememberPassword
    reg_set_string(r"Software\Valve\Steam", "AutoLoginUser", &target.account_name)?;
    reg_set_dword(r"Software\Valve\Steam", "RememberPassword", 1)?;

    // 4. Update loginusers.vdf so Steam auto-logs into the target without showing the picker
    update_loginusers_vdf(&dir, &target.steam_id64)?;

    // 5. Launch Steam (silently in background tray if enabled, plus game if specified)
    let mut cmd = std::process::Command::new(&exe);
    if silent {
        cmd.arg("-silent");
    }
    if let Some(id) = app_id {
        cmd.args(["-applaunch", &id.to_string()]);
    }
    cmd.creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to start Steam: {e}"))?;

    if app_id.is_some() {
        Ok(format!(
            "Switched Steam to {} and launching game",
            target.account_name
        ))
    } else {
        Ok(format!("Switched Steam to {}", target.account_name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vdf_and_converts_steam_id() {
        let sample = r#"
"users"
{
    "76561198000000001"
    {
        "AccountName"   "player_one"
        "PersonaName"   "Player One"
        "RememberPassword"  "1"
    }
}
"#;
        let parsed = parse_vdf(sample);
        let users = parsed.get_ci("users").expect("users section");
        let u = users.get_ci("76561198000000001").expect("user entry");
        assert_eq!(u.get_str_ci("AccountName").as_deref(), Some("player_one"));
        assert_eq!(u.get_str_ci("PersonaName").as_deref(), Some("Player One"));
        assert_eq!(steam_id64_to_id3("76561198000000001"), 39734273);
    }

    #[test]
    #[ignore = "requires local Steam installation"]
    fn parses_real_steam_state() {
        let status = get_status().expect("should detect Steam on this PC");
        assert!(!status.steam_path.is_empty());
        let accounts = get_accounts().expect("should parse loginusers.vdf");
        assert!(!accounts.is_empty(), "expected at least one Steam account");
        let games = get_installed_games(&accounts).expect("should parse installed games");
        assert!(!games.is_empty(), "expected at least one installed game");
    }
}
