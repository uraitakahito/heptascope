//! 描く速さの板（F・左の盤のチェック・URL の `fps=1`）に出す数を数える。画面は持たない（板は `space` が描く）。
//!
//! 数えるのは、空間を描いた枚の時刻だけ（[`Meter::tick`]）。前の枚から [`IDLE_S`] より長く空いた枚は、続けて描いた枚に数えず、
//! 止まっているとみなす（止まっている間は 5 秒に 1 枚しか描かないので、その間を数えると、遅いと読み違える）。板を出すために
//! 描き続けることはしない: 続けて描いている枚の後に、[`WAKE_S`] 後の 1 枚だけを頼む。次の枚が来なければ、その 1 枚が
//! 「止まっている」を書き、もう頼まない。
//!
//! 1 コマの長さの真ん中と遅いコマは、自動の切り替え（[`crate::pace`]）と同じ長さ・同じ求め方・同じ線で出す。ただし、数える枚は
//! 違う: 自動の切り替えは目か窓が動いた枚だけを数え、重い仕事の後の少しの間は数えないが、板は続けて描いた枚をみな数える
//! （離した後に枚を重ねる間・指を乗せて動かす間も入る）。
use std::collections::VecDeque;

use crate::pace::{self, FRAMES, LEAST, SLOW_MS, SPAN_MS};

/// 前の枚からこの長さ（秒）より長く次の枚が無ければ、止まっているとみなす。
pub(crate) const IDLE_S: f64 = 0.25;

/// 続けて描いた枚の後に、1 度だけ頼む次の枚までの長さ（秒）。[`IDLE_S`] より長いので、その枚が来れば止まっている。
pub(crate) const WAKE_S: f64 = 0.3;

/// fps を数える長さ（秒）。
const FPS_S: f64 = 1.0;

/// 1 コマの長さの線に描く長さ（秒）。
pub(crate) const TRACE_S: f64 = 5.0;

/// 字を書き替える間（秒。1 秒に 4 回。ちらつかない）。
const REFRESH_S: f64 = 0.25;

/// GPU と CPU の長さの真ん中を出す数（直近のこの数の枚）。
const SAMPLES: usize = 30;

/// 板に出す数（[`REFRESH_S`] ごとに書き替える）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reading {
    /// 止まっているか（前の枚から [`IDLE_S`] より長く空いた）。止まっていても、下の数は最後に続けて描いた間の物を残す。
    pub(crate) idle: bool,
    /// 直近 1 秒に描いた枚数（1 秒の平均）。続けて描いた枚が無ければ無い。
    pub(crate) fps: Option<f32>,
    /// 1 コマの長さの真ん中（ミリ秒。自動の切り替えと同じ長さで見る）。
    pub(crate) median: Option<f32>,
    /// そのうち、遅いコマ（[`SLOW_MS`] 以上）の割合（0〜1）。
    pub(crate) slow: Option<f32>,
    /// GPU が点を描いた長さの真ん中（ミリ秒）。測れない環境・まだ測っていなければ無い。
    pub(crate) gpu: Option<f32>,
    /// CPU が 1 枚を作った長さの真ん中（ミリ秒）。
    pub(crate) cpu: Option<f32>,
}

/// 描く速さを数える。板を開いている間だけ在る（[`crate::space::Room`] が持つ）。
#[derive(Clone, Debug, Default)]
pub(crate) struct Meter {
    /// 最後に描いた枚の時刻（秒）。
    last: Option<f64>,
    /// 続けて描いた枚の時刻（秒）と、前の枚からの間隔（ミリ秒）。古い順で、[`TRACE_S`] の内だけ。
    gaps: VecDeque<(f64, f32)>,
    /// GPU と CPU の長さ（ミリ秒。古い順で、[`SAMPLES`] まで）。
    gpu: VecDeque<f32>,
    cpu: VecDeque<f32>,
    /// 出している数と、それを書いた時刻（秒）。
    reading: Reading,
    written: Option<f64>,
}

impl Meter {
    /// 空間を描いた枚（時刻 `now` 秒）を数える。続けて描いている間なら `true`（[`WAKE_S`] 後に 1 枚を頼む）。
    pub(crate) fn tick(&mut self, now: f64) -> bool {
        let gap = self.last.map(|last| now - last);
        self.last = Some(now);
        let running = gap.is_some_and(|gap| (0.0..=IDLE_S).contains(&gap));
        if let Some(gap) = gap.filter(|_| running) {
            self.gaps.push_back((now, (gap * 1000.0) as f32));
        }
        while self.gaps.front().is_some_and(|(t, _)| now - t > TRACE_S) {
            self.gaps.pop_front();
        }
        let due = self.written.is_none_or(|at| now - at >= REFRESH_S);
        if due || self.reading.idle == running {
            self.reading = self.read(now, !running);
            self.written = Some(now);
        }
        running
    }

    /// GPU が点を描いた長さ（ミリ秒）を足す。
    pub(crate) fn gpu(&mut self, ms: f32) {
        push(&mut self.gpu, ms);
    }

    /// CPU が 1 枚を作った長さ（ミリ秒）を足す。
    pub(crate) fn cpu(&mut self, ms: f32) {
        push(&mut self.cpu, ms);
    }

    /// 描くのが途切れた（裏の tab に居た・描き方を選び替えた など）: 数えた物を忘れ、初めから数える。
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// 出している数。
    pub(crate) fn reading(&self) -> Reading {
        self.reading
    }

    /// 1 コマの長さの線: 直近 [`TRACE_S`] の、続けて描いた枚の、今から何秒前か（0 が今）と間隔（ミリ秒）。古い順。
    pub(crate) fn trace(&self) -> impl Iterator<Item = (f64, f32)> + '_ {
        let now = self.last.unwrap_or_default();
        self.gaps.iter().map(move |&(t, ms)| (now - t, ms))
    }

    fn read(&self, now: f64, idle: bool) -> Reading {
        let last = self.gaps.iter().filter(|(t, _)| now - t <= FPS_S);
        let (n, total) = last.fold((0usize, 0.0f32), |(n, total), (_, ms)| (n + 1, total + ms));
        let recent = recent(self.gaps.iter().map(|(_, ms)| *ms));
        let median = (!recent.is_empty()).then(|| pace::middle(recent.iter().copied()));
        let slow = (!recent.is_empty()).then(|| {
            recent.iter().filter(|&&ms| ms >= SLOW_MS).count() as f32 / recent.len() as f32
        });
        let middle = |samples: &VecDeque<f32>| {
            (!samples.is_empty()).then(|| pace::middle(samples.iter().copied()))
        };
        let fresh = Reading {
            idle,
            fps: (n > 0 && total > 0.0).then(|| n as f32 * 1000.0 / total),
            median,
            slow,
            gpu: middle(&self.gpu),
            cpu: middle(&self.cpu),
        };
        // 止まっている間は、最後に続けて描いた間の数を残す（続けて描いた枚が 1 秒の内に無くなっても、数を消さない）。
        match idle {
            true => Reading {
                idle,
                fps: fresh.fps.or(self.reading.fps),
                median: fresh.median.or(self.reading.median),
                slow: fresh.slow.or(self.reading.slow),
                ..fresh
            },
            false => fresh,
        }
    }
}

/// `samples` に `ms` を足し、[`SAMPLES`] を越えた古い物を捨てる。
fn push(samples: &mut VecDeque<f32>, ms: f32) {
    samples.push_back(ms);
    while samples.len() > SAMPLES {
        samples.pop_front();
    }
}

/// 自動の切り替えと同じ見る長さ（直近 [`FRAMES`] コマか [`SPAN_MS`] の短い方。少なくとも [`LEAST`] コマ）の間隔。古い順。
fn recent(gaps: impl DoubleEndedIterator<Item = f32>) -> Vec<f32> {
    let mut kept: VecDeque<f32> = gaps.rev().take(FRAMES).collect();
    let mut total: f32 = kept.iter().sum();
    // 古い方（後ろ）から、2 秒を越えない所まで落とす（[`crate::pace::Pace::push`] と同じ決まり）。
    while kept.len() > LEAST && kept.back().is_some_and(|oldest| total - oldest >= SPAN_MS) {
        total -= kept.pop_back().unwrap_or_default();
    }
    kept.into_iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pace::Pace;

    /// 間隔 `ms`（ミリ秒）の枚を `n` 枚描く。時刻 `at`（秒）を進める。
    fn run(meter: &mut Meter, at: &mut f64, ms: f64, n: usize) {
        for _ in 0..n {
            *at += ms / 1000.0;
            meter.tick(*at);
        }
    }

    #[test]
    fn 画面の刻みのとおりに描けば_その数になる() {
        for (ms, fps) in [(1000.0 / 60.0, 60.0), (1000.0 / 120.0, 120.0)] {
            let (mut meter, mut at) = (Meter::default(), 0.0);
            run(&mut meter, &mut at, ms, 300);
            let reading = meter.reading();
            assert!(!reading.idle);
            assert!((reading.fps.unwrap() - fps).abs() < 0.5, "{reading:?}");
            assert!((reading.median.unwrap() - ms as f32).abs() < 0.01);
            assert_eq!(reading.slow, Some(0.0));
        }
    }

    #[test]
    fn 字は_1_秒に_4_回だけ書き替える() {
        let (mut meter, mut at) = (Meter::default(), 0.0);
        run(&mut meter, &mut at, 1000.0 / 60.0, 120);
        // 書き替えた枚まで進める。
        let written = meter.written;
        while meter.written == written {
            run(&mut meter, &mut at, 1000.0 / 60.0, 1);
        }
        let before = meter.reading();
        // 0.2 秒、遅いコマが続いても、まだ前の数のまま。
        run(&mut meter, &mut at, 50.0, 4);
        assert_eq!(meter.reading(), before);
        run(&mut meter, &mut at, 50.0, 2);
        assert_ne!(meter.reading(), before);
    }

    #[test]
    fn 止まった枚は数えず_止まっていると出し_最後の数を残す() {
        let (mut meter, mut at) = (Meter::default(), 0.0);
        run(&mut meter, &mut at, 1000.0 / 60.0, 120);
        let running = meter.reading();
        // 続けて描いた後は、1 度だけ次の枚を頼む。
        assert!(meter.tick(at + 0.016));
        at += 0.016;
        // 頼んだ枚（0.3 秒後）は止まっている。次は頼まない。5 秒ごとの枚も同じ。
        assert!(!meter.tick(at + WAKE_S));
        let idle = meter.reading();
        assert!(idle.idle);
        assert_eq!(idle.fps.map(f32::round), running.fps.map(f32::round));
        assert!(!meter.tick(at + WAKE_S + 5.0));
        assert!(meter.reading().idle);
        assert!(
            meter.reading().fps.is_some(),
            "止まっていても、最後の数を残す"
        );
    }

    #[test]
    fn 初めの枚は止まっている() {
        let mut meter = Meter::default();
        assert!(!meter.tick(10.0));
        let reading = meter.reading();
        assert!(reading.idle);
        assert_eq!(reading.fps, None);
        assert_eq!(reading.median, None);
    }

    #[test]
    fn 三枚に一枚が遅れると_fps_は下がるが_真ん中は自動の切り替えと同じ() {
        // 60 Hz で 16.7・16.7・33.3 ミリ秒（自動の切り替えの試験「速い間は_落とさない」と同じ形）。
        let (mut meter, mut at) = (Meter::default(), 0.0);
        let mut pace = Pace::default();
        for _ in 0..200 {
            for ms in [16.7, 16.7, 33.3] {
                run(&mut meter, &mut at, ms, 1);
                pace.push(ms as f32, None);
            }
        }
        let reading = meter.reading();
        assert!((reading.fps.unwrap() - 45.0).abs() < 0.5, "{reading:?}");
        assert!((reading.median.unwrap() - 16.7).abs() < 0.01);
        assert!((reading.slow.unwrap() - 1.0 / 3.0).abs() < 0.05);
        assert_eq!(pace.look(None), crate::Look::Full);
    }

    #[test]
    fn 遅いコマの線と真ん中の長さは_自動の切り替えと同じ() {
        // 半分より多いコマが 28 ミリ秒を越えると、真ん中も 28 を越え、自動の切り替えも軽くする。
        let (mut meter, mut at) = (Meter::default(), 0.0);
        let mut pace = Pace::default();
        for _ in 0..40 {
            for ms in [16.7, 33.3, 33.3] {
                run(&mut meter, &mut at, ms, 1);
                pace.push(ms as f32, None);
            }
        }
        let reading = meter.reading();
        assert!(reading.median.unwrap() >= SLOW_MS);
        assert!(reading.slow.unwrap() > 0.5);
        assert_eq!(pace.look(None), crate::Look::Lite);
        // 見る長さは 2 秒（遅い環境で 60 コマに 2 秒より長くかかる時）。
        let (mut meter, mut at) = (Meter::default(), 0.0);
        run(&mut meter, &mut at, 200.0, 20);
        run(&mut meter, &mut at, 100.0, 30);
        assert_eq!(meter.reading().median, Some(100.0));
    }

    #[test]
    fn 数え直すと_初めから() {
        let (mut meter, mut at) = (Meter::default(), 0.0);
        run(&mut meter, &mut at, 1000.0 / 60.0, 120);
        meter.gpu(10.0);
        meter.cpu(2.0);
        meter.reset();
        assert_eq!(meter.reading(), Reading::default());
        assert_eq!(meter.trace().count(), 0);
        meter.tick(at + 60.0);
        assert!(meter.reading().idle, "裏の tab に居た間を数えない");
    }

    #[test]
    fn gpu_と_cpu_は直近の真ん中() {
        let (mut meter, mut at) = (Meter::default(), 0.0);
        for ms in [9.0, 11.0, 10.0, 50.0, 10.5] {
            meter.gpu(ms);
            meter.cpu(ms / 5.0);
        }
        run(&mut meter, &mut at, 300.0, 1);
        let reading = meter.reading();
        assert_eq!(reading.gpu, Some(10.5));
        assert_eq!(reading.cpu, Some(2.1));
    }

    #[test]
    fn 線は直近_5_秒だけ() {
        let (mut meter, mut at) = (Meter::default(), 0.0);
        run(&mut meter, &mut at, 1000.0 / 60.0, 60 * 8);
        let ages: Vec<f64> = meter.trace().map(|(age, _)| age).collect();
        assert!(ages.iter().all(|age| *age <= TRACE_S));
        assert!(ages.len() >= 299 && ages.len() <= 301, "{}", ages.len());
    }
}
