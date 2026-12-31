import type { FftSpectrum, WaveformBinaryChunk } from "../bridge/engine_client";
import type { CadTheme } from "../state/ui_store";
import {
  getSignalStyle,
  type FftViewSettings,
  type SimviewScreen,
  type ZoomRange,
} from "./simview_store";

export const PLOT_PAD_L = 58;
export const PLOT_PAD_R = 34;
export const PLOT_PAD_T = 18;
export const PLOT_PAD_B = 28;

export interface ZoomDragBox {
  axis: "x" | "y";
  startX: number;
  endX: number;
  startY?: number;
  endY?: number;
  screenIdx?: number;
}

export interface PlotDrawOptions {
  screens: SimviewScreen[];
  allSignals: string[];
  chunks: Record<string, WaveformBinaryChunk>;
  fftMap: Record<string, FftSpectrum>;
  fftSettings: FftViewSettings;
  theme: CadTheme;
  fftOn: boolean;
  cursorsOn: boolean;
  x1Norm: number;
  x2Norm: number;
  zoomRange: ZoomRange | null;
  zoomDragNorm: ZoomDragBox | null;
  tStop: number;
}

const chunkBoundsCache = new WeakMap<WaveformBinaryChunk, { min: number; max: number }>();

function getChunkBounds(ch: WaveformBinaryChunk): { min: number; max: number } {
  const cached = chunkBoundsCache.get(ch);
  if (cached) return cached;
  let mn = Infinity;
  let mx = -Infinity;
  const vals = ch.values;
  for (let i = 0; i < vals.length; i++) {
    const v = vals[i];
    if (v < mn) mn = v;
    if (v > mx) mx = v;
  }
  const res = !Number.isFinite(mn) || !Number.isFinite(mx) ? { min: 0, max: 1 } : { min: mn, max: mx };
  chunkBoundsCache.set(ch, res);
  return res;
}

function syncCanvasSize(
  canvas: HTMLCanvasElement,
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
): void {
  const dpr = window.devicePixelRatio || 1;
  const targetW = Math.max(1, Math.floor(width * dpr));
  const targetH = Math.max(1, Math.floor(height * dpr));
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
}

function roundNiceFreqHz(hz: number): number {
  const safe = Math.max(100, hz);
  const exp = Math.pow(10, Math.floor(Math.log10(safe)));
  const norm = safe / exp;
  if (norm <= 1) return 1 * exp;
  if (norm <= 2) return 2 * exp;
  if (norm <= 2.5) return 2.5 * exp;
  if (norm <= 5) return 5 * exp;
  return 10 * exp;
}

/**
 * Compute engineering-friendly "nice" tick values using 1, 2, 5 × 10^n intervals (P2-FE-1).
 */
export function computeNiceTicks(min: number, max: number, targetCount = 5): number[] {
  if (!Number.isFinite(min) || !Number.isFinite(max) || max <= min) {
    return [min];
  }
  const range = max - min;
  const roughStep = range / Math.max(1, targetCount);
  const exp = Math.floor(Math.log10(roughStep));
  const frac = roughStep / Math.pow(10, exp);
  let niceFrac = 1;
  if (frac <= 1) niceFrac = 1;
  else if (frac <= 2) niceFrac = 2;
  else if (frac <= 2.5) niceFrac = 2.5;
  else if (frac <= 5) niceFrac = 5;
  else niceFrac = 10;
  const step = niceFrac * Math.pow(10, exp);
  const start = Math.ceil(min / step) * step;
  const ticks: number[] = [];
  for (let v = start; v <= max + step * 1e-6; v += step) {
    ticks.push(Math.abs(v) < step * 1e-9 ? 0 : Number(v.toPrecision(10)));
  }
  return ticks;
}

/**
 * V2.0.0 Engineering Auto-Unit Formatter (1–999 scale down to µV / nV — task_v2.0.0 §2.2).
 */
export function formatEngUnit(val: number, baseUnit = ""): string {
  const unit = baseUnit.trim();
  if (!Number.isFinite(val)) return unit ? `0 ${unit}` : "0";
  const abs = Math.abs(val);
  if (abs === 0 || abs < 1e-9) {
    return unit ? `0 ${unit}` : "0";
  }
  let scaled = val;
  let prefix = "";
  if (abs >= 1e6) {
    scaled = val / 1e6;
    prefix = "M";
  } else if (abs >= 1e3) {
    scaled = val / 1e3;
    prefix = "k";
  } else if (abs >= 1) {
    scaled = val;
    prefix = "";
  } else if (abs >= 1e-3) {
    scaled = val * 1e3;
    prefix = "m";
  } else if (abs >= 1e-6) {
    scaled = val * 1e6;
    prefix = "µ";
  } else {
    scaled = val * 1e9;
    prefix = "n";
  }

  const sAbs = Math.abs(scaled);
  const dec = sAbs >= 100 ? 1 : sAbs >= 10 ? 2 : 3;
  const numStr = scaled.toFixed(dec).replace(/\.?0+$/, (m) => (m.startsWith(".") ? "" : m));
  // Keep at least 1 decimal for cleaner alignment when fractional
  const finalNum = numStr === "-0" ? "0" : numStr;
  const suffix = `${prefix}${unit}`;
  return suffix ? `${finalNum} ${suffix}` : finalNum;
}

function formatAxisNum(val: number, step: number, baseUnit = ""): string {
  if (Math.abs(val) < 1e-9) return baseUnit ? `0${baseUnit}` : "0";
  if (baseUnit && Math.abs(val) < 1) {
    return formatEngUnit(val, baseUnit).replace(/\s+/g, "");
  }
  if (baseUnit && Math.abs(val) >= 1000) {
    return formatEngUnit(val, baseUnit).replace(/\s+/g, "");
  }
  if (step >= 1) return String(Math.round(val * 100) / 100);
  const dec = Math.min(4, Math.max(1, Math.ceil(-Math.log10(Math.max(step, 1e-12)))));
  return val.toFixed(dec);
}

function formatTimeTickMs(tSec: number, stepSec: number): string {
  const safeStep = Math.max(1e-12, Math.abs(stepSec));
  if (safeStep < 1e-7) {
    // Nanosecond scale (< 0.1 µs step)
    const ns = tSec * 1e9;
    const stepNs = safeStep * 1e9;
    if (Math.abs(ns) < stepNs * 1e-6) return "0ns";
    const dec = stepNs >= 1 ? 0 : Math.min(3, Math.ceil(-Math.log10(stepNs)));
    return `${dec === 0 ? Math.round(ns) : ns.toFixed(dec)}ns`;
  }
  if (safeStep < 1e-5) {
    // Microsecond scale (< 0.01 ms step) — prevents duplicate "1.340ms | 1.340ms" on deep zoom
    const us = tSec * 1e6;
    const stepUs = safeStep * 1e6;
    if (Math.abs(us) < stepUs * 1e-6) return "0µs";
    const dec = stepUs >= 1 ? 0 : Math.min(3, Math.ceil(-Math.log10(stepUs)));
    return `${dec === 0 ? Math.round(us) : us.toFixed(dec)}µs`;
  }
  const ms = tSec * 1000;
  const stepMs = safeStep * 1000;
  if (Math.abs(ms) < stepMs * 1e-6) return "0ms";
  if (stepMs >= 1) return `${Math.round(ms * 10) / 10}ms`;
  const dec = Math.min(3, Math.max(1, Math.ceil(-Math.log10(stepMs))));
  return `${ms.toFixed(dec)}ms`;
}

export function computeFftFreqRange(
  screens: SimviewScreen[],
  fftMap: Record<string, FftSpectrum>,
  settings: FftViewSettings,
): { fMinHz: number; fMaxHz: number } {
  const fMinHz = Math.max(0, settings.fMinHz || 0);
  if (settings.fMaxHz !== null && settings.fMaxHz > fMinHz) {
    return { fMinHz, fMaxHz: settings.fMaxHz };
  }

  let nyquist = 0;
  let significantMaxHz = 0;
  let maxFundamental = 0;

  for (const scr of screens) {
    for (const sig of scr.signals) {
      const spec = fftMap[sig];
      if (!spec || spec.frequencies.length === 0) continue;
      const lastF = spec.frequencies[spec.frequencies.length - 1];
      if (lastF > nyquist) nyquist = lastF;
      if (spec.fundamentalHz > maxFundamental) maxFundamental = spec.fundamentalHz;

      const startBin = settings.hideDc ? 1 : 0;
      let peak = 0;
      for (let i = startBin; i < spec.magnitudes.length; i++) {
        if (spec.magnitudes[i] > peak) peak = spec.magnitudes[i];
      }
      const thresh = peak * 0.005;
      for (let i = startBin; i < spec.magnitudes.length; i++) {
        if (spec.magnitudes[i] > thresh && spec.frequencies[i] > significantMaxHz) {
          significantMaxHz = spec.frequencies[i];
        }
      }
    }
  }

  const target = Math.max(significantMaxHz * 1.15, maxFundamental * 5, 50_000);
  const capped = nyquist > 0 ? Math.min(nyquist, Math.max(target, Math.min(nyquist, 100_000))) : 100_000;
  const fMaxHz = Math.max(fMinHz + 100, roundNiceFreqHz(capped));
  return { fMinHz, fMaxHz: nyquist > 0 ? Math.min(nyquist, fMaxHz) : fMaxHz };
}

export function formatFreqTick(hz: number, stepHz?: number): string {
  const safeStep = stepHz !== undefined && Number.isFinite(stepHz) ? Math.abs(stepHz) : Math.max(1, Math.abs(hz) * 0.1);
  if (Math.abs(hz) < safeStep * 1e-6) return "0Hz";
  if (Math.abs(hz) >= 1000) {
    const khz = hz / 1000;
    const stepKhz = safeStep / 1000;
    const dec = stepKhz >= 1 ? 0 : Math.min(3, Math.max(1, Math.ceil(-Math.log10(Math.max(stepKhz, 1e-6)))));
    return `${dec === 0 ? Math.round(khz) : khz.toFixed(dec)}kHz`;
  }
  const dec = safeStep >= 1 ? 0 : Math.min(3, Math.max(1, Math.ceil(-Math.log10(Math.max(safeStep, 1e-6)))));
  return `${dec === 0 ? Math.round(hz) : hz.toFixed(dec)}Hz`;
}

function toFftYVal(mag: number, scale: "linear" | "db"): number {
  if (scale === "db") {
    return Math.max(-100, 20 * Math.log10(Math.max(mag, 1e-5)));
  }
  return mag;
}

export function computeScreenYBounds(
  screen: SimviewScreen,
  opts: PlotDrawOptions,
  fMinHz: number,
  fMaxHz: number,
): { minV: number; maxV: number } {
  const hasManualMin = typeof screen.yMin === "number" && Number.isFinite(screen.yMin);
  const hasManualMax = typeof screen.yMax === "number" && Number.isFinite(screen.yMax);

  if (!opts.fftOn) {
    if (hasManualMin && hasManualMax && screen.yMax! > screen.yMin!) {
      return { minV: screen.yMin!, maxV: screen.yMax! };
    }
    let dataMin = Infinity;
    let dataMax = -Infinity;
    for (const sigName of screen.signals) {
      const ch = opts.chunks[sigName];
      if (!ch || ch.pointCount === 0) continue;
      const b = getChunkBounds(ch);
      if (b.min < dataMin) dataMin = b.min;
      if (b.max > dataMax) dataMax = b.max;
    }
    if (!Number.isFinite(dataMin) || !Number.isFinite(dataMax)) {
      dataMin = 0;
      dataMax = 1;
    }
    // Phase 2.2 Rule: Always include 0 in default time-domain auto-range + 10% top/bottom margin
    const baseMin = Math.min(0, dataMin);
    const baseMax = Math.max(0, dataMax);
    const span = Math.max(baseMax - baseMin, 1e-6);
    const autoMin = baseMin - 0.1 * span;
    const autoMax = baseMax + 0.1 * span;
    const minV = hasManualMin ? screen.yMin! : autoMin;
    const maxV = hasManualMax ? screen.yMax! : autoMax;
    return maxV > minV ? { minV, maxV } : { minV: autoMin, maxV: autoMax };
  }

  // FFT Y-Axis bounds
  const isDb = opts.fftSettings.scale === "db";
  let minV = isDb ? -100 : 0;
  let maxV = isDb ? -100 : 0;
  let found = false;

  for (const sigName of screen.signals) {
    const spec = opts.fftMap[sigName];
    if (!spec) continue;
    const startBin = opts.fftSettings.hideDc ? 1 : 0;
    for (let i = startBin; i < spec.frequencies.length; i++) {
      const f = spec.frequencies[i];
      if (f < fMinHz || f > fMaxHz) continue;
      const yv = toFftYVal(spec.magnitudes[i], opts.fftSettings.scale);
      if (!found) {
        maxV = yv;
        if (isDb) minV = Math.min(-80, yv - 40);
        found = true;
      } else if (yv > maxV) {
        maxV = yv;
      }
    }
  }

  if (!found) {
    return isDb ? { minV: -100, maxV: 0 } : { minV: 0, maxV: 1 };
  }
  if (isDb) {
    maxV = Math.ceil((maxV + 6) / 10) * 10;
    minV = Math.min(-80, maxV - 80);
    return { minV, maxV };
  }
  const span = Math.max(maxV, 1e-6);
  return { minV: 0, maxV: maxV + 0.1 * span };
}

/**
 * Layer 1 (Static Waveform Canvas): Grid, Ticks, Legends, and Curves ONLY.
 * Never redrawn during Cursor X1/X2 or Zoom Box dragging.
 */
export function drawSimviewBasePlot(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
  opts: PlotDrawOptions,
): void {
  const ctx = canvas.getContext("2d");
  if (!ctx || width <= 0 || height <= 0) return;

  syncCanvasSize(canvas, ctx, width, height);

  const isDark = opts.theme === "dark";
  const bg = isDark ? "#121216" : "#ffffff";
  const gridCol = isDark ? "#2a2a35" : "#dcdcdc";
  const zeroCol = isDark ? "#525266" : "#999999";
  const axisCol = isDark ? "#9a9aa8" : "#333333";
  const txtCol = isDark ? "#e6e6eb" : "#111111";

  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, width, height);

  const screens = opts.screens.length > 0 ? opts.screens : [{ id: "empty", signals: [] }];
  const plotW = Math.max(40, width - PLOT_PAD_L - PLOT_PAD_R);
  const plotAreaH = Math.max(40, height - PLOT_PAD_T - PLOT_PAD_B);
  const singleH = plotAreaH / screens.length;

  const tStart = opts.zoomRange?.tStart ?? 0;
  const tEnd = opts.zoomRange?.tEnd ?? opts.tStop;
  const tSpan = Math.max(1e-12, tEnd - tStart);

  const { fMinHz, fMaxHz } = computeFftFreqRange(screens, opts.fftMap, opts.fftSettings);
  const fSpan = Math.max(1, fMaxHz - fMinHz);

  screens.forEach((screen, sIdx) => {
    const top = PLOT_PAD_T + sIdx * singleH;
    const bot = top + singleH - 22;
    const h = Math.max(20, bot - top);

    const { minV, maxV } = computeScreenYBounds(screen, opts, fMinHz, fMaxHz);
    const vSpan = Math.max(1e-9, maxV - minV);

    // Finer Nice-Tick dashed gridlines & Y/X labels scaled to subplot height (V1.2.0)
    const targetYTicks = Math.max(5, Math.min(10, Math.floor(h / 28)));
    const yTicks = computeNiceTicks(minV, maxV, targetYTicks);
    const yStep = yTicks.length >= 2 ? yTicks[1] - yTicks[0] : vSpan / targetYTicks;
    const xTicks = opts.fftOn
      ? computeNiceTicks(fMinHz, fMaxHz, 6)
      : computeNiceTicks(tStart, tEnd, 6);

    const primarySig = screen.signals[0];
    const primaryUnit = primarySig
      ? getSignalStyle(primarySig, Math.max(0, opts.allSignals.indexOf(primarySig))).unit
      : "";
    ctx.strokeStyle = gridCol;
    ctx.lineWidth = 1;
    ctx.setLineDash([3, 3]);
    for (const val of yTicks) {
      const gy = bot - ((val - minV) / vSpan) * h;
      ctx.beginPath();
      ctx.moveTo(PLOT_PAD_L, gy);
      ctx.lineTo(PLOT_PAD_L + plotW, gy);
      ctx.stroke();

      ctx.fillStyle = txtCol;
      ctx.font = "10px Consolas, monospace";
      ctx.textAlign = "right";
      const lbl =
        opts.fftOn && opts.fftSettings.scale === "db"
          ? `${Math.round(val)}dB`
          : formatAxisNum(val, yStep, primaryUnit);
      ctx.fillText(lbl, PLOT_PAD_L - 6, gy + 3);
    }
    for (const tv of xTicks) {
      const ratio = opts.fftOn ? (tv - fMinHz) / fSpan : (tv - tStart) / tSpan;
      const gx = PLOT_PAD_L + ratio * plotW;
      ctx.beginPath();
      ctx.moveTo(gx, top);
      ctx.lineTo(gx, bot);
      ctx.stroke();
    }

    // Prominent subtle Y = 0 dashed reference line when 0 is within Y-axis range
    if (!opts.fftOn && minV <= 0 && maxV >= 0) {
      const yZero = bot - ((0 - minV) / vSpan) * h;
      ctx.strokeStyle = zeroCol;
      ctx.lineWidth = 1;
      ctx.setLineDash([5, 3]);
      ctx.beginPath();
      ctx.moveTo(PLOT_PAD_L, yZero);
      ctx.lineTo(PLOT_PAD_L + plotW, yZero);
      ctx.stroke();
    }

    ctx.setLineDash([]);
    ctx.strokeStyle = axisCol;
    ctx.strokeRect(PLOT_PAD_L, top, plotW, h);

    // Multi-signal Legend in top-left of this screen
    let legendX = PLOT_PAD_L + 6;
    ctx.font = "bold 11px Consolas, monospace";
    ctx.textAlign = "left";
    screen.signals.forEach((sigName) => {
      const globalIdx = Math.max(0, opts.allSignals.indexOf(sigName));
      const meta = getSignalStyle(sigName, globalIdx);
      const unitStr = opts.fftOn && opts.fftSettings.scale === "db" ? "dB" : meta.unit;
      const text = `${sigName} [${unitStr}]${opts.fftOn ? " FFT" : ""}`;
      ctx.fillStyle = meta.color;
      ctx.fillText(text, legendX, top + 12);
      legendX += ctx.measureText(text).width + 14;
    });

    // Clip curve drawing strictly inside subplot frame
    ctx.save();
    ctx.beginPath();
    ctx.rect(PLOT_PAD_L, top, plotW, h);
    ctx.clip();

    screen.signals.forEach((sigName) => {
      const globalIdx = Math.max(0, opts.allSignals.indexOf(sigName));
      const meta = getSignalStyle(sigName, globalIdx);
      ctx.strokeStyle = meta.color;
      ctx.lineWidth = 1.5;
      ctx.lineJoin = "bevel";
      ctx.beginPath();

      if (!opts.fftOn) {
        const ch = opts.chunks[sigName];
        if (!ch || ch.pointCount === 0) return;
        const N = ch.pointCount;

        if (ch.mode === "minmax" && ch.values.length >= N * 2) {
          // Phase 2.2: Sharp Continuous Min-Max rendering (zero gaps when zoomed out)
          for (let i = 0; i < N; i++) {
            const px = PLOT_PAD_L + ((ch.time[i] - tStart) / tSpan) * plotW;
            const yLow = bot - ((ch.values[i * 2] - minV) / vSpan) * h;
            const yHigh = bot - ((ch.values[i * 2 + 1] - minV) / vSpan) * h;
            const yMid = (yLow + yHigh) * 0.5;
            const spread = Math.abs(yLow - yHigh);

            if (i === 0) {
              if (spread < 1.2) {
                ctx.moveTo(px, yMid);
              } else {
                ctx.moveTo(px, yHigh);
                ctx.lineTo(px, yLow);
              }
            } else if (spread < 1.2) {
              ctx.lineTo(px, yMid);
            } else {
              ctx.lineTo(px, yHigh);
              ctx.lineTo(px, yLow);
              ctx.lineTo(px, yMid);
            }
          }
        } else {
          for (let i = 0; i < N; i++) {
            const px = PLOT_PAD_L + ((ch.time[i] - tStart) / tSpan) * plotW;
            const py = bot - ((ch.values[i] - minV) / vSpan) * h;
            if (i === 0) ctx.moveTo(px, py);
            else ctx.lineTo(px, py);
          }
        }
      } else {
        // Real FFT Spectrum stems (respecting Fmin, Fmax, Linear/dB, Hide DC)
        const spec = opts.fftMap[sigName];
        if (!spec || spec.frequencies.length === 0) return;
        const startBin = opts.fftSettings.hideDc ? 1 : 0;
        for (let b = startBin; b < spec.frequencies.length; b++) {
          const f = spec.frequencies[b];
          if (f < fMinHz || f > fMaxHz) continue;
          const px = PLOT_PAD_L + ((f - fMinHz) / fSpan) * plotW;
          const yv = toFftYVal(spec.magnitudes[b], opts.fftSettings.scale);
          const py = bot - ((yv - minV) / vSpan) * h;
          ctx.moveTo(px, bot);
          ctx.lineTo(px, py);
        }
      }
      ctx.stroke();
    });

    ctx.restore();
  });

  // X-axis Nice Ticks
  const xTicksMain = opts.fftOn
    ? computeNiceTicks(fMinHz, fMaxHz, 6)
    : computeNiceTicks(tStart, tEnd, 6);
  const xStepMain = xTicksMain.length >= 2 ? xTicksMain[1] - xTicksMain[0] : opts.fftOn ? fSpan / 6 : tSpan / 6;

  ctx.fillStyle = txtCol;
  ctx.font = "10px Consolas, monospace";
  ctx.textAlign = "center";
  for (const tv of xTicksMain) {
    const ratio = opts.fftOn ? (tv - fMinHz) / fSpan : (tv - tStart) / tSpan;
    const gx = PLOT_PAD_L + ratio * plotW;
    const lbl = opts.fftOn ? formatFreqTick(tv, xStepMain) : formatTimeTickMs(tv, xStepMain);
    ctx.fillText(lbl, gx, height - 8);
  }
}

/**
 * Layer 2 (Transparent Interactive Overlay Canvas): Cursors X1/X2 and Zoom Drag Box.
 * Works in BOTH Time-Domain and FFT modes (V1.3.0).
 */
export function drawSimviewOverlay(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
  opts: Pick<PlotDrawOptions, "theme" | "fftOn" | "cursorsOn" | "x1Norm" | "x2Norm" | "zoomDragNorm">,
): void {
  const ctx = canvas.getContext("2d");
  if (!ctx || width <= 0 || height <= 0) return;

  syncCanvasSize(canvas, ctx, width, height);

  const isDark = opts.theme === "dark";
  const plotW = Math.max(40, width - PLOT_PAD_L - PLOT_PAD_R);
  const plotAreaH = Math.max(40, height - PLOT_PAD_T - PLOT_PAD_B);

  // Zoom Drag Overlay (Split Zoom X horizontal band / Zoom Y vertical band — V1.2-FE-8)
  if (opts.zoomDragNorm) {
    const isY = opts.zoomDragNorm.axis === "y";
    const xA = isY
      ? PLOT_PAD_L
      : PLOT_PAD_L + Math.min(opts.zoomDragNorm.startX, opts.zoomDragNorm.endX) * plotW;
    const xB = isY
      ? PLOT_PAD_L + plotW
      : PLOT_PAD_L + Math.max(opts.zoomDragNorm.startX, opts.zoomDragNorm.endX) * plotW;
    const yA =
      isY && typeof opts.zoomDragNorm.startY === "number" && typeof opts.zoomDragNorm.endY === "number"
        ? Math.min(opts.zoomDragNorm.startY, opts.zoomDragNorm.endY)
        : PLOT_PAD_T;
    const yB =
      isY && typeof opts.zoomDragNorm.startY === "number" && typeof opts.zoomDragNorm.endY === "number"
        ? Math.max(opts.zoomDragNorm.startY, opts.zoomDragNorm.endY)
        : PLOT_PAD_T + plotAreaH - 22;
    ctx.save();
    ctx.fillStyle = isY
      ? isDark
        ? "rgba(34, 197, 94, 0.18)"
        : "rgba(21, 128, 61, 0.14)"
      : isDark
      ? "rgba(77, 166, 255, 0.18)"
      : "rgba(0, 102, 204, 0.14)";
    ctx.strokeStyle = isY ? (isDark ? "#4ade80" : "#15803d") : isDark ? "#4da6ff" : "#0066cc";
    ctx.lineWidth = 1.2;
    ctx.fillRect(xA, yA, Math.max(1, xB - xA), Math.max(1, yB - yA));
    ctx.strokeRect(xA, yA, Math.max(1, xB - xA), Math.max(1, yB - yA));
    ctx.restore();
  }

  // Dual Cursors (X1 Blue, X2 Red)
  if (opts.cursorsOn) {
    const cx1 = PLOT_PAD_L + opts.x1Norm * plotW;
    const cx2 = PLOT_PAD_L + opts.x2Norm * plotW;

    ctx.font = "10px Consolas, monospace";
    ctx.textAlign = "center";
    ctx.setLineDash([5, 3]);
    ctx.lineWidth = 1.4;
    ctx.strokeStyle = "#0055dd";
    ctx.beginPath();
    ctx.moveTo(cx1, PLOT_PAD_T);
    ctx.lineTo(cx1, height - PLOT_PAD_B);
    ctx.stroke();
    ctx.fillStyle = "#0055dd";
    ctx.fillText("X1", cx1, PLOT_PAD_T - 4);

    ctx.strokeStyle = "#dd0000";
    ctx.beginPath();
    ctx.moveTo(cx2, PLOT_PAD_T);
    ctx.lineTo(cx2, height - PLOT_PAD_B);
    ctx.stroke();
    ctx.fillStyle = "#dd0000";
    ctx.fillText("X2", cx2, PLOT_PAD_T - 4);
    ctx.setLineDash([]);
  }
}

export function drawSimviewPlot(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
  opts: PlotDrawOptions,
): void {
  drawSimviewBasePlot(canvas, width, height, opts);
}

function escapeXml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

/**
 * Export crisp publication-ready vector SVG of the current SIMVIEW Multi-Screen plot.
 */
export function exportSimviewSvg(width: number, height: number, opts: PlotDrawOptions): string {
  const isDark = opts.theme === "dark";
  const bg = isDark ? "#121216" : "#ffffff";
  const gridCol = isDark ? "#2a2a35" : "#dcdcdc";
  const zeroCol = isDark ? "#525266" : "#999999";
  const axisCol = isDark ? "#9a9aa8" : "#333333";
  const txtCol = isDark ? "#e6e6eb" : "#111111";

  const W = Math.max(400, Math.round(width));
  const H = Math.max(260, Math.round(height));
  const screens = opts.screens.length > 0 ? opts.screens : [{ id: "empty", signals: [] }];
  const plotW = Math.max(40, W - PLOT_PAD_L - PLOT_PAD_R);
  const plotAreaH = Math.max(40, H - PLOT_PAD_T - PLOT_PAD_B);
  const singleH = plotAreaH / screens.length;
  const tStart = opts.zoomRange?.tStart ?? 0;
  const tEnd = opts.zoomRange?.tEnd ?? opts.tStop;
  const tSpan = Math.max(1e-12, tEnd - tStart);
  const { fMinHz, fMaxHz } = computeFftFreqRange(screens, opts.fftMap, opts.fftSettings);
  const fSpan = Math.max(1, fMaxHz - fMinHz);

  const clipDefs: string[] = [];
  screens.forEach((_, sIdx) => {
    const top = PLOT_PAD_T + sIdx * singleH;
    const bot = top + singleH - 22;
    const h = Math.max(20, bot - top);
    clipDefs.push(
      `<clipPath id="sv-clip-${sIdx}"><rect x="${PLOT_PAD_L}" y="${top.toFixed(1)}" width="${plotW}" height="${h.toFixed(1)}"/></clipPath>`,
    );
  });

  const lines: string[] = [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">`,
    `<defs>${clipDefs.join("")}</defs>`,
    `<rect width="${W}" height="${H}" fill="${bg}"/>`,
  ];

  screens.forEach((screen, sIdx) => {
    const top = PLOT_PAD_T + sIdx * singleH;
    const bot = top + singleH - 22;
    const h = Math.max(20, bot - top);
    const { minV, maxV } = computeScreenYBounds(screen, opts, fMinHz, fMaxHz);
    const vSpan = Math.max(1e-9, maxV - minV);

    const primarySigSvg = screen.signals[0];
    const primaryUnitSvg = primarySigSvg
      ? getSignalStyle(primarySigSvg, Math.max(0, opts.allSignals.indexOf(primarySigSvg))).unit
      : "";
    const targetYTicks = Math.max(5, Math.min(10, Math.floor(h / 28)));
    const yTicks = computeNiceTicks(minV, maxV, targetYTicks);
    const yStep = yTicks.length >= 2 ? yTicks[1] - yTicks[0] : vSpan / targetYTicks;
    for (const val of yTicks) {
      const gy = bot - ((val - minV) / vSpan) * h;
      const yTxt =
        opts.fftOn && opts.fftSettings.scale === "db"
          ? `${Math.round(val)}dB`
          : formatAxisNum(val, yStep, primaryUnitSvg);
      lines.push(
        `<line x1="${PLOT_PAD_L}" y1="${gy.toFixed(1)}" x2="${PLOT_PAD_L + plotW}" y2="${gy.toFixed(1)}" stroke="${gridCol}" stroke-dasharray="3 3"/>`,
        `<text x="${PLOT_PAD_L - 6}" y="${(gy + 3).toFixed(1)}" font-family="Consolas,monospace" font-size="10" fill="${txtCol}" text-anchor="end">${escapeXml(yTxt)}</text>`,
      );
    }
    const xTicks = opts.fftOn
      ? computeNiceTicks(fMinHz, fMaxHz, 6)
      : computeNiceTicks(tStart, tEnd, 6);
    for (const tv of xTicks) {
      const ratio = opts.fftOn ? (tv - fMinHz) / fSpan : (tv - tStart) / tSpan;
      const gx = PLOT_PAD_L + ratio * plotW;
      lines.push(
        `<line x1="${gx.toFixed(1)}" y1="${top.toFixed(1)}" x2="${gx.toFixed(1)}" y2="${bot.toFixed(1)}" stroke="${gridCol}" stroke-dasharray="3 3"/>`,
      );
    }
    if (!opts.fftOn && minV <= 0 && maxV >= 0) {
      const yZero = bot - ((0 - minV) / vSpan) * h;
      lines.push(
        `<line x1="${PLOT_PAD_L}" y1="${yZero.toFixed(1)}" x2="${PLOT_PAD_L + plotW}" y2="${yZero.toFixed(1)}" stroke="${zeroCol}" stroke-dasharray="5 3"/>`,
      );
    }
    lines.push(
      `<rect x="${PLOT_PAD_L}" y="${top.toFixed(1)}" width="${plotW}" height="${h.toFixed(1)}" fill="none" stroke="${axisCol}"/>`,
    );

    let legendX = PLOT_PAD_L + 6;
    const clippedPaths: string[] = [];
    screen.signals.forEach((sigName) => {
      const globalIdx = Math.max(0, opts.allSignals.indexOf(sigName));
      const meta = getSignalStyle(sigName, globalIdx);
      const unitStr = opts.fftOn && opts.fftSettings.scale === "db" ? "dB" : meta.unit;
      const label = `${sigName} [${unitStr}]${opts.fftOn ? " FFT" : ""}`;
      lines.push(
        `<text x="${legendX}" y="${(top + 12).toFixed(1)}" font-family="Consolas,monospace" font-size="11" font-weight="bold" fill="${meta.color}">${escapeXml(label)}</text>`,
      );
      legendX += label.length * 7 + 14;

      if (!opts.fftOn) {
        const ch = opts.chunks[sigName];
        if (!ch || ch.pointCount === 0) return;
        const pathPts: string[] = [];
        for (let i = 0; i < ch.pointCount; i++) {
          const px = PLOT_PAD_L + ((ch.time[i] - tStart) / tSpan) * plotW;
          if (ch.mode === "minmax" && ch.values.length >= ch.pointCount * 2) {
            const yLow = bot - ((ch.values[i * 2] - minV) / vSpan) * h;
            const yHigh = bot - ((ch.values[i * 2 + 1] - minV) / vSpan) * h;
            const yMid = (yLow + yHigh) * 0.5;
            const spread = Math.abs(yLow - yHigh);
            if (i === 0) {
              pathPts.push(
                spread < 1.2
                  ? `M${px.toFixed(1)},${yMid.toFixed(1)}`
                  : `M${px.toFixed(1)},${yHigh.toFixed(1)}L${px.toFixed(1)},${yLow.toFixed(1)}`,
              );
            } else if (spread < 1.2) {
              pathPts.push(`L${px.toFixed(1)},${yMid.toFixed(1)}`);
            } else {
              pathPts.push(
                `L${px.toFixed(1)},${yHigh.toFixed(1)}L${px.toFixed(1)},${yLow.toFixed(1)}L${px.toFixed(1)},${yMid.toFixed(1)}`,
              );
            }
          } else {
            const py = bot - ((ch.values[i] - minV) / vSpan) * h;
            pathPts.push(`${i === 0 ? "M" : "L"}${px.toFixed(1)},${py.toFixed(1)}`);
          }
        }
        clippedPaths.push(
          `<path d="${pathPts.join(" ")}" fill="none" stroke="${meta.color}" stroke-width="1.5" stroke-linejoin="round"/>`,
        );
      } else {
        const spec = opts.fftMap[sigName];
        if (!spec || spec.frequencies.length === 0) return;
        const bars: string[] = [];
        const startBin = opts.fftSettings.hideDc ? 1 : 0;
        for (let b = startBin; b < spec.frequencies.length; b++) {
          const f = spec.frequencies[b];
          if (f < fMinHz || f > fMaxHz) continue;
          const px = PLOT_PAD_L + ((f - fMinHz) / fSpan) * plotW;
          const yv = toFftYVal(spec.magnitudes[b], opts.fftSettings.scale);
          const py = bot - ((yv - minV) / vSpan) * h;
          bars.push(`M${px.toFixed(1)},${bot.toFixed(1)}L${px.toFixed(1)},${py.toFixed(1)}`);
        }
        clippedPaths.push(
          `<path d="${bars.join(" ")}" fill="none" stroke="${meta.color}" stroke-width="1.5"/>`,
        );
      }
    });

    if (clippedPaths.length > 0) {
      lines.push(`<g clip-path="url(#sv-clip-${sIdx})">${clippedPaths.join("")}</g>`);
    }
  });

  const xTicksMain = opts.fftOn
    ? computeNiceTicks(fMinHz, fMaxHz, 6)
    : computeNiceTicks(tStart, tEnd, 6);
  const xStepMain =
    xTicksMain.length >= 2 ? xTicksMain[1] - xTicksMain[0] : opts.fftOn ? fSpan / 6 : tSpan / 6;
  for (const tv of xTicksMain) {
    const ratio = opts.fftOn ? (tv - fMinHz) / fSpan : (tv - tStart) / tSpan;
    const gx = PLOT_PAD_L + ratio * plotW;
    const lbl = opts.fftOn ? formatFreqTick(tv, xStepMain) : formatTimeTickMs(tv, xStepMain);
    lines.push(
      `<text x="${gx.toFixed(1)}" y="${H - 8}" font-family="Consolas,monospace" font-size="10" fill="${txtCol}" text-anchor="middle">${escapeXml(lbl)}</text>`,
    );
  }

  // Dual Cursors (X1 Blue, X2 Red) matching Canvas output (Time & FFT modes — V1.3.0)
  if (opts.cursorsOn) {
    const cx1 = PLOT_PAD_L + opts.x1Norm * plotW;
    const cx2 = PLOT_PAD_L + opts.x2Norm * plotW;
    const yBottom = H - PLOT_PAD_B;
    lines.push(
      `<line x1="${cx1.toFixed(1)}" y1="${PLOT_PAD_T}" x2="${cx1.toFixed(1)}" y2="${yBottom}" stroke="#0055dd" stroke-width="1.4" stroke-dasharray="5 3"/>`,
      `<text x="${cx1.toFixed(1)}" y="${PLOT_PAD_T - 4}" font-family="Consolas,monospace" font-size="10" fill="#0055dd" text-anchor="middle">X1</text>`,
      `<line x1="${cx2.toFixed(1)}" y1="${PLOT_PAD_T}" x2="${cx2.toFixed(1)}" y2="${yBottom}" stroke="#dd0000" stroke-width="1.4" stroke-dasharray="5 3"/>`,
      `<text x="${cx2.toFixed(1)}" y="${PLOT_PAD_T - 4}" font-family="Consolas,monospace" font-size="10" fill="#dd0000" text-anchor="middle">X2</text>`,
    );
  }

  lines.push("</svg>");
  return lines.join("\n");
}
