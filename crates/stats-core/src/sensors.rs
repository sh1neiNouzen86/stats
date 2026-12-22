use std::fs;
use std::path::Path;

use crate::schema::{FanReading, GpuStats, SensorReading, SensorsStats};
use crate::system::read_trimmed;

pub struct SensorsBundle {
    pub sensors: SensorsStats,
    pub nvme_temp_c: Option<f64>,
    pub nand_temp_c: Option<f64>,
}

pub fn sample_sensors(gpu: &GpuStats) -> SensorsBundle {
    let mut temperatures: Vec<SensorReading> = Vec::new();
    let mut powers: Vec<SensorReading> = Vec::new();
    let mut voltages: Vec<SensorReading> = Vec::new();
    let mut currents: Vec<SensorReading> = Vec::new();
    let mut fans: Vec<FanReading> = Vec::new();

    let mut nvme_temp_c: Option<f64> = None;
    let mut nand_temp_c: Option<f64> = None;
    let mut total_power_w: Option<f64> = None;

    if gpu.available {
        if let Some(gt) = gpu.temp_c {
            temperatures.push(SensorReading {
                name: "GPU Die".to_string(),
                source: "agx".to_string(),
                value: gt,
                unit: "°C".to_string(),
            });
        }
        powers.push(SensorReading {
            name: "GPU Power".to_string(),
            source: "agx".to_string(),
            value: gpu.power_w,
            unit: "W".to_string(),
        });
    }

    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        let mut hwmon_dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        hwmon_dirs.sort();

        for dir in hwmon_dirs {
            let source = read_trimmed(&format!("{}/name", dir.display()))
                .unwrap_or_else(|| "hwmon".to_string());

            if source.starts_with("tas2770") || source.starts_with("tps6598x") {
                continue;
            }

            let Ok(files) = fs::read_dir(&dir) else {
                continue;
            };
            let mut input_names: Vec<String> = files
                .flatten()
                .filter_map(|e| {
                    let s = e.file_name().to_string_lossy().into_owned();
                    if s.ends_with("_input") { Some(s) } else { None }
                })
                .collect();
            input_names.sort();

            for fname in input_names {
                let prefix = fname.trim_end_matches("_input");
                let Some(raw) = read_i64(&dir, &fname) else {
                    continue;
                };
                let label = read_trimmed(&format!("{}/{}_label", dir.display(), prefix));

                if prefix.starts_with("temp") {
                    let c = round1(raw as f64 / 1000.0);
                    if !(-20.0..=150.0).contains(&c) || source == "macsmc_battery" {
                        continue;
                    }
                    let name = label.unwrap_or_else(|| {
                        if source == "nvme" {
                            "NVMe Composite".to_string()
                        } else {
                            format!("{source} {prefix}")
                        }
                    });
                    if source == "nvme" && nvme_temp_c.is_none() {
                        nvme_temp_c = Some(c);
                    }
                    if name.to_lowercase().contains("nand") && nand_temp_c.is_none() {
                        nand_temp_c = Some(c);
                    }
                    temperatures.push(SensorReading {
                        name,
                        source: source.clone(),
                        value: c,
                        unit: "°C".to_string(),
                    });
                } else if prefix.starts_with("power") {
                    if source == "macsmc_ac" || source == "macsmc_battery" {
                        continue;
                    }
                    let w = round2(raw as f64 / 1_000_000.0);
                    let name = label.unwrap_or_else(|| format!("{source} {prefix}"));
                    if name.to_lowercase().contains("total system") {
                        total_power_w = Some(w);
                    }
                    powers.push(SensorReading {
                        name,
                        source: source.clone(),
                        value: w,
                        unit: "W".to_string(),
                    });
                } else if prefix.starts_with("in") {
                    if source == "macsmc_battery" {
                        continue;
                    }
                    let v = round2(raw as f64 / 1000.0);
                    let name = label.unwrap_or_else(|| format!("{source} {prefix}"));
                    voltages.push(SensorReading {
                        name,
                        source: source.clone(),
                        value: v,
                        unit: "V".to_string(),
                    });
                } else if prefix.starts_with("curr") {
                    if source == "macsmc_battery" {
                        continue;
                    }
                    let a = round2(raw as f64 / 1000.0);
                    let name = label.unwrap_or_else(|| format!("{source} {prefix}"));
                    currents.push(SensorReading {
                        name,
                        source: source.clone(),
                        value: a,
                        unit: "A".to_string(),
                    });
                } else if prefix.starts_with("fan") {
                    let rpm = raw.max(0) as u32;
                    let min_rpm =
                        read_i64(&dir, &format!("{prefix}_min")).unwrap_or(0).max(0) as u32;
                    let max_rpm =
                        read_i64(&dir, &format!("{prefix}_max")).unwrap_or(0).max(0) as u32;
                    let target_rpm =
                        read_i64(&dir, &format!("{prefix}_target")).map(|v| v.max(0) as u32);
                    let pct = if max_rpm > 0 {
                        round1((rpm as f64 / max_rpm as f64 * 100.0).clamp(0.0, 100.0))
                    } else {
                        0.0
                    };
                    let name = label
                        .unwrap_or_else(|| format!("Fan {}", prefix.trim_start_matches("fan")));
                    fans.push(FanReading {
                        name,
                        rpm,
                        min_rpm,
                        max_rpm,
                        target_rpm,
                        pct,
                    });
                }
            }
        }
    }

    let (hottest_temp_c, hottest_temp_name) = temperatures
        .iter()
        .max_by(|a, b| {
            a.value
                .partial_cmp(&b.value)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|s| (Some(s.value), s.name.clone()))
        .unwrap_or((None, String::new()));

    let max_fan_rpm = fans.iter().map(|f| f.rpm).max();

    SensorsBundle {
        sensors: SensorsStats {
            total_power_w,
            hottest_temp_c,
            hottest_temp_name,
            max_fan_rpm,
            fan_control: crate::fan_control::probe_fan_control_status(),
            temperatures,
            powers,
            voltages,
            currents,
            fans,
        },
        nvme_temp_c,
        nand_temp_c,
    }
}

fn read_i64(dir: &Path, file: &str) -> Option<i64> {
    fs::read_to_string(dir.join(file))
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
