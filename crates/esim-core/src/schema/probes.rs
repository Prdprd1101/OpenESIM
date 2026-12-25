use crate::schema::types::CircuitFile;
use std::collections::HashSet;

impl CircuitFile {
    /// Resolve measured probe signals `(display_name, core_signal_key)` from
    /// `VoltageProbe` / `DiffVoltageProbe` / `CurrentProbe` blocks and `probes[]` so `esim-cli`
    /// and `apps/esim-desktop` share one canonical probe list.
    ///
    /// Phase 4.1: `CurrentProbe` is a real 0 V MNA Ammeter, so it always maps directly to
    /// `format!("{}.i", comp.id)` regardless of what custom `Name` (e.g. `I(load)`, `I1`) the user sets.
    pub fn resolved_probe_signals(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut seen_keys: HashSet<String> = HashSet::new();
        let mut seen_labels: HashSet<String> = HashSet::new();

        // 1. Explicit VoltageProbe / DiffVoltageProbe / CurrentProbe blocks on the schematic
        for comp in &self.electrical {
            match comp.comp_type.as_str() {
                "VoltageProbe" => {
                    if let Some(raw_node) = comp.nodes.first() {
                        let node = raw_node.trim().to_string();
                        if !node.is_empty() {
                            let label = comp
                                .param_str(&["Name", "name", "Label", "label"])
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| format!("V({})", node));
                            if seen_keys.insert(node.clone()) {
                                seen_labels.insert(label.clone());
                                out.push((label, node));
                            }
                        }
                    }
                }
                t if is_diff_voltage_probe_type(t) => {
                    if comp.nodes.len() >= 2 {
                        let pos_raw = comp.nodes[0].trim();
                        let neg_raw = comp.nodes[1].trim();
                        if !pos_raw.is_empty() && !neg_raw.is_empty() {
                            let label = comp
                                .param_str(&["Name", "name", "Label", "label"])
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| format!("V({},{})", pos_raw, neg_raw));
                            let core_key = format!("diff:{}", comp.id);
                            if seen_keys.insert(core_key.clone()) {
                                seen_labels.insert(label.clone());
                                out.push((label, core_key));
                            }
                        }
                    }
                }
                "CurrentProbe" => {
                    let label = comp
                        .param_str(&["Name", "name", "Label", "label"])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("I({})", comp.id));
                    let core_key = format!("{}.i", comp.id);
                    if seen_keys.insert(core_key.clone()) {
                        seen_labels.insert(label.clone());
                        out.push((label, core_key));
                    }
                }
                _ => {}
            }
        }

        // 2. Append `probes[]` entries (fallback when no schematic probes exist, plus extra
        //    non-duplicate control/motor signals such as `M1.rpm` / `M1.torque_e`).
        let has_schematic_probes = !out.is_empty();
        for p in &self.probes {
            let trimmed = p.trim();
            if trimmed.is_empty() || seen_labels.contains(trimmed) {
                continue;
            }
            let (label, sig_key, is_call_probe) =
                if let Some(inner) = strip_call_syntax(trimmed, "V") {
                    if let Some((pos, neg)) = inner.split_once(',') {
                        let pos_t = pos.trim();
                        let neg_t = neg.trim();
                        if !pos_t.is_empty() && !neg_t.is_empty() {
                            (trimmed.to_string(), format!("diff:{},{}", pos_t, neg_t), true)
                        } else {
                            (trimmed.to_string(), inner.to_string(), true)
                        }
                    } else {
                        (trimmed.to_string(), inner.to_string(), true)
                    }
                } else if let Some(inner) = strip_call_syntax(trimmed, "I") {
                    (trimmed.to_string(), format!("{}.i", inner), true)
                } else {
                    (trimmed.to_string(), trimmed.to_string(), false)
                };

            // When schematic probe blocks already exist, do not duplicate electrical V()/I()
            // probes from `probes[]`, but still allow motor/control signals (e.g. `M1.rpm`).
            if has_schematic_probes && is_call_probe {
                continue;
            }
            if seen_keys.insert(sig_key.clone()) {
                seen_labels.insert(label.clone());
                out.push((label, sig_key));
            }
        }

        out
    }

    /// Return `(core_key, pos_node, neg_node)` for every active differential
    /// voltage probe (explicit `DiffVoltageProbe` blocks, or `V(a,b)` entries in `probes[]` when
    /// no schematic probe blocks are present).
    pub fn diff_probe_node_pairs(&self) -> Vec<(String, String, String)> {
        let mut pairs = Vec::new();
        let mut seen_keys = HashSet::new();
        let mut has_explicit_probe = false;

        for comp in &self.electrical {
            if matches!(comp.comp_type.as_str(), "VoltageProbe" | "CurrentProbe") {
                has_explicit_probe = true;
            } else if is_diff_voltage_probe_type(&comp.comp_type) {
                has_explicit_probe = true;
                if comp.nodes.len() >= 2 {
                    let pos_raw = comp.nodes[0].trim();
                    let neg_raw = comp.nodes[1].trim();
                    if !pos_raw.is_empty() && !neg_raw.is_empty() {
                        let key = format!("diff:{}", comp.id);
                        if seen_keys.insert(key.clone()) {
                            pairs.push((key, pos_raw.to_string(), neg_raw.to_string()));
                        }
                    }
                }
            }
        }

        if !has_explicit_probe {
            for p in &self.probes {
                if let Some(inner) = strip_call_syntax(p.trim(), "V") {
                    if let Some((pos, neg)) = inner.split_once(',') {
                        let pos_t = pos.trim();
                        let neg_t = neg.trim();
                        if !pos_t.is_empty() && !neg_t.is_empty() {
                            let key = format!("diff:{},{}", pos_t, neg_t);
                            if seen_keys.insert(key.clone()) {
                                pairs.push((key, pos_t.to_string(), neg_t.to_string()));
                            }
                        }
                    }
                }
            }
        }

        pairs
    }
}

pub fn is_diff_voltage_probe_type(comp_type: &str) -> bool {
    matches!(comp_type, "DiffVoltageProbe" | "V-Diff" | "DiffProbe")
}

pub(crate) fn strip_call_syntax<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(prefix)?;
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?.trim();
    if inner.is_empty() {
        None
    } else {
        Some(inner)
    }
}
