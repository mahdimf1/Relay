const KEY = "relay.cmdHistory";
const MAX = 400;

function load(): string[] {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed)
      ? parsed.filter((x): x is string => typeof x === "string" && x.length > 0)
      : [];
  } catch {
    return [];
  }
}

function save(items: string[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(items.slice(0, MAX)));
  } catch {
    /* quota / private mode */
  }
}

/** Newest-first history of submitted shell lines. */
export function pushCommand(cmd: string) {
  const line = cmd.trim();
  if (!line || line.length > 2000) return;
  const next = [line, ...load().filter((c) => c !== line)].slice(0, MAX);
  save(next);
}

/** Prefix matches, unique, newest first. Exact match excluded. */
export function suggestCommands(prefix: string, limit = 6): string[] {
  const p = prefix.trimStart();
  if (p.length < 1) return [];
  const out: string[] = [];
  for (const cmd of load()) {
    if (cmd === p) continue;
    if (!cmd.startsWith(p)) continue;
    if (out.includes(cmd)) continue;
    out.push(cmd);
    if (out.length >= limit) break;
  }
  return out;
}
