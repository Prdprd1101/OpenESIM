# Contributing to OpenESIM

Thank you for your interest in contributing to **OpenESIM**!

## Architecture & Separation of Concerns

To keep the simulation core fast, testable, and AI-friendly, please follow these workspace boundaries:

- **`crates/esim-core`** — Pure Rust headless MNA solver, Schema v0.2, linter, metrics/FFT, MCU SIL runtime, and result I/O. **Must remain 100% UI-free.**
- **`crates/esim-cli`** — Headless CLI runner for automated testing, scripting, and AI agent integration.
- **`apps/esim-ui`** — TypeScript + React + Vite Schematic Editor & SIMVIEW frontend. **No MNA solver math in frontend code.**
- **`apps/esim-desktop`** — Tauri v2 desktop wrapper bridging `apps/esim-ui` to `crates/esim-core` over IPC.

## Development Setup

### Prerequisites
- **Rust** (stable toolchain via `rustup`)
- **Node.js** (v20+) & `npm`
- **C++ Compiler** (`g++` / MinGW-w64 or `clang++` in `PATH`) — only required for MCU SIL firmware tests
- **Python 3.10+** — optional, for `scripts/esim_ai_api.py`

### Running Tests & Checks

Before opening a Pull Request, please verify all gates pass:

```bash
# Rust core & CLI unit/integration tests
cargo test --workspace

# Rust linter (zero warnings policy)
cargo clippy --workspace --all-targets -- -D warnings

# Tauri desktop backend unit tests
cargo test --manifest-path apps/esim-desktop/src-tauri/Cargo.toml --lib

# Frontend TypeScript & Vite production build
npm --prefix apps/esim-ui run build
```

## Pull Request Guidelines

1. Keep PRs focused on a single feature, bug fix, or circuit example.
2. Add unit tests for any solver, control block, linter rule, or IPC change.
3. Use standardized Schema v0.2 conventions in example circuits:
   - `simulation.solver`: `"tr_bdf2"`
   - `probes`: `["V(node)", "I(comp)"]`
   - `Resistor` / `Capacitor` rotation: `rot: 0` (vertical), `rot: 90` (horizontal)
4. Verify no temporary build files or personal notes are committed.

## Licensing

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in OpenESIM is dual-licensed under **Apache-2.0 OR MIT** (`LICENSE-APACHE` and `LICENSE-MIT`), without any additional terms or conditions.
