// Clip preview: watch and listen to the selected section before it is saved

use crate::app::{App, Page, ProbeState, ToastKind, TrimUi};
use crate::detect::Method;
use crate::engine::player::{HEIGHT, Media, Player, State, Track, WIDTH};
use crate::fmt::format_time;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::mono;
use crate::ui::widgets as w;
use egui::{Color32, Rect, RichText, Sense, TextureHandle, Ui, pos2, vec2};
use std::time::Duration;

// The file or link a preview belongs to; the number is the request it was opened with
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Editor(u64),
    Download(u64),
}

pub struct Preview {
    owner: Owner,
    // Remote formats can refuse to play, then the next one is tried
    sources: Vec<Media>,
    source: usize,
    player: Option<Player>,
    texture: Option<TextureHandle>,
    start: f64,
    end: f64,
    // Where the current player was started, in seconds from `start`
    from: f64,
    error: Option<String>,
    // Set while the position is dragged
    seek: Option<f64>,
    // Brings the panel into view once after opening
    reveal: bool,
}

impl Preview {
    fn length(&self) -> f64 {
        self.end - self.start
    }

    fn position(&self) -> f64 {
        match &self.player {
            Some(p) => (self.from + p.position()).min(self.length()),
            None => self.from,
        }
    }

    fn has_video(&self) -> bool {
        self.sources[self.source].video.is_some()
    }
}

impl App {
    // Checks once per frame whether the previewed file or link is still on screen
    pub fn check_preview(&mut self) {
        let Some(pv) = &mut self.preview else { return };
        let (valid, page) = match pv.owner {
            Owner::Editor(req) => (self.editor.as_ref().is_some_and(|e| e.req == req), Page::Editor),
            Owner::Download(req) => (
                self.trim.enabled && matches!(&self.probe, ProbeState::Ready { req: r, .. } if *r == req),
                Page::Download,
            ),
        };
        if !valid {
            self.preview = None;
        } else if self.page != page
            && let Some(p) = &pv.player
        {
            p.set_paused(true);
        }
    }

    pub fn preview_editor_clip(&mut self, ctx: &egui::Context) {
        let Some(ed) = &self.editor else { return };
        let track = Track::File(ed.path.clone());
        let media = Media {
            video: ed.has_video.then(|| track.clone()),
            audio: ed.has_audio.then_some(track),
        };
        let (owner, start, end) = (Owner::Editor(ed.req), ed.trim.start, ed.trim.end);
        self.open_preview(ctx, owner, vec![media], start, end);
    }

    pub fn preview_download_clip(&mut self, ctx: &egui::Context) {
        let ProbeState::Ready { req, info, .. } = &self.probe else { return };
        let Some(det) = self.detection.as_ref().filter(|d| d.url.as_str() == self.probed_input) else {
            return;
        };
        let sources = if det.method == Method::Direct {
            let track = Track::Url {
                url: det.url.to_string(),
                headers: Vec::new(),
            };
            vec![Media {
                video: (!info.audio_only_source).then(|| track.clone()),
                audio: info.has_audio.then_some(track),
            }]
        } else {
            info.previews.clone()
        };
        let owner = Owner::Download(*req);
        self.open_preview(ctx, owner, sources, self.trim.start, self.trim.end);
    }

    fn open_preview(&mut self, ctx: &egui::Context, owner: Owner, sources: Vec<Media>, start: f64, end: f64) {
        if sources.is_empty() || end <= start {
            let msg = self.tr().pv_failed.replace("{e}", self.tr().err_unsupported);
            self.toast(ctx, ToastKind::Error, msg);
            return;
        }
        self.preview = Some(Preview {
            owner,
            sources,
            source: 0,
            player: None,
            texture: None,
            start,
            end,
            from: 0.0,
            error: None,
            seek: None,
            reveal: true,
        });
        self.play_preview(ctx, 0.0, false);
    }

    // Starts FFmpeg at `from` seconds after the start of the clip
    fn play_preview(&mut self, ctx: &egui::Context, from: f64, paused: bool) {
        let ffmpeg = self.tools.as_ref().and_then(|t| t.ffmpeg.path.clone());
        let proxy = self.run_cfg().map_or(Ok(None), |c| c.ffmpeg_proxy());
        let Some(pv) = &mut self.preview else { return };
        let media = &pv.sources[pv.source];
        let remote = [&media.video, &media.audio].iter().any(|t| matches!(t, Some(Track::Url { .. })));
        let proxy = match proxy {
            Err(e) if remote => {
                pv.error = Some(e);
                return;
            }
            p => p.ok().flatten().filter(|_| remote),
        };
        let Some(ffmpeg) = ffmpeg else {
            pv.error = Some(self.settings.language.tr().hint_ffmpeg.into());
            return;
        };
        // The very end would have nothing left to show
        let from = from.clamp(0.0, (pv.length() - 0.1).max(0.0));
        let volume = self.settings.preview_volume;
        let player = Player::start(&ffmpeg, media, proxy.as_deref(), pv.start + from, pv.end, volume, ctx);
        player.set_paused(paused);
        pv.from = from;
        pv.error = None;
        pv.player = Some(player);
    }

    // The panel below the cut controls. `trim` is the current selection of the page.
    pub fn preview_panel(&mut self, ui: &mut Ui, owner: Owner, trim: &TrimUi) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        let ctx = ui.ctx().clone();
        let Some(pv) = &mut self.preview else { return };
        if pv.owner != owner {
            return;
        }
        // Another selection: stop, and play the new one on the next click
        if pv.start != trim.start || pv.end != trim.end {
            (pv.start, pv.end, pv.from) = (trim.start, trim.end, 0.0);
            pv.player = None;
            pv.seek = None;
            pv.error = None;
        }
        let mut state = State::Ended;
        if let Some(p) = &mut pv.player {
            if let Some(img) = p.tick() {
                match &mut pv.texture {
                    Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                    None => pv.texture = Some(ctx.load_texture("clip-preview", img, egui::TextureOptions::LINEAR)),
                }
            }
            state = p.state();
            if !matches!(state, State::Ended | State::Paused | State::Failed(_)) {
                ctx.request_repaint_after(Duration::from_millis(15));
            }
        }
        if let State::Failed(e) = &state {
            if pv.source + 1 < pv.sources.len() {
                pv.source += 1;
                let from = pv.from;
                pv.player = None;
                self.play_preview(&ctx, from, false);
                ctx.request_repaint();
                return;
            }
            pv.error = Some(e.clone());
            pv.player = None;
            state = State::Ended;
        }
        let length = pv.length();
        let pos = pv.seek.unwrap_or_else(|| {
            if state == State::Ended && pv.player.is_some() {
                length
            } else {
                pv.position()
            }
        });
        let has_video = pv.has_video();
        let silent = pv.player.as_ref().is_some_and(Player::no_device);
        let running = matches!(state, State::Playing | State::Loading);
        let (mut toggle, mut close, mut seek_to) = (false, false, None);

        ui.add_space(10.0);
        let panel = ui.scope(|ui| {
            if has_video {
                let width = ui.available_width().min(360.0 * WIDTH as f32 / HEIGHT as f32);
                let size = vec2(width, width * HEIGHT as f32 / WIDTH as f32);
                let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::click());
                let rect = Rect::from_center_size(row.center(), size);
                ui.painter().rect_filled(rect, skin.r(8), Color32::BLACK);
                if let Some(tex) = &pv.texture {
                    egui::Image::new((tex.id(), size)).corner_radius(skin.r(8)).paint_at(ui, rect);
                }
                if state == State::Loading {
                    w::spinner(ui.painter(), rect.center(), 13.0, Color32::WHITE, ui.input(|i| i.time));
                } else if !running {
                    ui.painter().circle_filled(rect.center(), 26.0, Color32::from_black_alpha(150));
                    icons::paint(
                        ui.painter(),
                        icons::square(rect.center() + vec2(1.0, 0.0), 24.0),
                        Icon::Play,
                        Color32::WHITE,
                    );
                }
                toggle |= resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                ui.add_space(6.0);
            }
            ui.horizontal(|ui| {
                let (icon, tip) = if running {
                    (Icon::Pause, t.pv_pause)
                } else {
                    (Icon::Play, t.pv_play)
                };
                toggle |= w::icon_button(ui, &skin, icon, tip, Some(pal.accent)).clicked();
                let time = format!("{} / {}", format_time(pos, false), format_time(length, false));
                ui.label(RichText::new(time).font(mono(12.5)).color(pal.dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = w::icon_button(ui, &skin, Icon::Close, t.pv_close, None).clicked();
                    ui.spacing_mut().slider_width = 80.0;
                    let volume = &mut self.settings.preview_volume;
                    let slider = ui
                        .add(egui::Slider::new(volume, 0.0..=1.0).show_value(false))
                        .on_hover_text(t.pv_volume);
                    if slider.changed()
                        && let Some(p) = &pv.player
                    {
                        p.set_volume(*volume);
                    }
                    icons::show(ui, Icon::Volume, 15.0, pal.dim);
                    ui.add_space(6.0);
                    // The position bar takes the space in between
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 24.0), Sense::click_and_drag());
                    let line = Rect::from_center_size(rect.center(), vec2(rect.width() - 12.0, 4.0));
                    if let Some(at) = resp.interact_pointer_pos() {
                        let f = ((at.x - line.left()) / line.width().max(1.0)).clamp(0.0, 1.0) as f64;
                        pv.seek = Some(f * length);
                    }
                    if resp.clicked() || resp.drag_stopped() {
                        seek_to = pv.seek.take();
                    }
                    let x = line.left() + (pos / length.max(0.001)).clamp(0.0, 1.0) as f32 * line.width();
                    ui.painter().rect_filled(line, skin.r(2), pal.track);
                    let done = Rect::from_min_max(line.min, pos2(x, line.bottom()));
                    ui.painter().rect_filled(done, skin.r(2), pal.accent);
                    ui.painter().circle_filled(pos2(x, line.center().y), 6.0, pal.accent);
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                });
            });
            if let Some(e) = &pv.error {
                let text = t.pv_failed.replace("{e}", e);
                ui.add(egui::Label::new(RichText::new(text).color(pal.danger)).wrap());
            } else if silent {
                ui.label(RichText::new(t.pv_no_sound).color(pal.warning));
            }
            if matches!(owner, Owner::Download(_)) {
                w::hint(ui, &skin, t.pv_online);
            }
        });
        if std::mem::take(&mut pv.reveal) {
            ui.scroll_to_rect(panel.response.rect.expand(12.0), None);
        }

        if close {
            self.preview = None;
        } else if let Some(at) = seek_to {
            // Stays paused if it was paused by hand
            self.play_preview(&ctx, at, state == State::Paused);
        } else if toggle {
            match (&pv.player, &state) {
                (Some(p), State::Playing | State::Loading) => p.set_paused(true),
                (Some(p), State::Paused) => p.set_paused(false),
                _ => {
                    // Links can expire and formats can fail for a moment, so every try starts over
                    pv.source = 0;
                    self.play_preview(&ctx, 0.0, false);
                }
            }
            ctx.request_repaint();
        }
    }
}
