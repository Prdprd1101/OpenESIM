//! V1.1.0 Active & Switching Power Components:
//! - `Relay` (Level 1/2 electromechanical coil + NO/NC contacts)
//! - `Thyristor` (SCR) & `Triac` (Level 1/2 latching semiconductor switches)
//! - `Optocoupler` (1-Level galvanic isolation LED + phototransistor)
//! - `Bjt` (`NPN`/`PNP`, Level 1/2 active + saturation + cutoff)
//! - `OpAmp` (finite gain + saturation rails + `r_in`/`r_out`, no slew rate)
//! - `VoltageRegulator` (LDO/linear regulator with `v_out`, `v_dropout`, `i_limit`, `r_out`)
//! - `ZenerDiode` (forward `v_f` + reverse Zener breakdown `v_z`/`r_z`)

use crate::components::Component;
use crate::solver::mna::{MnaSolution, MnaSystem};

/// 1. Electromechanical Relay (`nodes = [coil_p, coil_n, com, no, nc]` or 4-pin `[coil_p, coil_n, sw_a, sw_b]`).
pub struct Relay {
    id: String,
    coil_p: Option<usize>,
    coil_n: Option<usize>,
    com: Option<usize>,
    no: Option<usize>,
    nc: Option<usize>,
    v_coil_on: f64,
    v_coil_off: f64,
    r_on: f64,
    r_off: f64,
    r_coil: f64,
    l_coil: f64,
    t_operate: f64,
    t_release: f64,
    model_level: u8,
    // State
    i_coil: f64,
    energized: bool,
    pending_target: bool,
    timer: f64,
}

#[derive(Debug, Clone)]
pub struct RelayParams {
    pub model_level: u8,
    pub v_coil_on: f64,
    pub v_coil_off: f64,
    pub r_on: f64,
    pub r_off: f64,
    pub r_coil: f64,
    pub l_coil: f64,
    pub t_operate: f64,
    pub t_release: f64,
}

impl Relay {
    pub fn new(
        id: String,
        coil_p: Option<usize>,
        coil_n: Option<usize>,
        com: Option<usize>,
        no: Option<usize>,
        nc: Option<usize>,
        p: RelayParams,
    ) -> Self {
        Self {
            id,
            coil_p,
            coil_n,
            com,
            no,
            nc,
            v_coil_on: p.v_coil_on.max(0.1),
            v_coil_off: p.v_coil_off.max(0.0),
            r_on: p.r_on.max(1e-6),
            r_off: p.r_off.max(1.0),
            r_coil: p.r_coil.max(1.0),
            l_coil: p.l_coil.max(0.0),
            t_operate: p.t_operate.max(0.0),
            t_release: p.t_release.max(0.0),
            model_level: p.model_level,
            i_coil: 0.0,
            energized: false,
            pending_target: false,
            timer: 0.0,
        }
    }
}

impl Component for Relay {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, _time: f64) -> Option<bool> {
        Some(self.energized)
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        // Coil winding (Level 2 supports L_coil in series with R_coil)
        if self.model_level >= 2 && self.l_coil > 0.0 && dt > 0.0 {
            let r_eq = self.r_coil + self.l_coil / dt;
            let g_eq = 1.0 / r_eq;
            let i_eq = (self.l_coil / dt) * g_eq * self.i_coil;
            mna.stamp_conductance(self.coil_p, self.coil_n, g_eq);
            mna.stamp_current_source(self.coil_p, self.coil_n, i_eq);
        } else {
            mna.stamp_conductance(self.coil_p, self.coil_n, 1.0 / self.r_coil);
        }

        // Contacts: NO closed when energized, NC closed when de-energized
        let g_no = if self.energized {
            1.0 / self.r_on
        } else {
            1.0 / self.r_off
        };
        mna.stamp_conductance(self.com, self.no, g_no);

        if let Some(nc_node) = self.nc {
            let g_nc = if self.energized {
                1.0 / self.r_off
            } else {
                1.0 / self.r_on
            };
            mna.stamp_conductance(self.com, Some(nc_node), g_nc);
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        if self.model_level >= 2 && (self.t_operate > 0.0 || self.t_release > 0.0) {
            return false; // Delayed switching handled in update_state
        }
        let v_coil = (solution.node_voltage(self.coil_p) - solution.node_voltage(self.coil_n)).abs();
        let next = if self.energized {
            v_coil >= self.v_coil_off
        } else {
            v_coil >= self.v_coil_on
        };
        if next != self.energized {
            self.energized = next;
            true
        } else {
            false
        }
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        let v_coil = solution.node_voltage(self.coil_p) - solution.node_voltage(self.coil_n);
        if self.model_level >= 2 && self.l_coil > 0.0 && dt > 0.0 {
            let r_eq = self.r_coil + self.l_coil / dt;
            self.i_coil = (v_coil + (self.l_coil / dt) * self.i_coil) / r_eq;
        } else {
            self.i_coil = v_coil / self.r_coil;
        }

        if self.model_level >= 2 && (self.t_operate > 0.0 || self.t_release > 0.0) {
            let want = if self.energized {
                v_coil.abs() >= self.v_coil_off
            } else {
                v_coil.abs() >= self.v_coil_on
            };
            if want != self.energized {
                if want == self.pending_target {
                    self.timer += dt;
                } else {
                    self.pending_target = want;
                    self.timer = dt;
                }
                let delay = if want { self.t_operate } else { self.t_release };
                if self.timer >= delay {
                    self.energized = want;
                    self.timer = 0.0;
                }
            } else {
                self.pending_target = self.energized;
                self.timer = 0.0;
            }
        }
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let v_sw = solution.node_voltage(self.com) - solution.node_voltage(self.no);
        let r = if self.energized { self.r_on } else { self.r_off };
        Some((format!("{}.i", self.id), (v_sw / r) as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![
            self.i_coil,
            if self.energized { 1.0 } else { 0.0 },
            if self.pending_target { 1.0 } else { 0.0 },
            self.timer,
        ]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 4 {
            self.i_coil = state[0];
            self.energized = state[1] > 0.5;
            self.pending_target = state[2] > 0.5;
            self.timer = state[3];
        }
    }
}

/// Thyristor (SCR) & TRIAC (`nodes = [anode/mt1, cathode/mt2, gate]`).
///
/// Latches ON when gate >= `v_th` and forward-biased (or bidirectional for TRIAC);
/// stays latched until current drops below `i_hold`.
pub struct Thyristor {
    id: String,
    n_a: Option<usize>,
    n_k: Option<usize>,
    n_g: Option<usize>,
    is_triac: bool,
    v_th: f64,
    i_hold: f64,
    v_f: f64,
    r_on: f64,
    r_off: f64,
    latched: bool,
}

impl Thyristor {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_a: Option<usize>,
        n_k: Option<usize>,
        n_g: Option<usize>,
        is_triac: bool,
        v_th: f64,
        i_hold: f64,
        v_f: f64,
        r_on: f64,
        r_off: f64,
    ) -> Self {
        Self {
            id,
            n_a,
            n_k,
            n_g,
            is_triac,
            v_th,
            i_hold: i_hold.max(1e-6),
            v_f: v_f.max(0.0),
            r_on: r_on.max(1e-6),
            r_off: r_off.max(1.0),
            latched: false,
        }
    }
}

impl Component for Thyristor {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, _time: f64) -> Option<bool> {
        Some(self.latched)
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        // High-Z gate input to cathode
        mna.stamp_conductance(self.n_g, self.n_k, 1e-6);
        if self.latched {
            let g_on = 1.0 / self.r_on;
            mna.stamp_conductance(self.n_a, self.n_k, g_on);
            if !self.is_triac && self.v_f > 0.0 {
                mna.stamp_current_source(self.n_k, self.n_a, self.v_f * g_on);
            }
        } else {
            mna.stamp_conductance(self.n_a, self.n_k, 1.0 / self.r_off);
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let v_ak = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_k);
        let v_gk = solution.node_voltage(self.n_g) - solution.node_voltage(self.n_k);
        let gate_trig = if self.is_triac {
            v_gk.abs() >= self.v_th
        } else {
            v_gk >= self.v_th
        };

        let next = if self.latched {
            if self.is_triac {
                let i_mt = (v_ak / self.r_on).abs();
                i_mt >= self.i_hold || (gate_trig && v_ak.abs() > 1e-3)
            } else {
                let i_ak = (v_ak - self.v_f) / self.r_on;
                i_ak >= self.i_hold || (gate_trig && v_ak > self.v_f)
            }
        } else if self.is_triac {
            gate_trig && v_ak.abs() > self.v_f
        } else {
            gate_trig && v_ak > self.v_f
        };

        if next != self.latched {
            self.latched = next;
            true
        } else {
            false
        }
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let v_ak = solution.node_voltage(self.n_a) - solution.node_voltage(self.n_k);
        let i = if self.latched {
            if self.is_triac {
                v_ak / self.r_on
            } else {
                (v_ak - self.v_f) / self.r_on
            }
        } else {
            v_ak / self.r_off
        };
        Some((format!("{}.i", self.id), i as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![if self.latched { 1.0 } else { 0.0 }]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if let Some(&v) = state.first() {
            self.latched = v > 0.5;
        }
    }
}

/// 3. Optocoupler (1 Level, full galvanic isolation): `nodes = [led_a, led_k, col, emit]`.
pub struct Optocoupler {
    id: String,
    led_a: Option<usize>,
    led_k: Option<usize>,
    col: Option<usize>,
    emit: Option<usize>,
    v_f: f64,
    r_in: f64,
    ctr: f64,
    r_on: f64,
    r_off: f64,
    led_on: bool,
    i_led: f64,
}

impl Optocoupler {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        led_a: Option<usize>,
        led_k: Option<usize>,
        col: Option<usize>,
        emit: Option<usize>,
        v_f: f64,
        r_in: f64,
        ctr: f64,
        r_on: f64,
        r_off: f64,
    ) -> Self {
        Self {
            id,
            led_a,
            led_k,
            col,
            emit,
            v_f: v_f.max(0.0),
            r_in: r_in.max(1.0),
            ctr: ctr.max(0.01),
            r_on: r_on.max(1e-3),
            r_off: r_off.max(1.0),
            led_on: false,
            i_led: 0.0,
        }
    }
}

impl Component for Optocoupler {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, _time: f64) -> Option<bool> {
        Some(self.led_on)
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        // Input LED side
        if self.led_on {
            let g_in = 1.0 / self.r_in;
            mna.stamp_conductance(self.led_a, self.led_k, g_in);
            if self.v_f > 0.0 {
                mna.stamp_current_source(self.led_k, self.led_a, self.v_f * g_in);
            }
        } else {
            mna.stamp_conductance(self.led_a, self.led_k, 1e-7);
        }

        // Output phototransistor side (galvanically isolated from LED side)
        let g_out = if self.led_on && (self.i_led * self.ctr) > 1e-4 {
            1.0 / self.r_on
        } else {
            1.0 / self.r_off
        };
        mna.stamp_conductance(self.col, self.emit, g_out);
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let v_led = solution.node_voltage(self.led_a) - solution.node_voltage(self.led_k);
        let next_on = v_led > self.v_f + 1e-6;
        let next_i = if next_on {
            ((v_led - self.v_f) / self.r_in).max(0.0)
        } else {
            0.0
        };
        let changed = next_on != self.led_on || (next_i - self.i_led).abs() > 1e-4;
        self.led_on = next_on;
        self.i_led = next_i;
        changed
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let v_ce = solution.node_voltage(self.col) - solution.node_voltage(self.emit);
        let r = if self.led_on { self.r_on } else { self.r_off };
        Some((format!("{}.i", self.id), (v_ce / r) as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![if self.led_on { 1.0 } else { 0.0 }, self.i_led]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 2 {
            self.led_on = state[0] > 0.5;
            self.i_led = state[1];
        }
    }
}

/// Bipolar Junction Transistor (`BJT`: `NPN` / `PNP`, `nodes = [collector, base, emitter]`).
///
/// Supports Cutoff, Active (`I_c = beta * I_b * (1 + V_ce / V_a)`), and Saturation (`V_ce = v_ce_sat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BjtRegion {
    Cutoff,
    Active,
    Saturation,
}

pub struct Bjt {
    id: String,
    n_c: Option<usize>,
    n_b: Option<usize>,
    n_e: Option<usize>,
    is_pnp: bool,
    beta: f64,
    v_be_on: f64,
    v_ce_sat: f64,
    v_a: f64,
    r_b: f64,
    r_c: f64,
    r_e: f64,
    model_level: u8,
    region: BjtRegion,
    i_b: f64,
    i_c: f64,
}

#[derive(Debug, Clone)]
pub struct BjtParams {
    pub is_pnp: bool,
    pub model_level: u8,
    pub beta: f64,
    pub v_be_on: f64,
    pub v_ce_sat: f64,
    pub v_a: f64,
    pub r_b: f64,
    pub r_c: f64,
    pub r_e: f64,
}

impl Bjt {
    pub fn new(
        id: String,
        n_c: Option<usize>,
        n_b: Option<usize>,
        n_e: Option<usize>,
        p: BjtParams,
    ) -> Self {
        Self {
            id,
            n_c,
            n_b,
            n_e,
            is_pnp: p.is_pnp,
            beta: p.beta.max(1.0),
            v_be_on: p.v_be_on.max(0.1),
            v_ce_sat: p.v_ce_sat.max(0.01),
            v_a: p.v_a.max(0.0),
            r_b: p.r_b.max(1.0),
            r_c: p.r_c.max(0.05),
            r_e: p.r_e.max(0.0),
            model_level: p.model_level,
            region: BjtRegion::Cutoff,
            i_b: 0.0,
            i_c: 0.0,
        }
    }
}

impl Component for Bjt {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, _time: f64) -> Option<bool> {
        Some(self.region != BjtRegion::Cutoff)
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        let pol = if self.is_pnp { -1.0 } else { 1.0 };
        let r_be = if self.model_level >= 2 {
            self.r_b + self.r_e
        } else {
            10.0
        };
        let r_ce_sat = if self.model_level >= 2 {
            (self.r_c + self.r_e).max(0.05)
        } else {
            0.1
        };

        match self.region {
            BjtRegion::Cutoff => {
                mna.stamp_conductance(self.n_b, self.n_e, 1e-7);
                mna.stamp_conductance(self.n_c, self.n_e, 1e-7);
            }
            BjtRegion::Active => {
                let g_be = 1.0 / r_be;
                mna.stamp_conductance(self.n_b, self.n_e, g_be);
                // Stamp V_be_on offset
                if self.is_pnp {
                    mna.stamp_current_source(self.n_b, self.n_e, self.v_be_on * g_be);
                } else {
                    mna.stamp_current_source(self.n_e, self.n_b, self.v_be_on * g_be);
                }
                // Collector-emitter controlled current source `i_c` + Early resistance
                let g_early = if self.model_level >= 2 && self.v_a > 1.0 && self.i_c > 1e-9 {
                    self.i_c / self.v_a
                } else {
                    1e-7
                };
                mna.stamp_conductance(self.n_c, self.n_e, g_early);
                let i_ce = pol * self.i_c;
                mna.stamp_current_source(self.n_c, self.n_e, i_ce);
            }
            BjtRegion::Saturation => {
                let g_be = 1.0 / r_be;
                mna.stamp_conductance(self.n_b, self.n_e, g_be);
                if self.is_pnp {
                    mna.stamp_current_source(self.n_b, self.n_e, self.v_be_on * g_be);
                } else {
                    mna.stamp_current_source(self.n_e, self.n_b, self.v_be_on * g_be);
                }
                let g_sat = 1.0 / r_ce_sat;
                mna.stamp_conductance(self.n_c, self.n_e, g_sat);
                if self.is_pnp {
                    mna.stamp_current_source(self.n_c, self.n_e, self.v_ce_sat * g_sat);
                } else {
                    mna.stamp_current_source(self.n_e, self.n_c, self.v_ce_sat * g_sat);
                }
            }
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let pol = if self.is_pnp { -1.0 } else { 1.0 };
        let v_be = pol * (solution.node_voltage(self.n_b) - solution.node_voltage(self.n_e));
        let v_ce = pol * (solution.node_voltage(self.n_c) - solution.node_voltage(self.n_e));
        let r_be = if self.model_level >= 2 {
            self.r_b + self.r_e
        } else {
            10.0
        };

        let (next_region, next_ib, next_ic) = if v_be < self.v_be_on - 1e-4 {
            (BjtRegion::Cutoff, 0.0, 0.0)
        } else {
            let ib = ((v_be - self.v_be_on) / r_be).max(0.0);
            let early = if self.model_level >= 2 && self.v_a > 1.0 {
                1.0 + (v_ce.max(0.0) / self.v_a)
            } else {
                1.0
            };
            let ic_active = self.beta * ib * early;
            if v_ce <= self.v_ce_sat + 1e-4 {
                (BjtRegion::Saturation, ib, ic_active)
            } else {
                (BjtRegion::Active, ib, ic_active)
            }
        };

        let changed = next_region != self.region
            || (next_region == BjtRegion::Active && (next_ic - self.i_c).abs() > 1e-4 * (1.0 + self.i_c));
        self.region = next_region;
        self.i_b = next_ib;
        self.i_c = next_ic;
        changed
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let pol = if self.is_pnp { -1.0 } else { 1.0 };
        let i = match self.region {
            BjtRegion::Cutoff => 0.0,
            BjtRegion::Active => pol * self.i_c,
            BjtRegion::Saturation => {
                let r_sat = if self.model_level >= 2 {
                    (self.r_c + self.r_e).max(0.05)
                } else {
                    0.1
                };
                let v_ce = pol * (solution.node_voltage(self.n_c) - solution.node_voltage(self.n_e));
                pol * ((v_ce - self.v_ce_sat) / r_sat)
            }
        };
        Some((format!("{}.i", self.id), i as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        let r_code = match self.region {
            BjtRegion::Cutoff => 0.0,
            BjtRegion::Active => 1.0,
            BjtRegion::Saturation => 2.0,
        };
        vec![r_code, self.i_b, self.i_c]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 3 {
            self.region = match state[0].round() as i32 {
                1 => BjtRegion::Active,
                2 => BjtRegion::Saturation,
                _ => BjtRegion::Cutoff,
            };
            self.i_b = state[1];
            self.i_c = state[2];
        }
    }
}

/// Operational Amplifier (`OpAmp`, `nodes = [in_p, in_n, out]`).
///
/// Linear finite gain `A * (v_p - v_n)` clamped to `[v_sat_neg, v_sat_pos]` with `r_in`, `r_out`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpAmpMode {
    Linear,
    SatPos,
    SatNeg,
}

pub struct OpAmp {
    id: String,
    n_p: Option<usize>,
    n_n: Option<usize>,
    n_out: Option<usize>,
    gain: f64,
    v_sat_pos: f64,
    v_sat_neg: f64,
    r_in: f64,
    r_out: f64,
    branch_idx: usize,
    mode: OpAmpMode,
}

impl OpAmp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_p: Option<usize>,
        n_n: Option<usize>,
        n_out: Option<usize>,
        gain: f64,
        v_sat_pos: f64,
        v_sat_neg: f64,
        r_in: f64,
        r_out: f64,
        branch_idx: usize,
    ) -> Self {
        Self {
            id,
            n_p,
            n_n,
            n_out,
            gain: gain.max(1.0),
            v_sat_pos,
            v_sat_neg,
            r_in: r_in.max(1e3),
            r_out: r_out.max(1e-3),
            branch_idx,
            mode: OpAmpMode::Linear,
        }
    }
}

impl Component for OpAmp {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, _time: f64) -> Option<bool> {
        Some(self.mode != OpAmpMode::Linear)
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_conductance(self.n_p, self.n_n, 1.0 / self.r_in);
        // Tiny reference bleed to GND on inputs prevents singular floating nodes
        mna.stamp_conductance(self.n_p, None, 1e-9);
        mna.stamp_conductance(self.n_n, None, 1e-9);

        match self.mode {
            OpAmpMode::Linear => {
                // Exact VCVS with output impedance r_out:
                // v_out - A*(v_p - v_n) + r_out * i_br = 0
                mna.stamp_vcvs(self.n_out, None, self.n_p, self.n_n, self.branch_idx, self.gain, self.r_out);
            }
            OpAmpMode::SatPos => {
                mna.stamp_vcvs(self.n_out, None, None, None, self.branch_idx, 0.0, self.r_out);
                mna.stamp_branch_rhs(self.branch_idx, self.v_sat_pos);
            }
            OpAmpMode::SatNeg => {
                mna.stamp_vcvs(self.n_out, None, None, None, self.branch_idx, 0.0, self.r_out);
                mna.stamp_branch_rhs(self.branch_idx, self.v_sat_neg);
            }
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let v_diff = solution.node_voltage(self.n_p) - solution.node_voltage(self.n_n);
        let v_ideal = self.gain * v_diff;
        let next = if v_ideal > self.v_sat_pos {
            OpAmpMode::SatPos
        } else if v_ideal < self.v_sat_neg {
            OpAmpMode::SatNeg
        } else {
            OpAmpMode::Linear
        };
        if next != self.mode {
            self.mode = next;
            true
        } else {
            false
        }
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((
            format!("{}.i", self.id),
            (-solution.branch_current(self.branch_idx)) as f32,
        ))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![match self.mode {
            OpAmpMode::Linear => 0.0,
            OpAmpMode::SatPos => 1.0,
            OpAmpMode::SatNeg => 2.0,
        }]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if let Some(&v) = state.first() {
            self.mode = match v.round() as i32 {
                1 => OpAmpMode::SatPos,
                2 => OpAmpMode::SatNeg,
                _ => OpAmpMode::Linear,
            };
        }
    }
}

/// Linear Voltage Regulator (`VoltageRegulator`, `nodes = [in, gnd, out]`).
///
/// Regulates `V(out) - V(gnd) = min(v_out, max(0, V(in) - V(gnd) - v_dropout))` with `i_limit` and `r_out`.
pub struct VoltageRegulator {
    id: String,
    n_in: Option<usize>,
    n_gnd: Option<usize>,
    n_out: Option<usize>,
    v_out: f64,
    v_dropout: f64,
    i_limit: f64,
    r_out: f64,
    v_target: f64,
    in_current_limit: bool,
}

impl VoltageRegulator {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_in: Option<usize>,
        n_gnd: Option<usize>,
        n_out: Option<usize>,
        v_out: f64,
        v_dropout: f64,
        i_limit: f64,
        r_out: f64,
    ) -> Self {
        Self {
            id,
            n_in,
            n_gnd,
            n_out,
            v_out: v_out.max(0.0),
            v_dropout: v_dropout.max(0.0),
            i_limit: i_limit.max(1e-3),
            r_out: r_out.max(1e-3),
            v_target: v_out.max(0.0),
            in_current_limit: false,
        }
    }
}

impl Component for VoltageRegulator {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        // Quiescent input conductance
        mna.stamp_conductance(self.n_in, self.n_gnd, 1e-4);
        if self.in_current_limit {
            mna.stamp_conductance(self.n_out, self.n_gnd, 1e-6);
            mna.stamp_current_source(self.n_gnd, self.n_out, self.i_limit);
        } else {
            let g_out = 1.0 / self.r_out;
            mna.stamp_conductance(self.n_out, self.n_gnd, g_out);
            mna.stamp_current_source(self.n_gnd, self.n_out, self.v_target * g_out);
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let v_in = solution.node_voltage(self.n_in) - solution.node_voltage(self.n_gnd);
        let v_o = solution.node_voltage(self.n_out) - solution.node_voltage(self.n_gnd);
        let next_target = (v_in - self.v_dropout).clamp(0.0, self.v_out);
        let i_out = if self.in_current_limit {
            self.i_limit
        } else {
            (self.v_target - v_o) / self.r_out
        };
        let next_limit = if self.in_current_limit {
            v_o < next_target - 1e-3
        } else {
            i_out > self.i_limit
        };
        let changed = (next_target - self.v_target).abs() > 1e-3 || next_limit != self.in_current_limit;
        self.v_target = next_target;
        self.in_current_limit = next_limit;
        changed
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let v_o = solution.node_voltage(self.n_out) - solution.node_voltage(self.n_gnd);
        let i = if self.in_current_limit {
            self.i_limit
        } else {
            (self.v_target - v_o) / self.r_out
        };
        Some((format!("{}.i", self.id), i as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.v_target, if self.in_current_limit { 1.0 } else { 0.0 }]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 2 {
            self.v_target = state[0];
            self.in_current_limit = state[1] > 0.5;
        }
    }
}

/// Zener Diode (`ZenerDiode`, `nodes = [anode, cathode]`).
///
/// Forward conduction at `v_d > v_f` (series `r_on`); reverse Zener breakdown at `v_d < -v_z` (series `r_z`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZenerRegion {
    Blocking,
    Forward,
    Breakdown,
}

pub struct ZenerDiode {
    id: String,
    n_anode: Option<usize>,
    n_cathode: Option<usize>,
    v_f: f64,
    v_z: f64,
    r_z: f64,
    r_on: f64,
    r_off: f64,
    region: ZenerRegion,
}

impl ZenerDiode {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_anode: Option<usize>,
        n_cathode: Option<usize>,
        v_f: f64,
        v_z: f64,
        r_z: f64,
        r_on: f64,
        r_off: f64,
    ) -> Self {
        Self {
            id,
            n_anode,
            n_cathode,
            v_f: v_f.max(0.0),
            v_z: v_z.max(0.1),
            r_z: r_z.max(1e-3),
            r_on: r_on.max(1e-4),
            r_off: r_off.max(1.0),
            region: ZenerRegion::Blocking,
        }
    }
}

impl Component for ZenerDiode {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, _time: f64) -> Option<bool> {
        Some(self.region != ZenerRegion::Blocking)
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        match self.region {
            ZenerRegion::Blocking => {
                mna.stamp_conductance(self.n_anode, self.n_cathode, 1.0 / self.r_off);
            }
            ZenerRegion::Forward => {
                let g = 1.0 / self.r_on;
                mna.stamp_conductance(self.n_anode, self.n_cathode, g);
                if self.v_f > 0.0 {
                    mna.stamp_current_source(self.n_cathode, self.n_anode, self.v_f * g);
                }
            }
            ZenerRegion::Breakdown => {
                // Reverse breakdown: v_cathode - v_anode = v_z + r_z * i_rev
                let g = 1.0 / self.r_z;
                mna.stamp_conductance(self.n_anode, self.n_cathode, g);
                mna.stamp_current_source(self.n_anode, self.n_cathode, self.v_z * g);
            }
        }
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let v_d = solution.node_voltage(self.n_anode) - solution.node_voltage(self.n_cathode);
        let next = match self.region {
            ZenerRegion::Forward => {
                if (v_d - self.v_f) / self.r_on >= -1e-9 {
                    ZenerRegion::Forward
                } else if v_d < -self.v_z - 1e-6 {
                    ZenerRegion::Breakdown
                } else {
                    ZenerRegion::Blocking
                }
            }
            ZenerRegion::Breakdown => {
                if (-v_d - self.v_z) / self.r_z >= -1e-9 {
                    ZenerRegion::Breakdown
                } else if v_d > self.v_f + 1e-6 {
                    ZenerRegion::Forward
                } else {
                    ZenerRegion::Blocking
                }
            }
            ZenerRegion::Blocking => {
                if v_d > self.v_f + 1e-6 {
                    ZenerRegion::Forward
                } else if v_d < -self.v_z - 1e-6 {
                    ZenerRegion::Breakdown
                } else {
                    ZenerRegion::Blocking
                }
            }
        };
        if next != self.region {
            self.region = next;
            true
        } else {
            false
        }
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let v_d = solution.node_voltage(self.n_anode) - solution.node_voltage(self.n_cathode);
        let i = match self.region {
            ZenerRegion::Blocking => v_d / self.r_off,
            ZenerRegion::Forward => (v_d - self.v_f) / self.r_on,
            ZenerRegion::Breakdown => (v_d + self.v_z) / self.r_z,
        };
        Some((format!("{}.i", self.id), i as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![match self.region {
            ZenerRegion::Blocking => 0.0,
            ZenerRegion::Forward => 1.0,
            ZenerRegion::Breakdown => 2.0,
        }]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if let Some(&v) = state.first() {
            self.region = match v.round() as i32 {
                1 => ZenerRegion::Forward,
                2 => ZenerRegion::Breakdown,
                _ => ZenerRegion::Blocking,
            };
        }
    }
}
