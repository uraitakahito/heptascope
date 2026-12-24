//! 空間の点の描き方を、描く速さに合わせて落とす決め（遅い GPU・software の描画のため）。画面は持たない。
//!
//! 数えるのは、続けて描いているコマ（目を回す・寄る・再生する間）の間隔だけ（[`Pace::push`]）。止まっている間は次のコマを
//! いつ描くかが決まっていないので、数えない。重い仕事の後（読んだ後・枠の大きさが替わった後・裏の tab から戻った後・描き方を
//! 替えた後）も、少しの間数えない（[`Pace::rest`]）。
use std::collections::VecDeque;

use crate::state::Style;

/// 見る長さ: 直近のこの数のコマか、この長さ（ミリ秒）の、短い方。遅い環境でも、数秒で決まる。
const FRAMES: usize = 60;
const SPAN_MS: f32 = 2000.0;
/// 決めるのに要る、いちばん少ないコマの数（1 度の引っかかりで替えない）。
const LEAST: usize = 6;
/// 数えない間: この数のコマか、この長さ（ミリ秒）の、短い方。
const REST_FRAMES: usize = 30;
const REST_MS: f32 = 1000.0;
/// 遅いコマ（1 秒に 30 枚ほどか、それより遅い）と、とても遅いコマ（15 枚ほどか、それより遅い）の間隔（ミリ秒）。間隔は画面の刻みの
/// 倍数（60 Hz なら 16.7 の倍数）で少し揺れるので、33.3 と 66.7 より少し手前に置く。
const SLOW_MS: f32 = 28.0;
const VERY_SLOW_MS: f32 = 58.0;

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
#[derive(Clone, Debug, Default)]
pub(crate) struct Pace {
    /// 数えたコマの間隔（ミリ秒。古い順）。
    frames: VecDeque<f32>,
    /// 数えない間の残り（コマの数と、長さ）。
    rest: (usize, f32),
    /// 自動で落とした先。
    look: Look,
}

impl Pace {
    /// 人の選び `style`（無ければ自動）での、今の描き方。「きれい」を選んだら、落とさない。
    pub(crate) fn look(&self, style: Option<Style>) -> Look {
        match (style, self.look) {
            (Some(Style::Full), _) => Look::Full,
            (Some(Style::Lite), Look::Full) => Look::Lite,
            (_, look) => look,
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
        let (limit, next) = match self.look(style) {
            Look::Full if style.is_none() => (SLOW_MS, Look::Lite),
            Look::Lite => (VERY_SLOW_MS, Look::Coarse),
            _ => return,
        };
        if self.late(limit) {
            self.look = next;
            self.rest();
        }
    }

    fn total(&self) -> f32 {
        self.frames.iter().sum()
    }

    /// 見る長さの分がたまっていて、その半分以上のコマが `limit` ミリ秒以上かかったか。
    fn late(&self, limit: f32) -> bool {
        let enough =
            self.frames.len() >= FRAMES || (self.frames.len() >= LEAST && self.total() >= SPAN_MS);
        let late = self.frames.iter().filter(|ms| **ms >= limit).count();
        enough && late * 2 >= self.frames.len()
    }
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
        }
        assert_eq!(pace.look(None), Look::Full);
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
        // 落ちた後でも、「きれい」を選べば戻る。
        assert_eq!(pace.look(Some(Style::Full)), Look::Full);
    }
}
