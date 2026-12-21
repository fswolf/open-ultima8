//! Enhanced lighting's light map (`lightmap.wgsl`): every light painted into it each frame as a
//! soft pool (added up where they overlap), so any number of lights costs only the ground they
//! cover; the presenter reads it once per pixel.

pub(super) const SHADER: &str = include_str!("../lightmap.wgsl");

/// The light map's format: half floats, so sums can pass 1 (several pools over one spot), where
/// the GPU can draw and blend into them; else bytes (sums stop at 1: older GL drivers).
pub(super) fn format(adapter: &wgpu::Adapter) -> wgpu::TextureFormat {
    let f = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
    let ok = f.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        && f.flags.contains(wgpu::TextureFormatFeatureFlags::BLENDABLE);
    if ok {
        wgpu::TextureFormat::Rgba16Float
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    }
}

/// A light's two rows (see `lightmap.wgsl`'s `V`): 8 floats.
const STRIDE: u64 = 32;

pub(super) struct LightMap {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    ubuf: wgpu::Buffer,
    lights: wgpu::Buffer,
    pub(super) format: wgpu::TextureFormat,
    /// The tags it reads (the world's), bound.
    bind: Option<wgpu::BindGroup>,
}

impl LightMap {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: STRIDE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState { color: add, alpha: add }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { pipeline, layout, ubuf, lights: lights_buffer(device, 64), format, bind: None }
    }

    /// Read `tags` from now on (the world's, made again when its size changes).
    pub(super) fn read(&mut self, device: &wgpu::Device, tags: &wgpu::Texture) {
        let view = tags.create_view(&Default::default());
        self.bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: self.ubuf.as_entire_binding() },
            ],
        }));
    }

    /// Paint `lights` (x, y, reach, colour, bottom, top: world-frame pixels and heights) into
    /// `out`, `size` big, cleared first.
    pub(super) fn paint(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        out: &wgpu::Texture,
        size: (u32, u32),
        lights: &[[f32; 8]],
    ) {
        let rows: Vec<u8> = (lights.iter().flat_map(|l| [l[0], l[1], l[2], l[6], l[3], l[4], l[5], l[7]]))
            .flat_map(f32::to_le_bytes)
            .collect();
        let need = lights.len() as u64 * STRIDE;
        if need > self.lights.size() {
            self.lights = lights_buffer(device, lights.len().next_power_of_two());
        }
        if need > 0 {
            queue.write_buffer(&self.lights, 0, &rows);
        }
        let u: Vec<u8> = [size.0 as f32, size.1 as f32, 0.0, 0.0].into_iter().flat_map(f32::to_le_bytes).collect();
        queue.write_buffer(&self.ubuf, 0, &u);
        let view = out.create_view(&Default::default());
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let Some(bind) = &self.bind else { return };
        if need > 0 {
            rp.set_pipeline(&self.pipeline);
            rp.set_bind_group(0, bind, &[]);
            rp.set_vertex_buffer(0, self.lights.slice(..need));
            rp.draw(0..6, 0..lights.len() as u32);
        }
    }
}

/// A light map `w`×`h` in `format` (or the blank one the overlay reads).
pub(super) fn texture(device: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn lights_buffer(device: &wgpu::Device, n: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: n.max(1) as u64 * STRIDE,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    /// On a real GPU (skipped without one): a pool lights the floor at its height round its
    /// middle and fades out, nothing past its reach, and not a cliff above it; two pools add up.
    #[test]
    fn pools_light_what_is_as_high() {
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = pollster::block_on(inst.request_adapter(&Default::default())) else { return };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let (w, h) = (64u32, 32u32);
        // Floor at height 48 (tag 24); the right half a cliff at 160 (tag 80).
        let tags: Vec<u8> = (0..w * h).map(|i| if i % w >= 48 { 80 } else { 24 }).collect();
        let tag_tex = super::super::tag_texture(&device, w, h);
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let at = |t| wgpu::TexelCopyTextureInfo {
            texture: t,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        };
        queue.write_texture(
            at(&tag_tex),
            &tags,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w), rows_per_image: Some(h) },
            size,
        );
        let format = super::format(&adapter);
        if format != wgpu::TextureFormat::Rgba16Float {
            return; // (the test reads half floats back)
        }
        let out = super::texture(&device, w, h, format);
        let mut map = super::LightMap::new(&device, format);
        map.read(&device, &tag_tex);
        let fire = |x: f32| [x, 16.0, 12.0, 1.0, 0.5, 0.25, 48.0, 56.0];
        let read = |lights: &[[f32; 8]], map: &mut super::LightMap| {
            let mut enc = device.create_command_encoder(&Default::default());
            map.paint(&device, &queue, &mut enc, &out, (w, h), lights);
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (w * h * 8) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            enc.copy_texture_to_buffer(
                at(&out),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 8),
                        rows_per_image: Some(h),
                    },
                },
                size,
            );
            queue.submit([enc.finish()]);
            buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let v = buf.slice(..).get_mapped_range().unwrap();
            let red = |x: u32, y: u32| {
                let o = ((y * w + x) * 8) as usize;
                f16(u16::from_le_bytes([v[o], v[o + 1]]))
            };
            (red(20, 16), red(26, 16), red(33, 16), red(50, 16))
        };
        let (mid, edge, past, _) = read(&[fire(20.0)], &mut map);
        assert!(mid > 0.9 && edge > 0.0 && edge < mid && past == 0.0, "{mid} {edge} {past}");
        let (_, _, _, cliff) = read(&[fire(50.0)], &mut map);
        assert_eq!(cliff, 0.0, "not on the cliff over it");
        let (two, _, _, _) = read(&[fire(20.0), fire(20.0)], &mut map);
        assert!(two > 1.8, "pools add: {two}");
    }

    /// A half float's value (enough for the test: normal numbers and zero).
    fn f16(b: u16) -> f32 {
        let (e, m) = ((b >> 10) & 31, (b & 1023) as f32);
        if e == 0 {
            0.0
        } else {
            (1.0 + m / 1024.0) * 2f32.powi(e as i32 - 15)
        }
    }
}
