use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MAX_CHUNK_SIZE: i32 = 32;
pub const MAX_BOUNDS_CHUNKS: [i32; 3] = [8, 4, 8];
pub const MAX_PLAYERS: u8 = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta3D {
    pub name: String,
    pub mode: String,
    pub max_players: u8,
    pub tick_rate: u16,
    pub round_seconds: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FillBox3D {
    pub from: [i32; 3],
    pub to: [i32; 3],
    pub material: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spawn3D {
    pub pos: [f32; 3],
    pub team: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Archetype3D {
    pub id: String,
    pub label: String,
    pub speed: f32,
    pub radius: f32,
    pub height: f32,
    pub color: String,
    #[serde(default)]
    pub abilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity3D {
    pub id: String,
    pub kind: String,
    pub pos: [f32; 3],
    pub tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldData3D {
    pub chunk_size: i32,
    pub bounds_chunks: [i32; 3],
    #[serde(default)]
    pub palette: BTreeMap<String, String>,
    #[serde(default)]
    pub fills: Vec<FillBox3D>,
    #[serde(default)]
    pub spawns: Vec<Spawn3D>,
    #[serde(default)]
    pub archetypes: Vec<Archetype3D>,
    #[serde(default)]
    pub entities: Vec<Entity3D>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSpec3D {
    pub schema_version: u32,
    pub meta: Meta3D,
    pub world: WorldData3D,
    #[serde(default)]
    pub rules_rhai: String,
}

impl WorldSpec3D {
    pub fn starter() -> Self {
        let mut palette = BTreeMap::new();
        palette.insert("0".to_string(), "air".to_string());
        palette.insert("1".to_string(), "stone".to_string());
        palette.insert("2".to_string(), "boost_pad".to_string());
        palette.insert("3".to_string(), "hazard".to_string());
        palette.insert("4".to_string(), "goal".to_string());

        Self {
            schema_version: 2,
            meta: Meta3D {
                name: "SkyVoxel Starter".to_string(),
                mode: "arena_3d".to_string(),
                max_players: 8,
                tick_rate: 20,
                round_seconds: 180,
            },
            world: WorldData3D {
                chunk_size: 16,
                bounds_chunks: [2, 2, 2],
                palette,
                fills: vec![
                    FillBox3D {
                        from: [0, 0, 0],
                        to: [31, 0, 31],
                        material: 1,
                    },
                    FillBox3D {
                        from: [12, 1, 12],
                        to: [19, 1, 19],
                        material: 2,
                    },
                    FillBox3D {
                        from: [22, 1, 8],
                        to: [25, 1, 11],
                        material: 3,
                    },
                    FillBox3D {
                        from: [8, 1, 22],
                        to: [11, 1, 25],
                        material: 4,
                    },
                ],
                spawns: vec![
                    Spawn3D {
                        pos: [4.0, 2.0, 4.0],
                        team: "a".to_string(),
                    },
                    Spawn3D {
                        pos: [26.0, 2.0, 26.0],
                        team: "b".to_string(),
                    },
                ],
                archetypes: vec![
                    Archetype3D {
                        id: "strider".to_string(),
                        label: "Fast Strider".to_string(),
                        speed: 7.5,
                        radius: 0.45,
                        height: 1.75,
                        color: "#38bdf8".to_string(),
                        abilities: vec!["dash".to_string(), "double_jump".to_string()],
                    },
                    Archetype3D {
                        id: "bastion".to_string(),
                        label: "Heavy Bastion".to_string(),
                        speed: 4.5,
                        radius: 0.6,
                        height: 2.0,
                        color: "#f97316".to_string(),
                        abilities: vec!["shield".to_string()],
                    },
                ],
                entities: vec![
                    Entity3D {
                        id: "core_1".to_string(),
                        kind: "pickup".to_string(),
                        pos: [15.5, 2.0, 15.5],
                        tag: "energy_core".to_string(),
                    },
                    Entity3D {
                        id: "core_2".to_string(),
                        kind: "pickup".to_string(),
                        pos: [9.5, 2.0, 23.5],
                        tag: "energy_core".to_string(),
                    },
                    Entity3D {
                        id: "npc_archivist".to_string(),
                        kind: "npc".to_string(),
                        pos: [7.5, 1.0, 7.5],
                        tag: "Archivist: Gather both Energy Cores and reach the Goal pad!".to_string(),
                    },
                ],
            },
            rules_rhai: "fn on_tick(dt, elapsed_sec) {}\nfn on_pickup(player_id, entity_id, tag) {}"
                .to_string(),
        }
    }

    pub fn validate_and_clamp(&mut self) -> Result<(), String> {
        if self.schema_version != 2 {
            return Err(format!(
                "Unsupported schema_version: {} (expected 2)",
                self.schema_version
            ));
        }
        self.meta.max_players = self.meta.max_players.clamp(1, MAX_PLAYERS);
        self.meta.tick_rate = self.meta.tick_rate.clamp(10, 60);

        self.world.chunk_size = self.world.chunk_size.clamp(4, MAX_CHUNK_SIZE);
        for i in 0..3 {
            self.world.bounds_chunks[i] =
                self.world.bounds_chunks[i].clamp(1, MAX_BOUNDS_CHUNKS[i]);
        }

        let max_coord = [
            self.world.chunk_size * self.world.bounds_chunks[0] - 1,
            self.world.chunk_size * self.world.bounds_chunks[1] - 1,
            self.world.chunk_size * self.world.bounds_chunks[2] - 1,
        ];

        for fill in &mut self.world.fills {
            for axis in 0..3 {
                fill.from[axis] = fill.from[axis].clamp(0, max_coord[axis]);
                fill.to[axis] = fill.to[axis].clamp(0, max_coord[axis]);
                if fill.from[axis] > fill.to[axis] {
                    std::mem::swap(&mut fill.from[axis], &mut fill.to[axis]);
                }
            }
        }
        Ok(())
    }
}

pub fn normalize_multiline_paste(raw: &str) -> String {
    let mut s = raw.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = s.trim();
    if let Some(after_open) = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```JSON"))
        .or_else(|| trimmed.strip_prefix("```"))
    {
        let inner = after_open.strip_suffix("```").unwrap_or(after_open);
        s = inner.trim_start_matches('\n').trim_end_matches('\n').to_string();
    }
    s
}

pub fn pretty_print_json_str(input: &str) -> Result<String, String> {
    let cleaned = normalize_multiline_paste(input);
    let value: serde_json::Value = serde_json::from_str(&cleaned).map_err(|e| e.to_string())?;
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

pub fn ai_prompt_template_3d() -> String {
    r##"Generate ONLY valid JSON matching WorldForge 3D schema_version 2 (no markdown fences, no commentary).
Constraints:
- schema_version: 2
- meta.max_players: 1..16, tick_rate: 10..60
- world.chunk_size: 4..32, world.bounds_chunks: [1..8, 1..4, 1..8]
- Materials: 0=air, 1=stone, 2=boost_pad, 3=hazard, 4=goal
- Use "fills" (axis-aligned boxes) for terrain/structures instead of per-voxel lists.

Example:
{
  "schema_version": 2,
  "meta": { "name": "Arena", "mode": "tag_3d", "max_players": 8, "tick_rate": 20, "round_seconds": 180 },
  "world": {
    "chunk_size": 16,
    "bounds_chunks": [2, 2, 2],
    "palette": { "0": "air", "1": "stone", "2": "boost_pad", "3": "hazard", "4": "goal" },
    "fills": [{ "from": [0, 0, 0], "to": [31, 0, 31], "material": 1 }],
    "spawns": [{ "pos": [4.0, 2.0, 4.0], "team": "a" }],
    "archetypes": [{ "id": "strider", "label": "Fast Strider", "speed": 7.5, "radius": 0.45, "height": 1.75, "color": "#38bdf8", "abilities": ["dash"] }],
    "entities": [{ "id": "core_1", "kind": "pickup", "pos": [15.5, 2.0, 15.5], "tag": "energy_core" }]
  },
  "rules_rhai": "fn on_tick(dt, elapsed_sec) {}\nfn on_pickup(player_id, entity_id, tag) {}"
}

User request: "##
        .to_string()
}

#[derive(Debug, Clone)]
pub struct VoxelGrid3D {
    pub chunk_size: i32,
    pub bounds_chunks: [i32; 3],
    pub chunks: HashMap<[i32; 3], Vec<u8>>,
}

impl VoxelGrid3D {
    pub fn from_spec(spec: &WorldSpec3D) -> Self {
        let cs = spec.world.chunk_size.max(1);
        let bounds = spec.world.bounds_chunks;
        let mut grid = Self {
            chunk_size: cs,
            bounds_chunks: bounds,
            chunks: HashMap::new(),
        };
        for fill in &spec.world.fills {
            grid.fill_box(fill.from, fill.to, fill.material);
        }
        grid
    }

    fn in_bounds(&self, x: i32, y: i32, z: i32) -> bool {
        x >= 0
            && y >= 0
            && z >= 0
            && x < self.chunk_size * self.bounds_chunks[0]
            && y < self.chunk_size * self.bounds_chunks[1]
            && z < self.chunk_size * self.bounds_chunks[2]
    }

    fn local_index_for(cs: i32, lx: i32, ly: i32, lz: i32) -> usize {
        let cs = cs as usize;
        (ly as usize) * cs * cs + (lz as usize) * cs + (lx as usize)
    }

    pub fn material_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if !self.in_bounds(x, y, z) {
            return 0;
        }
        let cs = self.chunk_size;
        let cc = [x.div_euclid(cs), y.div_euclid(cs), z.div_euclid(cs)];
        match self.chunks.get(&cc) {
            Some(data) => data[Self::local_index_for(cs, x.rem_euclid(cs), y.rem_euclid(cs), z.rem_euclid(cs))],
            None => 0,
        }
    }

    pub fn fill_box(&mut self, from: [i32; 3], to: [i32; 3], material: u8) {
        let cs = self.chunk_size;
        let volume = (cs as usize) * (cs as usize) * (cs as usize);
        for y in from[1]..=to[1] {
            for z in from[2]..=to[2] {
                for x in from[0]..=to[0] {
                    if !self.in_bounds(x, y, z) {
                        continue;
                    }
                    let cc = [x.div_euclid(cs), y.div_euclid(cs), z.div_euclid(cs)];
                    let chunk = self.chunks.entry(cc).or_insert_with(|| vec![0; volume]);
                    let idx = Self::local_index_for(cs, x.rem_euclid(cs), y.rem_euclid(cs), z.rem_euclid(cs));
                    chunk[idx] = material;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SimInput3D {
    pub move_xz: [f32; 2],
    pub jump: bool,
    pub dash: bool,
    pub interact: bool,
    pub climb: bool,
    pub grab: bool,
    pub throw_item: bool,
    pub place_block: bool,
    pub look_dir: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileEvent3D {
    None,
    Boosted,
    HazardRespawn,
    GoalScored,
    PickupCollected,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RuleHookEvent<'a> {
    Tick { dt: f32, elapsed_sec: f64 },
    Pickup { entity_id: &'a str, tag: &'a str },
    Goal { score: u32 },
    Hazard { respawns: u32 },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RuleAction {
    pub bonus_score: u32,
    pub boost_sec: f32,
    pub force_respawn: bool,
    pub message: Option<String>,
}

pub fn eval_rule_hooks(rules_source: &str, event: RuleHookEvent<'_>) -> RuleAction {
    let mut action = RuleAction::default();
    let hook_prefix = match event {
        RuleHookEvent::Tick { .. } => "on_tick:",
        RuleHookEvent::Pickup { .. } => "on_pickup:",
        RuleHookEvent::Goal { .. } => "on_goal:",
        RuleHookEvent::Hazard { .. } => "on_hazard:",
    };

    for line in rules_source.lines() {
        let trimmed = line.trim().trim_start_matches("//").trim();
        let Some(rest) = trimmed.strip_prefix(hook_prefix) else {
            continue;
        };
        for directive in rest.split(';') {
            let d = directive.trim();
            if d.is_empty() {
                continue;
            }
            if let Some(val) = d.strip_prefix("bonus_score=") {
                if let Ok(n) = val.trim().parse::<u32>() {
                    action.bonus_score = action.bonus_score.saturating_add(n);
                }
            } else if let Some(val) = d.strip_prefix("boost_sec=") {
                if let Ok(sec) = val.trim().parse::<f32>() {
                    if sec.is_finite() && sec > 0.0 {
                        action.boost_sec = action.boost_sec.max(sec.min(10.0));
                    }
                }
            } else if d == "respawn" {
                action.force_respawn = true;
            } else if let Some(msg) = d.strip_prefix("log=") {
                action.message = Some(msg.trim().trim_matches('"').to_string());
            }
        }
    }

    action
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysItem3D {
    pub id: u64,
    pub material: u8,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub grounded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaycastHit3D {
    pub voxel: [i32; 3],
    pub normal: [i32; 3],
    pub material: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SimStats3D {
    pub fixed_ticks: u64,
    pub collision_checks: u64,
    pub dirty_chunk_count: usize,
    pub last_hit_voxel: Option<[i32; 3]>,
}

#[derive(Debug, Clone)]
pub struct SimSnapshot3D {
    pub tick: u64,
    pub elapsed_sec: f64,
    pub player_pos: [f32; 3],
    pub player_vel_xz: [f32; 2],
    pub player_vel_y: f32,
    pub player_facing_rad: f32,
    pub grounded: bool,
    pub health: f32,
    pub stamina: f32,
    pub score: u32,
    pub respawns: u32,
    pub pickups_collected: u32,
    pub picked_up_ids: Vec<String>,
}

pub struct CpuSim3D {
    pub spec: WorldSpec3D,
    pub grid: VoxelGrid3D,
    pub tick: u64,
    pub elapsed_sec: f64,
    pub accumulator_sec: f64,
    pub dirty_chunks: HashSet<[i32; 3]>,
    pub picked_up_ids: HashSet<String>,
    pub pickups_collected: u32,
    pub last_pickup_tag: Option<String>,
    pub player_pos: [f32; 3],
    pub player_vel_xz: [f32; 2],
    pub player_vel_y: f32,
    pub player_facing_rad: f32,
    pub grounded: bool,
    pub coyote_timer_sec: f32,
    pub jump_buffer_sec: f32,
    pub jumps_used: u8,
    pub health: f32,
    pub max_health: f32,
    pub stamina: f32,
    pub max_stamina: f32,
    pub invuln_timer_sec: f32,
    pub boost_timer_sec: f32,
    pub dash_cooldown_sec: f32,
    pub active_dialogue: Option<String>,
    pub nearby_interactable: Option<String>,
    pub npc_facing_rad: f32,
    pub npc_bob_phase: f32,
    pub walk_cycle_phase: f32,
    pub swing_timer_sec: f32,
    pub is_climbing: bool,
    pub held_block: Option<u8>,
    pub phys_items: Vec<PhysItem3D>,
    next_item_id: u64,
    pub score: u32,
    pub respawns: u32,
    pub last_event: TileEvent3D,
    pub selected_archetype: usize,
    pub stats: SimStats3D,
}

impl CpuSim3D {
    pub fn new(mut spec: WorldSpec3D) -> Result<Self, String> {
        spec.validate_and_clamp()?;
        let grid = VoxelGrid3D::from_spec(&spec);
        let start_pos = spec
            .world
            .spawns
            .first()
            .map(|s| s.pos)
            .unwrap_or([2.0, 2.0, 2.0]);

        let mut dirty_chunks = HashSet::new();
        let cs = spec.world.chunk_size;
        for fill in &spec.world.fills {
            Self::collect_dirty_chunks(&mut dirty_chunks, cs, fill.from, fill.to);
        }

        Ok(Self {
            spec,
            grid,
            tick: 0,
            elapsed_sec: 0.0,
            accumulator_sec: 0.0,
            dirty_chunks,
            picked_up_ids: HashSet::new(),
            pickups_collected: 0,
            last_pickup_tag: None,
            player_pos: start_pos,
            player_vel_xz: [0.0, 0.0],
            player_vel_y: 0.0,
            player_facing_rad: 0.0,
            grounded: false,
            coyote_timer_sec: 0.0,
            jump_buffer_sec: 0.0,
            jumps_used: 0,
            health: 100.0,
            max_health: 100.0,
            stamina: 100.0,
            max_stamina: 100.0,
            invuln_timer_sec: 0.0,
            boost_timer_sec: 0.0,
            dash_cooldown_sec: 0.0,
            active_dialogue: None,
            nearby_interactable: None,
            npc_facing_rad: 0.0,
            npc_bob_phase: 0.0,
            walk_cycle_phase: 0.0,
            swing_timer_sec: 0.0,
            is_climbing: false,
            held_block: Some(1),
            phys_items: Vec::new(),
            next_item_id: 1,
            score: 0,
            respawns: 0,
            last_event: TileEvent3D::None,
            selected_archetype: 0,
            stats: SimStats3D::default(),
        })
    }

    fn collect_dirty_chunks(
        dirty: &mut HashSet<[i32; 3]>,
        cs: i32,
        from: [i32; 3],
        to: [i32; 3],
    ) {
        let cs = cs.max(1);
        let cx0 = from[0].div_euclid(cs);
        let cy0 = from[1].div_euclid(cs);
        let cz0 = from[2].div_euclid(cs);
        let cx1 = to[0].div_euclid(cs);
        let cy1 = to[1].div_euclid(cs);
        let cz1 = to[2].div_euclid(cs);
        for cx in cx0..=cx1 {
            for cy in cy0..=cy1 {
                for cz in cz0..=cz1 {
                    dirty.insert([cx, cy, cz]);
                }
            }
        }
    }

    pub fn mark_fill_dirty(&mut self, from: [i32; 3], to: [i32; 3]) {
        Self::collect_dirty_chunks(&mut self.dirty_chunks, self.spec.world.chunk_size, from, to);
    }

    pub fn apply_fill_box(&mut self, mut fill: FillBox3D) {
        let max_coord = [
            self.spec.world.chunk_size * self.spec.world.bounds_chunks[0] - 1,
            self.spec.world.chunk_size * self.spec.world.bounds_chunks[1] - 1,
            self.spec.world.chunk_size * self.spec.world.bounds_chunks[2] - 1,
        ];
        for axis in 0..3 {
            fill.from[axis] = fill.from[axis].clamp(0, max_coord[axis]);
            fill.to[axis] = fill.to[axis].clamp(0, max_coord[axis]);
            if fill.from[axis] > fill.to[axis] {
                std::mem::swap(&mut fill.from[axis], &mut fill.to[axis]);
            }
        }
        self.grid.fill_box(fill.from, fill.to, fill.material);
        self.mark_fill_dirty(fill.from, fill.to);
        self.spec.world.fills.push(fill);
    }

    pub fn respawn_player(&mut self) {
        let spawn = self
            .spec
            .world
            .spawns
            .first()
            .map(|s| s.pos)
            .unwrap_or([2.0, 2.0, 2.0]);
        let sx = spawn[0].floor() as i32;
        let sz = spawn[2].floor() as i32;
        let mut highest_solid: Option<i32> = None;
        for y in 0..=12 {
            if self.material_at(sx, y, sz) != 0 {
                highest_solid = Some(y);
            }
        }
        let deck_y = highest_solid.map(|y| (y + 1) as f32).unwrap_or(1.0);
        let safe_y = spawn[1].max(deck_y).max(1.0);
        self.player_pos = [spawn[0], safe_y, spawn[2]];
        self.player_vel_xz = [0.0, 0.0];
        self.player_vel_y = 0.0;
        self.grounded = false;
        self.coyote_timer_sec = 0.0;
        self.jump_buffer_sec = 0.0;
        self.jumps_used = 0;
        self.health = self.max_health;
        self.stamina = self.max_stamina;
        self.invuln_timer_sec = 1.0;
        self.boost_timer_sec = 0.0;
        self.respawns += 1;
    }

    pub fn step_frame(&mut self, dt_sec: f32, input: SimInput3D) {
        let tick_dt = 1.0 / (self.spec.meta.tick_rate.max(1) as f64);
        self.accumulator_sec += dt_sec.max(0.0) as f64;

        let mut steps = 0;
        while self.accumulator_sec >= tick_dt && steps < 4 {
            self.accumulator_sec -= tick_dt;
            self.fixed_tick(tick_dt as f32, input);
            steps += 1;
        }
    }

    fn current_archetype(&self) -> Option<&Archetype3D> {
        self.spec.world.archetypes.get(self.selected_archetype)
    }

    pub fn is_solid_voxel(&self, x: i32, y: i32, z: i32) -> bool {
        self.material_at(x, y, z) == 1
    }

    fn aabb_collides_solid(&self, cx: f32, y_min: f32, y_max: f32, cz: f32, radius: f32) -> bool {
        let eps = 0.001;
        let x0 = (cx - radius + eps).floor() as i32;
        let x1 = (cx + radius - eps).floor() as i32;
        let z0 = (cz - radius + eps).floor() as i32;
        let z1 = (cz + radius - eps).floor() as i32;
        let y0 = (y_min + eps).floor() as i32;
        let y1 = (y_max - eps).floor() as i32;

        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if self.is_solid_voxel(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn fixed_tick(&mut self, dt: f32, input: SimInput3D) {
        self.last_event = TileEvent3D::None;
        self.boost_timer_sec = (self.boost_timer_sec - dt).max(0.0);
        self.dash_cooldown_sec = (self.dash_cooldown_sec - dt).max(0.0);
        self.invuln_timer_sec = (self.invuln_timer_sec - dt).max(0.0);
        self.swing_timer_sec = (self.swing_timer_sec - dt).max(0.0);
        self.is_climbing = false;
        self.coyote_timer_sec = if self.grounded {
            0.12
        } else {
            (self.coyote_timer_sec - dt).max(0.0)
        };
        if input.jump {
            self.jump_buffer_sec = 0.12;
        } else {
            self.jump_buffer_sec = (self.jump_buffer_sec - dt).max(0.0);
        }
        self.stamina = (self.stamina + 22.0 * dt).min(self.max_stamina);

        let arch = self.current_archetype().cloned();
        let base_speed = arch.as_ref().map(|a| a.speed).unwrap_or(6.0);
        let radius = arch.as_ref().map(|a| a.radius).unwrap_or(0.45).clamp(0.2, 0.9);
        let height = arch.as_ref().map(|a| a.height).unwrap_or(1.75).clamp(0.9, 2.5);
        let has_double_jump = arch
            .as_ref()
            .map(|a| a.abilities.iter().any(|ab| ab == "double_jump"))
            .unwrap_or(false);
        let has_dash = arch
            .as_ref()
            .map(|a| a.abilities.iter().any(|ab| ab == "dash"))
            .unwrap_or(false);

        let mut dir_x = input.move_xz[0];
        let mut dir_z = input.move_xz[1];
        let mag = (dir_x * dir_x + dir_z * dir_z).sqrt();
        if mag > 1.0 {
            dir_x /= mag;
            dir_z /= mag;
        }

        if has_dash && input.dash && self.dash_cooldown_sec <= 0.0 && self.stamina >= 30.0 {
            self.boost_timer_sec = self.boost_timer_sec.max(0.35);
            self.dash_cooldown_sec = 1.2;
            self.stamina = (self.stamina - 30.0).max(0.0);
        }

        let speed_mult = if self.boost_timer_sec > 0.0 { 1.65 } else { 1.0 };
        let max_speed = base_speed * speed_mult;
        let accel = if self.grounded { 48.0 } else { 18.0 };
        let drag = if self.grounded { 14.0 } else { 3.0 };

        let target_vx = dir_x * max_speed;
        let target_vz = dir_z * max_speed;
        if mag > 0.01 {
            self.player_vel_xz[0] += (target_vx - self.player_vel_xz[0]) * (accel * dt).min(1.0);
            self.player_vel_xz[1] += (target_vz - self.player_vel_xz[1]) * (accel * dt).min(1.0);
            self.player_facing_rad = dir_z.atan2(dir_x);
        } else {
            let damp = (1.0 - drag * dt).max(0.0);
            self.player_vel_xz[0] *= damp;
            self.player_vel_xz[1] *= damp;
            if self.player_vel_xz[0].abs() < 0.01 {
                self.player_vel_xz[0] = 0.0;
            }
            if self.player_vel_xz[1].abs() < 0.01 {
                self.player_vel_xz[1] = 0.0;
            }
        }

        let max_x = (self.spec.world.chunk_size * self.spec.world.bounds_chunks[0]) as f32 - radius;
        let max_z = (self.spec.world.chunk_size * self.spec.world.bounds_chunks[2]) as f32 - radius;

        // Axis-separated X then Z collision with 1-voxel auto step-up when grounded.
        let target_x =
            (self.player_pos[0] + self.player_vel_xz[0] * dt).clamp(radius, max_x);
        let y_min = self.player_pos[1];
        let y_max = y_min + height;
        if !self.aabb_collides_solid(target_x, y_min, y_max, self.player_pos[2], radius) {
            self.player_pos[0] = target_x;
        } else if self.grounded
            && !self.aabb_collides_solid(target_x, y_min + 1.0, y_max + 1.0, self.player_pos[2], radius)
        {
            self.player_pos[0] = target_x;
            self.player_pos[1] += 1.0;
        }

        let target_z =
            (self.player_pos[2] + self.player_vel_xz[1] * dt).clamp(radius, max_z);
        let y_min = self.player_pos[1];
        let y_max = y_min + height;
        if !self.aabb_collides_solid(self.player_pos[0], y_min, y_max, target_z, radius) {
            self.player_pos[2] = target_z;
        } else if self.grounded
            && !self.aabb_collides_solid(self.player_pos[0], y_min + 1.0, y_max + 1.0, target_z, radius)
        {
            self.player_pos[2] = target_z;
            self.player_pos[1] += 1.0;
        }

        // Climbable walls & ledge mantle when pressing against a solid block.
        let probe_x = (self.player_pos[0] + self.player_facing_rad.cos() * (radius + 0.18)).floor() as i32;
        let probe_z = (self.player_pos[2] + self.player_facing_rad.sin() * (radius + 0.18)).floor() as i32;
        let foot_y = self.player_pos[1].floor() as i32;
        let wall_in_front = self.material_at(probe_x, foot_y, probe_z) != 0;
        let wall_above = self.material_at(probe_x, foot_y + 1, probe_z) != 0;

        if input.climb && wall_in_front && self.stamina > 5.0 {
            self.is_climbing = true;
            self.player_vel_y = 4.6;
            self.grounded = false;
            self.stamina = (self.stamina - 16.0 * dt).max(0.0);
        } else if !self.grounded && wall_in_front && !wall_above && self.player_vel_y > -1.5 && mag > 0.1 {
            // Ledge mantle boost onto 1-block-higher edge
            self.player_vel_y = self.player_vel_y.max(5.5);
        }

        // Grab / Pick up block or physical item (G)
        if input.grab {
            self.swing_timer_sec = 0.28;
            let eye = [self.player_pos[0], self.player_pos[1] + 1.4, self.player_pos[2]];
            let mut picked_item_idx = None;
            for (idx, it) in self.phys_items.iter().enumerate() {
                let dx = it.pos[0] - self.player_pos[0];
                let dy = it.pos[1] - self.player_pos[1];
                let dz = it.pos[2] - self.player_pos[2];
                if dx * dx + dy * dy + dz * dz <= 2.8_f32.powi(2) {
                    picked_item_idx = Some(idx);
                    break;
                }
            }
            if let Some(idx) = picked_item_idx {
                let it = self.phys_items.remove(idx);
                self.held_block = Some(it.material);
            } else if let Some(hit) = self.raycast_voxel(eye, input.look_dir, 6.0) {
                if hit.voxel[1] > 0 && hit.material != 0 {
                    self.held_block = Some(hit.material);
                    self.apply_fill_box(FillBox3D {
                        from: hit.voxel,
                        to: hit.voxel,
                        material: 0,
                    });
                }
            }
        }

        // Throw held block as a physical projectile (T)
        if input.throw_item {
            if let Some(mat) = self.held_block.take() {
                self.swing_timer_sec = 0.3;
                let ld = input.look_dir;
                let len = (ld[0] * ld[0] + ld[1] * ld[1] + ld[2] * ld[2]).sqrt().max(1e-4);
                let dir = [ld[0] / len, ld[1] / len, ld[2] / len];
                let id = self.next_item_id;
                self.next_item_id += 1;
                self.phys_items.push(PhysItem3D {
                    id,
                    material: mat,
                    pos: [
                        self.player_pos[0] + dir[0] * 0.85,
                        self.player_pos[1] + 1.35 + dir[1] * 0.4,
                        self.player_pos[2] + dir[2] * 0.85,
                    ],
                    vel: [dir[0] * 11.5, dir[1] * 9.0 + 3.0, dir[2] * 11.5],
                    grounded: false,
                });
            }
        }

        // Place held block onto targeted voxel face (P)
        if input.place_block {
            if let Some(mat) = self.held_block {
                let eye = [self.player_pos[0], self.player_pos[1] + 1.4, self.player_pos[2]];
                if let Some(hit) = self.raycast_voxel(eye, input.look_dir, 6.0) {
                    let target = [
                        hit.voxel[0] + hit.normal[0],
                        hit.voxel[1] + hit.normal[1],
                        hit.voxel[2] + hit.normal[2],
                    ];
                    if target[1] >= 0 && self.material_at(target[0], target[1], target[2]) == 0 {
                        self.swing_timer_sec = 0.25;
                        self.apply_fill_box(FillBox3D {
                            from: target,
                            to: target,
                            material: mat,
                        });
                    }
                }
            }
        }

        // Step physical thrown items (gravity, bounce, voxel settling)
        for it in &mut self.phys_items {
            if it.grounded {
                continue;
            }
            it.vel[1] -= 19.6 * dt;
            let nx = it.pos[0] + it.vel[0] * dt;
            let ny = it.pos[1] + it.vel[1] * dt;
            let nz = it.pos[2] + it.vel[2] * dt;

            if self.grid.material_at(nx.floor() as i32, it.pos[1].floor() as i32, it.pos[2].floor() as i32) != 0 {
                it.vel[0] = -it.vel[0] * 0.4;
            } else {
                it.pos[0] = nx;
            }
            if self.grid.material_at(it.pos[0].floor() as i32, it.pos[1].floor() as i32, nz.floor() as i32) != 0 {
                it.vel[2] = -it.vel[2] * 0.4;
            } else {
                it.pos[2] = nz;
            }
            if self.grid.material_at(it.pos[0].floor() as i32, ny.floor() as i32, it.pos[2].floor() as i32) != 0 {
                if it.vel[1].abs() < 1.8 {
                    it.vel = [0.0, 0.0, 0.0];
                    it.pos[1] = ny.floor() + 1.0;
                    it.grounded = true;
                } else {
                    it.vel[1] = -it.vel[1] * 0.45;
                    it.vel[0] *= 0.7;
                    it.vel[2] *= 0.7;
                }
            } else {
                it.pos[1] = ny;
            }
        }

        // Walk cycle animation phase
        let h_speed = (self.player_vel_xz[0] * self.player_vel_xz[0]
            + self.player_vel_xz[1] * self.player_vel_xz[1])
            .sqrt();
        if self.grounded && h_speed > 0.2 {
            self.walk_cycle_phase = (self.walk_cycle_phase + h_speed * dt * 2.2) % std::f32::consts::TAU;
        } else if self.is_climbing {
            self.walk_cycle_phase = (self.walk_cycle_phase + dt * 8.0) % std::f32::consts::TAU;
        }

        // Jump + coyote time + jump buffer + double jump.
        if self.jump_buffer_sec > 0.0 {
            let max_jumps = if has_double_jump { 2 } else { 1 };
            if self.grounded || self.coyote_timer_sec > 0.0 {
                self.player_vel_y = 8.0;
                self.grounded = false;
                self.coyote_timer_sec = 0.0;
                self.jump_buffer_sec = 0.0;
                self.jumps_used = 1;
            } else if input.jump && self.jumps_used < max_jumps {
                self.player_vel_y = 7.2;
                self.jump_buffer_sec = 0.0;
                self.jumps_used += 1;
            }
        }

        // Vertical gravity + AABB floor/ceiling collision.
        let gravity = -19.6;
        self.player_vel_y = (self.player_vel_y + gravity * dt).max(-24.0);
        let next_y = self.player_pos[1] + self.player_vel_y * dt;

        if self.player_vel_y <= 0.0 {
            let below_y = (next_y - 0.05).floor() as i32;
            let hit_floor = below_y < 0
                || self.aabb_collides_solid(
                    self.player_pos[0],
                    below_y as f32,
                    (below_y + 1) as f32,
                    self.player_pos[2],
                    radius * 0.9,
                );
            if hit_floor {
                self.player_pos[1] = (below_y + 1) as f32;
                self.player_vel_y = 0.0;
                self.grounded = true;
                self.jumps_used = 0;
            } else {
                self.player_pos[1] = next_y;
                self.grounded = false;
            }
        } else if self.aabb_collides_solid(
            self.player_pos[0],
            next_y,
            next_y + height,
            self.player_pos[2],
            radius * 0.9,
        ) {
            self.player_vel_y = 0.0;
            self.grounded = false;
        } else {
            self.player_pos[1] = next_y;
            self.grounded = false;
        }

        // Pickup collection & NPC proximity dialogue.
        let mut collected_now = Vec::new();
        self.nearby_interactable = None;
        for ent in &self.spec.world.entities {
            if ent.kind == "npc" {
                let dx = self.player_pos[0] - ent.pos[0];
                let dz = self.player_pos[2] - ent.pos[2];
                let dist_sq = dx * dx + dz * dz;
                if dist_sq <= 5.5_f32.powi(2) {
                    self.npc_facing_rad = dz.atan2(dx);
                }
                if dist_sq <= 3.0_f32.powi(2) {
                    self.nearby_interactable = Some(ent.tag.clone());
                    if input.interact {
                        self.active_dialogue = Some(ent.tag.clone());
                    }
                }
                continue;
            }
            if self.picked_up_ids.contains(&ent.id) {
                continue;
            }
            let dx = self.player_pos[0] - ent.pos[0];
            let dy = self.player_pos[1] - ent.pos[1];
            let dz = self.player_pos[2] - ent.pos[2];
            if (dx * dx + dy * dy + dz * dz) <= 1.6_f32.powi(2) {
                collected_now.push((ent.id.clone(), ent.tag.clone()));
            }
        }
        if self.nearby_interactable.is_none() {
            self.active_dialogue = None;
        }
        for (id, tag) in collected_now {
            self.picked_up_ids.insert(id.clone());
            self.pickups_collected += 1;
            self.score += 1;
            self.last_pickup_tag = Some(tag.clone());
            self.last_event = TileEvent3D::PickupCollected;
            let act = eval_rule_hooks(
                &self.spec.rules_rhai,
                RuleHookEvent::Pickup {
                    entity_id: &id,
                    tag: &tag,
                },
            );
            self.score = self.score.saturating_add(act.bonus_score);
            if act.boost_sec > 0.0 {
                self.boost_timer_sec = self.boost_timer_sec.max(act.boost_sec);
            }
            if act.force_respawn {
                self.respawn_player();
            }
        }

        // Floor / hazard / boost / goal tile effects.
        let px = self.player_pos[0].floor() as i32;
        let pz = self.player_pos[2].floor() as i32;
        let foot_y = (self.player_pos[1] - 0.5).floor().max(0.0) as i32;
        let mat_under = self.material_at(px, foot_y, pz);
        let mat_at = self.material_at(px, self.player_pos[1].floor() as i32, pz);
        let mat = if mat_at != 0 { mat_at } else { mat_under };

        match mat {
            2 => {
                self.boost_timer_sec = self.boost_timer_sec.max(1.2);
                if self.last_event == TileEvent3D::None {
                    self.last_event = TileEvent3D::Boosted;
                }
            }
            3 => {
                self.last_event = TileEvent3D::HazardRespawn;
                self.respawn_player();
            }
            4 => {
                self.score += 1;
                self.last_event = TileEvent3D::GoalScored;
                self.respawn_player();
            }
            _ => {}
        }

        if self.player_pos[1] < 0.5 && self.material_at(px, 1, pz) != 0 {
            self.player_pos[1] = 2.0;
            self.player_vel_y = 0.0;
            self.grounded = true;
        }
        if self.player_pos[1] < -4.0 {
            self.last_event = TileEvent3D::HazardRespawn;
            self.respawn_player();
        }

        // Anti-body-clip terrain clamp: keep player above solid voxel column & inside safe sector margin
        let bx = self.player_pos[0].floor() as i32;
        let bz = self.player_pos[2].floor() as i32;
        let foot_voxel_y = self.player_pos[1].floor() as i32;
        if foot_voxel_y >= 0 && self.material_at(bx, foot_voxel_y, bz) != 0 {
            let mut top_y = foot_voxel_y;
            while top_y < foot_voxel_y + 6 && self.material_at(bx, top_y + 1, bz) != 0 {
                top_y += 1;
            }
            let eject_y = (top_y + 1) as f32;
            if eject_y - self.player_pos[1] <= 3.0 {
                self.player_pos[1] = eject_y;
                self.player_vel_y = self.player_vel_y.max(0.0);
                self.grounded = true;
            }
        }
        // Final anti-under-deck clamp: lift sub-deck Y above any solid stack or floor datum
        let cx = self.player_pos[0].floor() as i32;
        let cz = self.player_pos[2].floor() as i32;
        if self.player_pos[1] < 0.75 {
            let mut roof_y: Option<i32> = None;
            for y in 0..=12 {
                if self.material_at(cx, y, cz) != 0 {
                    roof_y = Some(y);
                }
            }
            let target_y = roof_y.map(|ry| (ry + 1) as f32).unwrap_or(1.0);
            if self.player_pos[1] < target_y {
                self.player_pos[1] = target_y;
                self.player_vel_y = 0.0;
                self.grounded = true;
            }
        }

        let tick_act = eval_rule_hooks(
            &self.spec.rules_rhai,
            RuleHookEvent::Tick {
                dt,
                elapsed_sec: self.elapsed_sec,
            },
        );
        self.score = self.score.saturating_add(tick_act.bonus_score);
        if tick_act.boost_sec > 0.0 {
            self.boost_timer_sec = self.boost_timer_sec.max(tick_act.boost_sec);
        }

        self.npc_bob_phase = (self.npc_bob_phase + dt * 3.0) % std::f32::consts::TAU;
        self.stats.fixed_ticks += 1;
        self.stats.collision_checks += 3;
        self.stats.dirty_chunk_count = self.dirty_chunks.len();
        self.tick += 1;
        self.elapsed_sec += dt as f64;
    }

    pub fn material_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.grid.material_at(x, y, z)
    }

    pub fn raycast_voxel(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
    ) -> Option<RaycastHit3D> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if len < 1e-5 {
            return None;
        }
        let step_dir = [dir[0] / len, dir[1] / len, dir[2] / len];
        let step_size = 0.1_f32;
        let mut dist = 0.0_f32;
        let mut prev_voxel = [
            origin[0].floor() as i32,
            origin[1].floor() as i32,
            origin[2].floor() as i32,
        ];

        while dist <= max_dist {
            let p = [
                origin[0] + step_dir[0] * dist,
                origin[1] + step_dir[1] * dist,
                origin[2] + step_dir[2] * dist,
            ];
            let v = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
            if v != prev_voxel {
                let mat = self.material_at(v[0], v[1], v[2]);
                if mat != 0 {
                    let normal = [
                        prev_voxel[0] - v[0],
                        prev_voxel[1] - v[1],
                        prev_voxel[2] - v[2],
                    ];
                    return Some(RaycastHit3D {
                        voxel: v,
                        normal,
                        material: mat,
                    });
                }
                prev_voxel = v;
            }
            dist += step_size;
        }
        None
    }

    pub fn query_entities_in_radius(&self, center: [f32; 3], radius: f32) -> Vec<&Entity3D> {
        let r2 = radius * radius;
        self.spec
            .world
            .entities
            .iter()
            .filter(|e| {
                let dx = e.pos[0] - center[0];
                let dy = e.pos[1] - center[1];
                let dz = e.pos[2] - center[2];
                dx * dx + dy * dy + dz * dz <= r2
            })
            .collect()
    }

    pub fn capture_snapshot(&self) -> SimSnapshot3D {
        SimSnapshot3D {
            tick: self.tick,
            elapsed_sec: self.elapsed_sec,
            player_pos: self.player_pos,
            player_vel_xz: self.player_vel_xz,
            player_vel_y: self.player_vel_y,
            player_facing_rad: self.player_facing_rad,
            grounded: self.grounded,
            health: self.health,
            stamina: self.stamina,
            score: self.score,
            respawns: self.respawns,
            pickups_collected: self.pickups_collected,
            picked_up_ids: self.picked_up_ids.iter().cloned().collect(),
        }
    }

    pub fn restore_snapshot(&mut self, snap: &SimSnapshot3D) {
        self.tick = snap.tick;
        self.elapsed_sec = snap.elapsed_sec;
        self.player_pos = snap.player_pos;
        self.player_vel_xz = snap.player_vel_xz;
        self.player_vel_y = snap.player_vel_y;
        self.player_facing_rad = snap.player_facing_rad;
        self.grounded = snap.grounded;
        self.health = snap.health;
        self.stamina = snap.stamina;
        self.score = snap.score;
        self.respawns = snap.respawns;
        self.pickups_collected = snap.pickups_collected;
        self.picked_up_ids = snap.picked_up_ids.iter().cloned().collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_validation_clamps_bounds_and_swaps_inverted_fills() {
        let mut spec = WorldSpec3D::starter();
        spec.meta.max_players = 255;
        spec.meta.tick_rate = 500;
        spec.world.chunk_size = 128;
        spec.world.bounds_chunks = [99, 0, -5];
        spec.world.fills = vec![FillBox3D {
            from: [40, 10, 40],
            to: [2, 1, 2],
            material: 1,
        }];

        spec.validate_and_clamp().expect("starter spec should clamp");
        assert_eq!(spec.meta.max_players, MAX_PLAYERS);
        assert_eq!(spec.meta.tick_rate, 60);
        assert_eq!(spec.world.chunk_size, MAX_CHUNK_SIZE);
        assert_eq!(spec.world.bounds_chunks, [8, 1, 1]);
        assert!(spec.world.fills[0].from[0] <= spec.world.fills[0].to[0]);
        assert!(spec.world.fills[0].from[1] <= spec.world.fills[0].to[1]);
        assert!(spec.world.fills[0].from[2] <= spec.world.fills[0].to[2]);
    }

    #[test]
    fn schema_rejects_wrong_version() {
        let mut spec = WorldSpec3D::starter();
        spec.schema_version = 1;
        let err = spec.validate_and_clamp().expect_err("v1 should be rejected");
        assert!(err.contains("schema_version"));
    }

    #[test]
    fn paste_normalizer_strips_fences_and_preserves_newlines() {
        let raw = "```json\r\n{\r\n  \"ok\": true\r\n}\r\n```";
        let cleaned = normalize_multiline_paste(raw);
        assert_eq!(cleaned, "{\n  \"ok\": true\n}");
        assert!(pretty_print_json_str(raw).is_ok());
    }

    #[test]
    fn sim_ticks_are_deterministic_for_identical_inputs() {
        let mut sim_a = CpuSim3D::new(WorldSpec3D::starter()).expect("sim a");
        let mut sim_b = CpuSim3D::new(WorldSpec3D::starter()).expect("sim b");

        let input = SimInput3D {
            move_xz: [1.0, 0.5],
            jump: true,
            dash: false,
            interact: false
        , climb: false, grab: false, throw_item: false, place_block: false, look_dir: [0.0, 0.0, 1.0]};

        for _ in 0..60 {
            sim_a.step_frame(1.0 / 60.0, input);
            sim_b.step_frame(1.0 / 60.0, input);
        }

        assert_eq!(sim_a.tick, sim_b.tick);
        assert_eq!(sim_a.player_pos, sim_b.player_pos);
        assert_eq!(sim_a.score, sim_b.score);
        assert_eq!(sim_a.pickups_collected, sim_b.pickups_collected);
    }

    #[test]
    fn sim_collects_pickup_and_marks_dirty_chunks() {
        let mut spec = WorldSpec3D::starter();
        spec.world.spawns = vec![Spawn3D {
            pos: [15.5, 2.0, 15.5],
            team: "a".to_string(),
        }];

        let mut sim = CpuSim3D::new(spec).expect("sim");
        assert!(!sim.dirty_chunks.is_empty());

        sim.step_frame(0.05, SimInput3D::default());
        assert_eq!(sim.pickups_collected, 1);
        assert_eq!(sim.last_event, TileEvent3D::PickupCollected);
    }

    #[test]
    fn aabb_blocks_wall_and_baked_grid_matches_edits() {
        let mut spec = WorldSpec3D::starter();
        spec.world.entities.clear();
        spec.world.spawns = vec![Spawn3D {
            pos: [4.0, 1.0, 4.0],
            team: "a".to_string(),
        }];
        spec.world.fills.push(FillBox3D {
            from: [6, 1, 0],
            to: [6, 3, 10],
            material: 1,
        });

        let mut sim = CpuSim3D::new(spec).expect("sim");
        assert_eq!(sim.material_at(6, 2, 4), 1);

        let input = SimInput3D {
            move_xz: [1.0, 0.0],
            jump: false,
            dash: false,
            interact: false
        , climb: false, grab: false, throw_item: false, place_block: false, look_dir: [0.0, 0.0, 1.0]};
        for _ in 0..100 {
            sim.step_frame(1.0 / 60.0, input);
        }
        assert!(sim.player_pos[0] < 6.0);

        sim.apply_fill_box(FillBox3D {
            from: [6, 1, 0],
            to: [6, 3, 10],
            material: 0,
        });
        assert_eq!(sim.material_at(6, 2, 4), 0);
    }

    #[test]
    fn dash_slides_along_free_axis_against_wall() {
        let mut spec = WorldSpec3D::starter();
        spec.world.entities.clear();
        spec.world.spawns = vec![Spawn3D {
            pos: [4.0, 1.0, 4.0],
            team: "a".to_string(),
        }];
        spec.world.fills.push(FillBox3D {
            from: [6, 1, 0],
            to: [6, 3, 15],
            material: 1,
        });

        let mut sim = CpuSim3D::new(spec).expect("sim");
        let start_z = sim.player_pos[2];
        let input = SimInput3D {
            move_xz: [1.0, 1.0],
            jump: false,
            dash: true,
            interact: false
        , climb: false, grab: false, throw_item: false, place_block: false, look_dir: [0.0, 0.0, 1.0]};

        for _ in 0..40 {
            sim.step_frame(1.0 / 60.0, input);
        }

        assert!(sim.player_pos[0] < 6.0);
        assert!(sim.player_pos[2] > start_z + 1.0);
    }

    #[test]
    fn respawns_preserve_picked_up_ids_and_update_counters() {
        let mut spec = WorldSpec3D::starter();
        spec.world.spawns = vec![Spawn3D {
            pos: [9.5, 2.0, 23.5],
            team: "a".to_string(),
        }];

        let mut sim = CpuSim3D::new(spec).expect("sim");
        sim.step_frame(0.05, SimInput3D::default());
        assert!(sim.picked_up_ids.contains("core_2"));
        assert_eq!(sim.last_event, TileEvent3D::GoalScored);
        assert_eq!(sim.score, 2);
        assert_eq!(sim.respawns, 1);
        assert!(sim.picked_up_ids.contains("core_2"));

        sim.player_pos = [23.5, 1.5, 9.5];
        sim.step_frame(0.05, SimInput3D::default());
        assert_eq!(sim.last_event, TileEvent3D::HazardRespawn);
        assert_eq!(sim.respawns, 2);
        assert!(sim.picked_up_ids.contains("core_2"));
    }

    #[test]
    fn step_frame_ejects_player_above_shallow_overlapping_solid_block() {
        let spec = WorldSpec3D::starter();
        let mut sim = CpuSim3D::new(spec).expect("CpuSim3D::new should succeed");

        let bx = 10_i32;
        let bz = 10_i32;
        sim.apply_fill_box(FillBox3D {
            from: [bx, 1, bz],
            to: [bx, 2, bz],
            material: 1,
        });

        sim.player_pos = [bx as f32 + 0.5, 1.5, bz as f32 + 0.5];
        sim.player_vel_xz = [0.0, 0.0];
        sim.player_vel_y = -2.0;

        sim.step_frame(0.05, SimInput3D::default());

        assert!(
            sim.player_pos[1] >= 3.0,
            "expected player_pos[1] to eject above solid stack y=1..=2, got {}",
            sim.player_pos[1]
        );
        assert!(sim.grounded);
        assert!(sim.player_vel_y >= 0.0);
    }

    #[test]
    fn double_jump_differs_between_archetypes() {
        let mut sim = CpuSim3D::new(WorldSpec3D::starter()).expect("sim");

        // Fast Strider (index 0): two consecutive jump impulses in mid-air.
        sim.selected_archetype = 0;
        sim.grounded = true;
        sim.jumps_used = 0;
        sim.step_frame(1.0 / 20.0, SimInput3D { jump: true, ..Default::default()});
        let vel_after_first = sim.player_vel_y;
        assert_eq!(sim.jumps_used, 1);
        sim.step_frame(1.0 / 20.0, SimInput3D { jump: true, ..Default::default()});
        assert_eq!(sim.jumps_used, 2);
        let expected_no_double_jump = vel_after_first - 19.6 * (1.0 / 20.0);
        assert!(sim.player_vel_y > expected_no_double_jump);

        // Heavy Bastion (index 1): single jump only.
        sim.selected_archetype = 1;
        sim.grounded = true;
        sim.jumps_used = 0;
        sim.player_vel_y = 0.0;
        sim.step_frame(1.0 / 20.0, SimInput3D { jump: true, ..Default::default()});
        let bastion_vel_1 = sim.player_vel_y;
        assert_eq!(sim.jumps_used, 1);
        sim.step_frame(1.0 / 20.0, SimInput3D { jump: true, ..Default::default()});
        assert_eq!(sim.jumps_used, 1);
        assert!(sim.player_vel_y < bastion_vel_1);
    }

    #[test]
    fn rule_hooks_apply_pickup_bonus_and_boost_safely() {
        let mut spec = WorldSpec3D::starter();
        spec.rules_rhai = "// on_pickup: bonus_score=2; boost_sec=3.0; log=\"Core surge\"".into();
        spec.world.spawns = vec![Spawn3D {
            pos: [15.5, 2.0, 15.5],
            team: "a".to_string(),
        }];

        let mut sim = CpuSim3D::new(spec).expect("sim");
        sim.step_frame(0.05, SimInput3D::default());
        assert_eq!(sim.pickups_collected, 1);
        assert_eq!(sim.score, 3);
        assert!(sim.boost_timer_sec >= 2.9);
    }

    #[test]
    fn raycast_spatial_query_and_snapshot_restore_work() {
        let mut sim = CpuSim3D::new(WorldSpec3D::starter()).expect("sim");
        let snap = sim.capture_snapshot();

        let hit = sim
            .raycast_voxel([4.0, 3.0, 4.0], [0.0, -1.0, 0.0], 5.0)
            .expect("should hit floor");
        assert_eq!(hit.material, 1);
        assert_eq!(hit.voxel[1], 0);

        let nearby = sim.query_entities_in_radius([7.5, 1.0, 7.5], 2.0);
        assert!(nearby.iter().any(|e| e.id == "npc_archivist"));

        sim.score = 42;
        sim.player_pos = [12.0, 4.0, 12.0];
        sim.restore_snapshot(&snap);
        assert_eq!(sim.score, snap.score);
        assert_eq!(sim.player_pos, snap.player_pos);
    }
}
pub mod matrix_entities;
pub mod igi_sector;
