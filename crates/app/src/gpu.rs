//! 空間の点を GPU で描く描き手（wasm の時だけ）。eframe の wgpu（WebGPU。無ければ WebGL2）に、egui の paint callback で描く。
//!
//! - 1 点 = 1 instance（位置・半径・塗りの色）。4 つの頂点の四角を、fragment shader で円に切る。
//! - 点を GPU に送るのは、点が替わった時（答えか割り当てか絞りが替わった後の初めの枚。[`Scene::fresh`]）だけ。絞りに合わない
//!   点は送らない。毎枚は、目の行列などの
//!   小さな uniform だけを送る。時の窓が動いた枚は、混み方（点ごとに数 1 つ。[`Dots::crowds`]）も数え直して送る。
//! - 時の窓の内外も、点を送り直さずに決める: 点ごとに時刻（期間の初めからの秒）を持たせ、窓の始めと終わり（同じ物差し）と
//!   灰の色を uniform で送り、窓の外の点は、vertex shader で塗りを灰にし、塗りと縁を [`OUTSIDE_FADE`] の濃さにする
//!   （Painter の道と同じ決まり）。窓が無い時は、uniform の印（`window.z` が 0）で、みな内として描く。
//!   窓の外の点は深さを書かず（深さの描きで捨てる）、窓の内の点の後に描く。だから灰の点は、手前に在れば奥の点の上に
//!   薄く重なり（奥の点を隠さない。Painter と同じ）、奥に在れば、手前の窓の内の点の深さで隠れる。灰の点どうしの重なりは、
//!   描く順に依る（どれも薄いので、見分けにくい）。
//!   秒は f32 なので、1 年の期間の終わりの近くで 2 秒ほどの細かさ。窓の端から 1 秒ほどの内の点は、CPU（ミリ秒）と内外が違いうる。
//! - 写しは芯の [`heptascope_core::Eye::matrix`] の行列をそのまま使う（WGSL では `vec4(p, 1.0) * m`）ので、CPU の写し
//!   （[`heptascope_core::project`]。指の下の点の選び・枠・字）と同じ所に点が写る。半径も [`heptascope_core::Eye::apparent`]
//!   と同じ遠近の決まり。
//! - 重なりは深さの buffer（[`DEPTH_BITS`]）で決める。初めに、窓の内の点の塗りの芯（覆いが 1 の所）だけの深さを
//!   書き、色は書かない。続けて、足跡・落とし線・窓の内の点・窓の外の点の順に、深さを書かずに比べて（同じか手前なら通す）、色を重ねる。半透明の縁と端を滑らかにする画素は
//!   深さを書かないので、重なった点の見え方は、点を描く順に依らない（手前の点の芯の下の、奥の点だけが隠れる）。
//!   見た目（塗りの濃さ・白の縁）は Painter と同じ。違いは 2 つ: 手前の点の塗り（88%）の下の奥の点は、Painter では 12% 透けて
//!   見えるが、GPU では隠れる。次の手前・奥の手がかりは、GPU だけが描く。
//! - 手前・奥の手がかりを 2 つ足す（どちらも、時の窓の内の点だけ）。
//!   - 足跡と落とし線: 点の真下の床（格子を描く面）に灰の丸を寝かせ、点の中心から床まで細い線を下ろす。離れた点どうしでも、
//!     床のどのマスの上に在るかで前後が読める。点の色より先に描くので、点の色は濁らない。形を選んでいる時も同じ物を描く。
//!   - 霞: 奥ほど、地の色へ寄せる。値を表す塗りは控えめ（[`HAZE`]）、値を表さない縁・足跡・線は強め（[`HAZE_PLAIN`]）。
//! - 形を選んでいる時（[`Dots::form`] が在る時）は、点を形の番号の順に並べて送り、[`crate::solid`] が立体で描く。丸は描かない。
use std::sync::Arc;

use eframe::egui_wgpu::{self, wgpu};
use egui::mutex::RwLock;
use heptascope_core::Matrix;
use heptascope_core::space::NEAR;

use crate::form::FORMS;
use crate::solid::{Parts, Solid};
use crate::space::{Dots, EDGE, Renderer, Scene};
use crate::theme::{BG, DROP_FADE, FOOT, FOOT_FADE, HAZE, HAZE_PLAIN, OUTSIDE, OUTSIDE_FADE};

/// 深さの buffer の bit の数（eframe の `WebOptions::depth_buffer` と、点の pipeline の深さの形）。
pub(crate) const DEPTH_BITS: u8 = 24;

/// 点 1 つ（instance 1 つ）。
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Instance {
    /// 箱の中の位置。
    at: [f32; 3],
    /// 目の距離の所での半径（画面の点の単位）。
    radius: f32,
    /// 塗りの色（egui の色。premultiplied の gamma の値）。
    fill: [u8; 4],
    /// 時刻（期間の初めからの秒）。
    t: f32,
}

/// 毎枚送る値。
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Uniform {
    /// 芯の目の行列（行ごと）。
    pub(crate) matrix: Matrix,
    /// 描く枠の幅と高さ（画面の点の単位）・画面の点あたりの画素の数・目の距離。
    pub(crate) frame: [f32; 4],
    /// 縁の色（premultiplied。0〜1）。
    edge: [f32; 4],
    /// 写す深さの手前の限り（芯の `NEAR`）・縁の太さ（画面の点の単位）・床の高さ（箱の中の z）・落とし線の濃さ。
    misc: [f32; 4],
    /// 時の窓の始めと終わり（期間の初めからの秒）・窓が在れば 1（無ければ 0。始めと終わりは見ない）・窓の外の点の濃さ。
    window: [f32; 4],
    /// 窓の外の点の塗りの色（0〜1。不透明）。
    outside: [f32; 4],
    /// 霞の始まりの深さ・始まりから終わりまでの長さの逆数・点の塗りの霞・値を表さない物（縁・足跡・落とし線）の霞。
    haze: [f32; 4],
    /// 地の色（0〜1。不透明）。霞は、ここへ寄せる。
    ground: [f32; 4],
    /// 足跡の色（premultiplied。0〜1）。
    foot: [f32; 4],
}

// uniform は 16 byte ごとに並ぶ（WGSL の vec4 と mat4x4 の並び）。
const _: () = assert!(size_of::<Uniform>().is_multiple_of(16));

impl Uniform {
    /// 時の窓が在るか。
    pub(crate) fn windowed(&self) -> bool {
        self.window[2] > 0.5
    }
}

/// 描く先の形 `format` に合う、fragment shader の入口の名。
pub(crate) fn fragment(format: wgpu::TextureFormat) -> &'static str {
    if format.is_srgb() {
        "fs_linear"
    } else {
        "fs_gamma"
    }
}

/// 色を linear にする WGSL（丸と立体の shader の後ろに足す）。
pub(crate) const TO_LINEAR: &str = r#"
fn linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c < vec3<f32>(0.04045));
}

// 描く先が sRGB の形の時（GPU が gamma に戻す）。premultiplied のまま、色を linear にして出す。
fn to_linear(c: vec4<f32>) -> vec4<f32> {
    if (c.a <= 0.0) {
        return c;
    }
    return vec4<f32>(linear(c.rgb / c.a) * c.a, c.a);
}
"#;

const SHADER: &str = r#"
struct U {
    m: mat4x4<f32>,
    frame: vec4<f32>,
    edge: vec4<f32>,
    misc: vec4<f32>,
    window: vec4<f32>,
    outside: vec4<f32>,
    haze: vec4<f32>,
    ground: vec4<f32>,
    foot: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;

struct Out {
    @builtin(position) pos: vec4<f32>,
    // 円の中心からの位置（画素）。
    @location(0) off: vec2<f32>,
    // 塗りの円の半径（画素）。
    @location(1) r: f32,
    @location(2) fill: vec4<f32>,
    // 塗りと縁に掛ける濃さ（窓の内は 1）。
    @location(3) fade: f32,
    // 霞の深さ（いちばん手前で 0、いちばん奥で 1。窓の外の点は、もう薄いので 0）。
    @location(4) depth: f32,
};

// 目からの深さ `w` の所の、霞の深さ。
fn deep(w: f32) -> f32 {
    return clamp((w - u.haze.x) * u.haze.y, 0.0, 1.0);
}

// 窓の外（窓が在り、[始め, 終わり) の外）か。
fn is_outside(t: f32) -> bool {
    return u.window.z > 0.5 && (t < u.window.x || t >= u.window.y);
}

@vertex
fn vs(@builtin(vertex_index) v: u32, @location(0) at: vec3<f32>, @location(1) radius: f32,
      @location(2) fill: vec4<f32>, @location(3) t: f32) -> Out {
    var corners = array<vec2<f32>, 4>(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(1.0, 1.0));
    let corner = corners[v];
    // 芯の行列は行ごとの配列なので、列ごとに読む mat4x4 では、左から掛ける（CPU の写しと同じ値）。
    let clip = vec4<f32>(at, 1.0) * u.m;
    // 芯の Eye::apparent と同じ遠近: 半径 × 目の距離 / 深さ（深さは NEAR より手前を NEAR として見る）。
    let ppp = u.frame.z;
    let r = radius * u.frame.w / max(clip.w, u.misc.x) * ppp;
    // 四角は、塗りの円と縁と、縁の端を滑らかにする 1 画素を覆う。
    let reach = r + u.misc.y * ppp + 1.0;
    let shift = corner * reach / ppp * 2.0 / u.frame.xy * clip.w;
    var out: Out;
    out.pos = vec4<f32>(clip.x + shift.x, clip.y + shift.y, clip.z, clip.w);
    out.off = corner * reach;
    out.r = r;
    // 窓の外（窓が在り、[始め, 終わり) の外）の点は、灰で薄く描く。
    let outside = is_outside(t);
    out.fill = select(fill, u.outside, outside);
    out.fade = select(1.0, u.window.w, outside);
    out.depth = select(deep(clip.w), 0.0, outside);
    return out;
}

// premultiplied の色を、地の色へ `k` だけ寄せる（濃さは替えない）。
fn hazed(c: vec4<f32>, k: f32) -> vec4<f32> {
    return vec4<f32>(mix(c.rgb, u.ground.rgb * c.a, k), c.a);
}

// Painter の円と同じ見た目: 半径までを塗り、その外に太さ misc.y の縁（塗りの外側）。端は 1 画素で滑らかにする。
fn shade(i: Out) -> vec4<f32> {
    let d = length(i.off);
    let width = u.misc.y * u.frame.z;
    let cover = clamp(i.r + width + 0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) {
        discard;
    }
    let rim = clamp(d - i.r + 0.5, 0.0, 1.0);
    let fill = hazed(i.fill, i.depth * u.haze.z);
    let edge = hazed(u.edge, i.depth * u.haze.w);
    return mix(fill, edge, rim) * cover * i.fade;
}

// 点の足跡と落とし線。
struct Mark {
    @builtin(position) pos: vec4<f32>,
    // 足跡の中心からの位置（端で 1）。線では 0。
    @location(0) off: vec2<f32>,
    @location(1) color: vec4<f32>,
};

// 描かない印（枠の外へ出す）。
fn no_mark() -> Mark {
    return Mark(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec2<f32>(0.0), vec4<f32>(0.0));
}

// 足跡: 点の真下の床に寝かせた、点と同じ半径の丸。
@vertex
fn vs_foot(@builtin(vertex_index) v: u32, @location(0) at: vec3<f32>, @location(1) radius: f32,
           @location(3) t: f32) -> Mark {
    if (is_outside(t)) {
        return no_mark();
    }
    let corner = vec2<f32>(f32(v & 1u) * 2.0 - 1.0, f32(v >> 1u) * 2.0 - 1.0);
    // 目の距離の所での、画面の 1 点の、箱の中の長さ。
    let point = u.frame.w * 2.0 / (length(u.m[1].xyz) * max(u.frame.y, 1.0));
    let clip = vec4<f32>(at.xy + corner * radius * point, u.misc.z, 1.0) * u.m;
    let center = vec4<f32>(at.xy, u.misc.z, 1.0) * u.m;
    return Mark(clip, corner, hazed(u.foot, deep(center.w) * u.haze.w));
}

// 落とし線: 点の中心から足跡の中心まで、太さ 1（画面の点の単位）の線。床の同じ升の点が 2 つを越えたら、その数で割って薄くする
// （線が集まっても、幕のように埋まらない）。
@vertex
fn vs_drop(@builtin(vertex_index) v: u32, @location(0) at: vec3<f32>, @location(2) fill: vec4<f32>,
           @location(3) t: f32, @location(4) crowd: f32) -> Mark {
    let a = vec4<f32>(at, 1.0) * u.m;
    let b = vec4<f32>(at.xy, u.misc.z, 1.0) * u.m;
    // どちらかの端が目の手前の限りより近い線は、写せないので描かない。
    if (is_outside(t) || min(a.w, b.w) < u.misc.x) {
        return no_mark();
    }
    let along = (b.xy / b.w - a.xy / a.w) * u.frame.xy;
    let side = vec2<f32>(-along.y, along.x) / max(length(along), 1e-6);
    let end = select(a, b, (v >> 1u) == 1u);
    let shift = side * (f32(v & 1u) * 2.0 - 1.0) / u.frame.xy * end.w;
    let color = hazed(fill, deep(end.w) * u.haze.w) * u.misc.w * min(2.0 / max(crowd, 1.0), 1.0);
    return Mark(vec4<f32>(end.xy + shift, end.zw), vec2<f32>(0.0), color);
}

fn mark(i: Mark) -> vec4<f32> {
    return i.color * (1.0 - smoothstep(0.5, 1.0, length(i.off)));
}

@fragment
fn fs_gamma_mark(i: Mark) -> @location(0) vec4<f32> {
    return mark(i);
}

@fragment
fn fs_linear_mark(i: Mark) -> @location(0) vec4<f32> {
    return to_linear(mark(i));
}

// 深さだけの描き: 塗りの芯（覆いが 1 で、縁の混ざらない所）だけを残す。色は書かない（pipeline の write_mask が空）。
// 窓の外の点（fade が 1 より小さい）は深さを書かない: 薄い灰の点が、奥の窓の内の点を消さない（Painter と同じく透けて見える）。
@fragment
fn fs_depth(i: Out) -> @location(0) vec4<f32> {
    if (i.fade < 1.0 || length(i.off) > i.r - 0.5) {
        discard;
    }
    return vec4<f32>(0.0);
}

// 色の描き: 窓の内の点だけの回と、窓の外の点（fade が 1 より小さい）だけの回に分ける。
fn only(i: Out, outside: bool) {
    if ((i.fade < 1.0) != outside) {
        discard;
    }
}

// 描く先が gamma の形（eframe が選ぶ Rgba8Unorm・Bgra8Unorm）の時。egui の色をそのまま出す。
@fragment
fn fs_gamma(i: Out) -> @location(0) vec4<f32> {
    only(i, false);
    return shade(i);
}

@fragment
fn fs_gamma_outside(i: Out) -> @location(0) vec4<f32> {
    only(i, true);
    return shade(i);
}

@fragment
fn fs_linear(i: Out) -> @location(0) vec4<f32> {
    only(i, false);
    return to_linear(shade(i));
}

@fragment
fn fs_linear_outside(i: Out) -> @location(0) vec4<f32> {
    only(i, true);
    return to_linear(shade(i));
}
"#;

/// GPU に置く物（eframe の描き手の `callback_resources` に置き、callback が引く）。
struct Resources {
    /// 窓の内の点の芯の深さだけ・窓の内の点の色・窓の外の点の色。
    depth: wgpu::RenderPipeline,
    pipeline: wgpu::RenderPipeline,
    outside: wgpu::RenderPipeline,
    /// 点の足跡と、落とし線（点の色より先に描く）。
    foot: wgpu::RenderPipeline,
    drop: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    instances: wgpu::Buffer,
    /// 点ごとの混み方（`instances` と同じ並び）と、その版（[`Gpu::crowds_version`]）。
    crowds: wgpu::Buffer,
    crowds_version: u64,
    /// `instances` と `crowds` に入る点の数。
    capacity: usize,
    /// GPU に在る点の数と、その版（[`Gpu::version`] と同じなら、送り直さない）。
    count: u32,
    version: u64,
    /// egui の枠の色の形。
    format: wgpu::TextureFormat,
    /// 立体の描き（初めて形を選んだ時に作る。形を選ばなければ作らない）。
    solid: Option<Solid>,
}

/// 初めに取る、点の buffer の大きさ（点の数）。足りなければ、2 の冪で取り直す。
const FIRST_CAPACITY: usize = 1024;

fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("heptascope の点"),
        size: (capacity * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn crowd_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("heptascope の点の混み方"),
        size: (capacity * size_of::<f32>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// GPU の描き手。点の値（CPU の側）を持ち、替わるたびに版を進める。GPU に送るのは、版が替わった枚の callback だけ
/// （egui が枚を捨てて描き直しても、点は描き手に残るので、次の枚で送る）。
pub(crate) struct Gpu {
    points: Arc<Vec<Instance>>,
    version: u64,
    /// `points` の並びの、[`Dots`] の番号。
    order: Vec<usize>,
    /// 点ごとの混み方（`points` と同じ並び）・その版・数えた時の窓。
    crowds: Arc<Vec<f32>>,
    crowds_version: u64,
    window: Option<[f32; 2]>,
    /// 形を選んでいれば、形ごとの、点の並びの初めと数（点は形の番号の順に並ぶ）。
    parts: Option<Parts>,
    /// egui の描き手（[`Resources`] の置き場）。
    renderer: Arc<RwLock<egui_wgpu::Renderer>>,
    /// 立体の絵（枠と同じ大きさ）を GPU に持たせているか。
    holding: bool,
}

impl std::fmt::Debug for Gpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gpu")
            .field("points", &self.points.len())
            .field("version", &self.version)
            .field("parts", &self.parts)
            .finish_non_exhaustive()
    }
}

impl Gpu {
    /// eframe の wgpu の描き手（`CreationContext::wgpu_render_state`）に、点の pipeline と buffer を作って置く。
    pub(crate) fn new(state: &egui_wgpu::RenderState) -> Self {
        let device = &state.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("heptascope の点"),
            source: wgpu::ShaderSource::Wgsl(format!("{SHADER}{TO_LINEAR}").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("heptascope の点"),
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("heptascope の点"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Unorm8x4, 3 => Float32];
        let crowd = wgpu::vertex_attr_array![4 => Float32];
        let fragment = fragment(state.target_format);
        // 点の pipeline。`vertex` と `entry` は vertex と fragment の入口、`write_depth` は深さを書くか、`colors` は色を書くか。
        let make = |label: &str, vertex: &str, entry: &str, write_depth: bool, colors: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Instance>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &attributes,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<f32>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &crowd,
                        }),
                    ],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: state.target_format,
                        // egui と同じ premultiplied の重ね方。
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: if colors {
                            wgpu::ColorWrites::ALL
                        } else {
                            wgpu::ColorWrites::empty()
                        },
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                // 深さの buffer は eframe が持つ（WebOptions の depth_buffer。毎枚、消してから egui を描く）。
                // 深さだけの描きは芯の深さを書き（手前の点が勝つ）、ほかは書かずに比べる（自分の芯と同じ深さも通す）。
                depth_stencil: egui_wgpu::depth_format_from_bits(DEPTH_BITS, 0).map(|format| {
                    wgpu::DepthStencilState {
                        format,
                        depth_write_enabled: Some(write_depth),
                        depth_compare: Some(if write_depth {
                            wgpu::CompareFunction::Less
                        } else {
                            wgpu::CompareFunction::LessEqual
                        }),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let depth = make("heptascope の点の深さ", "vs", "fs_depth", true, false);
        let pipeline = make("heptascope の点", "vs", fragment, false, true);
        let outside = make(
            "heptascope の窓の外の点",
            "vs",
            &format!("{fragment}_outside"),
            false,
            true,
        );
        let mark = format!("{fragment}_mark");
        let foot = make("heptascope の点の足跡", "vs_foot", &mark, false, true);
        let drop = make("heptascope の落とし線", "vs_drop", &mark, false, true);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("heptascope の目"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("heptascope の目"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        state.renderer.write().callback_resources.insert(Resources {
            depth,
            pipeline,
            outside,
            foot,
            drop,
            uniform,
            bind,
            instances: instance_buffer(device, FIRST_CAPACITY),
            crowds: crowd_buffer(device, FIRST_CAPACITY),
            crowds_version: 0,
            capacity: FIRST_CAPACITY,
            count: 0,
            version: 0,
            format: state.target_format,
            solid: None,
        });
        Self {
            points: Arc::default(),
            version: 0,
            order: Vec::new(),
            crowds: Arc::default(),
            crowds_version: 0,
            window: None,
            parts: None,
            renderer: Arc::clone(&state.renderer),
            holding: false,
        }
    }

    /// 描く点の並び（絞りに合う点だけの、[`Dots`] の番号）。形を選んでいれば、形の番号の順に並べ、形ごとの初めと数も返す。
    fn order(dots: &Dots) -> (Vec<usize>, Option<Parts>) {
        // 絞りに合わない点は送らない（絞りが替わると、点を作り直して送り直す）。
        let shown = (0..dots.at.len()).filter(|&i| dots.shown[i]);
        let Some(form) = &dots.form else {
            return (shown.collect(), None);
        };
        let mut order: Vec<usize> = shown.collect();
        order.sort_by_key(|&i| form[i]);
        let mut parts: Parts = [(0, 0); FORMS];
        for &i in &order {
            parts[usize::from(form[i])].1 += 1;
        }
        let mut start = 0;
        for part in &mut parts {
            part.0 = start;
            start += part.1;
        }
        (order, Some(parts))
    }
}

impl Renderer for Gpu {
    fn draw(&mut self, painter: &egui::Painter, scene: Scene<'_>) {
        let dots = scene.dots;
        if scene.fresh {
            (self.order, self.parts) = Self::order(dots);
            let instance = |&i: &usize| Instance {
                at: dots.at[i],
                radius: dots.radius[i],
                fill: dots.fill[i].to_array(),
                t: dots.t[i],
            };
            self.points = Arc::new(self.order.iter().map(instance).collect());
            self.version += 1;
        }
        if scene.fresh || self.window != scene.window {
            let crowds = dots.crowds(scene.window);
            self.crowds = Arc::new(self.order.iter().map(|&i| crowds[i]).collect());
            self.crowds_version += 1;
            self.window = scene.window;
        }
        if self.parts.is_some() {
            self.holding = true;
        } else {
            self.release();
        }
        let edge = EDGE.to_normalized_gamma_f32();
        let [near, far] = scene.haze;
        let uniform = Uniform {
            matrix: scene.matrix,
            frame: [
                scene.rect.width(),
                scene.rect.height(),
                painter.ctx().pixels_per_point(),
                scene.distance,
            ],
            edge,
            misc: [NEAR, 1.0, scene.floor, DROP_FADE],
            window: match scene.window {
                Some([from, to]) => [from, to, 1.0, OUTSIDE_FADE],
                None => [0.0, 0.0, 0.0, OUTSIDE_FADE],
            },
            outside: OUTSIDE.to_normalized_gamma_f32(),
            haze: [near, 1.0 / (far - near).max(1e-6), HAZE, HAZE_PLAIN],
            ground: BG.to_normalized_gamma_f32(),
            foot: FOOT.to_normalized_gamma_f32().map(|x| x * FOOT_FADE),
        };
        painter.add(egui_wgpu::Callback::new_paint_callback(
            scene.rect,
            Draw {
                uniform,
                points: Arc::clone(&self.points),
                version: self.version,
                crowds: Arc::clone(&self.crowds),
                crowds_version: self.crowds_version,
                parts: self.parts,
                rect: scene.rect,
            },
        ));
    }

    fn release(&mut self) {
        if std::mem::take(&mut self.holding)
            && let Some(r) = self
                .renderer
                .write()
                .callback_resources
                .get_mut::<Resources>()
            && let Some(solid) = &mut r.solid
        {
            solid.release();
        }
    }
}

/// 1 枚の点の描き（egui の paint callback）。
struct Draw {
    uniform: Uniform,
    points: Arc<Vec<Instance>>,
    version: u64,
    crowds: Arc<Vec<f32>>,
    crowds_version: u64,
    parts: Option<Parts>,
    rect: egui::Rect,
}

impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = resources.get_mut::<Resources>() else {
            return Vec::new();
        };
        // 点を送るのは、版が替わった時だけ。
        if r.version != self.version {
            if self.points.len() > r.capacity {
                r.capacity = self.points.len().next_power_of_two();
                r.instances = instance_buffer(device, r.capacity);
                r.crowds = crowd_buffer(device, r.capacity);
            }
            if !self.points.is_empty() {
                queue.write_buffer(&r.instances, 0, bytemuck::cast_slice(&self.points));
            }
            r.count = u32::try_from(self.points.len()).unwrap_or(u32::MAX);
            r.version = self.version;
        }
        // 混み方は、点を送り直した枚と、時の窓が動いた枚（点が替われば、混み方の版も必ず進む）。
        if r.crowds_version != self.crowds_version {
            if !self.crowds.is_empty() {
                queue.write_buffer(&r.crowds, 0, bytemuck::cast_slice(&self.crowds));
            }
            r.crowds_version = self.crowds_version;
        }
        if let Some(parts) = &self.parts {
            // egui が callback の枠を画素に直すのと同じ計算（重ねる絵を、画素ごとに合わせる）。
            let frame = egui::PaintCallbackInfo {
                viewport: self.rect,
                clip_rect: self.rect,
                pixels_per_point: screen.pixels_per_point,
                screen_size_px: screen.size_in_pixels,
            }
            .viewport_in_pixels();
            let size = [frame.width_px, frame.height_px].map(|x| u32::try_from(x).unwrap_or(0));
            r.solid
                .get_or_insert_with(|| Solid::new(device, queue, r.format))
                .prepare(
                    device,
                    queue,
                    encoder,
                    self.uniform,
                    size,
                    &r.instances,
                    parts,
                );
        }
        // 足跡と落とし線は、形を選んでいる時も、丸の道と同じ物を描く。
        queue.write_buffer(&r.uniform, 0, bytemuck::bytes_of(&self.uniform));
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(r) = resources.get::<Resources>() else {
            return;
        };
        if r.count == 0 {
            return;
        }
        pass.set_bind_group(0, &r.bind, &[]);
        pass.set_vertex_buffer(0, r.instances.slice(..));
        pass.set_vertex_buffer(1, r.crowds.slice(..));
        let mut run = |pipelines: &[&wgpu::RenderPipeline]| {
            for pipeline in pipelines {
                pass.set_pipeline(pipeline);
                pass.draw(0..4, 0..r.count);
            }
        };
        // 足跡と落とし線は、点の色より先に描く（どの点の上にも線を引かず、点の色を濁さない）。
        if self.parts.is_some() {
            run(&[&r.foot, &r.drop]);
            if let Some(solid) = &r.solid {
                solid.paint(pass);
            }
            return;
        }
        // 窓の内の点の芯の深さだけを書き、足跡・落とし線・窓の内の点の色・窓の外の点の色の順に重ねる（深さは比べるだけ）。
        run(&[&r.depth, &r.foot, &r.drop, &r.pipeline, &r.outside]);
    }
}
