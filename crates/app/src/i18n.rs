//! 画面の字。字は訳の file（`crates/app/locales/<言語>.ftl`。Fluent の書き方）に鍵と一緒に持ち、ここで鍵から引く。
//!
//! - 引くのは [`t`]（差し込みの無い字）と [`t_args`]（差し込みの有る字）。**鍵は、いつも字（`"top-reload"`）で書く**
//!   （変数や `format!` で渡さない）。試験（`tests/locales.rs`）が、コードの `t(`・`t_args(` の鍵を拾い、訳の file の鍵と
//!   比べる（コードが使うのに file に無い鍵・file に在るのにコードが使わない鍵を落とす）。刻み方の名のように族を成す字も、
//!   族ごとの `match` の腕で字の鍵を引く（[`spacing`] など）。列の名は訳の file に持たず、渡された名を出す（[`label`]）。
//! - 差し込む値は 2 つに分ける: 数え上げ（行の数・点の数など）は数のまま渡す（Fluent の複数の選びは、数の時だけ効く）。
//!   形を芯が決める値（`12k`・`$0.106`・時刻）は、芯の書き方で字にしてから渡す（言語で形を変えない）。
//! - 引けない鍵と、組み立ての誤り（差し込みの変数の抜けなど）は、試験と手元（`debug_assertions`）では panic する。
//!   本番では鍵の字をそのまま出す（ブラウザの console に 1 度だけ書く）。
//! - 言語は日本語と英語（[`Lang`]。言語の表 `langs!` に 1 行ずつ）。束は、糸ごとに言語ごとに 1 度だけ作り（画面は 1 本の糸で描く。試験は試験ごとの
//!   糸）、引くのは今の言語（[`set`]）の束。今の言語を置くのは、画面（[`crate::App::ui`]）が描く前と、上の帯の選び箱で言語を選んだ時だけ。束を App に持たせて描く関数へ参照で
//!   渡す形にしないのは、描く関数（表・タイムライン・空間など）に引数を足さずに済み、Fluent の束の型（Send・Sync でない）にも
//!   縛られないため。その代わり、引いた字を画面の状態に持ち越さない（描くたびに引く。持ち越すと、言語を替えても古い字が
//!   残る）。
use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use heptascope_core::align::Unaligned;
use heptascope_core::frame::{Field, Text};
use heptascope_core::{ColumnRef, Frame, NO_NAME, Spacing, View};

use crate::shown::Cap;

/// 言語の表から、[`Lang`] と、その id・名・訳の file を作る。言語ごとに 1 行
/// `<腕の名> => "<id>", "<その言語自身の名>", "<訳の file>";` を書く（言語を足す手順は、本の「開発」の「画面の字」）。
macro_rules! langs {
    ($($(#[$attr:meta])* $variant:ident => $id:literal, $name:literal, $file:literal;)+) => {
        /// 画面の言語。
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum Lang {
            $($(#[$attr])* $variant,)+
        }

        impl Lang {
            /// 言語の数。
            pub const COUNT: usize = [$($id,)+].len();

            /// どの言語も（上の帯の選び箱の一覧に出す順。表の順）。
            pub const ALL: [Lang; Lang::COUNT] = [$(Lang::$variant,)+];

            /// id（URL の `#lang=`・`<html lang>`・`data-lang` に書く）。
            pub fn id(self) -> &'static str {
                match self {
                    $(Lang::$variant => $id,)+
                }
            }

            /// 上の帯の選び箱に出す名（その言語自身の名。訳さない）。
            pub fn name(self) -> &'static str {
                match self {
                    $(Lang::$variant => $name,)+
                }
            }

            /// 訳の file の字（wasm に埋め込む）。
            fn source(self) -> &'static str {
                match self {
                    $(Lang::$variant => include_str!($file),)+
                }
            }
        }
    };
}

langs! {
    /// 日本語（試験と native の既定。ブラウザでは、入口の `boot.js` が決める）。
    #[default]
    Ja => "ja", "日本語", "../locales/ja.ftl";
    /// 英語。
    En => "en", "English", "../locales/en.ftl";
}

impl Lang {
    /// id から（知らない id は無い）。
    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|lang| lang.id() == id)
    }
}

thread_local! {
    /// 今の言語。
    static LANG: Cell<Lang> = const { Cell::new(Lang::Ja) };
    /// 字を引く束（[`Lang::ALL`] の順）。
    static BUNDLES: [FluentBundle<FluentResource>; Lang::COUNT] =
        Lang::ALL.map(|lang| bundle(lang.id(), lang.source()));
    /// 本番で、引けなかったと書いた鍵（同じ鍵を 2 度書かない）。
    static REPORTED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// 言語 `id` の束を、訳の file の字から作る。字は wasm に埋め込んだ物なので、読めなければ作りの誤り（panic）。
fn bundle(id: &str, source: &str) -> FluentBundle<FluentResource> {
    let lang = id.parse().expect("言語の名");
    let mut bundle = FluentBundle::new(vec![lang]);
    // 差し込んだ値の前後に、向きを隔てる印（U+2068・U+2069）を入れない（egui の font に無い字で、四角に描かれうる。
    // 画面の言語は左から右だけなので要らない）。
    bundle.set_use_isolating(false);
    let resource = FluentResource::try_new(source.to_owned())
        .unwrap_or_else(|(_, errors)| panic!("訳の file（{id}）を読めない: {errors:?}"));
    bundle
        .add_resource(resource)
        .unwrap_or_else(|errors| panic!("訳の file（{id}）の鍵が重なる: {errors:?}"));
    bundle
}

/// 鍵 `key` の字（差し込みの無い字）。
pub fn t(key: &str) -> String {
    format(key, None)
}

/// 鍵 `key` の字に、`args`（変数の名と値）を差し込んだ物。数え上げは数のまま渡す（`("rows", rows.into())`）。
pub fn t_args(key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    let mut fluent = FluentArgs::with_capacity(args.len());
    for (name, value) in args {
        fluent.set(*name, value.clone());
    }
    format(key, Some(&fluent))
}

/// 字を引く言語を置く（この糸で、次に置くまで）。
pub fn set(lang: Lang) {
    LANG.with(|now| now.set(lang));
}

/// 今の言語。
pub fn lang() -> Lang {
    LANG.with(Cell::get)
}

fn format(key: &str, args: Option<&FluentArgs<'_>>) -> String {
    let lang = lang();
    BUNDLES.with(|bundles| {
        let bundle = &bundles[lang as usize];
        let Some(pattern) = bundle.get_message(key).and_then(|message| message.value()) else {
            return missing(lang, key, "鍵が無い");
        };
        let mut errors = Vec::new();
        let text = bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned();
        if errors.is_empty() {
            text
        } else {
            missing(lang, key, &format!("{errors:?}"))
        }
    })
}

/// 引けなかった鍵。試験と手元では panic、本番では鍵の字（console に 1 度だけ書く）。
fn missing(lang: Lang, key: &str, why: &str) -> String {
    let lang = lang.id();
    if cfg!(debug_assertions) {
        panic!("訳の字を引けない（{key}・{lang}）: {why}");
    }
    REPORTED.with(|reported| {
        if reported.borrow_mut().insert(format!("{lang}:{key}")) {
            #[cfg(target_arch = "wasm32")]
            log::error!("訳の字を引けない（{key}・{lang}）: {why}");
        }
    });
    key.to_owned()
}

/// 列の名（欄の名）。引く順: 列の `label` の今の言語の字・列の `label` のほかの言語の字・列の id。名を書くのはデータソースで、
/// 訳の file には持たない。無い列は空。
pub fn label(view: &View, column: impl ColumnRef) -> String {
    view.field(column).map_or_else(String::new, field_label)
}

/// 列の記述 `field` の名（[`label`] と同じ引く順）。
pub fn field_label(field: &Field) -> String {
    pick(&field.label).unwrap_or_else(|| field.name.clone())
}

/// データソースの書いた見せる字（題・見出し・link の名など）の、今の言語の字（無ければ、ほかの言語の字。どちらも無ければ無い）。
/// 描く字にして返す（[`shown`] の [`Cap::Name`]）。
pub fn pick(text: &Text) -> Option<String> {
    pick_raw(text).map(|text| shown(text, Cap::Name))
}

/// [`pick`] の、複数行の文（列の説明・値の解説）の形（[`Cap::Prose`]。改行を残す）。
pub fn pick_prose(text: &Text) -> Option<String> {
    pick_raw(text).map(|text| shown(text, Cap::Prose))
}

/// 今の言語の字（無ければ、ほかの言語の字）。描く前に [`shown`] を通す。
///
/// データソースの字（[`Text`]）は日本語と英語の 2 つの欄だけ。言語の表に 3 つ目の言語を足すと、この `match` が腕の
/// 抜けで build できなくなる。その言語でデータソースの字をどちらに落とすか（か、受け渡しの形を広げるか）を決めて、腕を足す。
fn pick_raw(text: &Text) -> Option<&str> {
    let (here, other) = match lang() {
        Lang::Ja => (&text.ja, &text.en),
        Lang::En => (&text.en, &text.ja),
    };
    here.as_deref().or(other.as_deref())
}

/// データソースから来た字を、画面に描く字にする: 消える字を印 `[U+200B]` に替え、`room` の上限で切る（[`crate::shown`]）。
/// 右の盤（[`Cap::Whole`]）で切った時は、元の字数を今の言語で添える。
pub fn shown(text: &str, room: Cap) -> String {
    crate::shown::shown(text, room, |n| t_args("shown-whole", &[("n", n.into())]))
}

/// `f` を、言語 `lang` で字を引いて流す（流した後、前の言語に戻す）。
fn within<T>(lang: Lang, f: impl FnOnce() -> T) -> T {
    let before = self::lang();
    set(lang);
    let out = f();
    set(before);
    out
}

/// 表の名（結んだ点の欄の名・結べなかった物の注・右の盤の素の行に出す）: 表の frame のデータソースの見せる名（無ければデータソースの名）。
/// データソースの既定でない表（frame の `table` が在る）は、見せる名に表の名を添える（同じデータソースの 2 つの表を見分ける）。
pub fn table_name(frame: &Frame) -> String {
    shown(&table_name_raw(frame), Cap::Name)
}

/// [`table_name`] の、描く前の字（[`shown`] を通していない字。ほかの字とつないでから 1 度だけ通すため）。
fn table_name_raw(frame: &Frame) -> String {
    let title = pick_raw(&frame.source.title)
        .unwrap_or(&frame.source.name)
        .to_owned();
    match &frame.table {
        Some(table) => t_args(
            "joined-table",
            &[("title", title.into()), ("table", table.as_str().into())],
        ),
        None => title,
    }
}

/// 結んだ点の列の見せる名（日本語と英語）: 表 `table` の列 `field` の名（[`field_label`]）に、表の名（[`table_name`]）を
/// 添える。結んだ表の列の記述に持たせる（どちらの言語の字も持つので、言語を替えても、描く時に今の言語の字を引く）。
/// 描く時に [`pick`] が 1 度だけ [`shown`] を通すので、ここでは元の字のままつなぐ（2 度通すと、2 度めが印を字と見て、印の途中で切る）。
pub fn joined_label(field: &Field, table: &Frame) -> Text {
    let text = |lang| {
        within(lang, || {
            let label = pick_raw(&field.label).unwrap_or(&field.name);
            t_args(
                "joined-column",
                &[
                    ("label", label.into()),
                    ("table", table_name_raw(table).into()),
                ],
            )
        })
    };
    Text {
        ja: Some(text(Lang::Ja)),
        en: Some(text(Lang::En)),
    }
}

/// 列の 1 行の説明（データソースが frame の列の `description` に書いた物）。引く順: 今の言語の字・ほかの言語の字。無ければ `None`
/// （訳の file には説明を持たない。意味を書くのはデータソース）。
pub fn description(view: &View, column: impl ColumnRef) -> Option<String> {
    pick_prose(&view.field(column)?.description)
}

/// 刻み方の名。
pub fn spacing(spacing: Spacing) -> String {
    match spacing {
        Spacing::Log => t("spacing-log"),
        Spacing::Linear => t("spacing-linear"),
    }
}

/// そろえられない訳。
pub fn unaligned(why: Unaligned) -> String {
    match why {
        Unaligned::NotNumber => t("align-why-not-number"),
        Unaligned::NoUnit => t("align-why-no-unit"),
        Unaligned::Spacing => t("align-why-spacing"),
        Unaligned::Unit => t("align-why-unit"),
    }
}

/// 点 `i` の列 `column` を画面に出す字（表のセル・選んだ点・吹き出し）。点の欄の字を出す所は、みなこれを通す
/// （名の無い印を、その言語の字にする。[`name`]）。並べ替えや選んだ点の鍵のように、値として使う所は通さない。
pub fn field(view: &View, column: impl ColumnRef, i: usize) -> String {
    name(&view.text(column, i))
}

/// 右の盤（選んだ点の欄）に出す、点 `i` の列 `column` の字。[`field`] と同じだが、長い値も [`Cap::Whole`] まで出す。
pub fn field_whole(view: &View, column: impl ColumnRef, i: usize) -> String {
    let text = view.text(column, i);
    if text == NO_NAME {
        t("name-none")
    } else {
        shown(&text, Cap::Whole)
    }
}

/// 名（カテゴリの欄の値）を画面に出す字。名の無い印（[`NO_NAME`]。答えの値）は、その言語の字にする。ほかは描く字にする
/// （[`shown`] の [`Cap::Value`]）。
pub fn name(name: &str) -> String {
    name_in(name, Cap::Value)
}

/// [`name`] の、上限を `room` にした形（軸の目盛りは [`Cap::Axis`]）。元の字に 1 度だけ [`shown`] を通す（[`name`] の返りを
/// もう 1 度通すと、2 度めが印を字と見て、印の途中で切る）。
pub fn name_in(name: &str, room: Cap) -> String {
    if name == NO_NAME {
        t("name-none")
    } else {
        shown(name, room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 試験の道具: 行の無い見本の使用量の frame の写し。
    fn usage() -> View {
        View::from_frame(&heptascope_core::usage_frame(
            &heptascope_core::Answer::default(),
        ))
    }

    #[test]
    fn 欄の名と刻み方の名() {
        let usage = &usage();
        assert_eq!(
            usage
                .choices()
                .into_iter()
                .map(|c| label(usage, c))
                .collect::<Vec<_>>(),
            [
                "時刻",
                "モデル",
                "役割",
                "課題",
                "圧縮の窓",
                "セッション",
                "agent type",
                "金額 (USD)",
                "1 リクエストあたりの金額 (USD)",
                "cache 読みの金額 (USD)",
                "cache 書きの金額 (USD)",
                "出力の金額 (USD)",
                "入力の金額 (USD)",
                "入力トークン",
                "出力トークン",
                "cache 読みトークン",
                "cache 書きトークン",
                "リクエスト数",
                "最大の total input tokens",
                "total input tokens の和",
                "1 リクエストあたりの total input tokens",
            ]
            .map(str::to_owned)
        );
        assert_eq!(
            Spacing::ALL.map(spacing),
            ["log", "等間隔"].map(str::to_owned)
        );
    }

    #[test]
    fn 欄の名は_今の言語の_label_ほかの言語の_label_列の_id_の順に引く() {
        let frame = serde_json::json!({
            "protocol": "heptascope/1", "source": {"name": "s"},
            "from": "2026-12-01T00:00:00Z", "to": "2026-12-02T00:00:00Z",
            "fields": [
                {"name": "cost", "type": "number", "role": "measure"},
                {"name": "minutes", "type": "number", "role": "measure"},
                {"name": "host", "type": "string", "role": "dimension",
                 "label": {"ja": "ホスト", "en": "Host"}},
                {"name": "only", "type": "string", "role": "dimension", "label": {"ja": "だけ"}},
                {"name": "apiRequestCount", "type": "number", "role": "measure", "label": {"ja": "回"}}
            ],
            "values": [[1.0], [2.0], ["a"], ["b"], [3.0]]
        });
        let view = View::from_frame(&heptascope_core::Frame::parse(&frame.to_string()).unwrap());
        let names = || (0..5).map(|c| label(&view, c)).collect::<Vec<_>>();
        // 名の無い列は、どの id でも id のまま（画面は、列の名を持たない）。
        assert_eq!(names(), ["cost", "minutes", "ホスト", "だけ", "回"]);
        set(Lang::En);
        assert_eq!(
            names(),
            ["cost", "minutes", "Host", "だけ", "回"],
            "英語の label が無ければ日本語の label、どちらも無ければ列の id"
        );
        set(Lang::Ja);
    }

    #[test]
    fn 名の無い印だけを言語の字にする() {
        assert_eq!(name(NO_NAME), "（無し）");
        assert_eq!(name("tpm"), "tpm");
        // 表のセルと空間の目盛りは Painter で描き、部品の木に載らないので、英語の字はここで見る（どれも name を通す）。
        set(Lang::En);
        assert_eq!(name(NO_NAME), "(none)");
        assert_eq!(name("tpm"), "tpm");
        set(Lang::Ja);
    }

    #[test]
    fn 束の並びは_言語の番号の順() {
        // 束は Lang::ALL の順に作り、言語の番号（as usize）で引く。言語を足す時に、2 つの順がずれないように。
        for (i, lang) in Lang::ALL.into_iter().enumerate() {
            assert_eq!(lang as usize, i, "{lang:?}");
        }
    }

    #[test]
    fn 欄の説明はデータソースの_description_を今の言語_ほかの言語の順に引き_無ければ無い() {
        let usage = &usage();
        assert!(
            description(usage, "peakTotalInputTokens").is_some_and(|text| {
                text.contains("total input tokens") && text.contains("足した値ではなく")
            })
        );
        assert_eq!(description(usage, "cost"), None);
        set(Lang::En);
        assert!(
            description(usage, "peakTotalInputTokens")
                .is_some_and(|text| text.contains("Not a sum"))
        );
        assert_eq!(
            label(usage, "peakTotalInputTokens"),
            "Max total input tokens"
        );
        set(Lang::Ja);
    }

    #[test]
    fn 言語を置くと_同じ鍵がその言語の字になる() {
        set(Lang::En);
        assert_eq!(t("top-reload"), "Reload all");
        assert_eq!(label(&usage(), "costPerResponse"), "Cost/request (USD)");
        set(Lang::Ja);
        assert_eq!(t("top-reload"), "すべて読み直す");
        assert_eq!(Lang::ALL.map(Lang::id), ["ja", "en"]);
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        assert_eq!(Lang::parse("EN"), None);
    }

    #[test]
    fn 数え上げは数で差し込む() {
        assert_eq!(
            t_args("table-count", &[("count", 2573_usize.into())]),
            "2573 点"
        );
    }

    // 2 つの should_panic は、試験と手元（debug_assertions）の時だけ。release では panic せず、鍵の字を返す。
    #[test]
    #[cfg_attr(not(debug_assertions), ignore)]
    #[should_panic(expected = "訳の字を引けない（no-such-key・ja）")]
    fn 引けない鍵は試験で落ちる() {
        t("no-such-key");
    }

    #[test]
    #[cfg_attr(not(debug_assertions), ignore)]
    #[should_panic(expected = "訳の字を引けない（table-count・ja）")]
    fn 変数の抜けは試験で落ちる() {
        t("table-count");
    }
}
