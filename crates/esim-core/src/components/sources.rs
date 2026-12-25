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
