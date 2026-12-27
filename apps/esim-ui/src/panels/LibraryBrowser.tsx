import React, { useState } from "react";
import type { LibraryPart } from "../bridge/engine_client";
import { LIB_TREE_DATA, SYMBOL_DEFS, type LibraryCategory } from "../symbols/iec_symbols";
import type { ComponentType } from "../types/schema";

interface LibraryBrowserProps {
  open: boolean;
  activeToolType: ComponentType | null;
  activePartId?: string | null;
  libraryParts?: LibraryPart[];
  onSelectElement: (type: ComponentType) => void;
  onSelectPart?: (part: LibraryPart) => void;
  onClose: () => void;
}

function formatPartSpecs(part: LibraryPart): string {
  const p = part.params;
  const bits: string[] = [];
  if (p.v_ds_max !== undefined) bits.push(`${p.v_ds_max}V`);
  else if (p.v_ce_max !== undefined) bits.push(`${p.v_ce_max}V`);
  else if (p.v_r_max !== undefined) bits.push(`${p.v_r_max}V`);

  if (p.i_d_max !== undefined) bits.push(`${p.i_d_max}A`);
  else if (p.i_c_max !== undefined) bits.push(`${p.i_c_max}A`);
  else if (p.i_f_max !== undefined) bits.push(`${p.i_f_max}A`);

  if (p.r_on !== undefined) {
    const r = Number(p.r_on);
    bits.push(Number.isFinite(r) && r < 1 ? `Ron=${(r * 1000).toFixed(0)}mΩ` : `Ron=${p.r_on}Ω`);
  }
  if (p.v_f !== undefined) bits.push(`Vf=${p.v_f}V`);
  if (p.v_ce_sat !== undefined) bits.push(`Vce=${p.v_ce_sat}V`);
  return bits.join(" · ");
}

export const LibraryBrowser: React.FC<LibraryBrowserProps> = ({
  open,
  activeToolType,
  activePartId,
  libraryParts = [],
  onSelectElement,
  onSelectPart,
  onClose,
}) => {
  const [tab, setTab] = useState<"symbols" | "parts">("symbols");
  const [filter, setFilter] = useState("");
  const [collapsed, setCollapsed] = useState<Record<LibraryCategory, boolean>>({
    Passive: false,
    Switches: false,
    "Active & Semiconductors": false,
    Sources: false,
    "Math & Control": false,
    "Digital & Logic": false,
    Motors: false,
    "Probes & Ground": false,
    "MCU & System": false,
  });

  if (!open) return null;

  const q = filter.trim().toLowerCase();

  const toggleCat = (cat: LibraryCategory) => {
    setCollapsed((prev) => ({ ...prev, [cat]: !prev[cat] }));
  };

  const filteredParts = libraryParts.filter((part) => {
    if (!q) return true;
    return (
      part.part_id.toLowerCase().includes(q) ||
      part.category.toLowerCase().includes(q) ||
      part.manufacturer.toLowerCase().includes(q) ||
      part.description.toLowerCase().includes(q)
    );
  });

  return (
    <aside id="left-dock">
      <div className="dock-header">
        <span>Library Browser</span>
        <span className="dock-close" onClick={onClose} title="Hide Library">
          ×
        </span>
      </div>
      <div className="lib-tabs">
        <button
          type="button"
          className={`lib-tab ${tab === "symbols" ? "active" : ""}`}
          onClick={() => setTab("symbols")}
        >
          Symbols
        </button>
        <button
          type="button"
          className={`lib-tab ${tab === "parts" ? "active" : ""}`}
          onClick={() => setTab("parts")}
        >
          Parts ({libraryParts.length})
        </button>
      </div>
      <input
        id="lib-search"
        type="text"
        placeholder={tab === "symbols" ? "Filter elements..." : "Search part / mfg..."}
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />

      {tab === "symbols" ? (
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
                    const isAct = activeToolType === t && !activePartId;
                    return (
                      <div
                        key={t}
                        className={`tree-item ${isAct ? "active" : ""}`}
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
      ) : (
        <div id="lib-tree">
          {filteredParts.length === 0 ? (
            <div className="lib-empty">No matching parts found.</div>
          ) : (
            filteredParts.map((part) => {
              const isAct = activePartId === part.part_id;
              return (
                <div
                  key={part.part_id}
                  className={`part-card ${isAct ? "active" : ""}`}
                  onClick={() => onSelectPart?.(part)}
                  data-tooltip={`${part.description} — Click to stamp`}
                >
                  <div className="part-card-head">
                    <span className="part-id">{part.part_id}</span>
                    <span className="tree-prefix">{part.category}</span>
                  </div>
                  <div className="part-mfg">{part.manufacturer}</div>
                  <div className="part-specs">{formatPartSpecs(part)}</div>
                </div>
              );
            })
          )}
        </div>
      )}
    </aside>
  );
};
