use crate::components::sources::PwmGate;
use crate::components::Component;
use crate::solver::mna::{MnaSolution, MnaSystem};
use std::collections::HashMap;

/// Piecewise-Linear Ideal Switch driven either by an open-loop `PwmGate`
/// or by a closed-loop control signal from `ControlGraph` (via `control_gate_signal`).
pub struct IdealSwitch {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    r_on: f64,
    r_off: f64,
    gate: PwmGate,
    control_gate_signal: Option<String>,
    control_on: bool,
    last_on: bool,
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
            r_on,
            r_off,
            gate,
            control_gate_signal,
            control_on: false,
            last_on: false,
        }
    }

    #[inline]
    fn is_on(&self, time: f64) -> bool {
        if self.control_gate_signal.is_some() {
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
        if let Some(sig_name) = &self.control_gate_signal {
            self.control_on = signals.get(sig_name).copied().unwrap_or(0.0) >= 0.5;
        }
    }

    fn state_bit(&self, time: f64) -> Option<bool> {
        Some(self.is_on(time))
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, time: f64) {
        let r = if self.is_on(time) {
            self.r_on
        } else {
            self.r_off
        };
        mna.stamp_conductance(self.n_a, self.n_b, 1.0 / r);
    }

    fn update_state(&mut self, _solution: &MnaSolution, _dt: f64, time: f64) {
        self.last_on = self.is_on(time);
    }

    fn next_event_time(&self, current_time: f64) -> Option<f64> {
        if self.control_gate_signal.is_some() {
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
        ]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 2 {
            self.control_on = state[0] > 0.5;
            self.last_on = state[1] > 0.5;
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
