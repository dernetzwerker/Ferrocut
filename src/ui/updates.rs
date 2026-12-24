// Update notice in the bottom-right corner: a new Ferrocut version (one click to download, verify,
// swap in and restart) and newer tool releases (one click to install them)

use crate::app::{App, update_fail_text};
use crate::i18n::Tr;
use crate::installer::Stage;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{Palette, font, font_bold};
use crate::ui::widgets::{self as w, Skin};
use egui::{Align2, Color32, Frame, Id, Margin, RichText, Sense, Ui, vec2};

const CARD_W: f32 = 340.0;

// Text and progress for one stage of the self-update
pub fn stage_line(t: &Tr, stage: &Stage) -> (String, Option<f32>) {
    match stage {
        Stage::Downloading { done, total } => {
            let size = match total {
                Some(tot) => format!("{} / {}", crate::fmt::format_bytes(*done), crate::fmt::format_bytes(*tot)),
                None => crate::fmt::format_bytes(*done),
            };
            let frac = total.filter(|t| *t > 0).map(|t| (*done as f64 / t as f64).clamp(0.0, 1.0) as f32);
            (format!("{} {size}", t.inst_downloading), frac)
        }
        Stage::Waiting => (t.inst_waiting.to_string(), None),
        Stage::Resolving => (t.inst_resolving.to_string(), None),
        // The new build is verified and then test-started before it replaces the old one
        Stage::Verifying | Stage::Extracting => (t.inst_verifying.to_string(), None),
        Stage::Done(_) | Stage::UpToDate(_) | Stage::Failed(_) | Stage::Unsupported(_) => (String::new(), None),
    }
}

fn separator(ui: &mut Ui, skin: &Skin) {
    ui.add_space(10.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, skin.pal.border);
    ui.add_space(10.0);
}

impl App {
    pub fn update_card_visible(&self) -> bool {
        let u = &self.updates;
        !u.dismissed && (u.count() > 0 || u.running || u.restart.is_some())
    }

    // Draws the notice and returns the height it takes, so toasts can stack above it
    pub fn update_card(&mut self, ctx: &egui::Context) -> f32 {
        if !self.update_card_visible() {
            return 0.0;
        }
        let skin = self.skin;
        let pal = skin.pal;
        let t = self.tr();
        let shadow = egui::Shadow {
            offset: [0, 6],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(if pal.dark { 110 } else { 45 }),
        };
        let resp = egui::Area::new(Id::unique("update-card"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-20.0, -20.0))
            .constrain(true)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(if pal.dark { pal.elevated } else { pal.card })
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(skin.r(12))
                    .inner_margin(Margin::same(16))
                    .shadow(shadow)
                    .show(ui, |ui| {
                        ui.set_width(CARD_W);
                        self.update_card_body(ui, &skin, t);
                    });
            })
            .response;
        // Toasts sit above the card with the usual gap
        resp.rect.height() + 8.0
    }

    fn update_card_body(&mut self, ui: &mut Ui, skin: &Skin, t: &'static Tr) {
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            icons::paint(ui.painter(), r, Icon::Download, pal.accent);
            ui.label(RichText::new(t.upd_title).font(font_bold(14.5)).color(pal.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if w::icon_button(ui, skin, Icon::Close, t.upd_later, None).clicked() {
                    self.updates.dismissed = true;
                }
            });
        });

        let show_app = self.updates.app.is_some() || self.updates.restart.is_some();
        if show_app {
            ui.add_space(8.0);
            self.app_block(ui, skin, t, &ctx);
        }

        if !self.updates.tools.is_empty() {
            if show_app {
                separator(ui, skin);
            } else {
                ui.add_space(8.0);
            }
            ui.label(RichText::new(t.upd_tools).font(font_bold(13.5)).color(pal.text));
            ui.add_space(4.0);
            let installing = self.install.as_ref().is_some_and(|i| i.running);
            let ver_of = |c: crate::installer::Component| -> String {
                use crate::installer::Component;
                let ts = self.tools.as_ref();
                let v = match c {
                    Component::YtDlp => ts.and_then(|s| s.ytdlp.version.clone()),
                    Component::Ffmpeg => ts.and_then(|s| s.ffmpeg.version.clone()),
                    // Only the runtime's name is known here, not its version
                    Component::Deno => None,
                };
                crate::fmt::clean_display(&v.unwrap_or_default(), 24)
            };
            for u in &self.updates.tools {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(u.component.name()).font(font_bold(13.0)).color(pal.text));
                    let cur = ver_of(u.component);
                    let line = if cur.is_empty() {
                        format!("→ {}", crate::fmt::clean_display(&u.latest, 32))
                    } else {
                        format!("{cur} → {}", crate::fmt::clean_display(&u.latest, 32))
                    };
                    ui.label(RichText::new(line).font(font(12.5)).color(pal.dim));
                });
            }
            ui.add_space(8.0);
            if installing {
                if let Some(st) = &self.install {
                    crate::ui::settings_page::install_progress(ui, skin, t, st);
                }
                ui.add_space(6.0);
                if w::secondary_button(ui, skin, t.cancel, Some(Icon::Close)).clicked() {
                    self.engine.cancel_install();
                }
            } else {
                let enabled = !self.updates.running;
                if w::primary_button(
                    ui,
                    skin,
                    t.upd_tools_btn,
                    Some(Icon::Download),
                    enabled,
                    vec2(ui.available_width(), 34.0),
                )
                .clicked()
                {
                    self.install_tool_updates(&ctx);
                }
            }
        }
    }

    fn app_block(&mut self, ui: &mut Ui, skin: &Skin, t: &'static Tr, ctx: &egui::Context) {
        let pal = skin.pal;
        let rel = self.updates.app.clone();
        let version = rel.as_ref().map(|r| r.version.clone()).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t.upd_app.replace("{v}", &version))
                    .font(font_bold(13.5))
                    .color(pal.text),
            );
            if let Some(r) = &rel {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.hyperlink_to(RichText::new(t.upd_whats_new).font(font(12.5)), &r.page);
                });
            }
        });
        ui.label(
            RichText::new(t.upd_installed.replace("{v}", crate::updater::VERSION))
                .font(font(12.0))
                .color(pal.faint),
        );
        ui.add_space(8.0);
        let full = vec2(ui.available_width(), 34.0);

        if self.updates.restart.is_some() {
            ui.add(egui::Label::new(RichText::new(t.upd_installed_ok).font(font(12.5)).color(pal.success)).wrap());
            ui.add_space(8.0);
            if w::primary_button(ui, skin, t.upd_restart, Some(Icon::Retry), true, full).clicked() {
                self.restart_into_update(ctx);
            }
            return;
        }

        if self.updates.running {
            let stage = self.updates.stage.clone().unwrap_or(Stage::Waiting);
            let (text, frac) = stage_line(t, &stage);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                w::spinner(ui.painter(), r.center(), 6.0, pal.accent, ui.input(|i| i.time));
                ui.label(RichText::new(text).font(font(12.5)).color(pal.dim));
            });
            ui.add_space(4.0);
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 8.0;
                w::progress_bar(ui, skin, Id::unique("self-update-bar"), frac, true, None);
            });
            ui.add_space(8.0);
            if w::secondary_button(ui, skin, t.cancel, Some(Icon::Close)).clicked() {
                self.cancel_self_update();
            }
            return;
        }

        if let Some(fail) = &self.updates.error {
            let msg = update_fail_text(t, fail);
            ui.add(
                egui::Label::new(RichText::new(msg).font(font(12.5)).color(pal.danger))
                    .wrap()
                    .selectable(true),
            );
            ui.add_space(8.0);
        }

        let Some(rel) = rel else { return };
        // No automatic route: no build for this system, or a folder Ferrocut can't write to
        let manual_only = rel.asset.is_none()
            || matches!(
                self.updates.error,
                Some(crate::updater::Fail::NotWritable(_) | crate::updater::Fail::NoChecksum)
            );
        if manual_only {
            if rel.asset.is_none() {
                w::hint(ui, skin, t.upd_unsupported);
                ui.add_space(8.0);
            }
            if w::primary_button(ui, skin, t.upd_open_page, Some(Icon::Download), true, full).clicked() {
                ctx.open_url(egui::OpenUrl::new_tab(rel.page.clone()));
            }
            return;
        }
        let enabled = !self.install.as_ref().is_some_and(|i| i.running);
        if w::primary_button(ui, skin, t.upd_install, Some(Icon::Download), enabled, full).clicked() {
            self.start_self_update(ctx);
        }
        if let Some(asset) = &rel.asset
            && asset.size > 0
        {
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("{} · {}", asset.name, crate::fmt::format_bytes(asset.size)))
                    .font(font(11.5))
                    .color(Palette::alpha(pal.faint, 0.9)),
            );
        }
    }
}
