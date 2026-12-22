use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::schema::{BluetoothDevice, BluetoothStats};
use crate::system::read_trimmed;

pub struct BluetoothCollector {
    cached: Vec<BluetoothDevice>,
    last_refresh: Option<Instant>,
}

impl BluetoothCollector {
    pub fn new() -> Self {
        Self {
            cached: Vec::new(),
            last_refresh: None,
        }
    }

    pub fn sample(&mut self) -> BluetoothStats {
        let now = Instant::now();
        let needs_refresh = self
            .last_refresh
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(12));
        if needs_refresh {
            self.last_refresh = Some(now);
            self.cached = probe_bluetooth();
        }
        BluetoothStats {
            devices: self.cached.clone(),
        }
    }
}

impl Default for BluetoothCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn probe_bluetooth() -> Vec<BluetoothDevice> {
    let mut devices: HashMap<String, BluetoothDevice> = HashMap::new();

    if let Ok(out) = Command::new("bluetoothctl")
        .args(["devices", "Connected"])
        .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("Device ") else {
                continue;
            };
            let Some((addr, name)) = rest.split_once(' ') else {
                continue;
            };
            let addr_clean = addr.trim().to_uppercase();
            let name_clean = name.trim().to_string();
            let mut battery_pct = None;
            let mut kind = "bluetooth".to_string();

            if let Ok(info_out) = Command::new("bluetoothctl")
                .args(["info", &addr_clean])
                .output()
                && info_out.status.success()
            {
                let info = String::from_utf8_lossy(&info_out.stdout);
                for iline in info.lines() {
                    let l = iline.trim();
                    if let Some(icon) = l.strip_prefix("Icon:") {
                        kind = icon.trim().to_string();
                    } else if let Some(b) = l.strip_prefix("Battery Percentage:")
                        && let (Some(lp), Some(rp)) = (b.find('('), b.find(')'))
                        && rp > lp
                    {
                        battery_pct = b[lp + 1..rp].trim().parse::<u32>().ok();
                    }
                }
            }

            devices.insert(
                addr_clean.clone(),
                BluetoothDevice {
                    name: name_clean,
                    address: addr_clean,
                    kind,
                    battery_pct,
                    connected: true,
                },
            );
        }
    }

    if let Ok(entries) = fs::read_dir(Path::new("/sys/class/power_supply")) {
        for entry in entries.flatten() {
            let path = entry.path();
            let scope = read_trimmed(&format!("{}/scope", path.display())).unwrap_or_default();
            if scope != "Device" {
                continue;
            }
            let model = read_trimmed(&format!("{}/model_name", path.display()))
                .unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
            let cap = read_trimmed(&format!("{}/capacity", path.display()))
                .and_then(|s| s.parse::<u32>().ok());
            let key = format!("hid:{}", entry.file_name().to_string_lossy());
            if let Some(existing) = devices.values_mut().find(|d| d.name == model) {
                if existing.battery_pct.is_none() {
                    existing.battery_pct = cap;
                }
            } else {
                devices.insert(
                    key,
                    BluetoothDevice {
                        name: model,
                        address: String::new(),
                        kind: "input".to_string(),
                        battery_pct: cap,
                        connected: true,
                    },
                );
            }
        }
    }

    let mut list: Vec<BluetoothDevice> = devices.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}
