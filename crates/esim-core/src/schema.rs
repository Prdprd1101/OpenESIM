use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A component parameter value supporting both numbers (`100e-6`) and strings
/// (`"100u"`, `"470uF"`, `"V(vout)"`, `"backward_euler"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Number(f64),
    Text(String),
}

impl ParamValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            ParamValue::Number(v) => Some(*v),
            ParamValue::Text(s) => parse_engineering_value(s).ok(),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            ParamValue::Text(s) => Some(s.as_str()),
            ParamValue::Number(_) => None,
        }
    }
}

impl From<f64> for ParamValue {
    fn from(v: f64) -> Self {
        ParamValue::Number(v)
    }
}

impl From<&str> for ParamValue {
    fn from(s: &str) -> Self {
        ParamValue::Text(s.to_string())
    }
}

impl From<String> for ParamValue {
    fn from(s: String) -> Self {
        ParamValue::Text(s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlBlockDef {
    pub id: String,
    #[serde(rename = "type")]
    pub block_type: String,
    #[serde(rename = "in", default)]
    pub inputs: Vec<String>,
    pub out: String,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

impl ControlBlockDef {
    pub fn param_f64(&self, keys: &[&str]) -> Option<f64> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(num) = val.as_f64() {
                    return Some(num);
                }
            }
        }
        None
    }

    pub fn param_str(&self, keys: &[&str]) -> Option<&str> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(s) = val.as_str() {
                    return Some(s);
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircuitFile {
    pub schema_version: String,
    pub simulation: SimulationConfig,
    #[serde(default)]
    pub electrical: Vec<ElectricalComponent>,
    #[serde(default)]
    pub controls: Vec<ControlBlockDef>,
    #[serde(default)]
    pub mcu: Vec<McuBlock>,
    /// Preserve-on-Pass-Through: Layout is always preserved untouched during round-trip.
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub probes: Vec<String>,
}

impl CircuitFile {
    /// Update a parameter on an electrical or control component by ID without touching `layout`.
    pub fn set_component_param(
        &mut self,
        comp_id: &str,
        param: &str,
        value: f64,
    ) -> Result<(), String> {
        if let Some(comp) = self.electrical.iter_mut().find(|c| c.id == comp_id) {
            comp.params
                .insert(param.to_string(), ParamValue::Number(value));
            return Ok(());
        }
        if let Some(ctrl) = self.controls.iter_mut().find(|c| c.id == comp_id) {
            ctrl.params
                .insert(param.to_string(), ParamValue::Number(value));
            return Ok(());
        }
        Err(format!("Component or control block '{}' not found", comp_id))
    }

    /// Append a control block without modifying `layout` (allows Frontend `auto_layout.ts` to place it).
    pub fn add_control_block(&mut self, block: ControlBlockDef) {
        if let Some(existing) = self.controls.iter_mut().find(|c| c.id == block.id) {
            *existing = block;
        } else {
            self.controls.push(block);
        }
    }

    /// Build a non-destructive canonical `CircuitFile` ready for linting and MNA simulation:
    /// - Applies `SimControl` (`dt`, `T_total`, `Solver`) to `simulation` if present.
    /// - Merges `CurrentProbe` two-pin nodes (ideal 0-ohm ammeter).
    /// - Transfers `PWMGate` (`Freq`/`Duty`/`Phase`) to `MOSFET`/`IGBT`/`IdealSwitch`
    ///   (switches without a connected `PWMGate` or explicit `duty` default to `duty = 0.0`, OFF).
    /// - Normalizes `MOSFET`/`IGBT` -> `IdealSwitch` and parameter key casing (`R`->`r`, `Ron`->`r_on`, etc.).
    /// - Strips UI-only blocks (`SimControl`, `VoltageProbe`, `DiffVoltageProbe`, `CurrentProbe`, `PWMGate`, `NetLabel`).
    pub fn canonicalize_for_simulation(&self) -> CircuitFile {
        let mut simulation = self.simulation.clone();

        // 1. Apply SimControl overrides if present
        for comp in &self.electrical {
            if comp.comp_type == "SimControl" {
                if let Some(dt) = comp.param_f64(&["dt", "dt_max", "DT"]) {
                    simulation.dt_max = dt;
                }
                if let Some(t_stop) = comp.param_f64(&["T_total", "t_total", "t_stop", "T_stop"]) {
                    simulation.t_stop = t_stop;
                }
                if let Some(solver) = comp.param_str(&["Solver", "solver"]) {
                    if !solver.trim().is_empty() {
                        simulation.solver = solver.trim().to_string();
                    }
                }
            }
        }

        // 2. Collect CurrentProbe node aliases (ideal 0-ohm ammeter)
        let node_alias = self.build_current_probe_aliases();
        let resolve_node = |n: &str| -> String { resolve_alias(&node_alias, n) };

        // 3. Collect open-loop PWMGate parameters by component ID and by output node name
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
                    let resolved = resolve_node(gate_node);
                    if !resolved.is_empty() {
                        pwm_by_node.insert(resolved, (freq, duty, phase));
                    }
                }
            }
        }

        // 4. Normalize electrical components into canonical esim-core types
        let mut core_electrical = Vec::with_capacity(self.electrical.len());
        for comp in &self.electrical {
            match comp.comp_type.as_str() {
                "SimControl"
                | "VoltageProbe"
                | "DiffVoltageProbe"
                | "V-Diff"
                | "DiffProbe"
                | "CurrentProbe"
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
                | "MCU" => {
                    continue;
                }
                "MOSFET" | "IGBT" | "IdealSwitch" => {
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(2).map(|n| resolve_node(n)).collect();

                    // Look up PWMGate via `comp.gate` ID or via 3rd pin (gate node)
                    let pwm_from_gate_id = comp
                        .gate
                        .as_deref()
                        .and_then(|g| pwm_by_id.get(g).copied());
                    let pwm_from_gate_node = comp
                        .nodes
                        .get(2)
                        .map(|n| resolve_node(n))
                        .and_then(|rn| pwm_by_node.get(&rn).copied());
                    let pwm = pwm_from_gate_id.or(pwm_from_gate_node);

                    let r_on = comp.param_f64(&["r_on", "Ron", "ron"]).unwrap_or(1e-3);
                    let r_off = comp.param_f64(&["r_off", "Roff", "roff"]).unwrap_or(1e6);

                    // Phase 1.1: Default duty = 0.0 (OFF) and freq = 0.0 when no PWMGate or explicit duty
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

                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "IdealSwitch".to_string(),
                        nodes: mapped_nodes,
                        gate: comp.gate.clone(),
                        params,
                    });
                }
                "IdealDiode" => {
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(2).map(|n| resolve_node(n)).collect();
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
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(2).map(|n| resolve_node(n)).collect();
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
                "Resistor" => {
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(2).map(|n| resolve_node(n)).collect();
                    let mut params = BTreeMap::new();
                    if let Some(r) = comp.param_f64(&["r", "R"]) {
                        params.insert("r".to_string(), ParamValue::Number(r));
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
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(2).map(|n| resolve_node(n)).collect();
                    let mut params = BTreeMap::new();
                    if let Some(l) = comp.param_f64(&["l", "L"]) {
                        params.insert("l".to_string(), ParamValue::Number(l));
                    }
                    if let Some(i_init) = comp.param_f64(&["i_init", "I_init"]) {
                        params.insert("i_init".to_string(), ParamValue::Number(i_init));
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
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(2).map(|n| resolve_node(n)).collect();
                    let mut params = BTreeMap::new();
                    if let Some(c) = comp.param_f64(&["c", "C"]) {
                        params.insert("c".to_string(), ParamValue::Number(c));
                    }
                    if let Some(v_init) = comp.param_f64(&["v_init", "V_init"]) {
                        params.insert("v_init".to_string(), ParamValue::Number(v_init));
                    }
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "Capacitor".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params,
                    });
                }
                "Ground" => {
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().take(1).map(|n| resolve_node(n)).collect();
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: "Ground".to_string(),
                        nodes: mapped_nodes,
                        gate: None,
                        params: BTreeMap::new(),
                    });
                }
                _ => {
                    let mapped_nodes: Vec<String> =
                        comp.nodes.iter().map(|n| resolve_node(n)).collect();
                    core_electrical.push(ElectricalComponent {
                        id: comp.id.clone(),
                        comp_type: comp.comp_type.clone(),
                        nodes: mapped_nodes,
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
                    "Sum" | "Adder" => "Sum",
                    "Gain" => "Gain",
                    "Integrator" | "Int" => "Integrator",
                    "PI" | "PIController" => "PI",
                    "Comp" | "Comparator" => "Comparator",
                    "PWM" | "Carrier" | "PWMBlock" => "PWM",
                    "Sine" | "SineSource" => "SineSource",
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

    /// Resolve measured probe signals `(display_name, core_signal_key)` from
    /// `VoltageProbe` / `DiffVoltageProbe` / `CurrentProbe` blocks and `probes[]` so `esim-cli`
    /// and `apps/esim-desktop` share one canonical probe list.
    pub fn resolved_probe_signals(&self) -> Vec<(String, String)> {
        let node_alias = self.build_current_probe_aliases();
        let resolve_node = |n: &str| -> String { resolve_alias(&node_alias, n) };

        let mut out: Vec<(String, String)> = Vec::new();
        let mut seen_keys: HashSet<String> = HashSet::new();

        // 1. Explicit VoltageProbe / DiffVoltageProbe / CurrentProbe blocks on the schematic
        for comp in &self.electrical {
            match comp.comp_type.as_str() {
                "VoltageProbe" => {
                    if let Some(raw_node) = comp.nodes.first() {
                        let node = resolve_node(raw_node);
                        let label = comp
                            .param_str(&["Name", "name", "Label", "label"])
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("V({})", node));
                        if seen_keys.insert(node.clone()) {
                            out.push((label, node));
                        }
                    }
                }
                t if is_diff_voltage_probe_type(t) => {
                    if comp.nodes.len() >= 2 {
                        let pos_raw = comp.nodes[0].trim();
                        let neg_raw = comp.nodes[1].trim();
                        if !pos_raw.is_empty() && !neg_raw.is_empty() {
                            let pos_node = resolve_node(pos_raw);
                            let neg_node = resolve_node(neg_raw);
                            let label = comp
                                .param_str(&["Name", "name", "Label", "label"])
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| format!("V({},{})", pos_node, neg_node));
                            let core_key = format!("diff:{}", comp.id);
                            if seen_keys.insert(core_key.clone()) {
                                out.push((label, core_key));
                            }
                        }
                    }
                }
                "CurrentProbe" => {
                    let label = comp
                        .param_str(&["Name", "name", "Label", "label"])
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("I({})", comp.id));

                    // Prefer explicit `I(<comp_id>)` label, otherwise find component connected to pin 0
                    let target_signal = parse_current_probe_label(&label).or_else(|| {
                        comp.nodes.first().and_then(|pin0| {
                            self.electrical
                                .iter()
                                .find(|other| {
                                    other.id != comp.id
                                        && !is_diff_voltage_probe_type(&other.comp_type)
                                        && !matches!(
                                            other.comp_type.as_str(),
                                            "CurrentProbe"
                                                | "VoltageProbe"
                                                | "SimControl"
                                                | "PWMGate"
                                                | "NetLabel"
                                                | "Ground"
                                        )
                                        && other.nodes.iter().any(|n| n == pin0)
                                })
                                .map(|other| format!("{}.i", other.id))
                        })
                    });

                    if let Some(sig_key) = target_signal {
                        if seen_keys.insert(sig_key.clone()) {
                            out.push((label, sig_key));
                        }
                    }
                }
                _ => {}
            }
        }

        // 2. Fallback to `probes[]` array when no schematic probe blocks are present
        if out.is_empty() {
            for p in &self.probes {
                let trimmed = p.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let (label, sig_key) = if let Some(inner) = strip_call_syntax(trimmed, "V") {
                    if let Some((pos, neg)) = inner.split_once(',') {
                        let pos_t = pos.trim();
                        let neg_t = neg.trim();
                        if !pos_t.is_empty() && !neg_t.is_empty() {
                            let pos_r = resolve_node(pos_t);
                            let neg_r = resolve_node(neg_t);
                            (trimmed.to_string(), format!("diff:{},{}", pos_r, neg_r))
                        } else {
                            (trimmed.to_string(), resolve_node(inner))
                        }
                    } else {
                        (trimmed.to_string(), resolve_node(inner))
                    }
                } else if let Some(inner) = strip_call_syntax(trimmed, "I") {
                    (trimmed.to_string(), format!("{}.i", inner))
                } else {
                    (trimmed.to_string(), resolve_node(trimmed))
                };

                if seen_keys.insert(sig_key.clone()) {
                    out.push((label, sig_key));
                }
            }
        }

        out
    }

    /// Return `(core_key, resolved_pos_node, resolved_neg_node)` for every active differential
    /// voltage probe (explicit `DiffVoltageProbe` blocks, or `V(a,b)` entries in `probes[]` when
    /// no schematic probe blocks are present).
    pub fn diff_probe_node_pairs(&self) -> Vec<(String, String, String)> {
        let node_alias = self.build_current_probe_aliases();
        let resolve_node = |n: &str| -> String { resolve_alias(&node_alias, n) };

        let mut pairs = Vec::new();
        let mut seen_keys = HashSet::new();
        let mut has_explicit_probe = false;

        for comp in &self.electrical {
            if matches!(comp.comp_type.as_str(), "VoltageProbe" | "CurrentProbe") {
                has_explicit_probe = true;
            } else if is_diff_voltage_probe_type(&comp.comp_type) {
                has_explicit_probe = true;
                if comp.nodes.len() >= 2 {
                    let pos_raw = comp.nodes[0].trim();
                    let neg_raw = comp.nodes[1].trim();
                    if !pos_raw.is_empty() && !neg_raw.is_empty() {
                        let key = format!("diff:{}", comp.id);
                        if seen_keys.insert(key.clone()) {
                            pairs.push((key, resolve_node(pos_raw), resolve_node(neg_raw)));
                        }
                    }
                }
            }
        }

        if !has_explicit_probe {
            for p in &self.probes {
                if let Some(inner) = strip_call_syntax(p.trim(), "V") {
                    if let Some((pos, neg)) = inner.split_once(',') {
                        let pos_t = pos.trim();
                        let neg_t = neg.trim();
                        if !pos_t.is_empty() && !neg_t.is_empty() {
                            let pos_r = resolve_node(pos_t);
                            let neg_r = resolve_node(neg_t);
                            let key = format!("diff:{},{}", pos_r, neg_r);
                            if seen_keys.insert(key.clone()) {
                                pairs.push((key, pos_r, neg_r));
                            }
                        }
                    }
                }
            }
        }

        pairs
    }

    fn build_current_probe_aliases(&self) -> HashMap<String, String> {
        let mut alias = HashMap::new();
        for comp in &self.electrical {
            if comp.comp_type == "CurrentProbe" && comp.nodes.len() >= 2 {
                let n0 = &comp.nodes[0];
                let n1 = &comp.nodes[1];
                if n0 != n1 {
                    if is_ground_name(n0) {
                        alias.insert(n1.clone(), n0.clone());
                    } else {
                        alias.insert(n0.clone(), n1.clone());
                    }
                }
            }
        }
        alias
    }
}

pub fn is_diff_voltage_probe_type(comp_type: &str) -> bool {
    matches!(comp_type, "DiffVoltageProbe" | "V-Diff" | "DiffProbe")
}

fn is_ground_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("gnd") || name == "0"
}

fn resolve_alias(alias: &HashMap<String, String>, node: &str) -> String {
    let mut cur = node;
    let mut visited = HashSet::new();
    while let Some(next) = alias.get(cur) {
        if !visited.insert(cur) {
            break;
        }
        cur = next.as_str();
    }
    cur.to_string()
}

fn strip_call_syntax<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(prefix)?;
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?.trim();
    if inner.is_empty() {
        None
    } else {
        Some(inner)
    }
}

fn parse_current_probe_label(label: &str) -> Option<String> {
    strip_call_syntax(label.trim(), "I").map(|comp_id| format!("{}.i", comp_id))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub dt_max: f64,
    pub t_stop: f64,
    #[serde(default = "default_solver")]
    pub solver: String,
}

fn default_solver() -> String {
    "backward_euler".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElectricalComponent {
    pub id: String,
    #[serde(rename = "type")]
    pub comp_type: String,
    pub nodes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

impl ElectricalComponent {
    /// Look up the first matching parameter key as `f64` (parsing engineering strings if needed).
    pub fn param_f64(&self, keys: &[&str]) -> Option<f64> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(num) = val.as_f64() {
                    return Some(num);
                }
            }
        }
        None
    }

    /// Look up the first matching parameter key as a string slice.
    pub fn param_str(&self, keys: &[&str]) -> Option<&str> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(s) = val.as_str() {
                    return Some(s);
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McuBlock {
    pub id: String,
    pub board: String,
    pub firmware: Option<String>,
    pub code: Option<String>,
    #[serde(default)]
    pub pins: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vref: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default = "default_grid_size")]
    pub grid_size: i32,
    #[serde(default)]
    pub components: BTreeMap<String, ComponentLayout>,
    #[serde(default)]
    pub wires: Vec<WireLayout>,
    #[serde(default)]
    pub labels: Vec<LabelLayout>,
}

fn default_grid_size() -> i32 {
    20
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentLayout {
    pub x: i32,
    pub y: i32,
    pub rot: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip_x: Option<bool>,
    #[serde(default)]
    pub display: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_offset: Option<[i32; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireLayout {
    pub id: String,
    pub node: String,
    pub points: Vec<[i32; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelLayout {
    pub id: String,
    pub node: String,
    pub x: i32,
    pub y: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rot: Option<i32>,
}

/// Parse a numeric string with optional engineering SI prefix and unit suffix
/// (e.g. "100u", "100uH", "470µF", "20kHz", "10", "1e-3", "2.2Meg", "10nF").
pub fn parse_engineering_value(raw: &str) -> Result<f64, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Empty parameter value".to_string());
    }
    if let Ok(v) = s.parse::<f64>() {
        return Ok(v);
    }

    let bytes = s.as_bytes();
    let mut idx = 0;
    if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
        idx += 1;
    }
    while idx < bytes.len() && (bytes[idx].is_ascii_digit() || bytes[idx] == b'.') {
        idx += 1;
    }
    if idx < bytes.len() && (bytes[idx] == b'e' || bytes[idx] == b'E') {
        let exp_start = idx;
        idx += 1;
        if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
            idx += 1;
        }
        let digit_start = idx;
        while idx < bytes.len() && bytes[idx].is_ascii_digit() {
            idx += 1;
        }
        if idx == digit_start {
            idx = exp_start;
        }
    }

    let num_part = &s[..idx];
    let suffix = s[idx..].trim();
    let base: f64 = num_part
        .parse()
        .map_err(|_| format!("Invalid numeric value: '{}'", raw))?;

    if suffix.is_empty() {
        return Ok(base);
    }

    let multiplier = if suffix.len() >= 3 && suffix[..3].eq_ignore_ascii_case("meg") {
        1e6
    } else if let Some(ch) = suffix.chars().next() {
        match ch {
            'f' => 1e-15,
            'p' => 1e-12,
            'n' => 1e-9,
            'u' | 'µ' | 'μ' => 1e-6,
            'm' => 1e-3,
            'k' | 'K' => 1e3,
            'M' => 1e6,
            'G' => 1e9,
            'T' => 1e12,
            'V' | 'v' | 'A' | 'a' | 'H' | 'h' | 'F' | 'Ω' | 's' | 'S' | 'W' | 'w' => 1.0,
            _ => {
                return Err(format!(
                    "Unrecognized engineering suffix '{}' in '{}'",
                    suffix, raw
                ))
            }
        }
    } else {
        1.0
    };

    Ok(base * multiplier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engineering_value_parsing() {
        assert!((parse_engineering_value("100u").unwrap() - 100e-6).abs() < 1e-12);
        assert!((parse_engineering_value("470uF").unwrap() - 470e-6).abs() < 1e-12);
        assert!((parse_engineering_value("20kHz").unwrap() - 20_000.0).abs() < 1e-9);
        assert!((parse_engineering_value("1m").unwrap() - 1e-3).abs() < 1e-12);
        assert!((parse_engineering_value("1M").unwrap() - 1e6).abs() < 1e-6);
        assert!((parse_engineering_value("2.2Meg").unwrap() - 2.2e6).abs() < 1e-6);
        assert!((parse_engineering_value("10n").unwrap() - 10e-9).abs() < 1e-15);
        assert!((parse_engineering_value("24V").unwrap() - 24.0).abs() < 1e-12);
        assert!((parse_engineering_value("1e-6").unwrap() - 1e-6).abs() < 1e-15);
    }

    #[test]
    fn test_preserve_layout_on_pass_through() {
        let raw = r#"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 1e-6, "t_stop": 0.005, "solver": "backward_euler" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": "24V" } },
            { "id": "R1", "type": "Resistor", "nodes": ["vin", "gnd"], "params": { "r": "10k" } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": {
            "grid_size": 20,
            "components": {
              "V1": { "x": 140, "y": 240, "rot": 0, "display": ["v"], "label_offset": [10, -15] },
              "R1": { "x": 300, "y": 240, "rot": 90, "flip_x": true, "display": ["r"] }
            },
            "wires": [
              { "id": "w1", "node": "vin", "points": [[140, 200], [140, 140], [300, 140]] }
            ],
            "labels": [
              { "id": "lb1", "node": "vin", "x": 200, "y": 140, "rot": 0 }
            ]
          },
          "probes": ["vin"]
        }"#;

        let mut circuit: CircuitFile = serde_json::from_str(raw).unwrap();
        let original_layout = circuit.layout.clone();

        // Simulate AI editing an electrical parameter
        circuit.set_component_param("R1", "r", 4.7).unwrap();

        let serialized = serde_json::to_string_pretty(&circuit).unwrap();
        let reloaded: CircuitFile = serde_json::from_str(&serialized).unwrap();

        assert_eq!(reloaded.layout, original_layout);
        assert_eq!(
            reloaded.layout.components["V1"].label_offset,
            Some([10, -15])
        );
        assert!((reloaded.electrical[1].param_f64(&["r"]).unwrap() - 4.7).abs() < 1e-12);
        assert!((reloaded.electrical[0].param_f64(&["v"]).unwrap() - 24.0).abs() < 1e-12);
    }
}
