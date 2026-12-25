#!/usr/bin/env python3
"""KMUTT-ESIM MCP Server (JSON-RPC 2.0 over stdio) — Phase 4.

Exposes headless power-electronics simulation tools for AI Agents:
  - lint_circuit
  - run_simulation
  - compute_fft
  - batch_parameter_sweep
  - list_library_parts
  - load_library_part
"""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any, Dict, List, Optional

ROOT_DIR = Path(__file__).resolve().parent.parent
LIBRARY_DIR = ROOT_DIR / "library"


def find_esim_cli() -> List[str]:
    release_exe = ROOT_DIR / "target" / "release" / ("esim-cli.exe" if os.name == "nt" else "esim-cli")
    if release_exe.is_file():
        return [str(release_exe)]
    debug_exe = ROOT_DIR / "target" / "debug" / ("esim-cli.exe" if os.name == "nt" else "esim-cli")
    if debug_exe.is_file():
        return [str(debug_exe)]
    return ["cargo", "run", "--quiet", "-p", "esim-cli", "--"]


def _run_cli(args: List[str]) -> Dict[str, Any]:
    cmd = find_esim_cli() + args
    proc = subprocess.run(cmd, cwd=str(ROOT_DIR), capture_output=True, text=True)
    stdout = proc.stdout.strip()
    if stdout:
        try:
            data = json.loads(stdout)
            return data if isinstance(data, dict) else {"result": data}
        except json.JSONDecodeError:
            pass
    if proc.returncode != 0:
        raise RuntimeError(f"esim-cli failed (code {proc.returncode}): {proc.stderr.strip() or stdout}")
    return {"output": stdout}


def _resolve_circuit_path(args: Dict[str, Any]) -> tuple[Path, Optional[Path]]:
    if "circuit_path" in args and args["circuit_path"]:
        p = Path(args["circuit_path"])
        if not p.is_absolute():
            p = ROOT_DIR / p
        return p, None
    if "circuit_json" in args and args["circuit_json"]:
        raw = args["circuit_json"]
        if isinstance(raw, dict):
            raw = json.dumps(raw)
        tf = tempfile.NamedTemporaryFile(mode="w", suffix=".esim.json", delete=False, encoding="utf-8")
        tf.write(raw)
        tf.close()
        tmp = Path(tf.name)
        return tmp, tmp
    raise ValueError("Provide either 'circuit_path' or 'circuit_json'.")


TOOLS: List[Dict[str, Any]] = [
    {
        "name": "lint_circuit",
        "description": "Validate a Schema v0.2 .esim.json circuit and return Linter diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "circuit_path": {"type": "string", "description": "Path to .esim.json file"},
                "circuit_json": {"type": "string", "description": "Raw Schema v0.2 JSON string"},
            },
        },
    },
    {
        "name": "run_simulation",
        "description": "Run headless transient MNA simulation and return waveform metrics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "circuit_path": {"type": "string"},
                "circuit_json": {"type": "string"},
                "t_start": {"type": "number"},
                "t_end": {"type": "number"},
            },
        },
    },
    {
        "name": "compute_fft",
        "description": "Compute Radix-2 FFT spectrum, fundamental frequency, and THD% for a probe signal (e.g. V(vout), I(L1)).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "circuit_path": {"type": "string"},
                "circuit_json": {"type": "string"},
                "signal": {"type": "string", "description": "Signal name such as 'V(vout)' or 'I(L1)'"},
                "t_start": {"type": "number"},
                "t_end": {"type": "number"},
            },
            "required": ["signal"],
        },
    },
    {
        "name": "batch_parameter_sweep",
        "description": "Run a multi-threaded batch parameter sweep (50-100+ cases) using esim-cli sweep.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "circuit_path": {"type": "string"},
                "circuit_json": {"type": "string"},
                "sweep": {
                    "description": "Sweep spec: array of cases, {cases: [...]}, or {params: {'R1.r': [5,10], ...}}",
                },
                "threads": {"type": "integer", "minimum": 1},
                "t_start": {"type": "number"},
                "t_end": {"type": "number"},
            },
            "required": ["sweep"],
        },
    },
    {
        "name": "list_library_parts",
        "description": "List or search real power semiconductor parts in library/ JSON.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {"type": "string"},
                "category": {"type": "string"},
            },
        },
    },
    {
        "name": "load_library_part",
        "description": "Load full datasheet parameters for a specific part_id from library/ JSON.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "part_id": {"type": "string"},
            },
            "required": ["part_id"],
        },
    },
    {
        "name": "analyze_thermal_loss",
        "description": "Run simulation and return Thermal & Switching/Conduction Loss summary (P_cond, P_sw, T_j, efficiencyPct) for all switching devices.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "circuit_path": {"type": "string"},
                "circuit_json": {"type": "string"},
            },
        },
    },
]


def handle_tool_call(name: str, arguments: Dict[str, Any]) -> Dict[str, Any]:
    if name == "list_library_parts":
        cli_args = ["library-list", "--dir", str(LIBRARY_DIR), "--json"]
        if arguments.get("query"):
            cli_args += ["--query", str(arguments["query"])]
        if arguments.get("category"):
            cli_args += ["--category", str(arguments["category"])]
        return _run_cli(cli_args)

    if name == "load_library_part":
        part_id = arguments["part_id"]
        return _run_cli(["library-load", str(part_id), "--dir", str(LIBRARY_DIR)])

    circuit_path, tmp_circuit = _resolve_circuit_path(arguments)
    tmp_sweep: Optional[Path] = None
    try:
        if name == "lint_circuit":
            return _run_cli(["lint", str(circuit_path), "--json"])

        if name == "run_simulation":
            cli_args = ["run", str(circuit_path), "--json"]
            if arguments.get("t_start") is not None:
                cli_args += ["--t-start", str(arguments["t_start"])]
            if arguments.get("t_end") is not None:
                cli_args += ["--t-end", str(arguments["t_end"])]
            return _run_cli(cli_args)

        if name == "analyze_thermal_loss":
            res = _run_cli(["run", str(circuit_path), "--json"])
            if not res.get("valid", False):
                raise RuntimeError(f"Simulation invalid: {res.get('diagnostics')}")
            return res.get("thermal", {})

        if name == "compute_fft":
            cli_args = ["fft", str(circuit_path), str(arguments["signal"]), "--json"]
            if arguments.get("t_start") is not None:
                cli_args += ["--t-start", str(arguments["t_start"])]
            if arguments.get("t_end") is not None:
                cli_args += ["--t-end", str(arguments["t_end"])]
            return _run_cli(cli_args)

        if name == "batch_parameter_sweep":
            tf = tempfile.NamedTemporaryFile(mode="w", suffix=".sweep.json", delete=False, encoding="utf-8")
            json.dump(arguments["sweep"], tf)
            tf.close()
            tmp_sweep = Path(tf.name)
            cli_args = ["sweep", str(circuit_path), "--sweep-json", str(tmp_sweep), "--json"]
            if arguments.get("threads") is not None:
                cli_args += ["--threads", str(int(arguments["threads"]))]
            if arguments.get("t_start") is not None:
                cli_args += ["--t-start", str(arguments["t_start"])]
            if arguments.get("t_end") is not None:
                cli_args += ["--t-end", str(arguments["t_end"])]
            return _run_cli(cli_args)

        raise ValueError(f"Unknown tool: {name}")
    finally:
        if tmp_circuit and tmp_circuit.exists():
            tmp_circuit.unlink(missing_ok=True)
        if tmp_sweep and tmp_sweep.exists():
            tmp_sweep.unlink(missing_ok=True)


def handle_request(req: Dict[str, Any]) -> Optional[Dict[str, Any]]:
    method = req.get("method")
    req_id = req.get("id")
    params = req.get("params") or {}

    if method == "notifications/initialized":
        return None
    if method == "initialize":
        return {
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": params.get("protocolVersion", "2024-11-05"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "kmutt-esim-mcp", "version": "1.0.0"},
            },
        }
    if method == "ping":
        return {"jsonrpc": "2.0", "id": req_id, "result": {}}
    if method == "tools/list":
        return {"jsonrpc": "2.0", "id": req_id, "result": {"tools": TOOLS}}
    if method == "tools/call":
        tool_name = params.get("name", "")
        tool_args = params.get("arguments") or {}
        try:
            res = handle_tool_call(tool_name, tool_args)
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "content": [{"type": "text", "text": json.dumps(res)}],
                    "isError": False,
                },
            }
        except Exception as exc:
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "content": [{"type": "text", "text": str(exc)}],
                    "isError": True,
                },
            }

    if req_id is None:
        return None
    return {
        "jsonrpc": "2.0",
        "id": req_id,
        "error": {"code": -32601, "message": f"Method not found: {method}"},
    }


def main() -> None:
    for raw_line in sys.stdin:
        line = raw_line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except json.JSONDecodeError as exc:
            resp = {
                "jsonrpc": "2.0",
                "id": None,
                "error": {"code": -32700, "message": f"Parse error: {exc}"},
            }
            sys.stdout.write(json.dumps(resp) + "\n")
            sys.stdout.flush()
            continue

        resp = handle_request(req)
        if resp is not None:
            sys.stdout.write(json.dumps(resp) + "\n")
            sys.stdout.flush()


if __name__ == "__main__":
    main()
