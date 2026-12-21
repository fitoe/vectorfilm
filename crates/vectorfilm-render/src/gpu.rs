use crate::{parse_text_svg, Pixmap, RenderError, VectorRenderer};
use bytemuck::{Pod, Zeroable};
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path as LyonPath;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, StrokeOptions, StrokeTessellator,
    StrokeVertex, VertexBuffers,
};
use resvg::tiny_skia::Transform as SkiaTransform;
use resvg::usvg;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use vectorfilm_core::{EvaluatedScene, TextStyle};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct Vertex {
    position: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct TexVertex {
    position: [f32; 2],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct InstanceData {
    pub col0: [f32; 4],
    pub col1: [f32; 4],
    pub col2: [f32; 4],
    pub col3: [f32; 4],
    pub opacity: [f32; 4],
}

struct GpuMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    svg_size: [f32; 2],
    /// Local bounding box `[min_x, min_y, max_x, max_y]` for fast viewport culling.
    bounds: [f32; 4],
}

struct GpuTexture {
    bind_group: wgpu::BindGroup,
    size: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct BlurUniform {
    dir_texel: [f32; 2],
    offset_uv: [f32; 2],
    tint: [f32; 4],
    radius: f32,
    use_tint: f32,
    strength: f32,
    _pad: f32,
}

#[derive(Clone, PartialEq, Eq)]
enum BatchTarget {
    Mesh(String),
    Texture(String),
    DynamicMesh(usize),
    DynamicLocalMesh(usize),
    DynamicTexturedMesh(usize, String),
    MaskWrite(usize, u32),
    /// Offscreen 2-pass GPU Gaussian filter: (dyn_mesh_idx, filter_kind_idx into `filter_jobs`)
    GpuFilter(usize, usize),
}

struct GpuFilterJob {
    offset: [f32; 2],
    blur: f32,
    tint: [f32; 4],
    use_tint: bool,
    strength: f32,
}

const WGSL_SHADER: &str = r#"
struct VsIn {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) col0: vec4<f32>,
    @location(3) col1: vec4<f32>,
    @location(4) col2: vec4<f32>,
    @location(5) col3: vec4<f32>,
    @location(6) opacity: vec4<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let m = mat4x4<f32>(in.col0, in.col1, in.col2, in.col3);
    var out: VsOut;
    out.pos = m * vec4<f32>(in.position, 0.0, 1.0);
    out.color = vec4<f32>(in.color.rgb, in.color.a * in.opacity.x);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}

@fragment
fn fs_premul(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb * in.color.a, in.color.a);
}
"#;

const WGSL_TEX_SHADER: &str = r#"
struct VsIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col0: vec4<f32>,
    @location(3) col1: vec4<f32>,
    @location(4) col2: vec4<f32>,
    @location(5) col3: vec4<f32>,
    @location(6) opacity: vec4<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) opacity: f32,
};

@group(0) @binding(0)
var t_tex: texture_2d<f32>;
@group(0) @binding(1)
var s_tex: sampler;

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let m = mat4x4<f32>(in.col0, in.col1, in.col2, in.col3);
    var out: VsOut;
    out.pos = m * vec4<f32>(in.position, 0.0, 1.0);
    out.uv = in.uv;
    out.opacity = in.opacity.x;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(t_tex, s_tex, in.uv);
    return vec4<f32>(c.rgb, c.a * in.opacity);
}
"#;

const WGSL_BLUR_SHADER: &str = r#"
struct BlurUniform {
    dir_texel: vec2<f32>,
    offset_uv: vec2<f32>,
    tint: vec4<f32>,
    radius: f32,
    use_tint: f32,
    strength: f32,
    _pad: f32,
};

@group(0) @binding(0)
var t_src: texture_2d<f32>;
@group(0) @binding(1)
var s_src: sampler;
@group(0) @binding(2)
var<uniform> u_blur: BlurUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    var uv = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, -1.0)
    );
    var out: VsOut;
    out.pos = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = uv[vid];
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let base_uv = in.uv + u_blur.offset_uv;
    let r = max(u_blur.radius, 0.5);
    let sigma = max(r * 0.42, 0.5);
    let step_px = r / 8.0;

    var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var wsum = 0.0;
    for (var i: i32 = -8; i <= 8; i = i + 1) {
        let d = f32(i) * step_px;
        let w = exp(-0.5 * (d * d) / (sigma * sigma));
        let suv = base_uv + u_blur.dir_texel * d;
        var sample_c = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        if (suv.x >= 0.0 && suv.x <= 1.0 && suv.y >= 0.0 && suv.y <= 1.0) {
            sample_c = textureSampleLevel(t_src, s_src, suv, 0.0);
        }
        acc = acc + sample_c * w;
        wsum = wsum + w;
    }
    var col = acc / max(wsum, 1e-5);
    if (u_blur.use_tint > 0.5) {
        let a = clamp(col.a * u_blur.tint.a * u_blur.strength, 0.0, 1.0);
        return vec4<f32>(u_blur.tint.rgb * a, a);
    }
    return clamp(col * u_blur.strength, vec4<f32>(0.0), vec4<f32>(1.0));
}
"#;

struct FilterTargetCache {
    width: u32,
    height: u32,
    _tex_a: wgpu::Texture,
    view_a: wgpu::TextureView,
    _tex_b: wgpu::Texture,
    view_b: wgpu::TextureView,
}

pub struct WgpuRenderer {
    base_dir: PathBuf,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    pipeline_add: wgpu::RenderPipeline,
    pipeline_screen: wgpu::RenderPipeline,
    pipeline_multiply: wgpu::RenderPipeline,
    pipeline_1x: wgpu::RenderPipeline,
    mask_write_pipeline: wgpu::RenderPipeline,
    masked_pipeline: wgpu::RenderPipeline,
    blur_h_pipeline: wgpu::RenderPipeline,
    blur_v_comp_pipeline: wgpu::RenderPipeline,
    blur_v_comp_masked_pipeline: wgpu::RenderPipeline,
    blur_bgl: wgpu::BindGroupLayout,
    tex_pipeline: wgpu::RenderPipeline,
    tex_bgl: wgpu::BindGroupLayout,
    tex_sampler: wgpu::Sampler,
    quad_vb: wgpu::Buffer,
    quad_ib: wgpu::Buffer,
    mesh_cache: HashMap<String, GpuMesh>,
    tex_cache: HashMap<String, GpuTexture>,
    mesh_last_used: HashMap<String, u64>,
    tex_last_used: HashMap<String, u64>,
    frame_epoch: u64,
    max_cached_meshes: usize,
    max_cached_textures: usize,
    target_cache: Option<(
        u32,
        u32,
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Buffer,
        u32,
    )>,
    filter_cache: Option<FilterTargetCache>,
    instance_buffer: Option<(usize, wgpu::Buffer)>,
}

impl WgpuRenderer {
    pub fn new(base_dir: impl AsRef<Path>) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| RenderError::PngEncode {
            message: "no suitable GPU adapter found".to_string(),
        })?;

        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor::default(), None),
        )
        .map_err(|e| RenderError::PngEncode {
            message: format!("failed to request GPU device: {e}"),
        })?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vectorfilm_instanced_shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(WGSL_SHADER)),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vectorfilm_instanced_layout"),
            bind_group_layouts: &[],
            push_constant_ranges: &[],
        });

        let make_depth_stencil = |compare: wgpu::CompareFunction, pass_op: wgpu::StencilOperation| {
            let face = wgpu::StencilFaceState {
                compare,
                fail_op: wgpu::StencilOperation::Keep,
                depth_fail_op: wgpu::StencilOperation::Keep,
                pass_op,
            };
            Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24PlusStencil8,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState {
                    front: face,
                    back: face,
                    read_mask: 0xFF,
                    write_mask: 0xFF,
                },
                bias: wgpu::DepthBiasState::default(),
            })
        };

        let make_vector_pipeline = |label: &str,
                                    fs_entry: &str,
                                    write_mask: wgpu::ColorWrites,
                                    blend: wgpu::BlendState,
                                    compare: wgpu::CompareFunction,
                                    pass_op: wgpu::StencilOperation| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[
                        wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &[
                                wgpu::VertexAttribute {
                                    offset: 0,
                                    shader_location: 0,
                                    format: wgpu::VertexFormat::Float32x2,
                                },
                                wgpu::VertexAttribute {
                                    offset: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                                    shader_location: 1,
                                    format: wgpu::VertexFormat::Float32x4,
                                },
                            ],
                        },
                        wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<InstanceData>()
                                as wgpu::BufferAddress,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &[
                                wgpu::VertexAttribute {
                                    offset: 0,
                                    shader_location: 2,
                                    format: wgpu::VertexFormat::Float32x4,
                                },
                                wgpu::VertexAttribute {
                                    offset: 16,
                                    shader_location: 3,
                                    format: wgpu::VertexFormat::Float32x4,
                                },
                                wgpu::VertexAttribute {
                                    offset: 32,
                                    shader_location: 4,
                                    format: wgpu::VertexFormat::Float32x4,
                                },
                                wgpu::VertexAttribute {
                                    offset: 48,
                                    shader_location: 5,
                                    format: wgpu::VertexFormat::Float32x4,
                                },
                                wgpu::VertexAttribute {
                                    offset: 64,
                                    shader_location: 6,
                                    format: wgpu::VertexFormat::Float32x4,
                                },
                            ],
                        },
                    ],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs_entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(blend),
                        write_mask,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: make_depth_stencil(compare, pass_op),
                multisample: wgpu::MultisampleState {
                    count: 4,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview: None,
                cache: None,
            })
        };

        let blend_add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let blend_screen = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrc,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let blend_multiply = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Dst,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };

        let pipeline = make_vector_pipeline(
            "vectorfilm_instanced_pipeline",
            "fs_main",
            wgpu::ColorWrites::ALL,
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::CompareFunction::Always,
            wgpu::StencilOperation::Keep,
        );
        let pipeline_add = make_vector_pipeline(
            "vectorfilm_pipeline_add",
            "fs_main",
            wgpu::ColorWrites::ALL,
            blend_add,
            wgpu::CompareFunction::Always,
            wgpu::StencilOperation::Keep,
        );
        let pipeline_screen = make_vector_pipeline(
            "vectorfilm_pipeline_screen",
            "fs_premul",
            wgpu::ColorWrites::ALL,
            blend_screen,
            wgpu::CompareFunction::Always,
            wgpu::StencilOperation::Keep,
        );
        let pipeline_multiply = make_vector_pipeline(
            "vectorfilm_pipeline_multiply",
            "fs_premul",
            wgpu::ColorWrites::ALL,
            blend_multiply,
            wgpu::CompareFunction::Always,
            wgpu::StencilOperation::Keep,
        );
        let pipeline_1x = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vectorfilm_filter_src_1x"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[
                            wgpu::VertexAttribute {
                                offset: 0,
                                shader_location: 0,
                                format: wgpu::VertexFormat::Float32x2,
                            },
                            wgpu::VertexAttribute {
                                offset: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                                shader_location: 1,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                        ],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<InstanceData>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute { offset: 0, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 16, shader_location: 3, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 32, shader_location: 4, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 48, shader_location: 5, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 64, shader_location: 6, format: wgpu::VertexFormat::Float32x4 },
                        ],
                    },
                ],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        });
        let mask_write_pipeline = make_vector_pipeline(
            "vectorfilm_stencil_mask_write",
            "fs_main",
            wgpu::ColorWrites::empty(),
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::CompareFunction::Always,
            wgpu::StencilOperation::Replace,
        );
        let masked_pipeline = make_vector_pipeline(
            "vectorfilm_stencil_masked_pipeline",
            "fs_main",
            wgpu::ColorWrites::ALL,
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::CompareFunction::Equal,
            wgpu::StencilOperation::Keep,
        );

        let blur_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vectorfilm_blur_shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(WGSL_BLUR_SHADER)),
        });
        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blur_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let blur_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blur_pipeline_layout"),
            bind_group_layouts: &[&blur_bgl],
            push_constant_ranges: &[],
        });
        let blur_h_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blur_h_1x"),
            layout: Some(&blur_pl),
            vertex: wgpu::VertexState {
                module: &blur_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &blur_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState { count: 1, mask: !0, alpha_to_coverage_enabled: false },
            multiview: None,
            cache: None,
        });
        let make_blur_comp = |label: &str, compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&blur_pl),
                vertex: wgpu::VertexState {
                    module: &blur_shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &blur_shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: make_depth_stencil(compare, wgpu::StencilOperation::Keep),
                multisample: wgpu::MultisampleState { count: 4, mask: !0, alpha_to_coverage_enabled: false },
                multiview: None,
                cache: None,
            })
        };
        let blur_v_comp_pipeline = make_blur_comp("blur_v_comp_4x", wgpu::CompareFunction::Always);
        let blur_v_comp_masked_pipeline =
            make_blur_comp("blur_v_comp_masked_4x", wgpu::CompareFunction::Equal);

        let tex_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vectorfilm_tex_shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(WGSL_TEX_SHADER)),
        });
        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tex_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let tex_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vectorfilm_tex_layout"),
            bind_group_layouts: &[&tex_bgl],
            push_constant_ranges: &[],
        });
        let tex_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vectorfilm_tex_pipeline"),
            layout: Some(&tex_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &tex_shader,
                entry_point: Some("vs_main"),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<TexVertex>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[
                            wgpu::VertexAttribute {
                                offset: 0,
                                shader_location: 0,
                                format: wgpu::VertexFormat::Float32x2,
                            },
                            wgpu::VertexAttribute {
                                offset: 8,
                                shader_location: 1,
                                format: wgpu::VertexFormat::Float32x2,
                            },
                        ],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<InstanceData>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute { offset: 0, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 16, shader_location: 3, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 32, shader_location: 4, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 48, shader_location: 5, format: wgpu::VertexFormat::Float32x4 },
                            wgpu::VertexAttribute { offset: 64, shader_location: 6, format: wgpu::VertexFormat::Float32x4 },
                        ],
                    },
                ],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &tex_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: make_depth_stencil(
                wgpu::CompareFunction::Always,
                wgpu::StencilOperation::Keep,
            ),
            multisample: wgpu::MultisampleState {
                count: 4,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        });

        let tex_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tex_linear_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let quad_verts = [
            TexVertex { position: [0.0, 0.0], uv: [0.0, 0.0] },
            TexVertex { position: [1.0, 0.0], uv: [1.0, 0.0] },
            TexVertex { position: [1.0, 1.0], uv: [1.0, 1.0] },
            TexVertex { position: [0.0, 1.0], uv: [0.0, 1.0] },
        ];
        let quad_indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
        let quad_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quad_vb"),
            contents: bytemuck::cast_slice(&quad_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let quad_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quad_ib"),
            contents: bytemuck::cast_slice(&quad_indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Ok(Self {
            base_dir: base_dir.as_ref().to_path_buf(),
            device,
            queue,
            pipeline,
            pipeline_add,
            pipeline_screen,
            pipeline_multiply,
            pipeline_1x,
            mask_write_pipeline,
            masked_pipeline,
            blur_h_pipeline,
            blur_v_comp_pipeline,
            blur_v_comp_masked_pipeline,
            blur_bgl,
            tex_pipeline,
            tex_bgl,
            tex_sampler,
            quad_vb,
            quad_ib,
            mesh_cache: HashMap::new(),
            tex_cache: HashMap::new(),
            mesh_last_used: HashMap::new(),
            tex_last_used: HashMap::new(),
            frame_epoch: 0,
            max_cached_meshes: 512,
            max_cached_textures: 128,
            target_cache: None,
            filter_cache: None,
            instance_buffer: None,
        })
    }

    /// Evicts least-recently-used GPU meshes and textures when exceeding streaming cache budgets.
    fn evict_stale_gpu_caches(&mut self) {
        if self.mesh_cache.len() > self.max_cached_meshes {
            let mut entries: Vec<(String, u64)> = self
                .mesh_cache
                .keys()
                .map(|k| (k.clone(), *self.mesh_last_used.get(k).unwrap_or(&0)))
                .collect();
            entries.sort_by_key(|(_, ep)| *ep);
            let remove_cnt = self.mesh_cache.len() - (self.max_cached_meshes * 3 / 4);
            for (k, _) in entries.into_iter().take(remove_cnt) {
                self.mesh_cache.remove(&k);
                self.mesh_last_used.remove(&k);
            }
        }
        if self.tex_cache.len() > self.max_cached_textures {
            let mut entries: Vec<(String, u64)> = self
                .tex_cache
                .keys()
                .map(|k| (k.clone(), *self.tex_last_used.get(k).unwrap_or(&0)))
                .collect();
            entries.sort_by_key(|(_, ep)| *ep);
            let remove_cnt = self.tex_cache.len() - (self.max_cached_textures * 3 / 4);
            for (k, _) in entries.into_iter().take(remove_cnt) {
                self.tex_cache.remove(&k);
                self.tex_last_used.remove(&k);
            }
        }
    }

    fn ensure_filter_targets(&mut self, width: u32, height: u32) {
        let needs = match &self.filter_cache {
            Some(fc) => fc.width != width || fc.height != height,
            None => true,
        };
        if needs {
            let make_tex = |label: &str| {
                let t = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let v = t.create_view(&wgpu::TextureViewDescriptor::default());
                (t, v)
            };
            let (tex_a, view_a) = make_tex("filter_tex_a");
            let (tex_b, view_b) = make_tex("filter_tex_b");
            self.filter_cache = Some(FilterTargetCache {
                width,
                height,
                _tex_a: tex_a,
                view_a,
                _tex_b: tex_b,
                view_b,
            });
        }
    }

    fn ensure_target(&mut self, width: u32, height: u32) -> u32 {
        let needs_alloc = match &self.target_cache {
            Some((w, h, _, _, _, _, _, _, _, _)) => *w != width || *h != height,
            None => true,
        };
        if needs_alloc {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen_target"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let msaa_texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen_msaa_4x"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 4,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let msaa_view = msaa_texture.create_view(&wgpu::TextureViewDescriptor::default());
            let stencil_texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen_stencil_4x"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 4,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth24PlusStencil8,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let stencil_view = stencil_texture.create_view(&wgpu::TextureViewDescriptor::default());
            let unpadded_bytes_per_row = width * 4;
            let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
            let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback_buffer"),
                size: (padded_bytes_per_row * height) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.target_cache = Some((
                width,
                height,
                texture,
                view,
                msaa_texture,
                msaa_view,
                stencil_texture,
                stencil_view,
                readback,
                padded_bytes_per_row,
            ));
        }
        self.target_cache.as_ref().unwrap().9
    }

    fn ensure_instance_buffer(&mut self, instances: &[InstanceData]) {
        let needed = instances.len().max(1);
        let needs_alloc = match &self.instance_buffer {
            Some((cap, _)) => *cap < needed,
            None => true,
        };
        if needs_alloc {
            let cap = needed.next_power_of_two();
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instance_vb"),
                size: (cap * std::mem::size_of::<InstanceData>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.instance_buffer = Some((cap, buf));
        }
        if !instances.is_empty() {
            let (_, buf) = self.instance_buffer.as_ref().unwrap();
            self.queue.write_buffer(buf, 0, bytemuck::cast_slice(instances));
        }
    }

    fn upload_tree(&self, tree: &usvg::Tree) -> GpuMesh {
        let mut buffers: VertexBuffers<Vertex, u32> = VertexBuffers::new();
        let mut fill_tess = FillTessellator::new();
        let mut stroke_tess = StrokeTessellator::new();
        tessellate_group(tree.root(), &mut fill_tess, &mut stroke_tess, &mut buffers);

        let mut bounds = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for v in &buffers.vertices {
            bounds[0] = bounds[0].min(v.position[0]);
            bounds[1] = bounds[1].min(v.position[1]);
            bounds[2] = bounds[2].max(v.position[0]);
            bounds[3] = bounds[3].max(v.position[1]);
        }
        if !bounds[0].is_finite() {
            bounds = [0.0, 0.0, tree.size().width(), tree.size().height()];
        }

        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("svg_vb"),
                contents: bytemuck::cast_slice(&buffers.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let index_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("svg_ib"),
                contents: bytemuck::cast_slice(&buffers.indices),
                usage: wgpu::BufferUsages::INDEX,
            });

        GpuMesh {
            vertex_buffer,
            index_buffer,
            index_count: buffers.indices.len() as u32,
            svg_size: [tree.size().width(), tree.size().height()],
            bounds,
        }
    }

    fn load_text_mesh(&mut self, text: &TextStyle) -> Result<String, RenderError> {
        let key = format!(
            "__text__:{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{}",
            text.content,
            text.font_size,
            text.color,
            text.font_family,
            text.align,
            text.max_width,
            text.stroke_color,
            text.stroke_width
        );
        if !self.mesh_cache.contains_key(&key) {
            let tree = parse_text_svg(text)?;
            let mesh = self.upload_tree(&tree);
            self.mesh_cache.insert(key.clone(), mesh);
        }
        Ok(key)
    }

    fn load_texture(&mut self, relative_path: &str) -> Result<&GpuTexture, RenderError> {
        if !self.tex_cache.contains_key(relative_path) {
            let full_path = self.base_dir.join(relative_path);
            let pix = Pixmap::load_png(&full_path).map_err(|e| RenderError::PngEncode {
                message: format!("failed to load PNG {}: {e}", full_path.display()),
            })?;
            let (w, h) = (pix.width(), pix.height());
            let mut rgba = Vec::with_capacity(pix.data().len());
            for px in pix.data().chunks_exact(4) {
                let a = px[3];
                if a == 255 || a == 0 {
                    rgba.extend_from_slice(px);
                } else {
                    let af = a as f32 / 255.0;
                    rgba.push(((px[0] as f32 / af).min(255.0)) as u8);
                    rgba.push(((px[1] as f32 / af).min(255.0)) as u8);
                    rgba.push(((px[2] as f32 / af).min(255.0)) as u8);
                    rgba.push(a);
                }
            }
            let size = wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            };
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("png_asset_tex"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                size,
            );
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("png_asset_bg"),
                layout: &self.tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.tex_sampler),
                    },
                ],
            });
            self.tex_cache.insert(
                relative_path.to_string(),
                GpuTexture {
                    bind_group,
                    size: [w as f32, h as f32],
                },
            );
        }
        Ok(self.tex_cache.get(relative_path).unwrap())
    }

    fn load_mesh(&mut self, relative_path: &str) -> Result<&GpuMesh, RenderError> {
        if !self.mesh_cache.contains_key(relative_path) {
            let full_path = self.base_dir.join(relative_path);
            let bytes = fs::read(&full_path).map_err(|source| RenderError::AssetRead {
                path: full_path.clone(),
                source,
            })?;
            let mut options = usvg::Options::default();
            options.resources_dir = full_path.parent().map(|p| p.to_path_buf());
            let tree =
                usvg::Tree::from_data(&bytes, &options).map_err(|source| RenderError::SvgParse {
                    path: full_path,
                    source,
                })?;
            let mesh = self.upload_tree(&tree);
            self.mesh_cache.insert(relative_path.to_string(), mesh);
        }
        Ok(self.mesh_cache.get(relative_path).unwrap())
    }

    /// Stress-benchmarks GPU instancing + SpatialGrid viewport culling on `total_instances` items.
    /// Returns `(total_instances, visible_count, index_build_ms, frame_render_ms)`.
    pub fn benchmark_instancing(
        &mut self,
        asset_path: &str,
        total_instances: usize,
        width: u32,
        height: u32,
    ) -> Result<(usize, usize, f64, f64), RenderError> {
        let _ = self.load_mesh(asset_path)?;
        let bounds = self.mesh_cache.get(asset_path).unwrap().bounds;
        let svg_size = self.mesh_cache.get(asset_path).unwrap().svg_size;

        let build_t0 = std::time::Instant::now();
        let cols = (total_instances as f32).sqrt().ceil().max(1.0);
        let cell_size = 256.0_f32;
        let mut all_instances = Vec::with_capacity(total_instances);
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();

        for i in 0..total_instances {
            let gx = (i as f32) % cols;
            let gy = ((i as f32) / cols).floor();
            let x = (gx - cols * 0.25) * 28.0;
            let y = (gy - cols * 0.25) * 28.0;
            let local = SkiaTransform::from_translate(x, y)
                .pre_scale(0.12, 0.12)
                .pre_translate(-svg_size[0] * 0.5, -svg_size[1] * 0.5);
            let ndc = to_ndc_matrix(local, width as f32, height as f32);
            all_instances.push(InstanceData {
                col0: ndc[0],
                col1: ndc[1],
                col2: ndc[2],
                col3: ndc[3],
                opacity: [0.85, 0.0, 0.0, 0.0],
            });
            // Index world-space center into uniform spatial grid cells.
            let cx = (x / cell_size).floor() as i32;
            let cy = (y / cell_size).floor() as i32;
            grid.entry((cx, cy)).or_default().push(i as u32);
        }
        let build_ms = build_t0.elapsed().as_secs_f64() * 1000.0;

        let frame_t0 = std::time::Instant::now();
        let mut visible_instances = Vec::with_capacity(2048);
        let min_cx = ((-svg_size[0] * 0.2) / cell_size).floor() as i32;
        let max_cx = ((width as f32 + svg_size[0] * 0.2) / cell_size).ceil() as i32;
        let min_cy = ((-svg_size[1] * 0.2) / cell_size).floor() as i32;
        let max_cy = ((height as f32 + svg_size[1] * 0.2) / cell_size).ceil() as i32;

        for cy in min_cy..=max_cy {
            for cx in min_cx..=max_cx {
                if let Some(bucket) = grid.get(&(cx, cy)) {
                    for &idx in bucket {
                        let inst = all_instances[idx as usize];
                        let ndc = [inst.col0, inst.col1, inst.col2, inst.col3];
                        if is_visible_in_ndc(&ndc, bounds) {
                            visible_instances.push(inst);
                        }
                    }
                }
            }
        }

        let visible_count = visible_instances.len();
        self.ensure_instance_buffer(&visible_instances);
        let _ = self.ensure_target(width, height);

        let (_, _, _, view, _, msaa_view, _, stencil_view, _, _) = self.target_cache.as_ref().unwrap();
        let (_, inst_buf) = self.instance_buffer.as_ref().unwrap();
        let mesh = self.mesh_cache.get(asset_path).unwrap();

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("bench_inst_encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bench_inst_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: msaa_view,
                    resolve_target: Some(view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            if visible_count > 0 && mesh.index_count > 0 {
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_vertex_buffer(1, inst_buf.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..visible_count as u32);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        self.device.poll(wgpu::Maintain::Wait);
        let frame_ms = frame_t0.elapsed().as_secs_f64() * 1000.0;

        Ok((total_instances, visible_count, build_ms, frame_ms))
    }
}

impl VectorRenderer for WgpuRenderer {
    fn backend_name(&self) -> &'static str {
        "gpu-wgpu"
    }

    fn clear_cache(&mut self) {
        self.mesh_cache.clear();
        self.tex_cache.clear();
    }

    fn render_scene(
        &mut self,
        scene: &EvaluatedScene,
        override_size: Option<(u32, u32)>,
    ) -> Result<Pixmap, RenderError> {
        let (width, height) = override_size.unwrap_or((scene.canvas.width, scene.canvas.height));
        let mut layer_targets: Vec<Option<BatchTarget>> = Vec::with_capacity(scene.layers.len());
        let mut dynamic_meshes: Vec<(wgpu::Buffer, wgpu::Buffer, u32)> = Vec::new();
        for layer in &scene.layers {
            if layer.transform.opacity > 0.0 {
                if let Some(dm) = &layer.deformed_mesh {
                    if dm.indices.is_empty() {
                        layer_targets.push(None);
                    } else if let Some(tex_src) = dm
                        .texture_source
                        .as_deref()
                        .filter(|s| s.to_ascii_lowercase().ends_with(".png"))
                    {
                        let _ = self.load_texture(tex_src)?;
                        let tverts: Vec<TexVertex> = dm
                            .vertices
                            .iter()
                            .map(|v| TexVertex {
                                position: v.position,
                                uv: v.uv,
                            })
                            .collect();
                        let vb = self
                            .device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("skinned_tex_vb"),
                                contents: bytemuck::cast_slice(&tverts),
                                usage: wgpu::BufferUsages::VERTEX,
                            });
                        let ib = self
                            .device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("skinned_tex_ib"),
                                contents: bytemuck::cast_slice(&dm.indices),
                                usage: wgpu::BufferUsages::INDEX,
                            });
                        let dyn_idx = dynamic_meshes.len();
                        dynamic_meshes.push((vb, ib, dm.indices.len() as u32));
                        layer_targets.push(Some(BatchTarget::DynamicTexturedMesh(
                            dyn_idx,
                            tex_src.to_string(),
                        )));
                    } else {
                        let verts: Vec<Vertex> = dm
                            .vertices
                            .iter()
                            .map(|v| Vertex {
                                position: v.position,
                                color: v.color,
                            })
                            .collect();
                        let vb = self
                            .device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("skinned_vb"),
                                contents: bytemuck::cast_slice(&verts),
                                usage: wgpu::BufferUsages::VERTEX,
                            });
                        let ib = self
                            .device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("skinned_ib"),
                                contents: bytemuck::cast_slice(&dm.indices),
                                usage: wgpu::BufferUsages::INDEX,
                            });
                        let dyn_idx = dynamic_meshes.len();
                        dynamic_meshes.push((vb, ib, dm.indices.len() as u32));
                        layer_targets.push(Some(BatchTarget::DynamicMesh(dyn_idx)));
                    }
                } else if let Some(vs) = &layer.vector_shape {
                    let (verts, indices) = tessellate_vector_shape(vs);
                    if indices.is_empty() {
                        layer_targets.push(None);
                    } else {
                        let vb = self
                            .device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("vector_shape_vb"),
                                contents: bytemuck::cast_slice(&verts),
                                usage: wgpu::BufferUsages::VERTEX,
                            });
                        let ib = self
                            .device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("vector_shape_ib"),
                                contents: bytemuck::cast_slice(&indices),
                                usage: wgpu::BufferUsages::INDEX,
                            });
                        let dyn_idx = dynamic_meshes.len();
                        dynamic_meshes.push((vb, ib, indices.len() as u32));
                        layer_targets.push(Some(BatchTarget::DynamicLocalMesh(dyn_idx)));
                    }
                } else if let Some(txt) = &layer.text {
                    layer_targets.push(Some(BatchTarget::Mesh(self.load_text_mesh(txt)?)));
                } else if layer.asset_source.to_ascii_lowercase().ends_with(".png") {
                    let _ = self.load_texture(&layer.asset_source)?;
                    self.tex_last_used.insert(layer.asset_source.clone(), self.frame_epoch);
                    layer_targets.push(Some(BatchTarget::Texture(layer.asset_source.clone())));
                } else if layer.asset_source.is_empty() {
                    // Empty group/pivot container layer (used for parent-child transform hierarchies).
                    layer_targets.push(None);
                } else {
                    let _ = self.load_mesh(&layer.asset_source)?;
                    self.mesh_last_used.insert(layer.asset_source.clone(), self.frame_epoch);
                    layer_targets.push(Some(BatchTarget::Mesh(layer.asset_source.clone())));
                }
            } else {
                layer_targets.push(None);
            }
        }

        self.frame_epoch = self.frame_epoch.wrapping_add(1);
        self.evict_stale_gpu_caches();
        let scale_x = width as f32 / scene.canvas.width.max(1) as f32;
        let scale_y = height as f32 / scene.canvas.height.max(1) as f32;
        let canvas_scale = SkiaTransform::from_scale(scale_x, scale_y);

        let camera_transform = if let Some(cam) = scene.camera {
            let cx = scene.canvas.width as f32 * 0.5;
            let cy = scene.canvas.height as f32 * 0.5;
            SkiaTransform::from_translate(cx, cy)
                .pre_scale(cam.zoom, cam.zoom)
                .pre_rotate(-cam.roll)
                .pre_translate(-cx - cam.position[0], -cy - cam.position[1])
        } else {
            SkiaTransform::identity()
        };

        // Build contiguous instanced batches + hardware stencil masks + GPU Gaussian filter jobs.
        let mut instances: Vec<InstanceData> = Vec::with_capacity(scene.layers.len() * 2);
        let mut batches: Vec<(
            BatchTarget,
            u32,
            u32,
            Option<[u32; 4]>,
            Option<u32>,
            vectorfilm_core::BlendMode,
        )> = Vec::new();
        let mut filter_jobs: Vec<GpuFilterJob> = Vec::new();
        let mut next_stencil_ref: u32 = 1;

        for (layer, maybe_target) in scene.layers.iter().zip(layer_targets.into_iter()) {
            let Some(target) = maybe_target else {
                continue;
            };
            let (item_size, item_bounds, is_tex, is_world_space) = match &target {
                BatchTarget::Mesh(k) => {
                    let m = self.mesh_cache.get(k).unwrap();
                    if m.index_count == 0 {
                        continue;
                    }
                    (m.svg_size, m.bounds, false, false)
                }
                BatchTarget::Texture(k) => {
                    let t = self.tex_cache.get(k).unwrap();
                    (t.size, [0.0, 0.0, 1.0, 1.0], true, false)
                }
                BatchTarget::DynamicMesh(_) | BatchTarget::DynamicTexturedMesh(_, _) => {
                    ([1.0, 1.0], [0.0, 0.0, 1.0, 1.0], false, true)
                }
                BatchTarget::DynamicLocalMesh(_)
                | BatchTarget::MaskWrite(_, _)
                | BatchTarget::GpuFilter(_, _) => {
                    ([0.0, 0.0], [-1e6, -1e6, 1e6, 1e6], false, false)
                }
            };

            let effective_cam = if layer.screen_space {
                SkiaTransform::identity()
            } else {
                camera_transform
            };
            let cam_25d = if layer.screen_space { None } else { scene.camera };
            let cam_has_3d = cam_25d.is_some_and(|c| {
                c.perspective > 10.0
                    || c.z.abs() > 1e-4
                    || c.yaw.abs() > 1e-4
                    || c.pitch.abs() > 1e-4
            });
            let use_25d = !is_world_space
                && (layer.transform.rotation_x.abs() > 1e-4
                    || layer.transform.rotation_y.abs() > 1e-4
                    || cam_has_3d);

            let ndc = if use_25d {
                build_25d_ndc_matrix(
                    layer.transform,
                    layer.anchor,
                    item_size,
                    is_tex,
                    cam_25d,
                    scene.canvas.width as f32,
                    scene.canvas.height as f32,
                )
            } else {
                let t = if is_world_space {
                    canvas_scale.pre_concat(effective_cam)
                } else {
                    let half_w = item_size[0] * 0.5;
                    let half_h = item_size[1] * 0.5;
                    let anchor_offset = match layer.anchor {
                        vectorfilm_core::Anchor::TopLeft => [0.0, 0.0],
                        vectorfilm_core::Anchor::Center => [-half_w, -half_h],
                        vectorfilm_core::Anchor::BottomCenter => [-half_w, -item_size[1]],
                    };
                    let mut layer_local = SkiaTransform::from_translate(
                        layer.transform.position[0] + anchor_offset[0],
                        layer.transform.position[1] + anchor_offset[1],
                    )
                    .pre_translate(half_w, half_h)
                    .pre_rotate(layer.transform.rotation)
                    .pre_scale(layer.transform.scale[0], layer.transform.scale[1])
                    .pre_translate(-half_w, -half_h);
                    if is_tex {
                        layer_local = layer_local.pre_scale(item_size[0], item_size[1]);
                    }
                    canvas_scale
                        .pre_concat(effective_cam)
                        .pre_concat(layer_local)
                };
                to_ndc_matrix(t, width as f32, height as f32)
            };

            if !is_world_space && !use_25d && !is_visible_in_ndc(&ndc, item_bounds) {
                continue;
            }

            let scissor = layer.clip_rect.map(|[cx, cy, cw, ch]| {
                let sx = (cx * scale_x).clamp(0.0, width as f32) as u32;
                let sy = (cy * scale_y).clamp(0.0, height as f32) as u32;
                let sw = ((cw * scale_x).max(0.0) as u32).min(width.saturating_sub(sx));
                let sh = ((ch * scale_y).max(0.0) as u32).min(height.saturating_sub(sy));
                [sx, sy, sw, sh]
            });

            // Hardware GPU Stencil Mask (Flash Mask Layer / clip_mask_d)
            let mut active_stencil: Option<u32> = None;
            if let Some(mask) = &layer.clip_mask {
                let (m_verts, m_indices) = tessellate_bezier_mask_path(&mask.path);
                if !m_indices.is_empty() && next_stencil_ref <= 255 {
                    let sref = next_stencil_ref;
                    next_stencil_ref += 1;
                    let vb = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("stencil_mask_vb"),
                            contents: bytemuck::cast_slice(&m_verts),
                            usage: wgpu::BufferUsages::VERTEX,
                        });
                    let ib = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("stencil_mask_ib"),
                            contents: bytemuck::cast_slice(&m_indices),
                            usage: wgpu::BufferUsages::INDEX,
                        });
                    let mask_dyn_idx = dynamic_meshes.len();
                    dynamic_meshes.push((vb, ib, m_indices.len() as u32));

                    let mask_use_25d = mask.transform.rotation_x.abs() > 1e-4
                        || mask.transform.rotation_y.abs() > 1e-4
                        || cam_has_3d;
                    let mask_ndc = if mask_use_25d {
                        build_25d_ndc_matrix(
                            mask.transform,
                            vectorfilm_core::Anchor::TopLeft,
                            [0.0, 0.0],
                            false,
                            cam_25d,
                            scene.canvas.width as f32,
                            scene.canvas.height as f32,
                        )
                    } else {
                        let mask_local = SkiaTransform::from_translate(
                            mask.transform.position[0],
                            mask.transform.position[1],
                        )
                        .pre_rotate(mask.transform.rotation)
                        .pre_scale(mask.transform.scale[0], mask.transform.scale[1]);
                        let mask_t = canvas_scale
                            .pre_concat(effective_cam)
                            .pre_concat(mask_local);
                        to_ndc_matrix(mask_t, width as f32, height as f32)
                    };
                    let mask_inst_idx = instances.len() as u32;
                    instances.push(InstanceData {
                        col0: mask_ndc[0],
                        col1: mask_ndc[1],
                        col2: mask_ndc[2],
                        col3: mask_ndc[3],
                        opacity: [1.0, 0.0, 0.0, 0.0],
                    });
                    batches.push((
                        BatchTarget::MaskWrite(mask_dyn_idx, sref),
                        mask_inst_idx,
                        1,
                        scissor,
                        None,
                        vectorfilm_core::BlendMode::Normal,
                    ));
                    active_stencil = Some(sref);
                }
            }

            let idx = instances.len() as u32;
            instances.push(InstanceData {
                col0: ndc[0],
                col1: ndc[1],
                col2: ndc[2],
                col3: ndc[3],
                opacity: [layer.transform.opacity * scene.shot_fade, 0.0, 0.0, 0.0],
            });

            // Enqueue true 2-pass GPU Gaussian Blur / Glow / DropShadow filters
            let mut suppress_crisp_draw = false;
            if let BatchTarget::DynamicLocalMesh(dyn_idx) = target {
                if !layer.filters.is_empty() {
                    for f in &layer.filters {
                        match *f {
                            vectorfilm_core::vector::EvaluatedLayerFilter::DropShadow {
                                offset,
                                blur,
                                color,
                            } => {
                                let jidx = filter_jobs.len();
                                filter_jobs.push(GpuFilterJob {
                                    offset: [offset[0] * scale_x, offset[1] * scale_y],
                                    blur: (blur * scale_x).max(0.5),
                                    tint: [
                                        color[0] as f32 / 255.0,
                                        color[1] as f32 / 255.0,
                                        color[2] as f32 / 255.0,
                                        color[3] as f32 / 255.0,
                                    ],
                                    use_tint: true,
                                    strength: 1.0,
                                });
                                batches.push((
                                    BatchTarget::GpuFilter(dyn_idx, jidx),
                                    idx,
                                    1,
                                    scissor,
                                    active_stencil,
                                    layer.blend_mode,
                                ));
                            }
                            vectorfilm_core::vector::EvaluatedLayerFilter::Glow {
                                blur,
                                color,
                                strength,
                            } => {
                                let jidx = filter_jobs.len();
                                filter_jobs.push(GpuFilterJob {
                                    offset: [0.0, 0.0],
                                    blur: (blur * scale_x).max(1.0),
                                    tint: [
                                        color[0] as f32 / 255.0,
                                        color[1] as f32 / 255.0,
                                        color[2] as f32 / 255.0,
                                        color[3] as f32 / 255.0,
                                    ],
                                    use_tint: true,
                                    strength,
                                });
                                batches.push((
                                    BatchTarget::GpuFilter(dyn_idx, jidx),
                                    idx,
                                    1,
                                    scissor,
                                    active_stencil,
                                    layer.blend_mode,
                                ));
                            }
                            vectorfilm_core::vector::EvaluatedLayerFilter::Blur { radius } => {
                                if radius > 0.5 {
                                    let jidx = filter_jobs.len();
                                    filter_jobs.push(GpuFilterJob {
                                        offset: [0.0, 0.0],
                                        blur: radius * scale_x,
                                        tint: [1.0, 1.0, 1.0, 1.0],
                                        use_tint: false,
                                        strength: 1.0,
                                    });
                                    batches.push((
                                        BatchTarget::GpuFilter(dyn_idx, jidx),
                                        idx,
                                        1,
                                        scissor,
                                        active_stencil,
                                        layer.blend_mode,
                                    ));
                                    suppress_crisp_draw = true;
                                }
                            }
                        }
                    }
                }
            }

            if !suppress_crisp_draw {
                if let Some((last_target, _, count, last_scissor, last_stencil, last_blend)) =
                    batches.last_mut()
                {
                    if *last_target == target
                        && *last_scissor == scissor
                        && *last_stencil == active_stencil
                        && *last_blend == layer.blend_mode
                    {
                        *count += 1;
                        continue;
                    }
                }
                batches.push((target, idx, 1, scissor, active_stencil, layer.blend_mode));
            }
        }

        self.ensure_instance_buffer(&instances);
        let padded_bytes_per_row = self.ensure_target(width, height);
        if !filter_jobs.is_empty() {
            self.ensure_filter_targets(width, height);
        }
        let (_, _, tex, view, _, msaa_view, _, stencil_view, readback, _) =
            self.target_cache.as_ref().unwrap();
        let (_, inst_buf) = self.instance_buffer.as_ref().unwrap();

        let [r, g, b, a] = scene.background;
        let clear = wgpu::Color {
            r: (r as f64 / 255.0) * scene.shot_fade as f64,
            g: (g as f64 / 255.0) * scene.shot_fade as f64,
            b: (b as f64 / 255.0) * scene.shot_fade as f64,
            a: a as f64 / 255.0,
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("render_encoder"),
            });

        // Split batches into contiguous segments separated by GpuFilter offscreen blur passes
        let mut cursor = 0usize;
        let mut is_first_pass = true;
        loop {
            let next_filter = batches[cursor..]
                .iter()
                .position(|b| matches!(b.0, BatchTarget::GpuFilter(_, _)))
                .map(|rel| cursor + rel);
            let seg_end = next_filter.unwrap_or(batches.len());
            let is_final_pass = next_filter.is_none();

            if cursor < seg_end || is_first_pass || is_final_pass {
                let color_load = if is_first_pass {
                    wgpu::LoadOp::Clear(clear)
                } else {
                    wgpu::LoadOp::Load
                };
                let depth_load = if is_first_pass {
                    wgpu::LoadOp::Clear(1.0)
                } else {
                    wgpu::LoadOp::Load
                };
                let stencil_load = if is_first_pass {
                    wgpu::LoadOp::Clear(0)
                } else {
                    wgpu::LoadOp::Load
                };
                is_first_pass = false;

                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("main_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: msaa_view,
                        resolve_target: if is_final_pass { Some(view) } else { None },
                        ops: wgpu::Operations {
                            load: color_load,
                            store: if is_final_pass {
                                wgpu::StoreOp::Discard
                            } else {
                                wgpu::StoreOp::Store
                            },
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: stencil_view,
                        depth_ops: Some(wgpu::Operations {
                            load: depth_load,
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: Some(wgpu::Operations {
                            load: stencil_load,
                            store: wgpu::StoreOp::Store,
                        }),
                    }),
                    occlusion_query_set: None,
                    timestamp_writes: None,
                });
                if cursor < seg_end {
                    pass.set_vertex_buffer(1, inst_buf.slice(..));
                    for (target, start_inst, count, scissor, stencil_ref, blend_mode) in
                        &batches[cursor..seg_end]
                    {
                        if let Some([sx, sy, sw, sh]) = *scissor {
                            if sw == 0 || sh == 0 {
                                continue;
                            }
                            pass.set_scissor_rect(sx, sy, sw, sh);
                        } else {
                            pass.set_scissor_rect(0, 0, width, height);
                        }
                        match target {
                            BatchTarget::MaskWrite(dyn_idx, sref) => {
                                let (vb, ib, idx_count) = &dynamic_meshes[*dyn_idx];
                                pass.set_pipeline(&self.mask_write_pipeline);
                                pass.set_stencil_reference(*sref);
                                pass.set_vertex_buffer(0, vb.slice(..));
                                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                                pass.draw_indexed(
                                    0..*idx_count,
                                    0,
                                    *start_inst..(*start_inst + *count),
                                );
                            }
                            BatchTarget::Mesh(mesh_key) => {
                                let mesh = self.mesh_cache.get(mesh_key).unwrap();
                                if let Some(sref) = *stencil_ref {
                                    pass.set_pipeline(&self.masked_pipeline);
                                    pass.set_stencil_reference(sref);
                                } else {
                                    let p = match blend_mode {
                                        vectorfilm_core::BlendMode::Add => &self.pipeline_add,
                                        vectorfilm_core::BlendMode::Screen => &self.pipeline_screen,
                                        vectorfilm_core::BlendMode::Multiply => &self.pipeline_multiply,
                                        _ => &self.pipeline,
                                    };
                                    pass.set_pipeline(p);
                                }
                                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                                pass.set_index_buffer(
                                    mesh.index_buffer.slice(..),
                                    wgpu::IndexFormat::Uint32,
                                );
                                pass.draw_indexed(
                                    0..mesh.index_count,
                                    0,
                                    *start_inst..(*start_inst + *count),
                                );
                            }
                            BatchTarget::Texture(tex_key) => {
                                let tex = self.tex_cache.get(tex_key).unwrap();
                                pass.set_pipeline(&self.tex_pipeline);
                                pass.set_bind_group(0, &tex.bind_group, &[]);
                                pass.set_vertex_buffer(0, self.quad_vb.slice(..));
                                pass.set_index_buffer(
                                    self.quad_ib.slice(..),
                                    wgpu::IndexFormat::Uint32,
                                );
                                pass.draw_indexed(0..6, 0, *start_inst..(*start_inst + *count));
                            }
                            BatchTarget::DynamicMesh(dyn_idx)
                            | BatchTarget::DynamicLocalMesh(dyn_idx) => {
                                let (vb, ib, idx_count) = &dynamic_meshes[*dyn_idx];
                                if let Some(sref) = *stencil_ref {
                                    pass.set_pipeline(&self.masked_pipeline);
                                    pass.set_stencil_reference(sref);
                                } else {
                                    let p = match blend_mode {
                                        vectorfilm_core::BlendMode::Add => &self.pipeline_add,
                                        vectorfilm_core::BlendMode::Screen => &self.pipeline_screen,
                                        vectorfilm_core::BlendMode::Multiply => &self.pipeline_multiply,
                                        _ => &self.pipeline,
                                    };
                                    pass.set_pipeline(p);
                                }
                                pass.set_vertex_buffer(0, vb.slice(..));
                                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                                pass.draw_indexed(
                                    0..*idx_count,
                                    0,
                                    *start_inst..(*start_inst + *count),
                                );
                            }
                            BatchTarget::DynamicTexturedMesh(dyn_idx, tex_key) => {
                                let (vb, ib, idx_count) = &dynamic_meshes[*dyn_idx];
                                let tex = self.tex_cache.get(tex_key).unwrap();
                                pass.set_pipeline(&self.tex_pipeline);
                                pass.set_bind_group(0, &tex.bind_group, &[]);
                                pass.set_vertex_buffer(0, vb.slice(..));
                                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                                pass.draw_indexed(
                                    0..*idx_count,
                                    0,
                                    *start_inst..(*start_inst + *count),
                                );
                            }
                            BatchTarget::GpuFilter(_, _) => {}
                        }
                    }
                }
            }

            let Some(f_idx) = next_filter else {
                break;
            };
            let (target, start_inst, count, scissor, stencil_ref, _) = &batches[f_idx];
            if let BatchTarget::GpuFilter(dyn_idx, job_idx) = *target {
                let job = &filter_jobs[job_idx];
                let (vb, ib, idx_count) = &dynamic_meshes[dyn_idx];
                let fc = self.filter_cache.as_ref().unwrap();

                // Pass A: Render crisp layer geometry into offscreen 1x tex_a
                {
                    let mut p_src = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("filter_src_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &fc.view_a,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        occlusion_query_set: None,
                        timestamp_writes: None,
                    });
                    p_src.set_pipeline(&self.pipeline_1x);
                    p_src.set_vertex_buffer(0, vb.slice(..));
                    p_src.set_vertex_buffer(1, inst_buf.slice(..));
                    p_src.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    p_src.draw_indexed(0..*idx_count, 0, *start_inst..(*start_inst + *count));
                }

                // Pass B: Horizontal 17-tap Gaussian blur tex_a -> tex_b (with optional offset + tint)
                let h_uni = BlurUniform {
                    dir_texel: [1.0 / width.max(1) as f32, 0.0],
                    offset_uv: [
                        -job.offset[0] / width.max(1) as f32,
                        -job.offset[1] / height.max(1) as f32,
                    ],
                    tint: job.tint,
                    radius: job.blur,
                    use_tint: if job.use_tint { 1.0 } else { 0.0 },
                    strength: 1.0,
                    _pad: 0.0,
                };
                let h_buf = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("blur_h_uni"),
                        contents: bytemuck::bytes_of(&h_uni),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                let h_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("blur_h_bg"),
                    layout: &self.blur_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&fc.view_a),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.tex_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: h_buf.as_entire_binding(),
                        },
                    ],
                });
                {
                    let mut p_h = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("blur_h_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &fc.view_b,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        occlusion_query_set: None,
                        timestamp_writes: None,
                    });
                    p_h.set_pipeline(&self.blur_h_pipeline);
                    p_h.set_bind_group(0, &h_bg, &[]);
                    p_h.draw(0..3, 0..1);
                }

                // Pass C: Vertical 17-tap Gaussian blur tex_b -> composite onto 4x MSAA main target!
                let v_uni = BlurUniform {
                    dir_texel: [0.0, 1.0 / height.max(1) as f32],
                    offset_uv: [0.0, 0.0],
                    tint: [1.0, 1.0, 1.0, 1.0],
                    radius: job.blur,
                    use_tint: 0.0,
                    strength: job.strength,
                    _pad: 0.0,
                };
                let v_buf = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("blur_v_uni"),
                        contents: bytemuck::bytes_of(&v_uni),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                let v_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("blur_v_bg"),
                    layout: &self.blur_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&fc.view_b),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.tex_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: v_buf.as_entire_binding(),
                        },
                    ],
                });
                {
                    let mut p_v = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("blur_v_comp_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: msaa_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: stencil_view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            }),
                        }),
                        occlusion_query_set: None,
                        timestamp_writes: None,
                    });
                    if let Some([sx, sy, sw, sh]) = *scissor {
                        if sw > 0 && sh > 0 {
                            p_v.set_scissor_rect(sx, sy, sw, sh);
                        }
                    }
                    if let Some(sref) = *stencil_ref {
                        p_v.set_pipeline(&self.blur_v_comp_masked_pipeline);
                        p_v.set_stencil_reference(sref);
                    } else {
                        p_v.set_pipeline(&self.blur_v_comp_pipeline);
                    }
                    p_v.set_bind_group(0, &v_bg, &[]);
                    p_v.draw(0..3, 0..1);
                }
            }
            cursor = f_idx + 1;
        }

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| RenderError::PngEncode {
                message: format!("gpu readback channel error: {e}"),
            })?
            .map_err(|e| RenderError::PngEncode {
                message: format!("gpu buffer map error: {e}"),
            })?;

        let mapped = slice.get_mapped_range();
        let mut pixmap =
            Pixmap::new(width, height).ok_or(RenderError::PixmapAlloc { width, height })?;
        let dst = pixmap.data_mut();
        let row_bytes = (width * 4) as usize;
        for y in 0..height as usize {
            let src_start = y * padded_bytes_per_row as usize;
            let dst_start = y * row_bytes;
            dst[dst_start..dst_start + row_bytes]
                .copy_from_slice(&mapped[src_start..src_start + row_bytes]);
        }
        drop(mapped);
        readback.unmap();

        if let Some(pp) = scene.post_process {
            crate::apply_post_process(&mut pixmap, pp);
        }
        if let Some(tr) = scene.active_transition {
            crate::apply_transition_overlay(&mut pixmap, tr);
        }

        Ok(pixmap)
    }
}

fn is_visible_in_ndc(m: &[[f32; 4]; 4], bounds: [f32; 4]) -> bool {
    let corners = [
        [bounds[0], bounds[1]],
        [bounds[2], bounds[1]],
        [bounds[0], bounds[3]],
        [bounds[2], bounds[3]],
    ];
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for [x, y] in corners {
        let nx = m[0][0] * x + m[1][0] * y + m[3][0];
        let ny = m[0][1] * x + m[1][1] * y + m[3][1];
        min_x = min_x.min(nx);
        max_x = max_x.max(nx);
        min_y = min_y.min(ny);
        max_y = max_y.max(ny);
    }
    max_x >= -1.0 && min_x <= 1.0 && max_y >= -1.0 && min_y <= 1.0
}

fn build_lyon_bezier_path(path: &vectorfilm_core::vector::BezierPath) -> LyonPath {
    let mut builder = LyonPath::builder();
    builder.begin(point(path.start[0], path.start[1]));
    for seg in &path.segments {
        builder.cubic_bezier_to(
            point(seg.ctrl1[0], seg.ctrl1[1]),
            point(seg.ctrl2[0], seg.ctrl2[1]),
            point(seg.to[0], seg.to[1]),
        );
    }
    builder.end(path.closed);
    for sub in &path.subpaths {
        builder.begin(point(sub.start[0], sub.start[1]));
        for seg in &sub.segments {
            builder.cubic_bezier_to(
                point(seg.ctrl1[0], seg.ctrl1[1]),
                point(seg.ctrl2[0], seg.ctrl2[1]),
                point(seg.to[0], seg.to[1]),
            );
        }
        builder.end(sub.closed);
    }
    builder.build()
}

fn fill_options_for(path: &vectorfilm_core::vector::BezierPath) -> FillOptions {
    let rule = match path.fill_rule {
        vectorfilm_core::vector::FillRule::EvenOdd => lyon_tessellation::FillRule::EvenOdd,
        vectorfilm_core::vector::FillRule::NonZero => lyon_tessellation::FillRule::NonZero,
    };
    FillOptions::tolerance(0.35).with_fill_rule(rule)
}

fn tessellate_bezier_mask_path(path: &vectorfilm_core::vector::BezierPath) -> (Vec<Vertex>, Vec<u32>) {
    let mut buffers: VertexBuffers<Vertex, u32> = VertexBuffers::new();
    let mut fill_tess = FillTessellator::new();
    let lyon_path = build_lyon_bezier_path(path);
    let _ = fill_tess.tessellate_path(
        &lyon_path,
        &fill_options_for(path),
        &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| {
            let p = v.position();
            Vertex {
                position: [p.x, p.y],
                color: [1.0, 1.0, 1.0, 1.0],
            }
        }),
    );
    (buffers.vertices, buffers.indices)
}

fn tessellate_vector_shape(
    vs: &vectorfilm_core::vector::EvaluatedVectorShape,
) -> (Vec<Vertex>, Vec<u32>) {
    let mut buffers: VertexBuffers<Vertex, u32> = VertexBuffers::new();
    let mut fill_tess = FillTessellator::new();
    let mut stroke_tess = StrokeTessellator::new();

    // 1. Fill tessellation (compound multi-subpath cubic Bézier -> GPU triangles with adaptive gradient subdivision)
    if let Some(fill) = &vs.fill {
        let lyon_path = build_lyon_bezier_path(&vs.path);
        let fill_start_vert = buffers.vertices.len();
        let fill_start_idx = buffers.indices.len();
        let primary_res = fill_tess.tessellate_path(
            &lyon_path,
            &fill_options_for(&vs.path),
            &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| {
                let p = v.position();
                let color =
                    vectorfilm_core::vector::sample_vector_fill_color(fill, [p.x, p.y]);
                Vertex {
                    position: [p.x, p.y],
                    color,
                }
            }),
        );
        if primary_res.is_err() {
            buffers.vertices.truncate(fill_start_vert);
            buffers.indices.truncate(fill_start_idx);
            if let Some(clean_path) = vs.path.sanitize_self_intersections(5) {
                let clean_lyon = build_lyon_bezier_path(&clean_path);
                let _ = fill_tess.tessellate_path(
                    &clean_lyon,
                    &fill_options_for(&clean_path),
                    &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| {
                        let p = v.position();
                        let color =
                            vectorfilm_core::vector::sample_vector_fill_color(fill, [p.x, p.y]);
                        Vertex {
                            position: [p.x, p.y],
                            color,
                        }
                    }),
                );
            }
        }
        let max_edge = match fill {
            vectorfilm_core::vector::EvaluatedVectorFill::RadialGradient { radius, .. } => {
                Some((*radius * 0.16).clamp(18.0, 56.0))
            }
            vectorfilm_core::vector::EvaluatedVectorFill::LinearGradient { stops, .. }
                if stops.len() > 2 =>
            {
                Some(56.0)
            }
            _ => None,
        };
        if let Some(limit) = max_edge {
            subdivide_gradient_range(
                &mut buffers.vertices,
                &mut buffers.indices,
                fill_start_idx,
                limit,
                |pt| vectorfilm_core::vector::sample_vector_fill_color(fill, pt),
            );
        }
    }

    // 2. Stroke tessellation across primary path + all compound subpaths (with native Trim Paths & Tapering)
    if let Some(st) = &vs.stroke {
        let mut pieces = Vec::new();
        for sub_path in std::iter::once(&vs.path).chain(vs.path.subpaths.iter()) {
            let poly = sub_path.flatten(14);
            pieces.extend(vectorfilm_core::vector::trim_polyline(
                &poly,
                st.trim_start,
                st.trim_end,
                st.trim_offset,
            ));
        }
        let col = [
            st.color[0] as f32 / 255.0,
            st.color[1] as f32 / 255.0,
            st.color[2] as f32 / 255.0,
            st.color[3] as f32 / 255.0,
        ];
        let stroke_opts = StrokeOptions::tolerance(0.35)
            .with_line_width(st.width)
            .with_line_cap(lyon_tessellation::LineCap::Round)
            .with_line_join(lyon_tessellation::LineJoin::Round);
        let has_taper = st.taper_start > 0.001 || st.taper_end > 0.001;
        for piece in pieces {
            if piece.len() < 2 {
                continue;
            }
            if has_taper {
                let outline = vectorfilm_core::vector::build_tapered_stroke_outline(
                    &piece,
                    st.width,
                    st.taper_start,
                    st.taper_end,
                );
                if outline.len() >= 3 {
                    let mut builder = LyonPath::builder();
                    builder.begin(point(outline[0][0], outline[0][1]));
                    for p in &outline[1..] {
                        builder.line_to(point(p[0], p[1]));
                    }
                    builder.end(true);
                    let lp = builder.build();
                    let _ = fill_tess.tessellate_path(
                        &lp,
                        &FillOptions::tolerance(0.35),
                        &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| {
                            let p = v.position();
                            Vertex {
                                position: [p.x, p.y],
                                color: col,
                            }
                        }),
                    );
                }
            } else {
                let mut builder = LyonPath::builder();
                builder.begin(point(piece[0][0], piece[0][1]));
                for p in &piece[1..] {
                    builder.line_to(point(p[0], p[1]));
                }
                builder.end(false);
                let lp = builder.build();
                let _ = stroke_tess.tessellate_path(
                    &lp,
                    &stroke_opts,
                    &mut BuffersBuilder::new(&mut buffers, |v: StrokeVertex| {
                        let p = v.position();
                        Vertex {
                            position: [p.x, p.y],
                            color: col,
                        }
                    }),
                );
            }
        }
    }

    (buffers.vertices, buffers.indices)
}

/// Crack-free 1-to-4 conforming triangle subdivision for radial & multi-stop linear gradients on GPU.
fn subdivide_gradient_range<F>(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    start_idx: usize,
    max_edge: f32,
    sample_color: F,
) where
    F: Fn([f32; 2]) -> [f32; 4],
{
    let max_edge_sq = max_edge * max_edge;
    for _pass in 0..5 {
        let tri_count = (indices.len().saturating_sub(start_idx)) / 3;
        if tri_count == 0 || tri_count > 6000 {
            break;
        }
        let mut any_long = false;
        for t in 0..tri_count {
            let base = start_idx + t * 3;
            let a = vertices[indices[base] as usize].position;
            let b = vertices[indices[base + 1] as usize].position;
            let c = vertices[indices[base + 2] as usize].position;
            let ab = (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
            let bc = (b[0] - c[0]).powi(2) + (b[1] - c[1]).powi(2);
            let ca = (c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2);
            if ab > max_edge_sq || bc > max_edge_sq || ca > max_edge_sq {
                any_long = true;
                break;
            }
        }
        if !any_long {
            break;
        }
        // Uniform 1-to-4 shared-edge midpoint subdivision preserves conforming mesh (zero T-junction cracks!)
        let mut edge_mid: HashMap<(u32, u32), u32> = HashMap::with_capacity(tri_count * 2);
        let mut get_mid = |i0: u32, i1: u32, verts: &mut Vec<Vertex>| -> u32 {
            let key = if i0 < i1 { (i0, i1) } else { (i1, i0) };
            if let Some(&m) = edge_mid.get(&key) {
                return m;
            }
            let p0 = verts[i0 as usize].position;
            let p1 = verts[i1 as usize].position;
            let mp = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
            let idx = verts.len() as u32;
            verts.push(Vertex {
                position: mp,
                color: sample_color(mp),
            });
            edge_mid.insert(key, idx);
            idx
        };
        let mut next_indices = Vec::with_capacity(tri_count * 12);
        for t in 0..tri_count {
            let base = start_idx + t * 3;
            let i0 = indices[base];
            let i1 = indices[base + 1];
            let i2 = indices[base + 2];
            let m01 = get_mid(i0, i1, vertices);
            let m12 = get_mid(i1, i2, vertices);
            let m20 = get_mid(i2, i0, vertices);
            next_indices.extend_from_slice(&[
                i0, m01, m20,
                m01, i1, m12,
                m20, m12, i2,
                m01, m12, m20,
            ]);
        }
        indices.truncate(start_idx);
        indices.extend_from_slice(&next_indices);
    }
}

fn mat4_mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0_f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            out[c][r] = a[0][r] * b[c][0]
                + a[1][r] * b[c][1]
                + a[2][r] * b[c][2]
                + a[3][r] * b[c][3];
        }
    }
    out
}

fn mat4_translate(tx: f32, ty: f32, tz: f32) -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [tx, ty, tz, 1.0],
    ]
}

fn mat4_scale(sx: f32, sy: f32, sz: f32) -> [[f32; 4]; 4] {
    [
        [sx, 0.0, 0.0, 0.0],
        [0.0, sy, 0.0, 0.0],
        [0.0, 0.0, sz, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn mat4_rot_x(deg: f32) -> [[f32; 4]; 4] {
    let (s, c) = deg.to_radians().sin_cos();
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, c, s, 0.0],
        [0.0, -s, c, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn mat4_rot_y(deg: f32) -> [[f32; 4]; 4] {
    let (s, c) = deg.to_radians().sin_cos();
    [
        [c, 0.0, -s, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [s, 0.0, c, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn mat4_rot_z(deg: f32) -> [[f32; 4]; 4] {
    let (s, c) = deg.to_radians().sin_cos();
    [
        [c, s, 0.0, 0.0],
        [-s, c, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Builds a true 4×4 2.5D Flash/AE perspective NDC matrix (Multiplane Z depth + Rx/Ry card rotation + Camera dolly/yaw/pitch).
fn build_25d_ndc_matrix(
    tf: vectorfilm_core::EvaluatedTransform,
    anchor: vectorfilm_core::Anchor,
    item_size: [f32; 2],
    is_tex: bool,
    cam: Option<vectorfilm_core::EvaluatedCamera>,
    canvas_w: f32,
    canvas_h: f32,
) -> [[f32; 4]; 4] {
    let half_w = item_size[0] * 0.5;
    let half_h = item_size[1] * 0.5;
    let anchor_offset = match anchor {
        vectorfilm_core::Anchor::TopLeft => [0.0, 0.0],
        vectorfilm_core::Anchor::Center => [-half_w, -half_h],
        vectorfilm_core::Anchor::BottomCenter => [-half_w, -item_size[1]],
    };

    // Model matrix: local -> pivot -> scale -> 3D Euler (Rz * Ry * Rx) -> world position (x, y, z)
    // Only treat `tf.z` as 3D depth when camera explicitly enables 2.5D perspective/dolly/orbit;
    // otherwise `tf.z` is a pure 2D draw-order index (parity with CPU & H5 `VectorFilmPlayer._apply25D`).
    let cam_has_3d = cam.is_some_and(|c| {
        c.perspective > 10.0 || c.z.abs() > 1e-4 || c.yaw.abs() > 1e-4 || c.pitch.abs() > 1e-4
    });
    let model_z = if cam_has_3d { tf.z } else { 0.0 };
    let mut model = mat4_translate(
        tf.position[0] + anchor_offset[0] + half_w,
        tf.position[1] + anchor_offset[1] + half_h,
        model_z,
    );
    model = mat4_mul(model, mat4_rot_z(tf.rotation));
    model = mat4_mul(model, mat4_rot_y(tf.rotation_y));
    model = mat4_mul(model, mat4_rot_x(tf.rotation_x));
    model = mat4_mul(model, mat4_scale(tf.scale[0], tf.scale[1], 1.0));
    model = mat4_mul(model, mat4_translate(-half_w, -half_h, 0.0));
    if is_tex {
        model = mat4_mul(model, mat4_scale(item_size[0], item_size[1], 1.0));
    }

    // View matrix: center canvas at origin, apply camera pan/dolly/yaw/pitch/zoom
    let cx = canvas_w * 0.5;
    let cy = canvas_h * 0.5;
    let (cam_x, cam_y, cam_z, cam_zoom, cam_yaw, cam_pitch, cam_roll, persp) = if let Some(c) = cam {
        (c.position[0], c.position[1], c.z, c.zoom, c.yaw, c.pitch, c.roll, c.perspective)
    } else {
        (0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0)
    };
    let mut view = mat4_scale(cam_zoom, cam_zoom, 1.0);
    view = mat4_mul(view, mat4_rot_z(-cam_roll));
    view = mat4_mul(view, mat4_rot_x(-cam_pitch));
    view = mat4_mul(view, mat4_rot_y(-cam_yaw));
    view = mat4_mul(view, mat4_translate(-cx - cam_x, -cy - cam_y, -cam_z));

    // Perspective projection to NDC (z=0 focal plane maps 1:1 to 2D pixels; hardware divides xy by w = 1 - vz/D!)
    let d = if persp > 10.0 { persp } else { 1000.0 };
    let proj = [
        [2.0 / canvas_w.max(1.0), 0.0, 0.0, 0.0],
        [0.0, -2.0 / canvas_h.max(1.0), 0.0, 0.0],
        [0.0, 0.0, 0.0, -1.0 / d],
        [0.0, 0.0, 0.0, 1.0],
    ];

    mat4_mul(proj, mat4_mul(view, model))
}

fn to_ndc_matrix(t: SkiaTransform, width: f32, height: f32) -> [[f32; 4]; 4] {
    let sx = 2.0 / width.max(1.0);
    let sy = -2.0 / height.max(1.0);
    [
        [t.sx * sx, t.ky * sy, 0.0, 0.0],
        [t.kx * sx, t.sy * sy, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [t.tx * sx - 1.0, t.ty * sy + 1.0, 0.0, 1.0],
    ]
}

fn tessellate_group(
    group: &usvg::Group,
    fill_tess: &mut FillTessellator,
    stroke_tess: &mut StrokeTessellator,
    buffers: &mut VertexBuffers<Vertex, u32>,
) {
    for node in group.children() {
        match node {
            usvg::Node::Group(sub) => tessellate_group(sub, fill_tess, stroke_tess, buffers),
            usvg::Node::Path(path) => {
                if !path.is_visible() {
                    continue;
                }
                let lyon_path = build_lyon_path(path.data());
                let abs_t = path.abs_transform();

                match path.paint_order() {
                    usvg::PaintOrder::FillAndStroke => {
                        tessellate_fill(path, &lyon_path, abs_t, fill_tess, buffers);
                        tessellate_stroke(path, &lyon_path, abs_t, stroke_tess, buffers);
                    }
                    usvg::PaintOrder::StrokeAndFill => {
                        tessellate_stroke(path, &lyon_path, abs_t, stroke_tess, buffers);
                        tessellate_fill(path, &lyon_path, abs_t, fill_tess, buffers);
                    }
                }
            }
            usvg::Node::Text(text) => {
                tessellate_group(text.flattened(), fill_tess, stroke_tess, buffers);
            }
            _ => {}
        }
    }
}

fn build_lyon_path(data: &resvg::tiny_skia::Path) -> LyonPath {
    let mut builder = LyonPath::builder();
    let mut started = false;
    for seg in data.segments() {
        match seg {
            resvg::tiny_skia::PathSegment::MoveTo(p) => {
                if started {
                    builder.end(false);
                }
                builder.begin(point(p.x, p.y));
                started = true;
            }
            resvg::tiny_skia::PathSegment::LineTo(p) => {
                builder.line_to(point(p.x, p.y));
            }
            resvg::tiny_skia::PathSegment::QuadTo(c, p) => {
                builder.quadratic_bezier_to(point(c.x, c.y), point(p.x, p.y));
            }
            resvg::tiny_skia::PathSegment::CubicTo(c1, c2, p) => {
                builder.cubic_bezier_to(point(c1.x, c1.y), point(c2.x, c2.y), point(p.x, p.y));
            }
            resvg::tiny_skia::PathSegment::Close => {
                if started {
                    builder.close();
                    started = false;
                }
            }
        }
    }
    if started {
        builder.end(false);
    }
    builder.build()
}

fn sample_stops(stops: &[usvg::Stop], t: f32, opacity: f32) -> [f32; 4] {
    if stops.is_empty() {
        return [0.5, 0.5, 0.5, opacity];
    }
    let t = t.clamp(0.0, 1.0);
    if t <= stops[0].offset().get() {
        let c = stops[0].color();
        return [
            c.red as f32 / 255.0,
            c.green as f32 / 255.0,
            c.blue as f32 / 255.0,
            stops[0].opacity().get() * opacity,
        ];
    }
    for pair in stops.windows(2) {
        let t0 = pair[0].offset().get();
        let t1 = pair[1].offset().get();
        if t <= t1 {
            let span = (t1 - t0).max(1e-5);
            let a = ((t - t0) / span).clamp(0.0, 1.0);
            let c0 = pair[0].color();
            let c1 = pair[1].color();
            let o0 = pair[0].opacity().get();
            let o1 = pair[1].opacity().get();
            return [
                (c0.red as f32 + (c1.red as f32 - c0.red as f32) * a) / 255.0,
                (c0.green as f32 + (c1.green as f32 - c0.green as f32) * a) / 255.0,
                (c0.blue as f32 + (c1.blue as f32 - c0.blue as f32) * a) / 255.0,
                (o0 + (o1 - o0) * a) * opacity,
            ];
        }
    }
    let last = stops.last().unwrap();
    let c = last.color();
    [
        c.red as f32 / 255.0,
        c.green as f32 / 255.0,
        c.blue as f32 / 255.0,
        last.opacity().get() * opacity,
    ]
}

fn paint_rgba_at(paint: &usvg::Paint, opacity: f32, x: f32, y: f32) -> [f32; 4] {
    match paint {
        usvg::Paint::Color(c) => [
            c.red as f32 / 255.0,
            c.green as f32 / 255.0,
            c.blue as f32 / 255.0,
            opacity,
        ],
        usvg::Paint::LinearGradient(lg) => {
            let inv = lg.transform().invert().unwrap_or_default();
            let gx = inv.sx * x + inv.kx * y + inv.tx;
            let gy = inv.ky * x + inv.sy * y + inv.ty;
            let dx = lg.x2() - lg.x1();
            let dy = lg.y2() - lg.y1();
            let len_sq = (dx * dx + dy * dy).max(1e-6);
            let t = ((gx - lg.x1()) * dx + (gy - lg.y1()) * dy) / len_sq;
            sample_stops(lg.stops(), t, opacity)
        }
        usvg::Paint::RadialGradient(rg) => {
            let inv = rg.transform().invert().unwrap_or_default();
            let gx = inv.sx * x + inv.kx * y + inv.tx;
            let gy = inv.ky * x + inv.sy * y + inv.ty;
            let r = rg.r().get().max(1e-6);
            let t = ((gx - rg.cx()).powi(2) + (gy - rg.cy()).powi(2)).sqrt() / r;
            sample_stops(rg.stops(), t, opacity)
        }
        _ => [0.5, 0.5, 0.5, opacity],
    }
}

fn tessellate_fill(
    path: &usvg::Path,
    lyon_path: &LyonPath,
    abs_t: usvg::Transform,
    fill_tess: &mut FillTessellator,
    buffers: &mut VertexBuffers<Vertex, u32>,
) {
    let Some(fill) = path.fill() else {
        return;
    };
    let paint = fill.paint();
    let opacity = fill.opacity().get();
    let fill_start_idx = buffers.indices.len();
    let _ = fill_tess.tessellate_path(
        lyon_path,
        &FillOptions::default(),
        &mut BuffersBuilder::new(buffers, |v: FillVertex| {
            let p = v.position();
            Vertex {
                position: [
                    abs_t.sx * p.x + abs_t.kx * p.y + abs_t.tx,
                    abs_t.ky * p.x + abs_t.sy * p.y + abs_t.ty,
                ],
                color: paint_rgba_at(paint, opacity, p.x, p.y),
            }
        }),
    );
    if matches!(paint, usvg::Paint::RadialGradient(_)) {
        if let Some(inv_abs) = abs_t.invert() {
            subdivide_gradient_range(
                &mut buffers.vertices,
                &mut buffers.indices,
                fill_start_idx,
                48.0,
                |pt| {
                    let lx = inv_abs.sx * pt[0] + inv_abs.kx * pt[1] + inv_abs.tx;
                    let ly = inv_abs.ky * pt[0] + inv_abs.sy * pt[1] + inv_abs.ty;
                    paint_rgba_at(paint, opacity, lx, ly)
                },
            );
        }
    }
}

fn tessellate_stroke(
    path: &usvg::Path,
    lyon_path: &LyonPath,
    abs_t: usvg::Transform,
    stroke_tess: &mut StrokeTessellator,
    buffers: &mut VertexBuffers<Vertex, u32>,
) {
    let Some(stroke) = path.stroke() else {
        return;
    };
    let paint = stroke.paint();
    let opacity = stroke.opacity().get();
    let options = StrokeOptions::default().with_line_width(stroke.width().get());
    let _ = stroke_tess.tessellate_path(
        lyon_path,
        &options,
        &mut BuffersBuilder::new(buffers, |v: StrokeVertex| {
            let p = v.position();
            Vertex {
                position: [
                    abs_t.sx * p.x + abs_t.kx * p.y + abs_t.tx,
                    abs_t.ky * p.x + abs_t.sy * p.y + abs_t.ty,
                ],
                color: paint_rgba_at(paint, opacity, p.x, p.y),
            }
        }),
    );
}
