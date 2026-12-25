use eframe::egui;
use std::time::Instant;
use wf_render_wgpu::{visible_chunks, RenderBackend};
use wf_vice::{
    district_at, district_props, ground_height_at, resolve_horizontal_collisions, CityBlockBox,
    District, NeonAccent, PalmTree, ViceInput, ViceWorld,
};

struct ViceGuiApp {
    world: ViceWorld,
    backend: RenderBackend,
    last_frame: Instant,
    cam_yaw: f32,
    cam_pitch: f32,
    cam_dist: f32,
    free_orbit: bool,
}

#[derive(Clone, Copy)]
struct Vec3(f32, f32, f32);

impl Vec3 {
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
    fn dot(self, o: Self) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    fn cross(self, o: Self) -> Self {
        Self(
            self.1 * o.2 - self.2 * o.1,
            self.2 * o.0 - self.0 * o.2,
            self.0 * o.1 - self.1 * o.0,
        )
    }
    fn norm(self) -> Self {
        let l = (self.0 * self.0 + self.1 * self.1 + self.2 * self.2).sqrt().max(1e-5);
        Self(self.0 / l, self.1 / l, self.2 / l)
    }
}

struct CameraBasis {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
}

impl CameraBasis {
    fn from_target(target: Vec3, yaw: f32, pitch: f32, dist: f32) -> Self {
        let cp = pitch.cos();
        let dir = Vec3(yaw.sin() * cp, pitch.sin(), yaw.cos() * cp).norm();
        let eye = Vec3(
            target.0 - dir.0 * dist,
            target.1 - dir.1 * dist,
            target.2 - dir.2 * dist,
        );
        let forward = target.sub(eye).norm();
        let right = forward.cross(Vec3(0.0, 1.0, 0.0)).norm();
        let up = right.cross(forward).norm();
        Self { eye, right, up, forward }
    }

    fn project(&self, p: Vec3, rect: egui::Rect, fov_y: f32) -> Option<(egui::Pos2, f32)> {
        let rel = p.sub(self.eye);
        let z = rel.dot(self.forward);
        if z <= 0.45 {
            return None;
        }
        let x = rel.dot(self.right);
        let y = rel.dot(self.up);
        let half_h = rect.height() * 0.5;
        let scale = half_h / (fov_y * 0.5).tan();
        Some((
            egui::pos2(rect.center().x + (x / z) * scale, rect.center().y - (y / z) * scale),
            z,
        ))
    }
}

fn draw_box_3d(
    painter: &egui::Painter,
    min_x: f32,
    max_x: f32,
    base_y: f32,
    top_y: f32,
    min_z: f32,
    max_z: f32,
    color: [u8; 3],
    cam: &CameraBasis,
    rect: egui::Rect,
    fov_y: f32,
    stroke_alpha: u8,
) {
    let corners = [
        Vec3(min_x, base_y, min_z),
        Vec3(max_x, base_y, min_z),
        Vec3(max_x, base_y, max_z),
        Vec3(min_x, base_y, max_z),
        Vec3(min_x, top_y, min_z),
        Vec3(max_x, top_y, min_z),
        Vec3(max_x, top_y, max_z),
        Vec3(min_x, top_y, max_z),
    ];

    let mut proj = [None; 8];
    for (i, c) in corners.iter().enumerate() {
        proj[i] = cam.project(*c, rect, fov_y);
    }

    let faces: [([usize; 4], f32); 5] = [
        ([4, 5, 6, 7], 1.05),
        ([0, 1, 5, 4], 0.90),
        ([2, 3, 7, 6], 0.80),
        ([0, 3, 7, 4], 0.72),
        ([1, 2, 6, 5], 0.68),
    ];

    let mut faces_sorted: Vec<(f32, [egui::Pos2; 4], egui::Color32)> = Vec::new();
    for (idxs, shade) in faces {
        if let (Some(p0), Some(p1), Some(p2), Some(p3)) =
            (proj[idxs[0]], proj[idxs[1]], proj[idxs[2]], proj[idxs[3]])
        {
            let avg_z = (p0.1 + p1.1 + p2.1 + p3.1) * 0.25;
            let col = egui::Color32::from_rgb(
                (color[0] as f32 * shade).clamp(0.0, 255.0) as u8,
                (color[1] as f32 * shade).clamp(0.0, 255.0) as u8,
                (color[2] as f32 * shade).clamp(0.0, 255.0) as u8,
            );
            faces_sorted.push((avg_z, [p0.0, p1.0, p2.0, p3.0], col));
        }
    }
    faces_sorted.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    for (_, pts, col) in faces_sorted {
        painter.add(egui::Shape::convex_polygon(
            pts.to_vec(),
            col,
            egui::Stroke::new(
                0.65_f32,
                egui::Color32::from_rgba_unmultiplied(20, 14, 34, stroke_alpha),
            ),
        ));
    }
}

fn draw_building_with_windows(
    painter: &egui::Painter,
    b: &CityBlockBox,
    cam: &CameraBasis,
    rect: egui::Rect,
    fov_y: f32,
) {
    let base_y = ground_height_at((b.min_x + b.max_x) * 0.5, (b.min_z + b.max_z) * 0.5);
    let top_y = base_y + b.height;
    draw_box_3d(
        painter,
        b.min_x,
        b.max_x,
        base_y,
        top_y,
        b.min_z,
        b.max_z,
        b.color,
        cam,
        rect,
        fov_y,
        90,
    );

    // Lit Art Deco window bands along the street-facing side
    let floors = ((b.height - 2.0) / 3.2).floor().max(1.0) as i32;
    let cols = 3;
    let span_x = (b.max_x - b.min_x) * 0.76;
    let start_x = b.min_x + (b.max_x - b.min_x - span_x) * 0.5;
    let z_front = b.max_z + 0.06;

    for f in 0..floors {
        let wy = base_y + 2.2 + f as f32 * 3.1;
        for c in 0..cols {
            let wx = start_x + (c as f32 + 0.5) * (span_x / cols as f32);
            if let Some((pt, depth)) = cam.project(Vec3(wx, wy, z_front), rect, fov_y) {
                if depth < 140.0 {
                    let w = (26.0 / depth).clamp(2.0, 9.0);
                    let h = (32.0 / depth).clamp(2.5, 11.0);
                    let lit = ((f * 7 + c * 13) % 4) != 0;
                    let col = if lit {
                        egui::Color32::from_rgb(255, 232, 166)
                    } else {
                        egui::Color32::from_rgb(38, 46, 74)
                    };
                    painter.rect_filled(
                        egui::Rect::from_center_size(pt, egui::vec2(w, h)),
                        1.0,
                        col,
                    );
                }
            }
        }
    }
}

fn draw_palm(painter: &egui::Painter, p: &PalmTree, cam: &CameraBasis, rect: egui::Rect, fov_y: f32) {
    let base_y = ground_height_at(p.x, p.z);
    draw_box_3d(
        painter,
        p.x - 0.25,
        p.x + 0.25,
        base_y,
        base_y + p.height,
        p.z - 0.25,
        p.z + 0.25,
        [136, 98, 66],
        cam,
        rect,
        fov_y,
        60,
    );
    let crown_y = base_y + p.height + 0.2;
    if let Some((center, depth)) = cam.project(Vec3(p.x, crown_y, p.z), rect, fov_y) {
        let r = (95.0 / depth).clamp(4.0, 28.0);
        for i in 0..5 {
            let ang = i as f32 * std::f32::consts::TAU / 5.0;
            let tip = egui::pos2(center.x + ang.cos() * r * 1.5, center.y + ang.sin() * r * 0.75);
            painter.line_segment(
                [center, tip],
                egui::Stroke::new((r * 0.28).clamp(1.5, 6.0), egui::Color32::from_rgb(42, 204, 132)),
            );
        }
    }
}

fn draw_vice_character(
    painter: &egui::Painter,
    pos: [f32; 3],
    yaw: f32,
    stride: f32,
    cam: &CameraBasis,
    rect: egui::Rect,
    fov_y: f32,
) {
    let sy = yaw.sin();
    let cy = yaw.cos();
    let leg_swing = stride.sin() * 0.35;

    // Left & right trousers
    for (side, phase) in [(-0.22_f32, leg_swing), (0.22_f32, -leg_swing)] {
        let lx = pos[0] + cy * side + sy * phase;
        let lz = pos[2] - sy * side + cy * phase;
        draw_box_3d(
            painter,
            lx - 0.16,
            lx + 0.16,
            pos[1],
            pos[1] + 0.88,
            lz - 0.16,
            lz + 0.16,
            [236, 240, 248],
            cam,
            rect,
            fov_y,
            120,
        );
    }

    // Pastel Vice shirt torso
    draw_box_3d(
        painter,
        pos[0] - 0.42,
        pos[0] + 0.42,
        pos[1] + 0.86,
        pos[1] + 1.66,
        pos[2] - 0.28,
        pos[2] + 0.28,
        [255, 102, 178],
        cam,
        rect,
        fov_y,
        130,
    );

    // Head + hair/visor accent
    draw_box_3d(
        painter,
        pos[0] - 0.27,
        pos[0] + 0.27,
        pos[1] + 1.70,
        pos[1] + 2.24,
        pos[2] - 0.27,
        pos[2] + 0.27,
        [245, 206, 176],
        cam,
        rect,
        fov_y,
        120,
    );
    let visor = Vec3(pos[0] + sy * 0.28, pos[1] + 2.02, pos[2] + cy * 0.28);
    if let Some((vp, d)) = cam.project(visor, rect, fov_y) {
        painter.circle_filled(vp, (36.0 / d).clamp(2.0, 7.0), egui::Color32::from_rgb(80, 245, 255));
    }
}

impl eframe::App for ViceGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;

        let (forward, right, key_yaw, drag_delta, scroll_y, sprint, jump, reset, toggle_mode) =
            ctx.input(|i| {
                let mut f = 0.0_f32;
                let mut r = 0.0_f32;
                if i.key_down(egui::Key::W) || i.key_down(egui::Key::ArrowUp) {
                    f += 1.0;
                }
                if i.key_down(egui::Key::S) || i.key_down(egui::Key::ArrowDown) {
                    f -= 1.0;
                }
                if i.key_down(egui::Key::D) || i.key_down(egui::Key::ArrowRight) {
                    r += 1.0;
                }
                if i.key_down(egui::Key::A) || i.key_down(egui::Key::ArrowLeft) {
                    r -= 1.0;
                }
                let mut yaw = 0.0_f32;
                if i.key_down(egui::Key::Q) {
                    yaw -= 1.9 * dt;
                }
                if i.key_down(egui::Key::E) {
                    yaw += 1.9 * dt;
                }
                let dragging = i.pointer.button_down(egui::PointerButton::Primary)
                    || i.pointer.button_down(egui::PointerButton::Secondary)
                    || i.pointer.button_down(egui::PointerButton::Middle);
                let delta = if dragging { i.pointer.delta() } else { egui::Vec2::ZERO };
                let scroll = i.smooth_scroll_delta.y + i.raw_scroll_delta.y;
                (
                    f,
                    r,
                    yaw,
                    delta,
                    scroll,
                    i.modifiers.shift,
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::R),
                    i.key_pressed(egui::Key::V),
                )
            });

        if toggle_mode {
            self.free_orbit = !self.free_orbit;
        }
        if reset {
            self.world = ViceWorld::default();
            self.cam_yaw = 0.0;
            self.cam_pitch = 0.28;
            self.cam_dist = 13.5;
        }

        if drag_delta.length_sq() > 0.001 {
            self.cam_yaw += drag_delta.x * 0.0065;
            self.cam_pitch = (self.cam_pitch + drag_delta.y * 0.0055).clamp(-0.25, 1.15);
        }
        if scroll_y.abs() > 0.01 {
            self.cam_dist = (self.cam_dist - scroll_y * 0.015).clamp(5.0, 34.0);
        }

        let prev_player_yaw = self.world.player.yaw;
        let desired_yaw = if forward.abs() > 0.05 || right.abs() > 0.05 {
            self.cam_yaw + right.atan2(forward.max(-0.999))
        } else {
            prev_player_yaw
        };
        let yaw_sync = if self.free_orbit {
            key_yaw
        } else {
            key_yaw
        };
        self.world.player.yaw = desired_yaw;
        self.world.step(
            ViceInput {
                forward: if forward.abs() > 0.05 || right.abs() > 0.05 { 1.0 } else { 0.0 },
                right: 0.0,
                yaw_delta: yaw_sync,
                sprint,
                jump,
            },
            dt,
        );
        self.world.player.yaw = desired_yaw;
        if !self.free_orbit && drag_delta.length_sq() <= 0.001 {
            self.cam_yaw = self.world.player.yaw;
        }

        let coords = visible_chunks(self.world.player.pos, self.world.chunk_cfg);
        let mut blocks: Vec<CityBlockBox> = Vec::new();
        let mut neons: Vec<NeonAccent> = Vec::new();
        let mut palms: Vec<PalmTree> = Vec::new();
        for c in coords.iter().take(64) {
            let (b, n, p) = district_props(*c);
            blocks.extend(b);
            neons.extend(n);
            palms.extend(p);
        }
        resolve_horizontal_collisions(&mut self.world.player.pos, 0.65, &blocks);

        egui::TopBottomPanel::top("vice_hud").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let d = district_at(self.world.player.pos[0], self.world.player.pos[2]);
                ui.label(format!(
                    "Vice Forge 3P | {:?} | Pos: ({:.1}, {:.1}, {:.1}) | Stamina: {:.0}% | Clock: {:.1}h | Cam: {} | {}",
                    d,
                    self.world.player.pos[0],
                    self.world.player.pos[1],
                    self.world.player.pos[2],
                    self.world.player.stamina,
                    self.world.time_of_day,
                    if self.free_orbit { "FreeOrbit" } else { "Follow" }, self.backend.label(),
                ));
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.max_rect();
            let painter = ui.painter();

            // 80s Miami sunset gradient bands
            let horizon_y = rect.top() + rect.height() * 0.42;
            painter.rect_filled(
                egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), horizon_y - 70.0)),
                0.0,
                egui::Color32::from_rgb(24, 12, 54),
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left(), horizon_y - 70.0),
                    egui::pos2(rect.right(), horizon_y - 20.0),
                ),
                0.0,
                egui::Color32::from_rgb(176, 56, 148),
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left(), horizon_y - 20.0),
                    egui::pos2(rect.right(), horizon_y + 16.0),
                ),
                0.0,
                egui::Color32::from_rgb(255, 148, 92),
            );
            painter.rect_filled(
                egui::Rect::from_min_max(egui::pos2(rect.left(), horizon_y), rect.max),
                0.0,
                egui::Color32::from_rgb(22, 34, 58),
            );

            // Retro sun disc on the horizon
            painter.circle_filled(
                egui::pos2(rect.center().x, horizon_y - 12.0),
                62.0,
                egui::Color32::from_rgb(255, 198, 92),
            );

            let p = self.world.player.pos;
            let target = Vec3(p[0], p[1] + 2.2, p[2]);
            let cam = CameraBasis::from_target(target, self.cam_yaw, self.cam_pitch, self.cam_dist);
            let fov_y = 1.08_f32;

            // Ground district tiles
            let gx0 = ((p[0] - 96.0) / 16.0).floor() as i32;
            let gx1 = ((p[0] + 96.0) / 16.0).ceil() as i32;
            let gz0 = ((p[2] - 48.0) / 16.0).floor() as i32;
            let gz1 = ((p[2] + 128.0) / 16.0).ceil() as i32;
            for gz in gz0..=gz1 {
                for gx in gx0..=gx1 {
                    let x0 = gx as f32 * 16.0;
                    let x1 = x0 + 16.0;
                    let z0 = gz as f32 * 16.0;
                    let z1 = z0 + 16.0;
                    let y = ground_height_at(x0 + 8.0, z0 + 8.0);
                    let col = match district_at(x0 + 8.0, z0 + 8.0) {
                        District::BayWater => egui::Color32::from_rgb(16, 138, 178),
                        District::Beach => egui::Color32::from_rgb(242, 222, 166),
                        District::OceanDrive => egui::Color32::from_rgb(76, 78, 98),
                        District::Causeway => egui::Color32::from_rgb(96, 98, 114),
                        District::DowntownGrid => egui::Color32::from_rgb(48, 50, 68),
                    };
                    if let (Some((a, _)), Some((b, _)), Some((c, _)), Some((d, _))) = (
                        cam.project(Vec3(x0, y, z0), rect, fov_y),
                        cam.project(Vec3(x1, y, z0), rect, fov_y),
                        cam.project(Vec3(x1, y, z1), rect, fov_y),
                        cam.project(Vec3(x0, y, z1), rect, fov_y),
                    ) {
                        painter.add(egui::Shape::convex_polygon(
                            vec![a, b, c, d],
                            col,
                            egui::Stroke::new(0.5_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
                        ));
                    }
                }
            }

            // Buildings sorted back-to-front
            blocks.sort_by(|a, b| {
                let da = ((a.min_x + a.max_x) * 0.5 - cam.eye.0).powi(2)
                    + ((a.min_z + a.max_z) * 0.5 - cam.eye.2).powi(2);
                let db = ((b.min_x + b.max_x) * 0.5 - cam.eye.0).powi(2)
                    + ((b.min_z + b.max_z) * 0.5 - cam.eye.2).powi(2);
                db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
            });
            for b in &blocks {
                draw_building_with_windows(painter, b, &cam, rect, fov_y);
            }

            // Neon trim strips
            for n in &neons {
                draw_box_3d(
                    painter,
                    n.min_x,
                    n.max_x,
                    n.y - 0.35,
                    n.y + 0.25,
                    n.min_z,
                    n.max_z,
                    n.color,
                    &cam,
                    rect,
                    fov_y,
                    40,
                );
            }

            // Palm trees
            for palm in &palms {
                draw_palm(painter, palm, &cam, rect, fov_y);
            }

            // Articulated third-person player
            let moving = forward.abs() > 0.05 || right.abs() > 0.05;
            let stride = if moving {
                now.elapsed().as_secs_f32() * if self.world.player.sprinting { 15.0 } else { 8.5 }
            } else {
                0.0
            };
            draw_vice_character(painter, p, self.world.player.yaw, stride, &cam, rect, fov_y);

            // Corner radar minimap
            let radar = egui::Rect::from_min_size(
                egui::pos2(rect.right() - 180.0, rect.top() + 16.0),
                egui::vec2(164.0, 164.0),
            );
            painter.rect_filled(radar, 6.0, egui::Color32::from_rgb(12, 18, 32));
            painter.rect_stroke(
                radar,
                6.0,
                egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 105, 180)),
                egui::StrokeKind::Inside,
            );
            let scale = 0.65_f32;
            let center = radar.center();
            for b in &blocks {
                let b_rect = egui::Rect::from_min_max(
                    egui::pos2(
                        center.x + (b.min_x - p[0]) * scale,
                        center.y + (b.min_z - p[2]) * scale,
                    ),
                    egui::pos2(
                        center.x + (b.max_x - p[0]) * scale,
                        center.y + (b.max_z - p[2]) * scale,
                    ),
                )
                .intersect(radar);
                if b_rect.is_positive() {
                    painter.rect_filled(
                        b_rect,
                        0.0,
                        egui::Color32::from_rgb(b.color[0], b.color[1], b.color[2]),
                    );
                }
            }
            painter.circle_filled(center, 4.5, egui::Color32::from_rgb(80, 245, 255));

            painter.text(
                egui::pos2(rect.left() + 20.0, rect.bottom() - 28.0),
                egui::Align2::LEFT_BOTTOM,
                "Drag Mouse: Orbit/Pitch   Wheel: Zoom   WASD: Move   Shift: Sprint   Space: Jump   V: Cam Mode   R: Reset",
                egui::FontId::proportional(15.0),
                egui::Color32::from_rgb(255, 220, 240),
            );
        });

        ctx.request_repaint();
    }
}

fn main() -> eframe::Result<()> {
    let backend = RenderBackend::from_env_or_args(std::env::args());
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 740.0]),
        ..Default::default()
    };
    eframe::run_native(
        "WorldForge — Vice City 3P",
        native_options,
        Box::new(move |_| {
            Ok(Box::new(ViceGuiApp {
                world: ViceWorld::default(),
                backend,
                last_frame: Instant::now(),
                cam_yaw: 0.0,
                cam_pitch: 0.28,
                cam_dist: 13.5,
                free_orbit: true,
            }))
        }),
    )
}
