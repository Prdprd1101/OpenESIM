import React from "react";
import type { LintDiagnostic } from "../bridge/engine_client";

interface DiagnosticsDialogProps {
  diagnostics: LintDiagnostic[];
  onSelectTarget: (targetId: string, diagnostic?: LintDiagnostic) => void;
  onContinue?: () => void;
  onClose: () => void;
}

export const DiagnosticsDialog: React.FC<DiagnosticsDialogProps> = ({
  diagnostics,
  onSelectTarget,
  onContinue,
  onClose,
}) => {
  const errorCount = diagnostics.filter((d) => d.severity === "error").length;
  const warnCount = diagnostics.filter((d) => d.severity === "warning").length;
  const hasErrors = errorCount > 0;

  const title = hasErrors
    ? `Simulation Diagnostics — ${errorCount} Error${errorCount > 1 ? "s" : ""}${
        warnCount > 0 ? `, ${warnCount} Warning${warnCount > 1 ? "s" : ""}` : ""
      }`
    : `Simulation Warnings — ${warnCount} Warning${warnCount > 1 ? "s" : ""}`;

  return (
    <div id="diag-dialog" className="cad-dialog open" onMouseDown={(e) => e.stopPropagation()}>
      <div className={`dlg-titlebar ${hasErrors ? "diag-titlebar-error" : "diag-titlebar-warn"}`}>
        <span>{title}</span>
        <span className="dlg-close" onClick={onClose} title="Close">
          ×
        </span>
      </div>

      <div className="dlg-body">
        <div className="diag-summary">
          {hasErrors
            ? "Simulation cannot start until the following error(s) are resolved. Click an item to highlight it on the schematic:"
            : "The following warning(s) were detected. You may continue simulation or cancel to adjust parameters:"}
        </div>

        <div className="diag-list">
          {diagnostics.map((d, idx) => {
            const clickable = Boolean(d.targetId) || d.code === "MCU_COMPILE_ERROR";
            return (
              <div
                key={`${d.code}-${d.targetId ?? "global"}-${d.node ?? "none"}-${idx}`}
                className={`diag-item ${d.severity === "error" ? "is-error" : "is-warn"} ${
                  clickable ? "clickable" : ""
                }`}
                onClick={() => {
                  if (clickable) onSelectTarget(d.targetId ?? "", d);
                }}
              >
                <div className="diag-item-head">
                  <span className={`diag-code ${d.severity === "error" ? "is-error" : "is-warn"}`}>
                    {d.code}
                  </span>
                  {(d.targetId || d.node || d.line) && (
                    <span className="diag-target">
                      {d.targetId ? `Element: ${d.targetId}` : ""}
                      {d.targetId && (d.node || d.line) ? " | " : ""}
                      {d.node ? `Node: ${d.node}` : ""}
                      {d.line ? `Line: ${d.line}` : ""}
                    </span>
                  )}
                </div>
                <div className="diag-msg">{d.message}</div>
              </div>
            );
          })}
        </div>
      </div>

      <div className="dlg-footer">
        {!hasErrors && onContinue ? (
          <>
            <button type="button" className="cad-btn primary" onClick={onContinue}>
              Continue Simulation
            </button>
            <button type="button" className="cad-btn" onClick={onClose}>
              Cancel
            </button>
          </>
        ) : (
          <button type="button" className="cad-btn primary" onClick={onClose}>
            OK
          </button>
        )}
      </div>
    </div>
  );
};
