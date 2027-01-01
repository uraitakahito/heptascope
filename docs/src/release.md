# release を出す

## GitHub の側で 1 度だけ要る設定

初めの release の前に、repo の設定を見る（workflow の file だけでは決まらない物）。

| 設定 | 設定のしかた | 無いと |
|---|---|---|
| GitHub Pages を GitHub Actions から出す | Settings → Pages → Build and deployment → Source を「GitHub Actions」に | docs の workflow の job `deploy` が落ち、本が出ない |
| `github-pages` の環境に、tag `v*` からの deploy を許す | Settings → Environments → `github-pages` → Deployment branches and tags に、tag の決まり `v*` を足す（初めは main の branch だけが許されている） | tag の push で動いた job `deploy` が、環境の決まりで断られる（main からの手動の起動は通る） |
| ghcr.io の package が公開か | 初めの release の後に、repo の Packages → `heptascope` → Package settings の visibility を見る。private なら public に替える | image の pull が、login の無い環境で断られる |

- release の workflow が要る権限（`packages: write`・`contents: write`）は、workflow の file が job ごとに書いている。repo の設定で足す物は無い。
- main を守る ruleset に必須の check を足す時は、CI の job の名（`test`・`web`・`e2e`・`image`・`advisories`・`docs`）で選ぶ。文書だけの PR で飛ばす job（`web`・`e2e`・`image`・`advisories`）は「skipped」と出て、通った扱いになる（[開発](development.md) の「CI が流す job」）。

## image に入る物

image は外に出す物なので、入ってよい物を決めてあり、CI（job `image` と release の `check`。どちらも `ci/check-image.sh`）が毎回確かめる。1 つでも違えば落ちる。

| 見る物 | 決まり | 書いてある所 |
|---|---|---|
| build の中に入る物 | 名指した source と、画面を build する script だけ（履歴・CI の設定・ブラウザの試験・手元で build した画面・手元の file は入れない） | `.dockerignore` |
| image の file | binary 1 つ（`heptascope-server`）と、許しの文の `/licenses`（file 6 つ）だけ。layer は 2 枚 | `ci/image-contents.txt` |
| 許しの文（`/licenses`） | 第三者の crate の一覧（server の `heptascope-server.third-party.txt` と、画面の wasm の `heptascope-web.third-party.txt`。cargo-about が build の段で `Cargo.lock` から作る）・Rust の std とその依存の `rust-std-COPYRIGHT.html`（toolchain の `COPYRIGHT-library.html`）・static に入る musl libc の `musl-COPYRIGHT`・LICENSE の file も authors も持たない crate の著作権の行の `third-party-holders.txt`・heptascope の `heptascope-LICENSE`。型どおりの文の crate が、みな authors か著作権の行を持つ。画面の一覧と std の HTML は、server が `/licenses/` のパスで browser にも返す（[画面](ui.md) の「配る file と CSP」） | `about.toml`・`about.hbs`・`licenses/`・`ci/check-licenses.sh` |
| 設定 | 環境変数は待ち受けの 1 つだけ（聞く先は、動かす時に渡す）。label は `org.opencontainers.image.source`・`version`・`revision` だけ。開ける port は 8080 だけ | `ci/check-image.sh` の頭 |
| binary の中の字 | home の path・mail の形・秘密の鍵や token の頭が無い。gitleaks も掛ける（source にも）。埋め込んだ画面（wasm）の中の字も、binary の字として一緒に見る | `ci/scan-binary.sh`・`ci/strings-deny.txt`・`ci/strings-allow.txt` |
| 動くか | 空の image の中で起き、`/healthz` の `web` が `built`（埋め込んだ画面が build した物）で、画面の wasm が本物（型・頭の印・1 MB より大きい）で、入口の HTML に CSP が付き、外の Host と browser からの書き込みを断り（断る答えは restJson1 の形）、画面と一緒に配る物の許しの文が `/licenses/` で読めて（決めた名のほかは 404）、前のバージョンの設定のパス `/api/config` が 404 で、container の外に起こしたデータソースの代わり（`e2e/frame-stub.mjs`）に届いて `/api/sources` と `/api/frame` が答え、データソースの代わりを止めると 502 を返し、止める合図で終わって起こし直せる | `ci/smoke-image.sh <image>` |

- binary には、画面（入口の HTML・style・起こす script・tab の印と、build した `heptascope.js`・`heptascope_bg.wasm`）が埋め込まれる。wasm には、egui の持つ font が入る。Node と Playwright（ブラウザの試験）は入らない。
- 画面を build しないで作った binary には、代わりの物が埋め込まれる（`/healthz` の `web` が `placeholder`）。`Containerfile` は、server の build の前に `ci/build-web.sh` を流し、`ci/smoke-image.sh` が `built` であることを見るので、代わりの物を出す image は release に通らない。
- build の段は、wasm-bindgen の CLI を GitHub の release から取る（`ci/build-web.sh` が、バージョンと target ごとの digest を固め、合わなければ使わない）。build の段の物は、出す image には入らない（入るのは binary 1 つと `/licenses`）。
- 許しの文の一覧は、build の段で `cargo about generate --frozen --fail` が作る（cargo-about は release の binary を digest で確かめて取る）。許しの式を読めない crate・`about.toml` の clarify の checksum と違う file があれば、build が落ちる。`ci/check-licenses.sh` が落ちたら、その crate の LICENSE の file が crate の中に在れば `about.toml` に clarify を足し、無ければ upstream の LICENSE の著作権の行を `licenses/third-party-holders.txt` に足す。`deny.toml` に許しを足したら、`about.toml` の `accepted` にも足す。
- static に入る musl libc は、Rust の self-contained の musl（Rust のバージョンで決まる。Rust の source の `src/ci/docker/scripts/musl.sh` の `MUSL=`。今は 1.2.5）で、build の段の image（Alpine）の musl は link されない。Rust のバージョン（`rust-toolchain.toml` と build の段の image）を替える時は、そのバージョンの `musl.sh` を見るか、build の段で `cargo rustc --release --locked … -- --print link-args` を 1 度流して `crt1.o`・`-lc` が `…/lib/self-contained/` から来るのを見て、バージョンが替わっていれば `licenses/musl-COPYRIGHT` をそのバージョンの COPYRIGHT に替える。
- build に秘密は要らない。`Containerfile` に `ARG` を書かず、`--build-arg`・`--secret` を使わない。label は、release の workflow が `--label` で付ける 3 つだけ。
- 出どころの記録（provenance・SBOM）は付けない。付ける時は、中身を見てから。
- release の workflow は、確かめる job（書き込みの権限が無い）と、置く job（`packages: write`・`contents: write`）に分かれている。置く job は、確かめた image の file を受け取り、checksum を見てから、そのまま置く。
- 決まりを変える時（file を足す・通す字を足す）は、PR で見える形で上の file を直す。
