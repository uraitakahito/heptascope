//! 画面でない答えの誤りの形と、誤りの表（[`REASONS`]）。
//!
//! 誤りは、鍵（`code`）ごとに、状態・型の名（`kind`）・日本語の字・出るパスが 1 つに決まる。返す答え（[`reply`]）も、
//! OpenAPI の docs の誤りの応答（feature `openapi` の `openapi.rs`）も、この表から引く（docs と答えがずれないため）。
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

/// 誤りが出るパス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// アクセス制御の層（[`crate::guard`]）。どのパスでも出る。
    Guard,
    /// データソースを読むパス（`/api/frame`）。
    Frame,
}

/// 誤り 1 つ。
#[derive(Debug, PartialEq, Eq)]
pub struct Reason {
    /// 字の鍵（答えの `code`）。
    pub key: &'static str,
    pub status: StatusCode,
    /// 型の名（header `X-Amzn-Errortype`）。
    pub kind: &'static str,
    /// 日本語の字（答えの `message`）。`{{n}}` に、差し込む数が入る。
    pub ja: &'static str,
    pub scope: Scope,
}

const fn reason(
    key: &'static str,
    status: StatusCode,
    kind: &'static str,
    ja: &'static str,
    scope: Scope,
) -> Reason {
    Reason {
        key,
        status,
        kind,
        ja,
        scope,
    }
}

// アクセス制御の層の鍵と字は、callboard の同じ鍵の字と同じ。`errors.method` と、中継のパスの鍵（`errors.rows.…`・`errors.source.…`）は
// heptascope の物。
pub const HOST: Reason = reason(
    "errors.host",
    StatusCode::FORBIDDEN,
    "Forbidden",
    "Host は 127.0.0.1 か localhost だけを受ける",
    Scope::Guard,
);
pub const ORIGIN: Reason = reason(
    "errors.origin",
    StatusCode::FORBIDDEN,
    "Forbidden",
    "browser の中のページからは書けない",
    Scope::Guard,
);
pub const METHOD: Reason = reason(
    "errors.method",
    StatusCode::METHOD_NOT_ALLOWED,
    "MethodNotAllowed",
    "GET と HEAD だけを受ける",
    Scope::Guard,
);
pub const TOO_SLOW_SECONDS: Reason = reason(
    "errors.tooSlow.seconds",
    StatusCode::SERVICE_UNAVAILABLE,
    "Unavailable",
    "時間がかかりすぎた（{{n}} 秒）。少し待ってから送り直す",
    Scope::Guard,
);
pub const TOO_SLOW_MS: Reason = reason(
    "errors.tooSlow.ms",
    StatusCode::SERVICE_UNAVAILABLE,
    "Unavailable",
    "時間がかかりすぎた（{{n}} ms）。少し待ってから送り直す",
    Scope::Guard,
);
pub const TOO_LARGE: Reason = reason(
    "errors.tooLarge",
    StatusCode::PAYLOAD_TOO_LARGE,
    "PayloadTooLarge",
    "本文は {{n}} MiB まで",
    Scope::Guard,
);
pub const UNREADABLE_BODY: Reason = reason(
    "errors.unreadableBody",
    StatusCode::BAD_REQUEST,
    "SerializationException",
    "本文を読めない",
    Scope::Guard,
);
pub const ROWS_MISSING: Reason = reason(
    "errors.rows.missing",
    StatusCode::BAD_REQUEST,
    "ValidationException",
    "from と to がどちらも要る（RFC 3339 の時刻）",
    Scope::Frame,
);
pub const ROWS_TIME: Reason = reason(
    "errors.rows.time",
    StatusCode::BAD_REQUEST,
    "ValidationException",
    "from と to は RFC 3339 の時刻（2026-11-28T00:00:00Z の形）",
    Scope::Frame,
);
pub const ROWS_TOO_LONG: Reason = reason(
    "errors.rows.tooLong",
    StatusCode::BAD_REQUEST,
    "ValidationException",
    "期間は {{n}} 日まで",
    Scope::Frame,
);
pub const SOURCE_TABLE: Reason = reason(
    "errors.source.table",
    StatusCode::BAD_REQUEST,
    "ValidationException",
    "table は 英小文字・数字・- だけで、英小文字か数字で始まる名",
    Scope::Frame,
);
pub const SOURCE_UNKNOWN: Reason = reason(
    "errors.source.unknown",
    StatusCode::NOT_FOUND,
    "NotFound",
    "知らないデータソースの名",
    Scope::Frame,
);
pub const SOURCE_UPSTREAM: Reason = reason(
    "errors.source.upstream",
    StatusCode::BAD_GATEWAY,
    "BadGateway",
    "データソースに聞けない",
    Scope::Frame,
);
pub const SOURCE_REFUSED: Reason = reason(
    "errors.source.refused",
    StatusCode::BAD_GATEWAY,
    "BadGateway",
    "データソースが問いを断った（{{n}}）",
    Scope::Frame,
);
pub const SOURCE_TOO_LARGE: Reason = reason(
    "errors.source.tooLarge",
    StatusCode::BAD_GATEWAY,
    "BadGateway",
    "データソースの答えが {{n}} MiB を超えた",
    Scope::Frame,
);
pub const SOURCE_INVALID: Reason = reason(
    "errors.source.invalid",
    StatusCode::BAD_GATEWAY,
    "BadGateway",
    "データソースの答えが受け渡しの形（heptascope/1）でない",
    Scope::Frame,
);
pub const SOURCE_TYPE: Reason = reason(
    "errors.source.type",
    StatusCode::BAD_GATEWAY,
    "BadGateway",
    "データソースの答えの型が application/json でない",
    Scope::Frame,
);
pub const SOURCE_MISMATCH: Reason = reason(
    "errors.source.mismatch",
    StatusCode::BAD_GATEWAY,
    "BadGateway",
    "データソースの答えが問いと合わない（データソースの名・期間・表のどれか）",
    Scope::Frame,
);
pub const SOURCE_BUSY: Reason = reason(
    "errors.source.busy",
    StatusCode::SERVICE_UNAVAILABLE,
    "Unavailable",
    "データソースを読む問いが並びすぎている。少し待ってから送り直す",
    Scope::Frame,
);
pub const SOURCE_WAITED: Reason = reason(
    "errors.source.waited",
    StatusCode::SERVICE_UNAVAILABLE,
    "Unavailable",
    "データソースを読む順が、期限までに回ってこなかったか、回ったのが期限の間際だった。少し待ってから送り直す",
    Scope::Frame,
);

#[cfg(any(test, feature = "openapi"))]
/// 誤りの表。答えが使う誤りは、みなここに在る（OpenAPI の docs は、この表から誤りの応答を作る）。
pub const REASONS: [&Reason; 20] = [
    &HOST,
    &ORIGIN,
    &METHOD,
    &TOO_SLOW_SECONDS,
    &TOO_SLOW_MS,
    &TOO_LARGE,
    &UNREADABLE_BODY,
    &ROWS_MISSING,
    &ROWS_TIME,
    &ROWS_TOO_LONG,
    &SOURCE_TABLE,
    &SOURCE_UNKNOWN,
    &SOURCE_UPSTREAM,
    &SOURCE_REFUSED,
    &SOURCE_TOO_LARGE,
    &SOURCE_INVALID,
    &SOURCE_TYPE,
    &SOURCE_MISMATCH,
    &SOURCE_BUSY,
    &SOURCE_WAITED,
];

/// 断る訳の字（誤りと、差し込む数）。日本語の字は、誤りの字（[`Reason::ja`]）の `{{n}}` に数を入れた物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    reason: &'static Reason,
    n: Option<u64>,
}

impl Text {
    pub const fn new(reason: &'static Reason) -> Self {
        Self { reason, n: None }
    }

    /// 字の `{{n}}` に入れる数を付ける。
    pub const fn with_n(mut self, n: u64) -> Self {
        self.n = Some(n);
        self
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = self.reason.ja;
        match self.n {
            Some(n) => f.write_str(&text.replace("{{n}}", &n.to_string())),
            None => f.write_str(text),
        }
    }
}

/// 誤りの答えの本文（restJson1 の形）。欄は字の順に並べる（答えの字を、前の `serde_json::json!` の object の時と変えないため）。
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ErrorBody {
    /// 字の鍵（`errors.rows.missing` など）。画面は、この鍵で自分の言語の字を引く。
    pub code: &'static str,
    /// 日本語の字。
    pub message: String,
    /// 字に差し込む値（無ければ空の object）。
    pub values: Values,
}

/// 字に差し込む値。
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Values {
    /// 字の `{{n}}` に入る数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<u64>,
}

/// アクセス制御の層と、データソースを読むパス（`/api/frame`）が返す誤りの答え。restJson1 の形にする:
/// header `X-Amzn-Errortype` に型の名（`kind`）、本文は JSON の `{"code":…,"message":…,"values":{…}}`。
/// `message` は日本語の字、`code` はその字の鍵、`values` は差し込む値。状態と型の名は、誤りの表で鍵ごとに決まる。
pub fn reply(message: &Text) -> Response {
    let body = ErrorBody {
        code: message.reason.key,
        message: message.to_string(),
        values: Values { n: message.n },
    };
    (
        message.reason.status,
        [
            (header::CONTENT_TYPE, "application/json"),
            (
                HeaderName::from_static("x-amzn-errortype"),
                message.reason.kind,
            ),
        ],
        serde_json::to_string(&body).unwrap_or_default(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 誤りの表の鍵は_1_つずつ() {
        let mut keys: Vec<_> = REASONS.iter().map(|r| r.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), REASONS.len());
    }
}
