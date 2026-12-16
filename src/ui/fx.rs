// Ambient effects: animated backgrounds (rain, snow, interactive grid), the cursor spotlight
// and the custom pointer. Everything is drawn with plain meshes, no textures or shaders.

use crate::settings::{Backdrop, CursorStyle, Effects, Rgb};
use crate::ui::theme::Palette;
use egui::{Color32, CursorIcon, Id, LayerId, Mesh, Order, Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};

const RIPPLE_LIFE: f64 = 1.6;

struct Drop {
    x: f32,
    y: f32,
    len: f32,
    speed: f32,
    z: f32,
}

struct Flake {
    x: f32,
    y: f32,
    r: f32,
    speed: f32,
    phase: f32,
    vx: f32,
    vy: f32,
}

struct Splash {
    pos: Pos2,
    age: f32,
}

// A fragment broken out of a lattice: a short chain of nodes along grid axes, simulated as a
// soft rope (distance constraints between neighbours, weaker ones across joints keep the shape)
struct Thread {
    pts: Vec<Pos2>,
    vel: Vec<Vec2>,
    rest: Vec<f32>,
    bend: Vec<f32>,
    z: f32,
    phase: f32,
    grab: Option<Grab>,
    cool: f32,
}

// A thread hanging on the pointer by one of its nodes
struct Grab {
    node: usize,
    offset: Vec2,
    left: f32,
}

pub struct Fx {
    rain: Vec<Drop>,
    splashes: Vec<Splash>,
    snow: Vec<Flake>,
    threads: Vec<Thread>,
    ripples: Vec<(Pos2, f64)>,
    smooth: Option<Pos2>,
    last_mouse: Option<Pos2>,
    mouse_vel: Vec2,
    trail: Option<Pos2>,
    seed: u64,
}

impl Default for Fx {
    fn default() -> Self {
        Self {
            rain: Vec::new(),
            splashes: Vec::new(),
            snow: Vec::new(),
            threads: Vec::new(),
            ripples: Vec::new(),
            smooth: None,
            last_mouse: None,
            mouse_vel: Vec2::ZERO,
            trail: None,
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn approach(current: Pos2, target: Pos2, rate: f32, dt: f32) -> Pos2 {
    current + (target - current) * (1.0 - (-rate * dt).exp())
}

// Adds a line segment as a quad so both ends can carry their own color
fn quad(mesh: &mut Mesh, a: Pos2, b: Pos2, width: f32, ca: Color32, cb: Color32) {
    let d = b - a;
    let len = d.length();
    if len < 0.01 {
        return;
    }
    let n = vec2(-d.y, d.x) / len * (width / 2.0);
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(a + n, ca);
    mesh.colored_vertex(a - n, ca);
    mesh.colored_vertex(b - n, cb);
    mesh.colored_vertex(b + n, cb);
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

// Radial falloff built from rings; the alpha profile approximates a smooth gaussian
fn radial_light(painter: &Painter, center: Pos2, radius: f32, color: Color32, strength: f32) {
    const SEG: usize = 64;
    let stops = [(0.0, 1.0), (0.22, 0.78), (0.45, 0.45), (0.7, 0.17), (1.0, 0.0)];
    let mut mesh = Mesh::default();
    let ring = |mesh: &mut Mesh, r: f32, a: f32| {
        let c = Palette::alpha(color, a * strength);
        for k in 0..SEG {
            let ang = k as f32 / SEG as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(center + vec2(ang.cos(), ang.sin()) * r, c);
        }
    };
    mesh.colored_vertex(center, Palette::alpha(color, strength));
    for (f, a) in stops.iter().skip(1) {
        ring(&mut mesh, radius * f, *a);
    }
    for k in 0..SEG as u32 {
        let n = (k + 1) % SEG as u32;
        mesh.add_triangle(0, 1 + k, 1 + n);
    }
    for ring_i in 0..(stops.len() as u32 - 2) {
        let a0 = 1 + ring_i * SEG as u32;
        let b0 = a0 + SEG as u32;
        for k in 0..SEG as u32 {
            let n = (k + 1) % SEG as u32;
            mesh.add_triangle(a0 + k, b0 + k, b0 + n);
            mesh.add_triangle(a0 + k, b0 + n, a0 + n);
        }
    }
    painter.add(mesh);
}

// xorshift64*: fast and good enough for particle placement
fn next_rand(seed: &mut u64) -> f32 {
    let mut x = *seed;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *seed = x;
    ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
}

// Stable per-cell noise in [0, 1) so the broken lattice keeps the same gaps every frame
fn hash01(a: u32, b: u32, salt: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

// Moves two nodes towards their rest distance; a pinned node does not move
fn constrain(pts: &mut [Pos2], a: usize, b: usize, rest: f32, stiffness: f32, pinned: Option<usize>) {
    let d = pts[b] - pts[a];
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let corr = d * ((len - rest) / len * stiffness);
    match (pinned == Some(a), pinned == Some(b)) {
        (true, false) => pts[b] -= corr,
        (false, true) => pts[a] += corr,
        (false, false) => {
            pts[a] += corr * 0.5;
            pts[b] -= corr * 0.5;
        }
        (true, true) => {}
    }
}

impl Fx {
    fn rand(&mut self) -> f32 {
        next_rand(&mut self.seed)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand()
    }

    pub fn backdrop_color(fx: &Effects, pal: &Palette) -> Color32 {
        if let Some(c) = fx.backdrop_color {
            return rgb(c);
        }
        match fx.backdrop {
            Backdrop::Snow => Palette::mix(pal.text, pal.accent, 0.15),
            Backdrop::Rain => Palette::mix(pal.dim, pal.accent, 0.4),
            Backdrop::Threads => Palette::mix(pal.accent, pal.text, 0.2),
            _ => pal.accent,
        }
    }

    // Paints the window background, the ambient scene and the cursor light. Must run before the
    // panels are shown so they draw on top of it.
    pub fn paint_background(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        rect: Rect,
        pal: &Palette,
        fx: &Effects,
        reduce_motion: bool,
    ) {
        painter.rect_filled(rect, 0.0, pal.bg);
        let (dt, now, hover, focused, clicked) = ctx.input(|i| {
            (
                i.stable_dt.clamp(0.0, 0.05),
                i.time,
                i.pointer.hover_pos(),
                i.focused,
                i.pointer.primary_pressed(),
            )
        });
        let dt = if reduce_motion { 0.0 } else { dt };

        // Smoothed pointer drives every interaction so the scene never jitters
        match hover {
            Some(m) => {
                let s = self.smooth.unwrap_or(m);
                self.smooth = Some(approach(s, m, 10.0, dt.max(0.001)));
                if let Some(last) = self.last_mouse
                    && dt > 0.0
                {
                    let v = (m - last) / dt;
                    self.mouse_vel = self.mouse_vel + (v - self.mouse_vel) * (1.0 - (-12.0 * dt).exp());
                }
                self.last_mouse = Some(m);
            }
            None => {
                self.smooth = None;
                self.last_mouse = None;
                self.mouse_vel = Vec2::ZERO;
            }
        }
        if dt > 0.0 {
            self.mouse_vel *= (-4.0 * dt).exp();
        }

        let interact = fx.backdrop_interact;
        if clicked
            && let Some(m) = hover
            && interact > 0.0
            && !reduce_motion
            && fx.backdrop != Backdrop::None
        {
            self.ripples.push((m, now));
            if self.ripples.len() > 8 {
                self.ripples.remove(0);
            }
        }
        self.ripples.retain(|(_, t)| now - t < RIPPLE_LIFE);

        let color = Self::backdrop_color(fx, pal);
        let animated = match fx.backdrop {
            Backdrop::None => false,
            Backdrop::Rain => {
                self.rain_scene(painter, rect, color, fx, dt);
                true
            }
            Backdrop::Snow => {
                self.snow_scene(painter, rect, color, fx, dt, now);
                true
            }
            Backdrop::Grid => {
                self.grid_scene(painter, rect, color, fx, now, reduce_motion);
                true
            }
            Backdrop::Threads => {
                let click = if clicked && interact > 0.0 { hover } else { None };
                self.threads_scene(painter, rect, color, fx, dt, now, click);
                true
            }
        };
        if fx.backdrop != Backdrop::Threads {
            self.threads.clear();
        }
        if fx.backdrop != Backdrop::Rain {
            self.rain.clear();
            self.splashes.clear();
        }
        if fx.backdrop != Backdrop::Snow {
            self.snow.clear();
        }

        if fx.spotlight
            && let Some(m) = self.smooth
        {
            let c = fx.spotlight_color.map_or(pal.accent, rgb);
            // Light needs more alpha on light backgrounds to stay visible
            let k = if pal.dark { 0.45 } else { 0.3 };
            radial_light(painter, m, fx.spotlight_radius, c, fx.spotlight_strength * k);
        }

        let settling = match (self.smooth, hover) {
            (Some(s), Some(m)) => (s - m).length() > 0.5,
            _ => false,
        };
        if animated && !reduce_motion {
            let fps = if focused { 60.0 } else { 24.0 };
            ctx.request_repaint_after(std::time::Duration::from_secs_f32(1.0 / fps));
        } else if settling || !self.ripples.is_empty() {
            ctx.request_repaint();
        }
    }

    fn rain_scene(&mut self, painter: &Painter, rect: Rect, color: Color32, fx: &Effects, dt: f32) {
        let area = rect.width() * rect.height();
        let target = ((area / 700_000.0) * 170.0 * fx.backdrop_density).clamp(8.0, 900.0) as usize;
        let wind = 0.14;
        while self.rain.len() < target {
            let x = self.range(rect.left() - 60.0, rect.right() + 60.0);
            let y = self.range(rect.top() - rect.height(), rect.bottom());
            let z = self.range(0.35, 1.0);
            let len = self.range(10.0, 24.0);
            let speed = self.range(650.0, 1000.0);
            self.rain.push(Drop { x, y, len, speed, z });
        }
        self.rain.truncate(target);

        let speed = fx.backdrop_speed;
        let umbrella = 70.0 + 110.0 * fx.backdrop_interact;
        let mouse = self.smooth;
        let mut respawn = Vec::new();
        for (i, d) in self.rain.iter_mut().enumerate() {
            let v = d.speed * speed * (0.55 + 0.45 * d.z);
            d.y += v * dt;
            d.x += v * wind * dt;
            // The pointer acts like an umbrella: drops slide off to the sides
            if let Some(m) = mouse
                && fx.backdrop_interact > 0.0
            {
                let dx = d.x - m.x;
                let dy = d.y - m.y;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist < umbrella && dy < umbrella * 0.4 {
                    let push = (1.0 - dist / umbrella) * 900.0 * fx.backdrop_interact * dt;
                    d.x += if dx >= 0.0 { push } else { -push };
                }
            }
            if d.y > rect.bottom() || d.x > rect.right() + 80.0 {
                respawn.push(i);
            }
        }
        for i in respawn {
            let (x, z) = (self.rain[i].x, self.rain[i].z);
            if x >= rect.left() && x <= rect.right() && self.rand() < 0.4 && self.splashes.len() < 240 && dt > 0.0 {
                self.splashes.push(Splash {
                    pos: pos2(x, rect.bottom() - 2.0 - (1.0 - z) * 30.0),
                    age: 0.0,
                });
            }
            let nx = self.range(rect.left() - rect.height() * wind - 40.0, rect.right());
            let ny = rect.top() - self.range(10.0, 160.0);
            let d = &mut self.rain[i];
            d.x = nx;
            d.y = ny;
        }

        let alpha = fx.backdrop_opacity;
        let mut mesh = Mesh::default();
        for d in &self.rain {
            let len = d.len * (0.6 + 0.4 * d.z) * (0.7 + 0.3 * speed.min(2.0));
            let head = pos2(d.x, d.y);
            let tail = head - vec2(wind, 1.0) * len;
            let a = alpha * (0.25 + 0.75 * d.z);
            quad(
                &mut mesh,
                tail,
                head,
                0.6 + 0.9 * d.z,
                Palette::alpha(color, 0.0),
                Palette::alpha(color, a),
            );
        }
        painter.add(mesh);
        for s in &mut self.splashes {
            s.age += dt;
        }
        self.splashes.retain(|s| s.age < 0.4);
        for s in &self.splashes {
            let t = s.age / 0.4;
            let r = 2.0 + 9.0 * t;
            let a = alpha * (1.0 - t) * 0.8;
            painter.line_segment(
                [s.pos + vec2(-r, 0.0), s.pos + vec2(-r * 0.4, -r * 0.25)],
                Stroke::new(1.0, Palette::alpha(color, a)),
            );
            painter.line_segment(
                [s.pos + vec2(r, 0.0), s.pos + vec2(r * 0.4, -r * 0.25)],
                Stroke::new(1.0, Palette::alpha(color, a)),
            );
        }
    }

    fn snow_scene(&mut self, painter: &Painter, rect: Rect, color: Color32, fx: &Effects, dt: f32, now: f64) {
        let area = rect.width() * rect.height();
        let target = ((area / 700_000.0) * 140.0 * fx.backdrop_density).clamp(8.0, 900.0) as usize;
        while self.snow.len() < target {
            let x = self.range(rect.left(), rect.right());
            let y = self.range(rect.top() - 40.0, rect.bottom());
            let r = self.range(0.8, 3.4);
            let speed = self.range(18.0, 42.0);
            let phase = self.range(0.0, std::f32::consts::TAU);
            self.snow.push(Flake {
                x,
                y,
                r,
                speed,
                phase,
                vx: 0.0,
                vy: 0.0,
            });
        }
        self.snow.truncate(target);

        let speed = fx.backdrop_speed;
        let reach = 90.0 + 140.0 * fx.backdrop_interact;
        let mouse = self.smooth;
        let mvel = self.mouse_vel;
        let t = now as f32;
        let damping = (-2.2 * dt).exp();
        for f in &mut self.snow {
            let depth = f.r / 3.4;
            if let Some(m) = mouse
                && fx.backdrop_interact > 0.0
            {
                let d = pos2(f.x, f.y) - m;
                let dist = d.length().max(1.0);
                if dist < reach {
                    let fall = 1.0 - dist / reach;
                    // Repelled by the pointer and swept along by its motion
                    let push = d / dist * fall * 420.0 * fx.backdrop_interact;
                    let sweep = mvel * fall * 1.1 * fx.backdrop_interact;
                    f.vx += (push.x + sweep.x) * dt;
                    f.vy += (push.y + sweep.y) * dt;
                }
            }
            f.vx = (f.vx * damping).clamp(-600.0, 600.0);
            f.vy = (f.vy * damping).clamp(-600.0, 600.0);
            let sway = (t * 0.9 + f.phase).sin() * 22.0 * (0.4 + depth);
            f.x += (sway * 0.6 + f.vx) * dt * speed.max(0.4);
            f.y += (f.speed * (0.5 + depth) * speed + f.vy) * dt;
            if f.y > rect.bottom() + 6.0 {
                f.y = rect.top() - 6.0;
            }
            if f.y < rect.top() - 40.0 {
                f.y = rect.bottom();
            }
            if f.x > rect.right() + 6.0 {
                f.x = rect.left() - 6.0;
            } else if f.x < rect.left() - 6.0 {
                f.x = rect.right() + 6.0;
            }
        }

        let alpha = fx.backdrop_opacity;
        for f in &self.snow {
            let depth = f.r / 3.4;
            let a = alpha * (0.35 + 0.65 * depth);
            let p = pos2(f.x, f.y);
            if f.r > 2.2 {
                painter.circle_filled(p, f.r * 2.2, Palette::alpha(color, a * 0.12));
            }
            painter.circle_filled(p, f.r, Palette::alpha(color, a));
        }
    }

    fn grid_scene(&mut self, painter: &Painter, rect: Rect, color: Color32, fx: &Effects, now: f64, reduce_motion: bool) {
        let s = fx.grid_size;
        let cols = (rect.width() / s).ceil() as usize + 2;
        let rows = (rect.height() / s).ceil() as usize + 2;
        if cols * rows > 40_000 {
            return;
        }
        let t = if reduce_motion { 0.0 } else { now as f32 * fx.backdrop_speed };
        let mouse = self.smooth;
        let reach = (120.0 + 160.0 * fx.backdrop_interact).max(1.0);
        let strength = 30.0 * fx.backdrop_interact;
        let base_a = fx.backdrop_opacity * 0.3;
        let ripples: Vec<(Pos2, f32)> = self.ripples.iter().map(|(p, t0)| (*p, (now - t0) as f32)).collect();

        // Displaced position and brightness for every grid point
        let mut pts = Vec::with_capacity(cols * rows);
        let mut glow = Vec::with_capacity(cols * rows);
        for j in 0..rows {
            for i in 0..cols {
                let p0 = pos2(rect.left() + (i as f32 - 0.5) * s, rect.top() + (j as f32 - 0.5) * s);
                // Slow travelling wave keeps the grid alive even without input
                let wave = vec2((p0.y * 0.012 + t * 0.8).sin() * 2.0, (p0.x * 0.010 + t * 0.6).cos() * 2.0);
                let mut p = p0 + wave;
                let mut light = 0.0f32;
                if let Some(m) = mouse {
                    let d = p0 - m;
                    let dist = d.length();
                    let f = (-(dist / reach).powi(2)).exp();
                    if dist > 0.5 {
                        p += d / dist * f * strength;
                    }
                    light += f;
                }
                for (c, age) in &ripples {
                    let d = p0 - *c;
                    let dist = d.length();
                    let front = age * 460.0;
                    let band = (-((dist - front) / 38.0).powi(2)).exp();
                    let fade = 1.0 - age / RIPPLE_LIFE as f32;
                    if dist > 0.5 {
                        p += d / dist * band * fade * 16.0 * fx.backdrop_interact.max(0.3);
                    }
                    light += band * fade * 0.9;
                }
                pts.push(p);
                glow.push(light.min(1.5));
            }
        }
        let col_at = |k: usize| Palette::alpha(color, (base_a + glow[k] * 0.55 * fx.backdrop_opacity.sqrt()).min(1.0));
        let width_at = |k: usize| 1.0 + glow[k] * 0.8;
        let mut mesh = Mesh::default();
        for j in 0..rows {
            for i in 0..cols {
                let k = j * cols + i;
                if i + 1 < cols {
                    let k2 = k + 1;
                    quad(
                        &mut mesh,
                        pts[k],
                        pts[k2],
                        (width_at(k) + width_at(k2)) / 2.0,
                        col_at(k),
                        col_at(k2),
                    );
                }
                if j + 1 < rows {
                    let k2 = k + cols;
                    quad(
                        &mut mesh,
                        pts[k],
                        pts[k2],
                        (width_at(k) + width_at(k2)) / 2.0,
                        col_at(k),
                        col_at(k2),
                    );
                }
            }
        }
        painter.add(mesh);
        for (k, p) in pts.iter().enumerate() {
            if glow[k] > 0.08 {
                painter.circle_filled(*p, 1.2 + glow[k] * 2.0, Palette::alpha(color, (glow[k] * 0.8).min(1.0)));
            }
        }
    }

    fn spawn_thread(&mut self, rect: Rect, s: f32, anywhere: bool) -> Thread {
        // Walk along the grid axes with the odd right-angle turn: single strands, L- and Z-shapes
        let n = if self.rand() < 0.3 { 2 } else { 3 + (self.rand() * 4.0) as usize };
        let mut dir = if self.rand() < 0.5 { vec2(1.0, 0.0) } else { vec2(0.0, 1.0) };
        let mut local = vec![Vec2::ZERO];
        for _ in 1..n {
            if local.len() > 1 && self.rand() < 0.4 {
                let sign = if self.rand() < 0.5 { 1.0 } else { -1.0 };
                dir = vec2(dir.y, dir.x) * sign;
            }
            let last = *local.last().unwrap_or(&Vec2::ZERO);
            local.push(last + dir * s);
        }
        let centroid = local.iter().fold(Vec2::ZERO, |a, v| a + *v) / local.len() as f32;
        let extent = local.iter().map(|v| (*v - centroid).length()).fold(0.0, f32::max);

        // Most pieces fall nearly level, some tumble at a steep angle
        let angle = if self.rand() < 0.55 {
            self.range(-0.12, 0.12)
        } else {
            self.range(-0.9, 0.9)
        };
        let (sin, cos) = angle.sin_cos();
        let cols = (rect.width() / s).ceil().max(1.0);
        let x = rect.left() + (self.rand() * cols).floor() * s;
        let y = if anywhere {
            self.range(rect.top(), rect.bottom())
        } else {
            rect.top() - extent - self.range(20.0, 220.0)
        };
        let anchor = pos2(x, y);
        let pts: Vec<Pos2> = local
            .iter()
            .map(|v| {
                let v = *v - centroid;
                anchor + vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
            })
            .collect();
        let v0 = vec2(self.range(-12.0, 12.0), self.range(10.0, 50.0));
        let bend = (0..n.saturating_sub(2)).map(|i| (local[i + 2] - local[i]).length()).collect();
        Thread {
            vel: vec![v0; n],
            rest: vec![s; n - 1],
            bend,
            pts,
            z: self.range(0.35, 1.0),
            phase: self.range(0.0, std::f32::consts::TAU),
            grab: None,
            cool: 0.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn threads_scene(&mut self, painter: &Painter, rect: Rect, color: Color32, fx: &Effects, dt: f32, now: f64, click: Option<Pos2>) {
        let s = fx.grid_size;
        let area = rect.width() * rect.height();
        let target = ((area / 700_000.0) * 46.0 * fx.backdrop_density).clamp(6.0, 320.0) as usize;
        let fill_screen = self.threads.is_empty();
        while self.threads.len() < target {
            let th = self.spawn_thread(rect, s, fill_screen);
            self.threads.push(th);
        }
        self.threads.truncate(target);

        self.broken_lattice(painter, rect, color, fx, now);

        let interact = fx.backdrop_interact;
        let stick = fx.threads_stick && interact > 0.0;
        let mouse = self.smooth;
        let raw = self.last_mouse;
        let mvel = self.mouse_vel;
        let reach = 70.0 + 150.0 * interact;
        let catch_r = 8.0 + 18.0 * interact;
        let max_held = (2.0 + 5.0 * interact) as usize;
        // A quick flick of the pointer shakes everything loose
        let flick = mvel.length() > 2600.0;
        let gravity = 140.0 * fx.backdrop_speed;
        let t = now as f32;
        let mut held = self.threads.iter().filter(|th| th.grab.is_some()).count();
        let mut respawn = Vec::new();

        if dt > 0.0 {
            let drag = (-1.4 * dt).exp();
            let seed = &mut self.seed;
            for (ti, th) in self.threads.iter_mut().enumerate() {
                th.cool = (th.cool - dt).max(0.0);
                if let Some(g) = &mut th.grab {
                    g.left -= dt;
                    g.offset *= (-2.5 * dt).exp();
                    if g.left <= 0.0 || raw.is_none() || !stick || flick || click.is_some() {
                        th.grab = None;
                        th.cool = 1.4;
                        held = held.saturating_sub(1);
                    }
                }

                let before = th.pts.clone();
                let fall = gravity * (0.45 + 0.55 * th.z);
                let sway = (t * 0.7 + th.phase).sin() * 18.0 * fx.backdrop_speed.min(1.5);
                // A caught thread just hangs from the pointer; pulling it in too would ball it up
                let hanging = th.grab.is_some();
                for (p, v) in th.pts.iter_mut().zip(th.vel.iter_mut()) {
                    let mut f = vec2(sway, fall);
                    if let Some(m) = mouse
                        && interact > 0.0
                        && !hanging
                    {
                        let d = m - *p;
                        let dist = d.length().max(1.0);
                        if dist < reach {
                            let k = 1.0 - dist / reach;
                            if stick {
                                // Mostly sideways, so threads drift towards the pointer but keep
                                // falling; only those that actually touch it get caught
                                let pull = d / dist * k * 320.0 * interact;
                                f += vec2(pull.x, pull.y * 0.25);
                            } else {
                                f -= d / dist * k * k * 2600.0 * interact;
                                f += mvel * k * 1.4 * interact;
                            }
                        }
                    }
                    if let Some(c) = click {
                        let d = *p - c;
                        let dist = d.length().max(1.0);
                        if dist < 240.0 {
                            *v += d / dist * (1.0 - dist / 240.0) * 520.0 * interact.max(0.3);
                        }
                    }
                    *v = (*v + f * dt) * drag;
                    *p += *v * dt;
                }

                // Catch: the nearest node within reach hooks onto the pointer
                if stick
                    && th.grab.is_none()
                    && th.cool <= 0.0
                    && held < max_held
                    && click.is_none()
                    && !flick
                    && let Some(m) = raw
                {
                    let nearest = th
                        .pts
                        .iter()
                        .enumerate()
                        .map(|(i, p)| (i, (*p - m).length()))
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    if let Some((node, dist)) = nearest
                        && dist < catch_r
                    {
                        let left = 1.8 + next_rand(seed) * 3.5;
                        th.grab = Some(Grab {
                            node,
                            offset: th.pts[node] - m,
                            left,
                        });
                        held += 1;
                    }
                }
                let pinned = match (&th.grab, raw) {
                    (Some(g), Some(m)) => {
                        th.pts[g.node] = m + g.offset;
                        Some(g.node)
                    }
                    _ => None,
                };

                let n = th.pts.len();
                // A hanging thread goes limp so it swings down instead of balancing upright
                let stiff = if pinned.is_some() { 0.02 } else { 0.12 };
                for _ in 0..5 {
                    for i in 0..n - 1 {
                        constrain(&mut th.pts, i, i + 1, th.rest[i], 1.0, pinned);
                    }
                    for i in 0..n.saturating_sub(2) {
                        constrain(&mut th.pts, i, i + 2, th.bend[i], stiff, pinned);
                    }
                }
                // Velocities follow what the constraints did, so a released thread keeps its swing
                for ((vel, p), b) in th.vel.iter_mut().zip(&th.pts).zip(&before).take(n) {
                    let v = (*p - *b) / dt;
                    *vel = if v.length() > 2500.0 { v.normalized() * 2500.0 } else { v };
                }

                let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
                for p in &th.pts {
                    min_x = min_x.min(p.x);
                    max_x = max_x.max(p.x);
                    min_y = min_y.min(p.y);
                    max_y = max_y.max(p.y);
                }
                let gone = min_y > rect.bottom() + 10.0
                    || max_x < rect.left() - 150.0
                    || min_x > rect.right() + 150.0
                    || max_y < rect.top() - 700.0;
                if gone && th.grab.is_none() {
                    respawn.push(ti);
                }
            }
        }
        for i in respawn {
            self.threads[i] = self.spawn_thread(rect, s, false);
        }

        let alpha = fx.backdrop_opacity;
        let mut mesh = Mesh::default();
        for th in &self.threads {
            let lit = if th.grab.is_some() { 1.0 } else { 0.0 };
            let a = (alpha * (0.3 + 0.7 * th.z) + lit * 0.25).min(1.0);
            let c = Palette::alpha(color, a);
            let w = 0.7 + 0.9 * th.z + lit * 0.5;
            for seg in th.pts.windows(2) {
                quad(&mut mesh, seg[0], seg[1], w, c, c);
            }
        }
        painter.add(mesh);
        for th in &self.threads {
            let a = (alpha * (0.3 + 0.7 * th.z)).min(1.0);
            let n = th.pts.len();
            // Knots mark where strands join; loose ends get a smaller bead
            for (i, p) in th.pts.iter().enumerate() {
                let joint = i > 0 && i + 1 < n;
                let r = if joint { 1.0 + 1.1 * th.z } else { 0.6 + 0.6 * th.z };
                painter.circle_filled(*p, r, Palette::alpha(color, a));
            }
            if let Some(g) = &th.grab {
                let p = th.pts[g.node];
                painter.circle_filled(p, 7.0, Palette::alpha(color, 0.12));
                painter.circle_filled(p, 2.4, Palette::alpha(color, (a + 0.3).min(1.0)));
            }
        }
    }

    // The lattice the threads broke out of: faint, with gaps and cracked edges, lit near the pointer
    fn broken_lattice(&self, painter: &Painter, rect: Rect, color: Color32, fx: &Effects, now: f64) {
        let s = fx.grid_size;
        let cols = (rect.width() / s).ceil() as u32 + 1;
        let rows = (rect.height() / s).ceil() as u32 + 1;
        if cols * rows > 40_000 {
            return;
        }
        let base = fx.backdrop_opacity * 0.1;
        let reach = (160.0 + 120.0 * fx.backdrop_interact).max(1.0);
        let mouse = self.smooth;
        let ripples: Vec<(Pos2, f32)> = self.ripples.iter().map(|(p, t0)| (*p, (now - t0) as f32)).collect();
        let light = |p: Pos2| {
            let mut l = 0.0;
            if let Some(m) = mouse {
                l += (-((p - m).length() / reach).powi(2)).exp();
            }
            for (c, age) in &ripples {
                let band = (-(((p - *c).length() - age * 460.0) / 38.0).powi(2)).exp();
                l += band * (1.0 - age / RIPPLE_LIFE as f32) * 0.8;
            }
            l.min(1.2)
        };
        let col = |l: f32| Palette::alpha(color, (base + l * 0.3 * fx.backdrop_opacity.sqrt()).min(1.0));
        let mut mesh = Mesh::default();
        for j in 0..=rows {
            for i in 0..=cols {
                let p = pos2(rect.left() + i as f32 * s, rect.top() + j as f32 * s);
                for (dir, salt) in [(vec2(s, 0.0), 1u32), (vec2(0.0, s), 2)] {
                    let h = hash01(i, j, salt);
                    if h < 0.42 {
                        continue;
                    }
                    // Some segments are cracked short at one or both ends
                    let g1 = if h > 0.8 { hash01(i, j, salt + 7) * 0.35 } else { 0.0 };
                    let g2 = if h > 0.9 { hash01(i, j, salt + 13) * 0.35 } else { 0.0 };
                    let a = p + dir * g1;
                    let b = p + dir * (1.0 - g2);
                    quad(&mut mesh, a, b, 1.0, col(light(a)), col(light(b)));
                }
            }
        }
        painter.add(mesh);
    }

    // Replaces the system pointer with a drawn one. Resize and other special cursors stay native.
    pub fn paint_cursor(&mut self, ctx: &egui::Context, fx: &Effects, pal: &Palette) {
        if fx.cursor == CursorStyle::System {
            self.trail = None;
            return;
        }
        let (pos, dt, down) = ctx.input(|i| (i.pointer.hover_pos(), i.stable_dt.clamp(0.0, 0.05), i.pointer.primary_down()));
        let Some(pos) = pos else {
            self.trail = None;
            return;
        };
        let icon = ctx.output(|o| o.cursor_icon);
        let kind = match icon {
            CursorIcon::Default | CursorIcon::Grab | CursorIcon::Grabbing | CursorIcon::Move | CursorIcon::AllScroll => 0,
            CursorIcon::PointingHand => 1,
            CursorIcon::Text | CursorIcon::VerticalText => 2,
            _ => return,
        };
        ctx.set_cursor_icon(CursorIcon::None);

        let trail = if fx.cursor_trail {
            approach(self.trail.unwrap_or(pos), pos, 22.0, dt.max(0.001))
        } else {
            pos
        };
        self.trail = Some(trail);
        if (trail - pos).length() > 0.3 {
            ctx.request_repaint();
        }

        let color = fx.cursor_color.map_or(pal.accent, rgb);
        let s = fx.cursor_size;
        let hand = ctx.animate_bool_with_time(Id::unique("fx-cursor-hand"), kind == 1, 0.14);
        let press = ctx.animate_bool_with_time(Id::unique("fx-cursor-press"), down, 0.08);
        let p = ctx.layer_painter(LayerId::new(Order::Debug, Id::unique("fx-cursor")));
        let halo = if pal.dark {
            Color32::from_black_alpha(150)
        } else {
            Color32::from_white_alpha(190)
        };

        if kind == 2 {
            // Text: an I-beam in the text color so it stays readable over inputs
            let h = 9.0 * s;
            let w = 3.5 * s;
            for (stroke, c) in [(3.2, halo), (1.4, pal.text)] {
                let st = Stroke::new(stroke, c);
                p.line_segment([pos + vec2(0.0, -h), pos + vec2(0.0, h)], st);
                p.line_segment([pos + vec2(-w, -h), pos + vec2(w, -h)], st);
                p.line_segment([pos + vec2(-w, h), pos + vec2(w, h)], st);
            }
            return;
        }

        let squeeze = 1.0 - 0.25 * press;
        match fx.cursor {
            CursorStyle::System => {}
            CursorStyle::Dot => {
                let r = (4.0 + 3.0 * hand) * s * squeeze;
                p.circle_filled(pos, r + 1.5, halo);
                p.circle_filled(pos, r, color);
            }
            CursorStyle::Ring | CursorStyle::RingDot => {
                let r = (11.0 + 6.0 * hand) * s * squeeze;
                if hand > 0.01 {
                    p.circle_filled(trail, r, Palette::alpha(color, 0.18 * hand));
                }
                p.circle_stroke(trail, r, Stroke::new(3.5, Palette::alpha(halo, 0.5)));
                p.circle_stroke(trail, r, Stroke::new(1.6, color));
                let dot = if fx.cursor == CursorStyle::RingDot { 3.2 * s } else { 1.6 * s };
                p.circle_filled(pos, dot + 1.2, halo);
                p.circle_filled(pos, dot, color);
            }
            CursorStyle::Crosshair => {
                let gap = (4.0 + 4.0 * hand) * s * squeeze;
                let len = 7.0 * s;
                for dir in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                    let a = pos + dir * gap;
                    let b = pos + dir * (gap + len);
                    p.line_segment([a, b], Stroke::new(3.6, halo));
                    p.line_segment([a, b], Stroke::new(1.6, color));
                }
                p.circle_filled(pos, 1.6 * s + 1.0, halo);
                p.circle_filled(pos, 1.6 * s, color);
            }
        }
    }
}
