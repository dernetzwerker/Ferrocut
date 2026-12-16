// Settings page: grouped rows for general preferences, bot protection, tools and about

use crate::app::App;
use crate::i18n::{Lang, Tr};
use crate::settings::{AudioFormat, Browser, CookiePolicy, CookieSource, Quality, ShieldLevel, VideoContainer, validate_proxy};
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{font, font_bold, mono};
use crate::ui::widgets::{self as w, Skin, Tone};
use egui::{Margin, RichText, Sense, Ui, vec2};
use std::path::PathBuf;

fn row(ui: &mut Ui, skin: &Skin, label: &str, desc: Option<&str>, control: impl FnOnce(&mut Ui)) {
    let pal = skin.pal;
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        let label_w = (ui.available_width() * 0.45).clamp(200.0, 360.0);
        ui.vertical(|ui| {
            ui.set_width(label_w);
            // Single-line labels are padded so they sit on the control's center line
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

fn group_title(ui: &mut Ui, skin: &Skin, title: &str) {
    ui.label(RichText::new(title).font(font_bold(15.5)).color(skin.pal.text));
    ui.add_space(6.0);
}

fn text_field(ui: &mut Ui, value: &mut String, hint: &str, limit: usize, monospace: bool) -> egui::Response {
    let mut edit = egui::TextEdit::singleline(value)
        .hint_text(hint)
        .desired_width(280.0)
        .char_limit(limit)
        .margin(Margin::symmetric(8, 6));
    if monospace {
        edit = edit.font(mono(12.5));
    }
    ui.add(edit)
}

fn quality_name(t: &Tr, q: Quality) -> String {
    match q {
        Quality::Best => t.q_best.to_string(),
        Quality::MaxHeight(h) => format!("≤ {h}p"),
        Quality::Audio => t.q_audio.to_string(),
    }
}

impl App {
    pub fn page_settings(&mut self, ui: &mut Ui) {
        let t = self.tr();
        let skin = self.skin;
        let pal = skin.pal;
        self.page_header(ui, t.settings_title, t.settings_sub);

        self.appearance_section(ui);
        ui.add_space(28.0);
        self.effects_section(ui);
        ui.add_space(28.0);

        // General
        group_title(ui, &skin, t.sec_general);
        w::panel(ui, &skin, |ui| {
            row(ui, &skin, t.language, None, |ui| {
                egui::ComboBox::from_id_salt("lang")
                    .width(200.0)
                    .selected_text(self.settings.language.native_name())
                    .show_ui(ui, |ui| {
                        for l in Lang::ALL {
                            ui.selectable_value(&mut self.settings.language, l, l.native_name());
                        }
                    });
            });
            w::divider(ui, &skin);
            let folder = self.settings.output_dir.display().to_string();
            row(ui, &skin, t.save_to, Some(&folder), |ui| {
                if w::secondary_button(ui, &skin, t.change, None).clicked()
                    && let Some(dir) = rfd::FileDialog::new().set_directory(&self.settings.output_dir).pick_folder()
                {
                    self.settings.output_dir = dir;
                }
                if w::secondary_button(ui, &skin, t.open_folder, Some(Icon::Folder)).clicked() {
                    crate::shell::open_dir(&self.settings.output_dir);
                }
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.parallel, None, |ui| {
                ui.allocate_ui_with_layout(vec2(220.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Slider::new(&mut self.settings.max_parallel, 1..=6));
                });
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.default_quality, None, |ui| {
                egui::ComboBox::from_id_salt("defq")
                    .width(200.0)
                    .selected_text(quality_name(t, self.settings.default_quality))
                    .show_ui(ui, |ui| {
                        let mut opts = vec![Quality::Best];
                        opts.extend([2160, 1440, 1080, 720, 480, 360].map(Quality::MaxHeight));
                        opts.push(Quality::Audio);
                        for q in opts {
                            ui.selectable_value(&mut self.settings.default_quality, q, quality_name(t, q));
                        }
                    });
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.video_format, None, |ui| {
                egui::ComboBox::from_id_salt("defc")
                    .width(200.0)
                    .selected_text(self.settings.video_container.ext().to_uppercase())
                    .show_ui(ui, |ui| {
                        for c in VideoContainer::ALL {
                            ui.selectable_value(&mut self.settings.video_container, c, c.ext().to_uppercase());
                        }
                    });
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.audio_format, None, |ui| {
                egui::ComboBox::from_id_salt("defa")
                    .width(200.0)
                    .selected_text(self.settings.audio_format.label())
                    .show_ui(ui, |ui| {
                        for a in AudioFormat::ALL {
                            ui.selectable_value(&mut self.settings.audio_format, a, a.label());
                        }
                    });
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.compat, Some(t.compat_tip), |ui| {
                w::switch(ui, &skin, &mut self.settings.compat_h264);
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.embed_metadata, None, |ui| {
                w::switch(ui, &skin, &mut self.settings.embed_metadata);
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.watch_clipboard, Some(t.watch_clipboard_tip), |ui| {
                w::switch(ui, &skin, &mut self.settings.watch_clipboard);
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.open_queue_on_add, None, |ui| {
                w::switch(ui, &skin, &mut self.settings.open_queue_on_add);
            });
        });
        ui.add_space(28.0);

        // Bot protection
        group_title(ui, &skin, t.sec_shield);
        ui.add(egui::Label::new(RichText::new(t.shield_intro).font(font(13.5)).color(pal.dim)).wrap());
        ui.add_space(10.0);
        let imp_available = self.tools.as_ref().is_some_and(|ts| ts.impersonate);
        w::panel(ui, &skin, |ui| {
            let ab = &mut self.settings.antibot;
            let desc = match ab.level {
                ShieldLevel::Off => t.shield_off_desc,
                ShieldLevel::Standard => t.shield_standard_desc,
                ShieldLevel::Strong => t.shield_strong_desc,
            };
            row(ui, &skin, t.shield_level, Some(desc), |ui| {
                let mut lvl = ab.level.rank() as usize;
                if w::segmented(
                    ui,
                    &skin,
                    egui::Id::unique("shield-seg"),
                    &[t.shield_off, t.shield_standard, t.shield_strong],
                    &mut lvl,
                ) {
                    ab.level = ShieldLevel::from_rank(lvl as u8);
                }
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.auto_escalate, Some(t.auto_escalate_tip), |ui| {
                w::switch(ui, &skin, &mut ab.auto_escalate);
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.impersonate, Some(t.impersonate_tip), |ui| {
                w::switch(ui, &skin, &mut ab.impersonate);
                ui.add_space(6.0);
                if imp_available {
                    w::tag(ui, &skin, t.available, None, Tone::Success);
                } else {
                    w::tag(ui, &skin, t.needs_curl_cffi, None, Tone::Warning);
                }
            });
            w::divider(ui, &skin);
            let current = match &ab.cookies {
                CookieSource::None => t.cookies_none.to_string(),
                CookieSource::Browser { browser, .. } => browser.label().to_string(),
                CookieSource::File(_) => t.cookies_file.to_string(),
            };
            row(ui, &skin, t.cookie_source, None, |ui| {
                egui::ComboBox::from_id_salt("cookie-src")
                    .width(200.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(matches!(ab.cookies, CookieSource::None), t.cookies_none)
                            .clicked()
                        {
                            ab.cookies = CookieSource::None;
                        }
                        for b in Browser::ALL {
                            let sel = matches!(&ab.cookies, CookieSource::Browser { browser, .. } if *browser == b);
                            if ui.selectable_label(sel, b.label()).clicked() {
                                ab.cookies = CookieSource::Browser {
                                    browser: b,
                                    profile: String::new(),
                                };
                            }
                        }
                        if ui
                            .selectable_label(matches!(ab.cookies, CookieSource::File(_)), t.cookies_file)
                            .clicked()
                        {
                            ab.cookies = CookieSource::File(PathBuf::from(self.cookie_file_text.trim()));
                        }
                    });
            });
            match &mut ab.cookies {
                CookieSource::Browser { profile, .. } => {
                    w::divider(ui, &skin);
                    row(ui, &skin, t.browser_profile, None, |ui| {
                        text_field(ui, profile, t.optional, 512, false);
                    });
                }
                CookieSource::File(path) => {
                    w::divider(ui, &skin);
                    let missing = !path.as_os_str().is_empty() && !path.is_file();
                    row(
                        ui,
                        &skin,
                        t.cookies_file,
                        if missing { Some(t.file_not_found) } else { None },
                        |ui| {
                            if w::secondary_button(ui, &skin, t.browse, None).clicked()
                                && let Some(p) = rfd::FileDialog::new().add_filter("cookies", &["txt"]).pick_file()
                            {
                                self.cookie_file_text = p.display().to_string();
                                *path = p;
                            }
                            if text_field(ui, &mut self.cookie_file_text, "cookies.txt", 1024, false).changed() {
                                *path = PathBuf::from(self.cookie_file_text.trim());
                            }
                        },
                    );
                }
                CookieSource::None => {}
            }
            if !matches!(ab.cookies, CookieSource::None) {
                w::divider(ui, &skin);
                row(ui, &skin, t.cookie_policy, None, |ui| {
                    let mut idx = if ab.cookie_policy == CookiePolicy::OnBotCheck { 0 } else { 1 };
                    if w::segmented(
                        ui,
                        &skin,
                        egui::Id::unique("cookie-pol"),
                        &[t.cookie_on_check, t.cookie_always],
                        &mut idx,
                    ) {
                        ab.cookie_policy = if idx == 0 { CookiePolicy::OnBotCheck } else { CookiePolicy::Always };
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    icons::show(ui, Icon::Alert, 15.0, pal.warning);
                    ui.add(egui::Label::new(RichText::new(t.cookie_warning).font(font(12.5)).color(pal.dim)).wrap());
                });
            }
            w::divider(ui, &skin);
            let proxy_state = validate_proxy(&ab.proxy);
            row(ui, &skin, t.proxy, None, |ui| {
                match proxy_state {
                    Ok(Some(_)) => {
                        w::tag(ui, &skin, "OK", None, Tone::Success);
                    }
                    Err(()) => {
                        w::tag(ui, &skin, t.invalid, None, Tone::Danger);
                    }
                    Ok(None) => {}
                }
                text_field(ui, &mut ab.proxy, "socks5://127.0.0.1:1080", 512, false);
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.extractor_args, Some(t.extractor_args_hint), |ui| {
                text_field(ui, &mut ab.extractor_args, "youtube:player_client=default,mweb", 4096, true);
            });
            ui.horizontal(|ui| {
                ui.hyperlink_to(t.link_po_guide, "https://github.com/yt-dlp/yt-dlp/wiki/PO-Token-Guide");
                ui.add_space(12.0);
                ui.hyperlink_to(
                    t.link_cookies_faq,
                    "https://github.com/yt-dlp/yt-dlp/wiki/FAQ#how-do-i-pass-cookies-to-yt-dlp",
                );
            });
        });
        ui.add_space(28.0);

        // Tools
        ui.horizontal(|ui| {
            group_title(ui, &skin, t.sec_tools);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(p) = self.tools.as_ref().and_then(|ts| ts.ytdlp.path.clone()) {
                    let label = if self.update_busy { t.updating } else { t.update_ytdlp };
                    if w::secondary_button(ui, &skin, label, Some(Icon::Download)).clicked() && !self.update_busy {
                        self.update_busy = true;
                        self.update_msg = None;
                        self.engine.update_ytdlp(p);
                    }
                }
                let label = if self.tools_busy { t.checking } else { t.recheck };
                if w::secondary_button(ui, &skin, label, Some(Icon::Retry)).clicked() && !self.tools_busy {
                    self.recheck_tools();
                }
            });
        });
        if let Some(msg) = &self.update_msg {
            let (txt, col) = match msg {
                Ok(s) => (s.as_str(), pal.success),
                Err(s) => (s.as_str(), pal.warning),
            };
            ui.label(RichText::new(txt).font(font(12.5)).color(col));
        }
        let tools = self.tools.clone();
        let missing = self.missing_components();
        let installing = self.install.as_ref().is_some_and(|i| i.running);
        let ctx = ui.ctx().clone();
        w::panel(ui, &skin, |ui| {
            ui.horizontal_top(|ui| {
                icons::show(ui, Icon::Shield, 18.0, pal.accent);
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 250.0).max(200.0));
                    ui.label(RichText::new(t.inst_title).font(font_bold(14.0)).color(pal.text));
                    ui.add(egui::Label::new(RichText::new(t.inst_desc).font(font(12.5)).color(pal.dim)).wrap());
                    if let Some(dir) = crate::installer::managed_bin_dir() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{} {}", t.inst_location, dir.display()))
                                    .font(font(12.0))
                                    .color(pal.faint),
                            )
                            .wrap(),
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if installing {
                        if w::secondary_button(ui, &skin, t.cancel, Some(Icon::Close)).clicked() {
                            self.engine.cancel_install();
                        }
                    } else {
                        let all = crate::installer::Component::ALL.to_vec();
                        if !missing.is_empty() {
                            if w::primary_button(ui, &skin, t.inst_missing_btn, Some(Icon::Download), true, vec2(200.0, 36.0)).clicked() {
                                self.start_install(&ctx, missing.clone());
                            }
                        } else if w::secondary_button(ui, &skin, t.inst_all_btn, Some(Icon::Download)).clicked() {
                            self.start_install(&ctx, all);
                        }
                    }
                });
            });
            if let Some(st) = &self.install {
                ui.add_space(8.0);
                install_progress(ui, &skin, t, st);
            }
            w::divider(ui, &skin);
            if let Some(ts) = &tools {
                let path_str = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                let entries = [
                    (
                        "yt-dlp",
                        ts.ytdlp.ok(),
                        ts.ytdlp.version.clone().unwrap_or_default(),
                        path_str(&ts.ytdlp.path),
                        true,
                    ),
                    (
                        "FFmpeg",
                        ts.ffmpeg.ok(),
                        ts.ffmpeg.version.clone().unwrap_or_default(),
                        path_str(&ts.ffmpeg.path),
                        true,
                    ),
                    (
                        "ffprobe",
                        ts.ffprobe.ok(),
                        ts.ffprobe.version.clone().unwrap_or_default(),
                        path_str(&ts.ffprobe.path),
                        true,
                    ),
                    (
                        t.js_runtime,
                        ts.js_runtime.is_some(),
                        ts.js_runtime.as_ref().map(|r| r.0.clone()).unwrap_or_default(),
                        ts.js_runtime.as_ref().map(|r| r.1.display().to_string()).unwrap_or_default(),
                        false,
                    ),
                ];
                for (i, (name, ok, ver, path, required)) in entries.into_iter().enumerate() {
                    if i > 0 {
                        w::divider(ui, &skin);
                    }
                    let component = match i {
                        0 => Some(crate::installer::Component::YtDlp),
                        1 | 2 => Some(crate::installer::Component::Ffmpeg),
                        _ => Some(crate::installer::Component::Deno),
                    };
                    let newer = component
                        .and_then(|c| self.updates.tools.iter().find(|u| u.component == c))
                        .map(|u| crate::fmt::clean_display(&u.latest, 24));
                    let desc = if ok { path } else { t.missing.to_string() };
                    row(ui, &skin, name, Some(&desc), |ui| {
                        if ok && let Some(v) = &newer {
                            w::tag(ui, &skin, &format!("↑ {v}"), None, Tone::Warning);
                        }
                        let tone = match (ok, required) {
                            (true, _) => Tone::Success,
                            (false, false) => Tone::Warning,
                            (false, true) => Tone::Danger,
                        };
                        let label = if ok {
                            crate::fmt::clean_display(&ver, 32)
                        } else {
                            t.missing.to_string()
                        };
                        w::tag(ui, &skin, &label, None, tone);
                    });
                }
                if ts.js_runtime.is_none() {
                    ui.add_space(4.0);
                    w::hint(ui, &skin, t.hint_js);
                }
            } else {
                ui.label(RichText::new(t.checking).color(pal.dim));
            }
            w::divider(ui, &skin);
            row(ui, &skin, t.ytdlp_path, None, |ui| {
                if w::secondary_button(ui, &skin, t.browse, None).clicked()
                    && let Some(p) = rfd::FileDialog::new().pick_file()
                {
                    self.settings.ytdlp_path = p.display().to_string();
                }
                text_field(ui, &mut self.settings.ytdlp_path, t.auto_detect, 1024, false);
            });
            w::divider(ui, &skin);
            row(ui, &skin, t.ffmpeg_path, Some(t.paths_hint), |ui| {
                if w::secondary_button(ui, &skin, t.browse, None).clicked()
                    && let Some(p) = rfd::FileDialog::new().pick_file()
                {
                    self.settings.ffmpeg_path = p.display().to_string();
                }
                text_field(ui, &mut self.settings.ffmpeg_path, t.auto_detect, 1024, false);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.hyperlink_to("yt-dlp", "https://github.com/yt-dlp/yt-dlp/releases/latest");
                ui.hyperlink_to("FFmpeg", "https://ffmpeg.org/download.html");
                ui.hyperlink_to("Deno", "https://docs.deno.com/runtime/getting_started/installation/");
                ui.hyperlink_to("EJS", "https://github.com/yt-dlp/yt-dlp/wiki/EJS");
            });
        });
        ui.add_space(28.0);

        // About
        group_title(ui, &skin, t.sec_about);
        w::panel(ui, &skin, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                ui.painter().rect_filled(rect, skin.r(9), pal.accent);
                icons::paint(ui.painter(), icons::square(rect.center(), 18.0), Icon::Cut, pal.on_accent);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Ferrocut").font(font_bold(15.0)).color(pal.text));
                    ui.label(
                        RichText::new(format!("{} {}", t.version, env!("CARGO_PKG_VERSION")))
                            .font(font(12.5))
                            .color(pal.faint),
                    );
                });
            });
            w::divider(ui, &skin);
            // Updates
            let ctx = ui.ctx().clone();
            let (status, col) = if self.updates.checking {
                (t.upd_checking.to_string(), pal.dim)
            } else if let Some(r) = &self.updates.app {
                (t.upd_status_new.replace("{v}", &r.version), pal.accent)
            } else if self.updates.restart.is_some() {
                (t.upd_installed_ok.to_string(), pal.success)
            } else if let Some(e) = &self.updates.check_error {
                (t.upd_check_failed.replace("{e}", &crate::fmt::clean_display(e, 120)), pal.warning)
            } else if self.updates.checked {
                (t.upd_status_ok.to_string(), pal.success)
            } else {
                (String::new(), pal.dim)
            };
            row(ui, &skin, t.upd_auto, Some(t.upd_auto_desc), |ui| {
                w::switch(ui, &skin, &mut self.settings.auto_update_check);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let label = if self.updates.checking { t.upd_checking } else { t.upd_check_now };
                if w::secondary_button(ui, &skin, label, Some(Icon::Retry)).clicked() && !self.updates.checking {
                    self.check_updates(&ctx, true);
                }
                if self.updates.count() > 0
                    && self.updates.dismissed
                    && w::secondary_button(ui, &skin, t.upd_show, Some(Icon::Download)).clicked()
                {
                    self.updates.dismissed = false;
                }
                if !status.is_empty() {
                    ui.add(egui::Label::new(RichText::new(status).font(font(12.5)).color(col)).wrap());
                }
            });
            w::divider(ui, &skin);
            ui.add(egui::Label::new(RichText::new(t.about_text).color(pal.dim)).wrap());
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(t.legal_note).font(font(12.5)).color(pal.faint)).wrap());
        });
    }
}

// Per-tool progress lines for the installer
pub fn install_progress(ui: &mut Ui, skin: &Skin, t: &Tr, st: &crate::app::InstallState) {
    use crate::installer::Stage;
    let pal = skin.pal;
    for (component, stage) in &st.items {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            match stage {
                Stage::Done(_) | Stage::UpToDate(_) => icons::paint(ui.painter(), r, Icon::Check, pal.success),
                Stage::Waiting => icons::paint(ui.painter(), r, Icon::Clock, pal.faint),
                Stage::Failed(_) => icons::paint(ui.painter(), r, Icon::Alert, pal.danger),
                Stage::Unsupported(_) => icons::paint(ui.painter(), r, Icon::Alert, pal.warning),
                _ => w::spinner(ui.painter(), r.center(), 6.0, pal.accent, ui.input(|i| i.time)),
            }
            ui.label(RichText::new(component.name()).font(font_bold(13.5)).color(pal.text));
            let (text, col) = match stage {
                Stage::Waiting => (t.inst_waiting.to_string(), pal.faint),
                Stage::Resolving => (t.inst_resolving.to_string(), pal.dim),
                Stage::Downloading { done, total } => {
                    let size = match total {
                        Some(tot) => format!("{} / {}", crate::fmt::format_bytes(*done), crate::fmt::format_bytes(*tot)),
                        None => crate::fmt::format_bytes(*done),
                    };
                    (format!("{} {size}", t.inst_downloading), pal.dim)
                }
                Stage::Verifying => (t.inst_verifying.to_string(), pal.dim),
                Stage::Extracting => (t.inst_extracting.to_string(), pal.dim),
                Stage::Done(v) => (t.inst_done.replace("{v}", v), pal.success),
                Stage::UpToDate(v) => (t.inst_uptodate.replace("{v}", v), pal.dim),
                Stage::Failed(e) if e == "checksum mismatch" => (t.inst_checksum.to_string(), pal.danger),
                Stage::Failed(e) => (format!("{}: {}", t.inst_failed, crate::fmt::clean_display(e, 160)), pal.danger),
                Stage::Unsupported(cmd) => (t.inst_unsupported.replace("{cmd}", cmd), pal.warning),
            };
            ui.add(
                egui::Label::new(RichText::new(text).font(font(12.5)).color(col))
                    .wrap()
                    .selectable(true),
            );
        });
        match stage {
            Stage::Downloading { done, total } => {
                let frac = total.filter(|t| *t > 0).map(|t| (*done as f64 / t as f64) as f32);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 8.0;
                    ui.add_space(24.0);
                    w::progress_bar(ui, skin, egui::Id::unique(("inst", component.name())), frac, true, None);
                });
            }
            Stage::Resolving | Stage::Verifying | Stage::Extracting => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 8.0;
                    ui.add_space(24.0);
                    w::progress_bar(ui, skin, egui::Id::unique(("inst", component.name())), None, true, None);
                });
            }
            _ => {}
        }
    }
}
