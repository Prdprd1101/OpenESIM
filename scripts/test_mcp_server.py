#!/usr/bin/env python3
"""Smoke test for scripts/esim_mcp_server.py (Phase 4).

Tests:
  1. initialize & tools/list (all 6 required tools)
  2. list_library_parts & load_library_part (IRF540N)
  3. lint_circuit (examples/buck_converter.esim.json)
  4. compute_fft ('V(vout)')
  5. batch_parameter_sweep (50 cases, multi-threaded)
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent
SERVER = ROOT_DIR / "scripts" / "esim_mcp_server.py"


def send(proc: subprocess.Popen, payload: dict) -> dict:
    proc.stdin.write(json.dumps(payload) + "\n")
    proc.stdin.flush()
    line = proc.stdout.readline()
    assert line, "MCP server closed stdout unexpectedly"
    return json.loads(line)


def call_tool(proc: subprocess.Popen, req_id: int, name: str, arguments: dict) -> dict:
    resp = send(
        proc,
        {"jsonrpc": "2.0", "id": req_id, "method": "tools/call", "params": {"name": name, "arguments": arguments}},
    )
    assert "result" in resp, f"Expected result for {name}, got {resp}"
    assert not resp["result"].get("isError", False), f"Tool {name} returned error: {resp}"
    text = resp["result"]["content"][0]["text"]
    return json.loads(text)


def main() -> None:
    proc = subprocess.Popen(
        [sys.executable, str(SERVER)],
        cwd=str(ROOT_DIR),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        init_resp = send(proc, {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
        assert init_resp["result"]["serverInfo"]["name"] == "kmutt-esim-mcp"

        list_resp = send(proc, {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
        names = {t["name"] for t in list_resp["result"]["tools"]}
        expected = {
            "lint_circuit",
            "run_simulation",
            "compute_fft",
            "batch_parameter_sweep",
            "list_library_parts",
            "load_library_part",
            "analyze_thermal_loss",
        }
        assert expected.issubset(names), f"Missing tools: {expected - names}"
        print(f"[PASS] tools/list: {sorted(names)}")

        parts_res = call_tool(proc, 3, "list_library_parts", {})
        parts = parts_res.get("result", [])
        assert len(parts) >= 8, f"Expected >=8 library parts, got {len(parts)}"
        print(f"[PASS] list_library_parts: {len(parts)} parts")

        irf = call_tool(proc, 4, "load_library_part", {"part_id": "IRF540N"})
        assert irf["part_id"] == "IRF540N" and irf["params"]["r_on"] == 0.044
        print(f"[PASS] load_library_part: IRF540N r_on={irf['params']['r_on']}")

        lint = call_tool(proc, 5, "lint_circuit", {"circuit_path": "examples/buck_converter.esim.json"})
        assert lint["valid"] is True
        print("[PASS] lint_circuit: buck_converter.esim.json valid")

        fft = call_tool(
            proc,
            6,
            "compute_fft",
            {"circuit_path": "examples/buck_converter.esim.json", "signal": "V(vout)"},
        )
        assert fft["signal"] == "V(vout)" and len(fft["frequencies"]) > 0
        print(f"[PASS] compute_fft: fundamental={fft['fundamentalHz']:.2f} Hz, THD={fft['thdPct']:.2f}%")

        # 50-case sweep (10 duty values x 5 load resistances)
        sweep_spec = {
            "tStart": 0.015,
            "tEnd": 0.02,
            "params": {
                "S1.duty": [round(0.2 + 0.07 * i, 3) for i in range(10)],
                "R1.r": [5.0, 8.0, 10.0, 15.0, 20.0],
            },
        }
        sweep = call_tool(
            proc,
            7,
            "batch_parameter_sweep",
            {"circuit_path": "examples/buck_converter.esim.json", "sweep": sweep_spec, "threads": 4},
        )
        assert sweep["ok"] is True and sweep["caseCount"] == 50
        ok_count = sum(1 for r in sweep["results"] if r["ok"])
        assert ok_count == 50, f"Expected 50/50 ok sweep cases, got {ok_count}"
        print(f"[PASS] batch_parameter_sweep: {ok_count}/50 cases in {sweep['elapsedMs']} ms (threads={sweep['threads']})")

        thermal = call_tool(
            proc,
            8,
            "analyze_thermal_loss",
            {"circuit_path": "examples/buck_converter.esim.json"},
        )
        assert "efficiencyPct" in thermal and "devices" in thermal and len(thermal["devices"]) >= 2
        print(
            f"[PASS] analyze_thermal_loss: loss={thermal['totalLossW']:.3f}W, "
            f"eff={thermal['efficiencyPct']:.2f}%, devices={len(thermal['devices'])}"
        )
    finally:
        proc.stdin.close()
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    main()
