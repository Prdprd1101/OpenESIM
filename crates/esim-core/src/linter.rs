use crate::controls::{strip_signal_sign, ControlGraph, ControlGraphError};
#[cfg(not(target_arch = "wasm32"))]
use crate::mcu::parse_pin_name;
use crate::schema::{is_diff_voltage_probe_type, CircuitFile, ElectricalComponent};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

const MIN_ABSOLUTE_DT: f64 = 1e-9; // 1 ns
const MAX_STEP_COUNT: f64 = 2_000_000.0; // 2 million steps

/// Exact Data Contract matching `apps/esim-ui/src/bridge/engine_client.ts` (`LintDiagnostic`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LintDiagnostic {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub target_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LintResult {
    pub valid: bool,
    pub diagnostics: Vec<LintDiagnostic>,
}

pub fn lint_circuit_result(circuit: &CircuitFile) -> LintResult {
    lint_circuit_result_with_base_dir(circuit, None)
}

pub fn lint_circuit_result_with_base_dir(
    circuit: &CircuitFile,
    base_dir: Option<&Path>,
) -> LintResult {
    let diagnostics = lint_circuit_with_base_dir(circuit, base_dir);
    let valid = !diagnostics.iter().any(|d| d.severity == "error");
    LintResult { valid, diagnostics }
}

fn is_ground_node(name: &str) -> bool {
    name.eq_ignore_ascii_case("gnd") || name == "0"
}

pub fn lint_circuit(circuit: &CircuitFile) -> Vec<LintDiagnostic> {
    lint_circuit_with_base_dir(circuit, None)
}

pub fn lint_circuit_with_base_dir(
    circuit: &CircuitFile,
    base_dir: Option<&Path>,
) -> Vec<LintDiagnostic> {
    let canonical = circuit.canonicalize_for_simulation();
    let mut diagnostics = Vec::new();

    let dt = canonical.simulation.dt_max;
    let t_stop = canonical.simulation.t_stop;

    // 1. Simulation parameter validation & Time-Step Safety Guards
    let dt_valid = dt.is_finite() && dt > 0.0;
    let t_stop_valid = t_stop.is_finite() && t_stop > 0.0;

    if !dt_valid {
        diagnostics.push(LintDiagnostic {
            code: "INVALID_PARAM".to_string(),
            severity: "error".to_string(),
            message: format!("Invalid simulation.dt_max ({}): must be > 0.", dt),
            target_type: "global".to_string(),
            target_id: None,
            node: None,
            line: None,
        });
    }
    if !t_stop_valid {
        diagnostics.push(LintDiagnostic {
            code: "INVALID_PARAM".to_string(),
            severity: "error".to_string(),
            message: format!("Invalid simulation.t_stop ({}): must be > 0.", t_stop),
            target_type: "global".to_string(),
            target_id: None,
            node: None,
            line: None,
        });
    }
    if dt_valid && t_stop_valid && dt > t_stop {
        diagnostics.push(LintDiagnostic {
            code: "INVALID_PARAM".to_string(),
            severity: "error".to_string(),
            message: format!(
                "simulation.dt_max ({}) exceeds simulation.t_stop ({}).",
                dt, t_stop
            ),
            target_type: "global".to_string(),
            target_id: None,
            node: None,
            line: None,
        });
    }

    // Time-Step Guard 1: Absolute minimum step (1 ns)
    if dt_valid && dt < MIN_ABSOLUTE_DT {
        diagnostics.push(LintDiagnostic {
            code: "TIMESTEP_TOO_FINE".to_string(),
            severity: "error".to_string(),
            message: format!(
                "Time step dt_max ({:.3e} s) is below the absolute minimum (1 ns).",
                dt
            ),
            target_type: "global".to_string(),
            target_id: None,
            node: None,
            line: None,
        });
    }

    // Time-Step Guard 2: Max step count (2,000,000 steps)
    if dt_valid && t_stop_valid && (t_stop / dt) > MAX_STEP_COUNT {
        let min_dt = t_stop / MAX_STEP_COUNT;
        diagnostics.push(LintDiagnostic {
            code: "TOO_MANY_STEPS".to_string(),
            severity: "error".to_string(),
            message: format!(
                "Simulation requires {:.0} steps (limit: 2,000,000). Increase dt_max to at least {:.3e} s or reduce t_stop.",
                t_stop / dt,
                min_dt
            ),
            target_type: "global".to_string(),
            target_id: None,
            node: None,
            line: None,
        });
    }

    // 2. Ground check (NO_GROUND)
    let has_ground = canonical.electrical.iter().any(|c| {
        c.comp_type == "Ground" || c.nodes.iter().any(|n| is_ground_node(n))
    });
    if !has_ground {
        diagnostics.push(LintDiagnostic {
            code: "NO_GROUND".to_string(),
            severity: "error".to_string(),
            message: "Circuit has no Ground (gnd) reference node.".to_string(),
            target_type: "global".to_string(),
            target_id: None,
            node: None,
            line: None,
        });
    }

    // 2.9 Raw non-numeric / empty parameter validation (before canonicalization drops/defaults them)
    let mut raw_bad_params: HashSet<(String, String)> = HashSet::new();
    for comp in &circuit.electrical {
        let numeric_keys = numeric_param_keys_for_electrical(&comp.comp_type);
        for (k, val) in &comp.params {
            if numeric_keys.contains(&k.as_str()) {
                let is_valid = matches!(val.as_f64(), Some(v) if v.is_finite());
                if !is_valid {
                    raw_bad_params.insert((comp.id.clone(), k.to_ascii_lowercase()));
                    let shown = match val {
                        crate::schema::ParamValue::Text(s) => format!("\"{}\"", s),
                        crate::schema::ParamValue::Number(v) => v.to_string(),
                    };
                    diagnostics.push(LintDiagnostic {
                        code: "INVALID_PARAM".to_string(),
                        severity: "error".to_string(),
                        message: format!(
                            "{} '{}' has invalid non-numeric or empty parameter '{}' = {}.",
                            comp.comp_type, comp.id, k, shown
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(comp.id.clone()),
                        node: None,
                        line: None,
                    });
                }
            }
        }
    }

    // Collect driven gate signal names from controls, MCU pins, and PWMGate blocks
    let mut driven_gate_signals: HashSet<String> = HashSet::new();
    for ctrl in &canonical.controls {
        if !ctrl.out.trim().is_empty() {
            driven_gate_signals.insert(ctrl.out.trim().to_string());
        }
        match ctrl.block_type.as_str() {
            "PLL" => {
                driven_gate_signals.insert(format!("{}.freq_hz", ctrl.id));
                driven_gate_signals.insert(format!("{}.vd", ctrl.id));
                driven_gate_signals.insert(format!("{}.vq", ctrl.id));
            }
            "ClarkePark" => {
                driven_gate_signals.insert(format!("{}.d", ctrl.id));
                driven_gate_signals.insert(format!("{}.q", ctrl.id));
                driven_gate_signals.insert(format!("{}.zero", ctrl.id));
                if let Some(q_alias) = ctrl.param_str(&["out_q", "q_out"]) {
                    driven_gate_signals.insert(q_alias.trim().to_string());
                }
            }
            "InvPark" => {
                driven_gate_signals.insert(format!("{}.a", ctrl.id));
                driven_gate_signals.insert(format!("{}.b", ctrl.id));
                driven_gate_signals.insert(format!("{}.c", ctrl.id));
                if let Some(b_alias) = ctrl.param_str(&["out_b", "b_out"]) {
                    driven_gate_signals.insert(b_alias.trim().to_string());
                }
                if let Some(c_alias) = ctrl.param_str(&["out_c", "c_out"]) {
                    driven_gate_signals.insert(c_alias.trim().to_string());
                }
            }
            "Encoder" => {
                driven_gate_signals.insert(format!("{}.b", ctrl.id));
                driven_gate_signals.insert(format!("{}.z", ctrl.id));
                if let Some(b_alias) = ctrl.param_str(&["out_b", "b_out"]) {
                    driven_gate_signals.insert(b_alias.trim().to_string());
                }
                if let Some(z_alias) = ctrl.param_str(&["out_z", "z_out"]) {
                    driven_gate_signals.insert(z_alias.trim().to_string());
                }
            }
            _ => {}
        }
    }
    for mcu in &canonical.mcu {
        for sig in mcu.pins.values() {
            if !sig.trim().is_empty() {
                driven_gate_signals.insert(sig.trim().to_string());
            }
        }
    }
    for comp in &circuit.electrical {
        if comp.comp_type == "PWMGate" {
            driven_gate_signals.insert(comp.id.clone());
            if let Some(gate_node) = comp.nodes.last().or_else(|| comp.nodes.first()) {
                if !gate_node.trim().is_empty() {
                    driven_gate_signals.insert(gate_node.trim().to_string());
                }
            }
        }
    }

    // 3. Per-component parameter checks + node pin counting + voltage-source loop + f_sw_max
    let mut node_pins: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut voltage_sources: Vec<(&str, &str, &str)> = Vec::new();
    let mut f_sw_max: f64 = 0.0;
    let mut shaft_nodes: HashSet<String> = HashSet::new();

    for comp in &canonical.electrical {
        // Mechanical components & optional motor shaft pins live in the mechanical domain,
        // NOT in the electrical MNA node_pins graph (so they never trigger electrical FLOATING_NODE).
        match comp.comp_type.as_str() {
            "MechanicalLoad" => {
                if let Some(s) = comp.nodes.first().map(|n| n.trim()).filter(|n| !n.is_empty()) {
                    shaft_nodes.insert(s.to_string());
                }
                continue;
            }
            "Inertia" | "Gearbox" => {
                for n in &comp.nodes {
                    let nt = n.trim();
                    if !nt.is_empty() {
                        shaft_nodes.insert(nt.to_string());
                    }
                }
                continue;
            }
            "DCMotor" => {
                for n in comp.nodes.iter().take(2) {
                    if !is_ground_node(n) {
                        node_pins.entry(n.clone()).or_default().push(comp.id.clone());
                    }
                }
                if let Some(s) = comp.nodes.get(2).map(|n| n.trim()).filter(|n| !n.is_empty()) {
                    shaft_nodes.insert(s.to_string());
                }
            }
            "PMSM" | "InductionMotor" | "BLDC" => {
                for n in comp.nodes.iter().take(3) {
                    if !is_ground_node(n) {
                        node_pins.entry(n.clone()).or_default().push(comp.id.clone());
                    }
                }
                if let Some(s) = comp.nodes.get(3).map(|n| n.trim()).filter(|n| !n.is_empty()) {
                    shaft_nodes.insert(s.to_string());
                }
            }
            _ => {
                for n in &comp.nodes {
                    if !is_ground_node(n) {
                        node_pins.entry(n.clone()).or_default().push(comp.id.clone());
                    }
                }
            }
        }

        match comp.comp_type.as_str() {
            "Resistor" => {
                if !raw_bad_params.contains(&(comp.id.clone(), "r".to_string())) {
                    check_positive_param(&mut diagnostics, comp, &["r", "R"]);
                }
            }
            "Inductor" => {
                if !raw_bad_params.contains(&(comp.id.clone(), "l".to_string())) {
                    check_positive_param(&mut diagnostics, comp, &["l", "L"]);
                }
            }
            "Capacitor" => {
                if !raw_bad_params.contains(&(comp.id.clone(), "c".to_string())) {
                    check_positive_param(&mut diagnostics, comp, &["c", "C"]);
                }
            }
            "DCSource" => {
                if !raw_bad_params.contains(&(comp.id.clone(), "v".to_string())) {
                    match comp.param_f64(&["v", "V"]) {
                        Some(v) if v.is_finite() => {}
                        _ => diagnostics.push(LintDiagnostic {
                            code: "INVALID_PARAM".to_string(),
                            severity: "error".to_string(),
                            message: format!(
                                "DCSource '{}' is missing a finite 'v' parameter.",
                                comp.id
                            ),
                            target_type: "component".to_string(),
                            target_id: Some(comp.id.clone()),
                            node: None,
                            line: None,
                        }),
                    }
                }
                if comp.nodes.len() >= 2 {
                    voltage_sources.push((
                        comp.id.as_str(),
                        comp.nodes[0].as_str(),
                        comp.nodes[1].as_str(),
                    ));
                }
            }
            "ACSource" => {
                if let Some(freq) = comp.param_f64(&["freq", "Freq", "f"]) {
                    if !freq.is_finite() || freq < 0.0 {
                        diagnostics.push(LintDiagnostic {
                            code: "INVALID_PARAM".to_string(),
                            severity: "error".to_string(),
                            message: format!(
                                "ACSource '{}' has invalid freq ({}): must be >= 0.",
                                comp.id, freq
                            ),
                            target_type: "component".to_string(),
                            target_id: Some(comp.id.clone()),
                            node: None,
                            line: None,
                        });
                    }
                }
                if comp.nodes.len() >= 2 {
                    voltage_sources.push((
                        comp.id.as_str(),
                        comp.nodes[0].as_str(),
                        comp.nodes[1].as_str(),
                    ));
                }
            }
            "SawtoothVoltageSource" | "MultiStepVoltageSource" | "VoltageNoiseSource" => {
                if comp.nodes.len() >= 2 {
                    voltage_sources.push((
                        comp.id.as_str(),
                        comp.nodes[0].as_str(),
                        comp.nodes[1].as_str(),
                    ));
                }
            }
            "IsolatedGround" => {
                // IsolatedGround anchors its own ground domain to main "0" via 1 GOhm bleed;
                // push an extra pin count so a single-device isolated ground net is not flagged floating.
                if let Some(n) = comp.nodes.first() {
                    if !is_ground_node(n) {
                        node_pins.entry(n.clone()).or_default().push(comp.id.clone());
                    }
                }
            }
            "CurrentProbe" => {
                if comp.nodes.len() >= 2 {
                    voltage_sources.push((
                        comp.id.as_str(),
                        comp.nodes[0].as_str(),
                        comp.nodes[1].as_str(),
                    ));
                }
            }
            "PulseVoltageSource" => {
                let duty = comp.param_f64(&["duty", "Duty"]).unwrap_or(0.5);
                if !duty.is_finite() || !(0.0..=1.0).contains(&duty) {
                    diagnostics.push(LintDiagnostic {
                        code: "INVALID_PARAM".to_string(),
                        severity: "error".to_string(),
                        message: format!(
                            "PulseVoltageSource '{}' has invalid duty ({}): must be in [0, 1].",
                            comp.id, duty
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(comp.id.clone()),
                        node: None,
                        line: None,
                    });
                }
                if let Some(freq) = comp.param_f64(&["freq", "Freq"]) {
                    if !freq.is_finite() || freq < 0.0 {
                        diagnostics.push(LintDiagnostic {
                            code: "INVALID_PARAM".to_string(),
                            severity: "error".to_string(),
                            message: format!(
                                "PulseVoltageSource '{}' has invalid freq ({}): must be >= 0.",
                                comp.id, freq
                            ),
                            target_type: "component".to_string(),
                            target_id: Some(comp.id.clone()),
                            node: None,
                            line: None,
                        });
                    } else if duty > 0.0 && duty < 1.0 && freq > f_sw_max {
                        f_sw_max = freq;
                    }
                }
                if comp.nodes.len() >= 2 {
                    voltage_sources.push((
                        comp.id.as_str(),
                        comp.nodes[0].as_str(),
                        comp.nodes[1].as_str(),
                    ));
                }
            }
            "IdealSwitch" => {
                if comp.params.contains_key("r_on") {
                    check_positive_param(&mut diagnostics, comp, &["r_on", "Ron"]);
                }
                if comp.params.contains_key("r_off") {
                    check_positive_param(&mut diagnostics, comp, &["r_off", "Roff"]);
                }
                let duty = comp.param_f64(&["duty", "Duty"]).unwrap_or(0.0);
                if !duty.is_finite() || !(0.0..=1.0).contains(&duty) {
                    diagnostics.push(LintDiagnostic {
                        code: "INVALID_PARAM".to_string(),
                        severity: "error".to_string(),
                        message: format!(
                            "IdealSwitch '{}' has invalid duty ({}): must be in [0, 1].",
                            comp.id, duty
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(comp.id.clone()),
                        node: None,
                        line: None,
                    });
                }
                if let Some(freq) = comp.param_f64(&["freq", "Freq"]) {
                    if !freq.is_finite() || freq < 0.0 {
                        diagnostics.push(LintDiagnostic {
                            code: "INVALID_PARAM".to_string(),
                            severity: "error".to_string(),
                            message: format!(
                                "IdealSwitch '{}' has invalid freq ({}): must be >= 0.",
                                comp.id, freq
                            ),
                            target_type: "component".to_string(),
                            target_id: Some(comp.id.clone()),
                            node: None,
                            line: None,
                        });
                    } else if duty > 0.0 && duty < 1.0 && freq > f_sw_max {
                        f_sw_max = freq;
                    }
                }
                let has_duty = duty.is_finite() && duty > 0.0;
                let has_elec_gate = comp.nodes.len() >= 3;
                let gate_is_driven = comp
                    .gate
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|g| driven_gate_signals.contains(g))
                    .unwrap_or(false);
                if !has_duty && !has_elec_gate && !gate_is_driven {
                    diagnostics.push(LintDiagnostic {
                        code: "UNDRIVEN_SWITCH_GATE".to_string(),
                        severity: "warning".to_string(),
                        message: format!(
                            "Switch '{}' has no driving gate signal and duty is 0; it will remain open (OFF).",
                            comp.id
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(comp.id.clone()),
                        node: None,
                        line: None,
                    });
                }
            }
            "IdealDiode" => {
                if comp.params.contains_key("r_on") {
                    check_positive_param(&mut diagnostics, comp, &["r_on", "Ron"]);
                }
                if comp.params.contains_key("r_off") {
                    check_positive_param(&mut diagnostics, comp, &["r_off", "Roff"]);
                }
            }
            "Ground" => {}
            _ => {}
        }
    }

    // 3.3 Probe validation:
    // - Floating probe check (`FLOATING_PROBE`) when a VoltageProbe / DiffVoltageProbe pin
    //   is not connected to any real electrical node, ground, control signal, or MCU signal
    // - Differential Voltage Probe must have 2 non-empty node connections (`INVALID_PROBE`)
    // - Duplicate probe display names across VoltageProbe / DiffVoltageProbe / CurrentProbe (`DUPLICATE_PROBE_NAME`)
    let mut connected_probe_nets: HashSet<String> = HashSet::new();
    for comp in &canonical.electrical {
        for n in &comp.nodes {
            let nt = n.trim();
            if !nt.is_empty() {
                connected_probe_nets.insert(nt.to_string());
            }
        }
    }
    for sig in &driven_gate_signals {
        connected_probe_nets.insert(sig.clone());
    }

    let mut seen_probe_names: HashMap<String, String> = HashMap::new();
    for comp in &circuit.electrical {
        let probe_label = match comp.comp_type.as_str() {
            "VoltageProbe" => {
                let node = comp.nodes.first().map(|s| s.trim()).unwrap_or("");
                if node.is_empty()
                    || (!is_ground_node(node) && !connected_probe_nets.contains(node))
                {
                    diagnostics.push(LintDiagnostic {
                        code: "FLOATING_PROBE".to_string(),
                        severity: "error".to_string(),
                        message: format!(
                            "VoltageProbe '{}' ('{}') is not connected to any circuit node.",
                            comp.id, node
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(comp.id.clone()),
                        node: if node.is_empty() {
                            None
                        } else {
                            Some(node.to_string())
                        },
                        line: None,
                    });
                }
                Some(
                    comp.param_str(&["Name", "name", "Label", "label"])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("V({})", node)),
                )
            }
            "CurrentProbe" => Some(
                comp.param_str(&["Name", "name", "Label", "label"])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("I({})", comp.id)),
            ),
            t if is_diff_voltage_probe_type(t) => {
                let pos = comp.nodes.first().map(|s| s.trim()).unwrap_or("");
                let neg = comp.nodes.get(1).map(|s| s.trim()).unwrap_or("");
                let pos_ok = !pos.is_empty();
                let neg_ok = !neg.is_empty();
                if !pos_ok || !neg_ok {
                    diagnostics.push(LintDiagnostic {
                        code: "INVALID_PROBE".to_string(),
                        severity: "warning".to_string(),
                        message: format!(
                            "DiffVoltageProbe '{}' must have 2 connected nodes (+ and -) to measure differential voltage.",
                            comp.id
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(comp.id.clone()),
                        node: None,
                        line: None,
                    });
                }
                for (pin_lbl, net) in [("+", pos), ("-", neg)] {
                    if !net.is_empty()
                        && !is_ground_node(net)
                        && !connected_probe_nets.contains(net)
                    {
                        diagnostics.push(LintDiagnostic {
                            code: "FLOATING_PROBE".to_string(),
                            severity: "error".to_string(),
                            message: format!(
                                "DiffVoltageProbe '{}' pin '{}' ('{}') is not connected to any circuit node.",
                                comp.id, pin_lbl, net
                            ),
                            target_type: "component".to_string(),
                            target_id: Some(comp.id.clone()),
                            node: Some(net.to_string()),
                            line: None,
                        });
                    }
                }
                Some(
                    comp.param_str(&["Name", "name", "Label", "label"])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("V({},{})", pos, neg)),
                )
            }
            _ => None,
        };

        if let Some(label) = probe_label {
            if !label.is_empty() {
                if let Some(first_id) = seen_probe_names.get(&label) {
                    diagnostics.push(LintDiagnostic {
                        code: "DUPLICATE_PROBE_NAME".to_string(),
                        severity: "warning".to_string(),
                        message: format!(
                            "Probe '{}' uses duplicate name '{}' (already used by '{}'). Rename one probe so both traces appear in SIMVIEW.",
                            comp.id, label, first_id
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(comp.id.clone()),
                        node: None,
                        line: None,
                    });
                } else {
                    seen_probe_names.insert(label, comp.id.clone());
                }
            }
        }
    }

    // 3.4 MCU blocks validation (board, firmware/code presence, pin names)
    #[cfg(target_arch = "wasm32")]
    let _ = base_dir;
    #[cfg(target_arch = "wasm32")]
    for mcu in &canonical.mcu {
        diagnostics.push(LintDiagnostic {
            code: "MCU_DESKTOP_REQUIRED".to_string(),
            severity: "error".to_string(),
            message: format!(
                "MCU '{}' requires Desktop Native app (MCU C/C++ compilation is unavailable in WebAssembly).",
                mcu.id
            ),
            target_type: "mcu".to_string(),
            target_id: Some(mcu.id.clone()),
            node: None,
            line: None,
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    for mcu in &canonical.mcu {
        let board_lc = mcu.board.trim().to_ascii_lowercase();
        if !board_lc.starts_with("arduino") && !board_lc.starts_with("stm32") {
            diagnostics.push(LintDiagnostic {
                code: "MCU_UNSUPPORTED_BOARD".to_string(),
                severity: "error".to_string(),
                message: format!(
                    "MCU '{}' has unsupported board '{}'. Supported: arduino_uno, stm32f103.",
                    mcu.id, mcu.board
                ),
                target_type: "mcu".to_string(),
                target_id: Some(mcu.id.clone()),
                node: None,
                line: None,
            });
        }

        let has_fw = mcu
            .firmware
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let has_code = mcu
            .code
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);

        if !has_fw && !has_code {
            diagnostics.push(LintDiagnostic {
                code: "MCU_NO_FIRMWARE".to_string(),
                severity: "error".to_string(),
                message: format!(
                    "MCU '{}' must specify either a 'firmware' path or embedded 'code'.",
                    mcu.id
                ),
                target_type: "mcu".to_string(),
                target_id: Some(mcu.id.clone()),
                node: None,
                line: None,
            });
        } else if has_fw {
            if let Some(fw_rel) = mcu.firmware.as_deref().map(str::trim) {
                let p = Path::new(fw_rel);
                let resolved = if p.is_absolute() {
                    p.to_path_buf()
                } else if let Some(dir) = base_dir {
                    dir.join(p)
                } else {
                    p.to_path_buf()
                };
                if base_dir.is_some() && !resolved.is_file() {
                    diagnostics.push(LintDiagnostic {
                        code: "MCU_FIRMWARE_NOT_FOUND".to_string(),
                        severity: "error".to_string(),
                        message: format!(
                            "MCU '{}' firmware file not found: '{}'.",
                            mcu.id,
                            resolved.display()
                        ),
                        target_type: "mcu".to_string(),
                        target_id: Some(mcu.id.clone()),
                        node: None,
                        line: None,
                    });
                }
            }
        }

        for pin_name in mcu.pins.keys() {
            if parse_pin_name(pin_name).is_none() {
                diagnostics.push(LintDiagnostic {
                    code: "INVALID_PARAM".to_string(),
                    severity: "error".to_string(),
                    message: format!(
                        "MCU '{}' has unrecognized pin name '{}'.",
                        mcu.id, pin_name
                    ),
                    target_type: "mcu".to_string(),
                    target_id: Some(mcu.id.clone()),
                    node: Some(pin_name.clone()),
                    line: None,
                });
            }
        }
    }

    // 3.5 Control blocks validation (ALGEBRAIC_LOOP, UNKNOWN_CONTROL_SIGNAL, and PWM f_sw_max)
    if !canonical.controls.is_empty() {
        let mut known_signals: HashSet<String> = HashSet::new();
        known_signals.insert("gnd".to_string());
        for comp in &canonical.electrical {
            for n in &comp.nodes {
                known_signals.insert(n.clone());
            }
            if comp.comp_type != "Ground" {
                known_signals.insert(format!("{}.i", comp.id));
            }
            match comp.comp_type.as_str() {
                "PMSM" => {
                    for s in ["ia", "ib", "ic", "id", "iq", "omega_m", "rpm", "theta_e", "torque_e"] {
                        known_signals.insert(format!("{}.{}", comp.id, s));
                    }
                }
                "InductionMotor" | "BLDC" => {
                    for s in ["ia", "ib", "ic", "omega_m", "rpm", "theta_e", "torque_e"] {
                        known_signals.insert(format!("{}.{}", comp.id, s));
                    }
                }
                "Transformer" => {
                    for s in ["ip", "is", "i_mag"] {
                        known_signals.insert(format!("{}.{}", comp.id, s));
                    }
                }
                "DCMotor" => {
                    for s in ["speed_rpm", "rpm", "omega", "omega_m", "torque_nm", "torque_e", "theta_m"] {
                        known_signals.insert(format!("{}.{}", comp.id, s));
                    }
                }
                "Battery" => {
                    known_signals.insert(format!("{}.soc", comp.id));
                }
                _ => {}
            }
        }
        for s in &shaft_nodes {
            known_signals.insert(s.clone());
        }
        for comp in &circuit.electrical {
            if is_diff_voltage_probe_type(&comp.comp_type) {
                known_signals.insert(format!("diff:{}", comp.id));
            }
        }
        for ctrl in &canonical.controls {
            known_signals.insert(ctrl.out.clone());
            match ctrl.block_type.as_str() {
                "PLL" => {
                    for s in ["freq_hz", "vd", "vq"] {
                        known_signals.insert(format!("{}.{}", ctrl.id, s));
                    }
                }
                "ClarkePark" => {
                    for s in ["d", "q", "zero"] {
                        known_signals.insert(format!("{}.{}", ctrl.id, s));
                    }
                    if let Some(q_alias) = ctrl.param_str(&["out_q", "q_out"]) {
                        known_signals.insert(q_alias.trim().to_string());
                    }
                }
                "InvPark" => {
                    for s in ["a", "b", "c"] {
                        known_signals.insert(format!("{}.{}", ctrl.id, s));
                    }
                    if let Some(b_alias) = ctrl.param_str(&["out_b", "b_out"]) {
                        known_signals.insert(b_alias.trim().to_string());
                    }
                    if let Some(c_alias) = ctrl.param_str(&["out_c", "c_out"]) {
                        known_signals.insert(c_alias.trim().to_string());
                    }
                }
                "Encoder" => {
                    for s in ["b", "z"] {
                        known_signals.insert(format!("{}.{}", ctrl.id, s));
                    }
                    if let Some(b_alias) = ctrl.param_str(&["out_b", "b_out"]) {
                        known_signals.insert(b_alias.trim().to_string());
                    }
                    if let Some(z_alias) = ctrl.param_str(&["out_z", "z_out"]) {
                        known_signals.insert(z_alias.trim().to_string());
                    }
                }
                _ => {}
            }
            if ctrl.block_type == "PWM" {
                if let Some(freq) = ctrl.param_f64(&["freq", "Freq", "f_sw"]) {
                    if freq.is_finite() && freq > f_sw_max {
                        f_sw_max = freq;
                    }
                }
            }
        }

        for ctrl in &canonical.controls {
            for raw_in in &ctrl.inputs {
                let (_, sig_name) = strip_signal_sign(raw_in);
                if !sig_name.is_empty() && !known_signals.contains(sig_name) {
                    diagnostics.push(LintDiagnostic {
                        code: "UNKNOWN_CONTROL_SIGNAL".to_string(),
                        severity: "error".to_string(),
                        message: format!(
                            "Control block '{}' references unknown input signal '{}'.",
                            ctrl.id, sig_name
                        ),
                        target_type: "component".to_string(),
                        target_id: Some(ctrl.id.clone()),
                        node: Some(sig_name.to_string()),
                        line: None,
                    });
                }
            }
        }

        if let Err(err) = ControlGraph::from_defs(&canonical.controls) {
            match err {
                ControlGraphError::AlgebraicLoop { involved_ids } => {
                    diagnostics.push(LintDiagnostic {
                        code: "ALGEBRAIC_LOOP".to_string(),
                        severity: "error".to_string(),
                        message: format!(
                            "Algebraic loop detected in control blocks ({}). Break the loop with an Integrator or delay.",
                            involved_ids.join(", ")
                        ),
                        target_type: "component".to_string(),
                        target_id: involved_ids.first().cloned(),
                        node: None,
                        line: None,
                    });
                }
                ControlGraphError::InvalidExpression { id, reason } => {
                    diagnostics.push(LintDiagnostic {
                        code: "INVALID_PARAM".to_string(),
                        severity: "error".to_string(),
                        message: format!("CustomBlock '{}' has invalid expression: {}", id, reason),
                        target_type: "component".to_string(),
                        target_id: Some(id),
                        node: None,
                        line: None,
                    });
                }
                other => {
                    diagnostics.push(LintDiagnostic {
                        code: "INVALID_PARAM".to_string(),
                        severity: "error".to_string(),
                        message: other.to_string(),
                        target_type: "global".to_string(),
                        target_id: None,
                        node: None,
                        line: None,
                    });
                }
            }
        }
    }

    // Time-Step Guard 3: Switching-Frequency Resolution Guard (TIMESTEP_TOO_COARSE)
    if dt_valid && t_stop_valid && dt <= t_stop {
        if f_sw_max > 0.0 {
            let dt_err = 1.0 / (10.0 * f_sw_max);
            let dt_warn = 1.0 / (20.0 * f_sw_max);
            if dt > dt_err {
                diagnostics.push(LintDiagnostic {
                    code: "TIMESTEP_TOO_COARSE".to_string(),
                    severity: "error".to_string(),
                    message: format!(
                        "Time step dt_max ({:.3e} s) is too coarse for switching frequency {:.0} Hz (must be <= {:.3e} s; recommended <= {:.3e} s).",
                        dt, f_sw_max, dt_err, dt_warn
                    ),
                    target_type: "global".to_string(),
                    target_id: None,
                    node: None,
                    line: None,
                });
            } else if dt > dt_warn {
                diagnostics.push(LintDiagnostic {
                    code: "TIMESTEP_TOO_COARSE".to_string(),
                    severity: "warning".to_string(),
                    message: format!(
                        "Time step dt_max ({:.3e} s) may reduce accuracy for switching frequency {:.0} Hz. Recommended dt_max <= {:.3e} s.",
                        dt, f_sw_max, dt_warn
                    ),
                    target_type: "global".to_string(),
                    target_id: None,
                    node: None,
                    line: None,
                });
            }
        } else if (t_stop / dt) < 20.0 {
            diagnostics.push(LintDiagnostic {
                code: "TIMESTEP_TOO_COARSE".to_string(),
                severity: "error".to_string(),
                message: format!(
                    "Time step dt_max ({:.3e} s) produces fewer than 20 simulation points over t_stop ({:.3e} s).",
                    dt, t_stop
                ),
                target_type: "global".to_string(),
                target_id: None,
                node: None,
                line: None,
            });
        }
    }

    // 4. Floating node check (FLOATING_NODE) — reports targetType: "component" & targetId clearly.
    // Report #6 (`[R6-BE-1]`): A node driven by a Voltage Source (defining a stiff potential) and
    // measured by a VoltageProbe / DiffVoltageProbe is electrically valid (not floating).
    let mut probed_nodes: HashSet<&str> = HashSet::new();
    for comp in &circuit.electrical {
        if comp.comp_type == "VoltageProbe" || is_diff_voltage_probe_type(&comp.comp_type) {
            for n in &comp.nodes {
                let nt = n.trim();
                if !nt.is_empty() {
                    probed_nodes.insert(nt);
                }
            }
        }
    }
    for probe in &canonical.probes {
        let trimmed = probe.trim();
        if let Some(inner) = trimmed
            .strip_prefix("V(")
            .or_else(|| trimmed.strip_prefix("v("))
            .and_then(|s| s.strip_suffix(')'))
        {
            for part in inner.split(',') {
                let nt = part.trim();
                if !nt.is_empty() {
                    probed_nodes.insert(nt);
                }
            }
        }
    }
    let vsource_ids: HashSet<&str> = canonical
        .electrical
        .iter()
        .filter(|c| {
            matches!(
                c.comp_type.as_str(),
                "DCSource"
                    | "ACSource"
                    | "PulseVoltageSource"
                    | "SawtoothVoltageSource"
                    | "MultiStepVoltageSource"
                    | "VoltageNoiseSource"
                    | "Battery"
                    | "PVPanel"
            )
        })
        .map(|c| c.id.as_str())
        .collect();

    for (node_name, attached) in &node_pins {
        if attached.len() < 2 {
            let is_probed_vsource = attached.len() == 1
                && vsource_ids.contains(attached[0].as_str())
                && probed_nodes.contains(node_name.as_str());
            if is_probed_vsource {
                continue;
            }
            let comp_id = attached.first().cloned();
            let comp_label = comp_id.as_deref().unwrap_or("unknown");
            diagnostics.push(LintDiagnostic {
                code: "FLOATING_NODE".to_string(),
                severity: "error".to_string(),
                message: format!(
                    "Node '{}' is floating (only connected to {}). Check if a component or wire was removed.",
                    node_name, comp_label
                ),
                target_type: "component".to_string(),
                target_id: comp_id,
                node: Some(node_name.clone()),
                line: None,
            });
        }
    }

    // 5. Voltage source loop check (VOLTAGE_LOOP) using Union-Find
    let mut uf = UnionFind::default();
    for (id, n_pos, n_neg) in voltage_sources {
        let a = normalize_node(n_pos);
        let b = normalize_node(n_neg);
        if a == b {
            diagnostics.push(LintDiagnostic {
                code: "VOLTAGE_LOOP".to_string(),
                severity: "error".to_string(),
                message: format!(
                    "Voltage source '{}' is shorted to itself on node '{}'.",
                    id, n_pos
                ),
                target_type: "component".to_string(),
                target_id: Some(id.to_string()),
                node: Some(n_pos.to_string()),
                line: None,
            });
        } else if !uf.union(&a, &b) {
            diagnostics.push(LintDiagnostic {
                code: "VOLTAGE_LOOP".to_string(),
                severity: "error".to_string(),
                message: format!(
                    "Voltage source '{}' forms a voltage-source loop between '{}' and '{}'.",
                    id, n_pos, n_neg
                ),
                target_type: "component".to_string(),
                target_id: Some(id.to_string()),
                node: None,
                line: None,
            });
        }
    }

    // 6. [V1.3-03] Layout Pin-Mismatch Check for Add vs Sum blocks (warning only — never blocks headless AI)
    if !circuit.layout.components.is_empty() && !circuit.layout.wires.is_empty() {
        let mut wire_pts: HashSet<(i32, i32)> = HashSet::new();
        for w in &circuit.layout.wires {
            for pt in &w.points {
                wire_pts.insert((pt[0], pt[1]));
            }
        }
        let transform_pin = |cx: i32, cy: i32, rot: i32, flip_x: bool, dx: i32, dy: i32| -> (i32, i32) {
            let fx = if flip_x { -dx } else { dx };
            let r = rot.rem_euclid(360);
            let (rx, ry) = match r {
                90 => (-dy, fx),
                180 => (-fx, -dy),
                270 => (dy, -fx),
                _ => (fx, dy),
            };
            (cx + rx, cy + ry)
        };
        let mut checked_ids: HashSet<String> = HashSet::new();
        let candidates: Vec<(String, String)> = circuit
            .controls
            .iter()
            .filter(|c| c.block_type == "Add" || c.block_type == "Sum")
            .map(|c| (c.id.clone(), c.block_type.clone()))
            .chain(
                circuit
                    .electrical
                    .iter()
                    .filter(|c| c.comp_type == "Add" || c.comp_type == "Sum")
                    .map(|c| (c.id.clone(), c.comp_type.clone())),
            )
            .collect();

        for (id, kind) in candidates {
            if !checked_ids.insert(id.clone()) {
                continue;
            }
            let Some(cl) = circuit.layout.components.get(&id) else {
                continue;
            };
            let flip_x = cl.flip_x.unwrap_or(false);
            let expected_offsets: &[(i32, i32)] = if kind == "Add" {
                &[(-40, -20), (-40, 20), (40, 0)]
            } else {
                &[(-20, 0), (0, 20), (20, 0)]
            };
            let touched_pins = expected_offsets
                .iter()
                .filter(|&&(dx, dy)| wire_pts.contains(&transform_pin(cl.x, cl.y, cl.rot, flip_x, dx, dy)))
                .count();
            let has_nearby_wire = wire_pts
                .iter()
                .any(|&(wx, wy)| (wx - cl.x).abs() <= 60 && (wy - cl.y).abs() <= 60);
            if touched_pins == 0 && has_nearby_wire {
                diagnostics.push(LintDiagnostic {
                    code: "PIN_MISMATCH_LAYOUT".to_string(),
                    severity: "warning".to_string(),
                    message: format!(
                        "{} block '{}' has nearby wires in layout that do not touch its actual pin coordinates. Check whether 'Add' vs 'Sum' pin geometry was swapped.",
                        kind, id
                    ),
                    target_type: "component".to_string(),
                    target_id: Some(id),
                    node: None,
                    line: None,
                });
            }
        }
    }

    diagnostics
}

fn numeric_param_keys_for_electrical(comp_type: &str) -> &'static [&'static str] {
    match comp_type {
        "Resistor" => &["r", "R"],
        "Inductor" => &["l", "L", "i_init", "I_init"],
        "Capacitor" => &["c", "C", "v_init", "V_init"],
        "DCSource" => &["v", "V"],
        "ACSource" | "ACVoltageSource" => &[
            "v_amp", "V_amp", "Vpk", "vpk", "amp", "Amp", "v_peak", "v_rms", "V_rms", "vrms", "v",
            "V", "freq", "Freq", "f", "phase_deg", "phase", "Phase", "offset", "v_dc", "dc", "DC",
        ],
        "PulseVoltageSource" => &[
            "v_low", "V_low", "vlow", "v_high", "V_high", "vhigh", "freq", "Freq", "duty", "Duty",
            "phase", "Phase",
        ],
        "IdealSwitch" | "MOSFET" | "IGBT" => &[
            "r_on", "Ron", "ron", "r_off", "Roff", "roff", "freq", "Freq", "duty", "Duty", "phase",
            "Phase", "v_th", "Vth", "vth", "v_gs_th",
        ],
        "IdealDiode" => &["r_on", "Ron", "ron", "r_off", "Roff", "roff", "v_f", "Vf", "vf"],
        "PWMGate" => &[
            "Freq",
            "freq",
            "Duty",
            "duty",
            "Phase",
            "phase",
            "invert",
            "dead_time",
            "DeadTime",
            "t_dead",
        ],
        "SimControl" => &[
            "dt",
            "dt_max",
            "DT",
            "time_step",
            "TimeStep",
            "T_total",
            "t_total",
            "t_stop",
            "T_stop",
            "total_time",
            "TotalTime",
        ],
        "PMSM" => &["rs", "Rs", "ld", "Ld", "lq", "Lq", "psi_f", "p", "P", "j", "J", "b", "B", "t_load", "T_load"],
        "InductionMotor" | "IM" => &["rs", "Rs", "rr", "Rr", "ls", "Ls", "lr", "Lr", "lm", "Lm", "p", "P", "j", "J", "b", "B", "t_load", "T_load"],
        "BLDC" => &["rs", "Rs", "ls", "Ls", "ke", "Ke", "kt", "Kt", "p", "P", "j", "J", "b", "B", "t_load", "T_load"],
        "DCMotor" => &["ra", "Ra", "la", "La", "ke", "Ke", "kt", "Kt", "j", "J", "b", "B", "t_load", "T_load"],
        "Battery" => &["v_oc", "V_oc", "r_int", "R_int", "capacity_ah", "soc_init"],
        "PVPanel" => &["v_oc", "V_oc", "i_sc", "I_sc", "v_mp", "V_mp", "i_mp", "I_mp", "irradiance", "temp_c"],
        "MechanicalLoad" => &["t_const", "T_const", "b_viscous", "B_viscous", "k_quad", "K_quad"],
        "Inertia" => &["j", "J", "b", "B"],
        "Gearbox" => &["ratio", "Ratio", "n", "N", "efficiency", "Efficiency", "eta"],
        "Transformer" => &["n", "N", "ratio", "lm", "Lm", "r_pri", "r_sec"],
        _ => &[],
    }
}

fn normalize_node(n: &str) -> String {
    if is_ground_node(n) {
        "gnd".to_string()
    } else {
        n.to_string()
    }
}

fn check_positive_param(
    diagnostics: &mut Vec<LintDiagnostic>,
    comp: &ElectricalComponent,
    keys: &[&str],
) {
    match comp.param_f64(keys) {
        Some(v) if v.is_finite() && v > 0.0 => {}
        Some(v) => diagnostics.push(LintDiagnostic {
            code: "INVALID_PARAM".to_string(),
            severity: "error".to_string(),
            message: format!(
                "Component '{}' has invalid parameter '{}' ({}): must be > 0.",
                comp.id, keys[0], v
            ),
            target_type: "component".to_string(),
            target_id: Some(comp.id.clone()),
            node: None,
            line: None,
        }),
        None => diagnostics.push(LintDiagnostic {
            code: "INVALID_PARAM".to_string(),
            severity: "error".to_string(),
            message: format!(
                "Component '{}' is missing required parameter '{}'.",
                comp.id, keys[0]
            ),
            target_type: "component".to_string(),
            target_id: Some(comp.id.clone()),
            node: None,
            line: None,
        }),
    }
}

#[derive(Default)]
struct UnionFind {
    parent: HashMap<String, String>,
}

impl UnionFind {
    fn find(&mut self, x: &str) -> String {
        if !self.parent.contains_key(x) {
            self.parent.insert(x.to_string(), x.to_string());
            return x.to_string();
        }
        let p = self.parent[x].clone();
        if p == x {
            return p;
        }
        let root = self.find(&p);
        self.parent.insert(x.to_string(), root.clone());
        root
    }

    fn union(&mut self, a: &str, b: &str) -> bool {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return false;
        }
        self.parent.insert(ra, rb);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Layout, ParamValue, SimulationConfig};

    fn base_circuit(electrical: Vec<ElectricalComponent>) -> CircuitFile {
        CircuitFile {
            schema_version: "0.2".to_string(),
            simulation: SimulationConfig {
                dt_max: 1e-6,
                t_stop: 1e-3,
                solver: "backward_euler".to_string(),
            },
            electrical,
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec![],
        }
    }

    #[test]
    fn test_no_ground_detected() {
        let mut p = BTreeMap::new();
        p.insert("r".to_string(), ParamValue::from(10.0));
        let c = base_circuit(vec![ElectricalComponent {
            id: "R1".into(),
            comp_type: "Resistor".into(),
            nodes: vec!["n1".into(), "n2".into()],
            gate: None,
            params: p,
        }]);
        let diags = lint_circuit(&c);
        assert!(diags.iter().any(|d| d.code == "NO_GROUND"));
    }

    #[test]
    fn test_floating_node_detected() {
        let mut pv = BTreeMap::new();
        pv.insert("v".to_string(), ParamValue::from(12.0));
        let mut pr = BTreeMap::new();
        pr.insert("r".to_string(), ParamValue::from(10.0));
        let c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: pv,
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vin".into(), "dangling".into()],
                gate: None,
                params: pr,
            },
        ]);
        let diags = lint_circuit(&c);
        assert!(diags
            .iter()
            .any(|d| d.code == "FLOATING_NODE" && d.node.as_deref() == Some("dangling")));
    }

    #[test]
    fn test_floating_node_reports_component_id() {
        // Removing MOSFET S1 leaves V1's `vin` node floating
        let c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "GND1".into(),
                comp_type: "Ground".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: BTreeMap::new(),
            },
        ]);
        let diags = lint_circuit(&c);
        let d = diags
            .iter()
            .find(|d| d.code == "FLOATING_NODE")
            .expect("Expected FLOATING_NODE diagnostic");
        assert_eq!(d.target_type, "component");
        assert_eq!(d.target_id.as_deref(), Some("V1"));
        assert_eq!(d.node.as_deref(), Some("vin"));
        assert!(d.message.contains("V1"));
    }

    #[test]
    fn test_voltage_loop_detected() {
        let mut pv = BTreeMap::new();
        pv.insert("v".to_string(), ParamValue::from(12.0));
        let c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: pv.clone(),
            },
            ElectricalComponent {
                id: "V2".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: pv,
            },
        ]);
        let diags = lint_circuit(&c);
        assert!(diags
            .iter()
            .any(|d| d.code == "VOLTAGE_LOOP" && d.target_id.as_deref() == Some("V2")));
    }

    #[test]
    fn test_invalid_param_detected() {
        let mut pr = BTreeMap::new();
        pr.insert("r".to_string(), ParamValue::from(-5.0));
        let c = base_circuit(vec![
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["n1".into(), "gnd".into()],
                gate: None,
                params: pr,
            },
            ElectricalComponent {
                id: "GND1".into(),
                comp_type: "Ground".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: BTreeMap::new(),
            },
        ]);
        let diags = lint_circuit(&c);
        assert!(diags
            .iter()
            .any(|d| d.code == "INVALID_PARAM" && d.target_id.as_deref() == Some("R1")));
    }

    #[test]
    fn test_timestep_too_coarse_vs_fsw() {
        let make_sw_circuit = |dt_max: f64| CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max,
                t_stop: 0.02,
                solver: "backward_euler".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "S1".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["vin".into(), "sw".into()],
                    gate: Some("pwm".into()),
                    params: [
                        ("freq".into(), ParamValue::from(20_000.0)),
                        ("duty".into(), ParamValue::from(0.5)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["sw".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec![],
        };

        // dt_max = 100us > 1/(10*20kHz) = 5us -> error
        let err_res = lint_circuit_result(&make_sw_circuit(1e-4));
        assert!(!err_res.valid);
        assert!(err_res
            .diagnostics
            .iter()
            .any(|d| d.code == "TIMESTEP_TOO_COARSE" && d.severity == "error"));

        // dt_max = 4us in (2.5us, 5us] -> warning, still valid
        let warn_res = lint_circuit_result(&make_sw_circuit(4e-6));
        assert!(warn_res.valid);
        assert!(warn_res
            .diagnostics
            .iter()
            .any(|d| d.code == "TIMESTEP_TOO_COARSE" && d.severity == "warning"));

        // dt_max = 1us <= 2.5us -> clean
        let ok_res = lint_circuit_result(&make_sw_circuit(1e-6));
        assert!(ok_res.valid);
        assert!(ok_res.diagnostics.is_empty());
    }

    #[test]
    fn test_timestep_too_fine() {
        let mut c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
        ]);
        c.simulation.dt_max = 1e-10; // 0.1 ns < 1 ns
        c.simulation.t_stop = 1e-6;
        let res = lint_circuit_result(&c);
        assert!(!res.valid);
        assert!(res
            .diagnostics
            .iter()
            .any(|d| d.code == "TIMESTEP_TOO_FINE" && d.severity == "error"));
    }

    #[test]
    fn test_too_many_steps() {
        let mut c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
        ]);
        c.simulation.dt_max = 1e-6;
        c.simulation.t_stop = 10.0; // 10,000,000 steps > 2,000,000
        let res = lint_circuit_result(&c);
        assert!(!res.valid);
        assert!(res
            .diagnostics
            .iter()
            .any(|d| d.code == "TOO_MANY_STEPS" && d.severity == "error"));
    }

    #[test]
    fn test_algebraic_loop_and_unknown_signal_linter() {
        use crate::schema::ControlBlockDef;

        let mut c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
        ]);
        c.controls = vec![
            ControlBlockDef {
                id: "G1".into(),
                block_type: "Gain".into(),
                inputs: vec!["b_out".into()],
                out: "a_out".into(),
                params: [("k".into(), ParamValue::from(1.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "S1".into(),
                block_type: "Sum".into(),
                inputs: vec!["a_out".into(), "missing_sig".into()],
                out: "b_out".into(),
                params: BTreeMap::new(),
            },
        ];

        let res = lint_circuit_result(&c);
        assert!(!res.valid);
        assert!(res.diagnostics.iter().any(|d| d.code == "ALGEBRAIC_LOOP"));
        assert!(res
            .diagnostics
            .iter()
            .any(|d| d.code == "UNKNOWN_CONTROL_SIGNAL" && d.node.as_deref() == Some("missing_sig")));
    }

    #[test]
    fn test_diff_voltage_probe_lint_no_false_positive_and_invalid_pins() {
        let mut c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vin".into(), "mid".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R2".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["mid".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            // Valid DiffVoltageProbe referencing nodes (even an isolated label "aux" must not trigger FLOATING_NODE)
            ElectricalComponent {
                id: "VD1".into(),
                comp_type: "DiffVoltageProbe".into(),
                nodes: vec!["vin".into(), "mid".into()],
                gate: None,
                params: [("Name".into(), ParamValue::from("V(R1)"))]
                    .into_iter()
                    .collect(),
            },
        ]);
        let ok = lint_circuit_result(&c);
        assert!(ok.valid, "Valid DiffVoltageProbe should pass lint: {:?}", ok.diagnostics);
        assert!(ok.diagnostics.is_empty());

        // Missing/empty negative pin -> INVALID_PROBE warning (no crash, no FLOATING_NODE)
        c.electrical.push(ElectricalComponent {
            id: "VD_bad".into(),
            comp_type: "DiffVoltageProbe".into(),
            nodes: vec!["vin".into(), "".into()],
            gate: None,
            params: BTreeMap::new(),
        });
        let warn = lint_circuit_result(&c);
        assert!(warn.valid);
        assert!(warn
            .diagnostics
            .iter()
            .any(|d| d.code == "INVALID_PROBE" && d.target_id.as_deref() == Some("VD_bad")));
    }

    #[test]
    fn test_multiple_ground_symbols_allowed() {
        use crate::solver::run_simulation;

        let c = base_circuit(vec![
            ElectricalComponent {
                id: "Vp".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vpos".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vpos".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(12.0))].into_iter().collect(),
            },
            // Two separate Ground symbols tied to the same "gnd" reference node
            ElectricalComponent {
                id: "GND1".into(),
                comp_type: "Ground".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: BTreeMap::new(),
            },
            ElectricalComponent {
                id: "GND2".into(),
                comp_type: "Ground".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: BTreeMap::new(),
            },
        ]);

        let lint = lint_circuit_result(&c);
        assert!(
            lint.valid && lint.diagnostics.is_empty(),
            "Multiple Ground symbols on 'gnd' must be allowed, got: {:?}",
            lint.diagnostics
        );
        let sim = run_simulation(&c).expect("Solver should succeed with multiple Ground symbols");
        assert!(!sim.time.is_empty());
    }

    #[test]
    fn test_non_numeric_and_empty_params_detected() {
        let c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from("abc"))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(""))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "S1".into(),
                comp_type: "IdealSwitch".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [
                    ("freq".into(), ParamValue::from("bad_hz")),
                    ("duty".into(), ParamValue::from("")),
                ]
                .into_iter()
                .collect(),
            },
            ElectricalComponent {
                id: "GND1".into(),
                comp_type: "Ground".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: BTreeMap::new(),
            },
        ]);

        let res = lint_circuit_result(&c);
        assert!(!res.valid);
        for target in ["V1", "R1", "S1"] {
            assert!(
                res.diagnostics
                    .iter()
                    .any(|d| d.code == "INVALID_PARAM"
                        && d.severity == "error"
                        && d.target_id.as_deref() == Some(target)),
                "Expected INVALID_PARAM error for {}, got: {:?}",
                target,
                res.diagnostics
            );
        }
    }

    #[test]
    fn test_undriven_switch_gate_warning() {
        use crate::schema::ControlBlockDef;

        // 1. Switch without gate and without duty > 0 -> UNDRIVEN_SWITCH_GATE warning
        let c_undriven = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "S1".into(),
                comp_type: "IdealSwitch".into(),
                nodes: vec!["vin".into(), "sw".into()],
                gate: None,
                params: BTreeMap::new(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["sw".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "GND1".into(),
                comp_type: "Ground".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: BTreeMap::new(),
            },
        ]);
        let r_warn = lint_circuit_result(&c_undriven);
        assert!(r_warn.valid, "UNDRIVEN_SWITCH_GATE must be a warning");
        assert!(
            r_warn.diagnostics.iter().any(|d| {
                d.code == "UNDRIVEN_SWITCH_GATE"
                    && d.severity == "warning"
                    && d.target_id.as_deref() == Some("S1")
            }),
            "Expected UNDRIVEN_SWITCH_GATE warning, got: {:?}",
            r_warn.diagnostics
        );

        // 2. Switch with dangling gate name (not produced by controls/mcu/PWMGate) and duty=0 -> warning
        let mut c_dangling = c_undriven.clone();
        c_dangling.electrical[1].gate = Some("unconnected_gate".into());
        let r_dangling = lint_circuit_result(&c_dangling);
        assert!(r_dangling.diagnostics.iter().any(|d| {
            d.code == "UNDRIVEN_SWITCH_GATE" && d.target_id.as_deref() == Some("S1")
        }));

        // 3. Switch driven by a control block output -> no warning
        let mut c_ctrl = c_undriven.clone();
        c_ctrl.electrical[1].gate = Some("g_cmd".into());
        c_ctrl.controls.push(ControlBlockDef {
            id: "C1".into(),
            block_type: "Constant".into(),
            inputs: vec![],
            out: "g_cmd".into(),
            params: [("value".into(), ParamValue::from(1.0))].into_iter().collect(),
        });
        let r_ctrl = lint_circuit_result(&c_ctrl);
        assert!(
            !r_ctrl.diagnostics.iter().any(|d| d.code == "UNDRIVEN_SWITCH_GATE"),
            "Driven switch must not trigger UNDRIVEN_SWITCH_GATE, got: {:?}",
            r_ctrl.diagnostics
        );

        // 4. Switch with explicit duty > 0 -> no warning
        let mut c_duty = c_undriven;
        c_duty.electrical[1]
            .params
            .insert("duty".into(), ParamValue::from(0.5));
        let r_duty = lint_circuit_result(&c_duty);
        assert!(
            !r_duty.diagnostics.iter().any(|d| d.code == "UNDRIVEN_SWITCH_GATE"),
            "Switch with duty > 0 must not trigger UNDRIVEN_SWITCH_GATE, got: {:?}",
            r_duty.diagnostics
        );
    }

    #[test]
    fn test_duplicate_probe_name_warning() {
        let c = base_circuit(vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(12.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "R1".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "VP1".into(),
                comp_type: "VoltageProbe".into(),
                nodes: vec!["vin".into()],
                gate: None,
                params: [("Name".into(), ParamValue::from("V1"))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "VP2".into(),
                comp_type: "VoltageProbe".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: [("Name".into(), ParamValue::from("V1"))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "GND1".into(),
                comp_type: "Ground".into(),
                nodes: vec!["gnd".into()],
                gate: None,
                params: BTreeMap::new(),
            },
        ]);
        let res = lint_circuit_result(&c);
        assert!(res.valid, "DUPLICATE_PROBE_NAME is a warning");
        assert!(
            res.diagnostics
                .iter()
                .any(|d| d.code == "DUPLICATE_PROBE_NAME" && d.target_id.as_deref() == Some("VP2")),
            "Expected DUPLICATE_PROBE_NAME warning for VP2, got: {:?}",
            res.diagnostics
        );
    }

    #[test]
    fn test_floating_diff_voltage_probe_detected() {
        let make_base = |probe: ElectricalComponent| {
            base_circuit(vec![
                ElectricalComponent {
                    id: "V1".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vin".into(), "vout".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R2".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vout".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(),
                    comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()],
                    gate: None,
                    params: BTreeMap::new(),
                },
                probe,
            ])
        };

        // 1. Both pins floating (`net_1`, `net_2`) -> 2 FLOATING_PROBE errors
        let c_both = make_base(ElectricalComponent {
            id: "Vdiff1".into(),
            comp_type: "DiffVoltageProbe".into(),
            nodes: vec!["net_1".into(), "net_2".into()],
            gate: None,
            params: [("Name".into(), ParamValue::from("Vdiff1"))].into_iter().collect(),
        });
        let r_both = lint_circuit_result(&c_both);
        assert!(!r_both.valid);
        let fp_both: Vec<_> = r_both
            .diagnostics
            .iter()
            .filter(|d| d.code == "FLOATING_PROBE" && d.severity == "error")
            .collect();
        assert_eq!(fp_both.len(), 2, "Expected 2 FLOATING_PROBE errors, got {:?}", r_both.diagnostics);

        // 2. One pin connected (`vout`), one pin floating (`net_2`) -> 1 FLOATING_PROBE error
        let c_one = make_base(ElectricalComponent {
            id: "Vdiff2".into(),
            comp_type: "DiffVoltageProbe".into(),
            nodes: vec!["vout".into(), "net_2".into()],
            gate: None,
            params: [("Name".into(), ParamValue::from("Vdiff2"))].into_iter().collect(),
        });
        let r_one = lint_circuit_result(&c_one);
        assert!(!r_one.valid);
        assert!(r_one.diagnostics.iter().any(|d| {
            d.code == "FLOATING_PROBE"
                && d.severity == "error"
                && d.target_id.as_deref() == Some("Vdiff2")
                && d.node.as_deref() == Some("net_2")
        }));

        // 3. Connected DiffVoltageProbe (`vin`, `vout`) -> clean (0 errors)
        let c_ok = make_base(ElectricalComponent {
            id: "Vdiff3".into(),
            comp_type: "DiffVoltageProbe".into(),
            nodes: vec!["vin".into(), "vout".into()],
            gate: None,
            params: [("Name".into(), ParamValue::from("V(R1)"))].into_iter().collect(),
        });
        let r_ok = lint_circuit_result(&c_ok);
        assert!(r_ok.valid && r_ok.diagnostics.is_empty(), "{:?}", r_ok.diagnostics);

        // 4. Floating VoltageProbe (`net_99`) -> 1 FLOATING_PROBE error
        let c_vp = make_base(ElectricalComponent {
            id: "VP_float".into(),
            comp_type: "VoltageProbe".into(),
            nodes: vec!["net_99".into()],
            gate: None,
            params: [("Name".into(), ParamValue::from("V_float"))].into_iter().collect(),
        });
        let r_vp = lint_circuit_result(&c_vp);
        assert!(!r_vp.valid);
        assert!(r_vp.diagnostics.iter().any(|d| {
            d.code == "FLOATING_PROBE"
                && d.target_id.as_deref() == Some("VP_float")
                && d.node.as_deref() == Some("net_99")
        }));
    }

    #[test]
    fn test_pin_mismatch_layout_warning_add_vs_sum() {
        use crate::schema::{ComponentLayout, WireLayout};
        let mut layout = Layout::default();
        // Placed at (200, 200) as `Add` (pins at (160,180), (160,220), (240,200)),
        // but wires still target old `Sum` coordinates (180,200), (200,220), (220,200)!
        layout.components.insert(
            "SUM1".into(),
            ComponentLayout {
                x: 200,
                y: 200,
                rot: 0,
                flip_x: None,
                display: vec![],
                label_offset: None,
                label_color: None,
                font_size: None,
                extra: BTreeMap::new(),
            },
        );
        layout.wires.push(WireLayout {
            id: "w1".into(),
            node: "a".into(),
            points: vec![[120, 200], [180, 200]],
            color: None,
            extra: BTreeMap::new(),
        });
        layout.wires.push(WireLayout {
            id: "w2".into(),
            node: "err".into(),
            points: vec![[220, 200], [280, 200]],
            color: None,
            extra: BTreeMap::new(),
        });

        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 10e-6,
                t_stop: 1e-3,
                solver: "backward_euler".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(5.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vin".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(),
                    comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()],
                    gate: None,
                    params: BTreeMap::new(),
                },
            ],
            controls: vec![
                crate::schema::ControlBlockDef {
                    id: "C1".into(),
                    block_type: "Constant".into(),
                    inputs: vec![],
                    out: "a".into(),
                    params: [("value".into(), ParamValue::from(1.0))].into_iter().collect(),
                },
                crate::schema::ControlBlockDef {
                    id: "SUM1".into(),
                    block_type: "Add".into(),
                    inputs: vec!["a".into(), "vin".into()],
                    out: "err".into(),
                    params: BTreeMap::new(),
                },
            ],
            mcu: vec![],
            layout,
            probes: vec![],
        };

        let res = lint_circuit_result(&circuit);
        // Must be warning (valid == true), NOT error (never blocks headless AI)
        assert!(res.valid, "PIN_MISMATCH_LAYOUT must be warning, not error: {:?}", res.diagnostics);
        assert!(
            res.diagnostics
                .iter()
                .any(|d| d.code == "PIN_MISMATCH_LAYOUT" && d.severity == "warning" && d.target_id.as_deref() == Some("SUM1")),
            "Expected PIN_MISMATCH_LAYOUT warning for SUM1, got {:?}",
            res.diagnostics
        );
    }
}
