//! 読み足し: 画面が持つ frame（期間の全部を読んだ物か、前に継いだ物）に、直近の窓だけを読んだ frame を継ぐ。
//!
//! 受け渡しの決まり（`heptascope/1`）は行の id を持たないので、継げるのは、データソースが手がかり `appendOnly` で
//! 「行は足されるだけ（書いた行の `time` と値が後から替わらない）・列の記述が窓で替わらない」と述べた表だけ。
//! 行は `time` の役の列で分ける: 持つ行のうち、読み足しの窓の始めより前の物を残し、読み足した行のうち、その窓に入る物を足す。
//! 窓に入る時刻を `time` に書くのはデータソースの決まり（protocol.md の「パス」）で、外れた行（窓より前の時刻）は捨てる。
//! 継げない時は [`Refused`] を返し、画面は持つ frame をそのまま出して、次を期間の全部の読みにする。
//!
//! ページの続き（[`follow`]）: heptascope の server が自分の上限で止めた答え（続きの印 `next` が在る）に、同じ問いに `next` を付けて
//! 読んだ続きの frame を継ぐ。こちらは窓で分けず、行をみな足す（手がかり `appendOnly` も要らない）。

use std::fmt;

use crate::frame::{Column, Frame, Role, timestamp};

/// 継げない訳。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// データソースか表が違う。
    Source,
    /// 列の記述（読んだ後の名・型・役・見せる字・値の解説など）が違う。
    Fields,
    /// 手がかり `appendOnly` が無い（データソースが外したか、元から無い）。
    NotAppendOnly,
    /// 途中まで（データソースの上限で切ったか、続きのページが在る）。
    Truncated,
    /// `time` の役の列が無い。
    NoTime,
    /// `time` が `null` の行が在る（窓で分けられない）。
    NullTime,
    /// 窓の時刻（`from`・`to`）を読めないか、窓の始めが終わりより後。
    Window,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Source => "データソースか表が違う",
            Self::Fields => "列の記述が違う",
            Self::NotAppendOnly => "手がかり appendOnly が無い",
            Self::Truncated => "途中まで",
            Self::NoTime => "time の役の列が無い",
            Self::NullTime => "time が null の行が在る",
            Self::Window => "窓の時刻を読めない",
        })
    }
}

/// frame を継いでよいか（[`splice`] の断る訳のうち、1 つの frame で分かる物）を見て、`time` の役の列の番号を返す。
/// 画面は、持つ frame をこれで見てから読み足しを問う（断られると分かっている問いを送らない）。
pub fn ready(frame: &Frame) -> Result<usize, Refused> {
    if !frame.hints.append_only {
        return Err(Refused::NotAppendOnly);
    }
    if frame.truncated || frame.next.is_some() {
        return Err(Refused::Truncated);
    }
    let time = frame
        .fields
        .iter()
        .position(|field| field.role == Role::Time)
        .ok_or(Refused::NoTime)?;
    match &frame.columns[time] {
        Column::Time(values) if values.iter().all(Option::is_some) => Ok(time),
        Column::Time(_) => Err(Refused::NullTime),
        _ => Err(Refused::NoTime),
    }
}

/// 持つ frame `held` に、読み足した frame `diff`（窓 `[diff.from, diff.to)`）を継ぐ。`from` は継いだ frame の窓の始め
/// （期間の始め。読み足しの問いの `to` − 期間で、問いと同じそろえ方の RFC 3339 の字）。
///
/// 行: `held` の行のうち `from ≤ time < diff.from` の物に、`diff` の行のうち `max(from, diff.from) ≤ time < diff.to` の物を、
/// この順で足す。欄: 窓は `from`〜`diff.to`、答えた時刻と題と手がかりは `diff` の物（いちばん新しい述べ方。結び・出してよい画面
/// などの替わりも次の読み足しで効く。列の記述が等しいので、手がかりが指す列もそのまま合う）、列の記述は `held` の物（等しいと
/// 確かめた後）。
pub fn splice(held: &Frame, diff: &Frame, from: &str) -> Result<Frame, Refused> {
    if held.source.name != diff.source.name || held.table != diff.table {
        return Err(Refused::Source);
    }
    if held.fields != diff.fields {
        return Err(Refused::Fields);
    }
    let time = ready(held)?;
    if ready(diff)? != time {
        return Err(Refused::Fields);
    }
    let (Some(start), Some(cut), Some(end)) =
        (timestamp(from), timestamp(&diff.from), timestamp(&diff.to))
    else {
        return Err(Refused::Window);
    };
    if cut > end {
        return Err(Refused::Window);
    }
    let times = |frame: &Frame| match &frame.columns[time] {
        Column::Time(values) => values.iter().map(|t| t.unwrap_or_default()).collect(),
        _ => Vec::new(),
    };
    let kept: Vec<usize> = times(held)
        .into_iter()
        .enumerate()
        .filter(|&(_, t)| start <= t && t < cut)
        .map(|(row, _)| row)
        .collect();
    let added: Vec<usize> = times(diff)
        .into_iter()
        .enumerate()
        .filter(|&(_, t)| start.max(cut) <= t && t < end)
        .map(|(row, _)| row)
        .collect();
    let columns = held
        .columns
        .iter()
        .zip(&diff.columns)
        .map(|(old, new)| joined(old, &kept, new, &added))
        .collect();
    Ok(Frame {
        source: diff.source.clone(),
        table: held.table.clone(),
        from: from.to_owned(),
        to: diff.to.clone(),
        as_of: diff.as_of.clone(),
        fields: held.fields.clone(),
        columns,
        next: None,
        truncated: false,
        truncated_by: None,
        hints: diff.hints.clone(),
    })
}

/// 持つ frame `held`（初めの答えか、前に継いだ物）の後ろに、その `next` で読んだ続きの frame `page` を継ぐ（`held` を書き替える。
/// `page` の列は `held` の列の後ろへ移すので、行の写しを作らない）。
///
/// データソースの名・表・窓（`from`・`to`）・列の記述（読んだ後の名・型・役・見せる字・値の解説など）が同じでなければ断り、
/// `held` は替えない。行は `held` の行の後ろに `page` の行をみな、この順で足す。途中までの印（`truncated`・`truncatedBy`）と `next`
/// は `page` の物（続きがまだ在るか・どこで止めたか）。題・答えた時刻・手がかりは `held` の物（server がページを継ぐ時に 1 ページ目の
/// 物を使うのと同じ）。
pub fn follow(held: &mut Frame, page: Frame) -> Result<(), Refused> {
    if held.source.name != page.source.name || held.table != page.table {
        return Err(Refused::Source);
    }
    if held.from != page.from || held.to != page.to {
        return Err(Refused::Window);
    }
    // 列の記述が等しければ列の数と種類も等しいが、書き替える前に確かめる（途中まで書き替えて断らないため）。
    let same = held.columns.len() == page.columns.len()
        && held
            .columns
            .iter()
            .zip(&page.columns)
            .all(|(old, new)| std::mem::discriminant(old) == std::mem::discriminant(new));
    if held.fields != page.fields || !same {
        return Err(Refused::Fields);
    }
    for (old, new) in held.columns.iter_mut().zip(page.columns) {
        match (old, new) {
            (Column::Time(old), Column::Time(new)) => old.extend(new),
            (Column::Text(old), Column::Text(new)) => old.extend(new),
            (Column::Number(old), Column::Number(new)) => old.extend(new),
            // 上で種類が等しいと確かめたので、来ない。
            _ => {}
        }
    }
    held.next = page.next;
    held.truncated = page.truncated;
    held.truncated_by = page.truncated_by;
    Ok(())
}

/// 列 `old` の行 `kept` と、列 `new` の行 `added` を、この順に並べた列（同じ種類の列。列の記述が等しいので、種類も等しい）。
fn joined(old: &Column, kept: &[usize], new: &Column, added: &[usize]) -> Column {
    fn pick<T: Clone>(old: &[T], kept: &[usize], new: &[T], added: &[usize]) -> Vec<T> {
        kept.iter()
            .map(|&row| old[row].clone())
            .chain(added.iter().map(|&row| new[row].clone()))
            .collect()
    }
    match (old, new) {
        (Column::Time(old), Column::Time(new)) => Column::Time(pick(old, kept, new, added)),
        (Column::Text(old), Column::Text(new)) => Column::Text(pick(old, kept, new, added)),
        (Column::Number(old), Column::Number(new)) => Column::Number(pick(old, kept, new, added)),
        // 列の記述が等しければ種類も等しいので、来ない。来たら、持つ行だけを残す（数を誤らない側）。
        (old, _) => match old {
            Column::Time(v) => Column::Time(kept.iter().map(|&r| v[r]).collect()),
            Column::Text(v) => Column::Text(kept.iter().map(|&r| v[r].clone()).collect()),
            Column::Number(v) => Column::Number(kept.iter().map(|&r| v[r]).collect()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// 足すだけの表の frame（窓 `[from, to)`・行は `(time, name, n)`）。
    fn frame(from: &str, to: &str, rows: &[(&str, &str, f64)]) -> Value {
        json!({
            "protocol": "heptascope/1",
            "source": {"name": "s"},
            "table": "t",
            "from": from,
            "to": to,
            "asOf": to,
            "fields": [
                {"name": "time", "type": "datetime", "role": "time"},
                {"name": "name", "type": "string", "role": "dimension"},
                {"name": "n", "type": "number", "role": "measure"}
            ],
            "values": [
                rows.iter().map(|r| r.0).collect::<Vec<_>>(),
                rows.iter().map(|r| r.1).collect::<Vec<_>>(),
                rows.iter().map(|r| r.2).collect::<Vec<_>>()
            ],
            "hints": {"appendOnly": true}
        })
    }

    fn read(v: &Value) -> Frame {
        Frame::parse(&v.to_string()).unwrap()
    }

    /// データソースの行のぜんぶ（時刻の順）。窓 `[from, to)` の物だけを返すのが、全部の読み・読み足しの答え。
    const ALL: &[(&str, &str, f64)] = &[
        ("2026-12-01T00:00:00.000Z", "a", 1.0), // ちょうど期間の始め
        ("2026-12-01T01:00:00.000Z", "b", 2.0),
        ("2026-12-01T02:00:00.000Z", "c", 3.0), // ちょうど読み足しの窓の始め
        ("2026-12-01T02:00:00.000Z", "d", 4.0), // 同じ時刻の 2 つ目
        ("2026-12-01T03:00:00.000Z", "e", 5.0),
        ("2026-12-01T04:00:00.000Z", "f", 6.0), // ちょうど読み足しの窓の終わり（入らない）
    ];

    fn within(from: &str, to: &str) -> Vec<(&'static str, &'static str, f64)> {
        let (a, b) = (timestamp(from).unwrap(), timestamp(to).unwrap());
        ALL.iter()
            .copied()
            .filter(|r| {
                let t = timestamp(r.0).unwrap();
                a <= t && t < b
            })
            .collect()
    }

    #[test]
    fn 重なる窓で継ぐと_2_重にならず_全部を読んだ時と同じ行と順になる() {
        // 前に全部を読んだ: [11-30T23:00, 12-01T03:00)。読み足し: [02:00, 04:00)。期間の始め: 12-01T00:00。
        let held = read(&frame(
            "2026-11-30T23:00:00.000Z",
            "2026-12-01T03:00:00.000Z",
            &within("2026-11-30T23:00:00.000Z", "2026-12-01T03:00:00.000Z"),
        ));
        let diff = read(&frame(
            "2026-12-01T02:00:00.000Z",
            "2026-12-01T04:00:00.000Z",
            &within("2026-12-01T02:00:00.000Z", "2026-12-01T04:00:00.000Z"),
        ));
        let spliced = splice(&held, &diff, "2026-12-01T00:00:00.000Z").unwrap();
        let whole = read(&frame(
            "2026-12-01T00:00:00.000Z",
            "2026-12-01T04:00:00.000Z",
            &within("2026-12-01T00:00:00.000Z", "2026-12-01T04:00:00.000Z"),
        ));
        assert_eq!(spliced, whole);
        assert_eq!(spliced.rows(), 5);
    }

    #[test]
    fn 読み足しの窓より前の時刻の行は_読み足した側から捨てる() {
        // 決まりから外れたデータソース（1 時間の始めの時刻で、窓の途中から数えた行を返す）。
        let held = read(&frame(
            "2026-12-01T00:00:00.000Z",
            "2026-12-01T02:30:00.000Z",
            &[("2026-12-01T02:00:00.000Z", "a", 10.0)],
        ));
        let diff = read(&frame(
            "2026-12-01T02:30:00.000Z",
            "2026-12-01T03:00:00.000Z",
            &[("2026-12-01T02:00:00.000Z", "a", 3.0)],
        ));
        let spliced = splice(&held, &diff, "2026-12-01T00:00:00.000Z").unwrap();
        assert_eq!(spliced.columns[2], Column::Number(vec![Some(10.0)]));
    }

    #[test]
    fn 期間より前になった行は落ちる() {
        let held = read(&frame(
            "2026-12-01T00:00:00.000Z",
            "2026-12-01T03:00:00.000Z",
            &within("2026-12-01T00:00:00.000Z", "2026-12-01T03:00:00.000Z"),
        ));
        let diff = read(&frame(
            "2026-12-01T03:00:00.000Z",
            "2026-12-01T04:00:00.000Z",
            &within("2026-12-01T03:00:00.000Z", "2026-12-01T04:00:00.000Z"),
        ));
        let spliced = splice(&held, &diff, "2026-12-01T01:00:00.000Z").unwrap();
        assert_eq!(
            spliced.columns[1],
            Column::Text(["b", "c", "d", "e"].map(|s| Some(s.to_owned())).to_vec())
        );
        assert_eq!(spliced.from, "2026-12-01T01:00:00.000Z");
    }

    #[test]
    fn 欄は_窓が期間の始めから読み足しの終わり_答えた時刻と題と手がかりは読み足しの物() {
        let held = read(&frame(
            "2026-12-01T00:00:00.000Z",
            "2026-12-01T03:00:00.000Z",
            &[],
        ));
        let mut diff = frame("2026-12-01T02:00:00.000Z", "2026-12-01T04:00:00.000Z", &[]);
        diff["source"]["title"] = json!({"ja": "新しい題"});
        diff["asOf"] = json!("2026-12-01T04:00:05.000Z");
        // データソースが手がかりを替えた（主の量を足した）: 継いだ frame は新しい手がかりで出す。
        diff["hints"]["primary"] = json!("n");
        let diff = read(&diff);
        let spliced = splice(&held, &diff, "2026-12-01T00:30:00.000Z").unwrap();
        assert_eq!(
            (spliced.from.as_str(), spliced.to.as_str()),
            ("2026-12-01T00:30:00.000Z", "2026-12-01T04:00:00.000Z")
        );
        assert_eq!(spliced.as_of.as_deref(), Some("2026-12-01T04:00:05.000Z"));
        assert_eq!(spliced.source, diff.source);
        assert_eq!(spliced.hints, diff.hints);
        assert_ne!(spliced.hints, held.hints);
        assert!(!spliced.truncated && spliced.next.is_none());
    }

    #[test]
    fn 列の記述は読んだ後の意味で比べ_鍵の並びが違うだけなら継ぐ() {
        let held = read(&frame(
            "2026-12-01T00:00:00.000Z",
            "2026-12-01T03:00:00.000Z",
            &[],
        ));
        // 同じ列の記述を、鍵の並びを替えた字で書く（JSON の字が違っても、読んだ後の列の記述は等しい）。
        let text = r#"{"hints": {"appendOnly": true}, "values": [[], [], []],
            "fields": [{"role": "time", "type": "datetime", "name": "time"},
                       {"role": "dimension", "name": "name", "type": "string"},
                       {"type": "number", "role": "measure", "name": "n"}],
            "asOf": "2026-12-01T04:00:00.000Z", "to": "2026-12-01T04:00:00.000Z", "from": "2026-12-01T02:00:00.000Z",
            "table": "t", "source": {"name": "s"}, "protocol": "heptascope/1"}"#;
        let diff = Frame::parse(text).unwrap();
        assert!(splice(&held, &diff, "2026-12-01T00:00:00.000Z").is_ok());
    }

    #[test]
    fn 継げない時は訳を返す() {
        let base = || frame("2026-12-01T02:00:00.000Z", "2026-12-01T04:00:00.000Z", &[]);
        let held = read(&frame(
            "2026-12-01T00:00:00.000Z",
            "2026-12-01T03:00:00.000Z",
            &[("2026-12-01T01:00:00.000Z", "a", 1.0)],
        ));
        let try_with = |edit: &dyn Fn(&mut Value)| {
            let mut v = base();
            edit(&mut v);
            splice(&held, &read(&v), "2026-12-01T00:00:00.000Z")
        };
        assert_eq!(try_with(&|v| v["table"] = json!("u")), Err(Refused::Source));
        assert_eq!(
            try_with(&|v| v["fields"][2]["unit"] = json!("USD")),
            Err(Refused::Fields)
        );
        assert_eq!(
            try_with(&|v| {
                v["hints"] = json!({});
            }),
            Err(Refused::NotAppendOnly)
        );
        assert_eq!(
            try_with(&|v| v["truncated"] = json!(true)),
            Err(Refused::Truncated)
        );
        assert_eq!(
            try_with(&|v| {
                v["values"] = json!([[null], ["a"], [1.0]]);
            }),
            Err(Refused::NullTime)
        );
    }

    /// 続きのページで読んだ frame（窓は 12-01 の 1 日。`appendOnly` は書かない）。
    fn page(rows: &[(&str, &str, f64)], next: Option<&str>) -> Frame {
        let mut v = frame("2026-12-01T00:00:00.000Z", "2026-12-02T00:00:00.000Z", rows);
        v["hints"] = json!({});
        if let Some(next) = next {
            v["truncated"] = json!(true);
            v["truncatedBy"] = json!("pages");
            v["next"] = json!(next);
        }
        read(&v)
    }

    #[test]
    fn 続きのページは_行をみな後ろに足し_途中までの印と_next_は後の物() {
        let first = page(&ALL[..2], Some("p 2+&#日本"));
        let second = page(&ALL[2..4], Some("p3"));
        let third = page(&ALL[4..], None);
        let mut two = first;
        follow(&mut two, second).unwrap();
        assert_eq!(two.rows(), 4);
        assert_eq!(two.next.as_deref(), Some("p3"));
        assert!(two.truncated);
        assert_eq!(two.truncated_by.as_deref(), Some("pages"));
        let mut all = two;
        follow(&mut all, third).unwrap();
        // 1 度に読んだ物と同じ行と順（印は無く、途中までではない）。
        assert_eq!(all, page(ALL, None));
        assert_eq!(all.rows(), ALL.len());
        assert!(!all.truncated && all.next.is_none() && all.truncated_by.is_none());
    }

    #[test]
    fn 続きの題と答えた時刻と手がかりは_持つ側の物() {
        let first = page(&ALL[..1], Some("a"));
        let mut v = frame(
            "2026-12-01T00:00:00.000Z",
            "2026-12-02T00:00:00.000Z",
            &ALL[1..2],
        );
        v["source"]["title"] = json!({"ja": "後の題"});
        v["asOf"] = json!("2026-12-02T00:00:09.000Z");
        let mut joined = first.clone();
        follow(&mut joined, read(&v)).unwrap();
        assert_eq!(joined.source, first.source);
        assert_eq!(joined.as_of, first.as_of);
        assert_eq!(joined.hints, first.hints);
        assert_eq!(joined.rows(), 2);
    }

    #[test]
    fn 続きのページが合わない時は訳を返す() {
        let held = page(&ALL[..1], Some("a"));
        let base = || {
            let mut v = frame(
                "2026-12-01T00:00:00.000Z",
                "2026-12-02T00:00:00.000Z",
                &ALL[1..2],
            );
            v["hints"] = json!({});
            v
        };
        let try_with = |edit: &dyn Fn(&mut Value)| {
            let mut v = base();
            edit(&mut v);
            let mut kept = held.clone();
            let result = follow(&mut kept, read(&v));
            // 断った時は、持つ frame を替えない。
            if result.is_err() {
                assert_eq!(kept, held);
            }
            result
        };
        assert!(try_with(&|_| {}).is_ok());
        assert_eq!(try_with(&|v| v["table"] = json!("u")), Err(Refused::Source));
        assert_eq!(
            try_with(&|v| v["source"]["name"] = json!("other")),
            Err(Refused::Source)
        );
        assert_eq!(
            try_with(&|v| v["to"] = json!("2026-12-03T00:00:00.000Z")),
            Err(Refused::Window)
        );
        assert_eq!(
            try_with(&|v| v["fields"][2]["unit"] = json!("USD")),
            Err(Refused::Fields)
        );
    }

    #[test]
    fn 持つ側で分かる断りは_ready_で先に見られる() {
        let ok = frame("2026-12-01T00:00:00.000Z", "2026-12-01T03:00:00.000Z", &[]);
        assert_eq!(ready(&read(&ok)), Ok(0));
        let mut none = ok.clone();
        none["hints"] = json!({"appendOnly": "yes"});
        assert_eq!(ready(&read(&none)), Err(Refused::NotAppendOnly));
        let mut no_time = ok.clone();
        no_time["fields"][0]["role"] = json!("dimension");
        assert_eq!(ready(&read(&no_time)), Err(Refused::NoTime));
    }
}
