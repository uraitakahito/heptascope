//! 前の版にあって、今は無いパスと設定。
//! - 画面に渡す設定のパス `/api/config`（0.33 まで。値の解説はデータソースが数に添える）と `/api/four-keys` は、無いパス（404）。
//! - 前の版が読んだ設定を書いて起こしても、画面の CSP は替わらない（画面が読むのは hexascope 自身だけ）。
mod common;

use axum::Router;
use axum::http::{StatusCode, header};
use common::{get, send};
use hexascope::config::Settings;

/// データソース 1 つと、前の版が読み、今は読まない設定。
const OLD: [(&str, &str); 4] = [
    ("HEXASCOPE_SOURCES", "spare=http://127.0.0.1:9"),
    ("HEXASCOPE_FOUR_KEYS_URL", "http://127.0.0.1:1"),
    ("HEXASCOPE_CALLBOARD_LINK_URL", "http://callboard.box:8080"),
    (
        "HEXASCOPE_AGENT_DOCS_URL",
        "https://docs.example/notes.json",
    ),
];

/// 環境変数の代わりの [`OLD`] から設定を読み、Router を組む。
fn app() -> Router {
    let settings = Settings::read(|name| {
        OLD.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| (*v).to_owned())
    })
    .unwrap();
    hexascope::app(&settings)
}

#[tokio::test]
async fn 前の版の設定の道と_four_keys_の道は_無い() {
    for path in [
        "/api/config",
        "/api/four-keys?from=2026-11-01T00:00:00Z&to=2026-11-08T00:00:00Z",
    ] {
        let (status, _, body) = send(&app(), get(path)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }
}

#[tokio::test]
async fn 入口の_csp_は_前の版の設定があっても_外の_site_を許さない() {
    let (_, headers, _) = send(&app(), get("/")).await;
    assert_eq!(
        headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; \
         connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"
    );
}
