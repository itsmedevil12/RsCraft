//! The wgpu implementation of [`RenderBackend`](crate::backend::RenderBackend).
//!
//! This is the only module in the crate that knows wgpu exists. It owns the
//! surface, the depth buffer and the vertex/index buffers, and does nothing
//! clever: clear, draw every triangle, present.

use crate::backend::{BackendError, FrameView, RenderBackend};
use crate::mesh::{Mesh, Vertex};
use crate::palette;
use crate::ui::{Overlay, UiVertex};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADER: &str = include_str!("terrain.wgsl");
const UI_SHADER: &str = include_str!("ui.wgsl");
/// Vertices the UI buffer starts with (about two frames of controls).
const UI_INITIAL_VERTICES: usize = 4096;

/// Fixed uniform for one frame.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    /// `x` is the daylight scale (1 noon, 0 night); the rest pads to 16 bytes.
    params: [f32; 4],
}

pub struct WgpuBackend {
    instance: wgpu::Instance,
    /// Kept so the surface can be recreated after Android destroys the window.
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    adapter: String,
    depth: Option<wgpu::TextureView>,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    index_count: u32,
    /// Layout and sampler for the terrain atlas; kept so the atlas can be
    /// replaced when the client jar finishes loading.
    atlas_layout: wgpu::BindGroupLayout,
    atlas_sampler: wgpu::Sampler,
    atlas_texture: Option<wgpu::Texture>,
    atlas_bind_group: wgpu::BindGroup,
    ui_pipeline: wgpu::RenderPipeline,
    ui_vertices: wgpu::Buffer,
    /// Vertices the current `ui_vertices` buffer can hold.
    ui_capacity: usize,
    ui_count: u32,
    /// Frames rendered, for one-shot startup logs.
    frames: u64,
    /// Whether the first mesh upload has been logged.
    mesh_logged: bool,
}

impl WgpuBackend {
    /// Creates a backend drawing into `window`.
    ///
    /// `display` must be the event loop's owned display handle. Android needs
    /// it: the GLES backend resolves `eglGetDisplay` from it, and without one
    /// no adapter is found at all. It has to come from the event loop rather
    /// than the window because the instance outlives any one surface.
    pub fn new(
        window: Arc<Window>,
        display: winit::event_loop::OwnedDisplayHandle,
    ) -> Result<Self, BackendError> {
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));

        let mut descriptor =
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(display));
        if cfg!(target_os = "android") {
            // Android has exactly these two; asking for them explicitly makes
            // the log say which one answered.
            descriptor.backends = wgpu::Backends::VULKAN | wgpu::Backends::GL;
        }
        log::info!("wgpu instance: backends {:?}", descriptor.backends);
        let instance = wgpu::Instance::new(descriptor);
        // `Arc<Window>` keeps the surface valid for `'static`, which is what
        // `create_surface` needs on every backend.
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| BackendError(format!("create surface: {e}")))?;
        log::info!("stage: surface created {width}x{height}");

        // Some Android drivers refuse a high-performance request while still
        // offering an adapter, so a plain one is tried before giving up.
        let mut adapter = None;
        let mut last = String::new();
        for power_preference in [
            wgpu::PowerPreference::HighPerformance,
            wgpu::PowerPreference::None,
        ] {
            match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference,
                compatible_surface: Some(&surface),
                ..Default::default()
            })) {
                Ok(found) => {
                    adapter = Some(found);
                    break;
                }
                Err(e) => {
                    log::warn!("request_adapter({power_preference:?}): {e}");
                    last = e.to_string();
                }
            }
        }
        let adapter = adapter.ok_or_else(|| BackendError(format!("no usable adapter: {last}")))?;

        let info = adapter.get_info();
        let adapter_name = format!("{} [{:?}] driver {}", info.name, info.backend, info.driver);
        log::info!("adapter: {adapter_name}");

        // `Limits::default()` is the full WebGPU set, which several mobile
        // GLES and Vulkan drivers cannot meet, so device creation fails with
        // "limit exceeded". The adapter's own limits always fit the adapter.
        let limits = adapter.limits();
        log::info!(
            "adapter limits: 2d={} array={} bind_groups={} sampled_textures={} buffer={}",
            limits.max_texture_dimension_2d,
            limits.max_texture_array_layers,
            limits.max_bind_groups,
            limits.max_sampled_textures_per_shader_stage,
            limits.max_buffer_size,
        );
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("rscraft device"),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|e| BackendError(format!("no device: {e}")))?;
        // Any validation error that escapes a scope would otherwise panic inside
        // wgpu (its default handler is fatal) and abort the app on Android.
        device.on_uncaptured_error(Arc::new(|error: wgpu::Error| {
            log::error!("wgpu uncaptured error: {error}");
        }));
        log::info!("stage: device ready");

        let caps = surface.get_capabilities(&adapter);
        if caps.formats.is_empty() {
            return Err(BackendError("the surface advertises no format".into()));
        }
        {
            let mut formats = String::new();
            for f in &caps.formats {
                formats.push_str(&format!("{f:?} "));
            }
            log::info!("surface formats: {formats}");
        }

        // One Android driver can refuse a given format/present-mode pair with
        // EGL_BAD_ALLOC; another may accept it. Try the non-sRGB formats first
        // (the palette bytes then land on screen unchanged), then the rest, and
        // treat a failed configure as a normal fallback instead of a fatal
        // wgpu validation error.
        let mut formats: Vec<wgpu::TextureFormat> = Vec::with_capacity(caps.formats.len());
        formats.extend(caps.formats.iter().copied().filter(|f| !f.is_srgb()));
        formats.extend(caps.formats.iter().copied().filter(|f| f.is_srgb()));
        let present_modes = [wgpu::PresentMode::AutoVsync, wgpu::PresentMode::Fifo];
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Opaque);

        let mut config = None;
        let mut last_error = String::from("no combination was tried");
        'formats: for format in formats {
            for present_mode in present_modes {
                let candidate = wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format,
                    color_space: Default::default(),
                    width,
                    height,
                    present_mode,
                    alpha_mode,
                    view_formats: vec![],
                    desired_maximum_frame_latency: 2,
                };
                log::info!("stage: configuring surface {format:?} {present_mode:?}");
                let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
                surface.configure(&device, &candidate);
                match pollster::block_on(scope.pop()) {
                    None => {
                        log::info!(
                            "surface configured {format:?} {present_mode:?} (srgb target: {})",
                            format.is_srgb()
                        );
                        config = Some(candidate);
                        break 'formats;
                    }
                    Some(e) => {
                        last_error = format!("{format:?}/{present_mode:?}: {e}");
                        log::warn!("surface configure failed: {last_error}");
                    }
                }
            }
        }
        let config = config.ok_or_else(|| {
            BackendError(format!(
                "cannot configure the surface ({last_error}); formats {:?}",
                caps.formats
            ))
        })?;
        let format = config.format;

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rscraft globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rscraft globals layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // The fragment shader reads `globals.params.x` (daylight), so
                // this binding must be visible to both stages; VERTEX alone
                // makes pipeline creation fail validation on every backend.
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rscraft globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });

        // The terrain atlas. Nearest sampling and clamp-to-edge are what keep a
        // 16×16 sprite from bleeding into its neighbour; the mesher also insets
        // every UV by half a texel, so the two defences agree. A 1×1 white
        // sprite exists from the start so the pipeline is valid before (or
        // without) a client jar.
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rscraft atlas layout"),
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
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rscraft atlas sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let (atlas_texture, atlas_bind_group) = create_atlas(
            &device,
            &queue,
            &atlas_layout,
            &atlas_sampler,
            1,
            1,
            &[255, 255, 255, 255],
        );

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rscraft terrain"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rscraft"),
            bind_group_layouts: &[Some(&globals_layout), Some(&atlas_layout)],
            ..Default::default()
        });

        // A back-face cull is what makes hidden-face culling worth doing: the
        // mesher emits each face once, wound outward, so anything facing away
        // is dropped by the rasteriser for free.
        // A validation error here is reported, not raised: without the scope
        // wgpu panics on the uncaptured error, which on Android is a process
        // abort with no message.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rscraft terrain"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_terrain"),
                compilation_options: Default::default(),
                buffers: &[Some(Vertex::layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_terrain"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("srgb_target", if format.is_srgb() { 1.0 } else { 0.0 })],
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(BackendError(format!("terrain pipeline: {e}")));
        }
        log::info!("stage: terrain pipeline ready");

        // The UI is a separate pipeline because it needs alpha blending and no
        // depth, which cannot be changed inside one render pass.
        let ui_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rscraft ui"),
            source: wgpu::ShaderSource::Wgsl(UI_SHADER.into()),
        });
        let ui_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rscraft ui"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &ui_shader,
                entry_point: Some("vs_ui"),
                compilation_options: Default::default(),
                buffers: &[Some(UiVertex::layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &ui_shader,
                entry_point: Some("fs_ui"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        // Room for the first frame's controls; grows if it needs to.
        let ui_vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rscraft ui vertices"),
            size: (UI_INITIAL_VERTICES * UiVertex::SIZE) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut backend = Self {
            instance,
            window,
            surface,
            device,
            queue,
            config,
            pipeline,
            globals,
            globals_bind_group,
            adapter: adapter_name,
            depth: None,
            vertices: None,
            indices: None,
            index_count: 0,
            atlas_layout,
            atlas_sampler,
            atlas_texture: Some(atlas_texture),
            atlas_bind_group,
            ui_pipeline,
            ui_vertices,
            ui_capacity: UI_INITIAL_VERTICES,
            ui_count: 0,
            frames: 0,
            mesh_logged: false,
        };
        backend.make_depth();
        log::info!("stage: renderer ready");
        Ok(backend)
    }

    /// (Re)creates the depth texture at the current size.
    fn make_depth(&mut self) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rscraft depth"),
            size: wgpu::Extent3d {
                width: self.config.width.max(1),
                height: self.config.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.depth = Some(texture.create_view(&Default::default()));
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Recreates the surface against the current native window.
    ///
    /// Android destroys the native window when the app is paused and hands a
    /// new one to the Rust `Window` on resume. Reconfiguring the old surface
    /// would keep presenting into a dead window, so a fresh surface is made
    /// from the (still valid) `Window` and configured with the same size and
    /// format.
    pub fn recreate_surface(&mut self) -> Result<(), BackendError> {
        log::info!(
            "stage: recreating surface at {}x{}",
            self.config.width,
            self.config.height
        );
        self.surface = self
            .instance
            .create_surface(Arc::clone(&self.window))
            .map_err(|e| BackendError(format!("recreate surface: {e}")))?;
        self.surface.configure(&self.device, &self.config);
        log::info!(
            "surface recreated at {}x{}",
            self.config.width,
            self.config.height
        );
        Ok(())
    }

    /// The adapter the backend picked, for a log line.
    pub fn adapter_name(&self) -> &str {
        &self.adapter
    }

    /// Replaces the terrain atlas (RGBA8, row-major). Called once the client jar
    /// has been downloaded and baked.
    pub fn set_atlas(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), BackendError> {
        log::info!(
            "stage: uploading atlas {width}x{height} ({} bytes, expected {})",
            rgba.len(),
            width as usize * height as usize * 4
        );
        // Validation errors here would otherwise panic inside wgpu (and abort
        // the app on Android); capture them and report instead.
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let (texture, bind_group) = create_atlas(
            &self.device,
            &self.queue,
            &self.atlas_layout,
            &self.atlas_sampler,
            width,
            height,
            rgba,
        );
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(BackendError(format!("atlas {width}x{height}: {e}")));
        }
        self.atlas_texture = Some(texture);
        self.atlas_bind_group = bind_group;
        log::info!("stage: atlas uploaded");
        Ok(())
    }
}

impl RenderBackend for WgpuBackend {
    type Error = BackendError;

    fn resize(&mut self, width: u32, height: u32) -> Result<(), Self::Error> {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) == (self.config.width, self.config.height) {
            return Ok(());
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.make_depth();
        Ok(())
    }

    fn set_mesh(&mut self, mesh: &Mesh) -> Result<(), Self::Error> {
        if mesh.is_empty() {
            self.vertices = None;
            self.indices = None;
            self.index_count = 0;
            return Ok(());
        }
        self.vertices = Some(
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("rscraft vertices"),
                    contents: bytemuck::cast_slice(&mesh.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
        );
        self.indices = Some(
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("rscraft indices"),
                    contents: bytemuck::cast_slice(&mesh.indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
        );
        self.index_count = mesh.indices.len() as u32;
        if !self.mesh_logged {
            self.mesh_logged = true;
            log::info!(
                "stage: first mesh uploaded ({} vertices, {} indices)",
                mesh.vertices.len(),
                mesh.indices.len()
            );
        }
        Ok(())
    }

    fn render(&mut self, view: &FrameView, ui: &Overlay) -> Result<(), Self::Error> {
        self.frames += 1;
        self.upload_ui(ui);
        let globals = Globals {
            view_proj: view.view_proj.to_cols_array_2d(),
            params: [view.daylight.clamp(0.0, 1.0), 0.0, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        // wgpu 30 reports the acquire result as an enum rather than an error:
        // timing and occlusion are normal, not failures.
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => {
                if self.frames == 1 {
                    log::info!(
                        "stage: first frame presented ({}x{})",
                        self.config.width,
                        self.config.height
                    );
                }
                frame
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                // Still presentable; the next resize will reconfigure.
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                log::warn!(
                    "frame {}: surface outdated/lost; reconfiguring",
                    self.frames
                );
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                log::warn!("frame {}: surface not ready", self.frames);
                return Ok(());
            }
        };
        let target = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rscraft frame"),
            });
        {
            let sky = palette::SKY;
            let night = 0.25 + 0.75 * view.daylight.clamp(0.0, 1.0);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rscraft terrain pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: sky[0] * f64::from(night),
                            g: sky[1] * f64::from(night),
                            b: sky[2] * f64::from(night),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: self.depth.as_ref().map(|depth| {
                    wgpu::RenderPassDepthStencilAttachment {
                        view: depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }
                }),
                ..Default::default()
            });

            if let (Some(vertices), Some(indices)) = (&self.vertices, &self.indices) {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &self.atlas_bind_group, &[]);
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.index_count, 0, 0..1);
            }
        }

        // A second pass, over the world: no depth attachment, alpha blended.
        // `Load` keeps the terrain the first pass drew.
        if self.ui_count > 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rscraft ui pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.ui_pipeline);
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            pass.set_bind_group(1, &self.atlas_bind_group, &[]);
            pass.set_vertex_buffer(0, self.ui_vertices.slice(..));
            pass.draw(0..self.ui_count, 0..1);
        }

        self.queue.submit([encoder.finish()]);
        // wgpu 30 presents through the queue, not the texture.
        self.queue.present(frame);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "wgpu"
    }
}

impl WgpuBackend {
    /// Copies this frame's controls into the vertex buffer, growing it if the
    /// overlay outgrew the last one.
    fn upload_ui(&mut self, ui: &Overlay) {
        self.ui_count = 0;
        if ui.is_empty() {
            return;
        }
        if ui.vertices.len() > self.ui_capacity {
            let capacity = ui.vertices.len().next_power_of_two();
            self.ui_vertices = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rscraft ui vertices"),
                size: (capacity * UiVertex::SIZE) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.ui_capacity = capacity;
        }
        self.queue
            .write_buffer(&self.ui_vertices, 0, bytemuck::cast_slice(&ui.vertices));
        self.ui_count = ui.vertices.len() as u32;
    }
}

/// Create an RGBA8 texture, its view and a bind group that samples it.
fn create_atlas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> (wgpu::Texture, wgpu::BindGroup) {
    let (width, height) = (width.max(1), height.max(1));
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rscraft atlas"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rscraft atlas"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    (texture, bind_group)
}
