//! MCU C/C++ Software-in-the-Loop (SIL) Module (Phase 3 / Phase 5 WASM-safe).
//! `comm` (SerialLogEntry) and `parse_pin_name` are available on all targets (including `wasm32`),
//! while native C++ compilation and dynamic DLL loading (`abi`, `compiler`, `McuRuntime`) are
//! gated to non-WASM targets.

pub mod comm;

#[cfg(not(target_arch = "wasm32"))]
pub mod abi;
#[cfg(not(target_arch = "wasm32"))]
pub mod compiler;
#[cfg(not(target_arch = "wasm32"))]
mod runtime;
#[cfg(not(target_arch = "wasm32"))]
pub use runtime::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McuPinKind {
    Analog(usize),
    Digital(usize),
}

/// Parse Arduino (`A0..A31`, `D0..D63`, `0..63`) or STM32 (`PA0..PA15`, `PB0..PB15`, `PC0..PC15`) pin names.
pub fn parse_pin_name(pin: &str) -> Option<McuPinKind> {
    let s = pin.trim().to_ascii_uppercase();
    if let Some(rest) = s.strip_prefix("PA") {
        let n: usize = rest.parse().ok()?;
        if n < 16 {
            return Some(McuPinKind::Digital(n));
        }
    } else if let Some(rest) = s.strip_prefix("PB") {
        let n: usize = rest.parse().ok()?;
        if n < 16 {
            return Some(McuPinKind::Digital(16 + n));
        }
    } else if let Some(rest) = s.strip_prefix("PC") {
        let n: usize = rest.parse().ok()?;
        if n < 16 {
            return Some(McuPinKind::Digital(32 + n));
        }
    } else if let Some(rest) = s.strip_prefix('A') {
        let n: usize = rest.parse().ok()?;
        if n < 32 {
            return Some(McuPinKind::Analog(n));
        }
    } else if let Some(rest) = s.strip_prefix('D') {
        let n: usize = rest.parse().ok()?;
        if n < 64 {
            return Some(McuPinKind::Digital(n));
        }
    } else if let Ok(n) = s.parse::<usize>() {
        if n < 64 {
            return Some(McuPinKind::Digital(n));
        }
    }
    None
}
