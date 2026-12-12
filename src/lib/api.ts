import { invoke } from "@tauri-apps/api/core";

export type Protocol = "ssh" | "telnet" | "rdp";

export type AuthMethod =
  | { type: "password"; password: string }
  | { type: "privateKey"; privateKey: string; passphrase?: string | null };

export interface Host {
  id: string;
  name: string;
  host: string;
  port: number;
  username: string;
  auth: AuthMethod;
  protocol?: Protocol;
  domain?: string | null;
  group?: string | null;
  tags: string[];
  notes?: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface HostInput {
  id?: string;
  name: string;
  host: string;
  port: number;
  username: string;
  auth: AuthMethod;
  protocol?: Protocol;
  domain?: string | null;
  group?: string | null;
  tags?: string[];
  notes?: string | null;
}

export interface ListeningPort {
  port: number;
  address: string;
  state: string;
}

export interface SessionInfo {
  id: string;
  hostId: string;
  label: string;
  protocol?: string;
}

export interface SftpEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  modified?: number | null;
}

export interface VaultStatus {
  initialized: boolean;
  unlocked: boolean;
}

export const api = {
  vaultStatus: () => invoke<VaultStatus>("vault_status"),
  vaultInitialize: (passphrase: string) =>
    invoke<void>("vault_initialize", { passphrase }),
  vaultUnlock: (passphrase: string) => invoke<void>("vault_unlock", { passphrase }),
  vaultLock: () => invoke<void>("vault_lock"),
  listHosts: () => invoke<Host[]>("list_hosts"),
  upsertHost: (input: HostInput) => invoke<Host>("upsert_host", { input }),
  deleteHost: (id: string) => invoke<void>("delete_host", { id }),
  connectSsh: (hostId: string, rdpQuality?: string) =>
    invoke<SessionInfo>("connect_ssh", { hostId, rdpQuality: rdpQuality ?? null }),
  sshWrite: (sessionId: string, data: string) =>
    invoke<void>("ssh_write", { sessionId, data }),
  sshResize: (sessionId: string, cols: number, rows: number) =>
    invoke<void>("ssh_resize", { sessionId, cols, rows }),
  sshDisconnect: (sessionId: string) =>
    invoke<void>("ssh_disconnect", { sessionId }),
  listSessions: () => invoke<SessionInfo[]>("list_sessions"),
  sftpList: (sessionId: string, path: string) =>
    invoke<SftpEntry[]>("sftp_list", { sessionId, path }),
  sftpDownload: (sessionId: string, path: string) =>
    invoke<string>("sftp_download", { sessionId, path }),
  sftpUpload: (sessionId: string, path: string, dataB64: string) =>
    invoke<void>("sftp_upload", { sessionId, path, dataB64 }),
  sftpRemove: (sessionId: string, path: string, isDir: boolean) =>
    invoke<void>("sftp_remove", { sessionId, path, isDir }),
  sftpRename: (sessionId: string, from: string, to: string) =>
    invoke<void>("sftp_rename", { sessionId, from, to }),
  sftpMkdir: (sessionId: string, path: string) =>
    invoke<void>("sftp_mkdir", { sessionId, path }),
  googleAuthUrl: (clientId: string, clientSecret: string) =>
    invoke<string>("google_auth_url", { cfg: { clientId, clientSecret } }),
  googleCompleteOauth: (clientId: string, clientSecret: string) =>
    invoke<boolean>("google_complete_oauth", { cfg: { clientId, clientSecret } }),
  googleUpload: () => invoke<void>("google_upload"),
  googleDownload: (passphrase: string) =>
    invoke<void>("google_download", { passphrase }),
  googleUnlink: () => invoke<void>("google_unlink"),
  googleLinked: () => invoke<boolean>("google_linked"),
  listListeningPorts: () => invoke<ListeningPort[]>("list_listening_ports"),
  scanHostPorts: (host: string) => invoke<number[]>("scan_host_ports", { host }),
  rdpInput: (sessionId: string, event: RdpInputEvent) =>
    invoke<void>("rdp_input", { sessionId, event }),
  rdpSetQuality: (sessionId: string, quality: string) =>
    invoke<void>("rdp_set_quality", { sessionId, quality }),
};

export type RdpInputEvent =
  | { type: "mouseMove"; x: number; y: number }
  | { type: "mouseDown"; button: number; x: number; y: number }
  | { type: "mouseUp"; button: number; x: number; y: number }
  | { type: "wheel"; x: number; y: number; deltaY: number }
  | { type: "keyDown"; code: string; key: string }
  | { type: "keyUp"; code: string; key: string }
  | { type: "cad" };
