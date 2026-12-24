// Editor page: cut local files with frame previews at the in and out points

use crate::app::App;
use crate::fmt::format_time;
use crate::ui::download::trim_controls;
use crate::ui::icons::{self, Icon};
use crate::ui::preview::Owner;
use crate::ui::theme::{font, font_bold, mono};
use crate::ui::widgets::{self as w, Tone};
use egui::{Color32, Id, RichText, Sense, Ui, pos2, vec2};

impl App {
    pub fn page_editor(&mut self, ui: &mut Ui) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        self.page_header(ui, t.editor_title, t.editor_sub);

        let ffmpeg_ok = self.tools.as_ref().is_some_and(|ts| ts.ffmpeg.ok() && ts.ffprobe.ok());
        if self.editor.is_none() {
            w::empty_state(ui, &skin, Icon::Cut, t.editor_empty_title, t.editor_empty_text);
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                if w::primary_button(ui, &skin, t.open_file_btn, Some(Icon::Folder), ffmpeg_ok, vec2(200.0, 40.0)).clicked() {
                    self.pick_editor_file();
                }
                if !ffmpeg_ok {
                    ui.add_space(6.0);
                    ui.label(RichText::new(t.hint_ffmpeg).color(pal.warning));
                }
            });
            return;
        }

        let mut pick_new = false;
        let mut save = false;
        let mut preview = false;
        let mut frames_changed = false;
        // Taken out while the page draws it, so the preview below can use the rest of the app
        if let Some(mut ed) = self.editor.take() {
            let req = ed.req;
            w::panel(ui, &skin, |ui| {
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Film, 20.0, pal.dim);
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 200.0).max(120.0));
                        let name = ed.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        ui.add(egui::Label::new(RichText::new(name).font(font_bold(14.5)).color(pal.text)).truncate());
                        let dir = ed.path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                        ui.add(egui::Label::new(RichText::new(dir).font(font(12.5)).color(pal.faint)).truncate());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if w::secondary_button(ui, &skin, t.change, Some(Icon::Folder)).clicked() {
                            pick_new = true;
                        }
                        if let Some(d) = ed.duration {
                            w::tag(ui, &skin, &format_time(d, false), Some(Icon::Clock), Tone::Neutral);
                        }
                    });
                });
                w::divider(ui, &skin);

                if ed.loading {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        w::spinner(ui.painter(), r.center(), 6.0, pal.accent, ui.input(|i| i.time));
                        ui.label(RichText::new(t.analyzing).color(pal.dim));
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                } else if let Some(err) = &ed.error {
                    ui.horizontal(|ui| {
                        icons::show(ui, Icon::Alert, 16.0, pal.danger);
                        ui.label(RichText::new(err).color(pal.danger));
                    });
                } else if let Some(duration) = ed.duration {
                    if ed.has_video {
                        let gap = 12.0;
                        let tile_w = (ui.available_width() - gap) / 2.0;
                        let tile = vec2(tile_w, tile_w * 9.0 / 16.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (i, (label, at)) in [(t.start, ed.trim.start), (t.end, ed.trim.end)].into_iter().enumerate() {
                                let (rect, _) = ui.allocate_exact_size(tile, Sense::hover());
                                let f = &ed.frames[i];
                                ui.painter().rect_filled(rect, skin.r(8), Color32::from_gray(8));
                                match &f.texture {
                                    Some(tex) => {
                                        // paint_at fills the rect, so fit it first to keep portrait videos undistorted
                                        let ts = tex.resolution_vec2();
                                        let scale = (rect.width() / ts.x.max(1.0)).min(rect.height() / ts.y.max(1.0));
                                        let fit = egui::Rect::from_center_size(rect.center(), ts * scale);
                                        egui::Image::new((tex.id(), fit.size())).corner_radius(skin.r(8)).paint_at(ui, fit);
                                        if f.inflight.is_some() || f.want != f.have {
                                            ui.painter().rect_filled(rect, skin.r(8), Color32::from_black_alpha(80));
                                            w::spinner(ui.painter(), rect.center(), 11.0, Color32::WHITE, ui.input(|x| x.time));
                                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                                        }
                                    }
                                    None => w::skeleton_at(ui, &skin, rect, 8),
                                }
                                let text = format!("{label}  {}", format_time(at, true));
                                let g = ui.painter().layout_no_wrap(text, mono(12.0), Color32::WHITE);
                                let tag = egui::Rect::from_min_size(
                                    pos2(rect.left() + 10.0, rect.bottom() - 10.0 - 22.0),
                                    vec2(g.size().x + 14.0, 22.0),
                                );
                                ui.painter().rect_filled(tag, skin.r(5), Color32::from_black_alpha(170));
                                ui.painter()
                                    .galley(pos2(tag.left() + 7.0, tag.center().y - g.size().y / 2.0), g, Color32::WHITE);
                            }
                        });
                        ui.add_space(12.0);
                    } else {
                        ui.horizontal(|ui| {
                            icons::show(ui, Icon::Music, 18.0, pal.dim);
                            ui.label(RichText::new(t.audio_file).color(pal.dim));
                        });
                        ui.add_space(8.0);
                    }
                    if trim_controls(ui, &skin, t, Id::unique(("ed-tl", req)), duration, &mut ed.trim) {
                        frames_changed = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        w::toggle(ui, &skin, &mut ed.trim.precise, t.precise).on_hover_text(t.precise_tip);
                        ui.add_space(18.0);
                        w::toggle(ui, &skin, &mut ed.trim.keep_full, t.keep_original);
                    });
                    if !ed.trim.keep_full {
                        ui.label(RichText::new(t.delete_original_warn).font(font(12.5)).color(pal.warning));
                    }
                    self.preview_panel(ui, Owner::Editor(req), &ed.trim);
                    w::divider(ui, &skin);
                    let row = vec2(ui.available_width(), 44.0);
                    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ok = ffmpeg_ok && ed.trim.end > ed.trim.start;
                        if w::primary_button(ui, &skin, t.save_clip, Some(Icon::Cut), ok, vec2(190.0, 42.0)).clicked() {
                            save = true;
                        }
                        ui.add_space(6.0);
                        ui.add_enabled_ui(ok, |ui| {
                            let button = w::secondary_button(ui, &skin, t.pv_show, Some(Icon::Play));
                            preview = button.on_hover_text(t.pv_tip).clicked();
                        });
                    });
                }
            });
            self.editor = Some(ed);
        }
        if frames_changed {
            self.editor_frames_changed(App::now(&ctx));
        }
        if pick_new {
            self.pick_editor_file();
        }
        if preview {
            self.preview_editor_clip(&ctx);
        }
        if save {
            self.save_editor_clip(&ctx);
        }
    }

    pub fn pick_editor_file(&mut self) {
        let start_dir = self
            .editor
            .as_ref()
            .and_then(|e| e.path.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| self.settings.output_dir.clone());
        let picked = rfd::FileDialog::new()
            .set_directory(start_dir)
            .add_filter(
                "Media",
                &[
                    "mp4", "m4v", "mkv", "webm", "mov", "avi", "flv", "wmv", "mpg", "mpeg", "ts", "m2ts", "3gp", "ogv", "mp3", "m4a",
                    "aac", "opus", "ogg", "oga", "flac", "wav", "weba", "mka",
                ],
            )
            .pick_file();
        if let Some(p) = picked {
            self.open_in_editor(p);
        }
    }
}
