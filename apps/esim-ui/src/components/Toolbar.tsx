import React from "react";
import type { ToolMode } from "../state/ui_store";
import type { ComponentType } from "../types/schema";

interface ToolbarProps {
  tool: ToolMode;
  placingType: ComponentType | null;
  rightDockOpen: boolean;
  onNewTab: () => void;
  onOpenCircuit: () => void;
  onSaveJson: () => void;
  onReloadFromDisk: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onDelete: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFitToPage: () => void;
  onSelectTool: (tool: "select" | "wire" | "rect" | "line" | "text" | ComponentType) => void;
  onRotate: () => void;
  onOpenSimControl: () => void;
  onRunSimulation: () => void;
  onStopSimulation: () => void;
  onOpenSimview: () => void;
  onToggleRightDock: () => void;
}

export const Toolbar: React.FC<ToolbarProps> = ({
  tool,
  placingType,
  rightDockOpen,
  onNewTab,
  onOpenCircuit,
  onSaveJson,
  onReloadFromDisk,
  onUndo,
  onRedo,
  onDelete,
  onZoomIn,
  onZoomOut,
  onFitToPage,
  onSelectTool,
  onRotate,
  onOpenSimControl,
  onRunSimulation,
  onStopSimulation,
  onOpenSimview,
  onToggleRightDock,
}) => {
  return (
    <div id="toolbar">
      <button type="button" className="tb-btn" data-tooltip="New Schematic (Ctrl+N)" onClick={onNewTab}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <path d="M3 2h6l4 4v8H3V2z" />
          <path d="M9 2v4h4" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Open .esim.json" onClick={onOpenCircuit}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <path d="M2 4h4l2 2h6v7H2V4z" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Save .esim.json (Ctrl+S)" onClick={onSaveJson}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <path d="M2 2h10l2 2v10H2V2z" />
          <rect x="4" y="2" width="6" height="4" />
          <rect x="4" y="9" width="8" height="5" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Refresh / Reload from Disk (F5)" onClick={onReloadFromDisk}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
          <path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9" />
          <path d="M13.5 2.5v3.2h-3.2" />
        </svg>
      </button>
      <div className="tb-sep" />

      <button type="button" className="tb-btn" data-tooltip="Undo (Ctrl+Z)" onClick={onUndo}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
          <path d="M6 4L2 7.5 6 11" />
          <path d="M3 7.5h7a3.5 3.5 0 0 1 0 7H7" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Redo (Ctrl+Y)" onClick={onRedo}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
          <path d="M10 4l4 3.5-4 3.5" />
          <path d="M13 7.5H6a3.5 3.5 0 0 0 0 7h3" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Delete Selected (Del)" onClick={onDelete}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="#b91c1c" strokeWidth="1.6">
          <path d="M3 3l10 10M13 3L3 13" />
        </svg>
      </button>
      <div className="tb-sep" />

      <button type="button" className="tb-btn" data-tooltip="Zoom In (+)" onClick={onZoomIn}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <circle cx="7" cy="7" r="4.5" />
          <path d="M10.5 10.5L14 14M7 5v4M5 7h4" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Zoom Out (-)" onClick={onZoomOut}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <circle cx="7" cy="7" r="4.5" />
          <path d="M10.5 10.5L14 14M5 7h4" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Fit to Page (Home)" onClick={onFitToPage}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <path d="M2 5V2h3M11 2h3v3M14 11v3h-3M5 14H2v-3" />
        </svg>
      </button>
      <div className="tb-sep" />

      <button
        type="button"
        className={`tb-btn ${tool === "select" ? "active" : ""}`}
        data-tooltip="Select / Pointer (ESC)"
        onClick={() => onSelectTool("select")}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="currentColor">
          <path d="M3 2l9 5.5-4 1 2 4-1.6.8-2-4-3.4 2.7V2z" />
        </svg>
      </button>
      <button
        type="button"
        className={`tb-btn ${tool === "wire" ? "active" : ""}`}
        data-tooltip="Wire Mode 90° Orthogonal (W)"
        onClick={() => onSelectTool("wire")}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
          <path d="M2 13h6V3h6" />
          <circle cx="2" cy="13" r="1.5" fill="currentColor" />
          <circle cx="14" cy="3" r="1.5" fill="currentColor" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Rotate 90° (R or Right-Click)" onClick={onRotate}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
          <path d="M13 8a5 5 0 1 1-1.5-3.5" />
          <path d="M13 2v3h-3" />
        </svg>
      </button>
      <button
        type="button"
        className={`tb-btn ${tool === "place" && placingType === "NetLabel" ? "active" : ""}`}
        data-tooltip="Net Label (N)"
        onClick={() => onSelectTool("NetLabel")}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <path d="M2 4h8l4 4-4 4H2V4z" />
        </svg>
      </button>
      <div className="tb-sep" />

      <button
        type="button"
        className={`tb-btn ${tool === "rect" ? "active" : ""}`}
        data-tooltip="Draw Rectangle Frame (Annotation)"
        onClick={() => onSelectTool("rect")}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeDasharray="2.5 1.5">
          <rect x="2" y="3" width="12" height="10" />
        </svg>
      </button>
      <button
        type="button"
        className={`tb-btn ${tool === "line" ? "active" : ""}`}
        data-tooltip="Draw Line (Annotation)"
        onClick={() => onSelectTool("line")}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
          <line x1="2" y1="13" x2="14" y2="3" />
        </svg>
      </button>
      <button
        type="button"
        className={`tb-btn ${tool === "text" ? "active" : ""}`}
        data-tooltip="Place Text Note (Annotation)"
        onClick={() => onSelectTool("text")}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
          <path d="M3 4h10M8 4v9M6 13h4" />
        </svg>
      </button>
      <div className="tb-sep" />

      <button
        type="button"
        className="tb-btn"
        data-tooltip="Simulation Control (dt, T_total, Solver)"
        onClick={onOpenSimControl}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <circle cx="8" cy="8" r="6" />
          <path d="M8 4v4l3 2" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Run Simulation (F8)" onClick={onRunSimulation}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="#15803d">
          <polygon points="4,2 14,8 4,14" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Stop Simulation" onClick={onStopSimulation}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="#cc0000">
          <rect x="3.5" y="3.5" width="9" height="9" />
        </svg>
      </button>
      <button type="button" className="tb-btn" data-tooltip="Run SIMVIEW (Waveform Viewer)" onClick={onOpenSimview}>
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="#0055aa" strokeWidth="1.4">
          <rect x="1.5" y="2.5" width="13" height="11" />
          <path d="M2 9l2.5-4 2.5 6 2.5-5 2 3 2.5-2" stroke="#cc0000" />
        </svg>
      </button>
      <div className="tb-sep" />

      <button
        type="button"
        className={`tb-btn ${rightDockOpen ? "active" : ""}`}
        data-tooltip="Toggle MCU Code & JSON v0.2 Dock"
        onClick={onToggleRightDock}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3">
          <rect x="1.5" y="2" width="13" height="12" />
          <line x1="9.5" y1="2" x2="9.5" y2="14" />
          <path d="M11 5h2M11 8h2M11 11h2" />
        </svg>
      </button>
    </div>
  );
};
