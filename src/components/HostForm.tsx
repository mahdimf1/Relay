import { FormEvent, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import {
  api,
  AuthMethod,
  Host,
  HostInput,
  ListeningPort,
  Protocol,
} from "../lib/api";

interface Props {
  initial?: Host | null;
  onClose: () => void;
  onSaved: (host: Host) => void;
}

const DEFAULT_PORTS: Record<Protocol, number> = {
  ssh: 22,
  telnet: 23,
  rdp: 3389,
};

export function HostForm({ initial, onClose, onSaved }: Props) {
  const [protocol, setProtocol] = useState<Protocol>(
    initial?.protocol ?? "ssh",
  );
  const [name, setName] = useState(initial?.name ?? "");
  const [host, setHost] = useState(initial?.host ?? "");
  const [port, setPort] = useState(
    initial?.port ?? DEFAULT_PORTS[initial?.protocol ?? "ssh"],
  );
  const [username, setUsername] = useState(initial?.username ?? "root");
  const [domain, setDomain] = useState(initial?.domain ?? "");
  const [group, setGroup] = useState(initial?.group ?? "");
  const [tags, setTags] = useState((initial?.tags ?? []).join(", "));
  const [notes, setNotes] = useState(initial?.notes ?? "");
  const [authType, setAuthType] = useState<"password" | "privateKey">(
    initial?.auth.type === "privateKey" ? "privateKey" : "password",
  );
  const [password, setPassword] = useState(
    initial?.auth.type === "password" ? initial.auth.password : "",
  );
  const [privateKey, setPrivateKey] = useState(
    initial?.auth.type === "privateKey" ? initial.auth.privateKey : "",
  );
  const [keyPass, setKeyPass] = useState(
    initial?.auth.type === "privateKey" ? initial.auth.passphrase ?? "" : "",
  );
  const [localPorts, setLocalPorts] = useState<ListeningPort[]>([]);
  const [remotePorts, setRemotePorts] = useState<number[]>([]);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (protocol !== "telnet") return;
    void api
      .listListeningPorts()
      .then(setLocalPorts)
      .catch(() => setLocalPorts([]));
  }, [protocol]);

  function onProtocolChange(p: Protocol) {
    setProtocol(p);
    if (!initial) setPort(DEFAULT_PORTS[p]);
    if (p !== "ssh" && authType === "privateKey") setAuthType("password");
    if (p === "telnet" && username === "root") setUsername("");
  }

  async function pickKeyFile() {
    try {
      const selected = await open({
        multiple: false,
        filters: [
          { name: "SSH key", extensions: ["pem", "key", "pub", "*"] },
          { name: "All", extensions: ["*"] },
        ],
      });
      if (!selected || Array.isArray(selected)) return;
      const text = await invoke<string>("read_local_file", { path: selected });
      setPrivateKey(text);
      setAuthType("privateKey");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function scanRemote() {
    setScanning(true);
    setError("");
    try {
      const ports = await api.scanHostPorts(host);
      setRemotePorts(ports);
      if (!ports.length) setError("No open ports found on that host (common range).");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setScanning(false);
    }
  }

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      const auth: AuthMethod =
        protocol === "ssh" && authType === "privateKey"
          ? {
              type: "privateKey",
              privateKey,
              passphrase: keyPass || null,
            }
          : { type: "password", password };
      const input: HostInput = {
        id: initial?.id,
        name: name || host,
        host: host.replace(/:+$/, ""),
        port: Number(port) || DEFAULT_PORTS[protocol],
        username,
        auth,
        protocol,
        domain: protocol === "rdp" ? domain || null : null,
        group: group || null,
        tags: tags
          .split(",")
          .map((t) => t.trim())
          .filter(Boolean),
        notes: notes || null,
      };
      const saved = await api.upsertHost(input);
      onSaved(saved);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h3>{initial ? "Edit host" : "New host"}</h3>
        <form className="form-grid" onSubmit={submit}>
          <label className="field">
            Protocol
            <select
              value={protocol}
              onChange={(e) => onProtocolChange(e.target.value as Protocol)}
            >
              <option value="ssh">SSH / SFTP</option>
              <option value="telnet">Telnet</option>
              <option value="rdp">RDP</option>
            </select>
          </label>
          <label className="field">
            Display name
            <input value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <div className="form-row">
            <label className="field">
              Host / IP
              <input
                value={host}
                onChange={(e) => setHost(e.target.value)}
                required
              />
            </label>
            <label className="field">
              Port
              <input
                type="number"
                value={port}
                onChange={(e) => setPort(Number(e.target.value))}
              />
            </label>
          </div>

          {protocol === "telnet" && (
            <div className="port-picker">
              <div className="form-actions" style={{ marginTop: 0, justifyContent: "space-between" }}>
                <span style={{ color: "var(--muted)", fontSize: "0.75rem" }}>
                  Listening on this machine
                </span>
                <button
                  type="button"
                  onClick={() => void scanRemote()}
                  disabled={scanning || !host.trim()}
                >
                  {scanning ? "Scanning…" : "Scan host ports"}
                </button>
              </div>
              <div className="port-chips">
                {localPorts.map((p) => (
                  <button
                    key={`l-${p.address}-${p.port}`}
                    type="button"
                    className={`chip ${port === p.port ? "active" : ""}`}
                    onClick={() => {
                      setPort(p.port);
                      if (!host.trim()) {
                        const a = p.address;
                        const local =
                          a === "0.0.0.0" ||
                          a === ":::" ||
                          a === "::" ||
                          a.startsWith("127.");
                        setHost(local ? "127.0.0.1" : a.replace(/^\[|\]$/g, ""));
                      }
                    }}
                    title={`${p.address} ${p.state}`}
                  >
                    {p.port}
                  </button>
                ))}
                {!localPorts.length && (
                  <span style={{ color: "var(--muted)", fontSize: "0.75rem" }}>
                    No local LISTEN ports found
                  </span>
                )}
              </div>
              {!!remotePorts.length && (
                <>
                  <span style={{ color: "var(--muted)", fontSize: "0.75rem" }}>
                    Open on {host}
                  </span>
                  <div className="port-chips">
                    {remotePorts.map((p) => (
                      <button
                        key={`r-${p}`}
                        type="button"
                        className={`chip ${port === p ? "active" : ""}`}
                        onClick={() => setPort(p)}
                      >
                        {p}
                      </button>
                    ))}
                  </div>
                </>
              )}
            </div>
          )}

          <label className="field">
            Username
            <input
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              required={protocol !== "telnet"}
            />
          </label>

          {protocol === "rdp" && (
            <label className="field">
              Domain (optional)
              <input
                value={domain}
                onChange={(e) => setDomain(e.target.value)}
                placeholder="CORP / example.local"
              />
            </label>
          )}

          {protocol === "ssh" && (
            <label className="field">
              Auth
              <select
                value={authType}
                onChange={(e) =>
                  setAuthType(e.target.value as "password" | "privateKey")
                }
              >
                <option value="password">Password</option>
                <option value="privateKey">SSH private key</option>
              </select>
            </label>
          )}
          {(protocol !== "ssh" || authType === "password") && (
            <label className="field">
              Password {protocol === "telnet" ? "(optional)" : ""}
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required={protocol === "rdp" && !initial}
              />
            </label>
          )}
          {protocol === "ssh" && authType === "privateKey" && (
            <>
              <div className="form-actions" style={{ marginTop: 0 }}>
                <button type="button" onClick={() => void pickKeyFile()}>
                  Load key file…
                </button>
              </div>
              <label className="field">
                Private key (PEM / OpenSSH)
                <textarea
                  rows={5}
                  value={privateKey}
                  onChange={(e) => setPrivateKey(e.target.value)}
                  required={!initial}
                  placeholder="-----BEGIN OPENSSH PRIVATE KEY-----"
                />
              </label>
              <label className="field">
                Key passphrase (optional)
                <input
                  type="password"
                  value={keyPass}
                  onChange={(e) => setKeyPass(e.target.value)}
                />
              </label>
            </>
          )}
          {protocol === "rdp" && (
            <p style={{ color: "var(--muted)", margin: 0, fontSize: "0.75rem" }}>
              Opens an in-app RDP desktop (IronRDP). Domain is optional.
            </p>
          )}
          <div className="form-row">
            <label className="field">
              Group
              <input value={group} onChange={(e) => setGroup(e.target.value)} />
            </label>
            <label className="field">
              Tags (comma)
              <input value={tags} onChange={(e) => setTags(e.target.value)} />
            </label>
          </div>
          <label className="field">
            Notes
            <textarea
              rows={2}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </label>
          {error && <div className="error">{error}</div>}
          <div className="form-actions">
            <button type="button" className="ghost" onClick={onClose}>
              Cancel
            </button>
            <button className="primary" type="submit" disabled={busy}>
              {busy ? "…" : "Save"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
