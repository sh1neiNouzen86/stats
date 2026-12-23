use std::rc::Rc;

use gpui::{AnyElement, FontWeight, SharedString, div, prelude::*, px};
use stats_core::accumulator::{HistoryAccumulator, HistoryMetric, HistoryRange, PersistentHistory};
use stats_core::config::{AppConfig, ConnectivityMode};
use stats_core::schema::{SensorReading, TelemetrySnapshot};
use stats_core::theme::OmarchyTheme;

use crate::charts::{
    ChartSeries, KpiItem, LayoutTier, MONO_FONT, card, gpui_rgb, gpui_rgba, hairline_border,
    kpi_strip, kv_row, metric_bar, mini_sparkline, rich_chart, section_title,
};
use crate::format::{self as fmt, ChartUnit};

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

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Overview => "OV",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Ram => "RAM",
            Self::Disk => "DSK",
            Self::Network => "NET",
            Self::Battery => "BAT",
            Self::Sensors => "SEN",
            Self::Bluetooth => "BT",
            Self::Clock => "CLK",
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

pub type UiCallback<T> = Rc<dyn Fn(T, &mut gpui::Window, &mut gpui::App)>;
pub type UiAction = Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcSortCol {
    Name,
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSort {
    pub col: ProcSortCol,
    pub desc: bool,
}

impl TableSort {
    pub const fn new(col: ProcSortCol, desc: bool) -> Self {
        Self { col, desc }
    }

    pub fn toggle(&mut self, col: ProcSortCol) {
        if self.col == col {
            self.desc = !self.desc;
        } else {
            self.col = col;
            self.desc = col != ProcSortCol::Name;
        }
    }

    pub fn arrow(self, col: ProcSortCol) -> &'static str {
        if self.col == col {
            if self.desc { " ▼" } else { " ▲" }
        } else {
            ""
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensorCategory {
    All,
    Temps,
    Power,
    Fans,
    Electrical,
}

impl SensorCategory {
    pub const ALL: [SensorCategory; 5] = [
        SensorCategory::All,
        SensorCategory::Temps,
        SensorCategory::Power,
        SensorCategory::Fans,
        SensorCategory::Electrical,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Temps => "Temps",
            Self::Power => "Power",
            Self::Fans => "Fans",
            Self::Electrical => "Electrical",
        }
    }
}

pub fn sensor_key(kind: &str, reading: &SensorReading) -> String {
    format!("{kind}:{}@{}", reading.name, reading.source)
}

pub struct ViewCallbacks {
    pub on_select_tab: UiCallback<ModuleTab>,
    pub on_select_range: UiCallback<HistoryRange>,
    pub on_hover_chart: UiCallback<Option<f32>>,
    pub on_sort_cpu: UiCallback<ProcSortCol>,
    pub on_sort_gpu: UiCallback<ProcSortCol>,
    pub on_sort_ram: UiCallback<ProcSortCol>,
    pub on_sort_disk: UiCallback<ProcSortCol>,
    pub on_sensor_category: UiCallback<SensorCategory>,
    pub on_toggle_pin: UiCallback<String>,
    pub on_focus_search: UiCallback<bool>,
    pub on_clear_search: UiAction,
    pub on_toggle_connectivity: UiAction,
    pub on_set_connectivity_mode: UiCallback<ConnectivityMode>,
    pub on_check_connectivity_now: UiAction,
}

pub struct ViewContext<'a> {
    pub snap: &'a TelemetrySnapshot,
    pub acc: &'a HistoryAccumulator,
    pub history: &'a PersistentHistory,
    pub config: &'a AppConfig,
    pub theme: &'a OmarchyTheme,
    pub fahrenheit: bool,
    pub tier: LayoutTier,
    pub range: HistoryRange,
    pub hover_t: Option<f32>,
    pub cpu_sort: TableSort,
    pub gpu_sort: TableSort,
    pub ram_sort: TableSort,
    pub disk_sort: TableSort,
    pub sensor_category: SensorCategory,
    pub sensor_query: &'a str,
    pub sensor_search_focused: bool,
    pub cb: ViewCallbacks,
}

fn range_bar(
    theme: &OmarchyTheme,
    active: HistoryRange,
    on_select: UiCallback<HistoryRange>,
) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(div().text_xs().text_color(gpui_rgb(theme.muted)).child(
            if active == HistoryRange::Live {
                "Live stream · hover chart to inspect"
            } else {
                "Persistent history (1-min buckets) · hover chart to inspect"
            },
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_0p5()
                .p(px(2.0))
                .rounded(px(7.0))
                .bg(gpui_rgb(theme.surface))
                .border_1()
                .border_color(hairline_border(theme))
                .children(HistoryRange::ALL.into_iter().map(move |r| {
                    let selected = r == active;
                    let cb = Rc::clone(&on_select);
                    div()
                        .id(SharedString::from(format!("range-{}", r.label())))
                        .px_2p5()
                        .py_0p5()
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .bg(if selected {
                            gpui_rgba(theme.accent, 0.22)
                        } else {
                            gpui_rgba(theme.foreground, 0.0)
                        })
                        .hover(|s| {
                            if !selected {
                                s.bg(gpui_rgba(theme.foreground, 0.07))
                            } else {
                                s
                            }
                        })
                        .on_click(move |_, window, cx| cb(r, window, cx))
                        .font_family(MONO_FONT)
                        .text_xs()
                        .font_weight(if selected {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(gpui_rgb(if selected { theme.accent } else { theme.muted }))
                        .child(r.label())
                })),
        )
}

fn split_pair(tier: LayoutTier, left: AnyElement, right: AnyElement) -> gpui::Div {
    let mut row = div().flex().gap_3().w_full();
    row = match tier {
        LayoutTier::Narrow => row.flex_col(),
        LayoutTier::Medium | LayoutTier::Wide => row.flex_row(),
    };
    row.child(div().flex_1().min_w_0().child(left))
        .child(div().flex_1().min_w_0().child(right))
}

fn clickable_overview_card(
    theme: &OmarchyTheme,
    tab: ModuleTab,
    title: &str,
    hero: String,
    hero_color: stats_core::theme::RgbColor,
    on_select: UiCallback<ModuleTab>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(format!("ov-card-{}", tab as usize)))
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w_0()
        .gap_2()
        .p_3p5()
        .rounded(px(10.0))
        .bg(gpui_rgb(theme.surface))
        .border_1()
        .border_color(hairline_border(theme))
        .cursor_pointer()
        .hover(move |s| {
            s.border_color(gpui_rgba(theme.accent, 0.65))
                .bg(gpui_rgb(theme.surface_elevated))
        })
        .on_click(move |_, window, cx| on_select(tab, window, cx))
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(theme.muted))
                                .truncate()
                                .child(title.to_ascii_uppercase()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap_1p5()
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui_rgb(hero_color))
                                .child(hero),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui_rgba(theme.muted, 0.7))
                                .child("→"),
                        ),
                ),
        )
}

fn find_pinned_readings(
    snap: &TelemetrySnapshot,
    keys: &[String],
    fahrenheit: bool,
) -> Vec<(String, String, String, bool)> {
    let mut out = Vec::new();
    for key in keys {
        if let Some(t) = snap
            .sensors
            .temperatures
            .iter()
            .find(|r| sensor_key("temp", r) == *key)
        {
            out.push((
                key.clone(),
                t.name.clone(),
                fmt::temp_val(t.value, fahrenheit),
                t.value >= 75.0,
            ));
        } else if let Some(p) = snap
            .sensors
            .powers
            .iter()
            .find(|r| sensor_key("power", r) == *key)
        {
            out.push((
                key.clone(),
                p.name.clone(),
                format!("{:.2} {}", p.value, p.unit),
                false,
            ));
        } else if let Some(v) = snap
            .sensors
            .voltages
            .iter()
            .find(|r| sensor_key("volt", r) == *key)
        {
            out.push((
                key.clone(),
                v.name.clone(),
                format!("{:.2} {}", v.value, v.unit),
                false,
            ));
        } else if let Some(c) = snap
            .sensors
            .currents
            .iter()
            .find(|r| sensor_key("curr", r) == *key)
        {
            out.push((
                key.clone(),
                c.name.clone(),
                format!("{:.2} {}", c.value, c.unit),
                false,
            ));
        }
    }
    out
}

pub fn render_overview(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let acc = v.acc;
    let theme = v.theme;
    let fahrenheit = v.fahrenheit;

    let sys_power = snap
        .sensors
        .total_power_w
        .unwrap_or_else(|| snap.battery.power_w.abs());

    // Optional Pinned Sensors strip
    let pinned = find_pinned_readings(snap, &v.config.pinned_sensors, fahrenheit);
    let pinned_strip = if !pinned.is_empty() {
        let on_tab = Rc::clone(&v.cb.on_select_tab);
        Some(
            card(theme)
                .w_full()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(section_title(theme, "Pinned Sensors"))
                        .child(
                            div()
                                .id("pinned-manage")
                                .cursor_pointer()
                                .on_click(move |_, w, cx| on_tab(ModuleTab::Sensors, w, cx))
                                .text_xs()
                                .text_color(gpui_rgb(theme.accent))
                                .child("Manage →"),
                        ),
                )
                .child(
                    div().flex().flex_row().flex_wrap().gap_2().children(
                        pinned
                            .into_iter()
                            .enumerate()
                            .map(|(idx, (key, name, val, hot))| {
                                let on_unpin = Rc::clone(&v.cb.on_toggle_pin);
                                let key_clone = key.clone();
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .px_2p5()
                                    .py_1()
                                    .rounded(px(7.0))
                                    .bg(gpui_rgb(theme.surface_elevated))
                                    .border_1()
                                    .border_color(hairline_border(theme))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui_rgb(theme.muted))
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .font_family(MONO_FONT)
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui_rgb(if hot {
                                                theme.red
                                            } else {
                                                theme.accent
                                            }))
                                            .child(val),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("unpin-ov-{idx}")))
                                            .cursor_pointer()
                                            .px_1()
                                            .rounded(px(4.0))
                                            .hover(|s| s.bg(gpui_rgba(theme.foreground, 0.1)))
                                            .on_click(move |_, w, cx| {
                                                on_unpin(key_clone.clone(), w, cx)
                                            })
                                            .text_xs()
                                            .text_color(gpui_rgb(theme.muted))
                                            .child("×"),
                                    )
                            }),
                    ),
                ),
        )
    } else {
        None
    };

    // 1. CPU
    let cpu_card = clickable_overview_card(
        theme,
        ModuleTab::Cpu,
        "CPU",
        format!("{:.1}%", snap.cpu.total_pct),
        if snap.cpu.total_pct >= 85.0 {
            theme.red
        } else {
            theme.accent
        },
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(mini_sparkline(
        theme,
        vec![
            ChartSeries {
                label: "Total".into(),
                values: acc.cpu.values().into_iter().map(Some).collect(),
                color: theme.accent,
                fill: true,
            },
            ChartSeries {
                label: "P".into(),
                values: acc.cpu_pcore.values().into_iter().map(Some).collect(),
                color: theme.cyan,
                fill: false,
            },
        ],
        Some(100.0),
        ChartUnit::Percent,
        fahrenheit,
        48.0,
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
        "Load Avg",
        format!(
            "{:.2} / {:.2} / {:.2}",
            snap.cpu.load_1, snap.cpu.load_5, snap.cpu.load_15
        ),
        false,
    ))
    .into_any_element();

    // 2. GPU
    let gpu_card = clickable_overview_card(
        theme,
        ModuleTab::Gpu,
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
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(mini_sparkline(
        theme,
        vec![ChartSeries {
            label: "GPU".into(),
            values: acc.gpu.values().into_iter().map(Some).collect(),
            color: theme.blue,
            fill: true,
        }],
        Some(100.0),
        ChartUnit::Percent,
        fahrenheit,
        48.0,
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
    ))
    .into_any_element();

    // 3. RAM
    let ram_card = clickable_overview_card(
        theme,
        ModuleTab::Ram,
        "Unified Memory",
        format!("{:.1}%", snap.ram.used_pct),
        if snap.ram.used_pct >= 85.0 {
            theme.red
        } else {
            theme.green
        },
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(mini_sparkline(
        theme,
        vec![ChartSeries {
            label: "RAM".into(),
            values: acc.ram.values().into_iter().map(Some).collect(),
            color: theme.green,
            fill: true,
        }],
        Some(100.0),
        ChartUnit::Percent,
        fahrenheit,
        48.0,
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
    ))
    .into_any_element();

    // 4. Sensors & SMC Power
    let power_card = clickable_overview_card(
        theme,
        ModuleTab::Sensors,
        "Power & Thermals",
        format!("{:.1} W", sys_power),
        theme.yellow,
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(mini_sparkline(
        theme,
        vec![
            ChartSeries {
                label: "Sys".into(),
                values: acc.system_power.values().into_iter().map(Some).collect(),
                color: theme.yellow,
                fill: true,
            },
            ChartSeries {
                label: "GPU".into(),
                values: acc.gpu_power.values().into_iter().map(Some).collect(),
                color: theme.blue,
                fill: false,
            },
        ],
        None,
        ChartUnit::Watts,
        fahrenheit,
        48.0,
    ))
    .child(kv_row(
        theme,
        "Hottest",
        format!(
            "{} ({})",
            fmt::temp(snap.sensors.hottest_temp_c, fahrenheit),
            snap.sensors.hottest_temp_name
        ),
        snap.sensors.hottest_temp_c.is_some_and(|t| t >= 80.0),
    ))
    .child(kv_row(
        theme,
        "Fan",
        snap.sensors
            .max_fan_rpm
            .map(|r| format!("{r} RPM"))
            .unwrap_or_else(|| "Fanless".to_string()),
        false,
    ))
    .into_any_element();

    // 5. Battery
    let bat_color = if snap.battery.capacity_pct <= 15.0 && !snap.battery.ac_online {
        theme.red
    } else {
        theme.green
    };
    let bat_card = clickable_overview_card(
        theme,
        ModuleTab::Battery,
        "Battery",
        if snap.battery.present {
            format!("{:.0}%", snap.battery.capacity_pct)
        } else {
            "AC".to_string()
        },
        bat_color,
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(metric_bar(theme, snap.battery.capacity_pct, bat_color, 8.0))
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
            "{:.1}% · {} cyc",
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
    ))
    .into_any_element();

    // 6. Network
    let conn_badge = if snap.network.connectivity.enabled {
        match snap.network.connectivity.online {
            Some(true) => format!(
                " · {}ms",
                snap.network
                    .connectivity
                    .latency_ms
                    .map(|m| format!("{m:.0}"))
                    .unwrap_or_else(|| "ok".into())
            ),
            Some(false) => " · Offline".to_string(),
            None => " · Checking".to_string(),
        }
    } else {
        String::new()
    };
    let net_card = clickable_overview_card(
        theme,
        ModuleTab::Network,
        if snap.network.interface.is_empty() {
            "Network"
        } else {
            &snap.network.interface
        },
        format!("↓ {}", fmt::compact_speed(snap.network.rx_bytes_per_sec)),
        theme.cyan,
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(mini_sparkline(
        theme,
        vec![
            ChartSeries {
                label: "RX".into(),
                values: acc.net_rx.values().into_iter().map(Some).collect(),
                color: theme.cyan,
                fill: true,
            },
            ChartSeries {
                label: "TX".into(),
                values: acc.net_tx.values().into_iter().map(Some).collect(),
                color: theme.magenta,
                fill: false,
            },
        ],
        None,
        ChartUnit::BytesPerSec,
        fahrenheit,
        48.0,
    ))
    .child(kv_row(
        theme,
        "Upload",
        fmt::speed(snap.network.tx_bytes_per_sec),
        false,
    ))
    .child(kv_row(
        theme,
        "Link",
        if !snap.network.wifi_ssid.is_empty() {
            format!("{}{}", snap.network.wifi_ssid, conn_badge)
        } else {
            format!("{}{}", snap.network.ipv4, conn_badge)
        },
        false,
    ))
    .into_any_element();

    // 7. Disk
    let root_mount = snap.disk.mounts.first();
    let disk_card = clickable_overview_card(
        theme,
        ModuleTab::Disk,
        "NVMe Storage",
        root_mount
            .map(|m| format!("{:.1}%", m.used_pct))
            .unwrap_or_else(|| "—".to_string()),
        theme.magenta,
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(mini_sparkline(
        theme,
        vec![
            ChartSeries {
                label: "R".into(),
                values: acc.disk_read.values().into_iter().map(Some).collect(),
                color: theme.magenta,
                fill: true,
            },
            ChartSeries {
                label: "W".into(),
                values: acc.disk_write.values().into_iter().map(Some).collect(),
                color: theme.accent,
                fill: false,
            },
        ],
        None,
        ChartUnit::BytesPerSec,
        fahrenheit,
        42.0,
    ))
    .child(kv_row(
        theme,
        "Throughput",
        format!(
            "R {} · W {}",
            fmt::compact_speed(snap.disk.read_bytes_per_sec),
            fmt::compact_speed(snap.disk.write_bytes_per_sec)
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
    ))
    .into_any_element();

    // 8. Bluetooth
    let bt_count = snap.bluetooth.devices.len();
    let bt_card = clickable_overview_card(
        theme,
        ModuleTab::Bluetooth,
        "Bluetooth",
        if bt_count == 0 {
            "Idle".to_string()
        } else {
            format!("{bt_count} on")
        },
        if bt_count > 0 {
            theme.blue
        } else {
            theme.muted
        },
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(if snap.bluetooth.devices.is_empty() {
        div()
            .py_2()
            .text_xs()
            .text_color(gpui_rgb(theme.muted))
            .child("No connected peripherals")
    } else {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(snap.bluetooth.devices.iter().take(3).map(|d| {
                kv_row(
                    theme,
                    &d.name,
                    d.battery_pct
                        .map(|b| format!("{b}%"))
                        .unwrap_or_else(|| "Connected".to_string()),
                    d.battery_pct.is_some(),
                )
            }))
    })
    .into_any_element();

    // 9. World Clock
    let clock_card = clickable_overview_card(
        theme,
        ModuleTab::Clock,
        "World Clock",
        snap.clock.local_time.clone(),
        theme.accent,
        Rc::clone(&v.cb.on_select_tab),
    )
    .child(kv_row(
        theme,
        &snap.clock.local_zone,
        format!("{} · W{}", snap.clock.local_date, snap.clock.iso_week),
        false,
    ))
    .children(snap.clock.zones.iter().take(3).map(|z| {
        kv_row(
            theme,
            format!("{} ({})", z.name, z.offset),
            z.time.clone(),
            false,
        )
    }))
    .into_any_element();

    let all_cards = vec![
        cpu_card, gpu_card, ram_card, power_card, bat_card, net_card, disk_card, bt_card,
        clock_card,
    ];
    let cols = match v.tier {
        LayoutTier::Wide => 3,
        LayoutTier::Medium => 2,
        LayoutTier::Narrow => 1,
    };

    let mut grid = div().flex().flex_col().gap_3().w_full();
    if let Some(strip) = pinned_strip {
        grid = grid.child(strip);
    }

    let mut iter = all_cards.into_iter();
    loop {
        let mut row_items = Vec::with_capacity(cols);
        for _ in 0..cols {
            if let Some(el) = iter.next() {
                row_items.push(el);
            }
        }
        if row_items.is_empty() {
            break;
        }
        let mut row = div().flex().flex_row().items_stretch().gap_3().w_full();
        for el in row_items {
            row = row.child(div().flex().flex_col().flex_1().min_w_0().child(el));
        }
        grid = grid.child(row);
    }

    grid.into_any_element()
}

pub fn render_cpu(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let theme = v.theme;

    let total_q = v
        .history
        .query(HistoryMetric::CpuTotal, v.range, v.acc, snap.timestamp_ms);
    let pcore_q = v
        .history
        .query(HistoryMetric::CpuPcore, v.range, v.acc, snap.timestamp_ms);
    let ecore_q = v
        .history
        .query(HistoryMetric::CpuEcore, v.range, v.acc, snap.timestamp_ms);

    let tiles = kpi_strip(
        theme,
        vec![
            KpiItem {
                label: "TOTAL",
                value: format!("{:.1}%", snap.cpu.total_pct),
                sub: Some(format!("load {:.2}", snap.cpu.load_1)),
                color: if snap.cpu.total_pct >= 85.0 {
                    theme.red
                } else {
                    theme.accent
                },
            },
            KpiItem {
                label: "USER",
                value: format!("{:.1}%", snap.cpu.user_pct),
                sub: None,
                color: theme.green,
            },
            KpiItem {
                label: "SYSTEM",
                value: format!("{:.1}%", snap.cpu.system_pct),
                sub: None,
                color: theme.red,
            },
            KpiItem {
                label: "I/O WAIT",
                value: format!("{:.1}%", snap.cpu.iowait_pct),
                sub: None,
                color: theme.yellow,
            },
            KpiItem {
                label: "AVG / PEAK",
                value: format!(
                    "{:.0}% / {:.0}%",
                    total_q.avg().unwrap_or(0.0),
                    total_q.max().unwrap_or(0.0)
                ),
                sub: Some(format!("range {}", v.range.label())),
                color: theme.cyan,
            },
        ],
        v.tier,
    );

    let hover_cb = Rc::clone(&v.cb.on_hover_chart);
    let chart = rich_chart(
        theme,
        "cpu-main-chart",
        vec![
            ChartSeries {
                label: "Total".into(),
                values: total_q.values,
                color: theme.accent,
                fill: true,
            },
            ChartSeries {
                label: "P-Cores".into(),
                values: pcore_q.values,
                color: theme.blue,
                fill: false,
            },
            ChartSeries {
                label: "E-Cores".into(),
                values: ecore_q.values,
                color: theme.cyan,
                fill: false,
            },
        ],
        total_q.timestamps_ms,
        v.range,
        Some(100.0),
        ChartUnit::Percent,
        v.fahrenheit,
        118.0,
        v.hover_t,
        move |t, w, cx| hover_cb(t, w, cx),
    );

    let clusters_row = {
        let mut c_wrap = div().flex().gap_3().w_full();
        c_wrap = if v.tier == LayoutTier::Narrow {
            c_wrap.flex_col()
        } else {
            c_wrap.flex_row()
        };
        c_wrap.children(snap.cpu.clusters.iter().map(|c| {
            let color = if c.kind == "P" {
                theme.blue
            } else {
                theme.cyan
            };
            card(theme)
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .justify_between()
                        .child(section_title(
                            theme,
                            &format!("{} ({} cores)", c.name, c.core_count),
                        ))
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui_rgb(color))
                                .child(format!("{:.1}%", c.usage_pct)),
                        ),
                )
                .child(metric_bar(theme, c.usage_pct, color, 6.0))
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
        }))
    };

    let cores_card = card(theme)
        .w_full()
        .child(section_title(theme, "Per-Core Utilization & Clock"))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .w_full()
                .children(snap.cpu.cores.iter().map(|core| {
                    let color = if core.kind == "P" {
                        theme.blue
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
                        .min_w_0()
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(format!("{:.0}%", core.usage_pct)),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(58.0))
                                .rounded(px(4.0))
                                .bg(gpui_rgba(theme.foreground, 0.08))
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
                                .font_family(MONO_FONT)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(theme.foreground))
                                .child(format!("{}{}", core.kind, core.id)),
                        )
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(format!("{:.0}M", core.freq_mhz)),
                        )
                })),
        );

    // Sortable CPU Process Table
    let mut procs = snap.cpu.top_processes.clone();
    procs.sort_by(|a, b| {
        let ord = match v.cpu_sort.col {
            ProcSortCol::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            ProcSortCol::Primary => a
                .cpu_pct
                .partial_cmp(&b.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal),
            ProcSortCol::Secondary => a.mem_bytes.cmp(&b.mem_bytes),
        };
        if v.cpu_sort.desc { ord.reverse() } else { ord }
    });

    let procs_card = card(theme)
        .w_full()
        .gap_1()
        .child(section_title(
            theme,
            "Top CPU Processes (click column to sort)",
        ))
        .child(sortable_table_header(
            theme,
            "cpu-proc",
            v.cpu_sort,
            &[
                (ProcSortCol::Name, "Process", true),
                (ProcSortCol::Primary, "CPU %", false),
                (ProcSortCol::Secondary, "Memory", false),
            ],
            Rc::clone(&v.cb.on_sort_cpu),
        ))
        .children(procs.iter().map(|p| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .py_1()
                .border_t_1()
                .border_color(gpui_rgba(theme.border, 0.35))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(gpui_rgb(theme.foreground))
                        .child(format!("{} ({})", p.name, p.pid)),
                )
                .child(
                    div()
                        .w(px(76.0))
                        .text_right()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_rgb(if p.cpu_pct >= 25.0 {
                            theme.accent
                        } else {
                            theme.foreground
                        }))
                        .child(format!("{:.1}%", p.cpu_pct)),
                )
                .child(
                    div()
                        .w(px(84.0))
                        .text_right()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .text_color(gpui_rgb(theme.muted))
                        .child(fmt::bytes(p.mem_bytes)),
                )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(range_bar(theme, v.range, Rc::clone(&v.cb.on_select_range)))
        .child(chart)
        .child(clusters_row)
        .child(cores_card)
        .child(procs_card)
        .into_any_element()
}

pub fn render_gpu(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let theme = v.theme;

    let gpu_q = v
        .history
        .query(HistoryMetric::Gpu, v.range, v.acc, snap.timestamp_ms);

    let tiles = kpi_strip(
        theme,
        vec![
            KpiItem {
                label: "UTILIZATION",
                value: format!("{:.1}%", snap.gpu.usage_pct),
                sub: Some(format!("P{}", snap.gpu.pstate)),
                color: theme.blue,
            },
            KpiItem {
                label: "FREQUENCY",
                value: fmt::freq(snap.gpu.freq_mhz),
                sub: Some(format!("{:.0} jobs/s", snap.gpu.jobs_per_sec)),
                color: theme.cyan,
            },
            KpiItem {
                label: "POWER",
                value: format!("{:.2} W", snap.gpu.power_w),
                sub: None,
                color: theme.yellow,
            },
            KpiItem {
                label: "DIE TEMP",
                value: fmt::temp(snap.gpu.temp_c, v.fahrenheit),
                sub: None,
                color: theme.red,
            },
        ],
        v.tier,
    );

    let hover_cb = Rc::clone(&v.cb.on_hover_chart);
    let chart = rich_chart(
        theme,
        "gpu-main-chart",
        vec![ChartSeries {
            label: "AGX Usage".into(),
            values: gpu_q.values,
            color: theme.blue,
            fill: true,
        }],
        gpu_q.timestamps_ms,
        v.range,
        Some(100.0),
        ChartUnit::Percent,
        v.fahrenheit,
        112.0,
        v.hover_t,
        move |t, w, cx| hover_cb(t, w, cx),
    );

    let vram_used = snap.gpu.mem_resident_bytes + snap.gpu.mem_kernel_bytes;
    let vram_card = card(theme)
        .w_full()
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .child(section_title(theme, "Unified Apple AGX GPU Memory"))
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_rgb(theme.blue))
                        .child(format!(
                            "{} / {} ({:.1}%)",
                            fmt::bytes(vram_used),
                            fmt::bytes(snap.gpu.mem_limit_bytes),
                            snap.gpu.mem_used_pct
                        )),
                ),
        )
        .child(metric_bar(theme, snap.gpu.mem_used_pct, theme.blue, 8.0))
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

    // Sortable GPU clients
    let mut clients = snap.gpu.top_processes.clone();
    clients.sort_by(|a, b| {
        let ord = match v.gpu_sort.col {
            ProcSortCol::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            ProcSortCol::Primary => a.resident_bytes.cmp(&b.resident_bytes),
            ProcSortCol::Secondary => a
                .active_pct
                .partial_cmp(&b.active_pct)
                .unwrap_or(std::cmp::Ordering::Equal),
        };
        if v.gpu_sort.desc { ord.reverse() } else { ord }
    });

    let clients_card = card(theme)
        .w_full()
        .gap_1()
        .child(section_title(theme, "Top GPU Clients (DRM fdinfo)"))
        .child(sortable_table_header(
            theme,
            "gpu-proc",
            v.gpu_sort,
            &[
                (ProcSortCol::Name, "Client", true),
                (ProcSortCol::Primary, "VRAM", false),
                (ProcSortCol::Secondary, "Active %", false),
            ],
            Rc::clone(&v.cb.on_sort_gpu),
        ))
        .child(if clients.is_empty() {
            div()
                .py_2()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child("No active DRM GPU clients detected")
        } else {
            div().flex().flex_col().children(clients.iter().map(|p| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .py_1()
                    .border_t_1()
                    .border_color(gpui_rgba(theme.border, 0.35))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(gpui_rgb(theme.foreground))
                            .child(format!("{} ({})", p.name, p.pid)),
                    )
                    .child(
                        div()
                            .w(px(84.0))
                            .text_right()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_rgb(theme.blue))
                            .child(fmt::bytes(p.resident_bytes)),
                    )
                    .child(
                        div()
                            .w(px(76.0))
                            .text_right()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child(format!("{:.1}%", p.active_pct)),
                    )
            }))
        });

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(range_bar(theme, v.range, Rc::clone(&v.cb.on_select_range)))
        .child(chart)
        .child(vram_card)
        .child(clients_card)
        .into_any_element()
}

pub fn render_ram(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let theme = v.theme;
    let psi_color = match snap.ram.pressure.level.as_str() {
        "critical" => theme.red,
        "warn" => theme.yellow,
        _ => theme.green,
    };

    let ram_q = v
        .history
        .query(HistoryMetric::Ram, v.range, v.acc, snap.timestamp_ms);

    let tiles = kpi_strip(
        theme,
        vec![
            KpiItem {
                label: "USED",
                value: format!("{:.1}%", snap.ram.used_pct),
                sub: Some(fmt::bytes(snap.ram.used_bytes)),
                color: if snap.ram.used_pct >= 85.0 {
                    theme.red
                } else {
                    theme.green
                },
            },
            KpiItem {
                label: "AVAILABLE",
                value: fmt::bytes(snap.ram.available_bytes),
                sub: Some(format!("of {}", fmt::bytes(snap.ram.total_bytes))),
                color: theme.cyan,
            },
            KpiItem {
                label: "CACHED",
                value: fmt::bytes(snap.ram.cached_bytes),
                sub: None,
                color: theme.blue,
            },
            KpiItem {
                label: "SWAP",
                value: fmt::bytes(snap.ram.swap_used_bytes),
                sub: Some(format!("of {}", fmt::bytes(snap.ram.swap_total_bytes))),
                color: theme.magenta,
            },
            KpiItem {
                label: "PSI PRESSURE",
                value: snap.ram.pressure.level.to_uppercase(),
                sub: Some(format!("{:.2}% (10s)", snap.ram.pressure.some_avg10)),
                color: psi_color,
            },
        ],
        v.tier,
    );

    let hover_cb = Rc::clone(&v.cb.on_hover_chart);
    let chart = rich_chart(
        theme,
        "ram-main-chart",
        vec![ChartSeries {
            label: "Used Memory".into(),
            values: ram_q.values,
            color: theme.green,
            fill: true,
        }],
        ram_q.timestamps_ms,
        v.range,
        Some(100.0),
        ChartUnit::Percent,
        v.fahrenheit,
        112.0,
        v.hover_t,
        move |t, w, cx| hover_cb(t, w, cx),
    );

    let details_card = card(theme)
        .w_full()
        .child(section_title(theme, "Memory Breakdown"))
        .child(metric_bar(theme, snap.ram.used_pct, theme.green, 8.0))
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
        ))
        .into_any_element();

    let zram_card = card(theme)
        .w_full()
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
        })
        .into_any_element();

    let mut procs = snap.ram.top_processes.clone();
    procs.sort_by(|a, b| {
        let ord = match v.ram_sort.col {
            ProcSortCol::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            ProcSortCol::Primary => a.mem_bytes.cmp(&b.mem_bytes),
            ProcSortCol::Secondary => a
                .cpu_pct
                .partial_cmp(&b.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal),
        };
        if v.ram_sort.desc { ord.reverse() } else { ord }
    });

    let procs_card = card(theme)
        .w_full()
        .gap_1()
        .child(section_title(theme, "Top Memory Processes"))
        .child(sortable_table_header(
            theme,
            "ram-proc",
            v.ram_sort,
            &[
                (ProcSortCol::Name, "Process", true),
                (ProcSortCol::Primary, "Memory", false),
                (ProcSortCol::Secondary, "CPU %", false),
            ],
            Rc::clone(&v.cb.on_sort_ram),
        ))
        .children(procs.iter().map(|p| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .py_1()
                .border_t_1()
                .border_color(gpui_rgba(theme.border, 0.35))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(gpui_rgb(theme.foreground))
                        .child(format!("{} ({})", p.name, p.pid)),
                )
                .child(
                    div()
                        .w(px(88.0))
                        .text_right()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_rgb(theme.green))
                        .child(fmt::bytes(p.mem_bytes)),
                )
                .child(
                    div()
                        .w(px(70.0))
                        .text_right()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .text_color(gpui_rgb(theme.muted))
                        .child(format!("{:.1}%", p.cpu_pct)),
                )
        }));

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(range_bar(theme, v.range, Rc::clone(&v.cb.on_select_range)))
        .child(chart)
        .child(split_pair(v.tier, details_card, zram_card))
        .child(procs_card)
        .into_any_element()
}

pub fn render_disk(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let theme = v.theme;

    let read_q = v
        .history
        .query(HistoryMetric::DiskRead, v.range, v.acc, snap.timestamp_ms);
    let write_q = v
        .history
        .query(HistoryMetric::DiskWrite, v.range, v.acc, snap.timestamp_ms);

    let tiles = kpi_strip(
        theme,
        vec![
            KpiItem {
                label: "READ",
                value: fmt::speed(snap.disk.read_bytes_per_sec),
                sub: Some(format!("{:.0} IOPS", snap.disk.read_iops)),
                color: theme.magenta,
            },
            KpiItem {
                label: "WRITE",
                value: fmt::speed(snap.disk.write_bytes_per_sec),
                sub: Some(format!("{:.0} IOPS", snap.disk.write_iops)),
                color: theme.accent,
            },
            KpiItem {
                label: "NVME TEMP",
                value: fmt::temp(snap.disk.nvme_temp_c, v.fahrenheit),
                sub: None,
                color: theme.yellow,
            },
            KpiItem {
                label: "NAND TEMP",
                value: fmt::temp(snap.disk.nand_temp_c, v.fahrenheit),
                sub: None,
                color: theme.yellow,
            },
        ],
        v.tier,
    );

    let hover_cb = Rc::clone(&v.cb.on_hover_chart);
    let chart = rich_chart(
        theme,
        "disk-main-chart",
        vec![
            ChartSeries {
                label: "Read".into(),
                values: read_q.values,
                color: theme.magenta,
                fill: true,
            },
            ChartSeries {
                label: "Write".into(),
                values: write_q.values,
                color: theme.accent,
                fill: true,
            },
        ],
        read_q.timestamps_ms,
        v.range,
        None,
        ChartUnit::BytesPerSec,
        v.fahrenheit,
        112.0,
        v.hover_t,
        move |t, w, cx| hover_cb(t, w, cx),
    );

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
        .w_full()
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
        ))
        .into_any_element();

    let mut io_procs = snap.disk.top_io_processes.clone();
    io_procs.sort_by(|a, b| {
        let ord = match v.disk_sort.col {
            ProcSortCol::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            ProcSortCol::Primary => a
                .read_bytes_per_sec
                .partial_cmp(&b.read_bytes_per_sec)
                .unwrap_or(std::cmp::Ordering::Equal),
            ProcSortCol::Secondary => a
                .write_bytes_per_sec
                .partial_cmp(&b.write_bytes_per_sec)
                .unwrap_or(std::cmp::Ordering::Equal),
        };
        if v.disk_sort.desc { ord.reverse() } else { ord }
    });

    let io_card = card(theme)
        .w_full()
        .gap_1()
        .child(section_title(theme, "Active Disk I/O Processes"))
        .child(sortable_table_header(
            theme,
            "disk-proc",
            v.disk_sort,
            &[
                (ProcSortCol::Name, "Process", true),
                (ProcSortCol::Primary, "Read", false),
                (ProcSortCol::Secondary, "Write", false),
            ],
            Rc::clone(&v.cb.on_sort_disk),
        ))
        .child(if io_procs.is_empty() {
            div()
                .py_2()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child("No active disk I/O bursts")
        } else {
            div().flex().flex_col().children(io_procs.iter().map(|p| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .border_t_1()
                    .border_color(gpui_rgba(theme.border, 0.35))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(gpui_rgb(theme.foreground))
                            .child(format!("{} ({})", p.name, p.pid)),
                    )
                    .child(
                        div()
                            .w(px(74.0))
                            .text_right()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(gpui_rgb(theme.magenta))
                            .child(fmt::compact_speed(p.read_bytes_per_sec)),
                    )
                    .child(
                        div()
                            .w(px(74.0))
                            .text_right()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(gpui_rgb(theme.accent))
                            .child(fmt::compact_speed(p.write_bytes_per_sec)),
                    )
            }))
        })
        .into_any_element();

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(range_bar(theme, v.range, Rc::clone(&v.cb.on_select_range)))
        .child(chart)
        .child(mounts_card)
        .child(split_pair(v.tier, hw_card, io_card))
        .into_any_element()
}

pub fn render_network(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let theme = v.theme;

    let rx_q = v
        .history
        .query(HistoryMetric::NetRx, v.range, v.acc, snap.timestamp_ms);
    let tx_q = v
        .history
        .query(HistoryMetric::NetTx, v.range, v.acc, snap.timestamp_ms);

    let tiles = kpi_strip(
        theme,
        vec![
            KpiItem {
                label: "DOWNLOAD",
                value: fmt::speed(snap.network.rx_bytes_per_sec),
                sub: Some(format!("total {}", fmt::bytes(snap.network.rx_total_bytes))),
                color: theme.cyan,
            },
            KpiItem {
                label: "UPLOAD",
                value: fmt::speed(snap.network.tx_bytes_per_sec),
                sub: Some(format!("total {}", fmt::bytes(snap.network.tx_total_bytes))),
                color: theme.magenta,
            },
            KpiItem {
                label: "SOCKETS",
                value: format!("{} TCP", snap.network.tcp_connections),
                sub: Some(format!("{} UDP", snap.network.udp_sockets)),
                color: theme.accent,
            },
            KpiItem {
                label: "CONNECTIVITY",
                value: if !snap.network.connectivity.enabled {
                    "Off".to_string()
                } else {
                    match snap.network.connectivity.online {
                        Some(true) => snap
                            .network
                            .connectivity
                            .latency_ms
                            .map(|m| format!("{m:.0} ms"))
                            .unwrap_or_else(|| "Online".to_string()),
                        Some(false) => "Offline".to_string(),
                        None => "Checking…".to_string(),
                    }
                },
                sub: Some(snap.network.connectivity.mode.to_ascii_uppercase()),
                color: if !snap.network.connectivity.enabled {
                    theme.muted
                } else if snap.network.connectivity.online == Some(true) {
                    theme.green
                } else if snap.network.connectivity.online == Some(false) {
                    theme.red
                } else {
                    theme.yellow
                },
            },
        ],
        v.tier,
    );

    let hover_cb = Rc::clone(&v.cb.on_hover_chart);
    let chart = rich_chart(
        theme,
        "net-main-chart",
        vec![
            ChartSeries {
                label: "Download (RX)".into(),
                values: rx_q.values,
                color: theme.cyan,
                fill: true,
            },
            ChartSeries {
                label: "Upload (TX)".into(),
                values: tx_q.values,
                color: theme.magenta,
                fill: true,
            },
        ],
        rx_q.timestamps_ms,
        v.range,
        None,
        ChartUnit::BytesPerSec,
        v.fahrenheit,
        112.0,
        v.hover_t,
        move |t, w, cx| hover_cb(t, w, cx),
    );

    // Connectivity Check card (Upstream #3791: HTTP default https://captive.apple.com)
    let conn = &snap.network.connectivity;
    let on_toggle_conn = Rc::clone(&v.cb.on_toggle_connectivity);
    let on_mode_http = Rc::clone(&v.cb.on_set_connectivity_mode);
    let on_mode_icmp = Rc::clone(&v.cb.on_set_connectivity_mode);
    let on_check_now = Rc::clone(&v.cb.on_check_connectivity_now);
    let active_mode = v.config.connectivity.mode;

    let connectivity_card = card(theme)
        .w_full()
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(section_title(theme, "Connectivity Check"))
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(conn.host.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .id("conn-toggle-btn")
                                .px_2p5()
                                .py_1()
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .bg(if conn.enabled {
                                    gpui_rgba(theme.green, 0.20)
                                } else {
                                    gpui_rgba(theme.foreground, 0.08)
                                })
                                .border_1()
                                .border_color(if conn.enabled {
                                    gpui_rgb(theme.green)
                                } else {
                                    hairline_border(theme)
                                })
                                .on_click(move |_, w, cx| on_toggle_conn(w, cx))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(if conn.enabled {
                                    theme.green
                                } else {
                                    theme.muted
                                }))
                                .child(if conn.enabled { "Enabled" } else { "Disabled" }),
                        )
                        .child(
                            div()
                                .id("conn-mode-http")
                                .px_2()
                                .py_1()
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .bg(if active_mode == ConnectivityMode::Http {
                                    gpui_rgba(theme.accent, 0.22)
                                } else {
                                    gpui_rgba(theme.foreground, 0.06)
                                })
                                .on_click(move |_, w, cx| {
                                    on_mode_http(ConnectivityMode::Http, w, cx)
                                })
                                .font_family(MONO_FONT)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(if active_mode == ConnectivityMode::Http {
                                    theme.accent
                                } else {
                                    theme.muted
                                }))
                                .child("HTTP (default)"),
                        )
                        .child(
                            div()
                                .id("conn-mode-icmp")
                                .px_2()
                                .py_1()
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .bg(if active_mode == ConnectivityMode::Icmp {
                                    gpui_rgba(theme.accent, 0.22)
                                } else {
                                    gpui_rgba(theme.foreground, 0.06)
                                })
                                .on_click(move |_, w, cx| {
                                    on_mode_icmp(ConnectivityMode::Icmp, w, cx)
                                })
                                .font_family(MONO_FONT)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(if active_mode == ConnectivityMode::Icmp {
                                    theme.accent
                                } else {
                                    theme.muted
                                }))
                                .child("ICMP"),
                        )
                        .when(conn.enabled, |el| {
                            el.child(
                                div()
                                    .id("conn-check-now")
                                    .px_2()
                                    .py_1()
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .bg(gpui_rgba(theme.foreground, 0.08))
                                    .hover(|s| s.bg(gpui_rgba(theme.accent, 0.16)))
                                    .on_click(move |_, w, cx| on_check_now(w, cx))
                                    .text_xs()
                                    .text_color(gpui_rgb(theme.foreground))
                                    .child("Test"),
                            )
                        }),
                ),
        )
        .children(conn.error.as_ref().map(|err| {
            div()
                .text_xs()
                .text_color(gpui_rgb(theme.red))
                .child(err.clone())
        }));

    let link_card = card(theme)
        .w_full()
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
        ))
        .into_any_element();

    let ifaces_card = card(theme)
        .w_full()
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
                    fmt::compact_speed(i.rx_bytes_per_sec),
                    fmt::compact_speed(i.tx_bytes_per_sec)
                ),
                i.up,
            )
        }))
        .into_any_element();

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(range_bar(theme, v.range, Rc::clone(&v.cb.on_select_range)))
        .child(chart)
        .child(connectivity_card)
        .child(split_pair(v.tier, link_card, ifaces_card))
        .into_any_element()
}

pub fn render_battery(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let theme = v.theme;
    let b = &snap.battery;
    let bat_color = if b.capacity_pct <= 15.0 && !b.ac_online {
        theme.red
    } else {
        theme.green
    };

    let sys_q = v.history.query(
        HistoryMetric::SystemPower,
        v.range,
        v.acc,
        snap.timestamp_ms,
    );
    let gpu_q = v
        .history
        .query(HistoryMetric::GpuPower, v.range, v.acc, snap.timestamp_ms);
    let bat_q = v.history.query(
        HistoryMetric::BatteryPower,
        v.range,
        v.acc,
        snap.timestamp_ms,
    );

    let tiles = kpi_strip(
        theme,
        vec![
            KpiItem {
                label: "CHARGE",
                value: format!("{:.0}%", b.capacity_pct),
                sub: Some(b.status.clone()),
                color: bat_color,
            },
            KpiItem {
                label: "HEALTH",
                value: format!("{:.1}%", b.health_pct),
                sub: Some(b.health_status.clone()),
                color: theme.accent,
            },
            KpiItem {
                label: "CYCLES",
                value: format!("{}", b.cycle_count),
                sub: None,
                color: theme.cyan,
            },
            KpiItem {
                label: "POWER",
                value: format!("{:.2} W", b.power_w),
                sub: Some(format!("{:.2} V", b.voltage_v)),
                color: theme.yellow,
            },
            KpiItem {
                label: "REMAINING",
                value: if b.time_to_empty_mins.is_some() {
                    fmt::minutes(b.time_to_empty_mins)
                } else {
                    fmt::minutes(b.time_to_full_mins)
                },
                sub: None,
                color: theme.foreground,
            },
        ],
        v.tier,
    );

    let hover_cb = Rc::clone(&v.cb.on_hover_chart);
    let chart = rich_chart(
        theme,
        "battery-power-chart",
        vec![
            ChartSeries {
                label: "System W".into(),
                values: sys_q.values,
                color: theme.yellow,
                fill: true,
            },
            ChartSeries {
                label: "GPU W".into(),
                values: gpu_q.values,
                color: theme.blue,
                fill: false,
            },
            ChartSeries {
                label: "Battery W".into(),
                values: bat_q.values,
                color: theme.green,
                fill: false,
            },
        ],
        sys_q.timestamps_ms,
        v.range,
        None,
        ChartUnit::Watts,
        v.fahrenheit,
        110.0,
        v.hover_t,
        move |t, w, cx| hover_cb(t, w, cx),
    );

    let accum_card = card(theme)
        .w_full()
        .child(section_title(theme, "Battery & Coulomb Accumulator"))
        .child(metric_bar(theme, b.capacity_pct, bat_color, 8.0))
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
            fmt::temp(b.temp_c, v.fahrenheit),
            false,
        ))
        .into_any_element();

    let smc_card = card(theme)
        .w_full()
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
        }))
        .into_any_element();

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(tiles)
        .child(range_bar(theme, v.range, Rc::clone(&v.cb.on_select_range)))
        .child(chart)
        .child(split_pair(v.tier, accum_card, smc_card))
        .into_any_element()
}

pub fn render_sensors(v: &ViewContext<'_>) -> AnyElement {
    let snap = v.snap;
    let theme = v.theme;
    let s = &snap.sensors;
    let query = v.sensor_query.trim().to_ascii_lowercase();

    let sys_q = v.history.query(
        HistoryMetric::SystemPower,
        v.range,
        v.acc,
        snap.timestamp_ms,
    );
    let gpu_q = v
        .history
        .query(HistoryMetric::GpuPower, v.range, v.acc, snap.timestamp_ms);
    let temp_q = v.history.query(
        HistoryMetric::HottestTemp,
        v.range,
        v.acc,
        snap.timestamp_ms,
    );

    let hover_cb = Rc::clone(&v.cb.on_hover_chart);
    let power_chart = rich_chart(
        theme,
        "sensors-power-chart",
        vec![
            ChartSeries {
                label: "System W".into(),
                values: sys_q.values,
                color: theme.yellow,
                fill: true,
            },
            ChartSeries {
                label: "GPU W".into(),
                values: gpu_q.values,
                color: theme.blue,
                fill: false,
            },
        ],
        sys_q.timestamps_ms,
        v.range,
        None,
        ChartUnit::Watts,
        v.fahrenheit,
        96.0,
        v.hover_t,
        move |t, w, cx| hover_cb(t, w, cx),
    );

    let hover_cb2 = Rc::clone(&v.cb.on_hover_chart);
    let temp_chart = rich_chart(
        theme,
        "sensors-temp-chart",
        vec![ChartSeries {
            label: "Hottest Sensor".into(),
            values: temp_q.values,
            color: theme.red,
            fill: true,
        }],
        temp_q.timestamps_ms,
        v.range,
        None,
        ChartUnit::Celsius,
        v.fahrenheit,
        96.0,
        v.hover_t,
        move |t, w, cx| hover_cb2(t, w, cx),
    );

    let chart = split_pair(v.tier, power_chart, temp_chart);

    // Search + Category Filter Bar
    let on_focus = Rc::clone(&v.cb.on_focus_search);
    let on_clear = Rc::clone(&v.cb.on_clear_search);
    let search_bar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .id("sensor-search-box")
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_1()
                .min_w(px(200.0))
                .px_3()
                .py_1p5()
                .rounded(px(8.0))
                .bg(gpui_rgb(theme.surface))
                .border_1()
                .border_color(if v.sensor_search_focused {
                    gpui_rgb(theme.accent)
                } else {
                    hairline_border(theme)
                })
                .cursor_pointer()
                .on_click(move |_, w, cx| on_focus(true, w, cx))
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui_rgb(theme.muted))
                        .child("Filter"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .text_color(gpui_rgb(if v.sensor_query.is_empty() {
                            theme.muted
                        } else {
                            theme.foreground
                        }))
                        .child(if v.sensor_query.is_empty() {
                            if v.sensor_search_focused {
                                "Type to filter sensors… (Esc to close)".to_string()
                            } else {
                                "Press / or click to filter sensors…".to_string()
                            }
                        } else if v.sensor_search_focused {
                            format!("{}▏", v.sensor_query)
                        } else {
                            v.sensor_query.to_string()
                        }),
                )
                .when(!v.sensor_query.is_empty(), |el| {
                    el.child(
                        div()
                            .id("sensor-search-clear")
                            .px_1()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui_rgba(theme.foreground, 0.1)))
                            .on_click(move |_, w, cx| on_clear(w, cx))
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child("×"),
                    )
                }),
        )
        .child(div().flex().flex_row().items_center().gap_1().children(
            SensorCategory::ALL.into_iter().map(|cat| {
                let active = cat == v.sensor_category;
                let cb = Rc::clone(&v.cb.on_sensor_category);
                div()
                    .id(SharedString::from(format!("scat-{}", cat.label())))
                    .px_2p5()
                    .py_1()
                    .rounded(px(7.0))
                    .cursor_pointer()
                    .bg(if active {
                        gpui_rgba(theme.accent, 0.22)
                    } else {
                        gpui_rgb(theme.surface)
                    })
                    .border_1()
                    .border_color(if active {
                        gpui_rgb(theme.accent)
                    } else {
                        hairline_border(theme)
                    })
                    .on_click(move |_, w, cx| cb(cat, w, cx))
                    .text_xs()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(gpui_rgb(if active { theme.accent } else { theme.muted }))
                    .child(cat.label())
            }),
        ));

    let matches_query = |name: &str, source: &str| -> bool {
        if query.is_empty() {
            return true;
        }
        name.to_ascii_lowercase().contains(&query) || source.to_ascii_lowercase().contains(&query)
    };

    let show_fans = matches!(
        v.sensor_category,
        SensorCategory::All | SensorCategory::Fans
    );
    let show_temps = matches!(
        v.sensor_category,
        SensorCategory::All | SensorCategory::Temps
    );
    let show_power = matches!(
        v.sensor_category,
        SensorCategory::All | SensorCategory::Power
    );
    let show_elec = matches!(
        v.sensor_category,
        SensorCategory::All | SensorCategory::Electrical
    );

    let fans_card = if show_fans {
        Some(
            card(theme)
                .w_full()
                .child(section_title(theme, "Apple SMC Fans"))
                .child(if s.fans.is_empty() {
                    div()
                        .text_xs()
                        .text_color(gpui_rgb(theme.muted))
                        .child("No fans detected (fanless MacBook Air)")
                } else {
                    div().flex().flex_col().gap_2().children(
                        s.fans
                            .iter()
                            .filter(|f| matches_query(&f.name, "fan"))
                            .map(|f| {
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
                                    .child(metric_bar(theme, f.pct, theme.cyan, 7.0))
                            }),
                    )
                }),
        )
    } else {
        None
    };

    let temps: Vec<&SensorReading> = s
        .temperatures
        .iter()
        .filter(|t| matches_query(&t.name, &t.source))
        .collect();

    let temps_card = if show_temps {
        Some(
            card(theme)
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .child(section_title(
                            theme,
                            &format!("Temperatures ({})", temps.len()),
                        ))
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child("★ Pin to Overview"),
                        ),
                )
                .children(temps.into_iter().enumerate().map(|(idx, t)| {
                    let key = sensor_key("temp", t);
                    let pinned = v.config.is_sensor_pinned(&key);
                    pinnable_sensor_row(
                        theme,
                        format!("pin-temp-{idx}"),
                        key,
                        format!("{} [{}]", t.name, t.source),
                        fmt::temp_val(t.value, v.fahrenheit),
                        t.value >= 75.0,
                        pinned,
                        Rc::clone(&v.cb.on_toggle_pin),
                    )
                }))
                .into_any_element(),
        )
    } else {
        None
    };

    let powers: Vec<&SensorReading> = if show_power {
        s.powers
            .iter()
            .filter(|p| matches_query(&p.name, &p.source))
            .collect()
    } else {
        Vec::new()
    };
    let volts: Vec<&SensorReading> = if show_elec {
        s.voltages
            .iter()
            .filter(|r| matches_query(&r.name, &r.source))
            .collect()
    } else {
        Vec::new()
    };
    let currs: Vec<&SensorReading> = if show_elec {
        s.currents
            .iter()
            .filter(|r| matches_query(&r.name, &r.source))
            .collect()
    } else {
        Vec::new()
    };

    let rails_card = if show_power || show_elec {
        let count = powers.len() + volts.len() + currs.len();
        Some(
            card(theme)
                .w_full()
                .child(section_title(
                    theme,
                    &format!("Power Rails & Electrical ({count})"),
                ))
                .children(powers.into_iter().enumerate().map(|(idx, p)| {
                    let key = sensor_key("power", p);
                    let pinned = v.config.is_sensor_pinned(&key);
                    pinnable_sensor_row(
                        theme,
                        format!("pin-pow-{idx}"),
                        key,
                        format!("{} [{}]", p.name, p.source),
                        format!("{:.2} {}", p.value, p.unit),
                        true,
                        pinned,
                        Rc::clone(&v.cb.on_toggle_pin),
                    )
                }))
                .children(volts.into_iter().enumerate().map(|(idx, r)| {
                    let key = sensor_key("volt", r);
                    let pinned = v.config.is_sensor_pinned(&key);
                    pinnable_sensor_row(
                        theme,
                        format!("pin-volt-{idx}"),
                        key,
                        r.name.clone(),
                        format!("{:.2} {}", r.value, r.unit),
                        false,
                        pinned,
                        Rc::clone(&v.cb.on_toggle_pin),
                    )
                }))
                .children(currs.into_iter().enumerate().map(|(idx, r)| {
                    let key = sensor_key("curr", r);
                    let pinned = v.config.is_sensor_pinned(&key);
                    pinnable_sensor_row(
                        theme,
                        format!("pin-curr-{idx}"),
                        key,
                        r.name.clone(),
                        format!("{:.2} {}", r.value, r.unit),
                        false,
                        pinned,
                        Rc::clone(&v.cb.on_toggle_pin),
                    )
                }))
                .into_any_element(),
        )
    } else {
        None
    };

    let mut body = div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(range_bar(theme, v.range, Rc::clone(&v.cb.on_select_range)))
        .child(chart)
        .child(search_bar);

    if let Some(f) = fans_card {
        body = body.child(f);
    }

    match (temps_card, rails_card) {
        (Some(t), Some(r)) => body = body.child(split_pair(v.tier, t, r)),
        (Some(t), None) => body = body.child(t),
        (None, Some(r)) => body = body.child(r),
        (None, None) => {}
    }

    body.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn pinnable_sensor_row(
    theme: &OmarchyTheme,
    id: String,
    key: String,
    label: String,
    value: String,
    accent: bool,
    pinned: bool,
    on_toggle_pin: UiCallback<String>,
) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .py(px(2.5))
        .border_t_1()
        .border_color(gpui_rgba(theme.border, 0.28))
        .child(
            div()
                .id(SharedString::from(id))
                .px_1()
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(gpui_rgba(theme.accent, 0.16)))
                .on_click(move |_, w, cx| on_toggle_pin(key.clone(), w, cx))
                .text_xs()
                .text_color(gpui_rgb(if pinned { theme.yellow } else { theme.muted }))
                .child(if pinned { "★" } else { "☆" }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child(label),
        )
        .child(
            div()
                .font_family(MONO_FONT)
                .text_xs()
                .font_weight(if accent {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(gpui_rgb(if accent {
                    theme.accent
                } else {
                    theme.foreground
                }))
                .child(value),
        )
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
                        .p_2p5()
                        .rounded(px(7.0))
                        .bg(gpui_rgb(theme.surface_elevated))
                        .border_1()
                        .border_color(hairline_border(theme))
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
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .font_family(MONO_FONT)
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
            let delta = match z.day_delta {
                1 => " (+1d)",
                -1 => " (-1d)",
                _ => "",
            };
            kv_row(
                theme,
                format!("{} · {} ({})", z.name, z.date, z.offset),
                format!("{}{}", z.time, delta),
                false,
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

fn sortable_table_header(
    theme: &OmarchyTheme,
    prefix: &str,
    sort: TableSort,
    cols: &[(ProcSortCol, &'static str, bool)],
    on_sort: UiCallback<ProcSortCol>,
) -> gpui::Div {
    let mut row = div().flex().flex_row().items_center().gap_3().pb_1();
    for (idx, &(col, label, flex_grow)) in cols.iter().enumerate() {
        let cb = Rc::clone(&on_sort);
        let active = sort.col == col;
        let mut cell = div()
            .id(SharedString::from(format!("{prefix}-sort-{idx}")))
            .cursor_pointer()
            .on_click(move |_, w, cx| cb(col, w, cx))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui_rgb(if active { theme.accent } else { theme.muted }));
        if flex_grow {
            cell = cell.flex_1().min_w_0();
        } else {
            cell = cell.w(px(80.0)).text_right();
        }
        row = row.child(cell.child(format!("{label}{}", sort.arrow(col))));
    }
    row
}
