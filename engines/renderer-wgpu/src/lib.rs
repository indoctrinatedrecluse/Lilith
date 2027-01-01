pub mod mesh;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::ffi::CStr;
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
    bind_group: wgpu::BindGroup,
    bg_pipeline: wgpu::RenderPipeline,
    mesh_pipeline: wgpu::RenderPipeline,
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
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lilith-r3d-bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lilith-r3d-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lilith-r3d-pl"),
            bind_group_layouts: &[Some(&bgl)],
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

        let vtx_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32];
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
                cull_mode: Some(wgpu::Face::Back),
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
            bind_group,
            bg_pipeline,
            mesh_pipeline,
        })
    }

    pub fn backend_name(&self) -> &str {
        &self.backend_name
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn render_mesh(&self, mb: &mesh::MeshBuilder, uniforms: &FrameUniforms, out_bgra: &mut [u8]) -> Result<(), String> {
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
            pass.set_pipeline(&self.bg_pipeline);
            pass.draw(0..3, 0..1);

            pass.set_pipeline(&self.mesh_pipeline);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..(mb.indices.len() as u32), 0, 0..1);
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
        self.render_mesh(&mb, &uniforms, out_bgra)
    }

    pub fn render_vampire(
        &self,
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
        let cam_pos = Vec3::new(0.0, 0.28, 2.45);
        let view = look_at_rh(cam_pos, Vec3::new(0.0, 0.10, 0.0), Vec3::Y);
        let proj = perspective_rh(38.0_f32.to_radians(), aspect, 0.1, 20.0);
        let awk = awaken.clamp(0.0, 1.0);
        let uniforms = FrameUniforms {
            view_proj: (proj * view).to_cols_array_2d(),
            cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, time_s],
            params_a: [awk, eyelid.clamp(0.0, 1.0), eye_glow.clamp(0.0, 1.0), 1.0],
            params_b: [0.95 + awk * 0.65, 0.75 + awk * 1.15, 0.0, 0.0],
        };
        let mb = mesh::build_vampire_scene(awk, breath, eyelid, head_pitch, eye_glow, sway, time_s);
        self.render_mesh(&mb, &uniforms, out_bgra)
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
    let renderer = unsafe { &*r };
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
