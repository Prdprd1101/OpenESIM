import type { WireLayout } from "../types/schema";

/**
 * Orthogonal 90-degree wire routing between two grid-snapped points.
 */
export function buildOrthogonalWire(
  start: [number, number],
  end: [number, number],
): [number, number][] {
  const [x1, y1] = start;
  const [x2, y2] = end;
  if (x1 === x2 && y1 === y2) return [];
  if (x1 === x2 || y1 === y2) return [start, end];
  return [start, [x2, y1], end];
}

/**
 * Remove consecutive duplicate points and redundant collinear intermediate vertices.
 */
export function simplifyOrthoPoints(points: [number, number][]): [number, number][] {
  if (points.length <= 2) return points.map(([x, y]) => [x, y]);
  const dedup: [number, number][] = [];
  for (const [x, y] of points) {
    const prev = dedup[dedup.length - 1];
    if (!prev || prev[0] !== x || prev[1] !== y) {
      dedup.push([x, y]);
    }
  }
  if (dedup.length <= 2) return dedup;

  const out: [number, number][] = [dedup[0]];
  for (let i = 1; i < dedup.length - 1; i++) {
    const prev = out[out.length - 1];
    const cur = dedup[i];
    const next = dedup[i + 1];
    const sameX = prev[0] === cur[0] && cur[0] === next[0];
    const sameY = prev[1] === cur[1] && cur[1] === next[1];
    if (!sameX && !sameY) {
      out.push(cur);
    }
  }
  out.push(dedup[dedup.length - 1]);
  return out;
}

/**
 * Rubber-banding (Phase 2):
 * When one or more components move, stretch/adjust orthogonal wire endpoints
 * attached to those moved pins so connections stay 90-degree orthogonal and intact.
 */
export function updateWiresForMovedComponents(
  wires: WireLayout[],
  movedPinMap: Map<string, [number, number]>,
): WireLayout[] {
  if (movedPinMap.size === 0) return wires;

  return wires.map((wire) => {
    if (wire.points.length < 2) return wire;
    const pts: [number, number][] = wire.points.map(([x, y]) => [x, y]);
    const startKey = `${pts[0][0]},${pts[0][1]}`;
    const endKey = `${pts[pts.length - 1][0]},${pts[pts.length - 1][1]}`;
    const newStart = movedPinMap.get(startKey);
    const newEnd = movedPinMap.get(endKey);

    if (!newStart && !newEnd) return wire;

    // Both endpoints moved by same or different deltas -> translate or re-route cleanly
    if (newStart && newEnd && pts.length === 2) {
      const routed = buildOrthogonalWire(newStart, newEnd);
      return { ...wire, points: routed.length >= 2 ? routed : [newStart, newEnd] };
    }

    if (newStart) {
      const old0 = pts[0];
      const next = pts[1];
      if (pts.length === 2) {
        const routed = buildOrthogonalWire(newStart, next);
        return { ...wire, points: routed.length >= 2 ? routed : [newStart, next] };
      }
      if (old0[0] === next[0]) {
        // First segment was vertical: keep vertical by shifting next.x
        pts[0] = [newStart[0], newStart[1]];
        pts[1] = [newStart[0], next[1]];
      } else if (old0[1] === next[1]) {
        // First segment was horizontal: keep horizontal by shifting next.y
        pts[0] = [newStart[0], newStart[1]];
        pts[1] = [next[0], newStart[1]];
      } else {
        pts[0] = [newStart[0], newStart[1]];
      }
    }

    if (newEnd) {
      const lastIdx = pts.length - 1;
      const oldLast = pts[lastIdx];
      const prev = pts[lastIdx - 1];
      if (pts.length === 2) {
        const routed = buildOrthogonalWire(pts[0], newEnd);
        return { ...wire, points: routed.length >= 2 ? routed : [pts[0], newEnd] };
      }
      if (oldLast[0] === prev[0]) {
        pts[lastIdx] = [newEnd[0], newEnd[1]];
        pts[lastIdx - 1] = [newEnd[0], prev[1]];
      } else if (oldLast[1] === prev[1]) {
        pts[lastIdx] = [newEnd[0], newEnd[1]];
        pts[lastIdx - 1] = [prev[0], newEnd[1]];
      } else {
        pts[lastIdx] = [newEnd[0], newEnd[1]];
      }
    }

    const simplified = simplifyOrthoPoints(pts);
    return { ...wire, points: simplified.length >= 2 ? simplified : pts };
  });
}

/**
 * Wire Segment Dragging (Phase 2):
 * Drag a horizontal segment up/down (newY) or a vertical segment left/right (newX)
 * while maintaining 90-degree orthogonality and preserving pinned outer endpoints.
 */
export function dragWireSegment(
  wire: WireLayout,
  segmentIndex: number,
  newX: number,
  newY: number,
): WireLayout {
  if (segmentIndex < 0 || segmentIndex >= wire.points.length - 1) return wire;
  const pts: [number, number][] = wire.points.map(([x, y]) => [x, y]);
  const a = pts[segmentIndex];
  const b = pts[segmentIndex + 1];
  const isHorizontal = a[1] === b[1];
  const isVertical = a[0] === b[0];

  if (!isHorizontal && !isVertical) return wire;

  const isStartSeg = segmentIndex === 0;
  const isEndSeg = segmentIndex + 1 === pts.length - 1;

  if (isHorizontal) {
    if (a[1] === newY) return wire;
    const origA: [number, number] = [a[0], a[1]];
    const origB: [number, number] = [b[0], b[1]];
    pts[segmentIndex] = [a[0], newY];
    pts[segmentIndex + 1] = [b[0], newY];
    if (isEndSeg) {
      pts.push(origB);
    }
    if (isStartSeg) {
      pts.unshift(origA);
    }
  } else {
    if (a[0] === newX) return wire;
    const origA: [number, number] = [a[0], a[1]];
    const origB: [number, number] = [b[0], b[1]];
    pts[segmentIndex] = [newX, a[1]];
    pts[segmentIndex + 1] = [newX, b[1]];
    if (isEndSeg) {
      pts.push(origB);
    }
    if (isStartSeg) {
      pts.unshift(origA);
    }
  }

  return {
    ...wire,
    points: simplifyOrthoPoints(pts),
  };
}
