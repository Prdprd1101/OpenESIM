import React from "react";
import type { ThermalSummary } from "../bridge/engine_client";

interface ThermalPanelProps {
  summary: ThermalSummary | null;
}

function fmtW(val: number): string {
  if (!Number.isFinite(val)) return "0.00";
  if (Math.abs(val) >= 100) return val.toFixed(1);
  if (Math.abs(val) >= 1) return val.toFixed(2);
  return val.toFixed(3);
}

function fmtC(val: number): string {
  return Number.isFinite(val) ? val.toFixed(1) : "25.0";
}

export const ThermalPanel: React.FC<ThermalPanelProps> = ({ summary }) => {
  if (!summary) {
    return (
      <div className="thermal-panel">
        <div className="thermal-empty">
          Run simulation (<strong>F8</strong>) to analyze Conduction/Switching Losses, Junction Temperature (T_j), and Efficiency (η%).
        </div>
      </div>
    );
  }

  const overTempDevices = summary.devices.filter((d) => d.overTemp);

  return (
    <div className="thermal-panel" id="thermal-panel">
      <div className="thermal-kpis">
        <div className="thermal-kpi-card">
          <div className="thermal-kpi-label">Efficiency (η)</div>
          <div className="thermal-kpi-val accent">{summary.efficiencyPct.toFixed(2)}%</div>
        </div>
        <div className="thermal-kpi-card">
          <div className="thermal-kpi-label">Total Loss</div>
          <div className="thermal-kpi-val">{fmtW(summary.totalLossW)} W</div>
        </div>
        <div className="thermal-kpi-card">
          <div className="thermal-kpi-label">P_in / P_out</div>
          <div className="thermal-kpi-val small">
            {fmtW(summary.pInW)} / {fmtW(summary.pOutW)} W
          </div>
        </div>
      </div>

      {overTempDevices.length > 0 && (
        <div className="thermal-alert" role="alert">
          OVER TEMP (&gt; T_j,max): {overTempDevices.map((d) => `${d.id} (${fmtC(d.tJunctionC)}°C / ${fmtC(d.tJMaxC)}°C)`).join(", ")}
        </div>
      )}

      <div className="thermal-table-wrap">
        <table className="thermal-table">
          <thead>
            <tr>
              <th>Device</th>
              <th>Part ID</th>
              <th>P_cond (W)</th>
              <th>P_sw (W)</th>
              <th>P_tot (W)</th>
              <th>T_j (°C)</th>
            </tr>
          </thead>
          <tbody>
            {summary.devices.length === 0 ? (
              <tr>
                <td colSpan={6} style={{ textAlign: "center", padding: "10px" }}>
                  No semiconductor devices found in active circuit.
                </td>
              </tr>
            ) : (
              summary.devices.map((dev) => (
                <tr key={dev.id} className={dev.overTemp ? "over-temp" : undefined}>
                  <td className="mono bold" title={dev.compType}>
                    {dev.id}
                  </td>
                  <td className="mono muted">{dev.partId || dev.compType}</td>
                  <td className="mono num">{fmtW(dev.pCondW)}</td>
                  <td className="mono num">{fmtW(dev.pSwW)}</td>
                  <td className="mono num bold">{fmtW(dev.pTotalW)}</td>
                  <td className="mono num">
                    {fmtC(dev.tJunctionC)}
                    {dev.overTemp && (
                      <span className="over-temp-tag" title={`Limit: ${fmtC(dev.tJMaxC)}°C`}>
                        {" "}OVER TEMP
                      </span>
                    )}
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
};
