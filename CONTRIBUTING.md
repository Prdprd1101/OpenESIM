# Contributing to OpenESIM

Thank you for your interest in contributing to **OpenESIM**!

## Architecture & Separation of Concerns

To keep the simulation core fast, portable (Desktop + WebAssembly), and AI-friendly, please follow these workspace boundaries:

- **`crates/esim-core`** — Pure Rust headless MNA solver, Schema v1.0/v0.2, linter, metrics/FFT, thermal analysis, power library loader, and result I/O. **Must remain 100% UI-free and `wasm32-unknown-unknown` compatible** (native-only features like MCU DLL compilation stay gated behind `#[cfg(not(target_arch = "wasm32"))]`).
- **`crates/esim-wasm`** — `wasm-bindgen` bindings exposing `esim-core` to the browser Web Worker (`EngineClient` contract).
- **`crates/esim-cli`** — Headless CLI runner (`lint`, `run`, `fft`, `sweep`, `library-list`, `library-load`).
- **`apps/esim-ui`** — TypeScript + React + Vite Schematic Editor, SIMVIEW, and Thermal Panel. **No MNA solver equations in frontend code.**
- **`apps/esim-desktop`** — Tauri v2 desktop wrapper bridging `apps/esim-ui` to `crates/esim-core` over Raw Binary IPC.

## Adding New Components or Power Parts

See [**docs/ADDING_COMPONENTS.md**](docs/ADDING_COMPONENTS.md) for the complete 3-level guide:
1. **Level 1 (`library/*.json`)**: Add real MOSFET / IGBT / Diode datasheets including `params` and `thermal` (`e_on_mj`, `e_off_mj`, `v_ref`, `i_ref`, `r_th_jc`, `r_th_ca`, `t_amb`, `t_j_max`).
2. **Level 2 (`controls/`)**: Add new control blocks or use `CustomBlock` expressions.
3. **Level 3 (`components/` + `solver/`)**: Add new MNA electrical components.

## Automated Gate (Required Before Opening a PR)

```bash
# 1. Rust core, CLI & WASM unit/integration tests
cargo test --workspace

# 2. Rust clippy (zero warnings policy)
cargo clippy --workspace --all-targets -- -D warnings

# 3. WebAssembly target compilation check
cargo check --target wasm32-unknown-unknown -p esim-core -p esim-wasm

# 4. Tauri desktop backend unit tests
cargo test --manifest-path apps/esim-desktop/src-tauri/Cargo.toml --lib

# 5. Frontend TypeScript & Vite production build
npm --prefix apps/esim-ui run build

# 6. Python AI API & MCP Server smoke tests
python scripts/esim_ai_api.py
python scripts/test_mcp_server.py
```

## Pull Request Checklist

- [ ] PR is focused on a single feature, bug fix, part definition, or example circuit.
- [ ] Unit tests added for any solver, control block, thermal model, linter rule, or IPC change.
- [ ] Example circuits follow Schema v1.0/v0.2 conventions (`solver: "tr_bdf2"`, `probes: ["V(...)", "I(...)"]`, `Resistor`/`Capacitor` `rot: 0` vertical / `90` horizontal).
- [ ] All Automated Gate checks pass with **0 errors / 0 warnings**.
- [ ] No temporary build artifacts or personal notes are committed.

## Licensing

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in OpenESIM is dual-licensed under **Apache-2.0 OR MIT** ([LICENSE](LICENSE), [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)), without any additional terms or conditions.
