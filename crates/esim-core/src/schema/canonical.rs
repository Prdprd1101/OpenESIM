use crate::schema::types::{CircuitFile, ControlBlockDef, ElectricalComponent, ParamValue};
use std::collections::{BTreeMap, HashMap, HashSet};

fn is_ui_only_type(comp_type: &str) -> bool {
    matches!(
        comp_type,
        "SimControl"
            | "VoltageProbe"
            | "DiffVoltageProbe"
            | "V-Diff"
            | "DiffProbe"
            | "PWMGate"
            | "PWM"
            | "NetLabel"
            | "Constant"
            | "Sum"
            | "Gain"
            | "Integrator"
            | "PI"
            | "Comparator"
            | "SineSource"
            | "PLL"
            | "ClarkePark"
            | "InvPark"
            | "CustomBlock"
            | "Add"
            | "Subtract"
            | "Multiply"
            | "Divide"
            | "Differentiator"
            | "Limiter"
            | "Abs"
            | "MinMax"
            | "Sqrt"
            | "LowPassFilter"
            | "AndGate"
            | "OrGate"
            | "XorGate"
            | "NotGate"
            | "NandGate"
            | "NorGate"
            | "XnorGate"
            | "Counter8Bit"
            | "DFlipFlop"
            | "SRLatch"
            | "Multiplexer"
            | "DeadTime"
            | "SpeedTorqueSensor"
            | "Encoder"
            | "MCU"
    )
}

impl CircuitFile {
    /// Build a non-destructive canonical `CircuitFile` ready for linting and MNA simulation:
    /// - Applies `SimControl` (`dt`, `T_total`, `Solver`) to `simulation` if present.
    /// - Keeps `CurrentProbe` as a real 0 V ideal ammeter (`nodes` preserved intact, never overwrites `vout`).
    /// - Transfers `PWMGate` (`Freq`/`Duty`/`Phase`) to `MOSFET`/`IGBT`/`IdealSwitch`
    ///   (switches without a connected `PWMGate`, control/MCU signal, electrical gate, or explicit `duty` default to OFF).
    /// - Preserves 3rd electrical gate node (`nodes[2]`) on `MOSFET`/`IGBT`/`IdealSwitch` when connected to an electrical net.
    /// - Normalizes `MOSFET`/`IGBT` -> `IdealSwitch` and parameter key casing (`R`->`r`, `Ron`->`r_on`, etc.).
    /// - Strips UI-only blocks (`SimControl`, `VoltageProbe`, `DiffVoltageProbe`, `PWMGate`, `NetLabel`).
    pub fn canonicalize_for_simulation(&self) -> CircuitFile {
        let mut simulation = self.simulation.clone();

        // 1. Apply SimControl overrides if present (latest SimControl in electrical[] wins)
        for comp in &self.electrical {
            if comp.comp_type == "SimControl" {
                if let Some(dt) =
                    comp.param_f64(&["dt_max", "dt", "DT", "time_step", "TimeStep"])
                {
                    simulation.dt_max = dt;
                }
                if let Some(t_stop) = comp.param_f64(&[
                    "t_stop",
                    "T_stop",
                    "T_total",
                    "t_total",
                    "total_time",
                    "TotalTime",
                ]) {
                    simulation.t_stop = t_stop;
                }
                if let Some(solver) = comp.param_str(&["Solver", "solver"]) {
                    if !solver.trim().is_empty() {
                        simulation.solver = solver.trim().to_string();
                    }
                }
            }
        }

        // 2. Collect open-loop PWMGate parameters by component ID and by output node name
        //    (skip PWMGate blocks that are driven as closed-loop PWM in `self.controls`)
        let closed_loop_pwm_ids: HashSet<&str> = self
            .controls
            .iter()
            .filter(|c| {
                matches!(c.block_type.as_str(), "PWM" | "Carrier" | "PWMBlock")
                    && !c.inputs.is_empty()
            })
            .map(|c| c.id.as_str())
            .collect();

        let mut pwm_by_id: HashMap<String, (f64, f64, f64)> = HashMap::new();
        let mut pwm_by_node: HashMap<String, (f64, f64, f64)> = HashMap::new();
        for comp in &self.electrical {
            if comp.comp_type == "PWMGate" && !closed_loop_pwm_ids.contains(comp.id.as_str()) {
                let freq = comp.param_f64(&["Freq", "freq"]).unwrap_or(20_000.0);
                let duty = comp.param_f64(&["Duty", "duty"]).unwrap_or(0.5);
                let phase = comp.param_f64(&["Phase", "phase"]).unwrap_or(0.0);
                pwm_by_id.insert(comp.id.clone(), (freq, duty, phase));
                if let Some(gate_node) = comp.nodes.last().or_else(|| comp.nodes.first()) {
                    let g = gate_node.trim();
                    if !g.is_empty() {
                        pwm_by_node.insert(g.to_string(), (freq, duty, phase));
                    }
                }
            }
        }

        // Collect signal names produced by controls[] and mcu[]
        let mut ctrl_or_mcu_signals: HashSet<&str> = HashSet::new();
        for c in &self.controls {
            if !c.out.trim().is_empty() {
                ctrl_or_mcu_signals.insert(c.out.trim());
            }
        }
        for m in &self.mcu {
            for sig in m.pins.values() {
                if !sig.trim().is_empty() {
                    ctrl_or_mcu_signals.insert(sig.trim());
                }
            }
        }

        // Collect electrical node names referenced by real electrical components (excluding switches' 3rd pin)
        let mut electrical_nodes: HashSet<&str> = HashSet::new();
        for comp in &self.electrical {
            if is_ui_only_type(&comp.comp_type) {
                continue;
            }
            let take_n = if matches!(comp.comp_type.as_str(), "MOSFET" | "IGBT" | "IdealSwitch") {
                2
            } else {
                comp.nodes.len()
            };
            for n in comp.nodes.iter().take(take_n) {
                let nt = n.trim();
                if !nt.is_empty() {
                    electrical_nodes.insert(nt);
                }
            }
        }

        // 3. Normalize electrical components into canonical esim-core types
        let mut core_electrical = Vec::with_capacity(self.electrical.len());
        for comp in &self.electrical {
            match comp.comp_type.as_str() {
                t if is_ui_only_type(t) => {
                    continue;
                }
                "CurrentProbe" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "CurrentProbe".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params: comp.params.clone(),
                    });
                }
                "MOSFET" | "IGBT" | "IdealSwitch" => {
                    let mut mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(2).cloned().collect();

                    let pwm_from_gate_id = comp
                        .gate
                        .as_deref()
                        .and_then(|g| pwm_by_id.get(g).copied());
                    let pwm_from_gate_node = comp
                        .nodes
                        .get(2)
                        .and_then(|rn| pwm_by_node.get(rn.trim()).copied());
                    let pwm = pwm_from_gate_id.or(pwm_from_gate_node);

                    let driven_by_ctrl_or_mcu = comp
                        .gate
                        .as_deref()
                        .map(str::trim)
                        .map(|g| ctrl_or_mcu_signals.contains(g))
                        .unwrap_or(false);

                    // Detect Electrical High-Z Gate (`#8 ก`):
                    // Gate pin (`nodes[2]` or `comp.gate`) is connected to a real electrical node
                    // and not driven by a PWMGate / ControlGraph / MCU signal.
                    if pwm.is_none() && !driven_by_ctrl_or_mcu {
                        let elec_gate_node = comp
                            .nodes
                            .get(2)
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty() && electrical_nodes.contains(*s))
                            .or_else(|| {
                                comp.gate
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty() && electrical_nodes.contains(*s))
                            });
                        if let Some(gnode) = elec_gate_node {
                            mapped_nodes.push(gnode.to_string());
                        }
                    }

                    let r_on = comp.param_f64(&["r_on", "Ron", "ron"]).unwrap_or(1e-3);
                    let r_off = comp.param_f64(&["r_off", "Roff", "roff"]).unwrap_or(1e6);

                    let (freq, duty, phase) = if let Some((f, d, p)) = pwm {
                        (f, d, p)
                    } else {
                        let d = comp.param_f64(&["duty", "Duty"]).unwrap_or(0.0);
                        let f = comp.param_f64(&["freq", "Freq"]).unwrap_or(0.0);
                        let p = comp.param_f64(&["phase", "Phase"]).unwrap_or(0.0);
                        (f, d, p)
                    };

                    let mut params = BTreeMap::new();
                    params.insert("r_on".to_string(), ParamValue::Number(r_on));
                    params.insert("r_off".to_string(), ParamValue::Number(r_off));
                    params.insert("freq".to_string(), ParamValue::Number(freq));
                    params.insert("duty".to_string(), ParamValue::Number(duty));
                    params.insert("phase".to_string(), ParamValue::Number(phase));
                    if let Some(v_th) = comp.param_f64(&["v_th", "Vth", "vth", "v_gs_th"]) {
                        params.insert("v_th".to_string(), ParamValue::Number(v_th));
                    }
                    // Preserve Model Level 2 parameters for switches/MOSFET/IGBT
                    for k in [
                        "model_level",
                        "r_snubber",
                        "v_ce_sat",
                        "v_f_body",
                        "v_f_diode",
                        "c_iss",
                        "c_oss",
                        "c_rss",
                        "t_on",
                        "t_off",
                        "t_tail",
                        "r_on_tempco",
                    ] {
                        if let Some(v) = comp.param_f64(&[k]) {
                            params.insert(k.to_string(), ParamValue::Number(v));
                        }
                    }

                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "IdealSwitch".to_string(),
                        nodes: mapped_nodes,
                        gate: comp.gate.clone(),
                        params,
                    });
                }
                "IdealDiode" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    let mut params = BTreeMap::new();
                    params.insert(
                        "v_f".to_string(),
                        ParamValue::Number(comp.param_f64(&["v_f", "Vf", "vf"]).unwrap_or(0.0)),
                    );
                    if let Some(ron) = comp.param_f64(&["r_on", "Ron", "ron"]) {
                        params.insert("r_on".to_string(), ParamValue::Number(ron));
                    }
                    if let Some(roff) = comp.param_f64(&["r_off", "Roff", "roff"]) {
                        params.insert("r_off".to_string(), ParamValue::Number(roff));
                    }
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "IdealDiode".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "DCSource" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    let mut params = BTreeMap::new();
                    if let Some(v) = comp.param_f64(&["v", "V"]) {
                        params.insert("v".to_string(), ParamValue::Number(v));
                    }
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "DCSource".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "ACSource" | "ACVoltageSource" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    let mut params = BTreeMap::new();
                    let v_amp = comp
                        .param_f64(&["v_amp", "V_amp", "Vpk", "vpk", "amp", "Amp", "v_peak", "v", "V"])
                        .or_else(|| {
                            comp.param_f64(&["v_rms", "V_rms", "vrms"])
                                .map(|rms| rms * std::f64::consts::SQRT_2)
                        })
                        .unwrap_or(10.0);
                    let freq = comp.param_f64(&["freq", "Freq", "f"]).unwrap_or(50.0);
                    let phase_deg = comp
                        .param_f64(&["phase_deg", "phase", "Phase"])
                        .unwrap_or(0.0);
                    let offset = comp
                        .param_f64(&["offset", "v_dc", "dc", "DC"])
                        .unwrap_or(0.0);
                    params.insert("v_amp".to_string(), ParamValue::Number(v_amp));
                    params.insert("freq".to_string(), ParamValue::Number(freq));
                    params.insert("phase_deg".to_string(), ParamValue::Number(phase_deg));
                    params.insert("offset".to_string(), ParamValue::Number(offset));
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "ACSource".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "PulseVoltageSource" | "SquareVoltageSource" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    let mut params = BTreeMap::new();
                    params.insert(
                        "v_low".to_string(),
                        ParamValue::Number(
                            comp.param_f64(&["v_low", "V_low", "vlow"]).unwrap_or(0.0),
                        ),
                    );
                    params.insert(
                        "v_high".to_string(),
                        ParamValue::Number(
                            comp.param_f64(&["v_high", "V_high", "vhigh"])
                                .unwrap_or(12.0),
                        ),
                    );
                    params.insert(
                        "freq".to_string(),
                        ParamValue::Number(
                            comp.param_f64(&["freq", "Freq"]).unwrap_or(20_000.0),
                        ),
                    );
                    params.insert(
                        "duty".to_string(),
                        ParamValue::Number(comp.param_f64(&["duty", "Duty"]).unwrap_or(0.5)),
                    );
                    let phase = comp
                        .param_f64(&["phase", "Phase"])
                        .or_else(|| comp.param_f64(&["delay", "Delay"]).map(|d| -d))
                        .unwrap_or(0.0);
                    params.insert("phase".to_string(), ParamValue::Number(phase));
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "PulseVoltageSource".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "Resistor" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    let mut params = BTreeMap::new();
                    if let Some(r) = comp.param_f64(&["r", "R"]) {
                        params.insert("r".to_string(), ParamValue::Number(r));
                    }
                    for k in ["model_level", "tempco", "r_th", "t_amb"] {
                        if let Some(v) = comp.param_f64(&[k]) {
                            params.insert(k.to_string(), ParamValue::Number(v));
                        }
                    }
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "Resistor".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "Inductor" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    let mut params = BTreeMap::new();
                    if let Some(l) = comp.param_f64(&["l", "L"]) {
                        params.insert("l".to_string(), ParamValue::Number(l));
                    }
                    if let Some(i_init) = comp.param_f64(&["i_init", "I_init", "i_0", "I_0"]) {
                        params.insert("i_init".to_string(), ParamValue::Number(i_init));
                    }
                    for k in ["model_level", "dcr", "i_sat", "c_p", "core_loss_k"] {
                        if let Some(v) = comp.param_f64(&[k]) {
                            params.insert(k.to_string(), ParamValue::Number(v));
                        }
                    }
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "Inductor".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "Capacitor" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(2).cloned().collect();
                    let mut params = BTreeMap::new();
                    if let Some(c) = comp.param_f64(&["c", "C"]) {
                        params.insert("c".to_string(), ParamValue::Number(c));
                    }
                    if let Some(v_init) = comp.param_f64(&["v_init", "V_init", "v_0", "V_0"]) {
                        params.insert("v_init".to_string(), ParamValue::Number(v_init));
                    }
                    for k in ["model_level", "esr", "esl", "r_leak", "dc_bias_k"] {
                        if let Some(v) = comp.param_f64(&[k]) {
                            params.insert(k.to_string(), ParamValue::Number(v));
                        }
                    }
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "Capacitor".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "IsolatedGround" | "GNDn" => {
                    let net_node = comp
                        .nodes
                        .first()
                        .cloned()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| comp.param_str(&["net", "Net"]).map(ToString::to_string))
                        .unwrap_or_else(|| "gnd1".to_string());
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "IsolatedGround".to_string(),
                        nodes: vec![net_node],
                        gate: None,
                        params: comp.params.clone(),
                    });
                }
                "SCR" | "Thyristor" => {
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "Thyristor".to_string(),
                        nodes: comp.nodes.clone(),
                        gate: comp.gate.clone(),
                        params: comp.params.clone(),
                    });
                }
                "Ground" => {
                    let mapped_nodes: Vec<String> = comp.nodes.iter().take(1).cloned().collect();
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "Ground".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params: BTreeMap::new(),
                    });
                }
                "IM" | "InductionMotor" => {
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "InductionMotor".to_string(),
                        nodes: comp.nodes.clone(),
                        gate: comp.gate.clone(),
                        params: comp.params.clone(),
                    });
                }
                "PMSM" | "BLDC" | "Transformer" => {
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: comp.comp_type.clone(),
                        nodes: comp.nodes.clone(),
                        gate: comp.gate.clone(),
                        params: comp.params.clone(),
                    });
                }
                _ => {
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: comp.comp_type.clone(),
                        nodes: comp.nodes.clone(),
                        gate: comp.gate.clone(),
                        params: comp.params.clone(),
                    });
                }
            }
        }

        let canonical_controls: Vec<ControlBlockDef> = self
            .controls
            .iter()
            .map(|c| {
                let norm_type = match c.block_type.as_str() {
                    "Const" | "Constant" => "Constant",
                    "Sum" | "Adder" | "Add" => "Sum",
                    "Subtract" | "Sub" => "Subtract",
                    "Multiply" | "Mul" => "Multiply",
                    "Divide" | "Div" => "Divide",
                    "Differentiator" | "Diff" => "Differentiator",
                    "Limiter" | "Clamp" | "Saturation" => "Limiter",
                    "LowPassFilter" | "LPF" => "LowPassFilter",
                    "Multiplexer" | "Mux" => "Multiplexer",
                    "Gain" => "Gain",
                    "Integrator" | "Int" => "Integrator",
                    "PI" | "PIController" => "PI",
                    "Comp" | "Comparator" => "Comparator",
                    "PWM" | "Carrier" | "PWMBlock" => "PWM",
                    "Sine" | "SineSource" => "SineSource",
                    "PLL" | "SRF_PLL" => "PLL",
                    "ClarkePark" | "abc2dq" | "Park" => "ClarkePark",
                    "InvPark" | "dq2abc" | "InvClarkePark" => "InvPark",
                    "CustomBlock" | "Custom" | "Expr" => "CustomBlock",
                    other => other,
                };
                ControlBlockDef {
                    id: c.id.clone(),
                    block_type: norm_type.to_string(),
                    inputs: c.inputs.clone(),
                    out: c.out.clone(),
                    params: c.params.clone(),
                }
            })
            .collect();

        CircuitFile {
            schema_version: self.schema_version.clone(),
            simulation,
            electrical: core_electrical,
            controls: canonical_controls,
            mcu: self.mcu.clone(),
            layout: self.layout.clone(),
            probes: self.probes.clone(),
        }
    }
}
