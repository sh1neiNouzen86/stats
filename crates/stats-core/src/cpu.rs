use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use crate::schema::{CpuCluster, CpuCore, CpuStats, ProcessUsage};
use crate::system::read_trimmed;

#[derive(Debug, Clone, Copy, Default)]
struct CpuTimes {
    user: u64,
    nice: u64,
    system: u64,
    idle: u64,
    iowait: u64,
    irq: u64,
    softirq: u64,
    steal: u64,
}

impl CpuTimes {
    fn total(&self) -> u64 {
        self.user
            + self.nice
            + self.system
            + self.idle
            + self.iowait
            + self.irq
            + self.softirq
            + self.steal
    }

    fn active(&self) -> u64 {
        self.total().saturating_sub(self.idle + self.iowait)
    }

    fn user_total(&self) -> u64 {
        self.user + self.nice
    }

    fn system_total(&self) -> u64 {
        self.system + self.irq + self.softirq + self.steal
    }
}

#[derive(Debug, Clone)]
struct CoreMeta {
    id: usize,
    cluster_id: u32,
    kind: String,
    policy_path: Option<String>,
}

pub struct CpuCollector {
    cores: Vec<CoreMeta>,
    prev_total: Option<CpuTimes>,
    prev_cores: HashMap<usize, CpuTimes>,
    prev_procs: HashMap<u32, u64>,
    page_size: u64,
    cached_top_procs: Vec<ProcessUsage>,
    cached_top_mem_procs: Vec<ProcessUsage>,
    tick_counter: u64,
}

impl CpuCollector {
    pub fn new() -> Self {
        let cores = discover_topology();
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;
        Self {
            cores,
            prev_total: None,
            prev_cores: HashMap::new(),
            prev_procs: HashMap::new(),
            page_size,
            cached_top_procs: Vec::new(),
            cached_top_mem_procs: Vec::new(),
            tick_counter: 0,
        }
    }

    pub fn top_mem_processes(&self) -> Vec<ProcessUsage> {
        self.cached_top_mem_procs.clone()
    }

    pub fn sample(&mut self) -> CpuStats {
        let (total_now, cores_now) = read_proc_stat();

        let (total_pct, user_pct, system_pct, iowait_pct, total_delta) =
            if let Some(prev) = self.prev_total {
                let dt = total_now.total().saturating_sub(prev.total());
                if dt > 0 {
                    let da = total_now.active().saturating_sub(prev.active()) as f64;
                    let du = total_now.user_total().saturating_sub(prev.user_total()) as f64;
                    let ds = total_now.system_total().saturating_sub(prev.system_total()) as f64;
                    let dw = total_now.iowait.saturating_sub(prev.iowait) as f64;
                    let denom = dt as f64;
                    (
                        (da / denom * 100.0).clamp(0.0, 100.0),
                        (du / denom * 100.0).clamp(0.0, 100.0),
                        (ds / denom * 100.0).clamp(0.0, 100.0),
                        (dw / denom * 100.0).clamp(0.0, 100.0),
                        dt,
                    )
                } else {
                    (0.0, 0.0, 0.0, 0.0, 0)
                }
            } else {
                (0.0, 0.0, 0.0, 0.0, 0)
            };

        self.prev_total = Some(total_now);

        let mut core_stats = Vec::with_capacity(self.cores.len());
        let mut cluster_acc: BTreeMap<u32, (String, Vec<f64>, Option<String>)> = BTreeMap::new();

        for meta in &self.cores {
            let usage_pct = match (self.prev_cores.get(&meta.id), cores_now.get(&meta.id)) {
                (Some(prev), Some(now)) => {
                    let dt = now.total().saturating_sub(prev.total());
                    if dt > 0 {
                        let da = now.active().saturating_sub(prev.active()) as f64;
                        (da / dt as f64 * 100.0).clamp(0.0, 100.0)
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };

            let freq_mhz = read_core_freq_mhz(meta.id, meta.policy_path.as_deref());
            core_stats.push(CpuCore {
                id: meta.id,
                cluster_id: meta.cluster_id,
                kind: meta.kind.clone(),
                usage_pct: round1(usage_pct),
                freq_mhz: round1(freq_mhz),
            });

            let entry = cluster_acc
                .entry(meta.cluster_id)
                .or_insert_with(|| (meta.kind.clone(), Vec::new(), meta.policy_path.clone()));
            entry.1.push(usage_pct);
        }

        self.prev_cores = cores_now;

        let mut clusters = Vec::new();
        for (cluster_id, (kind, usages, policy_path)) in cluster_acc {
            let count = usages.len();
            let avg_usage = if count > 0 {
                usages.iter().sum::<f64>() / count as f64
            } else {
                0.0
            };
            let (freq_mhz, min_mhz, max_mhz, governor) = read_policy_info(policy_path.as_deref());
            let name = match kind.as_str() {
                "E" => "E-Cores".to_string(),
                "P" => "P-Cores".to_string(),
                _ => format!("Cluster {cluster_id}"),
            };
            clusters.push(CpuCluster {
                id: cluster_id,
                kind,
                name,
                core_count: count,
                usage_pct: round1(avg_usage),
                freq_mhz: round1(freq_mhz),
                min_mhz: round1(min_mhz),
                max_mhz: round1(max_mhz),
                governor,
            });
        }

        let (load_1, load_5, load_15) = read_loadavg();

        if self.tick_counter == 0 || self.tick_counter == 1 || self.tick_counter.is_multiple_of(2) {
            self.scan_processes(total_delta, self.cores.len().max(1));
        }
        self.tick_counter += 1;

        CpuStats {
            total_pct: round1(total_pct),
            user_pct: round1(user_pct),
            system_pct: round1(system_pct),
            iowait_pct: round1(iowait_pct),
            load_1,
            load_5,
            load_15,
            core_count: self.cores.len(),
            clusters,
            cores: core_stats,
            top_processes: self.cached_top_procs.clone(),
        }
    }

    fn scan_processes(&mut self, total_cpu_delta: u64, num_cores: usize) {
        let mut next_prev = HashMap::new();
        let mut procs = Vec::new();

        let Ok(entries) = fs::read_dir("/proc") else {
            return;
        };

        for entry in entries.flatten() {
            let fname = entry.file_name();
            let Some(name_str) = fname.to_str() else {
                continue;
            };
            let Ok(pid) = name_str.parse::<u32>() else {
                continue;
            };

            let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
                continue;
            };
            let Some(open) = stat.find('(') else { continue };
            let Some(close) = stat.rfind(')') else {
                continue;
            };
            if close <= open {
                continue;
            }
            let comm = stat[open + 1..close].trim().to_string();
            let rest = &stat[close + 2..];
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() <= 21 {
                continue;
            }
            let utime: u64 = fields[11].parse().unwrap_or(0);
            let stime: u64 = fields[12].parse().unwrap_or(0);
            let rss_pages: u64 = fields[21].parse().unwrap_or(0);
            let ticks = utime.saturating_add(stime);
            let mem_bytes = rss_pages.saturating_mul(self.page_size);

            let cpu_pct = if total_cpu_delta > 0 {
                if let Some(&prev) = self.prev_procs.get(&pid) {
                    let dt = ticks.saturating_sub(prev);
                    (dt as f64 / total_cpu_delta as f64 * 100.0 * num_cores as f64)
                        .min(100.0 * num_cores as f64)
                } else {
                    0.0
                }
            } else {
                0.0
            };

            next_prev.insert(pid, ticks);
            procs.push(ProcessUsage {
                pid,
                name: comm,
                cpu_pct: round1(cpu_pct),
                mem_bytes,
            });
        }

        self.prev_procs = next_prev;

        let mut by_cpu = procs.clone();
        by_cpu.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        });
        by_cpu.truncate(6);
        self.cached_top_procs = by_cpu;

        procs.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
        procs.truncate(6);
        self.cached_top_mem_procs = procs;
    }
}

impl Default for CpuCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn discover_topology() -> Vec<CoreMeta> {
    let mut cpu_policy: HashMap<usize, String> = HashMap::new();
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu/cpufreq") {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("policy") {
                continue;
            }
            if let Some(related) = read_trimmed(&format!("{}/related_cpus", path.display())) {
                for tok in related.split_whitespace() {
                    if let Ok(id) = tok.parse::<usize>() {
                        cpu_policy.insert(id, path.display().to_string());
                    }
                }
            }
        }
    }

    let mut raw_cores: Vec<(usize, u32, Option<u32>, Option<String>)> = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            let Some(num_str) = fname.strip_prefix("cpu") else {
                continue;
            };
            let Ok(id) = num_str.parse::<usize>() else {
                continue;
            };

            let base = entry.path();
            let cluster_id = read_trimmed(&format!("{}/topology/cluster_id", base.display()))
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            let capacity = read_trimmed(&format!("{}/cpu_capacity", base.display()))
                .and_then(|s| s.parse::<u32>().ok());
            let policy = cpu_policy.get(&id).cloned();
            raw_cores.push((id, cluster_id, capacity, policy));
        }
    }

    raw_cores.sort_by_key(|c| c.0);

    let caps: Vec<u32> = raw_cores.iter().filter_map(|c| c.2).collect();
    let min_cap = caps.iter().copied().min();
    let max_cap = caps.iter().copied().max();
    let heterogeneous = matches!((min_cap, max_cap), (Some(mn), Some(mx)) if mn < mx);

    raw_cores
        .into_iter()
        .map(|(id, cluster_id, cap, policy_path)| {
            let kind = if heterogeneous {
                match (cap, max_cap) {
                    (Some(c), Some(mx)) if c < mx => "E".to_string(),
                    _ => "P".to_string(),
                }
            } else {
                "CPU".to_string()
            };
            CoreMeta {
                id,
                cluster_id,
                kind,
                policy_path,
            }
        })
        .collect()
}

fn read_core_freq_mhz(cpu_id: usize, policy_path: Option<&str>) -> f64 {
    let direct = format!("/sys/devices/system/cpu/cpu{cpu_id}/cpufreq/scaling_cur_freq");
    if let Some(khz) = read_trimmed(&direct).and_then(|s| s.parse::<f64>().ok()) {
        return khz / 1000.0;
    }
    if let Some(policy) = policy_path
        && let Some(khz) =
            read_trimmed(&format!("{policy}/scaling_cur_freq")).and_then(|s| s.parse::<f64>().ok())
    {
        return khz / 1000.0;
    }
    0.0
}

fn read_policy_info(policy_path: Option<&str>) -> (f64, f64, f64, String) {
    let Some(policy) = policy_path else {
        return (0.0, 0.0, 0.0, String::new());
    };
    if !Path::new(policy).exists() {
        return (0.0, 0.0, 0.0, String::new());
    }
    let cur = read_trimmed(&format!("{policy}/scaling_cur_freq"))
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1000.0;
    let min = read_trimmed(&format!("{policy}/cpuinfo_min_freq"))
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1000.0;
    let max = read_trimmed(&format!("{policy}/cpuinfo_max_freq"))
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1000.0;
    let gov = read_trimmed(&format!("{policy}/scaling_governor")).unwrap_or_default();
    (cur, min, max, gov)
}

fn read_proc_stat() -> (CpuTimes, HashMap<usize, CpuTimes>) {
    let mut total = CpuTimes::default();
    let mut cores = HashMap::new();

    let Ok(content) = fs::read_to_string("/proc/stat") else {
        return (total, cores);
    };

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else { continue };
        if !tag.starts_with("cpu") {
            continue;
        }
        let nums: Vec<u64> = parts.filter_map(|p| p.parse().ok()).collect();
        if nums.len() < 4 {
            continue;
        }
        let t = CpuTimes {
            user: nums[0],
            nice: nums[1],
            system: nums[2],
            idle: nums[3],
            iowait: *nums.get(4).unwrap_or(&0),
            irq: *nums.get(5).unwrap_or(&0),
            softirq: *nums.get(6).unwrap_or(&0),
            steal: *nums.get(7).unwrap_or(&0),
        };
        if tag == "cpu" {
            total = t;
        } else if let Ok(id) = tag[3..].parse::<usize>() {
            cores.insert(id, t);
        }
    }

    (total, cores)
}

fn read_loadavg() -> (f64, f64, f64) {
    let Ok(content) = fs::read_to_string("/proc/loadavg") else {
        return (0.0, 0.0, 0.0);
    };
    let mut parts = content.split_whitespace();
    let l1 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let l5 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let l15 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    (l1, l5, l15)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
