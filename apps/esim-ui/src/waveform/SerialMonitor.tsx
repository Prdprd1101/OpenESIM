import React, { useMemo, useState } from "react";
import type { SerialLogEntry } from "../bridge/engine_client";

interface SerialMonitorProps {
  logs: SerialLogEntry[];
  onJumpToTime: (timeSec: number) => void;
  onClose: () => void;
}

const BUS_FILTERS: Array<"ALL" | SerialLogEntry["bus"]> = ["ALL", "UART", "SPI", "I2C", "CAN"];

export const SerialMonitor: React.FC<SerialMonitorProps> = ({
  logs,
  onJumpToTime,
  onClose,
}) => {
  const [busFilter, setBusFilter] = useState<"ALL" | SerialLogEntry["bus"]>("ALL");
  const [mcuFilter, setMcuFilter] = useState<string>("ALL");
  const [query, setQuery] = useState<string>("");

  const mcuOptions = useMemo(() => {
    const ids = Array.from(new Set(logs.map((l) => l.mcuId)));
    return ["ALL", ...ids];
  }, [logs]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return logs.filter((entry) => {
      if (busFilter !== "ALL" && entry.bus !== busFilter) return false;
      if (mcuFilter !== "ALL" && entry.mcuId !== mcuFilter) return false;
      if (q && !entry.text.toLowerCase().includes(q) && !entry.mcuId.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [logs, busFilter, mcuFilter, query]);

  return (
    <div className="sv-serial-panel">
      <div className="sv-serial-head">
        <span className="sv-serial-title">Serial / Bus Monitor</span>
        <div className="sv-serial-filters">
          <select
            value={mcuFilter}
            onChange={(e) => setMcuFilter(e.target.value)}
            title="Filter by MCU"
          >
            {mcuOptions.map((id) => (
              <option key={id} value={id}>
                {id === "ALL" ? "All MCUs" : id}
              </option>
            ))}
          </select>
          <select
            value={busFilter}
            onChange={(e) => setBusFilter(e.target.value as "ALL" | SerialLogEntry["bus"])}
            title="Filter by Bus"
          >
            {BUS_FILTERS.map((b) => (
              <option key={b} value={b}>
                {b}
              </option>
            ))}
          </select>
          <input
            type="text"
            placeholder="Search logs..."
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <button type="button" className="dock-close" onClick={onClose} title="Hide Serial Monitor">
            ×
          </button>
        </div>
      </div>

      <div className="sv-serial-list">
        {filtered.length === 0 ? (
          <div className="sv-serial-empty">No matching serial/bus log entries.</div>
        ) : (
          filtered.map((entry, idx) => (
            <div
              key={`${entry.timeSec}-${entry.mcuId}-${idx}`}
              className="sv-serial-row"
              title="Click to jump Cursor X1 to this timestamp"
              onClick={() => onJumpToTime(entry.timeSec)}
            >
              <span className="sv-serial-time">[{(entry.timeSec * 1000).toFixed(3)}ms]</span>
              <span className={`sv-serial-bus bus-${entry.bus.toLowerCase()}`}>
                [{entry.mcuId}/{entry.bus}]
              </span>
              <span className="sv-serial-text">{entry.text}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
};
