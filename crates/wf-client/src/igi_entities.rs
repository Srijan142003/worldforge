#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainBiome {
    RiverBed,
    RoadShoulder,
    MeadowGrass,
    RidgeScree,
    AlpineRock,
    SnowCap,
}

#[derive(Debug, Clone, Copy)]
pub struct WorldEntity {
    pub pos: [f32; 3],
    pub radius: f32,
    pub height: f32,
    pub kind: EntityKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    PineTree,
    BushCluster,
    SandbagRun,
    FuelTank,
    AntennaMast,
}

fn hash2(x: f32, z: f32) -> f32 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    let mut h = (xi as u32).wrapping_mul(0x9E3779B1) ^ (zi as u32).wrapping_mul(0x85EBCA6B);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB352D);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

fn value_noise(x: f32, z: f32) -> f32 {
    let fx = x - x.floor();
    let fz = z - z.floor();
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2(x.floor(), z.floor());
    let b = hash2(x.floor() + 1.0, z.floor());
    let c = hash2(x.floor(), z.floor() + 1.0);
    let d = hash2(x.floor() + 1.0, z.floor() + 1.0);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

fn ridged_fbm(x: f32, z: f32) -> f32 {
    let mut amp = 0.56_f32;
    let mut freq = 0.0065_f32;
    let mut sum = 0.0_f32;
    let mut norm = 0.0_f32;
    for _ in 0..5 {
        let n = value_noise(x * freq, z * freq);
        let ridge = 1.0 - (n * 2.0 - 1.0).abs();
        sum += ridge * ridge * amp;
        norm += amp;
        freq *= 2.12;
        amp *= 0.49;
    }
    sum / norm.max(0.001)
}

pub fn igi_horizon_span(world_w: f32, world_d: f32) -> [f32; 2] {
    [world_w.max(1280.0), world_d.max(1280.0)]
}

pub fn sample_igi_terrain(
    x: f32,
    z: f32,
    compound_center: [f32; 2],
    compound_half: [f32; 2],
) -> (f32, TerrainBiome) {
    let dx = (x - compound_center[0]).abs();
    let dz = (z - compound_center[1]).abs();

    // Keep tactical apron & south road corridor flat for navigation
    if dx <= compound_half[0] + 4.0 && dz <= compound_half[1] + 4.0 {
        return (0.0, TerrainBiome::RoadShoulder);
    }
    if dx < 5.5 && z <= compound_center[1] + compound_half[1] + 10.0 {
        return (0.0, TerrainBiome::RoadShoulder);
    }

    // Winding southern infiltration river trench
    let river_z = compound_center[1] - compound_half[1] - 32.0 + (x * 0.024).sin() * 12.0;
    let river_dist = (z - river_z).abs();
    if river_dist < 6.0 {
        let depth = -2.4 * (1.0 - river_dist / 6.0);
        return (depth, TerrainBiome::RiverBed);
    }

    let edge_x = (dx - (compound_half[0] + 4.0)).max(0.0);
    let edge_z = (dz - (compound_half[1] + 4.0)).max(0.0);
    let dist_out = edge_x.hypot(edge_z);
    let blend = (dist_out / 38.0).clamp(0.0, 1.0);
    let amphitheater = ((dist_out - 75.0) / 180.0).clamp(0.0, 2.2);

    let ridge = ridged_fbm(x + 43.0, z - 29.0);
    let micro = (value_noise(x * 0.06, z * 0.06) - 0.5) * 2.4 * blend;
    let h = blend * (ridge * 54.0 * (0.55 + amphitheater * 0.75) + micro);

    let biome = if h > 56.0 {
        TerrainBiome::SnowCap
    } else if h > 31.0 {
        TerrainBiome::AlpineRock
    } else if h > 11.5 {
        TerrainBiome::RidgeScree
    } else {
        TerrainBiome::MeadowGrass
    };
    (h, biome)
}

/// Central-difference normal lighting for finer, less blocky mountain faces.
pub fn lit_biome_rgb(
    biome: TerrainBiome,
    x: f32,
    z: f32,
    h_center: f32,
    compound_center: [f32; 2],
    compound_half: [f32; 2],
) -> [u8; 3] {
    let eps = 4.0_f32;
    let (hx, _) = sample_igi_terrain(x + eps, z, compound_center, compound_half);
    let (hz, _) = sample_igi_terrain(x, z + eps, compound_center, compound_half);

    let nx = h_center - hx;
    let ny = eps * 1.15;
    let nz = h_center - hz;
    let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-4);
    let n = [nx * inv_len, ny * inv_len, nz * inv_len];

    // Key sun from upper-left-front + subtle sky bounce
    let sun = [-0.55_f32, 0.72, -0.42];
    let s_len = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
    let ndotl = ((n[0] * sun[0] + n[1] * sun[1] + n[2] * sun[2]) / s_len).clamp(0.0, 1.0);
    let shade = 0.56 + ndotl * 0.56;

    let base = match biome {
        TerrainBiome::RiverBed => [40.0_f32, 64.0, 72.0],
        TerrainBiome::RoadShoulder => [112.0, 106.0, 90.0],
        TerrainBiome::MeadowGrass => [58.0, 86.0, 50.0],
        TerrainBiome::RidgeScree => [92.0, 90.0, 84.0],
        TerrainBiome::AlpineRock => [114.0, 122.0, 130.0],
        TerrainBiome::SnowCap => [212.0, 220.0, 228.0],
    };

    [
        (base[0] * shade).clamp(16.0, 244.0) as u8,
        (base[1] * shade).clamp(16.0, 244.0) as u8,
        (base[2] * shade).clamp(16.0, 244.0) as u8,
    ]
}

pub fn generate_outdoor_entities(
    world_w: f32,
    world_d: f32,
    compound_center: [f32; 2],
    compound_half: [f32; 2],
) -> Vec<WorldEntity> {
    let span = igi_horizon_span(world_w, world_d);
    let mut out = Vec::new();
    let step = 16.0_f32;
    let mut gx = 16.0_f32;
    while gx < span[0] - 16.0 {
        let mut gz = 16.0_f32;
        while gz < span[1] - 16.0 {
            let mut h = ((gx as u32).wrapping_mul(0x9E3779B1))
                ^ ((gz as u32).wrapping_mul(0x85EBCA6B))
                ^ 0xC2B2AE35_u32;
            h ^= h >> 16;
            h = h.wrapping_mul(0x7FEB352D);

            let jx = ((h % 100) as f32 / 100.0 - 0.5) * 9.0;
            let jz = (((h >> 8) % 100) as f32 / 100.0 - 0.5) * 9.0;
            let px = gx + jx;
            let pz = gz + jz;

            let in_compound = (px - compound_center[0]).abs() < compound_half[0] + 5.0
                && (pz - compound_center[1]).abs() < compound_half[1] + 5.0;
            let on_road = (px - compound_center[0]).abs() < 6.0;

            if !in_compound && !on_road {
                let (ty, biome) = sample_igi_terrain(px, pz, compound_center, compound_half);
                match biome {
                    TerrainBiome::MeadowGrass if (h % 4) == 0 => out.push(WorldEntity {
                        pos: [px, ty, pz],
                        radius: 2.2,
                        height: 10.5,
                        kind: EntityKind::PineTree,
                    }),
                    TerrainBiome::MeadowGrass | TerrainBiome::RoadShoulder if (h % 3) == 0 => {
                        out.push(WorldEntity {
                            pos: [px, ty, pz],
                            radius: 1.7,
                            height: 1.6,
                            kind: EntityKind::BushCluster,
                        });
                    }
                    TerrainBiome::RidgeScree if (h % 15) == 0 => out.push(WorldEntity {
                        pos: [px, ty, pz],
                        radius: 2.4,
                        height: 1.4,
                        kind: EntityKind::SandbagRun,
                    }),
                    _ => {}
                }
            }
            gz += step;
        }
        gx += step;
    }

    for offset in [-1.0_f32, 1.0_f32] {
        out.push(WorldEntity {
            pos: [
                compound_center[0] + offset * compound_half[0] * 0.55,
                0.0,
                compound_center[1] + compound_half[1] + 10.0,
            ],
            radius: 3.6,
            height: 6.2,
            kind: EntityKind::FuelTank,
        });
    }
    out.push(WorldEntity {
        pos: [
            compound_center[0],
            0.0,
            compound_center[1] + compound_half[1] + 16.0,
        ],
        radius: 0.9,
        height: 18.0,
        kind: EntityKind::AntennaMast,
    });
    out
}
