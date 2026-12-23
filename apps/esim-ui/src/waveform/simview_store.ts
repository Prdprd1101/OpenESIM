export interface SimviewScreen {
  id: string;
  signals: string[];
  yMin?: number | null;
  yMax?: number | null;
}

export interface ZoomRange {
  tStart: number;
  tEnd: number;
}

export interface FftViewSettings {
  fMinHz: number;
  fMaxHz: number | null; // null = Auto-Range
  scale: "linear" | "db";
  hideDc: boolean;
}

export function createDefaultFftSettings(): FftViewSettings {
  return {
    fMinHz: 0,
    fMaxHz: null,
    scale: "linear",
    hideDc: false,
  };
}

const SIGNAL_META: Record<string, { color: string; unit: string }> = {
  "V(vout)": { color: "#cc0000", unit: "V" },
  vout: { color: "#cc0000", unit: "V" },
  "I(L1)": { color: "#0044cc", unit: "A" },
  "L1.i": { color: "#0044cc", unit: "A" },
  "V(gate)": { color: "#008833", unit: "V" },
};

const PALETTE = ["#cc0000", "#0044cc", "#008833", "#c97a00", "#7c3aed", "#0891b2"];

export function getSignalStyle(name: string, idx: number): { color: string; unit: string } {
  if (SIGNAL_META[name]) return SIGNAL_META[name];
  const lower = name.toLowerCase();
  const unit = lower.startsWith("i(") || lower.endsWith(".i") ? "A" : "V";
  return {
    color: PALETTE[idx % PALETTE.length],
    unit,
  };
}

export function createInitialScreens(signals: string[]): SimviewScreen[] {
  if (signals.length === 0) {
    return [{ id: "scr_1", signals: [], yMin: null, yMax: null }];
  }
  const initial = signals.slice(0, 2);
  return initial.map((sig, idx) => ({
    id: `scr_${idx + 1}`,
    signals: [sig],
    yMin: null,
    yMax: null,
  }));
}

export function addSimviewScreen(
  screens: SimviewScreen[],
  allSignals: string[],
): SimviewScreen[] {
  const used = new Set(screens.flatMap((s) => s.signals));
  const unused = allSignals.find((s) => !used.has(s));
  const nextId = `scr_${Date.now()}_${screens.length + 1}`;
  return [
    ...screens,
    {
      id: nextId,
      signals: unused ? [unused] : allSignals.slice(0, 1),
      yMin: null,
      yMax: null,
    },
  ];
}

export function removeSimviewScreen(
  screens: SimviewScreen[],
  screenId: string,
): SimviewScreen[] {
  if (screens.length <= 1) return screens;
  return screens.filter((s) => s.id !== screenId);
}

export function setScreenSignals(
  screens: SimviewScreen[],
  screenId: string,
  signals: string[],
): SimviewScreen[] {
  return screens.map((s) => (s.id === screenId ? { ...s, signals } : s));
}

export function setScreenYAxis(
  screens: SimviewScreen[],
  screenId: string,
  yMin: number | null,
  yMax: number | null,
): SimviewScreen[] {
  return screens.map((s) => (s.id === screenId ? { ...s, yMin, yMax } : s));
}
