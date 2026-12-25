export type ComponentType =
  | "Ground"
  | "Resistor"
  | "Inductor"
  | "Capacitor"
  | "IdealDiode"
  | "MOSFET"
  | "IGBT"
  | "IdealSwitch"
  | "DCSource"
  | "ACSource"
  | "PulseVoltageSource"
  | "PWMGate"
  | "VoltageProbe"
  | "DiffVoltageProbe"
  | "CurrentProbe"
  | "NetLabel"
  | "Constant"
  | "SineSource"
  | "Sum"
  | "Gain"
  | "Integrator"
  | "PI"
  | "Comparator"
  | "MCU"
  | "SimControl"
  | "PMSM"
  | "InductionMotor"
  | "BLDC"
  | "Transformer"
  | "PLL"
  | "ClarkePark"
  | "InvPark"
  | "CustomBlock";

export const CONTROL_COMPONENT_TYPES: ReadonlySet<string> = new Set([
  "Constant",
  "SineSource",
  "Sum",
  "Gain",
  "Integrator",
  "PI",
  "Comparator",
  "PWMGate",
  "PLL",
  "ClarkePark",
  "InvPark",
  "CustomBlock",
]);

export type RotationDeg = 0 | 90 | 180 | 270;

export type ParamValue = number | string;

export interface SimulationConfig {
  dt_max: number;
  t_stop: number;
  solver: string;
}

export interface ElectricalComponent {
  id: string;
  type: ComponentType | string;
  nodes: string[];
  gate?: string;
  part_id?: string;
  params: Record<string, ParamValue>;
}

export interface ControlBlockDef {
  id: string;
  type: string;
  in: string[];
  out: string;
  params: Record<string, ParamValue>;
}

export interface McuBlock {
  id: string;
  board: string;
  firmware: string | null;
  code: string | null;
  pins: Record<string, string>;
  tick_hz?: number;
  vref?: number;
}

export interface ComponentLayout {
  x: number;
  y: number;
  rot: RotationDeg;
  flip_x?: boolean;
  display: string[];
  label_offset?: [number, number];
  label_color?: string;
  font_size?: number;
}

export interface WireLayout {
  id: string;
  node: string;
  points: [number, number][];
  color?: string;
}

export interface LayoutAnnotation {
  id: string;
  kind: "rect" | "line" | "text";
  x: number;
  y: number;
  x2?: number;
  y2?: number;
  text?: string;
  color?: string;
  fontSize?: number;
  dashed?: boolean;
}

export interface LabelLayout {
  id: string;
  node: string;
  x: number;
  y: number;
  rot?: RotationDeg;
}

export interface CircuitLayout {
  grid_size: number;
  components: Record<string, ComponentLayout>;
  wires: WireLayout[];
  labels: LabelLayout[];
  annotations?: LayoutAnnotation[];
}

export interface CircuitFile {
  schema_version: "1.0" | "0.2";
  simulation: SimulationConfig;
  electrical: ElectricalComponent[];
  controls: ControlBlockDef[];
  mcu: McuBlock[];
  layout: CircuitLayout;
  probes: string[];
}

/**
 * Parse numeric or engineering-suffix value (e.g. "100u", "20k", "10m", "1M", 470e-6).
 */
export function parseEngValue(raw: ParamValue | undefined, fallback: number): number {
  if (raw === undefined || raw === null) return fallback;
  if (typeof raw === "number") return Number.isFinite(raw) ? raw : fallback;
  const s = raw.trim();
  const m = s.match(/^([+-]?\d*\.?\d+(?:e[+-]?\d+)?)\s*([pnuµmkMG]?)/);
  if (!m) return fallback;
  const val = parseFloat(m[1]);
  if (!Number.isFinite(val)) return fallback;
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
  const mult = multMap[m[2]] ?? 1;
  return val * mult;
}
