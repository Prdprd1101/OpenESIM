import React, { useEffect, useMemo, useRef, useState } from "react";
import type {
  EngineClient,
  FftSpectrum,
  SerialLogEntry,
  SignalMetrics,
  WaveformBinaryChunk,
} from "../bridge/engine_client";
import type { CadTheme, SimviewMode } from "../state/ui_store";
import { downloadBinaryFile, downloadTextFile } from "../io/file_manager";
import { parseEngValue } from "../types/schema";
import { CurvesDialog } from "./CurvesDialog";
import { SerialMonitor } from "./SerialMonitor";
import {
  computeFftFreqRange,
  computeScreenYBounds,
  drawSimviewBasePlot,
  drawSimviewOverlay,
  exportSimviewSvg,
  formatEngUnit,
  formatFreqTick,
  PLOT_PAD_B,
  PLOT_PAD_L,
  PLOT_PAD_R,
  PLOT_PAD_T,
  type ZoomDragBox,
} from "./plot_renderer";
import {
  addSimviewScreen,
  createDefaultFftSettings,
  getSignalStyle,
  reconcileScreensForSignals,
  removeSimviewScreen,
  setScreenSignals,
  setScreenYAxis,
  type FftViewSettings,
  type SimviewScreen,
  type ZoomRange,
} from "./simview_store";

interface SimviewModalProps {
  engine: EngineClient;
  runId: string;
  fileName: string;
  tStop: number;
  signals: string[];
  initialScreens?: SimviewScreen[];
  onScreensChange?: (screens: SimviewScreen[]) => void;
  serialLogs?: SerialLogEntry[];
  chunks: Record<string, WaveformBinaryChunk>;
  metrics: Record<string, SignalMetrics>;
  theme: CadTheme;
  mode: SimviewMode;
  minimized: boolean;
  onToggleMinimize: () => void;
  onChangeMode: (mode: SimviewMode) => void;
  onExportCsv: () => void;
  onSaveResult: () => void;
  onOpenResult: () => void;
  onStatus: (msg: string) => void;
  onClose: () => void;
}

export const SimviewModal: React.FC<SimviewModalProps> = ({
  engine,
  runId,
  fileName,
  tStop,
  signals,
  initialScreens,
  onScreensChange,
  serialLogs = [],
  chunks: initialChunks,
  metrics: initialMetrics,
  theme,
  mode,
  minimized,
  onToggleMinimize,
  onChangeMode,
  onExportCsv,
  onSaveResult,
  onOpenResult,
  onStatus,
  onClose,
}) => {
  const baseCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  const [screens, setScreens] = useState<SimviewScreen[]>(() =>
    reconcileScreensForSignals(initialScreens, signals),
  );
  const onScreensChangeRef = useRef(onScreensChange);
  onScreensChangeRef.current = onScreensChange;

  useEffect(() => {
    onScreensChangeRef.current?.(screens);
  }, [screens]);
  const [activeChunks, setActiveChunks] = useState<Record<string, WaveformBinaryChunk>>(initialChunks);
  const [fftMap, setFftMap] = useState<Record<string, FftSpectrum>>({});
  const [fftSettings, setFftSettings] = useState<FftViewSettings>(createDefaultFftSettings);
  const [fMinInput, setFMinInput] = useState("0");
  const [fMaxInput, setFMaxInput] = useState("");
  const [cursorsOn, setCursorsOn] = useState(true);
  const [zoomAxis, setZoomAxis] = useState<"none" | "x" | "y">("none");
  const [panMode, setPanMode] = useState(false);
  const [fftOn, setFftOn] = useState(false);
  const [zoomRange, setZoomRange] = useState<ZoomRange | null>(null);
  const [zoomDragNorm, setZoomDragNorm] = useState<ZoomDragBox | null>(null);
  const [x1Norm, setX1Norm] = useState(0.25);
  const [x2Norm, setX2Norm] = useState(0.72);
  const [snapCursor, setSnapCursor] = useState<"x1" | "x2">("x1");
  const [snapSignal, setSnapSignal] = useState<string>("");
  const [curvesModalOpen, setCurvesModalOpen] = useState(false);
  const [curvesModalScreenId, setCurvesModalScreenId] = useState<string | undefined>(undefined);
  const [yAxisModalOpen, setYAxisModalOpen] = useState(false);
  const [serialOpen, setSerialOpen] = useState(false);
  const [windowMetrics, setWindowMetrics] = useState<Record<string, SignalMetrics>>(initialMetrics);

  useEffect(() => {
    setWindowMetrics(initialMetrics);
  }, [initialMetrics]);

  // Reset zoom range whenever a new simulation run arrives (V1.2.0 SimControl fix)
  useEffect(() => {
    setZoomRange(null);
  }, [runId]);

  const draggingCursorRef = useRef<"x1" | "x2" | null>(null);
  const zoomStartRef = useRef<{ axis: "x" | "y"; normX: number; yPx: number; screenIdx: number } | null>(null);
  const zoomDragRef = useRef<ZoomDragBox | null>(null);
  const panStartRef = useRef<{
    clientX: number;
    clientY: number;
    tStart: number;
    tEnd: number;
    screenId?: string;
    yMin?: number | null;
    yMax?: number | null;
  } | null>(null);
  const rafMoveRef = useRef<number | null>(null);

  const displayedSignals = useMemo(
    () => Array.from(new Set(screens.flatMap((s) => s.signals))),
    [screens],
  );
  const displayedSignalsKey = useMemo(
    () => JSON.stringify(displayedSignals),
    [displayedSignals],
  );

  useEffect(() => {
    setActiveChunks(initialChunks);
  }, [initialChunks]);

  // Lazy Fetch ONLY displayedSignals when zooming (Phase 5.1)
  useEffect(() => {
    if (!zoomRange) {
      setActiveChunks(initialChunks);
      return;
    }
    const activeSigs = JSON.parse(displayedSignalsKey) as string[];
    if (activeSigs.length === 0) return;
    let cancelled = false;
    const pixelWidth = Math.max(400, wrapRef.current?.clientWidth ?? 800);
    Promise.all(
      activeSigs.map(async (sig) => {
        const ch = await engine.getWaveformChunk({
          runId,
          signal: sig,
          tStart: zoomRange.tStart,
          tEnd: zoomRange.tEnd,
          pixelWidth,
          mode: "minmax",
        });
        return [sig, ch] as const;
      }),
    ).then((entries) => {
      if (!cancelled) {
        setActiveChunks((prev) => ({ ...prev, ...Object.fromEntries(entries) }));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [zoomRange, displayedSignalsKey, engine, runId, initialChunks]);

  // Lazy Fetch FFT ONLY for displayedSignals (Phase 5.1)
  useEffect(() => {
    if (!fftOn) return;
    const activeSigs = JSON.parse(displayedSignalsKey) as string[];
    if (activeSigs.length === 0) return;
    let cancelled = false;
    const tStart = zoomRange?.tStart;
    const tEnd = zoomRange?.tEnd;
    Promise.all(
      activeSigs.map(async (sig) => {
        const spec = await engine.getFft(runId, sig, tStart, tEnd);
        return [sig, spec] as const;
      }),
    ).then((entries) => {
      if (!cancelled) {
        setFftMap((prev) => ({ ...prev, ...Object.fromEntries(entries) }));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [fftOn, displayedSignalsKey, engine, runId, zoomRange]);

  // Layer 1: Static Waveform Base Canvas (NO x1Norm / x2Norm / zoomDragNorm deps!)
  useEffect(() => {
    if (minimized) return;
    const drawBase = () => {
      const canvas = baseCanvasRef.current;
      const wrap = wrapRef.current;
      if (!canvas || !wrap) return;
      drawSimviewBasePlot(canvas, wrap.clientWidth, wrap.clientHeight, {
        screens,
        allSignals: signals,
        chunks: activeChunks,
        fftMap,
        fftSettings,
        theme,
        fftOn,
        cursorsOn,
        x1Norm: 0,
        x2Norm: 0,
        zoomRange,
        zoomDragNorm: null,
        tStop,
      });
    };
    drawBase();
    window.addEventListener("resize", drawBase);
    return () => window.removeEventListener("resize", drawBase);
  }, [
    minimized,
    screens,
    signals,
    activeChunks,
    fftMap,
    fftSettings,
    theme,
    fftOn,
    cursorsOn,
    zoomRange,
    tStop,
    mode,
  ]);

  // Layer 2: Transparent Cursor & Zoom Box Overlay Canvas (60fps clearRect, zero curve redraw!)
  useEffect(() => {
    if (minimized) return;
    const drawOverlay = () => {
      const canvas = overlayCanvasRef.current;
      const wrap = wrapRef.current;
      if (!canvas || !wrap) return;
      drawSimviewOverlay(canvas, wrap.clientWidth, wrap.clientHeight, {
        theme,
        fftOn,
        cursorsOn,
        x1Norm,
        x2Norm,
        zoomDragNorm,
      });
    };
    drawOverlay();
    window.addEventListener("resize", drawOverlay);
    return () => window.removeEventListener("resize", drawOverlay);
  }, [minimized, theme, fftOn, cursorsOn, x1Norm, x2Norm, zoomDragNorm, mode]);

  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (!draggingCursorRef.current && zoomStartRef.current === null && !panStartRef.current) {
        return;
      }
      const clientX = e.clientX;
      const clientY = e.clientY;
      if (rafMoveRef.current !== null) return;
      rafMoveRef.current = window.requestAnimationFrame(() => {
        rafMoveRef.current = null;
        const canvas = overlayCanvasRef.current;
        if (!canvas) return;
        const rect = canvas.getBoundingClientRect();
        const plotW = Math.max(1, rect.width - PLOT_PAD_L - PLOT_PAD_R);
        const norm = Math.max(0, Math.min(1, (clientX - rect.left - PLOT_PAD_L) / plotW));

        if (draggingCursorRef.current) {
          if (draggingCursorRef.current === "x1") setX1Norm(norm);
          else setX2Norm(norm);
        } else if (zoomStartRef.current !== null) {
          const zs = zoomStartRef.current;
          const plotAreaH = Math.max(40, rect.height - PLOT_PAD_T - PLOT_PAD_B);
          const singleH = plotAreaH / Math.max(1, screens.length);
          const top = PLOT_PAD_T + zs.screenIdx * singleH;
          const bot = top + singleH - 22;
          const curY = Math.max(top, Math.min(bot, clientY - rect.top));
          const nextDrag: ZoomDragBox = {
            axis: zs.axis,
            startX: zs.normX,
            endX: norm,
            startY: zs.yPx,
            endY: curY,
            screenIdx: zs.screenIdx,
          };
          zoomDragRef.current = nextDrag;
          setZoomDragNorm(nextDrag);
        } else if (panStartRef.current) {
          const ps = panStartRef.current;
          const dxPx = clientX - ps.clientX;
          const span = ps.tEnd - ps.tStart;
          if (span < tStop * 0.999) {
            const dt = -(dxPx / plotW) * span;
            let nextStart = ps.tStart + dt;
            let nextEnd = ps.tEnd + dt;
            if (nextStart < 0) {
              nextEnd -= nextStart;
              nextStart = 0;
            }
            if (nextEnd > tStop) {
              nextStart -= nextEnd - tStop;
              nextEnd = tStop;
            }
            setZoomRange({
              tStart: Math.max(0, nextStart),
              tEnd: Math.min(tStop, nextEnd),
            });
          }
          // Vertical pan if screen has manual Y bounds
          if (
            ps.screenId &&
            typeof ps.yMin === "number" &&
            typeof ps.yMax === "number" &&
            ps.yMax > ps.yMin
          ) {
            const dyPx = clientY - ps.clientY;
            const plotAreaH = Math.max(40, rect.height - PLOT_PAD_T - PLOT_PAD_B);
            const singleH = Math.max(20, plotAreaH / Math.max(1, screens.length) - 22);
            const ySpan = ps.yMax - ps.yMin;
            const dVal = (dyPx / singleH) * ySpan;
            setScreens((prev) =>
              setScreenYAxis(prev, ps.screenId!, ps.yMin! + dVal, ps.yMax! + dVal),
            );
          }
        }
      });
    };

    const onUp = () => {
      if (rafMoveRef.current !== null) {
        window.cancelAnimationFrame(rafMoveRef.current);
        rafMoveRef.current = null;
      }
      draggingCursorRef.current = null;
      panStartRef.current = null;
      if (zoomStartRef.current !== null) {
        const cur = zoomDragRef.current;
        const rect = overlayCanvasRef.current?.getBoundingClientRect();
        zoomStartRef.current = null;
        zoomDragRef.current = null;
        setZoomDragNorm(null);
        if (cur) {
          if (cur.axis === "x" && Math.abs(cur.endX - cur.startX) > 0.02) {
            if (fftOn) {
              const { fMinHz, fMaxHz } = computeFftFreqRange(screens, fftMap, fftSettings);
              const fSpan = Math.max(1, fMaxHz - fMinHz);
              const nextFMin = fMinHz + Math.min(cur.startX, cur.endX) * fSpan;
              const nextFMax = fMinHz + Math.max(cur.startX, cur.endX) * fSpan;
              if (nextFMax > nextFMin) {
                setFftSettings((prev) => ({ ...prev, fMinHz: nextFMin, fMaxHz: nextFMax }));
                setFMinInput(String(Math.round(nextFMin * 10) / 10));
                setFMaxInput(String(Math.round(nextFMax * 10) / 10));
                onStatus(
                  `Zoomed FFT X: ${formatFreqTick(nextFMin, (nextFMax - nextFMin) / 6)} .. ${formatFreqTick(nextFMax, (nextFMax - nextFMin) / 6)}`,
                );
              }
            } else {
              const curStart = zoomRange?.tStart ?? 0;
              const curEnd = zoomRange?.tEnd ?? tStop;
              const span = curEnd - curStart;
              const nextStart = curStart + Math.min(cur.startX, cur.endX) * span;
              const nextEnd = curStart + Math.max(cur.startX, cur.endX) * span;
              setZoomRange({ tStart: nextStart, tEnd: nextEnd });
              onStatus(
                `Zoomed X: ${(nextStart * 1000).toFixed(4)}ms .. ${(nextEnd * 1000).toFixed(4)}ms`,
              );
            }
          } else if (
            cur.axis === "y" &&
            rect &&
            typeof cur.startY === "number" &&
            typeof cur.endY === "number" &&
            typeof cur.screenIdx === "number" &&
            Math.abs(cur.endY - cur.startY) > 10
          ) {
            const scr = screens[cur.screenIdx];
            if (scr) {
              const plotAreaH = Math.max(40, rect.height - PLOT_PAD_T - PLOT_PAD_B);
              const singleH = plotAreaH / Math.max(1, screens.length);
              const top = PLOT_PAD_T + cur.screenIdx * singleH;
              const bot = top + singleH - 22;
              const h = Math.max(20, bot - top);
              const { minV, maxV } = computeScreenYBounds(
                scr,
                {
                  screens,
                  allSignals: signals,
                  chunks: activeChunks,
                  fftMap,
                  fftSettings,
                  theme,
                  fftOn,
                  cursorsOn,
                  x1Norm,
                  x2Norm,
                  zoomRange,
                  zoomDragNorm: null,
                  tStop,
                },
                0,
                1,
              );
              const vSpan = Math.max(1e-9, maxV - minV);
              const yTopPx = Math.min(cur.startY, cur.endY);
              const yBotPx = Math.max(cur.startY, cur.endY);
              const newYMax = minV + ((bot - yTopPx) / h) * vSpan;
              const newYMin = minV + ((bot - yBotPx) / h) * vSpan;
              if (newYMax > newYMin) {
                setScreens((prev) => setScreenYAxis(prev, scr.id, newYMin, newYMax));
                onStatus(`Zoomed Y (Screen ${cur.screenIdx + 1}): ${newYMin.toFixed(3)} .. ${newYMax.toFixed(3)}`);
              }
            }
          }
        }
      }
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      if (rafMoveRef.current !== null) {
        window.cancelAnimationFrame(rafMoveRef.current);
      }
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [zoomRange, tStop, screens.length, onStatus]);

  const handleCanvasMouseDown = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (!overlayCanvasRef.current) return;
    const rect = overlayCanvasRef.current.getBoundingClientRect();
    const plotW = Math.max(1, rect.width - PLOT_PAD_L - PLOT_PAD_R);
    const norm = Math.max(0, Math.min(1, (e.clientX - rect.left - PLOT_PAD_L) / plotW));

    if (!fftOn && (panMode || e.button === 1)) {
      e.preventDefault();
      const plotAreaH = Math.max(40, rect.height - PLOT_PAD_T - PLOT_PAD_B);
      const singleH = plotAreaH / Math.max(1, screens.length);
      const sIdx = Math.min(
        screens.length - 1,
        Math.max(0, Math.floor((e.clientY - rect.top - PLOT_PAD_T) / singleH)),
      );
      const scr = screens[sIdx];
      panStartRef.current = {
        clientX: e.clientX,
        clientY: e.clientY,
        tStart: zoomRange?.tStart ?? 0,
        tEnd: zoomRange?.tEnd ?? tStop,
        screenId: scr?.id,
        yMin: scr?.yMin ?? null,
        yMax: scr?.yMax ?? null,
      };
      return;
    }

    const activeZoomAxis: "x" | "y" | null =
      zoomAxis === "y" && fftOn
        ? null
        : zoomAxis !== "none"
        ? zoomAxis
        : e.shiftKey
        ? "x"
        : null;
    if (activeZoomAxis) {
      const plotAreaH = Math.max(40, rect.height - PLOT_PAD_T - PLOT_PAD_B);
      const singleH = plotAreaH / Math.max(1, screens.length);
      const sIdx = Math.min(
        screens.length - 1,
        Math.max(0, Math.floor((e.clientY - rect.top - PLOT_PAD_T) / singleH)),
      );
      const top = PLOT_PAD_T + sIdx * singleH;
      const bot = top + singleH - 22;
      const startY = Math.max(top, Math.min(bot, e.clientY - rect.top));
      zoomStartRef.current = { axis: activeZoomAxis, normX: norm, yPx: startY, screenIdx: sIdx };
      const initDrag: ZoomDragBox = {
        axis: activeZoomAxis,
        startX: norm,
        endX: norm,
        startY,
        endY: startY,
        screenIdx: sIdx,
      };
      zoomDragRef.current = initDrag;
      setZoomDragNorm(initDrag);
      return;
    }

    if (!cursorsOn) return;
    if (Math.abs(norm - x1Norm) < Math.abs(norm - x2Norm)) {
      draggingCursorRef.current = "x1";
      setX1Norm(norm);
    } else {
      draggingCursorRef.current = "x2";
      setX2Norm(norm);
    }
  };

  const handleCanvasDoubleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (!overlayCanvasRef.current) return;
    const rect = overlayCanvasRef.current.getBoundingClientRect();
    const plotAreaH = Math.max(40, rect.height - PLOT_PAD_T - PLOT_PAD_B);
    const singleH = plotAreaH / Math.max(1, screens.length);
    const sIdx = Math.min(
      screens.length - 1,
      Math.max(0, Math.floor((e.clientY - rect.top - PLOT_PAD_T) / singleH)),
    );
    setCurvesModalScreenId(screens[sIdx]?.id);
    setCurvesModalOpen(true);
  };

  const applyFftRange = (minRaw: string, maxRaw: string) => {
    const fMinHz = Math.max(0, parseEngValue(minRaw || "0", 0));
    const trimmedMax = maxRaw.trim();
    const fMaxHz = trimmedMax ? parseEngValue(trimmedMax, 100_000) : null;
    setFftSettings((prev) => ({
      ...prev,
      fMinHz,
      fMaxHz: fMaxHz !== null && fMaxHz > fMinHz ? fMaxHz : null,
    }));
  };

  const handleExportPng = async () => {
    const baseCanvas = baseCanvasRef.current;
    const overlayCanvas = overlayCanvasRef.current;
    if (!baseCanvas) return;
    const merged = document.createElement("canvas");
    merged.width = baseCanvas.width;
    merged.height = baseCanvas.height;
    const ctx = merged.getContext("2d");
    if (ctx) {
      ctx.drawImage(baseCanvas, 0, 0);
      if (overlayCanvas) ctx.drawImage(overlayCanvas, 0, 0);
    }
    const blob = await new Promise<Blob | null>((resolve) =>
      merged.toBlob((b) => resolve(b), "image/png"),
    );
    if (!blob) {
      onStatus("Failed to encode SIMVIEW PNG image.");
      return;
    }
    const bytes = new Uint8Array(await blob.arrayBuffer());
    const saved = await downloadBinaryFile("openesim_simview.png", bytes, "image/png");
    if (saved) {
      onStatus("Exported SIMVIEW screenshot to openesim_simview.png");
    }
  };

  const handleExportSvg = async () => {
    const wrap = wrapRef.current;
    const svg = exportSimviewSvg(wrap?.clientWidth ?? 900, wrap?.clientHeight ?? 480, {
      screens,
      allSignals: signals,
      chunks: activeChunks,
      fftMap,
      fftSettings,
      theme,
      fftOn,
      cursorsOn,
      x1Norm,
      x2Norm,
      zoomRange,
      zoomDragNorm: null,
      tStop,
    });
    const saved = await downloadTextFile(
      "openesim_simview.svg",
      svg,
      "image/svg+xml;charset=utf-8",
    );
    if (saved) {
      onStatus("Exported SIMVIEW vector plot to openesim_simview.svg");
    }
  };

  // Fetch exact trapezoidal AVG / RMS / Ripple / Overshoot from Rust Core (esim-core)
  // with a 100ms debounce when dragging Cursor X1/X2 or zooming (Strict Boundary: zero UI math).
  useEffect(() => {
    const activeSignals = JSON.parse(displayedSignalsKey) as string[];
    if (minimized || activeSignals.length === 0) return;
    const tStart = zoomRange?.tStart ?? 0;
    const tEnd = zoomRange?.tEnd ?? tStop;
    const span = Math.max(1e-12, tEnd - tStart);
    const t1 = tStart + Math.min(x1Norm, x2Norm) * span;
    const t2 = tStart + Math.max(x1Norm, x2Norm) * span;

    let cancelled = false;
    const timer = window.setTimeout(() => {
      Promise.all(
        activeSignals.map(async (sig) => {
          const m = await engine.getMetrics(runId, sig, t1, t2);
          return [sig, m] as const;
        }),
      )
        .then((entries) => {
          if (!cancelled) {
            setWindowMetrics(Object.fromEntries(entries));
          }
        })
        .catch(() => {});
    }, 100);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [minimized, engine, runId, tStop, zoomRange, x1Norm, x2Norm, displayedSignalsKey]);

  const resTitle = fileName.endsWith(".esim.res")
    ? fileName
    : fileName.replace(".esim.json", ".esim.res");

  // Rules of Hooks (Report #6 fix): ALL hooks MUST run before any conditional return (`if (minimized)`).
  const measureRows = useMemo(
    () =>
      displayedSignals.map((name) => {
        const globalIdx = Math.max(0, signals.indexOf(name));
        const meta = getSignalStyle(name, globalIdx);
        const ch = activeChunks[name];
        const spec = fftMap[name];
        const coreMetric = windowMetrics[name] ?? initialMetrics[name];

        if (!ch || ch.pointCount === 0) {
          return {
            name,
            color: meta.color,
            unit: meta.unit,
            x1: 0,
            x2: 0,
            dx: 0,
            y1: 0,
            y2: 0,
            dy: 0,
            avg: coreMetric?.avg ?? 0,
            rms: coreMetric?.rms ?? 0,
            ripple: coreMetric?.ripplePp ?? 0,
            overshoot: coreMetric?.overshootPct ?? null,
            thdPct: spec?.thdPct ?? coreMetric?.thdPct,
          };
        }

        const N = ch.pointCount;
        const isMinMax = ch.mode === "minmax" && ch.values.length >= N * 2;
        const valAt = (idx: number) =>
          isMinMax ? (ch.values[idx * 2] + ch.values[idx * 2 + 1]) * 0.5 : ch.values[idx];

        const i1 = Math.min(N - 1, Math.max(0, Math.round(x1Norm * (N - 1))));
        const i2 = Math.min(N - 1, Math.max(0, Math.round(x2Norm * (N - 1))));
        const x1 = ch.time[i1] * 1000;
        const x2 = ch.time[i2] * 1000;
        const dx = Math.abs(x2 - x1);
        const y1 = valAt(i1);
        const y2 = valAt(i2);

        return {
          name,
          color: meta.color,
          unit: meta.unit,
          x1,
          x2,
          dx,
          y1,
          y2,
          dy: y2 - y1,
          avg: coreMetric?.avg ?? 0,
          rms: coreMetric?.rms ?? 0,
          ripple: coreMetric?.ripplePp ?? 0,
          overshoot: coreMetric?.overshootPct ?? null,
          thdPct: spec?.thdPct ?? coreMetric?.thdPct,
        };
      }),
    [displayedSignals, signals, activeChunks, fftMap, windowMetrics, initialMetrics, x1Norm, x2Norm],
  );

  const activeSnapSignal =
    snapSignal && displayedSignals.includes(snapSignal)
      ? snapSignal
      : displayedSignals[0] ?? signals[0] ?? "";

  const handleCursorSnap = async (modeKind: "absMax" | "absMin" | "relMax" | "relMin") => {
    if (!activeSnapSignal || fftOn) return;
    const viewStart = zoomRange?.tStart ?? 0;
    const viewEnd = zoomRange?.tEnd ?? tStop;
    const viewSpan = Math.max(1e-12, viewEnd - viewStart);
    const isRel = modeKind === "relMax" || modeKind === "relMin";
    const isMax = modeKind === "absMax" || modeKind === "relMax";
    const tA = isRel ? viewStart + Math.min(x1Norm, x2Norm) * viewSpan : viewStart;
    const tB = isRel ? viewStart + Math.max(x1Norm, x2Norm) * viewSpan : viewEnd;

    let targetT: number | undefined;
    try {
      const m = await engine.getMetrics(runId, activeSnapSignal, tA, tB);
      targetT = isMax ? m.tMax : m.tMin;
    } catch {
      // Fall back to chunk scan below
    }

    if (targetT === undefined || !Number.isFinite(targetT)) {
      const ch = activeChunks[activeSnapSignal];
      if (ch && ch.pointCount > 0) {
        const isMinMax = ch.mode === "minmax" && ch.values.length >= ch.pointCount * 2;
        let bestV = isMax ? -Infinity : Infinity;
        let bestT = tA;
        for (let i = 0; i < ch.pointCount; i++) {
          const t = ch.time[i];
          if (t < tA - 1e-12 || t > tB + 1e-12) continue;
          const v = isMinMax ? (isMax ? ch.values[i * 2 + 1] : ch.values[i * 2]) : ch.values[i];
          if ((isMax && v > bestV) || (!isMax && v < bestV)) {
            bestV = v;
            bestT = t;
          }
        }
        if (Number.isFinite(bestV)) targetT = bestT;
      }
    }

    if (targetT === undefined || !Number.isFinite(targetT)) return;
    const norm = Math.max(0, Math.min(1, (targetT - viewStart) / viewSpan));
    setCursorsOn(true);
    setPanMode(false);
    setZoomAxis("none");
    if (snapCursor === "x1") setX1Norm(norm);
    else setX2Norm(norm);
    const labelMap = {
      absMax: "Abs Max",
      absMin: "Abs Min",
      relMax: "Rel Max",
      relMin: "Rel Min",
    };
    onStatus(
      `Snapped ${snapCursor.toUpperCase()} to ${labelMap[modeKind]} of ${activeSnapSignal} @ ${(targetT * 1000).toFixed(4)}ms`,
    );
  };

  const fftMeasureRows = useMemo(() => {
    if (!fftOn) return [];
    const { fMinHz, fMaxHz } = computeFftFreqRange(screens, fftMap, fftSettings);
    const fSpan = Math.max(1, fMaxHz - fMinHz);
    const targetF1 = fMinHz + x1Norm * fSpan;
    const targetF2 = fMinHz + x2Norm * fSpan;
    const isDb = fftSettings.scale === "db";

    const toMag = (m: number) => (isDb ? Math.max(-100, 20 * Math.log10(Math.max(m, 1e-5))) : m);

    const snapBin = (spec: FftSpectrum | undefined, targetHz: number) => {
      if (!spec || spec.frequencies.length === 0) return { f: targetHz, m: 0 };
      const startBin = fftSettings.hideDc ? 1 : 0;
      let bestIdx = Math.min(startBin, spec.frequencies.length - 1);
      let bestDist = Infinity;
      for (let i = startBin; i < spec.frequencies.length; i++) {
        const d = Math.abs(spec.frequencies[i] - targetHz);
        if (d < bestDist) {
          bestDist = d;
          bestIdx = i;
        }
      }
      return { f: spec.frequencies[bestIdx] ?? targetHz, m: toMag(spec.magnitudes[bestIdx] ?? 0) };
    };

    return displayedSignals.map((name) => {
      const globalIdx = Math.max(0, signals.indexOf(name));
      const meta = getSignalStyle(name, globalIdx);
      const spec = fftMap[name];
      const b1 = snapBin(spec, targetF1);
      const b2 = snapBin(spec, targetF2);
      const stepHint = fSpan / 6;
      return {
        name,
        color: meta.color,
        f1Str: formatFreqTick(b1.f, stepHint),
        f2Str: formatFreqTick(b2.f, stepHint),
        dfStr: formatFreqTick(Math.abs(b2.f - b1.f), stepHint),
        mag1: b1.m,
        mag2: b2.m,
        fundamentalStr: spec?.fundamentalHz ? formatFreqTick(spec.fundamentalHz, Math.max(1, spec.fundamentalHz * 0.01)) : "—",
        thdPct: spec?.thdPct ?? 0,
      };
    });
  }, [fftOn, screens, fftMap, fftSettings, x1Norm, x2Norm, displayedSignals, signals]);

  if (minimized) {
    return (
      <div id="simview-min-bar">
        <span className="sv-min-title">SIMVIEW — {resTitle}</span>
        <div className="sv-min-actions">
          <button type="button" className="cad-btn primary" onClick={onToggleMinimize}>
            Restore
          </button>
          <button type="button" className="cad-btn" onClick={onClose} data-tooltip="Close SIMVIEW">
            ×
          </button>
        </div>
      </div>
    );
  }

  const winClass =
    mode === "maximized" ? "open maximized" : mode === "split" ? "open split-mode" : "open";

  const handleJumpToTime = (timeSec: number) => {
    const curStart = zoomRange?.tStart ?? 0;
    const curEnd = zoomRange?.tEnd ?? tStop;
    const clamped = Math.max(curStart, Math.min(curEnd, timeSec));
    const norm = (clamped - curStart) / Math.max(1e-12, curEnd - curStart);
    setCursorsOn(true);
    setFftOn(false);
    setX1Norm(norm);
    onStatus(`Jumped Cursor X1 to ${(timeSec * 1000).toFixed(3)}ms`);
  };

  return (
    <>
      <div id="simview-win" className={winClass}>
        <div className="dlg-titlebar">
          <span>SIMVIEW - {resTitle}</span>
          <div style={{ display: "flex", gap: "6px", alignItems: "center" }}>
            <span className="dlg-close" onClick={onToggleMinimize} data-tooltip="Minimize">
              _
            </span>
            <span
              className="dlg-close"
              onClick={() => onChangeMode(mode === "split" ? "floating" : "split")}
              data-tooltip="Split View"
            >
              ◫
            </span>
            <span
              className="dlg-close"
              onClick={() => onChangeMode(mode === "maximized" ? "floating" : "maximized")}
              data-tooltip="Maximize"
            >
              □
            </span>
            <span className="dlg-close" onClick={onClose} data-tooltip="Close">
              ×
            </span>
          </div>
        </div>

        {/* 24x24 CAD Icon Toolbar (P2-FE-2) */}
        <div className="sv-toolbar">
          <button
            type="button"
            className="tb-btn"
            data-tooltip="Add/Delete Curves (Multi-Screen)"
            onClick={() => setCurvesModalOpen(true)}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <path d="M2 12l3-4 3 2 4-6" stroke="#cc0000" />
              <path d="M11 11h4M13 9v4" />
            </svg>
          </button>
          <button
            type="button"
            className="tb-btn"
            data-tooltip="Add Screen (New Subplot)"
            onClick={() => setScreens((prev) => addSimviewScreen(prev, signals))}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <rect x="2" y="2" width="12" height="5" />
              <rect x="2" y="9" width="12" height="5" strokeDasharray="2 1" />
              <path d="M8 10.5v2M7 11.5h2" />
            </svg>
          </button>
          <button
            type="button"
            className="tb-btn"
            data-tooltip="Y-Axis Settings (Per Screen)"
            onClick={() => setYAxisModalOpen(true)}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <path d="M4 2v12M2.5 4L4 2l1.5 2M2.5 12L4 14l1.5-2" />
              <path d="M8 5h6M8 8h4M8 11h6" />
            </svg>
          </button>
          <div className="tb-sep" />
          <button
            type="button"
            className={`tb-btn ${zoomAxis === "x" ? "active" : ""}`}
            data-tooltip="Zoom X (Horizontal Time Zoom — Drag left/right)"
            onClick={() => {
              setZoomAxis((v) => (v === "x" ? "none" : "x"));
              setPanMode(false);
            }}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <path d="M2 8h12M4.5 5.5L2 8l2.5 2.5M11.5 5.5L14 8l-2.5 2.5" />
              <line x1="2" y1="3" x2="2" y2="13" strokeWidth="1.1" />
              <line x1="14" y1="3" x2="14" y2="13" strokeWidth="1.1" />
            </svg>
          </button>
          <button
            type="button"
            className={`tb-btn ${zoomAxis === "y" ? "active" : ""}`}
            data-tooltip="Zoom Y (Vertical Axis Zoom — Drag up/down on subplot)"
            onClick={() => {
              setZoomAxis((v) => (v === "y" ? "none" : "y"));
              setPanMode(false);
            }}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <path d="M8 2v12M5.5 4.5L8 2l2.5 2.5M5.5 11.5L8 14l2.5-2.5" />
              <line x1="3" y1="2" x2="13" y2="2" strokeWidth="1.1" />
              <line x1="3" y1="14" x2="13" y2="14" strokeWidth="1.1" />
            </svg>
          </button>
          <button
            type="button"
            className={`tb-btn ${panMode ? "active" : ""}`}
            data-tooltip="Pan / Hand Tool (Drag to pan time / Y-axis)"
            onClick={() => {
              setPanMode((v) => !v);
              setZoomAxis("none");
            }}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.25">
              <path d="M5 8V4.5a1 1 0 0 1 2 0V7M7 7V3.5a1 1 0 0 1 2 0V7M9 7V4.5a1 1 0 0 1 2 0V8M11 8V6a1 1 0 0 1 2 0v3.5c0 2.5-1.5 4.5-4.2 4.5H7.5C5.5 14 4 12.6 3.2 10.5L2.3 8.4a1 1 0 0 1 1.7-.9L5 9" />
            </svg>
          </button>
          <button
            type="button"
            className="tb-btn"
            data-tooltip="Fit All (Reset X & Y Zoom + Cursors)"
            onClick={() => {
              setZoomRange(null);
              setScreens((prev) => prev.map((s) => ({ ...s, yMin: null, yMax: null })));
              setFMinInput("0");
              setFMaxInput("");
              setFftSettings((prev) => ({ ...prev, fMinHz: 0, fMaxHz: null }));
              setX1Norm(0.25);
              setX2Norm(0.72);
              onStatus("SIMVIEW Fit All (reset X & Y axes)");
            }}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <path d="M2 5V2h3M11 2h3v3M14 11v3h-3M5 14H2v-3" />
            </svg>
          </button>
          <button
            type="button"
            className={`tb-btn ${cursorsOn && !panMode && zoomAxis === "none" ? "active" : ""}`}
            data-tooltip="Cursor Measure (X1 / X2)"
            onClick={() => {
              if (panMode || zoomAxis !== "none") {
                setPanMode(false);
                setZoomAxis("none");
                setCursorsOn(true);
              } else {
                setCursorsOn((v) => !v);
              }
            }}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <line x1="5" y1="2" x2="5" y2="14" stroke="#0055dd" strokeDasharray="2 1" />
              <line x1="11" y1="2" x2="11" y2="14" stroke="#cc0000" strokeDasharray="2 1" />
              <path d="M5 8h6" />
            </svg>
          </button>
          <button
            type="button"
            className={`tb-btn ${fftOn ? "active" : ""}`}
            data-tooltip="FFT Spectrum View"
            onClick={() => setFftOn((v) => !v)}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
              <path d="M2 13h12" strokeWidth="1.1" />
              <path d="M4 13V4M7 13V7M10 13V9M13 13V11" stroke="#0044cc" />
            </svg>
          </button>
          <button
            type="button"
            className={`tb-btn ${serialOpen ? "active" : ""}`}
            data-tooltip="Serial / Bus Monitor (Time-Synced Cursor Jump)"
            onClick={() => setSerialOpen((v) => !v)}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <rect x="1.5" y="2.5" width="13" height="11" />
              <path d="M3.5 6l2 2-2 2M7 10h5" />
            </svg>
          </button>
          <div className="tb-sep" />
          <button type="button" className="tb-btn" data-tooltip="Export CSV" onClick={onExportCsv}>
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.2">
              <path d="M3 2h7l3 3v9H3V2z" />
              <path d="M5 8h6M5 10.5h6M5 13h4" />
            </svg>
          </button>
          <button type="button" className="tb-btn" data-tooltip="Export PNG" onClick={() => void handleExportPng()}>
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.2">
              <rect x="2" y="3" width="12" height="10" />
              <circle cx="5.5" cy="6.5" r="1.2" fill="currentColor" />
              <path d="M2 11l3.5-3 2.5 2 2.5-2.5L14 11" />
            </svg>
          </button>
          <button type="button" className="tb-btn" data-tooltip="Export SVG Vector" onClick={() => void handleExportSvg()}>
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.2">
              <path d="M2 12c3-8 9-8 12 0" />
              <circle cx="2" cy="12" r="1.3" fill="currentColor" />
              <circle cx="14" cy="12" r="1.3" fill="currentColor" />
              <path d="M8 4v4" />
            </svg>
          </button>
          <div className="tb-sep" />
          <button type="button" className="tb-btn" data-tooltip="Save Result (.esim.res)" onClick={onSaveResult}>
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <path d="M2 2h10l2 2v10H2V2z" />
              <rect x="4" y="2" width="6" height="4" />
              <rect x="4" y="9" width="8" height="5" />
            </svg>
          </button>
          <button type="button" className="tb-btn" data-tooltip="Open Result (.esim.res)" onClick={onOpenResult}>
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
              <path d="M2 4h4l2 2h6v7H2V4z" />
            </svg>
          </button>
        </div>

        {/* FFT Controls Sub-bar (Phase 2.2) */}
        {fftOn && (
          <div className="sv-subbar">
            <label className="sv-field">
              <span>Fmin:</span>
              <input
                type="text"
                value={fMinInput}
                placeholder="0"
                onChange={(e) => {
                  setFMinInput(e.target.value);
                  applyFftRange(e.target.value, fMaxInput);
                }}
              />
            </label>
            <label className="sv-field">
              <span>Fmax:</span>
              <input
                type="text"
                value={fMaxInput}
                placeholder="Auto (50k)"
                onChange={(e) => {
                  setFMaxInput(e.target.value);
                  applyFftRange(fMinInput, e.target.value);
                }}
              />
            </label>
            <button
              type="button"
              className="sv-btn"
              onClick={() => {
                setFMinInput("0");
                setFMaxInput("");
                setFftSettings((prev) => ({ ...prev, fMinHz: 0, fMaxHz: null }));
              }}
            >
              Auto
            </button>
            <div className="tb-sep" />
            <button
              type="button"
              className={`sv-btn ${fftSettings.scale === "linear" ? "active" : ""}`}
              onClick={() => setFftSettings((prev) => ({ ...prev, scale: "linear" }))}
            >
              Linear
            </button>
            <button
              type="button"
              className={`sv-btn ${fftSettings.scale === "db" ? "active" : ""}`}
              onClick={() => setFftSettings((prev) => ({ ...prev, scale: "db" }))}
            >
              dB
            </button>
            <div className="tb-sep" />
            <label className="sv-check">
              <input
                type="checkbox"
                checked={fftSettings.hideDc}
                onChange={(e) =>
                  setFftSettings((prev) => ({ ...prev, hideDc: e.target.checked }))
                }
              />
              <span>Hide DC (0 Hz)</span>
            </label>
          </div>
        )}

        <div id="sv-canvas-wrap" ref={wrapRef}>
          <canvas id="sv-canvas" ref={baseCanvasRef} />
          <canvas
            id="sv-overlay-canvas"
            ref={overlayCanvasRef}
            style={{
              cursor: panMode
                ? "grab"
                : zoomAxis === "x"
                ? "ew-resize"
                : zoomAxis === "y"
                ? "ns-resize"
                : "crosshair",
            }}
            onMouseDown={handleCanvasMouseDown}
            onDoubleClick={handleCanvasDoubleClick}
          />
        </div>

        {serialOpen && (
          <SerialMonitor
            logs={serialLogs}
            onJumpToTime={handleJumpToTime}
            onClose={() => setSerialOpen(false)}
          />
        )}

        {!fftOn && displayedSignals.length > 0 && (
          <div className="sv-snap-bar" id="sv-snap-bar">
            <span className="sv-snap-label">Cursor Snap:</span>
            <select
              aria-label="Snap Cursor"
              value={snapCursor}
              onChange={(e) => setSnapCursor(e.target.value === "x2" ? "x2" : "x1")}
            >
              <option value="x1">X1</option>
              <option value="x2">X2</option>
            </select>
            <select
              aria-label="Snap Signal"
              value={activeSnapSignal}
              onChange={(e) => setSnapSignal(e.target.value)}
            >
              {displayedSignals.map((sig) => (
                <option key={sig} value={sig}>
                  {sig}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="sv-btn"
              data-tooltip="Move selected cursor to Absolute Maximum in current view"
              onClick={() => void handleCursorSnap("absMax")}
            >
              Abs Max
            </button>
            <button
              type="button"
              className="sv-btn"
              data-tooltip="Move selected cursor to Absolute Minimum in current view"
              onClick={() => void handleCursorSnap("absMin")}
            >
              Abs Min
            </button>
            <button
              type="button"
              className="sv-btn"
              data-tooltip="Move selected cursor to Relative Maximum between X1 and X2"
              onClick={() => void handleCursorSnap("relMax")}
            >
              Rel Max
            </button>
            <button
              type="button"
              className="sv-btn"
              data-tooltip="Move selected cursor to Relative Minimum between X1 and X2"
              onClick={() => void handleCursorSnap("relMin")}
            >
              Rel Min
            </button>
          </div>
        )}

        <div id="sv-measure-bar">
          {fftOn ? (
            <table className="sv-table">
              <thead>
                <tr>
                  <th>Signal</th>
                  <th>F1</th>
                  <th>F2</th>
                  <th>dF</th>
                  <th>Mag1 ({fftSettings.scale === "db" ? "dB" : "V/A"})</th>
                  <th>Mag2 ({fftSettings.scale === "db" ? "dB" : "V/A"})</th>
                  <th>Fundamental</th>
                  <th>THD %</th>
                </tr>
              </thead>
              <tbody>
                {fftMeasureRows.map((row) => (
                  <tr key={row.name}>
                    <td style={{ color: row.color }}>{row.name}</td>
                    <td>{row.f1Str}</td>
                    <td>{row.f2Str}</td>
                    <td>{row.dfStr}</td>
                    <td>{row.mag1.toFixed(2)}</td>
                    <td>{row.mag2.toFixed(2)}</td>
                    <td>{row.fundamentalStr}</td>
                    <td>{row.thdPct.toFixed(2)}%</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <table className="sv-table">
              <thead>
                <tr>
                  <th>Signal</th>
                  <th>X1 (ms)</th>
                  <th>X2 (ms)</th>
                  <th>dX (ms)</th>
                  <th>Y1</th>
                  <th>Y2</th>
                  <th>dY</th>
                  <th>AVG</th>
                  <th>RMS</th>
                  <th>Ripple (pk-pk)</th>
                </tr>
              </thead>
              <tbody>
                {measureRows.map((row) => (
                  <tr
                    key={row.name}
                    title="Double-Click to remove this signal from screen"
                    style={{ cursor: "pointer" }}
                    onDoubleClick={() => {
                      setScreens((prev) =>
                        prev.map((scr) => ({
                          ...scr,
                          signals: scr.signals.filter((s) => s !== row.name),
                        })),
                      );
                      onStatus(`Removed ${row.name} from SIMVIEW screen.`);
                    }}
                  >
                    <td style={{ color: row.color }}>{row.name}</td>
                    <td>{row.x1.toFixed(3)}</td>
                    <td>{row.x2.toFixed(3)}</td>
                    <td>{row.dx.toFixed(3)}</td>
                    <td>{formatEngUnit(row.y1, row.unit)}</td>
                    <td>{formatEngUnit(row.y2, row.unit)}</td>
                    <td>{formatEngUnit(row.dy, row.unit)}</td>
                    <td>{formatEngUnit(row.avg, row.unit)}</td>
                    <td>{formatEngUnit(row.rms, row.unit)}</td>
                    <td>{formatEngUnit(row.ripple, row.unit)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>

      {curvesModalOpen && (
        <CurvesDialog
          screens={screens}
          allSignals={signals}
          initialScreenId={curvesModalScreenId}
          onSetScreenSignals={(screenId, nextSigs) =>
            setScreens((prev) => setScreenSignals(prev, screenId, nextSigs))
          }
          onAddScreen={() => setScreens((prev) => addSimviewScreen(prev, signals))}
          onRemoveScreen={(screenId) =>
            setScreens((prev) => removeSimviewScreen(prev, screenId))
          }
          onClose={() => {
            setCurvesModalOpen(false);
            setCurvesModalScreenId(undefined);
          }}
        />
      )}

      {/* Manual Y-Axis Per-Screen Dialog (Phase 2.2) */}
      {yAxisModalOpen && (
        <div id="yaxis-dialog" className="cad-dialog open" onMouseDown={(e) => e.stopPropagation()}>
          <div className="dlg-titlebar">
            <span>SIMVIEW — Y-Axis Settings (Per Screen)</span>
            <span className="dlg-close" onClick={() => setYAxisModalOpen(false)}>
              ×
            </span>
          </div>
          <div className="dlg-body">
            {screens.map((scr, idx) => (
              <div key={scr.id} className="yaxis-row">
                <span className="yaxis-label">
                  Screen {idx + 1} ({scr.signals.join(", ") || "Empty"}):
                </span>
                <input
                  type="number"
                  step="any"
                  placeholder="Auto Min"
                  value={scr.yMin ?? ""}
                  onChange={(e) => {
                    const raw = e.target.value.trim();
                    const v = raw === "" ? null : Number(raw);
                    setScreens((prev) =>
                      setScreenYAxis(
                        prev,
                        scr.id,
                        v !== null && Number.isFinite(v) ? v : null,
                        scr.yMax ?? null,
                      ),
                    );
                  }}
                />
                <input
                  type="number"
                  step="any"
                  placeholder="Auto Max"
                  value={scr.yMax ?? ""}
                  onChange={(e) => {
                    const raw = e.target.value.trim();
                    const v = raw === "" ? null : Number(raw);
                    setScreens((prev) =>
                      setScreenYAxis(
                        prev,
                        scr.id,
                        scr.yMin ?? null,
                        v !== null && Number.isFinite(v) ? v : null,
                      ),
                    );
                  }}
                />
                <button
                  type="button"
                  className="cad-btn"
                  onClick={() => setScreens((prev) => setScreenYAxis(prev, scr.id, null, null))}
                >
                  Auto
                </button>
              </div>
            ))}
          </div>
          <div className="dlg-footer">
            <button
              type="button"
              className="cad-btn primary"
              onClick={() => setYAxisModalOpen(false)}
            >
              OK
            </button>
          </div>
        </div>
      )}
    </>
  );
};
