use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use wf_core::{CpuSim3D, Entity3D, FillBox3D, WorldSpec3D};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct OpId {
    pub peer_id: String,
    pub seq: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WorldOp3D {
    AddFillBox(FillBox3D),
    UpsertEntity(Entity3D),
    CollectPickup { entity_id: String, tag: String },
    SetArchetype(usize),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaEntry {
    pub op_id: OpId,
    pub lamport: u64,
    pub op: WorldOp3D,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeltaLog {
    pub peer_id: String,
    pub lamport: u64,
    pub next_seq: u64,
    pub entries: Vec<DeltaEntry>,
}

impl DeltaLog {
    pub fn new(peer_id: impl Into<String>) -> Self {
        Self {
            peer_id: peer_id.into(),
            lamport: 0,
            next_seq: 1,
            entries: Vec::new(),
        }
    }

    pub fn append(&mut self, op: WorldOp3D) -> DeltaEntry {
        self.lamport += 1;
        let entry = DeltaEntry {
            op_id: OpId {
                peer_id: self.peer_id.clone(),
                seq: self.next_seq,
            },
            lamport: self.lamport,
            op,
        };
        self.next_seq += 1;
        self.entries.push(entry.clone());
        entry
    }

    pub fn since(&self, remote_lamport: u64) -> Vec<DeltaEntry> {
        self.entries
            .iter()
            .filter(|e| e.lamport > remote_lamport)
            .cloned()
            .collect()
    }

    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }
}

pub fn merge_logs_and_replay(
    base_spec: WorldSpec3D,
    local: &mut DeltaLog,
    incoming: &[DeltaEntry],
) -> Result<(CpuSim3D, usize), String> {
    let mut seen: HashSet<(String, u64)> = local
        .entries
        .iter()
        .map(|e| (e.op_id.peer_id.clone(), e.op_id.seq))
        .collect();

    let mut applied = 0usize;
    for entry in incoming {
        if entry.lamport > local.lamport {
            local.lamport = entry.lamport;
        }
        let key = (entry.op_id.peer_id.clone(), entry.op_id.seq);
        if seen.insert(key) {
            local.entries.push(entry.clone());
            applied += 1;
        }
    }
    local.lamport += 1;

    // Deterministic causal/tie-break ordering for replay across peers.
    local
        .entries
        .sort_by(|a, b| (a.lamport, &a.op_id.peer_id, a.op_id.seq).cmp(&(
            b.lamport,
            &b.op_id.peer_id,
            b.op_id.seq,
        )));

    let mut sim = CpuSim3D::new(base_spec)?;
    for entry in &local.entries {
        apply_op(&mut sim, &entry.op);
    }

    Ok((sim, applied))
}

pub fn apply_op(sim: &mut CpuSim3D, op: &WorldOp3D) {
    match op {
        WorldOp3D::AddFillBox(fill) => {
            let mut clamped = fill.clone();
            let max_coord = [
                sim.spec.world.chunk_size * sim.spec.world.bounds_chunks[0] - 1,
                sim.spec.world.chunk_size * sim.spec.world.bounds_chunks[1] - 1,
                sim.spec.world.chunk_size * sim.spec.world.bounds_chunks[2] - 1,
            ];
            for axis in 0..3 {
                clamped.from[axis] = clamped.from[axis].clamp(0, max_coord[axis]);
                clamped.to[axis] = clamped.to[axis].clamp(0, max_coord[axis]);
                if clamped.from[axis] > clamped.to[axis] {
                    std::mem::swap(&mut clamped.from[axis], &mut clamped.to[axis]);
                }
            }
            sim.apply_fill_box(clamped);
        }
        WorldOp3D::UpsertEntity(entity) => {
            if let Some(existing) = sim
                .spec
                .world
                .entities
                .iter_mut()
                .find(|e| e.id == entity.id)
            {
                *existing = entity.clone();
            } else {
                sim.spec.world.entities.push(entity.clone());
            }
        }
        WorldOp3D::CollectPickup { entity_id, tag } => {
            if sim.picked_up_ids.insert(entity_id.clone()) {
                sim.pickups_collected += 1;
                sim.score += 1;
                sim.last_pickup_tag = Some(tag.clone());
            }
        }
        WorldOp3D::SetArchetype(idx) => {
            if *idx < sim.spec.world.archetypes.len() {
                sim.selected_archetype = *idx;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_edits_from_two_peers_converge_deterministically() {
        let base = WorldSpec3D::starter();

        let mut peer_a = DeltaLog::new("peer-a");
        let mut peer_b = DeltaLog::new("peer-b");

        peer_a.append(WorldOp3D::AddFillBox(FillBox3D {
            from: [2, 1, 2],
            to: [3, 1, 3],
            material: 4,
        }));
        peer_b.append(WorldOp3D::CollectPickup {
            entity_id: "core_1".to_string(),
            tag: "energy_core".to_string(),
        });

        let a_to_b = peer_a.since(0);
        let b_to_a = peer_b.since(0);

        let (sim_a, applied_a) = merge_logs_and_replay(base.clone(), &mut peer_a, &b_to_a).unwrap();
        let (sim_b, applied_b) = merge_logs_and_replay(base, &mut peer_b, &a_to_b).unwrap();

        assert_eq!(applied_a, 1);
        assert_eq!(applied_b, 1);
        assert_eq!(sim_a.score, sim_b.score);
        assert_eq!(sim_a.pickups_collected, sim_b.pickups_collected);
        assert_eq!(sim_a.material_at(2, 1, 2), sim_b.material_at(2, 1, 2));
        assert_eq!(sim_a.spec.world.fills.len(), sim_b.spec.world.fills.len());
    }

    #[test]
    fn duplicate_deltas_are_idempotent() {
        let base = WorldSpec3D::starter();
        let mut local = DeltaLog::new("local");
        let entry = local.append(WorldOp3D::SetArchetype(1));

        let (sim, applied) = merge_logs_and_replay(base, &mut local, &[entry]).unwrap();
        assert_eq!(applied, 0);
        assert_eq!(sim.selected_archetype, 1);
    }
}
pub mod entity_sync;
