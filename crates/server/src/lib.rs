//! heptascope の server: 多次元のデータの可視化ツールの画面を配る所。
//!
//! 今あるのは: 設定（[`config`]）・アクセス制御の層（[`guard`]）・`/healthz`・画面を配るパス（`/` と、その script・style・wasm・tab の印。
//! `web.rs`）・画面と一緒に配る物の許しの文（`/licenses/<名>`。`licenses.rs`）と、API 2 つ:
//! `/api/frame`（データソースが返す受け渡しの frame（`heptascope/1`）の中継。画面が読む。`?source=<名>` が無ければ既定のデータソース。
//! 入口は `rows.rs`、聞く所は `sources.rs`）と、`/api/sources`（データソースの一覧。`sources.rs`）。
//! data は持たない（控えも cache も無い）。値の解説の文も持たない（データソースが frame に添えた物を、画面が出すだけ）。
pub mod config;
mod errors;
mod guard;
mod licenses;
#[cfg(feature = "openapi")]
pub mod openapi;
mod rows;
mod sources;
mod web;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tower_http::compression::CompressionLayer;

use crate::config::Settings;
pub use crate::licenses::{DEFAULT_DIR as DEFAULT_LICENSES_DIR, HTML_CSP as LICENSES_HTML_CSP};
pub use crate::rows::MAX_RANGE_DAYS;

/// 画面の応答に付ける Content-Security-Policy。script と style は、heptascope 自身が配る file だけを許す。
/// callboard の値に `'wasm-unsafe-eval'` を 1 つ足した物: 画面は WebAssembly で配るので、wasm を組んで動かすことだけを許す。
/// JavaScript の `eval`（`'unsafe-eval'`）と inline の script・style は許さない。
pub const CSP: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

/// 1 つの問い合わせにかけてよい長さ（`/api/frame` のほかのパス）。過ぎれば 503 `Unavailable` で返す。
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// `/api/frame` の 1 つの問い合わせにかけてよい長さ。データソースのページを辿るので、ほかのパスより長い。
/// データソースを読む全体にかけてよい長さ（[`SOURCE_BUDGET`]）より長くする（呼ぶ先を待つ長さは、自分の時間切れより短く）。
pub const ROWS_TIMEOUT: Duration = Duration::from_secs(20);

/// 本文の上限（axum の既定と同じ 2 MiB）。超えれば 413 `PayloadTooLarge` で返す。
pub const BODY_LIMIT: usize = 2 * 1024 * 1024;

/// 外のデータソースを読む全体（並んで待つ時間・つなぐ・答えを読み終えるまで）にかけてよい長さ。`/api/frame` の時間切れ
/// （[`ROWS_TIMEOUT`]）より短い。
pub const SOURCE_BUDGET: Duration = Duration::from_secs(15);

/// 外のデータソースの答えの本文の上限。読みながら数え、越えれば切って 502。container の memory（200 MiB）に余りを残すよう、
/// 小さめにする（review-33）。
pub const SOURCE_MAX_BYTES: usize = 4 * 1024 * 1024;

/// 外のデータソースのページを辿って継ぐ行の上限。届いたら、ページの境で止め、そこまでの行に切れた印（`truncatedBy: "pages"`）を付ける。
pub const SOURCE_MAX_ROWS: usize = 100_000;

/// 外のデータソースの 1 つの問いで辿るページの上限。届いたら、行の上限と同じに止める。
pub const SOURCE_MAX_PAGES: usize = 64;

/// 外のデータソースのページを継いだ本文の大きさの上限。次のページが上限（[`SOURCE_MAX_BYTES`]）いっぱいでも越えない時だけ、続きを読む。
/// 越えるなら、ページの境で止め、切れた印（`truncatedBy: "size"`）を付ける。memory の山を抑える大きさ（試験 `rows_memory` で測る。
/// 上げる時は測り直す）。継いだ答えは、流し終えるまで読む順を握るので、同時に持つのは 1 つ分。
/// 48 MiB は、使用量の 22 列の行（1 行 266 byte ほど）が、ここより先に行の上限（[`SOURCE_MAX_ROWS`]）に届く大きさ
/// （8 ページ・109,600 行・27.9 MiB）に、行の長いデータソースの余りを足した数。2026-12-12 に測った山は、
/// 上限いっぱい（12 ページ・47.6 MiB）まで継いだ時で 64.0 MiB、使用量の行で 42.3 MiB（試験の線は 150 MiB）。
/// 測ったのは server の memory だけで、画面の側（[`SOURCE_DRAIN`]・[`SOURCE_DRAIN_TOTAL`] の内に読み終えるか・WebAssembly の読みの重さ）は測っていない。
pub const SOURCE_MAX_JOINED: usize = 48 * 1024 * 1024;

/// 継いだ答えの本文を流す間の、進みの無い長さの限り（送り先が本文の切れ端を 1 つ受けるたびに数え直す。初めは継ぎ終えた時から数える）。
/// 過ぎれば、本文を誤りで終え（持っていたページを捨てる）、読む順を次の問いへ回す。頭だけ読んで止まった送り先が、外のデータソースへの
/// 問いを全て止め続けないため。並んで待つ問いの期限（[`SOURCE_BUDGET`]）より短くする（止まった送り先が切られるのを待って、まだ読める）。
/// 遅くても読み進む送り先は、全体の限り（[`SOURCE_DRAIN_TOTAL`]）まで切らない。
pub const SOURCE_DRAIN: Duration = Duration::from_secs(5);

/// 継いだ答えの本文を流す全体の限り（継ぎ終えた時から数える）。読み進んでいても、過ぎれば [`SOURCE_DRAIN`] と同じに本文を誤りで終える
/// （少しずつしか読まない送り先が、読む順を握り続けないため）。並んで待つ問いの期限（[`SOURCE_BUDGET`]）より長いので、遅い送り先が
/// 読む間に並んだ問いは、期限を過ぎて 503 になりうる（ほかの tab の読み・読み直し）。30 秒は、CPU で描くブラウザが描きの重い間に
/// 続きの本文（縮めて 2 MB ほど）を読み終える長さに合わせた。進みは切れ端ごとに数えるので、64 KiB を 5 秒より少し短い間ごとに読む
/// 送り先は、30 秒まで順を握れる（わざと遅く読む送り先にも渡す）。要るなら、進みを最低の速さ（毎秒 64 KiB など）で数える。
pub const SOURCE_DRAIN_TOTAL: Duration = Duration::from_secs(30);

/// 外のデータソースを読む順を、並んで待てる問いの数。これを超えた問いは、並ばせずに 503 で断る。
pub const SOURCE_MAX_WAITING: usize = 8;

/// アクセス制御の層と、中継のパスの上限の設定（既定は、それぞれの定数。試験は短く・小さくする）。
#[derive(Clone, Debug)]
pub struct Config {
    /// 1 つの問い合わせにかけてよい長さ（`/api/frame` のほかのパス。既定は [`REQUEST_TIMEOUT`]）。
    pub timeout: Duration,
    /// `/api/frame` の 1 つの問い合わせにかけてよい長さ（既定は [`ROWS_TIMEOUT`]）。
    pub rows_timeout: Duration,
    /// `/licenses/<名>` が読む folder（既定は [`DEFAULT_LICENSES_DIR`]。image の `/licenses`）。
    pub licenses_dir: PathBuf,
    /// 外のデータソースを読む全体にかけてよい長さ（並んで待つ時間も含む。既定は [`SOURCE_BUDGET`]）。
    pub source_budget: Duration,
    /// 外のデータソースの答えの本文の上限（既定は [`SOURCE_MAX_BYTES`]）。
    pub source_max_bytes: usize,
    /// 外のデータソースのページを辿って継ぐ行の上限（既定は [`SOURCE_MAX_ROWS`]）。
    pub source_max_rows: usize,
    /// 外のデータソースの 1 つの問いで辿るページの上限（既定は [`SOURCE_MAX_PAGES`]）。
    pub source_max_pages: usize,
    /// 外のデータソースのページを継いだ本文の大きさの上限（既定は [`SOURCE_MAX_JOINED`]）。
    pub source_max_joined: usize,
    /// 継いだ答えの本文を流す間の、進みの無い長さの限り（既定は [`SOURCE_DRAIN`]）。
    pub source_drain: Duration,
    /// 継いだ答えの本文を流す全体の限り（既定は [`SOURCE_DRAIN_TOTAL`]）。
    pub source_drain_total: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            timeout: REQUEST_TIMEOUT,
            rows_timeout: ROWS_TIMEOUT,
            licenses_dir: PathBuf::from(DEFAULT_LICENSES_DIR),
            source_budget: SOURCE_BUDGET,
            source_max_bytes: SOURCE_MAX_BYTES,
            source_max_rows: SOURCE_MAX_ROWS,
            source_max_pages: SOURCE_MAX_PAGES,
            source_max_joined: SOURCE_MAX_JOINED,
            source_drain: SOURCE_DRAIN,
            source_drain_total: SOURCE_DRAIN_TOTAL,
        }
    }
}

/// 動かす Router。
pub fn app(settings: &Settings) -> Router {
    app_with(settings, Config::default())
}

/// 動かす Router（アクセス制御の層と、中継のパスの上限の設定を渡す）。
pub fn app_with(settings: &Settings, config: Config) -> Router {
    let relay = Arc::new(rows::Relay::new(settings, &config));
    let timeouts = guard::Timeouts::new(config.timeout).path(rows::PATH, config.rows_timeout);
    let list_settings = Arc::new(settings.clone());
    let list_relay = relay.clone();
    let mut router = Router::new()
        .route(HEALTHZ_PATH, get(healthz))
        .route(rows::PATH, get(rows::frame))
        .route(
            sources::PATH,
            get(move || async move { sources::list(&list_settings, &list_relay.sources) }),
        );
    let licenses_dir = Arc::new(config.licenses_dir.clone());
    router =
        router.route(
            licenses::PATH,
            get(move |Path(name): Path<String>| async move {
                licenses::serve(&licenses_dir, &name).await
            }),
        );
    for (n, asset) in web::ASSETS.iter().enumerate() {
        router = router.route(
            asset.path,
            get(move |headers: HeaderMap| web::serve(n, headers)),
        );
    }
    router
        .with_state(relay)
        // 一番内に置く: パスの答え（画面の file・`/api/frame`・`/api/sources` など）だけを、
        // `Accept-Encoding: gzip` の問いに gzip で返す。
        // アクセス制御の層が断る答えは縮めない。`HEAD` の本文を捨てる層（guard）より内なので、`HEAD` の header は `GET` と同じ。
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(guard::limit))
        .layer(middleware::from_fn_with_state(timeouts, guard::timeout))
        .layer(middleware::from_fn(guard::guard))
        // 一番外に置く。guard が断った答えにも付く。
        .layer(middleware::from_fn(guard::stamp))
}

/// `/healthz` のパス。
pub(crate) const HEALTHZ_PATH: &str = "/healthz";

/// `/healthz` の答え。欄は字の順に並べる（答えの字を、前の `serde_json::json!` の object の時と変えないため）。
#[derive(serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub(crate) struct Health {
    /// 今の時刻（RFC 3339、UTC）。
    now: String,
    /// いつも `ok`。
    status: Status,
    /// heptascope のバージョン。
    version: &'static str,
    /// 埋め込んだ画面が、build した物（`built`）か、代わりの物（`placeholder`）か。
    #[cfg_attr(feature = "openapi", schema(value_type = String, example = "built"))]
    web: &'static str,
}

/// `/healthz` の `status`。
#[derive(serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    Ok,
}

/// heptascope 自身が生きているか。
///
/// 呼ぶ先（データソース）には依らない。
#[cfg_attr(feature = "openapi", utoipa::path(
    get,
    operation_id = "healthz",
    path = HEALTHZ_PATH,
    responses((status = 200, description = "生きている", body = Health)),
))]
async fn healthz() -> Response {
    let now = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let body = Health {
        now,
        status: Status::Ok,
        version: env!("CARGO_PKG_VERSION"),
        web: web::KIND,
    };
    (
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::to_string(&body).unwrap_or_default(),
    )
        .into_response()
}
