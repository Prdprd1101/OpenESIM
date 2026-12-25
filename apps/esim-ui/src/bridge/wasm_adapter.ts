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
import { PreviewEngineAdapter } from "./mock_adapter";

interface PendingCall {
  resolve: (value: unknown) => void;
  reject: (err: Error) => void;
}

/**
 * WebAssembly EngineClient backed by a Dedicated Web Worker (`wasm_worker.ts`).
 * Loads `/wasm/esim_wasm.js` at runtime; if unavailable, transparently falls back
 * to `PreviewEngineAdapter` without crashing.
 */
export class WasmEngineAdapter implements EngineClient {
  private worker: Worker | null = null;
  private reqId = 1;
  private pending = new Map<number, PendingCall>();
  private initPromise: Promise<boolean> | null = null;
  private wasmReady = false;
  private fallback = new PreviewEngineAdapter();

  private ensureInit(): Promise<boolean> {
    if (this.initPromise) return this.initPromise;
    this.initPromise = new Promise<boolean>((resolve) => {
      if (typeof Worker === "undefined") {
        this.wasmReady = false;
        resolve(false);
        return;
      }
      try {
        const worker = new Worker(new URL("./wasm_worker.ts", import.meta.url), {
          type: "module",
        });
        this.worker = worker;
        worker.onmessage = (ev: MessageEvent<{ id: number; ok: boolean; result?: unknown; error?: string }>) => {
          const { id, ok, result, error } = ev.data;
          const entry = this.pending.get(id);
          if (!entry) return;
          this.pending.delete(id);
          if (ok) entry.resolve(result);
          else entry.reject(new Error(error || "WASM worker call failed"));
        };
        worker.onerror = () => {
          this.wasmReady = false;
          for (const [, p] of this.pending) {
            p.reject(new Error("WASM worker error"));
          }
          this.pending.clear();
          worker.terminate();
          this.worker = null;
        };

        this.callWorker("init")
          .then(() => {
            this.wasmReady = true;
            resolve(true);
          })
          .catch(() => {
            this.wasmReady = false;
            worker.terminate();
            this.worker = null;
            resolve(false);
          });
      } catch {
        this.wasmReady = false;
        resolve(false);
      }
    });
    return this.initPromise;
  }

  private callWorker<T = unknown>(op: string, payload?: unknown): Promise<T> {
    if (!this.worker) {
      return Promise.reject(new Error("WASM worker not initialized"));
    }
    const id = this.reqId++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: (v) => resolve(v as T),
        reject,
      });
      this.worker!.postMessage({ id, op, payload });
    });
  }

  async getCapabilities(): Promise<EngineCapabilities> {
    const ok = await this.ensureInit();
    if (ok && this.wasmReady) {
      return {
        platform: "web",
        localCppCompiler: false,
        supportsParquet: true,
        supportsNativeDialog: false,
        maxThreads: 1,
        isFallbackPreview: false,
      };
    }
    const fb = await this.fallback.getCapabilities();
    return { ...fb, isFallbackPreview: true };
  }

  async lintCircuit(
    circuitJson: string,
    baseDir?: string,
  ): Promise<{ valid: boolean; diagnostics: LintDiagnostic[] }> {
    if (!(await this.ensureInit())) {
      return this.fallback.lintCircuit(circuitJson, baseDir);
    }
    return this.callWorker("lint_circuit", { circuitJson });
  }

  async runSimulation(
    circuitJson: string,
    baseDir?: string,
    runId?: string,
  ): Promise<{ runId: string; signals: string[]; warnings?: string[] }> {
    if (!(await this.ensureInit())) {
      return this.fallback.runSimulation(circuitJson, baseDir, runId);
    }
    return this.callWorker("run_simulation", { circuitJson, runId });
  }

  async stopSimulation(runId: string): Promise<void> {
    if (!this.wasmReady) {
      return this.fallback.stopSimulation(runId);
    }
    // Single-threaded WASM run finishes synchronously inside worker; best-effort release
    await this.releaseRun(runId).catch(() => {});
  }

  async getWaveformChunk(query: WaveformQuery): Promise<WaveformBinaryChunk> {
    if (!(await this.ensureInit())) {
      return this.fallback.getWaveformChunk(query);
    }
    const raw = await this.callWorker<ArrayBuffer | WaveformBinaryChunk>("get_waveform_chunk", {
      query,
    });
    if (raw instanceof ArrayBuffer) {
      const view = new DataView(raw);
      const pointCount = view.getUint32(0, true);
      const modeFlag = view.getUint32(4, true);
      const mode: "minmax" | "raw" = modeFlag === 1 ? "minmax" : "raw";
      const timeByteOffset = 8;
      const timeByteLen = pointCount * 8;
      const time = new Float64Array(raw.slice(timeByteOffset, timeByteOffset + timeByteLen));
      const values = new Float32Array(raw.slice(timeByteOffset + timeByteLen));
      return { signal: query.signal, mode, pointCount, time, values };
    }
    return {
      ...raw,
      time: raw.time instanceof Float64Array ? raw.time : new Float64Array(raw.time),
      values: raw.values instanceof Float32Array ? raw.values : new Float32Array(raw.values),
    };
  }

  async getMetrics(
    runId: string,
    signal: string,
    tStart?: number,
    tEnd?: number,
  ): Promise<SignalMetrics> {
    if (!(await this.ensureInit())) {
      return this.fallback.getMetrics(runId, signal, tStart, tEnd);
    }
    return this.callWorker("get_metrics", { runId, signal, tStart, tEnd });
  }

  async getFft(
    runId: string,
    signal: string,
    tStart?: number,
    tEnd?: number,
    maxBins?: number,
  ): Promise<FftSpectrum> {
    if (!(await this.ensureInit())) {
      return this.fallback.getFft(runId, signal, tStart, tEnd, maxBins);
    }
    const raw = await this.callWorker<ArrayBuffer | FftSpectrum>("get_fft", {
      runId,
      signal,
      tStart,
      tEnd,
      maxBins,
    });
    if (raw instanceof ArrayBuffer) {
      const view = new DataView(raw);
      const binCount = view.getUint32(0, true);
      const fundamentalHz = view.getFloat64(4, true);
      const thdPct = view.getFloat64(12, true);
      const freqOffset = 20;
      const freqByteLen = binCount * 8;
      const frequencies = new Float64Array(raw.slice(freqOffset, freqOffset + freqByteLen));
      const magnitudes = new Float32Array(
        raw.slice(freqOffset + freqByteLen, freqOffset + freqByteLen + binCount * 4),
      );
      return { signal, frequencies, magnitudes, fundamentalHz, thdPct };
    }
    return {
      ...raw,
      frequencies:
        raw.frequencies instanceof Float64Array
          ? raw.frequencies
          : new Float64Array(raw.frequencies),
      magnitudes:
        raw.magnitudes instanceof Float32Array
          ? raw.magnitudes
          : new Float32Array(raw.magnitudes),
    };
  }

  async getSerialLogs(runId: string): Promise<SerialLogEntry[]> {
    if (!this.wasmReady) {
      return this.fallback.getSerialLogs(runId);
    }
    return [];
  }

  async getThermalSummary(runId: string): Promise<ThermalSummary | null> {
    if (!(await this.ensureInit())) {
      return this.fallback.getThermalSummary(runId);
    }
    try {
      return await this.callWorker<ThermalSummary | null>("get_thermal_summary", { runId });
    } catch {
      return null;
    }
  }

  async createFirmwareFile(relPath: string, board: string, baseDir?: string): Promise<string> {
    return this.fallback.createFirmwareFile(relPath, board, baseDir);
  }

  async openInVscode(filePath: string, baseDir?: string): Promise<void> {
    return this.fallback.openInVscode(filePath, baseDir);
  }

  async releaseRun(runId: string): Promise<void> {
    if (!this.wasmReady) {
      return this.fallback.releaseRun(runId);
    }
    await this.callWorker("release_run", { runId }).catch(() => {});
  }

  async saveResult(runId: string, _outputPath?: string): Promise<Uint8Array | void> {
    if (!(await this.ensureInit())) {
      return this.fallback.saveResult(runId);
    }
    const buf = await this.callWorker<ArrayBuffer | Uint8Array>("save_result", { runId });
    return buf instanceof Uint8Array ? buf : new Uint8Array(buf);
  }

  async openResult(
    input?: string | { fileName: string; bytes: Uint8Array },
  ): Promise<OpenedResultInfo> {
    if (!(await this.ensureInit())) {
      return this.fallback.openResult(input);
    }
    if (!input || typeof input === "string") {
      throw new Error("Web WASM mode requires uploaded .esim.res bytes.");
    }
    return this.callWorker("open_result", {
      fileName: input.fileName,
      bytes: input.bytes,
    });
  }

  async exportCsv(
    runId: string,
    signals: string[],
    _outputPath?: string,
  ): Promise<Uint8Array | void> {
    if (!(await this.ensureInit())) {
      return this.fallback.exportCsv(runId, signals);
    }
    const buf = await this.callWorker<ArrayBuffer | Uint8Array>("export_csv", {
      runId,
      signals,
    });
    return buf instanceof Uint8Array ? buf : new Uint8Array(buf);
  }

  async listLibraryParts(): Promise<LibraryPart[]> {
    return BUILT_IN_LIBRARY_PARTS;
  }
}
