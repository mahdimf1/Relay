export type RdpScale = "fit" | "actual" | "stretch";
export type RdpQuality = "low" | "medium" | "high";
export type RdpZoom = 50 | 75 | 100 | 125 | 150;

const KEY = "relay.rdpPrefs";

export interface RdpPrefs {
  scale: RdpScale;
  quality: RdpQuality;
  zoom: RdpZoom;
}

const DEFAULTS: RdpPrefs = {
  scale: "fit",
  quality: "medium",
  zoom: 100,
};

export function loadRdpPrefs(): RdpPrefs {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return { ...DEFAULTS };
    const parsed = JSON.parse(raw) as Partial<RdpPrefs>;
    return {
      scale: parsed.scale ?? DEFAULTS.scale,
      quality: parsed.quality ?? DEFAULTS.quality,
      zoom: parsed.zoom ?? DEFAULTS.zoom,
    };
  } catch {
    return { ...DEFAULTS };
  }
}

export function saveRdpPrefs(prefs: RdpPrefs) {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {
    /* ignore */
  }
}
