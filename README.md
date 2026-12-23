# worldforge

Lightweight Rust workspace for voxel simulation, delta sync, and an `egui` 3D/2D client.

## Workspace
- `wf-core` — simulation, schema validation, spatial queries, snapshots
- `wf-sync` — idempotent deltas and peer convergence
- `wf-client` — `egui` renderer (`FP 3D`, `Iso 3D`, `Slice 2D`), near-plane clipping, culling, limb rigs

## Presets
- `world_v2.json`, `skyspire_ascent.json`

## Build & Test
```bash
RUSTFLAGS="-D warnings" cargo check --workspace
RUSTFLAGS="-D warnings" cargo test --workspace
cargo run -p wf-client
```

## Controls
`V` view mode · `I` AI import · `F5`/`F9` save/load · `G`/`T`/`P`/`C` grab/throw/place/climb
