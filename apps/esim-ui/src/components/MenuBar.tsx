import React from "react";
import type { EngineMode } from "../state/ui_store";

export type MenuEntry =
  | { sep: true }
  | { label: string; shortcut?: string; action: () => void };

export interface MenuGroup {
  id: string;
  items: MenuEntry[];
}

interface MenuBarProps {
  menus: MenuGroup[];
  openMenu: string | null;
  engineMode: EngineMode;
  isFallbackPreview?: boolean;
  capsTooltip: string;
  onToggleMenu: (id: string, e: React.MouseEvent) => void;
  onCloseMenu: () => void;
}

export const MenuBar: React.FC<MenuBarProps> = ({
  menus,
  openMenu,
  engineMode,
  isFallbackPreview,
  capsTooltip,
  onToggleMenu,
  onCloseMenu,
}) => {
  return (
    <div id="menubar">
      <div className="menu-left">
        {menus.map((m) => (
          <div
            key={m.id}
            className={`menu-item ${openMenu === m.id ? "open" : ""}`}
            onClick={(e) => onToggleMenu(m.id, e)}
          >
            {m.id}
            {openMenu === m.id && (
              <div className="menu-dropdown">
                {m.items.map((item, idx) =>
                  "sep" in item ? (
                    <div key={idx} className="menu-sep" />
                  ) : (
                    <div
                      key={item.label}
                      className="menu-action"
                      onClick={(e) => {
                        e.stopPropagation();
                        onCloseMenu();
                        item.action();
                      }}
                    >
                      <span>{item.label}</span>
                      {item.shortcut && <span className="menu-shortcut">{item.shortcut}</span>}
                    </div>
                  ),
                )}
              </div>
            )}
          </div>
        ))}
      </div>

      <div id="engine-badge" title={capsTooltip}>
        <span className={`status-dot ${engineMode === "wasm" ? "wasm" : ""}`} />
        <span>
          {engineMode === "desktop"
            ? "OpenESIM v1.0.0 | Desktop Native"
            : isFallbackPreview
            ? "OpenESIM v1.0.0 | Web WASM (Preview)"
            : "OpenESIM v1.0.0 | Web WASM"}
        </span>
      </div>
    </div>
  );
};
