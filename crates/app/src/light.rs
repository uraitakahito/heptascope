//! 空間の点の、光を計算する描き方。1 枚を、いくつもの段に分けて GPU で描く（段 = 「どの絵を読み、どの shader で、どの絵に書くか」）。
//!
//! - ここに在るのは、段の並び（[`Plan`]）・絵の形（[`Image::spec`]）・shader の字（[`code`]）・毎枚送る値（[`Eye`]）だけで、どれも
//!   ただの値。だから native の試験が、shader の書き誤りと、段と shader の食い違いを見つける（書き誤った shader は、ブラウザでは
//!   誤りを出さずに空の絵になることがある）。GPU に渡して動かすのは [`run`]（wasm の時だけ）。
//! - 足す所は 4 つに分けてある: 形（`light/point.wgsl` の `surface`）・材質と灯り（`light/lamp.wgsl`）・段の並び（この file の表）。
//! - 初めの段（形）は、点 1 つを四角 1 枚で描き、画素ごとに玉か立体の面を計算して、色・向き・深さを別々の絵に書く。だから、後の段は
//!   見えている画素の分だけを計算し、点が増えても重くなりにくい。
//! - 点の位置と大きさは、CPU の写し（[`heptascope_core::project`]・[`heptascope_core::Eye::apparent`]）と同じ決まり。指の当たり・選んだ点の
//!   枠・軸と、同じ所に写る。
//! - 小数の絵（[`Format::Rgba16F`]・[`Format::R32F`]）に描けない環境（WebGL2 で `EXT_color_buffer_float` の無い物）では動かない。
//!   その時は、空間の画面が知らせを出す（[`crate::Renderer::able`]）。
#[cfg(target_arch = "wasm32")]
mod run;

#[cfg(target_arch = "wasm32")]
pub(crate) use run::{DEPTH_BITS, Light};

use heptascope_core::Matrix;
use heptascope_core::space::NEAR;

use crate::form::{self, FORMS, RING, RING_INNER};
use crate::space::Scene;

/// 形を選んでいない時の点（丸い玉）の、形の番号。
pub(crate) const BALL: usize = FORMS;

/// 絵の画素の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    /// 0〜1 の 4 つの値（8 bit ずつ）。
    Rgba8,
    /// 小数の 4 つの値（16 bit ずつ）。
    Rgba16F,
    /// 小数の値 1 つ（32 bit）。
    R32F,
    /// 深さ（重なりを決める。24 bit）。
    Depth,
}

/// 段が書き、後の段が読む絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Image {
    /// 真上から見た、点の床からの高さ（点が無ければ 0）。
    Top,
    /// 真上から見た絵の重なり。
    TopDepth,
    /// 見えている点の色（gamma の値）。点の在る画素で a が 1。
    Color,
    /// 見えている面の向きと、丸い玉か。
    Normal,
    /// 見えている面の、目からの深さ（点が無ければ 0）。
    Distance,
    /// 形の段の重なり。
    Depth,
    /// 光の量（linear。1 を越えうる）。点の在る画素で a が 1。
    Lit,
    /// 真上の灯りが当たる割合と、まわりの開け具合（ぼかす前と後）。
    RawSoft,
    Soft,
    /// 止まっている間の枚を重ねた、光の量。
    Sum,
    /// にじみ（枠の半分から、半分ずつ小さく）。
    Glow1,
    Glow2,
    Glow3,
    Glow4,
    Glow5,
}

impl Image {
    /// みな（[`Image`] の番号の順）。
    pub(crate) const ALL: [Self; 15] = [
        Self::Top,
        Self::TopDepth,
        Self::Color,
        Self::Normal,
        Self::Distance,
        Self::Depth,
        Self::Lit,
        Self::RawSoft,
        Self::Soft,
        Self::Sum,
        Self::Glow1,
        Self::Glow2,
        Self::Glow3,
        Self::Glow4,
        Self::Glow5,
    ];

    /// 画素の形。
    pub(crate) fn format(self) -> Format {
        match self {
            Self::Color | Self::RawSoft | Self::Soft => Format::Rgba8,
            Self::Top | Self::Distance => Format::R32F,
            Self::TopDepth | Self::Depth => Format::Depth,
            _ => Format::Rgba16F,
        }
    }

    /// 大きさ（画素）。`frame` は描く枠、`top` は真上から見た絵の 1 辺（[`Plan::top`]）。
    pub(crate) fn size(self, frame: [u32; 2], top: u32) -> [u32; 2] {
        let shrunk = |times: u32| frame.map(|x| x.div_ceil(1 << times));
        match self {
            Self::Top | Self::TopDepth => [top; 2],
            Self::RawSoft | Self::Soft | Self::Glow1 => shrunk(1),
            Self::Glow2 => shrunk(2),
            Self::Glow3 => shrunk(3),
            Self::Glow4 => shrunk(4),
            Self::Glow5 => shrunk(5),
            _ => frame,
        }
    }
}

/// 段が描く物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Draws {
    /// 枠の全面を 1 枚で（vertex の入口は `vs_full`）。
    Full,
    /// 点ごとに四角 1 枚（vertex の入口の名）。
    Points(&'static str),
}

/// 段が、書く絵をどう扱うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Onto {
    /// 0 で消してから書く（深さは、いちばん遠くで消してから、近い物を残す）。
    Cleared,
    /// 前の段が書いた物に、光の量を足す（まだ誰も書いていない絵なら、0 に足す）。深さは比べるだけで、書かない。
    Added,
    /// 前の段が書いた物と比べて、色ごとに明るい方を残す（深さは [`Onto::Added`] と同じ）。いくつ重ねても、いちばん明るい 1 つより
    /// 明るくならず、描く順にもよらない。
    Brightest,
    /// 前の枚までの平均に、今の枚を同じ重みで混ぜる（止まって `n` 枚目なら 1 / (n + 1)）。
    Averaged,
    /// [`Onto::Cleared`] と同じ書き方で、点・時の窓・床の側・点の大きさが替わった枚だけ描く（目を動かしても替わらない絵）。
    Kept,
}

impl Plan {
    /// 段 `k` より前の段が、絵 `image`（深さも）に書いたか。書いていなければ、段 `k` が消してから描く。
    pub(crate) fn written(&self, k: usize, image: Image) -> bool {
        let wrote = |pass: &Pass| pass.writes.contains(&image) || pass.depth == Some(image);
        self.passes[..k].iter().any(wrote)
    }
}

impl Onto {
    /// 前の段が書いた絵に重ねるか。
    pub(crate) fn over(self) -> bool {
        matches!(self, Self::Added | Self::Brightest)
    }
}

/// 段 1 つ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pass {
    pub(crate) name: &'static str,
    /// shader の字（[`code`] が、どの段も使う物を前に足す）。
    pub(crate) shader: &'static str,
    pub(crate) draws: Draws,
    /// fragment の入口の名。
    pub(crate) fragment: &'static str,
    /// 読む絵（並びの番号が、shader の `@group(1) @binding(番号)`）。
    pub(crate) reads: &'static [Image],
    /// 書く絵（並びの番号が、shader の `@location(番号)`）。空なら、egui の枠に重ねる。
    pub(crate) writes: &'static [Image],
    /// 重なりを決める深さの絵。
    pub(crate) depth: Option<Image>,
    pub(crate) onto: Onto,
}

/// 描き方 1 つ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plan {
    pub(crate) passes: &'static [Pass],
    /// 真上から見た絵の 1 辺（画素）。
    pub(crate) top: u32,
    /// 止まっている間に重ねる枚の数（1 なら重ねない）。描き終えたら、替わる物が無い間は、見せる段だけを描く。
    pub(crate) still: u32,
}

const TOP: Pass = Pass {
    name: "真上からの高さ",
    shader: include_str!("light/top.wgsl"),
    draws: Draws::Points("vs_top"),
    fragment: "fs_top",
    reads: &[],
    writes: &[Image::Top],
    depth: Some(Image::TopDepth),
    onto: Onto::Kept,
};

const SHAPE: Pass = Pass {
    name: "形",
    shader: include_str!("light/shape.wgsl"),
    draws: Draws::Points("vs_shape"),
    fragment: "fs_shape",
    reads: &[],
    writes: &[Image::Color, Image::Normal, Image::Distance],
    depth: Some(Image::Depth),
    onto: Onto::Cleared,
};

const LINE: Pass = Pass {
    name: "落とし線",
    shader: include_str!("light/line.wgsl"),
    draws: Draws::Points("vs_line"),
    fragment: "fs_line",
    reads: &[],
    writes: &[Image::Lit],
    depth: Some(Image::Depth),
    // 混んだ所で何十本と重なっても光らないように、線どうしは明るい方だけを残す。床と点の光は、後の光の段がこの上に足す（だから、
    // 光の段より前に描く。後に描くと、暗い線が床の光に負けて消える）。
    onto: Onto::Brightest,
};

const GLASS: Pass = Pass {
    name: "ガラス",
    shader: include_str!("light/glass.wgsl"),
    draws: Draws::Points("vs_glass"),
    fragment: "fs_glass",
    reads: &[],
    writes: &[Image::Lit],
    depth: Some(Image::Depth),
    onto: Onto::Brightest,
};

/// 描く先が sRGB の形の時の、見せる段の入口（ほかの時は [`Pass::fragment`]）。
pub(crate) const SHOW_LINEAR: &str = "fs_show_linear";

/// 軽い描き方: 影は 1 か所だけを引き、陰は計算しない。
pub(crate) const LITE: Plan = Plan {
    top: 1024,
    still: 1,
    passes: &[
        TOP,
        SHAPE,
        LINE,
        Pass {
            name: "光（軽い）",
            shader: include_str!("light/lite.wgsl"),
            fragment: "fs_lite",
            reads: &[Image::Color, Image::Normal, Image::Distance, Image::Top],
            writes: &[Image::Lit],
            onto: Onto::Added,
            ..FULL_SCREEN
        },
        GLASS,
        Pass {
            name: "見せる",
            shader: concat!(
                include_str!("light/show_plain.wgsl"),
                include_str!("light/show.wgsl")
            ),
            fragment: "fs_show",
            reads: &[Image::Lit],
            onto: Onto::Added,
            ..FULL_SCREEN
        },
    ],
};

/// きれいな描き方: 柔らかい影と陰を足し、止まっている間に重ねて、明るい所をにじませる。
pub(crate) const FULL: Plan = Plan {
    top: 2048,
    still: 64,
    passes: &[
        TOP,
        SHAPE,
        LINE,
        Pass {
            name: "影・陰",
            shader: concat!(
                include_str!("light/half.wgsl"),
                include_str!("light/shade.wgsl")
            ),
            fragment: "fs_shade",
            reads: &[Image::Normal, Image::Distance, Image::Top],
            writes: &[Image::RawSoft],
            ..FULL_SCREEN
        },
        Pass {
            name: "ぼかし",
            shader: concat!(
                include_str!("light/half.wgsl"),
                include_str!("light/blur.wgsl")
            ),
            fragment: "fs_blur",
            reads: &[Image::Normal, Image::Distance, Image::RawSoft],
            writes: &[Image::Soft],
            ..FULL_SCREEN
        },
        Pass {
            name: "光（きれい）",
            shader: concat!(
                include_str!("light/half.wgsl"),
                include_str!("light/full.wgsl")
            ),
            fragment: "fs_full",
            reads: &[
                Image::Color,
                Image::Normal,
                Image::Distance,
                Image::Soft,
                Image::Top,
            ],
            writes: &[Image::Lit],
            onto: Onto::Added,
            ..FULL_SCREEN
        },
        GLASS,
        Pass {
            name: "重ねる",
            shader: include_str!("light/average.wgsl"),
            fragment: "fs_average",
            reads: &[Image::Lit],
            writes: &[Image::Sum],
            onto: Onto::Averaged,
            ..FULL_SCREEN
        },
        Pass {
            fragment: "fs_bright",
            ..shrink(&[Image::Sum], &[Image::Glow1])
        },
        shrink(&[Image::Glow1], &[Image::Glow2]),
        shrink(&[Image::Glow2], &[Image::Glow3]),
        shrink(&[Image::Glow3], &[Image::Glow4]),
        shrink(&[Image::Glow4], &[Image::Glow5]),
        widen(&[Image::Glow5], &[Image::Glow4]),
        widen(&[Image::Glow4], &[Image::Glow3]),
        widen(&[Image::Glow3], &[Image::Glow2]),
        widen(&[Image::Glow2], &[Image::Glow1]),
        Pass {
            name: "見せる（にじみ）",
            shader: concat!(
                include_str!("light/show_glow.wgsl"),
                include_str!("light/show.wgsl")
            ),
            fragment: "fs_show",
            reads: &[Image::Sum, Image::Glow1],
            onto: Onto::Added,
            ..FULL_SCREEN
        },
    ],
};

/// 枠の全面を 1 枚で描く段の、よくある形。
const FULL_SCREEN: Pass = Pass {
    name: "",
    shader: "",
    draws: Draws::Full,
    fragment: "",
    reads: &[],
    writes: &[],
    depth: None,
    onto: Onto::Cleared,
};

/// にじみを、半分に縮める段。
const fn shrink(reads: &'static [Image], writes: &'static [Image]) -> Pass {
    Pass {
        name: "にじみを縮める",
        shader: include_str!("light/glow.wgsl"),
        fragment: "fs_shrink",
        reads,
        writes,
        ..FULL_SCREEN
    }
}

/// にじみを、倍に広げて足す段。
const fn widen(reads: &'static [Image], writes: &'static [Image]) -> Pass {
    Pass {
        name: "にじみを広げる",
        shader: include_str!("light/glow.wgsl"),
        fragment: "fs_widen",
        reads,
        writes,
        onto: Onto::Added,
        ..FULL_SCREEN
    }
}

/// 段 `pass` の shader の字: どの段も使う物に、点を描く段なら形の計算を足し、灯りと材質と、その段の物を続ける。
pub(crate) fn code(pass: &Pass) -> String {
    let mut code = include_str!("light/eye.wgsl").to_owned();
    if matches!(pass.draws, Draws::Points(_)) {
        code += &forms();
        code += include_str!("light/point.wgsl");
    }
    code + include_str!("light/lamp.wgsl") + pass.shader
}

/// 形（[`crate::form`]）を、WGSL の定数にする: 立体の面の平面 `PLANES` を形の番号の順に並べ、形 `k` の面は `FIRST[k]` から
/// `FIRST[k + 1]` の前まで。`REACH` は、絵がすっぽり入る円の半径。
fn forms() -> String {
    let mut planes = Vec::new();
    let mut first = vec![0];
    for form in 0..RING {
        planes.extend(form::planes(form));
        first.push(planes.len());
    }
    let list = |parts: Vec<String>| parts.join(", ");
    let floats = |v: &[f32]| list(v.iter().map(|x| format!("{x:?}")).collect());
    format!(
        "const RING = {RING};\nconst BALL = {BALL};\n\
         const RING_MIDDLE = {:?};\nconst RING_HALF = {:?};\n\
         const PLANES = array<vec4<f32>, {}>({});\n\
         const FIRST = array<i32, {}>({});\n\
         const REACH = array<f32, {}>({});\n",
        (1.0 + RING_INNER) / 2.0,
        (1.0 - RING_INNER) / 2.0,
        planes.len(),
        list(
            planes
                .iter()
                .map(|p| format!("vec4<f32>({})", floats(p)))
                .collect()
        ),
        first.len(),
        list(first.iter().map(usize::to_string).collect()),
        BALL + 1,
        floats(&(0..=BALL).map(form::reach).collect::<Vec<_>>()),
    )
}

/// 毎枚送る値（`light/eye.wgsl` の `Eye` と同じ並び）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(target_arch = "wasm32", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub(crate) struct Eye {
    /// 芯の目の行列（行ごと）。
    matrix: Matrix,
    /// 目から見た右・上・手前（世界の向き。長さ 1）。`right` の 4 つ目は、目の距離の所での、画面の 1 点の世界の長さ。
    right: [f32; 4],
    up: [f32; 4],
    back: [f32; 4],
    /// 目の位置と、写す深さの手前の限り（芯の [`NEAR`]）。
    place: [f32; 4],
    /// 箱の半分の幅（3 つの軸）と、床が箱の下の面なら 1、上の面なら -1。
    room: [f32; 4],
    /// 描く枠の幅と高さ（画素）・画面の 1 点の画素の数・止まってから何枚目か（動いている間は 0）。
    pub(crate) size: [f32; 4],
    /// 時の窓の始めと終わり（期間の初めからの秒）・窓が在れば 1（無ければ 0）・使わない。
    window: [f32; 4],
}

impl Eye {
    /// 1 枚の空間から作る。枠の画素の数（`size`）は、描く時に入れる。
    pub(crate) fn new(scene: &Scene<'_>) -> Self {
        let (matrix, distance) = (scene.matrix, scene.distance);
        // 芯の行列の行は、初めの 3 つの値で見ると、右・上（どちらも写しの倍が掛かる）・深さ・目の向き。
        let length = |v: [f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let unit = |v: [f32; 4], w: f32| {
            let n = length(v);
            [v[0] / n, v[1] / n, v[2] / n, w]
        };
        let point = distance * 2.0 / (length(matrix[1]) * scene.rect.height().max(1.0));
        let back = unit(matrix[3].map(|x| -x), 0.0);
        // 目は、いつも箱の真ん中を見る。
        let [x, y, z, _] = back.map(|x| x * distance);
        let [a, b, c] = scene.dots.edges();
        Self {
            matrix,
            right: unit(matrix[0], point),
            up: unit(matrix[1], 0.0),
            back,
            place: [x, y, z, NEAR],
            room: [a, b, c, if scene.floor > 0.0 { -1.0 } else { 1.0 }],
            size: [0.0; 4],
            window: scene
                .window
                .map_or([0.0; 4], |[from, to]| [from, to, 1.0, 0.0]),
        }
    }
    /// [`Onto::Kept`] の段の絵を決める値（点のほか）: 点の大きさ・床・時の窓。
    #[cfg(target_arch = "wasm32")]
    fn kept(&self) -> [f32; 5] {
        let [from, to, on, _] = self.window;
        [self.right[3], self.room[2] * self.room[3], from, to, on]
    }
}

#[cfg(test)]
mod tests {
    use naga::back::glsl;
    use naga::proc::{BoundsCheckPolicies, Layouter};
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    use naga::{Binding, ShaderStage, TypeInner};

    use super::*;

    /// 段の並びを、名を付けて、みな。
    const PLANS: [(&str, Plan); 2] = [("軽い", LITE), ("きれい", FULL)];

    /// wgpu が使う naga で、WGSL を読んで確かめる。
    fn read(pass: &Pass) -> (naga::Module, naga::valid::ModuleInfo) {
        let code = code(pass);
        let module = naga::front::wgsl::parse_str(&code)
            .unwrap_or_else(|e| panic!("{}: {}", pass.name, e.emit_to_string(&code)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}: {}", pass.name, e.emit_to_string(&code)));
        (module, info)
    }

    fn entries(pass: &Pass) -> Vec<(ShaderStage, &'static str)> {
        let vertex = match pass.draws {
            Draws::Full => "vs_full",
            Draws::Points(name) => name,
        };
        let mut entries = vec![
            (ShaderStage::Vertex, vertex),
            (ShaderStage::Fragment, pass.fragment),
        ];
        if pass.writes.is_empty() {
            entries.push((ShaderStage::Fragment, SHOW_LINEAR));
        }
        entries
    }

    #[test]
    fn shader_は_webgpu_として正しく_webgl2_にも変えられる() {
        for (plan, pass) in PLANS
            .iter()
            .flat_map(|(n, plan)| plan.passes.iter().map(move |p| (n, p)))
        {
            let (module, info) = read(pass);
            for (stage, name) in entries(pass) {
                let options = glsl::Options {
                    version: glsl::Version::Embedded {
                        version: 300,
                        is_webgl: true,
                    },
                    ..Default::default()
                };
                let pipeline = glsl::PipelineOptions {
                    shader_stage: stage,
                    entry_point: name.to_owned(),
                    multiview: None,
                };
                let mut out = String::new();
                glsl::Writer::new(
                    &mut out,
                    &module,
                    &info,
                    &options,
                    &pipeline,
                    BoundsCheckPolicies::default(),
                )
                .and_then(|mut w| w.write())
                .unwrap_or_else(|e| panic!("{plan} の {} の {name}: {e}", pass.name));
                assert!(out.contains("void main()"), "{plan} の {}", pass.name);
            }
        }
    }

    /// 段が読む絵・書く絵の数と、shader の受ける絵・出す値の数が同じ（違えば、GPU の側で pipeline を作れない）。
    #[test]
    fn 段の表と_shader_の読み書きがそろっている() {
        for pass in PLANS.iter().flat_map(|(_, plan)| plan.passes) {
            let (module, info) = read(pass);
            for (k, entry) in module.entry_points.iter().enumerate() {
                let at = info.get_entry_point(k);
                let mut read: Vec<u32> = module
                    .global_variables
                    .iter()
                    .filter(|(handle, _)| !at[*handle].is_empty())
                    .filter_map(|(_, v)| v.binding.as_ref())
                    .filter(|b| b.group == 1)
                    .map(|b| b.binding)
                    .collect();
                read.sort_unstable();
                if entry.name == pass.fragment {
                    let want: Vec<u32> = (0..pass.reads.len() as u32).collect();
                    assert_eq!(read, want, "{}: 読む絵", pass.name);
                    let outs = entry.function.result.as_ref().map_or(0, |result| {
                        match &module.types[result.ty].inner {
                            TypeInner::Struct { members, .. } => members
                                .iter()
                                .filter(|m| matches!(m.binding, Some(Binding::Location { .. })))
                                .count(),
                            _ => 1,
                        }
                    });
                    assert_eq!(outs, pass.writes.len().max(1), "{}: 書く絵", pass.name);
                }
            }
        }
    }

    /// どの段も、前の段が書いた絵だけを読み、自分の書く絵を読まない。終わりの段だけが egui の枠に描く。
    #[test]
    fn 段は_前の段の書いた絵だけを読む() {
        for (plan, all) in PLANS {
            let Plan { passes, still, .. } = all;
            // 重ねる段が在る描き方だけが、止まっている間に続けて描く。
            let averaged = passes.iter().any(|pass| pass.onto == Onto::Averaged);
            assert_eq!(averaged, still > 1, "{plan}");
            let mut written: Vec<Image> = Vec::new();
            for (k, pass) in passes.iter().enumerate() {
                for image in pass.reads {
                    assert!(
                        written.contains(image),
                        "{plan} の {}: {image:?}",
                        pass.name
                    );
                    assert!(!pass.writes.contains(image), "{plan} の {}", pass.name);
                }
                for image in pass.writes {
                    assert_ne!(image.format(), Format::Depth, "{plan} の {}", pass.name);
                }
                for image in pass.writes.iter().chain(&pass.depth) {
                    assert_eq!(all.written(k, *image), written.contains(image));
                }
                // 重ねない段は、まだ誰も書いていない絵に書く。重ねる段は、前の段が書いた深さに照らす。
                let fresh = |image| !written.contains(image);
                assert!(
                    pass.onto.over() || pass.writes.iter().all(fresh),
                    "{plan} の {}",
                    pass.name
                );
                if let Some(depth) = pass.depth {
                    assert_eq!(fresh(&depth), !pass.onto.over(), "{plan} の {}", pass.name);
                    assert_eq!(depth.format(), Format::Depth, "{plan} の {}", pass.name);
                }
                assert_eq!(pass.writes.is_empty(), k + 1 == passes.len(), "{plan}");
                written.extend(pass.writes.iter().chain(&pass.depth));
            }
        }
        for (k, image) in Image::ALL.into_iter().enumerate() {
            assert_eq!(image as usize, k);
        }
    }

    /// 落とし線は、線どうしだけで明るい方を残す（床や点の光と比べると、日なたの床で暗い線が消える）。
    #[test]
    fn 落とし線は_床と点の光より先に描く() {
        for (plan, Plan { passes, .. }) in PLANS {
            let mut lit = passes.iter().filter(|p| p.writes == [Image::Lit]);
            let onto = |p: Option<&Pass>| p.map(|p| (p.name, p.onto));
            assert_eq!(
                onto(lit.next()),
                Some((LINE.name, Onto::Brightest)),
                "{plan}"
            );
            assert_eq!(lit.next().map(|p| p.onto), Some(Onto::Added), "{plan}");
        }
    }

    /// GPU に持つ絵の量（MB）。4K の画面いっぱいに空間を出した時で見る。段や絵を足す時に、増えた量に気づくための物。
    #[test]
    fn 絵の量は_4k_の画面でも_決めた量に収まる() {
        for ((name, plan), most) in PLANS.into_iter().zip([242, 372]) {
            let bytes: usize = Image::ALL
                .into_iter()
                .filter(|image| {
                    let used =
                        |p: &Pass| p.writes.contains(image) || p.depth.as_ref() == Some(image);
                    plan.passes.iter().any(used)
                })
                .map(|image| {
                    let [w, h] = image.size([3840, 2160], plan.top).map(|x| x as usize);
                    let pixel = match image.format() {
                        Format::Rgba16F => 8,
                        Format::Rgba8 | Format::R32F | Format::Depth => 4,
                    };
                    w * h * pixel
                })
                .sum();
            let mb = bytes / 1_000_000;
            assert!(mb <= most, "{name}: {mb} MB");
        }
    }

    #[test]
    fn 毎枚送る値の大きさは_shader_と同じ() {
        let (module, _) = read(&LITE.passes[0]);
        let mut layouter = Layouter::default();
        layouter.update(module.to_ctx()).unwrap();
        let (eye, _) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("Eye"))
            .unwrap();
        assert_eq!(layouter[eye].size as usize, size_of::<Eye>());
    }

    /// 目の位置と向きは、芯の写しと合う: 目の右へ画面の 1 点の長さだけ動かした点は、画面で 1 点だけ右に写る。
    #[test]
    fn 目の右と上は_画面の右と上で_長さは画面の_1_点() {
        let core = heptascope_core::Eye::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 500.0));
        let area = heptascope_core::Rect::new([0.0, 0.0], [800.0, 500.0]);
        let matrix = core.matrix(area.aspect());
        let dots = crate::space::Dots::default();
        let eye = |floor: f32| {
            Eye::new(&Scene {
                rect,
                matrix,
                distance: core.distance(),
                dots: &dots,
                fresh: true,
                window: None,
                floor,
                look: Default::default(),
                timed: false,
            })
        };
        assert_eq!([eye(-0.7).room[3], eye(0.7).room[3]], [1.0, -1.0]);
        let eye = eye(-0.7);
        let seen = |p: [f32; 3]| {
            let s = heptascope_core::project(&matrix, p, area).unwrap();
            [s.x, s.y, s.depth]
        };
        let center = seen([0.0; 3]);
        let moved = |v: [f32; 4]| seen([0, 1, 2].map(|k| v[k] * eye.right[3]));
        for (at, want) in [(moved(eye.right), [1.0, 0.0]), (moved(eye.up), [0.0, -1.0])] {
            assert!((at[0] - center[0] - want[0]).abs() < 1e-2, "{at:?}");
            assert!((at[1] - center[1] - want[1]).abs() < 1e-2, "{at:?}");
        }
        // 目の位置から箱の真ん中までが、目の距離。
        let [x, y, z, _] = eye.place;
        assert!(((x * x + y * y + z * z).sqrt() - core.distance()).abs() < 1e-4);
        assert!((center[2] - core.distance()).abs() < 1e-3);
    }
}
