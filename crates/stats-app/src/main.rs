mod charts;
mod format;
mod views;

use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyBinding, KeyDownEvent, SharedString, Window,
    WindowBounds, WindowOptions, actions, div, prelude::*, px, size,
};
use gpui_platform::application;
use stats_core::CollectorEngine;
use stats_core::accumulator::{HistoryAccumulator, HistoryRange, PersistentHistory};
use stats_core::config::{AppConfig, ConnectivityMode};
use stats_core::fan_control::{FanPreset, apply_battery_charge_limit, apply_fan_preset};
use stats_core::notifications::{ActiveAlert, NotificationManager};
use stats_core::schema::TelemetrySnapshot;
use stats_core::theme::OmarchyTheme;

use crate::charts::{LayoutTier, MONO_FONT, gpui_rgb, gpui_rgba, hairline_border, section_title};
use crate::views::{ModuleTab, ProcSortCol, SensorCategory, TableSort, ViewCallbacks, ViewContext};

actions!(
    stats_app,
    [
        QuitApp,
        NextTab,
        PrevTab,
        TogglePause,
        ToggleTempUnit,
        ToggleHelp,
        ToggleSettings,
        FocusSensorSearch,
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
    history: PersistentHistory,
    config: AppConfig,
    notifications: NotificationManager,
    active_alerts: Vec<ActiveAlert>,
    theme: OmarchyTheme,
    theme_override: Option<String>,
    active_tab: ModuleTab,
    paused: bool,
    fahrenheit: bool,
    show_help: bool,
    show_settings: bool,
    tick_count: u64,
    active_fan_preset: Option<FanPreset>,
    control_message: Option<(String, bool)>,
    chart_hover_t: Option<f32>,
    cpu_sort: TableSort,
    gpu_sort: TableSort,
    ram_sort: TableSort,
    disk_sort: TableSort,
    sensor_category: SensorCategory,
    sensor_query: String,
    sensor_search_focused: bool,
}

impl StatsDashboard {
    fn new(
        initial_tab: ModuleTab,
        theme_override: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = AppConfig::load();
        let mut engine = CollectorEngine::new();
        engine.set_connectivity_config(config.connectivity.clone());

        let _ = engine.sample();
        std::thread::sleep(Duration::from_millis(80));
        let initial = engine.sample();

        let mut accumulator = HistoryAccumulator::new(60);
        accumulator.record(&initial);

        let mut history = PersistentHistory::open_default();
        history.record(&initial);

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
                    app.history.record(&app.snapshot);
                    app.tick_count += 1;

                    // Pick up minute buckets written by stats-probe & reload live Omarchy theme
                    if app.tick_count.is_multiple_of(3) {
                        if app.theme_override.is_none() {
                            app.theme = OmarchyTheme::load_live();
                        }
                        app.history.reload_if_changed();
                    }

                    // Evaluate threshold notifications (async-safe, fires only on transition)
                    app.active_alerts = app
                        .notifications
                        .evaluate(&app.snapshot, &app.config.notifications);

                    cx.notify();
                });

                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        let theme = theme_override
            .as_deref()
            .and_then(OmarchyTheme::load_named)
            .unwrap_or_else(OmarchyTheme::load_live);

        Self {
            focus_handle,
            collector,
            snapshot: initial,
            accumulator,
            history,
            config,
            notifications: NotificationManager::default(),
            active_alerts: Vec::new(),
            theme,
            theme_override,
            active_tab: initial_tab,
            paused: false,
            fahrenheit: false,
            show_help: false,
            show_settings: false,
            tick_count: 1,
            active_fan_preset: None,
            control_message: None,
            chart_hover_t: None,
            cpu_sort: TableSort::new(ProcSortCol::Primary, true),
            gpu_sort: TableSort::new(ProcSortCol::Primary, true),
            ram_sort: TableSort::new(ProcSortCol::Primary, true),
            disk_sort: TableSort::new(ProcSortCol::Primary, true),
            sensor_category: SensorCategory::All,
            sensor_query: String::new(),
            sensor_search_focused: false,
        }
    }

    fn save_config(&self) {
        let _ = self.config.save();
    }

    fn switch_tab(&mut self, tab: ModuleTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        self.chart_hover_t = None;
        self.sensor_search_focused = false;
        cx.notify();
    }

    fn sync_connectivity_to_collector(&self) {
        if let Ok(mut guard) = self.collector.lock() {
            guard
                .engine
                .set_connectivity_config(self.config.connectivity.clone());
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
            self.history.record(&self.snapshot);
        }
        self.history.reload_if_changed();
        if let Some(ref ov) = self.theme_override {
            if let Some(t) = OmarchyTheme::load_named(ov) {
                self.theme = t;
            }
        } else {
            self.theme = OmarchyTheme::load_live();
        }
        cx.notify();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.sensor_search_focused || self.active_tab != ModuleTab::Sensors {
            return;
        }
        let key = ev.keystroke.key.as_str();
        if key == "escape" || key == "enter" {
            self.sensor_search_focused = false;
            cx.notify();
            return;
        }
        if key == "backspace" {
            self.sensor_query.pop();
            cx.notify();
            return;
        }
        if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
            if let Some(ref ch) = ev.keystroke.key_char {
                if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                    self.sensor_query.push_str(ch);
                    cx.notify();
                }
            } else if key.len() == 1 {
                self.sensor_query.push_str(key);
                cx.notify();
            }
        }
    }

    fn shutdown_cleanup(&mut self) {
        self.history.flush();
        self.notifications.will_terminate();
        self.save_config();
    }

    fn build_callbacks(&self, cx: &mut Context<Self>) -> ViewCallbacks {
        let on_select_tab = cx.listener(|this, tab: &ModuleTab, _, cx| {
            this.switch_tab(*tab, cx);
        });
        let entity = cx.entity().clone();

        let e_tab = entity.clone();
        let e_range = entity.clone();
        let e_hover = entity.clone();
        let e_scpu = entity.clone();
        let e_sgpu = entity.clone();
        let e_sram = entity.clone();
        let e_sdisk = entity.clone();
        let e_scat = entity.clone();
        let e_pin = entity.clone();
        let e_fsearch = entity.clone();
        let e_csearch = entity.clone();
        let e_ctog = entity.clone();
        let e_cmode = entity.clone();
        let e_ctest = entity;
        let _ = on_select_tab;

        ViewCallbacks {
            on_select_tab: Rc::new(move |tab, _w, cx| {
                e_tab.update(cx, |this, cx| this.switch_tab(tab, cx));
            }),
            on_select_range: Rc::new(move |range, _w, cx| {
                e_range.update(cx, |this, cx| {
                    this.config.history_range = range;
                    this.chart_hover_t = None;
                    this.history.reload_if_changed();
                    this.save_config();
                    cx.notify();
                });
            }),
            on_hover_chart: Rc::new(move |t, _w, cx| {
                e_hover.update(cx, |this, cx| {
                    let changed = match (this.chart_hover_t, t) {
                        (Some(a), Some(b)) => (a - b).abs() > 0.004,
                        (None, None) => false,
                        _ => true,
                    };
                    if changed {
                        this.chart_hover_t = t;
                        cx.notify();
                    }
                });
            }),
            on_sort_cpu: Rc::new(move |col, _w, cx| {
                e_scpu.update(cx, |this, cx| {
                    this.cpu_sort.toggle(col);
                    cx.notify();
                });
            }),
            on_sort_gpu: Rc::new(move |col, _w, cx| {
                e_sgpu.update(cx, |this, cx| {
                    this.gpu_sort.toggle(col);
                    cx.notify();
                });
            }),
            on_sort_ram: Rc::new(move |col, _w, cx| {
                e_sram.update(cx, |this, cx| {
                    this.ram_sort.toggle(col);
                    cx.notify();
                });
            }),
            on_sort_disk: Rc::new(move |col, _w, cx| {
                e_sdisk.update(cx, |this, cx| {
                    this.disk_sort.toggle(col);
                    cx.notify();
                });
            }),
            on_sensor_category: Rc::new(move |cat, _w, cx| {
                e_scat.update(cx, |this, cx| {
                    this.sensor_category = cat;
                    cx.notify();
                });
            }),
            on_toggle_pin: Rc::new(move |key, _w, cx| {
                e_pin.update(cx, |this, cx| {
                    this.config.toggle_pinned_sensor(&key);
                    this.save_config();
                    cx.notify();
                });
            }),
            on_focus_search: Rc::new(move |focused, _w, cx| {
                e_fsearch.update(cx, |this, cx| {
                    this.sensor_search_focused = focused;
                    cx.notify();
                });
            }),
            on_clear_search: Rc::new(move |_w, cx| {
                e_csearch.update(cx, |this, cx| {
                    this.sensor_query.clear();
                    this.sensor_search_focused = false;
                    cx.notify();
                });
            }),
            on_toggle_connectivity: Rc::new(move |_w, cx| {
                e_ctog.update(cx, |this, cx| {
                    this.config.connectivity.enabled = !this.config.connectivity.enabled;
                    this.sync_connectivity_to_collector();
                    this.save_config();
                    this.force_refresh(cx);
                });
            }),
            on_set_connectivity_mode: Rc::new(move |mode, _w, cx| {
                e_cmode.update(cx, |this, cx| {
                    this.config.connectivity.mode = mode;
                    this.sync_connectivity_to_collector();
                    this.save_config();
                    this.force_refresh(cx);
                });
            }),
            on_check_connectivity_now: Rc::new(move |_w, cx| {
                e_ctest.update(cx, |this, cx| {
                    if let Ok(guard) = this.collector.lock() {
                        guard.engine.trigger_connectivity_check();
                    }
                    cx.notify();
                });
            }),
        }
    }

    fn render_settings_overlay(&self, theme: &OmarchyTheme, cx: &mut Context<Self>) -> gpui::Div {
        let ncfg = &self.config.notifications;
        let ccfg = &self.config.connectivity;

        type ThresholdSetter = Box<dyn Fn(&mut StatsDashboard, Option<f64>)>;

        let threshold_row = |id: &'static str,
                             label: &'static str,
                             val: Option<f64>,
                             unit: &'static str,
                             step: f64,
                             on_change: ThresholdSetter| {
            let dec = val.map(|v| (v - step).clamp(5.0, 105.0));
            let inc = val.map(|v| (v + step).clamp(5.0, 105.0));
            let toggle_next = if val.is_some() { None } else { Some(85.0) };
            let on_c = Rc::new(on_change);
            let on_c1 = Rc::clone(&on_c);
            let on_c2 = Rc::clone(&on_c);
            let on_c3 = Rc::clone(&on_c);
            let theme_c = theme.clone();

            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .py_1()
                .border_t_1()
                .border_color(gpui_rgba(theme_c.border, 0.35))
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui_rgb(theme_c.foreground))
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .when_some(dec, |el, next| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("th-dec-{id}")))
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(4.0))
                                    .bg(gpui_rgba(theme_c.foreground, 0.08))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        on_c1(this, Some(next));
                                        this.save_config();
                                        cx.notify();
                                    }))
                                    .font_family(MONO_FONT)
                                    .text_xs()
                                    .child("−"),
                            )
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!("th-val-{id}")))
                                .w(px(58.0))
                                .text_center()
                                .px_1p5()
                                .py_0p5()
                                .rounded(px(4.0))
                                .bg(gpui_rgb(theme_c.surface_elevated))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_c2(this, toggle_next);
                                    this.save_config();
                                    cx.notify();
                                }))
                                .font_family(MONO_FONT)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_rgb(if val.is_some() {
                                    theme_c.accent
                                } else {
                                    theme_c.muted
                                }))
                                .child(
                                    val.map(|v| format!("{v:.0}{unit}"))
                                        .unwrap_or_else(|| "Off".to_string()),
                                ),
                        )
                        .when_some(inc, |el, next| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("th-inc-{id}")))
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(4.0))
                                    .bg(gpui_rgba(theme_c.foreground, 0.08))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        on_c3(this, Some(next));
                                        this.save_config();
                                        cx.notify();
                                    }))
                                    .font_family(MONO_FONT)
                                    .text_xs()
                                    .child("+"),
                            )
                        }),
                )
        };

        div()
            .absolute()
            .inset_0()
            .bg(gpui_rgba(theme.background, 0.72))
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .child(
                div()
                    .w(px(440.0))
                    .max_w_full()
                    .p_4()
                    .rounded(px(12.0))
                    .bg(gpui_rgb(theme.surface))
                    .border_1()
                    .border_color(gpui_rgb(theme.accent))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_rgb(theme.accent))
                                    .child("Alerts & Network Settings"),
                            )
                            .child(
                                div()
                                    .id("settings-close-btn")
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(5.0))
                                    .bg(gpui_rgba(theme.foreground, 0.08))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_settings = false;
                                        cx.notify();
                                    }))
                                    .text_xs()
                                    .text_color(gpui_rgb(theme.muted))
                                    .child("Esc"),
                            ),
                    )
                    // Notifications section
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(section_title(theme, "Threshold Notifications"))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui_rgb(theme.foreground))
                                            .child("Desktop threshold alerts"),
                                    )
                                    .child(
                                        div()
                                            .id("notif-enable-toggle")
                                            .px_2p5()
                                            .py_0p5()
                                            .rounded(px(6.0))
                                            .cursor_pointer()
                                            .bg(if ncfg.enabled {
                                                gpui_rgba(theme.green, 0.22)
                                            } else {
                                                gpui_rgba(theme.foreground, 0.08)
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.config.notifications.enabled =
                                                    !this.config.notifications.enabled;
                                                this.save_config();
                                                cx.notify();
                                            }))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui_rgb(if ncfg.enabled {
                                                theme.green
                                            } else {
                                                theme.muted
                                            }))
                                            .child(if ncfg.enabled { "ON" } else { "OFF" }),
                                    ),
                            )
                            // Global option from upstream #3816
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(gpui_rgb(theme.foreground))
                                                    .child("Keep notifications after recovery"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(gpui_rgb(theme.muted))
                                                    .child(
                                                        "Do not auto-dismiss alerts once metrics return to normal",
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("notif-keep-toggle")
                                            .px_2p5()
                                            .py_0p5()
                                            .rounded(px(6.0))
                                            .cursor_pointer()
                                            .bg(if ncfg.keep_after_recovery {
                                                gpui_rgba(theme.accent, 0.24)
                                            } else {
                                                gpui_rgba(theme.foreground, 0.08)
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.config.notifications.keep_after_recovery =
                                                    !this.config.notifications.keep_after_recovery;
                                                this.save_config();
                                                cx.notify();
                                            }))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui_rgb(if ncfg.keep_after_recovery {
                                                theme.accent
                                            } else {
                                                theme.muted
                                            }))
                                            .child(if ncfg.keep_after_recovery {
                                                "Keep"
                                            } else {
                                                "Auto-clear"
                                            }),
                                    ),
                            )
                            .child(threshold_row(
                                "cpu",
                                "CPU usage threshold",
                                ncfg.cpu_threshold,
                                "%",
                                5.0,
                                Box::new(|this, v| this.config.notifications.cpu_threshold = v),
                            ))
                            .child(threshold_row(
                                "gpu",
                                "GPU usage threshold",
                                ncfg.gpu_threshold,
                                "%",
                                5.0,
                                Box::new(|this, v| this.config.notifications.gpu_threshold = v),
                            ))
                            .child(threshold_row(
                                "ram",
                                "Memory usage threshold",
                                ncfg.ram_threshold,
                                "%",
                                5.0,
                                Box::new(|this, v| this.config.notifications.ram_threshold = v),
                            ))
                            .child(threshold_row(
                                "temp",
                                "Hottest temperature threshold",
                                ncfg.temp_threshold,
                                "°C",
                                5.0,
                                Box::new(|this, v| this.config.notifications.temp_threshold = v),
                            ))
                            .child(threshold_row(
                                "bat",
                                "Low battery threshold",
                                ncfg.battery_low_threshold,
                                "%",
                                5.0,
                                Box::new(|this, v| {
                                    this.config.notifications.battery_low_threshold = v
                                }),
                            )),
                    )
                    // Network Connectivity section (upstream #3791)
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(hairline_border(theme))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(section_title(theme, "Network Connectivity Check"))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .font_family(MONO_FONT)
                                            .text_xs()
                                            .text_color(gpui_rgb(theme.muted))
                                            .child(ccfg.active_host().to_string()),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .id("set-conn-enable")
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded(px(5.0))
                                                    .cursor_pointer()
                                                    .bg(if ccfg.enabled {
                                                        gpui_rgba(theme.green, 0.22)
                                                    } else {
                                                        gpui_rgba(theme.foreground, 0.08)
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.config.connectivity.enabled =
                                                            !this.config.connectivity.enabled;
                                                        this.sync_connectivity_to_collector();
                                                        this.save_config();
                                                        this.force_refresh(cx);
                                                    }))
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(gpui_rgb(if ccfg.enabled {
                                                        theme.green
                                                    } else {
                                                        theme.muted
                                                    }))
                                                    .child(if ccfg.enabled { "ON" } else { "OFF" }),
                                            )
                                            .child(
                                                div()
                                                    .id("set-conn-mode")
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded(px(5.0))
                                                    .cursor_pointer()
                                                    .bg(gpui_rgba(theme.accent, 0.20))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.config.connectivity.mode =
                                                            match this.config.connectivity.mode {
                                                                ConnectivityMode::Http => {
                                                                    ConnectivityMode::Icmp
                                                                }
                                                                ConnectivityMode::Icmp => {
                                                                    ConnectivityMode::Http
                                                                }
                                                            };
                                                        this.sync_connectivity_to_collector();
                                                        this.save_config();
                                                        this.force_refresh(cx);
                                                    }))
                                                    .font_family(MONO_FONT)
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(gpui_rgb(theme.accent))
                                                    .child(ccfg.mode.label()),
                                            ),
                                    ),
                            ),
                    )
                    .when(!self.active_alerts.is_empty(), |el| {
                        el.child(
                            div()
                                .pt_2()
                                .border_t_1()
                                .border_color(hairline_border(theme))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(section_title(theme, "Active Alerts"))
                                .children(self.active_alerts.iter().map(|a| {
                                    div()
                                        .text_xs()
                                        .text_color(gpui_rgb(theme.red))
                                        .child(format!("• {}: {}", a.title, a.body))
                                })),
                        )
                    }),
            )
    }
}

impl Render for StatsDashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_w: f32 = window.viewport_size().width.into();
        let tier = LayoutTier::from_width(viewport_w);

        let theme = self.theme.clone();
        let active = self.active_tab;
        let sys_power = self
            .snapshot
            .sensors
            .total_power_w
            .unwrap_or_else(|| self.snapshot.battery.power_w.abs());

        let sidebar_w = match tier {
            LayoutTier::Wide => 172.0,
            LayoutTier::Medium => 140.0,
            LayoutTier::Narrow => 56.0,
        };
        let compact_rail = tier == LayoutTier::Narrow;

        let sidebar = div()
            .flex()
            .flex_col()
            .w(px(sidebar_w))
            .h_full()
            .p(px(if compact_rail { 8.0 } else { 12.0 }))
            .gap_1()
            .bg(gpui_rgb(theme.surface))
            .border_r_1()
            .border_color(hairline_border(&theme))
            .child(
                div()
                    .pb_2p5()
                    .mb_1()
                    .border_b_1()
                    .border_color(hairline_border(&theme))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_rgb(theme.accent))
                            .truncate()
                            .child(if compact_rail {
                                "Stats"
                            } else {
                                "Omarchy Stats"
                            }),
                    )
                    .when(!compact_rail, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .truncate()
                                .child(self.snapshot.system.chip.clone()),
                        )
                    }),
            )
            .children(ModuleTab::ALL.iter().map(|&tab| {
                let selected = tab == active;
                let bg = if selected {
                    gpui_rgba(theme.accent, if theme.light { 0.16 } else { 0.20 })
                } else {
                    gpui_rgba(theme.foreground, 0.0)
                };
                let fg = if selected {
                    gpui_rgb(theme.accent)
                } else {
                    gpui_rgb(theme.foreground)
                };
                div()
                    .id(SharedString::from(format!("tab-{}", tab as usize)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(if compact_rail { 6.0 } else { 10.0 }))
                    .py_1p5()
                    .rounded(px(7.0))
                    .bg(bg)
                    .hover(|s| s.bg(gpui_rgba(theme.foreground, 0.07)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_tab(tab, cx);
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(fg)
                            .truncate()
                            .child(if compact_rail {
                                tab.short_label()
                            } else {
                                tab.label()
                            }),
                    )
                    .when(!compact_rail, |el| {
                        el.child(
                            div()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(tab.key_hint()),
                        )
                    })
            }))
            .child(div().flex_1())
            .when(!compact_rail, |el| {
                el.child(
                    div()
                        .pt_2()
                        .border_t_1()
                        .border_color(hairline_border(&theme))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(format!(
                                    "{} live · {}m saved",
                                    self.accumulator.samples,
                                    self.history.bucket_count()
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child("? Keys · , Alerts"),
                        ),
                )
            });

        let alert_count = self.active_alerts.len();
        let topbar = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .px_4()
            .py_2p5()
            .bg(gpui_rgb(theme.surface))
            .border_b_1()
            .border_color(hairline_border(&theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap_2p5()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_rgb(theme.foreground))
                            .child(active.label()),
                    )
                    .when(tier != LayoutTier::Narrow, |el| {
                        el.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(gpui_rgb(theme.muted))
                                .child(format!(
                                    "{} · {} · up {}",
                                    self.snapshot.system.model,
                                    self.snapshot.system.kernel,
                                    format::uptime(self.snapshot.system.uptime_secs)
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(px(5.0))
                            .bg(gpui_rgba(
                                theme.yellow,
                                if theme.light { 0.14 } else { 0.16 },
                            ))
                            .font_family(MONO_FONT)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_rgb(theme.yellow))
                            .child(format!("{:.1} W", sys_power)),
                    )
                    .child(
                        div()
                            .id("alerts-btn")
                            .px_2()
                            .py_0p5()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if alert_count > 0 {
                                gpui_rgba(theme.red, 0.22)
                            } else if self.config.notifications.enabled {
                                gpui_rgba(theme.accent, 0.16)
                            } else {
                                gpui_rgba(theme.foreground, 0.08)
                            })
                            .hover(|s| s.bg(gpui_rgba(theme.accent, 0.24)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_settings = !this.show_settings;
                                this.show_help = false;
                                cx.notify();
                            }))
                            .font_family(MONO_FONT)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_rgb(if alert_count > 0 {
                                theme.red
                            } else if self.config.notifications.enabled {
                                theme.accent
                            } else {
                                theme.muted
                            }))
                            .child(if alert_count > 0 {
                                format!("Alerts ({alert_count})")
                            } else {
                                "Alerts".to_string()
                            }),
                    )
                    .child(
                        div()
                            .id("unit-btn")
                            .px_2()
                            .py_0p5()
                            .rounded(px(5.0))
                            .bg(gpui_rgba(theme.foreground, 0.08))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.fahrenheit = !this.fahrenheit;
                                cx.notify();
                            }))
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(gpui_rgb(theme.foreground))
                            .child(if self.fahrenheit { "°F" } else { "°C" }),
                    )
                    .child(
                        div()
                            .id("pause-btn")
                            .px_2()
                            .py_0p5()
                            .rounded(px(5.0))
                            .bg(if self.paused {
                                gpui_rgba(theme.red, 0.20)
                            } else {
                                gpui_rgba(theme.green, 0.16)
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

        let callbacks = self.build_callbacks(cx);
        let vctx = ViewContext {
            snap: &self.snapshot,
            acc: &self.accumulator,
            history: &self.history,
            config: &self.config,
            theme: &theme,
            fahrenheit: self.fahrenheit,
            tier,
            range: self.config.history_range,
            hover_t: self.chart_hover_t,
            cpu_sort: self.cpu_sort,
            gpu_sort: self.gpu_sort,
            ram_sort: self.ram_sort,
            disk_sort: self.disk_sort,
            sensor_category: self.sensor_category,
            sensor_query: &self.sensor_query,
            sensor_search_focused: self.sensor_search_focused,
            cb: callbacks,
        };

        let body = match active {
            ModuleTab::Overview => views::render_overview(&vctx),
            ModuleTab::Cpu => views::render_cpu(&vctx),
            ModuleTab::Gpu => views::render_gpu(&vctx),
            ModuleTab::Ram => views::render_ram(&vctx),
            ModuleTab::Disk => views::render_disk(&vctx),
            ModuleTab::Network => views::render_network(&vctx),
            ModuleTab::Battery => {
                let bat_view = views::render_battery(&vctx);
                let cur_end = self.snapshot.battery.charge_end_threshold.unwrap_or(100);
                let limit_bar = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3p5()
                    .rounded(px(10.0))
                    .bg(gpui_rgb(theme.surface))
                    .border_1()
                    .border_color(hairline_border(&theme))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(section_title(
                                &theme,
                                "SMC Battery Charge Limit (omarchy-battery-charge-limit)",
                            ))
                            .child(
                                div().flex().flex_row().gap_2().children(
                                    [(80u8, "80% Preserve"), (100u8, "100% Full")]
                                        .into_iter()
                                        .map(|(lim, label)| {
                                            let active_btn = cur_end == u32::from(lim);
                                            div()
                                                .id(SharedString::from(format!(
                                                    "charge-limit-{lim}"
                                                )))
                                                .px_3()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(if active_btn {
                                                    gpui_rgba(theme.accent, 0.22)
                                                } else {
                                                    gpui_rgba(theme.foreground, 0.07)
                                                })
                                                .border_1()
                                                .border_color(if active_btn {
                                                    gpui_rgb(theme.accent)
                                                } else {
                                                    hairline_border(&theme)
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
                let sensors_view = views::render_sensors(&vctx);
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
                    .p_3p5()
                    .rounded(px(10.0))
                    .bg(gpui_rgb(theme.surface))
                    .border_1()
                    .border_color(hairline_border(&theme))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(section_title(&theme, "Manual Fan Control (macsmc_hwmon)"))
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(5.0))
                                    .bg(if fc.supported {
                                        gpui_rgba(theme.green, 0.18)
                                    } else {
                                        gpui_rgba(theme.yellow, 0.16)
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
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_1p5()
                            .w_full()
                            .children(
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
                                        .id(SharedString::from(format!("fan-preset-{idx}")))
                                        .flex_1()
                                        .min_w(px(72.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .py_1p5()
                                        .px_2()
                                        .rounded(px(7.0))
                                        .bg(if selected {
                                            gpui_rgba(theme.accent, 0.22)
                                        } else {
                                            gpui_rgba(theme.foreground, 0.06)
                                        })
                                        .border_1()
                                        .border_color(if selected {
                                            gpui_rgb(theme.accent)
                                        } else {
                                            hairline_border(&theme)
                                        })
                                        .hover(|s| s.bg(gpui_rgba(theme.accent, 0.16)))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.apply_fan(preset, cx);
                                        }))
                                        .font_family(MONO_FONT)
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
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(topbar)
            .child(
                div()
                    .id("content-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p(px(if tier == LayoutTier::Narrow {
                        12.0
                    } else {
                        16.0
                    }))
                    .child(body),
            );

        let help_overlay = if self.show_help {
            Some(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui_rgba(theme.background, 0.76))
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .child(
                        div()
                            .w(px(400.0))
                            .max_w_full()
                            .p_5()
                            .rounded(px(12.0))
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
                                    ("0 – 9", "Switch to Overview or any module"),
                                    ("Tab / Shift+Tab", "Next / previous module"),
                                    ("J / K", "Next / previous module"),
                                    ("/", "Filter sensors (on Sensors tab)"),
                                    (",", "Open Alerts & Network settings"),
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
                                                .font_family(MONO_FONT)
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

        let settings_overlay = if self.show_settings {
            Some(self.render_settings_overlay(&theme, cx))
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
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_action(cx.listener(|this, _: &QuitApp, window, cx| {
                if this.sensor_search_focused {
                    this.sensor_search_focused = false;
                    cx.notify();
                } else if this.show_help || this.show_settings {
                    this.show_help = false;
                    this.show_settings = false;
                    cx.notify();
                } else {
                    this.shutdown_cleanup();
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(this.active_tab.next(), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(this.active_tab.prev(), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &TogglePause, _, cx| {
                if !this.sensor_search_focused {
                    this.paused = !this.paused;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleTempUnit, _, cx| {
                if !this.sensor_search_focused {
                    this.fahrenheit = !this.fahrenheit;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleHelp, _, cx| {
                if !this.sensor_search_focused {
                    this.show_help = !this.show_help;
                    this.show_settings = false;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| {
                if !this.sensor_search_focused {
                    this.show_settings = !this.show_settings;
                    this.show_help = false;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &FocusSensorSearch, _, cx| {
                if this.active_tab != ModuleTab::Sensors {
                    this.active_tab = ModuleTab::Sensors;
                }
                this.sensor_search_focused = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &RefreshNow, _, cx| {
                if !this.sensor_search_focused {
                    this.force_refresh(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab0, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Overview, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab1, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Cpu, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab2, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Gpu, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab3, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Ram, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab4, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Disk, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab5, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Network, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab6, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Battery, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab7, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Sensors, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab8, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Bluetooth, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab9, _, cx| {
                if !this.sensor_search_focused {
                    this.switch_tab(ModuleTab::Clock, cx);
                }
            }))
            .child(sidebar)
            .child(main_pane)
            .children(help_overlay)
            .children(settings_overlay)
    }
}

fn main() {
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
    let mut initial_range: Option<HistoryRange> = None;
    let mut theme_override: Option<String> = None;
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
        } else if args[i] == "--range" && i + 1 < args.len() {
            initial_range = HistoryRange::parse(&args[i + 1]);
            i += 2;
        } else if args[i] == "--theme" && i + 1 < args.len() {
            theme_override = Some(args[i + 1].clone());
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
            KeyBinding::new(",", ToggleSettings, None),
            KeyBinding::new("/", FocusSensorSearch, None),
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

        let bounds = Bounds::centered(None, size(px(1120.0), px(740.0)), cx);
        let task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                app_id: Some("omarchy-stats".to_string()),
                ..Default::default()
            },
            move |window, cx| {
                let ov = theme_override.clone();
                cx.new(|cx| {
                    let mut app = StatsDashboard::new(initial_tab, ov, window, cx);
                    if let Some(r) = initial_range {
                        app.config.history_range = r;
                    }
                    app
                })
            },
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
