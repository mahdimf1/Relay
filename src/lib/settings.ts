export interface AppSettings {
  uiFontSize: number;
  terminalFontSize: number;
  accent: string;
  terminalBg: string;
  terminalFg: string;
  terminalCursor: string;
}

const KEY = "relay.settings";

export const defaultSettings: AppSettings = {
  uiFontSize: 16,
  terminalFontSize: 16,
  accent: "#2dd4bf",
  terminalBg: "#07090c",
  terminalFg: "#e8ecef",
  terminalCursor: "#2dd4bf",
};

export function loadSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return { ...defaultSettings };
    return { ...defaultSettings, ...JSON.parse(raw) };
  } catch {
    return { ...defaultSettings };
  }
}

export function saveSettings(s: AppSettings) {
  localStorage.setItem(KEY, JSON.stringify(s));
  applySettings(s);
  window.dispatchEvent(new CustomEvent("relay-settings", { detail: s }));
}

export function applySettings(s: AppSettings) {
  const root = document.documentElement;
  root.style.setProperty("--font-size", `${s.uiFontSize}px`);
  root.style.setProperty("--teal", s.accent);
  root.style.setProperty("--term-bg", s.terminalBg);
  root.style.setProperty("--term-fg", s.terminalFg);
  root.style.setProperty("--term-cursor", s.terminalCursor);
  root.style.setProperty("--term-font-size", `${s.terminalFontSize}px`);
}
