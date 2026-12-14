use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use wgpu::util::DeviceExt;
use wgpu::*;

/// Number of `f32` values per Groot sprite vertex: `[x, y, u, v, r, g, b, a]`.
pub const FLOATS_PER_VERTEX: usize = 8;

/// Floats per 3D mesh vertex: `[x, y, z, nx, ny, nz, u, v]` (32 bytes).
pub const FLOATS_PER_VERTEX3D: usize = 8;

/// Floats per 3D instance: Mat4 (16 floats) + tint rgba (4 floats) = 20 floats.
pub const FLOATS_PER_INSTANCE3D: usize = 20;

/// 4x Multi-Sample Anti-Aliasing for crisp geometric edges on desktop; 1x on Android for compatibility.
#[cfg(target_os = "android")]
pub const SAMPLE_COUNT: u32 = 1;
#[cfg(not(target_os = "android"))]
pub const SAMPLE_COUNT: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ViewportUniform {
    size: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Camera3DUniform {
    view_proj: [f32; 16],
    camera_pos: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Light3DUniform {
    direction: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Material3DUniform {
    roughness: f32,
    metallic: f32,
    double_sided: f32,
    _pad: f32,
}

/// Dynamic-offset alignment guaranteed by wgpu for uniform buffers.
const MATERIAL_ALIGN: u64 = 256;

pub struct MeshData {
    pub vertex_buffer: Buffer,
    pub index_buffer: Buffer,
    pub index_count: u32,
    pub vertex_capacity: usize,
}

pub struct TextureData {
    pub texture: Texture,
    pub view: TextureView,
    pub bind_group: BindGroup,
    pub width: u32,
    pub height: u32,
}

pub struct InstanceBatch {
    pub mesh_id: u32,
    pub instance_count: u32,
    pub byte_offset: BufferAddress,
    pub texture_id: u32,
    pub material_offset: u32,
    pub double_sided: bool,
}

pub struct GpuRenderer {
    pub instance: Instance,
    surface: Option<Surface<'static>>,
    device: Option<Device>,
    queue: Option<Queue>,
    config: Option<SurfaceConfiguration>,

    // Anti-Aliasing (MSAA) & Depth
    msaa_texture: Option<Texture>,
    msaa_view: Option<TextureView>,
    depth_texture: Option<Texture>,
    depth_view: Option<TextureView>,

    // 2D Pipeline
    pipeline: Option<RenderPipeline>,
    vertex_buffer: Option<Buffer>,
    vertex_buffer_capacity: usize,
    pub vertex_count: u32,
    viewport_buffer: Option<Buffer>,
    bind_group: Option<BindGroup>,
    texture_bind_group_layout: Option<BindGroupLayout>,
    textures: HashMap<u32, TextureData>,
    next_texture_id: u32,
    active_texture_id: u32,

    // Text Pipeline
    text_renderer: Option<crate::text::TextRenderer>,
    text_pipeline: Option<RenderPipeline>,
    text_vertex_buffer: Option<Buffer>,
    text_vertex_capacity: usize,

    // 3D Pipeline
    pipeline_3d: Option<RenderPipeline>,
    pipeline_3d_twosided: Option<RenderPipeline>,
    camera_buffer_3d: Option<Buffer>,
    light_buffer_3d: Option<Buffer>,
    material_buffer_3d: Option<Buffer>,
    material_buffer_capacity: usize,
    bind_group_layout_3d: Option<BindGroupLayout>,
    bind_group_3d: Option<BindGroup>,
    material_staging_3d: Vec<Material3DUniform>,
    current_texture_id_3d: u32,
    current_roughness_3d: f32,
    current_metallic_3d: f32,
    current_double_sided_3d: bool,
    meshes: HashMap<u32, MeshData>,
    next_mesh_id: u32,

    // Dynamic 3D instance buffer (zero allocation per frame)
    instance_buffer_3d: Option<Buffer>,
    instance_buffer_capacity_3d: usize,
    instance_data_staging: Vec<f32>,
    pending_draws_3d: Vec<InstanceBatch>,

    // Statistics for telemetry
    pub stats_instances_3d: u32,
    pub stats_triangles_rendered: u32,
    pub stats_draw_calls: u16,

    pub adapter_name: String,
    pub frame_stats: GpuFrameStats,
    pub clear_color: [f64; 4],
    pub last_eye: [f32; 3],
    pub last_light_dir: [f32; 3],
    pub last_light_col: [f32; 4],
    pub last_light_intensity: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GpuFrameStats {
    pub upload_us: u32,
    pub encode_us: u32,
    pub present_wait_us: u32,
    pub buffer_reallocs: u16,
    pub mesh_uploads: u16,
    pub surface_reconfigs: u16,
}

impl GpuRenderer {
    pub fn new() -> Self {
        let instance = Instance::new(InstanceDescriptor {
            #[cfg(target_os = "android")]
            backends: Backends::all(),
            #[cfg(not(target_os = "android"))]
            backends: Backends::PRIMARY,
            ..Default::default()
        });
        Self {
            instance,
            surface: None,
            device: None,
            queue: None,
            config: None,
            msaa_texture: None,
            msaa_view: None,
            depth_texture: None,
            depth_view: None,
            pipeline: None,
            vertex_buffer: None,
            vertex_buffer_capacity: 0,
            vertex_count: 0,
            viewport_buffer: None,
            bind_group: None,
            texture_bind_group_layout: None,
            textures: HashMap::new(),
            next_texture_id: 1,
            active_texture_id: 0,
            text_renderer: None,
            text_pipeline: None,
            text_vertex_buffer: None,
            text_vertex_capacity: 0,
            pipeline_3d: None,
            pipeline_3d_twosided: None,
            camera_buffer_3d: None,
            light_buffer_3d: None,
            material_buffer_3d: None,
            material_buffer_capacity: 0,
            bind_group_layout_3d: None,
            bind_group_3d: None,
            material_staging_3d: Vec::new(),
            current_texture_id_3d: 0,
            current_roughness_3d: 0.5,
            current_metallic_3d: 0.0,
            current_double_sided_3d: false,
            meshes: HashMap::new(),
            next_mesh_id: 1,
            instance_buffer_3d: None,
            instance_buffer_capacity_3d: 0,
            instance_data_staging: Vec::with_capacity(2048),
            pending_draws_3d: Vec::new(),
            stats_instances_3d: 0,
            stats_triangles_rendered: 0,
            stats_draw_calls: 0,
            adapter_name: "uninitialized".into(),
            frame_stats: GpuFrameStats::default(),
            clear_color: [0.06, 0.06, 0.09, 1.0],
            last_eye: [0.0, 4.0, 10.0],
            last_light_dir: [0.3, -1.0, 0.5],
            last_light_col: [1.0, 1.0, 1.0, 1.0],
            last_light_intensity: 1.0,
        }
    }

    pub fn init_surface<W>(&mut self, window: Arc<W>, width: u32, height: u32, vsync: bool)
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        self.ensure_surface(window);
        self.init_device_and_pipelines(width, height, vsync);
    }

    pub fn ensure_surface<W>(&mut self, window: Arc<W>)
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        let surface = self
            .instance
            .create_surface(window)
            .expect("Failed to create wgpu surface");
        self.surface = Some(surface);
    }

    pub fn init_device_and_pipelines(&mut self, width: u32, height: u32, vsync: bool) {
        let surface = self
            .surface
            .as_ref()
            .expect("ensure_surface must be called before init_device_and_pipelines");

        let adapter = pollster::block_on(self.instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: Some(surface),
            force_fallback_adapter: false,
        }))
        .expect("No suitable GPU adapter found");

        self.adapter_name = adapter.get_info().name;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &DeviceDescriptor {
                label: Some("Groot GPU Device"),
                required_features: Features::empty(),
                required_limits: Limits::default(),
            },
            None,
        ))
        .expect("Failed to create GPU device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let width = width.max(1);
        let height = height.max(1);
        let present_mode = if vsync {
            PresentMode::Fifo
        } else {
            PresentMode::AutoNoVsync
        };

        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &config);

        self.device = Some(device);
        self.queue = Some(queue);
        self.config = Some(config);

        self.create_msaa_framebuffer(width, height);
        self.create_depth_texture(width, height);
        self.init_texture_pipeline();
        self.create_pipeline();
        self.create_pipeline_3d();
        self.update_viewport();
    }

    pub fn suspend(&mut self) {
        self.surface = None;
    }

    pub fn resume<W>(&mut self, window: Arc<W>, width: u32, height: u32)
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        if self.device.is_none() {
            self.init_surface(window, width, height, true);
            return;
        }
        self.ensure_surface(window);
        let width = width.max(1);
        let height = height.max(1);
        if let (Some(surface), Some(device), Some(config)) =
            (self.surface.as_ref(), self.device.as_ref(), self.config.as_mut())
        {
            let size_changed = config.width != width || config.height != height;
            config.width = width;
            config.height = height;
            surface.configure(device, config);
            if size_changed {
                self.create_msaa_framebuffer(width, height);
                self.create_depth_texture(width, height);
                self.update_viewport();
            }
        }
    }

    fn create_msaa_framebuffer(&mut self, width: u32, height: u32) {
        let (Some(device), Some(config)) = (self.device.as_ref(), self.config.as_ref()) else {
            return;
        };
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("Groot MSAA Framebuffer"),
            size: Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: SAMPLE_COUNT,
            dimension: TextureDimension::D2,
            format: config.format,
            usage: TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.msaa_view = Some(texture.create_view(&TextureViewDescriptor::default()));
        self.msaa_texture = Some(texture);
    }

    fn create_depth_texture(&mut self, width: u32, height: u32) {
        let Some(device) = self.device.as_ref() else {
            return;
        };
        let depth_desc = TextureDescriptor {
            label: Some("Groot Depth Texture"),
            size: Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: SAMPLE_COUNT,
            dimension: TextureDimension::D2,
            format: TextureFormat::Depth32Float,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let depth_texture = device.create_texture(&depth_desc);
        self.depth_view = Some(depth_texture.create_view(&TextureViewDescriptor::default()));
        self.depth_texture = Some(depth_texture);
    }

    fn create_pipeline(&mut self) {
        let device = self.device.as_ref().unwrap();
        let config = self.config.as_ref().unwrap();

        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Groot Sprite Shader"),
            source: ShaderSource::Wgsl(
                r#"
                struct Viewport { size: vec4<f32> };
                @group(0) @binding(0) var<uniform> viewport: Viewport;
                @group(1) @binding(0) var sprite_texture: texture_2d<f32>;
                @group(1) @binding(1) var sprite_sampler: sampler;

                struct VertexInput {
                    @location(0) position: vec2<f32>,
                    @location(1) uv: vec2<f32>,
                    @location(2) color: vec4<f32>,
                };
                struct VertexOutput {
                    @builtin(position) clip_position: vec4<f32>,
                    @location(0) uv: vec2<f32>,
                    @location(1) color: vec4<f32>,
                };

                @vertex
                fn vs_main(model: VertexInput) -> VertexOutput {
                    var out: VertexOutput;
                    let w = max(viewport.size.x, 1.0);
                    let h = max(viewport.size.y, 1.0);
                    let ndc = vec2<f32>(
                        (model.position.x / w) * 2.0 - 1.0,
                        1.0 - (model.position.y / h) * 2.0
                    );
                    out.clip_position = vec4<f32>(ndc, 0.0, 1.0);
                    out.uv = model.uv;
                    out.color = model.color;
                    return out;
                }

                @fragment
                fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
                    return textureSample(sprite_texture, sprite_sampler, in.uv) * in.color;
                }

                @fragment
                fn fs_text(in: VertexOutput) -> @location(0) vec4<f32> {
                    let cov = textureSample(sprite_texture, sprite_sampler, in.uv).r;
                    let alpha = pow(cov, 0.85) * in.color.a;
                    return vec4<f32>(in.color.rgb, alpha);
                }
            "#
                .into(),
            ),
        });

        let viewport_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Viewport Bind Group Layout"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Groot Pipeline Layout"),
            bind_group_layouts: &[&viewport_layout, self.texture_bind_group_layout.as_ref().unwrap()],
            push_constant_ranges: &[],
        });

        let stride = (FLOATS_PER_VERTEX * std::mem::size_of::<f32>()) as BufferAddress;
        let vertex_layout = VertexBufferLayout {
            array_stride: stride,
            step_mode: VertexStepMode::Vertex,
            attributes: &[
                VertexAttribute { offset: 0, shader_location: 0, format: VertexFormat::Float32x2 },
                VertexAttribute { offset: (2 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 1, format: VertexFormat::Float32x2 },
                VertexAttribute { offset: (4 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 2, format: VertexFormat::Float32x4 },
            ],
        };

        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Groot Sprite Pipeline"),
            layout: Some(&layout),
            vertex: VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[vertex_layout],
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(ColorTargetState {
                    format: config.format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: CompareFunction::Always,
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState {
                count: SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
        });

        let viewport_buffer = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Viewport Uniform"),
            contents: bytemuck::bytes_of(&ViewportUniform { size: [1.0, 1.0, 0.0, 0.0] }),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });

        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Viewport Bind Group"),
            layout: &viewport_layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: viewport_buffer.as_entire_binding(),
            }],
        });

        self.pipeline = Some(pipeline);
        self.viewport_buffer = Some(viewport_buffer);
        self.bind_group = Some(bind_group);

        let queue = self.queue.as_ref().unwrap();
        let text_renderer = crate::text::TextRenderer::new(device, queue);
        let text_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Groot Text Pipeline Layout"),
            bind_group_layouts: &[&viewport_layout, &text_renderer.bind_group_layout],
            push_constant_ranges: &[],
        });
        let text_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Groot Text Pipeline"),
            layout: Some(&text_layout),
            vertex: VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[VertexBufferLayout {
                    array_stride: stride,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &[
                        VertexAttribute { offset: 0, shader_location: 0, format: VertexFormat::Float32x2 },
                        VertexAttribute { offset: (2 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 1, format: VertexFormat::Float32x2 },
                        VertexAttribute { offset: (4 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 2, format: VertexFormat::Float32x4 },
                    ],
                }],
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: "fs_text",
                targets: &[Some(ColorTargetState {
                    format: config.format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: CompareFunction::Always,
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState {
                count: SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
        });
        self.text_renderer = Some(text_renderer);
        self.text_pipeline = Some(text_pipeline);
    }

    fn init_texture_pipeline(&mut self) {
        let Some(device) = self.device.as_ref() else { return; };
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Groot Texture Bind Group Layout"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("Groot Nearest Sampler"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,
            ..Default::default()
        });
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("Groot Default White Texture"),
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        if let Some(queue) = self.queue.as_ref() {
            queue.write_texture(
                ImageCopyTexture { texture: &texture, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
                &[255, 255, 255, 255],
                ImageDataLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
                Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            );
        }
        let view = texture.create_view(&TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Groot Default Texture Bind Group"),
            layout: &layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&view) },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&sampler) },
            ],
        });
        self.textures.insert(0, TextureData { texture, view, bind_group, width: 1, height: 1 });
        self.texture_bind_group_layout = Some(layout);
    }

    pub fn upload_texture_rgba(&mut self, width: u32, height: u32, data: &[u8]) -> u32 {
        if width == 0 || height == 0 || data.len() != width as usize * height as usize * 4 { return 0; }
        let (Some(device), Some(queue), Some(layout)) = (self.device.as_ref(), self.queue.as_ref(), self.texture_bind_group_layout.as_ref()) else { return 0; };
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("Groot User RGBA Texture"),
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            ImageCopyTexture { texture: &texture, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
            data,
            ImageDataLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&TextureViewDescriptor::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("Groot Texture Sampler"), address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge, mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest, ..Default::default()
        });
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Groot User Texture Bind Group"), layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&view) },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&sampler) },
            ],
        });
        let id = self.next_texture_id;
        self.next_texture_id = self.next_texture_id.wrapping_add(1).max(1);
        self.textures.insert(id, TextureData { texture, view, bind_group, width, height });
        id
    }

    pub fn bind_texture(&mut self, id: u32) {
        self.active_texture_id = if self.textures.contains_key(&id) { id } else { 0 };
    }

    fn create_pipeline_3d(&mut self) {
        let device = self.device.as_ref().unwrap();
        let config = self.config.as_ref().unwrap();

        let shader_3d = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Groot 3D Forward Shader"),
            source: ShaderSource::Wgsl(
                r#"
                struct CameraUniform {
                    view_proj: mat4x4<f32>,
                    camera_pos: vec4<f32>,
                };
                struct LightUniform {
                    direction: vec4<f32>,
                    color: vec4<f32>,
                };
                struct MaterialUniform {
                    roughness: f32,
                    metallic: f32,
                    double_sided: f32,
                    _pad: f32,
                };

                @group(0) @binding(0) var<uniform> camera: CameraUniform;
                @group(0) @binding(1) var<uniform> light: LightUniform;
                @group(0) @binding(2) var<uniform> material: MaterialUniform;
                @group(1) @binding(0) var albedo_tex: texture_2d<f32>;
                @group(1) @binding(1) var albedo_sampler: sampler;

                struct VertexInput {
                    @location(0) position: vec3<f32>,
                    @location(1) normal: vec3<f32>,
                    @location(2) uv: vec2<f32>,
                };

                struct InstanceInput {
                    @location(3) model_matrix_0: vec4<f32>,
                    @location(4) model_matrix_1: vec4<f32>,
                    @location(5) model_matrix_2: vec4<f32>,
                    @location(6) model_matrix_3: vec4<f32>,
                    @location(7) tint_color: vec4<f32>,
                };

                struct VertexOutput {
                    @builtin(position) clip_position: vec4<f32>,
                    @location(0) world_normal: vec3<f32>,
                    @location(1) uv: vec2<f32>,
                    @location(2) tint: vec4<f32>,
                    @location(3) world_pos: vec3<f32>,
                };

                @vertex
                fn vs_main(vertex: VertexInput, instance: InstanceInput) -> VertexOutput {
                    let model = mat4x4<f32>(
                        instance.model_matrix_0,
                        instance.model_matrix_1,
                        instance.model_matrix_2,
                        instance.model_matrix_3,
                    );
                    var out: VertexOutput;
                    let world_pos = model * vec4<f32>(vertex.position, 1.0);
                    out.clip_position = camera.view_proj * world_pos;
                    out.world_normal = normalize((model * vec4<f32>(vertex.normal, 0.0)).xyz);
                    out.uv = vertex.uv;
                    out.tint = instance.tint_color;
                    out.world_pos = world_pos.xyz;
                    return out;
                }

                @fragment
                fn fs_main(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
                    let texel = textureSample(albedo_tex, albedo_sampler, in.uv);
                    let base = texel * in.tint;

                    var n = normalize(in.world_normal);
                    if (!is_front && material.double_sided > 0.5) {
                        n = -n;
                    }

                    let l = normalize(-light.direction.xyz);
                    let v = normalize(camera.camera_pos.xyz - in.world_pos);
                    let h = normalize(l + v);

                    let ndotl = max(dot(n, l), 0.0);
                    let ndoth = max(dot(n, h), 0.0);

                    let shininess = mix(128.0, 4.0, clamp(material.roughness, 0.04, 1.0));
                    let spec_strength = mix(0.08, 0.85, clamp(material.metallic, 0.0, 1.0));
                    let spec = pow(ndoth, shininess) * spec_strength * step(0.0, ndotl);

                    // Hemisphere fill matching Macaron's studio lighting.
                    let hemi = mix(0.16, 0.30, n.y * 0.5 + 0.5);
                    let diffuse_color = base.rgb * (hemi + ndotl * 0.78 * light.color.rgb);
                    let spec_color = mix(vec3<f32>(1.0), base.rgb, material.metallic) * spec * light.color.rgb;

                    return vec4<f32>(diffuse_color + spec_color, base.a);
                }
            "#
                .into(),
            ),
        });

        let material_min = std::num::NonZeroU64::new(std::mem::size_of::<Material3DUniform>() as u64);
        let bind_group_layout_3d = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Groot 3D Bind Group Layout"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX | ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: material_min,
                    },
                    count: None,
                },
            ],
        });

        let layout_3d = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Groot 3D Pipeline Layout"),
            bind_group_layouts: &[
                &bind_group_layout_3d,
                self.texture_bind_group_layout.as_ref().unwrap(),
            ],
            push_constant_ranges: &[],
        });

        let vertex_layout_3d = VertexBufferLayout {
            array_stride: (FLOATS_PER_VERTEX3D * std::mem::size_of::<f32>()) as BufferAddress,
            step_mode: VertexStepMode::Vertex,
            attributes: &[
                VertexAttribute { offset: 0, shader_location: 0, format: VertexFormat::Float32x3 },
                VertexAttribute { offset: (3 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 1, format: VertexFormat::Float32x3 },
                VertexAttribute { offset: (6 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 2, format: VertexFormat::Float32x2 },
            ],
        };

        let instance_layout_3d = VertexBufferLayout {
            array_stride: (FLOATS_PER_INSTANCE3D * std::mem::size_of::<f32>()) as BufferAddress,
            step_mode: VertexStepMode::Instance,
            attributes: &[
                VertexAttribute { offset: 0, shader_location: 3, format: VertexFormat::Float32x4 },
                VertexAttribute { offset: (4 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 4, format: VertexFormat::Float32x4 },
                VertexAttribute { offset: (8 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 5, format: VertexFormat::Float32x4 },
                VertexAttribute { offset: (12 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 6, format: VertexFormat::Float32x4 },
                VertexAttribute { offset: (16 * std::mem::size_of::<f32>()) as BufferAddress, shader_location: 7, format: VertexFormat::Float32x4 },
            ],
        };

        let pipeline_3d = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Groot 3D Render Pipeline"),
            layout: Some(&layout_3d),
            vertex: VertexState {
                module: &shader_3d,
                entry_point: "vs_main",
                buffers: &[vertex_layout_3d.clone(), instance_layout_3d.clone()],
            },
            fragment: Some(FragmentState {
                module: &shader_3d,
                entry_point: "fs_main",
                targets: &[Some(ColorTargetState {
                    format: config.format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: Some(Face::Back),
                polygon_mode: PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: CompareFunction::Less,
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState {
                count: SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
        });
        let pipeline_3d_twosided = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Groot 3D Double-Sided Render Pipeline"),
            layout: Some(&layout_3d),
            vertex: VertexState {
                module: &shader_3d,
                entry_point: "vs_main",
                buffers: &[vertex_layout_3d, instance_layout_3d],
            },
            fragment: Some(FragmentState {
                module: &shader_3d,
                entry_point: "fs_main",
                targets: &[Some(ColorTargetState {
                    format: config.format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: CompareFunction::Less,
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState {
                count: SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
        });

        let default_cam = Camera3DUniform {
            view_proj: [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
            camera_pos: [0.0, 0.0, 0.0, 1.0],
        };
        let camera_buffer_3d = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Camera 3D Uniform"),
            contents: bytemuck::bytes_of(&default_cam),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });

        let default_light = Light3DUniform {
            direction: [-0.5, -1.0, -0.3, 0.0],
            color: [1.0, 1.0, 1.0, 1.0],
        };
        let light_buffer_3d = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Light 3D Uniform"),
            contents: bytemuck::bytes_of(&default_light),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });

        // One material slot per batch, addressed via a dynamic uniform offset.
        let material_buffer_3d = device.create_buffer(&BufferDescriptor {
            label: Some("Groot 3D Material Uniforms"),
            size: MATERIAL_ALIGN,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_3d = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Groot 3D Bind Group"),
            layout: &bind_group_layout_3d,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer_3d.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: light_buffer_3d.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Buffer(BufferBinding {
                        buffer: &material_buffer_3d,
                        offset: 0,
                        size: std::num::NonZeroU64::new(MATERIAL_ALIGN),
                    }),
                },
            ],
        });

        self.pipeline_3d = Some(pipeline_3d);
        self.pipeline_3d_twosided = Some(pipeline_3d_twosided);
        self.camera_buffer_3d = Some(camera_buffer_3d);
        self.light_buffer_3d = Some(light_buffer_3d);
        self.material_buffer_3d = Some(material_buffer_3d);
        self.material_buffer_capacity = 1;
        self.bind_group_layout_3d = Some(bind_group_layout_3d);
        self.bind_group_3d = Some(bind_group_3d);
    }

    fn update_viewport(&self) {
        let (Some(queue), Some(buffer), Some(config)) =
            (self.queue.as_ref(), self.viewport_buffer.as_ref(), self.config.as_ref())
        else {
            return;
        };
        let uniform = ViewportUniform {
            size: [config.width as f32, config.height as f32, 0.0, 0.0],
        };
        queue.write_buffer(buffer, 0, bytemuck::bytes_of(&uniform));
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let (Some(surface), Some(device), Some(config)) = (
            self.surface.as_ref(),
            self.device.as_ref(),
            self.config.as_mut(),
        ) else {
            return;
        };
        config.width = width;
        config.height = height;
        surface.configure(device, config);
        self.create_msaa_framebuffer(width, height);
        self.create_depth_texture(width, height);
        self.update_viewport();
    }

    // --- 2D Methods ---

    pub fn upload_vertices(&mut self, floats: &[f32]) {
        let (Some(device), Some(queue)) = (self.device.as_ref(), self.queue.as_ref()) else {
            return;
        };

        self.vertex_count = (floats.len() / FLOATS_PER_VERTEX) as u32;
        if floats.is_empty() {
            return;
        }

        let byte_len = floats.len() * std::mem::size_of::<f32>();
        if self.vertex_buffer.is_none() || byte_len > self.vertex_buffer_capacity {
            let new_cap = byte_len.max(1024).next_power_of_two();
            let buffer = device.create_buffer(&BufferDescriptor {
                label: Some("Groot Dynamic Vertex Buffer"),
                size: new_cap as u64,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vertex_buffer = Some(buffer);
            self.vertex_buffer_capacity = new_cap;
            self.frame_stats.buffer_reallocs += 1;
        }

        if let Some(buf) = self.vertex_buffer.as_ref() {
            queue.write_buffer(buf, 0, bytemuck::cast_slice(floats));
        }
    }

    // --- 3D Mesh & Instance Management ---

    pub fn upload_mesh(&mut self, vertices: &[f32], indices: &[u32]) -> u32 {
        let Some(device) = self.device.as_ref() else {
            return 0;
        };

        let vertex_buffer = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Groot 3D Mesh Vertex Buffer"),
            contents: bytemuck::cast_slice(vertices),
            usage: BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Groot 3D Mesh Index Buffer"),
            contents: bytemuck::cast_slice(indices),
            usage: BufferUsages::INDEX,
        });

        let id = self.next_mesh_id;
        self.next_mesh_id += 1;

        self.meshes.insert(
            id,
            MeshData {
                vertex_buffer,
                index_buffer,
                index_count: indices.len() as u32,
                vertex_capacity: vertices.len() * std::mem::size_of::<f32>(),
            },
        );

        self.frame_stats.mesh_uploads += 1;
        id
    }

    /// Upload a mesh whose vertex buffer can be rewritten later (CPU skinning).
    pub fn upload_mesh_dynamic(&mut self, vertices: &[f32], indices: &[u32]) -> u32 {
        let Some(device) = self.device.as_ref() else {
            return 0;
        };
        let byte_len = vertices.len() * std::mem::size_of::<f32>();
        let cap = byte_len.max(64).next_power_of_two();
        let vertex_buffer = device.create_buffer(&BufferDescriptor {
            label: Some("Groot 3D Dynamic Mesh Vertex Buffer"),
            size: cap as u64,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if let (Some(queue), Some(buf)) = (self.queue.as_ref(), Some(&vertex_buffer)) {
            if !vertices.is_empty() {
                queue.write_buffer(buf, 0, bytemuck::cast_slice(vertices));
            }
        }
        let index_buffer = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Groot 3D Dynamic Mesh Index Buffer"),
            contents: bytemuck::cast_slice(indices),
            usage: BufferUsages::INDEX,
        });
        let id = self.next_mesh_id;
        self.next_mesh_id += 1;
        self.meshes.insert(
            id,
            MeshData {
                vertex_buffer,
                index_buffer,
                index_count: indices.len() as u32,
                vertex_capacity: cap,
            },
        );
        self.frame_stats.mesh_uploads += 1;
        id
    }

    /// Rewrite a dynamic mesh's vertices. Grows the buffer when needed.
    pub fn update_mesh_vertices(&mut self, id: u32, vertices: &[f32]) {
        let byte_len = vertices.len() * std::mem::size_of::<f32>();
        let (Some(device), Some(queue)) = (self.device.as_ref(), self.queue.as_ref()) else {
            return;
        };
        let Some(mesh) = self.meshes.get_mut(&id) else {
            return;
        };
        if byte_len > mesh.vertex_capacity {
            let cap = byte_len.max(64).next_power_of_two();
            mesh.vertex_buffer = device.create_buffer(&BufferDescriptor {
                label: Some("Groot 3D Dynamic Mesh Vertex Buffer"),
                size: cap as u64,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            mesh.vertex_capacity = cap;
        }
        queue.write_buffer(&mesh.vertex_buffer, 0, bytemuck::cast_slice(vertices));
    }

    pub fn destroy_mesh(&mut self, id: u32) {
        self.meshes.remove(&id);
    }

    /// Set the material state applied to subsequent `draw_instances_3d` calls.
    pub fn set_material_3d(&mut self, texture_id: u32, roughness: f32, metallic: f32, double_sided: bool) {
        self.current_texture_id_3d = if self.textures.contains_key(&texture_id) { texture_id } else { 0 };
        self.current_roughness_3d = roughness.clamp(0.0, 1.0);
        self.current_metallic_3d = metallic.clamp(0.0, 1.0);
        self.current_double_sided_3d = double_sided;
    }

    pub fn set_camera_3d(&mut self, view_proj: &[f32], eye_pos: &[f32]) {
        let (Some(queue), Some(buf)) = (self.queue.as_ref(), self.camera_buffer_3d.as_ref()) else {
            return;
        };
        let mut uniform = Camera3DUniform {
            view_proj: [0.0; 16],
            camera_pos: [0.0; 4],
        };
        let vp_len = view_proj.len().min(16);
        uniform.view_proj[..vp_len].copy_from_slice(&view_proj[..vp_len]);
        let eye_len = eye_pos.len().min(3);
        uniform.camera_pos[..eye_len].copy_from_slice(&eye_pos[..eye_len]);
        self.last_eye[..eye_len].copy_from_slice(&eye_pos[..eye_len]);
        uniform.camera_pos[3] = 1.0;
        queue.write_buffer(buf, 0, bytemuck::bytes_of(&uniform));
    }

    pub fn set_light_3d(&mut self, dir: &[f32], color: &[f32], intensity: f32) {
        let (Some(queue), Some(buf)) = (self.queue.as_ref(), self.light_buffer_3d.as_ref()) else {
            return;
        };
        let mut uniform = Light3DUniform {
            direction: [0.0, -1.0, 0.0, 0.0],
            color: [1.0, 1.0, 1.0, 1.0],
        };
        let dir_len = dir.len().min(3);
        uniform.direction[..dir_len].copy_from_slice(&dir[..dir_len]);
        self.last_light_dir[..dir_len].copy_from_slice(&dir[..dir_len]);
        let col_len = color.len().min(3);
        for i in 0..col_len {
            uniform.color[i] = color[i] * intensity;
            self.last_light_col[i] = color[i];
        }
        self.last_light_col[3] = if color.len() > 3 { color[3] } else { 1.0 };
        self.last_light_intensity = intensity;
        queue.write_buffer(buf, 0, bytemuck::bytes_of(&uniform));
    }

    pub fn export_live_world_json(&self, project_name: &str) -> String {
        let mut entities = Vec::new();
        let mut idx = 0usize;
        for batch in &self.pending_draws_3d {
            let start = (batch.byte_offset as usize) / std::mem::size_of::<f32>();
            for i in 0..batch.instance_count as usize {
                let base = start + i * FLOATS_PER_INSTANCE3D;
                if base + 20 > self.instance_data_staging.len() {
                    break;
                }
                let m = &self.instance_data_staging[base..base + 16];
                let c = &self.instance_data_staging[base + 16..base + 20];
                let sx = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
                let sy = (m[4] * m[4] + m[5] * m[5] + m[6] * m[6]).sqrt();
                let sz = (m[8] * m[8] + m[9] * m[9] + m[10] * m[10]).sqrt();
                entities.push(format!(
                    "{{\"name\":\"inst_{idx}_m{}\",\"kind\":\"cube\",\"pos\":[{},{},{}],\"rot_deg\":[0,0,0],\"scale\":[{},{},{}],\"tint\":[{},{},{},{}],\"roughness\":{},\"metallic\":{},\"visible\":true}}",
                    batch.mesh_id, m[12], m[13], m[14], sx, sy, sz, c[0], c[1], c[2], c[3],
                    self.current_roughness_3d, self.current_metallic_3d
                ));
                idx += 1;
            }
        }
        format!(
            "{{\"name\":{:?},\"clear_color\":[{},{},{},1.0],\"camera\":{{\"pos\":[{},{},{}],\"target\":[0,0,0],\"fov_deg\":45}},\"light\":{{\"dir\":[{},{},{}],\"color\":[{},{},{},{}],\"intensity\":{}}},\"entities\":[{}]}}",
            project_name,
            self.clear_color[0], self.clear_color[1], self.clear_color[2],
            self.last_eye[0], self.last_eye[1], self.last_eye[2],
            self.last_light_dir[0], self.last_light_dir[1], self.last_light_dir[2],
            self.last_light_col[0], self.last_light_col[1], self.last_light_col[2], self.last_light_col[3],
            self.last_light_intensity,
            entities.join(",")
        )
    }

    pub fn draw_instances_3d(&mut self, mesh_id: u32, instance_data: &[f32]) {
        if instance_data.is_empty() || !self.meshes.contains_key(&mesh_id) {
            return;
        }

        let (instance_count, start_offset) = if instance_data.len() % 20 == 0 {
            let count = (instance_data.len() / 20) as u32;
            let offset = (self.instance_data_staging.len() * std::mem::size_of::<f32>()) as BufferAddress;
            self.instance_data_staging.extend_from_slice(instance_data);
            (count, offset)
        } else if instance_data.len() % 16 == 0 {
            let count = (instance_data.len() / 16) as u32;
            let offset = (self.instance_data_staging.len() * std::mem::size_of::<f32>()) as BufferAddress;
            for i in 0..count as usize {
                self.instance_data_staging.extend_from_slice(&instance_data[i * 16..(i + 1) * 16]);
                self.instance_data_staging.extend_from_slice(&[1.0, 1.0, 1.0, 1.0]);
            }
            (count, offset)
        } else {
            return;
        };

        // Coalesce with the previous batch when mesh + material state match and
        // the instance staging range is contiguous.
        let can_merge = self.pending_draws_3d.last().is_some_and(|prev| {
            let prev_mat_idx = (prev.material_offset / MATERIAL_ALIGN as u32) as usize;
            let prev_mat = &self.material_staging_3d[prev_mat_idx];
            prev.mesh_id == mesh_id
                && prev.texture_id == self.current_texture_id_3d
                && prev.double_sided == self.current_double_sided_3d
                && (prev_mat.roughness - self.current_roughness_3d).abs() < 1e-6
                && (prev_mat.metallic - self.current_metallic_3d).abs() < 1e-6
                && prev.byte_offset
                    + (prev.instance_count as u64 * FLOATS_PER_INSTANCE3D as u64 * 4)
                    == start_offset
        });

        if can_merge {
            if let Some(last) = self.pending_draws_3d.last_mut() {
                last.instance_count += instance_count;
                return;
            }
        }

        let material_index = self.material_staging_3d.len() as u32;
        self.material_staging_3d.push(Material3DUniform {
            roughness: self.current_roughness_3d,
            metallic: self.current_metallic_3d,
            double_sided: if self.current_double_sided_3d { 1.0 } else { 0.0 },
            _pad: 0.0,
        });

        self.pending_draws_3d.push(InstanceBatch {
            mesh_id,
            instance_count,
            byte_offset: start_offset,
            texture_id: self.current_texture_id_3d,
            material_offset: material_index * MATERIAL_ALIGN as u32,
            double_sided: self.current_double_sided_3d,
        });
    }

    pub fn queue_text(&mut self, x: f32, y: f32, size_px: f32, text: &str, color: [f32; 4]) {
        if let (Some(tr), Some(queue)) = (self.text_renderer.as_mut(), self.queue.as_ref()) {
            tr.queue_text(queue, x, y, size_px, text, color);
        }
    }

    pub fn measure_text(&self, size_px: f32, text: &str) -> f32 {
        self.text_renderer
            .as_ref()
            .map(|tr| tr.measure_text(size_px, text))
            .unwrap_or(0.0)
    }

    /// Drop all queued work for a frame that will not be presented. Without
    /// this, a failed `get_current_texture()` leaks batches into the next frame.
    fn discard_pending_frame(&mut self) {
        if let Some(tr) = self.text_renderer.as_mut() {
            tr.clear();
        }
        self.pending_draws_3d.clear();
        self.instance_data_staging.clear();
        self.material_staging_3d.clear();
    }

    pub fn draw_batch_all(
        &mut self,
        vertex_count_2d: u32,
        r: f64,
        g: f64,
        b: f64,
        a: f64,
    ) {
        if self.surface.is_none() || self.device.is_none() || self.queue.is_none() {
            return;
        }

        // Reset per-frame counters (preserve reallocs/mesh_uploads accumulated before draw_batch_all)
        self.frame_stats.upload_us = 0;
        self.frame_stats.encode_us = 0;
        self.frame_stats.present_wait_us = 0;

        let t_pres_start = Instant::now();
        let mut needs_framebuffer_rebuild = None;
        let output = {
            let Some(surface) = self.surface.as_ref() else {
                return;
            };
            match surface.get_current_texture() {
                Ok(tex) => Some(tex),
                Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                    self.frame_stats.surface_reconfigs += 1;
                    if let (Some(device), Some(config)) =
                        (self.device.as_ref(), self.config.as_ref())
                    {
                        surface.configure(device, config);
                        needs_framebuffer_rebuild = Some((config.width, config.height));
                    }
                    None
                }
                Err(wgpu::SurfaceError::Timeout) => None,
                Err(_) => None,
            }
        };
        if let Some((width, height)) = needs_framebuffer_rebuild {
            self.create_msaa_framebuffer(width, height);
            self.create_depth_texture(width, height);
        }
        let Some(output) = output else {
            self.discard_pending_frame();
            return;
        };
        let view = output.texture.create_view(&TextureViewDescriptor::default());

        let (Some(device), Some(queue), Some(msaa_view)) = (
            self.device.as_ref(),
            self.queue.as_ref(),
            self.msaa_view.as_ref(),
        ) else {
            return;
        };

        // Zero-allocation batch instance buffer sync
        let t_up_start = Instant::now();
        if !self.instance_data_staging.is_empty() {
            let byte_len = self.instance_data_staging.len() * std::mem::size_of::<f32>();
            if self.instance_buffer_3d.is_none() || byte_len > self.instance_buffer_capacity_3d {
                let new_cap = byte_len.max(4096).next_power_of_two();
                let buffer = device.create_buffer(&BufferDescriptor {
                    label: Some("Groot Dynamic 3D Instance Buffer"),
                    size: new_cap as u64,
                    usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.instance_buffer_3d = Some(buffer);
                self.instance_buffer_capacity_3d = new_cap;
                self.frame_stats.buffer_reallocs += 1;
            }
            if let Some(buf) = self.instance_buffer_3d.as_ref() {
                queue.write_buffer(buf, 0, bytemuck::cast_slice(&self.instance_data_staging));
            }
        }

        // Upload per-batch material uniforms (dynamic-offset slots).
        if !self.material_staging_3d.is_empty() {
            let needed_slots = self.material_staging_3d.len();
            let bytes_needed = needed_slots * MATERIAL_ALIGN as usize;
            let have_bytes = self.material_buffer_capacity * MATERIAL_ALIGN as usize;
            if self.material_buffer_3d.is_none() || bytes_needed > have_bytes {
                let slots = needed_slots.next_power_of_two().max(1);
                let buf = device.create_buffer(&BufferDescriptor {
                    label: Some("Groot 3D Material Uniforms"),
                    size: (slots as u64) * MATERIAL_ALIGN,
                    usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.material_buffer_3d = Some(buf);
                self.material_buffer_capacity = slots;
                self.frame_stats.buffer_reallocs += 1;
                if let (Some(layout), Some(cam), Some(light), Some(mat)) = (
                    self.bind_group_layout_3d.as_ref(),
                    self.camera_buffer_3d.as_ref(),
                    self.light_buffer_3d.as_ref(),
                    self.material_buffer_3d.as_ref(),
                ) {
                    self.bind_group_3d = Some(device.create_bind_group(&BindGroupDescriptor {
                        label: Some("Groot 3D Bind Group"),
                        layout,
                        entries: &[
                            BindGroupEntry { binding: 0, resource: cam.as_entire_binding() },
                            BindGroupEntry { binding: 1, resource: light.as_entire_binding() },
                            BindGroupEntry { binding: 2, resource: BindingResource::Buffer(BufferBinding {
                                buffer: mat,
                                offset: 0,
                                size: std::num::NonZeroU64::new(MATERIAL_ALIGN),
                            }) },
                        ],
                    }));
                }
            }
            if let Some(buf) = self.material_buffer_3d.as_ref() {
                let align = MATERIAL_ALIGN as usize;
                let mut packed = vec![0u8; bytes_needed];
                for (i, mat) in self.material_staging_3d.iter().enumerate() {
                    let start = i * align;
                    packed[start..start + std::mem::size_of::<Material3DUniform>()]
                        .copy_from_slice(bytemuck::bytes_of(mat));
                }
                queue.write_buffer(buf, 0, &packed);
            }
        }
        self.frame_stats.upload_us = t_up_start.elapsed().as_micros() as u32;

        let text_vertex_count = self
            .text_renderer
            .as_ref()
            .map(|tr| tr.vertex_count())
            .unwrap_or(0);
        if text_vertex_count > 0 {
            if let Some(tr) = self.text_renderer.as_ref() {
                let bytes_needed = tr.vertices.len() * std::mem::size_of::<f32>();
                if bytes_needed > self.text_vertex_capacity {
                    let new_cap = (bytes_needed * 2).max(4096);
                    self.text_vertex_buffer = Some(device.create_buffer(&BufferDescriptor {
                        label: Some("Groot Text Vertex Buffer"),
                        size: new_cap as BufferAddress,
                        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                    self.text_vertex_capacity = new_cap;
                }
                if let Some(tvb) = self.text_vertex_buffer.as_ref() {
                    queue.write_buffer(tvb, 0, bytemuck::cast_slice(&tr.vertices));
                }
            }
        }

        let t_enc_start = Instant::now();
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
            label: Some("Groot Frame Encoder"),
        });

        let mut instances_rendered = 0u32;
        let mut triangles_rendered = vertex_count_2d / 3;
        let mut draw_calls = 0u16;

        {
            let depth_attachment = self.depth_view.as_ref().map(|dview| {
                RenderPassDepthStencilAttachment {
                    view: dview,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.0),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }
            });

            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Groot Combined MSAA Render Pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: msaa_view,
                    resolve_target: Some(&view),
                    ops: Operations {
                        load: LoadOp::Clear(Color { r, g, b, a }),
                        store: StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: depth_attachment,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            // 1. Render 3D instances first with 4x MSAA & depth testing
            if !self.pending_draws_3d.is_empty() {
                if let (Some(pipeline_3d), Some(pipeline_3d_twosided), Some(bind_group_3d), Some(instance_buf)) = (
                    self.pipeline_3d.as_ref(),
                    self.pipeline_3d_twosided.as_ref(),
                    self.bind_group_3d.as_ref(),
                    self.instance_buffer_3d.as_ref(),
                ) {
                    let mut bound_twosided: Option<bool> = None;
                    let mut bound_texture: Option<u32> = None;
                    let mut bound_mesh: Option<u32> = None;

                    for batch in &self.pending_draws_3d {
                        let Some(mesh) = self.meshes.get(&batch.mesh_id) else {
                            continue;
                        };
                        if bound_twosided != Some(batch.double_sided) {
                            let pipeline = if batch.double_sided {
                                pipeline_3d_twosided
                            } else {
                                pipeline_3d
                            };
                            pass.set_pipeline(pipeline);
                            bound_twosided = Some(batch.double_sided);
                        }
                        // Dynamic material offset changes every batch, so this
                        // bind remains unconditional.
                        pass.set_bind_group(0, bind_group_3d, &[batch.material_offset]);
                        if bound_texture != Some(batch.texture_id) {
                            if let Some(texture) = self.textures.get(&batch.texture_id) {
                                pass.set_bind_group(1, &texture.bind_group, &[]);
                            }
                            bound_texture = Some(batch.texture_id);
                        }
                        if bound_mesh != Some(batch.mesh_id) {
                            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                            pass.set_index_buffer(mesh.index_buffer.slice(..), IndexFormat::Uint32);
                            bound_mesh = Some(batch.mesh_id);
                        }
                        pass.set_vertex_buffer(1, instance_buf.slice(batch.byte_offset..));
                        pass.draw_indexed(0..mesh.index_count, 0, 0..batch.instance_count);
                        instances_rendered += batch.instance_count;
                        triangles_rendered += batch.instance_count * (mesh.index_count / 3);
                        draw_calls += 1;
                    }
                }
            }

            // 2. Render 2D sprites on top with 4x MSAA
            if vertex_count_2d > 0 {
                if let (Some(pipeline), Some(bind_group), Some(vb)) = (
                    self.pipeline.as_ref(),
                    self.bind_group.as_ref(),
                    self.vertex_buffer.as_ref(),
                ) {
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, bind_group, &[]);
                    if let Some(texture) = self.textures.get(&self.active_texture_id) {
                        pass.set_bind_group(1, &texture.bind_group, &[]);
                    }
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.draw(0..vertex_count_2d, 0..1);
                    draw_calls += 1;
                }
            }

            // 3. Render queued text on top
            if text_vertex_count > 0 {
                if let (Some(tp), Some(bg), Some(tr), Some(tvb)) = (
                    self.text_pipeline.as_ref(),
                    self.bind_group.as_ref(),
                    self.text_renderer.as_ref(),
                    self.text_vertex_buffer.as_ref(),
                ) {
                    pass.set_pipeline(tp);
                    pass.set_bind_group(0, bg, &[]);
                    pass.set_bind_group(1, &tr.bind_group, &[]);
                    pass.set_vertex_buffer(0, tvb.slice(..));
                    pass.draw(0..text_vertex_count, 0..1);
                    triangles_rendered += text_vertex_count / 3;
                    draw_calls += 1;
                }
            }
        }

        queue.submit(std::iter::once(encoder.finish()));
        self.frame_stats.encode_us = t_enc_start.elapsed().as_micros() as u32;

        if let Some(tr) = self.text_renderer.as_mut() {
            tr.clear();
        }

        self.pending_draws_3d.clear();
        self.instance_data_staging.clear();
        self.material_staging_3d.clear();

        let t_pres_wait = Instant::now();
        output.present();
        self.frame_stats.present_wait_us = (t_pres_start.elapsed().as_micros() as u32)
            .saturating_sub(self.frame_stats.upload_us + self.frame_stats.encode_us)
            .max(t_pres_wait.elapsed().as_micros() as u32);

        self.stats_instances_3d = instances_rendered;
        self.stats_triangles_rendered = triangles_rendered;
        self.stats_draw_calls = draw_calls;
    }

    pub fn draw_frame(&mut self, r: f64, g: f64, b: f64) {
        self.clear_color = [r, g, b, 1.0];
        let count = self.vertex_count;
        self.draw_batch_all(count, r, g, b, 1.0);
    }

    pub fn redraw(&mut self) {
        let c = self.clear_color;
        let count = self.vertex_count;
        self.draw_batch_all(count, c[0], c[1], c[2], c[3]);
    }
}
