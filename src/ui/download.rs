// Download page: link bar, detection, media summary, quality, cutting, destination

use crate::app::{App, Page, ProbeState, TrimUi, error_hint, error_title, method_label};
use crate::detect::Method;
use crate::fmt::{format_bytes, format_time, parse_time};
use crate::media::quality_label;
use crate::settings::{AudioFormat, Quality, VideoContainer};
use crate::ui::icons::{self, Icon};
use crate::ui::preview::Owner;
use crate::ui::theme::{font, font_bold, mono};
use crate::ui::widgets::{self as w, Skin, Tone};
use egui::{Frame, Id, Margin, RichText, Sense, Stroke, Ui, vec2};

impl App {
    pub fn page_download(&mut self, ui: &mut Ui) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        self.page_header(ui, t.download_title, t.download_sub);
        self.tool_banner(ui);

        // Link bar
        let edit_id = Id::unique("url-input");
        let focused = ctx.memory(|m| m.has_focus(edit_id));
        let border = if focused { pal.accent } else { pal.border };
        let focus_t = ctx.animate_bool_with_time(edit_id.with("glow"), focused, 0.2);
        let glow_slot = ui.painter().add(egui::Shape::Noop);
        let bar = Frame::new()
            .fill(skin.surface(pal.card))
            .stroke(Stroke::new(if focused { 1.5 } else { 1.0 }, border))
            .corner_radius(skin.r(10))
            .inner_margin(Margin {
                left: 14,
                right: 8,
                top: 7,
                bottom: 7,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Link, 16.0, if focused { pal.accent } else { pal.faint });
                    let tail = 92.0 + if self.url_input.is_empty() { 0.0 } else { 36.0 };
                    let edit = egui::TextEdit::singleline(&mut self.url_input)
                        .id(edit_id)
                        .hint_text(RichText::new(t.url_hint).color(pal.faint))
                        .font(font(15.0))
                        .frame(Frame::NONE)
                        .margin(Margin::symmetric(4, 6))
                        .min_size(vec2(0.0, 34.0))
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width((ui.available_width() - tail).max(120.0))
                        .char_limit(20_000);
                    let resp = ui.add(edit);
                    if resp.changed() {
                        self.on_input_changed(&ctx);
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && self.detection.is_some() {
                        self.probe_now(&ctx);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if w::secondary_button(ui, &skin, t.paste, Some(Icon::Paste)).clicked() {
                            self.paste_from_clipboard(&ctx);
                        }
                        if !self.url_input.is_empty() && w::icon_button(ui, &skin, Icon::Close, t.clear, None).clicked() {
                            self.url_input.clear();
                            self.on_input_changed(&ctx);
                        }
                    });
                });
            });
        if let Some(s) = skin.glow_shape(bar.response.rect, skin.r(10), focus_t * 0.8) {
            ui.painter().set(glow_slot, s);
        }

        // Detection line
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.add_space(4.0);
            if let Some(det) = &self.detection {
                let source = det.platform.map(|p| p.name().to_string()).unwrap_or_else(|| det.host.clone());
                ui.label(RichText::new(source).font(font_bold(13.0)).color(pal.text));
                ui.label(RichText::new(method_label(t, det.method)).font(font_bold(13.0)).color(pal.accent));
                let sub = match det.method {
                    Method::Extractor => t.method_extractor_sub,
                    Method::Direct => t.method_direct_sub,
                    Method::Stream => t.method_stream_sub,
                    Method::Generic => t.method_generic_sub,
                };
                ui.label(RichText::new(sub).font(font(12.5)).color(pal.faint));
            } else if !self.url_input.trim().is_empty() {
                ui.label(RichText::new(t.no_link).font(font(12.5)).color(pal.warning));
            } else {
                ui.label(RichText::new(" ").font(font(12.5)));
            }
        });
        if self.multi.len() > 1 {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.multi_found.replace("{n}", &self.multi.len().to_string()))
                        .font(font(13.0))
                        .color(pal.dim),
                );
                if w::link_button(ui, &skin, t.add_all).clicked() {
                    self.enqueue_multi(&ctx);
                }
            });
        }
        ui.add_space(14.0);

        match &self.probe {
            ProbeState::Idle => w::empty_state(ui, &skin, Icon::Download, t.empty_title, t.empty_text),
            ProbeState::Loading { .. } => {
                w::panel(ui, &skin, |ui| {
                    ui.horizontal_top(|ui| {
                        w::skeleton(ui, &skin, vec2(224.0, 126.0), 8);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.add_space(4.0);
                            w::skeleton(ui, &skin, vec2(ui.available_width() * 0.75, 16.0), 4);
                            w::skeleton(ui, &skin, vec2(ui.available_width() * 0.4, 12.0), 4);
                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                w::spinner(ui.painter(), r.center(), 6.0, pal.accent, ui.input(|i| i.time));
                                ui.label(RichText::new(t.fetching).color(pal.dim));
                            });
                        });
                    });
                });
            }
            ProbeState::Failed { failure } => {
                let failure = failure.clone();
                w::panel(ui, &skin, |ui| {
                    ui.horizontal_top(|ui| {
                        icons::show(ui, Icon::Alert, 20.0, pal.danger);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(error_title(t, failure.kind)).font(font_bold(15.0)).color(pal.text));
                            ui.add(egui::Label::new(RichText::new(error_hint(t, failure.kind)).color(pal.dim)).wrap());
                            if failure.js_warning {
                                ui.add(egui::Label::new(RichText::new(t.hint_js).color(pal.warning)).wrap());
                            }
                            if !failure.detail.is_empty() {
                                egui::CollapsingHeader::new(RichText::new(t.details).font(font(12.5)).color(pal.faint))
                                    .id_salt("probe-err")
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(RichText::new(&failure.detail).font(mono(12.0)).color(pal.dim))
                                                .selectable(true),
                                        );
                                    });
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if w::secondary_button(ui, &skin, t.retry, Some(Icon::Retry)).clicked() {
                                    self.probe_now(&ctx);
                                }
                                if failure.kind.escalatable() && w::secondary_button(ui, &skin, t.open_shield, Some(Icon::Shield)).clicked()
                                {
                                    self.page = Page::Settings;
                                }
                            });
                        });
                    });
                });
            }
            ProbeState::Ready { .. } => self.download_ready(ui),
        }
    }

    fn tool_banner(&mut self, ui: &mut Ui) {
        let installing = self.install.as_ref().is_some_and(|i| i.running);
        let Some(tools) = self.tools.clone() else { return };
        let missing = self.missing_components();
        let essential_missing = !tools.ytdlp.ok() || !tools.ffmpeg.ok();
        if !essential_missing && !installing {
            return;
        }
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        let names: Vec<&str> = missing.iter().map(|c| c.name()).collect();
        w::panel(ui, &skin, |ui| {
            ui.horizontal(|ui| {
                icons::show(
                    ui,
                    if installing { Icon::Download } else { Icon::Alert },
                    18.0,
                    if installing { pal.accent } else { pal.warning },
                );
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 230.0).max(200.0));
                    let title = if installing {
                        t.inst_title.to_string()
                    } else {
                        t.tools_missing.replace("{tools}", &names.join(", "))
                    };
                    ui.label(RichText::new(title).font(font_bold(14.0)).color(pal.text));
                    ui.add(egui::Label::new(RichText::new(t.inst_desc).font(font(12.5)).color(pal.dim)).wrap());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !installing
                        && w::primary_button(ui, &skin, t.inst_missing_btn, Some(Icon::Download), true, vec2(200.0, 38.0)).clicked()
                    {
                        self.start_install(&ctx, missing.clone());
                    }
                });
            });
            if let Some(st) = &self.install {
                ui.add_space(8.0);
                crate::ui::settings_page::install_progress(ui, &skin, t, st);
            }
        });
        ui.add_space(14.0);
    }

    fn download_ready(&mut self, ui: &mut Ui) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        let ProbeState::Ready {
            req,
            info,
            shield,
            thumb,
            thumb_loading,
        } = &self.probe
        else {
            return;
        };
        let (req, info, shield, thumb, thumb_loading) = (*req, info.clone(), *shield, thumb.clone(), *thumb_loading);
        let method = self.detection.as_ref().map(|d| d.method).unwrap_or(Method::Generic);
        let is_playlist = info.playlist_count.is_some();
        let base_shield = crate::engine::initial_shield(&self.settings.antibot);

        w::fade_in(ui, Id::unique(("ready", req)), |ui| {
            w::panel(ui, &skin, |ui| {
                // Media summary
                ui.horizontal_top(|ui| {
                    let size = vec2(224.0, 126.0);
                    match &thumb {
                        Some(tex) => {
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().rect_filled(rect, skin.r(8), pal.elevated);
                            egui::Image::new((tex.id(), size))
                                .uv(cover_uv(tex.resolution_vec2(), size))
                                .corner_radius(skin.r(8))
                                .paint_at(ui, rect);
                        }
                        None if thumb_loading => w::skeleton(ui, &skin, size, 8),
                        None => {
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().rect_filled(rect, skin.r(8), pal.elevated);
                            let icon = if info.audio_only_source {
                                Icon::Music
                            } else if is_playlist {
                                Icon::Queue
                            } else {
                                Icon::Film
                            };
                            icons::paint(ui.painter(), icons::square(rect.center(), 30.0), icon, pal.faint);
                        }
                    }
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        ui.add(egui::Label::new(RichText::new(&info.title).font(font_bold(17.0)).color(pal.text)).wrap());
                        if let Some(u) = &info.uploader {
                            ui.label(RichText::new(u).color(pal.dim));
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if let Some(d) = info.duration {
                                w::tag(ui, &skin, &format_time(d, false), Some(Icon::Clock), Tone::Neutral);
                            }
                            if let Some(n) = info.playlist_count {
                                w::tag(
                                    ui,
                                    &skin,
                                    &t.playlist_items.replace("{n}", &n.to_string()),
                                    Some(Icon::Queue),
                                    Tone::Neutral,
                                );
                            }
                            if info.is_live {
                                w::tag(ui, &skin, "LIVE", None, Tone::Danger);
                            }
                            if let Some(s) = info.direct_size {
                                w::tag(ui, &skin, &format_bytes(s), None, Tone::Neutral);
                            }
                            if !info.extractor.is_empty() {
                                w::tag(ui, &skin, &info.extractor, None, Tone::Neutral);
                            }
                            if shield.level > base_shield.level || (shield.cookies && !base_shield.cookies) {
                                let label = if shield.cookies { t.shield_cookies } else { t.shield_strong };
                                w::tag(ui, &skin, label, Some(Icon::Shield), Tone::Success).on_hover_text(t.shield_active_tip);
                            }
                        });
                    });
                });
                w::divider(ui, &skin);

                // Quality and format
                let audio_mode = info.audio_only_source || self.quality == Quality::Audio;
                if !info.audio_only_source && method != Method::Direct {
                    w::section_title(ui, &skin, t.quality);
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        let best_size = info.qualities.first().and_then(|q| q.size).map(|s| format!("~{}", format_bytes(s)));
                        if w::chip(
                            ui,
                            &skin,
                            t.q_best,
                            Some(best_size.as_deref().unwrap_or(t.q_best_sub)),
                            self.quality == Quality::Best,
                        )
                        .clicked()
                        {
                            self.quality = Quality::Best;
                        }
                        for q in &info.qualities {
                            let size = q.size.map(|s| format!("~{}", format_bytes(s)));
                            if w::chip(
                                ui,
                                &skin,
                                &quality_label(q),
                                Some(size.as_deref().unwrap_or("–")),
                                self.quality == Quality::MaxHeight(q.height),
                            )
                            .clicked()
                            {
                                self.quality = Quality::MaxHeight(q.height);
                            }
                        }
                        if info.has_audio && w::chip(ui, &skin, t.q_audio, Some(t.q_audio_sub), self.quality == Quality::Audio).clicked() {
                            self.quality = Quality::Audio;
                        }
                    });
                    ui.add_space(10.0);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t.format).font(font_bold(13.5)).color(pal.dim));
                    ui.add_space(6.0);
                    if method == Method::Direct {
                        ui.label(RichText::new(t.direct_original).color(pal.dim));
                    } else if audio_mode {
                        egui::ComboBox::from_id_salt("audio-fmt")
                            .width(150.0)
                            .selected_text(self.audio.label())
                            .show_ui(ui, |ui| {
                                for f in AudioFormat::ALL {
                                    ui.selectable_value(&mut self.audio, f, f.label());
                                }
                            });
                    } else {
                        egui::ComboBox::from_id_salt("video-fmt")
                            .width(110.0)
                            .selected_text(self.container.ext().to_uppercase())
                            .show_ui(ui, |ui| {
                                for c in VideoContainer::ALL {
                                    ui.selectable_value(&mut self.container, c, c.ext().to_uppercase());
                                }
                            });
                        ui.add_space(14.0);
                        w::toggle(ui, &skin, &mut self.compat, t.compat).on_hover_text(t.compat_tip);
                    }
                });
                w::divider(ui, &skin);

                // Cutting
                let can_trim = info.duration.is_some() && !is_playlist && !info.is_live;
                ui.horizontal(|ui| {
                    w::section_title(ui, &skin, t.trim_toggle);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut enabled = self.trim.enabled && can_trim;
                        ui.add_enabled_ui(can_trim, |ui| {
                            if w::switch(ui, &skin, &mut enabled).changed() {
                                self.trim.enabled = enabled;
                            }
                        });
                    });
                });
                if !can_trim {
                    let reason = if is_playlist {
                        t.trim_no_playlist
                    } else if info.is_live {
                        t.trim_no_live
                    } else {
                        t.trim_no_duration
                    };
                    w::hint(ui, &skin, reason);
                }
                let open = ctx.animate_bool_with_time(Id::unique(("trim-open", req)), self.trim.enabled && can_trim, 0.2);
                if open > 0.0
                    && let Some(dur) = info.duration
                {
                    ui.scope(|ui| {
                        ui.multiply_opacity(open);
                        ui.add_space(6.0);
                        trim_controls(ui, &skin, t, Id::unique(("tl", req)), dur, &mut self.trim);
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            w::toggle(ui, &skin, &mut self.trim.precise, t.precise).on_hover_text(t.precise_tip);
                            ui.add_space(18.0);
                            w::toggle(ui, &skin, &mut self.trim.keep_full, t.keep_full).on_hover_text(t.keep_full_tip);
                        });
                        ui.add_space(6.0);
                        let ffmpeg_ok = self.tools.as_ref().is_some_and(|ts| ts.ffmpeg.ok());
                        ui.add_enabled_ui(ffmpeg_ok && self.trim.end > self.trim.start, |ui| {
                            let button = w::secondary_button(ui, &skin, t.pv_show, Some(Icon::Play));
                            if button.on_hover_text(t.pv_tip).clicked() {
                                self.preview_download_clip(&ctx);
                            }
                        });
                        let trim = self.trim.clone();
                        self.preview_panel(ui, Owner::Download(req), &trim);
                        ui.add_space(2.0);
                        w::hint(
                            ui,
                            &skin,
                            if self.trim.keep_full {
                                t.trim_hint_full
                            } else {
                                t.trim_hint_section
                            },
                        );
                    });
                }
                w::divider(ui, &skin);

                // Destination and action
                let trimming = self.trim.enabled && can_trim;
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Folder, 16.0, pal.faint);
                    let btn_w = 210.0;
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.set_width((ui.available_width() - btn_w - 16.0).max(120.0));
                        ui.label(RichText::new(t.save_to).font(font(12.0)).color(pal.faint));
                        ui.horizontal(|ui| {
                            let path = self.settings.output_dir.display().to_string();
                            let room = (ui.available_width() - 90.0).max(60.0);
                            ui.scope(|ui| {
                                ui.set_max_width(room);
                                ui.add(egui::Label::new(RichText::new(path).font(font(13.5)).color(pal.text)).truncate());
                            });
                            if w::link_button(ui, &skin, t.change).clicked()
                                && let Some(dir) = rfd::FileDialog::new().set_directory(&self.settings.output_dir).pick_folder()
                            {
                                self.settings.output_dir = dir;
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, icon) = if let Some(n) = info.playlist_count {
                            (t.download_n.replace("{n}", &n.to_string()), Icon::Download)
                        } else if trimming {
                            (t.download_clip.to_string(), Icon::Cut)
                        } else {
                            (t.download.to_string(), Icon::Download)
                        };
                        let needs_ytdlp = method != Method::Direct;
                        let tools_ok = self
                            .tools
                            .as_ref()
                            .is_some_and(|ts| (!needs_ytdlp || ts.ytdlp.ok()) && (!trimming || ts.ffmpeg.ok()));
                        let valid = !trimming || self.trim.end > self.trim.start;
                        if w::primary_button(ui, &skin, &label, Some(icon), tools_ok && valid, vec2(btn_w, 42.0)).clicked() {
                            self.enqueue_current(&ctx);
                        }
                    });
                });
            });
        });
    }
}

// Crops the texture to fill the frame without distortion (4:3 thumbnails lose their letterbox bars)
fn cover_uv(tex: egui::Vec2, frame: egui::Vec2) -> egui::Rect {
    let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    if tex.x <= 0.0 || tex.y <= 0.0 || frame.x <= 0.0 || frame.y <= 0.0 {
        return full;
    }
    let (ta, fa) = (tex.x / tex.y, frame.x / frame.y);
    if ta > fa {
        let f = fa / ta;
        egui::Rect::from_min_max(egui::pos2((1.0 - f) / 2.0, 0.0), egui::pos2((1.0 + f) / 2.0, 1.0))
    } else {
        let f = ta / fa;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - f) / 2.0), egui::pos2(1.0, (1.0 + f) / 2.0))
    }
}

// Shared by the download page and the editor
pub fn trim_controls(ui: &mut Ui, skin: &Skin, t: &crate::i18n::Tr, id: Id, duration: f64, trim: &mut TrimUi) -> bool {
    let pal = skin.pal;
    trim.end = trim.end.min(duration);
    if trim.end <= 0.0 {
        trim.end = duration;
    }
    let res = w::timeline(ui, skin, id, duration, &mut trim.start, &mut trim.end);
    let mut changed = res.changed;
    if res.changed {
        trim.sync_text();
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for (label, is_start) in [(t.start, true), (t.end, false)] {
            ui.label(RichText::new(label).font(font_bold(13.0)).color(pal.dim));
            let text = if is_start { &mut trim.start_text } else { &mut trim.end_text };
            let parsed = parse_time(text);
            let edit = egui::TextEdit::singleline(text)
                .desired_width(100.0)
                .font(mono(13.0))
                .margin(Margin::symmetric(8, 6));
            let edit = if parsed.is_none() { edit.text_color(pal.danger) } else { edit };
            let r = ui.add(edit);
            if r.lost_focus() || (r.changed() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                if let Some(v) = parsed {
                    if is_start {
                        trim.start = v.min(trim.end - 0.1).max(0.0);
                    } else {
                        trim.end = v.max(trim.start + 0.1).min(duration);
                    }
                    changed = true;
                }
                trim.sync_text();
            }
            ui.add_space(12.0);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let len = (trim.end - trim.start).max(0.0);
            ui.label(RichText::new(format_time(len, true)).font(mono(13.0)).color(pal.text));
            ui.label(RichText::new(t.length).font(font_bold(13.0)).color(pal.dim));
        });
    });
    changed
}
