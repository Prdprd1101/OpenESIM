import React, { useState } from "react";
import { LIB_TREE_DATA, SYMBOL_DEFS, type LibraryCategory } from "../symbols/iec_symbols";
import type { ComponentType } from "../types/schema";

interface LibraryBrowserProps {
  open: boolean;
  activeToolType: ComponentType | null;
  onSelectElement: (type: ComponentType) => void;
  onClose: () => void;
}

export const LibraryBrowser: React.FC<LibraryBrowserProps> = ({
  open,
  activeToolType,
  onSelectElement,
  onClose,
}) => {
  const [filter, setFilter] = useState("");
  const [collapsed, setCollapsed] = useState<Record<LibraryCategory, boolean>>({
    Power: false,
    Sources: false,
    Control: false,
    Other: false,
  });

  if (!open) return null;

  const q = filter.trim().toLowerCase();

  const toggleCat = (cat: LibraryCategory) => {
    setCollapsed((prev) => ({ ...prev, [cat]: !prev[cat] }));
  };

  return (
    <aside id="left-dock">
      <div className="dock-header">
        <span>Library Browser</span>
        <span className="dock-close" onClick={onClose} title="Hide Library">
          ×
        </span>
      </div>
      <input
        id="lib-search"
        type="text"
        placeholder="Filter elements..."
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />
      <div id="lib-tree">
        {LIB_TREE_DATA.map((cat) => {
          const items = cat.items.filter((t) => {
            if (!q) return true;
            const def = SYMBOL_DEFS[t];
            return (
              def.label.toLowerCase().includes(q) ||
              def.prefix.toLowerCase().includes(q) ||
              t.toLowerCase().includes(q)
            );
          });
          if (items.length === 0) return null;
          const isCollapsed = collapsed[cat.name];
          return (
            <div key={cat.name}>
              <div className="tree-cat-header" onClick={() => toggleCat(cat.name)}>
                <span>{isCollapsed ? "▸" : "▾"}</span>
                <span>{cat.name}</span>
              </div>
              <div className={`tree-items ${isCollapsed ? "collapsed" : ""}`}>
                {items.map((t) => {
                  const def = SYMBOL_DEFS[t];
                  return (
                    <div
                      key={t}
                      className={`tree-item ${activeToolType === t ? "active" : ""}`}
                      onClick={() => onSelectElement(t)}
                    >
                      <span>{def.label}</span>
                      <span className="tree-prefix">{def.prefix}</span>
                    </div>
                  );
                })}
              </div>
            </div>
          );
        })}
      </div>
    </aside>
  );
};
