# heptascope

表の形のデータを、見る人が選んだ項目（軸・色・大きさ・形）に当てて、散布図と回せる 3D の空間で見比べる道具。データは持たない。データソース（決まった形の JSON を返す、あなたのサーバー）から、見ている間だけ受け取る。項目の名・説明・値の解説も、データソースが渡した物をそのまま出すので、どのデータでも同じように使える。

heptascope の hepta は 7。3D の空間で 1 つの点に同時に乗る 7 つ（X・Y・Z・色・大きさ・形・時刻）から名付けた。名付けた時（2026 年 12 月）の数で、後で乗る物が増えても減っても、名は変えない。0.34.0 までの名は hexascope。

> [!IMPORTANT]
> **heptascope はデータを持たない**（表示と分析に特化する）。
>
> - heptascope が持つのは、画面の言葉（`crates/app/locales/*.ftl`）・計算の仕方・URL の設定だけ。
> - 値とその意味（行・項目の名と説明・値の解説など）は、持ち主（データソース）から、表示中だけ受け取って出す。控えも cache も写しも手元には残さない。
> - 新しい項目や解説を足す時も、この決まりを守る。持ち主の側に置き、heptascope は読む。

## 仕組み

```text
ブラウザ（画面） ──GET /api/frame──▶ heptascope のサーバー ──GET <データソースのパス>──▶ データソース
```

- 画面は Rust と WebAssembly で作り、heptascope のサーバーが配る。
- データは、設定に書いたデータソースから読む。データソースは、受け渡しの frame を返す口（作り方は [データソースを作る](sources.md)。実際の例は [例: castlist の使用量を見る](example-castlist.md)）。
- heptascope が初めから持つデータソースは無い。設定に 1 つは書く（[動かす](run.md) の「設定」）。
- heptascope は data を持たない（DB も volume も無い）。止めても、起こし直しても、失う物は無い。

## 画面でできること

画面は `GET /` で開く。詳しくは [画面](ui.md)。

- **2D の散布図**: 5 つの項目で描く。X 軸・Y 軸・色・大きさの 4 つは見る人が選び、5 つ目の時刻は、タイムラインで指定した表示する期間の外の点を灰で薄く描いて表す。
- **3D の空間**: 7 つの項目で描き、回して見る。X 軸・Y 軸・Z 軸・色・大きさ・点の形（4 段の立体。選ばなくてもよい）の 6 つは見る人が選び、7 つ目の時刻は、タイムラインで指定した表示する期間の外の点を色の無いガラスで描いて表す。点は、光と影を GPU に計算させて描く。
- **タイムライン**: 表示する期間の指定と再生。
- **点の表と字の絞り**。
- **値の解説**: データソースが渡した、値ごとの 1 行の解説と link を、点の吹き出しと右の盤に出す（[画面](ui.md) の「値の解説」）。

## パスの一覧

<a id="apiframe"></a><a id="上限"></a><a id="頁を辿る"></a><a id="apisources"></a>

| パス | 中身 | 詳しく |
|---|---|---|
| `GET /` | 画面 | [画面](ui.md) |
| `GET /healthz` | 生きているかを答える | 下の注 |
| `GET /api/frame` | データソースの frame の中継。画面が読む。`?source=<名>` でデータソースを選び（無ければ既定のデータソース）、`?table=<表の名>` で表を選ぶ | [サーバーの API](api.md) の「[`/api/frame`](api.md#apiframe)」 |
| `GET /api/sources` | データソースの一覧と、既定のデータソースの名と、読めた frame の題・表の一覧と、前の名 | [サーバーの API](api.md) の「[`/api/sources`](api.md#apisources)」 |
| `GET /licenses/<名>` | 画面と一緒に配る物（wasm に入る crate・font・Rust の std）の許しの文 | [画面](ui.md) の「配る file と CSP」 |

- `/healthz` の答えは `{"status":"ok","version":…,"now":…,"web":…}`。`web` は、埋め込んだ画面が build した物（`built`）か、代わりの物（`placeholder`）か。
- `/api/sources` は、画面が開いた時に読む。データソースが 2 つ以上なら、左の盤でデータソースを切り替えられる。
- 入口のアクセス制御は、下の「セキュリティ」。

## セキュリティ

heptascope は、入口に次のアクセス制御を持つ。

### 受ける要求

- `Host` が `127.0.0.1`・`localhost`（port は問わない）でない要求は 403。外の site が名前を付け替えて届ける要求を断る物。
- heptascope は書くパスを持たない。`GET`・`HEAD` のほかの要求は、`Origin` が付いていれば 403（browser で開いたほかのページからの書き込みを断る物）、付いていなくても 405。
- 1 つの問い合わせは 5 秒まで（`/api/frame` だけは 20 秒まで。過ぎれば 503）。本文は 2 MiB まで（超えれば 413）。

### 答えに付ける header

- 画面（HTML）の応答には Content-Security-Policy を付ける。
  - heptascope 自身が配る script と style だけを許す。inline の script と style も断る（入口の HTML は、配る file を指すだけ）。
  - `script-src` には `'wasm-unsafe-eval'` を足してある。画面を WebAssembly で配るためで、wasm を組んで動かすことだけを許し、JavaScript の `eval` は許さない。
  - `connect-src` は `'self'` だけ。画面が読むのは heptascope 自身だけで、外の site は読まない。
  - 許しの文の `/licenses/rust-std-COPYRIGHT.html`（外から来た HTML）だけは、より狭い `default-src 'none'` を付ける（何も読ませない）。
- どの答えにも、型の推し量りを止める header（`X-Content-Type-Options: nosniff`）と、referrer を送らせない header（`Referrer-Policy: no-referrer`）を付ける。

### 断った時

- 断る答えは JSON。header `X-Amzn-Errortype` に型の名、本文に `message`・`code`・`values`。
- `Host`・`Origin`・method で断った要求は、記録（stdout）に 1 行残す。

### 動かす所

- 動かす時は、host（heptascope を動かす環境）の `127.0.0.1` だけに出す（[動かす](run.md)）。
