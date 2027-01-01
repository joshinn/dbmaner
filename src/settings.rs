use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::store::atomic_write;

pub const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppSettings {
    pub port: Option<u16>,
}

/// Read persisted app settings; missing or malformed files fall back to defaults.
pub fn load_settings(dir: &Path) -> AppSettings {
    fs::read_to_string(dir.join(SETTINGS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<AppSettings>(&text).ok())
        .unwrap_or_default()
}

/// Persist the configured listening port so restarts and future launches reuse it.
pub fn save_port(dir: &Path, port: u16) -> Result<(), String> {
    let settings = AppSettings { port: Some(port) };
    let mut text = serde_json::to_string_pretty(&settings)
        .map_err(|err| format!("无法序列化软件设置：{err}"))?;
    text.push('\n');
    atomic_write(&dir.join(SETTINGS_FILE), text.as_bytes())
        .map_err(|err| format!("无法写入软件设置：{err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_saves_port() {
        let dir = std::env::temp_dir().join(format!(
            "dbmaner-settings-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(load_settings(&dir).port, None);
        save_port(&dir, 4123).unwrap();
        assert_eq!(load_settings(&dir).port, Some(4123));
        save_port(&dir, 3860).unwrap();
        assert_eq!(load_settings(&dir).port, Some(3860));
        let _ = fs::remove_dir_all(&dir);
    }
}
