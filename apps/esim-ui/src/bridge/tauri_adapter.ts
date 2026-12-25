import { invoke } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { BUILT_IN_LIBRARY_PARTS } from "../library/default_parts";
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

function formatInvokeError(err: unknown): Error {
  if (err instanceof Error) return err;
  if (typeof err === "string" && err.trim().length > 0) return new Error(err);
  return new Error(String(err));
}

/**
 * Desktop Tauri v2 IPC adapter.
 * Passes the Geometric-Netlist-extracted `.esim.json` directly into `crates/esim-core`
 * and decodes Raw Binary Little-Endian responses for waveforms & FFT spectra without JSON overhead.
 */
export class TauriEngineAdapter implements EngineClient {
  async getCapabilities(): Promise<EngineCapabilities> {
    return invoke<EngineCapabilities>("get_capabilities");
  }

  async lintCircuit(
    circuitJson: string,
    baseDir?: string,
  ): Promise<{ valid: boolean; diagnostics: LintDiagnostic[] }> {
    return invoke<{ valid: boolean; diagnostics: LintDiagnostic[] }>("lint_circuit", {
      circuitJson,
      baseDir: baseDir ?? null,
    });
  }

  async runSimulation(
    circuitJson: string,
    baseDir?: string,
    runId?: string,
  ): Promise<{ runId: string; signals: string[]; warnings?: string[] }> {
    try {
      return await invoke<{ runId: string; signals: string[]; warnings?: string[] }>(
        "run_simulation",
        {
          circuitJson,
          baseDir: baseDir ?? null,
          runId: runId ?? null,
        },
      );
    } catch (err) {
      throw formatInvokeError(err);
    }
  }

  async stopSimulation(runId: string): Promise<void> {
    await invoke<void>("stop_simulation", { runId });
  }

  async getWaveformChunk(query: WaveformQuery): Promise<WaveformBinaryChunk> {
    const raw = await invoke<ArrayBuffer>("get_waveform_chunk", { query });
    const view = new DataView(raw);
    const pointCount = view.getUint32(0, true);
    const modeFlag = view.getUint32(4, true);
    const mode: "minmax" | "raw" = modeFlag === 1 ? "minmax" : "raw";

    const timeByteOffset = 8;
    const timeByteLen = pointCount * 8;
    const time = new Float64Array(raw.slice(timeByteOffset, timeByteOffset + timeByteLen));

    const valuesByteOffset = timeByteOffset + timeByteLen;
    const values = new Float32Array(raw.slice(valuesByteOffset));

    return {
      signal: query.signal,
      mode,
      pointCount,
      time,
      values,
    };
  }

  async getMetrics(
    runId: string,
    signal: string,
    tStart?: number,
    tEnd?: number,
  ): Promise<SignalMetrics> {
    return invoke<SignalMetrics>("get_metrics", {
      runId,
      signal,
      tStart: tStart ?? null,
      tEnd: tEnd ?? null,
    });
  }

  async getFft(
    runId: string,
    signal: string,
    tStart?: number,
    tEnd?: number,
    maxBins?: number,
  ): Promise<FftSpectrum> {
    const raw = await invoke<ArrayBuffer>("get_fft", {
      runId,
      signal,
      tStart: tStart ?? null,
      tEnd: tEnd ?? null,
      maxBins: maxBins ?? 4096,
    });
    const view = new DataView(raw);
    const binCount = view.getUint32(0, true);
    const fundamentalHz = view.getFloat64(4, true);
    const thdPct = view.getFloat64(12, true);

    const freqOffset = 20;
    const freqByteLen = binCount * 8;
    const frequencies = new Float64Array(raw.slice(freqOffset, freqOffset + freqByteLen));

    const magOffset = freqOffset + freqByteLen;
    const magnitudes = new Float32Array(raw.slice(magOffset, magOffset + binCount * 4));

    return {
      signal,
      frequencies,
      magnitudes,
      fundamentalHz,
      thdPct,
    };
  }

  async getSerialLogs(runId: string): Promise<SerialLogEntry[]> {
    try {
      return await invoke<SerialLogEntry[]>("get_serial_logs", { runId });
    } catch {
      return [];
    }
  }

  async getThermalSummary(runId: string): Promise<ThermalSummary | null> {
    try {
      const res = await invoke<ThermalSummary | null>("get_thermal_summary", { runId });
      return res ?? null;
    } catch {
      return null;
    }
  }

  async createFirmwareFile(relPath: string, board: string, baseDir?: string): Promise<string> {
    return invoke<string>("create_firmware_file", {
      relPath,
      board,
      baseDir: baseDir ?? null,
    });
  }

  async openInVscode(filePath: string, baseDir?: string): Promise<void> {
    await invoke<void>("open_in_vscode", { filePath, baseDir: baseDir ?? null });
  }

  async releaseRun(runId: string): Promise<void> {
    await invoke<void>("release_run", { runId });
  }

  async saveResult(runId: string, outputPath?: string): Promise<Uint8Array | void> {
    let targetPath = outputPath;
    if (!targetPath) {
      const selected = await saveDialog({
        title: "Save Simulation Result (.esim.res)",
        defaultPath: "simulation.esim.res",
        filters: [{ name: "OpenESIM Result", extensions: ["res"] }],
      });
      if (!selected) return;
      targetPath = selected.endsWith(".esim.res") ? selected : `${selected}.esim.res`;
    }
    await invoke<void>("save_result", { runId, outputPath: targetPath });
  }

  async openResult(
    input?: string | { fileName: string; bytes: Uint8Array },
  ): Promise<OpenedResultInfo> {
    let inputPath = typeof input === "string" ? input : undefined;
    if (!inputPath) {
      const selected = await openDialog({
        title: "Open Simulation Result (.esim.res)",
        multiple: false,
        filters: [{ name: "OpenESIM Result", extensions: ["res"] }],
      });
      if (!selected || Array.isArray(selected)) {
        throw new Error("Cancelled opening .esim.res file.");
      }
      inputPath = selected;
    }
    return invoke<OpenedResultInfo>("open_result", { inputPath });
  }

  async exportCsv(
    runId: string,
    signals: string[],
    outputPath?: string,
  ): Promise<Uint8Array | void> {
    const bytes = await invoke<number[]>("export_csv", {
      runId,
      signals,
      outputPath: outputPath ?? null,
    });
    if (outputPath) return;
    return new Uint8Array(bytes);
  }

  async listLibraryParts(): Promise<LibraryPart[]> {
    try {
      const parts = await invoke<LibraryPart[]>("list_library_parts");
      return Array.isArray(parts) && parts.length > 0 ? parts : BUILT_IN_LIBRARY_PARTS;
    } catch {
      return BUILT_IN_LIBRARY_PARTS;
    }
  }
}
