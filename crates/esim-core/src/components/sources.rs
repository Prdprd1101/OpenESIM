use crate::components::Component;
use crate::solver::mna::{MnaSolution, MnaSystem};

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
        let eps = 1e-12 * period;
        let t_mod = (time + self.phase_sec + eps).rem_euclid(period);
        t_mod < self.duty * period
    }

    pub fn next_event_time(&self, current_time: f64) -> Option<f64> {
        if self.duty <= 0.0 || self.duty >= 1.0 || self.freq <= 0.0 {
            return None;
        }
        let period = 1.0 / self.freq;
        let eps = 1e-12 * period;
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
