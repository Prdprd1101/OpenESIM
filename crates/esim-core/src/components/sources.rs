use crate::components::Component;
use crate::solver::mna::{MnaSolution, MnaSystem};
use std::f64::consts::PI;

/// Independent DC Voltage Source using an MNA branch current row/column.
pub struct DcSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    voltage: f64,
    branch_idx: usize,
}

impl DcSource {
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        voltage: f64,
        branch_idx: usize,
    ) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            voltage,
            branch_idx,
        }
    }
}

impl Component for DcSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_voltage_source(self.n_pos, self.n_neg, self.branch_idx, self.voltage);
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        // Report current delivered out of the positive terminal
        Some((
            format!("{}.i", self.id),
            (-solution.branch_current(self.branch_idx)) as f32,
        ))
    }
}

/// Ideal 0 V Ammeter (`CurrentProbe`) using 1 MNA voltage-source branch.
/// Measures exact current flowing from `n_pos` (`nodes[0]`) to `n_neg` (`nodes[1]`)
/// without collapsing or renaming adjacent circuit nodes.
pub struct Ammeter {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    branch_idx: usize,
}

impl Ammeter {
    pub fn new(id: String, n_pos: Option<usize>, n_neg: Option<usize>, branch_idx: usize) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            branch_idx,
        }
    }
}

impl Component for Ammeter {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_voltage_source(self.n_pos, self.n_neg, self.branch_idx, 0.0);
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        // Branch current leaves `n_pos` and enters `n_neg` (+ -> -)
        Some((
            format!("{}.i", self.id),
            solution.branch_current(self.branch_idx) as f32,
        ))
    }
}

/// Independent Pulse / Square-Wave Voltage Source (`PulseVoltageSource`).
/// Switches between `v_low` and `v_high` with exact rising/falling edges queued in `EventQueue`.
pub struct PulseVoltageSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    v_low: f64,
    v_high: f64,
    gate: PwmGate,
    branch_idx: usize,
}

impl PulseVoltageSource {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        v_low: f64,
        v_high: f64,
        freq: f64,
        duty: f64,
        phase_sec: f64,
        branch_idx: usize,
    ) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            v_low,
            v_high,
            gate: PwmGate::new(freq, duty, phase_sec),
            branch_idx,
        }
    }
}

impl Component for PulseVoltageSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn state_bit(&self, time: f64) -> Option<bool> {
        Some(self.gate.is_high(time))
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, time: f64) {
        let v = if self.gate.is_high(time) {
            self.v_high
        } else {
            self.v_low
        };
        mna.stamp_voltage_source(self.n_pos, self.n_neg, self.branch_idx, v);
    }

    fn next_event_time(&self, current_time: f64) -> Option<f64> {
        self.gate.next_event_time(current_time)
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((
            format!("{}.i", self.id),
            (-solution.branch_current(self.branch_idx)) as f32,
        ))
    }
}

/// Independent Sinusoidal AC Voltage Source (`ACSource` / `ACVoltageSource`).
/// Outputs `offset + v_amp * sin(2*pi*freq*t + phase_rad)` using 1 MNA branch.
pub struct AcSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    v_amp: f64,
    freq: f64,
    phase_rad: f64,
    offset: f64,
    branch_idx: usize,
}

impl AcSource {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        v_amp: f64,
        freq: f64,
        phase_deg: f64,
        offset: f64,
        branch_idx: usize,
    ) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            v_amp,
            freq,
            phase_rad: phase_deg.to_radians(),
            offset,
            branch_idx,
        }
    }
}

impl Component for AcSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, time: f64) {
        let v = self.offset + self.v_amp * (2.0 * PI * self.freq * time + self.phase_rad).sin();
        mna.stamp_voltage_source(self.n_pos, self.n_neg, self.branch_idx, v);
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((
            format!("{}.i", self.id),
            (-solution.branch_current(self.branch_idx)) as f32,
        ))
    }
}

/// Sawtooth / Triangle Voltage Source (`SawtoothVoltageSource`).
/// Supports `duty` (ramp rise fraction in `(0, 1]`) and `mode`: `"full"` (`[-v_amp, +v_amp]`) or `"half"` (`[0, +v_amp]`).
pub struct SawtoothVoltageSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    v_amp: f64,
    freq: f64,
    duty: f64,
    offset: f64,
    half_mode: bool,
    branch_idx: usize,
}

impl SawtoothVoltageSource {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        v_amp: f64,
        freq: f64,
        duty: f64,
        offset: f64,
        half_mode: bool,
        branch_idx: usize,
    ) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            v_amp,
            freq,
            duty: duty.clamp(1e-3, 1.0),
            offset,
            half_mode,
            branch_idx,
        }
    }

    fn eval_voltage(&self, time: f64) -> f64 {
        if self.freq <= 0.0 {
            return self.offset;
        }
        let period = 1.0 / self.freq;
        let eps = (1e-12 * period).max(1e-11 * time.abs());
        let u = (time + eps).rem_euclid(period) / period; // [0, 1)
        let norm = if self.duty >= 1.0 - 1e-9 {
            u
        } else if u < self.duty {
            u / self.duty
        } else {
            1.0 - (u - self.duty) / (1.0 - self.duty)
        };
        if self.half_mode {
            self.offset + self.v_amp * norm
        } else {
            self.offset + self.v_amp * (2.0 * norm - 1.0)
        }
    }
}

impl Component for SawtoothVoltageSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, time: f64) {
        let v = self.eval_voltage(time);
        mna.stamp_voltage_source(self.n_pos, self.n_neg, self.branch_idx, v);
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((
            format!("{}.i", self.id),
            (-solution.branch_current(self.branch_idx)) as f32,
        ))
    }
}

/// Multi-Step Piecewise-Constant Voltage Source (`MultiStepVoltageSource`).
/// Parses `"t0:v0, t1:v1, ..."` sorted by time and queues exact step edges in `EventQueue`.
pub struct MultiStepVoltageSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    steps: Vec<(f64, f64)>,
    branch_idx: usize,
}

impl MultiStepVoltageSource {
    pub fn parse_steps(spec: &str) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for pair in spec.split(',') {
            let trimmed = pair.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((t_str, v_str)) = trimmed.split_once(':') {
                if let (Ok(t), Ok(v)) = (
                    crate::schema::parse_engineering_value(t_str),
                    crate::schema::parse_engineering_value(v_str),
                ) {
                    if t.is_finite() && v.is_finite() {
                        out.push((t, v));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        if out.is_empty() {
            out.push((0.0, 0.0));
        }
        out
    }

    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        steps_spec: &str,
        branch_idx: usize,
    ) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            steps: Self::parse_steps(steps_spec),
            branch_idx,
        }
    }

    fn voltage_at(&self, time: f64) -> f64 {
        let eps = 1e-12_f64.max(1e-11 * time.abs());
        let mut val = self.steps.first().map(|s| s.1).unwrap_or(0.0);
        for &(t_s, v_s) in &self.steps {
            if time + eps >= t_s {
                val = v_s;
            } else {
                break;
            }
        }
        val
    }
}

impl Component for MultiStepVoltageSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, time: f64) {
        mna.stamp_voltage_source(self.n_pos, self.n_neg, self.branch_idx, self.voltage_at(time));
    }

    fn next_event_time(&self, current_time: f64) -> Option<f64> {
        let eps = 1e-12_f64.max(1e-11 * current_time.abs());
        self.steps
            .iter()
            .map(|s| s.0)
            .find(|&t_s| t_s > current_time + eps)
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((
            format!("{}.i", self.id),
            (-solution.branch_current(self.branch_idx)) as f32,
        ))
    }
}

/// Deterministic Gaussian-like noise sample from `(seed, time)` (zero external RNG deps, WASM-safe).
#[inline]
fn deterministic_gaussian(seed: u64, time: f64) -> f64 {
    let t_quant = (time * 1e9).round() as i64 as u64;
    let mut x = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(t_quant.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    // Box-Muller / Irwin-Hall 6-sample sum -> zero mean, unit variance
    let mut sum = 0.0_f64;
    for _ in 0..6 {
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        let u = (x >> 11) as f64 / ((1u64 << 53) as f64); // [0, 1)
        sum += u;
    }
    // Mean of 6 U(0,1) is 3.0, variance is 6/12 = 0.5 -> divide by sqrt(0.5) = sqrt(2)
    (sum - 3.0) * std::f64::consts::SQRT_2
}

/// Voltage Noise Source (`VoltageNoiseSource`): zero-mean white Gaussian noise with RMS `v_rms`.
pub struct VoltageNoiseSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    v_rms: f64,
    seed: u64,
    branch_idx: usize,
}

impl VoltageNoiseSource {
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        v_rms: f64,
        seed: u64,
        branch_idx: usize,
    ) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            v_rms: v_rms.max(0.0),
            seed,
            branch_idx,
        }
    }
}

impl Component for VoltageNoiseSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, time: f64) {
        let v = self.v_rms * deterministic_gaussian(self.seed, time);
        mna.stamp_voltage_source(self.n_pos, self.n_neg, self.branch_idx, v);
    }

    fn current_probe(&self, solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((
            format!("{}.i", self.id),
            (-solution.branch_current(self.branch_idx)) as f32,
        ))
    }
}

/// Current Noise Source (`CurrentNoiseSource`): zero-mean white Gaussian current noise with RMS `i_rms`.
pub struct CurrentNoiseSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    i_rms: f64,
    seed: u64,
    last_i: f64,
}

impl CurrentNoiseSource {
    pub fn new(id: String, n_pos: Option<usize>, n_neg: Option<usize>, i_rms: f64, seed: u64) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            i_rms: i_rms.max(0.0),
            seed,
            last_i: 0.0,
        }
    }
}

impl Component for CurrentNoiseSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, time: f64) {
        let i = self.i_rms * deterministic_gaussian(self.seed, time);
        mna.stamp_current_source(self.n_neg, self.n_pos, i);
    }

    fn update_state(&mut self, _solution: &MnaSolution, _dt: f64, time: f64) {
        self.last_i = self.i_rms * deterministic_gaussian(self.seed, time);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.last_i as f32))
    }
}

/// Independent DC Current Source (`DCCurrentSource`): delivers `i_dc` from `n_neg` to `n_pos`.
pub struct DcCurrentSource {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    i_dc: f64,
}

impl DcCurrentSource {
    pub fn new(id: String, n_pos: Option<usize>, n_neg: Option<usize>, i_dc: f64) -> Self {
        Self {
            id,
            n_pos,
            n_neg,
            i_dc,
        }
    }
}

impl Component for DcCurrentSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        mna.stamp_current_source(self.n_neg, self.n_pos, self.i_dc);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.i_dc as f32))
    }
}

/// Battery (`V1.3.0`): Thevenin voltage source `V_oc(SOC)` in series with `r_int`,
/// integrating discharge current into `SOC` (`0..100%`).
/// Optional 3rd pin `soc_out` drives a 1-ohm reference output voltage equal to `SOC` (`0..100 V`)
/// so a `VoltageProbe` can plot SOC directly in SIMVIEW.
pub struct Battery {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    n_soc: Option<usize>,
    v_oc_nom: f64,
    r_int: f64,
    capacity_ah: f64,
    soc_init: f64,
    soc: f64,
    last_i_out: f64,
}

impl Battery {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        n_soc: Option<usize>,
        v_oc: f64,
        r_int: f64,
        capacity_ah: f64,
        soc_init: f64,
    ) -> Self {
        let soc0 = soc_init.clamp(0.0, 100.0);
        Self {
            id,
            n_pos,
            n_neg,
            n_soc,
            v_oc_nom: v_oc,
            r_int: r_int.max(1e-6),
            capacity_ah: capacity_ah.max(1e-6),
            soc_init: soc0,
            soc: soc0,
            last_i_out: 0.0,
        }
    }

    #[inline]
    fn v_oc_effective(&self) -> f64 {
        // Exact v_oc_nom at soc_init, with gentle linear open-circuit slope (5% over 100% SOC)
        let delta_soc = (self.soc - self.soc_init) / 100.0;
        (self.v_oc_nom * (1.0 + 0.05 * delta_soc)).max(0.0)
    }

    #[inline]
    fn effective_dt(dt: f64, stage: crate::components::IntegrationStage) -> f64 {
        match stage {
            crate::components::IntegrationStage::BackwardEuler => dt,
            crate::components::IntegrationStage::TrBdf2Stage1 => {
                crate::components::TR_BDF2_GAMMA * dt
            }
            crate::components::IntegrationStage::TrBdf2Stage2 => {
                (1.0 - crate::components::TR_BDF2_GAMMA) * dt
            }
        }
    }
}

impl Component for Battery {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        let g = 1.0 / self.r_int;
        let v_oc = self.v_oc_effective();
        mna.stamp_conductance(self.n_pos, self.n_neg, g);
        mna.stamp_current_source(self.n_neg, self.n_pos, v_oc * g);
        if let Some(ns) = self.n_soc {
            mna.stamp_conductance(Some(ns), None, 1.0);
            mna.stamp_current_source(None, Some(ns), self.soc);
        }
    }

    fn update_state(&mut self, solution: &MnaSolution, dt: f64, _time: f64) {
        let v_term = solution.node_voltage(self.n_pos) - solution.node_voltage(self.n_neg);
        let i_out = (self.v_oc_effective() - v_term) / self.r_int;
        self.last_i_out = i_out;
        if dt > 0.0 {
            let d_soc = (i_out * dt) / (3600.0 * self.capacity_ah) * 100.0;
            self.soc = (self.soc - d_soc).clamp(0.0, 100.0);
        }
    }

    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        stage: crate::components::IntegrationStage,
    ) {
        self.update_state(solution, Self::effective_dt(dt, stage), time);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.last_i_out as f32))
    }

    fn extra_probes(&self, _solution: &MnaSolution, _dt: f64) -> Vec<(String, f32)> {
        vec![(format!("{}.soc", self.id), self.soc as f32)]
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.soc, self.last_i_out]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 2 {
            self.soc = state[0];
            self.last_i_out = state[1];
        }
    }
}

/// Photovoltaic Solar Panel (`PVPanel`, `V1.3.0`):
/// Smooth analytical single-diode I-V curve fitted exactly through `(0, I_sc)`, `(V_mp, I_mp)`, `(V_oc, 0)`
/// with irradiance (`W/m^2`) and cell temperature (`degC`) scaling. Solved via Newton-Raphson companion model.
pub struct PvPanel {
    id: String,
    n_pos: Option<usize>,
    n_neg: Option<usize>,
    v_oc_eff: f64,
    i_sc_eff: f64,
    v_t: f64,
    i_0: f64,
    v_op: f64,
    last_i_out: f64,
}

impl PvPanel {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        n_pos: Option<usize>,
        n_neg: Option<usize>,
        v_oc: f64,
        i_sc: f64,
        v_mp: f64,
        i_mp: f64,
        irradiance: f64,
        temp_c: f64,
    ) -> Self {
        let g_ratio = (irradiance / 1000.0).max(0.0);
        let dt_c = temp_c - 25.0;
        let i_sc_eff = (i_sc * g_ratio * (1.0 + 0.0005 * dt_c)).max(0.0);
        let v_oc_eff = if g_ratio > 1e-4 {
            (v_oc * (1.0 - 0.003 * dt_c) * (1.0 + 0.04 * g_ratio.max(0.01).ln())).max(0.1)
        } else {
            0.1
        };
        let v_mp_ratio = (v_mp / v_oc.max(1e-3)).clamp(0.5, 0.95);
        let i_mp_ratio = (i_mp / i_sc.max(1e-6)).clamp(0.5, 0.98);
        let v_mp_eff = v_oc_eff * v_mp_ratio;
        let denom = (1.0 - i_mp_ratio).max(1e-4).ln(); // negative
        let v_t = ((v_mp_eff - v_oc_eff) / denom).max(0.05);
        let exp_voc = (v_oc_eff / v_t).min(40.0).exp();
        let i_0 = if exp_voc > 1.0 + 1e-9 {
            i_sc_eff / (exp_voc - 1.0)
        } else {
            0.0
        };
        Self {
            id,
            n_pos,
            n_neg,
            v_oc_eff,
            i_sc_eff,
            v_t,
            i_0,
            v_op: v_mp_eff,
            last_i_out: 0.0,
        }
    }

    #[inline]
    fn g_fixed(&self) -> f64 {
        // Choose g_fixed >= max_{v in [0, Voc]} |dI/dv| = I_sc / V_t so that the fixed-conductance
        // Picard iteration is a guaranteed monotone contraction mapping for ALL loads R_L in [0, inf]
        // AND keeps the MNA conductance matrix constant for 100% LU-cache compatibility!
        if self.i_sc_eff <= 1e-9 {
            1e-5
        } else {
            (self.i_sc_eff / self.v_t).max(1e-4)
        }
    }

    #[inline]
    fn eval_i(&self, v: f64) -> f64 {
        if self.i_sc_eff <= 1e-9 {
            return 0.0;
        }
        let v_clamped = v.clamp(-1.0, self.v_oc_eff + 0.5 * self.v_t);
        let exp_arg = (v_clamped / self.v_t).min(45.0);
        let e = exp_arg.exp();
        self.i_sc_eff - self.i_0 * (e - 1.0)
    }
}

impl Component for PvPanel {
    fn id(&self) -> &str {
        &self.id
    }

    fn stamp(&self, mna: &mut MnaSystem, _dt: f64, _time: f64) {
        let g_eq = self.g_fixed();
        let i_op = self.eval_i(self.v_op);
        let i_norton = i_op + g_eq * self.v_op;
        mna.stamp_conductance(self.n_pos, self.n_neg, g_eq);
        mna.stamp_current_source(self.n_neg, self.n_pos, i_norton);
    }

    fn check_nonlinear_state(&mut self, solution: &MnaSolution) -> bool {
        let v_meas = (solution.node_voltage(self.n_pos) - solution.node_voltage(self.n_neg))
            .clamp(-1.0, self.v_oc_eff + 0.5 * self.v_t);
        let err = (v_meas - self.v_op).abs();
        if err > 5e-3 {
            self.v_op = v_meas;
            true
        } else {
            false
        }
    }

    fn update_state(&mut self, solution: &MnaSolution, _dt: f64, _time: f64) {
        let v_meas = solution.node_voltage(self.n_pos) - solution.node_voltage(self.n_neg);
        self.v_op = v_meas.clamp(-1.0, self.v_oc_eff + 0.5 * self.v_t);
        self.last_i_out = self.eval_i(self.v_op);
    }

    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        Some((format!("{}.i", self.id), self.last_i_out as f32))
    }

    fn snapshot_state(&self) -> Vec<f64> {
        vec![self.v_op, self.last_i_out]
    }

    fn restore_state(&mut self, state: &[f64]) {
        if state.len() >= 2 {
            self.v_op = state[0];
            self.last_i_out = state[1];
        }
    }
}

/// Open-loop PWM Gate signal generator for driving `IdealSwitch` in Phase 1.
#[derive(Debug, Clone)]
pub struct PwmGate {
    pub freq: f64,
    pub duty: f64,
    pub phase_sec: f64,
}

impl PwmGate {
    pub fn new(freq: f64, duty: f64, phase_sec: f64) -> Self {
        Self {
            freq,
            duty: duty.clamp(0.0, 1.0),
            phase_sec,
        }
    }

    pub fn is_high(&self, time: f64) -> bool {
        if self.duty <= 0.0 {
            return false;
        }
        if self.duty >= 1.0 {
            return true;
        }
        if self.freq <= 0.0 {
            return false;
        }
        let period = 1.0 / self.freq;
        let eps = (1e-12 * period).max(1e-11 * (time.abs() + self.phase_sec.abs()));
        let t_mod = (time + self.phase_sec + eps).rem_euclid(period);
        t_mod < self.duty * period
    }

    pub fn next_event_time(&self, current_time: f64) -> Option<f64> {
        if self.duty <= 0.0 || self.duty >= 1.0 || self.freq <= 0.0 {
            return None;
        }
        let period = 1.0 / self.freq;
        let eps = (1e-12 * period).max(1e-11 * (current_time.abs() + self.phase_sec.abs()));
        let shifted = current_time + self.phase_sec;
        let cycle = ((shifted + eps) / period).floor();
        let t_in_cycle = shifted - cycle * period;
        let t_fall = self.duty * period;
        if t_in_cycle + eps < t_fall {
            Some(cycle * period + t_fall - self.phase_sec)
        } else {
            Some((cycle + 1.0) * period - self.phase_sec)
        }
    }
}
