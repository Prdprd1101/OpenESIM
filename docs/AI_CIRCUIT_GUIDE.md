# OpenESIM AI Circuit Generation & Simulation Guide (`v1.3.0`)

> **Audience:** External & internal AI agents (LLM tool-use, MCP clients, Python automation scripts) generating, validating, and simulating `.esim.json` circuits for **OpenESIM / KMUTT-ESIM**.

---

## 1. Schema `v1.0` Top-Level Structure

Every `.esim.json` file follows this JSON structure:

```json
{
  "schema_version": "1.0",
  "simulation": {
    "dt_max": 1e-6,
    "t_stop": 0.01,
    "solver": "tr_bdf2"
  },
  "electrical": [ ... ],
  "controls": [ ... ],
  "mcu": [ ... ],
  "layout": {
    "grid_size": 20,
    "components": { ... },
    "wires": [ ... ],
    "labels": [ ... ],
    "annotations": [ ... ]
  },
  "probes": ["V(vout)", "I(L1)"]
}
```

### Parameter Value Formatting
- Numeric parameters accept either JSON numbers (`1e-6`, `311.0`) or engineering strings (`"1u"`, `"470uF"`, `"20kHz"`, `"2.2Meg"`, `"10m"`, `"500n"`).
- `solver`: `"tr_bdf2"` (recommended for power electronics — L-stable, zero ringing in DCM) or `"backward_euler"`.
- **Headless AI mode:** `layout` may be omitted or empty (`{}`); the desktop/web UI will auto-layout when opened. When `layout` IS provided, follow the **20 px grid & pin geometry rules** in Section 4.

---

## 2. Complete Component Reference

### 2.1 Passive Components (`electrical[]`, Model Level `1` or `2`, default `model_level = 1`)
| `type` | `nodes[]` | Level 1 Params | Level 2 Additional Physics Params (`model_level: 2`) |
| :--- | :--- | :--- | :--- |
| `Resistor` | `[a, b]` | `r` (or `R`) | `tempco`, `r_th`, `t_amb` (self-heating) |
| `Inductor` | `[a, b]` | `l` (or `L`), `i_init` | `dcr`, `i_0`, `i_sat` (saturation), `c_p`, `core_loss_k` |
| `Capacitor` | `[a, b]` | `c` (or `C`), `v_init` | `esr`, `esl`, `r_leak`, `v_0`, `dc_bias_k` |
| `Transformer` | `[p1, p2, s1, s2]` | `n` (turns ratio), `lm`, `r_pri`, `r_sec` | — |

### 2.2 Switches & Semiconductors (`electrical[]`)
| `type` | `nodes[]` | Params & Notes |
| :--- | :--- | :--- |
| `IdealSwitch` / `MOSFET` / `IGBT` | `[a, b]` or `[d, s, g]` | `r_on`, `r_off`, `v_th`, `gate` (control/MCU/PWMGate signal name or electrical gate node). L2: `model_level: 2`, `r_snubber`, `v_ce_sat`, `v_f_body`, `c_oss` |
| `IdealDiode` | `[anode, cathode]` | `v_f`, `r_on`, `r_off` |
| `ZenerDiode` | `[anode, cathode]` | `v_f`, `v_z`, `r_z`, `r_on`, `r_off` |
| `BJT` | `[collector, base, emitter]` | `polarity`: `"NPN"` \| `"PNP"`, `beta`, `v_be_on`, `v_ce_sat`. L2: `v_a`, `r_b`, `r_c`, `r_e` |
| `Relay` | `[coil_p, coil_n, com, no]` or `[coil_p, coil_n, com, no, nc]` | `v_coil_on`, `v_coil_off`, `r_on`, `r_off`. L2: `r_coil`, `l_coil`, `t_operate`, `t_release` |
| `Thyristor` (alias `SCR`) / `TRIAC` | `[anode, cathode, gate]` | `v_th`, `i_hold`, `v_f`, `r_on`, `r_off` |
| `Optocoupler` | `[led_a, led_k, col, emit]` | Single level galvanic isolation: `v_f`, `r_in`, `ctr`, `r_on`, `r_off` |
| `OpAmp` | `[in_p, in_n, out]` | `gain`, `v_sat_pos`, `v_sat_neg`, `r_in`, `r_out` |
| `VoltageRegulator` | `[in, gnd, out]` | `v_out`, `v_dropout`, `i_limit`, `r_out` |

### 2.3 Sources (`electrical[]`)
| `type` | `nodes[]` | Params & Aliases |
| :--- | :--- | :--- |
| `DCSource` | `[pos, neg]` | `v` (or `V`) |
| `ACSource` | `[pos, neg]` | **`Vpk`** / `vpk` / `v_amp` / `amp` / `v_peak` / `v` (peak V), OR `v_rms` (auto $\times\sqrt{2}$); `freq`/`Freq`, `phase`/`Phase` (deg), `offset` |
| `PulseVoltageSource` (alias `SquareVoltageSource`) | `[pos, neg]` | `v_low`, `v_high`, `freq`, `duty`, `phase` (or `delay`) |
| `SawtoothVoltageSource` | `[pos, neg]` | `v_amp`, `freq`, `duty`, `offset`, `mode`: `"full"` \| `"half"` |
| `MultiStepVoltageSource` | `[pos, neg]` | `steps`: `"0:0, 0.002:12, 0.005:24"` (comma-separated `time:voltage` pairs) |
| `VoltageNoiseSource` | `[pos, neg]` | `v_rms`, `seed` |
| `CurrentNoiseSource` | `[pos, neg]` | `i_rms`, `seed` |
| `DCCurrentSource` | `[pos, neg]` | `i_dc` |
| **`Battery`** *(v1.3.0)* | `[pos, neg]` or `[pos, neg, soc_out]` | `v_oc` (`48`), `r_int` (`0.05`), `capacity_ah` (`10`), `soc_init` (`80`). Outputs `{id}.soc` (`0..100%`) and drives `soc_out` pin if wired. |
| **`PVPanel`** *(v1.3.0)* | `[pos, neg]` | `v_oc` (`37.2`), `i_sc` (`8.62`), `v_mp` (`30.4`), `i_mp` (`8.06`), `irradiance` (`1000` W/m²), `temp_c` (`25` °C). Smooth single-diode I-V curve for MPPT. |

### 2.4 Motors & Rotational Mechanical Level 2 *(v1.3.0)*
All 4 motors accept an **optional last `shaft` node** connecting to the mechanical domain without creating electrical MNA nodes:

| `type` | Section | Pins (`nodes[]` / `in[]`) | Default Params & Output Signals |
| :--- | :--- | :--- | :--- |
| **`DCMotor`** | `electrical[]` | `[pos, neg]` or `[pos, neg, shaft]` | `ra: 0.5`, `la: 2m`, `ke: 0.1`, `kt: 0.1`, `j: 0.002`, `b: 0.001`, `t_load: 0`. Signals: `{id}.i`, `{id}.speed_rpm`, `{id}.omega`, `{id}.torque_nm` |
| `PMSM` | `electrical[]` | `[a, b, c]` or `[a, b, c, shaft]` | `rs`, `ld`, `lq`, `psi_f`, `p`, `j`, `b`, `t_load`. Signals: `{id}.ia/ib/ic/id/iq/rpm/omega_m/theta_e/torque_e` |
| `InductionMotor` | `electrical[]` | `[a, b, c]` or `[a, b, c, shaft]` | `rs`, `rr`, `ls`, `lr`, `lm`, `p`, `j`, `b`, `t_load`. Signals: `{id}.ia/ib/ic/rpm/omega_m/theta_e/torque_e` |
| `BLDC` | `electrical[]` | `[a, b, c]` or `[a, b, c, shaft]` | `rs`, `ls`, `ke`, `kt`, `p`, `j`, `b`, `t_load`. Signals: `{id}.ia/ib/ic/rpm/omega_m/theta_e/torque_e` |
| **`MechanicalLoad`** | `electrical[]` | `[shaft_in]` or `[shaft_in, ext_torque]` | `mode`: `"constant"` \| `"linear"` \| `"quadratic"` \| `"external"`, `t_const: 0.5`, `b_viscous: 0.002`, `k_quad: 1e-4` |
| **`Inertia`** | `electrical[]` | `[shaft_a]` or `[shaft_a, shaft_b]` | `j: 0.01` ($\text{kg}\cdot\text{m}^2$), `b: 0` |
| **`Gearbox`** | `electrical[]` | `[shaft_in, shaft_out]` | `ratio: 5` ($N = \omega_{\text{in}}/\omega_{\text{out}}$), `efficiency: 0.95` ($\eta$) |
| **`SpeedTorqueSensor`** | `controls[]` | `in: [shaft_net]`, `out: sig` | `quantity`: `"rpm"` \| `"omega"` \| `"theta"` \| `"torque"` |
| **`Encoder`** | `controls[]` | `in: [shaft_net]`, `out: sig_a` | `ppr: 100`, `v_high: 5`, optional `out_b`, `out_z` (fallback `{id}.b`, `{id}.z` — quadrature A/B 90° + Z 1 pulse/rev) |

### 2.5 Control, Math, Digital & Probes
- **Control & Math (`controls[]`):** `Constant`, `Sum` (`signs: "+-"`), `Add`, `Subtract`, `Multiply`, `Divide`, `Gain`, `Integrator`, `Differentiator`, `PI` (`kp`, `ki`, `min`, `max`), `Comparator`, **`PWM`** (`freq`, `carrier_min`, `carrier_max`, `invert: 0|1`, `dead_time` in seconds — rising-edge turn-on delay after `invert`), `SineSource`, `PLL`, `ClarkePark` (`in: [a, b, c, theta]`, `out` = d, `params.out_q` or `{id}.q` = q), `InvPark` (`in: [d, q, theta]`, `out` = a, `params.out_b`/`{id}.b` = b, `params.out_c`/`{id}.c` = c), `Limiter`, `Abs`, `MinMax`, `Sqrt`, `LowPassFilter` (`fc`), `CustomBlock` (`expr`).
- **Digital & Logic (`controls[]`, default `v_th = 0.5`, `v_high = 1.0`):** `AndGate`, `OrGate`, `XorGate`, `NotGate`, `NandGate`, `NorGate`, `XnorGate`, `Counter8Bit` (`in: [clk, rst]`), `DFlipFlop` (`in: [d, clk, rst]`), `SRLatch` (`in: [s, r]`), `Multiplexer` (`in: [in0, in1, sel]`), `DeadTime` (`t_dead`, `mode: "rising"|"falling"|"both"`).
- **Probes & Ground (`electrical[]`):** `Ground` (node `"gnd"` / `"0"`), `IsolatedGround` (`GNDn`, auto-connected to `"0"` via `1 GΩ`), `VoltageProbe`, `DiffVoltageProbe`, `CurrentProbe`, `SimControl` (`dt_max`/`dt`/`time_step`, `t_stop`/`T_total`/`total_time`, `Solver`).

---

## 3. Critical Pin Geometry Table (20 px Grid, `rot = 0`)

When generating `layout.components` + `layout.wires`, wire endpoints **must** touch exact pin coordinates `(cx + dx, cy + dy)` (rotated clockwise for `rot = 90/180/270`):

| Component | Pin Offsets `(dx, dy)` at `rot = 0` | Critical Notes |
| :--- | :--- | :--- |
| `Resistor`, `Inductor`, `Capacitor`, `IdealDiode`, `ZenerDiode` | `p0(-40, 0)`, `p1(40, 0)` | Horizontal 2-pin |
| `DCSource`, `ACSource`, `PVPanel`, `DCCurrentSource` | `pos(0, -40)`, `neg(0, 40)` | Vertical 2-pin |
| `Battery` | `pos(0, -40)`, `neg(0, 40)`, `soc_out(40, 0)` | Optional 3rd pin `soc_out` |
| `MOSFET`, `IGBT`, `IdealSwitch` | `d/a(0, -40)`, `s/b(0, 40)`, `g(-40, 0)` | Gate pin on left |
| `Add` | `in0(-40, -20)`, `in1(-40, 20)`, `out(40, 0)` | **DO NOT confuse with `Sum`!** |
| `Sum` *(Summer)* | `in0(-20, 0)`, `in1(0, 20)`, `out(20, 0)` | Circular summer (`signs: "+-"`) — wrong pins trigger `PIN_MISMATCH_LAYOUT` warning |
| `ClarkePark` | `in`: `a(-40,-20)`, `b(-40,0)`, `c(-40,20)`, `theta(0,40)`<br>`out`: `d(40,-20)`, `q(40,20)` | Separate `d` and `q` output pins (`params.out_q`) |
| `InvPark` | `in`: `d(-40,-20)`, `q(-40,20)`, `theta(0,40)`<br>`out`: `a(40,-20)`, `b(40,0)`, `c(40,20)` | 3 separate output pins (`out`, `params.out_b`, `params.out_c`) |
| `DCMotor` | `pos(-40, -20)`, `neg(-40, 20)`, `shaft(40, 0)` | `shaft` optional |
| `PMSM`, `InductionMotor`, `BLDC` | `a(-40,-20)`, `b(-40,0)`, `c(-40,20)`, `shaft(40,0)` | `shaft` optional |
| `Gearbox`, `Inertia` | `shaft_in(-40, 0)`, `shaft_out(40, 0)` | Mechanical shaft ports |
| `MechanicalLoad` | `shaft_in(-40, 0)`, `ext_torque(0, -40)` | `ext_torque` optional |
| `SpeedTorqueSensor` | `shaft_in(-40, 0)`, `out(40, 0)` | Control output |
| `Encoder` | `shaft_in(-40, 0)`, `a(40,-20)`, `b(40,0)`, `z(40,20)` | Quadrature A/B/Z |

### Layout Hygiene Rules (`[V1.3-05]`)
1. **`layout.labels`:** Use **ONLY** for remote cross-page / wireless net connections (e.g., connecting a sensor output to a distant PI input without drawing a long crossing wire). **Never** place a `layout.labels` tag in the middle of an already-connected wire segment just to name a net!
2. **`layout.annotations`:** Use `annotations` (`kind: "text" | "rect" | "line"`) for section titles, captions, and visual grouping boxes.

---

## 4. Complete Minimal Examples

### 4.1 Closed-Loop Buck Converter (`24V -> 12V`)
See [examples/dc_dc/Buck_24_12_PI.esim.json](../examples/dc_dc/Buck_24_12_PI.esim.json).

### 4.2 DC Motor + Gearbox + Quadratic Fan Load + Encoder (`v1.3.0`)
```json
{
  "schema_version": "1.0",
  "simulation": { "dt_max": 200e-6, "t_stop": 0.4, "solver": "backward_euler" },
  "electrical": [
    { "id": "V1", "type": "DCSource", "nodes": ["v24", "gnd"], "params": { "v": 24 } },
    { "id": "M1", "type": "DCMotor", "nodes": ["v24", "gnd", "shaft_m"], "params": { "ra": 0.5, "la": "2m", "ke": 0.1, "kt": 0.1, "j": 0.001, "b": 0.0005 } },
    { "id": "GB1", "type": "Gearbox", "nodes": ["shaft_m", "shaft_out"], "params": { "ratio": 5, "efficiency": 0.95 } },
    { "id": "LOAD1", "type": "MechanicalLoad", "nodes": ["shaft_out"], "params": { "mode": "quadratic", "k_quad": "2e-4" } },
    { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
  ],
  "controls": [
    { "id": "SENS1", "type": "SpeedTorqueSensor", "in": ["shaft_out"], "out": "load_rpm", "params": { "quantity": "rpm" } },
    { "id": "ENC1", "type": "Encoder", "in": ["shaft_out"], "out": "enc_a", "params": { "ppr": 100, "v_high": 5, "out_b": "enc_b", "out_z": "enc_z" } }
  ],
  "probes": ["V(load_rpm)", "V(enc_a)", "I(M1)"]
}
```

---

## 5. CLI & AI / MCP Automation Workflow

### `esim-cli` Commands
```bash
# 1. Lint circuit (returns exit code 0 when valid)
esim-cli lint examples/dc_dc/Buck_24_12_PI.esim.json

# 2. Run simulation and export binary .esim.res
esim-cli run examples/dc_dc/Buck_24_12_PI.esim.json --out out.esim.res

# 3. Compute steady-state metrics (avg, rms, ripple_pp, min, max)
esim-cli metrics out.esim.res --signal vout --t-start 0.005

# 4. Compute FFT & THD
esim-cli fft out.esim.res --signal vout --t-start 0.02

# 5. Compute semiconductor thermal & efficiency report
esim-cli thermal examples/dc_dc/Buck_24_12_PI.esim.json out.esim.res
```

### Python AI API & MCP Server
- **Python helper:** `python scripts/esim_ai_api.py` (programmatic sweep, closed-loop PI tuning, metrics extraction)
- **MCP Server:** `python scripts/mcp_server.py` (tested by `python scripts/test_mcp_server.py`)
