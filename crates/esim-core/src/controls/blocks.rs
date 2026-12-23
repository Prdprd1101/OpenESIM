use crate::controls::{strip_signal_sign, ControlBlock};
use crate::schema::ControlBlockDef;
use std::collections::HashMap;
use std::f64::consts::PI;

/// 1. Constant block: outputs a fixed scalar `value`.
pub struct ConstantBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    value: f64,
}

impl ConstantBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let value = def.param_f64(&["value", "Value", "v", "V"]).unwrap_or(0.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            value,
        }
    }
}

impl ControlBlock for ConstantBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn evaluate(&mut self, _signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        self.value
    }
}

/// 2. Sum block: sums inputs with optional leading `-` prefix or `signs` param (e.g. `"+-"`).
pub struct SumBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    signs: Vec<f64>,
}

impl SumBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let signs_str = def.param_str(&["signs", "Signs"]).unwrap_or("");
        let sign_chars: Vec<char> = signs_str.chars().collect();
        let mut signs = Vec::with_capacity(def.inputs.len());
        for (i, raw) in def.inputs.iter().enumerate() {
            let (prefix_sign, _) = strip_signal_sign(raw);
            let param_sign = match sign_chars.get(i) {
                Some('-') => -1.0,
                _ => 1.0,
            };
            signs.push(prefix_sign * param_sign);
        }
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            signs,
        }
    }
}

impl ControlBlock for SumBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let mut acc = 0.0;
        for (raw, &sign) in self.inputs.iter().zip(self.signs.iter()) {
            let (_, name) = strip_signal_sign(raw);
            let v = signals.get(name).copied().unwrap_or(0.0);
            acc += sign * v;
        }
        acc
    }
}

/// 3. Gain block: multiplies `in[0]` by scalar `k`.
pub struct GainBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    k: f64,
}

impl GainBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let k = def.param_f64(&["k", "K", "gain", "Gain"]).unwrap_or(1.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            k,
        }
    }
}

impl ControlBlock for GainBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let x = self
            .inputs
            .first()
            .map(|raw| {
                let (s, name) = strip_signal_sign(raw);
                s * signals.get(name).copied().unwrap_or(0.0)
            })
            .unwrap_or(0.0);
        self.k * x
    }
}

/// Integrator block: `y += ki * x * dt` with `min`/`max` anti-windup clamp.
///
/// Acts as a stateful delay element that breaks algebraic loops.
pub struct IntegratorBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    ki: f64,
    init: f64,
    min: f64,
    max: f64,
    state: f64,
}

impl IntegratorBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let ki = def
            .param_f64(&["ki", "Ki", "gain", "Gain"])
            .or_else(|| {
                def.param_f64(&["ti", "Ti"])
                    .filter(|&ti| ti > 0.0)
                    .map(|ti| 1.0 / ti)
            })
            .unwrap_or(1.0);
        let init = def.param_f64(&["init", "y0"]).unwrap_or(0.0);
        let min = def.param_f64(&["min", "Min"]).unwrap_or(f64::NEG_INFINITY);
        let max = def.param_f64(&["max", "Max"]).unwrap_or(f64::INFINITY);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            ki,
            init,
            min,
            max,
            state: init.clamp(min, max),
        }
    }
}

impl ControlBlock for IntegratorBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn is_stateful_delay(&self) -> bool {
        true
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, _time: f64) -> f64 {
        let x = self
            .inputs
            .first()
            .map(|raw| {
                let (s, name) = strip_signal_sign(raw);
                s * signals.get(name).copied().unwrap_or(0.0)
            })
            .unwrap_or(0.0);
        self.state = (self.state + self.ki * x * dt).clamp(self.min, self.max);
        self.state
    }
    fn reset(&mut self) {
        self.state = self.init.clamp(self.min, self.max);
    }
}

/// 5. PI Controller block: `u = clamp(kp * e + integral, min, max)` with conditional anti-windup.
pub struct PiBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    kp: f64,
    ki: f64,
    min: f64,
    max: f64,
    integral: f64,
}

impl PiBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let kp = def.param_f64(&["kp", "Kp"]).unwrap_or(1.0);
        let ki = def
            .param_f64(&["ki", "Ki"])
            .or_else(|| {
                def.param_f64(&["ti", "Ti"])
                    .filter(|&ti| ti > 0.0)
                    .map(|ti| kp / ti)
            })
            .unwrap_or(0.0);
        let min = def.param_f64(&["min", "Min"]).unwrap_or(f64::NEG_INFINITY);
        let max = def.param_f64(&["max", "Max"]).unwrap_or(f64::INFINITY);
        let init = def.param_f64(&["init", "u0"]).unwrap_or(0.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            kp,
            ki,
            min,
            max,
            integral: init.clamp(min, max),
        }
    }
}

impl ControlBlock for PiBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn is_stateful_delay(&self) -> bool {
        self.kp == 0.0
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, _time: f64) -> f64 {
        let err = self
            .inputs
            .first()
            .map(|raw| {
                let (s, name) = strip_signal_sign(raw);
                s * signals.get(name).copied().unwrap_or(0.0)
            })
            .unwrap_or(0.0);

        let p_term = self.kp * err;
        let candidate_i = self.integral + self.ki * err * dt;
        let raw_out = p_term + candidate_i;

        // Conditional anti-windup: only commit integrator update if not driving further into saturation
        if raw_out > self.max {
            if err < 0.0 {
                self.integral = candidate_i.clamp(self.min, self.max);
            }
            self.max
        } else if raw_out < self.min {
            if err > 0.0 {
                self.integral = candidate_i.clamp(self.min, self.max);
            }
            self.min
        } else {
            self.integral = candidate_i;
            raw_out
        }
    }
    fn reset(&mut self) {
        self.integral = 0.0;
    }
}

/// 6. Comparator block: outputs `v_high` when `in[0] >= in[1]`, else `v_low`.
pub struct ComparatorBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    v_high: f64,
    v_low: f64,
}

impl ComparatorBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let v_high = def.param_f64(&["v_high", "Vhigh", "high"]).unwrap_or(1.0);
        let v_low = def.param_f64(&["v_low", "Vlow", "low"]).unwrap_or(0.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            v_high,
            v_low,
        }
    }
}

impl ControlBlock for ComparatorBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let a = self
            .inputs
            .first()
            .map(|r| {
                let (s, n) = strip_signal_sign(r);
                s * signals.get(n).copied().unwrap_or(0.0)
            })
            .unwrap_or(0.0);
        let b = self
            .inputs
            .get(1)
            .map(|r| {
                let (s, n) = strip_signal_sign(r);
                s * signals.get(n).copied().unwrap_or(0.0)
            })
            .unwrap_or(0.0);
        if a >= b {
            self.v_high
        } else {
            self.v_low
        }
    }
}

/// PWM / Carrier block: compares modulation input `in[0]` against a triangle/sawtooth carrier
/// of frequency `freq` (range `[carrier_min, carrier_max]`, default `[0.0, 1.0]`).
pub struct PwmBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    freq: f64,
    phase_rad: f64,
    carrier_min: f64,
    carrier_max: f64,
    sawtooth: bool,
    invert: bool,
}

impl PwmBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let freq = def.param_f64(&["freq", "Freq", "f_sw"]).unwrap_or(20_000.0);
        let phase_deg = def.param_f64(&["phase_deg", "phase", "Phase"]).unwrap_or(0.0);
        let carrier_min = def
            .param_f64(&["carrier_min", "min", "v_min"])
            .unwrap_or(0.0);
        let carrier_max = def
            .param_f64(&["carrier_max", "max", "v_max"])
            .unwrap_or(1.0);
        let sawtooth = def
            .param_str(&["mode", "carrier", "waveform"])
            .map(|s| s.eq_ignore_ascii_case("sawtooth"))
            .unwrap_or(false);
        let invert = def
            .param_f64(&["invert", "complementary"])
            .map(|v| v > 0.5)
            .unwrap_or(false);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            freq,
            phase_rad: phase_deg.to_radians(),
            carrier_min,
            carrier_max,
            sawtooth,
            invert,
        }
    }

    fn carrier_value(&self, time: f64) -> f64 {
        if self.freq <= 0.0 {
            return self.carrier_min;
        }
        let period = 1.0 / self.freq;
        let phase_sec = (self.phase_rad / (2.0 * PI)) * period;
        let eps = 1e-12 * period;
        let u = (time + phase_sec + eps).rem_euclid(period) / period; // [0, 1)
        let norm = if self.sawtooth {
            u
        } else if u < 0.5 {
            2.0 * u
        } else {
            2.0 * (1.0 - u)
        };
        self.carrier_min + norm * (self.carrier_max - self.carrier_min)
    }

    fn read_mod_input(&self, signals: &HashMap<String, f64>) -> f64 {
        self.inputs
            .first()
            .map(|r| {
                let (s, n) = strip_signal_sign(r);
                s * signals.get(n).copied().unwrap_or(0.0)
            })
            .unwrap_or(0.0)
    }
}

impl ControlBlock for PwmBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, time: f64) -> f64 {
        let mod_val = self.read_mod_input(signals);
        let carrier = self.carrier_value(time);
        let high = if self.invert {
            mod_val < carrier
        } else {
            mod_val >= carrier
        };
        if high { 1.0 } else { 0.0 }
    }

    /// Zero-Crossing / Switch Interpolation: finds the exact intersection of `mod_val`
    /// with the triangle or sawtooth carrier inside `(current_time, current_time + dt_max]`.
    fn next_event_time(
        &self,
        current_time: f64,
        dt_max: f64,
        signals: &HashMap<String, f64>,
    ) -> Option<f64> {
        if self.freq <= 0.0 || dt_max <= 0.0 {
            return None;
        }
        let span = self.carrier_max - self.carrier_min;
        if span.abs() <= 1e-15 {
            return None;
        }
        let mod_val = self.read_mod_input(signals);
        let norm_mod = (mod_val - self.carrier_min) / span;
        if norm_mod <= 0.0 || norm_mod >= 1.0 {
            return None;
        }

        let period = 1.0 / self.freq;
        let phase_sec = (self.phase_rad / (2.0 * PI)) * period;
        let min_dt = (dt_max * 1e-3).max(1e-9);
        let t_lo = current_time + min_dt;
        let t_hi = current_time + dt_max;

        let shifted = current_time + phase_sec;
        let base_cycle = (shifted / period).floor();

        let mut best: Option<f64> = None;
        for dc in 0..=2 {
            let c = base_cycle + (dc as f64);
            let t_cycle_start = c * period - phase_sec;
            let candidates: [f64; 2] = if self.sawtooth {
                [
                    t_cycle_start + norm_mod * period,
                    t_cycle_start + period,
                ]
            } else {
                [
                    t_cycle_start + 0.5 * norm_mod * period,
                    t_cycle_start + (1.0 - 0.5 * norm_mod) * period,
                ]
            };
            for cand in candidates {
                if cand > t_lo && cand <= t_hi {
                    best = match best {
                        Some(b) if b <= cand => Some(b),
                        _ => Some(cand),
                    };
                }
            }
        }
        best
    }
}

/// 8. SineSource block: `offset + amp * sin(2*pi*freq*t + phase_deg)` for 3-phase SPWM (`0°`, `120°`, `240°`).
pub struct SineSourceBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    amp: f64,
    freq: f64,
    phase_rad: f64,
    offset: f64,
}

impl SineSourceBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let amp = def
            .param_f64(&["amp", "amplitude", "Amp", "v_amp", "V_amp", "m", "ma"])
            .unwrap_or(1.0);
        let freq = def.param_f64(&["freq", "Freq", "f"]).unwrap_or(50.0);
        let phase_deg = def
            .param_f64(&["phase_deg", "phase", "Phase"])
            .unwrap_or(0.0);
        let offset = def.param_f64(&["offset", "dc", "DC"]).unwrap_or(0.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            amp,
            freq,
            phase_rad: phase_deg.to_radians(),
            offset,
        }
    }
}

impl ControlBlock for SineSourceBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn evaluate(&mut self, _signals: &HashMap<String, f64>, _dt: f64, time: f64) -> f64 {
        self.offset + self.amp * (2.0 * PI * self.freq * time + self.phase_rad).sin()
    }
}
