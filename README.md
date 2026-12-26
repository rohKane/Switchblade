<div align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" height="96" alt="Switchblade — Automatic Steam Account Switcher logo" />
  <h1>Switchblade — Automatic Steam Account Switcher</h1>
  <p><strong>Per-game multi-account Steam switcher &amp; smart Windows Search launcher for Windows 10/11.</strong></p>

  <p>
    <a href="https://github.com/rohKane/Switchblade/releases/latest">
      <img src="https://img.shields.io/github/v/release/rohKane/Switchblade?style=flat-square&color=38e2c6" alt="Latest Release" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/github/license/rohKane/Switchblade?style=flat-square" alt="MIT License" />
    </a>
    <a href="https://github.com/rohKane/Switchblade/stargazers">
      <img src="https://img.shields.io/github/stars/rohKane/Switchblade?style=flat-square" alt="GitHub Stars" />
    </a>
  </p>
</div>

Tired of manually logging out and switching Steam accounts every time you want to play a game owned on an alt account — especially **EA / F1 / Rockstar titles that opt out of Steam Family Sharing**?

**Switchblade** is a free, open-source, portable **Windows Steam account switcher** built in Rust + Tauri (`~4 MB`). It automatically detects your Steam accounts and installed games, maps each game to its owner from Steam's local manifests, and creates smart **Windows Search & Desktop shortcuts**. Press **`Win`**, type any game name, hit **Enter** — Switchblade silently switches Steam (`-silent`), boots your game, and exits immediately (**0 MB RAM while gaming**).

<p align="center">
  <img src="docs/screenshots/library.png" alt="Switchblade Steam Account Switcher — Library View" width="100%" />
</p>

<details>
  <summary><strong>More screenshots (Steam Accounts, Smart Shortcuts, Settings)</strong></summary>
  <br />
  <p align="center">
    <img src="docs/screenshots/accounts.png" alt="Switchblade — Multi-Account Steam Switcher View" width="100%" />
  </p>
  <p align="center">
    <img src="docs/screenshots/shortcuts.png" alt="Switchblade — Windows Search Smart Shortcuts" width="100%" />
  </p>
  <p align="center">
    <img src="docs/screenshots/settings.png" alt="Switchblade — Silent Switch and Tray Settings" width="100%" />
  </p>
</details>

---

## Key Features

- **Zero-config per-game account mapping:** Reads Steam's `loginusers.vdf`, `libraryfolders.vdf`, and each installed game's `LastOwner` (`appmanifest_*.acf`) to auto-assign every game to its Steam account out of the box (with manual overrides anytime).
- **1-click Windows Search & Desktop shortcuts:** Generates native Windows `.lnk` shortcuts with each game's real `.ico` icon extracted from Steam's artwork cache, and safely backs up duplicate Steam `.url` shortcuts so Windows Search stays clutter-free.
- **Silent account switching (`-silent`):** Gracefully closes Steam (`steam.exe -shutdown` so Steam Cloud saves sync), switches `AutoLoginUser` + `loginusers.vdf`, and relaunches Steam silently in the tray directly into `-applaunch <appid>` with no Store/News popup.
- **0 MB RAM while gaming:** Smart shortcuts run a pure headless Rust CLI fast path (`--launch <appid>`) without initializing WebView2 or any background daemon, then exit immediately.
- **Optional native Windows 11 system tray:** Lightweight owner-drawn dark right-click tray menu (`~4 MB` RAM, WebView2 destroyed on window close) with **Switch Account** and **Quick Launch** submenus.
- **Portable & password-free:** Single `~4 MB` `.exe`, no installer, no `.NET` runtime, and zero passwords or Steam Guard tokens ever handled.

---

## Download & Quick Start

1. Download **`Switchblade.exe`** from the [latest release](https://github.com/rohKane/Switchblade/releases/latest) (single portable `~4 MB` executable, no installer needed).
2. Place `Switchblade.exe` in a permanent folder and run it.
3. Click **Sync All to Search** (or toggle **Windows Search**, **Desktop**, or **Tray** per game).
4. Press **`Win`**, type any game name, and press **Enter** — Switchblade handles switching accounts and launching automatically.

> **"Windows protected your PC"?** `Switchblade.exe` is an unsigned open-source indie binary, so Windows SmartScreen may warn on first download. Click **More info › Run anyway**, verify the SHA-256 checksum on the release page, or compile it yourself below.

### Prerequisite
Sign into each Steam account once in Steam with **"Remember me"** enabled so Steam keeps its own encrypted session token locally.

---

## CLI Usage

Every generated shortcut calls `Switchblade.exe` in headless Rust mode (no UI window, no WebView2):

```powershell
# Auto-switch to the game's assigned Steam account (if needed) and launch
Switchblade.exe --launch 3059520

# Override account for a specific launch
Switchblade.exe --launch 3059520 --account f1_racing

# Switch active Steam account silently without launching a game
Switchblade.exe --switch apex_main

# Start directly in the system tray (~4 MB RAM, no UI window)
Switchblade.exe --background
```

---

## Resource Usage

| State | RAM |
|---|---|
| **Gaming (launched via Windows Search / Desktop shortcut)** | **0 MB** (pure Rust fast path exits immediately) |
| **Idle in system tray (window closed)** | **~4 MB** (WebView2 is destroyed on close) |
| **Manager UI open** | ~25–30 MB Rust + Windows Edge WebView2 |

---

## FAQ

### Is Switchblade VAC-safe?
**Yes.** Switchblade never injects into Steam or any game, never hooks processes, and never modifies game files. It only runs Steam's standard `-shutdown` and `-silent -applaunch <appid>` commands and updates Steam's own `AutoLoginUser` setting.

### Does Switchblade store my Steam password or Steam Guard codes?
**No.** Switchblade never asks for, reads, or stores passwords, Steam Guard codes, or auth tokens. It relies strictly on Steam's own built-in *"Remember me"* sessions (`HKCU\Software\Valve\Steam\AutoLoginUser` and `config\loginusers.vdf`, creating a `.bak` backup before its first edit).

### Why use this instead of Steam Family Sharing / Steam Families?
Many major publishers (such as **EA Sports / F1**, **Rockstar**, and **Ubisoft**) opt out of Steam Family Sharing because of third-party account linking. Switchblade solves that seamlessly by switching to the owning Steam account automatically whenever you launch those games.

### How is Switchblade different from TcNo Account Switcher or Playnite?
- **Vs. TcNo Account Switcher:** Switchblade is a single `~4 MB` Rust portable executable focused specifically on **per-game auto-switching** — it auto-detects game owners from Steam manifests and creates Windows Search shortcuts in one click without manually crafting SteamID64 CLI flags.
- **Vs. Playnite:** You don't need to install or keep a separate full-size launcher open — launch straight from Windows Search or your Desktop with **0 MB RAM** while playing.

### What happens to my existing Steam Start Menu shortcuts?
When **Hide duplicate Steam shortcuts** is enabled (on by default), Switchblade safely **moves** duplicate Steam `.url` shortcuts to `%LOCALAPPDATA%\Switchblade\steam-shortcuts-backup\` (leaving `Steam.lnk` untouched). Disabling the toggle or removing a shortcut restores the original `.url` automatically.

---

## Building from Source

Requires **Rust** (`rustup.rs`), **Node.js** (or **Bun**), and Windows 10/11 (WebView2 runtime, pre-installed on Windows 11).

```powershell
git clone https://github.com/rohKane/Switchblade.git
cd Switchblade
npm install
npm run tauri build -- --no-bundle
```

The standalone executable is output to `src-tauri\target\release\Switchblade.exe`.

## License

[MIT](LICENSE)
