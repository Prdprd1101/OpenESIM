//! Rotational Mechanical Domain Level 2 (`V1.3.0`).
//!
//! Connects motors (`DCMotor`, `PMSM`, `InductionMotor`, `BLDC`) via an optional `shaft` node
//! to mechanical components (`Inertia`, `MechanicalLoad`, `Gearbox`) without adding singular
//! electrical nodes to the MNA matrix, and publishes shaft states (`omega`, `rpm`, `theta`, `torque`)
//! to the control signal bus for `SpeedTorqueSensor` and `Encoder` blocks.

use crate::schema::ElectricalComponent;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

const RAD_S_TO_RPM: f64 = 60.0 / TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadMode {
    Constant,
    Linear,
    Quadratic,
    External,
}

#[derive(Debug, Clone)]
pub struct MechanicalLoadElem {
    pub id: String,
    pub shaft_net: String,
    pub ext_torque_signal: Option<String>,
    pub mode: LoadMode,
    pub t_const: f64,
    pub b_viscous: f64,
    pub k_quad: f64,
}

impl MechanicalLoadElem {
    pub fn eval_torque(&self, omega: f64, signals: &HashMap<String, f64>) -> f64 {
        match self.mode {
            LoadMode::Constant => self.t_const,
            LoadMode::Linear => self.b_viscous * omega,
            LoadMode::Quadratic => self.k_quad * omega * omega.abs(),
            LoadMode::External => self
                .ext_torque_signal
                .as_deref()
                .and_then(|sig| signals.get(sig).copied())
                .unwrap_or(self.t_const),
        }
    }
}

#[derive(Debug, Clone)]
pub struct InertiaElem {
    pub id: String,
    pub shaft_a: String,
    pub shaft_b: Option<String>,
    pub j: f64,
    pub b: f64,
}

#[derive(Debug, Clone)]
pub struct GearboxElem {
    pub id: String,
    pub shaft_in: String,
    pub shaft_out: String,
    /// Gear ratio `N = omega_in / omega_out` (must be > 0).
    pub ratio: f64,
    /// Efficiency `eta` in `(0, 1]`.
    pub efficiency: f64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ShaftState {
    pub omega: f64,
    pub theta: f64,
    pub torque: f64,
}

/// Rotational mechanical network solved alongside electrical machines.
#[derive(Debug, Default)]
pub struct MechanicalShaftNetwork {
    pub loads: Vec<MechanicalLoadElem>,
    pub inertias: Vec<InertiaElem>,
    pub gearboxes: Vec<GearboxElem>,
    /// Union-find parent map merging `Inertia` two-port shafts (`shaft_a` <-> `shaft_b`) into one rigid shaft.
    rigid_parent: HashMap<String, String>,
    /// Latest kinematic/dynamic state per shaft net name.
    pub states: HashMap<String, ShaftState>,
}

impl MechanicalShaftNetwork {
    pub fn from_electrical(electrical: &[ElectricalComponent]) -> Self {
        let mut net = Self::default();
        for comp in electrical {
            match comp.comp_type.as_str() {
                "MechanicalLoad" => {
                    let shaft_in = comp
                        .nodes
                        .first()
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    if shaft_in.is_empty() {
                        continue;
                    }
                    let ext_sig = comp
                        .nodes
                        .get(1)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    let mode = match comp
                        .param_str(&["mode", "Mode"])
                        .unwrap_or("constant")
                        .trim()
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "linear" | "viscous" => LoadMode::Linear,
                        "quadratic" | "fan" | "pump" => LoadMode::Quadratic,
                        "external" | "ext" => LoadMode::External,
                        _ => LoadMode::Constant,
                    };
                    let t_const = comp
                        .param_f64(&["t_const", "T_const", "t_load", "T_load"])
                        .unwrap_or(0.5);
                    let b_viscous = comp
                        .param_f64(&["b_viscous", "B_viscous", "b", "B"])
                        .unwrap_or(0.002)
                        .max(0.0);
                    let k_quad = comp
                        .param_f64(&["k_quad", "K_quad", "k"])
                        .unwrap_or(1e-4)
                        .max(0.0);
                    net.loads.push(MechanicalLoadElem {
                        id: comp.id.clone(),
                        shaft_net: shaft_in,
                        ext_torque_signal: ext_sig,
                        mode,
                        t_const,
                        b_viscous,
                        k_quad,
                    });
                }
                "Inertia" => {
                    let shaft_a = comp
                        .nodes
                        .first()
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    if shaft_a.is_empty() {
                        continue;
                    }
                    let shaft_b = comp
                        .nodes
                        .get(1)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    let j = comp.param_f64(&["j", "J"]).unwrap_or(0.01).max(0.0);
                    let b = comp.param_f64(&["b", "B"]).unwrap_or(0.0).max(0.0);
                    if let Some(ref sb) = shaft_b {
                        net.union_rigid(&shaft_a, sb);
                    }
                    net.inertias.push(InertiaElem {
                        id: comp.id.clone(),
                        shaft_a,
                        shaft_b,
                        j,
                        b,
                    });
                }
                "Gearbox" => {
                    let shaft_in = comp
                        .nodes
                        .first()
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    let shaft_out = comp
                        .nodes
                        .get(1)
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    if shaft_in.is_empty() || shaft_out.is_empty() {
                        continue;
                    }
                    let ratio = comp
                        .param_f64(&["ratio", "Ratio", "n", "N"])
                        .unwrap_or(5.0)
                        .max(1e-6);
                    let efficiency = comp
                        .param_f64(&["efficiency", "Efficiency", "eta"])
                        .unwrap_or(0.95)
                        .clamp(1e-3, 1.0);
                    net.gearboxes.push(GearboxElem {
                        id: comp.id.clone(),
                        shaft_in,
                        shaft_out,
                        ratio,
                        efficiency,
                    });
                }
                _ => {}
            }
        }
        net
    }

    pub fn is_empty(&self) -> bool {
        self.loads.is_empty() && self.inertias.is_empty() && self.gearboxes.is_empty()
    }

    fn find_rigid(&self, name: &str) -> String {
        let mut cur = name.to_string();
        let mut guard = 0;
        while let Some(p) = self.rigid_parent.get(&cur) {
            if p == &cur || guard > 64 {
                break;
            }
            cur = p.clone();
            guard += 1;
        }
        cur
    }

    fn union_rigid(&mut self, a: &str, b: &str) {
        let ra = self.find_rigid(a);
        let rb = self.find_rigid(b);
        if ra != rb {
            self.rigid_parent.insert(rb, ra);
        }
    }

    /// Compute total reflected `(j_ext, b_ext, t_load_ext)` seen at `shaft_net` when rotating at `omega`.
    /// Follows `Inertia` rigid couplings and downstream `Gearbox` stages recursively (cycle-safe).
    pub fn reflected_mechanics(
        &self,
        shaft_net: &str,
        omega: f64,
        signals: &HashMap<String, f64>,
    ) -> (f64, f64, f64) {
        let mut visited = HashSet::new();
        self.reflected_recursive(shaft_net, omega, signals, &mut visited)
    }

    fn reflected_recursive(
        &self,
        shaft_net: &str,
        omega: f64,
        signals: &HashMap<String, f64>,
        visited: &mut HashSet<String>,
    ) -> (f64, f64, f64) {
        let root = self.find_rigid(shaft_net);
        if !visited.insert(root.clone()) {
            return (0.0, 0.0, 0.0);
        }

        let mut j_tot = 0.0;
        let mut b_tot = 0.0;
        let mut t_tot = 0.0;

        for inertia in &self.inertias {
            if self.find_rigid(&inertia.shaft_a) == root {
                j_tot += inertia.j;
                b_tot += inertia.b;
            }
        }
        for load in &self.loads {
            if self.find_rigid(&load.shaft_net) == root {
                t_tot += load.eval_torque(omega, signals);
            }
        }

        // Reflect downstream gearboxes connected to this rigid shaft
        for gb in &self.gearboxes {
            if self.find_rigid(&gb.shaft_in) == root {
                let n = gb.ratio;
                let eta = gb.efficiency;
                let omega_out = omega / n;
                let (j_out, b_out, t_out) =
                    self.reflected_recursive(&gb.shaft_out, omega_out, signals, visited);
                j_tot += j_out / (n * n);
                b_tot += b_out / (eta * n * n);
                t_tot += t_out / (eta * n);
            }
        }

        (j_tot, b_tot, t_tot)
    }

    /// Record a motor's updated shaft state `(omega, theta, torque)` and propagate through
    /// rigidly-coupled `Inertia` nets and downstream `Gearbox` stages.
    pub fn publish_motor_shaft(&mut self, shaft_net: &str, omega: f64, theta: f64, torque: f64) {
        let mut visited = HashSet::new();
        self.propagate_state(shaft_net, omega, theta, torque, &mut visited);
    }

    fn propagate_state(
        &mut self,
        shaft_net: &str,
        omega: f64,
        theta: f64,
        torque: f64,
        visited: &mut HashSet<String>,
    ) {
        let root = self.find_rigid(shaft_net);
        if !visited.insert(root.clone()) {
            return;
        }
        let st = ShaftState {
            omega,
            theta,
            torque,
        };
        self.states.insert(shaft_net.to_string(), st);
        self.states.insert(root.clone(), st);

        // Also populate aliases merged by Inertia two-port elements
        let rigid_aliases: Vec<String> = self
            .inertias
            .iter()
            .filter(|i| self.find_rigid(&i.shaft_a) == root)
            .flat_map(|i| {
                let mut v = vec![i.shaft_a.clone()];
                if let Some(ref b) = i.shaft_b {
                    v.push(b.clone());
                }
                v
            })
            .collect();
        for alias in rigid_aliases {
            self.states.insert(alias, st);
        }

        // Propagate downstream through Gearboxes
        let downstream: Vec<(String, f64, f64)> = self
            .gearboxes
            .iter()
            .filter(|gb| self.find_rigid(&gb.shaft_in) == root)
            .map(|gb| (gb.shaft_out.clone(), gb.ratio, gb.efficiency))
            .collect();
        for (out_net, ratio, eff) in downstream {
            self.propagate_state(
                &out_net,
                omega / ratio,
                theta / ratio,
                torque * ratio * eff,
                visited,
            );
        }
    }

    /// Write all shaft states into the control signal bus for `SpeedTorqueSensor` and `Encoder`.
    pub fn write_to_signals(&self, signals: &mut HashMap<String, f64>) {
        for (net, st) in &self.states {
            signals.insert(format!("__mech.{}.omega", net), st.omega);
            signals.insert(format!("__mech.{}.rpm", net), st.omega * RAD_S_TO_RPM);
            signals.insert(format!("__mech.{}.theta", net), st.theta);
            signals.insert(format!("__mech.{}.torque", net), st.torque);
            signals.insert(net.clone(), st.omega * RAD_S_TO_RPM);
        }
    }
}
