use crate::linter::LintDiagnostic;
use std::collections::{BTreeMap, HashMap};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SolverError {
    #[error("Linter failed with {0} error(s)")]
    LintFailed(usize),
    #[error("Singular MNA matrix (check floating nodes or shorted voltage sources)")]
    SingularMatrix,
    #[error("Unsupported component type: {0}")]
    UnsupportedComponent(String),
    #[error("Invalid component '{id}': {reason}")]
    InvalidComponent { id: String, reason: String },
    #[error("Control graph error: {0}")]
    ControlError(String),
    #[error("MCU compilation failed with {} error(s)", .0.len())]
    McuCompileFailed(Vec<LintDiagnostic>),
    #[error("Simulation stopped by user")]
    Stopped,
    #[error("Simulation timed out after {0} ms")]
    Timeout(u128),
}

/// Maps node names to matrix indices (`gnd`/`0` -> `None`), and tracks MNA voltage-source branches.
#[derive(Debug, Clone)]
pub struct NodeMap {
    name_to_idx: BTreeMap<String, usize>,
    idx_to_name: Vec<String>,
    num_hidden_nodes: usize,
    num_branches: usize,
}

impl NodeMap {
    pub fn new() -> Self {
        Self {
            name_to_idx: BTreeMap::new(),
            idx_to_name: Vec::new(),
            num_hidden_nodes: 0,
            num_branches: 0,
        }
    }

    pub fn is_ground(name: &str) -> bool {
        name.eq_ignore_ascii_case("gnd") || name == "0"
    }

    pub fn get_or_insert_node(&mut self, name: &str) -> Option<usize> {
        if Self::is_ground(name) {
            return None;
        }
        if let Some(&idx) = self.name_to_idx.get(name) {
            return Some(idx);
        }
        let idx = self.idx_to_name.len();
        self.name_to_idx.insert(name.to_string(), idx);
        self.idx_to_name.push(name.to_string());
        Some(idx)
    }

    /// Allocate an internal anonymous node (placed after named nodes in the MNA vector)
    /// so internal sub-nodes (e.g. `Transformer` winding nodes) do not pollute `signals`.
    pub fn allocate_hidden_node(&mut self) -> usize {
        let idx = self.idx_to_name.len() + self.num_hidden_nodes;
        self.num_hidden_nodes += 1;
        idx
    }

    /// Look up an existing node index without inserting a new node into the MNA matrix.
    /// Returns `None` for ground (`gnd`/`0`) or nodes not present in the circuit.
    pub fn lookup_node(&self, name: &str) -> Option<usize> {
        if Self::is_ground(name) {
            return None;
        }
        self.name_to_idx.get(name).copied()
    }

    pub fn allocate_branch(&mut self) -> usize {
        let idx = self.num_branches;
        self.num_branches += 1;
        idx
    }

    pub fn num_nodes(&self) -> usize {
        self.idx_to_name.len() + self.num_hidden_nodes
    }

    pub fn num_named_nodes(&self) -> usize {
        self.idx_to_name.len()
    }

    pub fn num_branches(&self) -> usize {
        self.num_branches
    }

    pub fn dim(&self) -> usize {
        self.num_nodes() + self.num_branches
    }

    pub fn node_names(&self) -> &[String] {
        &self.idx_to_name
    }
}

impl Default for NodeMap {
    fn default() -> Self {
        Self::new()
    }
}

/// Cached in-place LU factorization (`P * A = L * U`) with partial pivoting.
/// Allows O(n^2) forward/back-substitution when switch states and `dt` are unchanged.
#[derive(Debug, Clone)]
pub struct LuFactorization {
    dim: usize,
    num_nodes: usize,
    lu: Vec<f64>,
    pivots: Vec<usize>,
}

impl LuFactorization {
    /// Solve `A * x = rhs` using the cached LU factors in O(n^2) time.
    pub fn solve_rhs(&self, rhs: &[f64]) -> Result<MnaSolution, SolverError> {
        let n = self.dim;
        if n == 0 {
            return Ok(MnaSolution {
                num_nodes: 0,
                x: Vec::new(),
            });
        }

        // Apply row permutations
        let mut x = vec![0.0; n];
        for i in 0..n {
            x[i] = rhs[self.pivots[i]];
        }

        // Forward substitution: L * y = P * b (unit diagonal L)
        for i in 0..n {
            let mut sum = x[i];
            let row_off = i * n;
            for j in 0..i {
                sum -= self.lu[row_off + j] * x[j];
            }
            x[i] = sum;
        }

        // Back substitution: U * x = y
        for i in (0..n).rev() {
            let mut sum = x[i];
            let row_off = i * n;
            for j in (i + 1)..n {
                sum -= self.lu[row_off + j] * x[j];
            }
            let diag = self.lu[row_off + i];
            x[i] = sum / diag;
            if !x[i].is_finite() {
                return Err(SolverError::SingularMatrix);
            }
        }

        Ok(MnaSolution {
            num_nodes: self.num_nodes,
            x,
        })
    }
}

/// LU Factorization Cache keyed by `(dynamic_switch_bitset, dt_quantized)`.
/// Supports unlimited switches/diodes (> 64) without bitmask overflow.
#[derive(Debug, Default)]
pub struct LuCache {
    entries: HashMap<(Vec<u64>, u64), LuFactorization>,
    pub hits: usize,
    pub misses: usize,
}

impl LuCache {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn quantize_dt(dt: f64) -> u64 {
        // Quantize to 1 ps resolution so tiny floating-point jitter still hits cache
        (dt * 1e12).round().max(0.0) as u64
    }

    pub fn solve_or_factorize(
        &mut self,
        mna: &MnaSystem,
        state_bits: Vec<u64>,
        dt: f64,
    ) -> Result<MnaSolution, SolverError> {
        let key = (state_bits, Self::quantize_dt(dt));
        if let Some(lu) = self.entries.get(&key) {
            self.hits += 1;
            return lu.solve_rhs(&mna.z);
        }
        self.misses += 1;
        let lu = mna.factorize()?;
        let sol = lu.solve_rhs(&mna.z)?;
        // Cap cache size to avoid unbounded growth under variable-step events
        if self.entries.len() >= 1024 {
            self.entries.clear();
        }
        self.entries.insert(key, lu);
        Ok(sol)
    }
}

/// Dense Modified Nodal Analysis (MNA) linear system `A * x = z` with partial-pivoting LU solver.
pub struct MnaSystem {
    num_nodes: usize,
    dim: usize,
    a: Vec<f64>,
    z: Vec<f64>,
}

/// Solution vector from solving `A * x = z`.
#[derive(Debug, Clone)]
pub struct MnaSolution {
    num_nodes: usize,
    x: Vec<f64>,
}

impl MnaSolution {
    pub fn node_voltage(&self, node: Option<usize>) -> f64 {
        match node {
            Some(i) => self.x[i],
            None => 0.0,
        }
    }

    pub fn branch_current(&self, branch_idx: usize) -> f64 {
        self.x[self.num_nodes + branch_idx]
    }
}

impl MnaSystem {
    pub fn new(num_nodes: usize, num_branches: usize) -> Self {
        let dim = num_nodes + num_branches;
        Self {
            num_nodes,
            dim,
            a: vec![0.0; dim * dim],
            z: vec![0.0; dim],
        }
    }

    pub fn clear(&mut self) {
        self.a.fill(0.0);
        self.z.fill(0.0);
    }

    #[inline]
    fn add_a(&mut self, row: usize, col: usize, val: f64) {
        self.a[row * self.dim + col] += val;
    }

    #[inline]
    fn add_z(&mut self, row: usize, val: f64) {
        self.z[row] += val;
    }

    /// Stamp conductance `g` between nodes `n_a` and `n_b`.
    pub fn stamp_conductance(&mut self, n_a: Option<usize>, n_b: Option<usize>, g: f64) {
        if let Some(a) = n_a {
            self.add_a(a, a, g);
        }
        if let Some(b) = n_b {
            self.add_a(b, b, g);
        }
        if let (Some(a), Some(b)) = (n_a, n_b) {
            self.add_a(a, b, -g);
            self.add_a(b, a, -g);
        }
    }

    /// Stamp independent current source `i` flowing from `from` to `to` (leaves `from`, enters `to`).
    pub fn stamp_current_source(&mut self, from: Option<usize>, to: Option<usize>, i: f64) {
        if let Some(f) = from {
            self.add_z(f, -i);
        }
        if let Some(t) = to {
            self.add_z(t, i);
        }
    }

    /// Stamp independent voltage source `v = v(pos) - v(neg)` with MNA branch index `branch_idx`.
    pub fn stamp_voltage_source(
        &mut self,
        pos: Option<usize>,
        neg: Option<usize>,
        branch_idx: usize,
        v: f64,
    ) {
        let row = self.num_nodes + branch_idx;
        if let Some(p) = pos {
            self.add_a(p, row, 1.0);
            self.add_a(row, p, 1.0);
        }
        if let Some(n) = neg {
            self.add_a(n, row, -1.0);
            self.add_a(row, n, -1.0);
        }
        self.add_z(row, v);
    }

    /// Stamp an ideal 2-winding transformer constraint:
    /// `(v(p1) - v(p2)) - n * (v(s1) - v(s2)) = 0`
    /// with primary branch current `i_t` and secondary branch current `-n * i_t`.
    pub fn stamp_transformer(
        &mut self,
        p1: Option<usize>,
        p2: Option<usize>,
        s1: Option<usize>,
        s2: Option<usize>,
        branch_idx: usize,
        n: f64,
    ) {
        let row = self.num_nodes + branch_idx;
        if let Some(p) = p1 {
            self.add_a(p, row, 1.0);
            self.add_a(row, p, 1.0);
        }
        if let Some(p) = p2 {
            self.add_a(p, row, -1.0);
            self.add_a(row, p, -1.0);
        }
        if let Some(s) = s1 {
            self.add_a(s, row, -n);
            self.add_a(row, s, -n);
        }
        if let Some(s) = s2 {
            self.add_a(s, row, n);
            self.add_a(row, s, n);
        }
    }

    /// Stamp a Voltage-Controlled Voltage Source (VCVS) with output resistance `r_out`:
    /// `(v(out_p) - v(out_n)) - gain * (v(ctrl_p) - v(ctrl_n)) + r_out * i_branch = 0`.
    #[allow(clippy::too_many_arguments)]
    pub fn stamp_vcvs(
        &mut self,
        out_p: Option<usize>,
        out_n: Option<usize>,
        ctrl_p: Option<usize>,
        ctrl_n: Option<usize>,
        branch_idx: usize,
        gain: f64,
        r_out: f64,
    ) {
        let row = self.num_nodes + branch_idx;
        if let Some(p) = out_p {
            self.add_a(p, row, 1.0);
            self.add_a(row, p, 1.0);
        }
        if let Some(n) = out_n {
            self.add_a(n, row, -1.0);
            self.add_a(row, n, -1.0);
        }
        if let Some(cp) = ctrl_p {
            self.add_a(row, cp, -gain);
        }
        if let Some(cn) = ctrl_n {
            self.add_a(row, cn, gain);
        }
        if r_out != 0.0 {
            self.add_a(row, row, r_out);
        }
    }

    /// Add constant RHS voltage value to an MNA branch row (e.g. OpAmp saturated rail).
    pub fn stamp_branch_rhs(&mut self, branch_idx: usize, v: f64) {
        let row = self.num_nodes + branch_idx;
        self.add_z(row, v);
    }

    /// Factorize `A` into `P * A = L * U` with partial pivoting.
    pub fn factorize(&self) -> Result<LuFactorization, SolverError> {
        let n = self.dim;
        if n == 0 {
            return Ok(LuFactorization {
                dim: 0,
                num_nodes: 0,
                lu: Vec::new(),
                pivots: Vec::new(),
            });
        }

        let mut lu = self.a.clone();
        let mut pivots: Vec<usize> = (0..n).collect();

        for k in 0..n {
            let mut pivot_row = k;
            let mut pivot_abs = lu[k * n + k].abs();
            for r in (k + 1)..n {
                let val = lu[r * n + k].abs();
                if val > pivot_abs {
                    pivot_abs = val;
                    pivot_row = r;
                }
            }

            if pivot_abs < 1e-18 || !pivot_abs.is_finite() {
                return Err(SolverError::SingularMatrix);
            }

            if pivot_row != k {
                for c in 0..n {
                    lu.swap(k * n + c, pivot_row * n + c);
                }
                pivots.swap(k, pivot_row);
            }

            let pivot = lu[k * n + k];
            for r in (k + 1)..n {
                let factor = lu[r * n + k] / pivot;
                lu[r * n + k] = factor;
                if factor == 0.0 {
                    continue;
                }
                for c in (k + 1)..n {
                    lu[r * n + c] -= factor * lu[k * n + c];
                }
            }
        }

        Ok(LuFactorization {
            dim: n,
            num_nodes: self.num_nodes,
            lu,
            pivots,
        })
    }

    /// Solve `A * x = z` directly without caching.
    pub fn solve(&self) -> Result<MnaSolution, SolverError> {
        let lu = self.factorize()?;
        lu.solve_rhs(&self.z)
    }
}
