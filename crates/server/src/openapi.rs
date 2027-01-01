//! 口の OpenAPI の docs（feature `openapi` の時だけ。出す binary には入らない）。
//!
//! 口の path・引数・答えの型は、handler に付けた注（`utoipa::path`）と、答えを書き出す型（`ToSchema`）から作る。誤りの応答は、
//! 答えが使う誤りの表（[`crate::errors::REASONS`]）から作る。`/api/frame` の本文の形は、手で書いた受け渡しの JSON Schema
//! （`docs/src/protocol/heptascope-1.schema.json`。core の試験が code と突き合わせる）を `components.schemas.Frame` に写す。
//!
//! 書き出すのは `examples/openapi.rs`、repo に置いて食い違いを見るのは `ci/gen-openapi.sh`（`docs/api-reference/heptascope.openapi.json`）。
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use utoipa::OpenApi;
use utoipa::openapi::{
    ContentBuilder, HeaderBuilder, ObjectBuilder, OpenApi as Document, Ref, RefOr, Response,
    ResponseBuilder, Type, example::ExampleBuilder, path::Operation,
};

use crate::errors::{ErrorBody, REASONS, Reason, Scope, Values};

/// docs に載せる口の path（router が組む物のうち、画面の file のほか）。
pub const PATHS: [&str; 4] = [
    crate::HEALTHZ_PATH,
    crate::rows::PATH,
    crate::sources::PATH,
    crate::licenses::PATH,
];

/// 受け渡しの frame の JSON Schema（手で書いた物）。
const FRAME_SCHEMA: &str = include_str!("../../../docs/src/protocol/heptascope-1.schema.json");

#[derive(OpenApi)]
#[openapi(
    info(
        title = "heptascope",
        // API のバージョン（受け渡しの形 `heptascope/1` に合わせる）。heptascope のバージョン（Cargo のバージョン）とは結ばない（バージョンを上げても docs の json は替わらない）。
        // 受け渡しの形を `heptascope/2` にする時に、一緒に替える。
        version = "1",
        description = "heptascope の server の口。\n\n",
        license(name = "MIT", identifier = "MIT"),
    ),
    paths(
        crate::healthz,
        crate::rows::frame,
        crate::sources::list,
        crate::licenses::serve,
    ),
    components(schemas(ErrorBody, Values)),
    modifiers(&Untagged, &Errors, &LicenseNames),
)]
struct Doc;

/// 口に tag を付けない（utoipa は、注の無い口に handler の module の path（`crate::rows` など）を tag として付ける）。口は 4 つなので
/// 分けずに並べ、Redoc の口の anchor を `#operation/<operationId>` にする（本の link が、この形で指す）。
struct Untagged;

impl utoipa::Modify for Untagged {
    fn modify(&self, openapi: &mut Document) {
        for item in openapi.paths.paths.values_mut() {
            if let Some(operation) = item.get.as_mut() {
                operation.tags = None;
            }
        }
    }
}

/// 誤りの応答を、誤りの表から足す: どの口にもアクセス制御の層の誤り、`/api/frame` には中継の誤り。状態ごとに 1 つの応答にまとめ、
/// 型の名（header `X-Amzn-Errortype`）と、鍵ごとの例を書く。`GET`・`HEAD` でない問いにだけ返す誤り（[`Scope::Write`]）は、
/// 口（どれも `GET`）の応答に載せず、頭の説明（`info.description`）に書く。
struct Errors;

impl utoipa::Modify for Errors {
    fn modify(&self, openapi: &mut Document) {
        for (path, item) in &mut openapi.paths.paths {
            let Some(operation) = item.get.as_mut() else {
                continue;
            };
            let scopes: &[Scope] = if path == crate::rows::PATH {
                &[Scope::Guard, Scope::Frame]
            } else {
                &[Scope::Guard]
            };
            add_errors(path, operation, scopes);
        }
        let lines: Vec<String> = REASONS
            .iter()
            .filter(|r| r.scope == Scope::Write)
            .map(|r| format!("- {} {}", r.status.as_u16(), reason_line(r)))
            .collect();
        let head = openapi.info.description.get_or_insert_default();
        head.push_str(&format!(
            "どの口も `GET` と `HEAD` だけを受ける。ほかの method の問いは、どの口でも次の誤りで断る\
             （header `Origin` があれば 403、無ければ 405。本文の形は `ErrorBody`）:\n\n{}\n",
            lines.join("\n")
        ));
    }
}

fn add_errors(path: &str, operation: &mut Operation, scopes: &[Scope]) {
    let mut by_status: BTreeMap<u16, Vec<&Reason>> = BTreeMap::new();
    for reason in REASONS.iter().filter(|r| scopes.contains(&r.scope)) {
        by_status
            .entry(reason.status.as_u16())
            .or_default()
            .push(reason);
    }
    for (status, reasons) in by_status {
        operation
            .responses
            .responses
            .insert(status.to_string(), RefOr::T(error_response(path, &reasons)));
    }
}

fn error_response(path: &str, reasons: &[&Reason]) -> Response {
    let kinds: Vec<&str> = reasons
        .iter()
        .map(|r| r.kind)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let lines: Vec<String> = reasons
        .iter()
        .map(|r| format!("- {}", reason_line(r)))
        .collect();
    let content = ContentBuilder::new()
        .schema(Some(Ref::from_schema_name("ErrorBody")))
        .examples_from_iter(reasons.iter().map(|reason| {
            (
                reason.key,
                ExampleBuilder::new()
                    .summary(reason.key)
                    .value(Some(example(path, reason)))
                    .build(),
            )
        }));
    ResponseBuilder::new()
        .description(format!("誤り。\n\n{}", lines.join("\n")))
        .header(
            "X-Amzn-Errortype",
            HeaderBuilder::new()
                .schema(Some(
                    ObjectBuilder::new()
                        .schema_type(Type::String)
                        .enum_values(Some(kinds)),
                ))
                .description(Some("型の名"))
                .build(),
        )
        .content("application/json", content.build())
        .build()
}

/// 説明の 1 行（鍵・型の名・字）。
fn reason_line(r: &Reason) -> String {
    format!("`{}`（`{}`）: {}", r.code_line(), r.kind, r.ja)
}

impl Reason {
    /// 鍵（docs の字。差し込む数のある鍵は、そう分かるように）。
    fn code_line(&self) -> String {
        if self.ja.contains("{{n}}") {
            format!("{}` + `values.n", self.key)
        } else {
            self.key.to_owned()
        }
    }
}

/// 誤りの答えの例（差し込む数は、今の設定の既定から）。
fn example(path: &str, reason: &Reason) -> Value {
    let n = example_n(path, reason);
    let message = match n {
        Some(n) => reason.ja.replace("{{n}}", &n.to_string()),
        None => reason.ja.to_owned(),
    };
    let values = match n {
        Some(n) => json!({ "n": n }),
        None => json!({}),
    };
    json!({ "code": reason.key, "message": message, "values": values })
}

fn example_n(path: &str, reason: &Reason) -> Option<u64> {
    use crate::errors as e;
    const MIB: usize = 1024 * 1024;
    // 時間切れの長さは、パスごと（guard の Timeouts）。
    let timeout = if path == crate::rows::PATH {
        crate::ROWS_TIMEOUT
    } else {
        crate::REQUEST_TIMEOUT
    };
    let n = [
        (&e::TOO_SLOW_SECONDS, timeout.as_secs()),
        (&e::TOO_SLOW_MS, 1_500),
        (&e::TOO_LARGE, (crate::BODY_LIMIT / MIB) as u64),
        (&e::ROWS_TOO_LONG, crate::MAX_RANGE_DAYS.unsigned_abs()),
        (&e::SOURCE_REFUSED, 422),
        (&e::SOURCE_TOO_LARGE, (crate::SOURCE_MAX_BYTES / MIB) as u64),
    ];
    n.into_iter()
        .find(|(r, _)| r.key == reason.key)
        .map(|(_, n)| n)
}

/// `/licenses/{name}` の名を、返す file の名に閉じる。
struct LicenseNames;

impl utoipa::Modify for LicenseNames {
    fn modify(&self, openapi: &mut Document) {
        let Some(operation) = openapi
            .paths
            .paths
            .get_mut(crate::licenses::PATH)
            .and_then(|item| item.get.as_mut())
        else {
            return;
        };
        for parameter in operation.parameters.iter_mut().flatten() {
            let RefOr::T(parameter) = parameter else {
                continue;
            };
            if parameter.name == "name" {
                parameter.schema = Some(RefOr::T(
                    ObjectBuilder::new()
                        .schema_type(Type::String)
                        .enum_values(Some(crate::licenses::names()))
                        .into(),
                ));
            }
        }
    }
}

/// OpenAPI の docs（JSON の値）。`/api/frame` の 200 の本文の形に、受け渡しの JSON Schema を写して指す。
pub fn document() -> Value {
    let mut doc = serde_json::to_value(Doc::openapi()).expect("OpenAPI を JSON にできる");
    let mut frame: Value =
        serde_json::from_str(FRAME_SCHEMA).expect("受け渡しの JSON Schema が JSON");
    if let Some(frame) = frame.as_object_mut() {
        // 写した先では、元の置き場の印（`$id`）とバージョンの印（`$schema`）は要らない（OpenAPI 3.1 の schema は 2020-12 の方言）。
        frame.remove("$id");
        frame.remove("$schema");
    }
    doc["components"]["schemas"]["Frame"] = frame;
    doc["paths"][crate::rows::PATH]["get"]["responses"]["200"]["content"]["application/json"]["schema"] =
        json!({ "$ref": "#/components/schemas/Frame" });
    doc
}

/// repo に置く字（2 つの空白で字下げし、改行で終える）。
pub fn json() -> String {
    let mut text = serde_json::to_string_pretty(&document()).expect("JSON の値を字にできる");
    text.push('\n');
    text
}

/// 誤りの表（鍵・状態・型の名）。試験が docs と照らす。
pub fn reasons() -> impl Iterator<Item = (&'static str, u16, &'static str, bool)> {
    REASONS
        .iter()
        .map(|r| (r.key, r.status.as_u16(), r.kind, r.scope == Scope::Write))
}
