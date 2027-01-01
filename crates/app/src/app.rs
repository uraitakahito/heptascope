//! 画面。上の帯（名・画面の切り替え・期間・読み直す・読めた時刻）・知らせの帯（途中まで・届かない・結べない）・
//! 左の盤（データソースの切り替え・点の種類の段・結べなかった物の注・最後に触った図の欄の割り当てと凡例）・中央（散布図・空間・表の割り。
//! [`crate::panes`]）・右の盤（空間が見えている時と、点を選んだ時。選んだ点の中身と、結んだ点なら表ごとの素の行）・
//! 中央の下のタイムライン（棒・時の窓・再生）。空間の画面は [`crate::space`]、タイムラインは [`crate::strip`]。
//!
//! 点の種類: データソースのまま（今のデータソースの既定の表の行）か、読んだ frame の手がかりの `joined` で名を付けた結び。結びは、結びの表を
//! 1 つずつ読み（[`App::poll`]）、みな読めたら芯で結んで（[`heptascope_core::join::join`]）出す。結んだ物も覚えない。
//!
//! 最後に触った図（[`App::screen`]。`data-view`）: 図の枚の中を押す（引く・押して選ぶも）か、その tab を開くと、その図に
//! なる。上の帯の「散布図」「空間」も、その図にして、その tab を開く。左の盤が替えるのは、この図の割り当て。
//! 時の窓の外の点は、散布図では灰で薄く、空間では色の無いガラスで描き、指で選ばない。
//!
//! HTTP を持たない。読めた frame（[`App::loaded`]）と読めなかった訳（[`App::failed`]）と今の時刻（[`App::poll`]）は、
//! 外（wasm の入口か、試験）から渡す。
use std::collections::VecDeque;

mod settings;

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2};
use heptascope_core::align::{self, Note};
use heptascope_core::frame::{Agg, Hints, Joined, Role, Text, ValueNote};
use heptascope_core::join::{self, Join, JoinError, Measure};
use heptascope_core::view::{cell, grouped, number_text};
use heptascope_core::{
    Axis, Bars, Cut, Eye, Frame, Kind, Levels, Matcher, RADIUS_MAX, Spacing, Span, Unit, View,
    Window, level_texts, ramp, splice,
};

use crate::form;
use crate::i18n::{self, Lang, t, t_args};
use crate::pace::Look;
use crate::panes::{Layout, Pane};
use crate::shown::Cap;
use crate::space::{Lens, Raw, Renderer, Room, Timing, least};
use crate::state::{
    Aligned, Aligns, Chosen, EXTEND_MS, FULL_EVERY_MS, Failure, Listed, Listing, Period, Pinned,
    ReadLimit, Refresh, Request, Screen, Slots, SpaceSlots, Spacings, Start, Status, Style, blank,
    eye_marks, eye_of, letters, scale_id,
};
use crate::strip::{self, Strip};
use crate::table::{self, Sheet};
use crate::theme::{
    self, ACCENT, BAND, BG, CARD, DIVIDER, DIVIDER_WIDTH, FG, LINK, MUTE, NOTICE_BG, NOTICE_FG,
    OUTSIDE, OUTSIDE_FADE,
};
use heptascope_core::space::{Plane, bands, painted, spread};

/// 色の凡例に出すカテゴリの数（越えた分は「ほか」にまとめる）。
const LEGEND_NAMES: usize = 12;

/// 読めた答え（図にした物と、帯に出す欄）。
#[derive(Debug)]
struct Loaded {
    view: View,
    /// まとめる前の行の数。
    rows: usize,
    /// 途中までなら、その訳（`truncatedBy` の `pages`・`time`・`size`）と、誰が・どこで止めたか（[`Ending`]）。
    ending: Ending,
    /// データソースが答えた時刻（RFC 3339）。
    as_of: Option<String>,
    /// 答えの期間（読めなければ無く、タイムラインも出さない）。
    span: Option<Span>,
    /// 期間を分けた棒の主の量（タイムライン）。
    bars: Bars,
    /// 出してよい画面（frame の手がかりの `views`。[`Screen::ALL`] の順）。
    screens: Vec<Screen>,
    /// 結んだ点なら、結んだ物（データソースのままなら無い）。
    joint: Option<Joint>,
    /// データソースのままなら、読んだ frame（データソースの一覧が届いた時に、手がかりの結びを集め直す。結んだ点なら [`Joint::frames`]）。
    /// 続きを読んでいる間に出した途中の答えでは無い（行は続きの持つ frame だけが持つ。[`Follow::held`]）。
    frame: Option<Frame>,
    /// 読んだ回の期間・データソース・点の種類（読み足すのは、今のと同じ答えだけ）。
    key: Key,
    /// 直近を読み足して継いだ答えか（偽なら、期間の全部を読んだ答え）。
    extended: bool,
}

impl Loaded {
    /// 出している点の元の frame（データソースのままなら読んだ frame、結んだ点なら結びの表の frame）。
    fn frames(&self) -> &[Frame] {
        match (&self.joint, &self.frame) {
            (Some(joint), _) => &joint.frames,
            (None, Some(frame)) => std::slice::from_ref(frame),
            (None, None) => &[],
        }
    }
}

/// 結んだ点の答え: 結び・結んだ物（結んだ表は欄の名に表の名を添えてある）・結んだ表の frame（結びの `tables` の順）。
#[derive(Debug)]
struct Joint {
    joined: Joined,
    join: Join,
    frames: Vec<Frame>,
}

/// 右の盤に出す、表ごとの素の行の数（越えた分は「ほか n 行」）。
const RAW_SHOWN: usize = 3;

/// 結びを描けない訳（受け渡しの定めの「結ぶ時に…その結びを描かず、訳を画面に出す」）。
#[derive(Clone, Debug, PartialEq)]
enum Unjoined {
    /// 結びの表（結びの `tables` の番号）を読めなかった。
    Read(usize, Failure),
    /// 結べない（どれかの表に鍵の `entity` の列が無い・期間の絞りの列が無いなど）。
    Join(JoinError),
    /// 読んだ表のどれも、もう結びを述べていない。
    Gone,
    /// 入口の `#points=` の結びを探す間に、読めないデータソースが在って、探しきれなかった（読めなかったデータソースの名）。
    Unsearched(Vec<String>),
}

impl Unjoined {
    /// 訳の id（`data-join-failure`）。
    fn id(&self) -> &'static str {
        match self {
            Self::Read(..) => "read",
            Self::Join(JoinError::Count { .. } | JoinError::Table(_)) => "table",
            Self::Join(JoinError::Entity(_)) => "entity",
            Self::Join(JoinError::Within { .. }) => "within",
            Self::Gone => "missing",
            Self::Unsearched(_) => "unsearched",
        }
    }
}

/// 出している答えが途中までの訳（知らせの帯の字・`data-cut-by`・`data-follow`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Partial {
    /// heptascope の server が自分の上限で止めた（答えの header `Heptascope-Cut`。値は止めた訳）。
    Limit(Cut),
    /// header の無い途中まで（データソースが自分で切ったか、header を書かない古い server。誰が切ったかを決めつけない）。
    Source,
    /// 続きを読む間に、見る人が「ここで止める」で止めた。
    Stopped,
    /// データソースが、前に使った続きの印をまた返した（その答えの行は足していない）。
    Looped,
    /// 続きの問いを読めなかった（読めた所までを出している）。
    Failed,
}

impl Partial {
    /// 答え `frame`（続きを継いだ物も）と、その header の訳 `header` から決める途中まで（全部なら無い）。
    fn of(frame: &Frame, header: Option<Cut>) -> Option<Self> {
        match header {
            Some(cut) => Some(Self::Limit(cut)),
            None if frame.truncated => Some(Self::Source),
            None => None,
        }
    }

    /// 誰が切ったか（`data-cut-by`）。続きを止めた・巡った・読めなかった答えは、heptascope が止めた答えの続きなので `heptascope`。
    fn by(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Limit(_) | Self::Stopped | Self::Looped | Self::Failed => "heptascope",
        }
    }
}

/// 出した答えの終わり方: 途中までの訳（`truncatedBy`）・誰がどこで止めたか・その読みで出した続きの問いの数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Ending {
    /// `truncatedBy` の訳（[`cut_of`]。結んだ点なら、初めの途中までの表の物）。
    cut: Option<Cut>,
    /// 途中までなら、その訳（結んだ点なら、初めの途中までの表の物）。
    partial: Option<Partial>,
    /// 続きの問いの数（結んだ点なら、表のみなの和）。
    follows: usize,
}

/// 読みの回の、続きを読んでいる表: 元の問い（続きの問いは、これに `next` を付ける。窓は元のまま）・継いだ frame・使った続きの印
/// （みな覚えて、巡りを見る）・出した続きの問いの数。
#[derive(Debug)]
struct Follow {
    base: Request,
    held: Frame,
    used: Vec<String>,
    turns: usize,
}

/// 読みの回の用（[`Round`]）。
#[derive(Debug)]
enum Errand {
    /// 今のデータソースの既定の表を読む（データソースのまま）。
    Source,
    /// 入口の `#points=` の結びを、データソースの一覧の順に、データソースの既定の表の手がかりから探す（読めなかったデータソースの名）。
    Seek(Vec<String>),
    /// 結びの表を、結びの `tables` の順に読む（読めた frame と、その途中までの訳）。
    Join(Joined, Vec<(Frame, Option<Partial>)>),
}

/// 読みの回: 1 つずつ読む問いの残りと、その用。回は、始めた時の期間・データソース・点の種類（`key`）の物で、答えが届いた時に今のと
/// 違えば（読んでいる間に選び替えた）捨てる。
#[derive(Debug)]
struct Round {
    key: Key,
    /// 出している問い（答えか訳を待っている物）。
    asked: Request,
    /// まだ出していない問い（頭から。どの問いも、回を始めた時の同じ期間）。
    queue: VecDeque<Request>,
    errand: Errand,
    /// 読み足しの回なら、持つ frame と継ぐ窓の始め（期間の全部の読みなら無い）。
    extend: Option<Extend>,
    /// 続きを読んでいる表（無ければ、続きを読んでいない）。
    follow: Option<Follow>,
    /// この回で出した続きの問いの数（表のみなの和）。
    follows: usize,
    /// 見る人が「ここで止める」で止めた（この回の残りの表も、続きを読まない）。
    stopped: bool,
}

/// 読み足しの回の、継ぐ物: 持つ frame（データソースのままなら 1 つ、結んだ点なら結びの `tables` の順）と、継いだ frame の窓の始め
/// （問いの終わり − 期間。[`Request::back`] と同じそろえ方の字）。
#[derive(Debug)]
struct Extend {
    held: Vec<Frame>,
    from: String,
}

/// 読みの回を見分ける、期間・データソース・点の種類（結びの id）。
type Key = (Period, Option<String>, Option<String>);

/// frame の途中までの訳（`truncatedBy` の `pages`・`time`・`size` だけを読む）。
fn cut_of(frame: &Frame) -> Option<Cut> {
    match frame.truncated_by.as_deref() {
        Some("pages") => Some(Cut::Pages),
        Some("time") => Some(Cut::Time),
        Some("size") => Some(Cut::Size),
        _ => None,
    }
}

/// 続きの問いの答え `page`（`header` はその答えの header `Heptascope-Cut` の訳）を、続きを読んでいる表の継いだ frame `held` の
/// 後ろに継ぐ（`page` の行は `held` へ移る）。継げない（巡った・合わない）時は、`held` を継いだ所までのままにして、止めた訳を返す:
/// heptascope が上限で止めた答え（header が在る）の続きの印が、前に使った印 `used` なら（A → B → A も）、その答えの行を足さずに
/// 止める（読み続けないため）。header の無い答え（データソースが自分で切ったページ）は、そこから続けないので巡りと見ずに継ぐ
/// （server が、データソースの切ったページを巡りと見ないのと同じ）。列の記述・窓などが合わなければ、読めなかった続きとして止める。
fn continued(
    used: &[String],
    held: &mut Frame,
    page: Frame,
    header: Option<Cut>,
) -> Result<(), Partial> {
    if header.is_some() && page.next.as_ref().is_some_and(|next| used.contains(next)) {
        return Err(Partial::Looped);
    }
    #[cfg(target_arch = "wasm32")]
    let name = page.source.name.clone();
    match splice::follow(held, page) {
        Ok(()) => Ok(()),
        Err(why) => {
            // 訳は console に 1 行（log は wasm の入口だけが持つ）。
            #[cfg(target_arch = "wasm32")]
            log::warn!("続きのページを継げない（{why}）。読めた所までを出す: {name}");
            #[cfg(not(target_arch = "wasm32"))]
            let _ = why;
            Err(Partial::Failed)
        }
    }
}

/// 結びの表 `item` の、画面に出す名（`<データソースの名>/<表の名>`。既定の表はデータソースの名だけ）。読めなかった表にも使うので、frame でなく
/// 結びの字から作る。
fn item_name(joined: &Joined, table: usize) -> String {
    joined.tables.get(table).map_or_else(String::new, |item| {
        let name = match &item.table {
            Some(name) => format!("{}/{name}", item.source),
            None => item.source.clone(),
        };
        i18n::shown(&name, Cap::Name)
    })
}

/// 左の盤のデータソースの下の 1 行: 1 点が何を束ねた物か（時刻の列の枠 `bucket_ms` と、束ねる鍵の列 `key` から。frame の字だけで決まる）。
/// 鍵の名は列の見せる名。隠した鍵の列は、結びの名（`entity`）と同じ名の見せる列が在れば、その列の名にする（例 店の id → 店）。
/// 在らなければ、隠した列の `label` か「隠した鍵」で出す（隠した列の id は出さない）。
fn point_unit(view: &View) -> String {
    let fields = view.fields();
    let mut keys: Vec<String> = Vec::new();
    for field in fields.iter().filter(|f| f.key) {
        // 隠した鍵の列は、entity と同じ名の見せる列が在れば、その列の名で出す。無ければ、隠した列の label か「隠した鍵」で出す
        // （鍵が在ることは落とさない。隠した列の名は出さない）。
        let label = if field.hidden {
            let entity = field.entity.as_deref();
            match fields
                .iter()
                .find(|f| Some(f.name.as_str()) == entity && !f.hidden)
            {
                Some(shown) => i18n::field_label(shown),
                None => i18n::pick(&field.label).unwrap_or_else(|| t("side-unit-hidden-key")),
            }
        } else {
            i18n::field_label(field)
        };
        if !keys.contains(&label) {
            keys.push(label);
        }
    }
    let bucket = view.bucket_ms().filter(|ms| *ms > 0).map(strip::width_text);
    let keys = keys.join(&t("side-unit-join"));
    match (bucket, keys.is_empty()) {
        (Some(bucket), false) => t_args(
            "side-unit-keys-bucket",
            &[("keys", keys.into()), ("bucket", bucket.into())],
        ),
        (None, false) => t_args("side-unit-keys", &[("keys", keys.into())]),
        (Some(bucket), true) => t_args("side-unit-bucket", &[("bucket", bucket.into())]),
        (None, true) => t("side-unit-row"),
    }
}

/// 結びの見せる名（今の言語の字・ほかの言語の字・id）。
fn join_label(id: &str, label: &Text) -> String {
    i18n::pick(label).unwrap_or_else(|| id.to_owned())
}

/// 結んだ表の列（鍵の列のほか）の見せる名を、表の列の名に表の名を添えた物にする（[`i18n::joined_label`]）。
fn label_columns(join: &mut Join, frames: &[Frame]) {
    for c in 0..join.frame.fields.len() {
        let Some(frame) = join.table_of(c).and_then(|t| frames.get(t)) else {
            continue;
        };
        let name = join.frame.fields[c]
            .name
            .split_once('.')
            .map_or("", |(_, name)| name);
        if let Some(field) = frame.fields.iter().find(|f| f.name == name) {
            join.frame.fields[c].label = i18n::joined_label(field, frame);
        }
    }
}

/// 点ごとの、図の上の値（欄の割り当てか答えが替わった時だけ作り直す）。
#[derive(Debug, Default)]
struct Dots {
    /// 描く順（大きい点から。小さい点が、大きい点の下に隠れない）の、点の番号。
    order: Vec<usize>,
    at: Vec<[f64; 2]>,
    color: Vec<Color32>,
    radius: Vec<f32>,
}

impl Dots {
    fn new(view: &View, slots: &Slots) -> Self {
        let n = view.len();
        let [x, y] = slots.axes(view);
        let (size, color) = (
            view.axis(slots.size.as_str()),
            view.axis(slots.color.as_str()),
        );
        let radius: Vec<f32> = (0..n).map(|i| view.radius(size.column, i)).collect();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|a, b| radius[*b].total_cmp(&radius[*a]));
        Self {
            order,
            // カテゴリの軸は、空間と同じく名の周りにずらして描く（芯の `spread`。X・Y に空間の軸の番号 0・1 を渡すので、同じ点は
            // 空間の X・Y と同じだけずれる）。押す所・選んだ枠・描く所は、みなこの位置を引くので、どれも同じ所になる。
            at: (0..n)
                .map(|i| {
                    [(x, 0), (y, 1)].map(|(axis, k)| {
                        let v = view.value(axis, i);
                        if view.kind(axis.column) == Some(Kind::Category) {
                            v + spread(view, i, k)
                        } else {
                            v
                        }
                    })
                })
                .collect(),
            color: (0..n)
                .map(|i| theme::color(view.color(color.column, i)))
                .collect(),
            radius,
        }
    }
}

/// 入口の名（開いた時に読みたいデータソースの名）の出どころ。帯の字を選ぶ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// 入口の URL の `#source=<名>`。
    Url,
    /// このブラウザに覚えた名（見る人が前に選んだデータソース）。
    Memory,
}

/// 入口の名を、そのまま読めていない訳（帯に出す）。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fallback {
    /// データソースの一覧を読めないので、入口の名を一覧で確かめずに読んでいる（一覧が読めたら照らし、無ければ決め直す）。
    Unlisted(Origin, String),
    /// データソースの一覧に、入口の名が無い（決め方の次の段で決めたデータソースを出すか、選ぶ画面を出す）。
    Dropped(Origin, String),
}

/// 画面。
#[derive(Debug, Default)]
pub struct App {
    /// 画面の言語（上の帯の右の切り替え。描く前に [`i18n::set`] で置く）。
    lang: Lang,
    period: Period,
    /// 最後に触った図（左の盤が替える割り当ての図）。
    screen: Screen,
    /// 中央の割り。
    layout: Layout,
    /// 散布図の割り当て。
    slots: Slots,
    /// 入口の URL が決めた置き場（初めの答えの手がかりの割り当てを当てない）。
    pinned: Pinned,
    /// 入口の URL の `#` から後ろの字（初めの答えが届いたら、その frame の列で欄の引数を読み直す）。
    hash: String,
    /// URL に `lang=` を書くか（開いた URL に `lang=` が在ったか、見る人が言語を替えた）。
    lang_named: bool,
    /// 開いて初めの答えを出したか（それまでは、URL を書き替えない。[`App::url`]）。
    opened: bool,
    /// 開いて初めの答えを出す前に、見る人が条件を替えた（期間・図・言語・データソース・点の種類）。
    early: bool,
    /// 開いて初めの答えを出した直後の URL の字（それより後の替わりだけを書く。[`App::url_base`]）。
    url_base: Option<String>,
    /// 入口の URL の、開いて初めの答えで当てる値（表の並べ・選んだ点・空間の目）。
    waiting: Waiting,
    /// 空間の画面の状態。
    room: Room,
    /// 前に読めた答え（届かなくなっても、出したままにする）。
    loaded: Option<Loaded>,
    /// いちばん新しい読みが届かなかったなら、その訳。
    failure: Option<Failure>,
    /// 読んでいる間（問いを返してから、答えか訳を渡されるまで）。
    loading: bool,
    /// 読み直しを求められた（「読み直す」・「もう 1 度」・期間の選び替え）。
    wanted: bool,
    /// 前に読み始めた時刻（UNIX の時刻。ミリ秒）。
    asked_at: Option<i64>,
    /// 出している答えの元の、最後の期間の全部の読みを読み始めた時刻（UNIX の時刻。ミリ秒。[`FULL_EVERY_MS`] を数える）。全部の読みが
    /// 出せた時（[`App::present`]）だけ進む: 読めなかった・結べなかった全部の読みでは、6 時間ごとの全部の読みを飛ばさない。
    full_at: Option<i64>,
    /// 読んでいる期間の全部の読みを読み始めた時刻（出せたら [`App::full_at`] に移す）。
    full_asked: Option<i64>,
    /// 次の自動の読み直しは、読み足さずに期間の全部を読む（前の読み足しを継げなかった）。
    full_next: bool,
    /// これから出す答えは、読み足して継いだ物（[`App::present`] が [`Loaded::extended`] に移す）。
    extending: bool,
    /// データソースの一覧（`/api/sources` の名。書かれた順）。まだ届いていなければ無い（届くまでは、データソースを決めない）。
    sources: Option<Vec<String>>,
    /// server の既定のデータソースの名（`/api/sources` の `default`。server の設定 `HEPTASCOPE_DEFAULT_SOURCE` を書いた時だけ
    /// 在る）。開いた時の決め方の段の 1 つ（[`App::fallen`]）で、読む時は、ほかのデータソースと同じく名を付けて読む。
    default: Option<String>,
    /// このブラウザに覚えた名（見る人が前に選んだデータソース。入口が [`App::with_source_memory`] で渡す）。
    remembered: Option<String>,
    /// このブラウザに覚える名（見る人がデータソースを選んだ時と、覚えた名が前の名だった時。[`App::take_source`] で入口が
    /// 取り出して覚える）。
    source_memo: Option<String>,
    /// 表の一覧の分かるデータソースの表の名（並びの初めが既定の表）: データソースの一覧（`/api/sources` の `tables`）と、届いた frame の手がかり
    /// （`hints.tables`）から覚える。結びの表を照らす。
    tables: Vec<(String, Vec<String>)>,
    /// 今のデータソースの名。まだ決めていなければ無い（一覧を待っている間・選ぶ画面・点の種類で結びを探している間）。
    source: Option<String>,
    /// データソースの一覧を読み始めたか（開いて初めの 1 度）。
    sources_asked: bool,
    /// データソースの一覧の読み直しを求められた（一覧が読めないまま、読み直した時）。
    sources_wanted: bool,
    /// データソースの一覧を読んでいる間（[`App::sources_request`] が真を返してから、結果を渡されるまで）。
    sources_loading: bool,
    /// 入口の名を、そのまま読めていない訳（帯か選ぶ画面に出す）。
    fallback: Option<Fallback>,
    /// データソースの前の名から今の名への読み替え（`/api/sources` の `aliases`。入口の `#source=` に前の名が書かれていたら、今の名で開く）。
    aliases: Vec<(String, String)>,
    /// データソースの名ごとの題（読めた frame の `source.title` か、`/api/sources` の `title`。後に知った方）。切り替えの button に出す。
    titles: Vec<(String, Text)>,
    /// 最後に描いたデータソースの切り替えの button の中心（切り替えの名の順。描いていなければ空。`data-sources-at`）。
    source_spots: Vec<Pos2>,
    /// 最後に描いた選ぶ画面の button の中心（一覧の名の順。描いていなければ空。`data-choices-at`）。
    choice_spots: Vec<Pos2>,
    /// 今の点の種類（結びの id）。データソースのままなら無い。
    points: Option<String>,
    /// 今の点の種類の結び（入口の `#points=` の結びを、まだ見つけていなければ無い）。
    spec: Option<Joined>,
    /// 左の盤の点の種類の段に出す結び（読んだ frame の手がかりの `joined` を集めた物。[`join::gather`]）。
    joins: Vec<Joined>,
    /// 今の読みの回（無ければ、読んでいない）。
    round: Option<Round>,
    /// 結びを描けない訳（今の結びの、いちばん新しい読み）。
    unjoined: Option<Unjoined>,
    /// 入口の `#points=` の結びが、どのデータソースの既定の表にも無かった（その id。帯に出す）。
    missing: Option<String>,
    /// 最後に描いた点の種類の段の button の中心（頭が「データソースのまま」。描いていなければ空。`data-kinds-at`）。
    kind_spots: Vec<Pos2>,
    /// 読めた答えの数。図の範囲（寄せた所・動かした所）は、答えごとに初めに戻す。
    generation: u64,
    /// いま出している図の範囲（X の下・X の上・Y の下・Y の上）。
    bounds: Option<[f64; 4]>,
    /// 点ごとの値。無ければ、描く前に作る。
    dots: Option<Dots>,
    /// タイムライン（時の窓と再生）。
    strip: Strip,
    /// 前に [`App::poll`] に渡された時刻（再生は、その差で進める）。
    polled_at: Option<i64>,
    /// 最後の枚で、散布図の指の下に在った点。
    hovered: Option<usize>,
    /// 押された link（用語の項・値の解説のページなど）の URL（[`App::take_opens`] で入口が取り出して開く）。
    opens: Vec<String>,
    /// 最後に描いた散布図の、図の座標と画面の写し。
    plotted: Option<egui_plot::PlotTransform>,
    /// 最後に描いた散布図で、選んだ点の枠を描いた所。
    ring: Option<Pos2>,
    /// 最後に描いた散布図で、X・Y に区画の帯と境の線を描いたか。
    scatter_bands: [bool; 2],
    /// 最後に描いた散布図で描いた点の数か、上限を越えて描かなかった訳（`data-drawn`・知らせの帯）。
    scatter_plotted: Plotted,
    /// 絞りの字（表の枚の上の欄と、しまった帯の欄）。
    filter: String,
    /// 絞りのバージョン（絞りの字か答えが替わるたびに進める。表の行を拾い直す）。
    filtered: u64,
    /// 点ごとに、絞りに合うか（今の答えの点の並び）。
    matched: Vec<bool>,
    /// `matched` を引いた絞りの決まり（字を替えても、決まりが同じなら引き直さない）。
    matcher: Option<Matcher>,
    /// 表の枚。
    sheet: Sheet,
    /// 上の帯の、名（heptascope）の後ろから「読み直す」までの幅（前の枚で量った物。狭い窓で名を落とすかを決める）。
    top_rest: f32,
    /// 自動の読み直しの間（設定の画面で選ぶ。入口がこのブラウザに覚える）。
    refresh: Refresh,
    /// 見る人が自動の読み直しの間を選んだ（[`App::take_refresh`] で入口が取り出して覚える）。
    refresh_chosen: bool,
    /// 見る人が上の帯の選び箱で言語を選んだ（[`App::take_lang`] で入口が取り出して覚える）。
    lang_chosen: bool,
    /// 開いている設定の画面の分類。閉じていれば無い。
    settings: Option<settings::Topic>,
    /// 最後に描いた歯車の中心（`data-gear-at`）。
    gear_spot: Option<Pos2>,
    /// 最後に描いた言語の選び箱の中心と、一覧を押せる枠で描いていれば、その名の中心（[`Lang::ALL`] の順。`data-lang-at`）。
    lang_spots: Vec<Pos2>,
    /// 最後に描いた設定の画面の、自動の読み直しの間の button の中心（[`Refresh::ALL`] の順。描いていなければ空。`data-refresh-at`）。
    refresh_spots: Vec<Pos2>,
    /// 読む量（設定の画面で選ぶ。入口がこのブラウザに覚える）。
    read_limit: ReadLimit,
    /// 見る人が読む量を選んだ（[`App::take_read_limit`] で入口が取り出して覚える）。
    read_limit_chosen: bool,
    /// 読みの通しの番号（[`App::serial`]）。読みを始める・「ここで止める」・期間やデータソースや点の種類の選び替え・読む量の替えで
    /// 進める。答えは、問いを出した時の番号と一緒に渡され（[`App::answered`]）、今の番号でなければ捨てる。
    serial: u64,
    /// 出している問いの番号（答えか訳を待っている間だけ在る）。
    asked_serial: Option<u64>,
    /// 最後に描いた知らせの帯の「ここで止める」の中心（`data-stop-at`）。
    stop_spot: Option<Pos2>,
    /// 最後に描いた知らせの帯の、続きを読めなかった時の「もう 1 度」の中心（`data-retry-at`）。
    retry_spot: Option<Pos2>,
    /// 最後に描いた設定の画面の分類の中心（左に並ぶ順。描いていなければ空。`data-topics-at`）。
    topic_spots: Vec<Pos2>,
    /// 最後に描いた設定の画面の、読む量の button の中心（[`ReadLimit::ALL`] の順。描いていなければ空。`data-read-limit-at`）。
    read_limit_spots: Vec<Pos2>,
}

/// 入口の URL の、開いて初めの答えで 1 度だけ当てる値（[`App::present`]）。データソースを替えたら捨てる。
#[derive(Debug, Default)]
struct Waiting {
    sort: Option<(String, bool)>,
    pick: Option<heptascope_core::Key>,
    eye: Option<[i32; 3]>,
}

impl App {
    /// 初めの画面（期間は 31 日・欄の割り当ては空・まだ何も読んでいない）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 押された link（用語の項・値の解説のページなど）の URL を取り出す（取り出した後は空）。ブラウザの入口が毎枚呼び、新しい tab で開く
    /// （開く側は opener を渡さない）。画面は URL の先を読まない。
    pub fn take_opens(&mut self) -> Vec<String> {
        std::mem::take(&mut self.opens)
    }

    /// 入口の URL の `#` から後ろの字（[`Start::parse`]）で、初めの状態（期間・画面・欄の割り当てなど）を決めて始める画面
    /// （まだ何も読んでいない）。欄の引数は、まだ frame が無いので、列の無い写し（[`blank`]）で読み（みな知らない値で、既定の
    /// 割り当てのまま）、初めの答えが届いたら、その frame の列で読み直す（[`App::loaded`]）。
    ///
    /// 点の種類（`#points=<結びの id>`）が在れば、データソース（`#source=`）は読み飛ばす（結びはデータソースをまたぐ）。結びは、データソースの一覧の順に
    /// データソースの既定の表を読んで、その手がかりから探す（[`App::poll`]）。どのデータソースにも無ければ、データソースのままにし（データソースは
    /// 開いた時の決め方の、入口の URL の後ろの段で決める。[`App::fallen`]）、帯に出す。
    ///
    /// データソースは、一覧（`/api/sources`）が届いてから決める（[`App::listing_loaded`]）。それまでは読まない。
    pub fn starting(hash: &str) -> Self {
        let mut start = Start::parse(hash, blank(), &Hints::default());
        if start.points.is_some() {
            start.source = None;
        }
        let mut layout = Layout::new(start.screen);
        if start.sheet {
            layout.show_sheet();
        }
        let lang_named = hash
            .strip_prefix('#')
            .unwrap_or(hash)
            .split('&')
            .any(|pair| pair.split_once('=').is_some_and(|(name, _)| name == "lang"));
        Self {
            hash: hash.to_owned(),
            lang_named,
            period: start.period,
            screen: start.screen,
            layout,
            waiting: Waiting {
                sort: start.sort,
                pick: start.pick,
                eye: start.eye,
            },
            slots: start.slots,
            pinned: start.pinned,
            room: Room::new(start.space).styled(start.style).gauged(start.fps),
            strip: Strip::starting(start.window, start.play),
            filter: start.filter,
            source: start.source,
            points: start.points,
            ..Self::default()
        }
    }

    /// 画面の言語を決める（wasm の入口が、`boot.js` の決めた `<html lang>` を渡す。渡さなければ日本語）。
    pub fn with_lang(mut self, lang: Lang) -> Self {
        self.lang = lang;
        self
    }

    /// 今の画面の言語。
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// 裏の tab から戻った（入口が知らせる）。居ない間を、空間を描く速さに数えない。
    pub fn returned(&mut self) {
        self.room.pause();
    }

    /// 前の枚で、CPU が 1 枚を作った長さ（秒。入口が eframe から渡す）。描く速さの板に出す。
    pub fn cpu(&mut self, seconds: f32) {
        self.room.cpu(seconds * 1000.0);
    }

    /// 空間の点の描き手を渡す（wasm の入口が GPU の描き手を渡す）。渡さなければ、点も egui の Painter で描く（native の試験）。
    pub fn with_renderer(mut self, renderer: Box<dyn Renderer>) -> Self {
        self.room.equip(renderer);
        self
    }

    /// 今の読みの回を見分ける、期間・データソース・点の種類。
    fn key(&self) -> Key {
        (self.period, self.source.clone(), self.points.clone())
    }

    /// 答えか訳が届いた: 今の読みの回を返す。回が、今の期間・データソース・点の種類の物でなければ（読んでいる間に選び替えた。選び替えた
    /// 時に、もう読み直しを求めてある）、回を捨てて無い（その答えと訳は出さない）。
    fn arrived(&mut self) -> Option<Round> {
        self.loading = false;
        let round = self.round.take()?;
        (round.key == self.key()).then_some(round)
    }

    /// データソースの名で、データソースの一覧（結びの表を照らす。[`Joined::known`]・[`heptascope_core::frame::JoinTable::names`]）を引く: 一覧に
    /// 在るデータソース（一覧がまだ無ければ、今のデータソースだけ）は、その表の一覧（`/api/sources` の `tables` か、届いた frame の手がかりの
    /// `tables`。どちらにも書かれていなければ、表の一覧を知らないデータソース）。
    fn tables_of<'s>(&'s self) -> impl Fn(&str) -> Option<Option<&'s [String]>> + 's {
        move |name| {
            let known = self
                .sources
                .as_deref()
                .map_or(self.source.as_deref() == Some(name), |list| {
                    list.iter().any(|n| n == name)
                });
            known.then(|| {
                self.tables
                    .iter()
                    .find(|(source, _)| source == name)
                    .map(|(_, tables)| tables.as_slice())
            })
        }
    }

    /// frame の手がかりの結びを集める（自分の表を含み、知っている表だけを指す結び。[`join::gather`]）。
    fn gather<'a>(&self, frames: impl IntoIterator<Item = &'a Frame>) -> Vec<Joined> {
        join::gather(frames, self.tables_of())
    }

    /// 今の読みの通しの番号（[`App::poll`] が問いを返した直後に読めば、その問いの番号）。入口は、問いの答えをこの番号と一緒に
    /// [`App::answered`] に渡す。
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// 今の読みを捨てる: 番号を進め（出している問いの答えは、届いても捨てる）、読みの回を外す。出している問いの答えが届くまでは
    /// 「読んでいる間」のまま（データソースに聞くのは 1 つずつ）。
    fn abandon(&mut self) {
        self.serial += 1;
        self.round = None;
    }

    /// 番号 `serial` の問いの答え（読めた frame と、header `Heptascope-Cut` の訳）か、読めなかった訳を渡す（ブラウザの入口）。
    /// 出している問いの答えでなければ、何もしない。出している問いの答えでも、その後に読みを捨てていれば（番号が今の物でない。続きの
    /// 問いの答えも）、読んでいる間を終えるだけで、捨てる。
    pub fn answered(&mut self, serial: u64, answer: Result<(Frame, Option<Cut>), Failure>) {
        if self.asked_serial != Some(serial) {
            return;
        }
        if serial != self.serial {
            self.asked_serial = None;
            self.loading = false;
            return;
        }
        self.asked_serial = None;
        match answer {
            Ok((frame, header)) => self.take(frame, header),
            Err(why) => self.refuse(why),
        }
    }

    /// 出している問いの答えに、読めた frame を渡す（header `Heptascope-Cut` の無い答え。[`App::answered`] の短い形）。
    pub fn loaded(&mut self, frame: &Frame) {
        self.answered(self.answering(), Ok((frame.clone(), None)));
    }

    /// 出している問いの番号（無ければ今の番号。短い形の答えを、出している問いの答えとして渡す）。
    fn answering(&self) -> u64 {
        self.asked_serial.unwrap_or(self.serial)
    }

    /// 出している問いの答えに、header `Heptascope-Cut`（訳 `cut`）の付いた frame を渡す（[`App::answered`] の短い形）。
    pub fn loaded_cut(&mut self, frame: &Frame, cut: Cut) {
        self.answered(self.answering(), Ok((frame.clone(), Some(cut))));
    }

    /// 出している問いの答えに、読めなかった訳を渡す（[`App::answered`] の短い形）。
    pub fn failed(&mut self, why: Failure) {
        self.answered(self.answering(), Err(why));
    }

    /// 読めた frame を受ける（欄の選びは frame の隠していない列）。読んでいる間に期間・データソース・点の種類を選び替えていたら、前の
    /// 問いの答えなので、出さない。続きを読んでいる表なら、継いだ frame に足す（[`continued`]）。読む量が「止めない」で、
    /// heptascope の server が上限で止めた（`header`）答えに続きの印が在れば、同じ問いに印を付けて続きを聞く。表を読み終えたら（か
    /// 止めたら）、回の用ごとに: データソースのままなら出し、結びを探しているなら手がかりを見て、結びの表を読んでいるなら、みな
    /// 読めたら結んで出す（[`App::settle`]）。
    fn take(&mut self, frame: Frame, header: Option<Cut>) {
        self.titled(&frame.source.name, &frame.source.title);
        self.tabled(&frame);
        let Some(mut round) = self.arrived() else {
            return;
        };
        // 続きを読んでいる表なら、その後ろに継ぐ（答えの frame は継いだ物の中へ移る）。初めの答えなら、それが持つ frame になる。
        let (held, trail) = match round.follow.take() {
            Some(Follow {
                base,
                mut held,
                used,
                turns,
            }) => match continued(&used, &mut held, frame, header) {
                Ok(()) => (held, Some((base, used, turns))),
                Err(partial) => return self.settle(round, held, Some(partial)),
            },
            None => (frame, None),
        };
        // 続きを聞く: 「止めない」で、heptascope の server が上限で止めた印（header）と続きの印が在る時だけ。データソースが切った
        // 途中まで（header が無い）・読み足しの回・結びを探す回・「ここで止める」の後は、続けない。
        let next = held.next.clone().filter(|_| {
            self.read_limit == ReadLimit::All
                && header.is_some()
                && round.extend.is_none()
                && !round.stopped
                && !matches!(round.errand, Errand::Seek(_))
        });
        let Some(next) = next else {
            let partial = Partial::of(&held, header);
            return self.settle(round, held, partial);
        };
        let (base, mut used, turns) = trail.unwrap_or_else(|| (round.asked.clone(), Vec::new(), 0));
        used.push(next.clone());
        round.follows += 1;
        round.queue.push_front(Request {
            next: Some(next),
            ..base.clone()
        });
        // データソースのままなら、読めた行を出しておく（結んだ点は、表をみな読み終えてから結ぶ）。出す frame は続きの持つ物だけで、
        // 出した答え（`loaded`）には写さない（続けている間、同じ行を 2 つ持たないため）。
        if matches!(round.errand, Errand::Source) {
            let ending = Ending {
                cut: cut_of(&held),
                partial: Partial::of(&held, header),
                follows: round.follows,
            };
            self.joins = self.gather([&held]);
            let view = View::from_frame(&held);
            self.present(&held, view, held.rows(), ending, None, true);
        }
        round.follow = Some(Follow {
            base,
            held,
            used,
            turns: turns + 1,
        });
        self.round = Some(round);
    }

    /// 回の表を 1 つ読み終えた（か、続きを止めた）: `frame` はその表の（続きを継いだ）frame、`partial` は途中までの訳。回の用ごとに、
    /// データソースのままなら出し、結びを探しているなら手がかりを見て、結びの表を読んでいるなら、みな読めたら結んで出す（残りの表が
    /// 在れば、回を戻して次の表を読む）。
    fn settle(&mut self, round: Round, frame: Frame, partial: Option<Partial>) {
        let Round {
            key,
            asked,
            queue,
            errand,
            extend,
            follow: _,
            follows,
            stopped,
        } = round;
        // 続きを読んだ表を読み終えた（か止めた）: 自動の読み直しの間は、ここから数える（続きの読みが間より長くても、読み終えた途端に
        // 次の全部の読みを始めない）。時刻は最後に渡された今（[`App::poll`]。答えは枚の間に届く）。
        if follows > 0
            && let Some(at) = self.polled_at
        {
            self.asked_at = Some(at);
        }
        match errand {
            Errand::Source => {
                let frame = match &extend {
                    Some(extend) => match self.spliced(extend, [&frame]) {
                        Some(mut frames) => frames.remove(0),
                        None => return,
                    },
                    None => frame,
                };
                self.joins = self.gather([&frame]);
                self.extending = extend.is_some();
                let ending = Ending {
                    cut: cut_of(&frame),
                    partial,
                    follows,
                };
                self.show(frame, ending);
            }
            Errand::Seek(missed) => {
                let id = self.points.clone().unwrap_or_default();
                if let Some(spec) = self.gather([&frame]).into_iter().find(|j| j.id == id) {
                    // 見つけた: 結びを述べたデータソースを今のデータソースにし（データソースのままに戻すと、そのデータソース）、すぐに結びの表を読む。
                    self.source = Some(frame.source.name.clone());
                    self.spec = Some(spec);
                    self.wanted = true;
                } else if queue.is_empty() {
                    self.unseek(id, missed);
                } else {
                    let errand = Errand::Seek(missed);
                    self.round = Some(Round {
                        key,
                        asked,
                        queue,
                        errand,
                        extend,
                        follow: None,
                        follows,
                        stopped,
                    });
                }
            }
            Errand::Join(spec, mut frames) => {
                frames.push((frame, partial));
                if queue.is_empty() {
                    // 結んだ点の途中までの訳は、表 1 つの物: heptascope が止めた表（上限・止めた・巡った・読めなかった）を、データソースが
                    // 切った表より先に取る（「止めない」へ替えた時に読み直すか・帯の字を、続きを読める表で決めるため）。
                    let pick = frames
                        .iter()
                        .position(|(_, p)| p.is_some_and(|p| p != Partial::Source))
                        .or_else(|| frames.iter().position(|(_, p)| p.is_some()));
                    let ending = Ending {
                        cut: pick.and_then(|i| cut_of(&frames[i].0)),
                        partial: pick.and_then(|i| frames[i].1),
                        follows,
                    };
                    let frames: Vec<Frame> = frames.into_iter().map(|(f, _)| f).collect();
                    let frames = match &extend {
                        Some(extend) => match self.spliced(extend, &frames) {
                            Some(frames) => frames,
                            None => return,
                        },
                        None => frames,
                    };
                    self.extending = extend.is_some();
                    self.join(spec, frames, ending);
                    self.extending = false;
                } else {
                    let errand = Errand::Join(spec, frames);
                    self.round = Some(Round {
                        key,
                        asked,
                        queue,
                        errand,
                        extend,
                        follow: None,
                        follows,
                        stopped,
                    });
                }
            }
        }
    }

    /// 続きを読んでいる間の「ここで止める」: 番号を進めて（出している続きの問いの答えは、届いても捨てる）、継いだ所までを途中までとして
    /// 出す。結びの表なら、その表を止めた所までにして、残りの表は続きを読まずに読む。続きを読んでいなければ、何もしない。
    pub fn stop_following(&mut self) {
        let Some(mut round) = self.round.take() else {
            return;
        };
        let Some(follow) = round.follow.take() else {
            self.round = Some(round);
            return;
        };
        self.serial += 1;
        round.stopped = true;
        // まだ出していない続きの問い（頭に置いてある）は、出さない。
        if round.queue.front().is_some_and(|r| r.next.is_some()) {
            round.queue.pop_front();
        }
        self.settle(round, follow.held, Some(Partial::Stopped));
    }

    /// 続きを読んでいる間なら、その表の出した続きの問いの数と、継いだ行の数（帯の「N 回目・M 行」）。
    fn following(&self) -> Option<(usize, usize)> {
        let follow = self.round.as_ref()?.follow.as_ref()?;
        Some((follow.turns, follow.held.rows()))
    }

    /// 入口の `#points=` の結びが、データソースの既定の表の手がかりに見つからなかった。読めなかったデータソース（`missed`）が在れば、無いとは
    /// 言えないので、結びを残して「探しきれなかった」訳を出す（次の読み直しで、初めから探し直す）。みな読めて無ければ、
    /// データソースのまま（既定のデータソース）で読み、帯に出す。
    fn unseek(&mut self, id: String, missed: Vec<String>) {
        if !missed.is_empty() {
            self.unjoined = Some(Unjoined::Unsearched(missed));
            return;
        }
        self.unjoined = None;
        self.points = None;
        self.spec = None;
        self.missing = Some(id);
        self.wanted = true;
        // データソースのままにする: データソースは、入口の URL の後ろの段で決める（決まらなければ選ぶ画面）。
        if self.source.is_none()
            && let Some(names) = self.sources.clone()
        {
            let (picked, dropped) = self.fallen(&names);
            self.source = picked;
            self.fallback = dropped;
        }
    }

    /// 読み足した frame（`diffs`。持つ frame と同じ順）を、持つ frame に継ぐ（[`splice::splice`]）。1 つでも継げなければ、持つ答えを
    /// そのまま出し（「読めた」の時刻も前のまま）、次の自動の読み直しを期間の全部の読みにして、無い。
    fn spliced<'a>(
        &mut self,
        extend: &Extend,
        diffs: impl IntoIterator<Item = &'a Frame>,
    ) -> Option<Vec<Frame>> {
        let diffs: Vec<&Frame> = diffs.into_iter().collect();
        if diffs.len() != extend.held.len() {
            self.full_next = true;
            return None;
        }
        let mut frames = Vec::with_capacity(diffs.len());
        for (held, diff) in extend.held.iter().zip(diffs) {
            match splice::splice(held, diff, &extend.from) {
                Ok(frame) => frames.push(frame),
                Err(why) => {
                    // 訳は console に 1 行（log は wasm の入口だけが持つ）。
                    #[cfg(target_arch = "wasm32")]
                    log::warn!(
                        "読み足した行を継げない（{why}）。次は期間の全部を読む: {}",
                        diff.source.name
                    );
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = why;
                    self.full_next = true;
                    return None;
                }
            }
        }
        Some(frames)
    }

    /// 自動の読み直しで、期間の全部でなく直近だけを読み足すなら、持つ frame（読み足しの問いの順）を返す。読み足すのは: 前の読み足しを
    /// 継げなかったのでなく・最後に出せた期間の全部の読みを読み始めてから [`FULL_EVERY_MS`] たっておらず・今の期間・データソース・点の種類の答えを
    /// 持ち・その frame がみな継げる（手がかり `appendOnly`・途中までの答えでない・`time` の役の列が在り `null` が無い。
    /// [`splice::ready`]）時。
    fn extendable(&self, now_ms: i64) -> Option<Vec<Frame>> {
        if self.full_next
            || self
                .full_at
                .is_none_or(|at| now_ms.saturating_sub(at) >= FULL_EVERY_MS)
        {
            return None;
        }
        let loaded = self.loaded.as_ref().filter(|l| l.key == self.key())?;
        let frames = loaded.frames();
        let count = match &self.spec {
            Some(spec) if self.points.is_some() => {
                loaded.joint.as_ref()?;
                spec.tables.len()
            }
            _ if self.points.is_some() => return None,
            _ => 1,
        };
        (frames.len() == count && frames.iter().all(|f| splice::ready(f).is_ok()))
            .then(|| frames.to_vec())
    }

    /// 結びの表をみな読めた: 読んだ表の手がかりの結びを集め直し（点の種類の段）、今の結びが在れば結んで出す。結べなければ、
    /// 描かずに訳を出す（前に結んで出した点は出したまま）。
    fn join(&mut self, asked: Joined, frames: Vec<Frame>, ending: Ending) {
        self.joins = self.gather(&frames);
        let Some(spec) = self.joins.iter().find(|j| j.id == asked.id).cloned() else {
            self.unjoined = Some(Unjoined::Gone);
            return;
        };
        self.spec = Some(spec.clone());
        if spec.tables != asked.tables {
            // データソースが結びの表を替えた: 読んだ表は前の結びの物なので結ばず、新しい結びの表をすぐに読み直す。
            self.wanted = true;
            return;
        }
        let refs: Vec<&Frame> = frames.iter().collect();
        let joined = join::join(&spec, &refs, self.tables_of());
        match joined {
            Ok(mut join) => {
                self.unjoined = None;
                label_columns(&mut join, &frames);
                let frame = join.frame.clone();
                let view = View::from_join(&join);
                let rows = frames.iter().map(Frame::rows).sum();
                self.present(
                    &frame,
                    view,
                    rows,
                    ending,
                    Some(Joint {
                        joined: spec,
                        join,
                        frames,
                    }),
                    false,
                );
            }
            Err(why) => self.unjoined = Some(Unjoined::Join(why)),
        }
    }

    /// 読めた frame を出す（データソースのまま）。`ending` は途中までの訳と、その読みの続きの問いの数。
    fn show(&mut self, frame: Frame, ending: Ending) {
        self.present(
            &frame,
            View::from_frame(&frame),
            frame.rows(),
            ending,
            None,
            false,
        );
        if let Some(loaded) = &mut self.loaded {
            loaded.frame = Some(frame);
        }
    }

    /// 写し `view`（`frame` の写し。結んだ点なら、結んだ表 `frame` の写し）を出す。`rows` はまとめる前の行の数、`ending` は
    /// 途中までの訳と、その読みの続きの問いの数。`interim` は、続きを読む間に出す途中の答え（読めた行を出しておくだけ）。
    ///
    /// 初めの答え（開いて初めの答えと、データソースか点の種類を替えて初めの答え）では、入口の URL の欄の引数を、その frame の列で
    /// 読み直す（[`App::assign`]）。
    /// frame の手がかり: 初めの割り当て（`defaults`）は、初めの答えにだけ、入口の URL が決めていない置き場に当てる（後の
    /// 答えでは、人の選びを保つ）。出してよい画面（`views`）は答えごとに当て、今の画面が許されなければ、許された初めの画面に
    /// する。主の量（`primary`）は写し（[`View::primary`]）が持つ。結んだ表の手がかりは主の量だけ。
    fn present(
        &mut self,
        frame: &Frame,
        view: View,
        rows: usize,
        ending: Ending,
        joint: Option<Joint>,
        interim: bool,
    ) {
        let span = Span::parse(&frame.from, &frame.to);
        let hints = &frame.hints;
        // 初めの答え: まだ答えを出していない（開いて初めてか、データソースか点の種類を替えた後。替えると前の答えを捨てる）。
        let first = self.loaded.is_none();
        // 期間の全部の読みを出した: 6 時間ごとの全部の読みは、この読みの始めから数える。
        let extended = std::mem::take(&mut self.extending);
        if !extended && let Some(at) = self.full_asked.take() {
            self.full_at = Some(at);
        }
        self.failure = None;
        self.dots = None;
        // 前の答えで描いた散布図の点の数と、上限を越えた訳は、もう当たらない（次に散布図を描けば書き直す。行の無い答えでは描かない）。
        self.scatter_plotted = Plotted::default();
        // 図の範囲は、答えごとに初めに戻す（前の答えの範囲のままだと、新しい点が枠の外に出る）。
        self.generation += 1;
        self.bounds = None;
        let assigned = first && self.assign(&view, hints);
        // 割り当ての欄が答えの frame に無ければ、列の役で選ぶ。
        self.slots.fit(&view);
        if self.room.slots.fit(&view) || assigned {
            self.room.reassigned();
        }
        // 形の欄が答えの frame に無ければ、形を外す（目は保つ。段は、下の `answered` が分け直す）。
        self.room.slots.fit_shape(&view);
        // 入口の URL の表の並べ・選んだ点・空間の目は、開いて初めの答えで 1 度だけ当てる（割り当てが決まり、目が初めに
        // 戻った後。選んだ点は、下の引き直しの道で探し、無ければ選ばない。並べは、表が並べる時に列が無ければ初めの並べ）。
        // 続きを読む間の途中の答えでは当てず、続きを読み終えた（か止めた）答えで当てる（選んだ点が後の続きの行に在っても選ぶ）。
        if !self.opened && !interim {
            let waiting = std::mem::take(&mut self.waiting);
            if let Some(eye) = waiting.eye {
                self.room.eye = eye_of(eye);
            }
            if let Some(key) = waiting.pick {
                self.room.chosen = Some((Chosen::waiting(key), 0));
            }
            // 並べは、答えの選びに在る列の時だけ（表が並べる時の見方と同じ。無い列なら初めの並べのまま、URL も書かない）。
            if let Some((column, descending)) = waiting.sort.filter(|(column, _)| {
                view.choices()
                    .iter()
                    .any(|c| view.fields()[*c].name == *column)
            }) {
                self.sheet.sort = Some(table::Sort { column, descending });
            }
        }
        let screens = Screen::allowed(hints.views.as_deref());
        self.layout.allow(&screens);
        if !screens.contains(&self.screen) {
            self.screen = screens[0];
            self.layout.activate(Pane::of(self.screen));
        }
        // 空間の目は保ち、選んだ点は鍵で引き直す。
        self.room.answered(&view);
        // 時の窓は、時刻のまま新しい期間に収める（初めの答えなら、入口の URL の窓と再生を効かせる）。
        self.strip.answered(span);
        self.loaded = Some(Loaded {
            bars: span.map(|s| view.bars(s)).unwrap_or_default(),
            view,
            rows,
            ending,
            as_of: frame.as_of.clone(),
            span,
            screens,
            joint,
            frame: None,
            key: self.key(),
            extended,
        });
        // 新しい答え: 点が替わったので、決まりが同じでも引き直す。
        self.matcher = None;
        self.refilter();
        // 開いて初めの答え: ここまでの替わり（無い欄を外す・窓を期間に収める）は画面が自らした物なので、この字を元にし、
        // それより後の替わりだけを URL に書く。答えの前に見る人が替えていれば、元を持たない（すぐ書く）。続きを読む間の途中の答えは、
        // まだ開いて初めの答えとしない（上の 1 度きりの当てを、読み終えた答えに残す）。
        if !self.opened && !interim {
            self.opened = true;
            self.url_base = (!self.early).then(|| self.url()).flatten();
        }
    }

    /// 開いて初めの答えを出す前に、見る人が条件を替えた（[`App::url_base`] を持たない）。
    fn mark(&mut self) {
        if !self.opened {
            self.early = true;
        }
    }

    /// 今の条件の URL の `#` から後ろの字（[`Start::hash`]。書く物が無ければ空の字）。開いて初めの答えを出すまでは無い
    /// （欄がまだ決まっていない）。ブラウザの入口が毎枚呼び、替わったら履歴を増やさずに書き替える（[`crate::Rewrite`]）。
    pub fn url(&self) -> Option<String> {
        self.opened.then(|| {
            self.conditions()
                .hash(self.lang_named.then(|| self.lang.id()))
        })
    }

    /// 開いて初めの答えを出した直後の [`App::url`]（URL に出ている字とみなす。開いただけでは書かない）。答えの前に見る人が
    /// 条件を替えていれば無い。
    pub fn url_base(&self) -> Option<&str> {
        self.url_base.as_deref()
    }

    /// 今の条件（URL に書く物。[`Start::hash`]）。
    fn conditions(&self) -> Start {
        Start {
            period: self.period,
            screen: self.screen,
            slots: self.slots.clone(),
            space: self.room.slots.clone(),
            window: self.strip.window,
            play: false,
            filter: self.filter.clone(),
            pinned: self.pinned,
            // データソースが 1 つだけの一覧なら、選ぶ物が無いので書かない（一覧を知らない間は、入口の名を残すために書く）。
            source: self
                .source
                .clone()
                .filter(|_| self.sources.as_ref().is_none_or(|names| names.len() >= 2)),
            points: self.points.clone(),
            sheet: self.layout.sheet_open(),
            sort: self.sorted().filter(|_| !self.sorted_first()),
            pick: self.room.chosen.as_ref().map(|(c, _)| c.key().clone()),
            eye: Some(eye_marks(&self.room.eye)).filter(|e| *e != eye_marks(&Eye::default())),
            style: self.room.style,
            fps: self.room.meter.is_some(),
        }
    }

    /// 表の今の並べ（列の id と、大きい順か）。
    fn sorted(&self) -> Option<(String, bool)> {
        self.sheet
            .sort
            .as_ref()
            .map(|s| (s.column.clone(), s.descending))
    }

    /// 表の今の並べが、初めの並べ（主の量の大きい順。主の量が無ければ並べない）か。
    fn sorted_first(&self) -> bool {
        let first = self.loaded.as_ref().and_then(|l| {
            let view = &l.view;
            view.primary()
                .filter(|c| view.choices().contains(c))
                .map(|c| (view.fields()[c].name.clone(), true))
        });
        self.sorted() == first
    }

    /// 初めの答えの割り当てを決める: 入口の URL の欄の引数（割り当て・刻み方・そろえ）を、その frame の列 `view` と手がかり
    /// `hints` で読み直す（入口では、列の無い写しで読んだ。[`Start::parse`]）。決めた置き場（[`Pinned`]）も、その frame の選びに在る
    /// id だけにする。答えの前は選べる列が無く、人の選びは無い。空間の割り当てを替えたら真。
    fn assign(&mut self, view: &View, hints: &Hints) -> bool {
        let start = Start::parse(&self.hash, view, hints);
        self.slots = start.slots;
        self.pinned = start.pinned;
        let moved = self.room.slots != start.space;
        self.room.slots = start.space;
        moved
    }

    /// 今の答えの写し。まだ読めていなければ、列の無い写し（[`blank`]）。
    fn view(&self) -> &View {
        self.loaded.as_ref().map_or(blank(), |l| &l.view)
    }

    /// 絞りの字か答えが替わった: 点ごとに合うかを引き直す（名は欄ごとに 1 度だけ引く）。字が替わっても、絞りの決まりが
    /// 前と同じ（前後の空白だけ・合う名が同じ）なら、何もしない。空間は、見せる点を替えて送り直す（位置と色は作り直さない）。
    fn refilter(&mut self) {
        let Some(loaded) = &self.loaded else {
            return;
        };
        let matcher = loaded.view.matcher(&self.filter);
        if self.matcher.as_ref() == Some(&matcher) {
            return;
        }
        self.matched = (0..loaded.view.len())
            .map(|i| matcher.hit(&loaded.view, i))
            .collect();
        self.matcher = Some(matcher);
        self.filtered += 1;
        self.room.refiltered(&self.matched);
    }

    /// 読めなかった訳を受ける。前に読めた行は、出したままにする。読んでいる間に期間・データソース・点の種類を選び替えていたら、
    /// 前の問いの訳なので、出さない。続きの問いを読めなければ、継いだ所までを途中まで（読めなかった）として出す（全部とは出さない）。
    /// 結びを探している間に読めないデータソースは飛ばし、結びの表を読めなければ、結びを描かずに訳を出す。
    fn refuse(&mut self, why: Failure) {
        let Some(mut round) = self.arrived() else {
            return;
        };
        if let Some(follow) = round.follow.take() {
            // 訳は console に 1 行（log は wasm の入口だけが持つ）。
            #[cfg(target_arch = "wasm32")]
            log::warn!("続きを読めない（{why:?}）。読めた所までを出す");
            return self.settle(round, follow.held, Some(Partial::Failed));
        }
        match round.errand {
            Errand::Source => self.failure = Some(why),
            // 読めないデータソースは飛ばし、名を控える（終わりまで見つからなければ、「探しきれなかった」の訳に出す）。
            Errand::Seek(mut missed) => {
                missed.push(round.asked.source.clone().unwrap_or_default());
                if round.queue.is_empty() {
                    let id = self.points.clone().unwrap_or_default();
                    self.unseek(id, missed);
                } else {
                    self.round = Some(Round {
                        errand: Errand::Seek(missed),
                        ..round
                    });
                }
            }
            // 読めた表の数が、読めなかった表の番号。
            Errand::Join(_, ref frames) => {
                self.unjoined = Some(Unjoined::Read(frames.len(), why));
            }
        }
    }

    /// データソースの一覧（`/api/sources` を今読み始めるべきなら真: 開いて初めの 1 度と、一覧が読めないまま読み直した時（「読み直す」・
    /// 「もう 1 度」・期間の選び替え・自動の読み直し）。真を返した時から、[`App::sources_loaded`] か
    /// [`App::sources_failed`] を渡されるまでが読んでいる間で、その間と、一覧を読めた後は偽。
    pub fn sources_request(&mut self) -> bool {
        if self.sources.is_some()
            || self.sources_loading
            || (self.sources_asked && !self.sources_wanted)
        {
            return false;
        }
        self.sources_asked = true;
        self.sources_wanted = false;
        self.sources_loading = true;
        true
    }

    /// データソースの一覧（`/api/sources` のデータソースの並び。書かれた順。データソースごとの表の一覧も）を渡す。server の既定のデータソースは
    /// 無い（既定の名も渡すなら [`App::listing_loaded`]）。2 つ以上なら、左の盤にデータソースの切り替えを出す。
    ///
    /// 一覧が届いたら、データソースを決める: 入口の URL の名（`#source=`）→ このブラウザに覚えた名 → server の既定 → データソースが 1 つならそれ
    /// （どれも一覧に在る名だけ。一覧に無い入口の名は、帯に出して次の段へ落ちる）。どれでも決まらなければ、選ぶ画面を出して、選ぶまで読まない。
    /// 一覧が読めない間に一覧で確かめずに読んでいた入口の名が一覧に無ければ、決め直して読み直す（[`App::reselect`]）。表の一覧は、結びの表を照らすのに
    /// 使い、出している frame の手がかりから結びを集め直す（一覧の前は今のデータソースだけを知っていたので、ほかのデータソースを含む結びを捨てていた）。
    pub fn sources_loaded<L: Into<Listed>>(&mut self, list: Vec<L>) {
        let list: Vec<Listed> = list.into_iter().map(Into::into).collect();
        self.list(list, None);
    }

    /// データソースの並びと既定のデータソースの名を当てる（[`App::sources_loaded`]・[`App::listing_loaded`]）。
    fn list(&mut self, list: Vec<Listed>, default: Option<String>) {
        for listed in &list {
            if let Some(title) = &listed.title {
                self.titled(&listed.name, title);
            }
        }
        // 一覧に表の無いデータソース（server がまだ表の一覧を述べる frame を読んでいない）は、届いた frame から覚えた物を残す。
        let mut told = std::mem::take(&mut self.tables);
        self.tables = list
            .iter()
            .filter_map(|l| {
                let tables = l.tables.clone().or_else(|| {
                    let at = told.iter().position(|(name, _)| name == &l.name)?;
                    Some(told.swap_remove(at).1)
                })?;
                Some((l.name.clone(), tables))
            })
            .collect();
        let names: Vec<String> = list.into_iter().map(|l| l.name).collect();
        // server の既定の名は、並びに在る時だけ（`/api/sources` の読み方と同じ）。
        let default = default.filter(|d| names.contains(d));
        self.sources_loading = false;
        self.listed(names, default);
        // 一覧が届く前に集めた結びは、既定のデータソースだけを知っていて集めた物。今出している frame の手がかりから集め直す。
        // 続きを読んでいる間は、出している行は続きの持つ frame に在る（出した答えには写していない）。
        let following = self
            .round
            .as_ref()
            .filter(|round| matches!(round.errand, Errand::Source))
            .and_then(|round| round.follow.as_ref());
        // 出している行の frame がどこにも無い（続きの途中の答えを出したまま、読みを捨てた）時は、集め直さず今の結びを残す
        // （空の並びで集めると、点の種類の選びが次の答えまで消える）。
        if let Some(follow) = following {
            self.joins = self.gather([&follow.held]);
        } else if let Some(loaded) = self.loaded.as_ref().filter(|l| !l.frames().is_empty()) {
            self.joins = self.gather(loaded.frames());
        }
    }

    /// データソースの一覧（`/api/sources` の答え）を渡す: 前の名の読み替えを覚えてから、データソースの並びと既定のデータソースの名を当てる
    /// （[`App::sources_loaded`] と同じ）。入口の URL のデータソースが前の名なら、今の名で開き、URL も今の名に書き替わる（帯は出さない）。
    pub fn listing_loaded(&mut self, listing: Listing) {
        self.aliases = listing.aliases;
        self.list(listing.sources, listing.default);
    }

    /// このブラウザに覚えた名（見る人が前に選んだデータソース）を渡す（入口が起きた時に渡す）。データソースの名の形でなければ、覚えていないのと
    /// 同じ。覚えた名を書き戻す印は立てない。
    pub fn with_source_memory(mut self, name: Option<String>) -> Self {
        self.remembered = name.filter(|name| heptascope_core::frame::slug(name));
        self
    }

    /// このブラウザに覚える名を取り出す（取り出した後は無い）。ブラウザの入口が毎枚呼び、このブラウザに覚える。見る人がデータソースを選んだ時
    /// （選ぶ画面か、左の盤の切り替え）と、覚えた名が前の名だった時（今の名に書き直す）だけ在る。入口の URL の名・server の既定・
    /// データソースが 1 つで決まった時は無い。
    pub fn take_source(&mut self) -> Option<String> {
        self.source_memo.take()
    }

    /// 届いた frame が手がかりで述べた表の一覧（`hints.tables`）を、そのデータソースの表の一覧として覚える（述べていなければ、何もしない）。
    fn tabled(&mut self, frame: &Frame) {
        if frame.hints.tables.is_empty() {
            return;
        }
        let tables: Vec<String> = frame.hints.tables.iter().map(|t| t.name.clone()).collect();
        let name = &frame.source.name;
        match self.tables.iter_mut().find(|(n, _)| n == name) {
            Some((_, known)) => *known = tables,
            None => self.tables.push((name.clone(), tables)),
        }
    }

    /// データソース `name` の題を覚える（字の無い題は覚えない）。
    fn titled(&mut self, name: &str, title: &Text) {
        if title.is_empty() {
            return;
        }
        match self.titles.iter_mut().find(|(n, _)| n == name) {
            Some((_, known)) => known.clone_from(title),
            None => self.titles.push((name.to_owned(), title.clone())),
        }
    }

    /// データソースの名 `name` の今の名（前の名の読み替えに在れば今の名。無ければそのまま）。
    fn renamed(&self, name: String) -> String {
        self.aliases
            .iter()
            .find(|(old, _)| *old == name)
            .map_or(name, |(_, now)| now.clone())
    }

    /// データソースの一覧の名と server の既定のデータソースの名を当て、データソースを決める（[`App::list`]。決め方は
    /// [`App::sources_loaded`]）。
    fn listed(&mut self, names: Vec<String>, default: Option<String>) {
        self.default = default;
        // 覚えた名が前の名なら、今の名にし、このブラウザにも今の名を書き直す。
        if let Some(name) = self.remembered.clone() {
            let now = self.renamed(name.clone());
            if now != name {
                self.remembered = Some(now.clone());
                self.source_memo = Some(now);
            }
        }
        // 点の種類（結び）で開いた: データソースは、結びを探してから決める（[`App::poll`]・[`App::unseek`]）。
        if self.points.is_some() && self.spec.is_none() && self.source.is_none() {
            self.sources = Some(names);
            return;
        }
        // 入口の名: 一覧が読めない間に一覧で確かめずに読んでいた名か、入口の URL の名。
        let reading = matches!(self.fallback, Some(Fallback::Unlisted(..)));
        let entry = match self.fallback.take() {
            Some(Fallback::Unlisted(origin, name)) => Some((origin, name)),
            _ => self.source.clone().map(|name| (Origin::Url, name)),
        };
        // 入口の名が前の名なら、今の名にする。URL に出ている字は前の名なので、開いて初めの答えの URL を元にせず、すぐ今の名で
        // 書き直す（[`App::mark`]）。
        let entry = entry.map(|(origin, name)| {
            let now = self.renamed(name.clone());
            if now != name && origin == Origin::Url {
                self.mark();
            }
            (origin, now)
        });
        let (picked, fallback) = match entry {
            Some((_, name)) if names.contains(&name) => (Some(name), None),
            entry => {
                let (picked, dropped) = self.fallen(&names);
                // 覚えた名か server の既定で決めた: URL に出ていない名なので、開いて初めの答えの URL を元にせず、すぐ書く
                // （読み込み直し・人に渡す URL が同じデータソースで開くように）。データソースが 1 つなら書かない（[`App::conditions`]）。
                if picked.is_some() && names.len() >= 2 {
                    self.mark();
                }
                let entry = entry.map(|(origin, name)| Fallback::Dropped(origin, name));
                (picked, entry.or(dropped))
            }
        };
        self.sources = Some(names);
        if reading {
            // もう読んでいる: 決めたデータソースが違えば、替えて読み直す（決まらなければ、前の答えを捨てて選ぶ画面）。
            self.reselect(picked);
        } else {
            self.source = picked;
        }
        self.fallback = fallback;
    }

    /// 開いた時の決め方の、入口の URL の後ろの段: このブラウザに覚えた名 → server の既定 → データソースが 1 つならそれ（どれも
    /// 一覧 `names` に在る名だけ）。決めたデータソース（どれでも決まらなければ無い）と、覚えた名が一覧に無ければ帯に出す訳。
    fn fallen(&self, names: &[String]) -> (Option<String>, Option<Fallback>) {
        let mut dropped = None;
        if let Some(name) = &self.remembered {
            if names.contains(name) {
                return (Some(name.clone()), None);
            }
            dropped = Some(Fallback::Dropped(Origin::Memory, name.clone()));
        }
        let picked = self
            .default
            .clone()
            .filter(|name| names.contains(name))
            .or_else(|| match names {
                [only] => Some(only.clone()),
                _ => None,
            });
        (picked, dropped)
    }

    /// データソースの一覧を読めなかった: 一覧は無いまま（切り替えは出さない）。入口の名（入口の URL の名か、このブラウザに覚えた名）が
    /// 在れば、一覧で確かめずに、その名で読み、帯に出す。無ければ、データソースを決められないので、選ぶ画面の代わりに「一覧を読めない」と
    /// 「もう 1 度」を出す。一覧は、次の読み直しか「もう 1 度」の時に読み直す（[`App::sources_request`]）。
    pub fn sources_failed(&mut self) {
        self.sources_loading = false;
        if self.sources.is_some() || self.fallback.is_some() || self.points.is_some() {
            return;
        }
        let entry = match (&self.source, &self.remembered) {
            (Some(name), _) => Some((Origin::Url, name.clone())),
            (None, Some(name)) => Some((Origin::Memory, name.clone())),
            (None, None) => None,
        };
        if let Some((origin, name)) = entry {
            self.source = Some(name.clone());
            self.fallback = Some(Fallback::Unlisted(origin, name));
        }
    }

    /// 今のデータソースの名。まだ決めていなければ空。
    pub fn source(&self) -> &str {
        self.source.as_deref().unwrap_or_default()
    }

    /// 今のデータソースを、画面の字で言う名（まだ決めていなければ、一般の語）。
    fn source_name(&self) -> String {
        match self.source() {
            "" => t("source-none"),
            name => name.to_owned(),
        }
    }

    /// 入口の名を、帯と選ぶ画面で言う字（「#source の 名」か「前に選んだ 名」）。
    fn entry_said(origin: Origin, name: &str) -> String {
        match origin {
            Origin::Url => t_args("source-from-url", &[("name", name.into())]),
            Origin::Memory => t_args("source-from-memory", &[("name", name.into())]),
        }
    }

    /// 入口の名をそのまま読めていない訳の字（帯と選ぶ画面）。無ければ無い。
    fn fallback_said(&self) -> Option<String> {
        Some(match self.fallback.as_ref()? {
            Fallback::Unlisted(origin, name) => t_args(
                "notice-source-unlisted",
                &[("source", Self::entry_said(*origin, name).into())],
            ),
            Fallback::Dropped(origin, name) => match &self.source {
                Some(now) => t_args(
                    "notice-source-dropped",
                    &[
                        ("source", Self::entry_said(*origin, name).into()),
                        ("now", now.as_str().into()),
                    ],
                ),
                None => t_args(
                    "notice-source-dropped-choose",
                    &[("source", Self::entry_said(*origin, name).into())],
                ),
            },
        })
    }

    /// 見る人がデータソースを選んだ（選ぶ画面か、左の盤の切り替え）: そのデータソースで読み直し、このブラウザに覚える。
    fn pick_source(&mut self, name: String) {
        self.mark();
        self.remembered = Some(name.clone());
        self.source_memo = Some(name.clone());
        self.reselect(Some(name));
    }

    /// データソースの名ごとの、button に出す字（題を知っていれば題。ほかのデータソースと題が重なれば、題に名を添える。題を知るまでは無い）。
    fn source_labels(&self, names: &[String]) -> Vec<Option<String>> {
        let titles: Vec<Option<String>> = names
            .iter()
            .map(|name| {
                self.titles
                    .iter()
                    .find(|(n, _)| n == name)
                    .and_then(|(_, title)| i18n::pick(title))
            })
            .collect();
        names
            .iter()
            .zip(&titles)
            .map(|(name, title)| {
                let title = title.as_ref()?;
                Some(
                    if titles.iter().flatten().filter(|t| *t == title).count() > 1 {
                        i18n::t_args(
                            "side-source-named",
                            &[
                                ("title", title.clone().into()),
                                ("name", name.clone().into()),
                            ],
                        )
                    } else {
                        title.clone()
                    },
                )
            })
            .collect()
    }

    /// データソース `source` の表 `table` の問い（期間は `base` の物）。データソースの名は、いつも付ける。
    fn ask(&self, base: &Request, source: &str, table: Option<String>) -> Request {
        Request {
            source: Some(source.to_owned()),
            table,
            ..base.clone()
        }
    }

    /// 左の盤の切り替えに出すデータソース（2 つ以上在る時だけ。結びを選んでいる間は、結びがデータソースをまたぐので出さない）。
    fn offered(&self) -> Option<&[String]> {
        self.sources
            .as_deref()
            .filter(|names| names.len() >= 2 && self.points.is_none())
    }

    /// 左の盤の点の種類の段に出す結び（id と見せる名。頭の「データソースのまま」は含まない）。読んだ frame が結びを述べず、結びも
    /// 選んでいなければ空（段を出さない）。今の結びが集めた結びに無い（探している間・描けない時）なら、終わりに足す
    /// （データソースのままに戻せるように）。
    fn kinds(&self) -> Vec<(String, Text)> {
        let mut kinds: Vec<(String, Text)> = self
            .joins
            .iter()
            .map(|j| (j.id.clone(), j.label.clone()))
            .collect();
        if let Some(id) = &self.points
            && !kinds.iter().any(|(k, _)| k == id)
        {
            let label = self
                .spec
                .as_ref()
                .map(|j| j.label.clone())
                .unwrap_or_default();
            kinds.push((id.clone(), label));
        }
        kinds
    }

    /// 今の結びの見せる名（結びを選んでいなければ空）。
    fn join_label(&self) -> String {
        match (&self.points, &self.spec) {
            (Some(id), Some(spec)) => join_label(id, &spec.label),
            (Some(id), None) => id.clone(),
            (None, _) => String::new(),
        }
    }

    /// データソースを替える（無ければ、選ぶ画面に戻す）: 前のデータソースの答え・読めなかった訳・選んだ点・割り当て（入口の URL で決めた欄のほかは、
    /// 新しい frame の手がかりで初めから）・空間の目・表の並べ替え・点の種類の段を捨て、そのデータソースで、すぐに読み直す（[`App::restart`]）。
    fn reselect(&mut self, source: Option<String>) {
        if self.source == source {
            return;
        }
        self.source = source;
        self.fallback = None;
        self.joins.clear();
        self.restart();
    }

    /// 点の種類を替える（`points` は結びの id、`spec` はその結び。データソースのままなら、どちらも無い）: 前の答えなどを捨て、
    /// すぐに読み直す（[`App::restart`]。結びなら結びの表を、データソースのままなら今のデータソースの既定の表を）。点の種類の段は保つ。
    fn repoint(&mut self, points: Option<String>, spec: Option<Joined>) {
        if self.points == points {
            return;
        }
        self.points = points;
        self.spec = spec;
        self.restart();
    }

    /// データソースか点の種類を替えた: 前の答え・読めなかった訳と結べなかった訳・選んだ点・割り当て（入口の URL で決めた欄のほかは、
    /// 新しい frame の手がかりで初めから）・空間の目・表の並べ替えを捨て、すぐに読み直す。期間・最後に触った図・
    /// 割り（表の開け閉めも）・言語・絞りの字・解説は保つ。時の窓は外し、再生を止める（期間の選び替えと同じ）。
    fn restart(&mut self) {
        self.abandon();
        self.wanted = true;
        self.loaded = None;
        self.failure = None;
        self.unjoined = None;
        self.missing = None;
        // 割り当ては、入口の URL の欄の引数だけを残して初めから（初めの答えで、その frame の列で読み直し、手がかりを当てる）。
        let start = Start::parse(&self.hash, blank(), &Hints::default());
        self.slots = start.slots;
        self.pinned = start.pinned;
        self.room.restart(start.space);
        self.dots = None;
        self.scatter_plotted = Plotted::default();
        self.bounds = None;
        self.hovered = None;
        self.plotted = None;
        self.ring = None;
        self.matched.clear();
        self.matcher = None;
        self.sheet.sort = None;
        self.strip.clear();
        // 入口の URL の待っている値は、データソースを替えたら捨てる（替えるたびに開いた時の点や目に戻らない）。
        self.waiting = Waiting::default();
    }

    /// 今（UNIX の時刻。ミリ秒）読むべきなら、次に読む問いを返す（返した時から、答えか訳を渡されるまでが「読んでいる間」）。
    /// 読むのは: 初め・「読み直す」か期間の選び替えの後・前に読み始めてから、選んだ自動の読み直しの間（[`Refresh`]。既定は
    /// [`crate::REFRESH_MS`]）たった時。止めていれば、間では読まない。
    /// 読んでいる間は、読まない。
    ///
    /// 再生している間は、前に渡された時刻からの差だけ、時の窓を進める（画面は自分で時計を読まない）。
    pub fn poll(&mut self, now_ms: i64) -> Option<Request> {
        let elapsed = self.polled_at.map_or(0, |at| now_ms.saturating_sub(at));
        self.polled_at = Some(now_ms);
        if let Some(span) = self.span() {
            self.strip.tick(span, elapsed);
        }
        if self.loading {
            return None;
        }
        // 読みの回の続き（今の期間・データソース・点の種類の回なら、残りの問いを 1 つずつ、すぐに出す）。
        let key = self.key();
        if let Some(mut round) = self.round.take().filter(|round| round.key == key)
            && let Some(request) = round.queue.pop_front()
        {
            round.asked = request.clone();
            self.round = Some(round);
            self.asked_serial = Some(self.serial);
            self.loading = true;
            return Some(request);
        }
        // データソースの一覧が届くまで（読めなかったと分かるまで）は読まない（データソースは一覧が届いてから決める。[`App::listed`]）。
        let settled = self.sources_asked && !self.sources_loading;
        if self.sources.is_none() && !settled {
            return None;
        }
        // 入口の URL の結びは、一覧のデータソースを探すので、一覧が読めなければ探さない（「一覧を読めない」と「もう 1 度」を出す）。
        let seek = self.points.is_some() && self.spec.is_none();
        if seek && self.sources.is_none() {
            return None;
        }
        // データソースのままで、データソースを決めていなければ読まない（選ぶ画面か「一覧を読めない」）。
        if self.points.is_none() && self.source.is_none() {
            return None;
        }
        // 間は枚ごとに引き直す（選び替えた時は、前に読み始めた時から新しい間で数え直す。もう過ぎていれば、すぐ読む）。
        let due = match self.asked_at {
            None => true,
            Some(asked) => self
                .refresh
                .ms()
                .is_some_and(|ms| now_ms.saturating_sub(asked) >= ms),
        };
        if !self.wanted && !due {
            return None;
        }
        // 一覧が読めないまま読み直す（開いて初めの読みでない）なら、一覧も読み直す。
        if self.asked_at.is_some() && self.sources.is_none() && !self.sources_loading {
            self.sources_wanted = true;
        }
        // 自動の読み直しなら、継げる答えを持つ表は直近だけを読み足す（人が求めた読み直しは、いつも期間の全部）。
        let held = if self.wanted {
            None
        } else {
            self.extendable(now_ms)
        };
        self.wanted = false;
        self.asked_at = Some(now_ms);
        // 回の問いは、どれも同じ期間。
        let base = Request::back(now_ms, self.period.seconds());
        if held.is_none() {
            self.full_asked = Some(now_ms);
            self.full_next = false;
        }
        let (errand, mut queue): (Errand, VecDeque<Request>) = match &self.spec {
            Some(spec) if self.points.is_some() => (
                Errand::Join(spec.clone(), Vec::new()),
                spec.tables
                    .iter()
                    .map(|item| self.ask(&base, &item.source, item.table.clone()))
                    .collect(),
            ),
            // 一覧のデータソースを、一覧の順に探す（一覧の無い時は、上で読まずに返した）。
            _ if seek => (
                Errand::Seek(Vec::new()),
                self.sources
                    .iter()
                    .flatten()
                    .map(|name| self.ask(&base, name, None))
                    .collect(),
            ),
            _ => (
                Errand::Source,
                [Request {
                    source: self.source.clone(),
                    ..base.clone()
                }]
                .into(),
            ),
        };
        // 読み足しなら、表ごとに、持つ frame の終わりから読み足しの幅だけ遡った時刻から今までを読む（窓の始めを今から数えないので、
        // 隠れた tab から戻って間が空いても抜けない）。期間の初めより前は読まない（1 時間の期間では、期間の全部と同じ窓になる）。
        let start_ms = now_ms - self.period.seconds() * 1000;
        let extend = held.map(|held| {
            for (request, frame) in queue.iter_mut().zip(&held) {
                let end = Span::parse(&frame.from, &frame.to).map_or(now_ms, |s| s.to_ms);
                let window = Request::since((end - EXTEND_MS).max(start_ms), now_ms);
                (request.from, request.to) = (window.from, window.to);
            }
            Extend {
                held,
                from: base.from.clone(),
            }
        });
        let request = queue.pop_front()?;
        self.round = Some(Round {
            key: self.key(),
            asked: request.clone(),
            queue,
            errand,
            extend,
            follow: None,
            follows: 0,
            stopped: false,
        });
        // 新しい読み: 番号を進める（前の読みの答えが遅れて届いても捨てる）。
        self.serial += 1;
        self.asked_serial = Some(self.serial);
        self.loading = true;
        debug_assert!(request.source.is_some(), "画面の問いは、いつも名を付ける");
        Some(request)
    }

    /// 読めた答えの期間（読めていない・読めない期間なら無い）。
    fn span(&self) -> Option<Span> {
        self.loaded.as_ref().and_then(|l| l.span)
    }

    /// 時の窓（無ければ無い）。
    pub fn window(&self) -> Option<Window> {
        self.strip.window
    }

    /// 再生しているか。
    pub fn playing(&self) -> bool {
        self.strip.playing
    }

    /// 最後に描いたタイムラインの、棒の枠（タイムラインを出していなければ無い）。
    pub fn strip(&self) -> Option<Rect> {
        self.strip.rect
    }

    /// 最後に描いた散布図の、点 `i` の画面の上の位置（試験が、押す所を決める）。散布図を描いていなければ無い。
    pub fn scatter_spot(&self, i: usize) -> Option<Pos2> {
        let [x, y] = *self.dots.as_ref()?.at.get(i)?;
        Some(
            self.plotted?
                .position_from_point(&egui_plot::PlotPoint::new(x, y)),
        )
    }

    /// 最後に描いた散布図で、選んだ点の枠を描いた所（選んだ点の中心）。描いていなければ無い。
    pub fn scatter_ring(&self) -> Option<Pos2> {
        self.ring
    }

    /// 表を、選んだ点の行まで巻いた数（試験が、巻いたかを見る）。
    pub fn table_scrolls(&self) -> u64 {
        self.sheet.scrolls
    }

    /// 表で明るくしている行（選んだ点の、表の上の行の番号。選んだ点が表に無ければ無い）。
    pub fn chosen_row(&self) -> Option<usize> {
        let (_, i) = self.room.chosen.as_ref()?;
        self.sheet.rows.iter().position(|r| r == i)
    }

    /// 最後の枚で、指の下に在った点（今の画面の物。窓の外の点は当たらない）。
    pub fn hovered(&self) -> Option<usize> {
        match self.screen {
            Screen::Scatter => self.hovered,
            Screen::Space => self.room.hovered,
        }
    }

    /// いま出している図の範囲（X の下・X の上・Y の下・Y の上。図の上の座標）。図を出していなければ無い。
    pub fn bounds(&self) -> Option<[f64; 4]> {
        self.bounds
    }

    /// 最後に描いた散布図の、図の箱（画面の点の単位。範囲 [`App::bounds`] が写る所）。描いていなければ無い。
    pub fn scatter_frame(&self) -> Option<Rect> {
        self.plotted.map(|t| *t.frame())
    }

    /// 今の画面の、そろえの今（見せるチェック・効いている軸・状態）。答えが無ければ、列の無い写しで決める。
    pub fn aligned(&self) -> Aligned {
        let view = self.view();
        match self.screen {
            Screen::Scatter => self.slots.align.resolve(view, &self.slots.axes(view)),
            Screen::Space => self
                .room
                .slots
                .align
                .resolve(view, &self.room.slots.axes(view).axes()),
        }
    }

    /// 読んでいる間か。
    pub fn loading(&self) -> bool {
        self.loading
    }

    /// 選んでいる期間。
    pub fn period(&self) -> Period {
        self.period
    }

    /// 最後に触った図（散布図か空間。左の盤が替える割り当ての図）。
    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// 散布図の欄の割り当て。
    pub fn slots(&self) -> Slots {
        self.slots.clone()
    }

    /// 空間の欄の割り当て。
    pub fn space_slots(&self) -> SpaceSlots {
        self.room.slots.clone()
    }

    /// 空間の目。
    pub fn eye(&self) -> Eye {
        self.room.eye
    }

    /// 最後に描いた空間の、箱の半分の幅（X・Y・Z。そろえた軸は 1 単位が同じ長さ）。まだ描いていなければ無い。
    pub fn space_edges(&self) -> Option<[f32; 3]> {
        self.room.edges
    }

    /// 最後に描いた空間の、点 `i` の画面の上の位置（写らない点・まだ描いていない点は無い）。
    pub fn spot(&self, i: usize) -> Option<Pos2> {
        self.room.spot(i)
    }

    /// 最後に描いた空間の、点 `i` の深さ（目からの距離の向きの値。写らない点・まだ描いていない点は無い）。
    pub fn depth(&self, i: usize) -> Option<f32> {
        self.room.depth(i)
    }

    /// 選んだ結んだ点の番号と、結んだ物（結んだ点を出していない時・選んでいない時は無い）。
    fn chosen_joint(&self) -> Option<(usize, &Joint)> {
        let joint = self.loaded.as_ref()?.joint.as_ref()?;
        let (_, i) = self.room.chosen.as_ref()?;
        Some((*i, joint))
    }

    /// 選んだ結んだ点の、表ごとの素の行（右の盤。表ごとに [`RAW_SHOWN`] 行まで。結ぶ鍵の列と隠した列は出さない）。
    fn raw(&self) -> Vec<Raw> {
        let Some((i, joint)) = self.chosen_joint() else {
            return Vec::new();
        };
        joint
            .frames
            .iter()
            .enumerate()
            .map(|(t, frame)| {
                let rows = joint.join.rows(i, t);
                let columns: Vec<usize> = (0..frame.fields.len())
                    .filter(|c| {
                        let field = &frame.fields[*c];
                        !field.hidden && field.entity.as_deref() != Some(joint.joined.on.as_str())
                    })
                    .collect();
                Raw {
                    table: i18n::table_name(frame),
                    rows: rows
                        .iter()
                        .take(RAW_SHOWN)
                        .map(|r| {
                            columns
                                .iter()
                                .map(|c| {
                                    (i18n::field_label(&frame.fields[*c]), cell(frame, *c, *r))
                                })
                                .collect()
                        })
                        .collect(),
                    more: rows.len().saturating_sub(RAW_SHOWN),
                }
            })
            .collect()
    }

    /// 今の状態（`data-` の欄に書く物）。
    pub fn status(&self) -> Status {
        let loaded = self.loaded.as_ref();
        let view = self.view();
        let space = self.screen == Screen::Space;
        let slots = if space {
            let s = self.room.slots.clone();
            Slots {
                x: s.x,
                y: s.y,
                color: s.color,
                size: s.size,
                spacing: s.spacing,
                align: s.align,
            }
        } else {
            self.slots.clone()
        };
        // 空間の印（Z 軸・選んだ点・描き手・描いた点）は、空間の枚が見えている時に書く（右の盤と同じ決まり）。
        let seen = self.layout.visible().contains(&Pane::Space);
        let aligned = self.aligned();
        let shape = if seen {
            self.room.slots.shape.clone().unwrap_or_default()
        } else {
            String::new()
        };
        let terms = terms(
            view,
            [
                ("x", slots.x.as_str()),
                ("y", slots.y.as_str()),
                ("z", if seen { self.room.slots.z.as_str() } else { "" }),
                ("color", slots.color.as_str()),
                ("size", slots.size.as_str()),
                ("shape", shape.as_str()),
            ],
        );
        Status {
            state: match (loaded, self.failure.is_some() || self.unjoined.is_some()) {
                (Some(_), _) => "ready",
                // データソースを決められない: 一覧が在れば選ぶ画面、読めなければ「一覧を読めない」（読んでいる間は、読んでいる側）。
                (None, _) if self.choosing() && self.sources.is_some() => "choosing",
                (None, _) if self.choosing() && self.sources_asked && !self.sources_loading => {
                    "error"
                }
                // 「もう 1 度」で読んでいる間は、読んでいる側。
                (None, true) if !self.loading => "error",
                (None, _) => "loading",
            },
            rows: loaded.map_or(0, |l| l.rows),
            points: loaded.map_or(0, |l| l.view.len()),
            view: self.screen.id(),
            x_scale: scale_id(view, slots.x_axis(view)),
            y_scale: scale_id(view, slots.y_axis(view)),
            x: slots.x,
            y: slots.y,
            color: slots.color,
            size: slots.size,
            shape,
            shape_steps: if seen {
                self.room.shape_steps()
            } else {
                String::new()
            },
            truncated: match loaded.map(|l| (l.ending.cut, l.ending.partial)) {
                Some((Some(Cut::Pages), _)) => "pages",
                Some((Some(Cut::Time), _)) => "time",
                Some((Some(Cut::Size), _)) => "size",
                // 途中までだが、訳を知らない（`truncatedBy` が無い・知らない字）。
                Some((None, Some(_))) => "other",
                _ => "false",
            },
            cut_by: loaded
                .and_then(|l| l.ending.partial)
                .map_or("", Partial::by),
            z: if seen {
                self.room.slots.z.clone()
            } else {
                String::new()
            },
            z_scale: if seen {
                scale_id(view, self.room.slots.axes(view).z)
            } else {
                ""
            },
            scatter_bands: if self.layout.visible().contains(&Pane::Scatter) {
                letters(&self.scatter_bands)
            } else {
                String::new()
            },
            bands: if seen {
                letters(&self.room.bands)
            } else {
                String::new()
            },
            align: letters(&aligned.on),
            align_note: aligned.note.id(),
            selected: self.room.selected(),
            terms,
            links: chosen_links(view, self.room.chosen.as_ref().map(|(_, i)| *i)),
            renderer: if seen { self.room.renderer() } else { "" },
            look: if seen { self.room.look_id() } else { "" },
            fps: match self
                .room
                .meter
                .as_ref()
                .filter(|_| seen)
                .map(|m| m.reading())
            {
                Some(reading) if reading.idle => "idle".to_owned(),
                Some(reading) => reading.fps.map(|f| format!("{f:.1}")).unwrap_or_default(),
                None => String::new(),
            },
            gpu_ms: match (
                self.room.meter.as_ref().filter(|_| seen),
                self.room.timing(),
            ) {
                (None, _) => String::new(),
                (Some(meter), Timing::Able) => meter
                    .reading()
                    .gpu
                    .map(|ms| format!("{ms:.2}"))
                    .unwrap_or_default(),
                (Some(_), _) => "none".to_owned(),
            },
            settled: match (seen, self.room.settled()) {
                (false, _) => "",
                (true, true) => "true",
                (true, false) => "false",
            },
            drawn: if seen {
                self.room.drawn
            } else if self.layout.visible().contains(&Pane::Scatter) {
                self.scatter_plotted.drawn()
            } else {
                0
            },
            probe: match (seen, self.room.probe) {
                (true, Some(at)) => format!("{:.1},{:.1}", at.x, at.y),
                _ => String::new(),
            },
            probe_color: match (seen, self.room.probe_color) {
                (true, Some(color)) => {
                    let [r, g, b, _] = color.to_srgba_unmultiplied();
                    format!("#{r:02x}{g:02x}{b:02x}")
                }
                _ => String::new(),
            },
            probe_floor: match (seen, self.room.probe_floor) {
                (true, Some(at)) => format!("{:.1},{:.1}", at.x, at.y),
                _ => String::new(),
            },
            probe_outside: match (seen, self.room.probe_outside) {
                (true, Some(at)) => format!("{:.1},{:.1}", at.x, at.y),
                _ => String::new(),
            },
            origin: match (seen, self.room.origin) {
                (true, Some(at)) => format!("{:.1},{:.1}", at.x, at.y),
                _ => String::new(),
            },
            window: self.strip.window.map(|w| w.text()).unwrap_or_default(),
            playing: self.strip.playing,
            inside: loaded.map_or(0, |l| {
                (0..l.view.len())
                    .zip(&self.matched)
                    .filter(|(i, matched)| {
                        **matched
                            && self
                                .strip
                                .window
                                .is_none_or(|w| l.view.t_ms(*i).is_some_and(|t| w.contains(t)))
                    })
                    .count()
            }),
            listed: self.sheet.rows.len(),
            filter: self.filter.clone(),
            panes: self.layout.text(),
            sort: self
                .sorted()
                .map(|(column, descending)| {
                    format!("{}{column}", if descending { "-" } else { "" })
                })
                .unwrap_or_default(),
            eye: {
                let [yaw, pitch, distance] =
                    eye_marks(&self.room.eye).map(|v| format!("{:.2}", f64::from(v) / 100.0));
                format!("{yaw},{pitch},{distance}")
            },
            sheet: if self.layout.sheet_open() {
                "open"
            } else {
                "shut"
            },
            as_of: loaded.and_then(|l| l.as_of.clone()).unwrap_or_default(),
            lang: self.lang.id(),
            source: self.source().to_owned(),
            sources: self.offered().map(|n| n.join(",")).unwrap_or_default(),
            choices_at: self
                .choice_spots
                .iter()
                .map(|at| format!("{:.1},{:.1}", at.x, at.y))
                .collect::<Vec<_>>()
                .join(";"),
            sources_at: self
                .source_spots
                .iter()
                .map(|at| format!("{:.1},{:.1}", at.x, at.y))
                .collect::<Vec<_>>()
                .join(";"),
            kind: if self.points.is_some() {
                "joined"
            } else {
                "source"
            },
            joined: self.points.clone().unwrap_or_default(),
            kinds: self
                .kinds()
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
                .join(","),
            kinds_at: self
                .kind_spots
                .iter()
                .map(|at| format!("{:.1},{:.1}", at.x, at.y))
                .collect::<Vec<_>>()
                .join(";"),
            unmatched: loaded
                .and_then(|l| l.joint.as_ref())
                .map(|joint| {
                    joint
                        .join
                        .unmatched
                        .iter()
                        .map(|u| format!("{}/{}", u.keyless, u.partnerless))
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default(),
            raw_rows: self
                .chosen_joint()
                .map(|(i, joint)| {
                    (0..joint.frames.len())
                        .map(|t| joint.join.rows(i, t).len().to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default(),
            join_failure: match (&self.unjoined, &self.missing) {
                (Some(why), _) => why.id(),
                (None, Some(_)) => "missing",
                (None, None) => "",
            },
            refresh: self.refresh.id(),
            read: match loaded {
                Some(l) if l.extended => "extend",
                Some(_) => "full",
                None => "",
            },
            full_at: self
                .full_at
                .map(|ms| Request::since(ms, ms).to)
                .unwrap_or_default(),
            settings: if self.settings.is_some() {
                "open"
            } else {
                "shut"
            },
            gear_at: self.gear_spot.map(settings::spot).unwrap_or_default(),
            lang_at: self
                .lang_spots
                .iter()
                .map(|at| settings::spot(*at))
                .collect::<Vec<_>>()
                .join(";"),
            refresh_at: self
                .refresh_spots
                .iter()
                .map(|at| settings::spot(*at))
                .collect::<Vec<_>>()
                .join(";"),
            read_limit: self.read_limit.id(),
            follow: match (self.following(), loaded) {
                (Some(_), _) => "reading",
                (None, Some(l)) if l.ending.follows > 0 => match l.ending.partial {
                    Some(Partial::Stopped) => "stopped",
                    Some(Partial::Looped) => "loop",
                    Some(Partial::Failed) => "failed",
                    // 続きを読み終えた（終わりのページか、データソースが自分で切ったページまで）。
                    None | Some(Partial::Source) => "done",
                    // 続きを読む間に、読みを捨てた（期間の替えなど。読み直す間は、読めた所までを出している）。
                    Some(Partial::Limit(_)) => "",
                },
                _ => "",
            },
            follows: self
                .round
                .as_ref()
                .map(|r| r.follows)
                .filter(|n| *n > 0)
                .or(loaded.map(|l| l.ending.follows))
                .unwrap_or(0),
            stop_at: self.stop_spot.map(settings::spot).unwrap_or_default(),
            retry_at: self.retry_spot.map(settings::spot).unwrap_or_default(),
            topics_at: self
                .topic_spots
                .iter()
                .map(|at| settings::spot(*at))
                .collect::<Vec<_>>()
                .join(";"),
            read_limit_at: self
                .read_limit_spots
                .iter()
                .map(|at| settings::spot(*at))
                .collect::<Vec<_>>()
                .join(";"),
        }
    }

    /// 画面を描く。
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // この枚の字は、この画面の言語で引く。
        i18n::set(self.lang);
        // 鍵（Space・Esc）は、部品より先に見る（Esc は、窓が在れば窓を外し、空間の選びには渡さない）。
        // 鍵を画面が取れるか（どの部品にも focus が無く、popup が開いていない）。部品を描く前に見る（開いた選びは、Esc で
        // 同じ枚の内に閉じるので、後で見ると開いていなかったことになる）。
        let free = keys_free(ui);
        // 設定の画面を開いている間は、画面の鍵（Space の再生・Esc の時の窓と選んだ点・F の板）を取らない（見えない部品を
        // 動かさない）。Esc は設定の画面を閉じるだけ。
        if self.settings.is_some() {
            if free && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.settings = None;
            }
        } else if free {
            if let Some(span) = self.span() {
                self.strip.keys(ui, span);
            }
            // 選びを外すのは Esc（どちらの図でも。窓が在れば、タイムラインがその Esc を先に取って窓を外す）。
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.room.chosen = None;
            }
            // 描く速さの板を出す・消すのは F（空間の枚が見えている時だけ。Ctrl・⌘ などを押しながらの F はブラウザの物）。
            if self.layout.visible().contains(&Pane::Space)
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F))
            {
                self.room.gauge(self.room.meter.is_none());
            }
        }
        self.top(ui);
        self.notices(ui);
        if let Some(topic) = self.settings {
            self.settings_screen(ui, topic);
            // 空間の点も描かない（中央は設定の画面）。左の盤も描かないので、その button の中心も空にする（`data-sources-at`・
            // `data-kinds-at` は「描いていない時は空」）。
            self.room.hide();
            self.source_spots.clear();
            self.kind_spots.clear();
            self.take_queued(ui);
            return;
        }
        self.refresh_spots.clear();
        self.read_limit_spots.clear();
        self.topic_spots.clear();
        // 右の盤（選んだ点）: 選んだ点が在る時と、空間の枚が見えている時（選んでいない時は、選び方の字）。
        if let Some(loaded) = &self.loaded
            && (self.room.chosen.is_some() || self.layout.visible().contains(&Pane::Space))
        {
            let raw = self.raw();
            self.room.detail(ui, &loaded.view, &raw);
        }
        // 左の盤: 読めた時と、データソースの切り替えか点の種類の段を出す時（読んでいる間・読めない間も、データソースと点の種類を替えられる）。
        self.source_spots.clear();
        self.kind_spots.clear();
        if self.loaded.is_some() || self.offered().is_some() || !self.kinds().is_empty() {
            self.side(ui);
        }
        if let Some(loaded) = &self.loaded
            && let Some(span) = loaded.span
        {
            egui::Panel::bottom("strip")
                .exact_size(strip::HEIGHT)
                .frame(
                    egui::Frame::new()
                        .fill(BG)
                        .inner_margin(egui::Margin::symmetric(10, 6)),
                )
                .show(ui, |ui| {
                    let primary = loaded.view.primary().map(|c| i18n::label(&loaded.view, c));
                    self.strip.show(ui, span, &loaded.bars, primary);
                });
        }
        self.sheet_bar(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(10.0))
            .show(ui, |ui| self.center(ui));
        // 点が無くて字を出している間も、空間の点は見せていない。
        let dots = self.loaded.as_ref().is_some_and(|l| !l.view.is_empty());
        if !dots || !self.layout.visible().contains(&Pane::Space) {
            self.room.hide();
        }
        self.take_queued(ui);
    }

    /// この枚で押された link の URL を、入口が取り出す所へ移す（[`term_link`]・[`queue_open`]）。
    fn take_queued(&mut self, ui: &egui::Ui) {
        if let Some(urls) = ui
            .ctx()
            .data_mut(|d| d.remove_temp::<Vec<String>>(opened_id()))
        {
            self.opens.extend(urls);
        }
    }

    /// 上の帯: 名・画面の切り替え（散布図・空間）・期間の選び・「すべて読み直す」・読めた時刻と行の数と自動の読み直しの間・
    /// 言語の選び箱・歯車（設定の画面）。
    fn top(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").exact_size(40.0).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                // 名は、窓が狭くて、名を置くと言語の選び箱が入らない時は落とす（画面の部品と言語の選び箱を先に残す）。
                // 名の後ろの幅は前の枚で量った物（名を落としても替わらないので、1 枚で落ち着く）。
                let name = RichText::new("heptascope").strong().size(15.0);
                let spacing = ui.spacing().item_spacing.x;
                let named = text_width(ui, &name) + spacing + SEPARATOR + spacing;
                let switch = switch_width(ui);
                if named + self.top_rest + switch <= ui.available_width() {
                    ui.label(name);
                    ui.separator();
                }
                let rest = ui.cursor().min.x;
                // 出してよい画面だけ（frame の手がかりの `views`。読めた答えが無ければ両方）。
                let screens = self
                    .loaded
                    .as_ref()
                    .map_or(Screen::ALL.to_vec(), |l| l.screens.clone());
                for screen in screens {
                    if ui
                        .selectable_label(self.screen == screen, screen.label())
                        .clicked()
                    {
                        // その図にして、その tab を開く（tab の箱の中に在れば）。押し直しは tab を開くだけ（条件は替わらない）。
                        if self.screen != screen {
                            self.mark();
                            self.screen = screen;
                        }
                        self.layout.activate(Pane::of(screen));
                    }
                }
                ui.separator();
                ui.label(mute(&t("top-period")));
                for period in Period::ALL {
                    if ui
                        .selectable_label(self.period == period, period.label())
                        .clicked()
                        && self.period != period
                    {
                        self.mark();
                        self.period = period;
                        self.abandon();
                        self.wanted = true;
                        // 期間を替えたら、時の窓を外し、再生を止める。
                        self.strip.clear();
                    }
                }
                ui.separator();
                if ui
                    .add_enabled(!self.loading, egui::Button::new(t("top-reload")))
                    .clicked()
                {
                    self.abandon();
                    self.wanted = true;
                }
                let measured = ui.cursor().min.x - rest;
                if measured != self.top_rest {
                    // 名を出すかの決めは、この幅を次の枚で使う。替わった枚は描き直させ、1 枚で落ち着かせる。
                    self.top_rest = measured;
                    ui.ctx().request_repaint();
                }
                // 言語の選び箱と歯車: 右の端に置く。入らなければ、右に寄せず「すべて読み直す」の後ろに置く（左の部品に重ねない。
                // 窓の外へ出る分は切れる）。止めている印は、歯車の絵にも付く（帯の字が入らない窓でも見える）。
                if switch > ui.available_width() {
                    // 区切りは置かず、間も詰める（640 の窓に歯車まで収めるため。英語の「Reload all」で左の部品が広くなった）。
                    ui.spacing_mut().item_spacing.x = 4.0;
                    self.languages(ui);
                    self.gear(ui);
                    // 読んでいる印は、入りきれば、この窓でも出す（数は出さない）。
                    if self.loading {
                        let text = RichText::new(self.loading_text()).color(ACCENT).size(11.5);
                        if fits(ui, &text) {
                            ui.label(text);
                        }
                    }
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.gear(ui);
                    self.languages(ui);
                    ui.separator();
                    // 読んでいる印は、数より先に置く（狭い窓でも、読み直している間の印を数に譲らない）。
                    if self.loading {
                        let text = RichText::new(self.loading_text()).color(ACCENT).size(11.5);
                        if fits(ui, &text) {
                            ui.label(text);
                        }
                    }
                    // 読めた時刻と数と自動の読み直しの間は、左の部品（「すべて読み直す」まで）との間に入りきる字だけを出す
                    // （[`App::top_texts`] の並びの、入る最初の物。左の部品に重ねない）。
                    let room = ui.available_width();
                    let chosen = self
                        .top_texts()
                        .into_iter()
                        .map(|(main, tail)| top_line(ui, main, tail))
                        .find(|line| {
                            widget_width(ui, line) + ui.spacing().item_spacing.x * 2.0 <= room
                        });
                    if let Some(line) = chosen {
                        ui.label(line);
                    }
                });
            });
        });
    }

    /// 読んでいる間の帯の字（読み足しの回なら「読み足しています」、期間の全部なら「すべて読んでいます」）。
    fn loading_text(&self) -> String {
        if self.round.as_ref().is_some_and(|r| r.extend.is_some()) {
            t("top-extending")
        } else {
            t("top-loading")
        }
    }

    /// 上の帯の右の、読めた時刻と数と自動の読み直しの間の字の候補（入る最初の物を出す。前が読めた時刻と数、後ろが間）。
    /// 間が 5〜60 分なら、間の字から落とす（時刻・数・間 → 時刻・数 → 数・間 → 数）。止めている時は、止めている字を
    /// 時刻と数より後まで残す（時刻・数・止めている → 数・止めている → 止めている）。止めた字は、古い点を見続ける危うさを
    /// 知らせるため。読めた答えが無ければ、間の字だけ。
    fn top_texts(&self) -> Vec<(Option<RichText>, Option<RichText>)> {
        let counts = self.loaded.as_ref().map(|loaded| {
            let (rows, points) = (loaded.rows, loaded.view.len());
            let time = clock(loaded.as_of.as_deref());
            (
                // 読み足した答えか、期間の全部を読んだ答えか。
                mute(&if loaded.extended {
                    t_args(
                        "top-extended-at",
                        &[
                            ("time", time.into()),
                            ("rows", rows.into()),
                            ("points", points.into()),
                        ],
                    )
                } else {
                    t_args(
                        "top-read-at",
                        &[
                            ("time", time.into()),
                            ("rows", rows.into()),
                            ("points", points.into()),
                        ],
                    )
                }),
                mute(&t_args(
                    "top-counts",
                    &[("rows", rows.into()), ("points", points.into())],
                )),
            )
        });
        let lead = |alone: bool| {
            if alone {
                String::new()
            } else {
                format!("{} ", t("top-dot"))
            }
        };
        let every = |alone: bool| match self.refresh.ms() {
            Some(_) => mute(&format!(
                "{}{}",
                lead(alone),
                t_args(
                    "top-refresh-every",
                    &[("every", self.refresh.label().into())]
                )
            )),
            None => RichText::new(format!("{}{}", lead(alone), t("top-refresh-off")))
                .color(NOTICE_FG)
                .size(11.5),
        };
        let Some((read_at, counts)) = counts else {
            return vec![(None, Some(every(true)))];
        };
        if self.refresh.ms().is_some() {
            vec![
                (Some(read_at.clone()), Some(every(false))),
                (Some(read_at), None),
                (Some(counts.clone()), Some(every(false))),
                (Some(counts), None),
            ]
        } else {
            vec![
                (Some(read_at), Some(every(false))),
                (Some(counts), Some(every(false))),
                (None, Some(every(true))),
            ]
        }
    }

    /// 上の帯の歯車: 押すと設定の画面を開く・閉じる。
    fn gear(&mut self, ui: &mut egui::Ui) {
        let response = settings::gear(ui, self.settings.is_some(), self.refresh == Refresh::Off);
        self.gear_spot = Some(response.rect.center());
        if response.clicked() {
            self.toggle_settings();
        }
    }

    /// 言語の選び箱: 箱に今の言語の名、一覧に言語をみな（[`Lang::ALL`] の順。名はその言語自身の字）。選ぶと、この枚の
    /// 残りの字からその言語で引く（読み直さない。割り当て・選んだ点・目・時の窓は保つ）。箱の幅は言語で替えない
    /// （[`lang_box_width`]）。
    fn languages(&mut self, ui: &mut egui::Ui) {
        let mut chosen = self.lang;
        let mut items = Vec::new();
        let response = egui::ComboBox::from_id_salt("lang")
            .width(lang_box_width(ui))
            .selected_text(self.lang.name())
            .show_ui(ui, |ui| {
                for lang in Lang::ALL {
                    // 鍵盤（Enter・Space）で選んだ時も一覧を閉じる（egui の既定は、押した時だけ閉じる。開いたままだと、
                    // 画面の鍵（Space・Esc）を取れない）。
                    let item = ui.selectable_value(&mut chosen, lang, lang.name());
                    // 一覧を開いた初めの枠は、egui が大きさを測る枠（見えず、押せない）なので、名の中心を書かない（e2e が
                    // 書いてすぐ押すと、押しが一覧に当たらない）。
                    if !ui.is_sizing_pass() {
                        items.push(item.rect.center());
                    }
                    if item.clicked() {
                        ui.close();
                    }
                }
            })
            .response
            .accessible_name(t("top-language"));
        // 箱の中心と、一覧を押せる枠で描いていれば、その名の中心（[`Lang::ALL`] の順）。
        self.lang_spots = std::iter::once(response.rect.center())
            .chain(items)
            .collect();
        if chosen != self.lang {
            self.mark();
            self.lang = chosen;
            self.lang_named = true;
            // 選び箱で選んだ時だけ、入口がこのブラウザに覚える（[`App::take_lang`]）。
            self.lang_chosen = true;
            i18n::set(chosen);
        }
    }

    /// 知らせの帯: 続きを読んでいる間（と「ここで止める」）・途中まで（続きを読めなければ「もう 1 度」）・届かない（前に読めた行を
    /// 出している時）。
    fn notices(&mut self, ui: &mut egui::Ui) {
        self.stop_spot = None;
        self.retry_spot = None;
        let mut lines = Vec::new();
        let source = self.source_name();
        let source = source.as_str();
        // 続きを読んでいる間（結んだ点で、まだ何も出していない時も出す）。
        let following = self.following().map(|(turns, rows)| {
            t_args(
                "notice-following",
                &[("turns", turns.into()), ("rows", rows.into())],
            )
        });
        let mut retry = false;
        if let Some(loaded) = &self.loaded {
            if let Some(why) = self.failure {
                lines.push(t_args(
                    "notice-failure",
                    &[
                        ("title", why.title_for(source).into()),
                        ("text", why.text_for(source).into()),
                        ("time", clock(loaded.as_of.as_deref()).into()),
                    ],
                ));
            }
            let rows = loaded.rows;
            // 止めた・巡った・読めなかった続き（データソースのままでも、結んだ点でも）。
            match loaded.ending.partial.filter(|_| following.is_none()) {
                Some(Partial::Stopped) => {
                    lines.push(t_args("notice-follow-stopped", &[("rows", rows.into())]));
                }
                Some(Partial::Looped) => lines.push(t("notice-follow-looped")),
                Some(Partial::Failed) => {
                    lines.push(t_args("notice-follow-failed", &[("rows", rows.into())]));
                    retry = true;
                }
                _ => {}
            }
            // 上限で止めた答えに、設定で「止めない」を選べることを添える（「止めない」の時は添えない）。
            let hint = |text: String| match self.read_limit {
                ReadLimit::Stop => t_args("notice-cut-hint", &[("text", text.into())]),
                ReadLimit::All => text,
            };
            // 続きを読んでいる間は、読めた所までの途中までの字を出さない（続きを読んでいる字だけ）。
            let partial = loaded.ending.partial.filter(|_| following.is_none());
            match (&loaded.joint, partial) {
                // 結んだ点: 途中までの表ごとに 1 行。
                (Some(joint), _) => {
                    for frame in joint.frames.iter().filter(|f| f.truncated) {
                        lines.push(t_args(
                            "notice-cut-joined",
                            &[("table", i18n::table_name(frame).into())],
                        ));
                    }
                }
                (None, Some(Partial::Limit(Cut::Pages))) => lines.push(hint(t("notice-cut-pages"))),
                (None, Some(Partial::Limit(Cut::Time))) => {
                    lines.push(hint(t_args(
                        "notice-cut-time",
                        &[("source", source.into())],
                    )));
                }
                (None, Some(Partial::Limit(Cut::Size))) => lines.push(hint(t("notice-cut-size"))),
                // header の無い途中まで（データソースが切った・古い server・知らない訳）: 誰が切ったかを決めつけない。
                (None, Some(Partial::Source)) => {
                    lines.push(t_args("notice-cut-source", &[("source", source.into())]));
                }
                (None, _) => {}
            }
            // 散布図の点が多すぎて描かなかった（訳は、前の枚で描いた散布図の物）。
            if self.layout.visible().contains(&Pane::Scatter)
                && let Some(line) = self.scatter_plotted.notice()
            {
                lines.push(line);
            }
        }
        // 結べない訳・見つからない結び・データソースの読み替えは、前に読めた行を出している時だけ（読めていなければ、中央に出す）。
        let shown = self.loaded.is_some();
        if shown && let Some(why) = &self.unjoined {
            let (title, text) = self.unjoined_text(why);
            lines.push(t_args(
                "notice-joined-failure",
                &[("title", title.into()), ("text", text.into())],
            ));
        }
        if shown && let Some(id) = &self.missing {
            lines.push(t_args(
                "notice-points-missing",
                &[("join", id.as_str().into())],
            ));
        }
        if shown && let Some(line) = self.fallback_said() {
            lines.push(line);
        }
        if lines.is_empty() && following.is_none() {
            return;
        }
        let mut stop = false;
        egui::Panel::top("notices")
            .frame(egui::Frame::new().fill(NOTICE_BG).inner_margin(8.0))
            .show(ui, |ui| {
                if let Some(line) = following {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(line).color(NOTICE_FG));
                        let button = ui.button(t("notice-follow-stop"));
                        self.stop_spot = Some(button.rect.center());
                        stop = button.clicked();
                    });
                }
                for line in lines {
                    ui.label(RichText::new(line).color(NOTICE_FG));
                }
                // 続きを読めなかった: 初めから読み直す（読んでいる間は押せない）。
                if retry {
                    let button = ui.add_enabled(!self.loading, egui::Button::new(t("retry")));
                    self.retry_spot = Some(button.rect.center());
                    if button.clicked() {
                        self.abandon();
                        self.wanted = true;
                    }
                }
            });
        if stop {
            self.stop_following();
        }
    }

    /// 左の盤: データソースの切り替え（データソースが 2 つ以上の時だけ）と、今の画面の欄の割り当て（散布図は X 軸・Y 軸・色・大きさ、空間は
    /// Z 軸も。形は、散布図では灰で出す）と、形・色・大きさの凡例。まだ読めていなければ、データソースの切り替えだけ。
    fn side(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("side").exact_size(236.0).show(ui, |ui| {
            // 窓が低くて収まらない時は巻く（収まる時は何も変わらない）。
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.side_body(ui));
        });
    }

    /// 左の盤の中身（[`App::side`] が、巻ける枠の中に描く）。
    fn side_body(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        self.source_switch(ui);
        self.kind_switch(ui);
        let Some(loaded) = &self.loaded else {
            return;
        };
        ui.label(mute(&point_unit(&loaded.view)));
        ui.add_space(4.0);
        self.unmatched(ui);
        ui.label(RichText::new(t("side-fields")).strong());
        ui.label(mute(&t("side-fields-hint")));
        // 図の枚がどれも見えていなければ（表の tab だけを開いた時）、割り当ては出さない。
        let visible = self.layout.visible();
        if !visible.contains(&Pane::Scatter) && !visible.contains(&Pane::Space) {
            ui.add_space(8.0);
            ui.label(RichText::new(t("side-no-plot")).strong());
            ui.label(mute(&t("side-no-plot-hint")));
            return;
        }
        let screen = self.screen;
        let Some(loaded) = &self.loaded else {
            return;
        };
        let view = &loaded.view;
        let (color, size) = match screen {
            Screen::Scatter => {
                let before = self.slots.clone();
                let s = &mut self.slots;
                axis_slot(
                    ui,
                    screen,
                    view,
                    ("x", &t("slot-x")),
                    &mut s.x,
                    &mut s.spacing,
                    0,
                );
                axis_slot(
                    ui,
                    screen,
                    view,
                    ("y", &t("slot-y")),
                    &mut s.y,
                    &mut s.spacing,
                    1,
                );
                // 軸の欄を選び替えたら、そろえる軸のチェックは既定に戻す。
                if (&s.x, &s.y) != (&before.x, &before.y) {
                    s.align.clear();
                }
                let axes = s.axes(view);
                align_box(ui, screen, &mut s.align, view, &axes);
                slot(ui, screen, view, ("color", &t("slot-color")), &mut s.color);
                slot(ui, screen, view, ("size", &t("slot-size")), &mut s.size);
                // 形は空間だけ。選びは見せたまま、押せなくする（空間に戻れば、そのまま効く）。
                ui.add_enabled_ui(false, |ui| {
                    shape_slot(ui, screen, view, &mut self.room.slots.shape);
                });
                ui.label(mute(&t("slot-shape-space")));
                self.pinned.touch_scatter(&before, &self.slots);
                // 点の値は、そろえには依らない。
                if (Slots {
                    align: before.align,
                    ..self.slots.clone()
                }) != before
                {
                    self.dots = None;
                }
                (self.slots.color.clone(), self.slots.size.clone())
            }
            Screen::Space => {
                let before: SpaceSlots = self.room.slots.clone();
                let s = &mut self.room.slots;
                axis_slot(
                    ui,
                    screen,
                    view,
                    ("x", &t("slot-x")),
                    &mut s.x,
                    &mut s.spacing,
                    0,
                );
                axis_slot(
                    ui,
                    screen,
                    view,
                    ("y", &t("slot-y")),
                    &mut s.y,
                    &mut s.spacing,
                    1,
                );
                axis_slot(
                    ui,
                    screen,
                    view,
                    ("z", &t("slot-z")),
                    &mut s.z,
                    &mut s.spacing,
                    2,
                );
                if (&s.x, &s.y, &s.z) != (&before.x, &before.y, &before.z) {
                    s.align.clear();
                }
                let axes = s.axes(view).axes();
                align_box(ui, screen, &mut s.align, view, &axes);
                slot(ui, screen, view, ("color", &t("slot-color")), &mut s.color);
                slot(ui, screen, view, ("size", &t("slot-size")), &mut s.size);
                shape_slot(ui, screen, view, &mut s.shape);
                let after = self.room.slots.clone();
                self.pinned.touch_space(&before, &after);
                // 形を替えただけなら、目は動かさない（点の位置は変わらない）。
                let reshaped = after.shape != before.shape;
                let same_shape = SpaceSlots {
                    shape: before.shape.clone(),
                    ..after.clone()
                };
                // 刻み方とそろえも前のままにした割り当て（これが前と違えば、欄が替わった）。
                let same_spacing = SpaceSlots {
                    spacing: before.spacing,
                    align: before.align,
                    ..same_shape.clone()
                };
                if same_spacing != before {
                    // 空間の欄を替えたら、目は既定に戻す。
                    self.room.reassigned();
                } else if same_shape != before {
                    // 刻み方かそろえだけを替えたら、回した向きは保つ（同じ欄を別の物差しで見比べる）。
                    self.room.respaced();
                }
                if reshaped {
                    self.room.reshaped(view);
                }
                (after.color, after.size)
            }
        };
        ui.separator();
        // 形の凡例は、形が見えている空間の時だけ。
        let shape = match (screen, &self.room.slots.shape, &self.room.levels) {
            (Screen::Space, Some(shape), Some(levels)) => Some((shape.as_str(), levels)),
            _ => None,
        };
        if let Some((column, levels)) = shape {
            shape_legend(ui, view, column, levels);
            ui.add_space(4.0);
        }
        color_legend(ui, view, view.axis(color.as_str()).column);
        ui.add_space(4.0);
        size_legend(
            ui,
            screen,
            view,
            view.axis(size.as_str()).column,
            least(shape.is_some()),
        );
        if screen == Screen::Space && self.room.able() {
            ui.separator();
            style_box(ui, &mut self.room);
        }
    }

    /// 左の盤の頭: データソースの切り替え（データソースが 2 つ以上の時だけ。名は `/api/sources` の名）。今のデータソースでない名を押すと、そのデータソースで
    /// 読み直す（[`App::reselect`]）。button の中心は `data-sources-at` に書く。
    fn source_switch(&mut self, ui: &mut egui::Ui) {
        let Some(names) = self.offered().map(<[String]>::to_vec) else {
            return;
        };
        ui.label(RichText::new(t("side-source")).strong());
        let now = self.source().to_owned();
        let mut picked = None;
        // 題を知っていれば題を出し、名は吹き出しに出す（題を知るまでは名）。ほかのデータソースと題が重なれば、題に名を添える。
        let labels = self.source_labels(&names);
        ui.horizontal_wrapped(|ui| {
            for (name, title) in names.into_iter().zip(labels) {
                let response = match title {
                    Some(title) => ui
                        .selectable_label(name == now, title)
                        .on_hover_text(name.as_str()),
                    None => ui.selectable_label(name == now, name.as_str()),
                };
                self.source_spots.push(response.rect.center());
                if response.clicked() && name != now {
                    picked = Some(name);
                }
            }
        });
        ui.add_space(4.0);
        if let Some(name) = picked {
            self.pick_source(name);
            ui.ctx().request_repaint();
        }
    }

    /// 左の盤の、データソースの下の段: 点の種類（読んだ frame が結びを述べた時と、結びを選んでいる時だけ）。頭が「データソースのまま」（今のデータソースの
    /// 表の行）、後が名を付けた結び。押すと、その点の種類で読み直す（[`App::repoint`]）。button の中心は `data-kinds-at` に書く。
    fn kind_switch(&mut self, ui: &mut egui::Ui) {
        let kinds = self.kinds();
        if kinds.is_empty() {
            return;
        }
        ui.label(RichText::new(t("side-kind")).strong());
        let mut picked: Option<Option<String>> = None;
        ui.horizontal_wrapped(|ui| {
            let response = ui.selectable_label(self.points.is_none(), t("side-kind-source"));
            self.kind_spots.push(response.rect.center());
            if response.clicked() {
                picked = Some(None);
            }
            for (id, label) in kinds {
                let now = self.points.as_deref() == Some(id.as_str());
                let response = ui.selectable_label(now, join_label(&id, &label));
                self.kind_spots.push(response.rect.center());
                if response.clicked() {
                    picked = Some(Some(id));
                }
            }
        });
        ui.add_space(4.0);
        if let Some(points) = picked {
            self.mark();
            let spec = points
                .as_ref()
                .and_then(|id| self.joins.iter().find(|j| &j.id == id).cloned());
            self.repoint(points, spec);
            ui.ctx().request_repaint();
        }
    }

    /// 左の盤の、点の種類の段の下: 結べなかった物の注（結んだ点を出している時だけ）。表ごとに、鍵の無い行と相手の無い鍵を、
    /// 表の主の量の和（主の量が無いか足す列でなければ、行の数）で。
    fn unmatched(&self, ui: &mut egui::Ui) {
        let Some(joint) = self.loaded.as_ref().and_then(|l| l.joint.as_ref()) else {
            return;
        };
        ui.label(RichText::new(t("side-unmatched")).strong());
        for (unmatched, frame) in joint.join.unmatched.iter().zip(&joint.frames) {
            let (amount, by): (Box<dyn Fn(f64) -> String>, String) = match unmatched.by {
                Measure::Primary(p) => {
                    let field = &frame.fields[p];
                    (
                        Box::new(move |x| i18n::shown(&number_text(field, x), Cap::Name)),
                        t_args(
                            "side-unmatched-sum",
                            &[("field", i18n::field_label(field).into())],
                        ),
                    )
                }
                Measure::Rows => (
                    Box::new(|x: f64| grouped(x.round() as i64)),
                    t("side-unmatched-rows"),
                ),
            };
            let line = t_args(
                "side-unmatched-line",
                &[
                    ("table", i18n::table_name(frame).into()),
                    ("keyless", amount(unmatched.keyless).into()),
                    ("partnerless", amount(unmatched.partnerless).into()),
                    ("by", by.into()),
                ],
            );
            ui.add(egui::Label::new(mute(&line)).wrap());
        }
        ui.add_space(4.0);
        ui.separator();
    }

    /// 結びを描けない訳の、題と訳の字。
    fn unjoined_text(&self, why: &Unjoined) -> (String, String) {
        let title = t_args(
            "joined-failure-title",
            &[("join", self.join_label().into())],
        );
        if let Unjoined::Unsearched(missed) = why {
            let text = t_args(
                "joined-failure-unsearched",
                &[("sources", missed.join("・").into())],
            );
            return (title, text);
        }
        let Some(spec) = &self.spec else {
            return (title, t("joined-failure-gone"));
        };
        let table = |t: usize| item_name(spec, t);
        let text = match why {
            Unjoined::Read(t, failure) => {
                let source = spec
                    .tables
                    .get(*t)
                    .map_or_else(|| self.source_name(), |item| item.source.clone());
                t_args(
                    "joined-failure-read",
                    &[
                        ("table", table(*t).into()),
                        ("why", failure.title_for(&source).into()),
                    ],
                )
            }
            Unjoined::Join(JoinError::Entity(t)) => t_args(
                "joined-failure-entity",
                &[("table", table(*t).into()), ("on", spec.on.as_str().into())],
            ),
            Unjoined::Join(JoinError::Within { table: t, field }) => t_args(
                "joined-failure-within",
                &[
                    ("table", table(*t).into()),
                    ("field", field.as_str().into()),
                ],
            ),
            Unjoined::Join(JoinError::Table(t)) => {
                t_args("joined-failure-table", &[("table", table(*t).into())])
            }
            Unjoined::Join(JoinError::Count { .. }) => t("joined-failure-count"),
            Unjoined::Gone | Unjoined::Unsearched(_) => t("joined-failure-gone"),
        };
        (title, text)
    }

    /// 表の行を拾い直し（答え・窓・絞り・並びが替わった時だけ。行が 0 の答えでも拾い直し、data-listed を 0 にする）、表を
    /// しまっている間は、中央の下に、しまった帯（「表を出す」・絞りの欄・点の数）を出す。帯を出すのは、割りを描く時（読めて
    /// いて、この期間に行が在る時）だけ。タイムラインの後・中央の前に描くので、タイムラインの上に出る。
    fn sheet_bar(&mut self, ui: &mut egui::Ui) {
        let Some(loaded) = &self.loaded else {
            return;
        };
        self.sheet.refresh(
            &loaded.view,
            self.generation,
            self.strip.window,
            self.filtered,
            &self.matched,
        );
        if loaded.view.is_empty() || self.layout.sheet_open() {
            return;
        }
        let pressed = egui::Panel::bottom("sheet")
            .exact_size(table::BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(10, 4)),
            )
            .show(ui, |ui| {
                table::filter_row(ui, &table::open(), &mut self.filter, self.sheet.rows.len())
            })
            .inner;
        if pressed.edited {
            self.refilter();
        }
        if pressed.pressed {
            self.layout.show_sheet();
        }
        if pressed.edited || pressed.pressed {
            ui.ctx().request_repaint();
        }
    }

    /// データソースを決められず、まだ何も出していない（選ぶ画面か「一覧を読めない」か「一覧を読んでいる」を出す）。点の種類（結び）で
    /// 開いた時は、一覧が読めない時だけ（一覧が在れば、結びを探している）。
    fn choosing(&self) -> bool {
        self.loaded.is_none()
            && self.source.is_none()
            && self.round.is_none()
            && !self.loading
            && (self.points.is_none() || self.sources.is_none())
    }

    /// 中央の、データソースを決められない時の画面: 一覧が在れば「データソースを選んでください」と一覧の button（題か名。左の盤の切り替えと
    /// 同じ字）。押すと、そのデータソースで読み、このブラウザに覚える（[`App::pick_source`]）。入口の名が一覧に無かったなら、その訳も出す。
    /// 一覧が読めなければ「一覧を読めない」と「もう 1 度」（押すと一覧を読み直す）。一覧を読んでいる間は、その旨の字。button の中心は
    /// `data-choices-at` に書く。
    fn chooser(&mut self, ui: &mut egui::Ui) {
        let settled = self.sources_asked && !self.sources_loading;
        let Some(names) = self.sources.clone() else {
            if settled {
                if retry(ui, &t("sources-unread-title"), &t("sources-unread-text")) {
                    self.sources_wanted = true;
                }
            } else {
                ui.centered_and_justified(|ui| ui.label(t("sources-loading")));
            }
            return;
        };
        let labels = self.source_labels(&names);
        let said = self.fallback_said();
        let mut picked = None;
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.25);
            ui.label(RichText::new(t("choose-title")).strong().size(18.0));
            ui.label(RichText::new(t("choose-text")).color(MUTE));
            if let Some(said) = said {
                ui.label(RichText::new(said).color(MUTE));
            }
            ui.add_space(8.0);
            for (name, label) in names.into_iter().zip(labels) {
                let response = match label {
                    Some(label) => ui.button(label).on_hover_text(name.as_str()),
                    None => ui.button(name.as_str()),
                };
                self.choice_spots.push(response.rect.center());
                if response.clicked() {
                    picked = Some(name);
                }
            }
        });
        if let Some(name) = picked {
            self.pick_source(name);
            ui.ctx().request_repaint();
        }
    }

    /// 中央: 散布図か空間。まだ読めていない時・届かない時・行が無い時は、どちらの画面でも、その旨の字。
    fn center(&mut self, ui: &mut egui::Ui) {
        self.choice_spots.clear();
        if self.choosing() {
            self.chooser(ui);
            return;
        }
        let Some(loaded) = &self.loaded else {
            match (self.failure, &self.unjoined) {
                (_, Some(why)) if !self.loading => {
                    let (title, text) = self.unjoined_text(why);
                    if retry(ui, &title, &text) {
                        self.wanted = true;
                    }
                }
                (Some(why), None) if !self.loading => {
                    if unreachable(ui, why, &self.source_name()) {
                        self.wanted = true;
                    }
                }
                _ => {
                    let join = self.join_label();
                    let text = match (&self.points, &self.spec) {
                        (None, _) => {
                            t_args("center-loading", &[("source", self.source_name().into())])
                        }
                        (Some(_), None) => t_args("center-seeking", &[("join", join.into())]),
                        (Some(_), Some(_)) => {
                            t_args("center-loading-joined", &[("join", join.into())])
                        }
                    };
                    ui.centered_and_justified(|ui| ui.label(text));
                }
            }
            return;
        };
        let window = self.strip.window;
        if loaded.view.is_empty() {
            // データソースの行は、データソースの名で言う（既定のデータソースも名で読む）。結んだ点は、結びの名で言う。
            let text = match &loaded.joint {
                Some(_) => t_args("center-empty-joined", &[("join", self.join_label().into())]),
                None => t_args(
                    "center-empty-source",
                    &[("source", self.source_name().into())],
                ),
            };
            ui.centered_and_justified(|ui| ui.label(text));
            return;
        }
        let aligned = self
            .slots
            .align
            .resolve(&loaded.view, &self.slots.axes(&loaded.view))
            .on
            .iter()
            .all(|on| *on);
        let mut panes = Panes {
            view: &loaded.view,
            slots: &self.slots,
            aligned,
            generation: self.generation,
            dots: self
                .dots
                .get_or_insert_with(|| Dots::new(&loaded.view, &self.slots)),
            room: &mut self.room,
            lens: Lens {
                base_ms: loaded.span.map_or(0, |s| s.from_ms),
                window,
            },
            bounds: &mut self.bounds,
            plotted: &mut self.plotted,
            ring: &mut self.ring,
            scatter_bands: &mut self.scatter_bands,
            scatter_plotted: &mut self.scatter_plotted,
            hovered: &mut self.hovered,
            matched: &self.matched,
            sheet: &mut self.sheet,
            filter: &mut self.filter,
            edited: false,
            touched: None,
            shut: false,
        };
        self.layout.tree.ui(&mut panes, ui);
        // 最後に触った図: この枚で、中を押した図か、tab を押した（引き始めた）図。
        let (edited, shut) = (panes.edited, panes.shut);
        if let Some(screen) = panes.touched {
            self.screen = screen;
        }
        // 表の枚で「しまう」を押した（枚を描いている間は木を借りているので、描いた後に当てる）。
        if shut {
            self.layout.shut_sheet(self.screen);
            ui.ctx().request_repaint();
        }
        if edited {
            self.refilter();
        }
    }
}

/// 割りの枚を描く物（egui_tiles の Behavior）。図は今までの描き方のまま、枚の中に描く。
struct Panes<'a> {
    view: &'a View,
    slots: &'a Slots,
    /// 散布図の X と Y をそろえているか。
    aligned: bool,
    generation: u64,
    dots: &'a Dots,
    room: &'a mut Room,
    lens: Lens,
    bounds: &'a mut Option<[f64; 4]>,
    plotted: &'a mut Option<egui_plot::PlotTransform>,
    ring: &'a mut Option<Pos2>,
    scatter_bands: &'a mut [bool; 2],
    scatter_plotted: &'a mut Plotted,
    hovered: &'a mut Option<usize>,
    /// 点ごとに、絞りに合うか。
    matched: &'a [bool],
    sheet: &'a mut Sheet,
    filter: &'a mut String,
    /// この枚で、絞りの字を替えた。
    edited: bool,
    /// この枚で、中を押した図。
    touched: Option<Screen>,
    /// この枚で、表の「しまう」を押した。
    shut: bool,
}

impl egui_tiles::Behavior<Pane> for Panes<'_> {
    fn tab_title_for_pane(&mut self, pane: &Pane) -> egui::WidgetText {
        pane.title().into()
    }

    fn pane_ui(
        &mut self,
        ui: &mut egui::Ui,
        _tile_id: egui_tiles::TileId,
        pane: &mut Pane,
    ) -> egui_tiles::UiResponse {
        // 中を押した（引き始め・押して選ぶ・2 度押しも）図を、最後に触った図にする。
        if let Some(screen) = pane.screen()
            && ui.input(|i| i.pointer.any_pressed())
            && ui.rect_contains_pointer(ui.max_rect())
        {
            self.touched = Some(screen);
        }
        egui::Frame::new()
            .inner_margin(8.0)
            .show(ui, |ui| match pane {
                Pane::Scatter => {
                    let drawn = scatter(
                        ui,
                        self.view,
                        self.slots,
                        self.aligned,
                        self.generation,
                        self.dots,
                        self.lens.window,
                        self.matched,
                        &mut self.room.chosen,
                    );
                    *self.bounds = Some(drawn.bounds);
                    *self.hovered = drawn.hovered;
                    *self.plotted = Some(drawn.transform);
                    *self.ring = drawn.ring;
                    *self.scatter_bands = drawn.bands;
                    // 知らせの帯は点の前に描くので、描くかが替わったら、次の枚で帯を描き直す。
                    let refused = |plotted: &Plotted| matches!(plotted, Plotted::Refused(_));
                    if *self.scatter_plotted != drawn.plotted
                        && (refused(&*self.scatter_plotted) || refused(&drawn.plotted))
                    {
                        ui.ctx().request_repaint();
                    }
                    *self.scatter_plotted = drawn.plotted;
                }
                Pane::Space => self.room.show(ui, self.view, self.lens, self.matched),
                Pane::Table => {
                    let shown = self
                        .sheet
                        .show(ui, self.view, self.filter, &mut self.room.chosen);
                    self.edited |= shown.edited;
                    self.shut |= shown.pressed;
                }
            });
        egui_tiles::UiResponse::None
    }

    /// tab を押した・引き始めた図を、最後に触った図にする（tab が開いた・見えるようになっただけでは替えない。引いている
    /// 間は、指の下の tab が開くため）。
    fn on_tab_button(
        &mut self,
        tiles: &mut egui_tiles::Tiles<Pane>,
        tile_id: egui_tiles::TileId,
        button_response: egui::Response,
    ) -> egui::Response {
        if (button_response.clicked() || button_response.drag_started())
            && let Some(screen) = tiles.get_pane(&tile_id).and_then(|pane| pane.screen())
        {
            self.touched = Some(screen);
        }
        button_response
    }

    fn simplification_options(&self) -> egui_tiles::SimplificationOptions {
        crate::panes::simplification()
    }
}

/// 画面が鍵（Space・Esc）を取れるか: どの部品にも focus が無く、popup（選びなど）が開いていない。
pub(crate) fn keys_free(ui: &egui::Ui) -> bool {
    ui.memory(|m| m.focused().is_none()) && !egui::Popup::is_any_open(ui.ctx())
}

/// 字 `text` が、今の行の残りの幅に 1 行で入りきるか（前後の間も見込む）。入りきらない字を出さない所で使う。
pub(crate) fn fits(ui: &egui::Ui, text: &RichText) -> bool {
    fits_within(ui, text, ui.available_width())
}

/// 字 `text` が、幅 `room` に 1 行で入りきるか（前後の間も見込む）。折り返す行（`horizontal_wrapped`）では
/// `available_width` が行の残りでなく行の幅を返すので、残りを自分で量って渡す。
pub(crate) fn fits_within(ui: &egui::Ui, text: &RichText, room: f32) -> bool {
    text_width(ui, text) + ui.spacing().item_spacing.x * 2.0 <= room
}

/// 上の帯の右の字（読めた時刻と数 `main` と、自動の読み直しの間 `tail`）を、空白 1 つでつないだ 1 つの字にする。
/// 2 つの label に分けると、間に部品の間（`item_spacing`）が入り、`main` の中の「・」の前（空白 1 つ）より広くなるため。
/// 色と大きさは、それぞれの字の物のまま。
fn top_line(ui: &egui::Ui, main: Option<RichText>, tail: Option<RichText>) -> egui::WidgetText {
    let joint = (main.is_some() && tail.is_some()).then(|| mute(" "));
    let mut job = egui::text::LayoutJob::default();
    for text in [main, joint, tail].into_iter().flatten() {
        text.append_to(
            &mut job,
            ui.style(),
            egui::FontSelection::Default,
            ui.text_valign(),
        );
    }
    job.into()
}

/// 字を折らずに組んだ時の幅。
pub(crate) fn text_width(ui: &egui::Ui, text: &RichText) -> f32 {
    widget_width(ui, &egui::WidgetText::from(text.clone()))
}

/// 字（組んだ字も）を折らずに組んだ時の幅。
fn widget_width(ui: &egui::Ui, text: &egui::WidgetText) -> f32 {
    text.clone()
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
}

/// 上の帯の右の端の部品（区切りと言語の選び箱と歯車）の幅。部品の間に `item_spacing` を足し、[`fits`] と同じく終わりに
/// 1 つ余らせる。
fn switch_width(ui: &egui::Ui) -> f32 {
    let spacing = ui.spacing().item_spacing.x;
    lang_box_width(ui) + spacing + settings::GEAR.x + spacing + SEPARATOR + spacing * 2.0
}

/// 言語の選び箱の幅: いちばん長い言語の名と ▾ が入る幅（言語を替えても、箱の幅が動かない）。egui の既定（今の名の幅。
/// ただし `combo_width` の 100 以上）にすると、名ごとに箱の幅が替わり、上の帯の詰め方が言語で替わる。
fn lang_box_width(ui: &egui::Ui) -> f32 {
    let spacing = ui.spacing();
    let names = Lang::ALL
        .into_iter()
        .map(|l| text_width(ui, &RichText::new(l.name())))
        .fold(0.0, f32::max);
    names + spacing.icon_spacing + spacing.icon_width + spacing.button_padding.x * 2.0
}

/// 区切りの線の幅（線の両側の空きを含む。egui の `Separator` の既定）。
const SEPARATOR: f32 = 6.0;

/// 控えめな字。
pub(crate) fn mute(text: &str) -> RichText {
    RichText::new(text).color(MUTE).size(11.5)
}

/// link の字（押すと開く字）。色は [`LINK`]。画面の字の色は白に固定してある（[`theme::apply`]）ので、egui の `Link` は、
/// 字に色を名指さなければ白い字になり、押せる字が、押せない字と見分けられない。link の部品には、この字を渡す。
pub(crate) fn link_text(text: &str) -> RichText {
    RichText::new(text).color(LINK).size(11.5)
}

/// 答えの時刻（RFC 3339 の UTC）を、帯に出す字（`YYYY-MM-DD HH:MM UTC`）にする。無ければ「—」。
fn clock(as_of: Option<&str>) -> String {
    match as_of {
        Some(t) => match (t.get(..10), t.get(11..16)) {
            (Some(day), Some(minute)) => i18n::shown(&format!("{day} {minute} UTC"), Cap::Name),
            _ => i18n::shown(t, Cap::Name),
        },
        None => "—".to_owned(),
    }
}

/// 欄の選び 1 つ（置き場の id と名の字（`slot`）と、選んだ列の id `chosen`）。選びは `view` の隠していない列
/// （[`View::choices`]）。開いた所は、画面ごとに覚える（覚える鍵は置き場の id。言語に依らない）。
///
/// 一覧は、欄を 3 つの列に分けて並べる（時刻と名・金額・量。[`GROUPS`]。どの列も frame の並び）。1 列に 20 の欄を並べると（18 の時から）、
/// ブラウザでは 1 行が 31 点ほどあり、一覧の高さ（窓の下の端まで）に収まらずに巻いた。列に分けると 8 行ほど（いちばん長い量の列）で、どの窓でも
/// 巻かない。
fn slot(
    ui: &mut egui::Ui,
    screen: Screen,
    view: &View,
    (id, name): (&str, &str),
    chosen: &mut String,
) {
    // 名の横の ℹ: 押すと、選んだ欄の説明と、用語の項（列の `term`）への link と host（無ければ「用語なし」）を出す。
    let label = ui
        .horizontal(|ui| {
            let label = ui.label(RichText::new(name).strong().size(12.5));
            // 枠の id は画面と置き場から作る（button の位置から作る自動の id だと、開いたまま画面を替えた時に、同じ位置の別の
            // 欄の ℹ に当たりうる）。
            term_info(
                ui,
                name,
                egui::Id::unique(("term-info", screen.id(), id)),
                view,
                chosen.as_str(),
            );
            label
        })
        .inner;
    let choices = view.choices();
    let response = egui::ComboBox::from_id_salt((screen.id(), id))
        .width(200.0)
        .height(440.0)
        .selected_text(i18n::label(view, chosen.as_str()))
        .show_ui(ui, |ui| {
            ui.horizontal_top(|ui| {
                for (k, group) in GROUPS.iter().enumerate() {
                    if k > 0 {
                        ui.separator();
                    }
                    ui.vertical(|ui| {
                        for &c in choices.iter().filter(|c| group(view, **c)) {
                            let choice = view.fields()[c].name.clone();
                            let item = ui.selectable_value(chosen, choice, i18n::label(view, c));
                            if let Some(text) = i18n::description(view, c) {
                                item.on_hover_text(text);
                            }
                        }
                    });
                }
            });
        })
        .response
        .labelled_by(label.id);
    if let Some(text) = i18n::description(view, chosen.as_str()) {
        response.on_hover_text(text);
    }
}

/// 形の欄の選び（数の列と「（なし）」の 1 列）。[`slot`] と同じ作りで、違うのは、選ばないことができる所。
fn shape_slot(ui: &mut egui::Ui, screen: Screen, view: &View, chosen: &mut Option<String>) {
    let name = t("slot-shape");
    let none = t("slot-shape-none");
    let label = ui
        .horizontal(|ui| {
            let label = ui.label(RichText::new(&name).strong().size(12.5));
            if let Some(column) = chosen.as_deref() {
                let popup = egui::Id::unique(("term-info", screen.id(), "shape"));
                term_info(ui, &name, popup, view, column);
            }
            label
        })
        .inner;
    let shown = match chosen.as_deref() {
        Some(column) => i18n::label(view, column),
        None => none.clone(),
    };
    let response = egui::ComboBox::from_id_salt((screen.id(), "shape"))
        .width(200.0)
        .height(440.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, None, none);
            for c in view.shape_choices() {
                let choice = Some(view.fields()[c].name.clone());
                let item = ui.selectable_value(chosen, choice, i18n::label(view, c));
                if let Some(text) = i18n::description(view, c) {
                    item.on_hover_text(text);
                }
            }
        })
        .response
        .labelled_by(label.id);
    if let Some(text) = chosen.as_deref().and_then(|c| i18n::description(view, c)) {
        response.on_hover_text(text);
    }
}

/// 欄の名の横の ℹ。押すと、欄の名・説明（在れば）・用語の項への link と host（無ければ「用語なし」）を小さな枠に出す。
/// 左の盤の欄の選び（[`slot`]）と、右の盤の用語の在る欄（`space.rs` の `detail`）が使う。読み上げの名は「<`name`> の説明」。
/// 枠の id（`popup`）は、呼ぶ側が欄ごとに決まる物から作る。
pub(crate) fn term_info(
    ui: &mut egui::Ui,
    name: &str,
    popup: egui::Id,
    view: &View,
    column: impl heptascope_core::view::ColumnRef,
) {
    info_mark(ui, name, popup, |ui| {
        ui.label(RichText::new(i18n::label(view, column)).strong());
        if let Some(text) = i18n::description(view, column) {
            ui.add(egui::Label::new(RichText::new(text).size(11.5)).wrap());
        }
        term_link(ui, view.field(column), i18n::label(view, column));
    });
}

/// 名の横の ℹ（枠の無い button）。押すと `contents` を小さな枠（幅 220 まで）に出し、外を押すと閉じる。読み上げの名は
/// 「<`name`> の説明」。欄の説明（[`term_info`]）と「同じ尺度にそろえる軸」の説明（[`align_box`]）が使い、形をそろえる。
fn info_mark(ui: &mut egui::Ui, name: &str, popup: egui::Id, contents: impl FnOnce(&mut egui::Ui)) {
    // ℹ（U+2139）は、egui に同梱の font のうち NotoEmoji だけに在る字。egui 0.37 では、NotoEmoji は feature `monochrome_emoji_fonts` が
    // 要り、入れていない（入るのは Ubuntu-Light・Hack・egui-icons）。Web では、同梱の font に無い字を、eframe がブラウザの canvas で描く
    // （`eframe` の `web/canvas_glyphs.rs`）ので、ℹ も、見る人のブラウザを動かす環境の font で描かれる。
    let info = ui.add(egui::Button::new(RichText::new("ℹ").size(11.5)).frame(false));
    let about = t_args("term-info", &[("slot", name.into())]);
    info.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &about));
    egui::Popup::from_toggle_button_response(&info)
        .id(popup)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_max_width(220.0);
            contents(ui);
        });
}

/// 用語の項と値の解説のページを開く時に `window.open` へ渡す features。opener も referrer も渡さない（開いたページが `window.opener` で
/// この tab を動かせないように）。ブラウザの入口（`web.rs`）が使い、試験が字を確かめる。
pub const OPEN_FEATURES: &str = "noopener,noreferrer";

/// 押された link（用語の項・値の解説のページなど）の URL を、描く間だけ置く egui の一時の置き場の id。
fn opened_id() -> egui::Id {
    egui::Id::unique("heptascope-opened-terms")
}

/// 押された link の URL を [`opened_id`] の置き場に積む。[`App::ui`] が描いた後に取り出し、[`App::take_opens`] で入口が
/// 新しい tab で開く（opener も referrer も渡さない。[`OPEN_FEATURES`]）。egui の `Hyperlink` は opener を渡して開くので使わない。
pub(crate) fn queue_open(ctx: &egui::Context, url: String) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<String>>(opened_id())
            .push(url)
    });
}

/// 割り当ての欄（置き場の id と列の id。空の列の id は無い欄）のうち、用語の項の在る物を `<置き場>=<URL>` で空白に並べる
/// （`data-terms`）。
fn terms(view: &View, slots: [(&str, &str); 6]) -> String {
    slots
        .iter()
        .filter_map(|(slot, column)| {
            let term = view.field(*column)?.term.as_ref()?;
            Some(format!("{slot}={}", term.url))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 欄の用語の項（列の `term`）への link と、開く前に見せる host。無ければ「用語なし」（薄字）。押すと URL を
/// egui の context の一時の置き場（[`opened_id`]）に積む。[`App::ui`] が描いた後に取り出し、[`App::take_opens`] で入口が
/// 新しい tab で開く（画面は先を読まない）。欄の選びと右の盤に、積む先を引数で通さないため。
pub(crate) fn term_link(
    ui: &mut egui::Ui,
    field: Option<&heptascope_core::frame::Field>,
    label: String,
) {
    match field.and_then(|f| f.term.as_ref()) {
        Some(term) => {
            let link = ui.add(egui::Link::new(link_text(&t("term-open"))));
            // 読み上げの名には欄の名を入れる（用語の在る欄がいくつもあっても、どの欄の link か見分けられるように）。
            let name = t_args("term-open-for", &[("dim", label.into())]);
            link.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &name));
            if link.clicked() {
                queue_open(ui.ctx(), term.url.clone());
            }
            ui.label(mute(&term.host));
        }
        None => {
            ui.label(mute(&t("term-none")));
        }
    }
}

/// 右の盤の値の下の、値の解説（解説の付く列だけ）: 解説の 1 行（薄字。押せない字なので、link の色にしない）と、詳しいページへの link と
/// host。解説の無い値は「解説なし」と、解説の全体のページへの link と host（その値の項が在るように読めないよう、字を分ける）。URL の無い物には
/// link を出さない。押した時の開き方は、用語の項の link と同じ（[`queue_open`]）。
pub(crate) fn value_note(ui: &mut egui::Ui, view: &View, column: usize, i: usize) {
    let Some(note) = view.note(column, i) else {
        return;
    };
    ui.add(egui::Label::new(mute(&note_line(note))).wrap());
    let dim = i18n::label(view, column);
    let (link, text, name) = match note {
        Some(note) => (
            note.link.as_ref(),
            t("note-open"),
            t_args(
                "note-open-for",
                &[
                    ("dim", dim.into()),
                    ("value", i18n::field(view, column, i).into()),
                ],
            ),
        ),
        None => (
            view.field(column)
                .and_then(|f| f.value_notes.as_ref()?.page.as_ref()),
            t("note-page"),
            t_args("note-page-for", &[("dim", dim.into())]),
        ),
    };
    if let Some(link) = link {
        let shown = ui.add(egui::Link::new(link_text(&text)));
        shown.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &name));
        if shown.clicked() {
            queue_open(ui.ctx(), link.url.clone());
        }
        ui.label(mute(&link.host));
    }
}

/// 右の盤の欄の値の下の、値からの link（列の `links` の型に点 `i` の値を埋めた物。[`View::links`]）と、開く前に見せる host。
/// 見える字は link の名（無ければ「開く」）に ↗。押すと、用語集の link と同じく URL を積み、入口が新しい tab で開く
/// （画面は先を読まない）。読み上げの名には欄の名と link の名を入れる（link がいくつもあっても見分けられるように。名の無い link は host を入れる）。
pub(crate) fn value_links(ui: &mut egui::Ui, view: &View, column: usize, i: usize) {
    for (link, url) in view.links(column, i) {
        let dim = i18n::label(view, column);
        let (text, name) = match i18n::pick(&link.label) {
            Some(label) => (
                t_args("link-named", &[("name", label.clone().into())]),
                t_args(
                    "link-open-for",
                    &[("dim", dim.into()), ("name", label.into())],
                ),
            ),
            None => (
                t("link-open"),
                t_args(
                    "link-open-unnamed-for",
                    &[("dim", dim.into()), ("host", link.host.clone().into())],
                ),
            ),
        };
        let shown = ui.add(egui::Link::new(link_text(&text)));
        shown.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &name));
        if shown.clicked() {
            queue_open(ui.ctx(), url);
        }
        ui.label(mute(&link.host));
    }
}

/// 選んだ点の、右の盤に出す欄の値からの link を `<列の id>=<URL>` で空白に並べた物（`data-links`。欄は右の盤の並び）。
fn chosen_links(view: &View, chosen: Option<usize>) -> String {
    let Some(i) = chosen else {
        return String::new();
    };
    view.choices()
        .into_iter()
        .flat_map(|c| {
            let name = view.fields()[c].name.clone();
            view.links(c, i)
                .into_iter()
                .map(move |(_, url)| format!("{name}={url}"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 欄の一覧の列（列の種類と単位で分ける）: 時刻と名（数でない列）・金額（通貨の列）・量（ほかの数の列）。どの列も、どれか 1 つに入る。
const GROUPS: [fn(&View, usize) -> bool; 3] = [
    |view, c| view.kind(c) != Some(Kind::Number),
    |view, c| matches!(view.unit(c), Some(Unit::Currency(_))),
    |view, c| {
        view.kind(c) == Some(Kind::Number) && !matches!(view.unit(c), Some(Unit::Currency(_)))
    },
];

/// 軸の欄の選びと、その下の刻み方の button（「log」「等間隔」。数の欄の時だけ）。欄を選び替えたら、刻み方は欄の既定に戻す。
fn axis_slot(
    ui: &mut egui::Ui,
    screen: Screen,
    view: &View,
    (id, name): (&str, &str),
    chosen: &mut String,
    spacing: &mut Spacings,
    k: usize,
) {
    let was = chosen.clone();
    slot(ui, screen, view, (id, name), chosen);
    if *chosen != was {
        spacing.clear(k);
    }
    let column = view.axis(chosen.as_str()).column;
    if view.kind(column) != Some(Kind::Number) {
        return;
    }
    ui.horizontal(|ui| {
        let now = spacing.of(k, view, column);
        for choice in Spacing::ALL {
            let button = egui::Button::selectable(now == choice, i18n::spacing(choice))
                .min_size(egui::vec2(98.0, 0.0));
            if ui
                .add(button)
                .on_hover_text(t_args(
                    "slot-spacing-hover",
                    &[
                        ("slot", name.into()),
                        ("spacing", i18n::spacing(choice).into()),
                    ],
                ))
                .clicked()
            {
                spacing.set(k, view, column, choice);
            }
        }
    });
}

/// 「描き方」の選び（自動・きれい・軽い）。自動が遅さで落としている間は、その旨の 1 行も出す。
fn style_box(ui: &mut egui::Ui, room: &mut Room) {
    ui.label(RichText::new(t("style-title")).strong());
    ui.horizontal_wrapped(|ui| {
        for (style, name, hover) in [
            (None, t("style-auto"), t("style-auto-hover")),
            (Some(Style::Full), t("style-full"), t("style-full-hover")),
            (Some(Style::Lite), t("style-lite"), t("style-lite-hover")),
        ] {
            let response = ui
                .selectable_label(room.style == style, name)
                .on_hover_text(hover);
            if response.clicked() && room.style != style {
                room.restyle(style);
            }
        }
    });
    if room.style.is_none() && room.look() != Look::Full {
        ui.label(mute(&t("style-lowered")));
    }
    let mut open = room.meter.is_some();
    if ui
        .checkbox(&mut open, t("gauge-check"))
        .on_hover_text(t("gauge-check-hover"))
        .changed()
    {
        room.gauge(open);
    }
}

/// 軸の大文字の字（X・Y・Z の順）。
const AXIS_NAMES: [&str; 3] = ["X", "Y", "Z"];

/// 「同じ尺度にそろえる軸」の題・軸ごとのチェック（そろえられない軸は灰にし、指を乗せると訳）・状態の 1 行。
/// そろえられる軸が無い時は、状態の 1 行を盤に出さず、題の横の ℹ（[`info_mark`]。欄の ℹ と同じ形で、押すと枠）に出す。チェックを押すと、その画面は人の選びを保つ（[`Aligns::set`]）。
fn align_box(ui: &mut egui::Ui, screen: Screen, align: &mut Aligns, view: &View, axes: &[Axis]) {
    ui.add_space(4.0);
    let now = align.resolve(view, axes);
    let title = t("align-title");
    ui.horizontal(|ui| {
        ui.label(RichText::new(&title).strong().size(12.5));
        if now.note == Note::Unavailable {
            let why = t("align-none");
            let popup = egui::Id::unique(("term-info", screen.id(), "align"));
            info_mark(ui, &title, popup, |ui| {
                ui.label(RichText::new(&title).strong());
                ui.add(egui::Label::new(RichText::new(&why).size(11.5)).wrap());
            });
        }
    });
    let can = align::eligible(view, axes);
    ui.horizontal(|ui| {
        for (k, name) in AXIS_NAMES.iter().take(axes.len()).enumerate() {
            let mut on = now.checks[k];
            let response = ui.add_enabled(can[k], egui::Checkbox::new(&mut on, *name));
            let response = match align::why_not(view, axes, k) {
                Some(why) => response.on_disabled_hover_text(i18n::unaligned(why)),
                None => response.on_hover_text(t_args("align-hover", &[("axis", (*name).into())])),
            };
            if response.changed() {
                align.set(&now.checks, k, on);
            }
        }
    });
    if let Some(text) = note_text(view, axes, &now) {
        ui.label(mute(&text));
    }
}

/// そろえの状態の 1 行の字。そろえられる軸が無い時は無い（訳は題の横の ℹ に出す。[`align_box`]）。
fn note_text(view: &View, axes: &[Axis], now: &Aligned) -> Option<String> {
    let names = |on: bool| -> Vec<&str> {
        AXIS_NAMES
            .iter()
            .zip(&now.on)
            .take(axes.len())
            .filter(|(_, o)| **o == on)
            .map(|(n, _)| *n)
            .collect()
    };
    match now.note {
        Note::Aligned => {
            let on = names(true);
            let ones = vec!["1"; on.len()];
            let mut text = format!("{} = {}", on.join(" : "), ones.join(" : "));
            for off in names(false) {
                text.push_str(&t_args("align-stretched", &[("axis", off.into())]));
            }
            // 人が潰れる軸をそろえた時は、潰れていることも書く。
            let widths: Vec<f64> = axes.iter().map(|a| align::width(view, *a)).collect();
            let top = (0..axes.len())
                .filter(|&k| now.on[k])
                .map(|k| widths[k])
                .fold(0.0, f64::max);
            let mut squashed = false;
            for k in (0..axes.len()).filter(|&k| now.on[k]) {
                let ratio = widths[k] / top;
                if top > 0.0 && ratio < align::SQUASH {
                    text.push_str(&t_args(
                        "align-squashed",
                        &[
                            ("axis", AXIS_NAMES[k].into()),
                            ("ratio", fraction(ratio).into()),
                        ],
                    ));
                    squashed = true;
                }
            }
            // 潰れた軸では、値の差が小さく見える。差を見る手（その軸のチェックを外す）も書く。
            if squashed {
                text.push('\n');
                text.push_str(&t("align-squashed-note"));
            }
            Some(text)
        }
        Note::Free => Some(t("align-free")),
        Note::Squashed { axis, ratio } => Some(t_args(
            "align-squash-free",
            &[
                ("axis", AXIS_NAMES.get(axis).copied().unwrap_or("?").into()),
                ("ratio", fraction(ratio).into()),
            ],
        )),
        Note::Unavailable => None,
    }
}

/// 1 より小さい比を `1/500` の形にする（分母は頭の 1 桁に切り上げる。潰れの限り 1/20 より狭い 1/23 を「1/20」と
/// 書かず「1/30」と書く）。
fn fraction(ratio: f64) -> String {
    if !(ratio.is_finite() && ratio > 0.0) {
        return "0".to_owned();
    }
    let n = 1.0 / ratio;
    let power = 10f64.powf(n.log10().floor());
    // 割り算の丸めの余裕（5.000000001 を 6 に切り上げない）。
    let rounded = (n / power - 1e-9).ceil() * power;
    format!("1/{rounded:.0}")
}

/// 色の凡例（列 `column`）: カテゴリは名と色、ほかは連なる色と両端の字。
fn color_legend(ui: &mut egui::Ui, view: &View, column: usize) {
    let dim = i18n::label(view, column);
    ui.label(RichText::new(t_args("legend-color", &[("dim", dim.into())])).strong());
    if view.kind(column) == Some(Kind::Category) {
        let names = view.categories(column);
        for (n, name) in names.iter().take(LEGEND_NAMES).enumerate() {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                let color = heptascope_core::PALETTE[n % heptascope_core::PALETTE.len()];
                ui.painter()
                    .circle_filled(rect.center(), 5.0, theme::color(color));
                let label = ui.label(RichText::new(i18n::name(name)).size(11.5));
                // 解説の付く列の名に指を乗せると、その値の解説（無い名は「解説なし」）。
                if let Some(note) = view.name_note(column, name) {
                    label.on_hover_text(note_line(note));
                }
            });
        }
        if names.len() > LEGEND_NAMES {
            ui.label(mute(&t_args(
                "legend-more",
                &[("count", (names.len() - LEGEND_NAMES).into())],
            )));
        }
    } else {
        const STEPS: usize = 50;
        let (rect, _) = ui.allocate_exact_size(vec2(200.0, 10.0), Sense::hover());
        let step = rect.width() / STEPS as f32;
        for k in 0..STEPS {
            let left = rect.left() + step * k as f32;
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(left, rect.top()), vec2(step + 0.5, rect.height())),
                0.0,
                theme::color(ramp(k as f32 / (STEPS - 1) as f32)),
            );
        }
        let (low, high) = view.ends(column);
        let (low, high) = (
            i18n::shown(&low, Cap::Value),
            i18n::shown(&high, Cap::Value),
        );
        ui.label(mute(&t_args(
            "legend-range",
            &[("low", low.into()), ("high", high.into())],
        )));
    }
}

/// 形の凡例（列 `column`）: 段ごとに、形の絵・値の幅・点の数を 1 行。値の無い点が在れば、終わりに輪の行を足す。
fn shape_legend(ui: &mut egui::Ui, view: &View, column: &str, levels: &Levels) {
    let Some(field) = view.field(column) else {
        return;
    };
    let dim = i18n::label(view, column);
    let title = ui.label(RichText::new(t_args("legend-shape", &[("dim", dim.into())])).strong());
    if let Some(text) = i18n::description(view, column) {
        title.on_hover_text(text);
    }
    let texts = level_texts(field, &levels.steps);
    for (k, (step, text)) in levels.steps.iter().zip(texts).enumerate() {
        let low = i18n::shown(&text.low, Cap::Value);
        let range = match text.high {
            Some(high) => t_args(
                "legend-range",
                &[
                    ("low", low.into()),
                    ("high", i18n::shown(&high, Cap::Value).into()),
                ],
            ),
            None => low,
        };
        shape_row(ui, k, &range, step.count);
    }
    if levels.missing() > 0 {
        shape_row(ui, form::RING, &t("legend-shape-missing"), levels.missing());
    }
}

/// 形の凡例の 1 行: 形 `form` の絵・字・点の数（横に入らなければ、点の数は字の下）。
fn shape_row(ui: &mut egui::Ui, form: usize, text: &str, count: usize) {
    const RADIUS: f32 = 8.0;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        form::paint(ui.painter(), form, rect.center(), RADIUS, MUTE);
        let text = mute(text);
        let count = mute(&t_args("table-count", &[("count", count.into())]));
        let rows = |ui: &mut egui::Ui| {
            ui.label(text.clone());
            ui.label(count.clone());
        };
        if fits_within(ui, &text, ui.available_width() - text_width(ui, &count)) {
            rows(ui);
        } else {
            ui.vertical(rows);
        }
    });
}

/// 大きさの凡例（列 `column`）: 小さい点（半径 `least`）と大きい点と、両端の字。
fn size_legend(ui: &mut egui::Ui, screen: Screen, view: &View, column: usize, least: f32) {
    let dim = i18n::label(view, column);
    let title = ui.label(RichText::new(t_args("legend-size", &[("dim", dim.into())])).strong());
    if let Some(text) = i18n::description(view, column) {
        title.on_hover_text(text);
    }
    for note in size_notes(screen, view.field(column).map(|field| &field.agg)) {
        ui.label(mute(&note));
    }
    let (low, high) = view.ends(column);
    let (low, high) = (
        i18n::shown(&low, Cap::Value),
        i18n::shown(&high, Cap::Value),
    );
    for (radius, text) in [(least, low), (RADIUS_MAX, high)] {
        ui.horizontal(|ui| {
            let (rect, _) =
                ui.allocate_exact_size(vec2(RADIUS_MAX * 2.0, radius * 2.0), Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), radius, MUTE.gamma_multiply(0.6));
            ui.label(mute(&text));
        });
    }
}

/// 大きさの凡例の注: 束ねた点の値が足した値でない時（データソースの `aggregate` が最大・最小）は、そのことを書く（大きい点ほど量が多い、
/// と読み違えないように）。空間では、遠近で遠い点が小さく見えることも書く。
fn size_notes(screen: Screen, agg: Option<&Agg>) -> Vec<String> {
    let mut notes = Vec::new();
    match agg {
        Some(Agg::Max) => notes.push(t("legend-size-max")),
        Some(Agg::Min) => notes.push(t("legend-size-min")),
        _ => {}
    }
    if screen == Screen::Space {
        notes.push(t("legend-size-far"));
    }
    notes
}

/// 初めて開いて（か、データソースを替えて）届かない時の画面（題と訳は、読んだデータソース `source` の名で言う）。「もう 1 度」が押されたら真。
fn unreachable(ui: &mut egui::Ui, why: Failure, source: &str) -> bool {
    retry(ui, &why.title_for(source), &why.text_for(source))
}

/// 図の代わりの、読めない時の題と訳と「もう 1 度」の button（押されたら真）。
fn retry(ui: &mut egui::Ui, title: &str, text: &str) -> bool {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        ui.label(RichText::new(title).strong().size(18.0));
        ui.label(RichText::new(text).color(MUTE));
        ui.add_space(8.0);
        ui.button(t("retry")).clicked()
    })
    .inner
}

/// 散布図の目盛りの字（`range` は、いま見えている座標の幅）。字を書かない目盛り（log の欄の 3・4・6〜9 倍）は空の字。
fn label(
    view: &View,
    axis: Axis,
    mark: egui_plot::GridMark,
    range: &std::ops::RangeInclusive<f64>,
) -> String {
    if view.labelled(axis, mark.value, *range.start(), *range.end()) {
        // 等間隔の数は、目盛りの刻みを書き分けられる細かさまで書く。
        // カテゴリの名の無い印は、その言語の字にする（数・時刻の字は、そのまま）。
        i18n::name_in(&view.tick_by(axis, mark.value, mark.step_size), Cap::Axis)
    } else {
        String::new()
    }
}

/// 散布図の目盛りの字の間の限り（画面の点の単位。横・縦）。egui_plot は、目盛りの間が 60・20 点以下だと字を描かず、
/// 80・30 点までは薄く描く（濃くなりきるのは 80・30 点から）ので、刻みは、間がこれ以上になる物から選ぶ。
const LABEL_SPACING: [f32; 2] = [80.0, 30.0];

/// 散布図の目盛りの字が出る、目盛りの間の下の限り（画面の点の単位。横・縦）。egui_plot は、間がこれ以下の目盛りに
/// 字を描かない（[`LABEL_SPACING`] の注）。カテゴリの区画の帯と境の線は、名の字が出る軸（区画 1 つがこれより長い軸）にだけ
/// 描く（字の出ない軸の帯は、どの名の区画かを読めず、細かい縞になるだけ）。
const NAME_SHOWN: [f32; 2] = [60.0, 20.0];

/// 散布図の格子の線の間の限り（egui_plot の既定と同じ値。目盛りを置く所が受ける刻みの元は、1 点あたりの値のこの倍）。
const GRID_MIN: f32 = 8.0;

/// 等間隔の数の軸の目盛りの刻み: 1 点あたりの値 `per_point` で、目盛りの間が `min` 点以上になる、いちばん細かい
/// 1・2・5 の刻み（`min` は [`LABEL_SPACING`]。字が濃くなりきる間）。
fn even_tick(per_point: f64, min: f32) -> f64 {
    align::step_at_least(per_point * f64::from(min))
}

/// 刻み `step` の倍数の所の目盛り（10 倍の刻みの倍数の所は、太い線にするため、10 倍の刻みで渡す）。多すぎる時は無い。
fn even_grid(lo: f64, hi: f64, step: f64) -> Option<Vec<egui_plot::GridMark>> {
    if !(lo.is_finite() && hi.is_finite() && lo < hi && step.is_finite() && step > 0.0) {
        return None;
    }
    // 割り算の丸めの余裕（0.7 / 0.1 = 6.999… を 7 と読み、端の目盛りを落とさない。芯の目盛りと同じ）。
    const SLACK: f64 = 1e-9;
    let (first, last) = ((lo / step - SLACK).ceil(), (hi / step + SLACK).floor());
    if last - first > 1000.0 {
        return None;
    }
    let mut marks = Vec::new();
    let mut n = first;
    while n <= last {
        let thick = (n / 10.0).fract() == 0.0;
        marks.push(egui_plot::GridMark {
            value: n * step,
            step_size: if thick { step * 10.0 } else { step },
        });
        n += 1.0;
    }
    Some(marks)
}

/// 軸の目盛りを置く所。欄が決まった所に置くなら（カテゴリ・時刻・log の欄）それを使う。等間隔の数の欄は、目盛りの間が
/// `min` 点より広くなるいちばん細かい 1・2・5 の刻み（[`even_tick`]）の所だけに置く（字もその刻みに付き、軸の名の
/// 「1 マス」と同じ）。ほか（狭い log の幅など）は図の既定（10 の刻み）。
fn grid(
    view: &View,
    axis: Axis,
    input: egui_plot::GridInput,
    min: f32,
) -> Vec<egui_plot::GridMark> {
    let (lo, hi) = input.bounds;
    if let Some(marks) = view.marks(axis, lo, hi) {
        return marks
            .into_iter()
            .map(|m| egui_plot::GridMark {
                value: m.value,
                step_size: m.step,
            })
            .collect();
    }
    if view.kind(axis.column) == Some(Kind::Number) && !view.log(axis) {
        let per_point = input.base_step_size / f64::from(GRID_MIN);
        if let Some(marks) = even_grid(lo, hi, even_tick(per_point, min)) {
            return marks;
        }
    }
    egui_plot::log_grid_spacer(10)(input)
}

/// 軸の「1 マス」の値の字（`lo`・`hi` は見えている座標の幅、`even` は等間隔の数の軸の刻み）。等間隔の数は刻みの値
/// （金額は `$0.5` の形）、log の数は、見えている幅が 1 桁以上で 10 倍ごとに目盛りを置く時だけ「10 倍」、時刻は太い線の
/// 暦の刻み（10 分・1 時間・6 時間・1 日・1 週・1 か月）。カテゴリと、上に当たらない幅は無い。
pub(crate) fn unit(view: &View, axis: Axis, lo: f64, hi: f64, even: Option<f64>) -> Option<String> {
    match view.kind(axis.column) {
        None | Some(Kind::Category) => None,
        Some(Kind::Time) => {
            let step = view
                .marks(axis, lo, hi)?
                .iter()
                .map(|m| m.step)
                .fold(0.0, f64::max);
            const HOUR: f64 = 3600.0;
            let text = if step >= 30.0 * 24.0 * HOUR {
                t("unit-month")
            } else if step >= 7.0 * 24.0 * HOUR {
                t("unit-week")
            } else if step >= 24.0 * HOUR {
                t("unit-day")
            } else if step >= 6.0 * HOUR {
                t("unit-six-hours")
            } else if step >= HOUR {
                t("unit-hour")
            } else if step >= HOUR / 6.0 {
                t("unit-ten-minutes")
            } else {
                return None;
            };
            Some(text)
        }
        Some(Kind::Number) if view.log(axis) => {
            (hi - lo >= 1.0 && view.marks(axis, lo, hi).is_some()).then(|| t("unit-tenfold"))
        }
        // 通貨の印（データソースの字）が乗るので、描く字にする。
        Some(Kind::Number) => {
            even.map(|step| i18n::shown(&view.tick_by(axis, step, step), Cap::Name))
        }
    }
}

/// 散布図の軸の名（`横: リクエスト数　1 マス = 100` の形。`dim` は欄の名。「1 マス」の字が無ければ名だけ）。カテゴリの軸
/// （`spread`）は、点を名の周りにずらして描くことを注に書く（`横: 地域（ずらして表示）`。帯の有無に依らない）。
fn axis_name(side: &str, dim: &str, unit: Option<String>, spread: bool) -> String {
    if spread {
        return t_args(
            "axis-name-spread",
            &[("side", side.into()), ("dim", dim.into())],
        );
    }
    match unit {
        Some(unit) => t_args(
            "axis-name-cell",
            &[
                ("side", side.into()),
                ("dim", dim.into()),
                ("unit", unit.into()),
            ],
        ),
        None => t_args("axis-name", &[("side", side.into()), ("dim", dim.into())]),
    }
}

/// 10 の冪 `10^n` の字（`n` が 6 までは数字、ほかは `1e{n}`）。
fn power_text(n: i32) -> String {
    if n <= 6 {
        10u64.pow(n.unsigned_abs()).to_string()
    } else {
        format!("1e{n}")
    }
}

/// 比の線の字（`k` は縦 = 横 × 10^k の k）: `1 : 1`・`× 10`・`× 1/100` の形。
fn ratio_text(k: i32) -> String {
    match k {
        0 => "1 : 1".to_owned(),
        k if k > 0 => format!("× {}", power_text(k)),
        k => format!("× 1/{}", power_text(-k)),
    }
}

/// 比の線（log どうしをそろえた時）: 縦 = 横 × 10^k の斜めの線を、点の比（log10 の縦 − 横）の下と上を 1 桁ずつ広げた
/// 内で、見えている範囲に入る k ごとに薄い点線で引き、上か右の端に字（前の字と重なる字は落とす）。点の下に描く（点を
/// 隠さない）。線が多すぎる幅では引かない。`ks` は点の比の下と上（点が無ければ無い）。
fn ratio_lines(
    painter: &egui::Painter,
    transform: &egui_plot::PlotTransform,
    ks: Option<(f64, f64)>,
) {
    let Some((k_lo, k_hi)) = ks else {
        return;
    };
    let b = transform.bounds();
    let (x0, x1, y0, y1) = (b.min()[0], b.max()[0], b.min()[1], b.max()[1]);
    let first = (y0 - x1).ceil().max((k_lo - 1.0).floor());
    let last = (y1 - x0).floor().min((k_hi + 1.0).ceil());
    if !(first.is_finite() && last.is_finite()) || last - first > 40.0 {
        return;
    }
    let color = MUTE.gamma_multiply(0.5);
    let stroke = Stroke::new(1.0, color);
    // 書いた字の枠（重なる字は落とす）。
    let mut placed: Vec<egui::Rect> = Vec::new();
    let mut k = first;
    while k <= last {
        let (from, to) = ((y0 - k).max(x0), (y1 - k).min(x1));
        if from < to {
            let at = |x: f64| transform.position_from_point(&egui_plot::PlotPoint::new(x, x + k));
            let (a, b) = (at(from), at(to));
            painter.extend(egui::Shape::dashed_line(&[a, b], stroke, 4.0, 4.0));
            let galley =
                painter.layout_no_wrap(ratio_text(k as i32), FontId::proportional(11.0), color);
            let rect = Align2::RIGHT_TOP
                .anchor_size(b + vec2(-4.0, 4.0), galley.size())
                .expand(2.0);
            if placed.iter().all(|r| !r.intersects(rect)) {
                painter.galley(rect.shrink(2.0).min, galley, color);
                placed.push(rect);
            }
        }
        k += 1.0;
    }
}

/// 2D の散布図（egui_plot の軸と操作の上に、点を自分で描く）。点に指を乗せると、その行の中身を小さな枠に出す。
/// 時の窓の外の点は、灰で薄く、窓の内の点の下に描き、指で選ばない。絞りに合わない点（`matched` が偽）は描かず、指で選ばない。
/// 点を押すと、その点を選ぶ（空間と表と同じ選び。押した所の点が無ければ、選びは替えない）。選んだ点には枠を描く。
/// `aligned` なら X と Y をそろえる（1 単位（log は 1 桁）が縦横で同じ長さ。範囲を広げて比を合わせる）。
#[allow(clippy::too_many_arguments)]
fn scatter(
    ui: &mut egui::Ui,
    view: &View,
    slots: &Slots,
    aligned: bool,
    generation: u64,
    dots: &Dots,
    window: Option<Window>,
    matched: &[bool],
    chosen: &mut Option<(Chosen, usize)>,
) -> Scattered {
    // 縦の軸の名の置き場（字は「1 マス」の刻みが決まる図の後に書く）。
    let name_height = ui.text_style_height(&egui::TextStyle::Body);
    let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), name_height), Sense::hover());
    let pad = |(lo, hi): (f64, f64)| (lo - (hi - lo) * 0.04, hi + (hi - lo) * 0.06);
    let [ax, ay] = slots.axes(view);
    let (x, y) = (pad(view.range(ax)), pad(view.range(ay)));
    let below = name_height + ui.spacing().item_spacing.y;
    // 目盛りの字の間の限り。そろえた等間隔の軸どうしは、1 点あたりの値が同じなので、横の限りを両方に使い、刻みを 1 つにする。
    let [x_min, y_min] = if aligned {
        [LABEL_SPACING[0]; 2]
    } else {
        LABEL_SPACING
    };
    // 図は、範囲（寄せた所・動かした所）を id ごとに覚え、下の既定の範囲は、覚えが無い初めの 1 度しか効かない。
    // 欄か刻み方かそろえか答えが替わったら id を替えて、範囲を初めに戻す（刻み方が替われば座標も替わり、前の範囲は意味を持たない）。
    let id = (
        "scatter",
        ax.column,
        ax.spacing.id(),
        ay.column,
        ay.spacing.id(),
        aligned,
    );
    let plot = egui_plot::Plot::new((id, generation))
        .height((ui.available_height() - below).max(80.0))
        .show_background(false)
        .show_x(false)
        .show_y(false)
        .grid_spacing(egui::Rangef::new(GRID_MIN, 300.0))
        .x_axis_formatter(move |mark, range| label(view, ax, mark, range))
        .y_axis_formatter(move |mark, range| label(view, ay, mark, range))
        // 目盛りを置く所。カテゴリ・時刻・log の欄は決まった所に、等間隔の数の欄は字の付く刻みの所だけに置く。
        .x_grid_spacer(move |input| grid(view, ax, input, x_min))
        .y_grid_spacer(move |input| grid(view, ay, input, y_min));
    let plot = if aligned {
        // そろえる時は、範囲を広げて比を合わせる道（既定の範囲で渡すと、egui_plot は Y の幅を縮めて合わせ、点が切れる）。
        plot.data_aspect(1.0)
            .auto_bounds(true)
            .include_x(x.0)
            .include_x(x.1)
            .include_y(y.0)
            .include_y(y.1)
            .set_margin_fraction(egui::Vec2::ZERO)
    } else {
        plot.default_x_bounds(x.0, x.1).default_y_bounds(y.0, y.1)
    };
    let plot = plot.show(ui, |_| {});
    // 軸の名と「1 マス」の値（見えている範囲と図の箱の大きさから、目盛りと同じ決まりで刻みを出す）。
    let (bounds, per_point) = (plot.transform.bounds(), plot.transform.dvalue_dpos());
    let units = [(ax, 0, x_min), (ay, 1, y_min)].map(|(axis, k, min)| {
        let even = even_tick(per_point[k].abs(), min);
        unit(view, axis, bounds.min()[k], bounds.max()[k], Some(even))
    });
    let [x_unit, y_unit] = units;
    let category = |axis: Axis| view.kind(axis.column) == Some(Kind::Category);
    ui.vertical_centered(|ui| {
        let name = axis_name(
            &t("axis-side-x"),
            &i18n::label(view, ax.column),
            x_unit,
            category(ax),
        );
        ui.label(RichText::new(name).color(MUTE));
    });
    // 縦の軸の名は、図の上に空けておいた所の左に書く（今までの置き場と同じ）。
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(top)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            let name = axis_name(
                &t("axis-side-y"),
                &i18n::label(view, ay.column),
                y_unit,
                category(ay),
            );
            ui.label(RichText::new(name).color(MUTE))
        },
    );

    let frame = *plot.transform.frame();
    let painter = ui.painter_at(frame);
    let pointer = plot.response.hover_pos();
    // 押した所（2 度押しの枚は、範囲を戻すだけで、選びは替えない）。
    let pressed = (plot.response.clicked() && !plot.response.double_clicked())
        .then(|| plot.response.interact_pointer_pos())
        .flatten();
    // 指にいちばん近い点と、押した所にいちばん近い点（番号・距離・画面の上の位置）。
    let mut nearest: Option<(usize, f32, Pos2)> = None;
    let mut hit: Option<(usize, f32, Pos2)> = None;
    // 選んだ点の、画面の上の位置と半径（窓の外の点でも描く。絞りで隠した点には描かない）。
    let mut ring: Option<(Pos2, f32)> = None;
    let chosen_i = chosen.as_ref().map(|(_, i)| *i);
    // カテゴリの区画の帯と境の線（点の下）。名の字が出ない軸（区画 1 つが [`NAME_SHOWN`] 以下）は描かない（寄せると出てくる）。
    // 塗るのは 1 本の軸だけ（2 本を塗ると市松になる。X、X に描かなければ Y）。境の線は、描く軸にはみな引く。
    let found = [ax, ay].map(|axis| bands(view, axis));
    let banded: [bool; 2] =
        [0, 1].map(|k| found[k].is_some() && (1.0 / per_point[k].abs()) as f32 > NAME_SHOWN[k]);
    let fill = painted(Plane::Floor, [banded[0], banded[1], false]);
    // 軸 `k` の座標 `v` の、画面の上の位置（X は横、Y は縦）。
    let screen = |k: usize, v: f64| {
        let p = plot
            .transform
            .position_from_point(&egui_plot::PlotPoint::new(v, v));
        if k == 0 { p.x } else { p.y }
    };
    // 軸 `k` の座標 `lo`〜`hi` の、図の枠いっぱいの帯。
    let strip = |k: usize, lo: f64, hi: f64| {
        let (a, b) = (screen(k, lo), screen(k, hi));
        let (a, b) = (a.min(b), a.max(b));
        if k == 0 {
            egui::Rect::from_x_y_ranges(a..=b, frame.y_range())
        } else {
            egui::Rect::from_x_y_ranges(frame.x_range(), a..=b)
        }
    };
    let divider = Stroke::new(DIVIDER_WIDTH, DIVIDER);
    for k in (0..2).filter(|&k| banded[k]) {
        let Some(b) = &found[k] else {
            continue;
        };
        if fill == Some(k) {
            for cell in b.cells.iter().filter(|c| c.fill) {
                painter.rect_filled(strip(k, cell.lo, cell.hi), 0.0, BAND);
            }
        }
        for &d in &b.dividers {
            let at = screen(k, d);
            let ends = if k == 0 {
                [pos2(at, frame.top()), pos2(at, frame.bottom())]
            } else {
                [pos2(frame.left(), at), pos2(frame.right(), at)]
            };
            painter.line_segment(ends, divider);
        }
    }
    // 比の線は、log どうしをそろえた時だけ（点の下に描く）。
    if aligned && view.log(ax) && view.log(ay) {
        // 点の比（log10 の縦 − 横）の下と上。
        let ks = (0..view.len())
            .map(|i| view.value(ay, i) - view.value(ax, i))
            .filter(|k| k.is_finite())
            .fold(None, |acc: Option<(f64, f64)>, k| {
                Some(acc.map_or((k, k), |(lo, hi)| (lo.min(k), hi.max(k))))
            });
        ratio_lines(&painter, &plot.transform, ks);
    }
    // 描く点の、画面の上の位置（図の枠（点の半径の分を足した所）の外の点と、絞りに合わない点は描かない: 無い）。
    let place = |i: usize| {
        let [px, py] = dots.at[i];
        let pos = plot
            .transform
            .position_from_point(&egui_plot::PlotPoint::new(px, py));
        (frame.expand(RADIUS_MAX).contains(pos) && matched.get(i).copied().unwrap_or(false))
            .then_some(pos)
    };
    // 描く点の数が上限を越えたら、点の網の目を作らず、指の下の点・押した点も探さない（訳は知らせの帯に出す）。
    let plotted = Plotted::of(dots.order.iter().filter(|&&i| place(i).is_some()).count());
    // 窓の外の点（先に足すので、窓の内の点の下になる）と、窓の内の点（画面の上の中心・半径・色）。
    let mut faint = Vec::new();
    let mut inside = Vec::with_capacity(plotted.drawn());
    let order: &[usize] = if plotted.drawn() > 0 {
        &dots.order
    } else {
        &[]
    };
    for &i in order {
        let Some(pos) = place(i) else {
            continue;
        };
        let radius = dots.radius[i];
        if chosen_i == Some(i) {
            ring = Some((pos, radius));
        }
        if !window.is_none_or(|w| view.t_ms(i).is_some_and(|t| w.contains(t))) {
            faint.push((pos, radius, OUTSIDE.gamma_multiply(OUTSIDE_FADE)));
            continue;
        }
        inside.push((pos, radius, dots.color[i].gamma_multiply(0.55)));
        // 指の下の点と、押した点（窓の内で、絞りに合う点だけ。円から 4 点の内でいちばん近い点）。
        for (at, best) in [(pointer, &mut nearest), (pressed, &mut hit)] {
            if let Some(at) = at {
                let distance = at.distance(pos);
                if distance < radius + 4.0 && best.is_none_or(|(_, d, _)| distance < d) {
                    *best = Some((i, distance, pos));
                }
            }
        }
    }
    if plotted.drawn() > 0 {
        let texture = dot_texture(ui.ctx());
        painter.add(egui::Shape::mesh(dot_mesh(
            texture,
            faint.into_iter().chain(inside),
        )));
    }
    if let Some((i, _, at)) = hit
        && let Some(key) = Chosen::of(view, i)
    {
        *chosen = Some((key, i));
        ring = Some((at, dots.radius[i]));
        // 表（と右の盤）に効くのは次の枚なので、すぐ描き直す。
        ui.ctx().request_repaint();
    }
    if let Some((at, radius)) = ring {
        painter.circle_stroke(at, radius + 3.0, Stroke::new(2.0, ACCENT));
    }
    if let Some((i, _, pos)) = nearest {
        painter.circle_stroke(pos, dots.radius[i] + 3.0, Stroke::new(2.0, FG));
        tooltip(&painter, frame, pos, view, i, &slots.columns(view));
    }
    let bounds = plot.transform.bounds();
    let (min, max) = (bounds.min(), bounds.max());
    Scattered {
        bounds: [min[0], max[0], min[1], max[1]],
        hovered: nearest.map(|(i, _, _)| i),
        transform: plot.transform,
        ring: ring.map(|(at, _)| at),
        bands: banded,
        plotted,
    }
}

/// 散布図を描いた結果。
struct Scattered {
    /// いま出している図の範囲（X の下・X の上・Y の下・Y の上）。
    bounds: [f64; 4],
    /// 指の下の点。
    hovered: Option<usize>,
    /// 図の座標と画面の写し。
    transform: egui_plot::PlotTransform,
    /// 選んだ点の枠を描いた所。
    ring: Option<Pos2>,
    /// X・Y に区画の帯と境の線を描いたか。
    bands: [bool; 2],
    /// 描いた点の数か、上限を越えて描かなかった訳。
    plotted: Plotted,
}

/// 散布図に描く点（図の枠の内で、絞りに合う点）の上限。点は 1 つの網の目（[`dot_mesh`]）で描き、egui-wgpu が、その枚の網の目を全て
/// 1 つの頂点の buffer と 1 つの index の buffer に入れる。egui-wgpu 0.37.0 は、buffer が足りないと、容量を「前の 2 倍」と「要る大きさ」の
/// 大きい方に広げる（`renderer.rs` の 1018〜1022 行・1063〜1068 行）。点 1 つは頂点 4 つ（80 byte）と index 6 つ（24 byte）なので、150 万点で
/// 120 MB、2 倍に広げても 240 MB で、wgpu の既定の buffer の限り（256 MiB。画面は限りを上げていない）の内に、ほかの部品の分を残す。
/// egui-wgpu を上げたら広げ方を見直す（試験 `散布図の点の上限まで_少しずつ増やしても_buffer_の容量は_wgpu_の限りを越えない`）。
const SCATTER_DOTS_MAX: usize = 1_500_000;

/// 散布図の点の円の字の一辺（texel）。字の円は、縁の 1 texel の内でぼかす。
const DOT_TEXTURE: usize = 32;

/// 散布図で描いた点の数か、描かなかった訳（`data-drawn`・知らせの帯）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plotted {
    /// 描いた点の数。
    Drawn(usize),
    /// 描く点（この数）が上限（[`SCATTER_DOTS_MAX`]）を越えたので、描かなかった。
    Refused(usize),
}

impl Default for Plotted {
    /// まだ描いていない（0 点を描いたのと同じ）。
    fn default() -> Self {
        Self::Drawn(0)
    }
}

impl Plotted {
    /// 描く点の数から。
    fn of(count: usize) -> Self {
        if count > SCATTER_DOTS_MAX {
            Self::Refused(count)
        } else {
            Self::Drawn(count)
        }
    }

    /// 描いた点の数（描かなかった時は 0）。
    fn drawn(self) -> usize {
        match self {
            Self::Drawn(count) => count,
            Self::Refused(_) => 0,
        }
    }

    /// 知らせの帯の字（上限を越えて描かなかった時だけ）。
    fn notice(self) -> Option<String> {
        match self {
            Self::Refused(count) => {
                Some(t_args("notice-scatter-over", &[("points", count.into())]))
            }
            Self::Drawn(_) => None,
        }
    }
}

/// 散布図の点の円の字（白い円。一辺 [`DOT_TEXTURE`] texel）の画素。
fn dot_image() -> egui::ColorImage {
    let half = DOT_TEXTURE as f32 / 2.0;
    // 円の半径（縁の 1 texel は、外へ向けて薄くする）。
    let radius = half - 1.0;
    let pixels = (0..DOT_TEXTURE * DOT_TEXTURE)
        .map(|k| {
            let x = (k % DOT_TEXTURE) as f32 + 0.5 - half;
            let y = (k / DOT_TEXTURE) as f32 + 0.5 - half;
            let alpha = (radius + 0.5 - x.hypot(y)).clamp(0.0, 1.0);
            Color32::from_white_alpha((alpha * 255.0).round() as u8)
        })
        .collect();
    egui::ColorImage::new([DOT_TEXTURE; 2], pixels)
}

/// 散布図の点の円の字（初めの 1 度だけ作り、egui の memory に置く）。
fn dot_texture(ctx: &egui::Context) -> egui::TextureId {
    let id = egui::Id::unique("scatter-dot");
    if let Some(texture) = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture.id();
    }
    let texture = ctx.load_texture("scatter-dot", dot_image(), egui::TextureOptions::LINEAR);
    let at = texture.id();
    ctx.data_mut(|d| d.insert_temp(id, texture));
    at
}

/// 散布図の点の網の目: 点（画面の上の中心・半径・色）ごとに、円の字（`texture`）を貼った四角（頂点 4・index 6）を、渡した順に足す
/// （後の点が上に描かれる）。四角は、字の円が点の半径に合う大きさ。
fn dot_mesh(
    texture: egui::TextureId,
    dots: impl IntoIterator<Item = (Pos2, f32, Color32)>,
) -> egui::Mesh {
    let dots = dots.into_iter();
    let mut mesh = egui::Mesh::with_texture(texture);
    let (count, _) = dots.size_hint();
    mesh.reserve_vertices(4 * count);
    mesh.reserve_triangles(2 * count);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    // 字の一辺の半分と、字の円の半径の比。
    let scale = DOT_TEXTURE as f32 / (DOT_TEXTURE as f32 - 2.0);
    for (at, radius, color) in dots {
        let side = 2.0 * radius * scale;
        mesh.add_rect_with_uv(Rect::from_center_size(at, vec2(side, side)), uv, color);
    }
    mesh
}

/// 点に指を乗せた時の枠（その点の中身。`used` は図に使っている列。[`hover_lines`]）。図の端では、内に収まる側に出す。
/// 散布図と空間で同じ物。
pub(crate) fn tooltip(
    painter: &egui::Painter,
    frame: Rect,
    at: Pos2,
    view: &View,
    i: usize,
    used: &[usize],
) {
    let lines = hover_lines(view, i, used);
    let margin = vec2(8.0, 6.0);
    let font = FontId::proportional(12.0);
    // 解説の行だけが長くなりうる（200 字まで許す）。ほかの行の幅で折り返し、それが枚より
    // 広ければ、枚の幅で折り返す（吹き出しが枚の外に出ない）。
    let plain = lines
        .iter()
        .map(|(_, line)| {
            painter
                .layout_no_wrap(line.clone(), font.clone(), FG)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let mut job = hover_job(
        &lines,
        |column| view.note(column, i),
        hover_wrap(plain, frame.width() - margin.x * 2.0 - 8.0),
    );
    // 行が枚の高さに入り切らなければ、入る所までで切る（終わりに「…」。全部は、点を選んだ時の右の盤に出る）。
    let row = painter.fonts_mut(|fonts| fonts.row_height(&font));
    job.wrap.max_rows = hover_rows(frame.height() - margin.y * 2.0 - 8.0, row);
    let galley = painter.layout_job(job);
    let size = galley.size() + margin * 2.0;
    let anchor = if at.x + 18.0 + size.x > frame.right() {
        Align2::RIGHT_BOTTOM.anchor_size(at + vec2(-18.0, -16.0), size)
    } else {
        Align2::LEFT_BOTTOM.anchor_size(at + vec2(18.0, -16.0), size)
    };
    // 上にはみ出す時は、下へずらす。左へ返して左にはみ出す時（枚より広い吹き出し。日本語は字が広い）は、右へずらす。
    let rect = anchor.translate(vec2(
        (frame.left() + 4.0 - anchor.left()).max(0.0),
        (frame.top() + 4.0 - anchor.top()).max(0.0),
    ));
    painter.rect(
        rect,
        5.0,
        CARD,
        Stroke::new(1.0, ACCENT),
        egui::StrokeKind::Outside,
    );
    painter.galley(rect.min + margin, galley, FG);
}

/// 吹き出しの折り返しの幅の下限（解説が、短い行に合わせて細く折れすぎない）。
const HOVER_WRAP_MIN: f32 = 240.0;

/// 吹き出しの折り返しの幅: ほかの行のいちばん長い幅（`plain`。[`HOVER_WRAP_MIN`] より狭ければ、それ）。枚の内の幅（`room`）より
/// 広ければ、枚の内の幅（それも下限より狭くはしない）。
fn hover_wrap(plain: f32, room: f32) -> f32 {
    plain.max(HOVER_WRAP_MIN).min(room.max(HOVER_WRAP_MIN))
}

/// 高さ `room` に入る、高さ `row` の行の数（少なくとも 1 行）。
fn hover_rows(room: f32, row: f32) -> usize {
    ((room / row) as usize).max(1)
}

/// 点の吹き出しの行（その行の列と、`名: 値` の字）: 隠していない列のうち、時刻・名の列（役で見る。番号のような整数の名も）と、図に
/// 使っている列 `used` を、frame の並びで（図に使っていない量の列は出さない。全部は、点を選んだ時の右の盤に出る）。名や値に改行が
/// 在っても、1 つの列の組のまま。
fn hover_lines(view: &View, i: usize, used: &[usize]) -> Vec<(usize, String)> {
    view.choices()
        .into_iter()
        .filter(|c| used.contains(c) || view.fields()[*c].role != Role::Measure)
        .map(|c| {
            let line = t_args(
                "point-hover-line",
                &[
                    ("name", i18n::label(view, c).into()),
                    ("value", i18n::field(view, c, i).into()),
                ],
            );
            (c, line)
        })
        .collect()
}

/// 値の解説の 1 行: データソースの書いた解説か、解説の付く列で解説の無い値の「解説なし」。どちらも薄字で出す
/// （押せない字。0.36.1 までは解説を青で出していて、link に見えた）。
pub(crate) fn note_line(note: Option<&ValueNote>) -> String {
    note.and_then(|note| i18n::pick_prose(&note.text))
        .unwrap_or_else(|| t("note-none"))
}

/// 点の吹き出しの字の組み: 吹き出しの行（[`hover_lines`]）の、解説の付く列の行の後に、その値の解説を `└ <解説>`（薄字）で入れる
/// （[`note_line`]）。`note` は、列の番号から解説を引く（解説の付かない列・値の無い点は無く、行を足さない）。字は `wrap` の幅で
/// 折り返す（[`hover_wrap`]）。
fn hover_job<'a>(
    lines: &[(usize, String)],
    note: impl Fn(usize) -> Option<Option<&'a ValueNote>>,
    wrap: f32,
) -> egui::text::LayoutJob {
    let font = FontId::proportional(12.0);
    let format = |color: Color32| egui::TextFormat::simple(font.clone(), color);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap;
    for (n, (column, line)) in lines.iter().enumerate() {
        if n > 0 {
            job.append("\n", 0.0, format(FG));
        }
        job.append(line, 0.0, format(FG));
        if let Some(note) = note(*column) {
            job.append(&format!("\n└ {}", note_line(note)), 0.0, format(MUTE));
        }
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 大きさの凡例の注は_足さない欄と空間の遠近だけ() {
        assert_eq!(
            size_notes(Screen::Scatter, Some(&Agg::Max)),
            ["点の中の最大（足した値ではない）"]
        );
        assert_eq!(
            size_notes(Screen::Space, Some(&Agg::Min)),
            ["点の中の最小（足した値ではない）", "遠い点ほど小さく描く"]
        );
        assert_eq!(
            size_notes(Screen::Space, Some(&Agg::Sum)),
            ["遠い点ほど小さく描く"]
        );
        assert!(size_notes(Screen::Scatter, Some(&Agg::Sum)).is_empty());
        assert!(size_notes(Screen::Scatter, None).is_empty());
    }

    use heptascope_core::Answer;

    /// 行が 1 つの答え（散布図の目盛りは、欄の種類と見えている幅だけで決まる）。
    fn view() -> View {
        let body = serde_json::json!({
            "asOf": null, "from": "2026-10-28T12:34:56Z", "to": "2026-11-28T12:34:56Z",
            "truncated": false, "truncatedBy": null,
            "sessions": ["se.1"], "models": ["m"], "roles": ["se"], "keys": ["t-1"], "agents": ["main"],
            "rows": {
                "t": ["2026-11-01T00:00:00Z"], "session": [0], "model": [0], "role": [0], "key": [0], "agent": [0],
                "costMicroUsd": [1000], "inputTokens": [0], "outputTokens": [10], "cacheReadTokens": [0],
                "cacheWriteTokens": [0], "cacheReadCostMicroUsd": [0], "cacheWriteCostMicroUsd": [0], "outputCostMicroUsd": [0], "inputCostMicroUsd": [0], "apiRequestCount": [1], "peakTotalInputTokens": [100]
            }
        });
        View::from_frame(&heptascope_core::usage_frame(
            &serde_json::from_value::<Answer>(body).unwrap(),
        ))
    }

    /// 刻みを知らない目盛り（字の細かさは、ふだんの書き方）。
    fn mark(value: f64) -> egui_plot::GridMark {
        egui_plot::GridMark {
            value,
            step_size: f64::NAN,
        }
    }

    fn input(lo: f64, hi: f64) -> egui_plot::GridInput {
        egui_plot::GridInput {
            bounds: (lo, hi),
            base_step_size: (hi - lo) / 100.0,
        }
    }

    #[test]
    fn 散布図の_log_の軸は_view_の目盛りを使い_字は_1_2_5_倍だけ() {
        let view = view();
        let (lo, hi) = (-3.0, 1.5);
        let marks = grid(&view, view.axis("cost"), input(lo, hi), LABEL_SPACING[1]);
        let want = view.marks("cost", lo, hi).unwrap();
        assert_eq!(
            marks
                .iter()
                .map(|m| (m.value, m.step_size))
                .collect::<Vec<_>>(),
            want.iter().map(|m| (m.value, m.step)).collect::<Vec<_>>()
        );
        let range = lo..=hi;
        assert_eq!(label(&view, view.axis("cost"), mark(0.0), &range), "$1");
        assert_eq!(
            label(&view, view.axis("cost"), mark(5f64.log10()), &range),
            "$5"
        );
        assert_eq!(
            label(&view, view.axis("cost"), mark(3f64.log10()), &range),
            ""
        );
    }

    #[test]
    fn 散布図の狭い_log_の幅は_図の既定の刻みで_字はいつも書く() {
        let view = view();
        // 図の既定の刻み（egui_plot の 10 の刻み）の所と、散布図の目盛りの所。
        let theirs = |lo: f64, hi: f64| -> Vec<f64> {
            egui_plot::log_grid_spacer(10)(input(lo, hi))
                .iter()
                .map(|m| m.value)
                .collect()
        };
        let ours = |dim: &str, lo: f64, hi: f64| -> Vec<f64> {
            grid(&view, view.axis(dim), input(lo, hi), LABEL_SPACING[1])
                .iter()
                .map(|m| m.value)
                .collect()
        };
        // 2 倍から 2.5 倍の幅（字の出る所が 1 つ）は、log の欄でも図に任せる。
        assert_eq!(ours("apiRequestCount", 0.30, 0.40), theirs(0.30, 0.40));
        let range = 0.30..=0.40;
        assert!(!label(&view, view.axis("apiRequestCount"), mark(0.35), &range).is_empty());
        assert_eq!(
            label(
                &view,
                view.axis("peakTotalInputTokens"),
                mark(25_000.0),
                &(0.0..=200_000.0)
            ),
            "25k"
        );
        // 等間隔の金額を $1.00〜$1.10 に寄せた時: 刻み 0.01 の目盛りの字は、刻みまで書く（みな「$1」にならない）。
        let linear = view.axis(("cost", Spacing::Linear));
        let fine = egui_plot::GridMark {
            value: 1.01,
            step_size: 0.01,
        };
        assert_eq!(label(&view, linear, fine, &(1.0..=1.1)), "$1.01");
    }

    #[test]
    fn 散布図の等間隔の軸は_字の間が限りより広いいちばん細かい_1_2_5_の刻みだけに目盛りを置く() {
        let view = view();
        // 0〜200k を 1000 点で見る（1 点 200）。横（80 点）は 80 × 200 = 16k 以上 → 20k、縦（30 点）は 6k 以上 → 10k。
        let input = || egui_plot::GridInput {
            bounds: (0.0, 200_000.0),
            base_step_size: 200.0 * f64::from(GRID_MIN),
        };
        for (min, step) in [(LABEL_SPACING[0], 20_000.0), (LABEL_SPACING[1], 10_000.0)] {
            let marks = grid(&view, view.axis("peakTotalInputTokens"), input(), min);
            let values: Vec<f64> = marks.iter().map(|m| m.value).collect();
            let want: Vec<f64> = (0..=(200_000.0 / step) as i32)
                .map(|n| f64::from(n) * step)
                .collect();
            assert_eq!(values, want, "{min}");
            // 10 倍の刻みの所だけ、太い線（字の細かさは、どちらでも書き分けられる）。
            assert!(
                marks
                    .iter()
                    .all(|m| m.step_size == step || m.step_size == step * 10.0)
            );
            assert_eq!(even_tick(200.0, min), step);
        }
        // 「1 マス」の字は、その刻み（金額は $ の形）。
        let range = view.range("peakTotalInputTokens");
        assert_eq!(
            unit(
                &view,
                view.axis("peakTotalInputTokens"),
                range.0,
                range.1,
                Some(20_000.0)
            )
            .as_deref(),
            Some("20k")
        );
        let money = view.axis(("cost", Spacing::Linear));
        assert_eq!(
            unit(&view, money, 0.0, 3.0, Some(0.5)).as_deref(),
            Some("$0.5")
        );
    }

    #[test]
    fn 一マスの字は_log_は_1_桁以上で_10_倍_時刻は暦の刻み_カテゴリは無い() {
        let view = view();
        assert_eq!(
            unit(&view, view.axis("cost"), -3.0, 1.0, None).as_deref(),
            Some("10 倍")
        );
        // 1 桁より狭い幅は書かない。
        assert_eq!(unit(&view, view.axis("cost"), 0.0, 0.8, None), None);
        let day = 24.0 * 3600.0;
        for (days, text) in [
            (1.0 / 48.0, "10 分"),
            (1.0 / 24.0, "1 時間"),
            (2.0 / 24.0, "1 時間"),
            (2.0, "6 時間"),
            (10.0, "1 日"),
            (60.0, "1 週"),
            (400.0, "1 か月"),
        ] {
            assert_eq!(
                unit(
                    &view,
                    view.axis("time"),
                    1_793_491_200.0,
                    1_793_491_200.0 + days * day,
                    None
                )
                .as_deref(),
                Some(text),
                "{days} 日"
            );
        }
        assert_eq!(unit(&view, view.axis("model"), -0.5, 0.5, None), None);
        assert_eq!(
            axis_name("横", &i18n::label(&view, "model"), None, false),
            "横: モデル"
        );
        // カテゴリの軸は、ずらしの注（「1 マス」の字は無い）。
        assert_eq!(
            axis_name("横", &i18n::label(&view, "model"), None, true),
            "横: モデル（ずらして表示）"
        );
        assert_eq!(
            axis_name(
                "縦",
                &i18n::label(&view, "outputTokens"),
                Some("10 倍".to_owned()),
                false
            ),
            "縦: 出力トークン　1 マス = 10 倍"
        );
    }

    #[test]
    fn 比の線の字と_潰れの比の字() {
        assert_eq!(
            [-3, -1, 0, 1, 2].map(ratio_text),
            ["× 1/1000", "× 1/10", "1 : 1", "× 10", "× 100"]
        );
        // 分母は頭の 1 桁に切り上げる（1/435 → 1/500・1/909 → 1/1000）。ちょうどの数は替えない。
        assert_eq!(fraction(1.0 / 500.0), "1/500");
        assert_eq!(fraction(0.0023), "1/500");
        assert_eq!(fraction(0.0011), "1/1000");
        assert_eq!(fraction(0.04), "1/30");
        // 潰れの限り（1/20 より狭い）の 1/23 を「1/20」と書かない。
        assert_eq!(fraction(1.0 / 23.0), "1/30");
    }

    /// 吹き出しの字の組み（折り返さない幅）と、その字。
    fn hovered(view: &View, used: &[usize]) -> String {
        hover_job(
            &hover_lines(view, 0, used),
            |column| view.note(column, 0),
            10_000.0,
        )
        .text
    }

    /// 試験の、解説の付く列の番号。
    const EXPLAINED: usize = 7;

    /// 解説の付く列（[`EXPLAINED`]）の値の解説が `note` の時の、列から解説を引く関数。
    fn noted<'a>(note: Option<&'a ValueNote>) -> impl Fn(usize) -> Option<Option<&'a ValueNote>> {
        move |column| (column == EXPLAINED).then_some(note)
    }

    /// 日本語の解説 `text`（link は無い）。
    fn note(text: &str) -> ValueNote {
        ValueNote {
            text: Text {
                ja: Some(text.to_owned()),
                en: None,
            },
            link: None,
        }
    }

    /// 吹き出しの行: 字を改行で分け、`at` 行目を解説の付く列（[`EXPLAINED`]）の行にする。
    fn tagged(text: &str, at: usize) -> Vec<(usize, String)> {
        text.split('\n')
            .enumerate()
            .map(|(n, line)| (if n == at { EXPLAINED } else { 0 }, line.to_owned()))
            .collect()
    }

    #[test]
    fn 吹き出しは_2_行目の下に解説の行を足し_解説の付かない列なら足さない() {
        crate::i18n::set(Lang::Ja);
        let text = "時刻\nモデル ・ main\nセッション ・ 役割\n金額";
        let lines_of = tagged(text, 1);
        let main = note("セッションの本体の会話。");
        let lines = |job: &egui::text::LayoutJob| {
            job.text.split('\n').map(str::to_owned).collect::<Vec<_>>()
        };
        let color_of = |job: &egui::text::LayoutJob, needle: &str| {
            let start = job.text.find(needle).unwrap();
            job.sections
                .iter()
                .find(|s| s.byte_range.contains(&egui::epaint::text::ByteIndex(start)))
                .unwrap()
                .format
                .color
        };
        // 解説が在る名: 2 行目の下に「└ 解説」（薄字。押せない字を link の色にしない）。
        let job = hover_job(&lines_of, noted(Some(&main)), 1000.0);
        assert_eq!(
            lines(&job),
            [
                "時刻",
                "モデル ・ main",
                "└ セッションの本体の会話。",
                "セッション ・ 役割",
                "金額"
            ]
        );
        assert_eq!(color_of(&job, "└ セッション"), MUTE);
        assert_eq!(color_of(&job, "金額"), FG);
        // 解説の無い値: 「└ 解説なし」（薄字）。
        let job = hover_job(&lines_of, noted(None), 1000.0);
        assert_eq!(lines(&job)[2], "└ 解説なし");
        assert_eq!(color_of(&job, "└ 解説"), MUTE);
        // 解説の付かない列・値の無い点: 行を足さない。
        assert_eq!(hover_job(&lines_of, |_| None, 1000.0).text, text);
    }

    #[test]
    fn link_の字は_字の色を白に固定した見た目でも_link_の色で_色を名指さない字は白() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let style = ctx.global_style();
        let color = |text: RichText| {
            egui::WidgetText::from(text)
                .into_layout_job(&style, egui::FontSelection::Default, egui::Align::Min)
                .sections[0]
                .format
                .color
        };
        assert_eq!(color(link_text("詳しく ↗")), LINK);
        // 色を名指さない字は、字の色の固定で白になる（egui の Link に渡すと、link も白い字になり、押せない字と見分けられない）。
        assert_eq!(color(RichText::new("詳しく ↗").size(11.5)), FG);
        // 押せない補いの字（値の解説・host）は薄字で、link の色と違う。
        assert_eq!(color(mute("解説")), MUTE);
        assert_ne!(MUTE, LINK);
        // 指を乗せた時の下線も link の色。
        assert_eq!(style.visuals.hyperlink_color, LINK);
    }

    #[test]
    fn 吹き出しは_時刻と名の列と_図に使っている量の列を_frame_の並びで_名と値の_1_行ずつ出す() {
        crate::i18n::set(Lang::Ja);
        let frame = serde_json::json!({
            "protocol": "heptascope/1", "source": {"name": "s"},
            "from": "2026-12-01T00:00:00Z", "to": "2026-12-02T00:00:00Z",
            "fields": [
                {"name": "host", "type": "string", "role": "dimension",
                 "label": {"ja": "ホスト", "en": "Host"}},
                {"name": "hostId", "type": "string", "role": "dimension", "key": true, "hidden": true},
                {"name": "latency", "type": "number", "role": "measure"},
                {"name": "time", "type": "datetime", "role": "time"},
                {"name": "size", "type": "number", "role": "measure"},
                {"name": "run", "type": "integer", "role": "dimension"}
            ],
            "values": [["a"], ["1"], [12.0], ["2026-12-01T03:00:00Z"], [5.0], [42]]
        });
        let view = View::from_frame(&Frame::parse(&frame.to_string()).unwrap());
        let names = |used: &[usize]| {
            hover_lines(&view, 0, used)
                .into_iter()
                .map(|(c, _)| view.fields()[c].name.clone())
                .collect::<Vec<_>>()
        };
        // 整数の名の列（番号）も、図に使っていなくても出る。
        assert_eq!(names(&[]), ["host", "time", "run"]);
        assert_eq!(names(&[2]), ["host", "latency", "time", "run"]);
        assert_eq!(hover_lines(&view, 0, &[2])[0].1, "ホスト: a");
        assert_eq!(hover_lines(&view, 0, &[2])[1].1, "latency: 12");
    }

    #[test]
    fn 使用量の_frame_の吹き出しも_同じ形で_行は_名の_6_つと時刻と_図に使った数だけ() {
        crate::i18n::set(Lang::Ja);
        let view = view();
        let used = ["time", "cost", "model", "outputTokens"].map(|id| view.index(id).unwrap());
        let text = hovered(&view, &used);
        let names: Vec<&str> = text
            .split('\n')
            .map(|line| line.split(": ").next().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "時刻",
                "モデル",
                "役割",
                "課題",
                "圧縮の窓",
                "セッション",
                "agent type",
                "金額 (USD)",
                "出力トークン"
            ]
        );
    }

    #[test]
    fn 使用量の形で_どの列の解説も_吹き出しのその列の行の下に出る() {
        crate::i18n::set(Lang::Ja);
        let body = serde_json::json!({
            "protocol": "heptascope/1", "source": {"name": "s"},
            "from": "2026-12-01T00:00:00Z", "to": "2026-12-02T00:00:00Z",
            "fields": [
                {"name": "model", "type": "string", "role": "dimension",
                 "valueNotes": {"items": {"m": {"text": {"ja": "速い方。"}}}}},
                {"name": "agent", "type": "string", "role": "dimension",
                 "valueNotes": {"items": {"main": {"text": {"ja": "本体の会話。"}}}}}
            ],
            "values": [["m"], ["main"]]
        });
        let view = View::from_frame(&Frame::parse(&body.to_string()).unwrap());
        assert_eq!(
            hovered(&view, &[]),
            "model: m\n└ 速い方。\nagent: main\n└ 本体の会話。"
        );
    }

    #[test]
    fn 枚の高さに入る行の数だけ出す() {
        assert_eq!(hover_rows(100.0, 14.0), 7);
        // 枚が 1 行より低くても、1 行は出す。
        assert_eq!(hover_rows(5.0, 14.0), 1);
        assert_eq!(hover_rows(-3.0, 14.0), 1);
    }

    #[test]
    fn 値に改行のある列が在っても_解説の行は_その列の行の後に付く() {
        crate::i18n::set(Lang::Ja);
        let frame = serde_json::json!({
            "protocol": "heptascope/1", "source": {"name": "s"},
            "from": "2026-12-01T00:00:00Z", "to": "2026-12-02T00:00:00Z",
            "fields": [
                {"name": "note", "type": "string", "role": "dimension"},
                {"name": "lane", "type": "string", "role": "dimension",
                 "valueNotes": {"items": {"main": {"text": {"ja": "セッションの本体の会話。"}}}}},
                {"name": "minutes", "type": "number", "role": "measure"}
            ],
            "values": [["a\nb"], ["main"], [5.0]]
        });
        let view = View::from_frame(&Frame::parse(&frame.to_string()).unwrap());
        let text = hovered(&view, &[2]);
        let lines: Vec<&str> = text.split('\n').collect();
        let at = lines
            .iter()
            .position(|l| l.starts_with("└ "))
            .expect("解説の行");
        assert_eq!(lines[at - 1], "lane: main", "{lines:?}");
        assert_eq!(lines[at + 1], "minutes: 5", "{lines:?}");
    }

    #[test]
    fn 吹き出しの折り返しの幅は_ほかの行の幅か下限で_枚の内に収める() {
        assert_eq!(hover_wrap(300.0, 1000.0), 300.0);
        assert_eq!(hover_wrap(100.0, 1000.0), HOVER_WRAP_MIN);
        assert_eq!(hover_wrap(300.0, 260.0), 260.0);
        // 枚が下限より狭くても、下限より細くは折らない（字が 1 字ずつに崩れない）。
        assert_eq!(hover_wrap(300.0, 100.0), HOVER_WRAP_MIN);
    }

    #[test]
    fn 長い解説は_折り返しの幅で折り返し_吹き出しの幅を広げない() {
        crate::i18n::set(Lang::Ja);
        let ctx = egui::Context::default();
        // font を支度する 1 枚を回す（出た絵の差分は使わないので、片付けてから捨てる）。
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let long = note(&"A long summary ".repeat(12));
        let wrap = 260.0;
        let galley = ctx.fonts_mut(|f| {
            f.layout_job(hover_job(
                &tagged("time\nmodel ・ main\nsession", 1),
                noted(Some(&long)),
                wrap,
            ))
        });
        assert!(galley.size().x <= wrap + 0.5, "{:?}", galley.size());
        // 解説の行が折り返して、行が増えた（3 行 + 解説の 2 行以上）。
        assert!(galley.rows.len() >= 5, "{}", galley.rows.len());
    }

    #[test]
    fn 手引きのページの店の売り上げは_1_点の行に_隠した店の_id_を店の名で出す() {
        crate::i18n::set(Lang::Ja);
        let page = include_str!("../../../docs/src/sources.md");
        let section = &page[page.find("## 例: 店の売り上げ").unwrap()..];
        let (_, body) = section.split_once("```json\n").unwrap();
        let (body, _) = body.split_once("```").unwrap();
        let line = point_unit(&View::from_frame(&Frame::parse(body).unwrap()));
        assert!(line.contains("地域・店 "), "{line}");
        assert!(
            include_str!("../../../docs/src/ui.md").contains(&line),
            "画面のページの字と同じ: {line}"
        );
    }

    /// 散布図の点 1 つが、egui-wgpu の buffer に使う byte（四角 1 つの頂点 4 つと index 6 つ）。
    const DOT_BYTES: usize =
        4 * std::mem::size_of::<egui::epaint::Vertex>() + 6 * std::mem::size_of::<u32>();

    #[test]
    fn 散布図の点の網の目は_点ごとに頂点_4_つと_index_6_つで_1_点_104_byte() {
        assert_eq!(DOT_BYTES, 104);
        let texture = egui::TextureId::Managed(7);
        let dots = [
            (pos2(10.0, 20.0), 2.5, Color32::RED),
            (pos2(30.0, 40.0), 15.5, Color32::BLUE),
            (pos2(50.0, 60.0), 4.0, Color32::GREEN),
        ];
        let mesh = dot_mesh(texture, dots);
        assert_eq!(mesh.texture_id, texture);
        assert_eq!(mesh.vertices.len(), 4 * dots.len());
        assert_eq!(mesh.indices.len(), 6 * dots.len());
        assert_eq!(
            mesh.vertices.len() * std::mem::size_of::<egui::epaint::Vertex>()
                + mesh.indices.len() * std::mem::size_of::<u32>(),
            DOT_BYTES * dots.len()
        );
        // 渡した順に足す（後の点が上）。四角は、点の中心に置き、字の円が点の半径に合う大きさ（字の縁の 1 texel の分だけ大きい）。
        for (k, (at, radius, color)) in dots.into_iter().enumerate() {
            let corners = &mesh.vertices[4 * k..4 * k + 4];
            assert!(corners.iter().all(|v| v.color == color));
            let (lo, hi) = (corners[0].pos, corners[3].pos);
            let center = pos2((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
            assert!(center.distance(at) < 1e-4, "{center:?}");
            let side = hi.x - lo.x;
            assert!((side - 2.0 * radius * 32.0 / 30.0).abs() < 1e-4, "{side}");
        }
        let none: Vec<(Pos2, f32, Color32)> = Vec::new();
        assert_eq!(dot_mesh(texture, none).vertices.len(), 0);
    }

    #[test]
    fn 散布図の点の字は_中が白く塗られ_縁の外は透ける() {
        let image = dot_image();
        assert_eq!(image.size, [32, 32]);
        let at = |x: usize, y: usize| image.pixels[y * 32 + x];
        assert_eq!(at(16, 16), Color32::WHITE);
        assert_eq!(at(0, 0), Color32::TRANSPARENT);
        // 縁の 1 texel は、白と透けの間。
        let edge = at(16, 1).a();
        assert!((1..255).contains(&edge), "{edge}");
    }

    #[test]
    fn 散布図の点の上限まで_少しずつ増やしても_buffer_の容量は_wgpu_の限りを越えない() {
        // egui-wgpu 0.37.0 の renderer.rs の 1018〜1022 行（index）と 1063〜1068 行（頂点）の広げ方: 足りなければ、
        // 「前の容量の 2 倍」と「要る大きさ」の大きい方。初めの容量は、頂点 1024 個と index 3072 個（465〜468 行）。
        // egui-wgpu を上げたら、ここの写しも見直す。
        fn grow(capacity: u64, required: u64) -> u64 {
            if capacity < required {
                (capacity * 2).max(required)
            } else {
                capacity
            }
        }
        // wgpu の既定の buffer の限り（max_buffer_size）。
        const LIMIT: u64 = 256 * 1024 * 1024;
        let vertex = std::mem::size_of::<egui::epaint::Vertex>() as u64;
        let index = std::mem::size_of::<u32>() as u64;
        // 点のほかの部品（軸・字・表・帯）の頂点と index（多めに見る）。
        let (other_vertices, other_indices) = (100_000_u64, 150_000_u64);
        let (mut vertices, mut indices) = (vertex * 1024, index * 1024 * 3);
        // 続きを読むたびに点が増える形: 0 点から上限まで 1,000 点ずつ。
        for points in (0..=SCATTER_DOTS_MAX as u64).step_by(1_000) {
            vertices = grow(vertices, vertex * (4 * points + other_vertices));
            indices = grow(indices, index * (6 * points + other_indices));
            assert!(vertices <= LIMIT, "{points} 点で頂点の容量 {vertices}");
            assert!(indices <= LIMIT, "{points} 点で index の容量 {indices}");
        }
        // 広げの後の容量は、要る大きさの 2 倍を越えない。上限の点では、その 2 倍も限りの内に収まる（どんな増え方でも越えない）。
        // 上限を 170 万点にすると、2 倍が限りを越えうる（上限に意味がある）。
        let doubled = |points: u64| 2 * vertex * (4 * points + other_vertices);
        assert!(doubled(SCATTER_DOTS_MAX as u64) <= LIMIT);
        assert!(doubled(1_700_000) > LIMIT);
    }

    #[test]
    fn 散布図の描く点が上限を越えたら_描かずに_0_点とし_知らせの帯に訳を出す() {
        crate::i18n::set(Lang::Ja);
        assert_eq!(SCATTER_DOTS_MAX, 1_500_000);
        let within = Plotted::of(SCATTER_DOTS_MAX);
        assert_eq!((within.drawn(), within.notice()), (SCATTER_DOTS_MAX, None));
        let over = Plotted::of(SCATTER_DOTS_MAX + 1);
        assert_eq!(over.drawn(), 0);
        assert_eq!(
            over.notice().as_deref(),
            Some(
                "散布図は 150 万点までを描きます（今は 1500001 点）。絞るか寄せるか、空間で見ると描けます。"
            )
        );
        assert_eq!(Plotted::default().drawn(), 0);
    }

    /// 行の無い使用量の答え（期間は、入口が初めに聞く 31 日）。
    fn empty() -> Frame {
        let body = serde_json::json!({
            "asOf": null, "from": "2026-10-28T12:34:56Z", "to": "2026-11-28T12:34:56Z",
            "truncated": false, "truncatedBy": null,
            "sessions": [], "models": [], "roles": [], "keys": [], "agents": [],
            "rows": {
                "t": [], "session": [], "model": [], "role": [], "key": [], "agent": [],
                "costMicroUsd": [], "inputTokens": [], "outputTokens": [], "cacheReadTokens": [],
                "cacheWriteTokens": [], "cacheReadCostMicroUsd": [], "cacheWriteCostMicroUsd": [], "outputCostMicroUsd": [], "inputCostMicroUsd": [], "apiRequestCount": [], "peakTotalInputTokens": []
            }
        });
        heptascope_core::usage_frame(&serde_json::from_value::<Answer>(body).unwrap())
    }

    #[test]
    fn 散布図の上限越えの後_空の答えかデータソースの替えで_帯の訳と_data_drawn_が消える() {
        crate::i18n::set(Lang::Ja);
        // 今の時刻（2026-11-28T12:34:56.789Z）。
        const NOW: i64 = 1_795_869_296_789;
        for before in [Plotted::Refused(SCATTER_DOTS_MAX + 1), Plotted::Drawn(5)] {
            // 行の無い答え: 散布図の pane は描かれない（中央に「行がありません」）。
            // データソースは一覧が届いてから決める（1 つだけなので、そのデータソース）。
            let mut app = App::new();
            app.sources_loaded(vec!["castlist"]);
            assert!(app.poll(NOW).is_some());
            app.scatter_plotted = before;
            app.loaded(&empty());
            assert_eq!(app.status().points, 0);
            assert_eq!(app.scatter_plotted, Plotted::default(), "{before:?}");
            assert_eq!(app.status().drawn, 0, "{before:?}");
            assert_eq!(app.scatter_plotted.notice(), None, "{before:?}");
            // データソースを替えた: 前の答えを捨てて読み直す。
            app.scatter_plotted = before;
            app.restart();
            assert_eq!(app.scatter_plotted, Plotted::default(), "{before:?}");
            assert_eq!(app.status().drawn, 0, "{before:?}");
        }
    }
}
