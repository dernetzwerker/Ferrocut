// Ferrocut: grab, trim, keep
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod detect;
mod engine;
mod fmt;
mod fsx;
mod i18n;
mod installer;
mod media;
mod settings;
mod shell;
mod tools;
mod ui;
mod updater;

// Procedural window icon: solid accent square with a download arrow
fn icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    let accent = [77.0f32, 124.0, 254.0];
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let r = 14.0;
            let cx = fx.clamp(r, size as f32 - r);
            let cy = fy.clamp(r, size as f32 - r);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let alpha = (r + 0.5 - d).clamp(0.0, 1.0);
            let mut c = accent;
            let ax = (fx - 32.0).abs();
            let shaft = ax < 3.5 && (14.0..40.0).contains(&fy);
            let head = (26.0..=44.0).contains(&fy) && ax <= (44.0 - fy) * 0.95 && ax >= (44.0 - fy) * 0.95 - 5.0;
            let base = (48.0..53.0).contains(&fy) && (14.0..50.0).contains(&fx) && !(27.0..37.0).contains(&fx);
            if shaft || head || base {
                c = [255.0, 255.0, 255.0];
            }
            let i = (y * size + x) * 4;
            rgba[i] = c[0] as u8;
            rgba[i + 1] = c[1] as u8;
            rgba[i + 2] = c[2] as u8;
            rgba[i + 3] = (alpha * 255.0) as u8;
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn main() -> eframe::Result<()> {
    // Version probe from the updater, or the first start after an update
    if !updater::handle_startup_args() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ferrocut")
            .with_app_id("ferrocut")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([920.0, 620.0])
            .with_icon(icon())
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Ferrocut", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
