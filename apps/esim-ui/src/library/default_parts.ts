import type { LibraryPart } from "../bridge/engine_client";

/**
 * Fallback built-in Power Device Library matching Phase 4 `library/` JSON schema.
 * Used in Web Preview mode or if desktop IPC `list_library_parts` is unavailable.
 */
export const BUILT_IN_LIBRARY_PARTS: LibraryPart[] = [
  {
    part_id: "IRF540N",
    category: "MOSFET",
    manufacturer: "Infineon",
    description: "100V 33A N-Channel Power MOSFET",
    component_type: "MOSFET",
    params: { r_on: 0.044, r_off: 1e6, v_ds_max: 100, i_d_max: 33 },
  },
  {
    part_id: "SiC_C3M0065090D",
    category: "MOSFET",
    manufacturer: "Wolfspeed",
    description: "900V 36A 65mΩ SiC Power MOSFET",
    component_type: "MOSFET",
    params: { r_on: 0.065, r_off: 1e6, v_ds_max: 900, i_d_max: 36 },
  },
  {
    part_id: "IRFZ44N",
    category: "MOSFET",
    manufacturer: "Infineon",
    description: "55V 49A 17.5mΩ N-Channel MOSFET",
    component_type: "MOSFET",
    params: { r_on: 0.0175, r_off: 1e6, v_ds_max: 55, i_d_max: 49 },
  },
  {
    part_id: "IKW40N120H3",
    category: "IGBT",
    manufacturer: "Infineon",
    description: "1200V 40A High-Speed Fieldstop IGBT",
    component_type: "IGBT",
    params: { v_ce_sat: 2.05, r_on: 0.02, r_off: 1e6, v_ce_max: 1200, i_c_max: 40 },
  },
  {
    part_id: "MUR1560",
    category: "Diode",
    manufacturer: "ON Semi",
    description: "600V 15A Ultrafast Recovery Diode",
    component_type: "IdealDiode",
    params: { v_f: 1.2, r_on: 0.015, r_off: 1e6, v_r_max: 600, i_f_max: 15 },
  },
  {
    part_id: "STPS20H100CT",
    category: "Diode",
    manufacturer: "STMicro",
    description: "100V 20A High-Voltage Schottky Diode",
    component_type: "IdealDiode",
    params: { v_f: 0.64, r_on: 0.01, r_off: 1e6, v_r_max: 100, i_f_max: 20 },
  },
];
