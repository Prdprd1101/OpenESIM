# Changelog

All notable changes to **OpenESIM** are documented in this file.

## [0.9.0] - 2026-12-23

Initial public open-source pre-1.0 release (dual-licensed under `Apache-2.0 OR MIT`).

### Added
- **Headless Rust MNA Solver (`crates/esim-core`):**
  - Transient Modified Nodal Analysis (MNA) with `TR-BDF2` and `Backward Euler` solvers, LU factorization caching, and exact zero-crossing event queue.
  - Power electronics primitives: `DCSource`, `ACSource`, `Resistor`, `Inductor`, `Capacitor`, `IdealDiode`, `IdealSwitch`, `MOSFET`, `IGBT`, `Ground` (with full multi-ground support), `VoltageProbe`, `DiffVoltageProbe`, `CurrentProbe`.
  - Closed-loop control blocks (`Constant`, `SineSource`, `Sum`, `Gain`, `Integrator`, `PI`, `Comparator`, `PWM`) with Kahn topological sorting and algebraic loop breaking.
  - Pre-simulation Linter (floating nodes, missing ground, timestep bounds, invalid/non-numeric params, undriven switch gate warnings).
  - Real FFT spectrum analysis, THD, window metrics (`avg`, `rms`, `min`, `max`, `ripple_pp`, DC-aware `overshoot_pct`), Min-Max waveform decimation, CSV export, and `.esim.res` (`ESIMRES2`) compressed binary results.
  - MCU Software-in-the-Loop (SIL) runtime supporting Arduino & STM32 C/C++ firmware (`g++`/`clang++`), `ShadowPwmGate` synchronization, ADC sensing, and TX serial/bus monitor logging.
- **CLI & AI Automation Interface (`crates/esim-cli`, `scripts/esim_ai_api.py`):**
  - Commands: `lint`, `run` (`--json`, `--csv`, `--res`, `--t-start`, `--t-end`), `set-param`, `add-control`, and `fft` (accepting standardized `V(...)` / `I(...)` probe names).
  - Schema v0.2 JSON format preserving 100% of schematic `layout` during automated parameter/control tuning.
- **PSIM-Style Desktop EDA CAD (`apps/esim-ui` + `apps/esim-desktop`):**
  - Interactive Schematic Editor with orthogonal wire routing, auto-junctions, multi-tab workspace, Undo/Redo, Library Browser, ElementBar with horizontal scroll controls, Properties Dialog with inline validation, and automatic control-loop layout.
  - Integrated SIMVIEW waveform viewer with multi-screen subplots, zoom box, Fit All, dual `X1`/`X2` cursors with live metrics, FFT Linear/dB view, Serial Monitor, and publication-grade SVG export.
  - Native Windows x64 Desktop packaging via Tauri v2 (Portable `.exe`, NSIS Setup, MSI Installer).
- **1-Click Examples (`examples/`):**
  - Open-loop Buck, Closed-loop PI Buck, Tuned PI Buck, 3-Phase SPWM Inverter, and Arduino MCU Buck PID (`firmware/buck_pid.cpp`).
