pub mod accumulator;
pub mod battery;
pub mod bluetooth;
pub mod clock;
pub mod config;
pub mod cpu;
pub mod disk;
pub mod fan_control;
pub mod gpu;
pub mod network;
pub mod notifications;
pub mod ram;
pub mod schema;
pub mod sensors;
pub mod system;
pub mod theme;

use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::accumulator::HistoryAccumulator;
use crate::bluetooth::BluetoothCollector;
use crate::clock::ClockCollector;
use crate::cpu::CpuCollector;
use crate::disk::DiskCollector;
use crate::gpu::GpuCollector;
use crate::network::NetworkCollector;
use crate::schema::TelemetrySnapshot;
use crate::system::SystemCollector;

pub struct CollectorEngine {
    system: SystemCollector,
    cpu: CpuCollector,
    gpu: GpuCollector,
    disk: DiskCollector,
    network: NetworkCollector,
    bluetooth: BluetoothCollector,
    clock: ClockCollector,
}

impl CollectorEngine {
    pub fn new() -> Self {
        let system = SystemCollector::new();
        let gpu = GpuCollector::new(system.chip());
        Self {
            system,
            cpu: CpuCollector::new(),
            gpu,
            disk: DiskCollector::new(),
            network: NetworkCollector::new(),
            bluetooth: BluetoothCollector::new(),
            clock: ClockCollector::new(),
        }
    }

    pub fn set_connectivity_config(&mut self, cfg: crate::config::ConnectivityConfig) {
        self.network.set_connectivity_config(cfg);
    }

    pub fn trigger_connectivity_check(&self) {
        self.network.trigger_connectivity_check();
    }

    pub fn sample(&mut self) -> TelemetrySnapshot {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let system = self.system.sample();
        let cpu = self.cpu.sample();
        let ram = ram::sample_ram(self.cpu.top_mem_processes());
        let gpu = self.gpu.sample();
        let sensor_bundle = sensors::sample_sensors(&gpu);
        let disk = self
            .disk
            .sample(sensor_bundle.nvme_temp_c, sensor_bundle.nand_temp_c);
        let network = self.network.sample();
        let battery = battery::sample_battery();
        let bluetooth = self.bluetooth.sample();
        let clock = self.clock.sample();

        TelemetrySnapshot {
            timestamp_ms,
            system,
            cpu,
            gpu,
            ram,
            disk,
            network,
            battery,
            sensors: sensor_bundle.sensors,
            bluetooth,
            clock,
        }
    }
}

impl Default for CollectorEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub struct CheckItem {
    pub module: &'static str,
    pub status: &'static str, // "PASS" | "WARN" | "FAIL"
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct VerificationReport {
    pub checks: Vec<CheckItem>,
    pub accumulator: HistoryAccumulator,
    pub last_snapshot: TelemetrySnapshot,
}

impl VerificationReport {
    pub fn passed(&self) -> bool {
        !self.checks.iter().any(|c| c.status == "FAIL")
    }
}

/// Runs a live multi-sample hardware & rolling accumulator verification.
pub fn run_live_verification(samples: usize, interval_ms: u64) -> VerificationReport {
    let n = samples.max(3);
    let mut engine = CollectorEngine::new();
    let mut acc = HistoryAccumulator::new(60);

    // Seed baseline counters
    let first = engine.sample();
    let initial_gpu_jobs = first.gpu.total_jobs;
    let mut last = first;

    for _ in 0..n {
        thread::sleep(Duration::from_millis(interval_ms));
        last = engine.sample();
        acc.record(&last);
    }

    let mut checks = Vec::new();

    // 1. System
    checks.push(CheckItem {
        module: "System",
        status: if !last.system.model.is_empty() && last.system.uptime_secs > 0 {
            "PASS"
        } else {
            "FAIL"
        },
        detail: format!(
            "{} | {} | kernel {} | up {}s",
            last.system.chip, last.system.model, last.system.kernel, last.system.uptime_secs
        ),
    });

    // 2. CPU + E/P clusters
    let has_clusters = !last.cpu.clusters.is_empty();
    let cluster_summary: Vec<String> = last
        .cpu
        .clusters
        .iter()
        .map(|c| {
            format!(
                "{}({}c @{:.0}MHz {:.1}%)",
                c.name, c.core_count, c.freq_mhz, c.usage_pct
            )
        })
        .collect();
    checks.push(CheckItem {
        module: "CPU",
        status: if last.cpu.core_count > 0 && has_clusters {
            "PASS"
        } else {
            "FAIL"
        },
        detail: format!(
            "{:.1}% avg {:.1}% | {} | {} procs",
            last.cpu.total_pct,
            acc.cpu.avg(),
            cluster_summary.join(", "),
            last.cpu.top_processes.len()
        ),
    });

    // 3. Apple AGX GPU
    let gpu_status = if last.gpu.available { "PASS" } else { "WARN" };
    let gpu_job_delta = last.gpu.total_jobs.saturating_sub(initial_gpu_jobs);
    checks.push(CheckItem {
        module: "GPU (AGX)",
        status: gpu_status,
        detail: if last.gpu.available {
            format!(
                "{} | {:.1}% | {:.0} MHz P{} | {:.2} W | {:?}°C | +{} jobs | {} clients",
                last.gpu.name,
                last.gpu.usage_pct,
                last.gpu.freq_mhz,
                last.gpu.pstate,
                last.gpu.power_w,
                last.gpu.temp_c,
                gpu_job_delta,
                last.gpu.top_processes.len()
            )
        } else {
            "agx_stats not present on this host".to_string()
        },
    });

    // 4. RAM + ZRAM + PSI
    checks.push(CheckItem {
        module: "RAM/ZRAM/PSI",
        status: if last.ram.total_bytes > 0 {
            "PASS"
        } else {
            "FAIL"
        },
        detail: format!(
            "{:.1}% ({:.1}/{:.1} GiB) | PSI={} ({:.2}%) | ZRAM={}",
            last.ram.used_pct,
            last.ram.used_bytes as f64 / 1073741824.0,
            last.ram.total_bytes as f64 / 1073741824.0,
            last.ram.pressure.level,
            last.ram.pressure.some_avg10,
            last.ram
                .zram
                .as_ref()
                .map(|z| format!("{:.1}x", z.ratio))
                .unwrap_or_else(|| "none".into())
        ),
    });

    // 5. Disk
    checks.push(CheckItem {
        module: "Disk (NVMe)",
        status: if !last.disk.mounts.is_empty() {
            "PASS"
        } else {
            "FAIL"
        },
        detail: format!(
            "{} mounts | {} dev(s) | NVMe={:?}°C NAND={:?}°C | R {:.0} B/s W {:.0} B/s",
            last.disk.mounts.len(),
            last.disk.devices.len(),
            last.disk.nvme_temp_c,
            last.disk.nand_temp_c,
            last.disk.read_bytes_per_sec,
            last.disk.write_bytes_per_sec
        ),
    });

    // 6. Network
    checks.push(CheckItem {
        module: "Network",
        status: if !last.network.interface.is_empty() {
            "PASS"
        } else {
            "WARN"
        },
        detail: format!(
            "{} ({}) ip={} gw={} ssid='{}' tcp={} udp={}",
            last.network.interface,
            last.network.kind,
            last.network.ipv4,
            last.network.gateway,
            last.network.wifi_ssid,
            last.network.tcp_connections,
            last.network.udp_sockets
        ),
    });

    // 7. Battery / Accumulator (macsmc-battery + coulomb counter + USB-C PD)
    checks.push(CheckItem {
        module: "Battery/Accum",
        status: if last.battery.present { "PASS" } else { "WARN" },
        detail: if last.battery.present {
            format!(
                "{:.0}% ({}) | health {:.1}% ({} cycles) | {:.2}V {:.2}W | {:.1}/{:.1} mAh | coulomb={:?} mAh | ctrl={} ({:?}%) | {} USB-C PD",
                last.battery.capacity_pct,
                last.battery.status,
                last.battery.health_pct,
                last.battery.cycle_count,
                last.battery.voltage_v,
                last.battery.power_w,
                last.battery.charge_now_mah,
                last.battery.charge_full_mah,
                last.battery.charge_counter_mah,
                last.battery.charge_behaviour,
                last.battery.charge_end_threshold,
                last.battery.usb_pd_ports.len()
            )
        } else {
            "No battery present".to_string()
        },
    });

    // 8. Sensors & Fans (macsmc_hwmon)
    checks.push(CheckItem {
        module: "SMC Sensors",
        status: if !last.sensors.temperatures.is_empty() {
            "PASS"
        } else {
            "WARN"
        },
        detail: format!(
            "{} temps (max {:.1}°C {}) | {} power rails (total {:?}W) | {} fans (max {:?} RPM)",
            last.sensors.temperatures.len(),
            last.sensors.hottest_temp_c.unwrap_or(0.0),
            last.sensors.hottest_temp_name,
            last.sensors.powers.len(),
            last.sensors.total_power_w,
            last.sensors.fans.len(),
            last.sensors.max_fan_rpm
        ),
    });

    // 9. Bluetooth
    checks.push(CheckItem {
        module: "Bluetooth",
        status: "PASS",
        detail: format!("{} connected device(s)", last.bluetooth.devices.len()),
    });

    // 10. Multi-Timezone Clock
    checks.push(CheckItem {
        module: "World Clock",
        status: if !last.clock.zones.is_empty() {
            "PASS"
        } else {
            "FAIL"
        },
        detail: format!(
            "{} {} ({}) W{} | {} world zones",
            last.clock.local_time,
            last.clock.local_date,
            last.clock.local_zone,
            last.clock.iso_week,
            last.clock.zones.len()
        ),
    });

    // 11. Rolling History Accumulator
    checks.push(CheckItem {
        module: "Accumulator",
        status: if acc.samples == n as u64 && acc.cpu.len() == n {
            "PASS"
        } else {
            "FAIL"
        },
        detail: format!(
            "{} samples buffered | CPU avg={:.1}% | Power avg={:.2}W | Temp avg={:.1}°C",
            acc.samples,
            acc.cpu.avg(),
            acc.system_power.avg(),
            acc.hottest_temp.avg()
        ),
    });

    VerificationReport {
        checks,
        accumulator: acc,
        last_snapshot: last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collector_produces_full_snapshot_and_accumulates() {
        let report = run_live_verification(3, 50);
        assert!(report.passed());
        assert_eq!(report.accumulator.samples, 3);
        let json = serde_json::to_string(&report.last_snapshot).expect("serialize");
        assert!(json.contains("\"clock\""));
        assert!(json.contains("\"battery\""));
        assert!(json.contains("\"sensors\""));
    }
}
