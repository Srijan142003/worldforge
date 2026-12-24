use crate::matrix_entities::{CardinalYaw, EntityBlueprint, PlacedMatrixEntity, SupportRule};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectorZone {
    pub name: String,
    pub min_xz: [i32; 2],
    pub max_xz: [i32; 2],
    pub elevation: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectorPickupAnchor {
    pub id: String,
    pub pos: [i32; 3],
    pub tag: String,
}

#[derive(Clone, Debug)]
pub struct IgiSectorMap {
    pub seed: u64,
    pub width: i32,
    pub depth: i32,
    pub floors: BTreeSet<(i32, i32, i32)>,
    pub solids: BTreeSet<(i32, i32, i32)>,
    pub zones: Vec<SectorZone>,
    pub placements: Vec<PlacedMatrixEntity>,
    pub pickups: Vec<SectorPickupAnchor>,
}

impl IgiSectorMap {
    /// Generates a temporary IGI-inspired military/industrial compound map.
    /// Defaults to 192x192 cells so software/egui rendering stays fast.
    pub fn generate_temp_igi(seed: u64, width: i32, depth: i32) -> Self {
        let w = width.max(64);
        let d = depth.max(64);
        let mut floors = BTreeSet::new();
        let mut solids = BTreeSet::new();

        // Base ground at y = -1 (support plane) and road spine along x = w/2 & z = d/2
        for z in 0..d {
            for x in 0..w {
                floors.insert((x, -1, z));
            }
        }

        // Perimeter wall with South (main), North (recon), and West (breach) gates
        let mid_x = w / 2;
        let mid_z = d / 2;
        for x in 0..w {
            let is_south_gate = (x - mid_x).abs() <= 3;
            let is_north_gate = (x - (w / 3)).abs() <= 2;
            for h in 0..3 {
                if !is_south_gate {
                    solids.insert((x, h, 0));
                }
                if !is_north_gate {
                    solids.insert((x, h, d - 1));
                }
            }
        }
        for z in 0..d {
            let is_west_gate = (z - mid_z).abs() <= 2;
            for h in 0..3 {
                if !is_west_gate {
                    solids.insert((0, h, z));
                }
                solids.insert((w - 1, h, z));
            }
        }

        // 4 corner watchtower bases
        let corners = [
            (2, 2),
            (w - 6, 2),
            (2, d - 6),
            (w - 6, d - 6),
        ];
        for (cx, cz) in corners {
            for dz in 0..4 {
                for dx in 0..4 {
                    for y in 0..6 {
                        solids.insert((cx + dx, y, cz + dz));
                    }
                }
            }
        }

        // Compound zones (HQ, Depot, Radar, Checkpoint)
        let zones = vec![
            SectorZone {
                name: "south_checkpoint".into(),
                min_xz: [mid_x - 14, 6],
                max_xz: [mid_x + 14, 24],
                elevation: 0,
            },
            SectorZone {
                name: "west_depot".into(),
                min_xz: [12, mid_z - 18],
                max_xz: [44, mid_z + 14],
                elevation: 0,
            },
            SectorZone {
                name: "east_radar".into(),
                min_xz: [w - 46, mid_z - 16],
                max_xz: [w - 14, mid_z + 18],
                elevation: 1,
            },
            SectorZone {
                name: "north_hq".into(),
                min_xz: [mid_x - 22, d - 48],
                max_xz: [mid_x + 22, d - 14],
                elevation: 0,
            },
        ];

        // Carve hollow compound shells with doorways
        for z_idx in &zones {
            for z in z_idx.min_xz[1]..=z_idx.max_xz[1] {
                for x in z_idx.min_xz[0]..=z_idx.max_xz[0] {
                    let on_edge = x == z_idx.min_xz[0]
                        || x == z_idx.max_xz[0]
                        || z == z_idx.min_xz[1]
                        || z == z_idx.max_xz[1];
                    let is_door = (x == (z_idx.min_xz[0] + z_idx.max_xz[0]) / 2
                        && (z == z_idx.min_xz[1] || z == z_idx.max_xz[1]))
                        || (z == (z_idx.min_xz[1] + z_idx.max_xz[1]) / 2
                            && (x == z_idx.min_xz[0] || x == z_idx.max_xz[0]));
                    if on_edge && !is_door {
                        for h in 0..4 {
                            solids.insert((x, h, z));
                        }
                    }
                }
            }
        }

        // Deterministic matrix placements & pickups using SplitMix64-style mixing
        let mut rng = seed ^ 0xA5A5_5A5A_1234_5678;
        let mut next_u64 = || {
            rng = rng.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = rng;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^ (z >> 31)
        };

        let mut placements = Vec::new();
        let mut instance_id = 1_u64;
        for (i, zone) in zones.iter().enumerate() {
            let cx = (zone.min_xz[0] + zone.max_xz[0]) / 2;
            let cz = (zone.min_xz[1] + zone.max_xz[1]) / 2;
            placements.push(PlacedMatrixEntity {
                instance_id,
                blueprint_id: if i == 3 { "command_console_mk1" } else { "supply_crate_3d" }.into(),
                origin: [cx, zone.elevation, cz],
                yaw: CardinalYaw::from_steps((next_u64() % 4) as u8),
                state_flags: 0,
                cell_overrides: Default::default(),
            });
            instance_id += 1;
        }

        let pickups = zones
            .iter()
            .enumerate()
            .map(|(i, zone)| SectorPickupAnchor {
                id: format!("igi_pickup_{}_{}", seed, i),
                pos: [
                    (zone.min_xz[0] + zone.max_xz[0]) / 2 + 2,
                    zone.elevation + 1,
                    (zone.min_xz[1] + zone.max_xz[1]) / 2,
                ],
                tag: if i == 3 { "intel_drive" } else { "ammo_cache" }.into(),
            })
            .collect();

        Self {
            seed,
            width: w,
            depth: d,
            floors,
            solids,
            zones,
            placements,
            pickups,
        }
    }


    /// 3D DDA (Amanatides & Woo) ray-voxel traversal against `self.solids`.
    /// Returns `true` if any solid cell intersects the segment from `from` to `to`
    /// (excluding the exact target cell containing `to` so pickups inside/on a
    /// marker voxel don't self-occlude).
    pub fn is_occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        let dx = to[0] - from[0];
        let dy = to[1] - from[1];
        let dz = to[2] - from[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if dist_sq <= 1e-6 {
            return false;
        }

        let mut x = from[0].floor() as i32;
        let mut y = from[1].floor() as i32;
        let mut z = from[2].floor() as i32;

        let target = (
            to[0].floor() as i32,
            to[1].floor() as i32,
            to[2].floor() as i32,
        );

        let step_x: i32 = if dx > 0.0 { 1 } else if dx < 0.0 { -1 } else { 0 };
        let step_y: i32 = if dy > 0.0 { 1 } else if dy < 0.0 { -1 } else { 0 };
        let step_z: i32 = if dz > 0.0 { 1 } else if dz < 0.0 { -1 } else { 0 };

        let inf = f32::INFINITY;
        let t_delta_x = if step_x != 0 { (step_x as f32) / dx } else { inf };
        let t_delta_y = if step_y != 0 { (step_y as f32) / dy } else { inf };
        let t_delta_z = if step_z != 0 { (step_z as f32) / dz } else { inf };

        let next_boundary_x = if step_x > 0 { (x + 1) as f32 } else { x as f32 };
        let next_boundary_y = if step_y > 0 { (y + 1) as f32 } else { y as f32 };
        let next_boundary_z = if step_z > 0 { (z + 1) as f32 } else { z as f32 };

        let mut t_max_x = if step_x != 0 { (next_boundary_x - from[0]) / dx } else { inf };
        let mut t_max_y = if step_y != 0 { (next_boundary_y - from[1]) / dy } else { inf };
        let mut t_max_z = if step_z != 0 { (next_boundary_z - from[2]) / dz } else { inf };

        // Guard against degenerate/non-finite steps on long segments
        let max_steps = ((dx.abs() + dy.abs() + dz.abs()).ceil() as usize).saturating_mul(3) + 16;

        for _ in 0..max_steps {
            if (x, y, z) == target {
                return false;
            }
            if self.solids.contains(&(x, y, z)) {
                return true;
            }

            if t_max_x <= t_max_y && t_max_x <= t_max_z {
                if t_max_x > 1.0 {
                    break;
                }
                x += step_x;
                t_max_x += t_delta_x;
            } else if t_max_y <= t_max_z {
                if t_max_y > 1.0 {
                    break;
                }
                y += step_y;
                t_max_y += t_delta_y;
            } else {
                if t_max_z > 1.0 {
                    break;
                }
                z += step_z;
                t_max_z += t_delta_z;
            }
        }

        false
    }

    pub fn sample_blueprint_meta() -> EntityBlueprint {
        EntityBlueprint {
            id: "supply_crate_3d".into(),
            category: "logistics".into(),
            dims: [2, 2, 2],
            palette: vec![[86, 98, 72, 255], [210, 175, 62, 255]],
            cells: vec![1; 8],
            sockets: vec![],
            support: SupportRule::FloorRequired,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_igi_sector_is_deterministic_and_has_zones() {
        let a = IgiSectorMap::generate_temp_igi(20261224, 256, 256);
        let b = IgiSectorMap::generate_temp_igi(20261224, 256, 256);
        assert_eq!(a.zones.len(), 4);
        assert_eq!(a.pickups.len(), 4);
        assert_eq!(a.solids, b.solids);
        assert_eq!(a.placements, b.placements);

        // South gate at mid_x = 96, z = 0 is open; wall at x = 90, z = 0 blocks LOS.
        let mid_x = (a.width / 2) as f32 + 0.5;
        assert!(!a.is_occluded([mid_x, 1.5, -2.0], [mid_x, 1.5, 4.0]));
        assert!(a.is_occluded([90.5, 1.5, -2.0], [90.5, 1.5, 4.0]));
        assert!(!a.is_occluded([10.0, 1.5, 10.0], [10.0, 1.5, 10.0]));
    }
}
