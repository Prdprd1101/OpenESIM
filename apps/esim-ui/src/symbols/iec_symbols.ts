import type { ComponentType, McuBlock, ParamValue } from "../types/schema";

export type LibraryCategory = "Power" | "Sources" | "Control" | "Other";

export interface PinDef {
  name: string;
  x: number;
  y: number;
}

export interface SymbolMeta {
  type: ComponentType | string;
  label: string;
  shortLabel: string;
  prefix: string;
  category: LibraryCategory;
  pins: PinDef[];
  defaultParams: Record<string, ParamValue>;
  units?: Record<string, string>;
}

export const SYMBOL_DEFS: Record<ComponentType, SymbolMeta> = {
  Ground: {
    type: "Ground",
    label: "GND",
    shortLabel: "GND",
    prefix: "GND",
    category: "Other",
    pins: [{ name: "gnd", x: 0, y: -20 }],
    defaultParams: {},
  },
  Resistor: {
    type: "Resistor",
    label: "R",
    shortLabel: "R",
    prefix: "R",
    category: "Power",
    pins: [
      { name: "1", x: 0, y: -40 },
      { name: "2", x: 0, y: 40 },
    ],
    defaultParams: { R: "10" },
    units: { R: "Ω" },
  },
  Inductor: {
    type: "Inductor",
    label: "L",
    shortLabel: "L",
    prefix: "L",
    category: "Power",
    pins: [
      { name: "1", x: -40, y: 0 },
      { name: "2", x: 40, y: 0 },
    ],
    defaultParams: { L: "100u" },
    units: { L: "H" },
  },
  Capacitor: {
    type: "Capacitor",
    label: "C",
    shortLabel: "C",
    prefix: "C",
    category: "Power",
    pins: [
      { name: "1", x: 0, y: -40 },
      { name: "2", x: 0, y: 40 },
    ],
    defaultParams: { C: "470u" },
    units: { C: "F" },
  },
  IdealDiode: {
    type: "IdealDiode",
    label: "Diode",
    shortLabel: "Diode",
    prefix: "D",
    category: "Power",
    pins: [
      { name: "a", x: 0, y: 40 },
      { name: "k", x: 0, y: -40 },
    ],
    defaultParams: { Vf: "0.7", Ron: "1m" },
  },
  MOSFET: {
    type: "MOSFET",
    label: "MOSFET",
    shortLabel: "MOSFET",
    prefix: "S",
    category: "Power",
    pins: [
      { name: "d", x: -40, y: 0 },
      { name: "s", x: 40, y: 0 },
      { name: "g", x: 0, y: 40 },
    ],
    defaultParams: { Ron: "10m", Vth: "2.5" },
  },
  IGBT: {
    type: "IGBT",
    label: "IGBT",
    shortLabel: "IGBT",
    prefix: "Q",
    category: "Power",
    pins: [
      { name: "c", x: -40, y: 0 },
      { name: "e", x: 40, y: 0 },
      { name: "g", x: 0, y: 40 },
    ],
    defaultParams: { Vce_sat: "1.7", Ron: "15m" },
  },
  IdealSwitch: {
    type: "IdealSwitch",
    label: "Switch",
    shortLabel: "Switch",
    prefix: "SW",
    category: "Power",
    pins: [
      { name: "1", x: -40, y: 0 },
      { name: "2", x: 40, y: 0 },
      { name: "g", x: 0, y: 20 },
    ],
    defaultParams: { Ron: "1m", Roff: "1M" },
  },
  DCSource: {
    type: "DCSource",
    label: "Vdc",
    shortLabel: "Vdc",
    prefix: "V",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { V: "24" },
    units: { V: "V" },
  },
  ACSource: {
    type: "ACSource",
    label: "Vac",
    shortLabel: "Vac",
    prefix: "Vac",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { Vpk: "311", Freq: "50", Phase: "0" },
    units: { Vpk: "V", Freq: "Hz", Phase: "deg" },
  },
  PulseVoltageSource: {
    type: "PulseVoltageSource",
    label: "Pulse V",
    shortLabel: "Pulse V",
    prefix: "VPULSE",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { v_low: "0", v_high: "12", freq: "20k", duty: "0.5", phase: "0" },
    units: { v_low: "V", v_high: "V", freq: "Hz", phase: "deg" },
  },
  PWMGate: {
    type: "PWMGate",
    label: "PWM",
    shortLabel: "PWM",
    prefix: "PWM",
    category: "Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { freq: "20k", carrier_min: "0", carrier_max: "1" },
    units: { freq: "Hz" },
  },
  VoltageProbe: {
    type: "VoltageProbe",
    label: "V-Probe",
    shortLabel: "V-Probe",
    prefix: "VP",
    category: "Other",
    pins: [{ name: "p", x: 0, y: 20 }],
    defaultParams: { Name: "V1" },
  },
  DiffVoltageProbe: {
    type: "DiffVoltageProbe",
    label: "V-Diff",
    shortLabel: "V-Diff",
    prefix: "VD",
    category: "Other",
    pins: [
      { name: "+", x: -20, y: 0 },
      { name: "-", x: 20, y: 0 },
    ],
    defaultParams: { Name: "Vdiff1" },
  },
  CurrentProbe: {
    type: "CurrentProbe",
    label: "I-Probe",
    shortLabel: "I-Probe",
    prefix: "IP",
    category: "Other",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { Name: "I1" },
  },
  NetLabel: {
    type: "NetLabel",
    label: "Label",
    shortLabel: "Label",
    prefix: "NET",
    category: "Other",
    pins: [{ name: "p", x: 0, y: 0 }],
    defaultParams: { Net: "" },
  },
  Constant: {
    type: "Constant",
    label: "Const",
    shortLabel: "Const",
    prefix: "C_REF",
    category: "Control",
    pins: [{ name: "out", x: 20, y: 0 }],
    defaultParams: { value: "12" },
  },
  SineSource: {
    type: "SineSource",
    label: "Sine",
    shortLabel: "Sine",
    prefix: "SIN",
    category: "Control",
    pins: [{ name: "out", x: 20, y: 0 }],
    defaultParams: { amp: "1", freq: "50", phase_deg: "0" },
    units: { freq: "Hz", phase_deg: "deg" },
  },
  Sum: {
    type: "Sum",
    label: "Sum",
    shortLabel: "Sum",
    prefix: "SUM",
    category: "Control",
    pins: [
      { name: "in0", x: -20, y: 0 },
      { name: "in1", x: 0, y: 20 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { signs: "+-" },
  },
  Gain: {
    type: "Gain",
    label: "Gain",
    shortLabel: "Gain",
    prefix: "K",
    category: "Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { k: "1" },
  },
  Integrator: {
    type: "Integrator",
    label: "Integ",
    shortLabel: "Integ",
    prefix: "INT",
    category: "Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { ki: "100", min: "0", max: "1" },
  },
  PI: {
    type: "PI",
    label: "PI",
    shortLabel: "PI",
    prefix: "PI",
    category: "Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { kp: "0.08", ki: "120", min: "0.05", max: "0.95" },
  },
  Comparator: {
    type: "Comparator",
    label: "Comp",
    shortLabel: "Comp",
    prefix: "CMP",
    category: "Control",
    pins: [
      { name: "in+", x: -20, y: -10 },
      { name: "in-", x: -20, y: 10 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { v_high: "5", v_low: "0" },
  },
  MCU: {
    type: "MCU",
    label: "MCU",
    shortLabel: "MCU",
    prefix: "MCU",
    category: "Other",
    pins: [
      { name: "A0", x: -40, y: -20 },
      { name: "A1", x: -40, y: 20 },
      { name: "D9", x: 40, y: -20 },
      { name: "D10", x: 40, y: 20 },
    ],
    defaultParams: { Board: "Arduino_Uno", File: "buck_pid.cpp" },
  },
  SimControl: {
    type: "SimControl",
    label: "SimCtrl",
    shortLabel: "SimCtrl",
    prefix: "SIM",
    category: "Other",
    pins: [],
    defaultParams: { dt: "1u", T_total: "10m", Solver: "tr_bdf2" },
  },
  PMSM: {
    type: "PMSM",
    label: "PMSM",
    shortLabel: "PMSM",
    prefix: "M",
    category: "Power",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
    ],
    defaultParams: {
      rs: "0.5",
      ld: "8.5m",
      lq: "8.5m",
      psi_f: "0.175",
      p: "4",
      j: "0.002",
      b: "0.001",
      t_load: "2",
    },
    units: { rs: "Ω", ld: "H", lq: "H", psi_f: "Wb", t_load: "N·m" },
  },
  InductionMotor: {
    type: "InductionMotor",
    label: "IM (3~)",
    shortLabel: "IM",
    prefix: "IM",
    category: "Power",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
    ],
    defaultParams: {
      rs: "1.2",
      rr: "0.9",
      ls: "0.15",
      lr: "0.15",
      lm: "0.14",
      p: "2",
      j: "0.01",
      b: "0.002",
      t_load: "5",
    },
    units: { rs: "Ω", rr: "Ω", ls: "H", lr: "H", lm: "H", t_load: "N·m" },
  },
  BLDC: {
    type: "BLDC",
    label: "BLDC",
    shortLabel: "BLDC",
    prefix: "BLDC",
    category: "Power",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
    ],
    defaultParams: {
      rs: "0.4",
      ls: "2.5m",
      ke: "0.05",
      kt: "0.05",
      p: "4",
      j: "0.0005",
      b: "0.0005",
      t_load: "0.5",
    },
    units: { rs: "Ω", ls: "H", t_load: "N·m" },
  },
  Transformer: {
    type: "Transformer",
    label: "Xfmr",
    shortLabel: "Xfmr",
    prefix: "T",
    category: "Power",
    pins: [
      { name: "p1", x: -40, y: -20 },
      { name: "p2", x: -40, y: 20 },
      { name: "s1", x: 40, y: -20 },
      { name: "s2", x: 40, y: 20 },
    ],
    defaultParams: { n: "2", lm: "10m", r_pri: "0.1", r_sec: "0.05" },
    units: { lm: "H", r_pri: "Ω", r_sec: "Ω" },
  },
  PLL: {
    type: "PLL",
    label: "3-Ph PLL",
    shortLabel: "PLL",
    prefix: "PLL",
    category: "Control",
    pins: [
      { name: "va", x: -40, y: -20 },
      { name: "vb", x: -40, y: 0 },
      { name: "vc", x: -40, y: 20 },
      { name: "theta_e", x: 40, y: 0 },
    ],
    defaultParams: { kp: "50", ki: "1200", f_nom: "50" },
    units: { f_nom: "Hz" },
  },
  ClarkePark: {
    type: "ClarkePark",
    label: "abc/dq0",
    shortLabel: "dq0",
    prefix: "CP",
    category: "Control",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
      { name: "theta", x: 0, y: 40 },
      { name: "d", x: 40, y: 0 },
    ],
    defaultParams: {},
  },
  InvPark: {
    type: "InvPark",
    label: "dq0/abc",
    shortLabel: "abc",
    prefix: "IPK",
    category: "Control",
    pins: [
      { name: "d", x: -40, y: -20 },
      { name: "q", x: -40, y: 20 },
      { name: "theta", x: 0, y: 40 },
      { name: "a", x: 40, y: 0 },
    ],
    defaultParams: {},
  },
  CustomBlock: {
    type: "CustomBlock",
    label: "Custom f(x)",
    shortLabel: "f(x)",
    prefix: "CB",
    category: "Control",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { expr: "in0 - in1" },
  },
};

/**
 * Compute dynamic MCU block geometry & 20px-grid-aligned pins from `mcuBlock.pins`.
 * Left side: Analog/Input pins (`A*`, `PA*`, `ADC*`, `IN*`).
 * Right side: Digital/PWM/Output pins (`D*`, `PB*`, `PC*`, `PWM*`, `OUT*`, etc.).
 */
export function getMcuBoxGeometry(mcuBlock?: McuBlock | null): {
  pins: PinDef[];
  leftPins: PinDef[];
  rightPins: PinDef[];
  halfW: number;
  halfH: number;
} {
  const rawNames = mcuBlock ? Object.keys(mcuBlock.pins ?? {}).filter(Boolean) : [];
  const pinNames = rawNames.length > 0 ? rawNames : ["A0", "A1", "D9", "D10"];

  const leftNames: string[] = [];
  const rightNames: string[] = [];
  for (const p of pinNames) {
    const up = p.toUpperCase();
    if (up.startsWith("A") || up.startsWith("PA") || up.startsWith("IN")) {
      leftNames.push(p);
    } else {
      rightNames.push(p);
    }
  }
  if (leftNames.length === 0 && rightNames.length > 1) {
    leftNames.push(rightNames.shift()!);
  } else if (rightNames.length === 0 && leftNames.length > 1) {
    rightNames.push(leftNames.pop()!);
  }

  const rows = Math.max(2, leftNames.length, rightNames.length);
  const startY = -Math.floor((rows - 1) / 2) * 20;
  const leftPins: PinDef[] = leftNames.map((name, idx) => ({
    name,
    x: -40,
    y: startY + idx * 20,
  }));
  const rightPins: PinDef[] = rightNames.map((name, idx) => ({
    name,
    x: 40,
    y: startY + idx * 20,
  }));
  const allYs = [...leftPins, ...rightPins].map((p) => Math.abs(p.y));
  const maxAbsY = allYs.length > 0 ? Math.max(...allYs) : 20;
  const halfH = Math.max(26, maxAbsY + 14);
  return {
    pins: [...leftPins, ...rightPins],
    leftPins,
    rightPins,
    halfW: 34,
    halfH,
  };
}

/**
 * Safe metadata lookup with Fallback Generic Box (60x40 on 20px grid) for unknown/custom block types.
 */
export function getSymbolMeta(type: string): SymbolMeta {
  const known = (SYMBOL_DEFS as Record<string, SymbolMeta>)[type];
  if (known) return known;
  return {
    type,
    label: type,
    shortLabel: type.slice(0, 6),
    prefix: type.slice(0, 3).toUpperCase() || "BLK",
    category: "Other",
    pins: [
      { name: "in", x: -40, y: 0 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: {},
  };
}

export const ELEMENT_BAR_ITEMS: ComponentType[] = [
  "Ground",
  "Resistor",
  "Inductor",
  "Capacitor",
  "IdealDiode",
  "MOSFET",
  "IGBT",
  "IdealSwitch",
  "DCSource",
  "ACSource",
  "PulseVoltageSource",
  "PWMGate",
  "VoltageProbe",
  "DiffVoltageProbe",
  "CurrentProbe",
  "NetLabel",
  "Constant",
  "SineSource",
  "Sum",
  "Gain",
  "Integrator",
  "PI",
  "Comparator",
  "MCU",
  "SimControl",
  "PMSM",
  "InductionMotor",
  "BLDC",
  "Transformer",
  "PLL",
  "ClarkePark",
  "InvPark",
  "CustomBlock",
];

export const LIB_TREE_DATA: Array<{ name: LibraryCategory; items: ComponentType[] }> = [
  { name: "Power", items: ["MOSFET", "IGBT", "IdealDiode", "IdealSwitch", "Resistor", "Inductor", "Capacitor", "Transformer", "PMSM", "InductionMotor", "BLDC"] },
  { name: "Sources", items: ["DCSource", "ACSource", "PulseVoltageSource", "SineSource", "Constant"] },
  { name: "Control", items: ["Sum", "Gain", "Integrator", "PI", "Comparator", "PWMGate", "PLL", "ClarkePark", "InvPark", "CustomBlock"] },
  { name: "Other", items: ["VoltageProbe", "DiffVoltageProbe", "CurrentProbe", "Ground", "NetLabel", "MCU", "SimControl"] },
];

export interface SymbolColors {
  stroke: string;
  fill: string;
  text: string;
  param: string;
  probe: string;
}

/**
 * Draw crisp IEC/IEEE vector symbol in local component coordinates (origin 0,0).
 * Unknown types safely render as a 60x40 Generic Block Box on the 20px grid.
 */
export function drawComponentSymbol(
  ctx: CanvasRenderingContext2D,
  type: string,
  colors: SymbolColors,
  idLabel?: string,
): void {
  ctx.strokeStyle = colors.stroke;
  ctx.fillStyle = colors.fill;
  ctx.lineWidth = 1.5;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  switch (type) {
    case "Ground": {
      ctx.beginPath();
      ctx.moveTo(0, -20);
      ctx.lineTo(0, 0);
      ctx.moveTo(-12, 0);
      ctx.lineTo(12, 0);
      ctx.moveTo(-8, 5);
      ctx.lineTo(8, 5);
      ctx.moveTo(-4, 10);
      ctx.lineTo(4, 10);
      ctx.stroke();
      break;
    }
    case "Resistor": {
      ctx.beginPath();
      ctx.moveTo(0, -40);
      ctx.lineTo(0, -20);
      ctx.lineTo(-7, -15);
      ctx.lineTo(7, -9);
      ctx.lineTo(-7, -3);
      ctx.lineTo(7, 3);
      ctx.lineTo(-7, 9);
      ctx.lineTo(7, 15);
      ctx.lineTo(0, 20);
      ctx.lineTo(0, 40);
      ctx.stroke();
      break;
    }
    case "Inductor": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-24, 0);
      ctx.stroke();
      for (let i = 0; i < 4; i++) {
        const cx = -18 + i * 12;
        ctx.beginPath();
        ctx.arc(cx, 0, 6, Math.PI, 0, false);
        ctx.stroke();
      }
      ctx.beginPath();
      ctx.moveTo(24, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      break;
    }
    case "Capacitor": {
      ctx.beginPath();
      ctx.moveTo(0, -40);
      ctx.lineTo(0, -5);
      ctx.moveTo(0, 5);
      ctx.lineTo(0, 40);
      ctx.stroke();

      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(-14, -5);
      ctx.lineTo(14, -5);
      ctx.moveTo(-14, 5);
      ctx.lineTo(14, 5);
      ctx.stroke();
      break;
    }
    case "IdealDiode": {
      ctx.beginPath();
      ctx.moveTo(0, 40);
      ctx.lineTo(0, 10);
      ctx.moveTo(0, -10);
      ctx.lineTo(0, -40);
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-10, 10);
      ctx.lineTo(10, 10);
      ctx.lineTo(0, -10);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();

      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(-10, -10);
      ctx.lineTo(10, -10);
      ctx.stroke();
      break;
    }
    case "MOSFET": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-12, 0);
      ctx.lineTo(-12, 12);
      ctx.moveTo(12, 12);
      ctx.lineTo(12, 0);
      ctx.lineTo(40, 0);
      ctx.moveTo(0, 18);
      ctx.lineTo(0, 40);
      ctx.stroke();

      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(-18, 12);
      ctx.lineTo(18, 12);
      ctx.moveTo(-14, 18);
      ctx.lineTo(14, 18);
      ctx.stroke();

      ctx.fillStyle = colors.stroke;
      ctx.beginPath();
      ctx.moveTo(0, 12);
      ctx.lineTo(-3.5, 6);
      ctx.lineTo(3.5, 6);
      ctx.closePath();
      ctx.fill();
      break;
    }
    case "IGBT": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-12, 0);
      ctx.lineTo(-5, 12);
      ctx.moveTo(5, 12);
      ctx.lineTo(12, 0);
      ctx.lineTo(40, 0);
      ctx.moveTo(0, 18);
      ctx.lineTo(0, 40);
      ctx.stroke();

      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(-16, 12);
      ctx.lineTo(16, 12);
      ctx.moveTo(-12, 18);
      ctx.lineTo(12, 18);
      ctx.stroke();
      break;
    }
    case "IdealSwitch": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-14, 0);
      ctx.moveTo(14, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();

      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(-14, 0);
      ctx.lineTo(12, -12);
      ctx.stroke();

      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(-14, 0, 2.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(14, 0, 2.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.save();
      ctx.setLineDash([2, 2]);
      ctx.beginPath();
      ctx.moveTo(0, 20);
      ctx.lineTo(0, -4);
      ctx.stroke();
      ctx.restore();
      break;
    }
    case "DCSource": {
      ctx.beginPath();
      ctx.moveTo(0, -40);
      ctx.lineTo(0, -16);
      ctx.moveTo(0, 16);
      ctx.lineTo(0, 40);
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(0, 0, 16, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-5, -6);
      ctx.lineTo(5, -6);
      ctx.moveTo(0, -11);
      ctx.lineTo(0, -1);
      ctx.moveTo(-5, 7);
      ctx.lineTo(5, 7);
      ctx.stroke();
      break;
    }
    case "ACSource": {
      ctx.beginPath();
      ctx.moveTo(0, -40);
      ctx.lineTo(0, -16);
      ctx.moveTo(0, 16);
      ctx.lineTo(0, 40);
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(0, 0, 16, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-8, 0);
      ctx.quadraticCurveTo(-4, -10, 0, 0);
      ctx.quadraticCurveTo(4, 10, 8, 0);
      ctx.stroke();
      break;
    }
    case "PulseVoltageSource": {
      ctx.beginPath();
      ctx.moveTo(0, -40);
      ctx.lineTo(0, -16);
      ctx.moveTo(0, 16);
      ctx.lineTo(0, 40);
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(0, 0, 16, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      // Square-wave pulse icon inside circle
      ctx.beginPath();
      ctx.moveTo(-9, 5);
      ctx.lineTo(-5, 5);
      ctx.lineTo(-5, -5);
      ctx.lineTo(2, -5);
      ctx.lineTo(2, 5);
      ctx.lineTo(9, 5);
      ctx.stroke();

      // Small + polarity near top lead
      ctx.beginPath();
      ctx.moveTo(5, -24);
      ctx.lineTo(11, -24);
      ctx.moveTo(8, -27);
      ctx.lineTo(8, -21);
      ctx.stroke();
      break;
    }
    case "PWMGate": {
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-16, 0);
      ctx.moveTo(16, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.fillRect(-16, -12, 32, 24);
      ctx.strokeRect(-16, -12, 32, 24);
      ctx.beginPath();
      ctx.moveTo(-10, 7);
      ctx.lineTo(-10, 0);
      ctx.lineTo(-4, 0);
      ctx.lineTo(-4, 7);
      ctx.lineTo(2, 7);
      ctx.lineTo(2, 0);
      ctx.lineTo(8, 0);
      ctx.lineTo(8, 7);
      ctx.stroke();

      // Clear D (input) & PWM (output) indicators
      ctx.fillStyle = colors.text;
      ctx.font = "bold 7.5px Consolas, monospace";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText("D", -14, -6);
      ctx.textAlign = "right";
      ctx.fillText("PWM", 14, -6);
      break;
    }
    case "VoltageProbe": {
      ctx.strokeStyle = colors.probe;
      ctx.beginPath();
      ctx.moveTo(0, 20);
      ctx.lineTo(0, 6);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(0, -4, 10, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = colors.probe;
      ctx.font = "bold 11px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("V", 0, -4);
      break;
    }
    case "DiffVoltageProbe": {
      ctx.strokeStyle = colors.probe;
      // Straight horizontal leads to + (-20,0) and - (20,0)
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-10, 0);
      ctx.moveTo(10, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();
      // Central V circle
      ctx.beginPath();
      ctx.arc(0, 0, 10, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = colors.probe;
      ctx.font = "bold 11px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("V", 0, 0.5);
      // Clear + / - polarity markers above horizontal leads
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.moveTo(-18, -8);
      ctx.lineTo(-12, -8);
      ctx.moveTo(-15, -11);
      ctx.lineTo(-15, -5);
      ctx.moveTo(12, -8);
      ctx.lineTo(18, -8);
      ctx.stroke();
      break;
    }
    case "CurrentProbe": {
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-9, 0);
      ctx.moveTo(9, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.strokeStyle = colors.probe;
      ctx.beginPath();
      ctx.arc(0, 0, 9, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-5, 0);
      ctx.lineTo(4, 0);
      ctx.moveTo(1, -3);
      ctx.lineTo(5, 0);
      ctx.lineTo(1, 3);
      ctx.stroke();
      break;
    }
    case "NetLabel": {
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.lineTo(8, -8);
      ctx.lineTo(36, -8);
      ctx.lineTo(36, 8);
      ctx.lineTo(8, 8);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
      break;
    }
    case "Constant": {
      ctx.beginPath();
      ctx.moveTo(14, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.fillRect(-16, -12, 30, 24);
      ctx.strokeRect(-16, -12, 30, 24);

      ctx.fillStyle = colors.text;
      ctx.font = "600 10px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("C", -1, 0);
      break;
    }
    case "SineSource": {
      ctx.beginPath();
      ctx.moveTo(14, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(0, 0, 14, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-7, 0);
      ctx.quadraticCurveTo(-3.5, -8, 0, 0);
      ctx.quadraticCurveTo(3.5, 8, 7, 0);
      ctx.stroke();
      break;
    }
    case "Sum": {
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-14, 0);
      ctx.moveTo(14, 0);
      ctx.lineTo(20, 0);
      ctx.moveTo(0, 14);
      ctx.lineTo(0, 20);
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(0, 0, 14, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle = colors.text;
      ctx.font = "600 11px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("+", -6, 0);
      ctx.fillText("-", 0, 8);
      break;
    }
    case "Gain": {
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-16, 0);
      ctx.moveTo(16, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-16, -14);
      ctx.lineTo(-16, 14);
      ctx.lineTo(16, 0);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle = colors.text;
      ctx.font = "600 10px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("K", -5, 0);
      break;
    }
    case "Integrator": {
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-18, 0);
      ctx.moveTo(18, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.fillRect(-18, -14, 36, 28);
      ctx.strokeRect(-18, -14, 36, 28);

      ctx.fillStyle = colors.text;
      ctx.font = "600 10px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("1/s", 0, 0);
      break;
    }
    case "PI": {
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-18, 0);
      ctx.moveTo(18, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.fillRect(-18, -14, 36, 28);
      ctx.strokeRect(-18, -14, 36, 28);

      ctx.fillStyle = colors.text;
      ctx.font = "600 11px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("PI", 0, 0);
      break;
    }
    case "Comparator": {
      ctx.beginPath();
      ctx.moveTo(-20, -10);
      ctx.lineTo(-16, -10);
      ctx.moveTo(-20, 10);
      ctx.lineTo(-16, 10);
      ctx.moveTo(16, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-16, -14);
      ctx.lineTo(-16, 14);
      ctx.lineTo(16, 0);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
      break;
    }
    case "MCU": {
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-32, -20);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-32, 20);
      ctx.moveTo(32, -20);
      ctx.lineTo(40, -20);
      ctx.moveTo(32, 20);
      ctx.lineTo(40, 20);
      ctx.stroke();

      ctx.fillRect(-32, -26, 64, 52);
      ctx.strokeRect(-32, -26, 64, 52);

      ctx.fillStyle = colors.text;
      ctx.font = "600 10px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("MCU", 0, -4);
      ctx.fillStyle = colors.param;
      ctx.font = "8.5px Consolas, monospace";
      ctx.fillText("C-Block", 0, 9);
      break;
    }
    case "SimControl": {
      ctx.save();
      ctx.setLineDash([2, 1]);
      ctx.fillRect(-36, -20, 72, 40);
      ctx.strokeRect(-36, -20, 72, 40);
      ctx.restore();

      ctx.beginPath();
      ctx.arc(-20, 0, 10, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-20, -6);
      ctx.moveTo(-20, 0);
      ctx.lineTo(-15, 2);
      ctx.stroke();

      ctx.fillStyle = colors.text;
      ctx.font = "600 9.5px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("SIM", 12, -5);
      ctx.fillText("CTRL", 12, 7);
      break;
    }
    case "PMSM":
    case "InductionMotor":
    case "BLDC": {
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-16, -20);
      ctx.lineTo(-16, -12);
      ctx.moveTo(-40, 0);
      ctx.lineTo(-22, 0);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-16, 20);
      ctx.lineTo(-16, 12);
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(2, 0, 24, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle = colors.text;
      ctx.font = "bold 12px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("M", 2, -5);
      ctx.fillStyle = colors.param;
      ctx.font = "bold 8px Consolas, monospace";
      ctx.fillText(type === "PMSM" ? "3~ PM" : type === "InductionMotor" ? "3~ IM" : "BLDC", 2, 9);
      break;
    }
    case "Transformer": {
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-16, -20);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-16, 20);
      ctx.moveTo(40, -20);
      ctx.lineTo(16, -20);
      ctx.moveTo(40, 20);
      ctx.lineTo(16, 20);
      ctx.stroke();

      for (let i = 0; i < 4; i++) {
        const cy = -15 + i * 10;
        ctx.beginPath();
        ctx.arc(-16, cy, 5, -Math.PI / 2, Math.PI / 2, false);
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(16, cy, 5, Math.PI / 2, (Math.PI * 3) / 2, false);
        ctx.stroke();
      }
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(-2, -22);
      ctx.lineTo(-2, 22);
      ctx.moveTo(2, -22);
      ctx.lineTo(2, 22);
      ctx.stroke();
      ctx.fillStyle = colors.stroke;
      ctx.beginPath();
      ctx.arc(-23, -14, 2, 0, Math.PI * 2);
      ctx.arc(23, -14, 2, 0, Math.PI * 2);
      ctx.fill();
      break;
    }
    case "PLL":
    case "ClarkePark":
    case "InvPark": {
      ctx.beginPath();
      if (type === "InvPark") {
        ctx.moveTo(-40, -20);
        ctx.lineTo(-28, -20);
        ctx.moveTo(-40, 20);
        ctx.lineTo(-28, 20);
        ctx.moveTo(0, 26);
        ctx.lineTo(0, 40);
      } else {
        ctx.moveTo(-40, -20);
        ctx.lineTo(-28, -20);
        ctx.moveTo(-40, 0);
        ctx.lineTo(-28, 0);
        ctx.moveTo(-40, 20);
        ctx.lineTo(-28, 20);
        if (type === "ClarkePark") {
          ctx.moveTo(0, 26);
          ctx.lineTo(0, 40);
        }
      }
      ctx.moveTo(28, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();

      ctx.fillRect(-28, -26, 56, 52);
      ctx.strokeRect(-28, -26, 56, 52);

      ctx.fillStyle = colors.text;
      ctx.font = "bold 9.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(type === "PLL" ? "3-Ph" : type === "ClarkePark" ? "abc" : "dq0", 0, -6);
      ctx.fillStyle = colors.param;
      ctx.font = "bold 9.5px Consolas, monospace";
      ctx.fillText(type === "PLL" ? "PLL" : type === "ClarkePark" ? "→dq0" : "→abc", 0, 8);
      break;
    }
    case "CustomBlock": {
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-26, -20);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-26, 20);
      ctx.moveTo(26, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();

      ctx.fillRect(-26, -26, 52, 52);
      ctx.strokeRect(-26, -26, 52, 52);

      ctx.fillStyle = colors.text;
      ctx.font = "italic bold 12px Georgia, serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("f(x)", 0, 0);
      break;
    }
    default: {
      // Fallback Generic Block Box (60x40 on 20px grid, left input / right output)
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-30, 0);
      ctx.moveTo(30, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();

      ctx.fillRect(-30, -20, 60, 40);
      ctx.strokeRect(-30, -20, 60, 40);

      ctx.fillStyle = colors.text;
      ctx.font = "600 9.5px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(idLabel ?? "BLK", 0, -6);
      ctx.fillStyle = colors.param;
      ctx.font = "8.5px Consolas, monospace";
      ctx.fillText(type.slice(0, 9), 0, 7);
      break;
    }
  }
}

/**
 * Crisp inline SVG markup for the PSIM Bottom Element Bar.
 */
export function getSymbolSvgInner(type: string): string {
  switch (type) {
    case "Ground":
      return `<line x1="0" y1="-20" x2="0" y2="0" class="comp-stroke"/>
              <line x1="-12" y1="0" x2="12" y2="0" class="comp-stroke"/>
              <line x1="-8" y1="5" x2="8" y2="5" class="comp-stroke"/>
              <line x1="-4" y1="10" x2="4" y2="10" class="comp-stroke"/>`;
    case "Resistor":
      return `<line x1="0" y1="-40" x2="0" y2="-20" class="comp-stroke"/>
              <polyline points="0,-20 -7,-15 7,-9 -7,-3 7,3 -7,9 7,15 0,20" class="comp-stroke"/>
              <line x1="0" y1="20" x2="0" y2="40" class="comp-stroke"/>`;
    case "Inductor":
      return `<line x1="-40" y1="0" x2="-24" y2="0" class="comp-stroke"/>
              <path d="M-24,0 A6,6 0 0,1 -12,0 A6,6 0 0,1 0,0 A6,6 0 0,1 12,0 A6,6 0 0,1 24,0" class="comp-stroke"/>
              <line x1="24" y1="0" x2="40" y2="0" class="comp-stroke"/>`;
    case "Capacitor":
      return `<line x1="0" y1="-40" x2="0" y2="-5" class="comp-stroke"/>
              <line x1="-14" y1="-5" x2="14" y2="-5" class="comp-stroke" stroke-width="2"/>
              <line x1="-14" y1="5" x2="14" y2="5" class="comp-stroke" stroke-width="2"/>
              <line x1="0" y1="5" x2="0" y2="40" class="comp-stroke"/>`;
    case "IdealDiode":
      return `<line x1="0" y1="40" x2="0" y2="10" class="comp-stroke"/>
              <polygon points="-10,10 10,10 0,-10" class="comp-fill"/>
              <line x1="-10" y1="-10" x2="10" y2="-10" class="comp-stroke" stroke-width="2"/>
              <line x1="0" y1="-10" x2="0" y2="-40" class="comp-stroke"/>`;
    case "MOSFET":
      return `<line x1="-40" y1="0" x2="-12" y2="0" class="comp-stroke"/>
              <line x1="-12" y1="0" x2="-12" y2="12" class="comp-stroke"/>
              <line x1="12" y1="12" x2="12" y2="0" class="comp-stroke"/>
              <line x1="12" y1="0" x2="40" y2="0" class="comp-stroke"/>
              <line x1="-18" y1="12" x2="18" y2="12" class="comp-stroke" stroke-width="2"/>
              <line x1="-14" y1="18" x2="14" y2="18" class="comp-stroke" stroke-width="2"/>
              <line x1="0" y1="18" x2="0" y2="40" class="comp-stroke"/>
              <polygon points="0,12 -3.5,6 3.5,6" class="comp-solid"/>`;
    case "IGBT":
      return `<line x1="-40" y1="0" x2="-12" y2="0" class="comp-stroke"/>
              <line x1="-12" y1="0" x2="-5" y2="12" class="comp-stroke"/>
              <line x1="5" y1="12" x2="12" y2="0" class="comp-stroke"/>
              <line x1="12" y1="0" x2="40" y2="0" class="comp-stroke"/>
              <line x1="-16" y1="12" x2="16" y2="12" class="comp-stroke" stroke-width="2"/>
              <line x1="-12" y1="18" x2="12" y2="18" class="comp-stroke" stroke-width="2"/>
              <line x1="0" y1="18" x2="0" y2="40" class="comp-stroke"/>`;
    case "IdealSwitch":
      return `<line x1="-40" y1="0" x2="-14" y2="0" class="comp-stroke"/>
              <line x1="-14" y1="0" x2="12" y2="-12" class="comp-stroke" stroke-width="2"/>
              <circle cx="-14" cy="0" r="2.5" class="comp-fill"/>
              <circle cx="14" cy="0" r="2.5" class="comp-fill"/>
              <line x1="14" y1="0" x2="40" y2="0" class="comp-stroke"/>
              <line x1="0" y1="20" x2="0" y2="-4" class="comp-stroke" stroke-dasharray="2 2"/>`;
    case "DCSource":
      return `<line x1="0" y1="-40" x2="0" y2="-16" class="comp-stroke"/>
              <circle cx="0" cy="0" r="16" class="comp-fill"/>
              <line x1="-5" y1="-6" x2="5" y2="-6" class="comp-stroke"/>
              <line x1="0" y1="-11" x2="0" y2="-1" class="comp-stroke"/>
              <line x1="-5" y1="7" x2="5" y2="7" class="comp-stroke"/>
              <line x1="0" y1="16" x2="0" y2="40" class="comp-stroke"/>`;
    case "ACSource":
      return `<line x1="0" y1="-40" x2="0" y2="-16" class="comp-stroke"/>
              <circle cx="0" cy="0" r="16" class="comp-fill"/>
              <path d="M-8,0 Q-4,-10 0,0 T8,0" class="comp-stroke"/>
              <line x1="0" y1="16" x2="0" y2="40" class="comp-stroke"/>`;
    case "PulseVoltageSource":
      return `<line x1="0" y1="-40" x2="0" y2="-16" class="comp-stroke"/>
              <circle cx="0" cy="0" r="16" class="comp-fill"/>
              <polyline points="-9,5 -5,5 -5,-5 2,-5 2,5 9,5" class="comp-stroke"/>
              <line x1="0" y1="16" x2="0" y2="40" class="comp-stroke"/>`;
    case "PWMGate":
      return `<line x1="-22" y1="0" x2="-16" y2="0" class="comp-stroke"/>
              <line x1="16" y1="0" x2="22" y2="0" class="comp-stroke"/>
              <rect x="-16" y="-12" width="32" height="24" class="comp-fill"/>
              <polyline points="-12,6 -12,-5 -4,-5 -4,6 4,6 4,-5 12,-5 12,6" class="comp-stroke"/>`;
    case "VoltageProbe":
      return `<line x1="0" y1="20" x2="0" y2="6" stroke="var(--probe-color)" stroke-width="1.5"/>
              <circle cx="0" cy="-4" r="10" fill="var(--sym-fill)" stroke="var(--probe-color)" stroke-width="1.5"/>
              <text x="0" y="0" text-anchor="middle" font-size="11" font-weight="bold" fill="var(--probe-color)">V</text>`;
    case "DiffVoltageProbe":
      return `<line x1="-22" y1="0" x2="-10" y2="0" stroke="var(--probe-color)" stroke-width="1.5"/>
              <line x1="10" y1="0" x2="22" y2="0" stroke="var(--probe-color)" stroke-width="1.5"/>
              <circle cx="0" cy="0" r="10" fill="var(--sym-fill)" stroke="var(--probe-color)" stroke-width="1.5"/>
              <text x="0" y="4" text-anchor="middle" font-size="11" font-weight="bold" fill="var(--probe-color)">V</text>
              <line x1="-18" y1="-8" x2="-12" y2="-8" stroke="var(--probe-color)" stroke-width="1.4"/>
              <line x1="-15" y1="-11" x2="-15" y2="-5" stroke="var(--probe-color)" stroke-width="1.4"/>
              <line x1="12" y1="-8" x2="18" y2="-8" stroke="var(--probe-color)" stroke-width="1.4"/>`;
    case "CurrentProbe":
      return `<line x1="-20" y1="0" x2="-9" y2="0" class="comp-stroke"/>
              <line x1="9" y1="0" x2="20" y2="0" class="comp-stroke"/>
              <circle cx="0" cy="0" r="9" fill="var(--sym-fill)" stroke="var(--probe-color)" stroke-width="1.5"/>
              <path d="M-5,0 L4,0 M1,-3 L5,0 L1,3" stroke="var(--probe-color)" stroke-width="1.4" fill="none"/>`;
    case "NetLabel":
      return `<polygon points="0,0 8,-8 36,-8 36,8 8,8" class="comp-fill"/>`;
    case "Constant":
      return `<rect x="-16" y="-12" width="30" height="24" class="comp-fill"/>
              <line x1="14" y1="0" x2="22" y2="0" class="comp-stroke"/>
              <text x="-1" y="4" text-anchor="middle" font-size="11" class="comp-label">C</text>`;
    case "SineSource":
      return `<circle cx="0" cy="0" r="14" class="comp-fill"/>
              <path d="M-7,0 Q-3.5,-8 0,0 T7,0" class="comp-stroke"/>
              <line x1="14" y1="0" x2="22" y2="0" class="comp-stroke"/>`;
    case "Sum":
      return `<circle cx="0" cy="0" r="14" class="comp-fill"/>
              <line x1="-20" y1="0" x2="-14" y2="0" class="comp-stroke"/>
              <line x1="14" y1="0" x2="20" y2="0" class="comp-stroke"/>
              <line x1="0" y1="14" x2="0" y2="20" class="comp-stroke"/>
              <text x="-7" y="4" font-size="11" class="comp-label">+</text>
              <text x="-2" y="12" font-size="11" class="comp-label">-</text>`;
    case "Gain":
      return `<polygon points="-16,-14 -16,14 16,0" class="comp-fill"/>
              <line x1="-22" y1="0" x2="-16" y2="0" class="comp-stroke"/>
              <line x1="16" y1="0" x2="22" y2="0" class="comp-stroke"/>
              <text x="-5" y="4" text-anchor="middle" font-size="11" class="comp-label">K</text>`;
    case "Integrator":
      return `<rect x="-18" y="-14" width="36" height="28" class="comp-fill"/>
              <line x1="-22" y1="0" x2="-18" y2="0" class="comp-stroke"/>
              <line x1="18" y1="0" x2="22" y2="0" class="comp-stroke"/>
              <text x="0" y="4" text-anchor="middle" font-size="10" class="comp-label">1/s</text>`;
    case "PI":
      return `<rect x="-18" y="-14" width="36" height="28" class="comp-fill"/>
              <line x1="-20" y1="0" x2="-18" y2="0" class="comp-stroke"/>
              <line x1="18" y1="0" x2="20" y2="0" class="comp-stroke"/>
              <text x="0" y="4" text-anchor="middle" font-size="11" class="comp-label">PI</text>`;
    case "Comparator":
      return `<polygon points="-16,-14 -16,14 16,0" class="comp-fill"/>
              <line x1="-20" y1="-10" x2="-16" y2="-10" class="comp-stroke"/>
              <line x1="-20" y1="10" x2="-16" y2="10" class="comp-stroke"/>
              <line x1="16" y1="0" x2="20" y2="0" class="comp-stroke"/>`;
    case "MCU":
      return `<rect x="-32" y="-26" width="64" height="52" class="comp-fill"/>
              <line x1="-40" y1="-20" x2="-32" y2="-20" class="comp-stroke"/>
              <line x1="-40" y1="20" x2="-32" y2="20" class="comp-stroke"/>
              <line x1="32" y1="-20" x2="40" y2="-20" class="comp-stroke"/>
              <line x1="32" y1="20" x2="40" y2="20" class="comp-stroke"/>
              <text x="0" y="-2" text-anchor="middle" font-size="10" class="comp-label">MCU</text>`;
    case "SimControl":
      return `<rect x="-36" y="-20" width="72" height="40" class="comp-fill" stroke-dasharray="2 1"/>
              <circle cx="-20" cy="0" r="10" class="comp-fill"/>
              <line x1="-20" y1="0" x2="-20" y2="-6" class="comp-stroke"/>
              <line x1="-20" y1="0" x2="-15" y2="2" class="comp-stroke"/>
              <text x="12" y="4" text-anchor="middle" font-size="10" class="comp-label">SIM</text>`;
    case "PMSM":
    case "InductionMotor":
    case "BLDC":
      return `<line x1="-38" y1="-16" x2="-18" y2="-16" class="comp-stroke"/>
              <line x1="-38" y1="0" x2="-22" y2="0" class="comp-stroke"/>
              <line x1="-38" y1="16" x2="-18" y2="16" class="comp-stroke"/>
              <circle cx="2" cy="0" r="21" class="comp-fill"/>
              <text x="2" y="1" text-anchor="middle" font-size="11" class="comp-label">M</text>
              <text x="2" y="12" text-anchor="middle" font-size="6.5" class="comp-label">${type === "PMSM" ? "PM" : type === "InductionMotor" ? "IM" : "BLDC"}</text>`;
    case "Transformer":
      return `<line x1="-38" y1="-18" x2="-16" y2="-18" class="comp-stroke"/>
              <line x1="-38" y1="18" x2="-16" y2="18" class="comp-stroke"/>
              <line x1="16" y1="-18" x2="38" y2="-18" class="comp-stroke"/>
              <line x1="16" y1="18" x2="38" y2="18" class="comp-stroke"/>
              <path d="M-16,-18 A5,6 0 0,1 -16,-6 A5,6 0 0,1 -16,6 A5,6 0 0,1 -16,18" class="comp-stroke"/>
              <path d="M16,-18 A5,6 0 0,0 16,-6 A5,6 0 0,0 16,6 A5,6 0 0,0 16,18" class="comp-stroke"/>
              <line x1="-2" y1="-20" x2="-2" y2="20" class="comp-stroke" stroke-width="2"/>
              <line x1="2" y1="-20" x2="2" y2="20" class="comp-stroke" stroke-width="2"/>`;
    case "PLL":
    case "ClarkePark":
    case "InvPark":
      return `<rect x="-26" y="-20" width="52" height="40" class="comp-fill"/>
              <line x1="-38" y1="-10" x2="-26" y2="-10" class="comp-stroke"/>
              <line x1="-38" y1="10" x2="-26" y2="10" class="comp-stroke"/>
              <line x1="26" y1="0" x2="38" y2="0" class="comp-stroke"/>
              <text x="0" y="3" text-anchor="middle" font-size="8.5" class="comp-label">${type === "PLL" ? "PLL" : type === "ClarkePark" ? "dq0" : "abc"}</text>`;
    case "CustomBlock":
      return `<rect x="-26" y="-20" width="52" height="40" class="comp-fill"/>
              <line x1="-38" y1="-12" x2="-26" y2="-12" class="comp-stroke"/>
              <line x1="-38" y1="12" x2="-26" y2="12" class="comp-stroke"/>
              <line x1="26" y1="0" x2="38" y2="0" class="comp-stroke"/>
              <text x="0" y="4" text-anchor="middle" font-size="11" font-style="italic" class="comp-label">f(x)</text>`;
    default:
      return `<rect x="-24" y="-16" width="48" height="32" class="comp-fill"/>
              <text x="0" y="4" text-anchor="middle" font-size="10" class="comp-label">BLK</text>`;
  }
}

function formatEngNumber(val: number): string {
  const abs = Math.abs(val);
  if (abs === 0) return "0";
  if (abs >= 1e9) return `${Number((val / 1e9).toPrecision(4))}G`;
  if (abs >= 1e6) return `${Number((val / 1e6).toPrecision(4))}M`;
  if (abs >= 1e3) return `${Number((val / 1e3).toPrecision(4))}k`;
  if (abs >= 1) return `${Number(val.toPrecision(4))}`;
  if (abs >= 1e-3) return `${Number((val * 1e3).toPrecision(4))}m`;
  if (abs >= 1e-6) return `${Number((val * 1e6).toPrecision(4))}u`;
  if (abs >= 1e-9) return `${Number((val * 1e9).toPrecision(4))}n`;
  if (abs >= 1e-12) return `${Number((val * 1e12).toPrecision(4))}p`;
  return val.toExponential(2);
}

export function formatParamDisplay(type: string, key: string, val: ParamValue): string {
  const def = getSymbolMeta(type);
  const lk = key.toLowerCase();
  const unit =
    def.units?.[key] ??
    def.units?.[key.toUpperCase()] ??
    def.units?.[lk] ??
    (lk === "freq" ? "Hz" : lk === "r" || lk === "ron" || lk === "r_on" ? "Ω" : lk === "l" ? "H" : lk === "c" ? "F" : lk === "v" || lk === "vf" || lk === "v_f" ? "V" : "");

  if (type === "SimControl") return `${key}=${val}`;
  let formattedVal: string;
  if (typeof val === "string") {
    const trimmed = val.trim();
    const isPlainNumeric = /^[+-]?\d*\.?\d+(?:e[+-]?\d+)?$/i.test(trimmed);
    if (!unit) {
      // Preserve exact user-typed scalar values (e.g. "0.2" stays "0.2", not "200m")
      formattedVal = trimmed;
    } else if (isPlainNumeric) {
      const n = Number(trimmed);
      formattedVal =
        Math.abs(n) === 0 || (Math.abs(n) >= 0.01 && Math.abs(n) < 1000)
          ? trimmed
          : formatEngNumber(n);
    } else {
      formattedVal = trimmed;
    }
  } else {
    formattedVal =
      !unit && (val === 0 || (Math.abs(val) >= 0.001 && Math.abs(val) < 10000))
        ? String(val)
        : formatEngNumber(val);
  }
  if (["kp", "ki", "k", "duty", "amp", "phase_deg"].includes(lk)) {
    return `${key}=${formattedVal}${lk === "phase_deg" ? "°" : ""}`;
  }
  return `${formattedVal}${unit}`;
}
