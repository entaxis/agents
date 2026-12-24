//! One shader draws the light: a backdrop for the page and a beam around a
//! shape. A frame without the pipeline still has every shape and label.
use eframe::{
    egui::{Color32 as Color, PaintCallbackInfo, Pos2, Rect, Shape, pos2},
    egui_wgpu::{Callback, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor},
    wgpu,
};

const SIZE: usize = 32;
const STEP: u64 = 256;
pub(super) const SLOTS: u32 = 16;

struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    buffer: wgpu::Buffer,
}

pub(super) fn install(state: &RenderState) {
    let device = &state.device;
    let module = device.create_shader_module(wgpu::include_wgsl!("effects.wgsl"));
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("effects"),
        size: STEP * u64::from(SLOTS),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let size = wgpu::BufferSize::new(SIZE as u64 * 4);
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("effects"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: size,
            },
            count: None,
        }],
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("effects"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size,
            }),
        }],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("effects"),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("effects"),
                bind_group_layouts: &[&layout],
                push_constant_ranges: &[],
            }),
        ),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(if state.target_format.is_srgb() {
                "linear"
            } else {
                "gamma"
            }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: state.target_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    });
    state.renderer.write().callback_resources.insert(Pipeline {
        pipeline,
        group,
        buffer,
    });
}

/// Inputs of one light, in points. The callback turns them into pixels.
#[derive(Clone, Copy)]
pub(super) struct Light {
    pub area: Rect,
    pub time: f32,
    pub energy: f32,
    pub pointer: Option<Pos2>,
    pub base: Color,
    pub first: Color,
    pub second: Color,
}

pub(super) enum Shapes {
    Backdrop {
        focus: Option<(Pos2, f32)>,
        ripple: f32,
    },
    Beam {
        radius: f32,
        opacity: f32,
    },
}

struct Draw {
    slot: u32,
    light: Light,
    shape: Shapes,
}

pub(super) fn shape(slot: u32, screen: Rect, light: Light, shape: Shapes) -> Shape {
    let area = match shape {
        Shapes::Backdrop { .. } => light.area,
        Shapes::Beam { .. } => light.area.expand(36.),
    };
    Callback::new_paint_callback(area.intersect(screen), Draw { slot, light, shape }).into()
}

impl Draw {
    fn uniforms(&self, scale: f32) -> [f32; SIZE] {
        let l = &self.light;
        let color = |c: Color| {
            let [r, g, b, _] = c.to_normalized_gamma_f32();
            [r, g, b]
        };
        let far = pos2(-1e4, -1e4);
        let pointer = l.pointer.unwrap_or(far) * scale;
        let (radius, kind, focus, halo, ripple, opacity) = match self.shape {
            Shapes::Backdrop { focus, ripple } => {
                let (at, halo) = focus.unwrap_or((far, 0.));
                (0., 0., at * scale, halo * scale, ripple, 1.)
            }
            Shapes::Beam { radius, opacity } => (radius * scale, 1., far, 0., 9., opacity),
        };
        let (min, size) = (l.area.min * scale, l.area.size() * scale);
        let (base, first, second) = (color(l.base), color(l.first), color(l.second));
        let near = f32::from(u8::from(l.pointer.is_some()));
        [
            min.x, min.y, size.x, size.y, l.time, l.energy, radius, kind, pointer.x, pointer.y,
            scale, near, focus.x, focus.y, halo, ripple, base[0], base[1], base[2], opacity,
            first[0], first[1], first[2], 1., second[0], second[1], second[2], 1., 0., 0., 0., 0.,
        ]
    }
}

impl CallbackTrait for Draw {
    fn prepare(
        &self,
        _: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        _: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(p) = resources.get::<Pipeline>() {
            let mut bytes = [0u8; SIZE * 4];
            for (at, value) in self
                .uniforms(screen.pixels_per_point)
                .into_iter()
                .enumerate()
            {
                bytes[at * 4..at * 4 + 4].copy_from_slice(&value.to_ne_bytes());
            }
            queue.write_buffer(&p.buffer, STEP * u64::from(self.slot), &bytes);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _: PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        if let Some(p) = resources.get::<Pipeline>() {
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(0, &p.group, &[STEP as u32 * self.slot]);
            pass.draw(0..3, 0..1);
        }
    }
}
