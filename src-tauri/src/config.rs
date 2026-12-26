use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::util::{data_dir, exe_path, wide};

const RUN_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "Switchblade";
const LEGACY_RUN_VALUE_NAME: &str = "AutoAccSwitcher";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameConfig {
    pub account_name: Option<String>,
    #[serde(default)]
    pub pinned_to_tray: bool,
    #[serde(default)]
    pub start_menu_shortcut: bool,
    #[serde(default)]
    pub desktop_shortcut: bool,
    #[serde(default)]
    pub custom_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowBounds {
    pub width: f64,
    pub height: f64,
    pub x: Option<i32>,
    pub y: Option<i32>,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub games: HashMap<String, GameConfig>,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default)]
    pub show_tools: bool,
    #[serde(default = "default_true")]
    pub hide_duplicate_steam_shortcuts: bool,
    #[serde(default = "default_true")]
    pub silent_steam_launch: bool,
    #[serde(default)]
    pub default_account: Option<String>,
    #[serde(default)]
    pub window: Option<WindowBounds>,
}

fn default_true() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            games: HashMap::new(),
            minimize_to_tray: true,
            start_with_windows: false,
            show_tools: false,
            hide_duplicate_steam_shortcuts: true,
            silent_steam_launch: true,
            default_account: None,
            window: None,
        }
    }
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_path();
        let mut cfg = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<AppConfig>(&s).ok())
            .unwrap_or_default();
        cfg.start_with_windows = is_startup_enabled();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path();
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &json).map_err(|e| format!("Failed to write config: {e}"))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("Failed to save config: {e}"))?;
        Ok(())
    }

    pub fn get_game(&self, app_id: u32) -> GameConfig {
        self.games
            .get(&app_id.to_string())
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_game(&mut self, app_id: u32, gc: GameConfig) {
        self.games.insert(app_id.to_string(), gc);
    }
}

pub fn is_startup_enabled() -> bool {
    use windows_sys::Win32::System::Registry::*;
    let mut size: u32 = 0;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_REG_PATH).as_ptr(),
            wide(RUN_VALUE_NAME).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    rc == 0 && size > 2
}

pub fn set_startup_enabled(enable: bool) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN_REG_PATH).as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if rc != 0 {
            return Err(format!("Could not open Windows Run key (error {rc})"));
        }
        let result = if enable {
            let _ = RegDeleteValueW(hkey, wide(LEGACY_RUN_VALUE_NAME).as_ptr());
            let cmd = format!("\"{}\" --background", exe_path().display());
            let wcmd = wide(&cmd);
            let res = RegSetValueExW(
                hkey,
                wide(RUN_VALUE_NAME).as_ptr(),
                0,
                REG_SZ,
                wcmd.as_ptr() as *const u8,
                (wcmd.len() * 2) as u32,
            );
            if res == 0 {
                Ok(())
            } else {
                Err(format!("Failed to write startup value (error {res})"))
            }
        } else {
            let _ = RegDeleteValueW(hkey, wide(LEGACY_RUN_VALUE_NAME).as_ptr());
            let res = RegDeleteValueW(hkey, wide(RUN_VALUE_NAME).as_ptr());
            if res == 0 || res == 2 {
                // 2 = ERROR_FILE_NOT_FOUND
                Ok(())
            } else {
                Err(format!("Failed to remove startup value (error {res})"))
            }
        };
        RegCloseKey(hkey);
        result
    }
}
