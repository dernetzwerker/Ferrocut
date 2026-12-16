// Settings for window chrome, cursor, glow and animated backgrounds. Every choice has a small live
// preview card, and the detail controls only appear while a feature is switched on.

use crate::app::App;
use crate::i18n::Tr;
use crate::settings::{Backdrop, CursorStyle, Effects, Rgb, TitleBar};
use crate::ui::theme::{Palette, font, font_bold, to_rgb};
use crate::ui::widgets::{self as w, Skin};
use egui::{Color32, Frame, Margin, Painter, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

const CARD: egui::Vec2 = egui::Vec2::new(112.0, 86.0);
const SHOT_H: f32 = 58.0;

fn row(ui: &mut Ui, skin: &Skin, label: &str, desc: Option<&str>, control: impl FnOnce(&mut Ui)) {
    let pal = skin.pal;
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        let label_w = (ui.available_width() * 0.4).clamp(170.0, 320.0);
        ui.vertical(|ui| {
            ui.set_width(label_w);
            if desc.is_none() {
                ui.add_space(7.0);
            }
            ui.label(RichText::new(label).font(font(14.0)).color(pal.text));
            if let Some(d) = desc {
                ui.add(egui::Label::new(RichText::new(d).font(font(12.5)).color(pal.faint)).wrap());
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

fn heading(ui: &mut Ui, skin: &Skin, title: &str, desc: &str) {
    ui.label(RichText::new(title).font(font_bold(14.5)).color(skin.pal.text));
    w::hint(ui, skin, desc);
    ui.add_space(8.0);
}

// Indented, tinted block that holds the detail controls of a switched-on feature
fn inset(ui: &mut Ui, skin: &Skin, add: impl FnOnce(&mut Ui)) {
    let pal = skin.pal;
    ui.add_space(6.0);
    Frame::new()
        .fill(Palette::mix(pal.card, pal.elevated, 0.6))
        .stroke(Stroke::new(1.0, Palette::mix(pal.border, pal.card, 0.3)))
        .corner_radius(skin.r(8))
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            add(ui);
        });
}

fn slider(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, step: f64, fmt: impl Fn(f64) -> String + 'static) {
    ui.allocate_ui_with_layout(vec2(250.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add(egui::Slider::new(value, range).step_by(step).custom_formatter(move |v, _| fmt(v)));
    });
}

fn percent(v: f64) -> String {
    format!("{:.0} %", v * 100.0)
}

// Color that follows the accent until the user picks one; the reset button returns to the accent
fn color_row(ui: &mut Ui, skin: &Skin, t: &Tr, value: &mut Option<Rgb>, current: Color32) {
    row(ui, skin, t.fx_color, None, |ui| {
        let mut rgb = value.unwrap_or_else(|| to_rgb(current));
        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
            *value = Some(rgb);
        }
        if value.is_some() {
            if w::icon_button(ui, skin, crate::ui::icons::Icon::Retry, t.fx_follow_accent, None).clicked() {
                *value = None;
            }
        } else {
            ui.label(RichText::new(t.accent).font(font(12.5)).color(skin.pal.faint));
        }
    });
}

// Clickable preview card; `paint` draws the preview into the upper area
fn option_card(ui: &mut Ui, skin: &Skin, label: &str, selected: bool, paint: impl FnOnce(&Painter, Rect)) -> egui::Response {
    let pal = skin.pal;
    let (rect, resp) = ui.allocate_exact_size(CARD, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let sel = ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.16);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let shot = Rect::from_min_size(rect.min, vec2(rect.width(), SHOT_H));
        skin.glow(p, shot, skin.r(9), sel * 0.55);
        p.rect_filled(shot, skin.r(9), pal.bg);
        paint(&p.with_clip_rect(shot.shrink(1.0).intersect(p.clip_rect())), shot);
        let stroke = if sel > 0.0 {
            Stroke::new(1.0 + sel, Palette::mix(pal.border, pal.accent, sel))
        } else {
            Stroke::new(1.0, Palette::mix(pal.border, pal.dim, hover * 0.6))
        };
        p.rect_stroke(shot, skin.r(9), stroke, StrokeKind::Outside);
        p.text(
            pos2(rect.left() + 2.0, rect.bottom() - 2.0),
            egui::Align2::LEFT_BOTTOM,
            label,
            font_bold(12.5),
            Palette::mix(pal.dim, pal.text, sel.max(hover * 0.5)),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn title_bar_preview(p: &Painter, r: Rect, pal: &Palette, style: TitleBar) {
    let bar = Rect::from_min_size(r.min, vec2(r.width(), 16.0));
    p.rect_filled(bar, 0.0, pal.sidebar);
    p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, pal.border));
    let body = Rect::from_min_max(pos2(r.left() + 8.0, bar.bottom() + 7.0), pos2(r.right() - 8.0, r.bottom() - 7.0));
    p.rect_filled(body, 3.0, pal.card);
    p.rect_filled(
        Rect::from_min_size(body.min + vec2(6.0, 6.0), vec2(body.width() * 0.5, 4.0)),
        2.0,
        pal.dim,
    );
    let cy = bar.center().y;
    match style {
        TitleBar::Native => {
            p.text(pos2(bar.left() + 6.0, cy), egui::Align2::LEFT_CENTER, "▢", font(9.0), pal.faint);
            for (i, _) in [0, 1, 2].iter().enumerate() {
                let x = bar.right() - 8.0 - i as f32 * 12.0;
                p.line_segment([pos2(x - 2.5, cy), pos2(x + 2.5, cy)], Stroke::new(1.0, pal.faint));
            }
        }
        TitleBar::MacOs => {
            for (i, c) in [(0xFF, 0x5F, 0x57), (0xFE, 0xBC, 0x2E), (0x28, 0xC8, 0x40)].iter().enumerate() {
                p.circle_filled(pos2(bar.left() + 9.0 + i as f32 * 9.0, cy), 3.0, Color32::from_rgb(c.0, c.1, c.2));
            }
        }
        TitleBar::Linux => {
            for i in 0..3 {
                let c = pos2(bar.right() - 9.0 - i as f32 * 11.0, cy);
                p.circle_filled(c, 4.0, Palette::mix(pal.elevated, pal.hover, 0.6));
                p.line_segment([c + vec2(-1.6, 0.0), c + vec2(1.6, 0.0)], Stroke::new(0.8, pal.text));
            }
        }
        TitleBar::Windows => {
            for i in 0..3 {
                let cell = Rect::from_min_size(
                    pos2(bar.right() - 14.0 * (i as f32 + 1.0), bar.top()),
                    vec2(14.0, bar.height() - 1.0),
                );
                if i == 0 {
                    p.rect_filled(cell, 0.0, Color32::from_rgb(0xC4, 0x2B, 0x1C));
                }
                let col = if i == 0 { Color32::WHITE } else { pal.text };
                p.line_segment(
                    [cell.center() + vec2(-2.5, 0.0), cell.center() + vec2(2.5, 0.0)],
                    Stroke::new(0.8, col),
                );
            }
            p.rect_filled(Rect::from_center_size(pos2(bar.left() + 8.0, cy), vec2(7.0, 7.0)), 1.5, pal.accent);
        }
    }
}

fn cursor_preview(p: &Painter, r: Rect, pal: &Palette, style: CursorStyle, color: Color32) {
    let c = r.center() + vec2(0.0, 1.0);
    match style {
        CursorStyle::System => {
            let pts = vec![
                c + vec2(-5.0, -10.0),
                c + vec2(-5.0, 7.0),
                c + vec2(-1.0, 3.0),
                c + vec2(2.0, 10.0),
                c + vec2(4.5, 9.0),
                c + vec2(1.5, 2.0),
                c + vec2(6.5, 2.0),
            ];
            p.add(egui::Shape::closed_line(pts.clone(), Stroke::new(1.5, Color32::BLACK)));
            p.add(egui::Shape::convex_polygon(
                vec![c + vec2(-5.0, -10.0), c + vec2(-5.0, 7.0), c + vec2(6.5, 2.0)],
                Color32::WHITE,
                Stroke::NONE,
            ));
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.0, Color32::BLACK)));
        }
        CursorStyle::Dot => {
            p.circle_filled(c, 5.0, color);
        }
        CursorStyle::Ring => {
            p.circle_stroke(c, 12.0, Stroke::new(1.6, color));
            p.circle_filled(c, 1.6, color);
        }
        CursorStyle::RingDot => {
            p.circle_stroke(c + vec2(-3.0, -2.0), 12.0, Stroke::new(1.6, color));
            p.circle_filled(c, 3.2, color);
        }
        CursorStyle::Crosshair => {
            for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                p.line_segment([c + d * 5.0, c + d * 12.0], Stroke::new(1.6, color));
            }
            p.circle_filled(c, 1.6, color);
        }
    }
    let _ = pal;
}

fn backdrop_preview(p: &Painter, r: Rect, pal: &Palette, kind: Backdrop, color: Color32, time: f32) {
    match kind {
        Backdrop::None => {
            p.circle_stroke(r.center(), 9.0, Stroke::new(1.4, pal.faint));
            p.line_segment(
                [r.center() + vec2(-6.0, 6.0), r.center() + vec2(6.0, -6.0)],
                Stroke::new(1.4, pal.faint),
            );
        }
        Backdrop::Rain => {
            for i in 0..14 {
                let seed = i as f32 * 37.7;
                let x = r.left() + (seed * 7.3) % r.width();
                let y = r.top() + ((seed * 3.1 + time * 70.0 * (0.8 + (i % 3) as f32 * 0.2)) % (r.height() + 14.0)) - 7.0;
                p.line_segment(
                    [pos2(x, y), pos2(x - 1.6, y - 8.0)],
                    Stroke::new(1.0, Palette::alpha(color, 0.5 + 0.1 * (i % 4) as f32)),
                );
            }
        }
        Backdrop::Snow => {
            for i in 0..18 {
                let seed = i as f32 * 53.1;
                let sway = (time * 1.3 + seed).sin() * 3.0;
                let x = r.left() + (seed * 5.7) % r.width() + sway;
                let y = r.top() + ((seed * 2.3 + time * 14.0 * (0.6 + (i % 3) as f32 * 0.3)) % r.height());
                p.circle_filled(pos2(x, y), 0.9 + (i % 3) as f32 * 0.6, Palette::alpha(color, 0.85));
            }
        }
        Backdrop::Grid => {
            let s = 9.0;
            let center = r.center() + vec2((time * 1.1).sin() * 22.0, (time * 0.8).cos() * 8.0);
            let warp = |q: egui::Pos2| {
                let d = q - center;
                let f = (-(d.length() / 16.0).powi(2)).exp();
                (q + d.normalized() * f * 5.0, f)
            };
            let cols = (r.width() / s) as i32 + 2;
            let rows = (r.height() / s) as i32 + 2;
            for j in 0..rows {
                for i in 0..cols {
                    let q = pos2(r.left() + i as f32 * s, r.top() + j as f32 * s);
                    let (a, fa) = warp(q);
                    let (b, _) = warp(q + vec2(s, 0.0));
                    let (c, _) = warp(q + vec2(0.0, s));
                    let col = Palette::alpha(color, 0.25 + fa * 0.6);
                    p.line_segment([a, b], Stroke::new(0.8, col));
                    p.line_segment([a, c], Stroke::new(0.8, col));
                }
            }
        }
        Backdrop::Threads => {
            let s = 8.0;
            let shapes: [&[(f32, f32)]; 3] = [
                &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                &[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 2.0)],
                &[(0.0, 0.0), (1.0, 0.0)],
            ];
            for i in 0..8 {
                let seed = i as f32 * 41.3;
                let x = r.left() + (seed * 6.1) % r.width();
                let y = r.top() + ((seed * 1.7 + time * 16.0 * (0.7 + (i % 3) as f32 * 0.25)) % (r.height() + 24.0)) - 12.0;
                let (sin, cos) = ((time * 0.6 + seed).sin() * 0.5).sin_cos();
                let pts: Vec<egui::Pos2> = shapes[i % 3]
                    .iter()
                    .map(|(u, v)| pos2(x + (u * cos - v * sin) * s, y + (u * sin + v * cos) * s))
                    .collect();
                let col = Palette::alpha(color, 0.5 + 0.12 * (i % 3) as f32);
                p.add(egui::Shape::line(pts.clone(), Stroke::new(1.0, col)));
                for q in pts {
                    p.circle_filled(q, 1.0, col);
                }
            }
        }
    }
}

impl App {
    pub fn effects_section(&mut self, ui: &mut Ui) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        let reduce_motion = self.settings.appearance.reduce_motion;
        let time = if reduce_motion { 0.0 } else { ui.input(|i| i.time) as f32 };

        ui.label(RichText::new(t.sec_effects).font(font_bold(15.5)).color(pal.text));
        ui.add_space(6.0);
        let mut animate_previews = false;
        w::panel(ui, &skin, |ui| {
            let fx: &mut Effects = &mut self.settings.appearance.effects;

            // Title bar
            heading(ui, &skin, t.fx_window, t.fx_window_desc);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                for style in TitleBar::ALL {
                    let name = match style {
                        TitleBar::Native => t.tb_native,
                        TitleBar::MacOs => t.tb_macos,
                        TitleBar::Linux => t.tb_linux,
                        TitleBar::Windows => t.tb_windows,
                    };
                    if option_card(ui, &skin, name, fx.title_bar == style, |p, r| title_bar_preview(p, r, &pal, style)).clicked() {
                        fx.title_bar = style;
                    }
                }
            });
            w::divider(ui, &skin);

            // Cursor
            heading(ui, &skin, t.fx_cursor, t.fx_cursor_desc);
            let cursor_col = fx.cursor_color.map_or(pal.accent, |c| Color32::from_rgb(c[0], c[1], c[2]));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                for style in CursorStyle::ALL {
                    let name = match style {
                        CursorStyle::System => t.cur_system,
                        CursorStyle::Dot => t.cur_dot,
                        CursorStyle::Ring => t.cur_ring,
                        CursorStyle::RingDot => t.cur_ringdot,
                        CursorStyle::Crosshair => t.cur_cross,
                    };
                    if option_card(ui, &skin, name, fx.cursor == style, |p, r| {
                        cursor_preview(p, r, &pal, style, cursor_col)
                    })
                    .clicked()
                    {
                        fx.cursor = style;
                    }
                }
            });
            if fx.cursor != CursorStyle::System {
                inset(ui, &skin, |ui| {
                    color_row(ui, &skin, t, &mut fx.cursor_color, pal.accent);
                    row(ui, &skin, t.fx_size, None, |ui| {
                        slider(ui, &mut fx.cursor_size, 0.5..=2.5, 0.05, percent)
                    });
                    row(ui, &skin, t.fx_trail, Some(t.fx_trail_desc), |ui| {
                        w::switch(ui, &skin, &mut fx.cursor_trail);
                    });
                });
            }
            w::divider(ui, &skin);

            // Cursor light
            row(ui, &skin, t.fx_spotlight, Some(t.fx_spotlight_desc), |ui| {
                w::switch(ui, &skin, &mut fx.spotlight);
            });
            if fx.spotlight {
                inset(ui, &skin, |ui| {
                    color_row(ui, &skin, t, &mut fx.spotlight_color, pal.accent);
                    row(ui, &skin, t.fx_strength, None, |ui| {
                        slider(ui, &mut fx.spotlight_strength, 0.0..=1.0, 0.01, percent)
                    });
                    row(ui, &skin, t.fx_radius, None, |ui| {
                        slider(ui, &mut fx.spotlight_radius, 80.0..=900.0, 10.0, |v| format!("{v:.0} px"))
                    });
                });
            }
            w::divider(ui, &skin);

            // Glow
            row(ui, &skin, t.fx_glow, Some(t.fx_glow_desc), |ui| {
                w::switch(ui, &skin, &mut fx.glow);
            });
            if fx.glow {
                inset(ui, &skin, |ui| {
                    color_row(ui, &skin, t, &mut fx.glow_color, pal.accent);
                    row(ui, &skin, t.fx_strength, None, |ui| {
                        slider(ui, &mut fx.glow_strength, 0.0..=1.0, 0.01, percent)
                    });
                    row(ui, &skin, t.fx_size, None, |ui| {
                        slider(ui, &mut fx.glow_size, 4.0..=48.0, 1.0, |v| format!("{v:.0} px"))
                    });
                });
            }
            w::divider(ui, &skin);

            // Background
            heading(ui, &skin, t.fx_backdrop, t.fx_backdrop_desc);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                for kind in Backdrop::ALL {
                    let name = match kind {
                        Backdrop::None => t.bd_none,
                        Backdrop::Rain => t.bd_rain,
                        Backdrop::Snow => t.bd_snow,
                        Backdrop::Grid => t.bd_grid,
                        Backdrop::Threads => t.bd_threads,
                    };
                    let mut preview_fx = fx.clone();
                    preview_fx.backdrop = kind;
                    let col = crate::ui::fx::Fx::backdrop_color(&preview_fx, &pal);
                    if option_card(ui, &skin, name, fx.backdrop == kind, |p, r| {
                        backdrop_preview(p, r, &pal, kind, col, time)
                    })
                    .clicked()
                    {
                        fx.backdrop = kind;
                    }
                }
            });
            animate_previews = !reduce_motion;
            if reduce_motion && fx.backdrop != Backdrop::None {
                ui.add_space(4.0);
                ui.label(RichText::new(t.fx_motion_off).font(font(12.5)).color(pal.warning));
            }
            if fx.backdrop != Backdrop::None {
                let default_col = crate::ui::fx::Fx::backdrop_color(
                    &Effects {
                        backdrop_color: None,
                        ..fx.clone()
                    },
                    &pal,
                );
                inset(ui, &skin, |ui| {
                    color_row(ui, &skin, t, &mut fx.backdrop_color, default_col);
                    if fx.backdrop == Backdrop::Threads {
                        row(ui, &skin, t.fx_threads_mode, Some(t.fx_threads_mode_desc), |ui| {
                            let mut idx = usize::from(!fx.threads_stick);
                            if w::segmented(
                                ui,
                                &skin,
                                egui::Id::unique("threads-mode-seg"),
                                &[t.thr_stick, t.thr_repel],
                                &mut idx,
                            ) {
                                fx.threads_stick = idx == 0;
                            }
                        });
                    }
                    if matches!(fx.backdrop, Backdrop::Grid | Backdrop::Threads) {
                        let label = if fx.backdrop == Backdrop::Grid {
                            t.fx_grid_size
                        } else {
                            t.fx_thread_len
                        };
                        row(ui, &skin, label, None, |ui| {
                            slider(ui, &mut fx.grid_size, 16.0..=120.0, 1.0, |v| format!("{v:.0} px"))
                        });
                    }
                    if fx.backdrop != Backdrop::Grid {
                        row(ui, &skin, t.fx_density, None, |ui| {
                            slider(ui, &mut fx.backdrop_density, 0.1..=3.0, 0.05, percent)
                        });
                    }
                    row(ui, &skin, t.fx_speed, None, |ui| {
                        slider(ui, &mut fx.backdrop_speed, 0.1..=3.0, 0.05, percent)
                    });
                    row(ui, &skin, t.fx_opacity, None, |ui| {
                        slider(ui, &mut fx.backdrop_opacity, 0.05..=1.0, 0.01, percent)
                    });
                    row(ui, &skin, t.fx_interact, Some(t.fx_interact_desc), |ui| {
                        slider(ui, &mut fx.backdrop_interact, 0.0..=1.0, 0.01, percent)
                    });
                });
            }
            w::divider(ui, &skin);
            row(ui, &skin, t.fx_surface, Some(t.fx_surface_desc), |ui| {
                slider(ui, &mut fx.surface_opacity, 0.3..=1.0, 0.01, percent)
            });
            fx.sanitize();
        });
        if animate_previews && ui.is_visible() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}
