import { invoke } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { isTauriRuntime } from "../bridge/engine_client";
import { deserializeCircuitJson, serializeCircuitJson } from "../canvas/netlist_sync";
import type { CircuitFile } from "../types/schema";

export function extractBaseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function extractDirName(filePath: string): string | undefined {
  const normalized = filePath.replace(/\\/g, "/");
  const idx = normalized.lastIndexOf("/");
  if (idx <= 0) return undefined;
  return normalized.slice(0, idx);
}

function resolveWorkspacePath(filePath: string, baseDir?: string): string {
  const trimmed = filePath.trim();
  const isAbs = /^[a-zA-Z]:[\\/]/.test(trimmed) || trimmed.startsWith("/");
  if (isAbs || !baseDir) return trimmed;
  const cleanBase = baseDir.replace(/[\\/]+$/, "");
  const cleanRel = trimmed.replace(/^[\\/]+/, "");
  return `${cleanBase}/${cleanRel}`;
}

export async function readWorkspaceTextFile(
  filePath: string,
  baseDir?: string,
): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error("Reading external firmware files requires the Desktop app (Tauri).");
  }
  const target = resolveWorkspacePath(filePath, baseDir);
  return invoke<string>("read_text_file", { path: target });
}

export async function writeWorkspaceTextFile(
  filePath: string,
  content: string,
  baseDir?: string,
): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error("Saving external firmware files requires the Desktop app (Tauri).");
  }
  const target = resolveWorkspacePath(filePath, baseDir);
  await invoke<void>("write_text_file", { path: target, content });
  return target;
}

export async function saveCircuitJsonToPath(
  filePath: string,
  circuit: CircuitFile,
): Promise<void> {
  const json = serializeCircuitJson(circuit, true);
  if (!isTauriRuntime()) {
    throw new Error("Direct overwrite save requires the Desktop app (Tauri).");
  }
  await invoke<void>("write_text_file", { path: filePath, content: json });
}

export async function downloadCircuitJson(
  fileName: string,
  circuit: CircuitFile,
): Promise<{ saved: boolean; filePath?: string; fileName?: string }> {
  const json = serializeCircuitJson(circuit, true);
  const targetName = fileName.endsWith(".esim.json") ? fileName : `${fileName}.esim.json`;

  if (isTauriRuntime()) {
    const selected = await saveDialog({
      title: "Save Schematic (.esim.json)",
      defaultPath: targetName,
      filters: [{ name: "OpenESIM Schematic", extensions: ["json"] }],
    });
    if (!selected) return { saved: false };
    const finalPath = selected.endsWith(".json") ? selected : `${selected}.esim.json`;
    await invoke<void>("write_text_file", { path: finalPath, content: json });
    return { saved: true, filePath: finalPath, fileName: extractBaseName(finalPath) };
  }

  const blob = new Blob([json], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = targetName;
  a.click();
  URL.revokeObjectURL(url);
  return { saved: true, fileName: targetName };
}

export async function openCircuitJsonDialog(): Promise<{
  fileName: string;
  filePath: string;
  circuit: CircuitFile;
} | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openDialog({
    title: "Open Schematic (.esim.json)",
    multiple: false,
    filters: [{ name: "OpenESIM Schematic", extensions: ["json"] }],
  });
  if (!selected || Array.isArray(selected)) return null;
  const text = await invoke<string>("read_text_file", { path: selected });
  return {
    fileName: extractBaseName(selected),
    filePath: selected,
    circuit: deserializeCircuitJson(text),
  };
}

export async function downloadBinaryFile(
  fileName: string,
  bytes: Uint8Array,
  mime = "application/octet-stream",
): Promise<boolean> {
  if (isTauriRuntime()) {
    const ext = fileName.split(".").pop()?.toLowerCase() ?? "bin";
    const filterName =
      ext === "csv"
        ? "CSV Waveform"
        : ext === "png"
        ? "PNG Image"
        : ext === "svg"
        ? "SVG Vector"
        : ext === "res"
        ? "OpenESIM Result"
        : "File";
    const selected = await saveDialog({
      title: `Save ${filterName}`,
      defaultPath: fileName,
      filters: [{ name: filterName, extensions: [ext] }],
    });
    if (!selected) return false;
    await invoke<void>("write_binary_file", { path: selected, bytes: Array.from(bytes) });
    return true;
  }

  const blob = new Blob([bytes.buffer as ArrayBuffer], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = fileName;
  a.click();
  URL.revokeObjectURL(url);
  return true;
}

export async function downloadTextFile(
  fileName: string,
  content: string,
  mime = "text/plain;charset=utf-8",
): Promise<boolean> {
  if (isTauriRuntime()) {
    const ext = fileName.split(".").pop()?.toLowerCase() ?? "txt";
    const filterName =
      ext === "svg"
        ? "SVG Vector"
        : ext === "csv"
        ? "CSV Waveform"
        : ext === "json"
        ? "JSON File"
        : "Text File";
    const selected = await saveDialog({
      title: `Save ${filterName}`,
      defaultPath: fileName,
      filters: [{ name: filterName, extensions: [ext] }],
    });
    if (!selected) return false;
    await invoke<void>("write_text_file", { path: selected, content });
    return true;
  }

  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = fileName;
  a.click();
  URL.revokeObjectURL(url);
  return true;
}

const IDB_NAME = "openesim_autosave";
const IDB_STORE = "schematics";
const IDB_VERSION = 1;

function openAutosaveDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    try {
      const req = indexedDB.open(IDB_NAME, IDB_VERSION);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(IDB_STORE)) {
          db.createObjectStore(IDB_STORE, { keyPath: "docId" });
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

export async function autosaveCircuit(docId: string, circuit: CircuitFile): Promise<void> {
  const circuitJson = serializeCircuitJson(circuit, false);
  if (isTauriRuntime()) {
    try {
      await invoke<void>("autosave_write", { docId, circuitJson });
    } catch {
      // Best-effort background autosave
    }
    return;
  }
  const db = await openAutosaveDb();
  if (!db) return;
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(IDB_STORE, "readwrite");
      tx.objectStore(IDB_STORE).put({ docId, circuitJson, updatedAt: Date.now() });
      tx.oncomplete = () => {
        db.close();
        resolve();
      };
      tx.onerror = () => {
        db.close();
        resolve();
      };
    } catch {
      db.close();
      resolve();
    }
  });
}

export async function loadAllAutosaves(): Promise<Array<{ docId: string; circuitJson: string }>> {
  if (isTauriRuntime()) {
    try {
      return await invoke<Array<{ docId: string; circuitJson: string }>>("autosave_load_all");
    } catch {
      return [];
    }
  }
  const db = await openAutosaveDb();
  if (!db) return [];
  return new Promise((resolve) => {
    try {
      const tx = db.transaction(IDB_STORE, "readonly");
      const req = tx.objectStore(IDB_STORE).getAll();
      req.onsuccess = () => {
        const rows = Array.isArray(req.result) ? req.result : [];
        db.close();
        resolve(
          rows
            .filter(
              (r): r is { docId: string; circuitJson: string } =>
                typeof r?.docId === "string" && typeof r?.circuitJson === "string",
            )
            .map((r) => ({ docId: r.docId, circuitJson: r.circuitJson })),
        );
      };
      req.onerror = () => {
        db.close();
        resolve([]);
      };
    } catch {
      db.close();
      resolve([]);
    }
  });
}

export async function clearAutosave(docId?: string): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke<void>("autosave_clear", { docId: docId ?? null });
    } catch {
      // Best-effort cleanup (command may be absent on older desktop builds)
    }
    return;
  }
  const db = await openAutosaveDb();
  if (!db) return;
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(IDB_STORE, "readwrite");
      const store = tx.objectStore(IDB_STORE);
      if (docId) store.delete(docId);
      else store.clear();
      tx.oncomplete = () => {
        db.close();
        resolve();
      };
      tx.onerror = () => {
        db.close();
        resolve();
      };
    } catch {
      db.close();
      resolve();
    }
  });
}

export function parseCircuitFile(text: string): CircuitFile {
  return deserializeCircuitJson(text);
}
