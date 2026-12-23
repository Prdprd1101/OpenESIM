import React, { useRef } from "react";
import type { ToolMode } from "../state/ui_store";
import { ELEMENT_BAR_ITEMS, getSymbolSvgInner, SYMBOL_DEFS } from "../symbols/iec_symbols";
import type { ComponentType } from "../types/schema";

interface ElementBarProps {
  tool: ToolMode;
  placingType: ComponentType | null;
  onSelectElement: (type: ComponentType) => void;
}

export const ElementBar: React.FC<ElementBarProps> = ({
  tool,
  placingType,
  onSelectElement,
}) => {
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const scrollByAmount = (delta: number) => {
    scrollRef.current?.scrollBy({ left: delta, behavior: "smooth" });
  };

  return (
    <div id="element-bar-wrap">
      <button
        type="button"
        className="el-scroll-btn"
        data-tooltip="Scroll Elements Left"
        onClick={() => scrollByAmount(-200)}
      >
        ‹
      </button>
      <div
        id="element-bar"
        ref={scrollRef}
        onWheel={(e) => {
          if (scrollRef.current && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
            scrollRef.current.scrollLeft += e.deltaY;
          }
        }}
      >
        {ELEMENT_BAR_ITEMS.map((type) => {
          const def = SYMBOL_DEFS[type];
          const isActive = tool === "place" && placingType === type;
          return (
            <button
              key={type}
              type="button"
              className={`el-btn ${isActive ? "active" : ""}`}
              data-tooltip={`Place ${def.label} (Click-to-Stamp)`}
              onClick={() => onSelectElement(type)}
            >
              <svg
                viewBox="-44 -32 88 64"
                dangerouslySetInnerHTML={{ __html: getSymbolSvgInner(type) }}
              />
              <span>{def.shortLabel}</span>
            </button>
          );
        })}
      </div>
      <button
        type="button"
        className="el-scroll-btn"
        data-tooltip="Scroll Elements Right"
        onClick={() => scrollByAmount(200)}
      >
        ›
      </button>
    </div>
  );
};
