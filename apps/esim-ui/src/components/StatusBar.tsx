import React from "react";

interface StatusBarProps {
  statusMessage: string;
  gridSize: number;
  cursorX: number;
  cursorY: number;
  zoom: number;
  errorCount: number;
  warningCount?: number;
  linterLabel: string;
}

export const StatusBar: React.FC<StatusBarProps> = ({
  statusMessage,
  gridSize,
  cursorX,
  cursorY,
  zoom,
  errorCount,
  warningCount = 0,
  linterLabel,
}) => {
  const linterColor = errorCount > 0 ? "#cc0000" : warningCount > 0 ? "#b45309" : "#15803d";
  return (
    <div id="statusbar">
      <div id="status-msg">{statusMessage}</div>
      <div className="sb-right">
        <span>Grid: {gridSize}px</span>
        <span className="sb-sep">|</span>
        <span>
          Cursor ({cursorX}, {cursorY})
        </span>
        <span className="sb-sep">|</span>
        <span>Zoom {Math.round(zoom * 100)}%</span>
        <span className="sb-sep">|</span>
        <span style={{ color: linterColor, fontWeight: 600 }}>
          {linterLabel}
        </span>
      </div>
    </div>
  );
};
