//! Power Component Library Loader (`library/` JSON files).
//! Shared by `esim-cli`, `esim-desktop` (Tauri IPC), and the MCP Server.

use crate::thermal::ThermalParams;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Standard Phase 4 power device library entry matching `task_phase_4.md` §2.1.3.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryPart {
    pub part_id: String,
    pub category: String,
    pub manufacturer: String,
    pub description: String,
    pub component_type: String,
    #[serde(default)]
    pub params: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal: Option<ThermalParams>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcircuit: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
}

/// Recursively scan `library_dir` for `*.json` part definitions sorted by `(category, part_id)`.
pub fn list_library_parts(library_dir: &Path) -> Result<Vec<LibraryPart>, String> {
    if !library_dir.is_dir() {
        return Err(format!(
            "Library directory not found: {}",
            library_dir.display()
        ));
    }
    let mut json_files = Vec::new();
    collect_json_files(library_dir, &mut json_files)?;

    let mut parts = Vec::with_capacity(json_files.len());
    for path in json_files {
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
        let mut part: LibraryPart = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid library JSON in '{}': {}", path.display(), e))?;
        if part.source_path.is_none() {
            let rel = path
                .strip_prefix(library_dir)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"));
            part.source_path = rel;
        }
        parts.push(part);
    }

    parts.sort_by(|a, b| a.category.cmp(&b.category).then_with(|| a.part_id.cmp(&b.part_id)));
    Ok(parts)
}

/// Load a single library part by exact `part_id` (case-insensitive).
pub fn load_library_part(library_dir: &Path, part_id: &str) -> Result<LibraryPart, String> {
    let target = part_id.trim();
    let parts = list_library_parts(library_dir)?;
    parts
        .into_iter()
        .find(|p| p.part_id.eq_ignore_ascii_case(target))
        .ok_or_else(|| format!("Library part '{}' not found in {}", target, library_dir.display()))
}

/// Case-insensitive substring search across `part_id`, `category`, `manufacturer`, `description`.
pub fn search_library_parts(
    library_dir: &Path,
    query: Option<&str>,
    category: Option<&str>,
) -> Result<Vec<LibraryPart>, String> {
    let parts = list_library_parts(library_dir)?;
    let q_lc = query.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let c_lc = category
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    Ok(parts
        .into_iter()
        .filter(|p| {
            if let Some(cat) = &c_lc {
                if !p.category.eq_ignore_ascii_case(cat) {
                    return false;
                }
            }
            if let Some(q) = &q_lc {
                let hay = format!(
                    "{} {} {} {} {}",
                    p.part_id, p.category, p.manufacturer, p.description, p.component_type
                )
                .to_ascii_lowercase();
                if !hay.contains(q) {
                    return false;
                }
            }
            true
        })
        .collect())
}

fn collect_json_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read directory '{}': {}", dir.display(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Directory entry error: {}", e))?;
        let path = entry.path();
        if path.is_dir() {
            collect_json_files(&path, out)?;
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("json"))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_load_and_search_workspace_library() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib_dir = manifest_dir.join("..").join("..").join("library");
        let parts = list_library_parts(&lib_dir).expect("Should load workspace library/");
        assert!(
            parts.len() >= 8,
            "Expected at least 8 library parts, found {}",
            parts.len()
        );

        let irf = load_library_part(&lib_dir, "IRF540N").expect("Should load IRF540N");
        assert_eq!(irf.category, "MOSFET");
        assert_eq!(irf.component_type, "MOSFET");
        assert_eq!(irf.params.get("r_on").and_then(|v| v.as_f64()), Some(0.044));

        let sic = search_library_parts(&lib_dir, Some("sic"), None).unwrap();
        assert!(!sic.is_empty(), "Search for 'sic' should return SiC parts");
        let diodes = search_library_parts(&lib_dir, None, Some("Diode")).unwrap();
        assert!(diodes.len() >= 2, "Expected >= 2 Diode parts");
    }
}
