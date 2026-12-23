//! MCU Communication Bus & Timestamped Serial Log (UART, SPI, I2C, CAN).

use serde::{Deserialize, Serialize};

pub const MAX_SERIAL_LOGS: usize = 50_000;

/// Exact Shared Data Contract (`Note/task_phase_3.md` Section 2.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialLogEntry {
    pub time_sec: f64,
    pub mcu_id: String,
    pub bus: String,
    pub text: String,
}

/// Collects timestamped UART/SPI/I2C/CAN messages emitted by an MCU instance.
#[derive(Debug, Default)]
pub struct CommLogCollector {
    pub mcu_id: String,
    pub current_time_sec: f64,
    pub entries: Vec<SerialLogEntry>,
}

impl CommLogCollector {
    pub fn new(mcu_id: String) -> Self {
        Self {
            mcu_id,
            current_time_sec: 0.0,
            entries: Vec::new(),
        }
    }

    pub fn push(&mut self, bus: &str, text: &str) {
        if self.entries.len() >= MAX_SERIAL_LOGS {
            return;
        }
        let norm_bus = match bus.to_ascii_uppercase().as_str() {
            "UART" | "SERIAL" => "UART",
            "SPI" => "SPI",
            "I2C" => "I2C",
            "CAN" => "CAN",
            _ => "UART",
        };
        self.entries.push(SerialLogEntry {
            time_sec: self.current_time_sec,
            mcu_id: self.mcu_id.clone(),
            bus: norm_bus.to_string(),
            text: text.to_string(),
        });
    }
}
