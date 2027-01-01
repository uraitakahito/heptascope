//! 答えの本文の字そのもの（欄の順・省いた欄・空の `values` まで）。
//!
//! ほかの試験は本文を `serde_json::Value` に読んで欄を比べるので、欄の順の替わりを見ない。`/healthz`・`/api/sources`・誤りの本文は、
//! 型（struct）から書き出し、同じ型から OpenAPI の docs も作る（`ci/gen-openapi.sh`）。型にした時に答えの字が替わらないことを、ここで残して見る。
//! 欄は字の順に並ぶ（前は `serde_json::json!` の object で、字の順に並んでいた）。
mod common;

use axum::Router;
use axum::http::{StatusCode, header};
use axum::routing::get as route;
use common::{Fake, app, get, json, send};
use heptascope::Config;
use heptascope::config::Settings;
use serde_json::Value;

/// いちばん小さい frame（本の「データソースを作る」の例）。
const MINIMAL: &str = include_str!("../../../docs/src/protocol/example-minimal.json");

#[tokio::test]
async fn healthz_の本文は_欄を字の順に並べる() {
    let (status, _, body) = send(&app(), get("/healthz")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 時刻・バージョン・画面の種類は build と時で替わるので、読んだ値を差し込んで比べる（job web では built、ほかは placeholder）。
    let json: Value = serde_json::from_str(&body).unwrap();
    let now = json["now"].as_str().unwrap();
    let web = json["web"].as_str().unwrap();
    assert_eq!(
        body,
        format!(
            r#"{{"now":"{now}","status":"ok","version":"{}","web":"{web}"}}"#,
            env!("CARGO_PKG_VERSION")
        )
    );
}

/// 手がかりの `tables` で表の一覧（見せる名の在る表と無い表）を述べる frame。
fn tabled() -> axum::response::Response {
    let mut frame: Value = serde_json::from_str(MINIMAL).unwrap();
    frame["hints"] = serde_json::json!({"tables": [
        {"name": "runs", "label": {"ja": "回", "en": "Runs"}},
        {"name": "jobs"},
    ]});
    json(StatusCode::OK, &frame.to_string())
}

#[tokio::test]
async fn sources_の本文は_欄を字の順に並べ_無い欄は書かない() {
    let fake = Fake::start(Router::new().route("/frames/ci", route(|| async { tabled() }))).await;
    let sources = format!("ci-runs={}/frames/ci,b2=http://127.0.0.1:9", fake.url());
    let settings = Settings::read(|name| match name {
        "HEPTASCOPE_SOURCES" => Some(sources.clone()),
        // 前の名は、書いた順でなく字の順に並ぶ。
        "HEPTASCOPE_SOURCE_ALIASES" => Some("old-z=ci-runs,old-a=b2".to_owned()),
        // 既定のデータソースは、設定した時だけ書く欄（書かない時は、sources.rs の試験が見る）。
        "HEPTASCOPE_DEFAULT_SOURCE" => Some("ci-runs".to_owned()),
        _ => None,
    })
    .unwrap();
    let app = heptascope::app_with(&settings, Config::default());
    let (status, _, body) = send(
        &app,
        get("/api/frame?source=ci-runs&from=2026-12-01T00:00:00Z&to=2026-12-08T00:00:00Z"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = send(&app, get("/api/sources")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        concat!(
            r#"{"aliases":{"old-a":"b2","old-z":"ci-runs"},"default":"ci-runs","sources":["#,
            r#"{"kind":"external","name":"ci-runs","#,
            r#""tables":[{"label":{"en":"Runs","ja":"回"},"name":"runs"},{"name":"jobs"}],"#,
            r#""title":{"en":"CI runs","ja":"CI の回"}},"#,
            r#"{"kind":"external","name":"b2"}]}"#
        )
    );
}

#[tokio::test]
async fn 誤りの本文は_code_message_values_の順で_数の無い_values_は空の_object() {
    let (status, headers, body) = send(&app(), get("/api/frame")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        headers.get("x-amzn-errortype").unwrap(),
        "ValidationException"
    );
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );
    assert_eq!(
        body,
        r#"{"code":"errors.rows.missing","message":"from と to がどちらも要る（RFC 3339 の時刻）","values":{}}"#
    );
    let (status, _, body) = send(
        &app(),
        get("/api/frame?from=2025-01-01T00:00:00Z&to=2026-12-01T00:00:00Z"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body,
        r#"{"code":"errors.rows.tooLong","message":"期間は 366 日まで","values":{"n":366}}"#
    );
}
