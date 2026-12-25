struct SceneUniforms {
    view_proj: mat4x4<f32>,
    light_dir_fog_start: vec4<f32>,
    fog_color_end: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> scene: SceneUniforms;

struct VertexInput {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.world_pos = in.pos;
    out.clip_pos = scene.view_proj * vec4<f32>(in.pos, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let l = normalize(scene.light_dir_fog_start.xyz);
    let ndl = max(dot(n, l), 0.0);
    let lit = in.color.rgb * (0.38 + 0.68 * ndl);

    let dist = length(in.world_pos.xz);
    let fog_start = scene.light_dir_fog_start.w;
    let fog_end = max(scene.fog_color_end.a, fog_start + 1.0);
    let fog_t = clamp((dist - fog_start) / (fog_end - fog_start), 0.0, 1.0);
    let final_rgb = mix(lit, scene.fog_color_end.rgb, fog_t);
    return vec4<f32>(final_rgb, in.color.a);
}
