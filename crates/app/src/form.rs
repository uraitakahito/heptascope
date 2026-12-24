//! 点の形: 段（芯の [`heptascope_core::shape`]）ごとの立体 4 つと、値の無い点の輪。頂点と面・大きさ・GPU に送る網目・凡例の絵。
//!
//! どの形も、点の半径を 1 とした大きさで持つ。座標は、目から見て右・上・手前（形はいつも同じ向きを目に見せるので、どこへ回しても
//! 同じ絵になる）。立体の大きさは、点の丸（半径 1）と同じくらいの面積に見えるようにそろえてあり、角は丸の外へ出る（[`reach`]）。
use egui::{Color32, Mesh, Painter, Pos2, Stroke, vec2};
use heptascope_core::LEVELS;

/// 値の無い点の形（中の抜けた輪）の番号。段 `k` の形の番号は `k`（面の少ない形から）。
pub(crate) const RING: usize = LEVELS;

/// 形の数（立体と輪）。
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) const FORMS: usize = LEVELS + 1;

/// 輪の内の半径（外の半径は 1）。
pub(crate) const RING_INNER: f32 = 0.62;

/// 光の来る向き（右・上・手前。長さ 1）。
pub(crate) const LIGHT: [f32; 3] = [-0.496_5, 0.744_7, 0.446_8];

/// 面の明るさ（塗りの色に掛ける）の、いちばん暗い所と明るい所。
pub(crate) const SHADE: [f32; 2] = [0.5, 1.25];

/// 立体 1 つ。
struct Solid {
    /// 頂点。
    at: &'static [[f32; 3]],
    /// 面（頂点の番号。外から見て反時計回り）。
    faces: &'static [&'static [usize]],
    /// 中心からいちばん遠い角までの、画面の上の長さ（右と上だけで測る。少し大きめ）。
    reach: f32,
}

/// 段ごとの立体（面の少ない順: 四面体・立方体・八面体・二十面体）。
const SOLIDS: [Solid; LEVELS] = [
    Solid {
        at: &[
            [0.2335, 1.2198, 0.3403],
            [0.7103, -1.2198, 1.3220],
            [1.2659, -0.6763, -1.2350],
            [-1.2758, -0.8480, -0.4272],
        ],
        faces: &[&[2, 0, 1], &[1, 0, 3], &[3, 0, 2], &[2, 1, 3]],
        reach: 1.54,
    },
    Solid {
        at: &[
            [0.9521, 0.5440, 0.4217],
            [0.1169, 1.0459, -0.5222],
            [0.9521, -0.6538, -0.2152],
            [0.1169, -0.1519, -1.1591],
            [-0.1169, 0.1519, 1.1591],
            [-0.9521, 0.6538, 0.2152],
            [-0.1169, -1.0459, 0.5222],
            [-0.9521, -0.5440, -0.4217],
        ],
        faces: &[
            &[1, 0, 2, 3],
            &[5, 4, 0, 1],
            &[2, 0, 4, 6],
            &[7, 5, 1, 3],
            &[7, 3, 2, 6],
            &[7, 6, 4, 5],
        ],
        reach: 1.16,
    },
    Solid {
        at: &[
            [1.2148, 0.2209, -0.6070],
            [-1.2148, -0.2209, 0.6070],
            [0.0000, 1.2929, 0.4706],
            [0.0000, -1.2929, -0.4706],
            [0.6459, -0.4155, 1.1415],
            [-0.6459, 0.4155, -1.1415],
        ],
        faces: &[
            &[4, 0, 2],
            &[2, 0, 5],
            &[3, 0, 4],
            &[5, 0, 3],
            &[2, 1, 4],
            &[5, 1, 2],
            &[4, 1, 3],
            &[3, 1, 5],
        ],
        reach: 1.30,
    },
    Solid {
        at: &[
            [0.0000, 0.0000, 1.1567],
            [-0.8370, 0.6081, 0.5173],
            [0.3197, 0.9840, 0.5173],
            [-1.0346, 0.0000, -0.5173],
            [0.8370, 0.6081, -0.5173],
            [0.3197, -0.9840, 0.5173],
            [1.0346, 0.0000, 0.5173],
            [-0.8370, -0.6081, 0.5173],
            [-0.3197, 0.9840, -0.5173],
            [0.0000, 0.0000, -1.1567],
            [0.8370, -0.6081, -0.5173],
            [-0.3197, -0.9840, -0.5173],
        ],
        faces: &[
            &[1, 0, 2],
            &[7, 0, 1],
            &[2, 0, 6],
            &[6, 0, 5],
            &[5, 0, 7],
            &[8, 1, 2],
            &[7, 1, 3],
            &[3, 1, 8],
            &[4, 2, 6],
            &[8, 2, 4],
            &[7, 3, 11],
            &[9, 3, 8],
            &[11, 3, 9],
            &[10, 4, 6],
            &[8, 4, 9],
            &[9, 4, 10],
            &[6, 5, 10],
            &[11, 5, 7],
            &[10, 5, 11],
            &[11, 9, 10],
        ],
        reach: 1.04,
    },
];

/// 形 `form` の立体の面ごとの、外を向く法線（長さ 1）と、中心から面までの長さ（輪は空）。GPU が、画素ごとに面を計算する
/// （[`crate::light`]）。
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn planes(form: usize) -> Vec<[f32; 4]> {
    SOLIDS.get(form).map_or_else(Vec::new, |solid| {
        solid
            .sides()
            .map(|(at, normal)| [normal[0], normal[1], normal[2], dot(normal, at[0])])
            .collect()
    })
}

/// 点 1 つの形の番号（段が在ればその段の立体、値の無い点は [`RING`]）。
pub(crate) fn of(step: Option<u8>) -> usize {
    step.map_or(RING, |step| usize::from(step).min(LEVELS - 1))
}

/// 形 `form` の絵がすっぽり入る円の半径（点の半径の何倍か）。
pub(crate) fn reach(form: usize) -> f32 {
    SOLIDS.get(form).map_or(1.0, |solid| solid.reach)
}

/// 形 `form` の絵が、中心から `at`（右・上。点の半径が 1）の所を塗っているか（輪の穴と、角の脇は塗っていない）。
pub(crate) fn covers(form: usize, at: [f32; 2]) -> bool {
    let Some(solid) = SOLIDS.get(form) else {
        return (RING_INNER..=1.0).contains(&at[0].hypot(at[1]));
    };
    // 目の側を向く面は、画面でも反時計回りなので、どの辺でも左に在れば、その面の内。
    solid.sides().any(|(face, normal)| {
        normal[2] > 0.0
            && (0..face.len()).all(|i| {
                let (a, b) = (face[i], face[(i + 1) % face.len()]);
                (b[0] - a[0]) * (at[1] - a[1]) >= (b[1] - a[1]) * (at[0] - a[0])
            })
    })
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl Solid {
    /// 面ごとの、頂点の位置（外から見て反時計回り）と、外を向く法線（長さ 1）。
    fn sides(&self) -> impl Iterator<Item = (Vec<[f32; 3]>, [f32; 3])> {
        self.faces.iter().map(|face| {
            let at: Vec<[f32; 3]> = face.iter().map(|&i| self.at[i]).collect();
            let normal = cross(minus(at[1], at[0]), minus(at[2], at[0]));
            let length = dot(normal, normal).sqrt();
            (at, normal.map(|x| x / length))
        })
    }
}

/// 凡例の絵: 形 `form` を、`center` に、点の半径 `radius`・塗り `color` で描く（GPU が描く点と同じ向き・同じ明暗・同じ面の境の線）。
pub(crate) fn paint(painter: &Painter, form: usize, center: Pos2, radius: f32, color: Color32) {
    let Some(solid) = SOLIDS.get(form) else {
        let middle = (1.0 + RING_INNER) / 2.0 * radius;
        let width = (1.0 - RING_INNER) * radius;
        painter.circle_stroke(center, middle, Stroke::new(width, color));
        return;
    };
    let (mut fill, mut edges) = (Mesh::default(), Vec::<[Pos2; 2]>::new());
    // 立体はへこみが無いので、目の側を向く面だけを描けば、重なりは出ない。
    for (at, normal) in solid.sides().filter(|(_, normal)| normal[2] > 0.0) {
        let [dark, bright] = SHADE;
        let shade = dark + (bright - dark) * (0.5 + 0.5 * dot(normal, LIGHT));
        let [r, g, b, a] = color.to_array();
        let lit = |x: u8| (f32::from(x) * shade).min(255.0) as u8;
        let lit = Color32::from_rgba_premultiplied(lit(r), lit(g), lit(b), a);
        let (first, n) = (fill.vertices.len() as u32, at.len());
        for (i, p) in at.iter().enumerate() {
            // 画面の縦は下向き。
            let on = |p: [f32; 3]| center + vec2(p[0], -p[1]) * radius;
            let (from, to) = (on(*p), on(at[(i + 1) % n]));
            fill.colored_vertex(from, lit);
            // 隣の面が先に入れた辺は、逆の向きで入っている。
            if !edges.contains(&[to, from]) {
                edges.push([from, to]);
            }
        }
        for i in 1..n as u32 - 1 {
            fill.add_triangle(first, first + i, first + i + 1);
        }
    }
    // 塗りは三角で、辺は 1 本ずつ描く（egui の多角形は、縁のぼかしと線を角の先へ伸ばすので、斜めに見えて細くなった面の尖った角が、
    // 絵の外まで伸びる）。
    painter.add(fill);
    for edge in edges {
        painter.line_segment(edge, Stroke::new(1.0, crate::space::EDGE));
    }
}

/// GPU に送る網目の頂点 1 つ。
#[cfg(any(test, target_arch = "wasm32"))]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(target_arch = "wasm32", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub(crate) struct Vertex {
    pub(crate) at: [f32; 3],
    /// 面の法線（長さ 1）。
    pub(crate) normal: [f32; 3],
    /// 面の縁までの長さ（縁の線を引く所を、fragment shader が知る）。縁の線の無い輪は、いつも大きい。
    pub(crate) inset: f32,
}

/// 輪の、縁の線を引かない印（[`Vertex::inset`]）。
#[cfg(any(test, target_arch = "wasm32"))]
const NO_LINE: f32 = 9.0;

/// 輪を割る数。
#[cfg(any(test, target_arch = "wasm32"))]
const RING_PARTS: usize = 32;

/// 形 `form` の網目（三角 3 頂点ずつ。外から見て反時計回り）。
///
/// 面は、真ん中から辺ごとの三角に分ける。真ん中の `inset` はその辺までの長さ、辺の上は 0 なので、間の所では、その所から辺までの
/// 長さになる。
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn mesh(form: usize) -> Vec<Vertex> {
    let Some(solid) = SOLIDS.get(form) else {
        let at = |k: usize, r: f32| {
            let (sin, cos) = (std::f32::consts::TAU * k as f32 / RING_PARTS as f32).sin_cos();
            Vertex {
                at: [cos * r, sin * r, 0.0],
                normal: [0.0, 0.0, 1.0],
                inset: NO_LINE,
            }
        };
        return (0..RING_PARTS)
            .flat_map(|k| {
                let (a, b) = (at(k, RING_INNER), at(k, 1.0));
                let (c, d) = (at(k + 1, 1.0), at(k + 1, RING_INNER));
                [a, b, c, a, c, d]
            })
            .collect();
    };
    solid
        .sides()
        .flat_map(|(at, normal)| {
            let n = at.len();
            let center: [f32; 3] =
                std::array::from_fn(|k| at.iter().map(|p| p[k]).sum::<f32>() / n as f32);
            (0..n).flat_map(move |i| {
                let (a, b) = (at[i], at[(i + 1) % n]);
                let edge = minus(b, a);
                let area = cross(edge, minus(center, a));
                let inset = (dot(area, area) / dot(edge, edge)).sqrt();
                let vertex = |at, inset| Vertex { at, normal, inset };
                [vertex(center, inset), vertex(a, 0.0), vertex(b, 0.0)]
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 光の向きの長さは_1() {
        assert!((dot(LIGHT, LIGHT) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn 段の形は面の少ない順で_値の無い点は輪() {
        assert_eq!(SOLIDS.map(|solid| solid.faces.len()), [4, 6, 8, 20]);
        assert_eq!([Some(0), Some(3), None].map(of), [0, 3, RING]);
    }

    /// 選ぶ円と枠が、見えている角まで届き、かつ広すぎない。
    #[test]
    fn 届く円は角をちょうど囲む() {
        for (form, solid) in SOLIDS.iter().enumerate() {
            let corner = solid
                .at
                .iter()
                .map(|p| p[0].hypot(p[1]))
                .fold(0.0, f32::max);
            assert!(
                (corner..corner + 0.01).contains(&reach(form)),
                "{form}: {corner}"
            );
        }
        assert_eq!(reach(RING), 1.0);
    }

    /// 塗った所の面積は、どの形も丸と同じ（輪は穴の分だけ狭い）で、届く円の外は塗らない。
    #[test]
    fn 塗った所は_角の脇と輪の穴を外す() {
        for form in 0..=RING {
            let step = 0.01;
            let grid = || (-200..=200).map(|k| k as f32 * step);
            let mut area = 0.0;
            for (x, y) in grid().flat_map(|x| grid().map(move |y| (x, y))) {
                if covers(form, [x, y]) {
                    area += step * step;
                    assert!(x.hypot(y) <= reach(form), "{form}: {x} {y}");
                }
            }
            let hole = if form == RING { RING_INNER } else { 0.0 };
            let round = std::f32::consts::PI * (1.0 - hole * hole);
            assert!((area - round).abs() < 0.03, "{form}: {area}");
        }
        assert!(!covers(RING, [0.0, 0.0]) && covers(0, [0.0, 0.0]));
        assert!(!covers(0, [f32::NAN, 0.0]));
    }

    /// 目の側を向く面を重ならずに足した面積が、半径 1 の丸と同じ（大きさの欄の値が、形で違って見えない）。
    #[test]
    fn 立体の見た目の面積は丸と同じ() {
        for (form, solid) in SOLIDS.iter().enumerate() {
            let mut area = 0.0;
            for (at, normal) in solid.sides().filter(|(_, n)| n[2] > 0.0) {
                assert!((dot(normal, normal) - 1.0).abs() < 1e-4);
                for i in 0..at.len() {
                    let (a, b) = (at[i], at[(i + 1) % at.len()]);
                    area += (a[0] * b[1] - a[1] * b[0]) / 2.0;
                }
            }
            assert!((area - std::f32::consts::PI).abs() < 0.01, "{form}: {area}");
        }
    }

    /// 網目の三角は、みな外を向き（裏を描かない時に消えない）、閉じている（外を向く面積の和が 0）。
    #[test]
    fn 網目の三角は外を向いて閉じている() {
        for form in 0..LEVELS {
            let mesh = mesh(form);
            assert_eq!(mesh.len() % 3, 0);
            let mut sum = [0.0; 3];
            for t in mesh.chunks(3) {
                let out = cross(minus(t[1].at, t[0].at), minus(t[2].at, t[0].at));
                assert!(dot(out, t[0].normal) > 0.0, "{form}: 裏返し");
                assert!(dot(t[0].at, t[0].normal) > 0.0, "{form}: 中を向く");
                assert!(t[0].inset > 0.0 && t[1].inset == 0.0 && t[2].inset == 0.0);
                sum = std::array::from_fn(|k| sum[k] + out[k]);
            }
            assert!(sum.iter().all(|x| x.abs() < 1e-2), "{form}: {sum:?}");
        }
    }

    /// GPU が面の計算に使う平面: 自分の角は面の上、ほかの角は面の内の側に在り、面は中心を囲む。
    #[test]
    fn 面の平面は_立体をちょうど囲む() {
        for (form, solid) in SOLIDS.iter().enumerate() {
            let planes = planes(form);
            assert_eq!(planes.len(), solid.faces.len());
            for ([x, y, z, off], face) in planes.into_iter().zip(solid.faces) {
                assert!(off > 0.0, "{form}: 中心を囲む");
                for (k, at) in solid.at.iter().enumerate() {
                    let rest = off - dot([x, y, z], *at);
                    if face.contains(&k) {
                        assert!(rest.abs() < 1e-3, "{form}: 面の上（{rest}）");
                    } else {
                        assert!(rest > 1e-3, "{form}: 面の内の側（{rest}）");
                    }
                }
            }
        }
        assert!(planes(RING).is_empty());
    }

    /// 凡例の絵は、線の太さまで入れて、届く円の中に収まる（尖った角で線が伸びない）。
    #[test]
    fn 凡例の絵は届く円からはみ出さない() {
        let center = egui::pos2(50.0, 50.0);
        for form in 0..=RING {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                paint(ui.painter(), form, center, 8.0, Color32::WHITE);
            });
            output.textures_delta.clear();
            let mut far = 0.0_f32;
            for part in ctx.tessellate(output.shapes, 1.0) {
                if let egui::epaint::Primitive::Mesh(mesh) = part.primitive {
                    for v in &mesh.vertices {
                        far = far.max(v.pos.distance(center));
                    }
                }
            }
            let limit = 8.0 * reach(form) + 2.5;
            assert!((6.0..limit).contains(&far), "{form}: {far}（{limit} まで）");
        }
    }

    #[test]
    fn 輪は真ん中が抜けていて_目の側を向く() {
        let mesh = mesh(RING);
        assert_eq!(mesh.len(), RING_PARTS * 6);
        for t in mesh.chunks(3) {
            assert!(cross(minus(t[1].at, t[0].at), minus(t[2].at, t[0].at))[2] > 0.0);
            for v in t {
                let r = v.at[0].hypot(v.at[1]);
                assert!((RING_INNER - 1e-4..=1.0 + 1e-4).contains(&r));
            }
        }
    }
}
