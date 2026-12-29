import { formatParamDisplay } from "../symbols/iec_symbols";
import { getComponentWorldPins, snapToGrid } from "./grid";
import { buildOrthogonalWire } from "./router";
import type {
  CircuitFile,
  ComponentLayout,
  ElectricalComponent,
  LabelLayout,
  ParamValue,
  WireLayout,
} from "../types/schema";

const CONTROL_TYPE_MAP: Record<string, string> = {
  PI: "PI",
  Sum: "Sum",
  Comparator: "Comparator",
  PWM: "PWMGate",
  PWMGate: "PWMGate",
  Constant: "Constant",
  SineSource: "SineSource",
  Gain: "Gain",
  Integrator: "Integrator",
  MCU: "MCU",
};

function mapControlType(rawType: string): string {
  return CONTROL_TYPE_MAP[rawType] ?? rawType;
}

function stripSignalSign(raw: string): string {
  return raw.trim().replace(/^[+-]/, "").trim();
}

function estimateLabelWidth(comp: ElectricalComponent, displayKeys: string[]): number {
  const paramStr = displayKeys
    .filter((k) => comp.params[k] !== undefined)
    .map((k) => formatParamDisplay(comp.type, k, comp.params[k]))
    .join(", ");
  const textLen = Math.max(comp.id.length, paramStr.length);
  // Consolas 10px ≈ 6.4px/char + horizontal safety margin, minimum 140px
  return Math.max(140, Math.ceil((textLen * 6.4 + 44) / 20) * 20);
}

function getControlPinRoles(comp: ElectricalComponent): {
  inputs: string[];
  outputs: Array<{ pinIdx: number; signal: string }>;
} {
  if (comp.type === "Constant" || comp.type === "SineSource") {
    const sig = stripSignalSign(comp.nodes[0] ?? "");
    return { inputs: [], outputs: sig ? [{ pinIdx: 0, signal: sig }] : [] };
  }
  if (comp.type === "ClarkePark") {
    const inputs = comp.nodes.slice(0, 4).map(stripSignalSign);
    const outputs: Array<{ pinIdx: number; signal: string }> = [];
    const dSig = stripSignalSign(comp.nodes[4] ?? "");
    const qSig = stripSignalSign(comp.nodes[5] ?? String(comp.params.out_q ?? ""));
    if (dSig) outputs.push({ pinIdx: 4, signal: dSig });
    if (qSig) outputs.push({ pinIdx: 5, signal: qSig });
    return { inputs, outputs };
  }
  if (comp.type === "InvPark") {
    const inputs = comp.nodes.slice(0, 3).map(stripSignalSign);
    const outputs: Array<{ pinIdx: number; signal: string }> = [];
    const aSig = stripSignalSign(comp.nodes[3] ?? "");
    const bSig = stripSignalSign(comp.nodes[4] ?? String(comp.params.out_b ?? ""));
    const cSig = stripSignalSign(comp.nodes[5] ?? String(comp.params.out_c ?? ""));
    if (aSig) outputs.push({ pinIdx: 3, signal: aSig });
    if (bSig) outputs.push({ pinIdx: 4, signal: bSig });
    if (cSig) outputs.push({ pinIdx: 5, signal: cSig });
    return { inputs, outputs };
  }
  if (comp.type === "Encoder") {
    const inputs = comp.nodes.slice(0, 1).map(stripSignalSign);
    const outputs: Array<{ pinIdx: number; signal: string }> = [];
    const aSig = stripSignalSign(comp.nodes[1] ?? "");
    const bSig = stripSignalSign(comp.nodes[2] ?? String(comp.params.out_b ?? ""));
    const zSig = stripSignalSign(comp.nodes[3] ?? String(comp.params.out_z ?? ""));
    if (aSig) outputs.push({ pinIdx: 1, signal: aSig });
    if (bSig) outputs.push({ pinIdx: 2, signal: bSig });
    if (zSig) outputs.push({ pinIdx: 3, signal: zSig });
    return { inputs, outputs };
  }
  if (comp.nodes.length === 0) return { inputs: [], outputs: [] };
  const outIdx = comp.nodes.length - 1;
  const output = stripSignalSign(comp.nodes[outIdx] ?? "");
  const inputs = comp.nodes.slice(0, -1).map(stripSignalSign);
  return { inputs, outputs: output ? [{ pinIdx: outIdx, signal: output }] : [] };
}

/**
 * Promote unlinked `circuit.layout.labels[]` entries into interactive `NetLabel` components
 * so users can click-select, marquee-select, drag, delete, undo/redo, and double-click rename every tag ([UI-LABEL-1]).
 * Keeps `lb_${compId}` linked in `layout.labels[]` to preserve JSON schema compatibility without double-drawing.
 */
export function promoteLayoutLabelsToComponents(circuit: CircuitFile): CircuitFile {
  const labels = circuit.layout.labels ?? [];
  if (labels.length === 0) return circuit;

  const existingCompMap = circuit.layout.components ?? {};
  const needsPromotion = labels.some(
    (lb) => lb.node && !(lb.id.startsWith("lb_") && existingCompMap[lb.id.slice(3)]),
  );
  if (!needsPromotion) return circuit;

  const nextElectrical = [...circuit.electrical];
  const nextComponents: Record<string, ComponentLayout> = { ...existingCompMap };
  const usedIds = new Set<string>(nextElectrical.map((c) => c.id));
  const nextLabels: LabelLayout[] = [];

  let seq = 1;
  for (const lb of labels) {
    if (!lb.node || (lb.id.startsWith("lb_") && nextComponents[lb.id.slice(3)])) {
      nextLabels.push(lb);
      continue;
    }

    const cleanNode = lb.node.replace(/[^a-zA-Z0-9_]/g, "");
    let compId = cleanNode ? `NET_${cleanNode}` : `NET${seq}`;
    while (usedIds.has(compId) || nextComponents[compId]) {
      compId = `NET${seq++}`;
    }
    usedIds.add(compId);

    nextElectrical.push({
      id: compId,
      type: "NetLabel",
      nodes: [lb.node],
      params: { Net: lb.node },
    });
    nextComponents[compId] = {
      x: lb.x,
      y: lb.y,
      rot: lb.rot ?? 0,
      display: ["Net"],
    };
    nextLabels.push({
      ...lb,
      id: `lb_${compId}`,
      rot: lb.rot ?? 0,
    });
  }

  return {
    ...circuit,
    electrical: nextElectrical,
    layout: {
      ...circuit.layout,
      components: nextComponents,
      labels: nextLabels,
    },
  };
}

/**
 * Human-AI Two-Way Sync Auto-Layout (Phase 2.2 / Phase 3.2):
 * - Preserves 100% of existing human-placed components, wires, and labels without moving them.
 * - Groups missing `controls` blocks into separate signal-chain / phase rows (e.g. SinA -> PwmA_hi/lo,
 *   SinB -> PwmB_hi/lo, SinC -> PwmC_hi/lo) instead of cramming everything into a single line.
 * - Calculates dynamic horizontal column spacing from formatted parameter label widths so text never overlaps.
 * - Routes orthogonal control wires strictly from producer output pin -> dedicated vertical bus column ->
 *   consumer input pins so wires never cross another block's pins (prevents `DuplicateOutput` shorts).
 */
export function autoLayoutMissingElements(circuit: CircuitFile): CircuitFile {
  const existingLayouts = circuit.layout.components ?? {};
  const existingIds = new Set(Object.keys(existingLayouts));
  const electricalIds = new Set(circuit.electrical.map((c) => c.id));

  const missingElectrical = circuit.electrical.filter((c) => !existingIds.has(c.id));

  // Ensure every McuBlock in circuit.mcu[] has a corresponding visual MCU component in electrical[] (Phase 4.1)
  const synthesizedMcus: ElectricalComponent[] = [];
  for (const mcu of circuit.mcu ?? []) {
    if (!mcu?.id || electricalIds.has(mcu.id)) continue;
    synthesizedMcus.push({
      id: mcu.id,
      type: "MCU",
      nodes: Object.values(mcu.pins ?? {}),
      params: {
        Board: mcu.board || "arduino_uno",
        File: mcu.firmware ?? "embedded",
      },
    });
    electricalIds.add(mcu.id);
    if (!existingIds.has(mcu.id)) {
      missingElectrical.push(synthesizedMcus[synthesizedMcus.length - 1]);
    }
  }

  // Collect existing electrical node names and switch gate names before adding new control blocks
  const existingElecNodes = new Set<string>();
  const existingSwitchGatePins = new Map<string, [number, number][]>();

  for (const comp of circuit.electrical) {
    for (const n of comp.nodes) {
      if (n) existingElecNodes.add(n);
    }
    if (comp.gate && existingLayouts[comp.id]) {
      const worldPins = getComponentWorldPins(comp.type, existingLayouts[comp.id]);
      const gatePin = worldPins[2];
      if (gatePin) {
        const list = existingSwitchGatePins.get(comp.gate) ?? [];
        list.push(gatePin);
        existingSwitchGatePins.set(comp.gate, list);
      }
    }
  }
  for (const lb of circuit.layout.labels ?? []) {
    if (lb.node) existingElecNodes.add(lb.node);
  }

  // Convert AI-added controls[] blocks not yet in electrical/layout
  const missingControls: ElectricalComponent[] = [];
  for (const raw of circuit.controls ?? []) {
    if (!raw || typeof raw !== "object") continue;
    const id = typeof raw.id === "string" ? raw.id : "";
    const typeStr = typeof raw.type === "string" ? raw.type : "PI";
    if (!id || existingIds.has(id) || electricalIds.has(id)) continue;

    const mappedType = mapControlType(typeStr);
    const nodes: string[] = [];
    let derivedSigns = "";

    if (Array.isArray(raw.in)) {
      for (const n of raw.in) {
        if (typeof n === "string") {
          const trimmed = n.trim();
          if (trimmed.startsWith("-")) {
            derivedSigns += "-";
            nodes.push(trimmed.slice(1).trim());
          } else {
            derivedSigns += "+";
            nodes.push(trimmed.replace(/^\+/, "").trim());
          }
        }
      }
    }
    if (typeof raw.out === "string" && raw.out.trim()) {
      nodes.push(raw.out.trim());
    }

    const params: Record<string, ParamValue> = {};
    if (raw.params && typeof raw.params === "object") {
      for (const [k, v] of Object.entries(raw.params as Record<string, unknown>)) {
        if (typeof v === "number" || typeof v === "string") {
          params[k] = v;
        }
      }
    }
    if (mappedType === "ClarkePark" && typeof params.out_q === "string" && params.out_q.trim()) {
      nodes.push(params.out_q.trim());
    } else if (mappedType === "InvPark") {
      if (typeof params.out_b === "string" && params.out_b.trim()) nodes.push(params.out_b.trim());
      if (typeof params.out_c === "string" && params.out_c.trim()) nodes.push(params.out_c.trim());
    } else if (mappedType === "Encoder") {
      if (typeof params.out_b === "string" && params.out_b.trim()) nodes.push(params.out_b.trim());
      if (typeof params.out_z === "string" && params.out_z.trim()) nodes.push(params.out_z.trim());
    }
    if (mappedType === "Sum" && !params.signs && !params.Signs && derivedSigns.length >= 2) {
      params.signs = derivedSigns;
    }

    missingControls.push({
      id,
      type: mappedType,
      nodes,
      params,
    });
  }

  if (missingElectrical.length === 0 && missingControls.length === 0 && synthesizedMcus.length === 0) {
    return promoteLayoutLabelsToComponents(circuit);
  }
  if (missingElectrical.length === 0 && missingControls.length === 0 && synthesizedMcus.length > 0) {
    return promoteLayoutLabelsToComponents({
      ...circuit,
      electrical: [...circuit.electrical, ...synthesizedMcus],
    });
  }

  // Compute bounding box of existing placed circuit (never move existing items)
  let minX = 120;
  let maxY = 120;
  let hasExisting = false;
  for (const layout of Object.values(existingLayouts)) {
    if (!hasExisting) {
      minX = layout.x;
      maxY = layout.y;
      hasExisting = true;
    } else {
      minX = Math.min(minX, layout.x);
      maxY = Math.max(maxY, layout.y);
    }
  }
  for (const w of circuit.layout.wires ?? []) {
    for (const [wx, wy] of w.points) {
      if (!hasExisting) {
        minX = wx;
        maxY = wy;
        hasExisting = true;
      } else {
        minX = Math.min(minX, wx);
        maxY = Math.max(maxY, wy);
      }
    }
  }

  const baseX = snapToGrid(Math.max(120, minX));
  let cursorY = snapToGrid(hasExisting ? maxY + 120 : 160);
  const rowSpacing = 100;

  const nextElectrical = [...circuit.electrical, ...synthesizedMcus, ...missingControls];
  const nextLayouts: Record<string, ComponentLayout> = { ...existingLayouts };

  const defaultDisplayKeys = (comp: ElectricalComponent) =>
    Object.keys(comp.params).filter((k) => k !== "signs" && k !== "min" && k !== "max");

  // 1. Place any missing electrical components first in clean spaced rows
  if (missingElectrical.length > 0) {
    const elecCols = 5;
    const elecSpacingX = 180;
    missingElectrical.forEach((comp, idx) => {
      const col = idx % elecCols;
      const row = Math.floor(idx / elecCols);
      nextLayouts[comp.id] = {
        x: snapToGrid(baseX + col * elecSpacingX),
        y: snapToGrid(cursorY + row * rowSpacing),
        rot: 0,
        display: defaultDisplayKeys(comp),
      };
    });
    const elecRows = Math.ceil(missingElectrical.length / elecCols);
    cursorY = snapToGrid(cursorY + elecRows * rowSpacing + 40);
  }

  // 2. Place missing control blocks grouped by connected signal chains (multi-output aware — [V1.3-07])
  const ctrlById = new Map<string, ElectricalComponent>();
  const producerBySignal = new Map<string, { compId: string; outPinIdx: number }>();
  const consumersBySignal = new Map<string, Array<{ compId: string; inIdx: number }>>();

  for (const comp of missingControls) {
    ctrlById.set(comp.id, comp);
    const roles = getControlPinRoles(comp);
    for (const out of roles.outputs) {
      producerBySignal.set(out.signal, { compId: comp.id, outPinIdx: out.pinIdx });
    }
    roles.inputs.forEach((sig, inIdx) => {
      if (!sig) return;
      const list = consumersBySignal.get(sig) ?? [];
      list.push({ compId: comp.id, inIdx });
      consumersBySignal.set(sig, list);
    });
  }

  // Build undirected adjacency among missingControls to discover independent signal chains/groups
  const adj = new Map<string, Set<string>>();
  for (const comp of missingControls) adj.set(comp.id, new Set());
  for (const [sig, prod] of producerBySignal.entries()) {
    const consumers = consumersBySignal.get(sig) ?? [];
    for (const { compId } of consumers) {
      if (compId !== prod.compId) {
        adj.get(prod.compId)?.add(compId);
        adj.get(compId)?.add(prod.compId);
      }
    }
  }

  const visited = new Set<string>();
  const groups: string[][] = [];
  for (const comp of missingControls) {
    if (visited.has(comp.id)) continue;
    const grp: string[] = [];
    const queue = [comp.id];
    visited.add(comp.id);
    while (queue.length > 0) {
      const cur = queue.shift()!;
      grp.push(cur);
      for (const nb of adj.get(cur) ?? []) {
        if (!visited.has(nb)) {
          visited.add(nb);
          queue.push(nb);
        }
      }
    }
    groups.push(grp);
  }

  // Assign topological stage (column index) per group and track max stage width across all groups
  interface GroupPlacement {
    stages: Map<number, string[]>;
    maxStage: number;
    maxRows: number;
  }
  const groupPlacements: GroupPlacement[] = [];
  const stageWidths = new Map<number, number>();
  const globalStageOf = new Map<string, number>();

  for (const grp of groups) {
    const grpSet = new Set(grp);
    const inDeg = new Map<string, number>();
    const outEdges = new Map<string, string[]>();
    for (const id of grp) {
      inDeg.set(id, 0);
      outEdges.set(id, []);
    }
    for (const id of grp) {
      const roles = getControlPinRoles(ctrlById.get(id)!);
      for (const out of roles.outputs) {
        for (const { compId } of consumersBySignal.get(out.signal) ?? []) {
          if (grpSet.has(compId) && compId !== id) {
            outEdges.get(id)?.push(compId);
            inDeg.set(compId, (inDeg.get(compId) ?? 0) + 1);
          }
        }
      }
    }

    const stageOf = new Map<string, number>();
    const queue = grp.filter((id) => (inDeg.get(id) ?? 0) === 0);
    if (queue.length === 0 && grp.length > 0) queue.push(grp[0]);
    for (const id of queue) stageOf.set(id, 0);

    const topoSeen = new Set<string>(queue);
    while (queue.length > 0) {
      const cur = queue.shift()!;
      const curStage = stageOf.get(cur) ?? 0;
      for (const nextId of outEdges.get(cur) ?? []) {
        const prevStage = stageOf.get(nextId) ?? 0;
        if (curStage + 1 > prevStage) stageOf.set(nextId, curStage + 1);
        inDeg.set(nextId, (inDeg.get(nextId) ?? 1) - 1);
        if ((inDeg.get(nextId) ?? 0) <= 0 && !topoSeen.has(nextId)) {
          topoSeen.add(nextId);
          queue.push(nextId);
        }
      }
    }
    for (const id of grp) {
      if (!stageOf.has(id)) stageOf.set(id, 0);
      globalStageOf.set(id, stageOf.get(id)!);
    }

    const stages = new Map<number, string[]>();
    let maxStage = 0;
    for (const id of grp) {
      const st = stageOf.get(id) ?? 0;
      if (st > maxStage) maxStage = st;
      const list = stages.get(st) ?? [];
      list.push(id);
      stages.set(st, list);

      const comp = ctrlById.get(id)!;
      const estW = estimateLabelWidth(comp, defaultDisplayKeys(comp));
      stageWidths.set(st, Math.max(stageWidths.get(st) ?? 160, estW));
    }

    let maxRows = 1;
    for (const list of stages.values()) {
      if (list.length > maxRows) maxRows = list.length;
    }
    groupPlacements.push({ stages, maxStage, maxRows });
  }

  // Compute X coordinate center for each stage column with generous label + tag clearance
  const stageCenterX = new Map<number, number>();
  let runningX = baseX;
  const maxGlobalStage = Math.max(0, ...Array.from(stageWidths.keys()));
  for (let st = 0; st <= maxGlobalStage; st++) {
    const colW = snapToGrid(Math.max(200, stageWidths.get(st) ?? 200));
    stageCenterX.set(st, snapToGrid(runningX + colW / 2));
    runningX += colW + 100;
  }

  // Place each group cleanly in its own vertical band (no label or wire overlap)
  for (const gp of groupPlacements) {
    const groupBandH = gp.maxRows * rowSpacing;
    for (let st = 0; st <= gp.maxStage; st++) {
      const ids = gp.stages.get(st) ?? [];
      const cx = stageCenterX.get(st) ?? baseX;
      // Vertically center single-block stages relative to fan-out stacks (e.g. SinA centered between PwmA_hi/lo)
      const offsetRows = (gp.maxRows - ids.length) / 2;
      ids.forEach((id, rowIdx) => {
        const comp = ctrlById.get(id)!;
        const cy = snapToGrid(cursorY + (offsetRows + rowIdx) * rowSpacing);
        nextLayouts[id] = {
          x: cx,
          y: cy,
          rot: 0,
          display: defaultDisplayKeys(comp),
        };
      });
    }
    cursorY = snapToGrid(cursorY + groupBandH + 20);
  }

  // 3. Route non-crossing orthogonal wires strictly from producer output -> dedicated busX -> consumer inputs
  const nextWires: WireLayout[] = [...(circuit.layout.wires ?? [])];
  const nextLabels: LabelLayout[] = [...(circuit.layout.labels ?? [])];
  const labelPosKeys = new Set(nextLabels.map((l) => `${l.node}@${l.x},${l.y}`));

  const ensureLabel = (node: string, x: number, y: number, rot: 0 | 90 | 180 | 270 = 0) => {
    const key = `${node}@${x},${y}`;
    if (labelPosKeys.has(key)) return;
    labelPosKeys.add(key);
    nextLabels.push({
      id: `lb_auto_${nextLabels.length + 1}`,
      node,
      x,
      y,
      rot,
    });
  };

  let wireSeq = nextWires.length + 1;

  // 3a. Connect missing electrical components sharing nodes
  const elecNodePins = new Map<string, [number, number][]>();
  for (const comp of missingElectrical) {
    const layout = nextLayouts[comp.id];
    if (!layout) continue;
    const worldPins = getComponentWorldPins(comp.type, layout);
    comp.nodes.forEach((node, pinIdx) => {
      if (!node || !worldPins[pinIdx]) return;
      const list = elecNodePins.get(node) ?? [];
      list.push(worldPins[pinIdx]);
      elecNodePins.set(node, list);
    });
  }
  for (const [node, pins] of elecNodePins.entries()) {
    for (let i = 0; i < pins.length - 1; i++) {
      const pts = buildOrthogonalWire(pins[i], pins[i + 1]);
      if (pts.length >= 2) {
        nextWires.push({ id: `w_auto_${wireSeq++}`, node, points: pts });
      }
    }
    if (existingElecNodes.has(node)) {
      for (const [px, py] of pins) ensureLabel(node, px, py);
    }
  }

  // 3b. Connect control signal chains without wire-to-wire shorts ([V1.3-07]):
  //     - Direct straight horizontal wire ONLY for adjacent-stage same-row 1-to-1 connections.
  //     - Clean NetLabel tags (rot: 0 on output pin, rot: 180 on left-side input pin) for multi-output,
  //       cross-stage, vertically offset, or fan-out nets so two signals can NEVER short on a shared busX!
  for (const [sig, prod] of producerBySignal.entries()) {
    const prodComp = ctrlById.get(prod.compId)!;
    const prodLayout = nextLayouts[prod.compId];
    if (!prodLayout) continue;
    const prodPins = getComponentWorldPins(prodComp.type, prodLayout);
    const outPin = prodPins[prod.outPinIdx];
    if (!outPin) continue;

    const prodStage = globalStageOf.get(prod.compId) ?? 0;
    const targets = (consumersBySignal.get(sig) ?? [])
      .map(({ compId, inIdx }) => {
        const cComp = ctrlById.get(compId);
        const cLayout = nextLayouts[compId];
        if (!cComp || !cLayout) return null;
        const cPins = getComponentWorldPins(cComp.type, cLayout);
        const inPin = cPins[inIdx];
        if (!inPin) return null;
        return { compId, pin: inPin, layout: cLayout, stage: globalStageOf.get(compId) ?? 0 };
      })
      .filter(
        (t): t is { compId: string; pin: [number, number]; layout: ComponentLayout; stage: number } =>
          t !== null,
      );

    const switchGatePins = existingSwitchGatePins.get(sig);
    const hasExternalTap = Boolean((switchGatePins && switchGatePins.length > 0) || existingElecNodes.has(sig));

    if (
      targets.length === 1 &&
      !hasExternalTap &&
      targets[0].stage === prodStage + 1 &&
      targets[0].pin[1] === outPin[1] &&
      targets[0].pin[0] > outPin[0]
    ) {
      // Guaranteed unobstructed straight horizontal wire
      nextWires.push({
        id: `w_auto_${wireSeq++}`,
        node: sig,
        points: [outPin, targets[0].pin],
      });
    } else if (targets.length > 0 || hasExternalTap) {
      // Non-crossing NetLabel connection (rot: 0 pointing right from outPin, rot: 180 pointing left from inPin)
      ensureLabel(sig, outPin[0], outPin[1], 0);
      for (const t of targets) {
        const isLeftPin = t.pin[0] < t.layout.x;
        ensureLabel(sig, t.pin[0], t.pin[1], isLeftPin ? 180 : 0);
      }
      if (switchGatePins && switchGatePins.length > 0) {
        for (const [gx, gy] of switchGatePins) {
          ensureLabel(sig, gx, gy, 180);
        }
      }
    }
  }

  // 3c. Attach NetLabels for control inputs referencing external electrical or motor/sensor signals (e.g. vout, M1.ia)
  for (const comp of missingControls) {
    const layout = nextLayouts[comp.id];
    if (!layout) continue;
    const roles = getControlPinRoles(comp);
    const pins = getComponentWorldPins(comp.type, layout);
    roles.inputs.forEach((sig, inIdx) => {
      if (!sig || producerBySignal.has(sig) || !pins[inIdx]) return;
      const isLeftPin = pins[inIdx][0] < layout.x;
      ensureLabel(sig, pins[inIdx][0], pins[inIdx][1], isLeftPin ? 180 : 0);
    });
  }

  return promoteLayoutLabelsToComponents({
    ...circuit,
    electrical: nextElectrical,
    layout: {
      ...circuit.layout,
      components: nextLayouts,
      wires: nextWires,
      labels: nextLabels,
    },
  });
}
