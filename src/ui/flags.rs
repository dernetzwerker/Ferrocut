// Country flags for the language menus. Neither Inter nor egui's fonts contain flag emoji, so the
// flags are computed once per pixel and kept as small textures.

use crate::i18n::Lang;
use egui::{Color32, ColorImage, Id, Image, TextureHandle, TextureOptions, Vec2, vec2};

const W: usize = 72;
const H: usize = 48;
// Subsamples per axis, for smooth diagonals and corners
const SS: usize = 4;

type Rgb = [f32; 3];

const fn hex(v: u32) -> Rgb {
    [((v >> 16) & 0xFF) as f32, ((v >> 8) & 0xFF) as f32, (v & 0xFF) as f32]
}

const WHITE: Rgb = hex(0xFFFFFF);

fn pick(v: f32, colors: [Rgb; 3]) -> Rgb {
    colors[((v * 3.0) as usize).min(2)]
}

fn dist(x: f32, y: f32, cx: f32, cy: f32) -> f32 {
    (x - cx).hypot(y - cy)
}

// Five-pointed star with one tip pointing left
fn in_star(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> bool {
    use std::f32::consts::PI;
    let step = 2.0 * PI / 5.0;
    let (dx, dy) = (cx - x, y - cy);
    // Folded into the half-sector between a tip (angle 0) and the next inner corner
    let a = (dy.atan2(dx) + step / 2.0).rem_euclid(step) - step / 2.0;
    let (px, py) = (dx.hypot(dy) * a.abs().cos(), dx.hypot(dy) * a.abs().sin());
    let inner = r * 0.381_966;
    let (ix, iy) = (inner * (step / 2.0).cos(), inner * (step / 2.0).sin());
    (ix - r) * py - iy * (px - r) >= 0.0
}

fn union_jack(x: f32, y: f32) -> Rgb {
    let (red, blue) = (hex(0xC8102E), hex(0x012169));
    let (dx, dy) = (x - 0.75, y - 0.5);
    let cross = dx.abs().min(dy.abs());
    if cross < 0.1 {
        return red;
    }
    if cross < 1.0 / 6.0 {
        return WHITE;
    }
    // Vertical distance to the diagonal of this quadrant, turned into a perpendicular one
    let off = (dy.abs() - dx.abs() / 1.5) * dy.signum() * (1.5 / 3.25f32.sqrt());
    // The thin red bars sit below the diagonal on the hoist side and above it on the fly side
    let side = if dx < 0.0 { off } else { -off };
    if (0.0..1.0 / 15.0).contains(&side) {
        red
    } else if off.abs() < 0.1 {
        WHITE
    } else {
        blue
    }
}

fn brazil(x: f32, y: f32) -> Rgb {
    if dist(x, y, 0.75, 0.5) < 0.25 {
        let band = (dist(x, y, 0.62, 1.11) - 0.65).abs() < 0.032;
        return if band { WHITE } else { hex(0x002776) };
    }
    if (x - 0.75).abs() / 0.63 + (y - 0.5).abs() / 0.415 < 1.0 {
        hex(0xFEDF00)
    } else {
        hex(0x009B3A)
    }
}

fn turkey(x: f32, y: f32) -> Rgb {
    let crescent = dist(x, y, 0.5, 0.5) < 0.25 && dist(x, y, 0.5625, 0.5) >= 0.2;
    if crescent || in_star(x, y, 0.82, 0.5, 0.125) {
        WHITE
    } else {
        hex(0xE30A17)
    }
}

// Flag color at x in 0..1.5 and y in 0..1
fn color_at(lang: Lang, x: f32, y: f32) -> Rgb {
    let across = x / 1.5;
    match lang {
        Lang::En => union_jack(x, y),
        Lang::De => pick(y, [hex(0x000000), hex(0xDD0000), hex(0xFFCE00)]),
        Lang::Es if (0.25..0.75).contains(&y) => hex(0xF1BF00),
        Lang::Es => hex(0xAA151B),
        Lang::Fr => pick(across, [hex(0x0055A4), WHITE, hex(0xEF4135)]),
        Lang::It => pick(across, [hex(0x008C45), WHITE, hex(0xCD212A)]),
        Lang::Pt => brazil(x, y),
        Lang::Nl => pick(y, [hex(0xAE1C28), WHITE, hex(0x21468B)]),
        Lang::Pl if y < 0.5 => WHITE,
        Lang::Pl => hex(0xDC143C),
        Lang::Tr => turkey(x, y),
        Lang::Ru => pick(y, [WHITE, hex(0x0039A6), hex(0xD52B1E)]),
    }
}

fn render(lang: Lang) -> ColorImage {
    let mut px = Vec::with_capacity(W * H);
    let n = (SS * SS) as f32;
    let radius = 7.0;
    for j in 0..H {
        for i in 0..W {
            let (mut sum, mut cover) = ([0.0f32; 3], 0.0f32);
            for k in 0..SS * SS {
                let x = i as f32 + ((k % SS) as f32 + 0.5) / SS as f32;
                let y = j as f32 + ((k / SS) as f32 + 0.5) / SS as f32;
                // Distance to the rounded outline; negative inside
                let qx = (x - W as f32 / 2.0).abs() - (W as f32 / 2.0 - radius);
                let qy = (y - H as f32 / 2.0).abs() - (H as f32 / 2.0 - radius);
                let edge = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
                if edge > 0.0 {
                    continue;
                }
                let c = color_at(lang, x / H as f32, y / H as f32);
                // A gray hairline keeps white stripes visible on light menus and black ones on dark menus
                let mix = if edge > -2.5 { 0.35 } else { 0.0 };
                for (s, v) in sum.iter_mut().zip(c) {
                    *s += v + (128.0 - v) * mix;
                }
                cover += 1.0;
            }
            let c = sum.map(|s| (s / cover.max(1.0)).round() as u8);
            px.push(Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (cover / n * 255.0).round() as u8));
        }
    }
    ColorImage::new([W, H], px)
}

// Ready to be placed in front of a language name
pub fn image(ctx: &egui::Context, lang: Lang, height: f32) -> Image<'static> {
    let id = Id::unique(("flag", lang.native_name()));
    let tex = match ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        Some(t) => t,
        None => {
            let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            let t = ctx.load_texture(format!("flag-{lang:?}"), render(lang), options);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    let size: Vec2 = vec2(height * W as f32 / H as f32, height);
    Image::new((tex.id(), size)).fit_to_exact_size(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_its_own_flag() {
        let flags: Vec<_> = Lang::ALL.iter().map(|l| render(*l)).collect();
        for (i, a) in flags.iter().enumerate() {
            assert_eq!(a.pixels()[0].a(), 0, "corners are rounded");
            assert_eq!(a.pixels()[W * H / 2 + W / 2].a(), 255);
            for b in &flags[i + 1..] {
                assert_ne!(a.pixels(), b.pixels());
            }
        }
        // Writes a contact sheet for checking the drawings by eye
        if let Some(path) = std::env::var_os("FERROCUT_FLAG_SHEET") {
            let mut sheet = image::RgbaImage::from_pixel((W * 5) as u32, (H * 2) as u32, image::Rgba([40, 40, 46, 255]));
            for (n, f) in flags.iter().enumerate() {
                for (k, c) in f.pixels().iter().enumerate().filter(|(_, c)| c.a() > 127) {
                    let (x, y) = (n % 5 * W + k % W, n / 5 * H + k / W);
                    sheet.put_pixel(x as u32, y as u32, image::Rgba([c.r(), c.g(), c.b(), 255]));
                }
            }
            sheet.save(path).unwrap();
        }
    }
}
