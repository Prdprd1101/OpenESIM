import { BUILT_IN_LIBRARY_PARTS } from "../library/default_parts";
import { parseEngValue, type CircuitFile } from "../types/schema";
import type {
  EngineCapabilities,
  EngineClient,
  FftSpectrum,
  LibraryPart,
  LintDiagnostic,
  OpenedResultInfo,
  SerialLogEntry,
  SignalMetrics,
  ThermalSummary,
  WaveformBinaryChunk,
  WaveformQuery,
} from "./engine_client";

interface PreviewRunData {
  time: Float64Array;
  signals: Record<string, Float32Array>;
  serialLogs: SerialLogEntry[];
  thermalSummary: ThermalSummary | null;
}

const POWER_TWO_TERMINAL_TYPES = new Set([
  "DCSource",
  "ACSource",
  "DCCurrentSource",
  "PulseVoltageSource",
  "SquareVoltageSource",
  "SawtoothVoltageSource",
  "MultiStepVoltageSource",
  "VoltageNoiseSource",
  "CurrentNoiseSource",
  "Resistor",
  "Inductor",
  "Capacitor",
  "IdealDiode",
  "ZenerDiode",
  "MOSFET",
  "IGBT",
  "IdealSwitch",
  "Thyristor",
  "TRIAC",
  "BJT",
  "OpAmp",
  "VoltageRegulator",
  "Relay",
  "Optocoupler",
  "DCMotor",
  "Battery",
  "PVPanel",
]);

function parseStrictEngNumber(raw: unknown): number | null {
  if (raw === undefined || raw === null) return null;
  if (typeof raw === "number") return Number.isFinite(raw) ? raw : null;
  if (typeof raw !== "string") return null;
  const s = raw.trim();
  if (!s) return null;
  const m = s.match(/^([+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)\s*([pnuµmkMG]?)$/);
  if (!m) return null;
  const val = parseFloat(m[1]);
  if (!Number.isFinite(val)) return null;
  const multMap: Record<string, number> = {
    p: 1e-12,
    n: 1e-9,
    u: 1e-6,
    "µ": 1e-6,
    m: 1e-3,
    k: 1e3,
    M: 1e6,
    G: 1e9,
  };
  return val * (multMap[m[2]] ?? 1);
}

/**
 * Standalone UI Preview Adapter (for Web/Browser preview without Tauri Rust Core).
 * Strictly honors the Binary Data Contract (Float64Array + Float32Array) and mirrors
 * Phase 1.1 esim-core behavior (duty=0 without PWMGate, probe filtering, floating-node & timestep linting).
 */
export class PreviewEngineAdapter implements EngineClient {
  private runs = new Map<string, PreviewRunData>();
  private runSeq = 1;

  async getCapabilities(): Promise<EngineCapabilities> {
    return {
      platform: "web",
      localCppCompiler: false,
      supportsParquet: false,
      supportsNativeDialog: false,
      maxThreads: 1,
    };
  }

  async lintCircuit(
    circuitJson: string,
    _baseDir?: string,
  ): Promise<{ valid: boolean; diagnostics: LintDiagnostic[] }> {
    const circuit = JSON.parse(circuitJson) as CircuitFile;
    const diagnostics: LintDiagnostic[] = [];

    // 1. Ground check
    const hasGround = circuit.electrical.some((c) => c.type === "Ground");
    if (!hasGround) {
      diagnostics.push({
        code: "NO_GROUND",
        severity: "error",
        message: "No Ground (GND) reference node found! Place a GND symbol before running.",
        targetType: "global",
      });
    }

    // 2. Ideal CurrentProbe aliasing (0-ohm ammeter merges its 2 pins)
    const nodeAlias = new Map<string, string>();
    for (const comp of circuit.electrical) {
      if (comp.type === "CurrentProbe" && comp.nodes.length >= 2) {
        nodeAlias.set(comp.nodes[0], comp.nodes[1]);
      }
    }
    const resolveNode = (n: string): string => {
      let cur = n;
      const seen = new Set<string>();
      while (nodeAlias.has(cur) && !seen.has(cur)) {
        seen.add(cur);
        cur = nodeAlias.get(cur)!;
      }
      return cur;
    };

    // 3. Floating node check on power terminals (include switch gate pin when connected electrically — #8 ก)
    const netTerminals = new Map<string, string[]>();
    for (const comp of circuit.electrical) {
      if (!POWER_TWO_TERMINAL_TYPES.has(comp.type)) continue;
      const isSwitch = comp.type === "MOSFET" || comp.type === "IGBT" || comp.type === "IdealSwitch";
      const powerPins = isSwitch && comp.nodes[2] ? comp.nodes.slice(0, 3) : comp.nodes.slice(0, 2);
      for (let pIdx = 0; pIdx < powerPins.length; pIdx++) {
        const rawNet = powerPins[pIdx];
        if (!rawNet) continue;
        const net = resolveNode(rawNet);
        if (net.toLowerCase() === "gnd") continue;
        // For switch gate pin (index 2), only count as electrical connection if another power element shares it
        if (isSwitch && pIdx === 2) {
          const list = netTerminals.get(net) ?? [];
          if (list.length > 0) {
            list.push(comp.id);
            netTerminals.set(net, list);
          }
          continue;
        }
        const list = netTerminals.get(net) ?? [];
        list.push(comp.id);
        netTerminals.set(net, list);
      }
    }
    // Second pass: allow switch gate pins (index 2) to satisfy floating check for gate resistors/sources
    for (const comp of circuit.electrical) {
      if (comp.type !== "MOSFET" && comp.type !== "IGBT" && comp.type !== "IdealSwitch") continue;
      const rawGate = comp.nodes[2];
      if (!rawGate) continue;
      const net = resolveNode(rawGate);
      const list = netTerminals.get(net);
      if (list && !list.includes(comp.id)) {
        list.push(comp.id);
      }
    }
    for (const [net, compIds] of netTerminals.entries()) {
      if (compIds.length === 1) {
        diagnostics.push({
          code: "FLOATING_NODE",
          severity: "error",
          message: `Floating node "${net}" on ${compIds[0]} (only 1 terminal connected — check for missing component or broken wire).`,
          targetType: "component",
          targetId: compIds[0],
          node: net,
        });
      }
    }

    // 4. Component parameter validation (strict empty/NaN/non-positive checks — BUG-06)
    const checkPositiveParam = (
      compId: string,
      label: string,
      raw: unknown,
    ) => {
      if (raw === undefined) return;
      const parsed = parseStrictEngNumber(raw);
      if (parsed === null) {
        diagnostics.push({
          code: "INVALID_PARAM",
          severity: "error",
          message: `${compId}: ${label} must be a valid numeric value (got "${String(raw)}").`,
          targetType: "component",
          targetId: compId,
        });
      } else if (parsed <= 0) {
        diagnostics.push({
          code: "INVALID_PARAM",
          severity: "error",
          message: `${compId}: ${label} must be > 0.`,
          targetType: "component",
          targetId: compId,
        });
      }
    };

    const checkNumericParam = (
      compId: string,
      label: string,
      raw: unknown,
    ) => {
      if (raw === undefined) return;
      if (parseStrictEngNumber(raw) === null) {
        diagnostics.push({
          code: "INVALID_PARAM",
          severity: "error",
          message: `${compId}: ${label} must be a valid numeric value (got "${String(raw)}").`,
          targetType: "component",
          targetId: compId,
        });
      }
    };

    for (const comp of circuit.electrical) {
      if (comp.type === "Resistor") {
        checkPositiveParam(comp.id, "Resistance R", comp.params.R ?? comp.params.r);
      } else if (comp.type === "Inductor") {
        checkPositiveParam(comp.id, "Inductance L", comp.params.L ?? comp.params.l);
      } else if (comp.type === "Capacitor") {
        checkPositiveParam(comp.id, "Capacitance C", comp.params.C ?? comp.params.c);
      } else if (comp.type === "DCSource") {
        checkNumericParam(comp.id, "Voltage V", comp.params.V ?? comp.params.v);
      } else if (comp.type === "ACSource") {
        checkNumericParam(
          comp.id,
          "Vpk",
          comp.params.Vpk ??
            comp.params.vpk ??
            comp.params.v_pk ??
            comp.params.v_amp ??
            comp.params.amp ??
            comp.params.v_peak ??
            comp.params.v ??
            comp.params.v_rms,
        );
        checkPositiveParam(comp.id, "Freq", comp.params.Freq ?? comp.params.freq);
      } else if (comp.type === "PulseVoltageSource") {
        checkNumericParam(comp.id, "v_low", comp.params.v_low);
        checkNumericParam(comp.id, "v_high", comp.params.v_high);
        checkPositiveParam(comp.id, "freq", comp.params.freq ?? comp.params.Freq);
        checkNumericParam(comp.id, "duty", comp.params.duty ?? comp.params.Duty);
      } else if (comp.type === "SineSource") {
        checkNumericParam(comp.id, "amp", comp.params.amp ?? comp.params.v_amp);
        checkPositiveParam(comp.id, "freq", comp.params.freq ?? comp.params.Freq);
        checkNumericParam(comp.id, "phase_deg", comp.params.phase_deg ?? comp.params.phase);
      } else if (comp.type === "PWMGate") {
        checkPositiveParam(comp.id, "freq", comp.params.freq ?? comp.params.Freq);
        checkNumericParam(comp.id, "duty", comp.params.duty ?? comp.params.Duty);
      } else if (comp.type === "SimControl") {
        checkPositiveParam(comp.id, "dt", comp.params.dt);
        checkPositiveParam(comp.id, "T_total", comp.params.T_total);
      } else if (comp.type === "MOSFET" || comp.type === "IGBT" || comp.type === "IdealSwitch") {
        const hasGate = Boolean(comp.gate && comp.gate.trim().length > 0);
        const dutyVal = parseStrictEngNumber(comp.params.duty ?? comp.params.Duty);
        if (!hasGate && (dutyVal === null || dutyVal <= 0)) {
          diagnostics.push({
            code: "UNDRIVEN_SWITCH_GATE",
            severity: "warning",
            message: `${comp.id}: Switch has no gate driver connected and no embedded duty > 0.`,
            targetType: "component",
            targetId: comp.id,
          });
        }
      }
    }

    // 4b. Duplicate Probe Name check (Phase 4.1)
    const seenProbeNames = new Map<string, string>();
    for (const comp of circuit.electrical) {
      if (
        comp.type === "VoltageProbe" ||
        comp.type === "CurrentProbe" ||
        comp.type === "DiffVoltageProbe"
      ) {
        const pName = String(comp.params.Name ?? "").trim();
        if (!pName) continue;
        const prevId = seenProbeNames.get(pName);
        if (prevId) {
          diagnostics.push({
            code: "DUPLICATE_PROBE_NAME",
            severity: "error",
            message: `Duplicate probe name "${pName}" on ${comp.id} (already used by ${prevId}).`,
            targetType: "component",
            targetId: comp.id,
          });
        } else {
          seenProbeNames.set(pName, comp.id);
        }
      }
    }

    // 4c. Floating Voltage / DiffVoltage Probe check (Phase 4.2)
    const validProbeNets = new Set<string>(["gnd", "0"]);
    for (const net of netTerminals.keys()) {
      validProbeNets.add(net);
    }
    const NON_POWER_NON_CONTROL = new Set([
      "VoltageProbe",
      "DiffVoltageProbe",
      "CurrentProbe",
      "Ground",
      "NetLabel",
      "SimControl",
      "Text",
    ]);
    for (const comp of circuit.electrical) {
      if (NON_POWER_NON_CONTROL.has(comp.type)) continue;
      for (const rawNode of comp.nodes) {
        if (!rawNode) continue;
        validProbeNets.add(resolveNode(rawNode));
      }
    }
    for (const ctrl of circuit.controls ?? []) {
      if (ctrl.out) {
        validProbeNets.add(resolveNode(ctrl.out));
      }
    }
    for (const comp of circuit.electrical) {
      if (comp.type === "DiffVoltageProbe") {
        const pinLabels = ["+", "-"] as const;
        for (let pIdx = 0; pIdx < 2; pIdx++) {
          const rawNode = comp.nodes[pIdx]?.trim() ?? "";
          const resolved = rawNode ? resolveNode(rawNode) : "";
          const lower = resolved.toLowerCase();
          if (!resolved || (!validProbeNets.has(resolved) && lower !== "gnd" && lower !== "0")) {
            diagnostics.push({
              code: "FLOATING_PROBE",
              severity: "error",
              message: `Floating probe ${comp.id} (pin "${pinLabels[pIdx]}"${resolved ? ` on "${resolved}"` : ""}) is not connected to any electrical or control node.`,
              targetType: "component",
              targetId: comp.id,
              node: resolved || undefined,
            });
          }
        }
      } else if (comp.type === "VoltageProbe") {
        const rawNode = comp.nodes[0]?.trim() ?? "";
        const resolved = rawNode ? resolveNode(rawNode) : "";
        const lower = resolved.toLowerCase();
        if (!resolved || (!validProbeNets.has(resolved) && lower !== "gnd" && lower !== "0")) {
          diagnostics.push({
            code: "FLOATING_PROBE",
            severity: "error",
            message: `Floating probe ${comp.id}${resolved ? ` on "${resolved}"` : ""} is not connected to any electrical or control node.`,
            targetType: "component",
            targetId: comp.id,
            node: resolved || undefined,
          });
        }
      }
    }

    // 5. Time-Step Guard (dt_max, t_stop vs switching frequency)
    const simCtrl = circuit.electrical.find((c) => c.type === "SimControl");
    const dt = circuit.simulation.dt_max;
    const tStop = circuit.simulation.t_stop;

    let maxFsw = 0;
    for (const comp of circuit.electrical) {
      if (comp.type === "PWMGate") {
        const f = parseEngValue(comp.params.Freq ?? comp.params.freq, 0);
        if (f > maxFsw) maxFsw = f;
      } else if (
        (comp.type === "MOSFET" || comp.type === "IGBT" || comp.type === "IdealSwitch") &&
        comp.gate
      ) {
        const f = parseEngValue(comp.params.freq ?? comp.params.Freq, 0);
        if (f > maxFsw) maxFsw = f;
      }
    }

    if (dt <= 0 || tStop <= 0) {
      diagnostics.push({
        code: "INVALID_PARAM",
        severity: "error",
        message: "Simulation dt_max and t_stop must both be > 0.",
        targetType: simCtrl ? "component" : "global",
        targetId: simCtrl?.id,
      });
    } else {
      if (dt < 1e-9) {
        diagnostics.push({
          code: "TIMESTEP_TOO_FINE",
          severity: "error",
          message: `Time step dt (${dt.toExponential(2)}s) is smaller than minimum 1ns.`,
          targetType: simCtrl ? "component" : "global",
          targetId: simCtrl?.id,
        });
      }
      if (maxFsw > 0 && dt > 1 / (20 * maxFsw)) {
        const recUs = (1 / (20 * maxFsw)) * 1e6;
        diagnostics.push({
          code: "TIMESTEP_TOO_COARSE",
          severity: "error",
          message: `Time step dt (${(dt * 1e6).toFixed(2)}us) is too coarse for ${(maxFsw / 1e3).toFixed(1)}kHz switching. Recommended: dt <= ${recUs.toFixed(2)}us (1/(20*fsw)).`,
          targetType: simCtrl ? "component" : "global",
          targetId: simCtrl?.id,
        });
      }
      const totalSteps = tStop / dt;
      if (totalSteps > 5_000_000) {
        diagnostics.push({
          code: "TOO_MANY_STEPS",
          severity: "error",
          message: `Simulation requires ${Math.round(totalSteps).toLocaleString()} steps (limit: 5,000,000). Increase dt or reduce T_total.`,
          targetType: simCtrl ? "component" : "global",
          targetId: simCtrl?.id,
        });
      } else if (totalSteps > 1_000_000) {
        diagnostics.push({
          code: "TOO_MANY_STEPS",
          severity: "warning",
          message: `Simulation requires ${Math.round(totalSteps).toLocaleString()} steps and may take longer than usual.`,
          targetType: simCtrl ? "component" : "global",
          targetId: simCtrl?.id,
        });
      }
    }

    return {
      valid: diagnostics.filter((d) => d.severity === "error").length === 0,
      diagnostics,
    };
  }

  async runSimulation(
    circuitJson: string,
    _baseDir?: string,
    requestedRunId?: string,
  ): Promise<{ runId: string; signals: string[]; warnings?: string[] }> {
    const circuit = JSON.parse(circuitJson) as CircuitFile;
    const runId =
      requestedRunId && requestedRunId.trim().length > 0
        ? requestedRunId.trim()
        : `preview-${this.runSeq++}`;

    const findParam = (type: string, keys: string[], fallback: number): number => {
      const comp = circuit.electrical.find((c) => c.type === type);
      if (!comp) return fallback;
      for (const k of keys) {
        if (comp.params[k] !== undefined) {
          return parseEngValue(comp.params[k], fallback);
        }
      }
      return fallback;
    };

    const Vin = findParam("DCSource", ["V", "v"], 24);
    const L = Math.max(1e-7, findParam("Inductor", ["L", "l"], 100e-6));
    const C = Math.max(1e-8, findParam("Capacitor", ["C", "c"], 470e-6));
    const R = Math.max(0.1, findParam("Resistor", ["R", "r"], 10));
    const tTotal = Math.max(
      1e-4,
      findParam("SimControl", ["T_total"], circuit.simulation.t_stop || 0.01),
    );

    // Phase 1.1 / 4.2: Default switch duty = 0.0 unless a PWMGate is actually connected via comp.gate
    const mainSwitch = circuit.electrical.find(
      (c) => c.type === "MOSFET" || c.type === "IGBT" || c.type === "IdealSwitch",
    );
    const linkedPwm = mainSwitch?.gate
      ? circuit.electrical.find(
          (c) =>
            c.type === "PWMGate" &&
            (c.id === mainSwitch.gate || c.nodes[1] === mainSwitch.gate),
        )
      : undefined;

    const linkedPulse = circuit.electrical.find((c) => c.type === "PulseVoltageSource");

    let fsw = 20_000;
    let duty = 0.0;
    if (linkedPwm) {
      fsw = Math.max(100, parseEngValue(linkedPwm.params.Freq ?? linkedPwm.params.freq, 20_000));
      const explicitDuty = linkedPwm.params.Duty ?? linkedPwm.params.duty;
      if (explicitDuty !== undefined) {
        duty = Math.max(0, Math.min(1, parseEngValue(explicitDuty, 0.5)));
      } else {
        const pwmInNet = linkedPwm.nodes[0];
        const constDriver = pwmInNet
          ? circuit.electrical.find(
              (c) => c.type === "Constant" && c.nodes[0] === pwmInNet,
            )
          : undefined;
        const ctrlConst = !constDriver && pwmInNet
          ? (circuit.controls ?? []).find(
              (c) => c.type === "Constant" && c.out === pwmInNet,
            )
          : undefined;
        const rawConstVal = constDriver?.params.value ?? ctrlConst?.params.value;
        const cMin = parseEngValue(linkedPwm.params.carrier_min, 0);
        const cMax = parseEngValue(linkedPwm.params.carrier_max, 1);
        const span = Math.max(1e-9, cMax - cMin);
        const refVal = rawConstVal !== undefined ? parseEngValue(rawConstVal, 0.5) : 0.5;
        duty = Math.max(0, Math.min(1, (refVal - cMin) / span));
      }
    } else if (linkedPulse) {
      fsw = Math.max(100, parseEngValue(linkedPulse.params.freq ?? linkedPulse.params.Freq, 20_000));
      duty = Math.max(0, Math.min(1, parseEngValue(linkedPulse.params.duty ?? linkedPulse.params.Duty, 0.5)));
    } else if (
      mainSwitch &&
      (mainSwitch.gate || mainSwitch.params.duty !== undefined || mainSwitch.params.Duty !== undefined)
    ) {
      // Open-loop switch with embedded duty/freq (BUG-05)
      fsw = Math.max(100, parseEngValue(mainSwitch.params.freq ?? mainSwitch.params.Freq, 20_000));
      duty = Math.max(0, Math.min(1, parseEngValue(mainSwitch.params.duty ?? mainSwitch.params.Duty, 0.0)));
    }

    const N = 1200;
    const time = new Float64Array(N);
    const vout = new Float32Array(N);
    const iL = new Float32Array(N);
    const vgate = new Float32Array(N);
    const vinArr = new Float32Array(N);
    const vsw = new Float32Array(N);
    const vzero = new Float32Array(N);

    const Vss = Vin * duty;
    const Iss = Vss / R;
    const alpha = 1 / (2 * R * C);
    const w0 = 1 / Math.sqrt(L * C);
    const wd = Math.sqrt(Math.max(1e-6, w0 * w0 - alpha * alpha));
    const dIpp = duty > 0 && duty < 1 ? ((Vin - Vss) * duty) / (L * fsw) : 0;
    const dVpp = dIpp / (8 * fsw * C);

    for (let i = 0; i < N; i++) {
      const t = (i / (N - 1)) * tTotal;
      time[i] = t;
      vinArr[i] = Vin;

      if (duty <= 0) {
        vout[i] = 0;
        iL[i] = 0;
        vgate[i] = 0;
        vsw[i] = 0;
        continue;
      }

      const env = 1 - Math.exp(-alpha * t) * (Math.cos(wd * t) + (alpha / wd) * Math.sin(wd * t));
      const phase = (t * fsw) % 1;
      const tri =
        duty > 0 && duty < 1
          ? phase < duty
            ? (phase / duty) * 2 - 1
            : ((1 - phase) / (1 - duty)) * 2 - 1
          : 0;
      const gate = phase < duty ? 10 : 0;

      vout[i] = Math.max(0, Vss * env + dVpp * 0.5 * tri * Math.min(1, t / (tTotal * 0.1)));
      iL[i] = Math.max(
        0,
        Iss * env + (Vss / (w0 * L)) * Math.exp(-alpha * t) * Math.sin(wd * t) + dIpp * 0.5 * tri,
      );
      vgate[i] = gate;
      vsw[i] = phase < duty ? Vin : 0;
    }

    const resolveNodeTrace = (rawNode: string): Float32Array => {
      const lower = rawNode.trim().toLowerCase();
      if (!lower || lower === "0" || lower === "gnd") return vzero;
      if (lower === "vin" || lower === "vdc" || lower === "v_in") return vinArr;
      if (lower === "sw" || lower === "va" || lower === "vsw") return vsw;
      if (lower.includes("gate") || lower.includes("pwm")) return vgate;
      return vout;
    };

    // Synthesize balanced 3-phase motor preview traces when PMSM / IM / BLDC is present
    const hasMotor = circuit.electrical.some(
      (c) => c.type === "PMSM" || c.type === "InductionMotor" || c.type === "BLDC",
    );
    const motorPhaseA = new Float32Array(N);
    const motorPhaseB = new Float32Array(N);
    const motorPhaseC = new Float32Array(N);
    const motorRpm = new Float32Array(N);
    if (hasMotor) {
      const fElec = 50;
      for (let i = 0; i < N; i++) {
        const t = time[i];
        const ramp = Math.min(1, t / Math.max(1e-4, tTotal * 0.25));
        const w = 2 * Math.PI * fElec * t;
        motorPhaseA[i] = 8 * ramp * Math.sin(w);
        motorPhaseB[i] = 8 * ramp * Math.sin(w - (2 * Math.PI) / 3);
        motorPhaseC[i] = 8 * ramp * Math.sin(w + (2 * Math.PI) / 3);
        motorRpm[i] = 1500 * ramp;
      }
    }

    // Filter signals strictly by placed probes (including DiffVoltageProbe: V(pos) - V(neg))
    const probeSignals: Record<string, Float32Array> = {};
    for (const comp of circuit.electrical) {
      if (comp.type === "DiffVoltageProbe" && comp.nodes.length >= 2) {
        const posName = comp.nodes[0] ?? "0";
        const negName = comp.nodes[1] ?? "0";
        const displayName =
          String(comp.params.Name ?? "").trim() || `V(${posName},${negName})`;
        const posArr = resolveNodeTrace(posName);
        const negArr = resolveNodeTrace(negName);
        const diff = new Float32Array(N);
        for (let i = 0; i < N; i++) {
          diff[i] = posArr[i] - negArr[i];
        }
        probeSignals[displayName] = diff;
      }
    }

    const requestedProbes = circuit.probes ?? [];
    for (const p of requestedProbes) {
      if (probeSignals[p]) continue;
      const diffMatch = p.trim().match(/^[Vv]\(\s*([^,)]+)\s*,\s*([^)]+)\s*\)$/);
      if (diffMatch) {
        const posArr = resolveNodeTrace(diffMatch[1]);
        const negArr = resolveNodeTrace(diffMatch[2]);
        const diff = new Float32Array(N);
        for (let i = 0; i < N; i++) {
          diff[i] = posArr[i] - negArr[i];
        }
        probeSignals[p] = diff;
        continue;
      }
      const lower = p.toLowerCase();
      if (hasMotor && lower.endsWith(".ia")) {
        probeSignals[p] = motorPhaseA;
      } else if (hasMotor && lower.endsWith(".ib")) {
        probeSignals[p] = motorPhaseB;
      } else if (hasMotor && lower.endsWith(".ic")) {
        probeSignals[p] = motorPhaseC;
      } else if (hasMotor && lower.endsWith(".rpm")) {
        probeSignals[p] = motorRpm;
      } else if (lower.includes("gate") || lower.includes("pwm")) {
        probeSignals[p] = vgate;
      } else if (lower.startsWith("i(") || lower.endsWith(".i")) {
        probeSignals[p] = iL;
      } else if (hasMotor && (lower === "v(va)" || lower === "va")) {
        probeSignals[p] = motorPhaseA;
      } else if (hasMotor && (lower === "v(vb)" || lower === "vb")) {
        probeSignals[p] = motorPhaseB;
      } else if (hasMotor && (lower === "v(vc)" || lower === "vc")) {
        probeSignals[p] = motorPhaseC;
      } else {
        probeSignals[p] = vout;
      }
    }

    const serialLogs: SerialLogEntry[] = [
      {
        timeSec: 0,
        mcuId: circuit.mcu?.[0]?.id ?? "mcu1",
        bus: "UART",
        text: `SIL Ready (dt=${circuit.simulation.dt_max.toExponential(1)}s, solver=${circuit.simulation.solver})`,
      },
      {
        timeSec: tTotal * 0.25,
        mcuId: circuit.mcu?.[0]?.id ?? "mcu1",
        bus: "UART",
        text: `Vout=${(vout[Math.floor(N * 0.25)] ?? 0).toFixed(2)}V  I(L1)=${(iL[Math.floor(N * 0.25)] ?? 0).toFixed(2)}A  Duty=${duty.toFixed(2)}`,
      },
      {
        timeSec: tTotal * 0.55,
        mcuId: circuit.mcu?.[0]?.id ?? "mcu1",
        bus: "SPI",
        text: `TX 0x02 ${(Math.round(duty * 255) & 0xff).toString(16).padStart(2, "0").toUpperCase()}`,
      },
      {
        timeSec: tTotal * 0.85,
        mcuId: circuit.mcu?.[0]?.id ?? "mcu1",
        bus: "UART",
        text: `Vout=${(vout[Math.floor(N * 0.85)] ?? 0).toFixed(2)}V  I(L1)=${(iL[Math.floor(N * 0.85)] ?? 0).toFixed(2)}A  Steady-state`,
      },
    ];

    // Phase 5: Estimate Thermal & Switching Loss Summary for Fallback Preview
    const devices: ThermalSummary["devices"] = [];
    let totalLossW = 0;
    const iRmsEst = Math.max(0, Iss);
    for (const comp of circuit.electrical) {
      if (comp.type === "MOSFET" || comp.type === "IGBT" || comp.type === "IdealSwitch") {
        const rOn = Math.max(1e-4, parseEngValue(comp.params.Ron ?? comp.params.r_on, 0.04));
        const pCondW = iRmsEst * iRmsEst * rOn * Math.max(0.05, duty);
        const eTotalJ = 0.2e-3 * (Vin / 50) * (Math.max(0.1, iRmsEst) / 10);
        const pSwW = duty > 0 ? fsw * eTotalJ : 0;
        const pTotalW = pCondW + pSwW;
        const tAmbientC = 25;
        const rThTotal = 12.0;
        const tJunctionC = tAmbientC + pTotalW * rThTotal;
        const tJMaxC = 175;
        totalLossW += pTotalW;
        devices.push({
          id: comp.id,
          compType: comp.type,
          partId: comp.part_id,
          pCondW,
          pSwW,
          pTotalW,
          tAmbientC,
          tJunctionC,
          tJMaxC,
          overTemp: tJunctionC > tJMaxC,
        });
      } else if (comp.type === "IdealDiode") {
        const vf = Math.max(0, parseEngValue(comp.params.Vf ?? comp.params.v_f, 0.7));
        const rOn = Math.max(1e-4, parseEngValue(comp.params.Ron ?? comp.params.r_on, 0.01));
        const offDuty = Math.max(0.05, 1 - duty);
        const pCondW = vf * iRmsEst * offDuty + iRmsEst * iRmsEst * rOn * offDuty;
        const pSwW = duty > 0 ? fsw * 0.02e-3 * (Vin / 50) * (Math.max(0.1, iRmsEst) / 10) : 0;
        const pTotalW = pCondW + pSwW;
        const tAmbientC = 25;
        const tJunctionC = tAmbientC + pTotalW * 15.0;
        const tJMaxC = 150;
        totalLossW += pTotalW;
        devices.push({
          id: comp.id,
          compType: comp.type,
          partId: comp.part_id,
          pCondW,
          pSwW,
          pTotalW,
          tAmbientC,
          tJunctionC,
          tJMaxC,
          overTemp: tJunctionC > tJMaxC,
        });
      }
    }
    const pOutW = duty > 0 ? (Vss * Vss) / R : 0;
    const pInW = pOutW + totalLossW;
    const efficiencyPct = pInW > 1e-6 ? Math.max(0, Math.min(100, (pOutW / pInW) * 100)) : 0;
    const thermalSummary: ThermalSummary = {
      totalLossW,
      pInW,
      pOutW,
      efficiencyPct,
      devices,
    };

    const signalNames = Object.keys(probeSignals);
    this.runs.set(runId, {
      time,
      signals: probeSignals,
      serialLogs,
      thermalSummary,
    });

    return { runId, signals: signalNames, warnings: [] };
  }

  async getSerialLogs(runId: string): Promise<SerialLogEntry[]> {
    return this.runs.get(runId)?.serialLogs ?? [];
  }

  async getThermalSummary(runId: string): Promise<ThermalSummary | null> {
    return this.runs.get(runId)?.thermalSummary ?? null;
  }

  async createFirmwareFile(relPath: string, _board: string, _baseDir?: string): Promise<string> {
    throw new Error(
      `Cannot create external firmware file "${relPath}" in Web Preview mode. Use Desktop App.`,
    );
  }

  async openInVscode(filePath: string, _baseDir?: string): Promise<void> {
    throw new Error(
      `Cannot launch VS Code for "${filePath}" in Web Preview mode. Use Desktop App.`,
    );
  }

  async stopSimulation(_runId: string): Promise<void> {}

  async getWaveformChunk(query: WaveformQuery): Promise<WaveformBinaryChunk> {
    const run = this.runs.get(query.runId);
    if (!run || !run.signals[query.signal]) {
      return {
        signal: query.signal,
        mode: query.mode,
        pointCount: 0,
        time: new Float64Array(0),
        values: new Float32Array(0),
      };
    }

    const srcTime = run.time;
    const srcVal = run.signals[query.signal];
    let startIdx = 0;
    while (startIdx < srcTime.length && srcTime[startIdx] < query.tStart) startIdx++;
    let endIdx = srcTime.length - 1;
    while (endIdx > startIdx && srcTime[endIdx] > query.tEnd) endIdx--;

    const span = Math.max(0, endIdx - startIdx + 1);
    if (span === 0) {
      return {
        signal: query.signal,
        mode: query.mode,
        pointCount: 0,
        time: new Float64Array(0),
        values: new Float32Array(0),
      };
    }

    const buckets = Math.max(16, Math.floor(query.pixelWidth || 800));
    if (query.mode === "minmax" && span > buckets * 2) {
      const time = new Float64Array(buckets);
      const values = new Float32Array(buckets * 2);
      for (let b = 0; b < buckets; b++) {
        const bStart = startIdx + Math.floor((b * span) / buckets);
        const bEnd = Math.min(endIdx, startIdx + Math.floor(((b + 1) * span) / buckets) - 1);
        let mn = Infinity;
        let mx = -Infinity;
        for (let i = bStart; i <= Math.max(bStart, bEnd); i++) {
          const v = srcVal[i];
          if (v < mn) mn = v;
          if (v > mx) mx = v;
        }
        const mid = Math.floor((bStart + Math.max(bStart, bEnd)) / 2);
        time[b] = srcTime[mid];
        values[b * 2] = mn;
        values[b * 2 + 1] = mx;
      }
      return {
        signal: query.signal,
        mode: "minmax",
        pointCount: buckets,
        time,
        values,
      };
    }

    const time = new Float64Array(span);
    const values = new Float32Array(span);
    for (let k = 0; k < span; k++) {
      time[k] = srcTime[startIdx + k];
      values[k] = srcVal[startIdx + k];
    }

    return {
      signal: query.signal,
      mode: "raw",
      pointCount: span,
      time,
      values,
    };
  }

  async getMetrics(runId: string, signal: string, tStart?: number, tEnd?: number): Promise<SignalMetrics> {
    const run = this.runs.get(runId);
    if (!run || !run.signals[signal]) {
      return { avg: 0, rms: 0, min: 0, max: 0, ripplePp: 0, overshootPct: 0 };
    }

    const srcTime = run.time;
    const srcVal = run.signals[signal];
    const start = tStart ?? srcTime[Math.floor(srcTime.length * 0.5)] ?? 0;
    const end = tEnd ?? srcTime[srcTime.length - 1] ?? 1;

    let sum = 0;
    let sumSq = 0;
    let min = Infinity;
    let max = -Infinity;
    let tMin = start;
    let tMax = start;
    let globalMax = -Infinity;
    let n = 0;

    for (let i = 0; i < srcTime.length; i++) {
      const v = srcVal[i];
      if (v > globalMax) globalMax = v;
      if (srcTime[i] >= start && srcTime[i] <= end) {
        sum += v;
        sumSq += v * v;
        if (v < min) {
          min = v;
          tMin = srcTime[i];
        }
        if (v > max) {
          max = v;
          tMax = srcTime[i];
        }
        n++;
      }
    }

    if (n === 0) return { avg: 0, rms: 0, min: 0, max: 0, ripplePp: 0, tMin: start, tMax: start, overshootPct: 0 };

    const avg = sum / n;
    const rms = Math.sqrt(sumSq / n);
    // Return undefined/null overshoot on AC signals where |avg| < 0.05 * rms (BUG-08)
    const overshootPct =
      Math.abs(avg) < 0.05 * rms || avg <= 0.01
        ? undefined
        : Math.max(0, ((globalMax - avg) / avg) * 100);

    return {
      avg,
      rms,
      min,
      max,
      ripplePp: max - min,
      tMin,
      tMax,
      overshootPct,
    };
  }

  async exportCsv(runId: string, signals: string[]): Promise<Uint8Array> {
    const run = this.runs.get(runId);
    if (!run) return new Uint8Array(0);
    const header = ["Time_ms", ...signals].join(",");
    const rows = [header];
    for (let i = 0; i < run.time.length; i++) {
      const cols = [(run.time[i] * 1000).toFixed(4)];
      for (const s of signals) {
        cols.push((run.signals[s]?.[i] ?? 0).toFixed(4));
      }
      rows.push(cols.join(","));
    }
    return new TextEncoder().encode(rows.join("\n"));
  }

  async getFft(
    runId: string,
    signal: string,
    tStart?: number,
    tEnd?: number,
    maxBins = 256,
  ): Promise<FftSpectrum> {
    const run = this.runs.get(runId);
    if (!run || !run.signals[signal] || run.time.length < 4) {
      return {
        signal,
        frequencies: new Float64Array(0),
        magnitudes: new Float32Array(0),
        fundamentalHz: 0,
        thdPct: 0,
      };
    }

    const srcTime = run.time;
    const srcVal = run.signals[signal];
    const start = tStart ?? srcTime[0];
    const end = tEnd ?? srcTime[srcTime.length - 1];
    const samples: number[] = [];
    let firstT = start;
    let lastT = end;
    for (let i = 0; i < srcTime.length; i++) {
      if (srcTime[i] >= start && srcTime[i] <= end) {
        if (samples.length === 0) firstT = srcTime[i];
        lastT = srcTime[i];
        samples.push(srcVal[i]);
      }
    }

    // Limit DFT length for snappy preview response (up to maxBins * 2)
    const maxN = Math.min(samples.length, Math.max(8, maxBins * 2));
    if (maxN < 4) {
      return {
        signal,
        frequencies: new Float64Array(0),
        magnitudes: new Float32Array(0),
        fundamentalHz: 0,
        thdPct: 0,
      };
    }

    const step = samples.length / maxN;
    const x = new Float64Array(maxN);
    for (let i = 0; i < maxN; i++) {
      x[i] = samples[Math.min(samples.length - 1, Math.floor(i * step))];
    }

    const duration = Math.max(1e-9, lastT - firstT);
    const fs = (maxN - 1) / duration;
    const half = Math.floor(maxN / 2);
    const frequencies = new Float64Array(half);
    const magnitudes = new Float32Array(half);

    for (let k = 0; k < half; k++) {
      let re = 0;
      let im = 0;
      const w = (2 * Math.PI * k) / maxN;
      for (let n = 0; n < maxN; n++) {
        const angle = w * n;
        re += x[n] * Math.cos(angle);
        im -= x[n] * Math.sin(angle);
      }
      const scale = k === 0 ? 1 / maxN : 2 / maxN;
      frequencies[k] = (k * fs) / maxN;
      magnitudes[k] = Math.hypot(re, im) * scale;
    }

    // Find fundamental (strongest non-DC bin) & compute THD%
    let fundBin = 1;
    let fundMag = 0;
    for (let k = 1; k < half; k++) {
      if (magnitudes[k] > fundMag) {
        fundMag = magnitudes[k];
        fundBin = k;
      }
    }
    let harmSq = 0;
    for (let k = 1; k < half; k++) {
      if (k !== fundBin) harmSq += magnitudes[k] * magnitudes[k];
    }
    const thdPct = fundMag > 1e-6 ? (Math.sqrt(harmSq) / fundMag) * 100 : 0;

    return {
      signal,
      frequencies,
      magnitudes,
      fundamentalHz: frequencies[fundBin] ?? 0,
      thdPct,
    };
  }

  async releaseRun(runId: string): Promise<void> {
    this.runs.delete(runId);
  }

  async saveResult(runId: string): Promise<Uint8Array> {
    const run = this.runs.get(runId);
    if (!run) return new Uint8Array(0);
    const payload = {
      format: "esim.res.v1",
      time: Array.from(run.time),
      signals: Object.fromEntries(
        Object.entries(run.signals).map(([k, arr]) => [k, Array.from(arr)]),
      ),
    };
    return new TextEncoder().encode(JSON.stringify(payload));
  }

  async openResult(
    input?: string | { fileName: string; bytes: Uint8Array },
  ): Promise<OpenedResultInfo> {
    if (!input || typeof input === "string") {
      throw new Error("In Web Preview mode, select a local .esim.res file to open.");
    }
    const text = new TextDecoder().decode(input.bytes);
    const parsed = JSON.parse(text) as {
      format?: string;
      time?: number[];
      signals?: Record<string, number[]>;
    };
    if (!parsed || !Array.isArray(parsed.time) || !parsed.signals) {
      throw new Error("Invalid .esim.res simulation result file.");
    }
    const runId = `loaded-${this.runSeq++}`;
    const time = Float64Array.from(parsed.time);
    const signals: Record<string, Float32Array> = {};
    for (const [k, arr] of Object.entries(parsed.signals)) {
      signals[k] = Float32Array.from(arr);
    }
    this.runs.set(runId, { time, signals, serialLogs: [], thermalSummary: null });
    return {
      runId,
      fileName: input.fileName,
      signals: Object.keys(signals),
      tStop: time.length > 0 ? time[time.length - 1] : 0.01,
    };
  }

  async listLibraryParts(): Promise<LibraryPart[]> {
    return BUILT_IN_LIBRARY_PARTS;
  }
}
