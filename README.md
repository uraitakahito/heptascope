# heptascope

表の形のデータを、見る人が選んだ項目（軸・色・大きさ・形）に当てて、散布図と回せる 3D の空間で見比べる道具。データは持たない。データソース（決まった形の JSON を返す、あなたのサーバー）から、見ている間だけ受け取る。項目の名・説明・値の解説も、データソースが渡した物をそのまま出すので、どのデータでも同じように使える。Rust と WebAssembly で作る。

heptascope の hepta は 7。3D の空間で 1 つの点に同時に乗る 7 つ（X・Y・Z・色・大きさ・形・時刻）から名付けた。名付けた時（2026 年 12 月）の数で、後で乗る物が増えても減っても、名は変えない。0.34.0 までの名は hexascope。

v0.35.0 を出した（image は `ghcr.io/uraitakahito/heptascope:v0.35.0`。いちばん新しい版は `ghcr.io/uraitakahito/heptascope:latest` でも取れる）。版ごとに変えたことは [CHANGELOG.md](CHANGELOG.md)。今あるのは: 選んだ項目で見る 2D の散布図と回せる 3D の空間（点は GPU で描く）・タイムライン（表示する期間の指定と再生）・点の表と字の絞りの画面（`GET /`）と、それを配るサーバー（アクセス制御・`/healthz`・設定に書いたデータソースの frame（`heptascope/1`）の中継 `GET /api/frame`・データソースの一覧 `GET /api/sources`・画面と一緒に配る物の許しの文 `GET /licenses/<名>`）。データソースは、設定 `HEPTASCOPE_SOURCES` に 1 つは書く（[docs/src/run.md](docs/src/run.md) の「設定」）。データソースの作り方は [docs/src/sources.md](docs/src/sources.md)、実際のデータソースの例は [docs/src/example-castlist.md](docs/src/example-castlist.md)（castlist は 5.2.0 から）。

- 本: https://uraitakahito.github.io/heptascope/ （release の後か、docs の workflow を手で起こした時に出る。原文は [docs/src/](docs/src/)。概要 [docs/src/index.md](docs/src/index.md)・動かす [docs/src/run.md](docs/src/run.md)・版を上げる [docs/src/run.md#版を上げる](docs/src/run.md#版を上げる)・画面 [docs/src/ui.md](docs/src/ui.md)・サーバーの API [docs/src/api.md](docs/src/api.md)・release を出す [docs/src/release.md](docs/src/release.md)・開発 [docs/src/development.md](docs/src/development.md)）
- license: MIT（[LICENSE](LICENSE)）
