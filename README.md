# OpenESIM

[![Download Latest](https://img.shields.io/badge/Download-Windows%20v1.0.0-0078D4?style=for-the-badge&logo=windows)](https://github.com/Prdprd1101/OpenESIM/releases/latest)
[![License](https://img.shields.io/badge/License-Apache--2.0%20OR%20MIT-green?style=for-the-badge)](LICENSE)
[![Rust Core](https://img.shields.io/badge/Core-Rust%20MNA%20%2B%20WASM-orange?style=for-the-badge&logo=rust)](crates/esim-core)

**OpenESIM v1.0.0** is a free, open-source, AI-native **Power Electronics, Motor Drives & Control System Simulator** powered by a fast headless Rust MNA solver — running natively on **Windows Desktop (Tauri v2)**, in the **Browser (WebAssembly)**, and headlessly via **CLI / Python / MCP Server**.

---

## Download & Install (For Users — Windows 10 / 11 64-bit)

> **Important:** Download the ready-to-run installer from [**Releases**](https://github.com/Prdprd1101/OpenESIM/releases/latest) instead of `Code → Download ZIP`:

| Package | Best For | How to Run |
| :--- | :--- | :--- |
| **`OpenESIM_1.0.0_x64-setup.exe`** *(Recommended)* | Most users | Double-click to install, then launch **OpenESIM** from Start Menu |
| **`OpenESIM_1.0.0_x64_en-US.msi`** | Lab / IT deployment | Standard Windows MSI installer |
| **`esim-desktop.exe`** *(Portable)* | No installation / USB | Extract portable folder and double-click `esim-desktop.exe` |

### First-Time Launch (Windows SmartScreen)
Because OpenESIM is an unsigned open-source release, Windows may show *"Windows protected your PC"* on first launch: click **More info** → **Run anyway**.

### Download & First-Time Launch on macOS (Apple Silicon & Intel)
Download `OpenESIM_1.0.0_aarch64.dmg` (Apple Silicon M1–M4) or `OpenESIM_1.0.0_x64.dmg` (Intel) from [**Releases**](https://github.com/Prdprd1101/OpenESIM/releases/latest), drag **OpenESIM.app** into **Applications**, and bypass macOS Gatekeeper on first launch using either method:
1. **Right-click (or Control-click)** `OpenESIM.app` → **Open** → **Open**
2. Or run in Terminal:
   ```bash
   xattr -cr /Applications/OpenESIM.app
   ```

### 3-Step Quick Start
1. **Launch OpenESIM** — open any built-in 1-Click Example from **File → Example**:
   - **Buck Converter** (`24V → 12V`, `DutyRef → PWM`)
   - **Closed-Loop Buck (PI)** (`TR-BDF2`, `Vout = 12.0V`)
   - **3-Phase SPWM Inverter** (50 Hz / 5 kHz + FFT/THD)
   - **MCU Buck PID (Arduino C++)** (Real C++ SIL + Serial Monitor)
   - **PMSM FOC Motor Drive** ($dq0$ motor + `ClarkePark` / `InvPark` + `PI`)
2. **Press `F8`** (or click **Run Simulation**) to execute the Rust MNA solver.
3. **Inspect results** — drag `X1`/`X2` cursors in **SIMVIEW** for live `AVG / RMS / Ripple`, switch to **FFT (Linear / dB)**, open **Simulate → Thermal & Loss Analysis** ($P_{cond}$, $P_{sw}$, $T_j$, $\eta\%$), or export **PNG / SVG / CSV / `.esim.res`**.

---

## What's New in v1.0.0 (Upgraded from v0.9.0)

- **New Capabilities:** 3-Phase Motor Drives (`PMSM`, `InductionMotor`, `BLDC`), `Transformer`, `PLL`, `ClarkePark`/`InvPark`, `CustomBlock` expressions, `PulseVoltageSource`, `ACSource`, Thermal & Loss Analysis ($P_{cond}, P_{sw}, T_j, \eta\%$), WebAssembly browser engine (`esim-wasm`), Multi-threaded `esim-cli sweep`, and 7-tool MCP Server.
- **Key Fixes from v0.9.0:**
  - **SIMVIEW 60 FPS Performance:** Dual-Layer Canvas + `rAF` throttling + lazy fetching (fixes cursor/zoom lag on large waveforms).
  - **Solver & Probe Accuracy:** Fixed PWM floating-point drift on long runs, upgraded `CurrentProbe` to a true 0 V MNA ammeter (preserves `vout` & custom names like `I(load)`), added Electrical High-Z Gate (`100 MΩ`), `t = 0` initial conditions, and `FLOATING_PROBE` / `DUPLICATE_PROBE_NAME` linter checks.
  - **Startup & Editor Polish:** Non-blocking async startup with OpenESIM App Icon & Splash Screen, Copy/Paste (`Ctrl`/`Cmd`), `Refresh (F5)`, Single-Tab 3-button dirty prompt, `Y-Axis Settings` layout fix, and macOS (`.dmg`) support.
- Full details: see [**CHANGELOG.md**](CHANGELOG.md).

---

## Key Features (v1.0.0)

- **Headless Rust MNA Solver (`crates/esim-core`):** Transient `TR-BDF2` / `Backward Euler`, Dynamic Bitset LU Matrix Cache, `t = 0` Operating Point IC, exact zero-crossing `EventQueue`, and 0 V Ammeter `CurrentProbe` + `DiffVoltageProbe`.
- **Power Electronics, Motor Drives & Control:** DC/AC/`PulseVoltageSource`, R/L/C, MOSFET/IGBT/Diode with Electrical High-Z Gate, `Transformer`, `PMSM` / `InductionMotor` / `BLDC` ($dq0$), `PLL`, `ClarkePark`, `InvPark`, `PI`, `PWM`, and safe expression **`CustomBlock`**.
- **Thermal & Loss Analysis (`thermal.rs` + `library/*.json`):** Datasheet-backed conduction/switching losses ($P_{cond}, P_{sw}$), junction temperature $T_j$ with `OVER TEMP` alerts, and system efficiency $\eta\%$.
- **Real-Time MCU C/C++ SIL (Desktop):** Co-simulate Arduino & STM32 C/C++ firmware (`g++`/`clang++` DLLs with `ShadowPwmGate`, ADC, UART/SPI/I2C/CAN, and Serial Monitor synced to SIMVIEW cursor `X1`).
- **Cross-Platform WebAssembly (`crates/esim-wasm`):** Compiles `esim-core` to `wasm32-unknown-unknown` for zero-install browser simulation via Web Worker + IndexedDB auto-save.
- **AI-Native Schema v1.0 & MCP Server (`scripts/esim_mcp_server.py`):** Clean JSON format (`Preserve-on-Pass-Through` layout, annotations, wire colors), multi-threaded `esim-cli sweep`, Python API (`scripts/esim_ai_api.py`), and 7 MCP tools (`lint_circuit`, `run_simulation`, `compute_fft`, `batch_parameter_sweep`, `list_library_parts`, `load_library_part`, `analyze_thermal_loss`).

---

## Quick Start for Developers

### Monorepo Structure
- `crates/esim-core` — Headless Rust MNA solver, Schema v1.0/v0.2, linter, metrics/FFT, thermal analysis, power library loader, MCU SIL (native-only), result I/O (zero UI code).
- `crates/esim-wasm` — `wasm-bindgen` WebAssembly bindings matching the `EngineClient` contract.
- `crates/esim-cli` — Headless CLI (`lint`, `run`, `fft`, `sweep`, `library-list`, `library-load`, `set-param`, `add-control`).
- `apps/esim-ui` — TypeScript + React + Vite Schematic Editor, SIMVIEW, Thermal Panel, and Web WASM Worker.
- `apps/esim-desktop` — Tauri v2 Desktop Application (Windows x64 Portable `.exe`, NSIS, MSI).
- `library/` — Real power semiconductor JSON parts (`MOSFET`, `IGBT`, `Diode`, `Subcircuit`) with thermal datasheets.
- `examples/` — 1-Click example circuits and MCU firmware (`examples/firmware/buck_pid.cpp`).
- `scripts/` — Python AI API (`esim_ai_api.py`), MCP Server (`esim_mcp_server.py`), and smoke tests (`test_mcp_server.py`).
- `docs/ADDING_COMPONENTS.md` — Guide for humans & AI to add new library parts, control blocks, and MNA components.

### 1. Rust Core, CLI & Batch Sweep
```bash
cargo test --workspace
cargo run --release -p esim-cli -- run examples/pmsm_foc_drive.esim.json --json
cargo run --release -p esim-cli -- fft examples/spwm_inverter_3ph.esim.json "I(La)" --t-start 0.02 --t-end 0.06 --json
cargo run --release -p esim-cli -- library-list
```

### 2. Web UI & WebAssembly (`apps/esim-ui` + `crates/esim-wasm`)
```bash
# Verify WASM target build (or use wasm-pack to emit apps/esim-ui/public/wasm/)
cargo build --target wasm32-unknown-unknown --release -p esim-wasm
# wasm-pack build crates/esim-wasm --target web --out-dir ../../apps/esim-ui/public/wasm

# Run Web UI dev server / production bundle
npm --prefix apps/esim-ui install
npm --prefix apps/esim-ui run dev
npm --prefix apps/esim-ui run build
```

### 3. Desktop App (`apps/esim-desktop`)
```bash
npm --prefix apps/esim-desktop install
npm --prefix apps/esim-desktop run dev
npm --prefix apps/esim-desktop run build
```

### 4. AI Agent & MCP Server (`scripts/`)
```bash
python scripts/esim_ai_api.py
python scripts/test_mcp_server.py
# Start MCP server over stdio:
python scripts/esim_mcp_server.py
```

---

## Contributing & License

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md), [docs/ADDING_COMPONENTS.md](docs/ADDING_COMPONENTS.md), and [CHANGELOG.md](CHANGELOG.md).

OpenESIM is dual-licensed under either of:
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))
- **MIT License** ([LICENSE-MIT](LICENSE-MIT))

at your option. See [LICENSE](LICENSE) for details.
