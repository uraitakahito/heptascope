//! ブラウザの入口（wasm の時だけ）。JavaScript（`boot.js`）が [`WebHandle`] を作り、canvas を渡して起こす。
//!
//! ここは薄い層: 初めの状態（期間・画面・欄の割り当て・データソース・点の種類）を URL の `#` の引数から決め、開いた時に `/api/sources`
//! を読んでデータソースの一覧を渡し（読めなければ、画面が求めた時（読み直し）に読み直す）、空間の点の GPU の描き手を画面に渡し、
//! 今の時刻を画面に渡し（再生は、その時刻の差で進む）、求められたら `/api/frame`（外のデータソースなら `?source=<名>` を、結びの
//! 既定でない表なら `&table=<名>` を、続きの問いなら `&next=<印>` を付けて）を読み、frame と答えの header `Heptascope-Cut`（heptascope の
//! server が自分の上限で止めた印）か、訳を、問いを出した時の読みの番号と一緒に画面に渡す（結びの表と続きの問いは、画面が 1 つずつ求める。
//! 古い番号の答えは画面が捨てる）。
//! 画面の今の状態は、`document.body` の `data-` の欄に書く（状態が変わった時だけ）。
//! 言語は、入口の `boot.js` が決めて `<html lang>` に書いた物を、起きた時に読む（決めは `boot.js` の 1 か所だけ）。
//! 画面で言語を替えたら、`<html lang>` を書き替える。
//! このブラウザに覚えるのは、自動の読み直しの間（[`REFRESH_KEY`]。起きた時に読んで画面に渡す）と、読む量（[`READ_KEY`]。同じ）と、
//! 上の帯の選び箱で選んだ言語（[`LANG_KEY`]。読むのは `boot.js`）と、見る人が選んだデータソースの名（[`SOURCE_KEY`]。起きた時に読んで
//! 画面に渡す）の 4 つだけ（localStorage）。書くのは、見る人が選んだ時だけ（[`App::take_refresh`]・[`App::take_read_limit`]・
//! [`App::take_lang`]・[`App::take_source`]。データソースは、覚えた名が前の名だった時に今の名に書き直すのも）。localStorage が使えなければ、覚えずに動く（console に
//! 警告 1 行）。データ（行）は覚えない。
//! 画面で条件（期間・図・欄・データソース・時の窓・絞り・言語など）を替えたら、落ち着いてから URL の `#` を今の条件に
//! 書き替える（[`Rewrite`]。読み直さない・戻るの履歴を増やさない）。読み込み直すと、その `#` を読んで同じ条件で開く。
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui_wgpu::{WgpuSetup, wgpu};
use heptascope_core::{Cut, Frame};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::i18n::{Lang, t};
use crate::light::{DEPTH_BITS, Light};
use crate::state::{
    Failure, Listing, ReadLimit, Refresh, Request, Rewrite, Status, Step, cut_header, read,
    read_sources,
};
use crate::{App, theme};

/// 画面を描いている間、次の読み直しの時を見るために、描き直す間。
const TICK: Duration = Duration::from_secs(5);

/// 自動の読み直しの間を覚える localStorage の key（値は [`Refresh::id`]）。
const REFRESH_KEY: &str = "heptascope-refresh";

/// 読む量を覚える localStorage の key（値は [`ReadLimit::id`]）。
const READ_KEY: &str = "heptascope-read";

/// 見る人が選んだデータソースの名を覚える localStorage の key（値はデータソースの名）。開いた時、入口の URL の `#source=` が無ければ
/// （か一覧に無ければ）、この名で開く。
const SOURCE_KEY: &str = "heptascope-source";

/// heptascope の server が自分の上限で止めた時だけ、`/api/frame` の答えに付ける header の名（値は本文の `truncatedBy` と同じ字）。
const CUT_HEADER: &str = "Heptascope-Cut";

/// 上の帯の選び箱で選んだ言語を覚える localStorage の key（値は [`Lang::id`]）。読むのは `boot.js`（同じ字。
/// `crates/app/tests/locales.rs` が照らす）。
const LANG_KEY: &str = "heptascope-lang";

/// 読んだ結果の置き場（読み終えた側が置き、描く側が取る）: 問いを出した時の読みの番号（[`App::serial`]）と、frame と header
/// `Heptascope-Cut` の訳か、読めなかった訳。問いは 1 つずつ出すので、置き場は 1 つ。
type Inbox = Arc<Mutex<Option<(u64, Result<(Frame, Option<Cut>), Failure>)>>>;

/// データソースの一覧の読みの結果の置き場（読めなければ `None` を置く）。
type SourcesInbox = Arc<Mutex<Option<Option<Listing>>>>;

/// JavaScript から起こす取っ手。
#[wasm_bindgen]
pub struct WebHandle {
    runner: eframe::WebRunner,
}

#[wasm_bindgen]
impl WebHandle {
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        // 誤りを、ブラウザの console に出す（2 度目の初めは、何もしない）。
        eframe::WebLogger::init(log::LevelFilter::Info).ok();
        Self {
            runner: eframe::WebRunner::new(),
        }
    }

    /// canvas に画面を出す。
    #[wasm_bindgen]
    pub async fn start(&self, canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        let returned = watch(&canvas)?;
        let mut options = eframe::WebOptions {
            depth_buffer: DEPTH_BITS,
            ..eframe::WebOptions::default()
        };
        // 描く速さの板の GPU の長さ: GPU が時刻を書く問い（timestamp-query）を持てば求める（WebGPU だけ。WebGL2 は持たない）。
        // 求めるだけで、時刻を書かせるのは板を開いている間だけ（[`crate::light`]）。
        if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
            let base = setup.device_descriptor.clone();
            setup.device_descriptor = Arc::new(move |adapter| {
                let mut descriptor = base(adapter);
                descriptor.required_features |=
                    adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
                descriptor
            });
        }
        self.runner
            .start(
                canvas,
                options,
                Box::new(move |cc| {
                    theme::apply(&cc.egui_ctx);
                    // eframe の wgpu は、描き手を取れなければ画面そのものを起こさない。だから wasm では、いつも在る
                    // （無ければ起こさない。点を Painter で描く道は、描き手の無い native の試験だけ）。
                    // 訳の字は、起こせない時に boot.js の「画面を起こせません: 」の後ろに出る。ブラウザの誤りの字と同じく
                    // 技術の字として英語で書き、言語では替えない（訳の file に入れない）。
                    let state = cc
                        .wgpu_render_state
                        .as_ref()
                        .ok_or("eframe did not provide a wgpu render state")?;
                    // WebGPU の GPU が落ちた（WebGL2 は [`watch`] が見る）。画面を閉じて手放した時（Destroyed）は、知らせない。
                    state.device.set_device_lost_callback(|reason, _| {
                        if reason != wgpu::DeviceLostReason::Destroyed {
                            lost();
                        }
                    });
                    Ok(Box::new(Shell {
                        app: App::starting(&hash())
                            .with_lang(lang())
                            .with_refresh(refresh())
                            .with_read_limit(read_limit())
                            .with_source_memory(remembered_source())
                            .with_renderer(Box::new(Light::new(state))),
                        returned,
                        ..Shell::default()
                    }))
                }),
            )
            .await
    }
}

/// ブラウザの知らせを聞く: canvas の WebGL2 の GPU が落ちたら [`lost`]、裏の tab から戻ったら、返した印を立てる。
fn watch(canvas: &web_sys::HtmlCanvasElement) -> Result<Rc<Cell<bool>>, JsValue> {
    let on = |target: &web_sys::EventTarget, name: &str, act: Box<dyn Fn()>| {
        // 画面を閉じるまで聞くので、手放さない。
        let act = Closure::wrap(act).into_js_value();
        target.add_event_listener_with_callback(name, act.unchecked_ref())
    };
    on(canvas, "webglcontextlost", Box::new(lost))?;
    let returned = Rc::new(Cell::new(false));
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        let returned = returned.clone();
        let act = Box::new(move || returned.set(true));
        on(&document, "visibilitychange", act)?;
    }
    Ok(returned)
}

/// GPU が落ちて、画面をもう描けない: canvas をしまい、読み込み直すように頼む字を出す（URL の `#` に条件が残っているので、読み込み
/// 直せば同じ条件で開く）。
fn lost() {
    log::warn!("GPU が落ちた");
    let element = |id| {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(id))
    };
    if let (Some(canvas), Some(message)) = (element("screen"), element("message")) {
        message.set_text_content(Some(&t("gpu-lost")));
        // `hidden` の欄を付け外しする（boot.js の、起こせない時の字と同じ出し方）。
        if message.remove_attribute("hidden").is_err()
            || canvas.set_attribute("hidden", "").is_err()
        {
            log::warn!("GPU が落ちた知らせを出せない");
        }
    }
}

/// 入口の URL の `#` から後ろの字（`location.hash`）。開いた時に 1 度だけ読む（初めの状態は、これで決める。
/// [`App::starting`]）。読めなければ空（既定）。
fn hash() -> String {
    web_sys::window()
        .and_then(|window| window.location().hash().ok())
        .unwrap_or_default()
}

/// 初めの言語。`boot.js` が `<html lang>` に書いた物（`ja`・`en`）。読めなければ日本語。
fn lang() -> Lang {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
        .and_then(|html| html.get_attribute("lang"))
        .and_then(|id| Lang::parse(&id))
        .unwrap_or_default()
}

/// このブラウザの localStorage（使えなければ無い。訳は console の警告に 1 行。ブラウザの決まりで、触るだけで断られることがある）。
fn storage() -> Option<web_sys::Storage> {
    match web_sys::window().map(|window| window.local_storage()) {
        Some(Ok(Some(storage))) => Some(storage),
        Some(Err(error)) => {
            log::warn!("localStorage を使えない: {error:?}");
            None
        }
        _ => {
            log::warn!("localStorage が無い");
            None
        }
    }
}

/// 覚えた自動の読み直しの間。覚えていない・読めない・知らない値なら既定（10 分）。
fn refresh() -> Refresh {
    let Some(id) = storage().and_then(|storage| storage.get_item(REFRESH_KEY).ok().flatten())
    else {
        return Refresh::default();
    };
    Refresh::parse(&id).unwrap_or_else(|| {
        log::warn!("覚えた自動の読み直しの間「{id}」を知らないので、既定の間で開く");
        Refresh::default()
    })
}

/// 覚えた読む量。覚えていない・読めない・知らない値なら既定（止める）。
fn read_limit() -> ReadLimit {
    let Some(id) = storage().and_then(|storage| storage.get_item(READ_KEY).ok().flatten()) else {
        return ReadLimit::default();
    };
    ReadLimit::parse(&id).unwrap_or_else(|| {
        log::warn!("覚えた読む量「{id}」を知らないので、既定の「止める」で開く");
        ReadLimit::default()
    })
}

/// 覚えたデータソースの名。覚えていない・読めなければ無い（名の形は画面が確かめる。[`App::with_source_memory`]）。
fn remembered_source() -> Option<String> {
    storage().and_then(|storage| storage.get_item(SOURCE_KEY).ok().flatten())
}

/// このブラウザに `key` の値を覚える。書けなければ、覚えずに続ける（console に警告 1 行）。
fn remember(key: &str, value: &str) {
    if let Some(storage) = storage()
        && let Err(error) = storage.set_item(key, value)
    {
        log::warn!("localStorage に {key} を書けない: {error:?}");
    }
}

/// 言語を替えた: `<html lang>` を書き替える（URL の `lang=` は、ほかの条件と一緒に [`rewrite`] が書く）。
fn relang(lang: Lang) {
    if let Some(html) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|d| d.document_element())
        && let Err(error) = html.set_attribute("lang", lang.id())
    {
        log::warn!("<html lang> を書けない: {error:?}");
    }
}

/// URL の `#` から後ろを `hash`（頭に `#`。空なら `#` ごと消す）に書き替える。履歴を増やさない（「戻る」は今のまま）。
fn rewrite(hash: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let location = window.location();
    let url = format!(
        "{}{}{hash}",
        location.pathname().unwrap_or_default(),
        location.search().unwrap_or_default()
    );
    if let Err(error) = window
        .history()
        .and_then(|history| history.replace_state_with_url(&JsValue::NULL, "", Some(&url)))
    {
        log::warn!("URL の # を書けない: {error:?}");
    }
}

/// 画面と、それを外につなぐ物。
#[derive(Default)]
struct Shell {
    app: App,
    inbox: Inbox,
    sources: SourcesInbox,
    /// `data-` の欄に書いてある状態。
    written: Option<Status>,
    /// URL の `#` の書き替えの決め。
    rewrite: Rewrite,
    /// 裏の tab に回ったか、そこから戻った（[`watch`]）。
    returned: Rc<Cell<bool>>,
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.returned.take() {
            self.app.returned();
        }
        // 前の枚で CPU が 1 枚を作った長さ（描く速さの板）。
        if let Some(seconds) = frame.info().cpu_usage {
            self.app.cpu(seconds);
        }
        let result = self.inbox.lock().ok().and_then(|mut inbox| inbox.take());
        if let Some((serial, answer)) = result {
            // frame は写さずに渡す（大きい答えを、続きを継ぐ間に 2 つ持たないため）。
            self.app.answered(serial, answer);
        }
        match self.sources.lock().ok().and_then(|mut names| names.take()) {
            Some(Some(listing)) => self.app.listing_loaded(listing),
            Some(None) => self.app.sources_failed(),
            None => {}
        }
        if self.app.sources_request() {
            fetch_sources(self.sources.clone(), ui.ctx().clone());
        }
        // 今の時刻（UNIX の時刻。ミリ秒）。小数は切り捨てる。
        let now_ms = web_sys::js_sys::Date::now() as i64;
        if let Some(request) = self.app.poll(now_ms) {
            fetch(
                &request,
                self.app.serial(),
                self.inbox.clone(),
                ui.ctx().clone(),
            );
        }
        self.app.ui(ui);
        for url in self.app.take_opens() {
            open(&url);
        }
        // 見る人が選んだ時だけ、このブラウザに覚える。
        if let Some(refresh) = self.app.take_refresh() {
            remember(REFRESH_KEY, refresh.id());
        }
        if let Some(limit) = self.app.take_read_limit() {
            remember(READ_KEY, limit.id());
        }
        if let Some(lang) = self.app.take_lang() {
            remember(LANG_KEY, lang.id());
        }
        if let Some(source) = self.app.take_source() {
            remember(SOURCE_KEY, &source);
        }
        // URL の `#`: 何も引いておらず（3D・時の窓・散布図・割りの境）、再生もしていない時に、落ち着いた条件を書く。
        let ctx = ui.ctx().clone();
        let still = !self.app.playing()
            && ctx.dragged_id().is_none()
            && !ctx.input(|i| i.pointer.any_down());
        match self
            .rewrite
            .step(self.app.url(), self.app.url_base(), still, now_ms)
        {
            Step::Write(hash) => rewrite(&hash),
            Step::Wait(ms) => ctx.request_repaint_after(Duration::from_millis(ms.max(1) as u64)),
            Step::Idle => {}
        }
        let status = self.app.status();
        // 言語を替えた時だけ（初めの言語は boot.js が書いてある）。
        if let Some(written) = &self.written
            && written.lang != status.lang
        {
            relang(self.app.lang());
        }
        if self.written.as_ref() != Some(&status) {
            write(&status);
            self.written = Some(status);
        }
        // 画面を描いている間だけ、次の読み直しの時を見る（隠れた tab では、ブラウザが描くのを止める）。
        // 再生している間は、すぐ描き直す（窓を進める時刻は、次の枚の poll で渡る）。
        if self.app.playing() {
            ui.ctx().request_repaint();
        } else {
            ui.ctx().request_repaint_after(TICK);
        }
    }
}

/// 用語の項・値の解説のページなどの URL を新しい tab で開く。opener も referrer も渡さない（`noopener,noreferrer`。開いたページが `window.opener` で
/// この tab を動かせないように）。egui の link の開き方（`window.open(url, "_blank")`）は opener を渡すので使わない。
/// URL はどのデータソースも書ける字なので、芯が受ける形に絞ってある（`frame.rs` の `term`・`links`・`valueNotes` の読み）。
fn open(url: &str) {
    if let Some(window) = web_sys::window() {
        // noopener の時、ブラウザは null を返す（開けたかは分からない）。
        let _ =
            window.open_with_url_and_target_and_features(url, "_blank", crate::app::OPEN_FEATURES);
    }
}

/// `/api/frame` を読み、結果（frame と header `Heptascope-Cut` の訳か、読めなかった訳）を、問いの読みの番号 `serial` と一緒に `inbox`
/// に置いて、描き直しを求める。
fn fetch(request: &Request, serial: u64, inbox: Inbox, ctx: egui::Context) {
    ehttp::fetch(ehttp::Request::get(request.path()), move |response| {
        let result = match response {
            Ok(response) => read(response.status, &response.bytes)
                .map(|frame| (frame, cut_header(response.headers.get(CUT_HEADER)))),
            Err(error) => {
                log::warn!("/api/frame を読めない: {error}");
                Err(Failure::Connect)
            }
        };
        if let Ok(mut inbox) = inbox.lock() {
            *inbox = Some((serial, result));
        }
        ctx.request_repaint();
    });
}

/// `/api/sources` を読み、データソースの一覧（名の並びと前の名の読み替え。読めなければ無い。訳は console の警告に 1 行）を `inbox` に置いて、
/// 描き直しを求める。
fn fetch_sources(inbox: SourcesInbox, ctx: egui::Context) {
    ehttp::fetch(ehttp::Request::get("/api/sources"), move |response| {
        let listing = response
            .map_err(|e| e.to_string())
            .and_then(|r| read_sources(r.status, &r.bytes))
            .inspect_err(|error| {
                log::warn!("データソースの一覧を読めない（読み直しの時に読み直す）: {error}")
            })
            .ok();
        if let Ok(mut inbox) = inbox.lock() {
            *inbox = Some(listing);
        }
        ctx.request_repaint();
    });
}

/// 今の状態を、`document.body` の `data-` の欄に書く（`data-state`・`data-rows`・`data-points`・`data-view`・`data-x`・
/// `data-y`・`data-z`・`data-x-scale`・`data-y-scale`・`data-z-scale`・`data-align`・`data-align-note`・`data-bands`・`data-scatter-bands`・`data-color`・`data-size`・`data-shape`・`data-shape-steps`・`data-selected`・`data-terms`・`data-links`・`data-renderer`・`data-draw`・`data-fps`・`data-gpu-ms`・`data-settled`・`data-drawn`・`data-probe`・
/// `data-probe-color`・`data-probe-floor`・`data-probe-outside`・`data-origin`・`data-window`・`data-playing`・`data-inside`・`data-listed`・`data-filter`・`data-panes`・`data-sheet`・`data-sort`・`data-eye`・`data-truncated`・`data-as-of`・`data-lang`・
/// `data-source`・`data-sources`・`data-sources-at`・`data-kind`・`data-joined`・`data-kinds`・`data-kinds-at`・`data-unmatched`・
/// `data-raw-rows`・`data-join-failure`・`data-refresh`・`data-read`・`data-full-at`・`data-settings`・`data-gear-at`・`data-lang-at`・
/// `data-refresh-at`・`data-cut-by`・`data-read-limit`・`data-follow`・`data-follows`・`data-stop-at`・`data-topics-at`・
/// `data-read-limit-at`）。
fn write(status: &Status) {
    let Some(body) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.body())
    else {
        return;
    };
    let data = body.dataset();
    for (name, value) in [
        ("state", status.state.to_owned()),
        ("rows", status.rows.to_string()),
        ("points", status.points.to_string()),
        ("view", status.view.to_owned()),
        ("x", status.x.clone()),
        ("y", status.y.clone()),
        ("z", status.z.clone()),
        // `xScale` などは、属性の名では `data-x-scale` など。
        ("xScale", status.x_scale.to_owned()),
        ("yScale", status.y_scale.to_owned()),
        ("zScale", status.z_scale.to_owned()),
        ("align", status.align.clone()),
        ("bands", status.bands.clone()),
        // `scatterBands` は、属性の名では `data-scatter-bands`。
        ("scatterBands", status.scatter_bands.clone()),
        // `alignNote` は、属性の名では `data-align-note`。
        ("alignNote", status.align_note.to_owned()),
        ("color", status.color.clone()),
        ("size", status.size.clone()),
        ("shape", status.shape.clone()),
        // `shapeSteps` は、属性の名では `data-shape-steps`。
        ("shapeSteps", status.shape_steps.clone()),
        ("selected", status.selected.clone()),
        ("terms", status.terms.clone()),
        ("links", status.links.clone()),
        ("renderer", status.renderer.to_owned()),
        ("draw", status.look.to_owned()),
        ("fps", status.fps.clone()),
        // `gpuMs` は、属性の名では `data-gpu-ms`。
        ("gpuMs", status.gpu_ms.clone()),
        ("settled", status.settled.to_owned()),
        ("drawn", status.drawn.to_string()),
        ("probe", status.probe.clone()),
        ("probeColor", status.probe_color.clone()),
        ("probeFloor", status.probe_floor.clone()),
        // `probeOutside` は、属性の名では `data-probe-outside`。
        ("probeOutside", status.probe_outside.clone()),
        ("origin", status.origin.clone()),
        ("window", status.window.clone()),
        ("playing", status.playing.to_string()),
        ("inside", status.inside.to_string()),
        ("panes", status.panes.clone()),
        ("sheet", status.sheet.to_owned()),
        ("sort", status.sort.clone()),
        ("eye", status.eye.clone()),
        ("listed", status.listed.to_string()),
        ("filter", status.filter.clone()),
        ("truncated", status.truncated.to_owned()),
        // `asOf` は、属性の名では `data-as-of`。
        ("asOf", status.as_of.clone()),
        ("lang", status.lang.to_owned()),
        ("source", status.source.clone()),
        ("sources", status.sources.clone()),
        // `sourcesAt` は、属性の名では `data-sources-at`。
        ("sourcesAt", status.sources_at.clone()),
        // `choicesAt` は、属性の名では `data-choices-at`。
        ("choicesAt", status.choices_at.clone()),
        ("kind", status.kind.to_owned()),
        ("joined", status.joined.clone()),
        ("kinds", status.kinds.clone()),
        // `kindsAt` は、属性の名では `data-kinds-at`。
        ("kindsAt", status.kinds_at.clone()),
        ("unmatched", status.unmatched.clone()),
        // `rawRows` は、属性の名では `data-raw-rows`。
        ("rawRows", status.raw_rows.clone()),
        // `joinFailure` は、属性の名では `data-join-failure`。
        ("joinFailure", status.join_failure.to_owned()),
        ("refresh", status.refresh.to_owned()),
        ("read", status.read.to_owned()),
        // `fullAt` は、属性の名では `data-full-at`。
        ("fullAt", status.full_at.clone()),
        ("settings", status.settings.to_owned()),
        // `gearAt`・`langAt`・`refreshAt` は、属性の名では `data-gear-at`・`data-lang-at`・`data-refresh-at`。
        ("gearAt", status.gear_at.clone()),
        ("langAt", status.lang_at.clone()),
        ("refreshAt", status.refresh_at.clone()),
        // `cutBy`・`readLimit`・`stopAt`・`retryAt`・`topicsAt`・`readLimitAt` は、属性の名では `data-cut-by`・`data-read-limit`・
        // `data-stop-at`・`data-retry-at`・`data-topics-at`・`data-read-limit-at`。
        ("cutBy", status.cut_by.to_owned()),
        ("readLimit", status.read_limit.to_owned()),
        ("follow", status.follow.to_owned()),
        ("follows", status.follows.to_string()),
        ("stopAt", status.stop_at.clone()),
        ("retryAt", status.retry_at.clone()),
        ("topicsAt", status.topics_at.clone()),
        ("readLimitAt", status.read_limit_at.clone()),
    ] {
        if let Err(error) = data.set(name, &value) {
            log::warn!("data-{name} を書けない: {error:?}");
        }
    }
}
