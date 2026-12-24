//! 空間の点の描き方を、描く速さに合わせて落とす決め（遅い GPU・software の描画のため）。画面は持たない。
//!
//! 数えるのは、続けて描いているコマ（目を回す・寄る・再生する間）の間隔だけ（[`Pace::push`]）。止まっている間は次のコマを
//! いつ描くかが決まっていないので、数えない。重い仕事の後（読んだ後・枠の大きさが替わった後・裏の tab から戻った後・描き方を
//! 替えた後）も、少しの間数えない（[`Pace::rest`]）。
use std::collections::VecDeque;

use crate::state::Style;

/// 見る長さ: 直近のこの数のコマか、この長さ（ミリ秒）の、短い方。遅い環境でも、数秒で決まる。描く速さの板（[`crate::meter`]）も、
/// 同じ長さで真ん中を出す。
pub(crate) const FRAMES: usize = 60;
pub(crate) const SPAN_MS: f32 = 2000.0;
/// 決めるのに要る、いちばん少ないコマの数（1 度の引っかかりで替えない）。
pub(crate) const LEAST: usize = 6;
/// 1 つのコマの間隔は、長くてもこの長さ（ミリ秒）に数える。1 度の長い引っかかりが、見る長さを使い切らないように（使い切ると、
/// 直後の数コマだけで決まってしまう）。
const LONGEST_MS: f32 = 500.0;
/// 数えない間: この数のコマか、この長さ（ミリ秒）の、短い方。
const REST_FRAMES: usize = 30;
const REST_MS: f32 = 1000.0;
/// 遅いコマ（1 秒に 30 枚ほどか、それより遅い）と、とても遅いコマ（15 枚ほどか、それより遅い）の間隔（ミリ秒）。間隔は画面の刻みの
/// 倍数（60 Hz なら 16.7 の倍数）で少し揺れるので、33.3 と 66.7 より少し手前に置く。描く速さの板（[`crate::meter`]）の
/// 「軽くする線」と遅いコマも、この値で引く。
pub(crate) const SLOW_MS: f32 = 28.0;
const VERY_SLOW_MS: f32 = 58.0;
/// 軽くした後の間隔が、前のこの割合を越えていれば、速くなっていない。
const NO_FASTER: f32 = 0.8;

/// 今の描き方。上ほどきれいで、下ほど軽い。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// きれいな描き方。
    #[default]
    Full,
    /// 軽い描き方。
    Lite,
    /// 軽い描き方で、点を描く細かさを半分にした物（軸と字は落とさない）。
    Coarse,
}

impl Look {
    /// `data-draw` の字。
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Full => Style::Full.id(),
            Self::Lite => Style::Lite.id(),
            Self::Coarse => "coarse",
        }
    }
}

/// 描く速さを見て、描き方を決める。落とした後は、開いている間は戻さない（行き来すると、絵がちらつく）。
///
/// 戻すのは 1 度だけ: 軽くしても速くならなかった時。画面の刻みが 1 秒に 30 枚の環境（省電力・遠隔の画面など）では、GPU が速くても
/// 間隔は 33.3 になり、間隔だけでは遅い GPU と見分けられない。軽くしても同じなら、軽くして得る物が無い。
#[derive(Clone, Debug, Default)]
pub(crate) struct Pace {
    /// 数えたコマの間隔（ミリ秒。古い順）。
    frames: VecDeque<f32>,
    /// 数えない間の残り（コマの数と、長さ）。
    rest: (usize, f32),
    /// 自動で落とした先。
    look: Look,
    /// 軽くする前の、コマの間隔の真ん中。軽くした後の間隔と比べるまで持つ。
    before: Option<f32>,
    /// 軽くしても速くならないと分かったか。
    in_vain: bool,
    /// 人が選んだ「軽い」が、とても遅かったか（自動で落とした先とは別に持つ）。
    coarse: bool,
}

impl Pace {
    /// 人の選び `style`（無ければ自動）での、今の描き方。「きれい」を選んだら、落とさない。
    pub(crate) fn look(&self, style: Option<Style>) -> Look {
        match (style, self.look) {
            (Some(Style::Full), _) => Look::Full,
            (Some(Style::Lite), look) if self.coarse || look == Look::Coarse => Look::Coarse,
            (Some(Style::Lite), _) => Look::Lite,
            (None, look) => look,
        }
    }

    /// 遅いと初めから分かっている環境（software の描画）なので、軽い描き方から始める。
    pub(crate) fn start_lite(&mut self) {
        self.look = Look::Lite;
    }

    /// 重い仕事が在った: 今までの間隔を忘れ、少しの間数えない。
    pub(crate) fn rest(&mut self) {
        self.frames.clear();
        self.rest = (REST_FRAMES, REST_MS);
    }

    /// 続けて描いているコマの間隔 `ms` を数え、遅ければ描き方を 1 段落とす。`style` は人の選び。
    pub(crate) fn push(&mut self, ms: f32, style: Option<Style>) {
        let ms = ms.min(LONGEST_MS);
        let (frames, left) = &mut self.rest;
        if *frames > 0 && *left > 0.0 {
            *frames -= 1;
            *left -= ms;
            return;
        }
        self.frames.push_back(ms);
        while self.frames.len() > FRAMES
            || (self.frames.len() > LEAST && self.total() - self.frames[0] >= SPAN_MS)
        {
            self.frames.pop_front();
        }
        if self.frames.len() < FRAMES && (self.frames.len() < LEAST || self.total() < SPAN_MS) {
            return;
        }
        match self.look(style) {
            Look::Full if style.is_none() => {
                let limit = if self.in_vain { VERY_SLOW_MS } else { SLOW_MS };
                if self.late(limit) {
                    self.before = Some(self.middle());
                    self.look = Look::Lite;
                    self.rest();
                }
            }
            Look::Lite if self.late(VERY_SLOW_MS) => {
                match style {
                    None => self.look = Look::Coarse,
                    Some(_) => self.coarse = true,
                }
                self.rest();
            }
            Look::Lite if style.is_none() => {
                let now = self.middle();
                // とても遅かった物は、少しでも速い方がよいので戻さない。
                let kept = |before: f32| before >= VERY_SLOW_MS || now <= before * NO_FASTER;
                if self.before.take().is_some_and(|before| !kept(before)) {
                    self.look = Look::Full;
                    self.in_vain = true;
                    self.rest();
                }
            }
            _ => {}
        }
    }

    fn total(&self) -> f32 {
        self.frames.iter().sum()
    }

    /// 半分以上のコマが、`limit` ミリ秒以上かかったか。
    fn late(&self, limit: f32) -> bool {
        self.middle() >= limit
    }

    /// 間隔の真ん中（[`middle`]）。
    fn middle(&self) -> f32 {
        middle(self.frames.iter().copied())
    }
}

/// 間隔の真ん中（数が偶数なら、真ん中の 2 つの長い方）。無ければ 0。描く速さの板（[`crate::meter`]）も、これで出す。
pub(crate) fn middle(frames: impl Iterator<Item = f32>) -> f32 {
    let mut frames: Vec<f32> = frames.collect();
    frames.sort_by(f32::total_cmp);
    frames.get(frames.len() / 2).copied().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 間隔 `ms` のコマを `n` 枚。
    fn run(pace: &mut Pace, style: Option<Style>, ms: f32, n: usize) {
        for _ in 0..n {
            pace.push(ms, style);
        }
    }

    #[test]
    fn 速い間は_落とさない() {
        // 60 Hz と 120 Hz の刻みと、1 枚おきに 1 つ遅れるコマ（60 Hz で 16.7 と 33.3 の、3 枚に 1 枚が遅い方）。
        let mut pace = Pace::default();
        run(&mut pace, None, 16.7, 600);
        run(&mut pace, None, 8.3, 600);
        for _ in 0..200 {
            run(&mut pace, None, 16.7, 2);
            run(&mut pace, None, 33.3, 1);
        }
        assert_eq!(pace.look(None), Look::Full);
    }

    #[test]
    fn 半分以上のコマが遅ければ_軽い描き方に替え_戻さない() {
        let mut pace = Pace::default();
        for _ in 0..30 {
            run(&mut pace, None, 16.7, 1);
            run(&mut pace, None, 33.3, 1);
        }
        assert_eq!(pace.look(None), Look::Lite);
        run(&mut pace, None, 8.3, 600);
        assert_eq!(pace.look(None), Look::Lite);
        // 30 コマ/秒では、軽い描き方からは落とさない。
        run(&mut pace, None, 33.3, 600);
        assert_eq!(pace.look(None), Look::Lite);
    }

    #[test]
    fn 軽い描き方でもとても遅ければ_細かさを半分にする() {
        let mut pace = Pace::default();
        pace.start_lite();
        run(&mut pace, None, 100.0, 40);
        assert_eq!(pace.look(None), Look::Coarse);
        run(&mut pace, None, 500.0, 40);
        assert_eq!(pace.look(None), Look::Coarse);
    }

    #[test]
    fn とても遅い環境でも_数秒で決まる() {
        let mut pace = Pace::default();
        pace.rest();
        // 数えない間が 2 枚（1 秒）、その後の 6 枚で決まる。
        run(&mut pace, None, 500.0, 7);
        assert_eq!(pace.look(None), Look::Full);
        run(&mut pace, None, 500.0, 1);
        assert_eq!(pace.look(None), Look::Lite);
    }

    #[test]
    fn 一度の長い引っかかりでは_替えない() {
        let mut pace = Pace::default();
        for ms in [500.0, 3000.0, 60_000.0] {
            run(&mut pace, None, 16.7, 100);
            run(&mut pace, None, ms, 1);
            run(&mut pace, None, 16.7, 100);
            // 引っかかりの直後に、数コマ遅れる。
            run(&mut pace, None, ms, 1);
            run(&mut pace, None, 33.3, 5);
            run(&mut pace, None, 16.7, 100);
        }
        assert_eq!(pace.look(None), Look::Full);
    }

    #[test]
    fn 軽くしても速くならなければ_1_度だけ戻し_とても遅くなるまで落とさない() {
        // 刻みが 1 秒に 30 枚の画面。
        let mut pace = Pace::default();
        run(&mut pace, None, 33.3, 60);
        assert_eq!(pace.look(None), Look::Lite);
        run(&mut pace, None, 33.3, 90);
        assert_eq!(pace.look(None), Look::Full);
        run(&mut pace, None, 33.3, 600);
        assert_eq!(pace.look(None), Look::Full);
        // 点が増えて、とても遅くなった。
        run(&mut pace, None, 66.7, 25);
        assert_eq!(pace.look(None), Look::Lite);
        // 前より速くなったので、もう戻さない。
        run(&mut pace, None, 33.3, 600);
        assert_eq!(pace.look(None), Look::Lite);
    }

    #[test]
    fn 重い仕事の後は_少しの間数えない() {
        let mut pace = Pace::default();
        for _ in 0..50 {
            pace.rest();
            run(&mut pace, None, 33.3, 30);
            run(&mut pace, None, 16.7, 60);
        }
        assert_eq!(pace.look(None), Look::Full);
    }

    #[test]
    fn 人が選んだ描き方は_選びのとおり() {
        // 「きれい」は、遅くても落とさない。
        let mut pace = Pace::default();
        run(&mut pace, Some(Style::Full), 500.0, 100);
        assert_eq!(pace.look(Some(Style::Full)), Look::Full);
        assert_eq!(pace.look(None), Look::Full);
        // 「軽い」は、速くても軽いまま。とても遅ければ、細かさは落とす（選びを替えた時は、少しの間数えない）。
        pace.rest();
        assert_eq!(pace.look(Some(Style::Lite)), Look::Lite);
        run(&mut pace, Some(Style::Lite), 33.3, 100);
        assert_eq!(pace.look(Some(Style::Lite)), Look::Lite);
        run(&mut pace, Some(Style::Lite), 100.0, 100);
        assert_eq!(pace.look(Some(Style::Lite)), Look::Coarse);
        // 落ちた後でも、「きれい」を選べば戻る。自動は、まだ何も落としていない。
        assert_eq!(pace.look(Some(Style::Full)), Look::Full);
        assert_eq!(pace.look(None), Look::Full);
    }
}
