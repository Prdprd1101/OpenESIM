import React, { useState } from "react";
import type { EngineMode } from "../state/ui_store";

export type MenuEntry =
  | { sep: true }
  | { label: string; shortcut?: string; action: () => void }
  | { label: string; children: MenuEntry[] };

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

const MenuDropdownList: React.FC<{
  items: MenuEntry[];
  onCloseMenu: () => void;
}> = ({ items, onCloseMenu }) => {
  const [openSub, setOpenSub] = useState<string | null>(null);

  return (
    <>
      {items.map((item, idx) => {
        if ("sep" in item) {
          return <div key={idx} className="menu-sep" />;
        }
        if ("children" in item) {
          const isOpen = openSub === item.label;
          return (
            <div
              key={item.label}
              className={`menu-action menu-sub-trigger ${isOpen ? "open" : ""}`}
              onMouseEnter={() => setOpenSub(item.label)}
              onClick={(e) => {
                e.stopPropagation();
                setOpenSub((prev) => (prev === item.label ? null : item.label));
              }}
            >
              <span>{item.label}</span>
              <span className="menu-shortcut">▸</span>
              {isOpen && (
                <div className="menu-dropdown menu-submenu">
                  <MenuDropdownList items={item.children} onCloseMenu={onCloseMenu} />
                </div>
              )}
            </div>
          );
        }
        return (
          <div
            key={item.label}
            className="menu-action"
            onMouseEnter={() => setOpenSub(null)}
            onClick={(e) => {
              e.stopPropagation();
              onCloseMenu();
              item.action();
            }}
          >
            <span>{item.label}</span>
            {item.shortcut && <span className="menu-shortcut">{item.shortcut}</span>}
          </div>
        );
      })}
    </>
  );
};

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
                <MenuDropdownList items={m.items} onCloseMenu={onCloseMenu} />
              </div>
            )}
          </div>
        ))}
      </div>

      <div id="engine-badge" title={capsTooltip}>
        <span className={`status-dot ${engineMode === "wasm" ? "wasm" : ""}`} />
        <span>
          {engineMode === "desktop"
            ? "OpenESIM v1.3.0 | Desktop Native"
            : isFallbackPreview
            ? "OpenESIM v1.3.0 | Web WASM (Preview)"
            : "OpenESIM v1.3.0 | Web WASM"}
        </span>
      </div>
    </div>
  );
};
