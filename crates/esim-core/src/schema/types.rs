use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A component parameter value supporting both numbers (`100e-6`) and strings
/// (`"100u"`, `"470uF"`, `"V(vout)"`, `"backward_euler"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Number(f64),
    Text(String),
}

impl ParamValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            ParamValue::Number(v) => Some(*v),
            ParamValue::Text(s) => parse_engineering_value(s).ok(),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            ParamValue::Text(s) => Some(s.as_str()),
            ParamValue::Number(_) => None,
        }
    }
}

impl From<f64> for ParamValue {
    fn from(v: f64) -> Self {
        ParamValue::Number(v)
    }
}

impl From<&str> for ParamValue {
    fn from(s: &str) -> Self {
        ParamValue::Text(s.to_string())
    }
}

impl From<String> for ParamValue {
    fn from(s: String) -> Self {
        ParamValue::Text(s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlBlockDef {
    pub id: String,
    #[serde(rename = "type")]
    pub block_type: String,
    #[serde(rename = "in", default)]
    pub inputs: Vec<String>,
    pub out: String,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

impl ControlBlockDef {
    pub fn param_f64(&self, keys: &[&str]) -> Option<f64> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(num) = val.as_f64() {
                    return Some(num);
                }
            }
        }
        None
    }

    pub fn param_str(&self, keys: &[&str]) -> Option<&str> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(s) = val.as_str() {
                    return Some(s);
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircuitFile {
    pub schema_version: String,
    pub simulation: SimulationConfig,
    #[serde(default)]
    pub electrical: Vec<ElectricalComponent>,
    #[serde(default)]
    pub controls: Vec<ControlBlockDef>,
    #[serde(default)]
    pub mcu: Vec<McuBlock>,
    /// Preserve-on-Pass-Through: Layout is always preserved untouched during round-trip.
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub probes: Vec<String>,
}

impl CircuitFile {
    /// Update a parameter on an electrical or control component by ID without touching `layout`.
    pub fn set_component_param(
        &mut self,
        comp_id: &str,
        param: &str,
        value: f64,
    ) -> Result<(), String> {
        if let Some(comp) = self.electrical.iter_mut().find(|c| c.id == comp_id) {
            comp.params
                .insert(param.to_string(), ParamValue::Number(value));
            return Ok(());
        }
        if let Some(ctrl) = self.controls.iter_mut().find(|c| c.id == comp_id) {
            ctrl.params
                .insert(param.to_string(), ParamValue::Number(value));
            return Ok(());
        }
        Err(format!("Component or control block '{}' not found", comp_id))
    }

    /// Append a control block without modifying `layout` (allows Frontend `auto_layout.ts` to place it).
    pub fn add_control_block(&mut self, block: ControlBlockDef) {
        if let Some(existing) = self.controls.iter_mut().find(|c| c.id == block.id) {
            *existing = block;
        } else {
            self.controls.push(block);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub dt_max: f64,
    pub t_stop: f64,
    #[serde(default = "default_solver")]
    pub solver: String,
}

fn default_solver() -> String {
    "backward_euler".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElectricalComponent {
    pub id: String,
    #[serde(rename = "type")]
    pub comp_type: String,
    pub nodes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

impl ElectricalComponent {
    /// Look up the first matching parameter key as `f64` (parsing engineering strings if needed).
    pub fn param_f64(&self, keys: &[&str]) -> Option<f64> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(num) = val.as_f64() {
                    return Some(num);
                }
            }
        }
        None
    }

    /// Look up the first matching parameter key as a string slice.
    pub fn param_str(&self, keys: &[&str]) -> Option<&str> {
        for &k in keys {
            if let Some(val) = self.params.get(k) {
                if let Some(s) = val.as_str() {
                    return Some(s);
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McuBlock {
    pub id: String,
    pub board: String,
    pub firmware: Option<String>,
    pub code: Option<String>,
    #[serde(default)]
    pub pins: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vref: Option<f64>,
}

/// Phase 4 schematic annotation (`[P4-UI-ANN-1]`): rectangle, line, or text box.
/// Preserved verbatim on round-trip via `#[serde(flatten)]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutAnnotation {
    pub id: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(rename = "fontSize", default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dashed: Option<bool>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default = "default_grid_size")]
    pub grid_size: i32,
    #[serde(default)]
    pub components: BTreeMap<String, ComponentLayout>,
    #[serde(default)]
    pub wires: Vec<WireLayout>,
    #[serde(default)]
    pub labels: Vec<LabelLayout>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<LayoutAnnotation>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn default_grid_size() -> i32 {
    20
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentLayout {
    pub x: i32,
    pub y: i32,
    pub rot: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip_x: Option<bool>,
    #[serde(default)]
    pub display: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_offset: Option<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WireLayout {
    pub id: String,
    pub node: String,
    pub points: Vec<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelLayout {
    pub id: String,
    pub node: String,
    pub x: i32,
    pub y: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rot: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Parse a numeric string with optional engineering SI prefix and unit suffix
/// (e.g. "100u", "100uH", "470µF", "20kHz", "10", "1e-3", "2.2Meg", "10nF").
pub fn parse_engineering_value(raw: &str) -> Result<f64, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Empty parameter value".to_string());
    }
    if let Ok(v) = s.parse::<f64>() {
        return Ok(v);
    }

    let bytes = s.as_bytes();
    let mut idx = 0;
    if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
        idx += 1;
    }
    while idx < bytes.len() && (bytes[idx].is_ascii_digit() || bytes[idx] == b'.') {
        idx += 1;
    }
    if idx < bytes.len() && (bytes[idx] == b'e' || bytes[idx] == b'E') {
        let exp_start = idx;
        idx += 1;
        if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
            idx += 1;
        }
        let digit_start = idx;
        while idx < bytes.len() && bytes[idx].is_ascii_digit() {
            idx += 1;
        }
        if idx == digit_start {
            idx = exp_start;
        }
    }

    let num_part = &s[..idx];
    let suffix = s[idx..].trim();
    let base: f64 = num_part
        .parse()
        .map_err(|_| format!("Invalid numeric value: '{}'", raw))?;

    if suffix.is_empty() {
        return Ok(base);
    }

    let multiplier = if suffix.len() >= 3 && suffix[..3].eq_ignore_ascii_case("meg") {
        1e6
    } else if let Some(ch) = suffix.chars().next() {
        match ch {
            'f' => 1e-15,
            'p' => 1e-12,
            'n' => 1e-9,
            'u' | 'µ' | 'μ' => 1e-6,
            'm' => 1e-3,
            'k' | 'K' => 1e3,
            'M' => 1e6,
            'G' => 1e9,
            'T' => 1e12,
            'V' | 'v' | 'A' | 'a' | 'H' | 'h' | 'F' | 'Ω' | 's' | 'S' | 'W' | 'w' => 1.0,
            _ => {
                return Err(format!(
                    "Unrecognized engineering suffix '{}' in '{}'",
                    suffix, raw
                ))
            }
        }
    } else {
        1.0
    };

    Ok(base * multiplier)
}
