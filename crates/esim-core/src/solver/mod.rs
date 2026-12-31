//! MNA Matrix Builder + Backward Euler / TR-BDF2 + Event Queue + LU Cache Solver (Phase 2).

pub mod events;
pub mod mna;

use crate::components::active::{
    Bjt, BjtParams, OpAmp, Optocoupler, Relay, RelayParams, Thyristor, VoltageRegulator,
    ZenerDiode,
};
use crate::components::mechanical::MechanicalShaftNetwork;
use crate::components::motors::{
    BldcMotor, BldcParams, DcMotor, DcMotorParams, InductionMotor, InductionMotorParams, PmsmMotor,
    PmsmParams, Transformer,
};
use crate::components::passive::{Capacitor, Inductor, IsolatedGround, Resistor};
use crate::components::sources::{
    AcSource, Ammeter, Battery, CurrentNoiseSource, DcCurrentSource, DcSource,
    MultiStepVoltageSource, PulseVoltageSource, PvPanel, PwmGate, SawtoothVoltageSource,
    VoltageNoiseSource,
};
use crate::components::switches::{IdealDiode, IdealSwitch, SwitchLevel2Params};
use crate::components::{Component, IntegrationStage, TR_BDF2_GAMMA};
use crate::controls::ControlGraph;
use crate::linter::lint_circuit_result_with_base_dir;
use crate::mcu::comm::SerialLogEntry;
#[cfg(not(target_arch = "wasm32"))]
use crate::mcu::McuRuntime;
use crate::schema::{CircuitFile, ElectricalComponent};
use crate::solver::events::EventQueue;
use crate::solver::mna::{LuCache, MnaSolution, MnaSystem, NodeMap, SolverError};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

const MAX_PWL_ITERS: usize = 20;
const MAX_STEP_HALVING_LEVELS: usize = 3;
const MAX_WARNINGS: usize = 32;

/// Binary-ready simulation output (`time: Vec<f64>`, `signals: BTreeMap<String, Vec<f32>>`).
#[derive(Debug, Clone)]
pub struct SimulationResult {
    pub time: Vec<f64>,
    pub signals: BTreeMap<String, Vec<f32>>,
    pub elapsed_ms: u128,
    pub lu_cache_hits: usize,
    pub lu_cache_misses: usize,
    pub warnings: Vec<String>,
    pub serial_logs: Vec<SerialLogEntry>,
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub stop_flag: Option<Arc<AtomicBool>>,
    pub timeout: Option<Duration>,
    /// Enable LU Factorization Cache (default `true`).
    pub use_lu_cache: bool,
    /// Directory of the `.esim.json` file for resolving relative external `mcu[].firmware` paths.
    pub base_dir: Option<PathBuf>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            stop_flag: None,
            timeout: None,
            use_lu_cache: true,
            base_dir: None,
        }
    }
}

/// Run MNA transient simulation (Backward Euler or TR-BDF2) with default options.
pub fn run_simulation(circuit: &CircuitFile) -> Result<SimulationResult, SolverError> {
    run_simulation_with_options(circuit, &RunOptions::default())
}

/// Run MNA transient simulation with Stop Guard, Timeout Guard, Event Queue, and LU Cache.
pub fn run_simulation_with_options(
    circuit: &CircuitFile,
    options: &RunOptions,
) -> Result<SimulationResult, SolverError> {
    #[cfg(not(target_arch = "wasm32"))]
    let start_instant = Instant::now();

    // 1. Canonicalize UI aliases/probes/PWMGate/SimControl non-destructively and lint
    let canonical = circuit.canonicalize_for_simulation();
    let lint = lint_circuit_result_with_base_dir(&canonical, options.base_dir.as_deref());
    if !lint.valid {
        let err_count = lint
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .count();
        return Err(SolverError::LintFailed(err_count));
    }

    // 2. Build ControlGraph (Topological Sort) & compile/load MCU C/C++ SIL Runtimes
    let mut control_graph = ControlGraph::from_defs(&canonical.controls)
        .map_err(|e| SolverError::ControlError(e.to_string()))?;

    #[cfg(target_arch = "wasm32")]
    if !canonical.mcu.is_empty() {
        return Err(SolverError::McuCompileFailed(vec![
            crate::linter::LintDiagnostic {
                code: "MCU_DESKTOP_REQUIRED".to_string(),
                severity: "error".to_string(),
                message: "MCU C/C++ compilation requires Desktop Native app.".to_string(),
                target_type: "mcu".to_string(),
                target_id: canonical.mcu.first().map(|m| m.id.clone()),
                node: None,
                line: None,
            },
        ]));
    }

    #[cfg(not(target_arch = "wasm32"))]
    let mut mcu_runtimes: Vec<McuRuntime> = Vec::with_capacity(canonical.mcu.len());
    let mut mcu_output_signals: HashSet<String> = HashSet::new();
    #[cfg(not(target_arch = "wasm32"))]
    for mcu_block in &canonical.mcu {
        let rt = McuRuntime::from_block(mcu_block, options.base_dir.as_deref())
            .map_err(SolverError::McuCompileFailed)?;
        for sig in rt.output_signal_names() {
            mcu_output_signals.insert(sig);
        }
        mcu_runtimes.push(rt);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = &mut mcu_output_signals;

    // 3. Build node map and native electrical components
    let mut node_map = NodeMap::new();
    let mut components: Vec<Box<dyn Component>> = Vec::with_capacity(canonical.electrical.len());

    for elem in &canonical.electrical {
        match elem.comp_type.as_str() {
            "Ground" => {}
            "IsolatedGround" => {
                let n = elem
                    .nodes
                    .first()
                    .and_then(|s| node_map.get_or_insert_node(s));
                components.push(Box::new(IsolatedGround::new(elem.id.clone(), n)));
            }
            "Resistor" => {
                let (na, nb) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let r = req_param(elem, &["r", "R"])?;
                let mut res = Resistor::new(elem.id.clone(), na, nb, r);
                if elem.param_f64(&["model_level"]).unwrap_or(1.0) >= 1.5 {
                    let tempco = elem.param_f64(&["tempco"]).unwrap_or(0.0);
                    let r_th = elem.param_f64(&["r_th"]).unwrap_or(0.0);
                    let t_amb = elem.param_f64(&["t_amb"]).unwrap_or(25.0);
                    res = res.with_level2(tempco, r_th, t_amb);
                }
                components.push(Box::new(res));
            }
            "Capacitor" => {
                let (na, nb) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let c = req_param(elem, &["c", "C"])?;
                let v_init = elem.param_f64(&["v_init", "V_init", "v_0"]).unwrap_or(0.0);
                let mut cap = Capacitor::new(elem.id.clone(), na, nb, c, v_init);
                if elem.param_f64(&["model_level"]).unwrap_or(1.0) >= 1.5 {
                    let esr = elem.param_f64(&["esr"]).unwrap_or(0.0);
                    let esl = elem.param_f64(&["esl"]).unwrap_or(0.0);
                    let r_leak = elem.param_f64(&["r_leak"]).unwrap_or(0.0);
                    let dc_bias_k = elem.param_f64(&["dc_bias_k"]).unwrap_or(0.0);
                    cap = cap.with_level2(esr, esl, r_leak, dc_bias_k);
                }
                components.push(Box::new(cap));
            }
            "Inductor" => {
                let (na, nb) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let l = req_param(elem, &["l", "L"])?;
                let i_init = elem.param_f64(&["i_init", "I_init", "i_0"]).unwrap_or(0.0);
                let mut ind = Inductor::new(elem.id.clone(), na, nb, l, i_init);
                if elem.param_f64(&["model_level"]).unwrap_or(1.0) >= 1.5 {
                    let dcr = elem.param_f64(&["dcr"]).unwrap_or(0.0);
                    let i_sat = elem.param_f64(&["i_sat"]).unwrap_or(0.0);
                    let c_p = elem.param_f64(&["c_p"]).unwrap_or(0.0);
                    ind = ind.with_level2(dcr, i_sat, c_p);
                }
                components.push(Box::new(ind));
            }
            "DCSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v = req_param(elem, &["v", "V"])?;
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(DcSource::new(
                    elem.id.clone(),
                    np,
                    nn,
                    v,
                    branch_idx,
                )));
            }
            "ACSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_amp = elem
                    .param_f64(&["v_amp", "V_amp", "Vpk", "vpk", "amp", "Amp", "v_peak", "v", "V"])
                    .or_else(|| {
                        elem.param_f64(&["v_rms", "V_rms", "vrms"])
                            .map(|rms| rms * std::f64::consts::SQRT_2)
                    })
                    .unwrap_or(10.0);
                let freq = elem.param_f64(&["freq", "Freq", "f"]).unwrap_or(50.0);
                let phase_deg = elem
                    .param_f64(&["phase_deg", "phase", "Phase"])
                    .unwrap_or(0.0);
                let offset = elem
                    .param_f64(&["offset", "v_dc", "dc", "DC"])
                    .unwrap_or(0.0);
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(AcSource::new(
                    elem.id.clone(),
                    np,
                    nn,
                    v_amp,
                    freq,
                    phase_deg,
                    offset,
                    branch_idx,
                )));
            }
            "CurrentProbe" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(Ammeter::new(elem.id.clone(), np, nn, branch_idx)));
            }
            "PulseVoltageSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_low = elem.param_f64(&["v_low", "V_low", "vlow"]).unwrap_or(0.0);
                let v_high = elem.param_f64(&["v_high", "V_high", "vhigh"]).unwrap_or(12.0);
                let freq = elem.param_f64(&["freq", "Freq"]).unwrap_or(20_000.0);
                let duty = elem.param_f64(&["duty", "Duty"]).unwrap_or(0.5);
                let phase = elem.param_f64(&["phase", "Phase"]).unwrap_or(0.0);
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(PulseVoltageSource::new(
                    elem.id.clone(),
                    np,
                    nn,
                    v_low,
                    v_high,
                    freq,
                    duty,
                    phase,
                    branch_idx,
                )));
            }
            "IdealSwitch" => {
                let (na, nb) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let r_on = elem.param_f64(&["r_on", "Ron"]).unwrap_or(1e-3);
                let r_off = elem.param_f64(&["r_off", "Roff"]).unwrap_or(1e6);

                // Check if gate is wired to an electrical node (`nodes[2]` preserved by canonicalize)
                let elec_gate_node = elem
                    .nodes
                    .get(2)
                    .map(|g| node_map.get_or_insert_node(g));

                // Check if gate references a ControlGraph or MCU output signal (closed-loop)
                let control_gate_sig = if elec_gate_node.is_some() {
                    None
                } else {
                    elem.gate
                        .as_deref()
                        .filter(|g| control_graph.has_output(g) || mcu_output_signals.contains(*g))
                        .map(|g| g.to_string())
                };

                let gate = if elec_gate_node.is_some() || control_gate_sig.is_some() {
                    PwmGate::new(0.0, 0.0, 0.0)
                } else {
                    let duty = elem.param_f64(&["duty", "Duty"]).unwrap_or(0.0);
                    let freq = elem.param_f64(&["freq", "Freq"]).unwrap_or(0.0);
                    let phase = elem.param_f64(&["phase", "Phase"]).unwrap_or(0.0);
                    if duty <= 0.0 {
                        PwmGate::new(0.0, 0.0, 0.0)
                    } else {
                        PwmGate::new(freq, duty, phase)
                    }
                };

                let mut sw = IdealSwitch::new(
                    elem.id.clone(),
                    na,
                    nb,
                    r_on,
                    r_off,
                    gate,
                    control_gate_sig,
                );
                if let Some(n_gate) = elec_gate_node {
                    let v_th = elem
                        .param_f64(&["v_th", "Vth", "vth", "v_gs_th"])
                        .unwrap_or(2.5);
                    sw = sw.with_electrical_gate(n_gate, v_th);
                }
                if elem.param_f64(&["model_level"]).unwrap_or(1.0) >= 1.5 {
                    sw = sw.with_level2(SwitchLevel2Params {
                        r_snubber: elem.param_f64(&["r_snubber"]).unwrap_or(0.0),
                        v_ce_sat: elem.param_f64(&["v_ce_sat"]).unwrap_or(0.0),
                        v_f_body: elem
                            .param_f64(&["v_f_body", "v_f_diode"])
                            .unwrap_or(0.0),
                        c_oss: elem.param_f64(&["c_oss"]).unwrap_or(0.0),
                    });
                }
                components.push(Box::new(sw));
            }
            "SawtoothVoltageSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_amp = elem.param_f64(&["v_amp", "amp", "v"]).unwrap_or(10.0);
                let freq = elem.param_f64(&["freq", "Freq"]).unwrap_or(1000.0);
                let duty = elem.param_f64(&["duty", "Duty"]).unwrap_or(1.0);
                let offset = elem.param_f64(&["offset", "dc"]).unwrap_or(0.0);
                let half_mode = elem
                    .param_str(&["mode", "Mode"])
                    .map(|m| m.trim().eq_ignore_ascii_case("half"))
                    .unwrap_or(false);
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(SawtoothVoltageSource::new(
                    elem.id.clone(),
                    np,
                    nn,
                    v_amp,
                    freq,
                    duty,
                    offset,
                    half_mode,
                    branch_idx,
                )));
            }
            "MultiStepVoltageSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let spec = elem.param_str(&["steps", "Steps"]).unwrap_or("0:0");
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(MultiStepVoltageSource::new(
                    elem.id.clone(),
                    np,
                    nn,
                    spec,
                    branch_idx,
                )));
            }
            "VoltageNoiseSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_rms = elem.param_f64(&["v_rms", "V_rms"]).unwrap_or(0.1);
                let seed = elem.param_f64(&["seed", "Seed"]).unwrap_or(42.0) as u64;
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(VoltageNoiseSource::new(
                    elem.id.clone(),
                    np,
                    nn,
                    v_rms,
                    seed,
                    branch_idx,
                )));
            }
            "CurrentNoiseSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let i_rms = elem.param_f64(&["i_rms", "I_rms"]).unwrap_or(0.01);
                let seed = elem.param_f64(&["seed", "Seed"]).unwrap_or(42.0) as u64;
                components.push(Box::new(CurrentNoiseSource::new(
                    elem.id.clone(),
                    np,
                    nn,
                    i_rms,
                    seed,
                )));
            }
            "DCCurrentSource" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let i_dc = elem.param_f64(&["i_dc", "I_dc", "i", "I"]).unwrap_or(1.0);
                components.push(Box::new(DcCurrentSource::new(elem.id.clone(), np, nn, i_dc)));
            }
            "Relay" => {
                let [cp, cn, com, no] = four_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let nc = elem
                    .nodes
                    .get(4)
                    .and_then(|s| node_map.get_or_insert_node(s));
                let p = RelayParams {
                    model_level: elem.param_f64(&["model_level"]).unwrap_or(1.0).round() as u8,
                    v_coil_on: elem.param_f64(&["v_coil_on"]).unwrap_or(9.0),
                    v_coil_off: elem.param_f64(&["v_coil_off"]).unwrap_or(3.0),
                    r_on: elem.param_f64(&["r_on", "Ron"]).unwrap_or(1e-2),
                    r_off: elem.param_f64(&["r_off", "Roff"]).unwrap_or(1e6),
                    r_coil: elem.param_f64(&["r_coil"]).unwrap_or(100.0),
                    l_coil: elem.param_f64(&["l_coil"]).unwrap_or(0.0),
                    t_operate: elem.param_f64(&["t_operate"]).unwrap_or(0.0),
                    t_release: elem.param_f64(&["t_release"]).unwrap_or(0.0),
                };
                components.push(Box::new(Relay::new(elem.id.clone(), cp, cn, com, no, nc, p)));
            }
            "Thyristor" | "TRIAC" => {
                let [na, nk, ng] = three_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let is_triac = elem.comp_type == "TRIAC";
                let v_th = elem.param_f64(&["v_th", "Vth"]).unwrap_or(1.5);
                let i_hold = elem.param_f64(&["i_hold"]).unwrap_or(0.01);
                let v_f = elem.param_f64(&["v_f", "Vf"]).unwrap_or(0.7);
                let r_on = elem.param_f64(&["r_on", "Ron"]).unwrap_or(1e-2);
                let r_off = elem.param_f64(&["r_off", "Roff"]).unwrap_or(1e6);
                components.push(Box::new(Thyristor::new(
                    elem.id.clone(),
                    na,
                    nk,
                    ng,
                    is_triac,
                    v_th,
                    i_hold,
                    v_f,
                    r_on,
                    r_off,
                )));
            }
            "Optocoupler" => {
                let [la, lk, col, em] = four_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_f = elem.param_f64(&["v_f", "Vf"]).unwrap_or(1.2);
                let r_in = elem.param_f64(&["r_in"]).unwrap_or(50.0);
                let ctr = elem.param_f64(&["ctr", "CTR"]).unwrap_or(1.0);
                let r_on = elem.param_f64(&["r_on", "Ron"]).unwrap_or(10.0);
                let r_off = elem.param_f64(&["r_off", "Roff"]).unwrap_or(1e6);
                components.push(Box::new(Optocoupler::new(
                    elem.id.clone(),
                    la,
                    lk,
                    col,
                    em,
                    v_f,
                    r_in,
                    ctr,
                    r_on,
                    r_off,
                )));
            }
            "BJT" => {
                let [nc, nb, ne] = three_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let is_pnp = elem
                    .param_str(&["polarity", "Polarity", "bjt_type"])
                    .map(|s| s.trim().eq_ignore_ascii_case("pnp"))
                    .unwrap_or(false);
                let p = BjtParams {
                    is_pnp,
                    model_level: elem.param_f64(&["model_level"]).unwrap_or(1.0).round() as u8,
                    beta: elem.param_f64(&["beta", "hfe", "bf"]).unwrap_or(100.0),
                    v_be_on: elem.param_f64(&["v_be_on"]).unwrap_or(0.7),
                    v_ce_sat: elem.param_f64(&["v_ce_sat"]).unwrap_or(0.2),
                    v_a: elem.param_f64(&["v_a"]).unwrap_or(100.0),
                    r_b: elem.param_f64(&["r_b"]).unwrap_or(10.0),
                    r_c: elem.param_f64(&["r_c"]).unwrap_or(1.0),
                    r_e: elem.param_f64(&["r_e"]).unwrap_or(0.5),
                };
                components.push(Box::new(Bjt::new(elem.id.clone(), nc, nb, ne, p)));
            }
            "OpAmp" => {
                let [np, nn, nout] = three_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let gain = elem.param_f64(&["gain", "A", "aol"]).unwrap_or(1e5);
                let v_sat_pos = elem.param_f64(&["v_sat_pos", "v_pos"]).unwrap_or(15.0);
                let v_sat_neg = elem.param_f64(&["v_sat_neg", "v_neg"]).unwrap_or(-15.0);
                let r_in = elem.param_f64(&["r_in"]).unwrap_or(1e6);
                let r_out = elem.param_f64(&["r_out"]).unwrap_or(50.0);
                let branch_idx = node_map.allocate_branch();
                components.push(Box::new(OpAmp::new(
                    elem.id.clone(),
                    np,
                    nn,
                    nout,
                    gain,
                    v_sat_pos,
                    v_sat_neg,
                    r_in,
                    r_out,
                    branch_idx,
                )));
            }
            "VoltageRegulator" => {
                let [nin, ngnd, nout] = three_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_out = elem.param_f64(&["v_out", "V_out"]).unwrap_or(5.0);
                let v_dropout = elem.param_f64(&["v_dropout"]).unwrap_or(0.5);
                let i_limit = elem.param_f64(&["i_limit"]).unwrap_or(1.0);
                let r_out = elem.param_f64(&["r_out"]).unwrap_or(0.05);
                components.push(Box::new(VoltageRegulator::new(
                    elem.id.clone(),
                    nin,
                    ngnd,
                    nout,
                    v_out,
                    v_dropout,
                    i_limit,
                    r_out,
                )));
            }
            "ZenerDiode" => {
                let (na, nk) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_f = elem.param_f64(&["v_f", "Vf"]).unwrap_or(0.7);
                let v_z = elem.param_f64(&["v_z", "Vz"]).unwrap_or(5.1);
                let r_z = elem.param_f64(&["r_z", "Rz"]).unwrap_or(5.0);
                let r_on = elem.param_f64(&["r_on", "Ron"]).unwrap_or(1e-2);
                let r_off = elem.param_f64(&["r_off", "Roff"]).unwrap_or(1e6);
                components.push(Box::new(ZenerDiode::new(
                    elem.id.clone(),
                    na,
                    nk,
                    v_f,
                    v_z,
                    r_z,
                    r_on,
                    r_off,
                )));
            }
            "IdealDiode" => {
                let (na, nc) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_f = elem.param_f64(&["v_f", "Vf"]).unwrap_or(0.0);
                let r_on = elem.param_f64(&["r_on", "Ron"]).unwrap_or(1e-3);
                let r_off = elem.param_f64(&["r_off", "Roff"]).unwrap_or(1e6);
                components.push(Box::new(IdealDiode::new(
                    elem.id.clone(),
                    na,
                    nc,
                    v_f,
                    r_on,
                    r_off,
                )));
            }
            "PMSM" => {
                let [na, nb, nc] = three_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let shaft = elem
                    .nodes
                    .get(3)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let params = PmsmParams {
                    rs: elem.param_f64(&["rs", "Rs", "r_s"]).unwrap_or(0.5),
                    ld: elem.param_f64(&["ld", "Ld", "l_d"]).unwrap_or(2e-3),
                    lq: elem.param_f64(&["lq", "Lq", "l_q"]).unwrap_or(2e-3),
                    psi_f: elem.param_f64(&["psi_f", "psi", "lambda_pm"]).unwrap_or(0.1),
                    p: elem.param_f64(&["p", "pole_pairs", "P"]).unwrap_or(4.0),
                    j: elem.param_f64(&["j", "J"]).unwrap_or(1e-3),
                    b: elem.param_f64(&["b", "B"]).unwrap_or(1e-3),
                    t_load: elem.param_f64(&["t_load", "T_load", "tl"]).unwrap_or(0.0),
                };
                components.push(Box::new(
                    PmsmMotor::new(elem.id.clone(), na, nb, nc, params).with_shaft(shaft),
                ));
            }
            "InductionMotor" | "IM" => {
                let [na, nb, nc] = three_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let shaft = elem
                    .nodes
                    .get(3)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let params = InductionMotorParams {
                    rs: elem.param_f64(&["rs", "Rs", "r_s"]).unwrap_or(0.8),
                    rr: elem.param_f64(&["rr", "Rr", "r_r"]).unwrap_or(0.6),
                    ls: elem.param_f64(&["ls", "Ls", "l_s"]).unwrap_or(0.08),
                    lr: elem.param_f64(&["lr", "Lr", "l_r"]).unwrap_or(0.08),
                    lm: elem.param_f64(&["lm", "Lm", "l_m"]).unwrap_or(0.075),
                    p: elem.param_f64(&["p", "pole_pairs", "P"]).unwrap_or(2.0),
                    j: elem.param_f64(&["j", "J"]).unwrap_or(0.01),
                    b: elem.param_f64(&["b", "B"]).unwrap_or(1e-3),
                    t_load: elem.param_f64(&["t_load", "T_load", "tl"]).unwrap_or(0.0),
                };
                components.push(Box::new(
                    InductionMotor::new(elem.id.clone(), na, nb, nc, params).with_shaft(shaft),
                ));
            }
            "BLDC" => {
                let [na, nb, nc] = three_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let shaft = elem
                    .nodes
                    .get(3)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let ke = elem.param_f64(&["ke", "Ke", "k_e"]).unwrap_or(0.08);
                let params = BldcParams {
                    rs: elem.param_f64(&["rs", "Rs", "r_s"]).unwrap_or(0.5),
                    ls: elem.param_f64(&["ls", "Ls", "l_s"]).unwrap_or(1e-3),
                    ke,
                    kt: elem.param_f64(&["kt", "Kt", "k_t"]).unwrap_or(ke),
                    p: elem.param_f64(&["p", "pole_pairs", "P"]).unwrap_or(4.0),
                    j: elem.param_f64(&["j", "J"]).unwrap_or(5e-4),
                    b: elem.param_f64(&["b", "B"]).unwrap_or(5e-4),
                    t_load: elem.param_f64(&["t_load", "T_load", "tl"]).unwrap_or(0.0),
                };
                components.push(Box::new(
                    BldcMotor::new(elem.id.clone(), na, nb, nc, params).with_shaft(shaft),
                ));
            }
            "DCMotor" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let shaft = elem
                    .nodes
                    .get(2)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let ke = elem.param_f64(&["ke", "Ke", "k_e"]).unwrap_or(0.1);
                let params = DcMotorParams {
                    ra: elem.param_f64(&["ra", "Ra", "r_a"]).unwrap_or(0.5),
                    la: elem.param_f64(&["la", "La", "l_a"]).unwrap_or(2e-3),
                    ke,
                    kt: elem.param_f64(&["kt", "Kt", "k_t"]).unwrap_or(ke),
                    j: elem.param_f64(&["j", "J"]).unwrap_or(0.002),
                    b: elem.param_f64(&["b", "B"]).unwrap_or(0.001),
                    t_load: elem.param_f64(&["t_load", "T_load", "tl"]).unwrap_or(0.0),
                };
                components.push(Box::new(
                    DcMotor::new(elem.id.clone(), np, nn, params).with_shaft(shaft),
                ));
            }
            "Battery" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let n_soc = elem
                    .nodes
                    .get(2)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .and_then(|s| node_map.get_or_insert_node(s));
                let v_oc = elem.param_f64(&["v_oc", "V_oc", "v", "V"]).unwrap_or(48.0);
                let r_int = elem.param_f64(&["r_int", "R_int", "r"]).unwrap_or(0.05);
                let capacity_ah = elem.param_f64(&["capacity_ah", "ah", "Ah"]).unwrap_or(10.0);
                let soc_init = elem.param_f64(&["soc_init", "soc", "SOC"]).unwrap_or(80.0);
                components.push(Box::new(Battery::new(
                    elem.id.clone(),
                    np,
                    nn,
                    n_soc,
                    v_oc,
                    r_int,
                    capacity_ah,
                    soc_init,
                )));
            }
            "PVPanel" => {
                let (np, nn) = two_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let v_oc = elem.param_f64(&["v_oc", "V_oc"]).unwrap_or(37.2);
                let i_sc = elem.param_f64(&["i_sc", "I_sc"]).unwrap_or(8.62);
                let v_mp = elem.param_f64(&["v_mp", "V_mp"]).unwrap_or(30.4);
                let i_mp = elem.param_f64(&["i_mp", "I_mp"]).unwrap_or(8.06);
                let irradiance = elem.param_f64(&["irradiance", "G"]).unwrap_or(1000.0);
                let temp_c = elem.param_f64(&["temp_c", "T", "temp"]).unwrap_or(25.0);
                components.push(Box::new(PvPanel::new(
                    elem.id.clone(),
                    np,
                    nn,
                    v_oc,
                    i_sc,
                    v_mp,
                    i_mp,
                    irradiance,
                    temp_c,
                )));
            }
            "MechanicalLoad" | "Inertia" | "Gearbox" => {
                // Handled by `MechanicalShaftNetwork` outside the electrical MNA matrix.
            }
            "Transformer" => {
                let [np1, np2, ns1, ns2] = four_nodes(&mut node_map, &elem.id, &elem.nodes)?;
                let p_int = node_map.allocate_hidden_node();
                let s_int = node_map.allocate_hidden_node();
                let branch_idx = node_map.allocate_branch();
                let n_ratio = elem.param_f64(&["n", "N", "ratio", "turns_ratio"]).unwrap_or(1.0);
                let lm = elem.param_f64(&["lm", "Lm", "l_m"]).unwrap_or(0.1);
                let r_pri = elem.param_f64(&["r_pri", "r1", "Rp"]).unwrap_or(1e-2);
                let r_sec = elem.param_f64(&["r_sec", "r2", "Rs"]).unwrap_or(1e-2);
                components.push(Box::new(Transformer::new(
                    elem.id.clone(),
                    np1,
                    np2,
                    ns1,
                    ns2,
                    p_int,
                    s_int,
                    branch_idx,
                    n_ratio,
                    lm,
                    r_pri,
                    r_sec,
                )));
            }
            other => return Err(SolverError::UnsupportedComponent(other.to_string())),
        }
    }

    let dt_max = canonical.simulation.dt_max;
    let t_stop = canonical.simulation.t_stop;
    let use_tr_bdf2 = matches!(
        canonical.simulation.solver.to_ascii_lowercase().as_str(),
        "tr_bdf2" | "tr-bdf2" | "trbdf2"
    );

    let est_steps = ((t_stop / dt_max).ceil() as usize).saturating_add(16);
    let mut mna = MnaSystem::new(node_map.num_nodes(), node_map.num_branches());
    let mut lu_cache = LuCache::new();
    let mut event_queue = EventQueue::new();
    let mut mech_net = MechanicalShaftNetwork::from_electrical(&canonical.electrical);

    // Collect high-impedance Differential Voltage Probes from the original (unstripped) circuit
    let diff_probes: Vec<(String, Option<usize>, Option<usize>)> = circuit
        .diff_probe_node_pairs()
        .into_iter()
        .map(|(core_key, pos_node, neg_node)| {
            let pos = node_map.lookup_node(&pos_node);
            let neg = node_map.lookup_node(&neg_node);
            (core_key, pos, neg)
        })
        .collect();

    let mut time_vec = Vec::with_capacity(est_steps);
    let mut signals: BTreeMap<String, Vec<f32>> = BTreeMap::new();
    for name in node_map.node_names() {
        signals.insert(name.clone(), Vec::with_capacity(est_steps));
    }
    for (core_key, _, _) in &diff_probes {
        signals.insert(core_key.clone(), Vec::with_capacity(est_steps));
    }
    let mut ctrl_names: Vec<String> = control_graph
        .output_names()
        .map(|s| s.to_string())
        .collect();
    for sig in &mcu_output_signals {
        if !signals.contains_key(sig) {
            ctrl_names.push(sig.clone());
        }
    }
    for name in &ctrl_names {
        signals.insert(name.clone(), Vec::with_capacity(est_steps));
    }

    let mut ctrl_bus: HashMap<String, f64> = HashMap::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut prev_switch_bits: Vec<u64> = Vec::new();
    let mut t = 0.0_f64;
    let mut step_idx: usize = 0;

    // 4. Hybrid-Step / Event-Driven Time-Stepping Loop
    loop {
        if step_idx & 0xFF == 0 {
            if let Some(flag) = &options.stop_flag {
                if flag.load(Ordering::Relaxed) {
                    return Err(SolverError::Stopped);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(limit) = options.timeout {
                if start_instant.elapsed() > limit {
                    return Err(SolverError::Timeout(limit.as_millis()));
                }
            }
        }

        // Determine current step dt (step_idx == 0 solves exact t=0 operating point from IC)
        let (t_prev, dt) = if step_idx == 0 {
            (0.0, 0.0)
        } else {
            // Queue next discrete switching event from all electrical switches & control PWM blocks
            for comp in &components {
                if let Some(ev_t) = comp.next_event_time(t) {
                    if ev_t <= t_stop {
                        event_queue.push(ev_t);
                    }
                }
            }
            if let Some(ev_t) = control_graph.next_event_time(t, dt_max, &ctrl_bus) {
                if ev_t <= t_stop {
                    event_queue.push(ev_t);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            for mcu in &mcu_runtimes {
                if let Some(ev_t) = mcu.next_event_time(t) {
                    if ev_t <= t_stop {
                        event_queue.push(ev_t);
                    }
                }
            }
            let next_dt = event_queue.next_step_dt(t, dt_max, t_stop);
            if next_dt <= 1e-15 {
                break;
            }
            let old_t = t;
            t += next_dt;
            (old_t, next_dt)
        };

        // Evaluate ControlGraph & MCU C/C++ SIL Runtimes, then drive controlled switches
        if !control_graph.is_empty() {
            control_graph.evaluate_step(&mut ctrl_bus, dt, t);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let has_mcus = !mcu_runtimes.is_empty();
        #[cfg(target_arch = "wasm32")]
        let has_mcus = false;
        #[cfg(not(target_arch = "wasm32"))]
        for mcu in &mut mcu_runtimes {
            mcu.tick_if_due(t, &ctrl_bus);
            mcu.evaluate_outputs(t, &mut ctrl_bus);
        }
        if !control_graph.is_empty() || has_mcus {
            for comp in &mut components {
                comp.apply_control_signals(&ctrl_bus, t);
            }
        }

        // Reflect external mechanical loads/inertias/gearboxes onto motors with connected shafts
        if !mech_net.is_empty() {
            for comp in &mut components {
                if let (Some(shaft), Some((omega, _, _))) =
                    (comp.shaft_net().map(str::to_string), comp.mechanical_state())
                {
                    let (j_ext, b_ext, t_load_ext) =
                        mech_net.reflected_mechanics(&shaft, omega, &ctrl_bus);
                    comp.set_external_mechanics(j_ext, b_ext, t_load_ext);
                }
            }
        }

        // Advance electrical circuit:
        // - step_idx == 0: exact t=0 operating point using `stamp_ic` (preserves v_init / i_init)
        // - step_idx >= 1: TR-BDF2 / Backward Euler with discontinuity guard & PWL step-halving
        let (sol, new_switch_bits) = if step_idx == 0 {
            solve_initial_operating_point(&mut mna, &mut components, dt_max)?
        } else {
            advance_step_with_guard(
                &mut mna,
                &mut lu_cache,
                &mut components,
                t_prev,
                dt,
                t,
                step_idx,
                use_tr_bdf2,
                options.use_lu_cache,
                &prev_switch_bits,
                &mut warnings,
            )?
        };
        prev_switch_bits = new_switch_bits;

        // Publish updated motor shaft states through Gearbox/Inertia network to control bus
        let mut published_any_shaft = false;
        for comp in &components {
            if let (Some(shaft), Some((omega, theta, torque))) =
                (comp.shaft_net(), comp.mechanical_state())
            {
                mech_net.publish_motor_shaft(shaft, omega, theta, torque);
                published_any_shaft = true;
            }
        }
        if published_any_shaft {
            mech_net.write_to_signals(&mut ctrl_bus);
        }

        // Record time, node voltages, component currents, extra probes, and control outputs
        time_vec.push(t);
        for (idx, name) in node_map.node_names().iter().enumerate() {
            let v = sol.node_voltage(Some(idx));
            if let Some(buf) = signals.get_mut(name) {
                buf.push(v as f32);
            }
            ctrl_bus.insert(name.clone(), v);
        }

        for comp in &components {
            if let Some((sig_name, val)) = comp.current_probe(&sol, dt) {
                signals
                    .entry(sig_name.clone())
                    .or_insert_with(|| Vec::with_capacity(est_steps))
                    .push(val);
                ctrl_bus.insert(sig_name, val as f64);
            }
            for (sig_name, val) in comp.extra_probes(&sol, dt) {
                signals
                    .entry(sig_name.clone())
                    .or_insert_with(|| Vec::with_capacity(est_steps))
                    .push(val);
                ctrl_bus.insert(sig_name, val as f64);
            }
        }

        for (core_key, pos, neg) in &diff_probes {
            let v_diff = sol.node_voltage(*pos) - sol.node_voltage(*neg);
            if let Some(buf) = signals.get_mut(core_key) {
                buf.push(v_diff as f32);
            }
            ctrl_bus.insert(core_key.clone(), v_diff);
        }

        for name in &ctrl_names {
            let v = ctrl_bus.get(name).copied().unwrap_or(0.0);
            if let Some(buf) = signals.get_mut(name) {
                buf.push(v as f32);
            }
        }

        step_idx += 1;
        if t >= t_stop - 1e-15 {
            break;
        }
    }

    let mut serial_logs: Vec<SerialLogEntry> = Vec::new();
    #[cfg(not(target_arch = "wasm32"))]
    for mcu in &mut mcu_runtimes {
        serial_logs.extend(mcu.take_serial_logs());
    }
    serial_logs.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));

    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = start_instant.elapsed().as_millis();
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms: u128 = 0;

    Ok(SimulationResult {
        time: time_vec,
        signals,
        elapsed_ms,
        lu_cache_hits: lu_cache.hits,
        lu_cache_misses: lu_cache.misses,
        warnings,
        serial_logs,
    })
}

/// Build a dynamic bitset (`Vec<u64>`) encoding the integration stage bit (bit 0)
/// followed by all switching/diode component states (supports > 64 switches cleanly).
fn collect_state_bitset(
    components: &[Box<dyn Component>],
    time: f64,
    stage_bit: bool,
) -> Vec<u64> {
    let mut words: Vec<u64> = vec![if stage_bit { 1 } else { 0 }];
    let mut bit_idx: usize = 1;
    for comp in components {
        if let Some(on) = comp.state_bit(time) {
            let word_idx = bit_idx / 64;
            let bit_off = bit_idx % 64;
            if word_idx >= words.len() {
                words.resize(word_idx + 1, 0);
            }
            if on {
                words[word_idx] |= 1u64 << bit_off;
            }
            bit_idx += 1;
        }
    }
    words
}

/// Collect pure switch/diode state bitset (without stage bit) for discontinuity comparison.
fn collect_switch_only_bitset(components: &[Box<dyn Component>], time: f64) -> Vec<u64> {
    collect_state_bitset(components, time, false)
}

fn snapshot_all(components: &[Box<dyn Component>]) -> Vec<Vec<f64>> {
    components.iter().map(|c| c.snapshot_state()).collect()
}

fn restore_all(components: &mut [Box<dyn Component>], snap: &[Vec<f64>]) {
    for (c, s) in components.iter_mut().zip(snap.iter()) {
        c.restore_state(s);
    }
}

fn solve_initial_operating_point(
    mna: &mut MnaSystem,
    components: &mut [Box<dyn Component>],
    dt_hint: f64,
) -> Result<(MnaSolution, Vec<u64>), SolverError> {
    let mut last_sol = None;
    for _ in 0..MAX_PWL_ITERS {
        mna.clear();
        for comp in components.iter() {
            comp.stamp_ic(mna, dt_hint, 0.0);
        }
        let sol = mna.solve()?;
        let mut changed = false;
        for comp in components.iter_mut() {
            if comp.check_nonlinear_state(&sol) {
                changed = true;
            }
        }
        last_sol = Some(sol);
        if !changed {
            break;
        }
    }
    // Note: Do NOT call `update_state` on C/L/motors so exact `v_init` / `i_init` are preserved
    // entering step 1 (`t = dt`). Switch `last_on` reflects `t = 0`.
    let sol = last_sol.unwrap();
    let switch_bits = collect_switch_only_bitset(components, 0.0);
    Ok((sol, switch_bits))
}

#[allow(clippy::too_many_arguments)]
fn advance_step_with_guard(
    mna: &mut MnaSystem,
    lu_cache: &mut LuCache,
    components: &mut [Box<dyn Component>],
    t_prev: f64,
    dt: f64,
    t: f64,
    step_idx: usize,
    use_tr_bdf2: bool,
    use_lu_cache: bool,
    prev_switch_bits: &[u64],
    warnings: &mut Vec<String>,
) -> Result<(MnaSolution, Vec<u64>), SolverError> {
    let snap = snapshot_all(components);

    // Check if an explicit switch/PWM transition occurred at this step
    let cur_switch_bits = collect_switch_only_bitset(components, t);
    let switch_changed = step_idx > 0 && cur_switch_bits != prev_switch_bits;

    // 1. Try normal step (TR-BDF2 on smooth steps; Backward Euler at t=0 or switching discontinuities)
    let try_tr_bdf2 = use_tr_bdf2 && step_idx > 0 && !switch_changed;
    if try_tr_bdf2 {
        let t_gamma = t - (1.0 - TR_BDF2_GAMMA) * dt;
        let (sol1, conv1) = solve_pwl_stage(
            mna,
            lu_cache,
            components,
            dt,
            t_gamma,
            IntegrationStage::TrBdf2Stage1,
            use_lu_cache,
        )?;
        let stage1_bits = collect_switch_only_bitset(components, t_gamma);
        let diode_toggled_in_stage1 = stage1_bits != prev_switch_bits;

        if conv1 && !diode_toggled_in_stage1 {
            for comp in components.iter_mut() {
                comp.update_stage_state(&sol1, dt, t_gamma, IntegrationStage::TrBdf2Stage1);
            }
            let (sol2, conv2) = solve_pwl_stage(
                mna,
                lu_cache,
                components,
                dt,
                t,
                IntegrationStage::TrBdf2Stage2,
                use_lu_cache,
            )?;
            let stage2_bits = collect_switch_only_bitset(components, t);
            let diode_toggled_in_stage2 = stage2_bits != prev_switch_bits;

            if conv2 && !diode_toggled_in_stage2 {
                for comp in components.iter_mut() {
                    comp.update_stage_state(&sol2, dt, t, IntegrationStage::TrBdf2Stage2);
                }
                return Ok((sol2, stage2_bits));
            }
        }
        // Switching/diode discontinuity or non-convergence in TR-BDF2: restore & fall back to L-stable Backward Euler
        restore_all(components, &snap);
    }

    // 2. Backward Euler solve with PWL Step Halving guard (up to 3 levels)
    let (sol_be, conv_be) = solve_pwl_stage(
        mna,
        lu_cache,
        components,
        dt,
        t,
        IntegrationStage::BackwardEuler,
        use_lu_cache,
    )?;
    if conv_be {
        for comp in components.iter_mut() {
            comp.update_stage_state(&sol_be, dt, t, IntegrationStage::BackwardEuler);
        }
        let final_bits = collect_switch_only_bitset(components, t);
        return Ok((sol_be, final_bits));
    }

    // Step Halving retry: split dt into 2^level sub-steps (levels 1..=3)
    for level in 1..=MAX_STEP_HALVING_LEVELS {
        restore_all(components, &snap);
        let sub_steps = 1usize << level;
        let sub_dt = dt / (sub_steps as f64);
        let mut all_ok = true;
        let mut last_sol = None;

        for s in 1..=sub_steps {
            let sub_t = if step_idx == 0 {
                0.0
            } else {
                t_prev + (s as f64) * sub_dt
            };
            let (sub_sol, sub_conv) = solve_pwl_stage(
                mna,
                lu_cache,
                components,
                sub_dt,
                sub_t,
                IntegrationStage::BackwardEuler,
                use_lu_cache,
            )?;
            if !sub_conv {
                all_ok = false;
                break;
            }
            for comp in components.iter_mut() {
                comp.update_stage_state(&sub_sol, sub_dt, sub_t, IntegrationStage::BackwardEuler);
            }
            last_sol = Some(sub_sol);
        }

        if all_ok {
            if let Some(s) = last_sol {
                let final_bits = collect_switch_only_bitset(components, t);
                return Ok((s, final_bits));
            }
        }
    }

    // Even after 3 step-halving levels, record diagnostic warning and commit best-effort BE solution
    restore_all(components, &snap);
    let (fallback_sol, _) = solve_pwl_stage(
        mna,
        lu_cache,
        components,
        dt,
        t,
        IntegrationStage::BackwardEuler,
        use_lu_cache,
    )?;
    for comp in components.iter_mut() {
        comp.update_stage_state(&fallback_sol, dt, t, IntegrationStage::BackwardEuler);
    }
    if warnings.len() < MAX_WARNINGS {
        warnings.push(format!(
            "PWL_NON_CONVERGENCE at t={:.6e}s (dt={:.3e}s) after {} step-halving levels",
            t, dt, MAX_STEP_HALVING_LEVELS
        ));
    }
    let final_bits = collect_switch_only_bitset(components, t);
    Ok((fallback_sol, final_bits))
}

fn solve_pwl_stage(
    mna: &mut MnaSystem,
    lu_cache: &mut LuCache,
    components: &mut [Box<dyn Component>],
    dt: f64,
    time: f64,
    stage: IntegrationStage,
    use_lu_cache: bool,
) -> Result<(MnaSolution, bool), SolverError> {
    let mut last_sol = None;
    let mut converged = false;
    let stage_bit = matches!(
        stage,
        IntegrationStage::TrBdf2Stage1 | IntegrationStage::TrBdf2Stage2
    );

    for _ in 0..MAX_PWL_ITERS {
        mna.clear();
        let state_bits = collect_state_bitset(components, time, stage_bit);
        for comp in components.iter() {
            comp.stamp_stage(mna, dt, time, stage);
        }

        let sol = if use_lu_cache {
            lu_cache.solve_or_factorize(mna, state_bits, dt)?
        } else {
            mna.solve()?
        };

        let mut changed = false;
        for comp in components.iter_mut() {
            if comp.check_nonlinear_state(&sol) {
                changed = true;
            }
        }
        last_sol = Some(sol);
        if !changed {
            converged = true;
            break;
        }
    }
    Ok((last_sol.unwrap(), converged))
}

fn two_nodes(
    node_map: &mut NodeMap,
    comp_id: &str,
    nodes: &[String],
) -> Result<(Option<usize>, Option<usize>), SolverError> {
    if nodes.len() < 2 {
        return Err(SolverError::InvalidComponent {
            id: comp_id.to_string(),
            reason: format!("expected 2 nodes, got {}", nodes.len()),
        });
    }
    let a = node_map.get_or_insert_node(&nodes[0]);
    let b = node_map.get_or_insert_node(&nodes[1]);
    Ok((a, b))
}

type NodeOpt = Option<usize>;

fn three_nodes(
    node_map: &mut NodeMap,
    comp_id: &str,
    nodes: &[String],
) -> Result<[NodeOpt; 3], SolverError> {
    if nodes.len() < 3 {
        return Err(SolverError::InvalidComponent {
            id: comp_id.to_string(),
            reason: format!("expected 3 nodes, got {}", nodes.len()),
        });
    }
    Ok([
        node_map.get_or_insert_node(&nodes[0]),
        node_map.get_or_insert_node(&nodes[1]),
        node_map.get_or_insert_node(&nodes[2]),
    ])
}

fn four_nodes(
    node_map: &mut NodeMap,
    comp_id: &str,
    nodes: &[String],
) -> Result<[NodeOpt; 4], SolverError> {
    if nodes.len() < 4 {
        return Err(SolverError::InvalidComponent {
            id: comp_id.to_string(),
            reason: format!("expected 4 nodes, got {}", nodes.len()),
        });
    }
    Ok([
        node_map.get_or_insert_node(&nodes[0]),
        node_map.get_or_insert_node(&nodes[1]),
        node_map.get_or_insert_node(&nodes[2]),
        node_map.get_or_insert_node(&nodes[3]),
    ])
}

fn req_param(elem: &ElectricalComponent, keys: &[&str]) -> Result<f64, SolverError> {
    elem.param_f64(keys)
        .ok_or_else(|| SolverError::InvalidComponent {
            id: elem.id.clone(),
            reason: format!("missing parameter '{}'", keys[0]),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linter::lint_circuit_result;
    use crate::metrics::{compute_fft, compute_metrics_window};
    use crate::schema::{ControlBlockDef, Layout, ParamValue, SimulationConfig};

    #[test]
    fn test_rc_step_response() {
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-6,
                t_stop: 0.005,
                solver: "backward_euler".into(),
            },
            electrical: vec![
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
                    nodes: vec!["vin".into(), "vc".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))]
                        .into_iter()
                        .collect(),
                },
                ElectricalComponent {
                    id: "C1".into(),
                    comp_type: "Capacitor".into(),
                    nodes: vec!["vc".into(), "gnd".into()],
                    gate: None,
                    params: [("c".into(), ParamValue::from(1e-6))].into_iter().collect(),
                },
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["vc".into()],
        };

        let res = run_simulation(&circuit).unwrap();
        let vc = &res.signals["vc"];
        let v_at_tau = vc[1000] as f64;
        let expected = 10.0 * (1.0 - (-1.0_f64).exp());
        let rel_err = (v_at_tau - expected).abs() / expected;
        assert!(
            rel_err < 0.01,
            "RC v(tau) = {:.4}, expected {:.4} (err {:.4}%)",
            v_at_tau,
            expected,
            rel_err * 100.0
        );
    }

    #[test]
    fn test_rl_step_response() {
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-6,
                t_stop: 0.005,
                solver: "backward_euler".into(),
            },
            electrical: vec![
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
                    nodes: vec!["vin".into(), "vl".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "L1".into(),
                    comp_type: "Inductor".into(),
                    nodes: vec!["vl".into(), "gnd".into()],
                    gate: None,
                    params: [("l".into(), ParamValue::from(10e-3))]
                        .into_iter()
                        .collect(),
                },
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["L1.i".into()],
        };

        let res = run_simulation(&circuit).unwrap();
        let il = &res.signals["L1.i"];
        let i_at_tau = il[1000] as f64;
        let expected = 1.0 - (-1.0_f64).exp();
        let rel_err = (i_at_tau - expected).abs() / expected;
        assert!(
            rel_err < 0.01,
            "RL i(tau) = {:.4}, expected {:.4} (err {:.4}%)",
            i_at_tau,
            expected,
            rel_err * 100.0
        );
    }

    fn make_buck_circuit(l: f64, t_stop: f64, duty: Option<f64>) -> CircuitFile {
        let mut s1_params = BTreeMap::new();
        s1_params.insert("r_on".into(), ParamValue::from(1e-3));
        s1_params.insert("r_off".into(), ParamValue::from(1e6));
        if let Some(d) = duty {
            s1_params.insert("freq".into(), ParamValue::from(20_000.0));
            s1_params.insert("duty".into(), ParamValue::from(d));
        }

        CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-6,
                t_stop,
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
                    gate: duty.map(|_| "pwm_50pct".into()),
                    params: s1_params,
                },
                ElectricalComponent {
                    id: "D1".into(),
                    comp_type: "IdealDiode".into(),
                    nodes: vec!["gnd".into(), "sw".into()],
                    gate: None,
                    params: [("v_f".into(), ParamValue::from(0.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "L1".into(),
                    comp_type: "Inductor".into(),
                    nodes: vec!["sw".into(), "vout".into()],
                    gate: None,
                    params: [("l".into(), ParamValue::from(l))].into_iter().collect(),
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
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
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
            probes: vec!["vout".into(), "L1.i".into()],
        }
    }

    #[test]
    fn test_buck_converter_ccm_accuracy() {
        let circuit = make_buck_circuit(500e-6, 0.030, Some(0.5));
        let res = run_simulation(&circuit).unwrap();
        let vout_metrics =
            compute_metrics_window(&res.time, &res.signals["vout"], Some(0.025), None);
        let err_pct = (vout_metrics.avg - 12.0).abs() / 12.0 * 100.0;
        assert!(
            err_pct < 1.0,
            "CCM Buck Vout avg = {:.4}V (err {:.3}% >= 1%)",
            vout_metrics.avg,
            err_pct
        );
    }

    #[test]
    fn test_buck_converter_dcm_accuracy() {
        let circuit = make_buck_circuit(100e-6, 0.020, Some(0.5));
        let res = run_simulation(&circuit).unwrap();
        let vout_metrics =
            compute_metrics_window(&res.time, &res.signals["vout"], Some(0.015), None);
        let expected_dcm = 24.0 * 2.0 / (1.0 + (1.0_f64 + 4.0 * 0.4 / 0.25).sqrt());
        let err_pct = (vout_metrics.avg - expected_dcm).abs() / expected_dcm * 100.0;
        assert!(
            err_pct < 1.0,
            "DCM Buck Vout avg = {:.4}V vs expected {:.4}V (err {:.3}% >= 1%)",
            vout_metrics.avg,
            expected_dcm,
            err_pct
        );
    }

    #[test]
    fn test_switch_without_pwm_stays_off() {
        let circuit = make_buck_circuit(470e-6, 0.005, None);
        let res = run_simulation(&circuit).unwrap();
        let vout_m = compute_metrics_window(&res.time, &res.signals["vout"], None, None);
        let il_m = compute_metrics_window(&res.time, &res.signals["L1.i"], None, None);
        assert!(vout_m.avg.abs() < 1e-3);
        assert!(il_m.avg.abs() < 1e-3);
    }

    #[test]
    fn test_ui_exported_buck_runs_directly_in_core() {
        let ui_json = r#"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 1e-6, "t_stop": 0.02, "solver": "backward_euler" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "V": "24" } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} },
            { "id": "S1", "type": "MOSFET", "nodes": ["vin", "sw", "gate"], "gate": "PWM1", "params": { "Ron": "1m", "Vth": "2.5" } },
            { "id": "PWM1", "type": "PWMGate", "nodes": ["gate"], "params": { "Freq": "20k", "Duty": "0.5" } },
            { "id": "D1", "type": "IdealDiode", "nodes": ["gnd", "sw"], "params": { "Vf": "0", "Ron": "1m" } },
            { "id": "L1", "type": "Inductor", "nodes": ["sw", "vout_l"], "params": { "L": "470u" } },
            { "id": "IP1", "type": "CurrentProbe", "nodes": ["vout_l", "vout"], "params": { "Name": "I(L1)" } },
            { "id": "C1", "type": "Capacitor", "nodes": ["vout", "gnd"], "params": { "C": "470u" } },
            { "id": "R1", "type": "Resistor", "nodes": ["vout", "gnd"], "params": { "R": "10" } },
            { "id": "VP1", "type": "VoltageProbe", "nodes": ["vout"], "params": { "Name": "V(vout)" } },
            { "id": "SIM1", "type": "SimControl", "nodes": [], "params": { "dt": "1u", "T_total": "20m", "Solver": "backward_euler" } }
          ],
          "controls": [],
          "mcu": [],
          "layout": { "grid_size": 20, "components": {}, "wires": [], "labels": [] },
          "probes": ["V(vout)", "I(L1)"]
        }"#;

        let circuit: CircuitFile = serde_json::from_str(ui_json).unwrap();
        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid, "UI Buck lint failed: {:?}", lint.diagnostics);
        let res = run_simulation(&circuit).unwrap();
        let vout_m = compute_metrics_window(&res.time, &res.signals["vout"], None, None);
        assert!((vout_m.avg - 12.0).abs() / 12.0 * 100.0 < 1.0);
    }

    fn make_closed_loop_buck(vin: f64, r_load: f64) -> CircuitFile {
        let mut circuit = make_buck_circuit(470e-6, 0.030, None);
        circuit.simulation.solver = "tr_bdf2".into();
        circuit.set_component_param("V1", "v", vin).unwrap();
        circuit.set_component_param("R1", "r", r_load).unwrap();
        // Drive S1 from ControlGraph output "gate1"
        if let Some(s1) = circuit.electrical.iter_mut().find(|c| c.id == "S1") {
            s1.gate = Some("gate1".into());
        }
        circuit.controls = vec![
            ControlBlockDef {
                id: "Vref".into(),
                block_type: "Constant".into(),
                inputs: vec![],
                out: "ref_v".into(),
                params: [("value".into(), ParamValue::from(12.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "Err".into(),
                block_type: "Sum".into(),
                inputs: vec!["ref_v".into(), "-vout".into()],
                out: "err_v".into(),
                params: BTreeMap::new(),
            },
            ControlBlockDef {
                id: "PI1".into(),
                block_type: "PI".into(),
                inputs: vec!["err_v".into()],
                out: "ctrl_v".into(),
                params: [
                    ("kp".into(), ParamValue::from(0.02)),
                    ("ki".into(), ParamValue::from(40.0)),
                    ("min".into(), ParamValue::from(0.05)),
                    ("max".into(), ParamValue::from(0.95)),
                ]
                .into_iter()
                .collect(),
            },
            ControlBlockDef {
                id: "PWM1".into(),
                block_type: "PWM".into(),
                inputs: vec!["ctrl_v".into()],
                out: "gate1".into(),
                params: [("freq".into(), ParamValue::from(20_000.0))]
                    .into_iter()
                    .collect(),
            },
        ];
        circuit
    }

    #[test]
    fn test_closed_loop_buck_pi_tr_bdf2() {
        // Nominal Vin=24V, R=10 ohm -> regulates to 12.0V ± 1%
        let c_nom = make_closed_loop_buck(24.0, 10.0);
        let r_nom = run_simulation(&c_nom).unwrap();
        let m_nom = compute_metrics_window(&r_nom.time, &r_nom.signals["vout"], Some(0.022), None);
        let err_nom = (m_nom.avg - 12.0).abs() / 12.0 * 100.0;
        assert!(
            err_nom < 1.0,
            "Closed-loop Buck (24V, 10Ω) Vout = {:.4}V (err {:.3}%)",
            m_nom.avg,
            err_nom
        );

        // Line & load disturbance: Vin=30V, R=6 ohm -> PI still regulates to 12.0V ± 1%
        let c_dist = make_closed_loop_buck(30.0, 6.0);
        let r_dist = run_simulation(&c_dist).unwrap();
        let m_dist =
            compute_metrics_window(&r_dist.time, &r_dist.signals["vout"], Some(0.022), None);
        let err_dist = (m_dist.avg - 12.0).abs() / 12.0 * 100.0;
        assert!(
            err_dist < 1.0,
            "Closed-loop Buck (30V, 6Ω) Vout = {:.4}V (err {:.3}%)",
            m_dist.avg,
            err_dist
        );
    }

    #[test]
    fn test_three_phase_spwm_inverter_and_fft() {
        // 3-phase SPWM (50Hz fundamental, 5kHz triangle carrier, ma=0.8) feeding 3-phase RL load
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 10e-6,
                t_stop: 0.06, // 3 full 50Hz cycles
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                // Split DC bus (+200V / -200V around gnd)
                ElectricalComponent {
                    id: "Vp".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vpos".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(200.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Vn".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["gnd".into(), "vneg".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(200.0))].into_iter().collect(),
                },
                // Phase A leg
                ElectricalComponent {
                    id: "Sa_hi".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["vpos".into(), "va".into()],
                    gate: Some("ga_hi".into()),
                    params: BTreeMap::new(),
                },
                ElectricalComponent {
                    id: "Sa_lo".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["va".into(), "vneg".into()],
                    gate: Some("ga_lo".into()),
                    params: BTreeMap::new(),
                },
                // Phase B leg
                ElectricalComponent {
                    id: "Sb_hi".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["vpos".into(), "vb".into()],
                    gate: Some("gb_hi".into()),
                    params: BTreeMap::new(),
                },
                ElectricalComponent {
                    id: "Sb_lo".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["vb".into(), "vneg".into()],
                    gate: Some("gb_lo".into()),
                    params: BTreeMap::new(),
                },
                // Phase C leg
                ElectricalComponent {
                    id: "Sc_hi".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["vpos".into(), "vc".into()],
                    gate: Some("gc_hi".into()),
                    params: BTreeMap::new(),
                },
                ElectricalComponent {
                    id: "Sc_lo".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["vc".into(), "vneg".into()],
                    gate: Some("gc_lo".into()),
                    params: BTreeMap::new(),
                },
                // 3-phase Y-connected RL load to neutral (gnd)
                ElectricalComponent {
                    id: "La".into(),
                    comp_type: "Inductor".into(),
                    nodes: vec!["va".into(), "la_r".into()],
                    gate: None,
                    params: [("l".into(), ParamValue::from(20e-3))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Ra".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["la_r".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Lb".into(),
                    comp_type: "Inductor".into(),
                    nodes: vec!["vb".into(), "lb_r".into()],
                    gate: None,
                    params: [("l".into(), ParamValue::from(20e-3))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rb".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["lb_r".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Lc".into(),
                    comp_type: "Inductor".into(),
                    nodes: vec!["vc".into(), "lc_r".into()],
                    gate: None,
                    params: [("l".into(), ParamValue::from(20e-3))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rc".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["lc_r".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
            ],
            controls: vec![
                ControlBlockDef {
                    id: "SinA".into(),
                    block_type: "SineSource".into(),
                    inputs: vec![],
                    out: "ref_a".into(),
                    params: [
                        ("amp".into(), ParamValue::from(0.8)),
                        ("freq".into(), ParamValue::from(50.0)),
                        ("phase_deg".into(), ParamValue::from(0.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "SinB".into(),
                    block_type: "SineSource".into(),
                    inputs: vec![],
                    out: "ref_b".into(),
                    params: [
                        ("amp".into(), ParamValue::from(0.8)),
                        ("freq".into(), ParamValue::from(50.0)),
                        ("phase_deg".into(), ParamValue::from(-120.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "SinC".into(),
                    block_type: "SineSource".into(),
                    inputs: vec![],
                    out: "ref_c".into(),
                    params: [
                        ("amp".into(), ParamValue::from(0.8)),
                        ("freq".into(), ParamValue::from(50.0)),
                        ("phase_deg".into(), ParamValue::from(-240.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmA_hi".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_a".into()],
                    out: "ga_hi".into(),
                    params: [
                        ("freq".into(), ParamValue::from(5000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmA_lo".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_a".into()],
                    out: "ga_lo".into(),
                    params: [
                        ("freq".into(), ParamValue::from(5000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                        ("invert".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmB_hi".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_b".into()],
                    out: "gb_hi".into(),
                    params: [
                        ("freq".into(), ParamValue::from(5000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmB_lo".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_b".into()],
                    out: "gb_lo".into(),
                    params: [
                        ("freq".into(), ParamValue::from(5000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                        ("invert".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmC_hi".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_c".into()],
                    out: "gc_hi".into(),
                    params: [
                        ("freq".into(), ParamValue::from(5000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmC_lo".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_c".into()],
                    out: "gc_lo".into(),
                    params: [
                        ("freq".into(), ParamValue::from(5000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                        ("invert".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
            ],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["La.i".into(), "Lb.i".into(), "Lc.i".into()],
        };

        let res = run_simulation(&circuit).unwrap();
        let fft = compute_fft("La.i", &res.time, &res.signals["La.i"], Some(0.02), Some(0.06));
        // Fundamental should be near 50 Hz (within 1 FFT bin = 25 Hz)
        assert!(
            (fft.fundamental_hz - 50.0).abs() <= 26.0,
            "Expected ~50 Hz fundamental, got {:.2} Hz",
            fft.fundamental_hz
        );
        // RL-filtered SPWM current should have low THD (< 15%)
        assert!(
            fft.thd_pct < 15.0,
            "Expected RL-filtered SPWM current THD < 15%, got {:.2}%",
            fft.thd_pct
        );
    }

    #[test]
    fn test_lu_cache_benchmark() {
        let mut circuit = make_buck_circuit(470e-6, 0.015, Some(0.5));
        circuit.simulation.solver = "tr_bdf2".into();

        let res_cached = run_simulation_with_options(
            &circuit,
            &RunOptions {
                use_lu_cache: true,
                ..Default::default()
            },
        )
        .unwrap();
        let res_uncached = run_simulation_with_options(
            &circuit,
            &RunOptions {
                use_lu_cache: false,
                ..Default::default()
            },
        )
        .unwrap();

        // Cache hit rate should exceed 95%
        let total = res_cached.lu_cache_hits + res_cached.lu_cache_misses;
        let hit_rate = res_cached.lu_cache_hits as f64 / total as f64;
        assert!(
            hit_rate > 0.95,
            "Expected LU cache hit rate > 95%, got {:.2}% ({}/{})",
            hit_rate * 100.0,
            res_cached.lu_cache_hits,
            total
        );

        // Numerical results must match uncached solve identically
        let v_c = &res_cached.signals["vout"];
        let v_u = &res_uncached.signals["vout"];
        assert_eq!(v_c.len(), v_u.len());
        let max_diff = v_c
            .iter()
            .zip(v_u.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_diff < 1e-5,
            "Cached vs uncached max diff = {:.2e}",
            max_diff
        );
    }

    #[test]
    fn test_three_phase_spwm_20khz_event_queue_and_thd() {
        // P0-BE-1: 3-Phase SPWM at f_sw = 20 kHz with dt_max = 3us (non-divisor of carrier period)
        // Verifies PwmBlock zero-crossing hits EventQueue (variable dt < dt_max) and accurate THD.
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 2.5e-6,
                t_stop: 0.06, // 3 full 50Hz cycles
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "Vp".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vpos".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(200.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Vn".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["gnd".into(), "vneg".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(200.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Sa_hi".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["vpos".into(), "va".into()],
                    gate: Some("ga_hi".into()),
                    params: BTreeMap::new(),
                },
                ElectricalComponent {
                    id: "Sa_lo".into(),
                    comp_type: "IdealSwitch".into(),
                    nodes: vec!["va".into(), "vneg".into()],
                    gate: Some("ga_lo".into()),
                    params: BTreeMap::new(),
                },
                ElectricalComponent {
                    id: "La".into(),
                    comp_type: "Inductor".into(),
                    nodes: vec!["va".into(), "la_r".into()],
                    gate: None,
                    params: [("l".into(), ParamValue::from(20e-3))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Ra".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["la_r".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
            ],
            controls: vec![
                ControlBlockDef {
                    id: "SinA".into(),
                    block_type: "SineSource".into(),
                    inputs: vec![],
                    out: "ref_a".into(),
                    params: [
                        ("amp".into(), ParamValue::from(0.8)),
                        ("freq".into(), ParamValue::from(50.0)),
                        ("phase_deg".into(), ParamValue::from(0.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmA_hi".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_a".into()],
                    out: "ga_hi".into(),
                    params: [
                        ("freq".into(), ParamValue::from(20_000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ControlBlockDef {
                    id: "PwmA_lo".into(),
                    block_type: "PWM".into(),
                    inputs: vec!["ref_a".into()],
                    out: "ga_lo".into(),
                    params: [
                        ("freq".into(), ParamValue::from(20_000.0)),
                        ("carrier_min".into(), ParamValue::from(-1.0)),
                        ("carrier_max".into(), ParamValue::from(1.0)),
                        ("invert".into(), ParamValue::from(1.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
            ],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["La.i".into()],
        };

        let res = run_simulation(&circuit).unwrap();
        // Verify EventQueue snapped to PWM zero-crossing edges (sub-steps strictly smaller than dt_max)
        let variable_step_hits = res
            .time
            .windows(2)
            .filter(|w| {
                let dt_i = w[1] - w[0];
                dt_i > 1e-12 && dt_i < 2.5e-6 - 1e-9
            })
            .count();
        assert!(
            variable_step_hits > 100,
            "Expected > 100 PWM EventQueue variable-step hits, got {}",
            variable_step_hits
        );

        let fft = compute_fft("La.i", &res.time, &res.signals["La.i"], Some(0.02), Some(0.06));
        assert!(
            (fft.fundamental_hz - 50.0).abs() <= 26.0,
            "Expected ~50 Hz fundamental, got {:.2} Hz",
            fft.fundamental_hz
        );
        assert!(
            fft.thd_pct < 10.0,
            "Expected 20kHz SPWM current THD < 10%, got {:.2}%",
            fft.thd_pct
        );
    }

    #[test]
    fn test_lu_cache_over_64_switches() {
        // P0-BE-2: Circuit with 70 IdealSwitches (> 64) to verify Dynamic Bitset LU Cache
        // does not overflow or collide when switches beyond bit 63 toggle.
        let mut electrical = vec![
            ElectricalComponent {
                id: "V1".into(),
                comp_type: "DCSource".into(),
                nodes: vec!["vin".into(), "gnd".into()],
                gate: None,
                params: [("v".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "Rload".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["vout".into(), "gnd".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
            },
        ];

        // 70 parallel switches between vin and vout: first 67 stay OFF (duty=0),
        // switch #68 (index > 64) switches at 10kHz duty=0.5!
        for i in 0..70 {
            let mut params = BTreeMap::new();
            params.insert("r_on".into(), ParamValue::from(1.0));
            params.insert("r_off".into(), ParamValue::from(1e6));
            if i == 68 {
                params.insert("freq".into(), ParamValue::from(10_000.0));
                params.insert("duty".into(), ParamValue::from(0.5));
            }
            electrical.push(ElectricalComponent {
                id: format!("SW{}", i),
                comp_type: "IdealSwitch".into(),
                nodes: vec!["vin".into(), "vout".into()],
                gate: None,
                params,
            });
        }

        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 5e-6,
                t_stop: 1e-3,
                solver: "backward_euler".into(),
            },
            electrical,
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["vout".into()],
        };

        let res = run_simulation(&circuit).unwrap();
        let m = compute_metrics_window(&res.time, &res.signals["vout"], Some(0.0), None);
        // When SW68 is ON: vout = 10 * 10/(10+1) = 9.09V; when OFF: vout ~ 0V -> avg ~ 4.55V
        assert!(
            m.max > 8.5 && m.min < 0.5,
            "Switch #68 (>64) did not toggle cleanly in Dynamic Bitset LU Cache: min={:.3}, max={:.3}",
            m.min,
            m.max
        );
        assert!(res.lu_cache_hits > 100);
    }

    #[test]
    fn test_dcm_diode_tr_bdf2_no_ringing() {
        // P0-BE-2: DCM Buck Converter in TR-BDF2 mode must match analytical DCM voltage
        // and show no artificial negative ringing when diode turns off.
        let mut circuit = make_buck_circuit(100e-6, 0.020, Some(0.5));
        circuit.simulation.solver = "tr_bdf2".into();

        let res = run_simulation(&circuit).unwrap();
        let vout_m = compute_metrics_window(&res.time, &res.signals["vout"], Some(0.015), None);
        let il_m = compute_metrics_window(&res.time, &res.signals["L1.i"], Some(0.015), None);
        let expected_dcm = 24.0 * 2.0 / (1.0 + (1.0_f64 + 4.0 * 0.4 / 0.25).sqrt());
        let err_pct = (vout_m.avg - expected_dcm).abs() / expected_dcm * 100.0;
        assert!(
            err_pct < 1.0,
            "TR-BDF2 DCM Vout avg = {:.4}V vs expected {:.4}V (err {:.3}%)",
            vout_m.avg,
            expected_dcm,
            err_pct
        );
        assert!(
            il_m.min >= -0.02,
            "Expected no negative DCM ringing in TR-BDF2, got L1.i min = {:.4}A",
            il_m.min
        );
        assert!(res.warnings.is_empty());
    }

    #[test]
    fn test_mcu_arduino_buck_pid_closed_loop() {
        use crate::schema::McuBlock;

        let arduino_pid = r#"
static double integral = 0.0;
static int step_count = 0;

void setup() {
    pinMode(9, OUTPUT);
    analogWriteFrequency(9, 20000.0);
    Serial.begin(115200);
    Serial.println("ARDUINO_BUCK_PID_START");
}

void loop() {
    int raw = analogRead(A0);
    double vout = (raw / 1023.0) * 24.0;
    double err = 12.0 - vout;
    double dt = 1.0 / 20000.0;

    double kp = 0.02;
    double ki = 18.0;
    double cand_i = integral + ki * err * dt;
    double u = kp * err + cand_i;
    if (u > 0.95) {
        if (err < 0.0) integral = cand_i;
        u = 0.95;
    } else if (u < 0.05) {
        if (err > 0.0) integral = cand_i;
        u = 0.05;
    } else {
        integral = cand_i;
    }

    int pwm_val = static_cast<int>(u * 255.0 + 0.5);
    analogWrite(9, constrain(pwm_val, 0, 255));

    if (step_count % 100 == 0) {
        Serial.print("Vout=");
        Serial.print(vout, 2);
        Serial.print("V Duty=");
        Serial.println(u, 3);
    }
    step_count++;
}
"#;
        let mut circuit = make_buck_circuit(470e-6, 0.030, None);
        circuit.simulation.solver = "tr_bdf2".into();
        if let Some(s1) = circuit.electrical.iter_mut().find(|c| c.id == "S1") {
            s1.gate = Some("gate1".into());
        }
        circuit.mcu = vec![McuBlock {
            id: "mcu1".into(),
            board: "arduino_uno".into(),
            firmware: None,
            code: Some(arduino_pid.into()),
            pins: [
                ("A0".into(), "vout".into()),
                ("D9".into(), "gate1".into()),
            ]
            .into_iter()
            .collect(),
            tick_hz: Some(20_000.0),
            vref: Some(24.0),
        }];

        let res = run_simulation(&circuit).expect("Arduino Buck PID co-simulation should succeed");
        let vout_m = compute_metrics_window(&res.time, &res.signals["vout"], Some(0.022), None);
        let err_pct = (vout_m.avg - 12.0).abs() / 12.0 * 100.0;
        assert!(
            err_pct < 1.5,
            "Arduino PID Buck Vout = {:.4}V (err {:.2}%)",
            vout_m.avg,
            err_pct
        );
        assert!(
            res.serial_logs
                .iter()
                .any(|l| l.mcu_id == "mcu1" && l.bus == "UART" && l.text.contains("ARDUINO_BUCK_PID_START")),
            "Expected boot Serial log entry"
        );
        assert!(
            res.serial_logs.len() >= 4,
            "Expected periodic Serial logs, got {}",
            res.serial_logs.len()
        );
    }

    #[test]
    fn test_diff_voltage_probe_measures_node_difference() {
        // Voltage divider: DCSource 24V -> R1 10 ohm -> mid -> R2 10 ohm -> gnd
        // V(vin) = 24V, V(mid) = 12V
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-5,
                t_stop: 1e-3,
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
                // Forward polarity across R1: V(vin) - V(mid) = +12.0V
                ElectricalComponent {
                    id: "VD1".into(),
                    comp_type: "DiffVoltageProbe".into(),
                    nodes: vec!["vin".into(), "mid".into()],
                    gate: None,
                    params: [("Name".into(), ParamValue::from("V(R1)"))]
                        .into_iter()
                        .collect(),
                },
                // Reversed polarity across R1 with default display name: V(mid) - V(vin) = -12.0V
                ElectricalComponent {
                    id: "VD2".into(),
                    comp_type: "DiffVoltageProbe".into(),
                    nodes: vec!["mid".into(), "vin".into()],
                    gate: None,
                    params: BTreeMap::new(),
                },
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec![],
        };

        let resolved = circuit.resolved_probe_signals();
        assert_eq!(
            resolved,
            vec![
                ("V(R1)".to_string(), "diff:VD1".to_string()),
                ("V(mid,vin)".to_string(), "diff:VD2".to_string()),
            ]
        );

        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid, "Unexpected lint error: {:?}", lint.diagnostics);

        let res = run_simulation(&circuit).expect("Voltage divider with DiffVoltageProbe runs");
        for (_, core_key) in &resolved {
            assert!(res.signals.contains_key(core_key), "Missing signal {}", core_key);
        }

        let vd1 = compute_metrics_window(&res.time, &res.signals["diff:VD1"], None, None);
        let vd2 = compute_metrics_window(&res.time, &res.signals["diff:VD2"], None, None);
        assert!(
            (vd1.avg - 12.0).abs() < 1e-4,
            "Expected VD1 = +12.0V, got {:.6}V",
            vd1.avg
        );
        assert!(
            (vd2.avg + 12.0).abs() < 1e-4,
            "Expected VD2 = -12.0V, got {:.6}V",
            vd2.avg
        );

        // Also verify fallback `probes: ["V(vin, mid)"]` syntax works without schematic probe blocks
        let mut fallback = circuit.clone();
        fallback.electrical.retain(|c| c.comp_type != "DiffVoltageProbe");
        fallback.probes = vec!["V(vin, mid)".into()];
        let fb_resolved = fallback.resolved_probe_signals();
        assert_eq!(
            fb_resolved,
            vec![("V(vin, mid)".to_string(), "diff:vin,mid".to_string())]
        );
        let fb_res = run_simulation(&fallback).unwrap();
        let fb_m = compute_metrics_window(&fb_res.time, &fb_res.signals["diff:vin,mid"], None, None);
        assert!((fb_m.avg - 12.0).abs() < 1e-4);
    }

    #[test]
    fn test_t0_initial_condition_v_init_and_parallel_dc_source() {
        // 1. RC discharging from v_init = 5.0V: at t = 0.0, vc[0] must be exactly ~5.0V (no dt offset)
        let rc = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-5,
                t_stop: 0.002,
                solver: "backward_euler".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "C1".into(),
                    comp_type: "Capacitor".into(),
                    nodes: vec!["vc".into(), "gnd".into()],
                    gate: None,
                    params: [
                        ("c".into(), ParamValue::from(1e-6)),
                        ("v_init".into(), ParamValue::from(5.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vc".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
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
            probes: vec!["V(vc)".into()],
        };
        let res = run_simulation(&rc).unwrap();
        assert_eq!(res.time[0], 0.0);
        assert!(
            (res.signals["vc"][0] as f64 - 5.0).abs() < 1e-3,
            "Expected vc(t=0) = 5.0V, got {:.6}V",
            res.signals["vc"][0]
        );

        // 2. Capacitor with v_init=0 directly in parallel with DCSource must NOT cause VOLTAGE_LOOP/SingularMatrix
        let parallel_dc = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-5,
                t_stop: 5e-4,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vp".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "C1".into(),
                    comp_type: "Capacitor".into(),
                    nodes: vec!["vp".into(), "gnd".into()],
                    gate: None,
                    params: [
                        ("c".into(), ParamValue::from(100e-6)),
                        ("v_init".into(), ParamValue::from(0.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vp".into(), "gnd".into()],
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
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(vp)".into()],
        };
        let res_p = run_simulation(&parallel_dc).unwrap();
        assert!((res_p.signals["vp"][0] as f64 - 24.0).abs() < 1e-4);
    }

    #[test]
    fn test_transformer_turns_ratio_and_isolation() {
        // 100V DC switched via simple inverter (or step-down n=2.0 -> 50V across Rload=25 ohm -> Is=2A, Ip=1A)
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 5e-6,
                t_stop: 0.002,
                solver: "backward_euler".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "Vp".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vpos".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "T1".into(),
                    comp_type: "Transformer".into(),
                    nodes: vec!["vpos".into(), "gnd".into(), "vs".into(), "gnd_s".into()],
                    gate: None,
                    params: [
                        ("n".into(), ParamValue::from(2.0)),
                        ("lm".into(), ParamValue::from(1.0)),
                        ("r_pri".into(), ParamValue::from(1e-3)),
                        ("r_sec".into(), ParamValue::from(1e-3)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "Rload".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vs".into(), "gnd_s".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(25.0))].into_iter().collect(),
                },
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
                    nodes: vec!["gnd_s".into()],
                    gate: None,
                    params: BTreeMap::new(),
                },
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(vs)".into(), "T1.ip".into(), "T1.is".into()],
        };
        let res = run_simulation(&circuit).unwrap();
        let vs_last = *res.signals["vs"].last().unwrap() as f64;
        let gnd_s_last = *res.signals["gnd_s"].last().unwrap() as f64;
        let v_sec = vs_last - gnd_s_last;
        let is_last = *res.signals["T1.is"].last().unwrap() as f64;
        assert!(
            (v_sec - 50.0).abs() < 0.2,
            "Expected secondary voltage ~50V (n=2.0), got {:.3}V (vs={:.3}V, gnd_s={:.3}V)",
            v_sec,
            vs_last,
            gnd_s_last
        );
        assert!(
            (is_last - 2.0).abs() < 0.05,
            "Expected secondary current ~2A, got {:.3}A",
            is_last
        );
    }

    #[test]
    fn test_pmsm_foc_example_runs_and_spins() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ex_path = manifest_dir
            .join("..")
            .join("..")
            .join("examples")
            .join("pmsm_foc_drive.esim.json");
        let raw = std::fs::read_to_string(&ex_path).expect("Read pmsm_foc_drive.esim.json");
        let circuit: CircuitFile = serde_json::from_str(&raw).expect("Parse pmsm_foc_drive");
        let lint = lint_circuit_result(&circuit);
        assert!(
            lint.valid && lint.diagnostics.is_empty(),
            "pmsm_foc_drive.esim.json lint issues: {:?}",
            lint.diagnostics
        );
        let res = run_simulation(&circuit).expect("pmsm_foc_drive simulation failed");
        let rpm = &res.signals["M1.rpm"];
        let max_rpm = rpm.iter().copied().fold(0.0_f32, f32::max);
        let torque = &res.signals["M1.torque_e"];
        let max_t = torque.iter().copied().map(f32::abs).fold(0.0_f32, f32::max);
        assert!(max_rpm > 100.0, "Expected PMSM to accelerate, max rpm = {}", max_rpm);
        assert!(max_t > 0.1, "Expected PMSM electromagnetic torque, max |Te| = {}", max_t);
    }

    #[test]
    fn test_induction_motor_and_bldc_spin_under_3ph_inverter() {
        let make_drive = |motor_type: &str, params: BTreeMap<String, ParamValue>| CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 10e-6,
                t_stop: 0.05,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "Vp".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vpos".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Vn".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["gnd".into(), "vneg".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(),
                    comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()],
                    gate: None,
                    params: BTreeMap::new(),
                },
                ElectricalComponent { id: "Sa_hi".into(), comp_type: "IdealSwitch".into(), nodes: vec!["vpos".into(), "va".into()], gate: Some("ga_hi".into()), params: [("r_on".into(), ParamValue::from(1e-3)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect() },
                ElectricalComponent { id: "Sa_lo".into(), comp_type: "IdealSwitch".into(), nodes: vec!["va".into(), "vneg".into()], gate: Some("ga_lo".into()), params: [("r_on".into(), ParamValue::from(1e-3)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect() },
                ElectricalComponent { id: "Sb_hi".into(), comp_type: "IdealSwitch".into(), nodes: vec!["vpos".into(), "vb".into()], gate: Some("gb_hi".into()), params: [("r_on".into(), ParamValue::from(1e-3)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect() },
                ElectricalComponent { id: "Sb_lo".into(), comp_type: "IdealSwitch".into(), nodes: vec!["vb".into(), "vneg".into()], gate: Some("gb_lo".into()), params: [("r_on".into(), ParamValue::from(1e-3)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect() },
                ElectricalComponent { id: "Sc_hi".into(), comp_type: "IdealSwitch".into(), nodes: vec!["vpos".into(), "vc".into()], gate: Some("gc_hi".into()), params: [("r_on".into(), ParamValue::from(1e-3)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect() },
                ElectricalComponent { id: "Sc_lo".into(), comp_type: "IdealSwitch".into(), nodes: vec!["vc".into(), "vneg".into()], gate: Some("gc_lo".into()), params: [("r_on".into(), ParamValue::from(1e-3)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect() },
                ElectricalComponent { id: "M1".into(), comp_type: motor_type.into(), nodes: vec!["va".into(), "vb".into(), "vc".into()], gate: None, params },
            ],
            controls: vec![
                ControlBlockDef { id: "SinA".into(), block_type: "SineSource".into(), inputs: vec![], out: "ra".into(), params: [("amp".into(), ParamValue::from(0.8)), ("freq".into(), ParamValue::from(50.0)), ("phase_deg".into(), ParamValue::from(0.0))].into_iter().collect() },
                ControlBlockDef { id: "SinB".into(), block_type: "SineSource".into(), inputs: vec![], out: "rb".into(), params: [("amp".into(), ParamValue::from(0.8)), ("freq".into(), ParamValue::from(50.0)), ("phase_deg".into(), ParamValue::from(-120.0))].into_iter().collect() },
                ControlBlockDef { id: "SinC".into(), block_type: "SineSource".into(), inputs: vec![], out: "rc".into(), params: [("amp".into(), ParamValue::from(0.8)), ("freq".into(), ParamValue::from(50.0)), ("phase_deg".into(), ParamValue::from(-240.0))].into_iter().collect() },
                ControlBlockDef { id: "PAh".into(), block_type: "PWM".into(), inputs: vec!["ra".into()], out: "ga_hi".into(), params: [("freq".into(), ParamValue::from(5000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0))].into_iter().collect() },
                ControlBlockDef { id: "PAl".into(), block_type: "PWM".into(), inputs: vec!["ra".into()], out: "ga_lo".into(), params: [("freq".into(), ParamValue::from(5000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(1.0))].into_iter().collect() },
                ControlBlockDef { id: "PBh".into(), block_type: "PWM".into(), inputs: vec!["rb".into()], out: "gb_hi".into(), params: [("freq".into(), ParamValue::from(5000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0))].into_iter().collect() },
                ControlBlockDef { id: "PBl".into(), block_type: "PWM".into(), inputs: vec!["rb".into()], out: "gb_lo".into(), params: [("freq".into(), ParamValue::from(5000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(1.0))].into_iter().collect() },
                ControlBlockDef { id: "PCh".into(), block_type: "PWM".into(), inputs: vec!["rc".into()], out: "gc_hi".into(), params: [("freq".into(), ParamValue::from(5000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0))].into_iter().collect() },
                ControlBlockDef { id: "PCl".into(), block_type: "PWM".into(), inputs: vec!["rc".into()], out: "gc_lo".into(), params: [("freq".into(), ParamValue::from(5000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(1.0))].into_iter().collect() },
            ],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["M1.rpm".into()],
        };

        let im = make_drive("InductionMotor", [
            ("rs".into(), ParamValue::from(0.8)),
            ("rr".into(), ParamValue::from(0.6)),
            ("ls".into(), ParamValue::from(0.08)),
            ("lr".into(), ParamValue::from(0.08)),
            ("lm".into(), ParamValue::from(0.075)),
            ("p".into(), ParamValue::from(2.0)),
            ("j".into(), ParamValue::from(0.005)),
            ("b".into(), ParamValue::from(0.001)),
            ("t_load".into(), ParamValue::from(0.0)),
        ].into_iter().collect());
        let res_im = run_simulation(&im).unwrap();
        let rpm_im = *res_im.signals["M1.rpm"].last().unwrap();
        assert!(rpm_im > 10.0, "Expected InductionMotor to spin, got {} RPM", rpm_im);

        let bldc = make_drive("BLDC", [
            ("rs".into(), ParamValue::from(0.5)),
            ("ls".into(), ParamValue::from(1e-3)),
            ("ke".into(), ParamValue::from(0.08)),
            ("kt".into(), ParamValue::from(0.08)),
            ("p".into(), ParamValue::from(4.0)),
            ("j".into(), ParamValue::from(0.0005)),
            ("b".into(), ParamValue::from(0.0005)),
            ("t_load".into(), ParamValue::from(0.0)),
        ].into_iter().collect());
        let res_bldc = run_simulation(&bldc).unwrap();
        let max_t = res_bldc.signals["M1.torque_e"]
            .iter()
            .copied()
            .map(f32::abs)
            .fold(0.0_f32, f32::max);
        assert!(max_t > 0.1, "Expected BLDC to generate torque, max |Te| = {}", max_t);
    }

    #[test]
    fn test_current_probe_custom_name_and_preserves_vout() {
        // (a) CurrentProbe renamed to "I(load)" measures exact 2.4 A through 24V / 10 ohm
        let simple = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-5,
                t_stop: 1e-3,
                solver: "tr_bdf2".into(),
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
                    id: "IP1".into(),
                    comp_type: "CurrentProbe".into(),
                    nodes: vec!["vin".into(), "net_load".into()],
                    gate: None,
                    params: [("Name".into(), ParamValue::from("I(load)"))]
                        .into_iter()
                        .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["net_load".into(), "gnd".into()],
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
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec![],
        };
        let lint_s = lint_circuit_result(&simple);
        assert!(lint_s.valid && lint_s.diagnostics.is_empty(), "{:?}", lint_s.diagnostics);
        let probes = simple.resolved_probe_signals();
        assert_eq!(probes, vec![("I(load)".to_string(), "IP1.i".to_string())]);
        let res_s = run_simulation(&simple).unwrap();
        let i_load = *res_s.signals["IP1.i"].last().unwrap() as f64;
        assert!(
            (i_load - 2.4).abs() < 1e-3,
            "Expected I(load) = 2.4 A, got {:.4} A",
            i_load
        );

        // (b) CurrentProbe placed next to `vout` in closed-loop Buck+PI does NOT erase `vout`
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let pi_path = manifest_dir
            .join("..")
            .join("..")
            .join("examples")
            .join("buck_closed_loop_pi.esim.json");
        let raw = std::fs::read_to_string(&pi_path).unwrap();
        let pi_circuit: CircuitFile = serde_json::from_str(&raw).unwrap();
        let lint_pi = lint_circuit_result(&pi_circuit);
        assert!(
            lint_pi.valid && lint_pi.diagnostics.is_empty(),
            "buck_closed_loop_pi with real CurrentProbe/VoltageProbe failed lint: {:?}",
            lint_pi.diagnostics
        );
        let res_pi = run_simulation(&pi_circuit).unwrap();
        let vout_m = compute_metrics_window(&res_pi.time, &res_pi.signals["vout"], Some(0.022), None);
        let il_m = compute_metrics_window(&res_pi.time, &res_pi.signals["IP1.i"], Some(0.022), None);
        assert!((vout_m.avg - 12.0).abs() < 0.25, "Expected Vout ~12V, got {:.3}V", vout_m.avg);
        assert!((il_m.avg - 1.2).abs() < 0.05, "Expected IP1.i ~1.2A, got {:.3}A", il_m.avg);
    }

    #[test]
    fn test_electrical_high_z_gate_on_mosfet() {
        // DCSource (24V) -> R_gate (10k) -> MOSFET.gate: no FLOATING_NODE, MOSFET turns ON cleanly
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 1e-5,
                t_stop: 1e-3,
                solver: "tr_bdf2".into(),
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
                    id: "R2".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vin".into(), "g_node".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(10_000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "S1".into(),
                    comp_type: "MOSFET".into(),
                    nodes: vec!["vin".into(), "vout".into(), "g_node".into()],
                    gate: None,
                    params: [
                        ("r_on".into(), ParamValue::from(1e-3)),
                        ("r_off".into(), ParamValue::from(1e6)),
                        ("v_th".into(), ParamValue::from(2.5)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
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
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(vout)".into(), "V(g_node)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(
            lint.valid && lint.diagnostics.is_empty(),
            "Expected 0 lint errors/warnings for R2->MOSFET.gate, got: {:?}",
            lint.diagnostics
        );
        let res = run_simulation(&circuit).unwrap();
        let vout = *res.signals["vout"].last().unwrap() as f64;
        let vgate = *res.signals["g_node"].last().unwrap() as f64;
        assert!((vgate - 24.0).abs() < 0.05, "Expected V(g_node) ~24V, got {:.3}V", vgate);
        assert!((vout - 24.0).abs() < 0.05, "Expected MOSFET ON (Vout ~24V), got {:.3}V", vout);
    }

    #[test]
    fn test_pulse_voltage_source_load_and_mosfet_gate() {
        // PulseVoltageSource (0..12V, 10kHz, duty=0.5) drives MOSFET gate through Rg=100 ohm
        let circuit = CircuitFile {
            schema_version: "0.2".into(),
            simulation: SimulationConfig {
                dt_max: 2e-6,
                t_stop: 2e-3,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "Vbus".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Vpulse".into(),
                    comp_type: "PulseVoltageSource".into(),
                    nodes: vec!["vg_src".into(), "gnd".into()],
                    gate: None,
                    params: [
                        ("v_low".into(), ParamValue::from(0.0)),
                        ("v_high".into(), ParamValue::from(12.0)),
                        ("freq".into(), ParamValue::from(10_000.0)),
                        ("duty".into(), ParamValue::from(0.5)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "Rg".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vg_src".into(), "vg".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Q1".into(),
                    comp_type: "MOSFET".into(),
                    nodes: vec!["vin".into(), "vload".into(), "vg".into()],
                    gate: None,
                    params: [
                        ("r_on".into(), ParamValue::from(1e-3)),
                        ("r_off".into(), ParamValue::from(1e6)),
                        ("v_th".into(), ParamValue::from(2.5)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "Rload".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vload".into(), "gnd".into()],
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
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(vload)".into(), "V(vg)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(
            lint.valid && lint.diagnostics.is_empty(),
            "PulseVoltageSource + MOSFET lint issues: {:?}",
            lint.diagnostics
        );
        let res = run_simulation(&circuit).unwrap();
        let m_load = compute_metrics_window(&res.time, &res.signals["vload"], Some(0.001), None);
        let m_vg = compute_metrics_window(&res.time, &res.signals["vg"], Some(0.001), None);
        assert!((m_vg.avg - 6.0).abs() < 0.2, "Expected V(vg) avg ~6V, got {:.3}V", m_vg.avg);
        assert!((m_load.avg - 12.0).abs() < 0.3, "Expected V(vload) avg ~12V, got {:.3}V", m_load.avg);
        assert!(m_load.max > 23.5 && m_load.min < 0.1);
    }

    #[test]
    fn test_ac_source_rms_and_phase() {
        // ACVoltageSource with v_rms = 230V, freq = 50Hz across R1 = 23 ohm -> V_rms=230V, I_rms=10A
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 50e-6,
                t_stop: 0.04,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "VAC1".into(),
                    comp_type: "ACVoltageSource".into(),
                    nodes: vec!["vac".into(), "gnd".into()],
                    gate: None,
                    params: [
                        ("v_rms".into(), ParamValue::from(230.0)),
                        ("freq".into(), ParamValue::from(50.0)),
                        ("phase".into(), ParamValue::from(0.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vac".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(23.0))].into_iter().collect(),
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
            probes: vec!["V(vac)".into(), "I(R1)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid && lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);
        let res = run_simulation(&circuit).unwrap();
        let mv = compute_metrics_window(&res.time, &res.signals["vac"], Some(0.02), Some(0.04));
        let mi = compute_metrics_window(&res.time, &res.signals["R1.i"], Some(0.02), Some(0.04));
        assert!((mv.rms - 230.0).abs() < 0.5, "Expected V_rms ~230V, got {:.2}V", mv.rms);
        assert!((mi.rms - 10.0).abs() < 0.05, "Expected I_rms ~10A, got {:.3}A", mi.rms);
        assert!(mv.overshoot_pct.is_none(), "Pure AC voltage should have overshoot_pct == None");
    }

    #[test]
    fn test_report6_ac_source_with_vprobe_only() {
        // [R6-BE-1]: ACSource (311V, 50Hz, 0deg) + GND + VoltageProbe (no load resistor)
        // Must pass linter with 0 errors/warnings and produce 311*sin(2*pi*50*t) (RMS ~ 219.9V).
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 100e-6,
                t_stop: 0.04,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "VAC1".into(),
                    comp_type: "ACSource".into(),
                    nodes: vec!["vac".into(), "gnd".into()],
                    gate: None,
                    params: [
                        ("v_amp".into(), ParamValue::from(311.0)),
                        ("freq".into(), ParamValue::from(50.0)),
                        ("phase".into(), ParamValue::from(0.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "VP1".into(),
                    comp_type: "VoltageProbe".into(),
                    nodes: vec!["vac".into()],
                    gate: None,
                    params: [("name".into(), ParamValue::from("v_ac"))].into_iter().collect(),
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
            probes: vec!["V(vac)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(
            lint.valid && lint.diagnostics.is_empty(),
            "Report #6 ACSource + VoltageProbe should have 0 diagnostics, got: {:?}",
            lint.diagnostics
        );
        let res = run_simulation(&circuit).unwrap();
        let mv = compute_metrics_window(&res.time, &res.signals["vac"], Some(0.02), Some(0.04));
        assert!((mv.rms - 219.91).abs() < 1.0, "Expected V_rms ~219.9V, got {:.2}V", mv.rms);
        assert!((mv.max - 311.0).abs() < 1.5, "Expected V_max ~311V, got {:.2}V", mv.max);
    }

    #[test]
    fn test_rlc_level2_physics() {
        // 1) Resistor L1 vs L2 self-heating: V=10V, R=10 ohm -> P=10W; with r_th=25 C/W, dT=250C, tempco=0.004 -> R_eff ~ 20 ohm -> lower I
        let make_r_circuit = |level: f64| CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 1e-4, t_stop: 0.002, solver: "tr_bdf2".into() },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(), comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()], gate: None,
                    params: [("v".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R1".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vin".into(), "gnd".into()], gate: None,
                    params: [
                        ("r".into(), ParamValue::from(10.0)),
                        ("model_level".into(), ParamValue::from(level)),
                        ("tempco".into(), ParamValue::from(0.004)),
                        ("r_th".into(), ParamValue::from(25.0)),
                        ("t_amb".into(), ParamValue::from(25.0)),
                    ].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["I(R1)".into()],
        };
        let r_l1 = run_simulation(&make_r_circuit(1.0)).unwrap();
        let r_l2 = run_simulation(&make_r_circuit(2.0)).unwrap();
        let i_l1 = *r_l1.signals["R1.i"].last().unwrap();
        let i_l2 = *r_l2.signals["R1.i"].last().unwrap();
        assert!((i_l1 - 1.0).abs() < 1e-3, "L1 R current should be 1A, got {}", i_l1);
        assert!(i_l2 < 0.75 && i_l2 > 0.4, "L2 self-heating R current should drop below 1A, got {}", i_l2);

        // 2) Capacitor L1 vs L2 (ESR causes immediate voltage jump across C node at t > 0)
        let make_c_circuit = |level: f64| CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 1e-5, t_stop: 0.001, solver: "be".into() },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(), comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()], gate: None,
                    params: [("v".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R1".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vin".into(), "vc".into()], gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "C1".into(), comp_type: "Capacitor".into(),
                    nodes: vec!["vc".into(), "gnd".into()], gate: None,
                    params: [
                        ("c".into(), ParamValue::from(100e-6)),
                        ("model_level".into(), ParamValue::from(level)),
                        ("esr".into(), ParamValue::from(2.5)),
                        ("r_leak".into(), ParamValue::from(1e6)),
                    ].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["V(vc)".into()],
        };
        let c_l1 = run_simulation(&make_c_circuit(1.0)).unwrap();
        let c_l2 = run_simulation(&make_c_circuit(2.0)).unwrap();
        let vc_l1_step1 = c_l1.signals["vc"][1];
        let vc_l2_step1 = c_l2.signals["vc"][1];
        assert!(
            vc_l2_step1 > vc_l1_step1 + 1.0,
            "L2 Capacitor ESR should create immediate IR jump: L1={:.3}V, L2={:.3}V",
            vc_l1_step1,
            vc_l2_step1
        );

        // 3) Inductor L2 (dcr + i_sat + core_loss_k) produces thermal loss and lower steady-state current
        let l_circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 50e-6, t_stop: 0.01, solver: "tr_bdf2".into() },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(), comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()], gate: None,
                    params: [("v".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "L1".into(), comp_type: "Inductor".into(),
                    nodes: vec!["vin".into(), "vl".into()], gate: None,
                    params: [
                        ("l".into(), ParamValue::from(1e-3)),
                        ("model_level".into(), ParamValue::from(2.0)),
                        ("dcr".into(), ParamValue::from(2.0)),
                        ("i_sat".into(), ParamValue::from(1.5)),
                        ("core_loss_k".into(), ParamValue::from(0.05)),
                    ].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R1".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vl".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(3.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["I(L1)".into(), "V(vl)".into()],
        };
        let l_res = run_simulation(&l_circuit).unwrap();
        let i_ss = *l_res.signals["L1.i"].last().unwrap();
        // With R=3 + DCR=2 = 5 ohm, steady-state current ~ 10V / 5 ohm = 2.0A
        assert!((i_ss - 2.0).abs() < 0.1, "Inductor L2 steady-state I should be ~2A (DCR=2), got {:.3}A", i_ss);
        let thermal = crate::thermal::analyze_thermal(&l_circuit, &l_res, None);
        let l_loss = thermal.devices.iter().find(|c| c.id == "L1").unwrap();
        assert!(l_loss.p_total_w > 7.5, "Inductor L2 should report DCR+core loss, got {:.2}W", l_loss.p_total_w);
    }

    #[test]
    fn test_active_components_and_galvanic_isolation() {
        // 1) ZenerDiode clamps 12V via 1k ohm to ~5.1V
        let zener_circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 1e-4, t_stop: 0.002, solver: "tr_bdf2".into() },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(), comp_type: "DCSource".into(),
                    nodes: vec!["vin".into(), "gnd".into()], gate: None,
                    params: [("v".into(), ParamValue::from(12.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R1".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vin".into(), "vz".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "DZ1".into(), comp_type: "ZenerDiode".into(),
                    nodes: vec!["gnd".into(), "vz".into()], gate: None,
                    params: [
                        ("v_z".into(), ParamValue::from(5.1)),
                        ("r_z".into(), ParamValue::from(5.0)),
                    ].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["V(vz)".into()],
        };
        let z_res = run_simulation(&zener_circuit).unwrap();
        let vz = *z_res.signals["vz"].last().unwrap();
        assert!((vz - 5.13).abs() < 0.15, "Zener should clamp to ~5.13V, got {:.3}V", vz);

        // 2) OpAmp non-inverting amplifier: R1=1k, R2=1k -> gain = 2.0, Vin=2V -> Vout ~ 4V
        let opamp_circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 1e-4, t_stop: 0.002, solver: "tr_bdf2".into() },
            electrical: vec![
                ElectricalComponent {
                    id: "Vin".into(), comp_type: "DCSource".into(),
                    nodes: vec!["vp".into(), "gnd".into()], gate: None,
                    params: [("v".into(), ParamValue::from(2.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "U1".into(), comp_type: "OpAmp".into(),
                    nodes: vec!["vp".into(), "vn".into(), "vout".into()], gate: None,
                    params: [
                        ("gain".into(), ParamValue::from(1e5)),
                        ("v_sat_pos".into(), ParamValue::from(15.0)),
                        ("v_sat_neg".into(), ParamValue::from(-15.0)),
                    ].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R1".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vn".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "R2".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vout".into(), "vn".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rload".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vout".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(10_000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["V(vout)".into()],
        };
        let oa_res = run_simulation(&opamp_circuit).unwrap();
        let vout_oa = *oa_res.signals["vout"].last().unwrap();
        assert!((vout_oa - 4.0).abs() < 0.05, "OpAmp non-inverting gain=2 should give ~4.0V, got {:.3}V", vout_oa);

        // 3) Optocoupler + IsolatedGround (GNDn) galvanic isolation test
        let opto_circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 1e-4, t_stop: 0.002, solver: "tr_bdf2".into() },
            electrical: vec![
                ElectricalComponent {
                    id: "Vpri".into(), comp_type: "DCSource".into(),
                    nodes: vec!["v1".into(), "gnd".into()], gate: None,
                    params: [("v".into(), ParamValue::from(5.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rled".into(), comp_type: "Resistor".into(),
                    nodes: vec!["v1".into(), "anode".into()], gate: None,
                    params: [("r".into(), ParamValue::from(330.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "OPTO1".into(), comp_type: "Optocoupler".into(),
                    nodes: vec!["anode".into(), "gnd".into(), "col".into(), "gnd_iso".into()],
                    gate: None,
                    params: [("ctr".into(), ParamValue::from(1.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Vsec".into(), comp_type: "DCSource".into(),
                    nodes: vec!["vcc_iso".into(), "gnd_iso".into()], gate: None,
                    params: [("v".into(), ParamValue::from(12.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rpull".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vcc_iso".into(), "col".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
                ElectricalComponent {
                    id: "GND2".into(), comp_type: "IsolatedGround".into(),
                    nodes: vec!["gnd_iso".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["V(col)".into(), "V(gnd_iso)".into()],
        };
        let lint = lint_circuit_result(&opto_circuit);
        assert!(lint.valid, "Optocoupler + IsolatedGround lint failed: {:?}", lint.diagnostics);
        let opto_res = run_simulation(&opto_circuit).unwrap();
        let v_col = *opto_res.signals["col"].last().unwrap();
        let v_gnd_iso = *opto_res.signals["gnd_iso"].last().unwrap();
        assert!(
            (v_col - v_gnd_iso) < 1.0,
            "Optocoupler should pull collector low when LED is driven: V(col)={:.3}V, V(gnd_iso)={:.3}V",
            v_col,
            v_gnd_iso
        );

        // 4) BJT (NPN) + Relay + VoltageRegulator + Thyristor (SCR) smoke/physics check
        let active_circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 1e-4, t_stop: 0.005, solver: "tr_bdf2".into() },
            electrical: vec![
                ElectricalComponent {
                    id: "V12".into(), comp_type: "DCSource".into(),
                    nodes: vec!["v12".into(), "gnd".into()], gate: None,
                    params: [("v".into(), ParamValue::from(12.0))].into_iter().collect(),
                },
                // VoltageRegulator 12V -> 5V
                ElectricalComponent {
                    id: "REG1".into(), comp_type: "VoltageRegulator".into(),
                    nodes: vec!["v12".into(), "gnd".into(), "v5".into()], gate: None,
                    params: [("v_out".into(), ParamValue::from(5.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rreg".into(), comp_type: "Resistor".into(),
                    nodes: vec!["v5".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                // BJT NPN driven from 5V via 10k pulls collector low from 12V via 1k
                ElectricalComponent {
                    id: "Rb".into(), comp_type: "Resistor".into(),
                    nodes: vec!["v5".into(), "vb".into()], gate: None,
                    params: [("r".into(), ParamValue::from(10_000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rc".into(), comp_type: "Resistor".into(),
                    nodes: vec!["v12".into(), "vc".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Q1".into(), comp_type: "BJT".into(),
                    nodes: vec!["vc".into(), "vb".into(), "gnd".into()], gate: None,
                    params: [("type".into(), ParamValue::from("NPN")), ("beta".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                // Relay coil driven by 12V closes NO contact -> v_rel ~ 12V
                ElectricalComponent {
                    id: "K1".into(), comp_type: "Relay".into(),
                    nodes: vec!["v12".into(), "gnd".into(), "v12".into(), "v_rel".into()], gate: None,
                    params: [("v_coil_on".into(), ParamValue::from(6.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rrel".into(), comp_type: "Resistor".into(),
                    nodes: vec!["v_rel".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                // Thyristor (SCR) gated by 5V latches ON -> v_scr_k ~ 11V
                ElectricalComponent {
                    id: "SCR1".into(), comp_type: "Thyristor".into(),
                    nodes: vec!["v12".into(), "v_scr_k".into(), "v5".into()], gate: None,
                    params: [("v_th".into(), ParamValue::from(1.0)), ("v_f".into(), ParamValue::from(1.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rscr".into(), comp_type: "Resistor".into(),
                    nodes: vec!["v_scr_k".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["V(v5)".into(), "V(vc)".into(), "V(v_rel)".into(), "V(v_scr_k)".into()],
        };
        let a_res = run_simulation(&active_circuit).unwrap();
        let v5 = *a_res.signals["v5"].last().unwrap();
        let vc = *a_res.signals["vc"].last().unwrap();
        let v_rel = *a_res.signals["v_rel"].last().unwrap();
        let v_scr_k = *a_res.signals["v_scr_k"].last().unwrap();
        assert!((v5 - 5.0).abs() < 0.1, "VoltageRegulator expected ~5.0V, got {:.3}V", v5);
        assert!(vc < 1.0, "BJT NPN should saturate low, got V(vc)={:.3}V", vc);
        assert!(v_rel > 11.5, "Relay NO contact should close to ~12V, got {:.3}V", v_rel);
        assert!(v_scr_k > 10.0, "Thyristor SCR should latch ON (~11V), got {:.3}V", v_scr_k);
    }

    #[test]
    fn test_v1_1_new_sources() {
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig { dt_max: 50e-6, t_stop: 0.003, solver: "tr_bdf2".into() },
            electrical: vec![
                // SawtoothVoltageSource: 0..10V @ 1kHz
                ElectricalComponent {
                    id: "VSAW".into(), comp_type: "SawtoothVoltageSource".into(),
                    nodes: vec!["vsaw".into(), "gnd".into()], gate: None,
                    params: [
                        ("v_amp".into(), ParamValue::from(10.0)),
                        ("freq".into(), ParamValue::from(1000.0)),
                        ("duty".into(), ParamValue::from(0.5)),
                        ("mode".into(), ParamValue::from("full")),
                    ].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rsaw".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vsaw".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                // MultiStepVoltageSource: 0V -> 12V @ 1ms -> 24V @ 2ms
                ElectricalComponent {
                    id: "VSTEP".into(), comp_type: "MultiStepVoltageSource".into(),
                    nodes: vec!["vstep".into(), "gnd".into()], gate: None,
                    params: [("steps".into(), ParamValue::from("0:0, 0.001:12, 0.002:24"))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rstep".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vstep".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                // DCCurrentSource: 2A into 10 ohm -> 20V
                ElectricalComponent {
                    id: "IDC1".into(), comp_type: "DCCurrentSource".into(),
                    nodes: vec!["vidc".into(), "gnd".into()], gate: None,
                    params: [("i_dc".into(), ParamValue::from(2.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Ridc".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vidc".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                // VoltageNoiseSource: v_rms = 1.0V
                ElectricalComponent {
                    id: "VNOISE".into(), comp_type: "VoltageNoiseSource".into(),
                    nodes: vec!["vnoise".into(), "gnd".into()], gate: None,
                    params: [("v_rms".into(), ParamValue::from(1.0)), ("seed".into(), ParamValue::from(42.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rvn".into(), comp_type: "Resistor".into(),
                    nodes: vec!["vnoise".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(1000.0))].into_iter().collect(),
                },
                // CurrentNoiseSource: i_rms = 0.5A into 10 ohm -> ~5V rms
                ElectricalComponent {
                    id: "INOISE".into(), comp_type: "CurrentNoiseSource".into(),
                    nodes: vec!["inoise".into(), "gnd".into()], gate: None,
                    params: [("i_rms".into(), ParamValue::from(0.5)), ("seed".into(), ParamValue::from(99.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "Rin".into(), comp_type: "Resistor".into(),
                    nodes: vec!["inoise".into(), "gnd".into()], gate: None,
                    params: [("r".into(), ParamValue::from(10.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(), comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
                },
            ],
            controls: vec![], mcu: vec![], layout: Layout::default(),
            probes: vec!["V(vsaw)".into(), "V(vstep)".into(), "V(vidc)".into(), "V(vnoise)".into(), "V(inoise)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid && lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);
        let res = run_simulation(&circuit).unwrap();
        let msaw = compute_metrics_window(&res.time, &res.signals["vsaw"], Some(0.001), Some(0.003));
        assert!(
            msaw.avg.abs() < 0.5 && msaw.max > 9.0 && msaw.min < -9.0,
            "Sawtooth full-mode expected bipolar [-10, +10]V: avg={:.2}, min={:.2}, max={:.2}",
            msaw.avg,
            msaw.min,
            msaw.max
        );
        let vstep_end = *res.signals["vstep"].last().unwrap();
        assert!((vstep_end - 24.0).abs() < 0.1, "MultiStep end expected 24V, got {:.2}V", vstep_end);
        let vidc = *res.signals["vidc"].last().unwrap();
        assert!((vidc - 20.0).abs() < 0.1, "DCCurrentSource 2A*10ohm expected 20V, got {:.2}V", vidc);
        let mvn = compute_metrics_window(&res.time, &res.signals["vnoise"], None, None);
        let min = compute_metrics_window(&res.time, &res.signals["inoise"], None, None);
        assert!(mvn.rms > 0.3 && mvn.rms < 2.5, "VoltageNoise rms out of range: {:.3}", mvn.rms);
        assert!(min.rms > 1.5 && min.rms < 12.0, "CurrentNoise*10ohm rms out of range: {:.3}", min.rms);
    }

    #[test]
    fn test_sim_control_override_and_latest_wins_over_stale_simulation() {
        // [V1.2-BE-1] Regression test for Report V1.2.0:
        // Stale `circuit.simulation.t_stop = 0.1` (100 ms) must be overridden by a newly placed
        // `SimControl` (`SIM2`, `t_stop = 0.01` / 10 ms) — including aliases (`total_time`, `time_step`)
        // and when multiple SimControl blocks exist (latest in `electrical[]` wins).
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 200e-6,
                t_stop: 0.1, // stale 100 ms
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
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
                    params: [("r".into(), ParamValue::from(100.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "GND1".into(),
                    comp_type: "Ground".into(),
                    nodes: vec!["gnd".into()],
                    gate: None,
                    params: BTreeMap::new(),
                },
                ElectricalComponent {
                    id: "SIM2".into(),
                    comp_type: "SimControl".into(),
                    nodes: vec![],
                    gate: None,
                    params: [
                        ("t_stop".into(), ParamValue::from(0.01)),
                        ("time_step".into(), ParamValue::from(50e-6)),
                    ]
                    .into_iter()
                    .collect(),
                },
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(vin)".into()],
        };

        let canonical = circuit.canonicalize_for_simulation();
        assert!(
            (canonical.simulation.t_stop - 0.01).abs() < 1e-12,
            "Expected canonical t_stop == 0.01, got {}",
            canonical.simulation.t_stop
        );
        assert!(
            (canonical.simulation.dt_max - 50e-6).abs() < 1e-12,
            "Expected canonical dt_max == 50e-6, got {}",
            canonical.simulation.dt_max
        );

        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid && lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);

        let res = run_simulation(&circuit).unwrap();
        let t_end = *res.time.last().unwrap();
        assert!(
            (t_end - 0.01).abs() < 1e-4,
            "Expected simulation to stop at 10 ms (0.01 s), got {:.6} s",
            t_end
        );

        // Multiple SimControl blocks: latest (`SIM3` with `total_time = "5m"`) overrides earlier (`SIM2`)
        let mut multi = circuit.clone();
        multi.electrical.push(ElectricalComponent {
            id: "SIM3".into(),
            comp_type: "SimControl".into(),
            nodes: vec![],
            gate: None,
            params: [
                ("total_time".into(), ParamValue::from("5m")),
                ("dt".into(), ParamValue::from("25u")),
            ]
            .into_iter()
            .collect(),
        });
        let multi_canon = multi.canonicalize_for_simulation();
        assert!((multi_canon.simulation.t_stop - 0.005).abs() < 1e-12);
        assert!((multi_canon.simulation.dt_max - 25e-6).abs() < 1e-12);
        let multi_res = run_simulation(&multi).unwrap();
        let multi_t_end = *multi_res.time.last().unwrap();
        assert!(
            (multi_t_end - 0.005).abs() < 1e-4,
            "Expected latest SimControl SIM3 to stop at 5 ms, got {:.6} s",
            multi_t_end
        );
    }

    #[test]
    fn test_ac_source_vpk_alias_311v() {
        // [V1.3-00]: ACSource with Vpk="311", Freq="50", Phase="0" must output 311V peak (Vrms ~ 220V)
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 100e-6,
                t_stop: 0.04,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "VAC1".into(),
                    comp_type: "ACSource".into(),
                    nodes: vec!["vac".into(), "gnd".into()],
                    gate: None,
                    params: [
                        ("Vpk".into(), ParamValue::from("311")),
                        ("Freq".into(), ParamValue::from("50")),
                        ("Phase".into(), ParamValue::from("0")),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vac".into(), "gnd".into()],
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
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(vac)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid && lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);
        let res = run_simulation(&circuit).unwrap();
        let mv = compute_metrics_window(&res.time, &res.signals["vac"], Some(0.02), Some(0.04));
        assert!((mv.max - 311.0).abs() < 1.5, "Expected Vpk ~311V, got {:.2}V", mv.max);
        assert!((mv.rms - 219.91).abs() < 1.0, "Expected Vrms ~220V, got {:.2}V", mv.rms);
    }

    #[test]
    fn test_dc_motor_steady_state_speed() {
        // 24V DC into DCMotor (ra=0.5, la=2m, ke=0.1, kt=0.1, j=0.002, b=0.001, t_load=0.2)
        // Steady state: T_e = kt*i_a = t_load + b*omega  =>  i_a = (t_load + b*omega)/kt
        // V = ra*i_a + ke*omega => omega_ss = (V - ra*t_load/kt) / (ke + ra*b/kt)
        // = (24 - 0.5*0.2/0.1) / (0.1 + 0.5*0.001/0.1) = 23.0 / 0.105 = 219.0476 rad/s
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 500e-6,
                t_stop: 0.8,
                solver: "tr_bdf2".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["v24".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "M1".into(),
                    comp_type: "DCMotor".into(),
                    nodes: vec!["v24".into(), "gnd".into()],
                    gate: None,
                    params: [
                        ("ra".into(), ParamValue::from(0.5)),
                        ("la".into(), ParamValue::from(2e-3)),
                        ("ke".into(), ParamValue::from(0.1)),
                        ("kt".into(), ParamValue::from(0.1)),
                        ("j".into(), ParamValue::from(0.002)),
                        ("b".into(), ParamValue::from(0.001)),
                        ("t_load".into(), ParamValue::from(0.2)),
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
            ],
            controls: vec![],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["I(M1)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid && lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);
        let res = run_simulation(&circuit).unwrap();
        let omega_ss = *res.signals["M1.omega"].last().unwrap() as f64;
        let expected_omega = 23.0 / 0.105; // 219.0476 rad/s
        let err_pct = ((omega_ss - expected_omega).abs() / expected_omega) * 100.0;
        assert!(
            err_pct < 1.0,
            "DCMotor steady-state omega={:.3} rad/s, expected {:.3} rad/s (err={:.2}%)",
            omega_ss,
            expected_omega,
            err_pct
        );
    }

    #[test]
    fn test_battery_discharge_terminal_voltage_and_soc() {
        // Battery: v_oc=48V, r_int=0.5 ohm, capacity_ah=0.01 Ah (36 C), soc_init=80%
        // Load: R=4.5 ohm -> I = 48 / 5.0 = 9.6 A -> V_term = 48 - 9.6*0.5 = 43.2 V
        // Over t = 0.36 s: dSOC = (9.6 * 0.36) / (3600 * 0.01) * 100 = 9.6% -> SOC ~ 70.4%
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 1e-3,
                t_stop: 0.36,
                solver: "backward_euler".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "BAT1".into(),
                    comp_type: "Battery".into(),
                    nodes: vec!["vbat".into(), "gnd".into(), "soc_node".into()],
                    gate: None,
                    params: [
                        ("v_oc".into(), ParamValue::from(48.0)),
                        ("r_int".into(), ParamValue::from(0.5)),
                        ("capacity_ah".into(), ParamValue::from(0.01)),
                        ("soc_init".into(), ParamValue::from(80.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "R1".into(),
                    comp_type: "Resistor".into(),
                    nodes: vec!["vbat".into(), "gnd".into()],
                    gate: None,
                    params: [("r".into(), ParamValue::from(4.5))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "VP_SOC".into(),
                    comp_type: "VoltageProbe".into(),
                    nodes: vec!["soc_node".into()],
                    gate: None,
                    params: BTreeMap::new(),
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
            probes: vec!["V(vbat)".into(), "V(soc_node)".into()],
        };
        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid && lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);
        let res = run_simulation(&circuit).unwrap();
        let v_init = res.signals["vbat"][0] as f64;
        assert!(
            (v_init - 43.2).abs() < 0.1,
            "Battery initial terminal V expected 43.2V, got {:.3}V",
            v_init
        );
        let soc_end = *res.signals["BAT1.soc"].last().unwrap() as f64;
        let soc_node_end = *res.signals["soc_node"].last().unwrap() as f64;
        assert!(
            soc_end < 72.0 && soc_end > 69.0,
            "Battery SOC expected ~70.4%, got {:.2}%",
            soc_end
        );
        assert!(
            (soc_node_end - soc_end).abs() < 0.2,
            "soc_out pin should mirror BAT1.soc: pin={:.2}, probe={:.2}",
            soc_node_end,
            soc_end
        );
    }

    #[test]
    fn test_pv_panel_iv_curve_mppt_and_irradiance() {
        let run_pv = |r_load: f64, irradiance: f64| -> (f64, f64) {
            let circuit = CircuitFile {
                schema_version: "1.0".into(),
                simulation: SimulationConfig {
                    dt_max: 25e-6,
                    t_stop: 1e-3,
                    solver: "backward_euler".into(),
                },
                electrical: vec![
                    ElectricalComponent {
                        id: "PV1".into(),
                        comp_type: "PVPanel".into(),
                        nodes: vec!["vpv".into(), "gnd".into()],
                        gate: None,
                        params: [
                            ("v_oc".into(), ParamValue::from(37.2)),
                            ("i_sc".into(), ParamValue::from(8.62)),
                            ("v_mp".into(), ParamValue::from(30.4)),
                            ("i_mp".into(), ParamValue::from(8.06)),
                            ("irradiance".into(), ParamValue::from(irradiance)),
                            ("temp_c".into(), ParamValue::from(25.0)),
                        ]
                        .into_iter()
                        .collect(),
                    },
                    ElectricalComponent {
                        id: "Rload".into(),
                        comp_type: "Resistor".into(),
                        nodes: vec!["vpv".into(), "gnd".into()],
                        gate: None,
                        params: [("r".into(), ParamValue::from(r_load))].into_iter().collect(),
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
                probes: vec!["V(vpv)".into(), "I(PV1)".into()],
            };
            let res = run_simulation(&circuit).unwrap();
            let v = *res.signals["vpv"].last().unwrap() as f64;
            let i = *res.signals["PV1.i"].last().unwrap() as f64;
            (v, i)
        };

        // Short-circuit: R = 1e-3 ohm -> I ~ 8.62 A
        let (_v_sc, i_sc) = run_pv(1e-3, 1000.0);
        assert!((i_sc - 8.62).abs() < 0.05, "PV I_sc expected ~8.62A, got {:.3}A", i_sc);

        // Open-circuit: R = 1e6 ohm -> V ~ 37.2 V
        let (v_oc, _i_oc) = run_pv(1e6, 1000.0);
        assert!((v_oc - 37.2).abs() < 0.2, "PV V_oc expected ~37.2V, got {:.3}V", v_oc);

        // Maximum power point: R_mp = 30.4 / 8.06 = 3.7717 ohm -> P ~ 245 W
        let (v_mp, i_mp) = run_pv(30.4 / 8.06, 1000.0);
        let p_mp = v_mp * i_mp;
        assert!(
            (p_mp - 30.4 * 8.06).abs() < 3.0,
            "PV P_mp expected ~245W, got {:.2}W (V={:.2}V, I={:.2}A)",
            p_mp,
            v_mp,
            i_mp
        );

        // Half irradiance (500 W/m^2) -> power scales down roughly by half
        let (v_half, i_half) = run_pv(30.4 / 4.03, 500.0);
        let p_half = v_half * i_half;
        assert!(
            p_half > 100.0 && p_half < 135.0,
            "PV at 500 W/m^2 expected ~118W, got {:.2}W",
            p_half
        );
    }

    #[test]
    fn test_mechanical_level2_gearbox_load_sensor_encoder() {
        // DCMotor -> shaft_m -> Gearbox(ratio=5, eff=0.95) -> shaft_out -> Inertia + MechanicalLoad(quadratic)
        // + SpeedTorqueSensor (rpm & torque on shaft_out) + Encoder (ppr=10, v_high=5V on shaft_out)
        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 200e-6,
                t_stop: 0.4,
                solver: "backward_euler".into(),
            },
            electrical: vec![
                ElectricalComponent {
                    id: "V1".into(),
                    comp_type: "DCSource".into(),
                    nodes: vec!["v24".into(), "gnd".into()],
                    gate: None,
                    params: [("v".into(), ParamValue::from(24.0))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "M1".into(),
                    comp_type: "DCMotor".into(),
                    nodes: vec!["v24".into(), "gnd".into(), "shaft_m".into()],
                    gate: None,
                    params: [
                        ("ra".into(), ParamValue::from(0.5)),
                        ("la".into(), ParamValue::from(2e-3)),
                        ("ke".into(), ParamValue::from(0.1)),
                        ("kt".into(), ParamValue::from(0.1)),
                        ("j".into(), ParamValue::from(0.001)),
                        ("b".into(), ParamValue::from(0.0005)),
                        ("t_load".into(), ParamValue::from(0.0)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "GB1".into(),
                    comp_type: "Gearbox".into(),
                    nodes: vec!["shaft_m".into(), "shaft_out".into()],
                    gate: None,
                    params: [
                        ("ratio".into(), ParamValue::from(5.0)),
                        ("efficiency".into(), ParamValue::from(0.95)),
                    ]
                    .into_iter()
                    .collect(),
                },
                ElectricalComponent {
                    id: "J1".into(),
                    comp_type: "Inertia".into(),
                    nodes: vec!["shaft_out".into()],
                    gate: None,
                    params: [("j".into(), ParamValue::from(0.01))].into_iter().collect(),
                },
                ElectricalComponent {
                    id: "LOAD1".into(),
                    comp_type: "MechanicalLoad".into(),
                    nodes: vec!["shaft_out".into()],
                    gate: None,
                    params: [
                        ("mode".into(), ParamValue::from("quadratic")),
                        ("k_quad".into(), ParamValue::from(2e-4)),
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
            ],
            controls: vec![
                ControlBlockDef {
                    id: "SENS_RPM".into(),
                    block_type: "SpeedTorqueSensor".into(),
                    inputs: vec!["shaft_out".into()],
                    out: "out_rpm".into(),
                    params: [("quantity".into(), ParamValue::from("rpm"))].into_iter().collect(),
                },
                ControlBlockDef {
                    id: "SENS_TRQ".into(),
                    block_type: "SpeedTorqueSensor".into(),
                    inputs: vec!["shaft_out".into()],
                    out: "out_trq".into(),
                    params: [("quantity".into(), ParamValue::from("torque"))].into_iter().collect(),
                },
                ControlBlockDef {
                    id: "ENC1".into(),
                    block_type: "Encoder".into(),
                    inputs: vec!["shaft_out".into()],
                    out: "enc_a".into(),
                    params: [
                        ("ppr".into(), ParamValue::from(10.0)),
                        ("v_high".into(), ParamValue::from(5.0)),
                        ("out_b".into(), ParamValue::from("enc_b")),
                        ("out_z".into(), ParamValue::from("enc_z")),
                    ]
                    .into_iter()
                    .collect(),
                },
            ],
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(out_rpm)".into(), "V(out_trq)".into(), "V(enc_a)".into()],
        };

        let lint = lint_circuit_result(&circuit);
        assert!(lint.valid && lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);
        let res = run_simulation(&circuit).unwrap();

        let motor_rpm = *res.signals["M1.speed_rpm"].last().unwrap() as f64;
        let out_rpm = *res.signals["out_rpm"].last().unwrap() as f64;
        let motor_trq = *res.signals["M1.torque_nm"].last().unwrap() as f64;
        let out_trq = *res.signals["out_trq"].last().unwrap() as f64;

        assert!(motor_rpm > 500.0, "Motor should spin up, got {:.1} RPM", motor_rpm);
        assert!(
            ((out_rpm - motor_rpm / 5.0).abs() / (motor_rpm / 5.0)) < 0.02,
            "Gearbox ratio=5: expected out_rpm ~ {:.1}, got {:.1}",
            motor_rpm / 5.0,
            out_rpm
        );
        assert!(
            ((out_trq - motor_trq * 5.0 * 0.95).abs() / (motor_trq * 5.0 * 0.95).max(1e-6)) < 0.05,
            "Gearbox torque: expected {:.4} Nm, got {:.4} Nm",
            motor_trq * 5.0 * 0.95,
            out_trq
        );

        // Verify Encoder quadrature A/B pulses and Z index pulses
        let enc_a = &res.signals["enc_a"];
        let enc_b = &res.signals["enc_b"];
        let enc_z = &res.signals["enc_z"];
        let a_edges = enc_a.windows(2).filter(|w| w[0] < 2.5 && w[1] >= 2.5).count();
        let b_edges = enc_b.windows(2).filter(|w| w[0] < 2.5 && w[1] >= 2.5).count();
        let z_edges = enc_z.windows(2).filter(|w| w[0] < 2.5 && w[1] >= 2.5).count();
        assert!(a_edges >= 10, "Expected >=10 Encoder A pulses, got {}", a_edges);
        assert!(b_edges >= 10, "Expected >=10 Encoder B pulses, got {}", b_edges);
        assert!(z_edges >= 1, "Expected >=1 Encoder Z index pulse, got {}", z_edges);
        // Check 90-deg quadrature: when A rises, B should be LOW (0V) for positive rotation
        let mut quad_ok = 0usize;
        for i in 1..enc_a.len() {
            if enc_a[i - 1] < 2.5 && enc_a[i] >= 2.5 && enc_b[i] < 2.5 {
                quad_ok += 1;
            }
        }
        assert!(
            quad_ok * 2 >= a_edges,
            "Encoder B should lag A by 90 deg (quad_ok={}/{})",
            quad_ok,
            a_edges
        );
    }

    #[test]
    fn test_3ph_motors_current_probe_sign_matches_internal_ia() {
        // [P0 V2.0.0]: Verify CurrentProbe in series with phase A matches internal `{id}.ia`
        // (correlation > +0.99, passive sign convention: positive current flows INTO motor).
        for motor_type in ["InductionMotor", "PMSM", "BLDC"] {
            let circuit = CircuitFile {
                schema_version: "1.0".into(),
                simulation: SimulationConfig {
                    dt_max: 100e-6,
                    t_stop: 0.04,
                    solver: "backward_euler".into(),
                },
                electrical: vec![
                    ElectricalComponent {
                        id: "VA".into(),
                        comp_type: "ACSource".into(),
                        nodes: vec!["va_src".into(), "gnd".into()],
                        gate: None,
                        params: [
                            ("Vpk".into(), ParamValue::from(100.0)),
                            ("freq".into(), ParamValue::from(50.0)),
                            ("phase".into(), ParamValue::from(0.0)),
                        ]
                        .into_iter()
                        .collect(),
                    },
                    ElectricalComponent {
                        id: "VB".into(),
                        comp_type: "ACSource".into(),
                        nodes: vec!["vb".into(), "gnd".into()],
                        gate: None,
                        params: [
                            ("Vpk".into(), ParamValue::from(100.0)),
                            ("freq".into(), ParamValue::from(50.0)),
                            ("phase".into(), ParamValue::from(-120.0)),
                        ]
                        .into_iter()
                        .collect(),
                    },
                    ElectricalComponent {
                        id: "VC".into(),
                        comp_type: "ACSource".into(),
                        nodes: vec!["vc".into(), "gnd".into()],
                        gate: None,
                        params: [
                            ("Vpk".into(), ParamValue::from(100.0)),
                            ("freq".into(), ParamValue::from(50.0)),
                            ("phase".into(), ParamValue::from(120.0)),
                        ]
                        .into_iter()
                        .collect(),
                    },
                    ElectricalComponent {
                        id: "Ma".into(),
                        comp_type: "CurrentProbe".into(),
                        nodes: vec!["va_src".into(), "va".into()],
                        gate: None,
                        params: BTreeMap::new(),
                    },
                    ElectricalComponent {
                        id: "M1".into(),
                        comp_type: motor_type.into(),
                        nodes: vec!["va".into(), "vb".into(), "vc".into()],
                        gate: None,
                        params: BTreeMap::new(),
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
                probes: vec!["I(Ma)".into()],
            };

            let res = run_simulation(&circuit).unwrap();
            let i_probe = &res.signals["Ma.i"];
            let i_motor = &res.signals["M1.ia"];
            assert_eq!(i_probe.len(), i_motor.len());

            // Pearson correlation over t > 0
            let n = (i_probe.len() - 1) as f64;
            let mean_p = i_probe[1..].iter().map(|&x| x as f64).sum::<f64>() / n;
            let mean_m = i_motor[1..].iter().map(|&x| x as f64).sum::<f64>() / n;
            let mut cov = 0.0;
            let mut var_p = 0.0;
            let mut var_m = 0.0;
            for (&p, &m) in i_probe[1..].iter().zip(i_motor[1..].iter()) {
                let dp = p as f64 - mean_p;
                let dm = m as f64 - mean_m;
                cov += dp * dm;
                var_p += dp * dp;
                var_m += dm * dm;
            }
            let corr = cov / (var_p * var_m).sqrt();
            assert!(
                corr > 0.99,
                "{}: Expected CurrentProbe I(Ma) vs M1.ia correlation > +0.99, got {:.5}",
                motor_type,
                corr
            );
        }
    }

    #[test]
    fn test_vfd_rectifier_dc_link_induction_motor_stable() {
        // [P0 V2.0.0]: Full VFD topology:
        // AC 220Vrms (311Vpk, 50Hz) -> Full-Bridge Diode Rectifier + C_dc (2200uF) ->
        // 3-Phase SPWM Inverter (f_sw = 2kHz) -> InductionMotor (50Hz, 2 pole pairs -> sync 1500 RPM).
        // With the P0 MNA sign fix, V(dc_bus) must stay in ~270-315V (NEVER pump to 740-837V!)
        // and the motor must spin up smoothly toward synchronous speed.
        let mut electrical = vec![
            ElectricalComponent {
                id: "VAC".into(),
                comp_type: "ACSource".into(),
                nodes: vec!["ac_p".into(), "ac_n".into()],
                gate: None,
                params: [
                    ("Vpk".into(), ParamValue::from(311.0)),
                    ("freq".into(), ParamValue::from(50.0)),
                ]
                .into_iter()
                .collect(),
            },
            // Small line impedance for realistic rectifier charging
            ElectricalComponent {
                id: "Rline".into(),
                comp_type: "Resistor".into(),
                nodes: vec!["ac_p".into(), "ac_p_in".into()],
                gate: None,
                params: [("r".into(), ParamValue::from(0.5))].into_iter().collect(),
            },
            // Full-Bridge Diode Rectifier
            ElectricalComponent {
                id: "D1".into(), comp_type: "IdealDiode".into(),
                nodes: vec!["ac_p_in".into(), "dc_bus".into()], gate: None,
                params: [("v_f".into(), ParamValue::from(0.7)), ("r_on".into(), ParamValue::from(0.05))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "D2".into(), comp_type: "IdealDiode".into(),
                nodes: vec!["ac_n".into(), "dc_bus".into()], gate: None,
                params: [("v_f".into(), ParamValue::from(0.7)), ("r_on".into(), ParamValue::from(0.05))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "D3".into(), comp_type: "IdealDiode".into(),
                nodes: vec!["gnd".into(), "ac_p_in".into()], gate: None,
                params: [("v_f".into(), ParamValue::from(0.7)), ("r_on".into(), ParamValue::from(0.05))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "D4".into(), comp_type: "IdealDiode".into(),
                nodes: vec!["gnd".into(), "ac_n".into()], gate: None,
                params: [("v_f".into(), ParamValue::from(0.7)), ("r_on".into(), ParamValue::from(0.05))].into_iter().collect(),
            },
            // DC-Link Capacitor pre-charged to 300V
            ElectricalComponent {
                id: "Cdc".into(), comp_type: "Capacitor".into(),
                nodes: vec!["dc_bus".into(), "gnd".into()], gate: None,
                params: [("c".into(), ParamValue::from(2200e-6)), ("v_init".into(), ParamValue::from(300.0))].into_iter().collect(),
            },
            // 3-Phase Inverter Bridge
            ElectricalComponent {
                id: "Sa_hi".into(), comp_type: "IdealSwitch".into(),
                nodes: vec!["dc_bus".into(), "va".into()], gate: Some("ga_hi".into()),
                params: [("r_on".into(), ParamValue::from(0.05)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "Sa_lo".into(), comp_type: "IdealSwitch".into(),
                nodes: vec!["va".into(), "gnd".into()], gate: Some("ga_lo".into()),
                params: [("r_on".into(), ParamValue::from(0.05)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "Sb_hi".into(), comp_type: "IdealSwitch".into(),
                nodes: vec!["dc_bus".into(), "vb".into()], gate: Some("gb_hi".into()),
                params: [("r_on".into(), ParamValue::from(0.05)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "Sb_lo".into(), comp_type: "IdealSwitch".into(),
                nodes: vec!["vb".into(), "gnd".into()], gate: Some("gb_lo".into()),
                params: [("r_on".into(), ParamValue::from(0.05)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "Sc_hi".into(), comp_type: "IdealSwitch".into(),
                nodes: vec!["dc_bus".into(), "vc".into()], gate: Some("gc_hi".into()),
                params: [("r_on".into(), ParamValue::from(0.05)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "Sc_lo".into(), comp_type: "IdealSwitch".into(),
                nodes: vec!["vc".into(), "gnd".into()], gate: Some("gc_lo".into()),
                params: [("r_on".into(), ParamValue::from(0.05)), ("r_off".into(), ParamValue::from(1e6))].into_iter().collect(),
            },
            ElectricalComponent {
                id: "IM1".into(), comp_type: "InductionMotor".into(),
                nodes: vec!["va".into(), "vb".into(), "vc".into()], gate: None,
                params: [
                    ("rs".into(), ParamValue::from(1.2)),
                    ("rr".into(), ParamValue::from(1.0)),
                    ("ls".into(), ParamValue::from(0.12)),
                    ("lr".into(), ParamValue::from(0.12)),
                    ("lm".into(), ParamValue::from(0.112)),
                    ("p".into(), ParamValue::from(2.0)),
                    ("j".into(), ParamValue::from(0.005)),
                    ("b".into(), ParamValue::from(0.001)),
                    ("t_load".into(), ParamValue::from(0.2)),
                ].into_iter().collect(),
            },
            ElectricalComponent {
                id: "GND1".into(), comp_type: "Ground".into(),
                nodes: vec!["gnd".into()], gate: None, params: BTreeMap::new(),
            },
        ];
        // Add anti-parallel freewheeling diodes across each switch
        for (idx, (hi_a, hi_k, lo_a, lo_k)) in [
            ("va", "dc_bus", "gnd", "va"),
            ("vb", "dc_bus", "gnd", "vb"),
            ("vc", "dc_bus", "gnd", "vc"),
        ].iter().enumerate() {
            electrical.push(ElectricalComponent {
                id: format!("Df_hi_{}", idx), comp_type: "IdealDiode".into(),
                nodes: vec![(*hi_a).into(), (*hi_k).into()], gate: None,
                params: [("v_f".into(), ParamValue::from(0.7)), ("r_on".into(), ParamValue::from(0.05))].into_iter().collect(),
            });
            electrical.push(ElectricalComponent {
                id: format!("Df_lo_{}", idx), comp_type: "IdealDiode".into(),
                nodes: vec![(*lo_a).into(), (*lo_k).into()], gate: None,
                params: [("v_f".into(), ParamValue::from(0.7)), ("r_on".into(), ParamValue::from(0.05))].into_iter().collect(),
            });
        }

        let controls = vec![
            ControlBlockDef {
                id: "SINA".into(), block_type: "SineSource".into(), inputs: vec![], out: "ma".into(),
                params: [("v_amp".into(), ParamValue::from(0.85)), ("freq".into(), ParamValue::from(50.0)), ("phase".into(), ParamValue::from(0.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "SINB".into(), block_type: "SineSource".into(), inputs: vec![], out: "mb".into(),
                params: [("v_amp".into(), ParamValue::from(0.85)), ("freq".into(), ParamValue::from(50.0)), ("phase".into(), ParamValue::from(-120.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "SINC".into(), block_type: "SineSource".into(), inputs: vec![], out: "mc".into(),
                params: [("v_amp".into(), ParamValue::from(0.85)), ("freq".into(), ParamValue::from(50.0)), ("phase".into(), ParamValue::from(120.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "PA_HI".into(), block_type: "PWM".into(), inputs: vec!["ma".into()], out: "ga_hi".into(),
                params: [("freq".into(), ParamValue::from(2000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(0.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "PA_LO".into(), block_type: "PWM".into(), inputs: vec!["ma".into()], out: "ga_lo".into(),
                params: [("freq".into(), ParamValue::from(2000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(1.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "PB_HI".into(), block_type: "PWM".into(), inputs: vec!["mb".into()], out: "gb_hi".into(),
                params: [("freq".into(), ParamValue::from(2000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(0.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "PB_LO".into(), block_type: "PWM".into(), inputs: vec!["mb".into()], out: "gb_lo".into(),
                params: [("freq".into(), ParamValue::from(2000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(1.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "PC_HI".into(), block_type: "PWM".into(), inputs: vec!["mc".into()], out: "gc_hi".into(),
                params: [("freq".into(), ParamValue::from(2000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(0.0))].into_iter().collect(),
            },
            ControlBlockDef {
                id: "PC_LO".into(), block_type: "PWM".into(), inputs: vec!["mc".into()], out: "gc_lo".into(),
                params: [("freq".into(), ParamValue::from(2000.0)), ("carrier_min".into(), ParamValue::from(-1.0)), ("carrier_max".into(), ParamValue::from(1.0)), ("invert".into(), ParamValue::from(1.0))].into_iter().collect(),
            },
        ];

        let circuit = CircuitFile {
            schema_version: "1.0".into(),
            simulation: SimulationConfig {
                dt_max: 25e-6,
                t_stop: 0.15,
                solver: "backward_euler".into(),
            },
            electrical,
            controls,
            mcu: vec![],
            layout: Layout::default(),
            probes: vec!["V(dc_bus)".into()],
        };

        let res = run_simulation(&circuit).unwrap();
        let m_dc = compute_metrics_window(&res.time, &res.signals["dc_bus"], Some(0.05), Some(0.15));
        let rpm_end = *res.signals["IM1.rpm"].last().unwrap() as f64;
        assert!(
            m_dc.avg >= 260.0 && m_dc.avg <= 315.0 && m_dc.max <= 325.0,
            "VFD V(dc_bus) must stay in ~270-310V (no reverse pumping!): avg={:.1}V, max={:.1}V",
            m_dc.avg,
            m_dc.max
        );
        assert!(
            rpm_end > 900.0 && rpm_end < 1550.0,
            "VFD InductionMotor should spin smoothly toward 1500 RPM, got {:.1} RPM",
            rpm_end
        );
    }
}
