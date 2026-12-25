import React, { useEffect, useState } from "react";
import type {
  EngineCapabilities,
  LintDiagnostic,
  SerialLogEntry,
  ThermalSummary,
} from "../bridge/engine_client";
import { serializeCircuitJson } from "../canvas/netlist_sync";
import type { RightDockTab } from "../state/ui_store";
import type { CircuitFile } from "../types/schema";
import { CodeEditorPanel } from "./CodeEditorPanel";
import { ThermalPanel } from "./ThermalPanel";

interface RightInspectorDockProps {
  open: boolean;
  activeTab: RightDockTab;
  circuit: CircuitFile;
  diagnostics: LintDiagnostic[];
  serialLogs: SerialLogEntry[];
  thermalSummary: ThermalSummary | null;
  focusCodeLine: number | null;
  capabilities: EngineCapabilities | null;
  externalMcuCode?: string;
  onSwitchTab: (tab: RightDockTab) => void;
  onUpdateMcuCode: (mcuId: string, nextCode: string) => void;
  onUpdateExternalMcuCode?: (filePath: string, nextCode: string) => void;
  onOpenInVscode: (filePath: string) => void;
  onReloadFromDisk: (filePath: string) => void;
  onSaveFile: (filePath: string, content: string) => void;
  onToggleBundleMode: (mcuId: string, code: string) => void;
  onCreateExternalFile: (relPath: string, board: string) => void;
  onClose: () => void;
}

const DEFAULT_MCU_CODE = `// OpenESIM C++ SIL Firmware (Arduino / STM32)
#include <Arduino.h>

float v_ref = 12.0f;
float kp = 0.08f, ki = 120.0f, integ = 0.0f;

void setup() {
  pinMode(9, OUTPUT);     // 20 kHz PWM Gate
  Serial.begin(115200);
}

void loop() {
  float vout = analogRead(A0) * (24.0f / 1023.0f);
  float err  = v_ref - vout;
  integ += err * 50e-6f;
  float duty = constrain(kp * err + ki * integ, 0.05f, 0.95f);
  analogWrite(9, (int)(duty * 255));
}`;

export const RightInspectorDock: React.FC<RightInspectorDockProps> = ({
  open,
  activeTab,
  circuit,
  diagnostics,
  serialLogs,
  thermalSummary,
  focusCodeLine,
  capabilities,
  externalMcuCode,
  onSwitchTab,
  onUpdateMcuCode,
  onUpdateExternalMcuCode,
  onOpenInVscode,
  onReloadFromDisk,
  onSaveFile,
  onToggleBundleMode,
  onCreateExternalFile,
  onClose,
}) => {
  const activeMcu = circuit.mcu?.[0] ?? null;
  const [mcuCode, setMcuCode] = useState<string>(activeMcu?.code ?? (activeMcu ? DEFAULT_MCU_CODE : ""));

  useEffect(() => {
    if (!activeMcu) {
      setMcuCode("");
    } else if (activeMcu.firmware && externalMcuCode !== undefined) {
      setMcuCode(externalMcuCode);
    } else if (activeMcu.code !== null && activeMcu.code !== undefined) {
      setMcuCode(activeMcu.code);
    } else {
      setMcuCode(DEFAULT_MCU_CODE);
    }
  }, [activeMcu?.id, activeMcu?.firmware, activeMcu?.code, externalMcuCode]);

  if (!open) return null;

  const liveJson = activeTab === "json" ? serializeCircuitJson(circuit, true) : "";
  const mcuTabLabel = activeMcu?.firmware
    ? `MCU (${activeMcu.firmware.split(/[\\/]/).pop()})`
    : activeMcu
    ? `MCU (${activeMcu.id})`
    : "MCU Code";

  const serialText =
    serialLogs.length > 0
      ? serialLogs
          .map((l) => `[${(l.timeSec * 1000).toFixed(3)}ms] [${l.mcuId}/${l.bus}] ${l.text}`)
          .join("\n")
      : `[0.000ms] SIL Ready (dt=${circuit.simulation.dt_max.toExponential(1)}s, solver=${circuit.simulation.solver})\nPress F8 to run simulation and capture Serial / Bus logs.`;

  return (
    <aside id="right-dock">
      <div className="dock-header">
        <span>Inspector / Co-Simulation</span>
        <span className="dock-close" onClick={onClose} title="Close Dock">
          ×
        </span>
      </div>
      <div className="rdock-tabs">
        <div
          className={`rdock-tab ${activeTab === "mcu" ? "active" : ""}`}
          onClick={() => onSwitchTab("mcu")}
        >
          {mcuTabLabel}
        </div>
        <div
          className={`rdock-tab ${activeTab === "thermal" ? "active" : ""}`}
          onClick={() => onSwitchTab("thermal")}
          title="Thermal & Switching Loss Analysis"
        >
          Thermal
          {thermalSummary?.devices.some((d) => d.overTemp) && (
            <span className="rdock-alert-dot" title="Over-Temperature Warning" />
          )}
        </div>
        <div
          className={`rdock-tab ${activeTab === "json" ? "active" : ""}`}
          onClick={() => onSwitchTab("json")}
        >
          JSON
        </div>
      </div>

      <div className={`rdock-pane ${activeTab === "mcu" ? "active" : ""}`}>
        <CodeEditorPanel
          mcuBlock={activeMcu}
          code={mcuCode}
          onChangeCode={(next) => {
            setMcuCode(next);
            if (activeMcu?.firmware) {
              onUpdateExternalMcuCode?.(activeMcu.firmware, next);
            } else if (activeMcu) {
              onUpdateMcuCode(activeMcu.id, next);
            }
          }}
          diagnostics={diagnostics}
          focusLine={focusCodeLine}
          capabilities={capabilities}
          onOpenInVscode={onOpenInVscode}
          onReloadFromDisk={onReloadFromDisk}
          onSaveFile={onSaveFile}
          onToggleBundleMode={() =>
            onToggleBundleMode(activeMcu?.id ?? "mcu1", mcuCode)
          }
          onCreateExternalFile={onCreateExternalFile}
        />
        <div id="serial-monitor">{serialText}</div>
      </div>

      <div className={`rdock-pane ${activeTab === "thermal" ? "active" : ""}`}>
        <ThermalPanel summary={thermalSummary} />
      </div>

      <div className={`rdock-pane ${activeTab === "json" ? "active" : ""}`}>
        <div id="json-view">{liveJson}</div>
      </div>
    </aside>
  );
};
