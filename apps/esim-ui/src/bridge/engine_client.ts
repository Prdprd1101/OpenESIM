// Exact Data Contract from Note/structure.md Section 6.2 & Phase 3 task board

export interface EngineCapabilities {
  platform: "desktop" | "web";
  localCppCompiler: boolean;
  supportsParquet: boolean;
  supportsNativeDialog: boolean;
  maxThreads: number;
  isFallbackPreview?: boolean;
}

export interface DeviceThermalReport {
  id: string;
  compType: string;
  partId?: string;
  pCondW: number;
  pSwW: number;
  pTotalW: number;
  tAmbientC: number;
  tJunctionC: number;
  tJMaxC: number;
  overTemp: boolean;
}

export interface ThermalSummary {
  totalLossW: number;
  pInW: number;
  pOutW: number;
  efficiencyPct: number;
  devices: DeviceThermalReport[];
}

export interface LintDiagnostic {
  code: string;
  severity: "error" | "warning";
  message: string;
  targetType: "component" | "node" | "wire" | "mcu" | "global";
  targetId?: string;
  node?: string;
  line?: number;
}

export interface SerialLogEntry {
  timeSec: number;
  mcuId: string;
  bus: "UART" | "SPI" | "I2C" | "CAN";
  text: string;
}

export interface WaveformQuery {
  runId: string;
  signal: string;
  tStart: number;
  tEnd: number;
  pixelWidth: number;
  mode: "minmax" | "raw";
}

export interface WaveformBinaryChunk {
  signal: string;
  mode: "minmax" | "raw";
  pointCount: number;
  time: Float64Array;
  values: Float32Array;
}

export interface SignalMetrics {
  avg: number;
  rms: number;
  min: number;
  max: number;
  ripplePp: number;
  tMin?: number;
  tMax?: number;
  overshootPct?: number;
  thdPct?: number;
}

export interface FftSpectrum {
  signal: string;
  frequencies: Float64Array;
  magnitudes: Float32Array;
  fundamentalHz: number;
  thdPct: number;
}

export interface OpenedResultInfo {
  runId: string;
  fileName: string;
  signals: string[];
  tStop: number;
}

export interface LibraryPart {
  part_id: string;
  category: string;
  manufacturer: string;
  description: string;
  component_type: string;
  params: Record<string, string | number>;
}

export interface EngineClient {
  getCapabilities(): Promise<EngineCapabilities>;
  lintCircuit(
    circuitJson: string,
    baseDir?: string,
  ): Promise<{ valid: boolean; diagnostics: LintDiagnostic[] }>;
  runSimulation(
    circuitJson: string,
    baseDir?: string,
    runId?: string,
  ): Promise<{ runId: string; signals: string[]; warnings?: string[] }>;
  stopSimulation(runId: string): Promise<void>;
  getWaveformChunk(query: WaveformQuery): Promise<WaveformBinaryChunk>;
  getMetrics(runId: string, signal: string, tStart?: number, tEnd?: number): Promise<SignalMetrics>;
  exportCsv(runId: string, signals: string[], outputPath?: string): Promise<Uint8Array | void>;
  getFft(
    runId: string,
    signal: string,
    tStart?: number,
    tEnd?: number,
    maxBins?: number,
  ): Promise<FftSpectrum>;
  getSerialLogs(runId: string): Promise<SerialLogEntry[]>;
  getThermalSummary(runId: string): Promise<ThermalSummary | null>;
  createFirmwareFile(relPath: string, board: string, baseDir?: string): Promise<string>;
  openInVscode(filePath: string, baseDir?: string): Promise<void>;
  releaseRun(runId: string): Promise<void>;
  saveResult(runId: string, outputPath?: string): Promise<Uint8Array | void>;
  openResult(
    input?: string | { fileName: string; bytes: Uint8Array },
  ): Promise<OpenedResultInfo>;
  listLibraryParts(): Promise<LibraryPart[]>;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}
