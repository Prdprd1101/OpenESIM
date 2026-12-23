import React, { useState } from "react";
import type { SimviewScreen } from "./simview_store";

interface CurvesDialogProps {
  screens: SimviewScreen[];
  allSignals: string[];
  onSetScreenSignals: (screenId: string, signals: string[]) => void;
  onAddScreen: () => void;
  onRemoveScreen: (screenId: string) => void;
  onClose: () => void;
}

export const CurvesDialog: React.FC<CurvesDialogProps> = ({
  screens,
  allSignals,
  onSetScreenSignals,
  onAddScreen,
  onRemoveScreen,
  onClose,
}) => {
  const [activeScreenId, setActiveScreenId] = useState<string>(screens[0]?.id ?? "");
  const [selAvail, setSelAvail] = useState<string | null>(null);
  const [selDisp, setSelDisp] = useState<string | null>(null);

  const activeScreen = screens.find((s) => s.id === activeScreenId) ?? screens[0];
  const currentSignals = activeScreen?.signals ?? [];
  const availSignals = allSignals.filter((s) => !currentSignals.includes(s));

  const handleAdd = () => {
    if (!activeScreen || !selAvail) return;
    if (!currentSignals.includes(selAvail)) {
      onSetScreenSignals(activeScreen.id, [...currentSignals, selAvail]);
    }
    setSelAvail(null);
  };

  const handleRemove = () => {
    if (!activeScreen || !selDisp) return;
    onSetScreenSignals(
      activeScreen.id,
      currentSignals.filter((s) => s !== selDisp),
    );
    setSelDisp(null);
  };

  return (
    <div id="curves-dialog" className="cad-dialog open" onMouseDown={(e) => e.stopPropagation()}>
      <div className="dlg-titlebar">
        <span>SIMVIEW — Add/Delete Curves (Multi-Screen)</span>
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
                  setSelAvail(null);
                  setSelDisp(null);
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
              Variables Available:
            </div>
            <div className="curves-list">
              {availSignals.map((v) => (
                <div
                  key={v}
                  className={`curve-opt ${selAvail === v ? "sel" : ""}`}
                  onClick={() => setSelAvail(v)}
                >
                  {v}
                </div>
              ))}
            </div>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
            <button type="button" className="cad-btn" onClick={handleAdd}>
              Add &gt;&gt;
            </button>
            <button type="button" className="cad-btn" onClick={handleRemove}>
              &lt;&lt; Del
            </button>
          </div>
          <div>
            <div style={{ fontSize: "11px", fontWeight: 600, marginBottom: "3px" }}>
              Curves in Screen:
            </div>
            <div className="curves-list">
              {currentSignals.map((v) => (
                <div
                  key={v}
                  className={`curve-opt ${selDisp === v ? "sel" : ""}`}
                  onClick={() => setSelDisp(v)}
                >
                  {v}
                </div>
              ))}
            </div>
          </div>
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
