//! Ресторан — отдельный проход при повороте камеры или смене размера окна.
//! На GPU один раз загружаются шесть граней зала и бесшовная текстура дуба.
//! При дальнейшем вращении передаются только 48 байт параметров камеры.
use crate::soda::{render, restaurant};
use wgpu as w;

pub(super) struct Room {
    pipeline: w::RenderPipeline,
    bindings: w::BindGroup,
    camera: w::Buffer,
}

/// Грани зала запечены с полями и с собственной ориентацией осей.
/// Поэтому используем массив текстур и явный выбор грани в шейдере.
fn upload(
    device: &w::Device,
    queue: &w::Queue,
    side: u32,
    format: w::TextureFormat,
    layers: &[&[u8]],
) -> w::TextureView {
    let size = w::Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: layers.len() as u32,
    };
    let texture = device.create_texture(&w::TextureDescriptor {
        label: Some("Soda room material"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (layer, bytes) in layers.iter().enumerate() {
        queue.write_texture(
            w::TexelCopyTextureInfo {
                origin: w::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer as u32,
                },
                ..texture.as_image_copy()
            },
            bytes,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes.len() as u32 / side),
                rows_per_image: Some(side),
            },
            w::Extent3d {
                depth_or_array_layers: 1,
                ..size
            },
        );
    }
    texture.create_view(&w::TextureViewDescriptor {
        dimension: Some(if layers.len() > 1 {
            w::TextureViewDimension::D2Array
        } else {
            w::TextureViewDimension::D2
        }),
        ..Default::default()
    })
}

impl Room {
    pub(super) fn new(device: &w::Device, queue: &w::Queue) -> Self {
        let shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Soda room projection"),
            source: w::ShaderSource::Wgsl(include_str!("room.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Soda room"),
            layout: None,
            vertex: w::VertexState {
                module: &shader,
                entry_point: Some("fullscreen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(w::FragmentState {
                module: &shader,
                entry_point: Some("project_room"),
                compilation_options: Default::default(),
                targets: &[Some(super::COLOR.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let camera = device.create_buffer(&w::BufferDescriptor {
            label: Some("Soda room camera"),
            size: size_of::<[[f32; 4]; 3]>() as u64,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Массив ссылок позволяет передать грани без склейки во временный буфер.
        let faces = restaurant::panorama()
            .each_ref()
            .map(|pixels| pixels.as_flattened());
        let panorama = upload(device, queue, restaurant::SIDE as u32, super::COLOR, &faces);
        let wood = upload(
            device,
            queue,
            512,
            w::TextureFormat::R8Unorm,
            &[render::oak()],
        );
        // Панорама выбирается всегда внутри полей, а рисунок досок повторяется.
        let sampler = device.create_sampler(&w::SamplerDescriptor {
            address_mode_u: w::AddressMode::Repeat,
            address_mode_v: w::AddressMode::Repeat,
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let bindings = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Soda room resources"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: camera.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: w::BindingResource::TextureView(&panorama),
                },
                w::BindGroupEntry {
                    binding: 2,
                    resource: w::BindingResource::TextureView(&wood),
                },
                w::BindGroupEntry {
                    binding: 3,
                    resource: w::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            pipeline,
            bindings,
            camera,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint(
        &mut self,
        queue: &w::Queue,
        encoder: &mut w::CommandEncoder,
        target: &w::TextureView,
        width: u32,
        scale: u32,
        yaw: f32,
        pitch: f32,
        bar: bool,
    ) {
        let (sn, cs) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let center = render::H as f32 * 0.49;
        // Геометрия кромки должна совпадать с расчётом места падения капель.
        let camera = [
            [sn, cs, sp, cp],
            [
                width as f32 * 0.5,
                center,
                restaurant::FOCAL,
                restaurant::SCALE / restaurant::SIDE as f32,
            ],
            [
                center + 1.445 * cp * render::SCALE,
                render::counter_edge(pitch),
                render::FASCIA,
                if bar { scale as f32 } else { -(scale as f32) },
            ],
        ];
        queue.write_buffer(&self.camera, 0, bytemuck::bytes_of(&camera));
        let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
            label: Some("Soda room projection"),
            color_attachments: &[Some(w::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: w::Operations {
                    load: w::LoadOp::Clear(w::Color::BLACK),
                    store: w::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}
