import { useCallback, useEffect, useState } from "react";
import { api, SftpEntry } from "../lib/api";

interface Props {
  sessionId: string;
}

function formatSize(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(1)} MB`;
}

export function SftpBrowser({ sessionId }: Props) {
  const [path, setPath] = useState("/");
  const [entries, setEntries] = useState<SftpEntry[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    async (p: string) => {
      setBusy(true);
      setError("");
      try {
        const list = await api.sftpList(sessionId, p);
        setEntries(list);
        setPath(p);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setBusy(false);
      }
    },
    [sessionId],
  );

  useEffect(() => {
    void load("/");
  }, [load]);

  function goUp() {
    if (path === "/") return;
    const parts = path.replace(/\/+$/, "").split("/");
    parts.pop();
    void load(parts.join("/") || "/");
  }

  async function openEntry(entry: SftpEntry) {
    if (entry.isDir) {
      void load(entry.path);
      return;
    }
    try {
      const b64 = await api.sftpDownload(sessionId, entry.path);
      const bin = atob(b64);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const blob = new Blob([bytes]);
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = entry.name;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function onUpload(file: File) {
    const buf = await file.arrayBuffer();
    const bytes = new Uint8Array(buf);
    let binary = "";
    bytes.forEach((b) => {
      binary += String.fromCharCode(b);
    });
    const b64 = btoa(binary);
    const remote = path.endsWith("/")
      ? `${path}${file.name}`
      : `${path}/${file.name}`;
    try {
      await api.sftpUpload(sessionId, remote, b64);
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function remove(entry: SftpEntry) {
    if (!confirm(`Delete ${entry.name}?`)) return;
    try {
      await api.sftpRemove(sessionId, entry.path, entry.isDir);
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function mkdir() {
    const name = prompt("Folder name");
    if (!name) return;
    const remote = path.endsWith("/") ? `${path}${name}` : `${path}/${name}`;
    try {
      await api.sftpMkdir(sessionId, remote);
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  return (
    <div className="sftp">
      <div className="sftp-path">
        <button type="button" onClick={goUp}>
          Up
        </button>
        <input value={path} onChange={(e) => setPath(e.target.value)} />
        <button type="button" onClick={() => void load(path)} disabled={busy}>
          Go
        </button>
        <button type="button" onClick={() => void mkdir()}>
          New folder
        </button>
        <label className="field" style={{ width: "auto", margin: 0 }}>
          <span style={{ display: "none" }}>Upload</span>
          <input
            type="file"
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void onUpload(f);
              e.target.value = "";
            }}
          />
        </label>
      </div>
      {error && <div className="error">{error}</div>}
      <div className="sftp-table">
        {entries.map((entry) => (
          <div
            key={entry.path}
            className="sftp-row"
            onDoubleClick={() => void openEntry(entry)}
          >
            <span className={entry.isDir ? "dir" : ""}>
              {entry.isDir ? "📁 " : "📄 "}
              {entry.name}
            </span>
            <span>{entry.isDir ? "—" : formatSize(entry.size)}</span>
            <span>
              <button
                type="button"
                className="ghost"
                onClick={(e) => {
                  e.stopPropagation();
                  void openEntry(entry);
                }}
              >
                {entry.isDir ? "Open" : "Get"}
              </button>
              <button
                type="button"
                className="ghost danger"
                onClick={(e) => {
                  e.stopPropagation();
                  void remove(entry);
                }}
              >
                Del
              </button>
            </span>
          </div>
        ))}
        {!entries.length && !busy && (
          <div className="sftp-row" style={{ cursor: "default" }}>
            <span>Empty directory</span>
          </div>
        )}
      </div>
    </div>
  );
}
