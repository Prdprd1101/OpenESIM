<p align="center">
  <img src="docs/images/logo.png" width="180" alt="OpenESIM Logo" />
</p>

<h1 align="center">OpenESIM</h1>

<p align="center">
  <a href="https://github.com/Prdprd1101/OpenESIM/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%20v2.0.0-0078D4?style=for-the-badge&logo=windows" alt="Download Latest" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0%20OR%20MIT-green?style=for-the-badge" alt="License" /></a>
  <a href="crates/esim-core"><img src="https://img.shields.io/badge/Core-Rust%20MNA%20%2B%20WASM-orange?style=for-the-badge&logo=rust" alt="Rust Core" /></a>
</p>

**OpenESIM v2.0.0** is a free, open-source, AI-native **Power Electronics, Motor Drives & Control System Simulator** powered by a fast headless Rust MNA solver — running natively on **Windows & macOS Desktop (Tauri v2)**, in the **Browser (WebAssembly)**, and headlessly via **CLI / Python / MCP Server**.

> **⚠️ Legal Disclaimer & No Liability:** OpenESIM is early-stage open-source software provided **"AS IS"** without any warranty. It is intended for **education, learning, research, and prototyping only** — **NOT** for industrial, commercial, or safety-critical engineering designs. The authors and contributors accept **no legal liability** for any hardware damage, injury, financial loss, or design failure resulting from its use. See [Disclaimer & Limitation of Liability](#disclaimer--limitation-of-liability) below.

---

## Screenshots

| Schematic Editor (`buck_closed_loop_pi`) |
| :---: |
| ![OpenESIM Schematic Editor](docs/images/schematic-editor.png) |

| SIMVIEW Waveform Viewer (`X1`/`X2` Cursors & Live Measurements) |
| :---: |
| ![OpenESIM SIMVIEW Waveform Viewer](docs/images/simview-waveforms.png) |

---

## Download & Install (For Users — Windows 10 / 11 64-bit)

> **Important:** Download the ready-to-run installer from [**Releases**](https://github.com/Prdprd1101/OpenESIM/releases/latest) instead of `Code → Download ZIP`:

| Package | Best For | How to Run |
| :--- | :--- | :--- |
| **`OpenESIM_2.0.0_x64-setup.exe`** *(Recommended)* | Most users | Double-click to install, then launch **OpenESIM** from Start Menu |
| **`OpenESIM_2.0.0_x64_en-US.msi`** | Lab / IT deployment | Standard Windows MSI installer |
| **`esim-desktop.exe`** *(Portable)* | No installation / USB | Extract portable folder and double-click `esim-desktop.exe` |

### First-Time Launch (Windows SmartScreen)
Because OpenESIM is an unsigned open-source release, Windows may show *"Windows protected your PC"* on first launch: click **More info** → **Run anyway**.

### Download & First-Time Launch on macOS (Apple Silicon & Intel)
Download `OpenESIM_2.0.0_universal.dmg` (Universal — Apple Silicon M1–M4 & Intel) from [**Releases**](https://github.com/Prdprd1101/OpenESIM/releases/latest), drag **OpenESIM.app** into **Applications**, and bypass macOS Gatekeeper on first launch using either method:
1. **Right-click (or Control-click)** `OpenESIM.app` → **Open** → **Open**
2. Or run in Terminal:
   ```bash
   xattr -cr /Applications/OpenESIM.app
   ```

### 3-Step Quick Start
1. **Launch OpenESIM** — open any built-in Example Circuit from the **Homepage** or **File → Example**:
   - **Buck Converter** (`24V → 12V`, `DutyRef → PWM`)
   - **Closed-Loop Buck (PI)** (`TR-BDF2`, `Vout = 12.0V`)
   - **3-Phase SPWM Inverter** (50 Hz / 5 kHz + FFT/THD)
   - **MCU Buck PID (Arduino C++)** (Real C++ SIL + Serial Monitor)
   - **PMSM FOC Motor Drive** ($dq0$ motor + `ClarkePark` / `InvPark` + `PI`)
2. **Press `F8`** (or click **Run Simulation**) to execute the Rust MNA solver.
3. **Inspect results** — drag `X1`/`X2` cursors in **SIMVIEW** for live `AVG / RMS / Ripple`, switch to **FFT (Linear / dB)**, open **Simulate → Thermal & Loss Analysis** ($P_{cond}$, $P_{sw}$, $T_j$, $\eta\%$), or export **PNG / SVG / CSV / `.esim.res`**.

---

## What's New in v2.0.0

- **Classic CAD (`V1.x.x`) Interface & 3-Section Homepage:** Crisp Light/Dark Classic CAD theme across workspace and Homepage, featuring **Start** (`New Blank Schematic`, `Open File`), **Recent Files** list (up to 10 files), and **Example Circuits** (`DC-DC`, `AC-DC`, `DC-AC`).
- **SIMVIEW Cursor Snap (`Abs`/`Rel` Max/Min):** Snap `X1` or `X2` directly to raw-resolution **Abs Max**, **Abs Min**, **Rel Max**, or **Rel Min** on any selected signal via `SignalMetrics` (`tMin`/`tMax`).
- **SIMVIEW Auto-Unit Engineering Formatter (`µV`–`MV`):** Automatic `1–999` engineering unit scaling (`nV`, `µV`, `mV`, `V`, `kV`, `MV` / `µA`, `mA`, `A`, `kA`) on Y-Axis ticks (Canvas + SVG export) and the measurement table.
- **`[P0]` 3-Phase Motor MNA Current Sign Fix:** Corrected `InductionMotor`, `PMSM`, and `BLDC` phase current convention in `motors.rs` (Passive Sign Convention, `CurrentProbe` correlation > `+0.99`, stable VFD DC-link).
- **Cleaned Example Schematics:** Fixed `buck_mcu_arduino` (bundled `dc_dc/firmware/buck_pid.cpp`), `Inverter_3ph_LCL_R`, and `Inverter_3ph_dq_PI_R` phase spacing.
- Full history: see [**CHANGELOG.md**](CHANGELOG.md).

---

## Key Features (v2.0.0)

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
- `docs/AI_CIRCUIT_GUIDE.md` — Complete AI authoring guide for generating valid OpenESIM v1.3.0 schematics, pin geometries, and headless CLI/MCP workflows.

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

## Disclaimer & Limitation of Liability

**OpenESIM** is an independent, community-driven open-source project provided strictly **"AS IS"** and **"AS AVAILABLE"**, without warranty of any kind, express or implied, including but not limited to the warranties of merchantability, fitness for a particular purpose, accuracy, or non-infringement.

- **Early-Stage Software:** OpenESIM is under active development and may contain bugs, numerical inaccuracies, or incomplete physical models. Simulation waveforms, FFT/THD metrics, thermal/loss estimates ($P_{cond}, P_{sw}, T_j, \eta\%$), and MCU SIL outputs are **not certified** and must not be relied upon as sole engineering verification.
- **Not for Industrial or Safety-Critical Use:** This software is **NOT recommended** for industrial production, commercial product sign-off, high-voltage/power-grid protection, automotive, aerospace, medical, or any safety-critical / life-safety applications. It is intended strictly for educational, academic, experimental, and prototyping purposes.
- **No Legal Responsibility / Limitation of Liability:** In no event shall the authors, maintainers, or copyright holders be liable for any claim, damages, or other legal liability—whether in an action of contract, tort (including negligence), or otherwise—arising from, out of, or in connection with the software or the use or other dealings in the software, including but not limited to physical hardware damage, electrical hazards, fire, personal injury, data loss, or financial loss.
- **User Responsibility:** You assume **100% of the risk** when using OpenESIM. Always independently verify circuit designs, component ratings, thermal margins, and safety protections using certified tools and standard engineering practices before building, testing, or energizing any physical hardware.

---

## Contributing & License

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md), [docs/ADDING_COMPONENTS.md](docs/ADDING_COMPONENTS.md), and [CHANGELOG.md](CHANGELOG.md).

OpenESIM is dual-licensed under either of:
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))
- **MIT License** ([LICENSE-MIT](LICENSE-MIT))

at your option. See [LICENSE](LICENSE) for details.
