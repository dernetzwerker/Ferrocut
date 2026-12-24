// Custom widgets: solid-color controls, panels, timeline and status elements

use super::icons::{self, Icon};
use super::theme::{Palette, font, font_bold, mono};
use egui::{
    Align2, Color32, CornerRadius, Frame, Id, Margin, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Glow {
    pub color: Color32,
    pub strength: f32,
    pub size: f32,
}

#[derive(Clone, Copy)]
pub struct Skin {
    pub pal: Palette,
    pub radius: f32,
    pub density: f32,
    pub glow: Option<Glow>,
    // Alpha of cards and the sidebar, so ambient backgrounds can shine through
    pub surface_alpha: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Success,
    Warning,
    Danger,
}

impl Skin {
    pub fn new(app: &crate::settings::Appearance) -> Self {
        let pal = Palette::from_appearance(app);
        let fx = &app.effects;
        let glow = (fx.glow && fx.glow_strength > 0.0).then(|| Glow {
            color: fx.glow_color.map_or(pal.accent, |c| Color32::from_rgb(c[0], c[1], c[2])),
            strength: fx.glow_strength,
            size: fx.glow_size,
        });
        Self {
            pal,
            radius: app.radius,
            density: app.density.factor(),
            glow,
            // Panels only turn translucent when there is something behind them worth seeing
            surface_alpha: if fx.backdrop != crate::settings::Backdrop::None || fx.spotlight {
                fx.surface_opacity
            } else {
                1.0
            },
        }
    }

    pub fn surface(&self, c: Color32) -> Color32 {
        if self.surface_alpha >= 0.999 {
            c
        } else {
            Palette::alpha(c, self.surface_alpha)
        }
    }

    // Soft light behind an element; call before painting the element itself. `level` scales it (hover, selection).
    pub fn glow(&self, painter: &egui::Painter, rect: Rect, radius: CornerRadius, level: f32) {
        if let Some(s) = self.glow_shape(rect, radius, level) {
            painter.add(s);
        }
    }

    // For containers whose size is only known after layout: reserve a slot with
    // `painter.add(Shape::Noop)` first, then fill it with this shape
    pub fn glow_shape(&self, rect: Rect, radius: CornerRadius, level: f32) -> Option<Shape> {
        let g = self.glow?;
        let a = (g.strength * level).clamp(0.0, 1.0);
        if a <= 0.01 {
            return None;
        }
        let spread = g.size * (0.35 + 0.25 * level.min(1.5));
        Some(
            egui::epaint::RectShape::filled(rect.expand(spread * 0.25), radius, Palette::alpha(g.color, a * 0.85))
                .with_blur_width(spread * 2.0)
                .into(),
        )
    }

    // Corner radius scaled by the user's roundness setting
    pub fn r(&self, base: u8) -> CornerRadius {
        CornerRadius::same((base as f32 * self.radius).round().clamp(0.0, 255.0) as u8)
    }

    // Spacing scaled by the user's density setting
    pub fn sp(&self, base: f32) -> f32 {
        (base * self.density).round()
    }

    pub fn tone(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Neutral => self.pal.dim,
            Tone::Success => self.pal.success,
            Tone::Warning => self.pal.warning,
            Tone::Danger => self.pal.danger,
        }
    }
}

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

// Eased 0→1 value that restarts whenever the element was not shown on the previous frame
pub fn motion(ctx: &egui::Context) -> bool {
    ctx.global_style().animation_time > 0.0
}

pub fn appear(ctx: &egui::Context, id: Id, duration: f32) -> f32 {
    if !motion(ctx) {
        return 1.0;
    }
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_pass_nr();
    let (born, _) = ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(id, || (now, frame));
        if entry.1 + 1 < frame {
            entry.0 = now;
        }
        entry.1 = frame;
        *entry
    });
    let t = ((now - born) as f32 / duration).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease_out(t)
}

// Single fade used for the one moment that matters: new media info arriving
pub fn fade_in<R>(ui: &mut Ui, id: Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = appear(ui.ctx(), id, 0.28);
    ui.scope(|ui| {
        ui.multiply_opacity(t);
        add(ui)
    })
    .inner
}

pub fn panel<R>(ui: &mut Ui, skin: &Skin, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = &skin.pal;
    let shadow = if pal.dark {
        egui::Shadow::NONE
    } else {
        egui::Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: Color32::from_black_alpha(14),
        }
    };
    Frame::new()
        .fill(skin.surface(pal.card))
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(skin.r(10))
        .inner_margin(Margin::symmetric(skin.sp(20.0) as i8, skin.sp(18.0) as i8))
        .shadow(shadow)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

// Hairline that spans the full panel width, including its inner margin
pub fn divider(ui: &mut Ui, skin: &Skin) {
    ui.add_space(skin.sp(10.0));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    let m = skin.sp(20.0);
    let r = Rect::from_min_max(pos2(rect.left() - m, rect.top()), pos2(rect.right() + m, rect.top() + 1.0));
    ui.painter().rect_filled(r, CornerRadius::ZERO, skin.pal.border);
    ui.add_space(skin.sp(10.0));
}

pub fn section_title(ui: &mut Ui, skin: &Skin, text: &str) {
    ui.label(egui::RichText::new(text).font(font_bold(14.5)).color(skin.pal.text));
}

pub fn hint(ui: &mut Ui, skin: &Skin, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(font(12.5)).color(skin.pal.faint)).wrap());
}

fn pointer(resp: Response, enabled: bool) -> Response {
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn primary_button(ui: &mut Ui, skin: &Skin, text: &str, icon: Option<Icon>, enabled: bool, size: Vec2) -> Response {
    let pal = &skin.pal;
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), enabled && resp.hovered(), 0.12);
    let press = enabled && resp.is_pointer_button_down_on();
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let radius = skin.r(8);
        let (fill, fg) = if enabled {
            let base = Palette::mix(pal.accent, pal.accent_hover, hover);
            (if press { Palette::mix(base, Color32::BLACK, 0.12) } else { base }, pal.on_accent)
        } else {
            (pal.elevated, pal.faint)
        };
        if enabled {
            skin.glow(p, rect, radius, 0.65 + 0.6 * hover);
        }
        p.rect_filled(rect, radius, fill);
        if resp.has_focus() {
            p.rect_stroke(rect.expand(2.0), skin.r(10), Stroke::new(1.5, pal.accent), StrokeKind::Outside);
        }
        let galley = p.layout_no_wrap(text.to_string(), font_bold(14.0), fg);
        let icon_w = if icon.is_some() { 22.0 } else { 0.0 };
        let start = rect.center().x - (galley.size().x + icon_w) / 2.0;
        if let Some(i) = icon {
            icons::paint(p, icons::square(pos2(start + 8.0, rect.center().y), 16.0), i, fg);
        }
        p.galley(pos2(start + icon_w, rect.center().y - galley.size().y / 2.0), galley, fg);
    }
    pointer(resp, enabled)
}

pub fn secondary_button(ui: &mut Ui, skin: &Skin, text: &str, icon: Option<Icon>) -> Response {
    let pal = &skin.pal;
    let galley = ui.painter().layout_no_wrap(text.to_string(), font(13.5), pal.text);
    let icon_w = if icon.is_some() { 22.0 } else { 0.0 };
    let size = vec2(galley.size().x + icon_w + 24.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, skin.r(7), Palette::mix(pal.elevated, pal.hover, hover));
        p.rect_stroke(rect, skin.r(7), Stroke::new(1.0, pal.border), StrokeKind::Inside);
        let mut x = rect.left() + 12.0;
        if let Some(i) = icon {
            icons::paint(p, icons::square(pos2(x + 7.0, rect.center().y), 15.0), i, pal.dim);
            x += icon_w;
        }
        p.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, pal.text);
    }
    pointer(resp, true)
}

pub fn link_button(ui: &mut Ui, skin: &Skin, text: &str) -> Response {
    let pal = &skin.pal;
    let galley = ui.painter().layout_no_wrap(text.to_string(), font_bold(13.5), pal.accent);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(4.0, 8.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let pos = pos2(rect.left() + 2.0, rect.center().y - galley.size().y / 2.0);
        let w = galley.size().x;
        p.galley(pos, galley, pal.accent);
        if resp.hovered() {
            let y = rect.center().y + 9.0;
            p.line_segment([pos2(pos.x, y), pos2(pos.x + w, y)], Stroke::new(1.0, pal.accent));
        }
    }
    pointer(resp, true)
}

pub fn icon_button(ui: &mut Ui, skin: &Skin, icon: Icon, tip: &str, tint: Option<Color32>) -> Response {
    let pal = &skin.pal;
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if hover > 0.0 {
            p.rect_filled(rect, skin.r(7), Palette::alpha(pal.hover, hover));
        }
        let base = tint.unwrap_or(pal.dim);
        let color = Palette::mix(base, tint.unwrap_or(pal.text), hover);
        icons::paint(p, icons::square(rect.center(), 15.0), icon, color);
    }
    pointer(resp, true).on_hover_text(tip)
}

pub fn chip(ui: &mut Ui, skin: &Skin, label: &str, sub: Option<&str>, selected: bool) -> Response {
    let pal = &skin.pal;
    let main = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_bold(13.5), Color32::PLACEHOLDER);
    let sub_g = sub.map(|s| ui.painter().layout_no_wrap(s.to_string(), font(11.5), Color32::PLACEHOLDER));
    let w = main.size().x.max(sub_g.as_ref().map_or(0.0, |g| g.size().x)) + 28.0;
    let h = if sub_g.is_some() { 50.0 } else { 34.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(72.0), h), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let sel = ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.16);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let radius = skin.r(8);
        let idle = Palette::mix(pal.elevated, pal.hover, hover);
        skin.glow(p, rect, radius, sel * 0.7);
        p.rect_filled(rect, radius, Palette::mix(idle, pal.accent_soft(), sel));
        let stroke = Palette::mix(pal.border, pal.accent, sel);
        p.rect_stroke(rect, radius, Stroke::new(1.0 + sel * 0.5, stroke), StrokeKind::Inside);
        let text_col = Palette::mix(pal.text, if pal.dark { pal.text } else { pal.accent }, sel);
        let top = if sub_g.is_some() {
            rect.top() + 9.0
        } else {
            rect.center().y - main.size().y / 2.0
        };
        p.galley(pos2(rect.center().x - main.size().x / 2.0, top), main, text_col);
        if let Some(g) = sub_g {
            let sub_col = Palette::mix(pal.faint, pal.dim, sel);
            p.galley(
                pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - 9.0 - g.size().y),
                g,
                sub_col,
            );
        }
    }
    pointer(resp, true)
}

pub fn tag(ui: &mut Ui, skin: &Skin, text: &str, icon: Option<Icon>, tone: Tone) -> Response {
    let pal = &skin.pal;
    let color = if tone == Tone::Neutral { pal.dim } else { skin.tone(tone) };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font(12.0), color);
    let icon_w = if icon.is_some() { 17.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + icon_w + 14.0, 22.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if tone == Tone::Neutral {
            pal.elevated
        } else {
            Palette::mix(pal.card, color, if pal.dark { 0.16 } else { 0.10 })
        };
        p.rect_filled(rect, skin.r(5), fill);
        let mut x = rect.left() + 7.0;
        if let Some(i) = icon {
            icons::paint(p, icons::square(pos2(x + 6.0, rect.center().y), 12.0), i, color);
            x += icon_w;
        }
        p.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
    }
    resp
}

pub fn switch(ui: &mut Ui, skin: &Skin, on: &mut bool) -> Response {
    let pal = &skin.pal;
    let (rect, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let off = Palette::mix(pal.track, pal.hover, hover);
        let on_col = Palette::mix(pal.accent, pal.accent_hover, hover);
        let enabled = ui.is_enabled();
        let fill = if enabled { Palette::mix(off, on_col, t) } else { pal.elevated };
        if enabled {
            skin.glow(p, rect, skin.r(10), t * 0.6);
        }
        p.rect_filled(rect, skin.r(10), fill);
        if !pal.dark && t < 0.5 {
            p.rect_stroke(rect, skin.r(10), Stroke::new(1.0, pal.border), StrokeKind::Inside);
        }
        let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, ease_out(t));
        let knob = if pal.dark && t < 0.5 {
            Palette::mix(pal.dim, Color32::WHITE, 0.4)
        } else {
            Color32::WHITE
        };
        p.circle_filled(pos2(x, rect.center().y), 7.0, if enabled { knob } else { pal.faint });
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, ""));
    pointer(resp, true)
}

pub fn toggle(ui: &mut Ui, skin: &Skin, on: &mut bool, label: &str) -> Response {
    ui.horizontal(|ui| {
        let r = switch(ui, skin, on);
        ui.add_space(4.0);
        let l = ui.add(egui::Label::new(egui::RichText::new(label).color(skin.pal.text)).sense(Sense::click()));
        if l.clicked() && ui.is_enabled() {
            *on = !*on;
            let mut r = r;
            r.mark_changed();
            return r;
        }
        r.union(l)
    })
    .inner
}

pub fn segmented(ui: &mut Ui, skin: &Skin, id: Id, options: &[&str], selected: &mut usize) -> bool {
    let pal = &skin.pal;
    let galleys: Vec<_> = options
        .iter()
        .map(|o| ui.painter().layout_no_wrap(o.to_string(), font_bold(13.0), Color32::PLACEHOLDER))
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 26.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 34.0), Sense::hover());
    let mut changed = false;
    let mut x = rect.left() + 3.0;
    let mut rects = Vec::new();
    for (i, w) in widths.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*w, 28.0));
        let resp = ui
            .interact(r, id.with(i), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        rects.push(r);
        x += w;
    }
    let sel = (*selected).min(rects.len().saturating_sub(1));
    let target = rects.get(sel).copied().unwrap_or(rect);
    let ax = ui.ctx().animate_value_with_time(id.with("x"), target.left() - rect.left(), 0.18) + rect.left();
    let aw = ui.ctx().animate_value_with_time(id.with("w"), target.width(), 0.18);
    let p = ui.painter();
    p.rect_filled(rect, skin.r(8), pal.elevated);
    p.rect_stroke(rect, skin.r(8), Stroke::new(1.0, pal.border), StrokeKind::Inside);
    let pill = Rect::from_min_size(pos2(ax, rect.top() + 3.0), vec2(aw, 28.0));
    let pill_fill = if pal.dark { pal.hover } else { pal.card };
    p.rect_filled(pill, skin.r(6), pill_fill);
    p.rect_stroke(
        pill,
        skin.r(6),
        Stroke::new(1.0, Palette::mix(pal.border, pal.dim, 0.25)),
        StrokeKind::Inside,
    );
    for (i, (g, r)) in galleys.into_iter().zip(rects.iter()).enumerate() {
        let col = if i == sel { pal.text } else { pal.dim };
        p.galley(r.center() - g.size() / 2.0, g, col);
    }
    changed
}

// Language menu with flags. The first entry follows the system language.
pub fn language_combo(ui: &mut Ui, salt: &str, width: f32, settings: &mut crate::settings::Settings) {
    use crate::i18n::Lang;
    const FLAG_H: f32 = 13.0;
    let ctx = ui.ctx().clone();
    let auto = settings.language_auto == Some(true);
    let mut choice: Option<Option<Lang>> = None;
    egui::ComboBox::from_id_salt(salt)
        .width(width)
        .height(420.0)
        .selected_text((
            super::flags::image(&ctx, settings.language, FLAG_H),
            settings.language.native_name(),
        ))
        .show_ui(ui, |ui| {
            let system = Lang::detect_system();
            let label = format!("{} ({})", settings.language.tr().lang_auto, system.native_name());
            if ui
                .selectable_label(auto, (super::flags::image(&ctx, system, FLAG_H), label))
                .clicked()
            {
                choice = Some(None);
            }
            ui.separator();
            for l in Lang::ALL {
                let selected = !auto && settings.language == l;
                if ui
                    .selectable_label(selected, (super::flags::image(&ctx, l, FLAG_H), l.native_name()))
                    .clicked()
                {
                    choice = Some(Some(l));
                }
            }
        });
    if let Some(c) = choice {
        settings.set_language(c);
    }
}

pub fn spinner(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, time: f64) {
    let start = (time * 5.0) as f32;
    let n = 20;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = start + i as f32 / n as f32 * std::f32::consts::PI * 1.3;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(pts, Stroke::new(2.0, color)));
}

pub fn progress_bar(ui: &mut Ui, skin: &Skin, id: Id, fraction: Option<f32>, active: bool, color: Option<Color32>) {
    let pal = &skin.pal;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let radius = skin.r(3);
    p.rect_filled(rect, radius, pal.track);
    let fill_col = color.unwrap_or(pal.accent);
    match fraction {
        Some(f) => {
            let shown = ui.ctx().animate_value_with_time(id, f.clamp(0.0, 1.0), 0.3);
            if shown > 0.001 {
                let fill = Rect::from_min_size(rect.min, vec2((rect.width() * shown).max(6.0), rect.height()));
                if color.is_none() {
                    skin.glow(p, fill, radius, 0.7);
                }
                p.rect_filled(fill, radius, fill_col);
            }
        }
        None => {
            let time = ui.input(|i| i.time);
            let clip = p.with_clip_rect(rect.intersect(p.clip_rect()));
            let phase = (time * 0.75).fract() as f32;
            let w = rect.width() * 0.28;
            let x = rect.left() - w + (rect.width() + w) * ease_out(phase);
            if color.is_none() {
                skin.glow(
                    p,
                    Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height())).intersect(rect),
                    radius,
                    0.6,
                );
            }
            clip.rect_filled(Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height())), radius, fill_col);
        }
    }
    if active {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}

pub fn skeleton(ui: &mut Ui, skin: &Skin, size: Vec2, radius: u8) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    skeleton_at(ui, skin, rect, radius);
}

pub fn skeleton_at(ui: &Ui, skin: &Skin, rect: Rect, radius: u8) {
    let pal = &skin.pal;
    let time = ui.input(|i| i.time);
    let pulse = 0.5 + 0.5 * ((time * 2.4) as f32).sin();
    ui.painter()
        .rect_filled(rect, skin.r(radius), Palette::mix(pal.elevated, pal.hover, pulse * 0.7));
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

pub struct TimelineResult {
    pub changed: bool,
}

// Editing-style range selector: time ruler on top, in/out brackets on a track below
pub fn timeline(ui: &mut Ui, skin: &Skin, id: Id, duration: f64, start: &mut f64, end: &mut f64) -> TimelineResult {
    let pal = &skin.pal;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::click_and_drag());
    let track = Rect::from_min_max(
        pos2(rect.left() + 8.0, rect.top() + 26.0),
        pos2(rect.right() - 8.0, rect.top() + 62.0),
    );
    let dur = duration.max(0.001);
    let min_gap = (dur * 0.002).clamp(0.1, 1.0).min(dur / 2.0);
    let to_x = |t: f64| track.left() + (t / dur) as f32 * track.width();
    let to_t = |x: f32| (((x - track.left()) / track.width()).clamp(0.0, 1.0) as f64) * dur;
    let mut changed = false;

    let drag_key = id.with("drag");
    let mut dragging: Option<u8> = ui.ctx().data(|d| d.get_temp(drag_key)).flatten();
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.drag_started() || resp.clicked() {
            let ds = (pos.x - to_x(*start)).abs();
            let de = (pos.x - to_x(*end)).abs();
            dragging = Some(if ds <= de { 0 } else { 1 });
        }
        if let Some(h) = dragging {
            // Snap to tenths (or whole seconds on long media) for clean timestamps
            let snap = if dur > 600.0 { 1.0 } else { 0.1 };
            let t = ((to_t(pos.x) / snap).round() * snap).clamp(0.0, dur);
            if h == 0 {
                let nv = t.min(*end - min_gap).max(0.0);
                changed |= (nv - *start).abs() > f64::EPSILON;
                *start = nv;
            } else {
                let nv = t.max(*start + min_gap).min(dur);
                changed |= (nv - *end).abs() > f64::EPSILON;
                *end = nv;
            }
        }
    }
    if !resp.dragged() && !resp.clicked() && !resp.is_pointer_button_down_on() {
        dragging = None;
    }
    ui.ctx().data_mut(|d| d.insert_temp(drag_key, dragging));

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let steps = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0];
        // The step grows with the duration and the tick count is capped, so absurd metadata durations
        // cannot stall the frame; ticks are computed by index to avoid float drift
        let step = steps
            .iter()
            .copied()
            .find(|s| dur / s <= 10.0)
            .unwrap_or_else(|| (dur / 10.0).max(7200.0));
        let minor = step / 5.0;
        let ticks = ((dur / minor + 1e-6).floor() as usize).min(64);
        for k in 0..=ticks {
            let t = k as f64 * minor;
            let x = to_x(t);
            let is_major = k % 5 == 0;
            let h = if is_major { 6.0 } else { 3.0 };
            p.line_segment(
                [pos2(x, track.top() - 4.0 - h), pos2(x, track.top() - 4.0)],
                Stroke::new(1.0, if is_major { pal.faint } else { pal.border }),
            );
            if is_major {
                p.text(
                    pos2(x + 3.0, rect.top()),
                    Align2::LEFT_TOP,
                    crate::fmt::format_time(t, false),
                    font(10.5),
                    pal.faint,
                );
            }
        }
        p.rect_filled(track, skin.r(5), pal.track);
        let sel = Rect::from_min_max(pos2(to_x(*start), track.top()), pos2(to_x(*end), track.bottom()));
        p.rect_filled(
            sel,
            CornerRadius::ZERO,
            Palette::alpha(pal.accent, if pal.dark { 0.22 } else { 0.16 }),
        );
        p.line_segment([sel.left_top(), sel.right_top()], Stroke::new(2.0, pal.accent));
        p.line_segment([sel.left_bottom(), sel.right_bottom()], Stroke::new(2.0, pal.accent));

        let hover_pos = resp.hover_pos();
        for (i, t) in [(0u8, *start), (1u8, *end)] {
            let x = to_x(t);
            let near = hover_pos.is_some_and(|hp| (hp.x - x).abs() < 12.0);
            let a = ui
                .ctx()
                .animate_bool_with_time(id.with(("hh", i)), near || dragging == Some(i), 0.12);
            let w = 3.5 + a * 1.5;
            let dir = if i == 0 { 1.0 } else { -1.0 };
            let bar = Rect::from_min_max(pos2(x - w / 2.0, track.top() - 1.0), pos2(x + w / 2.0, track.bottom() + 1.0));
            skin.glow(p, bar, skin.r(1), 0.5 + a * 0.6);
            p.rect_filled(bar, skin.r(1), pal.accent);
            for y in [track.top() - 1.0, track.bottom() + 1.0 - w] {
                let serif = Rect::from_min_size(pos2(if dir > 0.0 { x - w / 2.0 } else { x + w / 2.0 - 10.0 }, y), vec2(10.0, w));
                p.rect_filled(serif, skin.r(1), pal.accent);
            }
            if a > 0.01 {
                let label = crate::fmt::format_time(t, true);
                let g = p.layout_no_wrap(label, mono(11.0), pal.on_accent);
                let tag = Rect::from_center_size(pos2(x, rect.top() + 9.0), g.size() + vec2(10.0, 4.0));
                let tag = tag.translate(vec2(
                    (rect.left() - tag.left()).max(0.0) + (rect.right() - tag.right()).min(0.0),
                    0.0,
                ));
                p.rect_filled(tag, skin.r(4), Palette::alpha(pal.accent, a));
                p.galley(tag.center() - g.size() / 2.0, g, Palette::alpha(pal.on_accent, a));
            }
        }
    }
    let near_handle = resp
        .hover_pos()
        .is_some_and(|hp| (hp.x - to_x(*start)).abs() < 12.0 || (hp.x - to_x(*end)).abs() < 12.0);
    if near_handle || dragging.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    TimelineResult { changed }
}

pub fn empty_state(ui: &mut Ui, skin: &Skin, icon: Icon, title: &str, text: &str) {
    let pal = &skin.pal;
    ui.vertical_centered(|ui| {
        ui.add_space(48.0);
        let (rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, skin.r(16), pal.card);
        p.rect_stroke(rect, skin.r(16), Stroke::new(1.0, pal.border), StrokeKind::Inside);
        icons::paint(p, icons::square(rect.center(), 26.0), icon, pal.accent);
        ui.add_space(16.0);
        ui.label(egui::RichText::new(title).font(font_bold(17.0)).color(pal.text));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(text).color(pal.dim));
    });
}
