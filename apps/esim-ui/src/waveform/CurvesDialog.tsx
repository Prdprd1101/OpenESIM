import React, { useState } from "react";
import type { SimviewScreen } from "./simview_store";

interface CurvesDialogProps {
  screens: SimviewScreen[];
  allSignals: string[];
  initialScreenId?: string;
  onSetScreenSignals: (screenId: string, signals: string[]) => void;
  onAddScreen: () => void;
  onRemoveScreen: (screenId: string) => void;
  onClose: () => void;
}

export const CurvesDialog: React.FC<CurvesDialogProps> = ({
  screens,
  allSignals,
  initialScreenId,
  onSetScreenSignals,
  onAddScreen,
  onRemoveScreen,
  onClose,
}) => {
  const [activeScreenId, setActiveScreenId] = useState<string>(
    initialScreenId && screens.some((s) => s.id === initialScreenId)
      ? initialScreenId
      : screens[0]?.id ?? "",
  );
  const [selAvail, setSelAvail] = useState<Set<string>>(() => new Set());
  const [selDisp, setSelDisp] = useState<Set<string>>(() => new Set());

  const activeScreen = screens.find((s) => s.id === activeScreenId) ?? screens[0];
  const currentSignals = activeScreen?.signals ?? [];
  const availSignals = allSignals.filter((s) => !currentSignals.includes(s));

  const toggleAvail = (v: string) => {
    setSelAvail((prev) => {
      const next = new Set(prev);
      if (next.has(v)) next.delete(v);
      else next.add(v);
      return next;
    });
  };

  const toggleDisp = (v: string) => {
    setSelDisp((prev) => {
      const next = new Set(prev);
      if (next.has(v)) next.delete(v);
      else next.add(v);
      return next;
    });
  };

  const handleAdd = () => {
    if (!activeScreen || selAvail.size === 0) return;
    const toAdd = availSignals.filter((s) => selAvail.has(s) && !currentSignals.includes(s));
    if (toAdd.length > 0) {
      onSetScreenSignals(activeScreen.id, [...currentSignals, ...toAdd]);
    }
    setSelAvail(new Set());
  };

  const handleRemove = () => {
    if (!activeScreen || selDisp.size === 0) return;
    onSetScreenSignals(
      activeScreen.id,
      currentSignals.filter((s) => !selDisp.has(s)),
    );
    setSelDisp(new Set());
  };

  const handleQuickAddOne = (sig: string) => {
    if (!activeScreen || currentSignals.includes(sig)) return;
    onSetScreenSignals(activeScreen.id, [...currentSignals, sig]);
    setSelAvail((prev) => {
      const next = new Set(prev);
      next.delete(sig);
      return next;
    });
  };

  const handleQuickRemoveOne = (sig: string) => {
    if (!activeScreen) return;
    onSetScreenSignals(
      activeScreen.id,
      currentSignals.filter((s) => s !== sig),
    );
    setSelDisp((prev) => {
      const next = new Set(prev);
      next.delete(sig);
      return next;
    });
  };

  return (
    <div id="curves-dialog" className="cad-dialog open" onMouseDown={(e) => e.stopPropagation()}>
      <div className="dlg-titlebar">
        <span>SIMVIEW — Add/Delete Curves (Multi-Select / Double-Click)</span>
        <span className="dlg-close" onClick={onClose}>
          ×
        </span>
      </div>
      <div className="dlg-body">
        <div className="curves-screen-bar">
          <div className="curves-screen-tabs">
            {screens.map((scr, idx) => (
              <button
                key={scr.id}
                type="button"
                className={`sv-btn ${activeScreen?.id === scr.id ? "active" : ""}`}
                onClick={() => {
                  setActiveScreenId(scr.id);
                  setSelAvail(new Set());
                  setSelDisp(new Set());
                }}
              >
                Screen {idx + 1} ({scr.signals.length})
              </button>
            ))}
          </div>
          <div style={{ display: "flex", gap: "4px" }}>
            <button type="button" className="cad-btn" onClick={onAddScreen}>
              + New Screen
            </button>
            {screens.length > 1 && activeScreen && (
              <button
                type="button"
                className="cad-btn"
                onClick={() => {
                  const next = screens.find((s) => s.id !== activeScreen.id);
                  onRemoveScreen(activeScreen.id);
                  if (next) setActiveScreenId(next.id);
                }}
              >
                Remove Screen
              </button>
            )}
          </div>
        </div>

        <div className="curves-grid">
          <div>
            <div style={{ fontSize: "11px", fontWeight: 600, marginBottom: "3px" }}>
              Variables Available ({selAvail.size} sel):
            </div>
            <div className="curves-list">
              {availSignals.map((v) => (
                <div
                  key={v}
                  className={`curve-opt ${selAvail.has(v) ? "sel" : ""}`}
                  onClick={() => toggleAvail(v)}
                  onDoubleClick={() => handleQuickAddOne(v)}
                  title="Click to multi-select, Double-Click to add"
                >
                  {v}
                </div>
              ))}
            </div>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
            <button type="button" className="cad-btn" onClick={handleAdd} disabled={selAvail.size === 0}>
              Add &gt;&gt;
            </button>
            <button type="button" className="cad-btn" onClick={handleRemove} disabled={selDisp.size === 0}>
              &lt;&lt; Del
            </button>
          </div>
          <div>
            <div style={{ fontSize: "11px", fontWeight: 600, marginBottom: "3px" }}>
              Curves in Screen ({selDisp.size} sel):
            </div>
            <div className="curves-list">
              {currentSignals.map((v) => (
                <div
                  key={v}
                  className={`curve-opt ${selDisp.has(v) ? "sel" : ""}`}
                  onClick={() => toggleDisp(v)}
                  onDoubleClick={() => handleQuickRemoveOne(v)}
                  title="Click to multi-select, Double-Click to remove"
                >
                  {v}
                </div>
              ))}
            </div>
          </div>
        </div>
        <div style={{ fontSize: "10px", color: "var(--ui-text-muted)" }}>
          Tip: Click multiple variables to select, or Double-Click any variable to Add / Remove immediately.
        </div>
      </div>
      <div className="dlg-footer">
        <button type="button" className="cad-btn primary" onClick={onClose}>
          OK
        </button>
      </div>
    </div>
  );
};
