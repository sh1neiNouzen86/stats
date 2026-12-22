use gpui::{AnyElement, FontWeight, div, prelude::*, px};
use stats_core::accumulator::HistoryAccumulator;
use stats_core::schema::TelemetrySnapshot;
use stats_core::theme::OmarchyTheme;

use crate::charts::{card, gpui_rgb, gpui_rgba, kv_row, metric_bar, sparkline, stat_tile};
use crate::format as fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleTab {
    Overview = 0,
    Cpu = 1,
    Gpu = 2,
    Ram = 3,
    Disk = 4,
    Network = 5,
    Battery = 6,
    Sensors = 7,
    Bluetooth = 8,
    Clock = 9,
}

impl ModuleTab {
    pub const ALL: [ModuleTab; 10] = [
        ModuleTab::Overview,
        ModuleTab::Cpu,
        ModuleTab::Gpu,
        ModuleTab::Ram,
        ModuleTab::Disk,
        ModuleTab::Network,
        ModuleTab::Battery,
        ModuleTab::Sensors,
        ModuleTab::Bluetooth,
        ModuleTab::Clock,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU (AGX)",
            Self::Ram => "Memory",
            Self::Disk => "Disk",
            Self::Network => "Network",
            Self::Battery => "Battery",
            Self::Sensors => "Sensors",
            Self::Bluetooth => "Bluetooth",
            Self::Clock => "Clock",
        }
    }

    pub fn key_hint(self) -> &'static str {
        match self {
            Self::Overview => "0",
            Self::Cpu => "1",
            Self::Gpu => "2",
            Self::Ram => "3",
            Self::Disk => "4",
            Self::Network => "5",
            Self::Battery => "6",
            Self::Sensors => "7",
            Self::Bluetooth => "8",
            Self::Clock => "9",
        }
    }

    pub fn next(self) -> Self {
        let idx = (self as usize + 1) % Self::ALL.len();
        Self::ALL[idx]
    }

    pub fn prev(self) -> Self {
        let idx = (self as usize + Self::ALL.len() - 1) % Self::ALL.len();
        Self::ALL[idx]
    }
}

pub fn render_overview(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
    fahrenheit: bool,
) -> AnyElement {
    let sys_power = snap
        .sensors
        .total_power_w
        .unwrap_or_else(|| snap.battery.power_w.abs());

    // Row 1: CPU, GPU, RAM
    let cpu_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            "CPU",
            format!("{:.1}%", snap.cpu.total_pct),
            if snap.cpu.total_pct >= 85.0 {
                theme.red
            } else {
                theme.accent
            },
        ))
        .child(sparkline(
            theme,
            acc.cpu.values(),
            None,
            Some(100.0),
            theme.accent,
            theme.cyan,
            54.0,
        ))
        .child(kv_row(
            theme,
            "Clusters",
            snap.cpu
                .clusters
                .iter()
                .map(|c| format!("{} {:.0}%", c.kind, c.usage_pct))
                .collect::<Vec<_>>()
                .join(" · "),
            false,
        ))
        .child(kv_row(
            theme,
            "Load",
            format!(
                "{:.2} / {:.2} / {:.2}",
                snap.cpu.load_1, snap.cpu.load_5, snap.cpu.load_15
            ),
            false,
        ));

    let gpu_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            &snap.gpu.name,
            if snap.gpu.available {
                format!("{:.1}%", snap.gpu.usage_pct)
            } else {
                "N/A".to_string()
            },
            if snap.gpu.usage_pct >= 85.0 {
                theme.red
            } else {
                theme.blue
            },
        ))
        .child(sparkline(
            theme,
            acc.gpu.values(),
            None,
            Some(100.0),
            theme.blue,
            theme.cyan,
            54.0,
        ))
        .child(kv_row(
            theme,
            "Clock / Power",
            format!(
                "{} · {:.2} W",
                fmt::freq(snap.gpu.freq_mhz),
                snap.gpu.power_w
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "Die / VRAM",
            format!(
                "{} · {}",
                fmt::temp(snap.gpu.temp_c, fahrenheit),
                fmt::bytes(snap.gpu.mem_resident_bytes + snap.gpu.mem_kernel_bytes)
            ),
            false,
        ));

    let ram_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            "Unified Memory",
            format!("{:.1}%", snap.ram.used_pct),
            if snap.ram.used_pct >= 85.0 {
                theme.red
            } else {
                theme.green
            },
        ))
        .child(sparkline(
            theme,
            acc.ram.values(),
            None,
            Some(100.0),
            theme.green,
            theme.yellow,
            54.0,
        ))
        .child(kv_row(
            theme,
            "Used / Total",
            format!(
                "{} / {}",
                fmt::bytes(snap.ram.used_bytes),
                fmt::bytes(snap.ram.total_bytes)
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "PSI / ZRAM",
            format!(
                "{} · {}",
                snap.ram.pressure.level.to_uppercase(),
                snap.ram
                    .zram
                    .as_ref()
                    .map(|z| format!("{:.1}x", z.ratio))
                    .unwrap_or_else(|| "off".to_string())
            ),
            false,
        ));

    // Row 2: Power/Sensors, Battery, Network
    let power_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            "SMC Power & Thermal",
            format!("{:.1} W", sys_power),
            theme.yellow,
        ))
        .child(sparkline(
            theme,
            acc.system_power.values(),
            None,
            None,
            theme.yellow,
            theme.red,
            54.0,
        ))
        .child(kv_row(
            theme,
            "Hottest",
            format!(
                "{} ({})",
                fmt::temp(snap.sensors.hottest_temp_c, fahrenheit),
                snap.sensors.hottest_temp_name
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "Fan",
            snap.sensors
                .max_fan_rpm
                .map(|r| format!("{r} RPM"))
                .unwrap_or_else(|| "Fanless".to_string()),
            false,
        ));

    let bat_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            "Battery & Accumulator",
            if snap.battery.present {
                format!("{:.0}%", snap.battery.capacity_pct)
            } else {
                "AC".to_string()
            },
            if snap.battery.capacity_pct <= 15.0 && !snap.battery.ac_online {
                theme.red
            } else {
                theme.green
            },
        ))
        .child(metric_bar(
            theme,
            snap.battery.capacity_pct,
            if snap.battery.capacity_pct <= 15.0 && !snap.battery.ac_online {
                theme.red
            } else {
                theme.green
            },
            10.0,
        ))
        .child(kv_row(
            theme,
            "Status",
            format!(
                "{} · {:.2} W",
                snap.battery.status,
                if snap.battery.ac_online {
                    snap.battery.ac_power_w
                } else {
                    snap.battery.power_w
                }
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "Health / Cycles",
            format!(
                "{:.1}% · {} cycles",
                snap.battery.health_pct, snap.battery.cycle_count
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "SMC Limit",
            format!(
                "{} ({}%)",
                snap.battery.charge_behaviour,
                snap.battery.charge_end_threshold.unwrap_or(100)
            ),
            false,
        ));

    let net_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            if snap.network.interface.is_empty() {
                "Network"
            } else {
                &snap.network.interface
            },
            format!("↓ {}", fmt::speed(snap.network.rx_bytes_per_sec)),
            theme.cyan,
        ))
        .child(sparkline(
            theme,
            acc.net_rx.values(),
            Some(acc.net_tx.values()),
            None,
            theme.cyan,
            theme.magenta,
            54.0,
        ))
        .child(kv_row(
            theme,
            "Upload",
            fmt::speed(snap.network.tx_bytes_per_sec),
            false,
        ))
        .child(kv_row(
            theme,
            "Wi-Fi / IP",
            if !snap.network.wifi_ssid.is_empty() {
                format!("{} · {}", snap.network.wifi_ssid, snap.network.ipv4)
            } else {
                snap.network.ipv4.clone()
            },
            false,
        ));

    // Row 3: Disk + World Clock
    let root_mount = snap.disk.mounts.first();
    let disk_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            "Apple NVMe Storage",
            root_mount
                .map(|m| format!("{:.1}% used", m.used_pct))
                .unwrap_or_else(|| "—".to_string()),
            theme.magenta,
        ))
        .child(sparkline(
            theme,
            acc.disk_read.values(),
            Some(acc.disk_write.values()),
            None,
            theme.magenta,
            theme.accent,
            46.0,
        ))
        .child(kv_row(
            theme,
            "Throughput",
            format!(
                "R {} · W {}",
                fmt::speed(snap.disk.read_bytes_per_sec),
                fmt::speed(snap.disk.write_bytes_per_sec)
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "NVMe / NAND",
            format!(
                "{} / {}",
                fmt::temp(snap.disk.nvme_temp_c, fahrenheit),
                fmt::temp(snap.disk.nand_temp_c, fahrenheit)
            ),
            false,
        ));

    let clock_card = card(theme)
        .flex_1()
        .child(card_header(
            theme,
            "World Clock",
            snap.clock.local_time.clone(),
            theme.accent,
        ))
        .child(kv_row(
            theme,
            &snap.clock.local_zone,
            format!("{} · W{}", snap.clock.local_date, snap.clock.iso_week),
            false,
        ))
        .children(snap.clock.zones.iter().take(4).map(|z| {
            kv_row(
                theme,
                format!("{} ({})", z.name, z.offset),
                z.time.clone(),
                false,
            )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(cpu_card)
                .child(gpu_card)
                .child(ram_card),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(power_card)
                .child(bat_card)
                .child(net_card),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(disk_card)
                .child(clock_card),
        )
        .into_any_element()
}

pub fn render_cpu(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
) -> AnyElement {
    let tiles = div()
        .flex()
        .flex_row()
        .gap_2()
        .w_full()
        .child(stat_tile(
            theme,
            "Total",
            format!("{:.1}%", snap.cpu.total_pct),
            theme.accent,
        ))
        .child(stat_tile(
            theme,
            "User",
            format!("{:.1}%", snap.cpu.user_pct),
            theme.green,
        ))
        .child(stat_tile(
            theme,
            "System",
            format!("{:.1}%", snap.cpu.system_pct),
            theme.red,
        ))
        .child(stat_tile(
            theme,
            "I/O Wait",
            format!("{:.1}%", snap.cpu.iowait_pct),
            theme.yellow,
        ))
        .child(stat_tile(
            theme,
            "Avg / Peak",
            format!("{:.1}% / {:.1}%", acc.cpu.avg(), acc.cpu.max().max(0.0)),
            theme.cyan,
        ));

    let clusters_row =
        div()
            .flex()
            .flex_row()
            .gap_3()
            .w_full()
            .children(snap.cpu.clusters.iter().map(|c| {
                let color = if c.kind == "P" {
                    theme.accent
                } else {
                    theme.cyan
                };
                card(theme)
                    .flex_1()
                    .child(card_header(
                        theme,
                        &format!("{} ({} cores)", c.name, c.core_count),
                        format!("{:.1}%", c.usage_pct),
                        color,
                    ))
                    .child(metric_bar(theme, c.usage_pct, color, 8.0))
                    .child(kv_row(
                        theme,
                        "Frequency",
                        format!(
                            "{} ({} – {})",
                            fmt::freq(c.freq_mhz),
                            fmt::freq(c.min_mhz),
                            fmt::freq(c.max_mhz)
                        ),
                        false,
                    ))
                    .child(kv_row(theme, "Governor", &c.governor, false))
            }));

    let cores_card = card(theme)
        .w_full()
        .child(section_title(theme, "Per-Core Utilization & Frequency"))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .w_full()
                .children(snap.cpu.cores.iter().map(|core| {
                    let color = if core.kind == "P" {
                        theme.accent
                    } else {
                        theme.cyan
                    };
                    let h_ratio = (core.usage_pct.clamp(0.0, 100.0) / 100.0) as f32;
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(format!("{:.0}%", core.usage_pct)),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(64.0))
                                .rounded(px(4.0))
                                .bg(gpui_rgba(theme.foreground, 0.10))
                                .flex()
                                .flex_col()
                                .justify_end()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .w_full()
                                        .h(gpui::relative(h_ratio.max(0.04)))
                                        .bg(gpui_rgb(color)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(theme.foreground))
                                .child(format!("{}{}", core.kind, core.id)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(format!("{:.0}M", core.freq_mhz)),
                        )
                })),
        );

    let procs_card = card(theme)
        .w_full()
        .child(section_title(theme, "Top CPU Processes"))
        .children(snap.cpu.top_processes.iter().map(|p| {
            kv_row(
                theme,
                format!("{} (PID {})", p.name, p.pid),
                format!("{:.1}% · {}", p.cpu_pct, fmt::bytes(p.mem_bytes)),
                p.cpu_pct >= 25.0,
            )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(sparkline(
            theme,
            acc.cpu.values(),
            None,
            Some(100.0),
            theme.accent,
            theme.cyan,
            90.0,
        ))
        .child(clusters_row)
        .child(cores_card)
        .child(procs_card)
        .into_any_element()
}

pub fn render_gpu(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
    fahrenheit: bool,
) -> AnyElement {
    let tiles = div()
        .flex()
        .flex_row()
        .gap_2()
        .w_full()
        .child(stat_tile(
            theme,
            "Utilization",
            format!("{:.1}%", snap.gpu.usage_pct),
            theme.blue,
        ))
        .child(stat_tile(
            theme,
            "Frequency",
            fmt::freq(snap.gpu.freq_mhz),
            theme.cyan,
        ))
        .child(stat_tile(
            theme,
            "Power",
            format!("{:.2} W", snap.gpu.power_w),
            theme.yellow,
        ))
        .child(stat_tile(
            theme,
            "Die Temp",
            fmt::temp(snap.gpu.temp_c, fahrenheit),
            theme.red,
        ))
        .child(stat_tile(
            theme,
            "P-State / Jobs",
            format!("P{} · {:.0}/s", snap.gpu.pstate, snap.gpu.jobs_per_sec),
            theme.foreground,
        ));

    let vram_used = snap.gpu.mem_resident_bytes + snap.gpu.mem_kernel_bytes;
    let vram_card = card(theme)
        .w_full()
        .child(card_header(
            theme,
            "Unified Apple AGX GPU Memory",
            format!(
                "{} / {} ({:.1}%)",
                fmt::bytes(vram_used),
                fmt::bytes(snap.gpu.mem_limit_bytes),
                snap.gpu.mem_used_pct
            ),
            theme.blue,
        ))
        .child(metric_bar(theme, snap.gpu.mem_used_pct, theme.blue, 10.0))
        .child(kv_row(
            theme,
            "User Resident",
            fmt::bytes(snap.gpu.mem_resident_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "User Committed",
            fmt::bytes(snap.gpu.mem_committed_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "Kernel Resident",
            fmt::bytes(snap.gpu.mem_kernel_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "Per-Client Limit",
            fmt::bytes(snap.gpu.mem_client_limit_bytes),
            false,
        ));

    let clients_card = card(theme)
        .w_full()
        .child(section_title(theme, "Top GPU Clients (DRM fdinfo)"))
        .children(snap.gpu.top_processes.iter().map(|p| {
            kv_row(
                theme,
                format!("{} (PID {})", p.name, p.pid),
                format!(
                    "{} · {:.1}% active",
                    fmt::bytes(p.resident_bytes),
                    p.active_pct
                ),
                true,
            )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(sparkline(
            theme,
            acc.gpu.values(),
            None,
            Some(100.0),
            theme.blue,
            theme.cyan,
            90.0,
        ))
        .child(vram_card)
        .child(clients_card)
        .into_any_element()
}

pub fn render_ram(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
) -> AnyElement {
    let psi_color = match snap.ram.pressure.level.as_str() {
        "critical" => theme.red,
        "warn" => theme.yellow,
        _ => theme.green,
    };

    let tiles = div()
        .flex()
        .flex_row()
        .gap_2()
        .w_full()
        .child(stat_tile(
            theme,
            "Used",
            format!(
                "{} ({:.1}%)",
                fmt::bytes(snap.ram.used_bytes),
                snap.ram.used_pct
            ),
            theme.green,
        ))
        .child(stat_tile(
            theme,
            "Available",
            fmt::bytes(snap.ram.available_bytes),
            theme.cyan,
        ))
        .child(stat_tile(
            theme,
            "Cached",
            fmt::bytes(snap.ram.cached_bytes),
            theme.blue,
        ))
        .child(stat_tile(
            theme,
            "Swap",
            format!(
                "{} / {}",
                fmt::bytes(snap.ram.swap_used_bytes),
                fmt::bytes(snap.ram.swap_total_bytes)
            ),
            theme.magenta,
        ))
        .child(stat_tile(
            theme,
            "PSI Pressure",
            format!(
                "{} ({:.2}%)",
                snap.ram.pressure.level.to_uppercase(),
                snap.ram.pressure.some_avg10
            ),
            psi_color,
        ));

    let details_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Memory Breakdown"))
        .child(metric_bar(theme, snap.ram.used_pct, theme.green, 10.0))
        .child(kv_row(
            theme,
            "Total Unified RAM",
            fmt::bytes(snap.ram.total_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "Active",
            fmt::bytes(snap.ram.active_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "Inactive",
            fmt::bytes(snap.ram.inactive_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "Buffers",
            fmt::bytes(snap.ram.buffers_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "Unevictable / Wired",
            fmt::bytes(snap.ram.unevictable_bytes),
            false,
        ));

    let zram_card = card(theme)
        .flex_1()
        .child(section_title(theme, "ZRAM & PSI Pressure"))
        .child(kv_row(
            theme,
            "PSI Some (10s / 60s)",
            format!(
                "{:.2}% / {:.2}%",
                snap.ram.pressure.some_avg10, snap.ram.pressure.some_avg60
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "PSI Full (10s / 60s)",
            format!(
                "{:.2}% / {:.2}%",
                snap.ram.pressure.full_avg10, snap.ram.pressure.full_avg60
            ),
            false,
        ))
        .child(if let Some(ref z) = snap.ram.zram {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(kv_row(
                    theme,
                    "ZRAM Original",
                    fmt::bytes(z.orig_data_bytes),
                    false,
                ))
                .child(kv_row(
                    theme,
                    "ZRAM Compressed",
                    fmt::bytes(z.compr_data_bytes),
                    false,
                ))
                .child(kv_row(
                    theme,
                    "Compression Ratio",
                    format!("{:.2}x", z.ratio),
                    true,
                ))
        } else {
            div()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child("ZRAM inactive")
        });

    let procs_card = card(theme)
        .w_full()
        .child(section_title(theme, "Top Memory Processes"))
        .children(snap.ram.top_processes.iter().map(|p| {
            kv_row(
                theme,
                format!("{} (PID {})", p.name, p.pid),
                fmt::bytes(p.mem_bytes),
                true,
            )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(sparkline(
            theme,
            acc.ram.values(),
            None,
            Some(100.0),
            theme.green,
            theme.yellow,
            90.0,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(details_card)
                .child(zram_card),
        )
        .child(procs_card)
        .into_any_element()
}

pub fn render_disk(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
    fahrenheit: bool,
) -> AnyElement {
    let tiles = div()
        .flex()
        .flex_row()
        .gap_2()
        .w_full()
        .child(stat_tile(
            theme,
            "Read",
            fmt::speed(snap.disk.read_bytes_per_sec),
            theme.magenta,
        ))
        .child(stat_tile(
            theme,
            "Write",
            fmt::speed(snap.disk.write_bytes_per_sec),
            theme.accent,
        ))
        .child(stat_tile(
            theme,
            "IOPS",
            format!(
                "R {:.0} · W {:.0}",
                snap.disk.read_iops, snap.disk.write_iops
            ),
            theme.cyan,
        ))
        .child(stat_tile(
            theme,
            "NVMe Temp",
            fmt::temp(snap.disk.nvme_temp_c, fahrenheit),
            theme.yellow,
        ))
        .child(stat_tile(
            theme,
            "NAND Flash Temp",
            fmt::temp(snap.disk.nand_temp_c, fahrenheit),
            theme.yellow,
        ));

    let mounts_card = card(theme)
        .w_full()
        .child(section_title(theme, "Mounted Volumes"))
        .children(snap.disk.mounts.iter().map(|m| {
            let color = if m.used_pct >= 90.0 {
                theme.red
            } else {
                theme.magenta
            };
            div()
                .flex()
                .flex_col()
                .gap_1()
                .py_1()
                .child(kv_row(
                    theme,
                    format!("{} ({}) · {}", m.mount_point, m.fs_type, m.device),
                    format!(
                        "{} / {} ({:.1}%)",
                        fmt::bytes(m.used_bytes),
                        fmt::bytes(m.total_bytes),
                        m.used_pct
                    ),
                    false,
                ))
                .child(metric_bar(theme, m.used_pct, color, 6.0))
        }));

    let hw_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Physical Storage Devices"))
        .children(snap.disk.devices.iter().map(|d| {
            kv_row(
                theme,
                format!("{} — {}", d.name, d.model),
                fmt::bytes(d.size_bytes),
                false,
            )
        }))
        .child(kv_row(
            theme,
            "Total Read Since Boot",
            fmt::bytes(snap.disk.total_read_bytes),
            false,
        ))
        .child(kv_row(
            theme,
            "Total Written Since Boot",
            fmt::bytes(snap.disk.total_written_bytes),
            false,
        ));

    let io_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Active Disk I/O Processes"))
        .child(if snap.disk.top_io_processes.is_empty() {
            div()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child("No active disk I/O bursts")
        } else {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .children(snap.disk.top_io_processes.iter().map(|p| {
                    kv_row(
                        theme,
                        format!("{} ({})", p.name, p.pid),
                        format!(
                            "R {} · W {}",
                            fmt::speed(p.read_bytes_per_sec),
                            fmt::speed(p.write_bytes_per_sec)
                        ),
                        true,
                    )
                }))
        });

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(sparkline(
            theme,
            acc.disk_read.values(),
            Some(acc.disk_write.values()),
            None,
            theme.magenta,
            theme.accent,
            90.0,
        ))
        .child(mounts_card)
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(hw_card)
                .child(io_card),
        )
        .into_any_element()
}

pub fn render_network(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
) -> AnyElement {
    let tiles = div()
        .flex()
        .flex_row()
        .gap_2()
        .w_full()
        .child(stat_tile(
            theme,
            "Download",
            fmt::speed(snap.network.rx_bytes_per_sec),
            theme.cyan,
        ))
        .child(stat_tile(
            theme,
            "Upload",
            fmt::speed(snap.network.tx_bytes_per_sec),
            theme.magenta,
        ))
        .child(stat_tile(
            theme,
            "Session RX",
            fmt::bytes(snap.network.rx_total_bytes),
            theme.foreground,
        ))
        .child(stat_tile(
            theme,
            "Session TX",
            fmt::bytes(snap.network.tx_total_bytes),
            theme.foreground,
        ))
        .child(stat_tile(
            theme,
            "Sockets",
            format!(
                "TCP {} · UDP {}",
                snap.network.tcp_connections, snap.network.udp_sockets
            ),
            theme.accent,
        ));

    let link_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Active Interface & Wi-Fi PHY"))
        .child(kv_row(
            theme,
            "Interface",
            format!("{} ({})", snap.network.interface, snap.network.kind),
            true,
        ))
        .child(kv_row(
            theme,
            "IPv4 / Gateway",
            format!("{} / {}", snap.network.ipv4, snap.network.gateway),
            false,
        ))
        .child(kv_row(
            theme,
            "IPv6",
            if snap.network.ipv6.is_empty() {
                "—"
            } else {
                &snap.network.ipv6
            },
            false,
        ))
        .child(kv_row(
            theme,
            "SSID",
            if snap.network.wifi_ssid.is_empty() {
                "—"
            } else {
                &snap.network.wifi_ssid
            },
            false,
        ))
        .child(kv_row(
            theme,
            "Signal / Channel",
            format!(
                "{} dBm ({}%) · {} MHz",
                snap.network
                    .wifi_signal_dbm
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "—".into()),
                snap.network
                    .wifi_link_quality
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "—".into()),
                snap.network
                    .wifi_freq_mhz
                    .map(|v| format!("{v:.0}"))
                    .unwrap_or_else(|| "—".into())
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "PHY Bitrate",
            format!(
                "RX {:.0} Mbps · TX {:.0} Mbps",
                snap.network.wifi_rx_mbps.unwrap_or(0.0),
                snap.network.wifi_tx_mbps.unwrap_or(0.0)
            ),
            false,
        ));

    let ifaces_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Network Interfaces"))
        .children(snap.network.interfaces.iter().map(|i| {
            kv_row(
                theme,
                format!(
                    "{} ({}) · {}",
                    i.name,
                    i.kind,
                    if i.up { "UP" } else { "DOWN" }
                ),
                format!(
                    "{} · ↓{} ↑{}",
                    i.ipv4,
                    fmt::speed(i.rx_bytes_per_sec),
                    fmt::speed(i.tx_bytes_per_sec)
                ),
                i.up,
            )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(sparkline(
            theme,
            acc.net_rx.values(),
            Some(acc.net_tx.values()),
            None,
            theme.cyan,
            theme.magenta,
            90.0,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(link_card)
                .child(ifaces_card),
        )
        .into_any_element()
}

pub fn render_battery(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
    fahrenheit: bool,
) -> AnyElement {
    let b = &snap.battery;
    let bat_color = if b.capacity_pct <= 15.0 && !b.ac_online {
        theme.red
    } else {
        theme.green
    };

    let tiles = div()
        .flex()
        .flex_row()
        .gap_2()
        .w_full()
        .child(stat_tile(
            theme,
            "Charge",
            format!("{:.0}% ({})", b.capacity_pct, b.status),
            bat_color,
        ))
        .child(stat_tile(
            theme,
            "Health",
            format!("{:.1}% · {}", b.health_pct, b.health_status),
            theme.accent,
        ))
        .child(stat_tile(
            theme,
            "Cycles",
            format!("{}", b.cycle_count),
            theme.cyan,
        ))
        .child(stat_tile(
            theme,
            "Power",
            format!("{:.2} W", b.power_w),
            theme.yellow,
        ))
        .child(stat_tile(
            theme,
            "Remaining",
            if b.time_to_empty_mins.is_some() {
                fmt::minutes(b.time_to_empty_mins)
            } else {
                fmt::minutes(b.time_to_full_mins)
            },
            theme.foreground,
        ));

    let accum_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Battery & Coulomb Accumulator"))
        .child(metric_bar(theme, b.capacity_pct, bat_color, 10.0))
        .child(kv_row(
            theme,
            "Energy",
            format!(
                "{:.2} / {:.2} Wh (design {:.2} Wh)",
                b.energy_now_wh, b.energy_full_wh, b.energy_design_wh
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "Capacity (mAh)",
            format!(
                "{:.0} / {:.0} mAh (design {:.0} mAh)",
                b.charge_now_mah, b.charge_full_mah, b.charge_design_mah
            ),
            false,
        ))
        .child(kv_row(
            theme,
            "SMC Coulomb Counter",
            b.charge_counter_mah
                .map(|c| format!("{c:.1} mAh"))
                .unwrap_or_else(|| "—".to_string()),
            true,
        ))
        .child(kv_row(
            theme,
            "Voltage / Current",
            format!("{:.2} V · {:.2} A", b.voltage_v, b.current_a),
            false,
        ))
        .child(kv_row(
            theme,
            "Battery Temp",
            fmt::temp(b.temp_c, fahrenheit),
            false,
        ));

    let smc_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Apple SMC Power & USB-C PD"))
        .child(kv_row(
            theme,
            "AC Adapter",
            if b.ac_online {
                format!(
                    "Online · {:.2} W (limit {:.0} W)",
                    b.ac_power_w, b.ac_limit_w
                )
            } else {
                "Unplugged".to_string()
            },
            b.ac_online,
        ))
        .child(kv_row(
            theme,
            "Charge Behaviour",
            &b.charge_behaviour,
            false,
        ))
        .child(kv_row(
            theme,
            "Charge Threshold",
            format!(
                "{}% – {}%",
                b.charge_start_threshold.unwrap_or(100),
                b.charge_end_threshold.unwrap_or(100)
            ),
            false,
        ))
        .children(b.usb_pd_ports.iter().map(|p| {
            kv_row(
                theme,
                &p.name,
                if p.online {
                    format!("Active ({})", p.usb_type)
                } else {
                    "Idle".to_string()
                },
                p.online,
            )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(sparkline(
            theme,
            acc.system_power.values(),
            Some(acc.gpu_power.values()),
            None,
            theme.yellow,
            theme.blue,
            84.0,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(accum_card)
                .child(smc_card),
        )
        .into_any_element()
}

pub fn render_sensors(
    snap: &TelemetrySnapshot,
    acc: &HistoryAccumulator,
    theme: &OmarchyTheme,
    fahrenheit: bool,
) -> AnyElement {
    let s = &snap.sensors;

    let fans_card = card(theme)
        .w_full()
        .child(section_title(theme, "Apple SMC Fans"))
        .child(if s.fans.is_empty() {
            div()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child("No fans detected (fanless MacBook Air)")
        } else {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(s.fans.iter().map(|f| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(kv_row(
                            theme,
                            format!(
                                "{} (min {} / target {} / max {})",
                                f.name,
                                f.min_rpm,
                                f.target_rpm.unwrap_or(0),
                                f.max_rpm
                            ),
                            format!("{} RPM ({:.0}%)", f.rpm, f.pct),
                            true,
                        ))
                        .child(metric_bar(theme, f.pct, theme.cyan, 8.0))
                }))
        });

    let temps_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Temperatures"))
        .children(s.temperatures.iter().map(|t| {
            kv_row(
                theme,
                format!("{} [{}]", t.name, t.source),
                fmt::temp_val(t.value, fahrenheit),
                t.value >= 75.0,
            )
        }));

    let rails_card = card(theme)
        .flex_1()
        .child(section_title(theme, "Power Rails, Voltages & Currents"))
        .children(s.powers.iter().map(|p| {
            kv_row(
                theme,
                format!("{} [{}]", p.name, p.source),
                format!("{:.2} {}", p.value, p.unit),
                true,
            )
        }))
        .children(
            s.voltages
                .iter()
                .map(|v| kv_row(theme, &v.name, format!("{:.2} {}", v.value, v.unit), false)),
        )
        .children(
            s.currents
                .iter()
                .map(|c| kv_row(theme, &c.name, format!("{:.2} {}", c.value, c.unit), false)),
        );

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(sparkline(
            theme,
            acc.system_power.values(),
            Some(acc.hottest_temp.values()),
            None,
            theme.yellow,
            theme.red,
            84.0,
        ))
        .child(fans_card)
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .w_full()
                .child(temps_card)
                .child(rails_card),
        )
        .into_any_element()
}

pub fn render_bluetooth(snap: &TelemetrySnapshot, theme: &OmarchyTheme) -> AnyElement {
    card(theme)
        .w_full()
        .child(section_title(
            theme,
            "Connected Bluetooth & HID Peripherals",
        ))
        .child(if snap.bluetooth.devices.is_empty() {
            div()
                .py_4()
                .text_sm()
                .text_color(gpui_rgb(theme.muted))
                .child("No connected Bluetooth devices detected.")
        } else {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(snap.bluetooth.devices.iter().map(|d| {
                    let cap = d.battery_pct.unwrap_or(0) as f64;
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded(px(6.0))
                        .bg(gpui_rgb(theme.surface_elevated))
                        .child(kv_row(
                            theme,
                            format!("{} ({}) {}", d.name, d.kind, d.address),
                            d.battery_pct
                                .map(|b| format!("{b}%"))
                                .unwrap_or_else(|| "Connected".to_string()),
                            true,
                        ))
                        .when(d.battery_pct.is_some(), |el| {
                            el.child(metric_bar(theme, cap, theme.green, 6.0))
                        })
                }))
        })
        .into_any_element()
}

pub fn render_clock(snap: &TelemetrySnapshot, theme: &OmarchyTheme) -> AnyElement {
    let local_card = card(theme).w_full().child(
        div()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_rgb(theme.accent))
                            .child(snap.clock.local_time.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(gpui_rgb(theme.foreground))
                            .child(format!(
                                "{} · ISO Week {}",
                                snap.clock.local_date, snap.clock.iso_week
                            )),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(gpui_rgb(theme.muted))
                    .child(snap.clock.local_zone.clone()),
            ),
    );

    let zones_card = card(theme)
        .w_full()
        .child(section_title(theme, "World Timezones"))
        .children(snap.clock.zones.iter().map(|z| {
            let delta = if z.day_delta > 0 {
                " +1d"
            } else if z.day_delta < 0 {
                " -1d"
            } else {
                ""
            };
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .p_2p5()
                .rounded(px(6.0))
                .bg(gpui_rgb(theme.surface_elevated))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(theme.foreground))
                                .child(z.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(format!("{} · {} · {}", z.zone, z.offset, z.date)),
                        ),
                )
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_rgb(theme.accent))
                        .child(format!("{}{}", z.time, delta)),
                )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(local_card)
        .child(zones_card)
        .into_any_element()
}

fn card_header(
    theme: &OmarchyTheme,
    title: &str,
    value: String,
    value_color: stats_core::theme::RgbColor,
) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui_rgb(theme.muted))
                .child(title.to_string()),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(gpui_rgb(value_color))
                .child(value),
        )
}

fn section_title(theme: &OmarchyTheme, title: &str) -> gpui::Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui_rgb(theme.muted))
        .pb_1()
        .child(title.to_string())
}
