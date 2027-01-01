# 例: castlist の使用量を見る

[castlist](https://uraitakahito.github.io/castlist/) は、AI の agent が使ったトークンと金額・出来事・仕事の記録を持つサーバー。受け渡しの frame を返す口が在るので、heptascope のデータソースにできる。このページは、そのデータを見る時だけの話を集めた物。画面の使い方は [画面](ui.md)、形の決まりは [受け渡し](protocol.md)。

ここに書く項目の名・意味・解説は、どれも castlist が frame に書いて渡す物で、heptascope は持たない。

## 起こす

castlist は **列のまとめ方を `aggregate` で書くバージョン（6.5.2 より後）から**を使う（6.5.2 までは前の名 `agg` で書くので、heptascope 0.40.0 からは読めない。frame を `heptascope/1` で渡すのは 6.0.0 から、項目の名と値の解説は 5.2.0 から）。`HEPTASCOPE_SOURCES` に、使用量の frame の口を書く（ほかの設定は [動かす](run.md)）。

```text
HEPTASCOPE_SOURCES=castlist=http://127.0.0.1:8802/api/frames/usage
```

agent type の値の解説は、castlist の設定（`CASTLIST_FRAME_AGENT_DOCS_URL`）で、解説の file の URL を渡すと付く。

## 1 点が表す物

「1 点 = モデル・セッション・agent type ごとの 10 分（UTC）」。同じセッション・同じ 10 分・同じモデル・同じ agent type の行が 1 つの点になる。役割と課題は、束ねた行のうち、時刻の遅い行の物。

セッションは、隠した id の列（`sessionId`）で束ねる。名の同じ 2 つのセッションは、別の点になるが、凡例と軸では同じ 1 つの名に入る。点を選ぶと、URL の `pick` に、この id が書かれる（URL を人に渡すと見える）。

## 初めの割り当て

castlist の手がかり（`defaults`）のとおり。

| 図 | 割り当て |
|---|---|
| 散布図 | X = 時刻・Y = 金額・色 = モデル・大きさ = 出力トークン |
| 空間 | X = モデル・Y = 役割・Z = 出力トークン・色 = 金額・大きさ = リクエスト数 |

主の量（タイムラインの棒・カテゴリの並び・表の初めの並び）は金額。

```text
http://127.0.0.1:<port>/#days=7&x=model&y=cost&color=role&size=apiRequestCount
http://127.0.0.1:<port>/#x=inputTokens&y=outputTokens&xscale=linear&yscale=linear&align=xy
```

## 使用量の表の項目

| 項目 | id | 種類 | 中身と、初めの刻み方 |
|---|---|---|---|
| 時刻 | `time` | 時刻 | 10 分の枠（UTC）で束ね、束ねた行のうち遅い時刻 |
| モデル | `model` | カテゴリ | 合計の金額の大きい順に並ぶ |
| 役割 | `role` | カテゴリ | 合計の金額の大きい順に並ぶ |
| 課題 | `key` | カテゴリ | 合計の金額の大きい順に並ぶ |
| 圧縮の窓 | `compactWindow` | カテゴリ | 合計の金額の大きい順に並ぶ。セッションのラベル `tpm.compact-window` の字（無ければ「（無し）」） |
| セッション | `session` | カテゴリ | 合計の金額の大きい順に並ぶ |
| agent type | `agent` | カテゴリ | 合計の金額の大きい順に並ぶ |
| 金額 (USD) | `cost` | 数 | log。目盛りは `$1.2k` の形 |
| 1 リクエストあたりの金額 (USD) | `costPerResponse` | 数 | log。点の金額 ÷ 点のリクエスト数（リクエストは model への API リクエスト 1 つ。人のプロンプトではない）。目盛りは `$0.0005` の形、点の字は小数 3 桁（`$0.106`。0.001 ドルより小さければ 4 桁）。リクエスト数が 0 の点（castlist の使用量の行では起きない）は値が無く、字は「—」・log の軸では下の端・表で並べるといちばん小さい |
| cache 読みの金額 (USD) | `cacheReadCost` | 数 | log。金額の内訳（下の「金額の内訳」）のうち、cache の読みの額。目盛りは金額と同じ形、点の字は金額と同じで、0.0001 ドルより小さければ 6 桁（`$0.000005`） |
| cache 書きの金額 (USD) | `cacheWriteCost` | 数 | log。金額の内訳のうち、cache の書きの額（5 分の書きの額と 1 時間の書きの額の和） |
| 出力の金額 (USD) | `outputCost` | 数 | log。金額の内訳のうち、出力の額 |
| 入力の金額 (USD) | `inputCost` | 数 | log。金額の内訳のうち、入力の額（cache を通らない入力。1 点で 0.0001 ドルを下回る物が多い） |
| 入力トークン | `inputTokens` | 数 | log。目盛りは `12k`・`3.4M` の形 |
| 出力トークン | `outputTokens` | 数 | log |
| cache 読みトークン | `cacheReadTokens` | 数 | log |
| cache 書きトークン | `cacheWriteTokens` | 数 | log |
| リクエスト数 | `apiRequestCount` | 数 | log。点の API リクエスト（model に頼みを 1 つ送り、レスポンスを 1 つ受けること）の数。人のプロンプトの数ではない |
| 最大の total input tokens | `peakTotalInputTokens` | 数 | そのまま（等間隔）。total input tokens は、1 つの API リクエストで送った量（入力 ＋ cache 読み ＋ cache 書き。出力は入らない）。点の中で最も大きいリクエストの値を取る（点の中のリクエストの和ではない。和は金額に沿うが、この値は沿うとは限らない）。 |
| total input tokens の和 | `totalInputTokens` | 数 | log。点の中の API リクエストの total input tokens の和（castlist が行ごとに出した `totalInputTokens` を足す）。金額によく沿う量（読み直しの多いリクエストほど大きい） |
| 1 リクエストあたりの total input tokens | `totalInputTokensPerRequest` | 数 | そのまま（等間隔。最大の total input tokens と見比べる）。点の total input tokens の和 ÷ 点のリクエスト数（束ねた後に割る比。値は castlist の和から出し、heptascope は値を持たない）。和の無い点は値が無い |

- 「log」と書いた項目は、初めの刻み方が log。下の端は、金額が 0.001 ドル、1 リクエストあたりの金額が 0.0001 ドル、金額の内訳の 4 つが 0.000001 ドル、トークンとリクエスト数が 1（列の `floor`）。
- **金額の内訳**（cache 読みの金額・cache 書きの金額・出力の金額・入力の金額）は、castlist が frame に書く行の内訳（roster がリクエストごとに計算して送った物。どの行を frame に入れるかは castlist が決める）。点の 4 つの和は、点の金額に合う。単位は金額と同じ USD なので、金額・1 リクエストあたりの金額と、同じ尺度にそろえられる（トークンの項目とは、そろえられない）。
- **トークンの項目どうしをそろえた時**: そろうのはトークンの量で、1 トークンの値段ではない。cache の書きは読みより高いので、図で短く見える向きの差が、金額への効きまで小さいとは限らない。
- **最大の total input tokens** は、束ねた点の中の最大。大きい点ほど金額が高い、とは限らない（金額はリクエスト数にも依る）。

## ほかの表と、結んだ点

castlist は、出来事の表（`events`）と仕事の表（`work`）も返し、使用量の表との結びを 2 つ述べる。左の盤の「点の種類」で選ぶ。

| 点の種類 | 結び | 見られること |
|---|---|---|
| セッションごとの使用量と出来事の数（`usage-events`） | セッションの id。使用量のセッションをみな残す | 出来事の多いセッションと金額 |
| セッションごとの使用量と仕事（`usage-work`） | 同じ | 横に金額、縦に仕事の比（例 差し戻しの率） |

## 行が届く遅れ

castlist の使用量の行は、送り手がまとめて送るので、遅れて届く（いつ送るかは送り手が決める。roster の送り方は、roster の docs の「[トークンの使用量](https://uraitakahito.github.io/roster/protocol/#トークンの使用量)」）。行の時刻は、送り手の 10 分の枠の中の最後のリクエストの時刻なので、直近の行は、まだ届いていないことがある（送り手が roster なら、遅れは 1 時間を越えうる。その時、1 時間の期間では行が無い旨の字が出ることがあり、1 日の期間でも終わりの 1〜2 時間ほどは薄い）。
