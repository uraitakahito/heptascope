//! 前のバージョンにあって、今は無いパスと、設定で替わらない CSP。
//! - 画面に渡す設定のパス `/api/config`（0.33 まで。値の解説はデータソースが数に添える）と `/api/four-keys` は、無いパス（404）。
//! - データソースを書いて起こしても、画面の CSP は替わらない（画面が読むのは heptascope 自身だけ）。
//!
//! 前の名の設定（`HEXASCOPE_…`）で起きないことは、`tests/server.rs` が見る。
mod common;

use axum::Router;
use axum::http::{StatusCode, header};
use common::{get, send};
use heptascope::config::Settings;

/// データソースを 1 つ書いた設定で、Router を組む。
fn app() -> Router {
    let settings = Settings::read(|name| {
        (name == "HEPTASCOPE_SOURCES").then(|| "spare=http://127.0.0.1:9".to_owned())
    })
    .unwrap();
    heptascope::app(&settings)
}

#[tokio::test]
async fn 前のバージョンの設定の道と_four_keys_の道は_無い() {
    for path in [
        "/api/config",
        "/api/four-keys?from=2026-11-01T00:00:00Z&to=2026-11-08T00:00:00Z",
    ] {
        let (status, _, body) = send(&app(), get(path)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }
}

#[tokio::test]
async fn 入口の_csp_は_データソースを書いても_外の_site_を許さない() {
    let (_, headers, _) = send(&app(), get("/")).await;
    assert_eq!(
        headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; \
         connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"
    );
}
