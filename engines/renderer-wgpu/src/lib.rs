pub mod mesh;
pub mod avatar;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::ffi::{CStr, c_char};
use std::slice;
use std::sync::Mutex;
use wgpu::util::DeviceExt;

static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

fn set_error(msg: impl Into<String>) {
    if let Ok(mut g) = LAST_ERROR.lock() {
        *g = msg.into();
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    params_a: [f32; 4],
    params_b: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct BoneUniforms {
    matrices: [[[f32; 4]; 4]; avatar::MAX_AVATAR_JOINTS],
}

struct TextureBinding {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    padded_bpr: u32,
    backend_name: String,
    color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    readback_buf: wgpu::Buffer,
    uniform_buf: wgpu::Buffer,
    bone_buf: wgpu::Buffer,
    texture_layout: wgpu::BindGroupLayout,
    default_texture: TextureBinding,
    bind_group: wgpu::BindGroup,
    bg_pipeline: wgpu::RenderPipeline,
    mesh_pipeline: wgpu::RenderPipeline,
    avatar: Option<avatar::AvatarModel>,
    avatar_textures: Vec<TextureBinding>,
    pending_avatar: Option<(
        std::sync::mpsc::Receiver<Result<avatar::AvatarModel, String>>,
        std::thread::JoinHandle<()>,
    )>,
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // Wait for any background avatar-loader thread to exit before the host
        // calls FreeLibrary on lilith_r3d.dll, preventing an unload crash.
        if let Some((rx, handle)) = self.pending_avatar.take() {
            drop(rx);
            let _ = handle.join();
        }
    }
}

fn downsample_rgba(source: &[u8], width: u32, height: u32) -> Vec<u8> {
    let next_width = (width / 2).max(1);
    let next_height = (height / 2).max(1);
    let mut out = vec![0u8; (next_width * next_height * 4) as usize];
    for y in 0..next_height {
        for x in 0..next_width {
            let mut sum = [0u32; 4];
            for dy in 0..2 {
                for dx in 0..2 {
                    let sx = (x * 2 + dx).min(width - 1);
                    let sy = (y * 2 + dy).min(height - 1);
                    let i = ((sy * width + sx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += source[i + c] as u32;
                    }
                }
            }
            let o = ((y * next_width + x) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (sum[c] / 4) as u8;
            }
        }
    }
    out
}

fn create_texture_binding(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> TextureBinding {
    let mip_level_count = (width.max(height) as f32).log2().floor() as u32 + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut mip_width = width;
    let mut mip_height = height;
    let mut mip_data = rgba.to_vec();
    for mip_level in 0..mip_level_count {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &mip_data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(mip_width * 4), rows_per_image: Some(mip_height) },
            wgpu::Extent3d { width: mip_width, height: mip_height, depth_or_array_layers: 1 },
        );
        if mip_level + 1 < mip_level_count {
            mip_data = downsample_rgba(&mip_data, mip_width, mip_height);
            mip_width = (mip_width / 2).max(1);
            mip_height = (mip_height / 2).max(1);
        }
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("lilith-r3d-avatar-sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
        ],
    });
    TextureBinding { _texture: texture, bind_group }
}

fn look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Mat4 {
    let f = (center - eye).normalize();
    let s = f.cross(up).normalize();
    let u = s.cross(f);
    Mat4::from_cols(
        glam::Vec4::new(s.x, u.x, -f.x, 0.0),
        glam::Vec4::new(s.y, u.y, -f.y, 0.0),
        glam::Vec4::new(s.z, u.z, -f.z, 0.0),
        glam::Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

fn perspective_rh(fov_y_rad: f32, aspect: f32, z_near: f32, z_far: f32) -> Mat4 {
    let (sin_fov, cos_fov) = (0.5 * fov_y_rad).sin_cos();
    let h = cos_fov / sin_fov;
    let w = h / aspect;
    let r = z_far / (z_near - z_far);
    Mat4::from_cols(
        glam::Vec4::new(w, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, h, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, r, -1.0),
        glam::Vec4::new(0.0, 0.0, r * z_near, 0.0),
    )
}

impl Renderer {
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let w = width.clamp(64, 1024);
        let h = height.clamp(64, 1024);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("request_adapter failed: {e}"))?;

        let info = adapter.get_info();
        let backend_name = format!("{:?} ({})", info.backend, info.name);

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("lilith-r3d-device"),
            ..Default::default()
        }))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let color_fmt = wgpu::TextureFormat::Bgra8UnormSrgb;
        let depth_fmt = wgpu::TextureFormat::Depth32Float;

        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lilith-r3d-color"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: color_fmt,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lilith-r3d-depth"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: depth_fmt,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let unpadded_bpr = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = ((unpadded_bpr + align - 1) / align) * align;

        let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lilith-r3d-readback"),
            size: (padded_bpr * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let init_u = FrameUniforms {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            cam_pos: [0.0, 0.0, 3.0, 0.0],
            params_a: [0.0; 4],
            params_b: [1.3, 1.0, 0.0, 0.0],
        };
        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("lilith-r3d-uniforms"),
            contents: bytemuck::bytes_of(&init_u),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bone_init = BoneUniforms {
            matrices: [Mat4::IDENTITY.to_cols_array_2d(); avatar::MAX_AVATAR_JOINTS],
        };
        let bone_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("lilith-r3d-bones"),
            contents: bytemuck::bytes_of(&bone_init),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lilith-r3d-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }, wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lilith-r3d-bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }, wgpu::BindGroupEntry {
                binding: 1,
                resource: bone_buf.as_entire_binding(),
            }],
        });

        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lilith-r3d-texture-layout"),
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
        let default_texture = create_texture_binding(&device, &queue, &texture_layout, 1, 1, &[255, 255, 255, 255], "lilith-r3d-default-texture");

        let shader_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lilith-r3d-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let shader_error = pollster::block_on(shader_scope.pop());
        let compilation = pollster::block_on(shader.get_compilation_info());
        if let Some(message) = compilation.messages.iter().find(|m| m.message_type == wgpu::CompilationMessageType::Error) {
            let location = message.location.map(|l| format!("{}:{}", l.line_number, l.line_position)).unwrap_or_else(|| "unknown".into());
            return Err(format!("WGSL {location}: {}", message.message));
        }
        if let Some(error) = shader_error {
            return Err(format!("wgpu shader validation failed: {error}"));
        }

        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lilith-r3d-pl"),
            bind_group_layouts: &[Some(&bgl), Some(&texture_layout)],
            immediate_size: 0,
        });

        let bg_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lilith-r3d-bg-pipe"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("bg_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("bg_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_fmt,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_fmt,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let vtx_attrs = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32,
            4 => Uint16x4, 5 => Float32x4, 6 => Float32x4
        ];
        let vtx_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<mesh::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &vtx_attrs,
        };

        let mesh_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lilith-r3d-mesh-pipe"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("mesh_vs"),
                buffers: &[Some(vtx_layout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("mesh_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_fmt,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_fmt,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Ok(Self {
            device,
            queue,
            width: w,
            height: h,
            padded_bpr,
            backend_name,
            color_tex,
            color_view,
            depth_view,
            readback_buf,
            uniform_buf,
            bone_buf,
            texture_layout,
            default_texture,
            bind_group,
            bg_pipeline,
            mesh_pipeline,
            avatar: None,
            avatar_textures: Vec::new(),
            pending_avatar: None,
        })
    }

    pub fn backend_name(&self) -> &str {
        &self.backend_name
    }

    fn install_avatar(&mut self, model: avatar::AvatarModel) -> (usize, usize, usize, usize) {
        let summary = (
            model.mesh.verts.len(),
            model.joint_names.len(),
            model.animation_names.len(),
            model.morph_names.len(),
        );
        self.avatar_textures = model.materials.iter().enumerate().map(|(i, material)| {
            create_texture_binding(
                &self.device,
                &self.queue,
                &self.texture_layout,
                material.width,
                material.height,
                &material.rgba,
                &format!("lilith-r3d-avatar-material-{i}"),
            )
        }).collect();
        self.avatar = Some(model);
        summary
    }

    pub fn load_avatar(&mut self, path: &str) -> Result<(usize, usize, usize, usize), String> {
        if let Some((rx, handle)) = self.pending_avatar.take() {
            drop(rx);
            let _ = handle.join();
        }
        let model = avatar::AvatarModel::load(path)?;
        Ok(self.install_avatar(model))
    }

    /// Starts decoding the GLB avatar, sibling morph targets, and textures on a background thread.
    /// The procedural vampire renders immediately until `poll_avatar_load` installs the finished model.
    pub fn start_avatar_load(&mut self, path: &str) {
        if let Some((rx, handle)) = self.pending_avatar.take() {
            drop(rx);
            let _ = handle.join();
        }
        let owned = path.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let result = avatar::AvatarModel::load(&owned);
            let _ = tx.send(result);
        });
        self.pending_avatar = Some((rx, handle));
    }

    fn poll_avatar_load(&mut self) {
        let state = match &self.pending_avatar {
            Some((rx, _)) => match rx.try_recv() {
                Ok(res) => Some(res),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
            },
            None => return,
        };
        if let Some((_, handle)) = self.pending_avatar.take() {
            let _ = handle.join();
        }
        if let Some(result) = state {
            match result {
                Ok(model) => {
                    self.install_avatar(model);
                }
                Err(e) => {
                    set_error(e);
                }
            }
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn render_mesh(
        &self,
        mb: &mesh::MeshBuilder,
        uniforms: &FrameUniforms,
        out_bgra: &mut [u8],
        ranges: Option<&[(usize, std::ops::Range<u32>)]>,
        materials: Option<&[TextureBinding]>,
    ) -> Result<(), String> {
        let need = (self.width * self.height * 4) as usize;
        if out_bgra.len() < need {
            return Err(format!("output buffer too small: {} < {}", out_bgra.len(), need));
        }

        self.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(uniforms));

        let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("lilith-r3d-vbuf"),
            contents: bytemuck::cast_slice(&mb.verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("lilith-r3d-ibuf"),
            contents: bytemuck::cast_slice(&mb.indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("lilith-r3d-enc"),
        });

        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lilith-r3d-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.01, g: 0.005, b: 0.008, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_bind_group(1, &self.default_texture.bind_group, &[]);
            pass.set_pipeline(&self.bg_pipeline);
            pass.draw(0..3, 0..1);

            pass.set_pipeline(&self.mesh_pipeline);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            if let (Some(ranges), Some(materials)) = (ranges, materials) {
                for (material, indices) in ranges {
                    if let Some(texture) = materials.get(*material) {
                        pass.set_bind_group(1, &texture.bind_group, &[]);
                    } else {
                        pass.set_bind_group(1, &self.default_texture.bind_group, &[]);
                    }
                    pass.draw_indexed(indices.clone(), 0, 0..1);
                }
            } else {
                pass.set_bind_group(1, &self.default_texture.bind_group, &[]);
                pass.draw_indexed(0..(mb.indices.len() as u32), 0, 0..1);
            }
        }

        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bpr),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(Some(enc.finish()));

        let slice = self.readback_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        rx.recv()
            .map_err(|e| format!("map recv failed: {e}"))?
            .map_err(|e| format!("map_async failed: {e}"))?;

        let mapped = slice
            .get_mapped_range()
            .map_err(|e| format!("get_mapped_range failed: {e}"))?;
        let unpadded = (self.width * 4) as usize;
        let stride = self.padded_bpr as usize;
        for row in 0..(self.height as usize) {
            let src = &mapped[row * stride..row * stride + unpadded];
            let dst = &mut out_bgra[row * unpadded..(row + 1) * unpadded];
            dst.copy_from_slice(src);
        }
        drop(mapped);
        self.readback_buf.unmap();
        Ok(())
    }

    pub fn render_chalice(
        &self,
        yaw: f32,
        fill: f32,
        agitation: f32,
        glow: f32,
        time_s: f32,
        out_bgra: &mut [u8],
    ) -> Result<(), String> {
        let aspect = self.width as f32 / self.height as f32;
        let cam_pos = Vec3::new(0.0, 0.25, 2.75);
        let view = look_at_rh(cam_pos, Vec3::new(0.0, -0.02, 0.0), Vec3::Y);
        let proj = perspective_rh(40.0_f32.to_radians(), aspect, 0.1, 20.0);
        let uniforms = FrameUniforms {
            view_proj: (proj * view).to_cols_array_2d(),
            cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, time_s],
            params_a: [fill.clamp(0.0, 1.0), agitation.clamp(0.0, 1.0), glow.clamp(0.0, 1.0), 0.0],
            params_b: [1.45, 1.15, 0.0, 0.0],
        };
        let mb = mesh::build_chalice_scene(yaw, fill, agitation, glow, time_s);
        self.render_mesh(&mb, &uniforms, out_bgra, None, None)
    }

    pub fn render_vampire(
        &mut self,
        awaken: f32,
        breath: f32,
        eyelid: f32,
        head_pitch: f32,
        eye_glow: f32,
        sway: f32,
        time_s: f32,
        out_bgra: &mut [u8],
    ) -> Result<(), String> {
        let aspect = self.width as f32 / self.height as f32;
        self.poll_avatar_load();
        let (cam_pos, target, fov) = if let Some(model) = &self.avatar {
            let fov = 30.0_f32;
            let distance = (model.portrait.height * 0.5) / (fov.to_radians() * 0.5).tan();
            (model.portrait.center + Vec3::new(0.0, 0.0, distance), model.portrait.center, fov)
        } else {
            (Vec3::new(0.0, 0.28, 2.45), Vec3::new(0.0, 0.10, 0.0), 38.0)
        };
        let view = look_at_rh(cam_pos, target, Vec3::Y);
        let proj = perspective_rh(fov.to_radians(), aspect, 0.05, 20.0);
        let awk = awaken.clamp(0.0, 1.0);
        let eg = eye_glow.clamp(0.0, 1.0);
        let ember = eg * eg;
        let blaze = ember * eg;
        let uniforms = FrameUniforms {
            view_proj: (proj * view).to_cols_array_2d(),
            cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, time_s],
            params_a: [awk, eyelid.clamp(0.0, 1.0), eg, 1.0],
            params_b: [0.95 + awk * 0.65 + ember * 0.25, 0.75 + awk * 1.15 + ember * 0.90 + blaze * 0.60, 0.0, 0.0],
        };
        if let Some(model) = &mut self.avatar {
            model.pose_face(awk, breath, eyelid, sway, time_s);
        }
        if self.avatar.is_some() {
            let palette = BoneUniforms {
                matrices: self.avatar.as_ref().unwrap().joint_matrices(awk, breath, eyelid, head_pitch, sway, time_s),
            };
            self.queue.write_buffer(&self.bone_buf, 0, bytemuck::bytes_of(&palette));
            let model = self.avatar.as_ref().unwrap();
            return self.render_mesh(&model.mesh, &uniforms, out_bgra, Some(&model.ranges), Some(&self.avatar_textures));
        }
        let mb = mesh::build_vampire_scene(awk, breath, eyelid, head_pitch, eye_glow, sway, time_s);
        self.render_mesh(&mb, &uniforms, out_bgra, None, None)
    }
}

// -----------------------------------------------------------------------------
// Narrow versioned C ABI for Blood host (`pkg/ui` UI_CAP_EXTERNAL_TEX upload)
// -----------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn lilith_r3d_create(width: u32, height: u32) -> *mut Renderer {
    match Renderer::new(width, height) {
        Ok(r) => Box::into_raw(Box::new(r)),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilith_r3d_load_avatar(r: *mut Renderer, path: *const c_char) -> i32 {
    if r.is_null() || path.is_null() {
        set_error("null renderer or avatar path passed to lilith_r3d_load_avatar");
        return 0;
    }
    let path = match unsafe { CStr::from_ptr(path) }.to_str() {
        Ok(p) => p,
        Err(e) => {
            set_error(format!("avatar path is not UTF-8: {e}"));
            return 0;
        }
    };
    let renderer = unsafe { &mut *r };
    if std::env::var_os("LILITH_SYNC_AVATAR").is_some() {
        return match renderer.load_avatar(path) {
            Ok(_) => 1,
            Err(e) => {
                set_error(e);
                0
            }
        };
    }
    renderer.start_avatar_load(path);
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilith_r3d_destroy(r: *mut Renderer) {
    if !r.is_null() {
        unsafe { drop(Box::from_raw(r)); }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilith_r3d_render_chalice(
    r: *mut Renderer,
    yaw: f32,
    fill: f32,
    agitation: f32,
    glow: f32,
    time_s: f32,
    out_bgra: *mut u8,
    out_len: usize,
) -> i32 {
    if r.is_null() || out_bgra.is_null() {
        set_error("null pointer passed to lilith_r3d_render_chalice");
        return 0;
    }
    let renderer = unsafe { &*r };
    let buf = unsafe { slice::from_raw_parts_mut(out_bgra, out_len) };
    match renderer.render_chalice(yaw, fill, agitation, glow, time_s, buf) {
        Ok(()) => 1,
        Err(e) => {
            set_error(e);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilith_r3d_render_vampire(
    r: *mut Renderer,
    awaken: f32,
    breath: f32,
    eyelid: f32,
    head_pitch: f32,
    eye_glow: f32,
    sway: f32,
    time_s: f32,
    out_bgra: *mut u8,
    out_len: usize,
) -> i32 {
    if r.is_null() || out_bgra.is_null() {
        set_error("null pointer passed to lilith_r3d_render_vampire");
        return 0;
    }
    let renderer = unsafe { &mut *r };
    let buf = unsafe { slice::from_raw_parts_mut(out_bgra, out_len) };
    match renderer.render_vampire(awaken, breath, eyelid, head_pitch, eye_glow, sway, time_s, buf) {
        Ok(()) => 1,
        Err(e) => {
            set_error(e);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilith_r3d_last_error(out_buf: *mut u8, out_cap: usize) -> usize {
    if out_buf.is_null() || out_cap == 0 {
        return 0;
    }
    let msg = LAST_ERROR.lock().map(|g| g.clone()).unwrap_or_default();
    let bytes = msg.as_bytes();
    let n = bytes.len().min(out_cap.saturating_sub(1));
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, n);
        *out_buf.add(n) = 0;
    }
    n
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilith_r3d_backend_name(r: *mut Renderer, out_buf: *mut u8, out_cap: usize) -> usize {
    if r.is_null() || out_buf.is_null() || out_cap == 0 {
        return 0;
    }
    let name = unsafe { (&*r).backend_name().as_bytes() };
    let n = name.len().min(out_cap.saturating_sub(1));
    unsafe {
        std::ptr::copy_nonoverlapping(name.as_ptr(), out_buf, n);
        *out_buf.add(n) = 0;
    }
    n
}

#[allow(dead_code)]
fn _keep_cstr(_: &CStr) {}
