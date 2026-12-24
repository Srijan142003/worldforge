use wf_core::matrix_entities::{generate_npc_variants, CharacterSpec};

#[derive(Clone, Debug)]
pub struct PickupMarker {
    pub id: u64,
    pub screen_pos: [f32; 2],
    pub view_depth: f32,
    pub occluded: bool,
}

/// Depth-sorts FP 3D pickup markers back-to-front and filters out markers behind
/// occluding geometry so yellow markers no longer bleed through walls in v0.2.0.
pub fn sort_fp_pickup_markers(markers: &[PickupMarker]) -> Vec<PickupMarker> {
    let mut visible: Vec<PickupMarker> = markers
        .iter()
        .filter(|m| !m.occluded && m.view_depth > 0.25)
        .cloned()
        .collect();
    visible.sort_by(|a, b| b.view_depth.total_cmp(&a.view_depth));
    visible
}

#[derive(Clone, Debug)]
pub struct CharacterStudioState {
    pub open: bool,
    pub spec: CharacterSpec,
    pub npc_seed: u64,
    pub npc_variance: f32,
    pub npc_batch_count: usize,
    pub generated_npcs: Vec<CharacterSpec>,
    pub selected_npc: Option<usize>,
}

impl Default for CharacterStudioState {
    fn default() -> Self {
        let spec = CharacterSpec {
            name: "Operator".into(),
            archetype: "Recon".into(),
            faction: "Aegis".into(),
            height_scale: 1.0,
            torso_width: 1.0,
            torso_depth: 1.0,
            shoulder_ratio: 1.05,
            limb_length: 1.0,
            head_scale: 0.96,
            primary_rgba: [42, 64, 88, 255],
            secondary_rgba: [24, 27, 33, 255],
            trim_rgba: [225, 178, 64, 255],
            visor_rgba: [88, 224, 255, 255],
            gear_sockets: vec!["pack".into(), "holster".into(), "visor".into()],
        };
        Self {
            open: false,
            spec,
            npc_seed: 20261224,
            npc_variance: 0.35,
            npc_batch_count: 6,
            generated_npcs: Vec::new(),
            selected_npc: None,
        }
    }
}

impl CharacterStudioState {
    pub fn randomize_similar_npcs(&mut self) {
        self.spec.clamp_invariants();
        self.generated_npcs = generate_npc_variants(
            &self.spec,
            self.npc_seed,
            self.npc_variance,
            self.npc_batch_count,
        );
        self.npc_seed = self.npc_seed.wrapping_add(1);
        self.selected_npc = (!self.generated_npcs.is_empty()).then_some(0);
    }

    pub fn export_preset_json(&self) -> String {
        self.spec.to_json()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickup_markers_drop_occluded_and_sort_back_to_front() {
        let input = vec![
            PickupMarker { id: 1, screen_pos: [10.0, 10.0], view_depth: 2.0, occluded: false },
            PickupMarker { id: 2, screen_pos: [20.0, 20.0], view_depth: 9.0, occluded: true },
            PickupMarker { id: 3, screen_pos: [30.0, 30.0], view_depth: 6.5, occluded: false },
        ];
        let out = sort_fp_pickup_markers(&input);
        assert_eq!(out.iter().map(|m| m.id).collect::<Vec<_>>(), vec![3, 1]);
    }

    #[test]
    fn studio_generates_and_exports_preset() {
        let mut studio = CharacterStudioState::default();
        studio.open = true;
        studio.randomize_similar_npcs();
        assert_eq!(studio.generated_npcs.len(), studio.npc_batch_count);
        assert_eq!(studio.selected_npc, Some(0));
        assert!(studio.export_preset_json().contains("Operator"));

        let input = vec![PickupMarker {
            id: 7,
            screen_pos: [120.0, 240.0],
            view_depth: 3.0,
            occluded: false,
        }];
        let out = sort_fp_pickup_markers(&input);
        assert_eq!(out[0].screen_pos, [120.0, 240.0]);
    }
}
