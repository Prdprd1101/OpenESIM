/// <reference lib="webworker" />

/**
 * Dedicated Web Worker for running Rust WebAssembly (`esim-wasm`) off the main UI thread.
 * Loads `/wasm/esim_wasm.js` dynamically at runtime so Vite builds succeed even before
 * `wasm-pack` output is generated.
 */

interface WorkerRequest {
  id: number;
  op:
    | "init"
    | "lint_circuit"
    | "run_simulation"
    | "get_waveform_chunk"
    | "get_metrics"
    | "get_fft"
    | "get_thermal_summary"
    | "export_csv"
    | "save_result"
    | "open_result"
    | "release_run";
  payload?: unknown;
}

interface WorkerResponse {
  id: number;
  ok: boolean;
  result?: unknown;
  error?: string;
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type WasmModule = Record<string, any>;

let wasmMod: WasmModule | null = null;

async function loadWasmModule(): Promise<WasmModule> {
  if (wasmMod) return wasmMod;
  const baseOrigin = self.location?.origin || "";
  const wasmJsUrl = `${baseOrigin}/wasm/esim_wasm.js`;
  const wasmBinUrl = `${baseOrigin}/wasm/esim_wasm_bg.wasm`;
  // Dynamic runtime import with @vite-ignore + origin prefix so Vite serves /public/wasm/ as-is
  const mod = (await import(/* @vite-ignore */ wasmJsUrl)) as WasmModule;
  if (typeof mod.default === "function") {
    await mod.default({ module_or_path: wasmBinUrl });
  }
  wasmMod = mod;
  return mod;
}

function getFn(mod: WasmModule, snake: string, camel?: string): (...args: unknown[]) => unknown {
  const fn = mod[snake] ?? (camel ? mod[camel] : undefined);
  if (typeof fn !== "function") {
    throw new Error(`WASM module does not export "${snake}"`);
  }
  return fn as (...args: unknown[]) => unknown;
}

function parseMaybeJson(val: unknown): unknown {
  if (typeof val === "string") {
    try {
      return JSON.parse(val);
    } catch {
      return val;
    }
  }
  return val;
}

self.onmessage = async (ev: MessageEvent<WorkerRequest>) => {
  const { id, op, payload } = ev.data;
  const respond = (msg: WorkerResponse, transfer?: Transferable[]) => {
    if (transfer && transfer.length > 0) {
      self.postMessage(msg, transfer);
    } else {
      self.postMessage(msg);
    }
  };

  try {
    if (op === "init") {
      await loadWasmModule();
      respond({ id, ok: true, result: { loaded: true } });
      return;
    }

    const mod = await loadWasmModule();
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const p = (payload ?? {}) as Record<string, any>;

    switch (op) {
      case "lint_circuit": {
        const fn = getFn(mod, "lint_circuit", "lintCircuit");
        const raw = await fn(p.circuitJson);
        respond({ id, ok: true, result: parseMaybeJson(raw) });
        return;
      }
      case "run_simulation": {
        const fn = getFn(mod, "run_simulation", "runSimulation");
        const raw = await fn(p.circuitJson, p.runId ?? undefined);
        respond({ id, ok: true, result: parseMaybeJson(raw) });
        return;
      }
      case "get_waveform_chunk": {
        const fn = getFn(mod, "get_waveform_chunk", "getWaveformChunk");
        const q = p.query;
        const raw = await fn(
          q.runId,
          q.signal,
          q.tStart,
          q.tEnd,
          q.pixelWidth,
          q.mode,
        );
        if (raw instanceof Uint8Array) {
          const buf = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength);
          respond({ id, ok: true, result: buf }, [buf]);
          return;
        }
        if (raw instanceof ArrayBuffer) {
          respond({ id, ok: true, result: raw }, [raw]);
          return;
        }
        respond({ id, ok: true, result: parseMaybeJson(raw) });
        return;
      }
      case "get_metrics": {
        const fn = getFn(mod, "get_metrics", "getMetrics");
        const raw = await fn(p.runId, p.signal, p.tStart ?? undefined, p.tEnd ?? undefined);
        respond({ id, ok: true, result: parseMaybeJson(raw) });
        return;
      }
      case "get_fft": {
        const fn = getFn(mod, "get_fft", "getFft");
        const raw = await fn(
          p.runId,
          p.signal,
          p.tStart ?? undefined,
          p.tEnd ?? undefined,
          p.maxBins ?? 4096,
        );
        if (raw instanceof Uint8Array) {
          const buf = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength);
          respond({ id, ok: true, result: buf }, [buf]);
          return;
        }
        if (raw instanceof ArrayBuffer) {
          respond({ id, ok: true, result: raw }, [raw]);
          return;
        }
        respond({ id, ok: true, result: parseMaybeJson(raw) });
        return;
      }
      case "get_thermal_summary": {
        const fn = mod.get_thermal_summary ?? mod.getThermalSummary;
        if (typeof fn !== "function") {
          respond({ id, ok: true, result: null });
          return;
        }
        const raw = await fn(p.runId);
        respond({ id, ok: true, result: parseMaybeJson(raw) ?? null });
        return;
      }
      case "export_csv": {
        const fn = getFn(mod, "export_csv", "exportCsv");
        const raw = await fn(p.runId, p.signals);
        if (raw instanceof Uint8Array) {
          const buf = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength);
          respond({ id, ok: true, result: buf }, [buf]);
          return;
        }
        if (typeof raw === "string") {
          const bytes = new TextEncoder().encode(raw);
          respond({ id, ok: true, result: bytes.buffer }, [bytes.buffer]);
          return;
        }
        respond({ id, ok: true, result: raw });
        return;
      }
      case "save_result": {
        const fn = getFn(mod, "save_result", "saveResult");
        const raw = await fn(p.runId);
        if (raw instanceof Uint8Array) {
          const buf = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength);
          respond({ id, ok: true, result: buf }, [buf]);
          return;
        }
        respond({ id, ok: true, result: raw });
        return;
      }
      case "open_result": {
        const fn = getFn(mod, "open_result", "openResult");
        const raw = await fn(p.fileName, p.bytes);
        respond({ id, ok: true, result: parseMaybeJson(raw) });
        return;
      }
      case "release_run": {
        const fn = mod.release_run ?? mod.releaseRun;
        if (typeof fn === "function") {
          await fn(p.runId);
        }
        respond({ id, ok: true, result: null });
        return;
      }
    }
  } catch (err) {
    respond({
      id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
