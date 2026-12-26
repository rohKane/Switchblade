export interface SteamStatus {
  steamPath: string;
  steamExe: string;
  isRunning: boolean;
  steamPid: number;
  activeUserId3: number;
  activeAccountName: string | null;
  activePersonaName: string | null;
  autoLoginUser: string;
}

export interface SteamAccount {
  steamId64: string;
  accountId3: number;
  accountName: string;
  personaName: string;
  rememberPassword: boolean;
  wantsOfflineMode: boolean;
  autoLogin: boolean;
  timestamp: number;
  isActive: boolean;
  hasAvatar: boolean;
}

export interface GameView {
  appId: number;
  name: string;
  installDir: string;
  libraryPath: string;
  sizeOnDisk: number;
  lastPlayed: number;
  lastOwnerSteamId64: string | null;
  lastOwnerAccount: string | null;
  isTool: boolean;
  hasHeader: boolean;
  hasIcon: boolean;
  assignedAccount: string | null;
  isCustomAssignment: boolean;
  pinnedToTray: boolean;
  startMenuShortcut: boolean;
  desktopShortcut: boolean;
  customName: string | null;
}

export interface AppConfig {
  minimizeToTray: boolean;
  startWithWindows: boolean;
  showTools: boolean;
  hideDuplicateSteamShortcuts: boolean;
  silentSteamLaunch: boolean;
  defaultAccount: string | null;
}

export interface AppStatePayload {
  status: SteamStatus | null;
  steamError: string | null;
  accounts: SteamAccount[];
  games: GameView[];
  config: AppConfig;
  exePath: string;
  startMenuDir: string;
}

export type Page = "games" | "accounts" | "shortcuts" | "settings";

export function steamArtUrl(kind: "header" | "icon" | "avatar", id: string | number): string {
  return `http://steamart.localhost/${kind}/${id}`;
}

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx++;
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[idx]}`;
}
