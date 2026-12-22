use gpui::{AnyElement, Div, PathBuilder, Rgba, canvas, div, point, prelude::*, px, rgb};
use stats_core::theme::{OmarchyTheme, RgbColor};

pub fn gpui_rgb(c: RgbColor) -> Rgba {
    rgb(c.to_u32())
}

pub fn gpui_rgba(c: RgbColor, alpha: f32) -> Rgba {
    let mut r = rgb(c.to_u32());
    r.a = alpha;
    r
}

pub fn card(theme: &OmarchyTheme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(px(8.0))
        .bg(gpui_rgb(theme.surface))
        .border_1()
        .border_color(gpui_rgb(theme.border))
}

pub fn stat_tile(theme: &OmarchyTheme, label: &str, value: String, value_color: RgbColor) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2p5()
        .rounded(px(6.0))
        .bg(gpui_rgb(theme.surface_elevated))
        .border_1()
        .border_color(gpui_rgb(theme.border))
        .flex_1()
        .child(
            div()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child(label.to_string()),
        )
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui_rgb(value_color))
                .child(value),
        )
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
        .gap_2()
        .py(px(2.0))
        .child(
            div()
                .text_xs()
                .text_color(gpui_rgb(theme.muted))
                .child(key.into()),
        )
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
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
    div()
        .w_full()
        .h(px(height_px))
        .rounded(px(height_px / 2.0))
        .bg(gpui_rgba(theme.foreground, 0.12))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(clamped))
                .rounded(px(height_px / 2.0))
                .bg(gpui_rgb(fill)),
        )
}

/// GPU-accelerated vector sparkline rendered via GPUI `canvas` + `PathBuilder`.
pub fn sparkline(
    theme: &OmarchyTheme,
    primary: Vec<f64>,
    secondary: Option<Vec<f64>>,
    fixed_max: Option<f64>,
    primary_color: RgbColor,
    secondary_color: RgbColor,
    height_px: f32,
) -> AnyElement {
    let bg = gpui_rgba(theme.foreground, 0.04);
    let border = gpui_rgb(theme.border);
    let grid = gpui_rgba(theme.foreground, 0.12);
    let p_stroke = gpui_rgb(primary_color);
    let p_fill = gpui_rgba(primary_color, 0.18);
    let s_stroke = gpui_rgb(secondary_color);
    let s_fill = gpui_rgba(secondary_color, 0.10);

    div()
        .w_full()
        .h(px(height_px))
        .rounded(px(6.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .overflow_hidden()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    if w <= 4.0 || h <= 4.0 {
                        return;
                    }

                    // Midline guide
                    let mut mid = PathBuilder::stroke(px(1.0));
                    mid.move_to(point(px(ox), px(oy + h * 0.5)));
                    mid.line_to(point(px(ox + w), px(oy + h * 0.5)));
                    if let Ok(p) = mid.build() {
                        window.paint_path(p, grid);
                    }

                    let max_val = match fixed_max {
                        Some(m) if m > 0.0 => m,
                        _ => {
                            let mut peak = 1.0_f64;
                            for &v in &primary {
                                if v > peak {
                                    peak = v;
                                }
                            }
                            if let Some(ref sec) = secondary {
                                for &v in sec {
                                    if v > peak {
                                        peak = v;
                                    }
                                }
                            }
                            peak * 1.15
                        }
                    };

                    let draw = |series: &[f64],
                                stroke_col: Rgba,
                                fill_col: Rgba,
                                window: &mut gpui::Window| {
                        if series.len() < 2 {
                            return;
                        }
                        let step = w / (series.len() - 1) as f32;
                        let mut stroke = PathBuilder::stroke(px(1.8));
                        let mut fill = PathBuilder::fill();

                        for (i, &val) in series.iter().enumerate() {
                            let x = ox + i as f32 * step;
                            let norm = (val / max_val).clamp(0.0, 1.0) as f32;
                            let y = oy + h - norm * (h - 6.0) - 3.0;
                            let pt = point(px(x), px(y));
                            if i == 0 {
                                stroke.move_to(pt);
                                fill.move_to(point(px(x), px(oy + h)));
                                fill.line_to(pt);
                            } else {
                                stroke.line_to(pt);
                                fill.line_to(pt);
                            }
                        }

                        let last_x = ox + (series.len() - 1) as f32 * step;
                        fill.line_to(point(px(last_x), px(oy + h)));
                        fill.close();

                        if let Ok(fp) = fill.build() {
                            window.paint_path(fp, fill_col);
                        }
                        if let Ok(sp) = stroke.build() {
                            window.paint_path(sp, stroke_col);
                        }
                    };

                    if let Some(ref sec) = secondary {
                        draw(sec, s_stroke, s_fill, window);
                    }
                    draw(&primary, p_stroke, p_fill, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}
