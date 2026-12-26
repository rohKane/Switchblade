import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AlertCircle,
  ArrowLeftRight,
  CheckCircle2,
  FolderOpen,
  Gamepad2,
  Loader2,
  Monitor,
  Pin,
  Play,
  Power,
  Search,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";

import { Toggle } from "./components/Toggle";
import { Topbar } from "./components/Topbar";
import { AppStatePayload, formatBytes, GameView, Page, steamArtUrl } from "./types";

type ToastState = { text: string; kind: "info" | "busy" | "error" } | null;

export function App() {
  const [state, setState] = useState<AppStatePayload | null>(null);
  const [page, setPage] = useState<Page>("games");
  const [selectedAppId, setSelectedAppId] = useState<number | null>(null);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [accountFilter, setAccountFilter] = useState<string>("all");
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<ToastState>(null);
  const [customNameDraft, setCustomNameDraft] = useState("");
  const toastTimer = useRef<number | null>(null);

  const showToast = useCallback(
    (text: string, kind: "info" | "busy" | "error" = "info", sticky = false) => {
      if (toastTimer.current) {
        window.clearTimeout(toastTimer.current);
        toastTimer.current = null;
      }
      setToast({ text, kind });
      if (!sticky) {
        toastTimer.current = window.setTimeout(() => setToast(null), 4000);
      }
    },
    []
  );

  const refresh = useCallback(
    async (silent = false) => {
      try {
        const data = await invoke<AppStatePayload>("get_app_state");
        setState(data);
        if (!silent) {
          showToast("Synced Steam accounts & library", "info");
        }
      } catch (err) {
        showToast(String(err), "error");
      }
    },
    [showToast]
  );

  useEffect(() => {
    refresh(true);
    const unlisten = listen("steam-state-changed", () => refresh(true));
    const interval = window.setInterval(() => refresh(true), 5000);
    return () => {
      unlisten.then((fn) => fn()).catch(() => {});
      window.clearInterval(interval);
    };
  }, [refresh]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && drawerOpen) {
        setDrawerOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [drawerOpen]);

  const visibleGames = useMemo(() => {
    if (!state) return [];
    const q = search.trim().toLowerCase();
    return state.games.filter((g) => {
      if (!state.config.showTools && g.isTool) return false;
      if (
        accountFilter !== "all" &&
        (g.assignedAccount ?? "").toLowerCase() !== accountFilter.toLowerCase()
      ) {
        return false;
      }
      if (q) {
        const display = (g.customName || g.name).toLowerCase();
        const acc = (g.assignedAccount || "").toLowerCase();
        return (
          display.includes(q) ||
          g.name.toLowerCase().includes(q) ||
          acc.includes(q) ||
          String(g.appId).includes(q)
        );
      }
      return true;
    });
  }, [state, search, accountFilter]);

  useEffect(() => {
    if (visibleGames.length === 0) {
      setSelectedAppId(null);
      setDrawerOpen(false);
      return;
    }
    if (!selectedAppId || !visibleGames.some((g) => g.appId === selectedAppId)) {
      // Prefer highlighting a game belonging to a secondary/different account or first game
      setSelectedAppId(visibleGames[0].appId);
    }
  }, [visibleGames, selectedAppId]);

  const selectedGame = useMemo(
    () => visibleGames.find((g) => g.appId === selectedAppId) ?? null,
    [visibleGames, selectedAppId]
  );

  useEffect(() => {
    setCustomNameDraft(selectedGame?.customName ?? "");
  }, [selectedGame?.appId, selectedGame?.customName]);

  const accounts = state?.accounts ?? [];
  const status = state?.status ?? null;
  const nonToolGames = useMemo(
    () => (state?.games ?? []).filter((g) => !g.isTool),
    [state]
  );
  const shortcutGames = useMemo(
    () => (state?.games ?? []).filter((g) => g.startMenuShortcut || g.desktopShortcut),
    [state]
  );

  const handleLaunch = async (game: GameView) => {
    const acc = game.assignedAccount;
    if (!acc) {
      showToast("Assign a Steam account to this game first", "error");
      setSelectedAppId(game.appId);
      setDrawerOpen(true);
      return;
    }
    const isSame =
      status?.isRunning &&
      status.activeAccountName?.toLowerCase() === acc.toLowerCase();

    setBusy(true);
    showToast(
      isSame
        ? `Launching ${game.customName || game.name} on ${acc}...`
        : `Switching Steam to ${acc} & launching ${game.customName || game.name}...`,
      "busy",
      true
    );
    try {
      const msg = await invoke<string>("launch_game", {
        appId: game.appId,
        accountName: acc,
      });
      showToast(msg, "info");
      window.setTimeout(() => refresh(true), 2200);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const handleSwitchAccount = async (accountName: string) => {
    setBusy(true);
    showToast(`Switching Steam to ${accountName}...`, "busy", true);
    try {
      const msg = await invoke<string>("switch_account", { accountName });
      showToast(msg, "info");
      window.setTimeout(() => refresh(true), 2200);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const updateGame = async (
    game: GameView,
    patch: Partial<{
      accountName: string | null;
      pinnedToTray: boolean;
      startMenuShortcut: boolean;
      desktopShortcut: boolean;
      customName: string | null;
    }>
  ) => {
    try {
      const next = await invoke<AppStatePayload>("update_game_config", {
        appId: game.appId,
        gameName: game.name,
        accountName:
          patch.accountName !== undefined
            ? patch.accountName
            : game.isCustomAssignment
            ? game.assignedAccount
            : null,
        pinnedToTray: patch.pinnedToTray ?? game.pinnedToTray,
        startMenuShortcut: patch.startMenuShortcut ?? game.startMenuShortcut,
        desktopShortcut: patch.desktopShortcut ?? game.desktopShortcut,
        customName: patch.customName !== undefined ? patch.customName : game.customName,
      });
      setState(next);
      const label = game.customName || game.name;
      let msg = `Updated ${label}`;
      if (patch.desktopShortcut !== undefined) {
        msg = patch.desktopShortcut
          ? `Added ${label} shortcut to your Desktop`
          : `Removed ${label} shortcut from your Desktop`;
      } else if (patch.startMenuShortcut !== undefined) {
        msg = patch.startMenuShortcut
          ? `Added ${label} to Windows Search`
          : `Removed ${label} from Windows Search`;
      } else if (patch.pinnedToTray !== undefined) {
        msg = patch.pinnedToTray
          ? `Pinned ${label} to right-click Tray Quick Launch`
          : `Unpinned ${label} from Tray Quick Launch`;
      } else if (patch.accountName !== undefined) {
        msg = patch.accountName
          ? `Assigned ${label} to ${patch.accountName}`
          : `Reset ${label} to auto-detected owner`;
      }
      showToast(msg, "info");
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleSyncAll = async (includeDesktop: boolean) => {
    setBusy(true);
    showToast("Creating smart Windows Search shortcuts...", "busy", true);
    try {
      const next = await invoke<AppStatePayload>("sync_all_shortcuts", {
        includeDesktop,
      });
      setState(next);
      showToast(
        includeDesktop
          ? "Synced all games to Windows Search & Desktop"
          : "All games added to Windows Search — press Win & type any game!",
        "info"
      );
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const handleRemoveAllShortcuts = async () => {
    setBusy(true);
    try {
      const next = await invoke<AppStatePayload>("remove_all_shortcuts");
      setState(next);
      showToast("Removed smart shortcuts & restored Steam defaults", "info");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const handleUpdateSettings = async (patch: Partial<AppStatePayload["config"]>) => {
    if (!state) return;
    const merged = { ...state.config, ...patch };
    try {
      const next = await invoke<AppStatePayload>("update_settings", {
        minimizeToTray: merged.minimizeToTray,
        startWithWindows: merged.startWithWindows,
        showTools: merged.showTools,
        hideDuplicateSteamShortcuts: merged.hideDuplicateSteamShortcuts,
        silentSteamLaunch: merged.silentSteamLaunch,
      });
      setState(next);
      showToast("Preferences saved", "info");
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const heroSameAccount =
    !!selectedGame?.assignedAccount &&
    !!status?.isRunning &&
    status.activeAccountName?.toLowerCase() ===
      selectedGame.assignedAccount.toLowerCase();

  return (
    <div className="launcher-shell">
      <Topbar
        page={page}
        setPage={(p) => {
          setDrawerOpen(false);
          setPage(p);
        }}
        status={status}
        accounts={accounts}
        gamesCount={nonToolGames.length}
        shortcutsCount={shortcutGames.length}
        busy={busy}
        onRefresh={() => refresh(false)}
      />

      <main className="viewport">
        {/* ======================== LIBRARY PAGE ======================== */}
        {page === "games" && (
          <>
            {selectedGame && (
              <section className="hero-stage">
                {selectedGame.hasHeader && (
                  <img
                    className="hero-backdrop"
                    src={steamArtUrl("header", selectedGame.appId)}
                    alt=""
                  />
                )}
                <div className="hero-scrim" />

                <div className="hero-inner">
                  <div className="hero-left">
                    {selectedGame.assignedAccount ? (
                      <div
                        className={`hero-eyebrow ${
                          heroSameAccount ? "ready" : "switch"
                        }`}
                      >
                        <span
                          className={`pulse-dot ${
                            heroSameAccount ? "online" : "warn"
                          }`}
                        />
                        {heroSameAccount
                          ? `Ready on ${selectedGame.assignedAccount}`
                          : status?.isRunning && status.activeAccountName
                          ? `Auto-switches ${status.activeAccountName} → ${selectedGame.assignedAccount}`
                          : `Launches on ${selectedGame.assignedAccount}`}
                      </div>
                    ) : (
                      <div className="hero-eyebrow neutral">
                        No account assigned yet
                      </div>
                    )}

                    <h1 className="hero-title">
                      {selectedGame.customName || selectedGame.name}
                    </h1>

                    <div className="hero-meta">
                      <span>AppID {selectedGame.appId}</span>
                      <span>·</span>
                      <span>{formatBytes(selectedGame.sizeOnDisk)}</span>
                      <span>·</span>
                      <span>{selectedGame.libraryPath}</span>
                    </div>

                    <div className="hero-actions">
                      <button
                        type="button"
                        className="btn btn-primary btn-play-lg"
                        disabled={busy}
                        onClick={() => handleLaunch(selectedGame)}
                      >
                        <Play size={16} fill="currentColor" />
                        {heroSameAccount
                          ? "Play Now"
                          : selectedGame.assignedAccount
                          ? `Switch & Play`
                          : "Assign Account"}
                      </button>

                      <button
                        type="button"
                        className="btn"
                        style={{ height: 42 }}
                        onClick={() => setDrawerOpen(true)}
                      >
                        <SlidersHorizontal size={15} />
                        Configure
                      </button>
                    </div>
                  </div>

                  <div className="hero-quick-chips">
                    <button
                      type="button"
                      className={`quick-chip ${
                        selectedGame.startMenuShortcut ? "on" : ""
                      }`}
                      title="Toggle Windows Search (Start Menu) smart shortcut"
                      onClick={() =>
                        updateGame(selectedGame, {
                          startMenuShortcut: !selectedGame.startMenuShortcut,
                        })
                      }
                    >
                      <Search size={13} />
                      <span>
                        {selectedGame.startMenuShortcut
                          ? "In Windows Search"
                          : "Add to Search"}
                      </span>
                    </button>

                    <button
                      type="button"
                      className={`quick-chip ${
                        selectedGame.desktopShortcut ? "on" : ""
                      }`}
                      title="Toggle Desktop shortcut"
                      onClick={() =>
                        updateGame(selectedGame, {
                          desktopShortcut: !selectedGame.desktopShortcut,
                        })
                      }
                    >
                      <Monitor size={13} />
                      <span>Desktop</span>
                    </button>

                    <button
                      type="button"
                      className={`quick-chip ${
                        selectedGame.pinnedToTray ? "on" : ""
                      }`}
                      title="Pin to right-click system tray Quick Launch menu"
                      onClick={() =>
                        updateGame(selectedGame, {
                          pinnedToTray: !selectedGame.pinnedToTray,
                        })
                      }
                    >
                      <Pin size={13} />
                      <span>Tray</span>
                    </button>
                  </div>
                </div>
              </section>
            )}

            {/* Filter & Bulk Sync Rail */}
            <div className="filter-rail">
              <div className="filter-left">
                <div className="search-box">
                  <Search size={14} />
                  <input
                    className="input"
                    placeholder="Filter games or accounts..."
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                  />
                </div>

                <div className="chip-strip">
                  <button
                    type="button"
                    className={`filter-chip ${accountFilter === "all" ? "active" : ""}`}
                    onClick={() => setAccountFilter("all")}
                  >
                    All Games
                  </button>
                  {accounts.map((acc) => (
                    <button
                      key={acc.steamId64}
                      type="button"
                      className={`filter-chip ${
                        accountFilter.toLowerCase() ===
                        acc.accountName.toLowerCase()
                          ? "active"
                          : ""
                      }`}
                      onClick={() => setAccountFilter(acc.accountName)}
                    >
                      {acc.isActive && <span className="pulse-dot online" />}
                      {acc.accountName}
                    </button>
                  ))}
                </div>
              </div>

              {shortcutGames.length < nonToolGames.length && nonToolGames.length > 0 && (
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={busy}
                  onClick={() => handleSyncAll(false)}
                >
                  <Sparkles size={13} color="var(--accent)" />
                  Sync All to Windows Search
                </button>
              )}
            </div>

            {/* Visual Steam Cover Grid */}
            {visibleGames.length === 0 ? (
              <div className="empty-box">
                <h3>No games match your filter</h3>
                <p>
                  {state?.steamError
                    ? state.steamError
                    : "Try clearing the search query or switching the account filter."}
                </p>
              </div>
            ) : (
              <div className="games-grid">
                {visibleGames.map((g) => {
                  const selected = g.appId === selectedAppId;
                  const isActiveAcc =
                    !!g.assignedAccount &&
                    !!status?.isRunning &&
                    status.activeAccountName?.toLowerCase() ===
                      g.assignedAccount.toLowerCase();

                  return (
                    <div
                      key={g.appId}
                      className={`game-card ${selected ? "selected" : ""}`}
                      onClick={() => setSelectedAppId(g.appId)}
                      onDoubleClick={() => handleLaunch(g)}
                    >
                      <div className="game-card-art">
                        {g.hasHeader ? (
                          <img
                            src={steamArtUrl("header", g.appId)}
                            alt={g.name}
                            loading="lazy"
                          />
                        ) : (
                          <div className="game-card-art-fallback">
                            <Gamepad2 size={32} />
                          </div>
                        )}

                        <div className="game-card-badges">
                          {g.startMenuShortcut && (
                            <span className="art-badge">
                              <Search size={10} />
                              Search
                            </span>
                          )}
                          {g.pinnedToTray && (
                            <span className="art-badge">
                              <Pin size={10} />
                              Tray
                            </span>
                          )}
                        </div>

                        <button
                          type="button"
                          className="card-play-fab"
                          title={
                            isActiveAcc
                              ? `Launch ${g.name}`
                              : `Switch to ${g.assignedAccount} & launch ${g.name}`
                          }
                          disabled={busy}
                          onClick={(e) => {
                            e.stopPropagation();
                            handleLaunch(g);
                          }}
                        >
                          <Play size={16} fill="currentColor" style={{ marginLeft: 2 }} />
                        </button>
                      </div>

                      <div className="game-card-footer">
                        <div style={{ minWidth: 0 }}>
                          <div className="game-card-title">
                            {g.customName || g.name}
                          </div>
                          <div className="game-card-account">
                            <span
                              className={`pulse-dot ${
                                isActiveAcc ? "online" : "offline"
                              }`}
                            />
                            <span>{g.assignedAccount || "Unassigned"}</span>
                          </div>
                        </div>

                        <button
                          type="button"
                          className="card-gear-btn"
                          title="Configure game account & shortcuts"
                          onClick={(e) => {
                            e.stopPropagation();
                            setSelectedAppId(g.appId);
                            setDrawerOpen(true);
                          }}
                        >
                          <SlidersHorizontal size={14} />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </>
        )}

        {/* ======================== ACCOUNTS PAGE ======================== */}
        {page === "accounts" && (
          <>
            <div className="page-intro">
              <div>
                <h1 className="page-h1">Steam Accounts</h1>
                <p className="page-lead">
                  Uses Steam's remembered login tokens locally — zero passwords stored by Switchblade.
                </p>
              </div>
            </div>

            <div className="accounts-grid">
              {accounts.map((acc) => {
                const ownedGames = nonToolGames.filter(
                  (g) =>
                    g.assignedAccount?.toLowerCase() ===
                    acc.accountName.toLowerCase()
                );

                return (
                  <div
                    key={acc.steamId64}
                    className={`profile-card ${acc.isActive ? "active" : ""}`}
                  >
                    <div className="profile-top">
                      <div className="profile-avatar">
                        {acc.hasAvatar ? (
                          <img
                            src={steamArtUrl("avatar", acc.steamId64)}
                            alt=""
                            onError={(e) => {
                              (e.currentTarget as HTMLImageElement).style.display =
                                "none";
                            }}
                          />
                        ) : (
                          acc.personaName.slice(0, 2).toUpperCase()
                        )}
                      </div>

                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div className="profile-name">{acc.personaName}</div>
                        <div className="profile-handle">@{acc.accountName}</div>
                      </div>

                      {acc.isActive && (
                        <span className="tag good">
                          <span className="pulse-dot online" />
                          Active
                        </span>
                      )}
                    </div>

                    <div className="profile-thumbs">
                      {ownedGames.length === 0 ? (
                        <span className="profile-more" style={{ paddingLeft: 0 }}>
                          No installed games mapped yet
                        </span>
                      ) : (
                        <>
                          {ownedGames.slice(0, 4).map((g) => (
                            <div
                              key={g.appId}
                              className="profile-thumb"
                              title={g.name}
                            >
                              {g.hasHeader && (
                                <img
                                  src={steamArtUrl("header", g.appId)}
                                  alt={g.name}
                                />
                              )}
                            </div>
                          ))}
                          {ownedGames.length > 4 && (
                            <span className="profile-more">
                              +{ownedGames.length - 4} more
                            </span>
                          )}
                        </>
                      )}
                    </div>

                    <div className="profile-bottom">
                      <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                        <span className="tag accent">
                          {ownedGames.length} game{ownedGames.length === 1 ? "" : "s"}
                        </span>
                        <span className="tag">
                          {acc.rememberPassword ? "Session saved" : "Login needed"}
                        </span>
                      </div>

                      <div style={{ display: "flex", gap: 8 }}>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => {
                            setAccountFilter(acc.accountName);
                            setPage("games");
                          }}
                        >
                          Library
                        </button>
                        <button
                          type="button"
                          className={`btn btn-sm ${
                            acc.isActive ? "" : "btn-primary"
                          }`}
                          disabled={busy || acc.isActive}
                          onClick={() => handleSwitchAccount(acc.accountName)}
                        >
                          <ArrowLeftRight size={13} />
                          {acc.isActive ? "Signed in" : "Switch"}
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          </>
        )}

        {/* ======================== SHORTCUTS PAGE ======================== */}
        {page === "shortcuts" && (
          <div className="editorial-wrap">
            <div className="page-intro">
              <div>
                <h1 className="page-h1">Smart Shortcuts</h1>
                <p className="page-lead">
                  Launch directly from Windows Search or Desktop — runs pure headless Rust and exits immediately (0 MB RAM while gaming).
                </p>
              </div>
            </div>

            <div className="panel-card">
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 16,
                  flexWrap: "wrap",
                }}
              >
                <div>
                  <div style={{ fontSize: 16, fontWeight: 700 }}>
                    {shortcutGames.length} of {nonToolGames.length} games indexed
                  </div>
                  <div className="row-desc">{state?.startMenuDir}</div>
                </div>

                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    disabled={busy}
                    onClick={() => handleSyncAll(false)}
                  >
                    <Sparkles size={13} />
                    Sync All to Search
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    disabled={busy}
                    onClick={() => handleSyncAll(true)}
                  >
                    <Monitor size={13} />
                    + Desktop
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => invoke("open_folder", { which: "shortcuts" })}
                  >
                    <FolderOpen size={13} />
                    Folder
                  </button>
                  {shortcutGames.length > 0 && (
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      disabled={busy}
                      onClick={handleRemoveAllShortcuts}
                    >
                      <Trash2 size={13} />
                      Clear All
                    </button>
                  )}
                </div>
              </div>
            </div>

            {shortcutGames.length === 0 ? (
              <div className="empty-box">
                <h3>No smart shortcuts created yet</h3>
                <p>
                  Click <strong>Sync All to Search</strong> above to make every installed game launchable straight from Windows Search.
                </p>
              </div>
            ) : (
              <div className="shortcut-grid">
                {shortcutGames.map((g) => (
                  <div key={g.appId} className="shortcut-tile">
                    <div className="shortcut-tile-left">
                      <div className="shortcut-tile-art">
                        {g.hasHeader ? (
                          <img src={steamArtUrl("header", g.appId)} alt="" />
                        ) : (
                          <Gamepad2 size={16} />
                        )}
                      </div>
                      <div style={{ minWidth: 0 }}>
                        <div className="game-card-title">
                          {g.customName || g.name}
                        </div>
                        <div
                          style={{
                            display: "flex",
                            gap: 5,
                            marginTop: 4,
                            flexWrap: "wrap",
                          }}
                        >
                          <span className="tag">{g.assignedAccount || "Auto"}</span>
                          {g.startMenuShortcut && (
                            <span className="tag accent">Search</span>
                          )}
                          {g.desktopShortcut && <span className="tag">Desktop</span>}
                        </div>
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        disabled={busy}
                        onClick={() => handleLaunch(g)}
                      >
                        <Play size={12} fill="currentColor" />
                      </button>
                      <button
                        type="button"
                        className="icon-btn"
                        title="Remove shortcut"
                        onClick={() =>
                          updateGame(g, {
                            startMenuShortcut: false,
                            desktopShortcut: false,
                          })
                        }
                      >
                        <X size={14} />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* ======================== SETTINGS PAGE ======================== */}
        {page === "settings" && state && (
          <div className="editorial-wrap">
            <div className="page-intro">
              <div>
                <h1 className="page-h1">Settings</h1>
                <p className="page-lead">
                  Control background tray memory, Windows startup, and Steam shortcut behavior.
                </p>
              </div>
            </div>

            <div className="panel-card">
              <div className="row-item">
                <div>
                  <div className="row-title">Silent Steam switch (-silent)</div>
                  <div className="row-desc">
                    Signs into the new Steam account quietly in the background tray without popping up the main Steam window.
                  </div>
                </div>
                <Toggle
                  checked={state.config.silentSteamLaunch}
                  label="Silent Steam switch"
                  onChange={(v) => handleUpdateSettings({ silentSteamLaunch: v })}
                />
              </div>

              <div className="row-item">
                <div>
                  <div className="row-title">Keep in system tray when closed</div>
                  <div className="row-desc">
                    Destroys the UI window on close (0 MB WebView RAM) while keeping the ~5 MB native Rust right-click tray menu active.
                  </div>
                </div>
                <Toggle
                  checked={state.config.minimizeToTray}
                  label="Keep in tray"
                  onChange={(v) => handleUpdateSettings({ minimizeToTray: v })}
                />
              </div>

              <div className="row-item">
                <div>
                  <div className="row-title">Start silently with Windows</div>
                  <div className="row-desc">
                    Launches straight into the system tray on sign-in with no popup window.
                  </div>
                </div>
                <Toggle
                  checked={state.config.startWithWindows}
                  label="Start with Windows"
                  onChange={(v) => handleUpdateSettings({ startWithWindows: v })}
                />
              </div>

              <div className="row-item">
                <div>
                  <div className="row-title">Hide duplicate Steam shortcuts</div>
                  <div className="row-desc">
                    Backs up Steam's default .url shortcut whenever you enable a smart shortcut so Windows Search never shows duplicates.
                  </div>
                </div>
                <Toggle
                  checked={state.config.hideDuplicateSteamShortcuts}
                  label="Hide duplicates"
                  onChange={(v) =>
                    handleUpdateSettings({ hideDuplicateSteamShortcuts: v })
                  }
                />
              </div>

              <div className="row-item">
                <div>
                  <div className="row-title">Show Steam tools & runtimes</div>
                  <div className="row-desc">
                    Include SteamVR, Proton, and redistributables inside your Library.
                  </div>
                </div>
                <Toggle
                  checked={state.config.showTools}
                  label="Show tools"
                  onChange={(v) => handleUpdateSettings({ showTools: v })}
                />
              </div>
            </div>

            <div className="panel-card">
              <div className="row-item">
                <div>
                  <div className="row-title">Add Switchblade to Windows Search</div>
                  <div className="row-desc">
                    Creates a Start Menu shortcut for this launcher app itself.
                  </div>
                </div>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={async () => {
                    try {
                      const msg = await invoke<string>("create_app_start_menu_shortcut");
                      showToast(msg, "info");
                    } catch (err) {
                      showToast(String(err), "error");
                    }
                  }}
                >
                  <Sparkles size={13} />
                  Add to Start Menu
                </button>
              </div>

              <div className="row-item">
                <div>
                  <div className="row-title">Locations</div>
                  <div className="row-desc">
                    Steam: {state.status?.steamPath || "Not detected"}
                  </div>
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => invoke("open_folder", { which: "shortcuts" })}
                  >
                    <FolderOpen size={13} />
                    Shortcuts
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => invoke("open_folder", { which: "data" })}
                  >
                    <FolderOpen size={13} />
                    App Data
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => invoke("open_folder", { which: "steam" })}
                  >
                    <FolderOpen size={13} />
                    Steam
                  </button>
                </div>
              </div>

              <div className="row-item">
                <div>
                  <div className="row-title">Quit completely</div>
                  <div className="row-desc">
                    Closes both the UI and tray icon. Your Windows Search shortcuts still work anytime!
                  </div>
                </div>
                <button
                  type="button"
                  className="btn btn-danger btn-sm"
                  onClick={() => invoke("exit_app")}
                >
                  <Power size={13} />
                  Exit App
                </button>
              </div>
            </div>
          </div>
        )}
      </main>

      {/* ======================== SLIDE-OVER GAME INSPECTOR DRAWER ======================== */}
      {drawerOpen && selectedGame && (
        <>
          <div
            className="drawer-backdrop"
            onClick={() => setDrawerOpen(false)}
          />
          <aside className="drawer-panel">
            <div className="drawer-head">
              <div style={{ minWidth: 0 }}>
                <div className="drawer-title">
                  {selectedGame.customName || selectedGame.name}
                </div>
                <div className="drawer-sub">
                  AppID {selectedGame.appId} · {formatBytes(selectedGame.sizeOnDisk)}
                </div>
              </div>
              <button
                type="button"
                className="icon-btn"
                onClick={() => setDrawerOpen(false)}
              >
                <X size={16} />
              </button>
            </div>

            <div className="drawer-body">
              {selectedGame.hasHeader && (
                <div className="drawer-art-preview">
                  <img
                    src={steamArtUrl("header", selectedGame.appId)}
                    alt={selectedGame.name}
                  />
                </div>
              )}

              <div>
                <div className="field-label">Assigned Steam Account</div>
                <select
                  className="select"
                  value={
                    selectedGame.isCustomAssignment
                      ? selectedGame.assignedAccount ?? ""
                      : "__auto__"
                  }
                  onChange={(e) => {
                    const val = e.target.value;
                    updateGame(selectedGame, {
                      accountName: val === "__auto__" ? null : val,
                    });
                  }}
                >
                  <option value="__auto__">
                    Auto-detected ({selectedGame.lastOwnerAccount || "none"})
                  </option>
                  {accounts.map((acc) => (
                    <option key={acc.steamId64} value={acc.accountName}>
                      {acc.accountName} — {acc.personaName}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <div className="field-label">Windows Search Nickname</div>
                <div style={{ display: "flex", gap: 8 }}>
                  <input
                    className="input"
                    placeholder={selectedGame.name}
                    value={customNameDraft}
                    onChange={(e) => setCustomNameDraft(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        updateGame(selectedGame, { customName: customNameDraft });
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="btn btn-sm"
                    style={{ height: 36 }}
                    disabled={customNameDraft === (selectedGame.customName ?? "")}
                    onClick={() =>
                      updateGame(selectedGame, { customName: customNameDraft })
                    }
                  >
                    Save
                  </button>
                </div>
              </div>

              <div className="panel-card" style={{ padding: "14px 16px" }}>
                <div className="row-item">
                  <div>
                    <div className="row-title">Windows Search</div>
                    <div className="row-desc">
                      Press Win and type "{selectedGame.customName || selectedGame.name}"
                    </div>
                  </div>
                  <Toggle
                    checked={selectedGame.startMenuShortcut}
                    label="Windows Search"
                    onChange={(v) =>
                      updateGame(selectedGame, { startMenuShortcut: v })
                    }
                  />
                </div>

                <div className="row-item">
                  <div>
                    <div className="row-title">Desktop Shortcut</div>
                    <div className="row-desc">Smart icon on your Desktop</div>
                  </div>
                  <Toggle
                    checked={selectedGame.desktopShortcut}
                    label="Desktop"
                    onChange={(v) =>
                      updateGame(selectedGame, { desktopShortcut: v })
                    }
                  />
                </div>

                <div className="row-item">
                  <div>
                    <div className="row-title">Pin to Tray Menu</div>
                    <div className="row-desc">
                      Appears in right-click Quick Launch
                    </div>
                  </div>
                  <Toggle
                    checked={selectedGame.pinnedToTray}
                    label="Pin to tray"
                    onChange={(v) =>
                      updateGame(selectedGame, { pinnedToTray: v })
                    }
                  />
                </div>
              </div>

              <button
                type="button"
                className="btn btn-primary btn-play-lg"
                style={{ width: "100%", marginTop: "auto" }}
                disabled={busy || !selectedGame.assignedAccount}
                onClick={() => handleLaunch(selectedGame)}
              >
                <Play size={16} fill="currentColor" />
                {heroSameAccount
                  ? `Play on ${selectedGame.assignedAccount}`
                  : `Switch to ${selectedGame.assignedAccount} & Play`}
              </button>
            </div>
          </aside>
        </>
      )}

      {/* Floating Bottom Toast */}
      {toast && (
        <div className={`floating-toast ${toast.kind}`}>
          {toast.kind === "busy" && <Loader2 size={15} className="spin" />}
          {toast.kind === "info" && <CheckCircle2 size={15} color="var(--good)" />}
          {toast.kind === "error" && <AlertCircle size={15} />}
          <span>{toast.text}</span>
        </div>
      )}
    </div>
  );
}

export default App;
