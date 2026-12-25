import React from "react";
import type { LayoutAnnotation, WireLayout } from "../types/schema";

interface QuickStyleBarProps {
  selectedWire: WireLayout | null;
  selectedAnnotation: LayoutAnnotation | null;
  selectedCompStyle: { id: string; label_color?: string; font_size?: number } | null;
  onSetWireColor: (color: string | undefined) => void;
  onUpdateAnnotation: (patch: Partial<LayoutAnnotation>) => void;
  onDeleteAnnotation: () => void;
  onSetCompStyle: (style: { label_color?: string; font_size?: number }) => void;
}

const PRESET_COLORS = ["#000080", "#cc0000", "#15803d", "#d97706", "#7c3aed", "#0284c7", "#334155"];

/**
 * Compact CAD Quick Style Bar for [P4-UI-ANN-1]:
 * Appears at top-center of the schematic canvas when a wire, annotation, or component is selected.
 */
export const QuickStyleBar: React.FC<QuickStyleBarProps> = ({
  selectedWire,
  selectedAnnotation,
  selectedCompStyle,
  onSetWireColor,
  onUpdateAnnotation,
  onDeleteAnnotation,
  onSetCompStyle,
}) => {
  if (!selectedWire && !selectedAnnotation && !selectedCompStyle) return null;

  return (
    <div className="quick-style-bar" onMouseDown={(e) => e.stopPropagation()}>
      {selectedWire && (
        <>
          <span className="qsb-tag">Wire: {selectedWire.node || selectedWire.id}</span>
          <div className="qsb-swatches">
            {PRESET_COLORS.map((col) => (
              <button
                key={col}
                type="button"
                className={`qsb-swatch ${selectedWire.color === col ? "active" : ""}`}
                style={{ background: col }}
                data-tooltip={`Set wire color ${col}`}
                onClick={() => onSetWireColor(col)}
              />
            ))}
          </div>
          <input
            type="color"
            className="qsb-color"
            value={selectedWire.color ?? "#000080"}
            onChange={(e) => onSetWireColor(e.target.value)}
            data-tooltip="Custom wire color"
          />
          <button
            type="button"
            className="cad-btn qsb-btn"
            onClick={() => onSetWireColor(undefined)}
          >
            Reset
          </button>
        </>
      )}

      {!selectedWire && selectedAnnotation && (
        <>
          <span className="qsb-tag">
            {selectedAnnotation.kind === "rect"
              ? "Frame"
              : selectedAnnotation.kind === "line"
              ? "Line"
              : "Text"}
          </span>
          {selectedAnnotation.kind === "text" && (
            <>
              <textarea
                className="qsb-textarea"
                rows={2}
                value={selectedAnnotation.text ?? ""}
                placeholder="Note text (Enter for new line)..."
                onChange={(e) => onUpdateAnnotation({ text: e.target.value })}
              />
              <label className="qsb-num">
                <span>Size</span>
                <input
                  type="number"
                  min={8}
                  max={36}
                  value={selectedAnnotation.fontSize ?? 13}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    if (Number.isFinite(v) && v >= 8 && v <= 36) {
                      onUpdateAnnotation({ fontSize: v });
                    }
                  }}
                />
              </label>
            </>
          )}
          {(selectedAnnotation.kind === "rect" || selectedAnnotation.kind === "line") && (
            <label className="sv-check">
              <input
                type="checkbox"
                checked={Boolean(selectedAnnotation.dashed)}
                onChange={(e) => onUpdateAnnotation({ dashed: e.target.checked })}
              />
              <span>Dashed</span>
            </label>
          )}
          <input
            type="color"
            className="qsb-color"
            value={selectedAnnotation.color ?? "#1f4e8c"}
            onChange={(e) => onUpdateAnnotation({ color: e.target.value })}
            data-tooltip="Annotation color"
          />
          <button
            type="button"
            className="cad-btn qsb-btn"
            onClick={onDeleteAnnotation}
          >
            Delete
          </button>
        </>
      )}

      {!selectedWire && !selectedAnnotation && selectedCompStyle && (
        <>
          <span className="qsb-tag">Label: {selectedCompStyle.id}</span>
          <input
            type="color"
            className="qsb-color"
            value={selectedCompStyle.label_color ?? "#000000"}
            onChange={(e) => onSetCompStyle({ label_color: e.target.value })}
            data-tooltip="Component label color"
          />
          <label className="qsb-num">
            <span>Size</span>
            <input
              type="number"
              min={8}
              max={24}
              value={selectedCompStyle.font_size ?? 11}
              onChange={(e) => {
                const v = Number(e.target.value);
                if (Number.isFinite(v) && v >= 8 && v <= 24) {
                  onSetCompStyle({ font_size: v });
                }
              }}
            />
          </label>
          <button
            type="button"
            className="cad-btn qsb-btn"
            onClick={() => onSetCompStyle({ label_color: undefined, font_size: undefined })}
          >
            Reset
          </button>
        </>
      )}
    </div>
  );
};
