"""
OpenESIM AI API (Python wrapper over `esim-cli`).

Allows AI agents or scripts to:
- Load / inspect `.esim.json` Schema v0.2 files
- Modify electrical/control parameters while preserving `layout` 100%
- Add control blocks (`Constant`, `Sum`, `PI`, `PWM`, etc.) without touching `layout`
- Run pre-simulation linting, transient MNA simulations (Backward Euler / TR-BDF2), and Real FFT
- Export CSV and compressed `.esim.res` result files
- Run automated closed-loop PI tuning demos (`tune_buck_pi_demo`)
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any, Optional

REPO_ROOT = Path(__file__).resolve().parent.parent


def _find_cli_cmd() -> list[str]:
    """Locate compiled `esim-cli` binary or fall back to `cargo run`."""
    candidates = [
        REPO_ROOT / "target" / "release" / "esim-cli.exe",
        REPO_ROOT / "target" / "release" / "esim-cli",
        REPO_ROOT / "target" / "debug" / "esim-cli.exe",
        REPO_ROOT / "target" / "debug" / "esim-cli",
    ]
    for bin_path in candidates:
        if bin_path.is_file():
            return [str(bin_path)]
    cargo = shutil.which("cargo") or str(Path.home() / ".cargo" / "bin" / "cargo.exe")
    return [cargo, "run", "-q", "-p", "esim-cli", "--"]


def _run_cli(args: list[str], allow_lint_fail: bool = False) -> dict[str, Any]:
    cmd = _find_cli_cmd() + args
    env = os.environ.copy()
    cargo_bin = str(Path.home() / ".cargo" / "bin")
    if cargo_bin not in env.get("PATH", ""):
        env["PATH"] = f"{cargo_bin}{os.pathsep}{env.get('PATH', '')}"

    proc = subprocess.run(
        cmd,
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
        env=env,
    )
    if proc.returncode != 0 and not (allow_lint_fail and proc.returncode == 2):
        raise RuntimeError(
            f"esim-cli failed (code {proc.returncode}): {proc.stderr.strip() or proc.stdout.strip()}"
        )
    return json.loads(proc.stdout)


def load_circuit(path: str | Path) -> dict[str, Any]:
    """Load an `.esim.json` circuit file as a Python dictionary."""
    with open(path, "r", encoding="utf-8") as f:
        return json.load(f)


def set_param(
    path: str | Path,
    comp_id: str,
    param: str,
    value: float | str,
    out_path: Optional[str | Path] = None,
) -> dict[str, Any]:
    """Update an electrical or control parameter via `esim-cli set-param` (preserves `layout` 100%)."""
    args = ["set-param", str(path), comp_id, param, str(value)]
    if out_path is not None:
        args += ["-o", str(out_path)]
    return _run_cli(args)


def add_control_block(
    path: str | Path,
    block: dict[str, Any],
    out_path: Optional[str | Path] = None,
) -> dict[str, Any]:
    """Add a control block via `esim-cli add-control` without modifying `layout`."""
    args = ["add-control", str(path), json.dumps(block)]
    if out_path is not None:
        args += ["-o", str(out_path)]
    return _run_cli(args)


def lint(path: str | Path) -> dict[str, Any]:
    """Run pre-simulation linter and return `{ valid, diagnostics }`."""
    return _run_cli(["lint", str(path), "--json"], allow_lint_fail=True)


def run_simulation(
    path: str | Path,
    csv_path: Optional[str | Path] = None,
    res_path: Optional[str | Path] = None,
    t_start: Optional[float] = None,
    t_end: Optional[float] = None,
) -> dict[str, Any]:
    """Run transient simulation and return JSON summary with `metrics` and `diagnostics`."""
    args = ["run", str(path), "--json"]
    if csv_path is not None:
        args += ["--csv", str(csv_path)]
    if res_path is not None:
        args += ["--res", str(res_path)]
    if t_start is not None:
        args += ["--t-start", str(t_start)]
    if t_end is not None:
        args += ["--t-end", str(t_end)]
    return _run_cli(args, allow_lint_fail=True)


def run_fft(
    path: str | Path,
    signal: str,
    t_start: Optional[float] = None,
    t_end: Optional[float] = None,
) -> dict[str, Any]:
    """Run simulation and compute Real FFT spectrum & THD (%) via `esim-cli fft`."""
    args = ["fft", str(path), signal, "--json"]
    if t_start is not None:
        args += ["--t-start", str(t_start)]
    if t_end is not None:
        args += ["--t-end", str(t_end)]
    return _run_cli(args)


def get_metrics(
    path: str | Path,
    signal: Optional[str] = None,
    t_start: Optional[float] = None,
    t_end: Optional[float] = None,
) -> dict[str, Any]:
    """Run simulation and return metrics dict (for one signal or all probes)."""
    res = run_simulation(path, t_start=t_start, t_end=t_end)
    if not res.get("valid", False):
        raise RuntimeError(f"Simulation invalid: {res.get('diagnostics')}")
    metrics = res["metrics"]
    if signal is not None:
        if signal not in metrics:
            raise KeyError(f"Signal '{signal}' not found in metrics: {list(metrics.keys())}")
        return metrics[signal]
    return metrics


def tune_buck_capacitor_demo(
    src_file: Path = REPO_ROOT / "examples" / "buck_converter.esim.json",
    out_file: Path = REPO_ROOT / "examples" / "buck_converter_tuned.esim.json",
    target_ripple_pp: float = 0.25,
) -> dict[str, Any]:
    """
    Phase 1 AI Loop demo:
    Iteratively increases `C1` until `vout` ripplePp < `target_ripple_pp`,
    then verifies `layout` is 100% preserved.
    """
    original = load_circuit(src_file)
    shutil.copyfile(src_file, out_file)

    c_val = 100e-6
    history = []

    for iteration in range(1, 8):
        set_param(out_file, "C1", "c", c_val)
        sim = run_simulation(out_file)
        if not sim.get("valid"):
            raise RuntimeError(f"Lint failed: {sim['diagnostics']}")
        vout = sim["metrics"].get("V(vout)") or sim["metrics"]["vout"]
        history.append(
            {
                "iter": iteration,
                "C1_uF": round(c_val * 1e6, 2),
                "vout_avg": round(vout["avg"], 4),
                "vout_ripplePp": round(vout["ripplePp"], 4),
            }
        )
        print(
            f"[AI Tune #{iteration}] C1={c_val*1e6:.1f}uF -> "
            f"Vout_avg={vout['avg']:.4f}V, Ripple_pp={vout['ripplePp']:.4f}V"
        )
        if vout["ripplePp"] <= target_ripple_pp:
            break
        c_val *= 2.0

    tuned = load_circuit(out_file)
    assert tuned["layout"] == original["layout"], "Layout was NOT preserved!"
    print(f"SUCCESS: Layout preserved 100% in {out_file.name}")
    return {"out_file": str(out_file), "history": history, "layout_preserved": True}


def tune_buck_pi_demo(
    src_file: Path = REPO_ROOT / "examples" / "buck_converter.esim.json",
    out_file: Path = REPO_ROOT / "examples" / "buck_converter_pi_tuned.esim.json",
    v_ref: float = 12.0,
    max_overshoot_pct: float = 5.0,
) -> dict[str, Any]:
    """
    Phase 2 AI Closed-Loop PI Tuning Demo:
    1. Copies open-loop Buck Converter (`examples/buck_converter.esim.json`).
    2. Switches solver to `tr_bdf2` and wires `S1.gate` -> `"gate1"` (closed-loop).
    3. Adds `Constant` + `Sum` + `PI` + `PWM` via `add_control_block()` without touching `layout`.
    4. Tunes `(kp, ki)` until `overshootPct < 5%` and steady-state `Vout = 12.0V ± 1%`.
    5. Verifies original `layout` is 100% preserved for Frontend Auto-Layout.
    """
    original = load_circuit(src_file)
    circuit = load_circuit(src_file)
    circuit["simulation"]["solver"] = "tr_bdf2"
    circuit["simulation"]["t_stop"] = 0.03
    for comp in circuit["electrical"]:
        if comp["id"] == "S1":
            comp["gate"] = "gate1"
            comp["params"].pop("duty", None)
            comp["params"].pop("freq", None)

    with open(out_file, "w", encoding="utf-8") as f:
        json.dump(circuit, f, indent=2)

    # Inject control blocks via CLI (leaves `layout` untouched)
    add_control_block(
        out_file,
        {"id": "Vref", "type": "Constant", "in": [], "out": "ref_v", "params": {"value": v_ref}},
    )
    add_control_block(
        out_file,
        {"id": "Err", "type": "Sum", "in": ["ref_v", "-vout"], "out": "err_v", "params": {}},
    )
    add_control_block(
        out_file,
        {
            "id": "PI1",
            "type": "PI",
            "in": ["err_v"],
            "out": "ctrl_v",
            "params": {"kp": 0.01, "ki": 20.0, "min": 0.05, "max": 0.95},
        },
    )
    add_control_block(
        out_file,
        {"id": "PWM1", "type": "PWM", "in": ["ctrl_v"], "out": "gate1", "params": {"freq": 20000.0}},
    )

    # Candidate (kp, ki) schedule: increase phase margin (higher kp/ki ratio) to damp overshoot
    candidates = [
        (0.08, 120.0),
        (0.04, 60.0),
        (0.02, 30.0),
        (0.018, 14.0),
        (0.022, 12.0),
        (0.025, 10.0),
    ]
    history = []
    best: Optional[dict[str, Any]] = None

    for idx, (kp, ki) in enumerate(candidates, start=1):
        set_param(out_file, "PI1", "kp", kp)
        set_param(out_file, "PI1", "ki", ki)
        sim = run_simulation(out_file, t_start=0.022)
        if not sim.get("valid"):
            raise RuntimeError(f"Lint failed: {sim['diagnostics']}")
        vout = sim["metrics"].get("V(vout)") or sim["metrics"]["vout"]
        avg = vout["avg"]
        overshoot = vout.get("overshootPct", 0.0)
        err_pct = abs(avg - v_ref) / v_ref * 100.0

        rec = {
            "iter": idx,
            "kp": kp,
            "ki": ki,
            "vout_avg": round(avg, 4),
            "err_pct": round(err_pct, 3),
            "overshoot_pct": round(overshoot, 2),
        }
        history.append(rec)
        print(
            f"[AI PI Tune #{idx}] kp={kp:.3f}, ki={ki:.1f} -> "
            f"Vout={avg:.4f}V (err {err_pct:.2f}%), Overshoot={overshoot:.2f}%"
        )

        if err_pct < 1.0 and overshoot < max_overshoot_pct:
            best = rec
            break

    if best is None:
        raise RuntimeError(f"PI tuning did not meet target: {history}")

    tuned = load_circuit(out_file)
    assert tuned["layout"] == original["layout"], "Original layout was NOT preserved!"
    print(
        f"SUCCESS: PI tuned (kp={best['kp']}, ki={best['ki']}) -> "
        f"Vout={best['vout_avg']}V, Overshoot={best['overshoot_pct']}%, "
        f"Layout preserved 100% in {out_file.name}"
    )
    return {"out_file": str(out_file), "best": best, "history": history, "layout_preserved": True}


def debug_and_tune_mcu_demo(
    src_file: Path = REPO_ROOT / "examples" / "buck_mcu_arduino.esim.json",
) -> dict[str, Any]:
    """
    Phase 3 AI MCU Debug & Tune Demo:
    1. Injects a broken Arduino C++ firmware (intentional syntax error on line 5) into a temp circuit.
    2. Runs `esim-cli run --json` and verifies `MCU_COMPILE_ERROR` with exact `line == 5`.
    3. Fixes the firmware (switching back to `examples/firmware/buck_pid.cpp`), runs simulation,
       reads `serialLogs` + `metrics["V(vout)"]`, and verifies `Vout ≈ 12.0V` (< 1.5% error).
    """
    tmp_circuit = REPO_ROOT / "examples" / "_tmp_mcu_debug_test.esim.json"
    broken_cpp = (
        "#include <Arduino.h>\n"
        "void setup() {\n"
        "    pinMode(9, OUTPUT);\n"
        "}\n"
        "void loop() {\n"
        "    int bad = undeclared_var_for_ai_test;\n"
        "    analogWrite(9, bad);\n"
        "}\n"
    )
    try:
        circuit = load_circuit(src_file)
        circuit["mcu"][0]["firmware"] = None
        circuit["mcu"][0]["code"] = broken_cpp
        with open(tmp_circuit, "w", encoding="utf-8") as f:
            json.dump(circuit, f, indent=2)

        # Step 1: Trigger compile error and verify line number diagnostic
        broken_res = run_simulation(tmp_circuit)
        assert not broken_res.get("valid", True), "Expected broken C++ firmware to fail compilation"
        compile_err = next(
            (d for d in broken_res.get("diagnostics", []) if d.get("code") == "MCU_COMPILE_ERROR"),
            None,
        )
        assert compile_err is not None, f"Missing MCU_COMPILE_ERROR in {broken_res}"
        assert compile_err.get("line") == 6, f"Expected compile error on line 6, got {compile_err}"
        print(
            f"[AI MCU Debug #1] Caught {compile_err['code']} at line {compile_err['line']}: "
            f"{compile_err['message']}"
        )

        # Step 2: Fix by running the valid external firmware buck_pid.cpp
        fixed_res = run_simulation(src_file, t_start=0.022)
        assert fixed_res.get("valid", False), f"Expected valid MCU simulation: {fixed_res}"
        vout = fixed_res["metrics"].get("V(vout)") or fixed_res["metrics"].get("vout")
        assert vout is not None, f"Missing vout metric in {fixed_res['metrics']}"
        err_pct = abs(vout["avg"] - 12.0) / 12.0 * 100.0
        serial_logs = fixed_res.get("serialLogs", [])
        assert err_pct < 1.5, f"Expected Vout ≈ 12.0V, got {vout['avg']:.4f}V (err {err_pct:.2f}%)"
        assert len(serial_logs) >= 4, f"Expected timestamped serialLogs, got {len(serial_logs)}"
        print(
            f"[AI MCU Debug #2] Fixed firmware -> Vout={vout['avg']:.4f}V (err {err_pct:.2f}%), "
            f"serialLogs={len(serial_logs)} entries (first: '{serial_logs[0]['text']}')"
        )
        return {
            "caught_compile_line": compile_err["line"],
            "vout_avg": round(vout["avg"], 4),
            "err_pct": round(err_pct, 3),
            "serial_log_count": len(serial_logs),
        }
    finally:
        if tmp_circuit.exists():
            tmp_circuit.unlink()


def optimize_thermal_demo() -> dict[str, Any]:
    """
    Phase 5 Checkpoint 5 AI Thermal Optimization Demo:
    1. Builds a 48V -> 24V, 50kHz Buck Converter with `IRF540N` MOSFET from `library/`.
    2. Runs simulation and reads `thermal` (`T_j`, `P_total`, `efficiencyPct`).
    3. Swaps `S1` to `SiC_C3M0065090D` from `library/`, re-simulates, and verifies
       junction temperature drops and efficiency rises.
    """
    tmp_file = REPO_ROOT / "examples" / "_tmp_thermal_opt_test.esim.json"
    try:
        irf = _run_cli(["library-load", "IRF540N"])
        sic = _run_cli(["library-load", "SiC_C3M0065090D"])

        def build_buck(part: dict[str, Any]) -> dict[str, Any]:
            return {
                "schema_version": "1.0",
                "simulation": {"dt_max": 1e-6, "t_stop": 0.015, "solver": "tr_bdf2"},
                "electrical": [
                    {"id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": {"v": 48.0}},
                    {
                        "id": "S1",
                        "type": "MOSFET",
                        "nodes": ["vin", "sw"],
                        "gate": "pwm",
                        "params": {
                            "part_id": part["part_id"],
                            "r_on": part["params"]["r_on"],
                            "r_off": part["params"]["r_off"],
                            "freq": 50000.0,
                            "duty": 0.5,
                        },
                    },
                    {
                        "id": "D1",
                        "type": "IdealDiode",
                        "nodes": ["gnd", "sw"],
                        "params": {"part_id": "MUR1560", "v_f": 0.7, "r_on": 0.02},
                    },
                    {"id": "L1", "type": "Inductor", "nodes": ["sw", "vout"], "params": {"l": 220e-6}},
                    {"id": "C1", "type": "Capacitor", "nodes": ["vout", "gnd"], "params": {"c": 470e-6}},
                    {"id": "R1", "type": "Resistor", "nodes": ["vout", "gnd"], "params": {"r": 6.0}},
                    {"id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {}},
                ],
                "controls": [],
                "mcu": [],
                "layout": {"grid_size": 20, "components": {}, "wires": [], "labels": []},
                "probes": ["V(vout)"],
            }

        with open(tmp_file, "w", encoding="utf-8") as f:
            json.dump(build_buck(irf), f, indent=2)
        res_si = run_simulation(tmp_file)
        assert res_si.get("valid"), f"IRF540N run failed: {res_si}"
        th_si = res_si["thermal"]
        s1_si = next(d for d in th_si["devices"] if d["id"] == "S1")

        with open(tmp_file, "w", encoding="utf-8") as f:
            json.dump(build_buck(sic), f, indent=2)
        res_sic = run_simulation(tmp_file)
        assert res_sic.get("valid"), f"SiC run failed: {res_sic}"
        th_sic = res_sic["thermal"]
        s1_sic = next(d for d in th_sic["devices"] if d["id"] == "S1")

        assert s1_sic["tJunctionC"] < s1_si["tJunctionC"], (
            f"Expected SiC Tj ({s1_sic['tJunctionC']}) < IRF540N Tj ({s1_si['tJunctionC']})"
        )
        assert th_sic["efficiencyPct"] > th_si["efficiencyPct"], (
            f"Expected SiC eff ({th_sic['efficiencyPct']}) > IRF540N eff ({th_si['efficiencyPct']})"
        )
        print(
            f"[AI Thermal Opt] IRF540N: P={s1_si['pTotalW']:.3f}W, Tj={s1_si['tJunctionC']:.1f}C, "
            f"Eff={th_si['efficiencyPct']:.2f}% -> "
            f"SiC_C3M0065090D: P={s1_sic['pTotalW']:.3f}W, Tj={s1_sic['tJunctionC']:.1f}C, "
            f"Eff={th_sic['efficiencyPct']:.2f}%"
        )
        return {
            "irf540n_tj_c": round(s1_si["tJunctionC"], 2),
            "sic_tj_c": round(s1_sic["tJunctionC"], 2),
            "irf540n_eff_pct": round(th_si["efficiencyPct"], 2),
            "sic_eff_pct": round(th_sic["efficiencyPct"], 2),
        }
    finally:
        if tmp_file.exists():
            tmp_file.unlink()


if __name__ == "__main__":
    tune_buck_pi_demo()
    debug_and_tune_mcu_demo()
    optimize_thermal_demo()
