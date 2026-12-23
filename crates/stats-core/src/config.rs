use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::accumulator::HistoryRange;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConnectivityMode {
    #[default]
    Http,
    Icmp,
}

impl ConnectivityMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Icmp => "icmp",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Http => "HTTP",
            Self::Icmp => "ICMP",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "http" | "https" => Some(Self::Http),
            "icmp" | "ping" => Some(Self::Icmp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectivityConfig {
    pub enabled: bool,
    pub mode: ConnectivityMode,
    pub http_host: String,
    pub icmp_host: String,
    pub interval_secs: u64,
}

impl Default for ConnectivityConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: ConnectivityMode::Http,
            http_host: "https://captive.apple.com".to_string(),
            icmp_host: "1.1.1.1".to_string(),
            interval_secs: 30,
        }
    }
}

impl ConnectivityConfig {
    pub fn active_host(&self) -> &str {
        match self.mode {
            ConnectivityMode::Http => &self.http_host,
            ConnectivityMode::Icmp => &self.icmp_host,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationConfig {
    pub enabled: bool,
    /// Global option matching upstream exelban/stats (#3816):
    /// when true, keep threshold notifications in the notification center after recovery.
    pub keep_after_recovery: bool,
    pub cpu_threshold: Option<f64>,
    pub gpu_threshold: Option<f64>,
    pub ram_threshold: Option<f64>,
    pub temp_threshold: Option<f64>,
    pub battery_low_threshold: Option<f64>,
    pub streak_required: u32,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            keep_after_recovery: false,
            cpu_threshold: Some(90.0),
            gpu_threshold: Some(90.0),
            ram_threshold: Some(90.0),
            temp_threshold: Some(85.0),
            battery_low_threshold: Some(15.0),
            streak_required: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub pinned_sensors: Vec<String>,
    pub history_range: HistoryRange,
    pub connectivity: ConnectivityConfig,
    pub notifications: NotificationConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            pinned_sensors: Vec::new(),
            history_range: HistoryRange::Live,
            connectivity: ConnectivityConfig::default(),
            notifications: NotificationConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn default_path() -> Option<PathBuf> {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join("omarchy-stats/config.json"));
        }
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".config/omarchy-stats/config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::default_path() else {
            return Err("cannot determine config directory".to_string());
        };
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
        }
        let payload =
            serde_json::to_string_pretty(self).map_err(|e| format!("serialize config: {e}"))?;
        let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
        fs::write(&tmp, payload).map_err(|e| format!("write temp config: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("commit config: {e}")
        })
    }

    pub fn toggle_pinned_sensor(&mut self, key: &str) -> bool {
        if let Some(idx) = self.pinned_sensors.iter().position(|k| k == key) {
            self.pinned_sensors.remove(idx);
            false
        } else {
            self.pinned_sensors.push(key.to_string());
            true
        }
    }

    pub fn is_sensor_pinned(&self, key: &str) -> bool {
        self.pinned_sensors.iter().any(|k| k == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_upstream_connectivity_and_notifications() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.connectivity.mode, ConnectivityMode::Http);
        assert_eq!(cfg.connectivity.http_host, "https://captive.apple.com");
        assert_eq!(cfg.connectivity.icmp_host, "1.1.1.1");
        assert!(!cfg.notifications.keep_after_recovery);
        assert_eq!(cfg.history_range, HistoryRange::Live);
    }

    #[test]
    fn roundtrip_save_load_and_pin_toggle() {
        let dir =
            std::env::temp_dir().join(format!("omarchy-stats-cfg-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut cfg = AppConfig::default();
        assert!(cfg.toggle_pinned_sensor("temp:GPU Die"));
        assert!(cfg.is_sensor_pinned("temp:GPU Die"));
        cfg.notifications.keep_after_recovery = true;
        cfg.history_range = HistoryRange::H6;
        cfg.save_to(&path).expect("save");

        let loaded = AppConfig::load_from(&path);
        assert!(loaded.is_sensor_pinned("temp:GPU Die"));
        assert!(loaded.notifications.keep_after_recovery);
        assert_eq!(loaded.history_range, HistoryRange::H6);

        let _ = fs::remove_dir_all(&dir);
    }
}
