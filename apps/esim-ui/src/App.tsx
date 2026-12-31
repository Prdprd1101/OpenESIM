import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isTauriRuntime, type LibraryPart, type LintDiagnostic } from "./bridge/engine_client";
import { TauriEngineAdapter } from "./bridge/tauri_adapter";
import { WasmEngineAdapter } from "./bridge/wasm_adapter";
import { buildSyncedCircuitSchema, serializeCircuitJson } from "./canvas/netlist_sync";
import { exportCroppedSchematicPng, renderSchematic } from "./canvas/renderer";
import {
  createInitialDragState,
  getToolStatusText,
  handleToolDoubleClick,
  handleToolMouseDown,
  handleToolMouseMove,
  handleToolMouseUp,
  type CanvasToolCallbacks,
} from "./canvas/tools";
import { computeFitToCircuitViewport, zoomToCursor } from "./canvas/viewport";
import { CadTooltip } from "./components/CadTooltip";
import { ElementBar } from "./components/ElementBar";
import { QuickStyleBar } from "./components/QuickStyleBar";
import { MenuBar, type MenuGroup } from "./components/MenuBar";
import { StatusBar } from "./components/StatusBar";
import { TabBar } from "./components/TabBar";
import { Toolbar } from "./components/Toolbar";
import {
  autosaveCircuit,
  clearAutosave,
  downloadBinaryFile,
  downloadCircuitJson,
  extractBaseName,
  extractDirName,
  loadAllAutosaves,
  openCircuitJsonDialog,
  parseCircuitFile,
  readWorkspaceTextFile,
  saveCircuitJsonToPath,
  writeWorkspaceTextFile,
} from "./io/file_manager";
import {
  BUCK_CLOSED_LOOP_PI_EXAMPLE,
  BUCK_CONVERTER_EXAMPLE,
  BUCK_MCU_ARDUINO_EXAMPLE,
  SPWM_INVERTER_3PH_EXAMPLE,
  SPWM_INVERTER_EXAMPLE,
} from "./examples/buck_converter";
import { PMSM_FOC_EXAMPLE } from "./examples/pmsm_foc_drive";
import { DiagnosticsDialog } from "./panels/DiagnosticsDialog";
import { HomePage, type RecentFileEntry } from "./panels/HomePage";
import { LibraryBrowser } from "./panels/LibraryBrowser";
import { PropertiesDialog } from "./panels/PropertiesDialog";
import { RightInspectorDock } from "./panels/RightInspectorDock";
import {
  addAnnotationToActiveDoc,
  addBlankTab,
  addComponentToActiveDoc,
  addWireToActiveDoc,
  closeTab,
  createBlankCircuit,
  createInitialWorkspaceState,
  deleteSelectedGroupFromActiveDoc,
  dragWireSegmentInActiveDoc,
  getActiveDoc,
  loadCircuitIntoActiveDoc,
  markActiveDocClean,
  moveAnnotationsInActiveDoc,
  moveSelectedGroupInActiveDoc,
  openCircuitInNewTab,
  pasteComponentsIntoActiveDoc,
  pushUndoForActiveDoc,
  redoActiveDoc,
  renameActiveDocAndMarkClean,
  rotateSelectedGroupInActiveDoc,
  switchActiveDoc,
  undoActiveDoc,
  updateAnnotationInActiveDoc,
  updateComponentLabelOffsetInActiveDoc,
  updateComponentPropsInActiveDoc,
  updateComponentStyleInActiveDoc,
  updateMcuBlockInActiveDoc,
  updateWireColorInActiveDoc,
  type CircuitDocument,
  type CopiedComponentSnapshot,
} from "./state/circuit_store";
import { createUndoHistory } from "./history/undo_manager";
import { createInitialSimState } from "./state/sim_store";
import { createInitialUiState, DEFAULT_STATUS_MSG } from "./state/ui_store";
import { SYMBOL_DEFS } from "./symbols/iec_symbols";
import type { ComponentType, RotationDeg } from "./types/schema";
import { attachCanvasShortcuts } from "./utils/shortcuts";
import { SimviewModal } from "./waveform/SimviewModal";
import type { SimviewScreen } from "./waveform/simview_store";

const RECENT_FILES_KEY = "openesim_recent_files";
const MAX_RECENT_FILES = 10;
const EMPTY_FALLBACK_DOC: CircuitDocument = {
  id: "__home__",
  fileName: "untitled.esim.json",
  dirty: false,
  circuit: createBlankCircuit(),
  history: createUndoHistory(1),
};

function loadRecentFiles(): RecentFileEntry[] {
  try {
    const raw = window.localStorage.getItem(RECENT_FILES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.slice(0, MAX_RECENT_FILES) : [];
  } catch {
    return [];
  }
}

export const App: React.FC = () => {
  const isDesktop = useMemo(() => isTauriRuntime(), []);
  const engine = useMemo(
    () => (isDesktop ? new TauriEngineAdapter() : new WasmEngineAdapter()),
    [isDesktop],
  );
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const resInputRef = useRef<HTMLInputElement | null>(null);
  const dragRef = useRef(createInitialDragState());
  const activeRunIdRef = useRef<string | null>(null);
  const stopRequestedRef = useRef(false);
  const autosaveCheckedRef = useRef(false);
  const clipboardRef = useRef<CopiedComponentSnapshot[]>([]);
  const pasteCountRef = useRef<number>(0);

  const [workspace, setWorkspace] = useState(createInitialWorkspaceState);
  const [ui, setUi] = useState(createInitialUiState);
  const [sim, setSim] = useState(createInitialSimState);
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const [diagDialog, setDiagDialog] = useState<{
    diagnostics: LintDiagnostic[];
    pendingSplitMode?: boolean;
  } | null>(null);
  const [focusCodeLine, setFocusCodeLine] = useState<number | null>(null);
  const [docBaseDirs, setDocBaseDirs] = useState<Record<string, string | undefined>>({});
  const [docFilePaths, setDocFilePaths] = useState<Record<string, string | undefined>>({});
  const [externalMcuBuffers, setExternalMcuBuffers] = useState<Record<string, string>>({});
  const [libraryParts, setLibraryParts] = useState<LibraryPart[]>([]);
  const [startupStage, setStartupStage] = useState<"engine" | "library" | "ready">("engine");
  const [closeTabPromptDocId, setCloseTabPromptDocId] = useState<string | null>(null);
  const [pendingDirtyAction, setPendingDirtyAction] = useState<{
    promptText: string;
    run: () => void;
  } | null>(null);
  const [isDraggingFile, setIsDraggingFile] = useState(false);
  const [showHome, setShowHome] = useState(true);
  const [recentFiles, setRecentFiles] = useState<RecentFileEntry[]>(loadRecentFiles);
  const [simviewScreensByDoc, setSimviewScreensByDoc] = useState<Record<string, SimviewScreen[]>>({});

  const recordRecentFile = useCallback((entry: Omit<RecentFileEntry, "openedAt">) => {
    setRecentFiles((prev) => {
      const next: RecentFileEntry[] = [
        { ...entry, openedAt: Date.now() },
        ...prev.filter((r) => r.name !== entry.name || r.path !== entry.path),
      ].slice(0, MAX_RECENT_FILES);
      try {
        window.localStorage.setItem(RECENT_FILES_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage quota errors
      }
      return next;
    });
  }, []);

  const isHomeView = showHome || workspace.docs.length === 0;
  const activeDoc = getActiveDoc(workspace) ?? EMPTY_FALLBACK_DOC;
  const activeBaseDir = docBaseDirs[activeDoc.id];
  const activePrimaryMcu = activeDoc.circuit.mcu?.[0];
  const activeExternalMcuCode = activePrimaryMcu?.firmware
    ? externalMcuBuffers[`${activeDoc.id}::${activePrimaryMcu.firmware}`]
    : undefined;

  const releaseCurrentRun = useCallback(() => {
    if (sim.runId) {
      void engine.releaseRun(sim.runId).catch(() => {});
    }
  }, [engine, sim.runId]);

  // Startup Splash initialization: load capabilities -> parts library -> ready (Phase 4.2: min 800ms display)
  useEffect(() => {
    let cancelled = false;
    setStartupStage("engine");
    const minDisplayDelay = new Promise<void>((resolve) => {
      window.setTimeout(resolve, 800);
    });

    const initWork = engine
      .getCapabilities()
      .then((caps) => {
        if (cancelled) return;
        setUi((u) => ({
          ...u,
          capabilities: caps,
          engineMode: caps.platform === "desktop" ? "desktop" : "wasm",
        }));
      })
      .catch(() => {
        if (!cancelled) {
          setUi((u) => ({ ...u, engineMode: isDesktop ? "desktop" : "wasm" }));
        }
      })
      .then(() => {
        if (cancelled) return;
        setStartupStage("library");
        return engine
          .listLibraryParts()
          .then((parts) => {
            if (!cancelled) setLibraryParts(parts);
          })
          .catch(() => {});
      });

    void Promise.all([initWork, minDisplayDelay]).finally(() => {
      if (!cancelled) setStartupStage("ready");
    });

    return () => {
      cancelled = true;
    };
  }, [engine, isDesktop]);

  // Auto-Save Recovery check on startup
  useEffect(() => {
    if (autosaveCheckedRef.current) return;
    autosaveCheckedRef.current = true;
    let cancelled = false;
    loadAllAutosaves().then((entries) => {
      if (cancelled || entries.length === 0) return;
      const shouldRecover = window.confirm(
        `Found ${entries.length} auto-saved schematic(s) from a previous session. Recover unsaved work?`,
      );
      if (!shouldRecover) {
        for (const entry of entries) {
          void clearAutosave(entry.docId);
        }
        return;
      }
      // Clear recovered autosaves immediately so they never re-trigger or duplicate on next launch.
      for (const entry of entries) {
        void clearAutosave(entry.docId);
      }
      const uniqueEntries = Array.from(
        new Map(entries.map((e) => [e.docId, e])).values(),
      );
      let recoveredCount = 0;
      setWorkspace((ws) => {
        let nextWs = ws;
        for (const entry of uniqueEntries) {
          try {
            const parsed = parseCircuitFile(entry.circuitJson);
            const recoveredName = `${entry.docId}_recovered.esim.json`;
            const existsById = nextWs.docs.some((d) => d.id === entry.docId);
            const existsByName = nextWs.docs.some((d) => d.fileName === recoveredName);
            if (!existsById && !existsByName) {
              nextWs = addBlankTab(nextWs);
              nextWs = loadCircuitIntoActiveDoc(
                nextWs,
                recoveredName,
                parsed,
              );
              recoveredCount++;
            } else if (existsById) {
              nextWs = switchActiveDoc(nextWs, entry.docId);
              const targetName = getActiveDoc(nextWs)?.fileName ?? recoveredName;
              nextWs = loadCircuitIntoActiveDoc(nextWs, targetName, parsed);
              recoveredCount++;
            }
          } catch {
            // Skip corrupted autosave entry
          }
        }
        return nextWs;
      });
      if (recoveredCount > 0) {
        setStatus(`Recovered ${recoveredCount} auto-saved schematic(s).`);
      }
    });
    return () => {
      cancelled = true;
    };
  }, []);

  // Dirty State Warning before closing browser/window
  useEffect(() => {
    const hasDirty = workspace.docs.some((d) => d.dirty);
    if (!hasDirty) return;
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = "";
    };
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => window.removeEventListener("beforeunload", onBeforeUnload);
  }, [workspace.docs]);

  useEffect(() => {
    document.body.classList.toggle("dark-cad", ui.theme === "dark");
  }, [ui.theme]);

  useEffect(() => {
    const close = () => setOpenMenu(null);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, []);

  // Live Pre-Simulation Linter whenever active circuit changes
  useEffect(() => {
    if (isHomeView) return;
    let cancelled = false;
    const json = serializeCircuitJson(activeDoc.circuit, false);
    engine.lintCircuit(json, activeBaseDir).then((res) => {
      if (!cancelled) {
        setSim((prev) => ({ ...prev, diagnostics: res.diagnostics }));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [isHomeView, activeDoc.circuit, activeBaseDir, engine]);

  const setStatus = useCallback((msg: string) => {
    setUi((u) => ({ ...u, statusMessage: msg }));
  }, []);

  const selectTool = useCallback(
    (tool: "select" | "wire" | "rect" | "line" | "text" | ComponentType) => {
      if (
        tool === "select" ||
        tool === "wire" ||
        tool === "rect" ||
        tool === "line" ||
        tool === "text"
      ) {
        setUi((u) => ({
          ...u,
          tool,
          placingType: null,
          placingPart: null,
          wireStart: null,
          annotationDrag: null,
          statusMessage: getToolStatusText(tool, null),
        }));
      } else {
        setUi((u) => ({
          ...u,
          tool: "place",
          placingType: tool,
          placingPart: null,
          ghostRot: 0,
          wireStart: null,
          annotationDrag: null,
          statusMessage: getToolStatusText("place", tool),
        }));
      }
    },
    [],
  );

  const handleSelectLibraryPart = useCallback((part: LibraryPart) => {
    const compType = part.component_type as ComponentType;
    setUi((u) => ({
      ...u,
      tool: "place",
      placingType: compType,
      placingPart: part,
      ghostRot: 0,
      wireStart: null,
      annotationDrag: null,
      statusMessage: `Place ${part.part_id} (${part.manufacturer}) — Left-Click to place, Right-Click/R to rotate, ESC to cancel.`,
    }));
  }, []);

  const handleRunSimulation = useCallback(
    async (splitMode = false, ignoreWarnings = false) => {
      setOpenMenu(null);
      setDiagDialog(null);
      releaseCurrentRun();
      stopRequestedRef.current = false;
      activeRunIdRef.current = null;
      setUi((u) => ({
        ...u,
        simviewOpen: false,
        simviewMinimized: false,
        statusMessage: "Running pre-simulation linter & solver...",
      }));
      setSim({ ...createInitialSimState(), status: "running" });

      const json = serializeCircuitJson(activeDoc.circuit, false);

      try {
        const lint = await engine.lintCircuit(json, activeBaseDir);
        const hasErrors = !lint.valid || lint.diagnostics.some((d) => d.severity === "error");
        const hasWarnings = lint.diagnostics.some((d) => d.severity === "warning");

        if (hasErrors) {
          setSim({ ...createInitialSimState(), status: "error", diagnostics: lint.diagnostics });
          setDiagDialog({ diagnostics: lint.diagnostics });
          setStatus(`Linter Error: ${lint.diagnostics[0]?.message ?? "Check circuit"}`);
          return;
        }

        if (hasWarnings && !ignoreWarnings) {
          setSim({ ...createInitialSimState(), status: "idle", diagnostics: lint.diagnostics });
          setDiagDialog({ diagnostics: lint.diagnostics, pendingSplitMode: splitMode });
          setStatus(`Linter Warning: ${lint.diagnostics[0]?.message ?? "Review warnings"}`);
          return;
        }

        // Pre-generate runId before awaiting so Stop Simulation can cancel mid-flight (P1-5).
        const requestedRunId = `run_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
        activeRunIdRef.current = requestedRunId;
        const run = await engine.runSimulation(json, activeBaseDir, requestedRunId);
        activeRunIdRef.current = run.runId;
        if (stopRequestedRef.current) {
          await engine.stopSimulation(run.runId).catch(() => {});
          await engine.releaseRun(run.runId).catch(() => {});
          activeRunIdRef.current = null;
          setSim((s) => ({ ...createInitialSimState(), status: "idle", diagnostics: s.diagnostics }));
          setStatus("Simulation stopped by user.");
          return;
        }
        const syncedSchema = buildSyncedCircuitSchema(activeDoc.circuit);
        let tStop = syncedSchema.simulation.t_stop || 0.01;
        const chunks: typeof sim.chunks = {};
        const metrics: typeof sim.metrics = {};

        for (const sig of run.signals) {
          if (stopRequestedRef.current) {
            await engine.stopSimulation(run.runId).catch(() => {});
            await engine.releaseRun(run.runId).catch(() => {});
            activeRunIdRef.current = null;
            setSim((s) => ({ ...createInitialSimState(), status: "idle", diagnostics: s.diagnostics }));
            setStatus("Simulation stopped by user.");
            return;
          }
          chunks[sig] = await engine.getWaveformChunk({
            runId: run.runId,
            signal: sig,
            tStart: 0,
            tEnd: tStop,
            pixelWidth: 800,
            mode: "minmax",
          });
          metrics[sig] = await engine.getMetrics(run.runId, sig);
        }

        // Cross-check actual last timestamp from waveform chunk (V1.2.0 SimControl sync guard)
        const firstSig = run.signals[0];
        const firstChunk = firstSig ? chunks[firstSig] : undefined;
        if (firstChunk && firstChunk.time.length > 1) {
          const actualLastT = firstChunk.time[firstChunk.time.length - 1];
          if (Number.isFinite(actualLastT) && actualLastT > 0) {
            tStop = actualLastT;
          }
        }

        const serialLogs = await engine.getSerialLogs(run.runId).catch(() => []);
        const thermalSummary = await engine.getThermalSummary(run.runId).catch(() => null);
        const solverWarningDiags: LintDiagnostic[] = (run.warnings ?? []).map((msg) => ({
          code: "SOLVER_WARNING",
          severity: "warning",
          message: msg,
          targetType: "global",
        }));
        const allDiagnostics = [...lint.diagnostics, ...solverWarningDiags];

        setSim({
          status: "done",
          runId: run.runId,
          tStop,
          resultFileName: activeDoc.fileName.replace(".esim.json", ".esim.res"),
          signals: run.signals,
          diagnostics: allDiagnostics,
          serialLogs,
          thermalSummary,
          chunks,
          metrics,
        });

        const pts = chunks[run.signals[0]]?.pointCount ?? 0;
        const warnSuffix =
          solverWarningDiags.length > 0 ? ` | ${solverWarningDiags.length} warning(s)` : "";
        if (run.signals.length === 0) {
          setStatus(
            `Simulation complete (${activeDoc.fileName}), but no V-Probe / I-Probe placed on schematic.${warnSuffix}`,
          );
          return;
        }

        setUi((u) => ({
          ...u,
          simviewOpen: true,
          simviewMinimized: false,
          simviewMode: splitMode ? "split" : u.simviewMode === "split" ? "floating" : u.simviewMode,
          statusMessage: `Simulation complete (${activeDoc.fileName}) | Solver: ${activeDoc.circuit.simulation.solver} | ${pts} Binary Points${warnSuffix}`,
        }));
      } catch (err) {
        activeRunIdRef.current = null;
        const message = err instanceof Error ? err.message : String(err);
        if (message.startsWith("MCU_COMPILE_DIAGNOSTICS:")) {
          try {
            const parsed = JSON.parse(
              message.slice("MCU_COMPILE_DIAGNOSTICS:".length),
            ) as LintDiagnostic[];
            if (Array.isArray(parsed) && parsed.length > 0) {
              setSim({ ...createInitialSimState(), status: "error", diagnostics: parsed });
              setDiagDialog({ diagnostics: parsed });
              const firstLine = parsed[0]?.line;
              if (firstLine) {
                setFocusCodeLine(firstLine);
                setUi((u) => ({ ...u, rightDockOpen: true, rightDockTab: "mcu" }));
              }
              setStatus(`MCU Compile Error: ${parsed[0]?.message ?? "Check firmware"}`);
              return;
            }
          } catch {
            // Fall back to generic solver error below
          }
        }
        const solverDiag: LintDiagnostic = {
          code: "SOLVER_ERROR",
          severity: "error",
          message,
          targetType: "global",
        };
        setSim({ ...createInitialSimState(), status: "error", diagnostics: [solverDiag] });
        setDiagDialog({ diagnostics: [solverDiag] });
        setStatus(`Solver Error: ${message}`);
      }
    },
    [activeDoc.circuit, activeDoc.fileName, activeBaseDir, engine, releaseCurrentRun, setStatus],
  );

  const handleOpenSimview = useCallback(
    (splitMode = false) => {
      setOpenMenu(null);
      if (sim.runId && sim.signals.length > 0) {
        setUi((u) => ({
          ...u,
          simviewOpen: true,
          simviewMinimized: false,
          simviewMode: splitMode ? "split" : "floating",
        }));
      } else {
        void handleRunSimulation(splitMode);
      }
    },
    [sim.runId, sim.signals.length, handleRunSimulation],
  );

  const handleCloseSimview = useCallback(() => {
    releaseCurrentRun();
    setSim((s) => ({
      ...createInitialSimState(),
      diagnostics: s.diagnostics,
      serialLogs: s.serialLogs,
      thermalSummary: s.thermalSummary,
    }));
    setUi((u) => ({ ...u, simviewOpen: false, simviewMinimized: false }));
  }, [releaseCurrentRun]);

  const handleSaveResult = useCallback(async () => {
    if (!sim.runId) {
      setStatus("Run a simulation first before saving .esim.res.");
      return;
    }
    try {
      const bytes = await engine.saveResult(sim.runId);
      if (bytes && bytes.length > 0) {
        const resName = activeDoc.fileName.replace(".esim.json", ".esim.res");
        downloadBinaryFile(resName, bytes, "application/octet-stream");
        setStatus(`Saved simulation result to ${resName}`);
      } else {
        setStatus("Saved simulation result (.esim.res).");
      }
    } catch (err) {
      setStatus(`Save .esim.res failed: ${String(err)}`);
    }
  }, [sim.runId, engine, activeDoc.fileName, setStatus]);

  const loadOpenedResult = useCallback(
    async (info: { runId: string; fileName: string; signals: string[]; tStop: number }) => {
      releaseCurrentRun();
      const chunks: typeof sim.chunks = {};
      const metrics: typeof sim.metrics = {};
      for (const sig of info.signals) {
        chunks[sig] = await engine.getWaveformChunk({
          runId: info.runId,
          signal: sig,
          tStart: 0,
          tEnd: info.tStop,
          pixelWidth: 800,
          mode: "minmax",
        });
        metrics[sig] = await engine.getMetrics(info.runId, sig);
      }
      const serialLogs = await engine.getSerialLogs(info.runId).catch(() => []);
      const thermalSummary = await engine.getThermalSummary(info.runId).catch(() => null);
      setSim({
        status: "done",
        runId: info.runId,
        tStop: info.tStop,
        resultFileName: info.fileName,
        signals: info.signals,
        diagnostics: [],
        serialLogs,
        thermalSummary,
        chunks,
        metrics,
      });
      setUi((u) => ({
        ...u,
        simviewOpen: true,
        simviewMinimized: false,
        statusMessage: `Opened simulation result: ${info.fileName} (${info.signals.length} signals)`,
      }));
    },
    [engine, releaseCurrentRun],
  );

  const handleOpenResultPrompt = useCallback(async () => {
    setOpenMenu(null);
    if (ui.capabilities?.supportsNativeDialog) {
      try {
        const info = await engine.openResult();
        await loadOpenedResult(info);
      } catch (err) {
        setStatus(`Open .esim.res failed: ${String(err)}`);
      }
    } else {
      resInputRef.current?.click();
    }
  }, [ui.capabilities?.supportsNativeDialog, engine, loadOpenedResult, setStatus]);

  const handleOpenResultFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const buf = await file.arrayBuffer();
      const info = await engine.openResult({ fileName: file.name, bytes: new Uint8Array(buf) });
      await loadOpenedResult(info);
    } catch (err) {
      setStatus(`Failed to open ${file.name}: ${String(err)}`);
    }
    e.target.value = "";
  };

  const handleUndo = useCallback(() => {
    if (ui.wireStart !== null) {
      setUi((u) => ({ ...u, wireStart: null, statusMessage: "Cancelled in-progress wire." }));
      return;
    }
    setWorkspace((ws) => {
      const res = undoActiveDoc(ws);
      setUi((u) => ({
        ...u,
        selectedCompIds: [],
        selectedWireIds: [],
        statusMessage: res.didUndo ? "Undo completed." : "Nothing to Undo.",
      }));
      return res.state;
    });
  }, [ui.wireStart]);

  const handleRedo = useCallback(() => {
    setWorkspace((ws) => {
      const res = redoActiveDoc(ws);
      setUi((u) => ({
        ...u,
        selectedCompIds: [],
        selectedWireIds: [],
        statusMessage: res.didRedo ? "Redo completed." : "Nothing to Redo.",
      }));
      return res.state;
    });
  }, []);

  const handleRotate = useCallback(() => {
    if (ui.tool === "place" && ui.placingType) {
      setUi((u) => {
        const nextRot = (((u.ghostRot + 90) % 360) as RotationDeg);
        return {
          ...u,
          ghostRot: nextRot,
          statusMessage: `Rotated ${SYMBOL_DEFS[u.placingType!].label} to ${nextRot}°.`,
        };
      });
    } else if (ui.selectedCompIds.length > 0) {
      setWorkspace((ws) => rotateSelectedGroupInActiveDoc(ws, ui.selectedCompIds));
    }
  }, [ui.tool, ui.placingType, ui.selectedCompIds]);

  const handleDelete = useCallback(() => {
    const count =
      ui.selectedCompIds.length + ui.selectedWireIds.length + ui.selectedAnnotationIds.length;
    if (count === 0) return;
    setWorkspace((ws) =>
      deleteSelectedGroupFromActiveDoc(
        ws,
        ui.selectedCompIds,
        ui.selectedWireIds,
        ui.selectedAnnotationIds,
      ),
    );
    setUi((u) => ({
      ...u,
      selectedCompIds: [],
      selectedWireIds: [],
      selectedAnnotationIds: [],
      statusMessage: `Deleted ${count} selected object${count > 1 ? "s" : ""}.`,
    }));
  }, [ui.selectedCompIds, ui.selectedWireIds, ui.selectedAnnotationIds]);

  const handleZoomBy = useCallback((factor: number, clientX?: number, clientY?: number) => {
    const rect = canvasRef.current?.getBoundingClientRect();
    const cx = clientX !== undefined && rect ? clientX - rect.left : (rect?.width ?? 800) / 2;
    const cy = clientY !== undefined && rect ? clientY - rect.top : (rect?.height ?? 500) / 2;
    setUi((u) => {
      const next = zoomToCursor({ zoom: u.zoom, panX: u.panX, panY: u.panY }, factor, cx, cy);
      return { ...u, zoom: next.zoom, panX: next.panX, panY: next.panY };
    });
  }, []);

  const handleFitToPage = useCallback(
    (targetCircuit = activeDoc.circuit) => {
      const canvas = canvasRef.current;
      const vp = computeFitToCircuitViewport(
        targetCircuit,
        canvas?.clientWidth ?? 800,
        canvas?.clientHeight ?? 500,
      );
      setUi((u) => ({ ...u, zoom: vp.zoom, panX: vp.panX, panY: vp.panY }));
    },
    [activeDoc.circuit],
  );

  useEffect(() => {
    const raf = requestAnimationFrame(() => handleFitToPage(activeDoc.circuit));
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workspace.activeDocId]);

  const handleSwitchDoc = useCallback(
    (docId: string) => {
      releaseCurrentRun();
      setShowHome(false);
      setWorkspace((ws) => switchActiveDoc(ws, docId));
      setSim(createInitialSimState());
      setDiagDialog(null);
      setUi((u) => ({
        ...u,
        selectedCompIds: [],
        selectedWireIds: [],
        marqueeRect: null,
        editingCompId: null,
        wireStart: null,
        simviewOpen: false,
        simviewMinimized: false,
      }));
    },
    [releaseCurrentRun],
  );

  const finalizeCloseTab = useCallback(
    (docId: string, clearSavedAuto = false) => {
      const target = workspace.docs.find((d) => d.id === docId);
      if (!target) return;
      if (clearSavedAuto) {
        void clearAutosave(docId);
      }
      releaseCurrentRun();
      setWorkspace((ws) => closeTab(ws, docId));
      setDocFilePaths((prev) => {
        const next = { ...prev };
        delete next[docId];
        return next;
      });
      setDocBaseDirs((prev) => {
        const next = { ...prev };
        delete next[docId];
        return next;
      });
      setSimviewScreensByDoc((prev) => {
        const next = { ...prev };
        delete next[docId];
        return next;
      });
      setSim(createInitialSimState());
      setDiagDialog(null);
      setUi((u) => ({
        ...u,
        selectedCompIds: [],
        selectedWireIds: [],
        selectedAnnotationIds: [],
        marqueeRect: null,
        editingCompId: null,
        wireStart: null,
        simviewOpen: false,
        simviewMinimized: false,
        statusMessage: `Closed ${target.fileName}.`,
      }));
    },
    [workspace.docs, releaseCurrentRun],
  );

  const handleCloseTab = useCallback(
    (docId: string) => {
      const target = workspace.docs.find((d) => d.id === docId);
      if (!target) return;
      if (target.dirty) {
        setCloseTabPromptDocId(docId);
        return;
      }
      finalizeCloseTab(docId, true);
    },
    [workspace.docs, finalizeCloseTab],
  );

  const handleNewBlankTab = useCallback(() => {
    releaseCurrentRun();
    setShowHome(false);
    setWorkspace((ws) => addBlankTab(ws));
    setSim(createInitialSimState());
    setDiagDialog(null);
    setUi((u) => ({
      ...u,
      selectedCompIds: [],
      selectedWireIds: [],
      selectedAnnotationIds: [],
      marqueeRect: null,
      editingCompId: null,
      wireStart: null,
      simviewOpen: false,
      simviewMinimized: false,
      statusMessage: "Created new schematic tab.",
    }));
  }, [releaseCurrentRun]);

  const runOpenCircuitDialog = useCallback(async () => {
    if (isDesktop) {
      try {
        const opened = await openCircuitJsonDialog();
        if (!opened) return;
        releaseCurrentRun();
        setShowHome(false);
        recordRecentFile({ name: opened.fileName, path: opened.filePath });
        setWorkspace((ws) => {
          const { state, docId } = openCircuitInNewTab(ws, opened.fileName, opened.circuit);
          setDocFilePaths((prev) => ({ ...prev, [docId]: opened.filePath }));
          setDocBaseDirs((prev) => ({ ...prev, [docId]: extractDirName(opened.filePath) }));
          return state;
        });
        setSim(createInitialSimState());
        setUi((u) => ({
          ...u,
          selectedCompIds: [],
          selectedWireIds: [],
          selectedAnnotationIds: [],
          simviewOpen: false,
          simviewMinimized: false,
          statusMessage: `Opened ${opened.fileName}`,
        }));
        requestAnimationFrame(() => handleFitToPage(opened.circuit));
      } catch (err) {
        setStatus(`Open .esim.json failed: ${String(err)}`);
      }
      return;
    }
    fileInputRef.current?.click();
  }, [isDesktop, releaseCurrentRun, recordRecentFile, handleFitToPage, setStatus]);

  const handleOpenCircuitPrompt = useCallback(async () => {
    await runOpenCircuitDialog();
  }, [runOpenCircuitDialog]);

  const handleReloadActiveFileFromDisk = useCallback(async () => {
    const filePath = docFilePaths[activeDoc.id];
    if (!filePath) {
      setStatus("Reload from Disk (F5): open or save a local .esim.json file in Desktop mode first.");
      return;
    }
    try {
      const text = await readWorkspaceTextFile(filePath);
      const parsed = parseCircuitFile(text);
      releaseCurrentRun();
      setWorkspace((ws) => loadCircuitIntoActiveDoc(ws, activeDoc.fileName, parsed));
      setSim(createInitialSimState());
      setDiagDialog(null);
      setUi((u) => ({
        ...u,
        selectedCompIds: [],
        selectedWireIds: [],
        selectedAnnotationIds: [],
        simviewOpen: false,
        simviewMinimized: false,
        statusMessage: `Reloaded ${activeDoc.fileName} from disk.`,
      }));
      requestAnimationFrame(() => handleFitToPage(parsed));
    } catch (err) {
      setStatus(`Reload from Disk failed: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [activeDoc.id, activeDoc.fileName, docFilePaths, releaseCurrentRun, handleFitToPage, setStatus]);

  const handleCopy = useCallback(() => {
    if (ui.selectedCompIds.length === 0) return;
    const snapshots: CopiedComponentSnapshot[] = [];
    for (const cid of ui.selectedCompIds) {
      const comp = activeDoc.circuit.electrical.find((c) => c.id === cid);
      const layout = activeDoc.circuit.layout.components[cid];
      if (comp && layout) {
        snapshots.push({
          component: structuredClone(comp),
          layout: structuredClone(layout),
        });
      }
    }
    if (snapshots.length === 0) return;
    clipboardRef.current = snapshots;
    pasteCountRef.current = 0;
    setStatus(`Copied ${snapshots.length} component${snapshots.length > 1 ? "s" : ""}.`);
  }, [ui.selectedCompIds, activeDoc.circuit, setStatus]);

  const handlePaste = useCallback(() => {
    if (clipboardRef.current.length === 0) return;
    pasteCountRef.current += 1;
    const step = 20 * pasteCountRef.current;
    setWorkspace((ws) => {
      const { state, createdIds } = pasteComponentsIntoActiveDoc(ws, clipboardRef.current, step, step);
      if (createdIds.length > 0) {
        setUi((u) => ({
          ...u,
          tool: "select",
          placingType: null,
          placingPart: null,
          selectedCompIds: createdIds,
          selectedWireIds: [],
          selectedAnnotationIds: [],
          statusMessage: `Pasted ${createdIds.length} component${createdIds.length > 1 ? "s" : ""} (${createdIds.join(", ")}).`,
        }));
      }
      return state;
    });
  }, []);

  const handleSelectAll = useCallback(() => {
    const allCompIds = activeDoc.circuit.electrical.map((c) => c.id);
    const allWireIds = activeDoc.circuit.layout.wires.map((w) => w.id);
    const allAnnIds = (activeDoc.circuit.layout.annotations ?? []).map((a) => a.id);
    setUi((u) => ({
      ...u,
      selectedCompIds: allCompIds,
      selectedWireIds: allWireIds,
      selectedAnnotationIds: allAnnIds,
      statusMessage: `Selected all (${allCompIds.length} components, ${allWireIds.length} wires).`,
    }));
  }, [activeDoc.circuit]);

  const handleSaveAsJson = useCallback(async () => {
    try {
      const res = await downloadCircuitJson(activeDoc.fileName, activeDoc.circuit);
      if (res.saved) {
        const nextName = res.fileName ?? (res.filePath ? extractBaseName(res.filePath) : activeDoc.fileName);
        if (res.filePath) {
          setDocFilePaths((prev) => ({ ...prev, [activeDoc.id]: res.filePath }));
          setDocBaseDirs((prev) => ({ ...prev, [activeDoc.id]: extractDirName(res.filePath!) }));
        }
        setWorkspace((ws) => renameActiveDocAndMarkClean(ws, nextName));
        void clearAutosave(activeDoc.id);
        setStatus(`Saved ${nextName}`);
      }
    } catch (err) {
      setStatus(`Save As .esim.json failed: ${String(err)}`);
    }
  }, [activeDoc.id, activeDoc.fileName, activeDoc.circuit, setStatus]);

  const handleSaveJson = useCallback(async () => {
    const existingPath = docFilePaths[activeDoc.id];
    if (isDesktop && existingPath) {
      try {
        await saveCircuitJsonToPath(existingPath, activeDoc.circuit);
        setWorkspace((ws) => markActiveDocClean(ws));
        void clearAutosave(activeDoc.id);
        setStatus(`Saved ${activeDoc.fileName}`);
      } catch (err) {
        setStatus(`Save .esim.json failed: ${String(err)}`);
      }
      return;
    }
    await handleSaveAsJson();
  }, [isDesktop, docFilePaths, activeDoc.id, activeDoc.fileName, activeDoc.circuit, handleSaveAsJson, setStatus]);

  // Periodic 30-second Auto-save (Desktop Tauri temp file + Web IndexedDB)
  useEffect(() => {
    if (!activeDoc.dirty) return;
    const timer = window.setInterval(() => {
      void autosaveCircuit(activeDoc.id, activeDoc.circuit);
    }, 30_000);
    return () => window.clearInterval(timer);
  }, [activeDoc.id, activeDoc.dirty, activeDoc.circuit]);

  const handleLoadExample = useCallback(
    (fileName: string, template: typeof BUCK_CLOSED_LOOP_PI_EXAMPLE) => {
      releaseCurrentRun();
      setShowHome(false);
      recordRecentFile({ name: fileName });
      const cloned = structuredClone(template);
      setWorkspace((ws) => {
        const { state, docId } = openCircuitInNewTab(ws, fileName, cloned);
        setDocFilePaths((prev) => ({ ...prev, [docId]: undefined }));
        setDocBaseDirs((prev) => ({ ...prev, [docId]: undefined }));
        return state;
      });
      setSim(createInitialSimState());
      setDiagDialog(null);
      setUi((u) => ({
        ...u,
        selectedCompIds: [],
        selectedWireIds: [],
        selectedAnnotationIds: [],
        simviewOpen: false,
        simviewMinimized: false,
        statusMessage: `Loaded example: ${fileName}. Press F8 to simulate.`,
      }));
      requestAnimationFrame(() => handleFitToPage(cloned));
    },
    [releaseCurrentRun, recordRecentFile, handleFitToPage],
  );

  const handleLoadExampleUrl = useCallback(
    async (fileName: string, url: string, fallbackTemplate?: typeof BUCK_CLOSED_LOOP_PI_EXAMPLE) => {
      try {
        const res = await fetch(url);
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const text = await res.text();
        const parsed = parseCircuitFile(text);
        releaseCurrentRun();
        setShowHome(false);
        recordRecentFile({ name: fileName, url });
        setWorkspace((ws) => {
          const { state, docId } = openCircuitInNewTab(ws, fileName, parsed);
          setDocFilePaths((prev) => ({ ...prev, [docId]: undefined }));
          setDocBaseDirs((prev) => ({ ...prev, [docId]: undefined }));
          return state;
        });
        setSim(createInitialSimState());
        setDiagDialog(null);
        setUi((u) => ({
          ...u,
          selectedCompIds: [],
          selectedWireIds: [],
          selectedAnnotationIds: [],
          simviewOpen: false,
          simviewMinimized: false,
          statusMessage: `Loaded example: ${fileName}. Press F8 to simulate.`,
        }));
        requestAnimationFrame(() => handleFitToPage(parsed));
      } catch (err) {
        if (fallbackTemplate) {
          handleLoadExample(fileName, fallbackTemplate);
        } else {
          setStatus(`Failed to load example ${fileName}: ${String(err)}`);
        }
      }
    },
    [releaseCurrentRun, recordRecentFile, handleFitToPage, handleLoadExample, setStatus],
  );

  const handleOpenSimControl = useCallback(() => {
    const simComp = activeDoc.circuit.electrical.find((c) => c.type === "SimControl");
    if (simComp) {
      setUi((u) => ({
        ...u,
        selectedCompIds: [simComp.id],
        selectedWireIds: [],
        editingCompId: simComp.id,
      }));
    } else {
      selectTool("SimControl");
      setStatus("Place SimCtrl on schematic, or double-click an existing SimCtrl block to configure dt / T_total / Solver.");
    }
  }, [activeDoc.circuit.electrical, selectTool, setStatus]);

  const handleToggleDarkTheme = useCallback(() => {
    setUi((u) => {
      const nextTheme = u.theme === "light" ? "dark" : "light";
      return {
        ...u,
        theme: nextTheme,
        statusMessage:
          nextTheme === "dark"
            ? "Switched to Dark CAD Theme."
            : "Switched to Classic PSIM Light CAD Theme.",
      };
    });
  }, []);

  const handleExportCsv = useCallback(async () => {
    if (!sim.runId) {
      await handleRunSimulation(false);
      return;
    }
    const bytes = await engine.exportCsv(sim.runId, sim.signals);
    if (!bytes) return;
    downloadBinaryFile("openesim_waveform.csv", bytes, "text/csv");
    setStatus("Exported waveform to openesim_waveform.csv");
  }, [sim.runId, sim.signals, engine, handleRunSimulation, setStatus]);

  const handleExportSchematicPng = useCallback(async () => {
    try {
      const bytes = await exportCroppedSchematicPng(activeDoc.circuit, ui.theme, 32, 2);
      if (!bytes || bytes.length === 0) {
        setStatus("Failed to export schematic image.");
        return;
      }
      const pngName = activeDoc.fileName.replace(/\.esim\.json$/i, "").replace(/\.json$/i, "") + ".png";
      const saved = await downloadBinaryFile(pngName, bytes, "image/png");
      if (saved) {
        setStatus(`Exported cropped schematic PNG to ${pngName}`);
      }
    } catch (err) {
      setStatus(`Export schematic PNG failed: ${String(err)}`);
    }
  }, [activeDoc.circuit, activeDoc.fileName, ui.theme, setStatus]);

  const openDroppedDiskPath = useCallback(
    async (filePath: string) => {
      const lower = filePath.toLowerCase();
      if (lower.endsWith(".res") || lower.endsWith(".esim.res")) {
        try {
          const info = await engine.openResult(filePath);
          await loadOpenedResult(info);
        } catch (err) {
          setStatus(`Open dropped .esim.res failed: ${String(err)}`);
        }
        return;
      }
      if (!lower.endsWith(".json") && !lower.endsWith(".esim.json")) {
        setStatus(`Unsupported dropped file: ${extractBaseName(filePath)}`);
        return;
      }
      const doOpen = async () => {
        try {
          const text = await readWorkspaceTextFile(filePath);
          const parsed = parseCircuitFile(text);
          const baseName = extractBaseName(filePath);
          releaseCurrentRun();
          setWorkspace((ws) => {
            const { state, docId } = openCircuitInNewTab(ws, baseName, parsed);
            setDocFilePaths((prev) => ({ ...prev, [docId]: filePath }));
            setDocBaseDirs((prev) => ({ ...prev, [docId]: extractDirName(filePath) }));
            return state;
          });
          setSim(createInitialSimState());
          setDiagDialog(null);
          setUi((u) => ({
            ...u,
            selectedCompIds: [],
            selectedWireIds: [],
            selectedAnnotationIds: [],
            simviewOpen: false,
            simviewMinimized: false,
            statusMessage: `Opened ${baseName} in tab`,
          }));
          requestAnimationFrame(() => handleFitToPage(parsed));
        } catch (err) {
          setStatus(`Failed to open file: ${String(err)}`);
        }
      };
      await doOpen();
    },
    [engine, loadOpenedResult, releaseCurrentRun, handleFitToPage, setStatus],
  );

  // Tauri Desktop Drag-and-Drop + Single-Instance "openesim:open-file-tab" listener (V1.3.0)
  useEffect(() => {
    const onCustomDrop = (ev: Event) => {
      const detail = (ev as CustomEvent<{ paths?: string[]; filePath?: string } | string>).detail;
      const target =
        typeof detail === "string" ? detail : detail?.filePath ?? detail?.paths?.[0];
      if (target) void openDroppedDiskPath(target);
    };
    window.addEventListener("openesim:file-drop", onCustomDrop);
    window.addEventListener("openesim:open-file-tab", onCustomDrop);

    let unlistenDrop: (() => void) | null = null;
    let unlistenSingleInst: (() => void) | null = null;
    if (isDesktop) {
      import("@tauri-apps/api/webview")
        .then(({ getCurrentWebview }) =>
          getCurrentWebview().onDragDropEvent((event) => {
            const payload = event.payload;
            if (payload.type === "enter" || payload.type === "over") {
              setIsDraggingFile(true);
            } else if (payload.type === "leave") {
              setIsDraggingFile(false);
            } else if (payload.type === "drop") {
              setIsDraggingFile(false);
              const firstPath = payload.paths?.[0];
              if (firstPath) void openDroppedDiskPath(firstPath);
            }
          }),
        )
        .then((fn) => {
          unlistenDrop = fn;
        })
        .catch(() => {});

      import("@tauri-apps/api/event")
        .then(({ listen }) =>
          listen<string>("openesim:open-file-tab", (ev) => {
            if (typeof ev.payload === "string" && ev.payload.trim()) {
              void openDroppedDiskPath(ev.payload);
            }
          }),
        )
        .then((fn) => {
          unlistenSingleInst = fn;
        })
        .catch(() => {});
    }

    return () => {
      window.removeEventListener("openesim:file-drop", onCustomDrop);
      window.removeEventListener("openesim:open-file-tab", onCustomDrop);
      if (unlistenDrop) unlistenDrop();
      if (unlistenSingleInst) unlistenSingleInst();
    };
  }, [isDesktop, openDroppedDiskPath]);

  const handleWebFileDrop = useCallback(
    (e: React.DragEvent<HTMLDivElement>) => {
      e.preventDefault();
      e.stopPropagation();
      setIsDraggingFile(false);
      const file = e.dataTransfer.files?.[0];
      if (!file) return;
      const lower = file.name.toLowerCase();
      if (lower.endsWith(".res") || lower.endsWith(".esim.res")) {
        void file
          .arrayBuffer()
          .then((buf) => engine.openResult({ fileName: file.name, bytes: new Uint8Array(buf) }))
          .then((info) => loadOpenedResult(info))
          .catch((err) => setStatus(`Failed to open ${file.name}: ${String(err)}`));
        return;
      }
      if (!lower.endsWith(".json") && !lower.endsWith(".esim.json")) {
        setStatus(`Unsupported dropped file: ${file.name} (expected .esim.json or .esim.res)`);
        return;
      }
      const doLoadWeb = () => {
        void file
          .text()
          .then((text) => {
            const parsed = parseCircuitFile(text);
            releaseCurrentRun();
            setDocFilePaths((prev) => ({ ...prev, [activeDoc.id]: undefined }));
            setDocBaseDirs((prev) => ({ ...prev, [activeDoc.id]: undefined }));
            setWorkspace((ws) => loadCircuitIntoActiveDoc(ws, file.name, parsed));
            setSim(createInitialSimState());
            setDiagDialog(null);
            setUi((u) => ({
              ...u,
              selectedCompIds: [],
              selectedWireIds: [],
              selectedAnnotationIds: [],
              simviewOpen: false,
              simviewMinimized: false,
              statusMessage: `Opened ${file.name} (Drag & Drop)`,
            }));
            requestAnimationFrame(() => handleFitToPage(parsed));
          })
          .catch((err) => setStatus(`Failed to parse ${file.name}: ${String(err)}`));
      };
      if (activeDoc.dirty) {
        setPendingDirtyAction({
          promptText: `Save changes to ${activeDoc.fileName} before opening ${file.name}?`,
          run: doLoadWeb,
        });
        return;
      }
      doLoadWeb();
    },
    [activeDoc.id, activeDoc.dirty, activeDoc.fileName, engine, loadOpenedResult, releaseCurrentRun, handleFitToPage, setStatus],
  );

  useEffect(() => {
    return attachCanvasShortcuts({
      onEscape: () => {
        setOpenMenu(null);
        setDiagDialog(null);
        setUi((u) => ({
          ...u,
          tool: "select",
          placingType: null,
          placingPart: null,
          wireStart: null,
          annotationDrag: null,
          marqueeRect: null,
          editingCompId: null,
          statusMessage: DEFAULT_STATUS_MSG,
        }));
      },
      onWire: () => selectTool("wire"),
      onRotate: handleRotate,
      onNetLabel: () => selectTool("NetLabel"),
      onDelete: handleDelete,
      onRunSim: () => void handleRunSimulation(false),
      onUndo: handleUndo,
      onRedo: handleRedo,
      onZoomIn: () => handleZoomBy(1.2),
      onZoomOut: () => handleZoomBy(1 / 1.2),
      onFitToPage: () => handleFitToPage(),
      onSpaceChange: (down) =>
        setUi((u) => {
          if (down && u.wireStart !== null) {
            return { ...u, wireCornerMode: u.wireCornerMode === "hv" ? "vh" : "hv" };
          }
          return { ...u, spaceDown: down };
        }),
      onNewTab: handleNewBlankTab,
      onSave: () => void handleSaveJson(),
      onSaveAs: () => void handleSaveAsJson(),
      onCopy: handleCopy,
      onPaste: handlePaste,
      onSelectAll: handleSelectAll,
      onReloadFromDisk: () => void handleReloadActiveFileFromDisk(),
    });
  }, [
    selectTool,
    handleRotate,
    handleDelete,
    handleRunSimulation,
    handleUndo,
    handleRedo,
    handleZoomBy,
    handleFitToPage,
    handleNewBlankTab,
    handleSaveJson,
    handleSaveAsJson,
    handleCopy,
    handlePaste,
    handleSelectAll,
    handleReloadActiveFileFromDisk,
  ]);

  useEffect(() => {
    if (isHomeView) return;
    const draw = () => {
      if (canvasRef.current) {
        renderSchematic(canvasRef.current, activeDoc.circuit, ui, sim.diagnostics);
      }
    };
    draw();
    window.addEventListener("resize", draw);
    return () => window.removeEventListener("resize", draw);
  }, [isHomeView, activeDoc.circuit, ui, sim.diagnostics]);

  const toolCallbacks: CanvasToolCallbacks = useMemo(
    () => ({
      onSelectGroup: (compIds, wireIds, annotationIds = []) =>
        setUi((u) => ({
          ...u,
          selectedCompIds: compIds,
          selectedWireIds: wireIds,
          selectedAnnotationIds: annotationIds,
        })),
      onSetMarquee: (rect) => setUi((u) => ({ ...u, marqueeRect: rect })),
      onPlaceComponent: (type, x, y, rot) => {
        const part = ui.placingPart && ui.placingPart.component_type === type ? ui.placingPart : null;
        setWorkspace((ws) => {
          const { state, createdId, blocked } = addComponentToActiveDoc(
            ws,
            type,
            x,
            y,
            rot,
            part?.params,
            part?.part_id,
          );
          if (blocked) {
            setStatus("Cannot place component directly on top of another component.");
            return ws;
          }
          setStatus(
            `Placed ${createdId}${part ? ` [${part.part_id}]` : ""} at (${x}, ${y}). Click again to stamp more, Right-Click to rotate, ESC to exit.`,
          );
          return state;
        });
      },
      onCreateAnnotation: (kind, x1, y1, x2, y2) => {
        const id = `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
        const ann =
          kind === "text"
            ? {
                id,
                kind: "text" as const,
                x: x1,
                y: y1,
                text: "Note",
                color: ui.theme === "dark" ? "#f1f5f9" : "#1f4e8c",
                fontSize: 13,
              }
            : {
                id,
                kind,
                x: x1,
                y: y1,
                x2: x2 ?? x1 + 80,
                y2: y2 ?? y1 + 40,
                color: "#64748b",
                dashed: kind === "rect",
              };
        setWorkspace((ws) => addAnnotationToActiveDoc(ws, ann));
        setUi((u) => ({
          ...u,
          tool: "select",
          selectedCompIds: [],
          selectedWireIds: [],
          selectedAnnotationIds: [id],
          annotationDrag: null,
          statusMessage:
            kind === "text"
              ? "Placed text note — edit text, color, or size in Quick Style Bar above."
              : `Placed ${kind} annotation — customize style in bar above or press Del to remove.`,
        }));
      },
      onSetAnnotationDrag: (drag) => setUi((u) => ({ ...u, annotationDrag: drag })),
      onMoveAnnotations: (annIds, dx, dy) =>
        setWorkspace((ws) => moveAnnotationsInActiveDoc(ws, annIds, dx, dy)),
      onStartWire: (pt) => setUi((u) => ({ ...u, wireStart: pt, wireCornerMode: "hv" })),
      onCommitWire: (points) => {
        setWorkspace((ws) => addWireToActiveDoc(ws, points));
        setUi((u) => ({ ...u, wireStart: null }));
      },
      onCancelWire: () => setUi((u) => ({ ...u, wireStart: null })),
      onSetWireCornerMode: (mode) => setUi((u) => (u.wireCornerMode === mode ? u : { ...u, wireCornerMode: mode })),
      onRotateGhost: () =>
        setUi((u) => {
          const nextRot = (((u.ghostRot + 90) % 360) as RotationDeg);
          const lbl = u.placingType ? SYMBOL_DEFS[u.placingType].label : "Element";
          return { ...u, ghostRot: nextRot, statusMessage: `Rotated ${lbl} to ${nextRot}°.` };
        }),
      onRotateSelected: (compIds) => setWorkspace((ws) => rotateSelectedGroupInActiveDoc(ws, compIds)),
      onExitToSelect: () => selectTool("select"),
      onStartPan: () => setUi((u) => ({ ...u, isPanning: true })),
      onPanMove: (panX, panY) => setUi((u) => ({ ...u, panX, panY })),
      onEndPan: () => setUi((u) => ({ ...u, isPanning: false })),
      onBeginDragUndo: () => setWorkspace((ws) => pushUndoForActiveDoc(ws)),
      onMoveCompGroup: (compIds, dx, dy) =>
        setWorkspace((ws) => moveSelectedGroupInActiveDoc(ws, compIds, dx, dy)),
      onDragWireSegment: (wireId, segIdx, newX, newY) =>
        setWorkspace((ws) => dragWireSegmentInActiveDoc(ws, wireId, segIdx, newX, newY)),
      onMoveLabelOffset: (compId, offX, offY) =>
        setWorkspace((ws) => updateComponentLabelOffsetInActiveDoc(ws, compId, offX, offY)),
      onHoverUpdate: (gx, gy, hoveredCompId, hoveredPin, hoveredLabelCompId) =>
        setUi((u) => {
          const samePin =
            u.hoveredPin?.compId === hoveredPin?.compId &&
            u.hoveredPin?.pinIndex === hoveredPin?.pinIndex;
          if (
            u.cursorWorld.x === gx &&
            u.cursorWorld.y === gy &&
            u.hoveredCompId === hoveredCompId &&
            u.hoveredLabelCompId === hoveredLabelCompId &&
            samePin
          ) {
            return u;
          }
          return {
            ...u,
            cursorWorld: { x: gx, y: gy },
            hoveredCompId,
            hoveredPin,
            hoveredLabelCompId,
          };
        }),
      onDoubleClickComp: (compId) =>
        setUi((u) => ({
          ...u,
          selectedCompIds: [compId],
          selectedWireIds: [],
          editingCompId: compId,
        })),
      onStatus: setStatus,
    }),
    [selectTool, setStatus, ui.placingPart, ui.theme],
  );

  useEffect(() => {
    const onUp = () => handleToolMouseUp(dragRef.current, activeDoc.circuit, ui, toolCallbacks);
    window.addEventListener("mouseup", onUp);
    return () => window.removeEventListener("mouseup", onUp);
  }, [activeDoc.circuit, ui, toolCallbacks]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      handleZoomBy(e.deltaY < 0 ? 1.15 : 1 / 1.15, e.clientX, e.clientY);
    };
    canvas.addEventListener("wheel", onWheel, { passive: false });
    return () => canvas.removeEventListener("wheel", onWheel);
  }, [handleZoomBy, startupStage, isHomeView]);

  const handleOpenFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    file.text().then((txt) => {
      try {
        releaseCurrentRun();
        const parsed = parseCircuitFile(txt);
        setShowHome(false);
        recordRecentFile({ name: file.name });
        setWorkspace((ws) => {
          const { state, docId } = openCircuitInNewTab(ws, file.name, parsed);
          setDocFilePaths((prev) => ({ ...prev, [docId]: undefined }));
          setDocBaseDirs((prev) => ({ ...prev, [docId]: undefined }));
          return state;
        });
        setSim(createInitialSimState());
        setUi((u) => ({
          ...u,
          selectedCompIds: [],
          selectedWireIds: [],
          simviewOpen: false,
          simviewMinimized: false,
          statusMessage: `Opened ${file.name}`,
        }));
        requestAnimationFrame(() => handleFitToPage(parsed));
      } catch (err) {
        setStatus(String(err));
      }
    });
    e.target.value = "";
  };

  const handleCreateFirmware = useCallback(
    async (relPath: string, board: string) => {
      try {
        const created = await engine.createFirmwareFile(relPath, board, activeBaseDir);
        setStatus(`Created firmware file: ${created}`);
      } catch (err) {
        setStatus(err instanceof Error ? err.message : String(err));
      }
    },
    [engine, activeBaseDir, setStatus],
  );

  const handleOpenInVscode = useCallback(
    async (filePath: string) => {
      try {
        await engine.openInVscode(filePath, activeBaseDir);
        setStatus(`Opened ${filePath} in VS Code.`);
      } catch (err) {
        setStatus(err instanceof Error ? err.message : String(err));
      }
    },
    [engine, activeBaseDir, setStatus],
  );

  const handleToggleMcuBundle = useCallback(
    (mcuId: string, code: string) => {
      const existing = activeDoc.circuit.mcu.find((m) => m.id === mcuId);
      if (existing?.firmware) {
        setWorkspace((ws) =>
          updateMcuBlockInActiveDoc(ws, {
            ...existing,
            firmware: null,
            code,
          }),
        );
        setStatus(`Bundled ${mcuId} firmware into .esim.json (Single-File mode).`);
      } else {
        const targetPath = "firmware/buck_pid.cpp";
        setWorkspace((ws) =>
          updateMcuBlockInActiveDoc(ws, {
            id: existing?.id ?? mcuId,
            board: existing?.board ?? "arduino_uno",
            firmware: targetPath,
            code: null,
            pins: existing?.pins ?? { A0: "vout", D9: "gate1" },
          }),
        );
        setStatus(`Switched ${mcuId} to External File mode (${targetPath}).`);
      }
    },
    [activeDoc.circuit.mcu, setStatus],
  );

  const editingComp = ui.editingCompId
    ? activeDoc.circuit.electrical.find((c) => c.id === ui.editingCompId) ?? null
    : null;
  const editingLayout = ui.editingCompId
    ? activeDoc.circuit.layout.components[ui.editingCompId] ?? null
    : null;

  const errorCount = sim.diagnostics.filter((d) => d.severity === "error").length;
  const warningCount = sim.diagnostics.filter((d) => d.severity === "warning").length;
  const firstErrorCode = sim.diagnostics.find((d) => d.severity === "error")?.code;
  const warnPart =
    warningCount > 0 ? `, ${warningCount} Warning${warningCount > 1 ? "s" : ""}` : "";
  const linterLabel =
    errorCount === 0
      ? `Linter: 0 Errors${warnPart}`
      : `Linter: ${errorCount} Error${errorCount > 1 ? "s" : ""}${
          firstErrorCode === "NO_GROUND" ? " (No GND)" : ""
        }${warnPart}`;

  const canvasClass = ui.isPanning
    ? "mode-pan"
    : ui.tool === "wire" ||
      ui.tool === "rect" ||
      ui.tool === "line" ||
      ui.tool === "text" ||
      ui.wireStart !== null ||
      ui.hoveredPin !== null
    ? "mode-wire"
    : ui.tool === "place"
    ? "mode-stamp"
    : "";

  const selectedWireObj =
    ui.selectedWireIds.length === 1 && ui.selectedCompIds.length === 0 && ui.selectedAnnotationIds.length === 0
      ? activeDoc.circuit.layout.wires.find((w) => w.id === ui.selectedWireIds[0]) ?? null
      : null;
  const selectedAnnotationObj =
    ui.selectedAnnotationIds.length === 1 && ui.selectedCompIds.length === 0 && ui.selectedWireIds.length === 0
      ? (activeDoc.circuit.layout.annotations ?? []).find((a) => a.id === ui.selectedAnnotationIds[0]) ?? null
      : null;
  const selectedCompStyleObj =
    ui.selectedCompIds.length === 1 && ui.selectedWireIds.length === 0 && ui.selectedAnnotationIds.length === 0
      ? (() => {
          const cid = ui.selectedCompIds[0];
          const cl = activeDoc.circuit.layout.components[cid];
          return cl ? { id: cid, label_color: cl.label_color, font_size: cl.font_size } : null;
        })()
      : null;

  const capsTooltip = ui.capabilities
    ? `Platform: ${ui.capabilities.platform.toUpperCase()} | Threads: ${ui.capabilities.maxThreads} | Parquet (.esim.res): ${
        ui.capabilities.supportsParquet ? "Yes" : "Preview"
      } | Local C++ Compiler: ${ui.capabilities.localCppCompiler ? "Ready" : "Unavailable"}`
    : "Detecting engine capabilities...";

  const menus: MenuGroup[] = [
    {
      id: "File",
      items: [
        { label: "New Schematic", shortcut: "Ctrl+N", action: handleNewBlankTab },
        { label: "Open .esim.json...", shortcut: "Ctrl+O", action: handleOpenCircuitPrompt },
        { label: "Save .esim.json", shortcut: "Ctrl+S", action: () => void handleSaveJson() },
        { label: "Save As...", shortcut: "Ctrl+Shift+S", action: () => void handleSaveAsJson() },
        { label: "Reload from Disk", shortcut: "F5", action: () => void handleReloadActiveFileFromDisk() },
        { sep: true },
        { label: "Open Simulation Result (.esim.res)...", action: () => void handleOpenResultPrompt() },
        { label: "Export Schematic Image (PNG)...", action: () => void handleExportSchematicPng() },
        { label: "Export Waveform CSV...", action: () => void handleExportCsv() },
        { sep: true },
        {
          label: "Example",
          children: [
            {
              label: "DC-DC (Converter)",
              children: [
                {
                  label: "Buck Converter (24V → 12V)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Buck_24_12.esim.json",
                      "/examples/dc_dc/Buck_24_12.esim.json",
                      BUCK_CONVERTER_EXAMPLE,
                    ),
                },
                {
                  label: "Closed-Loop Buck (PI)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Buck_24_12_PI.esim.json",
                      "/examples/dc_dc/Buck_24_12_PI.esim.json",
                      BUCK_CLOSED_LOOP_PI_EXAMPLE,
                    ),
                },
                {
                  label: "MCU Buck PID (Arduino C++)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "buck_mcu_arduino.esim.json",
                      "/examples/dc_dc/buck_mcu_arduino.esim.json",
                      BUCK_MCU_ARDUINO_EXAMPLE,
                    ),
                },
              ],
            },
            {
              label: "AC-DC (Rectifier)",
              children: [
                {
                  label: "1-Phase Half-Wave Rectifier",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Rectifier_1ph_HalfWave.esim.json",
                      "/examples/ac_dc/Rectifier_1ph_HalfWave.esim.json",
                    ),
                },
                {
                  label: "1-Phase Full-Bridge Rectifier",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Rectifier_1ph_FullBridge.esim.json",
                      "/examples/ac_dc/Rectifier_1ph_FullBridge.esim.json",
                    ),
                },
                {
                  label: "3-Phase Rectifier (With Neutral)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Rectifier_3ph_WithNeutral.esim.json",
                      "/examples/ac_dc/Rectifier_3ph_WithNeutral.esim.json",
                    ),
                },
                {
                  label: "3-Phase Rectifier (No Neutral)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Rectifier_3ph_NoNeutral.esim.json",
                      "/examples/ac_dc/Rectifier_3ph_NoNeutral.esim.json",
                    ),
                },
              ],
            },
            {
              label: "DC-AC (Inverter)",
              children: [
                {
                  label: "1-Phase Inverter",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Inverter_1ph.esim.json",
                      "/examples/dc_ac/Inverter_1ph.esim.json",
                      SPWM_INVERTER_EXAMPLE,
                    ),
                },
                {
                  label: "3-Phase Inverter (R Load)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Inverter_3ph_R.esim.json",
                      "/examples/dc_ac/Inverter_3ph_R.esim.json",
                      SPWM_INVERTER_3PH_EXAMPLE,
                    ),
                },
                {
                  label: "3-Phase Inverter (LCL Filter)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Inverter_3ph_LCL_R.esim.json",
                      "/examples/dc_ac/Inverter_3ph_LCL_R.esim.json",
                    ),
                },
                {
                  label: "3-Phase Inverter (dq PI Control)",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Inverter_3ph_dq_PI_R.esim.json",
                      "/examples/dc_ac/Inverter_3ph_dq_PI_R.esim.json",
                    ),
                },
                {
                  label: "3-Phase FOC PMSM Drive",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Inverter_3ph_FOC_PMSM.esim.json",
                      "/examples/dc_ac/Inverter_3ph_FOC_PMSM.esim.json",
                      PMSM_FOC_EXAMPLE,
                    ),
                },
                {
                  label: "3-Phase V/f Induction Motor",
                  action: () =>
                    void handleLoadExampleUrl(
                      "Inverter_3ph_Vf_InductionMotor.esim.json",
                      "/examples/dc_ac/Inverter_3ph_Vf_InductionMotor.esim.json",
                    ),
                },
              ],
            },
          ],
        },
      ],
    },
    {
      id: "Edit",
      items: [
        { label: "Undo", shortcut: "Ctrl+Z", action: handleUndo },
        { label: "Redo", shortcut: "Ctrl+Y", action: handleRedo },
        { sep: true },
        { label: "Copy", shortcut: "Ctrl+C", action: handleCopy },
        { label: "Paste", shortcut: "Ctrl+V", action: handlePaste },
        { label: "Select All", shortcut: "Ctrl+A", action: handleSelectAll },
        { sep: true },
        { label: "Rotate 90°", shortcut: "R", action: handleRotate },
        { label: "Delete Selected", shortcut: "Del", action: handleDelete },
      ],
    },
    {
      id: "View",
      items: [
        { label: "Zoom In", shortcut: "+", action: () => handleZoomBy(1.2) },
        { label: "Zoom Out", shortcut: "-", action: () => handleZoomBy(1 / 1.2) },
        { label: "Fit to Page", shortcut: "Home", action: () => handleFitToPage() },
        { sep: true },
        {
          label: "Toggle Library Browser",
          action: () => setUi((u) => ({ ...u, leftDockOpen: !u.leftDockOpen })),
        },
        {
          label: "Toggle MCU / JSON Dock",
          action: () => setUi((u) => ({ ...u, rightDockOpen: !u.rightDockOpen })),
        },
        { sep: true },
        {
          label: "Dark CAD Theme",
          shortcut: ui.theme === "dark" ? "[x]" : "[ ]",
          action: handleToggleDarkTheme,
        },
      ],
    },
    {
      id: "Elements",
      items: [
        { label: "Power > Resistor (R)", action: () => selectTool("Resistor") },
        { label: "Power > Inductor (L)", action: () => selectTool("Inductor") },
        { label: "Power > Capacitor (C)", action: () => selectTool("Capacitor") },
        { label: "Power > MOSFET", action: () => selectTool("MOSFET") },
        { label: "Power > Diode", action: () => selectTool("IdealDiode") },
        { sep: true },
        { label: "Sources > DC Voltage", action: () => selectTool("DCSource") },
        { label: "Sources > AC Voltage (Vac)", action: () => selectTool("ACSource") },
        { label: "Sources > Constant", action: () => selectTool("Constant") },
        { label: "Sources > Sine Source", action: () => selectTool("SineSource") },
        { sep: true },
        { label: "Control > Sum", action: () => selectTool("Sum") },
        { label: "Control > Gain", action: () => selectTool("Gain") },
        { label: "Control > Integrator", action: () => selectTool("Integrator") },
        { label: "Control > PI Controller", action: () => selectTool("PI") },
        { label: "Control > Comparator", action: () => selectTool("Comparator") },
        { label: "Control > PWM Gate", action: () => selectTool("PWMGate") },
        { label: "Control > Custom Block f(x)", action: () => selectTool("CustomBlock") },
        { sep: true },
        { label: "Other > MCU C-Block", action: () => selectTool("MCU") },
      ],
    },
    {
      id: "Subcircuit",
      items: [
        { label: "New Subcircuit...", action: () => setStatus("Subcircuit editor scheduled for Phase 3") },
        { label: "Place Subcircuit Port", action: () => setStatus("Port placement ready") },
      ],
    },
    {
      id: "Simulate",
      items: [
        { label: "Run Simulation", shortcut: "F8", action: () => void handleRunSimulation(false) },
        { label: "Run SIMVIEW", action: () => handleOpenSimview(false) },
        {
          label: "Thermal & Loss Analysis",
          action: () => setUi((u) => ({ ...u, rightDockOpen: true, rightDockTab: "thermal" })),
        },
        { sep: true },
        { label: "Simulation Control...", action: handleOpenSimControl },
      ],
    },
    {
      id: "Options",
      items: [
        { label: "Switch Light / Dark CAD Theme", action: handleToggleDarkTheme },
        { label: "Engine Capabilities Info", action: () => setStatus(capsTooltip) },
      ],
    },
    {
      id: "Window",
      items: [
        { label: "Home", action: () => setShowHome(true) },
        { sep: true },
        { label: "Split Schematic / SIMVIEW", action: () => handleOpenSimview(true) },
        {
          label: "Minimize / Restore SIMVIEW",
          action: () =>
            setUi((u) => (u.simviewOpen ? { ...u, simviewMinimized: !u.simviewMinimized } : u)),
        },
        { label: "Close SIMVIEW", action: handleCloseSimview },
      ],
    },
    {
      id: "Help",
      items: [
        {
          label: "About OpenESIM",
          action: () =>
            setStatus("OpenESIM v2.0.0 | Open-Source Mixed-Mode Power Electronics Simulator (Apache-2.0 OR MIT)"),
        },
      ],
    },
  ];

  // Phase 5.1: Hide workspace completely while Startup Splash is visible
  if (startupStage !== "ready") {
    return (
      <div id="startup-splash" className="startup-splash-overlay" role="status" aria-live="polite">
        <div className="startup-splash-card">
          <img
            className="startup-splash-img"
            src="/splash-banner.jpeg"
            alt="OpenESIM — Power Electronics & Control Simulator"
          />
          <div className="startup-splash-body">
            <div className="startup-splash-row">
              <span className="startup-splash-stage">
                {startupStage === "engine"
                  ? "Initializing Simulation Engine..."
                  : "Loading Parts Library..."}
              </span>
              <span className="startup-splash-brand">OpenESIM v2.0.0</span>
            </div>
            <div className="startup-splash-track">
              <div
                className="startup-splash-fill"
                style={{ width: startupStage === "engine" ? "45%" : "85%" }}
              />
            </div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div
      id="app"
      className={ui.theme === "dark" ? "theme-dark" : ""}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes("Files")) {
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
          if (!isDraggingFile) setIsDraggingFile(true);
        }
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) {
          setIsDraggingFile(false);
        }
      }}
      onDrop={handleWebFileDrop}
    >
      {isDraggingFile && (
        <div className="drop-zone-overlay">
          <div className="drop-zone-box">Drop .esim.json or .esim.res file to open</div>
        </div>
      )}
      <input
        ref={fileInputRef}
        type="file"
        accept=".json,.esim.json"
        style={{ display: "none" }}
        onChange={handleOpenFile}
      />
      <input
        ref={resInputRef}
        type="file"
        accept=".res,.esim.res,.json"
        style={{ display: "none" }}
        onChange={(e) => void handleOpenResultFile(e)}
      />

      <MenuBar
        menus={menus}
        openMenu={openMenu}
        engineMode={ui.engineMode}
        isFallbackPreview={ui.capabilities?.isFallbackPreview}
        capsTooltip={capsTooltip}
        onToggleMenu={(id, e) => {
          e.stopPropagation();
          setOpenMenu((prev) => (prev === id ? null : id));
        }}
        onCloseMenu={() => setOpenMenu(null)}
      />

      <Toolbar
        tool={ui.tool}
        placingType={ui.placingType}
        rightDockOpen={ui.rightDockOpen}
        onNewTab={handleNewBlankTab}
        onOpenCircuit={handleOpenCircuitPrompt}
        onSaveJson={handleSaveJson}
        onReloadFromDisk={() => void handleReloadActiveFileFromDisk()}
        onUndo={handleUndo}
        onRedo={handleRedo}
        onDelete={handleDelete}
        onZoomIn={() => handleZoomBy(1.2)}
        onZoomOut={() => handleZoomBy(1 / 1.2)}
        onFitToPage={() => handleFitToPage()}
        onSelectTool={selectTool}
        onRotate={handleRotate}
        onOpenSimControl={handleOpenSimControl}
        onRunSimulation={() => void handleRunSimulation(false)}
        onStopSimulation={() => {
          stopRequestedRef.current = true;
          const runId = activeRunIdRef.current ?? sim.runId;
          if (runId) {
            void engine.stopSimulation(runId).catch(() => {});
          }
          setSim((s) => ({ ...s, status: "idle" }));
          setStatus(runId ? "Simulation stopped by user." : "No active simulation running.");
        }}
        onOpenSimview={() => handleOpenSimview(false)}
        onToggleRightDock={() => setUi((u) => ({ ...u, rightDockOpen: !u.rightDockOpen }))}
      />

      <TabBar
        docs={workspace.docs}
        activeDocId={workspace.activeDocId}
        showHome={isHomeView}
        onShowHome={() => setShowHome(true)}
        onSwitchDoc={handleSwitchDoc}
        onCloseTab={handleCloseTab}
        onNewTab={handleNewBlankTab}
      />

      {isHomeView ? (
        <HomePage
          recentFiles={recentFiles}
          onNewBlank={handleNewBlankTab}
          onOpenFile={() => void handleOpenCircuitPrompt()}
          onOpenExample={(item) => void handleLoadExampleUrl(item.fileName, item.url)}
          onOpenRecent={(entry) => {
            if (entry.path) void openDroppedDiskPath(entry.path);
            else if (entry.url) void handleLoadExampleUrl(entry.name, entry.url);
            else void handleOpenCircuitPrompt();
          }}
        />
      ) : (
      <div id="workspace">
        <LibraryBrowser
          open={ui.leftDockOpen}
          activeToolType={ui.tool === "place" ? ui.placingType : null}
          activePartId={ui.placingPart?.part_id ?? null}
          libraryParts={libraryParts}
          onSelectElement={(type) => selectTool(type)}
          onSelectPart={handleSelectLibraryPart}
          onClose={() => setUi((u) => ({ ...u, leftDockOpen: false }))}
        />

        <div id="center-col">
          <div id="canvas-wrap">
            <QuickStyleBar
              selectedWire={selectedWireObj}
              selectedAnnotation={selectedAnnotationObj}
              selectedCompStyle={selectedCompStyleObj}
              onSetWireColor={(color) => {
                if (!selectedWireObj) return;
                setWorkspace((ws) => updateWireColorInActiveDoc(ws, [selectedWireObj.id], color));
              }}
              onUpdateAnnotation={(patch) => {
                if (!selectedAnnotationObj) return;
                setWorkspace((ws) => updateAnnotationInActiveDoc(ws, selectedAnnotationObj.id, patch));
              }}
              onDeleteAnnotation={handleDelete}
              onSetCompStyle={(style) => {
                if (!selectedCompStyleObj) return;
                setWorkspace((ws) => updateComponentStyleInActiveDoc(ws, [selectedCompStyleObj.id], style));
              }}
            />
            <canvas
              id="schematic-canvas"
              ref={canvasRef}
              className={canvasClass}
              onMouseDown={(e) => {
                setOpenMenu(null);
                const rect = e.currentTarget.getBoundingClientRect();
                handleToolMouseDown(e, rect, activeDoc.circuit, ui, dragRef.current, toolCallbacks);
              }}
              onMouseMove={(e) => {
                const rect = e.currentTarget.getBoundingClientRect();
                handleToolMouseMove(e, rect, activeDoc.circuit, ui, dragRef.current, toolCallbacks);
              }}
              onDoubleClick={(e) => {
                const rect = e.currentTarget.getBoundingClientRect();
                handleToolDoubleClick(e, rect, activeDoc.circuit, ui, toolCallbacks);
              }}
              onContextMenu={(e) => e.preventDefault()}
            />
          </div>

          <ElementBar
            tool={ui.tool}
            placingType={ui.placingType}
            onSelectElement={(type) => selectTool(type)}
          />
        </div>

        <RightInspectorDock
          open={ui.rightDockOpen}
          activeTab={ui.rightDockTab}
          circuit={activeDoc.circuit}
          diagnostics={sim.diagnostics}
          serialLogs={sim.serialLogs}
          thermalSummary={sim.thermalSummary}
          focusCodeLine={focusCodeLine}
          capabilities={ui.capabilities}
          externalMcuCode={activeExternalMcuCode}
          onSwitchTab={(tab) => setUi((u) => ({ ...u, rightDockTab: tab }))}
          onUpdateMcuCode={(mcuId, nextCode) => {
            const existing = activeDoc.circuit.mcu.find((m) => m.id === mcuId);
            if (!existing) return;
            setWorkspace((ws) => updateMcuBlockInActiveDoc(ws, { ...existing, code: nextCode }));
          }}
          onUpdateExternalMcuCode={(fp, nextCode) => {
            setExternalMcuBuffers((prev) => ({
              ...prev,
              [`${activeDoc.id}::${fp}`]: nextCode,
            }));
          }}
          onOpenInVscode={(fp) => void handleOpenInVscode(fp)}
          onReloadFromDisk={(fp) => {
            void (async () => {
              try {
                const targetMcu = activeDoc.circuit.mcu.find((m) => m.firmware === fp);
                if (!targetMcu) {
                  setStatus(`No MCU block matched firmware path: ${fp}`);
                  return;
                }
                const text = await readWorkspaceTextFile(fp, activeBaseDir);
                setExternalMcuBuffers((prev) => ({
                  ...prev,
                  [`${activeDoc.id}::${fp}`]: text,
                }));
                setStatus(`Reloaded firmware from disk: ${fp} (${text.length} chars)`);
              } catch (err) {
                setStatus(`Failed to reload ${fp}: ${err instanceof Error ? err.message : String(err)}`);
              }
            })();
          }}
          onSaveFile={(fp, content) => {
            void (async () => {
              try {
                const targetMcu = activeDoc.circuit.mcu.find((m) => m.firmware === fp);
                if (!targetMcu) {
                  setStatus(`No MCU block matched firmware path: ${fp}`);
                  return;
                }
                const savedPath = await writeWorkspaceTextFile(fp, content, activeBaseDir);
                setExternalMcuBuffers((prev) => ({
                  ...prev,
                  [`${activeDoc.id}::${fp}`]: content,
                }));
                setStatus(`Saved firmware file: ${savedPath}`);
              } catch (err) {
                setStatus(`Failed to save ${fp}: ${err instanceof Error ? err.message : String(err)}`);
              }
            })();
          }}
          onToggleBundleMode={handleToggleMcuBundle}
          onCreateExternalFile={(rp, board) => void handleCreateFirmware(rp, board)}
          onClose={() => setUi((u) => ({ ...u, rightDockOpen: false }))}
        />
      </div>
      )}

      <StatusBar
        statusMessage={ui.statusMessage}
        gridSize={activeDoc.circuit.layout.grid_size || 20}
        cursorX={ui.cursorWorld.x}
        cursorY={ui.cursorWorld.y}
        zoom={ui.zoom}
        errorCount={errorCount}
        warningCount={warningCount}
        linterLabel={linterLabel}
      />

      {editingComp && editingLayout && (
        <PropertiesDialog
          key={editingComp.id}
          component={editingComp}
          layout={editingLayout}
          mcuBlock={
            editingComp.type === "MCU"
              ? activeDoc.circuit.mcu.find((m) => m.id === editingComp.id) ?? null
              : null
          }
          existingProbeNames={activeDoc.circuit.electrical
            .filter(
              (c) =>
                c.id !== editingComp.id &&
                (c.type === "VoltageProbe" ||
                  c.type === "CurrentProbe" ||
                  c.type === "DiffVoltageProbe"),
            )
            .map((c) => String(c.params.Name ?? "").trim())
            .filter(Boolean)}
          onApply={(newId, params, display) => {
            setWorkspace((ws) =>
              updateComponentPropsInActiveDoc(ws, editingComp.id, newId, params, display),
            );
            setUi((u) => ({
              ...u,
              selectedCompIds: [newId],
              selectedWireIds: [],
              editingCompId: null,
              statusMessage: `Updated ${newId}. Press F8 to re-run simulation.`,
            }));
          }}
          onApplyMcu={(mcu) => setWorkspace((ws) => updateMcuBlockInActiveDoc(ws, mcu))}
          onCreateFirmware={(rp, board) => void handleCreateFirmware(rp, board)}
          onOpenInVscode={(fp) => void handleOpenInVscode(fp)}
          onClose={() => setUi((u) => ({ ...u, editingCompId: null }))}
        />
      )}

      {diagDialog && (
        <DiagnosticsDialog
          diagnostics={diagDialog.diagnostics}
          onSelectTarget={(targetId, diagnostic) => {
            if (diagnostic?.code === "MCU_COMPILE_ERROR") {
              setFocusCodeLine(diagnostic.line ?? 1);
              setUi((u) => ({
                ...u,
                rightDockOpen: true,
                rightDockTab: "mcu",
                selectedCompIds: targetId ? [targetId] : u.selectedCompIds,
                statusMessage: `Jumped to MCU compile error line ${diagnostic.line ?? "?"}.`,
              }));
              setDiagDialog(null);
              return;
            }
            setUi((u) => ({
              ...u,
              selectedCompIds: targetId ? [targetId] : [],
              selectedWireIds: [],
              statusMessage: `Highlighted ${targetId} from diagnostics.`,
            }));
          }}
          onContinue={
            diagDialog.pendingSplitMode !== undefined
              ? () => void handleRunSimulation(diagDialog.pendingSplitMode, true)
              : undefined
          }
          onClose={() => setDiagDialog(null)}
        />
      )}

      {ui.simviewOpen && sim.runId && (
        <SimviewModal
          key={sim.runId}
          engine={engine}
          runId={sim.runId}
          fileName={sim.resultFileName ?? activeDoc.fileName}
          tStop={sim.tStop}
          signals={sim.signals}
          initialScreens={simviewScreensByDoc[activeDoc.id]}
          onScreensChange={(nextScreens) =>
            setSimviewScreensByDoc((prev) =>
              prev[activeDoc.id] === nextScreens ? prev : { ...prev, [activeDoc.id]: nextScreens },
            )
          }
          serialLogs={sim.serialLogs}
          chunks={sim.chunks}
          metrics={sim.metrics}
          theme={ui.theme}
          mode={ui.simviewMode}
          minimized={ui.simviewMinimized}
          onToggleMinimize={() =>
            setUi((u) => ({ ...u, simviewMinimized: !u.simviewMinimized }))
          }
          onChangeMode={(mode) => setUi((u) => ({ ...u, simviewMode: mode }))}
          onExportCsv={() => void handleExportCsv()}
          onSaveResult={() => void handleSaveResult()}
          onOpenResult={() => void handleOpenResultPrompt()}
          onStatus={setStatus}
          onClose={handleCloseSimview}
        />
      )}
      {closeTabPromptDocId && (() => {
        const promptDoc = workspace.docs.find((d) => d.id === closeTabPromptDocId);
        if (!promptDoc) return null;
        return (
          <div id="close-tab-dialog" className="cad-dialog open" onMouseDown={(e) => e.stopPropagation()}>
            <div className="dlg-titlebar">
              <span>Unsaved Changes</span>
              <span className="dlg-close" onClick={() => setCloseTabPromptDocId(null)}>
                ×
              </span>
            </div>
            <div className="dlg-body">
              <p>
                Save changes to <strong>{promptDoc.fileName}</strong> before closing?
              </p>
            </div>
            <div className="dlg-footer">
              <button
                type="button"
                className="cad-btn primary"
                onClick={() => {
                  void (async () => {
                    const targetId = promptDoc.id;
                    const existingPath = docFilePaths[targetId];
                    try {
                      if (isDesktop && existingPath) {
                        await saveCircuitJsonToPath(existingPath, promptDoc.circuit);
                        setCloseTabPromptDocId(null);
                        finalizeCloseTab(targetId, true);
                      } else {
                        const res = await downloadCircuitJson(promptDoc.fileName, promptDoc.circuit);
                        if (res.saved) {
                          setCloseTabPromptDocId(null);
                          finalizeCloseTab(targetId, true);
                        }
                      }
                    } catch (err) {
                      setStatus(`Save before close failed: ${String(err)}`);
                    }
                  })();
                }}
              >
                Save
              </button>
              <button
                type="button"
                className="cad-btn"
                onClick={() => {
                  const targetId = promptDoc.id;
                  setCloseTabPromptDocId(null);
                  finalizeCloseTab(targetId, true);
                }}
              >
                No
              </button>
              <button
                type="button"
                className="cad-btn"
                onClick={() => setCloseTabPromptDocId(null)}
              >
                Cancel
              </button>
            </div>
          </div>
        );
      })()}

      {pendingDirtyAction && (
        <div id="dirty-action-dialog" className="cad-dialog open" onMouseDown={(e) => e.stopPropagation()}>
          <div className="dlg-titlebar">
            <span>Unsaved Changes</span>
            <span className="dlg-close" onClick={() => setPendingDirtyAction(null)}>
              ×
            </span>
          </div>
          <div className="dlg-body">
            <p>{pendingDirtyAction.promptText}</p>
          </div>
          <div className="dlg-footer">
            <button
              type="button"
              className="cad-btn primary"
              onClick={() => {
                void (async () => {
                  const action = pendingDirtyAction;
                  const existingPath = docFilePaths[activeDoc.id];
                  try {
                    if (isDesktop && existingPath) {
                      await saveCircuitJsonToPath(existingPath, activeDoc.circuit);
                      setPendingDirtyAction(null);
                      action.run();
                    } else {
                      const res = await downloadCircuitJson(activeDoc.fileName, activeDoc.circuit);
                      if (res.saved) {
                        setPendingDirtyAction(null);
                        action.run();
                      }
                    }
                  } catch (err) {
                    setStatus(`Save failed: ${String(err)}`);
                  }
                })();
              }}
            >
              Save
            </button>
            <button
              type="button"
              className="cad-btn"
              onClick={() => {
                const action = pendingDirtyAction;
                setPendingDirtyAction(null);
                action.run();
              }}
            >
              Don&apos;t Save
            </button>
            <button
              type="button"
              className="cad-btn"
              onClick={() => setPendingDirtyAction(null)}
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      <CadTooltip />
    </div>
  );
};
