# OpenESIM

[![Download Latest](https://img.shields.io/badge/Download-Windows%20v0.9.0-0078D4?style=for-the-badge&logo=windows)](https://github.com/Prdprd1101/OpenESIM/releases/latest)
[![License](https://img.shields.io/badge/License-Apache--2.0%20OR%20MIT-green?style=for-the-badge)](LICENSE-MIT)
[![Rust Core](https://img.shields.io/badge/Core-Rust%20MNA-orange?style=for-the-badge&logo=rust)](crates/esim-core)

**OpenESIM** is a free, open-source, PSIM-style **Power Electronics & Control System Simulator** powered by a fast headless Rust MNA solver — with built-in schematic editing, SIMVIEW waveform/FFT analysis, closed-loop control blocks, and Arduino/STM32 C++ MCU co-simulation.

---

## Download & Install (For Users — Windows 10 / 11 64-bit)

> **Important:** Do **not** click the green `Code → Download ZIP` button if you just want to run the app (that downloads the source code). Download the ready-to-run installer from [**Releases**](https://github.com/Prdprd1101/OpenESIM/releases/latest) instead:

| Package | Best For | How to Run |
| :--- | :--- | :--- |
| **`OpenESIM_0.9.0_x64-setup.exe`** *(Recommended)* | Most users | Double-click to install like any Windows app, then launch **OpenESIM** from Start Menu |
| **`OpenESIM-v0.9.0-windows-x64-portable.zip`** | No installation / USB | Extract the entire `.zip` folder first, then double-click `esim-desktop.exe` |
| **`OpenESIM_0.9.0_x64_en-US.msi`** | Lab / IT deployment | Standard Windows MSI installer |

### First-Time Launch (Windows SmartScreen)
Because OpenESIM `v0.9.0` is an unsigned open-source pre-release, Windows may show *"Windows protected your PC"* on the first launch:
1. Click **More info**
2. Click **Run anyway**

### 3-Step Quick Start
1. **Launch OpenESIM** — an example Buck Converter circuit opens automatically (or open more via **File → Open Example**, such as *Closed-Loop Buck (PI)* or *3-Phase SPWM Inverter*).
2. **Press `F8`** (or click the green **Run Simulation** button) to run the Rust MNA solver.
3. **Inspect waveforms in SIMVIEW** — drag cursors `X1`/`X2` for live `AVG / RMS / Ripple`, toggle **FFT (Linear / dB)**, or export **PNG / SVG / CSV**.

*(Analog, power electronics, and control-block circuits work immediately with nothing else to install. Only MCU C/C++ firmware simulation requires `g++` or `clang++` in `PATH`.)*

---

## Key Features

- **Fast Rust MNA Solver (`crates/esim-core`):** Transient `TR-BDF2` / `Backward Euler`, LU matrix caching, and exact zero-crossing switching interpolation.
- **Power Electronics & Closed-Loop Control:** DC/AC sources, R/L/C, Ideal Switch/MOSFET/IGBT/Diode, multi-ground schematics, and control blocks (`Constant`, `SineSource`, `Sum`, `Gain`, `Integrator`, `PI`, `Comparator`, `PWM`).
- **MCU Software-in-the-Loop (SIL):** Co-simulate Arduino & STM32 C/C++ firmware with power stages, ADC sensing, synchronized `ShadowPwmGate`, and Serial Monitor logging.
- **PSIM-Style Schematic Editor & SIMVIEW (`apps/esim-ui`):** Orthogonal wiring, live pre-simulation Linter, multi-screen subplots, dual `X1`/`X2` cursors, Linear/dB FFT, and SVG/PNG/CSV export.
- **AI-Native Schema v0.2 & Headless CLI (`crates/esim-cli`):** Clean JSON schematic format that separates electrical netlists from `layout`, enabling automated parameter tuning via CLI or Python (`scripts/esim_ai_api.py`).

---

## Known Limitations (v0.9.0)

- **MCU SIL Execution:** Compiled user C/C++ firmware runs in-process as an isolated per-instance shared library (`DLL`/`.so`/`.dylib`). Infinite loops or null-pointer dereferences inside user firmware can hang or crash the worker process.
- **MCU Toolchain Requirement:** Compiling MCU firmware requires `g++` (e.g. MinGW-w64 / MSYS2) or `clang++` in `PATH`.
- **Communication Buses (`SPI` / `I2C` / `CAN`):** Currently TX-only Bus Monitor hooks logged into `SerialLogEntry` / `.esim.res` (`ESIMRES2`); `esim_spi_transfer` returns `0`.
- **STM32 Entrypoints:** Use `app_init(void)` and `HAL_TIM_PeriodElapsedCallback(TIM_HandleTypeDef* htim)` with `stm32_hal.h`. `PA0..PA7` support digital input and ADC sensing (`adc_volts[0..7]`).

---

## For Developers (Build from Source)

### Monorepo Structure
- `crates/esim-core` — Headless Rust MNA solver, Schema v0.2, linter, metrics/FFT, MCU SIL, result I/O (zero UI code).
- `crates/esim-cli` — Headless CLI (`lint`, `run`, `fft`, `set-param`, `add-control`).
- `apps/esim-ui` — TypeScript + React + Vite Schematic Editor & SIMVIEW frontend.
- `apps/esim-desktop` — Tauri v2 desktop wrapper (Windows x64 Portable `.exe`, NSIS, MSI).
- `examples/` — 1-click example circuits & Arduino firmware (`firmware/buck_pid.cpp`).
- `scripts/esim_ai_api.py` — Python wrapper over `esim-cli`.

### Run Rust Core & CLI (Requires Rust)
```bash
cargo test --workspace
cargo run --release -p esim-cli -- lint examples/buck_converter.esim.json
cargo run --release -p esim-cli -- run examples/buck_converter.esim.json --json
cargo run --release -p esim-cli -- fft examples/spwm_inverter_3ph.esim.json "I(La)" --t-start 0.02 --t-end 0.06 --json
```

### Preview Web UI (Requires Node.js 20+)
```bash
cd apps/esim-ui
npm install
npm run dev
```

### Build Desktop App (`apps/esim-desktop`)
```bash
cd apps/esim-ui && npm install && cd ../esim-desktop && npm install
npm run build
```

---

## Contributing & License

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) and [CHANGELOG.md](CHANGELOG.md).

OpenESIM is dual-licensed under either of:
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))
- **MIT License** ([LICENSE-MIT](LICENSE-MIT))

at your option.
