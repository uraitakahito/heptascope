//! 点の形の段: 数の列の値を、点の数がほぼ同じになる段に分け（[`levels`]）、段ごとの値の幅を凡例の字にする（[`level_texts`]）。
//!
//! 段は「この点の集まりの中で、下から何番目のかたまりか」で、値そのものの区切りではない。どの段をどの形で描くかは、ここでは決めない。
use crate::frame::Field;
use crate::view::fine;

/// 段の数（値の種類がこれより少なければ、段も種類の数だけ）。
pub const LEVELS: usize = 4;

/// [`level_texts`] が足す小数の桁の限り（倍精度の数の有効桁は 17 桁なので、ふつうの値は必ずこの内で書き分かれる）。
const EXTRA_MAX: usize = 20;

/// 段 1 つ。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    /// 段の中のいちばん小さい値。
    pub low: f64,
    /// 段の中のいちばん大きい値。
    pub high: f64,
    /// 段に入った点の数。
    pub count: usize,
}

/// 値を段に分けた結果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Levels {
    /// 点ごとの段の番号（`steps` の番号。値の無い点は無し）。
    pub of: Vec<Option<u8>>,
    /// 段（値の小さい順。空の段は無い）。
    pub steps: Vec<Level>,
}

impl Levels {
    /// 値の無い（段に入らない）点の数。
    pub fn missing(&self) -> usize {
        self.of.iter().filter(|step| step.is_none()).count()
    }
}

/// 値を、点の数がほぼ同じになる `parts` 段までに分ける（`parts` は 1 から 255）。
///
/// - 同じ値（`==`。-0 と 0 も）は、必ず同じ段に入る。値の無い点と、数でない値（NaN・無限）は、段に入れない。
/// - 境は、値の変わり目のうち「残りの点 ÷ 残りの段」にいちばん近い所に置く（同じ近さなら小さい方）。後ろの段に入る値の種類を必ず
///   残すので、値が固まっていても、種類が `parts` 以上なら必ず `parts` 段になる。種類が少なければ、段は種類の数だけ。
pub fn levels(values: &[Option<f64>], parts: usize) -> Levels {
    debug_assert!((1..=255).contains(&parts));
    // `+ 0.0` は -0 を 0 にする（凡例に「-0」と書かない）。
    let finite = |value: &Option<f64>| value.filter(|x| x.is_finite()).map(|x| x + 0.0);
    let mut sorted: Vec<f64> = values.iter().filter_map(finite).collect();
    sorted.sort_unstable_by(f64::total_cmp);

    // 値の種類ごとの、終わりの位置（その値までの点の数）。
    let ends: Vec<usize> = (1..=sorted.len())
        .filter(|&i| i == sorted.len() || sorted[i] != sorted[i - 1])
        .collect();
    let parts = parts.min(ends.len());

    let mut steps = Vec::with_capacity(parts);
    // ここまでに段に入れた、値の種類の数と、点の数。
    let (mut kinds, mut points) = (0, 0);
    for left in (1..=parts).rev() {
        let rest = sorted.len() - points;
        // 後ろの `left - 1` 段に、値の種類を 1 つずつは残す。最後の段は残りをみな入れる。
        let last = ends.len() - (left - 1);
        let first = if left == 1 { last } else { kinds + 1 };
        // 割り算をせず、両辺に `left` を掛けて比べる。`min_by_key` は、同じ近さなら前（小さい方）を返す。
        let Some(next) =
            (first..=last).min_by_key(|&next| ((ends[next - 1] - points) * left).abs_diff(rest))
        else {
            break;
        };
        let end = ends[next - 1];
        steps.push(Level {
            low: sorted[points],
            high: sorted[end - 1],
            count: end - points,
        });
        (kinds, points) = (next, end);
    }

    let of = values
        .iter()
        .map(|value| finite(value).map(|x| steps.partition_point(|step| step.high < x) as u8))
        .collect();
    Levels { of, steps }
}

/// 段の値の幅の字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelText {
    /// いちばん小さい値。
    pub low: String,
    /// いちばん大きい値（値が 1 つだけの段は無し）。
    pub high: Option<String>,
}

/// 段ごとの値の幅の字。[`crate::view::number_text`] と同じ字から始め、並んだ 2 つの端が、字でも小さい順に読めるまで、粗い方
/// （同じ細かさなら両方）の小数を 1 桁ずつ足す（例: どちらも `$0.040` になる境は `$0.040400` と `$0.040403`）。
pub fn level_texts(field: &Field, steps: &[Level]) -> Vec<LevelText> {
    // 端の値を、小さい順に並べる（値が 1 つだけの段は 1 つ）。どの 2 つも違う値。
    let ends: Vec<f64> = steps
        .iter()
        .flat_map(|step| [Some(step.low), (step.high != step.low).then_some(step.high)])
        .flatten()
        .collect();
    let mut extra = vec![0; ends.len()];
    let mut texts: Vec<_> = ends.iter().map(|&x| fine(field, x, 0)).collect();
    loop {
        let mut grown = false;
        for i in 1..ends.len() {
            if texts[i - 1].value < texts[i].value {
                continue;
            }
            let coarse = texts[i - 1].place.min(texts[i].place);
            for j in [i - 1, i] {
                if texts[j].place == coarse && extra[j] < EXTRA_MAX {
                    extra[j] += 1;
                    texts[j] = fine(field, ends[j], extra[j]);
                    grown = true;
                }
            }
        }
        if !grown {
            break;
        }
    }

    let mut texts = texts.into_iter().map(|end| end.text);
    steps
        .iter()
        .map(|step| LevelText {
            low: texts.next().unwrap_or_default(),
            high: (step.high != step.low).then(|| texts.next().unwrap_or_default()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;
    use serde_json::{Value, json};

    /// `(値, 点の数)` の並びを、値の無い点を混ぜずに分けた、段ごとの `(下, 上, 点の数)`。
    fn split(groups: &[(f64, usize)]) -> Vec<(f64, f64, usize)> {
        let values: Vec<Option<f64>> = groups
            .iter()
            .flat_map(|&(value, count)| std::iter::repeat_n(Some(value), count))
            .collect();
        let levels = levels(&values, LEVELS);
        // 点ごとの段は、段の幅と点の数に合う。
        for (n, step) in levels.steps.iter().enumerate() {
            let inside: Vec<f64> = (0..values.len())
                .filter(|&i| levels.of[i] == Some(n as u8))
                .filter_map(|i| values[i])
                .collect();
            assert_eq!(inside.len(), step.count);
            assert!(inside.iter().all(|&x| step.low <= x && x <= step.high));
        }
        levels
            .steps
            .iter()
            .map(|step| (step.low, step.high, step.count))
            .collect()
    }

    /// 数の列 1 本の記述。
    fn field(extra: Value) -> Field {
        let mut column = json!({"name": "x", "type": "number", "role": "measure"});
        column
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let frame = json!({
            "protocol": "heptascope/1", "source": {"name": "s"},
            "from": "2026-12-01T00:00:00Z", "to": "2026-12-08T00:00:00Z",
            "fields": [{"name": "time", "type": "datetime", "role": "time"}, column],
            "values": [["2026-12-02T00:00:00Z"], [1]]
        });
        Frame::parse(&frame.to_string()).unwrap().fields[1].clone()
    }

    /// `(下, 上)` の段の字（`下 〜 上`。値が 1 つの段は、その字だけ）。
    fn texts(field: &Field, ends: &[(f64, f64)]) -> Vec<String> {
        let steps: Vec<Level> = ends
            .iter()
            .map(|&(low, high)| Level {
                low,
                high,
                count: 1,
            })
            .collect();
        level_texts(field, &steps)
            .into_iter()
            .map(|text| match text.high {
                Some(high) => format!("{} 〜 {high}", text.low),
                None => text.low,
            })
            .collect()
    }

    #[test]
    fn 違う値ばかりなら_点の数がほぼ同じ_4_段になる() {
        let values: Vec<Option<f64>> = (0..1998).rev().map(|n| Some(f64::from(n))).collect();
        let counts: Vec<usize> = levels(&values, LEVELS)
            .steps
            .iter()
            .map(|step| step.count)
            .collect();
        // 1998 ÷ 4 = 499.5 は 499 と 500 が同じ近さ（小さい方）、次は 1499 ÷ 3 = 499.7、749.5 の順。
        assert_eq!(counts, [499, 500, 499, 500]);
    }

    #[test]
    fn 点が固まっていても_値の種類が_4_つ以上なら必ず_4_段で_同じ値は分かれない() {
        // 大きい値・小さい値・真ん中の値に固まる時。
        assert_eq!(
            split(&[(1.0, 10), (2.0, 10), (3.0, 10), (4.0, 970)]),
            [
                (1.0, 1.0, 10),
                (2.0, 2.0, 10),
                (3.0, 3.0, 10),
                (4.0, 4.0, 970)
            ]
        );
        assert_eq!(
            split(&[(1.0, 970), (2.0, 10), (3.0, 10), (4.0, 10)]),
            [
                (1.0, 1.0, 970),
                (2.0, 2.0, 10),
                (3.0, 3.0, 10),
                (4.0, 4.0, 10)
            ]
        );
        assert_eq!(
            split(&[(1.0, 5), (2.0, 5), (3.0, 900), (4.0, 5), (5.0, 5)]),
            [
                (1.0, 2.0, 10),
                (3.0, 3.0, 900),
                (4.0, 4.0, 5),
                (5.0, 5.0, 5)
            ]
        );
    }

    #[test]
    fn 境が等分から同じ近さなら_小さい方で切る() {
        // 8 点を 2 段に分けると 4 点ずつ。値の変わり目は 3 点目と 5 点目の後（どちらも 1 点ずれる）。
        let values: Vec<Option<f64>> = [1.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 3.0]
            .into_iter()
            .map(Some)
            .collect();
        let levels = levels(&values, 2);
        assert_eq!(levels.steps[0].count, 3);
        assert_eq!(levels.steps[1].low, 2.0);
    }

    #[test]
    fn 値の種類が少なければ段もその数だけで_点が無ければ段も無い() {
        assert_eq!(split(&[(7.0, 3)]), [(7.0, 7.0, 3)]);
        assert_eq!(split(&[(7.0, 3), (8.0, 1)]), [(7.0, 7.0, 3), (8.0, 8.0, 1)]);
        assert_eq!(
            split(&[(-1.0, 1), (0.0, 9), (1.0, 1)]),
            [(-1.0, -1.0, 1), (0.0, 0.0, 9), (1.0, 1.0, 1)]
        );
        assert_eq!(levels(&[], LEVELS), Levels::default());
    }

    #[test]
    fn 値の無い点と数でない値は段に入らず_マイナスの_0_は_0_と同じ値() {
        let values = [
            Some(0.0),
            None,
            Some(f64::NAN),
            Some(-0.0),
            Some(f64::INFINITY),
            Some(1.0),
        ];
        let levels = levels(&values, LEVELS);
        assert_eq!(levels.of, [Some(0), None, None, Some(0), None, Some(1)]);
        assert_eq!(levels.missing(), 3);
        assert_eq!(levels.steps[0].count, 2);
        assert!(levels.steps[0].low.is_sign_positive(), "「-0」と書かない");
        // 値がみな無い時は、段が無い。
        let none = super::levels(&[None, Some(f64::NAN)], LEVELS);
        assert_eq!((none.missing(), none.steps.len()), (2, 0));
    }

    #[test]
    fn 段の字は_右の盤と同じ字から始め_境の字が違うまで桁を足す() {
        let cost = field(json!({"currency": "USD", "decimals": {"min": 3, "max": 6}}));
        assert_eq!(
            texts(&cost, &[(0.012, 0.0404), (0.040403, 0.2), (0.3, 4.0)]),
            [
                "$0.012 〜 $0.040400",
                "$0.040403 〜 $0.200",
                "$0.300 〜 $4.000"
            ]
        );
        // 値が 1 つだけの段は、その値だけ。
        assert_eq!(
            texts(&cost, &[(0.0, 0.0), (1.5, 1.5)]),
            ["$0.000", "$1.500"]
        );
        // 1 つの段の両端も、同じ字にしない。
        let fixed = field(json!({"decimals": 0}));
        assert_eq!(
            texts(&fixed, &[(1.2, 1.4), (3.0, 5.0)]),
            ["1.2 〜 1.4", "3 〜 5"]
        );
    }

    #[test]
    fn 段の字は_片方だけ桁を足しても_大小が逆に読めない() {
        // 境で 4 桁にした 0.0106 の右に、2 桁の 0.01（0.0114）を並べない。
        let field = field(json!({"decimals": {"min": 2, "max": 6}}));
        assert_eq!(
            texts(&field, &[(0.0102, 0.0104), (0.0106, 0.0114)]),
            ["0.0102 〜 0.0104", "0.0106 〜 0.0114"]
        );
    }

    #[test]
    fn 段の字は_桁の決まりの無い列では短い字で_足りなければ同じ単位で桁を足す() {
        let number = field(json!({}));
        assert_eq!(
            texts(&number, &[(1.0, 12_310.0), (12_340.0, 2.5e6)]),
            ["1 〜 12.31k", "12.34k 〜 2.5M"]
        );
        let integer = field(json!({"type": "integer"}));
        assert_eq!(
            texts(&integer, &[(1.0, 6.0), (7.0, 12_345_678.0)]),
            ["1 〜 6", "7 〜 12,345,678"]
        );
    }

    #[test]
    fn 段の字は_とても近い値でも止まる() {
        let fixed = field(json!({"decimals": 2}));
        assert_eq!(
            texts(&fixed, &[(1.0, 1.0), (1.0 + f64::EPSILON, 2.0)])[0],
            "1.0000000000000000"
        );
        // 桁の限りでも分かれない値は、同じ字のまま（止まらなくならない）。
        assert_eq!(texts(&fixed, &[(1e-300, 2e-300)]).len(), 1);
    }
}
