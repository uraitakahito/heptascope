# hexascope

多次元のデータを、見る人が選んだ項目（軸・色・大きさ・形）で散布図と 3D の空間に描いて見比べられる可視化ツール。データソースが受け渡しの形で渡すデータを表示中だけ受け取り、手元には残さない。Rust と WebAssemblyで作る。

v0.33.1 を出した（image は `ghcr.io/uraitakahito/hexascope:v0.33.1`。いちばん新しい版は `ghcr.io/uraitakahito/hexascope:latest` でも取れる）。版ごとに変えたことは [CHANGELOG.md](CHANGELOG.md)。今あるのは: 選んだ項目で見る 2D の散布図と回せる 3D の空間（点は GPU で描く）・タイムライン（表示する期間の指定と再生）・点の表と字の絞りの画面（`GET /`）と、それを配るサーバー（アクセス制御・`/healthz`・設定に書いたデータソースの frame（`hexascope/1`）の中継 `GET /api/frame`・データソースの一覧 `GET /api/sources`・画面に渡す設定 `GET /api/config`・画面と一緒に配る物の許しの文 `GET /licenses/<名>`）。データソースは、設定 `HEXASCOPE_SOURCES` に 1 つは書く（[docs/src/run.md](docs/src/run.md) の「設定」）。castlist をデータソースにするなら 5.1.0 から（frame の口 `GET /api/frames/usage`）。

- 本: https://uraitakahito.github.io/hexascope/ （release の後か、docs の workflow を手で起こした時に出る。原文は [docs/src/](docs/src/)。概要 [docs/src/index.md](docs/src/index.md)・動かす [docs/src/run.md](docs/src/run.md)・版を上げる [docs/src/run.md#版を上げる](docs/src/run.md#版を上げる)・画面 [docs/src/ui.md](docs/src/ui.md)・サーバーの API [docs/src/api.md](docs/src/api.md)・release を出す [docs/src/release.md](docs/src/release.md)・開発 [docs/src/development.md](docs/src/development.md)）
- license: MIT（[LICENSE](LICENSE)）
