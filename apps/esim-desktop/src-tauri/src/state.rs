use esim_core::solver::SimulationResult;
use esim_core::thermal::ThermalSummary;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const MAX_CACHED_RUNS: usize = 3;

pub struct StoredRun {
    pub result: SimulationResult,
    /// Maps probe display names (e.g. "V(vout)", "I(L1)") to core signal keys ("vout", "L1.i").
    pub signal_aliases: HashMap<String, String>,
    /// Ordered list of probed signal display names returned to SIMVIEW.
    pub probed_signals: Vec<String>,
    pub circuit_name: String,
    pub solver: String,
    pub t_stop: f64,
    pub thermal: Option<ThermalSummary>,
}

impl StoredRun {
    pub fn resolve_signal<'a>(&'a self, name: &'a str) -> Option<&'a Vec<f32>> {
        let key = self
            .signal_aliases
            .get(name)
            .map(String::as_str)
            .unwrap_or(name);
        self.result.signals.get(key)
    }
}

/// LRU-bounded simulation run store (max `MAX_CACHED_RUNS` recent runs) to prevent RAM bloat.
#[derive(Default)]
pub struct RunCache {
    map: HashMap<String, StoredRun>,
    order: VecDeque<String>,
}

impl RunCache {
    pub fn insert(&mut self, run_id: String, run: StoredRun) {
        self.order.retain(|id| id != &run_id);
        self.map.insert(run_id.clone(), run);
        self.order.push_back(run_id);

        while self.order.len() > MAX_CACHED_RUNS {
            if let Some(evicted) = self.order.pop_front() {
                self.map.remove(&evicted);
            }
        }
    }

    pub fn get(&self, run_id: &str) -> Option<&StoredRun> {
        self.map.get(run_id)
    }

    pub fn remove(&mut self, run_id: &str) -> bool {
        self.order.retain(|id| id != run_id);
        self.map.remove(run_id).is_some()
    }
}

pub struct AppEngineState {
    pub runs: Mutex<RunCache>,
    pub cancel_flags: Mutex<HashMap<String, Arc<AtomicBool>>>,
    run_counter: AtomicU64,
}

impl Default for AppEngineState {
    fn default() -> Self {
        Self {
            runs: Mutex::new(RunCache::default()),
            cancel_flags: Mutex::new(HashMap::new()),
            run_counter: AtomicU64::new(1),
        }
    }
}

impl AppEngineState {
    pub fn next_run_id(&self) -> String {
        let id = self.run_counter.fetch_add(1, Ordering::Relaxed);
        format!("run-{id}")
    }
}
