//! データソースのページを辿る: 答えに `next`（ページの印）があれば、heptascope が同じ問いに `next` を付けて続きを聞き、列ごとに継いで
//! 1 つの frame で返す。偽のデータソース（ページの印ごとに決まった答えを返す server）を process の中に立てて見る。
//! ページが 1 つの答え（`next` の無い答え）の中継は `sources.rs` で見る。
mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get as route;
use common::{Fake, get, json, refused, send, settings};
use heptascope::Config;
use heptascope_core::frame::{Column, Frame};
use serde_json::Value;
use tower::ServiceExt;

/// 偽のデータソースのパス。
const PATH: &str = "/frames/ci";

/// 偽のデータソースの名。
const NAME: &str = "ci-runs";

const DAY: (&str, &str) = ("2026-12-01T00:00:00Z", "2026-12-08T00:00:00Z");

/// 列の記述（どのページも同じ）。
const FIELDS: &str = r#"[
    {"name": "time", "type": "datetime", "role": "time"},
    {"name": "repo", "type": "string", "role": "dimension"},
    {"name": "minutes", "type": "number", "role": "measure", "unit": "min", "log": true}
  ]"#;

/// ページ 1 つの本文。`values` は 3 つの列（時刻・repo・分）の中身の字、`rest` は足す欄（`"next": "p2",` など。無ければ空）。
fn page(values: [&str; 3], rest: &str) -> String {
    page_of(FIELDS, values, rest)
}

fn page_of(fields: &str, values: [&str; 3], rest: &str) -> String {
    let [time, repo, minutes] = values;
    format!(
        r#"{{
  "protocol": "heptascope/1",
  "source": {{"name": "ci-runs", "title": {{"ja": "CI の回", "en": "CI runs"}}}},
  "from": "2026-12-01T00:00:00.000Z",
  "to": "2026-12-08T00:00:00.000Z",
  {rest}
  "fields": {fields},
  "values": [
    [{time}],
    [{repo}],
    [{minutes}]
  ]
}}"#
    )
}

/// 2 行のページ（`n` 枚目。時刻は 12 月 `n` 日の 9 時と 10 時）。
fn two_rows(n: u32, rest: &str) -> String {
    page(
        [
            &format!(r#""2026-12-0{n}T09:00:00.000Z", "2026-12-0{n}T10:00:00.000Z""#),
            &format!(r#""repo-{n}a", "repo-{n}b""#),
            &format!("{n}.50, {n}.0"),
        ],
        rest,
    )
}

/// 偽のデータソースが、ページの印 1 つに返す答え。
#[derive(Clone)]
struct Reply {
    status: StatusCode,
    body: String,
    /// 答える前に待つ長さ。
    delay: Duration,
}

fn ok(body: String) -> Reply {
    Reply {
        status: StatusCode::OK,
        body,
        delay: Duration::ZERO,
    }
}

/// ページの印（初めのページは `None`）ごとに決まった答えを返す偽のデータソース。知らない印には 404。
async fn pages(list: Vec<(Option<&'static str>, Reply)>) -> Fake {
    let list: Arc<HashMap<Option<String>, Reply>> = Arc::new(
        list.into_iter()
            .map(|(next, reply)| (next.map(str::to_owned), reply))
            .collect(),
    );
    let routes = Router::new().route(
        PATH,
        route(move |Query(query): Query<HashMap<String, String>>| {
            let reply = list.get(&query.get("next").cloned()).cloned();
            async move {
                match reply {
                    Some(reply) => {
                        tokio::time::sleep(reply.delay).await;
                        json(reply.status, &reply.body)
                    }
                    None => json(StatusCode::NOT_FOUND, "{}"),
                }
            }
        }),
    );
    Fake::start(routes).await
}

/// 3 枚のページ（2 行ずつ。印は `p2`・`p3`）。
async fn three_pages() -> Fake {
    pages(vec![
        (None, ok(two_rows(1, r#""next": "p2","#))),
        (Some("p2"), ok(two_rows(2, r#""next": "p3","#))),
        (Some("p3"), ok(two_rows(3, ""))),
    ])
    .await
}

fn app(fake: &Fake, config: Config) -> Router {
    heptascope::app_with(&settings(&format!("{NAME}={}{PATH}", fake.url())), config)
}

/// `/api/frame` に、データソースの名を付けて聞く path。
fn ask() -> String {
    format!("/api/frame?source={NAME}&from={}&to={}", DAY.0, DAY.1)
}

/// 偽のデータソースが受けた `next` の並び（初めのページは `None`）。
fn asked(fake: &Fake) -> Vec<Option<String>> {
    fake.seen()
        .iter()
        .map(|seen| seen.query().get("next").cloned())
        .collect()
}

/// 答えの本文の `repo` の列（2 つ目の列）の値。
fn repos(body: &str) -> Vec<String> {
    let top: Value = serde_json::from_str(body).unwrap();
    top["values"][1]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

/// 答えの header `Heptascope-Cut`（heptascope が自分の上限で止めた時だけ付く）の値。
fn cut_header(headers: &HeaderMap) -> Option<String> {
    headers
        .get("heptascope-cut")
        .map(|v| v.to_str().unwrap().to_owned())
}

/// 切れた答えを確かめる: 200・読める frame・`truncated: true`・`truncatedBy`・`next`・`repo` の列。
fn assert_cut(
    (status, body): (StatusCode, &str),
    by: &str,
    next: Option<&str>,
    want_repos: &[&str],
) {
    assert_eq!(status, StatusCode::OK, "{body}");
    let frame = Frame::parse(body).unwrap();
    assert!(frame.truncated, "{body}");
    assert_eq!(frame.truncated_by.as_deref(), Some(by), "{body}");
    assert_eq!(frame.next.as_deref(), next, "{body}");
    assert_eq!(repos(body), want_repos, "{body}");
}

#[tokio::test]
async fn 次のページの印がある答えは_同じ問いに_next_を付けて辿り_列ごとに継いで_1_つの_frame_で返す()
 {
    let fake = three_pages().await;
    let app = app(&fake, Config::default());
    let path = format!("{}&table=runs", ask());
    // 表の名を書いた問い。ページはどれも、その表の名を返す。
    let fake_with_table = pages(vec![
        (
            None,
            ok(two_rows(
                1,
                r#""table": "runs", "asOf": "2026-12-08T00:00:01.000Z", "next": "p2","#,
            )),
        ),
        (
            Some("p2"),
            ok(two_rows(
                2,
                r#""table": "runs", "asOf": "2026-12-08T00:00:02.000Z", "next": "p3","#,
            )),
        ),
        (Some("p3"), ok(two_rows(3, r#""table": "runs","#))),
    ])
    .await;
    let with_table = self::app(&fake_with_table, Config::default());
    let (status, headers, body) = send(&with_table, get(&path)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        headers.get(axum::http::header::CONTENT_TYPE).unwrap(),
        "application/json"
    );
    assert_eq!(
        headers.get(axum::http::header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    // 継いだ答えは、1 つの frame として読める。行はページの順で、終わりのページまで読んだので `next` も切れた印も無い。
    let frame = Frame::parse(&body).unwrap();
    assert_eq!(frame.next, None);
    assert!(!frame.truncated);
    assert_eq!(frame.truncated_by, None);
    assert_eq!(frame.table.as_deref(), Some("runs"));
    assert_eq!(
        repos(&body),
        [
            "repo-1a", "repo-1b", "repo-2a", "repo-2b", "repo-3a", "repo-3b"
        ]
    );
    assert_eq!(
        frame.columns[2],
        Column::Number(vec![
            Some(1.5),
            Some(1.0),
            Some(2.5),
            Some(2.0),
            Some(3.5),
            Some(3.0)
        ])
    );
    // 題・列・答えた時刻は、1 ページ目の物。
    assert_eq!(frame.source.title.ja.as_deref(), Some("CI の回"));
    assert_eq!(frame.as_of.as_deref(), Some("2026-12-08T00:00:01.000Z"));
    assert_eq!(frame.fields.len(), 3);
    // 行は解釈しない: 値の字は、データソースが書いたまま（`1.50` を `1.5` に直さない）。
    for text in ["1.50, 1.0", "2.50, 2.0", "3.50, 3.0"] {
        assert!(body.contains(text), "{text}: {body}");
    }

    // 続きは、同じ問い（from・to・table）に、前のページの `next` を付けて聞く。
    assert_eq!(
        asked(&fake_with_table),
        [None, Some("p2".to_owned()), Some("p3".to_owned())]
    );
    for seen in fake_with_table.seen() {
        let query = seen.query();
        assert_eq!(query["from"], DAY.0);
        assert_eq!(query["to"], DAY.1);
        assert_eq!(query["table"], "runs");
    }

    // 問いに `next` を書けば、そのページから辿る。
    let (status, _, body) = send(&app, get(&format!("{}&next=p2", ask()))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(repos(&body), ["repo-2a", "repo-2b", "repo-3a", "repo-3b"]);
    assert_eq!(asked(&fake), [Some("p2".to_owned()), Some("p3".to_owned())]);
}

#[tokio::test]
async fn 行の無いページが混じっても_列を継げる() {
    let fake = pages(vec![
        (None, ok(page(["", "", ""], r#""next": "p2","#))),
        (Some("p2"), ok(two_rows(2, r#""next": "p3","#))),
        (Some("p3"), ok(page([" ", "", ""], r#""next": "p4","#))),
        (Some("p4"), ok(two_rows(4, r#""next": "p5","#))),
        (Some("p5"), ok(page(["", "", ""], ""))),
    ])
    .await;
    let (status, _, body) = send(&app(&fake, Config::default()), get(&ask())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let frame = Frame::parse(&body).unwrap();
    assert!(!frame.truncated);
    assert_eq!(frame.next, None);
    assert_eq!(repos(&body), ["repo-2a", "repo-2b", "repo-4a", "repo-4b"]);
    assert_eq!(asked(&fake).len(), 5);
}

#[tokio::test]
async fn 続きのページも_1_ページ目と同じに確かめ_読めないページ_合わないページ_列の違うページ_聞けないページは_502()
 {
    let other_fields = FIELDS.replace(r#""unit": "min""#, r#""unit": "s""#);
    let cases: Vec<(&str, Reply, &str)> = vec![
        (
            "frame として読めない",
            ok("{\"protocol\": \"heptascope/1\"}".to_owned()),
            "errors.source.invalid",
        ),
        (
            "期間が問いと違う",
            ok(two_rows(2, "").replace("2026-12-08T00:00:00.000Z", "2026-12-09T00:00:00.000Z")),
            "errors.source.mismatch",
        ),
        (
            "列の記述が 1 ページ目と違う",
            ok(page_of(
                &other_fields,
                [r#""2026-12-02T09:00:00.000Z""#, r#""repo-2a""#, "2.5"],
                "",
            )),
            "errors.source.invalid",
        ),
        (
            "500",
            Reply {
                status: StatusCode::INTERNAL_SERVER_ERROR,
                body: "{}".to_owned(),
                delay: Duration::ZERO,
            },
            "errors.source.upstream",
        ),
        (
            "知らない印（404）",
            Reply {
                status: StatusCode::NOT_FOUND,
                body: "{}".to_owned(),
                delay: Duration::ZERO,
            },
            "errors.source.upstream",
        ),
    ];
    for (name, second, code) in cases {
        let fake = pages(vec![
            (None, ok(two_rows(1, r#""next": "p2","#))),
            (Some("p2"), second),
        ])
        .await;
        let (status, headers, body) = send(&app(&fake, Config::default()), get(&ask())).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{name}: {body}");
        let (_, got) = refused(&headers, &body, "BadGateway");
        assert_eq!(got, code, "{name}: {body}");
        // 読めた 1 ページ目の行も返さない（途中までの行を、切れた印の無いまま見せない）。
        assert!(!body.contains("repo-1a"), "{name}: {body}");
        assert_eq!(asked(&fake).len(), 2, "{name}");
    }
}

#[tokio::test]
async fn 行とページの上限に届いたら_ページの境で止め_そこまでの行を_pages_の印と次のページの印で返す()
 {
    // 既定: 行は 10 万、ページは 64。
    assert_eq!(heptascope::SOURCE_MAX_ROWS, 100_000);
    assert_eq!(heptascope::SOURCE_MAX_PAGES, 64);
    assert_eq!(
        Config::default().source_max_rows,
        heptascope::SOURCE_MAX_ROWS
    );
    assert_eq!(
        Config::default().source_max_pages,
        heptascope::SOURCE_MAX_PAGES
    );

    // 行の上限 3: 2 ページ（4 行）を読んだ所で届く。切るのはページの境だけなので、読んだページの行はみな返す。
    let fake = three_pages().await;
    let app_rows = app(
        &fake,
        Config {
            source_max_rows: 3,
            ..Config::default()
        },
    );
    let (status, headers, body) = send(&app_rows, get(&ask())).await;
    assert_cut(
        (status, &body),
        "pages",
        Some("p3"),
        &["repo-1a", "repo-1b", "repo-2a", "repo-2b"],
    );
    assert_eq!(cut_header(&headers).as_deref(), Some("pages"));
    assert_eq!(asked(&fake).len(), 2);

    // 行の数がちょうど上限でも、続きがあれば切れた印を付ける（続きが無ければ付けない）。
    let fake = three_pages().await;
    let app_exact = app(
        &fake,
        Config {
            source_max_rows: 6,
            ..Config::default()
        },
    );
    let (status, headers, body) = send(&app_exact, get(&ask())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let frame = Frame::parse(&body).unwrap();
    assert!(!frame.truncated, "{body}");
    assert_eq!(cut_header(&headers), None);
    assert_eq!(repos(&body).len(), 6);

    // ページの上限 1: 1 ページ目で止める。1 ページだけでも、切れた印と次のページの印を付ける。
    let fake = three_pages().await;
    let app_pages = app(
        &fake,
        Config {
            source_max_pages: 1,
            ..Config::default()
        },
    );
    let (status, headers, body) = send(&app_pages, get(&ask())).await;
    assert_cut(
        (status, &body),
        "pages",
        Some("p2"),
        &["repo-1a", "repo-1b"],
    );
    assert_eq!(cut_header(&headers).as_deref(), Some("pages"));
    assert_eq!(asked(&fake).len(), 1);
}

#[tokio::test]
async fn 継いだ大きさの上限は_次のページが上限いっぱいでも越えない時だけ読み_越えるなら_size_の印で止める()
 {
    // 既定: 継いだ大きさは 48 MiB（1 ページの上限 4 MiB の 12 枚）。
    assert_eq!(heptascope::SOURCE_MAX_JOINED, 48 * 1024 * 1024);
    assert_eq!(
        Config::default().source_max_joined,
        heptascope::SOURCE_MAX_JOINED
    );

    let one = two_rows(1, r#""next": "p2","#).len();
    // 1 ページの上限は 1,024 byte。2 ページを読んだ後は、もう 1 ページ（上限いっぱい）を足すと越えるので、3 ページ目を聞かない。
    let fake = three_pages().await;
    let app = app(
        &fake,
        Config {
            source_max_bytes: 1024,
            source_max_joined: one + 1024 + 100,
            ..Config::default()
        },
    );
    let (status, headers, body) = send(&app, get(&ask())).await;
    assert_cut(
        (status, &body),
        "size",
        Some("p3"),
        &["repo-1a", "repo-1b", "repo-2a", "repo-2b"],
    );
    assert_eq!(cut_header(&headers).as_deref(), Some("size"));
    assert_eq!(asked(&fake).len(), 2);
}

#[tokio::test]
async fn 続きを読む内に全体の期限が来たら_読めたページまでを_time_の印と次のページの印で返す() {
    // 2 ページ目に 5 秒かかるデータソース。期限は 1 秒。
    let fake = pages(vec![
        (None, ok(two_rows(1, r#""next": "p2","#))),
        (
            Some("p2"),
            Reply {
                delay: Duration::from_secs(5),
                ..ok(two_rows(2, ""))
            },
        ),
    ])
    .await;
    let app = app(
        &fake,
        Config {
            source_budget: Duration::from_secs(1),
            ..Config::default()
        },
    );
    let started = Instant::now();
    let (status, headers, body) = send(&app, get(&ask())).await;
    let took = started.elapsed();
    assert_cut((status, &body), "time", Some("p2"), &["repo-1a", "repo-1b"]);
    assert_eq!(cut_header(&headers).as_deref(), Some("time"));
    assert!(
        took >= Duration::from_millis(900) && took < Duration::from_millis(1400),
        "{took:?}"
    );
}

#[tokio::test]
async fn データソースが自分で切ったページで止め_その印と訳をそのまま伝える() {
    let fake = pages(vec![
        (None, ok(two_rows(1, r#""next": "p2","#))),
        (
            Some("p2"),
            ok(two_rows(
                2,
                r#""next": "p3", "truncated": true, "truncatedBy": "quota","#,
            )),
        ),
        (Some("p3"), ok(two_rows(3, ""))),
    ])
    .await;
    let (status, headers, body) = send(&app(&fake, Config::default()), get(&ask())).await;
    assert_cut(
        (status, &body),
        "quota",
        Some("p3"),
        &["repo-1a", "repo-1b", "repo-2a", "repo-2b"],
    );
    // データソースが切った答えには、heptascope が止めた header を付けない。
    assert_eq!(cut_header(&headers), None);
    assert_eq!(asked(&fake).len(), 2);
}

#[tokio::test]
async fn データソースが自分で大きさの訳と続きの印を書いた答えと_heptascope_が大きさの上限で止めた答えは_header_だけで見分ける()
 {
    // データソースが 2 ページ目で、自分で `size` と `next` を書いて切る。
    let fake = pages(vec![
        (None, ok(two_rows(1, r#""next": "p2","#))),
        (
            Some("p2"),
            ok(two_rows(
                2,
                r#""next": "p3", "truncated": true, "truncatedBy": "size","#,
            )),
        ),
        (Some("p3"), ok(two_rows(3, ""))),
    ])
    .await;
    let (status, by_source, source_body) = send(&app(&fake, Config::default()), get(&ask())).await;
    let want = ["repo-1a", "repo-1b", "repo-2a", "repo-2b"];
    assert_cut((status, &source_body), "size", Some("p3"), &want);

    // heptascope が継いだ大きさの上限で、同じ所（2 ページ目の後）で止める。
    let one = two_rows(1, r#""next": "p2","#).len();
    let fake = three_pages().await;
    let app_size = app(
        &fake,
        Config {
            source_max_bytes: 1024,
            source_max_joined: one + 1024 + 100,
            ..Config::default()
        },
    );
    let (status, by_heptascope, cut_body) = send(&app_size, get(&ask())).await;
    assert_cut((status, &cut_body), "size", Some("p3"), &want);

    // 本文の印（truncated・truncatedBy・next）は同じで、header だけが違う。
    assert_eq!(cut_header(&by_source), None);
    assert_eq!(cut_header(&by_heptascope).as_deref(), Some("size"));
}

#[tokio::test]
async fn 前に辿った続きの印がまた返ったら_巡りと見て継がずに_502() {
    // A → B → A と巡る。
    let fake = pages(vec![
        (None, ok(two_rows(1, r#""next": "p2","#))),
        (Some("p2"), ok(two_rows(2, r#""next": "p3","#))),
        (Some("p3"), ok(two_rows(3, r#""next": "p2","#))),
    ])
    .await;
    let (status, headers, body) = send(&app(&fake, Config::default()), get(&ask())).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    let (_, code) = refused(&headers, &body, "BadGateway");
    assert_eq!(code, "errors.source.invalid", "{body}");
    assert!(!body.contains("repo-1a"), "{body}");
    assert_eq!(asked(&fake).len(), 3);

    // 問いに付いて来た初めの印も、辿った印に数える: p2 から読み始め、p2 の答えがまた p2 を返せば、読み直さずに 502。
    let fake = pages(vec![(Some("p2"), ok(two_rows(2, r#""next": "p2","#)))]).await;
    let (status, headers, body) = send(
        &app(&fake, Config::default()),
        get(&format!("{}&next=p2", ask())),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    let (_, code) = refused(&headers, &body, "BadGateway");
    assert_eq!(code, "errors.source.invalid", "{body}");
    assert_eq!(asked(&fake), vec![Some("p2".to_owned())]);
}

#[tokio::test]
async fn データソースが自分で切ったページが前の印を返しても_巡りと見ず_その印をそのまま_200_で返す()
{
    // p2 から読み始め、データソースが p2 のページで自分で切って、また p2 から読めと返す（1 ページだけの答え）。
    let fake = pages(vec![(
        Some("p2"),
        ok(two_rows(
            2,
            r#""next": "p2", "truncated": true, "truncatedBy": "quota","#,
        )),
    )])
    .await;
    let (status, headers, body) = send(
        &app(&fake, Config::default()),
        get(&format!("{}&next=p2", ask())),
    )
    .await;
    assert_cut(
        (status, &body),
        "quota",
        Some("p2"),
        &["repo-2a", "repo-2b"],
    );
    assert_eq!(cut_header(&headers), None);
    assert_eq!(asked(&fake), vec![Some("p2".to_owned())]);

    // 継いだ後のページ（p1 → p2）で、データソースが切って初めの印 p2 を返す時も同じ。
    let fake = pages(vec![
        (None, ok(two_rows(1, r#""next": "p2","#))),
        (
            Some("p2"),
            ok(two_rows(
                2,
                r#""next": "p2", "truncated": true, "truncatedBy": "quota","#,
            )),
        ),
    ])
    .await;
    let (status, headers, body) = send(&app(&fake, Config::default()), get(&ask())).await;
    assert_cut(
        (status, &body),
        "quota",
        Some("p2"),
        &["repo-1a", "repo-1b", "repo-2a", "repo-2b"],
    );
    assert_eq!(cut_header(&headers), None);
    assert_eq!(asked(&fake).len(), 2);
}

#[tokio::test]
async fn 継いだ答えを流し終えるまで_次の問いは読み始めない() {
    let fake = three_pages().await;
    let router = app(&fake, Config::default());
    // 1 つ目: 答えの頭までを受け、本文は読まずに持つ（遅い送り先の形）。
    let first = router.clone().oneshot(get(&ask())).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(asked(&fake).len(), 3);

    // 2 つ目は、1 つ目の本文が残っている間は、並んで待つ（継いだ答えを、同時に 2 つの問いの分は持たない）。
    let second = tokio::spawn({
        let router = router.clone();
        async move { send(&router, get(&ask())).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        asked(&fake).len(),
        3,
        "1 つ目の本文を流し終える前に、2 つ目が読み始めた"
    );

    // 1 つ目の本文を読み終える（か、送り先が切る）と、2 つ目に順が回る。
    drop(first);
    let (status, _, body) = second.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(repos(&body).len(), 6);
    assert_eq!(asked(&fake).len(), 6);
}

#[tokio::test]
async fn 流し終えない送り先の継いだ答えは_限りの長さで切り_次の問いへ順を回す() {
    // 既定: 継いだ答えを流し終えるまでに待つのは 5 秒。
    assert_eq!(heptascope::SOURCE_DRAIN, Duration::from_secs(5));
    assert_eq!(Config::default().source_drain, heptascope::SOURCE_DRAIN);

    let fake = three_pages().await;
    let router = app(
        &fake,
        Config {
            source_drain: Duration::from_millis(300),
            ..Config::default()
        },
    );
    // 1 つ目: 答えの頭までを受け、本文は読まずに持ち続ける（頭だけ読んで止まった送り先の形）。
    let first = router.clone().oneshot(get(&ask())).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);

    // 2 つ目は、1 つ目が本文を持ったままでも、限りの長さの後に順が回り、終わりまで読める。
    let started = Instant::now();
    let (status, _, body) = send(&router, get(&ask())).await;
    let took = started.elapsed();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(repos(&body).len(), 6);
    assert!(
        took >= Duration::from_millis(200) && took < Duration::from_millis(1500),
        "{took:?}"
    );

    // 1 つ目の本文は、誤りで終わる（切れた答えを、終わりまで届いた物に見せない）。
    let rest = http_body_util::BodyExt::collect(first.into_body()).await;
    assert!(rest.is_err(), "限りの長さを過ぎた本文が、終わりまで読めた");
}

/// 1 行が 1 KB ほどの大きなページ（`rows` 行。`rest` は足す欄）。
fn wide(rows: usize, rest: &str) -> String {
    let time = r#""2026-12-01T09:00:00.000Z""#;
    let repo = format!(r#""{}""#, "r".repeat(1000));
    page(
        [
            &vec![time; rows].join(","),
            &vec![repo.as_str(); rows].join(","),
            &vec!["1.5"; rows].join(","),
        ],
        rest,
    )
}

/// 口 `addr` の heptascope に、socket で `path` を聞く（縮めない。送り先の読み方を試験が決める）。
async fn connect(addr: std::net::SocketAddr, path: &str) -> tokio::net::TcpStream {
    use tokio::io::AsyncWriteExt;
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8804\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    stream
}

/// 答えの頭（状態の行と header）を読み、その字と、頭の後に読めた本文の頭を返す。
async fn read_head(stream: &mut tokio::net::TcpStream) -> (String, Vec<u8>) {
    use tokio::io::AsyncReadExt;
    let mut read = Vec::new();
    let mut buffer = [0; 16 * 1024];
    loop {
        let n = stream.read(&mut buffer).await.unwrap();
        assert!(n > 0, "頭の途中で閉じた");
        read.extend_from_slice(&buffer[..n]);
        if let Some(at) = read.windows(4).position(|w| w == b"\r\n\r\n") {
            let body = read.split_off(at + 4);
            return (String::from_utf8(read).unwrap(), body);
        }
    }
}

/// 頭の `content-length`。
fn content_length(head: &str) -> usize {
    head.lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse().unwrap())
        })
        .expect("content-length が無い")
}

/// 本文の残りを、閉じる（か切られる）まで読む。
async fn read_rest(stream: &mut tokio::net::TcpStream, mut body: Vec<u8>) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let mut buffer = [0; 64 * 1024];
    while let Ok(n @ 1..) = stream.read(&mut buffer).await {
        body.extend_from_slice(&buffer[..n]);
    }
    body
}

#[tokio::test]
async fn 読むのを止めた送り先の大きな継いだ答えは_進みの無い長さで切り_次の問いへ順を回す() {
    // 既定: 進みの無い長さの限りは 5 秒、全体の限りは 30 秒。
    assert_eq!(heptascope::SOURCE_DRAIN_TOTAL, Duration::from_secs(30));
    assert_eq!(
        Config::default().source_drain_total,
        heptascope::SOURCE_DRAIN_TOTAL
    );
    // 3.5 MB ほどのページ 8 枚（継いで 29 MB ほど。socket の buffer より十分大きい）。
    const PAGES: u32 = 8;
    const ROWS: usize = 3_500;
    const MARKS: [&str; 7] = ["p2", "p3", "p4", "p5", "p6", "p7", "p8"];
    let list = (1..=PAGES)
        .map(|n| {
            let index = n as usize;
            let rest = MARKS
                .get(index - 1)
                .map_or(String::new(), |mark| format!(r#""next": "{mark}","#));
            (
                index.checked_sub(2).map(|at| MARKS[at]),
                ok(wide(ROWS, &rest)),
            )
        })
        .collect();
    let fake = pages(list).await;
    let server = Fake::start(app(
        &fake,
        Config {
            source_drain: Duration::from_millis(300),
            ..Config::default()
        },
    ))
    .await;

    // 1 つ目: 頭と本文の頭だけを読み、読むのを止める（描きで塞がって読まなくなったブラウザの形）。
    let mut first = connect(server.addr, &ask()).await;
    let (head, start) = read_head(&mut first).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    let length = content_length(&head);
    assert!(length > 25_000_000, "{length}");

    // 2 つ目は、1 つ目が止まってから進みの無い長さの後に順が回り、終わりまで読める（並んで待つ期限の内）。
    let mut second = connect(server.addr, &ask()).await;
    let (head, body) = read_head(&mut second).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    let body = read_rest(&mut second, body).await;
    assert_eq!(body.len(), content_length(&head));
    assert_eq!(
        repos(std::str::from_utf8(&body).unwrap()).len(),
        PAGES as usize * ROWS
    );

    // 1 つ目の本文は、終わりまで届かずに切れている。
    let rest = read_rest(&mut first, start).await;
    assert!(rest.len() < length, "{} / {length}", rest.len());
}

#[tokio::test]
async fn 続きのページだけが_heptascope_の知らない型の列を足したら_値をずらして継がず_502() {
    // 2 ページ目だけ、頭に知らない型の列がある（列の記述も値の並びも 4 つ）。heptascope は知らない型の列を捨てて読むので、
    // 読んだ後の列は 1 ページ目と同じに見える。継ぐのは本文の値の並びの位置なので、そのまま継ぐと値が 1 列ずれる。
    let more_fields = FIELDS.replacen(
        '[',
        r#"[{"name": "later", "type": "duration-v2", "role": "dimension"},"#,
        1,
    );
    let second = page_of(
        &more_fields,
        [
            // 値の並びを 1 つ足す（`[{time}]` の所に、並びを 2 つ書く）。
            r#""x"], ["2026-12-02T09:00:00.000Z""#,
            r#""repo-2a""#,
            "2.5",
        ],
        "",
    );
    assert_eq!(Frame::parse(&second).unwrap().fields.len(), 3);
    let fake = pages(vec![
        (None, ok(two_rows(1, r#""next": "p2","#))),
        (Some("p2"), ok(second)),
    ])
    .await;
    let (status, headers, body) = send(&app(&fake, Config::default()), get(&ask())).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    let (_, code) = refused(&headers, &body, "BadGateway");
    assert_eq!(code, "errors.source.invalid", "{body}");
}

#[tokio::test]
async fn 値の解説だけがページの間に替わっても継ぎ_1_ページ目の解説を使う() {
    // データソースが、1 ページ目の後に解説を読み直した（足した・替えた・無くした）。
    let noted = |notes: &str| {
        FIELDS.replacen(
            r#""name": "repo","#,
            &format!(r#""name": "repo", "valueNotes": {notes},"#),
            1,
        )
    };
    let first = noted(r#"{"items": {"repo-1a": {"text": {"ja": "前の文"}}}}"#);
    for second in [
        noted(r#"{"items": {"repo-1a": {"text": {"ja": "後の文"}}}}"#),
        noted("null"),
        FIELDS.to_owned(),
    ] {
        let row = |n: u32| {
            [
                format!(r#""2026-12-0{n}T09:00:00.000Z""#),
                format!(r#""repo-{n}a""#),
                format!("{n}.5"),
            ]
        };
        let (one, two) = (row(1), row(2));
        let fake = pages(vec![
            (
                None,
                ok(page_of(
                    &first,
                    one.each_ref().map(String::as_str),
                    r#""next": "p2","#,
                )),
            ),
            (
                Some("p2"),
                ok(page_of(&second, two.each_ref().map(String::as_str), "")),
            ),
        ])
        .await;
        let (status, _, body) = send(&app(&fake, Config::default()), get(&ask())).await;
        assert_eq!(status, StatusCode::OK, "{second}: {body}");
        assert!(body.contains("前の文"), "{second}: {body}");
        assert!(!body.contains("後の文"), "{second}: {body}");
        assert!(
            body.contains("repo-1a") && body.contains("repo-2a"),
            "{second}: {body}"
        );
    }
}

#[tokio::test]
async fn 問いに表の名が無い時も_続きのページの表が_1_ページ目と違えば_502() {
    for (name, second) in [("別の表", r#""table": "jobs","#), ("表の名が無い", "")] {
        let fake = pages(vec![
            (None, ok(two_rows(1, r#""table": "runs", "next": "p2","#))),
            (Some("p2"), ok(two_rows(2, second))),
        ])
        .await;
        let (status, headers, body) = send(&app(&fake, Config::default()), get(&ask())).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{name}: {body}");
        let (_, code) = refused(&headers, &body, "BadGateway");
        assert_eq!(code, "errors.source.mismatch", "{name}: {body}");
        assert!(!body.contains("repo-1a"), "{name}: {body}");
    }
}

#[tokio::test]
async fn ページが_1_つの答えは_values_を_2_度書いた本文でも_今までどおりそのまま返す() {
    // 同じ欄が 2 度あれば後ろの物を読む（`Frame::parse`）。継がない答えは、列を切り出さず、本文に手を入れない。
    let twice = two_rows(1, r#""values": [],"#);
    assert!(Frame::parse(&twice).is_ok());
    let fake = pages(vec![(None, ok(twice.clone()))]).await;
    let (status, headers, body) = send(&app(&fake, Config::default()), get(&ask())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, twice);
    // 継がない 1 ページの答えにも、heptascope が止めた header は付かない。
    assert_eq!(cut_header(&headers), None);
}

#[tokio::test]
async fn ページが_1_つの答えは_本文を流し終える前に_次の問いへ順を回す() {
    let fake = pages(vec![(None, ok(two_rows(1, "")))]).await;
    let router = app(&fake, Config::default());
    let first = router.clone().oneshot(get(&ask())).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    // 1 ページ（4 MiB まで）の答えは、今までどおり、本文を持たれていても次の問いが読める。
    let (status, _, body) = send(&router, get(&ask())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(asked(&fake).len(), 2);
    drop(first);
}

/// ページ 1 つに `delay` かかる 3 枚のページ（2 行ずつ）。
async fn slow_pages(delay: Duration) -> Fake {
    let slow = |body| Reply { delay, ..ok(body) };
    pages(vec![
        (None, slow(two_rows(1, r#""next": "p2","#))),
        (Some("p2"), slow(two_rows(2, r#""next": "p3","#))),
        (Some("p3"), slow(two_rows(3, ""))),
    ])
    .await
}

/// 同じ問いを 5 つ同時に聞いた答え（結ぶ見え方が、表ごとの問いを同時に出す形）。
async fn five(app: &Router) -> Vec<(StatusCode, String)> {
    let asks: Vec<_> = (0..5)
        .map(|_| {
            let app = app.clone();
            tokio::spawn(async move { send(&app, get(&ask())).await })
        })
        .collect();
    let mut out = Vec::new();
    for ask in asks {
        let (status, _, body) = ask.await.unwrap();
        out.push((status, body));
    }
    out
}

#[tokio::test]
async fn ページを辿る問いを_5_つ同時に聞いても_期限の内に順が回れば_どれも終わりまで読める() {
    // 1 つの問いに 0.3 秒（0.1 秒のページが 3 枚）。5 つを順に読んで 1.5 秒。期限は 15 秒（既定）。
    let fake = slow_pages(Duration::from_millis(100)).await;
    let app = app(&fake, Config::default());
    for (status, body) in five(&app).await {
        assert_eq!(status, StatusCode::OK, "{body}");
        let frame = Frame::parse(&body).unwrap();
        assert!(!frame.truncated, "{body}");
        assert_eq!(repos(&body).len(), 6, "{body}");
    }
    assert_eq!(asked(&fake).len(), 15);
}

#[tokio::test]
async fn ページを辿る問いを_5_つ同時に聞いて期限に収まらない時_後ろの問いは_読めたページまでか_503_で返る()
 {
    // 1 つの問いに 0.6 秒（0.2 秒のページが 3 枚）。5 つを順に読むと 3 秒で、期限の 1 秒に収まらない。
    let fake = slow_pages(Duration::from_millis(200)).await;
    let app = app(
        &fake,
        Config {
            source_budget: Duration::from_secs(1),
            ..Config::default()
        },
    );
    let (mut whole, mut cut, mut waited) = (0, 0, 0);
    for (status, body) in five(&app).await {
        match status {
            StatusCode::OK => {
                let frame = Frame::parse(&body).unwrap();
                if frame.truncated {
                    // 読めたページの境で切れ、続きの印を持つ。
                    assert_eq!(frame.truncated_by.as_deref(), Some("time"), "{body}");
                    assert!(frame.next.is_some(), "{body}");
                    assert!(matches!(repos(&body).len(), 2 | 4), "{body}");
                    cut += 1;
                } else {
                    assert_eq!(repos(&body).len(), 6, "{body}");
                    whole += 1;
                }
            }
            // 順が回る前か、順を受け取った間際に期限が来た問い（読めないのは、このデータソースだけ）。前の問いは自分の期限まで
            // 順を握るので、同じころに聞いた後ろの問いは、自分の期限の間際に順を受け取る（並んだ長さの方が長いので 502 でなく 503）。
            StatusCode::SERVICE_UNAVAILABLE => {
                let code: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(code["code"], "errors.source.waited", "{body}");
                waited += 1;
            }
            other => panic!("思わぬ答え {other}: {body}"),
        }
    }
    // 前の問いは終わりまで読め、後ろの問いは切れるか並んだまま期限が来る（途中のページを落として継ぐことは無い）。
    assert!(whole >= 1, "終わりまで読めた問いが無い");
    assert!(
        cut + waited >= 3,
        "whole {whole}・cut {cut}・waited {waited}"
    );
}

#[tokio::test]
async fn ページを辿る問いを_20_ms_ずつずらして_5_つ聞いて期限に収まらない時_後ろの問いは_502_でなく_503()
 {
    // ブラウザから届く問いは、同時でも ms ずつずれる。前の問いは自分の期限まで順を握るので、後ろの問いは自分の期限の
    // 20 ms ほど前に順を受け取り、1 ページ目（0.2 秒）を読む内に期限が来る。並んだ長さの方が長いので、データソースに聞けない
    // （502）でなく、順が回ってこなかった（503）。
    // 問いの間（20 ms）が 1 ページの遅さ（200 ms）より短いことに頼る（後ろの問いが読める長さは、ほぼ前の問いとの間）。間を広げない。
    let fake = slow_pages(Duration::from_millis(200)).await;
    let app = app(
        &fake,
        Config {
            source_budget: Duration::from_secs(1),
            ..Config::default()
        },
    );
    let mut asks = Vec::new();
    for _ in 0..5 {
        let app = app.clone();
        asks.push(tokio::spawn(async move { send(&app, get(&ask())).await }));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut out = Vec::new();
    for ask in asks {
        let (status, _, body) = ask.await.unwrap();
        out.push((status, body));
    }
    // 1 つ目は終わりまで、2 つ目は読めたページまで（期限の間際に 2 ページ目を読み終えるかで、2 行か 4 行）。
    assert_eq!(out[0].0, StatusCode::OK, "{}", out[0].1);
    assert!(!Frame::parse(&out[0].1).unwrap().truncated, "{}", out[0].1);
    assert_eq!(out[1].0, StatusCode::OK, "{}", out[1].1);
    assert!(Frame::parse(&out[1].1).unwrap().truncated, "{}", out[1].1);
    for (status, body) in &out[2..] {
        assert_eq!(*status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        let code: Value = serde_json::from_str(body).unwrap();
        assert_eq!(code["code"], "errors.source.waited", "{body}");
    }
}
