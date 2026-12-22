use crate::schema::SystemInfo;
use std::fs;
use std::path::Path;

pub fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| {
            s.trim_matches(|c: char| c.is_whitespace() || c == '\0')
                .to_string()
        })
        .filter(|s| !s.is_empty())
}

pub(crate) fn read_i64(dir: &Path, file: &str) -> Option<i64> {
    fs::read_to_string(dir.join(file))
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()
}

pub(crate) fn read_u32(dir: &Path, file: &str) -> Option<u32> {
    fs::read_to_string(dir.join(file))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
}

pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn detect_chip(model: &str) -> String {
    if let Ok(bytes) = fs::read("/proc/device-tree/compatible") {
        let compat = String::from_utf8_lossy(&bytes);
        for (soc, name) in [
            ("t8103", "Apple M1"),
            ("t6000", "Apple M1 Pro"),
            ("t6001", "Apple M1 Max"),
            ("t6002", "Apple M1 Ultra"),
            ("t8112", "Apple M2"),
            ("t6020", "Apple M2 Pro"),
            ("t6021", "Apple M2 Max"),
            ("t6022", "Apple M2 Ultra"),
            ("t8122", "Apple M3"),
            ("t6030", "Apple M3 Pro"),
            ("t6031", "Apple M3 Max"),
            ("t8132", "Apple M4"),
            ("t6040", "Apple M4 Pro"),
            ("t6041", "Apple M4 Max"),
        ] {
            if compat.contains(soc) {
                return name.to_string();
            }
        }
    }

    for chip in [
        "M4 Max", "M4 Pro", "M4", "M3 Ultra", "M3 Max", "M3 Pro", "M3", "M2 Ultra", "M2 Max",
        "M2 Pro", "M2", "M1 Ultra", "M1 Max", "M1 Pro", "M1",
    ] {
        if model.contains(chip) {
            return format!("Apple {chip}");
        }
    }

    if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
        for line in cpuinfo.lines() {
            if let Some(rest) = line.strip_prefix("model name")
                && let Some((_, val)) = rest.split_once(':')
            {
                let v = val.trim();
                if !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }

    std::env::consts::ARCH.to_string()
}

pub struct SystemCollector {
    model: String,
    chip: String,
    arch: String,
    kernel: String,
    hostname: String,
}

impl SystemCollector {
    pub fn new() -> Self {
        let model = read_trimmed("/proc/device-tree/model")
            .or_else(|| read_trimmed("/sys/class/dmi/id/product_name"))
            .unwrap_or_else(|| "Linux Machine".to_string());
        let chip = detect_chip(&model);
        let arch = std::env::consts::ARCH.to_string();
        let kernel =
            read_trimmed("/proc/sys/kernel/osrelease").unwrap_or_else(|| "unknown".to_string());
        let hostname = read_trimmed("/proc/sys/kernel/hostname")
            .or_else(|| read_trimmed("/etc/hostname"))
            .unwrap_or_else(|| "localhost".to_string());

        Self {
            model,
            chip,
            arch,
            kernel,
            hostname,
        }
    }

    pub fn chip(&self) -> &str {
        &self.chip
    }

    pub fn sample(&self) -> SystemInfo {
        let uptime_secs = fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
            .map(|v| v.max(0.0) as u64)
            .unwrap_or(0);

        SystemInfo {
            model: self.model.clone(),
            chip: self.chip.clone(),
            arch: self.arch.clone(),
            kernel: self.kernel.clone(),
            hostname: self.hostname.clone(),
            uptime_secs,
        }
    }
}

impl Default for SystemCollector {
    fn default() -> Self {
        Self::new()
    }
}
