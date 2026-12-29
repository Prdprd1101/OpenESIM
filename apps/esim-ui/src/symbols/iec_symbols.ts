import type { ComponentType, McuBlock, ParamValue } from "../types/schema";

export type LibraryCategory =
  | "Passive"
  | "Switches"
  | "Active & Semiconductors"
  | "Sources"
  | "Math & Control"
  | "Digital & Logic"
  | "Motors & Mechanical"
  | "Probes & Ground"
  | "MCU & System";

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
  // === 1. Passive ===
  Resistor: {
    type: "Resistor",
    label: "Resistor",
    shortLabel: "R",
    prefix: "R",
    category: "Passive",
    pins: [
      { name: "1", x: 0, y: -40 },
      { name: "2", x: 0, y: 40 },
    ],
    defaultParams: { R: "10" },
    units: { R: "Ω" },
  },
  Inductor: {
    type: "Inductor",
    label: "Inductor",
    shortLabel: "L",
    prefix: "L",
    category: "Passive",
    pins: [
      { name: "1", x: -40, y: 0 },
      { name: "2", x: 40, y: 0 },
    ],
    defaultParams: { L: "100u" },
    units: { L: "H" },
  },
  Capacitor: {
    type: "Capacitor",
    label: "Capacitor",
    shortLabel: "C",
    prefix: "C",
    category: "Passive",
    pins: [
      { name: "1", x: 0, y: -40 },
      { name: "2", x: 0, y: 40 },
    ],
    defaultParams: { C: "470u" },
    units: { C: "F" },
  },
  Transformer: {
    type: "Transformer",
    label: "Transformer",
    shortLabel: "Xfmr",
    prefix: "T",
    category: "Passive",
    pins: [
      { name: "p1", x: -40, y: -20 },
      { name: "p2", x: -40, y: 20 },
      { name: "s1", x: 40, y: -20 },
      { name: "s2", x: 40, y: 20 },
    ],
    defaultParams: { n: "2", lm: "10m", r_pri: "0.1", r_sec: "0.05" },
    units: { lm: "H", r_pri: "Ω", r_sec: "Ω" },
  },

  // === 2. Switches ===
  IdealSwitch: {
    type: "IdealSwitch",
    label: "Ideal Switch",
    shortLabel: "Switch",
    prefix: "SW",
    category: "Switches",
    pins: [
      { name: "1", x: -40, y: 0 },
      { name: "2", x: 40, y: 0 },
      { name: "g", x: 0, y: 20 },
    ],
    defaultParams: { Ron: "1m", Roff: "1M" },
  },
  MOSFET: {
    type: "MOSFET",
    label: "MOSFET",
    shortLabel: "MOSFET",
    prefix: "S",
    category: "Switches",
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
    category: "Switches",
    pins: [
      { name: "c", x: -40, y: 0 },
      { name: "e", x: 40, y: 0 },
      { name: "g", x: 0, y: 40 },
    ],
    defaultParams: { Vce_sat: "1.7", Ron: "15m" },
  },
  Relay: {
    type: "Relay",
    label: "Relay",
    shortLabel: "Relay",
    prefix: "RLY",
    category: "Switches",
    pins: [
      { name: "coil_p", x: -40, y: -20 },
      { name: "coil_n", x: -40, y: 20 },
      { name: "com", x: 40, y: 0 },
      { name: "no", x: 40, y: -20 },
      { name: "nc", x: 40, y: 20 },
    ],
    defaultParams: { v_coil_on: "5", v_coil_off: "2", r_on: "10m", r_off: "10M" },
    units: { v_coil_on: "V", v_coil_off: "V", r_on: "Ω", r_off: "Ω" },
  },
  Thyristor: {
    type: "Thyristor",
    label: "Thyristor (SCR)",
    shortLabel: "SCR",
    prefix: "SCR",
    category: "Switches",
    pins: [
      { name: "anode", x: -40, y: 0 },
      { name: "cathode", x: 40, y: 0 },
      { name: "gate", x: 0, y: 20 },
    ],
    defaultParams: { v_th: "1.5", i_hold: "10m", r_on: "10m", r_off: "10M" },
    units: { v_th: "V", i_hold: "A", r_on: "Ω", r_off: "Ω" },
  },
  TRIAC: {
    type: "TRIAC",
    label: "TRIAC",
    shortLabel: "TRIAC",
    prefix: "TRC",
    category: "Switches",
    pins: [
      { name: "mt1", x: -40, y: 0 },
      { name: "mt2", x: 40, y: 0 },
      { name: "gate", x: 0, y: 20 },
    ],
    defaultParams: { v_th: "1.5", i_hold: "10m", r_on: "10m", r_off: "10M" },
    units: { v_th: "V", i_hold: "A", r_on: "Ω", r_off: "Ω" },
  },
  Optocoupler: {
    type: "Optocoupler",
    label: "Optocoupler",
    shortLabel: "Opto",
    prefix: "U_OPTO",
    category: "Switches",
    pins: [
      { name: "led_a", x: -40, y: -20 },
      { name: "led_k", x: -40, y: 20 },
      { name: "col", x: 40, y: -20 },
      { name: "emit", x: 40, y: 20 },
    ],
    defaultParams: { v_f: "1.2", r_in: "100", ctr: "1.0", r_on: "10", r_off: "10M" },
    units: { v_f: "V", r_in: "Ω", r_on: "Ω", r_off: "Ω" },
  },
  BJT: {
    type: "BJT",
    label: "BJT (NPN/PNP)",
    shortLabel: "BJT",
    prefix: "Q",
    category: "Switches",
    pins: [
      { name: "collector", x: 20, y: -40 },
      { name: "base", x: -40, y: 0 },
      { name: "emitter", x: 20, y: 40 },
    ],
    defaultParams: { polarity: "NPN", beta: "100", v_be_on: "0.7", v_ce_sat: "0.2" },
    units: { v_be_on: "V", v_ce_sat: "V" },
  },

  // === 3. Active & Semiconductors ===
  OpAmp: {
    type: "OpAmp",
    label: "Op-Amp",
    shortLabel: "OpAmp",
    prefix: "U",
    category: "Active & Semiconductors",
    pins: [
      { name: "in_p", x: -40, y: -20 },
      { name: "in_n", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { gain: "100k", v_sat_pos: "15", v_sat_neg: "-15", r_in: "1M", r_out: "10" },
    units: { v_sat_pos: "V", v_sat_neg: "V", r_in: "Ω", r_out: "Ω" },
  },
  VoltageRegulator: {
    type: "VoltageRegulator",
    label: "Voltage Regulator",
    shortLabel: "VReg",
    prefix: "REG",
    category: "Active & Semiconductors",
    pins: [
      { name: "in", x: -40, y: 0 },
      { name: "gnd", x: 0, y: 40 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_out: "5", v_dropout: "1.5", i_limit: "1.5", r_out: "0.05" },
    units: { v_out: "V", v_dropout: "V", i_limit: "A", r_out: "Ω" },
  },
  IdealDiode: {
    type: "IdealDiode",
    label: "Diode",
    shortLabel: "Diode",
    prefix: "D",
    category: "Active & Semiconductors",
    pins: [
      { name: "a", x: 0, y: 40 },
      { name: "k", x: 0, y: -40 },
    ],
    defaultParams: { Vf: "0.7", Ron: "1m" },
  },
  ZenerDiode: {
    type: "ZenerDiode",
    label: "Zener Diode",
    shortLabel: "Zener",
    prefix: "DZ",
    category: "Active & Semiconductors",
    pins: [
      { name: "anode", x: 0, y: 40 },
      { name: "cathode", x: 0, y: -40 },
    ],
    defaultParams: { v_f: "0.7", v_z: "5.1", r_z: "5", r_on: "10m", r_off: "10M" },
    units: { v_f: "V", v_z: "V", r_z: "Ω", r_on: "Ω", r_off: "Ω" },
  },

  // === 4. Sources ===
  DCSource: {
    type: "DCSource",
    label: "DC Voltage Source",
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
    label: "AC Voltage Source",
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
  DCCurrentSource: {
    type: "DCCurrentSource",
    label: "DC Current Source",
    shortLabel: "Idc",
    prefix: "I",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { i_dc: "1" },
    units: { i_dc: "A" },
  },
  SquareVoltageSource: {
    type: "SquareVoltageSource",
    label: "Square Voltage Source",
    shortLabel: "Square",
    prefix: "VSQ",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { v_low: "0", v_high: "12", freq: "20k", duty: "0.5", delay: "0" },
    units: { v_low: "V", v_high: "V", freq: "Hz", delay: "s" },
  },
  PulseVoltageSource: {
    type: "PulseVoltageSource",
    label: "Square Voltage Source",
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
  SawtoothVoltageSource: {
    type: "SawtoothVoltageSource",
    label: "Sawtooth Voltage Source",
    shortLabel: "Saw",
    prefix: "VSAW",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { v_amp: "5", freq: "20k", duty: "1.0", offset: "0", mode: "full" },
    units: { v_amp: "V", freq: "Hz", offset: "V" },
  },
  MultiStepVoltageSource: {
    type: "MultiStepVoltageSource",
    label: "Multi-Step Voltage Source",
    shortLabel: "Step",
    prefix: "VSTEP",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { steps: "0:0, 0.002:12, 0.005:24" },
  },
  VoltageNoiseSource: {
    type: "VoltageNoiseSource",
    label: "Voltage Noise Source",
    shortLabel: "VNoise",
    prefix: "VN",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { v_rms: "0.1", seed: "42" },
    units: { v_rms: "V" },
  },
  CurrentNoiseSource: {
    type: "CurrentNoiseSource",
    label: "Current Noise Source",
    shortLabel: "INoise",
    prefix: "IN",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: { i_rms: "0.01", seed: "42" },
    units: { i_rms: "A" },
  },
  Battery: {
    type: "Battery",
    label: "Battery",
    shortLabel: "Batt",
    prefix: "BAT",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
      { name: "soc_out", x: 40, y: 0 },
    ],
    defaultParams: { v_oc: "48", r_int: "0.05", capacity_ah: "10", soc_init: "80" },
    units: { v_oc: "V", r_int: "Ω", capacity_ah: "Ah", soc_init: "%" },
  },
  PVPanel: {
    type: "PVPanel",
    label: "PV Panel",
    shortLabel: "PV",
    prefix: "PV",
    category: "Sources",
    pins: [
      { name: "+", x: 0, y: -40 },
      { name: "-", x: 0, y: 40 },
    ],
    defaultParams: {
      v_oc: "37.2",
      i_sc: "8.62",
      v_mp: "30.4",
      i_mp: "8.06",
      irradiance: "1000",
      temp_c: "25",
    },
    units: { v_oc: "V", i_sc: "A", v_mp: "V", i_mp: "A", irradiance: "W/m²", temp_c: "°C" },
  },

  // === 5. Math & Control ===
  Constant: {
    type: "Constant",
    label: "Constant",
    shortLabel: "Const",
    prefix: "C_REF",
    category: "Math & Control",
    pins: [{ name: "out", x: 20, y: 0 }],
    defaultParams: { value: "12" },
  },
  SineSource: {
    type: "SineSource",
    label: "Sine Wave",
    shortLabel: "Sine",
    prefix: "SIN",
    category: "Math & Control",
    pins: [{ name: "out", x: 20, y: 0 }],
    defaultParams: { amp: "1", freq: "50", phase_deg: "0" },
    units: { freq: "Hz", phase_deg: "deg" },
  },
  Add: {
    type: "Add",
    label: "Add",
    shortLabel: "Add",
    prefix: "ADD",
    category: "Math & Control",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: {},
  },
  Sum: {
    type: "Sum",
    label: "Sum (Summer)",
    shortLabel: "Sum",
    prefix: "SUM",
    category: "Math & Control",
    pins: [
      { name: "in0", x: -20, y: 0 },
      { name: "in1", x: 0, y: 20 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { signs: "+-" },
  },
  Subtract: {
    type: "Subtract",
    label: "Subtract",
    shortLabel: "Sub",
    prefix: "SUB",
    category: "Math & Control",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: {},
  },
  Multiply: {
    type: "Multiply",
    label: "Multiply",
    shortLabel: "Mul",
    prefix: "MUL",
    category: "Math & Control",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: {},
  },
  Divide: {
    type: "Divide",
    label: "Divide",
    shortLabel: "Div",
    prefix: "DIV",
    category: "Math & Control",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: {},
  },
  Gain: {
    type: "Gain",
    label: "Gain",
    shortLabel: "Gain",
    prefix: "K",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { k: "1" },
  },
  Integrator: {
    type: "Integrator",
    label: "Integrator",
    shortLabel: "Integ",
    prefix: "INT",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { ki: "100", min: "0", max: "1" },
  },
  Differentiator: {
    type: "Differentiator",
    label: "Differentiator",
    shortLabel: "d/dt",
    prefix: "DIFF",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { kd: "1" },
  },
  PI: {
    type: "PI",
    label: "PI Controller",
    shortLabel: "PI",
    prefix: "PI",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { kp: "0.08", ki: "120", min: "0.05", max: "0.95" },
  },
  Comparator: {
    type: "Comparator",
    label: "Comparator",
    shortLabel: "Comp",
    prefix: "CMP",
    category: "Math & Control",
    pins: [
      { name: "in+", x: -20, y: -10 },
      { name: "in-", x: -20, y: 10 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { v_high: "5", v_low: "0" },
  },
  PWMGate: {
    type: "PWMGate",
    label: "PWM Generator",
    shortLabel: "PWM",
    prefix: "PWM",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { freq: "20k", carrier_min: "0", carrier_max: "1", invert: "0", dead_time: "0" },
    units: { freq: "Hz", dead_time: "s" },
  },
  Limiter: {
    type: "Limiter",
    label: "Limiter",
    shortLabel: "Lim",
    prefix: "LIM",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { min: "-1", max: "1" },
  },
  Abs: {
    type: "Abs",
    label: "Abs",
    shortLabel: "|x|",
    prefix: "ABS",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: {},
  },
  MinMax: {
    type: "MinMax",
    label: "Min / Max",
    shortLabel: "MinMax",
    prefix: "MM",
    category: "Math & Control",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { mode: "max" },
  },
  Sqrt: {
    type: "Sqrt",
    label: "Sqrt",
    shortLabel: "√x",
    prefix: "SQRT",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: {},
  },
  LowPassFilter: {
    type: "LowPassFilter",
    label: "Low-Pass Filter",
    shortLabel: "LPF",
    prefix: "LPF",
    category: "Math & Control",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { fc: "1k" },
    units: { fc: "Hz" },
  },
  PLL: {
    type: "PLL",
    label: "3-Phase PLL",
    shortLabel: "PLL",
    prefix: "PLL",
    category: "Math & Control",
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
    label: "Clarke-Park (abc/dq0)",
    shortLabel: "dq0",
    prefix: "CP",
    category: "Math & Control",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
      { name: "theta", x: 0, y: 40 },
      { name: "d", x: 40, y: -20 },
      { name: "q", x: 40, y: 20 },
    ],
    defaultParams: {},
  },
  InvPark: {
    type: "InvPark",
    label: "Inverse Park (dq0/abc)",
    shortLabel: "abc",
    prefix: "IPK",
    category: "Math & Control",
    pins: [
      { name: "d", x: -40, y: -20 },
      { name: "q", x: -40, y: 20 },
      { name: "theta", x: 0, y: 40 },
      { name: "a", x: 40, y: -20 },
      { name: "b", x: 40, y: 0 },
      { name: "c", x: 40, y: 20 },
    ],
    defaultParams: {},
  },
  CustomBlock: {
    type: "CustomBlock",
    label: "Custom Expression f(x)",
    shortLabel: "f(x)",
    prefix: "CB",
    category: "Math & Control",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { expr: "in0 - in1" },
  },

  // === 6. Digital & Logic ===
  AndGate: {
    type: "AndGate",
    label: "AND Gate",
    shortLabel: "AND",
    prefix: "AND",
    category: "Digital & Logic",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  OrGate: {
    type: "OrGate",
    label: "OR Gate",
    shortLabel: "OR",
    prefix: "OR",
    category: "Digital & Logic",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  XorGate: {
    type: "XorGate",
    label: "XOR Gate",
    shortLabel: "XOR",
    prefix: "XOR",
    category: "Digital & Logic",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  NotGate: {
    type: "NotGate",
    label: "NOT Gate",
    shortLabel: "NOT",
    prefix: "NOT",
    category: "Digital & Logic",
    pins: [
      { name: "a", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  NandGate: {
    type: "NandGate",
    label: "NAND Gate",
    shortLabel: "NAND",
    prefix: "NAND",
    category: "Digital & Logic",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  NorGate: {
    type: "NorGate",
    label: "NOR Gate",
    shortLabel: "NOR",
    prefix: "NOR",
    category: "Digital & Logic",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  XnorGate: {
    type: "XnorGate",
    label: "XNOR Gate",
    shortLabel: "XNOR",
    prefix: "XNOR",
    category: "Digital & Logic",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  Counter8Bit: {
    type: "Counter8Bit",
    label: "8-Bit Counter",
    shortLabel: "CNT8",
    prefix: "CNT",
    category: "Digital & Logic",
    pins: [
      { name: "clk", x: -40, y: -20 },
      { name: "rst", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  DFlipFlop: {
    type: "DFlipFlop",
    label: "D Flip-Flop",
    shortLabel: "DFF",
    prefix: "DFF",
    category: "Digital & Logic",
    pins: [
      { name: "d", x: -40, y: -20 },
      { name: "clk", x: -40, y: 0 },
      { name: "rst", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  SRLatch: {
    type: "SRLatch",
    label: "SR Latch",
    shortLabel: "SR",
    prefix: "SR",
    category: "Digital & Logic",
    pins: [
      { name: "s", x: -40, y: -20 },
      { name: "r", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5", v_high: "1.0" },
  },
  Multiplexer: {
    type: "Multiplexer",
    label: "Multiplexer",
    shortLabel: "MUX",
    prefix: "MUX",
    category: "Digital & Logic",
    pins: [
      { name: "in0", x: -40, y: -20 },
      { name: "in1", x: -40, y: 0 },
      { name: "sel", x: -40, y: 20 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { v_th: "0.5" },
  },
  DeadTime: {
    type: "DeadTime",
    label: "Dead-Time / Edge Detector",
    shortLabel: "DeadT",
    prefix: "DT",
    category: "Digital & Logic",
    pins: [
      { name: "sig", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { t_dead: "1u", mode: "both", v_th: "0.5", v_high: "1.0" },
    units: { t_dead: "s" },
  },

  // === 7. Motors & Mechanical ===
  DCMotor: {
    type: "DCMotor",
    label: "DC Motor",
    shortLabel: "DCM",
    prefix: "DCM",
    category: "Motors & Mechanical",
    pins: [
      { name: "pos", x: -40, y: -20 },
      { name: "neg", x: -40, y: 20 },
      { name: "shaft", x: 40, y: 0 },
    ],
    defaultParams: {
      ra: "0.5",
      la: "2m",
      ke: "0.1",
      kt: "0.1",
      j: "0.002",
      b: "0.001",
      t_load: "0",
    },
    units: { ra: "Ω", la: "H", t_load: "N·m" },
  },
  PMSM: {
    type: "PMSM",
    label: "PMSM Motor",
    shortLabel: "PMSM",
    prefix: "M",
    category: "Motors & Mechanical",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
      { name: "shaft", x: 40, y: 0 },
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
    label: "Induction Motor",
    shortLabel: "IM",
    prefix: "IM",
    category: "Motors & Mechanical",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
      { name: "shaft", x: 40, y: 0 },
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
    label: "BLDC Motor",
    shortLabel: "BLDC",
    prefix: "BLDC",
    category: "Motors & Mechanical",
    pins: [
      { name: "a", x: -40, y: -20 },
      { name: "b", x: -40, y: 0 },
      { name: "c", x: -40, y: 20 },
      { name: "shaft", x: 40, y: 0 },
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
  MechanicalLoad: {
    type: "MechanicalLoad",
    label: "Mechanical Load",
    shortLabel: "Load",
    prefix: "ML",
    category: "Motors & Mechanical",
    pins: [
      { name: "shaft_in", x: -40, y: 0 },
      { name: "ext_torque", x: 0, y: 40 },
    ],
    defaultParams: { mode: "constant", t_const: "0.5", b_viscous: "0.002", k_quad: "1e-4" },
    units: { t_const: "N·m" },
  },
  Inertia: {
    type: "Inertia",
    label: "Inertia / Flywheel",
    shortLabel: "Inertia",
    prefix: "J",
    category: "Motors & Mechanical",
    pins: [
      { name: "shaft_a", x: -40, y: 0 },
      { name: "shaft_b", x: 40, y: 0 },
    ],
    defaultParams: { j: "0.01", b: "0" },
    units: { j: "kg·m²" },
  },
  Gearbox: {
    type: "Gearbox",
    label: "Gearbox",
    shortLabel: "Gear",
    prefix: "GB",
    category: "Motors & Mechanical",
    pins: [
      { name: "shaft_in", x: -40, y: 0 },
      { name: "shaft_out", x: 40, y: 0 },
    ],
    defaultParams: { ratio: "5", efficiency: "0.95" },
  },
  SpeedTorqueSensor: {
    type: "SpeedTorqueSensor",
    label: "Speed / Torque Sensor",
    shortLabel: "Sens",
    prefix: "ST",
    category: "Motors & Mechanical",
    pins: [
      { name: "shaft_in", x: -40, y: 0 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: { quantity: "rpm" },
  },
  Encoder: {
    type: "Encoder",
    label: "Quadrature Encoder",
    shortLabel: "Enc",
    prefix: "ENC",
    category: "Motors & Mechanical",
    pins: [
      { name: "shaft_in", x: -40, y: 0 },
      { name: "a", x: 40, y: -20 },
      { name: "b", x: 40, y: 0 },
      { name: "z", x: 40, y: 20 },
    ],
    defaultParams: { ppr: "100", v_high: "5" },
    units: { v_high: "V" },
  },

  // === 8. Probes & Ground ===
  VoltageProbe: {
    type: "VoltageProbe",
    label: "Voltage Probe",
    shortLabel: "V-Probe",
    prefix: "VP",
    category: "Probes & Ground",
    pins: [{ name: "p", x: 0, y: 20 }],
    defaultParams: { Name: "V1" },
  },
  DiffVoltageProbe: {
    type: "DiffVoltageProbe",
    label: "Differential Voltage Probe",
    shortLabel: "V-Diff",
    prefix: "VD",
    category: "Probes & Ground",
    pins: [
      { name: "+", x: -20, y: 0 },
      { name: "-", x: 20, y: 0 },
    ],
    defaultParams: { Name: "Vdiff1" },
  },
  CurrentProbe: {
    type: "CurrentProbe",
    label: "Current Probe",
    shortLabel: "I-Probe",
    prefix: "IP",
    category: "Probes & Ground",
    pins: [
      { name: "in", x: -20, y: 0 },
      { name: "out", x: 20, y: 0 },
    ],
    defaultParams: { Name: "I1" },
  },
  Ground: {
    type: "Ground",
    label: "Ground (GND)",
    shortLabel: "GND",
    prefix: "GND",
    category: "Probes & Ground",
    pins: [{ name: "gnd", x: 0, y: -20 }],
    defaultParams: {},
  },
  IsolatedGround: {
    type: "IsolatedGround",
    label: "Isolated Ground (GNDn)",
    shortLabel: "GNDn",
    prefix: "GNDN",
    category: "Probes & Ground",
    pins: [{ name: "gnd", x: 0, y: -20 }],
    defaultParams: { net: "gnd1" },
  },
  NetLabel: {
    type: "NetLabel",
    label: "Net Label",
    shortLabel: "Label",
    prefix: "NET",
    category: "Probes & Ground",
    pins: [{ name: "p", x: 0, y: 0 }],
    defaultParams: { Net: "" },
  },

  // === 9. MCU & System ===
  MCU: {
    type: "MCU",
    label: "Microcontroller (MCU)",
    shortLabel: "MCU",
    prefix: "MCU",
    category: "MCU & System",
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
    label: "Simulation Control",
    shortLabel: "SimCtrl",
    prefix: "SIM",
    category: "MCU & System",
    pins: [],
    defaultParams: { dt: "1u", T_total: "10m", Solver: "tr_bdf2" },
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
    category: "MCU & System",
    pins: [
      { name: "in", x: -40, y: 0 },
      { name: "out", x: 40, y: 0 },
    ],
    defaultParams: {},
  };
}

export const ELEMENT_BAR_ITEMS: ComponentType[] = [
  "Ground",
  "IsolatedGround",
  "Resistor",
  "Inductor",
  "Capacitor",
  "Transformer",
  "DCSource",
  "ACSource",
  "SquareVoltageSource",
  "Constant",
  "VoltageProbe",
  "DiffVoltageProbe",
  "CurrentProbe",
  "NetLabel",
];

export const LIB_TREE_DATA: Array<{ name: LibraryCategory; items: ComponentType[] }> = [
  { name: "Passive", items: ["Resistor", "Inductor", "Capacitor", "Transformer"] },
  { name: "Switches", items: ["IdealSwitch", "MOSFET", "IGBT", "Relay", "Thyristor", "TRIAC", "Optocoupler", "BJT"] },
  { name: "Active & Semiconductors", items: ["OpAmp", "VoltageRegulator", "IdealDiode", "ZenerDiode"] },
  {
    name: "Sources",
    items: [
      "DCSource",
      "ACSource",
      "DCCurrentSource",
      "SquareVoltageSource",
      "SawtoothVoltageSource",
      "MultiStepVoltageSource",
      "VoltageNoiseSource",
      "CurrentNoiseSource",
      "Battery",
      "PVPanel",
    ],
  },
  {
    name: "Math & Control",
    items: [
      "Constant",
      "SineSource",
      "Add",
      "Sum",
      "Subtract",
      "Multiply",
      "Divide",
      "Gain",
      "Integrator",
      "Differentiator",
      "PI",
      "Comparator",
      "PWMGate",
      "Limiter",
      "Abs",
      "MinMax",
      "Sqrt",
      "LowPassFilter",
      "PLL",
      "ClarkePark",
      "InvPark",
      "CustomBlock",
    ],
  },
  {
    name: "Digital & Logic",
    items: [
      "AndGate",
      "OrGate",
      "XorGate",
      "NotGate",
      "NandGate",
      "NorGate",
      "XnorGate",
      "Counter8Bit",
      "DFlipFlop",
      "SRLatch",
      "Multiplexer",
      "DeadTime",
    ],
  },
  {
    name: "Motors & Mechanical",
    items: [
      "DCMotor",
      "PMSM",
      "InductionMotor",
      "BLDC",
      "MechanicalLoad",
      "Inertia",
      "Gearbox",
      "SpeedTorqueSensor",
      "Encoder",
    ],
  },
  {
    name: "Probes & Ground",
    items: ["VoltageProbe", "DiffVoltageProbe", "CurrentProbe", "Ground", "IsolatedGround", "NetLabel"],
  },
  { name: "MCU & System", items: ["MCU", "SimControl"] },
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
  params?: Record<string, ParamValue>,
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

      // Right-side mechanical shaft stub (V1.3.0)
      ctx.beginPath();
      ctx.moveTo(24, 0);
      ctx.lineTo(40, 0);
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
    case "DCMotor": {
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-16, -20);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-16, 20);
      ctx.moveTo(24, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(2, 0, 22, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = colors.text;
      ctx.font = "bold 12px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("M", 2, -5);
      ctx.fillStyle = colors.param;
      ctx.font = "bold 8.5px Consolas, monospace";
      ctx.fillText("DC", 2, 9);
      break;
    }
    case "Battery": {
      ctx.beginPath();
      ctx.moveTo(0, -40);
      ctx.lineTo(0, -10);
      ctx.moveTo(0, 10);
      ctx.lineTo(0, 40);
      ctx.moveTo(16, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      // Multi-cell battery plates
      ctx.beginPath();
      ctx.moveTo(-14, -10);
      ctx.lineTo(14, -10);
      ctx.moveTo(-8, -3);
      ctx.lineTo(8, -3);
      ctx.moveTo(-14, 4);
      ctx.lineTo(14, 4);
      ctx.moveTo(-8, 10);
      ctx.lineTo(8, 10);
      ctx.stroke();
      ctx.fillStyle = colors.param;
      ctx.font = "bold 7.5px Consolas, monospace";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText("SOC", 18, -7);
      break;
    }
    case "PVPanel": {
      ctx.beginPath();
      ctx.moveTo(0, -40);
      ctx.lineTo(0, -20);
      ctx.moveTo(0, 20);
      ctx.lineTo(0, 40);
      ctx.stroke();
      ctx.fillRect(-18, -20, 36, 40);
      ctx.strokeRect(-18, -20, 36, 40);
      // Solar grid + light arrows
      ctx.beginPath();
      ctx.moveTo(-18, 0);
      ctx.lineTo(18, 0);
      ctx.moveTo(0, -20);
      ctx.lineTo(0, 20);
      ctx.moveTo(-30, -14);
      ctx.lineTo(-21, -7);
      ctx.moveTo(-30, -4);
      ctx.lineTo(-21, 3);
      ctx.stroke();
      ctx.fillStyle = colors.text;
      ctx.font = "bold 8.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("PV", 0, -9);
      break;
    }
    case "MechanicalLoad": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-24, 0);
      ctx.moveTo(0, 22);
      ctx.lineTo(0, 40);
      ctx.stroke();
      ctx.fillRect(-24, -22, 48, 44);
      ctx.strokeRect(-24, -22, 48, 44);
      ctx.fillStyle = colors.text;
      ctx.font = "bold 9px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("LOAD", 0, -4);
      ctx.fillStyle = colors.param;
      ctx.font = "8px Consolas, monospace";
      ctx.fillText("T_L", 0, 9);
      break;
    }
    case "Inertia": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-18, 0);
      ctx.moveTo(18, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(0, 0, 18, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = colors.text;
      ctx.font = "bold 12px Georgia, serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("J", 0, 1);
      break;
    }
    case "Gearbox": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-22, 0);
      ctx.moveTo(22, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(-10, 0, 12, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(12, 0, 10, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = colors.text;
      ctx.font = "bold 8px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("N:1", 0, 0);
      break;
    }
    case "SpeedTorqueSensor": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-24, 0);
      ctx.moveTo(24, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      ctx.fillRect(-24, -18, 48, 36);
      ctx.strokeRect(-24, -18, 48, 36);
      ctx.fillStyle = colors.text;
      ctx.font = "bold 8.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("ω / T", 0, -4);
      ctx.fillStyle = colors.param;
      ctx.font = "8px Consolas, monospace";
      ctx.fillText(String(params?.quantity ?? "rpm").toUpperCase(), 0, 8);
      break;
    }
    case "Encoder": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-26, 0);
      ctx.moveTo(26, -20);
      ctx.lineTo(40, -20);
      ctx.moveTo(26, 0);
      ctx.lineTo(40, 0);
      ctx.moveTo(26, 20);
      ctx.lineTo(40, 20);
      ctx.stroke();
      ctx.fillRect(-26, -26, 52, 52);
      ctx.strokeRect(-26, -26, 52, 52);
      ctx.fillStyle = colors.text;
      ctx.font = "bold 8.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("ENC", -4, 0);
      ctx.fillStyle = colors.param;
      ctx.font = "7.5px Consolas, monospace";
      ctx.textAlign = "right";
      ctx.fillText("A", 23, -18);
      ctx.fillText("B", 23, 0);
      ctx.fillText("Z", 23, 18);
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
        ctx.moveTo(28, -20);
        ctx.lineTo(40, -20);
        ctx.moveTo(28, 0);
        ctx.lineTo(40, 0);
        ctx.moveTo(28, 20);
        ctx.lineTo(40, 20);
      } else if (type === "ClarkePark") {
        ctx.moveTo(-40, -20);
        ctx.lineTo(-28, -20);
        ctx.moveTo(-40, 0);
        ctx.lineTo(-28, 0);
        ctx.moveTo(-40, 20);
        ctx.lineTo(-28, 20);
        ctx.moveTo(0, 26);
        ctx.lineTo(0, 40);
        ctx.moveTo(28, -20);
        ctx.lineTo(40, -20);
        ctx.moveTo(28, 20);
        ctx.lineTo(40, 20);
      } else {
        ctx.moveTo(-40, -20);
        ctx.lineTo(-28, -20);
        ctx.moveTo(-40, 0);
        ctx.lineTo(-28, 0);
        ctx.moveTo(-40, 20);
        ctx.lineTo(-28, 20);
        ctx.moveTo(28, 0);
        ctx.lineTo(40, 0);
      }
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
    case "IsolatedGround": {
      ctx.beginPath();
      ctx.moveTo(0, -20);
      ctx.lineTo(0, -2);
      ctx.moveTo(-11, -2);
      ctx.lineTo(11, -2);
      ctx.lineTo(0, 11);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
      const netLbl = String(params?.net ?? "gnd1").trim() || "gnd1";
      ctx.fillStyle = colors.param;
      ctx.font = "600 8.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      ctx.fillText(netLbl, 0, 13);
      break;
    }
    case "ZenerDiode": {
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
      ctx.beginPath();
      ctx.moveTo(-13, -6);
      ctx.lineTo(-10, -10);
      ctx.lineTo(10, -10);
      ctx.lineTo(13, -14);
      ctx.stroke();
      break;
    }
    case "BJT": {
      const isPnp = String(params?.polarity ?? "NPN").toUpperCase() === "PNP";
      ctx.beginPath();
      ctx.arc(4, 0, 20, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      // Base lead & bar
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-4, 0);
      ctx.moveTo(-4, -12);
      ctx.lineTo(-4, 12);
      // Collector lead
      ctx.moveTo(-4, -6);
      ctx.lineTo(20, -22);
      ctx.lineTo(20, -40);
      // Emitter lead
      ctx.moveTo(-4, 6);
      ctx.lineTo(20, 22);
      ctx.lineTo(20, 40);
      ctx.stroke();
      // Emitter arrow (outward for NPN, inward for PNP)
      ctx.fillStyle = colors.stroke;
      ctx.beginPath();
      if (isPnp) {
        ctx.moveTo(1, 9);
        ctx.lineTo(9, 10);
        ctx.lineTo(5, 16);
      } else {
        ctx.moveTo(14, 18);
        ctx.lineTo(6, 17);
        ctx.lineTo(10, 11);
      }
      ctx.closePath();
      ctx.fill();
      break;
    }
    case "OpAmp": {
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-22, -20);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-22, 20);
      ctx.moveTo(24, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(-22, -28);
      ctx.lineTo(24, 0);
      ctx.lineTo(-22, 28);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = colors.text;
      ctx.font = "bold 11px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("+", -13, -12);
      ctx.fillText("-", -13, 12);
      break;
    }
    case "VoltageRegulator": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-26, 0);
      ctx.moveTo(26, 0);
      ctx.lineTo(40, 0);
      ctx.moveTo(0, 20);
      ctx.lineTo(0, 40);
      ctx.stroke();
      ctx.fillRect(-26, -20, 52, 40);
      ctx.strokeRect(-26, -20, 52, 40);
      ctx.fillStyle = colors.text;
      ctx.font = "bold 9px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("VREG", 0, -4);
      ctx.font = "8px Consolas, monospace";
      ctx.fillStyle = colors.param;
      ctx.fillText("IN  OUT", 0, 9);
      break;
    }
    case "Relay": {
      ctx.fillRect(-26, -26, 52, 52);
      ctx.strokeRect(-26, -26, 52, 52);
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-26, -20);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-26, 20);
      ctx.moveTo(26, -20);
      ctx.lineTo(40, -20);
      ctx.moveTo(26, 0);
      ctx.lineTo(40, 0);
      ctx.moveTo(26, 20);
      ctx.lineTo(40, 20);
      ctx.stroke();
      // Coil box on left + switch blade on right
      ctx.strokeRect(-20, -14, 12, 28);
      ctx.beginPath();
      ctx.moveTo(26, 0);
      ctx.lineTo(6, -12);
      ctx.stroke();
      break;
    }
    case "Thyristor":
    case "TRIAC": {
      ctx.beginPath();
      ctx.moveTo(-40, 0);
      ctx.lineTo(-10, 0);
      ctx.moveTo(10, 0);
      ctx.lineTo(40, 0);
      ctx.moveTo(0, 20);
      ctx.lineTo(10, 8);
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(-10, -11);
      ctx.lineTo(-10, 11);
      ctx.lineTo(10, 0);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(10, -11);
      ctx.lineTo(10, 11);
      ctx.stroke();
      if (type === "TRIAC") {
        ctx.beginPath();
        ctx.moveTo(10, -11);
        ctx.lineTo(-10, -11);
        ctx.stroke();
      }
      break;
    }
    case "Optocoupler": {
      ctx.fillRect(-26, -26, 52, 52);
      ctx.strokeRect(-26, -26, 52, 52);
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-26, -20);
      ctx.moveTo(-40, 20);
      ctx.lineTo(-26, 20);
      ctx.moveTo(26, -20);
      ctx.lineTo(40, -20);
      ctx.moveTo(26, 20);
      ctx.lineTo(40, 20);
      ctx.stroke();
      ctx.fillStyle = colors.text;
      ctx.font = "bold 8.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("OPTO", 0, 0);
      break;
    }
    case "DCCurrentSource":
    case "CurrentNoiseSource":
    case "VoltageNoiseSource":
    case "SquareVoltageSource":
    case "SawtoothVoltageSource":
    case "MultiStepVoltageSource": {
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
      if (type === "DCCurrentSource") {
        ctx.moveTo(0, 9);
        ctx.lineTo(0, -9);
        ctx.moveTo(-4, -4);
        ctx.lineTo(0, -9);
        ctx.lineTo(4, -4);
      } else if (type === "SquareVoltageSource") {
        ctx.moveTo(-9, 5);
        ctx.lineTo(-9, -5);
        ctx.lineTo(0, -5);
        ctx.lineTo(0, 5);
        ctx.lineTo(9, 5);
        ctx.lineTo(9, -5);
      } else if (type === "SawtoothVoltageSource") {
        ctx.moveTo(-9, 5);
        ctx.lineTo(0, -6);
        ctx.lineTo(0, 5);
        ctx.lineTo(9, -6);
      } else if (type === "MultiStepVoltageSource") {
        ctx.moveTo(-9, 6);
        ctx.lineTo(-3, 6);
        ctx.lineTo(-3, 0);
        ctx.lineTo(3, 0);
        ctx.lineTo(3, -6);
        ctx.lineTo(9, -6);
      } else {
        // Noise source zigzag
        ctx.moveTo(-9, 2);
        ctx.lineTo(-5, -6);
        ctx.lineTo(-1, 5);
        ctx.lineTo(3, -5);
        ctx.lineTo(7, 4);
        ctx.lineTo(10, -2);
      }
      ctx.stroke();
      break;
    }
    case "Differentiator":
    case "Limiter":
    case "Abs":
    case "Sqrt":
    case "LowPassFilter":
    case "NotGate":
    case "DeadTime": {
      ctx.beginPath();
      ctx.moveTo(-20, 0);
      ctx.lineTo(-14, 0);
      ctx.moveTo(14, 0);
      ctx.lineTo(20, 0);
      ctx.stroke();
      ctx.fillRect(-14, -14, 28, 28);
      ctx.strokeRect(-14, -14, 28, 28);
      ctx.fillStyle = colors.text;
      ctx.font = "bold 8.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      const lbl =
        type === "Differentiator"
          ? "d/dt"
          : type === "Limiter"
          ? "LIM"
          : type === "Abs"
          ? "|x|"
          : type === "Sqrt"
          ? "√x"
          : type === "LowPassFilter"
          ? "LPF"
          : type === "NotGate"
          ? "NOT"
          : "DT";
      ctx.fillText(lbl, 0, 0);
      break;
    }
    case "Add":
    case "Subtract":
    case "Multiply":
    case "Divide":
    case "MinMax":
    case "AndGate":
    case "OrGate":
    case "XorGate":
    case "NandGate":
    case "NorGate":
    case "XnorGate":
    case "Counter8Bit":
    case "SRLatch":
    case "DFlipFlop":
    case "Multiplexer": {
      const isThreeIn = type === "DFlipFlop" || type === "Multiplexer";
      ctx.beginPath();
      ctx.moveTo(-40, -20);
      ctx.lineTo(-26, -20);
      if (isThreeIn) {
        ctx.moveTo(-40, 0);
        ctx.lineTo(-26, 0);
      }
      ctx.moveTo(-40, 20);
      ctx.lineTo(-26, 20);
      ctx.moveTo(26, 0);
      ctx.lineTo(40, 0);
      ctx.stroke();
      ctx.fillRect(-26, -26, 52, 52);
      ctx.strokeRect(-26, -26, 52, 52);
      ctx.fillStyle = colors.text;
      ctx.font = "bold 9.5px Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      const lblMap: Record<string, string> = {
        Add: "+",
        Subtract: "-",
        Multiply: "×",
        Divide: "÷",
        MinMax: "MIN/MAX",
        AndGate: "AND",
        OrGate: "OR",
        XorGate: "XOR",
        NandGate: "NAND",
        NorGate: "NOR",
        XnorGate: "XNOR",
        Counter8Bit: "CNT8",
        SRLatch: "SR",
        DFlipFlop: "D-FF",
        Multiplexer: "MUX",
      };
      ctx.fillText(lblMap[type] ?? type.slice(0, 5), 0, 0);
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
    case "IsolatedGround":
      return `<line x1="0" y1="-20" x2="0" y2="-4" class="comp-stroke"/>
              <polygon points="-10,-4 10,-4 0,10" class="comp-fill"/>`;
    case "ZenerDiode":
      return `<line x1="0" y1="40" x2="0" y2="10" class="comp-stroke"/>
              <polygon points="-10,10 10,10 0,-10" class="comp-fill"/>
              <polyline points="-13,-6 -10,-10 10,-10 13,-14" class="comp-stroke"/>
              <line x1="0" y1="-10" x2="0" y2="-40" class="comp-stroke"/>`;
    case "BJT":
      return `<circle cx="4" cy="0" r="18" class="comp-fill"/>
              <line x1="-36" y1="0" x2="-4" y2="0" class="comp-stroke"/>
              <line x1="-4" y1="-10" x2="-4" y2="10" class="comp-stroke" stroke-width="2"/>
              <line x1="-4" y1="-5" x2="18" y2="-22" class="comp-stroke"/>
              <line x1="-4" y1="5" x2="18" y2="22" class="comp-stroke"/>`;
    case "OpAmp":
      return `<polygon points="-20,-22 22,0 -20,22" class="comp-fill"/>
              <line x1="-36" y1="-12" x2="-20" y2="-12" class="comp-stroke"/>
              <line x1="-36" y1="12" x2="-20" y2="12" class="comp-stroke"/>
              <line x1="22" y1="0" x2="36" y2="0" class="comp-stroke"/>`;
    case "SquareVoltageSource":
      return `<line x1="0" y1="-40" x2="0" y2="-16" class="comp-stroke"/>
              <circle cx="0" cy="0" r="16" class="comp-fill"/>
              <polyline points="-9,5 -9,-5 0,-5 0,5 9,5 9,-5" class="comp-stroke"/>
              <line x1="0" y1="16" x2="0" y2="40" class="comp-stroke"/>`;
    case "Add":
    case "AndGate":
    case "OrGate":
    case "NotGate":
      return `<rect x="-24" y="-16" width="48" height="32" class="comp-fill"/>
              <text x="0" y="4" text-anchor="middle" font-size="9.5" class="comp-label">${
                type === "Add" ? "+" : type === "AndGate" ? "AND" : type === "OrGate" ? "OR" : "NOT"
              }</text>`;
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
