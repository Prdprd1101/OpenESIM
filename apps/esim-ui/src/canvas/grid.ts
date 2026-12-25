import type { CircuitFile, ComponentLayout, McuBlock } from "../types/schema";
import { getMcuBoxGeometry, getSymbolMeta } from "../symbols/iec_symbols";

export const GRID_SIZE = 20;

export function snapToGrid(value: number, gridSize = GRID_SIZE): number {
  return Math.round(value / gridSize) * gridSize;
}

export function getComponentWorldPins(
  type: string,
  layout: ComponentLayout,
  mcuBlock?: McuBlock | null,
): [number, number][] {
  const rad = (layout.rot * Math.PI) / 180;
  const cos = Math.round(Math.cos(rad));
  const sin = Math.round(Math.sin(rad));
  const pinDefs =
    type === "MCU" && mcuBlock ? getMcuBoxGeometry(mcuBlock).pins : getSymbolMeta(type).pins;
  return pinDefs.map((p) => {
    const rx = p.x * cos - p.y * sin;
    const ry = p.x * sin + p.y * cos;
    return [layout.x + rx, layout.y + ry];
  });
}

function pointOnSegmentInterior(
  px: number,
  py: number,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
): boolean {
  if (x1 === x2 && px === x1) {
    const minY = Math.min(y1, y2);
    const maxY = Math.max(y1, y2);
    return py > minY && py < maxY;
  }
  if (y1 === y2 && py === y1) {
    const minX = Math.min(x1, x2);
    const maxX = Math.max(x1, x2);
    return px > minX && px < maxX;
  }
  return false;
}

/**
 * Automatic red Junction detection (PSIM style):
 * - A wire endpoint meets the interior of another wire segment (T-junction)
 * - 3 or more wire segments share a vertex
 */
export function detectJunctions(circuit: CircuitFile): [number, number][] {
  const endpointCount = new Map<string, number>();
  const segments: Array<[number, number, number, number]> = [];

  for (const w of circuit.layout.wires) {
    for (let i = 0; i < w.points.length - 1; i++) {
      const [x1, y1] = w.points[i];
      const [x2, y2] = w.points[i + 1];
      segments.push([x1, y1, x2, y2]);
      const k1 = `${x1},${y1}`;
      const k2 = `${x2},${y2}`;
      endpointCount.set(k1, (endpointCount.get(k1) ?? 0) + 1);
      endpointCount.set(k2, (endpointCount.get(k2) ?? 0) + 1);
    }
  }

  const junctions = new Map<string, [number, number]>();

  // 3+ segments meeting at a point
  for (const [key, count] of endpointCount.entries()) {
    if (count >= 3) {
      const [x, y] = key.split(",").map(Number);
      junctions.set(key, [x, y]);
    }
  }

  // Wire endpoint landing on interior of another segment
  for (const w of circuit.layout.wires) {
    const ends = [w.points[0], w.points[w.points.length - 1]];
    for (const [px, py] of ends) {
      for (const [x1, y1, x2, y2] of segments) {
        if (pointOnSegmentInterior(px, py, x1, y1, x2, y2)) {
          junctions.set(`${px},${py}`, [px, py]);
          break;
        }
      }
    }
  }

  return Array.from(junctions.values());
}
