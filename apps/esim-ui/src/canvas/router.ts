import type { WireLayout } from "../types/schema";

/**
 * Orthogonal 90-degree wire routing between two grid-snapped points.
 * `cornerMode`: "hv" = horizontal first then vertical; "vh" = vertical first then horizontal.
 */
export function buildOrthogonalWire(
  start: [number, number],
  end: [number, number],
  cornerMode: "hv" | "vh" = "hv",
): [number, number][] {
  const [x1, y1] = start;
  const [x2, y2] = end;
  if (x1 === x2 && y1 === y2) return [];
  if (x1 === x2 || y1 === y2) return [start, end];
  return cornerMode === "vh" ? [start, [x1, y2], end] : [start, [x2, y1], end];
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

/**
 * Merge collinear wires sharing a degree-2 endpoint (same orientation & color) so no redundant
 * short wire fragments or stray red junction dots remain (Phase 4.1).
 */
export function mergeCollinearWires(wires: WireLayout[]): WireLayout[] {
  let list = wires
    .map((w) => ({ ...w, points: simplifyOrthoPoints(w.points) }))
    .filter((w) => w.points.length >= 2);

  let changed = true;
  while (changed) {
    changed = false;
    // Count how many wire endpoints meet at each point
    const endpointCounts = new Map<string, number>();
    for (const w of list) {
      const a = w.points[0];
      const b = w.points[w.points.length - 1];
      const ka = `${a[0]},${a[1]}`;
      const kb = `${b[0]},${b[1]}`;
      endpointCounts.set(ka, (endpointCounts.get(ka) ?? 0) + 1);
      endpointCounts.set(kb, (endpointCounts.get(kb) ?? 0) + 1);
    }

    outer: for (let i = 0; i < list.length; i++) {
      for (let j = i + 1; j < list.length; j++) {
        const wi = list[i];
        const wj = list[j];
        if ((wi.color ?? "") !== (wj.color ?? "")) continue;

        const iStart = wi.points[0];
        const iEnd = wi.points[wi.points.length - 1];
        const jStart = wj.points[0];
        const jEnd = wj.points[wj.points.length - 1];

        let mergedPts: [number, number][] | null = null;
        let sharedKey = "";
        let dirA: [number, number] | null = null;
        let dirB: [number, number] | null = null;

        if (iEnd[0] === jStart[0] && iEnd[1] === jStart[1]) {
          sharedKey = `${iEnd[0]},${iEnd[1]}`;
          dirA = [iEnd[0] - wi.points[wi.points.length - 2][0], iEnd[1] - wi.points[wi.points.length - 2][1]];
          dirB = [wj.points[1][0] - jStart[0], wj.points[1][1] - jStart[1]];
          mergedPts = [...wi.points, ...wj.points.slice(1)];
        } else if (iEnd[0] === jEnd[0] && iEnd[1] === jEnd[1]) {
          sharedKey = `${iEnd[0]},${iEnd[1]}`;
          dirA = [iEnd[0] - wi.points[wi.points.length - 2][0], iEnd[1] - wi.points[wi.points.length - 2][1]];
          dirB = [wj.points[wj.points.length - 2][0] - jEnd[0], wj.points[wj.points.length - 2][1] - jEnd[1]];
          mergedPts = [...wi.points, ...[...wj.points].reverse().slice(1)];
        } else if (iStart[0] === jEnd[0] && iStart[1] === jEnd[1]) {
          sharedKey = `${iStart[0]},${iStart[1]}`;
          dirA = [iStart[0] - wi.points[1][0], iStart[1] - wi.points[1][1]];
          dirB = [wj.points[wj.points.length - 2][0] - jEnd[0], wj.points[wj.points.length - 2][1] - jEnd[1]];
          mergedPts = [...wj.points, ...wi.points.slice(1)];
        } else if (iStart[0] === jStart[0] && iStart[1] === jStart[1]) {
          sharedKey = `${iStart[0]},${iStart[1]}`;
          dirA = [iStart[0] - wi.points[1][0], iStart[1] - wi.points[1][1]];
          dirB = [wj.points[1][0] - jStart[0], wj.points[1][1] - jStart[1]];
          mergedPts = [...[...wi.points].reverse(), ...wj.points.slice(1)];
        }

        if (mergedPts && dirA && dirB && endpointCounts.get(sharedKey) === 2) {
          const bothH = dirA[1] === 0 && dirB[1] === 0;
          const bothV = dirA[0] === 0 && dirB[0] === 0;
          if (bothH || bothV) {
            const simplified = simplifyOrthoPoints(mergedPts);
            if (simplified.length >= 2) {
              list[i] = { ...wi, points: simplified };
              list.splice(j, 1);
              changed = true;
              break outer;
            }
          }
        }
      }
    }
  }

  return list;
}

/**
 * Auto-Split Wire (Phase 4.1):
 * When a 2-pin component is stamped directly onto a straight orthogonal wire segment aligned
 * with its two pins (`pinA`, `pinB`), split the wire at both pins and remove the shorted middle span.
 */
export function splitWireForTwoPinComponent(
  wires: WireLayout[],
  pinA: [number, number],
  pinB: [number, number],
): WireLayout[] {
  const isH = pinA[1] === pinB[1] && pinA[0] !== pinB[0];
  const isV = pinA[0] === pinB[0] && pinA[1] !== pinB[1];
  if (!isH && !isV) return wires;

  const out: WireLayout[] = [];
  let seq = 1;

  for (const w of wires) {
    let didSplit = false;
    for (let i = 0; i < w.points.length - 1; i++) {
      const p1 = w.points[i];
      const p2 = w.points[i + 1];

      if (isH && p1[1] === p2[1] && p1[1] === pinA[1]) {
        const segMin = Math.min(p1[0], p2[0]);
        const segMax = Math.max(p1[0], p2[0]);
        const compMin = Math.min(pinA[0], pinB[0]);
        const compMax = Math.max(pinA[0], pinB[0]);
        if (compMin >= segMin && compMax <= segMax) {
          const leftPt: [number, number] = [compMin, pinA[1]];
          const rightPt: [number, number] = [compMax, pinA[1]];
          const forward = p1[0] <= p2[0];
          const firstPin = forward ? leftPt : rightPt;
          const secondPin = forward ? rightPt : leftPt;
          const head = simplifyOrthoPoints([...w.points.slice(0, i + 1), firstPin]);
          const tail = simplifyOrthoPoints([secondPin, ...w.points.slice(i + 1)]);
          if (head.length >= 2) {
            out.push({ ...w, id: `${w.id}_a${seq++}`, points: head });
          }
          if (tail.length >= 2) {
            out.push({ ...w, id: `${w.id}_b${seq++}`, points: tail });
          }
          didSplit = true;
          break;
        }
      } else if (isV && p1[0] === p2[0] && p1[0] === pinA[0]) {
        const segMin = Math.min(p1[1], p2[1]);
        const segMax = Math.max(p1[1], p2[1]);
        const compMin = Math.min(pinA[1], pinB[1]);
        const compMax = Math.max(pinA[1], pinB[1]);
        if (compMin >= segMin && compMax <= segMax) {
          const topPt: [number, number] = [pinA[0], compMin];
          const botPt: [number, number] = [pinA[0], compMax];
          const forward = p1[1] <= p2[1];
          const firstPin = forward ? topPt : botPt;
          const secondPin = forward ? botPt : topPt;
          const head = simplifyOrthoPoints([...w.points.slice(0, i + 1), firstPin]);
          const tail = simplifyOrthoPoints([secondPin, ...w.points.slice(i + 1)]);
          if (head.length >= 2) {
            out.push({ ...w, id: `${w.id}_a${seq++}`, points: head });
          }
          if (tail.length >= 2) {
            out.push({ ...w, id: `${w.id}_b${seq++}`, points: tail });
          }
          didSplit = true;
          break;
        }
      }
    }
    if (!didSplit) {
      out.push(w);
    }
  }

  return out;
}
