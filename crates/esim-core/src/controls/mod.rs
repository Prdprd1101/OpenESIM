//! Control Blocks & Topological Sort Execution Engine (Phase 2).

pub mod blocks;
pub mod digital_math;
pub mod expr;

use crate::controls::blocks::{
    ClarkeParkBlock, ComparatorBlock, ConstantBlock, CustomBlock, GainBlock, IntegratorBlock,
    InvParkBlock, PiBlock, PllBlock, PwmBlock, SineSourceBlock, SumBlock,
};
use crate::controls::digital_math::{
    BinaryMathBlock, BinaryMathOp, Counter8BitBlock, DFlipFlopBlock, DeadTimeBlock,
    DifferentiatorBlock, EncoderBlock, LimiterBlock, LogicGateBlock, LogicGateKind,
    LowPassFilterBlock, MultiplexerBlock, SpeedTorqueSensorBlock, SrLatchBlock, UnaryMathBlock,
    UnaryMathOp,
};
use crate::schema::ControlBlockDef;
use std::collections::{HashMap, HashSet, VecDeque};
use thiserror::Error;

/// Core trait for all control/math blocks in `esim-core`.
pub trait ControlBlock: Send + Sync {
    fn id(&self) -> &str;
    /// Input signal names (may include a leading `-` sign for `Sum`).
    fn inputs(&self) -> &[String];
    /// Output signal name written into the signal bus.
    fn output(&self) -> &str;
    /// True if the block's current output depends only on internal state (breaks algebraic loops).
    fn is_stateful_delay(&self) -> bool {
        false
    }
    /// Evaluate the block for time step `dt` at `time` and return its output value.
    fn evaluate(&mut self, signals: &HashMap<String, f64>, dt: f64, time: f64) -> f64;
    /// Optional additional named output signals (e.g. `PLL`, `ClarkePark`, `InvPark`).
    fn extra_output_names(&self) -> Vec<String> {
        Vec::new()
    }
    /// Values for additional named output signals produced by the most recent `evaluate` call.
    fn extra_outputs(&self) -> Vec<(String, f64)> {
        Vec::new()
    }
    /// Reset internal dynamic state (e.g. integrator accumulator).
    fn reset(&mut self) {}
    /// Optional next switching/carrier zero-crossing event time strictly inside
    /// `(current_time, current_time + dt_max]`.
    fn next_event_time(
        &self,
        _current_time: f64,
        _dt_max: f64,
        _signals: &HashMap<String, f64>,
    ) -> Option<f64> {
        None
    }
}

#[derive(Debug, Error)]
pub enum ControlGraphError {
    #[error("Unsupported control block type '{block_type}' on block '{id}'")]
    UnsupportedBlock { id: String, block_type: String },
    #[error("Algebraic loop detected involving control block(s): {}", involved_ids.join(", "))]
    AlgebraicLoop { involved_ids: Vec<String> },
    #[error("Duplicate control output signal '{signal}' produced by '{id}'")]
    DuplicateOutput { id: String, signal: String },
    #[error("Invalid CustomBlock '{id}' expression: {reason}")]
    InvalidExpression { id: String, reason: String },
}

/// Strip optional leading `-` or `+` sign from a control input reference.
pub fn strip_signal_sign(raw: &str) -> (f64, &str) {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('-') {
        (-1.0, rest.trim())
    } else if let Some(rest) = s.strip_prefix('+') {
        (1.0, rest.trim())
    } else {
        (1.0, s)
    }
}

/// Topologically sorted graph of control blocks (Kahn's Algorithm).
pub struct ControlGraph {
    blocks: Vec<Box<dyn ControlBlock>>,
    order: Vec<usize>,
    output_names: HashSet<String>,
}

impl ControlGraph {
    pub fn from_defs(defs: &[ControlBlockDef]) -> Result<Self, ControlGraphError> {
        let mut blocks: Vec<Box<dyn ControlBlock>> = Vec::with_capacity(defs.len());
        let mut producer_by_signal: HashMap<String, usize> = HashMap::new();
        let mut output_names: HashSet<String> = HashSet::new();

        for (idx, def) in defs.iter().enumerate() {
            let block: Box<dyn ControlBlock> = match def.block_type.as_str() {
                "Constant" | "Const" => Box::new(ConstantBlock::from_def(def)),
                "Sum" | "Adder" | "Add" => Box::new(SumBlock::from_def(def)),
                "Subtract" | "Sub" => Box::new(BinaryMathBlock::from_def(def, BinaryMathOp::Subtract)),
                "Multiply" | "Mul" => Box::new(BinaryMathBlock::from_def(def, BinaryMathOp::Multiply)),
                "Divide" | "Div" => Box::new(BinaryMathBlock::from_def(def, BinaryMathOp::Divide)),
                "Abs" => Box::new(UnaryMathBlock::from_def(def, UnaryMathOp::Abs)),
                "Sqrt" => Box::new(UnaryMathBlock::from_def(def, UnaryMathOp::Sqrt)),
                "MinMax" => {
                    let is_min = def
                        .param_str(&["mode", "Mode"])
                        .map(|m| m.trim().eq_ignore_ascii_case("min"))
                        .unwrap_or(false);
                    let op = if is_min {
                        BinaryMathOp::Min
                    } else {
                        BinaryMathOp::Max
                    };
                    Box::new(BinaryMathBlock::from_def(def, op))
                }
                "Limiter" | "Clamp" | "Saturation" => Box::new(LimiterBlock::from_def(def)),
                "Differentiator" | "Diff" => Box::new(DifferentiatorBlock::from_def(def)),
                "LowPassFilter" | "LPF" => Box::new(LowPassFilterBlock::from_def(def)),
                "AndGate" => Box::new(LogicGateBlock::from_def(def, LogicGateKind::And)),
                "OrGate" => Box::new(LogicGateBlock::from_def(def, LogicGateKind::Or)),
                "XorGate" => Box::new(LogicGateBlock::from_def(def, LogicGateKind::Xor)),
                "NotGate" => Box::new(LogicGateBlock::from_def(def, LogicGateKind::Not)),
                "NandGate" => Box::new(LogicGateBlock::from_def(def, LogicGateKind::Nand)),
                "NorGate" => Box::new(LogicGateBlock::from_def(def, LogicGateKind::Nor)),
                "XnorGate" => Box::new(LogicGateBlock::from_def(def, LogicGateKind::Xnor)),
                "Counter8Bit" => Box::new(Counter8BitBlock::from_def(def)),
                "DFlipFlop" => Box::new(DFlipFlopBlock::from_def(def)),
                "SRLatch" => Box::new(SrLatchBlock::from_def(def)),
                "Multiplexer" | "Mux" => Box::new(MultiplexerBlock::from_def(def)),
                "DeadTime" => Box::new(DeadTimeBlock::from_def(def)),
                "SpeedTorqueSensor" => Box::new(SpeedTorqueSensorBlock::from_def(def)),
                "Encoder" => Box::new(EncoderBlock::from_def(def)),
                "Gain" => Box::new(GainBlock::from_def(def)),
                "Integrator" | "Int" => Box::new(IntegratorBlock::from_def(def)),
                "PI" | "PIController" => Box::new(PiBlock::from_def(def)),
                "Comparator" | "Comp" => Box::new(ComparatorBlock::from_def(def)),
                "PWM" | "Carrier" | "PWMBlock" => Box::new(PwmBlock::from_def(def)),
                "SineSource" | "Sine" => Box::new(SineSourceBlock::from_def(def)),
                "PLL" | "SRF_PLL" => Box::new(PllBlock::from_def(def)),
                "ClarkePark" | "abc2dq" | "Park" => Box::new(ClarkeParkBlock::from_def(def)),
                "InvPark" | "dq2abc" | "InvClarkePark" => Box::new(InvParkBlock::from_def(def)),
                "CustomBlock" | "Custom" | "Expr" => {
                    Box::new(CustomBlock::from_def(def).map_err(|reason| {
                        ControlGraphError::InvalidExpression {
                            id: def.id.clone(),
                            reason,
                        }
                    })?)
                }
                other => {
                    return Err(ControlGraphError::UnsupportedBlock {
                        id: def.id.clone(),
                        block_type: other.to_string(),
                    })
                }
            };

            let out_sig = block.output().to_string();
            if producer_by_signal.insert(out_sig.clone(), idx).is_some() {
                return Err(ControlGraphError::DuplicateOutput {
                    id: def.id.clone(),
                    signal: out_sig,
                });
            }
            output_names.insert(out_sig);
            for extra_name in block.extra_output_names() {
                producer_by_signal.insert(extra_name.clone(), idx);
                output_names.insert(extra_name);
            }
            blocks.push(block);
        }

        // Build dependency adjacency list and in-degree counts (Kahn's Algorithm)
        let n = blocks.len();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut in_degree: Vec<usize> = vec![0; n];

        for (b_idx, block) in blocks.iter().enumerate() {
            let mut seen_deps = HashSet::new();
            for raw_in in block.inputs() {
                let (_, sig_name) = strip_signal_sign(raw_in);
                if let Some(&prod_idx) = producer_by_signal.get(sig_name) {
                    if seen_deps.insert(prod_idx) {
                        adj[prod_idx].push(b_idx);
                        in_degree[b_idx] += 1;
                    }
                }
            }
        }

        let mut queue: VecDeque<usize> = VecDeque::new();
        for (idx, &deg) in in_degree.iter().enumerate() {
            if deg == 0 {
                queue.push_back(idx);
            }
        }

        let mut order = Vec::with_capacity(n);
        let drain_queue = |q: &mut VecDeque<usize>,
                           ord: &mut Vec<usize>,
                           in_deg: &mut [usize]| {
            while let Some(u) = q.pop_front() {
                ord.push(u);
                for &v in &adj[u] {
                    if in_deg[v] > 0 {
                        in_deg[v] -= 1;
                        if in_deg[v] == 0 {
                            q.push_back(v);
                        }
                    }
                }
            }
        };

        drain_queue(&mut queue, &mut order, &mut in_degree);

        // If cycles remain, break feedback loops at stateful delay/integrator blocks
        if order.len() < n {
            for (idx, block) in blocks.iter().enumerate() {
                if in_degree[idx] > 0 && block.is_stateful_delay() {
                    in_degree[idx] = 0;
                    queue.push_back(idx);
                }
            }
            drain_queue(&mut queue, &mut order, &mut in_degree);
        }

        if order.len() < n {
            let involved_ids: Vec<String> = (0..n)
                .filter(|&i| in_degree[i] > 0)
                .map(|i| blocks[i].id().to_string())
                .collect();
            return Err(ControlGraphError::AlgebraicLoop { involved_ids });
        }

        Ok(Self {
            blocks,
            order,
            output_names,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn has_output(&self, signal: &str) -> bool {
        self.output_names.contains(signal)
    }

    pub fn output_names(&self) -> impl Iterator<Item = &str> {
        self.output_names.iter().map(String::as_str)
    }

    pub fn reset(&mut self) {
        for b in &mut self.blocks {
            b.reset();
        }
    }

    /// Evaluate all control blocks in topological order, writing outputs into `signals`.
    pub fn evaluate_step(&mut self, signals: &mut HashMap<String, f64>, dt: f64, time: f64) {
        for &idx in &self.order {
            let val = self.blocks[idx].evaluate(signals, dt, time);
            let out_name = self.blocks[idx].output().to_string();
            signals.insert(out_name, val);
            for (extra_name, extra_val) in self.blocks[idx].extra_outputs() {
                signals.insert(extra_name, extra_val);
            }
        }
    }

    /// Earliest discrete event time from any control block (e.g. PWM zero-crossing)
    /// strictly inside `(current_time, current_time + dt_max]`.
    pub fn next_event_time(
        &self,
        current_time: f64,
        dt_max: f64,
        signals: &HashMap<String, f64>,
    ) -> Option<f64> {
        self.blocks
            .iter()
            .filter_map(|b| b.next_event_time(current_time, dt_max, signals))
            .fold(None, |acc, t| match acc {
                Some(best) if best <= t => Some(best),
                _ => Some(t),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::ParamValue;
    use std::collections::BTreeMap;

    fn def(id: &str, ty: &str, inputs: &[&str], out: &str, params: &[(&str, f64)]) -> ControlBlockDef {
        let mut map = BTreeMap::new();
        for &(k, v) in params {
            map.insert(k.to_string(), ParamValue::from(v));
        }
        ControlBlockDef {
            id: id.into(),
            block_type: ty.into(),
            inputs: inputs.iter().map(|s| s.to_string()).collect(),
            out: out.into(),
            params: map,
        }
    }

    #[test]
    fn test_topological_sort_and_all_7_blocks() {
        // Deliberately supply blocks out of order to verify Kahn's topological sort
        let defs = vec![
            def("PWM1", "PWM", &["ctrl_v"], "gate1", &[("freq", 20_000.0)]),
            def("PI1", "PI", &["scaled_err"], "ctrl_v", &[("kp", 0.5), ("ki", 10.0), ("min", 0.0), ("max", 1.0)]),
            def("G1", "Gain", &["err_v"], "scaled_err", &[("k", 2.0)]),
            def("Err", "Sum", &["ref_v", "-vout"], "err_v", &[]),
            def("Vref", "Constant", &[], "ref_v", &[("value", 12.0)]),
            def("Int1", "Integrator", &["err_v"], "int_err", &[("ki", 1.0), ("min", -100.0), ("max", 100.0)]),
            def("Cmp1", "Comparator", &["ref_v", "vout"], "cmp_out", &[]),
        ];

        let mut graph = ControlGraph::from_defs(&defs).unwrap();
        let mut sigs = HashMap::new();
        sigs.insert("vout".into(), 10.0);

        graph.evaluate_step(&mut sigs, 1e-3, 0.0);

        assert!((sigs["ref_v"] - 12.0).abs() < 1e-12);
        assert!((sigs["err_v"] - 2.0).abs() < 1e-12);
        assert!((sigs["scaled_err"] - 4.0).abs() < 1e-12);
        assert!((sigs["cmp_out"] - 1.0).abs() < 1e-12);
        assert!(sigs["int_err"] > 0.0);
        // ctrl_v = clamp(0.5*4 + 10*4*1e-3, 0, 1) = 1.0 -> gate1 = 1.0
        assert!((sigs["ctrl_v"] - 1.0).abs() < 1e-12);
        assert!((sigs["gate1"] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn test_sum_block_no_double_negation_with_prefix_and_signs_param() {
        let mut params_both = BTreeMap::new();
        params_both.insert("signs".to_string(), ParamValue::Text("+-".to_string()));
        let sum_both = ControlBlockDef {
            id: "SUM_BOTH".to_string(),
            block_type: "Sum".to_string(),
            inputs: vec!["one".to_string(), "-hi".to_string()],
            out: "lo_both".to_string(),
            params: params_both.clone(),
        };
        let sum_param_only = ControlBlockDef {
            id: "SUM_PARAM".to_string(),
            block_type: "Sum".to_string(),
            inputs: vec!["one".to_string(), "hi".to_string()],
            out: "lo_param".to_string(),
            params: params_both,
        };
        let sum_prefix_only = ControlBlockDef {
            id: "SUM_PREFIX".to_string(),
            block_type: "Sum".to_string(),
            inputs: vec!["one".to_string(), "-hi".to_string()],
            out: "lo_prefix".to_string(),
            params: BTreeMap::new(),
        };
        let mut graph =
            ControlGraph::from_defs(&[sum_both, sum_param_only, sum_prefix_only]).unwrap();
        let mut sigs = HashMap::new();
        sigs.insert("one".to_string(), 1.0);
        sigs.insert("hi".to_string(), 1.0);
        graph.evaluate_step(&mut sigs, 1e-6, 0.0);
        assert!((sigs["lo_both"] - 0.0).abs() < 1e-12, "got {}", sigs["lo_both"]);
        assert!((sigs["lo_param"] - 0.0).abs() < 1e-12, "got {}", sigs["lo_param"]);
        assert!((sigs["lo_prefix"] - 0.0).abs() < 1e-12, "got {}", sigs["lo_prefix"]);
    }

    #[test]
    fn test_algebraic_loop_detected() {
        // A -> B -> A with no Integrator/Delay
        let defs = vec![
            def("A", "Gain", &["sig_b"], "sig_a", &[("k", 1.0)]),
            def("B", "Sum", &["sig_a"], "sig_b", &[]),
        ];
        let err = ControlGraph::from_defs(&defs).err().expect("Expected algebraic loop error");
        match err {
            ControlGraphError::AlgebraicLoop { involved_ids } => {
                assert!(involved_ids.contains(&"A".to_string()));
                assert!(involved_ids.contains(&"B".to_string()));
            }
            other => panic!("Expected AlgebraicLoop, got {:?}", other),
        }
    }

    #[test]
    fn test_integrator_breaks_algebraic_loop() {
        let defs = vec![
            def("Sum1", "Sum", &["ref", "-state"], "err", &[]),
            def("Int1", "Integrator", &["err"], "state", &[("ki", 10.0)]),
        ];
        let graph = ControlGraph::from_defs(&defs);
        assert!(graph.is_ok(), "Integrator should break algebraic loop");
    }

    #[test]
    fn test_sine_source_v_amp_and_phase_aliases() {
        let defs = vec![
            def(
                "SIN_VAMP",
                "SineSource",
                &[],
                "s1",
                &[("v_amp", 0.4), ("freq", 50.0), ("phase", 0.0)],
            ),
            def(
                "SIN_CAPS",
                "SineSource",
                &[],
                "s2",
                &[("V_amp", 0.6), ("freq", 50.0), ("Phase", 90.0)],
            ),
        ];
        let mut graph = ControlGraph::from_defs(&defs).unwrap();
        let mut sigs = HashMap::new();

        // t = 0: sin(0) = 0.0, sin(90 deg) = 1.0
        graph.evaluate_step(&mut sigs, 1e-4, 0.0);
        assert!((sigs["s1"] - 0.0).abs() < 1e-12);
        assert!((sigs["s2"] - 0.6).abs() < 1e-12);

        // t = 0.005 (quarter period of 50 Hz): s1 = +0.4, s2 = 0.0
        graph.evaluate_step(&mut sigs, 1e-4, 0.005);
        assert!((sigs["s1"] - 0.4).abs() < 1e-12, "got {}", sigs["s1"]);
        assert!((sigs["s2"] - 0.0).abs() < 1e-12, "got {}", sigs["s2"]);

        // t = 0.015 (three-quarter period of 50 Hz): s1 = -0.4
        graph.evaluate_step(&mut sigs, 1e-4, 0.015);
        assert!((sigs["s1"] + 0.4).abs() < 1e-12, "got {}", sigs["s1"]);
    }

    #[test]
    fn test_pll_locks_50hz_and_clarke_park_roundtrip() {
        let defs = vec![
            def("SinA", "SineSource", &[], "va", &[("amp", 325.0), ("freq", 50.0), ("phase_deg", 0.0)]),
            def("SinB", "SineSource", &[], "vb", &[("amp", 325.0), ("freq", 50.0), ("phase_deg", -120.0)]),
            def("SinC", "SineSource", &[], "vc", &[("amp", 325.0), ("freq", 50.0), ("phase_deg", -240.0)]),
            def("PLL1", "PLL", &["va", "vb", "vc"], "theta_e", &[("kp", 60.0), ("ki", 800.0), ("f_nom", 50.0)]),
            def("CP1", "ClarkePark", &["va", "vb", "vc", "theta_e"], "vd", &[]),
            def("IP1", "InvPark", &["vd", "CP1.q", "theta_e"], "va_rt", &[]),
        ];
        let mut graph = ControlGraph::from_defs(&defs).unwrap();
        let mut sigs = HashMap::new();
        let dt = 1e-4;
        for step in 0..1000 {
            let t = step as f64 * dt;
            graph.evaluate_step(&mut sigs, dt, t);
        }
        let freq_est = sigs["PLL1.freq_hz"];
        assert!(
            (freq_est - 50.0).abs() < 0.5,
            "Expected PLL to lock at 50 Hz, got {:.3} Hz",
            freq_est
        );
        // Round-trip ClarkePark -> InvPark reproduces original phase voltages accurately
        assert!((sigs["va_rt"] - sigs["va"]).abs() < 1e-6);
        assert!((sigs["IP1.b"] - sigs["vb"]).abs() < 1e-6);
        assert!((sigs["IP1.c"] - sigs["vc"]).abs() < 1e-6);
    }

    #[test]
    fn test_custom_block_expression_evaluation() {
        let mut params = BTreeMap::new();
        params.insert(
            "expr".to_string(),
            ParamValue::from("clamp((in1 - in0) * 0.5, 0.05, 0.95)"),
        );
        let defs = vec![ControlBlockDef {
            id: "CB1".into(),
            block_type: "CustomBlock".into(),
            inputs: vec!["vout".into(), "ref".into()],
            out: "err_custom".into(),
            params,
        }];
        let mut graph = ControlGraph::from_defs(&defs).unwrap();
        let mut sigs = HashMap::new();
        sigs.insert("vout".into(), 10.0);
        sigs.insert("ref".into(), 11.0);
        graph.evaluate_step(&mut sigs, 1e-4, 0.0);
        assert!((sigs["err_custom"] - 0.5).abs() < 1e-12);

        // Clamp upper bound (0.95)
        sigs.insert("vout".into(), 0.0);
        sigs.insert("ref".into(), 12.0);
        graph.evaluate_step(&mut sigs, 1e-4, 1e-4);
        assert!((sigs["err_custom"] - 0.95).abs() < 1e-12);

        // Invalid expression rejected cleanly
        let bad = vec![ControlBlockDef {
            id: "CB_BAD".into(),
            block_type: "CustomBlock".into(),
            inputs: vec!["vout".into()],
            out: "bad_out".into(),
            params: [("expr".into(), ParamValue::from("unknown_fn(in0)"))]
                .into_iter()
                .collect(),
        }];
        assert!(matches!(
            ControlGraph::from_defs(&bad),
            Err(ControlGraphError::InvalidExpression { .. })
        ));
    }

    #[test]
    fn test_pwm_block_no_pulse_stretch_drift_at_1us_for_10ms() {
        // Report #5 regression test:
        // At dt = 1us over 10 ms (10,000 steps, including t = 8.851 ms), accumulated f64 addition
        // `t += dt` must NOT stretch a 2us pulse (duty = 0.04 @ 20 kHz, period = 50us) into 3us!
        for sawtooth in [0.0, 1.0] {
            let defs = vec![
                def("Duty", "Constant", &[], "d_ref", &[("value", 0.04)]),
                def(
                    "PWM1",
                    "PWM",
                    &["d_ref"],
                    "gate",
                    &[
                        ("freq", 20_000.0),
                        ("carrier_min", 0.0),
                        ("carrier_max", 1.0),
                        ("sawtooth", sawtooth),
                    ],
                ),
            ];
            let mut graph = ControlGraph::from_defs(&defs).unwrap();
            let mut sigs = HashMap::new();
            let dt = 1e-6_f64;
            let steps_per_cycle = 50usize; // 50us / 1us
            let total_cycles = 200usize; // 200 * 50us = 10 ms

            let mut t = 0.0_f64;
            let mut baseline_high: Option<usize> = None;
            for cycle in 0..total_cycles {
                let mut high_count = 0usize;
                for _ in 0..steps_per_cycle {
                    graph.evaluate_step(&mut sigs, dt, t);
                    if sigs["gate"] >= 0.5 {
                        high_count += 1;
                    }
                    t += dt;
                }
                if let Some(expected) = baseline_high {
                    assert_eq!(
                        high_count, expected,
                        "Pulse width drifted at cycle {} (t={:.6}s, sawtooth={}): got {} steps, expected {}",
                        cycle, t, sawtooth, high_count, expected
                    );
                } else {
                    assert!((1..=3).contains(&high_count));
                    baseline_high = Some(high_count);
                }
            }
        }
    }

    #[test]
    fn test_v1_1_logic_gates_counter_and_math_blocks() {
        let defs = vec![
            def("A", "Constant", &[], "a", &[("value", 1.0)]),
            def("B", "Constant", &[], "b", &[("value", 0.0)]),
            def("G_AND", "AndGate", &["a", "b"], "y_and", &[]),
            def("G_OR", "OrGate", &["a", "b"], "y_or", &[]),
            def("G_XOR", "XorGate", &["a", "b"], "y_xor", &[]),
            def("G_NOT", "NotGate", &["a"], "y_not", &[]),
            def("G_NAND", "NandGate", &["a", "b"], "y_nand", &[]),
            def("G_NOR", "NorGate", &["a", "b"], "y_nor", &[]),
            def("G_XNOR", "XnorGate", &["a", "b"], "y_xnor", &[]),
            def("MUX1", "Multiplexer", &["a", "b", "a"], "y_mux", &[]),
            def("X1", "Constant", &[], "x1", &[("value", 9.0)]),
            def("X2", "Constant", &[], "x2", &[("value", -4.0)]),
            def("M_ADD", "Add", &["x1", "x2"], "y_add", &[]),
            def("M_SUB", "Subtract", &["x1", "x2"], "y_sub", &[]),
            def("M_MUL", "Multiply", &["x1", "x2"], "y_mul", &[]),
            def("M_DIV", "Divide", &["x1", "x2"], "y_div", &[]),
            def("M_ABS", "Abs", &["x2"], "y_abs", &[]),
            def("M_SQRT", "Sqrt", &["x1"], "y_sqrt", &[]),
            def("M_LIM", "Limiter", &["x1"], "y_lim", &[("min", -5.0), ("max", 5.0)]),
            def("M_LPF", "LowPassFilter", &["x1"], "y_lpf", &[("fc", 100.0)]),
            def("M_DIFF", "Differentiator", &["x1"], "y_diff", &[]),
        ];
        let mut graph = ControlGraph::from_defs(&defs).unwrap();
        let mut sigs = HashMap::new();
        graph.evaluate_step(&mut sigs, 1e-3, 1e-3);
        assert_eq!(sigs["y_and"], 0.0);
        assert_eq!(sigs["y_or"], 1.0);
        assert_eq!(sigs["y_xor"], 1.0);
        assert_eq!(sigs["y_not"], 0.0);
        assert_eq!(sigs["y_nand"], 1.0);
        assert_eq!(sigs["y_nor"], 0.0);
        assert_eq!(sigs["y_xnor"], 0.0);
        assert_eq!(sigs["y_mux"], 0.0); // sel=1 -> in1 (b=0)
        assert!((sigs["y_add"] - 5.0).abs() < 1e-9);
        assert!((sigs["y_sub"] - 13.0).abs() < 1e-9);
        assert!((sigs["y_mul"] - (-36.0)).abs() < 1e-9);
        assert!((sigs["y_div"] - (-2.25)).abs() < 1e-9);
        assert!((sigs["y_abs"] - 4.0).abs() < 1e-9);
        assert!((sigs["y_sqrt"] - 3.0).abs() < 1e-9);
        assert!((sigs["y_lim"] - 5.0).abs() < 1e-9);
        assert!((sigs["y_lpf"] - 9.0).abs() < 1e-9);
        assert!(sigs["y_diff"].is_finite());

        // LowPassFilter step response (0 -> 9V): first-order smooth transition
        let lpf_defs = vec![def("LPF_STEP", "LowPassFilter", &["u"], "y", &[("fc", 100.0)])];
        let mut lpf_graph = ControlGraph::from_defs(&lpf_defs).unwrap();
        let mut lpf_sigs = HashMap::new();
        lpf_sigs.insert("u".into(), 0.0);
        lpf_graph.evaluate_step(&mut lpf_sigs, 1e-3, 0.0);
        lpf_sigs.insert("u".into(), 9.0);
        lpf_graph.evaluate_step(&mut lpf_sigs, 1e-3, 1e-3);
        assert!(lpf_sigs["y"] > 0.0 && lpf_sigs["y"] < 9.0);

        // Counter8Bit + DFlipFlop + SRLatch + DeadTime sequential test
        let seq_defs = vec![
            def("CNT", "Counter8Bit", &["clk", "rst"], "cnt", &[]),
            def("DFF", "DFlipFlop", &["d", "clk"], "q_dff", &[]),
            def("SRL", "SRLatch", &["s", "r"], "q_sr", &[]),
            def("DT", "DeadTime", &["pwm_in"], "pwm_dt", &[("t_dead", 2e-6)]),
        ];
        let mut seq_graph = ControlGraph::from_defs(&seq_defs).unwrap();
        let mut s = HashMap::new();
        s.insert("rst".into(), 0.0);
        s.insert("d".into(), 1.0);
        s.insert("s".into(), 1.0);
        s.insert("r".into(), 0.0);
        s.insert("pwm_in".into(), 0.0);
        // 3 rising clock edges
        for step in 0..6 {
            let clk = if step % 2 == 1 { 1.0 } else { 0.0 };
            s.insert("clk".into(), clk);
            s.insert("pwm_in".into(), if step >= 1 { 1.0 } else { 0.0 });
            seq_graph.evaluate_step(&mut s, 1e-6, (step as f64 + 1.0) * 1e-6);
        }
        assert_eq!(s["cnt"], 3.0);
        assert_eq!(s["q_dff"], 1.0);
        assert_eq!(s["q_sr"], 1.0);
        assert_eq!(s["pwm_dt"], 1.0); // > 2us after rising edge
        // Reset counter
        s.insert("rst".into(), 1.0);
        seq_graph.evaluate_step(&mut s, 1e-6, 7e-6);
        assert_eq!(s["cnt"], 0.0);
    }

    #[test]
    fn test_pwm_block_complementary_dead_time_no_shoot_through() {
        // [V1.3-02]: Complementary pair PWM_HI (invert=0, dead_time=2us) + PWM_LO (invert=1, dead_time=2us)
        // must NEVER have HI == 1 && LO == 1 simultaneously, and must exhibit dead-band (0, 0) at edges.
        let defs = vec![
            def("Duty", "Constant", &[], "d_ref", &[("value", 0.5)]),
            def(
                "PWM_HI",
                "PWM",
                &["d_ref"],
                "g_hi",
                &[
                    ("freq", 20_000.0),
                    ("carrier_min", 0.0),
                    ("carrier_max", 1.0),
                    ("invert", 0.0),
                    ("dead_time", 2e-6),
                ],
            ),
            def(
                "PWM_LO",
                "PWM",
                &["d_ref"],
                "g_lo",
                &[
                    ("freq", 20_000.0),
                    ("carrier_min", 0.0),
                    ("carrier_max", 1.0),
                    ("invert", 1.0),
                    ("dead_time", 2e-6),
                ],
            ),
        ];
        let mut graph = ControlGraph::from_defs(&defs).unwrap();
        let mut sigs = HashMap::new();
        let dt = 0.5e-6_f64;
        let mut both_low_steps = 0usize;
        let mut hi_steps = 0usize;
        let mut lo_steps = 0usize;

        for k in 0..400 {
            let t = k as f64 * dt; // 200 us = 4 cycles @ 20 kHz
            graph.evaluate_step(&mut sigs, dt, t);
            let hi = sigs["g_hi"] >= 0.5;
            let lo = sigs["g_lo"] >= 0.5;
            assert!(
                !(hi && lo),
                "Shoot-through detected at step {} (t={:.6}s): HI=1 and LO=1 simultaneously!",
                k,
                t
            );
            if !hi && !lo {
                both_low_steps += 1;
            } else if hi {
                hi_steps += 1;
            } else {
                lo_steps += 1;
            }
        }
        assert!(hi_steps > 50, "Expected HI active steps, got {}", hi_steps);
        assert!(lo_steps > 50, "Expected LO active steps, got {}", lo_steps);
        assert!(
            both_low_steps >= 16,
            "Expected dead-time (both low) steps across 4 cycles, got {}",
            both_low_steps
        );
    }
}
