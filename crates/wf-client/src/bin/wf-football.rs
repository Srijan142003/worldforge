use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use std::time::Instant;
use wf_core::SimInput3D;
use wf_football::{compute_pass_velocity, regulation_pitch_bounds, step_match_upgrade, switch_nearest_player, MatchUpgradeState, PassKind, VoxelFootballEngine};
use wf_render_wgpu::{build_frame_plan, ChunkConfig, RenderBackend};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CamMode {
    FcBroadcast,
    PesDynamic,
    FollowPlayer,
    BallCam,
}

impl CamMode {
    fn label(self) -> &'static str {
        match self {
            Self::FcBroadcast => "FC Broadcast",
            Self::PesDynamic => "PES Dynamic",
            Self::FollowPlayer => "Follow Player",
            Self::BallCam => "Ball Cam",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::FcBroadcast => Self::PesDynamic,
            Self::PesDynamic => Self::FollowPlayer,
            Self::FollowPlayer => Self::BallCam,
            Self::BallCam => Self::FcBroadcast,
        }
    }
}

#[derive(Clone, Copy)]
struct SquadMember {
    pos: [f32; 3],
    home: [f32; 3],
    yaw: f32,
    anim_phase: f32,
    is_home: bool,
    is_keeper: bool,
    jersey: Color32,
    trim: Color32,
    shorts: Color32,
    skin: Color32,
    hair: Color32,
}

struct FootballApp {
    engine: VoxelFootballEngine,
    last_tick: Instant,
    cam_mode: CamMode,
    yaw_offset: f32,
    pitch: f32,
    spin_input: f32,
    kick_charge: f32,
    status_msg: String,
    status_timer: f32,
    prev_total_goals: u32,
    squad: Vec<SquadMember>,
    ball_trail: Vec<[f32; 3]>,
    cam_eye: [f32; 3],
    cam_target: [f32; 3],
    cam_initialized: bool,
    render_backend: RenderBackend,
    chunk_cfg: ChunkConfig,
    active_chunks: usize,
    match_upgrade: MatchUpgradeState,
}

impl FootballApp {
    fn build_squad(engine: &VoxelFootballEngine) -> Vec<SquadMember> {
        let min_x = engine.pitch_min[0] as f32;
        let max_x = engine.pitch_max[0] as f32;
        let min_z = engine.pitch_min[1] as f32;
        let max_z = engine.pitch_max[1] as f32;
        let mid_x = (min_x + max_x) * 0.5;
        let mid_z = (min_z + max_z) * 0.5;

        let home_jersey = Color32::from_rgb(28, 122, 236);
        let home_trim = Color32::from_rgb(245, 250, 255);
        let home_shorts = Color32::from_rgb(236, 240, 246);
        let away_jersey = Color32::from_rgb(220, 48, 62);
        let away_trim = Color32::from_rgb(255, 212, 82);
        let away_shorts = Color32::from_rgb(26, 30, 38);
        let keeper_home = Color32::from_rgb(132, 226, 54);
        let keeper_away = Color32::from_rgb(252, 182, 34);

        let skins = [
            Color32::from_rgb(244, 200, 164),
            Color32::from_rgb(214, 164, 124),
            Color32::from_rgb(156, 106, 72),
            Color32::from_rgb(112, 72, 48),
        ];
        let hairs = [
            Color32::from_rgb(34, 28, 24),
            Color32::from_rgb(82, 54, 34),
            Color32::from_rgb(18, 18, 20),
            Color32::from_rgb(126, 86, 48),
        ];

        let mut list = Vec::new();
        let home_slots: [([f32; 3], bool); 5] = [
            ([mid_x, 1.0, mid_z + 6.0], false),
            ([mid_x - 16.0, 1.0, mid_z + 16.0], false),
            ([mid_x + 16.0, 1.0, mid_z + 16.0], false),
            ([mid_x - 12.0, 1.0, mid_z - 12.0], false),
            ([mid_x, 1.0, max_z - 4.0], true),
        ];
        for (i, (pos, is_keeper)) in home_slots.iter().enumerate() {
            list.push(SquadMember {
                pos: *pos,
                home: *pos,
                yaw: std::f32::consts::PI,
                anim_phase: i as f32 * 1.1,
                is_home: true,
                is_keeper: *is_keeper,
                jersey: if *is_keeper { keeper_home } else { home_jersey },
                trim: home_trim,
                shorts: home_shorts,
                skin: skins[i % skins.len()],
                hair: hairs[i % hairs.len()],
            });
        }

        let away_slots: [([f32; 3], bool); 5] = [
            ([mid_x, 1.0, mid_z - 10.0], false),
            ([mid_x - 15.0, 1.0, mid_z - 18.0], false),
            ([mid_x + 15.0, 1.0, mid_z - 18.0], false),
            ([mid_x + 12.0, 1.0, mid_z + 10.0], false),
            ([mid_x, 1.0, min_z + 4.0], true),
        ];
        for (i, (pos, is_keeper)) in away_slots.iter().enumerate() {
            list.push(SquadMember {
                pos: *pos,
                home: *pos,
                yaw: 0.0,
                anim_phase: i as f32 * 1.7 + 0.5,
                is_home: false,
                is_keeper: *is_keeper,
                jersey: if *is_keeper { keeper_away } else { away_jersey },
                trim: away_trim,
                shorts: away_shorts,
                skin: skins[(i + 1) % skins.len()],
                hair: hairs[(i + 2) % hairs.len()],
            });
        }
        list
    }

    fn squad_positions(&self) -> Vec<[f32; 3]> {
        if self.squad.is_empty() {
            return Vec::new();
        }
        self.squad.iter().map(|m| m.pos).collect()
    }

    fn new(render_backend: RenderBackend) -> Result<Self, String> {
        let engine = VoxelFootballEngine::new_default_pitch()?;
        let prev_total_goals = engine.state.home_score + engine.state.away_score;
        let squad = Self::build_squad(&engine);
        let ball_trail = vec![engine.state.ball.pos];
        Ok(Self {
            engine,
            last_tick: Instant::now(),
            cam_mode: CamMode::FcBroadcast,
            yaw_offset: 0.0,
            pitch: 0.36,
            spin_input: 4.5,
            kick_charge: 28.0,
            status_msg: "FC/PES Voxel Ready — WASD move, Shift dash, F/Space shoot, Q/E orbit, C cam".to_string(),
            status_timer: 4.0,
            prev_total_goals,
            squad,
            ball_trail,
            cam_eye: [0.0; 3],
            cam_target: [0.0; 3],
            cam_initialized: false,
            render_backend,
            chunk_cfg: ChunkConfig::from_env(),
            active_chunks: 0,
            match_upgrade: MatchUpgradeState::default(),
        })
    }

    fn reset_squad_positions(&mut self) {
        self.squad = Self::build_squad(&self.engine);
        self.ball_trail.clear();
        self.ball_trail.push(self.engine.state.ball.pos);
    }

    fn update_squad(&mut self, dt: f32) {
        let b = self.engine.state.ball.pos;
        let min_x = self.engine.pitch_min[0] as f32 + 1.5;
        let max_x = self.engine.pitch_max[0] as f32 - 1.5;
        let min_z = self.engine.pitch_min[1] as f32 + 1.5;
        let max_z = self.engine.pitch_max[1] as f32 - 1.5;
        let mid_x = (min_x + max_x) * 0.5;
        let gx0 = self.engine.goal_x_range.0 as f32 + 1.0;
        let gx1 = self.engine.goal_x_range.1 as f32 - 1.0;

        for (i, m) in self.squad.iter_mut().enumerate() {
            let prev = m.pos;
            if i == 0 {
                m.pos = self.engine.sim.player_pos;
            } else if m.is_keeper {
                let target_x = b[0].clamp(gx0, gx1);
                let target_z = if m.is_home {
                    self.engine.goal_z_home as f32 - 2.2
                } else {
                    self.engine.goal_z_away as f32 + 2.2
                };
                m.pos[0] += (target_x - m.pos[0]) * (dt * 4.5).min(1.0);
                m.pos[2] += (target_z - m.pos[2]) * (dt * 4.5).min(1.0);
            } else {
                let pull = if m.is_home { 0.22 } else { 0.28 };
                let tx = (m.home[0] * (1.0 - pull) + b[0] * pull).clamp(min_x, max_x);
                let tz = (m.home[2] * (1.0 - pull) + b[2] * pull).clamp(min_z, max_z);
                let dx = tx - m.pos[0];
                let dz = tz - m.pos[2];
                let dist = dx.hypot(dz);
                let speed = if m.is_home { 7.5 } else { 6.2 };
                if dist > 0.35 {
                    let step = (speed * dt).min(dist);
                    m.pos[0] += (dx / dist) * step;
                    m.pos[2] += (dz / dist) * step;
                }
            }

            let bdx = self.engine.state.ball.pos[0] - m.pos[0];
            let bdz = self.engine.state.ball.pos[2] - m.pos[2];
            let bdist = bdx.hypot(bdz);
            if i > 0 && bdist < 1.65 && self.engine.state.ball.pos[1] < 3.4 {
                let nx = if bdist > 1e-4 { bdx / bdist } else { 0.0 };
                let nz = if bdist > 1e-4 { bdz / bdist } else { if m.is_home { -1.0 } else { 1.0 } };
                let power = if m.is_keeper { 18.0 } else { 9.5 };
                self.engine.state.ball.vel[0] = nx * power + (mid_x - m.pos[0]) * 0.08;
                self.engine.state.ball.vel[2] = nz * power;
                self.engine.state.ball.vel[1] = self.engine.state.ball.vel[1].max(3.2);
            }

            let vx = m.pos[0] - prev[0];
            let vz = m.pos[2] - prev[2];
            let speed = vx.hypot(vz) / dt.max(1e-4);
            if speed > 0.4 {
                m.yaw = vx.atan2(vz);
                m.anim_phase += dt * (4.2 + speed * 0.85);
            } else {
                m.anim_phase *= 0.92;
            }
            m.pos[1] = 1.0;
        }
    }

    fn desired_camera(&self) -> ([f32; 3], [f32; 3], f32) {
        let p = self.engine.sim.player_pos;
        let b = self.engine.state.ball.pos;
        let min_x = self.engine.pitch_min[0] as f32;
        let max_x = self.engine.pitch_max[0] as f32;
        let min_z = self.engine.pitch_min[1] as f32;
        let max_z = self.engine.pitch_max[1] as f32;
        let mid_x = (min_x + max_x) * 0.5;
        let mid_z = (min_z + max_z) * 0.5;

        match self.cam_mode {
            CamMode::FcBroadcast => {
                // Lengthwise TV rail: slides along Z with the ball and looks across X
                let track_z = (b[2] * 0.72 + mid_z * 0.28).clamp(min_z + 14.0, max_z - 14.0);
                let aim_z = (b[2] * 0.85 + mid_z * 0.15).clamp(min_z + 8.0, max_z - 8.0);
                let target = [mid_x - 3.0, 1.5, aim_z];
                let rail_x = max_x + 34.0 + self.yaw_offset * 18.0;
                let eye = [
                    rail_x,
                    22.0 + self.pitch * 12.0,
                    track_z + 10.0,
                ];
                (eye, target, 45.0_f32.to_radians())
            }
            CamMode::PesDynamic => {
                // Closer lengthwise broadcast with subtle attack-axis lead
                let track_z = (b[2] * 0.80 + p[2] * 0.20).clamp(min_z + 10.0, max_z - 10.0);
                let target = [mid_x, 1.6, (b[2] - 8.0).clamp(min_z + 6.0, max_z - 6.0)];
                let eye = [
                    max_x + 24.0 + self.yaw_offset * 16.0,
                    14.5 + self.pitch * 8.0,
                    track_z + 14.0,
                ];
                (eye, target, 48.0_f32.to_radians())
            }
            CamMode::FollowPlayer => {
                // Lengthwise tactical shoulder view clamped outside near-wall clipping
                let track_z = (p[2] + 16.0).clamp(min_z + 14.0, max_z + 6.0);
                let rail_x = (p[0] + 22.0 + self.yaw_offset * 14.0).clamp(max_x + 8.0, max_x + 34.0);
                let eye = [
                    rail_x,
                    (p[1] + 15.0 + self.pitch * 6.0).max(15.5),
                    track_z,
                ];
                let target = [
                    mid_x + (b[0] - mid_x) * 0.35,
                    1.7,
                    (b[2] * 0.75 + p[2] * 0.25).clamp(min_z + 6.0, max_z - 6.0),
                ];
                (eye, target, 48.0_f32.to_radians())
            }
            CamMode::BallCam => {
                // High lengthwise tracking camera locked onto the ball's Z coordinate
                let z_cam = (b[2] + 6.0).clamp(min_z + 10.0, max_z - 10.0);
                let eye = [max_x + 30.0 + self.yaw_offset * 14.0, 18.5, z_cam];
                let target = [b[0], b[1] + 0.8, b[2]];
                (eye, target, 46.0_f32.to_radians())
            }
        }
    }

    fn camera_pose(&mut self, dt: f32) -> ([f32; 3], [f32; 3], f32) {
        let (desired_eye, desired_target, fov_y) = self.desired_camera();
        if !self.cam_initialized {
            self.cam_eye = desired_eye;
            self.cam_target = desired_target;
            self.cam_initialized = true;
        } else {
            let alpha = (dt * 10.0).min(1.0);
            for i in 0..3 {
                self.cam_eye[i] += (desired_eye[i] - self.cam_eye[i]) * alpha;
                self.cam_target[i] += (desired_target[i] - self.cam_target[i]) * alpha;
            }
        }
        (self.cam_eye, self.cam_target, fov_y)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RenderPass {
    Turf = 0,
    Props = 1,
    Characters = 2,
    Ball = 3,
    Translucent = 4,
}

#[derive(Clone)]
struct Face3D {
    pts: Vec<[f32; 3]>,
    color: Color32,
    depth: f32,
    stroke_alpha: u8,
    pass: RenderPass,
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}

fn shade(base: Color32, factor: f32) -> Color32 {
    let f = factor.clamp(0.35, 1.25);
    Color32::from_rgba_unmultiplied(
        ((base.r() as f32) * f).min(255.0) as u8,
        ((base.g() as f32) * f).min(255.0) as u8,
        ((base.b() as f32) * f).min(255.0) as u8,
        base.a(),
    )
}

fn push_box_faces_pass(
    faces: &mut Vec<Face3D>,
    min: [f32; 3],
    max: [f32; 3],
    color: Color32,
    eye: [f32; 3],
    light_dir: [f32; 3],
    stroke_alpha: u8,
    pass: RenderPass,
) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let quads: [([[f32; 3]; 4], [f32; 3]); 6] = [
        ([[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], [0.0, 1.0, 0.0]),
        ([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0]),
        ([[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], [0.0, 0.0, -1.0]),
        ([[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], [1.0, 0.0, 0.0]),
        ([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [-1.0, 0.0, 0.0]),
        ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]),
    ];

    for (pts, n) in quads {
        let center = [
            (pts[0][0] + pts[2][0]) * 0.5,
            (pts[0][1] + pts[2][1]) * 0.5,
            (pts[0][2] + pts[2][2]) * 0.5,
        ];
        if dot3(n, sub3(eye, center)) <= 0.0 {
            continue;
        }
        let ndl = dot3(n, light_dir).max(0.0);
        let depth = (center[0] - eye[0]).powi(2)
            + (center[1] - eye[1]).powi(2)
            + (center[2] - eye[2]).powi(2);
        faces.push(Face3D {
            pts: pts.to_vec(),
            color: shade(color, 0.56 + ndl * 0.56),
            depth,
            stroke_alpha,
            pass,
        });
    }
}

fn push_box_faces_ex(
    faces: &mut Vec<Face3D>,
    min: [f32; 3],
    max: [f32; 3],
    color: Color32,
    eye: [f32; 3],
    light_dir: [f32; 3],
    stroke_alpha: u8,
) {
    push_box_faces_pass(faces, min, max, color, eye, light_dir, stroke_alpha, RenderPass::Props);
}

fn push_box_faces(
    faces: &mut Vec<Face3D>,
    min: [f32; 3],
    max: [f32; 3],
    color: Color32,
    eye: [f32; 3],
    light_dir: [f32; 3],
) {
    push_box_faces_ex(faces, min, max, color, eye, light_dir, 0);
}

fn push_oriented_part_ex(
    faces: &mut Vec<Face3D>,
    center: [f32; 3],
    half_ext: [f32; 3],
    yaw: f32,
    pitch: f32,
    color: Color32,
    eye: [f32; 3],
    light_dir: [f32; 3],
    stroke_alpha: u8,
) {
    let cy = yaw.cos();
    let sy = yaw.sin();
    let cp = pitch.cos();
    let sp = pitch.sin();

    let rot = |lx: f32, ly: f32, lz: f32| -> [f32; 3] {
        let py = ly * cp - lz * sp;
        let pz = ly * sp + lz * cp;
        let rx = lx * cy + pz * sy;
        let rz = -lx * sy + pz * cy;
        [center[0] + rx, center[1] + py, center[2] + rz]
    };

    let [hx, hy, hz] = half_ext;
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

    let quads: [([usize; 4], [f32; 3]); 6] = [
        ([3, 2, 6, 7], [0.0, 1.0, 0.0]),
        ([4, 5, 6, 7], [sy * cp, sp, cy * cp]),
        ([1, 0, 3, 2], [-sy * cp, -sp, -cy * cp]),
        ([5, 1, 2, 6], [cy, 0.0, -sy]),
        ([0, 4, 7, 3], [-cy, 0.0, sy]),
        ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
    ];

    for (idx, n) in quads {
        let pts = [corners[idx[0]], corners[idx[1]], corners[idx[2]], corners[idx[3]]];
        let fc = [
            (pts[0][0] + pts[2][0]) * 0.5,
            (pts[0][1] + pts[2][1]) * 0.5,
            (pts[0][2] + pts[2][2]) * 0.5,
        ];
        if dot3(n, sub3(eye, fc)) <= 0.0 {
            continue;
        }
        let ndl = dot3(n, light_dir).max(0.0);
        let depth = (fc[0] - eye[0]).powi(2)
            + (fc[1] - eye[1]).powi(2)
            + (fc[2] - eye[2]).powi(2);
        faces.push(Face3D {
            pts: pts.to_vec(),
            color: shade(color, 0.58 + ndl * 0.56),
            depth,
            stroke_alpha,
            pass: RenderPass::Characters,
        });
    }
}

fn push_oriented_part(
    faces: &mut Vec<Face3D>,
    center: [f32; 3],
    half_ext: [f32; 3],
    yaw: f32,
    pitch: f32,
    color: Color32,
    eye: [f32; 3],
    light_dir: [f32; 3],
) {
    push_oriented_part_ex(faces, center, half_ext, yaw, pitch, color, eye, light_dir, 0);
}

fn push_roblox_character(
    faces: &mut Vec<Face3D>,
    m: &SquadMember,
    is_captain: bool,
    eye: [f32; 3],
    light_dir: [f32; 3],
) {
    let base_y = m.pos[1];
    let swing = m.anim_phase.sin() * 0.62;
    let scale = if m.is_keeper { 1.38 } else { 1.34 };
    let outline = 0;

    push_box_faces(
        faces,
        [m.pos[0] - 0.85 * scale, 1.02, m.pos[2] - 0.85 * scale],
        [m.pos[0] + 0.85 * scale, 1.09, m.pos[2] + 0.85 * scale],
        Color32::from_rgba_unmultiplied(10, 18, 12, 145),
        eye,
        light_dir,
    );

    if is_captain {
        push_box_faces(
            faces,
            [m.pos[0] - 1.15 * scale, 1.06, m.pos[2] - 1.15 * scale],
            [m.pos[0] + 1.15 * scale, 1.17, m.pos[2] + 1.15 * scale],
            Color32::from_rgb(255, 224, 64),
            eye,
            light_dir,
        );
    }

    let cy = m.yaw.cos();
    let sy = m.yaw.sin();

    let leg_offset = 0.26 * scale;
    for (side, pitch) in [(-1.0_f32, swing), (1.0_f32, -swing)] {
        let lx = side * leg_offset;
        let wx = m.pos[0] + lx * cy;
        let wz = m.pos[2] - lx * sy;
        push_oriented_part_ex(
            faces,
            [wx, base_y + 0.56 * scale, wz],
            [0.22 * scale, 0.22 * scale, 0.24 * scale],
            m.yaw,
            pitch,
            m.shorts,
            eye,
            light_dir,
            outline,
        );
        push_oriented_part_ex(
            faces,
            [wx, base_y + 0.28 * scale, wz],
            [0.20 * scale, 0.20 * scale, 0.22 * scale],
            m.yaw,
            pitch * 0.7,
            m.trim,
            eye,
            light_dir,
            outline,
        );
        push_oriented_part_ex(
            faces,
            [wx + sy * pitch * 0.35 * scale, base_y + 0.10 * scale, wz + cy * pitch * 0.35 * scale],
            [0.23 * scale, 0.12 * scale, 0.32 * scale],
            m.yaw,
            pitch * 0.5,
            Color32::from_rgb(28, 32, 42),
            eye,
            light_dir,
            outline,
        );
    }

    push_oriented_part_ex(
        faces,
        [m.pos[0], base_y + 1.46 * scale, m.pos[2]],
        [0.52 * scale, 0.54 * scale, 0.30 * scale],
        m.yaw,
        0.0,
        m.jersey,
        eye,
        light_dir,
        outline,
    );
    push_oriented_part(
        faces,
        [m.pos[0] + sy * 0.28 * scale, base_y + 1.48 * scale, m.pos[2] + cy * 0.28 * scale],
        [0.14 * scale, 0.46 * scale, 0.06 * scale],
        m.yaw,
        0.0,
        m.trim,
        eye,
        light_dir,
    );

    let arm_offset = 0.74 * scale;
    for (side, pitch) in [(-1.0_f32, -swing * 0.85), (1.0_f32, swing * 0.85)] {
        let ax = side * arm_offset;
        let wx = m.pos[0] + ax * cy;
        let wz = m.pos[2] - ax * sy;
        push_oriented_part_ex(
            faces,
            [wx, base_y + 1.48 * scale, wz],
            [0.20 * scale, 0.46 * scale, 0.22 * scale],
            m.yaw,
            pitch,
            m.skin,
            eye,
            light_dir,
            outline,
        );
        if m.is_keeper {
            push_oriented_part(
                faces,
                [wx, base_y + 1.04 * scale, wz],
                [0.23 * scale, 0.14 * scale, 0.25 * scale],
                m.yaw,
                pitch,
                Color32::from_rgb(245, 250, 255),
                eye,
                light_dir,
            );
        }
    }

    push_oriented_part_ex(
        faces,
        [m.pos[0], base_y + 2.38 * scale, m.pos[2]],
        [0.42 * scale, 0.42 * scale, 0.42 * scale],
        m.yaw,
        0.0,
        m.skin,
        eye,
        light_dir,
        outline,
    );
    push_oriented_part(
        faces,
        [m.pos[0] - sy * 0.05 * scale, base_y + 2.74 * scale, m.pos[2] - cy * 0.05 * scale],
        [0.44 * scale, 0.15 * scale, 0.44 * scale],
        m.yaw,
        0.0,
        m.hair,
        eye,
        light_dir,
    );
    push_oriented_part(
        faces,
        [m.pos[0] + sy * 0.40 * scale, base_y + 2.42 * scale, m.pos[2] + cy * 0.40 * scale],
        [0.32 * scale, 0.10 * scale, 0.06 * scale],
        m.yaw,
        0.0,
        Color32::from_rgb(22, 26, 34),
        eye,
        light_dir,
    );
}

fn push_voxel_ball(
    faces: &mut Vec<Face3D>,
    pos: [f32; 3],
    radius: f32,
    spin_phase: f32,
    eye: [f32; 3],
    light_dir: [f32; 3],
) {
    let r = radius * 1.75;
    push_box_faces_pass(
        faces,
        [pos[0] - r * 1.05, 1.02, pos[2] - r * 1.05],
        [pos[0] + r * 1.05, 1.09, pos[2] + r * 1.05],
        Color32::from_rgba_unmultiplied(10, 16, 12, 165),
        eye,
        light_dir,
        0,
        RenderPass::Translucent,
    );

    let rings = 10_usize;
    let sectors = 16_usize;
    let cy_spin = spin_phase.cos();
    let sy_spin = spin_phase.sin();

    let rot_spin = |v: [f32; 3]| -> [f32; 3] {
        [
            v[0] * cy_spin + v[2] * sy_spin,
            v[1],
            -v[0] * sy_spin + v[2] * cy_spin,
        ]
    };

    for i in 0..rings {
        let t0 = i as f32 / rings as f32;
        let t1 = (i + 1) as f32 / rings as f32;
        let phi0 = (t0 - 0.5) * std::f32::consts::PI;
        let phi1 = (t1 - 0.5) * std::f32::consts::PI;
        let (y0, r0) = (phi0.sin(), phi0.cos());
        let (y1, r1) = (phi1.sin(), phi1.cos());

        for j in 0..sectors {
            let th0 = (j as f32 / sectors as f32) * std::f32::consts::TAU;
            let th1 = ((j + 1) as f32 / sectors as f32) * std::f32::consts::TAU;

            let n00 = rot_spin([r0 * th0.cos(), y0, r0 * th0.sin()]);
            let n10 = rot_spin([r0 * th1.cos(), y0, r0 * th1.sin()]);
            let n11 = rot_spin([r1 * th1.cos(), y1, r1 * th1.sin()]);
            let n01 = rot_spin([r1 * th0.cos(), y1, r1 * th0.sin()]);

            let center_n = norm3([
                (n00[0] + n10[0] + n11[0] + n01[0]) * 0.25,
                (n00[1] + n10[1] + n11[1] + n01[1]) * 0.25,
                (n00[2] + n10[2] + n11[2] + n01[2]) * 0.25,
            ]);
            let world_center = [
                pos[0] + center_n[0] * r,
                pos[1] + center_n[1] * r,
                pos[2] + center_n[2] * r,
            ];
            if dot3(center_n, sub3(eye, world_center)) <= 0.0 {
                continue;
            }

            let is_patch = ((i + j / 2) % 4 == 0 && i > 0 && i < rings - 1)
                || (i == 0 && j % 4 == 0)
                || (i == rings - 1 && j % 4 == 2);
            let base = if is_patch {
                Color32::from_rgb(26, 30, 38)
            } else {
                Color32::from_rgb(248, 251, 255)
            };
            let ndl = dot3(center_n, light_dir).max(0.0);
            let depth = (world_center[0] - eye[0]).powi(2)
                + (world_center[1] - eye[1]).powi(2)
                + (world_center[2] - eye[2]).powi(2);

            let pts = vec![
                [pos[0] + n00[0] * r, pos[1] + n00[1] * r, pos[2] + n00[2] * r],
                [pos[0] + n10[0] * r, pos[1] + n10[1] * r, pos[2] + n10[2] * r],
                [pos[0] + n11[0] * r, pos[1] + n11[1] * r, pos[2] + n11[2] * r],
                [pos[0] + n01[0] * r, pos[1] + n01[1] * r, pos[2] + n01[2] * r],
            ];
            faces.push(Face3D {
                pts,
                color: shade(base, 0.45 + ndl * 0.72),
                depth,
                stroke_alpha: 0,
                pass: RenderPass::Ball,
            });
        }
    }
}

fn project_point(
    p: [f32; 3],
    eye: [f32; 3],
    forward: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    rect: Rect,
    fov_y: f32,
) -> Option<(Pos2, f32)> {
    let rel = sub3(p, eye);
    let cz = dot3(rel, forward);
    if cz <= 0.4 {
        return None;
    }
    let cx = dot3(rel, right);
    let cy = dot3(rel, up);
    let scale = (rect.height() * 0.5) / (fov_y * 0.5).tan();
    let sx = rect.center().x + (cx / cz) * scale;
    let sy = rect.center().y - (cy / cz) * scale;
    Some((Pos2::new(sx, sy), cz))
}

impl eframe::App for FootballApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;

        let mut move_xz = [0.0_f32; 2];
        let mut jump = false;
        let mut sprint = false;
        let mut kick_pressed = false;
        let mut reset_pressed = false;
        let mut cam_toggle = false;

        ctx.input(|i| {
            if i.key_down(egui::Key::W) || i.key_down(egui::Key::ArrowUp) {
                move_xz[1] -= 1.0;
            }
            if i.key_down(egui::Key::S) || i.key_down(egui::Key::ArrowDown) {
                move_xz[1] += 1.0;
            }
            if i.key_down(egui::Key::A) || i.key_down(egui::Key::ArrowLeft) {
                move_xz[0] -= 1.0;
            }
            if i.key_down(egui::Key::D) || i.key_down(egui::Key::ArrowRight) {
                move_xz[0] += 1.0;
            }
            jump = i.key_pressed(egui::Key::Space);
            sprint = i.modifiers.shift;
            kick_pressed = i.key_down(egui::Key::F) || i.key_down(egui::Key::Enter);
            reset_pressed = i.key_pressed(egui::Key::R);
            cam_toggle = i.key_pressed(egui::Key::C);
            if i.key_down(egui::Key::Q) {
                self.yaw_offset -= 1.5 * dt;
            }
            if i.key_down(egui::Key::E) {
                self.yaw_offset += 1.5 * dt;
            }
        });

        if cam_toggle {
            self.cam_mode = self.cam_mode.next();
            self.status_msg = format!("Camera: {}", self.cam_mode.label());
            self.status_timer = 2.0;
        }
        if reset_pressed {
            self.engine.reset_kickoff();
            self.reset_squad_positions();
            self.status_msg = "Kickoff reset".to_string();
            self.status_timer = 2.0;
        }

        let len = move_xz[0].hypot(move_xz[1]);
        if len > 1e-4 {
            move_xz[0] /= len;
            move_xz[1] /= len;
        }

        let mut input = SimInput3D::default();
        input.move_xz = move_xz;
        input.jump = jump;
        input.dash = sprint;

        let kick_power = if kick_pressed {
            Some(self.kick_charge)
        } else if jump {
            let d = (self.engine.state.ball.pos[0] - self.engine.sim.player_pos[0])
                .hypot(self.engine.state.ball.pos[2] - self.engine.sim.player_pos[2]);
            if d < 2.8 { Some(self.kick_charge) } else { None }
        } else {
            None
        };

        if kick_power.is_some() {
            let b = self.engine.state.ball.pos;
            let p = self.engine.sim.player_pos;
            let dist = (b[0] - p[0]).hypot(b[2] - p[2]);
            if dist < 3.0 {
                let target_x = 64.0 + self.spin_input * 1.4;
                let target_z = self.engine.goal_z_away as f32;
                self.engine.kick_ball(
                    [target_x - b[0], target_z - b[2]],
                    self.kick_charge,
                    (self.kick_charge * 0.24).clamp(2.5, 7.5),
                    self.spin_input,
                );
                self.status_msg = format!("Magnus shot! power={:.0} spin={:+.1}", self.kick_charge, self.spin_input);
                self.status_timer = 2.0;
            }
        }

        self.engine.step(dt, input, kick_power);
        self.update_squad(dt);

        let bpos = self.engine.state.ball.pos;
        let bvel = self.engine.state.ball.vel;
        let speed_sq = bvel[0] * bvel[0] + bvel[1] * bvel[1] + bvel[2] * bvel[2];
        if speed_sq > 12.0 {
            if self.ball_trail.last().map_or(true, |last| {
                let dx = last[0] - bpos[0];
                let dy = last[1] - bpos[1];
                let dz = last[2] - bpos[2];
                dx * dx + dy * dy + dz * dz > 0.75
            }) {
                self.ball_trail.push(bpos);
                if self.ball_trail.len() > 8 {
                    self.ball_trail.remove(0);
                }
            }
        } else if self.ball_trail.len() > 1 {
            self.ball_trail.remove(0);
        }

        let total_goals = self.engine.state.home_score + self.engine.state.away_score;
        if total_goals > self.prev_total_goals {
            self.prev_total_goals = total_goals;
            self.reset_squad_positions();
            self.status_msg = format!(
                "GOAL! Score {}-{}",
                self.engine.state.home_score, self.engine.state.away_score
            );
            self.status_timer = 3.5;
        }
        if self.status_timer > 0.0 {
            self.status_timer = (self.status_timer - dt).max(0.0);
        }

        egui::TopBottomPanel::top("hud_top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("WorldForge FC Voxel");
                ui.separator();
                ui.colored_label(Color32::from_rgb(80, 180, 255), format!("HOME {}", self.engine.state.home_score));
                ui.label("-");
                ui.colored_label(Color32::from_rgb(245, 95, 105), format!("{} AWAY", self.engine.state.away_score));
                ui.separator();
                ui.label(format!("Clock: {:.1}s", self.engine.state.clock_sec));
                ui.label(format!("GPU Plan: {} ({} ch)", self.render_backend.label(), self.active_chunks));
                let (pmin, pmax) = regulation_pitch_bounds();
                let pitch_w = (pmax[0] - pmin[0]) as i32;
                let pitch_d = (pmax[2] - pmin[2]) as i32;
                let stam = self.match_upgrade.stamina.get(self.match_upgrade.controlled_idx).copied().unwrap_or(100.0);
                ui.label(format!("Pitch: {}x{}m | {:?} | Stamina: {:.0}% | Event: {}", pitch_w, pitch_d, self.match_upgrade.phase, stam, self.match_upgrade.last_event));
                if ui.button("Switch (Tab)").clicked() {
                    let pts: Vec<[f32; 3]> = self.squad_positions();
                    self.match_upgrade.controlled_idx = switch_nearest_player(&pts, self.engine.state.ball.pos, Some(0));
                }
                if ui.button("Pass (X)").clicked() {
                    let b = self.engine.state.ball.pos;
                    let p = self.squad_positions().get(self.match_upgrade.controlled_idx).copied().unwrap_or(b);
                    self.engine.state.ball.vel = compute_pass_velocity(p, [b[0] + 12.0, b[1], b[2]], PassKind::Ground, 24.0_f32);
                }
                if ui.button("Through (Q)").clicked() {
                    let b = self.engine.state.ball.pos;
                    let p = self.squad_positions().get(self.match_upgrade.controlled_idx).copied().unwrap_or(b);
                    self.engine.state.ball.vel = compute_pass_velocity(p, [b[0] + 20.0, b[1], b[2]], PassKind::Through, 24.0_f32);
                }
                ui.separator();
                if ui.button(format!("Cam: {} (C)", self.cam_mode.label())).clicked() {
                    self.cam_mode = self.cam_mode.next();
                }
                ui.add(egui::Slider::new(&mut self.kick_charge, 14.0..=36.0).text("Power"));
                ui.add(egui::Slider::new(&mut self.spin_input, -10.0..=10.0).text("Spin"));
                if ui.button("Reset (R)").clicked() {
                    self.engine.reset_kickoff();
                    self.reset_squad_positions();
                }
            });
        });

        egui::TopBottomPanel::bottom("hud_bottom").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("WASD: Move  |  Shift: Dash  |  F / Space near ball: Magnus Shot  |  Q/E: Orbit  |  C: FC/PES Cam  |  R: Reset");
                if self.status_timer > 0.0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.colored_label(Color32::from_rgb(130, 240, 160), &self.status_msg);
                    });
                }
            });
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(16, 26, 46)))
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                let painter = ui.painter_at(rect);

                let (eye, target, fov_y) = self.camera_pose(dt);
                let identity = [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ];
                let plan = build_frame_plan(self.render_backend, target, self.chunk_cfg, identity);
                self.active_chunks = plan.chunks.len();
                let pts: Vec<[f32; 3]> = self.squad_positions();
                let sprint = [ctx.input(|i| i.modifiers.shift); 10];
                step_match_upgrade(&mut self.match_upgrade, self.engine.state.clock_sec, self.engine.state.ball.pos, &pts, sprint, dt);
                if !self.squad.is_empty() {
                    let mut ai_pts: Vec<[f32; 3]> = self.squad.iter().map(|m| m.pos).collect();
                    if let Some(ev) = wf_football::step_opponent_ai(
                        &mut ai_pts,
                        self.engine.state.ball.pos,
                        &mut self.engine.state.ball.vel,
                        dt,
                    ) {
                        self.match_upgrade.last_event = ev;
                    }
                    for (m, pos) in self.squad.iter_mut().zip(ai_pts.into_iter()) {
                        m.pos = pos;
                    }
                }
                let forward = norm3(sub3(target, eye));
                let right = norm3(cross3(forward, [0.0, 1.0, 0.0]));
                let up = cross3(right, forward);
                let light_dir = norm3([0.45, 0.82, 0.35]);

                let mut faces: Vec<Face3D> = Vec::with_capacity(1400);

                let min_x = self.engine.pitch_min[0];
                let max_x = self.engine.pitch_max[0];
                let min_z = self.engine.pitch_min[1];
                let max_z = self.engine.pitch_max[1];
                let mid_x = (min_x + max_x) as f32 * 0.5;
                let mid_z = (min_z + max_z) as f32 * 0.5;

                let stripe_step = 8;
                let mut z = min_z;
                let mut idx = 0;
                while z < max_z {
                    let z_end = (z + stripe_step).min(max_z);
                    let turf_col = if idx % 2 == 0 {
                        Color32::from_rgb(42, 138, 60)
                    } else {
                        Color32::from_rgb(56, 158, 72)
                    };
                    push_box_faces_pass(
                        &mut faces,
                        [min_x as f32, 0.0, z as f32],
                        [max_x as f32, 1.0, z_end as f32],
                        turf_col,
                        eye,
                        light_dir,
                        0,
                        RenderPass::Turf,
                    );
                    z = z_end;
                    idx += 1;
                }

                let line_col = Color32::from_rgb(236, 244, 240);
                push_box_faces(&mut faces, [min_x as f32, 1.01, mid_z - 0.35], [max_x as f32, 1.07, mid_z + 0.35], line_col, eye, light_dir);
                push_box_faces(&mut faces, [mid_x - 8.5, 1.01, mid_z - 8.5], [mid_x + 8.5, 1.07, mid_z - 7.7], line_col, eye, light_dir);
                push_box_faces(&mut faces, [mid_x - 8.5, 1.01, mid_z + 7.7], [mid_x + 8.5, 1.07, mid_z + 8.5], line_col, eye, light_dir);
                let gx0 = self.engine.goal_x_range.0 as f32;
                let gx1 = self.engine.goal_x_range.1 as f32;
                push_box_faces(&mut faces, [gx0 - 9.0, 1.01, min_z as f32 + 13.0], [gx1 + 9.0, 1.07, min_z as f32 + 13.8], line_col, eye, light_dir);
                push_box_faces(&mut faces, [gx0 - 9.0, 1.01, max_z as f32 - 13.8], [gx1 + 9.0, 1.07, max_z as f32 - 13.0], line_col, eye, light_dir);
                for (fx, fz) in [
                    (min_x as f32, min_z as f32),
                    (max_x as f32, min_z as f32),
                    (min_x as f32, max_z as f32),
                    (max_x as f32, max_z as f32),
                ] {
                    push_box_faces(&mut faces, [fx - 0.25, 1.0, fz - 0.25], [fx + 0.25, 4.4, fz + 0.25], Color32::from_rgb(252, 206, 48), eye, light_dir);
                }

                let wall_col = Color32::from_rgb(138, 150, 168);
                push_box_faces(&mut faces, [(min_x - 1) as f32, 1.0, (min_z - 1) as f32], [(max_x + 1) as f32, 2.7, min_z as f32], wall_col, eye, light_dir);
                push_box_faces(&mut faces, [(min_x - 1) as f32, 1.0, max_z as f32], [(max_x + 1) as f32, 2.7, (max_z + 1) as f32], wall_col, eye, light_dir);
                push_box_faces(&mut faces, [(min_x - 1) as f32, 1.0, min_z as f32], [min_x as f32, 2.5, max_z as f32], wall_col, eye, light_dir);
                push_box_faces(&mut faces, [max_x as f32, 1.0, min_z as f32], [(max_x + 1) as f32, 2.5, max_z as f32], wall_col, eye, light_dir);

                let led_palette = [
                    Color32::from_rgb(38, 128, 232),
                    Color32::from_rgb(225, 58, 72),
                    Color32::from_rgb(245, 198, 48),
                    Color32::from_rgb(32, 182, 128),
                ];
                let mut lx = min_x + 2;
                let mut li = 0;
                while lx < max_x - 2 {
                    let lx_end = (lx + 10).min(max_x - 2);
                    let col = led_palette[li % led_palette.len()];
                    push_box_faces(&mut faces, [lx as f32, 1.45, (min_z as f32 - 1.15)], [lx_end as f32, 2.35, (min_z as f32 - 0.9)], col, eye, light_dir);
                    push_box_faces(&mut faces, [lx as f32, 1.45, (max_z as f32 + 0.9)], [lx_end as f32, 2.35, (max_z as f32 + 1.15)], col, eye, light_dir);
                    lx = lx_end;
                    li += 1;
                }

                let tower_col = Color32::from_rgb(198, 208, 224);
                let lamp_col = Color32::from_rgb(245, 250, 255);
                for (tx, tz) in [
                    (min_x as f32 - 3.5, min_z as f32 - 3.5),
                    (max_x as f32 + 3.5, min_z as f32 - 3.5),
                    (min_x as f32 - 3.5, max_z as f32 + 3.5),
                    (max_x as f32 + 3.5, max_z as f32 + 3.5),
                ] {
                    push_box_faces(&mut faces, [tx - 1.1, 1.0, tz - 1.1], [tx + 1.1, 18.0, tz + 1.1], tower_col, eye, light_dir);
                    push_box_faces(&mut faces, [tx - 2.8, 17.5, tz - 2.0], [tx + 2.8, 20.5, tz + 2.0], lamp_col, eye, light_dir);
                }

                let stand_palette = [
                    Color32::from_rgb(76, 152, 236),
                    Color32::from_rgb(236, 92, 104),
                    Color32::from_rgb(242, 224, 134),
                    Color32::from_rgb(156, 212, 182),
                ];
                let mut cx = min_x;
                let mut ci = 0;
                while cx < max_x {
                    let cx_end = (cx + 8).min(max_x);
                    let col = stand_palette[ci % stand_palette.len()];
                    push_box_faces(&mut faces, [cx as f32, 2.7, (min_z - 5) as f32], [cx_end as f32, 5.2, (min_z - 2) as f32], col, eye, light_dir);
                    push_box_faces(&mut faces, [cx as f32, 5.2, (min_z - 8) as f32], [cx_end as f32, 7.8, (min_z - 5) as f32], shade(col, 0.86), eye, light_dir);
                    if eye[2] < max_z as f32 + 1.5 {
                        push_box_faces(&mut faces, [cx as f32, 2.7, (max_z + 2) as f32], [cx_end as f32, 5.2, (max_z + 5) as f32], col, eye, light_dir);
                    }
                    cx = cx_end;
                    ci += 1;
                }

                let post_col = Color32::from_rgb(246, 249, 254);
                let net_col = Color32::from_rgba_unmultiplied(228, 238, 248, 120);
                for gz in [self.engine.goal_z_away as f32, self.engine.goal_z_home as f32] {
                    push_box_faces(&mut faces, [gx0 - 0.35, 1.0, gz - 0.35], [gx0 + 0.35, 4.6, gz + 0.35], post_col, eye, light_dir);
                    push_box_faces(&mut faces, [gx1 - 0.35, 1.0, gz - 0.35], [gx1 + 0.35, 4.6, gz + 0.35], post_col, eye, light_dir);
                    push_box_faces(&mut faces, [gx0 - 0.35, 4.1, gz - 0.35], [gx1 + 0.35, 4.8, gz + 0.35], post_col, eye, light_dir);
                    let net_depth = if gz < mid_z { -3.2 } else { 3.2 };
                    let nz0 = gz.min(gz + net_depth);
                    let nz1 = gz.max(gz + net_depth);
                    push_box_faces_pass(&mut faces, [gx0, 1.05, nz0], [gx1, 4.3, nz1], net_col, eye, light_dir, 0, RenderPass::Translucent);
                }

                let trail_len = self.ball_trail.len().max(1);
                for (ti, tp) in self.ball_trail.iter().enumerate() {
                    let frac = (ti + 1) as f32 / trail_len as f32;
                    let s = 0.16 + frac * 0.28;
                    let alpha = (35.0 + frac * 115.0) as u8;
                    push_box_faces_pass(
                        &mut faces,
                        [tp[0] - s, tp[1] - s, tp[2] - s],
                        [tp[0] + s, tp[1] + s, tp[2] + s],
                        Color32::from_rgba_unmultiplied(255, 224, 96, alpha),
                        eye,
                        light_dir,
                        0,
                        RenderPass::Translucent,
                    );
                }

                for (i, m) in self.squad.iter().enumerate() {
                    push_roblox_character(&mut faces, m, i == 0, eye, light_dir);
                }

                let b = self.engine.state.ball;
                let spin_phase = self.engine.state.clock_sec * (2.5 + b.spin[1].abs() * 0.8);
                push_voxel_ball(&mut faces, b.pos, b.radius, spin_phase, eye, light_dir);

                let near_z = 0.65_f32;
                let clip_near = |pts: &[[f32; 3]]| -> Vec<[f32; 3]> {
                    let mut out = Vec::with_capacity(pts.len() + 2);
                    let depths: Vec<f32> = pts.iter().map(|pt| dot3(sub3(*pt, eye), forward)).collect();
                    for i in 0..pts.len() {
                        let a = pts[i];
                        let da = depths[i];
                        let b_pt = pts[(i + 1) % pts.len()];
                        let db = depths[(i + 1) % pts.len()];
                        let a_in = da >= near_z;
                        let b_in = db >= near_z;
                        if a_in && b_in {
                            out.push(b_pt);
                        } else if a_in && !b_in {
                            let t = (near_z - da) / (db - da).min(-1e-6);
                            out.push([
                                a[0] + (b_pt[0] - a[0]) * t,
                                a[1] + (b_pt[1] - a[1]) * t,
                                a[2] + (b_pt[2] - a[2]) * t,
                            ]);
                        } else if !a_in && b_in {
                            let t = (near_z - da) / (db - da).max(1e-6);
                            out.push([
                                a[0] + (b_pt[0] - a[0]) * t,
                                a[1] + (b_pt[1] - a[1]) * t,
                                a[2] + (b_pt[2] - a[2]) * t,
                            ]);
                            out.push(b_pt);
                        }
                    }
                    out
                };

                faces.sort_by(|a, b| {
                    a.pass
                        .cmp(&b.pass)
                        .then_with(|| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal))
                });

                for f in faces {
                    let clipped = clip_near(&f.pts);
                    if clipped.len() < 3 {
                        continue;
                    }
                    let mut poly = Vec::with_capacity(clipped.len());
                    for pt in clipped {
                        if let Some((sp, _)) = project_point(pt, eye, forward, right, up, rect, fov_y) {
                            poly.push(sp);
                        }
                    }
                    if poly.len() >= 3 {
                        let stroke = if f.stroke_alpha > 0 {
                            Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(12, 16, 22, f.stroke_alpha))
                        } else {
                            Stroke::NONE
                        };
                        painter.add(Shape::convex_polygon(poly, f.color, stroke));
                    }
                }

                let mm_size = 140.0;
                let mm_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - mm_size - 12.0, rect.top() + 12.0),
                    Vec2::splat(mm_size),
                );
                painter.rect_filled(mm_rect, 4.0, Color32::from_rgba_unmultiplied(18, 26, 20, 215));
                painter.rect_stroke(
                    mm_rect,
                    4.0,
                    Stroke::new(1.0_f32, Color32::from_rgb(160, 210, 170)),
                    egui::StrokeKind::Inside,
                );

                let span_x = (max_x - min_x).max(1) as f32;
                let span_z = (max_z - min_z).max(1) as f32;
                let map_pt = |wx: f32, wz: f32| -> Pos2 {
                    let u = ((wx - min_x as f32) / span_x).clamp(0.0, 1.0);
                    let v = ((wz - min_z as f32) / span_z).clamp(0.0, 1.0);
                    Pos2::new(mm_rect.left() + u * mm_size, mm_rect.top() + v * mm_size)
                };
                // Pitch markings on minimap
                painter.line_segment(
                    [Pos2::new(mm_rect.left(), mm_rect.center().y), Pos2::new(mm_rect.right(), mm_rect.center().y)],
                    Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(180, 220, 190, 110)),
                );
                painter.circle_stroke(mm_rect.center(), mm_size * 0.14, Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(180, 220, 190, 110)));
                for (i, m) in self.squad.iter().enumerate() {
                    let col = if m.is_home {
                        Color32::from_rgb(80, 180, 255)
                    } else {
                        Color32::from_rgb(245, 95, 105)
                    };
                    let radius = if i == 0 { 5.0 } else { 3.3 };
                    painter.circle_filled(map_pt(m.pos[0], m.pos[2]), radius, col);
                }
                painter.circle_filled(map_pt(b.pos[0], b.pos[2]), 5.0, Color32::from_rgb(255, 240, 90));
            });

        ctx.request_repaint();
    }
}

fn main() -> Result<(), String> {
    let render_backend = RenderBackend::from_env_or_args(std::env::args());
    let app = FootballApp::new(render_backend)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 780.0])
            .with_title("WorldForge — FC/PES Voxel Football"),
        ..Default::default()
    };
    eframe::run_native(
        "WorldForge — FC/PES Voxel Football",
        options,
        Box::new(|_cc| Ok(Box::new(app))),
    )
    .map_err(|e| e.to_string())
}
