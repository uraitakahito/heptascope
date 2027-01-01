//! `GET /api/frame?from=<RFC 3339>&to=<RFC 3339>[&source=<名>][&table=<表>]`: データソース（設定 `HEPTASCOPE_SOURCES`）が返す
//! 受け渡しの frame（`heptascope/1`）を、画面に中継するパスの入口。
//!
//! - 引数 `source` が在ればその名、無ければ既定のデータソース（設定 `HEPTASCOPE_DEFAULT_SOURCE` を書いた時だけ。無ければ 400
//!   `errors.rows.source`）の中継（`sources.rs`）に渡す。知らない名は 404。`table`・`next` は、そのままデータソースに渡す。
//! - ここに在るのは、引数の形（[`Params`]）・期間の確かめ（[`window`]）・読む順の並び（[`Queue`]）・JSON の答えの形（[`json`]）。
//!   データソースに聞く所・ページを辿る所・上限は `sources.rs`。
//! - 何も覚えない（控えも cache も持たない）。
use std::sync::Arc;

use axum::body::Body;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

use crate::Config;
use crate::config::Settings;
use crate::errors::{self, Text, reply};
use crate::sources::Sources;

/// frame のパス。
pub(crate) const PATH: &str = "/api/frame";

/// 1 度に聞ける期間の上限（日）。うるう年の 1 年。越える問いは 400。
pub const MAX_RANGE_DAYS: i64 = 366;

/// 読む順を待つのを、断った訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// 並びが一杯。
    Busy,
    /// 期限までに、順が回ってこなかった。
    Waited,
}

/// データソースを読む順（1 度に 1 つ。データソースみなで 1 つ。`sources.rs`）と、その並び。
#[derive(Debug)]
pub(crate) struct Queue {
    /// 読んでいる 1 つと、並んで待つ物の枠。
    slots: Arc<Semaphore>,
    /// 読む順（1 つだけ。待つ物は、並んだ順に通る）。
    gate: Arc<Semaphore>,
}

/// 読む順が来た印。落とすと、次の問いに順が回る（並びを借りないので、答えの本文に持たせて、流し終えるまで握れる）。
#[derive(Debug)]
pub(crate) struct Turn {
    _slot: OwnedSemaphorePermit,
    _gate: OwnedSemaphorePermit,
}

impl Queue {
    /// 読むのは 1 度に 1 つ。`waiting` 個まで並んで待てる。
    pub(crate) fn new(waiting: usize) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(1 + waiting)),
            gate: Arc::new(Semaphore::new(1)),
        }
    }

    /// 読む順を待つ。並びが一杯なら、待たずに断る。`deadline` までに順が来なければ、断る。
    /// 待っている間に問いが捨てられれば（送り手が切った・時間切れ）、枠は空く。
    pub(crate) async fn enter(&self, deadline: Instant) -> Result<Turn, Refusal> {
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Refusal::Busy)?;
        match tokio::time::timeout_at(deadline, self.gate.clone().acquire_owned()).await {
            Ok(Ok(gate)) => Ok(Turn {
                _slot: slot,
                _gate: gate,
            }),
            // 期限が来た（閉じた semaphore の誤りは、閉じないので起きない）。
            _ => Err(Refusal::Waited),
        }
    }
}

/// frame のパスが持つ物。
#[derive(Debug)]
pub(crate) struct Relay {
    /// 既定のデータソース（`source` の無い問いが読む物）の名（設定 `HEPTASCOPE_DEFAULT_SOURCE`。書いた時だけ）。
    default: Option<String>,
    /// データソース（設定 `HEPTASCOPE_SOURCES`）。問いを中継する。
    pub(crate) sources: Sources,
}

impl Relay {
    pub(crate) fn new(settings: &Settings, config: &Config) -> Self {
        Self {
            default: settings.default_source.clone(),
            sources: Sources::new(settings, config),
        }
    }
}

/// 引数。`source` が無ければ既定のデータソース（既定が無ければ 400 `errors.rows.source`）。`table`・`next` は、データソースにそのまま渡す。
/// `from`・`to` は要るが、型は `Option` のまま（無い時に、決まった字の 400 `errors.rows.missing` で返すため）。
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::IntoParams))]
#[cfg_attr(feature = "openapi", into_params(parameter_in = Query))]
pub(crate) struct Params {
    /// 期間の始め（含む。RFC 3339 の時刻。`+` は `%2B` と書く）。
    #[cfg_attr(feature = "openapi", param(required = true, value_type = String, format = DateTime, example = "2026-12-01T00:00:00Z"))]
    from: Option<String>,
    /// 期間の終わり（含まない。RFC 3339 の時刻）。`to - from` は 366 日まで。
    #[cfg_attr(feature = "openapi", param(required = true, value_type = String, format = DateTime, example = "2026-12-08T00:00:00Z"))]
    to: Option<String>,
    /// データソースの名（`/api/sources` の `name`）。無ければ既定のデータソース（設定した時だけ。既定も無ければ 400 `errors.rows.source`）。
    source: Option<String>,
    /// 表の名（英小文字・数字・`-` だけで、英小文字か数字で始まる）。データソースにそのまま渡す。無ければデータソースの既定の表。
    #[cfg_attr(feature = "openapi", param(pattern = "^[a-z0-9][a-z0-9-]*$"))]
    pub(crate) table: Option<String>,
    /// ページの印（データソースが前の答えの `next` に書いた字）。データソースにそのまま渡す。ふつうは画面が書かない（heptascope が辿る）。
    pub(crate) next: Option<String>,
}

/// 引数の時刻を読み、UTC のミリ秒にそろえる。読めない字・UTC に直せない時刻・RFC 3339 の字にできない年（0 より前・9999 より後）は `None`。
///
/// - 読めた時刻でも、UTC に直すと時刻の型の端を越える物が在る（`9999-12-31T23:00:00-05:00`）。そのまま直すと panic するので、
///   ここで確かめて断る（release の binary は panic で process ごと落ちる）。
/// - ミリ秒より下は切る。データソースに送る字と、答えの期間を比べる時刻を、同じ細かさにそろえる。
pub(crate) fn settle(text: &str) -> Option<OffsetDateTime> {
    let t = OffsetDateTime::parse(text, &Rfc3339)
        .ok()?
        .checked_to_offset(UtcOffset::UTC)?;
    let t = t
        .replace_nanosecond(u32::from(t.millisecond()) * 1_000_000)
        .ok()?;
    t.format(&Rfc3339).is_ok().then_some(t)
}

/// [`settle`] を通った時刻を、RFC 3339 の字にする（UTC で、字にできる年なので、失敗しない）。
pub(crate) fn utc(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap_or_default()
}

/// データソースが返す受け渡しの frame（heptascope/1）を中継する。
///
/// データソースに聞き、返った frame を確かめてから、字を変えずに返す（ページが続けば、列ごとに継いで 1 つの frame にする）。
/// 何も覚えない（控えも cache も持たない）。
#[cfg_attr(feature = "openapi", utoipa::path(
    get,
    operation_id = "frame",
    path = PATH,
    params(Params),
    responses((
        status = 200,
        description = "受け渡しの frame（`heptascope/1`）",
        content_type = "application/json",
        headers(
            ("Cache-Control" = String, description = "いつも `no-store`"),
            ("Heptascope-Cut" = String, description = "heptascope が自分の上限で、データソースのページを辿るのを止めた時だけ付く（`pages`・`size`・`time`。本文の `truncatedBy` と同じ字）。データソースが自分で切った答え（本文の `truncated`）には付かない。画面は、これと本文の `next` が在る時だけ、`next` を付けて続きを聞ける"),
        ),
    )),
))]
pub(crate) async fn frame(
    State(relay): State<Arc<Relay>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    let Ok(Query(params)) = params else {
        return reply(&Text::new(&errors::ROWS_TIME));
    };
    let Some(name) = params.source.as_deref().or(relay.default.as_deref()) else {
        // 既定が無い: データソースに聞かずに断る。期間の誤りは、名を書いた問いと同じく先に返す。
        return match window(&params) {
            Err(refused) => *refused,
            Ok(_) => reply(&Text::new(&errors::ROWS_SOURCE)),
        };
    };
    relay.sources.relay(name, &params).await
}

/// JSON の答え（控えさせない）。`Accept-Encoding: gzip` の問いには、縮める層が gzip にする。
pub(crate) fn json(body: impl Into<Body>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body.into(),
    )
        .into_response()
}

/// 引数の期間 `[from, to)` を確かめ、UTC のミリ秒にそろえる。断る時は、その答え（400。大きいので箱に入れる）。
pub(crate) fn window(params: &Params) -> Result<(OffsetDateTime, OffsetDateTime), Box<Response>> {
    let (Some(from), Some(to)) = (params.from.as_deref(), params.to.as_deref()) else {
        return Err(Box::new(reply(&Text::new(&errors::ROWS_MISSING))));
    };
    let (Some(from), Some(to)) = (settle(from), settle(to)) else {
        return Err(Box::new(reply(&Text::new(&errors::ROWS_TIME))));
    };
    if to - from > time::Duration::days(MAX_RANGE_DAYS) {
        return Err(Box::new(reply(
            &Text::new(&errors::ROWS_TOO_LONG).with_n(MAX_RANGE_DAYS.unsigned_abs()),
        )));
    }
    Ok((from, to))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn soon(ms: u64) -> Instant {
        Instant::now() + Duration::from_millis(ms)
    }

    #[tokio::test]
    async fn 読む順は_1_度に_1_つ_期限までに順が来なければ断り_空けば次が通る() {
        let queue = Queue::new(4);
        let far = soon(60_000);
        let first = queue.enter(far).await.unwrap();
        // 読んでいる物が在る間は、期限まで待って断る。
        let started = Instant::now();
        assert_eq!(queue.enter(soon(100)).await.unwrap_err(), Refusal::Waited);
        let took = started.elapsed();
        assert!(
            took >= Duration::from_millis(100) && took < Duration::from_millis(1000),
            "{took:?}"
        );
        // 断られた物は、枠も順も残さない: 読んでいた物が退けば、次の物がすぐ通る。
        drop(first);
        let second = queue.enter(soon(100)).await.unwrap();
        drop(second);
    }

    #[tokio::test]
    async fn 並びが一杯なら_待たずに断り_並んだ物は並んだ順に通る() {
        let queue = std::sync::Arc::new(Queue::new(4));
        let far = soon(60_000);
        let first = queue.enter(far).await.unwrap();
        // 4 つが並んで待つ。通った順を残す。
        let order = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut waiting = Vec::new();
        for n in 0..4 {
            let (queue, order) = (queue.clone(), order.clone());
            waiting.push(tokio::spawn(async move {
                let turn = queue.enter(far).await.unwrap();
                order.lock().unwrap().push(n);
                tokio::time::sleep(Duration::from_millis(10)).await;
                drop(turn);
            }));
            // 並ぶ順を決める。
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(order.lock().unwrap().is_empty());
        // 5 つ目は、期限が先でも、待たずに断る。
        let started = Instant::now();
        assert_eq!(queue.enter(far).await.unwrap_err(), Refusal::Busy);
        assert!(started.elapsed() < Duration::from_millis(50));
        drop(first);
        for task in waiting {
            task.await.unwrap();
        }
        assert_eq!(*order.lock().unwrap(), [0, 1, 2, 3]);
        // 並びが空けば、また並べる。
        queue.enter(soon(100)).await.unwrap();
    }
}
