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
  "V", "v", "Vpk", "v_pk", "v_amp", "v_rms", "Freq", "freq", "Ron", "Roff", "r_on", "r_off",
  "Vf", "v_f", "Vth", "Vce_sat", "duty", "Duty", "amp",
  "phase_deg", "phase", "Phase", "value", "kp", "ki", "k", "min", "max",
  "v_high", "v_low", "carrier_min", "carrier_max", "invert", "dt", "T_total",
]);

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

  const [name, setName] = useState<string>(component.id);
  const [params, setParams] = useState<Record<string, string>>(() => {
    const init: Record<string, string> = {};
    for (const [k, v] of Object.entries(component.params)) {
      init[k] = String(v);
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
    const out: Record<string, ParamValue> = {};
    for (const [k, raw] of Object.entries(params)) {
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

  const keys = Object.keys(component.params).filter((k) => {
    if (component.type === "PWMGate" && (k === "invert" || k === "reverse")) return false;
    return true;
  });
  const boardPinOptions = mcuBoard.startsWith("stm32") ? STM32_PINS : ARDUINO_PINS;

  return (
    <div
      id="prop-dialog"
      className="cad-dialog open"
      style={isMcu || component.type === "CustomBlock" ? { width: "420px" } : undefined}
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
            keys.map((k) => {
              const unit = def.units?.[k];
              const isSolver = component.type === "SimControl" && k === "Solver";
              const isSimDt = component.type === "SimControl" && k === "dt";
              const isCustomExpr = component.type === "CustomBlock" && k === "expr";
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
                    ) : (
                      <input
                        type="text"
                        value={params[k]}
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
            })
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
