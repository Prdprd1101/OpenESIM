import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isTauriRuntime, type LintDiagnostic } from "./bridge/engine_client";
import { PreviewEngineAdapter } from "./bridge/mock_adapter";
import { TauriEngineAdapter } from "./bridge/tauri_adapter";
import { serializeCircuitJson } from "./canvas/netlist_sync";
import { renderSchematic } from "./canvas/renderer";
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
  BUCK_MCU_ARDUINO_EXAMPLE,
  SPWM_INVERTER_3PH_EXAMPLE,
} from "./examples/buck_converter";
import { DiagnosticsDialog } from "./panels/DiagnosticsDialog";
import { LibraryBrowser } from "./panels/LibraryBrowser";
import { PropertiesDialog } from "./panels/PropertiesDialog";
import { RightInspectorDock } from "./panels/RightInspectorDock";
import {
  addBlankTab,
  addComponentToActiveDoc,
  addWireToActiveDoc,
  closeTab,
  createInitialWorkspaceState,
  deleteSelectedGroupFromActiveDoc,
  dragWireSegmentInActiveDoc,
  getActiveDoc,
  loadCircuitIntoActiveDoc,
  markActiveDocClean,
  moveSelectedGroupInActiveDoc,
  pushUndoForActiveDoc,
  redoActiveDoc,
  renameActiveDocAndMarkClean,
  rotateSelectedGroupInActiveDoc,
  switchActiveDoc,
  undoActiveDoc,
  updateComponentLabelOffsetInActiveDoc,
  updateComponentPropsInActiveDoc,
  updateMcuBlockInActiveDoc,
} from "./state/circuit_store";
import { createInitialSimState } from "./state/sim_store";
import { createInitialUiState, DEFAULT_STATUS_MSG } from "./state/ui_store";
import { SYMBOL_DEFS } from "./symbols/iec_symbols";
import type { ComponentType, RotationDeg } from "./types/schema";
import { attachCanvasShortcuts } from "./utils/shortcuts";
import { SimviewModal } from "./waveform/SimviewModal";

export const App: React.FC = () => {
  const isDesktop = useMemo(() => isTauriRuntime(), []);
  const engine = useMemo(
    () => (isDesktop ? new TauriEngineAdapter() : new PreviewEngineAdapter()),
    [isDesktop],
  );
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const resInputRef = useRef<HTMLInputElement | null>(null);
  const dragRef = useRef(createInitialDragState());
  const activeRunIdRef = useRef<string | null>(null);
  const stopRequestedRef = useRef(false);
  const autosaveCheckedRef = useRef(false);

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

  const activeDoc = getActiveDoc(workspace);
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

  // Sync Engine Badge with real engine.getCapabilities()
  useEffect(() => {
    let cancelled = false;
    engine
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
              const targetName = getActiveDoc(nextWs).fileName;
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
  }, [activeDoc.circuit, activeBaseDir, engine]);

  const setStatus = useCallback((msg: string) => {
    setUi((u) => ({ ...u, statusMessage: msg }));
  }, []);

  const selectTool = useCallback((tool: "select" | "wire" | ComponentType) => {
    if (tool === "select" || tool === "wire") {
      setUi((u) => ({
        ...u,
        tool,
        placingType: null,
        wireStart: null,
        statusMessage: getToolStatusText(tool, null),
      }));
    } else {
      setUi((u) => ({
        ...u,
        tool: "place",
        placingType: tool,
        wireStart: null,
        statusMessage: getToolStatusText("place", tool),
      }));
    }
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
        const tStop = activeDoc.circuit.simulation.t_stop || 0.01;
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

        const serialLogs = await engine.getSerialLogs(run.runId).catch(() => []);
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
    setSim((s) => ({ ...createInitialSimState(), diagnostics: s.diagnostics }));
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
      setSim({
        status: "done",
        runId: info.runId,
        tStop: info.tStop,
        resultFileName: info.fileName,
        signals: info.signals,
        diagnostics: [],
        serialLogs,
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
    if (ui.selectedCompIds.length === 0 && ui.selectedWireIds.length === 0) return;
    const count = ui.selectedCompIds.length + ui.selectedWireIds.length;
    setWorkspace((ws) =>
      deleteSelectedGroupFromActiveDoc(ws, ui.selectedCompIds, ui.selectedWireIds),
    );
    setUi((u) => ({
      ...u,
      selectedCompIds: [],
      selectedWireIds: [],
      statusMessage: `Deleted ${count} selected object${count > 1 ? "s" : ""}.`,
    }));
  }, [ui.selectedCompIds, ui.selectedWireIds]);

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

  const handleCloseTab = useCallback(
    (docId: string) => {
      const target = workspace.docs.find((d) => d.id === docId);
      if (!target) return;
      if (target.dirty) {
        const confirmed = window.confirm(
          `"${target.fileName}" has unsaved changes. Close this tab without saving?`,
        );
        if (!confirmed) return;
      }
      releaseCurrentRun();
      void clearAutosave(docId);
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
        statusMessage: `Closed ${target.fileName}.`,
      }));
    },
    [workspace.docs, releaseCurrentRun],
  );

  const handleNewBlankTab = useCallback(() => {
    releaseCurrentRun();
    setWorkspace((ws) => addBlankTab(ws));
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
      statusMessage: "Created new schematic tab.",
    }));
  }, [releaseCurrentRun]);

  const handleOpenCircuitPrompt = useCallback(async () => {
    if (activeDoc.dirty) {
      const confirmed = window.confirm(
        `"${activeDoc.fileName}" has unsaved changes. Open another file in this tab without saving?`,
      );
      if (!confirmed) return;
    }
    if (isDesktop) {
      try {
        const opened = await openCircuitJsonDialog();
        if (!opened) return;
        releaseCurrentRun();
        setDocFilePaths((prev) => ({ ...prev, [activeDoc.id]: opened.filePath }));
        setDocBaseDirs((prev) => ({ ...prev, [activeDoc.id]: extractDirName(opened.filePath) }));
        setWorkspace((ws) => loadCircuitIntoActiveDoc(ws, opened.fileName, opened.circuit));
        setSim(createInitialSimState());
        setUi((u) => ({
          ...u,
          selectedCompIds: [],
          selectedWireIds: [],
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
  }, [activeDoc.dirty, activeDoc.fileName, isDesktop, releaseCurrentRun, handleFitToPage, setStatus]);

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

  // Periodic 30-second Temp Auto-save in Desktop mode
  useEffect(() => {
    if (!isDesktop || !activeDoc.dirty) return;
    const timer = window.setInterval(() => {
      void autosaveCircuit(activeDoc.id, activeDoc.circuit);
    }, 30_000);
    return () => window.clearInterval(timer);
  }, [isDesktop, activeDoc.id, activeDoc.dirty, activeDoc.circuit]);

  const handleLoadExample = useCallback(
    (fileName: string, template: typeof BUCK_CLOSED_LOOP_PI_EXAMPLE) => {
      if (activeDoc.dirty) {
        const confirmed = window.confirm(
          `"${activeDoc.fileName}" has unsaved changes. Load "${fileName}" into this tab without saving?`,
        );
        if (!confirmed) return;
      }
      releaseCurrentRun();
      const cloned = structuredClone(template);
      setDocFilePaths((prev) => ({ ...prev, [activeDoc.id]: undefined }));
      setDocBaseDirs((prev) => ({ ...prev, [activeDoc.id]: undefined }));
      setWorkspace((ws) => loadCircuitIntoActiveDoc(ws, fileName, cloned));
      setSim(createInitialSimState());
      setDiagDialog(null);
      setUi((u) => ({
        ...u,
        selectedCompIds: [],
        selectedWireIds: [],
        simviewOpen: false,
        simviewMinimized: false,
        statusMessage: `Loaded example: ${fileName}. Press F8 to simulate.`,
      }));
      requestAnimationFrame(() => handleFitToPage(cloned));
    },
    [activeDoc.id, activeDoc.dirty, activeDoc.fileName, releaseCurrentRun, handleFitToPage],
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
      setStatus("No Simulation Control block on sheet. Place SimCtrl from bottom bar.");
    }
  }, [activeDoc.circuit.electrical, setStatus]);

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

  useEffect(() => {
    return attachCanvasShortcuts({
      onEscape: () => {
        setOpenMenu(null);
        setDiagDialog(null);
        setUi((u) => ({
          ...u,
          tool: "select",
          placingType: null,
          wireStart: null,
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
      onSpaceChange: (down) => setUi((u) => ({ ...u, spaceDown: down })),
      onNewTab: handleNewBlankTab,
      onSave: () => void handleSaveJson(),
      onSaveAs: () => void handleSaveAsJson(),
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
  ]);

  useEffect(() => {
    const draw = () => {
      if (canvasRef.current) {
        renderSchematic(canvasRef.current, activeDoc.circuit, ui, sim.diagnostics);
      }
    };
    draw();
    window.addEventListener("resize", draw);
    return () => window.removeEventListener("resize", draw);
  }, [activeDoc.circuit, ui, sim.diagnostics]);

  const toolCallbacks: CanvasToolCallbacks = useMemo(
    () => ({
      onSelectGroup: (compIds, wireIds) =>
        setUi((u) => ({ ...u, selectedCompIds: compIds, selectedWireIds: wireIds })),
      onSetMarquee: (rect) => setUi((u) => ({ ...u, marqueeRect: rect })),
      onPlaceComponent: (type, x, y, rot) => {
        setWorkspace((ws) => {
          const { state, createdId } = addComponentToActiveDoc(ws, type, x, y, rot);
          setStatus(
            `Placed ${createdId} at (${x}, ${y}). Click again to stamp more, Right-Click to rotate, ESC to exit.`,
          );
          return state;
        });
      },
      onStartWire: (pt) => setUi((u) => ({ ...u, wireStart: pt })),
      onCommitWire: (points) => {
        setWorkspace((ws) => addWireToActiveDoc(ws, points));
        setUi((u) => ({ ...u, wireStart: null }));
      },
      onCancelWire: () => setUi((u) => ({ ...u, wireStart: null })),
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
    [selectTool, setStatus],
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
  }, [handleZoomBy]);

  const handleOpenFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    file.text().then((txt) => {
      try {
        releaseCurrentRun();
        const parsed = parseCircuitFile(txt);
        setDocFilePaths((prev) => ({ ...prev, [activeDoc.id]: undefined }));
        setWorkspace((ws) => loadCircuitIntoActiveDoc(ws, file.name, parsed));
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
    : ui.tool === "wire" || ui.wireStart !== null || ui.hoveredPin !== null
    ? "mode-wire"
    : ui.tool === "place"
    ? "mode-stamp"
    : "";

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
        { sep: true },
        { label: "Open Simulation Result (.esim.res)...", action: () => void handleOpenResultPrompt() },
        { label: "Export Waveform CSV...", action: () => void handleExportCsv() },
        { sep: true },
        { label: "Example: Buck Converter", shortcut: "24V→12V", action: () => handleSwitchDoc("buck") },
        {
          label: "Example: Closed-Loop Buck (PI)",
          shortcut: "TR-BDF2",
          action: () => handleLoadExample("buck_closed_loop_pi.esim.json", BUCK_CLOSED_LOOP_PI_EXAMPLE),
        },
        { label: "Example: SPWM Inverter", shortcut: "H-Bridge", action: () => handleSwitchDoc("inverter") },
        {
          label: "Example: 3-Phase SPWM Inverter",
          shortcut: "FFT/THD",
          action: () => handleLoadExample("spwm_inverter_3ph.esim.json", SPWM_INVERTER_3PH_EXAMPLE),
        },
        {
          label: "Example: MCU Buck PID (Arduino C++)",
          shortcut: "C++ SIL",
          action: () => handleLoadExample("buck_mcu_arduino.esim.json", BUCK_MCU_ARDUINO_EXAMPLE),
        },
      ],
    },
    {
      id: "Edit",
      items: [
        { label: "Undo", shortcut: "Ctrl+Z", action: handleUndo },
        { label: "Redo", shortcut: "Ctrl+Y", action: handleRedo },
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
        { label: "Sources > Constant", action: () => selectTool("Constant") },
        { label: "Sources > Sine Source", action: () => selectTool("SineSource") },
        { sep: true },
        { label: "Control > Sum", action: () => selectTool("Sum") },
        { label: "Control > Gain", action: () => selectTool("Gain") },
        { label: "Control > Integrator", action: () => selectTool("Integrator") },
        { label: "Control > PI Controller", action: () => selectTool("PI") },
        { label: "Control > Comparator", action: () => selectTool("Comparator") },
        { label: "Control > PWM Gate", action: () => selectTool("PWMGate") },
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
            setStatus("OpenESIM v0.9.0 | Open-Source Mixed-Mode Power Electronics Simulator (Apache-2.0 OR MIT)"),
        },
      ],
    },
  ];

  return (
    <div id="app" className={ui.theme === "dark" ? "theme-dark" : ""}>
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
        onSwitchDoc={handleSwitchDoc}
        onCloseTab={handleCloseTab}
        onNewTab={handleNewBlankTab}
      />

      <div id="workspace">
        <LibraryBrowser
          open={ui.leftDockOpen}
          activeToolType={ui.tool === "place" ? ui.placingType : null}
          onSelectElement={(type) => selectTool(type)}
          onClose={() => setUi((u) => ({ ...u, leftDockOpen: false }))}
        />

        <div id="center-col">
          <div id="canvas-wrap">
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
      <CadTooltip />
    </div>
  );
};
