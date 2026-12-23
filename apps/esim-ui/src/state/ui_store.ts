import type { EngineCapabilities } from "../bridge/engine_client";
import type { PinHitResult, WorldRect } from "../canvas/viewport";
import type { ComponentType, RotationDeg } from "../types/schema";

export type ToolMode = "select" | "place" | "wire";
export type CadTheme = "light" | "dark";
export type EngineMode = "desktop" | "wasm";
export type RightDockTab = "mcu" | "json";
export type SimviewMode = "floating" | "split" | "maximized";

export interface UiState {
  tool: ToolMode;
  placingType: ComponentType | null;
  ghostRot: RotationDeg;
  selectedCompIds: string[];
  selectedWireIds: string[];
  marqueeRect: WorldRect | null;
  hoveredCompId: string | null;
  hoveredPin: PinHitResult | null;
  hoveredLabelCompId: string | null;
  editingCompId: string | null;
  cursorWorld: { x: number; y: number };
  wireStart: [number, number] | null;
  zoom: number;
  panX: number;
  panY: number;
  isPanning: boolean;
  spaceDown: boolean;
  theme: CadTheme;
  leftDockOpen: boolean;
  rightDockOpen: boolean;
  rightDockTab: RightDockTab;
  engineMode: EngineMode;
  capabilities: EngineCapabilities | null;
  simviewOpen: boolean;
  simviewMode: SimviewMode;
  simviewMinimized: boolean;
  statusMessage: string;
}

export const DEFAULT_STATUS_MSG =
  "Ready | Double-click element for properties | Click Pin or W: Wire | Right-Click/R: Rotate | F8: Run Sim";

export function createInitialUiState(): UiState {
  return {
    tool: "select",
    placingType: null,
    ghostRot: 0,
    selectedCompIds: [],
    selectedWireIds: [],
    marqueeRect: null,
    hoveredCompId: null,
    hoveredPin: null,
    hoveredLabelCompId: null,
    editingCompId: null,
    cursorWorld: { x: 0, y: 0 },
    wireStart: null,
    zoom: 1.0,
    panX: 20,
    panY: 10,
    isPanning: false,
    spaceDown: false,
    theme: "light",
    leftDockOpen: true,
    rightDockOpen: false,
    rightDockTab: "mcu",
    engineMode: "desktop",
    capabilities: null,
    simviewOpen: false,
    simviewMode: "floating",
    simviewMinimized: false,
    statusMessage: DEFAULT_STATUS_MSG,
  };
}
