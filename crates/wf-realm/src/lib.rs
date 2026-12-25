use wf_render_wgpu::{build_frame_plan, ChunkConfig, FramePlan, RenderBackend};

pub const WORLD_HALF_EXTENT: f32 = 256.0;
pub const SEA_LEVEL: f32 = 0.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    DeepWater,
    ShallowWater,
    Shore,
    Meadow,
    Highland,
}

#[derive(Clone, Copy, Debug)]
pub struct PropBox {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub base_y: f32,
    pub top_y: f32,
    pub color: [u8; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct RealmPlayer {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw: f32,
    pub stamina: f32,
    pub air: f32,
    pub grounded: bool,
    pub in_water: bool,
    pub swimming: bool,
}

impl Default for RealmPlayer {
    fn default() -> Self {
        let x = 0.0;
        let z = 24.0;
        let y = terrain_height(x, z).max(SEA_LEVEL);
        Self {
            pos: [x, y, z],
            vel: [0.0; 3],
            yaw: 0.0,
            stamina: 100.0,
            air: 100.0,
            grounded: true,
            in_water: false,
            swimming: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RealmInput {
    pub forward: f32,
    pub right: f32,
    pub sprint: bool,
    pub jump: bool,
}

#[derive(Clone, Debug)]
pub struct RealmWorld {
    pub player: RealmPlayer,
    pub chunk_cfg: ChunkConfig,
    pub sim_time: f32,
}

impl Default for RealmWorld {
    fn default() -> Self {
        Self {
            player: RealmPlayer::default(),
            chunk_cfg: ChunkConfig::from_view_distance(32.0, 8),
            sim_time: 0.0,
        }
    }
}

pub fn terrain_height(x: f32, z: f32) -> f32 {
    // Central sanctuary island + outer ring of coves and highlands
    let r = (x * x + z * z).sqrt();
    let island = 11.5 * (-((r - 36.0) / 88.0).powi(2)) - 4.8;
    let ridges = (x * 0.024).sin() * (z * 0.021).cos() * 3.6
        + ((x * 0.061 + z * 0.047).sin()) * 1.1;
    let cove_cut = -5.5 * (-(((x - 78.0).powi(2) + (z - 52.0).powi(2)) / (44.0 * 44.0)));
    (island + ridges + cove_cut).clamp(-12.0, 22.0)
}

pub fn water_surface_height(x: f32, z: f32, t: f32) -> f32 {
    SEA_LEVEL
        + 0.24 * (x * 0.14 + t * 1.7).sin()
        + 0.16 * (z * 0.17 - t * 1.3).cos()
        + 0.08 * ((x + z) * 0.29 + t * 2.4).sin()
}

pub fn biome_at(x: f32, z: f32) -> Biome {
    let h = terrain_height(x, z);
    if h < SEA_LEVEL - 2.2 {
        Biome::DeepWater
    } else if h < SEA_LEVEL - 0.15 {
        Biome::ShallowWater
    } else if h < SEA_LEVEL + 1.35 {
        Biome::Shore
    } else if h < 9.5 {
        Biome::Meadow
    } else {
        Biome::Highland
    }
}

pub fn terrain_color(x: f32, z: f32) -> [u8; 3] {
    match biome_at(x, z) {
        Biome::DeepWater => [20, 56, 84],
        Biome::ShallowWater => [44, 108, 128],
        Biome::Shore => [198, 184, 148],
        Biome::Meadow => [74, 124, 86],
        Biome::Highland => [112, 118, 124],
    }
}

pub fn collect_props_near(px: f32, pz: f32, radius: f32) -> Vec<PropBox> {
    let step = 28.0_f32;
    let gx0 = ((px - radius) / step).floor() as i32;
    let gx1 = ((px + radius) / step).ceil() as i32;
    let gz0 = ((pz - radius) / step).floor() as i32;
    let gz1 = ((pz + radius) / step).ceil() as i32;

    let mut props = Vec::new();
    for gz in gz0..=gz1 {
        for gx in gx0..=gx1 {
            let cx = gx as f32 * step + 14.0;
            let cz = gz as f32 * step + 14.0;
            if cx.abs() > WORLD_HALF_EXTENT || cz.abs() > WORLD_HALF_EXTENT {
                continue;
            }
            let h = ((gx.wrapping_mul(73856093) ^ gz.wrapping_mul(19349663)).unsigned_abs()) % 17;
            let ground = terrain_height(cx, cz);
            if ground < SEA_LEVEL + 1.2 {
                continue;
            }
            if h < 3 {
                // Stone ruin pillar
                let top = ground + 6.5 + (h as f32) * 2.2;
                props.push(PropBox {
                    min_x: cx - 1.5,
                    max_x: cx + 1.5,
                    min_z: cz - 1.5,
                    max_z: cz + 1.5,
                    base_y: ground - 0.5,
                    top_y: top,
                    color: [138, 134, 128],
                });
            } else if h < 8 {
                // Stylized pine / monolith tree
                let trunk_top = ground + 4.2;
                props.push(PropBox {
                    min_x: cx - 0.45,
                    max_x: cx + 0.45,
                    min_z: cz - 0.45,
                    max_z: cz + 0.45,
                    base_y: ground - 0.2,
                    top_y: trunk_top,
                    color: [92, 68, 50],
                });
                props.push(PropBox {
                    min_x: cx - 2.2,
                    max_x: cx + 2.2,
                    min_z: cz - 2.2,
                    max_z: cz + 2.2,
                    base_y: trunk_top - 0.4,
                    top_y: trunk_top + 4.6,
                    color: [44, 92, 68],
                });
            }
        }
    }
    props
}

pub fn resolve_prop_collisions(pos: &mut [f32; 3], radius: f32, props: &[PropBox]) {
    for p in props {
        if pos[1] >= p.top_y - 0.1 || pos[1] + 1.8 <= p.base_y {
            continue;
        }
        let cx = pos[0].clamp(p.min_x, p.max_x);
        let cz = pos[2].clamp(p.min_z, p.max_z);
        let dx = pos[0] - cx;
        let dz = pos[2] - cz;
        let dist_sq = dx * dx + dz * dz;
        if dist_sq < radius * radius {
            if dist_sq > 1e-6 {
                let dist = dist_sq.sqrt();
                let push = radius - dist;
                pos[0] += (dx / dist) * push;
                pos[2] += (dz / dist) * push;
            } else {
                let pl = (pos[0] - p.min_x).abs();
                let pr = (p.max_x - pos[0]).abs();
                let pb = (pos[2] - p.min_z).abs();
                let pf = (p.max_z - pos[2]).abs();
                let m = pl.min(pr).min(pb).min(pf);
                if m == pl {
                    pos[0] = p.min_x - radius;
                } else if m == pr {
                    pos[0] = p.max_x + radius;
                } else if m == pb {
                    pos[2] = p.min_z - radius;
                } else {
                    pos[2] = p.max_z + radius;
                }
            }
        }
    }
}

impl RealmWorld {
    pub fn step(&mut self, input: RealmInput, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.sim_time += dt;

        let p = &mut self.player;
        let water_y = water_surface_height(p.pos[0], p.pos[2], self.sim_time);
        let bed_y = terrain_height(p.pos[0], p.pos[2]);

        let submersion = (water_y - p.pos[1]).max(0.0);
        p.in_water = p.pos[1] < water_y - 0.15;
        p.swimming = submersion > 1.15;

        let mag = (input.forward * input.forward + input.right * input.right).sqrt();
        let (mx, mz) = if mag > 1e-4 {
            let fx = p.yaw.sin();
            let fz = p.yaw.cos();
            let rx = p.yaw.cos();
            let rz = -p.yaw.sin();
            let vx = fx * input.forward + rx * input.right;
            let vz = fz * input.forward + rz * input.right;
            let vl = (vx * vx + vz * vz).sqrt().max(1e-4);
            (vx / vl, vz / vl)
        } else {
            (0.0, 0.0)
        };

        let wants_sprint = input.sprint && p.stamina > 4.0 && mag > 0.05;
        let target_speed = if p.swimming {
            if wants_sprint { 7.4 } else { 4.6 }
        } else if p.in_water {
            5.4
        } else if wants_sprint {
            14.0
        } else {
            7.8
        };

        let accel = if p.in_water { 6.5 } else { 18.0 };
        p.vel[0] += (mx * target_speed - p.vel[0]) * (accel * dt).min(1.0);
        p.vel[2] += (mz * target_speed - p.vel[2]) * (accel * dt).min(1.0);

        if p.in_water {
            // Buoyancy + damped vertical motion
            let buoyancy = (submersion * 16.5).clamp(0.0, 34.0);
            p.vel[1] += (buoyancy - 19.6) * dt;
            p.vel[1] *= (1.0 - 3.6 * dt).max(0.0);
            if input.jump {
                p.vel[1] = p.vel[1].max(5.2);
            }
            p.grounded = false;
        } else {
            if input.jump && p.grounded {
                p.vel[1] = 8.4;
                p.grounded = false;
            }
            p.vel[1] -= 21.0 * dt;
        }

        p.pos[0] = (p.pos[0] + p.vel[0] * dt).clamp(-WORLD_HALF_EXTENT + 4.0, WORLD_HALF_EXTENT - 4.0);
        p.pos[1] += p.vel[1] * dt;
        p.pos[2] = (p.pos[2] + p.vel[2] * dt).clamp(-WORLD_HALF_EXTENT + 4.0, WORLD_HALF_EXTENT - 4.0);

        let floor_y = terrain_height(p.pos[0], p.pos[2]);
        if p.pos[1] <= floor_y {
            p.pos[1] = floor_y;
            if p.vel[1] < 0.0 {
                p.vel[1] = 0.0;
            }
            p.grounded = true;
        }

        // Stamina & underwater air
        if wants_sprint || p.swimming {
            p.stamina = (p.stamina - if p.swimming { 9.0 } else { 14.0 } * dt).max(0.0);
        } else {
            p.stamina = (p.stamina + 16.0 * dt).min(100.0);
        }

        if submersion > 1.75 {
            p.air = (p.air - 12.0 * dt).max(0.0);
        } else {
            p.air = (p.air + 32.0 * dt).min(100.0);
        }

        let _ = bed_y;
    }

    pub fn frame_plan(&self, backend: RenderBackend, view_proj: [[f32; 4]; 4]) -> FramePlan {
        build_frame_plan(backend, self.player.pos, self.chunk_cfg, view_proj)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_buoyancy_and_bounds_hold() {
        let mut world = RealmWorld::default();
        world.player.pos = [90.0, -5.0, 60.0];
        world.player.vel = [0.0, -6.0, 0.0];
        for _ in 0..40 {
            world.step(RealmInput { forward: 0.0, right: 0.0, sprint: false, jump: false }, 0.05);
        }
        assert!(world.player.in_water);
        assert!(world.player.pos[1] > -3.5);
    }
}
