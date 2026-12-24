//! 段の並び（[`super::Pass`]）を GPU で動かす（wasm の時だけ）。eframe の wgpu（WebGPU。無ければ WebGL2）に、egui の paint callback で描く。
//!
//! - 点を GPU に送るのは、点が替わった枚（[`Scene::fresh`]）だけ。毎枚は、目の行列などの小さな値だけを送る。時の窓が動いても、点は
//!   送り直さない（点ごとの時刻と窓の両端から、vertex shader が内外を決める。秒は f32 なので、1 年の期間の終わりの近くで 2 秒ほどの
//!   細かさ）。落とし線の濃さに使う混み方（点ごとに数 1 つ）だけは、窓が動いた枚に数え直して送る。
//! - 絵は、描く枠の画素の数に合わせて持つ。大きさが替わった時だけ作り直し、空間を見せていない間は手放す（[`Renderer::release`]）。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui_wgpu::{self, wgpu};

use super::{BALL, Draws, Eye, FULL, Format, Image, LITE, Onto, Pass, Plan, SHOW_LINEAR, code};
use crate::pace::Look;
use crate::space::{Renderer, Scene, Timing};

/// 深さの buffer の細かさ（egui の枠の物と同じ。wasm の入口が eframe にこの数で作らせる）。
pub(crate) const DEPTH_BITS: u8 = 24;

const LABEL: Option<&str> = Some("heptascope の光");

/// 初めに取る、点の buffer の大きさ（点の数）。足りなければ、2 の冪で取り直す。
const FIRST_CAPACITY: usize = 1024;

/// GPU の時刻を読み戻す置き場の数（答えは数枚遅れて届くので、回して使う。みな待っている枚は測らない）。
const CLOCK_SLOTS: usize = 3;

/// 測れた GPU の長さを、読まれるまで持つ数（板が読むのは毎枚なので、ふつうは 1 つか 2 つ）。
const CLOCK_KEEP: usize = 64;

/// 1 枚の GPU の長さとして受ける長さ（ミリ秒）の上限。これより長い・0 以下の値は、時刻の取り違えとみなして捨てる（初めの 1 回が
/// ずれることがある）。
const CLOCK_LONGEST_MS: f64 = 1000.0;

/// 測れた GPU の長さ（ミリ秒）の置き場。GPU の答えの callback が書き、[`Light::take_gpu`] が取る。
type Measured = Arc<Mutex<Vec<f32>>>;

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

/// 描き方の段の並び。
fn plan(look: Look) -> &'static Plan {
    match look {
        Look::Full => &FULL,
        Look::Lite | Look::Coarse => &LITE,
    }
}

/// 空間の点の描き手（光を計算する描き方）。
pub(crate) struct Light {
    state: egui_wgpu::RenderState,
    /// 描く環境が、要る絵に描けるか。描けなければ、[`Stage`] を作らない。
    able: bool,
    /// 作ってある [`Stage`] の段の並び。まだ描いていなければ無い。
    plan: Option<&'static Plan>,
    /// 枠と同じ大きさの絵を GPU に持たせているか。
    holding: bool,
    /// 送った点の、[`crate::space::Dots`] での番号（絞りに合わない点は送らない）。
    sent: Vec<usize>,
    /// 混み方（[`crate::space::Dots::crowds`]）を数えた時の窓。
    window: Option<[f32; 2]>,
    /// 前の枚の目と、枠の所と、画面の 1 点の画素の数。
    seen: Option<(Eye, egui::Rect, f32)>,
    /// 測れた GPU の長さ（[`Stage`] の [`Clock`] が書く）。
    measured: Measured,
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
    /// 段は、初めて描く時に作る（描き方は、その時に決まる）。
    pub(crate) fn new(state: &egui_wgpu::RenderState) -> Self {
        // WebGL2 では、小数の絵に描けるかが環境で違う（`EXT_color_buffer_float`）。
        let able = Image::ALL.into_iter().all(|image| {
            state
                .adapter
                .get_texture_format_features(format(image.format()))
                .allowed_usages
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        });
        Self {
            state: state.clone(),
            able,
            plan: None,
            holding: false,
            sent: Vec::new(),
            window: None,
            seen: None,
            measured: Measured::default(),
        }
    }

    /// GPU が、点を描く長さを測る時刻を書けるか（入口が、在れば device に求めてある）。
    fn clocked(&self) -> bool {
        self.state
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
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

    fn slow(&self) -> bool {
        self.state.adapter.get_info().device_type == wgpu::DeviceType::Cpu
    }

    fn settled(&self) -> bool {
        let renderer = self.state.renderer.read();
        renderer
            .callback_resources
            .get::<Stage>()
            .is_some_and(Stage::settled)
    }

    fn draw(&mut self, painter: &egui::Painter, scene: Scene<'_>) {
        let dots = scene.dots;
        let plan = plan(scene.look);
        // 描き方が替わったら、段を作り直す（点も送り直す）。
        let swapped = self.plan.is_none_or(|last| !std::ptr::eq(last, plan));
        if swapped {
            self.plan = Some(plan);
            let clock = self
                .clocked()
                .then(|| Clock::new(&self.state.device, &self.state.queue, &self.measured));
            let stage = Stage::new(&self.state.device, self.state.target_format, plan, clock);
            let mut renderer = self.state.renderer.write();
            renderer.callback_resources.insert(stage);
        }
        let fresh = scene.fresh || swapped;
        if fresh {
            // 絞りに合わない点は送らない（絞りが替わると、点を作り直して送り直す）。
            self.sent = (0..dots.at.len()).filter(|&i| dots.shown[i]).collect();
            let points: Vec<Point> = self
                .sent
                .iter()
                .map(|&i| {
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
        if fresh || self.window != scene.window {
            self.window = scene.window;
            let crowds = dots.crowds(scene.window);
            let crowds: Vec<f32> = self.sent.iter().map(|&i| crowds[i]).collect();
            self.stage(|stage| stage.send_crowds(&self.state.queue, &crowds));
        }
        // 目か枠が替わったら、重ねた枚は、もう今の絵の物でない（描くのはこの後なので、`settled` が前の枚の事を言わないように、
        // ここで忘れる）。
        let eye = Eye::new(&scene);
        let (rect, dense) = (scene.rect, painter.ctx().pixels_per_point());
        if !self.seen.is_some_and(|(last, r, d)| {
            bytemuck::bytes_of(&last) == bytemuck::bytes_of(&eye) && (r, d) == (rect, dense)
        }) {
            self.seen = Some((eye, rect, dense));
            self.stage(Stage::restart);
        }
        self.holding = true;
        painter.add(egui_wgpu::Callback::new_paint_callback(
            scene.rect,
            Frame {
                eye,
                rect: scene.rect,
                coarse: scene.look == Look::Coarse,
                timed: scene.timed,
                ctx: painter.ctx().clone(),
            },
        ));
    }

    fn release(&mut self) {
        if std::mem::take(&mut self.holding) {
            self.stage(Stage::release);
        }
    }

    fn timing(&self) -> Timing {
        match self.state.adapter.get_info().backend {
            _ if self.clocked() => Timing::Able,
            wgpu::Backend::Gl => Timing::WebGl2,
            _ => Timing::Unable,
        }
    }

    fn take_gpu(&mut self) -> Vec<f32> {
        self.measured
            .lock()
            .map(|mut measured| std::mem::take(&mut *measured))
            .unwrap_or_default()
    }
}

/// GPU の時刻（WebGPU の timestamp-query）で、点を描く段の長さを測る物。終わりの段（egui の枠に重ねる段）は egui の pass の
/// 中なので測らない（画面いっぱいの四角 1 枚）。
struct Clock {
    /// 始めと終わりの時刻。
    set: wgpu::QuerySet,
    /// 時刻を書き出す置き場と、読み戻す置き場（使っている間は印が立つ）。
    resolve: wgpu::Buffer,
    slots: Vec<(wgpu::Buffer, Arc<AtomicBool>)>,
    /// 時刻の 1 の長さ（ナノ秒。web では 1）。
    period: f64,
    measured: Measured,
}

impl Clock {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, measured: &Measured) -> Self {
        let size = 2 * size_of::<u64>() as u64;
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: LABEL,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: LABEL,
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            slots: (0..CLOCK_SLOTS)
                .map(|_| {
                    let usage = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST;
                    (buffer(usage), Arc::default())
                })
                .collect(),
            period: f64::from(queue.get_timestamp_period()),
            measured: measured.clone(),
        }
    }

    /// 空いた読み戻しの置き場（みな待っていれば無い）。
    fn free(&self) -> Option<usize> {
        self.slots
            .iter()
            .position(|(_, busy)| !busy.load(Ordering::Acquire))
    }

    /// 段 `k` に書かせる時刻（初めの段の始めと、終わりの段の終わり）。
    fn writes(
        &self,
        k: usize,
        first: usize,
        last: usize,
    ) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        (k == first || k == last).then(|| wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: (k == first).then_some(0),
            end_of_pass_write_index: (k == last).then_some(1),
        })
    }

    /// 書いた時刻を置き場 `slot` へ写し、出した後に読み戻す（読めたら [`Measured`] に長さを足す）。
    fn read_back(&self, encoder: &mut wgpu::CommandEncoder, slot: usize) {
        let (buffer, busy) = &self.slots[slot];
        encoder.resolve_query_set(&self.set, 0..2, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, buffer, 0, self.resolve.size());
        busy.store(true, Ordering::Release);
        // 印は、callback が走っても、encoder が出されずに callback ごと捨てられても下ろす（画面の枠を取れなかった枚は、egui が
        // encoder を出さない。下ろさないと、置き場が使えなくなり、測らなくなる）。
        let (buffer, busy) = (buffer.clone(), Release(busy.clone()));
        let (period, measured) = (self.period, self.measured.clone());
        encoder.map_buffer_on_submit(&buffer.clone(), wgpu::MapMode::Read, .., move |result| {
            if result.is_ok() {
                let ms = buffer.slice(..).get_mapped_range().ok().map(|range| {
                    let stamp = |k: usize| -> u64 {
                        bytemuck::pod_read_unaligned(&range[8 * k..8 * k + 8])
                    };
                    (stamp(1) as f64 - stamp(0) as f64) * period / 1e6
                });
                buffer.unmap();
                if let Some(ms) = ms.filter(|ms| *ms > 0.0 && *ms < CLOCK_LONGEST_MS)
                    && let Ok(mut measured) = measured.lock()
                {
                    measured.push(ms as f32);
                    let over = measured.len().saturating_sub(CLOCK_KEEP);
                    measured.drain(..over);
                }
            }
            drop(busy);
        });
    }
}

/// 読み戻しの置き場の使っている印を、手放す時に下ろす。
struct Release(Arc<AtomicBool>);

impl Drop for Release {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// 1 枚の描き（egui の paint callback）。
struct Frame {
    eye: Eye,
    rect: egui::Rect,
    /// 点を描く細かさを半分にするか。
    coarse: bool,
    /// GPU が点を描く長さを測るか（描く速さの板を開いている間だけ）。
    timed: bool,
    /// 止まっている間に重ねる枚を、続けて描いてもらうため。
    ctx: egui::Context,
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
            let part = if self.coarse { 2 } else { 1 };
            let size = [frame.width_px, frame.height_px]
                .map(|x| u32::try_from(x).unwrap_or(0).div_ceil(part));
            let mut eye = self.eye;
            eye.size = [
                size[0] as f32,
                size[1] as f32,
                screen.pixels_per_point / part as f32,
                0.0,
            ];
            if stage.prepare(device, queue, encoder, eye, size, self.timed) {
                self.ctx.request_repaint();
            }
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

/// 段が書く絵と、段ごとの読む絵の束。
struct Canvas {
    /// 描く枠の大きさ（画素）。
    size: [u32; 2],
    /// [`Image`] の番号の順（この描き方で使わない絵は無い）。
    images: Vec<Option<wgpu::TextureView>>,
    /// 段の並びの順。
    reads: Vec<wgpu::BindGroup>,
}

/// GPU に置く物。
struct Stage {
    plan: &'static Plan,
    passes: Vec<Built>,
    eye: wgpu::Buffer,
    /// どの段も使う束（[`Eye`]）。
    shared: wgpu::BindGroup,
    points: wgpu::Buffer,
    /// 点ごとの混み方（`points` と同じ並び）。
    crowds: wgpu::Buffer,
    /// `points` と `crowds` に入る点の数と、在る点の数。
    capacity: usize,
    count: u32,
    canvas: Option<Canvas>,
    /// 替わった時だけ描く段（[`Onto::Kept`]）を描いた時の、点の大きさ・床・時の窓。点を送り直すか絵を作り直すと無くなる。
    kept: Option<[f32; 5]>,
    /// 最後に描いた枚の [`Eye`] と、同じ [`Eye`] で続けて描いた枚の数。点を送り直すか絵を作り直すと無くなる。
    still: Option<(Eye, u32)>,
    /// GPU の時刻を書けるなら、その道具。
    clock: Option<Clock>,
}

/// 点ごとに `T` を 1 つ持つ buffer。
fn buffer<T>(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: LABEL,
        size: (capacity * size_of::<T>()) as u64,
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
        let entries: Vec<_> = (0u32..)
            .zip(pass.reads)
            .map(|(binding, image)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    // 32 bit の小数の絵は、画素の間を混ぜて読めない環境が在る（画素を名指して読む）。
                    sample_type: wgpu::TextureSampleType::Float {
                        filterable: image.format() != Format::R32F,
                    },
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
        let crowd = wgpu::vertex_attr_array![4 => Float32];
        let per_point = |stride: usize, attributes| {
            Some(wgpu::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes,
            })
        };
        let points = [
            per_point(size_of::<Point>(), &attributes),
            per_point(size_of::<f32>(), &crowd),
        ];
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
            let blend = |src_factor, dst_factor, operation| {
                let part = wgpu::BlendComponent {
                    src_factor,
                    dst_factor,
                    operation,
                };
                Some(wgpu::BlendState {
                    color: part,
                    alpha: part,
                })
            };
            let blend = match pass.onto {
                Onto::Cleared | Onto::Kept => None,
                Onto::Added => blend(
                    wgpu::BlendFactor::One,
                    wgpu::BlendFactor::One,
                    wgpu::BlendOperation::Add,
                ),
                Onto::Brightest => blend(
                    wgpu::BlendFactor::One,
                    wgpu::BlendFactor::One,
                    wgpu::BlendOperation::Max,
                ),
                Onto::Averaged => blend(
                    wgpu::BlendFactor::Constant,
                    wgpu::BlendFactor::OneMinusConstant,
                    wgpu::BlendOperation::Add,
                ),
            };
            let color = |image: &Image| {
                Some(wgpu::ColorTargetState {
                    format: format(image.format()),
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            };
            (pass.fragment, pass.writes.iter().map(color).collect())
        };
        // eframe の枠は深さを持つので、重ねる段も同じ形を名乗る（比べず、書かない）。
        let depth = if on_screen {
            egui_wgpu::depth_format_from_bits(DEPTH_BITS, 0)
                .map(|format| (format, false, wgpu::CompareFunction::Always))
        } else {
            let write = !pass.onto.over();
            pass.depth
                .map(|image| (format(image.format()), write, wgpu::CompareFunction::Less))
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
    fn new(device: &wgpu::Device, plan: &Plan, passes: &[Built], size: [u32; 2]) -> Self {
        let images: Vec<_> = Image::ALL
            .into_iter()
            .map(|image| {
                let used = |pass: &Pass| pass.writes.contains(&image) || pass.depth == Some(image);
                if !plan.passes.iter().any(used) {
                    return None;
                }
                let [width, height] = image.size(size, plan.top);
                let view = device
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
                    .create_view(&Default::default());
                Some(view)
            })
            .collect();
        let reads = passes
            .iter()
            .map(|built| {
                let entries: Vec<_> = (0u32..)
                    .zip(built.pass.reads)
                    .filter_map(|(binding, image)| {
                        images[*image as usize]
                            .as_ref()
                            .map(|view| wgpu::BindGroupEntry {
                                binding,
                                resource: wgpu::BindingResource::TextureView(view),
                            })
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

impl Drop for Canvas {
    /// WebGPU では、手放しただけの絵は、ブラウザが片付けるまで GPU に残る（枠の大きさを引いて替える間に積もる）ので、すぐ消す。
    fn drop(&mut self) {
        for view in self.images.iter().flatten() {
            view.texture().destroy();
        }
    }
}

impl Stage {
    fn new(
        device: &wgpu::Device,
        target: wgpu::TextureFormat,
        plan: &'static Plan,
        clock: Option<Clock>,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: LABEL,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: LABEL,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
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
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: eye.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            plan,
            passes: plan
                .passes
                .iter()
                .map(|pass| Built::new(device, &layout, target, pass))
                .collect(),
            eye,
            shared,
            points: buffer::<Point>(device, FIRST_CAPACITY),
            crowds: buffer::<f32>(device, FIRST_CAPACITY),
            capacity: FIRST_CAPACITY,
            count: 0,
            canvas: None,
            kept: None,
            still: None,
            clock,
        }
    }

    /// 点を送る（前の点は捨てる）。
    fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, points: &[Point]) {
        if points.len() > self.capacity {
            self.capacity = points.len().next_power_of_two();
            self.points = buffer::<Point>(device, self.capacity);
            self.crowds = buffer::<f32>(device, self.capacity);
        }
        if !points.is_empty() {
            queue.write_buffer(&self.points, 0, bytemuck::cast_slice(points));
        }
        self.count = u32::try_from(points.len()).unwrap_or(u32::MAX);
        self.kept = None;
        self.still = None;
    }

    /// 混み方を送る（送った点と同じ並び）。
    fn send_crowds(&mut self, queue: &wgpu::Queue, crowds: &[f32]) {
        if !crowds.is_empty() {
            queue.write_buffer(&self.crowds, 0, bytemuck::cast_slice(crowds));
        }
    }

    /// 絵を手放す（次に描く時に作り直す）。
    fn release(&mut self) {
        self.canvas = None;
    }

    /// 重ねる枚を、描き終えたか。
    fn settled(&self) -> bool {
        self.still.is_some_and(|(_, n)| n >= self.plan.still)
    }

    /// 重ねるのを、初めからにする。
    fn restart(&mut self) {
        self.still = None;
    }

    /// 終わりの段（egui の枠に重ねる）の前までの段を、自前の絵に描く。描いたら `true`（次の枚も続けて描く。止まっていれば重ね、
    /// 重ね終えていれば、その印を画面が書く）。`timed` なら、描いた段の長さを GPU の時刻で測る（[`Clock`]）。
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        mut eye: Eye,
        size: [u32; 2],
        timed: bool,
    ) -> bool {
        // 枠がつぶれている間は描かない（大きさ 0 の絵は作れない）。
        if size.contains(&0) {
            self.canvas = None;
            return false;
        }
        self.canvas.take_if(|canvas| canvas.size != size);
        if self.canvas.is_none() {
            self.canvas = Some(Canvas::new(device, self.plan, &self.passes, size));
            self.kept = None;
            self.still = None;
        }
        let kept = Some(eye.kept());
        let same = self.kept == kept;
        self.kept = kept;
        // 前の枚と同じ物を描くなら、重ねる。重ね終えていれば、前の絵をそのまま見せる。
        let n = match &self.still {
            Some((last, n)) if bytemuck::bytes_of(last) == bytemuck::bytes_of(&eye) => *n,
            _ => 0,
        };
        if n >= self.plan.still {
            return false;
        }
        self.still = Some((eye, n + 1));
        eye.size[3] = n as f32;
        queue.write_buffer(&self.eye, 0, bytemuck::bytes_of(&eye));
        let Some(canvas) = &self.canvas else {
            return false;
        };
        // この枚に描く段（替わった時だけ描く段は、替わっていなければ描かない）。
        let drawn: Vec<usize> = (0..self.passes.len())
            .filter(|&k| {
                let pass = &self.passes[k].pass;
                !pass.writes.is_empty() && !(pass.onto == Onto::Kept && same)
            })
            .collect();
        // 測るなら、初めの段の始めと終わりの段の終わりに時刻を書かせる。
        let clock = self
            .clock
            .as_ref()
            .filter(|_| timed)
            .zip(drawn.first().zip(drawn.last()))
            .and_then(|(clock, (&first, &last))| {
                clock.free().map(|slot| (clock, slot, first, last))
            });
        for &k in &drawn {
            let built = &self.passes[k];
            let onto = built.pass.onto;
            let view = |image: Image| canvas.images[image as usize].as_ref();
            let colors: Vec<_> = built
                .pass
                .writes
                .iter()
                .map(|image| {
                    let over = self.plan.written(k, *image);
                    view(*image).map(|view| wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: match onto {
                                _ if over => wgpu::LoadOp::Load,
                                Onto::Averaged if n > 0 => wgpu::LoadOp::Load,
                                _ => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })
                })
                .collect();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(built.pass.name),
                color_attachments: &colors,
                depth_stencil_attachment: built.pass.depth.and_then(|image| {
                    let over = self.plan.written(k, image);
                    view(image).map(|view| wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations {
                            load: match over {
                                true => wgpu::LoadOp::Load,
                                false => wgpu::LoadOp::Clear(1.0),
                            },
                            // 後の段が、同じ深さに照らす時だけ残す。
                            store: match self.passes[k + 1..]
                                .iter()
                                .any(|later| later.pass.depth == built.pass.depth)
                            {
                                true => wgpu::StoreOp::Store,
                                false => wgpu::StoreOp::Discard,
                            },
                        }),
                        stencil_ops: None,
                    })
                }),
                timestamp_writes: clock
                    .and_then(|(clock, _, first, last)| clock.writes(k, first, last)),
                ..Default::default()
            });
            pass.set_blend_constant(wgpu::Color {
                r: 1.0 / f64::from(n + 1),
                g: 1.0 / f64::from(n + 1),
                b: 1.0 / f64::from(n + 1),
                a: 1.0 / f64::from(n + 1),
            });
            self.run(k, canvas, &mut pass);
        }
        if let Some((clock, slot, _, _)) = clock {
            clock.read_back(encoder, slot);
        }
        true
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
                pass.set_vertex_buffer(1, self.crowds.slice(..));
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
