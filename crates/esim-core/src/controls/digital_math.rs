//! V1.1.0 Digital/Logic Gates, Sequential Blocks, and Expanded Math/Control Blocks.
//!
//! Digital & Logic (`§2.3`, default `v_th = 0.5`, `v_high = 1.0`):
//! - `AndGate`, `OrGate`, `XorGate`, `NotGate`, `NandGate`, `NorGate`, `XnorGate`
//! - `Counter8Bit`, `DFlipFlop`, `SRLatch`, `Multiplexer`, `DeadTime`
//!
//! Math & Control (`§2.5`):
//! - `Subtract`, `Multiply`, `Divide`, `Differentiator`, `Limiter`, `Abs`, `MinMax`, `Sqrt`, `LowPassFilter`

use crate::controls::{strip_signal_sign, ControlBlock};
use crate::schema::ControlBlockDef;
use std::collections::HashMap;
use std::f64::consts::TAU;

#[inline]
fn read_in(signals: &HashMap<String, f64>, inputs: &[String], idx: usize) -> f64 {
    inputs
        .get(idx)
        .map(|raw| {
            let (s, name) = strip_signal_sign(raw);
            s * signals.get(name).copied().unwrap_or(0.0)
        })
        .unwrap_or(0.0)
}

#[derive(Debug, Clone, Copy)]
pub enum LogicGateKind {
    And,
    Or,
    Xor,
    Not,
    Nand,
    Nor,
    Xnor,
}

/// Combinational Logic Gate (`AndGate`, `OrGate`, `XorGate`, `NotGate`, `NandGate`, `NorGate`, `XnorGate`).
pub struct LogicGateBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    kind: LogicGateKind,
    v_th: f64,
    v_high: f64,
}

impl LogicGateBlock {
    pub fn from_def(def: &ControlBlockDef, kind: LogicGateKind) -> Self {
        let v_th = def.param_f64(&["v_th", "V_th", "threshold"]).unwrap_or(0.5);
        let v_high = def.param_f64(&["v_high", "V_high"]).unwrap_or(1.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            kind,
            v_th,
            v_high,
        }
    }
}

impl ControlBlock for LogicGateBlock {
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
        let a = read_in(signals, &self.inputs, 0) >= self.v_th;
        let b = read_in(signals, &self.inputs, 1) >= self.v_th;
        let res = match self.kind {
            LogicGateKind::And => a && b,
            LogicGateKind::Or => a || b,
            LogicGateKind::Xor => a ^ b,
            LogicGateKind::Not => !a,
            LogicGateKind::Nand => !(a && b),
            LogicGateKind::Nor => !(a || b),
            LogicGateKind::Xnor => !(a ^ b),
        };
        if res {
            self.v_high
        } else {
            0.0
        }
    }
}

/// 8-bit Rising-Edge Counter (`Counter8Bit`, `in: [clk, rst]`, `out`: `0..255`).
pub struct Counter8BitBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    v_th: f64,
    count: u8,
    prev_clk: bool,
}

impl Counter8BitBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let v_th = def.param_f64(&["v_th", "V_th"]).unwrap_or(0.5);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            v_th,
            count: 0,
            prev_clk: false,
        }
    }
}

impl ControlBlock for Counter8BitBlock {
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
    fn reset(&mut self) {
        self.count = 0;
        self.prev_clk = false;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let clk = read_in(signals, &self.inputs, 0) >= self.v_th;
        let rst = self.inputs.len() >= 2 && read_in(signals, &self.inputs, 1) >= self.v_th;
        if rst {
            self.count = 0;
        } else if clk && !self.prev_clk {
            self.count = self.count.wrapping_add(1);
        }
        self.prev_clk = clk;
        self.count as f64
    }
}

/// Rising-Edge D Flip-Flop (`DFlipFlop`, `in: [d, clk, rst]`, `out`).
pub struct DFlipFlopBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    v_th: f64,
    v_high: f64,
    q: bool,
    prev_clk: bool,
}

impl DFlipFlopBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            v_th: def.param_f64(&["v_th", "V_th"]).unwrap_or(0.5),
            v_high: def.param_f64(&["v_high", "V_high"]).unwrap_or(1.0),
            q: false,
            prev_clk: false,
        }
    }
}

impl ControlBlock for DFlipFlopBlock {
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
    fn reset(&mut self) {
        self.q = false;
        self.prev_clk = false;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let d = read_in(signals, &self.inputs, 0) >= self.v_th;
        let clk = read_in(signals, &self.inputs, 1) >= self.v_th;
        let rst = self.inputs.len() >= 3 && read_in(signals, &self.inputs, 2) >= self.v_th;
        if rst {
            self.q = false;
        } else if clk && !self.prev_clk {
            self.q = d;
        }
        self.prev_clk = clk;
        if self.q {
            self.v_high
        } else {
            0.0
        }
    }
}

/// Set-Reset Latch (`SRLatch`, `in: [s, r]`, `out`).
pub struct SrLatchBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    v_th: f64,
    v_high: f64,
    q: bool,
}

impl SrLatchBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            v_th: def.param_f64(&["v_th", "V_th"]).unwrap_or(0.5),
            v_high: def.param_f64(&["v_high", "V_high"]).unwrap_or(1.0),
            q: false,
        }
    }
}

impl ControlBlock for SrLatchBlock {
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
    fn reset(&mut self) {
        self.q = false;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let s = read_in(signals, &self.inputs, 0) >= self.v_th;
        let r = read_in(signals, &self.inputs, 1) >= self.v_th;
        if r {
            self.q = false;
        } else if s {
            self.q = true;
        }
        if self.q {
            self.v_high
        } else {
            0.0
        }
    }
}

/// 2:1 Multiplexer (`Multiplexer`, `in: [in0, in1, sel]`, `out`).
pub struct MultiplexerBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    v_th: f64,
}

impl MultiplexerBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            v_th: def.param_f64(&["v_th", "V_th"]).unwrap_or(0.5),
        }
    }
}

impl ControlBlock for MultiplexerBlock {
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
        let in0 = read_in(signals, &self.inputs, 0);
        let in1 = read_in(signals, &self.inputs, 1);
        let sel = read_in(signals, &self.inputs, 2) >= self.v_th;
        if sel {
            in1
        } else {
            in0
        }
    }
}

/// Dead-Time Generator (`DeadTime`, `in: [sig]`, `out`, `params: { t_dead, mode: "rising"|"falling"|"both" }`).
pub struct DeadTimeBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    t_dead: f64,
    delay_rising: bool,
    delay_falling: bool,
    v_th: f64,
    v_high: f64,
    out_state: bool,
    pending_target: bool,
    timer: f64,
}

impl DeadTimeBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let t_dead = def.param_f64(&["t_dead", "dead_time"]).unwrap_or(1e-6).max(0.0);
        let mode = def
            .param_str(&["mode", "Mode"])
            .unwrap_or("rising")
            .trim()
            .to_ascii_lowercase();
        let (delay_rising, delay_falling) = match mode.as_str() {
            "falling" => (false, true),
            "both" => (true, true),
            _ => (true, false),
        };
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            t_dead,
            delay_rising,
            delay_falling,
            v_th: def.param_f64(&["v_th", "V_th"]).unwrap_or(0.5),
            v_high: def.param_f64(&["v_high", "V_high"]).unwrap_or(1.0),
            out_state: false,
            pending_target: false,
            timer: 0.0,
        }
    }
}

impl ControlBlock for DeadTimeBlock {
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
    fn reset(&mut self) {
        self.out_state = false;
        self.pending_target = false;
        self.timer = 0.0;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, _time: f64) -> f64 {
        let inp = read_in(signals, &self.inputs, 0) >= self.v_th;
        if inp == self.out_state {
            self.pending_target = inp;
            self.timer = 0.0;
        } else {
            let needs_delay = if inp {
                self.delay_rising
            } else {
                self.delay_falling
            };
            if !needs_delay || self.t_dead <= 0.0 {
                self.out_state = inp;
                self.pending_target = inp;
                self.timer = 0.0;
            } else {
                if self.pending_target == inp {
                    self.timer += dt;
                } else {
                    self.pending_target = inp;
                    self.timer = dt;
                }
                if self.timer + 1e-12 >= self.t_dead {
                    self.out_state = inp;
                    self.timer = 0.0;
                }
            }
        }
        if self.out_state {
            self.v_high
        } else {
            0.0
        }
    }
}

// ---------------------------------------------------------------------------
// Math & Control Blocks (§2.5)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum BinaryMathOp {
    Subtract,
    Multiply,
    Divide,
    Min,
    Max,
}

pub struct BinaryMathBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    op: BinaryMathOp,
}

impl BinaryMathBlock {
    pub fn from_def(def: &ControlBlockDef, op: BinaryMathOp) -> Self {
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            op,
        }
    }
}

impl ControlBlock for BinaryMathBlock {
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
        let a = read_in(signals, &self.inputs, 0);
        let b = read_in(signals, &self.inputs, 1);
        match self.op {
            BinaryMathOp::Subtract => a - b,
            BinaryMathOp::Multiply => a * b,
            BinaryMathOp::Divide => {
                if b.abs() < 1e-12 {
                    0.0
                } else {
                    a / b
                }
            }
            BinaryMathOp::Min => a.min(b),
            BinaryMathOp::Max => a.max(b),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum UnaryMathOp {
    Abs,
    Sqrt,
}

pub struct UnaryMathBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    op: UnaryMathOp,
}

impl UnaryMathBlock {
    pub fn from_def(def: &ControlBlockDef, op: UnaryMathOp) -> Self {
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            op,
        }
    }
}

impl ControlBlock for UnaryMathBlock {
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
        let a = read_in(signals, &self.inputs, 0);
        match self.op {
            UnaryMathOp::Abs => a.abs(),
            UnaryMathOp::Sqrt => a.max(0.0).sqrt(),
        }
    }
}

/// Saturation / Limiter block (`Limiter`, `params: { min, max }`).
pub struct LimiterBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    min: f64,
    max: f64,
}

impl LimiterBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let min = def.param_f64(&["min", "Min", "lower"]).unwrap_or(-1.0);
        let max = def.param_f64(&["max", "Max", "upper"]).unwrap_or(1.0);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            min: min.min(max),
            max: max.max(min),
        }
    }
}

impl ControlBlock for LimiterBlock {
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
        read_in(signals, &self.inputs, 0).clamp(self.min, self.max)
    }
}

/// Backward-Difference Differentiator (`Differentiator`, `params: { kd }`).
pub struct DifferentiatorBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    kd: f64,
    prev_in: Option<f64>,
}

impl DifferentiatorBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            kd: def.param_f64(&["kd", "Kd", "k", "gain"]).unwrap_or(1.0),
            prev_in: None,
        }
    }
}

impl ControlBlock for DifferentiatorBlock {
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
        self.prev_in = None;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, _time: f64) -> f64 {
        let x = read_in(signals, &self.inputs, 0);
        let y = if let Some(prev) = self.prev_in {
            if dt > 1e-15 {
                self.kd * (x - prev) / dt
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.prev_in = Some(x);
        y
    }
}

/// First-Order Low-Pass Filter (`LowPassFilter`, `params: { fc }` in Hz):
/// `y[k] = y[k-1] + (dt / (tau + dt)) * (x[k] - y[k-1])`, `tau = 1 / (2*pi*fc)`.
pub struct LowPassFilterBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    tau: f64,
    y_prev: f64,
    initialized: bool,
}

impl LowPassFilterBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let fc = def.param_f64(&["fc", "Fc", "f_c", "freq"]).unwrap_or(100.0).max(1e-6);
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            tau: 1.0 / (TAU * fc),
            y_prev: 0.0,
            initialized: false,
        }
    }
}

impl ControlBlock for LowPassFilterBlock {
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
    fn reset(&mut self) {
        self.y_prev = 0.0;
        self.initialized = false;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, _time: f64) -> f64 {
        let x = read_in(signals, &self.inputs, 0);
        if !self.initialized || dt <= 0.0 {
            self.y_prev = x;
            self.initialized = true;
        } else {
            let alpha = dt / (self.tau + dt);
            self.y_prev += alpha * (x - self.y_prev);
        }
        self.y_prev
    }
}

// ---------------------------------------------------------------------------
// Rotational Mechanical Sensor Blocks (V1.3.0 §2.3)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MechQuantity {
    Rpm,
    Omega,
    Theta,
    Torque,
}

/// Rotational Speed/Torque Sensor (`SpeedTorqueSensor`, `in: [shaft_net]`, `out: sig_out`).
/// Reads mechanical shaft state published by `MechanicalShaftNetwork` (`__mech.{shaft_net}.*`).
pub struct SpeedTorqueSensorBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    quantity: MechQuantity,
}

impl SpeedTorqueSensorBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let quantity = match def
            .param_str(&["quantity", "Quantity", "mode", "Mode"])
            .unwrap_or("rpm")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "omega" | "rad_s" => MechQuantity::Omega,
            "theta" | "angle" | "rad" => MechQuantity::Theta,
            "torque" | "torque_nm" | "nm" => MechQuantity::Torque,
            _ => MechQuantity::Rpm,
        };
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            quantity,
        }
    }
}

impl ControlBlock for SpeedTorqueSensorBlock {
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
        let Some(raw) = self.inputs.first() else {
            return 0.0;
        };
        let (sign, net) = strip_signal_sign(raw);
        let suffix = match self.quantity {
            MechQuantity::Rpm => "rpm",
            MechQuantity::Omega => "omega",
            MechQuantity::Theta => "theta",
            MechQuantity::Torque => "torque",
        };
        let key = format!("__mech.{}.{}", net, suffix);
        let val = signals
            .get(&key)
            .copied()
            .or_else(|| signals.get(net).copied())
            .unwrap_or(0.0);
        sign * val
    }
}

/// Quadrature Optical Encoder (`Encoder`, `in: [shaft_net]`, `out: sig_a`, `params: { ppr, v_high, out_b, out_z }`).
/// Generates quadrature square waves `A`, `B` (90 deg phase shift following rotation direction)
/// and index pulse `Z` (1 pulse per revolution).
pub struct EncoderBlock {
    id: String,
    inputs: Vec<String>,
    out: String,
    out_b: Option<String>,
    out_z: Option<String>,
    ppr: f64,
    v_high: f64,
    last_b: f64,
    last_z: f64,
}

impl EncoderBlock {
    pub fn from_def(def: &ControlBlockDef) -> Self {
        let ppr = def.param_f64(&["ppr", "PPR"]).unwrap_or(100.0).max(1.0);
        let v_high = def.param_f64(&["v_high", "V_high", "vhigh"]).unwrap_or(5.0);
        let out_b = def
            .param_str(&["out_b", "b_out"])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let out_z = def
            .param_str(&["out_z", "z_out"])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self {
            id: def.id.clone(),
            inputs: def.inputs.clone(),
            out: def.out.clone(),
            out_b,
            out_z,
            ppr,
            v_high,
            last_b: 0.0,
            last_z: 0.0,
        }
    }
}

impl ControlBlock for EncoderBlock {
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
        self.last_b = 0.0;
        self.last_z = 0.0;
    }
    fn evaluate(&mut self, signals: &HashMap<String, f64>, _dt: f64, _time: f64) -> f64 {
        let theta = self
            .inputs
            .first()
            .map(|raw| {
                let (sign, net) = strip_signal_sign(raw);
                let key = format!("__mech.{}.theta", net);
                sign * signals
                    .get(&key)
                    .copied()
                    .or_else(|| signals.get(net).copied())
                    .unwrap_or(0.0)
            })
            .unwrap_or(0.0);

        let rev_frac = (theta / TAU).rem_euclid(1.0);
        let pulse_frac = (rev_frac * self.ppr).rem_euclid(1.0);
        let a_high = pulse_frac < 0.5;
        // B lags A by 90 deg (0.25 cycle) for positive rotation, leads by 90 deg for negative rotation
        let b_high = (pulse_frac - 0.25).rem_euclid(1.0) < 0.5;
        let z_width = (0.5 / self.ppr).clamp(1e-4, 0.25);
        let z_high = rev_frac < z_width;

        self.last_b = if b_high { self.v_high } else { 0.0 };
        self.last_z = if z_high { self.v_high } else { 0.0 };
        if a_high { self.v_high } else { 0.0 }
    }

    fn extra_outputs(&self) -> Vec<(String, f64)> {
        let mut outs = vec![
            (format!("{}.b", self.id), self.last_b),
            (format!("{}.z", self.id), self.last_z),
        ];
        if let Some(ref ob) = self.out_b {
            outs.push((ob.clone(), self.last_b));
        }
        if let Some(ref oz) = self.out_z {
            outs.push((oz.clone(), self.last_z));
        }
        outs
    }

    fn extra_output_names(&self) -> Vec<String> {
        let mut names = vec![format!("{}.b", self.id), format!("{}.z", self.id)];
        if let Some(ref ob) = self.out_b {
            names.push(ob.clone());
        }
        if let Some(ref oz) = self.out_z {
            names.push(oz.clone());
        }
        names
    }
}
