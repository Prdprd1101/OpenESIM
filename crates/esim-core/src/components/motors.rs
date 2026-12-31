//! Phase 4 Electrical Machine Models (`PMSM`, `InductionMotor`, `BLDC`) and `Transformer`.

use crate::components::{Component, IntegrationStage, TR_BDF2_GAMMA};
use crate::solver::mna::{MnaSolution, MnaSystem};
use std::f64::consts::{PI, TAU};

const TWO_THIRDS_PI: f64 = 2.0 * PI / 3.0;
const RAD_S_TO_RPM: f64 = 60.0 / TAU;

#[inline]
fn clarke_park_abc(a: f64, b: f64, c: f64, theta: f64) -> (f64, f64) {
    let ct = theta.cos();
    let st = theta.sin();
    let ctm = (theta - TWO_THIRDS_PI).cos();
    let stm = (theta - TWO_THIRDS_PI).sin();
    let ctp = (theta + TWO_THIRDS_PI).cos();
    let stp = (theta + TWO_THIRDS_PI).sin();
    let d = (2.0 / 3.0) * (a * ct + b * ctm + c * ctp);
    let q = -(2.0 / 3.0) * (a * st + b * stm + c * stp);
    (d, q)
}

#[inline]
fn inv_park_dq(d: f64, q: f64, theta: f64) -> (f64, f64, f64) {
    let a = d * theta.cos() - q * theta.sin();
    let b = d * (theta - TWO_THIRDS_PI).cos() - q * (theta - TWO_THIRDS_PI).sin();
    let c = d * (theta + TWO_THIRDS_PI).cos() - q * (theta + TWO_THIRDS_PI).sin();
    (a, b, c)
}

/// Stamp balanced 3-phase star-connected winding (floating internal neutral) via exact star->delta transform.
fn stamp_star_delta_winding(
    mna: &mut MnaSystem,
    na: Option<usize>,
    nb: Option<usize>,
    nc: Option<usize>,
    g_phase: f64,
    i_eq: [f64; 3],
) {
    let g_delta = g_phase / 3.0;
    mna.stamp_conductance(na, nb, g_delta);
    mna.stamp_conductance(nb, nc, g_delta);
    mna.stamp_conductance(nc, na, g_delta);

    let mean = (i_eq[0] + i_eq[1] + i_eq[2]) / 3.0;
    let ia = i_eq[0] - mean;
    let ib = i_eq[1] - mean;
    let ic = i_eq[2] - mean;
    // Draw current FROM each phase node into the motor winding (Passive Sign Convention, net sum == 0)
    mna.stamp_current_source(na, None, ia);
    mna.stamp_current_source(nb, None, ib);
    mna.stamp_current_source(nc, None, ic);
}

#[inline]
fn phase_voltages_star(
    solution: &MnaSolution,
    na: Option<usize>,
    nb: Option<usize>,
    nc: Option<usize>,
) -> (f64, f64, f64) {
    let va = solution.node_voltage(na);
    let vb = solution.node_voltage(nb);
    let vc = solution.node_voltage(nc);
    let vn = (va + vb + vc) / 3.0;
    (va - vn, vb - vn, vc - vn)
}

/// 1. Three-phase Permanent Magnet Synchronous Motor (PMSM) in synchronous `dq0` frame.
/// - Electrical equations:
///   `v_d = R_s*i_d + L_d*di_d/dt - omega_e*L_q*i_q`
///   `v_q = R_s*i_q + L_q*di_q/dt + omega_e*(L_d*i_d + psi_f)`
/// - Torque: `T_e = 1.5 * p * (psi_f * i_q + (L_d - L_q) * i_d * i_q)`
/// - Mechanics: `J * d(omega_m)/dt = T_e - T_load - B * omega_m`
pub struct PmsmMotor {
    id: String,
    na: Option<usize>,
    nb: Option<usize>,
    nc: Option<usize>,
    rs: f64,
    ld: f64,
    lq: f64,
    psi_f: f64,
    p: f64,
    j: f64,
    b: f64,
    t_load: f64,
    // Dynamic states
    i_d: f64,
    i_q: f64,
    omega_m: f64,
    theta_m: f64,
    theta_e: f64,
    torque_e: f64,
    ia: f64,
    ib: f64,
    ic: f64,
    shaft_net: Option<String>,
    j_ext: f64,
    b_ext: f64,
    t_load_ext: f64,
}

#[derive(Debug, Clone)]
pub struct PmsmParams {
    pub rs: f64,
    pub ld: f64,
    pub lq: f64,
    pub psi_f: f64,
    pub p: f64,
    pub j: f64,
    pub b: f64,
    pub t_load: f64,
}

impl PmsmMotor {
    pub fn new(
        id: String,
        na: Option<usize>,
        nb: Option<usize>,
        nc: Option<usize>,
        params: PmsmParams,
    ) -> Self {
        Self {
            id,
            na,
            nb,
            nc,
            rs: params.rs.max(1e-6),
            ld: params.ld.max(1e-7),
            lq: params.lq.max(1e-7),
            psi_f: params.psi_f,
            p: params.p.max(1.0),
            j: params.j.max(1e-8),
            b: params.b.max(0.0),
            t_load: params.t_load,
            i_d: 0.0,
            i_q: 0.0,
            omega_m: 0.0,
            theta_m: 0.0,
            theta_e: 0.0,
            torque_e: 0.0,
            ia: 0.0,
            ib: 0.0,
            ic: 0.0,
            shaft_net: None,
            j_ext: 0.0,
            b_ext: 0.0,
            t_load_ext: 0.0,
        }
    }

    pub fn with_shaft(mut self, shaft: Option<String>) -> Self {
        self.shaft_net = shaft;
        self
    }

    fn effective_dt(dt: f64, stage: IntegrationStage) -> f64 {
        match stage {
            IntegrationStage::BackwardEuler => dt,
            IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
            IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
        }
    }
}

impl Component for PmsmMotor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let ls = 0.5 * (self.ld + self.lq);
        let g = 1.0 / (self.rs + ls / dt.max(1e-12));
        let omega_e = self.p * self.omega_m;
        let ed = -omega_e * self.lq * self.i_q;
        let eq = omega_e * (self.ld * self.i_d + self.psi_f);
        let (ea, eb, ec) = inv_park_dq(ed, eq, self.theta_e);
        let scale_hist = (ls / dt.max(1e-12)) * g;
        let i_eq = [
            scale_hist * self.ia - g * ea,
            scale_hist * self.ib - g * eb,
            scale_hist * self.ic - g * ec,
        ];
        stamp_star_delta_winding(mna, self.na, self.nb, self.nc, g, i_eq);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        // Zero current initial condition with tiny conductance to avoid singular nodes
        stamp_star_delta_winding(mna, self.na, self.nb, self.nc, 1e-6, [0.0; 3]);
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        if dt <= 0.0 {
            return;
        }
        let (van, vbn, vcn) = phase_voltages_star(solution, self.na, self.nb, self.nc);
        let (vd, vq) = clarke_park_abc(van, vbn, vcn, self.theta_e);
        let omega_e = self.p * self.omega_m;

        // Implicit 2x2 Backward Euler solve for (i_d, i_q) — unconditionally stable
        let a11 = 1.0 + dt * self.rs / self.ld;
        let a12 = -dt * omega_e * self.lq / self.ld;
        let a21 = dt * omega_e * self.ld / self.lq;
        let a22 = 1.0 + dt * self.rs / self.lq;
        let r1 = self.i_d + (dt / self.ld) * vd;
        let r2 = self.i_q + (dt / self.lq) * (vq - omega_e * self.psi_f);
        let det = a11 * a22 - a12 * a21;
        if det.abs() > 1e-18 {
            self.i_d = (r1 * a22 - a12 * r2) / det;
            self.i_q = (a11 * r2 - r1 * a21) / det;
        }

        // Electromagnetic torque and implicit mechanical update
        self.torque_e =
            1.5 * self.p * (self.psi_f * self.i_q + (self.ld - self.lq) * self.i_d * self.i_q);
        let j_eff = (self.j + self.j_ext).max(1e-8);
        let b_eff = self.b + self.b_ext;
        let t_load_eff = self.t_load + self.t_load_ext;
        self.omega_m = (self.omega_m + (dt / j_eff) * (self.torque_e - t_load_eff))
            / (1.0 + (dt / j_eff) * b_eff);
        self.theta_m += self.omega_m * dt;
        self.theta_e = (self.theta_e + self.p * self.omega_m * dt).rem_euclid(TAU);

        let (ia, ib, ic) = inv_park_dq(self.i_d, self.i_q, self.theta_e);
        self.ia = ia;
        self.ib = ib;
        self.ic = ic;
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        self.update_state(solution, Self::effective_dt(dt, stage), time);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.ia", self.id), self.ia as f32))
    }

    fn extra_probes(&self, _solution: &MnaSolution, _dt: f64) -> Vec<(String, f32)> {
        vec![
            (format!("{}.ib", self.id), self.ib as f32),
            (format!("{}.ic", self.id), self.ic as f32),
            (format!("{}.id", self.id), self.i_d as f32),
            (format!("{}.iq", self.id), self.i_q as f32),
            (format!("{}.omega_m", self.id), self.omega_m as f32),
            (
                format!("{}.rpm", self.id),
                (self.omega_m * RAD_S_TO_RPM) as f32,
            ),
            (format!("{}.theta_e", self.id), self.theta_e as f32),
            (format!("{}.torque_e", self.id), self.torque_e as f32),
        ]
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![
            self.i_d,
            self.i_q,
            self.omega_m,
            self.theta_e,
            self.torque_e,
            self.ia,
            self.ib,
            self.ic,
            self.theta_m,
        ]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 8 {
            self.i_d = state[0];
            self.i_q = state[1];
            self.omega_m = state[2];
            self.theta_e = state[3];
            self.torque_e = state[4];
            self.ia = state[5];
            self.ib = state[6];
            self.ic = state[7];
        }
        if state.len() >= 9 {
            self.theta_m = state[8];
        }
    }

    fn shaft_net(&self) -> Option<&str> {
        self.shaft_net.as_deref()
    }

    fn set_external_mechanics(&mut self, j_ext: f64, b_ext: f64, t_load_ext: f64) {
        self.j_ext = j_ext;
        self.b_ext = b_ext;
        self.t_load_ext = t_load_ext;
    }

    fn mechanical_state(&self) -> Option<(f64, f64, f64)> {
        Some((self.omega_m, self.theta_m, self.torque_e))
    }
}

/// 2. Three-phase Squirrel-Cage Induction Motor in stationary alpha-beta frame (implicit 4x4 BE).
pub struct InductionMotor {
    id: String,
    na: Option<usize>,
    nb: Option<usize>,
    nc: Option<usize>,
    rs: f64,
    rr: f64,
    ls: f64,
    lr: f64,
    lm: f64,
    p: f64,
    j: f64,
    b: f64,
    t_load: f64,
    // Dynamic states: stationary stator currents + rotor flux linkages
    i_sa: f64,
    i_sb: f64,
    psi_ra: f64,
    psi_rb: f64,
    omega_m: f64,
    theta_m: f64,
    theta_e: f64,
    torque_e: f64,
    ia: f64,
    ib: f64,
    ic: f64,
    shaft_net: Option<String>,
    j_ext: f64,
    b_ext: f64,
    t_load_ext: f64,
}

#[derive(Debug, Clone)]
pub struct InductionMotorParams {
    pub rs: f64,
    pub rr: f64,
    pub ls: f64,
    pub lr: f64,
    pub lm: f64,
    pub p: f64,
    pub j: f64,
    pub b: f64,
    pub t_load: f64,
}

impl InductionMotor {
    pub fn new(
        id: String,
        na: Option<usize>,
        nb: Option<usize>,
        nc: Option<usize>,
        params: InductionMotorParams,
    ) -> Self {
        let ls = params.ls.max(1e-6);
        let lr = params.lr.max(1e-6);
        let max_lm = (ls * lr).sqrt() * 0.995;
        let lm = params.lm.clamp(1e-7, max_lm);
        Self {
            id,
            na,
            nb,
            nc,
            rs: params.rs.max(1e-6),
            rr: params.rr.max(1e-6),
            ls,
            lr,
            lm,
            p: params.p.max(1.0),
            j: params.j.max(1e-8),
            b: params.b.max(0.0),
            t_load: params.t_load,
            i_sa: 0.0,
            i_sb: 0.0,
            psi_ra: 0.0,
            psi_rb: 0.0,
            omega_m: 0.0,
            theta_m: 0.0,
            theta_e: 0.0,
            torque_e: 0.0,
            ia: 0.0,
            ib: 0.0,
            ic: 0.0,
            shaft_net: None,
            j_ext: 0.0,
            b_ext: 0.0,
            t_load_ext: 0.0,
        }
    }

    pub fn with_shaft(mut self, shaft: Option<String>) -> Self {
        self.shaft_net = shaft;
        self
    }

    fn effective_dt(dt: f64, stage: IntegrationStage) -> f64 {
        match stage {
            IntegrationStage::BackwardEuler => dt,
            IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
            IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
        }
    }
}

fn solve_4x4(mut a: [[f64; 4]; 4], mut b: [f64; 4]) -> Option<[f64; 4]> {
    for k in 0..4 {
        let mut piv = k;
        let mut max_abs = a[k][k].abs();
        for (r, row) in a.iter().enumerate().skip(k + 1) {
            let v = row[k].abs();
            if v > max_abs {
                max_abs = v;
                piv = r;
            }
        }
        if max_abs < 1e-18 || !max_abs.is_finite() {
            return None;
        }
        if piv != k {
            a.swap(k, piv);
            b.swap(k, piv);
        }
        let diag = a[k][k];
        for r in (k + 1)..4 {
            let f = a[r][k] / diag;
            a[r][k] = 0.0;
            for c in (k + 1)..4 {
                a[r][c] -= f * a[k][c];
            }
            b[r] -= f * b[k];
        }
    }
    let mut x = [0.0; 4];
    for i in (0..4).rev() {
        let mut s = b[i];
        for j in (i + 1)..4 {
            s -= a[i][j] * x[j];
        }
        x[i] = s / a[i][i];
        if !x[i].is_finite() {
            return None;
        }
    }
    Some(x)
}

impl Component for InductionMotor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let sigma = (1.0 - (self.lm * self.lm) / (self.ls * self.lr)).max(1e-4);
        let ls_prime = sigma * self.ls;
        let kr = self.lm / self.lr;
        let tau_r = self.lr / self.rr;
        let r_eq = self.rs + kr * kr * self.rr;
        let omega_e = self.p * self.omega_m;

        let g = 1.0 / (r_eq + ls_prime / dt.max(1e-12));
        // Rotor flux back-EMF in stationary alpha-beta frame
        let e_alpha = -(kr / tau_r) * self.psi_ra - kr * omega_e * self.psi_rb;
        let e_beta = -(kr / tau_r) * self.psi_rb + kr * omega_e * self.psi_ra;
        let (ea, eb, ec) = inv_park_dq(e_alpha, e_beta, 0.0);
        let scale_hist = (ls_prime / dt.max(1e-12)) * g;
        let i_eq = [
            scale_hist * self.ia - g * ea,
            scale_hist * self.ib - g * eb,
            scale_hist * self.ic - g * ec,
        ];
        stamp_star_delta_winding(mna, self.na, self.nb, self.nc, g, i_eq);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        stamp_star_delta_winding(mna, self.na, self.nb, self.nc, 1e-6, [0.0; 3]);
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        if dt <= 0.0 {
            return;
        }
        let (van, vbn, vcn) = phase_voltages_star(solution, self.na, self.nb, self.nc);
        let (v_sa, v_sb) = clarke_park_abc(van, vbn, vcn, 0.0);

        let sigma = (1.0 - (self.lm * self.lm) / (self.ls * self.lr)).max(1e-4);
        let ls_prime = sigma * self.ls;
        let kr = self.lm / self.lr;
        let inv_tau_r = self.rr / self.lr;
        let r_eq = self.rs + kr * kr * self.rr;
        let omega_e = self.p * self.omega_m;

        // Implicit 4x4 Backward Euler for [i_sa, i_sb, psi_ra, psi_rb]
        let c1 = dt / ls_prime;
        let a = [
            [1.0 + c1 * r_eq, 0.0, -c1 * kr * inv_tau_r, -c1 * kr * omega_e],
            [0.0, 1.0 + c1 * r_eq, c1 * kr * omega_e, -c1 * kr * inv_tau_r],
            [-dt * self.lm * inv_tau_r, 0.0, 1.0 + dt * inv_tau_r, dt * omega_e],
            [0.0, -dt * self.lm * inv_tau_r, -dt * omega_e, 1.0 + dt * inv_tau_r],
        ];
        let rhs = [
            self.i_sa + c1 * v_sa,
            self.i_sb + c1 * v_sb,
            self.psi_ra,
            self.psi_rb,
        ];
        if let Some(x) = solve_4x4(a, rhs) {
            self.i_sa = x[0];
            self.i_sb = x[1];
            self.psi_ra = x[2];
            self.psi_rb = x[3];
        }

        self.torque_e = 1.5 * self.p * kr * (self.psi_ra * self.i_sb - self.psi_rb * self.i_sa);
        let j_eff = (self.j + self.j_ext).max(1e-8);
        let b_eff = self.b + self.b_ext;
        let t_load_eff = self.t_load + self.t_load_ext;
        self.omega_m = (self.omega_m + (dt / j_eff) * (self.torque_e - t_load_eff))
            / (1.0 + (dt / j_eff) * b_eff);
        self.theta_m += self.omega_m * dt;
        self.theta_e = (self.theta_e + self.p * self.omega_m * dt).rem_euclid(TAU);

        let (ia, ib, ic) = inv_park_dq(self.i_sa, self.i_sb, 0.0);
        self.ia = ia;
        self.ib = ib;
        self.ic = ic;
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        self.update_state(solution, Self::effective_dt(dt, stage), time);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.ia", self.id), self.ia as f32))
    }

    fn extra_probes(&self, _solution: &MnaSolution, _dt: f64) -> Vec<(String, f32)> {
        vec![
            (format!("{}.ib", self.id), self.ib as f32),
            (format!("{}.ic", self.id), self.ic as f32),
            (format!("{}.omega_m", self.id), self.omega_m as f32),
            (
                format!("{}.rpm", self.id),
                (self.omega_m * RAD_S_TO_RPM) as f32,
            ),
            (format!("{}.theta_e", self.id), self.theta_e as f32),
            (format!("{}.torque_e", self.id), self.torque_e as f32),
        ]
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![
            self.i_sa,
            self.i_sb,
            self.psi_ra,
            self.psi_rb,
            self.omega_m,
            self.theta_e,
            self.torque_e,
            self.ia,
            self.ib,
            self.ic,
            self.theta_m,
        ]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 10 {
            self.i_sa = state[0];
            self.i_sb = state[1];
            self.psi_ra = state[2];
            self.psi_rb = state[3];
            self.omega_m = state[4];
            self.theta_e = state[5];
            self.torque_e = state[6];
            self.ia = state[7];
            self.ib = state[8];
            self.ic = state[9];
        }
        if state.len() >= 11 {
            self.theta_m = state[10];
        }
    }

    fn shaft_net(&self) -> Option<&str> {
        self.shaft_net.as_deref()
    }

    fn set_external_mechanics(&mut self, j_ext: f64, b_ext: f64, t_load_ext: f64) {
        self.j_ext = j_ext;
        self.b_ext = b_ext;
        self.t_load_ext = t_load_ext;
    }

    fn mechanical_state(&self) -> Option<(f64, f64, f64)> {
        Some((self.omega_m, self.theta_m, self.torque_e))
    }
}

/// 120-degree flat-top trapezoidal Back-EMF shape function in `[-1.0, +1.0]`.
#[inline]
fn trapezoidal_emf(theta: f64) -> f64 {
    let t = theta.rem_euclid(TAU);
    let deg = t * 180.0 / PI;
    if deg < 30.0 {
        deg / 30.0
    } else if deg < 150.0 {
        1.0
    } else if deg < 210.0 {
        1.0 - (deg - 150.0) / 30.0
    } else if deg < 330.0 {
        -1.0
    } else {
        -1.0 + (deg - 330.0) / 30.0
    }
}

/// 3. Three-phase Brushless DC (BLDC) Motor with trapezoidal Back-EMF.
pub struct BldcMotor {
    id: String,
    na: Option<usize>,
    nb: Option<usize>,
    nc: Option<usize>,
    rs: f64,
    ls: f64,
    ke: f64,
    kt: f64,
    p: f64,
    j: f64,
    b: f64,
    t_load: f64,
    ia: f64,
    ib: f64,
    ic: f64,
    omega_m: f64,
    theta_m: f64,
    theta_e: f64,
    torque_e: f64,
    shaft_net: Option<String>,
    j_ext: f64,
    b_ext: f64,
    t_load_ext: f64,
}

#[derive(Debug, Clone)]
pub struct BldcParams {
    pub rs: f64,
    pub ls: f64,
    pub ke: f64,
    pub kt: f64,
    pub p: f64,
    pub j: f64,
    pub b: f64,
    pub t_load: f64,
}

impl BldcMotor {
    pub fn new(
        id: String,
        na: Option<usize>,
        nb: Option<usize>,
        nc: Option<usize>,
        params: BldcParams,
    ) -> Self {
        Self {
            id,
            na,
            nb,
            nc,
            rs: params.rs.max(1e-6),
            ls: params.ls.max(1e-7),
            ke: params.ke.max(0.0),
            kt: params.kt.max(0.0),
            p: params.p.max(1.0),
            j: params.j.max(1e-8),
            b: params.b.max(0.0),
            t_load: params.t_load,
            ia: 0.0,
            ib: 0.0,
            ic: 0.0,
            omega_m: 0.0,
            theta_m: 0.0,
            theta_e: 0.0,
            torque_e: 0.0,
            shaft_net: None,
            j_ext: 0.0,
            b_ext: 0.0,
            t_load_ext: 0.0,
        }
    }

    pub fn with_shaft(mut self, shaft: Option<String>) -> Self {
        self.shaft_net = shaft;
        self
    }

    fn effective_dt(dt: f64, stage: IntegrationStage) -> f64 {
        match stage {
            IntegrationStage::BackwardEuler => dt,
            IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
            IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
        }
    }

    #[inline]
    fn shape_abc(theta_e: f64) -> (f64, f64, f64) {
        (
            trapezoidal_emf(theta_e),
            trapezoidal_emf(theta_e - TWO_THIRDS_PI),
            trapezoidal_emf(theta_e + TWO_THIRDS_PI),
        )
    }
}

impl Component for BldcMotor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let g = 1.0 / (self.rs + self.ls / dt.max(1e-12));
        let (fa, fb, fc) = Self::shape_abc(self.theta_e);
        let emf_scale = self.ke * self.omega_m;
        let scale_hist = (self.ls / dt.max(1e-12)) * g;
        let i_eq = [
            scale_hist * self.ia - g * emf_scale * fa,
            scale_hist * self.ib - g * emf_scale * fb,
            scale_hist * self.ic - g * emf_scale * fc,
        ];
        stamp_star_delta_winding(mna, self.na, self.nb, self.nc, g, i_eq);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        stamp_star_delta_winding(mna, self.na, self.nb, self.nc, 1e-6, [0.0; 3]);
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        if dt <= 0.0 {
            return;
        }
        let (van, vbn, vcn) = phase_voltages_star(solution, self.na, self.nb, self.nc);
        let (fa, fb, fc) = Self::shape_abc(self.theta_e);
        let e_a = self.ke * self.omega_m * fa;
        let e_b = self.ke * self.omega_m * fb;
        let e_c = self.ke * self.omega_m * fc;
        let e_mean = (e_a + e_b + e_c) / 3.0;

        let denom = self.ls + self.rs * dt;
        self.ia = (self.ls * self.ia + dt * (van - (e_a - e_mean))) / denom;
        self.ib = (self.ls * self.ib + dt * (vbn - (e_b - e_mean))) / denom;
        self.ic = (self.ls * self.ic + dt * (vcn - (e_c - e_mean))) / denom;

        self.torque_e = self.kt * (fa * self.ia + fb * self.ib + fc * self.ic);
        let j_eff = (self.j + self.j_ext).max(1e-8);
        let b_eff = self.b + self.b_ext;
        let t_load_eff = self.t_load + self.t_load_ext;
        self.omega_m = (self.omega_m + (dt / j_eff) * (self.torque_e - t_load_eff))
            / (1.0 + (dt / j_eff) * b_eff);
        self.theta_m += self.omega_m * dt;
        self.theta_e = (self.theta_e + self.p * self.omega_m * dt).rem_euclid(TAU);
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        self.update_state(solution, Self::effective_dt(dt, stage), time);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.ia", self.id), self.ia as f32))
    }

    fn extra_probes(&self, _solution: &MnaSolution, _dt: f64) -> Vec<(String, f32)> {
        vec![
            (format!("{}.ib", self.id), self.ib as f32),
            (format!("{}.ic", self.id), self.ic as f32),
            (format!("{}.omega_m", self.id), self.omega_m as f32),
            (
                format!("{}.rpm", self.id),
                (self.omega_m * RAD_S_TO_RPM) as f32,
            ),
            (format!("{}.theta_e", self.id), self.theta_e as f32),
            (format!("{}.torque_e", self.id), self.torque_e as f32),
        ]
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![
            self.ia,
            self.ib,
            self.ic,
            self.omega_m,
            self.theta_e,
            self.torque_e,
            self.theta_m,
        ]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 6 {
            self.ia = state[0];
            self.ib = state[1];
            self.ic = state[2];
            self.omega_m = state[3];
            self.theta_e = state[4];
            self.torque_e = state[5];
        }
        if state.len() >= 7 {
            self.theta_m = state[6];
        }
    }

    fn shaft_net(&self) -> Option<&str> {
        self.shaft_net.as_deref()
    }

    fn set_external_mechanics(&mut self, j_ext: f64, b_ext: f64, t_load_ext: f64) {
        self.j_ext = j_ext;
        self.b_ext = b_ext;
        self.t_load_ext = t_load_ext;
    }

    fn mechanical_state(&self) -> Option<(f64, f64, f64)> {
        Some((self.omega_m, self.theta_m, self.torque_e))
    }
}

/// 4. Linear 2-Winding Transformer (`nodes = [p1, p2, s1, s2]`).
/// - Turns ratio `n = N_p / N_s` (`v_p_core = n * v_s_core`)
/// - Series winding resistances `r_pri`, `r_sec` on hidden internal nodes
/// - Magnetizing inductance `lm` across `(p_int, p2)`
pub struct Transformer {
    id: String,
    np1: Option<usize>,
    np2: Option<usize>,
    ns1: Option<usize>,
    ns2: Option<usize>,
    p_int: usize,
    s_int: usize,
    branch_idx: usize,
    n_ratio: f64,
    lm: f64,
    r_pri: f64,
    r_sec: f64,
    i_mag: f64,
}

impl Transformer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        np1: Option<usize>,
        np2: Option<usize>,
        ns1: Option<usize>,
        ns2: Option<usize>,
        p_int: usize,
        s_int: usize,
        branch_idx: usize,
        n_ratio: f64,
        lm: f64,
        r_pri: f64,
        r_sec: f64,
    ) -> Self {
        Self {
            id,
            np1,
            np2,
            ns1,
            ns2,
            p_int,
            s_int,
            branch_idx,
            n_ratio: n_ratio.max(1e-6),
            lm: lm.max(1e-6),
            r_pri: r_pri.max(1e-6),
            r_sec: r_sec.max(1e-6),
            i_mag: 0.0,
        }
    }
}

impl Component for Transformer {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let p_i = Some(self.p_int);
        let s_i = Some(self.s_int);

        // Winding series resistances
        mna.stamp_conductance(self.np1, p_i, 1.0 / self.r_pri);
        mna.stamp_conductance(self.ns1, s_i, 1.0 / self.r_sec);
        // 1 GOhm isolation reference bleed on secondary prevents singular matrix on floating secondaries
        mna.stamp_conductance(self.ns2, None, 1e-9);

        // Magnetizing inductance on primary core (Backward Euler)
        let g_mag = dt.max(1e-12) / self.lm;
        mna.stamp_conductance(p_i, self.np2, g_mag);
        mna.stamp_current_source(p_i, self.np2, self.i_mag);

        // Ideal transformer constraint: (v(p_int) - v(np2)) - n * (v(s_int) - v(ns2)) = 0
        // with branch current i_t leaving p_int/entering np2, and -n*i_t leaving s_int/entering ns2.
        mna.stamp_transformer(
            p_i,
            self.np2,
            s_i,
            self.ns2,
            self.branch_idx,
            self.n_ratio,
        );
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        let p_i = Some(self.p_int);
        let s_i = Some(self.s_int);
        mna.stamp_conductance(self.np1, p_i, 1.0 / self.r_pri);
        mna.stamp_conductance(self.ns1, s_i, 1.0 / self.r_sec);
        mna.stamp_conductance(self.ns2, None, 1e-9);
        mna.stamp_conductance(p_i, self.np2, 1e-9);
        mna.stamp_current_source(p_i, self.np2, self.i_mag);
        mna.stamp_transformer(
            p_i,
            self.np2,
            s_i,
            self.ns2,
            self.branch_idx,
            self.n_ratio,
        );
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        if dt <= 0.0 {
            return;
        }
        let vp_core =
            solution.node_voltage(Some(self.p_int)) - solution.node_voltage(self.np2);
        self.i_mag += (dt / self.lm) * vp_core;
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        let eff_dt = match stage {
            IntegrationStage::BackwardEuler => dt,
            IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
            IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
        };
        self.update_state(solution, eff_dt, time);
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        let ip = (solution.node_voltage(self.np1) - solution.node_voltage(Some(self.p_int)))
            / self.r_pri;
        Some((format!("{}.ip", self.id), ip as f32))
    }

    fn extra_probes(&self, solution: &MnaSolution, _dt: f64) -> Vec<(String, f32)> {
        let is = (solution.node_voltage(Some(self.s_int)) - solution.node_voltage(self.ns1))
            / self.r_sec;
        vec![
            (format!("{}.is", self.id), is as f32),
            (format!("{}.i_mag", self.id), self.i_mag as f32),
        ]
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.i_mag]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if let Some(&v) = state.first() {
            self.i_mag = v;
        }
    }
}

/// 5. Permanent-Magnet / Separately-Excited Brushed DC Motor (`DCMotor`, `V1.3.0`).
/// - Electrical: `v_a = R_a * i_a + L_a * di_a/dt + K_e * omega_m`
/// - Mechanical: `T_e = K_t * i_a`, `(J + J_ext) * d(omega_m)/dt = T_e - (T_load + T_load_ext) - (B + B_ext) * omega_m`
/// - Pins: `[pos, neg]` or `[pos, neg, shaft]` (optional 3rd mechanical shaft pin).
#[derive(Debug, Clone)]
pub struct DcMotorParams {
    pub ra: f64,
    pub la: f64,
    pub ke: f64,
    pub kt: f64,
    pub j: f64,
    pub b: f64,
    pub t_load: f64,
}

pub struct DcMotor {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    ra: f64,
    la: f64,
    ke: f64,
    kt: f64,
    j: f64,
    b: f64,
    t_load: f64,
    i_a: f64,
    omega_m: f64,
    theta_m: f64,
    torque_e: f64,
    shaft_net: Option<String>,
    j_ext: f64,
    b_ext: f64,
    t_load_ext: f64,
}

impl DcMotor {
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        params: DcMotorParams,
    ) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            ra: params.ra.max(1e-6),
            la: params.la.max(1e-7),
            ke: params.ke.max(0.0),
            kt: params.kt.max(0.0),
            j: params.j.max(1e-8),
            b: params.b.max(0.0),
            t_load: params.t_load,
            i_a: 0.0,
            omega_m: 0.0,
            theta_m: 0.0,
            torque_e: 0.0,
            shaft_net: None,
            j_ext: 0.0,
            b_ext: 0.0,
            t_load_ext: 0.0,
        }
    }

    pub fn with_shaft(mut self, shaft: Option<String>) -> Self {
        self.shaft_net = shaft;
        self
    }

    #[inline]
    fn effective_dt(dt: f64, stage: IntegrationStage) -> f64 {
        match stage {
            IntegrationStage::BackwardEuler => dt,
            IntegrationStage::TrBdf2Stage1 => TR_BDF2_GAMMA * dt,
            IntegrationStage::TrBdf2Stage2 => (1.0 - TR_BDF2_GAMMA) * dt,
        }
    }
}

impl Component for DcMotor {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, dt: f64, _time: f64) {
        let dt_safe = dt.max(1e-12);
        let l_over_dt = self.la / dt_safe;
        let g_eq = 1.0 / (self.ra + l_over_dt);
        let i_norton = g_eq * (l_over_dt * self.i_a - self.ke * self.omega_m);
        mna.stamp_conductance(self.n_pos, self.n_neg, g_eq);
        mna.stamp_current_source(self.n_pos, self.n_neg, i_norton);
    }

    fn stamp_stage(&self, mna: &mut MnaSystem, dt: f64, time: f64, stage: IntegrationStage) {
        self.stamp(mna, Self::effective_dt(dt, stage), time);
    }

    fn stamp_ic(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_conductance(self.n_pos, self.n_neg, 1e-6);
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        if dt <= 0.0 {
            return;
        }
        let v_a = solution.node_voltage(self.n_pos) - solution.node_voltage(self.n_neg);
        let l_over_dt = self.la / dt;
        self.i_a = (v_a - self.ke * self.omega_m + l_over_dt * self.i_a) / (self.ra + l_over_dt);
        self.torque_e = self.kt * self.i_a;
        let j_eff = (self.j + self.j_ext).max(1e-8);
        let b_eff = self.b + self.b_ext;
        let t_load_eff = self.t_load + self.t_load_ext;
        self.omega_m = (self.omega_m + (dt / j_eff) * (self.torque_e - t_load_eff))
            / (1.0 + (dt / j_eff) * b_eff);
        self.theta_m += self.omega_m * dt;
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: IntegrationStage,
    ) {
        self.update_state(solution, Self::effective_dt(dt, stage), time);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.i_a as f32))
    }

    fn extra_probes(&self, _solution: &MnaSolution, _dt: f64) -> Vec<(String, f32)> {
        let rpm = (self.omega_m * RAD_S_TO_RPM) as f32;
        vec![
            (format!("{}.speed_rpm", self.id), rpm),
            (format!("{}.rpm", self.id), rpm),
            (format!("{}.omega", self.id), self.omega_m as f32),
            (format!("{}.omega_m", self.id), self.omega_m as f32),
            (format!("{}.torque_nm", self.id), self.torque_e as f32),
            (format!("{}.torque_e", self.id), self.torque_e as f32),
            (format!("{}.theta_m", self.id), self.theta_m as f32),
        ]
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.i_a, self.omega_m, self.theta_m, self.torque_e]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 4 {
            self.i_a = state[0];
            self.omega_m = state[1];
            self.theta_m = state[2];
            self.torque_e = state[3];
        }
    }

    fn shaft_net(&self) -> Option<&str> {
        self.shaft_net.as_deref()
    }

    fn set_external_mechanics(&mut self, j_ext: f64, b_ext: f64, t_load_ext: f64) {
        self.j_ext = j_ext;
        self.b_ext = b_ext;
        self.t_load_ext = t_load_ext;
    }

    fn mechanical_state(&self) -> Option<(f64, f64, f64)> {
        Some((self.omega_m, self.theta_m, self.torque_e))
    }
}
