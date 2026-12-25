//! Compressed Columnar `.esim.res` Result Persistence (Phase 2).
//!
//! Format (`ESIMRES1`):
//! - 8-byte magic header: `b"ESIMRES1"`
//! - Zlib-compressed columnar payload (`flate2`):
//!   - `meta_len: u32 LE` + UTF-8 JSON `ResultMetadata`
//!   - `num_points: u64 LE` + `time: [f64 LE; num_points]`
//!   - `num_signals: u32 LE`
//!   - For each signal:
//!     - `name_len: u32 LE` + UTF-8 signal name
//!     - `val_len: u64 LE` + `values: [f32 LE; val_len]`

use crate::mcu::comm::SerialLogEntry;
use crate::solver::SimulationResult;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Cursor, Read, Write};
use std::path::Path;
use thiserror::Error;

const MAGIC_V1: &[u8; 8] = b"ESIMRES1";
const MAGIC_V2: &[u8; 8] = b"ESIMRES2";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultMetadata {
    pub circuit_name: String,
    pub t_stop: f64,
    pub solver: String,
    pub probes: Vec<String>,
    pub elapsed_ms: u128,
}

#[derive(Debug, Error)]
pub enum ResultIoError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON metadata error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid .esim.res file format: {0}")]
    InvalidFormat(String),
}

pub fn save_esim_res(
    path: &Path,
    sim: &SimulationResult,
    metadata: &ResultMetadata,
) -> Result<(), ResultIoError> {
    let bytes = save_esim_res_bytes(sim, metadata)?;
    let mut file = File::create(path)?;
    file.write_all(&bytes)?;
    Ok(())
}

pub fn save_esim_res_bytes(
    sim: &SimulationResult,
    metadata: &ResultMetadata,
) -> Result<Vec<u8>, ResultIoError> {
    let mut out = Vec::new();
    out.write_all(MAGIC_V2)?;

    let mut enc = ZlibEncoder::new(out, Compression::fast());

    let meta_bytes = serde_json::to_vec(metadata)?;
    enc.write_all(&(meta_bytes.len() as u32).to_le_bytes())?;
    enc.write_all(&meta_bytes)?;

    enc.write_all(&(sim.time.len() as u64).to_le_bytes())?;
    for &t in &sim.time {
        enc.write_all(&t.to_le_bytes())?;
    }

    enc.write_all(&(sim.signals.len() as u32).to_le_bytes())?;
    for (name, vals) in &sim.signals {
        let name_bytes = name.as_bytes();
        enc.write_all(&(name_bytes.len() as u32).to_le_bytes())?;
        enc.write_all(name_bytes)?;
        enc.write_all(&(vals.len() as u64).to_le_bytes())?;
        for &v in vals {
            enc.write_all(&v.to_le_bytes())?;
        }
    }

    // Phase 3 (ESIMRES2): append timestamped SerialLogEntry JSON payload
    let logs_bytes = serde_json::to_vec(&sim.serial_logs)?;
    enc.write_all(&(logs_bytes.len() as u32).to_le_bytes())?;
    enc.write_all(&logs_bytes)?;

    let finished = enc.finish()?;
    Ok(finished)
}

pub fn load_esim_res(path: &Path) -> Result<(SimulationResult, ResultMetadata), ResultIoError> {
    let bytes = std::fs::read(path)?;
    load_esim_res_bytes(&bytes)
}

pub fn load_esim_res_bytes(
    bytes: &[u8],
) -> Result<(SimulationResult, ResultMetadata), ResultIoError> {
    let mut cursor = Cursor::new(bytes);
    let mut magic = [0u8; 8];
    cursor.read_exact(&mut magic)?;
    let is_v2 = if &magic == MAGIC_V2 {
        true
    } else if &magic == MAGIC_V1 {
        false
    } else {
        return Err(ResultIoError::InvalidFormat(
            "missing ESIMRES1/ESIMRES2 header".to_string(),
        ));
    };

    let mut dec = ZlibDecoder::new(cursor);

    let meta_len = read_u32(&mut dec)? as usize;
    let mut meta_bytes = vec![0u8; meta_len];
    dec.read_exact(&mut meta_bytes)?;
    let metadata: ResultMetadata = serde_json::from_slice(&meta_bytes)?;

    let num_points = read_u64(&mut dec)? as usize;
    let mut time = Vec::with_capacity(num_points);
    let mut f64_buf = [0u8; 8];
    for _ in 0..num_points {
        dec.read_exact(&mut f64_buf)?;
        time.push(f64::from_le_bytes(f64_buf));
    }

    let num_signals = read_u32(&mut dec)? as usize;
    let mut signals = BTreeMap::new();
    let mut f32_buf = [0u8; 4];
    for _ in 0..num_signals {
        let name_len = read_u32(&mut dec)? as usize;
        let mut name_bytes = vec![0u8; name_len];
        dec.read_exact(&mut name_bytes)?;
        let name = String::from_utf8(name_bytes)
            .map_err(|e| ResultIoError::InvalidFormat(e.to_string()))?;

        let val_len = read_u64(&mut dec)? as usize;
        let mut vals = Vec::with_capacity(val_len);
        for _ in 0..val_len {
            dec.read_exact(&mut f32_buf)?;
            vals.push(f32::from_le_bytes(f32_buf));
        }
        signals.insert(name, vals);
    }

    let serial_logs: Vec<SerialLogEntry> = if is_v2 {
        let logs_len = read_u32(&mut dec)? as usize;
        let mut logs_bytes = vec![0u8; logs_len];
        dec.read_exact(&mut logs_bytes)?;
        serde_json::from_slice(&logs_bytes)?
    } else {
        Vec::new()
    };

    let sim = SimulationResult {
        time,
        signals,
        elapsed_ms: metadata.elapsed_ms,
        lu_cache_hits: 0,
        lu_cache_misses: 0,
        warnings: Vec::new(),
        serial_logs,
    };

    Ok((sim, metadata))
}

fn read_u32<R: Read>(r: &mut R) -> io::Result<u32> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_u64<R: Read>(r: &mut R) -> io::Result<u64> {
    let mut buf = [0u8; 8];
    r.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_esim_res_roundtrip() {
        let mut signals = BTreeMap::new();
        signals.insert("vout".to_string(), vec![0.0_f32, 6.25, 11.98, 12.01]);
        signals.insert("L1.i".to_string(), vec![0.0_f32, 0.85, 1.19, 1.21]);

        let sim = SimulationResult {
            time: vec![0.0, 1e-4, 2e-4, 3e-4],
            signals,
            elapsed_ms: 12,
            lu_cache_hits: 100,
            lu_cache_misses: 2,
            warnings: Vec::new(),
            serial_logs: Vec::new(),
        };
        let meta = ResultMetadata {
            circuit_name: "buck_converter.esim.json".into(),
            t_stop: 0.02,
            solver: "tr_bdf2".into(),
            probes: vec!["vout".into(), "L1.i".into()],
            elapsed_ms: 12,
        };

        let tmp = std::env::temp_dir().join("openesim_phase2_roundtrip.esim.res");
        save_esim_res(&tmp, &sim, &meta).unwrap();
        let (loaded_sim, loaded_meta) = load_esim_res(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(loaded_meta, meta);
        assert_eq!(loaded_sim.time, sim.time);
        assert_eq!(loaded_sim.signals, sim.signals);
    }

    #[test]
    fn test_esim_res_preserves_serial_logs() {
        let mut signals = BTreeMap::new();
        signals.insert("vout".to_string(), vec![0.0_f32, 12.01]);
        let logs = vec![
            SerialLogEntry {
                time_sec: 0.0,
                mcu_id: "mcu1".into(),
                bus: "UART".into(),
                text: "BOOT OK".into(),
            },
            SerialLogEntry {
                time_sec: 0.002,
                mcu_id: "mcu1".into(),
                bus: "CAN".into(),
                text: "ID:0x100 DLC:2 DATA:0A FF".into(),
            },
        ];

        let sim = SimulationResult {
            time: vec![0.0, 0.002],
            signals,
            elapsed_ms: 5,
            lu_cache_hits: 10,
            lu_cache_misses: 1,
            warnings: Vec::new(),
            serial_logs: logs.clone(),
        };
        let meta = ResultMetadata {
            circuit_name: "buck_mcu_arduino.esim.json".into(),
            t_stop: 0.02,
            solver: "tr_bdf2".into(),
            probes: vec!["vout".into()],
            elapsed_ms: 5,
        };

        let tmp = std::env::temp_dir().join("openesim_phase3_logs.esim.res");
        save_esim_res(&tmp, &sim, &meta).unwrap();
        let (loaded_sim, loaded_meta) = load_esim_res(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(loaded_meta, meta);
        assert_eq!(loaded_sim.serial_logs, logs);
    }
}
