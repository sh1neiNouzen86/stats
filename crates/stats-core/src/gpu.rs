use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use crate::schema::{GpuProcessUsage, GpuStats};

pub struct GpuCollector {
    agx_dir: Option<PathBuf>,
    gpu_name: String,
    driver_name: String,
    prev_busy_ns: Option<u64>,
    prev_jobs: Option<u64>,
    prev_time: Option<Instant>,
    prev_proc_ns: HashMap<u32, u64>,
    prev_proc_time: Option<Instant>,
    cached_top_procs: Vec<GpuProcessUsage>,
    tick_counter: u64,
}

impl GpuCollector {
    pub fn new(chip: &str) -> Self {
        let agx_dir = find_agx_device();
        let gpu_name = if chip.starts_with("Apple ") {
            format!("{chip} GPU")
        } else {
            "Apple AGX GPU".to_string()
        };
        Self {
            agx_dir,
            gpu_name,
            driver_name: "asahi-agx".to_string(),
            prev_busy_ns: None,
            prev_jobs: None,
            prev_time: None,
            prev_proc_ns: HashMap::new(),
            prev_proc_time: None,
            cached_top_procs: Vec::new(),
            tick_counter: 0,
        }
    }

    pub fn sample(&mut self) -> GpuStats {
        let Some(ref dir) = self.agx_dir else {
            return GpuStats {
                available: false,
                name: self.gpu_name.clone(),
                driver: self.driver_name.clone(),
                usage_pct: 0.0,
                freq_mhz: 0.0,
                pstate: 0,
                power_w: 0.0,
                temp_c: None,
                jobs_per_sec: 0.0,
                total_jobs: 0,
                busy_ns: 0,
                mem_committed_bytes: 0,
                mem_resident_bytes: 0,
                mem_kernel_bytes: 0,
                mem_limit_bytes: 0,
                mem_client_limit_bytes: 0,
                mem_used_pct: 0.0,
                top_processes: Vec::new(),
            };
        };

        let now = Instant::now();
        let stats_raw = fs::read_to_string(dir.join("agx_stats")).unwrap_or_default();
        let mem_raw = fs::read_to_string(dir.join("gpu_memory")).unwrap_or_default();

        let kv = parse_kv(&stats_raw);
        let mem_kv = parse_kv(&mem_raw);

        let busy_ns = *kv.get("busy_ns").unwrap_or(&0);
        let jobs = *kv.get("jobs").unwrap_or(&0);
        let pstate = *kv.get("pstate").unwrap_or(&0) as u32;
        let power_mw = *kv.get("power_mw").unwrap_or(&0);
        let freq_hz = *kv.get("requested_frequency_hz").unwrap_or(&0);

        let temp_raw = kv.get("temperature_raw").copied();
        let temp_scale = kv.get("temperature_scale").copied();
        let temp_c = parse_agx_temp(temp_raw, temp_scale);

        let (usage_pct, jobs_per_sec) = match (self.prev_busy_ns, self.prev_jobs, self.prev_time) {
            (Some(pb), Some(pj), Some(pt)) => {
                let elapsed_ns = now.duration_since(pt).as_nanos() as f64;
                if elapsed_ns > 0.0 {
                    let db = busy_ns.saturating_sub(pb) as f64;
                    let dj = jobs.saturating_sub(pj) as f64;
                    let usage = (db / elapsed_ns * 100.0).clamp(0.0, 100.0);
                    let jps = dj / (elapsed_ns / 1_000_000_000.0);
                    (usage, jps)
                } else {
                    (0.0, 0.0)
                }
            }
            _ => {
                let utils: Vec<u64> = ["util1", "util2", "util3", "util4"]
                    .iter()
                    .filter_map(|k| kv.get(*k).copied())
                    .collect();
                let u = if utils.is_empty() {
                    0.0
                } else {
                    (utils.iter().sum::<u64>() as f64 / utils.len() as f64).clamp(0.0, 100.0)
                };
                (u, 0.0)
            }
        };

        self.prev_busy_ns = Some(busy_ns);
        self.prev_jobs = Some(jobs);
        self.prev_time = Some(now);

        let mem_committed_bytes = *mem_kv.get("user_committed").unwrap_or(&0);
        let mem_resident_bytes = *mem_kv.get("user_resident").unwrap_or(&0);
        let mem_kernel_bytes = *mem_kv.get("kernel_resident").unwrap_or(&0);
        let mem_limit_bytes = *mem_kv.get("limit").unwrap_or(&0);
        let mem_client_limit_bytes = *mem_kv.get("client_limit").unwrap_or(&0);
        let total_resident = mem_resident_bytes.saturating_add(mem_kernel_bytes);
        let mem_used_pct = if mem_limit_bytes > 0 {
            (total_resident as f64 / mem_limit_bytes as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };

        if self.tick_counter.is_multiple_of(3) {
            self.scan_drm_processes(now);
        }
        self.tick_counter += 1;

        GpuStats {
            available: true,
            name: self.gpu_name.clone(),
            driver: self.driver_name.clone(),
            usage_pct: round1(usage_pct),
            freq_mhz: round1(freq_hz as f64 / 1_000_000.0),
            pstate,
            power_w: round2(power_mw as f64 / 1000.0),
            temp_c: temp_c.map(round1),
            jobs_per_sec: round1(jobs_per_sec),
            total_jobs: jobs,
            busy_ns,
            mem_committed_bytes,
            mem_resident_bytes,
            mem_kernel_bytes,
            mem_limit_bytes,
            mem_client_limit_bytes,
            mem_used_pct: round1(mem_used_pct),
            top_processes: self.cached_top_procs.clone(),
        }
    }

    fn scan_drm_processes(&mut self, now: Instant) {
        let elapsed_ns = self
            .prev_proc_time
            .map(|pt| now.duration_since(pt).as_nanos() as f64)
            .unwrap_or(0.0);

        let Ok(proc_entries) = fs::read_dir("/proc") else {
            return;
        };

        let mut next_ns: HashMap<u32, u64> = HashMap::new();
        let mut results: Vec<GpuProcessUsage> = Vec::new();

        for entry in proc_entries.flatten() {
            let fname = entry.file_name();
            let Some(pid_str) = fname.to_str() else {
                continue;
            };
            let Ok(pid) = pid_str.parse::<u32>() else {
                continue;
            };

            let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fdinfo")) else {
                continue;
            };

            let mut seen_clients: HashSet<String> = HashSet::new();
            let mut resident_bytes: u64 = 0;
            let mut engine_ns: u64 = 0;
            let mut has_drm = false;

            for fd in fds.flatten() {
                let Ok(content) = fs::read_to_string(fd.path()) else {
                    continue;
                };
                if !content.contains("drm-driver:") {
                    continue;
                }
                let mut is_asahi = false;
                let mut client_id = String::new();
                let mut fd_resident: u64 = 0;
                let mut fd_engine_ns: u64 = 0;

                for line in content.lines() {
                    if let Some(drv) = line.strip_prefix("drm-driver:") {
                        let d = drv.trim();
                        if d == "aurora" || d == "asahi" {
                            is_asahi = true;
                        }
                    } else if let Some(cid) = line.strip_prefix("drm-client-id:") {
                        client_id = cid.trim().to_string();
                    } else if let Some(val) = line.strip_prefix("drm-resident-system:") {
                        fd_resident = parse_drm_bytes(val.trim());
                    } else if let Some(val) = line
                        .strip_prefix("drm-engine-vertex:")
                        .or_else(|| line.strip_prefix("drm-engine-fragment:"))
                        .or_else(|| line.strip_prefix("drm-engine-compute:"))
                    {
                        fd_engine_ns = fd_engine_ns.saturating_add(parse_drm_ns(val.trim()));
                    }
                }

                if !is_asahi || client_id.is_empty() || !seen_clients.insert(client_id) {
                    continue;
                }
                has_drm = true;
                resident_bytes = resident_bytes.saturating_add(fd_resident);
                engine_ns = engine_ns.saturating_add(fd_engine_ns);
            }

            if !has_drm || (resident_bytes == 0 && engine_ns == 0) {
                continue;
            }

            let active_pct = if elapsed_ns > 0.0 {
                if let Some(&prev) = self.prev_proc_ns.get(&pid) {
                    let d = engine_ns.saturating_sub(prev) as f64;
                    (d / elapsed_ns * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };

            next_ns.insert(pid, engine_ns);
            let name = fs::read_to_string(format!("/proc/{pid}/comm"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| format!("pid-{pid}"));

            results.push(GpuProcessUsage {
                pid,
                name,
                resident_bytes,
                active_pct: round1(active_pct),
            });
        }

        self.prev_proc_ns = next_ns;
        self.prev_proc_time = Some(now);

        results.sort_by(|a, b| {
            b.resident_bytes.cmp(&a.resident_bytes).then_with(|| {
                b.active_pct
                    .partial_cmp(&a.active_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        results.truncate(6);
        self.cached_top_procs = results;
    }
}

/// Apple AGX firmware accumulates `temperature_scale` samples of 1/64 °C fixed-point readings.
pub fn parse_agx_temp(raw: Option<u64>, scale: Option<u64>) -> Option<f64> {
    let r = raw?;
    let s = scale?;
    if s == 0 || r == 0 {
        return None;
    }
    let temp = r as f64 / (s as f64 * 64.0);
    if (0.0..=150.0).contains(&temp) {
        Some(temp)
    } else {
        None
    }
}

fn find_agx_device() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/drm").ok()?;
    for entry in entries.flatten() {
        let dev = entry.path().join("device");
        if dev.join("agx_stats").is_file() {
            return Some(dev);
        }
    }
    None
}

fn parse_kv(text: &str) -> HashMap<String, u64> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(k), Some(v)) = (parts.next(), parts.next())
            && let Ok(num) = v.parse::<u64>()
        {
            map.insert(k.to_string(), num);
        }
    }
    map
}

fn parse_drm_bytes(val: &str) -> u64 {
    let mut parts = val.split_whitespace();
    let num: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    match parts.next() {
        Some("KiB") => num.saturating_mul(1024),
        Some("MiB") => num.saturating_mul(1024 * 1024),
        Some("GiB") => num.saturating_mul(1024 * 1024 * 1024),
        _ => num,
    }
}

fn parse_drm_ns(val: &str) -> u64 {
    val.split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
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
    fn agx_temp_formula_matches_m1_readings() {
        let t1 = parse_agx_temp(Some(17531), Some(5)).unwrap();
        let t2 = parse_agx_temp(Some(24210), Some(7)).unwrap();
        let t3 = parse_agx_temp(Some(13363), Some(4)).unwrap();
        assert!((t1 - 54.78).abs() < 0.05);
        assert!((t2 - 54.04).abs() < 0.05);
        assert!((t3 - 52.20).abs() < 0.05);
        assert_eq!(parse_agx_temp(Some(0), Some(0)), None);
    }
}
