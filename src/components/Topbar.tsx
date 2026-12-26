import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Gamepad2,
  RefreshCw,
  Search,
  Settings,
  Users,
} from "lucide-react";

import logoImg from "../assets/logo.png";
import { Page, SteamAccount, SteamStatus, steamArtUrl } from "../types";

interface TopbarProps {
  page: Page;
  setPage: (p: Page) => void;
  status: SteamStatus | null;
  accounts: SteamAccount[];
  gamesCount: number;
  shortcutsCount: number;
  busy: boolean;
  onRefresh: () => void;
}

export function Topbar({
  page,
  setPage,
  status,
  accounts,
  gamesCount,
  shortcutsCount,
  busy,
  onRefresh,
}: TopbarProps) {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const win = getCurrentWindow();
    win.isMaximized().then(setMaximized).catch(() => {});
    const unlisten = win.onResized(() => {
      win.isMaximized().then(setMaximized).catch(() => {});
    });
    return () => {
      unlisten.then((fn) => fn()).catch(() => {});
    };
  }, []);

  const win = getCurrentWindow();
  const activeAcc = accounts.find((a) => a.isActive) ?? null;

  return (
    <header className="topbar">
      <div className="topbar-left">
        <div className="brand-lockup" data-tauri-drag-region>
          <img
            src={logoImg}
            alt="Switchblade"
            className="brand-logo-img"
            draggable={false}
          />
          <div className="brand-name">
            Switchblade<span>Steam</span>
          </div>
        </div>

        <nav className="top-nav">
          <button
            type="button"
            className={`top-nav-btn ${page === "games" ? "active" : ""}`}
            onClick={() => setPage("games")}
          >
            <Gamepad2 size={14} />
            <span>Library</span>
            <span className="top-nav-count">{gamesCount}</span>
          </button>

          <button
            type="button"
            className={`top-nav-btn ${page === "accounts" ? "active" : ""}`}
            onClick={() => setPage("accounts")}
          >
            <Users size={14} />
            <span>Accounts</span>
            <span className="top-nav-count">{accounts.length}</span>
          </button>

          <button
            type="button"
            className={`top-nav-btn ${page === "shortcuts" ? "active" : ""}`}
            onClick={() => setPage("shortcuts")}
          >
            <Search size={14} />
            <span>Shortcuts</span>
            <span className="top-nav-count">{shortcutsCount}</span>
          </button>

          <button
            type="button"
            className={`top-nav-btn ${page === "settings" ? "active" : ""}`}
            onClick={() => setPage("settings")}
          >
            <Settings size={14} />
            <span>Settings</span>
          </button>
        </nav>
      </div>

      <div className="topbar-drag-spacer" data-tauri-drag-region />

      <div className="topbar-right">
        <button
          type="button"
          className="account-pill"
          title="View or switch Steam accounts"
          onClick={() => setPage("accounts")}
        >
          <div className="account-pill-avatar">
            {activeAcc?.hasAvatar ? (
              <img
                src={steamArtUrl("avatar", activeAcc.steamId64)}
                alt=""
                onError={(e) => {
                  (e.currentTarget as HTMLImageElement).style.display = "none";
                }}
              />
            ) : (
              (status?.activeAccountName || status?.autoLoginUser || "ST")
                .slice(0, 2)
                .toUpperCase()
            )}
          </div>
          <span
            className={`pulse-dot ${
              status?.isRunning
                ? status.activeAccountName
                  ? "online"
                  : "warn"
                : "offline"
            }`}
          />
          <span>
            {status?.isRunning
              ? status.activeAccountName || "Signing in..."
              : status?.autoLoginUser
              ? `${status.autoLoginUser} (offline)`
              : "Steam closed"}
          </span>
        </button>

        <button
          type="button"
          className="icon-btn"
          title="Refresh Steam library"
          disabled={busy}
          onClick={onRefresh}
        >
          <RefreshCw size={15} className={busy ? "spin" : ""} />
        </button>

        <div className="win-controls">
          <button
            type="button"
            className="win-btn"
            aria-label="Minimize"
            onClick={() => win.minimize()}
          >
            <svg width="11" height="11" viewBox="0 0 11 11">
              <line
                x1="0.5"
                y1="5.5"
                x2="10.5"
                y2="5.5"
                stroke="currentColor"
                strokeWidth="1.15"
              />
            </svg>
          </button>
          <button
            type="button"
            className="win-btn"
            aria-label={maximized ? "Restore" : "Maximize"}
            onClick={() => win.toggleMaximize()}
          >
            {maximized ? (
              <svg width="11" height="11" viewBox="0 0 11 11" fill="none">
                <rect
                  x="1"
                  y="3"
                  width="7"
                  height="7"
                  rx="1"
                  stroke="currentColor"
                  strokeWidth="1.1"
                />
                <path
                  d="M3 3V1.8C3 1.36 3.36 1 3.8 1H9.2C9.64 1 10 1.36 10 1.8V7.2C10 7.64 9.64 8 9.2 8H8"
                  stroke="currentColor"
                  strokeWidth="1.1"
                />
              </svg>
            ) : (
              <svg width="11" height="11" viewBox="0 0 11 11" fill="none">
                <rect
                  x="1"
                  y="1"
                  width="9"
                  height="9"
                  rx="1.2"
                  stroke="currentColor"
                  strokeWidth="1.1"
                />
              </svg>
            )}
          </button>
          <button
            type="button"
            className="win-btn close"
            aria-label="Close"
            onClick={() => win.close()}
          >
            <svg width="11" height="11" viewBox="0 0 11 11">
              <line
                x1="1"
                y1="1"
                x2="10"
                y2="10"
                stroke="currentColor"
                strokeWidth="1.15"
              />
              <line
                x1="10"
                y1="1"
                x2="1"
                y2="10"
                stroke="currentColor"
                strokeWidth="1.15"
              />
            </svg>
          </button>
        </div>
      </div>
    </header>
  );
}
