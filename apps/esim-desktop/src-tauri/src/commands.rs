use crate::state::{AppEngineState, StoredRun};
use esim_core::io::export_csv_bytes;
use esim_core::io::result_file::{load_esim_res, save_esim_res, ResultMetadata};
use esim_core::library::{
    list_library_parts as core_list_library_parts, load_library_part as core_load_library_part,
    LibraryPart,
};
use esim_core::linter::{lint_circuit_result_with_base_dir, LintDiagnostic, LintResult};
use esim_core::mcu::comm::SerialLogEntry;
use esim_core::mcu::compiler::find_cpp_compiler;
use esim_core::metrics::{compute_fft, compute_metrics_window, decimate_minmax, SignalMetrics};
use esim_core::schema::CircuitFile;
use esim_core::solver::mna::SolverError;
use esim_core::solver::{run_simulation_with_options, RunOptions};
use esim_core::thermal::{analyze_thermal, ThermalSummary};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Component, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCapabilities {
    pub platform: String,
    pub local_cpp_compiler: bool,
    pub supports_parquet: bool,
    pub supports_native_dialog: bool,
    pub max_threads: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSimulationResponse {
    pub run_id: String,
    pub signals: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveformQuery {
    pub run_id: String,
    pub signal: String,
    pub t_start: f64,
    pub t_end: f64,
    pub pixel_width: usize,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedResultInfo {
    pub run_id: String,
    pub file_name: String,
    pub signals: Vec<String>,
    pub t_stop: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutosaveEntry {
    pub doc_id: String,
    pub circuit_json: String,
}

const READ_TEXT_EXTS: &[&str] = &["json", "csv", "cpp", "c", "h", "ino"];
const WRITE_TEXT_EXTS: &[&str] = &["json", "csv", "svg", "cpp", "c", "h", "ino"];
const WRITE_BINARY_EXTS: &[&str] = &["png", "res", "csv", "svg"];
const RESULT_FILE_EXTS: &[&str] = &["res"];
const CSV_FILE_EXTS: &[&str] = &["csv"];
const FIRMWARE_EXTS: &[&str] = &["cpp", "c", "h", "ino"];
const VSCODE_EXTS: &[&str] = &["cpp", "c", "h", "ino", "json"];

/// Locate the repository `examples/` directory as a fallback base_dir when running built-in examples.
fn default_examples_dir() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir() {
        let candidate = cwd.join("examples");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            let candidate = ancestor.join("examples");
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Locate the repository `library/` directory for Power Library JSON parts.
fn default_library_dir() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir() {
        let candidate = cwd.join("library");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            let candidate = ancestor.join("library");
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    // Compile-time fallback for unit tests running from `apps/esim-desktop/src-tauri`
    let manifest_candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("library");
    if manifest_candidate.is_dir() {
        return Some(manifest_candidate);
    }
    None
}

fn resolve_base_dir(base_dir: Option<&str>) -> Option<PathBuf> {
    if let Some(dir) = base_dir {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    default_examples_dir()
}

fn firmware_template(board: &str) -> &'static str {
    if board.trim().to_ascii_lowercase().starts_with("stm32") {
        r#"#include "stm32_hal.h"
#include <cstdio>

static float integral = 0.0f;
static uint32_t tick_count = 0;

void app_init(void) {
    htim1.Init.Period = 1000;
    htim1.Init.FrequencyHz = 20000.0;
    __HAL_TIM_SET_COMPARE(&htim1, TIM_CHANNEL_2, 500);
    const char* msg = "STM32F103 MCU SIL initialized";
    HAL_UART_Transmit(&huart1, reinterpret_cast<const uint8_t*>(msg),
                      static_cast<uint16_t>(std::strlen(msg)), 10);
}

void HAL_TIM_PeriodElapsedCallback(TIM_HandleTypeDef* htim) {
    (void)htim;
    // NOTE: Example scaling assumes a 10:1 voltage divider on ADC (3.3V * 10 = 33V full-scale)
    // and fixed control ISR period dt = 50us (20 kHz). Adjust for your actual hardware/tick_hz.
    uint32_t raw_adc = HAL_ADC_GetValue(&hadc1);
    float vout = (static_cast<float>(raw_adc) / 4095.0f) * 3.3f * 10.0f;
    float err = 12.0f - vout;
    integral += err * 0.00005f;
    float duty = 0.02f * err + 18.0f * integral;
    if (duty < 0.05f) duty = 0.05f;
    if (duty > 0.95f) duty = 0.95f;
    __HAL_TIM_SET_COMPARE(&htim1, TIM_CHANNEL_2,
                          static_cast<uint32_t>(duty * htim1.Init.Period));

    if (++tick_count % 200 == 0) {
        char buf[64];
        std::snprintf(buf, sizeof(buf), "Vout=%.2fV Duty=%.3f", vout, duty);
        HAL_UART_Transmit(&huart1, reinterpret_cast<const uint8_t*>(buf),
                          static_cast<uint16_t>(std::strlen(buf)), 10);
    }
}
"#
    } else {
        r#"#include <Arduino.h>

static float integral = 0.0f;
static unsigned long tick_count = 0;

void setup() {
    Serial.begin(115200);
    pinMode(9, OUTPUT);
    Serial.println("Arduino MCU SIL initialized");
}

void loop() {
    int adc = analogRead(A0);
    float vout = (adc / 1023.0f) * 24.0f;
    float err = 12.0f - vout;
    integral += err * 0.00005f;
    float duty = 0.02f * err + 18.0f * integral;
    if (duty < 0.05f) duty = 0.05f;
    if (duty > 0.95f) duty = 0.95f;
    analogWrite(9, (int)(duty * 255.0f));

    if (++tick_count % 200 == 0) {
        Serial.print("Vout=");
        Serial.print(vout);
        Serial.print("V Duty=");
        Serial.println(duty);
    }
}
"#
    }
}

/// Validates that `path_str` is non-empty, contains no parent-directory (`..`) traversal,
/// and ends with one of `allowed_exts` (case-insensitive, without leading dot).
pub fn validate_allowed_path(path_str: &str, allowed_exts: &[&str]) -> Result<PathBuf, String> {
    let trimmed = path_str.trim();
    if trimmed.is_empty() {
        return Err("File path cannot be empty.".to_string());
    }
    if trimmed.contains('\0') {
        return Err("File path contains an invalid null byte.".to_string());
    }

    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!(
                "Path traversal ('..') is not allowed in file path: '{path_str}'"
            ));
        }
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .ok_or_else(|| {
            format!(
                "File path '{path_str}' must have an allowed extension ({}).",
                allowed_exts.join(", ")
            )
        })?;

    if !allowed_exts.iter().any(|allowed| *allowed == ext) {
        return Err(format!(
            "Disallowed file extension '.{ext}' for path '{path_str}'. Allowed extensions: {}.",
            allowed_exts.join(", ")
        ));
    }

    Ok(path)
}

#[tauri::command]
pub async fn get_capabilities() -> Result<EngineCapabilities, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let local_cpp_compiler = find_cpp_compiler().is_some();
        let max_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        EngineCapabilities {
            platform: "desktop".to_string(),
            local_cpp_compiler,
            supports_parquet: true,
            supports_native_dialog: true,
            max_threads,
        }
    })
    .await
    .map_err(|e| format!("Failed to probe engine capabilities: {e}"))
}

#[tauri::command]
pub fn lint_circuit(circuit_json: String, base_dir: Option<String>) -> LintResult {
    let effective_base = resolve_base_dir(base_dir.as_deref());
    match serde_json::from_str::<CircuitFile>(&circuit_json) {
        Ok(circuit) => {
            let mut result = lint_circuit_result_with_base_dir(&circuit, effective_base.as_deref());
            if circuit.resolved_probe_signals().is_empty() {
                result.diagnostics.push(LintDiagnostic {
                    code: "NO_PROBES".to_string(),
                    severity: "warning".to_string(),
                    message: "No VoltageProbe or CurrentProbe placed on the schematic. Place a V-Probe or I-Probe to view waveforms in SIMVIEW.".to_string(),
                    target_type: "global".to_string(),
                    target_id: None,
                    node: None,
                    line: None,
                });
            }
            result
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
    }
}

fn register_cancel_flag(
    state: &AppEngineState,
    run_id: &str,
) -> Result<Arc<AtomicBool>, String> {
    let mut flags = state
        .cancel_flags
        .lock()
        .map_err(|_| "Failed to lock cancel_flags".to_string())?;
    if flags.contains_key(run_id) {
        return Err(format!(
            "Simulation with runId '{run_id}' is already running."
        ));
    }
    let stop_flag = Arc::new(AtomicBool::new(false));
    flags.insert(run_id.to_string(), stop_flag.clone());
    Ok(stop_flag)
}

#[tauri::command]
pub async fn run_simulation(
    circuit_json: String,
    base_dir: Option<String>,
    run_id: Option<String>,
    state: State<'_, AppEngineState>,
) -> Result<RunSimulationResponse, String> {
    let circuit: CircuitFile = serde_json::from_str(&circuit_json)
        .map_err(|e| format!("Failed to parse circuit JSON: {e}"))?;

    let probe_pairs = circuit.resolved_probe_signals();
    let solver_name = circuit.simulation.solver.clone();
    let t_stop = circuit.simulation.t_stop;
    let effective_base = resolve_base_dir(base_dir.as_deref());

    let run_id = run_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| state.next_run_id());
    let stop_flag = register_cancel_flag(&state, &run_id)?;

    let options = RunOptions {
        stop_flag: Some(stop_flag),
        timeout: Some(Duration::from_secs(30)),
        use_lu_cache: true,
        base_dir: effective_base,
    };

    let lib_dir = default_library_dir();
    let sim_res = tauri::async_runtime::spawn_blocking(move || {
        let res = run_simulation_with_options(&circuit, &options)?;
        let thermal = analyze_thermal(&circuit, &res, lib_dir.as_deref());
        Ok::<(esim_core::solver::SimulationResult, ThermalSummary), SolverError>((res, thermal))
    })
    .await
    .map_err(|e| format!("Simulation worker thread panicked: {e}"))?;

    if let Ok(mut flags) = state.cancel_flags.lock() {
        flags.remove(&run_id);
    }

    let (result, thermal) = match sim_res {
        Ok(pair) => pair,
        Err(SolverError::McuCompileFailed(diags)) => {
            let payload = serde_json::to_string(&diags).unwrap_or_else(|_| "[]".to_string());
            return Err(format!("MCU_COMPILE_DIAGNOSTICS:{payload}"));
        }
        Err(e) => return Err(format!("Simulation failed: {e}")),
    };

    // Return ONLY signals measured by placed V-Probe / I-Probe (or probes[])
    let mut signals: Vec<String> = Vec::with_capacity(probe_pairs.len());
    let mut signal_aliases: HashMap<String, String> = HashMap::with_capacity(probe_pairs.len());
    for (display_name, core_key) in probe_pairs {
        if result.signals.contains_key(&core_key) {
            signal_aliases.insert(display_name.clone(), core_key);
            signals.push(display_name);
        }
    }

    let actual_t_stop = result.time.last().copied().unwrap_or(t_stop);
    let warnings = result.warnings.clone();

    {
        let mut runs = state
            .runs
            .lock()
            .map_err(|_| "Failed to lock runs store".to_string())?;
        runs.insert(
            run_id.clone(),
            StoredRun {
                result,
                signal_aliases,
                probed_signals: signals.clone(),
                circuit_name: "schematic.esim.json".to_string(),
                solver: solver_name,
                t_stop: actual_t_stop,
                thermal: Some(thermal),
            },
        );
    }

    Ok(RunSimulationResponse {
        run_id,
        signals,
        warnings,
    })
}

#[tauri::command]
pub fn stop_simulation(run_id: String, state: State<'_, AppEngineState>) -> Result<(), String> {
    let flags = state
        .cancel_flags
        .lock()
        .map_err(|_| "Failed to lock cancel_flags".to_string())?;
    if let Some(flag) = flags.get(&run_id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// Binary Data Contract (Little-Endian):
/// - Bytes 0..4: `point_count` (u32 LE)
/// - Bytes 4..8: `mode_flag` (u32 LE: 1 = "minmax", 0 = "raw")
/// - Next `point_count * 8` bytes: `time` (`f64` LE)
/// - Remaining bytes: `values` (`f32` LE; `point_count * 2` entries for minmax, `point_count` for raw)
#[tauri::command]
pub fn get_waveform_chunk(
    query: WaveformQuery,
    state: State<'_, AppEngineState>,
) -> Result<Response, String> {
    let runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    let stored = runs
        .get(&query.run_id)
        .ok_or_else(|| format!("Unknown runId: {}", query.run_id))?;
    let values = stored
        .resolve_signal(&query.signal)
        .ok_or_else(|| format!("Signal '{}' not found in run '{}'", query.signal, query.run_id))?;
    let sim = &stored.result;

    let (mode_flag, point_count, time_slice, value_slice): (u32, usize, Vec<f64>, Vec<f32>) =
        if query.mode == "minmax" {
            let chunk = decimate_minmax(
                &query.signal,
                &sim.time,
                values,
                query.t_start,
                query.t_end,
                query.pixel_width.max(1),
            );
            let flag = if chunk.mode == "minmax" { 1 } else { 0 };
            (flag, chunk.point_count, chunk.time, chunk.values)
        } else {
            let n = sim.time.len().min(values.len());
            let i_start = sim.time[..n].partition_point(|&t| t < query.t_start);
            let i_end = sim.time[..n].partition_point(|&t| t <= query.t_end);
            if i_start < i_end {
                let t = sim.time[i_start..i_end].to_vec();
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

    Ok(Response::new(buf))
}

#[tauri::command]
pub fn get_metrics(
    run_id: String,
    signal: String,
    t_start: Option<f64>,
    t_end: Option<f64>,
    state: State<'_, AppEngineState>,
) -> Result<SignalMetrics, String> {
    let runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    let stored = runs
        .get(&run_id)
        .ok_or_else(|| format!("Unknown runId: {run_id}"))?;
    let values = stored
        .resolve_signal(&signal)
        .ok_or_else(|| format!("Signal '{signal}' not found in run '{run_id}'"))?;

    Ok(compute_metrics_window(&stored.result.time, values, t_start, t_end))
}

/// Raw Binary Little-Endian FFT Spectrum Buffer:
/// - Bytes 0..4: `bin_count` (u32 LE, capped at `max_bins <= 4096`)
/// - Bytes 4..12: `fundamental_hz` (f64 LE)
/// - Bytes 12..20: `thd_pct` (f64 LE)
/// - Next `bin_count * 8` bytes: `frequencies` (f64 LE)
/// - Remaining `bin_count * 4` bytes: `magnitudes` (f32 LE)
#[tauri::command]
pub fn get_fft(
    run_id: String,
    signal: String,
    t_start: Option<f64>,
    t_end: Option<f64>,
    max_bins: Option<usize>,
    state: State<'_, AppEngineState>,
) -> Result<Response, String> {
    let runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    let stored = runs
        .get(&run_id)
        .ok_or_else(|| format!("Unknown runId: {run_id}"))?;
    let values = stored
        .resolve_signal(&signal)
        .ok_or_else(|| format!("Signal '{signal}' not found in run '{run_id}'"))?;

    let spec = compute_fft(&signal, &stored.result.time, values, t_start, t_end);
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

    Ok(Response::new(buf))
}

#[tauri::command]
pub fn get_thermal_summary(
    run_id: String,
    state: State<'_, AppEngineState>,
) -> Result<Option<ThermalSummary>, String> {
    let runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    let stored = runs
        .get(&run_id)
        .ok_or_else(|| format!("Unknown runId: {run_id}"))?;
    Ok(stored.thermal.clone())
}

#[tauri::command]
pub fn get_serial_logs(
    run_id: String,
    state: State<'_, AppEngineState>,
) -> Result<Vec<SerialLogEntry>, String> {
    let runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    let stored = runs
        .get(&run_id)
        .ok_or_else(|| format!("Unknown runId: {run_id}"))?;
    Ok(stored.result.serial_logs.clone())
}

#[tauri::command]
pub fn create_firmware_file(
    rel_path: String,
    board: String,
    base_dir: Option<String>,
) -> Result<String, String> {
    let validated = validate_allowed_path(&rel_path, FIRMWARE_EXTS)?;
    let full_path = if validated.is_absolute() {
        validated
    } else if let Some(dir) = resolve_base_dir(base_dir.as_deref()) {
        dir.join(validated)
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(validated)
    };

    if let Some(parent) = full_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create firmware directory: {e}"))?;
    }

    if !full_path.exists() {
        std::fs::write(&full_path, firmware_template(&board))
            .map_err(|e| format!("Failed to write firmware template: {e}"))?;
    }

    Ok(full_path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn open_in_vscode(file_path: String, base_dir: Option<String>) -> Result<(), String> {
    let validated = validate_allowed_path(&file_path, VSCODE_EXTS)?;
    let resolved = if validated.is_absolute() {
        validated
    } else if let Some(dir) = resolve_base_dir(base_dir.as_deref()) {
        dir.join(validated)
    } else {
        validated
    };

    let target_str = resolved.to_string_lossy().to_string();
    let spawn_res = if cfg!(windows) {
        Command::new("cmd")
            .args(["/C", "code", &target_str])
            .spawn()
    } else {
        Command::new("code").arg(&target_str).spawn()
    };

    spawn_res.map_err(|e| {
        format!(
            "Failed to launch VS Code ('code' command not found in PATH or failed to start): {e}"
        )
    })?;
    Ok(())
}

#[tauri::command]
pub fn release_run(run_id: String, state: State<'_, AppEngineState>) -> Result<(), String> {
    let mut runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    runs.remove(&run_id);
    Ok(())
}

#[tauri::command]
pub fn save_result(
    run_id: String,
    output_path: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    let stored = runs
        .get(&run_id)
        .ok_or_else(|| format!("Unknown runId: {run_id}"))?;

    // Save probed display-named signals alongside raw signals in SimulationResult
    let mut sim_to_save = stored.result.clone();
    for (display, core_key) in &stored.signal_aliases {
        if !sim_to_save.signals.contains_key(display) {
            if let Some(vals) = stored.result.signals.get(core_key) {
                sim_to_save.signals.insert(display.clone(), vals.clone());
            }
        }
    }

    let metadata = ResultMetadata {
        circuit_name: stored.circuit_name.clone(),
        t_stop: stored.t_stop,
        solver: stored.solver.clone(),
        probes: stored.probed_signals.clone(),
        elapsed_ms: stored.result.elapsed_ms,
    };

    let validated_path = validate_allowed_path(&output_path, RESULT_FILE_EXTS)?;
    save_esim_res(&validated_path, &sim_to_save, &metadata)
        .map_err(|e| format!("Failed to save .esim.res to '{output_path}': {e}"))
}

#[tauri::command]
pub fn open_result(
    input_path: String,
    state: State<'_, AppEngineState>,
) -> Result<OpenedResultInfo, String> {
    let path = validate_allowed_path(&input_path, RESULT_FILE_EXTS)?;
    let (sim, metadata) = load_esim_res(&path)
        .map_err(|e| format!("Failed to open .esim.res '{input_path}': {e}"))?;

    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "result.esim.res".to_string());

    let signals: Vec<String> = if !metadata.probes.is_empty() {
        metadata
            .probes
            .iter()
            .filter(|p| sim.signals.contains_key(*p))
            .cloned()
            .collect()
    } else {
        sim.signals.keys().cloned().collect()
    };

    let t_stop = sim.time.last().copied().unwrap_or(metadata.t_stop);
    let run_id = state.next_run_id();

    {
        let mut runs = state
            .runs
            .lock()
            .map_err(|_| "Failed to lock runs store".to_string())?;
        runs.insert(
            run_id.clone(),
            StoredRun {
                result: sim,
                signal_aliases: HashMap::new(),
                probed_signals: signals.clone(),
                circuit_name: metadata.circuit_name,
                solver: metadata.solver,
                t_stop,
                thermal: None,
            },
        );
    }

    Ok(OpenedResultInfo {
        run_id,
        file_name,
        signals,
        t_stop,
    })
}

#[tauri::command]
pub fn export_csv(
    run_id: String,
    signals: Vec<String>,
    output_path: Option<String>,
    state: State<'_, AppEngineState>,
) -> Result<Vec<u8>, String> {
    let runs = state
        .runs
        .lock()
        .map_err(|_| "Failed to lock runs store".to_string())?;
    let stored = runs
        .get(&run_id)
        .ok_or_else(|| format!("Unknown runId: {run_id}"))?;

    let target_names: Vec<String> = if !signals.is_empty() {
        signals
    } else if !stored.probed_signals.is_empty() {
        stored.probed_signals.clone()
    } else {
        stored.result.signals.keys().cloned().collect()
    };

    let mut pairs: Vec<(&str, &[f32])> = Vec::with_capacity(target_names.len());
    for name in &target_names {
        if let Some(vals) = stored.resolve_signal(name) {
            pairs.push((name.as_str(), vals.as_slice()));
        }
    }

    let bytes = export_csv_bytes(&stored.result.time, &pairs);
    if let Some(path) = output_path {
        let validated = validate_allowed_path(&path, CSV_FILE_EXTS)?;
        std::fs::write(&validated, &bytes)
            .map_err(|e| format!("Failed to write CSV to '{path}': {e}"))?;
        return Ok(Vec::new());
    }

    Ok(bytes)
}

fn sanitize_doc_id(doc_id: &str) -> String {
    doc_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

#[tauri::command]
pub fn autosave_write(
    doc_id: String,
    circuit_json: String,
    app: AppHandle,
) -> Result<(), String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?;
    let dir = base.join("autosave");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create autosave directory: {e}"))?;
    let file_path = dir.join(format!("{}.esim.json", sanitize_doc_id(&doc_id)));
    std::fs::write(&file_path, circuit_json)
        .map_err(|e| format!("Failed to write autosave file: {e}"))
}

#[tauri::command]
pub fn autosave_load_all(app: AppHandle) -> Result<Vec<AutosaveEntry>, String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?;
    let dir = base.join("autosave");
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut entries = Vec::new();
    let read_dir = std::fs::read_dir(&dir)
        .map_err(|e| format!("Failed to read autosave directory: {e}"))?;
    for item in read_dir.flatten() {
        let path = item.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(content) = std::fs::read_to_string(&path) {
                let stem = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                let doc_id = stem
                    .strip_suffix(".esim.json")
                    .unwrap_or(&stem)
                    .to_string();
                entries.push(AutosaveEntry {
                    doc_id,
                    circuit_json: content,
                });
            }
        }
    }
    Ok(entries)
}

#[tauri::command]
pub fn autosave_clear(doc_id: Option<String>, app: AppHandle) -> Result<(), String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?;
    let dir = base.join("autosave");
    if !dir.exists() {
        return Ok(());
    }

    if let Some(id) = doc_id {
        let file_path = dir.join(format!("{}.esim.json", sanitize_doc_id(&id)));
        if file_path.exists() {
            std::fs::remove_file(&file_path)
                .map_err(|e| format!("Failed to remove autosave file: {e}"))?;
        }
    } else {
        let read_dir = std::fs::read_dir(&dir)
            .map_err(|e| format!("Failed to read autosave directory: {e}"))?;
        for item in read_dir.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    Ok(())
}

fn list_library_parts_sync() -> Result<Vec<LibraryPart>, String> {
    let dir = default_library_dir()
        .ok_or_else(|| "Power component library directory ('library/') not found.".to_string())?;
    core_list_library_parts(&dir)
}

#[tauri::command]
pub async fn list_library_parts() -> Result<Vec<LibraryPart>, String> {
    tauri::async_runtime::spawn_blocking(list_library_parts_sync)
        .await
        .map_err(|e| format!("Failed to scan library directory: {e}"))?
}

#[tauri::command]
pub fn load_library_part(part_id: String) -> Result<LibraryPart, String> {
    let dir = default_library_dir()
        .ok_or_else(|| "Power component library directory ('library/') not found.".to_string())?;
    core_load_library_part(&dir, &part_id)
}

fn expand_sweep_cases(spec: &serde_json::Value) -> Result<Vec<serde_json::Map<String, serde_json::Value>>, String> {
    if let Some(arr) = spec.as_array() {
        return arr
            .iter()
            .map(|v| {
                v.as_object()
                    .cloned()
                    .ok_or_else(|| "Each sweep case must be a JSON object.".to_string())
            })
            .collect();
    }
    if let Some(obj) = spec.as_object() {
        if let Some(cases) = obj.get("cases").and_then(|v| v.as_array()) {
            return cases
                .iter()
                .map(|v| {
                    v.as_object()
                        .cloned()
                        .ok_or_else(|| "Each entry in 'cases' must be a JSON object.".to_string())
                })
                .collect();
        }
        if let Some(params) = obj.get("params").and_then(|v| v.as_object()) {
            let mut acc: Vec<serde_json::Map<String, serde_json::Value>> =
                vec![serde_json::Map::new()];
            for (k, vals) in params {
                let list = vals
                    .as_array()
                    .ok_or_else(|| format!("Sweep parameter '{k}' must be an array of values."))?;
                let mut next = Vec::with_capacity(acc.len() * list.len().max(1));
                for base in &acc {
                    for val in list {
                        let mut m = base.clone();
                        m.insert(k.clone(), val.clone());
                        next.push(m);
                    }
                }
                acc = next;
            }
            return Ok(acc);
        }
    }
    Err("Invalid sweep_spec_json: expected array of cases, { \"cases\": [...] }, or { \"params\": {...} }.".to_string())
}

fn execute_batch_sweep(
    circuit_json: &str,
    sweep_spec_json: &str,
    threads: Option<usize>,
) -> Result<serde_json::Value, String> {
    let base_circuit: CircuitFile = serde_json::from_str(circuit_json)
        .map_err(|e| format!("Failed to parse circuit JSON: {e}"))?;
    let spec: serde_json::Value = serde_json::from_str(sweep_spec_json)
        .map_err(|e| format!("Failed to parse sweep spec JSON: {e}"))?;
    let cases = expand_sweep_cases(&spec)?;

    let avail = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let num_threads = threads.unwrap_or(avail).clamp(1, avail.max(1)).min(cases.len().max(1));
    let started = std::time::Instant::now();

    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let results_mutex: std::sync::Mutex<Vec<(usize, serde_json::Value)>> =
        std::sync::Mutex::new(Vec::with_capacity(cases.len()));

    std::thread::scope(|s| {
        for _ in 0..num_threads {
            let base_ref = &base_circuit;
            let cases_ref = &cases;
            let idx_ref = &next_idx;
            let res_ref = &results_mutex;
            s.spawn(move || {
                loop {
                    let i = idx_ref.fetch_add(1, Ordering::Relaxed);
                    if i >= cases_ref.len() {
                        break;
                    }
                    let case_map = &cases_ref[i];
                    let mut c = base_ref.clone();
                    let mut apply_err: Option<String> = None;
                    for (key, val) in case_map {
                        let num = val.as_f64().or_else(|| {
                            val.as_str()
                                .and_then(|s| esim_core::schema::parse_engineering_value(s).ok())
                        });
                        let Some(v) = num else {
                            apply_err = Some(format!("Non-numeric sweep value for '{key}'"));
                            break;
                        };
                        if let Some((comp_id, param)) = key.split_once('.') {
                            if let Err(e) = c.set_component_param(comp_id, param, v) {
                                apply_err = Some(e);
                                break;
                            }
                        } else {
                            apply_err = Some(format!("Sweep key '{key}' must be 'CompId.param'"));
                            break;
                        }
                    }

                    let entry = if let Some(err) = apply_err {
                        serde_json::json!({ "index": i, "params": case_map, "ok": false, "error": err })
                    } else {
                        let probe_pairs = c.resolved_probe_signals();
                        match run_simulation_with_options(&c, &RunOptions::default()) {
                            Ok(sim) => {
                                let mut metrics = serde_json::Map::new();
                                for (disp, core_key) in probe_pairs {
                                    if let Some(vals) = sim.signals.get(&core_key) {
                                        let m = compute_metrics_window(&sim.time, vals, None, None);
                                        if let Ok(mv) = serde_json::to_value(m) {
                                            metrics.insert(disp, mv);
                                        }
                                    }
                                }
                                serde_json::json!({
                                    "index": i,
                                    "params": case_map,
                                    "ok": true,
                                    "pointCount": sim.time.len(),
                                    "metrics": metrics,
                                })
                            }
                            Err(e) => serde_json::json!({
                                "index": i,
                                "params": case_map,
                                "ok": false,
                                "error": e.to_string(),
                            }),
                        }
                    };

                    if let Ok(mut guard) = res_ref.lock() {
                        guard.push((i, entry));
                    }
                }
            });
        }
    });

    let mut pairs = results_mutex
        .into_inner()
        .map_err(|_| "Sweep results lock poisoned".to_string())?;
    pairs.sort_by_key(|(idx, _)| *idx);
    let results: Vec<serde_json::Value> = pairs.into_iter().map(|(_, v)| v).collect();
    let succeeded = results
        .iter()
        .filter(|r| r.get("ok").and_then(|b| b.as_bool()) == Some(true))
        .count();
    let failed = results.len() - succeeded;

    Ok(serde_json::json!({
        "totalCases": results.len(),
        "succeeded": succeeded,
        "failed": failed,
        "threads": num_threads,
        "elapsedMs": started.elapsed().as_millis(),
        "results": results,
    }))
}

#[tauri::command]
pub async fn run_batch_sweep(
    circuit_json: String,
    sweep_spec_json: String,
    threads: Option<usize>,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        execute_batch_sweep(&circuit_json, &sweep_spec_json, threads)
    })
    .await
    .map_err(|e| format!("Batch sweep worker panicked: {e}"))?
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    let validated = validate_allowed_path(&path, READ_TEXT_EXTS)?;
    std::fs::read_to_string(&validated)
        .map_err(|e| format!("Failed to read file '{path}': {e}"))
}

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    let validated = validate_allowed_path(&path, WRITE_TEXT_EXTS)?;
    std::fs::write(&validated, content)
        .map_err(|e| format!("Failed to write file '{path}': {e}"))
}

#[tauri::command]
pub fn write_binary_file(path: String, bytes: Vec<u8>) -> Result<(), String> {
    let validated = validate_allowed_path(&path, WRITE_BINARY_EXTS)?;
    std::fs::write(&validated, bytes)
        .map_err(|e| format!("Failed to write binary file '{path}': {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_allowed_path_accepts_valid_extensions() {
        assert!(validate_allowed_path("C:/circuits/buck.esim.json", READ_TEXT_EXTS).is_ok());
        assert!(validate_allowed_path("C:/firmware/controller.CPP", READ_TEXT_EXTS).is_ok());
        assert!(validate_allowed_path("C:/firmware/main.ino", READ_TEXT_EXTS).is_ok());
        assert!(validate_allowed_path("C:/firmware/main.ino", WRITE_TEXT_EXTS).is_ok());
        assert!(validate_allowed_path("C:/firmware/sketch.INO", WRITE_TEXT_EXTS).is_ok());
        assert!(validate_allowed_path("C:/exports/plot.svg", WRITE_TEXT_EXTS).is_ok());
        assert!(validate_allowed_path("C:/exports/plot.PNG", WRITE_BINARY_EXTS).is_ok());
        assert!(validate_allowed_path("C:/results/run1.esim.res", RESULT_FILE_EXTS).is_ok());
    }

    #[test]
    fn test_validate_allowed_path_rejects_dangerous_extensions() {
        for bad in [
            "C:/temp/malware.exe",
            "C:/temp/script.bat",
            "C:/temp/run.ps1",
            "C:/temp/lib.dll",
            "C:/temp/no_extension",
        ] {
            let err = validate_allowed_path(bad, READ_TEXT_EXTS).unwrap_err();
            assert!(!err.is_empty(), "Expected error for {bad}");
            assert!(validate_allowed_path(bad, WRITE_TEXT_EXTS).is_err());
            assert!(validate_allowed_path(bad, WRITE_BINARY_EXTS).is_err());
            assert!(validate_allowed_path(bad, RESULT_FILE_EXTS).is_err());
        }
    }

    #[test]
    fn test_validate_allowed_path_rejects_empty_and_traversal() {
        assert!(validate_allowed_path("", READ_TEXT_EXTS).is_err());
        assert!(validate_allowed_path("   ", WRITE_TEXT_EXTS).is_err());
        assert!(validate_allowed_path("../secret.esim.json", READ_TEXT_EXTS).is_err());
        assert!(validate_allowed_path("C:/circuits/../../windows/win.json", WRITE_TEXT_EXTS).is_err());
    }

    #[test]
    fn test_create_firmware_file_validates_and_does_not_overwrite() {
        // Reject disallowed extensions & traversal
        assert!(create_firmware_file("evil.exe".into(), "arduino_uno".into(), None).is_err());
        assert!(create_firmware_file("../outside.cpp".into(), "arduino_uno".into(), None).is_err());

        // Create temporary firmware file and ensure second call does not overwrite
        let tmp_dir = std::env::temp_dir().join("openesim_fw_test");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let created = create_firmware_file(
            "firmware/test_pid.cpp".into(),
            "arduino_uno".into(),
            Some(tmp_dir.to_string_lossy().to_string()),
        )
        .expect("should create firmware file");
        let created_path = PathBuf::from(&created);
        assert!(created_path.exists());
        let orig = std::fs::read_to_string(&created_path).unwrap();
        assert!(orig.contains("#include <Arduino.h>"));

        // Modify file and call create_firmware_file again -> must preserve custom contents
        std::fs::write(&created_path, "// custom user code").unwrap();
        let _ = create_firmware_file(
            "firmware/test_pid.cpp".into(),
            "stm32f103".into(),
            Some(tmp_dir.to_string_lossy().to_string()),
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&created_path).unwrap(), "// custom user code");
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_open_in_vscode_rejects_disallowed_extensions_and_traversal() {
        assert!(open_in_vscode("malware.exe".into(), None).is_err());
        assert!(open_in_vscode("script.ps1".into(), None).is_err());
        assert!(open_in_vscode("../../secret.cpp".into(), None).is_err());
    }

    #[test]
    fn test_register_cancel_flag_rejects_duplicate_run_id() {
        let state = AppEngineState::default();
        assert!(register_cancel_flag(&state, "run-dup").is_ok());
        let err = register_cancel_flag(&state, "run-dup").unwrap_err();
        assert!(err.contains("already running"), "Unexpected error: {err}");
        state.cancel_flags.lock().unwrap().remove("run-dup");
        assert!(register_cancel_flag(&state, "run-dup").is_ok());
    }

    #[test]
    fn test_diff_voltage_probe_ipc_pipeline_and_esim_res() {
        let circuit_json = r#"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 1e-4, "t_stop": 0.002, "solver": "backward_euler" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": 10.0 } },
            { "id": "R1", "type": "Resistor", "nodes": ["vin", "vmid"], "params": { "r": 6.0 } },
            { "id": "R2", "type": "Resistor", "nodes": ["vmid", "gnd"], "params": { "r": 4.0 } },
            { "id": "VD1", "type": "DiffVoltageProbe", "nodes": ["vin", "vmid"], "params": { "Name": "V(R1)" } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": { "grid_size": 20, "components": {}, "wires": [], "labels": [] },
          "probes": ["V(R1)"]
        }"#;

        let circuit: CircuitFile = serde_json::from_str(circuit_json).unwrap();
        let probe_pairs = circuit.resolved_probe_signals();
        assert_eq!(probe_pairs, vec![("V(R1)".to_string(), "diff:VD1".to_string())]);

        let result = run_simulation_with_options(&circuit, &RunOptions::default()).unwrap();
        let mut signals = Vec::new();
        let mut signal_aliases = HashMap::new();
        for (display, core_key) in probe_pairs {
            if result.signals.contains_key(&core_key) {
                signal_aliases.insert(display.clone(), core_key);
                signals.push(display);
            }
        }
        assert_eq!(signals, vec!["V(R1)".to_string()]);

        let stored = StoredRun {
            result,
            signal_aliases,
            probed_signals: signals.clone(),
            circuit_name: "diff_test.esim.json".to_string(),
            solver: "backward_euler".to_string(),
            t_stop: 0.002,
            thermal: None,
        };

        // 1. Waveform chunk & metrics via display alias "V(R1)" -> "diff:VD1"
        let vals = stored.resolve_signal("V(R1)").expect("V(R1) alias must resolve");
        let chunk = decimate_minmax("V(R1)", &stored.result.time, vals, 0.0, 0.002, 200);
        assert!(chunk.point_count > 0);
        let m = compute_metrics_window(&stored.result.time, vals, None, None);
        assert!((m.avg - 6.0).abs() < 1e-3, "Expected V(R1) = 6.0V, got {}", m.avg);

        // 2. FFT & CSV export
        let fft = compute_fft("V(R1)", &stored.result.time, vals, None, None);
        assert!(!fft.frequencies.is_empty());
        let csv = String::from_utf8(export_csv_bytes(&stored.result.time, &[("V(R1)", vals.as_slice())])).unwrap();
        assert!(csv.starts_with("time,V(R1)\n"));

        // 3. .esim.res save/load roundtrip preserves "V(R1)"
        let mut sim_to_save = stored.result.clone();
        for (display, core_key) in &stored.signal_aliases {
            if let Some(v) = stored.result.signals.get(core_key) {
                sim_to_save.signals.insert(display.clone(), v.clone());
            }
        }
        let meta = ResultMetadata {
            circuit_name: stored.circuit_name.clone(),
            t_stop: stored.t_stop,
            solver: stored.solver.clone(),
            probes: stored.probed_signals.clone(),
            elapsed_ms: stored.result.elapsed_ms,
        };
        let res_path = std::env::temp_dir().join("openesim_diff_probe_test.esim.res");
        save_esim_res(&res_path, &sim_to_save, &meta).unwrap();
        let (reloaded_sim, reloaded_meta) = load_esim_res(&res_path).unwrap();
        let _ = std::fs::remove_file(&res_path);
        assert_eq!(reloaded_meta.probes, vec!["V(R1)".to_string()]);
        let reloaded_vals = reloaded_sim.signals.get("V(R1)").expect("reloaded V(R1)");
        let reloaded_m = compute_metrics_window(&reloaded_sim.time, reloaded_vals, None, None);
        assert!((reloaded_m.avg - 6.0).abs() < 1e-3);
    }

    #[test]
    fn test_list_and_load_library_parts() {
        let parts = list_library_parts_sync().expect("should list library parts");
        assert!(parts.len() >= 8, "Expected >= 8 parts, got {}", parts.len());
        let irf = load_library_part("IRF540N".into()).expect("IRF540N should exist");
        assert_eq!(irf.part_id, "IRF540N");
        assert_eq!(irf.category, "MOSFET");
        assert!(load_library_part("NON_EXISTENT_PART".into()).is_err());
    }

    #[test]
    fn test_run_batch_sweep_and_layout_annotations_preserved() {
        let circuit_json = r##"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 1e-4, "t_stop": 0.002, "solver": "backward_euler" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": 10.0 } },
            { "id": "R1", "type": "Resistor", "nodes": ["vin", "vout"], "params": { "r": 10.0 } },
            { "id": "R2", "type": "Resistor", "nodes": ["vout", "gnd"], "params": { "r": 10.0 } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": {
            "grid_size": 20,
            "components": {},
            "wires": [{ "id": "w1", "node": "vin", "points": [[0, 0], [40, 0]], "color": "#ff0000" }],
            "labels": [],
            "annotations": [{ "id": "a1", "kind": "text", "x": 20, "y": 20, "text": "Phase 4 Note", "color": "#0055aa", "fontSize": 14 }]
          },
          "probes": ["V(vout)"]
        }"##;

        // Verify Preserve-on-Pass-Through for layout.annotations & wires[].color
        let parsed: CircuitFile = serde_json::from_str(circuit_json).unwrap();
        let roundtrip = serde_json::to_string(&parsed).unwrap();
        assert!(roundtrip.contains("Phase 4 Note"));
        assert!(roundtrip.contains("#ff0000"));

        // Verify multi-threaded batch sweep
        let sweep_spec = r#"{ "params": { "R2.r": [10.0, 30.0, 90.0] } }"#;
        let out = execute_batch_sweep(circuit_json, sweep_spec, Some(2)).unwrap();
        assert_eq!(out["totalCases"].as_u64(), Some(3));
        assert_eq!(out["succeeded"].as_u64(), Some(3));
        assert_eq!(out["failed"].as_u64(), Some(0));
    }

    #[test]
    fn test_report3_current_probe_highz_gate_and_pulse_source() {
        // 1. CurrentProbe named "I(load)" next to vout in Buck + PI preserves vout & measures current
        let buck_pi_json = r#"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 2e-6, "t_stop": 0.025, "solver": "tr_bdf2" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": 24.0 } },
            { "id": "S1", "type": "IdealSwitch", "nodes": ["vin", "sw"], "gate": "gate1", "params": { "r_on": 1e-3, "r_off": 1e6 } },
            { "id": "D1", "type": "IdealDiode", "nodes": ["gnd", "sw"], "params": { "v_f": 0.0 } },
            { "id": "L1", "type": "Inductor", "nodes": ["sw", "vout"], "params": { "l": 470e-6 } },
            { "id": "C1", "type": "Capacitor", "nodes": ["vout", "gnd"], "params": { "c": 470e-6 } },
            { "id": "IP_LOAD", "type": "CurrentProbe", "nodes": ["vout", "r_top"], "params": { "Name": "I(load)" } },
            { "id": "R1", "type": "Resistor", "nodes": ["r_top", "gnd"], "params": { "r": 10.0 } },
            { "id": "VP1", "type": "VoltageProbe", "nodes": ["vout"], "params": { "Name": "V(vout)" } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [
            { "id": "Vref", "type": "Constant", "in": [], "out": "ref_v", "params": { "value": 12.0 } },
            { "id": "Err", "type": "Sum", "in": ["ref_v", "-vout"], "out": "err_v", "params": {} },
            { "id": "PI1", "type": "PI", "in": ["err_v"], "out": "ctrl_v", "params": { "kp": 0.02, "ki": 40.0, "min": 0.05, "max": 0.95 } },
            { "id": "PWM1", "type": "PWM", "in": ["ctrl_v"], "out": "gate1", "params": { "freq": 20000.0 } }
          ],
          "mcu": [],
          "layout": { "grid_size": 20, "components": {}, "wires": [], "labels": [] },
          "probes": ["V(vout)", "I(load)"]
        }"#;
        let c1: CircuitFile = serde_json::from_str(buck_pi_json).unwrap();
        let lint1 = lint_circuit_result_with_base_dir(&c1, None);
        assert!(lint1.valid, "Buck+PI with I(load) lint failed: {:?}", lint1.diagnostics);
        let probes1 = c1.resolved_probe_signals();
        let res1 = run_simulation_with_options(&c1, &RunOptions::default()).unwrap();
        let mut aliases1 = HashMap::new();
        for (disp, key) in probes1 {
            if res1.signals.contains_key(&key) {
                aliases1.insert(disp, key);
            }
        }
        let stored1 = StoredRun {
            result: res1,
            signal_aliases: aliases1,
            probed_signals: vec!["V(vout)".into(), "I(load)".into()],
            circuit_name: "buck_iload".into(),
            solver: "tr_bdf2".into(),
            t_stop: 0.025,
            thermal: None,
        };
        let vout_m = compute_metrics_window(&stored1.result.time, stored1.resolve_signal("V(vout)").unwrap(), Some(0.018), None);
        let iload_m = compute_metrics_window(&stored1.result.time, stored1.resolve_signal("I(load)").unwrap(), Some(0.018), None);
        assert!((vout_m.avg - 12.0).abs() < 0.3, "Expected V(vout) ~12V, got {}", vout_m.avg);
        assert!((iload_m.avg - 1.2).abs() < 0.05, "Expected I(load) ~1.2A, got {}", iload_m.avg);

        // 2. DCSource -> R2 -> MOSFET.gate (Electrical High-Z Gate): 0 lint errors & switch turns ON
        let highz_json = r#"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 1e-4, "t_stop": 0.002, "solver": "backward_euler" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": 12.0 } },
            { "id": "Vgate", "type": "DCSource", "nodes": ["vg_src", "gnd"], "params": { "v": 10.0 } },
            { "id": "R2", "type": "Resistor", "nodes": ["vg_src", "gate_n"], "params": { "r": 100.0 } },
            { "id": "M1", "type": "MOSFET", "nodes": ["vin", "vload", "gate_n"], "params": { "r_on": 0.01, "v_th": 2.5 } },
            { "id": "Rload", "type": "Resistor", "nodes": ["vload", "gnd"], "params": { "r": 10.0 } },
            { "id": "VP1", "type": "VoltageProbe", "nodes": ["vload"], "params": { "Name": "V(vload)" } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": { "grid_size": 20, "components": {}, "wires": [], "labels": [] },
          "probes": ["V(vload)"]
        }"#;
        let c2: CircuitFile = serde_json::from_str(highz_json).unwrap();
        let lint2 = lint_circuit_result_with_base_dir(&c2, None);
        assert!(lint2.valid && lint2.diagnostics.is_empty(), "High-Z gate lint failed: {:?}", lint2.diagnostics);
        let res2 = run_simulation_with_options(&c2, &RunOptions::default()).unwrap();
        let vload_m = compute_metrics_window(&res2.time, &res2.signals["vload"], None, None);
        assert!((vload_m.avg - 12.0).abs() < 0.05, "MOSFET with High-Z gate should turn ON (~12V), got {}", vload_m.avg);

        // 3. PulseVoltageSource driving resistive load
        let pulse_json = r#"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 2e-6, "t_stop": 0.001, "solver": "tr_bdf2" },
          "electrical": [
            { "id": "VPulse", "type": "PulseVoltageSource", "nodes": ["vp", "gnd"], "params": { "v_low": 0.0, "v_high": 10.0, "freq": 20000.0, "duty": 0.5 } },
            { "id": "R1", "type": "Resistor", "nodes": ["vp", "gnd"], "params": { "r": 10.0 } },
            { "id": "P1", "type": "VoltageProbe", "nodes": ["vp"], "params": { "Name": "V(vp)" } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": { "grid_size": 20, "components": {}, "wires": [], "labels": [] },
          "probes": ["V(vp)"]
        }"#;
        let c3: CircuitFile = serde_json::from_str(pulse_json).unwrap();
        let lint3 = lint_circuit_result_with_base_dir(&c3, None);
        assert!(lint3.valid, "PulseVoltageSource lint failed: {:?}", lint3.diagnostics);
        let res3 = run_simulation_with_options(&c3, &RunOptions::default()).unwrap();
        let vp_m = compute_metrics_window(&res3.time, &res3.signals["vp"], None, None);
        assert!((vp_m.avg - 5.0).abs() < 0.15, "Expected PulseVoltageSource avg ~5.0V, got {}", vp_m.avg);
    }

    #[test]
    fn test_get_thermal_summary_returns_valid_efficiency_and_losses() {
        let buck_json = r#"{
          "schema_version": "1.0",
          "simulation": { "dt_max": 2e-6, "t_stop": 0.02, "solver": "tr_bdf2" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": 24.0 } },
            { "id": "S1", "type": "MOSFET", "nodes": ["vin", "sw"], "gate": "pwm1", "params": { "part_id": "IRF540N", "r_on": 0.044, "r_off": 1e6, "freq": 20000.0, "duty": 0.5 } },
            { "id": "D1", "type": "IdealDiode", "nodes": ["gnd", "sw"], "params": { "v_f": 0.7, "r_on": 1e-3 } },
            { "id": "L1", "type": "Inductor", "nodes": ["sw", "vout"], "params": { "l": 470e-6 } },
            { "id": "C1", "type": "Capacitor", "nodes": ["vout", "gnd"], "params": { "c": 470e-6 } },
            { "id": "R1", "type": "Resistor", "nodes": ["vout", "gnd"], "params": { "r": 10.0 } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": { "grid_size": 20, "components": {}, "wires": [], "labels": [] },
          "probes": ["V(vout)"]
        }"#;
        let circuit: CircuitFile = serde_json::from_str(buck_json).unwrap();
        let res = run_simulation_with_options(&circuit, &RunOptions::default()).unwrap();
        let lib_dir = default_library_dir();
        let summary = analyze_thermal(&circuit, &res, lib_dir.as_deref());
        assert!(summary.total_loss_w > 0.0, "Expected positive loss, got {}", summary.total_loss_w);
        assert!(summary.efficiency_pct > 50.0 && summary.efficiency_pct < 100.0, "Unexpected eff: {}", summary.efficiency_pct);
        assert!(summary.devices.iter().any(|d| d.id == "S1" && d.part_id.as_deref() == Some("IRF540N")));
        assert!(summary.devices.iter().any(|d| d.id == "D1"));
    }
}
