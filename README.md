<div align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" height="96" alt="Switchblade logo" />
  <h1>Switchblade</h1>
  <p><strong>Zero-friction Steam account switcher &amp; smart Windows Search game launcher.</strong></p>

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

Have a game on a second Steam account (like EA / F1 titles that don't support Steam Family Sharing) and tired of manually switching accounts every time you want to play?

**Switchblade** auto-detects your Steam accounts and installed games, maps each game to its owner automatically, and creates smart **Windows Search / Desktop shortcuts**. Press **`Win`**, type the game name, hit **Enter** — Switchblade quietly switches Steam in the background (`-silent`), boots your game, and exits immediately (**0 MB RAM while gaming**).

<p align="center">
  <img src="docs/screenshots/library.png" alt="Switchblade Library View" width="100%" />
</p>

<details>
  <summary><strong>More screenshots (Accounts, Smart Shortcuts, Settings)</strong></summary>
  <br />
  <p align="center">
    <img src="docs/screenshots/accounts.png" alt="Switchblade Steam Accounts" width="100%" />
  </p>
  <p align="center">
    <img src="docs/screenshots/shortcuts.png" alt="Switchblade Smart Shortcuts" width="100%" />
  </p>
  <p align="center">
    <img src="docs/screenshots/settings.png" alt="Switchblade Settings" width="100%" />
  </p>
</details>

---

## Features

- **Zero-config auto-mapping:** Reads `loginusers.vdf`, `libraryfolders.vdf`, and each game's `LastOwner` from `appmanifest_*.acf` — automatically maps your entire library out of the box (with per-game overrides anytime).
- **1-click Windows Search & Desktop shortcuts:** Generates native `.lnk` shortcuts with converted `.ico` icons from Steam's artwork cache, and safely backs up duplicate Steam `.url` shortcuts so Windows Search stays clean.
- **Silent account switching (`-silent`):** Gracefully shuts down Steam (`steam.exe -shutdown` so cloud saves sync), switches `AutoLoginUser` + `loginusers.vdf`, and restarts Steam silently in the tray directly into `-applaunch <appid>`.
- **0 MB RAM while gaming:** Smart shortcuts hit a pure headless Rust CLI fast path (`--launch <appid>`) before any UI or WebView2 initializes, then exit immediately.
- **Optional lightweight system tray:** Native Windows 11 owner-drawn dark right-click tray menu (~4 MB RAM, 0 MB WebView2 when the window is closed) with **Switch Account** and **Quick Launch** submenus.
- **No passwords ever stored:** Uses Steam's own local "Remember me" login sessions.

---

## Download & Quick Start

1. Download **`Switchblade.exe`** from the [latest release](https://github.com/rohKane/Switchblade/releases/latest). It's a single portable `~4 MB` executable — no installer needed.
2. Put `Switchblade.exe` in a folder where it can stay, and open it.
3. Click **Sync All to Windows Search** (or toggle individual games for **Windows Search**, **Desktop**, or **Tray**).
4. Press **`Win`**, type any game name, and press **Enter**.

> **"Windows protected your PC"?** `Switchblade.exe` isn't code-signed yet, so Windows SmartScreen may warn on new downloads. Click **More info › Run anyway**, verify the SHA-256 on the release page, or build it yourself below.

### Prerequisite
Sign into each Steam account once in Steam with **"Remember me"** checked so Steam stores its own encrypted session token locally.

---

## CLI Usage

Every generated shortcut calls `Switchblade.exe` directly in headless Rust mode (no window, no WebView2):

```powershell
# Auto-switch to the game's assigned Steam account (if needed) and launch
Switchblade.exe --launch 3059520

# Override account for a specific launch
Switchblade.exe --launch 3059520 --account my_second_account

# Switch active Steam account silently without launching a game
Switchblade.exe --switch my_main_account

# Start directly in the system tray (~4 MB RAM, no UI window)
Switchblade.exe --background
```

---

## Resource Usage

| State | RAM |
|---|---|
| **Gaming (via Windows Search / Desktop shortcut)** | **0 MB** (exits immediately after starting Steam) |
| **Idle in system tray (window closed)** | **~4 MB** (pure Rust; WebView2 is destroyed on close) |
| **Manager UI open** | ~25–30 MB Rust + Windows Edge WebView2 |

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

---

## Privacy & Safety

- Never reads, asks for, or stores Steam passwords, Steam Guard codes, or auth tokens.
- Only reads/updates standard local Steam config (`HKCU\Software\Valve\Steam\AutoLoginUser` and `config\loginusers.vdf`, creating a `.bak` backup on first edit).
- All Switchblade settings, converted `.ico` icons, and backed-up Steam `.url` shortcuts live locally in `%LOCALAPPDATA%\Switchblade`.

## License

[MIT](LICENSE)
