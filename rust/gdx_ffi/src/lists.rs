//! Render/compute pass execution: replays the C++-recorded command streams
//! into wgpu passes, plus frame lifecycle and screen (swapchain) handling.

use crate::commands::{parse_stream, ListCommand};
use crate::consts::*;
use crate::device::{device_map_err, GpuDevice, ScreenState};

pub const MAX_COLOR_ATTACHMENTS: usize = 8;

fn store_op(final_action: u32) -> wgpu::StoreOp {
    if final_action == FINAL_ACTION_DISCARD {
        wgpu::StoreOp::Discard
    } else {
        wgpu::StoreOp::Store
    }
}

fn to_color(c: &[f32; 4]) -> wgpu::Color {
    wgpu::Color {
        r: c[0] as f64,
        g: c[1] as f64,
        b: c[2] as f64,
        a: c[3] as f64,
    }
}

impl GpuDevice {
    fn ensure_encoder(&mut self) {
        if self.encoder.is_none() {
            self.encoder = Some(
                self.device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None }),
            );
        }
    }

    pub fn begin_frame(&mut self) -> Result<(), u32> {
        self.ensure_encoder();
        if let Some(screen) = self.screen.as_mut() {
            match screen.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(tex)
                | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => {
                    let view = tex
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    screen.view = Some(view);
                    screen.current = Some(tex);
                }
                other => {
                    crate::log(&format!("wgpu: screen acquire failed: {:?}", other));
                    screen.view = None;
                    screen.current = None;
                }
            }
        }
        Ok(())
    }

    pub fn submit_frame(&mut self) -> Result<(), u32> {
        if let Some(encoder) = self.encoder.take() {
            self.queue.submit([encoder.finish()]);
        }
        self.pending_staging.clear();
        Ok(())
    }

    pub fn sync(&mut self) -> Result<(), u32> {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        Ok(())
    }

    pub fn swap_buffers(&mut self) -> Result<(), u32> {
        if let Some(tex) = self.screen.as_mut().and_then(|s| s.current.take()) {
            self.queue.present(tex);
        }
        if let Some(screen) = self.screen.as_mut() {
            screen.view = None;
        }
        Ok(())
    }

    pub fn resize_screen(&mut self, width: u32, height: u32) -> Result<(), u32> {
        let Some(screen) = self.screen.as_mut() else {
            return Ok(());
        };
        if width == 0 || height == 0 {
            return Ok(());
        }
        screen.config.width = width;
        screen.config.height = height;
        screen.surface.configure(&self.device, &screen.config);
        Ok(())
    }

    fn screen_view(&self) -> Result<(wgpu::TextureView, u32, u32), u32> {
        let Some(screen) = self.screen.as_ref() else {
            return Err(device_map_err("no screen surface"));
        };
        match &screen.view {
            Some(v) => Ok((v.clone(), screen.config.width, screen.config.height)),
            None => Err(device_map_err("screen texture not acquired")),
        }
    }

    /// Execute a recorded render pass (command stream) into the frame
    /// encoder. `fb_id == 0` renders to the screen.
    pub fn draw_list_execute(
        &mut self,
        params: &FfiDrawListParams,
        stream: &[u8],
    ) -> Result<(), u32> {
        let commands = parse_stream(stream).map_err(device_map_err)?;
        self.ensure_encoder();
        let mut encoder = self.encoder.take().unwrap();

        let is_screen = params.fb_id == 0;
        let mut color_attachments: Vec<Option<wgpu::RenderPassColorAttachment>> = Vec::new();
        let mut depth_attachment: Option<wgpu::RenderPassDepthStencilAttachment> = None;
        let fb_entry: crate::device::FramebufferEntry;
        let pass_w;
        let pass_h;

        let screen_view: Option<wgpu::TextureView>;

        if is_screen {
            let (view, w, h) = self.screen_view()?;
            screen_view = Some(view);
            pass_w = w;
            pass_h = h;
            let load = match params.color_action {
                INITIAL_ACTION_CLEAR
                | INITIAL_ACTION_CLEAR_REGION
                | INITIAL_ACTION_CLEAR_REGION_CONTINUE => {
                    wgpu::LoadOp::Clear(to_color(&params.clear_colors[0]))
                }
                _ => wgpu::LoadOp::Load,
            };
            color_attachments.push(Some(wgpu::RenderPassColorAttachment {
                view: screen_view.as_ref().unwrap(),
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: store_op(params.color_final),
                },
                depth_slice: None,
            }));
        } else {
            fb_entry = self
                .framebuffers
                .get(&params.fb_id)
                .ok_or_else(|| device_map_err(format!("framebuffer {} not found", params.fb_id)))?
                .as_ref()
                .clone();
            pass_w = fb_entry.width;
            pass_h = fb_entry.height;
            for (i, view) in fb_entry.color_views.iter().enumerate() {
                let load = if i < MAX_COLOR_ATTACHMENTS {
                    match params.color_action {
                        INITIAL_ACTION_CLEAR
                        | INITIAL_ACTION_CLEAR_REGION
                        | INITIAL_ACTION_CLEAR_REGION_CONTINUE => {
                            wgpu::LoadOp::Clear(to_color(&params.clear_colors[i]))
                        }
                        _ => wgpu::LoadOp::Load,
                    }
                } else {
                    wgpu::LoadOp::Load
                };
                color_attachments.push(Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: store_op(params.color_final),
                    },
                    depth_slice: None,
                }));
            }
            if let Some(view) = &fb_entry.depth_view {
                let depth_load = match params.depth_initial {
                    INITIAL_ACTION_CLEAR => wgpu::LoadOp::Clear(params.clear_depth),
                    _ => wgpu::LoadOp::Load,
                };
                let stencil_load = match params.depth_initial {
                    INITIAL_ACTION_CLEAR => wgpu::LoadOp::Clear(params.clear_stencil),
                    _ => wgpu::LoadOp::Load,
                };
                depth_attachment = Some(wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations {
                        load: depth_load,
                        store: store_op(params.depth_final),
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: stencil_load,
                        store: store_op(params.depth_final),
                    }),
                });
            }
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(if is_screen { "screen pass" } else { "rd pass" }),
            color_attachments: &color_attachments,
            depth_stencil_attachment: depth_attachment,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        let rps = self.render_pipelines.clone();
        let vas = self.vertex_arrays.clone();
        let ias = self.index_arrays.clone();
        let mut err: Option<u32> = None;
        let mut current_pipeline: u64 = 0;
        let mut pipeline_bound = false;
        let mut index_array: Option<crate::device::IndexEntry> = None;
        let mut vertex_array: Option<crate::device::VertexArrayEntry> = None;

        for cmd in commands {
            match cmd {
                ListCommand::BindRenderPipeline(id) => match rps.get(&id) {
                    Some(entry) => {
                        pass.set_pipeline(&entry.pipeline);
                        current_pipeline = id;
                        pipeline_bound = true;
                        index_array = None;
                        vertex_array = None;
                    }
                    None => {
                        err = Some(device_map_err(format!("render pipeline {} not found", id)));
                        break;
                    }
                },
                ListCommand::BindUniformSet { index, set } => {
                    if !pipeline_bound {
                        err = Some(device_map_err("uniform set bound before pipeline"));
                        break;
                    }
                    match self.bind_group_for(current_pipeline, index, set) {
                        Ok(bg) => pass.set_bind_group(index, &bg, &[]),
                        Err(e) => {
                            err = Some(device_map_err(e));
                            break;
                        }
                    }
                }
                ListCommand::BindVertexArray(id) => match vas.get(&id) {
                    Some(entry) => {
                        for (i, (buffer, offset)) in entry.bindings.iter().enumerate() {
                            pass.set_vertex_buffer(i as u32, buffer.slice(*offset..));
                        }
                        vertex_array = Some(entry.as_ref().clone());
                    }
                    None => {
                        err = Some(device_map_err(format!("vertex array {} not found", id)));
                        break;
                    }
                },
                ListCommand::BindIndexArray(id) => match ias.get(&id) {
                    Some(entry) => {
                        let elem = match entry.format {
                            wgpu::IndexFormat::Uint16 => 2u64,
                            wgpu::IndexFormat::Uint32 => 4u64,
                        };
                        let end = entry.offset + entry.count as u64 * elem;
                        pass.set_index_buffer(entry.buffer.slice(entry.offset..end), entry.format);
                        index_array = Some(entry.as_ref().clone());
                    }
                    None => {
                        err = Some(device_map_err(format!("index array {} not found", id)));
                        break;
                    }
                },
                ListCommand::SetBlendConstants(c) => {
                    pass.set_blend_constant(wgpu::Color {
                        r: c[0] as f64,
                        g: c[1] as f64,
                        b: c[2] as f64,
                        a: c[3] as f64,
                    });
                }
                ListCommand::SetLineWidth(_) => {
                    // wgpu only supports 1.0 line width.
                }
                ListCommand::SetPushConstant { data } => {
                    pass.set_immediates(0, &data);
                }
                ListCommand::Draw {
                    use_indices,
                    instances,
                    procedural_vertices,
                } => {
                    if !pipeline_bound {
                        err = Some(device_map_err("draw before pipeline bound"));
                        break;
                    }
                    let instances = instances.max(1);
                    if use_indices {
                        let count = index_array.as_ref().map(|i| i.count).unwrap_or(0);
                        pass.draw_indexed(0..count, 0, 0..instances);
                    } else if procedural_vertices > 0 {
                        pass.draw(0..procedural_vertices, 0..instances);
                    } else {
                        let count = self
                            .vertex_count(current_pipeline, vertex_array.as_ref())
                            .unwrap_or(0);
                        pass.draw(0..count, 0..instances);
                    }
                }
                ListCommand::EnableScissor { x, y, w, h } => {
                    let sx = (x.max(0) as u32).min(pass_w);
                    let sy = (y.max(0) as u32).min(pass_h);
                    let sw = (w.max(0) as u32).min(pass_w.saturating_sub(sx));
                    let sh = (h.max(0) as u32).min(pass_h.saturating_sub(sy));
                    pass.set_scissor_rect(sx, sy, sw, sh);
                }
                ListCommand::DisableScissor => {
                    pass.set_scissor_rect(0, 0, pass_w, pass_h);
                }
                ListCommand::BindComputePipeline(_)
                | ListCommand::Dispatch { .. }
                | ListCommand::DispatchIndirect { .. }
                | ListCommand::AddBarrier => {
                    err = Some(device_map_err("compute command in render list"));
                    break;
                }
            }
        }

        drop(pass);
        self.encoder = Some(encoder);
        match err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn vertex_count(
        &self,
        pipeline: u64,
        array: Option<&crate::device::VertexArrayEntry>,
    ) -> Option<u32> {
        let array = array?;
        let rp = self.render_pipelines.get(&pipeline)?;
        let mut min_count: Option<u64> = None;
        for (i, (stride, attrs)) in rp.vertex_layouts.iter().enumerate() {
            if attrs.is_empty() {
                continue;
            }
            let (buffer, offset) = array.bindings.get(i)?;
            let avail = buffer.size().saturating_sub(*offset);
            let c = avail / (*stride).max(1);
            min_count = Some(min_count.map_or(c, |m: u64| m.min(c)));
        }
        min_count.map(|c| c as u32)
    }

    /// Execute a recorded compute list (command stream).
    pub fn compute_list_execute(&mut self, stream: &[u8]) -> Result<(), u32> {
        let commands = parse_stream(stream).map_err(device_map_err)?;
        self.ensure_encoder();
        let mut encoder = self.encoder.take().unwrap();
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("rd compute"),
            timestamp_writes: None,
        });
        let cps = self.compute_pipelines.clone();
        let buffers = self.buffers.clone();
        let mut err: Option<u32> = None;
        let mut pipeline_bound = false;
        let mut current_pipeline: u64 = 0;
        for cmd in commands {
            match cmd {
                ListCommand::BindComputePipeline(id) => match cps.get(&id) {
                    Some(entry) => {
                        pass.set_pipeline(&entry.pipeline);
                        current_pipeline = id;
                        pipeline_bound = true;
                    }
                    None => {
                        err = Some(device_map_err(format!("compute pipeline {} not found", id)));
                        break;
                    }
                },
                ListCommand::BindUniformSet { index, set } => {
                    if !pipeline_bound {
                        err = Some(device_map_err("uniform set bound before pipeline"));
                        break;
                    }
                    match self.bind_group_for(current_pipeline, index, set) {
                        Ok(bg) => pass.set_bind_group(index, &bg, &[]),
                        Err(e) => {
                            err = Some(device_map_err(e));
                            break;
                        }
                    }
                }
                ListCommand::SetPushConstant { data } => {
                    pass.set_immediates(0, &data);
                }
                ListCommand::Dispatch { x, y, z } => {
                    pass.dispatch_workgroups(x.max(1), y.max(1), z.max(1));
                }
                ListCommand::DispatchIndirect { buffer, offset } => match buffers.get(&buffer) {
                    Some(entry) => {
                        pass.dispatch_workgroups_indirect(&entry.buffer, offset);
                    }
                    None => {
                        err = Some(device_map_err("indirect buffer not found"));
                        break;
                    }
                },
                ListCommand::AddBarrier => {}
                _ => {
                    err = Some(device_map_err("render command in compute list"));
                    break;
                }
            }
        }
        drop(pass);
        self.encoder = Some(encoder);
        match err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Clear a (storage) buffer with `value` using a tiny fill compute
    /// pipeline; wgpu's `clear_buffer` only takes bytes.
    pub fn buffer_clear(&mut self, id: u64, value: f32, offset: u64, size: u64) -> Result<(), u32> {
        const WGSL: &str = r#"
struct Fill { value: u32 };
@group(0) @binding(0) var<storage, read_write> buf: array<u32>;
@group(0) @binding(1) var<uniform> fill: Fill;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x * 4u >= arrayLength(&buf)) { return; }
    buf[gid.x] = fill.value;
}
"#;
        let entry = self
            .buffers
            .get(&id)
            .ok_or_else(|| device_map_err("buffer not found"))?
            .as_ref();
        let (start, end) = if size == 0 {
            (offset, entry.size)
        } else {
            (
                offset,
                offset
                    .checked_add(size)
                    .unwrap_or(entry.size)
                    .min(entry.size),
            )
        };
        if end <= start || start % 4 != 0 {
            return Ok(());
        }
        let words = ((end - start) / 4) as u32;
        let bgl = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("fill bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: false },
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(4),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(4),
                        },
                        count: None,
                    },
                ],
            });
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("fill layout"),
                bind_group_layouts: &[Some(&bgl)],
                immediate_size: 0,
            });
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("fill shader"),
                source: wgpu::ShaderSource::Wgsl(WGSL.into()),
            });
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("fill pipeline"),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&uniform, 0, &value.to_bits().to_le_bytes());
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &entry.buffer,
                        offset: start,
                        size: wgpu::BufferSize::new(end - start),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        self.ensure_encoder();
        let mut encoder = self.encoder.take().unwrap();
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("buffer clear"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(words.div_ceil(64), 1, 1);
        }
        self.encoder = Some(encoder);
        self.pending_staging.push(uniform);
        Ok(())
    }
}

impl GpuDevice {
    /// Report the swapchain format as a Godot `DataFormat` index.
    pub fn screen_format_id(&self) -> u32 {
        self.screen_data_format
    }

    pub fn screen_size(&self) -> (u32, u32) {
        match &self.screen {
            Some(s) => (s.config.width, s.config.height),
            None => (0, 0),
        }
    }

    pub fn pick_screen_data_format(format: wgpu::TextureFormat) -> u32 {
        for df in 0..1024u32 {
            if crate::formats::data_format_to_wgpu(df) == Some(format) {
                return df;
            }
        }
        match format {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => 47,
            _ => 37,
        }
    }
}

impl ScreenState {
    pub fn create(
        device: &wgpu::Device,
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        width: u32,
        height: u32,
    ) -> ScreenState {
        let caps = surface.get_capabilities(adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            color_space: wgpu::SurfaceColorSpace::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(device, &config);
        ScreenState {
            surface,
            config,
            current: None,
            view: None,
        }
    }
}
