use bytemuck::{Pod, Zeroable};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChunkCoord {
    pub cx: i32,
    pub cz: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct ChunkConfig {
    /// World units per chunk edge (e.g., 16.0 or 32.0).
    pub chunk_size: f32,
    /// Chebyshev radius in chunks around the camera/focus point.
    pub view_radius: i32,
    /// Far clip plane in world units (scale with chunk_size * view_radius).
    pub far_plane: f32,
}

impl Default for ChunkConfig {
    fn default() -> Self {
        Self::from_view_distance(24.0, 6)
    }
}

impl ChunkConfig {
    pub fn from_view_distance(chunk_size: f32, view_radius: i32) -> Self {
        let span = (view_radius.max(1) as f32 + 1.5) * chunk_size * 1.42;
        Self {
            chunk_size,
            view_radius: view_radius.max(1),
            far_plane: span.max(220.0),
        }
    }
}

pub fn world_to_chunk(pos: [f32; 3], chunk_size: f32) -> ChunkCoord {
    ChunkCoord {
        cx: (pos[0] / chunk_size).floor() as i32,
        cz: (pos[2] / chunk_size).floor() as i32,
    }
}

/// Returns visible chunk coordinates sorted nearest-first for front-to-back or budget streaming.
pub fn visible_chunks(focus: [f32; 3], cfg: ChunkConfig) -> Vec<ChunkCoord> {
    let center = world_to_chunk(focus, cfg.chunk_size);
    let r = cfg.view_radius;
    let mut coords = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
    for dz in -r..=r {
        for dx in -r..=r {
            coords.push(ChunkCoord {
                cx: center.cx + dx,
                cz: center.cz + dz,
            });
        }
    }
    coords.sort_by_key(|c| {
        let dcx = c.cx - center.cx;
        let dcz = c.cz - center.cz;
        dcx * dcx + dcz * dcz
    });
    coords
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex3D {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct InstanceData {
    pub model_col0: [f32; 4],
    pub model_col1: [f32; 4],
    pub model_col2: [f32; 4],
    pub model_col3: [f32; 4],
    pub tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SceneUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub light_dir_fog_start: [f32; 4],
    pub fog_color_end: [f32; 4],
}

pub const STADIUM_SHADER_SOURCE: &str = include_str!("stadium.wgsl");

pub fn create_stadium_shader_module(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("wf-stadium-shader"),
        source: wgpu::ShaderSource::Wgsl(STADIUM_SHADER_SOURCE.into()),
    })
}

pub fn create_scene_uniform_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("wf-scene-uniforms"),
        size: std::mem::size_of::<SceneUniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub fn create_depth_texture_view(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("wf-depth-buffer"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_to_chunk_floors_negative_coords() {
        assert_eq!(world_to_chunk([0.0, 0.0, 0.0], 24.0), ChunkCoord { cx: 0, cz: 0 });
        assert_eq!(world_to_chunk([-0.1, 0.0, -24.1], 24.0), ChunkCoord { cx: -1, cz: -2 });
    }

    #[test]
    fn visible_chunks_is_sorted_nearest_first_with_expected_count() {
        let cfg = ChunkConfig::from_view_distance(24.0, 2);
        let chunks = visible_chunks([12.0, 0.0, 12.0], cfg);
        assert_eq!(chunks.len(), 25);
        assert_eq!(chunks[0], ChunkCoord { cx: 0, cz: 0 });
    }
}
