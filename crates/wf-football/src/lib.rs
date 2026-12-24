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
