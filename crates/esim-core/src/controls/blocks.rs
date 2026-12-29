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
            let trimmed = raw.trim();
            let has_explicit_prefix = trimmed.starts_with('-') || trimmed.starts_with('+');
            let sign = if has_explicit_prefix {
                strip_signal_sign(trimmed).0
            } else {
                match sign_chars.get(i) {
                    Some('-') => -1.0,
                    _ => 1.0,
                }
            };
            signs.push(sign);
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
/// Supports `invert` (complementary output) and `dead_time` (rising-edge turn-on delay in seconds).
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
    dead_time: f64,
    prev_raw: Option<bool>,
    rise_time: Option<f64>,
    out_state: bool,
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
        let dead_time = def
            .param_f64(&["dead_time", "DeadTime", "t_dead"])
            .unwrap_or(0.0)
            .max(0.0);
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
            dead_time,
            prev_raw: None,
            rise_time: None,
            out_state: false,
        }
    }

    fn carrier_value(&self, time: f64) -> f64 {
        if self.freq <= 0.0 {
            return self.carrier_min;
        }
        let period = 1.0 / self.freq;
        let phase_sec = (self.phase_rad / (2.0 * PI)) * period;
        // Scale epsilon with `time` to prevent accumulated f64 addition drift (e.g. t = 8.851 ms @ 1us)
        // from falling just short of a cycle boundary and stretching a pulse by +1 step.
        let eps = (1e-12 * period).max(1e-11 * (time.abs() + phase_sec.abs()));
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
    fn reset(&mut self) {
        self.prev_raw = None;
        self.rise_time = None;
        self.out_state = false;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, time: f64) -> f64 {
        let mod_val = self.read_mod_input(signals);
        let carrier = self.carrier_value(time);
        let raw_high = if self.invert {
            mod_val < carrier
        } else {
            mod_val >= carrier
        };
        if self.dead_time <= 0.0 {
            return if raw_high { 1.0 } else { 0.0 };
        }
        if !raw_high {
            self.out_state = false;
            self.rise_time = None;
        } else {
            if self.prev_raw != Some(true) {
                self.rise_time = Some(time);
                self.out_state = false;
            }
            if let Some(t_r) = self.rise_time {
                if time - t_r >= self.dead_time - 1e-12 {
                    self.out_state = true;
                }
            }
        }
        self.prev_raw = Some(raw_high);
        if self.out_state { 1.0 } else { 0.0 }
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
        if self.dead_time > 0.0 && !self.out_state {
            if let Some(t_r) = self.rise_time {
                let cand = t_r + self.dead_time;
                if cand > t_lo && cand <= t_hi {
                    best = Some(cand);
                }
            }
        }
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

const TWO_THIRDS_PI: f64 = 2.0 * PI / 3.0;
const TAU: f64 = 2.0 * PI;

#[inline]
fn clarke_park_transform(a: f64, b: f64, c: f64, theta: f64) -> (f64, f64, f64) {
    let d = (2.0 / 3.0)
        * (a * theta.cos()
            + b * (theta - TWO_THIRDS_PI).cos()
            + c * (theta + TWO_THIRDS_PI).cos());
    let q = -(2.0 / 3.0)
        * (a * theta.sin()
            + b * (theta - TWO_THIRDS_PI).sin()
            + c * (theta + TWO_THIRDS_PI).sin());
    let zero = (a + b + c) / 3.0;
    (d, q, zero)
}

#[inline]
fn inv_park_transform(d: f64, q: f64, theta: f64) -> (f64, f64, f64) {
    let a = d * theta.cos() - q * theta.sin();
    let b = d * (theta - TWO_THIRDS_PI).cos() - q * (theta - TWO_THIRDS_PI).sin();
    let c = d * (theta + TWO_THIRDS_PI).cos() - q * (theta + TWO_THIRDS_PI).sin();
    (a, b, c)
}

#[inline]
fn read_sig(signals: &HashMap<String, f64>, raw: Option<&String>) -> f64 {
    raw.map(|r| {
        let (sign, name) = strip_signal_sign(r);
        sign * signals.get(name).copied().unwrap_or(0.0)
    })
    .unwrap_or(0.0)
}

/// 9. Three-Phase Synchronous Reference Frame PLL (`in: [va, vb, vc]`, `out: theta_e`).
///
/// Extra outputs: `<id>.freq_hz`, `<id>.vd`, `<id>.vq`.
pub struct PllBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    kp: f64,
    ki: f64,
    f_nom: f64,
    theta_e: f64,
    pi_int: f64,
    freq_hz: f64,
    vd: f64,
    vq: f64,
}

impl PllBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let kp = def.param_f64(&["kp", "Kp"]).unwrap_or(60.0);
        let ki = def.param_f64(&["ki", "Ki"]).unwrap_or(800.0);
        let f_nom = def.param_f64(&["f_nom", "freq", "f0"]).unwrap_or(50.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            kp,
            ki,
            f_nom,
            theta_e: 0.0,
            pi_int: 0.0,
            freq_hz: f_nom,
            vd: 0.0,
            vq: 0.0,
        }
    }
}

impl ControlBlock for PllBlock {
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
    fn extra_output_names(&self) -> Vec<String> {
        vec![
            format!("{}.freq_hz", self.id),
            format!("{}.vd", self.id),
            format!("{}.vq", self.id),
        ]
    }
    fn extra_outputs(&self) -> Vec<(String, f64)> {
        vec![
            (format!("{}.freq_hz", self.id), self.freq_hz),
            (format!("{}.vd", self.id), self.vd),
            (format!("{}.vq", self.id), self.vq),
        ]
    }
    fn reset(&mut self) {
        self.theta_e = 0.0;
        self.pi_int = 0.0;
        self.freq_hz = self.f_nom;
        self.vd = 0.0;
        self.vq = 0.0;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, _time: f64) -> f64 {
        let va = read_sig(signals, self.inputs.first());
        let vb = read_sig(signals, self.inputs.get(1));
        let vc = read_sig(signals, self.inputs.get(2));
        let (vd, vq, _) = clarke_park_transform(va, vb, vc, self.theta_e);
        self.vd = vd;
        self.vq = vq;

        // Normalize phase error by voltage magnitude so default Kp/Ki work from 1V to 400V
        let mag = vd.hypot(vq);
        let err = if mag > 1e-6 { vq / mag } else { 0.0 };

        let omega_nom = TAU * self.f_nom;
        let max_omega_delta = TAU * 500.0;
        if dt > 0.0 {
            self.pi_int = (self.pi_int + self.ki * err * dt).clamp(-max_omega_delta, max_omega_delta);
        }
        let omega = (omega_nom + self.kp * err + self.pi_int).clamp(TAU * 1.0, TAU * 1000.0);
        self.freq_hz = omega / TAU;
        if dt > 0.0 {
            self.theta_e = (self.theta_e + omega * dt).rem_euclid(TAU);
        }
        self.theta_e
    }
}

/// 10. Clarke-Park (`abc -> dq0`) block: `in: [a, b, c, theta]`, `out: d`.
///
/// Extra outputs: `<id>.d`, `<id>.q`, `<id>.zero` (plus optional `out_q` alias).
pub struct ClarkeParkBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    out_q_alias: Option<String>,
    last_d: f64,
    last_q: f64,
    last_zero: f64,
}

impl ClarkeParkBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let out_q_alias = def
            .param_str(&["out_q", "q_out"])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            out_q_alias,
            last_d: 0.0,
            last_q: 0.0,
            last_zero: 0.0,
        }
    }
}

impl ControlBlock for ClarkeParkBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn extra_output_names(&self) -> Vec<String> {
        let mut names = vec![
            format!("{}.d", self.id),
            format!("{}.q", self.id),
            format!("{}.zero", self.id),
        ];
        if let Some(q_alias) = &self.out_q_alias {
            names.push(q_alias.clone());
        }
        names
    }
    fn extra_outputs(&self) -> Vec<(String, f64)> {
        let mut outs = vec![
            (format!("{}.d", self.id), self.last_d),
            (format!("{}.q", self.id), self.last_q),
            (format!("{}.zero", self.id), self.last_zero),
        ];
        if let Some(q_alias) = &self.out_q_alias {
            outs.push((q_alias.clone(), self.last_q));
        }
        outs
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let a = read_sig(signals, self.inputs.first());
        let b = read_sig(signals, self.inputs.get(1));
        let c = read_sig(signals, self.inputs.get(2));
        let theta = read_sig(signals, self.inputs.get(3));
        let (d, q, zero) = clarke_park_transform(a, b, c, theta);
        self.last_d = d;
        self.last_q = q;
        self.last_zero = zero;
        d
    }
}

/// 11. Inverse Park (`dq -> abc`) block: `in: [d, q, theta]`, `out: a`.
///
/// Extra outputs: `<id>.a`, `<id>.b`, `<id>.c` (plus optional `out_b`, `out_c` aliases).
pub struct InvParkBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    out_b_alias: Option<String>,
    out_c_alias: Option<String>,
    last_a: f64,
    last_b: f64,
    last_c: f64,
}

impl InvParkBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let out_b_alias = def
            .param_str(&["out_b", "b_out"])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let out_c_alias = def
            .param_str(&["out_c", "c_out"])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            out_b_alias,
            out_c_alias,
            last_a: 0.0,
            last_b: 0.0,
            last_c: 0.0,
        }
    }
}

impl ControlBlock for InvParkBlock {
    fn id(&self) -> &str {
        &self.id
    }
    fn inputs(&self) -> &[String] {
        &self.inputs
    }
    fn output(&self) -> &str {
        &self.out
    }
    fn extra_output_names(&self) -> Vec<String> {
        let mut names = vec![
            format!("{}.a", self.id),
            format!("{}.b", self.id),
            format!("{}.c", self.id),
        ];
        if let Some(b_alias) = &self.out_b_alias {
            names.push(b_alias.clone());
        }
        if let Some(c_alias) = &self.out_c_alias {
            names.push(c_alias.clone());
        }
        names
    }
    fn extra_outputs(&self) -> Vec<(String, f64)> {
        let mut outs = vec![
            (format!("{}.a", self.id), self.last_a),
            (format!("{}.b", self.id), self.last_b),
            (format!("{}.c", self.id), self.last_c),
        ];
        if let Some(b_alias) = &self.out_b_alias {
            outs.push((b_alias.clone(), self.last_b));
        }
        if let Some(c_alias) = &self.out_c_alias {
            outs.push((c_alias.clone(), self.last_c));
        }
        outs
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let d = read_sig(signals, self.inputs.first());
        let q = read_sig(signals, self.inputs.get(1));
        let theta = read_sig(signals, self.inputs.get(2));
        let (a, b, c) = inv_park_transform(d, q, theta);
        self.last_a = a;
        self.last_b = b;
        self.last_c = c;
        a
    }
}

/// 12. CustomBlock Plugin: safe expression-based control block (`params.expr`).
///
/// Variables: `in0..in7`, `t`, `dt`, `state`, `pi`. Functions: `sin`, `cos`, `abs`, `sqrt`, `min`, `max`, `clamp`.
pub struct CustomBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    expr: crate::controls::expr::Expr,
    state: f64,
    uses_state: bool,
}

impl CustomBlock {
    pub fn from_def(def: &ControlBlockDef) -> Result<Self, String> {
        let raw_expr = def
            .param_str(&["expr", "Expr", "expression"])
            .unwrap_or("in0");
        let expr = crate::controls::expr::parse_expr(raw_expr)?;
        let uses_state = raw_expr.to_ascii_lowercase().contains("state");
        Ok(Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            expr,
            state: 0.0,
            uses_state,
        })
    }
}

impl ControlBlock for CustomBlock {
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
        self.uses_state
    }
    fn reset(&mut self) {
        self.state = 0.0;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, time: f64) -> f64 {
        let mut inputs = [0.0_f64; 8];
        for (idx, slot) in inputs.iter_mut().enumerate() {
            if let Some(raw) = self.inputs.get(idx) {
                *slot = read_sig(signals, Some(raw));
            }
        }
        let ctx = crate::controls::expr::EvalContext {
            inputs,
            t: time,
            dt,
            state: self.state,
        };
        let out_val = self.expr.eval(&ctx);
        self.state = out_val;
        out_val
    }
}
