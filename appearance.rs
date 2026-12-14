// Appearance settings: presets, accent, individual colors, shape, density, size, font, motion, theme files

use crate::app::{App, ToastKind};
use crate::i18n::Tr;
use crate::settings::{Accent, Appearance, ColorOverrides, Density, FontChoice, Rgb, ThemeMode, ThemePreset};
use crate::ui::icons::Icon;
use crate::ui::theme::{Palette, accent_swatch, font, font_bold, to_rgb};
use crate::ui::widgets::{self as w, Skin};
use egui::{Color32, Id, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

const MAX_THEME_FILE: u64 = 64 * 1024;

fn preset_name(t: &Tr, p: ThemePreset) -> &'static str {
    match p {
        ThemePreset::Graphite => t.preset_graphite,
        ThemePreset::Paper => t.preset_paper,
        ThemePreset::Midnight => t.preset_midnight,
        ThemePreset::Sand => t.preset_sand,
        ThemePreset::Contrast => t.preset_contrast,
    }
}

fn accent_name(t: &Tr, a: Accent) -> &'static str {
    match a {
        Accent::Cobalt => t.accent_cobalt,
        Accent::Teal => t.accent_teal,
        Accent::Violet => t.accent_violet,
        Accent::Amber => t.accent_amber,
        Accent::Rose => t.accent_rose,
        Accent::Graphite => t.accent_graphite,
    }
}

// Mutable access to one color override by index, paired with its label
fn slot(o: &mut ColorOverrides, i: usize) -> &mut Option<Rgb> {
    match i {
        0 => &mut o.bg,
        1 => &mut o.sidebar,
        2 => &mut o.surface,
        3 => &mut o.raised,
        4 => &mut o.border,
        5 => &mut o.text,
        6 => &mut o.muted,
        7 => &mut o.success,
        8 => &mut o.warning,
        _ => &mut o.danger,
    }
}

fn slot_color(p: &Palette, i: usize) -> Color32 {
    match i {
        0 => p.bg,
        1 => p.sidebar,
        2 => p.card,
        3 => p.elevated,
        4 => p.border,
        5 => p.text,
        6 => p.dim,
        7 => p.success,
        8 => p.warning,
        _ => p.danger,
    }
}

fn slot_label(t: &Tr, i: usize) -> &'static str {
    [
        t.c_bg,
        t.c_sidebar,
        t.c_surface,
        t.c_raised,
        t.c_border,
        t.c_text,
        t.c_muted,
        t.c_success,
        t.c_warning,
        t.c_danger,
    ][i.min(9)]
}

// Small card that previews a preset with its own colors
fn preset_card(ui: &mut Ui, skin: &Skin, name: &str, preview: &Palette, selected: bool) -> egui::Response {
    let pal = skin.pal;
    let (rect, resp) = ui.allocate_exact_size(vec2(118.0, 84.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let shot = egui::Rect::from_min_size(rect.min, vec2(rect.width(), 56.0));
        p.rect_filled(shot, skin.r(8), preview.bg);
        let side = egui::Rect::from_min_size(shot.min + vec2(6.0, 6.0), vec2(24.0, shot.height() - 12.0));
        p.rect_filled(side, skin.r(4), preview.sidebar);
        let panel = egui::Rect::from_min_max(
            pos2(side.right() + 6.0, shot.top() + 6.0),
            pos2(shot.right() - 6.0, shot.bottom() - 6.0),
        );
        p.rect_filled(panel, skin.r(4), preview.card);
        p.rect_stroke(panel, skin.r(4), Stroke::new(1.0, preview.border), StrokeKind::Inside);
        p.rect_filled(
            egui::Rect::from_min_size(panel.min + vec2(6.0, 7.0), vec2(panel.width() * 0.55, 4.0)),
            skin.r(2),
            preview.text,
        );
        p.rect_filled(
            egui::Rect::from_min_size(panel.min + vec2(6.0, 16.0), vec2(panel.width() * 0.35, 4.0)),
            skin.r(2),
            preview.dim,
        );
        let btn = egui::Rect::from_min_size(pos2(panel.right() - 30.0, panel.bottom() - 13.0), vec2(24.0, 8.0));
        p.rect_filled(btn, skin.r(3), preview.accent);
        let stroke = if selected {
            Stroke::new(2.0, pal.accent)
        } else {
            Stroke::new(1.0, Palette::mix(pal.border, pal.dim, hover))
        };
        p.rect_stroke(shot, skin.r(8), stroke, StrokeKind::Outside);
        let col = if selected { pal.text } else { pal.dim };
        p.text(
            pos2(rect.left() + 2.0, rect.bottom() - 2.0),
            egui::Align2::LEFT_BOTTOM,
            name,
            font_bold(12.5),
            col,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn row(ui: &mut Ui, skin: &Skin, label: &str, desc: Option<&str>, control: impl FnOnce(&mut Ui)) {
    let pal = skin.pal;
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        let label_w = (ui.available_width() * 0.4).clamp(180.0, 320.0);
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

// Theme files never carry local font paths
fn exportable(app: &Appearance) -> Appearance {
    let mut a = app.clone();
    if matches!(a.font, FontChoice::Custom(_)) {
        a.font = FontChoice::Inter;
    }
    a
}

pub fn import_theme(bytes: &[u8]) -> Option<Appearance> {
    let mut a: Appearance = serde_json::from_slice(bytes).ok()?;
    a.sanitize();
    if matches!(a.font, FontChoice::Custom(_)) {
        a.font = FontChoice::Inter;
    }
    Some(a)
}

impl App {
    pub fn appearance_section(&mut self, ui: &mut Ui) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        let mut toast: Option<(ToastKind, &'static str)> = None;

        ui.label(RichText::new(t.sec_appearance).font(font_bold(15.5)).color(pal.text));
        ui.add_space(6.0);
        w::panel(ui, &skin, |ui| {
            let app = &mut self.settings.appearance;

            // Presets
            ui.label(RichText::new(t.preset).font(font(14.0)).color(pal.text));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                for preset in ThemePreset::ALL {
                    let mut preview_app = app.clone();
                    preview_app.apply_preset(preset);
                    let preview = Palette::from_appearance(&preview_app);
                    if preset_card(ui, &skin, preset_name(t, preset), &preview, app.matches_preset(preset)).clicked() {
                        app.apply_preset(preset);
                    }
                }
            });
            if !ThemePreset::ALL.iter().any(|p| app.matches_preset(*p)) {
                w::hint(ui, &skin, t.preset_custom);
            }
            w::divider(ui, &skin);

            row(ui, &skin, t.mode, None, |ui| {
                let mut idx = if app.theme == ThemeMode::Dark { 0 } else { 1 };
                if w::segmented(ui, &skin, Id::unique("mode-seg"), &[t.theme_dark, t.theme_light], &mut idx) {
                    app.theme = if idx == 0 { ThemeMode::Dark } else { ThemeMode::Light };
                    // Custom surface colors belong to one mode, so switching starts from that mode's defaults
                    app.colors = ColorOverrides::default();
                }
            });
            w::divider(ui, &skin);

            let accent_desc = if app.custom_accent.is_some() {
                t.accent_custom
            } else {
                accent_name(t, app.accent)
            };
            row(ui, &skin, t.accent, Some(accent_desc), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let mut custom = app.custom_accent.unwrap_or_else(|| to_rgb(pal.accent));
                let resp = egui::color_picker::color_edit_button_srgb(ui, &mut custom).on_hover_text(t.accent_custom);
                if resp.changed() {
                    app.custom_accent = Some(custom);
                }
                ui.add_space(4.0);
                for a in Accent::ALL.iter().rev() {
                    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    let selected = app.custom_accent.is_none() && app.accent == *a;
                    let p = ui.painter();
                    p.circle_filled(rect.center(), 9.0, accent_swatch(*a, pal.dark));
                    if selected {
                        p.circle_stroke(rect.center(), 11.5, Stroke::new(1.5, pal.text));
                    } else if resp.hovered() {
                        p.circle_stroke(rect.center(), 11.5, Stroke::new(1.0, pal.faint));
                    }
                    if resp
                        .on_hover_text(accent_name(t, *a))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        app.accent = *a;
                        app.custom_accent = None;
                    }
                }
            });
            w::divider(ui, &skin);

            egui::CollapsingHeader::new(RichText::new(t.colors).font(font(14.0)).color(pal.text))
                .id_salt("colors")
                .show(ui, |ui| {
                    w::hint(ui, &skin, t.colors_desc);
                    ui.add_space(6.0);
                    egui::Grid::new("color-grid")
                        .num_columns(6)
                        .spacing(vec2(18.0, 8.0))
                        .show(ui, |ui| {
                            for i in 0..10 {
                                let current = slot_color(&pal, i);
                                let slot = slot(&mut app.colors, i);
                                let mut rgb = slot.unwrap_or_else(|| to_rgb(current));
                                ui.label(RichText::new(slot_label(t, i)).font(font(13.5)).color(pal.dim));
                                if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                                    *slot = Some(rgb);
                                }
                                if slot.is_some() {
                                    if w::icon_button(ui, &skin, Icon::Retry, t.reset, None).clicked() {
                                        *slot = None;
                                    }
                                } else {
                                    ui.label("");
                                }
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
            w::divider(ui, &skin);

            row(ui, &skin, t.radius, None, |ui| {
                ui.allocate_ui_with_layout(vec2(240.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Slider::new(&mut app.radius, 0.0..=2.0)
                            .step_by(0.05)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
                    );
                });
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.density, None, |ui| {
                let mut idx = match app.density {
                    Density::Compact => 0,
                    Density::Comfortable => 1,
                    Density::Spacious => 2,
                };
                if w::segmented(
                    ui,
                    &skin,
                    Id::unique("density-seg"),
                    &[t.density_compact, t.density_comfortable, t.density_spacious],
                    &mut idx,
                ) {
                    app.density = [Density::Compact, Density::Comfortable, Density::Spacious][idx.min(2)];
                }
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.ui_scale, None, |ui| {
                ui.allocate_ui_with_layout(vec2(240.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // Applied when the slider is released, so the layout does not jump under the pointer
                    let id = Id::unique("scale-drag");
                    let mut v = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(app.ui_scale);
                    let r = ui.add(
                        egui::Slider::new(&mut v, 0.75..=1.75)
                            .step_by(0.05)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
                    );
                    if r.dragged() {
                        ui.data_mut(|d| d.insert_temp(id, v));
                    } else {
                        if r.changed() || r.drag_stopped() {
                            app.ui_scale = v;
                        }
                        ui.data_mut(|d| d.remove::<f32>(id));
                    }
                });
            });
            w::divider(ui, &skin);
            let font_label = match &app.font {
                FontChoice::Inter => t.font_inter.to_string(),
                FontChoice::Builtin => t.font_builtin.to_string(),
                FontChoice::Custom(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            };
            row(ui, &skin, t.font, None, |ui| {
                egui::ComboBox::from_id_salt("font-choice")
                    .width(220.0)
                    .selected_text(font_label)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(app.font == FontChoice::Inter, t.font_inter).clicked() {
                            app.font = FontChoice::Inter;
                        }
                        if ui.selectable_label(app.font == FontChoice::Builtin, t.font_builtin).clicked() {
                            app.font = FontChoice::Builtin;
                        }
                        if ui
                            .selectable_label(matches!(app.font, FontChoice::Custom(_)), t.font_custom)
                            .clicked()
                            && let Some(path) = rfd::FileDialog::new().add_filter("Font", &["ttf", "otf", "ttc"]).pick_file()
                        {
                            if crate::ui::theme::read_font_file(&path).is_ok() {
                                app.font = FontChoice::Custom(path);
                            } else {
                                toast = Some((ToastKind::Error, t.font_invalid));
                            }
                        }
                    });
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.reduce_motion, Some(t.reduce_motion_tip), |ui| {
                w::switch(ui, &skin, &mut app.reduce_motion);
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.theme_share, Some(t.theme_share_desc), |ui| {
                if w::secondary_button(ui, &skin, t.theme_reset, None).clicked() {
                    *app = Appearance::default();
                }
                if w::secondary_button(ui, &skin, t.theme_import, None).clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("Ferrocut theme", &["json"]).pick_file()
                {
                    let parsed = std::fs::File::open(&path).ok().and_then(|f| {
                        use std::io::Read;
                        let mut bytes = Vec::new();
                        f.take(MAX_THEME_FILE).read_to_end(&mut bytes).ok()?;
                        import_theme(&bytes)
                    });
                    match parsed {
                        Some(a) => {
                            *app = a;
                            toast = Some((ToastKind::Success, t.theme_imported));
                        }
                        None => toast = Some((ToastKind::Error, t.theme_import_failed)),
                    }
                }
                if w::secondary_button(ui, &skin, t.theme_export, None).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("ferrocut-theme.json")
                        .add_filter("Ferrocut theme", &["json"])
                        .save_file()
                {
                    let ok = serde_json::to_vec_pretty(&exportable(app))
                        .ok()
                        .is_some_and(|json| std::fs::write(&path, json).is_ok());
                    toast = Some(if ok {
                        (ToastKind::Success, t.theme_exported)
                    } else {
                        (ToastKind::Error, t.theme_import_failed)
                    });
                }
            });
        });
        if let Some((kind, msg)) = toast {
            self.toast(&ctx, kind, msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_files_round_trip_and_are_sanitized() {
        let mut a = Appearance::default();
        a.apply_preset(ThemePreset::Midnight);
        a.custom_accent = Some([1, 2, 3]);
        a.font = FontChoice::Custom("/home/me/secret/font.ttf".into());
        let json = serde_json::to_vec(&exportable(&a)).unwrap();
        assert!(!String::from_utf8_lossy(&json).contains("secret"));
        let back = import_theme(&json).unwrap();
        assert_eq!(back.colors, a.colors);
        assert_eq!(back.custom_accent, Some([1, 2, 3]));
        let hostile = br#"{"radius": 1e30, "ui_scale": -4, "font": {"Custom": "/etc/passwd"}}"#;
        let h = import_theme(hostile).unwrap();
        assert_eq!(h.radius, 2.0);
        assert_eq!(h.ui_scale, 0.75);
        assert_eq!(h.font, FontChoice::Inter);
        assert!(import_theme(b"not json").is_none());
    }
}
