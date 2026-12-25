import type { CircuitFile, ComponentType, RotationDeg } from "../types/schema";
import type { UiState } from "../state/ui_store";
import { SYMBOL_DEFS } from "../symbols/iec_symbols";
import { snapToGrid } from "./grid";
import { buildOrthogonalWire } from "./router";
import {
  hitTestAnnotation,
  hitTestBox,
  hitTestComponent,
  hitTestComponentLabel,
  hitTestPin,
  hitTestWireSegment,
  screenToWorld,
  type PinHitResult,
  type WorldRect,
} from "./viewport";

export interface DragState {
  mode: "none" | "pan" | "comp" | "wire_seg" | "label" | "marquee" | "smart_wire" | "ann_draw" | "ann_move";
  compIds: string[];
  annIds: string[];
  annDrawKind: "rect" | "line" | null;
  annStartX: number;
  annStartY: number;
  lastGridX: number;
  lastGridY: number;
  wireId: string | null;
  segmentIndex: number;
  labelCompId: string | null;
  labelStartMouseX: number;
  labelStartMouseY: number;
  labelOrigOffX: number;
  labelOrigOffY: number;
  marqueeStartX: number;
  marqueeStartY: number;
  smartWireStart: [number, number] | null;
  moved: boolean;
  panStartX: number;
  panStartY: number;
}

export function createInitialDragState(): DragState {
  return {
    mode: "none",
    compIds: [],
    annIds: [],
    annDrawKind: null,
    annStartX: 0,
    annStartY: 0,
    lastGridX: 0,
    lastGridY: 0,
    wireId: null,
    segmentIndex: 0,
    labelCompId: null,
    labelStartMouseX: 0,
    labelStartMouseY: 0,
    labelOrigOffX: 0,
    labelOrigOffY: 0,
    marqueeStartX: 0,
    marqueeStartY: 0,
    smartWireStart: null,
    moved: false,
    panStartX: 0,
    panStartY: 0,
  };
}

export interface CanvasToolCallbacks {
  onSelectGroup: (compIds: string[], wireIds: string[], annotationIds?: string[]) => void;
  onSetMarquee: (rect: WorldRect | null) => void;
  onPlaceComponent: (type: ComponentType, x: number, y: number, rot: RotationDeg) => void;
  onCreateAnnotation?: (kind: "rect" | "line" | "text", x1: number, y1: number, x2?: number, y2?: number) => void;
  onSetAnnotationDrag?: (drag: { kind: "rect" | "line"; x1: number; y1: number; x2: number; y2: number } | null) => void;
  onMoveAnnotations?: (annIds: string[], dx: number, dy: number) => void;
  onStartWire: (pt: [number, number]) => void;
  onCommitWire: (points: [number, number][]) => void;
  onCancelWire: () => void;
  onSetWireCornerMode?: (mode: "hv" | "vh") => void;
  onRotateGhost: () => void;
  onRotateSelected: (compIds: string[]) => void;
  onExitToSelect: () => void;
  onStartPan: () => void;
  onPanMove: (panX: number, panY: number) => void;
  onEndPan: () => void;
  onBeginDragUndo: () => void;
  onMoveCompGroup: (compIds: string[], dx: number, dy: number) => void;
  onDragWireSegment: (wireId: string, segmentIndex: number, newX: number, newY: number) => void;
  onMoveLabelOffset: (compId: string, offsetX: number, offsetY: number) => void;
  onHoverUpdate: (
    gx: number,
    gy: number,
    hoveredCompId: string | null,
    hoveredPin: PinHitResult | null,
    hoveredLabelCompId: string | null,
  ) => void;
  onDoubleClickComp: (compId: string) => void;
  onStatus: (msg: string) => void;
}

export function handleToolMouseDown(
  e: { button: number; clientX: number; clientY: number; shiftKey?: boolean },
  rect: DOMRect,
  circuit: CircuitFile,
  ui: UiState,
  drag: DragState,
  cb: CanvasToolCallbacks,
): void {
  // Middle-click or Space + Left-click -> Pan
  if (e.button === 1 || (e.button === 0 && ui.spaceDown)) {
    drag.mode = "pan";
    drag.panStartX = e.clientX - ui.panX;
    drag.panStartY = e.clientY - ui.panY;
    cb.onStartPan();
    return;
  }

  // Right-click -> Rotate 90° in stamp/select mode, cancel wire in wire mode
  if (e.button === 2) {
    if (ui.wireStart) {
      cb.onCancelWire();
    } else if (ui.tool === "wire") {
      cb.onExitToSelect();
    } else if (ui.tool === "place" && ui.placingType) {
      cb.onRotateGhost();
    } else if (ui.selectedCompIds.length > 0) {
      cb.onRotateSelected(ui.selectedCompIds);
    }
    return;
  }

  if (e.button !== 0) return;

  const w = screenToWorld(e.clientX - rect.left, e.clientY - rect.top, ui);
  const gx = snapToGrid(w.x);
  const gy = snapToGrid(w.y);

  if (ui.tool === "place" && ui.placingType) {
    cb.onPlaceComponent(ui.placingType, gx, gy, ui.ghostRot);
    return;
  }

  if (ui.tool === "text") {
    cb.onCreateAnnotation?.("text", gx, gy);
    return;
  }

  if (ui.tool === "rect" || ui.tool === "line") {
    drag.mode = "ann_draw";
    drag.annDrawKind = ui.tool;
    drag.annStartX = gx;
    drag.annStartY = gy;
    drag.moved = false;
    cb.onSetAnnotationDrag?.({ kind: ui.tool, x1: gx, y1: gy, x2: gx, y2: gy });
    return;
  }

  // Active wire mode (or completing a Smart Pin-to-Wire click)
  if (ui.tool === "wire" || ui.wireStart !== null) {
    if (!ui.wireStart) {
      cb.onStartWire([gx, gy]);
    } else {
      const pts = buildOrthogonalWire(ui.wireStart, [gx, gy], ui.wireCornerMode);
      if (pts.length >= 2) {
        cb.onCommitWire(pts);
      } else {
        cb.onCancelWire();
      }
    }
    return;
  }

  // Select mode:
  // 1. Smart Pin-to-Wire: clicking on a component pin starts orthogonal wiring immediately!
  const pinHit = hitTestPin(w.x, w.y, circuit, 8);
  if (pinHit && !e.shiftKey) {
    drag.mode = "smart_wire";
    drag.smartWireStart = [pinHit.x, pinHit.y];
    drag.moved = false;
    cb.onStartWire([pinHit.x, pinHit.y]);
    cb.onStatus(`Smart Wire from ${pinHit.compId} pin: Click or release to commit 90° wire, ESC/Right-Click to cancel.`);
    return;
  }

  // 2. Movable Text Label: clicking on component ID/Param text drags label_offset independently
  const labelCompId = hitTestComponentLabel(w.x, w.y, circuit);
  if (labelCompId && !e.shiftKey) {
    const layout = circuit.layout.components[labelCompId];
    if (layout) {
      drag.mode = "label";
      drag.labelCompId = labelCompId;
      drag.labelStartMouseX = w.x;
      drag.labelStartMouseY = w.y;
      drag.labelOrigOffX = layout.label_offset?.[0] ?? 0;
      drag.labelOrigOffY = layout.label_offset?.[1] ?? 0;
      drag.moved = false;
      cb.onSelectGroup([labelCompId], []);
      return;
    }
  }

  // 3. Component Hit (supports Shift+Click multi-select & group drag with rubber-banding)
  const hitComp = hitTestComponent(w.x, w.y, circuit);
  if (hitComp) {
    let nextCompIds = ui.selectedCompIds;
    let nextWireIds = ui.selectedWireIds;

    if (e.shiftKey) {
      if (nextCompIds.includes(hitComp)) {
        nextCompIds = nextCompIds.filter((id) => id !== hitComp);
      } else {
        nextCompIds = [...nextCompIds, hitComp];
      }
      cb.onSelectGroup(nextCompIds, nextWireIds);
      return;
    }

    if (!nextCompIds.includes(hitComp)) {
      nextCompIds = [hitComp];
      nextWireIds = [];
      cb.onSelectGroup(nextCompIds, nextWireIds);
    }

    drag.mode = "comp";
    drag.compIds = [...nextCompIds];
    drag.lastGridX = gx;
    drag.lastGridY = gy;
    drag.moved = false;
    return;
  }

  // 4. Wire Segment Hit (supports Shift+Click & Wire Segment Dragging)
  const segHit = hitTestWireSegment(w.x, w.y, circuit, 6);
  if (segHit) {
    if (e.shiftKey) {
      const nextWireIds = ui.selectedWireIds.includes(segHit.wireId)
        ? ui.selectedWireIds.filter((id) => id !== segHit.wireId)
        : [...ui.selectedWireIds, segHit.wireId];
      cb.onSelectGroup(ui.selectedCompIds, nextWireIds);
      return;
    }

    cb.onSelectGroup([], [segHit.wireId], []);
    drag.mode = "wire_seg";
    drag.wireId = segHit.wireId;
    drag.segmentIndex = segHit.segmentIndex;
    drag.lastGridX = gx;
    drag.lastGridY = gy;
    drag.moved = false;
    return;
  }

  // 4b. Annotation Hit (rect frame, line, text note)
  const annHit = hitTestAnnotation(w.x, w.y, circuit, 7);
  if (annHit) {
    cb.onSelectGroup([], [], [annHit]);
    drag.mode = "ann_move";
    drag.annIds = [annHit];
    drag.lastGridX = gx;
    drag.lastGridY = gy;
    drag.moved = false;
    return;
  }

  // 5. Empty canvas -> Start Marquee Box Selection
  if (!e.shiftKey) {
    cb.onSelectGroup([], [], []);
  }
  drag.mode = "marquee";
  drag.marqueeStartX = w.x;
  drag.marqueeStartY = w.y;
  drag.moved = false;
  cb.onSetMarquee({ x1: w.x, y1: w.y, x2: w.x, y2: w.y });
}

export function handleToolMouseMove(
  e: { clientX: number; clientY: number },
  rect: DOMRect,
  circuit: CircuitFile,
  ui: UiState,
  drag: DragState,
  cb: CanvasToolCallbacks,
): void {
  if (drag.mode === "pan") {
    cb.onPanMove(e.clientX - drag.panStartX, e.clientY - drag.panStartY);
    return;
  }

  const w = screenToWorld(e.clientX - rect.left, e.clientY - rect.top, ui);
  const gx = snapToGrid(w.x);
  const gy = snapToGrid(w.y);

  if (drag.mode === "smart_wire" && drag.smartWireStart) {
    const dx = Math.abs(gx - drag.smartWireStart[0]);
    const dy = Math.abs(gy - drag.smartWireStart[1]);
    if (!drag.moved && (dx > 0 || dy > 0)) {
      drag.moved = true;
      cb.onSetWireCornerMode?.(dy > dx ? "vh" : "hv");
    }
    cb.onHoverUpdate(gx, gy, null, null, null);
    return;
  }

  // Auto-detect initial wire bend direction when moving away from wireStart (Phase 4.1)
  if (ui.wireStart && (gx !== ui.cursorWorld.x || gy !== ui.cursorWorld.y)) {
    const prevDx = Math.abs(ui.cursorWorld.x - ui.wireStart[0]);
    const prevDy = Math.abs(ui.cursorWorld.y - ui.wireStart[1]);
    if (prevDx === 0 && prevDy === 0) {
      const nextDx = Math.abs(gx - ui.wireStart[0]);
      const nextDy = Math.abs(gy - ui.wireStart[1]);
      if (nextDx > 0 || nextDy > 0) {
        cb.onSetWireCornerMode?.(nextDy > nextDx ? "vh" : "hv");
      }
    }
  }

  if (drag.mode === "label" && drag.labelCompId) {
    const dx = Math.round(w.x - drag.labelStartMouseX);
    const dy = Math.round(w.y - drag.labelStartMouseY);
    if (Math.abs(dx) > 1 || Math.abs(dy) > 1) {
      if (!drag.moved) {
        cb.onBeginDragUndo();
        drag.moved = true;
      }
      cb.onMoveLabelOffset(drag.labelCompId, drag.labelOrigOffX + dx, drag.labelOrigOffY + dy);
    }
    cb.onHoverUpdate(gx, gy, null, null, drag.labelCompId);
    return;
  }

  if (drag.mode === "comp" && drag.compIds.length > 0) {
    const dx = gx - drag.lastGridX;
    const dy = gy - drag.lastGridY;
    if (dx !== 0 || dy !== 0) {
      if (!drag.moved) {
        cb.onBeginDragUndo();
        drag.moved = true;
      }
      drag.lastGridX = gx;
      drag.lastGridY = gy;
      cb.onMoveCompGroup(drag.compIds, dx, dy);
    }
    cb.onHoverUpdate(gx, gy, drag.compIds[0], null, null);
    return;
  }

  if (drag.mode === "wire_seg" && drag.wireId) {
    if (gx !== drag.lastGridX || gy !== drag.lastGridY) {
      if (!drag.moved) {
        cb.onBeginDragUndo();
        drag.moved = true;
      }
      drag.lastGridX = gx;
      drag.lastGridY = gy;
      cb.onDragWireSegment(drag.wireId, drag.segmentIndex, gx, gy);
    }
    cb.onHoverUpdate(gx, gy, null, null, null);
    return;
  }

  if (drag.mode === "ann_draw" && drag.annDrawKind) {
    drag.moved = true;
    cb.onSetAnnotationDrag?.({
      kind: drag.annDrawKind,
      x1: drag.annStartX,
      y1: drag.annStartY,
      x2: gx,
      y2: gy,
    });
    cb.onHoverUpdate(gx, gy, null, null, null);
    return;
  }

  if (drag.mode === "ann_move" && drag.annIds.length > 0) {
    const dx = gx - drag.lastGridX;
    const dy = gy - drag.lastGridY;
    if (dx !== 0 || dy !== 0) {
      if (!drag.moved) {
        cb.onBeginDragUndo();
        drag.moved = true;
      }
      drag.lastGridX = gx;
      drag.lastGridY = gy;
      cb.onMoveAnnotations?.(drag.annIds, dx, dy);
    }
    cb.onHoverUpdate(gx, gy, null, null, null);
    return;
  }

  if (drag.mode === "marquee") {
    drag.moved = true;
    cb.onSetMarquee({
      x1: drag.marqueeStartX,
      y1: drag.marqueeStartY,
      x2: w.x,
      y2: w.y,
    });
    cb.onHoverUpdate(gx, gy, null, null, null);
    return;
  }

  // Idle hover detection in Select mode
  if (ui.tool === "select" && !ui.wireStart) {
    const pinHit = hitTestPin(w.x, w.y, circuit, 8);
    const labelHit = pinHit ? null : hitTestComponentLabel(w.x, w.y, circuit);
    const compHit = pinHit || labelHit ? null : hitTestComponent(w.x, w.y, circuit);
    cb.onHoverUpdate(gx, gy, compHit, pinHit, labelHit);
  } else {
    cb.onHoverUpdate(gx, gy, null, null, null);
  }
}

export function handleToolMouseUp(
  drag: DragState,
  circuit: CircuitFile,
  ui: UiState,
  cb: CanvasToolCallbacks,
): void {
  if (drag.mode === "pan") {
    cb.onEndPan();
  } else if (drag.mode === "ann_draw" && drag.annDrawKind) {
    const endX = ui.annotationDrag?.x2 ?? drag.annStartX;
    const endY = ui.annotationDrag?.y2 ?? drag.annStartY;
    if (Math.hypot(endX - drag.annStartX, endY - drag.annStartY) >= 10) {
      cb.onCreateAnnotation?.(drag.annDrawKind, drag.annStartX, drag.annStartY, endX, endY);
    }
    cb.onSetAnnotationDrag?.(null);
  } else if (drag.mode === "marquee" && ui.marqueeRect) {
    if (
      Math.abs(ui.marqueeRect.x2 - ui.marqueeRect.x1) > 4 ||
      Math.abs(ui.marqueeRect.y2 - ui.marqueeRect.y1) > 4
    ) {
      const mode = ui.marqueeRect.x2 >= ui.marqueeRect.x1 ? "crossing" : "window";
      const hit = hitTestBox(ui.marqueeRect, circuit, mode);
      cb.onSelectGroup(hit.compIds, hit.wireIds, hit.annotationIds);
      if (hit.compIds.length + hit.wireIds.length + hit.annotationIds.length > 0) {
        cb.onStatus(
          `Selected ${hit.compIds.length} component(s), ${hit.wireIds.length} wire(s), ${hit.annotationIds.length} annotation(s) [${
            mode === "crossing" ? "Crossing" : "Window"
          }].`,
        );
      }
    }
    cb.onSetMarquee(null);
  } else if (drag.mode === "smart_wire" && drag.smartWireStart) {
    // If user dragged from pin to another grid point and released, commit the wire immediately!
    if (drag.moved) {
      const pts = buildOrthogonalWire(
        drag.smartWireStart,
        [ui.cursorWorld.x, ui.cursorWorld.y],
        ui.wireCornerMode,
      );
      if (pts.length >= 2) {
        cb.onCommitWire(pts);
      } else {
        cb.onCancelWire();
      }
    }
    // Otherwise (plain click on pin without drag), keep wireStart active so user can click destination!
  }

  drag.mode = "none";
  drag.compIds = [];
  drag.annIds = [];
  drag.annDrawKind = null;
  drag.wireId = null;
  drag.labelCompId = null;
  drag.smartWireStart = null;
  drag.moved = false;
}

export function handleToolDoubleClick(
  e: { clientX: number; clientY: number },
  rect: DOMRect,
  circuit: CircuitFile,
  ui: UiState,
  cb: CanvasToolCallbacks,
): void {
  const w = screenToWorld(e.clientX - rect.left, e.clientY - rect.top, ui);
  const hitComp = hitTestComponent(w.x, w.y, circuit);
  if (hitComp) {
    cb.onDoubleClickComp(hitComp);
  }
}

export function getToolStatusText(tool: UiState["tool"], placingType: ComponentType | null): string {
  if (tool === "wire") {
    return "Wire Mode (90° Orthogonal): Click to start wire, click to commit segment, Right-Click/ESC to exit.";
  }
  if (tool === "rect") {
    return "Rectangle Frame: Drag on canvas to draw grouping frame | ESC to exit.";
  }
  if (tool === "line") {
    return "Line Annotation: Drag on canvas to draw line | ESC to exit.";
  }
  if (tool === "text") {
    return "Text Note: Click on canvas to place text annotation | ESC to exit.";
  }
  if (tool === "place" && placingType) {
    const def = SYMBOL_DEFS[placingType];
    return `Place ${def.label}: Left-Click to stamp | Right-Click or R to rotate 90° | ESC to cancel.`;
  }
  return "Ready | Double-click element for properties | Click Pin or W: Wire | Right-Click/R: Rotate | F8: Run Sim";
}
