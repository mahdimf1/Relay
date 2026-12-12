import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { listen } from "@tauri-apps/api/event";
import { api, RdpInputEvent } from "../lib/api";
import {
  loadRdpPrefs,
  saveRdpPrefs,
  type RdpQuality,
  type RdpScale,
  type RdpZoom,
} from "../lib/rdpPrefs";

interface Props {
  sessionId: string;
  active: boolean;
}

interface FramePayload {
  sessionId: string;
  width: number;
  height: number;
  rgbaB64: string;
}

function b64ToUint8(b64: string): Uint8ClampedArray<ArrayBuffer> {
  const bin = atob(b64);
  const buf = new ArrayBuffer(bin.length);
  const out = new Uint8ClampedArray(buf);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function canvasCoords(
  canvas: HTMLCanvasElement,
  clientX: number,
  clientY: number,
  remoteW: number,
  remoteH: number,
): { x: number; y: number } {
  const rect = canvas.getBoundingClientRect();
  const x = Math.max(
    0,
    Math.min(remoteW - 1, Math.floor(((clientX - rect.left) / rect.width) * remoteW)),
  );
  const y = Math.max(
    0,
    Math.min(remoteH - 1, Math.floor(((clientY - rect.top) / rect.height) * remoteH)),
  );
  return { x, y };
}

export function RdpView({ sessionId, active }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const sizeRef = useRef({ w: 1280, h: 720 });
  const prefsInit = loadRdpPrefs();
  const [status, setStatus] = useState("Connecting…");
  const [error, setError] = useState("");
  const [scale, setScale] = useState<RdpScale>(prefsInit.scale);
  const [quality, setQuality] = useState<RdpQuality>(prefsInit.quality);
  const [zoom, setZoom] = useState<RdpZoom>(prefsInit.zoom);
  const [fullscreen, setFullscreen] = useState(false);
  const [remoteSize, setRemoteSize] = useState({ w: 1280, h: 720 });
  const pendingFrame = useRef<FramePayload | null>(null);
  const rafId = useRef(0);

  const persist = useCallback(
    (next: { scale?: RdpScale; quality?: RdpQuality; zoom?: RdpZoom }) => {
      const prefs = {
        scale: next.scale ?? scale,
        quality: next.quality ?? quality,
        zoom: next.zoom ?? zoom,
      };
      saveRdpPrefs(prefs);
    },
    [scale, quality, zoom],
  );

  const send = useCallback(
    (event: RdpInputEvent) => {
      void api.rdpInput(sessionId, event).catch((err) => {
        setError(String(err));
      });
    },
    [sessionId],
  );

  const paintFrame = useCallback((payload: FramePayload) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const { width, height, rgbaB64 } = payload;
    sizeRef.current = { w: width, h: height };
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const ctx = canvas.getContext("2d", { alpha: false });
    if (!ctx) return;
    ctx.imageSmoothingEnabled = false;
    const pixels = b64ToUint8(rgbaB64);
    ctx.putImageData(new ImageData(pixels, width, height), 0, 0);
    setRemoteSize({ w: width, h: height });
    setStatus("");
  }, []);

  useEffect(() => {
    const unFrame = listen<FramePayload>("rdp://frame", (e) => {
      if (e.payload.sessionId !== sessionId) return;
      pendingFrame.current = e.payload;
      if (rafId.current) return;
      rafId.current = requestAnimationFrame(() => {
        rafId.current = 0;
        const frame = pendingFrame.current;
        pendingFrame.current = null;
        if (frame) paintFrame(frame);
      });
    });

    const unClosed = listen<{ sessionId: string; reason?: string }>(
      "rdp://closed",
      (e) => {
        if (e.payload.sessionId !== sessionId) return;
        if (e.payload.reason && e.payload.reason !== "closed") {
          setError(e.payload.reason);
        }
        setStatus("Session ended");
      },
    );

    return () => {
      void unFrame.then((u) => u());
      void unClosed.then((u) => u());
      if (rafId.current) cancelAnimationFrame(rafId.current);
    };
  }, [sessionId, paintFrame]);

  useEffect(() => {
    if (active) stageRef.current?.focus();
  }, [active]);

  useEffect(() => {
    const onFs = () => setFullscreen(Boolean(document.fullscreenElement));
    document.addEventListener("fullscreenchange", onFs);
    return () => document.removeEventListener("fullscreenchange", onFs);
  }, []);

  const toggleFullscreen = async () => {
    const el = wrapRef.current;
    if (!el) return;
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await el.requestFullscreen();
    } catch (err) {
      setError(String(err));
    }
  };

  const changeQuality = (q: RdpQuality) => {
    setQuality(q);
    persist({ quality: q });
    void api.rdpSetQuality(sessionId, q).catch((err) => setError(String(err)));
  };

  const changeScale = (s: RdpScale) => {
    setScale(s);
    persist({ scale: s });
  };

  const changeZoom = (z: RdpZoom) => {
    setZoom(z);
    persist({ zoom: z });
  };

  const onPointer = (
    type: "MouseMove" | "MouseDown" | "MouseUp",
    e: ReactPointerEvent<HTMLCanvasElement>,
  ) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const { x, y } = canvasCoords(
      canvas,
      e.clientX,
      e.clientY,
      sizeRef.current.w,
      sizeRef.current.h,
    );
    if (type === "MouseMove") send({ type: "mouseMove", x, y });
    else if (type === "MouseDown")
      send({ type: "mouseDown", button: e.button, x, y });
    else send({ type: "mouseUp", button: e.button, x, y });
  };

  const canvasClass =
    scale === "fit"
      ? "rdp-canvas rdp-canvas-fit"
      : scale === "stretch"
        ? "rdp-canvas rdp-canvas-stretch"
        : "rdp-canvas rdp-canvas-actual";

  const zoomStyle =
    scale === "actual"
      ? { width: `${(remoteSize.w * zoom) / 100}px`, height: "auto" }
      : scale === "fit" && zoom !== 100
        ? { maxWidth: `${zoom}%`, maxHeight: `${zoom}%` }
        : undefined;

  return (
    <div
      ref={wrapRef}
      className={`rdp-wrap ${fullscreen ? "rdp-fullscreen" : ""}`}
      style={{ display: active ? "flex" : "none" }}
    >
      <div className="rdp-toolbar" onMouseDown={(e) => e.stopPropagation()}>
        <button type="button" className="ghost" onClick={() => void toggleFullscreen()}>
          {fullscreen ? "Exit full screen" : "Full screen"}
        </button>
        <label className="rdp-tool">
          Scale
          <select
            value={scale}
            onChange={(e) => changeScale(e.target.value as RdpScale)}
          >
            <option value="fit">Fit window</option>
            <option value="actual">Actual size</option>
            <option value="stretch">Stretch</option>
          </select>
        </label>
        <label className="rdp-tool">
          Zoom
          <select
            value={zoom}
            onChange={(e) => changeZoom(Number(e.target.value) as RdpZoom)}
          >
            <option value={50}>50%</option>
            <option value={75}>75%</option>
            <option value={100}>100%</option>
            <option value={125}>125%</option>
            <option value={150}>150%</option>
          </select>
        </label>
        <label className="rdp-tool">
          Quality
          <select
            value={quality}
            onChange={(e) => changeQuality(e.target.value as RdpQuality)}
            title="Live: frame rate. Resolution applies on next connect."
          >
            <option value="low">Low (faster)</option>
            <option value="medium">Medium</option>
            <option value="high">High</option>
          </select>
        </label>
        <span className="rdp-sep" />
        <button
          type="button"
          className="ghost"
          title="Ctrl+Alt+Del"
          onClick={() => send({ type: "cad" })}
        >
          Ctrl+Alt+Del
        </button>
        <button
          type="button"
          className="ghost"
          title="Windows key"
          onClick={() => {
            send({ type: "keyDown", code: "MetaLeft", key: "Meta" });
            send({ type: "keyUp", code: "MetaLeft", key: "Meta" });
          }}
        >
          Win
        </button>
        <button
          type="button"
          className="ghost"
          onClick={() => stageRef.current?.focus()}
        >
          Capture keys
        </button>
        <span className="rdp-sep" />
        <button
          type="button"
          className="ghost danger"
          onClick={() => void api.sshDisconnect(sessionId)}
        >
          Disconnect
        </button>
        <span className="rdp-meta">
          {remoteSize.w}×{remoteSize.h}
        </span>
      </div>

      <div
        ref={stageRef}
        className="rdp-stage"
        tabIndex={0}
        onKeyDown={(e) => {
          e.preventDefault();
          e.stopPropagation();
          send({ type: "keyDown", code: e.code, key: e.key });
        }}
        onKeyUp={(e) => {
          e.preventDefault();
          e.stopPropagation();
          send({ type: "keyUp", code: e.code, key: e.key });
        }}
        onMouseDown={() => stageRef.current?.focus()}
      >
        {(status || error) && (
          <div className="rdp-status">
            {error ? <span className="error">{error}</span> : status}
          </div>
        )}
        <canvas
          ref={canvasRef}
          className={canvasClass}
          style={zoomStyle}
          onContextMenu={(e) => e.preventDefault()}
          onPointerMove={(e) => onPointer("MouseMove", e)}
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId);
            onPointer("MouseDown", e);
          }}
          onPointerUp={(e) => onPointer("MouseUp", e)}
          onWheel={(e) => {
            const canvas = canvasRef.current;
            if (!canvas) return;
            const { x, y } = canvasCoords(
              canvas,
              e.clientX,
              e.clientY,
              sizeRef.current.w,
              sizeRef.current.h,
            );
            send({
              type: "wheel",
              x,
              y,
              deltaY: Math.max(-480, Math.min(480, Math.round(e.deltaY))),
            });
          }}
        />
      </div>
    </div>
  );
}
