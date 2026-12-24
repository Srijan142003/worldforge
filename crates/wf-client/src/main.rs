mod character_studio;
use eframe::egui;
use std::fs;
use wf_core::{
    ai_prompt_template_3d, normalize_multiline_paste, pretty_print_json_str, CpuSim3D, Entity3D,
    FillBox3D, SimInput3D, TileEvent3D, WorldSpec3D,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Iso3D,
    FirstPerson,
    Slice2D,
}

#[derive(Debug, Clone)]
struct RenderFrame {
    world_name: String,
    tick: u64,
    score: u32,
    pickups_collected: u32,
    total_entities: usize,
    selected_archetype_label: String,
    player_pos: [f32; 3],
    player_facing_rad: f32,
    npc_facing_rad: f32,
    npc_bob_offset: f32,
    walk_cycle_phase: f32,
    is_climbing: bool,
    held_block: Option<u8>,
    phys_items: Vec<wf_core::PhysItem3D>,
    player_boosting: bool,
    health: f32,
    max_health: f32,
    stamina: f32,
    max_stamina: f32,
    nearby_interactable: Option<String>,
    active_dialogue: Option<String>,
    size_x: i32,
    max_y: i32,
    size_z: i32,
    entities: Vec<Entity3D>,
    picked_up_ids: Vec<String>,
}

impl RenderFrame {
    fn from_sim(sim: &CpuSim3D) -> Self {
        let selected_archetype_label = sim
            .spec
            .world
            .archetypes
            .get(sim.selected_archetype)
            .map(|a| a.label.clone())
            .unwrap_or_else(|| "Default".to_string());

        let size_x = (sim.spec.world.chunk_size * sim.spec.world.bounds_chunks[0]).min(96);
        let max_y = (sim.spec.world.chunk_size * sim.spec.world.bounds_chunks[1] - 1).max(0);
        let size_z = (sim.spec.world.chunk_size * sim.spec.world.bounds_chunks[2]).min(96);

        Self {
            world_name: sim.spec.meta.name.clone(),
            tick: sim.tick,
            score: sim.score,
            pickups_collected: sim.pickups_collected,
            total_entities: sim
                .spec
                .world
                .entities
                .iter()
                .filter(|e| e.kind == "pickup")
                .count(),
            selected_archetype_label,
            player_pos: sim.player_pos,
            player_facing_rad: sim.player_facing_rad,
            npc_facing_rad: sim.npc_facing_rad,
            npc_bob_offset: sim.npc_bob_phase.sin() * 0.12,
            walk_cycle_phase: sim.walk_cycle_phase,
            is_climbing: sim.is_climbing,
            held_block: sim.held_block,
            phys_items: sim.phys_items.clone(),
            player_boosting: sim.boost_timer_sec > 0.0,
            health: sim.health,
            max_health: sim.max_health,
            stamina: sim.stamina,
            max_stamina: sim.max_stamina,
            nearby_interactable: sim.nearby_interactable.clone(),
            active_dialogue: sim.active_dialogue.clone(),
            size_x,
            max_y,
            size_z,
            entities: sim.spec.world.entities.clone(),
            picked_up_ids: sim.picked_up_ids.iter().cloned().collect(),
        }
    }

    fn is_picked_up(&self, id: &str) -> bool {
        self.picked_up_ids.iter().any(|p| p == id)
    }
}

struct OrbitCamera {
    yaw_deg: f32,
    pitch_deg: f32,
    pan_xz: [f32; 2],
    zoom: f32,
    y_height: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw_deg: 45.0,
            pitch_deg: 30.0,
            pan_xz: [0.0, 0.0],
            zoom: 8.5,
            y_height: 7.0,
        }
    }
}

impl OrbitCamera {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn project(&self, x: f32, y: f32, z: f32, origin: egui::Pos2) -> egui::Pos2 {
        let yaw = self.yaw_deg.to_radians();
        let pitch_scale = (self.pitch_deg.to_radians()).sin().clamp(0.2, 0.95);

        let rx = x - self.pan_xz[0];
        let rz = z - self.pan_xz[1];

        let tx = rx * yaw.cos() - rz * yaw.sin();
        let tz = rx * yaw.sin() + rz * yaw.cos();

        let sx = tx * self.zoom;
        let sy = tz * self.zoom * pitch_scale - y * self.y_height;
        egui::pos2(origin.x + sx, origin.y + sy)
    }
}

struct FirstPersonCamera {
    yaw_rad: f32,
    pitch_rad: f32,
    fov_deg: f32,
    eye_height: f32,
}

impl Default for FirstPersonCamera {
    fn default() -> Self {
        Self {
            yaw_rad: std::f32::consts::FRAC_PI_4,
            pitch_rad: -0.06,
            fov_deg: 72.0,
            eye_height: 1.45,
        }
    }
}

impl FirstPersonCamera {
    fn to_camera_space(&self, eye: [f32; 3], p: [f32; 3]) -> [f32; 3] {
        let dx = p[0] - eye[0];
        let dy = p[1] - eye[1];
        let dz = p[2] - eye[2];

        // Forward vector in XZ plane: (cos(yaw), 0, sin(yaw))
        let cy = self.yaw_rad.cos();
        let sy = self.yaw_rad.sin();
        let depth_xz = dx * cy + dz * sy;
        let right = -dx * sy + dz * cy;

        let cp = self.pitch_rad.cos();
        let sp = self.pitch_rad.sin();
        let forward = depth_xz * cp + dy * sp;
        let up = -depth_xz * sp + dy * cp;

        [right, up, forward]
    }

    fn project_point(
        &self,
        cam: [f32; 3],
        rect: egui::Rect,
        focal: f32,
    ) -> Option<egui::Pos2> {
        if cam[2] <= 0.25 {
            return None;
        }
        let sx = rect.center().x + (cam[0] / cam[2]) * focal;
        let sy = rect.center().y - (cam[1] / cam[2]) * focal;
        Some(egui::pos2(sx, sy))
    }
}

#[derive(Clone, Copy)]
struct RigQuad {
    cam_pts: [[f32; 3]; 4],
    shade: f32,
    color: [u8; 3],
    depth_key: f32,
}

fn ray_blocked_by_solid(sim: &CpuSim3D, eye: [f32; 3], target: [f32; 3]) -> bool {
    let dx = target[0] - eye[0];
    let dy = target[1] - eye[1];
    let dz = target[2] - eye[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist <= 0.6 {
        return false;
    }
    let steps = ((dist * 4.0).ceil() as i32).clamp(1, 320);
    for i in 1..steps {
        let t = (i as f32) / (steps as f32);
        let x = (eye[0] + dx * t).floor() as i32;
        let y = (eye[1] + dy * t).floor() as i32;
        let z = (eye[2] + dz * t).floor() as i32;
        if sim.material_at(x, y, z) != 0 {
            return true;
        }
    }
    false
}

fn entity_occluded_by_wall(sim: &CpuSim3D, eye: [f32; 3], target: [f32; 3]) -> bool {
    let torso = [target[0], target[1] - 0.35, target[2]];
    let head = [target[0], target[1] + 0.65, target[2]];
    ray_blocked_by_solid(sim, eye, torso) && ray_blocked_by_solid(sim, eye, head)
}

fn clip_quad_near_z(poly: &[[f32; 3]], near_z: f32) -> Vec<[f32; 3]> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let a_in = a[2] >= near_z;
        let b_in = b[2] >= near_z;

        if a_in && b_in {
            out.push(b);
        } else if a_in && !b_in {
            let denom = (b[2] - a[2]).min(-1e-6);
            let t = ((near_z - a[2]) / denom).clamp(0.0, 1.0);
            out.push([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                near_z,
            ]);
        } else if !a_in && b_in {
            let denom = (b[2] - a[2]).max(1e-6);
            let t = ((near_z - a[2]) / denom).clamp(0.0, 1.0);
            out.push([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                near_z,
            ]);
            out.push(b);
        }
    }
    out
}

fn quad_is_backfacing_cam(pts: &[[f32; 3]; 4]) -> bool {
    let e1 = [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]];
    let e2 = [pts[2][0] - pts[0][0], pts[2][1] - pts[0][1], pts[2][2] - pts[0][2]];
    let n = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    let center = [
        (pts[0][0] + pts[1][0] + pts[2][0] + pts[3][0]) * 0.25,
        (pts[0][1] + pts[1][1] + pts[2][1] + pts[3][1]) * 0.25,
        (pts[0][2] + pts[1][2] + pts[2][2] + pts[3][2]) * 0.25,
    ];
    (n[0] * center[0] + n[1] * center[1] + n[2] * center[2]) > 0.0
}

fn emit_sorted_fp_quads(
    painter: &egui::Painter,
    cam: &FirstPersonCamera,
    rect: egui::Rect,
    focal: f32,
    near_z: f32,
    fog_dist: f32,
    stroke: egui::Stroke,
    quads: &mut Vec<RigQuad>,
) {
    quads.sort_by(|a, b| b.depth_key.total_cmp(&a.depth_key));
    for q in quads.iter() {
        if quad_is_backfacing_cam(&q.cam_pts) {
            continue;
        }
        let clipped = clip_quad_near_z(&q.cam_pts, near_z);
        if clipped.len() < 3 {
            continue;
        }
        let mut screen_pts = Vec::with_capacity(clipped.len());
        let mut ok = true;
        for p in clipped {
            if let Some(sp) = cam.project_point(p, rect, focal) {
                screen_pts.push(sp);
            } else {
                ok = false;
                break;
            }
        }
        if ok && screen_pts.len() >= 3 {
            painter.add(egui::Shape::convex_polygon(
                screen_pts,
                shade_fog(q.color, q.shade, fog_dist),
                stroke,
            ));
        }
    }
}

fn rig_limb_offsets_xz(
    facing_rad: f32,
    swing_phase: f32,
    climbing: bool,
) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
    let fwd = [facing_rad.cos(), facing_rad.sin()];
    let right = [-facing_rad.sin(), facing_rad.cos()];

    let swing = swing_phase.sin() * 0.34;
    let leg_stride = swing * 0.45;
    let arm_l_fwd = if climbing { -0.45 } else { swing };
    let arm_r_fwd = if climbing { -0.45 } else { -swing };
    let arm_l_y = if climbing { 1.48 } else { 1.06 };
    let arm_r_y = if climbing { 1.48 } else { 1.06 };

    let leg_l = [fwd[0] * leg_stride - right[0] * 0.14, 0.36, fwd[1] * leg_stride - right[1] * 0.14];
    let leg_r = [fwd[0] * -leg_stride + right[0] * 0.14, 0.36, fwd[1] * -leg_stride + right[1] * 0.14];
    let arm_l = [fwd[0] * arm_l_fwd - right[0] * 0.40, arm_l_y, fwd[1] * arm_l_fwd - right[1] * 0.40];
    let arm_r = [fwd[0] * arm_r_fwd + right[0] * 0.40, arm_r_y, fwd[1] * arm_r_fwd + right[1] * 0.40];

    (leg_l, leg_r, arm_l, arm_r)
}

struct WorldForgeApp {
    studio: character_studio::CharacterStudioState,
    igi_sector: Option<wf_core::igi_sector::IgiSectorMap>,
    sim: CpuSim3D,
    checkpoint: Option<wf_core::SimSnapshot3D>,
    fill_history: Vec<Vec<FillBox3D>>,
    camera: OrbitCamera,
    fp_cam: FirstPersonCamera,
    view_mode: ViewMode,
    edit_mode: bool,
    edit_material: u8,
    slice_y: i32,
    show_ai_modal: bool,
    json_buf: String,
    modal_error: Option<String>,
    status_msg: String,
    save_path: String,
}

impl Default for WorldForgeApp {
    fn default() -> Self {
        let initial_sector = wf_core::igi_sector::IgiSectorMap::generate_temp_igi(20261224, 256, 256);
        let spec = build_igi_starter_spec(&initial_sector);
        let json_buf = serde_json::to_string_pretty(&spec).unwrap_or_default();
        let sim = CpuSim3D::new(spec).expect("igi sector spec valid");
        let initial_yaw = yaw_toward_core(&sim);
        Self {
            sim,
            checkpoint: None,
            fill_history: Vec::new(),
            camera: OrbitCamera::default(),
            fp_cam: FirstPersonCamera { yaw_rad: initial_yaw, ..FirstPersonCamera::default() },
            view_mode: ViewMode::FirstPerson,
            edit_mode: false,
            edit_material: 1,
            slice_y: 31,
            show_ai_modal: false,
            json_buf,
            modal_error: None,
            status_msg:
                "FP 3D: WASD move | Drag look (or Q/R turn) | Space jump | Shift dash | F talk"
                    .into(),
            save_path: "world_v2.json".into(),
            studio: character_studio::CharacterStudioState::default(),
            igi_sector: Some(initial_sector),
        }
    }
}

fn material_rgb(mat: u8) -> [u8; 3] {
    match mat {
        0 => [48, 52, 56],     // Air
        1 => [64, 67, 70],     // Base tarmac / apron
        2 => [124, 126, 118],  // Weathered concrete walls
        3 => [74, 86, 68],     // Olive drab steel / military trim
        4 => [46, 51, 57],     // Slate roofs / radar mast / armor
        5 => [62, 78, 56],     // Muted sector grass / turf
        6 => [78, 58, 42],     // Timber trunks / crates
        7 => [34, 38, 42],     // Tactical charcoal (boots/vest/visor)
        8 => [146, 118, 52],   // Hazard / ammo / beacon accent
        _ => [92, 96, 100],
    }
}

fn shade(rgb: [u8; 3], factor: f32) -> egui::Color32 {
    egui::Color32::from_rgb(
        (rgb[0] as f32 * factor).clamp(0.0, 255.0) as u8,
        (rgb[1] as f32 * factor).clamp(0.0, 255.0) as u8,
        (rgb[2] as f32 * factor).clamp(0.0, 255.0) as u8,
    )
}

fn shade_fog(rgb: [u8; 3], factor: f32, dist: f32) -> egui::Color32 {
    let fog_rgb = [58.0_f32, 66.0, 74.0];
    let t = ((dist - 10.0) / 42.0).clamp(0.0, 0.88);
    let r = (rgb[0] as f32) * factor;
    let g = (rgb[1] as f32) * factor;
    let b = (rgb[2] as f32) * factor;
    egui::Color32::from_rgb(
        (r * (1.0 - t) + fog_rgb[0] * t) as u8,
        (g * (1.0 - t) + fog_rgb[1] * t) as u8,
        (b * (1.0 - t) + fog_rgb[2] * t) as u8,
    )
}

impl eframe::App for WorldForgeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        draw_character_studio_panel(ctx, &mut self.studio);
        if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
            self.studio.open = !self.studio.open;
        }
        let dt = ctx.input(|i| i.unstable_dt).min(0.05);

        let mut input = SimInput3D::default();
        if !self.show_ai_modal {
            ctx.input(|i| {
                let mut forward_in = 0.0_f32;
                let mut strafe_in = 0.0_f32;

                if i.key_down(egui::Key::W) || i.key_down(egui::Key::ArrowUp) {
                    forward_in += 1.0;
                }
                if i.key_down(egui::Key::S) || i.key_down(egui::Key::ArrowDown) {
                    forward_in -= 1.0;
                }
                if i.key_down(egui::Key::D) || i.key_down(egui::Key::ArrowRight) {
                    strafe_in += 1.0;
                }
                if i.key_down(egui::Key::A) || i.key_down(egui::Key::ArrowLeft) {
                    strafe_in -= 1.0;
                }

                if self.view_mode == ViewMode::FirstPerson {
                    if i.key_down(egui::Key::Q) {
                        self.fp_cam.yaw_rad -= 1.8 * dt;
                    }
                    if i.key_down(egui::Key::R) {
                        self.fp_cam.yaw_rad += 1.8 * dt;
                    }
                    let cy = self.fp_cam.yaw_rad.cos();
                    let sy = self.fp_cam.yaw_rad.sin();
                    input.move_xz[0] = forward_in * cy - strafe_in * sy;
                    input.move_xz[1] = forward_in * sy + strafe_in * cy;
                } else {
                    input.move_xz[0] = strafe_in;
                    input.move_xz[1] = -forward_in;
                }

                if i.key_pressed(egui::Key::Space) {
                    input.jump = true;
                }
                if i.modifiers.shift {
                    input.dash = true;
                }
                if i.key_pressed(egui::Key::F) {
                    input.interact = true;
                }
                if i.key_down(egui::Key::C) {
                    input.climb = true;
                }
                if i.key_pressed(egui::Key::G) {
                    input.grab = true;
                }
                if i.key_pressed(egui::Key::T) {
                    input.throw_item = true;
                }
                if i.key_pressed(egui::Key::P) {
                    input.place_block = true;
                }
                input.look_dir = if self.view_mode == ViewMode::FirstPerson {
                    [
                        self.fp_cam.yaw_rad.cos() * self.fp_cam.pitch_rad.cos(),
                        self.fp_cam.pitch_rad.sin(),
                        self.fp_cam.yaw_rad.sin() * self.fp_cam.pitch_rad.cos(),
                    ]
                } else {
                    [
                        self.sim.player_facing_rad.cos(),
                        -0.25,
                        self.sim.player_facing_rad.sin(),
                    ]
                };
                if i.key_pressed(egui::Key::Num1) && !self.sim.spec.world.archetypes.is_empty() {
                    self.sim.selected_archetype = 0;
                }
                if i.key_pressed(egui::Key::Num2) && self.sim.spec.world.archetypes.len() > 1 {
                    self.sim.selected_archetype = 1;
                }
                if i.key_pressed(egui::Key::V) {
                    self.view_mode = match self.view_mode {
                        ViewMode::FirstPerson => ViewMode::Iso3D,
                        ViewMode::Iso3D => ViewMode::Slice2D,
                        ViewMode::Slice2D => ViewMode::FirstPerson,
                    };
                }
                if i.key_pressed(egui::Key::I) {
                    self.modal_error = None;
                    self.show_ai_modal = true;
                }
                if i.key_pressed(egui::Key::E) {
                    self.edit_mode = !self.edit_mode;
                }
                if i.key_pressed(egui::Key::F5) {
                    self.save_world();
                }
                if i.key_pressed(egui::Key::F9) {
                    self.load_world();
                }
                if i.key_pressed(egui::Key::F6) {
                    self.checkpoint = Some(self.sim.capture_snapshot());
                    self.status_msg = format!("Saved rollback checkpoint @ tick {}", self.sim.tick);
                }
                if i.key_pressed(egui::Key::F10) {
                    if let Some(snap) = self.checkpoint.clone() {
                        self.sim.restore_snapshot(&snap);
                        self.status_msg = format!("Restored checkpoint @ tick {}", snap.tick);
                    }
                }
            });
        } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_ai_modal = false;
        }

        if !self.edit_mode {
            self.sim.step_frame(dt, input);
            match self.sim.last_event {
                TileEvent3D::Boosted => self.status_msg = "Boost pad active!".into(),
                TileEvent3D::HazardRespawn => {
                    self.status_msg = format!("Hazard hit! Respawns: {}", self.sim.respawns);
                }
                TileEvent3D::GoalScored => {
                    self.status_msg = format!("Goal scored! Score: {}", self.sim.score);
                }
                TileEvent3D::PickupCollected => {
                    let tag = self.sim.last_pickup_tag.as_deref().unwrap_or("pickup");
                    self.status_msg = format!(
                        "Collected {tag} ({})! Score: {}",
                        self.sim.pickups_collected, self.sim.score
                    );
                }
                TileEvent3D::None => {}
            }
        }

        let frame = RenderFrame::from_sim(&self.sim);

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("WorldForge 3D");
                ui.separator();
                ui.label(format!(
                    "{} | Tick: {} | Score: {} | Cores: {}/{} | Pos: ({:.1}, {:.1}, {:.1})",
                    frame.world_name,
                    frame.tick,
                    frame.score,
                    frame.pickups_collected,
                    frame.total_entities,
                    frame.player_pos[0],
                    frame.player_pos[1],
                    frame.player_pos[2]
                ));
                if ui
                    .button(if self.edit_mode { "Mode: EDIT" } else { "Mode: PLAY" })
                    .clicked()
                {
                    self.edit_mode = !self.edit_mode;
                }
                if ui.button("AI Import (I)").clicked() {
                    self.modal_error = None;
                    self.show_ai_modal = true;
                }
                if ui.button("Save (F5)").clicked() {
                    self.save_world();
                }
                if ui.button("Load (F9)").clicked() {
                    self.load_world();
                }
                if ui
                    .add_enabled(!self.fill_history.is_empty(), egui::Button::new("Undo Fill"))
                    .clicked()
                {
                    self.undo_last_fill();
                }
                if ui.button("Reset World").clicked() {
                    self.reset_world();
                }
            });
        });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                let hp_frac = (frame.health / frame.max_health.max(1.0)).clamp(0.0, 1.0);
                let st_frac = (frame.stamina / frame.max_stamina.max(1.0)).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(hp_frac)
                        .desired_width(110.0)
                        .text(format!("HP {:.0}", frame.health)),
                );
                ui.add(
                    egui::ProgressBar::new(st_frac)
                        .desired_width(110.0)
                        .text(format!("ST {:.0}", frame.stamina)),
                );
                ui.separator();
                if let Some(line) = &frame.active_dialogue {
                    ui.colored_label(egui::Color32::from_rgb(125, 211, 252), line);
                } else if frame.nearby_interactable.is_some() {
                    ui.colored_label(
                        egui::Color32::from_rgb(253, 224, 71),
                        "Press F to talk to nearby character",
                    );
                } else {
                    let held_lbl = match frame.held_block {
                        Some(m) => format!("Held: mat {m}"),
                        None => "Held: none".into(),
                    };
                    let climb_lbl = if frame.is_climbing { " | CLIMBING" } else { "" };
                    ui.colored_label(
                        egui::Color32::LIGHT_GRAY,
                        format!("{} | {}{} | G grab  T throw  P place  C climb", self.status_msg, held_lbl, climb_lbl),
                    );
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.slice_y = self.slice_y.clamp(0, frame.max_y);

            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.view_mode, ViewMode::FirstPerson, "FP 3D (V)");
                ui.selectable_value(&mut self.view_mode, ViewMode::Iso3D, "Iso 3D");
                ui.selectable_value(&mut self.view_mode, ViewMode::Slice2D, "Slice 2D");
                ui.separator();
                if self.view_mode != ViewMode::FirstPerson {
                    ui.label("Layer Y:");
                    ui.add(egui::Slider::new(&mut self.slice_y, 0..=frame.max_y));
                } else {
                    ui.label("FOV:");
                    ui.add(egui::Slider::new(&mut self.fp_cam.fov_deg, 55.0..=95.0));
                }
                if !self.sim.spec.world.archetypes.is_empty() {
                    egui::ComboBox::from_label("Archetype")
                        .selected_text(&frame.selected_archetype_label)
                        .show_ui(ui, |ui| {
                            for (idx, arch) in self.sim.spec.world.archetypes.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.sim.selected_archetype,
                                    idx,
                                    &arch.label,
                                );
                            }
                        });
                }
                if self.edit_mode {
                    egui::ComboBox::from_label("Brush")
                        .selected_text(match self.edit_material {
                            0 => "0: Air",
                            1 => "1: Stone",
                            2 => "2: Boost",
                            3 => "3: Hazard",
                            _ => "4: Goal",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.edit_material, 0, "0: Air");
                            ui.selectable_value(&mut self.edit_material, 1, "1: Stone");
                            ui.selectable_value(&mut self.edit_material, 2, "2: Boost");
                            ui.selectable_value(&mut self.edit_material, 3, "3: Hazard");
                            ui.selectable_value(&mut self.edit_material, 4, "4: Goal");
                        });
                }
            });

            if self.view_mode == ViewMode::Iso3D {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Yaw:");
                    ui.add(egui::Slider::new(&mut self.camera.yaw_deg, -180.0..=180.0));
                    ui.label("Pitch:");
                    ui.add(egui::Slider::new(&mut self.camera.pitch_deg, 15.0..=75.0));
                    ui.label("Zoom:");
                    ui.add(egui::Slider::new(&mut self.camera.zoom, 4.0..=16.0));
                    ui.label("Y Height:");
                    ui.add(egui::Slider::new(&mut self.camera.y_height, 2.0..=16.0));
                    if ui.button("Reset Cam").clicked() {
                        self.camera.reset();
                    }
                });
            }

            match self.view_mode {
                ViewMode::FirstPerson => {
                    let avail = ui.available_size();
                    let (rect, response) =
                        ui.allocate_exact_size(avail, egui::Sense::click_and_drag());
                    if response.dragged() {
                        self.fp_cam.yaw_rad += response.drag_delta().x * 0.0065;
                        self.fp_cam.pitch_rad =
                            (self.fp_cam.pitch_rad - response.drag_delta().y * 0.0055)
                                .clamp(-1.05, 1.05);
                    }

                    let painter = ui.painter_at(rect);

                    // Sky-to-horizon backdrop
                    let horizon_y = rect.center().y + (self.fp_cam.pitch_rad * rect.height() * 0.55);
                    let sky_rect = egui::Rect::from_min_max(
                        rect.min,
                        egui::pos2(rect.max.x, horizon_y.clamp(rect.min.y, rect.max.y)),
                    );
                    let gnd_rect = egui::Rect::from_min_max(
                        egui::pos2(rect.min.x, horizon_y.clamp(rect.min.y, rect.max.y)),
                        rect.max,
                    );
                    painter.rect_filled(sky_rect, 0.0, egui::Color32::from_rgb(54, 62, 70));
                    painter.rect_filled(gnd_rect, 0.0, egui::Color32::from_rgb(54, 62, 70));

                    let eye = [
                        frame.player_pos[0],
                        frame.player_pos[1] + self.fp_cam.eye_height,
                        frame.player_pos[2],
                    ];
                    let focal = (rect.height() * 0.5)
                        / (self.fp_cam.fov_deg.to_radians() * 0.5).tan().max(0.2);

                    let mut draw_list: Vec<(f32, egui::Shape)> = Vec::new();
                    let y_limit = frame.max_y.min(6);

                    for y in 0..=y_limit {
                        for z in 0..frame.size_z {
                            for x in 0..frame.size_x {
                                let mat = self.sim.material_at(x, y, z);
                                if mat == 0 {
                                    continue;
                                }
                                let cx = x as f32 + 0.5;
                                let cy = y as f32 + 0.5;
                                let cz = z as f32 + 0.5;
                                let dx = cx - eye[0];
                                let dy = cy - eye[1];
                                let dz = cz - eye[2];
                                let dist_sq = dx * dx + dy * dy + dz * dz;
                                if dist_sq > 42.0_f32.powi(2) {
                                    continue;
                                }

                                let xf = x as f32;
                                let yf = y as f32;
                                let zf = z as f32;
                                let base = material_rgb(mat);

                                let faces: [([f32; 3], [f32; 3], [f32; 3], [f32; 3], f32, bool); 6] = [
                                    // Top (+Y)
                                    (
                                        [xf, yf + 1.0, zf],
                                        [xf + 1.0, yf + 1.0, zf],
                                        [xf + 1.0, yf + 1.0, zf + 1.0],
                                        [xf, yf + 1.0, zf + 1.0],
                                        1.10,
                                        self.sim.material_at(x, y + 1, z) == 0 && eye[1] >= yf + 1.0,
                                    ),
                                    // Bottom (-Y)
                                    (
                                        [xf, yf, zf],
                                        [xf + 1.0, yf, zf],
                                        [xf + 1.0, yf, zf + 1.0],
                                        [xf, yf, zf + 1.0],
                                        0.55,
                                        y > 0 && self.sim.material_at(x, y - 1, z) == 0 && eye[1] <= yf,
                                    ),
                                    // Front (+Z)
                                    (
                                        [xf, yf, zf + 1.0],
                                        [xf + 1.0, yf, zf + 1.0],
                                        [xf + 1.0, yf + 1.0, zf + 1.0],
                                        [xf, yf + 1.0, zf + 1.0],
                                        0.86,
                                        self.sim.material_at(x, y, z + 1) == 0 && eye[2] >= zf + 1.0,
                                    ),
                                    // Back (-Z)
                                    (
                                        [xf, yf, zf],
                                        [xf + 1.0, yf, zf],
                                        [xf + 1.0, yf + 1.0, zf],
                                        [xf, yf + 1.0, zf],
                                        0.78,
                                        self.sim.material_at(x, y, z - 1) == 0 && eye[2] <= zf,
                                    ),
                                    // Right (+X)
                                    (
                                        [xf + 1.0, yf, zf],
                                        [xf + 1.0, yf, zf + 1.0],
                                        [xf + 1.0, yf + 1.0, zf + 1.0],
                                        [xf + 1.0, yf + 1.0, zf],
                                        0.70,
                                        self.sim.material_at(x + 1, y, z) == 0 && eye[0] >= xf + 1.0,
                                    ),
                                    // Left (-X)
                                    (
                                        [xf, yf, zf],
                                        [xf, yf, zf + 1.0],
                                        [xf, yf + 1.0, zf + 1.0],
                                        [xf, yf + 1.0, zf],
                                        0.64,
                                        self.sim.material_at(x - 1, y, z) == 0 && eye[0] <= xf,
                                    ),
                                ];

                                for (v0, v1, v2, v3, shade_f, visible) in faces {
                                    if !visible {
                                        continue;
                                    }
                                    let c0 = self.fp_cam.to_camera_space(eye, v0);
                                    let c1 = self.fp_cam.to_camera_space(eye, v1);
                                    let c2 = self.fp_cam.to_camera_space(eye, v2);
                                    let c3 = self.fp_cam.to_camera_space(eye, v3);
                                    let avg_z = (c0[2] + c1[2] + c2[2] + c3[2]) * 0.25;
                                    if avg_z <= 0.15 {
                                        continue;
                                    }
                                    if let (Some(p0), Some(p1), Some(p2), Some(p3)) = (
                                        self.fp_cam.project_point(c0, rect, focal),
                                        self.fp_cam.project_point(c1, rect, focal),
                                        self.fp_cam.project_point(c2, rect, focal),
                                        self.fp_cam.project_point(c3, rect, focal),
                                    ) {
                                        let col = shade_fog(base, shade_f, avg_z);
                                        draw_list.push((
                                            avg_z,
                                            egui::Shape::convex_polygon(
                                                vec![p0, p1, p2, p3],
                                                col,
                                                egui::Stroke::new(
                                                    0.5_f32,
                                                    egui::Color32::from_black_alpha(45),
                                                ),
                                            ),
                                        ));
                                    }
                                }
                            }
                        }
                    }

                    // Sort faces far-to-near (painter's algorithm)
                    draw_list.sort_by(|a, b| ((b.0 * 1000.0).round() as i64).cmp(&((a.0 * 1000.0).round() as i64)).then_with(|| b.0.total_cmp(&a.0)));
                    for (_, shape) in draw_list {
                        painter.add(shape);
                    }

                    // Entities (pickups & NPCs)
                    let mut ent_draws: Vec<(f32, Entity3D)> = Vec::new();
                    for ent in &frame.entities {
                        if ent.kind != "npc" && frame.is_picked_up(&ent.id) {
                            continue;
                        }
                        let c = self.fp_cam.to_camera_space(eye, ent.pos);
                        if c[2] > 0.3 {
                            ent_draws.push((c[2], ent.clone()));
                        }
                    }
                    ent_draws.sort_by(|a, b| ((b.0 * 1000.0).round() as i64).cmp(&((a.0 * 1000.0).round() as i64)).then_with(|| b.0.total_cmp(&a.0)));

                    for (dist, ent) in ent_draws {
if ent.kind == "npc" {
                        let y_bob = ent.pos[1] + (frame.npc_bob_offset * 0.35).max(0.0);
                        let swing = (frame.npc_bob_offset * 4.0).sin() * 0.14;
                        let yaw = frame.npc_facing_rad;
                        let cy = yaw.cos();
                        let sy = yaw.sin();
                        let rot = |c: [f32; 3], lx: f32, ly: f32, lz: f32| -> [f32; 3] {
                            [
                                c[0] + lx * cy - lz * sy,
                                c[1] + ly,
                                c[2] + lx * sy + lz * cy,
                            ]
                        };
                        if entity_occluded_by_wall(&self.sim, eye, [ent.pos[0], ent.pos[1] + 1.0, ent.pos[2]]) {
                                continue;
                            }
                            let base = [ent.pos[0], y_bob, ent.pos[2]];
                        let parts: [([f32; 3], [f32; 3], [u8; 3]); 6] = [
                            (rot(base, 0.0, 1.66, 0.0), [0.52, 0.52, 0.52], [233, 213, 255]),
                            (rot(base, 0.0, 1.06, 0.0), [0.54, 0.72, 0.30], [168, 85, 247]),
                            (rot(base, -0.39, 1.06, swing), [0.24, 0.70, 0.24], [246, 210, 174]),
                            (rot(base, 0.39, 1.06, -swing), [0.24, 0.70, 0.24], [222, 178, 138]),
                            (rot(base, -0.14, 0.36, -swing), [0.24, 0.72, 0.24], [88, 28, 135]),
                            (rot(base, 0.14, 0.36, swing), [0.24, 0.72, 0.24], [88, 28, 135]),
                        ];

                        let mut ordered_boxes: Vec<(f32, [f32; 3], [f32; 3], [u8; 3])> = parts
                            .into_iter()
                            .filter_map(|(center, size, rgb)| {
                                let cam_c = self.fp_cam.to_camera_space(eye, center);
                                (cam_c[2] > 0.45).then_some((cam_c[2], center, size, rgb))
                            })
                            .collect();
                        ordered_boxes.sort_by(|a, b| ((b.0 * 1000.0).round() as i64).cmp(&((a.0 * 1000.0).round() as i64)).then_with(|| b.0.total_cmp(&a.0)));

                        let stroke = egui::Stroke::new(0.6_f32, egui::Color32::from_black_alpha(70));
                        for (_, center, size, rgb) in ordered_boxes {
                            let (hx, hy, hz) = (size[0] * 0.5, size[1] * 0.5, size[2] * 0.5);
                            let corners = [
                                rot(center, -hx, -hy, -hz),
                                rot(center, hx, -hy, -hz),
                                rot(center, hx, hy, -hz),
                                rot(center, -hx, hy, -hz),
                                rot(center, -hx, -hy, hz),
                                rot(center, hx, -hy, hz),
                                rot(center, hx, hy, hz),
                                rot(center, -hx, hy, hz),
                            ];
                            let faces: [([usize; 4], f32); 6] = [
                                ([1, 0, 3, 2], 0.80), // -Z
                                ([4, 5, 6, 7], 0.92), // +Z
                                ([0, 4, 7, 3], 0.72), // -X
                                ([5, 1, 2, 6], 0.76), // +X
                                ([7, 6, 2, 3], 1.05), // +Y
                                ([0, 1, 5, 4], 0.62), // -Y
                            ];
                            let mut rig_quads: Vec<RigQuad> = Vec::with_capacity(6);
                            for (q_idx, sh) in faces {
                                let c_pts = [
                                    self.fp_cam.to_camera_space(eye, corners[q_idx[0]]),
                                    self.fp_cam.to_camera_space(eye, corners[q_idx[1]]),
                                    self.fp_cam.to_camera_space(eye, corners[q_idx[2]]),
                                    self.fp_cam.to_camera_space(eye, corners[q_idx[3]]),
                                ];
                                let depth_key =
                                    (c_pts[0][2] + c_pts[1][2] + c_pts[2][2] + c_pts[3][2]) * 0.25;
                                rig_quads.push(RigQuad {
                                    cam_pts: c_pts,
                                    shade: sh,
                                    color: rgb,
                                    depth_key,
                                });
                            }
                            emit_sorted_fp_quads(
                                &painter,
                                &self.fp_cam,
                                rect,
                                focal,
                                0.25,
                                dist,
                                stroke,
                                &mut rig_quads,
                            );
                        }
                    } else {
                            let y_float = ent.pos[1] + frame.npc_bob_offset * 0.9;
                            let c = self
                                .fp_cam
                                .to_camera_space(eye, [ent.pos[0], y_float, ent.pos[2]]);
                            if let Some(pos) = self.fp_cam.project_point(c, rect, focal) {
                                let markers = [character_studio::PickupMarker {
                                    id: ent.id.bytes().fold(0xcbf29ce484222325_u64, |acc, b| {
                                        (acc ^ (b as u64)).wrapping_mul(0x100000001b3)
                                    }),
                                    screen_pos: [pos.x, pos.y],
                                    view_depth: c[2].max(dist),
                                    occluded: self.igi_sector.as_ref().is_some_and(|s| {
                                        s.is_occluded(eye, [ent.pos[0], y_float, ent.pos[2]])
                                    }),
                                }];
                                paint_fp_pickup_markers(&painter, &markers);
                            }
                        }
                    }

                    // Crosshair
                    let cc = rect.center();
                    let ch_col = egui::Color32::from_white_alpha(190);
                    painter.line_segment(
                        [egui::pos2(cc.x - 7.0, cc.y), egui::pos2(cc.x + 7.0, cc.y)],
                        egui::Stroke::new(1.5_f32, ch_col),
                    );
                    painter.line_segment(
                        [egui::pos2(cc.x, cc.y - 7.0), egui::pos2(cc.x, cc.y + 7.0)],
                        egui::Stroke::new(1.5_f32, ch_col),
                    );
                }
                ViewMode::Slice2D => {
                    let cell = 12.0;
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(frame.size_x as f32 * cell, frame.size_z as f32 * cell),
                        egui::Sense::click(),
                    );
                    let painter = ui.painter_at(rect);
                    for z in 0..frame.size_z {
                        for x in 0..frame.size_x {
                            let mat = self.sim.material_at(x, self.slice_y, z);
                            let color = shade(material_rgb(mat), 1.0);
                            let r = egui::Rect::from_min_size(
                                rect.min + egui::vec2(x as f32 * cell, z as f32 * cell),
                                egui::vec2(cell - 1.0, cell - 1.0),
                            );
                            painter.rect_filled(r, 1.0, color);
                        }
                    }

                    if self.edit_mode && response.clicked() {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let gx = ((pos.x - rect.min.x) / cell) as i32;
                            let gz = ((pos.y - rect.min.y) / cell) as i32;
                            if gx >= 0 && gz >= 0 && gx < frame.size_x && gz < frame.size_z {
                                self.fill_history.push(self.sim.spec.world.fills.clone());
                                let fill = FillBox3D {
                                    from: [gx, self.slice_y, gz],
                                    to: [gx, self.slice_y, gz],
                                    material: self.edit_material,
                                };
                                self.sim.apply_fill_box(fill);
                                self.status_msg = format!(
                                    "Baked mat {} at ({gx}, {}, {gz})",
                                    self.edit_material, self.slice_y
                                );
                            }
                        }
                    }

                    for ent in &frame.entities {
                        if frame.is_picked_up(&ent.id) {
                            continue;
                        }
                        let ex = rect.min.x + ent.pos[0] * cell;
                        let ez = rect.min.y + ent.pos[2] * cell;
                        painter.circle_stroke(
                            egui::pos2(ex, ez),
                            cell * 0.35,
                            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(250, 204, 21)),
                        );
                    }

                    let px = rect.min.x + frame.player_pos[0] * cell;
                    let pz = rect.min.y + frame.player_pos[2] * cell;
                    let p_col = if frame.player_boosting {
                        egui::Color32::from_rgb(56, 189, 248)
                    } else {
                        egui::Color32::YELLOW
                    };
                    painter.circle_filled(egui::pos2(px, pz), cell * 0.45, p_col);
                }
                ViewMode::Iso3D => {
                    let avail = ui.available_size();
                    let (rect, response) =
                        ui.allocate_exact_size(avail, egui::Sense::click_and_drag());
                    if response.dragged_by(egui::PointerButton::Primary) {
                        self.camera.yaw_deg += response.drag_delta().x * 0.45;
                        self.camera.pitch_deg =
                            (self.camera.pitch_deg - response.drag_delta().y * 0.35)
                                .clamp(15.0, 75.0);
                    }
                    if response.dragged_by(egui::PointerButton::Secondary) {
                        self.camera.pan_xz[0] -= response.drag_delta().x / self.camera.zoom.max(1.0);
                        self.camera.pan_xz[1] -= response.drag_delta().y / self.camera.zoom.max(1.0);
                    }

                    let painter = ui.painter_at(rect);
                    let origin = egui::pos2(
                        rect.center().x,
                        rect.min.y + (frame.size_z as f32 * self.camera.zoom * 0.35) + 48.0,
                    );

                    let y_start = 0;
                    let y_end = self.slice_y.clamp(0, frame.max_y);

                    for y in y_start..=y_end {
                        for z in 0..frame.size_z {
                            for x in 0..frame.size_x {
                                let mat = self.sim.material_at(x, y, z);
                                if mat == 0 {
                                    continue;
                                }
                                let top_air = self.sim.material_at(x, y + 1, z) == 0;
                                let front_x_air = self.sim.material_at(x + 1, y, z) == 0;
                                let front_z_air = self.sim.material_at(x, y, z + 1) == 0;
                                if !top_air && !front_x_air && !front_z_air {
                                    continue;
                                }

                                let xf = x as f32;
                                let yf = y as f32;
                                let zf = z as f32;
                                let base = material_rgb(mat);

                                if top_air {
                                    let p0 = self.camera.project(xf, yf + 1.0, zf, origin);
                                    let p1 = self.camera.project(xf + 1.0, yf + 1.0, zf, origin);
                                    let p2 =
                                        self.camera.project(xf + 1.0, yf + 1.0, zf + 1.0, origin);
                                    let p3 = self.camera.project(xf, yf + 1.0, zf + 1.0, origin);
                                    painter.add(egui::Shape::convex_polygon(
                                        vec![p0, p1, p2, p3],
                                        shade(base, 1.12),
                                        egui::Stroke::new(
                                            0.5_f32,
                                            egui::Color32::from_black_alpha(60),
                                        ),
                                    ));
                                }

                                if front_z_air {
                                    let p0 = self.camera.project(xf, yf, zf + 1.0, origin);
                                    let p1 = self.camera.project(xf + 1.0, yf, zf + 1.0, origin);
                                    let p2 =
                                        self.camera.project(xf + 1.0, yf + 1.0, zf + 1.0, origin);
                                    let p3 = self.camera.project(xf, yf + 1.0, zf + 1.0, origin);
                                    painter.add(egui::Shape::convex_polygon(
                                        vec![p0, p1, p2, p3],
                                        shade(base, 0.85),
                                        egui::Stroke::NONE,
                                    ));
                                }

                                if front_x_air {
                                    let p0 = self.camera.project(xf + 1.0, yf, zf, origin);
                                    let p1 = self.camera.project(xf + 1.0, yf, zf + 1.0, origin);
                                    let p2 =
                                        self.camera.project(xf + 1.0, yf + 1.0, zf + 1.0, origin);
                                    let p3 = self.camera.project(xf + 1.0, yf + 1.0, zf, origin);
                                    painter.add(egui::Shape::convex_polygon(
                                        vec![p0, p1, p2, p3],
                                        shade(base, 0.65),
                                        egui::Stroke::NONE,
                                    ));
                                }
                            }
                        }
                    }

                    let draw_box_iso = |center: [f32; 3], size: [f32; 3], yaw: f32, rgb: [u8; 3]| {
                        let hx = size[0] * 0.5;
                        let hy = size[1] * 0.5;
                        let hz = size[2] * 0.5;
                        let cy = yaw.cos();
                        let sy = yaw.sin();
                        let rot = |lx: f32, ly: f32, lz: f32| -> [f32; 3] {
                            [
                                center[0] + lx * cy - lz * sy,
                                center[1] + ly,
                                center[2] + lx * sy + lz * cy,
                            ]
                        };
                        let corners = [
                            rot(-hx, -hy, -hz),
                            rot(hx, -hy, -hz),
                            rot(hx, hy, -hz),
                            rot(-hx, hy, -hz),
                            rot(-hx, -hy, hz),
                            rot(hx, -hy, hz),
                            rot(hx, hy, hz),
                            rot(-hx, hy, hz),
                        ];
                        let proj: Vec<egui::Pos2> = corners
                            .iter()
                            .map(|p| self.camera.project(p[0], p[1], p[2], origin))
                            .collect();
                        let faces = [
                            ([4, 5, 6, 7], 0.90),
                            ([1, 5, 6, 2], 0.72),
                            ([3, 2, 6, 7], 1.12),
                        ];
                        for (idx, sh) in faces {
                            painter.add(egui::Shape::convex_polygon(
                                vec![proj[idx[0]], proj[idx[1]], proj[idx[2]], proj[idx[3]]],
                                shade(rgb, sh),
                                egui::Stroke::new(0.6_f32, egui::Color32::from_black_alpha(95)),
                            ));
                        }
                    };

                    let draw_mc_character = |pos: [f32; 3],
                                             facing: f32,
                                             swing_phase: f32,
                                             climbing: bool,
                                             torso_rgb: [u8; 3],
                                             leg_rgb: [u8; 3],
                                             head_rgb: [u8; 3]| {
                        let shadow = self.camera.project(pos[0], pos[1], pos[2], origin);
                        let sr = (self.camera.zoom * 0.45).max(4.0);
                        painter.circle_filled(shadow, sr, egui::Color32::from_black_alpha(95));

                        let (leg_l, leg_r, arm_l, arm_r) = rig_limb_offsets_xz(facing, swing_phase, climbing);

                        draw_box_iso([pos[0] + leg_l[0], pos[1] + leg_l[1], pos[2] + leg_l[2]], [0.24, 0.72, 0.24], facing, leg_rgb);
                        draw_box_iso([pos[0] + leg_r[0], pos[1] + leg_r[1], pos[2] + leg_r[2]], [0.24, 0.72, 0.24], facing, leg_rgb);
                        draw_box_iso([pos[0], pos[1] + 1.06, pos[2]], [0.54, 0.72, 0.30], facing, torso_rgb);
                        draw_box_iso([pos[0] + arm_l[0], arm_l[1] + pos[1] - 1.06, pos[2] + arm_l[2]], [0.24, 0.70, 0.24], facing, [246, 210, 174]);
                        draw_box_iso([pos[0] + arm_r[0], arm_r[1] + pos[1] - 1.06, pos[2] + arm_r[2]], [0.24, 0.70, 0.24], facing, [222, 178, 138]);
                        draw_box_iso([pos[0], pos[1] + 1.66, pos[2]], [0.52, 0.52, 0.52], facing, head_rgb);
                    };

                    for ent in &frame.entities {
                        if ent.kind == "npc" {
                            draw_mc_character(
                                [ent.pos[0], ent.pos[1] + frame.npc_bob_offset.max(0.0), ent.pos[2]],
                                frame.npc_facing_rad,
                                frame.npc_bob_offset * 10.0,
                                false,
                                [168, 85, 247],
                                [88, 28, 135],
                                [233, 213, 255],
                            );
                            continue;
                        }
                        if frame.is_picked_up(&ent.id) {
                            continue;
                        }
                        let e_pos = self.camera.project(ent.pos[0], ent.pos[1], ent.pos[2], origin);
                        let r = (self.camera.zoom * 0.42).max(3.5);
                        painter.circle_filled(e_pos, r, egui::Color32::from_rgb(250, 204, 21));
                        painter.circle_stroke(
                            e_pos,
                            r,
                            egui::Stroke::new(1.5_f32, egui::Color32::WHITE),
                        );
                    }

                    for it in &frame.phys_items {
                        let c_pos = self.camera.project(it.pos[0], it.pos[1] + 0.25, it.pos[2], origin);
                        let r = (self.camera.zoom * 0.36).max(3.5);
                        painter.rect_filled(
                            egui::Rect::from_center_size(c_pos, egui::vec2(r * 1.6, r * 1.6)),
                            2.0,
                            shade(material_rgb(it.material), 1.0),
                        );
                        painter.rect_stroke(
                            egui::Rect::from_center_size(c_pos, egui::vec2(r * 1.6, r * 1.6)),
                            2.0,
                            egui::Stroke::new(1.0_f32, egui::Color32::from_black_alpha(120)),
                            egui::StrokeKind::Inside,
                        );
                    }

                    let p_torso = if frame.player_boosting {
                        [56, 189, 248]
                    } else {
                        [37, 99, 235]
                    };
                    draw_mc_character(
                        frame.player_pos,
                        frame.player_facing_rad,
                        frame.walk_cycle_phase,
                        frame.is_climbing,
                        p_torso,
                        [30, 41, 59],
                        [250, 204, 21],
                    );
                }
        }
        });

        if self.show_ai_modal {
            let mut open = true;
            egui::Window::new("AI 3D World JSON Import (Esc to close)")
                .open(&mut open)
                .resizable(true)
                .default_width(640.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .button("Copy 3D Prompt & Save ai_prompt_template.txt")
                            .clicked()
                        {
                            let prompt = ai_prompt_template_3d();
                            ctx.copy_text(prompt.clone());
                            let _ = fs::write("ai_prompt_template.txt", prompt);
                            self.modal_error = None;
                            self.status_msg =
                                "Copied 3D prompt & saved ai_prompt_template.txt".into();
                        }
                        if ui.button("Paste Clipboard").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                            self.modal_error = None;
                            self.status_msg =
                                "Requested clipboard paste; use Ctrl+V in box if empty.".into();
                        }
                        if ui.button("Format JSON").clicked() {
                            match pretty_print_json_str(&self.json_buf) {
                                Ok(pretty) => {
                                    self.json_buf = pretty;
                                    self.modal_error = None;
                                    self.status_msg = "Pretty-printed JSON.".into();
                                }
                                Err(e) => {
                                    let msg = format!("Format error: {e}");
                                    self.modal_error = Some(msg.clone());
                                    self.status_msg = msg;
                                }
                            }
                        }
                    });

                    if let Some(err) = &self.modal_error {
                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(egui::Color32::from_rgb(76, 20, 26))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(248, 113, 113),
                            ))
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.colored_label(egui::Color32::from_rgb(254, 202, 202), err);
                            });
                    }

                    ui.add_space(6.0);
                    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.json_buf)
                                .code_editor()
                                .desired_rows(16)
                                .desired_width(f32::INFINITY),
                        );
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Load 3D World").clicked() {
                            let cleaned = normalize_multiline_paste(&self.json_buf);
                            match serde_json::from_str::<WorldSpec3D>(&cleaned) {
                                Ok(spec) => match CpuSim3D::new(spec) {
                                    Ok(new_sim) => {
                                        self.sim = new_sim;
                                        self.modal_error = None;
                                        self.status_msg = format!(
                                            "Loaded 3D world '{}'.",
                                            self.sim.spec.meta.name
                                        );
                                        self.show_ai_modal = false;
                                    }
                                    Err(e) => {
                                        let msg = format!("Validation error: {e}");
                                        self.modal_error = Some(msg.clone());
                                        self.status_msg = msg;
                                    }
                                },
                                Err(e) => {
                                    let msg = format!("JSON parse error: {e}");
                                    self.modal_error = Some(msg.clone());
                                    self.status_msg = msg;
                                }
                            }
                        }
                        if ui.button("Load Current World JSON").clicked() {
                            self.json_buf =
                                serde_json::to_string_pretty(&self.sim.spec).unwrap_or_default();
                            self.modal_error = None;
                        }
                        if ui.button("Close").clicked() {
                            self.show_ai_modal = false;
                        }
                    });
                });
            if !open {
                self.show_ai_modal = false;
            }
        }

        ctx.request_repaint();
    }
}

impl WorldForgeApp {
    fn undo_last_fill(&mut self) {
        if let Some(prev_fills) = self.fill_history.pop() {
            let mut spec = self.sim.spec.clone();
            spec.world.fills = prev_fills;
            if let Ok(rebuilt) = CpuSim3D::new(spec) {
                self.sim = rebuilt;
                self.status_msg = "Undid last fill edit.".into();
            }
        }
    }

    fn reset_world(&mut self) {
        let sector = self
            .igi_sector
            .get_or_insert_with(|| wf_core::igi_sector::IgiSectorMap::generate_temp_igi(20261224, 256, 256));
        let spec = build_igi_starter_spec(sector);
        self.json_buf = serde_json::to_string_pretty(&spec).unwrap_or_default();
        if let Ok(fresh) = CpuSim3D::new(spec) {
            self.sim = fresh;
            self.fill_history.clear();
            self.modal_error = None;
            self.fp_cam.yaw_rad = yaw_toward_core(&self.sim);
            self.fp_cam.pitch_rad = 0.0;
            self.status_msg = "Reset to Temp IGI Sector (256x256).".into();
        }
    }

    fn save_world(&mut self) {
        match serde_json::to_string_pretty(&self.sim.spec) {
            Ok(data) => match fs::write(&self.save_path, data) {
                Ok(_) => self.status_msg = format!("Saved to {}", self.save_path),
                Err(e) => self.status_msg = format!("Save error: {e}"),
            },
            Err(e) => self.status_msg = format!("Serialize error: {e}"),
        }
    }

    fn load_world(&mut self) {
        match fs::read_to_string(&self.save_path) {
            Ok(raw) => {
                let cleaned = normalize_multiline_paste(&raw);
                match serde_json::from_str::<WorldSpec3D>(&cleaned) {
                    Ok(spec) => match CpuSim3D::new(spec) {
                        Ok(sim) => {
                            self.json_buf =
                                serde_json::to_string_pretty(&sim.spec).unwrap_or_default();
                            self.sim = sim;
                            self.status_msg = format!("Loaded {}", self.save_path);
                        }
                        Err(e) => self.status_msg = format!("Validation error: {e}"),
                    },
                    Err(e) => self.status_msg = format!("Load parse error: {e}"),
                }
            }
            Err(e) => self.status_msg = format!("Read error: {e}"),
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1024.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native(
        "WorldForge 3D Engine",
        options,
        Box::new(|_cc| Ok(Box::new(WorldForgeApp::default()))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_quad_near_z_interpolates_crossing_edges() {
        let poly = [
            [-1.0, -1.0, 0.1],  // behind near_z = 0.25
            [1.0, -1.0, 0.1],   // behind near_z = 0.25
            [1.0, 1.0, 1.0],    // in front
            [-1.0, 1.0, 1.0],   // in front
        ];
        let clipped = clip_quad_near_z(&poly, 0.25);
        assert!(clipped.len() >= 3);
        assert!(clipped.iter().all(|p| p[2] >= 0.25 - 1e-5));
    }

    #[test]
    fn quad_is_backfacing_cam_detects_outward_vs_inward_winding() {
        // Outward-wound +Z quad in front of camera (eye at origin, looking +Z)
        let outward = [
            [-0.5, -0.5, 4.0],
            [0.5, -0.5, 4.0],
            [0.5, 0.5, 4.0],
            [-0.5, 0.5, 4.0],
        ];
        let inward = [outward[1], outward[0], outward[3], outward[2]];
        // Cross product (p1 - p0) x (p2 - p0) · center > 0 for this fixture's winding.
        assert!(quad_is_backfacing_cam(&outward));
        assert!(!quad_is_backfacing_cam(&inward));
    }
}




#[allow(dead_code)]

fn yaw_toward_core(sim: &CpuSim3D) -> f32 {
    let bc = sim.spec.world.bounds_chunks;
    let cs = sim.spec.world.chunk_size.max(1);
    let mid_x = (bc[0] * cs) as f32 * 0.5;
    let mid_z = (bc[2] * cs) as f32 * 0.5;
    let dx = mid_x - sim.player_pos[0];
    let dz = mid_z - sim.player_pos[2];
    dz.atan2(dx)
}

fn build_igi_starter_spec(sector: &wf_core::igi_sector::IgiSectorMap) -> WorldSpec3D {
    let mut spec = WorldSpec3D::starter();
    spec.meta.name = format!("IGI Sector {}x{}", sector.width, sector.depth);

    let cs = spec.world.chunk_size.max(1);
    let bc = [
        spec.world.bounds_chunks[0].max(6),
        spec.world.bounds_chunks[1].max(3),
        spec.world.bounds_chunks[2].max(6),
    ];
    spec.world.bounds_chunks = bc;
    let max_x = (bc[0] * cs).max(1);
    let max_y = (bc[1] * cs).max(1);
    let max_z = (bc[2] * cs).max(1);

    let mid_x = max_x / 2;
    let mid_z = max_z / 2;
    let half_w = (max_x / 3).max(10).min(mid_x - 2);
    let half_d = (max_z / 3).max(10).min(mid_z - 2);

    let x0 = (mid_x - half_w).max(1);
    let x1 = (mid_x + half_w).min(max_x - 2);
    let z0 = (mid_z - half_d).max(1);
    let z1 = (mid_z + half_d).min(max_z - 2);

    spec.world.fills.clear();

    // Outer grass terrain + inner tarmac compound apron
    spec.world.fills.push(FillBox3D {
        from: [0, 0, 0],
        to: [max_x - 1, 0, max_z - 1],
        material: 5,
    });
    spec.world.fills.push(FillBox3D {
        from: [x0, 0, z0],
        to: [x1, 0, z1],
        material: 1,
    });

    // Main approach road from south edge into compound gate
    let road_hw = 2;
    spec.world.fills.push(FillBox3D {
        from: [(mid_x - road_hw).max(0), 0, 0],
        to: [(mid_x + road_hw).min(max_x - 1), 0, z1],
        material: 1,
    });

    // Perimeter blast walls with south checkpoint opening
    let wall_h = 4.min(max_y - 1);
    let gate_half = 3;
    // North wall
    spec.world.fills.push(FillBox3D { from: [x0, 1, z1], to: [x1, wall_h, z1], material: 2 });
    // West & East walls
    spec.world.fills.push(FillBox3D { from: [x0, 1, z0], to: [x0, wall_h, z1], material: 2 });
    spec.world.fills.push(FillBox3D { from: [x1, 1, z0], to: [x1, wall_h, z1], material: 2 });
    // South wall split around gate
    if mid_x - gate_half > x0 {
        spec.world.fills.push(FillBox3D {
            from: [x0, 1, z0],
            to: [mid_x - gate_half - 1, wall_h, z0],
            material: 2,
        });
    }
    if mid_x + gate_half < x1 {
        spec.world.fills.push(FillBox3D {
            from: [mid_x + gate_half + 1, 1, z0],
            to: [x1, wall_h, z0],
            material: 2,
        });
    }

    // Gatehouse pillars + overhead gantry
    let gantry_h = (wall_h + 2).min(max_y - 1);
    for gx in [mid_x - gate_half, mid_x + gate_half] {
        spec.world.fills.push(FillBox3D { from: [gx, 1, z0], to: [gx, gantry_h, z0], material: 3 });
    }
    spec.world.fills.push(FillBox3D {
        from: [mid_x - gate_half, gantry_h, z0],
        to: [mid_x + gate_half, gantry_h, z0],
        material: 4,
    });

    // Corner guard towers
    let tower_h = (wall_h + 3).min(max_y - 1);
    for (tx, tz) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
        spec.world.fills.push(FillBox3D {
            from: [(tx - 1).max(0), 1, (tz - 1).max(0)],
            to: [(tx + 1).min(max_x - 1), tower_h, (tz + 1).min(max_z - 1)],
            material: 3,
        });
        spec.world.fills.push(FillBox3D {
            from: [(tx - 1).max(0), tower_h, (tz - 1).max(0)],
            to: [(tx + 1).min(max_x - 1), tower_h, (tz + 1).min(max_z - 1)],
            material: 4,
        });
    }

    // HQ / Radar Bunker (north-center)
    let hq_x0 = (mid_x - 5).max(x0 + 2);
    let hq_x1 = (mid_x + 5).min(x1 - 2);
    let hq_z0 = (z1 - 7).max(z0 + 4);
    let hq_z1 = (z1 - 2).min(z1 - 1);
    let hq_h = 5.min(max_y - 1);
    spec.world.fills.push(FillBox3D { from: [hq_x0, 1, hq_z0], to: [hq_x1, hq_h, hq_z1], material: 3 });
    spec.world.fills.push(FillBox3D {
        from: [(hq_x0 - 1).max(0), hq_h, (hq_z0 - 1).max(0)],
        to: [(hq_x1 + 1).min(max_x - 1), hq_h, (hq_z1 + 1).min(max_z - 1)],
        material: 4,
    });

    // Radar tower & cross-arms on HQ roof
    let mast_top = (hq_h + 6).min(max_y - 1);
    spec.world.fills.push(FillBox3D { from: [mid_x, 1, mid_z + 2], to: [mid_x, mast_top, mid_z + 2], material: 4 });
    if mast_top >= hq_h + 4 {
        spec.world.fills.push(FillBox3D {
            from: [(mid_x - 3).max(0), mast_top - 1, mid_z + 2],
            to: [(mid_x + 3).min(max_x - 1), mast_top - 1, mid_z + 2],
            material: 3,
        });
    }

    // Flanking warehouses (West & East)
    let wh_h = 4.min(max_y - 1);
    for (wx0, wx1) in [
        ((x0 + 2).min(mid_x - 6), (x0 + 7).min(mid_x - 4)),
        ((x1 - 7).max(mid_x + 4), (x1 - 2).max(mid_x + 6)),
    ] {
        let wz0 = (mid_z - 4).max(z0 + 2);
        let wz1 = (mid_z + 3).min(z1 - 2);
        spec.world.fills.push(FillBox3D { from: [wx0, 1, wz0], to: [wx1, wh_h, wz1], material: 2 });
        spec.world.fills.push(FillBox3D {
            from: [wx0, wh_h, wz0],
            to: [wx1, wh_h, wz1],
            material: 4,
        });
    }

    // Cover crates along courtyard lanes
    for (cx, cz) in [(mid_x - 4, z0 + 5), (mid_x + 4, z0 + 5), (mid_x - 3, mid_z - 1)] {
        spec.world.fills.push(FillBox3D { from: [cx, 1, cz], to: [cx + 1, 2.min(max_y - 1), cz + 1], material: 6 });
    }

    // Grounded outer-perimeter trees (kept outside walls & road)
    let trees = [
        (2, 4), (2, mid_z), (2, max_z - 5),
        (max_x - 4, 5), (max_x - 4, mid_z + 3), (max_x - 4, max_z - 4),
        (x0 - 2, z0 + 2), (x1 + 2, z0 + 2), (x0 - 2, z1 - 2), (x1 + 2, z1 - 2),
    ];
    for (tx, tz) in trees {
        if !(1..max_x - 2).contains(&tx) || !(1..max_z - 2).contains(&tz) {
            continue;
        }
        if (mid_x - 3..=mid_x + 3).contains(&tx) && tz <= z0 + 1 {
            continue;
        }
        let trunk_h = 4.min(max_y - 1);
        spec.world.fills.push(FillBox3D { from: [tx, 1, tz], to: [tx, trunk_h, tz], material: 6 });
        if trunk_h + 1 < max_y {
            spec.world.fills.push(FillBox3D {
                from: [(tx - 1).max(0), trunk_h, (tz - 1).max(0)],
                to: [(tx + 1).min(max_x - 1), trunk_h, (tz + 1).min(max_z - 1)],
                material: 5,
            });
            spec.world.fills.push(FillBox3D {
                from: [tx, (trunk_h + 1).min(max_y - 1), tz],
                to: [tx, (trunk_h + 1).min(max_y - 1), tz],
                material: 4,
            });
        }
    }

    // Spawn player right inside the south gate facing straight into the compound
    let spawn_pos = [mid_x as f32, 1.0, (z0 + 2).min(z1 - 2) as f32];
    if let Some(first_spawn) = spec.world.spawns.first_mut() {
        first_spawn.pos = spawn_pos;
    } else {
        spec.world.spawns.push(wf_core::Spawn3D {
            pos: spawn_pos,
            team: "alpha".into(),
        });
    }
    spec
}

#[allow(dead_code)]
fn igi_south_gate_spawn(sector: &wf_core::igi_sector::IgiSectorMap) -> [f32; 3] {
    let mid_x = (sector.width as f32) * 0.5;
    [mid_x, 1.75, -3.5]
}

fn paint_fp_pickup_markers(painter: &egui::Painter, markers: &[character_studio::PickupMarker]) {
    for marker in character_studio::sort_fp_pickup_markers(markers) {
        let pos = egui::pos2(marker.screen_pos[0], marker.screen_pos[1]);
        let radius = (10.0 / marker.view_depth.max(0.5)).clamp(3.0, 9.0);
        painter.circle_filled(pos, radius, egui::Color32::from_rgb(245, 210, 50));
        let _ = marker.id;
    }
}

fn draw_character_studio_panel(ctx: &egui::Context, studio: &mut character_studio::CharacterStudioState) {
    if !studio.open {
        return;
    }
    egui::SidePanel::right("character_studio_panel")
        .resizable(true)
        .default_width(300.0)
        .show(ctx, |ui| {
            ui.heading("Character Studio");
            ui.separator();

            ui.text_edit_singleline(&mut studio.spec.name);
            ui.text_edit_singleline(&mut studio.spec.archetype);
            ui.text_edit_singleline(&mut studio.spec.faction);

            ui.add(egui::Slider::new(&mut studio.spec.height_scale, 0.75..=1.35).text("Height"));
            ui.add(egui::Slider::new(&mut studio.spec.torso_width, 0.65..=1.55).text("Torso W"));
            ui.add(egui::Slider::new(&mut studio.spec.torso_depth, 0.65..=1.45).text("Torso D"));
            ui.add(egui::Slider::new(&mut studio.spec.shoulder_ratio, 0.75..=1.40).text("Shoulders"));
            ui.add(egui::Slider::new(&mut studio.spec.limb_length, 0.75..=1.30).text("Limbs"));
            ui.add(egui::Slider::new(&mut studio.spec.head_scale, 0.75..=1.25).text("Head"));

            ui.separator();
            ui.add(egui::Slider::new(&mut studio.npc_variance, 0.0..=1.0).text("NPC Variance"));
            ui.add(egui::Slider::new(&mut studio.npc_batch_count, 1..=16).text("Batch Size"));

            if ui.button("Randomize Similar").clicked() {
                studio.randomize_similar_npcs();
            }

            if !studio.generated_npcs.is_empty() {
                ui.label(format!("Generated: {}", studio.generated_npcs.len()));
                for (idx, npc) in studio.generated_npcs.iter().enumerate() {
                    let selected = studio.selected_npc == Some(idx);
                    if ui.selectable_label(selected, &npc.name).clicked() {
                        studio.selected_npc = Some(idx);
                        studio.spec = npc.clone();
                    }
                }
            }

            ui.separator();
            let json = studio.export_preset_json();
            if ui.button("Copy Preset JSON").clicked() {
                ctx.copy_text(json.clone());
            }
            ui.small(json);
        });
}
