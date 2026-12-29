import React, { useState } from "react";
import { getSymbolMeta } from "../symbols/iec_symbols";
import type { ComponentLayout, ElectricalComponent, McuBlock, ParamValue } from "../types/schema";

interface PropertiesDialogProps {
  component: ElectricalComponent;
  layout: ComponentLayout;
  mcuBlock?: McuBlock | null;
  existingProbeNames?: string[];
  onApply: (newId: string, params: Record<string, ParamValue>, display: string[]) => void;
  onApplyMcu?: (mcu: McuBlock) => void;
  onCreateFirmware?: (relPath: string, board: string) => void;
  onOpenInVscode?: (filePath: string) => void;
  onClose: () => void;
}

function parseStrictEngInput(raw: string): number | null {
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

const STRICT_POSITIVE_PARAMS: Record<string, ReadonlySet<string>> = {
  Resistor: new Set(["R", "r"]),
  Inductor: new Set(["L", "l"]),
  Capacitor: new Set(["C", "c"]),
  ACSource: new Set(["Freq", "freq"]),
  SineSource: new Set(["freq", "Freq"]),
  PWMGate: new Set(["freq", "Freq"]),
  SimControl: new Set(["dt", "T_total"]),
};

const STRICT_NUMERIC_PARAMS: ReadonlySet<string> = new Set([
  "V", "v", "Vpk", "vpk", "v_pk", "v_peak", "v_amp", "v_rms", "i_rms", "i_dc", "Freq", "freq", "Ron", "Roff", "r_on", "r_off",
  "Vf", "v_f", "v_z", "r_z", "Vth", "v_th", "v_high", "v_low", "Vce_sat", "v_ce_sat", "v_be_on", "beta",
  "duty", "Duty", "delay", "offset", "amp", "phase_deg", "phase", "Phase", "value", "kp", "ki", "kd", "k",
  "min", "max", "fc", "t_dead", "dead_time", "carrier_min", "carrier_max", "invert", "dt", "T_total",
  "tempco", "r_th", "t_amb", "dcr", "i_0", "i_sat", "c_p", "core_loss_k", "esr", "esl", "r_leak", "v_0", "dc_bias_k",
  "t_on", "t_off", "r_snubber", "v_f_body", "c_iss", "c_oss", "c_rss", "r_on_tempco",
  "v_f_diode", "t_tail", "e_on_mj", "e_off_mj", "v_coil_on", "v_coil_off", "r_coil", "l_coil", "t_operate", "t_release",
  "i_hold", "i_latch", "r_in", "ctr", "v_a", "r_b", "r_c", "r_e", "c_be", "c_bc",
  "gain", "v_sat_pos", "v_sat_neg", "r_out", "v_out", "v_dropout", "i_limit",
  "ra", "la", "ke", "kt", "j", "b", "t_load", "v_oc", "r_int", "capacity_ah", "soc_init",
  "i_sc", "v_mp", "i_mp", "irradiance", "temp_c", "t_const", "b_viscous", "k_quad", "ratio", "efficiency", "ppr",
]);

/**
 * V1.1.0 Level 2 (Real Physics) parameter defaults per component type (no over-rating warnings).
 */
const LEVEL2_EXTRA_PARAMS: Record<string, Array<{ key: string; defaultVal: string; unit?: string }>> = {
  Resistor: [
    { key: "tempco", defaultVal: "0.0005", unit: "1/°C" },
    { key: "r_th", defaultVal: "50", unit: "°C/W" },
    { key: "t_amb", defaultVal: "25", unit: "°C" },
  ],
  Inductor: [
    { key: "dcr", defaultVal: "20m", unit: "Ω" },
    { key: "i_0", defaultVal: "0", unit: "A" },
    { key: "i_sat", defaultVal: "20", unit: "A" },
    { key: "c_p", defaultVal: "10p", unit: "F" },
    { key: "core_loss_k", defaultVal: "0.01" },
  ],
  Capacitor: [
    { key: "esr", defaultVal: "20m", unit: "Ω" },
    { key: "esl", defaultVal: "5n", unit: "H" },
    { key: "r_leak", defaultVal: "10M", unit: "Ω" },
    { key: "v_0", defaultVal: "0", unit: "V" },
    { key: "dc_bias_k", defaultVal: "0.002" },
  ],
  IdealSwitch: [
    { key: "t_on", defaultVal: "20n", unit: "s" },
    { key: "t_off", defaultVal: "20n", unit: "s" },
    { key: "r_snubber", defaultVal: "1k", unit: "Ω" },
  ],
  MOSFET: [
    { key: "v_f_body", defaultVal: "0.7", unit: "V" },
    { key: "c_iss", defaultVal: "1.5n", unit: "F" },
    { key: "c_oss", defaultVal: "300p", unit: "F" },
    { key: "c_rss", defaultVal: "100p", unit: "F" },
    { key: "r_on_tempco", defaultVal: "0.005", unit: "1/°C" },
  ],
  IGBT: [
    { key: "v_f_diode", defaultVal: "1.2", unit: "V" },
    { key: "t_tail", defaultVal: "200n", unit: "s" },
    { key: "e_on_mj", defaultVal: "0.5", unit: "mJ" },
    { key: "e_off_mj", defaultVal: "0.4", unit: "mJ" },
  ],
  Relay: [
    { key: "r_coil", defaultVal: "100", unit: "Ω" },
    { key: "l_coil", defaultVal: "10m", unit: "H" },
    { key: "t_operate", defaultVal: "5m", unit: "s" },
    { key: "t_release", defaultVal: "3m", unit: "s" },
  ],
  Thyristor: [
    { key: "v_f", defaultVal: "1.1", unit: "V" },
    { key: "i_latch", defaultVal: "20m", unit: "A" },
  ],
  TRIAC: [
    { key: "v_f", defaultVal: "1.1", unit: "V" },
    { key: "i_latch", defaultVal: "20m", unit: "A" },
  ],
  BJT: [
    { key: "v_a", defaultVal: "100", unit: "V" },
    { key: "r_b", defaultVal: "10", unit: "Ω" },
    { key: "r_c", defaultVal: "1", unit: "Ω" },
    { key: "r_e", defaultVal: "0.5", unit: "Ω" },
    { key: "c_be", defaultVal: "10p", unit: "F" },
    { key: "c_bc", defaultVal: "5p", unit: "F" },
  ],
};

function parseStepsString(raw: string): Array<[string, string]> {
  const rows: Array<[string, string]> = [];
  for (const part of raw.split(",")) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const [t, v] = trimmed.split(":");
    if (t !== undefined && v !== undefined) {
      rows.push([t.trim(), v.trim()]);
    }
  }
  return rows.length > 0 ? rows : [["0", "0"], ["0.002", "12"]];
}

const ARDUINO_PINS = [
  "A0", "A1", "A2", "A3", "A4", "A5",
  "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "D11", "D12", "D13",
];
const STM32_PINS = [
  "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7",
  "PA8", "PA9", "PA10", "PA11", "PA12", "PA13", "PA14", "PA15",
  "PB0", "PB1", "PB3", "PB4", "PB5", "PB6", "PB7", "PB8", "PB9", "PB10", "PB11",
];

export const PropertiesDialog: React.FC<PropertiesDialogProps> = ({
  component,
  layout,
  mcuBlock,
  existingProbeNames = [],
  onApply,
  onApplyMcu,
  onCreateFirmware,
  onOpenInVscode,
  onClose,
}) => {
  const def = getSymbolMeta(component.type);
  const isMcu = component.type === "MCU";
  const isMultiStep = component.type === "MultiStepVoltageSource";
  const level2Spec = LEVEL2_EXTRA_PARAMS[component.type];

  const [name, setName] = useState<string>(component.id);
  const [modelLevel, setModelLevel] = useState<"1" | "2">(
    String(component.params.model_level ?? "1") === "2" ? "2" : "1",
  );
  const [stepRows, setStepRows] = useState<Array<[string, string]>>(() =>
    isMultiStep ? parseStepsString(String(component.params.steps ?? "0:0, 0.002:12, 0.005:24")) : [],
  );
  const [params, setParams] = useState<Record<string, string>>(() => {
    const init: Record<string, string> = {};
    for (const [k, v] of Object.entries(component.params)) {
      init[k] = String(v);
    }
    if (level2Spec) {
      for (const spec of level2Spec) {
        if (init[spec.key] === undefined) init[spec.key] = spec.defaultVal;
      }
    }
    return init;
  });
  const [displaySet, setDisplaySet] = useState<Set<string>>(() => new Set(layout.display));
  const [errors, setErrors] = useState<Record<string, string>>({});

  // MCU-specific state
  const [mcuBoard, setMcuBoard] = useState<string>(mcuBlock?.board ?? "arduino_uno");
  const [mcuSourceMode, setMcuSourceMode] = useState<"external" | "embedded">(
    mcuBlock?.firmware ? "external" : mcuBlock?.code !== null && mcuBlock?.code !== undefined ? "embedded" : "external",
  );
  const [mcuFirmware, setMcuFirmware] = useState<string>(
    mcuBlock?.firmware ?? String(component.params.File ?? "firmware/buck_pid.cpp"),
  );
  const [mcuTickHz, setMcuTickHz] = useState<string>(String(mcuBlock?.tick_hz ?? 20000));
  const [mcuVref, setMcuVref] = useState<string>(
    String(mcuBlock?.vref ?? (mcuBlock?.board === "stm32f103" ? 3.3 : 5.0)),
  );
  const [mcuPins, setMcuPins] = useState<Array<[string, string]>>(() => {
    const entries = Object.entries(mcuBlock?.pins ?? { A0: "vout", D9: "gate1" });
    return entries.length > 0 ? entries : [["A0", "vout"], ["D9", "gate1"]];
  });

  const toggleDisplay = (key: string) => {
    const next = new Set(displaySet);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    setDisplaySet(next);
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const finalId = name.trim() || component.id;

    const nextErrors: Record<string, string> = {};
    if (isMcu && onApplyMcu) {
      const nextTick = Number(mcuTickHz);
      const nextVref = Number(mcuVref);
      if (!mcuTickHz.trim() || !Number.isFinite(nextTick) || nextTick <= 0) {
        nextErrors.mcuTickHz = "Tick Hz must be a valid number > 0.";
      }
      if (!mcuVref.trim() || !Number.isFinite(nextVref) || nextVref <= 0) {
        nextErrors.mcuVref = "Vref must be a valid number > 0.";
      }
      if (Object.keys(nextErrors).length > 0) {
        setErrors(nextErrors);
        return;
      }
      setErrors({});
      const pinsObj: Record<string, string> = {};
      for (const [pin, net] of mcuPins) {
        if (pin.trim() && net.trim()) pinsObj[pin.trim()] = net.trim();
      }
      const updatedMcu: McuBlock = {
        id: finalId,
        board: mcuBoard,
        firmware: mcuSourceMode === "external" ? mcuFirmware.trim() || "firmware/buck_pid.cpp" : null,
        code: mcuSourceMode === "embedded" ? mcuBlock?.code ?? "// Embedded Arduino/STM32 SIL\nvoid setup() {}\nvoid loop() {}\n" : null,
        pins: pinsObj,
        tick_hz: nextTick,
        vref: nextVref,
      };
      onApplyMcu(updatedMcu);
      onApply(
        finalId,
        {
          ...params,
          Board: mcuBoard,
          File: updatedMcu.firmware ?? "embedded",
        },
        Array.from(displaySet),
      );
      return;
    }

    const isProbe =
      component.type === "VoltageProbe" ||
      component.type === "CurrentProbe" ||
      component.type === "DiffVoltageProbe";
    const posSet = STRICT_POSITIVE_PARAMS[component.type];
    const l2KeySet = new Set((level2Spec ?? []).map((s) => s.key));
    const out: Record<string, ParamValue> = {};
    if (level2Spec) {
      out.model_level = modelLevel;
    }
    if (isMultiStep) {
      const serialized = stepRows
        .filter(([t, v]) => t.trim() !== "" && v.trim() !== "")
        .map(([t, v]) => `${t.trim()}:${v.trim()}`)
        .join(", ");
      out.steps = serialized || "0:0";
    }
    for (const [k, raw] of Object.entries(params)) {
      if (k === "model_level") continue;
      if (isMultiStep && k === "steps") continue;
      if (level2Spec && modelLevel === "1" && l2KeySet.has(k)) continue;
      const trimmed = raw.trim();
      if (isProbe && k === "Name") {
        if (!trimmed) {
          nextErrors[k] = "Probe name cannot be empty.";
        } else if (existingProbeNames.includes(trimmed)) {
          nextErrors[k] = `Probe name "${trimmed}" is already in use.`;
        }
      } else if (posSet?.has(k)) {
        const val = parseStrictEngInput(trimmed);
        if (val === null) {
          nextErrors[k] = `${k} must be a valid numeric value (e.g. 10, 100u, 20k).`;
        } else if (val <= 0) {
          nextErrors[k] = `${k} must be > 0.`;
        } else if (component.type === "SimControl" && k === "dt" && val < 1e-9) {
          nextErrors[k] = "dt must be >= 1n (1e-9s).";
        }
      } else if (STRICT_NUMERIC_PARAMS.has(k)) {
        if (parseStrictEngInput(trimmed) === null) {
          nextErrors[k] = `${k} must be a valid numeric value.`;
        }
      }
      out[k] = trimmed;
    }
    if (Object.keys(nextErrors).length > 0) {
      setErrors(nextErrors);
      return;
    }
    setErrors({});
    onApply(finalId, out, Array.from(displaySet));
  };

  const l2KeySet = new Set((level2Spec ?? []).map((s) => s.key));
  const baseKeys = Object.keys(component.params).filter((k) => {
    if (k === "model_level") return false;
    if (isMultiStep && k === "steps") return false;
    if (l2KeySet.has(k)) return false;
    if (component.type === "PWMGate" && k === "reverse") return false;
    return true;
  });
  // Ensure PWMGate always exposes invert & dead_time in Properties even on older schematics ([V1.3-02])
  if (component.type === "PWMGate") {
    if (!baseKeys.includes("invert")) baseKeys.push("invert");
    if (!baseKeys.includes("dead_time")) baseKeys.push("dead_time");
  }
  const keys =
    level2Spec && modelLevel === "2"
      ? [...baseKeys, ...level2Spec.map((s) => s.key)]
      : baseKeys;
  const l2UnitMap = new Map((level2Spec ?? []).map((s) => [s.key, s.unit]));
  const boardPinOptions = mcuBoard.startsWith("stm32") ? STM32_PINS : ARDUINO_PINS;

  return (
    <div
      id="prop-dialog"
      className="cad-dialog open"
      style={isMcu || isMultiStep || component.type === "CustomBlock" ? { width: "420px" } : undefined}
      onMouseDown={(e) => e.stopPropagation()}
    >
      <div className="dlg-titlebar">
        <span>
          {def.label}: {component.id}
        </span>
        <span className="dlg-close" onClick={onClose} title="Close">
          ×
        </span>
      </div>
      <form onSubmit={handleSubmit}>
        <div className="dlg-body">
          <div className="prop-row">
            <label htmlFor="prop-id">Name:</label>
            <input
              id="prop-id"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
            <span />
          </div>

          {isMcu ? (
            <>
              <div className="prop-row">
                <label>Board:</label>
                <select value={mcuBoard} onChange={(e) => setMcuBoard(e.target.value)}>
                  <option value="arduino_uno">arduino_uno</option>
                  <option value="stm32f103">stm32f103</option>
                </select>
                <span />
              </div>
              <div className="prop-row">
                <label>Source Mode:</label>
                <select
                  value={mcuSourceMode}
                  onChange={(e) => setMcuSourceMode(e.target.value as "external" | "embedded")}
                >
                  <option value="external">External File (VS Code)</option>
                  <option value="embedded">Embedded Single-File</option>
                </select>
                <span />
              </div>
              {mcuSourceMode === "external" && (
                <>
                  <div className="prop-row">
                    <label>Firmware Path:</label>
                    <input
                      type="text"
                      value={mcuFirmware}
                      onChange={(e) => setMcuFirmware(e.target.value)}
                    />
                    <span />
                  </div>
                  <div style={{ display: "flex", gap: "6px", justifyContent: "flex-end" }}>
                    <button
                      type="button"
                      className="cad-btn"
                      onClick={() => onCreateFirmware?.(mcuFirmware, mcuBoard)}
                    >
                      Create External .cpp
                    </button>
                    <button
                      type="button"
                      className="cad-btn"
                      onClick={() => onOpenInVscode?.(mcuFirmware)}
                    >
                      Open in VS Code
                    </button>
                  </div>
                </>
              )}
              <div className="prop-row">
                <label>Tick Hz:</label>
                <input
                  type="number"
                  step="any"
                  value={mcuTickHz}
                  onChange={(e) => {
                    setMcuTickHz(e.target.value);
                    if (errors.mcuTickHz) setErrors((prev) => ({ ...prev, mcuTickHz: "" }));
                  }}
                />
                <span />
              </div>
              {errors.mcuTickHz && <div className="prop-error">{errors.mcuTickHz}</div>}
              <div className="prop-row">
                <label>Vref (V):</label>
                <input
                  type="number"
                  step="any"
                  value={mcuVref}
                  onChange={(e) => {
                    setMcuVref(e.target.value);
                    if (errors.mcuVref) setErrors((prev) => ({ ...prev, mcuVref: "" }));
                  }}
                />
                <span />
              </div>
              {errors.mcuVref && <div className="prop-error">{errors.mcuVref}</div>}
              <div className="mcu-pins-box">
                <div className="mcu-pins-head">
                  <span>Pin Mapping (MCU Pin -&gt; Net)</span>
                  <button
                    type="button"
                    className="cad-btn"
                    style={{ padding: "1px 6px" }}
                    onClick={() => {
                      const usedPins = new Set(mcuPins.map(([p]) => p));
                      const nextPin = boardPinOptions.find((p) => !usedPins.has(p)) ?? boardPinOptions[0];
                      setMcuPins((prev) => [...prev, [nextPin, ""]]);
                    }}
                  >
                    + Pin
                  </button>
                </div>
                {mcuPins.map(([pin, net], idx) => {
                  const pinOpts =
                    pin && !boardPinOptions.includes(pin) ? [pin, ...boardPinOptions] : boardPinOptions;
                  return (
                    <div key={idx} className="mcu-pin-row">
                      <select
                        value={pin || pinOpts[0]}
                        onChange={(e) =>
                          setMcuPins((prev) =>
                            prev.map((p, i) => (i === idx ? [e.target.value, p[1]] : p)),
                          )
                        }
                      >
                        {pinOpts.map((opt) => (
                          <option key={opt} value={opt}>
                            {opt}
                          </option>
                        ))}
                      </select>
                      <span style={{ textAlign: "center" }}>→</span>
                      <input
                        type="text"
                        placeholder="vout / gate1"
                        value={net}
                        onChange={(e) =>
                          setMcuPins((prev) =>
                            prev.map((p, i) => (i === idx ? [p[0], e.target.value] : p)),
                          )
                        }
                      />
                      <button
                        type="button"
                        className="cad-btn"
                        style={{ padding: "1px 5px" }}
                        onClick={() => setMcuPins((prev) => prev.filter((_, i) => i !== idx))}
                      >
                        ×
                      </button>
                    </div>
                  );
                })}
              </div>
            </>
          ) : (
            <>
              {level2Spec && (
                <div className="prop-row">
                  <label htmlFor="prop-model-level">Model Level:</label>
                  <select
                    id="prop-model-level"
                    value={modelLevel}
                    onChange={(e) => setModelLevel(e.target.value === "2" ? "2" : "1")}
                  >
                    <option value="1">Level 1: Ideal</option>
                    <option value="2">Level 2: Real (Physics)</option>
                  </select>
                  <span />
                </div>
              )}

              {isMultiStep && (
                <div className="mcu-pins-box">
                  <div className="mcu-pins-head">
                    <span>Multi-Step Table (Time [s] → Voltage [V])</span>
                    <button
                      type="button"
                      className="cad-btn"
                      style={{ padding: "1px 6px" }}
                      onClick={() => {
                        const lastT = Number(stepRows[stepRows.length - 1]?.[0] ?? "0");
                        const nextT = Number.isFinite(lastT) ? (lastT + 0.002).toFixed(4).replace(/0+$/, "").replace(/\.$/, "") : "0.005";
                        setStepRows((prev) => [...prev, [nextT, "0"]]);
                      }}
                    >
                      + Add Step
                    </button>
                  </div>
                  {stepRows.map(([tVal, vVal], idx) => (
                    <div key={idx} className="mcu-pin-row">
                      <input
                        type="text"
                        placeholder="Time (s)"
                        value={tVal}
                        onChange={(e) =>
                          setStepRows((prev) =>
                            prev.map((row, i) => (i === idx ? [e.target.value, row[1]] : row)),
                          )
                        }
                      />
                      <span style={{ textAlign: "center" }}>→</span>
                      <input
                        type="text"
                        placeholder="Voltage (V)"
                        value={vVal}
                        onChange={(e) =>
                          setStepRows((prev) =>
                            prev.map((row, i) => (i === idx ? [row[0], e.target.value] : row)),
                          )
                        }
                      />
                      <button
                        type="button"
                        className="cad-btn"
                        style={{ padding: "1px 5px" }}
                        disabled={stepRows.length <= 1}
                        onClick={() => setStepRows((prev) => prev.filter((_, i) => i !== idx))}
                      >
                        ×
                      </button>
                    </div>
                  ))}
                </div>
              )}

              {keys.map((k) => {
                const unit = def.units?.[k] ?? l2UnitMap.get(k);
                const isSolver = component.type === "SimControl" && k === "Solver";
                const isSimDt = component.type === "SimControl" && k === "dt";
                const isCustomExpr = component.type === "CustomBlock" && k === "expr";
                const isBjtPolarity = component.type === "BJT" && k === "polarity";
                const isSawMode = component.type === "SawtoothVoltageSource" && k === "mode";
                const isMinMaxMode = component.type === "MinMax" && k === "mode";
                const isDeadTimeMode = component.type === "DeadTime" && k === "mode";
                const isPwmInvert = component.type === "PWMGate" && k === "invert";
                const isMechLoadMode = component.type === "MechanicalLoad" && k === "mode";
                const isSensorQty = component.type === "SpeedTorqueSensor" && k === "quantity";
                return (
                  <React.Fragment key={k}>
                    <div className="prop-row">
                      <label>
                        {k}
                        {unit ? ` (${unit})` : ""}:
                      </label>
                      {isSolver ? (
                        <select
                          value={
                            params[k]?.toLowerCase().includes("euler")
                              ? "backward_euler"
                              : "tr_bdf2"
                          }
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="tr_bdf2">TR-BDF2 (tr_bdf2)</option>
                          <option value="backward_euler">Backward Euler (backward_euler)</option>
                        </select>
                      ) : isPwmInvert ? (
                        <select
                          value={Number(params[k] ?? 0) !== 0 ? "1" : "0"}
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="0">Normal (0)</option>
                          <option value="1">Inverted (1)</option>
                        </select>
                      ) : isMechLoadMode ? (
                        <select
                          value={String(params[k] ?? "constant").toLowerCase()}
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="constant">Constant</option>
                          <option value="linear">Linear (Viscous)</option>
                          <option value="quadratic">Fan / Pump (kω²)</option>
                          <option value="external">External Torque</option>
                        </select>
                      ) : isSensorQty ? (
                        <select
                          value={String(params[k] ?? "rpm").toLowerCase()}
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="rpm">RPM</option>
                          <option value="omega">Omega (rad/s)</option>
                          <option value="theta">Angle (rad)</option>
                          <option value="torque">Torque (N·m)</option>
                        </select>
                      ) : isBjtPolarity ? (
                        <select
                          value={String(params[k] ?? "NPN").toUpperCase() === "PNP" ? "PNP" : "NPN"}
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="NPN">NPN</option>
                          <option value="PNP">PNP</option>
                        </select>
                      ) : isSawMode ? (
                        <select
                          value={String(params[k] ?? "full").toLowerCase() === "half" ? "half" : "full"}
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="full">Full (Sawtooth)</option>
                          <option value="half">Half (Triangle/Ramp)</option>
                        </select>
                      ) : isMinMaxMode ? (
                        <select
                          value={String(params[k] ?? "max").toLowerCase() === "min" ? "min" : "max"}
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="max">Max</option>
                          <option value="min">Min</option>
                        </select>
                      ) : isDeadTimeMode ? (
                        <select
                          value={String(params[k] ?? "both").toLowerCase()}
                          onChange={(e) => setParams({ ...params, [k]: e.target.value })}
                        >
                          <option value="both">Both Edges</option>
                          <option value="rising">Rising Edge</option>
                          <option value="falling">Falling Edge</option>
                        </select>
                      ) : (
                        <input
                          type="text"
                          value={params[k] ?? ""}
                          className={errors[k] ? "input-error" : undefined}
                          style={isCustomExpr ? { fontFamily: "Consolas, monospace" } : undefined}
                          placeholder={isCustomExpr ? "clamp((in1 - in0) * 0.5, 0.05, 0.95)" : undefined}
                          onChange={(e) => {
                            setParams({ ...params, [k]: e.target.value });
                            if (errors[k]) setErrors((prev) => ({ ...prev, [k]: "" }));
                          }}
                        />
                      )}
                      <label className="prop-disp">
                        <input
                          type="checkbox"
                          checked={displaySet.has(k)}
                          onChange={() => toggleDisplay(k)}
                        />
                        Disp
                      </label>
                    </div>
                    {errors[k] && <div className="prop-error">{errors[k]}</div>}
                    {isSimDt && (
                      <div className="prop-hint">Recommended: &lt;= 1/(20*fsw), min 1ns</div>
                    )}
                    {isCustomExpr && (
                      <div className="prop-hint">
                        Vars: in0, in1, t, dt, state | Fn: sin, cos, abs, sqrt, min, max, clamp
                      </div>
                    )}
                  </React.Fragment>
                );
              })}
            </>
          )}
        </div>
        <div className="dlg-footer">
          <button type="submit" className="cad-btn primary">
            OK
          </button>
          <button type="button" className="cad-btn" onClick={onClose}>
            Cancel
          </button>
        </div>
      </form>
    </div>
  );
};
