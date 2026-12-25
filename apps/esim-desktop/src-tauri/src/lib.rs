mod commands;
mod state;

use state::AppEngineState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppEngineState::default())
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
