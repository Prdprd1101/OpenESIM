use esim_core::io::{save_esim_res, write_csv_file, ResultMetadata};
use esim_core::library::{load_library_part, search_library_parts};
use esim_core::linter::{lint_circuit_result_with_base_dir, LintDiagnostic};
use esim_core::metrics::{compute_fft, compute_metrics_window, SignalMetrics};
use esim_core::schema::{parse_engineering_value, CircuitFile, ControlBlockDef};
use esim_core::solver::mna::SolverError;
use esim_core::solver::{run_simulation_with_options, RunOptions};
use esim_core::thermal::analyze_thermal;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

fn print_usage() {
    eprintln!(
        "OpenESIM CLI v0.9.0 (Phase 4)\n\
         Usage:\n\
           esim-cli lint <file.esim.json> [--json]\n\
           esim-cli run <file.esim.json> [--json] [--csv <out.csv>] [--res <out.esim.res>] [--t-start <sec>] [--t-end <sec>]\n\
           esim-cli sweep <file.esim.json> --sweep-json <spec.json> [--threads <N>] [--t-start <sec>] [--t-end <sec>] [--json]\n\
           esim-cli set-param <file.esim.json> <comp_id> <param> <value> [-o <out.esim.json>]\n\
           esim-cli add-control <file.esim.json> <control_json> [-o <out.esim.json>]\n\
           esim-cli fft <file.esim.json> <signal> [--json] [--t-start <sec>] [--t-end <sec>]\n\
           esim-cli library-list [--dir <library>] [--query <q>] [--category <cat>] [--json]\n\
           esim-cli library-load <part_id> [--dir <library>] [--json]"
    );
}

fn load_circuit(path: &str) -> CircuitFile {
    let raw = fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("Failed to read '{}': {}", path, e);
        process::exit(1);
    });
    serde_json::from_str(&raw).unwrap_or_else(|e| {
        eprintln!("Invalid Schema v0.2 JSON in '{}': {}", path, e);
        process::exit(1);
    })
}

fn cmd_lint(args: &[String]) {
    if args.is_empty() {
        print_usage();
        process::exit(1);
    }
    let path = &args[0];
    let as_json = args.iter().any(|a| a == "--json");
    let circuit = load_circuit(path);
    let base_dir = Path::new(path).parent().map(|p| p.to_path_buf());
    let result = lint_circuit_result_with_base_dir(&circuit, base_dir.as_deref());

    if as_json {
        println!("{}", serde_json::to_string_pretty(&result).unwrap());
    } else if result.valid {
        println!("OK: {} passed pre-simulation lint.", path);
        for d in &result.diagnostics {
            println!("  [{}] {}: {}", d.severity.to_uppercase(), d.code, d.message);
        }
    } else {
        println!(
            "FAILED: {} has {} diagnostic(s):",
            path,
            result.diagnostics.len()
        );
        for d in &result.diagnostics {
            println!("  [{}] {}: {}", d.severity.to_uppercase(), d.code, d.message);
        }
        process::exit(2);
    }
}

fn cmd_run(args: &[String]) {
    if args.is_empty() {
        print_usage();
        process::exit(1);
    }
    let path = &args[0];
    let mut as_json = false;
    let mut csv_out: Option<String> = None;
    let mut res_out: Option<String> = None;
    let mut t_start: Option<f64> = None;
    let mut t_end: Option<f64> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--csv" => {
                i += 1;
                if i < args.len() {
                    csv_out = Some(args[i].clone());
                } else {
                    eprintln!("Missing path after --csv");
                    process::exit(1);
                }
            }
            "--res" => {
                i += 1;
                if i < args.len() {
                    res_out = Some(args[i].clone());
                } else {
                    eprintln!("Missing path after --res");
                    process::exit(1);
                }
            }
            "--t-start" => {
                i += 1;
                if i < args.len() {
                    t_start = args[i].parse::<f64>().ok();
                }
            }
            "--t-end" => {
                i += 1;
                if i < args.len() {
                    t_end = args[i].parse::<f64>().ok();
                }
            }
            _ => {}
        }
        i += 1;
    }

    let circuit = load_circuit(path);
    let base_dir = Path::new(path).parent().map(|p| p.to_path_buf());
    let lint = lint_circuit_result_with_base_dir(&circuit, base_dir.as_deref());
    if !lint.valid {
        if as_json {
            let payload = json!({
                "valid": false,
                "diagnostics": lint.diagnostics,
                "signals": [],
                "metrics": {},
                "serialLogs": [],
                "elapsedMs": 0,
                "pointCount": 0
            });
            println!("{}", serde_json::to_string_pretty(&payload).unwrap());
        } else {
            eprintln!("Lint failed ({} diagnostic(s)):", lint.diagnostics.len());
            for d in &lint.diagnostics {
                eprintln!("  [{}] {}: {}", d.severity.to_uppercase(), d.code, d.message);
            }
        }
        process::exit(2);
    }

    let run_opts = RunOptions {
        base_dir: base_dir.clone(),
        ..Default::default()
    };
    let sim = match run_simulation_with_options(&circuit, &run_opts) {
        Ok(s) => s,
        Err(SolverError::McuCompileFailed(compile_diags)) => {
            if as_json {
                let mut diags = lint.diagnostics;
                diags.extend(compile_diags);
                let payload = json!({
                    "valid": false,
                    "diagnostics": diags,
                    "signals": [],
                    "metrics": {},
                    "serialLogs": [],
                    "elapsedMs": 0,
                    "pointCount": 0
                });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap());
            } else {
                eprintln!("MCU compilation failed:");
                for d in &compile_diags {
                    eprintln!(
                        "  [{}] {}: {} (line {:?})",
                        d.severity.to_uppercase(),
                        d.code,
                        d.message,
                        d.line
                    );
                }
            }
            process::exit(2);
        }
        Err(e) => {
            if as_json {
                let diag = LintDiagnostic {
                    code: "SOLVER_ERROR".to_string(),
                    severity: "error".to_string(),
                    message: e.to_string(),
                    target_type: "global".to_string(),
                    target_id: None,
                    node: None,
                    line: None,
                };
                let mut diags = lint.diagnostics;
                diags.push(diag);
                let payload = json!({
                    "valid": false,
                    "diagnostics": diags,
                    "signals": [],
                    "metrics": {},
                    "serialLogs": [],
                    "elapsedMs": 0,
                    "pointCount": 0
                });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap());
            } else {
                eprintln!("Simulation error: {}", e);
            }
            process::exit(3);
        }
    };

    let resolved_probes: Vec<(String, String)> = {
        let pairs: Vec<(String, String)> = circuit
            .resolved_probe_signals()
            .into_iter()
            .filter(|(_, core_key)| sim.signals.contains_key(core_key))
            .collect();
        if pairs.is_empty() {
            sim.signals
                .keys()
                .map(|k| (k.clone(), k.clone()))
                .collect()
        } else {
            pairs
        }
    };

    let mut metrics_map: BTreeMap<String, SignalMetrics> = BTreeMap::new();
    let mut probe_labels: Vec<String> = Vec::with_capacity(resolved_probes.len());
    for (display_name, core_key) in &resolved_probes {
        if let Some(vals) = sim.signals.get(core_key) {
            probe_labels.push(display_name.clone());
            metrics_map.insert(
                display_name.clone(),
                compute_metrics_window(&sim.time, vals, t_start, t_end),
            );
        }
    }

    if let Some(csv_path) = &csv_out {
        let cols: Vec<(&str, &[f32])> = resolved_probes
            .iter()
            .filter_map(|(display_name, core_key)| {
                sim.signals
                    .get(core_key)
                    .map(|v| (display_name.as_str(), v.as_slice()))
            })
            .collect();
        if let Err(e) = write_csv_file(Path::new(csv_path), &sim.time, &cols) {
            eprintln!("Failed to write CSV '{}': {}", csv_path, e);
            process::exit(1);
        }
    }

    if let Some(res_path) = &res_out {
        let meta = ResultMetadata {
            circuit_name: Path::new(path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(path)
                .to_string(),
            t_stop: circuit.simulation.t_stop,
            solver: circuit.simulation.solver.clone(),
            probes: probe_labels.clone(),
            elapsed_ms: sim.elapsed_ms,
        };
        if let Err(e) = save_esim_res(Path::new(res_path), &sim, &meta) {
            eprintln!("Failed to write .esim.res '{}': {}", res_path, e);
            process::exit(1);
        }
    }

    let all_signals: Vec<String> = sim.signals.keys().cloned().collect();
    let lib_dir = default_library_dir();
    let thermal_summary = analyze_thermal(
        &circuit,
        &sim,
        if lib_dir.is_dir() {
            Some(lib_dir.as_path())
        } else {
            None
        },
    );

    if as_json {
        let payload = json!({
            "valid": true,
            "diagnostics": lint.diagnostics,
            "signals": all_signals,
            "probes": probe_labels,
            "metrics": metrics_map,
            "thermal": thermal_summary,
            "serialLogs": sim.serial_logs,
            "elapsedMs": sim.elapsed_ms,
            "pointCount": sim.time.len(),
            "luCacheHits": sim.lu_cache_hits,
            "luCacheMisses": sim.lu_cache_misses,
            "csvPath": csv_out,
            "resPath": res_out
        });
        println!("{}", serde_json::to_string_pretty(&payload).unwrap());
    } else {
        for d in &lint.diagnostics {
            println!("  [{}] {}: {}", d.severity.to_uppercase(), d.code, d.message);
        }
        println!(
            "Simulation completed in {} ms ({} points, LU cache hits={}/{})",
            sim.elapsed_ms,
            sim.time.len(),
            sim.lu_cache_hits,
            sim.lu_cache_hits + sim.lu_cache_misses
        );
        for (sig, m) in &metrics_map {
            println!(
                "  {:<10} avg={:.4}  rms={:.4}  min={:.4}  max={:.4}  ripplePp={:.4}",
                sig, m.avg, m.rms, m.min, m.max, m.ripple_pp
            );
        }
        if let Some(p) = &csv_out {
            println!("Exported CSV to {}", p);
        }
        if let Some(p) = &res_out {
            println!("Saved .esim.res to {}", p);
        }
    }
}

fn cmd_set_param(args: &[String]) {
    if args.len() < 4 {
        print_usage();
        process::exit(1);
    }
    let in_path = &args[0];
    let comp_id = &args[1];
    let param = &args[2];
    let raw_val = &args[3];

    let mut out_path = in_path.clone();
    let mut i = 4;
    while i < args.len() {
        if args[i] == "-o" || args[i] == "--output" {
            i += 1;
            if i < args.len() {
                out_path = args[i].clone();
            } else {
                eprintln!("Missing path after -o");
                process::exit(1);
            }
        }
        i += 1;
    }

    let value = parse_engineering_value(raw_val).unwrap_or_else(|e| {
        eprintln!("Invalid parameter value '{}': {}", raw_val, e);
        process::exit(1);
    });

    let mut circuit = load_circuit(in_path);
    if let Err(e) = circuit.set_component_param(comp_id, param, value) {
        eprintln!("{}", e);
        process::exit(1);
    }

    let serialized = serde_json::to_string_pretty(&circuit).unwrap();
    if let Err(e) = fs::write(&out_path, serialized) {
        eprintln!("Failed to write '{}': {}", out_path, e);
        process::exit(1);
    }

    let payload = json!({
        "ok": true,
        "file": out_path,
        "component": comp_id,
        "param": param,
        "value": value
    });
    println!("{}", serde_json::to_string_pretty(&payload).unwrap());
}

fn cmd_add_control(args: &[String]) {
    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }
    let in_path = &args[0];
    let control_json = &args[1];

    let mut out_path = in_path.clone();
    let mut i = 2;
    while i < args.len() {
        if args[i] == "-o" || args[i] == "--output" {
            i += 1;
            if i < args.len() {
                out_path = args[i].clone();
            } else {
                eprintln!("Missing path after -o");
                process::exit(1);
            }
        }
        i += 1;
    }

    let block: ControlBlockDef = serde_json::from_str(control_json).unwrap_or_else(|e| {
        eprintln!("Invalid control block JSON: {}", e);
        process::exit(1);
    });

    let mut circuit = load_circuit(in_path);
    let block_id = block.id.clone();
    circuit.add_control_block(block);

    let serialized = serde_json::to_string_pretty(&circuit).unwrap();
    if let Err(e) = fs::write(&out_path, serialized) {
        eprintln!("Failed to write '{}': {}", out_path, e);
        process::exit(1);
    }

    let payload = json!({
        "ok": true,
        "file": out_path,
        "controlId": block_id,
        "totalControls": circuit.controls.len()
    });
    println!("{}", serde_json::to_string_pretty(&payload).unwrap());
}

fn strip_probe_call<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let inner = s
        .strip_prefix(prefix)
        .or_else(|| {
            if prefix.len() == 1 {
                let ch = prefix.chars().next()?;
                let first = s.chars().next()?;
                if first.eq_ignore_ascii_case(&ch) {
                    Some(&s[first.len_utf8()..])
                } else {
                    None
                }
            } else {
                None
            }
        })?;
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?.trim();
    if inner.is_empty() {
        None
    } else {
        Some(inner)
    }
}

fn resolve_fft_signal_key(
    circuit: &CircuitFile,
    requested: &str,
    signals: &BTreeMap<String, Vec<f32>>,
) -> Option<String> {
    let req = requested.trim();
    if signals.contains_key(requested) {
        return Some(requested.to_string());
    }
    if req != requested && signals.contains_key(req) {
        return Some(req.to_string());
    }

    // Match schematic / probes[] display names (including CurrentProbe aliases & DiffVoltageProbe)
    for (display_name, core_key) in circuit.resolved_probe_signals() {
        if (display_name == req || display_name.eq_ignore_ascii_case(req))
            && signals.contains_key(&core_key)
        {
            return Some(core_key);
        }
    }

    // Standard V(node) / V(a,b) / I(comp) mapping
    if let Some(inner) = strip_probe_call(req, "V") {
        if let Some((pos, neg)) = inner.split_once(',') {
            let diff_key = format!("diff:{},{}", pos.trim(), neg.trim());
            if signals.contains_key(&diff_key) {
                return Some(diff_key);
            }
        }
        if signals.contains_key(inner) {
            return Some(inner.to_string());
        }
    } else if let Some(inner) = strip_probe_call(req, "I") {
        let cur_key = format!("{}.i", inner);
        if signals.contains_key(&cur_key) {
            return Some(cur_key);
        }
    }

    None
}

fn cmd_fft(args: &[String]) {
    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }
    let path = &args[0];
    let signal = &args[1];
    let mut as_json = false;
    let mut t_start: Option<f64> = None;
    let mut t_end: Option<f64> = None;

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--t-start" => {
                i += 1;
                if i < args.len() {
                    t_start = args[i].parse::<f64>().ok();
                }
            }
            "--t-end" => {
                i += 1;
                if i < args.len() {
                    t_end = args[i].parse::<f64>().ok();
                }
            }
            _ => {}
        }
        i += 1;
    }

    let circuit = load_circuit(path);
    let base_dir = Path::new(path).parent().map(|p| p.to_path_buf());
    let sim = run_simulation_with_options(
        &circuit,
        &RunOptions {
            base_dir,
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| {
        eprintln!("Simulation error: {}", e);
        process::exit(3);
    });
    let resolved_key = resolve_fft_signal_key(&circuit, signal, &sim.signals).unwrap_or_else(|| {
        eprintln!(
            "Signal '{}' not found. Available signals: {:?}",
            signal,
            sim.signals.keys().collect::<Vec<_>>()
        );
        process::exit(1);
    });
    let vals = &sim.signals[&resolved_key];

    let spectrum = compute_fft(signal, &sim.time, vals, t_start, t_end);
    if as_json {
        println!("{}", serde_json::to_string_pretty(&spectrum).unwrap());
    } else {
        println!(
            "FFT '{}': fundamental={:.2} Hz, THD={:.3}%, bins={}",
            spectrum.signal,
            spectrum.fundamental_hz,
            spectrum.thd_pct,
            spectrum.frequencies.len()
        );
    }
}

type SweepSpec = (Vec<BTreeMap<String, f64>>, Option<f64>, Option<f64>);

fn parse_sweep_spec(raw: &Value) -> Result<SweepSpec, String> {
    let mut t_start = None;
    let mut t_end = None;

    let parse_case_map = |v: &Value| -> Result<BTreeMap<String, f64>, String> {
        let map_val = v.get("params").unwrap_or(v);
        let obj = map_val
            .as_object()
            .ok_or_else(|| "Sweep case must be a JSON object mapping 'CompId.param' -> value".to_string())?;
        let mut out = BTreeMap::new();
        for (k, val) in obj {
            let num = match val {
                Value::Number(n) => n
                    .as_f64()
                    .ok_or_else(|| format!("Invalid numeric value for '{}'", k))?,
                Value::String(s) => parse_engineering_value(s)?,
                _ => return Err(format!("Parameter '{}' must be a number or engineering string", k)),
            };
            out.insert(k.clone(), num);
        }
        Ok(out)
    };

    if let Some(arr) = raw.as_array() {
        let mut cases = Vec::with_capacity(arr.len());
        for item in arr {
            cases.push(parse_case_map(item)?);
        }
        return Ok((cases, t_start, t_end));
    }

    if let Some(obj) = raw.as_object() {
        if let Some(ts) = obj.get("tStart").or_else(|| obj.get("t_start")).and_then(|v| v.as_f64()) {
            t_start = Some(ts);
        }
        if let Some(te) = obj.get("tEnd").or_else(|| obj.get("t_end")).and_then(|v| v.as_f64()) {
            t_end = Some(te);
        }
        if let Some(arr) = obj.get("cases").and_then(|v| v.as_array()) {
            let mut cases = Vec::with_capacity(arr.len());
            for item in arr {
                cases.push(parse_case_map(item)?);
            }
            return Ok((cases, t_start, t_end));
        }
        if let Some(grid) = obj.get("params").and_then(|v| v.as_object()) {
            let mut cases: Vec<BTreeMap<String, f64>> = vec![BTreeMap::new()];
            for (k, vals) in grid {
                let arr = vals
                    .as_array()
                    .ok_or_else(|| format!("Grid entry '{}' must be an array", k))?;
                if arr.is_empty() {
                    continue;
                }
                let mut next = Vec::with_capacity(cases.len() * arr.len());
                for base in &cases {
                    for v in arr {
                        let num = match v {
                            Value::Number(n) => n
                                .as_f64()
                                .ok_or_else(|| format!("Invalid number in '{}'", k))?,
                            Value::String(s) => parse_engineering_value(s)?,
                            _ => return Err(format!("Grid value in '{}' must be numeric", k)),
                        };
                        let mut c = base.clone();
                        c.insert(k.clone(), num);
                        next.push(c);
                    }
                }
                cases = next;
            }
            return Ok((cases, t_start, t_end));
        }
    }

    Err("Sweep JSON must be an array of cases, { \"cases\": [...] }, or { \"params\": { ...: [...] } }".to_string())
}

fn apply_sweep_param(circuit: &mut CircuitFile, key: &str, value: f64) -> Result<(), String> {
    if key == "simulation.dt_max" || key == "dt_max" {
        circuit.simulation.dt_max = value;
        return Ok(());
    }
    if key == "simulation.t_stop" || key == "t_stop" {
        circuit.simulation.t_stop = value;
        return Ok(());
    }
    let (comp_id, param) = key
        .split_once('.')
        .ok_or_else(|| format!("Invalid sweep key '{}' (expected 'CompId.param')", key))?;
    circuit.set_component_param(comp_id, param, value)
}

fn cmd_sweep(args: &[String]) {
    if args.is_empty() {
        print_usage();
        process::exit(1);
    }
    let path = &args[0];
    let mut sweep_json_path: Option<String> = None;
    let mut threads: usize = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let mut as_json = false;
    let mut t_start_cli: Option<f64> = None;
    let mut t_end_cli: Option<f64> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--sweep-json" => {
                i += 1;
                if i < args.len() {
                    sweep_json_path = Some(args[i].clone());
                } else {
                    eprintln!("Missing path after --sweep-json");
                    process::exit(1);
                }
            }
            "--threads" => {
                i += 1;
                if i < args.len() {
                    threads = args[i].parse::<usize>().unwrap_or(threads).max(1);
                }
            }
            "--t-start" => {
                i += 1;
                if i < args.len() {
                    t_start_cli = args[i].parse::<f64>().ok();
                }
            }
            "--t-end" => {
                i += 1;
                if i < args.len() {
                    t_end_cli = args[i].parse::<f64>().ok();
                }
            }
            "--json" => as_json = true,
            _ => {}
        }
        i += 1;
    }

    let spec_path = sweep_json_path.unwrap_or_else(|| {
        eprintln!("Missing required --sweep-json <spec.json>");
        process::exit(1);
    });
    let base_circuit = load_circuit(path);
    let base_dir = Path::new(path).parent().map(|p| p.to_path_buf());
    let raw_spec = fs::read_to_string(&spec_path).unwrap_or_else(|e| {
        eprintln!("Failed to read sweep spec '{}': {}", spec_path, e);
        process::exit(1);
    });
    let spec_val: Value = serde_json::from_str(&raw_spec).unwrap_or_else(|e| {
        eprintln!("Invalid sweep JSON '{}': {}", spec_path, e);
        process::exit(1);
    });
    let (cases, spec_t_start, spec_t_end) = parse_sweep_spec(&spec_val).unwrap_or_else(|e| {
        eprintln!("{}", e);
        process::exit(1);
    });
    let t_start = t_start_cli.or(spec_t_start);
    let t_end = t_end_cli.or(spec_t_end);

    let total_start = Instant::now();
    let case_count = cases.len();
    let worker_count = threads.min(case_count.max(1));
    let next_idx = AtomicUsize::new(0);
    let results_slots: Vec<std::sync::Mutex<Option<Value>>> =
        (0..case_count).map(|_| std::sync::Mutex::new(None)).collect();

    thread::scope(|s| {
        for _ in 0..worker_count {
            let cases_ref = &cases;
            let base_ref = &base_circuit;
            let base_dir_ref = &base_dir;
            let next_ref = &next_idx;
            let slots_ref = &results_slots;
            s.spawn(move || loop {
                let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                if idx >= cases_ref.len() {
                    break;
                }
                let params = &cases_ref[idx];
                let mut circuit = base_ref.clone();
                let mut apply_err = None;
                for (k, &v) in params {
                    if let Err(e) = apply_sweep_param(&mut circuit, k, v) {
                        apply_err = Some(e);
                        break;
                    }
                }
                let entry = if let Some(err) = apply_err {
                    json!({
                        "index": idx,
                        "params": params,
                        "ok": false,
                        "error": err,
                        "elapsedMs": 0,
                        "pointCount": 0,
                        "metrics": {}
                    })
                } else {
                    let run_opts = RunOptions {
                        base_dir: base_dir_ref.clone(),
                        ..Default::default()
                    };
                    match run_simulation_with_options(&circuit, &run_opts) {
                        Ok(sim) => {
                            let resolved_probes: Vec<(String, String)> = {
                                let pairs: Vec<(String, String)> = circuit
                                    .resolved_probe_signals()
                                    .into_iter()
                                    .filter(|(_, core_key)| sim.signals.contains_key(core_key))
                                    .collect();
                                if pairs.is_empty() {
                                    sim.signals.keys().map(|k| (k.clone(), k.clone())).collect()
                                } else {
                                    pairs
                                }
                            };
                            let mut metrics_map: BTreeMap<String, SignalMetrics> = BTreeMap::new();
                            for (label, core_key) in &resolved_probes {
                                if let Some(vals) = sim.signals.get(core_key) {
                                    metrics_map.insert(
                                        label.clone(),
                                        compute_metrics_window(&sim.time, vals, t_start, t_end),
                                    );
                                }
                            }
                            json!({
                                "index": idx,
                                "params": params,
                                "ok": true,
                                "elapsedMs": sim.elapsed_ms,
                                "pointCount": sim.time.len(),
                                "metrics": metrics_map
                            })
                        }
                        Err(e) => json!({
                            "index": idx,
                            "params": params,
                            "ok": false,
                            "error": e.to_string(),
                            "elapsedMs": 0,
                            "pointCount": 0,
                            "metrics": {}
                        }),
                    }
                };
                *slots_ref[idx].lock().unwrap() = Some(entry);
            });
        }
    });

    let results: Vec<Value> = results_slots
        .into_iter()
        .filter_map(|m| m.into_inner().ok().flatten())
        .collect();
    let elapsed_ms = total_start.elapsed().as_millis();

    if as_json {
        let payload = json!({
            "ok": true,
            "caseCount": case_count,
            "threads": worker_count,
            "elapsedMs": elapsed_ms,
            "results": results
        });
        println!("{}", serde_json::to_string_pretty(&payload).unwrap());
    } else {
        println!(
            "Sweep completed: {} case(s) on {} thread(s) in {} ms",
            case_count, worker_count, elapsed_ms
        );
        for item in &results {
            let idx = item["index"].as_u64().unwrap_or(0);
            let ok = item["ok"].as_bool().unwrap_or(false);
            let ms = item["elapsedMs"].as_u64().unwrap_or(0);
            println!("  [{}] ok={} ({} ms) params={}", idx, ok, ms, item["params"]);
        }
    }
}

fn default_library_dir() -> PathBuf {
    let local = PathBuf::from("library");
    if local.is_dir() {
        return local;
    }
    if let Ok(exe) = env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..4 {
            if let Some(d) = dir {
                let cand = d.join("library");
                if cand.is_dir() {
                    return cand;
                }
                dir = d.parent();
            } else {
                break;
            }
        }
    }
    local
}

fn cmd_library_list(args: &[String]) {
    let mut lib_dir = default_library_dir();
    let mut query: Option<String> = None;
    let mut category: Option<String> = None;
    let mut as_json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                i += 1;
                if i < args.len() {
                    lib_dir = PathBuf::from(&args[i]);
                }
            }
            "--query" => {
                i += 1;
                if i < args.len() {
                    query = Some(args[i].clone());
                }
            }
            "--category" => {
                i += 1;
                if i < args.len() {
                    category = Some(args[i].clone());
                }
            }
            "--json" => as_json = true,
            _ => {}
        }
        i += 1;
    }
    match search_library_parts(&lib_dir, query.as_deref(), category.as_deref()) {
        Ok(parts) => {
            if as_json {
                println!("{}", serde_json::to_string_pretty(&parts).unwrap());
            } else {
                for p in &parts {
                    println!(
                        "{:<18} {:<11} {:<12} {}",
                        p.part_id, p.category, p.manufacturer, p.description
                    );
                }
            }
        }
        Err(e) => {
            eprintln!("{}", e);
            process::exit(1);
        }
    }
}

fn cmd_library_load(args: &[String]) {
    if args.is_empty() {
        print_usage();
        process::exit(1);
    }
    let part_id = &args[0];
    let mut lib_dir = default_library_dir();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--dir" {
            i += 1;
            if i < args.len() {
                lib_dir = PathBuf::from(&args[i]);
            }
        }
        i += 1;
    }
    match load_library_part(&lib_dir, part_id) {
        Ok(part) => println!("{}", serde_json::to_string_pretty(&part).unwrap()),
        Err(e) => {
            eprintln!("{}", e);
            process::exit(1);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    match args[1].as_str() {
        "lint" => cmd_lint(&args[2..]),
        "run" => cmd_run(&args[2..]),
        "sweep" => cmd_sweep(&args[2..]),
        "set-param" => cmd_set_param(&args[2..]),
        "add-control" => cmd_add_control(&args[2..]),
        "fft" => cmd_fft(&args[2..]),
        "library-list" => cmd_library_list(&args[2..]),
        "library-load" => cmd_library_load(&args[2..]),
        "-h" | "--help" | "help" => print_usage(),
        other => {
            eprintln!("Unknown subcommand: '{}'", other);
            print_usage();
            process::exit(1);
        }
    }
}
