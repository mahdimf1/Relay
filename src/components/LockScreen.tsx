import { FormEvent, useState } from "react";
import { api } from "../lib/api";

interface Props {
  initialized: boolean;
  onUnlocked: () => void;
}

export function LockScreen({ initialized, onUnlocked }: Props) {
  const [passphrase, setPassphrase] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError("");
    setBusy(true);
    try {
      if (!initialized) {
        if (passphrase.length < 8) {
          throw new Error("Passphrase must be at least 8 characters");
        }
        if (passphrase !== confirm) {
          throw new Error("Passphrases do not match");
        }
        await api.vaultInitialize(passphrase);
      } else {
        await api.vaultUnlock(passphrase);
      }
      onUnlocked();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="lock-screen">
      <div className="lock-card">
        <h1>Relay</h1>
        <p>
          {initialized
            ? "Unlock your encrypted host vault."
            : "Create a master passphrase. It encrypts every host and key on this device."}
        </p>
        <form onSubmit={submit}>
          <label className="field">
            Master passphrase
            <input
              type="password"
              autoFocus
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
              required
            />
          </label>
          {!initialized && (
            <label className="field">
              Confirm passphrase
              <input
                type="password"
                value={confirm}
                onChange={(e) => setConfirm(e.target.value)}
                required
              />
            </label>
          )}
          {error && <div className="error">{error}</div>}
          <button className="primary" type="submit" disabled={busy}>
            {busy ? "…" : initialized ? "Unlock" : "Create vault"}
          </button>
        </form>
      </div>
    </div>
  );
}
