import { autoLayoutMissingElements } from "./auto_layout";
import { getComponentWorldPins } from "./grid";
import {
  CONTROL_COMPONENT_TYPES,
  parseEngValue,
  type CircuitFile,
  type ControlBlockDef,
  type McuBlock,
} from "../types/schema";

class UnionFind {
  private parent = new Map<string, string>();

  add(x: string): void {
    if (!this.parent.has(x)) {
      this.parent.set(x, x);
    }
  }

  find(x: string): string {
    this.add(x);
    let root = x;
    while (this.parent.get(root) !== root) {
      root = this.parent.get(root)!;
    }
    let cur = x;
    while (cur !== root) {
      const next = this.parent.get(cur)!;
      this.parent.set(cur, root);
      cur = next;
    }
    return root;
  }

  union(a: string, b: string): void {
    const ra = this.find(a);
    const rb = this.find(b);
    if (ra !== rb) {
      this.parent.set(rb, ra);
    }
  }
}

function ptKey(x: number, y: number): string {
  return `${x},${y}`;
}

function pointOnOrthoSegment(
  px: number,
  py: number,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
): boolean {
  if (x1 === x2 && px === x1) {
    return py >= Math.min(y1, y2) && py <= Math.max(y1, y2);
  }
  if (y1 === y2 && py === y1) {
    return px >= Math.min(x1, x2) && px <= Math.max(x1, x2);
  }
  return false;
}

function cleanProbeNetName(rawName: string): string {
  const trimmed = rawName.trim();
  const match = trimmed.match(/^[VvIi]\(([^)]+)\)$/);
  if (match && match[1].trim()) {
    return match[1].trim();
  }
  return trimmed;
}

function applySumSign(signal: string, signChar: string | undefined): string {
  if (!signal) return signal;
  return signChar === "-" ? `-${signal}` : signal;
}

/**
 * Domain-Separated Geometric Netlist Extraction (Phase 2.1):
 * 1. Computes Electrical Union-Find over electrical power components, CurrentProbes, Ground, wires, and NetLabels.
 * 2. Computes Control Signal Netlist separately: Control block inputs touching an electrical node read
 *    its voltage via High-Impedance Sense without ever shorting electrical nodes together in MNA.
 * 3. Populates `controls[]` with fixed pin roles (including `Sum` sign prefixes like `["ref_v", "-vout"]`)
 *    and updates switch `gate` when connected to a `PWMGate` or `Comparator` output.
 * 4. Preserves all `layout` coordinates 100%.
 */
export function extractConnectivityNetlist(circuit: CircuitFile): CircuitFile {
  const uf = new UnionFind();
  const allPoints = new Map<string, [number, number]>();
  const segments: Array<[number, number, number, number]> = [];
  const pinCountAtPoint = new Map<string, number>();

  const registerPoint = (x: number, y: number): string => {
    const k = ptKey(x, y);
    uf.add(k);
    if (!allPoints.has(k)) {
      allPoints.set(k, [x, y]);
    }
    return k;
  };

  // 1. Collect all component world pins
  const compPinKeys = new Map<string, string[]>();
  const electricalPointKeys = new Set<string>();

  for (const comp of circuit.electrical) {
    const layout = circuit.layout.components[comp.id];
    if (!layout) {
      compPinKeys.set(comp.id, []);
      continue;
    }
    const matchingMcu = comp.type === "MCU" ? circuit.mcu?.find((m) => m.id === comp.id) : undefined;
    const worldPins = getComponentWorldPins(comp.type, layout, matchingMcu);
    const keys = worldPins.map(([px, py]) => {
      const k = registerPoint(px, py);
      pinCountAtPoint.set(k, (pinCountAtPoint.get(k) ?? 0) + 1);
      return k;
    });
    compPinKeys.set(comp.id, keys);

    if (
      !CONTROL_COMPONENT_TYPES.has(comp.type) &&
      comp.type !== "MCU" &&
      comp.type !== "VoltageProbe" &&
      comp.type !== "DiffVoltageProbe"
    ) {
      // For switches (MOSFET/IGBT/IdealSwitch), only pins 0..1 are power electrical terminals; pin 2 is gate sense
      const elecPinCount =
        comp.type === "MOSFET" || comp.type === "IGBT" || comp.type === "IdealSwitch"
          ? Math.min(2, keys.length)
          : keys.length;
      for (let i = 0; i < elecPinCount; i++) {
        electricalPointKeys.add(keys[i]);
      }
    }
  }

  // 2. Collect wire vertices and union consecutive wire points
  const wirePointKeys = new Set<string>();
  for (const wire of circuit.layout.wires) {
    for (let i = 0; i < wire.points.length; i++) {
      const [x, y] = wire.points[i];
      const k = registerPoint(x, y);
      wirePointKeys.add(k);
      if (i > 0) {
        const [px, py] = wire.points[i - 1];
        uf.union(ptKey(px, py), k);
        segments.push([px, py, x, y]);
      }
    }
  }

  for (const lb of circuit.layout.labels) {
    registerPoint(lb.x, lb.y);
  }

  // 3. Union any point touching a wire segment (T-Junction & pin-to-wire contact)
  for (const [k, [px, py]] of allPoints.entries()) {
    for (const [x1, y1, x2, y2] of segments) {
      if (pointOnOrthoSegment(px, py, x1, y1, x2, y2)) {
        uf.union(k, ptKey(x1, y1));
      }
    }
  }

  // 4. Union NetLabels sharing the same name
  const labelGroups = new Map<string, string[]>();
  const addLabelPoint = (name: string, key: string) => {
    const clean = name.trim();
    if (!clean) return;
    const list = labelGroups.get(clean) ?? [];
    list.push(key);
    labelGroups.set(clean, list);
  };

  for (const comp of circuit.electrical) {
    if (comp.type === "NetLabel") {
      const keys = compPinKeys.get(comp.id) ?? [];
      if (keys[0]) {
        addLabelPoint(String(comp.params.Net ?? ""), keys[0]);
      }
    }
  }
  for (const lb of circuit.layout.labels) {
    addLabelPoint(lb.node, ptKey(lb.x, lb.y));
  }
  // If a VoltageProbe's cleaned net name (e.g. V(vo_a) -> vo_a) matches a NetLabel (e.g. on CP1),
  // link the probe pin into that label group so control blocks sense the exact electrical node ([V1.3-07])
  for (const comp of circuit.electrical) {
    if (comp.type === "VoltageProbe") {
      const keys = compPinKeys.get(comp.id) ?? [];
      if (keys[0]) {
        const candidate = cleanProbeNetName(String(comp.params.Name ?? comp.id));
        if (candidate && labelGroups.has(candidate)) {
          addLabelPoint(candidate, keys[0]);
        }
      }
    }
  }
  for (const keys of labelGroups.values()) {
    for (let i = 1; i < keys.length; i++) {
      uf.union(keys[0], keys[i]);
    }
  }

  // 5. Net Naming Priority:
  //    (1) Ground -> "gnd" (union all Ground symbols into a single reference node for Multi-Ground support)
  //    (2) NetLabel
  //    (3) VoltageProbe (e.g. V(vout) -> vout)
  //    (4) Control Block output signal (if not already named by electrical/label)
  //    (5) Deterministic net_1, net_2, ...
  const rootNames = new Map<string, string>();
  const usedNames = new Set<string>();

  const groundKeys: string[] = [];
  for (const comp of circuit.electrical) {
    if (comp.type === "Ground") {
      const keys = compPinKeys.get(comp.id) ?? [];
      if (keys[0]) {
        groundKeys.push(keys[0]);
      }
    }
  }
  for (let i = 1; i < groundKeys.length; i++) {
    uf.union(groundKeys[0], groundKeys[i]);
  }
  if (groundKeys[0]) {
    rootNames.set(uf.find(groundKeys[0]), "gnd");
    usedNames.add("gnd");
  }

  // IsolatedGround (GNDn): keep separate named reference net (never merged into "gnd")
  for (const comp of circuit.electrical) {
    if (comp.type === "IsolatedGround") {
      const keys = compPinKeys.get(comp.id) ?? [];
      if (keys[0]) {
        const netName = String(comp.params.net ?? "gnd1").trim() || "gnd1";
        const root = uf.find(keys[0]);
        if (!rootNames.has(root)) {
          rootNames.set(root, netName);
          usedNames.add(netName);
        }
      }
    }
  }

  for (const [labelName, keys] of labelGroups.entries()) {
    if (keys.length === 0) continue;
    const root = uf.find(keys[0]);
    if (!rootNames.has(root)) {
      rootNames.set(root, labelName);
      usedNames.add(labelName);
    }
  }

  for (const comp of circuit.electrical) {
    if (comp.type === "VoltageProbe") {
      const keys = compPinKeys.get(comp.id) ?? [];
      if (keys[0]) {
        const root = uf.find(keys[0]);
        if (!rootNames.has(root)) {
          const candidate = cleanProbeNetName(String(comp.params.Name ?? comp.id));
          if (candidate && !usedNames.has(candidate)) {
            rootNames.set(root, candidate);
            usedNames.add(candidate);
          }
        }
      }
    }
  }

  // Identify roots that belong to electrical power nodes
  const electricalRoots = new Set<string>();
  for (const ek of electricalPointKeys) {
    electricalRoots.add(uf.find(ek));
  }

  // Name pure control-output nets deterministically (including multi-output blocks — [V1.3-07])
  const getControlOutputPinIndices = (type: string, len: number): number[] => {
    if (type === "ClarkePark") return len >= 6 ? [4, 5] : [len - 1];
    if (type === "InvPark") return len >= 6 ? [3, 4, 5] : [len - 1];
    if (type === "Encoder") return len >= 4 ? [1, 2, 3] : [len - 1];
    return len > 0 ? [len - 1] : [];
  };

  for (const comp of circuit.electrical) {
    if (!CONTROL_COMPONENT_TYPES.has(comp.type)) continue;
    const keys = compPinKeys.get(comp.id) ?? [];
    const outIndices = getControlOutputPinIndices(comp.type, keys.length);
    outIndices.forEach((pinIdx, oi) => {
      const outKey = keys[pinIdx];
      if (!outKey) return;
      const root = uf.find(outKey);
      if (!rootNames.has(root) && !electricalRoots.has(root)) {
        const suffix = oi === 0 ? "out" : `out${oi}`;
        const candidate = `${comp.id.toLowerCase()}_${suffix}`;
        if (!usedNames.has(candidate)) {
          rootNames.set(root, candidate);
          usedNames.add(candidate);
        }
      }
    });
  }

  let netSeq = 1;
  const getNetName = (pointKey: string): string => {
    const root = uf.find(pointKey);
    const existing = rootNames.get(root);
    if (existing) return existing;
    while (usedNames.has(`net_${netSeq}`)) netSeq++;
    const name = `net_${netSeq++}`;
    rootNames.set(root, name);
    usedNames.add(name);
    return name;
  };

  // Count total connected pins/wires per root to detect unconnected control inputs (e.g. open-loop PWMGate)
  const rootConnections = new Map<string, number>();
  for (const [k, cnt] of pinCountAtPoint.entries()) {
    const r = uf.find(k);
    rootConnections.set(r, (rootConnections.get(r) ?? 0) + cnt);
  }

  // 6. Map Gate Drivers (PWMGate, Comparator, MCU, and Digital/Logic gate drivers — [V1.3-06])
  const LOGIC_GATE_DRIVER_TYPES = new Set([
    "NotGate",
    "DeadTime",
    "AndGate",
    "OrGate",
    "XorGate",
    "NandGate",
    "NorGate",
    "XnorGate",
    "DFlipFlop",
    "SRLatch",
    "Multiplexer",
  ]);
  const gateDriverByNet = new Map<string, string>();
  const closedLoopPwmIds = new Set<string>();
  for (const comp of circuit.electrical) {
    const keys = compPinKeys.get(comp.id) ?? [];
    if (comp.type === "PWMGate" && keys[1]) {
      const inKey = keys[0];
      const inRoot = inKey ? uf.find(inKey) : "";
      const hasInputDriver = inRoot ? (rootConnections.get(inRoot) ?? 0) >= 2 : false;
      const outNet = getNetName(keys[1]);
      if (hasInputDriver) {
        closedLoopPwmIds.add(comp.id);
        gateDriverByNet.set(outNet, outNet);
      } else {
        gateDriverByNet.set(outNet, comp.id);
      }
    } else if (comp.type === "Comparator" && keys[2]) {
      const outNet = getNetName(keys[2]);
      gateDriverByNet.set(outNet, outNet);
    } else if (LOGIC_GATE_DRIVER_TYPES.has(comp.type) && keys.length > 0) {
      const outKey = keys[keys.length - 1];
      if (outKey) {
        const outNet = getNetName(outKey);
        gateDriverByNet.set(outNet, outNet);
      }
    } else if (comp.type === "MCU") {
      // MCU PWM output pins (indices 2 = D9, 3 = D10) can drive switch gates
      for (const outPinIdx of [2, 3]) {
        if (keys[outPinIdx]) {
          const outNet = getNetName(keys[outPinIdx]);
          gateDriverByNet.set(outNet, `${comp.id}.${outPinIdx === 2 ? "D9" : "D10"}`);
        }
      }
    }
  }

  // 6b. Build synced McuBlock[] from MCU components on Canvas + existing circuit.mcu metadata
  const existingMcuById = new Map<string, McuBlock>();
  for (const m of circuit.mcu ?? []) {
    existingMcuById.set(m.id, m);
  }
  const mcuList: McuBlock[] = [];
  const defaultPinNames = ["A0", "A1", "D9", "D10"];
  for (const comp of circuit.electrical) {
    if (comp.type !== "MCU") continue;
    const keys = compPinKeys.get(comp.id) ?? [];
    const existing = existingMcuById.get(comp.id);
    const pins: Record<string, string> = { ...(existing?.pins ?? {}) };
    keys.forEach((k, idx) => {
      const pinName = defaultPinNames[idx] ?? `P${idx}`;
      const net = getNetName(k);
      if (net) pins[pinName] = net;
    });
    const board = String(comp.params.Board ?? existing?.board ?? "arduino_uno")
      .toLowerCase()
      .includes("stm32")
      ? "stm32f103"
      : "arduino_uno";
    const fileParam =
      comp.params.File !== undefined ? String(comp.params.File).trim() : undefined;
    const firmware =
      existing && existing.firmware !== undefined
        ? existing.firmware
        : fileParam
        ? fileParam.includes("/") || fileParam.includes("\\")
          ? fileParam
          : `firmware/${fileParam}`
        : "firmware/buck_pid.cpp";
    const code = existing?.code ?? null;
    const tickHz =
      comp.params.TickHz !== undefined
        ? parseEngValue(comp.params.TickHz, 20000)
        : existing?.tick_hz;
    const vref =
      comp.params.Vref !== undefined
        ? parseEngValue(comp.params.Vref, board === "stm32f103" ? 3.3 : 5.0)
        : existing?.vref;

    mcuList.push({
      id: comp.id,
      board,
      firmware,
      code,
      pins,
      ...(tickHz !== undefined ? { tick_hz: tickHz } : {}),
      ...(vref !== undefined ? { vref } : {}),
    });
  }
  const finalMcu = mcuList.length > 0 ? mcuList : circuit.mcu ?? [];

  // 7. Build ControlBlockDef[] from Control components on Canvas (High-Impedance Sense on electrical nodes)
  const controls: ControlBlockDef[] = [];
  for (const comp of circuit.electrical) {
    if (!CONTROL_COMPONENT_TYPES.has(comp.type)) continue;
    // Open-loop PWMGate (no control input driver) is handled by schema.rs as fixed-duty gate, not ControlGraph
    if (comp.type === "PWMGate" && !closedLoopPwmIds.has(comp.id)) continue;

    const keys = compPinKeys.get(comp.id) ?? [];
    const nodes = keys.map((k) => getNetName(k));

    const blockType = comp.type === "PWMGate" ? "PWM" : comp.type;
    let inSignals: string[] = [];
    let outSignal = "";

    if (comp.type === "Constant" || comp.type === "SineSource") {
      inSignals = [];
      outSignal = nodes[0] ?? `${comp.id.toLowerCase()}_out`;
    } else if (comp.type === "PLL") {
      inSignals = [nodes[0] ?? "", nodes[1] ?? "", nodes[2] ?? ""].filter(Boolean);
      outSignal = nodes[3] ?? `${comp.id.toLowerCase()}_out`;
    } else if (comp.type === "ClarkePark") {
      inSignals = [nodes[0] ?? "", nodes[1] ?? "", nodes[2] ?? "", nodes[3] ?? ""].filter(Boolean);
      outSignal = nodes[4] ?? `${comp.id.toLowerCase()}_out`;
    } else if (comp.type === "InvPark") {
      inSignals = [nodes[0] ?? "", nodes[1] ?? "", nodes[2] ?? ""].filter(Boolean);
      outSignal = nodes[3] ?? `${comp.id.toLowerCase()}_out`;
    } else if (comp.type === "Encoder") {
      inSignals = nodes[0] ? [nodes[0]] : [];
      outSignal = nodes[1] ?? `${comp.id.toLowerCase()}_a`;
    } else if (comp.type === "SpeedTorqueSensor") {
      inSignals = nodes[0] ? [nodes[0]] : [];
      outSignal = nodes[1] ?? `${comp.id.toLowerCase()}_out`;
    } else if (comp.type === "Sum") {
      const signs = String(comp.params.signs ?? comp.params.Signs ?? "+-");
      inSignals = [
        applySumSign(nodes[0] ?? "", signs[0]),
        applySumSign(nodes[1] ?? "", signs[1]),
      ].filter(Boolean);
      outSignal = nodes[2] ?? `${comp.id.toLowerCase()}_out`;
    } else if (
      comp.type === "Comparator" ||
      comp.type === "CustomBlock" ||
      comp.type === "Add" ||
      comp.type === "Subtract" ||
      comp.type === "Multiply" ||
      comp.type === "Divide" ||
      comp.type === "MinMax" ||
      comp.type === "AndGate" ||
      comp.type === "OrGate" ||
      comp.type === "XorGate" ||
      comp.type === "NandGate" ||
      comp.type === "NorGate" ||
      comp.type === "XnorGate" ||
      comp.type === "Counter8Bit" ||
      comp.type === "SRLatch"
    ) {
      inSignals = [nodes[0] ?? "", nodes[1] ?? ""].filter(Boolean);
      outSignal = nodes[2] ?? `${comp.id.toLowerCase()}_out`;
    } else if (comp.type === "DFlipFlop" || comp.type === "Multiplexer") {
      inSignals = [nodes[0] ?? "", nodes[1] ?? "", nodes[2] ?? ""].filter(Boolean);
      outSignal = nodes[3] ?? `${comp.id.toLowerCase()}_out`;
    } else if (comp.type === "PWMGate") {
      inSignals = nodes[0] ? [nodes[0]] : [];
      outSignal = nodes[1] ?? `${comp.id.toLowerCase()}_out`;
    } else {
      // Gain, Integrator, Differentiator, PI, Limiter, Abs, Sqrt, LowPassFilter, NotGate, DeadTime
      inSignals = nodes[0] ? [nodes[0]] : [];
      outSignal = nodes[1] ?? `${comp.id.toLowerCase()}_out`;
    }

    const controlParams = { ...comp.params };
    if (comp.type === "Sum") {
      delete controlParams.signs;
      delete controlParams.Signs;
    }
    if (comp.type === "ClarkePark" && keys[5] && nodes[5]) {
      if ((rootConnections.get(uf.find(keys[5])) ?? 0) >= 2 || labelGroups.has(nodes[5])) {
        controlParams.out_q = nodes[5];
      }
    } else if (comp.type === "InvPark") {
      if (keys[4] && nodes[4] && ((rootConnections.get(uf.find(keys[4])) ?? 0) >= 2 || labelGroups.has(nodes[4]))) {
        controlParams.out_b = nodes[4];
      }
      if (keys[5] && nodes[5] && ((rootConnections.get(uf.find(keys[5])) ?? 0) >= 2 || labelGroups.has(nodes[5]))) {
        controlParams.out_c = nodes[5];
      }
    } else if (comp.type === "Encoder") {
      if (keys[2] && nodes[2] && ((rootConnections.get(uf.find(keys[2])) ?? 0) >= 2 || labelGroups.has(nodes[2]))) {
        controlParams.out_b = nodes[2];
      }
      if (keys[3] && nodes[3] && ((rootConnections.get(uf.find(keys[3])) ?? 0) >= 2 || labelGroups.has(nodes[3]))) {
        controlParams.out_z = nodes[3];
      }
    }

    controls.push({
      id: comp.id,
      type: blockType,
      in: inSignals,
      out: outSignal,
      params: controlParams,
    });
  }

  const finalControls =
    controls.length > 0 ? controls : Array.isArray(circuit.controls) ? circuit.controls : [];
  const controlOutputs = new Set(finalControls.map((c) => c.out));
  const mcuPinSignals = new Set<string>();
  for (const mcu of finalMcu) {
    for (const net of Object.values(mcu.pins ?? {})) {
      if (net) mcuPinSignals.add(net);
    }
  }

  // 8. Update electrical components (nodes + switch gate + optional trailing pin trimming)
  const OPTIONAL_LAST_PIN_MIN_LEN: Record<string, number> = {
    PMSM: 3,
    InductionMotor: 3,
    BLDC: 3,
    DCMotor: 2,
    Battery: 2,
    MechanicalLoad: 1,
  };

  const nextElectrical = circuit.electrical.map((comp) => {
    const keys = compPinKeys.get(comp.id) ?? [];
    let nodes = keys.map((k) => getNetName(k));

    // Omit unconnected optional trailing pin (e.g. motor `shaft`, Battery `soc_out`, MechanicalLoad `ext_torque`)
    const minRequired = OPTIONAL_LAST_PIN_MIN_LEN[comp.type];
    if (minRequired !== undefined && keys.length > minRequired) {
      const lastKey = keys[keys.length - 1];
      const isConnected = lastKey ? (rootConnections.get(uf.find(lastKey)) ?? 0) >= 2 : false;
      if (!isConnected) {
        nodes = nodes.slice(0, minRequired);
      }
    }

    if (comp.type === "MOSFET" || comp.type === "IGBT" || comp.type === "IdealSwitch") {
      const gateNet = nodes[2];
      const driver = gateNet ? gateDriverByNet.get(gateNet) : undefined;
      if (driver) {
        return { ...comp, nodes, gate: driver };
      }
      if (comp.gate && (controlOutputs.has(comp.gate) || mcuPinSignals.has(comp.gate))) {
        return { ...comp, nodes, gate: comp.gate };
      }
      // Preserve comp.gate on open-loop switches with embedded duty/Duty (BUG-05)
      if (comp.gate && (comp.params.duty !== undefined || comp.params.Duty !== undefined)) {
        return { ...comp, nodes, gate: comp.gate };
      }
      // Electrical High-Z Gate (#8 ก): preserve electrical node driving pin 2 (gate)
      const gateKey = keys[2];
      if (gateNet && gateKey) {
        const gateRoot = uf.find(gateKey);
        if (electricalRoots.has(gateRoot) && (rootConnections.get(gateRoot) ?? 0) >= 2) {
          return { ...comp, nodes, gate: gateNet };
        }
      }
      const { gate: _removed, ...rest } = comp;
      return { ...rest, nodes };
    }

    return { ...comp, nodes };
  });

  // 9. Update wire.node names while preserving geometry
  const nextWires = circuit.layout.wires.map((w) => {
    if (w.points.length === 0) return w;
    const [x0, y0] = w.points[0];
    return { ...w, node: getNetName(ptKey(x0, y0)) };
  });

  // 10. Build probes[] automatically from placed VoltageProbe, DiffVoltageProbe, and CurrentProbe
  const probes: string[] = [];
  const probeSet = new Set<string>();
  for (const comp of nextElectrical) {
    if (comp.type === "VoltageProbe") {
      const name = String(comp.params.Name ?? "").trim() || `V(${comp.nodes[0] ?? comp.id})`;
      if (!probeSet.has(name)) {
        probeSet.add(name);
        probes.push(name);
      }
    } else if (comp.type === "DiffVoltageProbe") {
      const pos = comp.nodes[0] ?? "0";
      const neg = comp.nodes[1] ?? "0";
      const name = String(comp.params.Name ?? "").trim() || `V(${pos},${neg})`;
      if (!probeSet.has(name)) {
        probeSet.add(name);
        probes.push(name);
      }
    } else if (comp.type === "CurrentProbe") {
      const name = String(comp.params.Name ?? "").trim() || comp.id;
      if (!probeSet.has(name)) {
        probeSet.add(name);
        probes.push(name);
      }
    }
  }

  const finalProbes =
    probes.length > 0 ? probes : Array.isArray(circuit.probes) ? circuit.probes : [];

  return {
    ...circuit,
    electrical: nextElectrical,
    controls: finalControls,
    mcu: finalMcu,
    layout: {
      ...circuit.layout,
      wires: nextWires,
    },
    probes: finalProbes,
  };
}

/**
 * Two-way sync between Canvas CircuitFile state and .esim.json Schema v0.2.
 * Runs domain-separated netlist extraction and preserves components, wires, and labels 100%.
 */
export function buildSyncedCircuitSchema(circuit: CircuitFile): CircuitFile {
  const extracted = extractConnectivityNetlist(circuit);
  const simCtrl = extracted.electrical.find((c) => c.type === "SimControl");
  const simulation = simCtrl
    ? {
        dt_max: parseEngValue(simCtrl.params.dt, extracted.simulation.dt_max),
        t_stop: parseEngValue(simCtrl.params.T_total, extracted.simulation.t_stop),
        solver: String(simCtrl.params.Solver ?? extracted.simulation.solver),
      }
    : { ...extracted.simulation };

  return {
    schema_version: extracted.schema_version === "1.0" ? "1.0" : "0.2",
    simulation,
    electrical: extracted.electrical,
    controls: extracted.controls,
    mcu: extracted.mcu,
    layout: {
      grid_size: extracted.layout.grid_size || 20,
      components: extracted.layout.components,
      wires: extracted.layout.wires,
      labels: extracted.layout.labels,
      ...(extracted.layout.annotations && extracted.layout.annotations.length > 0
        ? { annotations: extracted.layout.annotations }
        : {}),
    },
    probes: extracted.probes,
  };
}

export function serializeCircuitJson(circuit: CircuitFile, pretty = true): string {
  const synced = buildSyncedCircuitSchema(circuit);
  return pretty ? JSON.stringify(synced, null, 2) : JSON.stringify(synced);
}

export function deserializeCircuitJson(jsonText: string): CircuitFile {
  const parsed = JSON.parse(jsonText) as Partial<CircuitFile>;
  if (
    !parsed ||
    (parsed.schema_version !== "0.2" && parsed.schema_version !== "1.0") ||
    !Array.isArray(parsed.electrical)
  ) {
    throw new Error("Invalid .esim.json file (expected schema_version 1.0 or 0.2)");
  }

  const rawCircuit: CircuitFile = {
    schema_version: parsed.schema_version,
    simulation: parsed.simulation ?? { dt_max: 1e-6, t_stop: 0.01, solver: "tr_bdf2" },
    electrical: parsed.electrical,
    controls: Array.isArray(parsed.controls) ? (parsed.controls as ControlBlockDef[]) : [],
    mcu: Array.isArray(parsed.mcu) ? parsed.mcu : [],
    layout: {
      grid_size: parsed.layout?.grid_size ?? 20,
      components: parsed.layout?.components ?? {},
      wires: Array.isArray(parsed.layout?.wires) ? parsed.layout.wires : [],
      labels: Array.isArray(parsed.layout?.labels) ? parsed.layout.labels : [],
      ...(Array.isArray(parsed.layout?.annotations) ? { annotations: parsed.layout.annotations } : {}),
    },
    probes: Array.isArray(parsed.probes) ? parsed.probes : [],
  };

  return autoLayoutMissingElements(rawCircuit);
}
