import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { pushCommand, suggestCommands } from "../lib/cmdHistory";
import { AppSettings, loadSettings } from "../lib/settings";
import "@xterm/xterm/css/xterm.css";

interface Props {
  sessionId: string;
  active: boolean;
}

/** System monospace only — never Vazirmatn / proportional fonts. */
const MONO =
  'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "DejaVu Sans Mono", "Courier New", monospace';

function termOpts(s: AppSettings) {
  return {
    cursorBlink: true,
    fontFamily: MONO,
    fontSize: Math.max(12, Math.min(22, s.terminalFontSize || 16)),
    lineHeight: 1.15,
    letterSpacing: 0,
    theme: {
      background: s.terminalBg,
      foreground: s.terminalFg,
      cursor: s.terminalCursor,
      selectionBackground: `${s.accent}44`,
      black: "#0b0e12",
      red: "#f07178",
      green: "#7fd962",
      yellow: "#f5a524",
      blue: "#5c9fd6",
      magenta: "#c792ea",
      cyan: s.accent,
      white: s.terminalFg,
    },
    allowProposedApi: true,
  };
}

function isPrintableChunk(data: string): boolean {
  if (!data) return false;
  for (let i = 0; i < data.length; i++) {
    const c = data.charCodeAt(i);
    if (c < 0x20 || c === 0x7f) return false;
  }
  return true;
}

export function TerminalView({ sessionId, active }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const lineRef = useRef("");
  const suggestionsRef = useRef<string[]>([]);
  const selectedRef = useRef(0);
  const [suggestions, setSuggestions] = useState<string[]>([]);
  const [selected, setSelected] = useState(0);

  const syncSuggestions = (line: string) => {
    const next = suggestCommands(line);
    suggestionsRef.current = next;
    selectedRef.current = 0;
    setSuggestions(next);
    setSelected(0);
  };

  const acceptSuggestion = () => {
    const pick = suggestionsRef.current[selectedRef.current];
    if (!pick) return false;
    const line = lineRef.current;
    const suffix = pick.slice(line.length);
    if (!suffix) return false;
    lineRef.current = pick;
    syncSuggestions(pick);
    void api.sshWrite(sessionId, suffix).catch(() => {});
    return true;
  };

  useEffect(() => {
    if (!containerRef.current) return;
    const settings = loadSettings();
    const el = containerRef.current;

    const term = new Terminal(termOpts(settings));
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.loadAddon(new WebLinksAddon());
    term.open(el);
    fit.fit();
    term.focus();
    termRef.current = term;
    fitRef.current = fit;
    lineRef.current = "";
    syncSuggestions("");

    const unlistenData = listen<{ sessionId: string; data: string }>(
      "ssh://output",
      (event) => {
        if (event.payload.sessionId === sessionId) {
          term.write(event.payload.data);
        }
      },
    );

    const write = (data: string) => {
      void api.sshWrite(sessionId, data).catch((err) => {
        term.writeln(`\r\n\x1b[31mwrite error: ${String(err)}\x1b[0m`);
      });
    };

    const dataDisp = term.onData((data) => {
      // Tab → accept history suggestion when available
      if (data === "\t") {
        if (acceptSuggestion()) return;
        write(data);
        return;
      }

      // Escape → dismiss suggestions
      if (data === "\x1b") {
        suggestionsRef.current = [];
        setSuggestions([]);
        write(data);
        return;
      }

      // Arrow up/down cycle suggestions while a prefix is typed
      if (data === "\x1b[A" || data === "\x1bOA") {
        const list = suggestionsRef.current;
        if (list.length > 0 && lineRef.current.length > 0) {
          const next =
            (selectedRef.current - 1 + list.length) % list.length;
          selectedRef.current = next;
          setSelected(next);
          return;
        }
        // Remote shell owns the line after history nav
        lineRef.current = "";
        syncSuggestions("");
        write(data);
        return;
      }
      if (data === "\x1b[B" || data === "\x1bOB") {
        const list = suggestionsRef.current;
        if (list.length > 0 && lineRef.current.length > 0) {
          const next = (selectedRef.current + 1) % list.length;
          selectedRef.current = next;
          setSelected(next);
          return;
        }
        lineRef.current = "";
        syncSuggestions("");
        write(data);
        return;
      }

      // Right arrow accepts when cursor is at end of typed prefix
      if (
        (data === "\x1b[C" || data === "\x1bOC") &&
        suggestionsRef.current.length > 0
      ) {
        if (acceptSuggestion()) return;
      }

      if (data === "\r") {
        pushCommand(lineRef.current);
        lineRef.current = "";
        syncSuggestions("");
        write(data);
        return;
      }

      // Ctrl+C / Ctrl+U / Ctrl+W clear or trim local line buffer
      if (data === "\x03" || data === "\x15") {
        lineRef.current = "";
        syncSuggestions("");
        write(data);
        return;
      }
      if (data === "\x17") {
        lineRef.current = lineRef.current.replace(/\S+\s*$/, "");
        syncSuggestions(lineRef.current);
        write(data);
        return;
      }

      if (data === "\x7f" || data === "\b") {
        lineRef.current = lineRef.current.slice(0, -1);
        syncSuggestions(lineRef.current);
        write(data);
        return;
      }

      if (isPrintableChunk(data)) {
        lineRef.current += data;
        syncSuggestions(lineRef.current);
        write(data);
        return;
      }

      // Other control sequences: keep buffer conservative
      write(data);
    });

    const pushSize = () => {
      fit.fit();
      void api.sshResize(sessionId, term.cols, term.rows);
    };

    const onSettings = (e: Event) => {
      const s = (e as CustomEvent<AppSettings>).detail;
      term.options.fontSize = termOpts(s).fontSize;
      term.options.fontFamily = MONO;
      term.options.letterSpacing = 0;
      term.options.theme = termOpts(s).theme;
      pushSize();
    };

    window.addEventListener("resize", pushSize);
    window.addEventListener("relay-settings", onSettings);
    el.addEventListener("mousedown", () => term.focus());
    requestAnimationFrame(() => requestAnimationFrame(pushSize));

    return () => {
      window.removeEventListener("resize", pushSize);
      window.removeEventListener("relay-settings", onSettings);
      dataDisp.dispose();
      void unlistenData.then((u) => u());
      term.dispose();
      termRef.current = null;
    };
  }, [sessionId]);

  useEffect(() => {
    if (!active) return;
    const id = requestAnimationFrame(() => {
      fitRef.current?.fit();
      const term = termRef.current;
      if (!term) return;
      void api.sshResize(sessionId, term.cols, term.rows);
      term.focus();
    });
    return () => cancelAnimationFrame(id);
  }, [active, sessionId]);

  return (
    <div
      className="terminal-wrap"
      style={{ display: active ? "flex" : "none", flex: 1, minHeight: 0 }}
      onMouseDown={() => termRef.current?.focus()}
    >
      <div ref={containerRef} className="terminal-host" />
      {active && suggestions.length > 0 && (
        <div className="cmd-suggest" role="listbox" aria-label="Command history">
          {suggestions.map((cmd, i) => (
            <button
              key={`${cmd}-${i}`}
              type="button"
              role="option"
              aria-selected={i === selected}
              className={`cmd-suggest-item ${i === selected ? "active" : ""}`}
              onMouseDown={(e) => {
                e.preventDefault();
                selectedRef.current = i;
                setSelected(i);
                acceptSuggestion();
                termRef.current?.focus();
              }}
            >
              <span className="cmd-suggest-match">{cmd.slice(0, lineRef.current.length)}</span>
              <span className="cmd-suggest-rest">{cmd.slice(lineRef.current.length)}</span>
            </button>
          ))}
          <div className="cmd-suggest-hint">Tab accept · ↑↓ cycle · Esc hide</div>
        </div>
      )}
    </div>
  );
}
