import { FormEvent, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-shell";
import { api } from "../lib/api";

interface Props {
  onClose: () => void;
}

export function SyncPanel({ onClose }: Props) {
  const [linked, setLinked] = useState(false);
  const [clientId, setClientId] = useState(
    () => localStorage.getItem("relay.google.clientId") ?? "",
  );
  const [clientSecret, setClientSecret] = useState(
    () => localStorage.getItem("relay.google.clientSecret") ?? "",
  );
  const [passphrase, setPassphrase] = useState("");
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void api.googleLinked().then(setLinked).catch(() => setLinked(false));
  }, []);

  async function link(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError("");
    setStatus("Opening Google… approve access, then return here.");
    try {
      localStorage.setItem("relay.google.clientId", clientId);
      localStorage.setItem("relay.google.clientSecret", clientSecret);
      const url = await api.googleAuthUrl(clientId, clientSecret);
      await open(url);
      await api.googleCompleteOauth(clientId, clientSecret);
      setLinked(true);
      setStatus("Google Drive linked.");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setStatus("");
    } finally {
      setBusy(false);
    }
  }

  async function upload() {
    setBusy(true);
    setError("");
    try {
      await api.googleUpload();
      setStatus("Encrypted vault uploaded to Drive.");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function download() {
    setBusy(true);
    setError("");
    try {
      await api.googleDownload(passphrase);
      setStatus("Backup restored. Reloading hosts…");
      window.location.reload();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function unlink() {
    await api.googleUnlink();
    setLinked(false);
    setStatus("Unlinked.");
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h3>Google Drive backup</h3>
        <p style={{ color: "var(--muted)", marginTop: 0 }}>
          Only an encrypted vault blob is stored. Google never sees host
          passwords in plaintext. Create an OAuth Desktop client in Google
          Cloud and set redirect URI to{" "}
          <code>http://127.0.0.1:17843/callback</code>.
        </p>

        {!linked ? (
          <form className="form-grid" onSubmit={link}>
            <label className="field">
              Client ID
              <input
                value={clientId}
                onChange={(e) => setClientId(e.target.value)}
                required
              />
            </label>
            <label className="field">
              Client secret
              <input
                type="password"
                value={clientSecret}
                onChange={(e) => setClientSecret(e.target.value)}
                required
              />
            </label>
            <div className="form-actions">
              <button type="button" className="ghost" onClick={onClose}>
                Close
              </button>
              <button className="primary" type="submit" disabled={busy}>
                Link Google
              </button>
            </div>
          </form>
        ) : (
          <div className="form-grid">
            <div style={{ color: "var(--ok)" }}>Drive linked</div>
            <button type="button" className="primary" onClick={() => void upload()} disabled={busy}>
              Upload backup
            </button>
            <label className="field">
              Passphrase to restore
              <input
                type="password"
                value={passphrase}
                onChange={(e) => setPassphrase(e.target.value)}
              />
            </label>
            <button
              type="button"
              onClick={() => void download()}
              disabled={busy || !passphrase}
            >
              Download & restore
            </button>
            <button type="button" className="danger" onClick={() => void unlink()}>
              Unlink
            </button>
            <div className="form-actions">
              <button type="button" className="ghost" onClick={onClose}>
                Close
              </button>
            </div>
          </div>
        )}
        {status && <div style={{ marginTop: "0.75rem", color: "var(--teal)" }}>{status}</div>}
        {error && <div className="error">{error}</div>}
      </div>
    </div>
  );
}
