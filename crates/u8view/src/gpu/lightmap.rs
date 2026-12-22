//! Enhanced lighting's light map (`lightmap.wgsl`): every light painted into it each frame as a
//! soft round pool (added up where they overlap), so any number of lights costs only the ground
//! they cover; the presenter reads it once per pixel.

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
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    lights: wgpu::Buffer,
    pub(super) format: wgpu::TextureFormat,
}

impl LightMap {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });
        Self { pipeline, ubuf, bind, lights: lights_buffer(device, 64), format }
    }

    /// Paint `lights` (the pool's middle and radius in world-frame pixels, then colour: see
    /// `u8view::draw`) into `out`, `size` big, cleared first.
    pub(super) fn paint(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        out: &wgpu::Texture,
        size: (u32, u32),
        lights: &[[f32; 8]],
    ) {
        let bytes = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let need = lights.len() as u64 * STRIDE;
        if need > self.lights.size() {
            self.lights = lights_buffer(device, lights.len().next_power_of_two());
        }
        if need > 0 {
            queue.write_buffer(&self.lights, 0, &bytes(lights.as_flattened()));
        }
        queue.write_buffer(&self.ubuf, 0, &bytes(&[size.0 as f32, size.1 as f32, 0.0, 0.0]));
        let target = out.create_view(&Default::default());
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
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
        if need > 0 {
            rp.set_pipeline(&self.pipeline);
            rp.set_bind_group(0, &self.bind, &[]);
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

/// Each pixel's glow (see `u8render::Painter::glow`), `w`×`h` (or the overlay's blank one).
pub(super) fn glow_texture(device: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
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
    /// On a real GPU (skipped without one): the light map is the first enhanced lighting's sum,
    /// pixel for pixel: each light a pool (1 − d² / r²)² of its colour round its middle, nothing
    /// past its radius, overlapping pools added up.
    #[test]
    fn the_map_is_the_first_filters_pools() {
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = pollster::block_on(inst.request_adapter(&Default::default())) else { return };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let format = super::format(&adapter);
        if format != wgpu::TextureFormat::Rgba16Float {
            return; // (the test reads half floats back)
        }
        let (w, h) = (96u32, 64u32);
        let out = super::texture(&device, w, h, format);
        let mut map = super::LightMap::new(&device, format);
        let lights = [[30.0, 30.0, 25.0, 0.0, 1.0, 0.5, 0.25, 0.0], [50.0, 34.0, 18.0, 0.0, 0.2, 0.4, 0.9, 0.0]];
        let mut enc = device.create_command_encoder(&Default::default());
        map.paint(&device, &queue, &mut enc, &out, (w, h), &lights);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (w * h * 8) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &out,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 8), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let v = buf.slice(..).get_mapped_range().unwrap();
        let mut worst = 0f32;
        for (y, x, k) in (0..h).flat_map(|y| (0..w).flat_map(move |x| (0..3).map(move |k| (y, x, k)))) {
            let o = ((y * w + x) * 8 + k * 2) as usize;
            let got = f16(u16::from_le_bytes([v[o], v[o + 1]]));
            let want: f32 = (lights.iter())
                .map(|l| {
                    let (dx, dy) = (x as f32 + 0.5 - l[0], y as f32 + 0.5 - l[1]);
                    let f = 1.0 - (dx * dx + dy * dy) / (l[2] * l[2]);
                    if f > 0.0 {
                        l[4 + k as usize] * f * f
                    } else {
                        0.0
                    }
                })
                .sum();
            worst = worst.max((got - want).abs());
        }
        assert!(worst < 0.004, "worst difference {worst}");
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
