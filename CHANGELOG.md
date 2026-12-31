# Changelog

All notable changes to **OpenESIM** are documented in this file.

## [2.0.0] - 2026-12-30

Major **V2.0.0** release featuring the **Classic CAD (`V1.x.x`) Interface** with UI cleanup, a dedicated **3-Section Homepage** (`Start`, `Recent Files` up to 10 items, `Example Circuits`), **SIMVIEW Cursor Snap (`Abs`/`Rel` Max/Min)** + **Auto-Unit Engineering Formatter (`µV`–`MV`, `1–999`)**, and the critical **P0 3-Phase Motor Current Sign Fix** + V1.3 example cleanups.

### Added
- **Classic CAD Interface Polish & UI Cleanup (`apps/esim-ui`):**
  - Preserved the crisp **Classic CAD (`V1.x.x`)** Light & Dark engineering themes across both the main workspace and Homepage.
  - Removed redundant `(Click-to-Stamp)` tooltips and `tree-prefix` badges in the Library Browser for a cleaner workflow.
- **3-Section Homepage & Recent Files (`apps/esim-ui/src/panels/HomePage.tsx`, `TabBar.tsx`):**
  - Launches directly into a clean **Homepage** (instead of an empty `untitled` tab) organized into 3 sections: **Start** (`+ New Blank Schematic`, `Open File (.esim.json / .esim.res)`), **Recent Files** list (`localStorage`, up to 10 entries), and **Example Circuits** across `DC-DC`, `AC-DC`, and `DC-AC`.
  - Added Home (`#btn-home`) button in the TabBar and `Window → Home` menu entry; closing the last tab returns smoothly to Homepage.
- **SIMVIEW Cursor Snap (`Abs`/`Rel` Max/Min) & `µV` Auto-Unit Formatter (`crates/esim-core/src/metrics.rs`, `apps/esim-ui/src/waveform/`):**
  - Added exact raw-resolution `tMin` and `tMax` timestamps to `SignalMetrics` (100% backward-compatible).
  - Added `#sv-snap-bar` in SIMVIEW to snap `X1` or `X2` directly to **Abs Max**, **Abs Min** (visible window), **Rel Max**, or **Rel Min** (between `X1` and `X2`) on any selected signal.
  - Added `formatEngUnit` auto-unit engineering formatter (`nV`, `µV`, `mV`, `V`, `kV`, `MV` / `µA`, `mA`, `A`, `kA`, keeping mantissas in `1–999`) across Y-Axis ticks (Canvas + SVG export) and the measurement table.

### Fixed
- **`[P0]` 3-Phase Motor MNA Current Convention (`crates/esim-core/src/components/motors.rs`):**
  - Fixed inverted current injection sign in `stamp_star_delta_winding` for `InductionMotor`, `PMSM`, and `BLDC` so positive phase current follows the Passive Sign Convention (flowing into motor terminals, matching `CurrentProbe` with correlation > `+0.99` and stabilizing VFD DC-link bus voltage).
- **V1.3.0 Example Schematics (`examples/` & `apps/esim-ui/public/examples/`):**
  - Fixed `examples/dc_dc/buck_mcu_arduino.esim.json` (bundled `dc_dc/firmware/buck_pid.cpp`, aligned `D1`/`VP1`/`mcu1` label offset).
  - Expanded vertical phase spacing in `examples/dc_ac/Inverter_3ph_LCL_R.esim.json` and `examples/dc_ac/Inverter_3ph_dq_PI_R.esim.json` to prevent overlapping phase wires and labels.

## [1.3.0] - 2026-12-29

Major release adding **Power Electronics & Mechanical Level 2** components, **Multi-Tab + Single-Instance Desktop**, **SIMVIEW FFT Cursors & Frequency Table**, **3-Group Example Library (13 circuits)**, **`docs/AI_CIRCUIT_GUIDE.md`**, and complete QA fixes (`V1.3-00`–`V1.3-07`).

### Added
- **New Power Electronics Components (`crates/esim-core` + `apps/esim-ui`):**
  - `DCMotor` (armature $R_a, L_a$, $K_e, K_t$, optional `shaft` port, outputs `speed_rpm`, `torque_nm`, `omega`).
  - `Battery` (Thevenin $V_{oc}(\text{SOC}) + R_{\text{int}}$, live `soc` output & optional `soc_out` pin).
  - `PVPanel` (smooth analytical single-diode I-V curve supporting real MPPT control under changing irradiance/temperature).
- **Rotational Mechanical Level 2 (`crates/esim-core/src/components/mechanical.rs` + `apps/esim-ui`):**
  - Optional `shaft` port on all 4 motors (`DCMotor`, `PMSM`, `InductionMotor`, `BLDC`) with 100% backward compatibility.
  - `MechanicalLoad` (`constant`/`linear`/`quadratic`/`external`), `Inertia`, `Gearbox` (ratio $N$ & efficiency $\eta$), `SpeedTorqueSensor` (`rpm`/`omega`/`theta`/`torque`), and quadrature `Encoder` (`A`/`B`/`Z`, configurable `ppr` & `v_high`).
- **Multi-Tab Workspace & Single-Instance Desktop (`apps/esim-desktop`, `apps/esim-ui`):**
  - Added `tauri-plugin-single-instance` so launching OpenESIM or opening `.esim.json`/`.esim.res` files focuses the existing window and opens files as new tabs via `openesim:open-file-tab` (including initial CLI file arguments).
  - Enabled Multi-Tab bar (`+` new tab, multi-document switching) alongside a compact 14-button Element Bar and clean 9-category Library Browser (`Parts` tab hidden).
- **SIMVIEW FFT Cursors, Frequency Table & Zoom X (`apps/esim-ui/src/waveform/`):**
  - Interactive `X1`/`X2` cursors and horizontal `Zoom X` in FFT mode with auto-updating `Fmin`/`Fmax`, adaptive frequency tick precision, and dedicated frequency table (`Signal | F1 | F2 | dF | Mag1 | Mag2 | Fundamental | THD %`).
- **3-Group Example Circuits & AI Circuit Guide (`examples/`, `docs/AI_CIRCUIT_GUIDE.md`):**
  - Reorganized `File → Example` into 3 flyout categories (`DC-DC`, `AC-DC`, `DC-AC` — 13 verified circuits) and added `docs/AI_CIRCUIT_GUIDE.md` for AI-assisted circuit authoring.

### Fixed (`V1.3-00` – `V1.3-07`)
- **`ACSource` `Vpk` Alias (`[V1.3-00]`):** Unified `Vpk`/`vpk`/`v_amp`/`v_rms` handling across Rust solver, linter, and UI.
- **`Add` vs `Sum (Summer)` Disambiguation (`[V1.3-01]` & `[V1.3-03]`):** Separated labels and pin geometry cleanly and added `PIN_MISMATCH_LAYOUT` linter warning.
- **`PWMGate` / `PwmBlock` `invert` & `dead_time` (`[V1.3-02]`):** Added rising-edge turn-on dead-time delay after inversion to prevent bridge shoot-through.
- **`IdealSwitch` Label Offset & Mid-Wire Cleanup (`[V1.3-04]` & `[V1.3-05]`):** Adjusted `IdealSwitch` label position and cleaned up example mid-wire labels.
- **Extended Gate Driver Mapping (`[V1.3-06]`):** `netlist_sync` now maps `NotGate`, `DeadTime`, logic gates, flip-flops, and multiplexers as switch gate drivers.
- **`ClarkePark` / `InvPark` Multi-Output Pins & `auto_layout.ts` (`[V1.3-07]`):** Added explicit multi-output pins (`d`/`q` and `a`/`b`/`c`) and multi-output aware auto-layout so `Inverter_3ph_dq_PI_R` and `Inverter_3ph_FOC_PMSM` open with `0` linter errors.

## [1.2.0] - 2026-12-27

Major SIMVIEW ergonomics & precision upgrade, Auto-Cropped Schematic PNG Export, Drag-and-Drop file opening (Desktop + Web), Report V1.2.0 fixes, and reliable macOS CI/CD.

### Added
- **SIMVIEW Separate Zoom X & Zoom Y (`apps/esim-ui/src/waveform/SimviewModal.tsx`, `plot_renderer.ts`):**
  - Split zoom into dedicated **Zoom X** (horizontal time zoom) and **Zoom Y** (vertical amplitude zoom per subplot for inspecting switching ripple without changing the time window), plus **Fit All** to reset both axes.
  - Added **Finer Y-Axis Ticks** (height-aware 5–10 ticks with `2.5` nice-step intervals) across Canvas and SVG export.
  - Auto-switching time axis units (`ms` → `µs` → `ns`) with adaptive precision when zooming deeply.
- **Auto-Cropped Schematic PNG Export (`apps/esim-ui/src/canvas/renderer.ts`, `App.tsx`):**
  - Added `File → Export Schematic Image (PNG)...` exporting a tight bounding-box 2× DPR PNG around the circuit with `32px` padding.
- **Drag-and-Drop File Opening (Desktop + Web):**
  - Drag `.esim.json` or `.esim.res` files directly onto the OpenESIM window (HTML5 Drag-and-Drop on Web, native Tauri `dragDropEnabled` + `onDragDropEvent` on Desktop) with drop-zone overlay and unsaved-changes prompt.

### Fixed
- **Deep Horizontal Zoom Missing Waveform (`crates/esim-core/src/metrics.rs`):** Expanded `decimate_minmax` slice bounds to `[lo-1 .. hi+1]` so waveforms never disappear when zooming deeper than `dt`.
- **Stale `SimControl` Time Axis (`crates/esim-core/src/schema/canonical.rs`, `apps/esim-ui`):** Always apply the latest `SimControl` (`t_stop`/`dt_max` and aliases) over stale `circuit.simulation` values and reset `zoomRange` on every new simulation run.
- **SIMVIEW 1-Click Pan ↔ Cursor & Table Cleanup (`apps/esim-ui/src/waveform/SimviewModal.tsx`):** Clicking Cursor from Pan/Zoom X/Zoom Y switches immediately in 1 click without hiding cursors; removed noisy `Overshoot %` column from the cursor table.
- **Reset Component Rotation to `0°` (`apps/esim-ui/src/App.tsx`):** Reset `ghostRot: 0` whenever selecting a new tool or library part.
- **GitHub Actions macOS CI Reliability (`.github/workflows/release.yml`):** Separated `build-wasm` into a single `ubuntu-latest` job uploading an artifact, and sequenced `build-macos-x64` after `build-macos-arm64` to prevent 15-minute `macos-latest` runner queue cancellations.

## [1.1.1] - 2026-12-27

Hotfix release for Schematic Canvas scroll-wheel zoom and `SumBlock` double-negation.

### Fixed
- **Schematic Scroll-Wheel Zoom (`apps/esim-ui/src/App.tsx`):** Added `startupStage` to the canvas `wheel` listener `useEffect` dependencies so mouse-wheel zoom attaches reliably once the Startup Splash screen finishes and `<canvas>` mounts.
- **`SumBlock` Double-Negation (`crates/esim-core/src/controls/blocks.rs`, `apps/esim-ui/src/canvas/netlist_sync.ts`):** Prevented `SumBlock` from multiplying explicit `-` input signal prefixes with `params.signs = "+-"` (`(-1) × (-1) = +1`) and stripped redundant `signs`/`Signs` from `controls[].params` when `netlist_sync` encodes sign prefixes onto `in[]`.

## [1.1.0] - 2026-12-26

Major component library expansion, **Model Level 1/2 (Ideal vs Real Physics)**, 9-category full-name Library Browser, and critical Report #6 fixes.

### Added
- **9-Category Full-Name Component Library (`apps/esim-ui` + `crates/esim-core`):**
  - Reorganized Library Browser into 9 clear categories (`Passive`, `Switches`, `Active & Semiconductors`, `Sources`, `Math & Control`, `Digital & Logic`, `Motors`, `Probes & Ground`, `MCU & System`) with full descriptive component names.
- **Model Level 1 / Level 2 (Pure Physics — No Rating Warnings):**
  - `Level 1: Ideal` (default) vs `Level 2: Real (Physics)` for `Resistor` (self-heating `tempco`, `r_th`, `t_amb`), `Capacitor` (`esr`, `esl`, `r_leak`, `dc_bias_k`), `Inductor` (`dcr`, nonlinear saturation `i_sat`, `c_p`, `core_loss_k`), `IdealSwitch`/`MOSFET`/`IGBT` (`r_snubber`, `v_ce_sat`, `v_f_body`, `c_oss`), `Relay`, `Thyristor`, `TRIAC`, and `BJT`.
- **7-Group Component Expansion (Native Desktop, CLI & WebAssembly):**
  - **Active & Semiconductors:** `Relay`, `Thyristor` (`SCR`), `TRIAC`, `Optocoupler` (galvanic isolation), `BJT` (`NPN`/`PNP`), `OpAmp` (finite gain + rail clamp), `VoltageRegulator`, `ZenerDiode`, and `IsolatedGround` (`GNDn` with `1 GΩ` isolation bleed).
  - **6 New Sources:** `SquareVoltageSource` (alias `PulseVoltageSource`), `SawtoothVoltageSource` (`full`/`half` + `duty`), `MultiStepVoltageSource` (interactive `+ Add Step` table), `VoltageNoiseSource`, `CurrentNoiseSource`, and `DCCurrentSource`.
  - **Digital & Logic (12 blocks):** `AndGate`, `OrGate`, `XorGate`, `NotGate`, `NandGate`, `NorGate`, `XnorGate`, `Counter8Bit`, `DFlipFlop`, `SRLatch`, `Multiplexer`, `DeadTime`.
  - **Math & Control (10 new blocks):** `Add` (alias `Sum`), `Subtract`, `Multiply`, `Divide`, `Differentiator`, `Limiter`, `Abs`, `MinMax`, `Sqrt`, `LowPassFilter`.

### Fixed (Report #6)
- **AC Source + Voltage Probe Linter (`crates/esim-core/src/linter.rs`):** Fixed false `FLOATING_NODE` error when measuring a standalone Voltage Source (`ACSource`, `DCSource`, etc.) directly with a `VoltageProbe` / `DiffVoltageProbe`.
- **SIMVIEW Minimize White Screen (`apps/esim-ui/src/waveform/SimviewModal.tsx`):** Fixed React Rules of Hooks crash (`measureRows` `useMemo` moved before `if (minimized)` return) so minimizing and restoring SIMVIEW works cleanly without blanking the screen.

## [1.0.0] - 2026-12-25

First stable official release of **OpenESIM** — Cross-platform Power Electronics, Motor Drives, Thermal Analysis, MCU SIL, WebAssembly & MCP AI Agent Simulator (`Apache-2.0 OR MIT`).

### Added
- **Motor Drives, Transformer & FOC Control (`crates/esim-core`):**
  - `PMSM` ($dq0$), `InductionMotor` ($\alpha\beta$), `BLDC` (120° trapezoidal), and 4-pin `Transformer` with hidden winding nodes.
  - `PLL`, `ClarkePark`, `InvPark`, safe expression **`CustomBlock`**, `PulseVoltageSource`, `ACSource`, Electrical High-Z Gate on switches, real 0 V Ammeter `CurrentProbe`, and `t = 0` Operating Point IC (`[DEFERRED-P1-1]`).
- **Thermal & Switching/Conduction Loss Analysis (`thermal.rs`, `library/*.json`, `ThermalPanel.tsx`):**
  - Real power semiconductor datasheet library (`IRF540N`, `SiC_C3M0065090D`, `IRFP460`, `IKW40N120H3`, `FF450R12ME4`, `MUR1560`, `C3D10060A`, `half_bridge_leg`) with thermal parameters.
  - Per-device $P_{cond}, P_{sw}, P_{total}, T_j$ (`OVER TEMP` alert) and converter efficiency $\eta\%$ across CLI, Desktop IPC (`get_thermal_summary`), WebAssembly, and SIMVIEW/Inspector.
- **WebAssembly Engine (`crates/esim-wasm` + `wasm_worker.ts`):**
  - Zero-install browser execution via Rust `wasm32-unknown-unknown` in a Dedicated Web Worker + IndexedDB auto-save.
- **Multi-Threaded Batch Sweep & MCP Server (`esim-cli sweep`, `scripts/esim_mcp_server.py`):**
  - Multi-threaded parameter sweeps and 7-tool MCP Server (`lint_circuit`, `run_simulation`, `compute_fft`, `batch_parameter_sweep`, `list_library_parts`, `load_library_part`, `analyze_thermal_loss`).
- **Schematic & SIMVIEW UX Polish:**
  - Dual-Layer Canvas SIMVIEW with `rAF` throttling, Pan/Hand tool, Double-Click Add/Delete & Multi-Select Curves, Annotations (`rect`/`line`/`text`), wire colors, Copy/Paste (`Ctrl`/`Cmd`), Single-Tab Mode with 3-button dirty prompt, `Refresh (F5)`, OpenESIM App Icon & Splash Screen.
- **Cross-Platform CI/CD & Documentation:**
  - `.github/workflows/release.yml` for automated Windows (`.exe`/`.msi`/Portable `.zip`) and macOS (`.dmg` Apple Silicon + Intel) releases, plus `docs/ADDING_COMPONENTS.md`.

### Fixed & Improved (from v0.9.0)
- **Solver & Netlist Accuracy:**
  - Fixed floating-point time drift in `PwmBlock`, `PwmGate`, and `ShadowPwmGate` (`dt = 1 µs` over long runs no longer stretches pulses).
  - Replaced node-collapsing `CurrentProbe` with a real 0 V MNA Ammeter branch so custom probe names (e.g. `I(load)`) work reliably without overwriting named nodes like `vout`.
  - Fixed `t = 0` initial operating point (`v_init`/`i_init`) without causing `VOLTAGE_LOOP` when a capacitor is in parallel with a DC source.
  - Added `FLOATING_PROBE` and `DUPLICATE_PROBE_NAME` linter checks, plus Electrical High-Z Gate (`100 MΩ`) so resistors/sources wired to a MOSFET/IGBT gate no longer trigger false `FLOATING_NODE` errors.
- **SIMVIEW Performance & UX:**
  - Eliminated SIMVIEW lag on large datasets via Dual-Layer Canvas (`#sv-canvas` + `#sv-overlay-canvas`), `requestAnimationFrame` throttling, lazy signal fetching, and `WeakMap` min/max caching.
  - Fixed `Y-Axis Settings` dialog overflow, SIMVIEW persistence across re-runs, and physical units (`[A]`, `[RPM]`, `[N·m]`).
- **Schematic Editor & Startup:**
  - Fixed startup UI freeze by making `get_capabilities()` and `list_library_parts()` async (`spawn_blocking`) with `OnceLock` compiler caching and an opaque CAD Startup Splash Screen.
  - Fixed `SPWM Inverter` and `Buck Converter` 1-Click Examples (`DutyRef -> PWM` standardization, non-crossing 3-phase layout, visible Dynamic MCU box).
  - Added Single-Tab Mode with 3-button dirty prompt (`Save / Don't Save / Cancel`), Copy/Paste (`Ctrl`/`Cmd`), `Refresh (F5)`, multi-line Text Notes, scalar value preservation (`0.2` stays `0.2`), and macOS `Cmd` shortcuts + `clang++` fallback.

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
