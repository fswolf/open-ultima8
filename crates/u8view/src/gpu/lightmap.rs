//! Enhanced lighting's light map (`lightmap.wgsl`): every light painted into it each frame
//! (added up where they overlap), each pixel lit by its world point's distance from the light
//! and only if it faces it, so any number of lights costs only the ground they cover; the
//! presenter reads it once per pixel.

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

/// A light's three rows (see `lightmap.wgsl`'s `V`): 12 floats.
const STRIDE: u64 = 48;

/// The boxes' texture is this many texels wide (two a box).
const BOX_W: u32 = 2048;

pub(super) struct LightMap {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    ubuf: wgpu::Buffer,
    lights: wgpu::Buffer,
    pub(super) format: wgpu::TextureFormat,
    /// The boxes of the things drawn, as many rows as they've needed.
    boxes: wgpu::Texture,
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
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, texture(wgpu::TextureSampleType::Uint)),
                entry(
                    1,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(2, texture(wgpu::TextureSampleType::Float { filterable: false })),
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
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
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
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let boxes = boxes_texture(device, 1);
        Self { pipeline, layout, ubuf, lights: lights_buffer(device, 64), format, boxes }
    }

    /// Paint `lights` (world x, y, z, pool radius, colour, a wall's face: see `u8view::draw`) into `out` (`size`
    /// big, cleared first) over the world frame whose pixels' `ids` index `boxes` (see
    /// `u8render::Painter`), drawn with its top left at game-screen `cam`, `scale` canvas pixels
    /// to a game pixel.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        (out, ids): (&wgpu::Texture, &wgpu::Texture),
        size: (u32, u32),
        (cam, scale): ((f32, f32), f32),
        lights: &[[f32; 12]],
        boxes: &[[f32; 8]],
    ) {
        let bytes = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let need = lights.len() as u64 * STRIDE;
        if need > self.lights.size() {
            self.lights = lights_buffer(device, lights.len().next_power_of_two());
        }
        if need > 0 {
            queue.write_buffer(&self.lights, 0, &bytes(lights.as_flattened()));
        }
        let u = [size.0 as f32, size.1 as f32, cam.0, cam.1, scale, 0.0, 0.0, 0.0];
        queue.write_buffer(&self.ubuf, 0, &bytes(&u));
        // The boxes, whole rows of them.
        let rows = (boxes.len() as u32 * 2).div_ceil(BOX_W).max(1);
        if rows > self.boxes.height() {
            self.boxes = boxes_texture(device, rows.next_power_of_two());
        }
        let mut data = bytes(boxes.as_flattened());
        data.resize((rows * BOX_W * 16) as usize, 0);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.boxes,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(BOX_W * 16), rows_per_image: Some(rows) },
            wgpu::Extent3d { width: BOX_W, height: rows, depth_or_array_layers: 1 },
        );
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let (ids, boxes_view) = (view(ids), view(&self.boxes));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&ids) },
                wgpu::BindGroupEntry { binding: 1, resource: self.ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&boxes_view) },
            ],
        });
        let target = view(out);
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
            rp.set_bind_group(0, &bind, &[]);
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

/// Each pixel's id (see `u8render::Painter::ids`), `w`×`h` (or the overlay's blank one).
pub(super) fn ids_texture(device: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn boxes_texture(device: &wgpu::Device, rows: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: BOX_W, height: rows, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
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
    /// On a real GPU (skipped without one), over a floor at height 48 (left) and a roof at 100
    /// (right): a light 12 over the floor lights it round itself on the screen, fading, and
    /// nothing past its radius; two add up; a light under the roof doesn't light its top, one
    /// above it does; nor what's behind a wall it's against, nor what's far off in the world
    /// though it shows near; what glows by itself is left alone.
    #[test]
    fn lights_light_what_they_reach_and_face() {
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = pollster::block_on(inst.request_adapter(&Default::default())) else { return };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let format = super::format(&adapter);
        if format != wgpu::TextureFormat::Rgba16Float {
            return; // (the test reads half floats back)
        }
        let (w, h) = (64u32, 32u32);
        let ids: Vec<u32> = (0..w * h)
            .map(|i| {
                if i % w >= 48 {
                    2
                } else if i % w == 0 {
                    1 | 1 << 31
                } else {
                    1
                }
            })
            .collect();
        let boxes =
            [[0.0, 0.0, 48.0, 0.0, 4000.0, 4000.0, 48.0, 0.0], [0.0, 0.0, 100.0, 0.0, 4000.0, 4000.0, 100.0, 0.0]];
        let ids_tex = super::ids_texture(&device, w, h);
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let at = |t| wgpu::TexelCopyTextureInfo {
            texture: t,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        };
        let id_bytes: Vec<u8> = ids.iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_texture(
            at(&ids_tex),
            &id_bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            size,
        );
        let out = super::texture(&device, w, h, format);
        let mut map = super::LightMap::new(&device, format);
        // A light at (2000, 2000, 60), 12 over the floor: game-screen (0, 440), pixel (20, 16)
        // with this camera (the floor there is 66 off in the world).
        let cam = (-20.0, 424.0);
        let light = |z: f32, reach: f32| [2000.0, 2000.0, z, reach, 1.0, 0.5, 0.25, 0.0, 0.0, 0.0, -1e9, 0.0];
        let read = |lights: &[[f32; 12]], map: &mut super::LightMap| {
            let mut enc = device.create_command_encoder(&Default::default());
            map.paint(&device, &queue, &mut enc, (&out, &ids_tex), (w, h), (cam, 1.0), lights, &boxes);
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
            [red(20, 16), red(26, 16), red(41, 16), red(56, 16), red(0, 16)]
        };
        let [mid, edge, past, _, glow] = read(&[light(60.0, 20.0)], &mut map);
        assert!(mid > 0.8 && edge > 0.0 && edge < mid && past == 0.0, "{mid} {edge} {past}");
        assert_eq!(glow, 0.0, "what glows is left as drawn");
        let [two, ..] = read(&[light(60.0, 20.0), light(60.0, 20.0)], &mut map);
        assert!((two - 2.0 * mid).abs() < 0.01, "lights add: {two} {mid}");
        let [_, _, _, under, _] = read(&[light(60.0, 80.0)], &mut map);
        assert_eq!(under, 0.0, "a roof's top isn't lit from under it");
        let [_, _, _, over, _] = read(&[light(130.0, 80.0)], &mut map);
        assert!(over > 0.0, "but from over it");
        let mut behind = light(60.0, 20.0);
        behind[8..11].copy_from_slice(&[1.0, 0.0, 2100.0]);
        let [walled, ..] = read(&[behind], &mut map);
        assert_eq!(walled, 0.0, "not through the wall it's against");
        let [near_far, ..] = read(&[light(60.0, 15.0)], &mut map);
        assert_eq!(near_far, 0.0, "the floor under the pool's middle is 66 off: past 4 × 15");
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
