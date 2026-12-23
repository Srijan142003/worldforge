# worldforge

Rust workspace for voxel simulation, deterministic delta sync, and an egui 3D/2D client.

## Crates
- wf-core: simulation loop, schema validation, spatial queries, AABB/grid baking, archetype movement, pickup respawns, snapshots.
- wf-sync: delta generation, idempotency guarantees, and deterministic multi-peer convergence.
- wf-client: egui renderer (FP 3D, Iso 3D, Slice 2D), near-plane clipping, culling, depth-sorted RigQuad emission, and limb rigs.

## Rendering Pipeline
- clip_quad_near_z clips quads across near_z (0.25) with edge interpolation.
- quad_is_backfacing_cam and outward-wound box faces prevent inside-out culling.
- emit_sorted_fp_quads depth-sorts rig quads in FP 3D; rig_limb_offsets_xz drives limb motion.

## Presets & Controls
- Presets: world_v2.json, skyspire_ascent.json
- Keys: V (view mode), I (AI JSON import), F5/F9 (save/load), G (grab), T (throw), P (place), C (climb)

## Build & Test
- RUSTFLAGS="-D warnings" cargo check --workspace
- RUSTFLAGS="-D warnings" cargo test --workspace (11 wf-core, 2 wf-sync, 2 wf-client tests)
- cargo run -p wf-client

## Known Issues & Remote
- Yellow pickup markers in FP 3D still draw as 2D screen-space overlays outside the quad depth pass.
- Remote: git@github.com:Srijan142003/worldforge.git (main)
