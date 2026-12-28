import type { LintDiagnostic } from "../bridge/engine_client";
import type { CircuitFile } from "../types/schema";
import type { UiState } from "../state/ui_store";
import { detectJunctions, getComponentWorldPins, GRID_SIZE } from "./grid";
import { buildOrthogonalWire } from "./router";
import { getAnnotationBounds, getComponentLabelBox, getNetLabelTagWidth } from "./viewport";
import { drawComponentSymbol, formatParamDisplay, getMcuBoxGeometry, type SymbolColors } from "../symbols/iec_symbols";
import { hasComponentOverlap } from "../state/circuit_store";

interface CadPalette {
  bg: string;
  gridDot: string;
  wire: string;
  wireSelected: string;
  symStroke: string;
  symAccent: string;
  symFill: string;
  symText: string;
  symParam: string;
  junction: string;
  probe: string;
  selectStroke: string;
  selectFill: string;
  hoverStroke: string;
  error: string;
  wirePreview: string;
}

const LIGHT_CAD: CadPalette = {
  bg: "#ffffff",
  gridDot: "#c8c8c8",
  wire: "#000080",
  wireSelected: "#cc0000",
  symStroke: "#000080",
  symAccent: "#003399",
  symFill: "#ffffff",
  symText: "#000000",
  symParam: "#005500",
  junction: "#cc0000",
  probe: "#cc0000",
  selectStroke: "#0066cc",
  selectFill: "rgba(0, 102, 204, 0.08)",
  hoverStroke: "rgba(0, 102, 204, 0.45)",
  error: "#cc0000",
  wirePreview: "#cc0000",
};

const DARK_CAD: CadPalette = {
  bg: "#141418",
  gridDot: "#333340",
  wire: "#5cd65c",
  wireSelected: "#ff4d4d",
  symStroke: "#66b2ff",
  symAccent: "#80c0ff",
  symFill: "#141418",
  symText: "#e2e8f0",
  symParam: "#66d98a",
  junction: "#ff4d4d",
  probe: "#ff6666",
  selectStroke: "#4da6ff",
  selectFill: "rgba(77, 166, 255, 0.14)",
  hoverStroke: "rgba(77, 166, 255, 0.45)",
  error: "#ff4d4d",
  wirePreview: "#ff4d4d",
};

export function renderSchematic(
  canvas: HTMLCanvasElement,
  circuit: CircuitFile,
  ui: UiState,
  diagnostics: LintDiagnostic[],
): void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const dpr = window.devicePixelRatio || 1;
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  if (width <= 0 || height <= 0) return;

  if (canvas.width !== Math.floor(width * dpr) || canvas.height !== Math.floor(height * dpr)) {
    canvas.width = Math.floor(width * dpr);
    canvas.height = Math.floor(height * dpr);
  }

  const pal = ui.theme === "dark" ? DARK_CAD : LIGHT_CAD;
  const grid = circuit.layout.grid_size || GRID_SIZE;

  ctx.save();
  ctx.scale(dpr, dpr);

  // 1. Clean CAD sheet background
  ctx.fillStyle = pal.bg;
  ctx.fillRect(0, 0, width, height);

  // 2. 20px CAD grid dots
  const startX = Math.floor(-ui.panX / ui.zoom / grid) * grid;
  const endX = Math.ceil((width - ui.panX) / ui.zoom / grid) * grid;
  const startY = Math.floor(-ui.panY / ui.zoom / grid) * grid;
  const endY = Math.ceil((height - ui.panY) / ui.zoom / grid) * grid;

  ctx.fillStyle = pal.gridDot;
  for (let gx = startX; gx <= endX; gx += grid) {
    const sx = gx * ui.zoom + ui.panX;
    for (let gy = startY; gy <= endY; gy += grid) {
      const sy = gy * ui.zoom + ui.panY;
      ctx.beginPath();
      ctx.arc(sx, sy, 1.1, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  // World transform
  ctx.translate(ui.panX, ui.panY);
  ctx.scale(ui.zoom, ui.zoom);

  const selectedCompSet = new Set(ui.selectedCompIds);
  const selectedWireSet = new Set(ui.selectedWireIds);
  const selectedAnnSet = new Set(ui.selectedAnnotationIds);
  const errorCompIds = new Set(
    diagnostics.filter((d) => d.targetType === "component" && d.targetId).map((d) => d.targetId!),
  );
  const hasGlobalError = diagnostics.some((d) => d.targetType === "global" && d.severity === "error");

  // 2b. Background Schematic Annotations (rect frames & lines behind components)
  for (const ann of circuit.layout.annotations ?? []) {
    if (ann.kind === "text") continue;
    const isSel = selectedAnnSet.has(ann.id);
    const col = ann.color ?? (ui.theme === "dark" ? "#94a3b8" : "#475569");
    ctx.save();
    ctx.strokeStyle = isSel ? pal.selectStroke : col;
    ctx.lineWidth = isSel ? 2 : 1.4;
    if (ann.dashed) ctx.setLineDash([6, 4]);
    if (ann.kind === "rect") {
      const b = getAnnotationBounds(ann);
      ctx.fillStyle = isSel ? pal.selectFill : "transparent";
      ctx.fillRect(b.minX, b.minY, b.maxX - b.minX, b.maxY - b.minY);
      ctx.strokeRect(b.minX, b.minY, b.maxX - b.minX, b.maxY - b.minY);
    } else if (ann.kind === "line") {
      ctx.beginPath();
      ctx.moveTo(ann.x, ann.y);
      ctx.lineTo(ann.x2 ?? ann.x, ann.y2 ?? ann.y);
      ctx.stroke();
    }
    ctx.restore();
  }

  // 3. Wires (honoring custom per-wire `wire.color` — [P4-UI-ANN-1])
  for (const wire of circuit.layout.wires) {
    if (wire.points.length < 2) continue;
    const isSel = selectedWireSet.has(wire.id);
    ctx.strokeStyle = isSel ? pal.wireSelected : wire.color ?? pal.wire;
    ctx.lineWidth = isSel ? 2.4 : 1.5;
    ctx.lineCap = "square";
    ctx.lineJoin = "miter";
    ctx.beginPath();
    ctx.moveTo(wire.points[0][0], wire.points[0][1]);
    for (let i = 1; i < wire.points.length; i++) {
      ctx.lineTo(wire.points[i][0], wire.points[i][1]);
    }
    ctx.stroke();
  }

  // 4. Red Circular Junction Dots (automatic T-junctions)
  const junctions = detectJunctions(circuit);
  ctx.fillStyle = pal.junction;
  for (const [jx, jy] of junctions) {
    ctx.beginPath();
    ctx.arc(jx, jy, 3.2, 0, Math.PI * 2);
    ctx.fill();
  }

  // 5. Components
  for (const comp of circuit.electrical) {
    const layout = circuit.layout.components[comp.id];
    if (!layout) continue;

    const isSelected = selectedCompSet.has(comp.id);
    const isHovered = ui.hoveredCompId === comp.id;
    const isErr = errorCompIds.has(comp.id);

    // Selection / Hover / Error bounding box (tight wrap for NetLabel tags)
    if (isSelected || isHovered || isErr) {
      ctx.save();
      ctx.translate(layout.x, layout.y);
      ctx.rotate((layout.rot * Math.PI) / 180);
      if (comp.type === "NetLabel") {
        const tagW = getNetLabelTagWidth(String(comp.params.Net ?? ""));
        if (isSelected) {
          ctx.fillStyle = pal.selectFill;
          ctx.fillRect(-3, -11, tagW + 6, 22);
        }
        ctx.strokeStyle = isErr ? pal.error : isSelected ? pal.selectStroke : pal.hoverStroke;
        ctx.lineWidth = 1;
        ctx.setLineDash(isSelected || isErr ? [3, 2] : [2, 2]);
        ctx.strokeRect(-3, -11, tagW + 6, 22);
      } else {
        if (isSelected) {
          ctx.fillStyle = pal.selectFill;
          ctx.fillRect(-36, -36, 72, 72);
        }
        ctx.strokeStyle = isErr ? pal.error : isSelected ? pal.selectStroke : pal.hoverStroke;
        ctx.lineWidth = 1;
        ctx.setLineDash(isSelected || isErr ? [3, 2] : [2, 2]);
        ctx.strokeRect(-36, -36, 72, 72);
      }
  ctx.restore();
    }

    const symColors: SymbolColors = {
      stroke: isErr ? pal.error : pal.symStroke,
      fill: pal.symFill,
      text: isErr ? pal.error : pal.symText,
      param: pal.symParam,
      probe: pal.probe,
    };

    if (comp.type === "NetLabel") {
      const labelText = String(comp.params.Net ?? "");
      const tagW = getNetLabelTagWidth(labelText);
      ctx.save();
      ctx.translate(layout.x, layout.y);
      ctx.rotate((layout.rot * Math.PI) / 180);
      ctx.fillStyle = pal.symFill;
      ctx.strokeStyle = isErr ? pal.error : isSelected ? pal.selectStroke : pal.symAccent;
      ctx.lineWidth = isSelected ? 1.8 : 1.3;
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.lineTo(8, -8);
      ctx.lineTo(tagW, -8);
      ctx.lineTo(tagW, 8);
      ctx.lineTo(8, 8);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle = isErr ? pal.error : pal.symAccent;
      ctx.font = "600 10.5px Consolas, 'Courier New', monospace";
      ctx.textBaseline = "middle";
      // Keep NetLabel text upright when rotated 180° (Phase 4.1)
      if (layout.rot === 180) {
        ctx.save();
        ctx.translate(8 + (tagW - 8) / 2, 0);
        ctx.rotate(Math.PI);
        ctx.textAlign = "center";
        ctx.fillText(labelText, 0, 0.5);
        ctx.restore();
      } else {
        ctx.textAlign = "left";
        ctx.fillText(labelText, 10, 0.5);
      }

      ctx.fillStyle = isErr ? pal.error : pal.symAccent;
      ctx.beginPath();
      ctx.arc(0, 0, 2.3, 0, Math.PI * 2);
      ctx.fill();
  ctx.restore();
      continue;
    }

    const matchingMcu = comp.type === "MCU" ? circuit.mcu?.find((m) => m.id === comp.id) : undefined;
    ctx.save();
    ctx.translate(layout.x, layout.y);
    ctx.rotate((layout.rot * Math.PI) / 180);
    if (comp.type === "MCU" && matchingMcu) {
      const geom = getMcuBoxGeometry(matchingMcu);
      ctx.strokeStyle = symColors.stroke;
      ctx.fillStyle = symColors.fill;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      for (const lp of geom.leftPins) {
        ctx.moveTo(lp.x, lp.y);
        ctx.lineTo(-geom.halfW, lp.y);
      }
      for (const rp of geom.rightPins) {
        ctx.moveTo(geom.halfW, rp.y);
        ctx.lineTo(rp.x, rp.y);
      }
      ctx.stroke();

      ctx.fillRect(-geom.halfW, -geom.halfH, geom.halfW * 2, geom.halfH * 2);
      ctx.strokeRect(-geom.halfW, -geom.halfH, geom.halfW * 2, geom.halfH * 2);

      // Pin labels inside Dynamic MCU box
      ctx.fillStyle = symColors.text;
      ctx.font = "600 8.5px Consolas, monospace";
      ctx.textBaseline = "middle";
      ctx.textAlign = "left";
      for (const lp of geom.leftPins) {
        ctx.fillText(lp.name, -geom.halfW + 3, lp.y);
      }
      ctx.textAlign = "right";
      for (const rp of geom.rightPins) {
        ctx.fillText(rp.name, geom.halfW - 3, rp.y);
      }

      ctx.textAlign = "center";
      ctx.font = "bold 9.5px 'Segoe UI', Arial, sans-serif";
      ctx.fillText(comp.id, 0, -5);
      ctx.fillStyle = symColors.param;
      ctx.font = "8px Consolas, monospace";
      ctx.fillText(matchingMcu.board.startsWith("stm32") ? "STM32" : "Arduino", 0, 7);
    } else {
      drawComponentSymbol(ctx, comp.type, symColors, comp.id, comp.params);
    }
    ctx.restore();

    // Pin dots when hovered, selected, or in wire mode
    if (isHovered || ui.tool === "wire" || isSelected || ui.hoveredPin?.compId === comp.id) {
      const pins = getComponentWorldPins(comp.type, layout, matchingMcu);
      ctx.fillStyle = isErr ? pal.error : pal.symAccent;
      for (const [px, py] of pins) {
        ctx.beginPath();
        ctx.arc(px, py, 2.6, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    // Movable Component ID & displayed parameters (using shared label_offset anchor)
    const labelBox = getComponentLabelBox(comp, layout);
    if (!labelBox) continue;

    if (ui.hoveredLabelCompId === comp.id) {
      ctx.save();
      ctx.strokeStyle = pal.hoverStroke;
      ctx.lineWidth = 1;
      ctx.setLineDash([2, 2]);
      ctx.strokeRect(labelBox.x, labelBox.y, labelBox.w, labelBox.h);
  ctx.restore();
    }

    const titleText =
      comp.type === "VoltageProbe" ||
      comp.type === "DiffVoltageProbe" ||
      comp.type === "CurrentProbe"
        ? String(comp.params.Name ?? comp.id)
        : comp.id;

    const labelFontSize = layout.font_size ?? 11;
    const labelColor = isErr ? pal.error : layout.label_color ?? pal.symText;
    ctx.fillStyle = labelColor;
    ctx.font = `600 ${labelFontSize}px 'Segoe UI', Arial, sans-serif`;
    ctx.textAlign = labelBox.anchor;
    ctx.textBaseline = "alphabetic";
    ctx.fillText(titleText, layout.x + labelBox.lx, layout.y + labelBox.ly);

    if (
      comp.type !== "VoltageProbe" &&
      comp.type !== "DiffVoltageProbe" &&
      comp.type !== "CurrentProbe"
    ) {
      const shownParams = layout.display
        .filter((k) => comp.params[k] !== undefined)
        .map((k) => formatParamDisplay(comp.type, k, comp.params[k]))
        .join(", ");

      if (shownParams) {
        const paramFontSize = Math.max(8, labelFontSize - 1);
        ctx.fillStyle = layout.label_color ?? pal.symParam;
        ctx.font = `${paramFontSize}px Consolas, 'Courier New', monospace`;
        ctx.fillText(shownParams, layout.x + labelBox.lx, layout.y + labelBox.ly + paramFontSize + 2);
      }
    }
  }

  // 5b. Layout Net Labels (clean PSIM-style non-overlapping flags for vout, gate1, etc.)
  for (const lb of circuit.layout.labels ?? []) {
    // Skip if already rendered as a NetLabel component in electrical
    if (lb.id.startsWith("lb_") && circuit.layout.components[lb.id.slice(3)]) continue;
    const text = lb.node;
    if (!text) continue;

    ctx.save();
    ctx.font = "600 10px Consolas, 'Courier New', monospace";
    const tw = ctx.measureText(text).width;
    const padX = 4;
    const boxW = tw + padX * 2;
    const boxH = 14;

    // Position flag smartly: if a component sits directly above (e.g. Err.in1), place flag below;
    // if a component sits directly left (e.g. PWM1.out), place flag to the right; else place above-right.
    let dx = 5;
    let dy = -boxH - 4;
    for (const compLayout of Object.values(circuit.layout.components)) {
      if (Math.abs(compLayout.x - lb.x) <= 10 && compLayout.y < lb.y && lb.y - compLayout.y <= 30) {
        dx = -boxW / 2;
        dy = 6;
        break;
      }
      if (Math.abs(compLayout.y - lb.y) <= 10 && compLayout.x < lb.x && lb.x - compLayout.x <= 30) {
        dx = 6;
        dy = -boxH / 2;
        break;
      }
    }

    // Small anchor dot at pin/wire point
    ctx.fillStyle = pal.symAccent;
    ctx.beginPath();
    ctx.arc(lb.x, lb.y, 2.3, 0, Math.PI * 2);
    ctx.fill();

    // Sharp CAD flag box
    const fx = lb.x + dx;
    const fy = lb.y + dy;
    ctx.fillStyle = pal.symFill;
    ctx.strokeStyle = pal.symAccent;
    ctx.lineWidth = 1;
    ctx.fillRect(fx, fy, boxW, boxH);
    ctx.strokeRect(fx, fy, boxW, boxH);

    ctx.fillStyle = pal.symAccent;
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(text, fx + padX, fy + boxH / 2 + 0.5);
  ctx.restore();
  }

  // 5c. Text Note Annotations (rendered above components for crisp readability)
  for (const ann of circuit.layout.annotations ?? []) {
    if (ann.kind !== "text") continue;
    const isSel = selectedAnnSet.has(ann.id);
    const fs = ann.fontSize ?? 13;
    const text = ann.text ?? "Note";
    const lines = text.split("\n");
    ctx.save();
    if (isSel) {
      const b = getAnnotationBounds(ann);
      ctx.fillStyle = pal.selectFill;
      ctx.strokeStyle = pal.selectStroke;
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 2]);
      ctx.fillRect(b.minX, b.minY, b.maxX - b.minX, b.maxY - b.minY);
      ctx.strokeRect(b.minX, b.minY, b.maxX - b.minX, b.maxY - b.minY);
      ctx.setLineDash([]);
    }
    ctx.fillStyle = ann.color ?? pal.symText;
    ctx.font = `600 ${fs}px 'Segoe UI', Arial, sans-serif`;
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    lines.forEach((line, idx) => {
      ctx.fillText(line, ann.x, ann.y + idx * fs * 1.3);
    });
    ctx.restore();
  }

  // 6. Smart Pin-to-Wire Hover Highlight (P2-FE-3: clear affordance in Light & Dark CAD)
  if (ui.hoveredPin && ui.tool === "select" && !ui.wireStart) {
    ctx.save();
    ctx.fillStyle = pal.probe;
    ctx.beginPath();
    ctx.arc(ui.hoveredPin.x, ui.hoveredPin.y, 4, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = pal.probe;
    ctx.lineWidth = 1.6;
    ctx.strokeRect(ui.hoveredPin.x - 6, ui.hoveredPin.y - 6, 12, 12);
  ctx.restore();
  }

  // 7. Directional Marquee Box Selection (Left->Right: Crossing green dashed, Right->Left: Window blue solid)
  if (ui.marqueeRect) {
    const isCrossing = ui.marqueeRect.x2 >= ui.marqueeRect.x1;
    const x = Math.min(ui.marqueeRect.x1, ui.marqueeRect.x2);
    const y = Math.min(ui.marqueeRect.y1, ui.marqueeRect.y2);
    const w = Math.abs(ui.marqueeRect.x2 - ui.marqueeRect.x1);
    const h = Math.abs(ui.marqueeRect.y2 - ui.marqueeRect.y1);
    ctx.save();
    if (isCrossing) {
      ctx.fillStyle = "rgba(21, 128, 61, 0.10)";
      ctx.strokeStyle = "#15803d";
      ctx.setLineDash([4, 3]);
    } else {
      ctx.fillStyle = "rgba(0, 102, 204, 0.10)";
      ctx.strokeStyle = "#0066cc";
      ctx.setLineDash([]);
    }
    ctx.lineWidth = 1.2;
    ctx.fillRect(x, y, w, h);
    ctx.strokeRect(x, y, w, h);
  ctx.restore();
  }

  // 8. Click-to-Stamp Ghost Preview (with overlap warning box — Phase 4.1)
  if (ui.tool === "place" && ui.placingType) {
    const isBlocked =
      ui.placingType !== "NetLabel" &&
      hasComponentOverlap(circuit, ui.cursorWorld.x, ui.cursorWorld.y);
    ctx.save();
    ctx.globalAlpha = 0.7;
    ctx.translate(ui.cursorWorld.x, ui.cursorWorld.y);
    ctx.rotate((ui.ghostRot * Math.PI) / 180);
    drawComponentSymbol(ctx, ui.placingType, {
      stroke: isBlocked ? pal.error : pal.symStroke,
      fill: pal.symFill,
      text: isBlocked ? pal.error : pal.symText,
      param: pal.symParam,
      probe: pal.probe,
    });
    if (isBlocked) {
      ctx.strokeStyle = pal.error;
      ctx.lineWidth = 1.6;
      ctx.setLineDash([4, 2]);
      ctx.strokeRect(-32, -32, 64, 64);
    }
    ctx.restore();
  }

  // 9. Orthogonal Wire Preview (follows cursor direction & Space toggles corner mode)
  if (ui.wireStart) {
    const pts = buildOrthogonalWire(
      ui.wireStart,
      [ui.cursorWorld.x, ui.cursorWorld.y],
      ui.wireCornerMode,
    );
    if (pts.length >= 2) {
      ctx.save();
      ctx.strokeStyle = pal.wirePreview;
      ctx.lineWidth = 1.5;
      ctx.setLineDash([4, 2]);
      ctx.beginPath();
      ctx.moveTo(pts[0][0], pts[0][1]);
      for (let i = 1; i < pts.length; i++) {
        ctx.lineTo(pts[i][0], pts[i][1]);
      }
      ctx.stroke();
  ctx.restore();
    }
  }

  // 9b. Live Annotation Drag Preview (rect / line)
  if (ui.annotationDrag) {
    ctx.save();
    ctx.strokeStyle = pal.selectStroke;
    ctx.lineWidth = 1.5;
    ctx.setLineDash([5, 3]);
    if (ui.annotationDrag.kind === "rect") {
      const x = Math.min(ui.annotationDrag.x1, ui.annotationDrag.x2);
      const y = Math.min(ui.annotationDrag.y1, ui.annotationDrag.y2);
      const w = Math.abs(ui.annotationDrag.x2 - ui.annotationDrag.x1);
      const h = Math.abs(ui.annotationDrag.y2 - ui.annotationDrag.y1);
      ctx.strokeRect(x, y, w, h);
    } else {
      ctx.beginPath();
      ctx.moveTo(ui.annotationDrag.x1, ui.annotationDrag.y1);
      ctx.lineTo(ui.annotationDrag.x2, ui.annotationDrag.y2);
      ctx.stroke();
    }
    ctx.restore();
  }

  ctx.restore();

  // 10. Global Linter Banner on Canvas (word-wrapped & clamped inside viewport, never clipped)
  if (hasGlobalError) {
    const errDiag = diagnostics.find((d) => d.targetType === "global" && d.severity === "error");
    const fullMsg = `LINTER ERROR: ${errDiag?.message ?? "Check circuit configuration"}`;
    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.font = "600 11px 'Segoe UI', Arial, sans-serif";

    const padX = 10;
    const padY = 6;
    const lineH = 15;
    const maxBoxW = Math.min(Math.max(180, width - 24), 560);
    const maxTextW = Math.max(120, maxBoxW - padX * 2);

    // Word-wrap long error messages cleanly (and hard-break single oversized tokens if needed)
    const lines: string[] = [];
    const words = fullMsg.split(/\s+/);
    let currentLine = "";
    for (const word of words) {
      const candidate = currentLine ? `${currentLine} ${word}` : word;
      if (ctx.measureText(candidate).width <= maxTextW) {
        currentLine = candidate;
      } else {
        if (currentLine) {
          lines.push(currentLine);
          currentLine = "";
        }
        if (ctx.measureText(word).width <= maxTextW) {
          currentLine = word;
        } else {
          let chunk = "";
          for (const ch of word) {
            if (ctx.measureText(chunk + ch).width > maxTextW && chunk) {
              lines.push(chunk);
              chunk = ch;
            } else {
              chunk += ch;
            }
          }
          currentLine = chunk;
        }
      }
    }
    if (currentLine) lines.push(currentLine);

    const widestLine = Math.max(...lines.map((l) => ctx.measureText(l).width), 100);
    const boxW = Math.min(maxBoxW, Math.ceil(widestLine + padX * 2));
    const boxH = padY * 2 + lines.length * lineH;
    const boxX = Math.max(12, width - boxW - 12);
    const boxY = 8;

    ctx.fillStyle = "#cc0000";
    ctx.fillRect(boxX, boxY, boxW, boxH);
    ctx.strokeStyle = "#7f1d1d";
    ctx.lineWidth = 1;
    ctx.strokeRect(boxX, boxY, boxW, boxH);

    ctx.fillStyle = "#ffffff";
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    lines.forEach((line, idx) => {
      ctx.fillText(line, boxX + padX, boxY + padY + lineH * idx + lineH / 2);
    });
  ctx.restore();
  }
}

/**
 * V1.2.0: Auto-Cropped Schematic Image Export (PNG).
 * Computes tight bounding box of all components, labels, wires, and annotations + padding,
 * then renders at 2x DPR onto an offscreen canvas with zero wasted whitespace.
 */
export async function exportCroppedSchematicPng(
  circuit: CircuitFile,
  theme: "light" | "dark" = "light",
  padding = 32,
  scale = 2,
): Promise<Uint8Array | null> {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;

  const includePoint = (x: number, y: number) => {
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  };
  const includeBox = (x1: number, y1: number, x2: number, y2: number) => {
    includePoint(x1, y1);
    includePoint(x2, y2);
  };

  for (const comp of circuit.electrical) {
    const layout = circuit.layout.components[comp.id];
    if (!layout) continue;
    if (comp.type === "NetLabel") {
      const tagW = getNetLabelTagWidth(String(comp.params.Net ?? ""));
      includeBox(layout.x - tagW, layout.y - 12, layout.x + tagW, layout.y + 12);
    } else {
      includeBox(layout.x - 42, layout.y - 42, layout.x + 42, layout.y + 42);
    }
    const lb = getComponentLabelBox(comp, layout);
    if (lb) {
      includeBox(lb.x, lb.y, lb.x + lb.w, lb.y + lb.h);
    }
  }

  for (const wire of circuit.layout.wires) {
    for (const [wx, wy] of wire.points) {
      includeBox(wx - 4, wy - 4, wx + 4, wy + 4);
    }
  }

  for (const lb of circuit.layout.labels ?? []) {
    includeBox(lb.x - 10, lb.y - 20, lb.x + lb.node.length * 7 + 16, lb.y + 20);
  }

  for (const ann of circuit.layout.annotations ?? []) {
    const b = getAnnotationBounds(ann);
    includeBox(b.minX, b.minY, b.maxX, b.maxY);
  }

  if (!Number.isFinite(minX) || !Number.isFinite(minY)) {
    minX = 0;
    minY = 0;
    maxX = 640;
    maxY = 400;
  }

  const worldW = Math.max(120, Math.ceil(maxX - minX + padding * 2));
  const worldH = Math.max(100, Math.ceil(maxY - minY + padding * 2));
  const clampedScale = Math.min(scale, 4096 / Math.max(worldW, worldH, 1));

  const offscreen = document.createElement("canvas");
  offscreen.style.width = `${worldW}px`;
  offscreen.style.height = `${worldH}px`;
  offscreen.width = Math.max(1, Math.round(worldW * clampedScale));
  offscreen.height = Math.max(1, Math.round(worldH * clampedScale));

  const ctx = offscreen.getContext("2d");
  if (!ctx) return null;

  // Render clean schematic with exact cropped pan/zoom and zero selection overlays
  const cleanUi: UiState = {
    tool: "select",
    placingType: null,
    placingPart: null,
    ghostRot: 0,
    selectedCompIds: [],
    selectedWireIds: [],
    selectedAnnotationIds: [],
    annotationDrag: null,
    marqueeRect: null,
    hoveredCompId: null,
    hoveredPin: null,
    hoveredLabelCompId: null,
    editingCompId: null,
    cursorWorld: { x: 0, y: 0 },
    wireStart: null,
    wireCornerMode: "hv",
    zoom: 1,
    panX: Math.round(-minX + padding),
    panY: Math.round(-minY + padding),
    isPanning: false,
    spaceDown: false,
    theme,
    leftDockOpen: false,
    rightDockOpen: false,
    rightDockTab: "mcu",
    engineMode: "web" as "wasm",
    capabilities: null,
    simviewOpen: false,
    simviewMode: "floating",
    simviewMinimized: false,
    statusMessage: "",
  };

  // Override devicePixelRatio scaling via explicit transform for offscreen canvas
  const origGetBoundingClientRect = offscreen.getBoundingClientRect.bind(offscreen);
  offscreen.getBoundingClientRect = () =>
    ({
      ...origGetBoundingClientRect(),
      width: worldW,
      height: worldH,
      left: 0,
      top: 0,
      right: worldW,
      bottom: worldH,
    }) as DOMRect;

  const origDpr = window.devicePixelRatio;
  try {
    Object.defineProperty(window, "devicePixelRatio", {
      value: clampedScale,
      configurable: true,
    });
    renderSchematic(offscreen, circuit, cleanUi, []);
  } finally {
    Object.defineProperty(window, "devicePixelRatio", {
      value: origDpr,
      configurable: true,
    });
  }

  const blob = await new Promise<Blob | null>((resolve) =>
    offscreen.toBlob((b) => resolve(b), "image/png"),
  );
  if (!blob) return null;
  return new Uint8Array(await blob.arrayBuffer());
}
