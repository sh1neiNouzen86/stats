use std::collections::HashMap;
use std::fs;

use crate::schema::{MemoryPressure, ProcessUsage, RamStats, ZramStats};

pub fn sample_ram(top_processes: Vec<ProcessUsage>) -> RamStats {
    let info = read_meminfo();
    let total = *info.get("MemTotal").unwrap_or(&0);
    let free = *info.get("MemFree").unwrap_or(&0);
    let available = *info.get("MemAvailable").unwrap_or(&free);
    let buffers = *info.get("Buffers").unwrap_or(&0);
    let cached = *info.get("Cached").unwrap_or(&0) + *info.get("SReclaimable").unwrap_or(&0);
    let active = *info.get("Active").unwrap_or(&0);
    let inactive = *info.get("Inactive").unwrap_or(&0);
    let unevictable = *info.get("Unevictable").unwrap_or(&0);
    let swap_total = *info.get("SwapTotal").unwrap_or(&0);
    let swap_free = *info.get("SwapFree").unwrap_or(&0);

    let used = total.saturating_sub(available);
    let used_pct = if total > 0 {
        (used as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let swap_used = swap_total.saturating_sub(swap_free);
    let swap_pct = if swap_total > 0 {
        (swap_used as f64 / swap_total as f64 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    RamStats {
        total_bytes: total,
        used_bytes: used,
        available_bytes: available,
        free_bytes: free,
        cached_bytes: cached,
        buffers_bytes: buffers,
        active_bytes: active,
        inactive_bytes: inactive,
        unevictable_bytes: unevictable,
        used_pct: round1(used_pct),
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_used,
        swap_pct: round1(swap_pct),
        zram: read_zram(),
        pressure: read_pressure(),
        top_processes,
    }
}

fn read_meminfo() -> HashMap<String, u64> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string("/proc/meminfo") else {
        return map;
    };
    for line in content.lines() {
        let Some((k, rest)) = line.split_once(':') else {
            continue;
        };
        let val_kb: u64 = rest
            .split_whitespace()
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        map.insert(k.trim().to_string(), val_kb.saturating_mul(1024));
    }
    map
}

fn read_zram() -> Option<ZramStats> {
    let text = fs::read_to_string("/sys/block/zram0/mm_stat").ok()?;
    let nums: Vec<u64> = text
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    if nums.len() < 3 {
        return None;
    }
    let orig = nums[0];
    let compr = nums[1];
    let mem_used = nums[2];
    let ratio = if compr > 0 {
        round2(orig as f64 / compr as f64)
    } else {
        0.0
    };
    Some(ZramStats {
        orig_data_bytes: orig,
        compr_data_bytes: compr,
        mem_used_bytes: mem_used,
        ratio,
    })
}

fn read_pressure() -> MemoryPressure {
    let mut some10 = 0.0;
    let mut some60 = 0.0;
    let mut full10 = 0.0;
    let mut full60 = 0.0;

    if let Ok(content) = fs::read_to_string("/proc/pressure/memory") {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("some ") {
                (some10, some60) = parse_psi_avgs(rest);
            } else if let Some(rest) = line.strip_prefix("full ") {
                (full10, full60) = parse_psi_avgs(rest);
            }
        }
    }

    let level = if full10 >= 5.0 || some10 >= 25.0 {
        "critical"
    } else if full10 >= 1.0 || some10 >= 5.0 {
        "warn"
    } else {
        "normal"
    };

    MemoryPressure {
        some_avg10: round2(some10),
        some_avg60: round2(some60),
        full_avg10: round2(full10),
        full_avg60: round2(full60),
        level: level.to_string(),
    }
}

fn parse_psi_avgs(line: &str) -> (f64, f64) {
    let mut a10 = 0.0;
    let mut a60 = 0.0;
    for tok in line.split_whitespace() {
        if let Some(v) = tok.strip_prefix("avg10=") {
            a10 = v.parse().unwrap_or(0.0);
        } else if let Some(v) = tok.strip_prefix("avg60=") {
            a60 = v.parse().unwrap_or(0.0);
        }
    }
    (a10, a60)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
