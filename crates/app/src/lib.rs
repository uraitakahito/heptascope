//! heptascope の画面（egui）。WebAssembly にして、server が配る。
//!
//! 画面の計算（行のまとめ・欄・写し）は芯（`heptascope-core`）に在る。ここは、描く所と、`/api/frame` を読む薄い層。
//! - [`state`]: 画面の状態のうち、描かない物（期間・画面・割り当て・選んだ点の鍵・初めの状態・次に読む問い・読めなかった訳・`data-` の欄に書く今の状態）。
//! - [`app`]: 画面（[`App`]）。HTTP を持たない: 読めた frame と読めなかった訳は、外から渡す（[`App::loaded`]・[`App::failed`]）。
//!   「今の時刻」も、外から渡す（[`App::poll`]）。
//! - `panes`: 中央の割り（散布図・空間・表の tab。egui_tiles）。
//! - `space`: 空間の画面（3D。軸の箱を egui の Painter で描き、目を回す・寄る・点を選ぶ）。点を描くのは、渡された描き手
//!   （[`Renderer`]）。渡されていなければ、点も Painter で描く。
//! - `form`: 点の形（段ごとの立体 4 つと、値の無い点の輪）の頂点・面・凡例の絵。
//! - `light`: 空間の点を、光を計算して描く描き手（段の並びと WGSL の shader。GPU で動かすのは wasm の時だけ）。
//! - `pace`: 描く速さを見て、軽い描き方に替える決め。
//! - `meter`: 描く速さの板（F・`fps=1`）に出す数（fps・1 コマの長さの真ん中・GPU と CPU の長さ）を数える。
//! - `strip`: 中央の下のタイムライン（期間を分けた棒の主の量・時の窓を引いて作る・動かす・端を動かす・再生）。
//! - `table`: 表の枚（点の一覧・並べ替え・行を押して選ぶ・絞りの字の欄。egui_table）。
//! - [`theme`]: 色と、egui の見た目の決まり。
//! - [`i18n`]: 画面の字（訳の file `locales/*.ftl` を Fluent で、鍵から引く）。
//! - `web`（wasm の時だけ）: ブラウザの入口。URL の `#` の引数から初めの状態を決め、`/api/frame` を読んで画面に渡し、
//!   今の状態を `document.body` の `data-` の欄に書く。
pub mod app;
mod form;
pub mod i18n;
#[cfg(any(test, target_arch = "wasm32"))]
mod light;
mod meter;
mod pace;
mod panes;
pub mod shown;
mod space;
pub mod state;
mod strip;
mod table;
pub mod theme;
#[cfg(target_arch = "wasm32")]
mod web;

pub use app::App;
pub use i18n::Lang;
pub use pace::Look;
pub use space::{Dots, EDGE, FILL, Renderer, Scene, Timing};
pub use state::{
    Aligned, Aligns, Chosen, EXTEND_MS, FULL_EVERY_MS, Failure, Listed, Listing, Period, Pinned,
    REFRESH_MS, ReadLimit, Refresh, Request, Rewrite, SETTLE_MS, Screen, Slots, SpaceSlots,
    Spacings, Start, Status, Step, Style, blank, cut_header, letters, query_text, read,
    read_sources, scale_id,
};

// 試験（tests/）が使う。
#[cfg(all(test, not(target_arch = "wasm32")))]
use egui_kittest as _;
