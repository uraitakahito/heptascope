# 開発

## 道具

Rust は `rustup` で入れる（Homebrew の `rust` は `rust-toolchain.toml` を読まない）。バージョンは `rust-toolchain.toml` が決め、この repo の中で `cargo` を打つと、そのバージョンと、画面を WebAssembly にする時の target（`wasm32-unknown-unknown`）が入って使われる。

Rust のバージョンを上げる時は、`Containerfile` の build の段の image（`rust:<バージョン>-alpine`）の tag と digest も一緒に替える。この image は、Docker Hub でなく ECR Public（`public.ecr.aws/docker/library/rust`。Docker の公式の image の写し）から取る。ECR Public が、取り元の IP の取りの量の上限（login 無しは IP ごとに月 500 GB。GitHub の runner は IP を分け合うので、待っても直らない）で断った時だけ、CI と release は、同じ digest の物を mirror.gcr.io（`mirror.gcr.io/library/rust`。Google の Docker Hub の写し）から取り、`docker build --build-context` で `FROM` の名をそれに替える（`ci/pull-image.sh --contexts`）。digest は `docker buildx imagetools inspect public.ecr.aws/docker/library/rust:<バージョン>-alpine` の `Digest`。バージョンを上げたら、mirror.gcr.io にも同じ digest があるかを `docker buildx imagetools inspect mirror.gcr.io/library/rust:<バージョン>-alpine` で見る（無くても、ふだんの ECR Public の取りは変わらない。断られた時の予備が「在らない」で落ちるだけ）。

CI の job `advisories` の cargo-deny は、release の binary をバージョンと checksum で固定して置く。上げる時は `.github/workflows/ci.yml` の `CARGO_DENY_VERSION` と `CARGO_DENY_SHA256` を一緒に替える（checksum は、[cargo-deny の release](https://github.com/EmbarkStudios/cargo-deny/releases) に付いている `…-x86_64-unknown-linux-musl.tar.gz.sha256` の値）。どちらも自動では上がらない（この repo は Dependabot を使っていない）。

依存の crate は、公開から 2 日たっていないバージョンを新しく選ばない（`.cargo/config.toml`。`Cargo.lock` にあるバージョンは、そのまま使う）。

画面のブラウザの試験（`e2e/`）だけは Node を使う。バージョンは `e2e/.node-version`、pnpm のバージョンは `e2e/package.json` の `packageManager`、Playwright のバージョンは `e2e/pnpm-lock.yaml` が決める（公開から 2 日たっていないバージョンは入れない。`e2e/pnpm-workspace.yaml`）。設定は `e2e/playwright.config.ts`。Node と Playwright は binary に入らない（下の「ブラウザの試験」）。

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown -p heptascope-app -- -D warnings   # wasm の時だけ build する code（ブラウザの入口）
cargo test --locked                                                # 画面（wasm）は build せず、代わりの物を埋め込んだ server で流す
ci/check-wording.sh                                                # 公開する字と答えの字に、1 台の環境や人の手元を指す言い方と、兄弟の画面でやめた呼び方と、値からの link の行き先と、コンピューターを指す「機械」と、特定のデータだけの言葉が無いか
ci/test-check-wording.sh                                           # 上の見張りが、悪い例を当てるか
ci/test-check-release-version.sh                                   # release の tag とバージョンの突き合わせの試験
ci/test-check-image-absent.sh                                      # 同じ tag の image が無いかの確かめの試験（偽の docker で打つ）
ci/test-push-image.sh                                              # release の image の置きのやり直し（ci/push-image.sh）の試験（偽の docker で打つ）
ci/test-pull-image.sh                                              # 元の image と release で置いた image の取りのやり直し（ci/pull-image.sh）の試験（偽の docker で打つ）
ci/test-is-newest-release.sh                                       # release が名 latest も付けるかの判じ（ci/is-newest-release.sh）の試験
ci/test-docs-only.sh                                               # PR が文書だけを変えたかの判じ（ci/docs-only.sh。CI の job changes が使う）の試験
ci/gen-openapi.sh                                                  # 口の OpenAPI の docs（docs/api-reference/heptascope.openapi.json）を server の code から作り直す（--check で、置いた物と同じかを見る。CI の job test）
ci/test-gen-openapi.sh                                             # 上の --check が、違う物で落ちるか
cargo deny check advisories licenses                               # 依存の弱点と license（cargo-deny が要る。CI の job advisories）
cargo deny --workspace --features heptascope/openapi check advisories licenses   # 口の docs を作る feature の依存（utoipa）も
ci/build-web.sh                                                    # 画面を WebAssembly にして、server が埋め込む置き場に置く（下の「画面を build する」）
(cd e2e && pnpm test)                                              # 画面を、データソースの代わり（e2e/frame-stub.mjs）を相手に、本物のブラウザで見る（先に ci/build-web.sh。下の「ブラウザの試験」）
HEPTASCOPE_LISTEN=127.0.0.1:18814 HEPTASCOPE_SOURCES=castlist=http://127.0.0.1:8802/api/frames/usage cargo run --bin heptascope-server   # 手元で起こす（止めるのは Ctrl-C。データソースは読むだけ。例は、手元の castlist の frame の口）
ci/docs-build.sh                                                   # この本を作る（mdbook と、「サーバーの API」のページ（Redoc）を docs/book に置く。mdbook が ERROR・WARN の行を出したら落とす（ci/mdbook-build.sh））
ci/test-mdbook-build.sh --with-mdbook                              # 本の作りの検査（ci/mdbook-build.sh）の試験（偽の mdbook と、本物の mdbook で欠けた本の写し）
(cd e2e && pnpm test:docs)                                         # 作った本の「サーバーの API」のページを、本物のブラウザで見る（先に ci/docs-build.sh。下の「ブラウザの試験」）
ci/docs-redoc.sh                                                   # 本に同梱する Redoc を、決めたバージョンで置き直す（バージョンを上げる時だけ。--check で、置いた物が決めたバージョンの物かを見る）
uvx --from check-jsonschema check-jsonschema --schemafile docs/src/protocol/heptascope-1.schema.json docs/src/protocol/example-*.json   # 受け渡しの例を JSON Schema でみな確かめる（CI では流さない。CI の frame.rs の試験は、Schema の pattern・型・語の一覧だけを例と照らす）
shellcheck ci/*.sh                                                 # ci/ の script の書き方
cargo test --locked --release -p heptascope --test rows_memory -- --ignored --nocapture --exact 上限ちょうどの_frame_を返すデータソースを続けて読んだ時の_memory_の山   # /api/frame が上限ちょうどの frame を中継した時の memory の山を測る（CI では流さない）
cargo test --locked --release -p heptascope --test rows_memory -- --ignored --nocapture --exact ページで返すデータソースを上限まで辿った時の_memory_の山   # データソースのページを上限まで辿った時の memory の山を測る（CI では流さない）
```

設定は環境変数 5 つ。形が違えば、訳を出して起きない。

| 名 | 中身 | 既定 |
|---|---|---|
| `HEPTASCOPE_LISTEN` | 待ち受ける所。port を `0` にすると、空いた port を OS が選び、起きた時の記録の行（`heptascope <バージョン> listen=… sources=… default=…`）に出る | `0.0.0.0:8080` |
| `HEPTASCOPE_SOURCES` | データソースの一覧。`名=http://<host>:<port>/<path>` を `,` で並べる（名は英小文字・数字・`-` で、英小文字か数字で始まり、重ならない。パスは無くてよく、英数字と `/`・`-`・`_`・`.`・`~` だけで、段に `.`・`..`・空（`//`）が無い。`https://`・`?`・`#`・利用者の名は受けない）。server だけが読み、画面にも CSP にも出さない | 無い（**要る**。1 つは書く） |
| `HEPTASCOPE_DEFAULT_SOURCE` | 既定のデータソースの名（`source` の無い問いが読み、URL のデータソースもブラウザに覚えたデータソースも無い人を画面が開く物）。`HEPTASCOPE_SOURCES` に在る名だけ（前の名（別名）は書けない。空の値は無いのと同じ）。`/api/sources` の `default` で画面に渡す。任意 | 無い（`source` の無い問いは 400。画面は、データソースが 2 つ以上なら選ぶ画面を出す） |
| `HEPTASCOPE_SOURCE_HOSTS` | データソースに送る `Host` の字。`名=<host>[:<port>]` を `,` で並べる（名は `HEPTASCOPE_SOURCES` に在り、重ならない。host は英数字と `.`・`-`、port は無くてよく、書くなら 1〜65535） | 無い（聞く先の `<host>:<port>` のまま送る） |
| `HEPTASCOPE_SOURCE_ALIASES` | データソースの前の名（別名）。`前の名=今の名` を `,` で並べる（名はどちらも英小文字・数字・`-` で、英小文字か数字で始まる。今の名は `HEPTASCOPE_SOURCES` に在り、前の名は `HEPTASCOPE_SOURCES` に無く、重ならない。空の値は無いのと同じ）。`/api/sources` の `aliases` で画面に渡し、画面が `#source=<前の名>` を今の名で開く。server は前の名で中継しない | 無い（別名は無い） |

<!-- check-wording: off -->

前の名（頭が `HEXASCOPE_`。0.34.x まで）の設定は読まない。1 つでも環境に在れば、値は見ずに、前の名ごとに今の名（今は読まない名なら「消す」）を出して起きない（[動かす](run.md) の「設定」の「前の名の設定」。0.31.x まで読んだ `HEXASCOPE_CASTLIST_URL`・`HEXASCOPE_CASTLIST_GLOSSARY_URL`・`HEXASCOPE_CASTLIST_LINKS` と、0.33.x まで読んだ `HEXASCOPE_AGENT_DOCS_URL` も、これに当たる）。列の用語の項（`term`）・値からの link（`links`）・値の解説（`valueNotes`）は、データソースが frame に書く（[受け渡しの形](protocol.md)）。

<!-- check-wording: on -->

## 置き場所

| 場所 | 中身 |
|---|---|
| `crates/server/` | server（package `heptascope`・binary `heptascope-server`）。`src/config.rs` 設定・`src/guard.rs` アクセス制御・`src/errors.rs` 断る答えの形・`src/lib.rs` パス（`/healthz` と、層の重ね方）・`src/web.rs` 画面を配るパス・`src/rows.rs` frame のパスの入口（`/api/frame`。引数の形・期間の確かめ・読む順の並び）・`src/sources.rs` データソースの一覧（`/api/sources`）と中継（データソースに聞く・ページを辿る・上限）・`src/licenses.rs` 許しの文のパス・`build.rs` build した画面（無ければ代わりの物）を埋め込む支度 |
| `crates/server/web-src/` | 画面の入口の HTML・style・起こす script・tab の印（`index.html`・`app.css`・`boot.js`・`favicon.svg`）。inline の script・style は書かない（CSP が断る） |
| `crates/server/web/` | build した画面（`heptascope.js`・`heptascope_bg.wasm`）。`ci/build-web.sh` が置く。**git には入れない** |
| `crates/app/` | 画面（package `heptascope-app`。egui）。`src/app.rs` 画面（`App`。HTTP を持たない）・`src/space.rs` 空間の画面（3D。軸の箱を Painter で描き、目を回す・寄る・点を選ぶ。点は渡された描き手が描き、無ければ Painter）・`src/form.rs` 点の形（段ごとの立体と、値の無い点の輪。頂点と面・GPU に送る面の平面・凡例の絵）・`src/light.rs` 空間の点の描き方（光を計算する。段の並び・絵の形・毎枚送る値と、shader の字。shader は `src/light/*.wgsl`）・`src/light/run.rs` その段を GPU で動かす描き手（wasm の時だけ。eframe の wgpu の paint callback）・`src/pace.rs` 描く速さを見て、軽い描き方に替える決め・`src/meter.rs` 描く速さの板（F・`fps=1`）に出す数を数える（板は `src/space.rs` が描く）・`src/state.rs` 描かない状態（期間・画面・割り当て・選んだ点の鍵・URL の `#` の引数で渡す初めの状態・次に読む問い・読めなかった訳・`data-` の欄に書く状態）・`src/theme.rs` 色・`src/i18n.rs` 画面の字（訳の file を鍵で引く。下の「画面の字」）・`locales/<言語>.ftl` 訳の file・`src/web.rs` ブラウザの入口（wasm の時だけ。URL の `#` の引数を読み、`/api/frame` を読んで frame を画面に渡す。開いた時と読み直しの時に、`/api/sources` を読んで渡す）。native でも build・test でき、eframe・ehttp・wasm-bindgen・bytemuck は wasm の時だけの依存 |
| `crates/core/` | 芯（package `heptascope-core`）。受け渡しの frame（`src/frame.rs` 読んで確かめる・書く・`src/points.rs` frame の行を列の印のとおりに束ねて点にする一般のまとめ方・`src/join.rs` 名を付けた結びで、いくつかの表の frame を鍵ごとに束ねてから結び、1 つの frame にする）と、画面の計算（`src/dim.rs` 項目と単位・`src/align.rs` 同じ単位・同じ刻み方の軸をそろえる選び・`src/view.rs` 行をまとめる・点を座標と目盛りの字と色と大きさに写す・`src/timeline.rs` タイムラインの計算・`src/shape.rs` 点の形の段（値を段に分ける・段の値の幅の字））と、試験の見本の frame の作り手（`src/sample.rs`。試験と、feature `sample` を有効にした時だけ。本番の build には入らない）。画面を持たず、async でもない。server と画面の両方が使う |
| `crates/core/src/space.rs` | 3D の空間の計算（芯の内）。目（向き・距離と、ドラッグで回す・ホイールで寄る量の決まり）と、その行列（CPU の写しと GPU の shader が同じ物を使う）・点を画面の位置と深さに写す・カーソルに近い点を選ぶ・項目の割り当てから点の 3D の位置を作る（カテゴリの項目は、点のまとめの鍵の字から決まる散らし）・軸の写しと目盛り・重なる目盛りの字の間引き・そろえた軸の箱の辺（`edges`。今の箱を越えない）と、刻みを決めた目盛り（`ticks_by`）。画面（`crates/app`）が呼ぶ |
| `e2e/` | 画面のブラウザの試験（Playwright）。`playwright.config.ts` 相手の代わりの物と heptascope の起こし方・`frame-stub.mjs` データソースの代わり（見本の行を持つ）・`tests/ready.setup.ts` 画面が build した物かの確かめ・`tests/helpers.ts` 道具・`tests/*.spec.ts` 試験 |
| `Containerfile`・`.dockerignore` | image の作り方（build の段で画面と binary と許しの文の一覧を作り、空の image に binary 1 つと `/licenses` を置く）と、build の中に入れる物（名指した物だけ） |
| `.github/workflows/` | `ci.yml`（PR と main の確かめ。文書だけの PR では重い job を飛ばす。下の「CI が流す job」）・`docs.yml`（本）・`release.yml`（tag で image を出す。[release を出す](release.md)） |
| `ci/` | 画面の build（`build-web.sh`）と、公開する字の見張り（`check-wording.sh`。見るのは README・CHANGELOG・本と、本の「サーバーの API」の置き場 `docs/api-reference`（同梱の Redoc の `redoc/` は除く）と、`crates/server/src`・`crates/core/src`・`crates/app/src`・`crates/app/locales`・`crates/server/web-src`・`e2e/tests`）と、release の tag とバージョンの突き合わせ（`check-release-version.sh`）と、同じ tag の image が無いかの確かめ（`check-image-absent.sh`）と、release の image の置きと取り直しのやり直し（`push-image.sh`・`pull-image.sh`。`pull-image.sh` は、CI と release が build の前に元の image を取る所でも使う）と、PR が文書だけを変えたかの判じ（`docs-only.sh`）と、本を作る script（`docs-build.sh`。中の `mdbook-build.sh` が、mdbook の ERROR・WARN の行で落とす。SUMMARY.md の章の file が無い時は、`docs/book.toml` の `create-missing = false` で mdbook が落ちる）と、口の OpenAPI の docs を作る・確かめる script（`gen-openapi.sh`）と、それぞれの試験と、出す image に入ってよい物だけが入っているか（`check-image.sh`・`image-contents.txt`・`scan-binary.sh`・`strings-deny.txt`・`strings-allow.txt`）・動くか（`smoke-image.sh`）を見る script（下の「image を作って確かめる」）と、空間の絵の読みやすさと速さの測り（`measure-space.mjs`。下の「空間の絵を測る」） |
| `docs/` | この本（mdBook。日本語だけ）。`docs/api-reference/` は「サーバーの API」のページ（Redoc と、手で書いた決まり `guide.md` と、server の code から作った OpenAPI。`ci/docs-build.sh` が本に置く） |

## 画面を build する

画面（`crates/app`）は、WebAssembly にして server に埋め込む。

```sh
ci/build-web.sh        # crates/server/web/ に heptascope.js と heptascope_bg.wasm を置き、大きさ（byte と gzip 後）を出す
HEPTASCOPE_LISTEN=127.0.0.1:18814 HEPTASCOPE_SOURCES=castlist=http://127.0.0.1:8802/api/frames/usage cargo run --bin heptascope-server
# ブラウザで http://127.0.0.1:18814/ を開く
```

- `ci/build-web.sh` は、`cargo build --release --locked --target wasm32-unknown-unknown -p heptascope-app` の後、`wasm-bindgen --target web` で、JavaScript から読む形にする。`wasm-opt` は掛けない。release の profile は `strip = true` だが、それだと wasm-bindgen が読む節（`target_features`）まで落ちるので、この build だけ strip を `debuginfo` にし、名の節は wasm-bindgen に落とさせる。
- server の `build.rs` は、`crates/server/web/` の 2 つが在れば埋め込み、無ければ代わりの物（「画面はまだ build されていません（ci/build-web.sh を流す）」と書いた小さな JavaScript と、中身の無い wasm）を埋め込む。だから `cargo test`・`cargo clippy` は、wasm の道具が無くても通る。どちらを埋め込んだかは `/healthz` の `web` の欄（`built`・`placeholder`）。`ci/build-web.sh` の後に `cargo build`・`cargo run` を打てば、build した物に替わる（`build.rs` が `web/` を見張る）。
- **wasm-bindgen の CLI は、`Cargo.lock` の crate の `wasm-bindgen` と同じバージョンでなければ動かない。** `ci/build-web.sh` は、バージョンを `Cargo.lock` から読み、そのバージョンの release の binary を、script の中の表（バージョン × target の SHA-256）と突き合わせて `~/.cache/heptascope-wasm-bindgen/` に取る。表に無い組は、取らずに止まる。
  - 取る target は、動かす環境の OS・CPU で決まる: macOS arm64 は `aarch64-apple-darwin`、Linux x86_64 は `x86_64-unknown-linux-musl`、Linux arm64 は `aarch64-unknown-linux-gnu`（alpine など libc が musl なら `aarch64-unknown-linux-musl`）。
  - **image の build**（`Containerfile` の build の段。alpine で、libc は musl）が取るのは、CI と release の runner（arm64）では `aarch64-unknown-linux-musl`。x86_64 の環境で image を作る時は `x86_64-unknown-linux-musl`。どちらも表に在る。
  - 環境変数 `WASM_BINDGEN` に CLI の path を渡すと、取りに行かずにそれを使う（バージョンが違えば止まる）。
- **依存のバージョンを上げて crate の `wasm-bindgen` だけが上がった PR は、表を足すまで、CI の job `web`・`e2e`・`image` が赤くなる**（`Cargo.lock の wasm-bindgen が <バージョン> に上がった。ci/build-web.sh の表に <バージョン> × <target> の checksum を足す` と出る）。足し方: そのバージョンの release（`https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/<バージョン>`）から、上の 4 つの target の `wasm-bindgen-<バージョン>-<target>.tar.gz` を取り、`shasum -a 256` で量って（release に並ぶ `.sha256sum` と同じことを見て）、`sha_for` の表に足す。量った日も書き替える。
- 画面の中身（部品・項目・`data-` の欄）は [画面](ui.md)。

## 画面の字

画面（`crates/app`）に出す字は、コードに直に書かず、訳の file（`crates/app/locales/<言語>.ftl`。[Fluent](https://projectfluent.org/) の書き方）に鍵と一緒に持ち、`src/i18n.rs` の `t("鍵")`・`t_args("鍵", &[("名", 値)])` で引く。file は wasm に埋め込む（`include_str!`。画面は file を読まない）。言語は日本語（`ja.ftl`）と英語（`en.ftl`）。今の言語は画面（`App`）が持ち、描く前に `i18n::set` で置く（言語の選び方は [画面](ui.md) の「言語」）。

```text
# crates/app/locales/ja.ftl
top-reload = すべて読み直す
top-read-at = { $time } にすべて読めた ・ { $rows } 行 ・ { $points } 点
```

```rust
ui.button(t("top-reload"));
ui.label(t_args("top-read-at", &[("time", time.into()), ("rows", rows.into()), ("points", points.into())]));
```

- **字を足す時**: 鍵（`<所>-<名>`。英小文字・数字・`-`）を決め、どの言語の file にも同じ鍵で書き、コードは鍵を字で書いて引く。鍵を変数や `format!` で組み立てない。項目の名のように族を成す字は、族ごとの `match` の腕で字の鍵を引く（`i18n::label` の列の id の名・`i18n::spacing` など）。
- **差し込む値**: 数え上げ（行の数・点の数・日の数など）は数のまま渡す（Fluent の複数の選び `{ $n -> [one] … *[other] … }` は、値が数の時だけ効く）。形を芯が決める値（`12k`・`$0.106`・時刻）は、芯の書き方で字にしてから渡す（言語で形を変えない）。言語で替わる約物（「・」「　」「〜」）は訳の file の側に書く。言語に依らない記号（表の頭の ▼▲・そろえの行の ` : `・`×`・空の値の `—`）は、コードに残してよい。
- **芯（`crates/core`）は字を持たない**: 項目の名・刻み方の名・そろえられない訳は、芯は列の記述や種類（frame の列・`Spacing`・`align::Unaligned`）だけを返し、画面が `i18n::label`（列の `label`、無ければ訳の file の名、それも無ければ列の id）・`i18n::spacing`・`i18n::unaligned` で字にする。名の無い印「（無し）」（`NO_NAME`）は `/api/frame` の答えの値なので替えず、画面に出す所で `i18n::name` を通す。
- **引けない鍵**: 試験と手元（`debug_assertions`）では panic する。本番では鍵の字をそのまま出し、ブラウザの console に 1 度だけ書く。
- **試験** `crates/app/tests/locales.rs`: コードが引く鍵がどの file にも在る（抜け）・file の鍵をコードが引く（余り）・鍵を字で書いている・渡す変数の名と file の字の変数の名が同じ、を見る（コードを読んで `t(`・`t_args(` を拾う。字の外の `//` から後の注釈と、file の終わりの試験 `#[cfg(test)] mod tests` から後は見ない。`#[cfg(test)]` を、終わりの `mod tests` のほかに置くと試験が落ちる）。
- **link の字**: 押すと開く字（egui の `Link`）には、`app.rs` の `link_text`（link の色の字）を渡す。画面の字の色は白に固定してあるので（`theme.rs`）、色を名指さない字を渡すと、link が、押せない字と同じ白になる。`crates/app/tests/locales.rs` が、コードを読んで、`Link::new(` がみな `link_text` を受けているかと、egui の近道（`ui.link`・`ui.hyperlink`・`ui.hyperlink_to`）と `Hyperlink` を使っていないかを見る（字の色の決まりは [画面](ui.md) の「部品」の右の盤）。
- 英語の字は短く選ぶ（左の盤は幅 236・上の帯は高さ 40 で、言語で替えない）。複数形は Fluent の選びで書く。
- **試験** `crates/app/tests/english.rs`: 上の帯の言語の選び箱（押して選ぶ・鍵盤で選ぶ・一覧の名・言語を替えても幅が動かない）・数え上げの複数形・名の無い印・英語の字のはみ出し（部品の枠が盤の幅・上の帯・中央のペインを越えない、1280 と 900 の窓で。上の帯は 880 から 640 も、狭い窓の言語の選び箱の置き方は 900・750・680・640・450 も。空間は、上の行が折り返しても箱を描く枠が中央のペインに収まり、操作の字が名に重ならない。操作の字は、名の行に入らない時も名の下に出し、ペインより長ければ区切りの所で折る（640 から 1920 の窓で、項目が欠けない・中央のペインに収まる）。絞りの欄の薄字は、字の幅を量って欄の幅と比べる）。枠は Painter で描く字（空間の軸の端の名・目盛り）を捉えないので、それは写しで目で見る（枠の内へ寄せる計算は `space.rs` の試験が見る）。英字は試験の font でも本番と同じ幅に量れる（日本語は試験の font に無く、量れない）。`tests/locales.rs` は、日本語でない言語の file にかな・漢字が無いことと、言語の表・訳の file・`boot.js` の言語が同じことも見る。
- 言語を足す時:
  1. `locales/<id>.ftl` を足す（鍵と変数は `ja.ftl` と同じ。`tests/locales.rs` が突き合わせる）。
  2. `src/i18n.rs` の言語の表 `langs!` に 1 行足す（`<腕の名> => "<id>", "<その言語自身の名>", "../locales/<id>.ftl";`）。`Lang`・`Lang::ALL`・名・束は、この表から作る。上の帯の選び箱の一覧にも出る。
  3. `crates/server/web-src/boot.js` の `LANGS` と、起こせない時の字 `CANNOT_START` に足す（抜けると `tests/locales.rs` が落ちる）。
  4. データソースの字を選ぶ `i18n::pick_raw` の `match` が、腕の抜けで build できなくなる。データソースの字（受け渡しの `Text`）は日本語と英語の 2 つだけなので、その言語でどちらに落とすか（か、受け渡しの形を広げるか）を決めて腕を足す。
  5. [画面](ui.md) の「言語」と「URL の引数」の言語の一覧を直す。名が長ければ、上の帯の狭い窓の試験（`tests/english.rs`）の窓の幅を量り直す。
  6. 試験の助け `crates/app/tests/screen.rs` の `choose_lang` の `match`（選び箱の読み上げの名を、今の言語で選ぶ）に、その言語の腕を足す（腕の抜けで試験が build できなくなる）。
  7. 選び箱を鍵盤で選ぶ試験（`tests/english.rs` の `言語の選び箱は_鍵盤で開いて選べ_選ぶと閉じて画面の鍵を返す`。今は Space で開いて Enter で選ぶ形だけを見る）に、Space で選ぶ形を足すかを見る（[画面](ui.md) の「言語」は Enter か Space で選ぶと書く）。
- 画面に出ない字（GPU の label・console の log）は、訳の file に入れない。

## ブラウザの試験

`e2e/` の試験（Playwright）は、データソースの代わり（`e2e/frame-stub.mjs`。受け渡しの frame を返す小さな server）と、同じ commit の heptascope を、それぞれが自分で取った port（`127.0.0.1:0`。取れた port は、起きた行の `listen=` から読む）で起こして、画面を Chromium で開く。ほかのサービスも DB も要らない。画面は canvas 1 枚（egui）で DOM を持たないので、見るのは `document.body` の `data-` の欄（[画面](ui.md) の「`data-` の欄」）・canvas の写しの色の数・console・HTTP の答え。canvas の中の部品（期間の選び・項目の選び・「すべて読み直す」）は DOM から押せないので、期間と項目は、入口の URL の `#` の引数（[画面](ui.md) の「URL の引数」）で替える。絵の比べはしない。

要る道具は、Rust（上の「道具」）と、Node・pnpm（バージョンは `e2e/.node-version` と `e2e/package.json` の `packageManager`）。

```sh
ci/build-web.sh                                    # 試験が開くのは、build した画面（代わりの物を埋め込んだ server では、初めの確かめ tests/ready.setup.ts で止まる）
cd e2e
pnpm install --frozen-lockfile                     # 初めに 1 度
pnpm exec playwright install --only-shell chromium # 初めに 1 度（Playwright の Chromium。バージョンは lock の Playwright のバージョンで決まる）
pnpm test
```

| 環境変数 | 中身 |
|---|---|
| `HEPTASCOPE_E2E_SERVER` | 起こす heptascope-server の binary。無ければ、`cargo build --locked --bin heptascope-server` してから `target/debug/heptascope-server` を起こす |
| `HEPTASCOPE_E2E_CHANNEL` | Playwright の Chromium の代わりに、その環境に入っているブラウザを使う時の名（`chrome` など） |

- **本の試験**（`e2e/playwright.docs.config.ts`・`e2e/docs-tests/`。`pnpm test:docs`）: 先に `ci/docs-build.sh` で作った本（`docs/book`）を `127.0.0.1` で配り、「サーバーの API」のページ（Redoc）が口と手で書いた決まりを描くか・外へ取りに行かないか・前の `api.html` の道と見出しの anchor が今のページの節へ送られるかを見る。CI では docs の workflow が流す。配る port は環境変数 `HEPTASCOPE_E2E_DOCS_PORT`（既定 18804）。
- **起こす物**（`e2e/playwright.config.ts`。port は、流すたびに空いた物を取る）: データソースの代わり（`e2e/frame-stub.mjs`）と、heptascope を 6 つ。試験が終われば、どれも止まる。動いているサービスには触らない。
- **データソースの代わり**（`e2e/frame-stub.mjs`。待ち受ける所は環境変数 `FRAME_STUB_LISTEN`。既定は `127.0.0.1:0`）は、パスごとにデータソースを 6 つ返す。知らないパス・知らない表・読めない `from` と `to` は 404。ページの知らない印（`next`）は 400。
  <!-- check-wording: off -->
  - パス `/records` と `/records-configured`（データソースの名は `records`）: 使用量の見本。表は 3 つ（`usage` が既定の表。`?table=events`・`?table=work`）。列と手がかり（表の一覧・初めの割り当て・図・結び `usage-events` と `usage-work`）は、[castlist](example-castlist.md) が frame の口で返す形。`/records` は、用語の項も値からの link も値の解説も持たない。`/records-configured` は、同じ行に、列の用語の項（`term`）と、課題の列（`key`）の値からの link（`links`）と、`agent` の列の値の解説（`valueNotes`）を足した形（これらは heptascope の設定でなく、データソースの frame が持つ）。
  <!-- check-wording: on -->
  - パス `/`（名は `e2e`）: 既定の表は、使用量でない形の frame（CI の回）で、問いの窓の中の 5 行（4 点）。`?table=usage` は、課題（`entity: issue`）を持つ使用量の形の表。
  - パス `/tracker`（名は `tracker`）: 課題の見積もりの表を返し、その手がかりの `joined` に、自分の表と `e2e` の `usage` の表の結び `issue-cost` を書く。
  - パス `/pages`（名は `pages`）: ページで返す形。150 ページ・1 ページ 2 行（300 行。時刻は問いの窓を 300 に等しく分けた所）。`next` の印は `ページ <n>+&#`（URL の符号にすると形の替わる空白・`+`・`&`・`#` と日本語を含める）。heptascope は 1 つの問いで 64 ページ（128 行）まで辿って止めるので、画面が「止めない」で続きを聞くと、問いは 3 つ（続きは 2 つ）。
  - パス `/pages-slow`（名は `pages-slow`）: `/pages` と同じ形で 1000 ページ（2000 行）。`next` の在るページは 25 ms 待って返す（続きを読む途中で止める試験に使う）。
  - パス `/pages-broken`（名は `pages-broken`）: `/pages` と同じ形で 150 ページ。ページ 100 を聞かれると 502 を返す（`next` の在るページは 10 ms 待って返す。heptascope の 2 つ目の問いの途中。続きを読めなかった時の帯と「もう 1 度」を見る）。
  - パス `/source-cut`（名は `source-cut`）: データソースが自分で切った答え（`truncated`・`truncatedBy: "size"`。`next` も書く）の 1 ページ・2 行。
- **heptascope の 6 つ**: どれも `HEPTASCOPE_SOURCES` の初めが `records` で、既定のデータソース（`HEPTASCOPE_DEFAULT_SOURCE`）は書かない（データソースが 2 つ以上の物は、`#source` も覚えたデータソースも無ければ選ぶ画面で開く）。
  - `/records` に向けた物（データソースは 1 つ。多くの試験が開く）。
  - だれも待ち受けていない port（`127.0.0.1:1`）に向けた物（データソースに届かない時の画面を見る。`e2e/tests/unreachable.spec.ts`）。
  - `/records-configured` に向けた物（`e2e/tests/notes.spec.ts`・`e2e/tests/terms.spec.ts`・`e2e/tests/links.spec.ts`。用語集・解説のページ・link の行き先は起こさない。画面は link を出すだけ）。
  - `records` に続けて `e2e` を書いた物（`HEPTASCOPE_SOURCES=records=…/records,e2e=…/`。前の名 `HEPTASCOPE_SOURCE_ALIASES=e2e-old=e2e` も書く。`e2e/tests/sources.spec.ts`）。
  - `records` に続けて `e2e` と `tracker` を書いた物（データソースをまたぐ結びを見る。`e2e/tests/joins.spec.ts`）。
  - `records` に続けて `pages`・`pages-slow`・`pages-broken`・`source-cut` を書いた物（読む量の「止める／止めない」と続きの読みを見る。画面は `#source=<名>` で開く。`e2e/tests/read-limit.spec.ts`）。
<!-- check-wording: off -->
- **見本の行**（`e2e/frame-stub.mjs` の `records`。起きた時の「今」から 1 度だけ決める。ブラウザの試験では「今」を下の「試験の今」に決める。初めの確かめ `e2e/tests/ready.setup.ts` が、ほかの試験より先に、数える形かを見る）: セッションは 3 つ（役割と課題の在る `se.1`・`tpm.1` と、どちらも無い `other.1`）、モデルは 2 つ、行は 8 つ。6 行は 2 時間前の時（UTC）の内（うち 2 行は、同じセッション・同じ 10 分の枠・同じモデル・同じ `agent` で、画面で 1 点にまとまる）、1 行は 10 日前、1 行は 40 日前。だから画面の数は、直近 7 日が 6 行・5 点、31 日が 7 行・6 点、90 日が 8 行・7 点。
<!-- check-wording: on -->
- **試験の今**（`e2e/playwright.config.ts` の `NOW`。既定は `2026-12-30T18:45:00Z`。環境変数 `HEPTASCOPE_E2E_NOW` で替えられる）: データソースの代わりの「今」（環境変数 `FRAME_STUB_NOW`）と、どの試験のブラウザの時計（`e2e/tests/helpers.ts` の `test`。`context.clock.setSystemTime` で `Date` だけを替え、時は流れたまま）と、試験の側で作る窓や問いの時刻（`NOW`）を、みなこの時刻から作る。試験は `@playwright/test` の `test` でなく `./helpers` の `test` を使う。画面は点のまとめの鍵の時刻（10 分の枠）から点のずらしを決めるので、本当の今で流すと、UTC の時ごとに点の置き場が替わり、写しの画素を見る試験（`light.spec.ts`・`shape.spec.ts`）が時によって落ちた。既定を替えたら、e2e をみな流す。
- **console と CSP**: どの試験も、console の誤り（error）・script の例外・CSP の違反（`securitypolicyviolation`）を集め、1 つも無いことを見る。警告（egui の `Canvas2D … willReadFrequently` や、software で描く時の知らせ）は数えない。データソースに届かない時の試験だけは、ブラウザが書く「502 の答え」の 1 行を許す。
- **描く道**: 画面は wgpu で描き、WebGPU が使えなければ WebGL2 に替わる。headless の Chromium は WebGPU の adapter を持たない（macOS で流した時は、console に `No available adapters.` と出て、WebGL2 の software の描き手になった）。CI の Linux でも同じ見込みで、この試験が見るのは WebGL2 の道。WebGPU の道は、この試験では見ない。
- やり直し（retry）はしない。試験は 1 本ずつ順に流す。落ちた時の写しと記録は `e2e/test-results/`（CI では `e2e/playwright-report/` と一緒に artifact `e2e-report`）。Node の依存の弱点は、CI の job `advisories` が `pnpm audit` で見る（手元では `cd e2e && pnpm audit`）。

## image を作って確かめる

出す image は、release の workflow が作る（[release を出す](release.md)）。PR では、CI の job `image` が同じ `Containerfile` で作り、同じ確かめを流す。手元で同じことをする時:

```sh
docker build --provenance=false --sbom=false -t heptascope:dev -f Containerfile .
ci/check-image.sh heptascope:dev     # 中身の一覧・設定・秘密の走査
ci/smoke-image.sh heptascope:dev     # 空の image の中で起こし、データソースの代わり（e2e/frame-stub.mjs）を相手に見る
ci/scan-binary.sh <binary>           # binary の中の字だけを見る（image は要らない）
```

- `Containerfile` の build の段は、`ci/build-web.sh` で画面を WebAssembly にしてから、それを埋め込んだ server を build する（`cargo build --release --locked -p heptascope`）。build の段の image（`rust:<バージョン>-alpine`）の Rust は rustup で入れた物で、wasm の target（`wasm32-unknown-unknown`）は `rustup target add` で足す。足す道具は `musl-dev`・`bash`・`curl`（`ci/build-web.sh` が使う `tar`・`gzip`・`sha256sum`・`awk` は、alpine に初めから在る）。build の段の image のバージョンは `rust-toolchain.toml` と合わせ、digest で固める。
- **build には memory が要る**: 画面（egui・wgpu）の wasm と、server の release の build（LTO）を、cache 無しで初めから流す。memory の小さい builder（2 GiB ほど）では、compile の途中で空回りして進まなくなった（1 時間を超えて、出力が止まったまま）。手元で作るなら、memory の大きい builder で流す。CI の runner では通る。
- build の中に入るのは、`.dockerignore` が名指した物だけ。`crates/server/web/`（手元で build した画面）は入れず、image の中で作り直す。
- script は `docker` の命令を呼ぶ（CI の runner に在る物）。`ci/check-image.sh` は、GNU の `find`・`tar` と bash 4（`mapfile`）と `jq`・`strings`・`gitleaks` が要るので、Linux で流す。`ci/smoke-image.sh` は `jq`・`curl`・Node（データソースの代わりを起こす）が要る。
- `ci/smoke-image.sh` は、データソースの代わり（`e2e/frame-stub.mjs`）を container の外に起こし（port は `SMOKE_SOURCE_PORT`。既定 `18815`）、image を `HEPTASCOPE_SOURCES=records=http://host.docker.internal:<port>/records` で起こす。container の名は `smoke-heptascope`、port は `127.0.0.1:18814`（`SMOKE_NAME`・`SMOKE_PORT` で替えられる）。終われば、どれも止めて消す。動いている heptascope の container には触らない。
- `ci/scan-binary.sh` を手元の build に掛けると、home の path が当たって落ちる（build した人の home の下の path が binary に入るため。だから、出す image は workflow だけが作る）。

## CI が流す job

PR と main への push で、`ci.yml` の job `test`・`web`・`e2e`・`image`・`advisories` と、`docs.yml` の job `docs` が流れる。この 6 つは、main を守る ruleset の必須の check。

**文書だけの PR では、`web`・`e2e`・`image`・`advisories` を飛ばす。** 文書だけとは、PR が変えた file が、みな root の `README.md` か `docs/` の下に在ること（判じは `ci/docs-only.sh`。名を替えた file は、前の名と後の名の両方を見る）。

| job | 文書だけの PR | そのほかの PR・main への push |
|---|---|---|
| `changes`（PR が変えた file を見て、文書だけかを出す） | 流す | 流す（PR でなければ、いつも「文書だけでない」） |
| `test` | 流す | 流す |
| `docs` | 流す | 流す |
| `web`・`e2e`・`image`・`advisories` | 飛ばす | 流す |

- **`test` は飛ばさない**: 本の例と手引き（`docs/src/protocol/` の JSON と Schema・`docs/src/sources.md`）を読む試験と、字の見張り（`ci/check-wording.sh`）と、口の OpenAPI の突き合わせ（`ci/gen-openapi.sh --check`。`docs/api-reference/heptascope.openapi.json` の手直しも落とす）を持つ。飛ばす 4 つのうち、`docs/` を読むのは `web` の server の試験（例の `docs/src/protocol/example-minimal.json`）だけで、同じ試験は `test` でも流れる（埋め込む画面が代わりの物なだけ）。image の build は `.dockerignore` が `README.md` と `docs/` を外し、ブラウザの試験と依存の検査は、どちらも読まない。
- **飛ばした job は、必須の check を通った扱いになる**: job の条件（`if`）で飛ばした job は「skipped」と出て、GitHub はそれを通った check と数える。workflow ごと path で絞ると、check が出ないまま待ちになり、merge できない（だから、絞るのは job の条件でする）。
- **分からない時は飛ばさない**: 飛ばすのは、job `changes` が「文書だけ」と出した時だけ。`changes` が落ちた時・変わった file が 1 つも無い時・git が path を `"…"` で囲んで出した時（ASCII でない字の名）は、4 つとも流れる。`changes` は必須の check に足さなくてよい。
- 週の回（月曜 00:00 UTC）は、今までどおり `advisories` だけを流す（`changes` も流れ、「文書だけでない」と出す）。
- `web`・`e2e`・`image`・`advisories` は `changes` を待ってから始まるので、文書だけでない PR では、始まりがその分（checkout 1 つと `git diff`）だけ遅れる。
- **どの job にも時間の上限（`timeout-minutes`）を付ける**: 付けないと、runner が固まった job は落ちず、GitHub の既定の 6 時間まで「動いている」と出続ける。値は、ふだんの長さに余裕を足して決める。step でなく job に付ける（step の上限は runner が数えるので、runner ごと固まると効かない）。

## 口の OpenAPI

server の口の OpenAPI 3.1 の docs（`docs/api-reference/heptascope.openapi.json`）は、手で書かずに code から作る（utoipa）。本では「[サーバーの API](api-reference/index.md)」のページで、手で書いた決まり（`docs/api-reference/guide.md`。OpenAPI の形で書けない、データソースとの受け渡し・上限・ページの辿り方）と一緒に Redoc が描く（`ci/docs-build.sh` が本に置く）。作るのは server の feature `openapi` の時だけで、出す binary・image・許しの文には入らない。

| docs の所 | 元 |
|---|---|
| 口の path・引数・答えの型と説明 | handler の注（`utoipa::path`）と、答えを書き出す型（`ToSchema`）と、それらの doc の注 |
| 誤りの応答（状態・`X-Amzn-Errortype`・`code`） | 誤りの表（`crates/server/src/errors.rs` の `REASONS`。答えも同じ表から返す） |
| `/api/frame` の本文の形 | 受け渡しの JSON Schema（`docs/src/protocol/heptascope-1.schema.json`）を `components.schemas.Frame` に写す |
| `info.version` | `"1"`（受け渡しの形 `heptascope/1` のバージョン。heptascope のバージョンとは結ばない） |

どれかを替えたら `ci/gen-openapi.sh` を流し、作り直した json を同じ commit に入れる（CI の job `test` が `--check` で落とす）。口を足す時は、handler に注を付け、`crates/server/src/openapi.rs` の `PATHS` と `paths(…)` に足す（`tests/openapi.rs` が、docs の口と `PATHS` が同じで、どれも router が答えることを見る）。`/healthz`・`/api/sources`・誤りの答えの型の欄は、字の順に並べる（答えの字を変えないため。`tests/wire.rs` が字そのものを見る）。

## 試験を先に書く

どの PR も、先に試験だけの commit を作り、落ちることを見てから、通る実装を足す（castlist・pagetray・callboard と同じ決まり）。

1. 試験だけの commit（`test: … を先に書く（まだ落ちる）`）。型と関数の形は先に置き、build が通らないだけの落ち方にしない（「期待と違う」で落ちるようにする）。
2. 通るまでの最小の実装を、次の commit にする。そのあと形を整える（試験は替えない）。
3. PR の本文に「先に書いた試験」の節を置き、落ちた写しと通った写しを載せる。

試験の層:

| 層 | 中身 | 在り処 |
|---|---|---|
| 受け入れ | 本物の binary を空いた port で起こし、HTTP で叩く（起きる・設定の誤りで起きない（データソースが 1 つも無い・既定の名が一覧に無い）・待ち受けられなければ起きない・起きた時の行（データソースの名と既定の名）・前のバージョンの設定を読まずに起き、読まないと知らせる・アクセス制御が断った要求を記録に残す・止める合図で終わる） | `crates/server/tests/server.rs` |
| 道筋 | データソースの代わりに、決めた答えを返す偽の server を process の中に立て、Router を直に呼ぶ。偽の server が受けた要求（method・path・引数・header）も見る | `crates/server/tests/` の `guard.rs`（アクセス制御の層・無いパス）・`health.rs`・`web.rs`（画面を配るパス: 型・`ETag` と 304・gzip・`HEAD`・入口の HTML に inline の script と style が無い。build した画面でも代わりの物でも通り、`HEPTASCOPE_EXPECT_WEB=built` を付けると、build した物であることも見る。CI の job `web`）・`frame.rs`（frame のパスの入口: 引数の誤りと 366 日を超える期間の 400・答えの header・前のパス `/api/rows` が無い・時間切れ。既定のデータソースで見る）・`sources.rs`（データソース: `/api/sources` の形（書いた順の名・既定の名 `default`・読めた frame の題 `title` と表の一覧 `tables`・前の名 `aliases`）・`source` の無い問いが既定のデータソースへ回る・中継で引数が届き本文がそのまま返る・`Host` はデータソースの host のまま（書けばその字）・形の悪い答え・答えの型・問いと合わない答え（データソースの名・期間・表）・期限・データソース全てで 1 つの並び・大きすぎる答え・データソースが 4xx で断った時（`errors.source.refused`）・知らないデータソースの名・データソースが落ちている時）・`source_pages.rs`（データソースのページを辿る: 列ごとに継ぐ・続きのページの確かめ・行とページと継いだ大きさの上限と期限で止める印・流し終えるまで次を読まない・並んで待った問いの 503）・`config.rs`（前のバージョンで外したパスが無いことと、前のバージョンで外した設定を書いても CSP が替わらないこと）・`licenses.rs`（許しの文のパス）・`nowhere.rs`（試験の道具の「だれも待っていない所」が使えるか）（道具は `crates/server/tests/common/`） |
| 単体 | 外に触らない純な関数（設定の読み方 `crates/server/src/config.rs`・受け渡しの frame を読んで確かめる・書く `crates/core/src/frame.rs`・frame の行を束ねて点にする `crates/core/src/points.rs`・表を鍵で束ねてから結ぶ `crates/core/src/join.rs`・項目 `crates/core/src/dim.rs`・行のまとめと写し `crates/core/src/view.rs`・点の形の段 `crates/core/src/shape.rs`・空間の点の描き方の段の並びと shader `crates/app/src/light.rs`（下の「shader の試験」）・3D の空間 `crates/core/src/space.rs`・画面の描かない状態と URL の `#` の引数の読み方 `crates/app/src/state.rs`・`ETag` `crates/server/src/web.rs`）と、データソースを読む順の並び（`crates/server/src/rows.rs`） | 各 file の `#[cfg(test)]` |
| 画面 | 画面（`App`）を egui_kittest の枠に載せ、部品を名で引いて見る（項目の選び替え・行が 0・届かない時・途中までの帯・期間・自動の読み直し（間ごとの読む時・止める・選び直しの数え直し）・「すべて読み直す」・読み足しと全部の読み（手がかり appendOnly の表）・設定の画面（歯車で開き Esc で閉じる・間を選ぶ・開いている間は画面の鍵を取らない）・散布図と空間の切り替えと画面ごとの割り当て・空間の目（ドラッグ・ホイール・ダブルクリック）とその決まり・クリックした点の盤と鍵で持つ選び）。空間の点は、画面が最後に描いた位置（`App::spot`）をカーソルでクリックする。HTTP は使わず、読めた答え・読めなかった訳・今の時刻を、試験が画面に渡す。絵の比べはしない。日本語の字は試験の font に無いので、描けない字を許して流す（`allow_missing_glyphs`）。入力の部品に名が無ければ、egui_kittest が誤りにする | `crates/app/tests/screen.rs` |
| ブラウザ | データソースの代わり（`e2e/frame-stub.mjs`）と、同じ commit の heptascope（build した画面を埋め込んだ物）を、それぞれが自分で取った port（`127.0.0.1:0`）で起こし、Chromium で開く。`data-` の欄（状態・行と点の数・割り当て・途中までの印）・console の誤りと CSP の違反が 0・canvas が窓の幅と、下の licenses の link の行（高さ 18）を除いた高さで 1 色でない・licenses の link が canvas の下の行に在って重ならない（散布図と空間・2 つの窓の大きさ）・wasm の型と CSP と gzip・データソースに届かない時の `error`・URL の `#` の引数（期間と画面と項目）・空間の画面の印（`data-view`・`data-z`・`data-renderer`）・点の形（`shape.spec.ts`。`data-shape`・`data-shape-steps` と、描いた画素）・点の描き方（`light.spec.ts`。点の色・影・表示する期間の外の点の画素と、描けない時・GPU が落ちた時の知らせ）を見る | `e2e/`（Playwright。CI の job `e2e`。Node の依存の弱点は job `advisories` の `pnpm audit`） |
| image | 空の image の中で起き、埋め込んだ画面が build した物（`/healthz` の `web` が `built`・wasm が本物）で、container の外のデータソースの代わりに届いて `/api/sources` と `/api/frame` が答え、データソースの代わりを止めると 502 を返し、断るべき物を断り、止める合図で終わって起こし直せる | `ci/smoke-image.sh <image>`（CI の job `image`） |
| memory の測り | 偽のデータソースに向けて、本物の binary の `/api/frame` を呼び、memory の山（peak RSS）を出す（答えの上限ちょうどの frame を続けて中継した時と、ページを上限まで辿った時）。CI では流さない（`#[ignore]`） | `crates/server/tests/rows_memory.rs` |
| release のバージョン | tag と `Cargo.toml` のバージョン・`CHANGELOG.md` の節の突き合わせを、通る形と落ちる形で打つ | `ci/test-check-release-version.sh`（CI の job `test`） |
| 同じ tag の image が無いかの確かめ | release が image を置く前に使う `ci/check-image-absent.sh` を、偽の docker で打つ（無いと確かに分かった時だけ通り、もうある時と、あるか無いかを聞けない時は落ちる） | `ci/test-check-image-absent.sh`（CI の job `test`） |
| image の置きと取り直しのやり直し | release が使う `ci/push-image.sh`・`ci/pull-image.sh`（`pull-image.sh` は CI の job `image` も使う）を、偽の docker で打つ（「unknown blob」・EOF・止まる時は待ってやり直し、許しが無い・login の断り・在らない・digest と違う時はすぐ落ちる。ECR Public の取りの量の上限の断りは、待たずに予備の mirror.gcr.io から取る） | `ci/test-push-image.sh`・`ci/test-pull-image.sh`（CI の job `test`） |
| 文書だけの PR の判じ | 変わった file の path の並びを渡し、`README.md` と `docs/` の下だけの時に限って `true` が出るかを見る（code・workflow・lock・似た名・空・git が囲んだ path は `false`） | `ci/test-docs-only.sh`（CI の job `test`） |

### shader の試験

`crates/app/src/light.rs` の試験は、GPU もブラウザも使わずに、`src/light/*.wgsl` の書き誤りを見つける（ブラウザでは、誤った shader が空の絵になるだけのことがある）。wgpu が中で使う [naga](https://github.com/gfx-rs/wgpu/tree/trunk/naga) と同じバージョンで、段ごとに次を見る。

- WGSL として読め、検査を通る（WebGPU が受ける形）。
- GLSL ES 3.00 に変えられる（WebGL2 の道。wgpu がブラウザの中でするのと同じ変換）。
- 段の表の読む絵・書く絵の数と、shader の `@group(1)`・`@location` の数が同じ。毎枚送る値の大きさも同じ。

### 空間の絵を測る

`ci/measure-space.mjs` は、空間の点の色や影が読めるか・床が点より目立たないか・描く速さを、本物の画面で測る。CI では流さない（GPU の在る環境で、描き方を変えた時に手で流す）。使い方と、何をどう測るかは、file の頭に在る。

```sh
# 遠隔操作の口を開けた Chrome を起こしておき、その URL を CDP に置く
CDP=http://127.0.0.1:9222 node ci/measure-space.mjs look  http://127.0.0.1:18814 --draw full --ramp <数の列> --name <カテゴリの列>
CDP=http://127.0.0.1:9222 node ci/measure-space.mjs floor http://127.0.0.1:18814 --draw full --source <使用量のデータソース>
CDP=http://127.0.0.1:9222 node ci/measure-space.mjs floor http://127.0.0.1:18814 --draw full --source <点のいちばん多いデータソース> --views 初め31,低31
CDP=http://127.0.0.1:9222 node ci/measure-space.mjs speed http://127.0.0.1:18814 --draw full --days 31
CDP=http://127.0.0.1:9222 node ci/measure-space.mjs speed http://127.0.0.1:18814 --draw full --days 31 --fps   # 描く速さの板を開いて（有る無しで替わらないか）
```

描き方を変えて merge する前に、次を満たすことを見る（1 日と 31 日の期間で。点が 1,000 と 5,000 ほどのデータ）。

| 測る物 | 線 |
|---|---|
| 連なる色が、正しい所から 1 割を越えてずれて読める点 | 2% 以下 |
| カテゴリの色が、違う名に読める点 | 0.5% 以下 |
| 似た色の点が重なる境目のうち、見分けにくい所（色の段差が OKLab で 0.04 未満） | 1 日で 24%・31 日で 20.4% 以下（光を計算しなかった 0.37.0 の 3 分の 2） |
| 床の影の縁のうち、見分けにくい所（同じく 0.04 未満） | 1 日で 7.9%・31 日で 11.0% 以下（0.37.0 の値） |
| 床の明るい方から 1% の所の明るさ（L\*。黒 0・白 100） | 58 以下（`floor` の 14 の組のどれでも） |
| 点の明るさの真ん中より明るい、床の画素 | 0.15% 以下（`floor` の 14 の組のどれでも） |

`floor` の 14 の組は、使用量のデータソースの 12（目の向きと期間を替える）と、点のいちばん多いデータソースの 2（31 日を、初めの視点と低い角度で）。床の 2 つの線は、きれいな描き方の物（軽い描き方は、変える前より明るくしない）。床の眩しさは、ふだんの向きの平均では見つからない: 0.38.1 は平均を下げたが、低い角度（1 日の期間）では、床のいちばん明るい所が 0.38.0 より明るくなっていた。床・影・落とし線の描き方を変えた時は、14 の組をみな測る。

期間の外の点の描き方を変えた時は、31 日を再生している途中の絵も、目で見る（点が何百も重なる所は、1 日の期間には出ない。0.38.0 は、ここで真っ白に飛んだ）。

線の値は、使用量のデータソースの 1 日と 31 日の行で決めた。境目と影の縁の割合は、点の並びで替わる。ほかのデータで測る時は、変える前と後の比べにだけ使う。

## 待たせない書き方

並列に来る問い合わせを、互いに待たせない。

- handler はみな `async`。tokio の糸を塞ぐ呼び出し（`std::thread::sleep`・`std::fs` の読み書き・同期の `TcpStream::connect` など）は、`clippy.toml` の `disallowed-methods` で断る（`cargo clippy` が誤りにする）。
- 鍵を握ったままの `await`（`clippy::await_holding_lock`）も誤りにする。
- 試験の道具のうち同期で書く物（`crates/server/tests/server.rs`・`rows_memory.rs`）は、その file の頭で `disallowed_methods` の断りを外している。`crates/server/src/` では外さない。
- データソースを待つ長さは、自分の時間切れより短くする: 読む全体（並んで待つ間も数える）は `SOURCE_BUDGET`（15 秒）で、`/api/frame` の時間切れ `ROWS_TIMEOUT`（20 秒）より短い。時間切れはパスごとに決める（`guard::Timeouts`。`/api/frame` のほかは `REQUEST_TIMEOUT` の 5 秒）。
- データソースを読むのは、データソースみなで 1 度に 1 つ（`crates/server/src/rows.rs` の `Queue`。待てるのは `SOURCE_MAX_WAITING` の 8 つまで）。大きな答えを同時にいくつも持たない（memory を抑える）。
- 継いだ答え（ページを辿って継いだ本文）は、送り終えるまで読む順を握る。送り先が本文の切れ端（64 KiB まで）を受けない長さが `SOURCE_DRAIN`（5 秒。進みの無い長さで、切れ端を 1 つ渡すたびに数え直す）を過ぎるか、送る全体が `SOURCE_DRAIN_TOTAL`（30 秒。継ぎ終えた時から）を過ぎれば、本文を誤りで終えて順を返す（`crates/server/src/sources.rs` の `Chunks`）。進みの無い長さは、並んで待つ期限 `SOURCE_BUDGET` より短くする（止まった送り先が切られるのを待って、並んだ問いがまだ読める）。全体の長さは `SOURCE_BUDGET` より長いので、遅い送り先が読む間に並んだ問いは 503 になりうる。
