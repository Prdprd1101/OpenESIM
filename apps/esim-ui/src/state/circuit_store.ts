import { autoLayoutMissingElements, promoteLayoutLabelsToComponents } from "../canvas/auto_layout";
import { getComponentWorldPins } from "../canvas/grid";
import { dragWireSegment, updateWiresForMovedComponents } from "../canvas/router";
import { BUCK_CONVERTER_EXAMPLE, SPWM_INVERTER_EXAMPLE } from "../examples/buck_converter";
import {
  createUndoHistory,
  pushUndoSnapshot,
  redoSnapshot,
  undoSnapshot,
  type UndoHistory,
} from "../history/undo_manager";
import { SYMBOL_DEFS } from "../symbols/iec_symbols";
import {
  parseEngValue,
  type CircuitFile,
  type ComponentType,
  type ElectricalComponent,
  type ParamValue,
  type RotationDeg,
  type WireLayout,
} from "../types/schema";

export interface CircuitDocument {
  id: string;
  fileName: string;
  dirty: boolean;
  circuit: CircuitFile;
  history: UndoHistory<CircuitFile>;
}

export interface WorkspaceCircuitState {
  docs: CircuitDocument[];
  activeDocId: string;
}

export function createBlankCircuit(): CircuitFile {
  return {
    schema_version: "0.2",
    simulation: { dt_max: 1e-6, t_stop: 0.01, solver: "tr_bdf2" },
    electrical: [],
    controls: [],
    mcu: [],
    layout: { grid_size: 20, components: {}, wires: [], labels: [] },
    probes: [],
  };
}

export function createInitialWorkspaceState(): WorkspaceCircuitState {
  return {
    docs: [
      {
        id: "buck",
        fileName: "buck_converter.esim.json",
        dirty: false,
        circuit: promoteLayoutLabelsToComponents(structuredClone(BUCK_CONVERTER_EXAMPLE)),
        history: createUndoHistory<CircuitFile>(50),
      },
      {
        id: "inverter",
        fileName: "spwm_inverter.esim.json",
        dirty: false,
        circuit: promoteLayoutLabelsToComponents(structuredClone(SPWM_INVERTER_EXAMPLE)),
        history: createUndoHistory<CircuitFile>(50),
      },
    ],
    activeDocId: "buck",
  };
}

export function getActiveDoc(ws: WorkspaceCircuitState): CircuitDocument {
  return ws.docs.find((d) => d.id === ws.activeDocId) ?? ws.docs[0];
}

function updateActiveDoc(
  ws: WorkspaceCircuitState,
  updater: (doc: CircuitDocument) => CircuitDocument,
): WorkspaceCircuitState {
  return {
    ...ws,
    docs: ws.docs.map((d) => (d.id === ws.activeDocId ? updater(d) : d)),
  };
}

export function switchActiveDoc(ws: WorkspaceCircuitState, docId: string): WorkspaceCircuitState {
  if (!ws.docs.some((d) => d.id === docId)) return ws;
  return { ...ws, activeDocId: docId };
}

export function addBlankTab(ws: WorkspaceCircuitState): WorkspaceCircuitState {
  const num = ws.docs.length + 1;
  const id = `sheet_${Date.now()}`;
  const doc: CircuitDocument = {
    id,
    fileName: `schematic_${num}.esim.json`,
    dirty: false,
    circuit: createBlankCircuit(),
    history: createUndoHistory<CircuitFile>(50),
  };
  return {
    docs: [...ws.docs, doc],
    activeDocId: id,
  };
}

export function closeTab(ws: WorkspaceCircuitState, docId: string): WorkspaceCircuitState {
  const idx = ws.docs.findIndex((d) => d.id === docId);
  if (idx === -1) return ws;

  if (ws.docs.length <= 1) {
    const id = `untitled_${Date.now()}`;
    return {
      docs: [
        {
          id,
          fileName: "untitled.esim.json",
          dirty: false,
          circuit: createBlankCircuit(),
          history: createUndoHistory<CircuitFile>(50),
        },
      ],
      activeDocId: id,
    };
  }

  const nextDocs = ws.docs.filter((d) => d.id !== docId);
  const nextActiveId =
    ws.activeDocId === docId
      ? nextDocs[Math.min(idx, nextDocs.length - 1)].id
      : ws.activeDocId;

  return {
    docs: nextDocs,
    activeDocId: nextActiveId,
  };
}

export function markActiveDocClean(ws: WorkspaceCircuitState): WorkspaceCircuitState {
  return updateActiveDoc(ws, (doc) => (doc.dirty ? { ...doc, dirty: false } : doc));
}

export function renameActiveDocAndMarkClean(
  ws: WorkspaceCircuitState,
  newFileName: string,
): WorkspaceCircuitState {
  const cleanName = newFileName.trim();
  return updateActiveDoc(ws, (doc) => ({
    ...doc,
    fileName: cleanName || doc.fileName,
    dirty: false,
  }));
}

export function loadCircuitIntoActiveDoc(
  ws: WorkspaceCircuitState,
  fileName: string,
  circuit: CircuitFile,
): WorkspaceCircuitState {
  const laidOut = autoLayoutMissingElements(structuredClone(circuit));
  return updateActiveDoc(ws, (doc) => ({
    ...doc,
    fileName,
    dirty: false,
    circuit: laidOut,
    history: createUndoHistory<CircuitFile>(50),
  }));
}

export function nextComponentId(circuit: CircuitFile, type: ComponentType): string {
  const prefix = SYMBOL_DEFS[type].prefix;
  let idx = 1;
  const existing = new Set(circuit.electrical.map((c) => c.id));
  while (existing.has(`${prefix}${idx}`)) idx++;
  return `${prefix}${idx}`;
}

export function addComponentToActiveDoc(
  ws: WorkspaceCircuitState,
  type: ComponentType,
  x: number,
  y: number,
  rot: RotationDeg,
): { state: WorkspaceCircuitState; createdId: string } {
  let createdId = "";
  const state = updateActiveDoc(ws, (doc) => {
    const history = pushUndoSnapshot(doc.history, doc.circuit);
    const next = structuredClone(doc.circuit);
    const id = nextComponentId(next, type);
    createdId = id;
    const def = SYMBOL_DEFS[type];

    const comp: ElectricalComponent = {
      id,
      type,
      nodes: type === "Ground" ? ["gnd"] : def.pins.map((_, i) => `n_${id}_${i + 1}`),
      params: { ...def.defaultParams },
    };

    next.electrical.push(comp);
    next.layout.components[id] = {
      x,
      y,
      rot,
      display: Object.keys(def.defaultParams),
    };

    if (type === "NetLabel") {
      next.layout.labels.push({
        id: `lb_${id}`,
        node: String(def.defaultParams.Net ?? "vout"),
        x,
        y,
        rot,
      });
    }

    return { ...doc, dirty: true, circuit: next, history };
  });

  return { state, createdId };
}

export function pushUndoForActiveDoc(ws: WorkspaceCircuitState): WorkspaceCircuitState {
  return updateActiveDoc(ws, (doc) => ({
    ...doc,
    history: pushUndoSnapshot(doc.history, doc.circuit),
  }));
}

/**
 * Move one or more selected components by (dx, dy) with automatic 90-degree Rubber-banding.
 */
export function moveSelectedGroupInActiveDoc(
  ws: WorkspaceCircuitState,
  compIds: string[],
  dx: number,
  dy: number,
): WorkspaceCircuitState {
  if (compIds.length === 0 || (dx === 0 && dy === 0)) return ws;
  return updateActiveDoc(ws, (doc) => {
    const next = structuredClone(doc.circuit);
    const movedPinMap = new Map<string, [number, number]>();

    for (const compId of compIds) {
      const comp = next.electrical.find((c) => c.id === compId);
      const cur = next.layout.components[compId];
      if (!comp || !cur) continue;

      const oldPins = getComponentWorldPins(comp.type, cur);
      const updatedLayout = { ...cur, x: cur.x + dx, y: cur.y + dy };
      next.layout.components[compId] = updatedLayout;
      const newPins = getComponentWorldPins(comp.type, updatedLayout);

      // Moving a NetLabel alone should never rubber-band underlying power wires
      if (comp.type !== "NetLabel") {
        oldPins.forEach(([ox, oy], idx) => {
          if (newPins[idx]) {
            movedPinMap.set(`${ox},${oy}`, newPins[idx]);
          }
        });
      }

      const lb = next.layout.labels.find((l) => l.id === `lb_${compId}`);
      if (lb) {
        lb.x = updatedLayout.x;
        lb.y = updatedLayout.y;
      }
    }

    next.layout.wires = updateWiresForMovedComponents(next.layout.wires, movedPinMap);
    return { ...doc, dirty: true, circuit: next };
  });
}

export function dragWireSegmentInActiveDoc(
  ws: WorkspaceCircuitState,
  wireId: string,
  segmentIndex: number,
  newX: number,
  newY: number,
): WorkspaceCircuitState {
  return updateActiveDoc(ws, (doc) => {
    const idx = doc.circuit.layout.wires.findIndex((w) => w.id === wireId);
    if (idx === -1) return doc;
    const orig = doc.circuit.layout.wires[idx];
    const updated = dragWireSegment(orig, segmentIndex, newX, newY);
    if (JSON.stringify(orig.points) === JSON.stringify(updated.points)) return doc;
    const next = structuredClone(doc.circuit);
    next.layout.wires[idx] = updated;
    return { ...doc, dirty: true, circuit: next };
  });
}

export function updateComponentLabelOffsetInActiveDoc(
  ws: WorkspaceCircuitState,
  compId: string,
  offsetX: number,
  offsetY: number,
): WorkspaceCircuitState {
  return updateActiveDoc(ws, (doc) => {
    const cur = doc.circuit.layout.components[compId];
    if (!cur) return doc;
    const prevOff = cur.label_offset ?? [0, 0];
    if (prevOff[0] === offsetX && prevOff[1] === offsetY) return doc;
    const next = structuredClone(doc.circuit);
    next.layout.components[compId] = {
      ...cur,
      label_offset: [offsetX, offsetY],
    };
    return { ...doc, dirty: true, circuit: next };
  });
}

export function addWireToActiveDoc(
  ws: WorkspaceCircuitState,
  points: [number, number][],
): WorkspaceCircuitState {
  if (points.length < 2) return ws;
  return updateActiveDoc(ws, (doc) => {
    const history = pushUndoSnapshot(doc.history, doc.circuit);
    const next = structuredClone(doc.circuit);
    const id = `w${Date.now()}`;
    const wire: WireLayout = { id, node: `net_${next.layout.wires.length + 1}`, points };
    next.layout.wires.push(wire);
    return { ...doc, dirty: true, circuit: next, history };
  });
}

export function deleteSelectedGroupFromActiveDoc(
  ws: WorkspaceCircuitState,
  compIds: string[],
  wireIds: string[],
): WorkspaceCircuitState {
  if (compIds.length === 0 && wireIds.length === 0) return ws;
  return updateActiveDoc(ws, (doc) => {
    const history = pushUndoSnapshot(doc.history, doc.circuit);
    const next = structuredClone(doc.circuit);
    const compSet = new Set(compIds);
    const wireSet = new Set(wireIds);

    if (compSet.size > 0) {
      next.electrical = next.electrical.filter((c) => !compSet.has(c.id));
      for (const id of compSet) {
        delete next.layout.components[id];
      }
      next.layout.labels = next.layout.labels.filter(
        (l) => !compSet.has(l.id.replace(/^lb_/, "")),
      );
    }
    if (wireSet.size > 0) {
      next.layout.wires = next.layout.wires.filter((w) => !wireSet.has(w.id));
    }
    return { ...doc, dirty: true, circuit: next, history };
  });
}

export function rotateSelectedGroupInActiveDoc(
  ws: WorkspaceCircuitState,
  compIds: string[],
): WorkspaceCircuitState {
  if (compIds.length === 0) return ws;
  return updateActiveDoc(ws, (doc) => {
    const history = pushUndoSnapshot(doc.history, doc.circuit);
    const next = structuredClone(doc.circuit);
    for (const compId of compIds) {
      const cur = next.layout.components[compId];
      if (!cur) continue;
      next.layout.components[compId] = {
        ...cur,
        rot: (((cur.rot + 90) % 360) as RotationDeg),
      };
    }
    return { ...doc, dirty: true, circuit: next, history };
  });
}

export function updateComponentPropsInActiveDoc(
  ws: WorkspaceCircuitState,
  compId: string,
  newId: string,
  params: Record<string, ParamValue>,
  display: string[],
): WorkspaceCircuitState {
  return updateActiveDoc(ws, (doc) => {
    const existingComp = doc.circuit.electrical.find((c) => c.id === compId);
    const existingLayout = doc.circuit.layout.components[compId];
    if (!existingComp) return doc;

    const trimmedId = newId.trim() || compId;
    const idExists = trimmedId !== compId && doc.circuit.electrical.some((c) => c.id === trimmedId);
    const finalId = idExists ? compId : trimmedId;

    const sameParams = JSON.stringify(existingComp.params) === JSON.stringify(params);
    const sameDisplay =
      JSON.stringify(existingLayout?.display ?? []) === JSON.stringify(display);
    if (finalId === compId && sameParams && sameDisplay) {
      return doc;
    }

    const history = pushUndoSnapshot(doc.history, doc.circuit);
    const next = structuredClone(doc.circuit);
    const comp = next.electrical.find((c) => c.id === compId);
    if (!comp) return doc;

    comp.id = finalId;
    comp.params = { ...params };

    const layout = next.layout.components[compId];
    if (layout) {
      if (finalId !== compId) {
        delete next.layout.components[compId];
      }
      next.layout.components[finalId] = { ...layout, display: [...display] };
    }

    if (comp.type === "SimControl") {
      next.simulation = {
        dt_max: parseEngValue(params.dt, next.simulation.dt_max),
        t_stop: parseEngValue(params.T_total, next.simulation.t_stop),
        solver: String(params.Solver ?? next.simulation.solver),
      };
    }

    if (comp.type === "NetLabel") {
      const lb = next.layout.labels.find((l) => l.id === `lb_${compId}`);
      if (lb) {
        lb.id = `lb_${finalId}`;
        lb.node = String(params.Net ?? lb.node);
      }
    }

    return { ...doc, dirty: true, circuit: next, history };
  });
}

export function updateMcuBlockInActiveDoc(
  ws: WorkspaceCircuitState,
  mcuBlock: import("../types/schema").McuBlock,
): WorkspaceCircuitState {
  return updateActiveDoc(ws, (doc) => {
    const history = pushUndoSnapshot(doc.history, doc.circuit);
    const next = structuredClone(doc.circuit);
    const idx = next.mcu.findIndex((m) => m.id === mcuBlock.id);
    if (idx >= 0) {
      next.mcu[idx] = { ...mcuBlock };
    } else {
      next.mcu.push({ ...mcuBlock });
    }
    // Keep matching canvas component params in sync if present
    const comp = next.electrical.find((c) => c.id === mcuBlock.id && c.type === "MCU");
    if (comp) {
      comp.params = {
        ...comp.params,
        Board: mcuBlock.board,
        File: mcuBlock.firmware ?? "",
        ...(mcuBlock.tick_hz !== undefined ? { TickHz: String(mcuBlock.tick_hz) } : {}),
        ...(mcuBlock.vref !== undefined ? { Vref: String(mcuBlock.vref) } : {}),
      };
    }
    return { ...doc, dirty: true, circuit: next, history };
  });
}

export function undoActiveDoc(ws: WorkspaceCircuitState): { state: WorkspaceCircuitState; didUndo: boolean } {
  let didUndo = false;
  const state = updateActiveDoc(ws, (doc) => {
    const res = undoSnapshot(doc.history, doc.circuit);
    if (!res.value) return doc;
    didUndo = true;
    return { ...doc, dirty: true, circuit: res.value, history: res.history };
  });
  return { state, didUndo };
}

export function redoActiveDoc(ws: WorkspaceCircuitState): { state: WorkspaceCircuitState; didRedo: boolean } {
  let didRedo = false;
  const state = updateActiveDoc(ws, (doc) => {
    const res = redoSnapshot(doc.history, doc.circuit);
    if (!res.value) return doc;
    didRedo = true;
    return { ...doc, dirty: true, circuit: res.value, history: res.history };
  });
  return { state, didRedo };
}
