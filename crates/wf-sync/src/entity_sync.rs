use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatrixEntityDelta {
    PlaceEntity {
        instance_id: u64,
        blueprint_id: String,
        origin: [i32; 3],
        yaw_steps: u8,
    },
    SetCellOverride {
        instance_id: u64,
        cell_index: usize,
        material_id: u16,
    },
    SetStateFlags {
        instance_id: u64,
        state_flags: u32,
    },
    SpawnCharacterNpc {
        npc_id: u64,
        spec_json: String,
        origin: [i32; 3],
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncedEntityRecord {
    pub blueprint_id: String,
    pub origin: [i32; 3],
    pub yaw_steps: u8,
    pub state_flags: u32,
    pub overrides: BTreeMap<usize, u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntitySyncLedger {
    pub entities: BTreeMap<u64, SyncedEntityRecord>,
    pub npcs: BTreeMap<u64, (String, [i32; 3])>,
}

impl EntitySyncLedger {
    pub fn apply(&mut self, delta: &MatrixEntityDelta) {
        match delta {
            MatrixEntityDelta::PlaceEntity {
                instance_id,
                blueprint_id,
                origin,
                yaw_steps,
            } => {
                self.entities
                    .entry(*instance_id)
                    .and_modify(|rec| {
                        rec.blueprint_id = blueprint_id.clone();
                        rec.origin = *origin;
                        rec.yaw_steps = *yaw_steps % 4;
                    })
                    .or_insert_with(|| SyncedEntityRecord {
                        blueprint_id: blueprint_id.clone(),
                        origin: *origin,
                        yaw_steps: *yaw_steps % 4,
                        state_flags: 0,
                        overrides: BTreeMap::new(),
                    });
            }
            MatrixEntityDelta::SetCellOverride {
                instance_id,
                cell_index,
                material_id,
            } => {
                if let Some(rec) = self.entities.get_mut(instance_id) {
                    rec.overrides.insert(*cell_index, *material_id);
                }
            }
            MatrixEntityDelta::SetStateFlags {
                instance_id,
                state_flags,
            } => {
                if let Some(rec) = self.entities.get_mut(instance_id) {
                    rec.state_flags = *state_flags;
                }
            }
            MatrixEntityDelta::SpawnCharacterNpc {
                npc_id,
                spec_json,
                origin,
            } => {
                self.npcs.insert(*npc_id, (spec_json.clone(), *origin));
            }
        }
    }

    pub fn apply_batch(&mut self, deltas: &[MatrixEntityDelta]) {
        for d in deltas {
            self.apply(d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_converge_idempotently() {
        let deltas = vec![
            MatrixEntityDelta::PlaceEntity {
                instance_id: 10,
                blueprint_id: "crate_3d".into(),
                origin: [2, 0, 5],
                yaw_steps: 5,
            },
            MatrixEntityDelta::SetCellOverride {
                instance_id: 10,
                cell_index: 3,
                material_id: 0,
            },
            MatrixEntityDelta::SpawnCharacterNpc {
                npc_id: 99,
                spec_json: "{\"name\":\"Guard\"}".into(),
                origin: [4, 0, 5],
            },
        ];

        let mut peer_a = EntitySyncLedger::default();
        let mut peer_b = EntitySyncLedger::default();
        peer_a.apply_batch(&deltas);
        peer_b.apply_batch(&deltas);
        peer_a.apply_batch(&deltas);

        assert_eq!(peer_a, peer_b);
        assert_eq!(peer_a.entities[&10].yaw_steps, 1);
    }
}
