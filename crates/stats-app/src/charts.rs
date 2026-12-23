use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Div, FontWeight, PathBuilder, Pixels, Rgba, canvas, div, point, prelude::*,
    px, rgb,
};
use stats_core::accumulator::HistoryRange;
use stats_core::clock::format_timestamp_local;
use stats_core::theme::{OmarchyTheme, RgbColor};

use crate::format::{ChartUnit, chart_axis_val, chart_val};

/// Monospace family for tabular numeric alignment (no jitter across live ticks).
pub const MONO_FONT: &str = "JetBrainsMono Nerd Font";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutTier {
    Wide,   // >= 940px
    Medium, // 680..940px
    Narrow, // < 680px
}

impl LayoutTier {
    pub fn from_width(width_px: f32) -> Self {
        if width_px >= 940.0 {
            Self::Wide
        } else if width_px >= 680.0 {
            Self::Medium
        } else {
            Self::Narrow
        }
    }
}

pub fn gpui_rgb(c: RgbColor) -> Rgba {
    rgb(c.to_u32())
}

pub fn gpui_rgba(c: RgbColor, alpha: f32) -> Rgba {
    let mut r = rgb(c.to_u32());
    r.a = alpha;
    r
}

pub fn hairline_border(theme: &OmarchyTheme) -> Rgba {
    if theme.light {
        gpui_rgba(theme.border, 0.90)
    } else {
        gpui_rgba(theme.border, 0.65)
    }
}

/// Clean, low-chrome panel container.
pub fn card(theme: &OmarchyTheme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3p5()
        .rounded(px(10.0))
        .bg(gpui_rgb(theme.surface))
        .border_1()
        .border_color(hairline_border(theme))
}

pub fn section_title(theme: &OmarchyTheme, title: &str) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui_rgb(theme.muted))
        .child(title.to_ascii_uppercase())
}

pub struct KpiItem {
    pub label: &'static str,
    pub value: String,
    pub sub: Option<String>,
    pub color: RgbColor,
}

/// Unified KPI strip (replaces repetitive bordered stat_tile boxes with hairline dividers).
pub fn kpi_strip(theme: &OmarchyTheme, items: Vec<KpiItem>, tier: LayoutTier) -> Div {
    let per_row = match tier {
        LayoutTier::Wide => items.len().max(1),
        LayoutTier::Medium => 3,
        LayoutTier::Narrow => 2,
    };

    let mut container = div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(10.0))
        .bg(gpui_rgb(theme.surface))
        .border_1()
        .border_color(hairline_border(theme))
        .overflow_hidden();

    let total_rows = items.len().div_ceil(per_row);
    for (row_idx, chunk) in items.chunks(per_row).enumerate() {
        let mut row = div().flex().flex_row().w_full();
        if row_idx + 1 < total_rows {
            row = row.border_b_1().border_color(hairline_border(theme));
        }
        for (col_idx, item) in chunk.iter().enumerate() {
            let mut cell = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .px_3p5()
                .py_2p5();
            if col_idx > 0 {
                cell = cell.border_l_1().border_color(hairline_border(theme));
            }
            cell = cell
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui_rgb(theme.muted))
                        .truncate()
                        .child(item.label),
                )
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_rgb(item.color))
                        .truncate()
                        .child(item.value.clone()),
                );
            if let Some(ref sub) = item.sub {
                cell = cell.child(
                    div()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .text_color(gpui_rgb(theme.muted))
                        .truncate()
                        .child(sub.clone()),
                );
            }
            row = row.child(cell);
        }
        container = container.child(row);
    }

    container
}

pub fn kv_row(
    theme: &OmarchyTheme,
    key: impl Into<String>,
    val: impl Into<String>,
    accent: bool,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .py(px(2.5))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child(key.into()),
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
                .child(val.into()),
        )
}

pub fn metric_bar(theme: &OmarchyTheme, pct: f64, fill: RgbColor, height_px: f32) -> Div {
    let clamped = (pct.clamp(0.0, 100.0) / 100.0) as f32;
    let track = if theme.light {
        gpui_rgba(theme.foreground, 0.10)
    } else {
        gpui_rgba(theme.foreground, 0.11)
    };
    div()
        .w_full()
        .h(px(height_px))
        .rounded(px(height_px / 2.0))
        .bg(track)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(clamped))
                .rounded(px(height_px / 2.0))
                .bg(gpui_rgb(fill)),
        )
}

#[derive(Debug, Clone)]
pub struct ChartSeries {
    pub label: String,
    pub values: Vec<Option<f64>>,
    pub color: RgbColor,
    pub fill: bool,
}

/// Compact smooth sparkline for Overview cards with subtle peak/avg micro-callout.
pub fn mini_sparkline(
    theme: &OmarchyTheme,
    series: Vec<ChartSeries>,
    fixed_max: Option<f64>,
    unit: ChartUnit,
    fahrenheit: bool,
    height_px: f32,
) -> AnyElement {
    let grid = gpui_rgba(theme.foreground, if theme.light { 0.10 } else { 0.09 });
    let bg = gpui_rgba(theme.foreground, if theme.light { 0.03 } else { 0.035 });

    let primary_stats = series.first().map(|s| {
        let mut mn = f64::INFINITY;
        let mut mx = f64::NEG_INFINITY;
        let mut sum = 0.0;
        let mut cnt = 0usize;
        for v in s.values.iter().flatten() {
            mn = mn.min(*v);
            mx = mx.max(*v);
            sum += *v;
            cnt += 1;
        }
        if cnt > 0 {
            Some((mn, sum / cnt as f64, mx))
        } else {
            None
        }
    });

    let max_val = compute_max(&series, fixed_max);
    let draw_series = series;

    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .child(
            div()
                .w_full()
                .h(px(height_px))
                .rounded(px(6.0))
                .bg(bg)
                .overflow_hidden()
                .child(
                    canvas(
                        move |_, _, _| {},
                        move |bounds, _, window, _| {
                            paint_series_canvas(bounds, &draw_series, max_val, grid, None, window);
                        },
                    )
                    .size_full(),
                ),
        )
        .children(primary_stats.flatten().map(|(mn, avg, mx)| {
            div()
                .flex()
                .flex_row()
                .justify_between()
                .font_family(MONO_FONT)
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child(format!("min {}", chart_axis_val(mn, unit, fahrenheit)))
                .child(format!("avg {}", chart_axis_val(avg, unit, fahrenheit)))
                .child(format!("max {}", chart_axis_val(mx, unit, fahrenheit)))
        }))
        .into_any_element()
}

/// Full interactive multi-series chart for module deep-dive views:
/// - Smooth Catmull-Rom / quadratic spline curves + gap awareness (`Option<f64>`)
/// - Y-axis labels (max / mid / 0) + X-axis timestamps (`HH:mm:ss` or `HH:mm`)
/// - Color-coded multi-series legend + live Min / Avg / Peak callouts
/// - Hover crosshair + exact per-series readout tooltip
#[allow(clippy::too_many_arguments)]
pub fn rich_chart(
    theme: &OmarchyTheme,
    chart_id: &'static str,
    series: Vec<ChartSeries>,
    timestamps_ms: Vec<u64>,
    range: HistoryRange,
    fixed_max: Option<f64>,
    unit: ChartUnit,
    fahrenheit: bool,
    height_px: f32,
    hover_t: Option<f32>,
    on_hover_change: impl Fn(Option<f32>, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let max_val = compute_max(&series, fixed_max);
    let len = series.iter().map(|s| s.values.len()).max().unwrap_or(0);

    let hover_idx = hover_t.and_then(|t| {
        if len >= 2 {
            let idx = (t.clamp(0.0, 1.0) * (len - 1) as f32).round() as usize;
            Some(idx.min(len - 1))
        } else {
            None
        }
    });

    // Header: series legends on the left, either hovered readout OR min/avg/peak on the right
    let legend = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .children(series.iter().map(|s| {
            let val_str = hover_idx
                .and_then(|idx| s.values.get(idx).copied().flatten())
                .or_else(|| s.values.iter().rev().find_map(|v| *v))
                .map(|v| chart_val(v, unit, fahrenheit))
                .unwrap_or_else(|| "—".to_string());
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(8.0))
                        .h(px(8.0))
                        .rounded(px(4.0))
                        .bg(gpui_rgb(s.color)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui_rgb(theme.muted))
                        .child(s.label.clone()),
                )
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_rgb(s.color))
                        .child(val_str),
                )
        }));

    let with_secs = range == HistoryRange::Live;
    let right_callout = if let Some(idx) = hover_idx {
        let ts_label = timestamps_ms
            .get(idx)
            .copied()
            .filter(|&t| t > 0)
            .map(|t| format_timestamp_local(t, with_secs))
            .unwrap_or_else(|| format!("#{}", idx + 1));
        div()
            .px_2()
            .py_0p5()
            .rounded(px(4.0))
            .bg(gpui_rgba(theme.accent, 0.16))
            .font_family(MONO_FONT)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui_rgb(theme.accent))
            .child(format!("@ {ts_label}"))
    } else {
        let summary = series
            .first()
            .map(|s| {
                let mut mn = f64::INFINITY;
                let mut mx = f64::NEG_INFINITY;
                let mut sum = 0.0;
                let mut cnt = 0usize;
                for v in s.values.iter().flatten() {
                    mn = mn.min(*v);
                    mx = mx.max(*v);
                    sum += *v;
                    cnt += 1;
                }
                if cnt > 0 {
                    format!(
                        "min {} · avg {} · peak {}",
                        chart_axis_val(mn, unit, fahrenheit),
                        chart_axis_val(sum / cnt as f64, unit, fahrenheit),
                        chart_axis_val(mx, unit, fahrenheit)
                    )
                } else {
                    "No recorded data for this range yet".to_string()
                }
            })
            .unwrap_or_default();
        div()
            .font_family(MONO_FONT)
            .text_xs()
            .text_color(gpui_rgb(theme.muted))
            .child(summary)
    };

    // X-axis tick labels (start, mid, end)
    let x_labels = if !timestamps_ms.is_empty() {
        let first = timestamps_ms.first().copied().unwrap_or(0);
        let mid = timestamps_ms[timestamps_ms.len() / 2];
        let last = timestamps_ms.last().copied().unwrap_or(0);
        (
            format_timestamp_local(first, with_secs),
            format_timestamp_local(mid, with_secs),
            format_timestamp_local(last, with_secs),
        )
    } else {
        ("—".to_string(), "—".to_string(), "now".to_string())
    };

    let grid = gpui_rgba(theme.foreground, if theme.light { 0.11 } else { 0.10 });
    let bg = gpui_rgba(theme.foreground, if theme.light { 0.025 } else { 0.03 });
    let crosshair_col = gpui_rgba(theme.accent, 0.72);
    let hover_bounds: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
    let hover_bounds_paint = Rc::clone(&hover_bounds);
    let hover_cb = Rc::new(on_hover_change);
    let hover_cb_move = Rc::clone(&hover_cb);
    let hover_cb_leave = Rc::clone(&hover_cb);

    let y_axis = div()
        .flex()
        .flex_col()
        .justify_between()
        .items_end()
        .w(px(46.0))
        .h(px(height_px))
        .pr_1p5()
        .font_family(MONO_FONT)
        .text_xs()
        .text_color(gpui_rgb(theme.muted))
        .child(chart_axis_val(max_val, unit, fahrenheit))
        .child(chart_axis_val(max_val * 0.5, unit, fahrenheit))
        .child(chart_axis_val(0.0, unit, fahrenheit));

    let plot_area = div()
        .id(chart_id)
        .flex_1()
        .h(px(height_px))
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_color(hairline_border(theme))
        .overflow_hidden()
        .on_mouse_move(move |ev: &gpui::MouseMoveEvent, window, cx| {
            if let Some(b) = *hover_bounds.borrow() {
                let w: f32 = b.size.width.into();
                let ox: f32 = b.origin.x.into();
                let mx: f32 = ev.position.x.into();
                if w > 1.0 {
                    let t = ((mx - ox) / w).clamp(0.0, 1.0);
                    hover_cb_move(Some(t), window, cx);
                }
            }
        })
        .on_hover(move |hovered, window, cx| {
            if !hovered {
                hover_cb_leave(None, window, cx);
            }
        })
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    *hover_bounds_paint.borrow_mut() = Some(bounds);
                    paint_series_canvas(
                        bounds,
                        &series,
                        max_val,
                        grid,
                        hover_idx.map(|i| (i, crosshair_col)),
                        window,
                    );
                },
            )
            .size_full(),
        );

    card(theme)
        .w_full()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(legend)
                .child(right_callout),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_stretch()
                .w_full()
                .child(y_axis)
                .child(plot_area),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .pl(px(46.0))
                .font_family(MONO_FONT)
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child(x_labels.0)
                .child(x_labels.1)
                .child(x_labels.2),
        )
        .into_any_element()
}

fn compute_max(series: &[ChartSeries], fixed_max: Option<f64>) -> f64 {
    if let Some(m) = fixed_max
        && m > 0.0
    {
        return m;
    }
    let mut peak = 1.0_f64;
    for s in series {
        for v in s.values.iter().flatten() {
            if *v > peak {
                peak = *v;
            }
        }
    }
    peak * 1.15
}

fn paint_series_canvas(
    bounds: Bounds<Pixels>,
    series: &[ChartSeries],
    max_val: f64,
    grid: Rgba,
    hover: Option<(usize, Rgba)>,
    window: &mut gpui::Window,
) {
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();
    if w <= 4.0 || h <= 4.0 {
        return;
    }

    // Quarter & half horizontal grid guides
    for frac in [0.25_f32, 0.5, 0.75] {
        let mut line = PathBuilder::stroke(px(1.0));
        line.move_to(point(px(ox), px(oy + h * frac)));
        line.line_to(point(px(ox + w), px(oy + h * frac)));
        if let Ok(p) = line.build() {
            window.paint_path(p, grid);
        }
    }

    let pad_y = 5.0_f32;
    let usable_h = (h - pad_y * 2.0).max(1.0);

    // Draw secondary series first so primary sits cleanly on top
    for (s_idx, s) in series.iter().enumerate().rev() {
        let n = s.values.len();
        if n < 2 {
            continue;
        }
        let step = w / (n - 1) as f32;
        let stroke_col = gpui_rgb(s.color);
        let fill_alpha = if s_idx == 0 { 0.17 } else { 0.09 };
        let fill_col = gpui_rgba(s.color, fill_alpha);

        // Split into contiguous non-None runs so historical gaps stay blank
        let mut run: Vec<(f32, f32)> = Vec::new();
        let flush_run = |pts: &[(f32, f32)], window: &mut gpui::Window| {
            if pts.len() < 2 {
                if let Some(&(px0, py0)) = pts.first() {
                    draw_dot(window, px0, py0, 2.2, stroke_col);
                }
                return;
            }
            let mut stroke = PathBuilder::stroke(px(if s_idx == 0 { 2.0 } else { 1.5 }));
            let mut fill = PathBuilder::fill();

            stroke.move_to(point(px(pts[0].0), px(pts[0].1)));
            fill.move_to(point(px(pts[0].0), px(oy + h)));
            fill.line_to(point(px(pts[0].0), px(pts[0].1)));

            // Smooth quadratic midpoint interpolation
            for i in 1..pts.len() {
                let prev = pts[i - 1];
                let curr = pts[i];
                let mid_x = (prev.0 + curr.0) * 0.5;
                let mid_y = (prev.1 + curr.1) * 0.5;
                let ctrl = point(px(prev.0), px(prev.1));
                let mid = point(px(mid_x), px(mid_y));
                stroke.curve_to(mid, ctrl);
                fill.curve_to(mid, ctrl);
            }
            let last = pts[pts.len() - 1];
            stroke.line_to(point(px(last.0), px(last.1)));
            fill.line_to(point(px(last.0), px(last.1)));
            fill.line_to(point(px(last.0), px(oy + h)));
            fill.close();

            if s.fill
                && let Ok(fp) = fill.build()
            {
                window.paint_path(fp, fill_col);
            }
            if let Ok(sp) = stroke.build() {
                window.paint_path(sp, stroke_col);
            }
        };

        for (i, opt_v) in s.values.iter().enumerate() {
            if let Some(v) = opt_v {
                let x = ox + i as f32 * step;
                let norm = (*v / max_val).clamp(0.0, 1.0) as f32;
                let y = oy + h - pad_y - norm * usable_h;
                run.push((x, y));
            } else if !run.is_empty() {
                flush_run(&run, window);
                run.clear();
            }
        }
        if !run.is_empty() {
            flush_run(&run, window);
        }
    }

    // Hover crosshair & sample markers
    if let Some((h_idx, cross_col)) = hover {
        let max_n = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
        if max_n >= 2 && h_idx < max_n {
            let x = ox + (h_idx as f32 / (max_n - 1) as f32) * w;
            let mut vline = PathBuilder::stroke(px(1.2));
            vline.move_to(point(px(x), px(oy)));
            vline.line_to(point(px(x), px(oy + h)));
            if let Ok(p) = vline.build() {
                window.paint_path(p, cross_col);
            }

            for s in series {
                if let Some(Some(v)) = s.values.get(h_idx) {
                    let norm = (*v / max_val).clamp(0.0, 1.0) as f32;
                    let y = oy + h - pad_y - norm * usable_h;
                    draw_dot(window, x, y, 4.0, gpui_rgba(s.color, 0.28));
                    draw_dot(window, x, y, 2.5, gpui_rgb(s.color));
                }
            }
        }
    }
}

fn draw_dot(window: &mut gpui::Window, cx: f32, cy: f32, r: f32, col: Rgba) {
    let mut path = PathBuilder::fill();
    path.move_to(point(px(cx), px(cy - r)));
    path.curve_to(point(px(cx + r), px(cy)), point(px(cx + r), px(cy - r)));
    path.curve_to(point(px(cx), px(cy + r)), point(px(cx + r), px(cy + r)));
    path.curve_to(point(px(cx - r), px(cy)), point(px(cx - r), px(cy + r)));
    path.curve_to(point(px(cx), px(cy - r)), point(px(cx - r), px(cy - r)));
    path.close();
    if let Ok(p) = path.build() {
        window.paint_path(p, col);
    }
}
