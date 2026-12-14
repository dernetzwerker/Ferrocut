// Neutral graphite palette with one solid accent color, typography and global widget styling

use crate::settings::{Accent, Appearance, FontChoice, Rgb, ThemeMode};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub elevated: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub track: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

// (base, hover, text on accent) for dark and light themes
fn accent_colors(accent: Accent, dark: bool) -> (Color32, Color32, Color32) {
    let white = hex(0xFFFFFF);
    match (accent, dark) {
        (Accent::Cobalt, true) => (hex(0x4D7CFE), hex(0x6A92FF), white),
        (Accent::Cobalt, false) => (hex(0x2F5FEA), hex(0x2552D6), white),
        (Accent::Teal, true) => (hex(0x1F9E8F), hex(0x27B2A1), white),
        (Accent::Teal, false) => (hex(0x13857A), hex(0x0F746A), white),
        (Accent::Violet, true) => (hex(0x8467F5), hex(0x9A82FF), white),
        (Accent::Violet, false) => (hex(0x6D4FE0), hex(0x5E41CC), white),
        (Accent::Amber, true) => (hex(0xE9A23B), hex(0xF2B455), hex(0x1F1403)),
        (Accent::Amber, false) => (hex(0xD08C1E), hex(0xBC7D14), hex(0x1F1403)),
        (Accent::Rose, true) => (hex(0xE5587A), hex(0xEE7290), white),
        (Accent::Rose, false) => (hex(0xD23F64), hex(0xBD3256), white),
        (Accent::Graphite, true) => (hex(0xE4E4E8), hex(0xFFFFFF), hex(0x17181B)),
        (Accent::Graphite, false) => (hex(0x232428), hex(0x36373D), white),
    }
}

pub fn accent_swatch(accent: Accent, dark: bool) -> Color32 {
    accent_colors(accent, dark).0
}

impl Palette {
    pub fn build(dark: bool, accent: Accent) -> Self {
        let (accent, accent_hover, on_accent) = accent_colors(accent, dark);
        if dark {
            Palette {
                dark,
                bg: hex(0x17181B),
                sidebar: hex(0x1B1C20),
                card: hex(0x1F2024),
                elevated: hex(0x26272C),
                hover: hex(0x2D2E34),
                border: hex(0x2F3036),
                text: hex(0xECECEF),
                dim: hex(0xA2A3AB),
                faint: hex(0x70717A),
                accent,
                accent_hover,
                on_accent,
                success: hex(0x43B581),
                warning: hex(0xD6A23E),
                danger: hex(0xE5534B),
                track: hex(0x2A2B31),
            }
        } else {
            Palette {
                dark,
                bg: hex(0xF3F3F5),
                sidebar: hex(0xFAFAFB),
                card: hex(0xFFFFFF),
                elevated: hex(0xF2F2F5),
                hover: hex(0xE9E9EE),
                border: hex(0xE2E2E7),
                text: hex(0x17181C),
                dim: hex(0x5C5E68),
                faint: hex(0x8E909A),
                accent,
                accent_hover,
                on_accent,
                success: hex(0x1E9A60),
                warning: hex(0xB27A10),
                danger: hex(0xCF3A31),
                track: hex(0xE4E4E9),
            }
        }
    }

    // Builds the palette from a preset base, then applies the user's custom colors
    pub fn from_appearance(app: &Appearance) -> Self {
        let mut p = Self::build(app.theme == ThemeMode::Dark, app.accent);
        let rgb = |c: Rgb| Color32::from_rgb(c[0], c[1], c[2]);
        let o = &app.colors;
        if let Some(c) = o.bg {
            p.bg = rgb(c);
        }
        if let Some(c) = o.sidebar {
            p.sidebar = rgb(c);
        }
        if let Some(c) = o.surface {
            p.card = rgb(c);
        }
        if let Some(c) = o.raised {
            p.elevated = rgb(c);
        }
        if let Some(c) = o.border {
            p.border = rgb(c);
        }
        if let Some(c) = o.text {
            p.text = rgb(c);
        }
        if let Some(c) = o.muted {
            p.dim = rgb(c);
        }
        if let Some(c) = o.success {
            p.success = rgb(c);
        }
        if let Some(c) = o.warning {
            p.warning = rgb(c);
        }
        if let Some(c) = o.danger {
            p.danger = rgb(c);
        }
        p.dark = luminance(p.bg) < 0.45;
        let surfaces_changed =
            o.bg.is_some() || o.surface.is_some() || o.raised.is_some() || o.border.is_some() || o.text.is_some() || o.muted.is_some();
        if surfaces_changed {
            p.hover = Self::mix(p.elevated, p.text, if p.dark { 0.07 } else { 0.05 });
            p.faint = Self::mix(p.dim, p.card, 0.35);
            p.track = Self::mix(p.elevated, p.border, 0.5);
        }
        if let Some(c) = app.custom_accent {
            p.accent = rgb(c);
            p.accent_hover = if p.dark {
                Self::mix(p.accent, Color32::WHITE, 0.15)
            } else {
                Self::mix(p.accent, Color32::BLACK, 0.12)
            };
        }
        p.on_accent = if luminance(p.accent) > 0.55 { hex(0x15161A) } else { hex(0xFFFFFF) };
        p
    }

    pub fn alpha(c: Color32, a: f32) -> Color32 {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0) as u8)
    }

    pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
        let t = t.clamp(0.0, 1.0);
        let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
        let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
        let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_unmultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
    }

    // Accent-tinted surface used for selected states
    pub fn accent_soft(&self) -> Color32 {
        Self::mix(self.card, self.accent, if self.dark { 0.16 } else { 0.10 })
    }
}

// Relative luminance (WCAG) of an sRGB color
pub fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

pub fn to_rgb(c: Color32) -> Rgb {
    [c.r(), c.g(), c.b()]
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, bold())
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

const MAX_FONT_BYTES: u64 = 40 * 1024 * 1024;

// Accepts a font only if it parses and can draw basic Latin text
pub fn validate_font(bytes: &[u8]) -> bool {
    use skrifa::MetadataProvider;
    skrifa::FontRef::from_index(bytes, 0).is_ok_and(|f| ['A', 'a', '0'].iter().all(|c| f.charmap().map(*c).is_some()))
}

pub fn read_font_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_FONT_BYTES + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FONT_BYTES || !validate_font(&bytes) {
        return Err("invalid font".into());
    }
    Ok(bytes)
}

// Installs the chosen UI font; built-in fonts always remain as fallbacks for missing glyphs
pub fn install_fonts(ctx: &egui::Context, choice: &FontChoice) -> Result<(), String> {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.ttf"))),
    );
    fonts.font_data.insert(
        "inter-semibold".into(),
        Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"))),
    );
    let builtin: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut result = Ok(());
    let (regular, semibold): (Vec<String>, Vec<String>) = match choice {
        FontChoice::Inter => (vec!["inter".into()], vec!["inter-semibold".into()]),
        FontChoice::Builtin => (vec![], vec![]),
        FontChoice::Custom(path) => match read_font_file(path) {
            Ok(bytes) => {
                fonts.font_data.insert("custom".into(), Arc::new(FontData::from_owned(bytes)));
                (
                    vec!["custom".into(), "inter".into()],
                    vec!["custom".into(), "inter-semibold".into()],
                )
            }
            Err(e) => {
                result = Err(e);
                (vec!["inter".into()], vec!["inter-semibold".into()])
            }
        },
    };
    let mut prop = regular;
    prop.extend(builtin.iter().cloned());
    let mut bold_list = semibold;
    bold_list.extend(builtin);
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(bold(), bold_list);
    ctx.set_fonts(fonts);
    result
}

pub fn apply(ctx: &egui::Context, pal: &Palette, app: &Appearance) {
    let theme = if pal.dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
        style.animation_time = if app.reduce_motion { 0.0 } else { 0.14 };
        let d = app.density.factor();
        let rad = |n: f32| CornerRadius::same((n * app.radius).round().clamp(0.0, 255.0) as u8);
        style.text_styles = [
            (TextStyle::Small, font(12.0)),
            (TextStyle::Body, font(14.0)),
            (TextStyle::Button, font(14.0)),
            (TextStyle::Heading, font_bold(22.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        let sp = &mut style.spacing;
        sp.item_spacing = egui::vec2(8.0 * d, 8.0 * d);
        sp.button_padding = egui::vec2(12.0 * d, 6.0 * d);
        sp.interact_size.y = (32.0 * d).max(24.0);
        sp.combo_height = 320.0;
        sp.slider_width = 160.0;
        sp.scroll.bar_width = 6.0;
        sp.scroll.floating = true;

        let v = &mut style.visuals;
        v.dark_mode = pal.dark;
        v.override_text_color = None;
        v.panel_fill = pal.bg;
        v.window_fill = pal.card;
        v.window_stroke = Stroke::new(1.0, pal.border);
        v.window_corner_radius = rad(10.0);
        v.menu_corner_radius = rad(8.0);
        v.window_shadow = Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(if pal.dark { 90 } else { 28 }),
        };
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(if pal.dark { 80 } else { 22 }),
        };
        v.extreme_bg_color = pal.elevated;
        v.faint_bg_color = pal.elevated;
        v.text_edit_bg_color = Some(pal.elevated);
        v.hyperlink_color = pal.accent;
        v.warn_fg_color = pal.warning;
        v.error_fg_color = pal.danger;
        v.selection.bg_fill = Palette::alpha(pal.accent, 0.28);
        v.selection.stroke = Stroke::new(1.0, pal.accent);
        v.text_cursor.stroke = Stroke::new(2.0, pal.accent);
        v.slider_trailing_fill = true;
        v.button_frame = true;

        let r = rad(7.0);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = pal.card;
        w.noninteractive.weak_bg_fill = pal.card;
        w.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
        w.noninteractive.fg_stroke = Stroke::new(1.0, pal.dim);
        w.noninteractive.corner_radius = r;
        w.inactive.bg_fill = pal.elevated;
        w.inactive.weak_bg_fill = pal.elevated;
        w.inactive.bg_stroke = Stroke::new(1.0, pal.border);
        w.inactive.fg_stroke = Stroke::new(1.0, pal.text);
        w.inactive.corner_radius = r;
        w.inactive.expansion = 0.0;
        w.hovered.bg_fill = pal.hover;
        w.hovered.weak_bg_fill = pal.hover;
        w.hovered.bg_stroke = Stroke::new(1.0, Palette::mix(pal.border, pal.dim, 0.35));
        w.hovered.fg_stroke = Stroke::new(1.5, pal.text);
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = pal.hover;
        w.active.weak_bg_fill = pal.hover;
        w.active.bg_stroke = Stroke::new(1.0, pal.accent);
        w.active.fg_stroke = Stroke::new(1.5, pal.text);
        w.active.corner_radius = r;
        w.active.expansion = 0.0;
        w.open.bg_fill = pal.hover;
        w.open.weak_bg_fill = pal.hover;
        w.open.bg_stroke = Stroke::new(1.0, pal.accent);
        w.open.fg_stroke = Stroke::new(1.0, pal.text);
        w.open.corner_radius = r;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_validation_rejects_garbage() {
        assert!(validate_font(include_bytes!("../../assets/fonts/Inter-Regular.ttf")));
        assert!(!validate_font(b"definitely not a font"));
        assert!(!validate_font(&[0u8; 4096]));
    }

    #[test]
    fn custom_colors_drive_mode_and_contrast() {
        let mut app = Appearance::default();
        app.colors.bg = Some([250, 250, 250]);
        app.custom_accent = Some([250, 220, 60]);
        let p = Palette::from_appearance(&app);
        assert!(!p.dark, "a light background switches widgets to light mode");
        assert!(luminance(p.on_accent) < 0.2, "text on a bright accent is dark");
    }
}
