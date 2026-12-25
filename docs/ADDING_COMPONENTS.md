# Adding Components & Parts to OpenESIM (KMUTT-ESIM)

This guide explains how both **human contributors** and **AI agents** can add new power parts, control blocks, and electrical MNA components to OpenESIM cleanly across Backend (`crates/esim-core`) and Frontend (`apps/esim-ui`).

---

## Level 1: Add a Real Semiconductor Part in `library/` JSON (No Code Required)

Use this when the electrical model already exists (`MOSFET`, `IGBT`, `IdealDiode`, `Subcircuit`) and you want to add real datasheet parameters (e.g. a new SiC MOSFET or Schottky Diode).

1. Create a JSON file under the appropriate folder:
   - `library/mosfets/<PART_ID>.json`
   - `library/igbts/<PART_ID>.json`
   - `library/diodes/<PART_ID>.json`
   - `library/subcircuits/<PART_ID>.json`
2. Follow the standard `LibraryPart` schema (`crates/esim-core/src/library.rs`):
   ```json
   {
     "part_id": "IRF540N",
     "category": "MOSFET",
     "manufacturer": "Infineon",
     "description": "100V 33A N-Channel Power MOSFET (TO-220)",
     "component_type": "MOSFET",
     "params": {
       "r_on": 0.044,
       "r_off": 1e6,
       "v_ds_max": 100,
       "i_d_max": 33,
       "v_gs_th": 3.0
     }
   }
   ```
3. Verify immediately via CLI and tests:
   ```bash
   cargo test -p esim-core library::tests
   esim-cli library-list --query IRF540N
   esim-cli library-load IRF540N
   ```

The new part is automatically picked up by `esim-core::library`, `esim-cli`, the MCP server (`list_library_parts` / `load_library_part`), and the Desktop Library Browser.

---

## Level 2: Add a New Control Block (Signal-Flow Domain)

Use this for math/control blocks executed in topological order (`ControlGraph`) before each MNA time step (e.g. `LowPassFilter`, `Saturator`, `DQDecoupler`, `PLL`, `ClarkePark`, `InvPark`).

### Backend (`crates/esim-core`)
1. **`crates/esim-core/src/controls/blocks.rs`**:
   - Define a struct implementing `ControlBlock`:
     - `id()`, `inputs()`, `output()`
     - `evaluate(&mut self, signals, dt, time) -> f64`
     - Override `is_stateful_delay() -> true` if the block contains state/integration that breaks algebraic loops.
     - Override `extra_output_names()` and `extra_outputs()` if the block emits multiple signals (e.g. `<id>.q`, `<id>.freq_hz`).
     - Override `next_event_time()` if the block generates discrete switching events (like `PWM`).
2. **`crates/esim-core/src/controls/mod.rs`**:
   - Register the new block type and any aliases in `ControlGraph::from_defs()`.
   - Add a unit test under `controls::tests`.
3. **`crates/esim-core/src/schema/canonical.rs`**:
   - Add the block type name to `is_ui_only_type()` (so UI-placed control symbols in `electrical[]` are stripped before MNA stamping) and normalize any aliases in `canonical_controls`.
4. **`crates/esim-core/src/linter.rs`**:
   - If the block emits extra signals (`extra_output_names()`), register them in `known_signals` and `driven_gate_signals` so downstream blocks don't trigger `UNKNOWN_CONTROL_SIGNAL`.

### Frontend (`apps/esim-ui`)
5. **`apps/esim-ui/src/symbols/iec_symbols.ts`**:
   - Add the symbol definition (pins, `defaultParams`, `domain: "control"`, canvas draw callback, ElementBar SVG).
6. **`apps/esim-ui/src/canvas/netlist_sync.ts`**:
   - Map wired input/output pins into `circuit.controls[]`.

---

## Level 3: Add a New Electrical Component (MNA Domain)

Use this for physical electrical elements that stamp conductances, current sources, or voltage-source branches into the Modified Nodal Analysis (MNA) matrix (e.g. `PulseVoltageSource`, `Transformer`, `PMSM`, `InductionMotor`, `BLDC`, `CurrentProbe`).

### Backend (`crates/esim-core`)
1. **`crates/esim-core/src/components/`**:
   - Implement the `Component` trait (`crates/esim-core/src/components/mod.rs`):
     - `stamp(&self, mna, dt, time)` — stamp Backward Euler companion model (`stamp_conductance`, `stamp_current_source`, `stamp_voltage_source`, `stamp_transformer`).
     - `stamp_stage(...)` — optionally implement 2-stage TR-BDF2 (`TrBdf2Stage1` / `TrBdf2Stage2`).
     - `stamp_ic(&self, mna, dt, time)` — stamp `t = 0` initial operating point without creating voltage-source loops.
     - `update_state(...)` / `update_stage_state(...)` — commit dynamic state (`v_prev`, `i_prev`, motor `omega_m`/`theta_e`, etc.).
     - `snapshot_state()` & `restore_state()` — **required** for any stateful component so PWL step-halving and TR-BDF2 fallback can roll back cleanly.
     - `state_bit(time)` & `next_event_time(current_time)` — required for switching/pulsed elements to integrate with `LuCache` and `EventQueue`.
     - `check_nonlinear_state(solution)` — required for piecewise-linear elements (diodes, electrical-gate switches).
     - `current_probe(...)` & `extra_probes(...)` — publish `<id>.i` and any extra telemetry (e.g. `<id>.rpm`, `<id>.torque_e`).
   - Need internal nodes (e.g. series winding resistance in `Transformer`)? Allocate them via `node_map.allocate_hidden_node()` so they stay out of `signals`.
2. **`crates/esim-core/src/schema/canonical.rs`**:
   - Canonicalize parameter aliases and node counts in `canonicalize_for_simulation()`.
3. **`crates/esim-core/src/solver/mod.rs`**:
   - Instantiate the component in `run_simulation_with_options()`.
   - Add an analytical / physics accuracy unit test in `solver::tests`.
4. **`crates/esim-core/src/linter.rs`**:
   - Add numeric parameter keys to `numeric_param_keys_for_electrical()`.
   - Add range checks (`INVALID_PARAM`), `voltage_sources` loop checks (if it stamps an ideal voltage source), and extra signal names to `known_signals`.

### Frontend (`apps/esim-ui`)
5. **`apps/esim-ui/src/symbols/iec_symbols.ts`** & **`apps/esim-ui/src/canvas/netlist_sync.ts`**:
   - Add the IEC/IEEE symbol, pin coordinates on the 20 px grid, `defaultParams`, and netlist extraction.

---

## Verification Checklist

Before opening a PR or completing a task:
```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p esim-cli
python scripts/esim_ai_api.py
python scripts/test_mcp_server.py
```
