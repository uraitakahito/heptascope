//! 口の OpenAPI の docs（feature `openapi`）が、router と誤りの表と受け渡しの JSON Schema に合うか。
//! repo に置いた json と code が同じかは `ci/gen-openapi.sh --check` が見る。ここは、作る物の中身が code と合うかを見る。
#![cfg(feature = "openapi")]
// 試験の folder を、同期の道具で作って片付ける（clippy.toml の頭のとおり、試験の file の頭で断りを外す）。
#![allow(clippy::disallowed_methods)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use common::{get, send};
use heptascope::openapi::{PATHS, document, reasons};
use serde_json::Value;

fn operations(doc: &Value) -> impl Iterator<Item = (&String, &Value)> {
    doc["paths"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(path, item)| (path, &item["get"]))
}

#[test]
fn docs_の口は_載せると決めた口と同じ() {
    let doc = document();
    let got: BTreeSet<&str> = doc["paths"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(got, PATHS.into_iter().collect());
    for (path, item) in doc["paths"].as_object().unwrap() {
        let methods: Vec<&String> = item.as_object().unwrap().keys().collect();
        assert_eq!(methods, ["get"], "{path}");
    }
}

#[tokio::test]
async fn docs_の口は_どれも_router_が答える() {
    let dir = std::env::temp_dir().join(format!("heptascope-openapi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("heptascope-web.third-party.txt"), "x").unwrap();
    let app = common::app_with(heptascope::Config {
        licenses_dir: dir.clone(),
        ..heptascope::Config::default()
    });
    for path in PATHS {
        let path = match path {
            "/licenses/{name}" => "/licenses/heptascope-web.third-party.txt".to_owned(),
            // 引数の無い問いは 400 で答える（在る口なら 404 にならない）。
            other => other.to_owned(),
        };
        let (status, _, body) = send(&app, get(&path)).await;
        assert_ne!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }
    // 載せていない path は 404（上の確かめが、何でも答える router で通っていないこと）。
    let (status, _, _) = send(&app, get("/api/nothing")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(&dir);
}

/// docs の誤りの応答の例から、鍵ごとの（状態, 型の名）を集める。型の名は、その状態の header の enum に在るか見る。
fn documented(operation: &Value) -> BTreeMap<String, (u16, Vec<String>)> {
    let mut out = BTreeMap::new();
    for (status, response) in operation["responses"].as_object().unwrap() {
        let Some(examples) = response["content"]["application/json"]["examples"].as_object() else {
            continue;
        };
        let kinds: Vec<String> = response["headers"]["X-Amzn-Errortype"]["schema"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap().to_owned())
            .collect();
        for (key, example) in examples {
            assert_eq!(example["value"]["code"], key.as_str());
            out.insert(key.clone(), (status.parse().unwrap(), kinds.clone()));
        }
    }
    out
}

#[test]
fn 誤りの応答は_誤りの表と両向きで合う() {
    let doc = document();
    let table: BTreeMap<&str, (u16, &str, bool)> = reasons()
        .map(|(k, s, kind, write)| (k, (s, kind, write)))
        .collect();
    let mut seen = BTreeSet::new();
    for (path, operation) in operations(&doc) {
        for (key, (status, kinds)) in documented(operation) {
            let (want_status, want_kind, write) = table
                .get(key.as_str())
                .unwrap_or_else(|| panic!("{path}: 表に無い鍵 {key}"));
            assert!(!write, "{path}: {key} は GET・HEAD には返さない");
            assert_eq!(status, *want_status, "{path}: {key}");
            assert!(
                kinds.iter().any(|k| k == want_kind),
                "{path}: {key}: {kinds:?}"
            );
            // 型の名の並びに、同じ名は 2 度入らない。
            let unique: BTreeSet<_> = kinds.iter().collect();
            assert_eq!(unique.len(), kinds.len(), "{path}: {status}: {kinds:?}");
            seen.insert(key);
        }
    }
    // GET・HEAD でない問いにだけ返す誤りは、頭の説明に、状態と鍵と型の名で在る。
    let head = doc["info"]["description"].as_str().unwrap();
    for (key, (status, kind, write)) in &table {
        if *write {
            assert!(
                head.contains(&format!("- {status} `{key}`（`{kind}`）")),
                "{key}: {head}"
            );
            seen.insert((*key).to_owned());
        }
    }
    let all: BTreeSet<String> = table.keys().map(|k| (*k).to_owned()).collect();
    assert_eq!(seen, all, "表の鍵がみな docs に在る");
    // アクセス制御の層の誤りは、どの口にも在る。
    for (path, operation) in operations(&doc) {
        let got = documented(operation);
        for key in ["errors.host", "errors.tooSlow.seconds", "errors.tooLarge"] {
            assert!(got.contains_key(key), "{path}: {key}");
        }
    }
}

#[test]
fn 時間切れの例の長さは_パスごとの既定() {
    let doc = document();
    let seconds = |path: &str| {
        doc["paths"][path]["get"]["responses"]["503"]["content"]["application/json"]["examples"]
            ["errors.tooSlow.seconds"]["value"]["values"]["n"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(seconds("/api/frame"), heptascope::ROWS_TIMEOUT.as_secs());
    assert_eq!(
        seconds("/api/sources"),
        heptascope::REQUEST_TIMEOUT.as_secs()
    );
}

#[test]
fn frame_の本文の形は_受け渡しの_json_schema() {
    let doc = document();
    let mut schema: Value = serde_json::from_str(include_str!(
        "../../../docs/src/protocol/heptascope-1.schema.json"
    ))
    .unwrap();
    let schema = schema.as_object_mut().unwrap();
    schema.remove("$id");
    schema.remove("$schema");
    assert_eq!(
        doc["components"]["schemas"]["Frame"],
        Value::Object(schema.clone())
    );
    assert_eq!(
        doc["paths"]["/api/frame"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["$ref"],
        "#/components/schemas/Frame"
    );
}

#[test]
fn from_と_to_は要る引数() {
    let doc = document();
    let params = doc["paths"]["/api/frame"]["get"]["parameters"]
        .as_array()
        .unwrap();
    let required: BTreeMap<&str, bool> = params
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap(),
                p["required"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        required,
        BTreeMap::from([
            ("from", true),
            ("next", false),
            ("source", false),
            ("table", false),
            ("to", true),
        ])
    );
}

#[test]
fn api_のバージョンは_受け渡しの形のバージョン() {
    assert_eq!(document()["info"]["version"], "1");
}

#[test]
fn 口の_operation_id_は_本の_link_が指す名() {
    // 本のページは、口の節へ #operation/<id> で link を張る（docs/src の api-reference/index.md#operation/… と、前の api.html の送り）。
    let doc = document();
    let got: BTreeMap<&str, &str> = operations(&doc)
        .map(|(path, operation)| (path.as_str(), operation["operationId"].as_str().unwrap()))
        .collect();
    // tag が在ると、Redoc の anchor が #tag/<tag>/operation/<id> になる。
    for (path, operation) in operations(&doc) {
        assert!(operation.get("tags").is_none(), "{path}: {operation}");
    }
    assert_eq!(
        got,
        BTreeMap::from([
            ("/api/frame", "frame"),
            ("/api/sources", "sources"),
            ("/healthz", "healthz"),
            ("/licenses/{name}", "licenses"),
        ])
    );
}

#[test]
fn 口の_summary_に_markdown_の印を書かない() {
    // summary（handler の doc comment の 1 行目）は、Redoc が見出しと左の欄にそのまま出す（`…` の字が見える）。
    let doc = document();
    for (path, operation) in operations(&doc) {
        let summary = operation["summary"].as_str().unwrap();
        assert!(!summary.contains(['`', '*', '[']), "{path}: {summary}");
    }
}

#[test]
fn server_の書く答えの欄は_null_を許さない() {
    // server の書く答えの任意の欄は、値が無ければ欄ごと書かない（`skip_serializing_if`）ので、null は返さない。
    // 型に null を足すと、読み手が要らない null を扱うことになる。Frame は受け渡しの JSON Schema の写しなので外す。
    fn nulls(value: &Value, at: &str, found: &mut Vec<String>) {
        match value {
            Value::Object(object) => {
                // `"type": ["string", "null"]` の形と、`oneOf` の中の `"type": "null"` の形（`$ref` の欄）の両方を見る。
                let null = match object.get("type") {
                    Some(Value::Array(types)) => types.iter().any(|t| t == "null"),
                    Some(t) => t == "null",
                    None => false,
                };
                if null {
                    found.push(at.to_owned());
                }
                for (key, child) in object {
                    nulls(child, &format!("{at}/{key}"), found);
                }
            }
            Value::Array(items) => {
                for (i, child) in items.iter().enumerate() {
                    nulls(child, &format!("{at}[{i}]"), found);
                }
            }
            _ => {}
        }
    }
    let doc = document();
    let mut found = Vec::new();
    for (name, schema) in doc["components"]["schemas"].as_object().unwrap() {
        if name != "Frame" {
            nulls(schema, name, &mut found);
        }
    }
    assert!(found.is_empty(), "{found:?}");
}
