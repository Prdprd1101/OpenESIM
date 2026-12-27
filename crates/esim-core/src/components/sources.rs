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
