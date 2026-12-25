use wf_render_wgpu::{build_frame_plan, ChunkConfig, ChunkCoord, FramePlan, RenderBackend};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum District {
    OceanDrive,
    Beach,
    BayWater,
    DowntownGrid,
    Causeway,
}

#[derive(Clone, Copy, Debug)]
pub struct VicePlayer {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw: f32,
    pub stamina: f32,
    pub grounded: bool,
    pub sprinting: bool,
}

impl Default for VicePlayer {
    fn default() -> Self {
        Self {
            pos: [0.0, 1.0, 18.0],
            vel: [0.0; 3],
            yaw: 0.0,
            stamina: 100.0,
            grounded: true,
            sprinting: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ViceInput {
    pub forward: f32,
    pub right: f32,
    pub yaw_delta: f32,
    pub sprint: bool,
    pub jump: bool,
}

#[derive(Clone, Debug)]
pub struct ViceWorld {
    pub player: VicePlayer,
    pub chunk_cfg: ChunkConfig,
    pub time_of_day: f32,
}

impl Default for ViceWorld {
    fn default() -> Self {
        Self {
            player: VicePlayer::default(),
            chunk_cfg: ChunkConfig::from_view_distance(24.0, 8),
            time_of_day: 19.5, // Neon dusk
        }
    }
}

pub fn district_at(x: f32, z: f32) -> District {
    if z > 96.0 {
        District::BayWater
    } else if z > 54.0 {
        District::Beach
    } else if z >= 12.0 && z <= 54.0 {
        District::OceanDrive
    } else if x.abs() < 14.0 && z < -48.0 && z > -140.0 {
        District::Causeway
    } else {
        District::DowntownGrid
    }
}

pub fn ground_height_at(x: f32, z: f32) -> f32 {
    match district_at(x, z) {
        District::BayWater => -1.5,
        District::Beach => 0.35,
        District::OceanDrive => 1.0,
        District::Causeway => 2.2,
        District::DowntownGrid => 1.0,
    }
}

pub fn building_palette(coord: ChunkCoord) -> [[u8; 3]; 3] {
    let palettes: [[[u8; 3]; 3]; 4] = [
        [[255, 128, 171], [128, 222, 234], [255, 245, 157]], // Flamingo pink / cyan / cream
        [[255, 171, 145], [244, 143, 177], [255, 255, 255]], // Coral / rose / white
        [[129, 212, 250], [255, 204, 128], [236, 64, 122]],  // Sky / peach / neon magenta
        [[179, 157, 219], [128, 203, 196], [255, 238, 88]],  // Lavender / teal / yellow
    ];
    let hash = (coord.cx.wrapping_mul(73856093) ^ coord.cz.wrapping_mul(19349663)).unsigned_abs() as usize;
    palettes[hash % palettes.len()]
}

impl ViceWorld {
    pub fn step(&mut self, input: ViceInput, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.player.yaw += input.yaw_delta;

        let can_sprint = input.sprint && self.player.stamina > 5.0;
        self.player.sprinting = can_sprint && (input.forward.abs() > 0.01 || input.right.abs() > 0.01);

        let speed = if self.player.sprinting { 15.5 } else { 8.5 };
        let forward_vec = [self.player.yaw.sin(), self.player.yaw.cos()];
        let right_vec = [self.player.yaw.cos(), -self.player.yaw.sin()];

        let mut move_x = forward_vec[0] * input.forward + right_vec[0] * input.right;
        let mut move_z = forward_vec[1] * input.forward + right_vec[1] * input.right;
        let len = (move_x * move_x + move_z * move_z).sqrt();
        if len > 1.0 {
            move_x /= len;
            move_z /= len;
        }

        self.player.vel[0] = move_x * speed;
        self.player.vel[2] = move_z * speed;

        if input.jump && self.player.grounded {
            self.player.vel[1] = 7.2;
            self.player.grounded = false;
        }

        self.player.vel[1] -= 19.6 * dt;

        self.player.pos[0] += self.player.vel[0] * dt;
        self.player.pos[1] += self.player.vel[1] * dt;
        self.player.pos[2] += self.player.vel[2] * dt;

        let floor = ground_height_at(self.player.pos[0], self.player.pos[2]);
        if self.player.pos[1] <= floor {
            self.player.pos[1] = floor;
            self.player.vel[1] = 0.0;
            self.player.grounded = true;
        }

        if self.player.sprinting {
            self.player.stamina = (self.player.stamina - 16.0 * dt).max(0.0);
        } else {
            self.player.stamina = (self.player.stamina + 11.0 * dt).min(100.0);
        }

        self.time_of_day = (self.time_of_day + dt * 0.05) % 24.0;
    }

    pub fn frame_plan(&self, backend: RenderBackend, view_proj: [[f32; 4]; 4]) -> FramePlan {
        build_frame_plan(backend, self.player.pos, self.chunk_cfg, view_proj)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn districts_and_movement_work() {
        assert_eq!(district_at(0.0, 30.0), District::OceanDrive);
        assert_eq!(district_at(0.0, 70.0), District::Beach);
        assert_eq!(district_at(0.0, 120.0), District::BayWater);

        let mut world = ViceWorld::default();
        let start_z = world.player.pos[2];
        world.step(
            ViceInput {
                forward: 1.0,
                right: 0.0,
                yaw_delta: 0.0,
                sprint: true,
                jump: true,
            },
            0.05,
        );
        assert!(world.player.pos[2] > start_z);
        assert!(world.player.stamina < 100.0);
    }
}


#[derive(Clone, Copy, Debug)]
pub struct CityBlockBox {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub height: f32,
    pub color: [u8; 3],
}

pub fn district_blocks(coord: ChunkCoord) -> Vec<CityBlockBox> {
    let pal = building_palette(coord);
    let base_x = coord.cx as f32 * 24.0;
    let base_z = coord.cz as f32 * 24.0;
    let d = district_at(base_x + 12.0, base_z + 12.0);
    if matches!(d, District::BayWater | District::Beach | District::Causeway) {
        return Vec::new();
    }
    let h = if d == District::OceanDrive { 14.0 } else { 26.0 };
    vec![
        CityBlockBox {
            min_x: base_x + 3.0,
            max_x: base_x + 10.5,
            min_z: base_z + 3.0,
            max_z: base_z + 10.5,
            height: h,
            color: pal[0],
        },
        CityBlockBox {
            min_x: base_x + 13.5,
            max_x: base_x + 21.0,
            min_z: base_z + 13.0,
            max_z: base_z + 20.5,
            height: h * 0.8,
            color: pal[1],
        },
    ]
}

pub fn resolve_horizontal_collisions(pos: &mut [f32; 3], radius: f32, blocks: &[CityBlockBox]) {
    for b in blocks {
        if pos[1] >= b.height {
            continue;
        }
        let cx = pos[0].clamp(b.min_x, b.max_x);
        let cz = pos[2].clamp(b.min_z, b.max_z);
        let dx = pos[0] - cx;
        let dz = pos[2] - cz;
        let dist_sq = dx * dx + dz * dz;
        if dist_sq < radius * radius {
            if dist_sq > 1e-8 {
                let dist = dist_sq.sqrt();
                let push = radius - dist;
                pos[0] += (dx / dist) * push;
                pos[2] += (dz / dist) * push;
            } else {
                let pen_left = (pos[0] - b.min_x).abs();
                let pen_right = (b.max_x - pos[0]).abs();
                let pen_back = (pos[2] - b.min_z).abs();
                let pen_front = (b.max_z - pos[2]).abs();
                let min_pen = pen_left.min(pen_right).min(pen_back).min(pen_front);
                if min_pen == pen_left {
                    pos[0] = b.min_x - radius;
                } else if min_pen == pen_right {
                    pos[0] = b.max_x + radius;
                } else if min_pen == pen_back {
                    pos[2] = b.min_z - radius;
                } else {
                    pos[2] = b.max_z + radius;
                }
            }
        }
    }
}

#[cfg(test)]
mod collision_tests {
    use super::*;

    #[test]
    fn collision_pushes_player_out_below_height() {
        let block = CityBlockBox {
            min_x: 0.0,
            max_x: 10.0,
            min_z: 0.0,
            max_z: 10.0,
            height: 12.0,
            color: [255, 128, 171],
        };
        let mut low = [0.2, 1.0, 5.0];
        resolve_horizontal_collisions(&mut low, 1.0, &[block]);
        assert!(low[0] < 0.0);

        let mut roof = [5.0, 14.0, 5.0];
        resolve_horizontal_collisions(&mut roof, 1.0, &[block]);
        assert_eq!(roof[0], 5.0);
    }
}


#[derive(Clone, Copy, Debug)]
pub struct PalmTree {
    pub x: f32,
    pub z: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct NeonAccent {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub y: f32,
    pub color: [u8; 3],
}

pub fn district_props(coord: ChunkCoord) -> (Vec<CityBlockBox>, Vec<NeonAccent>, Vec<PalmTree>) {
    let pal = building_palette(coord);
    let base_x = coord.cx as f32 * 24.0;
    let base_z = coord.cz as f32 * 24.0;
    let d = district_at(base_x + 12.0, base_z + 12.0);

    let mut blocks = Vec::new();
    let mut neons = Vec::new();
    let mut palms = Vec::new();

    match d {
        District::BayWater => {}
        District::Beach => {
            let h = ((coord.cx.wrapping_mul(17) ^ coord.cz.wrapping_mul(31)).unsigned_abs() % 3) as f32 + 5.5;
            palms.push(PalmTree {
                x: base_x + 12.0,
                z: base_z + 12.0,
                height: h,
            });
        }
        District::Causeway => {
            neons.push(NeonAccent {
                min_x: base_x + 2.0,
                max_x: base_x + 22.0,
                min_z: base_z + 11.4,
                max_z: base_z + 12.6,
                y: 2.5,
                color: [80, 245, 255],
            });
        }
        District::OceanDrive => {
            // Palm promenade along the boardwalk edge
            palms.push(PalmTree {
                x: base_x + 4.0,
                z: base_z + 21.5,
                height: 6.2,
            });
            // Tiered Art Deco hotel (base + setback penthouse)
            let b0 = CityBlockBox {
                min_x: base_x + 3.0,
                max_x: base_x + 15.5,
                min_z: base_z + 2.5,
                max_z: base_z + 12.5,
                height: 11.0,
                color: pal[0],
            };
            let b0_top = CityBlockBox {
                min_x: base_x + 5.0,
                max_x: base_x + 13.5,
                min_z: base_z + 4.2,
                max_z: base_z + 10.8,
                height: 14.2,
                color: pal[2],
            };
            neons.push(NeonAccent {
                min_x: b0.min_x,
                max_x: b0.max_x,
                min_z: b0.max_z - 0.35,
                max_z: b0.max_z + 0.15,
                y: 11.0,
                color: [255, 64, 180],
            });
            blocks.push(b0);
            blocks.push(b0_top);
        }
        District::DowntownGrid => {
            let h = 15.0 + ((coord.cx.wrapping_mul(13) ^ coord.cz.wrapping_mul(29)).unsigned_abs() % 11) as f32;
            let tower = CityBlockBox {
                min_x: base_x + 4.5,
                max_x: base_x + 18.5,
                min_z: base_z + 4.5,
                max_z: base_z + 17.5,
                height: h,
                color: pal[1],
            };
            let crown = CityBlockBox {
                min_x: base_x + 7.5,
                max_x: base_x + 15.5,
                min_z: base_z + 7.5,
                max_z: base_z + 14.5,
                height: h + 4.0,
                color: pal[2],
            };
            neons.push(NeonAccent {
                min_x: tower.min_x,
                max_x: tower.max_x,
                min_z: tower.max_z - 0.35,
                max_z: tower.max_z + 0.15,
                y: h,
                color: [80, 245, 255],
            });
            blocks.push(tower);
            blocks.push(crown);
        }
    }

    (blocks, neons, palms)
}
