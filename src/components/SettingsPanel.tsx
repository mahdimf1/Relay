import { useState } from "react";
import {
  AppSettings,
  defaultSettings,
  loadSettings,
  saveSettings,
} from "../lib/settings";

interface Props {
  onClose: () => void;
}

export function SettingsPanel({ onClose }: Props) {
  const [s, setS] = useState<AppSettings>(() => loadSettings());

  function patch(p: Partial<AppSettings>) {
    setS((prev) => ({ ...prev, ...p }));
  }

  function save() {
    saveSettings(s);
    onClose();
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h3>Settings</h3>
        <div className="form-grid">
          <label className="field">
            UI font size ({s.uiFontSize}px) — Vazirmatn
            <input
              type="range"
              min={12}
              max={22}
              value={s.uiFontSize}
              onChange={(e) => patch({ uiFontSize: Number(e.target.value) })}
            />
          </label>
          <label className="field">
            Terminal font size ({s.terminalFontSize}px)
            <input
              type="range"
              min={12}
              max={24}
              value={s.terminalFontSize}
              onChange={(e) =>
                patch({ terminalFontSize: Number(e.target.value) })
              }
            />
          </label>
          <div className="form-row">
            <label className="field">
              Accent
              <input
                type="color"
                value={s.accent}
                onChange={(e) => patch({ accent: e.target.value })}
              />
            </label>
            <label className="field">
              Terminal cursor
              <input
                type="color"
                value={s.terminalCursor}
                onChange={(e) => patch({ terminalCursor: e.target.value })}
              />
            </label>
          </div>
          <div className="form-row">
            <label className="field">
              Terminal background
              <input
                type="color"
                value={s.terminalBg}
                onChange={(e) => patch({ terminalBg: e.target.value })}
              />
            </label>
            <label className="field">
              Terminal text
              <input
                type="color"
                value={s.terminalFg}
                onChange={(e) => patch({ terminalFg: e.target.value })}
              />
            </label>
          </div>
          <div className="form-actions">
            <button
              type="button"
              className="ghost"
              onClick={() => setS({ ...defaultSettings })}
            >
              Reset
            </button>
            <button type="button" className="ghost" onClick={onClose}>
              Cancel
            </button>
            <button type="button" className="primary" onClick={save}>
              Save
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
