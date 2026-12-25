//! OpenESIM WebAssembly Engine (`esim-wasm`) — Phase 5.
//! Exposes the full `EngineClient` contract (including Raw Binary Little-Endian
//! waveform & FFT buffers matching `tauri_adapter.ts`) for execution inside a Browser Web Worker.

use esim_core::io::{
    export_csv_bytes, load_esim_res_bytes, save_esim_res_bytes, ResultMetadata,
};
use esim_core::linter::{lint_circuit_result, LintDiagnostic, LintResult};
use esim_core::metrics::{compute_fft, compute_metrics_window, decimate_minmax};
use esim_core::schema::CircuitFile;
use esim_core::solver::{run_simulation as core_run_simulation, SimulationResult};
use esim_core::thermal::analyze_thermal;
use serde::Serialize;
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use wasm_bindgen::prelude::*;

const MAX_CACHED_RUNS: usize = 3;

struct StoredRun {
    circuit: Option<CircuitFile>,
    result: SimulationResult,
    signal_aliases: HashMap<String, String>,
    display_signals: Vec<String>,
    t_stop: f64,
    solver: String,
    file_name: String,
}

impl StoredRun {
    fn resolve_signal<'a>(&'a self, name: &str) -> Option<&'a Vec<f32>> {
        if let Some(core_key) = self.signal_aliases.get(name) {
            if let Some(v) = self.result.signals.get(core_key) {
                return Some(v);
            }
        }
        self.result.signals.get(name)
    }
}

#[derive(Default)]
struct WasmRunStore {
    next_id: u64,
    order: VecDeque<String>,
    runs: HashMap<String, StoredRun>,
}

impl WasmRunStore {
    fn insert(&mut self, stored: StoredRun) -> String {
        self.next_id += 1;
        let run_id = format!("wasm-run-{}", self.next_id);
        while self.order.len() >= MAX_CACHED_RUNS {
            if let Some(oldest) = self.order.pop_front() {
                self.runs.remove(&oldest);
            }
        }
        self.order.push_back(run_id.clone());
        self.runs.insert(run_id.clone(), stored);
        run_id
    }

    fn remove(&mut self, run_id: &str) {
        self.runs.remove(run_id);
        self.order.retain(|id| id != run_id);
    }
}

fn store() -> &'static Mutex<WasmRunStore> {
    static STORE: OnceLock<Mutex<WasmRunStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(WasmRunStore::default()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineCapabilities {
    platform: &'static str,
    local_cpp_compiler: bool,
    supports_parquet: bool,
    supports_native_dialog: bool,
    max_threads: usize,
}

#[wasm_bindgen]
pub fn get_capabilities() -> String {
    let caps = EngineCapabilities {
        platform: "web",
        local_cpp_compiler: false,
        supports_parquet: true,
        supports_native_dialog: false,
        max_threads: 1,
    };
    serde_json::to_string(&caps).unwrap_or_else(|_| "{}".to_string())
}

#[wasm_bindgen]
pub fn lint_circuit(circuit_json: &str) -> String {
    let res = match serde_json::from_str::<CircuitFile>(circuit_json) {
        Ok(circuit) => {
            let mut lint = lint_circuit_result(&circuit);
            if circuit.resolved_probe_signals().is_empty() {
                lint.diagnostics.push(LintDiagnostic {
                    code: "NO_PROBES".to_string(),
                    severity: "warning".to_string(),
                    message: "No VoltageProbe or CurrentProbe placed on the schematic.".to_string(),
                    target_type: "global".to_string(),
                    target_id: None,
                    node: None,
                    line: None,
                });
            }
            lint
        }
        Err(err) => LintResult {
            valid: false,
            diagnostics: vec![LintDiagnostic {
                code: "SCHEMA_PARSE_ERROR".to_string(),
                severity: "error".to_string(),
                message: format!("Invalid circuit JSON: {err}"),
                target_type: "global".to_string(),
                target_id: None,
                node: None,
                line: None,
            }],
        },
    };
    serde_json::to_string(&res).unwrap_or_else(|_| r#"{"valid":false,"diagnostics":[]}"#.to_string())
}

#[wasm_bindgen]
pub fn run_simulation(circuit_json: &str) -> Result<String, JsValue> {
    let circuit: CircuitFile = serde_json::from_str(circuit_json)
        .map_err(|e| JsValue::from_str(&format!("Invalid circuit JSON: {e}")))?;

    let result = core_run_simulation(&circuit)
        .map_err(|e| JsValue::from_str(&format!("Simulation failed: {e}")))?;

    let mut signal_aliases: HashMap<String, String> = HashMap::new();
    let mut display_signals: Vec<String> = Vec::new();

    for (label, core_key) in circuit.resolved_probe_signals() {
        if result.signals.contains_key(&core_key) {
            signal_aliases.insert(label.clone(), core_key);
            if !display_signals.contains(&label) {
                display_signals.push(label);
            }
        }
    }
    if display_signals.is_empty() {
        display_signals = result.signals.keys().cloned().collect();
    }

    let warnings = result.warnings.clone();
    let t_stop = circuit.simulation.t_stop;
    let solver = circuit.simulation.solver.clone();
    let signals_out = display_signals.clone();

    let run_id = {
        let mut st = store()
            .lock()
            .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
        st.insert(StoredRun {
            circuit: Some(circuit),
            result,
            signal_aliases,
            display_signals,
            t_stop,
            solver,
            file_name: "simulation.esim.res".to_string(),
        })
    };

    let payload = json!({
        "runId": run_id,
        "signals": signals_out,
        "warnings": warnings,
    });
    serde_json::to_string(&payload).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Raw Binary Little-Endian Waveform Chunk matching `tauri_adapter.ts`:
/// - Bytes 0..4: `point_count` (u32 LE)
/// - Bytes 4..8: `mode_flag` (u32 LE: 0 = raw, 1 = minmax)
/// - Next `point_count * 8` bytes: `time` (f64 LE)
/// - Remaining bytes: `values` (f32 LE: `point_count` for raw, `2 * point_count` for minmax)
#[wasm_bindgen]
pub fn get_waveform_chunk(
    run_id: &str,
    signal: &str,
    t_start: f64,
    t_end: f64,
    pixel_width: usize,
    mode: &str,
) -> Result<Vec<u8>, JsValue> {
    let st = store()
        .lock()
        .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
    let stored = st
        .runs
        .get(run_id)
        .ok_or_else(|| JsValue::from_str(&format!("Unknown runId: {run_id}")))?;
    let values = stored
        .resolve_signal(signal)
        .ok_or_else(|| JsValue::from_str(&format!("Signal '{signal}' not found in run '{run_id}'")))?;

    let (mode_flag, point_count, time_slice, value_slice): (u32, usize, Vec<f64>, Vec<f32>) =
        if mode == "minmax" {
            let chunk = decimate_minmax(
                signal,
                &stored.result.time,
                values,
                t_start,
                t_end,
                pixel_width,
            );
            let flag = if chunk.mode == "minmax" { 1 } else { 0 };
            (flag, chunk.point_count, chunk.time, chunk.values)
        } else {
            let n = stored.result.time.len().min(values.len());
            let i_start = stored.result.time[..n].partition_point(|&t| t < t_start);
            let i_end = stored.result.time[..n].partition_point(|&t| t <= t_end);
            if i_start < i_end {
                let t = stored.result.time[i_start..i_end].to_vec();
                let v = values[i_start..i_end].to_vec();
                let count = t.len();
                (0, count, t, v)
            } else {
                (0, 0, Vec::new(), Vec::new())
            }
        };

    let total_bytes = 8 + time_slice.len() * 8 + value_slice.len() * 4;
    let mut buf = Vec::with_capacity(total_bytes);
    buf.extend_from_slice(&(point_count as u32).to_le_bytes());
    buf.extend_from_slice(&mode_flag.to_le_bytes());
    for t in &time_slice {
        buf.extend_from_slice(&t.to_le_bytes());
    }
    for v in &value_slice {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    Ok(buf)
}

#[wasm_bindgen]
pub fn get_metrics(
    run_id: &str,
    signal: &str,
    t_start: Option<f64>,
    t_end: Option<f64>,
) -> Result<String, JsValue> {
    let st = store()
        .lock()
        .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
    let stored = st
        .runs
        .get(run_id)
        .ok_or_else(|| JsValue::from_str(&format!("Unknown runId: {run_id}")))?;
    let values = stored
        .resolve_signal(signal)
        .ok_or_else(|| JsValue::from_str(&format!("Signal '{signal}' not found in run '{run_id}'")))?;
    let m = compute_metrics_window(&stored.result.time, values, t_start, t_end);
    serde_json::to_string(&m).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Raw Binary Little-Endian FFT Spectrum Buffer matching `tauri_adapter.ts`:
/// - Bytes 0..4: `bin_count` (u32 LE, capped at `max_bins <= 4096`)
/// - Bytes 4..12: `fundamental_hz` (f64 LE)
/// - Bytes 12..20: `thd_pct` (f64 LE)
/// - Next `bin_count * 8` bytes: `frequencies` (f64 LE)
/// - Remaining `bin_count * 4` bytes: `magnitudes` (f32 LE)
#[wasm_bindgen]
pub fn get_fft(
    run_id: &str,
    signal: &str,
    t_start: Option<f64>,
    t_end: Option<f64>,
    max_bins: Option<usize>,
) -> Result<Vec<u8>, JsValue> {
    let st = store()
        .lock()
        .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
    let stored = st
        .runs
        .get(run_id)
        .ok_or_else(|| JsValue::from_str(&format!("Unknown runId: {run_id}")))?;
    let values = stored
        .resolve_signal(signal)
        .ok_or_else(|| JsValue::from_str(&format!("Signal '{signal}' not found in run '{run_id}'")))?;

    let spec = compute_fft(signal, &stored.result.time, values, t_start, t_end);
    let cap = max_bins.unwrap_or(4096).clamp(1, 4096);
    let bin_count = spec.frequencies.len().min(spec.magnitudes.len()).min(cap);

    let total_bytes = 4 + 8 + 8 + bin_count * 8 + bin_count * 4;
    let mut buf = Vec::with_capacity(total_bytes);
    buf.extend_from_slice(&(bin_count as u32).to_le_bytes());
    buf.extend_from_slice(&spec.fundamental_hz.to_le_bytes());
    buf.extend_from_slice(&spec.thd_pct.to_le_bytes());
    for &f in &spec.frequencies[..bin_count] {
        buf.extend_from_slice(&f.to_le_bytes());
    }
    for &m in &spec.magnitudes[..bin_count] {
        buf.extend_from_slice(&m.to_le_bytes());
    }
    Ok(buf)
}

#[wasm_bindgen]
pub fn get_thermal_summary(run_id: &str) -> Result<String, JsValue> {
    let st = store()
        .lock()
        .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
    let stored = st
        .runs
        .get(run_id)
        .ok_or_else(|| JsValue::from_str(&format!("Unknown runId: {run_id}")))?;
    let summary = if let Some(circuit) = &stored.circuit {
        analyze_thermal(circuit, &stored.result, None)
    } else {
        esim_core::thermal::ThermalSummary {
            total_loss_w: 0.0,
            p_in_w: 0.0,
            p_out_w: 0.0,
            efficiency_pct: 0.0,
            devices: Vec::new(),
        }
    };
    serde_json::to_string(&summary).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn export_csv(run_id: &str, signals_json: &str) -> Result<Vec<u8>, JsValue> {
    let req_signals: Vec<String> = serde_json::from_str(signals_json)
        .map_err(|e| JsValue::from_str(&format!("Invalid signals JSON: {e}")))?;
    let st = store()
        .lock()
        .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
    let stored = st
        .runs
        .get(run_id)
        .ok_or_else(|| JsValue::from_str(&format!("Unknown runId: {run_id}")))?;

    let cols: Vec<(&str, &[f32])> = req_signals
        .iter()
        .filter_map(|name| stored.resolve_signal(name).map(|v| (name.as_str(), v.as_slice())))
        .collect();
    Ok(export_csv_bytes(&stored.result.time, &cols))
}

#[wasm_bindgen]
pub fn save_result(run_id: &str) -> Result<Vec<u8>, JsValue> {
    let st = store()
        .lock()
        .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
    let stored = st
        .runs
        .get(run_id)
        .ok_or_else(|| JsValue::from_str(&format!("Unknown runId: {run_id}")))?;

    let mut sim_to_save = stored.result.clone();
    for (display, core_key) in &stored.signal_aliases {
        if !sim_to_save.signals.contains_key(display) {
            if let Some(vals) = stored.result.signals.get(core_key) {
                sim_to_save.signals.insert(display.clone(), vals.clone());
            }
        }
    }
    let meta = ResultMetadata {
        circuit_name: stored.file_name.clone(),
        t_stop: stored.t_stop,
        solver: stored.solver.clone(),
        probes: stored.display_signals.clone(),
        elapsed_ms: stored.result.elapsed_ms,
    };
    save_esim_res_bytes(&sim_to_save, &meta).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn open_result(file_name: &str, bytes: &[u8]) -> Result<String, JsValue> {
    let (sim, meta) = load_esim_res_bytes(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let display_signals: Vec<String> = if meta.probes.is_empty() {
        sim.signals.keys().cloned().collect()
    } else {
        meta.probes
            .iter()
            .filter(|p| sim.signals.contains_key(*p))
            .cloned()
            .collect()
    };
    let t_stop = meta.t_stop;
    let signals_out = display_signals.clone();

    let run_id = {
        let mut st = store()
            .lock()
            .map_err(|_| JsValue::from_str("Failed to lock WASM run store"))?;
        st.insert(StoredRun {
            circuit: None,
            result: sim,
            signal_aliases: HashMap::new(),
            display_signals,
            t_stop,
            solver: meta.solver,
            file_name: file_name.to_string(),
        })
    };

    let payload = json!({
        "runId": run_id,
        "fileName": file_name,
        "signals": signals_out,
        "tStop": t_stop,
    });
    serde_json::to_string(&payload).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn release_run(run_id: &str) {
    if let Ok(mut st) = store().lock() {
        st.remove(run_id);
    }
}
