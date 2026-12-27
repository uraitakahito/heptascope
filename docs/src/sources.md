# データソースを作る

heptascope に、新しいデータソースを見せたい人向けの手引き。形の決まりは [受け渡し](protocol.md)。ここには、作り方と確かめ方を置く。

## いちばん小さいデータソース

時刻・名の項目 1 つ・数の項目 1 つのデータソース。`GET` に、窓 `[from, to)` の行を frame で返すだけでよい。

```json
{
  "protocol": "heptascope/1",
  "source": {"name": "ci-runs", "title": {"ja": "CI の回", "en": "CI runs"}},
  "from": "2026-12-01T00:00:00.000Z",
  "to": "2026-12-08T00:00:00.000Z",
  "fields": [
    {"name": "time", "type": "datetime", "role": "time"},
    {"name": "repo", "type": "string", "role": "dimension"},
    {"name": "minutes", "type": "number", "role": "measure", "unit": "min", "log": true}
  ],
  "values": [
    ["2026-12-01T09:00:00.000Z", "2026-12-01T09:30:00.000Z"],
    ["uraitakahito/heptascope", "uraitakahito/webapp"],
    [12.5, 4.0]
  ]
}
```

同じ物: [`protocol/example-minimal.json`](protocol/example-minimal.json)

- これで、散布図（横 = 時刻・縦 = 分・色 = repo）と、空間・タイムライン・表・字の絞りが、そのまま使える。
- `hints` を書かなければ、heptascope の一般の決め方で初めの割り当てを選ぶ。

## 列の意味の選び方

| 列の中身 | 書き方 |
|---|---|
| 時刻（窓に入れる時刻） | `"role": "time"`。行を枠で束ねたいなら `"bucket": "PT10M"` など |
| 名（誰・何・どこ） | `"role": "dimension"`。束ねる時に分けたい名は `"key": true`、束ねた点で遅い行の名を出せばよい物は書かない（`latest`） |
| 足せる数（金額・回数・時間の和） | `"role": "measure", "aggregate": "sum"`（既定） |
| 最大・最小に意味がある数（いちばん長い待ち時間・最低の気温など） | `"aggregate": "max"`・`"min"` |
| 比（1 個あたりの売り上げ・失敗率） | 分子と分母を足せる数の列で送り、比の列は `"aggregate": {"ratio": ["分子", "分母"]}`。比の列の値は送らない（`null`） |
| 足せない数（中央値・分位） | `"aggregate": "median"`。heptascope は束ねが起きた点で値を出さないので、要る細かさでデータソースが出す |
| 金額 | `"currency": "USD"`（`unit` は書かない） |
| ほかの単位 | `"unit"` に UCUM の字（`h`・`min`・`By`・`{item}` など）。同じ字の数の軸どうしは、1 単位の長さをそろえられる |
| 桁の幅が広い数 | `"log": true`（初めの軸を log に） |

見せる名は `label`（`ja`・`en`）に書く（書かなければ、列の id がそのまま出る）。画面の項目の並びは、`fields` の並び。意味はデータソースが持つ（heptascope はデータも意味も持たない）。

### 用語集と結ぶ

列の意味を用語集の項で説明しているなら、列に `term`（項の画面の絶対 URL）を書く。1 行の説明は `description`。

```json
{"name": "count", "type": "integer", "role": "measure", "unit": "{item}",
 "label": {"ja": "個数"},
 "description": {"ja": "行にまとめた、売れた品の数"},
 "term": "https://docs.example/glossary/item-count"}
```

- link の行き先を書くのはデータソース（データの持ち主）。heptascope は、データソースも用語集の道具も知らずに、列の `term` を link にするだけ（新しい tab で開き、先を読まない）。
- 受けるのは、scheme が小文字の `http://` か `https://` の絶対 URL で、host（と port）が ASCII の字だけの物（国際化した domain は punycode の `xn--` で書く）。利用者の名（`@`）・`%` の入った host、空白・制御の字・見えない書式の字・`\` を含む URL は受けない（画面が見せる host と開く host がずれないため。決まりの全部は [受け渡し](protocol.md) の「列」の `term`）。受けない物は `term` だけを捨てる（列は読む）。JSON Schema の `term` の型も同じ決まり。
- 用語集を持たないデータソースは、書かない。画面は、`term` の無い列に「用語なし」と出す。

### 値から記録へ結ぶ

点の値（課題・repo・run の id など）ごとに、その値の記録の画面があるなら、列に `links`（値を埋める URL の型）を書く。選んだ点の右の盤の、その項目の値の下に link が出て、押すと新しい tab で開く。

```json
{"name": "issue", "type": "string", "role": "dimension",
 "label": {"ja": "課題"},
 "links": [{"url": "https://tracker.example/issues/{issue}",
            "label": {"ja": "課題の記録", "en": "Issue history"},
            "except": ["(none)"]}]}
```

同じ物: [`protocol/example-issues.json`](protocol/example-issues.json)（`except` は無い）

- link の行き先を書くのはデータソース（`term` と同じ）。heptascope は行き先を知らずに、型に値を埋めて開くだけ。
- `{列の名}` には、同じ frame の名の項目（`dimension`）の字か整数の列の名を書く（量の列は受けない）。名で重なりうる物は、隠した id の列（`hidden`）を置き字にしてよい。
- 置き字は path・query・fragment にだけ置ける（host に置いた型は受けない）。値は heptascope が逃がすので、データソースは逃がさずに書く。
- 「値の無い」を字（`(none)` など）で書くデータソースは、その字を `except` に書く（その点には link を出さない）。
- 決まりの全部は [受け渡し](protocol.md) の「列」の `links`。

## 手がかりの書き方

```json
"hints": {
  "defaults": {"scatter": {"x": "time", "y": "minutes", "color": "repo"}},
  "primary": "minutes",
  "views": ["scatter", "space"]
}
```

- 初めの見え方だけを決める。見る人の選びと URL の `#` が、いつも勝つ。
- 値の意味（1 行の解説と link）は、手がかりでなく列の `valueNotes` に書く（[受け渡し](protocol.md) の「値の解説」）。
- 行が足されるだけの表（記録・log のように、書いた行の `time` と値が後から替わらず、行を消さない表）なら、`"appendOnly": true` を書く。画面は、自動の読み直しで、持つ答えの終わりから 3 時間遡った時刻から今までだけを読み、持つ行と継ぐので、データソースの重さが減る（6 時間ごとに 1 度は期間の全部を読む）。書くのは、列の記述（`fields`。名・型・役・見せる字・`valueNotes` も）が窓に依らず同じ表だけ（窓ごとに違うと、画面は継がずに次を全部の読みにするので、減らない）。行が後から替わる表（課題を「更新した時刻」で返す表など）には書かない（同じ行が 2 度数えられる）。表の作りを替えたら、語を外す（次の読み足しで、画面は全部の読みに戻る）。行が 3 時間より遅れて届くことがあれば、その行は次の全部の読みまで画面に出ない（[受け渡し](protocol.md) の「手がかり」の `appendOnly`）。

## 例: 店の売り上げ

[画面](ui.md) のページが例に使う、架空の「店の売り上げ」の frame。名・説明・値の解説・初めの割り当てを、どれも frame に書く。

```json
{
  "protocol": "heptascope/1",
  "source": {"name": "shops", "title": {"ja": "店の売り上げ", "en": "Shop sales"}},
  "from": "2026-12-01T00:00:00.000Z",
  "to": "2026-12-08T00:00:00.000Z",
  "fields": [
    {"name": "time", "type": "datetime", "role": "time", "bucket": "PT1H", "label": {"ja": "時刻", "en": "Time"}},
    {"name": "region", "type": "string", "role": "dimension", "key": true, "label": {"ja": "地域", "en": "Region"}},
    {"name": "shop", "type": "string", "role": "dimension", "label": {"ja": "店", "en": "Shop"},
     "valueNotes": {
       "page": "https://docs.example/shops/",
       "items": {"east": {"text": {"ja": "駅の東口の店。", "en": "The shop by the east exit."},
                          "url": "https://docs.example/shops/#east"}}}},
    {"name": "shopId", "type": "string", "role": "dimension", "key": true, "entity": "shop", "hidden": true, "label": {"ja": "店の id", "en": "Shop id"}},
    {"name": "sales", "type": "number", "role": "measure", "currency": "USD", "log": true, "label": {"ja": "売り上げ (USD)", "en": "Sales (USD)"}},
    {"name": "count", "type": "integer", "role": "measure", "unit": "{item}", "log": true, "label": {"ja": "個数", "en": "Items"}},
    {"name": "unitPrice", "type": "number", "role": "measure", "currency": "USD",
     "aggregate": {"ratio": ["sales", "count"]},
     "label": {"ja": "1 個あたりの売り上げ (USD)", "en": "Sales per item (USD)"},
     "description": {"ja": "売り上げ ÷ 個数", "en": "Sales ÷ items"}}
  ],
  "values": [
    ["2026-12-01T09:10:00.000Z", "2026-12-01T09:40:00.000Z", "2026-12-01T10:20:00.000Z"],
    ["north", "north", "south"],
    ["east", "east", "harbor"],
    ["s-1", "s-1", "s-2"],
    [120.0, 80.0, 45.5],
    [10, 6, 3],
    [null, null, null]
  ],
  "hints": {
    "defaults": {"scatter": {"x": "time", "y": "sales", "color": "region", "size": "count"}},
    "primary": "sales"
  }
}
```

| frame に書いた物 | 画面で起きること | 書かないと |
|---|---|---|
| `label` | 項目の選び・軸・凡例・吹き出し・右の盤・表に、その名が出る | 列の id（`sales`）が、そのまま出る |
| `description` | 項目の選びと大きさの凡例の名にカーソルを乗せると、1 行の説明が出る | 何も出ない |
| `valueNotes` | 店が `east` の点の吹き出しと右の盤に、解説が出る。右の盤には、詳しいページへの link も出る。解説の無い `harbor` には「解説なし」と、解説の全体のページ（`page`）への link が出る | 値の字だけが出る |
| `hints.defaults` | 散布図が、その割り当てで始まる。空間のように書いていない図は、一般の決め方で選ぶ（[画面](ui.md) の「項目」） | どの図も、一般の決め方で選ぶ |
| `hints.primary` | タイムラインの棒とカテゴリの並びが、売り上げで決まる | 点の数で決まる |
| `key` と `bucket` | 同じ地域・同じ店の id・同じ 1 時間の行が、1 点にまとまる（上の 3 行は 2 点になる） | どちらも書かなければ、行ごとに 1 点 |
| `shopId` の `hidden` と `entity` | 名の同じ店が 2 つ在っても、id で別の点になる。id は選びにも表にも出ず、左の盤の「1 点」の行には、`entity` と同じ名の列の名（店）で出る | `hidden` が無ければ、id も項目として出る。`entity` が無ければ、「1 点」の行に「店の id」と出る |
| 列の並び | 項目の選び・吹き出し・右の盤・表の並びになる。見てほしい項目を先に書く | — |

## ほかの表と結ぶ

ほかの表（同じデータソースの別の表でも、別のデータソースの表でも）と、同じ鍵で結んで見せたい時は、鍵の列に `entity`（何の鍵か）を書き、手がかりの `joined` で結びに名を付ける。決まりの全部は [受け渡し](protocol.md) の「表と結び」。

```json
"fields": [
  {"name": "issue", "type": "string", "role": "dimension", "key": true, "entity": "issue"},
  {"name": "points", "type": "integer", "role": "measure", "unit": "{point}"}
],
"hints": {
  "primary": "points",
  "joined": [
    {"id": "issue-events", "label": {"ja": "課題ごとの見積もりと出来事"},
     "tables": [{"source": "tracker", "table": "issues"}, {"source": "tracker", "table": "events"}],
     "on": "issue", "require": {"left": 0}}
  ]
}
```

同じ物（2 つの表）: [`protocol/example-issues.json`](protocol/example-issues.json)・[`protocol/example-events.json`](protocol/example-events.json)

- 結ぶ相手の表の列にも、同じ `entity` の名を書く（名がそろわないと結ばれない）。`entity` は `dimension` の列だけに書く。
- heptascope は、名を付けた結びだけを結ぶ。表ごとに鍵で束ねてから結ぶので、数は二重に足されない。
- 結べなかった物（鍵の無い行・相手の無い鍵）は、その表の主の量（`primary`）で数えて画面に出る。

### 結びの選び方

- **どの点を残すか**（`require`）: 片方の表の鍵をみな残し、もう片方の値を付けるだけなら `{"left": n}`（n は `tables` の並びで 0 から。例: 課題をみな残して出来事の数を付ける）。どの表にも鍵が在る点だけなら `"all"`、どれかに在れば点にするなら `"any"`。迷ったら、主の表を `left` にする。
- **期間の絞り**（`tables` の項の `within`）: データソースが自分の時刻の列で窓に入れて返した行と、結びで見たい行が違う時だけ書く（例: 課題を「更新した時刻」で返すが、結びでは「この窓に作った課題」だけを見るなら、作った時刻の列の名）。書かない表は、返した行をみな使う。
- **だれが述べるか**: 結びは、結ぶ表のどれかの frame の手がかりに書く（自分の表を含む結びだけ）。2 つの表に書くなら、中身をみな同じにする（違えば、heptascope はその結びを捨てる）。
- **同じデータソースの別の表**: 1 つのデータソースが表をいくつか持つなら、引数 `?table=<名>` で表を返し分け、frame の `table` に名を書く。既定の表（`?table=` が無い時の表）は 1 つに決める。表の一覧は、どの表の frame にも、手がかりの `tables` に書く（`"tables": [{"name": "issues", "label": {"ja": "課題", "en": "Issues"}}, {"name": "events"}]`。並びの初めが既定の表。heptascope の設定には書かない）。書くと、表の名を書かない結びの項と、表の名を名乗る frame を、heptascope が同じ表と照らせる（[受け渡し](protocol.md) の「表と結び」）。たとえば castlist の frame の口は、使用量（`usage`。既定）・出来事（`events`）・仕事（`work`）の 3 つを持ち、結び `usage-events`（セッションごとの使用量と出来事の数）と `usage-work`（セッションごとの使用量と仕事）を述べる。
- **鍵の型**: 結ぶ表どうしで、`entity` の列の型（`string`・`integer`）をそろえる（型が違えば、`"7"` と `7` は別の鍵）。

### 結びの確かめ方

1. 結ぶ表をみな `GET /api/frame?source=<名>&table=<表>&from=…&to=…` で読み、どれも 200 で、鍵の列に同じ `entity` があるかを見る。
2. 画面を開き、左の盤の「点の種類」に結びの名が出るかを見る（`document.body` の `data-kinds` に結びの `id`）。出なければ、結びを述べた表がデータソースの既定の表か、結びの形が定めに合うかを見る。
3. 結びを押すか `#points=<結びの id>` で開き、`data-kind` が `joined`・`data-joined` が結びの `id` になるか、`data-join-failure` が空かを見る。描けなければ、帯か中央に訳が出る（表を読めない・鍵の列が無い・期間の絞りの列が無い など。[画面](ui.md) の「点の種類」）。
4. 結べなかった物の注（`data-unmatched`）で、鍵の無い行と相手の無い鍵が思った数かを見る。

<a id="頁と上限"></a>

## ページと上限

- 行が多ければ、答えに `next`（ページの印）を付ける。heptascope（server）が、同じ問い（`from`・`to`・`table`）に `&next=<印>` を付けて次のページを聞き、`next` の無いページまで辿って、列ごとに継いだ 1 つの frame を画面に返す。印の中身はデータソースが決める（heptascope は読まずに、そのまま渡す）。
- ページはどれも、1 ページ目と同じ問いに合う frame にする（`source.name`・`from`・`to`・`table` が同じ）。列の記述（`fields`）は、どのページも 1 ページ目と同じにする（違えば、heptascope は答えを「読めない」とする）。画面に届く題・列・手がかり（`hints`）・`asOf` は 1 ページ目の物なので、続きのページでは省かずに同じ物を書くか、列のほかは書かなくてよい物だけを省く。ページの間で行が抜けたり重なったりしないように、印はデータソースの側で決まった順（時刻と通し番号 など）の位置にする。
- heptascope は、ページ 1 つの大きさ（4 MiB）・読む全体の時間（15 秒。どのページも合わせて）・同時に読む数（データソースみなで 1 つ。並ぶのは 8 つまで）に上限を持つ。1 ページ目で超えれば、そのデータソースだけを「読めない」（502・503）にする。辿る内に、行（10 万）・ページ（64）・継いだ大きさ（48 MiB）・全体の時間に届けば、ページの境で止め、そこまでの行を「途中まで」（`truncated: true`。訳 `truncatedBy` は `pages`・`size`・`time`）で返す。数は [サーバーの API](api-reference/index.md) の「[上限](api-reference/index.md#section/上限)」。1 ページを 4 MiB より小さく保ち、大きい期間はページに分けるか、自分の上限で切る。
- データソースが自分の上限で切った時は、`"truncated": true` を付ける。heptascope は、そのページで辿るのを止め、その印と訳（`truncatedBy`）と `next` を、そのまま画面に返す。

## 守り

- データソースは `GET` だけを受ければよい（heptascope は書き込まない）。
- heptascope の server は、データソースの答えを覚えない（控えも cache も持たない）。画面は、表示中だけ受け取り、表示している間だけ読んだ行を memory に持つ（`appendOnly` の表は続きだけを読む。閉じれば消える）。覚えるのは、最後に読めた、題の在る frame の題（`source.title`。画面のデータソースの切り替えの button に出す）と、最後に読めた frame が述べた表の一覧（手がかりの `tables`。結びの表を照らす）だけ（行は覚えない。起こし直すと消える）。
- 答えに秘密（token・個人の情報）を入れない。画面に出る物は、見る人みなが見る。
- 見せる字（題・列の見出し・字の値など）に、画面から消える字（制御の字・幅の無い字・向きの字など）を入れない。画面は描く前に `[U+200B]` の形の印に替え、長い字は切る（[受け渡し](protocol.md) の「画面に出す字」）。絵文字の異体字の選び（U+FE0F）や ZWJ（U+200D）でつなぐ絵文字も、印が出て、つながらずに描かれる。人が書いた字（名・題）を値に載せるデータソースは、この印で、同じに見える別の値を見分けられる。

## heptascope に足す

1. データソースを、heptascope の container から届く所で動かす（同じ network の container なら、container の名で届く。名の形は container の道具で違う: [動かす](run.md) の「container の道具」）。データソースは `http://` で `GET` を受ければよい（`https://` は受けない）。
2. heptascope の設定 `HEPTASCOPE_SOURCES` に `名=http://<host>:<port>/<path>` を書く（いくつもなら `,` で並べる）。名は frame の `source.name` と同じ字にする（英小文字・数字・`-`。違えば、heptascope は答えを「問いと合わない」として 502 にする）。パスは無くてよい（段に `.`・`..`・空（`//`）は置けない）。`?`（引数）は書けないので、データソースのパスは引数無しで決める。
3. heptascope を起こし直す（設定は起きる時に 1 度読む。形が違えば、訳を出して起きない）。起きた時の行の `sources=` に名が出る（`HEPTASCOPE_SOURCE_HOSTS` で送る Host を替えた物は `名(host=<字>)`）。
4. `GET /api/sources` に名が出て、`GET /api/frame?source=<名>&from=…&to=…` がデータソースの frame を返すかを見る。画面では、左の盤の頭の「データソース」でデータソースの button（一度読めた後は frame の題、読む前は名）を押すか、`#source=<名>` で開くと、そのデータソースを読む（[画面](ui.md) の「データソース」）（書き方の決まりと誤りの訳は [動かす](run.md) の「設定」と [サーバーの API](api-reference/index.md) の「[`/api/frame`](api-reference/index.md#operation/frame)」）。

- heptascope は、データソースに `Host: <host>:<port>`（設定に書いた字のまま。設定 `HEPTASCOPE_SOURCE_HOSTS` にそのデータソースの名で書けば、その字）と `Accept: application/json` だけを送る。`Host` で名を確かめるデータソース（castlist の frame の口など、`Host` が `127.0.0.1`・`localhost` でない要求を断る物）には、`HEPTASCOPE_SOURCE_HOSTS` に受ける字（例 `<名>=127.0.0.1`）を書く。データソースは、見る人の browser の header（`Cookie` など）を受けない。
- 答えは `200` で、`Content-Type: application/json`（`; charset=utf-8` などの引数は可）にする。
- frame は問いに合わせる: `source.name` は設定の名、`from`・`to` は問いの `from`・`to` と同じ時刻（字はデータソースがそろえてよい。`2026-12-01T09:00:00+09:00` と `2026-12-01T00:00:00.000Z` は同じ）、問いに `table` があれば、frame の `table` に同じ名を書く。
- データソースが `200` でない答え・移した先（3xx）・型の違う答え・frame として読めない答え・問いと合わない frame を返すと、heptascope は 502 にする（データソースの誤りの字は画面に出さない。訳は heptascope の記録に残る）。問いの中身を断る番号（400・413・414・422）は、データソースが問いを断ったとして `errors.source.refused` と状態の番号を返し、画面は「（名）が、この問いを断りました（番号）」と、短い期間で読み直す訳を出す。長い期間を断るデータソースは、400（か 422）で答えればよい。404・410（パスが無い）・401・403（アクセス制御）・429（混み）などのほかの 4xx は、短い期間では直らないので「（名）に届きません」と同じ扱い（設定の URL とアクセス制御を疑う）。
- データソースの名を替える時は、heptascope の設定 `HEPTASCOPE_SOURCE_ALIASES` に `前の名=今の名` を書くと、前の名を書いた画面の URL（`#source=<前の名>`）が今の名で開く（[動かす](run.md) の「設定」）。

## 確かめ方

1. frame が形に合うかを、JSON Schema（[`protocol/heptascope-1.schema.json`](protocol/heptascope-1.schema.json)）で確かめる。例: `check-jsonschema --schemafile heptascope-1.schema.json answer.json`。
2. 列の数と `values` の数、各列の長さが同じかを見る（JSON Schema では書けないので、heptascope が確かめ、合わなければ「読めない」にする）。
3. 手元の heptascope に向けて（上の「heptascope に足す」）、`/api/frame?source=<名>` が 200 で frame を返すかを見る。画面を `#source=<名>` で開き、`document.body` の `data-source` がその名で、`data-state` が `ready` になるか（読めなければ「（名）に届きません」）を見る。
