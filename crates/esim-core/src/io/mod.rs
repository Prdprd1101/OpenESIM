//! Result I/O: Multi-signal CSV export and compressed `.esim.res` persistence (Phase 2).

pub mod result_file;

pub use result_file::{
    load_esim_res, load_esim_res_bytes, save_esim_res, save_esim_res_bytes, ResultIoError,
    ResultMetadata,
};

use std::fs;
use std::io;
use std::path::Path;

/// Export a single signal to CSV (`time,<signal_name>`).
pub fn export_csv(time: &[f64], signal_name: &str, values: &[f32]) -> String {
    export_csv_multi(time, &[(signal_name, values)])
}

/// Export multiple signals simultaneously to CSV (`time,vout,L1.i,...`).
pub fn export_csv_multi(time: &[f64], signals: &[(&str, &[f32])]) -> String {
    let mut out = String::with_capacity(time.len() * (16 + signals.len() * 12));
    out.push_str("time");
    for (name, _) in signals {
        out.push(',');
        out.push_str(name);
    }
    out.push('\n');

    for (idx, &t) in time.iter().enumerate() {
        out.push_str(&format!("{:.9}", t));
        for (_, vals) in signals {
            out.push(',');
            if let Some(&v) = vals.get(idx) {
                out.push_str(&format!("{:.6}", v));
            }
        }
        out.push('\n');
    }
    out
}

/// Return multi-signal CSV as UTF-8 bytes (matches `EngineClient::exportCsv -> Uint8Array`).
pub fn export_csv_bytes(time: &[f64], signals: &[(&str, &[f32])]) -> Vec<u8> {
    export_csv_multi(time, signals).into_bytes()
}

/// Write multi-signal CSV directly to a file.
pub fn write_csv_file(
    path: &Path,
    time: &[f64],
    signals: &[(&str, &[f32])],
) -> io::Result<()> {
    let bytes = export_csv_bytes(time, signals);
    fs::write(path, bytes)
}
