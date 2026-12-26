use serde::{Deserialize, Serialize};
use std::path::Path;

/// Declarative user profile schema for `--apply-saved`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedProfile {
    pub amp_level_tier: Option<u8>,
    pub mic_boost_db: Option<u8>,
    pub dac_gain_hp: Option<u8>,
    pub dac_gain_line: Option<u8>,
    pub notes: Option<String>,
}

impl SavedProfile {
    pub fn load_from(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read profile {}: {e}", path.display()))?;
        serde_json::from_str(&text)
            .map_err(|e| format!("Failed to parse profile {}: {e}", path.display()))
    }
}
