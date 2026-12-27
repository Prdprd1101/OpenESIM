use crate::components::{Component, IntegrationStage, TR_BDF2_GAMMA};
use crate::solver::mna::{MnaSolution, MnaSystem};

/// Resistor supporting Model Level 1 (Ideal `R`) and Level 2 (Self-heating `R(T) = R0 * [1 + alpha * (T - T_amb)]`).
pub struct Resistor {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    r0: f64,
    r_eff: f64,
    model_level: u8,
    tempco: f64,
    r_th: f64,
    t_amb: f64,
    temp_c: f64,
}

impl Resistor {
    pub fn new(id: String, n_a: Option<usize>, n_b: Option<usize>, r: f64) -> Self {
        Self {
            id,
            n_a,
            n_b,
            r0: r,
            r_eff: r,
            model_level: 1,
            tempco: 0.0,
            r_th: 0.0,
            t_amb: 25.0,
            temp_c: 25.0,
        }
    }

    pub fn with_level2(mut self, tempco: f64, r_th: f64, t_amb: f64) -> Self {
        self.model_level = 2;
        self.tempco = tempco;
        self.r_th = r_th.max(0.0);
        self.t_amb = t_amb;
        self.temp_c = t_amb;
        self
    }
}

impl Component for Resistor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_conductance(self.n_a, self.n_b, 1.0 / self.r_eff.max(1e-9));
    }

    fn update_state(&mut self, solution: &MnaSolution, _dt: f64, _time: f64) {
        if self.model_level >= 2 && self.tempco != 0.0 && self.r_th > 0.0 {
            let v = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
            let p = (v * v) / self.r_eff.max(1e-9);
            let t_target = self.t_amb + p * self.r_th;
            // Relaxed thermal update for numerical stability
            self.temp_c = 0.8 * self.temp_c + 0.2 * t_target;
            let factor = (1.0 + self.tempco * (self.temp_c - self.t_amb)).max(0.05);
            self.r_eff = (self.r0 * factor).max(1e-9);
        }
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let va = solution.node_voltage(self.n_a);
        let vb = solution.node_voltage(self.n_b);
        Some((format!("{}.i", self.id), ((va - vb) / self.r_eff.max(1e-9)) as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        if self.model_level >= 2 {
            vec![self.r_eff, self.temp_c]
        } else {
            Vec::new()
        }
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 2 {
            self.r_eff = state[0];
            self.temp_c = state[1];
        }
    }
}

/// Capacitor companion model supporting Backward Euler, 2-stage TR-BDF2, and Level 2 physics
/// (`esr`, `esl`, `r_leak`, `dc_bias_k` derating `C(V) = C0 / (1 + dc_bias_k * |V|)`).
pub struct Capacitor {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    c0: f64,
    v_prev: f64,
    i_prev: f64,
    v_gamma: f64,
    // Level 2 parasitics
    model_level: u8,
    esr: f64,
    esl: f64,
    r_leak: f64,
    dc_bias_k: f64,
    i_esl: f64,
}

impl Capacitor {
    pub fn new(id: String, n_a: Option<usize>, n_b: Option<usize>, c: f64, v_init: f64) -> Self {
        Self {
            id,
            n_a,
            n_b,
            c0: c,
            v_prev: v_init,
            i_prev: 0.0,
            v_gamma: v_init,
            model_level: 1,
            esr: 0.0,
            esl: 0.0,
            r_leak: 0.0,
            dc_bias_k: 0.0,
            i_esl: 0.0,
        }
    }

    pub fn with_level2(mut self, esr: f64, esl: f64, r_leak: f64, dc_bias_k: f64) -> Self {
        self.model_level = 2;
        self.esr = esr.max(0.0);
        self.esl = esl.max(0.0);
        self.r_leak = r_leak.max(0.0);
        self.dc_bias_k = dc_bias_k.max(0.0);
        self
    }

    #[inline]
    fn c_eff(&self) -> f64 {
        if self.model_level >= 2 && self.dc_bias_k > 0.0 {
            (self.c0 / (1.0 + self.dc_bias_k * self.v_prev.abs())).max(self.c0 * 0.05)
        } else {
            self.c0
        }
    }

    #[inline]
    fn has_series_parasitics(&self) -> bool {
        self.model_level >= 2 && (self.esr > 0.0 || self.esl > 0.0)
    }
}

impl Component for Capacitor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let c = self.c_eff();
        if self.model_level >= 2 && self.r_leak > 0.0 {
            mna.stamp_conductance(self.n_a, self.n_b, 1.0 / self.r_leak);
        }
        if self.has_series_parasitics() {
            // Series R_esr + L_esl + C combined companion:
            // v_term = (esr + esl/dt + dt/c) * i + (v_prev - (esl/dt)*i_esl)
            let r_tot = self.esr + self.esl / dt + dt / c;
            let g_eq = 1.0 / r_tot.max(1e-12);
            let v_eq = self.v_prev - (self.esl / dt) * self.i_esl;
            mna.stamp_conductance(self.n_a, self.n_b, g_eq);
            mna.stamp_current_source(self.n_b, self.n_a, g_eq * v_eq);
            return;
        }
        let g_eq = c / dt;
        let i_eq = g_eq * self.v_prev;
        mna.stamp_conductance(self.n_a, self.n_b, g_eq);
        mna.stamp_current_source(self.n_b, self.n_a, i_eq);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        let g_ic = if self.esr > 1e-4 {
            (1.0 / self.esr).min(1e4)
        } else {
            1e4
        };
        mna.stamp_conductance(self.n_a, self.n_b, g_ic);
        mna.stamp_current_source(self.n_b, self.n_a, g_ic * self.v_prev);
    }

    fn stamp_stage(&self, mna: &mut MnaSystem, dt: f64, time: f64, stage: IntegrationStage) {
        if self.has_series_parasitics() {
            let eff_dt = match stage {
                IntegrationStage::BackwardEuler => dt,
                IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
                IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
            };
            self.stamp(mna, eff_dt, time);
            return;
        }
        let c = self.c_eff();
        if self.model_level >= 2 && self.r_leak > 0.0 {
            mna.stamp_conductance(self.n_a, self.n_b, 1.0 / self.r_leak);
        }
        match stage {
            IntegrationStage::BackwardEuler => {
                let g_eq = c / dt;
                let i_eq = g_eq * self.v_prev;
                mna.stamp_conductance(self.n_a, self.n_b, g_eq);
                mna.stamp_current_source(self.n_b, self.n_a, i_eq);
            }
            IntegrationStage::TrBdf2Stage1 => {
                let g1 = 2.0 * c / (TR_BDF2_GAMMA * dt);
                let i_eq = g1 * self.v_prev + self.i_prev;
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_b, self.n_a, i_eq);
            }
            IntegrationStage::TrBdf2Stage2 => {
                let g = TR_BDF2_GAMMA;
                let g1 = 2.0 * c / (g * dt);
                let a1 = 1.0 / (g * (1.0 - g) * dt);
                let a2 = (1.0 - g) / (g * dt);
                let i_eq = c * (a1 * self.v_gamma - a2 * self.v_prev);
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_b, self.n_a, i_eq);
            }
        }
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        let v_term = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        let c = self.c_eff();
        if self.has_series_parasitics() {
            let r_tot = self.esr + self.esl / dt + dt / c;
            let v_eq = self.v_prev - (self.esl / dt) * self.i_esl;
            let i_branch = (v_term - v_eq) / r_tot.max(1e-12);
            self.v_prev += (dt / c) * i_branch;
            self.v_gamma = self.v_prev;
            self.i_esl = i_branch;
            let i_leak = if self.r_leak > 0.0 {
                v_term / self.r_leak
            } else {
                0.0
            };
            self.i_prev = i_branch + i_leak;
            return;
        }
        self.i_prev = (c / dt) * (v_term - self.v_prev);
        self.v_prev = v_term;
        self.v_gamma = v_term;
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        if self.has_series_parasitics() {
            let eff_dt = match stage {
                IntegrationStage::BackwardEuler => dt,
                IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
                IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
            };
            self.update_state(solution, eff_dt, time);
            return;
        }
        let v_new = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        let c = self.c_eff();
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
                self.i_prev = c * (a0 * v_new - a1 * self.v_gamma + a2 * self.v_prev);
                self.v_prev = v_new;
            }
        }
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.i_prev as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.v_prev, self.i_prev, self.v_gamma, self.i_esl]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 3 {
            self.v_prev = state[0];
            self.i_prev = state[1];
            self.v_gamma = state[2];
        }
        if state.len() >= 4 {
            self.i_esl = state[3];
        }
    }
}

/// Inductor companion model supporting Backward Euler, 2-stage TR-BDF2, and Level 2 physics
/// (`dcr`, nonlinear saturation `L(I) = L0 / (1 + (I/I_sat)^2)`, parallel capacitance `c_p`).
pub struct Inductor {
    id: String,
    n_a: Option<usize>,
    n_b: Option<usize>,
    l0: f64,
    i_prev: f64,
    v_prev: f64,
    i_gamma: f64,
    // Level 2 parasitics
    model_level: u8,
    dcr: f64,
    i_sat: f64,
    c_p: f64,
}

impl Inductor {
    pub fn new(id: String, n_a: Option<usize>, n_b: Option<usize>, l: f64, i_init: f64) -> Self {
        Self {
            id,
            n_a,
            n_b,
            l0: l,
            i_prev: i_init,
            v_prev: 0.0,
            i_gamma: i_init,
            model_level: 1,
            dcr: 0.0,
            i_sat: 0.0,
            c_p: 0.0,
        }
    }

    pub fn with_level2(mut self, dcr: f64, i_sat: f64, c_p: f64) -> Self {
        self.model_level = 2;
        self.dcr = dcr.max(0.0);
        self.i_sat = i_sat.max(0.0);
        self.c_p = c_p.max(0.0);
        self
    }

    #[inline]
    fn l_eff(&self) -> f64 {
        if self.model_level >= 2 && self.i_sat > 0.0 {
            let ratio = self.i_prev / self.i_sat;
            (self.l0 / (1.0 + ratio * ratio)).max(self.l0 * 0.05)
        } else {
            self.l0
        }
    }

    #[inline]
    fn has_l2_parasitics(&self) -> bool {
        self.model_level >= 2 && (self.dcr > 0.0 || self.c_p > 0.0 || self.i_sat > 0.0)
    }
}

impl Component for Inductor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let l = self.l_eff();
        if self.model_level >= 2 && self.c_p > 0.0 {
            let g_cp = self.c_p / dt;
            mna.stamp_conductance(self.n_a, self.n_b, g_cp);
            mna.stamp_current_source(self.n_b, self.n_a, g_cp * self.v_prev);
        }
        if self.model_level >= 2 && self.dcr > 0.0 {
            // Series DCR + L: v = (dcr + L/dt)*i - (L/dt)*i_prev
            let r_eq = self.dcr + l / dt;
            let g_eq = 1.0 / r_eq;
            let i_eq = (l / dt) * g_eq * self.i_prev;
            mna.stamp_conductance(self.n_a, self.n_b, g_eq);
            mna.stamp_current_source(self.n_a, self.n_b, i_eq);
            return;
        }
        let g_eq = dt / l;
        mna.stamp_conductance(self.n_a, self.n_b, g_eq);
        mna.stamp_current_source(self.n_a, self.n_b, self.i_prev);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_conductance(self.n_a, self.n_b, 1e-9);
        mna.stamp_current_source(self.n_a, self.n_b, self.i_prev);
    }

    fn stamp_stage(&self, mna: &mut MnaSystem, dt: f64, time: f64, stage: IntegrationStage) {
        if self.has_l2_parasitics() {
            let eff_dt = match stage {
                IntegrationStage::BackwardEuler => dt,
                IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
                IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
            };
            self.stamp(mna, eff_dt, time);
            return;
        }
        let l = self.l0;
        match stage {
            IntegrationStage::BackwardEuler => self.stamp(mna, dt, time),
            IntegrationStage::TrBdf2Stage1 => {
                let g1 = (TR_BDF2_GAMMA * dt) / (2.0 * l);
                let i_eq = self.i_prev + g1 * self.v_prev;
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_a, self.n_b, i_eq);
            }
            IntegrationStage::TrBdf2Stage2 => {
                let g = TR_BDF2_GAMMA;
                let g1 = (g * dt) / (2.0 * l);
                let a1 = 1.0 / (g * (1.0 - g) * dt);
                let a2 = (1.0 - g) / (g * dt);
                let i_eq = g1 * l * (a1 * self.i_gamma - a2 * self.i_prev);
                mna.stamp_conductance(self.n_a, self.n_b, g1);
                mna.stamp_current_source(self.n_a, self.n_b, i_eq);
            }
        }
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        let v_l = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        let l = self.l_eff();
        if self.model_level >= 2 && self.dcr > 0.0 {
            let r_eq = self.dcr + l / dt;
            self.i_prev = (v_l + (l / dt) * self.i_prev) / r_eq;
        } else {
            self.i_prev += (dt / l) * v_l;
        }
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
        if self.has_l2_parasitics() {
            let eff_dt = match stage {
                IntegrationStage::BackwardEuler => dt,
                IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
                IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
            };
            self.update_state(solution, eff_dt, time);
            return;
        }
        let v_l = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_b);
        let l = self.l0;
        match stage {
            IntegrationStage::BackwardEuler => self.update_state(solution, dt, time),
            IntegrationStage::TrBdf2Stage1 => {
                let g1 = (TR_BDF2_GAMMA * dt) / (2.0 * l);
                self.i_gamma = self.i_prev + g1 * (v_l + self.v_prev);
            }
            IntegrationStage::TrBdf2Stage2 => {
                let g = TR_BDF2_GAMMA;
                let g1 = (g * dt) / (2.0 * l);
                let a1 = 1.0 / (g * (1.0 - g) * dt);
                let a2 = (1.0 - g) / (g * dt);
                self.i_prev = g1 * v_l + g1 * l * (a1 * self.i_gamma - a2 * self.i_prev);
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

/// Isolated Ground (`IsolatedGround` / `GNDn`): ties an isolated ground domain to main `"0"`
/// through a `1 GOhm` (`1e-9 S`) reference resistor to prevent singular MNA sub-matrices.
pub struct IsolatedGround {
    id: String,
    node: Option<usize>,
}

impl IsolatedGround {
    pub fn new(id: String, node: Option<usize>) -> Self {
        Self { id, node }
    }
}

impl Component for IsolatedGround {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_conductance(self.node, None, 1e-9);
    }
}
