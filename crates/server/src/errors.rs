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
    /// アクセス制御の層が、`GET`・`HEAD` でない問いにだけ返す物。どのパスでも出る。
    Write,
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

/// 誤りの定数と、誤りの表 [`REASONS`] を、1 つの並びから作る（定数を足せば、表にも入る）。
macro_rules! reasons {
    ($($name:ident: $key:literal, $status:ident, $kind:literal, $scope:ident, $ja:literal;)*) => {
        $(
            pub const $name: Reason = Reason {
                key: $key,
                status: StatusCode::$status,
                kind: $kind,
                ja: $ja,
                scope: Scope::$scope,
            };
        )*
        /// 誤りの表。答えが使う誤りは、みなここに在る（OpenAPI の docs は、この表から誤りの応答を作る）。
        #[cfg(any(test, feature = "openapi"))]
        pub const REASONS: &[&Reason] = &[$(&$name),*];
    };
}

// アクセス制御の層の鍵と字は、callboard の同じ鍵の字と同じ。`errors.method` と、中継のパスの鍵（`errors.rows.…`・`errors.source.…`）は
// heptascope の物。
reasons! {
    HOST: "errors.host", FORBIDDEN, "Forbidden", Guard,
        "Host は 127.0.0.1 か localhost だけを受ける";
    ORIGIN: "errors.origin", FORBIDDEN, "Forbidden", Write,
        "browser の中のページからは書けない";
    METHOD: "errors.method", METHOD_NOT_ALLOWED, "MethodNotAllowed", Write,
        "GET と HEAD だけを受ける";
    TOO_SLOW_SECONDS: "errors.tooSlow.seconds", SERVICE_UNAVAILABLE, "Unavailable", Guard,
        "時間がかかりすぎた（{{n}} 秒）。少し待ってから送り直す";
    TOO_SLOW_MS: "errors.tooSlow.ms", SERVICE_UNAVAILABLE, "Unavailable", Guard,
        "時間がかかりすぎた（{{n}} ms）。少し待ってから送り直す";
    TOO_LARGE: "errors.tooLarge", PAYLOAD_TOO_LARGE, "PayloadTooLarge", Guard,
        "本文は {{n}} MiB まで";
    UNREADABLE_BODY: "errors.unreadableBody", BAD_REQUEST, "SerializationException", Guard,
        "本文を読めない";
    ROWS_MISSING: "errors.rows.missing", BAD_REQUEST, "ValidationException", Frame,
        "from と to がどちらも要る（RFC 3339 の時刻）";
    ROWS_TIME: "errors.rows.time", BAD_REQUEST, "ValidationException", Frame,
        "from と to は RFC 3339 の時刻（2026-11-28T00:00:00Z の形）";
    ROWS_TOO_LONG: "errors.rows.tooLong", BAD_REQUEST, "ValidationException", Frame,
        "期間は {{n}} 日まで";
    ROWS_SOURCE: "errors.rows.source", BAD_REQUEST, "ValidationException", Frame,
        "source が要る（既定のデータソースを設定していない）";
    SOURCE_TABLE: "errors.source.table", BAD_REQUEST, "ValidationException", Frame,
        "table は 英小文字・数字・- だけで、英小文字か数字で始まる名";
    SOURCE_UNKNOWN: "errors.source.unknown", NOT_FOUND, "NotFound", Frame,
        "知らないデータソースの名";
    SOURCE_UPSTREAM: "errors.source.upstream", BAD_GATEWAY, "BadGateway", Frame,
        "データソースに聞けない";
    SOURCE_REFUSED: "errors.source.refused", BAD_GATEWAY, "BadGateway", Frame,
        "データソースが問いを断った（{{n}}）";
    SOURCE_TOO_LARGE: "errors.source.tooLarge", BAD_GATEWAY, "BadGateway", Frame,
        "データソースの答えが {{n}} MiB を超えた";
    SOURCE_INVALID: "errors.source.invalid", BAD_GATEWAY, "BadGateway", Frame,
        "データソースの答えが受け渡しの形（heptascope/1）でない";
    SOURCE_TYPE: "errors.source.type", BAD_GATEWAY, "BadGateway", Frame,
        "データソースの答えの型が application/json でない";
    SOURCE_MISMATCH: "errors.source.mismatch", BAD_GATEWAY, "BadGateway", Frame,
        "データソースの答えが問いと合わない（データソースの名・期間・表のどれか）";
    SOURCE_BUSY: "errors.source.busy", SERVICE_UNAVAILABLE, "Unavailable", Frame,
        "データソースを読む問いが並びすぎている。少し待ってから送り直す";
    SOURCE_WAITED: "errors.source.waited", SERVICE_UNAVAILABLE, "Unavailable", Frame,
        "データソースを読む順が、期限までに回ってこなかったか、回ったのが期限の間際だった。少し待ってから送り直す";
}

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
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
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
