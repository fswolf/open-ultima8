//! The wgpu presenter: the world's frame drawn to fill the window at any zoom — crisp texels
//! with smoothed edges, plain sampling, xBR edge smoothing or a CRT's scanlines, all worked out
//! per screen pixel on the GPU (`shader.wgsl`) — and the windows and menus over it at their own
//! scale.
use anyhow::{anyhow, Result};
use std::sync::Arc;
use winit::{event_loop::ActiveEventLoop, window::Window};

mod lightmap;
mod scalefx;

/// The uniform block's size (see `U` in the shader).
const UNIFORMS: usize = 112;

const SHADER: &str = include_str!("shader.wgsl");

/// How a layer's texels become screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Bilinear (soft).
    Plain = 0,
    /// Crisp texels whatever the zoom; only their edges blend (sharp bilinear).
    Sharp = 1,
    /// Edges found and smoothed per screen pixel (xBR), at any zoom.
    Xbr = 2,
    /// Scanlines and a shadow mask, as on a CRT.
    Crt = 3,
    /// ScaleFX (`scalefx.wgsl`): the picture made three times the size, its edges followed, then
    /// shown sharp.
    ScaleFx = 4,
}

/// Where a layer's texture goes on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// Texels per screen pixel, and the texel at the screen's top-left.
    pub k: f32,
    pub off: (f32, f32),
    pub filter: Filter,
}

/// Enhanced lighting over the world: how bright it is away from any light (1: as drawn), and
/// its lights in the world frame's pixels (x, y, reach, then colour times strength, then how
/// high it stands in the world, bottom and top), as many as there are.
#[derive(Clone, Copy, Debug)]
pub struct Lit<'a> {
    pub ambient: f32,
    pub lights: &'a [[f32; 8]],
}

/// The world, and the windows and menus over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    World = 0,
    Overlay = 1,
}

struct Tex {
    tex: wgpu::Texture,
    w: u32,
    h: u32,
    bind: wgpu::BindGroup,
}

/// ScaleFX's passes over the world's picture, and their result bound to be shown in its place.
struct Fx {
    passes: scalefx::Passes,
    out: Tex,
}

pub struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// Bilinear (the filters that want hard texels make them themselves).
    sampler: wgpu::Sampler,
    /// Per layer: its uniforms and texture.
    ubufs: [wgpu::Buffer; 2],
    texs: [Option<Tex>; 2],
    /// ScaleFX's passes (made once it's first used: what they read, and the five), their targets,
    /// and whether the world's changed since they ran.
    fx_kit: Option<scalefx::Kit>,
    fx: Option<Fx>,
    fx_stale: bool,
    /// Enhanced lighting, the world texture's size: its pixel tags (see `u8render::light::tag`)
    /// and its light map, painted each frame; and a blank of each for the overlay.
    tags: Option<wgpu::Texture>,
    light: Option<wgpu::Texture>,
    blank: (wgpu::Texture, wgpu::Texture),
    light_map: lightmap::LightMap,
}

impl Gpu {
    pub async fn new(el: &ActiveEventLoop, win: Arc<Window>) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(
            el.owned_display_handle(),
        )));
        let surface = instance.create_surface(win.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })
            .await?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await?;
        let sz = win.inner_size();
        let mut config = surface
            .get_default_config(&adapter, sz.width.max(1), sz.height.max(1))
            .ok_or_else(|| anyhow!("surface unsupported"))?;
        // Prefer a plain 8-bit format so palette bytes reach the screen untouched. HDR/float formats
        // are linear, which made everything look washed out; the texture format below compensates
        // when we can't avoid one.
        let caps = surface.get_capabilities(&adapter);
        use wgpu::TextureFormat as F;
        config.format = [F::Bgra8Unorm, F::Rgba8Unorm, F::Bgra8UnormSrgb, F::Rgba8UnormSrgb]
            .into_iter()
            .find(|f| caps.formats.contains(f))
            .unwrap_or(caps.formats[0]);
        let info = adapter.get_info();
        eprintln!("gpu: {} ({:?}), surface {:?} (offered {:?})", info.name, info.backend, config.format, caps.formats);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);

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
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(
                    3,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    4,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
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
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let ubuf = || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: UNIFORMS as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let ubufs = [ubuf(), ubuf()];
        let light_map = lightmap::LightMap::new(&device, lightmap::format(&adapter));
        let blank = (tag_texture(&device, 1, 1), lightmap::texture(&device, 1, 1, light_map.format));
        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            layout,
            sampler,
            ubufs,
            texs: [None, None],
            fx_kit: None,
            fx: None,
            fx_stale: true,
            tags: None,
            light: None,
            blank,
            light_map,
        })
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
    }

    /// The layers' textures' format: the surface's encoding, so palette colours pass through
    /// unchanged.
    fn tex_format(&self) -> wgpu::TextureFormat {
        if self.config.format.is_srgb() || self.config.format == wgpu::TextureFormat::Rgba16Float {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        }
    }

    /// ScaleFX's passes and targets for the world's picture as it is now (made again when its
    /// size changes).
    fn ready_fx(&mut self) {
        let Some(world) = &self.texs[0] else { return };
        if self.fx.as_ref().is_some_and(|f| f.passes.size == (world.w, world.h)) {
            return;
        }
        // (Three times too big for the GPU, a huge window at little zoom: plain sharp pixels.)
        let max = self.device.limits().max_texture_dimension_2d;
        if world.w * 3 > max || world.h * 3 > max {
            self.fx = None;
            return;
        }
        let format = self.tex_format();
        let kit = self.fx_kit.get_or_insert_with(|| scalefx::Kit::new(&self.device, format));
        let passes = scalefx::Passes::new(&self.device, kit, &world.tex, format);
        let bind = self.bind(&passes.out, 0);
        let out = Tex { tex: passes.out.clone(), w: world.w * 3, h: world.h * 3, bind };
        self.fx = Some(Fx { passes, out });
        self.fx_stale = true;
    }

    /// Layer `n`'s bind group: its picture `tex`, the sampler, its uniforms, and its tags and
    /// light map (the world's; blank for the overlay).
    fn bind(&self, tex: &wgpu::Texture, n: usize) -> wgpu::BindGroup {
        let view = tex.create_view(&Default::default());
        let tags = self.tags.as_ref().filter(|_| n == 0).unwrap_or(&self.blank.0).create_view(&Default::default());
        let light = self.light.as_ref().filter(|_| n == 0).unwrap_or(&self.blank.1).create_view(&Default::default());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.ubufs[n].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&tags) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&light) },
            ],
        })
    }

    /// The world's pixel tags (one byte each, the world texture's size; ignored otherwise).
    pub fn upload_tags(&mut self, tags: &[u8]) {
        let (Some(t), Some(w)) = (&self.tags, &self.texs[0]) else { return };
        if tags.len() != (w.w * w.h) as usize {
            return;
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: t,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            tags,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w.w), rows_per_image: Some(w.h) },
            wgpu::Extent3d { width: w.w, height: w.h, depth_or_array_layers: 1 },
        );
    }

    /// The layer's pixels (premultiplied RGBA, `w`×`h`).
    pub fn upload(&mut self, layer: Layer, rgba: &[u8], w: u32, h: u32) {
        let max = self.device.limits().max_texture_dimension_2d;
        if w == 0 || h == 0 || w > max || h > max || rgba.len() != (w * h * 4) as usize {
            eprintln!("skipping upload: {w}x{h} (max {max}, {} bytes)", rgba.len());
            return;
        }
        let n = layer as usize;
        self.fx_stale |= layer == Layer::World;
        if self.texs[n].as_ref().is_none_or(|t| (t.w, t.h) != (w, h)) {
            let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.tex_format(),
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            if layer == Layer::World {
                let tags = tag_texture(&self.device, w, h);
                self.light_map.read(&self.device, &tags);
                (self.tags, self.light) =
                    (Some(tags), Some(lightmap::texture(&self.device, w, h, self.light_map.format)));
            }
            let bind = self.bind(&tex, n);
            self.texs[n] = Some(Tex { tex, w, h, bind });
        }
        let Some(t) = &self.texs[n] else { return };
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &t.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    /// Show the world with the overlay over it, each placed as given (None: not shown). `gamma` below 1 brightens,
    /// above 1 darkens; `linearize` undoes an unwanted sRGB encode by the display; `fade` is
    /// the game's colour matrix (rows of r, g, b weights and a constant); `inverted` how far the
    /// screen has turned upside down (0 upright, 0x8000 over: see `u8engine::fade::Inverter`).
    /// `lit`: the world's enhanced lighting.
    pub fn present(
        &mut self,
        places: [Option<Place>; 2],
        gamma: f32,
        linearize: bool,
        fade: [f32; 12],
        inverted: u16,
        lit: Lit,
    ) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let mut fx = places[0].is_some_and(|p| p.filter == Filter::ScaleFx);
        if fx {
            self.ready_fx();
            fx = self.fx.is_some();
        } else if places[0].is_some() {
            self.fx = None; // (its targets let go: another look chosen)
        }
        for (n, p) in places.iter().enumerate() {
            let (Some(t), Some(p)) = (&self.texs[n], p) else { continue };
            // (ScaleFX's picture is three times the size, shown sharp.)
            let (t, p) = match (&self.fx, fx && n == 0) {
                (Some(f), true) => {
                    (&f.out, Place { k: p.k * 3.0, off: (p.off.0 * 3.0, p.off.1 * 3.0), filter: Filter::Sharp })
                }
                _ if p.filter == Filter::ScaleFx => (t, Place { filter: Filter::Sharp, ..*p }),
                _ => (t, *p),
            };
            let head =
                [p.k, p.filter as u8 as f32, gamma, linearize as u8 as f32, p.off.0, p.off.1, t.w as f32, t.h as f32];
            let mut u = [0u8; UNIFORMS];
            let tail = [inverted as f32, self.config.height as f32, 0.0, 0.0];
            // (ScaleFX's picture is three times the world frame's size.)
            let world = n == 0;
            let light = [
                if world { lit.ambient } else { 1.0 },
                (world && !lit.lights.is_empty()) as u8 as f32,
                if fx && world { 3.0 } else { 1.0 },
                0.0,
            ];
            for (k, v) in head.iter().chain(fade.iter()).chain(tail.iter()).chain(light.iter()).copied().enumerate() {
                u[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            self.queue.write_buffer(&self.ubufs[n], 0, &u);
        }
        let view = frame.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        // (Only while lit: otherwise the presenter doesn't read it.)
        if let (Some(out), Some(w), false) = (&self.light, &self.texs[0], lit.lights.is_empty()) {
            self.light_map.paint(&self.device, &self.queue, &mut enc, out, (w.w, w.h), lit.lights);
        }
        if let (Some(f), Some(kit)) =
            (self.fx.as_ref().filter(|_| fx && std::mem::take(&mut self.fx_stale)), &self.fx_kit)
        {
            f.passes.run(kit, &mut enc);
        }
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&self.pipeline);
            for (n, (t, _)) in
                self.texs.iter().zip(places).enumerate().filter_map(|(n, (t, p))| Some((n, t.as_ref().zip(p)?)))
            {
                let bind = match &self.fx {
                    Some(f) if fx && n == 0 => &f.out.bind,
                    _ => &t.bind,
                };
                rp.set_bind_group(0, bind, &[]);
                rp.draw(0..3, 0..1);
            }
        }
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
    }
}

/// A texture of pixel tags, `w`×`h`, one byte each.
pub(super) fn tag_texture(device: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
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

#[cfg(test)]
mod tests {
    /// The shaders parse, validate and become each system's own: SPIR-V (Vulkan: Linux, Windows),
    /// MSL (Metal: macOS) and HLSL (Direct3D 12: Windows). wgpu would only say so when the window
    /// opens.
    #[test]
    fn the_shaders_compile() {
        for src in
            [super::SHADER, super::lightmap::SHADER, &super::scalefx::source(false), &super::scalefx::source(true)]
        {
            let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
            let info =
                naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("{e:?}"));
            naga::back::spv::write_vec(&module, &info, &Default::default(), None).expect("SPIR-V");
            let msl = naga::back::msl::Options::default();
            let pipe = naga::back::msl::PipelineOptions::default();
            naga::back::msl::write_string(&module, &info, &msl, &pipe).expect("MSL");
            let mut hlsl = String::new();
            let opts = naga::back::hlsl::Options::default();
            naga::back::hlsl::Writer::new(&mut hlsl, &opts, &Default::default())
                .write(&module, &info, None)
                .expect("HLSL");
        }
    }
}
