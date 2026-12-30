//! Растеризатор для игры. На GPU остаются цвет и глубина неподвижной
//! части сцены. Когда гость замер, в каждом кадре передаём только
//! геометрию стакана, пузырьков и струи. Драйвер живёт в потоке игры.
//! GPUI забирает готовый BGRA и по-прежнему управляет синхронизацией.
use super::{
    guest,
    render::{self, H},
    sim::Glass,
};
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};
use wgpu as w;

#[cfg(test)]
mod bench;
mod room;

const COLOR: w::TextureFormat = w::TextureFormat::Bgra8Unorm;
const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;

// Проекция и физика одинаковы для двух рендереров. z ближе к зрителю
// при большем значении, альфа от 0 до 1, цвета в диапазоне 0..255.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Vertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
    pub data: [f32; 4],
}
#[derive(Default)]
pub(super) struct Frame {
    pub pose: Option<guest::Pose>,
    pub invalidate: bool,
    pub rebuild: bool,
    pub base: Vec<Vertex>,
    pub draw: Vec<Vertex>,
    pub params: [f32; 4],
}

struct Pipelines {
    geometry: w::BindGroupLayout,
    solid: w::RenderPipeline,
    translucent: w::RenderPipeline,
    finish: w::RenderPipeline,
    screen: w::Buffer,
    params: w::Buffer,
    sampler: w::Sampler,
}

impl Pipelines {
    fn new(device: &w::Device) -> Self {
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Soda materials"),
            source: w::ShaderSource::Wgsl(
                concat!(
                    include_str!("soda.wgsl"),
                    "\n",
                    include_str!("cup.wgsl"),
                    "\n",
                    include_str!("person.wgsl")
                )
                .into(),
            ),
        });
        let uniform = w::BindingType::Buffer {
            ty: w::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let entry = |binding, ty| w::BindGroupLayoutEntry {
            binding,
            ty,
            visibility: w::ShaderStages::VERTEX_FRAGMENT,
            count: None,
        };
        let geometry = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("Soda lighting"),
            entries: &[
                entry(0, uniform),
                entry(1, uniform),
                entry(
                    2,
                    w::BindingType::Texture {
                        sample_type: w::TextureSampleType::Float { filterable: true },
                        view_dimension: w::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(3, w::BindingType::Sampler(w::SamplerBindingType::Filtering)),
            ],
        });
        let layout = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: Some("Soda triangles"),
            bind_group_layouts: &[Some(&geometry)],
            ..Default::default()
        });
        let buffers = [Some(w::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: w::VertexStepMode::Vertex,
            attributes: &w::vertex_attr_array![0=>Float32x3,1=>Float32x4,2=>Float32x4],
        })];
        let pipeline = |mode: Option<bool>| {
            let triangles = mode.is_some();
            device.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some(match mode {
                    Some(true) => "Soda solid",
                    Some(false) => "Soda translucent",
                    None => "Soda lens",
                }),
                layout: triangles.then_some(&layout),
                vertex: w::VertexState {
                    module: &module,
                    entry_point: Some(if triangles { "project" } else { "full_screen" }),
                    buffers: if triangles { &buffers } else { &[] },
                    compilation_options: Default::default(),
                },
                primitive: Default::default(),
                depth_stencil: mode.map(|write| w::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(w::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
                fragment: Some(w::FragmentState {
                    module: &module,
                    entry_point: Some(if triangles { "material" } else { "lens" }),
                    targets: &[Some(w::ColorTargetState {
                        format: COLOR,
                        blend: triangles.then_some(w::BlendState::ALPHA_BLENDING),
                        write_mask: w::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
            })
        };
        let constants = || {
            device.create_buffer(&w::BufferDescriptor {
                label: Some("Soda constants"),
                size: 16,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            solid: pipeline(Some(true)),
            translucent: pipeline(Some(false)),
            finish: pipeline(None),
            screen: constants(),
            params: constants(),
            geometry,
            sampler: device.create_sampler(&w::SamplerDescriptor {
                min_filter: w::FilterMode::Linear,
                mag_filter: w::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }
}

struct Layer {
    texture: w::Texture,
    view: w::TextureView,
}
struct Targets {
    size: w::Extent3d,
    stride: u32,
    room: Layer,
    still: Layer,
    z_still: Layer,
    scene: Layer,
    z: Layer,
    output: Layer,
    to_base: w::BindGroup,
    to_scene: w::BindGroup,
    to_output: w::BindGroup,
    readback: w::Buffer,
}

impl Targets {
    fn new(device: &w::Device, p: &Pipelines, width: u32, scale: u32) -> Self {
        use w::TextureUsages as U;
        let size = w::Extent3d {
            width,
            height: H as u32,
            depth_or_array_layers: 1,
        };
        // SSAA сглаживает тонкие грани льда и губ. В память GPUI идёт
        // прежнее число пикселей, четыре выборки сводит сам шейдер камеры.
        let internal = w::Extent3d {
            width: width * scale,
            height: size.height * scale,
            ..size
        };
        let layer = |label, format, usage, size| {
            let texture = device.create_texture(&w::TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&Default::default());
            Layer { texture, view }
        };
        let room = layer(
            "Restaurant",
            COLOR,
            U::TEXTURE_BINDING | U::COPY_SRC | U::RENDER_ATTACHMENT,
            internal,
        );
        let source = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_DST;
        let still = layer("Static colour", COLOR, source | U::COPY_SRC, internal);
        let z_still = layer(
            "Static depth",
            DEPTH,
            U::RENDER_ATTACHMENT | U::COPY_SRC,
            internal,
        );
        let scene = layer("Drink", COLOR, source, internal);
        let z = layer("Drink depth", DEPTH, source, internal);
        let output = layer("Lens", COLOR, U::RENDER_ATTACHMENT | U::COPY_SRC, size);
        let group = |src: &Layer, post: bool| {
            let mut entries = vec![
                w::BindGroupEntry {
                    binding: 0,
                    resource: p.screen.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 2,
                    resource: w::BindingResource::TextureView(&src.view),
                },
                w::BindGroupEntry {
                    binding: 3,
                    resource: w::BindingResource::Sampler(&p.sampler),
                },
            ];
            let lens;
            let layout = if post {
                entries.push(w::BindGroupEntry {
                    binding: 4,
                    resource: w::BindingResource::TextureView(&z.view),
                });
                lens = p.finish.get_bind_group_layout(0);
                &lens
            } else {
                entries.push(w::BindGroupEntry {
                    binding: 1,
                    resource: p.params.as_entire_binding(),
                });
                &p.geometry
            };
            device.create_bind_group(&w::BindGroupDescriptor {
                label: Some("Soda input"),
                layout,
                entries: &entries,
            })
        };
        let to_base = group(&room, false);
        let to_scene = group(&still, false);
        let to_output = group(&scene, true);
        // Для копирования текстуры wgpu требует выравнивание каждой строки.
        let align = w::COPY_BYTES_PER_ROW_ALIGNMENT;
        let stride = (width * 4).next_multiple_of(align);
        let readback = device.create_buffer(&w::BufferDescriptor {
            label: Some("GPUI frame"),
            size: stride as u64 * H as u64,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            size,
            stride,
            room,
            still,
            z_still,
            scene,
            z,
            output,
            to_base,
            to_scene,
            to_output,
            readback,
        }
    }
}

/// Выделенные буферы растут только при усложнении сцены. Переиспользуем их
/// при поворотах камеры и не отправляем голову повторно при движении руки.
#[derive(Default)]
struct Stream(Option<w::Buffer>);
impl Stream {
    fn upload(&mut self, device: &w::Device, queue: &w::Queue, vertices: &[Vertex]) {
        if vertices.is_empty() {
            return;
        }
        let bytes = bytemuck::cast_slice(vertices);
        let len = bytes.len() as u64;
        if self.0.as_ref().is_none_or(|b| b.size() < len) {
            self.0 = Some(device.create_buffer(&w::BufferDescriptor {
                label: Some("Soda mesh"),
                size: len.next_power_of_two(),
                usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(self.0.as_ref().unwrap(), 0, bytes);
    }

    fn draw(&self, pass: &mut w::RenderPass<'_>, p: &Pipelines, vertices: &[Vertex]) {
        if vertices.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, self.0.as_ref().unwrap().slice(..));
        // Группируем соседние треугольники с одинаковым режимом записи
        // глубины, сохраняя порядок прозрачных слоёв стекла и жидкости.
        let mut start = 0;
        let mut solid = None;
        for (i, tri) in vertices.chunks_exact(3).enumerate() {
            let write = tri.iter().all(|v| v.color[3] >= 0.985);
            if solid != Some(write) {
                let end = i as u32 * 3;
                if end > start {
                    pass.draw(start..end, 0..1);
                }
                pass.set_pipeline(if write { &p.solid } else { &p.translucent });
                solid = Some(write);
                start = end;
            }
        }
        pass.draw(start..vertices.len() as u32, 0..1);
    }
}

impl Targets {
    fn draw(
        &self,
        encoder: &mut w::CommandEncoder,
        p: &Pipelines,
        stream: &Stream,
        vertices: &[Vertex],
        base: bool,
    ) {
        let (src, dst, z, group) = if base {
            (&self.room, &self.still, &self.z_still, &self.to_base)
        } else {
            encoder.copy_texture_to_texture(
                self.z_still.texture.as_image_copy(),
                self.z.texture.as_image_copy(),
                self.scene.texture.size(),
            );
            (&self.still, &self.scene, &self.z, &self.to_scene)
        };
        encoder.copy_texture_to_texture(
            src.texture.as_image_copy(),
            dst.texture.as_image_copy(),
            self.scene.texture.size(),
        );
        let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
            label: Some("Soda geometry"),
            color_attachments: &[Some(w::RenderPassColorAttachment {
                view: &dst.view,
                depth_slice: None,
                resolve_target: None,
                ops: w::Operations {
                    load: w::LoadOp::Load,
                    store: w::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                view: &z.view,
                depth_ops: Some(w::Operations {
                    load: if base {
                        w::LoadOp::Clear(0.)
                    } else {
                        w::LoadOp::Load
                    },
                    store: w::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, group, &[]);
        stream.draw(&mut pass, p, vertices);
    }

    fn finish(&self, encoder: &mut w::CommandEncoder, p: &Pipelines) {
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("Soda camera"),
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &self.output.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::BLACK),
                        store: w::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&p.finish);
            pass.set_bind_group(0, &self.to_output, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            self.output.texture.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: None,
                },
            },
            self.size,
        );
    }

    fn pixels(&self, device: &w::Device) -> Result<Vec<u8>, String> {
        // Один кадр в работе. Изъятие пикселей с GPU не блокирует ввод,
        // во время ожидания интерфейс обновляет следующее состояние мира.
        let (tx, rx) = mpsc::sync_channel(1);
        let slice = self.readback.slice(..);
        slice.map_async(w::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(w::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(5)),
            })
            .map_err(|e| e.to_string())?;
        rx.try_recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let row = self.size.width as usize * 4;
        let mut pixels = Vec::with_capacity(row * H);
        {
            let view = slice.get_mapped_range().map_err(|e| e.to_string())?;
            for bytes in view.chunks_exact(self.stride as usize) {
                pixels.extend_from_slice(&bytes[..row]);
            }
        }
        self.readback.unmap();
        Ok(pixels)
    }
}

pub(super) struct Gpu {
    pub name: String,
    pub supersample: bool,
    device: w::Device,
    queue: w::Queue,
    errors: mpsc::Receiver<String>,
    pipelines: Pipelines,
    room: room::Room,
    camera: Option<(f32, f32, bool)>,
    targets: Option<Targets>,
    base: Stream,
    draw: Stream,
    frame: Frame,
    last_view: Option<u8>,
}
impl Gpu {
    pub fn new() -> Result<Self, String> {
        let instance = w::Instance::new(w::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
            power_preference: w::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        if info.device_type == w::DeviceType::Cpu {
            return Err("software adapter".into());
        }
        let name = format!("{} ({:?})", info.name, info.backend);
        let (device, queue) = pollster::block_on(adapter.request_device(&w::DeviceDescriptor {
            label: Some("teleGaz Soda"),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let (tx, errors) = mpsc::channel();
        let lost = tx.clone();
        device.set_device_lost_callback(move |_, msg| {
            let _ = lost.send(msg);
        });
        device.on_uncaptured_error(Arc::new(move |e: w::Error| {
            let _ = tx.send(e.to_string());
        }));
        let pipelines = Pipelines::new(&device);
        if let Ok(e) = errors.try_recv() {
            return Err(e);
        }
        let room = room::Room::new(&device, &queue);
        if let Ok(e) = errors.try_recv() {
            return Err(e);
        }
        Ok(Self {
            name,
            supersample: false,
            device,
            queue,
            errors,
            pipelines,
            room,
            camera: None,
            targets: None,
            base: Stream::default(),
            draw: Stream::default(),
            frame: Frame::default(),
            last_view: None,
        })
    }

    pub fn render(&mut self, g: &Glass, width: usize) -> Result<Vec<u8>, String> {
        if let Ok(e) = self.errors.try_recv() {
            return Err(e);
        }
        let serving = g.serving > 0.;
        let view = if !serving {
            0
        } else if g.manual {
            2
        } else {
            1
        };
        let scale = if self.supersample { 2 } else { 1 };
        let resized = self.targets.as_ref().is_none_or(|t| {
            t.size.width != width as u32 || t.scene.texture.height() != H as u32 * scale
        });
        if resized {
            self.targets = Some(Targets::new(
                &self.device,
                &self.pipelines,
                width as u32,
                scale,
            ));
        }
        let targets = self.targets.as_ref().unwrap();
        let camera = match view {
            0 => (g.yaw, g.pitch, true),
            1 => (g.guest_view, 0.12, false),
            _ => (g.look, 0.12, false),
        };
        let new_room = resized || self.camera != Some(camera);
        let frame = &mut self.frame;
        frame.invalidate = new_room || self.last_view != Some(view);
        frame.rebuild = frame.invalidate;
        frame.params = [0.; 4];
        frame.base.clear();
        frame.draw.clear();
        if serving {
            guest::gpu_frame(g, width, frame)
        } else {
            render::gpu_frame(g, width, frame)
        }
        self.last_view = Some(view);
        let p = &self.pipelines;
        let screen = [width as f32, H as f32, g.time, view as f32];
        self.queue
            .write_buffer(&p.screen, 0, bytemuck::bytes_of(&screen));
        self.queue
            .write_buffer(&p.params, 0, bytemuck::bytes_of(&frame.params));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if new_room {
            let (yaw, pitch, bar) = camera;
            self.room.paint(
                &self.queue,
                &mut encoder,
                &targets.room.view,
                width as u32,
                scale,
                yaw,
                pitch,
                bar,
            );
            self.camera = Some(camera);
        }
        if frame.rebuild || frame.invalidate {
            self.base.upload(&self.device, &self.queue, &frame.base);
            targets.draw(&mut encoder, p, &self.base, &frame.base, true);
        }
        self.draw.upload(&self.device, &self.queue, &frame.draw);
        targets.draw(&mut encoder, p, &self.draw, &frame.draw, false);
        targets.finish(&mut encoder, p);
        if let Ok(e) = self.errors.try_recv() {
            return Err(e);
        }
        self.queue.submit([encoder.finish()]);
        if let Ok(e) = self.errors.try_recv() {
            return Err(e);
        }
        let pixels = targets.pixels(&self.device)?;
        if let Ok(e) = self.errors.try_recv() {
            return Err(e);
        }
        Ok(pixels)
    }
}

/// Для сравнения и диагностики можно выбрать CPU до запуска.
/// При потере устройства переключаемся один раз, без цикла инициализаций.
pub(super) fn start() -> Option<Gpu> {
    if std::env::var("TELEGAZ_SODA_RENDERER").is_ok_and(|v| v.eq_ignore_ascii_case("cpu")) {
        return None;
    }
    match std::panic::catch_unwind(Gpu::new) {
        Ok(Ok(gpu)) => {
            eprintln!("Soda GPU: {}", gpu.name);
            Some(gpu)
        }
        Ok(Err(err)) => {
            eprintln!("Soda CPU: {err}");
            None
        }
        Err(_) => {
            eprintln!("Soda CPU: GPU initialization failed");
            None
        }
    }
}
pub(super) fn try_render(gpu: &mut Option<Gpu>, glass: &Glass, width: usize) -> Option<Vec<u8>> {
    let renderer = gpu.as_mut()?;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        renderer.render(glass, width)
    })) {
        Ok(Ok(bytes)) => return Some(bytes),
        Ok(Err(err)) => eprintln!("Soda CPU: {err}"),
        Err(_) => eprintln!("Soda CPU: GPU render failed"),
    }
    *gpu = None;
    None
}
