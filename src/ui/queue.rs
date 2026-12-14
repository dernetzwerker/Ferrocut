// Queue page: one list with a row per job, live progress, errors and actions

use crate::app::{App, Job, JobState, error_hint, error_title};
use crate::engine::Stage;
use crate::fmt::{format_bytes, format_eta, format_speed};
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{Palette, font, font_bold, mono};
use crate::ui::widgets::{self as w, Skin, Tone};
use egui::{Id, RichText, Sense, Stroke, Ui, vec2};
use std::path::PathBuf;

enum Action {
    Cancel(u64),
    Retry(u64),
    Remove(u64),
    Trim(PathBuf),
    Open(PathBuf),
    Reveal(PathBuf),
}

impl App {
    pub fn page_queue(&mut self, ui: &mut Ui) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        self.page_header(ui, t.queue_title, t.queue_sub);

        let active = self
            .jobs
            .iter()
            .filter(|j| matches!(j.state, JobState::Queued | JobState::Running))
            .count();
        let finished = self.jobs.len() - active;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t.n_active.replace("{n}", &active.to_string()))
                    .font(font_bold(13.5))
                    .color(pal.text),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t.n_finished.replace("{n}", &finished.to_string()))
                    .font(font(13.5))
                    .color(pal.dim),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if w::secondary_button(ui, &skin, t.open_folder, Some(Icon::Folder)).clicked() {
                    let _ = std::fs::create_dir_all(&self.settings.output_dir);
                    let _ = open::that_detached(&self.settings.output_dir);
                }
                if finished > 0 && w::secondary_button(ui, &skin, t.clear_finished, None).clicked() {
                    self.jobs.retain(|j| matches!(j.state, JobState::Queued | JobState::Running));
                }
            });
        });
        ui.add_space(12.0);

        if self.jobs.is_empty() {
            w::empty_state(ui, &skin, Icon::Queue, t.queue_empty_title, t.queue_empty_text);
            return;
        }

        let mut actions = Vec::new();
        let count = self.jobs.len();
        w::panel(ui, &skin, |ui| {
            for (i, job) in self.jobs.iter().rev().enumerate() {
                job_row(ui, &skin, self, job, &mut actions);
                if i + 1 < count {
                    w::divider(ui, &skin);
                }
            }
        });

        for a in actions {
            match a {
                Action::Cancel(id) => self.cancel_job(id),
                Action::Retry(id) => self.retry_job(id),
                Action::Remove(id) => self.jobs.retain(|j| j.id != id),
                Action::Trim(p) => self.open_in_editor(p),
                Action::Open(p) => {
                    // Only media files are handed to the system opener; anything else just reveals its folder
                    let target = if crate::fsx::is_media_ext(&crate::fsx::ext_of(&p)) {
                        Some(p.as_path())
                    } else {
                        p.parent()
                    };
                    if let Some(t) = target {
                        let _ = open::that_detached(t);
                    }
                }
                Action::Reveal(p) => {
                    if let Some(dir) = p.parent() {
                        let _ = open::that_detached(dir);
                    }
                }
            }
        }
    }
}

fn job_row(ui: &mut Ui, skin: &Skin, app: &App, job: &Job, actions: &mut Vec<Action>) {
    let t = app.tr();
    let pal = skin.pal;
    let time = ui.input(|i| i.time);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
        let p = ui.painter();
        let (col, icon) = match job.state {
            JobState::Queued => (pal.faint, Icon::Clock),
            JobState::Running => (
                pal.accent,
                if matches!(job.stage, Stage::Cutting) {
                    Icon::Cut
                } else {
                    Icon::Download
                },
            ),
            JobState::Done => (pal.success, Icon::Check),
            JobState::Failed => (pal.danger, Icon::Alert),
            JobState::Cancelled => (pal.faint, Icon::Close),
        };
        p.circle_filled(rect.center(), 16.0, Palette::mix(pal.card, col, if pal.dark { 0.14 } else { 0.10 }));
        if job.state == JobState::Running {
            w::spinner(p, rect.center(), 16.0, col, time);
        }
        icons::paint(p, icons::square(rect.center(), 15.0), icon, col);
        ui.add_space(6.0);
        let right_w = 136.0;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.spacing_mut().interact_size.y = 16.0;
            ui.set_width((ui.available_width() - right_w).max(140.0));
            ui.add(egui::Label::new(RichText::new(&job.title).font(font_bold(14.0)).color(pal.text)).truncate());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for m in &job.meta {
                    ui.label(RichText::new(m).font(font(12.5)).color(pal.faint));
                }
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            match job.state {
                JobState::Queued | JobState::Running => {
                    if w::icon_button(ui, skin, Icon::Close, t.cancel, None).clicked() {
                        actions.push(Action::Cancel(job.id));
                    }
                }
                JobState::Done => {
                    if w::icon_button(ui, skin, Icon::Close, t.remove, None).clicked() {
                        actions.push(Action::Remove(job.id));
                    }
                    if let Some(f) = job.files.last() {
                        if crate::fsx::is_media_ext(&crate::fsx::ext_of(f))
                            && w::icon_button(ui, skin, Icon::Cut, t.trim_this, None).clicked()
                        {
                            actions.push(Action::Trim(f.clone()));
                        }
                        if w::icon_button(ui, skin, Icon::Folder, t.show_in_folder, None).clicked() {
                            actions.push(Action::Reveal(f.clone()));
                        }
                        if w::icon_button(ui, skin, Icon::Play, t.open_file, Some(pal.accent)).clicked() {
                            actions.push(Action::Open(f.clone()));
                        }
                    }
                }
                JobState::Failed | JobState::Cancelled => {
                    if w::icon_button(ui, skin, Icon::Close, t.remove, None).clicked() {
                        actions.push(Action::Remove(job.id));
                    }
                    if w::icon_button(ui, skin, Icon::Retry, t.retry, Some(pal.accent)).clicked() {
                        actions.push(Action::Retry(job.id));
                    }
                }
            }
        });
    });

    let indent = 46.0;
    match job.state {
        JobState::Queued | JobState::Running => {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.vertical(|ui| {
                    let indeterminate =
                        job.state == JobState::Queued || matches!(job.stage, Stage::Processing(_) | Stage::Waiting(_) | Stage::Starting);
                    let frac = if indeterminate { None } else { job.progress.fraction };
                    if job.state == JobState::Queued {
                        w::progress_bar(ui, skin, Id::unique(("pb", job.id)), Some(0.0), false, None);
                    } else {
                        w::progress_bar(ui, skin, Id::unique(("pb", job.id)), frac, true, None);
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(status_line(app, job)).font(font(12.5)).color(pal.dim));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(f) = frac {
                                ui.label(RichText::new(format!("{:.0}%", f * 100.0)).font(mono(12.5)).color(pal.text));
                            }
                            if let Some(s) = job.shield {
                                let label = if s.cookies {
                                    t.shield_cookies
                                } else if s.level >= 2 {
                                    t.shield_strong
                                } else {
                                    t.shield_standard
                                };
                                w::tag(ui, skin, label, Some(Icon::Shield), Tone::Success).on_hover_text(t.shield_active_tip);
                            }
                        });
                    });
                });
            });
        }
        JobState::Done => {
            ui.add_space(4.0);
            for f in &job.files {
                let size = std::fs::metadata(f).map(|m| format_bytes(m.len())).unwrap_or_default();
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.add_space(indent);
                    let r = ui.add(
                        egui::Label::new(RichText::new(&name).font(font(13.0)).color(pal.dim))
                            .truncate()
                            .sense(Sense::click()),
                    );
                    let hovered = r.hovered();
                    if hovered {
                        let y = r.rect.bottom();
                        ui.painter().line_segment(
                            [egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)],
                            Stroke::new(1.0, pal.dim),
                        );
                    }
                    if r.on_hover_text(f.display().to_string())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.push(Action::Open(f.clone()));
                    }
                    ui.label(RichText::new(size).font(font(12.0)).color(pal.faint));
                });
            }
        }
        JobState::Failed => {
            if let Some(f) = &job.failure {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(indent);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(error_title(t, f.kind)).font(font_bold(13.5)).color(pal.danger));
                        ui.add(egui::Label::new(RichText::new(error_hint(t, f.kind)).font(font(12.5)).color(pal.dim)).wrap());
                        if f.js_warning {
                            ui.add(egui::Label::new(RichText::new(t.hint_js).font(font(12.5)).color(pal.warning)).wrap());
                        }
                        if !f.detail.is_empty() {
                            ui.add(
                                egui::Label::new(RichText::new(&f.detail).font(mono(11.5)).color(pal.faint))
                                    .selectable(true)
                                    .wrap(),
                            );
                        }
                    });
                });
            }
        }
        JobState::Cancelled => {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.label(RichText::new(t.cancelled).font(font(12.5)).color(pal.faint));
            });
        }
    }
}

fn status_line(app: &App, job: &Job) -> String {
    let t = app.tr();
    if job.state == JobState::Queued {
        return t.queued.to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    match &job.stage {
        Stage::Starting => parts.push(t.starting.to_string()),
        Stage::Waiting(s) => parts.push(t.waiting.replace("{s}", &s.to_string())),
        Stage::Processing(pp) => parts.push(format!("{} ({pp})", t.processing)),
        Stage::Cutting => parts.push(t.cutting.to_string()),
        Stage::Downloading => {
            let p = &job.progress;
            if let Some((i, n)) = p.item {
                parts.push(t.item_of.replace("{i}", &i.to_string()).replace("{n}", &n.to_string()));
            }
            match (p.downloaded, p.total) {
                (Some(d), Some(total)) => parts.push(format!("{} / {}", format_bytes(d), format_bytes(total))),
                (Some(d), None) => parts.push(format_bytes(d)),
                _ => parts.push(t.downloading.to_string()),
            }
            if let Some(s) = p.speed.filter(|s| *s > 0.0) {
                parts.push(format_speed(s));
            }
            if let Some(e) = p.eta {
                parts.push(format!("{} {}", t.eta, format_eta(e)));
            }
        }
    }
    parts.join("    ")
}
