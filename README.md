# worldforge

Lightweight Rust workspace for voxel world simulation, deterministic delta sync, and an `egui` 3D/2D client (`FP 3D`, `Iso 3D`, `Slice 2D`) with JSON world imports.

## Crates
- **`wf-core`**: simulation loop, schema validation, spatial queries, AABB/grid baking, archetype movement, pickup respawns, and snapshots.
- **`wf-sync`**: delta generation, idempotency guarantees, and deterministic multi-peer convergence.
- **`wf-client`**: `egui` renderer (`FP 3D`, `Iso 3D`, `Slice 2D`), near-plane clipping, culling, depth-sorted `RigQuad` emission, and limb rigs.

## Rendering Pipeline
- `clip_quad_near_z` clips quads across `near_z` (`0.25`) with edge interpolation.
- `quad_is_backfacing_cam` and outward-wound box faces prevent inside-out culling.
- `emit_sorted_fp_quads` depth-sorts rig quads in `FP 3D`; `rig_limb_offsets_xz` drives limb motion.

## Try `worldforge v0.1.1` (No Rust Required)
Download the prebuilt archive for your OS from the [v0.1.1 release page](https://github.com/Srijan142003/worldforge/releases/tag/v0.1.1).

### Windows x86_64
1. Download **`worldforge-v0.1.1-windows-x86_64.zip`**.
2. Right-click the `.zip` and select **Extract All...**.
3. Open the extracted folder (`worldforge-v0.1.1-windows-x86_64`) and double-click **`wf-client.exe`**.
   - Keep `world_v2.json` and `skyspire_ascent.json` in the same folder as `wf-client.exe`.
   - If Windows SmartScreen warns about an unrecognized app, click **More info -> Run anyway**.

### Linux x86_64
1. Download **`worldforge-v0.1.1-linux-x86_64.tar.gz`**.
2. Extract and run from a terminal:
```bash
tar -xzf worldforge-v0.1.1-linux-x86_64.tar.gz
cd worldforge-v0.1.1-linux-x86_64
./wf-client
```

## Presets & Controls
Bundled presets: `world_v2.json` and `skyspire_ascent.json`.

- **Move / Look:** `WASD` + drag (or `Q` / `R` turn)
- **Actions:** `Space` jump · `Shift` dash · `F` talk
- **Object / Build:** `G` grab · `T` throw · `P` place · `C` climb
- **UI / Modes:** `V` switch view (`FP 3D`, `Iso 3D`, `Slice 2D`) · `I` AI import · `F5` / `F9` save / load

## Build & Test from Source
```bash
RUSTFLAGS="-D warnings" cargo test --workspace
cargo build --release -p wf-client
```

## Releases
Pushing a `v*` tag triggers `.github/workflows/release.yml`, which builds stripped native binaries on `ubuntu-latest` and `windows-latest` and attaches both archives to the GitHub Release.

## Known Limitations
- Yellow pickup markers in `FP 3D` do not yet depth-sort against occluding geometry (planned for `v0.2.0`).
