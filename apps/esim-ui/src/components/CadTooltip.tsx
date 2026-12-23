import React, { useEffect, useRef, useState } from "react";

interface TooltipState {
  text: string;
  x: number;
  y: number;
  placeAbove: boolean;
}

const TOOLTIP_DELAY_MS = 160;
const VIEWPORT_MARGIN = 6;

/**
 * Global floating CAD tooltip reading `[data-tooltip]` attributes with ~160ms hover delay.
 * Uses `position: fixed` so tooltips are never clipped by `overflow-x: auto` toolbars/element bars
 * and clamps horizontally/vertically inside the viewport bounds.
 */
export const CadTooltip: React.FC = () => {
  const [tip, setTip] = useState<TooltipState | null>(null);
  const timerRef = useRef<number | null>(null);
  const activeTargetRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const clearTimer = () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
    };

    const hide = () => {
      clearTimer();
      activeTargetRef.current = null;
      setTip(null);
    };

    const onPointerOver = (e: Event) => {
      const target = e.target;
      if (!(target instanceof Element)) return;
      const el = target.closest("[data-tooltip]") as HTMLElement | null;
      if (!el) {
        hide();
        return;
      }
      if (activeTargetRef.current === el) return;
      const text = el.getAttribute("data-tooltip")?.trim();
      if (!text) {
        hide();
        return;
      }

      clearTimer();
      activeTargetRef.current = el;
      setTip(null);

      timerRef.current = window.setTimeout(() => {
        if (activeTargetRef.current !== el || !el.isConnected) return;
        const rect = el.getBoundingClientRect();
        const estW = Math.min(280, Math.max(80, text.length * 6.4 + 14));
        const estH = 22;

        const spaceBelow = window.innerHeight - rect.bottom;
        const placeAbove = spaceBelow < estH + 12 && rect.top > estH + 12;

        let x = rect.left + rect.width / 2;
        const halfW = estW / 2;
        if (x - halfW < VIEWPORT_MARGIN) x = VIEWPORT_MARGIN + halfW;
        if (x + halfW > window.innerWidth - VIEWPORT_MARGIN) {
          x = window.innerWidth - VIEWPORT_MARGIN - halfW;
        }
        const y = placeAbove
          ? Math.max(VIEWPORT_MARGIN, rect.top - 5)
          : Math.min(window.innerHeight - VIEWPORT_MARGIN, rect.bottom + 5);

        setTip({ text, x, y, placeAbove });
      }, TOOLTIP_DELAY_MS);
    };

    const onPointerOut = (e: Event) => {
      const target = e.target;
      if (!(target instanceof Element)) return;
      const related = (e as PointerEvent).relatedTarget;
      const currentEl = activeTargetRef.current;
      if (currentEl && related instanceof Node && currentEl.contains(related)) return;
      if (currentEl && target.closest("[data-tooltip]") === currentEl) {
        hide();
      }
    };

    document.addEventListener("pointerover", onPointerOver, true);
    document.addEventListener("pointerout", onPointerOut, true);
    document.addEventListener("pointerdown", hide, true);
    window.addEventListener("blur", hide);
    window.addEventListener("scroll", hide, true);

    return () => {
      clearTimer();
      document.removeEventListener("pointerover", onPointerOver, true);
      document.removeEventListener("pointerout", onPointerOut, true);
      document.removeEventListener("pointerdown", hide, true);
      window.removeEventListener("blur", hide);
      window.removeEventListener("scroll", hide, true);
    };
  }, []);

  if (!tip) return null;

  return (
    <div
      className={`cad-tooltip ${tip.placeAbove ? "above" : "below"}`}
      role="tooltip"
      style={{
        left: `${Math.round(tip.x)}px`,
        top: `${Math.round(tip.y)}px`,
      }}
    >
      {tip.text}
    </div>
  );
};
