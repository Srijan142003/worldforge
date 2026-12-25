use wf_render_wgpu::{visible_chunks, RenderBackend};
use wf_vice::{district_blocks, resolve_horizontal_collisions, ViceInput, ViceWorld};

fn main() {
    let backend = RenderBackend::from_env_or_args(std::env::args());
    let mut world = ViceWorld::default();
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];

    let steps = [
        ("sprint-forward", ViceInput { forward: 1.0, right: 0.0, yaw_delta: 0.0, sprint: true, jump: true }),
        ("strafe-beach", ViceInput { forward: 0.4, right: 1.0, yaw_delta: 0.15, sprint: false, jump: false }),
        ("cruise-bay", ViceInput { forward: 1.0, right: 0.0, yaw_delta: 0.0, sprint: true, jump: false }),
    ];

    for (label, input) in steps {
        for _ in 0..20 {
            world.step(input, 0.05);
            let coords = visible_chunks(world.player.pos, world.chunk_cfg);
            let mut blocks = Vec::new();
            for c in coords.iter().take(36) {
                blocks.extend(district_blocks(*c));
            }
            resolve_horizontal_collisions(&mut world.player.pos, 0.6, &blocks);
        }
        let plan = world.frame_plan(backend, identity);
        println!(
            "{label}: pos=({:.1}, {:.1}, {:.1}) stam={:.0}% t={:.1}h backend={} chunks={}",
            world.player.pos[0],
            world.player.pos[1],
            world.player.pos[2],
            world.player.stamina,
            world.time_of_day,
            plan.backend.label(),
            plan.chunks.len()
        );
    }
}
