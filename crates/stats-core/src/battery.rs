use std::fs;
use std::path::{Path, PathBuf};

use crate::schema::{BatteryStats, UsbPdPort};
use crate::system::read_trimmed;

pub fn sample_battery() -> BatteryStats {
    let psy_dir = Path::new("/sys/class/power_supply");
    let mut bat_dir: Option<PathBuf> = None;
    let mut ac_dir: Option<PathBuf> = None;
    let mut usb_pd_ports: Vec<UsbPdPort> = Vec::new();

    if let Ok(entries) = fs::read_dir(psy_dir) {
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for path in dirs {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ptype = read_trimmed(&format!("{}/type", path.display())).unwrap_or_default();

            if name == "macsmc-battery"
                || (bat_dir.is_none() && ptype == "Battery" && !name.starts_with("hidpp_"))
            {
                bat_dir = Some(path);
            } else if name == "macsmc-ac" || (ac_dir.is_none() && ptype == "Mains") {
                ac_dir = Some(path);
            } else if name.contains("tps6598x") || name.contains("usb-pd") || ptype == "USB" {
                let online = read_i64(&path, "online").unwrap_or(0) != 0;
                let usb_type = read_trimmed(&format!("{}/usb_type", path.display()))
                    .map(|s| extract_bracketed(&s))
                    .unwrap_or_else(|| "USB-C".to_string());
                let short_name = if let Some(addr) = name.rsplit('-').next() {
                    format!("USB-C ({addr})")
                } else {
                    name
                };
                usb_pd_ports.push(UsbPdPort {
                    name: short_name,
                    online,
                    usb_type,
                });
            }
        }
    }

    let (ac_online, ac_power_w, ac_limit_w) = if let Some(ref ac) = ac_dir {
        let online = read_i64(ac, "online").unwrap_or(0) != 0;
        let power_w = read_i64(ac, "power_now")
            .map(|uw| uw as f64 / 1_000_000.0)
            .unwrap_or(0.0);
        let limit_w = read_i64(ac, "input_power_limit")
            .map(|uw| uw as f64 / 1_000_000.0)
            .unwrap_or(0.0);
        (online, round2(power_w), round1(limit_w))
    } else {
        (false, 0.0, 0.0)
    };

    let Some(bat) = bat_dir else {
        return BatteryStats {
            present: false,
            capacity_pct: 0.0,
            status: "Not present".to_string(),
            health_status: String::new(),
            health_pct: 0.0,
            cycle_count: 0,
            temp_c: None,
            voltage_v: 0.0,
            current_a: 0.0,
            power_w: 0.0,
            charge_now_mah: 0.0,
            charge_full_mah: 0.0,
            charge_design_mah: 0.0,
            charge_counter_mah: None,
            energy_now_wh: 0.0,
            energy_full_wh: 0.0,
            energy_design_wh: 0.0,
            time_to_empty_mins: None,
            time_to_full_mins: None,
            ac_online,
            ac_power_w,
            ac_limit_w,
            charge_behaviour: String::new(),
            charge_start_threshold: None,
            charge_end_threshold: None,
            usb_pd_ports,
        };
    };

    let capacity_pct = read_i64(&bat, "capacity")
        .map(|v| (v as f64).clamp(0.0, 100.0))
        .unwrap_or(0.0);
    let status =
        read_trimmed(&format!("{}/status", bat.display())).unwrap_or_else(|| "Unknown".to_string());
    let health_status = read_trimmed(&format!("{}/health", bat.display())).unwrap_or_default();
    let cycle_count = read_i64(&bat, "cycle_count").unwrap_or(0).max(0) as u32;

    let temp_c = read_i64(&bat, "temp").map(|t| round1(t as f64 / 10.0));
    let voltage_v = read_i64(&bat, "voltage_now")
        .map(|uv| round2(uv as f64 / 1_000_000.0))
        .unwrap_or(0.0);
    let current_a = read_i64(&bat, "current_now")
        .map(|ua| round2(ua as f64 / 1_000_000.0))
        .unwrap_or(0.0);
    let power_w = read_i64(&bat, "power_now")
        .map(|uw| round2(uw as f64 / 1_000_000.0))
        .unwrap_or_else(|| round2(voltage_v * current_a));

    let charge_now_raw = read_i64(&bat, "charge_now");
    let charge_full_raw = read_i64(&bat, "charge_full");
    let charge_design_raw = read_i64(&bat, "charge_full_design");
    let charge_counter_mah =
        read_i64(&bat, "charge_counter").map(|uah| round1(uah as f64 / 1000.0));

    let charge_now_mah = charge_now_raw
        .map(|v| round1(v as f64 / 1000.0))
        .unwrap_or(0.0);
    let charge_full_mah = charge_full_raw
        .map(|v| round1(v as f64 / 1000.0))
        .unwrap_or(0.0);
    let charge_design_mah = charge_design_raw
        .map(|v| round1(v as f64 / 1000.0))
        .unwrap_or(0.0);

    let energy_now_wh = read_i64(&bat, "energy_now")
        .map(|uwh| round2(uwh as f64 / 1_000_000.0))
        .unwrap_or(0.0);
    let energy_full_wh = read_i64(&bat, "energy_full")
        .map(|uwh| round2(uwh as f64 / 1_000_000.0))
        .unwrap_or(0.0);
    let energy_design_wh = read_i64(&bat, "energy_full_design")
        .map(|uwh| round2(uwh as f64 / 1_000_000.0))
        .unwrap_or(0.0);

    let health_pct = match (charge_full_raw, charge_design_raw) {
        (Some(full), Some(design)) if design > 0 => {
            round1((full as f64 / design as f64 * 100.0).clamp(0.0, 100.0))
        }
        _ if energy_design_wh > 0.0 => {
            round1((energy_full_wh / energy_design_wh * 100.0).clamp(0.0, 100.0))
        }
        _ => 0.0,
    };

    let time_to_empty_mins = read_i64(&bat, "time_to_empty_now")
        .filter(|&s| s > 0 && s < 60 * 60 * 100)
        .map(|s| (s / 60) as u32);
    let time_to_full_mins = read_i64(&bat, "time_to_full_now")
        .filter(|&s| s > 0 && s < 60 * 60 * 100)
        .map(|s| (s / 60) as u32);

    let charge_behaviour = read_trimmed(&format!("{}/charge_behaviour", bat.display()))
        .map(|s| extract_bracketed(&s))
        .unwrap_or_default();
    let charge_start_threshold =
        read_i64(&bat, "charge_control_start_threshold").map(|v| v.clamp(0, 100) as u32);
    let charge_end_threshold =
        read_i64(&bat, "charge_control_end_threshold").map(|v| v.clamp(0, 100) as u32);

    BatteryStats {
        present: true,
        capacity_pct,
        status,
        health_status,
        health_pct,
        cycle_count,
        temp_c,
        voltage_v,
        current_a,
        power_w,
        charge_now_mah,
        charge_full_mah,
        charge_design_mah,
        charge_counter_mah,
        energy_now_wh,
        energy_full_wh,
        energy_design_wh,
        time_to_empty_mins,
        time_to_full_mins,
        ac_online,
        ac_power_w,
        ac_limit_w,
        charge_behaviour,
        charge_start_threshold,
        charge_end_threshold,
        usb_pd_ports,
    }
}

fn read_i64(dir: &Path, file: &str) -> Option<i64> {
    fs::read_to_string(dir.join(file))
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()
}

fn extract_bracketed(s: &str) -> String {
    if let (Some(start), Some(end)) = (s.find('['), s.find(']'))
        && end > start
    {
        return s[start + 1..end].to_string();
    }
    s.trim().to_string()
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracketed_selection_parser() {
        assert_eq!(
            extract_bracketed("[auto] inhibit-charge force-discharge"),
            "auto"
        );
        assert_eq!(extract_bracketed("C [PD]"), "PD");
        assert_eq!(extract_bracketed("[C] PD"), "C");
    }
}
