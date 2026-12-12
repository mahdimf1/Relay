import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, Host, SessionInfo } from "./lib/api";
import { LockScreen } from "./components/LockScreen";
import { HostForm } from "./components/HostForm";
import { TerminalView } from "./components/TerminalView";
import { RdpView } from "./components/RdpView";
import { SftpBrowser } from "./components/SftpBrowser";
import { SyncPanel } from "./components/SyncPanel";
import { SettingsPanel } from "./components/SettingsPanel";
import { loadRdpPrefs } from "./lib/rdpPrefs";

type Panel = "terminal" | "sftp";

export default function App() {
  const [ready, setReady] = useState(false);
  const [initialized, setInitialized] = useState(false);
  const [unlocked, setUnlocked] = useState(false);
  const [hosts, setHosts] = useState<Host[]>([]);
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [sessions, setSessions] = useState<SessionInfo[]>([]);
  const [activeSession, setActiveSession] = useState<string | null>(null);
  const [panel, setPanel] = useState<Panel>("terminal");
  const [showForm, setShowForm] = useState(false);
  const [editHost, setEditHost] = useState<Host | null>(null);
  const [showSync, setShowSync] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState("");

  const refreshHosts = useCallback(async () => {
    const list = await api.listHosts();
    setHosts(list);
  }, []);

  useEffect(() => {
    void (async () => {
      try {
        const status = await api.vaultStatus();
        setInitialized(status.initialized);
        setUnlocked(status.unlocked);
        if (status.unlocked) {
          await refreshHosts();
          setSessions(await api.listSessions());
        }
      } catch {
        /* first launch / non-tauri preview */
      } finally {
        setReady(true);
      }
    })();
  }, [refreshHosts]);

  useEffect(() => {
    const un = listen<{ sessionId: string }>("ssh://closed", (e) => {
      setSessions((prev) => prev.filter((s) => s.id !== e.payload.sessionId));
      setActiveSession((cur) =>
        cur === e.payload.sessionId ? null : cur,
      );
    });
    return () => {
      void un.then((fn) => fn());
    };
  }, []);

  async function onUnlocked() {
    setUnlocked(true);
    setInitialized(true);
    await refreshHosts();
  }

  async function connect(host: Host) {
    setConnecting(true);
    setError("");
    try {
      const quality =
        (host.protocol ?? "ssh") === "rdp" ? loadRdpPrefs().quality : undefined;
      const session = await api.connectSsh(host.id, quality);
      setSessions((prev) => [...prev, session]);
      setActiveSession(session.id);
      setPanel("terminal");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setConnecting(false);
    }
  }

  async function closeSession(id: string) {
    try {
      await api.sshDisconnect(id);
    } catch {
      /* already gone */
    }
    setSessions((prev) => prev.filter((s) => s.id !== id));
    setActiveSession((cur) => {
      if (cur !== id) return cur;
      const rest = sessions.filter((s) => s.id !== id);
      return rest[rest.length - 1]?.id ?? null;
    });
  }

  async function removeHost(host: Host) {
    if (!confirm(`Delete ${host.name}?`)) return;
    await api.deleteHost(host.id);
    await refreshHosts();
    if (selectedId === host.id) setSelectedId(null);
  }

  const filtered = hosts.filter((h) => {
    const q = query.toLowerCase();
    if (!q) return true;
    return (
      h.name.toLowerCase().includes(q) ||
      h.host.toLowerCase().includes(q) ||
      h.username.toLowerCase().includes(q) ||
      (h.group ?? "").toLowerCase().includes(q) ||
      h.tags.some((t) => t.toLowerCase().includes(q))
    );
  });

  if (!ready) {
    return (
      <div className="lock-screen">
        <div className="lock-card">
          <h1>Relay</h1>
          <p>Starting…</p>
        </div>
      </div>
    );
  }

  if (!unlocked) {
    return (
      <LockScreen initialized={initialized} onUnlocked={() => void onUnlocked()} />
    );
  }

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-row">
            <img className="brand-mark" src="/relay-icon.png" alt="" />
            <h1>Relay</h1>
          </div>
          <p>SSH · Telnet · RDP · SFTP</p>
        </div>
        <div className="sidebar-tools">
          <input
            placeholder="Search hosts"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <button
            type="button"
            className="primary"
            onClick={() => {
              setEditHost(null);
              setShowForm(true);
            }}
            title="New host"
          >
            +
          </button>
        </div>
        <div className="host-list">
          {filtered.map((host, i) => (
            <button
              key={host.id}
              type="button"
              className={`host-item ${selectedId === host.id ? "active" : ""}`}
              style={{ animationDelay: `${i * 30}ms` }}
              onClick={() => setSelectedId(host.id)}
              onDoubleClick={() => void connect(host)}
            >
              <span className="name">
                {(host.protocol ?? "ssh").toUpperCase()} · {host.name}
              </span>
              <span className="meta">
                {host.username ? `${host.username}@` : ""}
                {host.host.replace(/:+$/, "")}:{host.port}
                {host.domain ? ` · ${host.domain}` : ""}
                {host.group ? ` · ${host.group}` : ""}
              </span>
            </button>
          ))}
          {!filtered.length && (
            <div className="empty-state" style={{ padding: "1rem" }}>
              <p>No hosts yet. Add one to connect.</p>
            </div>
          )}
        </div>
        <div className="sidebar-actions">
          {selectedId && (
            <>
              <button
                type="button"
                className="primary span-2"
                disabled={connecting}
                onClick={() => {
                  const h = hosts.find((x) => x.id === selectedId);
                  if (h) void connect(h);
                }}
              >
                {connecting ? "…" : "Connect"}
              </button>
              <button
                type="button"
                onClick={() => {
                  const h = hosts.find((x) => x.id === selectedId) ?? null;
                  setEditHost(h);
                  setShowForm(true);
                }}
              >
                Edit
              </button>
              <button
                type="button"
                className="danger"
                onClick={() => {
                  const h = hosts.find((x) => x.id === selectedId);
                  if (h) void removeHost(h);
                }}
              >
                Del
              </button>
            </>
          )}
          <button type="button" className="ghost" onClick={() => setShowSettings(true)}>
            Settings
          </button>
          <button type="button" className="ghost" onClick={() => setShowSync(true)}>
            Sync
          </button>
          <button
            type="button"
            className="ghost span-2"
            onClick={() => {
              void api.vaultLock();
              setUnlocked(false);
            }}
          >
            Lock
          </button>
        </div>
        <div className="sync-banner">
          <span className="status-dot" />
          Vault unlocked locally
        </div>
      </aside>

      <main className="main">
        <div className="tabs">
          {sessions.map((s) => (
            <div
              key={s.id}
              className={`tab ${activeSession === s.id ? "active" : ""}`}
              onClick={() => setActiveSession(s.id)}
              role="tab"
            >
              {s.label}
              <button
                type="button"
                className="x"
                onClick={(e) => {
                  e.stopPropagation();
                  void closeSession(s.id);
                }}
              >
                ×
              </button>
            </div>
          ))}
          {!sessions.length && (
            <span style={{ color: "var(--muted)", padding: "0.35rem" }}>
              No open sessions
            </span>
          )}
        </div>

        {activeSession ? (
          <div className="workspace">
            <div className="panel-bar">
              <button
                type="button"
                className={`chip ${panel === "terminal" ? "active" : ""}`}
                onClick={() => setPanel("terminal")}
              >
                {sessions.find((x) => x.id === activeSession)?.protocol === "rdp"
                  ? "Desktop"
                  : "Terminal"}
              </button>
              {sessions.find((x) => x.id === activeSession)?.protocol ===
                "ssh" && (
                <button
                  type="button"
                  className={`chip ${panel === "sftp" ? "active" : ""}`}
                  onClick={() => setPanel("sftp")}
                >
                  SFTP
                </button>
              )}
            </div>
            {sessions.map((s) => (
              <div
                key={s.id}
                style={{
                  display: activeSession === s.id ? "flex" : "none",
                  flex: 1,
                  minHeight: 0,
                  flexDirection: "column",
                }}
              >
                {s.protocol === "rdp" ? (
                  <RdpView
                    sessionId={s.id}
                    active={activeSession === s.id && panel === "terminal"}
                  />
                ) : (
                  <TerminalView
                    sessionId={s.id}
                    active={activeSession === s.id && panel === "terminal"}
                  />
                )}
                {activeSession === s.id &&
                  panel === "sftp" &&
                  s.protocol === "ssh" && <SftpBrowser sessionId={s.id} />}
              </div>
            ))}
          </div>
        ) : (
          <div className="empty-state">
            <div>
              <h2>Ready when you are</h2>
              <p>Double-click a host or press Connect to open a session.</p>
              {error && <p className="error">{error}</p>}
            </div>
          </div>
        )}
        {error && activeSession && (
          <div className="sync-banner">
            <span className="error">{error}</span>
          </div>
        )}
      </main>

      {showForm && (
        <HostForm
          initial={editHost}
          onClose={() => setShowForm(false)}
          onSaved={() => void refreshHosts()}
        />
      )}
      {showSync && <SyncPanel onClose={() => setShowSync(false)} />}
      {showSettings && <SettingsPanel onClose={() => setShowSettings(false)} />}
    </div>
  );
}
