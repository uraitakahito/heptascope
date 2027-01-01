//! 画面（[`App`]）の試験。egui_kittest で、部品を名で引いて見る（絵の比べはしない）。
//!
//! HTTP は使わない: 読めた答え・読めなかった訳・今の時刻を、試験が画面に渡す。日本語の字は、試験の font に無いので、
//! 描けない字を許す（部品は名で引くので、字が描けなくても見られる）。
#![cfg(not(target_arch = "wasm32"))]

use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

use heptascope_app::{
    Aligns, App, EXTEND_MS, FULL_EVERY_MS, Failure, Lang, Listed, Listing, Period, REFRESH_MS,
    ReadLimit, Refresh, Renderer, Request, Scene, Screen, Slots, SpaceSlots, Spacings, Status,
    Timing,
};
use heptascope_core::frame::{JoinTable, Joined, Link, Require, Term, Text, ValueNote, ValueNotes};
use heptascope_core::{
    Answer, Cut, Events, Eye, Frame, Matrix, ORIGIN, Rect, Spacing, Span, View, Window,
    events_frame, project, usage_frame,
};

/// 試験の道具: 行の無い見本の使用量の frame の写し（欄の id と刻み方を読む試験の列）。
fn usage() -> &'static View {
    static USAGE: std::sync::LazyLock<View> =
        std::sync::LazyLock::new(|| View::from_frame(&usage_frame(&Answer::default())));
    &USAGE
}

/// 2026-11-28T12:34:56.789Z（UNIX の時刻。ミリ秒）。
const NOW: i64 = 1_795_869_296_789;

/// 行が 5 つの答え（初めの 2 行は、同じセッション・同じ 10 分・同じモデル・同じ種類なので、1 つの点にまとまる → 点は 4 つ）。
fn sample() -> Value {
    json!({
        "asOf": "2026-11-28T12:34:56.789Z", "from": "2026-10-28T12:34:56Z", "to": "2026-11-28T12:34:56Z",
        "truncated": false, "truncatedBy": null,
        "sessions": ["se.1", "tpm.1"],
        "models": ["claude-opus-5-5", "claude-haiku-5"],
        "roles": ["software-engineer", "tpm"],
        "keys": ["t-1", "t-2"],
        "agents": ["main", "Explore"],
        "rows": {
            "t": [
                "2026-11-27T10:01:00Z", "2026-11-27T10:07:00Z", "2026-11-27T11:00:00Z",
                "2026-11-28T09:00:00Z", "2026-11-28T09:30:00Z",
            ],
            "session": [0, 0, 0, 1, 1],
            "model": [0, 0, 1, 0, 0],
            "role": [0, 0, 0, 1, 1],
            "key": [0, 0, 0, 1, 1],
            "agent": [0, 0, 1, 0, 0],
            "costMicroUsd": [1_200_000, 300_000, 40_000, 2_500_000, 900_000],
            "inputTokens": [30, 10, 500, 60, 20],
            "outputTokens": [1200, 300, 800, 4000, 900],
            "cacheReadTokens": [90_000, 10_000, 2000, 150_000, 30_000],
            "cacheWriteTokens": [4000, 0, 100, 9000, 0],
            // 金額の内訳（4 つの和は金額）。書きの額の順（点 3・2・0・1）は、金額の順（点 2・0・3・1）と違う。
            "cacheReadCostMicroUsd": [1_000_000, 200_000, 5000, 2_000_000, 200_000],
            "cacheWriteCostMicroUsd": [100_000, 50_000, 30_000, 200_000, 600_000],
            "outputCostMicroUsd": [99_900, 49_900, 4900, 299_900, 99_900],
            "inputCostMicroUsd": [100, 100, 100, 100, 100],
            "apiRequestCount": [3, 1, 2, 6, 2],
            "peakTotalInputTokens": [61_000, 62_000, 9000, 120_000, 80_000],
        },
    })
}

/// 使用量の答えの JSON（`heptascope_core::Answer` の形）を、server の翻訳（[`usage_frame`]）で使用量の frame にする。セッションの id は
/// セッションの名（server は castlist のセッションの id を書く）。
fn answer(json: Value) -> Frame {
    let mut answer: Answer = serde_json::from_value(json).unwrap();
    answer.session_ids = answer.sessions.clone();
    usage_frame(&answer)
}

/// 行の無い答え。
fn empty() -> Frame {
    let mut json = sample();
    for (_, column) in json["rows"].as_object_mut().unwrap() {
        *column = json!([]);
    }
    for table in ["sessions", "models", "roles", "keys", "agents"] {
        json[table] = json!([]);
    }
    answer(json)
}

/// 途中までで切れた答え。
fn cut(by: &str) -> Frame {
    let mut json = sample();
    json["truncated"] = json!(true);
    json["truncatedBy"] = json!(by);
    answer(json)
}

/// 途中までで切れ、続きの印 `next` の在る答え。
fn cut_with_next(by: &str, next: &str) -> Frame {
    let mut frame = cut(by);
    frame.next = Some(next.to_owned());
    frame
}

/// 初めの読みに、header `Heptascope-Cut`（訳 `cut`）の付いた答えを渡した画面。
fn loaded_with_cut(answer: Frame, cut: Cut) -> Harness<'static, App> {
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.loaded_cut(&answer, cut);
    harness(app)
}

/// 試験のデータソースの名（試験の答えの frame の `source.name`）。
const SOURCE: &str = "castlist";

/// データソースが 1 つ（[`SOURCE`]）の一覧を渡した画面（データソースは一覧が届いてから決めるので、開いてすぐ、そのデータソースを読む）。
fn fresh() -> App {
    let mut app = App::new();
    app.sources_loaded(vec![SOURCE]);
    app
}

/// 入口の URL の `#` から後ろの字で始め、データソースが 1 つ（[`SOURCE`]）の一覧を渡した画面。
fn starting(hash: &str) -> App {
    let mut app = App::starting(hash);
    app.sources_loaded(vec![SOURCE]);
    app
}

/// 今（`at`）から `seconds` 秒遡る期間の、[`SOURCE`] の問い。
fn back(at: i64, seconds: i64) -> Request {
    Request {
        source: Some(SOURCE.to_owned()),
        ..Request::back(at, seconds)
    }
}

/// 今までの server と同じ形の一覧（並びの初めの名を `default` に持つ。server の設定 `HEPTASCOPE_DEFAULT_SOURCE` を書いた時と同じ）。
fn served<L: Into<Listed>>(list: Vec<L>) -> Listing {
    let sources: Vec<Listed> = list.into_iter().map(Into::into).collect();
    Listing {
        default: sources.first().map(|l| l.name.clone()),
        sources,
        aliases: Vec::new(),
    }
}

/// 画面を、試験の枠に載せる。
fn harness(app: App) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        // 輪で寄ると、egui が数枚に分けて動かし、その次の枚も描く（描く速さを測るため）。
        .with_max_steps(8)
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    harness.run();
    harness
}

/// 初めの読み（問いを出し、答えを渡す）を済ませた画面。
fn loaded(answer: Frame) -> Harness<'static, App> {
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer);
    harness(app)
}

/// 上の帯の字（読めた時刻と数に、入れば自動の読み直しの間を空白 1 つで続けた 1 つの字）が、`head` で始まるか。
/// 間の字が入るかは窓と字の長さで替わるので、時刻と数だけを見る試験が使う。
fn band_starts(harness: &Harness<'_, App>, head: &str) -> bool {
    harness
        .query_all_by(|node| {
            node.label()
                .or_else(|| node.value())
                .is_some_and(|l| l == head || l.starts_with(&format!("{head} ・ ")))
        })
        .next()
        .is_some()
}

/// その名の部品が在るか。軸の名（`横: 時刻`・`X: モデル` など）は、後ろに「1 マス」の字が付いていても在るとみなす
/// （[`axis_label`]）。
fn shown(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.query_by_label(label).is_some() || axis_label(harness, label).is_some()
}

/// 軸の名の部品の字（`横: リクエスト数　1 マス = 100`・`X: リクエスト数（1 マス 50）` の形）。`name` は「1 マス」の前の名。
fn axis_label(harness: &Harness<'_, App>, name: &str) -> Option<String> {
    let heads = [format!("{name}　1 マス = "), format!("{name}（1 マス ")];
    // カテゴリの軸の、ずらしの注の付いた名。
    let spread = format!("{name}（ずらして表示）");
    harness
        .query_all_by_label_contains(name)
        .filter_map(|node| {
            node.accesskit_node()
                .value()
                .or(node.accesskit_node().label())
        })
        .find(|text| {
            text == name || *text == spread || heads.iter().any(|h| text.starts_with(h.as_str()))
        })
}

/// 軸の名の部品（後ろに「1 マス」の字が付いていてもよい）。
fn axis_node<'a>(harness: &'a Harness<'_, App>, name: &str) -> egui_kittest::Node<'a> {
    let text = axis_label(harness, name).unwrap_or_else(|| panic!("軸の名「{name}」が在る"));
    harness.get_by(move |node| {
        node.role() == Role::Label && node.value().as_deref() == Some(text.as_str())
    })
}

/// 欄の選び（名 `slot`）を開いて、`item` を選ぶ。
fn choose(harness: &mut Harness<'_, App>, slot: &str, item: &str) {
    assert!(combo(harness, slot), "欄の選び「{slot}」が在る");
    harness.get_by_role_and_label(Role::ComboBox, slot).click();
    harness.run();
    // 欄の一覧は、見える枠に収まらなければ巻く（試験の窓では下の欄が枠の外に出る）。人と同じく、巻いてから押す。
    harness.get_by_label(item).scroll_to_me();
    harness.run();
    harness.get_by_label(item).click();
    harness.run();
}

/// その名の欄の選びが在るか。
fn combo(harness: &Harness<'_, App>, slot: &str) -> bool {
    harness
        .query_by_role_and_label(Role::ComboBox, slot)
        .is_some()
}

/// castlist の frame の題（読めた後の切り替えの button の字）。
const CASTLIST_TITLE: &str = "AI の記録";
/// 外のデータソースの見本（[`runs`]）の frame の題。
const STUB_TITLE: &str = "CI の回";

/// データソースの切り替えの button を押す（frame を読んだ後は題、前は名を出している）。
fn press_source(harness: &mut Harness<'_, App>, name: &str) {
    let title = match name {
        "castlist" => CASTLIST_TITLE,
        STUB => STUB_TITLE,
        _ => name,
    };
    let label = if shown(harness, title) { title } else { name };
    press(harness, label);
}

/// 上の帯の言語の選び箱を開いて、`name` の言語を選ぶ（箱の読み上げの名は、今の言語の字の「言語」）。
fn choose_lang(harness: &mut Harness<'_, App>, name: &str) {
    let label = match harness.state().lang() {
        Lang::Ja => "言語",
        Lang::En => "Language",
    };
    harness.get_by_role_and_label(Role::ComboBox, label).click();
    harness.run();
    press(harness, name);
}

/// その名の部品（上の帯の切り替えなど）を押す。
fn press(harness: &mut Harness<'_, App>, label: &str) {
    assert!(shown(harness, label), "「{label}」が在る");
    harness.get_by_label(label).click();
    harness.run();
}

/// データソースが 1 つ（[`SOURCE`]）の画面の、読んでいる字と、行が無い時の字と、届かない時の題。
const READING: &str = "castlist の行を読んでいます…";
const NO_ROWS: &str = "この期間に、castlist の行は有りません。";
const UNREACHABLE: &str = "castlist に届きません";
const RELOAD: &str = "すべて読み直す";
const RETRY: &str = "もう 1 度";

#[test]
fn 初めは_読んでいる字を出し_期間は_31_日_割り当ては空() {
    let mut app = fresh();
    assert_eq!(app.period(), Period::Month);
    // 列をまだ知らないので、割り当ては空。
    assert_eq!(app.slots(), Slots::default());
    assert!(!app.loading());
    // 初めは、すぐ読む: 今から 31 日遡る期間。
    assert_eq!(
        app.poll(NOW),
        Some(Request {
            from: "2026-10-28T12:34:56Z".to_owned(),
            to: "2026-11-28T12:34:56Z".to_owned(),
            source: Some(SOURCE.to_owned()),
            table: None,
            next: None,
        })
    );
    assert!(app.loading());
    assert_eq!(
        app.status(),
        Status {
            state: "loading",
            rows: 0,
            points: 0,
            view: "scatter",
            x: String::new(),
            y: String::new(),
            color: String::new(),
            size: String::new(),
            shape: String::new(),
            shape_steps: String::new(),
            z: "".to_owned(),
            x_scale: "",
            // 列をまだ知らないので、刻み方は出さない（初めの答えが届いてから）。
            y_scale: "",
            z_scale: "",
            bands: String::new(),
            scatter_bands: String::new(),
            align: String::new(),
            align_note: "none",
            selected: String::new(),
            terms: String::new(),
            links: String::new(),
            renderer: "",
            look: "",
            fps: String::new(),
            gpu_ms: String::new(),
            settled: "",
            drawn: 0,
            probe: String::new(),
            probe_color: String::new(),
            probe_floor: String::new(),
            probe_outside: String::new(),
            origin: String::new(),
            window: String::new(),
            playing: false,
            inside: 0,
            listed: 0,
            filter: String::new(),
            truncated: "false",
            panes: "scatter".to_owned(),
            sheet: "shut",
            sort: String::new(),
            eye: "-0.62,0.42,6.60".to_owned(),
            as_of: String::new(),
            lang: "ja",
            // データソースは、一覧が届いてから決める（1 つだけなので、その名）。切り替えは 2 つ以上の時だけ。
            source: SOURCE.to_owned(),
            sources: String::new(),
            sources_at: String::new(),
            choices_at: String::new(),
            kind: "source",
            joined: String::new(),
            kinds: String::new(),
            kinds_at: String::new(),
            unmatched: String::new(),
            raw_rows: String::new(),
            join_failure: "",
            refresh: "10",
            read: "",
            full_at: String::new(),
            settings: "shut",
            gear_at: String::new(),
            lang_at: String::new(),
            refresh_at: String::new(),
            cut_by: "",
            read_limit: "stop",
            follow: "",
            follows: 0,
            stop_at: String::new(),
            retry_at: String::new(),
            topics_at: String::new(),
            read_limit_at: String::new(),
        }
    );
    let harness = harness(app);
    assert!(shown(&harness, "heptascope"));
    assert!(shown(&harness, READING));
    for period in ["1 時間", "1 日", "7 日", "31 日", "90 日", "1 年"] {
        assert!(shown(&harness, period), "{period}");
    }
    // まだ行が無いので、図も、行が無い旨の字も出さない。
    assert!(!shown(&harness, "横: 時刻"));
    assert!(!shown(&harness, NO_ROWS));
    assert!(!shown(&harness, UNREACHABLE));
}

#[test]
fn 期間の_1_時間と_1_日は_今から_1_時間と_1_日を遡って読む() {
    for (hash, period, from) in [
        ("#hours=1", Period::Hour, "2026-11-28T11:34:56Z"),
        ("#days=1", Period::Day, "2026-11-27T12:34:56Z"),
    ] {
        let mut app = starting(hash);
        assert_eq!(app.period(), period, "{hash}");
        assert_eq!(
            app.poll(NOW),
            Some(Request {
                from: from.to_owned(),
                to: "2026-11-28T12:34:56Z".to_owned(),
                source: Some(SOURCE.to_owned()),
                table: None,
                next: None,
            }),
            "{hash}"
        );
    }
}

/// 見本の使用量の frame を読んだ時の、散布図の初めの割り当て（frame の手がかり）。
fn usage_slots() -> Slots {
    Slots {
        x: "time".into(),
        y: "cost".into(),
        color: "model".into(),
        size: "outputTokens".into(),
        ..Slots::default()
    }
}

/// 同じ、空間の割り当て。
fn usage_space() -> SpaceSlots {
    SpaceSlots {
        x: "model".into(),
        y: "role".into(),
        z: "outputTokens".into(),
        color: "cost".into(),
        size: "apiRequestCount".into(),
        ..SpaceSlots::default()
    }
}

#[test]
fn 初めの状態を渡すと_その期間で読み_その割り当てで出す() {
    let mut app = starting("#days=7&x=model&y=cost&color=role&size=apiRequestCount");
    assert_eq!(app.period(), Period::Week);
    // 列をまだ知らないので、欄の引数は初めの答えが届くまで当てない（割り当ては空のまま）。
    assert_eq!(app.slots(), Slots::default());
    // まだ何も読んでいない。初めに読むのは、渡した期間（今から 7 日遡る）。
    assert!(!app.loading());
    assert_eq!(
        app.poll(NOW),
        Some(Request {
            from: "2026-11-21T12:34:56Z".to_owned(),
            to: "2026-11-28T12:34:56Z".to_owned(),
            source: Some(SOURCE.to_owned()),
            table: None,
            next: None,
        })
    );
    assert_eq!(app.status().state, "loading");
    // 読めたら、渡した割り当ての図（軸の名と凡例の題）を出す。
    app.loaded(&answer(sample()));
    assert_eq!(
        app.slots(),
        Slots {
            x: "model".into(),
            y: "cost".into(),
            color: "role".into(),
            size: "apiRequestCount".into(),
            spacing: Spacings::default(),
            align: Aligns::default(),
        }
    );
    let harness = harness(app);
    for label in [
        "横: モデル",
        "縦: 金額 (USD)",
        "色: 役割",
        "大きさ: リクエスト数",
    ] {
        assert!(shown(&harness, label), "{label}");
    }
    // 既定の初めの状態を渡した画面は、`App::new` と同じ。
    let mut plain = starting("");
    assert_eq!(plain.period(), Period::Month);
    assert_eq!(plain.slots(), Slots::default());
    assert_eq!(plain.poll(NOW), fresh().poll(NOW));
}

#[test]
fn 読めた行を図にし_data_の欄に書く今の状態を持つ() {
    let harness = loaded(answer(sample()));
    assert!(!shown(&harness, READING));
    // 軸の名と、凡例の題。
    for label in [
        "横: 時刻",
        "縦: 金額 (USD)",
        "色: モデル",
        "大きさ: 出力トークン",
    ] {
        assert!(shown(&harness, label), "{label}");
    }
    // 色の凡例（カテゴリの名。金額の合計が大きい順）。
    assert!(shown(&harness, "claude-opus-5-5"));
    assert!(shown(&harness, "claude-haiku-5"));
    // 上の帯: 読めた時刻（UTC）と、行と点の数と、自動の読み直しの間を 1 つの字に（「・」の前は、どれも空白 1 つ）。
    assert!(shown(
        &harness,
        "2026-11-28 12:34 UTC にすべて読めた ・ 5 行 ・ 4 点 ・ 10 分ごと"
    ));
    assert_eq!(
        harness.state().status(),
        Status {
            state: "ready",
            rows: 5,
            points: 4,
            view: "scatter",
            x: "time".to_owned(),
            y: "cost".to_owned(),
            color: "model".to_owned(),
            size: "outputTokens".to_owned(),
            shape: String::new(),
            shape_steps: String::new(),
            z: "".to_owned(),
            x_scale: "",
            y_scale: "log",
            z_scale: "",
            bands: String::new(),
            scatter_bands: String::new(),
            align: String::new(),
            align_note: "none",
            selected: String::new(),
            terms: String::new(),
            links: String::new(),
            renderer: "",
            look: "",
            fps: String::new(),
            gpu_ms: String::new(),
            settled: "",
            // 散布図で描いた点の数（図の枠の内で、絞りに合う点）。
            drawn: 4,
            probe: String::new(),
            probe_color: String::new(),
            probe_floor: String::new(),
            probe_outside: String::new(),
            origin: String::new(),
            window: String::new(),
            playing: false,
            inside: 4,
            listed: 4,
            filter: String::new(),
            truncated: "false",
            panes: "scatter".to_owned(),
            sheet: "shut",
            sort: "-cost".to_owned(),
            eye: "-0.62,0.42,6.60".to_owned(),
            as_of: "2026-11-28T12:34:56.789Z".to_owned(),
            lang: "ja",
            source: "castlist".to_owned(),
            sources: String::new(),
            sources_at: String::new(),
            choices_at: String::new(),
            kind: "source",
            joined: String::new(),
            // castlist の使用量の frame は、出来事の表との結び usage-events を述べる（点の種類の段に出る）。
            kinds: "usage-events,usage-work".to_owned(),
            kinds_at: "53.2,84.0;161.8,84.0;69.5,107.0".to_owned(),
            unmatched: String::new(),
            raw_rows: String::new(),
            join_failure: "",
            refresh: "10",
            read: "full",
            full_at: "2026-11-28T12:34:56Z".to_owned(),
            settings: "shut",
            gear_at: harness.state().status().gear_at,
            lang_at: harness.state().status().lang_at,
            refresh_at: String::new(),
            cut_by: "",
            read_limit: "stop",
            follow: "",
            follows: 0,
            stop_at: String::new(),
            retry_at: String::new(),
            topics_at: String::new(),
            read_limit_at: String::new(),
        }
    );
    assert!(!harness.state().loading());
}

#[test]
fn 欄を選び替えると_軸の名と凡例の題が替わる() {
    let mut harness = loaded(answer(sample()));
    choose(&mut harness, "X 軸", "リクエスト数");
    assert!(shown(&harness, "横: リクエスト数"));
    assert!(!shown(&harness, "横: 時刻"));
    choose(&mut harness, "Y 軸", "最大の total input tokens");
    assert!(shown(&harness, "縦: 最大の total input tokens"));
    assert!(!shown(&harness, "縦: 金額 (USD)"));
    choose(&mut harness, "色", "役割");
    assert!(shown(&harness, "色: 役割"));
    // 色の凡例も、選んだ欄の名に替わる。
    assert!(shown(&harness, "software-engineer"));
    assert!(!shown(&harness, "claude-opus-5-5"));
    choose(&mut harness, "大きさ", "cache 読みトークン");
    assert!(shown(&harness, "大きさ: cache 読みトークン"));
    assert_eq!(
        harness.state().slots(),
        Slots {
            x: "apiRequestCount".into(),
            y: "peakTotalInputTokens".into(),
            color: "role".into(),
            size: "cacheReadTokens".into(),
            spacing: Spacings::default(),
            align: Aligns::default(),
        }
    );
    let status = harness.state().status();
    assert_eq!(
        (
            status.x.as_str(),
            status.y.as_str(),
            status.color.as_str(),
            status.size.as_str()
        ),
        (
            "apiRequestCount",
            "peakTotalInputTokens",
            "role",
            "cacheReadTokens"
        )
    );
    // 数の欄を色にすると、凡例は両端の字（連なる色）。
    choose(&mut harness, "色", "金額 (USD)");
    assert!(shown(&harness, "色: 金額 (USD)"));
    assert!(!shown(&harness, "software-engineer"));
}

#[test]
fn 行が_0_の時は_その旨の字を出し_図は出さない() {
    let harness = loaded(empty());
    assert!(shown(&harness, NO_ROWS));
    assert!(!shown(&harness, "横: 時刻"));
    assert!(!shown(&harness, READING));
    let status = harness.state().status();
    assert_eq!((status.state, status.rows, status.points), ("ready", 0, 0));
}

#[test]
fn 届かない時は_前に読めた行を出したまま_帯に訳と最後に読めた時刻を出す() {
    let mut harness = loaded(answer(sample()));
    assert!(harness.state_mut().poll(NOW + REFRESH_MS).is_some());
    harness.state_mut().failed(Failure::Source);
    harness.run();
    assert!(shown(
        &harness,
        "castlist に届きません（サーバーが castlist に聞けません）。出しているのは、2026-11-28 12:34 UTC に読めた行です。"
    ));
    // 前の行は、出したまま。
    assert!(shown(&harness, "横: 時刻"));
    assert!(shown(&harness, "claude-opus-5-5"));
    let status = harness.state().status();
    assert_eq!((status.state, status.rows, status.points), ("ready", 5, 4));
    assert_eq!(status.as_of, "2026-11-28T12:34:56.789Z");
    assert!(!shown(&harness, RETRY));
    // 次に読めたら、帯は消える。
    assert!(harness.state_mut().poll(NOW + 2 * REFRESH_MS).is_some());
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert!(harness.query_by_label_contains(UNREACHABLE).is_none());
}

#[test]
fn 初めて開いて届かない時は_訳と_もう_1_度_の_button_を出す() {
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.failed(Failure::Connect);
    let mut harness = harness(app);
    // 題は訳ごと: heptascope のサーバーにつながらない時に、castlist の名を出さない。
    assert!(shown(&harness, "サーバーにつながりません"));
    assert!(!shown(&harness, UNREACHABLE));
    assert!(shown(&harness, "heptascope のサーバーにつながりません"));
    assert!(!shown(&harness, READING));
    assert!(!shown(&harness, "横: 時刻"));
    assert_eq!(harness.state().status().state, "error");
    // 自分からは、すぐには読み直さない。
    assert_eq!(harness.state_mut().poll(NOW + 1000), None);
    harness.get_by_label(RETRY).click();
    harness.run();
    assert_eq!(
        harness.state_mut().poll(NOW + 2000),
        Some(Request {
            from: "2026-10-28T12:34:58Z".to_owned(),
            to: "2026-11-28T12:34:58Z".to_owned(),
            source: Some(SOURCE.to_owned()),
            table: None,
            next: None,
        })
    );
    // 読んでいる間は、読んでいる字に戻る。
    harness.run();
    assert!(shown(&harness, READING));
    assert_eq!(harness.state().status().state, "loading");
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert!(!shown(&harness, "サーバーにつながりません"));
    assert!(shown(&harness, "横: 時刻"));
}

#[test]
fn 帯と題は_読めなかった訳ごと_castlist_の名は_castlist_に聞けない時だけ() {
    for (why, title, line) in [
        (
            Failure::Source,
            "castlist に届きません",
            "castlist に届きません（サーバーが castlist に聞けません）。出しているのは、2026-11-28 12:34 UTC に読めた行です。",
        ),
        (
            Failure::Connect,
            "サーバーにつながりません",
            "サーバーにつながりません（heptascope のサーバーにつながりません）。出しているのは、2026-11-28 12:34 UTC に読めた行です。",
        ),
        (
            Failure::Busy,
            "いまは読めません",
            "いまは読めません（サーバーが混んでいるか、時間がかかりすぎました）。出しているのは、2026-11-28 12:34 UTC に読めた行です。",
        ),
        (
            Failure::Status(400),
            "読めません",
            "読めません（サーバーの答えが 400 でした）。出しているのは、2026-11-28 12:34 UTC に読めた行です。",
        ),
        (
            Failure::Unreadable,
            "読めません",
            "読めません（サーバーの答えを読めません）。出しているのは、2026-11-28 12:34 UTC に読めた行です。",
        ),
    ] {
        assert_eq!(why.title_for("castlist"), title, "{why:?}");
        // 前に読めた行が在る時: 帯。
        let mut with_rows = loaded(answer(sample()));
        assert!(with_rows.state_mut().poll(NOW + REFRESH_MS).is_some());
        with_rows.state_mut().failed(why);
        with_rows.run();
        assert!(shown(&with_rows, line), "{why:?}");
        // 初めて開いた時: 題（データソースの名で言う）。
        let mut app = fresh();
        assert!(app.poll(NOW).is_some());
        app.failed(why);
        let title = why.title_for(SOURCE);
        assert!(shown(&harness(app), &title), "{why:?}");
    }
}

/// RFC 3339 の字の、UNIX の秒。
fn unix(t: &str) -> f64 {
    let format = &time::format_description::well_known::Rfc3339;
    time::OffsetDateTime::parse(t, format)
        .unwrap()
        .unix_timestamp() as f64
}

#[test]
fn 答えが替わると_図の範囲は新しい答えに合わせて戻る() {
    let mut harness = loaded(answer(sample()));
    let first = harness.state().bounds().expect("図を出している");
    assert!(first[0] <= unix("2026-11-27T10:07:00Z") && first[1] >= unix("2026-11-28T09:30:00Z"));
    // 期間を 1 年に替える。答えには、1 年近く前の行が在る。
    harness.get_by_label("1 年").click();
    harness.run();
    assert!(harness.state_mut().poll(NOW).is_some());
    let mut json = sample();
    json["rows"]["t"][0] = json!("2025-12-01T10:01:00Z");
    harness.state_mut().loaded(&answer(json.clone()));
    harness.run();
    harness.run();
    let year = harness.state().bounds().expect("図を出している");
    assert!(
        year[0] <= unix("2025-12-01T10:01:00Z"),
        "図の左の端が、1 年前の行を含む: {year:?}（前は {first:?}）"
    );
    assert!(year[1] >= unix("2026-11-28T09:30:00Z"), "{year:?}");
    // 同じ期間の読み直しでも、新しい答えに合わせる（前より高い額の行が、上で切れない）。
    harness.get_by_label(RELOAD).click();
    harness.run();
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    json["rows"]["costMicroUsd"][3] = json!(900_000_000);
    harness.state_mut().loaded(&answer(json));
    harness.run();
    harness.run();
    let again = harness.state().bounds().expect("図を出している");
    assert!(
        again[3] >= 900f64.log10() && again[3] > year[3],
        "図の上の端が、$900 の行を含む: {again:?}（前は {year:?}）"
    );
}

#[test]
fn 読んでいる間に期間を替えたら_前の期間の答えと訳は出さず_新しい期間で読み直す() {
    let mut app = fresh();
    // 31 日の問いを出した所。
    assert!(app.poll(NOW).is_some());
    let mut harness = harness(app);
    harness.get_by_label("7 日").click();
    harness.run();
    // 前の期間（31 日）の答えが届く: 出さない。
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.state, status.rows), ("loading", 0));
    assert!(!shown(&harness, "横: 時刻"));
    // すぐに、新しい期間で読む。
    let request = harness
        .state_mut()
        .poll(NOW + 1000)
        .expect("新しい期間で読む");
    assert_eq!(request.from, "2026-11-21T12:34:57Z");
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert_eq!(harness.state().status().rows, 5);
    // 読めなかった訳も同じ: 前の期間の訳は、帯に出さない。
    assert!(harness.state_mut().poll(NOW + REFRESH_MS + 1000).is_some());
    harness.get_by_label("90 日").click();
    harness.run();
    harness.state_mut().failed(Failure::Source);
    harness.run();
    assert!(harness.query_by_label_contains(UNREACHABLE).is_none());
    let request = harness
        .state_mut()
        .poll(NOW + REFRESH_MS + 2000)
        .expect("新しい期間で読む");
    assert_eq!(request.from, "2026-08-30T12:44:58Z");
}

#[test]
fn heptascope_の上限で止めた答えには_訳ごとの帯に設定の案内を添える() {
    let hint = "設定で「止めない」にすると全部を読めます。";
    let pages = "途中まで: 読むページの上限で止めました。期間を短くすると、全部を読めます。";
    let time = "途中まで: castlist を読む時間の上限で止めました。期間を短くするか、少し待って読み直します。";
    let size = "途中まで: 読む大きさの上限で止めました。期間を短くすると、全部を読めます。";
    for (by, cut, text) in [
        ("pages", Cut::Pages, pages),
        ("time", Cut::Time, time),
        ("size", Cut::Size, size),
    ] {
        let harness = loaded_with_cut(cut_with_next(by, "n1"), cut);
        assert!(shown(&harness, &format!("{text}{hint}")), "{by}");
        let status = harness.state().status();
        assert_eq!((status.truncated, status.cut_by), (by, "heptascope"));
        assert_eq!((status.follow, status.follows), ("", 0));
        // 「止める」なので、続きを聞かない。
        let mut harness = harness;
        assert_eq!(harness.state_mut().poll(NOW + 1000), None, "{by}");
        // 切れていても、読めた行は図にする。
        assert!(shown(&harness, "横: 時刻"));
    }
    let harness = loaded(answer(sample()));
    assert!(harness.query_by_label_contains("途中まで").is_none());
    assert_eq!(harness.state().status().cut_by, "");
}

#[test]
fn header_の無い途中までは_誰が切ったかを決めつけない字にし_止めないでも続けない() {
    let text =
        "途中まで: castlist の答えは途中までです。期間を短くすると、全部を読めることがあります。";
    for limit in ReadLimit::ALL {
        for (by, truncated) in [
            ("pages", "pages"),
            ("size", "size"),
            ("time", "time"),
            ("rows", "other"),
        ] {
            let mut app = fresh().with_read_limit(limit);
            assert!(app.poll(NOW).is_some());
            // 続きの印が在っても、header が無ければ続けない（データソースが切った・古い server）。知らない訳の字も。
            let mut frame = cut_with_next("pages", "n1");
            frame.truncated_by = Some(by.to_owned());
            app.loaded(&frame);
            assert_eq!(app.poll(NOW + 1000), None, "{limit:?} {by}");
            let status = app.status();
            assert_eq!(
                (status.truncated, status.cut_by, status.follows),
                (truncated, "source", 0),
                "{limit:?} {by}"
            );
            let harness = harness(app);
            assert!(shown(&harness, text), "{limit:?} {by}");
            assert!(!shown(
                &harness,
                "設定で「止めない」にすると全部を読めます。"
            ));
            assert!(
                harness
                    .query_by_label_contains("上限で止めました")
                    .is_none()
            );
        }
    }
    // truncatedBy の無い途中までも同じ。
    let mut json = sample();
    json["truncated"] = json!(true);
    let harness = loaded(answer(json));
    assert!(shown(&harness, text));
    assert_eq!(harness.state().status().truncated, "other");
}

#[test]
fn 期間を選び替えると_次に読む_from_と_to_が替わる() {
    let mut harness = loaded(answer(sample()));
    // 選び替えるまでは、読み直さない。
    assert_eq!(harness.state_mut().poll(NOW + 1000), None);
    for (label, period, from) in [
        ("7 日", Period::Week, "2026-11-21T12:34:56Z"),
        ("90 日", Period::Quarter, "2026-08-30T12:34:56Z"),
        ("1 年", Period::Year, "2025-11-28T12:34:56Z"),
        ("31 日", Period::Month, "2026-10-28T12:34:56Z"),
    ] {
        harness.get_by_label(label).click();
        harness.run();
        assert_eq!(harness.state().period(), period, "{label}");
        let request = harness.state_mut().poll(NOW).unwrap();
        assert_eq!(request.from, from, "{label}");
        assert_eq!(request.to, "2026-11-28T12:34:56Z", "{label}");
        assert_eq!(
            request.path(),
            format!("/api/frame?from={from}&to=2026-11-28T12:34:56Z&source=castlist"),
            "{label}"
        );
        harness.state_mut().loaded(&answer(sample()));
        harness.run();
    }
}

#[test]
fn 前に読み始めてから_10_分たつと読み直しを求め_たたなければ求めない() {
    assert_eq!(REFRESH_MS, 10 * 60 * 1000);
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    // 答えが届くまでに 3 秒かかった。
    app.loaded(&answer(sample()));
    assert_eq!(app.poll(NOW + 3000), None);
    assert_eq!(app.poll(NOW + REFRESH_MS - 1), None);
    assert!(!app.loading());
    // 10 分は、読み始めた時から数える。
    assert_eq!(
        app.poll(NOW + REFRESH_MS),
        Some(Request {
            from: "2026-10-28T12:44:56Z".to_owned(),
            to: "2026-11-28T12:44:56Z".to_owned(),
            source: Some(SOURCE.to_owned()),
            table: None,
            next: None,
        })
    );
    assert!(app.loading());
    // 読んでいる間は、いくら時がたっても、重ねて求めない。
    assert_eq!(app.poll(NOW + 3 * REFRESH_MS), None);
    // 届かなかった後も、次は 10 分後（すぐには求めない）。
    app.failed(Failure::Busy);
    assert_eq!(app.poll(NOW + 2 * REFRESH_MS - 1), None);
    assert!(app.poll(NOW + 2 * REFRESH_MS).is_some());
}

#[test]
fn 読んでいる間は_読み直すを_2_度打てない() {
    let mut harness = loaded(answer(sample()));
    let disabled =
        |harness: &Harness<'_, App>| harness.get_by_label(RELOAD).accesskit_node().is_disabled();
    assert!(!disabled(&harness));
    harness.get_by_label(RELOAD).click();
    harness.run();
    // 1 度打つと、次の機会に読む。
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    assert!(harness.state().loading());
    harness.run();
    assert!(disabled(&harness));
    // 読んでいる間に打っても、効かない（答えが届いた後に、読み直しを求めない）。
    harness.get_by_label(RELOAD).click();
    harness.run();
    assert_eq!(harness.state_mut().poll(NOW + 2000), None);
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert!(!disabled(&harness));
    assert_eq!(harness.state_mut().poll(NOW + 3000), None);
    // 前の行を出したまま読む（読んでいる字には戻らない）。
    assert!(shown(&harness, "横: 時刻"));
    assert!(!shown(&harness, READING));
}

// ---- 空間の画面 ----

/// 空間の軸の名（既定の割り当て）。
const SPACE_AXES: [&str; 3] = ["X: モデル", "Y: 役割", "Z: 出力トークン"];
/// 選んだ点の盤の題と、選んでいない時の字。
const CHOSEN: &str = "選んだ点";
const CHOOSE_HINT: &str = "点をクリックすると、ここに中身を出す";

/// 見本の点 2（`tpm.1`・2026-11-28 09:00・claude-opus-5-5・main。行 3 の 1 行だけ）の鍵の字と、盤に出る中身の字。
const KEY_2: &str = "2993094/claude-opus-5-5/tpm.1/main";
const FIELDS_2: [&str; 9] = [
    "2026-11-28 09:00",
    "$2.50",
    "4,000",
    "150,000",
    "120,000",
    // 金額の内訳（cache 読み・cache 書き・出力・入力）。
    "$2.00",
    "$0.20",
    "$0.30",
    "$0.0001",
];

/// 空間の画面で、読めた見本を出した画面。
fn space(answer: Frame) -> Harness<'static, App> {
    let mut harness = loaded(answer);
    press(&mut harness, "空間");
    harness
}

/// 最後に描いた空間の、点 `i` の画面の上の位置。
fn spot(harness: &Harness<'_, App>, i: usize) -> Pos2 {
    let at = harness.state().spot(i);
    assert!(at.is_some(), "点 {i} が空間に写る");
    at.unwrap()
}

/// 最後に描いた空間の、点 `i` の深さ。
fn depth(harness: &Harness<'_, App>, i: usize) -> f32 {
    let d = harness.state().depth(i);
    assert!(d.is_some(), "点 {i} の深さが在る");
    d.unwrap()
}

/// 指を `at` に乗せて、押して離す。
fn click_at(harness: &mut Harness<'_, App>, at: Pos2) {
    harness.hover_at(at);
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
}

/// 表の行 `key` を押す。行の真ん中でなく左の端の近くを押す（行の真ん中は、欄の境の幅を替える取っ手に当たりうる）。
fn click_row(harness: &mut Harness<'_, App>, key: &str) {
    let row = harness.get_by_label(key).rect();
    click_at(harness, pos2(row.left() + 20.0, row.center().y));
}

/// 指を `at` に乗せて、2 度続けて押す（同じ枠の内で押すので、間は 2 度押しの限りより短い）。
fn double_click_at(harness: &mut Harness<'_, App>, at: Pos2) {
    harness.hover_at(at);
    harness.run();
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness
        .input_mut()
        .events
        .extend([button(true), button(false), button(true), button(false)]);
    harness.run();
}

/// 空間の真ん中あたり（左の盤・右の盤・上の帯の外）。
const MIDDLE: Pos2 = pos2(640.0, 450.0);

/// `from` から `by` だけ引く。
fn drag(harness: &mut Harness<'_, App>, from: Pos2, by: egui::Vec2) {
    harness.hover_at(from);
    harness.drag_at(from);
    for k in 1..=8 {
        harness.hover_at(from + by * (k as f32 / 8.0));
    }
    harness.drop_at(from + by);
    harness.run();
}

/// 指を `at` に乗せて、輪を上へ回す。
fn wheel_at(harness: &mut Harness<'_, App>, at: Pos2, up: f32) {
    harness.hover_at(at);
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, up),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run();
}

/// 引いて回した目（既定の目とは違う）。
fn turned(harness: &mut Harness<'_, App>) -> Eye {
    drag(harness, MIDDLE, vec2(120.0, 40.0));
    let eye = harness.state().eye();
    assert_ne!(eye, Eye::default(), "引くと目が回る");
    eye
}

/// 見本の答えの JSON の、前に行を 1 つ足す（新しいセッション `new.1`。前から在った点の並びの番号が 1 つずれる）。
fn with_new_row_first() -> Frame {
    let mut json = sample();
    json["sessions"]
        .as_array_mut()
        .unwrap()
        .push(json!("new.1"));
    let row = [
        ("t", json!("2026-11-28T08:00:00Z")),
        ("session", json!(2)),
        ("model", json!(1)),
        ("role", json!(0)),
        ("key", json!(0)),
        ("agent", json!(0)),
        ("costMicroUsd", json!(70_000)),
        ("inputTokens", json!(5)),
        ("outputTokens", json!(70)),
        ("cacheReadTokens", json!(700)),
        ("cacheWriteTokens", json!(7)),
        ("cacheReadCostMicroUsd", json!(0)),
        ("cacheWriteCostMicroUsd", json!(0)),
        ("outputCostMicroUsd", json!(0)),
        ("inputCostMicroUsd", json!(0)),
        ("apiRequestCount", json!(1)),
        ("peakTotalInputTokens", json!(7000)),
    ];
    for (column, value) in row {
        json["rows"][column]
            .as_array_mut()
            .unwrap()
            .insert(0, value);
    }
    answer(json)
}

/// 見本の答えから、行 `k` を除く。
fn without_row(k: usize) -> Frame {
    let mut json = sample();
    for (_, column) in json["rows"].as_object_mut().unwrap() {
        column.as_array_mut().unwrap().remove(k);
    }
    answer(json)
}

#[test]
fn 画面を切り替えると_軸の名が替わり_散布図に戻すと元の軸の名() {
    let mut harness = loaded(answer(sample()));
    assert_eq!(harness.state().screen(), Screen::Scatter);
    assert!(shown(&harness, "散布図") && shown(&harness, "空間"));
    assert!(shown(&harness, "横: 時刻"));
    press(&mut harness, "空間");
    assert_eq!(harness.state().screen(), Screen::Space);
    for label in SPACE_AXES {
        assert!(shown(&harness, label), "{label}");
    }
    assert!(!shown(&harness, "横: 時刻"));
    assert!(!shown(&harness, "縦: 金額 (USD)"));
    press(&mut harness, "散布図");
    assert_eq!(harness.state().screen(), Screen::Scatter);
    assert!(shown(&harness, "横: 時刻"));
    for label in SPACE_AXES {
        assert!(!shown(&harness, label), "{label}");
    }
}

#[test]
fn 大きさが足さない欄なら_凡例の下に点の中の最大と出し_空間では遠近の注も出す() {
    let mut harness = loaded(answer(sample()));
    assert!(!shown(&harness, "点の中の最大（足した値ではない）"));
    assert!(!shown(&harness, "遠い点ほど小さく描く"));
    choose(&mut harness, "大きさ", "最大の total input tokens");
    assert!(shown(&harness, "大きさ: 最大の total input tokens"));
    assert!(shown(&harness, "点の中の最大（足した値ではない）"));
    assert!(!shown(&harness, "遠い点ほど小さく描く"));
    // 空間の既定の大きさ（リクエスト数）は足す欄なので、遠近の注だけ。
    press(&mut harness, "空間");
    assert!(!shown(&harness, "点の中の最大（足した値ではない）"));
    assert!(shown(&harness, "遠い点ほど小さく描く"));
}

#[test]
fn 空間には_z_軸の選びが在り_既定の割り当ては_モデルと役割と出力トークン_色は金額_大きさはリクエスト数()
 {
    let mut harness = loaded(answer(sample()));
    assert!(!combo(&harness, "Z 軸"), "散布図に Z 軸は無い");
    press(&mut harness, "空間");
    for slot in ["X 軸", "Y 軸", "Z 軸", "色", "大きさ"] {
        assert!(combo(&harness, slot), "{slot}");
    }
    assert_eq!(
        harness.state().space_slots(),
        SpaceSlots {
            x: "model".into(),
            y: "role".into(),
            z: "outputTokens".into(),
            color: "cost".into(),
            size: "apiRequestCount".into(),
            shape: None,
            spacing: Spacings::default(),
            align: Aligns::default(),
        }
    );
    // 凡例の題も、空間の割り当て。
    assert!(shown(&harness, "色: 金額 (USD)"));
    assert!(shown(&harness, "大きさ: リクエスト数"));
    assert!(!shown(&harness, "色: モデル"));
    // 散布図の割り当ては、既定のまま。
    assert_eq!(harness.state().slots(), usage_slots());
}

#[test]
fn 行き来しても_割り当ては画面ごとに残る() {
    let mut harness = loaded(answer(sample()));
    choose(&mut harness, "X 軸", "リクエスト数");
    press(&mut harness, "空間");
    // 空間は、空間の既定の割り当てで始まる（散布図で選んだ物は効かない）。
    assert!(shown(&harness, "X: モデル"));
    choose(&mut harness, "X 軸", "セッション");
    choose(&mut harness, "Z 軸", "最大の total input tokens");
    assert!(shown(&harness, "X: セッション") && shown(&harness, "Z: 最大の total input tokens"));
    press(&mut harness, "散布図");
    assert!(shown(&harness, "横: リクエスト数"));
    assert_eq!(
        harness.state().slots(),
        Slots {
            x: "apiRequestCount".into(),
            ..usage_slots()
        }
    );
    let status = harness.state().status();
    assert_eq!(
        (status.view, status.x.as_str(), status.z.as_str()),
        ("scatter", "apiRequestCount", "")
    );
    press(&mut harness, "空間");
    assert!(shown(&harness, "X: セッション") && shown(&harness, "Z: 最大の total input tokens"));
    assert_eq!(
        harness.state().space_slots(),
        SpaceSlots {
            x: "session".into(),
            z: "peakTotalInputTokens".into(),
            ..usage_space()
        }
    );
    let status = harness.state().status();
    assert_eq!(
        (
            status.view,
            status.x.as_str(),
            status.y.as_str(),
            status.z.as_str()
        ),
        ("space", "session", "role", "peakTotalInputTokens")
    );
}

#[test]
fn 空間の今の状態の印_画面と_z_と描き手は空間の時だけ() {
    let opened = space(answer(sample()));
    assert_eq!(
        opened.state().status(),
        Status {
            state: "ready",
            rows: 5,
            points: 4,
            view: "space",
            x: "model".to_owned(),
            y: "role".to_owned(),
            color: "cost".to_owned(),
            size: "apiRequestCount".to_owned(),
            shape: String::new(),
            shape_steps: String::new(),
            z: "outputTokens".to_owned(),
            x_scale: "",
            y_scale: "",
            z_scale: "log",
            bands: "xy".to_owned(),
            scatter_bands: String::new(),
            align: String::new(),
            align_note: "none",
            selected: String::new(),
            terms: String::new(),
            links: String::new(),
            renderer: "painter",
            look: "full",
            fps: String::new(),
            gpu_ms: String::new(),
            settled: "true",
            drawn: 4,
            probe: opened.state().status().probe.clone(),
            probe_color: opened.state().status().probe_color.clone(),
            probe_floor: opened.state().status().probe_floor.clone(),
            probe_outside: String::new(),
            origin: opened.state().status().origin.clone(),
            window: String::new(),
            playing: false,
            inside: 4,
            listed: 4,
            filter: String::new(),
            truncated: "false",
            panes: "space".to_owned(),
            sheet: "shut",
            sort: "-cost".to_owned(),
            eye: "-0.62,0.42,6.60".to_owned(),
            as_of: "2026-11-28T12:34:56.789Z".to_owned(),
            lang: "ja",
            source: "castlist".to_owned(),
            sources: String::new(),
            sources_at: String::new(),
            choices_at: String::new(),
            kind: "source",
            joined: String::new(),
            // castlist の使用量の frame は、出来事の表との結び usage-events を述べる（点の種類の段に出る）。
            kinds: "usage-events,usage-work".to_owned(),
            kinds_at: "53.2,84.0;161.8,84.0;69.5,107.0".to_owned(),
            unmatched: String::new(),
            raw_rows: String::new(),
            join_failure: "",
            refresh: "10",
            read: "full",
            full_at: "2026-11-28T12:34:56Z".to_owned(),
            settings: "shut",
            gear_at: opened.state().status().gear_at,
            lang_at: opened.state().status().lang_at,
            refresh_at: String::new(),
            cut_by: "",
            read_limit: "stop",
            follow: "",
            follows: 0,
            stop_at: String::new(),
            retry_at: String::new(),
            topics_at: String::new(),
            read_limit_at: String::new(),
        }
    );
    assert!(
        !opened.state().status().origin.is_empty(),
        "空間では原点の印を書く"
    );
    // 初めの状態で空間を開く。x などは空間の割り当てに効く（列を知ってから、初めの答えが届いた時に当てる）。
    let mut app = starting("#view=space&x=role&z=apiRequestCount");
    assert_eq!(app.screen(), Screen::Space);
    assert_eq!(app.slots(), Slots::default());
    assert!(app.poll(NOW).is_some());
    assert_eq!(app.status().state, "loading");
    app.loaded(&answer(sample()));
    let status = app.status();
    assert_eq!(
        (
            status.state,
            status.view,
            status.x.as_str(),
            status.y.as_str(),
            status.z.as_str(),
            status.color.as_str(),
            status.size.as_str(),
            status.renderer
        ),
        (
            "ready",
            "space",
            "role",
            "role",
            "apiRequestCount",
            "cost",
            "apiRequestCount",
            "painter"
        )
    );
    let harness = harness(app);
    for label in ["X: 役割", "Y: 役割", "Z: リクエスト数"] {
        assert!(shown(&harness, label), "{label}");
    }
}

/// セッションが `n` 人の答え（セッションごとに 1 行。モデルは 2 つを回して当てる）。
fn cast(n: usize) -> Frame {
    let mut json = sample();
    let ts: Vec<String> = (0..n)
        .map(|k| {
            format!(
                "2026-11-{:02}T{:02}:{:02}:00Z",
                20 + k / 144,
                k / 6 % 24,
                k % 6 * 10
            )
        })
        .collect();
    json["sessions"] = json!((0..n).map(|k| format!("a.{k}")).collect::<Vec<_>>());
    let rows = json["rows"].as_object_mut().unwrap();
    let names = ["session", "model", "role", "key", "agent", "t"];
    for (name, column) in rows.iter_mut() {
        *column = match name.as_str() {
            "t" => json!(ts),
            "session" => json!((0..n).collect::<Vec<_>>()),
            "model" => json!((0..n).map(|k| k % 2).collect::<Vec<_>>()),
            _ if names.contains(&name.as_str()) => json!(vec![0; n]),
            _ => json!((0..n).map(|k| 1000 * (k + 1)).collect::<Vec<_>>()),
        };
    }
    answer(json)
}

#[test]
fn 空間のカテゴリの軸に帯を描き_軸の名にずらしの注_回しても替わらない() {
    let mut harness = space(answer(sample()));
    // 既定の割り当て: X モデル・Y 役割（名が 2 つずつ）・Z 出力トークン（数）。
    assert_eq!(harness.state().status().bands, "xy");
    let x = axis_label(&harness, "X: モデル").expect("X の名");
    assert_eq!(x, "X: モデル（ずらして表示）");
    let z = axis_label(&harness, "Z: 出力トークン").expect("Z の名");
    assert!(!z.contains("ずらして表示"), "{z}");
    // 回しても寄っても、帯の軸は替わらない（既定の目で量る）。
    turned(&mut harness);
    wheel_at(&mut harness, MIDDLE, 400.0);
    assert_eq!(harness.state().status().bands, "xy");
}

#[test]
fn 空間の名の多い軸には帯を描かないが_注は出す() {
    let mut app = starting("#view=space&x=session&y=model&z=cost");
    assert!(app.poll(NOW).is_some());
    app.loaded(&cast(40));
    let many = harness(app);
    // セッション 40 人の X は区画が細いので描かない。モデル 2 つの Y は描く。
    assert_eq!(many.state().status().bands, "y");
    assert!(shown(&many, "X: セッション（ずらして表示）"));
    // セッションが 3 人なら描く。
    let mut app = starting("#view=space&x=session&y=model&z=cost");
    assert!(app.poll(NOW).is_some());
    app.loaded(&cast(3));
    let few = harness(app);
    assert_eq!(few.state().status().bands, "xy");
    // Z がカテゴリの軸でも描く（X の金額は数なので描かない）。
    let mut app = starting("#view=space&x=cost&y=model&z=role");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let z = harness(app);
    assert_eq!(z.state().status().bands, "yz");
}

#[test]
fn 散布図のカテゴリの軸は名の周りにずらし_帯を描き_軸の名に注() {
    let mut app = starting("#x=model&y=cost");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let harness = harness(app);
    // 横のモデル（名 2 つ）は帯を描く。縦の金額は数なので描かない。
    assert_eq!(harness.state().status().scatter_bands, "x");
    assert!(shown(&harness, "横: モデル（ずらして表示）"));
    let y = axis_label(&harness, "縦: 金額 (USD)").expect("縦の名");
    assert!(!y.contains("ずらして表示"), "{y}");
    // 点は名の周りに散る: 見本の 4 点（opus が 3 点・haiku が 1 点）の横の位置はみな違い（散らす前は、同じ名の点は
    // 同じ横の位置だった）、いちばん広い間が、opus の 3 点と haiku の 1 点を分ける（散らしは区画の内）。
    let mut xs: Vec<f32> = (0..4)
        .map(|i| harness.state().scatter_spot(i).expect("点の位置").x)
        .collect();
    xs.sort_by(f32::total_cmp);
    assert!(xs.windows(2).all(|w| w[1] - w[0] > 0.5), "{xs:?}");
    let gaps: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let widest = gaps.iter().copied().fold(0.0, f32::max);
    assert!(
        widest == gaps[0] || widest == gaps[2],
        "いちばん広い間が 3 点と 1 点を分ける: {xs:?}"
    );
}

#[test]
fn 散布図の名の字が出ない軸には帯を描かず_寄せて字が出ると描く() {
    // セッション 3 人は、区画が広く名の字が出るので描く。
    let mut app = starting("#x=session&y=cost");
    assert!(app.poll(NOW).is_some());
    app.loaded(&cast(3));
    assert_eq!(harness(app).state().status().scatter_bands, "x");
    // セッション 40 人は、区画が横 60 点に満たず名の字が出ないので描かない（注は出す）。
    let mut app = starting("#x=session&y=cost");
    assert!(app.poll(NOW).is_some());
    app.loaded(&cast(40));
    let mut many = harness(app);
    assert_eq!(many.state().status().scatter_bands, "");
    assert!(shown(&many, "横: セッション（ずらして表示）"));
    // 寄せると、区画が広がって字が出るので、帯も出る（今の範囲で量る。空間と違う）。
    let frame = many.state().scatter_frame().expect("散布図の枠");
    let before = many.state().bounds().expect("図の範囲");
    many.hover_at(frame.center());
    for _ in 0..6 {
        many.event(Event::Zoom(2.0));
        many.run();
    }
    let after = many.state().bounds().expect("図の範囲");
    assert!(
        after[1] - after[0] < (before[1] - before[0]) / 4.0,
        "寄った: {before:?} → {after:?}"
    );
    assert_eq!(many.state().status().scatter_bands, "x");
    // 空間の時は、散布図の印は空。
    let few = space(answer(sample()));
    assert_eq!(few.state().status().scatter_bands, "");
}

#[test]
fn 押した点の中身を右の盤に出し_鍵を印に書く() {
    let mut harness = space(answer(sample()));
    assert!(shown(&harness, CHOSEN));
    assert!(shown(&harness, CHOOSE_HINT));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
    for field in FIELDS_2 {
        assert!(shown(&harness, field), "{field}");
    }
    assert!(!shown(&harness, CHOOSE_HINT));
    // 選びは画面の物: 散布図にしても、選んだ点の盤と印は残る。空間に戻しても、選んだまま。
    press(&mut harness, "散布図");
    assert_eq!(
        (shown(&harness, CHOSEN), harness.state().status().selected),
        (true, KEY_2.to_owned())
    );
    press(&mut harness, "空間");
    assert_eq!(harness.state().status().selected, KEY_2);
    // 点の無い所を押しても、選びは外さない（点から遠い、空間の隅）。外すのは Esc。
    let spots: Vec<Pos2> = (0..4).map(|i| spot(&harness, i)).collect();
    let far = |p: &Pos2| {
        spots
            .iter()
            .map(|s| s.distance(*p))
            .fold(f32::MAX, f32::min)
    };
    // 空間の枚の隅（上の tab の箱の中。下の表の枚より上）。
    let corner = [
        pos2(260.0, 140.0),
        pos2(1020.0, 140.0),
        pos2(260.0, 470.0),
        pos2(1020.0, 470.0),
    ]
    .into_iter()
    .max_by(|a, b| far(a).total_cmp(&far(b)))
    .unwrap();
    assert!(far(&corner) > 40.0, "{corner:?} は点から遠い");
    click_at(&mut harness, corner);
    assert_eq!(
        harness.state().status().selected,
        KEY_2,
        "点の無い所の押しでは外さない"
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().status().selected, "", "Esc で外す");
    assert!(shown(&harness, CHOOSE_HINT));
}

#[test]
fn 点を選び_何も無い所を_2_度押すと_目は戻り_選びは残る() {
    let mut harness = space(answer(sample()));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
    turned(&mut harness);
    // 今の目で、どの点からも遠い所（空間の隅）を探して、2 度押す。
    let spots: Vec<Pos2> = (0..4).map(|i| spot(&harness, i)).collect();
    let far = |p: &Pos2| {
        spots
            .iter()
            .map(|s| s.distance(*p))
            .fold(f32::MAX, f32::min)
    };
    // 空間の枚の隅（上の tab の箱の中。下の表の枚より上）。
    let corner = [
        pos2(260.0, 140.0),
        pos2(1020.0, 140.0),
        pos2(260.0, 470.0),
        pos2(1020.0, 470.0),
    ]
    .into_iter()
    .max_by(|a, b| far(a).total_cmp(&far(b)))
    .unwrap();
    assert!(far(&corner) > 40.0, "{corner:?} は点から遠い");
    double_click_at(&mut harness, corner);
    assert_eq!(harness.state().eye(), Eye::default(), "目は既定に戻る");
    assert_eq!(harness.state().status().selected, KEY_2, "選びは残る");
}

#[test]
fn 空間で描いた点の数を持ち_散布図では_散布図で描いた点の数() {
    let harness = space(answer(sample()));
    let status = harness.state().status();
    assert_eq!(status.points, 4);
    assert_eq!(
        status.drawn, 4,
        "既定の目では、箱の中の点はみな写って描かれる"
    );
    // いちばん手前に描いた点の中心: 4 点のうち目に近い点の、写った位置（印の字は画面の点の単位の x,y。小数 1 桁）。
    let nearest = (0..4)
        .min_by(|a, b| depth(&harness, *a).total_cmp(&depth(&harness, *b)))
        .unwrap();
    let at = spot(&harness, nearest);
    assert_eq!(status.probe, format!("{:.1},{:.1}", at.x, at.y));
    // その点の色は、凡例の色（連なる色の 1 つ）を `#rrggbb` で。
    assert!(status.probe_color.starts_with('#') && status.probe_color.len() == 7);
    let mut harness = harness;
    press(&mut harness, "散布図");
    // 散布図で描いた点の数（4 点とも図の枠の内で、絞りも無い）。
    assert_eq!(harness.state().status().drawn, 4);
    assert_eq!(harness.state().status().probe, "");
}

#[test]
fn 引くと回り_輪で寄り_2_度押すと目が既定に戻る() {
    let mut harness = space(answer(sample()));
    assert_eq!(harness.state().eye(), Eye::default());
    let eye = turned(&mut harness);
    // 右へ引くと、水平の角が増える（掴んで回す向き）。下へ引くと、上から見下ろす向き。
    assert!(eye.yaw() > Eye::default().yaw(), "{eye:?}");
    assert!(eye.pitch() > Eye::default().pitch(), "{eye:?}");
    wheel_at(&mut harness, MIDDLE, 120.0);
    assert!(
        harness.state().eye().distance() < eye.distance(),
        "輪を上へ回すと寄る: {:?}",
        harness.state().eye()
    );
    double_click_at(&mut harness, MIDDLE);
    assert_eq!(harness.state().eye(), Eye::default());
}

#[test]
fn 空間の欄を替えると目は既定に戻り_読み直しと期間の替わりでは保つ() {
    let mut harness = space(answer(sample()));
    let eye = turned(&mut harness);
    // 読み直し: 目を保つ。
    press(&mut harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert_eq!(harness.state().eye(), eye, "読み直し");
    // 期間の替わり: 目を保つ。
    press(&mut harness, "7 日");
    assert!(harness.state_mut().poll(NOW + 2000).is_some());
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert_eq!(harness.state().eye(), eye, "期間の替わり");
    // 画面を行き来しても、目を保つ。
    press(&mut harness, "散布図");
    press(&mut harness, "空間");
    assert_eq!(harness.state().eye(), eye, "画面の行き来");
    // 空間の欄を替える: 既定に戻す。
    choose(&mut harness, "Z 軸", "最大の total input tokens");
    assert_eq!(harness.state().eye(), Eye::default(), "欄の替わり");
}

/// 刻み方の button の数（「log」と「等間隔」は、数の欄の軸ごとに 1 組）。
fn spacing_buttons(harness: &Harness<'_, App>) -> usize {
    harness.query_all_by_label("等間隔").count()
}

#[test]
fn 刻み方の_button_は数の欄の軸だけに在り_押すと座標が替わり_欄を替えると既定に戻る() {
    let mut harness = loaded(answer(sample()));
    // 散布図の初め: X は時刻（数でない）、Y は金額。button は Y の 1 組だけ。
    assert_eq!(spacing_buttons(&harness), 1);
    let status = harness.state().status();
    assert_eq!((status.x_scale, status.y_scale), ("", "log"));
    let before = harness.state().bounds();
    press(&mut harness, "等間隔");
    let status = harness.state().status();
    assert_eq!((status.x_scale, status.y_scale), ("", "linear"));
    assert_eq!(
        harness.state().slots().y_axis(usage()),
        usage().axis(("cost", Spacing::Linear))
    );
    // 座標が替わるので、図の範囲は新しい座標の初めに戻る。
    harness.run();
    assert_ne!(harness.state().bounds(), before, "範囲");
    // log に戻せる。
    press(&mut harness, "log");
    assert_eq!(harness.state().status().y_scale, "log");
    press(&mut harness, "等間隔");
    // X も数の欄にすれば、button は 2 組。
    choose(&mut harness, "X 軸", "最大の total input tokens");
    assert_eq!(spacing_buttons(&harness), 2);
    assert_eq!(harness.state().status().x_scale, "linear");
    // Y の欄を替えると、刻み方はその欄の既定に戻る（リクエスト数は log）。
    choose(&mut harness, "Y 軸", "リクエスト数");
    assert_eq!(harness.state().status().y_scale, "log");
    // カテゴリにすれば、その軸の button は無くなる。
    choose(&mut harness, "Y 軸", "モデル");
    assert_eq!(spacing_buttons(&harness), 1);
    assert_eq!(harness.state().status().y_scale, "");
}

#[test]
fn 空間で刻み方だけを替えると目は保ち_点は作り直す() {
    let mut harness = space(answer(sample()));
    // 空間の初め: X はモデル、Y は役割、Z は出力トークン。button は Z の 1 組だけ。
    assert_eq!(spacing_buttons(&harness), 1);
    assert_eq!(harness.state().status().z_scale, "log");
    let eye = turned(&mut harness);
    let before = harness.state().spot(0);
    press(&mut harness, "等間隔");
    harness.run();
    assert_eq!(harness.state().status().z_scale, "linear");
    assert_eq!(
        harness.state().space_slots().axes(usage()).z,
        usage().axis(("outputTokens", Spacing::Linear))
    );
    assert_eq!(harness.state().eye(), eye, "刻み方だけの替わりでは目を保つ");
    assert_ne!(harness.state().spot(0), before, "点の位置が替わる");
    // 散布図の割り当ての刻み方は替わらない。
    assert_eq!(harness.state().slots(), usage_slots());
}

#[test]
fn 選んだ点は鍵で持ち_前に行が足された答えでも同じ点_その点が無くなれば選びを外す() {
    let mut harness = space(answer(sample()));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
    // 前に行が 1 つ足された答え: 点の並びの番号は 1 つずれるが、同じ点を選んだまま。
    press(&mut harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&with_new_row_first());
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.rows, status.points), (6, 5));
    assert_eq!(status.selected, KEY_2);
    for field in FIELDS_2 {
        assert!(shown(&harness, field), "{field}");
    }
    // その点（行 3 の 1 行だけ）が無い答え: 選びを外す。
    press(&mut harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 2000).is_some());
    harness.state_mut().loaded(&without_row(3));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.rows, status.points), (4, 3));
    assert_eq!(status.selected, "");
    assert!(shown(&harness, CHOOSE_HINT));
    assert!(!shown(&harness, "4,000"));
}

#[test]
fn 空間でも_行が_0_の時はその旨の字_知らせの帯も出す() {
    let harness = space(empty());
    assert!(shown(&harness, NO_ROWS));
    for label in SPACE_AXES {
        assert!(!shown(&harness, label), "{label}");
    }
    assert!(combo(&harness, "Z 軸"));
    assert_eq!(harness.state().status().view, "space");
    // 途中までの帯と、届かない時の帯。
    let mut harness = space(cut("pages"));
    assert!(shown(
        &harness,
        "途中まで: castlist の答えは途中までです。期間を短くすると、全部を読めることがあります。"
    ));
    assert!(shown(&harness, "X: モデル"));
    assert!(harness.state_mut().poll(NOW + REFRESH_MS).is_some());
    harness.state_mut().failed(Failure::Source);
    harness.run();
    assert!(shown(
        &harness,
        "castlist に届きません（サーバーが castlist に聞けません）。出しているのは、2026-11-28 12:34 UTC に読めた行です。"
    ));
    assert!(shown(&harness, "X: モデル"));
}

/// 描き手が受けた点の、形の番号（形を選んでいなければ無い）・半径・絵が入る円の半径。
type Solids = (Option<Vec<u8>>, Vec<f32>, Vec<f32>);

/// 描き手が受けた 1 枚。
#[derive(Clone, Debug)]
struct Drawn {
    rect: egui::Rect,
    matrix: Matrix,
    distance: f32,
    /// 点を受けた枚だけ、その点の位置。
    fresh: Option<Vec<[f32; 3]>>,
    /// 点を受けた枚だけ、その点の形と大きさ。
    solid: Option<Solids>,
    /// GPU の長さを測るように言われたか（描く速さの板を開いている間だけ）。
    timed: bool,
}

/// 受けた枚と、手放すように言われた回数を控えるだけの描き手（GPU の描き手の代わり。点は描かない）。
#[derive(Clone, Debug, Default)]
struct Recorder(Arc<Mutex<Vec<Drawn>>>, Arc<Mutex<usize>>);

impl Renderer for Recorder {
    fn draw(&mut self, _painter: &egui::Painter, scene: Scene<'_>) {
        self.0.lock().unwrap().push(Drawn {
            rect: scene.rect,
            matrix: scene.matrix,
            distance: scene.distance,
            fresh: scene.fresh.then(|| scene.dots.at.clone()),
            solid: scene
                .fresh
                .then_some(scene.dots)
                .map(|dots| (dots.form.clone(), dots.radius.clone(), dots.reach.clone())),
            timed: scene.timed,
        });
    }

    fn release(&mut self) {
        *self.1.lock().unwrap() += 1;
    }
}

impl Recorder {
    /// 前に見た後に受けた枚の数と、その中で点を受けた枚の点の数（受けた順）。見た枚は捨てる。
    fn take(&self) -> (usize, Vec<usize>) {
        let drawn: Vec<Drawn> = self.0.lock().unwrap().drain(..).collect();
        let sent = drawn
            .iter()
            .filter_map(|d| d.fresh.as_ref().map(Vec::len))
            .collect();
        (drawn.len(), sent)
    }

    /// 最後に受けた枚と、それまでに最後に受けた点の位置。
    fn last(&self) -> Option<(Drawn, Vec<[f32; 3]>)> {
        let drawn = self.0.lock().unwrap();
        let last = drawn.last()?.clone();
        let at = drawn.iter().rev().find_map(|d| d.fresh.clone())?;
        Some((last, at))
    }
}

/// 描き手を渡して、空間で開き、見本の答えを読んだ画面。
fn handed(recorder: &Recorder) -> Harness<'static, App> {
    let mut app = starting("#view=space").with_renderer(Box::new(recorder.clone()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    harness(app)
}

#[test]
fn 描き手を渡すと_空間の点はそれが描き_印は_gpu() {
    let recorder = Recorder::default();
    let mut harness = handed(&recorder);
    let status = harness.state().status();
    assert_eq!((status.renderer, status.drawn), ("gpu", 4));
    let (frames, sent) = recorder.take();
    assert_eq!(
        (frames > 0, sent),
        (true, vec![4]),
        "初めの枚で、4 つの点を受ける"
    );
    // 散布図には、描き手を使わない（印も空）。
    // 切り替えを押す間の枚は、まだ空間を描くので捨て、散布図で欄を選び替える間に呼ばれないことを見る。
    press(&mut harness, "散布図");
    assert_eq!(harness.state().status().renderer, "");
    recorder.take();
    choose(&mut harness, "色", "役割");
    assert_eq!(recorder.take(), (0, vec![]), "散布図では描き手を呼ばない");
    press(&mut harness, "空間");
    assert_eq!(harness.state().status().renderer, "gpu");
    // 描き手を渡さない画面は Painter で描く（印は painter）。
    assert_eq!(space(answer(sample())).state().status().renderer, "painter");
}

/// 今の環境で描けない描き手。
#[derive(Debug)]
struct Unable;

impl Renderer for Unable {
    fn able(&self) -> bool {
        false
    }

    fn draw(&mut self, _painter: &egui::Painter, _scene: Scene<'_>) {
        panic!("描けない描き手は呼ばない");
    }

    fn release(&mut self) {}
}

#[test]
fn 点を描けない環境では_空間にその旨だけを出し_散布図は使える() {
    const UNABLE: &str = "このブラウザでは 3D を描けません（WebGL2 の EXT_color_buffer_float が要ります）。散布図と表は使えます。";
    let mut app = starting("#view=space&draw=lite").with_renderer(Box::new(Unable));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    assert!(shown(&harness, UNABLE));
    for label in SPACE_AXES {
        assert!(!shown(&harness, label), "{label}");
    }
    let status = harness.state().status();
    assert_eq!((status.look, status.drawn), ("none", 0));
    assert_eq!((status.probe, status.origin), Default::default());
    // 押しても、点は選ばれない。
    click_at(&mut harness, MIDDLE);
    assert_eq!(harness.state().status().selected, "");
    press(&mut harness, "散布図");
    assert!(!shown(&harness, UNABLE));
    assert_eq!(harness.state().status().points, 4);
    assert_eq!(harness.state().status().look, "");
}

/// software で描く環境の描き手。
#[derive(Debug)]
struct Software;

impl Renderer for Software {
    fn slow(&self) -> bool {
        true
    }

    fn draw(&mut self, _painter: &egui::Painter, _scene: Scene<'_>) {}
}

const LOWERED: &str = "描くのが遅いので、軽い描き方にしています";

#[test]
fn 描き方を選ぶと_その描き方で描き_url_に残る() {
    let mut harness = handed(&Recorder::default());
    let now = |harness: &Harness<'_, App>| (harness.state().status().look, url(harness));
    assert_eq!(now(&harness), ("full", "#view=space".to_owned()));
    press(&mut harness, "軽い");
    assert_eq!(now(&harness), ("lite", "#view=space&draw=lite".to_owned()));
    press(&mut harness, "きれい");
    assert_eq!(now(&harness), ("full", "#view=space&draw=full".to_owned()));
    press(&mut harness, "自動");
    assert_eq!(now(&harness), ("full", "#view=space".to_owned()));
    // 散布図の時は、選びを出さない。
    press(&mut harness, "散布図");
    assert!(!shown(&harness, "描き方"));
}

#[test]
fn software_で描く環境では_自動なら軽い描き方から始め_選べばきれいに描く() {
    let mut app = starting("#view=space").with_renderer(Box::new(Software));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    assert_eq!(harness.state().status().look, "lite");
    assert!(shown(&harness, LOWERED));
    press(&mut harness, "きれい");
    assert_eq!(harness.state().status().look, "full");
    assert!(!shown(&harness, LOWERED));
}

#[test]
fn 目を回す間のコマが遅ければ_自動で軽い描き方に替わる() {
    // 1 コマ 40 ミリ秒（25 枚/秒）と、16 ミリ秒（60 枚/秒）の画面を回す。軽くしても 40 ミリ秒のままなら、きれいな描き方に戻す。
    for (step, turns, look) in [
        (0.040, 100, "lite"),
        (0.040, 200, "full"),
        (0.016, 200, "full"),
    ] {
        let mut app = starting("#view=space").with_renderer(Box::new(Recorder::default()));
        assert!(app.poll(NOW).is_some());
        app.loaded(&answer(sample()));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .with_step_dt(step)
            .allow_missing_glyphs()
            .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
        harness.run();
        assert_eq!(harness.state().status().look, "full");
        harness.event(Event::PointerMoved(MIDDLE));
        harness.event(Event::PointerButton {
            pos: MIDDLE,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        for k in 0..turns {
            let off = if k % 2 == 0 { 20.0 } else { 40.0 };
            harness.event(Event::PointerMoved(MIDDLE + vec2(off, 0.0)));
            harness.step();
        }
        assert_eq!(
            harness.state().status().look,
            look,
            "1 コマ {step} 秒で {turns} 枚"
        );
        // 止めても、替わらない。
        harness.run();
        assert_eq!(harness.state().status().look, look);
        assert_eq!(shown(&harness, LOWERED), look == "lite");
    }
}

#[test]
fn 描き手に点を送るのは_答えか割り当てが替わった時だけ_毎枚は目の行列だけ() {
    let recorder = Recorder::default();
    let mut harness = handed(&recorder);
    assert_eq!(recorder.take().1, vec![4], "初めの答え");
    // 目を回す・寄る・画面を行き来する: 点は送らない（毎枚の行列は受ける）。
    turned(&mut harness);
    wheel_at(&mut harness, MIDDLE, 120.0);
    press(&mut harness, "散布図");
    press(&mut harness, "空間");
    let (frames, sent) = recorder.take();
    assert_eq!((frames > 0, sent), (true, vec![]), "目を動かした枚");
    // 読み直しの答え（行が 1 つ増えた）: 送る。
    press(&mut harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&with_new_row_first());
    harness.run();
    assert_eq!(recorder.take().1, vec![5], "読み直しの答え");
    // 空間の欄の替わり: 送る。
    choose(&mut harness, "Z 軸", "最大の total input tokens");
    assert_eq!(recorder.take().1, vec![5], "欄の替わり");
    // 散布図の欄の替わりでは、空間の点は替わらないので送らない。
    press(&mut harness, "散布図");
    choose(&mut harness, "色", "役割");
    press(&mut harness, "空間");
    let (frames, sent) = recorder.take();
    assert_eq!((frames > 0, sent), (true, vec![]), "散布図の欄の替わり");
}

#[test]
fn 描き手が受ける行列は芯の目の行列で_それで写した位置が画面の点の位置() {
    let recorder = Recorder::default();
    let mut harness = handed(&recorder);
    turned(&mut harness);
    let last = recorder.last();
    assert!(last.is_some(), "描き手が、点と目の行列を受けている");
    let (drawn, at) = last.unwrap();
    let eye = harness.state().eye();
    let area = Rect::new(
        [drawn.rect.left(), drawn.rect.top()],
        [drawn.rect.right(), drawn.rect.bottom()],
    );
    assert_eq!(drawn.matrix, eye.matrix(area.aspect()));
    assert_eq!(drawn.distance, eye.distance());
    for (i, p) in at.iter().enumerate() {
        let s = project(&drawn.matrix, *p, area).map(|s| pos2(s.x, s.y));
        assert_eq!(s, harness.state().spot(i), "点 {i}");
    }
    // 描き手で描いても、点は押して選べる（選びは CPU の写し）。
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
}

/// `data-origin` の字（`x,y`）を位置にする。空なら無い。
fn origin_at(harness: &Harness<'_, App>) -> Option<Pos2> {
    let text = harness.state().status().origin;
    let (x, y) = text.split_once(',')?;
    Some(pos2(x.parse().ok()?, y.parse().ok()?))
}

#[test]
fn 原点の印は_芯の原点を目の行列で写した所で_回すと動き_2_度押すと戻る_散布図では空() {
    let recorder = Recorder::default();
    let mut harness = handed(&recorder);
    let first = origin_at(&harness);
    assert!(first.is_some(), "空間では原点の印を書く");
    let eye = turned(&mut harness);
    let (drawn, _) = recorder.last().unwrap();
    let area = Rect::new(
        [drawn.rect.left(), drawn.rect.top()],
        [drawn.rect.right(), drawn.rect.bottom()],
    );
    assert_eq!(drawn.matrix, eye.matrix(area.aspect()));
    let want = project(&drawn.matrix, ORIGIN, area).map(|s| pos2(s.x, s.y));
    let got = origin_at(&harness);
    assert!(want.is_some() && got.is_some());
    // 印の字は小数 1 桁まで。
    assert!(
        (want.unwrap() - got.unwrap()).length() < 0.1,
        "{want:?} と {got:?}"
    );
    assert!((got.unwrap() - first.unwrap()).length() > 1.0, "回すと動く");
    double_click_at(&mut harness, MIDDLE);
    assert_eq!(origin_at(&harness), first, "2 度押すと戻る");
    // 散布図だけを見ている時は空。
    press(&mut harness, "散布図");
    assert_eq!(harness.state().status().origin, "");
}

/// 最後の枚に描いた字（部品の字も、Painter で描いた字も）。
fn drawn_texts(harness: &Harness<'_, App>) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

#[test]
fn 空間の原点には丸だけを描き_字は添えない_軸の名は描く() {
    let harness = space(answer(sample()));
    let texts = drawn_texts(&harness);
    assert!(
        !harness.state().status().origin.is_empty(),
        "原点の丸は描く"
    );
    assert!(
        texts.iter().any(|t| t.starts_with("X ")),
        "矢の先の軸の名は描く: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "原点"),
        "原点に字を添えない: {texts:?}"
    );
}

// ---- タイムライン（棒・時の窓・再生） ----

/// 見本の答えの期間（2026-10-28T12:34:56Z から 31 日）。
fn sample_span() -> Span {
    let ms = |t: &str| (unix(t) * 1000.0) as i64;
    Span {
        from_ms: ms("2026-10-28T12:34:56Z"),
        to_ms: ms("2026-11-28T12:34:56Z"),
    }
}

const DAY: i64 = 24 * 3_600_000;

/// 見本の期間の初めから `days` 日の時刻。
fn day(days: i64) -> i64 {
    sample_span().from_ms + days * DAY
}

/// 窓 `[from_ms, to_ms)`。
fn win(from_ms: i64, to_ms: i64) -> Window {
    Window { from_ms, to_ms }
}

/// 見本の点 2・3（2026-11-28 の 09:00 と 09:30）だけを含む窓。点 0・1（2026-11-27）は外。
const NOV_28: &str = "2026-11-28T00:00:00Z/2026-11-28T12:00:00Z";

/// タイムラインの上の、時刻 `t_ms` の所（棒の枠の高さの真ん中）。
fn strip_at(harness: &Harness<'_, App>, t_ms: i64) -> Pos2 {
    let rect = harness.state().strip();
    assert!(rect.is_some(), "時の帯を描いている");
    let rect = rect.unwrap();
    let span = sample_span();
    let f = (t_ms - span.from_ms) as f32 / span.len() as f32;
    pos2(rect.left() + rect.width() * f, rect.center().y)
}

/// 帯の上の 2 点（画面の点の単位）の間の、時刻の幅の見積もりの誤差の限り（1 点の幅の 2 つ分）。
fn slack(harness: &Harness<'_, App>) -> i64 {
    let width = harness.state().strip().map_or(1.0, |r| r.width());
    2 * (sample_span().len() as f32 / width) as i64
}

/// 窓が `expected` に近い（両端の差が `slack` の内）か。
fn assert_near(actual: Option<Window>, expected: Window, slack: i64) {
    assert!(
        actual.is_some_and(|w| (w.from_ms - expected.from_ms).abs() <= slack
            && (w.to_ms - expected.to_ms).abs() <= slack),
        "窓 {actual:?} が {expected:?} に近い（差 {slack} ms の内）"
    );
}

/// 初めの状態 `hash` で始め、見本の答えを読んだ画面。
fn started(hash: &str) -> Harness<'static, App> {
    let mut app = starting(hash);
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    harness(app)
}

#[test]
fn 時の帯は_どちらの画面でも_棒の幅の字と再生の_button_を出す() {
    let mut harness = loaded(answer(sample()));
    let label = "棒: 金額 (USD)・1 本 3 時間";
    let scatter = (shown(&harness, label), shown(&harness, "▶ 再生"));
    press(&mut harness, "空間");
    let space = (shown(&harness, label), shown(&harness, "▶ 再生"));
    assert_eq!((scatter, space), ((true, true), (true, true)));
    // 7 日の期間の棒は 1 時間。
    press(&mut harness, "7 日");
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    let mut week = sample();
    week["from"] = json!("2026-11-21T12:34:56Z");
    harness.state_mut().loaded(&answer(week));
    harness.run();
    assert!(shown(&harness, "棒: 金額 (USD)・1 本 1 時間"));
}

#[test]
fn 帯の窓の無い所を引くと_窓を作る() {
    let mut harness = loaded(answer(sample()));
    let (from, to) = (strip_at(&harness, day(10)), strip_at(&harness, day(12)));
    drag(&mut harness, to, from - to);
    let slack = slack(&harness);
    assert_near(harness.state().window(), win(day(10), day(12)), slack);
    let window = harness.state().window().unwrap();
    assert_eq!(harness.state().status().window, window.text());
}

#[test]
fn 窓の中を引くと_幅を保って動く() {
    let start = win(day(10), day(12));
    let mut harness = started(&format!("#window={}", start.text()));
    let (at, by) = (strip_at(&harness, day(11)), strip_at(&harness, day(14)));
    drag(&mut harness, at, by - at);
    let slack = slack(&harness);
    assert_near(harness.state().window(), win(day(13), day(15)), slack);
    assert_eq!(
        harness.state().window().map(|w| w.width()),
        Some(start.width()),
        "幅は保つ"
    );
}

#[test]
fn 窓の端の近くを引くと_その端だけ動く() {
    let start = win(day(10), day(12));
    let mut harness = started(&format!("#window={}", start.text()));
    let slack = slack(&harness);
    // 始めの端を前へ。終わりは動かない。
    let (edge, to) = (strip_at(&harness, day(10)), strip_at(&harness, day(8)));
    drag(&mut harness, edge + vec2(2.0, 0.0), to - edge);
    let first = harness.state().window();
    // 終わりの端を後ろへ。始めは動かない。
    let (edge, to) = (strip_at(&harness, day(12)), strip_at(&harness, day(15)));
    drag(&mut harness, edge - vec2(2.0, 0.0), to - edge);
    let second = harness.state().window();
    assert_near(first, win(day(8), day(12)), slack);
    assert_eq!(first.map(|w| w.to_ms), Some(day(12)), "終わりは動かない");
    assert_near(second, win(day(8), day(15)), slack);
    assert_eq!(
        second.map(|w| w.from_ms),
        first.map(|w| w.from_ms),
        "始めは動かない"
    );
}

#[test]
fn 帯を_2_度押すと窓を外す() {
    let start = win(day(10), day(12));
    let mut harness = started(&format!("#window={}", start.text()));
    let before = harness.state().window();
    let at = strip_at(&harness, day(20));
    double_click_at(&mut harness, at);
    assert_eq!((before, harness.state().window()), (Some(start), None));
    assert_eq!(harness.state().status().window, "");
}

#[test]
fn esc_は窓が在れば窓を外し_選びは残す_窓が無ければ選びを外す() {
    let mut app = starting(&format!("#view=space&window={NOV_28}"));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    let before = (
        harness.state().window().is_some(),
        harness.state().status().selected,
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    let first = (harness.state().window(), harness.state().status().selected);
    harness.key_press(egui::Key::Escape);
    harness.run();
    let second = harness.state().status().selected;
    assert_eq!(
        (before, first, second),
        (
            (true, KEY_2.to_owned()),
            (None, KEY_2.to_owned()),
            String::new()
        )
    );
}

#[test]
fn 窓の外の点は_指を乗せても当たらず_押しても選ばない_選んだ点は残す() {
    let mut app = starting(&format!("#view=space&window={NOV_28}"));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    // 窓の内の点 2 を選ぶ。
    let inner = spot(&harness, 2);
    click_at(&mut harness, inner);
    harness.hover_at(inner);
    harness.run();
    let on_inner = harness.state().hovered();
    // 窓の外の点 0 に指を乗せて、押す。
    let outer = spot(&harness, 0);
    harness.hover_at(outer);
    harness.run();
    let on_outer = harness.state().hovered();
    click_at(&mut harness, outer);
    assert_eq!(
        (on_inner, on_outer, harness.state().status().selected),
        (Some(2), None, KEY_2.to_owned())
    );
}

#[test]
fn 窓の内の点の数と_空間の窓の内と外のいちばん手前の点の印() {
    let mut app = starting(&format!("#view=space&window={NOV_28}"));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    // 窓の内（点 2・3）と外（点 0・1）の、いちばん手前（深さがいちばん小さい）の点。
    let front = |harness: &Harness<'_, App>, points: [usize; 2]| {
        let i = points
            .into_iter()
            .min_by(|a, b| depth(harness, *a).total_cmp(&depth(harness, *b)))
            .unwrap();
        let at = spot(harness, i);
        format!("{:.1},{:.1}", at.x, at.y)
    };
    let status = harness.state().status();
    assert_eq!(
        (
            status.window,
            status.inside,
            status.drawn,
            status.probe,
            status.probe_outside
        ),
        (
            NOV_28.to_owned(),
            2,
            4,
            front(&harness, [2, 3]),
            front(&harness, [0, 1])
        )
    );
    // 散布図では、空間の印は空（窓と窓の内の点の数は、どちらの画面でも）。
    press(&mut harness, "散布図");
    let status = harness.state().status();
    assert_eq!(
        (status.inside, status.probe, status.probe_outside),
        (2, String::new(), String::new())
    );
}

#[test]
fn 再生は_始めた後の初めの_poll_では進まず_次から時刻の差で進み_終わりで止まる() {
    let mut harness = loaded(answer(sample()));
    let span = sample_span();
    press(&mut harness, "▶ 再生");
    let stop_shown = shown(&harness, "■ 止める");
    // 窓が無いので、期間の初めから 1 日の幅で始める。始めた後の初めの poll は、前の poll からの時を数えない。
    assert!(harness.state_mut().poll(NOW + 1000).is_none());
    let first = harness.state().window();
    // 次の poll から、時刻の差（200 ミリ秒）の分、期間を 20 秒で渡る速さで進む。
    assert!(harness.state_mut().poll(NOW + 1200).is_none());
    let step = span.len() * 200 / 20_000;
    let second = (
        harness.state().window(),
        harness.state().playing(),
        harness.state().status().playing,
    );
    // 250 ミリ秒ずつ進めると、終わりに着いて止まる（窓は終わりに残す）。
    let mut now = NOW + 1200;
    for _ in 0..100 {
        if !harness.state().playing() {
            break;
        }
        now += 250;
        harness.state_mut().poll(now);
    }
    harness.run();
    let end = (harness.state().window(), harness.state().playing());
    assert_eq!(
        (stop_shown, first, second, end),
        (
            true,
            Some(win(span.from_ms, span.from_ms + DAY)),
            (
                Some(win(span.from_ms + step, span.from_ms + DAY + step)),
                true,
                true
            ),
            (Some(win(span.to_ms - DAY, span.to_ms)), false)
        )
    );
    assert!(shown(&harness, "▶ 再生"), "止めたら ▶ に戻る");
}

#[test]
fn 入口の_play_は_読むのにかかった時を数えず_期間の初めから始める() {
    let span = sample_span();
    let mut app = starting("#play=1");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    // 答えが届くまでに 3 秒かかった。
    app.poll(NOW + 3000);
    let first = app.window();
    app.poll(NOW + 3100);
    let second = app.window();
    let step = span.len() * 100 / 20_000;
    assert_eq!(
        (first, second),
        (
            Some(win(span.from_ms, span.from_ms + DAY)),
            Some(win(span.from_ms + step, span.from_ms + DAY + step))
        )
    );
}

#[test]
fn 再生の_1_歩は_250_ミリ秒より長い時を_250_ミリ秒として進む() {
    let span = sample_span();
    let mut app = starting("#play=1");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    app.poll(NOW + 10);
    // 隠れた tab から戻った時のような、60 秒の間。
    app.poll(NOW + 60_010);
    let step = span.len() * 250 / 20_000;
    assert_eq!(
        (app.window(), app.playing()),
        (
            Some(win(span.from_ms + step, span.from_ms + DAY + step)),
            true
        )
    );
}

#[test]
fn space_の鍵で再生し_もう_1_度で止める() {
    let mut harness = loaded(answer(sample()));
    harness.key_press(egui::Key::Space);
    harness.run();
    let first = harness.state().playing();
    harness.key_press(egui::Key::Space);
    harness.run();
    assert_eq!((first, harness.state().playing()), (true, false));
}

#[test]
fn 入口の_window_と_play_は_初めの答えが届いた時に効く() {
    let start = win(day(10), day(12));
    // 窓: 答えの前は無く、届いたら効く。
    let mut app = starting(&format!("#window={}", start.text()));
    assert!(app.poll(NOW).is_some());
    let before = app.window();
    app.loaded(&answer(sample()));
    let after = (app.window(), app.playing());
    // 期間の外の窓は外す。
    let mut outside = starting("#window=2025-01-01T00:00:00Z/2025-01-02T00:00:00Z");
    assert!(outside.poll(NOW).is_some());
    outside.loaded(&answer(sample()));
    // play=1: 窓が無ければ、期間の初めから 1 日の幅で再生する。窓が在れば、その窓から。
    let mut play = starting("#play=1");
    assert!(play.poll(NOW).is_some());
    let play_before = play.playing();
    play.loaded(&answer(sample()));
    let mut both = starting(&format!("#window={}&play=1", start.text()));
    assert!(both.poll(NOW).is_some());
    both.loaded(&answer(sample()));
    let span = sample_span();
    assert_eq!(
        (
            before,
            after,
            outside.window(),
            (play_before, play.window(), play.playing()),
            (both.window(), both.playing()),
        ),
        (
            None,
            (Some(start), false),
            None,
            (false, Some(win(span.from_ms, span.from_ms + DAY)), true),
            (Some(start), true),
        )
    );
}

#[test]
fn 読み直しで期間が進んでも_窓は時刻のまま_外へ出た分は縮める() {
    let start = win(day(0), day(2));
    let mut harness = started(&format!("#window={}", start.text()));
    press(&mut harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    // 1 日進んだ期間。
    let mut later = sample();
    later["from"] = json!("2026-10-29T12:34:56Z");
    later["to"] = json!("2026-11-29T12:34:56Z");
    harness.state_mut().loaded(&answer(later));
    harness.run();
    assert_eq!(harness.state().window(), Some(win(day(1), day(2))));
}

#[test]
fn 期間を替えると_窓を外し_再生を止める() {
    let mut harness = started(&format!("#window={NOV_28}&play=1"));
    let before = (
        harness.state().window().is_some(),
        harness.state().playing(),
    );
    press(&mut harness, "7 日");
    assert_eq!(
        (before, harness.state().window(), harness.state().playing()),
        ((true, true), None, false)
    );
}

#[test]
fn 部品に_focus_が在る時の_space_は部品が受け_再生しない() {
    let mut harness = loaded(answer(sample()));
    harness.get_by_label(RELOAD).focus();
    harness.run();
    let focused = harness.get_by_label(RELOAD).is_focused();
    harness.key_press(egui::Key::Space);
    harness.run();
    // 「読み直す」が押されたので、次の poll で読み直す。
    let reload = harness.state_mut().poll(NOW + 1000).is_some();
    assert_eq!(
        (focused, harness.state().playing(), reload),
        (true, false, true)
    );
}

#[test]
fn 選びが開いている時の_esc_は選びを閉じ_窓は外さない() {
    let start = win(day(10), day(12));
    let mut harness = started(&format!("#window={}", start.text()));
    harness.get_by_role_and_label(Role::ComboBox, "色").click();
    harness.run();
    let open = shown(&harness, "役割");
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        (open, harness.state().window(), shown(&harness, "役割")),
        (true, Some(start), false)
    );
}

#[test]
fn 狭い窓は_中を引くと動く() {
    // 1 年の期間の 1 日の窓（帯の上では、端を掴める幅の 2 倍より狭い）。
    let mut year = sample();
    year["from"] = json!("2025-11-28T12:34:56Z");
    let ms = |t: &str| (unix(t) * 1000.0) as i64;
    let span = Span {
        from_ms: ms("2025-11-28T12:34:56Z"),
        to_ms: ms("2026-11-28T12:34:56Z"),
    };
    let start = win(span.from_ms + 100 * DAY, span.from_ms + 101 * DAY);
    let mut app = starting(&format!("#days=365&window={}", start.text()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(year));
    let mut harness = harness(app);
    let rect = harness.state().strip();
    assert!(rect.is_some(), "時の帯を描いている");
    let rect = rect.unwrap();
    let x = |t: i64| rect.left() + rect.width() * ((t - span.from_ms) as f32 / span.len() as f32);
    assert!(
        x(start.to_ms) - x(start.from_ms) < 10.0,
        "窓は 10 点より狭い"
    );
    let at = pos2(x(start.from_ms + DAY / 2), rect.center().y);
    drag(
        &mut harness,
        at,
        vec2(x(span.from_ms + 30 * DAY) - x(span.from_ms), 0.0),
    );
    let slack = 2 * (span.len() as f32 / rect.width()) as i64;
    assert_near(
        harness.state().window(),
        win(start.from_ms + 30 * DAY, start.to_ms + 30 * DAY),
        slack,
    );
    assert_eq!(
        harness.state().window().map(|w| w.width()),
        Some(DAY),
        "幅は保つ"
    );
}

// ---- 画面の割り（散布図・空間・表） ----

/// tab の名。
const SCATTER_TAB: &str = "散布図（2D）";
const SPACE_TAB: &str = "空間（3D）";
const TABLE_TAB: &str = "表";
/// 絞りの字の欄の名（表の枚の上と、しまった帯）。
const FILTER: &str = "絞り";
/// 表を出す（しまった帯）・しまう（表の枚の上）の button の字。
const OPEN: &str = "▲ 表を出す";
const SHUT: &str = "▼ しまう";

/// しまってある表を出す。
fn open_sheet(harness: &mut Harness<'_, App>) {
    press(harness, OPEN);
}

#[test]
fn 初めの割りは_上に散布図と空間の_tab_表はしまって下に帯() {
    let harness = loaded(answer(sample()));
    let status = harness.state().status();
    assert_eq!(
        (
            status.panes,
            status.sheet,
            status.view,
            [SCATTER_TAB, SPACE_TAB, FILTER, OPEN].map(|label| shown(&harness, label)),
            [TABLE_TAB, SHUT].map(|label| shown(&harness, label)),
        ),
        (
            "scatter".to_owned(),
            "shut",
            "scatter",
            [true; 4],
            [false; 2]
        )
    );
    // 開いている tab の枚だけを描く: 散布図の軸の名は在り、空間の軸の名は無い。
    assert!(shown(&harness, "横: 時刻"));
    assert!(!shown(&harness, "X: モデル"));
}

#[test]
fn 表を出すと表の枚と_しまうが出て_しまうと帯に戻る() {
    let mut harness = loaded(answer(sample()));
    open_sheet(&mut harness);
    let status = harness.state().status();
    let opened = (
        status.panes,
        status.sheet,
        [TABLE_TAB, SHUT, FILTER].map(|label| shown(&harness, label)),
        shown(&harness, OPEN),
    );
    press(&mut harness, SHUT);
    let status = harness.state().status();
    assert_eq!(
        (
            opened,
            (
                status.panes,
                status.sheet,
                shown(&harness, OPEN),
                shown(&harness, TABLE_TAB)
            )
        ),
        (
            ("scatter,table".to_owned(), "open", [true; 3], false),
            ("scatter".to_owned(), "shut", true, false)
        )
    );
}

#[test]
fn しまうと散布図の枚は帯の上まで伸び_出すと上_3_分の_2_に戻る() {
    let mut harness = loaded(answer(sample()));
    // 散布図の枚の下は、横の軸の名の下（枚の余白の分だけ上）。
    let shut = axis_node(&harness, "横: 時刻").rect().bottom();
    let bar = harness.get_by_label(OPEN).rect().top();
    open_sheet(&mut harness);
    let open = axis_node(&harness, "横: 時刻").rect().bottom();
    let table = harness.get_by_label(TABLE_TAB).rect().top();
    assert!(
        (0.0..=40.0).contains(&(bar - shut)),
        "しまうと、軸の名の下（{shut}）は帯の上（{bar}）に接する"
    );
    assert!(
        (0.0..=40.0).contains(&(table - open)),
        "出すと、軸の名の下（{open}）は表の tab の上（{table}）に接する"
    );
    assert!(
        shut - open > 150.0,
        "しまうと散布図が表の分だけ伸びる（{open} → {shut}）"
    );
}

#[test]
fn 境を引いて広さを替えてから_しまって出すと_替えた広さに戻る() {
    let mut harness = loaded(answer(sample()));
    open_sheet(&mut harness);
    let before = harness.get_by_label(TABLE_TAB).rect().top();
    // 上の箱と表の箱の境（表の tab の少し上）を、上へ 100 引く。
    drag(&mut harness, pos2(700.0, before - 3.0), vec2(0.0, -100.0));
    let moved = harness.get_by_label(TABLE_TAB).rect().top();
    press(&mut harness, SHUT);
    open_sheet(&mut harness);
    let back = harness.get_by_label(TABLE_TAB).rect().top();
    assert!(
        before - moved > 50.0,
        "境を引くと表が広がる（{before} → {moved}）"
    );
    assert!(
        (back - moved).abs() < 1.0,
        "出すと替えた広さ（{moved}）に戻る（{back}）"
    );
}

#[test]
fn しまった帯の絞りでも_図と点の数が減る() {
    let mut harness = space(answer(sample()));
    let before = shown(&harness, "4 点");
    type_filter(&mut harness, "haiku");
    let status = harness.state().status();
    assert_eq!(
        (
            before,
            status.sheet,
            status.filter,
            status.listed,
            status.inside,
            status.drawn,
            shown(&harness, "1 点")
        ),
        (true, "shut", "haiku".to_owned(), 1, 1, 1, true)
    );
    // 出すと、表の枚の絞りの欄に同じ字が在り、行も絞ってある。
    open_sheet(&mut harness);
    assert_eq!(
        (harness.state().status().filter, table_rows(&harness)),
        ("haiku".to_owned(), vec![KEY_1])
    );
}

#[test]
fn 表を図の_tab_の箱へ移してからしまうと_表だけが隠れ_箱は図の_tab_を開く() {
    let mut harness = space(answer(sample()));
    open_sheet(&mut harness);
    let to = harness.get_by_label(SPACE_TAB).rect().right_center() + vec2(60.0, 0.0);
    drag_tab(&mut harness, TABLE_TAB, to);
    let moved = harness.state().status().panes;
    press(&mut harness, SHUT);
    let status = harness.state().status();
    assert_eq!(
        (
            moved,
            status.panes,
            status.sheet,
            shown(&harness, SPACE_TAB)
        ),
        ("table".to_owned(), "space".to_owned(), "shut", true)
    );
}

#[test]
fn しまったまま図で選んでも表は出さず_出すとその行まで巻く() {
    let mut harness = loaded(answer(sample()));
    let start = harness.state().table_scrolls();
    let at = scatter_spot(&harness, 3);
    click_at(&mut harness, at);
    let chosen = (
        harness.state().status().selected,
        harness.state().status().sheet,
        harness.state().table_scrolls() - start,
    );
    open_sheet(&mut harness);
    assert_eq!(
        (chosen, harness.state().table_scrolls() - start),
        ((KEY_3.to_owned(), "shut", 0), 1)
    );
}

#[test]
fn 読んでいる間と_行が無い時は_しまった帯を出さない() {
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    let reading = harness(app);
    let empty = loaded(empty());
    assert_eq!(
        [
            shown(&reading, READING),
            shown(&reading, OPEN),
            shown(&empty, NO_ROWS),
            shown(&empty, OPEN),
        ],
        [true, false, true, false]
    );
}

#[test]
fn 上の帯の空間は_空間の_tab_を開き_最後に触った図にする() {
    let mut harness = loaded(answer(sample()));
    press(&mut harness, "空間");
    let status = harness.state().status();
    assert_eq!(
        (status.panes, status.view, shown(&harness, "X: モデル")),
        ("space".to_owned(), "space", true)
    );
    // #view=space で開くと、初めから空間の tab。
    let mut app = starting("#view=space");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    assert_eq!(app.status().panes, "space");
}

#[test]
fn tab_を開くと最後に触った図になり_左の盤はその図の割り当てを替える() {
    let mut harness = loaded(answer(sample()));
    harness.get_by_label(SPACE_TAB).click();
    harness.run();
    let opened = (harness.state().screen(), harness.state().status().panes);
    choose(&mut harness, "X 軸", "セッション");
    let space = harness.state().space_slots().x;
    let scatter = harness.state().slots().x;
    harness.get_by_label(SCATTER_TAB).click();
    harness.run();
    assert_eq!(
        (
            opened,
            space.as_str(),
            scatter.as_str(),
            harness.state().screen()
        ),
        (
            (Screen::Space, "space".to_owned()),
            "session",
            "time",
            Screen::Scatter
        )
    );
}

/// `tab` の名の tab を押して、`to` まで引いて離す。
fn drag_tab(harness: &mut Harness<'_, App>, tab: &str, to: Pos2) {
    let from = harness.get_by_label(tab).rect().center();
    harness.hover_at(from);
    harness.drag_at(from);
    for k in 1..=12 {
        harness.hover_at(from + (to - from) * (k as f32 / 12.0));
    }
    harness.drop_at(to);
    harness.run();
}

/// 上の tab の箱の、図の枚の右の 4 分の 1・高さの真ん中（散布図を開いている時に量る）。枚の左は tab の左、枚の真ん中は
/// 散布図の横の軸の名の真ん中、枚の下は横の軸の名の上。
fn right_of_views(harness: &Harness<'_, App>) -> Pos2 {
    let tab = harness.get_by_label(SCATTER_TAB).rect();
    let axis = axis_node(harness, "横: 時刻").rect();
    let (left, right) = (tab.left(), 2.0 * axis.center().x - tab.left());
    pos2(
        left + (right - left) * 0.875,
        (tab.bottom() + axis.top()) / 2.0,
    )
}

/// 空間の tab を、散布図の枚の右の端へ引いて、左右に並べる。
fn split_side_by_side(harness: &mut Harness<'_, App>) {
    let to = right_of_views(harness);
    drag_tab(harness, SPACE_TAB, to);
}

#[test]
fn 左右に並べると両方の図が見え_中を押した図が最後に触った図になる() {
    let mut harness = loaded(answer(sample()));
    split_side_by_side(&mut harness);
    // 引いて離した tab の図（空間）が、最後に触った図。
    let dropped = (harness.state().status().panes, harness.state().screen());
    // 空間の点（右の枚）を押す: 空間になり、その点を選ぶ。
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    let space = (harness.state().screen(), harness.state().status().selected);
    // 散布図の枚（左）の中を押す: 散布図になる。
    let inside_scatter = axis_node(&harness, "横: 時刻").rect().center_top() - vec2(0.0, 60.0);
    click_at(&mut harness, inside_scatter);
    let scatter = harness.state().screen();
    assert_eq!(
        (dropped, space, scatter),
        (
            ("scatter,space".to_owned(), Screen::Space),
            (Screen::Space, KEY_2.to_owned()),
            Screen::Scatter
        )
    );
}

#[test]
fn 引いて離した_tab_の図が最後に触った図になり_見えている_tab_を押してもなる() {
    let mut harness = loaded(answer(sample()));
    // 散布図の tab を、右へ引いて並べる（離した後に新しく見えたのは空間だが、触ったのは散布図）。
    let to = right_of_views(&harness);
    drag_tab(&mut harness, SCATTER_TAB, to);
    let dropped = (harness.state().status().panes, harness.state().screen());
    // 見えている空間の tab を押す。
    harness.get_by_label(SPACE_TAB).click();
    harness.run();
    let clicked = harness.state().screen();
    assert_eq!(
        (dropped, clicked),
        (("scatter,space".to_owned(), Screen::Scatter), Screen::Space)
    );
}

#[test]
fn 並べた空間の印は_散布図を触っても出したまま() {
    let mut harness = loaded(answer(sample()));
    split_side_by_side(&mut harness);
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    let inside_scatter = axis_node(&harness, "横: 時刻").rect().center_top() - vec2(0.0, 60.0);
    click_at(&mut harness, inside_scatter);
    let status = harness.state().status();
    assert_eq!(
        (
            status.view,
            status.selected,
            status.z.as_str(),
            status.renderer,
            status.drawn,
            status.probe.is_empty()
        ),
        (
            "scatter",
            KEY_2.to_owned(),
            "outputTokens",
            "painter",
            4,
            false
        )
    );
}

#[test]
fn 選びが開いている時の_esc_は_空間の選びも外さない() {
    let mut harness = space(answer(sample()));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    harness.get_by_role_and_label(Role::ComboBox, "色").click();
    harness.run();
    let open = egui::Popup::is_any_open(&harness.ctx);
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        (
            open,
            harness.state().status().selected,
            egui::Popup::is_any_open(&harness.ctx)
        ),
        (true, KEY_2.to_owned(), false)
    );
}

#[test]
fn 図が見えていない時は_左の盤がその旨を出し_空間の印は空() {
    let mut harness = space(answer(sample()));
    open_sheet(&mut harness);
    // 表の tab を、上の tab の箱の帯（空間の tab の右）へ引いて、その箱の tab にする（図はどれも見えない）。
    let to = harness.get_by_label(SPACE_TAB).rect().right_center() + vec2(60.0, 0.0);
    drag_tab(&mut harness, TABLE_TAB, to);
    let status = harness.state().status();
    assert_eq!(
        (
            status.panes,
            shown(&harness, "図が見えていない"),
            combo(&harness, "X 軸"),
            status.z.as_str(),
            status.drawn
        ),
        ("table".to_owned(), true, false, "", 0)
    );
}

// ---- 表と絞り ----

/// 見本の点の鍵（表の行の名）。金額: 点 2 = $2.50・点 0 = $1.50・点 3 = $0.90・点 1 = $0.04。
const KEY_0: &str = "2992956/claude-opus-5-5/se.1/main";
const KEY_1: &str = "2992962/claude-haiku-5/se.1/Explore";
const KEY_3: &str = "2993097/claude-opus-5-5/tpm.1/main";

/// 表の行の鍵を、上から順に（行は、部品の木に点の鍵の名で載る）。
fn table_rows(harness: &Harness<'_, App>) -> Vec<&'static str> {
    let mut rows: Vec<(f32, &'static str)> = [KEY_0, KEY_1, KEY_2, KEY_3]
        .into_iter()
        .filter_map(|key| {
            harness
                .query_by_label(key)
                .map(|node| (node.rect().top(), key))
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, key)| key).collect()
}

/// 絞りの字の欄に、字を打つ（欄を押して focus を移してから）。
fn type_filter(harness: &mut Harness<'_, App>, text: &str) {
    harness.get_by_role(Role::TextInput).click();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text(text);
    harness.run();
}

#[test]
fn 表は窓の内の点を_初めは金額の大きい順に出す() {
    let mut harness = loaded(answer(sample()));
    open_sheet(&mut harness);
    assert_eq!(
        (table_rows(&harness), harness.state().status().listed),
        (vec![KEY_2, KEY_0, KEY_3, KEY_1], 4)
    );
    // 窓の内の点だけ（2026-11-28 の点 2・3）。
    let mut harness = started(&format!("#window={NOV_28}"));
    open_sheet(&mut harness);
    assert_eq!(
        (table_rows(&harness), harness.state().status().listed),
        (vec![KEY_2, KEY_3], 2)
    );
}

#[test]
fn リクエストあたりの金額で並べると_割った値の順になる() {
    // 点 0: $1.50 ÷ 4 リクエスト = $0.375・点 1: $0.04 ÷ 2 リクエスト = $0.02・点 2: $2.50 ÷ 6 リクエスト ≒ $0.417・点 3: $0.90 ÷ 2 リクエスト = $0.45。
    // 金額の順（2・0・3・1）とは違う。
    let mut harness = loaded(answer(sample()));
    open_sheet(&mut harness);
    press(&mut harness, "並べる: 1 リクエストあたりの金額 (USD)");
    let first = table_rows(&harness);
    press(&mut harness, "並べる: 1 リクエストあたりの金額 (USD)");
    let second = table_rows(&harness);
    assert_eq!(
        (first, second),
        (
            vec![KEY_3, KEY_2, KEY_0, KEY_1],
            vec![KEY_1, KEY_0, KEY_2, KEY_3]
        )
    );
}

#[test]
fn 金額の内訳で並べると_その額の順になる() {
    // 書きの額: 点 0 $0.15・点 1 $0.03・点 2 $0.20・点 3 $0.60。最大の total input tokens の順（点 2・3・1・0）でも、金額の順でもない。
    let mut harness = loaded(answer(sample()));
    open_sheet(&mut harness);
    press(&mut harness, "並べる: cache 書きの金額 (USD)");
    let first = table_rows(&harness);
    press(&mut harness, "並べる: cache 書きの金額 (USD)");
    let second = table_rows(&harness);
    assert_eq!(
        (first, second),
        (
            vec![KEY_3, KEY_2, KEY_0, KEY_1],
            vec![KEY_1, KEY_0, KEY_2, KEY_3]
        )
    );
}

#[test]
fn 金額の内訳どうしは_url_で選んでそろえられ_軸の名は組_1_の名() {
    let harness = started("#x=cacheReadCost&y=cacheWriteCost");
    assert_eq!(
        (
            harness.state().status().x.as_str(),
            harness.state().status().y.as_str()
        ),
        ("cacheReadCost", "cacheWriteCost")
    );
    assert!(shown(&harness, "横: cache 読みの金額 (USD)"));
    assert!(shown(&harness, "縦: cache 書きの金額 (USD)"));
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1");
}

#[test]
fn 額の内訳の無い前の行は_図にも表にも出さず_帯でも知らせない() {
    // 前の行は server が frame に入れず、数も渡さない。点と行の数は frame の行のまま。帯の枚も出ない。
    let harness = loaded(answer(sample()));
    let status = harness.state().status();
    assert_eq!((status.rows, status.points), (5, 4));
    assert!(harness.query_by_label_contains("castlist 2.3.0").is_none());
    assert!(
        harness
            .query_by_label_contains("金額の内訳の無い")
            .is_none()
    );
}

#[test]
fn 欄の名を押すと_その欄で並べ_もう_1_度で向きが替わる() {
    let mut harness = loaded(answer(sample()));
    open_sheet(&mut harness);
    press(&mut harness, "並べる: 時刻");
    let newest = table_rows(&harness);
    press(&mut harness, "並べる: 時刻");
    let oldest = table_rows(&harness);
    press(&mut harness, "並べる: セッション");
    let sessions = table_rows(&harness);
    assert_eq!(
        (newest, oldest, sessions[..2].to_vec()),
        (
            vec![KEY_3, KEY_2, KEY_1, KEY_0],
            vec![KEY_0, KEY_1, KEY_2, KEY_3],
            vec![KEY_0, KEY_1]
        )
    );
}

#[test]
fn 行を押すと_その点を選び_右の盤に出す() {
    let mut app = starting("#view=space");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    open_sheet(&mut harness);
    click_row(&mut harness, KEY_2);
    assert_eq!(
        (
            harness.state().status().selected,
            FIELDS_2.map(|text| shown(&harness, text)),
            harness.state().chosen_row()
        ),
        (KEY_2.to_owned(), [true; FIELDS_2.len()], Some(0))
    );
}

#[test]
fn 空間で点を選ぶと_表のその行を明るくする() {
    let mut app = starting("#view=space");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    let before = harness.state().chosen_row();
    let at = spot(&harness, 3);
    click_at(&mut harness, at);
    assert_eq!(
        (
            before,
            harness.state().status().selected,
            harness.state().chosen_row()
        ),
        (None, KEY_3.to_owned(), Some(2))
    );
}

#[test]
fn 絞りの字を打つと_合わない点は図と表から消え_指も当たらない() {
    let mut app = starting("#view=space");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    open_sheet(&mut harness);
    let hidden = spot(&harness, 2);
    type_filter(&mut harness, "haiku");
    harness.hover_at(hidden);
    harness.run();
    let status = harness.state().status();
    assert_eq!(
        (
            status.filter,
            status.listed,
            status.inside,
            status.drawn,
            table_rows(&harness),
            harness.state().hovered()
        ),
        ("haiku".to_owned(), 1, 1, 1, vec![KEY_1], None)
    );
}

#[test]
fn 入口の_filter_は絞りの字の欄に入る() {
    let mut harness = started("#filter=tpm");
    open_sheet(&mut harness);
    let status = harness.state().status();
    assert_eq!(
        (status.filter, status.listed, table_rows(&harness)),
        ("tpm".to_owned(), 2, vec![KEY_2, KEY_3])
    );
}

#[test]
fn 散布図の_data_drawn_は_描いた点_絞りに合う点だけを数える() {
    let harness = started("#filter=tpm");
    let status = harness.state().status();
    assert_eq!(status.view, "scatter");
    // 窓が無いので、絞りに合う点（窓の内の点）を全て描く。絞りに合わない点は描かない。
    assert_eq!(status.drawn, status.inside);
    assert!(
        (1..status.points).contains(&status.drawn),
        "{} / {}",
        status.drawn,
        status.points
    );
}

#[test]
fn 絞りの字の欄で_space_を打つと字に入り_再生しない() {
    let mut harness = loaded(answer(sample()));
    type_filter(&mut harness, "opus");
    harness.key_press(egui::Key::Space);
    harness.get_by_role(Role::TextInput).type_text(" ");
    harness.run();
    assert_eq!(
        (harness.state().status().filter, harness.state().playing()),
        ("opus ".to_owned(), false)
    );
}

// ---- 選びは画面の物（散布図と表でも） ----

/// 最後に描いた散布図の、点 `i` の画面の上の位置。
fn scatter_spot(harness: &Harness<'_, App>, i: usize) -> Pos2 {
    let at = harness.state().scatter_spot(i);
    assert!(at.is_some(), "点 {i} が散布図に写る");
    at.unwrap()
}

#[test]
fn 表を出して行を押すと_右の盤に中身を出し_散布図に枠を描く() {
    let mut harness = loaded(answer(sample()));
    open_sheet(&mut harness);
    let before = (shown(&harness, CHOSEN), harness.state().scatter_ring());
    click_row(&mut harness, KEY_2);
    let at = scatter_spot(&harness, 2);
    assert_eq!(
        (
            before,
            harness.state().status().selected,
            shown(&harness, CHOSEN),
            FIELDS_2.map(|text| shown(&harness, text)),
            harness.state().scatter_ring()
        ),
        (
            (false, None),
            KEY_2.to_owned(),
            true,
            [true; FIELDS_2.len()],
            Some(at)
        )
    );
}

#[test]
fn 散布図で点を押すと選び_表のその行を明るくし_esc_で外す() {
    let mut harness = loaded(answer(sample()));
    let at = scatter_spot(&harness, 3);
    click_at(&mut harness, at);
    // 選ぶと右の盤が出て、散布図は狭くなる: 枠は、押した後の点の所に在る。
    let chosen = (
        harness.state().status().selected,
        harness.state().chosen_row(),
        harness.state().scatter_ring() == Some(scatter_spot(&harness, 3)),
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        (chosen, harness.state().status().selected),
        ((KEY_3.to_owned(), Some(2), true), String::new())
    );
}

#[test]
fn 散布図でも_窓の外と絞りで隠した点は押しても選ばず_選んだ隠れた点に枠は描かない() {
    // 点 0・1（2026-11-27）は窓の外。
    let mut harness = started(&format!("#window={NOV_28}"));
    let outside = scatter_spot(&harness, 0);
    click_at(&mut harness, outside);
    let after_outside = harness.state().status().selected;
    // 点 2 を選んでから、合わない字で絞る: 選んだまま、枠は描かない。
    let at = scatter_spot(&harness, 2);
    click_at(&mut harness, at);
    type_filter(&mut harness, "haiku");
    assert_eq!(
        (
            after_outside,
            harness.state().status().selected,
            harness.state().scatter_ring()
        ),
        (String::new(), KEY_2.to_owned(), None)
    );
}

// ---- review-22: 表を巻く時・空の答え・絞りの送り直し ----

#[test]
fn 行を押しても表は巻かず_図で選ぶと巻き_読み直しで同じ点なら巻かない() {
    let mut app = starting("#view=space");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    open_sheet(&mut harness);
    let start = harness.state().table_scrolls();
    // 表の行を押す: その行は指の下に在るので、巻かない。
    click_row(&mut harness, KEY_0);
    let row = harness.state().table_scrolls() - start;
    // 空間で点を選ぶ: 表をその行まで巻く。
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    let plot = harness.state().table_scrolls() - start;
    // 読み直し（前に行が足され、点の番号がずれる）: 同じ点を選んだままなので、巻かない。
    press(&mut harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&with_new_row_first());
    harness.run();
    let reload = harness.state().table_scrolls() - start;
    assert_eq!(
        (row, plot, reload, harness.state().status().selected),
        (0, 1, 1, KEY_2.to_owned())
    );
}

#[test]
fn 行が_0_の答えでは_表の行の数は_0() {
    let mut harness = loaded(answer(sample()));
    let before = harness.state().status().listed;
    press(&mut harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&empty());
    harness.run();
    assert_eq!((before, harness.state().status().listed), (4, 0));
}

#[test]
fn 絞りが同じ決まりのままなら_空間の点を送り直さない() {
    let recorder = Recorder::default();
    let mut harness = handed(&recorder);
    recorder.take();
    type_filter(&mut harness, "opus");
    let opus = recorder.take().1;
    // 後ろに空白を足しても、絞りの決まりは同じ（前後の空白は見ない）。
    harness.get_by_role(Role::TextInput).type_text(" ");
    harness.run();
    let space = recorder.take().1;
    assert_eq!(
        (opus, space, harness.state().status().filter),
        (vec![4], vec![], "opus ".to_owned())
    );
}

// ---- そろえる軸 ----

/// そろえる軸のチェック（X・Y・Z）。
fn check<'a>(harness: &'a Harness<'_, App>, axis: &'a str) -> egui_kittest::Node<'a> {
    harness.get_by_role_and_label(Role::CheckBox, axis)
}

/// チェックが押せるか（そろえられる軸か）。
fn enabled(harness: &Harness<'_, App>, axis: &str) -> bool {
    !check(harness, axis).accesskit_node().is_disabled()
}

/// チェックを押す。
fn toggle(harness: &mut Harness<'_, App>, axis: &str) {
    check(harness, axis).click();
    harness.run();
    harness.run();
}

/// 散布図の、横と縦の 1 点あたりの値（座標の幅 ÷ 図の箱の幅・高さ）。
fn per_point(harness: &Harness<'_, App>) -> (f64, f64) {
    let [x0, x1, y0, y1] = harness.state().bounds().expect("図を出している");
    let frame = harness.state().scatter_frame().expect("図を出している");
    (
        (x1 - x0) / f64::from(frame.width()),
        (y1 - y0) / f64::from(frame.height()),
    )
}

/// 1 点あたりの値が、縦横で同じ（そろっている）。
fn assert_square(harness: &Harness<'_, App>) {
    let (x, y) = per_point(harness);
    assert!(
        (x / y - 1.0).abs() < 1e-3,
        "横 {x} と縦 {y} の 1 点あたりの値"
    );
}

/// 点がどれも図の箱の内に写る（切れない）。
fn assert_all_inside(harness: &Harness<'_, App>) {
    let frame = harness.state().scatter_frame().expect("図を出している");
    for i in 0..harness.state().status().points {
        let at = harness.state().scatter_spot(i).expect("点の位置");
        assert!(
            frame.expand(0.5).contains(at),
            "点 {i}（{at:?}）が箱 {frame:?} の内"
        );
    }
}

/// 状態の 1 行と、`data-align`・`data-align-note`。題の横の ℹ は、そろえられる軸が無い時だけ。
fn assert_align(harness: &Harness<'_, App>, letters: &str, note: &str, line: &str) {
    let status = harness.state().status();
    assert_eq!((status.align.as_str(), status.align_note), (letters, note));
    assert!(shown(harness, line), "状態の行「{line}」");
    assert!(!shown(harness, ALIGN_INFO), "そろえられる時は ℹ を出さない");
}

/// そろえられる軸が無い: 訳の字は盤に出さず、題の横に ℹ を置く。
fn assert_unaligned(harness: &Harness<'_, App>) {
    let status = harness.state().status();
    assert_eq!((status.align.as_str(), status.align_note), ("", "none"));
    assert!(!shown(harness, NONE), "訳の字は盤に常には出さない");
    assert!(shown(harness, ALIGN_INFO), "題の横の ℹ");
}

const FREE: &str = "どの軸も伸ばす（そろえていない）";
const NONE: &str = "そろえられる軸が無い（単位と刻み方が同じ数の軸が 2 本要る）";
/// 「同じ尺度にそろえる軸」の題の横の ℹ の読み上げの名（欄の ℹ と同じ形）。
const ALIGN_INFO: &str = "同じ尺度にそろえる軸 の説明";

#[test]
fn 初めの割り当てには_そろえられる軸が無く_チェックはみな灰() {
    let harness = loaded(answer(sample()));
    assert!(shown(&harness, "同じ尺度にそろえる軸"));
    assert!(!enabled(&harness, "X") && !enabled(&harness, "Y"));
    assert_unaligned(&harness);
    // 空間の初め（モデル × 役割 × 出力トークン）も、みな灰。
    let mut harness = space(answer(sample()));
    for axis in ["X", "Y", "Z"] {
        assert!(!enabled(&harness, axis), "{axis}");
    }
    assert_unaligned(&harness);
    // ℹ を押すと、枠に訳を出す（欄の ℹ と同じ出し方）。
    press(&mut harness, ALIGN_INFO);
    assert!(shown(&harness, NONE), "押すと訳");
}

#[test]
fn そろえられない時の_i_はカーソルを乗せても訳を出さず_英語の画面でも押すと出す() {
    // ほかの ℹ と同じく、カーソルを乗せただけでは出さない（押した時だけ）。
    let mut ja = loaded(answer(sample()));
    assert_unaligned(&ja);
    let at = ja.get_by_label(ALIGN_INFO).rect().center();
    ja.hover_at(at);
    for _ in 0..30 {
        ja.step();
    }
    ja.run();
    assert!(!shown(&ja, NONE), "乗せただけでは訳を出さない");
    // 英語の画面: 訳の字は盤に無く、題の横の ℹ を押すと出る。
    let mut app = starting("").with_lang(Lang::En);
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut en = harness(app);
    assert_eq!(en.state().status().align_note, "none");
    assert!(!shown(&en, EN_NONE), "訳の字は盤に常には出さない");
    press(&mut en, "About Same scale");
    assert!(shown(&en, EN_NONE), "押すと訳");
}

/// 英語の画面の、そろえられる軸が無い時の訳。
const EN_NONE: &str = "Nothing to align (needs 2 same-unit axes)";

#[test]
fn 入力と出力の_log_は既定でそろい_1_単位の長さが縦横で同じで_点は切れない() {
    let mut harness = loaded(answer(sample()));
    choose(&mut harness, "X 軸", "入力トークン");
    choose(&mut harness, "Y 軸", "出力トークン");
    harness.run();
    assert!(enabled(&harness, "X") && enabled(&harness, "Y"));
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1");
    // 横に長い組（入力 1.4 桁・出力 0.7 桁）。
    assert_square(&harness);
    assert_all_inside(&harness);
    // log どうしなので、軸の名に「1 マス = 10 倍」。
    assert_eq!(
        axis_label(&harness, "横: 入力トークン").as_deref(),
        Some("横: 入力トークン　1 マス = 10 倍")
    );
    // 縦の軸の名は図の左上（横の軸の名は図の下の真ん中）。
    let (tall, wide) = (
        axis_node(&harness, "縦: 出力トークン").rect(),
        axis_node(&harness, "横: 入力トークン").rect(),
    );
    let frame = harness.state().scatter_frame().unwrap();
    assert!(
        tall.bottom() <= frame.top() && tall.left() < frame.left(),
        "{tall:?}"
    );
    assert!(
        wide.top() >= frame.bottom() && wide.left() > tall.right(),
        "{wide:?}"
    );
    // 縦に長い組（入れ替え）でも、比は同じで、点は切れない。
    choose(&mut harness, "X 軸", "出力トークン");
    choose(&mut harness, "Y 軸", "入力トークン");
    harness.run();
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1");
    assert_square(&harness);
    assert_all_inside(&harness);
}

#[test]
fn チェックを外すと伸ばし_刻み方を片方だけ替えると灰になり_戻すとそろう() {
    let mut harness = started("#x=inputTokens&y=outputTokens");
    harness.run();
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1");
    let top = check(&harness, "X").rect().top();
    // X を外す: 今の伸ばし方（範囲は、それぞれの値の幅に余白を足した物）。
    toggle(&mut harness, "X");
    assert_align(&harness, "", "free", FREE);
    let (x, y) = per_point(&harness);
    assert!(
        (x / y - 1.0).abs() > 0.05,
        "伸ばすと、縦横の 1 点あたりの値は違う（{x}・{y}）"
    );
    // また押すと、そろう。
    toggle(&mut harness, "X");
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1");
    assert_square(&harness);
    // Y を等間隔にすると、組が無くなり灰（印は残す）。
    harness.get_all_by_label("等間隔").nth(1).unwrap().click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().status().y_scale, "linear");
    assert!(!enabled(&harness, "X") && !enabled(&harness, "Y"));
    assert_unaligned(&harness);
    // 題の横に ℹ が出ても、チェックの行は上下しない。
    assert_eq!(check(&harness, "X").rect().top(), top);
    // log に戻すと、またそろう。
    harness.get_all_by_label("log").nth(1).unwrap().click();
    harness.run();
    harness.run();
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1");
    assert_square(&harness);
}

#[test]
fn そろえた等間隔の軸どうしは_横と縦の_1_マスの字が同じ() {
    let mut harness = started("#x=peakTotalInputTokens&y=cacheReadTokens&yscale=linear");
    harness.run();
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1");
    assert_square(&harness);
    assert_all_inside(&harness);
    let unit = |label: Option<String>| {
        label.and_then(|t| t.split_once("1 マス = ").map(|(_, u)| u.to_owned()))
    };
    let x = unit(axis_label(&harness, "横: 最大の total input tokens"));
    let y = unit(axis_label(&harness, "縦: cache 読みトークン"));
    assert!(x.is_some(), "横の 1 マスの字");
    assert_eq!(x, y);
}

#[test]
fn 等間隔の入力と出力は潰れるので既定でそろえず_人が押せばそろえる() {
    let mut json = sample();
    json["rows"]["inputTokens"] = json!([1, 1, 2, 3, 1]);
    let mut app = starting("#x=inputTokens&y=outputTokens&xscale=linear&yscale=linear");
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(json));
    let mut harness = harness(app);
    harness.run();
    // 入力の幅 2・出力の幅 3200: 1/1600 → 頭の 1 桁で 1/2000。
    assert!(enabled(&harness, "X") && enabled(&harness, "Y"));
    assert_align(
        &harness,
        "",
        "squashed",
        "そろえると X が 1/2000 に潰れるので、伸ばしています",
    );
    // 人が押せば、潰れてもそろえる（点は切れない）。
    toggle(&mut harness, "X");
    toggle(&mut harness, "Y");
    let status = harness.state().status();
    assert_eq!(
        (status.align.as_str(), status.align_note),
        ("xy", "aligned")
    );
    // 潰れた軸が在れば、見え方の注を 1 度だけ添える。
    assert_align(
        &harness,
        "xy",
        "aligned",
        "X : Y = 1 : 1・X は 1/2000 に潰れる\n潰れた軸の向きの差は小さく見える。差を見るには、その軸のチェックを外す",
    );
    assert_square(&harness);
    assert_all_inside(&harness);
}

#[test]
fn 表をしまう_出すでも_そろえた比を保ち_点は切れない() {
    let mut harness = started("#x=inputTokens&y=outputTokens");
    harness.run();
    assert_square(&harness);
    let shut = harness.state().scatter_frame().unwrap();
    open_sheet(&mut harness);
    harness.run();
    assert_ne!(
        harness.state().scatter_frame().unwrap().height(),
        shut.height(),
        "箱の高さが替わる"
    );
    assert_square(&harness);
    assert_all_inside(&harness);
    press(&mut harness, SHUT);
    harness.run();
    assert_square(&harness);
    assert_all_inside(&harness);
}

#[test]
fn 空間で_x_と_y_をそろえると辺の比が幅の比になり_そろえを替えても目は保つ() {
    let mut harness = started("#view=space&x=peakTotalInputTokens&y=cacheReadTokens&yscale=linear");
    harness.run();
    // Z（出力トークン・log）は刻み方が違うので灰。X・Y はそろい、Z は伸ばす。
    assert!(enabled(&harness, "X") && enabled(&harness, "Y") && !enabled(&harness, "Z"));
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1・Z は伸ばす");
    // 最大の total input tokens 9k〜120k（幅 111k）・cache 読み 2k〜150k（幅 148k）。
    let [ex, ey, ez] = harness.state().space_edges().expect("空間を描いた");
    assert!((ex / ey - 111.0 / 148.0).abs() < 1e-4, "辺の比 {ex} / {ey}");
    assert_eq!((ey, ez), (1.0, 0.7), "広い軸は今の辺のまま、Z は今の辺");
    // 等間隔のそろえた軸の目盛りは 1 つの刻み（1 マスの字が同じ）。
    let x = axis_label(&harness, "X: 最大の total input tokens").expect("X の名");
    let y = axis_label(&harness, "Y: cache 読みトークン").expect("Y の名");
    assert_eq!(
        x.split_once('（').map(|p| p.1),
        y.split_once('（').map(|p| p.1)
    );
    // 回してから、そろえを外す: 目は保ち、辺は今の辺に戻る。
    let eye = turned(&mut harness);
    toggle(&mut harness, "X");
    assert_eq!(harness.state().eye(), eye, "そろえを替えても目を保つ");
    assert_eq!(harness.state().space_edges(), Some([1.0, 1.0, 0.7]));
    assert_align(&harness, "", "free", FREE);
    toggle(&mut harness, "X");
    assert_eq!(harness.state().eye(), eye);
    assert_align(&harness, "xy", "aligned", "X : Y = 1 : 1・Z は伸ばす");
}

/// [`answer`] の frame の agent の列に、値の解説を添えた物（`main` の解説だけを持つ。`Explore` は持たない）。
fn noted() -> Frame {
    let mut frame = answer(sample());
    let agent = frame
        .fields
        .iter_mut()
        .find(|field| field.name == "agent")
        .expect("agent の列");
    let link = |url: &str| {
        Some(Term {
            url: url.to_owned(),
            host: "docs.example".to_owned(),
        })
    };
    agent.value_notes = Some(ValueNotes {
        page: link("https://docs.example/names/"),
        items: [(
            "main".to_owned(),
            ValueNote {
                text: Text {
                    ja: Some(MAIN_NOTE.to_owned()),
                    en: None,
                },
                link: link("https://docs.example/names/#main"),
            },
        )]
        .into(),
    });
    frame
}

/// 値 `main` の解説の見本。
const MAIN_NOTE: &str = "セッションの本体の会話。subagent でない回。";
const NO_NOTE: &str = "解説なし";

#[test]
fn 右の盤は_解説の付く列の値の下に解説と_link_を出し_解説の無い値は解説なしとページへの_link() {
    // 解説の付かない frame には、解説も「解説なし」も link も出さない。
    let mut harness = space(answer(sample()));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
    for label in [MAIN_NOTE, NO_NOTE] {
        assert!(!shown(&harness, label), "{label}");
    }
    assert!(harness.query_by_label_contains("詳しく ↗").is_none());
    // 点 2 は main なので、解説と、詳しいページへの link（読み上げの名に欄と値）と、その host。
    let mut harness = space(noted());
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert!(shown(&harness, MAIN_NOTE));
    assert!(shown(&harness, "docs.example"));
    assert!(!shown(&harness, NO_NOTE));
    let open = "agent type main: 詳しく ↗";
    let link = harness.get_by_label(open);
    assert_eq!(link.accesskit_node().role(), Role::Link);
    // link は、用語の項の link と同じく、押すと入口が取り出す所に積む（入口が opener を渡さずに開く。egui の Hyperlink で開かない）。
    assert!(
        harness.state_mut().take_opens().is_empty(),
        "押すまでは積まない"
    );
    press(&mut harness, open);
    assert_eq!(
        harness.state_mut().take_opens(),
        vec!["https://docs.example/names/#main".to_owned()]
    );
    // Explore の点（行 2。点 0〜3 のどれか）は解説が無いので「解説なし」と、解説の全体のページへの link。
    let explore = (0..4)
        .find(|&i| {
            let at = spot(&harness, i);
            click_at(&mut harness, at);
            harness.state().status().selected.ends_with("/Explore")
        })
        .expect("Explore の点が在る");
    assert!(explore < 4);
    assert!(shown(&harness, NO_NOTE));
    assert!(harness.query_by_label(open).is_none());
    press(&mut harness, "agent type: 解説のページ ↗");
    assert_eq!(
        harness.state_mut().take_opens(),
        vec!["https://docs.example/names/".to_owned()]
    );
}

#[test]
fn castlist_の使用量の_frame_は結び_usage_events_を述べるので_点の種類の段に出し_前の点の種類の課題は無い()
 {
    let harness = loaded(answer(sample()));
    for label in [
        "点の種類",
        "データソースのまま",
        "セッションごとの使用量と出来事の数",
        "セッションごとの使用量と仕事",
    ] {
        assert!(shown(&harness, label), "{label}");
    }
    assert_eq!(harness.state().status().kinds, "usage-events,usage-work");
    // 0.16.1 までの点の種類（使用量・課題）の切り替えは無い。
    for label in ["使用量", "課題"] {
        assert!(
            harness
                .query_by_role_and_label(Role::Button, label)
                .is_none(),
            "「{label}」の button は無い"
        );
    }
}

// ---- 使用量でない frame（画面は frame の列の一覧で動く） ----

/// 例の最小の frame（`docs/src/protocol/example-minimal.json`。時刻・repo・minutes）。
const MINIMAL: &str = include_str!("../../../docs/src/protocol/example-minimal.json");

/// 時刻の列が無く、隠した鍵の列（`hostId`）と label の在る frame（ホストごとの待ち時間）。a は id の違う 2 つのホスト。
fn hosts() -> String {
    json!({
        "protocol": "heptascope/1",
        "source": {"name": "hosts"},
        "from": "2026-11-21T12:34:56Z",
        "to": "2026-11-28T12:34:56Z",
        "asOf": "2026-11-28T12:34:56.789Z",
        "fields": [
            {"name": "host", "type": "string", "role": "dimension",
             "label": {"ja": "ホスト", "en": "Host"}},
            {"name": "hostId", "type": "string", "role": "dimension", "key": true, "hidden": true},
            {"name": "latency", "type": "number", "role": "measure", "unit": "ms", "aggregate": "max",
             "label": {"ja": "待ち時間", "en": "Latency"}},
            {"name": "bytes", "type": "integer", "role": "measure", "unit": "By", "log": true},
            {"name": "spend", "type": "number", "role": "measure", "currency": "USD"}
        ],
        "values": [
            ["a", "a", "b"],
            ["1", "2", "3"],
            [12.0, 30.0, 7.5],
            [100, 2000, 30],
            [0.5, 1.0, 0.25]
        ]
    })
    .to_string()
}

/// 入口の URL の `#` の引数 `hash` で始めた画面に、frame `frame` を渡して、枠に載せる（欄の引数は、入口では行の無い使用量の
/// 列で読み、frame が届いたら、その列で読み直す）。
fn framed(hash: &str, frame: &str, lang: Lang) -> Harness<'static, App> {
    let frame = Frame::parse(frame).unwrap();
    let mut app = starting(hash).with_lang(lang);
    assert!(app.poll(NOW).is_some());
    app.loaded(&frame);
    harness(app)
}

/// 今の画面の割り当ての欄の id（X・Y・色・大きさ）と、X・Y の刻み方の id。
fn assigned(harness: &Harness<'_, App>) -> [String; 6] {
    let s = harness.state().status();
    [
        s.x,
        s.y,
        s.color,
        s.size,
        s.x_scale.to_owned(),
        s.y_scale.to_owned(),
    ]
}

#[test]
fn 使用量でない_frame_も_その列で出し_既定の欄が無ければ_時刻の列_初めの数_初めの名で埋める() {
    let mut harness = framed("", MINIMAL, Lang::Ja);
    let status = harness.state().status();
    assert_eq!((status.state, status.rows, status.points), ("ready", 2, 2));
    // 時刻の列・初めの数・初めの名。大きさは、Y に使った初めの数のほかに数の列が無いので、同じ列。
    assert_eq!(
        assigned(&harness),
        ["time", "minutes", "repo", "minutes", "", "log"].map(str::to_owned)
    );
    // 名: label が無ければ列の id。
    for label in ["横: time", "縦: minutes", "色: repo", "大きさ: minutes"] {
        assert!(shown(&harness, label), "{label}");
    }
    // 欄の選びは、frame の列だけ。
    harness
        .get_by_role_and_label(Role::ComboBox, "X 軸")
        .click();
    harness.run();
    for item in ["time", "repo", "minutes"] {
        assert!(shown(&harness, item), "選びの一覧の「{item}」");
    }
    assert!(!shown(&harness, "金額 (USD)"), "使用量の欄は出さない");
}

#[test]
fn 隠した列は選びに出さず_名は列の_label_で_時刻の列が無ければ_x_は初めの名() {
    let mut harness = framed("", &hosts(), Lang::Ja);
    assert_eq!(
        assigned(&harness),
        ["host", "latency", "host", "bytes", "", "linear"].map(str::to_owned)
    );
    for label in ["横: ホスト", "縦: 待ち時間", "色: ホスト", "大きさ: bytes"] {
        assert!(shown(&harness, label), "{label}");
    }
    harness
        .get_by_role_and_label(Role::ComboBox, "Y 軸")
        .click();
    harness.run();
    for item in ["ホスト", "待ち時間", "bytes", "spend"] {
        assert!(shown(&harness, item), "選びの一覧の「{item}」");
    }
    let hidden = harness
        .query_all_by(|node| {
            node.label().is_some_and(|l| l.contains("hostId"))
                || node.value().is_some_and(|v| v.contains("hostId"))
        })
        .count();
    assert_eq!(hidden, 0, "隠した列は出さない");
    // 主の量（primary）の無い frame のタイムラインの棒は、点の数。
    let strip = harness
        .query_all_by(|node| {
            node.value()
                .is_some_and(|v| v.starts_with("棒: 点の数・1 本 "))
        })
        .count();
    assert!(strip > 0, "時の帯の棒の字");
    // 英語では、英語の label。
    let english = framed("", &hosts(), Lang::En);
    for label in ["X: Host", "Y: Latency", "Color: Host", "Size: bytes"] {
        let found = english
            .query_all_by(|node| {
                node.label().is_some_and(|l| l.starts_with(label))
                    || node.value().is_some_and(|v| v.starts_with(label))
            })
            .count();
        assert!(found > 0, "{label}");
    }
}

#[test]
fn 入口の_url_の欄の_id_は_その_frame_の列の_id_で_無い_id_は既定の決め方で埋める() {
    let harness = framed(
        "#x=latency&y=bytes&color=spend&size=nope",
        &hosts(),
        Lang::Ja,
    );
    assert_eq!(
        assigned(&harness),
        ["latency", "bytes", "spend", "bytes", "linear", "log"].map(str::to_owned)
    );
    assert!(shown(&harness, "縦: bytes"));
    // 使用量の列の id（この frame に無い）は、既定の決め方。
    let harness = framed("#x=cost&color=model&yscale=log", &hosts(), Lang::Ja);
    assert_eq!(
        assigned(&harness),
        ["host", "latency", "host", "bytes", "", "log"].map(str::to_owned)
    );
}

#[test]
fn 時刻の無い点は散布図に置いて選べ_時の窓が在れば窓の外() {
    let mut harness = framed("", &hosts(), Lang::Ja);
    let status = harness.state().status();
    assert_eq!((status.points, status.inside), (3, 3));
    let at = scatter_spot(&harness, 2);
    click_at(&mut harness, at);
    assert!(!harness.state().status().selected.is_empty(), "選べる");
    // 時の窓が在れば、時刻の無い点は窓の外（数えず、灰で描き、選ばない）。
    let windowed = framed(
        "#window=2026-11-27T00:00:00Z/2026-11-28T00:00:00Z",
        &hosts(),
        Lang::Ja,
    );
    let status = windowed.state().status();
    assert_eq!(
        (status.window.is_empty(), status.points, status.inside),
        (false, 3, 0)
    );
}

/// 空間の点 `i` を Painter で描いた丸の塗り。
fn painted(harness: &Harness<'_, App>, i: usize) -> egui::Color32 {
    let at = spot(harness, i);
    let circle = harness.output().shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Circle(c) if c.center.distance(at) < 0.01 => Some(c.fill),
        _ => None,
    });
    assert!(circle.is_some(), "点 {i} の丸が在る");
    circle.unwrap()
}

#[test]
fn 時刻の無い点は空間でも選べ_時の窓が在れば窓の外() {
    let hash = "#view=space&x=latency&y=bytes&z=spend&color=host&size=latency";
    let mut harness = framed(hash, &hosts(), Lang::Ja);
    // 窓が無ければ、みな窓の内の側（ふつうの色）で描く。
    let status = harness.state().status();
    assert_eq!(
        (
            status.drawn,
            status.probe.is_empty(),
            status.probe_outside.as_str()
        ),
        (3, false, "")
    );
    // 点 0・1 の名は a、点 2 の名は b。
    assert_ne!(painted(&harness, 0), painted(&harness, 2), "名ごとの色");
    let at = spot(&harness, 1);
    harness.hover_at(at);
    harness.run();
    assert_eq!(harness.state().hovered(), Some(1));
    click_at(&mut harness, at);
    assert!(!harness.state().status().selected.is_empty(), "選べる");
    // 時の窓が在れば窓の外（灰で描き、指も当たらず、選ばない）。
    let window = "&window=2026-11-27T00:00:00Z/2026-11-28T00:00:00Z";
    let mut harness = framed(&format!("{hash}{window}"), &hosts(), Lang::Ja);
    let status = harness.state().status();
    assert_eq!(
        (
            status.drawn,
            status.probe.as_str(),
            status.probe_outside.is_empty()
        ),
        (3, "", false)
    );
    assert_eq!(painted(&harness, 0), painted(&harness, 2), "どれも灰");
    let at = spot(&harness, 1);
    harness.hover_at(at);
    harness.run();
    assert_eq!(harness.state().hovered(), None);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, "");
}

// ---- 手がかり（hints。初めの割り当て・主の量・出す画面） ----

/// CI の仕事の frame（使用量の列の id を持たない。時刻・名 2 つ・数 3 つ）。手がかり `hints` は、`null` でなければ足す。
/// 点は行の順に 3 つ（鍵も枠も無い）。`lane` の名は `main` と `Explore`。
fn jobs(hints: Value) -> String {
    let mut frame = json!({
        "protocol": "heptascope/1",
        "source": {"name": "jobs"},
        "from": "2026-11-21T12:34:56Z",
        "to": "2026-11-28T12:34:56Z",
        "fields": [
            {"name": "time", "type": "datetime", "role": "time"},
            {"name": "lane", "type": "string", "role": "dimension"},
            {"name": "runner", "type": "string", "role": "dimension"},
            {"name": "minutes", "type": "number", "role": "measure", "unit": "min"},
            {"name": "spend", "type": "number", "role": "measure", "currency": "USD"},
            {"name": "retries", "type": "integer", "role": "measure"}
        ],
        "values": [
            ["2026-11-27T09:00:00Z", "2026-11-27T10:00:00Z", "2026-11-28T09:00:00Z"],
            ["main", "Explore", "main"],
            ["a", "b", "c"],
            [5.0, 40.0, 12.0],
            [0.3, 0.1, 2.0],
            [0, 2, 1]
        ]
    });
    if !hints.is_null() {
        frame["hints"] = hints;
    }
    frame.to_string()
}

/// 手がかりの見本（どの欄も在る。`views` は渡した物。`null` なら書かないのと同じ）。
fn hints(views: Value) -> Value {
    json!({
        "defaults": {
            "scatter": {"x": "minutes", "y": "spend", "color": "runner", "size": "retries"},
            "space": {"x": "runner", "y": "lane", "z": "spend", "color": "retries", "size": "spend"}
        },
        "primary": "spend",
        "views": views
    })
}

/// [`jobs`] の点の鍵（行の順。鍵の名の列が無いので、時刻だけ）。
const JOBS: [&str; 3] = ["1795770000000", "1795773600000", "1795856400000"];

/// 表の行の鍵（[`JOBS`] のうち表に在る物）を、上から順に。
fn job_rows(harness: &Harness<'_, App>) -> Vec<&'static str> {
    let mut rows: Vec<(f32, &'static str)> = JOBS
        .into_iter()
        .filter_map(|key| {
            harness
                .query_by_label(key)
                .map(|node| (node.rect().top(), key))
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, key)| key).collect()
}

/// 今の画面の割り当ての欄の id（X・Y・色・大きさ）。
fn slots4(harness: &Harness<'_, App>) -> [String; 4] {
    let [x, y, color, size, _, _] = assigned(harness);
    [x, y, color, size]
}

#[test]
fn 手がかりの_defaults_で初めの割り当てを決め_無い列と役の合わない列は既定の決め方で埋める() {
    let harness = framed("", &jobs(hints(Value::Null)), Lang::Ja);
    assert_eq!(
        slots4(&harness),
        ["minutes", "spend", "runner", "retries"].map(str::to_owned)
    );
    // 空間は空間の手がかり（Z も）。
    let harness = framed("#view=space", &jobs(hints(Value::Null)), Lang::Ja);
    let status = harness.state().status();
    assert_eq!(
        [status.x, status.y, status.z, status.color, status.size],
        ["runner", "lane", "spend", "retries", "spend"].map(str::to_owned)
    );
    // 無い列（x）・大きさに名の列（size）は捨て、書かれない置き場（y・color）と同じく既定の決め方（時刻の列・初めの数・初めの名）。
    let partial =
        json!({"defaults": {"scatter": {"x": "nope", "size": "lane", "color": "runner"}}});
    let harness = framed("", &jobs(partial), Lang::Ja);
    assert_eq!(
        slots4(&harness),
        ["time", "minutes", "runner", "spend"].map(str::to_owned)
    );
    // 手がかりの無い frame は、今までの決め方のまま。
    let harness = framed("", &jobs(Value::Null), Lang::Ja);
    assert_eq!(
        slots4(&harness),
        ["time", "minutes", "lane", "spend"].map(str::to_owned)
    );
}

#[test]
fn 手がかりの無い置き場は_手がかりの使っていない初めの列を取る() {
    let partial = json!({"defaults": {"scatter": {"x": "time", "y": "retries"}}});
    let harness = framed("", &jobs(partial), Lang::Ja);
    assert_eq!(
        slots4(&harness),
        ["time", "retries", "lane", "minutes"].map(str::to_owned)
    );
}

#[test]
fn 欄を_1_つ書いた_url_は_ほかの置き場の初めの割り当てを替えない() {
    let frame = jobs(Value::Null);
    assert_eq!(
        slots4(&framed("#color=minutes", &frame, Lang::Ja)),
        ["time", "minutes", "minutes", "spend"].map(str::to_owned)
    );
}

#[test]
fn 刻み方だけの_url_も_手がかりの決めた軸に当たる() {
    let harness = framed("#xscale=log", &jobs(hints(Value::Null)), Lang::Ja);
    let status = harness.state().status();
    assert_eq!((status.x.as_str(), status.x_scale), ("minutes", "log"));
}

#[test]
fn 入口の_url_の欄は手がかりの_defaults_より強い() {
    let frame = jobs(hints(Value::Null));
    let harness = framed("#x=lane&size=minutes", &frame, Lang::Ja);
    assert_eq!(
        slots4(&harness),
        ["lane", "spend", "runner", "minutes"].map(str::to_owned)
    );
    // 空間でも（z も URL が勝つ）。
    let harness = framed("#view=space&z=minutes&color=lane", &frame, Lang::Ja);
    let status = harness.state().status();
    assert_eq!(
        [status.x, status.y, status.z, status.color, status.size],
        ["runner", "lane", "minutes", "lane", "spend"].map(str::to_owned)
    );
}

#[test]
fn 入口の_url_の欄は_読んだ_frame_の選びに在る_id_だけを決めた置き場にする() {
    // cost は使用量の列で、jobs の frame には無い: 決めた置き場にせず、手がかりの y（spend）を当てる。
    let harness = framed("#x=lane&y=cost", &jobs(hints(Value::Null)), Lang::Ja);
    assert_eq!(
        slots4(&harness),
        ["lane", "spend", "runner", "retries"].map(str::to_owned)
    );
    // 刻み方も、読んだ frame の列で当てる（minutes は jobs の数の列）。
    let harness = framed("#x=minutes&xscale=log", &jobs(Value::Null), Lang::Ja);
    assert_eq!(harness.state().status().x_scale, "log");
}

#[test]
fn 手がかりは初めの答えにだけ効き_読み直しでは人の選びを保つ() {
    let frame = jobs(hints(Value::Null));
    let mut harness = framed("", &frame, Lang::Ja);
    assert_eq!(harness.state().status().x, "minutes");
    choose(&mut harness, "X 軸", "time");
    assert_eq!(harness.state().status().x, "time");
    // 10 分たって読み直した答え（同じ手がかり）でも、人の選びのまま。
    assert!(harness.state_mut().poll(NOW + REFRESH_MS).is_some());
    harness.state_mut().loaded(&Frame::parse(&frame).unwrap());
    harness.run();
    assert_eq!(
        slots4(&harness),
        ["time", "spend", "runner", "retries"].map(str::to_owned)
    );
}

#[test]
fn 表の初めの並びは_primary_の大きい順_primary_が無ければ点の並び() {
    // primary は spend: 点 2（$2.00）・点 0（$0.30）・点 1（$0.10）。
    let mut harness = framed("", &jobs(hints(Value::Null)), Lang::Ja);
    open_sheet(&mut harness);
    assert_eq!(job_rows(&harness), vec![JOBS[2], JOBS[0], JOBS[1]]);
    // primary が無ければ、並べ替えず点の並び（行の順）。初めの数の列（minutes）の順（点 1・2・0）ではない。
    let mut harness = framed("", &jobs(Value::Null), Lang::Ja);
    open_sheet(&mut harness);
    assert_eq!(job_rows(&harness), JOBS.to_vec());
    // 欄の名を押せば、その欄で並べる。
    press(&mut harness, "並べる: minutes");
    assert_eq!(job_rows(&harness), vec![JOBS[1], JOBS[2], JOBS[0]]);
}

#[test]
fn 値の解説は_どの_frame_のどの列にも付き_link_の無い解説は_字だけを出す() {
    /// 点 0（`lane` は `main`）を散布図で押した画面。`notes` は `lane` の列の `valueNotes`。
    fn picked(notes: Value) -> Harness<'static, App> {
        let mut frame: Value = serde_json::from_str(&jobs(Value::Null)).unwrap();
        frame["fields"][1]["valueNotes"] = notes;
        let mut harness = framed("", &frame.to_string(), Lang::Ja);
        let at = scatter_spot(&harness, 0);
        click_at(&mut harness, at);
        assert_eq!(harness.state().status().selected, JOBS[0]);
        harness
    }
    // link の無い解説: 字だけ。
    let harness = picked(json!({"items": {"main": {"text": {"ja": MAIN_NOTE}}}}));
    assert!(shown(&harness, MAIN_NOTE));
    assert!(harness.query_by_label_contains("詳しく ↗").is_none());
    // 今の言語の解説が無ければ、ほかの言語の解説。
    let harness = picked(json!({"items": {"main": {"text": {"en": "The main lane"}}}}));
    assert!(shown(&harness, "The main lane"));
    // 値の解説もページも無い: 「解説なし」だけ。
    let harness = picked(json!({"items": {"other": {"text": {"ja": "ほか"}}}}));
    assert!(shown(&harness, NO_NOTE));
    assert!(harness.query_by_label_contains("解説のページ ↗").is_none());
    // 解説を添えない列には、何も足さない。
    let harness = picked(Value::Null);
    assert!(!shown(&harness, NO_NOTE));
}

#[test]
fn views_が散布図だけなら_空間は選べず_url_の空間は散布図に落とす() {
    let frame = Frame::parse(&jobs(hints(json!(["scatter"])))).unwrap();
    let mut app = starting("#view=space");
    assert!(app.poll(NOW).is_some());
    // 答えの前は、上の帯でどちらの画面も選べる。
    let mut harness = harness(app);
    assert!(shown(&harness, "散布図") && shown(&harness, "空間"));
    harness.state_mut().loaded(&frame);
    harness.run();
    let status = harness.state().status();
    assert_eq!(
        (status.view, status.panes.as_str(), status.x.as_str()),
        ("scatter", "scatter", "minutes")
    );
    assert!(shown(&harness, "散布図") && shown(&harness, SCATTER_TAB));
    assert!(!shown(&harness, "空間"), "上の帯に空間は無い");
    assert!(!shown(&harness, SPACE_TAB), "空間の tab は無い");
}

#[test]
fn views_が空間だけなら空間で始め_views_の項がみな落ちたら両方() {
    let harness = framed("", &jobs(hints(json!(["space"]))), Lang::Ja);
    let status = harness.state().status();
    assert_eq!((status.view, status.panes.as_str()), ("space", "space"));
    assert!(shown(&harness, "空間") && shown(&harness, SPACE_TAB));
    assert!(!shown(&harness, "散布図"), "上の帯に散布図は無い");
    assert!(!shown(&harness, SCATTER_TAB), "散布図の tab は無い");
    // 知らない語だけの views は、書かれなかったのと同じ（両方）。
    let harness = framed("", &jobs(hints(json!(["table", "nope"]))), Lang::Ja);
    assert_eq!(harness.state().status().view, "scatter");
    for label in ["散布図", "空間", SCATTER_TAB, SPACE_TAB] {
        assert!(shown(&harness, label), "{label}");
    }
}

// ---- データソースの切り替え（外のデータソース。`/api/sources` にデータソースが 2 つ以上在る時） ----

/// 外のデータソースの名（e2e の frame-stub.mjs と同じ名）。
const STUB: &str = "e2e";

/// 外のデータソースの frame（使用量でない形: 時刻・名・数の列と手がかり。e2e の frame-stub.mjs と同じ形）。点は 3 つ。
fn runs() -> Value {
    json!({
        "protocol": "heptascope/1",
        "source": {"name": STUB, "title": {"ja": "CI の回", "en": "CI runs"}},
        "from": "2026-10-28T12:34:56Z",
        "to": "2026-11-28T12:34:56Z",
        "asOf": "2026-11-28T12:30:00.000Z",
        "fields": [
            {"name": "time", "type": "datetime", "role": "time"},
            {"name": "repo", "type": "string", "role": "dimension", "key": true,
             "label": {"ja": "repo", "en": "Repo"}},
            {"name": "minutes", "type": "number", "role": "measure", "unit": "min", "log": true,
             "label": {"ja": "分", "en": "Minutes"}},
            {"name": "runs", "type": "integer", "role": "measure", "unit": "{run}",
             "label": {"ja": "回", "en": "Runs"}}
        ],
        "values": [
            ["2026-11-27T09:00:00Z", "2026-11-27T10:00:00Z", "2026-11-28T09:00:00Z"],
            ["heptascope", "roster", "pagetray"],
            [12.5, 4.0, 30.0],
            [3, 1, 7]
        ],
        "hints": {
            "defaults": {"scatter": {"x": "time", "y": "minutes", "color": "repo", "size": "runs"}},
            "primary": "minutes",
            "views": ["scatter", "space"]
        }
    })
}

fn stub_frame(json: Value) -> Frame {
    Frame::parse(&json.to_string()).unwrap()
}

/// castlist と外のデータソースの 2 つ。
fn two() -> Vec<String> {
    vec!["castlist".to_owned(), STUB.to_owned()]
}

/// データソースの切り替えの button の中心（`data-sources-at` の字の `k` 番目）。
fn source_at(harness: &Harness<'_, App>, k: usize) -> Pos2 {
    let text = harness.state().status().sources_at;
    let spot = text
        .split(';')
        .nth(k)
        .unwrap_or_else(|| panic!("data-sources-at「{text}」に {k} 番目が在る"));
    let (x, y) = spot.split_once(',').expect("x,y の形");
    pos2(x.parse().unwrap(), y.parse().unwrap())
}

#[test]
fn データソースが_castlist_だけなら切り替えを出さず_data_source_は_castlist() {
    // 一覧が castlist だけ（server の既定が在っても無くても）: 選ばずに castlist を読む。
    for names in [
        served(vec!["castlist"]),
        Listing {
            default: None,
            ..served(vec!["castlist"])
        },
    ] {
        let mut app = App::new();
        app.listing_loaded(names.clone());
        assert_eq!(
            app.poll(NOW).and_then(|r| r.source).as_deref(),
            Some("castlist")
        );
        app.loaded(&answer(sample()));
        let harness = harness(app);
        assert!(!shown(&harness, "データソース"), "{names:?}");
        assert!(!shown(&harness, STUB), "{names:?}");
        let status = harness.state().status();
        assert_eq!(status.source, "castlist", "{names:?}");
        assert_eq!(status.sources, "", "{names:?}");
        assert_eq!(status.sources_at, "", "{names:?}");
    }
}

#[test]
fn データソースが_2_つ以上なら左の盤の割り当ての上に切り替えを出し_data_sources_に名と中心を書く() {
    let mut app = App::new();
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let harness = harness(app);
    // 読めた castlist は frame の題、まだ読んでいない外のデータソースは名。
    for label in ["データソース", CASTLIST_TITLE, STUB] {
        assert!(shown(&harness, label), "{label}");
    }
    assert!(!shown(&harness, "castlist"));
    let status = harness.state().status();
    assert_eq!(status.source, "castlist");
    assert_eq!(status.sources, "castlist,e2e");
    // 切り替えは左の盤（幅 236）の、欄の割り当ての題より上。
    let fields = harness.get_by_label("項目の割り当て").rect();
    for k in 0..2 {
        let at = source_at(&harness, k);
        assert!(at.x < 236.0 && at.y < fields.top(), "{k}: {at:?}");
    }
    let castlist = harness.get_by_label(CASTLIST_TITLE).rect().center();
    assert!((source_at(&harness, 0) - castlist).length() < 1.0);
}

#[test]
fn 題がほかのデータソースと重なれば_切り替えの_button_に題と名を出す() {
    let mut app = App::new();
    app.listing_loaded(served(vec![
        Listed::from("castlist"),
        Listed {
            name: STUB.to_owned(),
            tables: None,
            title: Some(Text {
                ja: Some(CASTLIST_TITLE.to_owned()),
                en: None,
            }),
        },
    ]));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let harness = harness(app);
    // 読めた castlist の題と、一覧の外のデータソースの題が同じ: どちらの button にも名を添える。
    for label in [
        format!("{CASTLIST_TITLE}（castlist）"),
        format!("{CASTLIST_TITLE}（{STUB}）"),
    ] {
        assert!(shown(&harness, &label), "{label}");
    }
    assert!(!shown(&harness, CASTLIST_TITLE));
}

#[test]
fn データソースを替えると_答えと選んだ点と割り当てを捨てて_そのデータソースで読み直し_期間と言語と表の開け閉めは保つ()
 {
    let mut app = App::new();
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    // 期間を替え、欄を選び替え、表を出し、点を選ぶ。
    press(&mut harness, "90 日");
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    choose(&mut harness, "Y 軸", "リクエスト数");
    open_sheet(&mut harness);
    let at = scatter_spot(&harness, 0);
    click_at(&mut harness, at);
    assert_ne!(harness.state().status().selected, "");

    press_source(&mut harness, STUB);
    let status = harness.state().status();
    assert_eq!(status.source, STUB);
    assert_eq!(
        (status.state, status.rows, status.points),
        ("loading", 0, 0)
    );
    assert_eq!(status.selected, "");
    // 期間・言語・表の開け閉めは保つ。
    assert_eq!(harness.state().period(), Period::Quarter);
    assert_eq!((status.lang, status.sheet), ("ja", "open"));
    // 読んでいる間も、切り替えは出したまま（戻せる）。
    assert!(shown(&harness, CASTLIST_TITLE));
    assert!(shown(&harness, "e2e の行を読んでいます…"));
    // すぐに、そのデータソースで読む（期間は 90 日のまま）。
    let request = harness
        .state_mut()
        .poll(NOW + 2000)
        .expect("外のデータソースで読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    assert_eq!(request.from, "2026-08-30T12:34:58Z");
    assert_eq!(
        request.path(),
        "/api/frame?from=2026-08-30T12:34:58Z&to=2026-11-28T12:34:58Z&source=e2e"
    );
    harness.state_mut().loaded(&stub_frame(runs()));
    harness.run();
    // 割り当ては、新しい frame の手がかりで初めから（前に選んだ Y 軸「リクエスト数」は持ち越さない）。
    assert_eq!(
        assigned(&harness),
        ["time", "minutes", "repo", "runs", "", "log"].map(str::to_owned)
    );
    let status = harness.state().status();
    assert_eq!((status.state, status.rows, status.points), ("ready", 3, 3));
    assert_eq!(status.source, STUB);
    assert_eq!(status.sheet, "open");

    // castlist に戻す: source を付けずに読み、使用量の既定の割り当てに戻る。
    press_source(&mut harness, "castlist");
    let request = harness
        .state_mut()
        .poll(NOW + 3000)
        .expect("castlist で読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    assert_eq!(
        request.path(),
        "/api/frame?from=2026-08-30T12:34:59Z&to=2026-11-28T12:34:59Z&source=castlist"
    );
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert_eq!(
        assigned(&harness),
        ["time", "cost", "model", "outputTokens", "", "log"].map(str::to_owned)
    );
    assert_eq!(harness.state().status().source, "castlist");
    assert_eq!(harness.state().status().points, 4);
}

#[test]
fn データソースを替えても_入口の_url_で決めた欄は保ち_ほかは新しい_frame_の手がかり() {
    // y=runs は castlist の frame に無いので、castlist では既定の金額。外のデータソースでは URL が手がかり（minutes）に勝つ。
    let mut app = App::starting("#y=runs");
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    assert_eq!(harness.state().status().y, "cost");
    press_source(&mut harness, STUB);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(runs()));
    harness.run();
    let status = harness.state().status();
    assert_eq!(
        [status.x, status.y, status.color, status.size],
        ["time", "runs", "repo", "runs"].map(str::to_owned)
    );
}

#[test]
fn 読んでいる間にデータソースを替えたら_前のデータソースの答えと訳は出さず_新しいデータソースで読み直す()
 {
    let mut app = App::new();
    app.listing_loaded(served(two()));
    // castlist の問いを出した所（まだ答えが無いが、切り替えは出す）。
    assert!(app.poll(NOW).is_some());
    let mut harness = harness(app);
    press_source(&mut harness, STUB);
    // castlist の答えが届く: 出さない。
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.state, status.rows), ("loading", 0));
    let request = harness
        .state_mut()
        .poll(NOW + 1000)
        .expect("外のデータソースで読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    // 訳も同じ: 外のデータソースを読んでいる間に castlist に戻したら、外のデータソースの訳は出さない。
    press_source(&mut harness, "castlist");
    harness.state_mut().failed(Failure::Source);
    harness.run();
    assert!(harness.query_by_label_contains("届きません").is_none());
    let request = harness
        .state_mut()
        .poll(NOW + 2000)
        .expect("castlist で読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert_eq!(harness.state().status().rows, 5);
}

#[test]
fn 入口の_source_は一覧が届くまで読まず_在る名ならそのデータソース_無い名なら決め方の次の段() {
    // 在る名: 一覧が届くまで読まない（一覧に在るかで、読む名が決まる）。
    let mut app = App::starting("#source=e2e&days=7");
    assert_eq!(app.poll(NOW), None);
    assert_eq!(app.status().state, "loading");
    app.listing_loaded(served(two()));
    let request = app.poll(NOW + 1000).expect("一覧が届いたら読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    assert_eq!(request.from, "2026-11-21T12:34:57Z");
    app.loaded(&stub_frame(runs()));
    let harness = harness(app);
    assert_eq!(harness.state().status().source, STUB);
    assert_eq!(harness.state().status().points, 3);

    // 無い名: 決め方の次の段の、server の既定（castlist）。
    let mut app = App::starting("#source=nope");
    app.listing_loaded(served(two()));
    let request = app.poll(NOW).expect("server の既定で読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    assert_eq!(app.status().source, "castlist");

    // 無い名で、server の既定が無く、データソースが 1 つ: そのデータソース。
    let mut app = App::starting("#source=e2e");
    app.sources_loaded(vec!["castlist"]);
    let request = app.poll(NOW).expect("ただ 1 つのデータソースで読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));

    // 無い名で、server の既定が無く、データソースが 2 つ以上: 読まずに選ぶ画面。
    let mut app = App::starting("#source=nope");
    app.sources_loaded(two());
    assert_eq!(app.poll(NOW), None);
    assert_eq!(app.status().state, "choosing");
    assert_eq!(app.status().source, "");

    // 名の無い source は、無いのと同じ（一覧を待ち、決め方の次の段で決める）。
    let mut app = App::starting("#source=");
    assert_eq!(app.poll(NOW), None);
    app.listing_loaded(served(two()));
    let request = app.poll(NOW).expect("server の既定で読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
}

#[test]
fn server_の既定のデータソースも名を付けて読み_データソースが_2_つ以上なら_url_に書き_1_つなら書かない()
 {
    // server の既定（並びの初め）: 名を付けて読み、URL にも書く（既定を覚えない画面は、既定の名を書かない理由が無い）。
    let mut app = App::starting("#days=7");
    app.listing_loaded(served(two()));
    let request = app.poll(NOW).expect("server の既定で読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    app.loaded(&answer(sample()));
    let opened = harness(app);
    assert!(opened.query_by_label_contains("#source").is_none());
    assert_eq!(url(&opened), "#days=7&source=castlist");
    // URL に出ていない名なので、開いた時の字を元にせず（書く物とみなし）、ブラウザの入口がすぐ書く。
    assert_eq!(opened.state().url_base(), None);

    // 既定が並びの初めでなくても、`default` の名。
    let mut app = App::new();
    app.listing_loaded(Listing {
        sources: two().into_iter().map(Listed::from).collect(),
        default: Some(STUB.to_owned()),
        aliases: Vec::new(),
    });
    let request = app.poll(NOW).expect("server の既定で読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    assert_eq!(app.status().source, STUB);

    // データソースが 1 つ: 選ぶ物が無いので、URL に書かない（今までの URL と同じ形）。
    let mut app = starting("#days=7");
    let request = app.poll(NOW).expect("ただ 1 つのデータソースで読む");
    assert_eq!(request.source.as_deref(), Some(SOURCE));
    app.loaded(&answer(sample()));
    let single = harness(app);
    assert_eq!(url(&single), "#days=7");
    assert_eq!(single.state().url_base(), Some("#days=7"));
}

/// 選ぶ画面の button の中心（`data-choices-at` の字の `k` 番目）。
fn choice_at(harness: &Harness<'_, App>, k: usize) -> Pos2 {
    let text = harness.state().status().choices_at;
    let spot = text
        .split(';')
        .nth(k)
        .unwrap_or_else(|| panic!("data-choices-at「{text}」に {k} 番目が在る"));
    let (x, y) = spot.split_once(',').expect("x,y の形");
    pos2(x.parse().unwrap(), y.parse().unwrap())
}

#[test]
fn server_の既定が無くデータソースが_2_つ以上なら_読まずに選ぶ画面を出し_押すとそのデータソースで読んで覚える()
 {
    let mut app = App::new();
    // 一覧が届くまでは読まない（読んでいる側）。
    assert!(app.sources_request());
    assert_eq!(app.poll(NOW), None);
    assert_eq!(app.status().state, "loading");
    // 並びは渡した順のまま。server の既定が無いので、決まらない。
    app.sources_loaded(vec![STUB, "ci-runs"]);
    assert_eq!(app.status().sources, "e2e,ci-runs");
    assert_eq!(app.poll(NOW), None);
    let mut harness = harness(app);
    assert!(shown(&harness, "データソースを選んでください"));
    let status = harness.state().status();
    assert_eq!(status.state, "choosing");
    assert_eq!(status.source, "");
    assert_eq!(status.choices_at.split(';').count(), 2);
    // 何も選んでいないので、覚える名は無い。
    assert_eq!(harness.state_mut().take_source(), None);
    // 2 つ目を押す: そのデータソースで読み、このブラウザに覚える（1 度だけ取り出せる）。
    let second = choice_at(&harness, 1);
    click_at(&mut harness, second);
    assert_eq!(
        harness.state_mut().take_source().as_deref(),
        Some("ci-runs")
    );
    assert_eq!(harness.state_mut().take_source(), None);
    let request = harness
        .state_mut()
        .poll(NOW + 1000)
        .expect("選んだデータソースで読む");
    assert_eq!(request.source.as_deref(), Some("ci-runs"));
    let mut json = runs();
    json["source"]["name"] = json!("ci-runs");
    harness.state_mut().loaded(&stub_frame(json));
    harness.run();
    assert_eq!(harness.state().status().state, "ready");
    assert_eq!(harness.state().status().choices_at, "");
    assert!(!shown(&harness, "データソースを選んでください"));
    assert_eq!(url(&harness), "#source=ci-runs");
}

#[test]
fn 覚えたデータソースで開き_入口の_url_のデータソースは覚えたデータソースより先_覚えたデータソースは_server_の既定より先_開いただけでは覚えない()
 {
    // 覚えたデータソース（e2e）は、server の既定（castlist）より先。
    let mut app = App::new().with_source_memory(Some(STUB.to_owned()));
    app.listing_loaded(served(two()));
    let request = app.poll(NOW).expect("覚えたデータソースで読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    assert_eq!(app.take_source(), None);
    app.loaded(&stub_frame(runs()));
    let opened = harness(app);
    assert_eq!(url(&opened), "#source=e2e");
    // 覚えた名は URL に出ていないので、すぐ書く（読み込み直し・人に渡す URL が同じデータソースで開く）。
    assert_eq!(opened.state().url_base(), None);
    assert!(opened.query_by_label_contains("前に選んだ").is_none());

    // 入口の URL のデータソース（castlist）は、覚えたデータソースより先。URL で開いただけでは、覚えたデータソースを替えない。
    let mut app = App::starting("#source=castlist").with_source_memory(Some(STUB.to_owned()));
    app.listing_loaded(served(two()));
    let request = app.poll(NOW).expect("URL のデータソースで読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    assert_eq!(app.take_source(), None);

    // server の既定で開いただけでも、覚えない。
    let mut app = App::new();
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    assert_eq!(app.take_source(), None);

    // 名の形でない覚えた字は、覚えていないのと同じ。
    let mut app = App::new().with_source_memory(Some("Bad Name".to_owned()));
    app.sources_loaded(two());
    assert_eq!(app.poll(NOW), None);
    assert_eq!(app.status().state, "choosing");
}

#[test]
fn 左の盤の切り替えで選んだデータソースも覚え_覚えたデータソースが前の名なら今の名で開いて書き直す()
{
    let mut app = App::new();
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    press_source(&mut harness, STUB);
    assert_eq!(harness.state_mut().take_source().as_deref(), Some(STUB));

    // 覚えた名が前の名: 今の名で開き、このブラウザにも今の名を書き直す。
    let mut app = App::new().with_source_memory(Some("e2e-old".to_owned()));
    app.listing_loaded(Listing {
        sources: two().into_iter().map(Listed::from).collect(),
        default: None,
        aliases: vec![("e2e-old".to_owned(), STUB.to_owned())],
    });
    let request = app.poll(NOW).expect("今の名で読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    assert_eq!(app.take_source().as_deref(), Some(STUB));
}

#[test]
fn 覚えたデータソースが一覧に無ければ_消さずに決め方の次の段へ落とし_訳を帯か選ぶ画面に出す() {
    // server の既定が在る: 既定で読み、帯に出す。覚えた名は書き替えない（データソースが戻れば、また効く）。
    let mut app = App::new().with_source_memory(Some("gone".to_owned()));
    app.listing_loaded(served(two()));
    let request = app.poll(NOW).expect("server の既定で読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    assert_eq!(app.take_source(), None);
    app.loaded(&answer(sample()));
    assert!(shown(
        &harness(app),
        "前に選んだ gone はデータソースの一覧に無いので、castlist を出しています。"
    ));

    // server の既定が無く、データソースが 2 つ以上: 選ぶ画面に訳を出す。
    let mut app = App::new().with_source_memory(Some("gone".to_owned()));
    app.sources_loaded(two());
    assert_eq!(app.poll(NOW), None);
    let choosing = harness(app);
    assert_eq!(choosing.state().status().state, "choosing");
    assert!(shown(
        &choosing,
        "前に選んだ gone はデータソースの一覧に無いので、ほかのデータソースを選んでください。"
    ));

    // データソースが 1 つ: そのデータソースで開き、帯に出す。入口の URL の名も無い時と同じ。
    let mut app = App::starting("#source=nope").with_source_memory(Some("gone".to_owned()));
    app.sources_loaded(vec!["castlist"]);
    let request = app.poll(NOW).expect("ただ 1 つのデータソースで読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    app.loaded(&answer(sample()));
    // 入口の URL の名の訳を出す（覚えた名の訳より先）。
    assert!(shown(
        &harness(app),
        "#source の nope はデータソースの一覧に無いので、castlist を出しています。"
    ));
}

#[test]
fn 外のデータソースの読み込み中と届かない時と行が無い時と途中までの字は_データソースの名を出す() {
    let mut app = App::starting("#source=e2e");
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    let mut harness = harness(app);
    assert!(shown(&harness, "e2e の行を読んでいます…"));
    assert!(!shown(&harness, READING));
    // 初めて開いて届かない: 題と訳にデータソースの名。切り替えは出したまま（castlist に戻せる）。
    harness.state_mut().failed(Failure::Source);
    harness.run();
    assert!(shown(&harness, "e2e に届きません"));
    assert!(shown(&harness, "サーバーが e2e に聞けません"));
    assert!(!shown(&harness, UNREACHABLE));
    assert!(shown(&harness, "castlist"));
    // 前に読めた行が在る時の帯。
    assert!(harness.state_mut().poll(NOW + REFRESH_MS).is_some());
    harness.state_mut().loaded(&stub_frame(runs()));
    harness.run();
    assert!(harness.state_mut().poll(NOW + 2 * REFRESH_MS).is_some());
    harness.state_mut().failed(Failure::Source);
    harness.run();
    assert!(shown(
        &harness,
        "e2e に届きません（サーバーが e2e に聞けません）。出しているのは、2026-11-28 12:30 UTC に読めた行です。"
    ));
    // 途中まで（時間の上限。heptascope の server が止めた）。
    let mut json = runs();
    json["truncated"] = json!(true);
    json["truncatedBy"] = json!("time");
    assert!(harness.state_mut().poll(NOW + 3 * REFRESH_MS).is_some());
    harness
        .state_mut()
        .loaded_cut(&stub_frame(json.clone()), Cut::Time);
    harness.run();
    assert!(shown(
        &harness,
        "途中まで: e2e を読む時間の上限で止めました。期間を短くするか、少し待って読み直します。\
         設定で「止めない」にすると全部を読めます。"
    ));
    // header の無い途中まで（データソースが切った）も、データソースの名を出す。
    assert!(harness.state_mut().poll(NOW + 3 * REFRESH_MS + 1).is_none());
    harness.get_by_label(RELOAD).click();
    harness.run();
    assert!(harness.state_mut().poll(NOW + 3 * REFRESH_MS + 2).is_some());
    harness.state_mut().loaded(&stub_frame(json));
    harness.run();
    assert!(shown(
        &harness,
        "途中まで: e2e の答えは途中までです。期間を短くすると、全部を読めることがあります。"
    ));
    // 行が無い。
    let mut json = runs();
    json["values"] = json!([[], [], [], []]);
    assert!(harness.state_mut().poll(NOW + 4 * REFRESH_MS + 2).is_some());
    harness.state_mut().loaded(&stub_frame(json));
    harness.run();
    assert!(shown(&harness, "この期間に、e2e の行は有りません。"));
    assert!(!shown(&harness, NO_ROWS));
}

/// 一覧が読めなかった時の帯の字（入口の名 `said` を、一覧で確かめずに読んでいる時）。
fn unlisted(said: &str) -> String {
    format!(
        "データソースの一覧を読めないので、{said} を一覧で確かめずに読んでいます。読み直すと、一覧も読み直します。"
    )
}

/// 一覧に無い名で落とした時の帯の字（server の既定の castlist を出している時）。
fn dropped(name: &str) -> String {
    format!("#source の {name} はデータソースの一覧に無いので、castlist を出しています。")
}

#[test]
fn 一覧が読めなければ_入口の名を一覧で確かめずに読んで帯に出し_読み直しで一覧も読み直し_在れば帯を消す()
 {
    let mut app = App::starting("#source=e2e");
    // 開いた時に 1 度読む。読んでいる間は、2 度目を求めない。
    assert!(app.sources_request());
    assert!(!app.sources_request());
    assert_eq!(app.poll(NOW), None);
    app.sources_failed();
    // 一覧は無いまま。入口の名で読み、帯に出す。読めなかったからといって、すぐには一覧を読み直さない。
    let request = app.poll(NOW + 1000).expect("入口の名で読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    assert!(!app.sources_request());
    app.loaded(&stub_frame(runs()));
    let mut harness = harness(app);
    assert!(shown(&harness, &unlisted("#source の e2e")));
    assert_eq!(harness.state().status().source, STUB);
    assert_eq!(harness.state().status().sources, "");
    // 一覧を知らない間は、入口の名を URL に残す。
    assert_eq!(url(&harness), "#source=e2e");
    // 「読み直す」: frame と一緒に、一覧も読み直す。
    press(&mut harness, RELOAD);
    let request = harness.state_mut().poll(NOW + 2000).expect("読み直す");
    assert_eq!(request.source.as_deref(), Some(STUB));
    assert!(harness.state_mut().sources_request());
    harness.state_mut().listing_loaded(served(two()));
    harness.run();
    // 一覧に在る: 読み直さずに（読んでいる答えを捨てずに）、帯を消す。
    harness.state_mut().loaded(&stub_frame(runs()));
    harness.run();
    assert_eq!(harness.state().status().state, "ready");
    assert_eq!(harness.state().status().source, STUB);
    assert!(!shown(&harness, &unlisted("#source の e2e")));
    assert!(harness.query_by_label_contains("#source").is_none());
}

#[test]
fn 一覧が読めずに読んでいた入口の名が_届いた一覧に無ければ_決め直して読み直し帯に出す() {
    let mut app = App::starting("#source=e2e");
    assert!(app.sources_request());
    app.sources_failed();
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(runs()));
    app.listing_loaded(served(vec!["castlist"]));
    // 一覧に無い: 決め方の次の段（server の既定 castlist）に替えて読み直す（読んでいた答えは捨てる）。
    assert_eq!(app.status().state, "loading");
    let request = app.poll(NOW + 1000).expect("決め直したデータソースで読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));
    app.loaded(&answer(sample()));
    assert!(shown(&harness(app), &dropped("e2e")));
}

#[test]
fn 一覧が読めず覚えた名が在れば_覚えた名で読み帯に出す() {
    let mut app = App::new().with_source_memory(Some(STUB.to_owned()));
    assert!(app.sources_request());
    app.sources_failed();
    let request = app.poll(NOW).expect("覚えた名で読む");
    assert_eq!(request.source.as_deref(), Some(STUB));
    app.loaded(&stub_frame(runs()));
    assert!(shown(&harness(app), &unlisted("前に選んだ e2e")));
}

#[test]
fn 一覧が読めず入口の名も無ければ_読まずに_一覧を読めないと_もう_1_度を出し_押すと一覧を読み直す() {
    let mut app = App::new();
    assert!(app.sources_request());
    app.sources_failed();
    assert_eq!(app.poll(NOW), None);
    assert_eq!(app.status().state, "error");
    let mut harness = harness(app);
    assert!(shown(&harness, "データソースの一覧を読めません"));
    // 自分では一覧を読み直さない（「もう 1 度」で読み直す）。
    assert!(!harness.state_mut().sources_request());
    harness.get_by_label(RETRY).click();
    harness.run();
    assert!(harness.state_mut().sources_request());
    assert_eq!(harness.state().status().state, "loading");
    harness.state_mut().listing_loaded(served(two()));
    harness.run();
    let request = harness
        .state_mut()
        .poll(NOW + 1000)
        .expect("server の既定で読む");
    assert_eq!(request.source.as_deref(), Some("castlist"));

    // 点の種類（結び）で開いて一覧が読めない時も、結びを探さずに同じ画面を出す。
    let mut app = App::starting("#points=issue-cost");
    assert!(app.sources_request());
    app.sources_failed();
    assert_eq!(app.poll(NOW), None);
    assert_eq!(app.status().state, "error");
    assert!(shown(&self::harness(app), "データソースの一覧を読めません"));
}

#[test]
fn 一覧が読めず_入口の名のデータソースも届かない時は_もう_1_度と_10_分の読み直しで一覧も読み直す() {
    let mut app = App::starting("#source=e2e");
    assert!(app.sources_request());
    app.sources_failed();
    assert!(app.poll(NOW).is_some());
    app.failed(Failure::Connect);
    let mut harness = harness(app);
    harness.get_by_label(RETRY).click();
    harness.run();
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    assert!(harness.state_mut().sources_request());
    // また読めない: 次は 10 分の読み直しで読む。
    harness.state_mut().sources_failed();
    harness.state_mut().failed(Failure::Connect);
    assert!(!harness.state_mut().sources_request());
    assert!(harness.state_mut().poll(NOW + 1000 + REFRESH_MS).is_some());
    assert!(harness.state_mut().sources_request());
}

#[test]
fn source_の名が一覧に無ければ_server_の既定で読み_帯に出し_データソースを替えると消える() {
    let mut app = App::starting("#source=nope");
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    assert!(shown(&harness, &dropped("nope")));
    press_source(&mut harness, STUB);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(runs()));
    harness.run();
    assert!(!shown(&harness, &dropped("nope")));
}

#[test]
fn source_の名が前の名なら_今の名で読み_url_も今の名にし_帯は出さない() {
    let listing = || Listing {
        sources: two().into_iter().map(Listed::from).collect(),
        default: Some("castlist".to_owned()),
        aliases: vec![("e2e-old".to_owned(), STUB.to_owned())],
    };
    // 一覧が先に届いた: 初めの問いから今の名。
    let mut app = App::starting("#source=e2e-old&days=7");
    app.listing_loaded(listing());
    let request = app.poll(NOW).expect("初めの読み");
    assert_eq!(request.source.as_deref(), Some(STUB));
    app.loaded(&stub_frame(runs()));
    let opened = harness(app);
    assert_eq!(url(&opened), "#days=7&source=e2e");
    // URL に出ているのは前の名なので、開いた時の字を元にせず（書く物とみなし）、ブラウザの入口がすぐ書き替える。
    assert_eq!(opened.state().url_base(), None);
    assert!(!shown(&opened, &dropped("e2e-old")));
    // 一覧が読めずに前の名で読んでいた: 一覧が届いたら今の名に替えて読む。
    let mut app = App::starting("#source=e2e-old");
    assert!(app.sources_request());
    app.sources_failed();
    assert_eq!(
        app.poll(NOW).expect("前の名で読む").source.as_deref(),
        Some("e2e-old")
    );
    app.failed(Failure::Source);
    app.listing_loaded(listing());
    let request = app.poll(NOW + 1000).expect("今の名で読み直す");
    assert_eq!(request.source.as_deref(), Some(STUB));
    app.loaded(&stub_frame(runs()));
    let late = harness(app);
    assert_eq!(url(&late), "#source=e2e");
    assert!(!shown(&late, &dropped("e2e-old")));
    // 読み替えに無い名は、server の既定で読み、帯に出す。
    let mut app = App::starting("#source=nope");
    app.listing_loaded(listing());
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    assert!(shown(&harness(app), &dropped("nope")));
}

#[test]
fn 切り替えの_button_は一覧の題を知れば題を出し_読めた_frame_の題で上書きする() {
    let mut app = App::new();
    app.listing_loaded(Listing {
        sources: vec![
            Listed::from("castlist"),
            Listed {
                name: STUB.to_owned(),
                tables: None,
                title: Some(Text {
                    ja: Some("前の題".to_owned()),
                    en: None,
                }),
            },
        ],
        default: Some("castlist".to_owned()),
        aliases: Vec::new(),
    });
    assert!(app.poll(NOW).is_some());
    let mut harness = harness(app);
    // castlist は読む前なので名、外のデータソースは一覧の題。castlist も読めたら frame の題。
    assert!(shown(&harness, "castlist"));
    assert!(shown(&harness, "前の題"));
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert!(shown(&harness, CASTLIST_TITLE));
    press(&mut harness, "前の題");
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(runs()));
    harness.run();
    assert!(shown(&harness, STUB_TITLE));
    assert!(!shown(&harness, "前の題"));
    assert_eq!(harness.state().status().source, STUB);
}

#[test]
fn データソースの下に_1_点が何を束ねた物かを出す() {
    // castlist: 隠した鍵の列（sessionId）は、結びの名の見せる列（セッション）の名にする。
    let harness = started("");
    assert_eq!(
        unit_line(&harness),
        ["1 点 = モデル・セッション・agent type ごとの 10 分（UTC）"]
    );
    // 英語は、鍵の名を「, 」でつなぐ。
    let mut en = starting("").with_lang(Lang::En);
    assert!(en.poll(NOW).is_some());
    en.loaded(&answer(sample()));
    let en = crate::harness(en);
    assert_eq!(
        unit_line(&en),
        ["1 point = 10 minutes (UTC) per Model, Session, Agent type"]
    );
    // 隠した鍵の列（hostId）に見せる列が結べなくても、鍵が在ることは落とさない（label が無ければ「隠した鍵」。隠した列の名は出さない）。
    let harness = framed("", &hosts(), Lang::Ja);
    assert_eq!(unit_line(&harness), ["1 点 = 隠した鍵 ごと"]);
    let labeled = with_host_id(|f| f["label"] = json!({"ja": "ホストの id", "en": "Host id"}));
    let harness = framed("", &labeled, Lang::Ja);
    assert_eq!(unit_line(&harness), ["1 点 = ホストの id ごと"]);
    // 鍵も時刻の枠も無い frame。
    let keyless = with_host_id(|f| f["key"] = json!(false));
    let harness = framed("", &keyless, Lang::Ja);
    assert_eq!(unit_line(&harness), ["1 点 = 1 行"]);
    let harness = framed("", &keyless, Lang::En);
    assert_eq!(unit_line(&harness), ["1 point = 1 row"]);
}

/// [`hosts`] の隠した鍵の列（`hostId`）を `edit` で変えた frame。
fn with_host_id(edit: impl FnOnce(&mut Value)) -> String {
    let mut frame: Value = serde_json::from_str(&hosts()).unwrap();
    edit(&mut frame["fields"][1]);
    frame.to_string()
}

/// 左の盤の「1 点 = 」「1 point = 」で始まる字（折り返した行の、頭だけの字は除く）。
fn unit_line(harness: &Harness<'_, App>) -> Vec<String> {
    let lines: Vec<String> = harness
        .query_all_by(|_| true)
        .filter_map(|node| {
            node.accesskit_node()
                .value()
                .or(node.accesskit_node().label())
        })
        .filter(|l| l.starts_with("1 点 = ") || l.starts_with("1 point = "))
        .fold(Vec::new(), |mut lines, line| {
            if !lines.contains(&line) {
                lines.push(line);
            }
            lines
        });
    lines
        .iter()
        .filter(|line| {
            !lines
                .iter()
                .any(|l| l != *line && l.starts_with(line.as_str()))
        })
        .cloned()
        .collect()
}

#[test]
fn データソースが問いを断った時は_番号と短い期間で読み直す訳を出す() {
    let mut app = App::starting("#source=e2e");
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.failed(Failure::SourceRefused(400));
    let harness = harness(app);
    assert!(shown(&harness, "e2e が、この問いを断りました（400）"));
    assert!(shown(
        &harness,
        "長い期間を断るデータソースがあります。短い期間で読み直してください"
    ));
    assert!(!shown(&harness, "e2e に届きません"));
}

#[test]
fn 外のデータソースに届いたが答えを読めない時は_届かない時と別の題と訳() {
    let mut app = App::starting("#source=e2e");
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.failed(Failure::SourceUnreadable);
    let mut harness = harness(app);
    assert!(shown(&harness, "e2e の答えを読めません"));
    assert!(shown(
        &harness,
        "サーバーが e2e の答えを断りました（形・型・大きさ・問いとの照らしのどれか）"
    ));
    assert!(!shown(&harness, "e2e に届きません"));
    // 帯でも同じ。
    harness.get_by_label(RETRY).click();
    harness.run();
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(runs()));
    harness.run();
    assert!(harness.state_mut().poll(NOW + 1000 + REFRESH_MS).is_some());
    harness.state_mut().failed(Failure::SourceUnreadable);
    harness.run();
    assert!(shown(
        &harness,
        "e2e の答えを読めません（サーバーが e2e の答えを断りました（形・型・大きさ・問いとの照らしのどれか））。出しているのは、2026-11-28 12:30 UTC に読めた行です。"
    ));
}

/// 見本の答えの欄 `field` に、用語の項 `url`（host は `host`）を結んだ物（使用量の翻訳はまだ term を書かないので、試験が足す）。
fn with_term(mut frame: Frame, field: &str, url: &str, host: &str) -> Frame {
    let i = frame
        .index(field)
        .unwrap_or_else(|| panic!("欄 {field} が在る"));
    frame.fields[i].term = Some(heptascope_core::frame::Term {
        url: url.into(),
        host: host.into(),
    });
    frame
}

const TERM_URL: &str = "http://127.0.0.1:8808/glossary/castlist.output-tokens";
/// 用語集の link の読み上げの名（見える字は「用語集で読む ↗」。名には欄の名が入る）。出力トークンの欄の物。
const TERM_OPEN: &str = "出力トークン を用語集で読む";
const TERM_NONE: &str = "用語なし";

#[test]
fn 欄の説明を押すと_用語集の_link_と_host_を出し_押すと開く_url_を積む() {
    // 散布図の既定の大きさの欄は出力トークン（outputTokens）。
    let mut harness = loaded(with_term(
        answer(sample()),
        "outputTokens",
        TERM_URL,
        "127.0.0.1:8808",
    ));
    assert!(!shown(&harness, TERM_OPEN), "押す前は出さない");
    press(&mut harness, "大きさ の説明");
    assert!(shown(&harness, TERM_OPEN));
    assert!(
        shown(&harness, "127.0.0.1:8808"),
        "開く前に host を字で見せる"
    );
    let link = harness.get_by_label(TERM_OPEN);
    assert_eq!(link.accesskit_node().role(), Role::Link);
    assert!(
        harness.state_mut().take_opens().is_empty(),
        "押すまでは積まない"
    );
    press(&mut harness, TERM_OPEN);
    assert_eq!(harness.state_mut().take_opens(), vec![TERM_URL.to_owned()]);
    assert!(
        harness.state_mut().take_opens().is_empty(),
        "取り出した後は空"
    );
}

#[test]
fn 用語の無い欄の説明は_用語なしと出し_link_は出さない() {
    let mut harness = loaded(with_term(
        answer(sample()),
        "outputTokens",
        TERM_URL,
        "127.0.0.1:8808",
    ));
    // 色の既定はモデル（term は無い）。
    press(&mut harness, "色 の説明");
    assert!(shown(&harness, TERM_NONE));
    assert!(!shown(&harness, TERM_OPEN));
}

#[test]
fn 右の盤は_用語の在る欄の名の横に説明の印を置き_押すと枠に用語集の_link_と_host_を出す() {
    let mut harness = space(with_term(
        answer(sample()),
        "outputTokens",
        TERM_URL,
        "127.0.0.1:8808",
    ));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
    // 用語の在る欄（出力トークン）の 1 つだけに ℹ が出る。値の下には link も host も出さない（欄ごとに 2 行がくり返された）。
    assert_eq!(harness.query_all_by_label("出力トークン の説明").count(), 1);
    assert_eq!(harness.query_all_by_label("入力トークン の説明").count(), 0);
    assert!(!shown(&harness, TERM_OPEN), "押す前は link を出さない");
    assert!(
        !shown(&harness, "127.0.0.1:8808"),
        "押す前は host を出さない"
    );
    press(&mut harness, "出力トークン の説明");
    assert_eq!(harness.query_all_by_label(TERM_OPEN).count(), 1);
    assert!(
        shown(&harness, "127.0.0.1:8808"),
        "開く前に host を字で見せる"
    );
    press(&mut harness, TERM_OPEN);
    assert_eq!(harness.state_mut().take_opens(), vec![TERM_URL.to_owned()]);
}

#[test]
fn 右の盤の説明の印は_長い名の項目でも_名の頭の行の右に置き_値の列を押さない() {
    // 1 リクエストあたりの total input tokens は、名の列（盤の幅の 55% まで）で折り返す長い名。名は印の幅を引いた幅で
    // 折り返すので、印は名の下の行へ落ちず、名の頭の行の右に並び、名の列の中に収まる（値の列を右へ押さない）。
    let mut json = sample();
    json["rows"]["totalInputTokens"] = json!([100_000, 70_000, 9000, 300_000, 90_000]);
    let mut harness = space(with_term(
        answer(json),
        "totalInputTokensPerRequest",
        TERM_URL,
        "127.0.0.1:8808",
    ));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    let info = harness
        .get_by_label("1 リクエストあたりの total input tokens の説明")
        .rect();
    let name = harness
        .query_all_by_label("1 リクエストあたりの total input tokens")
        .map(|n| n.rect())
        .find(|r| (r.top() - info.top()).abs() <= 2.0 && r.right() <= info.left() + 0.5)
        .expect("印の左に、同じ頭の行の名が在る");
    assert!(name.height() > info.height(), "名は折り返す（{name:?}）");
    // 値の列の左の端: 印の無い項目（total input tokens の和）の行の値の左の端。
    let plain = harness
        .query_all_by_label("total input tokens の和")
        .next()
        .expect("印の無い項目の名")
        .rect();
    let column = |row: egui::Rect| {
        harness
            .query_all_by(|n| n.bounding_box().is_some())
            .map(|n| n.rect())
            .filter(|r| (r.top() - row.top()).abs() <= 2.0 && r.left() > row.right())
            .map(|r| r.left())
            .fold(f32::INFINITY, f32::min)
    };
    let values = column(plain);
    assert!(values.is_finite(), "印の無い項目の行に値が在る");
    assert!(
        info.right() <= values,
        "印 {info:?} は値の列（{values}）に入らない"
    );
    let own = column(info);
    assert!(
        (own - values).abs() <= 0.5,
        "印の在る行の値（{own}）は、ほかの行の値（{values}）と同じ左の端"
    );
}

#[test]
fn 用語の項は_opener_も_referrer_も渡さずに開く() {
    assert_eq!(heptascope_app::app::OPEN_FEATURES, "noopener,noreferrer");
}

#[test]
fn data_の欄の_terms_に_割り当ての欄の用語の項を書く() {
    let harness = loaded(with_term(
        answer(sample()),
        "outputTokens",
        TERM_URL,
        "127.0.0.1:8808",
    ));
    assert_eq!(harness.state().status().terms, format!("size={TERM_URL}"));
    // 用語の無い答えでは空。
    let plain = loaded(answer(sample()));
    assert_eq!(plain.state().status().terms, "");
}

// ---- 結びの点の種類（手がかりの `joined` で名を付けた結び。左の盤の点の種類の段・`#points=`） ----

/// 2 つ目の外のデータソースの名（課題の見積もり。e2e の frame-stub.mjs の `/tracker` と同じ名）。
const TRACKER: &str = "tracker";

/// 結びの id と見せる名。
const JOIN: &str = "issue-cost";
const JOIN_LABEL: &str = "課題ごとの見積もりと額";

/// castlist・外のデータソース e2e・tracker の 3 つ。
fn three() -> Vec<String> {
    vec!["castlist".to_owned(), STUB.to_owned(), TRACKER.to_owned()]
}

/// 課題の見積もりの表（tracker の既定の表）。課題 A-1・A-2・A-3 と、課題の無い行 1 つ（見積もり 1）。4 行・4 点。
/// 手がかりの `joined` で、自分の表と e2e の使用量の表 `usage` の結び（課題で結び、この表の課題をみな残す）を述べる。
fn issues() -> Value {
    json!({
        "protocol": "heptascope/1",
        "source": {"name": TRACKER, "title": {"ja": "課題", "en": "Issues"}},
        "from": "2026-10-28T12:34:56Z",
        "to": "2026-11-28T12:34:56Z",
        "asOf": "2026-11-28T12:30:00.000Z",
        "fields": [
            {"name": "time", "type": "datetime", "role": "time",
             "label": {"ja": "更新した時刻", "en": "Updated at"}},
            {"name": "issue", "type": "string", "role": "dimension", "key": true, "entity": "issue",
             "label": {"ja": "課題", "en": "Issue"}},
            {"name": "status", "type": "string", "role": "dimension",
             "label": {"ja": "状態", "en": "Status"}},
            {"name": "points", "type": "integer", "role": "measure", "unit": "{point}",
             "label": {"ja": "見積もりの点数", "en": "Story points"}}
        ],
        "values": [
            ["2026-11-20T09:00:00Z", "2026-11-21T09:00:00Z", "2026-11-22T09:00:00Z", "2026-11-23T09:00:00Z"],
            ["A-1", "A-2", "A-3", null],
            ["open", "done", "open", "open"],
            [3, 5, 2, 1]
        ],
        "hints": {
            "primary": "points",
            "joined": [{
                "id": JOIN,
                "label": {"ja": JOIN_LABEL, "en": "Estimates and cost by issue"},
                "tables": [{"source": TRACKER}, {"source": STUB, "table": "usage"}],
                "on": "issue",
                "require": {"left": 0}
            }]
        }
    })
}

/// e2e の使用量の表（`usage`）。課題 A-1 の行を `a1` 行（額 1.5 と 0.5 を交互に）・A-2 の行 1 つ（2.0）・課題のデータソースに無い B-9 の行
/// 1 つ（4.0）・課題の無い行 1 つ（0.25）。
fn usage_rows(a1: usize) -> Value {
    let mut time = Vec::new();
    let mut issue = Vec::new();
    let mut model = Vec::new();
    let mut cost = Vec::new();
    for k in 0..a1 {
        time.push(json!(format!("2026-11-27T10:{:02}:00Z", k)));
        issue.push(json!("A-1"));
        model.push(json!("opus"));
        cost.push(json!(if k % 2 == 0 { 1.5 } else { 0.5 }));
    }
    for (t, i, m, c) in [
        ("2026-11-27T11:00:00Z", json!("A-2"), "opus", 2.0),
        ("2026-11-27T12:00:00Z", json!("B-9"), "opus", 4.0),
        ("2026-11-27T13:00:00Z", json!(null), "haiku", 0.25),
    ] {
        time.push(json!(t));
        issue.push(i);
        model.push(json!(m));
        cost.push(json!(c));
    }
    json!({
        "protocol": "heptascope/1",
        "source": {"name": STUB, "title": {"ja": "CI の回", "en": "CI runs"}},
        "table": "usage",
        "from": "2026-10-28T12:34:56Z",
        "to": "2026-11-28T12:34:56Z",
        "asOf": "2026-11-28T12:31:00.000Z",
        "fields": [
            {"name": "time", "type": "datetime", "role": "time"},
            {"name": "issue", "type": "string", "role": "dimension", "entity": "issue",
             "label": {"ja": "課題", "en": "Issue"}},
            {"name": "model", "type": "string", "role": "dimension",
             "label": {"ja": "モデル", "en": "Model"}},
            {"name": "cost", "type": "number", "role": "measure", "currency": "USD", "decimals": 2,
             "label": {"ja": "額", "en": "Cost"}}
        ],
        "values": [time, issue, model, cost],
        "hints": {"primary": "cost"}
    })
}

/// 使用量の表（A-1 の行は 2 つ）。5 行。
fn usage_table() -> Value {
    usage_rows(2)
}

/// 点の種類の段の button の中心（`data-kinds-at` の字の `k` 番目。0 は「データソースのまま」）。
fn kind_at(harness: &Harness<'_, App>, k: usize) -> Pos2 {
    let text = harness.state().status().kinds_at;
    let spot = text
        .split(';')
        .nth(k)
        .unwrap_or_else(|| panic!("data-kinds-at「{text}」に {k} 番目が在る"));
    let (x, y) = spot.split_once(',').expect("x,y の形");
    pos2(x.parse().unwrap(), y.parse().unwrap())
}

/// データソース tracker を出した画面（データソースの一覧は 3 つ）。
fn on_tracker() -> Harness<'static, App> {
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(three()));
    let request = app.poll(NOW).expect("tracker で読む");
    assert_eq!(request.source.as_deref(), Some(TRACKER));
    app.loaded(&stub_frame(issues()));
    harness(app)
}

/// 結びを選び、結びの表を 2 つ読み終えた画面（`usage` は使用量の表の JSON）。
fn joined_with(usage: Value) -> Harness<'static, App> {
    let mut harness = on_tracker();
    press(&mut harness, JOIN_LABEL);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(issues()));
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(usage));
    harness.run();
    harness
}

#[test]
fn 結びが無ければ点の種類の段を出さず_data_kind_は_source() {
    // 結びを述べない外のデータソースの frame と、結びを捨てた castlist の frame: どちらも今と同じ見え方。
    let mut app = App::starting("#source=e2e");
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(runs()));
    let mut harness = harness(app);
    let check = |harness: &Harness<'_, App>| {
        assert!(!shown(harness, "点の種類"));
        assert!(!shown(harness, "データソースのまま"));
        let status = harness.state().status();
        assert_eq!(status.kind, "source");
        assert_eq!(
            [
                status.joined,
                status.kinds,
                status.kinds_at,
                status.unmatched,
                status.raw_rows
            ],
            ["", "", "", "", ""].map(str::to_owned)
        );
        assert_eq!(status.join_failure, "");
    };
    check(&harness);
    press_source(&mut harness, "castlist");
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    let mut plain = answer(sample());
    plain.hints.joined.clear();
    harness.state_mut().loaded(&plain);
    harness.run();
    check(&harness);
}

#[test]
fn 読んだ_frame_が結びを述べれば_データソースの段の下に点の種類の段を出し_データソースのままと結びの名を並べる()
 {
    let harness = on_tracker();
    for label in ["データソース", "点の種類", "データソースのまま", JOIN_LABEL] {
        assert!(shown(&harness, label), "{label}");
    }
    let status = harness.state().status();
    assert_eq!((status.kind, status.joined.as_str()), ("source", ""));
    assert_eq!(status.kinds, JOIN);
    assert_eq!(status.sources, "castlist,e2e,tracker");
    assert_eq!((status.rows, status.points), (4, 4));
    // 段は左の盤（幅 236）の、データソースの切り替えの下・欄の割り当ての題の上。頭が「データソースのまま」。
    let fields = harness.get_by_label("項目の割り当て").rect();
    let source = source_at(&harness, 0);
    for k in 0..2 {
        let at = kind_at(&harness, k);
        assert!(
            at.x < 236.0 && at.y > source.y && at.y < fields.top(),
            "{k}: {at:?}"
        );
    }
    let raw = harness.get_by_label("データソースのまま").rect().center();
    assert!((kind_at(&harness, 0) - raw).length() < 1.0);
    let join = harness.get_by_label(JOIN_LABEL).rect().center();
    assert!((kind_at(&harness, 1) - join).length() < 1.0);
    assert_eq!(status.kinds_at.split(';').count(), 2);
}

#[test]
fn 結びを選ぶと_結びの表をみな読んで結び_点の数と欄と_data_joined_が替わり_データソースの切り替えを隠す()
 {
    let mut harness = on_tracker();
    press(&mut harness, JOIN_LABEL);
    let status = harness.state().status();
    assert_eq!((status.kind, status.joined.as_str()), ("joined", JOIN));
    assert_eq!(
        (status.state, status.rows, status.points),
        ("loading", 0, 0)
    );
    // 結びはデータソースをまたぐので、データソースの切り替えは出さない。点の種類の段は出したまま（データソースのままに戻せる）。
    assert_eq!(status.sources, "");
    assert!(!shown(&harness, "項目の割り当て"));
    assert!(shown(&harness, "データソースのまま"));
    assert!(shown(
        &harness,
        "結び「課題ごとの見積もりと額」の表を読んでいます…"
    ));
    // 結びの表を、並びの順に 1 つずつ読む（同じ期間）。castlist でないデータソースには source を、既定でない表には table を付ける。
    let first = harness.state_mut().poll(NOW + 1000).expect("tracker の表");
    assert_eq!(
        first.path(),
        "/api/frame?from=2026-10-28T12:34:57Z&to=2026-11-28T12:34:57Z&source=tracker"
    );
    // 1 つ目の答えまでは、次を読まない。
    assert_eq!(harness.state_mut().poll(NOW + 1500), None);
    harness.state_mut().loaded(&stub_frame(issues()));
    harness.run();
    assert_eq!(harness.state().status().state, "loading");
    let second = harness
        .state_mut()
        .poll(NOW + 2000)
        .expect("e2e の usage の表");
    assert_eq!(
        second,
        Request {
            from: first.from.clone(),
            to: first.to.clone(),
            source: Some(STUB.to_owned()),
            table: Some("usage".to_owned()),
            next: None,
        }
    );
    assert_eq!(
        second.path(),
        "/api/frame?from=2026-10-28T12:34:57Z&to=2026-11-28T12:34:57Z&source=e2e&table=usage"
    );
    harness.state_mut().loaded(&stub_frame(usage_table()));
    harness.run();
    // 点は、課題の表の課題ごと（A-1・A-2・A-3）。行の数は、結んだ表の素の行の和（4 + 5）。
    let status = harness.state().status();
    assert_eq!((status.state, status.rows, status.points), ("ready", 9, 3));
    assert_eq!((status.kind, status.joined.as_str()), ("joined", JOIN));
    assert_eq!(status.kinds, JOIN);
    assert_eq!(status.source, TRACKER);
    assert_eq!(status.sources, "");
    // 欄は結んだ点の列（鍵の列 issue と <表の番号>.<列の名>）で、画面の一般の決め方で埋める。
    assert_eq!(
        [status.x, status.y, status.color, status.size],
        ["0.time", "0.points", "issue", "1.cost"].map(str::to_owned)
    );
    // 欄の名は、列の名に表の名を添える（表の名はデータソースの見せる名、表の名の在る表は「見せる名・表の名」）。鍵の列はそのまま。
    assert!(shown(&harness, "縦: 見積もりの点数（課題）"));
    assert!(shown(&harness, "横: 更新した時刻（課題）"));
    choose(&mut harness, "Y 軸", "額（CI の回・usage）");
    assert_eq!(harness.state().status().y, "1.cost");
    // 結べなかった物の注（表ごとに、鍵の無い行と相手の無い鍵。主の量の和）。
    assert_eq!(harness.state().status().unmatched, "1/0,0.25/4");
    assert!(shown(&harness, "結べなかった物"));
    assert!(shown(
        &harness,
        "課題: 鍵の無い行 1・相手の無い鍵 0（見積もりの点数 の和）"
    ));
    assert!(shown(
        &harness,
        "CI の回・usage: 鍵の無い行 $0.25・相手の無い鍵 $4.00（額 の和）"
    ));
    assert_eq!(harness.state().status().join_failure, "");

    // データソースのままに戻す: 今のデータソース（tracker）の既定の表を読み直し、データソースの切り替えも戻る。
    press(&mut harness, "データソースのまま");
    let status = harness.state().status();
    assert_eq!((status.kind, status.joined.as_str()), ("source", ""));
    let request = harness
        .state_mut()
        .poll(NOW + 3000)
        .expect("tracker で読む");
    assert_eq!(
        (request.source.as_deref(), request.table.as_deref()),
        (Some(TRACKER), None)
    );
    harness.state_mut().loaded(&stub_frame(issues()));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.rows, status.points), (4, 4));
    assert_eq!(status.sources, "castlist,e2e,tracker");
    assert_eq!(status.unmatched, "");
    assert!(!shown(&harness, "結べなかった物"));
}

#[test]
fn 結んだ点を選ぶと_右の盤に表ごとの素の行を出し_多ければ数行とほかの行の数() {
    let mut harness = joined_with(usage_table());
    assert_eq!(harness.state().status().raw_rows, "");
    // 点 0 は課題 A-1（課題の表の 1 行と、使用量の表の 2 行）。
    let at = scatter_spot(&harness, 0);
    click_at(&mut harness, at);
    let status = harness.state().status();
    assert_ne!(status.selected, "");
    assert_eq!(status.raw_rows, "1,2");
    assert!(shown(&harness, "素の行"));
    for label in ["状態: open", "見積もりの点数: 3", "額: $1.50", "額: $0.50"] {
        assert!(shown(&harness, label), "{label}");
    }
    assert!(!shown(&harness, "ほか 0 行"));

    // A-1 の行が 5 つなら、3 行までと「ほか 2 行」。
    let mut harness = joined_with(usage_rows(5));
    let at = scatter_spot(&harness, 0);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().raw_rows, "1,5");
    assert!(shown(&harness, "ほか 2 行"));
    // データソースのままに戻せば、素の行は出さない。
    press(&mut harness, "データソースのまま");
    assert_eq!(harness.state().status().raw_rows, "");
}

#[test]
fn 入口の_points_はデータソースの一覧を待ち_データソースの既定の表を順に読んで結びを探し_source_より勝つ()
 {
    let mut app = App::starting("#points=issue-cost&source=e2e&days=7");
    let status = app.status();
    assert_eq!((status.kind, status.joined.as_str()), ("joined", JOIN));
    // データソースの一覧が届くまで読まない。
    assert_eq!(app.poll(NOW), None);
    app.listing_loaded(served(three()));
    // 一覧の順に、データソースの既定の表を読んで、結びを述べた frame を探す（#source= は読み飛ばす）。
    let request = app.poll(NOW + 1000).expect("castlist を読む");
    assert_eq!(
        (request.source.as_deref(), request.table),
        (Some("castlist"), None)
    );
    assert_eq!(request.from, "2026-11-21T12:34:57Z");
    app.loaded(&answer(sample()));
    let request = app.poll(NOW + 1000).expect("e2e を読む");
    assert_eq!(
        (request.source.as_deref(), request.table),
        (Some(STUB), None)
    );
    app.loaded(&stub_frame(runs()));
    let request = app.poll(NOW + 1000).expect("tracker を読む");
    assert_eq!(request.source.as_deref(), Some(TRACKER));
    app.loaded(&stub_frame(issues()));
    // 見つけたら、結びの表を読む。
    let request = app.poll(NOW + 1000).expect("結びの表 0");
    assert_eq!(
        (request.source.as_deref(), request.table),
        (Some(TRACKER), None)
    );
    app.loaded(&stub_frame(issues()));
    let request = app.poll(NOW + 1000).expect("結びの表 1");
    assert_eq!(
        (request.source.as_deref(), request.table.as_deref()),
        (Some(STUB), Some("usage"))
    );
    app.loaded(&stub_frame(usage_table()));
    let harness = harness(app);
    let status = harness.state().status();
    assert_eq!((status.state, status.rows, status.points), ("ready", 9, 3));
    assert_eq!((status.kind, status.joined.as_str()), ("joined", JOIN));
    // 今のデータソースは、結びを述べたデータソース（データソースのままに戻すと、そのデータソース）。
    assert_eq!(status.source, TRACKER);
    assert_eq!(status.sources, "");
    assert_eq!(harness.state().period(), Period::Week);
}

#[test]
fn 入口の_points_の結びがどのデータソースにも無く_server_の既定も無ければ_選ぶ画面を出す() {
    let mut app = App::starting("#points=nope");
    app.sources_loaded(two());
    // 一覧の順に、データソースの既定の表を読んで探す。
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(runs()));
    // 見つからない: データソースのままに戻るが、決め方の段で決まらないので、読まずに選ぶ画面。
    assert_eq!(app.poll(NOW + 1000), None);
    let status = app.status();
    assert_eq!((status.state, status.kind), ("choosing", "source"));
    assert_eq!(status.join_failure, "missing");
    assert_eq!(status.source, "");
    assert!(shown(&harness(app), "データソースを選んでください"));
}

#[test]
fn 入口の_points_の結びがどのデータソースにも無ければ_データソースのままで出し帯に訳を出す() {
    let mut app = App::starting("#points=nope");
    app.listing_loaded(served(two()));
    assert_eq!(
        app.poll(NOW).expect("castlist").source.as_deref(),
        Some("castlist")
    );
    app.loaded(&answer(sample()));
    assert_eq!(app.poll(NOW).expect("e2e").source.as_deref(), Some(STUB));
    app.loaded(&stub_frame(runs()));
    // どのデータソースもみな読めて、見つからない: データソースのまま（castlist）で読む（読めないデータソースが在れば、探しきれなかった訳。別の試験）。
    let request = app.poll(NOW).expect("castlist で読む");
    assert_eq!(
        (request.source.as_deref(), request.table),
        (Some("castlist"), None)
    );
    let status = app.status();
    assert_eq!((status.kind, status.joined.as_str()), ("source", ""));
    assert_eq!(status.join_failure, "missing");
    app.loaded(&answer(sample()));
    let harness = harness(app);
    let status = harness.state().status();
    assert_eq!((status.state, status.points), ("ready", 4));
    assert_eq!(status.source, "castlist");
    assert!(shown(
        &harness,
        "#points の結び「nope」を述べた表が見つからないので、データソースのままで出しています。"
    ));

    // 一覧が読めなければ、結びを探さない（「一覧を読めない」と「もう 1 度」。
    // 一覧が読めず入口の名も無ければ_読まずに_一覧を読めないと_もう_1_度を出し_押すと一覧を読み直す の試験）。
}

#[test]
fn 結びの表を読めない時と結べない時は_描かずに訳を出し_データソースのままに戻せる() {
    // 読めない: 結びの表の 2 つ目が届かない。
    let mut harness = on_tracker();
    press(&mut harness, JOIN_LABEL);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(issues()));
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().failed(Failure::Source);
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.state, status.points), ("error", 0));
    assert_eq!(status.join_failure, "read");
    assert!(shown(
        &harness,
        "結び「課題ごとの見積もりと額」を描けません"
    ));
    assert!(shown(
        &harness,
        "表 e2e/usage を読めません（e2e に届きません）"
    ));
    assert!(shown(&harness, "データソースのまま"));
    // 読み直す: 結びの表を初めから読む。
    press(&mut harness, RELOAD);
    let request = harness.state_mut().poll(NOW + 2000).expect("結びの表 0");
    assert_eq!(request.source.as_deref(), Some(TRACKER));

    // 結べない: 使用量の表に、鍵の entity の列が無い。
    let mut usage = usage_table();
    usage["fields"][1].as_object_mut().unwrap().remove("entity");
    let harness = joined_with(usage);
    let status = harness.state().status();
    assert_eq!((status.state, status.join_failure), ("error", "entity"));
    assert!(shown(
        &harness,
        "表 e2e/usage に、鍵 issue の列がありません"
    ));

    // 結んで出した後の読み直しで読めなければ、出したまま帯に訳を出す。
    let mut harness = joined_with(usage_table());
    assert!(harness.state_mut().poll(NOW + 1000 + REFRESH_MS).is_some());
    harness.state_mut().failed(Failure::Busy);
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.state, status.points), ("ready", 3));
    assert_eq!(status.join_failure, "read");
    assert!(
        harness
            .query_by_label_contains(
                "結び「課題ごとの見積もりと額」を描けません: 表 tracker を読めません"
            )
            .is_some()
    );
}

#[test]
fn 結びの表のどれかが途中までなら_どの表かを帯に出す() {
    let mut usage = usage_table();
    usage["truncated"] = json!(true);
    usage["truncatedBy"] = json!("time");
    let harness = joined_with(usage);
    let status = harness.state().status();
    assert_eq!((status.state, status.truncated), ("ready", "time"));
    assert!(shown(
        &harness,
        "途中まで: 表 CI の回・usage の答えは途中までです（相手の無い鍵と、結べなかった物の数が増えることがあります）。"
    ));
}

// ---- review-48: castlist の結び usage-events・探しきれない結び・tables の替わり・一覧の後の集め直し・もう 1 度・表の一覧 ----

/// castlist の出来事の表（セッション se.1 に 2 つ・tpm.1 に 1 つ・使用量に無いセッション qa.1 に 1 つ）。
fn events() -> Frame {
    let row = |t: &str, session: &str, kind: &str| heptascope_core::Event {
        t: t.to_owned(),
        session_id: session.to_owned(),
        session: session.to_owned(),
        kind: kind.to_owned(),
    };
    events_frame(&Events {
        as_of: Some("2026-11-28T12:34:56.789Z".to_owned()),
        from: "2026-10-28T12:34:56Z".to_owned(),
        to: "2026-11-28T12:34:56Z".to_owned(),
        cut: None,
        rows: vec![
            row("2026-11-27T10:00:00Z", "se.1", "registered"),
            row("2026-11-27T10:05:00Z", "se.1", "renamed"),
            row("2026-11-28T09:00:00Z", "tpm.1", "registered"),
            row("2026-11-28T09:10:00Z", "qa.1", "registered"),
        ],
    })
}

#[test]
fn castlist_の既定の画面で_usage_events_を選ぶと_使用量と出来事の表を読んでセッションで結ぶ() {
    let mut harness = loaded(answer(sample()));
    press(&mut harness, "セッションごとの使用量と出来事の数");
    let status = harness.state().status();
    assert_eq!(
        (status.kind, status.joined.as_str()),
        ("joined", "usage-events")
    );
    // castlist にも source を付け、表の名を付ける。
    let first = harness.state_mut().poll(NOW + 1000).expect("使用量の表");
    assert_eq!(
        (first.source.as_deref(), first.table.as_deref()),
        (Some("castlist"), Some("usage"))
    );
    assert_eq!(
        first.path(),
        "/api/frame?from=2026-10-28T12:34:57Z&to=2026-11-28T12:34:57Z&source=castlist&table=usage"
    );
    harness.state_mut().loaded(&answer(sample()));
    let second = harness.state_mut().poll(NOW + 1000).expect("出来事の表");
    assert_eq!(
        (second.source.as_deref(), second.table.as_deref()),
        (Some("castlist"), Some("events"))
    );
    harness.state_mut().loaded(&events());
    harness.run();
    // 点は使用量のセッションごと（se.1・tpm.1）。行は 5 + 4。出来事の表の qa.1 は相手の無い鍵（出来事の数 1）。
    let status = harness.state().status();
    assert_eq!(
        (
            status.state,
            status.rows,
            status.points,
            status.join_failure
        ),
        ("ready", 9, 2, "")
    );
    assert_eq!(status.source, "castlist");
    assert!(status.unmatched.ends_with(",0/1"), "{}", status.unmatched);
    assert!(shown(&harness, "結べなかった物"));
}

#[test]
fn 結びを探す間に読めないデータソースが在れば_探しきれなかった訳を出し_結びを残して読み直しで探し直す()
 {
    let mut app = App::starting("#points=issue-cost");
    app.listing_loaded(served(three()));
    assert_eq!(
        app.poll(NOW).expect("castlist").source.as_deref(),
        Some("castlist")
    );
    app.loaded(&answer(sample()));
    assert_eq!(app.poll(NOW).expect("e2e").source.as_deref(), Some(STUB));
    app.failed(Failure::Source);
    assert_eq!(
        app.poll(NOW).expect("tracker").source.as_deref(),
        Some(TRACKER)
    );
    let mut plain = issues();
    plain["hints"]["joined"] = json!([]);
    app.loaded(&stub_frame(plain));
    // 見つからないが、e2e を読めなかった: 「無い」とは言わず、結びを残す。読み直すまで読まない。
    assert_eq!(app.poll(NOW + 1000), None);
    let mut harness = harness(app);
    let status = harness.state().status();
    assert_eq!((status.state, status.kind), ("error", "joined"));
    assert_eq!(status.joined, JOIN);
    assert_eq!(status.join_failure, "unsearched");
    assert!(shown(&harness, "結び「issue-cost」を描けません"));
    assert!(shown(&harness, "e2e を読めず、結びを探しきれませんでした"));
    assert!(
        harness
            .query_by_label_contains("述べた表が見つからない")
            .is_none()
    );
    // 「もう 1 度」: 初めから探し直し、見つければ結ぶ。
    press(&mut harness, RETRY);
    assert_eq!(
        harness
            .state_mut()
            .poll(NOW + 2000)
            .expect("castlist")
            .source
            .as_deref(),
        Some("castlist")
    );
    harness.state_mut().loaded(&answer(sample()));
    assert!(harness.state_mut().poll(NOW + 2000).is_some());
    harness.state_mut().loaded(&stub_frame(runs()));
    assert!(harness.state_mut().poll(NOW + 2000).is_some());
    harness.state_mut().loaded(&stub_frame(issues()));
    let request = harness.state_mut().poll(NOW + 2000).expect("結びの表 0");
    assert_eq!(request.source.as_deref(), Some(TRACKER));
    harness.state_mut().loaded(&stub_frame(issues()));
    assert!(harness.state_mut().poll(NOW + 2000).is_some());
    harness.state_mut().loaded(&stub_frame(usage_table()));
    harness.run();
    let status = harness.state().status();
    assert_eq!(
        (status.state, status.points, status.join_failure),
        ("ready", 3, "")
    );

    // 10 分の読み直しでも探し直す（どのデータソースも読めなかった時も、探しきれなかった訳）。
    let mut app = App::starting("#points=issue-cost");
    app.listing_loaded(served(three()));
    for _ in 0..3 {
        assert!(app.poll(NOW).is_some());
        app.failed(Failure::Busy);
    }
    assert_eq!(app.status().join_failure, "unsearched");
    assert_eq!(app.poll(NOW + REFRESH_MS - 1), None);
    assert_eq!(
        app.poll(NOW + REFRESH_MS)
            .expect("探し直す")
            .source
            .as_deref(),
        Some("castlist")
    );
}

#[test]
fn 読んだ結びの表の並びが前と違えば_結ばずに新しい結びの表を読み直す() {
    let mut harness = on_tracker();
    press(&mut harness, JOIN_LABEL);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    // データソースが結びの表を替えた（e2e の表 usage を usage2 に）。
    let mut changed = issues();
    changed["hints"]["joined"][0]["tables"][1]["table"] = json!("usage2");
    harness.state_mut().loaded(&stub_frame(changed.clone()));
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(usage_table()));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.state, status.join_failure), ("loading", ""));
    let request = harness
        .state_mut()
        .poll(NOW + 1000)
        .expect("新しい結びの表 0");
    assert_eq!(
        (request.source.as_deref(), request.table.as_deref()),
        (Some(TRACKER), None)
    );
    harness.state_mut().loaded(&stub_frame(changed));
    let request = harness
        .state_mut()
        .poll(NOW + 1000)
        .expect("新しい結びの表 1");
    assert_eq!(
        (request.source.as_deref(), request.table.as_deref()),
        (Some(STUB), Some("usage2"))
    );
}

#[test]
fn データソースの一覧が届いたら_出している_frame_の手がかりから結びを集め直す() {
    // castlist の frame が、外のデータソース e2e の表を含む結びも述べる。一覧が届く前は、e2e を知らないので捨てる。
    let mut frame = answer(sample());
    frame.hints.joined.push(Joined {
        id: "cost-runs".to_owned(),
        label: Text::default(),
        tables: vec![
            JoinTable {
                source: "castlist".to_owned(),
                table: Some("usage".to_owned()),
                within: None,
            },
            JoinTable {
                source: STUB.to_owned(),
                table: None,
                within: None,
            },
        ],
        on: "session".to_owned(),
        require: Require::Left(0),
    });
    // 一覧の前に frame を出すのは、一覧が読めずに入口の名で読んだ時（一覧が届くまで、今のデータソースだけを知る）。
    let mut app = App::starting("#source=castlist");
    assert!(app.sources_request());
    app.sources_failed();
    assert!(app.poll(NOW).is_some());
    app.loaded(&frame);
    assert_eq!(app.status().kinds, "usage-events,usage-work");
    app.listing_loaded(served(two()));
    assert_eq!(app.status().kinds, "usage-events,usage-work,cost-runs");
}

#[test]
fn 初めて結びを描けない時は_中央にもう_1_度の_button_を出し_押すと読み直す() {
    let mut harness = on_tracker();
    press(&mut harness, JOIN_LABEL);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().failed(Failure::Source);
    harness.run();
    assert_eq!(harness.state().status().join_failure, "read");
    press(&mut harness, RETRY);
    let request = harness.state_mut().poll(NOW + 2000).expect("結びの表 0");
    assert_eq!(request.source.as_deref(), Some(TRACKER));
}

#[test]
fn データソースの一覧の表の一覧で_表の名の無い結びの項と表の名の在る_frame_を照らす() {
    // tracker の frame が表の名 issues を名乗り、結びの項は表の名を書かない（既定の表）。
    let mut named = issues();
    named["table"] = json!("issues");
    let listed = |tables: Option<Vec<String>>| {
        vec![
            Listed::from("castlist"),
            STUB.into(),
            Listed {
                name: TRACKER.to_owned(),
                tables,
                title: None,
            },
        ]
    };
    // 表の一覧が無ければ、違う表とみなして捨てる。
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(listed(None)));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(named.clone()));
    assert_eq!(app.status().kinds, "");
    // 一覧の初めが issues なら、同じ表。
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(listed(Some(vec![
        "issues".to_owned(),
        "events".to_owned(),
    ]))));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(named));
    assert_eq!(app.status().kinds, JOIN);
}

#[test]
fn frame_の手がかりの表の一覧で_データソースの一覧に表の無いデータソースの結びを照らす() {
    // データソースの一覧（server がまだ frame を読んでいない）は tracker の表を知らない。frame が自分で表の一覧を述べる。
    let mut named = issues();
    named["table"] = json!("issues");
    named["hints"]["tables"] = json!([
        {"name": "issues", "label": {"ja": "課題", "en": "Issues"}},
        {"name": "events"},
    ]);
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(three()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(named.clone()));
    // 届いた frame の表の一覧の初めが issues なので、表の名の無い結びの項と同じ表。
    assert_eq!(app.status().kinds, JOIN);
    // 表の無い一覧が後から届いても、frame から覚えた表の一覧は残る。
    app.listing_loaded(served(three()));
    assert_eq!(app.status().kinds, JOIN);

    // 初めが別の表（events）なら、既定の表ではないので、今までどおり捨てる。
    named["hints"]["tables"] = json!([{"name": "events"}, {"name": "issues"}]);
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(three()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(named));
    assert_eq!(app.status().kinds, "");
}

/// 外のデータソースの一覧を渡して `hash` で開き、castlist の初めの答えを出した画面。
fn sourced(hash: &str) -> Harness<'static, App> {
    let mut app = App::starting(hash);
    app.listing_loaded(served(two()));
    let request = app.poll(NOW).expect("初めの読み");
    match request.source.as_deref() {
        Some("castlist") | None => app.loaded(&answer(sample())),
        Some(_) => app.loaded(&stub_frame(runs())),
    }
    harness(app)
}

/// 今のデータソースの答えを渡す（castlist か外のデータソース）。
fn answer_now(harness: &mut Harness<'_, App>, at: i64) {
    let request = harness.state_mut().poll(at).expect("読み直す");
    match request.source.as_deref() {
        Some("castlist") | None => harness.state_mut().loaded(&answer(sample())),
        Some(_) => harness.state_mut().loaded(&stub_frame(runs())),
    }
    harness.run();
}

fn url(harness: &Harness<'_, App>) -> String {
    harness.state().url().expect("初めの答えを出した")
}

#[test]
fn url_の字は_初めの答えの後に決まり_開いた字を元にし_見る人が替えた条件を書く() {
    // 初めの答えの前は無い（欄がまだ決まっていない）。
    let mut app = starting("#view=space&days=7");
    assert_eq!(app.url(), None);
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    // 開いた字は、書く並びに直した字が元（開いただけでは書かない）。
    assert_eq!(app.url().as_deref(), Some("#days=7&view=space"));
    assert_eq!(app.url_base(), app.url().as_deref());
    let mut harness = started("");
    assert_eq!(url(&harness), "");
    assert_eq!(harness.state().url_base(), Some(""));
    // 期間・欄・図・絞り・言語を替えると、字が替わる（もう片方の図の欄は、頭を付ける）。
    press(&mut harness, "90 日");
    assert_eq!(url(&harness), "#days=90");
    answer_now(&mut harness, NOW + 1000);
    choose(&mut harness, "Y 軸", "リクエスト数");
    assert_eq!(url(&harness), "#days=90&y=apiRequestCount");
    press(&mut harness, "空間");
    assert_eq!(
        url(&harness),
        "#days=90&view=space&scatter.y=apiRequestCount"
    );
    choose_lang(&mut harness, "English");
    assert_eq!(
        url(&harness),
        "#days=90&view=space&scatter.y=apiRequestCount&lang=en"
    );
    // 元は替わらない。
    assert_eq!(harness.state().url_base(), Some(""));
}

#[test]
fn 答えの前に見る人が条件を替えたら_元を持たない() {
    let mut app = starting("#days=7");
    assert!(app.poll(NOW).is_some());
    let mut harness = harness(app);
    press(&mut harness, "90 日");
    // 開いた時の読みの答えは出さず（期間を替えたので）、新しい期間で読み直す。
    harness.state_mut().loaded(&answer(sample()));
    answer_now(&mut harness, NOW + 1000);
    assert_eq!(url(&harness), "#days=90");
    assert_eq!(harness.state().url_base(), None);
}

#[test]
fn url_の_lang_は_開いた_url_に在ったか_言語を替えた時だけ書く() {
    let lang = |hash: &str| {
        let mut app = starting(hash).with_lang(Lang::En);
        assert!(app.poll(NOW).is_some());
        app.loaded(&answer(sample()));
        let mut harness = harness(app);
        press(&mut harness, "90d");
        url(&harness)
    };
    assert_eq!(lang("#lang=en"), "#days=90&lang=en");
    assert_eq!(lang(""), "#days=90");
}

#[test]
fn 見る人が選んだ欄と刻み方は_読み込み直すと_手がかりより強い() {
    // 外のデータソース（手がかりで Y = 分・log）で、Y の刻み方を等間隔にする: Y の置き場に印が付き、欄と一緒に書く。
    let mut harness = sourced("#source=e2e");
    assert_eq!(harness.state().status().y, "minutes");
    press(&mut harness, "等間隔");
    assert_eq!(harness.state().status().y_scale, "linear");
    assert_eq!(url(&harness), "#y=minutes&yscale=linear&source=e2e");
    choose(&mut harness, "色", "分");
    let written = url(&harness);
    assert_eq!(written, "#y=minutes&color=minutes&yscale=linear&source=e2e");
    // 読み込み直すと同じ（手がかりは、印の在る置き場に当たらない）。
    let reopened = sourced(&written);
    let status = reopened.state().status();
    assert_eq!(
        (status.y.as_str(), status.y_scale, status.color.as_str()),
        ("minutes", "linear", "minutes")
    );
    assert_eq!(url(&reopened), written);
    assert_eq!(reopened.state().url_base(), Some(written.as_str()));
}

#[test]
fn データソースを替えると見る人の選んだ欄の印は外れ_読み込み直した後は開いた_url_の欄として残る() {
    // 読み込み直さずに替える: 選んだ欄の印は外れ、戻すと手がかりで初めから。
    let mut harness = sourced("#source=e2e");
    choose(&mut harness, "Y 軸", "回");
    assert_eq!(url(&harness), "#y=runs&source=e2e");
    press_source(&mut harness, "castlist");
    answer_now(&mut harness, NOW + 1000);
    assert_eq!(url(&harness), "#source=castlist");
    press_source(&mut harness, STUB);
    answer_now(&mut harness, NOW + 2000);
    assert_eq!(harness.state().status().y, "minutes");
    assert_eq!(url(&harness), "#source=e2e");
    // 読み込み直した後に替える: 選んだ欄は開いた URL の欄なので、戻しても残る（受け入れた違い）。
    let mut harness = sourced("#y=runs&source=e2e");
    assert_eq!(harness.state().status().y, "runs");
    press_source(&mut harness, "castlist");
    answer_now(&mut harness, NOW + 1000);
    press_source(&mut harness, STUB);
    answer_now(&mut harness, NOW + 2000);
    assert_eq!(harness.state().status().y, "runs");
    assert_eq!(url(&harness), "#y=runs&source=e2e");
}

#[test]
fn 今の言語と今の図を押し直しても_url_の字は替わらず_答えの前なら元も保つ() {
    let mut opened = started("");
    choose_lang(&mut opened, "日本語");
    press(&mut opened, "散布図");
    assert_eq!(url(&opened), "");
    // 答えの前に押し直しても、見る人が替えたとはみなさない（開いた字を元にする）。
    let mut app = starting("#x=model&play=0");
    assert!(app.poll(NOW).is_some());
    let mut harness = harness(app);
    choose_lang(&mut harness, "日本語");
    press(&mut harness, "散布図");
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    assert_eq!(harness.state().url_base(), Some("#x=model"));
    assert_eq!(url(&harness), "#x=model");
}

#[test]
fn 表の開け閉めと並べと選んだ点と空間の目を替えると_url_の字が替わり_その字で開くと同じになる() {
    let mut harness = started("#view=space");
    open_sheet(&mut harness);
    assert_eq!(url(&harness), "#view=space&sheet=open");
    press(&mut harness, "並べる: モデル");
    // 名の欄は、初めは名の順（小さい順）。
    assert_eq!(url(&harness), "#view=space&sheet=open&sort=model");
    let at = spot(&harness, 0);
    click_at(&mut harness, at);
    assert_ne!(harness.state().status().selected, "");
    drag(&mut harness, MIDDLE, vec2(120.0, 40.0));
    let written = url(&harness);
    assert!(written.contains("&pick="), "{written}");
    assert!(written.contains("&eye="), "{written}");
    let before = harness.state().status();

    // 読み込み直す: 同じ字で開き、初めの答えの後に同じ表・並べ・選んだ点・目になる（字も元も同じ）。
    let reopened = started(&written);
    let after = reopened.state().status();
    assert_eq!(
        (after.sheet, after.sort, after.selected, after.eye),
        (before.sheet, before.sort, before.selected, before.eye)
    );
    assert_eq!(url(&reopened), written);
    assert_eq!(reopened.state().url_base(), Some(written.as_str()));

    // 目を初めに戻す（2 度押す）と、eye を消す。
    let mut harness = reopened;
    double_click_at(&mut harness, MIDDLE);
    assert!(!url(&harness).contains("eye="), "{}", url(&harness));
}

#[test]
fn 選んだ点が答えに無ければ選ばずに開き_url_の_pick_は元に入らない() {
    let harness = started("#pick=1/nobody");
    assert_eq!(harness.state().status().selected, "");
    assert_eq!(url(&harness), "");
    assert_eq!(harness.state().url_base(), Some(""));
}

#[test]
fn 並べる列が答えに無ければ初めの並べで開き_開いただけでは_url_を書かない() {
    let harness = started("#sort=nosuch");
    assert_eq!(harness.state().status().sort, "-cost");
    assert_eq!(url(&harness), "");
    assert_eq!(harness.state().url_base(), Some(""));
}

#[test]
fn 入口の_url_の目と選んだ点と並べは_データソースを替えたら当てずに捨てる() {
    // 答えの前にデータソースを替える: 外のデータソースの初めの答えに、開いた URL の目を当てない。
    let mut app = App::starting("#view=space&eye=-1.10,0.60,5.20&sort=runs");
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    let mut harness = harness(app);
    press_source(&mut harness, STUB);
    // 読んでいた castlist の答えは出さず、外のデータソースで読み直す。
    harness.state_mut().loaded(&answer(sample()));
    answer_now(&mut harness, NOW + 1000);
    let status = harness.state().status();
    assert_eq!(status.source, STUB);
    assert_eq!(status.eye, "-0.62,0.42,6.60");
    assert_eq!(status.sort, "-minutes");
    // 開いて初めの答えに当てた値も、データソースを替えて戻しても、当て直さない。
    let mut harness = started("#view=space&eye=-1.10,0.60,5.20");
    assert_eq!(harness.state().status().eye, "-1.10,0.60,5.20");
    harness.state_mut().listing_loaded(served(two()));
    harness.run();
    press_source(&mut harness, STUB);
    answer_now(&mut harness, NOW + 1000);
    press_source(&mut harness, "castlist");
    answer_now(&mut harness, NOW + 2000);
    assert_eq!(harness.state().status().eye, "-0.62,0.42,6.60");
}

/// 見本の答えの欄 `field` に、値からの link の型 `url`（host は `tracker.example`、名は `label`）を結んだ物（使用量の翻訳は、設定が
/// 無いと links を書かないので、試験が足す）。
fn with_link(mut frame: Frame, field: &str, url: &str, label: Option<&str>) -> Frame {
    let i = frame
        .index(field)
        .unwrap_or_else(|| panic!("欄 {field} が在る"));
    frame.fields[i].links = vec![Link {
        url: url.into(),
        host: "tracker.example".into(),
        label: Text {
            ja: label.map(Into::into),
            en: label.map(|l| format!("{l} (en)")),
        },
        except: Vec::new(),
    }];
    frame
}

const LINK_URL: &str = "https://tracker.example/tasks/{key}";
/// 値からの link の読み上げの名（見える字は「課題の記録 ↗」。名には欄の名と link の名が入る）。課題の欄の物。
const LINK_OPEN: &str = "課題 の 課題の記録 を開く";

#[test]
fn 右の盤は_link_の在る欄の値の下に_点の値を埋めた_link_と_host_を出し_押すと開く_url_を積む() {
    let mut harness = space(with_link(
        answer(sample()),
        "key",
        LINK_URL,
        Some("課題の記録"),
    ));
    assert!(!shown(&harness, LINK_OPEN), "選ぶ前は出さない");
    assert_eq!(harness.state().status().links, "");
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
    // link の在る欄（課題）の 1 つだけに出る。
    assert_eq!(harness.query_all_by_label(LINK_OPEN).count(), 1);
    assert!(
        shown(&harness, "tracker.example"),
        "開く前に host を字で見せる"
    );
    let link = harness.get_by_label(LINK_OPEN);
    assert_eq!(link.accesskit_node().role(), Role::Link);
    assert_eq!(
        harness.state().status().links,
        "key=https://tracker.example/tasks/t-2"
    );
    assert!(
        harness.state_mut().take_opens().is_empty(),
        "押すまでは積まない"
    );
    press(&mut harness, LINK_OPEN);
    assert_eq!(
        harness.state_mut().take_opens(),
        vec!["https://tracker.example/tasks/t-2".to_owned()]
    );
}

#[test]
fn 名の無い_link_は_読み上げの名に欄の名を入れる() {
    let mut harness = space(with_link(answer(sample()), "key", LINK_URL, None));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(
        harness
            .query_all_by_label("課題 の link（tracker.example）を開く")
            .count(),
        1
    );
}

#[test]
fn 課題の無い点には_link_を出さない() {
    // 点 2 の行（行 3・4）の課題を、名の表に無い番号にする（翻訳は無い値にし、画面は「（無し）」の名にまとめる）。
    let mut json = sample();
    json["rows"]["key"] = json!([0, 0, 0, 9, 9]);
    let mut harness = space(with_link(answer(json), "key", LINK_URL, Some("課題の記録")));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, KEY_2);
    assert_eq!(harness.query_all_by_label(LINK_OPEN).count(), 0);
    assert_eq!(harness.state().status().links, "");
}

/// 左の盤の、大きさの凡例の題の枠（盤のいちばん下の組の頭）。
fn size_title(harness: &Harness<'_, App>) -> egui::Rect {
    harness.get_by_label_contains("大きさ: ").rect()
}

/// 左の盤の上で輪を下へ回し、巻き終わるまで進める（輪は何枚かに分けて滑らかに効くので、枚の数を決めて進める）。
fn scroll_side(harness: &mut Harness<'_, App>) {
    harness.hover_at(pos2(100.0, 300.0));
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -2000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(20);
}

#[test]
fn 低い窓では_左の盤を巻いて_下の凡例まで読める() {
    let mut harness = space(answer(sample()));
    harness.set_size(vec2(1280.0, 480.0));
    harness.run();
    let eye = harness.state().eye();
    let before = size_title(&harness);
    assert!(before.top() > 480.0, "初めは窓の下に隠れる: {before:?}");
    scroll_side(&mut harness);
    let after = size_title(&harness);
    assert!(
        after.top() > 40.0 && after.bottom() < 480.0,
        "巻くと見える: {after:?}"
    );
    assert_eq!(harness.state().eye(), eye, "空間の目は動かない");
}

#[test]
fn 収まる窓では_左の盤は動かない() {
    let mut harness = space(answer(sample()));
    harness.set_size(vec2(1280.0, 1100.0));
    harness.run();
    let before = size_title(&harness);
    scroll_side(&mut harness);
    assert_eq!(size_title(&harness), before);
}

// ---- 形 ----

const SHAPE: &str = "形";
const NO_SHAPE: &str = "（なし）";
const SHAPE_ONLY_SPACE: &str = "形は空間（3D）だけで使えます";
/// 見本の点は、出力トークンの小さい順に 1・3・0・2（800・900・1,500・4,000）。4 つの段に 1 つずつ入る。
const SHAPED: &str = "#view=space&shape=outputTokens";

/// 形の欄と、段ごとの点の数の字（`data-shape`・`data-shape-steps`）。
fn shape(harness: &Harness<'_, App>) -> (String, String) {
    let status = harness.state().status();
    (status.shape, status.shape_steps)
}

/// 今の期間を読み直し、`next` を渡す。
fn reload(harness: &mut Harness<'_, App>, next: &Frame) {
    press(harness, RELOAD);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(next);
    harness.run();
}

#[test]
fn 形を選ぶと_段ごとの値の幅と点の数を凡例に出し_なしに戻すと消える() {
    let mut harness = space(answer(sample()));
    assert_eq!(shape(&harness), (String::new(), String::new()));
    let title = "形: 出力トークン";
    assert!(!shown(&harness, title));
    choose(&mut harness, SHAPE, "出力トークン");
    assert_eq!(
        shape(&harness),
        ("outputTokens".to_owned(), "1,1,1,1".to_owned())
    );
    for text in [title, "800", "900", "1,500", "4,000"] {
        assert!(shown(&harness, text), "凡例の「{text}」");
    }
    // 凡例の並びは、形・色・大きさ。
    let top = |label: &str| harness.get_by_label_contains(label).rect().top();
    assert!(top(title) < top("色: "));
    assert!(top("色: ") < top("大きさ: "));
    choose(&mut harness, SHAPE, NO_SHAPE);
    assert!(!shown(&harness, title));
    assert_eq!(shape(&harness), (String::new(), String::new()));
}

#[test]
fn 形の選びには_数の列だけが出る() {
    let mut harness = space(answer(sample()));
    harness.get_by_role_and_label(Role::ComboBox, SHAPE).click();
    harness.run();
    // 開いた一覧の外にも同じ字の部品が在るので、数で見る（一覧に在れば 1 つ増える）。
    let count = |harness: &Harness<'_, App>, label: &str| harness.query_all_by_label(label).count();
    let open = ["最大の total input tokens", "モデル", "時刻"].map(|label| count(&harness, label));
    harness.key_press(egui::Key::Escape);
    harness.run();
    let shut = ["最大の total input tokens", "モデル", "時刻"].map(|label| count(&harness, label));
    assert_eq!(open[0], shut[0] + 1, "数の列は出る");
    assert_eq!(open[1..], shut[1..], "名の列と時刻の列は出ない");
}

#[test]
fn 形だけを替えても_目と選んだ点は保ち_空間の欄も替えると目は既定に戻る() {
    let mut harness = space(answer(sample()));
    let eye = turned(&mut harness);
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    for item in ["出力トークン", "金額 (USD)", NO_SHAPE, "出力トークン"] {
        // 右の盤（選んだ点の中身）にも同じ字が在るので、一覧の項目（押せる部品）を名指す。
        harness.get_by_role_and_label(Role::ComboBox, SHAPE).click();
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, item)
            .scroll_to_me();
        harness.run();
        harness.get_by_role_and_label(Role::Button, item).click();
        harness.run();
        assert_eq!(harness.state().eye(), eye, "{item}");
        assert_eq!(harness.state().status().selected, KEY_2, "{item}");
        assert_eq!(spot(&harness, 2), at, "{item}");
    }
    harness.key_press(egui::Key::Escape);
    harness.run();
    choose(&mut harness, "Z 軸", "最大の total input tokens");
    assert_eq!(harness.state().eye(), Eye::default());
    assert_eq!(shape(&harness).1, "1,1,1,1", "形は残る");
}

#[test]
fn 形の段は_絞りと時の窓では替わらず_読み直しと期間の替わりで決め直す() {
    let mut harness = started(&format!("{SHAPED}&window={NOV_28}"));
    assert_eq!(harness.state().status().inside, 2);
    assert_eq!(shape(&harness).1, "1,1,1,1");
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().status().inside, 4, "窓を外した");
    type_filter(&mut harness, "haiku");
    assert_eq!(harness.state().status().listed, 1, "絞った");
    assert_eq!(shape(&harness).1, "1,1,1,1");
    // 点が 1 つ（出力 70）増えた答え: 70・800・900・1,500 と 4,000。
    reload(&mut harness, &with_new_row_first());
    assert_eq!(shape(&harness).1, "1,1,1,2");
    assert!(shown(&harness, "1,500 〜 4,000"));
    press(&mut harness, "7 日");
    assert!(harness.state_mut().poll(NOW + 2000).is_some());
    harness.state_mut().loaded(&without_row(3));
    harness.run();
    assert_eq!(shape(&harness).1, "1,1,1");
}

#[test]
fn 散布図では_形の欄は押せず訳を出し_選びは覚えている() {
    let mut harness = started(SHAPED);
    let disabled = |harness: &Harness<'_, App>| {
        harness
            .get_by_role_and_label(Role::ComboBox, SHAPE)
            .accesskit_node()
            .is_disabled()
    };
    assert_eq!(
        (disabled(&harness), shown(&harness, SHAPE_ONLY_SPACE)),
        (false, false)
    );
    press(&mut harness, "散布図");
    assert_eq!(
        (disabled(&harness), shown(&harness, SHAPE_ONLY_SPACE)),
        (true, true)
    );
    assert!(!shown(&harness, "形: 出力トークン"), "凡例は出さない");
    assert_eq!(shape(&harness), (String::new(), String::new()));
    // 選びは URL にも残る。
    assert_eq!(url(&harness), "#shape=outputTokens");
    press(&mut harness, "空間");
    assert_eq!(shape(&harness).1, "1,1,1,1");
    assert!(shown(&harness, "形: 出力トークン"));
}

#[test]
fn 並べた時は_散布図を触っても空間の形は残り_凡例と欄だけが散布図の物になる() {
    let mut harness = started("#shape=outputTokens");
    split_side_by_side(&mut harness);
    assert!(shown(&harness, "形: 出力トークン"));
    let scatter = axis_node(&harness, "横: 時刻").rect().center_top() - vec2(0.0, 60.0);
    click_at(&mut harness, scatter);
    assert_eq!(harness.state().screen(), Screen::Scatter);
    assert!(shown(&harness, SHAPE_ONLY_SPACE));
    assert!(!shown(&harness, "形: 出力トークン"));
    assert_eq!(shape(&harness).1, "1,1,1,1", "空間は見えている");
}

#[test]
fn 値の無い点は段に数えず_凡例の終わりに輪の行を出し_色を見る印には使わない() {
    let hash = "#view=space&x=host&y=host&z=bytes&color=host&size=bytes&shape=latency";
    let frame = hosts().replace("[12.0,30.0,7.5]", "[null,30.0,null]");
    assert_ne!(frame, hosts());
    let harness = framed(hash, &frame, Lang::Ja);
    assert_eq!(shape(&harness), ("latency".to_owned(), "1/2".to_owned()));
    assert!(shown(&harness, "値の無い点"));
    let at = spot(&harness, 1);
    assert_eq!(
        harness.state().status().probe,
        format!("{:.1},{:.1}", at.x, at.y),
        "値の在る、ただ 1 つの点"
    );
    // 値の無い点が無ければ、輪の行は出さない。
    let harness = framed(hash, &hosts(), Lang::Ja);
    assert_eq!(shape(&harness).1, "1,1,1");
    assert!(!shown(&harness, "値の無い点"));
}

#[test]
fn 読み直した答えに形の列が無ければ_形を外し_目は保つ() {
    let hash = "#view=space&x=host&y=host&z=latency&color=host&size=latency&shape=spend";
    let mut harness = framed(hash, &hosts(), Lang::Ja);
    assert_eq!(shape(&harness).0, "spend");
    let eye = turned(&mut harness);
    let next = hosts().replace("\"spend\"", "\"spent\"");
    reload(&mut harness, &Frame::parse(&next).unwrap());
    assert_eq!(shape(&harness), (String::new(), String::new()));
    assert_eq!(harness.state().eye(), eye);
}

/// 点 `i` の右下へ、写した所から `away`（画面の点の単位）だけ離れた所。
fn beside(harness: &Harness<'_, App>, i: usize, away: f32) -> Pos2 {
    spot(harness, i) + vec2(away, away) / std::f32::consts::SQRT_2
}

#[test]
fn 形を選ぶと_立体の角まで押して選べ_その外と_時の窓の外と_絞りで隠した点は選べない() {
    // 点 1 は、いちばん小さい点で、四面体（半径 4 の 1.54 倍まで角が届く）。遊びは 4 画素。
    let mut harness = started(SHAPED);
    let scale = harness.state().eye().apparent(1.0, depth(&harness, 1));
    let (solid, round) = (4.0 * 1.54 * scale + 4.0, 2.5 * scale + 4.0);
    let press_at = |harness: &mut Harness<'_, App>, away: f32| {
        harness.key_press(egui::Key::Escape);
        harness.run();
        let at = beside(harness, 1, away);
        click_at(harness, at);
        harness.state().status().selected
    };
    assert_eq!(press_at(&mut harness, solid - 0.5), KEY_1, "角の近く");
    assert_eq!(press_at(&mut harness, solid + 1.0), "", "角と遊びの外");
    // 丸の時は、同じ所は外。
    choose(&mut harness, SHAPE, NO_SHAPE);
    assert!(solid - 0.5 > round);
    assert_eq!(press_at(&mut harness, solid - 0.5), "", "丸の外");

    // 時の窓の外の点 0 と、絞りで隠した点 0。
    let mut harness = started(&format!("{SHAPED}&window={NOV_28}"));
    let at = spot(&harness, 0);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, "", "窓の外");
    let mut harness = started(&format!("{SHAPED}&filter=haiku"));
    let at = spot(&harness, 0);
    click_at(&mut harness, at);
    assert_eq!(harness.state().status().selected, "", "絞りで隠した");
}

/// [`jobs`] の初めの 2 点を、空間の同じ所に同じ大きさで重ねた画面（名と時刻の軸は使わない。形は `minutes`。初めの点の値は `first`）。
fn stacked(first: Value) -> Harness<'static, App> {
    let mut frame: Value = serde_json::from_str(&jobs(json!(null))).unwrap();
    let values = &mut frame["values"];
    values[3] = json!([first, 40.0, 12.0]);
    values[4] = json!([2.0, 2.0, 0.1]);
    values[5] = json!([1, 1, 0]);
    let hash = "#view=space&x=retries&y=spend&z=retries&color=lane&size=spend&shape=minutes";
    let harness = framed(hash, &frame.to_string(), Lang::Ja);
    assert_eq!(spot(&harness, 0), spot(&harness, 1), "重なる");
    harness
}

/// `at` を押して選ばれる点の鍵（前の選びは外しておく）。
fn pressed_at(harness: &mut Harness<'_, App>, at: Pos2) -> String {
    harness.key_press(egui::Key::Escape);
    harness.run();
    click_at(harness, at);
    harness.state().status().selected
}

#[test]
fn 輪の穴を押すと_穴に見えている点を選び_輪を押すと輪を選ぶ() {
    let mut harness = stacked(json!(null));
    assert_eq!(shape(&harness).1, "1,1/1");
    let center = spot(&harness, 0);
    assert_eq!(pressed_at(&mut harness, center), JOBS[1], "穴");
    // 輪の帯のどこかは、初めの点（同じ深さなら先の点）。
    let picked: Vec<String> = (1..20)
        .map(|k| pressed_at(&mut harness, center + vec2(k as f32, 0.0)))
        .collect();
    assert!(picked.iter().any(|key| key == JOBS[0]), "{picked:?}");
}

#[test]
fn 四面体の角の脇を押すと_そこに見えている奥の点を選ぶ() {
    let mut harness = stacked(json!(5.0));
    assert_eq!(shape(&harness).1, "1,1,1");
    let center = spot(&harness, 0);
    assert_eq!(pressed_at(&mut harness, center), JOBS[0], "四面体の真ん中");
    // 中心から同じ長さ（半径 15.5 の少し内）の所を 1 周すると、四面体の上と、四面体の脇に見えている点の上が在る。
    let away = 14.0 * harness.state().eye().apparent(1.0, depth(&harness, 0));
    let picked: Vec<String> = (0..16)
        .map(|k| {
            let turn = egui::Vec2::angled(std::f32::consts::TAU * k as f32 / 16.0);
            pressed_at(&mut harness, center + turn * away)
        })
        .collect();
    for key in [JOBS[0], JOBS[1]] {
        assert!(picked.iter().any(|picked| picked == key), "{picked:?}");
    }
}

#[test]
fn 描き手には_形を選んだ時だけ段の番号と角まで入る半径を渡し_空間が見えなくなったら手放させる() {
    let recorder = Recorder::default();
    let mut harness = handed(&recorder);
    let solid = || {
        let drawn = recorder.0.lock().unwrap();
        drawn.iter().rev().find_map(|d| d.solid.clone()).unwrap()
    };
    let (form, radius, reach) = solid();
    assert_eq!(form, None);
    assert_eq!(radius, reach, "丸は、円のまま");
    recorder.take();
    choose(&mut harness, SHAPE, "出力トークン");
    let (form, solid_radius, reach) = solid();
    assert_eq!(form, Some(vec![2, 0, 3, 1]));
    assert!(reach.iter().zip(&solid_radius).all(|(a, b)| a > b));
    // いちばん小さい点だけが大きくなり、いちばん大きい点は替わらない。
    assert_eq!((radius[1], solid_radius[1]), (2.5, 4.0));
    assert_eq!(radius[2], solid_radius[2]);
    assert_eq!(recorder.take().1, vec![4], "点を送るのは、替えた時の 1 度");
    choose(&mut harness, SHAPE, NO_SHAPE);
    assert_eq!(solid().0, None, "外すと丸に戻る");
    assert_eq!(*recorder.1.lock().unwrap(), 0, "見えている間は手放さない");
    press(&mut harness, "散布図");
    assert!(*recorder.1.lock().unwrap() > 0);
    // 空間のまま、行の無い答えに替わった時も手放し、行が戻れば点を送り直す。
    press(&mut harness, "空間");
    recorder.take();
    *recorder.1.lock().unwrap() = 0;
    reload(&mut harness, &empty());
    assert!(*recorder.1.lock().unwrap() > 0, "行が無い");
    reload(&mut harness, &answer(sample()));
    assert_eq!(recorder.take().1, vec![4], "行が戻った");
}

#[test]
fn url_の_shape_で開き_選ぶと書き_選ばなければ書かない() {
    let mut harness = started(SHAPED);
    assert_eq!(url(&harness), SHAPED);
    assert_eq!(harness.state().url_base(), Some(SHAPED));
    choose(&mut harness, SHAPE, NO_SHAPE);
    assert_eq!(url(&harness), "#view=space");
    choose(&mut harness, SHAPE, "金額 (USD)");
    assert_eq!(url(&harness), "#view=space&shape=cost");
    // 無い列と名の列は読み飛ばす。
    for hash in ["#view=space&shape=nothing", "#view=space&shape=model"] {
        let harness = started(hash);
        assert_eq!(shape(&harness).0, "", "{hash}");
        assert_eq!(url(&harness), "#view=space", "{hash}");
    }
    let harness = started("#view=space&shape=apiRequestCount");
    // リクエスト数は 4・2・6・2。同じ値の点は、同じ段。
    assert_eq!(shape(&harness).1, "2,1,1");
}

#[test]
fn 形を選んだ低い窓でも_左の盤を巻いて_下の凡例まで読める() {
    let mut harness = started(SHAPED);
    harness.set_size(vec2(1280.0, 480.0));
    harness.run();
    assert!(size_title(&harness).top() > 480.0, "初めは窓の下に隠れる");
    scroll_side(&mut harness);
    let after = size_title(&harness);
    assert!(
        after.top() > 40.0 && after.bottom() < 480.0,
        "巻くと見える: {after:?}"
    );
}

/// 描く速さの板の題と、左の盤のチェック。
const GAUGE: &str = "描く速さ";
const GAUGE_CHECK: &str = "描く速さを出す（F）";

/// 描き手が最後に受けた枚で、GPU の長さを測るように言われたか。
fn timed(recorder: &Recorder) -> bool {
    recorder.0.lock().unwrap().last().unwrap().timed
}

/// 板の数を、止まった後の 1 枚にする（前の枚から長く空けて描く）。
fn idle(harness: &mut Harness<'_, App>) {
    let now = harness.ctx.input(|i| i.time);
    harness.input_mut().time = Some(now + 60.0);
    harness.step();
}

#[test]
fn 描く速さの板は_初めは出さず_f_で出して消し_url_に残る() {
    let recorder = Recorder::default();
    let mut harness = handed(&recorder);
    assert!(!shown(&harness, GAUGE));
    assert_eq!(harness.state().status().fps, "");
    harness.key_press(egui::Key::F);
    harness.run();
    assert!(shown(&harness, GAUGE));
    assert!(shown(&harness, "F で閉じる"));
    assert_eq!(url(&harness), "#view=space&fps=1");
    assert!(timed(&recorder), "開いている間は GPU の長さを測る");
    // 止まっている間は、数を出さず「止まっている」。
    idle(&mut harness);
    assert!(shown(&harness, "止まっている"));
    assert_eq!(harness.state().status().fps, "idle");
    harness.key_press(egui::Key::F);
    harness.run();
    assert!(!shown(&harness, GAUGE));
    assert_eq!(url(&harness), "#view=space");
    assert_eq!(harness.state().status().fps, "");
    harness.run();
    assert!(!timed(&recorder), "閉じている間は GPU の時刻を取らない");
    // Ctrl・⌘ を押しながらの F は、ブラウザの物（板を出さない）。
    harness.key_press_modifiers(Modifiers::COMMAND, egui::Key::F);
    harness.run();
    assert!(!shown(&harness, GAUGE));
}

#[test]
fn 描く速さの板は_url_の_fps_1_で開き_チェックで閉じ_散布図では出さない() {
    let mut app = starting("#view=space&fps=1").with_renderer(Box::new(Recorder::default()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    assert!(shown(&harness, GAUGE));
    assert!(shown(&harness, "描き方 きれい（自動）"));
    assert!(shown(&harness, "GPU: 測れない ・ CPU —"));
    press(&mut harness, GAUGE_CHECK);
    assert!(!shown(&harness, GAUGE));
    press(&mut harness, GAUGE_CHECK);
    assert!(shown(&harness, GAUGE));
    // 散布図には出さない（F も効かない）。
    press(&mut harness, "散布図");
    assert!(!shown(&harness, GAUGE));
    assert_eq!(harness.state().status().fps, "");
    harness.key_press(egui::Key::F);
    harness.run();
    press(&mut harness, "空間");
    assert!(shown(&harness, GAUGE), "散布図の F で閉じていない");
    // 選んだ描き方は、自動と書かない。
    press(&mut harness, "軽い");
    assert!(shown(&harness, "描き方 軽い"));
}

/// GPU の長さを測れる（か WebGL2 の）描き手。測れるなら、毎枚 10.5 ミリ秒を返す。
#[derive(Debug)]
struct Clocked(Timing);

impl Renderer for Clocked {
    fn draw(&mut self, _painter: &egui::Painter, _scene: Scene<'_>) {}

    fn timing(&self) -> Timing {
        self.0
    }

    fn take_gpu(&mut self) -> Vec<f32> {
        match self.0 {
            Timing::Able => vec![10.5],
            _ => Vec::new(),
        }
    }
}

#[test]
fn 描く速さの板の_gpu_の行は_webgpu_なら長さ_webgl2_なら測れない() {
    for (timing, line, data) in [
        (Timing::Able, "GPU（点） 10.5 ms ・ CPU 2.0 ms", "10.50"),
        (
            Timing::WebGl2,
            "GPU: 測れない（WebGL2） ・ CPU 2.0 ms",
            "none",
        ),
    ] {
        let mut app = starting("#view=space&fps=1").with_renderer(Box::new(Clocked(timing)));
        assert!(app.poll(NOW).is_some());
        app.loaded(&answer(sample()));
        let mut harness = harness(app);
        harness.state_mut().cpu(0.002);
        harness.run();
        idle(&mut harness);
        assert!(shown(&harness, line), "{timing:?}");
        assert_eq!(harness.state().status().gpu_ms, data, "{timing:?}");
    }
}

#[test]
fn 狭い窓では_描く速さの板を右下の_1_行に縮める() {
    let mut app = starting("#view=space&fps=1").with_renderer(Box::new(Clocked(Timing::Able)));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 640.0))
        .with_max_steps(8)
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    harness.run();
    idle(&mut harness);
    assert!(!shown(&harness, GAUGE));
    assert!(shown(
        &harness,
        "止まっている・GPU（点） 10.5 ms・きれい（自動）"
    ));
    // 英語の画面。
    choose_lang(&mut harness, "English");
    idle(&mut harness);
    assert!(shown(&harness, "idle · GPU (points) 10.5 ms · Fine (auto)"));
}

// ---- 見えない字（HEPTASCOPE-13）: データソースから来た字は、描く前に印 `[U+XXXX]` に替える ----

/// 画面から消える字の見本（幅の無い字・向きの字・tag の字）。
const HIDDEN: &str = "\u{200B}\u{202E}\u{E0041}";
/// [`HIDDEN`] を描いた印。
const MARKS: &str = "[U+200B][U+202E][U+E0041]";

/// 軸の目盛りの上限（40 字）の近くで印が切れる値: `x` 35 字と幅の無い字（印で 43 字）。目盛りで切ると印は丸ごと落ちる。
fn near_cap() -> String {
    format!("{}\u{200B}y", "x".repeat(35))
}

/// 見せる字の欄のみな（題・列の見出し・説明・link の名・値の解説・通貨・字の値）に [`HIDDEN`] を入れた frame（`asOf` は芯が時刻として
/// 確かめるので入れられない）。
fn hidden_frame() -> Frame {
    let h = HIDDEN;
    stub_frame(json!({
        "protocol": "heptascope/1",
        "source": {"name": STUB, "title": {"ja": format!("題{h}"), "en": format!("Title{h}")}},
        "from": "2026-10-28T12:34:56Z",
        "to": "2026-11-28T12:34:56Z",
        "asOf": "2026-11-28T12:30:00.000Z",
        "fields": [
            {"name": "time", "type": "datetime", "role": "time"},
            {"name": "who", "type": "string", "role": "dimension", "key": true,
             "label": {"ja": format!("名{h}"), "en": format!("Who{h}")},
             "description": {"ja": format!("説明{h}"), "en": format!("About{h}")},
             "links": [{"url": "https://records.example/{who}", "label": {"ja": format!("記録{h}"), "en": format!("Record{h}")}}],
             "valueNotes": {"items": {
                 format!("a{h}1"): {"text": {"ja": format!("解説{h}"), "en": format!("Note{h}")}}
             }}},
            {"name": "cost", "type": "number", "role": "measure", "currency": format!("US{h}D"),
             "label": {"ja": "額", "en": "Cost"}}
        ],
        "values": [
            ["2026-11-27T09:00:00Z", "2026-11-27T10:00:00Z", "2026-11-28T09:00:00Z", "2026-11-28T10:00:00Z"],
            [format!("a{h}1"), format!("b{h}2"), "c3".to_owned(), near_cap()],
            [1.5, 4.0, 30.0, 8.0]
        ],
        "hints": {
            "defaults": {
                "scatter": {"x": "cost", "y": "who", "color": "cost", "size": "cost"},
                "space": {"x": "cost", "y": "who", "z": "time", "color": "cost", "size": "cost"}
            },
            "views": ["scatter", "space"]
        }
    }))
}

/// 今の画面の、描いた形の字（[`drawn_texts`]。表の升・目盛り・吹き出しのように、部品の木に載らない字も）と、部品の木の名と値
/// （読み上げの名）。
fn drawn_and_named(harness: &Harness<'_, App>) -> Vec<String> {
    let mut out = drawn_texts(harness);
    for node in harness.query_all_by(|_| true) {
        let node = node.accesskit_node();
        out.extend(node.label());
        out.extend(node.value());
    }
    out
}

/// 描いた字と部品の名のどこにも、画面から消える字が無いことを見る（`what` は今の画面の名。改行は、画面が行を分けるのに使うので除く）。
/// 描いた形の字（[`drawn_texts`]）では、印が途中で切れずに丸ごと在ること（`[U+` の後が 16 進と `]`）も見る（部品の木は、折り返した
/// 行ごとに字を分けるので見ない）。印が 1 つは描かれていることも見る。
fn no_hidden(harness: &Harness<'_, App>, what: &str) {
    for text in drawn_texts(harness) {
        for (at, _) in text.match_indices("[U+") {
            let rest = &text[at + 3..];
            let hex = rest.chars().take_while(char::is_ascii_hexdigit).count();
            assert!(
                (4..=6).contains(&hex) && rest[hex..].starts_with(']'),
                "{what}: 印が途中で切れている: {text:?}"
            );
        }
    }
    let texts = drawn_and_named(harness);
    for text in &texts {
        assert!(
            !text
                .chars()
                .any(|c| c != '\n' && heptascope_app::shown::hidden(c)),
            "{what}: 消える字が残る: {text:?}"
        );
    }
    assert!(
        texts.iter().any(|t| t.contains(MARKS)),
        "{what}: 印 {MARKS} が描かれている"
    );
}

#[test]
fn データソースから来た字は_どの画面でも_消える字を印にして描く() {
    // 空間の点の形も、額で描く（形の凡例の段の字）。
    let mut app = starting("#shape=cost");
    assert!(app.poll(NOW).is_some());
    app.loaded(&hidden_frame());
    let mut harness = harness(app);
    // 散布図: 凡例（色・大きさ）・軸の名・目盛り・左の盤の欄の名。
    no_hidden(&harness, "散布図");
    // 表。
    open_sheet(&mut harness);
    no_hidden(&harness, "表");
    // 空間: 目盛り・軸の矢印の名・形の凡例。点に指を乗せる（吹き出し）・押す（右の盤: 値・値の解説・link の名）。
    press(&mut harness, "空間");
    no_hidden(&harness, "空間");
    assert_eq!(
        harness.state().status().shape,
        "cost",
        "形の凡例を描いている"
    );
    let at = spot(&harness, 0);
    harness.hover_at(at);
    harness.run();
    no_hidden(&harness, "吹き出し");
    click_at(&mut harness, at);
    no_hidden(&harness, "右の盤");
}

#[test]
fn 印に替えても_frame_の値と_data_の欄は替えない() {
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.loaded(&hidden_frame());
    let mut harness = harness(app);
    press(&mut harness, "空間");
    // 幅の無い字を含む値の点（a…1・b…2・x…y）を押し、選んだ点の鍵（`data-selected`）と link の URL（`data-links`）が、
    // 元の字（幅の無い字を `%` の形に逃がした物）から作られ、印の字が入らないことを見る。
    let mut seen = 0;
    for i in 0..4 {
        let at = spot(&harness, i);
        click_at(&mut harness, at);
        let status = harness.state().status();
        assert!(!status.selected.contains("[U+"), "{}", status.selected);
        assert!(!status.links.contains("[U+"), "{}", status.links);
        if status.selected.contains("%E2%80%8B") {
            assert!(status.links.contains("%E2%80%8B"), "{}", status.links);
            seen += 1;
        }
    }
    assert_eq!(seen, 3, "幅の無い字を含む値の点は 3 つ");
}

/// 結びの見本の frame（[`issues`]・[`usage_rows`]）の、見せる字（題・列の見出し・通貨・字の値）に [`HIDDEN`] を足した物。
/// 結びの名（[`JOIN_LABEL`]）は押すので替えない。鍵の値は両方の表で同じに足すので、結びは前と同じに結ぶ。
fn with_hidden(mut frame: Value) -> Value {
    fn add(text: &mut Value) {
        if let Some(s) = text.as_str() {
            *text = json!(format!("{s}{HIDDEN}"));
        }
    }
    for lang in ["ja", "en"] {
        add(&mut frame["source"]["title"][lang]);
    }
    let fields = frame["fields"].as_array_mut().unwrap();
    let mut strings = Vec::new();
    for (i, field) in fields.iter_mut().enumerate() {
        for lang in ["ja", "en"] {
            add(&mut field["label"][lang]);
        }
        add(&mut field["currency"]);
        if field["type"] == "string" {
            strings.push(i);
        }
    }
    for i in strings {
        for value in frame["values"][i].as_array_mut().unwrap() {
            add(value);
        }
    }
    frame
}

#[test]
fn 結んだ点の画面も_消える字を印にして描く() {
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(three()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(with_hidden(issues())));
    let mut harness = harness(app);
    press(&mut harness, JOIN_LABEL);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness
        .state_mut()
        .loaded(&stub_frame(with_hidden(issues())));
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness
        .state_mut()
        .loaded(&stub_frame(with_hidden(usage_table())));
    harness.run();
    // 結んだ列の名（列の名と表の名をつないだ字）・結べなかった物の注（表の名・通貨）。
    let status = harness.state().status();
    assert_eq!(status.kind, "joined", "結んだ");
    assert_ne!(status.unmatched, "", "結べなかった物の注を描いている");
    no_hidden(&harness, "結び");
    // 結んだ点を押す: 右の盤の表ごとの素の行（表の名・列の名・値）。
    let at = scatter_spot(&harness, 0);
    click_at(&mut harness, at);
    assert_ne!(harness.state().status().raw_rows, "", "素の行を描いている");
    no_hidden(&harness, "素の行");
}

// ---- 自動の読み直しの間と、設定の画面（HEPTASCOPE-19） ----

/// 歯車の読み上げの名。
const GEAR: &str = "設定";
const GEAR_STOPPED: &str = "設定（自動の読み直しは止めている）";

#[test]
fn 自動の読み直しは_選んだ間ごとに_前に読み始めた時から数える() {
    for refresh in [Refresh::Five, Refresh::Ten, Refresh::Thirty, Refresh::Hour] {
        let ms = refresh.ms().unwrap();
        let mut app = fresh().with_refresh(refresh);
        assert!(app.poll(NOW).is_some());
        app.loaded(&answer(sample()));
        assert_eq!(app.poll(NOW + ms - 1), None, "{refresh:?}");
        assert!(app.poll(NOW + ms).is_some(), "{refresh:?}");
    }
    // 既定は 10 分（今までの間）。
    assert_eq!(Refresh::default().ms(), Some(REFRESH_MS));
    assert_eq!(fresh().refresh(), Refresh::Ten);
}

#[test]
fn 止めると_間では読まず_読み直す_と期間の選び替えでは読む() {
    let mut app = fresh().with_refresh(Refresh::Off);
    // 初めの読みは、止めていても読む。
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    assert_eq!(harness.state_mut().poll(NOW + 365 * DAY), None);
    harness.get_by_label(RELOAD).click();
    harness.run();
    assert!(harness.state_mut().poll(NOW + 365 * DAY + 1).is_some());
    harness.state_mut().loaded(&answer(sample()));
    harness.run();
    harness.get_by_label("7 日").click();
    harness.run();
    assert!(harness.state_mut().poll(NOW + 365 * DAY + 2).is_some());
    // 読めなかった後も、止めていれば間では読み直さない。
    harness.state_mut().failed(Failure::Busy);
    assert_eq!(harness.state_mut().poll(NOW + 730 * DAY), None);
}

#[test]
fn 間を選び替えると_前に読み始めた時から新しい間で数え直し_過ぎていればすぐ読む() {
    let minute = 60_000;
    // 延ばす: 10 分 → 30 分。10 分では読まず、30 分で読む。
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    assert_eq!(app.poll(NOW + 9 * minute), None);
    app.choose_refresh(Refresh::Thirty);
    assert_eq!(app.poll(NOW + 10 * minute), None);
    assert_eq!(app.poll(NOW + 30 * minute - 1), None);
    assert!(app.poll(NOW + 30 * minute).is_some());
    // 縮める: 10 分 → 5 分。もう 6 分たっていれば、すぐ読む。
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    assert_eq!(app.poll(NOW + 6 * minute), None);
    app.choose_refresh(Refresh::Five);
    assert!(app.poll(NOW + 6 * minute).is_some());
}

#[test]
fn 間の字は_覚える字と読める字が同じで_知らない字は読まない() {
    for refresh in Refresh::ALL {
        assert_eq!(Refresh::parse(refresh.id()), Some(refresh));
    }
    assert_eq!(
        Refresh::ALL.map(Refresh::id),
        ["off", "5", "10", "30", "60"]
    );
    for unknown in ["", "15", "OFF", "10 分"] {
        assert_eq!(Refresh::parse(unknown), None, "{unknown}");
    }
    // 選べる間の最長は 1 時間（行を読み足す形の読み足しの幅 3 時間より短く保つ）。
    let longest = Refresh::ALL.iter().filter_map(|r| r.ms()).max().unwrap();
    assert!(longest < 3 * 3_600_000);
}

#[test]
fn 歯車で設定の画面を開き_間を選ぶとすぐ効いて覚える印が立ち_esc_と歯車と戻る_link_で閉じる() {
    let mut harness = loaded(answer(sample()));
    assert_eq!(harness.state().status().settings, "shut");
    assert!(!harness.state().status().gear_at.is_empty());
    harness.get_by_label(GEAR).click();
    harness.run();
    assert_eq!(harness.state().status().settings, "open");
    assert!(harness.state().settings_open());
    // 帯の下は設定の画面（左の盤・表・タイムラインは出さない）。
    assert!(shown(&harness, "読み直す間"));
    // 名と初めの button の間は、button どうしの間（8）の 2 倍。
    let name = harness.get_by_label("読み直す間").rect();
    let first = harness.get_by_label("止める").rect();
    let second = harness.get_by_label("5 分").rect();
    assert!(
        (first.left() - name.right() - 2.0 * (second.left() - first.right())).abs() < 0.5,
        "{name:?} {first:?} {second:?}"
    );
    assert!(shown(
        &harness,
        "設定は、このブラウザだけに覚える（ほかのブラウザでは、初めの値で開く）。"
    ));
    assert!(!shown(&harness, "項目の割り当て"));
    // 間の button は Refresh::ALL の順に、中心が data-refresh-at に出る。
    let at = harness.state().status().refresh_at;
    assert_eq!(at.split(';').count(), Refresh::ALL.len(), "{at}");
    harness.get_by_label("30 分").click();
    harness.run();
    assert_eq!(harness.state().status().refresh, "30");
    assert_eq!(harness.state_mut().take_refresh(), Some(Refresh::Thirty));
    assert_eq!(harness.state_mut().take_refresh(), None);
    // 同じ間を選び直しても、覚え直さない。
    harness.get_by_label("30 分").click();
    harness.run();
    assert_eq!(harness.state_mut().take_refresh(), None);
    // Esc で閉じる。選んだ間はそのまま。
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().status().settings, "shut");
    assert_eq!(harness.state().status().refresh_at, "");
    assert_eq!(harness.state().refresh(), Refresh::Thirty);
    // 歯車をもう 1 度押しても閉じる。
    harness.get_by_label(GEAR).click();
    harness.run();
    harness.get_by_label(GEAR).click();
    harness.run();
    assert_eq!(harness.state().status().settings, "shut");
    // 「← 元の画面へ（Esc）」でも閉じる。
    harness.get_by_label(GEAR).click();
    harness.run();
    harness.get_by_label("← 元の画面へ（Esc）").click();
    harness.run();
    assert_eq!(harness.state().status().settings, "shut");
    assert!(shown(&harness, "項目の割り当て"));
}

#[test]
fn 設定の画面の_この画面について_はバージョンと_licenses_の_link() {
    let mut harness = loaded(answer(sample()));
    harness.get_by_label(GEAR).click();
    harness.run();
    harness.get_by_label("この画面について").click();
    harness.run();
    assert!(shown(
        &harness,
        &format!("heptascope {}", env!("CARGO_PKG_VERSION"))
    ));
    harness
        .get_by_label("この画面に入っているソフトウェアのライセンス")
        .click();
    harness.run();
    assert_eq!(
        harness.state_mut().take_opens(),
        vec!["licenses/heptascope-web.third-party.txt".to_owned()]
    );
}

#[test]
fn 帯に自動の読み直しの間を出し_止めると止めている字と歯車の名で言う() {
    let mut harness = loaded(answer(sample()));
    assert!(shown(
        &harness,
        "2026-11-28 12:34 UTC にすべて読めた ・ 5 行 ・ 4 点 ・ 10 分ごと"
    ));
    assert!(harness.query_by_label(GEAR).is_some());
    harness.get_by_label(GEAR).click();
    harness.run();
    harness.get_by_label("止める").click();
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().status().refresh, "off");
    assert!(shown(
        &harness,
        "2026-11-28 12:34 UTC にすべて読めた ・ 5 行 ・ 4 点 ・ 自動の読み直しは止めている"
    ));
    // 止めている間は、歯車の読み上げの名でも言う（帯の字が入らない窓でも見える印と同じ時）。
    assert!(harness.query_by_label(GEAR).is_none());
    assert!(harness.query_by_label(GEAR_STOPPED).is_some());
}

#[test]
fn 選び箱で選んだ言語だけを覚える印にし_lang_で開いただけでは立てない() {
    let mut opened = started("#lang=en");
    assert_eq!(opened.state_mut().take_lang(), None);
    let mut harness = loaded(answer(sample()));
    assert_eq!(harness.state_mut().take_lang(), None);
    assert!(!harness.state().status().lang_at.is_empty());
    assert_eq!(harness.state().status().lang_at.split(';').count(), 1);
    harness
        .get_by_role_and_label(Role::ComboBox, "言語")
        .click();
    harness.run();
    // 一覧を開いている間は、言語の名の中心も書く（e2e が押す）。
    assert_eq!(
        harness.state().status().lang_at.split(';').count(),
        1 + Lang::ALL.len()
    );
    harness.get_by_label("English").click();
    harness.run();
    assert_eq!(harness.state_mut().take_lang(), Some(Lang::En));
    assert_eq!(harness.state_mut().take_lang(), None);
}

#[test]
fn 言語の名の中心は_一覧を押せる枠になってから書く() {
    // 一覧を開いた初めの枠は、egui が一覧の大きさを測る枠（見えず、押せない。名の部品の幅が後の枠と違い、中心もずれる）。その枠では言語の名の
    // 中心を書かない（ブラウザは押しと離しのたびに枠を描くので、書いてすぐ押すと、押しが一覧に当たらず、一覧が閉じるだけになる）。
    let mut harness = loaded(answer(sample()));
    harness
        .get_by_role_and_label(Role::ComboBox, "言語")
        .click();
    harness.step();
    // 初めの枠は箱の中心だけ（空でない 1 点で、次の枠の頭と同じ）。
    let first = harness.state().status().lang_at;
    assert!(!first.is_empty());
    assert_eq!(first.split(';').count(), 1);
    harness.step();
    let at = harness.state().status().lang_at;
    assert_eq!(at.split(';').next(), Some(first.as_str()));
    let spots: Vec<Pos2> = at
        .split(';')
        .map(|spot| {
            let (x, y) = spot.split_once(',').unwrap();
            pos2(x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    assert_eq!(spots.len(), 1 + Lang::ALL.len());
    // 書いた中心は、言語の名の部品の上にある。
    assert!(harness.get_by_label("English").rect().contains(spots[2]));
    click_at(&mut harness, spots[2]);
    assert_eq!(harness.state_mut().take_lang(), Some(Lang::En));
}

#[test]
fn 設定の画面を開いている間は_space_で再生せず_esc_は時の窓も選んだ点も外さずに閉じるだけ() {
    // 時の窓: Space で再生せず、Esc で外さない。
    let start = win(day(10), day(12));
    let mut harness = started(&format!("#window={}", start.text()));
    let window = harness.state().window();
    assert!(window.is_some());
    harness.get_by_label(GEAR).click();
    harness.run();
    harness.key_press(egui::Key::Space);
    harness.run();
    assert!(!harness.state().playing());
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().status().settings, "shut");
    assert_eq!(harness.state().window(), window);
    // 選んだ点: Esc で外さない。F で描く速さの板を出し入れしない。
    let mut harness = space(answer(sample()));
    let at = spot(&harness, 2);
    click_at(&mut harness, at);
    let selected = harness.state().status().selected;
    assert!(!selected.is_empty());
    let fps = harness.state().status().fps;
    harness.get_by_label(GEAR).click();
    harness.run();
    harness.key_press(egui::Key::F);
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().status().settings, "shut");
    assert_eq!(harness.state().status().selected, selected);
    assert_eq!(harness.state().status().fps, fps);
}

#[test]
fn 間の選び替えと設定の開け閉めは_url_を書き出す印にしない() {
    // 初めの答えの前に間を替えても、開いて初めの答えの URL の元を持つ（言語を替えた時は持たない）。
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.choose_refresh(Refresh::Thirty);
    app.loaded(&answer(sample()));
    assert!(app.url_base().is_some());
    let mut harness = harness(app);
    let before = harness.state().url();
    harness.get_by_label(GEAR).click();
    harness.run();
    harness.get_by_label("5 分").click();
    harness.run();
    assert_eq!(harness.state().refresh(), Refresh::Five);
    assert_eq!(harness.state().url(), before);
}

#[test]
fn 設定の画面を開いている間は_左の盤を描かないので_データソースの切り替えの中心を空にする() {
    let mut app = App::new();
    app.listing_loaded(served(two()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    let mut harness = harness(app);
    assert!(!harness.state().status().sources_at.is_empty());
    harness.get_by_label(GEAR).click();
    harness.run();
    assert_eq!(harness.state().status().settings, "open");
    assert_eq!(harness.state().status().sources_at, "");
    assert_eq!(harness.state().status().kinds_at, "");
    // 閉じると、また描いて書く。
    harness.key_press(egui::Key::Escape);
    harness.run();
    harness.run();
    assert!(!harness.state().status().sources_at.is_empty());
}

// ---- 読み足し（手がかり `appendOnly` の表は、自動の読み直しで直近 3 時間だけを読み、持つ行と継ぐ） ----

/// 記録の表の frame（窓 `[from, to)`・行は `(time, name, n)`）。`append` なら手がかり `appendOnly` を書く。
fn log_frame(request: &Request, rows: &[(&str, &str, f64)], append: bool) -> Frame {
    let mut json = json!({
        "protocol": "heptascope/1",
        "source": {"name": "logs"},
        "from": request.from,
        "to": request.to,
        "asOf": request.to,
        "fields": [
            {"name": "time", "type": "datetime", "role": "time"},
            {"name": "name", "type": "string", "role": "dimension"},
            {"name": "n", "type": "number", "role": "measure"}
        ],
        "values": [
            rows.iter().map(|r| r.0).collect::<Vec<_>>(),
            rows.iter().map(|r| r.1).collect::<Vec<_>>(),
            rows.iter().map(|r| r.2).collect::<Vec<_>>()
        ]
    });
    if append {
        json["hints"] = json!({"appendOnly": true});
    }
    Frame::parse(&json.to_string()).unwrap()
}

/// 初めに期間の全部を読んだ記録の表の行（31 日の窓 `[10-28T12:34:56, 11-28T12:34:56)` の中）。
const LOGS: &[(&str, &str, f64)] = &[
    ("2026-11-27T10:00:00Z", "a", 1.0),
    ("2026-11-28T09:00:00Z", "b", 2.0),
    ("2026-11-28T11:00:00Z", "c", 3.0),
];

/// 記録の表の初めの答えを出した画面（`append` なら手がかり `appendOnly`）。
fn logs_app(append: bool) -> App {
    let mut app = fresh();
    let request = app.poll(NOW).expect("初めの読み");
    app.loaded(&log_frame(&request, LOGS, append));
    app
}

/// 31 日の期間の全部を読む問い（`at` に読み始めた時）。
fn whole(at: i64) -> Request {
    back(at, Period::Month.seconds())
}

#[test]
fn 読み足しの幅は_選べる自動の読み直しの間の最長より長く_全部を読む間はそれより長い() {
    let longest = Refresh::ALL.iter().filter_map(|r| r.ms()).max().unwrap();
    assert!(longest < EXTEND_MS);
    const { assert!(EXTEND_MS < FULL_EVERY_MS) };
    assert_eq!((EXTEND_MS, FULL_EVERY_MS), (3 * 3_600_000, 6 * 3_600_000));
}

#[test]
fn 足すだけの表は_自動の読み直しで持つ答えの終わりから_3_時間だけを読み足し_継いだ行を出す() {
    let mut app = logs_app(true);
    let status = app.status();
    assert_eq!((status.read, status.rows), ("full", 3));
    assert_eq!(status.full_at, "2026-11-28T12:34:56Z");
    let request = app.poll(NOW + REFRESH_MS).expect("読み足し");
    assert_eq!(
        request,
        Request {
            from: "2026-11-28T09:34:56Z".to_owned(),
            to: "2026-11-28T12:44:56Z".to_owned(),
            source: Some(SOURCE.to_owned()),
            table: None,
            next: None,
        }
    );
    // 3 時間の内の行（c）は読んだ物で置き換わり、新しい行（d）が足される。窓より前の時刻の行（決まりから外れた物）は捨てる。
    app.loaded(&log_frame(
        &request,
        &[
            ("2026-11-28T08:00:00Z", "x", 9.0),
            ("2026-11-28T11:00:00Z", "c", 3.0),
            ("2026-11-28T12:40:00Z", "d", 4.0),
        ],
        true,
    ));
    let status = app.status();
    assert_eq!(
        (status.state, status.read, status.rows),
        ("ready", "extend", 4)
    );
    assert_eq!(status.as_of, "2026-11-28T12:44:56Z");
    // 全部を読み始めた時刻は、読み足しでは替わらない。
    assert_eq!(status.full_at, "2026-11-28T12:34:56Z");
    // 次の読み足しも、持つ答えの終わり（12:44:56）から数える。
    let request = app.poll(NOW + 2 * REFRESH_MS).expect("2 度目の読み足し");
    assert_eq!(request.from, "2026-11-28T09:44:56Z");
}

#[test]
fn 帯の字は_すべて読んだか読み足したかを分け_すべて読み直すは持つ行を使わずに全部を読む() {
    let mut harness = harness(logs_app(true));
    let full = harness.state().status().points;
    assert!(
        band_starts(
            &harness,
            &format!("2026-11-28 12:34 UTC にすべて読めた ・ 3 行 ・ {full} 点")
        ),
        "{:?}",
        harness.state().status()
    );
    let request = harness.state_mut().poll(NOW + REFRESH_MS).unwrap();
    harness.run();
    assert!(shown(&harness, "読み足しています"));
    harness.state_mut().loaded(&log_frame(
        &request,
        &[("2026-11-28T12:40:00Z", "d", 4.0)],
        true,
    ));
    harness.run();
    let status = harness.state().status();
    // 3 時間の内の c は、読んだ物（d だけ）で置き換わる。
    assert_eq!((status.read, status.rows), ("extend", 3));
    let points = status.points;
    assert!(band_starts(
        &harness,
        &format!("2026-11-28 12:44 UTC に読み足した（直近 3 時間） ・ 3 行 ・ {points} 点")
    ));
    press(&mut harness, RELOAD);
    let at = NOW + REFRESH_MS + 5000;
    assert_eq!(harness.state_mut().poll(at), Some(whole(at)));
    harness.run();
    assert!(shown(&harness, "すべて読んでいます"));
    // data-full-at は、全部の読みを出せた時に進む（読んでいる間は前の全部の読みのまま）。
    assert_eq!(harness.state().status().full_at, "2026-11-28T12:34:56Z");
    harness
        .state_mut()
        .loaded(&log_frame(&whole(at), LOGS, true));
    harness.run();
    let status = harness.state().status();
    assert_eq!(
        (status.read, status.full_at.as_str()),
        ("full", "2026-11-28T12:45:01Z")
    );
    assert!(band_starts(
        &harness,
        &format!("2026-11-28 12:45 UTC にすべて読めた ・ 3 行 ・ {full} 点")
    ));
}

#[test]
fn 手がかりの無い表と途中までの答えと時刻の無い行の在る答えは_今どおり期間の全部を読む() {
    let mut app = logs_app(false);
    assert_eq!(app.poll(NOW + REFRESH_MS), Some(whole(NOW + REFRESH_MS)));
    // 途中まで。
    let mut app = fresh();
    let request = app.poll(NOW).unwrap();
    let mut frame = log_frame(&request, LOGS, true);
    frame.truncated = true;
    app.loaded(&frame);
    assert_eq!(app.poll(NOW + REFRESH_MS), Some(whole(NOW + REFRESH_MS)));
    // 時刻の無い行。
    let mut app = fresh();
    let request = app.poll(NOW).unwrap();
    let mut json = log_frame(&request, LOGS, true).to_json();
    json["values"][0][0] = Value::Null;
    app.loaded(&Frame::parse(&json.to_string()).unwrap());
    assert_eq!(app.poll(NOW + REFRESH_MS), Some(whole(NOW + REFRESH_MS)));
}

#[test]
fn 最後に全部を読み始めてから_6_時間たつと_自動の読み直しでも全部を読む() {
    let mut app = logs_app(true);
    let steps = FULL_EVERY_MS / REFRESH_MS;
    for k in 1..steps {
        let at = NOW + k * REFRESH_MS;
        let request = app.poll(at).expect("読み足し");
        assert_ne!(request, whole(at), "{k} 度目は読み足し");
        app.loaded(&log_frame(&request, &[], true));
    }
    let at = NOW + steps * REFRESH_MS;
    assert_eq!(app.poll(at), Some(whole(at)));
}

#[test]
fn 継げない答えなら_持つ行を出したまま_次の自動の読み直しで全部を読む() {
    for edit in [
        // 列の記述が違う。
        |json: &mut Value| json["fields"][2]["unit"] = json!("USD"),
        // 手がかり appendOnly が外れた。
        |json: &mut Value| json["hints"] = json!({}),
    ] {
        let mut app = logs_app(true);
        let request = app.poll(NOW + REFRESH_MS).unwrap();
        let mut json = log_frame(&request, &[("2026-11-28T12:40:00Z", "d", 4.0)], true).to_json();
        edit(&mut json);
        app.loaded(&Frame::parse(&json.to_string()).unwrap());
        let status = app.status();
        assert_eq!((status.read, status.rows), ("full", 3));
        assert_eq!(status.as_of, "2026-11-28T12:34:56Z");
        assert!(!app.loading());
        let at = NOW + 2 * REFRESH_MS;
        assert_eq!(app.poll(at), Some(whole(at)));
        // 全部を読めたら、また読み足す。
        app.loaded(&log_frame(&whole(at), LOGS, true));
        assert_ne!(app.poll(at + REFRESH_MS), Some(whole(at + REFRESH_MS)));
    }
}

#[test]
fn 読めなかった後も_持つ答えがあれば次も読み足す() {
    let mut app = logs_app(true);
    assert!(app.poll(NOW + REFRESH_MS).is_some());
    app.failed(Failure::Busy);
    let request = app.poll(NOW + 2 * REFRESH_MS).expect("読み足し");
    // 窓は、持つ答えの終わり（12:34:56）から数える。
    assert_eq!(request.from, "2026-11-28T09:34:56Z");
    assert_eq!(request.to, "2026-11-28T12:54:56Z");
}

#[test]
fn 期間が_3_時間より短ければ_読み足しの窓は期間の初めから() {
    let mut app = starting("#hours=1");
    let request = app.poll(NOW).expect("初めの読み");
    assert_eq!(request, back(NOW, Period::Hour.seconds()));
    app.loaded(&log_frame(
        &request,
        &[("2026-11-28T12:00:00Z", "a", 1.0)],
        true,
    ));
    let at = NOW + REFRESH_MS;
    let request = app.poll(at).expect("読み足し");
    assert_eq!(request, back(at, Period::Hour.seconds()));
    // 窓が期間の全部なので、持つ行（a）も読んだ物で置き換わる。
    app.loaded(&log_frame(
        &request,
        &[
            ("2026-11-28T12:00:00Z", "a", 1.0),
            ("2026-11-28T12:40:00Z", "b", 2.0),
        ],
        true,
    ));
    let status = app.status();
    assert_eq!((status.read, status.rows), ("extend", 2));
}

#[test]
fn 全部の読みが読めなければ_次の自動の読み直しも全部を読む() {
    let mut app = logs_app(true);
    let steps = FULL_EVERY_MS / REFRESH_MS;
    for k in 1..steps {
        let request = app.poll(NOW + k * REFRESH_MS).expect("読み足し");
        app.loaded(&log_frame(&request, &[], true));
    }
    // 6 時間目の全部の読みが読めない: 次も全部（読み足しに戻らない）。
    let at = NOW + steps * REFRESH_MS;
    assert_eq!(app.poll(at), Some(whole(at)));
    app.failed(Failure::Busy);
    let at = at + REFRESH_MS;
    assert_eq!(app.poll(at), Some(whole(at)));
    app.loaded(&log_frame(&whole(at), LOGS, true));
    // 読めたら、また読み足す。
    assert_ne!(app.poll(at + REFRESH_MS), Some(whole(at + REFRESH_MS)));
}

#[test]
fn 期間を選び替えると全部を読み_その読みが届かなくても前の期間の答えには読み足さない() {
    let mut harness = harness(logs_app(true));
    press(&mut harness, "7 日");
    let at = NOW + 1000;
    let week = back(at, Period::Week.seconds());
    assert_eq!(harness.state_mut().poll(at), Some(week));
    harness.state_mut().failed(Failure::Busy);
    let at = at + REFRESH_MS;
    assert_eq!(
        harness.state_mut().poll(at),
        Some(back(at, Period::Week.seconds()))
    );
}

/// 手がかり `appendOnly` を書いた結びの表（課題と使用量。使用量の表は期間の絞り `within` を書く）。
fn appending(mut json: Value) -> Value {
    json["hints"]["appendOnly"] = json!(true);
    if json["hints"].get("joined").is_some() {
        json["hints"]["joined"][0]["tables"][1]["within"] = json!("time");
    }
    json
}

/// 結んだ点で、結ぶ表を 2 つ読み終えた画面（`usage` が `appendOnly` か）。
fn joined_appending(usage_append: bool) -> Harness<'static, App> {
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(three()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(appending(issues())));
    let mut harness = harness(app);
    press(&mut harness, JOIN_LABEL);
    let request = harness.state_mut().poll(NOW + 1000).unwrap();
    assert_eq!(request.source.as_deref(), Some(TRACKER));
    harness.state_mut().loaded(&stub_frame(appending(issues())));
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    let usage = if usage_append {
        appending(usage_table())
    } else {
        usage_table()
    };
    harness.state_mut().loaded(&stub_frame(usage));
    harness.run();
    harness
}

#[test]
fn 結んだ点は_結ぶ表がみな足すだけなら表ごとに読み足し_期間の絞りでも新しい行が結びに入る() {
    let mut harness = joined_appending(true);
    let status = harness.state().status();
    assert_eq!((status.read, status.joined.as_str()), ("full", JOIN));
    let before = status.unmatched.clone();
    let at = NOW + 1000 + REFRESH_MS;
    let first = harness.state_mut().poll(at).expect("課題の読み足し");
    assert_eq!(
        (first.source.as_deref(), first.from.as_str()),
        (Some(TRACKER), "2026-11-28T09:34:56Z")
    );
    let mut issues = appending(issues());
    issues["from"] = json!(first.from);
    issues["to"] = json!(first.to);
    issues["values"] = json!([[], [], [], []]);
    harness.state_mut().loaded(&stub_frame(issues));
    let second = harness.state_mut().poll(at).expect("使用量の読み足し");
    assert_eq!(
        (second.table.as_deref(), second.from.as_str()),
        (Some("usage"), "2026-11-28T09:34:56Z")
    );
    // 課題の無い鍵 C-7 の行を足す（期間の絞りで外れれば、相手の無い鍵の数は替わらない）。
    let mut usage = appending(usage_table());
    usage["from"] = json!(second.from);
    usage["to"] = json!(second.to);
    usage["values"] = json!([["2026-11-28T12:40:00Z"], ["C-7"], ["opus"], [1.0]]);
    harness.state_mut().loaded(&stub_frame(usage));
    harness.run();
    let status = harness.state().status();
    assert_eq!(status.read, "extend");
    assert_eq!(status.rows, 10);
    assert_ne!(status.unmatched, before);
}

#[test]
fn 結んだ点で全部の読みが結べなかった次は_また全部を読む() {
    let mut harness = joined_appending(true);
    let app = harness.state_mut();
    // 結びの回は NOW + 1000 に読み始めた。6 時間たった自動の読み直しは全部を読む。
    let at = NOW + 1000 + FULL_EVERY_MS;
    assert_eq!(app.poll(at).map(|r| r.from), Some(whole(at).from));
    // 課題の表が、もう結びを述べていない: 結べず、前に結んだ点を出したまま。
    let mut gone = appending(issues());
    gone["hints"].as_object_mut().unwrap().remove("joined");
    app.loaded(&stub_frame(gone));
    if app.poll(at).is_some() {
        app.loaded(&stub_frame(appending(usage_table())));
    }
    assert_eq!(app.status().full_at, "2026-11-28T12:34:57Z");
    // 全部の読みを出せなかったので、次も全部を読む（読み足しに戻らない）。
    let at = at + REFRESH_MS;
    assert_eq!(app.poll(at).map(|r| r.from), Some(whole(at).from));
}

#[test]
fn 結んだ点で_1_つの表に手がかりが無ければ_結ぶ表みな期間の全部を読む() {
    let mut harness = joined_appending(false);
    let at = NOW + 1000 + REFRESH_MS;
    let request = harness.state_mut().poll(at).unwrap();
    assert_eq!(request.from, whole(at).from);
}

// ---- 読む量（HEPTASCOPE-20）: 止める・止めない と、続きの印 next で続きを読んで継ぐ ----

/// 続きを読んでいる間の帯の button。
const STOP_HERE: &str = "ここで止める";

/// 記録の表の 1 ページ（`request` の窓・行 `rows`）。`next` が在れば、heptascope の server がページの上限で止めた形（`truncated`・
/// `truncatedBy: "pages"`・`next`）。
fn log_page(request: &Request, rows: &[(&str, &str, f64)], next: Option<&str>) -> Frame {
    let mut frame = log_frame(request, rows, false);
    if let Some(next) = next {
        frame.truncated = true;
        frame.truncated_by = Some("pages".to_owned());
        frame.next = Some(next.to_owned());
    }
    frame
}

/// 「止めない」で初めの問いを出し、heptascope の server が止めた初めのページ（行は `LOGS` の初めの 1 つ・印 `next`）を渡した画面と、
/// 初めの問い。
fn following(next: &str) -> (App, Request) {
    let mut app = fresh().with_read_limit(ReadLimit::All);
    let first = app.poll(NOW).expect("初めの読み");
    app.loaded_cut(&log_page(&first, &LOGS[..1], Some(next)), Cut::Pages);
    (app, first)
}

/// 続きの問い（初めの問い `first` に印 `next` を付けた物）。
fn continued(first: &Request, next: &str) -> Request {
    Request {
        next: Some(next.to_owned()),
        ..first.clone()
    }
}

#[test]
fn 入口の_url_の選んだ点が続きの行に在れば_続きを読み終えた答えで選ぶ() {
    // 全部を 1 度に読んだ画面で点を 1 つずつ選び、その URL を作る。初めのページ（a・b）だけの答えでは見つからない点（続きの
    // ページの行 c の点）の URL を使う。
    let mut full = starting("#view=space");
    let request = full.poll(NOW).expect("初めの読み");
    full.loaded(&log_frame(&request, LOGS, false));
    let mut harness = harness(full);
    let mut picks = Vec::new();
    for i in 0..harness.state().status().points {
        let Some(at) = harness.state().spot(i) else {
            continue;
        };
        click_at(&mut harness, at);
        let selected = harness.state().status().selected;
        if !selected.is_empty() {
            picks.push((selected, url(&harness)));
        }
    }
    let in_first_page = |written: &str| {
        let mut app = starting(written);
        let request = app.poll(NOW).expect("初めの読み");
        app.loaded(&log_frame(&request, &LOGS[..2], false));
        !crate::harness(app).state().status().selected.is_empty()
    };
    let (pick, written) = picks
        .into_iter()
        .find(|(_, written)| !in_first_page(written))
        .expect("続きのページの行の点を選べる");
    assert!(written.contains("pick="), "{written}");

    // その URL を「止めない」で開く: 初めのページ（a・b）には c が無いが、続きを読む間は選びを捨てない。
    let mut app = starting(&written).with_read_limit(ReadLimit::All);
    let first = app.poll(NOW).expect("初めの読み");
    app.loaded_cut(&log_page(&first, &LOGS[..2], Some("p2")), Cut::Pages);
    let mut harness = crate::harness(app);
    assert_eq!(harness.state().status().follow, "reading");
    assert_eq!(harness.state().status().selected, "");
    // 続きを読む間は、まだ開いて初めの答えとしない（URL の字も書かない）。
    assert_eq!(harness.state().url(), None);
    assert_eq!(
        harness.state_mut().poll(NOW + 1000),
        Some(continued(&first, "p2"))
    );
    harness
        .state_mut()
        .loaded(&log_page(&first, &LOGS[2..], None));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.follow, status.rows), ("done", LOGS.len()));
    assert_eq!(status.selected, pick);
    assert_eq!(url(&harness), written);
}

#[test]
fn 続きの読みが読み直しの間より長くても_読み終えた時から間を数える() {
    let (mut app, first) = following("a");
    // 続きの問いは、初めの問いから読み直しの間を越えて出す（続きの読みが長い）。
    let late = NOW + 2 * REFRESH_MS;
    assert_eq!(app.poll(late), Some(continued(&first, "a")));
    app.loaded(&log_page(&first, &LOGS[1..2], None));
    assert_eq!(app.status().follow, "done");
    // 読み終えた途端には、次の全部の読みを始めない。
    assert_eq!(app.poll(late + 1), None);
    assert_eq!(app.poll(late + REFRESH_MS - 1), None);
    // 読み終えた時から間がたてば、初めから読む。
    let request = app.poll(late + REFRESH_MS).expect("間がたてば読み直す");
    assert_eq!(request.next, None);
}

#[test]
fn 止めないで_header_と続きの印が在れば_初めの問いのまま印を付けて続きを聞き_列ごとに継ぐ() {
    let token = "p 2+&#日本";
    let (mut app, first) = following(token);
    // 読めた行は出したまま、続きを読む。
    let status = app.status();
    assert_eq!(
        (status.state, status.rows, status.follow, status.follows),
        ("ready", 1, "reading", 1)
    );
    assert_eq!((status.truncated, status.cut_by), ("pages", "heptascope"));
    // 続きの問いは、時がたっても、初めの問いの窓・データソース・表のまま（今の時刻で窓を作り直さない）。
    let request = app.poll(NOW + 5 * 60_000).expect("続きを聞く");
    assert_eq!(request, continued(&first, token));
    assert_eq!(
        request.path(),
        "/api/frame?from=2026-10-28T12:34:56Z&to=2026-11-28T12:34:56Z&source=castlist&next=p%202%2B%26%23%E6%97%A5%E6%9C%AC"
    );
    let mut harness = harness(app);
    assert!(shown(
        &harness,
        "続きを読んでいます: 1 回目・1 行（読めた行は出しています）"
    ));
    assert!(shown(&harness, STOP_HERE));
    assert!(!harness.state().status().stop_at.is_empty());
    // 読んでいる間は、上限で止めた字を出さない。
    assert!(
        harness
            .query_by_label_contains("上限で止めました")
            .is_none()
    );
    // 2 ページ目も止めた: また続きを聞く。
    harness
        .state_mut()
        .loaded_cut(&log_page(&first, &LOGS[1..2], Some("p3")), Cut::Pages);
    harness.run();
    assert_eq!(harness.state().status().rows, 2);
    assert!(shown(
        &harness,
        "続きを読んでいます: 2 回目・2 行（読めた行は出しています）"
    ));
    let request = harness.state_mut().poll(NOW + 6 * 60_000).unwrap();
    assert_eq!(request, continued(&first, "p3"));
    // 終わりのページ（印も header も無い）: 全部を読んだ。
    harness
        .state_mut()
        .loaded(&log_page(&first, &LOGS[2..], None));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.rows, status.follow, status.follows), (3, "done", 2));
    assert_eq!((status.truncated, status.cut_by), ("false", ""));
    assert_eq!(status.stop_at, "");
    assert!(harness.query_by_label_contains("途中まで").is_none());
    assert!(
        harness
            .query_by_label_contains("続きを読んでいます")
            .is_none()
    );
    // 行は、1 度に読んだ物と同じ順（列ごとに足した）。
    let mut whole_app = fresh();
    let request = whole_app.poll(NOW).unwrap();
    whole_app.loaded(&log_frame(&request, LOGS, false));
    assert_eq!(harness.state().status().points, whole_app.status().points);
    // 次の自動の読み直しは、続きを読み終えた時（最後の続きの問いを出した枚）から数える。初めから読み、続きの印は付けない。
    let settled = NOW + 6 * 60_000;
    assert_eq!(harness.state_mut().poll(settled + REFRESH_MS - 1), None);
    assert_eq!(
        harness.state_mut().poll(settled + REFRESH_MS),
        Some(whole(settled + REFRESH_MS))
    );
}

#[test]
fn 止めないでも_header_か続きの印の無い答えは続けない() {
    // header は在るが、続きの印が無い。
    let mut app = fresh().with_read_limit(ReadLimit::All);
    let first = app.poll(NOW).unwrap();
    let mut page = log_page(&first, LOGS, Some("x"));
    page.next = None;
    app.loaded_cut(&page, Cut::Size);
    assert_eq!(app.poll(NOW + 1000), None);
    let status = app.status();
    assert_eq!(
        (status.follow, status.follows, status.cut_by),
        ("", 0, "heptascope")
    );
    // 「止めない」の時は、設定の案内を添えない。
    let harness = harness(app);
    assert!(shown(
        &harness,
        "途中まで: 読む大きさの上限で止めました。期間を短くすると、全部を読めます。"
    ));
    // 印は在るが、header が無い（データソースが切った・古い server）。
    let mut app = fresh().with_read_limit(ReadLimit::All);
    let first = app.poll(NOW).unwrap();
    app.loaded(&log_page(&first, LOGS, Some("x")));
    assert_eq!(app.poll(NOW + 1000), None);
    assert_eq!(app.status().cut_by, "source");
    // 「止める」なら、header と印が在っても続けない。
    let mut app = fresh();
    assert_eq!(app.read_limit(), ReadLimit::Stop);
    let first = app.poll(NOW).unwrap();
    app.loaded_cut(&log_page(&first, LOGS, Some("x")), Cut::Pages);
    assert_eq!(app.poll(NOW + 1000), None);
    assert_eq!(app.status().follows, 0);
}

#[test]
fn 読みを捨てた後に届いた古い番号の答えは_続きの答えも捨てる() {
    let (app, first) = following("a");
    let mut harness = harness(app);
    let request = harness.state_mut().poll(NOW + 1000).unwrap();
    assert_eq!(request, continued(&first, "a"));
    let old = harness.state().serial();
    // 続きを読んでいる間に期間を替えた: 番号が進む。
    harness.get_by_label("7 日").click();
    harness.run();
    assert!(harness.state().serial() > old);
    assert_eq!(harness.state().status().follow, "");
    // 前の番号の続きの答えが届く: 足さない（出していた行のまま）。
    let page = log_page(&first, &LOGS[1..], None);
    harness.state_mut().answered(old, Ok((page.clone(), None)));
    harness.run();
    assert_eq!(harness.state().status().rows, 1);
    // 新しい期間で初めから読む（続きの印を付けない）。
    let request = harness.state_mut().poll(NOW + 2000).unwrap();
    assert_eq!(request.next, None);
    assert_eq!(request.from, "2026-11-21T12:34:58Z");
    let now = harness.state().serial();
    assert!(now > old);
    // 出している問いのほかの番号の答え（遅れて、もう 1 度届いた物）は、何もしない（読んでいる間のまま）。
    harness.state_mut().answered(old, Ok((page.clone(), None)));
    assert!(harness.state().loading());
    let week = log_frame(&request, LOGS, false);
    harness.state_mut().answered(now, Ok((week.clone(), None)));
    harness.run();
    let status = harness.state().status();
    assert_eq!((status.rows, status.follow), (3, ""));
    assert!(!harness.state().loading());
}

#[test]
fn データソースが前に使った続きの印をまた返したら_その答えの行を足さずに止める() {
    // A → B → A の巡り。
    let (mut app, first) = following("A");
    assert_eq!(app.poll(NOW + 1000), Some(continued(&first, "A")));
    app.loaded_cut(&log_page(&first, &LOGS[1..2], Some("B")), Cut::Pages);
    assert_eq!(app.poll(NOW + 2000), Some(continued(&first, "B")));
    app.loaded_cut(&log_page(&first, &LOGS[2..], Some("A")), Cut::Pages);
    // 3 つ目の答えの行は足さず、もう聞かない。
    assert_eq!(app.poll(NOW + 3000), None);
    let status = app.status();
    assert_eq!((status.rows, status.follow, status.follows), (2, "loop", 2));
    assert_eq!((status.truncated, status.cut_by), ("pages", "heptascope"));
    let harness = harness(app);
    assert!(shown(
        &harness,
        "途中まで: データソースが前と同じ続きの印を返したので止めました。"
    ));
    // すぐに同じ印を返す（A → A）も同じ。
    let (mut app, first) = following("A");
    assert!(app.poll(NOW + 1000).is_some());
    app.loaded_cut(&log_page(&first, &LOGS[1..2], Some("A")), Cut::Pages);
    assert_eq!(app.poll(NOW + 2000), None);
    assert_eq!((app.status().rows, app.status().follow), (1, "loop"));
}

#[test]
fn 続きの答えがデータソースの切ったページなら_前の印と同じでも巡りと見ずに継ぎ_そこで止める() {
    let (mut app, first) = following("A");
    assert_eq!(app.poll(NOW + 1000), Some(continued(&first, "A")));
    // header の無い答え（データソースが自分で切った）。印は前に使った A と同じだが、そこから続けないので巡りではない。
    let mut page = log_page(&first, &LOGS[1..2], Some("A"));
    page.truncated_by = Some("size".to_owned());
    app.loaded(&page);
    assert_eq!(app.poll(NOW + 2000), None);
    let status = app.status();
    assert_eq!((status.rows, status.follow, status.follows), (2, "done", 1));
    assert_eq!((status.truncated, status.cut_by), ("size", "source"));
    let harness = harness(app);
    assert!(!shown(
        &harness,
        "途中まで: データソースが前と同じ続きの印を返したので止めました。"
    ));
}

#[test]
fn 続きの問いが読めなければ_読めた行を出したまま途中までにし_もう_1_度で初めから読み直す() {
    for why in [
        Failure::SourceUnreadable,
        Failure::Source,
        Failure::Busy,
        Failure::Unreadable,
    ] {
        let (mut app, _) = following("a");
        assert!(app.poll(NOW + 1000).is_some());
        app.failed(why);
        let status = app.status();
        assert_eq!(
            (status.state, status.rows, status.follow, status.truncated),
            ("ready", 1, "failed", "pages"),
            "{why:?}"
        );
        let mut harness = harness(app);
        assert!(
            shown(&harness, "途中まで: 続きを読めませんでした（1 行）。"),
            "{why:?}"
        );
        // 届かない時の帯（前に読めた行）ではなく、途中まで。
        assert!(harness.query_by_label_contains("出しているのは").is_none());
        assert_eq!(harness.state_mut().poll(NOW + 2000), None);
        assert!(!harness.state().status().retry_at.is_empty());
        harness.get_by_label("もう 1 度").click();
        harness.run();
        let request = harness
            .state_mut()
            .poll(NOW + 3000)
            .expect("初めから読み直す");
        assert_eq!(request.next, None, "{why:?}");
        assert_eq!(request.from, "2026-10-28T12:34:59Z");
    }
    // 窓や列の記述の違う続きの答えも、読めなかった続き（足さない）。
    let (mut app, first) = following("a");
    assert!(app.poll(NOW + 1000).is_some());
    let mut other = first.clone();
    other.to = "2026-11-28T12:35:56Z".to_owned();
    app.loaded_cut(&log_page(&other, &LOGS[1..], Some("b")), Cut::Pages);
    assert_eq!(app.poll(NOW + 2000), None);
    assert_eq!((app.status().rows, app.status().follow), (1, "failed"));
}

#[test]
fn ここで止めると_継いだ所までを出し_出していた続きの答えは捨て_次の自動の読み直しは初めから() {
    let (app, first) = following("a");
    let mut harness = harness(app);
    assert_eq!(
        harness.state_mut().poll(NOW + 1000),
        Some(continued(&first, "a"))
    );
    let old = harness.state().serial();
    harness.get_by_label(STOP_HERE).click();
    harness.run();
    assert!(harness.state().serial() > old);
    let status = harness.state().status();
    assert_eq!(
        (status.rows, status.follow, status.follows),
        (1, "stopped", 1)
    );
    assert_eq!((status.truncated, status.cut_by), ("pages", "heptascope"));
    assert_eq!(status.stop_at, "");
    assert!(shown(&harness, "途中まで: 読むのを止めました（1 行）。"));
    assert!(!shown(&harness, STOP_HERE));
    // 止める前に出した続きの問いの答え: 足さない。
    harness
        .state_mut()
        .loaded_cut(&log_page(&first, &LOGS[1..2], Some("b")), Cut::Pages);
    harness.run();
    assert_eq!(harness.state().status().rows, 1);
    assert!(!harness.state().loading());
    assert_eq!(harness.state_mut().poll(NOW + 2000), None);
    // 次の自動の読み直しは、止めた時（最後に渡された時刻 NOW + 1000）から間を数え、初めから読む（止めた読みの続きはしない）。
    let stopped = NOW + 1000;
    assert_eq!(harness.state_mut().poll(stopped + REFRESH_MS - 1), None);
    assert_eq!(
        harness.state_mut().poll(stopped + REFRESH_MS),
        Some(whole(stopped + REFRESH_MS))
    );

    // 続きの問いを出す前に止めた: その問いは出さない。
    let (app, _) = following("a");
    let mut harness = crate::harness(app);
    harness.get_by_label(STOP_HERE).click();
    harness.run();
    assert_eq!(harness.state_mut().poll(NOW + 1000), None);
    assert_eq!(harness.state().status().follow, "stopped");
}

#[test]
fn 足すだけの表は_続きを読み終えた後だけ読み足し_止めた答えは次を全部の読みにする() {
    let page = |request: &Request, rows: &[(&str, &str, f64)], next: Option<&str>| {
        let mut frame = log_page(request, rows, next);
        frame.hints.append_only = true;
        frame
    };
    // 読み終えた: 次の自動の読み直しは、直近だけを読み足す。
    let mut app = fresh().with_read_limit(ReadLimit::All);
    let first = app.poll(NOW).unwrap();
    app.loaded_cut(&page(&first, &LOGS[..1], Some("a")), Cut::Pages);
    assert!(app.poll(NOW + 1000).is_some());
    app.loaded(&page(&first, &LOGS[1..], None));
    assert_eq!(app.status().follow, "done");
    // 間は、続きを読み終えた時（最後に渡された時刻 NOW + 1000）から数える。
    assert_eq!(app.poll(NOW + 1000 + REFRESH_MS - 1), None);
    let request = app.poll(NOW + 1000 + REFRESH_MS).unwrap();
    assert_eq!(request.from, "2026-11-28T09:34:56Z");
    assert_eq!(request.next, None);
    // 止めた: 次は期間の全部を読む。
    let mut app = fresh().with_read_limit(ReadLimit::All);
    let first = app.poll(NOW).unwrap();
    app.loaded_cut(&page(&first, &LOGS[..1], Some("a")), Cut::Pages);
    app.stop_following();
    assert_eq!(app.poll(NOW + REFRESH_MS), Some(whole(NOW + REFRESH_MS)));
}

#[test]
fn 結んだ点は_表ごとに続きを読み終えてから結ぶ() {
    let mut app = App::starting("#source=tracker").with_read_limit(ReadLimit::All);
    app.listing_loaded(served(three()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(issues()));
    let mut harness = harness(app);
    press(&mut harness, JOIN_LABEL);
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    harness.state_mut().loaded(&stub_frame(issues()));
    let usage = harness.state_mut().poll(NOW + 1000).expect("使用量の表");
    let mut page1 = stub_frame(usage_rows(2));
    page1.truncated = true;
    page1.truncated_by = Some("pages".to_owned());
    page1.next = Some("u 2".to_owned());
    harness.state_mut().loaded_cut(&page1, Cut::Pages);
    harness.run();
    // まだ結ばない（読んでいる字と、続きを読んでいる帯）。
    let status = harness.state().status();
    assert_eq!((status.state, status.follow), ("loading", "reading"));
    assert!(shown(
        &harness,
        "続きを読んでいます: 1 回目・5 行（読めた行は出しています）"
    ));
    let request = harness.state_mut().poll(NOW + 2000).unwrap();
    assert_eq!(request, continued(&usage, "u 2"));
    assert_eq!(request.table.as_deref(), Some("usage"));
    harness.state_mut().loaded(&stub_frame(usage_rows(0)));
    harness.run();
    let status = harness.state().status();
    assert_eq!(
        (status.state, status.kind, status.follow, status.follows),
        ("ready", "joined", "done", 1)
    );
    // 素の行は、課題の表と、使用量の表の 2 ページの和。
    let issues_rows = stub_frame(issues()).rows();
    assert_eq!(status.rows, issues_rows + 5 + 3);
    assert_eq!(status.truncated, "false");
}

#[test]
fn データソースが切った表と上限で止めた表を結んだ点は_止めないへ替えると初めから読み直す() {
    let mut app = App::starting("#source=tracker");
    app.listing_loaded(served(three()));
    assert!(app.poll(NOW).is_some());
    app.loaded(&stub_frame(issues()));
    let mut harness = harness(app);
    press(&mut harness, JOIN_LABEL);
    // 1 つ目の表（課題）は、データソースが自分で切った（header が無い）。
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    let mut issues_cut = stub_frame(issues());
    issues_cut.truncated = true;
    issues_cut.truncated_by = Some("size".to_owned());
    harness.state_mut().loaded(&issues_cut);
    // 2 つ目の表（使用量）は、heptascope が上限で止めた（header と続きの印が在る）。「止める」なので続けない。
    assert!(harness.state_mut().poll(NOW + 1000).is_some());
    let mut usage_cut = stub_frame(usage_rows(2));
    usage_cut.truncated = true;
    usage_cut.truncated_by = Some("pages".to_owned());
    usage_cut.next = Some("u 2".to_owned());
    harness.state_mut().loaded_cut(&usage_cut, Cut::Pages);
    harness.run();
    let status = harness.state().status();
    assert_eq!(
        (status.state, status.kind, status.follow),
        ("ready", "joined", "")
    );
    // 途中までの訳は、続きを読める表（heptascope が止めた表）の物。
    assert_eq!((status.truncated, status.cut_by), ("pages", "heptascope"));
    assert_eq!(harness.state_mut().poll(NOW + 2000), None);
    // 「止めない」へ替えると、すぐ初めから（結びの初めの表から、続きの印を付けずに）読み直す。
    harness.state_mut().choose_read_limit(ReadLimit::All);
    let request = harness.state_mut().poll(NOW + 3000).expect("読み直す");
    assert_eq!(request.next, None);
    assert_eq!(request.source.as_deref(), Some("tracker"));
}

#[test]
fn 設定の画面の読む量を選ぶとすぐ効いて覚える印が立ち_途中までの答えなら初めから読み直す() {
    let mut harness = loaded_with_cut(cut_with_next("pages", "n1"), Cut::Pages);
    assert_eq!(harness.state().status().read_limit, "stop");
    harness.get_by_label(GEAR).click();
    harness.run();
    let topics = harness.state().status().topics_at;
    assert_eq!(topics.split(';').count(), 3, "{topics}");
    assert_eq!(harness.state().status().read_limit_at, "");
    harness.get_by_label("読む量").click();
    harness.run();
    assert!(shown(&harness, "止める（上限で止める）"));
    assert!(shown(&harness, "止めない（全部読む）"));
    assert!(shown(
        &harness,
        "読む量は、このブラウザだけに覚える（URL には書かない。ほかのブラウザ・ほかの人は、初めの値の「止める」で開く）。"
    ));
    let at = harness.state().status().read_limit_at;
    assert_eq!(at.split(';').count(), ReadLimit::ALL.len(), "{at}");
    harness.get_by_label("止めない（全部読む）").click();
    harness.run();
    assert_eq!(harness.state().read_limit(), ReadLimit::All);
    assert_eq!(harness.state().status().read_limit, "all");
    assert_eq!(harness.state_mut().take_read_limit(), Some(ReadLimit::All));
    assert_eq!(harness.state_mut().take_read_limit(), None);
    // 選び直しても、覚え直さない。
    harness.get_by_label("止めない（全部読む）").click();
    harness.run();
    assert_eq!(harness.state_mut().take_read_limit(), None);
    // heptascope の上限で止めた答えを出していたので、すぐ初めから読み直す（URL は替えない）。
    let request = harness.state_mut().poll(NOW + 1000).expect("読み直す");
    assert_eq!(request.next, None);
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().status().read_limit_at, "");
    assert_eq!(harness.state().status().topics_at, "");
    // 全部を出している時に替えても、読み直さない（次の読みから効く）。
    let mut app = fresh();
    assert!(app.poll(NOW).is_some());
    app.loaded(&answer(sample()));
    app.choose_read_limit(ReadLimit::All);
    assert_eq!(app.poll(NOW + 1000), None);
    // 覚えた値で開く（with_read_limit）時は、覚え直す印を立てない。
    let mut app = fresh().with_read_limit(ReadLimit::All);
    assert_eq!(app.read_limit(), ReadLimit::All);
    assert_eq!(app.take_read_limit(), None);
}

#[test]
fn 続きを読んでいる間に読む量を止めるに替えると_今の読みを捨てて初めから読む() {
    let (mut app, _) = following("a");
    assert!(app.poll(NOW + 1000).is_some());
    let old = app.serial();
    app.choose_read_limit(ReadLimit::Stop);
    assert!(app.serial() > old);
    assert_eq!(app.status().follow, "");
    // 出していた続きの問いの答えは捨て、届いた後に初めから読む。
    assert_eq!(app.poll(NOW + 2000), None);
    app.loaded(&log_frame(&whole(NOW), &LOGS[1..], false));
    assert_eq!(app.status().rows, 1);
    let request = app.poll(NOW + 3000).expect("初めから読む");
    assert_eq!(request.next, None);
    assert_eq!(request.from, "2026-10-28T12:34:59Z");
}
