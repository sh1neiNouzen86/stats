mod charts;
mod format;
mod views;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyBinding, Window, WindowBounds, WindowOptions,
    actions, div, prelude::*, px, size,
};
use gpui_platform::application;
use stats_core::CollectorEngine;
use stats_core::accumulator::HistoryAccumulator;
use stats_core::fan_control::{FanPreset, apply_battery_charge_limit, apply_fan_preset};
use stats_core::schema::TelemetrySnapshot;
use stats_core::theme::OmarchyTheme;

use crate::charts::{gpui_rgb, gpui_rgba};
use crate::views::ModuleTab;

actions!(
    stats_app,
    [
        QuitApp,
        NextTab,
        PrevTab,
        TogglePause,
        ToggleTempUnit,
        ToggleHelp,
        RefreshNow,
        SelectTab0,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        SelectTab6,
        SelectTab7,
        SelectTab8,
        SelectTab9,
    ]
);

struct SharedCollector {
    engine: CollectorEngine,
}

struct StatsDashboard {
    focus_handle: FocusHandle,
    collector: Arc<Mutex<SharedCollector>>,
    snapshot: TelemetrySnapshot,
    accumulator: HistoryAccumulator,
    theme: OmarchyTheme,
    active_tab: ModuleTab,
    paused: bool,
    fahrenheit: bool,
    show_help: bool,
    tick_count: u64,
    active_fan_preset: Option<FanPreset>,
    control_message: Option<(String, bool)>, // (message, is_error)
}

impl StatsDashboard {
    fn new(initial_tab: ModuleTab, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut engine = CollectorEngine::new();
        // Seed counters + take initial live sample
        let _ = engine.sample();
        std::thread::sleep(Duration::from_millis(80));
        let initial = engine.sample();

        let mut accumulator = HistoryAccumulator::new(60);
        accumulator.record(&initial);

        let collector = Arc::new(Mutex::new(SharedCollector { engine }));
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let collector_bg = Arc::clone(&collector);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1200))
                    .await;

                let paused = this.read_with(cx, |app, _| app.paused).unwrap_or(true);
                if paused {
                    continue;
                }

                let c = Arc::clone(&collector_bg);
                let next_snap = cx
                    .background_executor()
                    .spawn(async move {
                        let mut guard = c.lock().expect("collector lock");
                        guard.engine.sample()
                    })
                    .await;

                let updated = this.update(cx, |app, cx| {
                    app.snapshot = next_snap;
                    app.accumulator.record(&app.snapshot);
                    app.tick_count += 1;
                    // Refresh Omarchy theme live every ~3.6s so theme switches apply immediately
                    if app.tick_count.is_multiple_of(3) {
                        app.theme = OmarchyTheme::load_live();
                    }
                    cx.notify();
                });

                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            focus_handle,
            collector,
            snapshot: initial,
            accumulator,
            theme: OmarchyTheme::load_live(),
            active_tab: initial_tab,
            paused: false,
            fahrenheit: false,
            show_help: false,
            tick_count: 1,
            active_fan_preset: None,
            control_message: None,
        }
    }

    fn apply_fan(&mut self, preset: FanPreset, cx: &mut Context<Self>) {
        self.control_message = Some((format!("Applying fan preset: {}…", preset.label()), false));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { apply_fan_preset(preset) })
                .await;
            let _ = this.update(cx, |app, cx| match res {
                Ok(msg) => {
                    app.active_fan_preset = Some(preset);
                    app.control_message = Some((msg, false));
                    app.force_refresh(cx);
                }
                Err(err) => {
                    app.control_message = Some((err, true));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn apply_charge_limit(&mut self, limit: u8, cx: &mut Context<Self>) {
        self.control_message = Some((
            format!("Setting SMC battery charge limit to {limit}%…"),
            false,
        ));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { apply_battery_charge_limit(limit) })
                .await;
            let _ = this.update(cx, |app, cx| match res {
                Ok(msg) => {
                    app.control_message = Some((msg, false));
                    app.force_refresh(cx);
                }
                Err(err) => {
                    app.control_message = Some((err, true));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn force_refresh(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut guard) = self.collector.lock() {
            let snap = guard.engine.sample();
            self.snapshot = snap;
            self.accumulator.record(&self.snapshot);
        }
        self.theme = OmarchyTheme::load_live();
        cx.notify();
    }
}

impl Render for StatsDashboard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let active = self.active_tab;
        let sys_power = self
            .snapshot
            .sensors
            .total_power_w
            .unwrap_or_else(|| self.snapshot.battery.power_w.abs());

        let sidebar = div()
            .flex()
            .flex_col()
            .w(px(176.0))
            .h_full()
            .p_3()
            .gap_1()
            .bg(gpui_rgb(theme.surface))
            .border_r_1()
            .border_color(gpui_rgb(theme.border))
            .child(
                div()
                    .pb_3()
                    .mb_1()
                    .border_b_1()
                    .border_color(gpui_rgb(theme.border))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_rgb(theme.accent))
                            .child("Omarchy Stats"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child(self.snapshot.system.chip.clone()),
                    ),
            )
            .children(ModuleTab::ALL.iter().map(|&tab| {
                let selected = tab == active;
                let bg = if selected {
                    gpui_rgba(theme.accent, 0.20)
                } else {
                    gpui_rgba(theme.foreground, 0.0)
                };
                let fg = if selected {
                    gpui_rgb(theme.accent)
                } else {
                    gpui_rgb(theme.foreground)
                };
                div()
                    .id(gpui::SharedString::from(format!("tab-{}", tab as usize)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(6.0))
                    .bg(bg)
                    .hover(|s| s.bg(gpui_rgba(theme.foreground, 0.08)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = tab;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(fg)
                            .child(tab.label()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child(tab.key_hint()),
                    )
            }))
            .child(div().flex_1())
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(gpui_rgb(theme.border))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child(format!("Samples: {}", self.accumulator.samples)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child("? Shortcuts · Q Quit"),
                    ),
            );

        let topbar = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .px_4()
            .py_2p5()
            .bg(gpui_rgb(theme.surface))
            .border_b_1()
            .border_color(gpui_rgb(theme.border))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_rgb(theme.foreground))
                            .child(active.label()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child(format!(
                                "{} · {} · up {}",
                                self.snapshot.system.model,
                                self.snapshot.system.kernel,
                                format::uptime(self.snapshot.system.uptime_secs)
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .bg(gpui_rgba(theme.yellow, 0.18))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_rgb(theme.yellow))
                            .child(format!("{:.1} W", sys_power)),
                    )
                    .child(
                        div()
                            .id("unit-btn")
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .bg(gpui_rgba(theme.foreground, 0.10))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.fahrenheit = !this.fahrenheit;
                                cx.notify();
                            }))
                            .text_xs()
                            .text_color(gpui_rgb(theme.foreground))
                            .child(if self.fahrenheit { "°F" } else { "°C" }),
                    )
                    .child(
                        div()
                            .id("pause-btn")
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .bg(if self.paused {
                                gpui_rgba(theme.red, 0.22)
                            } else {
                                gpui_rgba(theme.green, 0.18)
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.paused = !this.paused;
                                cx.notify();
                            }))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_rgb(if self.paused { theme.red } else { theme.green }))
                            .child(if self.paused { "Paused" } else { "Live" }),
                    ),
            );

        let body = match active {
            ModuleTab::Overview => {
                views::render_overview(&self.snapshot, &self.accumulator, &theme, self.fahrenheit)
            }
            ModuleTab::Cpu => views::render_cpu(&self.snapshot, &self.accumulator, &theme),
            ModuleTab::Gpu => {
                views::render_gpu(&self.snapshot, &self.accumulator, &theme, self.fahrenheit)
            }
            ModuleTab::Ram => views::render_ram(&self.snapshot, &self.accumulator, &theme),
            ModuleTab::Disk => {
                views::render_disk(&self.snapshot, &self.accumulator, &theme, self.fahrenheit)
            }
            ModuleTab::Network => views::render_network(&self.snapshot, &self.accumulator, &theme),
            ModuleTab::Battery => {
                let bat_view = views::render_battery(
                    &self.snapshot,
                    &self.accumulator,
                    &theme,
                    self.fahrenheit,
                );
                let cur_end = self.snapshot.battery.charge_end_threshold.unwrap_or(100);
                let limit_bar = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded(px(8.0))
                    .bg(gpui_rgb(theme.surface))
                    .border_1()
                    .border_color(gpui_rgb(theme.border))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_rgb(theme.muted))
                                    .child(
                                        "SMC Battery Charge Limit (omarchy-battery-charge-limit)",
                                    ),
                            )
                            .child(
                                div().flex().flex_row().gap_2().children(
                                    [(80u8, "80% Preserve"), (100u8, "100% Full")]
                                        .into_iter()
                                        .map(|(lim, label)| {
                                            let active_btn = cur_end == u32::from(lim);
                                            div()
                                                .id(gpui::SharedString::from(format!(
                                                    "charge-limit-{lim}"
                                                )))
                                                .px_3()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(if active_btn {
                                                    gpui_rgba(theme.accent, 0.24)
                                                } else {
                                                    gpui_rgba(theme.foreground, 0.08)
                                                })
                                                .border_1()
                                                .border_color(if active_btn {
                                                    gpui_rgb(theme.accent)
                                                } else {
                                                    gpui_rgb(theme.border)
                                                })
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.apply_charge_limit(lim, cx);
                                                }))
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(gpui_rgb(if active_btn {
                                                    theme.accent
                                                } else {
                                                    theme.foreground
                                                }))
                                                .child(label)
                                        }),
                                ),
                            ),
                    )
                    .children(self.control_message.as_ref().map(|(msg, is_err)| {
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(if *is_err { theme.red } else { theme.green }))
                            .child(msg.clone())
                    }));
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .child(bat_view)
                    .child(limit_bar)
                    .into_any_element()
            }
            ModuleTab::Sensors => {
                let sensors_view = views::render_sensors(
                    &self.snapshot,
                    &self.accumulator,
                    &theme,
                    self.fahrenheit,
                );
                let fc = &self.snapshot.sensors.fan_control;
                let (min_rpm, max_rpm) = self
                    .snapshot
                    .sensors
                    .fans
                    .first()
                    .map(|f| (f.min_rpm, f.max_rpm))
                    .unwrap_or((1200, 7200));

                let fan_ctrl_card = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded(px(8.0))
                    .bg(gpui_rgb(theme.surface))
                    .border_1()
                    .border_color(gpui_rgb(theme.border))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_rgb(theme.muted))
                                    .child("Manual Fan Control (macsmc_hwmon)"),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(4.0))
                                    .bg(if fc.supported {
                                        gpui_rgba(theme.green, 0.20)
                                    } else {
                                        gpui_rgba(theme.yellow, 0.18)
                                    })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_rgb(if fc.supported {
                                        theme.green
                                    } else {
                                        theme.yellow
                                    }))
                                    .child(if fc.supported {
                                        "Unlocked"
                                    } else {
                                        "Read-Only DTB"
                                    }),
                            ),
                    )
                    .child(
                        div().flex().flex_row().gap_2().w_full().children(
                            [
                                (FanPreset::Auto, "Auto".to_string()),
                                (
                                    FanPreset::Percent(25),
                                    format!(
                                        "25% · {}",
                                        FanPreset::Percent(25).target_rpm(min_rpm, max_rpm)
                                    ),
                                ),
                                (
                                    FanPreset::Percent(50),
                                    format!(
                                        "50% · {}",
                                        FanPreset::Percent(50).target_rpm(min_rpm, max_rpm)
                                    ),
                                ),
                                (
                                    FanPreset::Percent(80),
                                    format!(
                                        "80% · {}",
                                        FanPreset::Percent(80).target_rpm(min_rpm, max_rpm)
                                    ),
                                ),
                                (
                                    FanPreset::Max,
                                    format!(
                                        "Max · {}",
                                        FanPreset::Max.target_rpm(min_rpm, max_rpm)
                                    ),
                                ),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(idx, (preset, label))| {
                                let selected = self.active_fan_preset == Some(preset);
                                div()
                                    .id(gpui::SharedString::from(format!("fan-preset-{idx}")))
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .py_1p5()
                                    .px_2()
                                    .rounded(px(6.0))
                                    .bg(if selected {
                                        gpui_rgba(theme.accent, 0.24)
                                    } else {
                                        gpui_rgba(theme.foreground, 0.08)
                                    })
                                    .border_1()
                                    .border_color(if selected {
                                        gpui_rgb(theme.accent)
                                    } else {
                                        gpui_rgb(theme.border)
                                    })
                                    .hover(|s| s.bg(gpui_rgba(theme.accent, 0.16)))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_fan(preset, cx);
                                    }))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_rgb(if selected {
                                        theme.accent
                                    } else {
                                        theme.foreground
                                    }))
                                    .child(label)
                            }),
                        ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(theme.muted))
                            .child(fc.reason.clone()),
                    )
                    .children(self.control_message.as_ref().map(|(msg, is_err)| {
                        div()
                            .text_xs()
                            .text_color(gpui_rgb(if *is_err { theme.red } else { theme.green }))
                            .child(msg.clone())
                    }));

                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .child(fan_ctrl_card)
                    .child(sensors_view)
                    .into_any_element()
            }
            ModuleTab::Bluetooth => views::render_bluetooth(&self.snapshot, &theme),
            ModuleTab::Clock => views::render_clock(&self.snapshot, &theme),
        };

        let main_pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .child(topbar)
            .child(
                div()
                    .id("content-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_4()
                    .child(body),
            );

        let help_overlay = if self.show_help {
            Some(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui_rgba(theme.background, 0.78))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(380.0))
                            .p_5()
                            .rounded(px(10.0))
                            .bg(gpui_rgb(theme.surface))
                            .border_1()
                            .border_color(gpui_rgb(theme.accent))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_rgb(theme.accent))
                                    .pb_1()
                                    .child("Keyboard Shortcuts"),
                            )
                            .children(
                                [
                                    ("0 – 9", "Switch directly to Overview or module"),
                                    ("Tab / Shift+Tab", "Next / previous module"),
                                    ("J / K", "Next / previous module"),
                                    ("Space", "Pause or resume live telemetry"),
                                    ("U", "Toggle °C / °F temperature units"),
                                    ("R", "Force sample & reload Omarchy theme"),
                                    ("?", "Show or hide shortcuts"),
                                    ("Q / Esc", "Close overlay or quit"),
                                ]
                                .into_iter()
                                .map(|(k, desc)| {
                                    div()
                                        .flex()
                                        .flex_row()
                                        .justify_between()
                                        .gap_3()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(gpui_rgb(theme.accent))
                                                .child(k),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(gpui_rgb(theme.foreground))
                                                .child(desc),
                                        )
                                }),
                            ),
                    ),
            )
        } else {
            None
        };

        div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(gpui_rgb(theme.background))
            .text_color(gpui_rgb(theme.foreground))
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &QuitApp, window, cx| {
                if this.show_help {
                    this.show_help = false;
                    cx.notify();
                } else {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                this.active_tab = this.active_tab.next();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                this.active_tab = this.active_tab.prev();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TogglePause, _, cx| {
                this.paused = !this.paused;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleTempUnit, _, cx| {
                this.fahrenheit = !this.fahrenheit;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleHelp, _, cx| {
                this.show_help = !this.show_help;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &RefreshNow, _, cx| {
                this.force_refresh(cx);
            }))
            .on_action(cx.listener(|this, _: &SelectTab0, _, cx| {
                this.active_tab = ModuleTab::Overview;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab1, _, cx| {
                this.active_tab = ModuleTab::Cpu;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab2, _, cx| {
                this.active_tab = ModuleTab::Gpu;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab3, _, cx| {
                this.active_tab = ModuleTab::Ram;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab4, _, cx| {
                this.active_tab = ModuleTab::Disk;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab5, _, cx| {
                this.active_tab = ModuleTab::Network;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab6, _, cx| {
                this.active_tab = ModuleTab::Battery;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab7, _, cx| {
                this.active_tab = ModuleTab::Sensors;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab8, _, cx| {
                this.active_tab = ModuleTab::Bluetooth;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTab9, _, cx| {
                this.active_tab = ModuleTab::Clock;
                cx.notify();
            }))
            .child(sidebar)
            .child(main_pane)
            .children(help_overlay)
    }
}

fn main() {
    // Support quick CLI checks without opening a display window
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("omarchy-stats {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--verify") {
        let report = stats_core::run_live_verification(4, 350);
        for item in &report.checks {
            println!("[{:4}] {:14} {}", item.status, item.module, item.detail);
        }
        if !report.passed() {
            std::process::exit(1);
        }
        return;
    }

    let mut initial_tab = ModuleTab::Overview;
    let mut i = 0;
    while i < args.len() {
        if (args[i] == "--tab" || args[i] == "-t") && i + 1 < args.len() {
            initial_tab = match args[i + 1].to_ascii_lowercase().as_str() {
                "0" | "overview" => ModuleTab::Overview,
                "1" | "cpu" => ModuleTab::Cpu,
                "2" | "gpu" => ModuleTab::Gpu,
                "3" | "ram" | "memory" => ModuleTab::Ram,
                "4" | "disk" => ModuleTab::Disk,
                "5" | "net" | "network" => ModuleTab::Network,
                "6" | "bat" | "battery" => ModuleTab::Battery,
                "7" | "sensors" | "fan" => ModuleTab::Sensors,
                "8" | "bt" | "bluetooth" => ModuleTab::Bluetooth,
                "9" | "clock" => ModuleTab::Clock,
                _ => ModuleTab::Overview,
            };
            i += 2;
        } else {
            i += 1;
        }
    }

    application().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("q", QuitApp, None),
            KeyBinding::new("escape", QuitApp, None),
            KeyBinding::new("ctrl-q", QuitApp, None),
            KeyBinding::new("tab", NextTab, None),
            KeyBinding::new("j", NextTab, None),
            KeyBinding::new("shift-tab", PrevTab, None),
            KeyBinding::new("k", PrevTab, None),
            KeyBinding::new("space", TogglePause, None),
            KeyBinding::new("u", ToggleTempUnit, None),
            KeyBinding::new("r", RefreshNow, None),
            KeyBinding::new("?", ToggleHelp, None),
            KeyBinding::new("shift-/", ToggleHelp, None),
            KeyBinding::new("0", SelectTab0, None),
            KeyBinding::new("1", SelectTab1, None),
            KeyBinding::new("2", SelectTab2, None),
            KeyBinding::new("3", SelectTab3, None),
            KeyBinding::new("4", SelectTab4, None),
            KeyBinding::new("5", SelectTab5, None),
            KeyBinding::new("6", SelectTab6, None),
            KeyBinding::new("7", SelectTab7, None),
            KeyBinding::new("8", SelectTab8, None),
            KeyBinding::new("9", SelectTab9, None),
        ]);

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1100.0), px(720.0)), cx);
        let task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                app_id: Some("omarchy-stats".to_string()),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| StatsDashboard::new(initial_tab, window, cx)),
        );
        cx.spawn(async move |cx| {
            if let Err(err) = task.await {
                eprintln!("omarchy-stats: open_window failed: {err:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();

        cx.activate(true);
    });
}
