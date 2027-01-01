//! 英語の画面の試験。上の帯の言語の選び箱・数え上げの複数形・名の無い印・英語の字のはみ出し。
//!
//! はみ出しは、部品の枠（egui_kittest の `rect()`。部品が取った場所）で見る。試験の font は egui の既定の物で、英字は
//! 本番と同じ font なので、英語の字の幅は本番と同じに量れる（日本語の字は試験の font に無いので、日本語の幅は量れない）。
//! 枠は、字が部品の外へ伸びる「はみ出し」は捉えるが、枠の中で「…」に詰められる切れと、Painter で描く字（空間の軸の端の名・
//! 目盛り）は捉えない。前の物は、決まった字（絞りの欄の薄字）の幅を量って欄の幅と比べ、後の物は、結果の写しで
//! 目で見る。
#![cfg(not(target_arch = "wasm32"))]

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use serde_json::{Value, json};

use heptascope_app::{App, Lang, Refresh, i18n};
use heptascope_core::frame::{Term, Text, ValueNote, ValueNotes};
use heptascope_core::{Answer, Frame, View, usage_frame};

/// 試験の道具: 行の無い見本の使用量の frame の写し（欄の id と刻み方を読む試験の列）。
fn usage() -> &'static View {
    static USAGE: std::sync::LazyLock<View> =
        std::sync::LazyLock::new(|| View::from_frame(&usage_frame(&Answer::default())));
    &USAGE
}

/// 2026-11-28T12:34:56.789Z（UNIX の時刻。ミリ秒）。
const NOW: i64 = 1_795_869_296_789;

/// 左の盤と右の盤の幅（`app.rs`・`space.rs` の `exact_size`）。
const SIDE: f32 = 236.0;
/// 上の帯の高さ。
const TOP: f32 = 40.0;

/// 行が 5 つ（点は 4 つ）の答え。2 つ目のセッションは、役割と課題の無いセッション（名の無い印「（無し）」）。
fn sample() -> Value {
    json!({
        "asOf": "2026-11-28T12:34:56.789Z", "from": "2026-10-28T12:34:56Z", "to": "2026-11-28T12:34:56Z",
        "truncated": false, "truncatedBy": null,
        "sessions": ["se.1", "other.1"],
        "models": ["claude-opus-5-5", "claude-haiku-5"],
        "roles": ["software-engineer", "（無し）"],
        "keys": ["t-1", "（無し）"],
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
            "cacheWriteTokens": [4000, 0, 100, 9000, 0], "cacheReadCostMicroUsd": [0, 0, 0, 0, 0], "cacheWriteCostMicroUsd": [0, 0, 0, 0, 0], "outputCostMicroUsd": [0, 0, 0, 0, 0], "inputCostMicroUsd": [0, 0, 0, 0, 0],
            "apiRequestCount": [3, 1, 2, 6, 2],
            "peakTotalInputTokens": [61_000, 62_000, 9000, 120_000, 80_000],
        },
    })
}

/// 行が 1 つ（点も 1 つ）の答え。
fn single() -> Value {
    let mut json = sample();
    for (_, column) in json["rows"].as_object_mut().unwrap() {
        let first = column[0].clone();
        *column = json!([first]);
    }
    json
}

/// 使用量の答えの JSON（`Answer` の形）を、server の翻訳（[`usage_frame`]）で使用量の frame にする（セッションの id はセッションの名）。
fn answer(json: Value) -> Frame {
    let mut answer: Answer = serde_json::from_value(json).unwrap();
    answer.session_ids = answer.sessions.clone();
    usage_frame(&answer)
}

/// `app` に答えを渡して、`width` × 800 の枠に載せる。
fn shown_with(app: App, json: Value, width: f32) -> Harness<'static, App> {
    shown_frame(app, &answer(json), width)
}

/// `app` に frame を渡して、`width` × 800 の枠に載せる。データソースを決めていなければ、frame のデータソースだけの一覧を先に渡す
/// （データソースは一覧が届いてから決めるので、データソースが 1 つなら開いてすぐ読む）。
fn shown_frame(mut app: App, frame: &Frame, width: f32) -> Harness<'static, App> {
    if app.source().is_empty() {
        app.sources_loaded(vec![frame.source.name.as_str()]);
    }
    assert!(app.poll(NOW).is_some());
    app.loaded(frame);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, 800.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    harness.run();
    harness
}

fn english(hash: &str, json: Value, width: f32) -> Harness<'static, App> {
    shown_with(App::starting(hash).with_lang(Lang::En), json, width)
}

/// その字の部品が在るか（名か値）。
fn has(harness: &Harness<'_, App>, text: &str) -> bool {
    harness.query_by_label(text).is_some()
        || harness.query_all_by_label_contains(text).next().is_some()
}

/// 部品の木の、どれかの名か値に `text` を含むか。
fn anywhere(harness: &Harness<'_, App>, text: &str) -> bool {
    harness
        .query_all_by(|node| {
            node.label().is_some_and(|l| l.contains(text))
                || node.value().is_some_and(|v| v.contains(text))
        })
        .next()
        .is_some()
}

/// 上の帯の言語の選び箱を開いて、`name` の言語を選ぶ（`label` は選び箱の読み上げの名。今の言語の字）。
fn choose_lang(harness: &mut Harness<'_, App>, label: &str, name: &str) {
    harness.get_by_role_and_label(Role::ComboBox, label).click();
    harness.run();
    harness.get_by_label(name).click();
    harness.run();
}

#[test]
fn 上の帯の選び箱で_英語と日本語を行き来し_割り当てと選びは保つ() {
    let mut harness = shown_with(App::starting("#color=role"), sample(), 1280.0);
    assert_eq!(harness.state().lang(), Lang::Ja);
    assert!(has(&harness, "すべて読み直す"));
    assert_eq!(harness.state().status().lang, "ja");

    choose_lang(&mut harness, "言語", "English");
    assert_eq!(harness.state().lang(), Lang::En);
    assert_eq!(harness.state().status().lang, "en");
    for text in [
        "Reload all",
        "Scatter (2D)",
        "Space (3D)",
        "Fields",
        "Same scale",
        "▲ Show table",
    ] {
        assert!(has(&harness, text), "「{text}」が在る");
    }
    assert!(!has(&harness, "すべて読み直す"));
    assert!(
        harness
            .query_by_role_and_label(Role::ComboBox, "X axis")
            .is_some()
    );
    // 割り当ては替わらない（色 = 役割のまま）。
    assert_eq!(harness.state().status().color, "role");

    choose_lang(&mut harness, "Language", "日本語");
    assert_eq!(harness.state().lang(), Lang::Ja);
    assert!(has(&harness, "すべて読み直す"));
    assert_eq!(harness.state().status().color, "role");
}

#[test]
fn 英語の数え上げは_1_と_2_で字が替わる() {
    let one = english("", single(), 1280.0);
    assert!(anywhere(&one, "· 1 row · 1 pt"), "1 行 1 点");
    assert!(has(&one, "1 pt"));
    let many = english("", sample(), 1280.0);
    assert!(anywhere(&many, "· 5 rows · 4 pts"), "5 行 4 点");
    assert!(has(&many, "4 pts"));
}

#[test]
fn 英語の画面に_名の無い印の日本語が残らない() {
    // 色 = 役割の凡例・空間のカテゴリの軸（Painter の字は部品の木に載らないので、凡例と選んだ点の盤で見る）。
    let harness = english("#color=role", sample(), 1280.0);
    assert!(has(&harness, "(none)"), "凡例に (none)");
    assert!(!anywhere(&harness, "（無し）"));
    let harness = english("#view=space&color=key", sample(), 1280.0);
    assert!(has(&harness, "(none)"));
    assert!(!anywhere(&harness, "（無し）"));
}

/// 英語の画面で、左の盤（と空間の右の盤）・上の帯の部品が、決めた所からはみ出さない。
fn fits(harness: &Harness<'_, App>, width: f32, right_panel: bool, what: &str) {
    let central_right = if right_panel { width - SIDE } else { width };
    let mut top: Vec<(String, egui::Rect)> = Vec::new();
    for node in harness.query_all_by(|node| {
        matches!(
            node.role(),
            Role::Label | Role::Button | Role::CheckBox | Role::ComboBox | Role::TextInput
        )
    }) {
        let rect = node.rect();
        let name = node
            .accesskit_node()
            .label()
            .or_else(|| node.accesskit_node().value())
            .unwrap_or_default();
        if rect.max.y <= TOP + 0.5 {
            top.push((name, rect));
            continue;
        }
        // 窓の外へはみ出さない。
        assert!(
            rect.max.x <= width + 0.5,
            "{what}: 「{name}」が窓の右の端を越える（{rect:?}）"
        );
        if rect.min.x < SIDE {
            assert!(
                rect.max.x <= SIDE + 0.5,
                "{what}: 左の盤の「{name}」が盤の幅を越える（{rect:?}）"
            );
        } else if rect.min.x < central_right {
            assert!(
                rect.max.x <= central_right + 0.5,
                "{what}: 中央の「{name}」が右の盤に掛かる（{rect:?}）"
            );
        }
    }
    // 上の帯: 窓に収まり、部品どうしが重ならない。
    for (a, ra) in &top {
        assert!(ra.max.x <= width + 0.5, "{what}: 上の帯の「{a}」が窓の外");
    }
    apart(&top, &format!("{what}・上の帯"));
}

/// 上の帯の部品（名か値と、枠）。
fn top_items(harness: &Harness<'_, App>) -> Vec<(String, egui::Rect)> {
    harness
        .query_all_by(|node| {
            matches!(
                node.role(),
                Role::Label | Role::Button | Role::CheckBox | Role::ComboBox | Role::TextInput
            )
        })
        .map(|node| {
            let name = node
                .accesskit_node()
                .label()
                .or_else(|| node.accesskit_node().value())
                .unwrap_or_default();
            (name, node.rect())
        })
        .filter(|(_, rect)| rect.max.y <= TOP + 0.5)
        .collect()
}

/// 部品どうしが重ならない（`what` は所の名。上の帯なら「上の帯」を含める）。
fn apart(top: &[(String, egui::Rect)], what: &str) {
    for (i, (a, ra)) in top.iter().enumerate() {
        for (b, rb) in &top[i + 1..] {
            assert!(
                !ra.shrink(0.5).intersects(rb.shrink(0.5)),
                "{what}: 「{a}」と「{b}」が重なる"
            );
        }
    }
}

#[test]
fn 英語の字は_左の盤と上の帯からはみ出さない() {
    for width in [1280.0, 900.0] {
        let harness = english("", sample(), width);
        fits(&harness, width, false, &format!("散布図・{width}"));
        let harness = english("#view=space", sample(), width);
        fits(&harness, width, true, &format!("空間・{width}"));
        // 名の長い欄（左の盤の選びの字と、凡例の題）。
        let harness = english(
            "#color=cacheWriteTokens&size=costPerResponse&x=peakTotalInputTokens&y=cacheReadTokens",
            sample(),
            width,
        );
        fits(&harness, width, false, &format!("名の長い欄・{width}"));
        // 形の凡例（8 桁の数の幅と点の数。散布図では、空間だけで使える旨）。
        let mut long = sample();
        long["rows"]["agent"] = json!([0, 1, 1, 0, 0]);
        long["rows"]["cacheReadTokens"] =
            json!([10_000_001, 12_345_678, 23_456_789, 87_654_321, 98_765_432]);
        let harness = english("#view=space&shape=cacheReadTokens", long.clone(), width);
        assert!(has(&harness, "87,654,321 – 98,765,432"));
        assert!(has(&harness, "2 pts"));
        fits(&harness, width, true, &format!("形・{width}"));
        let harness = english("#shape=cacheReadTokens", long, width);
        assert!(has(&harness, "Shape works in Space (3D) only"));
        fits(&harness, width, false, &format!("形・散布図・{width}"));
    }
}

#[test]
fn 上の帯は_狭い窓でも重ならず_入らない時刻と数を落とす() {
    // 言語の選び箱を置く分、狭い窓では読めた時刻と数が「すべて読み直す」に重なりうる。入りきる字だけを出す。
    // 量れるのは英語だけ（日本語の字は試験の font に無く、代わりの印の幅になる）。日本語の上の帯は写しで見る。
    for width in [1280.0, 900.0, 800.0, 700.0, 680.0, 640.0] {
        let harness = english("", sample(), width);
        fits(&harness, width, false, &format!("英語・{width}"));
    }
    // 広い窓では時刻まで、狭い窓では数だけ。
    let wide = english("", sample(), 1280.0);
    assert!(anywhere(
        &wide,
        "Read all 2026-11-28 12:34 UTC · 5 rows · 4 pts"
    ));
    let narrow = english("", sample(), 880.0);
    assert!(!anywhere(&narrow, "Read all 2026-11-28"));
    assert!(anywhere(&narrow, "5 rows · 4 pts"));
}

#[test]
fn 狭い窓では_名を落とし_それも入らなければ言語の選び箱を左の部品の後ろに置く() {
    let named =
        |harness: &Harness<'_, App>| top_items(harness).iter().any(|(n, _)| n == "heptascope");
    let at = |harness: &Harness<'_, App>, name: &str| {
        top_items(harness)
            .into_iter()
            .find(|(n, _)| n == name)
            .unwrap()
            .1
    };
    // 右の端に寄せた歯車（読み上げの名「Settings」）が、窓の右の端の近くで、そのすぐ左に選び箱（読み上げの名「Language」）、
    // それが「Reload all」の右に在り、どの部品にも重ならない。
    let at_right = |harness: &Harness<'_, App>, width: f32| {
        let (gear, chooser) = (at(harness, "Settings"), at(harness, "Language"));
        assert!(
            (gear.max.x - width).abs() < 20.0,
            "{width}: 歯車を右の端に寄せる（{gear:?}）"
        );
        assert!(
            gear.min.x > chooser.max.x && gear.min.x - chooser.max.x < 20.0,
            "{width}: 選び箱は歯車のすぐ左（{chooser:?}・{gear:?}）"
        );
        assert!(chooser.min.x > at(harness, "Reload all").max.x);
        apart(&top_items(harness), &format!("英語・{width}・上の帯"));
    };
    // 広い窓: 名と、右の端の選び箱と歯車（英語の名から「Reload all」までは 630 ほど。選び箱は区切り込みで 100 ほど、歯車は
    // 30 ほど。歯車を足したので、名を落とす窓は 750 から 780 ほどに上がった（HEPTASCOPE-19）。「Reload」を「Reload all」にして
    // 800 ほどに上がった（HEPTASCOPE-15））。
    for width in [900.0, 800.0] {
        let wide = english("", sample(), width);
        assert!(named(&wide), "{width}: 名を残す");
        at_right(&wide, width);
    }
    // 名を置くと選び箱が入らない窓: 名を落とし、選び箱を右の端に。
    let nameless = english("", sample(), 700.0);
    assert!(!named(&nameless));
    at_right(&nameless, 700.0);
    // それも入らない窓: 右に寄せず「Reload all」の後ろに置く（重ねない。窓の外へ出る分は切れる）。
    for width in [680.0, 640.0, 450.0] {
        let tight = english("", sample(), width);
        apart(&top_items(&tight), &format!("英語・{width}・上の帯"));
        let (chooser, reload) = (at(&tight, "Language"), at(&tight, "Reload all"));
        assert!(
            chooser.min.x > reload.max.x && chooser.min.x - reload.max.x < 40.0,
            "{width}: 「Reload all」のすぐ後ろ（{chooser:?}・{reload:?}）"
        );
        // 歯車は選び箱のすぐ後ろ（640 の窓では、窓に収まる）。
        let gear = at(&tight, "Settings");
        assert!(
            gear.min.x > chooser.max.x && gear.min.x - chooser.max.x < 20.0,
            "{width}: 歯車は選び箱のすぐ後ろ（{chooser:?}・{gear:?}）"
        );
    }
    // その形でも、箱が窓に収まれば選べる。
    let mut tight = english("", sample(), 640.0);
    choose_lang(&mut tight, "Language", "日本語");
    assert_eq!(tight.state().status().lang, "ja");
}

#[test]
fn 言語の選び箱は_言語をみなその言語の名で並べ_言語を替えても幅が動かない() {
    let mut harness = english("", sample(), 1280.0);
    let width = |harness: &Harness<'_, App>, label: &str| {
        harness
            .get_by_role_and_label(Role::ComboBox, label)
            .rect()
            .width()
    };
    let english_width = width(&harness, "Language");
    harness
        .get_by_role_and_label(Role::ComboBox, "Language")
        .click();
    harness.run();
    for lang in Lang::ALL {
        assert!(
            has(&harness, lang.name()),
            "一覧に「{}」が在る",
            lang.name()
        );
    }
    harness.get_by_label("日本語").click();
    harness.run();
    assert_eq!(harness.state().lang(), Lang::Ja);
    // 選んだら一覧は閉じ、画面の鍵（Space・Esc）を取れる（選び箱に focus も popup も残らない）。
    assert!(!egui::Popup::is_any_open(&harness.ctx));
    assert_eq!(harness.ctx.memory(|m| m.focused()), None);
    assert_eq!(width(&harness, "言語"), english_width);
}

#[test]
fn 空間の上の行の軸の名は_既定の窓で枚に収まる() {
    // 既定の窓（1280）で、名の長い欄を 3 本選んでも、軸の名（部品）は中央の枚に収まる（操作の字は入らなければ出さない）。
    let harness = english(
        "#view=space&x=costPerResponse&y=cacheWriteTokens&z=peakTotalInputTokens",
        sample(),
        1280.0,
    );
    fits(&harness, 1280.0, true, "空間・名の長い欄・1280");
}

#[test]
fn 空間の上の行が枚より長くても_折り返し_箱を描く枠は中央の枚に収まる() {
    // 900 の窓の空間（中央の枚は 430 ほど）で、名の長い欄を 3 本選ぶと、上の行の軸の名は 1 行に入らない。1 行に並べると、
    // egui が枚の枠を右へ広げ、箱と軸の端の名が右の盤の下へ写って切れた（t-fhn5）。
    let width = 900.0;
    let harness = english(
        "#view=space&x=cacheReadTokens&y=cacheWriteTokens&z=costPerResponse",
        sample(),
        width,
    );
    fits(&harness, width, true, "空間・名の長い欄・900");
    let canvas = harness
        .query_all_by(|node| node.role() == Role::Canvas)
        .next()
        .expect("空間の枠")
        .rect();
    assert!(
        canvas.max.x <= width - SIDE + 0.5 && canvas.min.x >= SIDE - 0.5,
        "空間の枠 {canvas:?} が中央の枚の外へ出る"
    );
    // 上の行は折り返す（3 つ目の軸の名が、次の行へ渡る）。
    let bottoms: Vec<f32> = harness
        .query_all_by_label_contains("cell")
        .map(|node| node.rect().max.y)
        .collect();
    let (low, high) = (
        bottoms.iter().copied().fold(f32::INFINITY, f32::min),
        bottoms.iter().copied().fold(0.0, f32::max),
    );
    assert!(high > low + 5.0, "上の行が折り返していない（{bottoms:?}）");
    // 折り返した時は、操作の字を名の行の下に出す（右から名の行に置くと 2 行目の名に重なる。狭い窓でも出す。HEPTASCOPE-18）。
    // 字は中央の枚の内に収まり、名より下に在る。
    let hints: Vec<egui::Rect> = hint_rows(&harness).into_iter().map(|(_, r)| r).collect();
    assert!(!hints.is_empty(), "折り返した時に操作の字が無い");
    for hint in &hints {
        assert!(
            hint.min.y >= high - 0.5,
            "操作の字 {hint:?} が名の行（下の端 {high}）に重なる"
        );
        assert!(
            hint.min.x >= SIDE - 0.5 && hint.max.x <= width - SIDE + 0.5,
            "操作の字 {hint:?} が中央の枚の外へ出る"
        );
        assert!(
            hint.max.y <= canvas.min.y + 0.5,
            "操作の字 {hint:?} が空間の枠に重なる"
        );
    }
    // 広い窓では、名の行の右に出す（名と同じ行）。
    let wide = english("#view=space", sample(), 1280.0);
    assert!(anywhere(&wide, "Drag: rotate"));
    // 1 行に入るが、操作の字までは入らない窓では、操作の字を名の行の下に出す（折り返す行では、行の残りを枚の右の端から量る。
    // `available_width` は行の幅を返すので、それで量ると、右から置いた操作の字が名に重なった）。
    let full = english(
        "#view=space&x=cacheReadTokens&y=cacheWriteTokens&z=cost&xscale=linear&yscale=linear",
        sample(),
        1280.0,
    );
    let row: Vec<(String, egui::Rect)> = full
        .query_all_by(|node| node.role() == Role::Label)
        .map(|node| {
            let name = node
                .accesskit_node()
                .label()
                .or_else(|| node.accesskit_node().value())
                .unwrap_or_default();
            (name, node.rect())
        })
        .filter(|(name, _)| name.contains("cell") || name.contains("Drag: rotate"))
        .collect();
    assert!(row.len() >= 4, "{row:?}");
    apart(&row, "空間の上の行・1280");
}

/// 空間の操作の字の部品（行ごと。名か値に、操作の項目のどれかを含む字）と、その枠。上から順。
fn hint_rows(harness: &Harness<'_, App>) -> Vec<(String, egui::Rect)> {
    let mut rows: Vec<(String, egui::Rect)> = harness
        .query_all_by(|node| node.role() == Role::Label)
        .filter_map(|node| {
            let text = node
                .accesskit_node()
                .label()
                .or_else(|| node.accesskit_node().value())
                .unwrap_or_default();
            [
                "Drag: rotate",
                "Wheel: zoom",
                "Double-click: reset",
                "Click: select",
            ]
            .iter()
            .any(|item| text.contains(item))
            .then(|| (text, node.rect()))
        })
        .collect();
    rows.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    rows
}

#[test]
fn 空間の操作の字は_枚より長ければ区切りの所で折り_どの窓でも出す() {
    // 中央の枚が操作の字より狭い窓（640・700 の窓の枚は 170・230 ほど）でも、区切りの所で折って出す（HEPTASCOPE-18）。
    // 1 項目が枚より長い時は、その項目を egui の折り返しで枚の幅で折る（枚を越えない）。
    for width in [640.0, 700.0, 900.0, 1280.0, 1440.0, 1676.0, 1920.0] {
        let harness = english("#view=space", sample(), width);
        // 操作の字を折らずに組んだ幅（試験の font は英字を本番と同じ幅に量る）。中央の枚より長い窓では、2 行以上に折る。
        i18n::set(Lang::En);
        // 画面は操作の字を薄字（`mute`。大きさ 11.5）で描くので、同じ大きさで量る。
        let font = egui::FontId::proportional(11.5);
        let whole = harness.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(i18n::t("space-hint"), font, egui::Color32::WHITE)
                .size()
                .x
        });
        if width >= 900.0 {
            fits(&harness, width, true, &format!("空間・操作の字・{width}"));
        }
        let lines = hint_rows(&harness);
        // 字は中央の枚の内に収まる（900 より狭い窓では、ほかの部品（下の帯の注）が枚を越えるので、ここでは操作の字だけを見る）。
        for (line, rect) in &lines {
            assert!(
                rect.min.x >= SIDE - 0.5 && rect.max.x <= width - SIDE + 0.5,
                "{width}: 操作の字「{line}」{rect:?} が中央の枚の外へ出る"
            );
        }
        // 行をつなぐと、元の字（項目は 1 つも欠けない）。
        let joined = lines
            .iter()
            .map(|(l, _)| l.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            joined, "Drag: rotate · Wheel: zoom · Double-click: reset · Click: select",
            "{width}"
        );
        apart(&lines, &format!("空間の操作の字・{width}"));
        // 折るかの判じは、枚から間 2 つぶんを引いた幅と比べる（`space.rs`）。
        let pane = width - SIDE * 2.0 - harness.ctx.global_style().spacing.item_spacing.x * 2.0;
        if whole > pane {
            assert!(
                lines.len() > 1,
                "{width}: 枚 {pane} より長い字（{whole}）を折っていない（{lines:?}）"
            );
        } else if width <= 900.0 {
            // 900 の窓は、名の行に入らず、名の下に 1 行で出る。
            assert_eq!(lines.len(), 1, "{width}: {lines:?}");
        }
    }
}

#[test]
fn 絞りの欄の薄字は_欄の幅に収まる() {
    // 薄字は枠の中で「…」に詰められるので、枠では捉えられない。字の幅を量って、欄の幅と比べる。
    // 空間は右の盤が在るので、欄がいちばん狭い。
    for (hash, width) in [("", 1280.0), ("", 900.0), ("#view=space", 900.0)] {
        let harness = english(hash, sample(), width);
        let field = harness
            .get_by_role_and_label(Role::TextInput, "Filter")
            .rect();
        // 量るのは en.ftl の今の字（試験に字を直に書くと、file の字を長くしても古い字を量り続ける）。
        i18n::set(Lang::En);
        let text = i18n::t("table-filter-hint");
        let font = egui::TextStyle::Body.resolve(&harness.ctx.global_style());
        let hint = harness.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(text.clone(), font, egui::Color32::WHITE)
                .size()
                .x
        });
        // 欄の枠の内の余白（左右。egui の字の欄の既定を見込む）の分を引いた幅に、薄字が 1 行で収まる。
        const MARGIN: f32 = 8.0;
        assert!(
            hint <= field.width() - MARGIN,
            "{hash}・{width}: 薄字「{text}」の幅 {hint} が欄の内の幅 {} を越える",
            field.width() - MARGIN
        );
    }
}

#[test]
fn 欄の一覧は_時刻と名_金額_量の_3_列に並べ_巻かない() {
    // 1 列に 20 の欄を並べると、ブラウザでは一覧の高さに収まらずに巻く（18 の時に巻いた）。3 列なら、いちばん長い量の列で 8 行。
    let mut harness = english("", sample(), 1280.0);
    harness
        .get_by_role_and_label(Role::ComboBox, "X axis")
        .click();
    harness.run();
    harness.run();
    let combo = harness
        .get_by_role_and_label(Role::ComboBox, "X axis")
        .rect();
    let items: Vec<(String, egui::Rect)> = harness
        .query_all_by(|node| node.role() == Role::Button)
        .map(|node| {
            let name = node
                .accesskit_node()
                .label()
                .or_else(|| node.accesskit_node().value())
                .unwrap_or_default();
            (name, node.rect())
        })
        .filter(|(_, rect)| rect.min.y > combo.max.y)
        .filter(|(name, _)| {
            i18n::set(Lang::En);
            usage()
                .choices()
                .into_iter()
                .any(|c| i18n::label(usage(), c) == *name)
        })
        .collect();
    assert_eq!(items.len(), usage().choices().len(), "{items:?}");
    let column = |name: &str| {
        let x = items.iter().find(|(n, _)| n == name).unwrap().1.min.x;
        let mut xs: Vec<f32> = items.iter().map(|(_, r)| r.min.x).collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        xs.iter().position(|c| (c - x).abs() < 1.0).unwrap()
    };
    assert_eq!(
        (
            column("Time"),
            column("Agent type"),
            column("Cost (USD)"),
            column("Input cost (USD)")
        ),
        (0, 0, 1, 1)
    );
    assert_eq!(
        (column("Input tokens"), column("Max total input tokens")),
        (2, 2)
    );
    // いちばん下の欄も、一覧の初めの欄から 8 行のうち（巻かずに見える。量の列がトークン 4・リクエスト数・最大の
    // total input tokens・total input tokens の和・1 リクエストあたりの 8 つで、いちばん長い）。
    let top = items.iter().map(|(_, r)| r.min.y).fold(f32::MAX, f32::min);
    let bottom = items.iter().map(|(_, r)| r.max.y).fold(0.0, f32::max);
    let row = items[0].1.height();
    assert!(
        bottom - top < row * 8.0 + 5.0 * 8.0 + 1.0,
        "{top}〜{bottom}"
    );
    assert_eq!(
        (
            column("Sum of total input tokens"),
            column("Total input tokens per request")
        ),
        (2, 2)
    );
    apart(&items, "欄の一覧");
}

#[test]
fn 右の盤の名と値は_盤の幅に収まる() {
    // 長い名（Cache write cost (USD)）と長い値（software-engineer）が並ぶと、2 列が盤の幅を越えて窓の端で切れた。
    let width = 1280.0;
    // 試験の font は本番より字が狭いので、長い値は見本より長い役割の名で作る。
    let mut json = sample();
    json["roles"][0] = json!("software-engineer-on-a-long-task");
    let mut harness = english("#view=space", json, width);
    let at = harness.state().spot(0).expect("点 0 が空間に写る");
    harness.hover_at(at);
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    assert!(!harness.state().status().selected.is_empty(), "点を選んだ");
    let panel: Vec<(String, egui::Rect)> = harness
        .query_all_by(|node| node.role() == Role::Label)
        .map(|node| {
            let name = node
                .accesskit_node()
                .label()
                .or_else(|| node.accesskit_node().value())
                .unwrap_or_default();
            (name, node.rect())
        })
        .filter(|(_, rect)| rect.min.x >= width - SIDE && rect.min.y > TOP)
        .collect();
    assert!(panel.iter().any(|(n, _)| n == "Cache write cost (USD)"));
    assert!(
        panel
            .iter()
            .any(|(n, _)| n == "software-engineer-on-a-long-task")
    );
    for (name, rect) in &panel {
        assert!(
            rect.max.x <= width - 4.0,
            "右の盤の「{name}」が盤の端を越える（{rect:?}）"
        );
    }
    apart(&panel, "右の盤");
}

#[test]
fn 英語の画面の右の盤の値の解説と_link_は_盤の幅に収まる() {
    const NOTE: &str =
        "A summary long enough to wrap inside the narrow right panel of the space view";
    let width = 1280.0;
    let mut frame = answer(sample());
    let agent = frame.fields.iter_mut().find(|f| f.name == "agent").unwrap();
    let link = Some(Term {
        url: "https://docs.example/names/#a".to_owned(),
        host: "docs.example".to_owned(),
    });
    agent.value_notes = Some(ValueNotes {
        page: None,
        items: ["main", "Explore"]
            .map(|name| {
                let text = Text {
                    ja: None,
                    en: Some(NOTE.to_owned()),
                };
                let link = link.clone();
                (name.to_owned(), ValueNote { text, link })
            })
            .into(),
    });
    let app = App::starting("#view=space").with_lang(Lang::En);
    let mut harness = shown_frame(app, &frame, width);
    let at = harness.state().spot(0).expect("点 0 が空間に写る");
    harness.hover_at(at);
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    assert!(!harness.state().status().selected.is_empty(), "点を選んだ");
    let link = harness.get_by_label_contains("Read more ↗");
    assert_eq!(link.accesskit_node().role(), Role::Link);
    for node in [link, harness.get_by_label(NOTE)] {
        let rect = node.rect();
        assert!(
            rect.min.x >= width - SIDE && rect.max.x <= width - 4.0,
            "右の盤の「{:?}」が盤の内に無い（{rect:?}）",
            node.accesskit_node().label()
        );
    }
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
fn 英語の空間でも_原点には丸だけを描き_字は添えない_軸の名は描く() {
    let harness = english("#view=space", sample(), 1280.0);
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
        !texts.iter().any(|t| t == "Origin"),
        "原点に字を添えない: {texts:?}"
    );
}

#[test]
fn 言語の選び箱は_鍵盤で開いて選べ_選ぶと閉じて画面の鍵を返す() {
    let mut harness = english("", sample(), 1280.0);
    harness
        .get_by_role_and_label(Role::ComboBox, "Language")
        .focus();
    harness.run();
    // Space で開き、↓ で一覧の初めの「日本語」に目を移し、Enter で選ぶ。
    harness.key_press(egui::Key::Space);
    harness.run();
    assert!(egui::Popup::is_any_open(&harness.ctx), "Space で開く");
    harness.key_press(egui::Key::ArrowDown);
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    harness.run();
    assert_eq!(harness.state().lang(), Lang::Ja);
    assert!(!egui::Popup::is_any_open(&harness.ctx), "選ぶと閉じる");
    harness.run();
    // 選んだ名の部品は一覧と一緒に消え、focus も残らない（画面の鍵を取れる）。
    assert_eq!(harness.ctx.memory(|m| m.focused()), None);
    // 開いて Esc なら、選ばずに閉じる。
    harness
        .get_by_role_and_label(Role::ComboBox, "言語")
        .focus();
    harness.run();
    harness.key_press(egui::Key::Space);
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!egui::Popup::is_any_open(&harness.ctx), "Esc で閉じる");
    assert_eq!(harness.state().lang(), Lang::Ja);
}

#[test]
fn 上の帯の自動の読み直しの間は_先に落とし_止めている字は時刻と数より後まで残す() {
    let stopped = |width: f32| {
        shown_with(
            App::starting("")
                .with_lang(Lang::En)
                .with_refresh(Refresh::Off),
            sample(),
            width,
        )
    };
    // 広い窓: 時刻と数の後ろに間。
    let wide = english("", sample(), 1280.0);
    assert!(anywhere(&wide, "Read all 2026-11-28 12:34 UTC"));
    assert!(anywhere(&wide, "· every 10 min"));
    // 時刻が入らない窓（880）では、間の字から落とす（数だけ）。止めていれば、数の後ろに止めている字を残す。
    let narrow = english("", sample(), 880.0);
    assert!(!anywhere(&narrow, "Read all 2026-11-28"));
    assert!(!anywhere(&narrow, "every 10 min"));
    let narrow = stopped(880.0);
    assert!(!anywhere(&narrow, "Read all 2026-11-28"));
    assert!(anywhere(&narrow, "auto reload off"));
    // 止めた時: どの窓でも重ならず、時刻と数を落としても止めている字は残る（字の入らない窓では、歯車の名で言う）。
    for width in [1280.0, 900.0, 800.0, 700.0, 680.0, 640.0] {
        let harness = stopped(width);
        fits(&harness, width, false, &format!("止めている・{width}"));
        assert!(
            has(&harness, "Settings (auto reload off)"),
            "{width}: 歯車の名"
        );
        if width >= 800.0 {
            assert!(
                anywhere(&harness, "auto reload off"),
                "{width}: 止めている字"
            );
        }
        // 帯の字は 1 つの字で、前の字（時刻と数）と「 · 」でつなぐ。止めている字だけの時は、頭に空白も「·」も付けない。
        let labels = band_labels(&harness, "auto reload off");
        // 広い窓では、時刻と数と止めている字の 1 つの字を完全一致で見る（狭い窓では帯の字が入らず、止めている字は歯車の名で
        // 言う。上の anywhere は歯車の名「Settings (auto reload off)」にも当たるので、帯の字が在るかは見ていない）。
        if width >= 1280.0 {
            assert_eq!(
                labels,
                ["Read all 2026-11-28 12:34 UTC · 5 rows · 4 pts · auto reload off"],
                "{width}: 帯の字"
            );
        }
        for label in labels {
            assert!(
                label == "auto reload off" || label.ends_with(" pts · auto reload off"),
                "{width}: {label:?}"
            );
        }
    }
}

/// 上の帯の字（字の部品の名か値）で、`tail` で終わる物（歯車の読み上げの名「Settings (…)」は除く）。字の部品（`Role::Label`）
/// だけを見る（egui は、字を選べるように、同じ字の `Role::TextRun` の子を足すため）。
fn band_labels(harness: &Harness<'_, App>, tail: &str) -> Vec<String> {
    harness
        .query_all_by(|node| {
            node.role() == Role::Label
                && node
                    .label()
                    .or_else(|| node.value())
                    .is_some_and(|l| l.ends_with(tail))
        })
        .filter_map(|node| {
            let node = node.accesskit_node();
            node.label().or_else(|| node.value())
        })
        .collect()
}
