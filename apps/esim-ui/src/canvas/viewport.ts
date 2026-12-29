import type { CircuitFile, ComponentLayout, ElectricalComponent, LayoutAnnotation } from "../types/schema";
import { getMcuBoxGeometry } from "../symbols/iec_symbols";
import { getComponentWorldPins } from "./grid";

export interface ViewportTransform {
  zoom: number;
  panX: number;
  panY: number;
}

export interface PinHitResult {
  compId: string;
  pinIndex: number;
  x: number;
  y: number;
}

export interface WireSegmentHitResult {
  wireId: string;
  segmentIndex: number;
  orientation: "h" | "v";
}

export interface WorldRect {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export const MIN_ZOOM = 0.35;
export const MAX_ZOOM = 3.0;

export function screenToWorld(
  sx: number,
  sy: number,
  vp: ViewportTransform,
): { x: number; y: number } {
  return {
    x: (sx - vp.panX) / vp.zoom,
    y: (sy - vp.panY) / vp.zoom,
  };
}

export function zoomToCursor(
  vp: ViewportTransform,
  factor: number,
  cursorSx: number,
  cursorSy: number,
): ViewportTransform {
  const wx = (cursorSx - vp.panX) / vp.zoom;
  const wy = (cursorSy - vp.panY) / vp.zoom;
  const nextZoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, vp.zoom * factor));
  return {
    zoom: nextZoom,
    panX: cursorSx - wx * nextZoom,
    panY: cursorSy - wy * nextZoom,
  };
}

export function fitToPageViewport(): ViewportTransform {
  return { zoom: 1.0, panX: 20, panY: 10 };
}

/**
 * Compute viewport transform that fits the entire circuit bounding box inside the canvas.
 * Caps zoom at 1.0 so large screens render at crisp 100%, while narrow viewports (e.g. 862x722)
 * automatically zoom/pan so every component and label is visible without clipping.
 */
export function computeFitToCircuitViewport(
  circuit: CircuitFile,
  canvasWidth: number,
  canvasHeight: number,
  padding = 36,
): ViewportTransform {
  if (canvasWidth <= 0 || canvasHeight <= 0) {
    return fitToPageViewport();
  }

  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;

  for (const comp of circuit.electrical) {
    const layout = circuit.layout.components[comp.id];
    if (!layout) continue;
    minX = Math.min(minX, layout.x - 56);
    maxX = Math.max(maxX, layout.x + 76);
    minY = Math.min(minY, layout.y - 48);
    maxY = Math.max(maxY, layout.y + 52);
  }

  for (const wire of circuit.layout.wires) {
    for (const [wx, wy] of wire.points) {
      minX = Math.min(minX, wx);
      maxX = Math.max(maxX, wx);
      minY = Math.min(minY, wy);
      maxY = Math.max(maxY, wy);
    }
  }

  if (!Number.isFinite(minX) || !Number.isFinite(minY)) {
    return fitToPageViewport();
  }

  const contentW = Math.max(100, maxX - minX);
  const contentH = Math.max(100, maxY - minY);
  const availW = Math.max(100, canvasWidth - padding * 2);
  const availH = Math.max(100, canvasHeight - padding * 2);

  const zoom = Math.max(MIN_ZOOM, Math.min(1.0, Math.min(availW / contentW, availH / contentH)));
  const panX = Math.round((canvasWidth - contentW * zoom) / 2 - minX * zoom);
  const panY = Math.round((canvasHeight - contentH * zoom) / 2 - minY * zoom);

  return { zoom, panX, panY };
}

/**
 * Shared dynamic tag width for NetLabel pentagon flags (used by renderer & hit-testing).
 */
export function getNetLabelTagWidth(text: string): number {
  return Math.max(36, Math.round(text.length * 6.8 + 16));
}

export function getNetLabelWorldRect(
  comp: ElectricalComponent,
  layout: ComponentLayout,
): { minX: number; minY: number; maxX: number; maxY: number; tagW: number } {
  const tagW = getNetLabelTagWidth(String(comp.params.Net ?? ""));
  const rad = (layout.rot * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const corners: Array<[number, number]> = [
    [0, -9],
    [tagW, -9],
    [tagW, 9],
    [0, 9],
  ];
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const [lx, ly] of corners) {
    const wx = layout.x + lx * cos - ly * sin;
    const wy = layout.y + lx * sin + ly * cos;
    if (wx < minX) minX = wx;
    if (wx > maxX) maxX = wx;
    if (wy < minY) minY = wy;
    if (wy > maxY) maxY = wy;
  }
  return { minX, minY, maxX, maxY, tagW };
}

/**
 * Shared label anchor & bounding box calculation used by both renderer.ts and hitTestComponentLabel.
 */
export function getComponentLabelBox(
  comp: ElectricalComponent,
  layout: ComponentLayout,
): { lx: number; ly: number; anchor: CanvasTextAlign; x: number; y: number; w: number; h: number } | null {
  if (comp.type === "Ground" || comp.type === "NetLabel") return null;

  let baseLx = 20;
  let baseLy = -4;
  let anchor: CanvasTextAlign = "left";
  if (comp.type === "Inductor") {
    baseLx = 0;
    baseLy = -22;
    anchor = "center";
  } else if (comp.type === "IdealSwitch") {
    // [V1.3-04] Lift IdealSwitch label 8px higher so green Ron text never overlaps switch blade
    baseLx = 0;
    baseLy = -30;
    anchor = "center";
  } else if (comp.type === "MOSFET" || comp.type === "IGBT") {
    baseLx = 0;
    baseLy = -22;
    anchor = "center";
  } else if (comp.type === "VoltageProbe" || comp.type === "CurrentProbe") {
    baseLx = 14;
    baseLy = -4;
    anchor = "left";
  } else if (comp.type === "DiffVoltageProbe") {
    baseLx = 0;
    baseLy = -16;
    anchor = "center";
  } else if (
    comp.type === "DCMotor" ||
    comp.type === "PMSM" ||
    comp.type === "InductionMotor" ||
    comp.type === "BLDC" ||
    comp.type === "MechanicalLoad" ||
    comp.type === "Inertia" ||
    comp.type === "Gearbox" ||
    comp.type === "SpeedTorqueSensor" ||
    comp.type === "Encoder" ||
    comp.type === "Battery" ||
    comp.type === "PVPanel" ||
    comp.type === "Transformer" ||
    comp.type === "PLL" ||
    comp.type === "ClarkePark" ||
    comp.type === "InvPark"
  ) {
    baseLx = 0;
    baseLy = -32;
    anchor = "center";
  } else if (comp.type === "PWMGate" || comp.type === "SineSource") {
    baseLx = 0;
    baseLy = -32;
    anchor = "center";
  } else if (
    comp.type === "Constant" ||
    comp.type === "Sum" ||
    comp.type === "Gain" ||
    comp.type === "Integrator" ||
    comp.type === "PI" ||
    comp.type === "Comparator"
  ) {
    baseLx = 0;
    baseLy = -28;
    anchor = "center";
  } else if (comp.type === "SimControl") {
    baseLx = 0;
    baseLy = 32;
    anchor = "center";
  }

  const offX = layout.label_offset?.[0] ?? 0;
  const offY = layout.label_offset?.[1] ?? 0;
  const lx = baseLx + offX;
  const ly = baseLy + offY;

  const hasParams =
    comp.type !== "VoltageProbe" &&
    comp.type !== "DiffVoltageProbe" &&
    comp.type !== "CurrentProbe" &&
    layout.display.some((k) => comp.params[k] !== undefined);

  const probeTitleLen =
    comp.type === "VoltageProbe" || comp.type === "DiffVoltageProbe" || comp.type === "CurrentProbe"
      ? String(comp.params.Name ?? comp.id).length
      : 0;
  const w =
    comp.type === "SimControl"
      ? 96
      : probeTitleLen > 0
      ? Math.max(40, Math.round(probeTitleLen * 6.5 + 8))
      : hasParams
      ? 58
      : 38;
  const h = hasParams ? 24 : 14;
  const worldX = layout.x + lx - (anchor === "center" ? w / 2 : 2);
  const worldY = layout.y + ly - 11;

  return { lx, ly, anchor, x: worldX, y: worldY, w, h };
}

export function hitTestPin(
  wx: number,
  wy: number,
  circuit: CircuitFile,
  tolerance = 8,
): PinHitResult | null {
  for (let i = circuit.electrical.length - 1; i >= 0; i--) {
    const comp = circuit.electrical[i];
    const layout = circuit.layout.components[comp.id];
    if (!layout) continue;
    const matchingMcu = comp.type === "MCU" ? circuit.mcu?.find((m) => m.id === comp.id) : undefined;
    const pins = getComponentWorldPins(comp.type, layout, matchingMcu);
    for (let pIdx = 0; pIdx < pins.length; pIdx++) {
      const [px, py] = pins[pIdx];
      if (Math.hypot(wx - px, wy - py) <= tolerance) {
        return { compId: comp.id, pinIndex: pIdx, x: px, y: py };
      }
    }
  }
  return null;
}

export function hitTestComponentLabel(
  wx: number,
  wy: number,
  circuit: CircuitFile,
): string | null {
  for (let i = circuit.electrical.length - 1; i >= 0; i--) {
    const comp = circuit.electrical[i];
    const layout = circuit.layout.components[comp.id];
    if (!layout) continue;
    const box = getComponentLabelBox(comp, layout);
    if (!box) continue;
    if (wx >= box.x && wx <= box.x + box.w && wy >= box.y && wy <= box.y + box.h) {
      return comp.id;
    }
  }
  return null;
}

export function hitTestComponent(
  wx: number,
  wy: number,
  circuit: CircuitFile,
): string | null {
  for (let i = circuit.electrical.length - 1; i >= 0; i--) {
    const comp = circuit.electrical[i];
    const layout = circuit.layout.components[comp.id];
    if (!layout) continue;
    if (comp.type === "NetLabel") {
      const box = getNetLabelWorldRect(comp, layout);
      if (wx >= box.minX - 2 && wx <= box.maxX + 2 && wy >= box.minY - 2 && wy <= box.maxY + 2) {
        return comp.id;
      }
      continue;
    }
    if (comp.type === "MCU") {
      const mcu = circuit.mcu?.find((m) => m.id === comp.id);
      const geom = getMcuBoxGeometry(mcu);
      if (Math.abs(wx - layout.x) <= geom.halfW + 6 && Math.abs(wy - layout.y) <= geom.halfH + 6) {
        return comp.id;
      }
      continue;
    }
    const dx = Math.abs(wx - layout.x);
    const dy = Math.abs(wy - layout.y);
    if (dx <= 36 && dy <= 36) {
      return comp.id;
    }
  }
  return null;
}

function distToSegment(
  px: number,
  py: number,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
): number {
  const dx = x2 - x1;
  const dy = y2 - y1;
  const lenSq = dx * dx + dy * dy;
  if (lenSq === 0) return Math.hypot(px - x1, py - y1);
  const t = Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / lenSq));
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
}

export function hitTestWireSegment(
  wx: number,
  wy: number,
  circuit: CircuitFile,
  tolerance = 6,
): WireSegmentHitResult | null {
  for (let i = circuit.layout.wires.length - 1; i >= 0; i--) {
    const wire = circuit.layout.wires[i];
    for (let k = 0; k < wire.points.length - 1; k++) {
      const [x1, y1] = wire.points[k];
      const [x2, y2] = wire.points[k + 1];
      if (distToSegment(wx, wy, x1, y1, x2, y2) <= tolerance) {
        const orientation: "h" | "v" = Math.abs(x2 - x1) >= Math.abs(y2 - y1) ? "h" : "v";
        return { wireId: wire.id, segmentIndex: k, orientation };
      }
    }
  }
  return null;
}

export function hitTestWire(
  wx: number,
  wy: number,
  circuit: CircuitFile,
  tolerance = 6,
): string | null {
  return hitTestWireSegment(wx, wy, circuit, tolerance)?.wireId ?? null;
}

export type BoxSelectMode = "crossing" | "window";

function orthoSegmentIntersectsRect(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  minX: number,
  minY: number,
  maxX: number,
  maxY: number,
): boolean {
  const segMinX = Math.min(x1, x2);
  const segMaxX = Math.max(x1, x2);
  const segMinY = Math.min(y1, y2);
  const segMaxY = Math.max(y1, y2);
  return segMaxX >= minX && segMinX <= maxX && segMaxY >= minY && segMinY <= maxY;
}

export function getAnnotationBounds(ann: LayoutAnnotation): {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
} {
  if (ann.kind === "text") {
    const fs = ann.fontSize ?? 13;
    const text = ann.text ?? "Note";
    const lines = text.split("\n");
    const maxLen = Math.max(4, ...lines.map((l) => l.length));
    const w = Math.ceil(maxLen * fs * 0.62) + 8;
    const h = Math.ceil(lines.length * fs * 1.3) + 6;
    return { minX: ann.x - 4, minY: ann.y - 3, maxX: ann.x + w, maxY: ann.y + h };
  }
  const x2 = ann.x2 ?? ann.x + 80;
  const y2 = ann.y2 ?? ann.y + 40;
  return {
    minX: Math.min(ann.x, x2),
    minY: Math.min(ann.y, y2),
    maxX: Math.max(ann.x, x2),
    maxY: Math.max(ann.y, y2),
  };
}

export function hitTestAnnotation(
  wx: number,
  wy: number,
  circuit: CircuitFile,
  tolerance = 6,
): string | null {
  const list = circuit.layout.annotations ?? [];
  for (let i = list.length - 1; i >= 0; i--) {
    const ann = list[i];
    if (ann.kind === "line") {
      const x2 = ann.x2 ?? ann.x;
      const y2 = ann.y2 ?? ann.y;
      if (distToSegment(wx, wy, ann.x, ann.y, x2, y2) <= tolerance) {
        return ann.id;
      }
      continue;
    }
    const b = getAnnotationBounds(ann);
    if (ann.kind === "text") {
      if (wx >= b.minX && wx <= b.maxX && wy >= b.minY && wy <= b.maxY) {
        return ann.id;
      }
      continue;
    }
    // Rect frame: hit border edge or inside
    const onLeft = Math.abs(wx - b.minX) <= tolerance && wy >= b.minY - tolerance && wy <= b.maxY + tolerance;
    const onRight = Math.abs(wx - b.maxX) <= tolerance && wy >= b.minY - tolerance && wy <= b.maxY + tolerance;
    const onTop = Math.abs(wy - b.minY) <= tolerance && wx >= b.minX - tolerance && wx <= b.maxX + tolerance;
    const onBot = Math.abs(wy - b.maxY) <= tolerance && wx >= b.minX - tolerance && wx <= b.maxX + tolerance;
    if (onLeft || onRight || onTop || onBot) {
      return ann.id;
    }
  }
  return null;
}

export function hitTestBox(
  rect: WorldRect,
  circuit: CircuitFile,
  mode: BoxSelectMode = rect.x2 >= rect.x1 ? "crossing" : "window",
): { compIds: string[]; wireIds: string[]; annotationIds: string[] } {
  const minX = Math.min(rect.x1, rect.x2);
  const maxX = Math.max(rect.x1, rect.x2);
  const minY = Math.min(rect.y1, rect.y2);
  const maxY = Math.max(rect.y1, rect.y2);
  const halfBox = 36;

  const compIds: string[] = [];
  for (const comp of circuit.electrical) {
    const layout = circuit.layout.components[comp.id];
    if (!layout) continue;
    let cMinX: number;
    let cMaxX: number;
    let cMinY: number;
    let cMaxY: number;
    if (comp.type === "NetLabel") {
      const box = getNetLabelWorldRect(comp, layout);
      cMinX = box.minX;
      cMaxX = box.maxX;
      cMinY = box.minY;
      cMaxY = box.maxY;
    } else {
      cMinX = layout.x - halfBox;
      cMaxX = layout.x + halfBox;
      cMinY = layout.y - halfBox;
      cMaxY = layout.y + halfBox;
    }

    if (mode === "crossing") {
      // Intersects / overlaps bounding box
      if (cMaxX >= minX && cMinX <= maxX && cMaxY >= minY && cMinY <= maxY) {
        compIds.push(comp.id);
      }
    } else {
      // Window: 100% enclosed inside rect
      if (cMinX >= minX && cMaxX <= maxX && cMinY >= minY && cMaxY <= maxY) {
        compIds.push(comp.id);
      }
    }
  }

  const wireIds: string[] = [];
  for (const wire of circuit.layout.wires) {
    if (wire.points.length === 0) continue;
    if (mode === "crossing") {
      let hit = false;
      for (let i = 0; i < wire.points.length - 1; i++) {
        const [x1, y1] = wire.points[i];
        const [x2, y2] = wire.points[i + 1];
        if (orthoSegmentIntersectsRect(x1, y1, x2, y2, minX, minY, maxX, maxY)) {
          hit = true;
          break;
        }
      }
      if (hit) wireIds.push(wire.id);
    } else {
      // Window: every vertex 100% inside rect
      const allInside = wire.points.every(
        ([px, py]) => px >= minX && px <= maxX && py >= minY && py <= maxY,
      );
      if (allInside) wireIds.push(wire.id);
    }
  }

  const annotationIds: string[] = [];
  for (const ann of circuit.layout.annotations ?? []) {
    const b = getAnnotationBounds(ann);
    if (mode === "crossing") {
      if (b.maxX >= minX && b.minX <= maxX && b.maxY >= minY && b.minY <= maxY) {
        annotationIds.push(ann.id);
      }
    } else if (b.minX >= minX && b.maxX <= maxX && b.minY >= minY && b.maxY <= maxY) {
      annotationIds.push(ann.id);
    }
  }

  return { compIds, wireIds, annotationIds };
}
