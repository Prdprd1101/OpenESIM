import React, { useState } from "react";

export interface RecentFileEntry {
  name: string;
  path?: string;
  url?: string;
  openedAt: number;
}

export interface ExampleCardItem {
  title: string;
  fileName: string;
  url: string;
  category: "DC-DC" | "AC-DC" | "DC-AC";
  summary: string;
}

export const EXAMPLE_CATALOG: ExampleCardItem[] = [
  // DC-DC (Converter)
  {
    title: "Buck Converter (24V → 12V)",
    fileName: "Buck_24_12.esim.json",
    url: "/examples/dc_dc/Buck_24_12.esim.json",
    category: "DC-DC",
    summary: "Open-loop 20 kHz synchronous/diode Buck step-down converter",
  },
  {
    title: "Closed-Loop Buck (PI)",
    fileName: "Buck_24_12_PI.esim.json",
    url: "/examples/dc_dc/Buck_24_12_PI.esim.json",
    category: "DC-DC",
    summary: "Voltage-mode PI feedback controller regulating 12 V output",
  },
  {
    title: "MCU Buck PID (Arduino C++)",
    fileName: "buck_mcu_arduino.esim.json",
    url: "/examples/dc_dc/buck_mcu_arduino.esim.json",
    category: "DC-DC",
    summary: "Software-in-the-Loop C++ Arduino PID digital control",
  },
  // AC-DC (Rectifier)
  {
    title: "1-Phase Half-Wave Rectifier",
    fileName: "Rectifier_1ph_HalfWave.esim.json",
    url: "/examples/ac_dc/Rectifier_1ph_HalfWave.esim.json",
    category: "AC-DC",
    summary: "Single-phase AC source with diode & resistive load",
  },
  {
    title: "1-Phase Full-Bridge Rectifier",
    fileName: "Rectifier_1ph_FullBridge.esim.json",
    url: "/examples/ac_dc/Rectifier_1ph_FullBridge.esim.json",
    category: "AC-DC",
    summary: "4-diode Graetz bridge rectifier with DC output filter",
  },
  {
    title: "3-Phase Rectifier (With Neutral)",
    fileName: "Rectifier_3ph_WithNeutral.esim.json",
    url: "/examples/ac_dc/Rectifier_3ph_WithNeutral.esim.json",
    category: "AC-DC",
    summary: "3-phase 6-pulse diode bridge with grounded neutral",
  },
  {
    title: "3-Phase Rectifier (No Neutral)",
    fileName: "Rectifier_3ph_NoNeutral.esim.json",
    url: "/examples/ac_dc/Rectifier_3ph_NoNeutral.esim.json",
    category: "AC-DC",
    summary: "3-phase 6-pulse diode bridge without neutral return",
  },
  // DC-AC (Inverter)
  {
    title: "1-Phase Inverter",
    fileName: "Inverter_1ph.esim.json",
    url: "/examples/dc_ac/Inverter_1ph.esim.json",
    category: "DC-AC",
    summary: "Single-phase H-bridge SPWM inverter with RL load",
  },
  {
    title: "3-Phase Inverter (R Load)",
    fileName: "Inverter_3ph_R.esim.json",
    url: "/examples/dc_ac/Inverter_3ph_R.esim.json",
    category: "DC-AC",
    summary: "Three-phase 2-level SPWM inverter driving balanced R load",
  },
  {
    title: "3-Phase Inverter (LCL Filter)",
    fileName: "Inverter_3ph_LCL_R.esim.json",
    url: "/examples/dc_ac/Inverter_3ph_LCL_R.esim.json",
    category: "DC-AC",
    summary: "Three-phase SPWM inverter with harmonic LCL output filter",
  },
  {
    title: "3-Phase Inverter (dq PI Control)",
    fileName: "Inverter_3ph_dq_PI_R.esim.json",
    url: "/examples/dc_ac/Inverter_3ph_dq_PI_R.esim.json",
    category: "DC-AC",
    summary: "Closed-loop synchronous dq0-frame PI voltage regulation",
  },
  {
    title: "3-Phase FOC PMSM Drive",
    fileName: "Inverter_3ph_FOC_PMSM.esim.json",
    url: "/examples/dc_ac/Inverter_3ph_FOC_PMSM.esim.json",
    category: "DC-AC",
    summary: "Field-Oriented Control (FOC) speed & torque PMSM drive",
  },
  {
    title: "3-Phase V/f Induction Motor",
    fileName: "Inverter_3ph_Vf_InductionMotor.esim.json",
    url: "/examples/dc_ac/Inverter_3ph_Vf_InductionMotor.esim.json",
    category: "DC-AC",
    summary: "Scalar V/f variable-frequency induction motor drive",
  },
];

interface HomePageProps {
  recentFiles: RecentFileEntry[];
  onNewBlank: () => void;
  onOpenFile: () => void;
  onOpenExample: (item: ExampleCardItem) => void;
  onOpenRecent: (entry: RecentFileEntry) => void;
}

function formatOpenedAt(ts: number): string {
  try {
    const d = new Date(ts);
    if (Number.isNaN(d.getTime())) return "";
    return d.toLocaleString(undefined, {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return "";
  }
}

export const HomePage: React.FC<HomePageProps> = ({
  recentFiles,
  onNewBlank,
  onOpenFile,
  onOpenExample,
  onOpenRecent,
}) => {
  const [cat, setCat] = useState<"DC-DC" | "AC-DC" | "DC-AC">("DC-DC");
  const filtered = EXAMPLE_CATALOG.filter((e) => e.category === cat);
  const visibleRecent = recentFiles.slice(0, 10);

  return (
    <div id="homepage" className="hp-root">
      <div className="hp-container">
        {/* Section 1: Start */}
        <section className="hp-panel" aria-label="Start">
          <div className="hp-panel-bar">
            <span>Start</span>
            <span className="hp-panel-bar-meta">OpenESIM v2.0.0</span>
          </div>
          <div className="hp-start-body">
            <div className="hp-brand-row">
              <img src="/openesim-logo.png" alt="OpenESIM" className="hp-logo" />
              <div>
                <h1 className="hp-title">
                  OpenESIM <span className="hp-ver">v2.0.0</span>
                </h1>
                <p className="hp-sub">
                  Open-Source Power Electronics, Control &amp; Motor Drive Simulator
                </p>
              </div>
            </div>
            <div className="hp-actions">
              <button type="button" className="hp-btn-primary" onClick={onNewBlank}>
                New Schematic
              </button>
              <button type="button" className="hp-btn-secondary" onClick={onOpenFile}>
                Open File (.esim.json / .esim.res)
              </button>
            </div>
          </div>
        </section>

        {/* Section 2: Recent Files List (up to 10 files) */}
        <section className="hp-panel" aria-label="Recent Files">
          <div className="hp-panel-bar">
            <span>Recent Files</span>
            <span className="hp-panel-bar-meta">{visibleRecent.length} / 10</span>
          </div>
          {visibleRecent.length === 0 ? (
            <div className="hp-recent-empty">
              No recent files yet. Create a new schematic, open a local file, or select an example circuit below.
            </div>
          ) : (
            <div className="hp-recent-list" role="list">
              <div className="hp-recent-head-row" aria-hidden="true">
                <span>File Name</span>
                <span>Location</span>
                <span style={{ textAlign: "right" }}>Last Opened</span>
              </div>
              {visibleRecent.map((item, idx) => (
                <button
                  key={`${item.name}-${item.path || item.url || idx}`}
                  type="button"
                  role="listitem"
                  className="hp-recent-row"
                  onClick={() => onOpenRecent(item)}
                  title={item.path || item.url || item.name}
                >
                  <span className="hp-recent-name">{item.name}</span>
                  <span className="hp-recent-path">
                    {item.path || (item.url ? item.url : "Local / Workspace")}
                  </span>
                  <span className="hp-recent-time">{formatOpenedAt(item.openedAt)}</span>
                </button>
              ))}
            </div>
          )}
        </section>

        {/* Section 3: Example Circuits */}
        <section className="hp-panel" aria-label="Example Circuits">
          <div className="hp-panel-bar">
            <span>Example Circuits</span>
            <span className="hp-panel-bar-meta">{EXAMPLE_CATALOG.length} Circuits</span>
          </div>
          <div className="hp-cat-bar" role="tablist">
            {(["DC-DC", "AC-DC", "DC-AC"] as const).map((c) => (
              <button
                key={c}
                type="button"
                role="tab"
                aria-selected={cat === c}
                className={`hp-cat-tab ${cat === c ? "active" : ""}`}
                onClick={() => setCat(c)}
              >
                {c === "DC-DC"
                  ? "DC-DC Converter"
                  : c === "AC-DC"
                  ? "AC-DC Rectifier"
                  : "DC-AC Inverter"}
              </button>
            ))}
          </div>
          <div className="hp-example-grid">
            {filtered.map((ex) => (
              <button
                key={ex.fileName}
                type="button"
                className="hp-example-card"
                onClick={() => onOpenExample(ex)}
              >
                <div className="hp-example-top">
                  <span className="hp-example-badge">{ex.category}</span>
                  <span className="hp-example-file">{ex.fileName}</span>
                </div>
                <div className="hp-example-title">{ex.title}</div>
                <div className="hp-example-desc">{ex.summary}</div>
              </button>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
};
