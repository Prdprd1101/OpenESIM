mod commands;
mod state;

use state::AppEngineState;
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager};

fn is_supported_open_file(path: &Path) -> bool {
    let lower = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    lower.ends_with(".esim.json") || lower.ends_with(".esim.res")
}

fn extract_openable_file_paths(args: &[String], cwd: Option<&str>) -> Vec<String> {
    let base_dir = cwd
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok());

    let mut out = Vec::new();
    for raw in args.iter().skip(1) {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('-') {
            continue;
        }
        let candidate = PathBuf::from(trimmed);
        let resolved = if candidate.is_absolute() {
            candidate
        } else if let Some(ref base) = base_dir {
            base.join(candidate)
        } else {
            candidate
        };
        if is_supported_open_file(&resolved) && resolved.is_file() {
            let final_path = resolved
                .canonicalize()
                .unwrap_or(resolved)
                .to_string_lossy()
                .to_string();
            // Strip Windows verbatim prefix `\\?\` so UI display & path checks stay clean.
            let cleaned = final_path
                .strip_prefix(r"\\?\")
                .unwrap_or(&final_path)
                .to_string();
            out.push(cleaned);
        }
    }
    out
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(window) = app
                .get_webview_window("main")
                .or_else(|| app.webview_windows().values().next().cloned())
            {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            for file_path in extract_openable_file_paths(&args, Some(&cwd)) {
                let _ = app.emit("openesim:open-file-tab", file_path);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(AppEngineState::default())
        .setup(|app| {
            let cli_args: Vec<String> = std::env::args().collect();
            let startup_files = extract_openable_file_paths(&cli_args, None);
            if !startup_files.is_empty() {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    // Wait briefly for the React WebView to attach the event listener.
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    for file_path in startup_files {
                        let _ = app_handle.emit("openesim:open-file-tab", file_path);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_capabilities,
            commands::lint_circuit,
            commands::run_simulation,
            commands::stop_simulation,
            commands::get_waveform_chunk,
            commands::get_metrics,
            commands::get_fft,
            commands::get_thermal_summary,
            commands::get_serial_logs,
            commands::create_firmware_file,
            commands::open_in_vscode,
            commands::release_run,
            commands::save_result,
            commands::open_result,
            commands::export_csv,
            commands::autosave_write,
            commands::autosave_load_all,
            commands::autosave_clear,
            commands::list_library_parts,
            commands::load_library_part,
            commands::run_batch_sweep,
            commands::read_text_file,
            commands::write_text_file,
            commands::write_binary_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenESIM desktop application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_openable_file_paths_filters_extensions_and_flags() {
        let dir = std::env::temp_dir().join("openesim_single_inst_test");
        let _ = std::fs::create_dir_all(&dir);
        let json_file = dir.join("demo.esim.json");
        let res_file = dir.join("demo.esim.res");
        let txt_file = dir.join("notes.txt");
        std::fs::write(&json_file, "{}").unwrap();
        std::fs::write(&res_file, "res").unwrap();
        std::fs::write(&txt_file, "hi").unwrap();

        let args = vec![
            "esim-desktop.exe".to_string(),
            "--flag".to_string(),
            "demo.esim.json".to_string(),
            "demo.esim.res".to_string(),
            "notes.txt".to_string(),
            "missing.esim.json".to_string(),
        ];
        let found = extract_openable_file_paths(&args, Some(dir.to_str().unwrap()));
        assert_eq!(found.len(), 2);
        assert!(found[0].to_lowercase().ends_with("demo.esim.json"));
        assert!(found[1].to_lowercase().ends_with("demo.esim.res"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
