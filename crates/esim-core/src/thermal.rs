//! Thermal & Switching/Conduction Loss Analysis Engine (Phase 5).
//!
//! Computes per-device `P_cond`, `P_sw`, `P_total`, `T_j`, `over_temp`, and overall
//! converter efficiency (`p_in_w`, `p_out_w`, `efficiency_pct`) from a completed `SimulationResult`.

use crate::library::load_library_part;
use crate::schema::CircuitFile;
use crate::solver::SimulationResult;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Datasheet thermal & switching-energy parameters stored in `library/*.json` (`thermal` object).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThermalParams {
    #[serde(default)]
    pub e_on_mj: f64,
    #[serde(default)]
    pub e_off_mj: f64,
    #[serde(default = "default_v_ref")]
    pub v_ref: f64,
    #[serde(default = "default_i_ref")]
    pub i_ref: f64,
    #[serde(default = "default_r_th_jc")]
    pub r_th_jc: f64,
    #[serde(default = "default_r_th_ca")]
    pub r_th_ca: f64,
    #[serde(default = "default_t_amb")]
    pub t_amb: f64,
    #[serde(default = "default_t_j_max")]
    pub t_j_max: f64,
}

fn default_v_ref() -> f64 {
    100.0
}
fn default_i_ref() -> f64 {
    10.0
}
fn default_r_th_jc() -> f64 {
    1.5
}
fn default_r_th_ca() -> f64 {
    10.0
}
fn default_t_amb() -> f64 {
    25.0
}
fn default_t_j_max() -> f64 {
    150.0
}

impl Default for ThermalParams {
    fn default() -> Self {
        Self {
            e_on_mj: 0.05,
            e_off_mj: 0.05,
            v_ref: default_v_ref(),
            i_ref: default_i_ref(),
            r_th_jc: default_r_th_jc(),
            r_th_ca: default_r_th_ca(),
            t_amb: default_t_amb(),
            t_j_max: default_t_j_max(),
        }
    }
}

/// Exact Phase 5 Data Contract (`task_phase_5.md` §2.1) for a single switching/diode device.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceThermalReport {
    pub id: String,
    pub comp_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    pub p_cond_w: f64,
    pub p_sw_w: f64,
    pub p_total_w: f64,
    pub t_ambient_c: f64,
    pub t_junction_c: f64,
    pub t_j_max_c: f64,
    pub over_temp: bool,
}

/// Exact Phase 5 Data Contract (`task_phase_5.md` §2.1) for overall circuit thermal & efficiency report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThermalSummary {
    pub total_loss_w: f64,
    pub p_in_w: f64,
    pub p_out_w: f64,
    pub efficiency_pct: f64,
    pub devices: Vec<DeviceThermalReport>,
}

fn is_ground(name: &str) -> bool {
    name.eq_ignore_ascii_case("gnd") || name == "0"
}

fn node_voltage_at(result: &SimulationResult, node: &str, idx: usize) -> f64 {
    if is_ground(node) {
        0.0
    } else {
        result
            .signals
            .get(node)
            .and_then(|v| v.get(idx))
            .copied()
            .unwrap_or(0.0) as f64
    }
}

/// Analyze conduction loss, switching loss, junction temperature, and system efficiency
/// over the steady-state window (second half of `result.time`).
pub fn analyze_thermal(
    circuit: &CircuitFile,
    result: &SimulationResult,
    library_dir: Option<&Path>,
) -> ThermalSummary {
    let n = result.time.len();
    if n < 2 {
        return ThermalSummary {
            total_loss_w: 0.0,
            p_in_w: 0.0,
            p_out_w: 0.0,
            efficiency_pct: 0.0,
            devices: Vec::new(),
        };
    }

    let t_first = result.time[0];
    let t_last = result.time[n - 1];
    let t_start = t_first + 0.5 * (t_last - t_first);
    let i_start = result.time.partition_point(|&t| t < t_start).min(n - 2);
    let i_end = n - 1;
    let total_dt = (result.time[i_end] - result.time[i_start]).max(1e-12);

    // 1. Compute average input power P_in from voltage sources
    let mut p_in_w = 0.0_f64;
    for comp in &circuit.electrical {
        if matches!(
            comp.comp_type.as_str(),
            "DCSource"
                | "ACSource"
                | "ACVoltageSource"
                | "PulseVoltageSource"
                | "SquareVoltageSource"
                | "SawtoothVoltageSource"
                | "MultiStepVoltageSource"
                | "VoltageNoiseSource"
        ) && comp.nodes.len() >= 2
        {
            let i_key = format!("{}.i", comp.id);
            if let Some(i_vec) = result.signals.get(&i_key) {
                let mut energy = 0.0_f64;
                for k in i_start..i_end {
                    let dt = result.time[k + 1] - result.time[k];
                    if dt <= 0.0 {
                        continue;
                    }
                    let v0 = node_voltage_at(result, &comp.nodes[0], k)
                        - node_voltage_at(result, &comp.nodes[1], k);
                    let v1 = node_voltage_at(result, &comp.nodes[0], k + 1)
                        - node_voltage_at(result, &comp.nodes[1], k + 1);
                    let p0 = v0 * (i_vec.get(k).copied().unwrap_or(0.0) as f64);
                    let p1 = v1 * (i_vec.get(k + 1).copied().unwrap_or(0.0) as f64);
                    energy += 0.5 * (p0 + p1) * dt;
                }
                let p_avg = energy / total_dt;
                if p_avg > 0.0 {
                    p_in_w += p_avg;
                }
            }
        }
    }

    // Collect PWM block frequencies as fallback for closed-loop switches
    let default_pwm_freq: f64 = circuit
        .controls
        .iter()
        .filter(|c| matches!(c.block_type.as_str(), "PWM" | "Carrier" | "PWMBlock"))
        .filter_map(|c| c.param_f64(&["freq", "Freq", "f_sw"]))
        .fold(0.0_f64, f64::max);

    // 2. Analyze every semiconductor switch / diode in the original (unstripped) circuit
    let mut devices = Vec::new();
    let mut total_loss_w = 0.0_f64;

    for comp in &circuit.electrical {
        let is_switch = matches!(comp.comp_type.as_str(), "MOSFET" | "IGBT" | "IdealSwitch");
        let is_diode = comp.comp_type == "IdealDiode";
        let is_l2_inductor = comp.comp_type == "Inductor"
            && comp.param_f64(&["model_level"]).unwrap_or(1.0) >= 1.5
            && (comp.param_f64(&["dcr"]).unwrap_or(0.0) > 0.0
                || comp.param_f64(&["core_loss_k"]).unwrap_or(0.0) > 0.0);
        if !is_switch && !is_diode && !is_l2_inductor {
            continue;
        }
        let i_key = format!("{}.i", comp.id);
        let Some(i_vec) = result.signals.get(&i_key) else {
            continue;
        };

        if is_l2_inductor {
            let dcr = comp.param_f64(&["dcr"]).unwrap_or(0.0).max(0.0);
            let core_k = comp.param_f64(&["core_loss_k"]).unwrap_or(0.0).max(0.0);
            let mut cond_e = 0.0_f64;
            let mut core_e = 0.0_f64;
            for k in i_start..i_end {
                let dt = result.time[k + 1] - result.time[k];
                if dt <= 0.0 {
                    continue;
                }
                let i0 = i_vec.get(k).copied().unwrap_or(0.0) as f64;
                let i1 = i_vec.get(k + 1).copied().unwrap_or(0.0) as f64;
                cond_e += 0.5 * (i0 * i0 + i1 * i1) * dcr * dt;
                let di_dt = (i1 - i0) / dt;
                core_e += core_k * di_dt * di_dt * 1e-6 * dt;
            }
            let p_cond_w = cond_e / total_dt;
            let p_sw_w = core_e / total_dt;
            let p_total_w = p_cond_w + p_sw_w;
            let t_amb = comp.param_f64(&["t_amb"]).unwrap_or(25.0);
            let r_th = comp.param_f64(&["r_th"]).unwrap_or(20.0);
            let t_j_max = comp.param_f64(&["t_j_max"]).unwrap_or(130.0);
            let t_j = t_amb + p_total_w * r_th;
            total_loss_w += p_total_w;
            devices.push(DeviceThermalReport {
                id: comp.id.clone(),
                comp_type: comp.comp_type.clone(),
                part_id: None,
                p_cond_w,
                p_sw_w,
                p_total_w,
                t_ambient_c: t_amb,
                t_junction_c: t_j,
                t_j_max_c: t_j_max,
                over_temp: t_j > t_j_max,
            });
            continue;
        }

        let part_id = comp
            .param_str(&["part_id", "partId", "PartId"])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        // Load thermal parameters from library part if referenced, then apply per-component overrides
        let mut tp = if let (Some(pid), Some(dir)) = (part_id.as_deref(), library_dir) {
            load_library_part(dir, pid)
                .ok()
                .and_then(|p| p.thermal)
                .unwrap_or_else(|| default_thermal_for_type(&comp.comp_type))
        } else {
            default_thermal_for_type(&comp.comp_type)
        };

        if let Some(v) = comp.param_f64(&["e_on_mj", "E_on_mJ"]) {
            tp.e_on_mj = v.max(0.0);
        }
        if let Some(v) = comp.param_f64(&["e_off_mj", "E_off_mJ"]) {
            tp.e_off_mj = v.max(0.0);
        }
        if let Some(v) = comp.param_f64(&["v_ref", "V_ref"]) {
            if v > 1e-6 {
                tp.v_ref = v;
            }
        }
        if let Some(v) = comp.param_f64(&["i_ref", "I_ref"]) {
            if v > 1e-6 {
                tp.i_ref = v;
            }
        }
        if let Some(v) = comp.param_f64(&["r_th_jc", "R_th_jc"]) {
            tp.r_th_jc = v.max(0.0);
        }
        if let Some(v) = comp.param_f64(&["r_th_ca", "R_th_ca"]) {
            tp.r_th_ca = v.max(0.0);
        }
        if let Some(v) = comp.param_f64(&["t_amb", "T_amb"]) {
            tp.t_amb = v;
        }
        if let Some(v) = comp.param_f64(&["t_j_max", "T_j_max"]) {
            tp.t_j_max = v;
        }

        let r_on = comp
            .param_f64(&["r_on", "Ron", "ron"])
            .unwrap_or(1e-3)
            .max(0.0);
        let v_f = if is_diode {
            comp.param_f64(&["v_f", "Vf", "vf"]).unwrap_or(0.0).max(0.0)
        } else {
            comp.param_f64(&["v_ce_sat", "v_f"]).unwrap_or(0.0).max(0.0)
        };

        // Time-weighted trapezoidal conduction loss + switching edge detection
        let mut cond_energy = 0.0_f64;
        let mut max_v_block = 0.0_f64;
        let mut on_i_sq_area = 0.0_f64;
        let mut on_dt_sum = 0.0_f64;
        let mut transitions: usize = 0;
        let mut prev_conducting = false;
        let i_thresh = 1e-2_f64;

        for k in i_start..i_end {
            let dt = result.time[k + 1] - result.time[k];
            if dt <= 0.0 {
                continue;
            }
            let i0 = (i_vec.get(k).copied().unwrap_or(0.0) as f64).abs();
            let i1 = (i_vec.get(k + 1).copied().unwrap_or(0.0) as f64).abs();

            let p0 = i0 * i0 * r_on + i0 * v_f;
            let p1 = i1 * i1 * r_on + i1 * v_f;
            cond_energy += 0.5 * (p0 + p1) * dt;

            if comp.nodes.len() >= 2 {
                let v_dev = (node_voltage_at(result, &comp.nodes[0], k)
                    - node_voltage_at(result, &comp.nodes[1], k))
                .abs();
                if v_dev > max_v_block {
                    max_v_block = v_dev;
                }
            }

            let conducting = i0 > i_thresh;
            if conducting {
                on_i_sq_area += i0 * i0 * dt;
                on_dt_sum += dt;
            }
            if k > i_start && conducting != prev_conducting {
                transitions += 1;
            }
            prev_conducting = conducting;
        }

        let p_cond_w = cond_energy / total_dt;
        let i_on_rms = if on_dt_sum > 1e-15 {
            (on_i_sq_area / on_dt_sum).sqrt()
        } else {
            0.0
        };

        // Effective switching frequency (Hz)
        let f_sw_measured = (transitions as f64) / (2.0 * total_dt);
        let f_sw = if f_sw_measured > 1.0 {
            f_sw_measured
        } else if is_switch {
            comp.param_f64(&["freq", "Freq"])
                .filter(|&f| f > 0.0)
                .unwrap_or(default_pwm_freq)
        } else {
            0.0
        };

        let e_sw_j = (tp.e_on_mj + tp.e_off_mj) * 1e-3;
        let p_sw_w = if f_sw > 0.0 && e_sw_j > 0.0 && max_v_block > 1e-6 && i_on_rms > 1e-6 {
            f_sw * e_sw_j * (max_v_block / tp.v_ref.max(1e-6)) * (i_on_rms / tp.i_ref.max(1e-6))
        } else {
            0.0
        };

        let p_total_w = p_cond_w + p_sw_w;
        let t_junction_c = tp.t_amb + p_total_w * (tp.r_th_jc + tp.r_th_ca);
        let over_temp = t_junction_c > tp.t_j_max;

        total_loss_w += p_total_w;
        devices.push(DeviceThermalReport {
            id: comp.id.clone(),
            comp_type: comp.comp_type.clone(),
            part_id,
            p_cond_w,
            p_sw_w,
            p_total_w,
            t_ambient_c: tp.t_amb,
            t_junction_c,
            t_j_max_c: tp.t_j_max,
            over_temp,
        });
    }

    let p_out_w = (p_in_w - total_loss_w).max(0.0);
    let efficiency_pct = if p_in_w > 1e-9 {
        (p_out_w / p_in_w * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    ThermalSummary {
        total_loss_w,
        p_in_w,
        p_out_w,
        efficiency_pct,
        devices,
    }
}

fn default_thermal_for_type(comp_type: &str) -> ThermalParams {
    match comp_type {
        "IdealDiode" => ThermalParams {
            e_on_mj: 0.0,
            e_off_mj: 0.02,
            v_ref: 100.0,
            i_ref: 10.0,
            r_th_jc: 2.0,
            r_th_ca: 12.0,
            t_amb: 25.0,
            t_j_max: 150.0,
        },
        _ => ThermalParams::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{ElectricalComponent, Layout, ParamValue, SimulationConfig};
    use crate::solver::run_simulation;
    use std::collections::BTreeMap;

    fn make_thermal_buck(part_id: &str, r_on: f64) -> CircuitFile {
        CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 1e-6,
                t_stop: 0.015,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(48.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "S1".into(),
                    comp_type: "MOSFET".into(),
                    nodes: vec!["vin".into(), "sw".into()],
                    gate: Some("pwm".into()),
                    params: [
                        ("part_id".into(), ParamValue::from(part_id)),
                        ("r_on".into(), ParamValue::from(r_on)),
                        ("r_off".into(), ParamValue::from(1e6)),
                        ("freq".into(), ParamValue::from(50_000.0)),
                        ("duty".into(), ParamValue::from(0.5)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "D1".into(),
                    comp_type: "IdealDiode".into(),
                    nodes: vec!["gnd".into(), "sw".into()],
                    gate: None,
                    params: [
                        ("part_id".into(), ParamValue::from("MUR1560")),
                        ("v_f".into(), ParamValue::from(0.7)),
                        ("r_on".into(), ParamValue::from(0.02)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "L1".into(),
                    comp_type: "Inductor".into(),
                    nodes: vec!["sw".into(), "vout".into()],
                    gate: None,
                    params: [("l".into(), ParamValue::from(220e-6))]
                        .into_iter()
                        .collect(),
                },
                ElectricalComponent {
                    id: "C1".into(),
                    comp_type: "Capacitor".into(),
                    nodes: vec!["vout".into(), "gnd".into()],
                    gate: None,
                    params: [("c".into(), ParamValue::from(470e-6))]
                        .into_iter()
                        .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vout".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(6.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(),
                    comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()],
                    gate: None,
                    params: BTreeMap::new(),
                },
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(vout)".into()],
        }
    }

    #[test]
    fn test_thermal_irf540n_vs_sic_mosfet_in_buck() {
        let lib_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("library");

        let c_si = make_thermal_buck("IRF540N", 0.044);
        let sim_si = run_simulation(&c_si).unwrap();
        let th_si = analyze_thermal(&c_si, &sim_si, Some(&lib_dir));

        let c_sic = make_thermal_buck("SiC_C3M0065090D", 0.065);
        let sim_sic = run_simulation(&c_sic).unwrap();
        let th_sic = analyze_thermal(&c_sic, &sim_sic, Some(&lib_dir));

        let s1_si = th_si.devices.iter().find(|d| d.id == "S1").unwrap();
        let s1_sic = th_sic.devices.iter().find(|d| d.id == "S1").unwrap();

        assert!(
            s1_sic.p_total_w < s1_si.p_total_w,
            "Expected SiC P_total ({:.3}W) < IRF540N ({:.3}W)",
            s1_sic.p_total_w,
            s1_si.p_total_w
        );
        assert!(
            s1_sic.t_junction_c < s1_si.t_junction_c,
            "Expected SiC T_j ({:.2}C) < IRF540N ({:.2}C)",
            s1_sic.t_junction_c,
            s1_si.t_junction_c
        );
        assert!(
            th_sic.efficiency_pct > th_si.efficiency_pct,
            "Expected SiC efficiency ({:.2}%) > IRF540N ({:.2}%)",
            th_sic.efficiency_pct,
            th_si.efficiency_pct
        );
    }
}
