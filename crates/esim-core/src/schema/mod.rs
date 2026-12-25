//! Schema v0.2 types, canonicalization, probe resolution, and layout pass-through.

pub mod canonical;
pub mod probes;
pub mod types;

pub use probes::is_diff_voltage_probe_type;
pub use types::{
    parse_engineering_value, CircuitFile, ComponentLayout, ControlBlockDef, ElectricalComponent,
    LabelLayout, Layout, LayoutAnnotation, McuBlock, ParamValue, SimulationConfig, WireLayout,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engineering_value_parsing() {
        assert!((parse_engineering_value("100u").unwrap() - 100e-6).abs() < 1e-12);
        assert!((parse_engineering_value("470uF").unwrap() - 470e-6).abs() < 1e-12);
        assert!((parse_engineering_value("20kHz").unwrap() - 20_000.0).abs() < 1e-9);
        assert!((parse_engineering_value("1m").unwrap() - 1e-3).abs() < 1e-12);
        assert!((parse_engineering_value("1M").unwrap() - 1e6).abs() < 1e-6);
        assert!((parse_engineering_value("2.2Meg").unwrap() - 2.2e6).abs() < 1e-6);
        assert!((parse_engineering_value("10n").unwrap() - 10e-9).abs() < 1e-15);
        assert!((parse_engineering_value("24V").unwrap() - 24.0).abs() < 1e-12);
        assert!((parse_engineering_value("1e-6").unwrap() - 1e-6).abs() < 1e-15);
    }

    #[test]
    fn test_preserve_layout_and_phase4_annotations_on_pass_through() {
        let raw = r##"{
          "schema_version": "0.2",
          "simulation": { "dt_max": 1e-6, "t_stop": 0.005, "solver": "backward_euler" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": "24V" } },
            { "id": "R1", "type": "Resistor", "nodes": ["vin", "gnd"], "params": { "r": "10k" } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": {
            "grid_size": 20,
            "components": {
              "V1": { "x": 140, "y": 240, "rot": 0, "display": ["v"], "label_offset": [10, -15], "label_color": "#00ff88", "font_size": 14 },
              "R1": { "x": 300, "y": 240, "rot": 90, "flip_x": true, "display": ["r"], "custom_meta": "keep_me" }
            },
            "wires": [
              { "id": "w1", "node": "vin", "points": [[140, 200], [140, 140], [300, 140]], "color": "#ff3300" }
            ],
            "labels": [
              { "id": "lb1", "node": "vin", "x": 200, "y": 140, "rot": 0 }
            ],
            "annotations": [
              { "id": "ann1", "kind": "rect", "x": 100, "y": 100, "x2": 360, "y2": 300, "color": "#38bdf8", "dashed": true },
              { "id": "ann2", "kind": "text", "x": 120, "y": 90, "text": "Power Stage", "color": "#f8fafc", "fontSize": 16 }
            ],
            "theme_override": "dark-cad"
          },
          "probes": ["vin"]
        }"##;

        let mut circuit: CircuitFile = serde_json::from_str(raw).unwrap();
        let original_layout = circuit.layout.clone();

        circuit.set_component_param("R1", "r", 4.7).unwrap();

        let serialized = serde_json::to_string_pretty(&circuit).unwrap();
        let reloaded: CircuitFile = serde_json::from_str(&serialized).unwrap();

        assert_eq!(reloaded.layout, original_layout);
        assert_eq!(reloaded.layout.components["V1"].label_color.as_deref(), Some("#00ff88"));
        assert_eq!(reloaded.layout.components["V1"].font_size, Some(14.0));
        assert_eq!(reloaded.layout.wires[0].color.as_deref(), Some("#ff3300"));
        assert_eq!(reloaded.layout.annotations.len(), 2);
        assert_eq!(reloaded.layout.annotations[1].font_size, Some(16.0));
        assert_eq!(reloaded.layout.extra.get("theme_override").and_then(|v| v.as_str()), Some("dark-cad"));
        assert!((reloaded.electrical[1].param_f64(&["r"]).unwrap() - 4.7).abs() < 1e-12);
    }

    #[test]
    fn test_schema_v1_0_supported_alongside_v0_2() {
        let v1_json = r#"{
          "schema_version": "1.0",
          "simulation": { "dt_max": 1e-5, "t_stop": 1e-3, "solver": "tr_bdf2" },
          "electrical": [
            { "id": "V1", "type": "DCSource", "nodes": ["vin", "gnd"], "params": { "v": 12.0 } },
            { "id": "R1", "type": "Resistor", "nodes": ["vin", "gnd"], "params": { "r": 10.0 } },
            { "id": "GND1", "type": "Ground", "nodes": ["gnd"], "params": {} }
          ],
          "controls": [],
          "mcu": [],
          "layout": { "grid_size": 20, "components": {}, "wires": [], "labels": [] },
          "probes": ["V(vin)"]
        }"#;
        let circuit: CircuitFile = serde_json::from_str(v1_json).unwrap();
        assert_eq!(circuit.schema_version, "1.0");
        let canonical = circuit.canonicalize_for_simulation();
        assert_eq!(canonical.schema_version, "1.0");
    }
}
