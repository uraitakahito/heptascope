//! 設定の画面と、上の帯の歯車（[`App`] の子。画面の状態を直に読む）。
//!
//! 形は lightboard の設定の画面にそろえる: 上の帯の右の端の歯車で開き、帯の下を、左に分類・右に項目の画面に替える。歯車を
//! もう 1 度押すか Esc か「← 元の画面へ（Esc）」で、開く前の画面に戻る（割り当て・選んだ点・目・時の窓は替えない）。選ぶと
//! すぐ効き、保存の button は無い。設定は URL に書かない（このブラウザに覚える。覚えるのは入口。[`App::take_refresh`]・
//! [`App::take_read_limit`]）。
use egui::{Pos2, RichText, Sense, Stroke};

use super::{App, Partial, link_text, mute, queue_open};
use crate::i18n::{t, t_args};
use crate::state::{ReadLimit, Refresh};
use crate::theme::{BG, NOTICE_FG};

/// 歯車の大きさ（lightboard の歯車と同じ）。
pub(super) const GEAR: egui::Vec2 = egui::vec2(24.0, 20.0);

/// 設定の分類（左に並ぶ順）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Topic {
    /// 自動の読み直しの間。
    #[default]
    Refresh,
    /// 読む量（heptascope の上限で止めるか）。
    Read,
    /// バージョンと licenses。
    About,
}

impl Topic {
    const ALL: [Topic; 3] = [Topic::Refresh, Topic::Read, Topic::About];

    fn name(self) -> String {
        match self {
            Topic::Refresh => t("settings-refresh"),
            Topic::Read => t("settings-read"),
            Topic::About => t("settings-about"),
        }
    }
}

/// 歯車の button（設定）。`open` なら、選んだ button と同じ地を付ける。`stopped`（自動の読み直しを止めている）なら、右上に印の点を
/// 付け、読み上げの名でも言う（帯の字が入らない狭い窓でも、止めていることが見えるように）。
///
/// 描き方は lightboard の歯車（`crates/app/src/parts.rs` の `gear`。同じ作者・MIT）を写した: 8 つの歯と、輪と、中心の点。
pub(super) fn gear(ui: &mut egui::Ui, open: bool, stopped: bool) -> egui::Response {
    let name = if stopped {
        t("settings-gear-stopped")
    } else {
        t("settings-gear")
    };
    let (rect, response) = ui.allocate_exact_size(GEAR, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, ui.is_enabled(), open, &name)
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, open);
        let painter = ui.painter();
        if open || response.hovered() || response.has_focus() {
            painter.rect_filled(rect, 4.0, visuals.weak_bg_fill);
        }
        let ink = visuals.text_color();
        let center = rect.center();
        for n in 0..8 {
            let angle = std::f32::consts::TAU * n as f32 / 8.0;
            let dir = egui::vec2(angle.cos(), angle.sin());
            painter.line_segment(
                [center + dir * 5.0, center + dir * 8.0],
                Stroke::new(2.5, ink),
            );
        }
        painter.circle_stroke(center, 5.0, Stroke::new(2.0, ink));
        painter.circle_filled(center, 2.0, ink);
        if stopped {
            let at = rect.right_top() + egui::vec2(-3.0, 3.0);
            painter.circle_filled(at, 3.5, BG);
            painter.circle_filled(at, 2.5, NOTICE_FG);
        }
    }
    response.on_hover_text(name)
}

impl App {
    /// 設定の画面を開いているか。
    pub fn settings_open(&self) -> bool {
        self.settings.is_some()
    }

    /// 設定の画面を開く・閉じる（歯車）。URL には書かない（[`App::mark`] を呼ばない）。
    pub(super) fn toggle_settings(&mut self) {
        self.settings = match self.settings {
            Some(_) => None,
            None => Some(Topic::default()),
        };
    }

    /// 今の自動の読み直しの間。
    pub fn refresh(&self) -> Refresh {
        self.refresh
    }

    /// 自動の読み直しの間を決める（入口が、このブラウザに覚えた値を渡す）。覚えた値を書き戻す印は立てない。
    pub fn with_refresh(mut self, refresh: Refresh) -> Self {
        self.refresh = refresh;
        self
    }

    /// 見る人が自動の読み直しの間を選んだ。次の読み直しの時は、前に読み始めた時から新しい間で数え直す（[`App::poll`] が
    /// 枚ごとに引き直す。もう過ぎていれば、次の poll で読む）。URL には書かない（[`App::mark`] を呼ばない）。
    pub fn choose_refresh(&mut self, refresh: Refresh) {
        if self.refresh != refresh {
            self.refresh = refresh;
            self.refresh_chosen = true;
        }
    }

    /// 今の読む量。
    pub fn read_limit(&self) -> ReadLimit {
        self.read_limit
    }

    /// 読む量を決める（入口が、このブラウザに覚えた値を渡す）。覚えた値を書き戻す印は立てない。
    pub fn with_read_limit(mut self, limit: ReadLimit) -> Self {
        self.read_limit = limit;
        self
    }

    /// 見る人が読む量を選んだ: すぐ効く。読んでいる間か、出している答えが替えた設定で替わりうる途中まで（heptascope の上限・
    /// 止めた・巡った・読めなかった）なら、今の読みを捨てて（番号を進める）、初めから読み直す。全部を出している時と、データソースが
    /// 切った途中までの時は、読み直さない（次の読みから効く）。URL には書かない（[`App::mark`] を呼ばない）。
    pub fn choose_read_limit(&mut self, limit: ReadLimit) {
        if self.read_limit == limit {
            return;
        }
        self.read_limit = limit;
        self.read_limit_chosen = true;
        let partial = self.loaded.as_ref().and_then(|l| l.ending.partial);
        if self.loading || self.round.is_some() || partial.is_some_and(|p| p != Partial::Source) {
            self.abandon();
            self.wanted = true;
        }
    }

    /// 見る人が選んだ読む量を取り出す（取り出した後は無い）。ブラウザの入口が毎枚呼び、このブラウザに覚える。
    pub fn take_read_limit(&mut self) -> Option<ReadLimit> {
        std::mem::take(&mut self.read_limit_chosen).then_some(self.read_limit)
    }

    /// 見る人が選んだ自動の読み直しの間を取り出す（取り出した後は無い）。ブラウザの入口が毎枚呼び、このブラウザに覚える。
    pub fn take_refresh(&mut self) -> Option<Refresh> {
        std::mem::take(&mut self.refresh_chosen).then_some(self.refresh)
    }

    /// 見る人が上の帯の選び箱で選んだ言語を取り出す（取り出した後は無い）。ブラウザの入口が毎枚呼び、このブラウザに覚える。
    /// URL の `#lang` で開いただけ・覚えた言語で起きただけでは無い（選び箱で選んだ時だけ覚える）。
    pub fn take_lang(&mut self) -> Option<crate::Lang> {
        std::mem::take(&mut self.lang_chosen).then_some(self.lang)
    }

    /// 帯の下を設定の画面にする（左に分類・右に項目）。
    pub(super) fn settings_screen(&mut self, ui: &mut egui::Ui, topic: Topic) {
        egui::Panel::left("settings-topics")
            .exact_size(200.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                let mut spots = Vec::new();
                for each in Topic::ALL {
                    let response = ui.selectable_label(topic == each, each.name());
                    spots.push(response.rect.center());
                    if response.clicked() {
                        self.settings = Some(each);
                    }
                }
                self.topic_spots = spots;
            });
        self.refresh_spots.clear();
        self.read_limit_spots.clear();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(10.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        if ui
                            .add(egui::Link::new(link_text(&t("settings-back"))))
                            .clicked()
                        {
                            self.settings = None;
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new(topic.name()).strong().size(17.0));
                        match topic {
                            Topic::Refresh => self.refresh_topic(ui),
                            Topic::Read => self.read_topic(ui),
                            Topic::About => about_topic(ui),
                        }
                    });
            });
    }

    /// 自動の読み直しの間の分類。
    fn refresh_topic(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        let mut chosen = self.refresh;
        let mut spots = Vec::new();
        ui.horizontal_wrapped(|ui| {
            // 名と button の間は、button どうしの間（`item_spacing`）の 2 倍（名を button の 1 つと読ませない）。
            ui.label(t("settings-refresh-every"));
            ui.add_space(ui.spacing().item_spacing.x);
            for refresh in Refresh::ALL {
                let response = ui.selectable_label(chosen == refresh, refresh.label());
                spots.push(response.rect.center());
                if response.clicked() {
                    chosen = refresh;
                }
            }
        });
        self.refresh_spots = spots;
        self.choose_refresh(chosen);
        ui.add_space(4.0);
        ui.label(mute(&t("settings-refresh-note")));
        ui.add_space(10.0);
        ui.label(mute(&t("settings-browser")));
    }
}

impl App {
    /// 読む量の分類: 「止める（上限で止める）」「止めない（全部読む）」。
    fn read_topic(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        let mut chosen = self.read_limit;
        let mut spots = Vec::new();
        ui.horizontal_wrapped(|ui| {
            // 名と button の間は、button どうしの間の 2 倍（自動の読み直しの間と同じ）。
            ui.label(t("settings-read-limit"));
            ui.add_space(ui.spacing().item_spacing.x);
            for limit in ReadLimit::ALL {
                let response = ui.selectable_label(chosen == limit, limit.label());
                spots.push(response.rect.center());
                if response.clicked() {
                    chosen = limit;
                }
            }
        });
        self.read_limit_spots = spots;
        self.choose_read_limit(chosen);
        ui.add_space(4.0);
        ui.label(mute(&t("settings-read-note")));
        ui.add_space(10.0);
        ui.label(mute(&t("settings-read-browser")));
    }
}

/// この画面について: バージョンと、licenses の link。
fn about_topic(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.label(t_args(
        "settings-version",
        &[("version", env!("CARGO_PKG_VERSION").into())],
    ));
    if ui
        .add(egui::Link::new(link_text(&t("settings-licenses"))))
        .clicked()
    {
        queue_open(ui.ctx(), LICENSES.to_owned());
    }
}

/// 画面の第三者の crate の一覧（入口の page の下の link と同じ所）。
const LICENSES: &str = "licenses/heptascope-web.third-party.txt";

/// 部品の中心を `data-` の欄に書く字（`x,y`。画面の点の単位）。
pub(super) fn spot(at: Pos2) -> String {
    format!("{:.1},{:.1}", at.x, at.y)
}
