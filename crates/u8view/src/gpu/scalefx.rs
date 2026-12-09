//! ScaleFX on the GPU (`scalefx.wgsl`): its five passes, made once, and their targets, made for
//! the picture's size. Passes 0 to 3 work at the picture's size in half floats; pass 4 draws it
//! three times the size, in the picture's own format.

const SCALEFX: &str = include_str!("../scalefx.wgsl");
const WORK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The shader with `srgb` set: the picture's texture reads back linear and its colours are
/// encoded again for the metric.
pub(super) fn source(srgb: bool) -> String {
    SCALEFX.replace("const SRGB: bool = false;", &format!("const SRGB: bool = {srgb};"))
}

/// What the passes read, and the five.
pub(super) struct Kit {
    layout: wgpu::BindGroupLayout,
    pipes: Vec<wgpu::RenderPipeline>,
}

impl Kit {
    /// For pictures (and the result) in `format`.
    pub(super) fn new(d: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scalefx"),
            source: wgpu::ShaderSource::Wgsl(source(format.is_srgb()).into()),
        });
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout =
            d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[tex(0), tex(1)] });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipes = (0..5)
            .map(|i| {
                d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&pl),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(["p0", "p1", "p2", "p3", "p4"][i]),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: if i < 4 { WORK } else { format },
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();
        Self { layout, pipes }
    }
}

/// The passes' targets and what each reads, for one picture of one size.
pub(super) struct Passes {
    pub(super) size: (u32, u32),
    targets: Vec<wgpu::TextureView>,
    binds: Vec<wgpu::BindGroup>,
    /// The result, three times the size.
    pub(super) out: wgpu::Texture,
}

impl Passes {
    /// For `picture` (`w`×`h`, in the kit's `format`).
    pub(super) fn new(d: &wgpu::Device, kit: &Kit, picture: &wgpu::Texture, format: wgpu::TextureFormat) -> Self {
        let (w, h) = (picture.width(), picture.height());
        let texture = |w, h, format, extra| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT | extra,
                view_formats: &[],
            })
        };
        let none = wgpu::TextureUsages::empty();
        let mut targets: Vec<_> = (0..4).map(|_| texture(w, h, WORK, none).create_view(&Default::default())).collect();
        // (Copied out too: the tests read it back.)
        let out = texture(w * 3, h * 3, format, wgpu::TextureUsages::COPY_SRC);
        let pic = picture.create_view(&Default::default());
        // What each pass reads: its input, and an earlier result (pass 2: pass 0's; pass 4: the
        // picture itself).
        let reads = [
            (&pic, &pic),
            (&targets[0], &targets[0]),
            (&targets[1], &targets[0]),
            (&targets[2], &targets[2]),
            (&targets[3], &pic),
        ];
        let binds = reads
            .iter()
            .map(|(a, b)| {
                d.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &kit.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(a) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(b) },
                    ],
                })
            })
            .collect();
        targets.push(out.create_view(&Default::default()));
        Self { size: (w, h), targets, binds, out }
    }

    /// The five passes, into `enc`.
    pub(super) fn run(&self, kit: &Kit, enc: &mut wgpu::CommandEncoder) {
        for ((pipe, bind), target) in kit.pipes.iter().zip(&self.binds).zip(&self.targets) {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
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
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, bind, &[]);
            rp.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ScaleFX on a GPU without a window (none to be had: passes): a slope of pixel art comes back
    /// three times the size, smoothed (not just bigger), and only in the picture's own colours.
    #[test]
    fn scalefx_smooths_a_slope_in_its_own_colours() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return };
        let Ok((d, q)) = pollster::block_on(adapter.request_device(&Default::default())) else { return };
        // A dark staircase going up to the right on light ground, a red dot away from it.
        let (w, h) = (12u32, 12u32);
        let (dark, light, red) = ([20u8, 20, 30, 255], [230u8, 220, 200, 255], [200u8, 30, 30, 255]);
        let px: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                if (x, y) == (2, 2) {
                    red
                } else if x + y >= 12 {
                    dark
                } else {
                    light
                }
            })
            .collect();
        // (Both kinds of texture the screen may want: plain, and sRGB-encoded.)
        for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
            let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
            let pic = d.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            q.write_texture(
                pic.as_image_copy(),
                &px,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                size,
            );
            let kit = Kit::new(&d, format);
            let passes = Passes::new(&d, &kit, &pic, format);
            let (ow, oh) = (w * 3, h * 3);
            let row = (ow * 4).div_ceil(256) * 256;
            let buf = d.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (row * oh) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = d.create_command_encoder(&Default::default());
            passes.run(&kit, &mut enc);
            enc.copy_texture_to_buffer(
                passes.out.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: Some(oh),
                    },
                },
                wgpu::Extent3d { width: ow, height: oh, depth_or_array_layers: 1 },
            );
            q.submit([enc.finish()]);
            buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let data = buf.slice(..).get_mapped_range().unwrap().to_vec();
            let at = |x: u32, y: u32| -> [u8; 4] { data[(y * row + x * 4) as usize..][..4].try_into().unwrap() };
            let out: Vec<[u8; 4]> = (0..oh).flat_map(|y| (0..ow).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect();
            assert!(out.iter().all(|c| [dark, light, red].contains(c)), "{format:?}: only the picture's colours");
            // Bigger plainly, the staircase would be whole 3×3 blocks; smoothed, the light corner
            // pixel by each step's edge goes dark (or the dark one light).
            let plain = |x: u32, y: u32| if x / 3 + y / 3 >= 12 { dark } else { light };
            let changed = (0..oh)
                .flat_map(|y| (0..ow).map(move |x| (x, y)))
                .filter(|&(x, y)| (x / 3, y / 3) != (2, 2) && at(x, y) != plain(x, y))
                .count();
            assert!(changed >= 11, "{format:?}: the steps smoothed: {changed} thirds changed");
            // The lone red dot stays a whole red block (nothing to follow).
            assert!((6..9).all(|x| (6..9).all(|y| at(x, y) == red)), "{format:?}: the dot kept");
        }
    }
}
