//! 画面の色と、egui の見た目の決まり（暗い地・青の強調）。
use egui::{Color32, Stroke, Vec2, vec2};

/// 地（図の後ろ）。
pub const BG: Color32 = Color32::from_rgb(13, 16, 22);
/// 盤（上の帯・左の盤）。
pub const PANEL: Color32 = Color32::from_rgb(20, 24, 32);
/// 部品と、点に指を乗せた時の枠。
pub const CARD: Color32 = Color32::from_rgb(28, 33, 44);
/// 線。
pub const LINE: Color32 = Color32::from_rgb(48, 56, 72);
/// 控えめな字。
pub const MUTE: Color32 = Color32::from_rgb(138, 148, 166);
/// 字。
pub const FG: Color32 = Color32::from_rgb(226, 232, 242);
/// 強調。
pub const ACCENT: Color32 = Color32::from_rgb(86, 168, 255);
/// 押せる字（link）の色。強調と同じ青。字に使う青は、押すと何かが起きる物だけにする（押せない字を青くすると、link に見える）。
/// 軸の色分け（X の青）と、読んでいる間の印は、この決まりの外。
pub const LINK: Color32 = ACCENT;
/// 知らせの帯（途中まで・届かない）の地と字。
pub const NOTICE_BG: Color32 = Color32::from_rgb(64, 48, 16);
pub const NOTICE_FG: Color32 = Color32::from_rgb(255, 214, 128);

/// カテゴリの軸の区画の帯（交互に塗る区画の地。散布図と空間）。字の色 [`FG`] を薄く（10%）重ねた、色相の無い灰で、
/// 格子の線より目立たず、点の色（連なる色・カテゴリの色）と競わない。明るい画面を足す時は、これと [`DIVIDER`] を替える。
pub const BAND: Color32 = Color32::from_rgba_unmultiplied_const(226, 232, 242, 26);
/// カテゴリの軸の区画の境の線（散布図と空間）。控えめな字の色 [`MUTE`] の 55% で、目盛りの線 [`LINE`] より濃い。
pub const DIVIDER: Color32 = Color32::from_rgba_unmultiplied_const(138, 148, 166, 140);
/// 区画の境の線の太さ（目盛りの線は 1）。
pub const DIVIDER_WIDTH: f32 = 1.5;

/// 時の窓の外の点の色（散布図と空間）。どのカテゴリの色（芯の `PALETTE`）・連なる色（芯の `ramp`）とも、地とも
/// 見分けられる灰（成分の差のいちばん大きい物が 40 より大きい。地の上に [`OUTSIDE_FADE`] で描いた後も）。
pub const OUTSIDE: Color32 = Color32::from_rgb(110, 116, 128);
/// 時の窓の外の点の濃さ（[`OUTSIDE`] と、空間の点の縁に掛ける）。
pub const OUTSIDE_FADE: f32 = 0.5;

/// 空間の点の足跡（点の真下の床に置く、影の代わりの丸）の色。色相の薄い明るい灰で、点の色（値を表す）と混ざらず、
/// 暗い地の床でも見える。
pub const FOOT: Color32 = Color32::from_rgb(158, 168, 189);
/// 足跡の濃さ（いちばん濃い真ん中）。
pub const FOOT_FADE: f32 = 0.44;
/// 空間の点から床へ下ろす線（落とし線）の濃さ（点の色に掛ける）。
pub const DROP_FADE: f32 = 0.42;

/// 空間の霞: いちばん奥の点の塗りを、地の色へ寄せる割合。塗りの色は値を表すので、控えめに留める: いちばん奥でも、時の窓の外の灰と地から
/// 見分けられ、カテゴリの色の凡例でいちばん近い色が、自分の色のままの限り（下の試験。0.2 では、奥の水色が凡例の緑に寄る）。
pub const HAZE: f32 = 0.15;
/// 空間の霞: 値を表さない物（点の縁・足跡・落とし線）の、いちばん奥で地の色へ寄せる割合。
pub const HAZE_PLAIN: f32 = 0.6;

/// 芯の色（赤・緑・青）を、egui の色にする。
pub fn color(rgb: heptascope_core::Rgb) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// 見た目を決める（起こす時に 1 度）。
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.panel_fill = PANEL;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = BG;
        visuals.override_text_color = Some(FG);
        // link の字の色は、字の色の固定（上の行）が先に効くので、link の字に [`LINK`] を名指す（`app.rs` の `link_text`）。
        // ここで決まるのは、指を乗せた時の下線の色。
        visuals.hyperlink_color = LINK;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        visuals.widgets.inactive.weak_bg_fill = CARD;
        visuals.widgets.inactive.bg_fill = CARD;
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.45);
        style.spacing.item_spacing = Vec2::splat(8.0);
        style.spacing.button_padding = vec2(8.0, 4.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use heptascope_core::{PALETTE, ramp};

    /// 成分（赤・緑・青）ごとの差の、いちばん大きい物。
    fn gap(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)
    }

    fn rgb(c: Color32) -> [f32; 3] {
        [c.r(), c.g(), c.b()].map(f32::from)
    }

    /// 地の上に、濃さ `alpha` で描いた色（egui と GPU の重ね方。gamma の値のまま混ぜる）。
    fn over_bg(c: [f32; 3], alpha: f32) -> [f32; 3] {
        let bg = rgb(BG);
        [0, 1, 2].map(|k| c[k] * alpha + bg[k] * (1.0 - alpha))
    }

    #[test]
    fn 窓の外の灰は_地とも_どの点の色とも_40_より離れる() {
        let gray = rgb(OUTSIDE);
        let drawn = over_bg(gray, OUTSIDE_FADE);
        let bg = rgb(BG);
        assert!(gap(gray, bg) > 40.0, "灰と地: {}", gap(gray, bg));
        assert!(
            gap(drawn, bg) > 40.0,
            "地に描いた灰と地: {}",
            gap(drawn, bg)
        );
        // 点の色: カテゴリの 7 色と、連なる色（両端を含め 21 か所）。点の塗りの濃さは、空間の点の物（88%）。
        let colors = PALETTE
            .into_iter()
            .chain((0..=20).map(|k| ramp(k as f32 / 20.0)))
            .map(|c| c.map(f32::from));
        for color in colors {
            assert!(
                gap(gray, color) > 40.0,
                "灰と {color:?}: {}",
                gap(gray, color)
            );
            // いちばん手前（霞なし）と、いちばん奥（地の色へ [`HAZE`] だけ寄せる = 塗りの濃さを、その分だけ下げるのと同じ）。
            for haze in [0.0, HAZE] {
                let seen = over_bg(color, crate::FILL * (1.0 - haze));
                assert!(
                    gap(drawn, seen) > 40.0,
                    "地に描いた灰と、霞 {haze} で地に描いた {color:?}: {}",
                    gap(drawn, seen)
                );
                assert!(gap(seen, bg) > 40.0, "霞 {haze} の {color:?} と地");
            }
        }
    }

    #[test]
    fn 霞んだカテゴリの色に_凡例でいちばん近い色は_自分の色() {
        let seen =
            |k: usize, haze: f32| over_bg(PALETTE[k].map(f32::from), crate::FILL * (1.0 - haze));
        for k in 0..PALETTE.len() {
            for step in 0..=10 {
                let haze = HAZE * step as f32 / 10.0;
                let own = gap(seen(k, haze), seen(k, 0.0));
                for other in (0..PALETTE.len()).filter(|&other| other != k) {
                    let off = gap(seen(k, haze), seen(other, 0.0));
                    assert!(
                        own < off,
                        "霞 {haze} の {k} 番: 自分と {own}・{other} 番と {off}"
                    );
                }
            }
        }
    }
}
