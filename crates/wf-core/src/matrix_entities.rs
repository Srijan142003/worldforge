use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardinalYaw {
    North = 0,
    East = 1,
    South = 2,
    West = 3,
}

impl CardinalYaw {
    pub fn from_steps(steps: u8) -> Self {
        match steps % 4 {
            0 => Self::North,
            1 => Self::East,
            2 => Self::South,
            _ => Self::West,
        }
    }

    pub fn rotate_xz(self, x: i32, z: i32, size_x: i32, size_z: i32) -> (i32, i32) {
        match self {
            Self::North => (x, z),
            Self::East => (size_z - 1 - z, x),
            Self::South => (size_x - 1 - x, size_z - 1 - z),
            Self::West => (z, size_x - 1 - x),
        }
    }

    pub fn footprint(self, dims: [u8; 3]) -> [i32; 3] {
        match self {
            Self::North | Self::South => [dims[0] as i32, dims[1] as i32, dims[2] as i32],
            Self::East | Self::West => [dims[2] as i32, dims[1] as i32, dims[0] as i32],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportRule {
    FloorRequired,
    WallMount,
    FreeFloating,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketSpec {
    pub name: String,
    pub local_pos: [i32; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityBlueprint {
    pub id: String,
    pub category: String,
    pub dims: [u8; 3],
    pub palette: Vec<[u8; 4]>, // RGBA
    /// Flattened index: x + dims[0] * (z + dims[2] * y), 0 = empty, palette_idx + 1 = filled
    pub cells: Vec<u16>,
    pub sockets: Vec<SocketSpec>,
    pub support: SupportRule,
}

impl EntityBlueprint {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.id.trim().is_empty() {
            return Err("blueprint id must not be empty");
        }
        if self.dims.iter().any(|&d| d == 0) {
            return Err("blueprint dimensions must be >= 1");
        }
        let expected = (self.dims[0] as usize)
            * (self.dims[1] as usize)
            * (self.dims[2] as usize);
        if self.cells.len() != expected {
            return Err("blueprint cell count does not match dims");
        }
        for &v in &self.cells {
            if v > 0 && (v as usize) > self.palette.len() {
                return Err("cell references out-of-range palette material");
            }
        }
        Ok(())
    }

    pub fn cell_at(&self, x: usize, y: usize, z: usize) -> u16 {
        let sx = self.dims[0] as usize;
        let sz = self.dims[2] as usize;
        self.cells[x + sx * (z + sz * y)]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedMatrixEntity {
    pub instance_id: u64,
    pub blueprint_id: String,
    pub origin: [i32; 3],
    pub yaw: CardinalYaw,
    pub state_flags: u32,
    pub cell_overrides: BTreeMap<usize, u16>,
}

pub fn can_place_matrix_entity(
    bp: &EntityBlueprint,
    origin: [i32; 3],
    yaw: CardinalYaw,
    occupied_floors: &[(i32, i32, i32)],
    occupied_solids: &[(i32, i32, i32)],
) -> Result<Vec<[i32; 3]>, &'static str> {
    bp.validate()?;
    let fp = yaw.footprint(bp.dims);
    let mut cells = Vec::with_capacity((fp[0] * fp[1] * fp[2]) as usize);

    for dy in 0..fp[1] {
        for dz in 0..fp[2] {
            for dx in 0..fp[0] {
                let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                if occupied_solids.contains(&(p[0], p[1], p[2])) {
                    return Err("target 3D matrix footprint overlaps existing solid");
                }
                cells.push(p);
            }
        }
    }

    if matches!(bp.support, SupportRule::FloorRequired) {
        for dz in 0..fp[2] {
            for dx in 0..fp[0] {
                let below = (origin[0] + dx, origin[1] - 1, origin[2] + dz);
                if !occupied_floors.contains(&below) {
                    return Err("missing floor support under entity footprint");
                }
            }
        }
    }

    Ok(cells)
}

#[derive(Clone, Debug, PartialEq)]
pub struct CharacterSpec {
    pub name: String,
    pub archetype: String,
    pub faction: String,
    pub height_scale: f32,
    pub torso_width: f32,
    pub torso_depth: f32,
    pub shoulder_ratio: f32,
    pub limb_length: f32,
    pub head_scale: f32,
    pub primary_rgba: [u8; 4],
    pub secondary_rgba: [u8; 4],
    pub trim_rgba: [u8; 4],
    pub visor_rgba: [u8; 4],
    pub gear_sockets: Vec<String>,
}

impl CharacterSpec {
    pub fn clamp_invariants(&mut self) {
        self.height_scale = self.height_scale.clamp(0.75, 1.35);
        self.torso_width = self.torso_width.clamp(0.65, 1.55);
        self.torso_depth = self.torso_depth.clamp(0.65, 1.45);
        self.shoulder_ratio = self.shoulder_ratio.clamp(0.75, 1.40);
        self.limb_length = self.limb_length.clamp(0.75, 1.30);
        self.head_scale = self.head_scale.clamp(0.75, 1.25);
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"name\":\"{}\",\"archetype\":\"{}\",\"faction\":\"{}\",\"height_scale\":{:.3},\"torso_width\":{:.3},\"torso_depth\":{:.3},\"shoulder_ratio\":{:.3},\"limb_length\":{:.3},\"head_scale\":{:.3},\"primary_rgba\":[{},{},{},{}],\"secondary_rgba\":[{},{},{},{}],\"trim_rgba\":[{},{},{},{}],\"visor_rgba\":[{},{},{},{}]}}",
            escape_json(&self.name),
            escape_json(&self.archetype),
            escape_json(&self.faction),
            self.height_scale,
            self.torso_width,
            self.torso_depth,
            self.shoulder_ratio,
            self.limb_length,
            self.head_scale,
            self.primary_rgba[0], self.primary_rgba[1], self.primary_rgba[2], self.primary_rgba[3],
            self.secondary_rgba[0], self.secondary_rgba[1], self.secondary_rgba[2], self.secondary_rgba[3],
            self.trim_rgba[0], self.trim_rgba[1], self.trim_rgba[2], self.trim_rgba[3],
            self.visor_rgba[0], self.visor_rgba[1], self.visor_rgba[2], self.visor_rgba[3],
        )
    }
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    fn next_f32_signed(&mut self) -> f32 {
        let unit = ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32);
        unit * 2.0 - 1.0
    }

    fn jitter_channel(&mut self, base: u8, variance: f32) -> u8 {
        let delta = self.next_f32_signed() * variance * 48.0;
        (base as f32 + delta).clamp(0.0, 255.0).round() as u8
    }
}

pub fn generate_npc_variants(
    template: &CharacterSpec,
    seed: u64,
    variance: f32,
    count: usize,
) -> Vec<CharacterSpec> {
    let v = variance.clamp(0.0, 1.0);
    let mut rng = SplitMix64(seed);
    let mut out = Vec::with_capacity(count);

    for i in 0..count {
        let mut npc = template.clone();
        npc.name = format!("{}-NPC-{:03}", template.archetype, i + 1);
        npc.height_scale += rng.next_f32_signed() * v * 0.14;
        npc.torso_width += rng.next_f32_signed() * v * 0.18;
        npc.torso_depth += rng.next_f32_signed() * v * 0.14;
        npc.shoulder_ratio += rng.next_f32_signed() * v * 0.15;
        npc.limb_length += rng.next_f32_signed() * v * 0.12;
        npc.head_scale += rng.next_f32_signed() * v * 0.08;

        for c in 0..3 {
            npc.primary_rgba[c] = rng.jitter_channel(template.primary_rgba[c], v);
            npc.secondary_rgba[c] = rng.jitter_channel(template.secondary_rgba[c], v);
            npc.trim_rgba[c] = rng.jitter_channel(template.trim_rgba[c], v);
        }
        npc.clamp_invariants();
        out.push(npc);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_placement_and_npc_generation_are_deterministic() {
        let bp = EntityBlueprint {
            id: "desk_mk1".into(),
            category: "furniture".into(),
            dims: [4, 2, 2],
            palette: vec![[130, 88, 52, 255]],
            cells: vec![1; 16],
            sockets: vec![SocketSpec {
                name: "lamp_mount".into(),
                local_pos: [1, 2, 1],
            }],
            support: SupportRule::FloorRequired,
        };
        let floors: Vec<(i32, i32, i32)> = (0..2)
            .flat_map(|x| (0..4).map(move |z| (x, -1, z)))
            .collect();
        assert!(can_place_matrix_entity(&bp, [0, 0, 0], CardinalYaw::East, &floors, &[]).is_ok());

        let base = CharacterSpec {
            name: "Vanguard".into(),
            archetype: "Recon".into(),
            faction: "Aegis".into(),
            height_scale: 1.0,
            torso_width: 1.0,
            torso_depth: 1.0,
            shoulder_ratio: 1.0,
            limb_length: 1.0,
            head_scale: 1.0,
            primary_rgba: [45, 70, 95, 255],
            secondary_rgba: [28, 32, 38, 255],
            trim_rgba: [220, 175, 65, 255],
            visor_rgba: [90, 230, 255, 255],
            gear_sockets: vec!["pack".into(), "holster".into()],
        };
        let a = generate_npc_variants(&base, 42, 0.5, 4);
        let b = generate_npc_variants(&base, 42, 0.5, 4);
        assert_eq!(a, b);
    }
}
