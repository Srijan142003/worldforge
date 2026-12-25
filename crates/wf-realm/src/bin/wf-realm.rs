use eframe::egui;
use std::time::Instant;
use wf_render_wgpu::RenderBackend;
use wf_realm::{
    biome_at, collect_props_near, resolve_prop_collisions, terrain_color, terrain_height,
    water_surface_height, PropBox, RealmInput, RealmWorld, SEA_LEVEL,
};

struct RealmApp {
    world: RealmWorld,
    backend: RenderBackend,
    last_frame: Instant,
    cam_yaw: f32,
    cam_pitch: f32,
    cam_dist: f32,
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

struct Camera {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
}

impl Camera {
    fn orbit(target: Vec3, yaw: f32, pitch: f32, dist: f32) -> Self {
        let cp = pitch.cos();
        let dir = Vec3(yaw.sin() * cp, pitch.sin(), yaw.cos() * cp).norm();
        let eye = Vec3(target.0 - dir.0 * dist, target.1 - dir.1 * dist, target.2 - dir.2 * dist);
        let forward = target.sub(eye).norm();
        let right = forward.cross(Vec3(0.0, 1.0, 0.0)).norm();
        let up = right.cross(forward).norm();
        Self { eye, right, up, forward }
    }

    fn to_cam_space(&self, p: Vec3) -> Vec3 {
        let rel = p.sub(self.eye);
        Vec3(rel.dot(self.right), rel.dot(self.up), rel.dot(self.forward))
    }

    fn project_cam(&self, c: Vec3, rect: egui::Rect, fov_y: f32) -> egui::Pos2 {
        let half_h = rect.height() * 0.5;
        let scale = half_h / (fov_y * 0.5).tan();
        egui::pos2(
            rect.center().x + (c.0 / c.2.max(0.35)) * scale,
            rect.center().y - (c.1 / c.2.max(0.35)) * scale,
        )
    }
}

// Sutherland-Hodgman near-plane clipping eliminates corner-cull pop-out and GPU-like edge tearing.
fn clip_poly_near(poly: &[Vec3], near_z: f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let a_in = a.2 >= near_z;
        let b_in = b.2 >= near_z;
        match (a_in, b_in) {
            (true, true) => out.push(b),
            (true, false) => {
                let t = (near_z - a.2) / (b.2 - a.2).min(-1e-5);
                out.push(Vec3(
                    a.0 + (b.0 - a.0) * t,
                    a.1 + (b.1 - a.1) * t,
                    near_z,
                ));
            }
            (false, true) => {
                let t = (near_z - a.2) / (b.2 - a.2).max(1e-5);
                out.push(Vec3(
                    a.0 + (b.0 - a.0) * t,
                    a.1 + (b.1 - a.1) * t,
                    near_z,
                ));
                out.push(b);
            }
            (false, false) => {}
        }
    }
    out
}

fn fog_mix(rgb: [u8; 3], depth: f32, fog_color: [u8; 3]) -> egui::Color32 {
    let t = ((depth - 45.0) / 155.0).clamp(0.0, 0.85);
    let mix = |a: u8, b: u8| (a as f32 * (1.0 - t) + b as f32 * t) as u8;
    egui::Color32::from_rgb(mix(rgb[0], fog_color[0]), mix(rgb[1], fog_color[1]), mix(rgb[2], fog_color[2]))
}

fn draw_clipped_quad(
    painter: &egui::Painter,
    world_pts: [Vec3; 4],
    rgb: [u8; 3],
    shade: f32,
    fog_color: [u8; 3],
    cam: &Camera,
    rect: egui::Rect,
    fov_y: f32,
    stroke: bool,
) {
    let cam_pts = [
        cam.to_cam_space(world_pts[0]),
        cam.to_cam_space(world_pts[1]),
        cam.to_cam_space(world_pts[2]),
        cam.to_cam_space(world_pts[3]),
    ];

    // Backface cull in camera space
    let e1 = cam_pts[1].sub(cam_pts[0]);
    let e2 = cam_pts[2].sub(cam_pts[0]);
    let n = e1.cross(e2);
    if n.dot(cam_pts[0]) >= 0.0 {
        return;
    }

    let clipped = clip_poly_near(&cam_pts, 0.55);
    if clipped.len() < 3 {
        return;
    }

    let avg_z = clipped.iter().map(|p| p.2).sum::<f32>() / clipped.len() as f32;
    let shaded = [
        (rgb[0] as f32 * shade).clamp(0.0, 255.0) as u8,
        (rgb[1] as f32 * shade).clamp(0.0, 255.0) as u8,
        (rgb[2] as f32 * shade).clamp(0.0, 255.0) as u8,
    ];
    let col = fog_mix(shaded, avg_z, fog_color);
    let screen_pts: Vec<egui::Pos2> = clipped.iter().map(|p| cam.project_cam(*p, rect, fov_y)).collect();
    let st = if stroke {
        egui::Stroke::new(0.5_f32, egui::Color32::from_rgba_unmultiplied(15, 22, 28, 70))
    } else {
        egui::Stroke::NONE
    };
    painter.add(egui::Shape::convex_polygon(screen_pts, col, st));
}

fn draw_prop(
    painter: &egui::Painter,
    p: &PropBox,
    fog_color: [u8; 3],
    cam: &Camera,
    rect: egui::Rect,
    fov_y: f32,
) {
    let faces: [([Vec3; 4], f32); 5] = [
        (
            [
                Vec3(p.min_x, p.top_y, p.max_z),
                Vec3(p.max_x, p.top_y, p.max_z),
                Vec3(p.max_x, p.top_y, p.min_z),
                Vec3(p.min_x, p.top_y, p.min_z),
            ],
            1.05,
        ),
        (
            [
                Vec3(p.min_x, p.base_y, p.max_z),
                Vec3(p.max_x, p.base_y, p.max_z),
                Vec3(p.max_x, p.top_y, p.max_z),
                Vec3(p.min_x, p.top_y, p.max_z),
            ],
            0.90,
        ),
        (
            [
                Vec3(p.max_x, p.base_y, p.min_z),
                Vec3(p.min_x, p.base_y, p.min_z),
                Vec3(p.min_x, p.top_y, p.min_z),
                Vec3(p.max_x, p.top_y, p.min_z),
            ],
            0.78,
        ),
        (
            [
                Vec3(p.min_x, p.base_y, p.min_z),
                Vec3(p.min_x, p.base_y, p.max_z),
                Vec3(p.min_x, p.top_y, p.max_z),
                Vec3(p.min_x, p.top_y, p.min_z),
            ],
            0.72,
        ),
        (
            [
                Vec3(p.max_x, p.base_y, p.max_z),
                Vec3(p.max_x, p.base_y, p.min_z),
                Vec3(p.max_x, p.top_y, p.min_z),
                Vec3(p.max_x, p.top_y, p.max_z),
            ],
            0.84,
        ),
    ];
    for (pts, shade) in faces {
        draw_clipped_quad(painter, pts, p.color, shade, fog_color, cam, rect, fov_y, true);
    }
}

fn draw_realm_character(
    painter: &egui::Painter,
    pos: [f32; 3],
    yaw: f32,
    stride: f32,
    swimming: bool,
    fog_color: [u8; 3],
    cam: &Camera,
    rect: egui::Rect,
    fov_y: f32,
) {
    let sy = yaw.sin();
    let cy = yaw.cos();
    let swing = if swimming {
        (stride * 0.6).sin() * 0.28
    } else {
        stride.sin() * 0.36
    };

    // Ground contact shadow
    draw_clipped_quad(
        painter,
        [
            Vec3(pos[0] - 0.55, pos[1] + 0.04, pos[2] - 0.55),
            Vec3(pos[0] - 0.55, pos[1] + 0.04, pos[2] + 0.55),
            Vec3(pos[0] + 0.55, pos[1] + 0.04, pos[2] + 0.55),
            Vec3(pos[0] + 0.55, pos[1] + 0.04, pos[2] - 0.55),
        ],
        [18, 26, 34],
        0.55,
        fog_color,
        cam,
        rect,
        fov_y,
        false,
    );

    let mut parts: Vec<(f32, PropBox)> = Vec::new();
    let push_part = |parts: &mut Vec<(f32, PropBox)>,
                     local_x: f32,
                     local_y0: f32,
                     local_y1: f32,
                     local_z: f32,
                     hx: f32,
                     hz: f32,
                     color: [u8; 3]| {
        let wx = pos[0] + cy * local_x + sy * local_z;
        let wz = pos[2] - sy * local_x + cy * local_z;
        let by = pos[1] + local_y0;
        let ty = pos[1] + local_y1;
        let d2 = (wx - cam.eye.0).powi(2) + (wz - cam.eye.2).powi(2);
        parts.push((
            d2,
            PropBox {
                min_x: wx - hx,
                max_x: wx + hx,
                min_z: wz - hz,
                max_z: wz + hz,
                base_y: by,
                top_y: ty,
                color,
            },
        ));
    };

    // Legs (dark slate trousers)
    push_part(&mut parts, -0.20, 0.0, 0.82, swing, 0.15, 0.15, [42, 52, 68]);
    push_part(&mut parts, 0.20, 0.0, 0.82, -swing, 0.15, 0.15, [42, 52, 68]);

    // Torso / jacket
    push_part(&mut parts, 0.0, 0.80, 1.54, 0.0, 0.36, 0.22, [206, 92, 72]);

    // Arms (counter-swinging)
    push_part(&mut parts, -0.49, 0.88, 1.48, -swing * 0.85, 0.12, 0.12, [224, 176, 140]);
    push_part(&mut parts, 0.49, 0.88, 1.48, swing * 0.85, 0.12, 0.12, [224, 176, 140]);

    // Head + hair/cap
    let bob = if swimming { 0.08 } else { 0.0 };
    push_part(&mut parts, 0.0, 1.58 + bob, 2.08 + bob, 0.0, 0.24, 0.24, [235, 194, 162]);
    push_part(&mut parts, 0.0, 1.98 + bob, 2.18 + bob, -0.04, 0.26, 0.26, [36, 42, 54]);

    parts.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, part) in &parts {
        draw_prop(painter, part, fog_color, cam, rect, fov_y);
    }
}

impl eframe::App for RealmApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;

        let (forward, right, drag, scroll, sprint, jump, reset) = ctx.input(|i| {
            let mut f = 0.0_f32;
            let mut r = 0.0_f32;
            if i.key_down(egui::Key::W) || i.key_down(egui::Key::ArrowUp) { f += 1.0; }
            if i.key_down(egui::Key::S) || i.key_down(egui::Key::ArrowDown) { f -= 1.0; }
            if i.key_down(egui::Key::D) || i.key_down(egui::Key::ArrowRight) { r += 1.0; }
            if i.key_down(egui::Key::A) || i.key_down(egui::Key::ArrowLeft) { r -= 1.0; }
            let dragging = i.pointer.button_down(egui::PointerButton::Primary)
                || i.pointer.button_down(egui::PointerButton::Secondary)
                || i.pointer.button_down(egui::PointerButton::Middle);
            let delta = if dragging { i.pointer.delta() } else { egui::Vec2::ZERO };
            let wheel = i.smooth_scroll_delta.y + i.raw_scroll_delta.y;
            (f, r, delta, wheel, i.modifiers.shift, i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::R))
        });

        if reset {
            self.world = RealmWorld::default();
            self.cam_yaw = 0.0;
            self.cam_pitch = 0.30;
            self.cam_dist = 13.0;
        }

        if drag.length_sq() > 0.001 {
            self.cam_yaw += drag.x * 0.0065;
            self.cam_pitch = (self.cam_pitch + drag.y * 0.0055).clamp(-0.20, 1.15);
        }
        if scroll.abs() > 0.01 {
            self.cam_dist = (self.cam_dist - scroll * 0.016).clamp(5.5, 36.0);
        }

        if forward.abs() > 0.05 || right.abs() > 0.05 {
            self.world.player.yaw = self.cam_yaw + right.atan2(forward.max(-0.999));
        }

        self.world.step(
            RealmInput {
                forward: if forward.abs() > 0.05 || right.abs() > 0.05 { 1.0 } else { 0.0 },
                right: 0.0,
                sprint,
                jump,
            },
            dt,
        );

        let p = self.world.player.pos;
        let props = collect_props_near(p[0], p[2], 140.0);
        resolve_prop_collisions(&mut self.world.player.pos, 0.7, &props);
        let p = self.world.player.pos;

        egui::TopBottomPanel::top("realm_hud").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let b = biome_at(p[0], p[2]);
                let state = if self.world.player.swimming {
                    "Swimming"
                } else if self.world.player.in_water {
                    "Wading"
                } else if self.world.player.grounded {
                    "Grounded"
                } else {
                    "Airborne"
                };
                ui.label(format!(
                    "Realm | {:?} ({}) | Pos: ({:.1}, {:.1}, {:.1}) | Stamina: {:.0}% | Air: {:.0}% | {}",
                    b, state, p[0], p[1], p[2], self.world.player.stamina, self.world.player.air, self.backend.label()
                ));
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.max_rect();
            let painter = ui.painter();
            let fog_rgb = [148, 178, 198];
            let fog_col = egui::Color32::from_rgb(fog_rgb[0], fog_rgb[1], fog_rgb[2]);

            // Clean sky + horizon
            let horizon_y = rect.top() + rect.height() * 0.44;
            painter.rect_filled(egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), horizon_y)), 0.0, egui::Color32::from_rgb(56, 94, 134));
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left(), horizon_y - 24.0), egui::pos2(rect.right(), horizon_y + 24.0)), 0.0, fog_col);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left(), horizon_y), rect.max), 0.0, egui::Color32::from_rgb(24, 52, 68));

            let target = Vec3(p[0], p[1].max(SEA_LEVEL - 0.5) + 1.8, p[2]);
            let cam = Camera::orbit(target, self.cam_yaw, self.cam_pitch, self.cam_dist);
            let fov_y = 1.04_f32;

            // Terrain mesh grid (12m tiles, back-to-front)
            let tile = 12.0_f32;
            let gx0 = ((p[0] - 132.0) / tile).floor() as i32;
            let gx1 = ((p[0] + 132.0) / tile).ceil() as i32;
            let gz0 = ((p[2] - 132.0) / tile).floor() as i32;
            let gz1 = ((p[2] + 132.0) / tile).ceil() as i32;

            let mut tiles: Vec<(f32, i32, i32)> = Vec::new();
            for gz in gz0..=gz1 {
                for gx in gx0..=gx1 {
                    let cx = gx as f32 * tile + tile * 0.5;
                    let cz = gz as f32 * tile + tile * 0.5;
                    let d2 = (cx - cam.eye.0).powi(2) + (cz - cam.eye.2).powi(2);
                    if d2 <= 165.0 * 165.0 {
                        tiles.push((d2, gx, gz));
                    }
                }
            }
            tiles.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

            for (_, gx, gz) in &tiles {
                let x0 = *gx as f32 * tile;
                let x1 = x0 + tile;
                let z0 = *gz as f32 * tile;
                let z1 = z0 + tile;
                let h00 = terrain_height(x0, z0);
                let h10 = terrain_height(x1, z0);
                let h11 = terrain_height(x1, z1);
                let h01 = terrain_height(x0, z1);
                let rgb = terrain_color(x0 + tile * 0.5, z0 + tile * 0.5);
                draw_clipped_quad(
                    painter,
                    [Vec3(x0, h00, z0), Vec3(x0, h01, z1), Vec3(x1, h11, z1), Vec3(x1, h10, z0)],
                    rgb,
                    1.0,
                    fog_rgb,
                    &cam,
                    rect,
                    fov_y,
                    false,
                );
            }

            // Props (ruins + pines)
            let mut props_sorted = props;
            props_sorted.sort_by(|a, b| {
                let da = ((a.min_x + a.max_x) * 0.5 - cam.eye.0).powi(2) + ((a.min_z + a.max_z) * 0.5 - cam.eye.2).powi(2);
                let db = ((b.min_x + b.max_x) * 0.5 - cam.eye.0).powi(2) + ((b.min_z + b.max_z) * 0.5 - cam.eye.2).powi(2);
                db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
            });
            for prop in &props_sorted {
                draw_prop(painter, prop, fog_rgb, &cam, rect, fov_y);
            }

            let moving = forward.abs() > 0.05 || right.abs() > 0.05;
            let stride = if moving {
                self.world.sim_time * if self.world.player.swimming { 7.5 } else { 11.0 }
            } else {
                0.0
            };
            draw_realm_character(
                painter,
                p,
                self.world.player.yaw,
                stride,
                self.world.player.swimming,
                fog_rgb,
                &cam,
                rect,
                fov_y,
            );

            // Animated wave water surface (translucent over seabed)
            let t = self.world.sim_time;
            for (_, gx, gz) in &tiles {
                let x0 = *gx as f32 * tile;
                let x1 = x0 + tile;
                let z0 = *gz as f32 * tile;
                let z1 = z0 + tile;
                let w00 = water_surface_height(x0, z0, t);
                let w10 = water_surface_height(x1, z0, t);
                let w11 = water_surface_height(x1, z1, t);
                let w01 = water_surface_height(x0, z1, t);
                let pts = [Vec3(x0, w00, z0), Vec3(x0, w01, z1), Vec3(x1, w11, z1), Vec3(x1, w10, z0)];
                let cpts = [
                    cam.to_cam_space(pts[0]),
                    cam.to_cam_space(pts[1]),
                    cam.to_cam_space(pts[2]),
                    cam.to_cam_space(pts[3]),
                ];
                let clipped = clip_poly_near(&cpts, 0.55);
                if clipped.len() >= 3 {
                    let avg_z = clipped.iter().map(|pt| pt.2).sum::<f32>() / clipped.len() as f32;
                    let alpha = ((1.0 - (avg_z / 180.0).clamp(0.0, 0.65)) * 118.0) as u8;
                    let col = egui::Color32::from_rgba_unmultiplied(36, 134, 168, alpha);
                    let spts: Vec<egui::Pos2> = clipped.iter().map(|pt| cam.project_cam(*pt, rect, fov_y)).collect();
                    painter.add(egui::Shape::convex_polygon(spts, col, egui::Stroke::NONE));
                }
            }

            // Corner radar
            let radar = egui::Rect::from_min_size(egui::pos2(rect.right() - 172.0, rect.top() + 14.0), egui::vec2(158.0, 158.0));
            painter.rect_filled(radar, 6.0, egui::Color32::from_rgb(14, 24, 34));
            painter.rect_stroke(radar, 6.0, egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(120, 210, 225)), egui::StrokeKind::Inside);
            let center = radar.center();
            for prop in &props_sorted {
                let r = egui::Rect::from_min_max(
                    egui::pos2(center.x + (prop.min_x - p[0]) * 0.45, center.y + (prop.min_z - p[2]) * 0.45),
                    egui::pos2(center.x + (prop.max_x - p[0]) * 0.45, center.y + (prop.max_z - p[2]) * 0.45),
                ).intersect(radar);
                if r.is_positive() {
                    painter.rect_filled(r, 0.0, egui::Color32::from_rgb(prop.color[0], prop.color[1], prop.color[2]));
                }
            }
            painter.circle_filled(center, 4.0, egui::Color32::from_rgb(250, 225, 130));

            painter.text(
                egui::pos2(rect.left() + 18.0, rect.bottom() - 22.0),
                egui::Align2::LEFT_BOTTOM,
                "Drag: Orbit/Pitch  Wheel: Zoom  WASD: Move/Swim  Shift: Sprint  Space: Jump/Float  R: Reset",
                egui::FontId::proportional(14.5),
                egui::Color32::from_rgb(225, 238, 245),
            );
        });

        ctx.request_repaint();
    }
}

fn main() -> eframe::Result<()> {
    let backend = RenderBackend::from_env_or_args(std::env::args());
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 740.0]),
        ..Default::default()
    };
    eframe::run_native(
        "WorldForge — Realm",
        opts,
        Box::new(move |_| {
            Ok(Box::new(RealmApp {
                world: RealmWorld::default(),
                backend,
                last_frame: Instant::now(),
                cam_yaw: 0.0,
                cam_pitch: 0.30,
                cam_dist: 13.0,
            }))
        }),
    )
}
