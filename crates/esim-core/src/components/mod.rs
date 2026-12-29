//! Native Rust Component Trait and Electrical Models (Phase 2: Backward Euler + TR-BDF2).

pub mod active;
pub mod mechanical;
pub mod motors;
pub mod passive;
pub mod sources;
pub mod switches;

use crate::solver::mna::{MnaSolution, MnaSystem};
use std::collections::HashMap;

/// TR-BDF2 stage split parameter: `gamma = 2 - sqrt(2) ≈ 0.585786437626905`.
/// Both Stage 1 (Trapezoidal over `gamma * dt`) and Stage 2 (BDF2 over `(1 - gamma) * dt`)
/// share the exact same Jacobian conductance `2 / (gamma * dt)`, enabling LU Cache reuse!
pub const TR_BDF2_GAMMA: f64 = 2.0 - std::f64::consts::SQRT_2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegrationStage {
    BackwardEuler,
    TrBdf2Stage1,
    TrBdf2Stage2,
}

/// Core trait for all native electrical components in `esim-core` (structure.md Section 5).
pub trait Component: Send + Sync {
    /// Component unique identifier (e.g. "R1", "L1", "S1").
    fn id(&self) -> &str;

    /// Stamp linearized companion model into the MNA matrix for Backward Euler.
    fn stamp(&self, mna: &mut MnaSystem, dt: f64, time: f64);

    /// Stamp linearized companion model at `t = 0` initial operating point.
    /// Reactive components override this to enforce exact initial conditions (`v_init`, `i_init`)
    /// without creating a `VOLTAGE_LOOP` singularity when paralleled with a `DCSource`.
    fn stamp_ic(&self, mna: &mut MnaSystem, dt: f64, time: f64) {
        self.stamp(mna, dt, time);
    }

    /// Stamp linearized companion model for a specific integration stage (Backward Euler / TR-BDF2).
    fn stamp_stage(&self, mna: &mut MnaSystem, dt: f64, time: f64, _stage: IntegrationStage) {
        self.stamp(mna, dt, time);
    }

    /// Apply external control-bus signals (e.g. PI/PWM output driving `IdealSwitch.gate`).
    fn apply_control_signals(&mut self, _signals: &HashMap<String, f64>, _time: f64) {}

    /// Return current discrete switching state bit (for LU Cache key) if this component switches.
    fn state_bit(&self, _time: f64) -> Option<bool> {
        None
    }

    /// Check piecewise-linear state (e.g. IdealDiode conduction).
    /// Returns `true` if internal switching state changed and the step should be re-solved.
    fn check_nonlinear_state(&mut self, _solution: &MnaSolution) -> bool {
        false
    }

    /// Commit internal dynamic state after Backward Euler step convergence.
    fn update_state(&mut self, _solution: &MnaSolution, _dt: f64, _time: f64) {}

    /// Commit internal dynamic state for a specific integration stage (Backward Euler / TR-BDF2).
    fn update_stage_state(
        &mut self,
        solution: &MnaSolution,
        dt: f64,
        time: f64,
        _stage: IntegrationStage,
    ) {
        self.update_state(solution, dt, time);
    }

    /// Report next discrete event time (e.g. PWM edge) strictly after `current_time`.
    fn next_event_time(&self, _current_time: f64) -> Option<f64> {
        None
    }

    /// Optional branch/element current probe `(signal_name, value)` e.g. `("L1.i", i_l)`.
    fn current_probe(&self, _solution: &MnaSolution, _dt: f64) -> Option<(String, f32)> {
        None
    }

    /// Optional extra probe signals (e.g. motor `rpm`, `torque_e`, `id`, `iq`, `theta_e`, `ia/ib/ic`).
    fn extra_probes(&self, _solution: &MnaSolution, _dt: f64) -> Vec<(String, f32)> {
        Vec::new()
    }

    /// Snapshot internal state for clean rollback during PWL step halving or TR-BDF2 fallback.
    fn snapshot_state(&self) -> Vec<f64> {
        Vec::new()
    }

    /// Restore internal state previously captured by `snapshot_state`.
    fn restore_state(&mut self, _state: &[f64]) {}

    /// Optional mechanical shaft net name for rotational machines (`DCMotor`, `PMSM`, `InductionMotor`, `BLDC`).
    fn shaft_net(&self) -> Option<&str> {
        None
    }

    /// Apply external reflected rotational mechanics `(j_ext, b_ext, t_load_ext)` from a connected `MechanicalShaftNetwork`.
    fn set_external_mechanics(&mut self, _j_ext: f64, _b_ext: f64, _t_load_ext: f64) {}

    /// Return current mechanical shaft state `(omega_rad_s, theta_mech_rad, torque_nm)` if this is a motor.
    fn mechanical_state(&self) -> Option<(f64, f64, f64)> {
        None
    }
}
