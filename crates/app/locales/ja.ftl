# heptascope の画面の字（日本語）。鍵の名は `<所>-<名>`（英小文字・数字・-）。書き方は Fluent（https://projectfluent.org/）。
# コードは鍵を字で書いて引く（crates/app/src/i18n.rs）。鍵を足す・消すときは、コードと、ほかの言語の file も一緒に直す
# （crates/app/tests/locales.rs が、コードの鍵と file の鍵を比べる）。
# 差し込む値: 数え上げ（$rows・$points・$count）は数で渡る。ほか（時刻・金額・項目の名）は字で渡る。

## 上の帯

top-period = 期間
# 「すべて読み直す」は、持つ行を使わずに期間の全部を読む（自動の読み直しは、手がかり appendOnly の表なら直近 3 時間だけを読み足す）。
top-reload = すべて読み直す
top-read-at = { $time } にすべて読めた ・ { $rows } 行 ・ { $points } 点
top-extended-at = { $time } に読み足した（直近 3 時間） ・ { $rows } 行 ・ { $points } 点
top-counts = { $rows } 行 ・ { $points } 点
top-loading = すべて読んでいます
top-extending = 読み足しています
# 上の帯の言語の選び箱の、読み上げの名（画面には出ない。箱には今の言語の名が出る）。
top-language = 言語
# 上の帯の、読めた時刻と数の後ろの区切り（自動の読み直しの間の字の前に置く）。
top-dot = ・
# 上の帯の、自動の読み直しの間（$every は refresh-5 などの字）。
top-refresh-every = { $every }ごと
top-refresh-off = 自動の読み直しは止めている
screen-scatter = 散布図
screen-space = 空間
period-hour = 1 時間
period-day = 1 日
period-week = 7 日
period-month = 31 日
period-quarter = 90 日
period-year = 1 年

## 知らせの帯と、読めない時の画面

notice-failure = { $title }（{ $text }）。出しているのは、{ $time } に読めた行です。
# データソースを言う字（まだ決めていない時と、入口の名を帯と選ぶ画面で言う時）。
source-none = データソース
source-from-url = #source の { $name }
source-from-memory = 前に選んだ { $name }
notice-source-unlisted = データソースの一覧を読めないので、{ $source } を一覧で確かめずに読んでいます。読み直すと、一覧も読み直します。
notice-source-dropped = { $source } はデータソースの一覧に無いので、{ $now } を出しています。
notice-source-dropped-choose = { $source } はデータソースの一覧に無いので、ほかのデータソースを選んでください。
choose-title = データソースを選んでください
choose-text = 選んだデータソースは、このブラウザが覚えて、次に開いた時もそれで開きます。
sources-unread-title = データソースの一覧を読めません
sources-unread-text = データソースを選べないので、何も読んでいません。
sources-loading = データソースの一覧を読んでいます…
notice-cut-pages = 途中まで: 読むページの上限で止めました。期間を短くすると、全部を読めます。
notice-cut-time = 途中まで: { $source } を読む時間の上限で止めました。期間を短くするか、少し待って読み直します。
notice-cut-size = 途中まで: 読む大きさの上限で止めました。期間を短くすると、全部を読めます。
notice-cut-joined = 途中まで: 表 { $table } の答えは途中までです（相手の無い鍵と、結べなかった物の数が増えることがあります）。
# heptascope の server が上限で止めた答え（header Heptascope-Cut）で、読む量が「止める」の時、$text（notice-cut-pages などの字）に添える。
notice-cut-hint = { $text }設定で「止めない」にすると全部を読めます。
# header の無い途中まで（データソースが切った・古い server・知らない訳）。誰が切ったかを決めつけない。
notice-cut-source = 途中まで: { $source } の答えは途中までです。期間を短くすると、全部を読めることがあります。
# 読む量が「止めない」で、続きを読んでいる間（$turns は何回目の続きの問いか、$rows は継いだ行の数）。
notice-following = 続きを読んでいます: { $turns } 回目・{ $rows } 行（読めた行は出しています）
notice-follow-stop = ここで止める
notice-follow-stopped = 途中まで: 読むのを止めました（{ $rows } 行）。
notice-follow-looped = 途中まで: データソースが前と同じ続きの印を返したので止めました。
notice-follow-failed = 途中まで: 続きを読めませんでした（{ $rows } 行）。
notice-joined-failure = { $title }: { $text }
notice-points-missing = #points の結び「{ $join }」を述べた表が見つからないので、データソースのままで出しています。
# 散布図で描く点（図の枠の内で、絞りに合う点）が上限を越えたので、点を描かなかった（$points は描く点の数）。
notice-scatter-over = 散布図は 150 万点までを描きます（今は { $points } 点）。絞るか寄せるか、空間で見ると描けます。
joined-failure-title = 結び「{ $join }」を描けません
joined-failure-read = 表 { $table } を読めません（{ $why }）
joined-failure-entity = 表 { $table } に、鍵 { $on } の列がありません
joined-failure-within = 表 { $table } の期間の絞りの列 { $field } が無いか、時刻の列ではありません
joined-failure-table = 表 { $table } の答えが、結びの表と合いません
joined-failure-count = 結びの表の数と、読んだ表の数が合いません
joined-failure-gone = 読んだ表のどれも、この結びを述べていません
joined-failure-unsearched = { $sources } を読めず、結びを探しきれませんでした
failure-source-title = { $source } に届きません
failure-source-unreadable-title = { $source } の答えを読めません
failure-source-refused-title = { $source } が、この問いを断りました（{ $status }）
failure-connect-title = サーバーにつながりません
failure-busy-title = いまは読めません
failure-unreadable-title = 読めません
failure-connect = heptascope のサーバーにつながりません
failure-source = サーバーが { $source } に聞けません
failure-source-unreadable = サーバーが { $source } の答えを断りました（形・型・大きさ・問いとの照らしのどれか）
failure-source-refused = 長い期間を断るデータソースがあります。短い期間で読み直してください
failure-busy = サーバーが混んでいるか、時間がかかりすぎました
failure-status = サーバーの答えが { $status } でした
failure-unreadable = サーバーの答えを読めません
retry = もう 1 度
center-loading = { $source } の行を読んでいます…
center-empty-source = この期間に、{ $source } の行は有りません。
center-seeking = 結び「{ $join }」を探しています…
center-loading-joined = 結び「{ $join }」の表を読んでいます…
center-empty-joined = この期間に、結び「{ $join }」の点は有りません。

## 左の盤

side-source = データソース
# 切り替えの button: ほかのデータソースと題が重なった時の字。
side-source-named = { $title }（{ $name }）
side-kind = 点の種類
side-kind-source = データソースのまま
side-unit-keys-bucket = 1 点 = { $keys } ごとの { $bucket }（UTC）
side-unit-keys = 1 点 = { $keys } ごと
side-unit-bucket = 1 点 = { $bucket }（UTC）
side-unit-row = 1 点 = 1 行
side-unit-join = ・
side-unit-hidden-key = 隠した鍵
side-unmatched = 結べなかった物
side-unmatched-line = { $table }: 鍵の無い行 { $keyless }・相手の無い鍵 { $partnerless }（{ $by }）
side-unmatched-sum = { $field } の和
side-unmatched-rows = 行の数
joined-table = { $title }・{ $table }
joined-column = { $label }（{ $table }）
side-fields = 項目の割り当て
side-fields-hint = 軸・色・大きさ・形に置く項目を選ぶ
side-no-plot = 図が見えていない
side-no-plot-hint = 散布図か空間の tab を開くと、ここで項目を選べる
slot-x = X 軸
slot-y = Y 軸
slot-z = Z 軸
slot-color = 色
slot-size = 大きさ
slot-shape = 形
slot-shape-none = （なし）
slot-shape-space = 形は空間（3D）だけで使えます
term-info = { $slot } の説明
term-open = 用語集で読む ↗
term-open-for = { $dim } を用語集で読む
term-none = 用語なし
link-open = 開く ↗
link-named = { $name } ↗
link-open-for = { $dim } の { $name } を開く
link-open-unnamed-for = { $dim } の link（{ $host }）を開く
slot-spacing-hover = { $slot }の刻み方: { $spacing }
spacing-log = log
spacing-linear = 等間隔
align-title = 同じ尺度にそろえる軸
align-hover = { $axis } 軸をそろえる
align-why-not-number = 数の項目でない
align-why-no-unit = 単位の無い項目
align-why-spacing = 刻み方が違う
align-why-unit = 単位が違う
align-stretched = ・{ $axis } は伸ばす
align-squashed = ・{ $axis } は { $ratio } に潰れる
align-squashed-note = 潰れた軸の向きの差は小さく見える。差を見るには、その軸のチェックを外す
align-free = どの軸も伸ばす（そろえていない）
align-squash-free = そろえると { $axis } が { $ratio } に潰れるので、伸ばしています
align-none = そろえられる軸が無い（単位と刻み方が同じ数の軸が 2 本要る）
legend-color = 色: { $dim }
legend-size = 大きさ: { $dim }
legend-shape = 形: { $dim }
legend-shape-missing = 値の無い点
legend-more = ほか { $count }
legend-range = { $low } 〜 { $high }
legend-size-max = 点の中の最大（足した値ではない）
legend-size-min = 点の中の最小（足した値ではない）
legend-size-far = 遠い点ほど小さく描く

## 名の無い印

name-none = （無し）
# 右の盤で長い値を切った時に添える字（{ $n } は元の字数）。
shown-whole = （全 { $n } 字）

## 散布図

pane-scatter = 散布図（2D）
pane-space = 空間（3D）
pane-table = 表
axis-side-x = 横
axis-side-y = 縦
axis-name = { $side }: { $dim }
axis-name-cell = { $side }: { $dim }　1 マス = { $unit }
axis-name-spread = { $side }: { $dim }（ずらして表示）
unit-month = 1 か月
unit-week = 1 週
unit-day = 1 日
unit-six-hours = 6 時間
unit-hour = 1 時間
unit-ten-minutes = 10 分
unit-tenfold = 10 倍
point-hover-line = { $name }: { $value }

## 空間

space-axis = { $axis }: { $dim }
space-axis-cell = { $axis }: { $dim }（1 マス { $unit }）
space-axis-spread = { $axis }: { $dim }（ずらして表示）
space-hint = ドラッグで回転 ・ ホイールで拡大縮小 ・ ダブルクリックで視点を戻す ・ クリックで選択
space-canvas = 空間の図
space-unable = このブラウザでは 3D を描けません（WebGL2 の EXT_color_buffer_float が要ります）。散布図と表は使えます。
gpu-lost = GPU が止まったので、画面を描けません。ページを読み込み直してください（条件は URL に残っています）。
style-title = 描き方
style-auto = 自動
style-auto-hover = きれいに描き、描くのが遅ければ軽い描き方に替える
style-full = きれい
style-full-hover = 柔らかい影・陰・にじみまで描く（遅くても替えない）
style-lite = 軽い
style-lite-hover = 影とつやだけで描く
style-lowered = 描くのが遅いので、軽い描き方にしています

# 描く速さの板（F・左の盤の「描き方」のチェック・URL の fps=1）。
gauge-title = 描く速さ
gauge-close = F で閉じる
gauge-idle = 止まっている
gauge-fps = { $fps } fps
gauge-none = —
gauge-frame = 1 コマ 真ん中 { $median } ms・遅いコマ { $slow }%
gauge-lines = 灰: 60 Hz の 1 コマ ・ 黄: 軽くする線 { $slow } ms
gauge-gpu = GPU（点） { $ms } ms
gauge-gpu-webgl = GPU: 測れない（WebGL2）
gauge-gpu-unable = GPU: 測れない
gauge-gpu-wait = GPU（点） —
gauge-cpu-wait = CPU —
gauge-times = { $gpu } ・ { $cpu }
gauge-cpu = CPU { $ms } ms
gauge-look = 描き方 { $look }
gauge-auto = { $look }（自動）
gauge-coarse = 軽い（細かさ半分）
gauge-size = { $width }×{ $height } 画素・点 { $points }
gauge-short = { $fps }・{ $gpu }・{ $look }
gauge-check = 描く速さを出す（F）
gauge-check-hover = 空間の右上に、fps（直近 1 秒に描いた枚数。画面の刻みが上限で、60 Hz なら 60）・1 コマの長さ・GPU と CPU の長さ・今の描き方を出す。止まっている間は数えない
space-arrow = { $axis } { $dim }
space-chosen = 選んだ点
space-chosen-hint = 点をクリックすると、ここに中身を出す
space-raw = 素の行
space-raw-none = 行なし
space-raw-more = ほか { $rows } 行
note-open = 詳しく ↗
note-open-for = { $dim } { $value }: 詳しく ↗
note-none = 解説なし
note-page = 解説のページ ↗
note-page-for = { $dim }: 解説のページ ↗

## 表と、しまった帯

table-filter = 絞り
table-filter-hint = 名で絞る
table-shut = ▼ しまう
table-open = ▲ 表を出す
table-count = { $count } 点
table-sort = 並べる: { $dim }

## 時の帯

strip-play = ▶ 再生
strip-stop = ■ 止める
strip-canvas = 時の帯
strip-bars = 棒: { $dim }・1 本 { $width }
strip-bars-points = 棒: 点の数・1 本 { $width }
strip-days = { $count } 日
strip-hours = { $count } 時間
strip-minutes = { $count } 分
strip-seconds = { $count } 秒
strip-millis = { $count } ミリ秒

## 設定の画面（上の帯の右の端の歯車で開く）

# 歯車の読み上げの名（止めている時は、止めていることも言う）。
settings-gear = 設定
settings-gear-stopped = 設定（自動の読み直しは止めている）
settings-back = ← 元の画面へ（Esc）
settings-refresh = 自動の読み直し
settings-about = この画面について
settings-refresh-every = 読み直す間
settings-refresh-note = 画面を描いている間、前に読み始めてから、選んだ間がたつと読み直す（隠れた tab では読まない）。止めると、間では読まず、「読み直す」を押した時や、期間・データソースを替えた時に読む。
settings-browser = 設定は、このブラウザだけに覚える（ほかのブラウザでは、初めの値で開く）。
settings-read = 読む量
settings-read-limit = 上限に届いた時
settings-read-note = 「止める」は、heptascope が 1 回に読む量の上限（行・ページ・大きさ・時間）で止め、読めた所までを出す。「止めない」は、上限で止めた答えの続きを続きの印で 1 つずつ聞いて継ぎ、全部を読む（読む間は、帯の「ここで止める」で止められる。量が多いと時間がかかり、ブラウザの memory を多く使う）。データソースが自分で切った答えは、どちらでも続きを聞かない。
settings-read-browser = 読む量は、このブラウザだけに覚える（URL には書かない。ほかのブラウザ・ほかの人は、初めの値の「止める」で開く）。
settings-version = heptascope { $version }
settings-licenses = この画面に入っているソフトウェアのライセンス
# 自動の読み直しの間の名（設定の画面の選び。帯の「{ $every }ごと」にも入る）。
refresh-off = 止める
refresh-5 = 5 分
refresh-10 = 10 分
refresh-30 = 30 分
refresh-60 = 1 時間
read-limit-stop = 止める（上限で止める）
read-limit-all = 止めない（全部読む）
