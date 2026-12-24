//! 段の並び（[`super::Pass`]）を GPU で動かす（wasm の時だけ）。eframe の wgpu（WebGPU。無ければ WebGL2）に、egui の paint callback で描く。
//!
//! - 点を GPU に送るのは、点が替わった枚（[`Scene::fresh`]）だけ。毎枚は、目の行列などの小さな値だけを送る。時の窓が動いても、点は
//!   送り直さない（点ごとの時刻と窓の両端から、vertex shader が内外を決める。秒は f32 なので、1 年の期間の終わりの近くで 2 秒ほどの
//!   細かさ）。
//! - 絵は、描く枠と同じ画素の数で持つ。大きさが替わった時だけ作り直し、空間を見せていない間は手放す（[`Renderer::release`]）。
use eframe::egui_wgpu::{self, wgpu};

use super::{BALL, Draws, Eye, Format, Image, LITE, Pass, SHOW_LINEAR, code};
use crate::gpu::DEPTH_BITS;
use crate::space::{Renderer, Scene};

const LABEL: Option<&str> = Some("heptascope の光");

/// 初めに取る、点の buffer の大きさ（点の数）。足りなければ、2 の冪で取り直す。
const FIRST_CAPACITY: usize = 1024;

fn format(format: Format) -> wgpu::TextureFormat {
    match format {
        Format::Rgba8 => wgpu::TextureFormat::Rgba8Unorm,
        Format::Rgba16F => wgpu::TextureFormat::Rgba16Float,
        Format::R32F => wgpu::TextureFormat::R32Float,
        Format::Depth => wgpu::TextureFormat::Depth24Plus,
    }
}

/// 点 1 つ（GPU に送る形）。
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Point {
    /// 箱の中の位置。
    at: [f32; 3],
    /// 目の距離の所での半径（画面の点の単位）。
    radius: f32,
    /// 色（gamma の値）と、形の番号。
    color: [u8; 4],
    /// 時刻（期間の初めからの秒）。
    t: f32,
}

/// 空間の点の描き手（光を計算する描き方）。
pub(crate) struct Light {
    state: egui_wgpu::RenderState,
    /// 描く環境が、要る絵に描けるか。描けなければ、[`Stage`] を作っていない。
    able: bool,
    /// 枠と同じ大きさの絵を GPU に持たせているか。
    holding: bool,
}

impl std::fmt::Debug for Light {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Light")
            .field("able", &self.able)
            .field("holding", &self.holding)
            .finish_non_exhaustive()
    }
}

impl Light {
    /// eframe の wgpu の描き手に、軽い描き方の段を作って置く。
    pub(crate) fn new(state: &egui_wgpu::RenderState) -> Self {
        // WebGL2 では、小数の絵に描けるかが環境で違う（`EXT_color_buffer_float`）。
        let able = Image::ALL.into_iter().all(|image| {
            state
                .adapter
                .get_texture_format_features(format(image.format()))
                .allowed_usages
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        });
        if able {
            let stage = Stage::new(&state.device, state.target_format, LITE);
            state.renderer.write().callback_resources.insert(stage);
        }
        Self {
            state: state.clone(),
            able,
            holding: false,
        }
    }

    /// GPU に置いた物に触る（egui の描き手の `callback_resources` に在る）。
    fn stage(&self, touch: impl FnOnce(&mut Stage)) {
        let mut renderer = self.state.renderer.write();
        if let Some(stage) = renderer.callback_resources.get_mut::<Stage>() {
            touch(stage);
        }
    }
}

impl Renderer for Light {
    fn able(&self) -> bool {
        self.able
    }

    fn draw(&mut self, painter: &egui::Painter, scene: Scene<'_>) {
        let dots = scene.dots;
        if scene.fresh {
            // 絞りに合わない点は送らない（絞りが替わると、点を作り直して送り直す）。
            let points: Vec<Point> = (0..dots.at.len())
                .filter(|&i| dots.shown[i])
                .map(|i| {
                    let [r, g, b, _] = dots.fill[i].to_srgba_unmultiplied();
                    let form = dots.form.as_ref().map_or(BALL as u8, |form| form[i]);
                    Point {
                        at: dots.at[i],
                        radius: dots.radius[i],
                        color: [r, g, b, form],
                        t: dots.t[i],
                    }
                })
                .collect();
            let (device, queue) = (&self.state.device, &self.state.queue);
            self.stage(|stage| stage.send(device, queue, &points));
        }
        self.holding = true;
        painter.add(egui_wgpu::Callback::new_paint_callback(
            scene.rect,
            Frame {
                eye: Eye::new(
                    scene.matrix,
                    scene.distance,
                    scene.rect.height(),
                    scene.window,
                ),
                rect: scene.rect,
            },
        ));
    }

    fn release(&mut self) {
        if std::mem::take(&mut self.holding) {
            self.stage(Stage::release);
        }
    }
}

/// 1 枚の描き（egui の paint callback）。
struct Frame {
    eye: Eye,
    rect: egui::Rect,
}

impl egui_wgpu::CallbackTrait for Frame {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(stage) = resources.get_mut::<Stage>() {
            // egui が callback の枠を画素に直すのと同じ計算（重ねる絵を、画素ごとに合わせる）。
            let frame = egui::PaintCallbackInfo {
                viewport: self.rect,
                clip_rect: self.rect,
                pixels_per_point: screen.pixels_per_point,
                screen_size_px: screen.size_in_pixels,
            }
            .viewport_in_pixels();
            let size = [frame.width_px, frame.height_px].map(|x| u32::try_from(x).unwrap_or(0));
            stage.prepare(device, queue, encoder, self.eye, size);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(stage) = resources.get::<Stage>() {
            stage.paint(pass);
        }
    }
}

/// 段 1 つの、GPU に作った物。
struct Built {
    pass: Pass,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

/// 描く枠と同じ大きさの絵と、段ごとの読む絵の束。
struct Canvas {
    size: [u32; 2],
    /// [`Image`] の番号の順。
    images: Vec<wgpu::TextureView>,
    /// 段の並びの順。
    reads: Vec<wgpu::BindGroup>,
}

/// GPU に置く物。
struct Stage {
    passes: Vec<Built>,
    eye: wgpu::Buffer,
    /// どの段も使う束（[`Eye`]）。
    shared: wgpu::BindGroup,
    points: wgpu::Buffer,
    /// `points` に入る点の数と、在る点の数。
    capacity: usize,
    count: u32,
    canvas: Option<Canvas>,
}

fn point_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: LABEL,
        size: (capacity * size_of::<Point>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Built {
    /// `target` は、egui の枠の色の形。
    fn new(
        device: &wgpu::Device,
        shared: &wgpu::BindGroupLayout,
        target: wgpu::TextureFormat,
        pass: &Pass,
    ) -> Self {
        let label = Some(pass.name);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(code(pass).into()),
        });
        // どの絵も、画素を名指して読む（混ぜて読む sampler は使わない）。
        let entries: Vec<_> = (0u32..)
            .zip(pass.reads)
            .map(|(binding, _)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[Some(shared), Some(&layout)],
            immediate_size: 0,
        });
        let attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Unorm8x4, 3 => Float32];
        let points = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Point>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        })];
        let (vertex, buffers) = match pass.draws {
            Draws::Full => ("vs_full", &points[..0]),
            Draws::Points(name) => (name, &points[..]),
        };
        let on_screen = pass.writes.is_empty();
        let (fragment, targets) = if on_screen {
            let color = wgpu::ColorTargetState {
                format: target,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            };
            let fragment = if target.is_srgb() {
                SHOW_LINEAR
            } else {
                pass.fragment
            };
            (fragment, vec![Some(color)])
        } else {
            let color = |image: &Image| Some(format(image.format()).into());
            (pass.fragment, pass.writes.iter().map(color).collect())
        };
        // eframe の枠は深さを持つので、重ねる段も同じ形を名乗る（比べず、書かない）。
        let depth = if on_screen {
            egui_wgpu::depth_format_from_bits(DEPTH_BITS, 0)
                .map(|format| (format, false, wgpu::CompareFunction::Always))
        } else {
            pass.depth
                .map(|image| (format(image.format()), true, wgpu::CompareFunction::Less))
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vertex),
                buffers,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
                targets: &targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: depth.map(|(format, write, compare)| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pass: *pass,
            pipeline,
            layout,
        }
    }
}

impl Canvas {
    fn new(device: &wgpu::Device, passes: &[Built], size: [u32; 2]) -> Self {
        let [width, height] = size;
        let images: Vec<_> = Image::ALL
            .into_iter()
            .map(|image| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: LABEL,
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: format(image.format()),
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            })
            .collect();
        let reads = passes
            .iter()
            .map(|built| {
                let entries: Vec<_> = (0u32..)
                    .zip(built.pass.reads)
                    .map(|(binding, image)| wgpu::BindGroupEntry {
                        binding,
                        resource: wgpu::BindingResource::TextureView(&images[*image as usize]),
                    })
                    .collect();
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(built.pass.name),
                    layout: &built.layout,
                    entries: &entries,
                })
            })
            .collect();
        Self {
            size,
            images,
            reads,
        }
    }
}

impl Stage {
    fn new(device: &wgpu::Device, target: wgpu::TextureFormat, passes: &[Pass]) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: LABEL,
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
        let eye = device.create_buffer(&wgpu::BufferDescriptor {
            label: LABEL,
            size: size_of::<Eye>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shared = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: LABEL,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: eye.as_entire_binding(),
            }],
        });
        Self {
            passes: passes
                .iter()
                .map(|pass| Built::new(device, &layout, target, pass))
                .collect(),
            eye,
            shared,
            points: point_buffer(device, FIRST_CAPACITY),
            capacity: FIRST_CAPACITY,
            count: 0,
            canvas: None,
        }
    }

    /// 点を送る（前の点は捨てる）。
    fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, points: &[Point]) {
        if points.len() > self.capacity {
            self.capacity = points.len().next_power_of_two();
            self.points = point_buffer(device, self.capacity);
        }
        if !points.is_empty() {
            queue.write_buffer(&self.points, 0, bytemuck::cast_slice(points));
        }
        self.count = u32::try_from(points.len()).unwrap_or(u32::MAX);
    }

    /// 枠と同じ大きさの絵を手放す（次に描く時に作り直す）。
    fn release(&mut self) {
        self.canvas = None;
    }

    /// 終わりの段（egui の枠に重ねる）の前までの段を、自前の絵に描く。
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        mut eye: Eye,
        size: [u32; 2],
    ) {
        // 枠がつぶれている間は描かない（大きさ 0 の絵は作れない）。
        if size.contains(&0) {
            self.canvas = None;
            return;
        }
        eye.size = [size[0] as f32, size[1] as f32, 0.0, 0.0];
        queue.write_buffer(&self.eye, 0, bytemuck::bytes_of(&eye));
        self.canvas.take_if(|canvas| canvas.size != size);
        if self.canvas.is_none() {
            self.canvas = Some(Canvas::new(device, &self.passes, size));
        }
        let Some(canvas) = &self.canvas else {
            return;
        };
        for (k, built) in self.passes.iter().enumerate() {
            if built.pass.writes.is_empty() {
                continue;
            }
            let view = |image: Image| &canvas.images[image as usize];
            let colors: Vec<_> = built
                .pass
                .writes
                .iter()
                .map(|image| {
                    Some(wgpu::RenderPassColorAttachment {
                        view: view(*image),
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })
                })
                .collect();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(built.pass.name),
                color_attachments: &colors,
                depth_stencil_attachment: built.pass.depth.map(|image| {
                    wgpu::RenderPassDepthStencilAttachment {
                        view: view(image),
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }
                }),
                ..Default::default()
            });
            self.run(k, canvas, &mut pass);
        }
    }

    /// 段 `k` を描く。
    fn run(&self, k: usize, canvas: &Canvas, pass: &mut wgpu::RenderPass<'_>) {
        let built = &self.passes[k];
        pass.set_pipeline(&built.pipeline);
        pass.set_bind_group(0, &self.shared, &[]);
        pass.set_bind_group(1, &canvas.reads[k], &[]);
        match built.pass.draws {
            Draws::Full => pass.draw(0..4, 0..1),
            Draws::Points(_) => {
                pass.set_vertex_buffer(0, self.points.slice(..));
                pass.draw(0..4, 0..self.count);
            }
        }
    }

    /// 終わりの段を、egui の枠に重ねる。
    fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        let last = self.passes.len() - 1;
        if let Some(canvas) = &self.canvas {
            self.run(last, canvas, pass);
        }
    }
}
