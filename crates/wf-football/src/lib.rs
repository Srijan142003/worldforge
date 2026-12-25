use wf_core::{CpuSim3D, FillBox3D, SimInput3D, WorldSpec3D};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BallPhysics3D {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub spin: [f32; 3],
    pub radius: f32,
    pub grounded: bool,
}

impl Default for BallPhysics3D {
    fn default() -> Self {
        Self {
            pos: [64.0, 1.35, 64.0],
            vel: [0.0, 0.0, 0.0],
            spin: [0.0, 0.0, 0.0],
            radius: 0.42,
            grounded: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchState3D {
    pub home_score: u32,
    pub away_score: u32,
    pub clock_sec: f32,
    pub ball: BallPhysics3D,
}

pub struct VoxelFootballEngine {
    pub sim: CpuSim3D,
    pub pitch_min: [i32; 2],
    pub pitch_max: [i32; 2],
    pub goal_z_home: i32,
    pub goal_z_away: i32,
    pub goal_x_range: (i32, i32),
    pub state: MatchState3D,
}

impl VoxelFootballEngine {
    pub fn new_default_pitch() -> Result<Self, String> {
        let mut spec = WorldSpec3D::starter();
        spec.world.bounds_chunks = [8, 2, 8];
        spec.world.fills.clear();
        spec.world.spawns.clear();
        spec.world.spawns.push(wf_core::Spawn3D {
            pos: [64.0, 2.0, 108.0],
            team: "home".to_string(),
        });

        let pitch_min = [24, 24];
        let pitch_max = [104, 104];
        let goal_x_range = (56, 72);
        let goal_z_home = pitch_max[1];
        let goal_z_away = pitch_min[1];

        // Voxel turf deck + boundary walls + goal frames
        spec.world.fills.push(FillBox3D {
            from: [pitch_min[0] - 4, 0, pitch_min[1] - 4],
            to: [pitch_max[0] + 4, 0, pitch_max[1] + 4],
            material: 1,
        });
        for x in (pitch_min[0] - 4)..=(pitch_max[0] + 4) {
            let is_goal = x >= goal_x_range.0 && x <= goal_x_range.1;
            let h = if is_goal { 0 } else { 3 };
            if h > 0 {
                spec.world.fills.push(FillBox3D {
                    from: [x, 1, pitch_min[1] - 1],
                    to: [x, h, pitch_min[1] - 1],
                    material: 1,
                });
                spec.world.fills.push(FillBox3D {
                    from: [x, 1, pitch_max[1] + 1],
                    to: [x, h, pitch_max[1] + 1],
                    material: 1,
                });
            }
        }
        for z in pitch_min[1]..=pitch_max[1] {
            spec.world.fills.push(FillBox3D {
                from: [pitch_min[0] - 1, 1, z],
                to: [pitch_min[0] - 1, 2, z],
                material: 1,
            });
            spec.world.fills.push(FillBox3D {
                from: [pitch_max[0] + 1, 1, z],
                to: [pitch_max[0] + 1, 2, z],
                material: 1,
            });
        }

        let sim = CpuSim3D::new(spec)?;
        let mut engine = Self {
            sim,
            pitch_min,
            pitch_max,
            goal_z_home,
            goal_z_away,
            goal_x_range,
            state: MatchState3D {
                home_score: 0,
                away_score: 0,
                clock_sec: 0.0,
                ball: BallPhysics3D::default(),
            },
        };
        engine.reset_kickoff();
        Ok(engine)
    }

    pub fn reset_kickoff(&mut self) {
        let mid_x = ((self.pitch_min[0] + self.pitch_max[0]) as f32) * 0.5;
        let mid_z = ((self.pitch_min[1] + self.pitch_max[1]) as f32) * 0.5;
        self.state.ball = BallPhysics3D {
            pos: [mid_x, 1.4, mid_z],
            vel: [0.0, 0.0, 0.0],
            spin: [0.0, 0.0, 0.0],
            radius: 0.42,
            grounded: false,
        };
        self.sim.player_pos = [mid_x, 1.2, mid_z + 6.0];
        self.sim.player_vel_xz = [0.0, 0.0];
        self.sim.player_vel_y = 0.0;
    }

    pub fn kick_ball(&mut self, dir_xz: [f32; 2], power: f32, lift: f32, spin_y: f32) {
        let len = dir_xz[0].hypot(dir_xz[1]).max(1e-4);
        let nx = dir_xz[0] / len;
        let nz = dir_xz[1] / len;
        self.state.ball.vel = [nx * power, lift.max(1.5), nz * power];
        self.state.ball.spin = [0.0, spin_y, 0.0];
        self.state.ball.grounded = false;
    }

    pub fn step(&mut self, dt: f32, input: SimInput3D, kick_power: Option<f32>) {
        let dt = dt.clamp(0.0, 0.05);
        self.state.clock_sec += dt;
        self.sim.step_frame(dt, input);

        // Player-to-ball impulse & optional kick
        let dx = self.state.ball.pos[0] - self.sim.player_pos[0];
        let dz = self.state.ball.pos[2] - self.sim.player_pos[2];
        let dist = dx.hypot(dz);
        let reach = self.state.ball.radius + 0.9;
        if dist < reach && (self.state.ball.pos[1] - self.sim.player_pos[1]).abs() < 1.8 {
            let nx = if dist > 1e-4 { dx / dist } else { self.sim.player_facing_rad.cos() };
            let nz = if dist > 1e-4 { dz / dist } else { self.sim.player_facing_rad.sin() };
            let p_speed = self.sim.player_vel_xz[0].hypot(self.sim.player_vel_xz[1]);
            if let Some(power) = kick_power {
                self.kick_ball([nx, nz], power.max(12.0), (power * 0.22).clamp(2.0, 7.5), (nx * self.sim.player_vel_xz[1] - nz * self.sim.player_vel_xz[0]) * 0.45);
            } else {
                self.state.ball.vel[0] += nx * (p_speed * 0.85 + 2.2);
                self.state.ball.vel[2] += nz * (p_speed * 0.85 + 2.2);
                self.state.ball.vel[1] = self.state.ball.vel[1].max(1.4);
            }
        }

        // Sub-stepped ball physics: Magnus curve, gravity, restitution, rolling friction, voxel collision
        let substeps = 4;
        let h = dt / substeps as f32;
        for _ in 0..substeps {
            let b = &mut self.state.ball;
            // Magnus effect: cross(spin, vel)
            let magnus_x = (b.spin[1] * b.vel[2] - b.spin[2] * b.vel[1]) * 0.045;
            let magnus_z = (b.spin[2] * b.vel[0] - b.spin[0] * b.vel[2]) * 0.045;
            b.vel[0] += magnus_x * h;
            b.vel[2] += magnus_z * h;
            b.vel[1] -= 22.0 * h;

            // Air drag & spin decay
            let drag = (-0.35 * h).exp();
            b.vel[0] *= drag;
            b.vel[2] *= drag;
            b.spin[1] *= (-1.2 * h).exp();

            b.pos[0] += b.vel[0] * h;
            b.pos[1] += b.vel[1] * h;
            b.pos[2] += b.vel[2] * h;

            // Turf collision + spin-induced ground deflection
            let floor_y = 1.0 + b.radius;
            if b.pos[1] <= floor_y {
                b.pos[1] = floor_y;
                if b.vel[1] < -1.2 {
                    b.vel[1] = -b.vel[1] * 0.68;
                    b.vel[0] += b.spin[1] * 0.45;
                    b.vel[2] -= b.spin[1] * 0.45;
                    b.grounded = false;
                } else {
                    b.vel[1] = 0.0;
                    b.grounded = true;
                    let roll_damp = (-3.6 * h).exp();
                    b.vel[0] *= roll_damp;
                    b.vel[2] *= roll_damp;
                }
            }

            // Voxel obstacle rebound
            let vx = b.pos[0].floor() as i32;
            let vy = b.pos[1].floor() as i32;
            let vz = b.pos[2].floor() as i32;
            if self.sim.material_at(vx, vy, vz) != 0 {
                b.vel[0] = -b.vel[0] * 0.72;
                b.vel[2] = -b.vel[2] * 0.72;
                b.pos[0] += b.vel[0] * h * 2.0;
                b.pos[2] += b.vel[2] * h * 2.0;
            }
        }

        // Goal checks & touchline clamp
        let bx = self.state.ball.pos[0].round() as i32;
        let bz = self.state.ball.pos[2].round() as i32;
        // Goalpost / crossbar deflection at away & home goal lines
        for gz in [self.goal_z_away, self.goal_z_home] {
            let near_line = (self.state.ball.pos[2] - gz as f32).abs() <= self.state.ball.radius + 0.35;
            let on_post_x = (bx == self.goal_x_range.0 || bx == self.goal_x_range.1)
                && self.state.ball.pos[1] <= 3.2;
            let on_bar = bx >= self.goal_x_range.0
                && bx <= self.goal_x_range.1
                && (self.state.ball.pos[1] - 3.0).abs() <= self.state.ball.radius + 0.25;
            if near_line && (on_post_x || on_bar) {
                self.state.ball.vel[2] = -self.state.ball.vel[2] * 0.65;
                self.state.ball.vel[1] = self.state.ball.vel[1].abs() * 0.45;
            }
        }
        let in_goal_x = bx > self.goal_x_range.0 && bx < self.goal_x_range.1;
        if in_goal_x && bz <= self.goal_z_away && self.state.ball.pos[1] <= 3.0 {
            self.state.home_score += 1;
            self.reset_kickoff();
            return;
        }
        if in_goal_x && bz >= self.goal_z_home && self.state.ball.pos[1] <= 4.2 {
            self.state.away_score += 1;
            self.reset_kickoff();
            return;
        }

        let min_x = self.pitch_min[0] as f32 + self.state.ball.radius;
        let max_x = self.pitch_max[0] as f32 - self.state.ball.radius;
        let min_z = self.pitch_min[1] as f32 + self.state.ball.radius;
        let max_z = self.pitch_max[1] as f32 - self.state.ball.radius;
        if self.state.ball.pos[0] < min_x { self.state.ball.pos[0] = min_x; self.state.ball.vel[0] = self.state.ball.vel[0].abs() * 0.75; }
        if self.state.ball.pos[0] > max_x { self.state.ball.pos[0] = max_x; self.state.ball.vel[0] = -self.state.ball.vel[0].abs() * 0.75; }
        if self.state.ball.pos[2] < min_z { self.state.ball.pos[2] = min_z; self.state.ball.vel[2] = self.state.ball.vel[2].abs() * 0.75; }
        if self.state.ball.pos[2] > max_z { self.state.ball.pos[2] = max_z; self.state.ball.vel[2] = -self.state.ball.vel[2].abs() * 0.75; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnus_kick_curves_and_scores_goal() {
        let mut eng = VoxelFootballEngine::new_default_pitch().expect("pitch init");
        eng.state.ball.pos = [64.0, 1.42, 34.0];
        eng.kick_ball([0.0, -1.0], 24.0, 3.0, 6.0);
        for _ in 0..120 {
            eng.step(1.0 / 60.0, SimInput3D::default(), None);
            if eng.state.home_score == 1 {
                break;
            }
        }
        assert_eq!(eng.state.home_score, 1);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchPhase {
    FirstHalf,
    HalfTime,
    SecondHalf,
    FullTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetPiece {
    OpenPlay,
    KickOff,
    GoalKick,
    CornerKick,
    ThrowIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassKind {
    Ground,
    Through,
}

#[derive(Clone, Debug)]
pub struct MatchUpgradeState {
    pub phase: MatchPhase,
    pub set_piece: SetPiece,
    pub half_length_sec: f32,
    pub controlled_idx: usize,
    pub stamina: [f32; 10],
    pub shot_charge: f32,
    pub charging_shot: bool,
    pub offside_warning: bool,
    pub last_event: &'static str,
}

impl Default for MatchUpgradeState {
    fn default() -> Self {
        Self {
            phase: MatchPhase::FirstHalf,
            set_piece: SetPiece::KickOff,
            half_length_sec: 180.0,
            controlled_idx: 0,
            stamina: [100.0; 10],
            shot_charge: 0.0,
            charging_shot: false,
            offside_warning: false,
            last_event: "Kickoff",
        }
    }
}

pub const REGULATION_PITCH_HALF_X: f32 = 52.5;
pub const REGULATION_PITCH_HALF_Z: f32 = 34.0;
pub const REGULATION_GOAL_HALF_WIDTH: f32 = 3.66;
pub const REGULATION_GOAL_HEIGHT: f32 = 2.44;

pub fn regulation_pitch_bounds() -> ([f32; 3], [f32; 3]) {
    (
        [-REGULATION_PITCH_HALF_X, 0.0, -REGULATION_PITCH_HALF_Z],
        [REGULATION_PITCH_HALF_X, 12.0, REGULATION_PITCH_HALF_Z],
    )
}

pub fn switch_nearest_player(players: &[[f32; 3]], ball_pos: [f32; 3], team_filter: Option<usize>) -> usize {
    players
        .iter()
        .enumerate()
        .filter(|(i, _)| team_filter.map(|t| (i / 5) == t).unwrap_or(true))
        .min_by(|(_, a), (_, b)| {
            let da = (a[0] - ball_pos[0]).powi(2) + (a[2] - ball_pos[2]).powi(2);
            let db = (b[0] - ball_pos[0]).powi(2) + (b[2] - ball_pos[2]).powi(2);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}

pub fn compute_pass_velocity(
    from: [f32; 3],
    target: [f32; 3],
    kind: PassKind,
    power: f32,
) -> [f32; 3] {
    let dx = target[0] - from[0];
    let dz = target[2] - from[2];
    let dist = (dx * dx + dz * dz).sqrt().max(0.001);
    let nx = dx / dist;
    let nz = dz / dist;
    let speed = match kind {
        PassKind::Ground => (14.0 + power * 0.65).min(34.0),
        PassKind::Through => (18.0 + power * 0.75).min(40.0),
    };
    let vy = match kind {
        PassKind::Ground => 0.6,
        PassKind::Through => (dist * 0.14).clamp(4.0, 11.5),
    };
    [nx * speed, vy, nz * speed]
}

pub fn step_match_upgrade(
    match_state: &mut MatchUpgradeState,
    clock_sec: f32,
    ball_pos: [f32; 3],
    players: &[[f32; 3]],
    sprinting: [bool; 10],
    dt: f32,
) {
    for i in 0..match_state.stamina.len().min(players.len()) {
        if sprinting.get(i).copied().unwrap_or(false) {
            match_state.stamina[i] = (match_state.stamina[i] - 11.5 * dt).max(12.0);
        } else {
            match_state.stamina[i] = (match_state.stamina[i] + 5.2 * dt).min(100.0);
        }
    }

    if match_state.charging_shot {
        match_state.shot_charge = (match_state.shot_charge + 0.85 * dt).clamp(0.15, 1.0);
    }

    if clock_sec >= match_state.half_length_sec && match_state.phase == MatchPhase::FirstHalf {
        match_state.phase = MatchPhase::HalfTime;
        match_state.last_event = "Half-Time";
    } else if clock_sec >= match_state.half_length_sec * 2.0 && match_state.phase == MatchPhase::SecondHalf {
        match_state.phase = MatchPhase::FullTime;
        match_state.last_event = "Full-Time";
    }

    if ball_pos[2].abs() > REGULATION_PITCH_HALF_Z {
        match_state.set_piece = SetPiece::ThrowIn;
        match_state.last_event = "Throw-In";
    } else if ball_pos[0].abs() > REGULATION_PITCH_HALF_X {
        let in_goal = ball_pos[2].abs() <= REGULATION_GOAL_HALF_WIDTH && ball_pos[1] <= REGULATION_GOAL_HEIGHT;
        match_state.set_piece = if in_goal { SetPiece::KickOff } else { SetPiece::GoalKick };
        match_state.last_event = if in_goal { "Goal!" } else { "Goal Kick" };
    }
}

#[cfg(test)]
mod fifa_upgrade_tests {
    use super::*;

    #[test]
    fn regulation_bounds_match_105_by_68() {
        let (min, max) = regulation_pitch_bounds();
        assert!((max[0] - min[0] - 105.0).abs() < 1e-3);
        assert!((max[2] - min[2] - 68.0).abs() < 1e-3);
    }

    #[test]
    fn through_pass_adds_loft_and_switches_nearest() {
        let v = compute_pass_velocity([0.0, 0.5, 0.0], [20.0, 0.5, 0.0], PassKind::Through, 24.0);
        assert!(v[0] > 18.0 && v[1] >= 4.0);
        let players = [
            [-20.0, 0.0, 0.0],
            [18.0, 0.0, 2.0],
            [5.0, 0.0, -4.0],
        ];
        assert_eq!(switch_nearest_player(&players, [19.0, 0.0, 1.0], None), 1);
    }
}


pub fn step_opponent_ai(
    squad_pos: &mut [[f32; 3]],
    ball_pos: [f32; 3],
    ball_vel: &mut [f32; 3],
    dt: f32,
) -> Option<&'static str> {
    let away_indices: Vec<usize> = (5..squad_pos.len().min(10)).collect();
    if away_indices.is_empty() {
        return None;
    }

    // Closest away outfield player presses the ball aggressively
    let chaser = *away_indices
        .iter()
        .skip(1) // index 5 is keeper
        .min_by(|&&a, &&b| {
            let da = (squad_pos[a][0] - ball_pos[0]).powi(2) + (squad_pos[a][2] - ball_pos[2]).powi(2);
            let db = (squad_pos[b][0] - ball_pos[0]).powi(2) + (squad_pos[b][2] - ball_pos[2]).powi(2);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })?;

    for &i in &away_indices {
        let target = if i == 5 {
            // Away goalkeeper tracks ball Z along the goal line
            [squad_pos[i][0], squad_pos[i][1], ball_pos[2].clamp(-6.0, 6.0)]
        } else if i == chaser {
            ball_pos
        } else {
            // Other defenders hold shape and slide toward the ball
            let anchor_x = squad_pos[i][0].clamp(4.0, 48.0);
            [anchor_x, squad_pos[i][1], ball_pos[2] * 0.65]
        };

        let dx = target[0] - squad_pos[i][0];
        let dz = target[2] - squad_pos[i][2];
        let dist = (dx * dx + dz * dz).sqrt();
        let speed = if i == chaser { 8.5 } else if i == 5 { 6.5 } else { 5.2 };
        if dist > 0.25 {
            squad_pos[i][0] += (dx / dist) * speed * dt;
            squad_pos[i][2] += (dz / dist) * speed * dt;
        }
    }

    // Tackle / clear if the chaser closes within reach
    let cp = squad_pos[chaser];
    let tdx = ball_pos[0] - cp[0];
    let tdz = ball_pos[2] - cp[2];
    if tdx * tdx + tdz * tdz < 1.6 * 1.6 {
        ball_vel[0] = -16.0;
        ball_vel[1] = 2.5;
        ball_vel[2] = (cp[2] * -0.4).clamp(-6.0, 6.0);
        return Some("Tackled!");
    }
    None
}
