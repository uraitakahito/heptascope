# サーバーの API

hexascope のサーバーが答えるパスのうち、画面が読む 3 つ（`/api/frame`・`/api/sources`・`/api/config`）の決まり。パスの一覧とアクセス制御は [概要](index.md)。

## `/api/frame`

```text
GET /api/frame?from=<RFC 3339>&to=<RFC 3339>[&source=<名>][&table=<表の名>][&next=<頁の印>]
```

設定 `HEXASCOPE_SOURCES` に書いたデータソースを、聞かれるたびに読んで、その frame（[受け渡し](protocol.md) の `hexascope/1`）を中継する。画面は、これを読む。

- データソースは、受け渡しの frame をそのまま返す物。作り方は [データソースを作る](sources.md)、設定の書き方は [動かす](run.md) の「設定」。
- hexascope は行を作らず、覚えない（控えも cache も持たない）。

### 引数

| 引数 | 要るか | 中身 |
|---|---|---|
| `from`・`to` | 要る | 時刻の窓 `[from, to)`（始めは含み、終わりは含まない）。どの時刻の列で窓に入れるかは、データソースが決める |
| `source` | 任意 | データソースの名。無ければ、既定のデータソースへ回す |
| `table` | 任意 | 表の名。英小文字・数字・`-` の名 |
| `next` | 任意 | 頁の印。書けば、その頁から辿る（下の「頁を辿る」） |

- 既定のデータソースは、設定 `HEXASCOPE_DEFAULT_SOURCE` の名。設定が無ければ `HEXASCOPE_SOURCES` に初めに書いた名。
- 時刻の帯（`+09:00` など）を付ける時は、URL では `+` を `%2B` と書く。

### データソースへの問い

hexascope は、聞かれるたびにデータソースへ次を送る（答えに `next` があれば、続きの頁も。下の「頁を辿る」）。

```text
GET <データソースのパス>?from=…&to=…[&table=…][&next=…]
```

- `from`・`to` は UTC のミリ秒にそろえた字（ミリ秒より下は切る）。
- `table`・`next` は、問いに書かれた時だけ、もらった字のまま渡す。
- 送る header は `Host` と `Accept` だけ。`Host` は聞く先の `<host>:<port>` のまま（設定 `HEXASCOPE_SOURCE_HOSTS` にそのデータソースの字があれば、その字）。browser から来た header（`Origin`・`Cookie` など）は渡さない。
- 移した先（3xx）へは、ついて行かない。
- データソースには `GET` しか送らない。

### 答えを返す前に確かめること

返った本文は、次をみな確かめてから、字を変えずに返す。

- 型が `application/json`（`; charset=utf-8` などの引数は可）。
- 受け渡しの形（`hexascope/1`）として読める。
- 問いと合う:
  - frame の `source.name` が設定の名と同じ。
  - `from`・`to` が問いと同じ時刻。字でなく時刻で比べる（`+09:00` の字やミリ秒を書かない字でもよい）。
  - 問いに `table` を書いた時は、frame の `table` が同じ。

返す答え:

- `application/json`・`Cache-Control: no-store`。`Accept-Encoding: gzip` の問いには gzip。
- 頁を継いだ時は、列の値の字を変えずに継ぐ。

覚える物:

- 行は覚えない。
- 覚えるのは、データソースごとに最後に読めた（問いと合った）frame の題 `source.title` と表の一覧（手がかりの `tables`）だけ。題や一覧の無い frame を読んでも、前の物を消さない。
- 覚えた物は、下の「`/api/sources`」の `title`・`tables` に出す。memory に持つだけで、起こし直すと消える。

### frame が持つ物

- 列・手がかり・用語の項（列の `term`）・値からの link（列の `links`）・解説の結び（`hints.explain`）は、みなデータソースの frame が持つ（hexascope の設定では足さない）。
- `hints.explain` の `docs` は、設定 `HEXASCOPE_AGENT_DOCS_URL` の URL と同じ時だけ画面が使う（[受け渡し](protocol.md) の「手がかり」）。

### 誤り

| 状態 | `code` | 当たる時 |
|---|---|---|
| 404 `NotFound` | `errors.source.unknown` | 知らないデータソースの名。設定 `HEXASCOPE_SOURCE_ALIASES` の前の名も、知らない名 |
| 400 `ValidationException` | | 引数の誤り: `from`・`to` が無い・RFC 3339 として読めない・UTC に直すと年が 0〜9999 に収まらない・366 日を超える（下の「上限」） |
| 400 | `errors.source.table` | `table` が英小文字・数字・`-` の名でない |
| 502 `BadGateway` | `errors.source.upstream` | データソースに聞けない: つながらない・期限までに読み終えない・`200` でない答え（404・410・401・403・429 などの 4xx も） |
| 502 | `errors.source.refused` | データソースが、問いの中身を断る番号（400・413・414・422）で答えた |
| 502 | `errors.source.tooLarge` | 答えが大きすぎる |
| 502 | `errors.source.type` | 型が `application/json` でない |
| 502 | `errors.source.invalid` | frame として読めない |
| 502 | `errors.source.mismatch` | 問いと合わない |
| 503 `Unavailable` | `errors.source.waited`・`errors.source.busy` | 並ぶ内に期限が来た・並びが埋まっている（下の「上限」） |

- 知らない名と引数の誤りは、データソースに聞かない。知らない名は、引数の誤りより先に見る。
- server は前の名を今の名に読み替えない。読み替えるのは画面。
- 1 頁目で期限が来ても、並んだ長さの方が長ければ 503（下の「上限」）。
- `errors.source.refused` の `values.n` は、データソースの答えた状態の番号。長い期間を断るデータソースがある。パスが無い・アクセス制御・混みの 4xx は、短い期間では直らないので含めない。
- 訳は記録に 1 行残し、答えにはデータソースの字（誤りの字・聞く先）を出さない。

### そのほか

- 画面は、データソースを直に読まない（読むのは server）。だから CSP は変わらない。
- 前のパス `GET /api/rows` は無い（404）。

### 上限

| 上限 | 数 | 当たった時 |
|---|---|---|
| 1 度に聞ける期間（`to − from`） | 366 日 | 400 `ValidationException`（`errors.rows.tooLong`） |
| データソースを読む全体の時間 | 15 秒 | 1 頁目なら 502 `BadGateway`（注 1）。続きの頁なら、読めた頁までを `truncatedBy: "time"` で返す |
| `/api/frame` の 1 つの問い合わせ | 20 秒（ほかのパスは 5 秒） | 503 `Unavailable` |
| 頁 1 つの本文 | 4 MiB（注 2） | 502 `BadGateway` |
| 継ぐ行 | 10 万（頁の境で数える） | そこまでの行を `truncatedBy: "pages"` で返す |
| 辿る頁 | 64 | 行と同じ |
| 継いだ本文の大きさ | 48 MiB（注 3） | そこまでの行を `truncatedBy: "size"` で返す |
| 同時にデータソースを読む問い | データソースみなで 1 度に 1 つ（注 4） | 並んだ順に読む |
| 継いだ答えを送り先が読み終えるまで | 5 秒（継ぎ終えた時から数える） | 本文を途中で切る（注 5） |
| 並んで待つ問い | データソースみなで 8 つ | 9 つ目は待たせずに 503 `Unavailable`（`errors.source.busy`） |

表の注:

1. 全体の時間は、並んで待つ時間・つなぐ・どの頁も読み終えるまでで、問いを受けた時から数える。並ぶ内に期限が来れば 503 `Unavailable`（`errors.source.waited`）。1 頁目を読む内に来ても、並んで待った長さが読んだ長さより長ければ、期限を使ったのは並びなので 503。
2. データソースごと。読みながら数える。大きさを言う答えは読む前に断る。
3. 次の頁が 4 MiB でも越えない時だけ、続きを読む。1 行の長いデータソースは、行の上限より先にここに届く（1 行 2 KiB ほどなら 2 万 4 千行ほど）。22 列・1 行 266 byte ほど・1 頁 3.5 MiB の行は、8 頁・109,600 行・27.9 MiB で、先に行の上限に届く。
4. どのデータソースへの問いも、1 つの並びで待つ。頁を辿る問いは、みな読み終えるまで順を握り、継いだ答えは、画面へ流し終えるまで握る。
5. 接続を誤りで終え、持っていた頁を捨てて、順を次の問いへ回す。読まずに止まった送り先が、データソースへの問いをみな止め続けないため。

切れた答え（`truncated: true`）は、誤りではない。期間を狭めて聞き直せば、全部が読める。

#### memory を抑える

並びをデータソースみなで 1 つにし、頁 1 つを 4 MiB までにするのは、server の memory を抑えるため。同時に持つデータソースの答えと、それを確かめるために読んだ frame は 1 つ分だけ。

memory の山は、試験 `rows_memory` の 2 つで測る（流し方は [開発](development.md) の「道具」）。2026-12-12 に測った山:

| 試験 | 山 |
|---|---|
| `上限ちょうどの_frame_を返すデータソースを続けて読んだ時の_memory_の山` | 18.8 MiB |
| `頁で返すデータソースを上限まで辿った時の_memory_の山` | 64.0 MiB（12 頁・47.6 MiB を継いだ時。22 列の行を行の上限まで読んだ時は 42.3 MiB） |

container の memory 200 MiB に余りを残す。

### 頁を辿る

答えに `next`（頁の印）があれば、hexascope は同じ問い（`from`・`to`・`table`）に `next` を付けて続きを聞き、`next` の無い頁まで辿って、列ごとに継いだ 1 つの frame を返す。画面は頁を知らない。辿るかどうかの設定は無い。

- **確かめ**: 頁ごとに、上の確かめ（型・受け渡しの形・問いと合うか）をする。2 頁目からは、列の記述（本文に書かれたままの `fields`。hexascope の知らない型の列も含む）と表の名（`table`。問いに書かれていない時も）が 1 頁目と同じかも見る。
- **続きが読めない時**: 続きの頁が読めない・合わない・聞けない時は、1 頁目と同じ 502。読めた頁の行も返さない（切れた印の無い途中までを見せないため）。
- **継ぎ方**: 継いだ frame の題・列・手がかり・`asOf` などは 1 頁目の物。値は、頁の本文の列の中身の字を、変えずに頁の順に並べる（数の字の書き方も、そのまま）。`next` の無い 1 頁だけの答えは、今までどおり本文をそのまま返す。継ぐ頁の本文に `values` が 2 度書かれていれば、列を切り出せないので 502。
- **上限に届いた時**: 上の表の上限（行・頁・継いだ大きさ・全体の時間）に届いたら、頁の境で止める（読んだ頁は捨てず、頁の途中では切らない）。答えは 200 で、`truncated: true`・`truncatedBy`（`pages`・`size`・`time`）と、最後に読めた頁の `next`（続きの頁の印）を付ける。
- **データソースが切った時**: データソースが自分で切った頁（`truncated: true`）に当たったら、そこで止め、その印・訳・`next` をそのまま返す。
- **途中から**: 問いに `next` を書けば、その頁から辿る。
- **記録**: 2 頁以上読んだ時と、hexascope が切った時は、記録に 1 行残す（`データソースの頁を辿った`。`source`・`pages`・`rows`・`bytes`・`end`）。

## `/api/sources`

```text
GET /api/sources
```

データソースの一覧を返す。`application/json` で、`Cache-Control: no-store`。

```json
{
  "sources": [
    {
      "name": "<名>",
      "kind": "external",
      "title": {"ja": "<題>", "en": "<title>"},
      "tables": [
        {"name": "<表の名>", "label": {"ja": "<表の題>", "en": "<label>"}}
      ]
    },
    {"name": "<名>", "kind": "external"}
  ],
  "default": "<既定のデータソースの名>",
  "aliases": {"<前の名>": "<今の名>"}
}
```

| 欄 | 中身 |
|---|---|
| `sources` | 設定 `HEXASCOPE_SOURCES` に書いた順 |
| `kind` | どれも `external`（0.31.x までの `builtin` は無い） |
| `default` | 既定のデータソースの名。いつも書く |
| `tables` | データソースの表の一覧（任意） |
| `title` | データソースの題（任意） |
| `aliases` | 前の名から今の名への組（任意） |

- **聞く先の URL は出さない**: 画面はデータソースを直に読まないので要らず、中の host と port を外に見せない。
- **`default`**: `source` の無い `/api/frame` が回る先。設定 `HEXASCOPE_DEFAULT_SOURCE`。無ければ `sources` の初めの名。
- **`tables`**: 形は [受け渡し](protocol.md) の「表と結び」。並びの初めが既定の表。設定に書かず、データソースが frame の手がかり `tables` で述べる。server がそのデータソースから最後に読めた（問いと合った）、表の一覧を述べた frame の物を書く。まだ読めていないデータソースと、表の一覧を述べないデータソースには書かない。
- **`title`**: server がそのデータソースから最後に読めた（問いと合った）、題の在る frame の題（`source.title`。字の在る言語だけ）。まだ読めていないデータソースと、題の無い frame しか読めていないデータソースには書かない。画面は、切り替えの button に題を出す（[画面](ui.md) の「データソース」）。
- `title` も `tables` も memory に持つだけで、起こし直すと消える。
- **`aliases`**: 設定 `HEXASCOPE_SOURCE_ALIASES` の前の名から今の名への組（`{"前の名": "今の名", …}`）。設定が無ければ書かない。server は前の名で中継しない（`/api/frame?source=<前の名>` は 404 `errors.source.unknown`）。画面が、入口の URL の `#source=<前の名>` を今の名で開く。

## `/api/config`

```text
GET /api/config
```

画面に渡す設定を返す。`application/json` で、`Cache-Control: no-store`。

```json
{"agentDocs": "<agent type の解説の JSON の URL>"}
```

- `agentDocs` は、環境変数 `HEXASCOPE_AGENT_DOCS_URL`。無ければ `null`。
- hexascope は解説を中継も保存もしない。画面が、この URL（roster の docs の `agents.json`。GitHub Pages は `Access-Control-Allow-Origin: *` を返す）をブラウザから直に読む。
