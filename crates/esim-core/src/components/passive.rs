use crate::components::{Component, IntegrationStage, TR_BDF2_GAMMA};
use crate::solver::mna::{MnaSolution, MnaSystem};

pub struct Resistor {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    r: f64,
}

impl Resistor {
    pub fn new(id: String, n_a: Option<usize>, n_b: Option<usize>, r: f64) -> Self {
        Self { id, n_a, n_b, r }
    }
}

impl Component for Resistor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_conductance(self.n_a, self.n_b, 1.0 / self.r);
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let va = solution.node_voltage(self.n_a);
        let vb = solution.node_voltage(self.n_b);
        Some((format!("{}.i", self.id), ((va - vb) / self.r) as f32))
    }
}

/// Capacitor companion model supporting Backward Euler and 2-stage TR-BDF2.
pub struct Capacitor {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    c: f64,
    v_prev: f64,
    i_prev: f64,
    v_gamma: f64,
}

impl Capacitor {
    pub fn new(id: String, n_a: Option<usize>, n_b: Option<usize>, c: f64, v_init: f64) -> Self {
        Self {
            id,
            n_a,
            n_b,
            c,
            v_prev: v_init,
            i_prev: 0.0,
            v_gamma: v_init,
        }
    }
}

impl Component for Capacitor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let g_eq = self.c / dt;
        let i_eq = g_eq * self.v_prev;
        mna.stamp_conductance(self.n_a, self.n_b, g_eq);
        mna.stamp_current_source(self.n_b, self.n_a, i_eq);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        // High-conductance Norton equivalent enforces `v = v_init` accurately at t=0
        // without causing a VOLTAGE_LOOP singularity if paralleled with an ideal DCSource.
        let g_ic = 1e4;
        mna.stamp_conductance(self.n_a, self.n_b, g_ic);
        mna.stamp_current_source(self.n_b, self.n_a, g_ic * self.v_prev);
    }

    fn stamp_stage(&self, mna: &mut MnaSystem, dt: f64, time: f64, stage: IntegrationStage) {
        match stage {
            IntegrationStage::BackwardEuler => self.stamp(mna, dt, time),
            IntegrationStage::TrBdf2Stage1 => {
                // Trapezoidal over h1 = gamma * dt:
                // i_{n+gamma} = G1 * v_{n+gamma} - (G1 * v_n + i_n), G1 = 2*C / (gamma * dt)
                let g1 = 2.0 * self.c / (TR_BDF2_GAMMA * dt);
                let i_eq = g1 * self.v_prev + self.i_prev;
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_b, self.n_a, i_eq);
            }
            IntegrationStage::TrBdf2Stage2 => {
                // BDF2 over (1 - gamma) * dt:
                // Same conductance G2 = G1 = 2*C / (gamma * dt)!
                // i_{n+1} = G1 * v_{n+1} - C * (a1 * v_{n+gamma} - a2 * v_n)
                let g = TR_BDF2_GAMMA;
                let g1 = 2.0 * self.c / (g * dt);
                let a1 = 1.0 / (g * (1.0 - g) * dt);
                let a2 = (1.0 - g) / (g * dt);
                let i_eq = self.c * (a1 * self.v_gamma - a2 * self.v_prev);
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_b, self.n_a, i_eq);
            }
        }
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        let v_new = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        self.i_prev = (self.c / dt) * (v_new - self.v_prev);
        self.v_prev = v_new;
        self.v_gamma = v_new;
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        let v_new = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        match stage {
            IntegrationStage::BackwardEuler => self.update_state(solution, dt, time),
            IntegrationStage::TrBdf2Stage1 => {
                self.v_gamma = v_new;
            }
            IntegrationStage::TrBdf2Stage2 => {
                let g = TR_BDF2_GAMMA;
                let a0 = 2.0 / (g * dt);
                let a1 = 1.0 / (g * (1.0 - g) * dt);
                let a2 = (1.0 - g) / (g * dt);
                self.i_prev = self.c * (a0 * v_new - a1 * self.v_gamma + a2 * self.v_prev);
                self.v_prev = v_new;
            }
        }
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.i_prev as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.v_prev, self.i_prev, self.v_gamma]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 3 {
            self.v_prev = state[0];
            self.i_prev = state[1];
            self.v_gamma = state[2];
        }
    }
}

/// Inductor companion model supporting Backward Euler and 2-stage TR-BDF2.
pub struct Inductor {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    l: f64,
    i_prev: f64,
    v_prev: f64,
    i_gamma: f64,
}

impl Inductor {
    pub fn new(id: String, n_a: Option<usize>, n_b: Option<usize>, l: f64, i_init: f64) -> Self {
        Self {
            id,
            n_a,
            n_b,
            l,
            i_prev: i_init,
            v_prev: 0.0,
            i_gamma: i_init,
        }
    }
}

impl Component for Inductor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let g_eq = dt / self.l;
        mna.stamp_conductance(self.n_a, self.n_b, g_eq);
        mna.stamp_current_source(self.n_a, self.n_b, self.i_prev);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        // Current source enforces exact `i = i_init` at t=0; tiny conductance avoids singular islands.
        mna.stamp_conductance(self.n_a, self.n_b, 1e-9);
        mna.stamp_current_source(self.n_a, self.n_b, self.i_prev);
    }

    fn stamp_stage(&self, mna: &mut MnaSystem, dt: f64, time: f64, stage: IntegrationStage) {
        match stage {
            IntegrationStage::BackwardEuler => self.stamp(mna, dt, time),
            IntegrationStage::TrBdf2Stage1 => {
                // Trapezoidal over h1 = gamma * dt:
                // i_{n+gamma} = G1 * v_{n+gamma} + (i_n + G1 * v_n), G1 = (gamma * dt) / (2 * L)
                let g1 = (TR_BDF2_GAMMA * dt) / (2.0 * self.l);
                let i_eq = self.i_prev + g1 * self.v_prev;
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_a, self.n_b, i_eq);
            }
            IntegrationStage::TrBdf2Stage2 => {
                // BDF2 over (1 - gamma) * dt:
                // Same conductance G2 = G1 = (gamma * dt) / (2 * L)!
                // i_{n+1} = G1 * v_{n+1} + G1 * L * (a1 * i_{n+gamma} - a2 * i_n)
                let g = TR_BDF2_GAMMA;
                let g1 = (g * dt) / (2.0 * self.l);
                let a1 = 1.0 / (g * (1.0 - g) * dt);
                let a2 = (1.0 - g) / (g * dt);
                let i_eq = g1 * self.l * (a1 * self.i_gamma - a2 * self.i_prev);
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_a, self.n_b, i_eq);
            }
        }
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        let v_l = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        self.i_prev += (dt / self.l) * v_l;
        self.v_prev = v_l;
        self.i_gamma = self.i_prev;
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        let v_l = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        match stage {
            IntegrationStage::BackwardEuler => self.update_state(solution, dt, time),
            IntegrationStage::TrBdf2Stage1 => {
                let g1 = (TR_BDF2_GAMMA * dt) / (2.0 * self.l);
                self.i_gamma = self.i_prev + g1 * (v_l + self.v_prev);
            }
            IntegrationStage::TrBdf2Stage2 => {
                let g = TR_BDF2_GAMMA;
                let g1 = (g * dt) / (2.0 * self.l);
                let a1 = 1.0 / (g * (1.0 - g) * dt);
                let a2 = (1.0 - g) / (g * dt);
                self.i_prev = g1 * v_l + g1 * self.l * (a1 * self.i_gamma - a2 * self.i_prev);
                self.v_prev = v_l;
            }
        }
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.i_prev as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.i_prev, self.v_prev, self.i_gamma]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 3 {
            self.i_prev = state[0];
            self.v_prev = state[1];
            self.i_gamma = state[2];
        }
    }
}
