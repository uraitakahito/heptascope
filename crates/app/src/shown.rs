//! データソースから来た字を、画面に描く前に整える（[`shown`]）。
//!
//! 画面から消える字（制御の字と、Unicode の Default_Ignorable_Code_Point の字）を、見える印 `[U+200B]` に替え、長い字を
//! 切る。幅の無い字で「同じに見える 2 つの値」を作らせないため（HEPTASCOPE-13）。
//!
//! - 替えるのは描く字だけ。frame の値（`View::text`・`raw_value`・`cell`）と、それで照らす物（結びの鍵・link の置き字・
//!   `except`・表の絞り・並べ替え）と、`document.body` の `data-` の欄は替えない。
//! - **データソースから来た字を描く所は、みな描く前にこれを通す**: i18n の関数（[`crate::i18n::pick`]・[`crate::i18n::label`]・
//!   [`crate::i18n::name`] など）は中で通す。core の字の関数（`View::text`・`ends`・`tick_by`・`cell`・`number_text`。通貨の
//!   印 `symbol()` も乗る）の返りを直に描く所は、その所で通す。通し忘れは、画面の試験（`tests/screen.rs` の網）が落とす。
//! - 2 度通しても同じ字を返す（`shown(&shown(x, r), r) == shown(x, r)`）。印は組の字を含まず、切った字は上限の内に収める。
//! - 字数は Unicode の scalar で数え、印も字数に入る。切る時は、印の途中では切らない。

/// 上限の種類（字数）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// 題・表の名・列の見出し・link の名・結びの名・通貨（80 字）。
    Name,
    /// 字の値（凡例・表・盤・吹き出し・読み上げの名。120 字）。
    Value,
    /// 軸の目盛りの字（40 字）。
    Axis,
    /// 列の説明・値の解説（400 字）。改行（`\n`・`\r\n`）は改行のまま残す。
    Prose,
    /// 右の盤の値（4,000 字）。切った時は、元の字数を添える（[`whole_note`] の字）。
    Whole,
}

impl Cap {
    /// 上限の字数。
    pub const fn max(self) -> usize {
        match self {
            Cap::Name => 80,
            Cap::Value => 120,
            Cap::Axis => 40,
            Cap::Prose => 400,
            Cap::Whole => 4_000,
        }
    }
}

/// 切った時に足す字。
pub const ELLIPSIS: char = '…';

/// 画面から消える字か: 制御の字（Unicode の Cc）と、Default_Ignorable_Code_Point の字。
///
/// Default_Ignorable_Code_Point は Unicode 16.0.0 の `DerivedCoreProperties.txt` から写した。egui が見えない字として描く字
/// （epaint 0.37.0 の `text/unicode.rs` の `invisible_char`）は、みなこの組に入る（試験が見る）。egui の font に無い字は、
/// Web ではブラウザの canvas が描き、ブラウザはこの組の字を何も描かないので、egui の組だけでは足りない。Unicode や egui の
/// バージョンを上げたら、この表を見直す。
pub fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{034F}'
                | '\u{061C}'
                | '\u{115F}'..='\u{1160}'
                | '\u{17B4}'..='\u{17B5}'
                | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
                | '\u{FFA0}'
                | '\u{FFF0}'..='\u{FFF8}'
                | '\u{1BCA0}'..='\u{1BCA3}'
                | '\u{1D173}'..='\u{1D17A}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
}

/// `text` を画面に描く字にする: 消える字を印 `[U+XXXX]` に替え、`room` の上限で切る（切った時は `…` を足し、
/// [`Cap::Whole`] なら `whole_note(元の字数)` も足す）。上限は、足した字も含めた全体に掛ける。印の途中では切らない。
///
/// 画面は枚ごとに描き直すので、長い字（1 つの値に数 MB）でも、上限を越えた所で読むのをやめ、上限ほどの大きさしか確保しない。
/// 消える字が無く上限の内の字（ふつうの値）は、そのまま写して返す。
pub fn shown(text: &str, room: Cap, whole_note: impl Fn(usize) -> String) -> String {
    let max = room.max();
    if text.len() <= max && !text.chars().any(hidden) {
        return text.to_owned();
    }
    let mut out = String::new();
    // 描く単位（字 1 つか、印 1 つ）の終わりごとの、`out` の byte の長さと、そこまでの字数。印の途中で切らないため。
    let mut ends: Vec<(usize, usize)> = Vec::new();
    let mut used = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if room == Cap::Prose && (c == '\n' || (c == '\r' && chars.peek() == Some(&'\n'))) {
            if c == '\r' {
                chars.next();
            }
            out.push('\n');
            used += 1;
        } else if hidden(c) {
            let mark = format!("[U+{:04X}]", u32::from(c));
            used += mark.len(); // 印は ASCII なので、byte の数が字数。
            out.push_str(&mark);
        } else {
            out.push(c);
            used += 1;
        }
        ends.push((out.len(), used));
        if used > max {
            let mut tail = ELLIPSIS.to_string();
            if room == Cap::Whole {
                tail.push_str(&whole_note(text.chars().count()));
            }
            let room_left = max.saturating_sub(tail.chars().count());
            let keep = ends
                .iter()
                .rev()
                .find(|(_, used)| *used <= room_left)
                .map_or(0, |(end, _)| *end);
            out.truncate(keep);
            out.push_str(&tail);
            return out;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str, room: Cap) -> String {
        shown(text, room, |n| format!("（全 {n} 字）"))
    }

    #[test]
    fn 消える字は印になり_ほかの字は変わらない() {
        assert_eq!(s("SWE t-a\u{200B}bc", Cap::Value), "SWE t-a[U+200B]bc");
        assert_eq!(s("a\u{202E}cba", Cap::Value), "a[U+202E]cba");
        assert_eq!(s("x\u{E0041}y", Cap::Value), "x[U+E0041]y");
        assert_eq!(s("a\u{0}b\u{7F}c", Cap::Value), "a[U+0000]b[U+007F]c");
        assert_eq!(s("❤\u{FE0F}", Cap::Value), "❤[U+FE0F]");
        // 日本語・絵文字・結合文字は替えない。
        assert_eq!(s("日本語 😀 e\u{0301}", Cap::Value), "日本語 😀 e\u{0301}");
    }

    #[test]
    fn 改行は文の時だけ残す() {
        assert_eq!(s("一\n二\r\n三\r四", Cap::Prose), "一\n二\n三[U+000D]四");
        assert_eq!(s("一\n二", Cap::Name), "一[U+000A]二");
    }

    #[test]
    fn 上限ちょうどは切らず_越えれば_上限の内で切る() {
        let max = Cap::Axis.max();
        let exact = "a".repeat(max);
        assert_eq!(s(&exact, Cap::Axis), exact);
        let over = "a".repeat(max + 1);
        let cut = s(&over, Cap::Axis);
        assert_eq!(cut.chars().count(), max);
        assert!(cut.ends_with(ELLIPSIS));
    }

    #[test]
    fn 印も字数に入り_印の途中では切らない() {
        // 上限 40 字: a が 36 字の後に印（8 字）が来ると、印ごと落とす。
        let text = format!("{}\u{200B}b", "a".repeat(36));
        let cut = s(&text, Cap::Axis);
        assert_eq!(cut, format!("{}…", "a".repeat(36)));
        assert!(!cut.contains("[U+"));
    }

    #[test]
    fn 右の盤は元の字数を添える() {
        let long = "x".repeat(5_000);
        let cut = s(&long, Cap::Whole);
        assert!(cut.ends_with("…（全 5000 字）"));
        assert_eq!(cut.chars().count(), Cap::Whole.max());
    }

    #[test]
    fn 二度通しても同じ() {
        let long = format!("{}\u{200B}", "あ".repeat(4_100));
        for text in [
            "SWE t-a\u{200B}bc",
            "一\r\n二",
            long.as_str(),
            "",
            "a\u{E0001}",
        ] {
            for room in [Cap::Name, Cap::Value, Cap::Axis, Cap::Prose, Cap::Whole] {
                let once = s(text, room);
                assert_eq!(s(&once, room), once, "{room:?} {text:?}");
            }
        }
    }

    #[test]
    fn 長い字は上限を越えた所で読むのをやめ_上限ほどしか確保しない() {
        // 1 つの値に 400 万字（4 MiB ほど）。消える字を混ぜて、速い道でない方を通す。
        let long = format!("\u{200B}{}", "a".repeat(4_000_000));
        let cut = s(&long, Cap::Whole);
        assert!(cut.starts_with("[U+200B]aaa"));
        assert!(
            cut.ends_with("…（全 4000001 字）"),
            "{}",
            &cut[cut.len() - 40..]
        );
        assert!(cut.chars().count() <= Cap::Whole.max());
        assert!(
            cut.capacity() < 64 * 1024,
            "確保は上限ほど: {}",
            cut.capacity()
        );
    }

    #[test]
    fn egui_が見えない字として描く字は_みな組に入る() {
        // epaint 0.37.0 の text/unicode.rs の invisible_char の字（'\r' と、下の表）。egui を上げたら写し直す。
        let epaint = ['\r']
            .into_iter()
            .chain('\u{200B}'..='\u{200F}')
            .chain('\u{202A}'..='\u{202E}')
            .chain('\u{2060}'..='\u{2064}')
            .chain('\u{2066}'..='\u{206F}')
            .chain(['\u{FEFF}']);
        for c in epaint {
            assert!(hidden(c), "U+{:04X}", u32::from(c));
        }
    }
}
