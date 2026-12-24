// Vector line icons drawn on a 16×16 grid, so every icon shares one stroke weight and style

use egui::epaint::PathShape;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Download,
    Queue,
    Cut,
    Sliders,
    Paste,
    Close,
    Folder,
    Play,
    Pause,
    Volume,
    Retry,
    Check,
    Alert,
    Film,
    Link,
    Globe,
    Music,
    Clock,
    Shield,
}

struct Grid {
    origin: Pos2,
    scale: f32,
}

impl Grid {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }
}

fn arc(g: &Grid, cx: f32, cy: f32, r: f32, from: f32, to: f32, steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            g.p(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn capsule(g: &Grid, cx: f32, cy: f32, half: f32, r: f32, angle: f32) -> Vec<Pos2> {
    let (s, c) = angle.sin_cos();
    let mut pts = Vec::new();
    for (end, start_a) in [(half, -PI / 2.0), (-half, PI / 2.0)] {
        for i in 0..=10 {
            let a = start_a + PI * i as f32 / 10.0;
            let (lx, ly) = (end + r * a.cos(), r * a.sin());
            pts.push(g.p(cx + lx * c - ly * s, cy + lx * s + ly * c));
        }
    }
    pts
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let g = Grid {
        origin: rect.center() - vec2(size, size) / 2.0,
        scale: size / 16.0,
    };
    let s = Stroke::new((1.5 * g.scale).max(1.2), color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([g.p(a.0, a.1), g.p(b.0, b.1)], s);
    };
    let poly = |pts: &[(f32, f32)], closed: bool| {
        let pts: Vec<Pos2> = pts.iter().map(|(x, y)| g.p(*x, *y)).collect();
        if closed {
            p.add(PathShape::closed_line(pts, s));
        } else {
            p.add(PathShape::line(pts, s));
        }
    };
    match icon {
        Icon::Download => {
            line((8.0, 2.0), (8.0, 10.5));
            poly(&[(4.5, 7.5), (8.0, 11.0), (11.5, 7.5)], false);
            line((3.0, 14.0), (13.0, 14.0));
        }
        Icon::Queue => {
            for y in [4.0, 8.0, 12.0] {
                line((5.5, y), (14.0, y));
                p.circle_filled(g.p(2.5, y), 1.1 * g.scale, color);
            }
        }
        Icon::Cut => {
            p.circle_stroke(g.p(4.5, 11.8), 2.2 * g.scale, s);
            p.circle_stroke(g.p(11.5, 11.8), 2.2 * g.scale, s);
            line((6.1, 10.2), (12.2, 2.0));
            line((9.9, 10.2), (3.8, 2.0));
        }
        Icon::Sliders => {
            for (y, k) in [(4.0, 10.5), (8.0, 5.0), (12.0, 11.0)] {
                line((2.0, y), (14.0, y));
                p.circle_filled(g.p(k, y), 2.1 * g.scale, color);
            }
        }
        Icon::Paste => {
            poly(&[(4.0, 3.5), (12.0, 3.5), (12.0, 14.5), (4.0, 14.5)], true);
            p.rect_filled(Rect::from_min_max(g.p(6.0, 1.8), g.p(10.0, 4.8)), 1.0 * g.scale, color);
            line((6.5, 8.5), (9.5, 8.5));
            line((6.5, 11.5), (9.5, 11.5));
        }
        Icon::Close => {
            line((4.0, 4.0), (12.0, 12.0));
            line((12.0, 4.0), (4.0, 12.0));
        }
        Icon::Folder => {
            poly(&[(2.0, 4.0), (6.3, 4.0), (7.8, 5.8), (14.0, 5.8), (14.0, 13.0), (2.0, 13.0)], true);
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![g.p(5.0, 3.0), g.p(13.0, 8.0), g.p(5.0, 13.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for x in [4.0, 9.5] {
                p.rect_filled(Rect::from_min_max(g.p(x, 3.0), g.p(x + 2.8, 13.0)), 0.8 * g.scale, color);
            }
        }
        Icon::Volume => {
            poly(&[(2.0, 6.0), (4.6, 6.0), (8.0, 3.0), (8.0, 13.0), (4.6, 10.0), (2.0, 10.0)], true);
            for r in [2.8, 5.4] {
                p.add(PathShape::line(arc(&g, 8.2, 8.0, r, -PI / 4.0, PI / 4.0, 10), s));
            }
        }
        Icon::Retry => {
            let pts = arc(&g, 8.0, 8.5, 5.0, -PI * 0.35, PI * 1.45, 24);
            p.add(PathShape::line(pts, s));
            let tip = (8.0 + 5.0 * (-PI * 0.35).cos(), 8.5 + 5.0 * (-PI * 0.35).sin());
            poly(&[(tip.0 - 3.2, tip.1 - 0.6), (tip.0, tip.1), (tip.0 + 0.4, tip.1 + 3.2)], false);
        }
        Icon::Check => poly(&[(3.0, 8.5), (6.5, 12.0), (13.0, 4.5)], false),
        Icon::Alert => {
            poly(&[(8.0, 2.0), (14.5, 13.5), (1.5, 13.5)], true);
            line((8.0, 6.2), (8.0, 9.6));
            p.circle_filled(g.p(8.0, 11.6), 0.9 * g.scale, color);
        }
        Icon::Film => {
            poly(&[(2.0, 3.0), (14.0, 3.0), (14.0, 13.0), (2.0, 13.0)], true);
            line((5.0, 3.0), (5.0, 13.0));
            line((11.0, 3.0), (11.0, 13.0));
            line((2.0, 8.0), (5.0, 8.0));
            line((11.0, 8.0), (14.0, 8.0));
        }
        Icon::Link => {
            let a = -PI / 4.0;
            p.add(PathShape::closed_line(capsule(&g, 5.6, 10.4, 1.6, 2.4, a), s));
            p.add(PathShape::closed_line(capsule(&g, 10.4, 5.6, 1.6, 2.4, a), s));
        }
        Icon::Globe => {
            p.circle_stroke(g.p(8.0, 8.0), 6.0 * g.scale, s);
            let ellipse: Vec<Pos2> = (0..=32)
                .map(|i| {
                    let t = i as f32 / 32.0 * 2.0 * PI;
                    g.p(8.0 + 2.6 * t.cos(), 8.0 + 6.0 * t.sin())
                })
                .collect();
            p.add(PathShape::line(ellipse, s));
            line((2.0, 8.0), (14.0, 8.0));
        }
        Icon::Music => {
            line((6.0, 12.0), (6.0, 3.0));
            line((6.0, 3.0), (13.0, 1.8));
            line((13.0, 1.8), (13.0, 10.8));
            p.circle_filled(g.p(4.4, 12.4), 1.9 * g.scale, color);
            p.circle_filled(g.p(11.4, 11.2), 1.9 * g.scale, color);
        }
        Icon::Clock => {
            p.circle_stroke(g.p(8.0, 8.0), 6.0 * g.scale, s);
            poly(&[(8.0, 4.5), (8.0, 8.0), (10.6, 9.6)], false);
        }
        Icon::Shield => {
            poly(&[(8.0, 1.8), (13.5, 3.8), (13.0, 9.0), (8.0, 14.2), (3.0, 9.0), (2.5, 3.8)], true);
            poly(&[(5.6, 8.0), (7.4, 9.8), (10.6, 6.2)], false);
        }
    }
}

// Allocates a square and paints an icon into it
pub fn show(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, icon, color);
    }
    resp
}

pub fn square(center: Pos2, size: f32) -> Rect {
    Rect::from_center_size(center, vec2(size, size))
}
