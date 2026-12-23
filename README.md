# OpenESIM

[![Version](https://img.shields.io/badge/version-0.9.0-blue.svg)](CHANGELOG.md)
[![License](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-green.svg)](LICENSE-MIT)
[![Rust](https://img.shields.io/badge/core-Rust%20MNA-orange.svg)](crates/esim-core)
[![Tauri](https://img.shields.io/badge/desktop-Tauri%20v2-24C8DB.svg)](apps/esim-desktop)

**OpenESIM** is an open-source, mixed-mode, AI-native **Power Electronics & Control System Simulator** featuring a PSIM-style Desktop EDA CAD interface powered by a headless Rust MNA solver.

---

## Key Features

- **Fast Rust MNA Engine (`crates/esim-core`):** Transient simulation using `TR-BDF2` / `Backward Euler`, LU matrix caching, and exact switching event-queue interpolation.
- **Power Electronics & Closed-Loop Control:** DC/AC sources, R/L/C, Ideal Switch/MOSFET/IGBT/Diode, multi-ground schematics, and control blocks (`Constant`, `SineSource`, `Sum`, `Gain`, `Integrator`, `PI`, `Comparator`, `PWM`).
- **MCU Software-in-the-Loop (SIL):** Co-simulate C/C++ Arduino and STM32 firmware directly with power stages, complete with ADC sensing, synchronized `ShadowPwmGate`, and Serial Monitor logging.
- **PSIM-Style Schematic Editor & SIMVIEW (`apps/esim-ui`):** Orthogonal wire routing, live pre-simulation Linter, multi-screen waveform viewer, dual `X1`/`X2` cursors with AVG/RMS/Ripple/THD metrics, Linear & dB FFT spectrum, and SVG vector export.
- **AI-Native Schema v0.2 & CLI (`crates/esim-cli`):** Clean JSON schematic format that separates electrical netlists from `layout`, allowing scripts and AI agents (`scripts/esim_ai_api.py`) to tune parameters and run simulations headlessly without breaking schematic layouts.

---

## Monorepo Structure

- `crates/esim-core` — Headless Rust MNA solver, Schema v0.2, pre-simulation linter, metrics/FFT, MCU SIL runtime, and result I/O (zero UI code).
- `crates/esim-cli` — Command-line runner (`lint`, `run`, `fft`, `set-param`, `add-control`).
- `apps/esim-ui` — TypeScript + React + Vite Schematic Editor & SIMVIEW frontend.
- `apps/esim-desktop` — Tauri v2 desktop shell for native packaging (Windows x64 Portable `.exe`, NSIS, MSI).
- `examples/` — 1-click example circuits (Buck, Closed-Loop PI Buck, 3-Phase SPWM Inverter, Arduino MCU Buck PID).
- `scripts/esim_ai_api.py` — Python automation wrapper over `esim-cli`.

---

## Quick Start

### 1. Run Headless Rust Core & CLI (Requires Rust Toolchain)

```bash
cargo test --workspace
cargo run --release -p esim-cli -- lint examples/buck_converter.esim.json
cargo run --release -p esim-cli -- run examples/buck_converter.esim.json --json
cargo run --release -p esim-cli -- fft examples/spwm_inverter_3ph.esim.json "I(La)" --t-start 0.02 --t-end 0.06 --json
```

### 2. Preview Frontend UI in Browser (Requires Node.js 20+)

```bash
cd apps/esim-ui
npm install
npm run dev
```

*(Browser preview mode uses a lightweight mock adapter. For real Rust MNA simulation and native file dialogs, run or build the Tauri desktop app below.)*

### 3. Build Desktop App (`apps/esim-desktop`)

```bash
cd apps/esim-ui && npm install && cd ../esim-desktop && npm install
npm run build
```

Release artifacts are produced in `apps/esim-desktop/src-tauri/target/release/`:
- Portable binary: `esim-desktop.exe` (+ `WebView2Loader.dll`)
- Windows installers: `bundle/nsis/OpenESIM_0.9.0_x64-setup.exe` and `bundle/msi/OpenESIM_0.9.0_x64_en-US.msi`

---

## Known Limitations (v0.9.0)

- **MCU SIL Execution:** User C/C++ firmware compiled via `g++`/`clang++` runs in-process as an isolated per-instance shared library (`DLL`/`.so`/`.dylib`). Infinite loops (e.g., `while (1) {}`) or null-pointer dereferences inside user firmware can hang or crash the worker process. Out-of-process worker isolation is planned for a future milestone.
- **MCU Toolchain Requirement:** Running MCU SIL schematics requires `g++` (e.g., MinGW-w64 / MSYS2 on Windows) or `clang++` in `PATH`. Analog, power electronics, and control-block circuits work out of the box with no external compiler.
- **Communication Buses (`SPI` / `I2C` / `CAN`):** Currently implemented as TX-only Bus Monitor hooks logged into `SerialLogEntry` / `.esim.res` (`ESIMRES2`); `esim_spi_transfer` returns `0`.
- **STM32 Entrypoints:** Use `app_init(void)` and `HAL_TIM_PeriodElapsedCallback(TIM_HandleTypeDef* htim)` with `stm32_hal.h`. `PA0..PA7` support both digital input and ADC sensing (`adc_volts[0..7]`).
- **Windows SmartScreen:** Pre-1.0 Windows binaries are currently unsigned. Click **More info → Run anyway** on first launch.

---

## Contributing

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for development setup, testing gates, and schema guidelines.

## License

OpenESIM is dual-licensed under either of:

- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))
- **MIT License** ([LICENSE-MIT](LICENSE-MIT))

at your option.
