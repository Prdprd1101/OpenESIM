import type {
  LintDiagnostic,
  SerialLogEntry,
  SignalMetrics,
  ThermalSummary,
  WaveformBinaryChunk,
} from "../bridge/engine_client";

export interface SimState {
  status: "idle" | "running" | "done" | "error";
  runId: string | null;
  tStop: number;
  resultFileName?: string;
  signals: string[];
  diagnostics: LintDiagnostic[];
  serialLogs: SerialLogEntry[];
  thermalSummary: ThermalSummary | null;
  chunks: Record<string, WaveformBinaryChunk>;
  metrics: Record<string, SignalMetrics>;
}

export function createInitialSimState(): SimState {
  return {
    status: "idle",
    runId: null,
    tStop: 0.01,
    signals: [],
    diagnostics: [],
    serialLogs: [],
    thermalSummary: null,
    chunks: {},
    metrics: {},
  };
}
