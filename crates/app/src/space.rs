//! 空間の画面（3D）。軸の箱と格子・3 本の軸の目盛りの線と字・原点の印と軸の色の矢と軸の名・選んだ点と指を乗せた点の枠を、
//! egui の Painter で描く。
//! 引いて回す・輪で寄る・2 度押して目を既定に戻す・点に指を乗せると中身の小さな枠・押して選ぶと右の盤に中身。
//!
//! 点を描くのは、渡された描き手（[`Renderer`]。wasm の入口が GPU の描き手を渡す）。渡されていなければ（native の試験）、
//! 点も egui の Painter で描く。
//!
//! 目と写しと選びと目盛りは芯（`heptascope_core::space`）の純な計算。ここは、それを描いて、指の操作を目に渡すだけ。
use std::sync::Arc;

use egui::{Color32, FontId, Galley, Pos2, RichText, Sense, Shape, Stroke, pos2, vec2};
use heptascope_core::space::{LABEL_GAP, Plane, banded, bands, painted};
use heptascope_core::{
    Axes, Eye, Kind, LEVELS, Label, Levels, Matrix, PALETTE, RADIUS_MIN, Rect, View, Window, align,
    edges, even_step, labels, levels, origin, pick_by, positions_in, project, scales_in, ticks_by,
};

use crate::app::{fits_within, mute, text_width, tooltip, unit};
use crate::form;
use crate::i18n::{self, t, t_args};
use crate::meter::{self, Meter};
use crate::pace::{Look, Pace, SLOW_MS};
use crate::shown::Cap;
use crate::state::{Chosen, SpaceSlots, Style};
use crate::theme::{
    self, ACCENT, BAND, DIVIDER, DIVIDER_WIDTH, FG, LINE, MUTE, OUTSIDE, OUTSIDE_FADE,
};

/// 目盛りの字と、軸の字の大きさ。
const TICK_FONT: f32 = 11.0;
const AXIS_FONT: f32 = 13.0;

/// 目盛りの字を、軸の線から離す長さ（画面の点の単位）。
const TICK_GAP: f32 = 8.0;

/// log の軸の細い線（10 倍でない所）の濃さ（格子の線に掛ける）。
const MINOR_FADE: f32 = 0.5;

/// 軸の名（`X 地域` の形）を、矢じりの先から離す長さ（画面の点の単位。矢の向きに離す）。
const NAME_GAP: f32 = 6.0;

/// 軸の名が先に置いた名に重なる時に、矢の向きへずらす 1 歩の長さと、歩の数の限り。
const NAME_STEP: f32 = 14.0;
const NAME_TRIES: usize = 6;

/// 右の盤（選んだ点）の、名の列と値の列の間。
const CHOSEN_GAP: f32 = 10.0;

/// 右の盤の欄の名と、その後ろの ℹ の間の空き。
const INFO_GAP: f32 = 3.0;

/// 右の盤の欄の名の後ろの ℹ の幅（空きを含む。[`crate::app::term_info`] の button は枠が無いので、字の幅だけを取る）。
fn info_width(ui: &egui::Ui) -> f32 {
    text_width(ui, &RichText::new("ℹ").size(11.5)) + INFO_GAP
}

/// 操作の字の項目の区切り（日本語・英語の訳の字の中の物）。
const HINT_SEPARATORS: [&str; 2] = [" ・ ", " · "];

/// 操作の字 `text` を、幅 `room` に入る行に分ける（幅は `width` で量る）。折るのは区切りの所だけで、区切りの字は前の行の
/// 終わりに残す（行の終わりの空白だけを落とす）。入れば 1 行のまま。1 項目が `room` より長い時は、その項目だけで 1 行にする
/// （捨てない）。区切りが無ければ折らない。
fn hint_lines(text: &str, room: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
    let Some(separator) = HINT_SEPARATORS.into_iter().find(|s| text.contains(s)) else {
        return vec![text.to_owned()];
    };
    let mut lines = Vec::new();
    let mut line = String::new();
    let items: Vec<&str> = text.split(separator).collect();
    for (i, item) in items.iter().enumerate() {
        let piece = if i + 1 < items.len() {
            format!("{item}{separator}")
        } else {
            (*item).to_owned()
        };
        let joined = format!("{line}{piece}");
        if !line.is_empty() && width(joined.trim_end()) > room {
            lines.push(line.trim_end().to_owned());
            line = piece;
        } else {
            line = joined;
        }
    }
    lines.push(line.trim_end().to_owned());
    lines
}

/// 結んだ点の、表 1 つの素の行（右の盤の、選んだ点の中身の下に出す）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Raw {
    /// 表の名。
    pub(crate) table: String,
    /// 出す行（行ごとに、列の名と値の字）。
    pub(crate) rows: Vec<Vec<(String, String)>>,
    /// 出さなかった行の数（「ほか n 行」）。
    pub(crate) more: usize,
}

/// 軸の名の枠を、描く枠の端から離す長さ（字の下の地は枠より 2 点広いので、それより広く）。
const NAME_MARGIN: f32 = 4.0;

/// 点の後に、点の上へ重ねて描く軸の矢の濃さ（点の下に隠れた矢の向きも見えるように、薄く透かして重ねる）。
const ARROW_OVER: f32 = 0.45;

/// 軸の名の下に敷く地の濃さ（点の色の上でも字が読めるように）。
const PLATE: f32 = 0.75;

/// 軸の矢（原点から出る 3 本の辺）の太さ（画面の点の単位。ほかの辺は 1）。
const ARROW_WIDTH: f32 = 2.5;

/// 矢じりの長さと、根の幅の半分（画面の点の単位）。
const HEAD_LENGTH: f32 = 9.0;
const HEAD_HALF: f32 = 4.0;

/// 原点の丸の半径（画面の点の単位）。字は添えない。
const ORIGIN_RADIUS: f32 = 4.0;

/// 軸（X・Y・Z）の色。
fn axis_color(k: usize) -> Color32 {
    match k {
        0 => ACCENT,
        1 => theme::color(PALETTE[2]),
        _ => theme::color(PALETTE[3]),
    }
}

/// 点の塗りの濃さ（欄の色に掛ける）。描き手が無い時（Painter）に効く。GPU の描き手は、濃さを外して、凡例の色のまま描く。
pub const FILL: f32 = 0.88;

/// 点の縁の色（白の 3 割。`Color32::WHITE.gamma_multiply(0.3)` と同じ値）。縁は、塗りの円の外側に、太さ 1（画面の点の単位）で描く。
pub const EDGE: Color32 = Color32::from_rgba_premultiplied(77, 77, 77, 77);

/// 形を選んだ時の、いちばん小さい点の半径（丸の時の [`RADIUS_MIN`] では、立体の形がつぶれて見分けられない）。
const SOLID_MIN: f32 = 4.0;

/// いちばん小さい点の半径（`solid` は、形を選んでいるか）。
pub(crate) fn least(solid: bool) -> f32 {
    if solid { SOLID_MIN } else { RADIUS_MIN }
}

/// 時の窓の見方。窓の外の点は、色を付けずに描き（GPU はガラス、Painter は灰の [`OUTSIDE`]）、指で選ばない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lens {
    /// 期間の初め（UNIX の時刻。ミリ秒）。点の時刻と窓は、ここからの秒で GPU に送る。
    pub(crate) base_ms: i64,
    /// 時の窓。無ければ、みな窓の内。
    pub(crate) window: Option<Window>,
}

impl Lens {
    /// 時刻 `t_ms` の点が窓の内か（窓が無ければ、時刻の無い点も内。窓が在れば、時刻の無い点は外）。
    pub(crate) fn inside(&self, t_ms: Option<i64>) -> bool {
        self.window
            .is_none_or(|w| t_ms.is_some_and(|t| w.contains(t)))
    }

    /// 時刻 `t_ms` の、期間の初めからの秒（GPU に送る形）。f32 なので、1 年の期間の終わりの近くで 2 秒ほどの細かさ。だから
    /// 窓の端から 1 秒ほどの内の点は、CPU（ミリ秒で見る [`Lens::inside`]）と GPU で、内外が違いうる。
    fn seconds(&self, t_ms: i64) -> f32 {
        ((t_ms - self.base_ms) as f64 / 1000.0) as f32
    }

    /// 窓の始めと終わりの、期間の初めからの秒。窓が無ければ無い。
    fn bounds(&self) -> Option<[f32; 2]> {
        self.window
            .map(|w| [self.seconds(w.from_ms), self.seconds(w.to_ms)])
    }
}

/// 点ごとの、空間の値（欄の割り当てか答えが替わった時だけ作り直す）。
#[derive(Debug, Default)]
pub struct Dots {
    /// 箱の中の位置（芯の [`positions`]）。
    pub at: Vec<[f32; 3]>,
    /// 目の距離の所での半径（画面の点の単位。2D の点と同じ決まり。遠近は [`Eye::apparent`]）。
    pub radius: Vec<f32>,
    /// 見えている絵がすっぽり入る円の半径（[`Dots::radius`] に、形の角の分を足した物）。指で選べる所と、枠に使う。
    pub reach: Vec<f32>,
    /// 形の番号（段の番号か、値の無い点の輪）。形を選んでいなければ無い（みな丸）。
    pub form: Option<Vec<u8>>,
    /// 塗りの色（欄の色に [`FILL`] を掛けた物）。
    pub fill: Vec<Color32>,
    /// 時刻（期間の初めからの秒）。GPU が、窓の内外を、点を送り直さずに決める。時刻の無い点（時刻の列の無い frame）は
    /// `f32::MIN`（どの窓の始めよりも前なので、窓が在れば窓の外に描く。CPU の決め（時刻の無い点は窓の外）と同じ）。
    pub t: Vec<f32>,
    /// 絞りに合うか。合わない点は描かず、指で選ばない（GPU には送らない。絞りが替わると点を作り直して送り直す）。
    pub shown: Vec<bool>,
    /// 位置を決めた箱の半分の幅（芯の [`edges`]）。そろえが替わって辺が替われば、点を作り直す。
    edges: [f32; 3],
}

impl Dots {
    /// `levels` は、形の欄の値を段に分けた物（形を選んでいなければ無い）。
    fn new(
        view: &View,
        slots: &SpaceSlots,
        levels: Option<&Levels>,
        lens: Lens,
        matched: &[bool],
        edges: [f32; 3],
    ) -> Self {
        let n = view.len();
        let (size, color) = (
            view.axis(slots.size.as_str()),
            view.axis(slots.color.as_str()),
        );
        let form: Option<Vec<u8>> =
            levels.map(|levels| levels.of.iter().map(|step| form::of(*step) as u8).collect());
        let least = least(form.is_some());
        let radius: Vec<f32> = (0..n)
            .map(|i| view.radius_from(least, size.column, i))
            .collect();
        Self {
            edges,
            reach: match &form {
                Some(form) => radius
                    .iter()
                    .zip(form)
                    .map(|(r, form)| r * form::reach(usize::from(*form)))
                    .collect(),
                None => radius.clone(),
            },
            shown: (0..n)
                .map(|i| matched.get(i).copied().unwrap_or(true))
                .collect(),
            t: (0..n)
                .map(|i| view.t_ms(i).map_or(f32::MIN, |t| lens.seconds(t)))
                .collect(),
            at: positions_in(view, slots.axes(view), edges),
            radius,
            form,
            fill: (0..n)
                .map(|i| theme::color(view.color(color.column, i)).gamma_multiply(FILL))
                .collect(),
        }
    }

    /// 箱の半分の幅（位置を作った時の物。床は、3 つ目の軸の端の面）。
    pub fn edges(&self) -> [f32; 3] {
        self.edges
    }

    /// 点ごとの、床の同じ升に在る点の数。落とし線を、混んだ所ほど薄くするのに使う。数えるのは落とし線を描く点だけ（見せる点のうち、
    /// 時の窓 `window`（[`Scene::window`]）の内の点）で、ほかの点は 0。升は、床の辺をそれぞれ [`CELLS`] に分けた物。
    pub fn crowds(&self, window: Option<[f32; 2]>) -> Vec<f32> {
        let cell = |i: usize| {
            let [x, y] = [0, 1].map(|k| {
                let along = (self.at[i][k] / self.edges[k] + 1.0) / 2.0;
                ((along * CELLS as f32) as usize).min(CELLS - 1)
            });
            y * CELLS + x
        };
        let cells: Vec<Option<usize>> = (0..self.at.len())
            .map(|i| {
                let inside = window.is_none_or(|[from, to]| (from..to).contains(&self.t[i]));
                (self.shown[i] && inside).then(|| cell(i))
            })
            .collect();
        let mut counts = vec![0.0; CELLS * CELLS];
        for &cell in cells.iter().flatten() {
            counts[cell] += 1.0;
        }
        cells
            .into_iter()
            .map(|cell| cell.map_or(0.0, |cell| counts[cell]))
            .collect()
    }

    /// 点 `i` の絵が、中心から `off`（右・上。[`Dots::radius`] と同じ単位）の所を塗っているか。
    fn covers(&self, i: usize, off: [f32; 2]) -> bool {
        self.form
            .as_ref()
            .is_none_or(|form| form::covers(usize::from(form[i]), off.map(|x| x / self.radius[i])))
    }

    /// 点 `i` が輪（形を選んでいて、値の無い点）か。真ん中が抜けているので、色を見る印（[`Room::probe`]）には使えない。
    fn hollow(&self, i: usize) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| form.get(i).copied().map(usize::from) == Some(form::RING))
    }
}

/// 描き手に渡す、1 枚の空間。
#[derive(Debug)]
pub struct Scene<'a> {
    /// 描く枠（画面の点の単位）。
    pub rect: egui::Rect,
    /// 目の行列（芯の [`Eye::matrix`]。CPU の写し [`project`] と同じ物）。
    pub matrix: Matrix,
    /// 目の距離（点の半径の遠近の決まり [`Eye::apparent`] に使う）。
    pub distance: f32,
    /// 点の値。
    pub dots: &'a Dots,
    /// 点の値が、前の枚から替わったか（答えか割り当てか絞りが替わった後の初めの枚）。替わっていなければ、描き手は前に送った点を描く。
    pub fresh: bool,
    /// 時の窓の始めと終わり（期間の初めからの秒。[`Dots::t`] と同じ物差し）。窓が無ければ無い。窓の外の点はガラスで描く。
    pub window: Option<[f32; 2]>,
    /// 床の高さ（箱の中の z。格子を描く、目から見て奥の側の面）。点の影と落とし線を、ここに落とす。
    pub floor: f32,
    /// 描き方。
    pub look: Look,
    /// GPU が点を描く長さを測るか（描く速さの板を開いている間だけ。[`Renderer::take_gpu`]）。
    pub timed: bool,
}

/// GPU が点を描く長さを、描き手が測れるか（描く速さの板の GPU の行）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Timing {
    /// 測れる（WebGPU の GPU が、時刻を書く問い（timestamp-query）を持つ）。
    Able,
    /// WebGL2 なので測れない（wgpu は WebGL2 の時刻の拡張を使わない）。
    WebGl2,
    /// 測れない（時刻を書く問いを持たない GPU・描き手が無い）。
    #[default]
    Unable,
}

/// 混み方を数える升の数（床の 1 辺ごと）。
const CELLS: usize = 32;

/// 空間の点の描き手（wasm では GPU）。軸・格子・字・選んだ点と指を乗せた点の枠は、描き手に依らず Painter で描く。
pub trait Renderer: std::fmt::Debug {
    /// 今の環境で点を描けるか。描けなければ、空間の画面は、箱も点も描かずに、その旨の字を出す。
    fn able(&self) -> bool {
        true
    }

    /// 遅いと初めから分かっている環境（software の描画）か。
    fn slow(&self) -> bool {
        false
    }

    /// 最後に描いた絵が、もう替わらないか（止まっている間に重ねる枚を、描き終えたか）。
    fn settled(&self) -> bool {
        true
    }

    /// 1 枚の点を描く（`painter` に描く物を足す）。空間を描く枚ごとに 1 度呼ぶ。
    fn draw(&mut self, painter: &egui::Painter, scene: Scene<'_>);

    /// 空間を見せていない。次に描くまで要らない大きな物（枠と同じ大きさの絵など）を手放してよい。
    fn release(&mut self) {}

    /// GPU が点を描く長さを測れるか。
    fn timing(&self) -> Timing {
        Timing::Unable
    }

    /// 前に呼んだ後に測れた、GPU が点を描いた長さ（ミリ秒。古い順）。測るのは [`Scene::timed`] の枚だけ。GPU の答えは数枚
    /// 遅れて届くので、描いた枚とは揃わない。
    fn take_gpu(&mut self) -> Vec<f32> {
        Vec::new()
    }
}

/// 点の値。無ければ作る。返す真偽は、いま作ったか（描き手に点を送り直すか）。
/// 点を作り直すのは、答えか割り当てが替わった時と、箱の辺 `edges` が替わった時（そろえの替わり）だけ（[`Room::answered`]・
/// [`Room::reassigned`] が点の値を捨てる）。絞りが
/// 替わった時は、見せる点だけを替えて送り直す（[`Room::refiltered`]）。時の窓が替わっても作り直さず、送り直さない。
#[allow(clippy::too_many_arguments)]
fn dots<'a>(
    kept: &'a mut Option<Dots>,
    view: &View,
    slots: &SpaceSlots,
    levels: Option<&Levels>,
    lens: Lens,
    matched: &[bool],
    edges: [f32; 3],
    resend: &mut bool,
) -> (&'a Dots, bool) {
    if kept.as_ref().is_some_and(|d| d.edges != edges) {
        *kept = None;
    }
    // 作り直した時と、見せる点（絞り）を替えた時に送り直す。
    let fresh = kept.is_none() | std::mem::take(resend);
    (
        kept.get_or_insert_with(|| Dots::new(view, slots, levels, lens, matched, edges)),
        fresh,
    )
}

/// 軸ごとの、等間隔の数の目盛りの刻み（ほかの軸は無い）。そろえた等間隔の軸（`on`）は、いちばん広い軸の刻み
/// （芯の [`even_step`]）を、どの軸にも使う（1 マスが同じ値・同じ長さになる）。そろえない軸は、軸ごとの刻み。
fn steps(view: &View, axes: Axes, on: [bool; 3]) -> [Option<f64>; 3] {
    let axes = axes.axes();
    let linear = |k: usize| view.kind(axes[k].column) == Some(Kind::Number) && !view.log(axes[k]);
    let own = |k: usize| {
        let (lo, hi) = view.range(axes[k]);
        even_step(lo, hi)
    };
    let widest = (0..3)
        .filter(|&k| on[k] && linear(k))
        .max_by(|&a, &b| align::width(view, axes[a]).total_cmp(&align::width(view, axes[b])));
    let shared = widest.and_then(own);
    [0, 1, 2].map(|k| {
        if !linear(k) {
            None
        } else if on[k] {
            shared
        } else {
            own(k)
        }
    })
}

/// 指の構え: 指の位置と、目と、描く枠と、時の窓。これが前の枚と同じなら、指の下の点も同じ。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim {
    at: Pos2,
    eye: Eye,
    area: Rect,
    window: Option<Window>,
}

/// 指の下の点。前の枚と同じ構えで、点を作り直していなければ（`fresh` が偽）、前の結果を使い、`pick` を呼ばない
/// （全点を写し直すのは、指か目が動いた枚と、点が替わった枚だけ）。指が空間の上に無ければ無い。
fn aim(
    memo: &mut Option<(Aim, Option<usize>)>,
    now: Option<Aim>,
    fresh: bool,
    pick: impl FnOnce(&Aim) -> Option<usize>,
) -> Option<usize> {
    let Some(now) = now else {
        *memo = None;
        return None;
    };
    if let Some((before, hit)) = *memo
        && before == now
        && !fresh
    {
        return hit;
    }
    let hit = pick(&now);
    *memo = Some((now, hit));
    hit
}

/// 空間の画面の状態（割り当て・目・選んだ点・点ごとの値）。
///
/// 目の決まり: 空間の欄の割り当てを替えた時は既定に戻す。読み直しと期間の替わりでは保つ（点はいつも箱の中に写すので、
/// 答えが替わっても、目を保ったまま全部が見える。2D の範囲は答えの値の幅に依るので、答えごとに戻す）。
#[derive(Debug, Default)]
pub(crate) struct Room {
    pub(crate) slots: SpaceSlots,
    pub(crate) eye: Eye,
    /// 選んだ点の鍵と、今の答えでの、その点の番号。
    pub(crate) chosen: Option<(Chosen, usize)>,
    /// 形の欄の値を段に分けた物（形を選んでいなければ無い）。凡例・点・`data-shape-steps` が、みなこれを読む。期間の全体の点で
    /// 分けるので、絞り・時の窓・再生では替わらない。
    pub(crate) levels: Option<Levels>,
    /// 点ごとの値。無ければ、描く前に作る。
    dots: Option<Dots>,
    /// 最後に描いた枠と目の行列（点の画面の上の位置は、これで写して引く）。
    last: Option<(Rect, Matrix)>,
    /// 描いた点の数を数えた時の目と枠と時の窓（描き手の道で、同じなら数え直さない）。
    counted: Option<(Eye, Rect, Option<Window>)>,
    /// 最後に描いた点の数（目の前に写った点。窓の外の点も数える）。
    pub(crate) drawn: usize,
    /// 最後に描いた、時の窓の内の点のうち、いちばん手前の点の中心（描いた点が無ければ無い）。
    pub(crate) probe: Option<Pos2>,
    /// `probe` の点の、色の項目が決めた色（凡例の色。光を当てる前）。
    pub(crate) probe_color: Option<egui::Color32>,
    /// 時の窓の内の点のうち、いちばん大きい点の、真下の床の所（枠の外へ写る時は無い）。
    pub(crate) probe_floor: Option<Pos2>,
    /// 最後に描いた、時の窓の外の点のうち、いちばん手前の点の中心（窓が無い時と、描いた点が無ければ無い）。
    pub(crate) probe_outside: Option<Pos2>,
    /// 最後に描いた、原点の丸の中心（原点が目の後ろで写らない時と、枠の外へ写る時は無い）。
    pub(crate) origin: Option<Pos2>,
    /// 最後の枚で、指の下に在った点（窓の外の点は当たらない）。
    pub(crate) hovered: Option<usize>,
    /// 前の枚の指の構えと、その時の指の下の点。
    aimed: Option<(Aim, Option<usize>)>,
    /// 点の描き手。無ければ、点も Painter で描く。
    pub(crate) renderer: Option<Box<dyn Renderer>>,
    /// 人が選んだ点の描き方（URL の `draw=` か、左の欄）。無ければ自動。
    pub(crate) style: Option<Style>,
    /// 描く速さと、自動で決めた描き方。
    pace: Pace,
    /// 描く速さの板（F・左の盤のチェック・URL の `fps=1`）。開いている間だけ在る。
    pub(crate) meter: Option<Meter>,
    /// 前の枚で目か窓が動いたなら、その枚の時刻（秒）。次の枚までの間を、描く速さとして数える。
    moved: Option<f64>,
    /// 見せる点（絞り）を替えたので、次の枚で描き手に点を送り直す。
    resend: bool,
    /// 最後に描いた箱の半分の幅（そろえた軸は 1 単位が同じ長さ）。まだ描いていなければ無い。
    pub(crate) edges: Option<[f32; 3]>,
    /// 最後に描いた枚で、軸ごとに区画の帯と境の線を描いたか（芯の [`banded`]。既定の目で量るので、回しても替わらない）。
    pub(crate) bands: [bool; 3],
}

impl Room {
    /// その割り当てで始める（目は既定・まだ何も選んでいない）。
    pub(crate) fn new(slots: SpaceSlots) -> Self {
        Self {
            slots,
            ..Self::default()
        }
    }

    /// 点の描き方を選ぶ（`None` は自動）。
    pub(crate) fn styled(mut self, style: Option<Style>) -> Self {
        self.restyle(style);
        self
    }

    /// 描く速さの板を出すか（URL の `fps=1`）。
    pub(crate) fn gauged(mut self, open: bool) -> Self {
        self.gauge(open);
        self
    }

    /// 点の描き方を選び替える（`None` は自動）。
    pub(crate) fn restyle(&mut self, style: Option<Style>) {
        self.style = style;
        self.pause();
    }

    /// 点の描き手を持たせる。
    pub(crate) fn equip(&mut self, renderer: Box<dyn Renderer>) {
        if renderer.slow() {
            self.pace.start_lite();
        }
        self.renderer = Some(renderer);
    }

    /// 描くのが途切れた（裏の tab に居た・見せていなかった など）。その間を、描く速さに数えない。
    pub(crate) fn pause(&mut self) {
        self.moved = None;
        self.pace.rest();
        if let Some(meter) = &mut self.meter {
            meter.reset();
        }
    }

    /// 描く速さの板を開くか閉じる。
    pub(crate) fn gauge(&mut self, open: bool) {
        if open != self.meter.is_some() {
            self.meter = open.then(Meter::default);
            // 閉じた後に届いた GPU の答えは、前に開いていた間の物なので捨てる。
            if let Some(renderer) = self.renderer.as_mut().filter(|_| open) {
                renderer.take_gpu();
            }
        }
    }

    /// 前の枚で CPU が 1 枚を作った長さ（ミリ秒。入口が渡す）。板を開いている間だけ数える。
    pub(crate) fn cpu(&mut self, ms: f32) {
        if let Some(meter) = &mut self.meter {
            meter.cpu(ms);
        }
    }

    /// GPU が点を描く長さを測れるか（描き手が無ければ測れない）。
    pub(crate) fn timing(&self) -> Timing {
        self.renderer
            .as_ref()
            .map_or(Timing::Unable, |r| r.timing())
    }

    /// データソースを替えた: 割り当て `slots` で初めから（目は既定・選んだ点も描いた印も無い）。点の描き手は保つ（次に描く枚で、
    /// 新しい点を送る）。点の描き方も保つ。
    pub(crate) fn restart(&mut self, slots: SpaceSlots) {
        let renderer = self.renderer.take();
        *self = Self {
            renderer,
            style: self.style,
            pace: std::mem::take(&mut self.pace),
            meter: self.meter.take().map(|_| Meter::default()),
            ..Self::new(slots)
        };
    }

    /// 割り当てが替わった（目を既定に戻し、点の値を作り直す）。
    pub(crate) fn reassigned(&mut self) {
        self.eye = Eye::default();
        self.dots = None;
    }

    /// 軸の刻み方だけが替わった（点の値を作り直す。目と選びは保つ）。
    pub(crate) fn respaced(&mut self) {
        self.dots = None;
    }

    /// 空間の点を見せていない（描き手は、次に見せるまで要らない物を手放す）。
    pub(crate) fn hide(&mut self) {
        if let Some(renderer) = &mut self.renderer {
            renderer.release();
        }
        self.pause();
    }

    /// 形の欄が替わった（段を分け直し、点の値を作り直す。目と選びは保つ）。
    pub(crate) fn reshaped(&mut self, view: &View) {
        self.dots = None;
        self.levels = self.slots.shape.as_deref().map(|id| {
            let values: Vec<_> = (0..view.len()).map(|i| view.number(id, i)).collect();
            levels(&values, LEVELS)
        });
    }

    /// 形の段ごとの点の数の字（`data-shape-steps`。値の無い点が在れば、終わりに `/` とその数）。形を選んでいなければ空。
    pub(crate) fn shape_steps(&self) -> String {
        let Some(levels) = &self.levels else {
            return String::new();
        };
        let counts: Vec<String> = levels.steps.iter().map(|s| s.count.to_string()).collect();
        match levels.missing() {
            0 => counts.join(","),
            missing => format!("{}/{missing}", counts.join(",")),
        }
    }

    /// 絞りが替わった（点の値を作り直し、描き手に送り直す）。選びは保つ。
    pub(crate) fn refiltered(&mut self, matched: &[bool]) {
        // 位置と色は作り直さず、見せる点だけを替えて、描き手に送り直す。
        if let Some(dots) = &mut self.dots {
            dots.shown = (0..dots.at.len())
                .map(|i| matched.get(i).copied().unwrap_or(true))
                .collect();
            self.resend = true;
        }
    }

    /// 新しい答え。目は保ち、選んだ点は鍵で引き直す（無くなっていれば選びを外す）。
    pub(crate) fn answered(&mut self, view: &View) {
        self.reshaped(view);
        self.chosen = self
            .chosen
            .take()
            .and_then(|(chosen, _)| chosen.find(view).map(|i| (chosen, i)));
    }

    /// 最後に描いた、点 `i` の画面の上の位置。
    pub(crate) fn spot(&self, i: usize) -> Option<Pos2> {
        let (area, m) = self.last?;
        let at = *self.dots.as_ref()?.at.get(i)?;
        project(&m, at, area).map(|s| pos2(s.x, s.y))
    }

    /// 最後に描いた空間の、点 `i` の深さ（写らない点・まだ描いていない点は無い）。
    pub(crate) fn depth(&self, i: usize) -> Option<f32> {
        let (area, m) = self.last?;
        let at = *self.dots.as_ref()?.at.get(i)?;
        project(&m, at, area).map(|s| s.depth)
    }

    /// 点を描く道（`data-renderer`）。描き手が在れば `gpu`、無ければ `painter`。
    pub(crate) fn renderer(&self) -> &'static str {
        if self.renderer.is_some() {
            "gpu"
        } else {
            "painter"
        }
    }

    /// 今の環境で点を描けるか（描き手が無ければ Painter で描くので、描ける）。
    pub(crate) fn able(&self) -> bool {
        self.renderer.as_ref().is_none_or(|r| r.able())
    }

    /// 今の描き方。
    pub(crate) fn look(&self) -> Look {
        self.pace.look(self.style)
    }

    /// 今の描き方の字（`data-draw`）。
    pub(crate) fn look_id(&self) -> &'static str {
        if self.able() {
            self.look().id()
        } else {
            "none"
        }
    }

    /// 描いた絵が、もう替わらないか（`data-settled`）。
    pub(crate) fn settled(&self) -> bool {
        self.renderer.as_ref().is_none_or(|r| r.settled())
    }

    /// 選んだ点の鍵の字。選んでいなければ空。
    pub(crate) fn selected(&self) -> String {
        self.chosen
            .as_ref()
            .map(|(key, _)| key.text())
            .unwrap_or_default()
    }

    /// 右の盤: 選んだ点の中身（点に指を乗せた時の枠と同じ欄）。用語の項の在る欄は、名の後ろに ℹ（押すと、左の盤の ℹ と
    /// 同じ枠に説明・用語集への link・host。値の下に link を並べると、用語の在る欄ごとに 2 行がくり返された）。
    /// 解説の付く列は、値の下に解説と link（[`crate::app::value_note`]）。結んだ点なら、その下に、表ごとの素の行（`raw`）。
    pub(crate) fn detail(&self, ui: &mut egui::Ui, view: &View, raw: &[Raw]) {
        egui::Panel::right("chosen")
            .exact_size(236.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(t("space-chosen")).strong());
                let Some((_, i)) = self.chosen else {
                    ui.label(mute(&t("space-chosen-hint")));
                    return;
                };
                // 名と値の 2 列。名の列は、いちばん長い名の幅（盤の幅の 55% まで。越える名は折り返す）。値は残りの幅で
                // 折り返す（長い名と長い値で、盤の端を越えて窓の端で切れていた）。窓が低い時は巻く。
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let width = ui.available_width();
                    let fields = view.choices();
                    let names: Vec<RichText> = fields
                        .iter()
                        .map(|c| mute(&i18n::label(view, *c)))
                        .collect();
                    // 用語の項の在る欄は、名の後ろに ℹ（押すと枠に説明・用語集への link・host）。名の幅に ℹ の幅を足す。
                    let termed = |c: usize| view.field(c).is_some_and(|f| f.term.is_some());
                    let info = info_width(ui);
                    let widest = fields
                        .iter()
                        .zip(&names)
                        .map(|(c, n)| text_width(ui, n) + if termed(*c) { info } else { 0.0 })
                        .fold(0.0, f32::max);
                    let name_width = widest.min(width * 0.55).ceil();
                    let value_width = width - name_width - CHOSEN_GAP;
                    for (column, name) in fields.into_iter().zip(names) {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = CHOSEN_GAP;
                            ui.allocate_ui(vec2(name_width, 0.0), |ui| {
                                ui.set_width(name_width);
                                if termed(column) {
                                    // 名は ℹ の幅を引いた幅で折り返し、ℹ をいつも名の右に置く（名が幅いっぱいでも、ℹ だけが下の行へ落ちない）。
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = INFO_GAP;
                                        let label = i18n::label(view, column);
                                        ui.allocate_ui(
                                            vec2((name_width - info).max(0.0), 0.0),
                                            |ui| {
                                                ui.add(egui::Label::new(name).wrap());
                                            },
                                        );
                                        crate::app::term_info(
                                            ui,
                                            &label,
                                            egui::Id::unique(("term-info", "chosen", column)),
                                            view,
                                            column,
                                        );
                                    });
                                } else {
                                    ui.add(egui::Label::new(name).wrap());
                                }
                            });
                            ui.allocate_ui(vec2(value_width, 0.0), |ui| {
                                ui.set_width(value_width);
                                // 値の解説は、値の下に積む（この列は横に並べる行の中なので、縦の枠を作る）。
                                ui.vertical(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(i18n::field_whole(view, column, i))
                                                .size(12.0),
                                        )
                                        .wrap(),
                                    );
                                    crate::app::value_note(ui, view, column, i);
                                    // 値からの link（列の links の型に点の値を埋めた物）。出さない値の点には何も出さない。
                                    crate::app::value_links(ui, view, column, i);
                                });
                            });
                        });
                    }
                    raw_rows(ui, raw);
                });
            });
    }

    /// 中央: 空間。上に軸の名と操作の字、下に箱と点。時の窓の外の点（`lens`）は色を付けずに描き、指で選ばない。絞りに合わない点
    /// （`matched` が偽）は描かず、指で選ばない。
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, view: &View, lens: Lens, matched: &[bool]) {
        if !self.able() {
            // 前に描いた枚の印（点の数・点と原点の中心）は、もう当たらない。
            (self.drawn, self.probe, self.probe_color) = (0, None, None);
            (self.probe_floor, self.probe_outside) = (None, None);
            (self.origin, self.hovered, self.last) = (None, None, None);
            ui.centered_and_justified(|ui| {
                ui.label(mute(&t("space-unable")));
            });
            return;
        }
        let axes = self.slots.axes(view);
        // 箱の辺（そろえた軸は 1 単位が同じ長さ。そろえない軸は今の辺）と、等間隔の軸の目盛りの刻み。
        let on = self.slots.align.resolve(view, &axes.axes()).on;
        let on = [0, 1, 2].map(|k| on.get(k).copied().unwrap_or(false));
        let edges = edges(view, axes, on);
        let steps = steps(view, axes, on);
        self.edges = Some(edges);
        // 枚の枠（この後の上の行が枠より長くても、描く枠はこれを越えない）。
        let pane = ui.max_rect();
        // 軸の名と「1 マス」の値。Painter で描く字は部品の木に載らないので、名は部品の字として出す（空間の中には X・Y・Z の字だけ）。
        // 枚より長い時は、次の行へ折り返す（1 行に並べると、egui が枚の枠を右へ広げ、箱と軸の名が枚の外へ写る）。
        let hint = t("space-hint");
        let beside = ui.horizontal_wrapped(|ui| {
            let first = ui.cursor().min.y;
            for (k, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                let axis = axes.axes()[k];
                let (lo, hi) = view.range(axis);
                // カテゴリの軸は、点を名の周りにずらして描くことを注に書く（帯を描かない細い軸でも。ずれは帯に依らない）。
                let spread = view.kind(axis.column) == Some(Kind::Category);
                let text = match unit(view, axis, lo, hi, steps[k]) {
                    _ if spread => t_args(
                        "space-axis-spread",
                        &[
                            ("axis", name.into()),
                            ("dim", i18n::label(view, axis.column).into()),
                        ],
                    ),
                    Some(u) => t_args(
                        "space-axis-cell",
                        &[
                            ("axis", name.into()),
                            ("dim", i18n::label(view, axis.column).into()),
                            ("unit", u.into()),
                        ],
                    ),
                    None => t_args(
                        "space-axis",
                        &[
                            ("axis", name.into()),
                            ("dim", i18n::label(view, axis.column).into()),
                        ],
                    ),
                };
                ui.label(RichText::new(text).color(axis_color(k)));
            }
            // 操作の字は、名と「1 マス」の値が 1 行に収まり、その後に入りきる時は、同じ行の右に出す（行の高さは替えない）。
            // 折り返した時は、この行には出さない: 右から置く字が、2 行目の名に重なる。
            let beside = ui.cursor().min.y == first
                && fits_within(ui, &mute(&hint), pane.right() - ui.cursor().min.x);
            if beside {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(mute(&hint));
                });
            }
            beside
        });
        // 同じ行に入らなければ、名の行の下に右へ寄せて出す（狭い窓でも出す。HEPTASCOPE-18）。その行にも入らなければ、
        // 区切りの所でだけ折る（字は替えない。語の途中で折らない）。
        if !beside.inner {
            let room = ui.available_width() - ui.spacing().item_spacing.x * 2.0;
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                for line in hint_lines(&hint, room, |s| text_width(ui, &mute(s))) {
                    ui.label(mute(&line));
                }
            });
        }
        let frame = ui.available_rect_before_wrap().intersect(pane);
        let response = ui.allocate_rect(frame, Sense::click_and_drag());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, t("space-canvas")));
        if response.dragged() {
            let d = response.drag_delta();
            self.eye.drag(d.x, d.y);
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            self.eye.zoom(scroll, pinch);
        }
        // 2 度押しは、目を既定に戻すだけ（選びは替えない）。
        let double = response.double_clicked();
        if double {
            self.eye = Eye::default();
        }
        // 選びを外すのは Esc（点の無い所の押しでは外さない。2 度押しの前の 1 度目で外れないように）。Esc は App が見る
        // （どちらの図でも外す。部品に focus が在る時と、popup が開いている時は外さない）。

        let area = Rect::new([frame.left(), frame.top()], [frame.right(), frame.bottom()]);
        let m = self.eye.matrix(area.aspect());
        let painter = ui.painter_at(frame);
        // 原点の印と軸の名は、点の後に描く（原点の近くの点に隠れない）。軸の矢の線は、ほかの辺と同じく点の先に描く
        // （点を隠さない）。
        // 帯を描く軸は、今の目でなく既定の目で量る（回しても寄っても、帯が点いたり消えたりしない）。
        self.bands = banded(view, axes, edges, area);
        let marks = scaffold(&painter, view, axes, edges, steps, self.bands, &m, area);
        // 寄って原点が枠の外へ写る時は、印に書かない（丸は枠で切られて見えない）。
        self.origin = marks.origin.filter(|at| frame.contains(*at));

        let (dots, fresh) = dots(
            &mut self.dots,
            view,
            &self.slots,
            self.levels.as_ref(),
            lens,
            matched,
            edges,
            &mut self.resend,
        );
        let eye = self.eye;
        self.last = Some((area, m));
        // 点 `i` が時の窓の内か。
        let inside = |i: usize| lens.inside(view.t_ms(i));
        // 点 `i` を指で選べるか（窓の内で、絞りに合う）。
        let hit = |i: usize| inside(i) && dots.shown.get(i).copied().unwrap_or(false);
        let window = lens.window;
        // 描く速さ: 目か窓が動いた枚から次の枚までの間を数える（続けて描くように頼むので、間は描くのにかかった長さになる）。
        let now = ui.input(|i| i.time);
        if let Some(before) = self.moved.take() {
            self.pace.push(((now - before) * 1000.0) as f32, self.style);
        }
        match self.counted {
            Some((_, last, _)) if fresh || last != area => self.pace.rest(),
            Some((last, _, w)) if last != eye || w != window => {
                self.moved = Some(now);
                ui.ctx().request_repaint();
            }
            Some(_) => {}
            None => self.pace.rest(),
        }
        let look = self.pace.look(self.style);
        let mut probes = None;
        match self.renderer.as_mut() {
            Some(renderer) => {
                // 描いた点の数（目の前に写る点。GPU も同じ決まりで、目の手前の点を描かない）。数え直すのは、目か枠か
                // 窓か点が替わった枚だけ。
                if fresh || self.counted != Some((eye, area, window)) {
                    probes = Some(count(&m, area, dots, inside));
                    self.counted = Some((eye, area, window));
                }
                renderer.draw(
                    &painter,
                    Scene {
                        rect: frame,
                        matrix: m,
                        distance: eye.distance(),
                        dots,
                        fresh,
                        window: lens.bounds(),
                        floor: far_side(&m, edges, 2),
                        look,
                        timed: self.meter.is_some(),
                    },
                );
                if let Some(meter) = &mut self.meter {
                    for ms in renderer.take_gpu() {
                        meter.gpu(ms);
                    }
                }
            }
            None => {
                probes = Some(paint(&painter, &eye, &m, area, dots, inside));
                self.counted = None;
            }
        }
        if let Some((drawn, near, outside)) = probes {
            self.drawn = drawn;
            self.probe = near.map(|(at, _)| at);
            self.probe_color = near.map(|(_, i)| dots.fill[i]);
            let drawn = (0..dots.at.len()).filter(|&i| hit(i));
            let largest = drawn.max_by(|&i, &j| dots.radius[i].total_cmp(&dots.radius[j]));
            self.probe_floor = largest.and_then(|i| {
                let [x, y, _] = dots.at[i];
                let foot = project(&m, [x, y, far_side(&m, edges, 2)], area)?;
                Some(pos2(foot.x, foot.y)).filter(|at| frame.contains(*at))
            });
            self.probe_outside = outside.map(|(at, _)| at);
        }
        marks.paint(&painter);
        // 描く速さの板（3D の上に重ねる。続けて描いている間だけ、止まったと書くための 1 枚を頼む。描き続けない）。
        let pixels = (frame.size() * ui.ctx().pixels_per_point()).round();
        let about = About {
            look,
            auto: self.style.is_none(),
            timing: self
                .renderer
                .as_ref()
                .map_or(Timing::Unable, |r| r.timing()),
            pixels: [pixels.x as u32, pixels.y as u32],
            points: self.drawn,
        };
        if let Some(meter) = &mut self.meter {
            if meter.tick(now) {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(meter::WAKE_S));
            }
            gauge(ui, frame, meter, &about);
        }

        // 指の下の点（重なれば目に近い方。芯の選びの決まり。窓の外の点は当たらない）。選び直すのは、指か目か窓が
        // 動いた枚と、点が替わった枚だけ。
        let now = response.hover_pos().map(|at| Aim {
            at,
            eye,
            area,
            window,
        });
        let pick = |at: Pos2| {
            let covers = |i, off| dots.covers(i, off);
            pick_by(&eye, area, &dots.at, &dots.reach, [at.x, at.y], covers, hit)
        };
        let hover = aim(&mut self.aimed, now, fresh, |now| pick(now.at));
        self.hovered = hover;
        // 押して選ぶ: 押した所（指で触る画面では、離した枚に指の位置が無いことがあるので、押した所で見る）に
        // 窓の内の点が在る時だけ、選びを替える。2 度押しの枚は替えない。前に選んだ点は、窓の外になっても選んだまま。
        if response.clicked() && !double {
            let pressed = response.interact_pointer_pos().and_then(pick);
            if let Some(key) = pressed.and_then(|i| Chosen::of(view, i).map(|key| (key, i))) {
                self.chosen = Some(key);
                // 表（と散布図の枠）に効くのは次の枚なので、すぐ描き直す。
                ui.ctx().request_repaint();
            }
        }
        // 点 `i` を写した所と、描いた絵がすっぽり入る円の半径。
        let seen = |i: usize| {
            let s = project(&m, *dots.at.get(i)?, area)?;
            Some((pos2(s.x, s.y), eye.apparent(dots.reach[i], s.depth)))
        };
        // 選んだ点の枠は、絞りで隠した点には描かない（選びは保つ）。
        if let Some((at, r)) = self
            .chosen
            .as_ref()
            .filter(|(_, i)| dots.shown.get(*i).copied().unwrap_or(false))
            .and_then(|(_, i)| seen(*i))
        {
            painter.circle_stroke(at, r + 3.0, Stroke::new(2.0, ACCENT));
        }
        if let Some((i, (at, r))) = hover.and_then(|i| seen(i).map(|s| (i, s))) {
            painter.circle_stroke(at, r + 3.0, Stroke::new(2.0, FG));
            tooltip(&painter, frame, at, view, i, &self.slots.columns(view));
        }
    }
}

/// 軸 `k` の、目から見て奥の側の面（目から箱の中心へ向かう向きは、行列の 4 行目）。
fn far_side(m: &Matrix, edges: [f32; 3], k: usize) -> f32 {
    if m[3][k] >= 0.0 { edges[k] } else { -edges[k] }
}

/// 描いた点の数と、時の窓の内の点・外の点それぞれの、いちばん手前の点の中心と番号。
type Probes = (usize, Option<(Pos2, usize)>, Option<(Pos2, usize)>);

/// 目の前に写る点の数と、窓の内・外のいちばん手前の点の中心（描き手の道。GPU も同じ決まりで、目の手前の点を描かない）。
fn count(m: &Matrix, area: Rect, dots: &Dots, inside: impl Fn(usize) -> bool) -> Probes {
    let mut drawn = 0;
    // 窓の内と外の、いちばん手前の点（深さと中心）。
    let mut nearest: [Option<(f32, Pos2, usize)>; 2] = [None; 2];
    for (i, p) in dots.at.iter().enumerate() {
        if !dots.shown[i] {
            continue;
        }
        if let Some(s) = project(m, *p, area) {
            drawn += 1;
            if dots.hollow(i) {
                continue;
            }
            let best = &mut nearest[usize::from(!inside(i))];
            if best.is_none_or(|(d, ..)| s.depth < d) {
                *best = Some((s.depth, pos2(s.x, s.y), i));
            }
        }
    }
    let [near_in, near_out] = nearest.map(|n| n.map(|(_, at, i)| (at, i)));
    (drawn, near_in, near_out)
}

/// 点を Painter で描く（描き手の無い時）。写して、奥の点から描く（手前の点が、奥の点に隠れない）。時の窓の外の点は灰で
/// 薄く描く（GPU と同じ決まり）。返すのは、描いた点の数（目の前に写った点）と、窓の内・外のいちばん手前の点の中心。
fn paint(
    painter: &egui::Painter,
    eye: &Eye,
    m: &Matrix,
    area: Rect,
    dots: &Dots,
    inside: impl Fn(usize) -> bool,
) -> Probes {
    let mut drawn: Vec<(f32, usize, Pos2, f32)> = Vec::with_capacity(dots.at.len());
    for (i, p) in dots.at.iter().enumerate() {
        if !dots.shown[i] {
            continue;
        }
        if let Some(s) = project(m, *p, area) {
            drawn.push((
                s.depth,
                i,
                pos2(s.x, s.y),
                eye.apparent(dots.radius[i], s.depth),
            ));
        }
    }
    drawn.sort_by(|a, b| b.0.total_cmp(&a.0));
    let edge = Stroke::new(1.0, EDGE);
    let faint = (
        OUTSIDE.gamma_multiply(OUTSIDE_FADE),
        Stroke::new(1.0, EDGE.gamma_multiply(OUTSIDE_FADE)),
    );
    painter.extend(drawn.iter().map(|(_, i, at, r)| {
        let (fill, stroke) = if inside(*i) {
            (dots.fill[*i], edge)
        } else {
            faint
        };
        Shape::Circle(egui::epaint::CircleShape {
            center: *at,
            radius: *r,
            fill,
            stroke,
        })
    }));
    // 奥から並べたので、終わりから探すと、いちばん手前。
    let near = |want: bool| {
        drawn
            .iter()
            .rev()
            .find(|d| inside(d.1) == want && !dots.hollow(d.1))
            .map(|d| (d.2, d.1))
    };
    (drawn.len(), near(true), near(false))
}

/// 点の後に描く物: 軸の矢を薄く重ねた物・原点の丸・3 本の軸の名。原点の近くの点に隠れないように、点を描いた
/// 後に描く。
#[derive(Debug, Default)]
struct Marks {
    /// 原点の丸の中心（原点が写らなければ無い）。
    origin: Option<Pos2>,
    /// 軸の矢（線と、矢じりの三角。無ければ空）と、その色。
    arrows: Vec<([Pos2; 2], Option<[Pos2; 3]>, Color32)>,
    /// 字の置き所（左上）と、組んだ字。
    texts: Vec<(Pos2, Arc<Galley>)>,
}

impl Marks {
    /// 軸の矢を描く（`fade` を掛けた濃さで）。
    fn arrows(&self, painter: &egui::Painter, fade: f32) {
        for (line, tri, color) in &self.arrows {
            let color = color.gamma_multiply(fade);
            painter.line_segment(*line, Stroke::new(ARROW_WIDTH, color));
            if let Some(tri) = tri {
                painter.add(Shape::convex_polygon(tri.to_vec(), color, Stroke::NONE));
            }
        }
    }

    /// 点の後に描く物を描く。
    fn paint(&self, painter: &egui::Painter) {
        self.arrows(painter, ARROW_OVER);
        if let Some(at) = self.origin {
            painter.circle(at, ORIGIN_RADIUS, FG, Stroke::new(1.0, theme::BG));
        }
        for (at, galley) in &self.texts {
            let rect = egui::Rect::from_min_size(*at, galley.size()).expand(2.0);
            painter.rect_filled(rect, 3.0, theme::BG.gamma_multiply(PLATE));
            painter.galley(*at, galley.clone(), FG);
        }
    }
}

/// 字の枠（大きさ `size`）を、`at` から向き `u`（長さ 1）へ、`gap` だけ離して置いた時の中心。字の枠の端が `at` から
/// `gap` の所に来る。
fn beyond(at: Pos2, u: egui::Vec2, size: egui::Vec2, gap: f32) -> Pos2 {
    let half = size.x / 2.0 * u.x.abs() + size.y / 2.0 * u.y.abs();
    at + u * (gap + half)
}

/// 軸の名の枠を置く: 描く枠 `area` の内（[`within`]）で、`others` のどれにも重ならない所。重なれば、向き `u` へ
/// [`NAME_STEP`] ずつずらす（[`NAME_TRIES`] 回まで。ずらすたびに枠の内へ寄せ直す）。枠の端に阻まれて `u` へずらせない時
/// （狭い枚で、2 本の矢の先がどちらも同じ端の外に写る時）は、そこから `u` に直交する向きへ、両側を交互にずらす。それでも
/// 重なれば、`u` へずらした最後の所。
fn place(rect: egui::Rect, u: egui::Vec2, others: &[egui::Rect], area: Rect) -> egui::Rect {
    let free = |r: &egui::Rect| !others.iter().any(|o| o.intersects(*r));
    let mut last = within(rect, area);
    for i in 0..=NAME_TRIES {
        let at = within(rect.translate(u * NAME_STEP * i as f32), area);
        if free(&at) {
            return at;
        }
        last = at;
    }
    let across = vec2(-u.y, u.x);
    for i in 1..=NAME_TRIES {
        for side in [1.0, -1.0] {
            let at = within(last.translate(across * side * NAME_STEP * i as f32), area);
            if free(&at) {
                return at;
            }
        }
    }
    last
}

/// 字の枠を、描く枠 `area` の内（端から [`NAME_MARGIN`] 離す）へ、はみ出した分だけ寄せる（はみ出さなければ動かさない）。
/// 矢の先が枠の端の近く・外に写る時（狭い枚・長い欄の名）に、名が枠で切れないように。枠より大きい字は、左と上の端に
/// 合わせる（字の頭が読める）。
fn within(rect: egui::Rect, area: Rect) -> egui::Rect {
    let bounds = egui::Rect::from_min_max(
        pos2(area.min[0], area.min[1]),
        pos2(area.max[0], area.max[1]),
    )
    .shrink(NAME_MARGIN);
    // 1 本の向きの、寄せる長さ（先に終わりの端に合わせ、それで初めの端を越えれば初めの端に合わせる）。
    let shift = |lo: f32, hi: f32, min: f32, max: f32| {
        let d = if hi > max { max - hi } else { 0.0 };
        if lo + d < min { min - lo } else { d }
    };
    rect.translate(vec2(
        shift(rect.min.x, rect.max.x, bounds.min.x, bounds.max.x),
        shift(rect.min.y, rect.max.y, bounds.min.y, bounds.max.y),
    ))
}

/// 矢じりの三角（先・根の 2 つの角）。`from` から `to` への線の、`to` の端に置く。写した線が矢じりより短い時
/// （軸の向きに沿って見る時）は無い。
fn head(from: Pos2, to: Pos2) -> Option<[Pos2; 3]> {
    let d = to - from;
    let length = d.length();
    // 数でない長さも落とす。
    if length.is_nan() || length <= HEAD_LENGTH {
        return None;
    }
    let u = d / length;
    let side = vec2(-u.y, u.x) * HEAD_HALF;
    let base = to - u * HEAD_LENGTH;
    Some([to, base + side, base - side])
}

/// 箱の半分の幅 `edges` の時の、軸 `k` の、原点から出る辺の正の端（箱の中の位置）。
fn axis_end(edges: [f32; 3], k: usize) -> [f32; 3] {
    let mut p = origin(edges);
    p[k] = edges[k];
    p
}

/// 面が張る 2 本の軸と、面を置く軸（その軸の値は、目から見て奥の側）。
fn spans(plane: Plane) -> ([usize; 2], usize) {
    match plane {
        Plane::Floor => ([0, 1], 2),
        Plane::WallX => ([0, 2], 1),
        Plane::WallY => ([1, 2], 0),
    }
}

/// 箱の 12 の辺・奥の 2 つの壁と床の格子・軸の色の矢・3 本の軸の目盛りの字（重なる字は間引く）。原点の丸・軸の名は
/// 置き所を決めて返し、点の後に描く（[`Marks`]）。
///
/// 格子を置くのは、目から見て奥の壁（x と y のそれぞれで、目の向きの側の壁）と床（z の目の向きの側の面。下から見上げる時は上の面）
/// なので、回しても点の前に格子が来ない。
/// 原点（芯の [`origin`]。3 本の軸が始まる角）から出る 3 本の辺は、灰の辺でなく、軸の色の太い線と矢じり（軸の矢）で描く。軸の名
/// （`X 地域` の形）は、その矢の先に置く。目に依らない所なので、回しても別の辺へ跳ばない。
/// 目盛りの字は、手前の辺に置く（X は手前の床の辺、Y は横の床の辺、Z は奥の縦の辺）。
/// 字の間引きは軸 1 本ずつ（芯の [`labels`]。優先の尺度が軸ごとに違う）で、その後に、先に置いた軸の名と目盛りの字に
/// 重なる字を落とす（2 本の軸の字が出会う、箱の角の所）。
/// 箱の半分の幅は `edges`（芯の [`edges`]）、等間隔の軸の目盛りの刻みは `steps`（[`steps`]）。
///
/// カテゴリの軸で `banded` が真の物は、名ごとの区画（芯の [`bands`]）を、床と奥の 2 つの壁に交互の薄い帯と境の線で描く
/// （格子と箱の辺の下）。面ごとに塗る軸は 1 本（芯の [`painted`]）で、境の線は、その軸が張る面にはみな引く。
#[allow(clippy::too_many_arguments)]
fn scaffold(
    painter: &egui::Painter,
    view: &View,
    axes: Axes,
    edges: [f32; 3],
    steps: [Option<f64>; 3],
    banded: [bool; 3],
    m: &Matrix,
    area: Rect,
) -> Marks {
    let to = |p: [f32; 3]| project(m, p, area).map(|s| pos2(s.x, s.y));
    let line = |a: [f32; 3], b: [f32; 3], stroke: Stroke| {
        if let (Some(a), Some(b)) = (to(a), to(b)) {
            painter.line_segment([a, b], stroke);
        }
    };
    let [ex, ey, ez] = edges;
    let far = |k: usize| far_side(m, edges, k);
    // 床も、目から見て奥の側（上から見る時は下の面、下から見上げる時は上の面）に置く。点の前に格子が来ないように。
    let (fx, fy, floor) = (far(0), far(1), far(2));
    let grid = Stroke::new(1.0, LINE);
    // log の軸の 10 倍でない所の細い線（点の前に線が増えすぎないように、格子より薄く）。
    let minor = Stroke::new(1.0, LINE.gamma_multiply(MINOR_FADE));
    let edge = Stroke::new(1.0, MUTE.gamma_multiply(0.45));
    let scale = scales_in(view, axes, edges);
    let wall = [fx, fy, floor];

    // カテゴリの区画の帯と境の線（箱の辺と格子の下）。面の点 `p` は、面を張る 2 本の軸の値を入れ、残りの軸を奥の面に置く。
    let on_plane = |plane: Plane, p: [f32; 3]| {
        let (_, fixed) = spans(plane);
        let mut p = p;
        p[fixed] = wall[fixed];
        p
    };
    for plane in [Plane::Floor, Plane::WallX, Plane::WallY] {
        let Some(k) = painted(plane, banded) else {
            continue;
        };
        let Some(b) = bands(view, axes.axes()[k]) else {
            continue;
        };
        let ([u, v], _) = spans(plane);
        let other = if u == k { v } else { u };
        for cell in b.cells.iter().filter(|c| c.fill) {
            let corners = [
                (cell.lo, -1.0),
                (cell.hi, -1.0),
                (cell.hi, 1.0),
                (cell.lo, 1.0),
            ]
            .map(|(at, side)| {
                let mut p = [0.0; 3];
                p[k] = scale[k].at(at);
                p[other] = side * edges[other];
                to(on_plane(plane, p))
            });
            if let [Some(a), Some(b), Some(c), Some(d)] = corners {
                painter.add(Shape::convex_polygon(vec![a, b, c, d], BAND, Stroke::NONE));
            }
        }
    }
    let divider = Stroke::new(DIVIDER_WIDTH, DIVIDER);
    for k in (0..3).filter(|&k| banded[k]) {
        let Some(b) = bands(view, axes.axes()[k]) else {
            continue;
        };
        for plane in [Plane::Floor, Plane::WallX, Plane::WallY] {
            let ([u, v], _) = spans(plane);
            if k != u && k != v {
                continue;
            }
            let other = if u == k { v } else { u };
            for &d in &b.dividers {
                let mut p = [0.0; 3];
                p[k] = scale[k].at(d);
                let mut q = p;
                p[other] = -edges[other];
                q[other] = edges[other];
                line(on_plane(plane, p), on_plane(plane, q), divider);
            }
        }
    }

    // 箱の辺: 軸ごとに、それに沿う 4 本。原点から出る 1 本は、下の軸の矢で描く。
    for k in 0..3 {
        let (u, v) = ((k + 1) % 3, (k + 2) % 3);
        for a in [-1.0, 1.0] {
            for b in [-1.0, 1.0] {
                if a < 0.0 && b < 0.0 {
                    continue;
                }
                let mut p = [0.0; 3];
                p[u] = a * edges[u];
                p[v] = b * edges[v];
                let mut q = p;
                p[k] = -edges[k];
                q[k] = edges[k];
                line(p, q, edge);
            }
        }
    }

    let axes = axes.axes();
    let center = to([0.0, 0.0, 0.0]).unwrap_or(pos2(
        (area.min[0] + area.max[0]) / 2.0,
        (area.min[1] + area.max[1]) / 2.0,
    ));
    let mut marks = Marks {
        origin: to(origin(edges)),
        arrows: Vec::new(),
        texts: Vec::new(),
    };
    // 描いた字の枠（余白を足した物）。後の字は、これに重なれば描かない。
    let mut taken: Vec<egui::Rect> = Vec::new();
    // 残した目盛りの字（置き所と字）。軸の矢の後に描く。
    let mut tick_texts: Vec<(Pos2, Arc<Galley>)> = Vec::new();

    // 軸の矢: 原点から、辺の正の端へ。矢じりの所は線を止める（太い線の端が、矢じりの先からはみ出さない）。ここでは置き場だけ
    // 決め、目盛りの線の後・点の先に描き（点を隠さない）、点の後に薄く重ねる（[`Marks::paint`]。点の下に隠れた矢の向きも見える）。
    // 軸の名（`X 地域`）は、画面の上で矢の向きに、矢じりの先から離して置く（矢じりに重ならない）。
    if let Some(origin) = marks.origin {
        for (k, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
            let Some(end) = to(axis_end(edges, k)) else {
                continue;
            };
            let tri = head(origin, end);
            let stop = tri.map_or(end, |t| {
                pos2((t[1].x + t[2].x) / 2.0, (t[1].y + t[2].y) / 2.0)
            });
            marks.arrows.push(([origin, stop], tri, axis_color(k)));
            let galley = painter.layout_no_wrap(
                t_args(
                    "space-arrow",
                    &[
                        ("axis", axis.into()),
                        ("dim", i18n::label(view, axes[k].column).into()),
                    ],
                ),
                FontId::proportional(AXIS_FONT),
                axis_color(k),
            );
            let u = (end - origin).normalized();
            // 軸の向きに沿って見る時（写した辺が点ほどの長さ）は、原点の右上に置く。
            let u = if u.is_finite() && (end - origin).length() > 1.0 {
                u
            } else {
                vec2(1.0, -1.0).normalized()
            };
            let rect = egui::Rect::from_center_size(
                beyond(end, u, galley.size(), NAME_GAP),
                galley.size(),
            );
            // 枠の外へはみ出す分を内へ寄せ（狭い枚で、長い名が枠の端で切れない）、先に置いた軸の名に重なれば、矢の向きへ
            // ずらす（2 本の矢の先が画面の上で寄る向き。枠の端に阻まれれば、横へ）。
            let rect = place(rect, u, &taken, area);
            taken.push(rect.expand(LABEL_GAP));
            marks.texts.push((rect.min, galley));
        }
    }
    for k in 0..3 {
        let marks = ticks_by(view, axes[k], scale[k], steps[k]);
        // 線を描き、字の置き所を量る。
        let mut items = Vec::new();
        let mut texts = Vec::new();
        for tick in &marks {
            let t = tick.at;
            let grid = if tick.minor { minor } else { grid };
            let anchor = match k {
                0 => {
                    line([t, -ey, floor], [t, ey, floor], grid);
                    line([t, fy, -ez], [t, fy, ez], grid);
                    [t, -fy, floor]
                }
                1 => {
                    line([-ex, t, floor], [ex, t, floor], grid);
                    line([fx, t, -ez], [fx, t, ez], grid);
                    [-fx, t, floor]
                }
                _ => {
                    line([fx, -ey, t], [fx, ey, t], grid);
                    line([-ex, fy, t], [ex, fy, t], grid);
                    [-fx, fy, t]
                }
            };
            // 空の字の目盛り（同じ字が続く所）は、線だけ描き、字は間引きに渡さない。
            if tick.text.is_empty() {
                continue;
            }
            let galley = painter.layout_no_wrap(
                i18n::name_in(&tick.text, Cap::Axis),
                FontId::proportional(TICK_FONT),
                FG,
            );
            let size = galley.size();
            // 字の枠の中心: X・Y は線の端の下、Z は箱の外の側（画面の上で、箱の中心から離れる側）。
            let at = to(anchor).map(|at| match k {
                2 if at.x > center.x => at + vec2(TICK_GAP + size.x / 2.0, 0.0),
                2 => at - vec2(TICK_GAP + size.x / 2.0, 0.0),
                _ => at + vec2(0.0, TICK_GAP + size.y / 2.0),
            });
            items.push(Label {
                at: at.map(|at| [at.x, at.y]),
                size: [size.x, size.y],
                priority: tick.priority,
            });
            texts.push(galley);
        }
        // 優先の尺度は軸ごとに違うので、間引きは軸 1 本ずつ。
        let mut kept = Vec::new();
        for n in labels(&items, area) {
            let Some([x, y]) = items[n].at else {
                continue;
            };
            let rect =
                egui::Rect::from_center_size(pos2(x, y), vec2(items[n].size[0], items[n].size[1]));
            if taken.iter().any(|t| t.intersects(rect)) {
                continue;
            }
            tick_texts.push((rect.min, texts[n].clone()));
            kept.push(rect.expand(LABEL_GAP));
        }
        taken.extend(kept);
    }
    // 軸の矢は、目盛りの線の後・目盛りの字の前に描く（幅の端の目盛りの線は原点の辺に乗るので、先に描くと矢の上を灰の線が
    // 通る。目盛りの字は矢の辺のすぐ横に並ぶので、後に描くと字の上を矢が通る）。
    marks.arrows(painter, 1.0);
    for (at, galley) in tick_texts {
        painter.galley(at, galley, FG);
    }
    marks
}

/// 結んだ点の素の行（表ごとに、表の名・行ごとの「列の名: 値」・ほかの行の数）。素の行が無い表は「行なし」。
fn raw_rows(ui: &mut egui::Ui, raw: &[Raw]) {
    if raw.is_empty() {
        return;
    }
    ui.add_space(6.0);
    ui.separator();
    ui.label(RichText::new(t("space-raw")).strong());
    for table in raw {
        ui.add_space(4.0);
        ui.label(RichText::new(&table.table).strong().size(12.0));
        if table.rows.is_empty() {
            ui.label(mute(&t("space-raw-none")));
        }
        for (k, row) in table.rows.iter().enumerate() {
            if k > 0 {
                ui.add_space(2.0);
            }
            for (name, value) in row {
                let text = t_args(
                    "point-hover-line",
                    &[
                        ("name", name.as_str().into()),
                        ("value", i18n::shown(value, Cap::Whole).into()),
                    ],
                );
                ui.add(egui::Label::new(RichText::new(text).size(12.0)).wrap());
            }
        }
        if table.more > 0 {
            ui.label(mute(&t_args(
                "space-raw-more",
                &[("rows", table.more.into())],
            )));
        }
    }
}

/// 描く速さの板の幅（英語の字が入る幅。日本語も入る）と、空間の枚の端からの空き。
const GAUGE_WIDTH: f32 = 262.0;
const GAUGE_MARGIN: f32 = 8.0;

/// 空間の枚がこれより狭いか低い時は、板を右下の 1 行に縮める（3D を隠さない）。
const GAUGE_ROOM: egui::Vec2 = vec2(600.0, 400.0);

/// 1 コマの長さの線の高さと、上の端の長さ（ミリ秒。越える間隔は端に描く）。
const TRACE_HEIGHT: f32 = 44.0;
const TRACE_TOP_MS: f32 = 50.0;

/// 60 Hz の画面の 1 コマの長さ（ミリ秒。線の目安）。
const HZ60_MS: f32 = 1000.0 / 60.0;

/// 描く速さの板に、数のほかに出す物。
#[derive(Clone, Copy, Debug)]
struct About {
    /// 今の描き方と、自動で決めたか（人が選んでいないか）。
    look: Look,
    auto: bool,
    timing: Timing,
    /// 描く枠の画素の数と、描いた点の数。
    pixels: [u32; 2],
    points: usize,
}

/// 描き方の名（板の字）。
fn look_name(look: Look) -> String {
    match look {
        Look::Full => t("style-full"),
        Look::Lite => t("style-lite"),
        Look::Coarse => t("gauge-coarse"),
    }
}

/// 長さ（ミリ秒）の字。
fn ms_text(ms: f32) -> String {
    format!("{ms:.1}")
}

/// 選べない字（板の字は、引くと空間を回す所に重なるので、字を選ぶ操作で引きを取らない）。
fn plain(ui: &mut egui::Ui, text: RichText) {
    ui.add(egui::Label::new(text).selectable(false));
}

/// 描く速さの板を、空間の枚 `frame` の右上に重ねる（狭い枚では、右下の 1 行）。板の地は半ば透かし、下の 3D を隠さない。
fn gauge(ui: &mut egui::Ui, frame: egui::Rect, meter: &Meter, about: &About) {
    let reading = meter.reading();
    // 止まっている間の数は、最後に続けて描いた間の物なので、灰で出す。
    let tone = |text: String| {
        let text = RichText::new(text);
        if reading.idle { text.color(MUTE) } else { text }
    };
    let fps = match reading.fps {
        _ if reading.idle => t("gauge-idle"),
        Some(fps) => t_args("gauge-fps", &[("fps", format!("{fps:.0}").into())]),
        None => t("gauge-none"),
    };
    let gpu = match (about.timing, reading.gpu) {
        (Timing::Able, Some(ms)) => t_args("gauge-gpu", &[("ms", ms_text(ms).into())]),
        (Timing::Able, None) => t("gauge-gpu-wait"),
        (Timing::WebGl2, _) => t("gauge-gpu-webgl"),
        (Timing::Unable, _) => t("gauge-gpu-unable"),
    };
    let look = match about.auto {
        true => t_args("gauge-auto", &[("look", look_name(about.look).into())]),
        false => look_name(about.look),
    };
    let fill = theme::BG.gamma_multiply(0.82);
    let card = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(4.0)
        .inner_margin(8.0);
    if frame.width() < GAUGE_ROOM.x || frame.height() < GAUGE_ROOM.y {
        let line = t_args(
            "gauge-short",
            &[
                ("fps", fps.into()),
                ("gpu", gpu.into()),
                ("look", look.into()),
            ],
        );
        let area = frame.shrink(GAUGE_MARGIN);
        let layout = egui::Layout::right_to_left(egui::Align::Max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(layout));
        child.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
            card.inner_margin(egui::Margin::symmetric(6, 3))
                .show(ui, |ui| {
                    plain(ui, tone(line).size(12.0));
                });
        });
        return;
    }
    let at = pos2(
        frame.right() - GAUGE_MARGIN - GAUGE_WIDTH,
        frame.top() + GAUGE_MARGIN,
    );
    let area =
        egui::Rect::from_min_size(at, vec2(GAUGE_WIDTH, frame.height() - 2.0 * GAUGE_MARGIN));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    card.show(&mut child, |ui| {
        ui.set_width(GAUGE_WIDTH - 16.0);
        ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
        ui.horizontal(|ui| {
            plain(ui, RichText::new(t("gauge-title")).strong().size(12.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                plain(ui, mute(&t("gauge-close")));
            });
        });
        plain(ui, tone(fps).size(17.0).strong());
        if let (Some(median), Some(slow)) = (reading.median, reading.slow) {
            let percent = format!("{:.0}", slow * 100.0);
            let frame = t_args(
                "gauge-frame",
                &[("median", ms_text(median).into()), ("slow", percent.into())],
            );
            plain(ui, tone(frame).size(11.5));
        }
        trace(ui, meter, reading.idle);
        plain(
            ui,
            mute(&t_args(
                "gauge-lines",
                &[("slow", format!("{SLOW_MS:.0}").into())],
            )),
        );
        let cpu = match reading.cpu {
            Some(ms) => t_args("gauge-cpu", &[("ms", ms_text(ms).into())]),
            None => t("gauge-cpu-wait"),
        };
        plain(
            ui,
            tone(t_args(
                "gauge-times",
                &[("gpu", gpu.into()), ("cpu", cpu.into())],
            ))
            .size(12.0),
        );
        plain(
            ui,
            tone(t_args("gauge-look", &[("look", look.into())])).size(12.0),
        );
        let [w, h] = about.pixels;
        let size = t_args(
            "gauge-size",
            &[
                ("width", w.to_string().into()),
                ("height", h.to_string().into()),
                ("points", about.points.to_string().into()),
            ],
        );
        plain(ui, mute(&size));
    });
}

/// 1 コマの長さの線（直近 5 秒。右が今）。60 Hz の 1 コマ（灰）と、自動で軽くする線（黄）を引く。
fn trace(ui: &mut egui::Ui, meter: &Meter, idle: bool) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), TRACE_HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, theme::BG.gamma_multiply(0.6));
    let y = |ms: f32| rect.bottom() - (ms.min(TRACE_TOP_MS) / TRACE_TOP_MS) * rect.height();
    let x = |age: f64| rect.right() - (age / meter::TRACE_S) as f32 * rect.width();
    painter.hline(rect.x_range(), y(HZ60_MS), Stroke::new(1.0, LINE));
    painter.hline(
        rect.x_range(),
        y(SLOW_MS),
        Stroke::new(1.0, theme::NOTICE_FG.gamma_multiply(0.7)),
    );
    // 止まっていた間は、線をつながない（続けて描いた間ごとに 1 本）。
    let color = if idle { MUTE } else { ACCENT };
    let mut run: Vec<Pos2> = Vec::new();
    let mut before: Option<f64> = None;
    for (age, ms) in meter.trace() {
        if before.is_some_and(|b| b - age > meter::IDLE_S) {
            painter.add(Shape::line(
                std::mem::take(&mut run),
                Stroke::new(1.5, color),
            ));
        }
        before = Some(age);
        run.push(pos2(x(age), y(ms)));
    }
    painter.add(Shape::line(run, Stroke::new(1.5, color)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use heptascope_core::Answer;

    /// 行が 2 つ（点も 2 つ）の答え。
    fn answer() -> Answer {
        let body = serde_json::json!({
            "asOf": null, "from": "2026-10-28T12:34:56Z", "to": "2026-11-28T12:34:56Z",
            "truncated": false, "truncatedBy": null,
            "sessions": ["se.1", "tpm.1"], "models": ["m"], "roles": ["se"], "keys": ["t-1"], "agents": ["main"],
            "rows": {
                "t": ["2026-11-01T00:00:00Z", "2026-11-02T00:00:00Z"], "session": [0, 1], "model": [0, 0],
                "role": [0, 0], "key": [0, 0], "agent": [0, 0], "costMicroUsd": [1, 2], "inputTokens": [0, 0],
                "outputTokens": [10, 20], "cacheReadTokens": [0, 0], "cacheWriteTokens": [0, 0], "cacheReadCostMicroUsd": [0, 0], "cacheWriteCostMicroUsd": [0, 0], "outputCostMicroUsd": [0, 0], "inputCostMicroUsd": [0, 0],
                "apiRequestCount": [1, 2], "peakTotalInputTokens": [0, 0]
            }
        });
        serde_json::from_value(body).unwrap()
    }

    /// `view` の列に合わせた、空間の割り当て（画面が答えを当てた後と同じ）。
    fn fitted(view: &View) -> SpaceSlots {
        let mut slots = SpaceSlots::default();
        slots.fit(view);
        slots
    }

    #[test]
    fn 読み直しで_選んだ点を鍵で引き直し_鍵でない列の名が替わっても選んだまま() {
        // 同じセッションの id（sessionId）のまま、セッションの名が替わった答え（review-27）。
        let mut before = answer();
        before.session_ids = vec!["id-a".to_owned(), "id-b".to_owned()];
        let mut after = before.clone();
        after.sessions[1] = "tpm.renamed".to_owned();
        let view = View::from_frame(&heptascope_core::usage_frame(&before));
        let mut room = Room::new(SpaceSlots::default());
        let chosen = Chosen::of(&view, 1).unwrap();
        room.chosen = Some((chosen.clone(), 1));
        room.answered(&View::from_frame(&heptascope_core::usage_frame(&after)));
        assert_eq!(room.chosen, Some((chosen, 1)));
    }

    #[test]
    fn 点を送り直すのは_答えか割り当てが替わった後の初めの枚だけ() {
        let view = View::from_frame(&heptascope_core::usage_frame(&answer()));
        let mut room = Room::new(fitted(&view));
        let fresh = |room: &mut Room| {
            dots(
                &mut room.dots,
                &view,
                &room.slots,
                None,
                Lens::default(),
                &[],
                heptascope_core::space::EXTENT,
                &mut room.resend,
            )
            .1
        };
        // 初めの枚は送る。次の枚からは、目を動かしても送らない。
        assert!(fresh(&mut room), "初めの枚");
        assert!(!fresh(&mut room), "2 枚目");
        room.eye.drag(30.0, 10.0);
        room.eye.zoom(50.0, 1.0);
        assert!(!fresh(&mut room), "目を動かした枚");
        // 新しい答え（読み直し・期間の替わり）: 送る。
        room.answered(&view);
        assert!(fresh(&mut room), "新しい答えの後の初めの枚");
        assert!(!fresh(&mut room), "新しい答えの後の 2 枚目");
        // 割り当ての替わり: 送る。
        room.slots.z = "apiRequestCount".to_owned();
        room.reassigned();
        assert!(fresh(&mut room), "割り当てを替えた後の初めの枚");
        assert!(!fresh(&mut room), "割り当てを替えた後の 2 枚目");
        // 箱の辺の替わり（そろえの替わり）: 送る。
        let squeezed = [0.5, 1.0, 0.7];
        let mut resend = false;
        let fresh_in = |room: &mut Room, resend: &mut bool| {
            dots(
                &mut room.dots,
                &view,
                &room.slots,
                None,
                Lens::default(),
                &[],
                squeezed,
                resend,
            )
            .1
        };
        assert!(fresh_in(&mut room, &mut resend), "辺が替わった後の初めの枚");
        assert!(!fresh_in(&mut room, &mut resend), "辺が替わった後の 2 枚目");
        assert_eq!(room.dots.as_ref().unwrap().edges, squeezed);
    }

    #[test]
    fn 時刻の無い点の_gpu_の時刻は_どの窓より前で_窓が在れば窓の外に描く() {
        // 時刻の列の無い frame（どの点も時刻が無い）と、使用量の答え（時刻の在る点）。
        let frame = serde_json::json!({
            "protocol": "heptascope/1", "source": {"name": "s"},
            "from": "2026-12-01T00:00:00Z", "to": "2026-12-02T00:00:00Z",
            "fields": [
                {"name": "host", "type": "string", "role": "dimension"},
                {"name": "latency", "type": "number", "role": "measure"}
            ],
            "values": [["a", "b"], [1.0, 2.0]]
        });
        let timeless =
            View::from_frame(&heptascope_core::Frame::parse(&frame.to_string()).unwrap());
        let lens = Lens {
            base_ms: 1_000,
            window: None,
        };
        let edges = heptascope_core::space::EXTENT;
        let dots = Dots::new(&timeless, &fitted(&timeless), None, lens, &[], edges);
        assert_eq!(dots.t, [f32::MIN; 2]);
        // どの窓の始めの秒よりも前なので、GPU の窓の内外の決め（始めより前は外）で、窓が在れば窓の外に描く
        // （CPU の決め（時刻の無い点は窓の外）と同じ）。
        // 時刻の在る点は、期間の初めからの秒。
        let view = View::from_frame(&heptascope_core::usage_frame(&answer()));
        let dots = Dots::new(&view, &fitted(&view), None, lens, &[], edges);
        assert_eq!(dots.t[0], lens.seconds(1_793_491_200_000));
    }

    #[test]
    fn 混み方は_床の同じ升の_落とし線を描く点だけを数え_高さは見ない() {
        let dots = Dots {
            at: vec![
                [0.01, 0.01, -0.5],
                [0.02, 0.03, 0.5],
                [0.5, 0.01, 0.0],
                [0.03, 0.02, 0.1],
                [1.0, -1.0, 0.0],
            ],
            t: vec![0.0, 10.0, 10.0, 10.0, 20.0],
            shown: vec![true, true, true, false, true],
            edges: heptascope_core::space::EXTENT,
            ..Dots::default()
        };
        assert_eq!(dots.crowds(None), [2.0, 2.0, 1.0, 0.0, 1.0]);
        // 時の窓の外の点は数えない（始めは内、終わりは外）。
        assert_eq!(dots.crowds(Some([10.0, 20.0])), [0.0, 1.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn 混み方の升は_箱の辺が縮んでも_辺の同じ割合() {
        let dots = |edges: [f32; 3]| Dots {
            at: (0..CELLS)
                .map(|i| {
                    [
                        ((i as f32 + 0.5) / CELLS as f32 * 2.0 - 1.0) * edges[0],
                        0.0,
                        0.0,
                    ]
                })
                .collect(),
            t: vec![0.0; CELLS],
            shown: vec![true; CELLS],
            edges,
            ..Dots::default()
        };
        for x in [1.0, 0.3, heptascope_core::EDGE_MIN] {
            let crowds = dots([x, 1.0, 0.7]).crowds(None);
            assert!(crowds.iter().all(|&n| n == 1.0), "半分の幅 {x}: {crowds:?}");
        }
    }

    #[test]
    fn 床は_上から見れば下の面_下から見上げれば上の面() {
        let edges = heptascope_core::space::EXTENT;
        let mut eye = Eye::default();
        assert_eq!(far_side(&eye.matrix(1.0), edges, 2), -edges[2]);
        // 見上げる向きまで、縦に引く。
        eye.drag(0.0, -2000.0);
        assert_eq!(far_side(&eye.matrix(1.0), edges, 2), edges[2]);
    }

    #[test]
    fn 描き手が無ければ_painter_在れば_gpu() {
        #[derive(Debug)]
        struct Nothing;
        impl Renderer for Nothing {
            fn draw(&mut self, _: &egui::Painter, _: Scene<'_>) {}
        }
        let mut room = Room::new(SpaceSlots::default());
        assert_eq!(room.renderer(), "painter");
        room.renderer = Some(Box::new(Nothing));
        assert_eq!(room.renderer(), "gpu");
    }

    fn aim_at(x: f32, eye: Eye) -> Option<Aim> {
        Some(Aim {
            at: Pos2::new(x, 300.0),
            eye,
            area: Rect::new([0.0, 0.0], [800.0, 600.0]),
            window: None,
        })
    }

    #[test]
    fn 指の下の点を選び直すのは_指か目が動いた枚と_点が替わった枚だけ() {
        let mut memo = None;
        let mut calls = 0;
        let mut hover = |memo: &mut Option<(Aim, Option<usize>)>, now: Option<Aim>, fresh: bool| {
            aim(memo, now, fresh, |a| {
                calls += 1;
                Some(a.at.x as usize)
            })
        };
        let eye = Eye::default();
        assert_eq!(
            hover(&mut memo, aim_at(10.0, eye), false),
            Some(10),
            "初めの枚"
        );
        // 同じ構え: 前の結果を使う（選び直さない）。
        assert_eq!(
            hover(&mut memo, aim_at(10.0, eye), false),
            Some(10),
            "同じ構え"
        );
        assert_eq!(
            hover(&mut memo, aim_at(10.0, eye), false),
            Some(10),
            "同じ構え"
        );
        // 指が動いた・目が動いた・点が替わった: 選び直す。
        assert_eq!(
            hover(&mut memo, aim_at(11.0, eye), false),
            Some(11),
            "指が動いた"
        );
        let mut turned = eye;
        turned.drag(5.0, 0.0);
        assert_eq!(
            hover(&mut memo, aim_at(11.0, turned), false),
            Some(11),
            "目が動いた"
        );
        assert_eq!(
            hover(&mut memo, aim_at(11.0, turned), true),
            Some(11),
            "点が替わった"
        );
        // 指が空間の外: 無い（選ばない）。戻れば選び直す。
        assert_eq!(hover(&mut memo, None, false), None, "指が外");
        assert_eq!(
            hover(&mut memo, aim_at(11.0, turned), false),
            Some(11),
            "指が戻った"
        );
        drop(hover);
        assert_eq!(calls, 5, "選んだのは、初め・指・目・点・戻りの 5 枚だけ");
    }

    #[test]
    fn 矢じりは_線の先の端に_線に沿って置き_写した線が短ければ無い() {
        let from = pos2(10.0, 20.0);
        let to = pos2(110.0, 20.0);
        let [tip, a, b] = head(from, to).unwrap();
        assert_eq!(tip, to, "先は線の端");
        // 根の 2 つの角は、先から線を戻った所の両側。
        for corner in [a, b] {
            assert!((corner.x - (to.x - HEAD_LENGTH)).abs() < 1e-4, "{corner:?}");
            assert!(
                ((corner.y - to.y).abs() - HEAD_HALF).abs() < 1e-4,
                "{corner:?}"
            );
        }
        assert!(a.y != b.y, "両側");
        // 斜めの線でも、根の真ん中は線の上。
        let to = pos2(40.0, 60.0);
        let [_, a, b] = head(from, to).unwrap();
        let mid = pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let along = (to - from).normalized();
        assert!(((mid - from).normalized() - along).length() < 1e-4);
        assert!(((to - mid).length() - HEAD_LENGTH).abs() < 1e-4);
        // 軸の向きに沿って見る時（写した線が矢じりより短い）と、長さの無い線・数でない線は無い。
        assert_eq!(head(from, from + vec2(HEAD_LENGTH, 0.0)), None);
        assert_eq!(head(from, from), None);
        assert_eq!(head(from, pos2(f32::NAN, 0.0)), None);
    }

    #[test]
    fn 字の枠は_向きの先へ_端が離した長さの所に来るよう置く() {
        let size = vec2(40.0, 10.0);
        // 右へ: 中心は 幅の半分 + 離す長さ。
        assert_eq!(
            beyond(pos2(0.0, 0.0), vec2(1.0, 0.0), size, 6.0),
            pos2(26.0, 0.0)
        );
        // 上へ: 高さの半分 + 離す長さ。
        assert_eq!(
            beyond(pos2(0.0, 0.0), vec2(0.0, -1.0), size, 6.0),
            pos2(0.0, -11.0)
        );
    }

    #[test]
    fn 軸の名は_先に置いた名に重なれば矢の向きへずらし_重ならなければ動かさない() {
        let big = Rect::new([-10_000.0, -10_000.0], [10_000.0, 10_000.0]);
        let rect = egui::Rect::from_center_size(pos2(100.0, 100.0), vec2(40.0, 10.0));
        let u = vec2(1.0, 0.0);
        assert_eq!(place(rect, u, &[], big), rect, "重ならない");
        let other = egui::Rect::from_center_size(pos2(110.0, 100.0), vec2(40.0, 10.0));
        let moved = place(rect, u, &[other], big);
        assert!(!moved.intersects(other), "{moved:?}");
        assert_eq!(moved.center().y, 100.0, "矢の向きにだけずらす");
        assert!(moved.center().x > 100.0);
        // どの向きへ限りまでずらしても重なる時は、矢の向きへずらした最後の所。
        let wall = egui::Rect::from_center_size(pos2(100.0, 100.0), vec2(5000.0, 5000.0));
        let last = place(rect, u, &[wall], big);
        assert_eq!(last.center().x, 100.0 + NAME_STEP * NAME_TRIES as f32);
    }

    #[test]
    fn 同じ端に寄せた_2_つの軸の名は重ならない() {
        // 狭い枚で、X と Y の矢の先がどちらも右の端の外に写る時: 矢の向き（右）へずらしても枠の端に戻されるので、横へずらす。
        let area = Rect::new([0.0, 0.0], [400.0, 300.0]);
        let size = vec2(120.0, 16.0);
        let u = vec2(1.0, 0.0);
        let first = place(
            egui::Rect::from_center_size(pos2(450.0, 150.0), size),
            u,
            &[],
            area,
        );
        let second = place(
            egui::Rect::from_center_size(pos2(470.0, 155.0), size),
            u,
            &[first.expand(LABEL_GAP)],
            area,
        );
        assert!(!second.intersects(first), "{first:?}・{second:?}");
        for r in [first, second] {
            assert!(
                r.max.x <= 400.0 - NAME_MARGIN + 0.01 && r.min.y >= 0.0,
                "{r:?}"
            );
        }
    }

    #[test]
    fn 字の枠は_枠の外へはみ出す分だけ内へ寄せ_はみ出さなければ動かさない() {
        let area = Rect::new([0.0, 0.0], [400.0, 300.0]);
        let size = vec2(80.0, 16.0);
        let inside = egui::Rect::from_min_size(pos2(100.0, 100.0), size);
        assert_eq!(within(inside, area), inside, "内なら動かさない");
        // 右の端を越える名（狭い枚の X の名）: 右の端から離した所まで左へ。縦は動かさない。
        let right = egui::Rect::from_min_size(pos2(360.0, 100.0), size);
        let moved = within(right, area);
        assert_eq!(moved.max.x, 400.0 - NAME_MARGIN);
        assert_eq!(moved.min.y, 100.0);
        // 左の上の角の外: 両方の向きに寄せる。
        let corner = egui::Rect::from_min_size(pos2(-30.0, -5.0), size);
        assert_eq!(within(corner, area).min, pos2(NAME_MARGIN, NAME_MARGIN));
        // 枠より広い字は、左の端に合わせる（字の頭が読める）。
        let wide = egui::Rect::from_min_size(pos2(50.0, 100.0), vec2(500.0, 16.0));
        assert_eq!(within(wide, area).min.x, NAME_MARGIN);
    }

    #[test]
    fn 軸の矢の端は_原点から出る辺の正の端() {
        use heptascope_core::space::EXTENT;
        for edges in [EXTENT, [0.5, 1.0, 0.02]] {
            for k in 0..3 {
                let end = axis_end(edges, k);
                for j in 0..3 {
                    let want = if j == k { edges[j] } else { -edges[j] };
                    assert_eq!(end[j], want, "軸 {k} の成分 {j}");
                }
            }
        }
        assert_eq!(origin(EXTENT), heptascope_core::ORIGIN);
    }

    /// 字の数を幅にする量り（試験用）。
    fn chars(s: &str) -> f32 {
        s.chars().count() as f32
    }

    #[test]
    fn 操作の字は_入れば_1_行のまま_入らなければ区切りの所でだけ折り_字を替えない() {
        let ja =
            "ドラッグで回転 ・ ホイールで拡大縮小 ・ ダブルクリックで視点を戻す ・ クリックで選択";
        assert_eq!(hint_lines(ja, 1000.0, chars), vec![ja.to_owned()]);
        // 2 項目ずつ入る幅（「ドラッグで回転 ・ ホイールで拡大縮小 ・」は 21 字）。区切りの字は前の行の終わりに残る。
        let lines = hint_lines(ja, 21.0, chars);
        assert_eq!(
            lines,
            vec![
                "ドラッグで回転 ・ ホイールで拡大縮小 ・",
                "ダブルクリックで視点を戻す ・",
                "クリックで選択",
            ]
        );
        // 行を空白でつなぐと、元の字に戻る（落としたのは行の終わりの空白だけ）。
        assert_eq!(lines.join(" "), ja);
        // 1 項目が幅より長くても、捨てずに 1 行にする。
        let narrow = hint_lines(ja, 3.0, chars);
        assert_eq!(narrow.len(), 4);
        assert_eq!(narrow.join(" "), ja);
        // 英語の区切り（・でなく ·）でも折る。
        let en = "Drag: rotate · Wheel: zoom · Double-click: reset · Click: select";
        assert_eq!(hint_lines(en, 30.0, chars).join(" "), en);
        assert!(hint_lines(en, 30.0, chars).len() > 1);
        // 区切りが無ければ折らない。
        assert_eq!(
            hint_lines("abc def", 1.0, chars),
            vec!["abc def".to_owned()]
        );
    }
}
