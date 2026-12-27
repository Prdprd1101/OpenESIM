use crate::components::sources::PwmGate;
use crate::components::Component;
use crate::solver::mna::{MnaSolution, MnaSystem};
use std::collections::HashMap;

/// High-Z gate input conductance (`R_gate_in = 100 MOhm`) when a switch gate is wired
/// directly to an electrical circuit (e.g. `DCSource`/`PulseVoltageSource` + `Resistor`).
const ELEC_GATE_INPUT_G: f64 = 1e-8;

/// Piecewise-Linear Ideal Switch driven by:
/// 1. An electrical High-Z gate node (`has_elec_gate`, comparing `V(gate) >= v_th`), OR
/// 2. A closed-loop control/MCU signal (`control_gate_signal`, threshold `0.5`), OR
/// 3. An open-loop `PwmGate`.
pub struct IdealSwitch {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    n_gate: Option<usize>,
    has_elec_gate: bool,
    v_th: f64,
    r_on: f64,
    r_off: f64,
    gate: PwmGate,
    control_gate_signal: Option<String>,
    control_on: bool,
    elec_gate_on: bool,
    last_on: bool,
    // Level 2 real physics (all optional, inactive when model_level == 1)
    model_level: u8,
    r_snubber: f64,
    v_ce_sat: f64,
    v_f_body: f64,
    c_oss: f64,
    v_ds_prev: f64,
    body_diode_on: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SwitchLevel2Params {
    pub r_snubber: f64,
    pub v_ce_sat: f64,
    pub v_f_body: f64,
    pub c_oss: f64,
}

impl IdealSwitch {
    pub fn new(
        id: String,
        n_a: Option<usize>,
        n_b: Option<usize>,
        r_on: f64,
        r_off: f64,
        gate: PwmGate,
        control_gate_signal: Option<String>,
    ) -> Self {
        Self {
            id,
            n_a,
            n_b,
            n_gate: None,
            has_elec_gate: false,
            v_th: 2.5,
            r_on,
            r_off,
            gate,
            control_gate_signal,
            control_on: false,
            elec_gate_on: false,
            last_on: false,
            model_level: 1,
            r_snubber: 0.0,
            v_ce_sat: 0.0,
            v_f_body: 0.0,
            c_oss: 0.0,
            v_ds_prev: 0.0,
            body_diode_on: false,
        }
    }

    pub fn with_level2(mut self, l2: SwitchLevel2Params) -> Self {
        self.model_level = 2;
        self.r_snubber = l2.r_snubber.max(0.0);
        self.v_ce_sat = l2.v_ce_sat.max(0.0);
        self.v_f_body = l2.v_f_body.max(0.0);
        self.c_oss = l2.c_oss.max(0.0);
        self
    }

    pub fn with_electrical_gate(mut self, n_gate: Option<usize>, v_th: f64) -> Self {
        self.n_gate = n_gate;
        self.has_elec_gate = true;
        self.v_th = v_th;
        self
    }

    #[inline]
    fn is_on(&self, time: f64) -> bool {
        if self.has_elec_gate {
            self.elec_gate_on
        } else if self.control_gate_signal.is_some() {
            self.control_on
        } else {
            self.gate.is_high(time)
        }
    }
}

impl Component for IdealSwitch {
    fn id(&self) -> &str {
        &self.id
    }

    fn apply_control_signals(&mut self, signals: &HashMap<String, f64>, _time: f64) {
        if !self.has_elec_gate {
            if let Some(sig_name) = &self.control_gate_signal {
                self.control_on = signals.get(sig_name).copied().unwrap_or(0.0) >= 0.5;
            }
        }
    }

    fn state_bit(&self, time: f64) -> Option<bool> {
        Some(self.is_on(time))
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, time: f64) {
        let on = self.is_on(time);
        let r = if on { self.r_on } else { self.r_off };
        let g = 1.0 / r;
        mna.stamp_conductance(self.n_a, self.n_b, g);
        if on && self.model_level >= 2 && self.v_ce_sat > 0.0 {
            mna.stamp_current_source(self.n_b, self.n_a, self.v_ce_sat * g);
        }
        if self.model_level >= 2 {
            if self.r_snubber > 0.0 {
                mna.stamp_conductance(self.n_a, self.n_b, 1.0 / self.r_snubber);
            }
            if self.c_oss > 0.0 && dt > 0.0 {
                let g_oss = self.c_oss / dt;
                mna.stamp_conductance(self.n_a, self.n_b, g_oss);
                mna.stamp_current_source(self.n_b, self.n_a, g_oss * self.v_ds_prev);
            }
            if !on && self.body_diode_on && self.v_f_body > 0.0 {
                // Reverse body/freewheeling diode (n_b -> n_a)
                let g_bd = 1.0 / self.r_on.max(1e-3);
                mna.stamp_conductance(self.n_b, self.n_a, g_bd);
                mna.stamp_current_source(self.n_a, self.n_b, self.v_f_body * g_bd);
            }
        }
        if self.has_elec_gate {
            mna.stamp_conductance(self.n_gate, None, ELEC_GATE_INPUT_G);
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let mut changed = false;
        if self.has_elec_gate {
            let v_gate = solution.node_voltage(self.n_gate);
            let next_on = v_gate >= self.v_th;
            if next_on != self.elec_gate_on {
                self.elec_gate_on = next_on;
                changed = true;
            }
        }
        if self.model_level >= 2 && self.v_f_body > 0.0 {
            let v_rev = solution.node_voltage(self.n_b) - solution.node_voltage(self.n_a);
            let next_bd = if self.body_diode_on {
                (v_rev - self.v_f_body) / self.r_on.max(1e-3) >= -1e-9
            } else {
                v_rev > self.v_f_body + 1e-6
            };
            if next_bd != self.body_diode_on {
                self.body_diode_on = next_bd;
                changed = true;
            }
        }
        changed
    }

    fn update_state(&mut self, solution: &MnaSolution, _dt: f64, time: f64) {
        self.last_on = self.is_on(time);
        if self.model_level >= 2 {
            self.v_ds_prev = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        }
    }

    fn next_event_time(&self, current_time: f64) -> Option<f64> {
        if self.has_elec_gate || self.control_gate_signal.is_some() {
            None
        } else {
            self.gate.next_event_time(current_time)
        }
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let va = solution.node_voltage(self.n_a);
        let vb = solution.node_voltage(self.n_b);
        let r = if self.last_on { self.r_on } else { self.r_off };
        Some((format!("{}.i", self.id), ((va - vb) / r) as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![
            if self.control_on { 1.0 } else { 0.0 },
            if self.last_on { 1.0 } else { 0.0 },
            if self.elec_gate_on { 1.0 } else { 0.0 },
            self.v_ds_prev,
            if self.body_diode_on { 1.0 } else { 0.0 },
        ]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 2 {
            self.control_on = state[0] > 0.5;
            self.last_on = state[1] > 0.5;
        }
        if state.len() >= 3 {
            self.elec_gate_on = state[2] > 0.5;
        }
        if state.len() >= 5 {
            self.v_ds_prev = state[3];
            self.body_diode_on = state[4] > 0.5;
        }
    }
}

/// Piecewise-Linear Ideal Diode (`nodes = [anode, cathode]`).
/// Conducting: `v_f` in series with `r_on`.
/// Blocking: `r_off`.
pub struct IdealDiode {
    id: String,
    n_anode: Option<usize>,
    n_cathode: Option<usize>,
    v_f: f64,
    r_on: f64,
    r_off: f64,
    conducting: bool,
}

impl IdealDiode {
    pub fn new(
        id: String,
        n_anode: Option<usize>,
        n_cathode: Option<usize>,
        v_f: f64,
        r_on: f64,
        r_off: f64,
    ) -> Self {
        Self {
            id,
            n_anode,
            n_cathode,
            v_f,
            r_on,
            r_off,
            conducting: false,
        }
    }
}

impl Component for IdealDiode {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, _time: f64) -> Option<bool> {
        Some(self.conducting)
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        if self.conducting {
            let g_on = 1.0 / self.r_on;
            mna.stamp_conductance(self.n_anode, self.n_cathode, g_on);
            if self.v_f != 0.0 {
                mna.stamp_current_source(self.n_cathode, self.n_anode, self.v_f * g_on);
            }
        } else {
            mna.stamp_conductance(self.n_anode, self.n_cathode, 1.0 / self.r_off);
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let v_d = solution.node_voltage(self.n_anode) - solution.node_voltage(self.n_cathode);
        let next_conducting = if self.conducting {
            let i_d = (v_d - self.v_f) / self.r_on;
            i_d >= -1e-9
        } else {
            v_d > self.v_f + 1e-9
        };

        if next_conducting != self.conducting {
            self.conducting = next_conducting;
            true
        } else {
            false
        }
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let v_d = solution.node_voltage(self.n_anode) - solution.node_voltage(self.n_cathode);
        let i_d = if self.conducting {
            (v_d - self.v_f) / self.r_on
        } else {
            v_d / self.r_off
        };
        Some((format!("{}.i", self.id), i_d as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![if self.conducting { 1.0 } else { 0.0 }]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if let Some(&v) = state.first() {
            self.conducting = v > 0.5;
        }
    }
}
