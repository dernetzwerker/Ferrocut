// Custom window frame: macOS, Linux (GNOME/Adwaita) and Windows (Fluent) style title bars,
// plus edge resizing for the undecorated window

use crate::app::App;
use crate::settings::TitleBar;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{Palette, font, font_bold};
use egui::viewport::ResizeDirection;
use egui::{Align2, Color32, CursorIcon, Frame, Id, Painter, Pos2, Rect, Sense, Stroke, Ui, ViewportCommand, pos2, vec2};

pub const BAR_HEIGHT: f32 = 38.0;

#[derive(Clone, Copy)]
enum Btn {
    Close,
    Min,
    Max,
}

fn glyph(p: &Painter, c: Pos2, btn: Btn, maximized: bool, size: f32, stroke: Stroke) {
    let h = size / 2.0;
    match btn {
        Btn::Close => {
            p.line_segment([c + vec2(-h, -h), c + vec2(h, h)], stroke);
            p.line_segment([c + vec2(-h, h), c + vec2(h, -h)], stroke);
        }
        Btn::Min => {
            p.line_segment([c + vec2(-h, 0.0), c + vec2(h, 0.0)], stroke);
        }
        Btn::Max if maximized => {
            let o = size * 0.22;
            p.rect_stroke(
                Rect::from_center_size(c + vec2(-o, o), vec2(size - o, size - o)),
                1.0,
                stroke,
                egui::StrokeKind::Middle,
            );
            p.line_segment([c + vec2(-h + o, -h), c + vec2(h, -h)], stroke);
            p.line_segment([c + vec2(h, -h), c + vec2(h, h - o)], stroke);
        }
        Btn::Max => {
            p.rect_stroke(Rect::from_center_size(c, vec2(size, size)), 1.0, stroke, egui::StrokeKind::Middle);
        }
    }
}

fn command(ctx: &egui::Context, btn: Btn, maximized: bool) {
    let cmd = match btn {
        Btn::Close => ViewportCommand::Close,
        Btn::Min => ViewportCommand::Minimized(true),
        Btn::Max => ViewportCommand::Maximized(!maximized),
    };
    ctx.send_viewport_cmd(cmd);
}

impl App {
    pub fn title_bar(&mut self, ui: &mut Ui) {
        let style = self.settings.appearance.effects.title_bar;
        if style == TitleBar::Native {
            return;
        }
        let skin = self.skin;
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        let (maximized, focused) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.focused));
        egui::Panel::top("titlebar")
            .exact_size(BAR_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(skin.surface(pal.sidebar)))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                // Background drag area first, so the buttons added later receive the clicks
                let drag = ui.interact(rect, Id::unique("titlebar-drag"), Sense::click_and_drag());
                if drag.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                } else if drag.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                let p = ui.painter().clone();
                p.line_segment(
                    [rect.left_bottom() - vec2(0.0, 0.5), rect.right_bottom() - vec2(0.0, 0.5)],
                    Stroke::new(1.0, pal.border),
                );
                let title_col = if focused { pal.dim } else { pal.faint };
                match style {
                    TitleBar::MacOs => {
                        p.text(rect.center(), Align2::CENTER_CENTER, "Ferrocut", font_bold(13.0), title_col);
                        mac_buttons(ui, &ctx, rect, maximized, focused);
                    }
                    TitleBar::Linux => {
                        p.text(rect.center(), Align2::CENTER_CENTER, "Ferrocut", font_bold(13.5), title_col);
                        linux_buttons(ui, &ctx, rect, maximized, &pal);
                    }
                    TitleBar::Windows | TitleBar::Native => {
                        let icon = Rect::from_center_size(pos2(rect.left() + 22.0, rect.center().y), vec2(18.0, 18.0));
                        p.rect_filled(icon, skin.r(4), pal.accent);
                        icons::paint(&p, icons::square(icon.center(), 11.0), Icon::Cut, pal.on_accent);
                        p.text(
                            pos2(icon.right() + 10.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            "Ferrocut",
                            font(12.5),
                            title_col,
                        );
                        windows_buttons(ui, &ctx, rect, maximized, &pal);
                    }
                }
            });
    }

    // Lets the undecorated window be resized from its edges and corners
    pub fn resize_edges(&self, ctx: &egui::Context) {
        if self.settings.appearance.effects.title_bar == TitleBar::Native {
            return;
        }
        let (maximized, pos, pressed, rect) = ctx.input(|i| {
            (
                i.viewport().maximized.unwrap_or(false),
                i.pointer.hover_pos(),
                i.pointer.primary_pressed(),
                i.content_rect(),
            )
        });
        let Some(pos) = pos else { return };
        if maximized {
            return;
        }
        const M: f32 = 6.0;
        const CORNER: f32 = 14.0;
        let l = pos.x - rect.left() < M;
        let r = rect.right() - pos.x < M;
        let t = pos.y - rect.top() < M;
        let b = rect.bottom() - pos.y < M;
        let lc = pos.x - rect.left() < CORNER;
        let rc = rect.right() - pos.x < CORNER;
        let tc = pos.y - rect.top() < CORNER;
        let bc = rect.bottom() - pos.y < CORNER;
        let dir = match () {
            _ if (t && lc) || (l && tc) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
            _ if (t && rc) || (r && tc) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
            _ if (b && lc) || (l && bc) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
            _ if (b && rc) || (r && bc) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
            _ if l => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
            _ if r => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
            _ if t => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
            _ if b => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
            _ => None,
        };
        if let Some((dir, icon)) = dir {
            ctx.set_cursor_icon(icon);
            if pressed {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }
}

fn mac_buttons(ui: &mut Ui, ctx: &egui::Context, bar: Rect, maximized: bool, focused: bool) {
    let colors = [
        (Btn::Close, Color32::from_rgb(0xFF, 0x5F, 0x57)),
        (Btn::Min, Color32::from_rgb(0xFE, 0xBC, 0x2E)),
        (Btn::Max, Color32::from_rgb(0x28, 0xC8, 0x40)),
    ];
    let group = Rect::from_min_size(pos2(bar.left() + 8.0, bar.top()), vec2(70.0, bar.height()));
    // Glyphs appear on all three lights when the group is hovered, like on macOS
    let group_hover = ui.rect_contains_pointer(group);
    let p = ui.painter().clone();
    for (i, (btn, col)) in colors.into_iter().enumerate() {
        let c = pos2(bar.left() + 20.0 + i as f32 * 20.0, bar.center().y);
        let hit = Rect::from_center_size(c, vec2(18.0, 18.0));
        let resp = ui.interact(hit, Id::unique(("mac-btn", i)), Sense::click());
        let fill = if focused || group_hover {
            if resp.is_pointer_button_down_on() {
                Palette::mix(col, Color32::BLACK, 0.2)
            } else {
                col
            }
        } else {
            Color32::from_gray(if ui.visuals().dark_mode { 0x4A } else { 0xCF })
        };
        p.circle_filled(c, 6.2, fill);
        p.circle_stroke(c, 6.2, Stroke::new(0.6, Color32::from_black_alpha(40)));
        if group_hover {
            let g = Color32::from_black_alpha(150);
            match btn {
                Btn::Max => {
                    // Two small triangles, the macOS full-size glyph
                    let s = 2.6;
                    p.add(egui::Shape::convex_polygon(
                        vec![c + vec2(-s, -s), c + vec2(s * 0.6, -s), c + vec2(-s, s * 0.6)],
                        g,
                        Stroke::NONE,
                    ));
                    p.add(egui::Shape::convex_polygon(
                        vec![c + vec2(s, s), c + vec2(-s * 0.6, s), c + vec2(s, -s * 0.6)],
                        g,
                        Stroke::NONE,
                    ));
                }
                _ => glyph(&p, c, btn, maximized, 5.2, Stroke::new(1.3, g)),
            }
        }
        if resp.clicked() {
            command(ctx, btn, maximized);
        }
    }
}

fn linux_buttons(ui: &mut Ui, ctx: &egui::Context, bar: Rect, maximized: bool, pal: &Palette) {
    let p = ui.painter().clone();
    for (i, btn) in [Btn::Close, Btn::Max, Btn::Min].into_iter().enumerate() {
        let c = pos2(bar.right() - 22.0 - i as f32 * 32.0, bar.center().y);
        let hit = Rect::from_center_size(c, vec2(26.0, 26.0));
        let resp = ui.interact(hit, Id::unique(("gnome-btn", i)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        let base = Palette::mix(pal.elevated, pal.hover, 0.4);
        let fill = Palette::mix(base, Palette::mix(pal.hover, pal.text, 0.12), hover);
        let fill = if resp.is_pointer_button_down_on() {
            Palette::mix(fill, pal.text, 0.15)
        } else {
            fill
        };
        p.circle_filled(c, 12.0, fill);
        glyph(&p, c, btn, maximized, 7.0, Stroke::new(1.5, pal.text));
        if resp.clicked() {
            command(ctx, btn, maximized);
        }
    }
}

fn windows_buttons(ui: &mut Ui, ctx: &egui::Context, bar: Rect, maximized: bool, pal: &Palette) {
    let p = ui.painter().clone();
    let w = 46.0;
    for (i, btn) in [Btn::Close, Btn::Max, Btn::Min].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(bar.right() - w * (i as f32 + 1.0), bar.top()), vec2(w, bar.height() - 1.0));
        let resp = ui.interact(r, Id::unique(("win-btn", i)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
        let close = matches!(btn, Btn::Close);
        let hover_col = if close { Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { pal.hover };
        if hover > 0.0 {
            p.rect_filled(r, 0.0, Palette::alpha(hover_col, hover));
        }
        let fg = if close {
            Palette::mix(pal.text, Color32::WHITE, hover)
        } else {
            pal.text
        };
        glyph(&p, r.center(), btn, maximized, 9.0, Stroke::new(1.0, fg));
        if resp.clicked() {
            command(ctx, btn, maximized);
        }
    }
}
