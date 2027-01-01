# 動かす

release の image を、container の道具で動かす。道具は 1 つに限らない（arm64 の Linux の container を動かせる物ならよい）。命令は、Docker と Apple Container（`container` CLI）の 2 つで書いてある。host（heptascope を動かす環境）の `127.0.0.1` だけに出し、LAN にもインターネットにも開かない。

| 物 | 値 |
|---|---|
| image | `ghcr.io/uraitakahito/heptascope:latest`（いちばん新しいバージョン。バージョンごとの名 `ghcr.io/uraitakahito/heptascope:v<version>` も在り、release に digest がある。arm64 だけで、ほかの CPU の image は出していない） |
| container | `heptascope`（`127.0.0.1:8804` → 中の 8080。メモリは 200 MiB、CPU は 1） |
| URL | host のブラウザから `http://127.0.0.1:8804/`（画面） |
| data | 無い（DB も volume も持たない） |
| 記録 | container の記録（`docker logs heptascope`・`container logs heptascope`。起きた時の行・止める合図・データソースに聞けなかった時の行・データソースのページを辿った時の行・アクセス制御が断った要求の行。ほかの問い合わせごとの行は出さない） |

## container の道具

このページの手順は、どの道具でも同じ。違うのは次の所。

| 物 | Docker | Apple Container |
|---|---|---|
| 先に動かしておく物 | Docker Engine（Docker Desktop でもよい） | `container system start` |
| 一覧（動いている物） | `docker container ls` | `container list` |
| 記録 | `docker logs heptascope` | `container logs heptascope` |
| 止める・起こし直す | `docker stop heptascope`・`docker start heptascope` | `container stop heptascope`・`container start heptascope` |
| 消す | `docker rm heptascope` | `container delete heptascope` |
| メモリ 200 MiB・CPU 1 の旗 | `-m 200m --cpus 1`（`-c` は別の意味の旗） | `-m 200M -c 1`（200 MiB は、この道具で決められる下限） |
| ほかの container に届く名 | `<container の名>`（例 `castlist`） | `<container の名>.<domain>`（例 `castlist.box`） |
| 名で届くために要る物 | 同じ network（`docker network create` で作った物）に両方を置く。初めから在る `bridge` の network では、名で届かない | 既定の network に両方を置き、DNS の domain を決めておく（[Apple Container の本の「Networking」](https://github.com/apple/container/blob/main/docs/networking.md)）。domain の付かない名では届かない |

- データソースの URL の例は、Docker の形の名（`castlist`・`ci-frames`）で書く。Apple Container では、自分で決めた domain を付けた名（domain が `box` なら `castlist.box`・`ci-frames.box`）に読み替える。
- ほかの道具では、名・口・設定（環境変数）を同じにして、命令だけをその道具の物に替える（この 2 つのほかの道具では試していない）。

## 設定

環境変数で渡す。起きる時に 1 度読み、形が違えば、訳を出して起きない。

| 名 | 中身 | 既定 |
|---|---|---|
| `HEPTASCOPE_LISTEN` | 待ち受ける所 | `0.0.0.0:8080`（image の既定のままでよい） |
| `HEPTASCOPE_SOURCES` | データソース（受け渡しの frame をそのまま返す物）の一覧。`名=http://<host>:<port>/<path>` を `,` で並べる（例 `castlist=http://castlist:8080/api/frames/usage,ci-runs=http://ci-frames:8080/frames/ci`）。server が読み、`/api/frame?source=<名>` で中継する | 無い（**要る**。1 つは書く。無ければ起きない） |
| `HEPTASCOPE_DEFAULT_SOURCE` | 既定のデータソース（URL のデータソースもブラウザに覚えたデータソースも無い人を、画面が開く物。`source` の無い問いが読む物）の名。`HEPTASCOPE_SOURCES` に在る名。任意 | 無い（画面は、データソースが 2 つ以上なら、初めて開いた人に選ぶ画面を出す。`source` の無い問いは 400） |
| `HEPTASCOPE_SOURCE_HOSTS` | データソースに送る `Host` の字。`名=<host>[:<port>]` を `,` で並べる（例 `castlist=127.0.0.1`）。名は `HEPTASCOPE_SOURCES` に在る物。`Host` で名を確かめる先（castlist の frame の口など）に、その先が受ける字を書く。つなぐ先は替えない | 無い（聞く先の `<host>:<port>` のまま送る） |
| `HEPTASCOPE_SOURCE_ALIASES` | データソースの前の名（別名）。`前の名=今の名` を `,` で並べる（例 `castlist-cache=request-intervals`）。今の名は `HEPTASCOPE_SOURCES` に在る物。データソースの名を替えた後も、前の名を書いた URL（`#source=<前の名>`）を画面が今の名で開く。server は前の名で中継しない（`/api/frame?source=<前の名>` は 404） | 無い（別名は無い） |

- heptascope は container の中から聞くので、聞く先は同じ network の container の名で書く（名の形は、上の「container の道具」。container の中の `127.0.0.1` は container 自身で、host の port には届かない）。
- データソースの決まり（違えば、訳を出して起きない）:
  - 名は英小文字・数字・`-` だけで、英小文字か数字で始まる（frame の `source.name` と同じ決まり）。同じ名を 2 度書かない。
  - 聞く先は `http://<host>:<port>` にパスを付けた形（パスは無くてよく、無ければ `/`。英数字と `/`・`-`・`_`・`.`・`~` だけで、段に `.`・`..`・空（`//`）を置かない。後ろの `/` 1 つはよい）。`https://`・port の無い形・`?`（引数）・`#`・利用者の名（`user@`）は受けない。
  - 項の間に空白を入れない。末尾の `,` も誤り。
  - `HEPTASCOPE_DEFAULT_SOURCE` の名は `HEPTASCOPE_SOURCES` に在る物だけ（前の名（別名）は書けない）。空の値は、書かないのと同じ（既定は無い）。
  - `HEPTASCOPE_SOURCE_HOSTS` の名は `HEPTASCOPE_SOURCES` に在る物だけで、同じ名を 2 度書かない。host は英数字と `.`・`-` だけで、port は書かなくてよい（書くなら 1〜65535）。項の間の空白と末尾の `,` は、同じく誤り。
  - `HEPTASCOPE_SOURCE_ALIASES` の名は、前の名も今の名も、データソースの名と同じ字の決まり（英小文字・数字・`-` だけで、英小文字か数字で始まる）。今の名は `HEPTASCOPE_SOURCES` に在る物だけ。前の名は、`HEPTASCOPE_SOURCES` に在る名を使えず、同じ前の名を 2 度書かない。空の値は、別名が無いのと同じ。項の間の空白と末尾の `,` は、同じく誤り。
- **既定のデータソース**: `HEPTASCOPE_DEFAULT_SOURCE` を書いた時だけ在る。URL の `#source` もブラウザに覚えたデータソースも無い人を、画面がこのデータソースで開き、`source` の無い問い（`/api/frame?from=…&to=…`）もこれを読む。書かなければ既定は無く（0.46.0 から。前は `HEPTASCOPE_SOURCES` の初めの名）、画面は、データソースが 2 つ以上なら初めて開いた人に「データソースを選んでください」を出し（選んだ物はブラウザが覚える。[画面](ui.md) の「データソース」）、1 つだけならそれを開く。`source` の無い問いは 400（`errors.rows.source`）。
- **castlist をデータソースにする**: 列のまとめ方を `aggregate` で書くバージョン（6.5.2 より後）からを使う（frame の口は `GET /api/frames/usage`。[例: castlist の使用量を見る](example-castlist.md)）。`HEPTASCOPE_SOURCES` に、ほかのデータソースと同じに書く（例 `castlist=http://castlist:8080/api/frames/usage`）。castlist の frame の口は、`Host` が `127.0.0.1`・`localhost` でない要求を断るので、container の名で届く時は `HEPTASCOPE_SOURCE_HOSTS` に `castlist=127.0.0.1` も書く。列の用語の項（`term`）・値からの link（`links`）・値の解説（`valueNotes`）は、castlist が frame に書く（castlist の側の設定。castlist の docs の「[動かす](https://uraitakahito.github.io/castlist/run.html)」の「frame に足す設定」）。
- データソースには `GET` しか送らない。`Host` は、`HEPTASCOPE_SOURCE_HOSTS` に書いた字で送る。書かなければ、聞く先の `<host>:<port>` のまま送る。
- データソースの聞く先は画面に出さない（`/api/sources` は名と、読めた frame の題・表の一覧と、既定の名と、前の名だけ）。画面はデータソースを直に読まないので、CSP も変わらない。
- データソースは、みなで 1 度に 1 つずつ読む（並んで待てるのは 8 つまで）。データソースの答えは、ページ 1 つが 4 MiB まで（越えれば 502）、ページを継いだ全体が 48 MiB まで（越える前に止め、「途中まで」で返す。継いだ答えは、画面へ流し終えるまで次の問いを読み始めない）。データソースをいくつ書いても、server が同時に持つデータソースの答えは 1 つ分なので、container の memory（200 MiB）は替えなくてよい（[サーバーの API](api-reference/index.md) の「[上限](api-reference/index.md#section/上限)」）。
<!-- check-wording: off -->
- **前の名の設定**: 0.34.x までの名（頭が `HEXASCOPE_`）の設定が 1 つでも在れば、今の名の設定がそろっていても起きない（0.35.0 から）。`前の名の設定が残っている` の行に、前の名ごとに `<前の名> は <今の名> と書く` を出す。今は読まない設定（0.31.x まで読んだ `HEXASCOPE_CASTLIST_URL`・`HEXASCOPE_CASTLIST_GLOSSARY_URL`・`HEXASCOPE_CASTLIST_LINKS`、0.33.x まで読んだ `HEXASCOPE_AGENT_DOCS_URL`、0.16.x まで読んだ `HEXASCOPE_FOUR_KEYS_URL`・`HEXASCOPE_CALLBOARD_LINK_URL` など）は `<前の名> は消す` と出す。値は出さない。移り方は下の「0.34.x 以前から上げる」。
<!-- check-wording: on -->

## 起こす

初めて作る時の命令。もう `heptascope` の container が在る時は打たない（名がぶつかって止まる）。止まっているだけなら下の「止める・起こし直す」、バージョンを替えるなら「バージョンを上げる」。

Docker（`castlist` は、データソースの container の名）:

```sh
docker network create heptascope-net             # heptascope とデータソースを置く network。もう在る物を使うなら打たない
docker network connect heptascope-net castlist   # データソースを同じ network に入れる
docker pull ghcr.io/uraitakahito/heptascope:latest
docker run -d --name heptascope --network heptascope-net -p 127.0.0.1:8804:8080 -m 200m --cpus 1 -e HEPTASCOPE_SOURCES=castlist=http://castlist:8080/api/frames/usage -e HEPTASCOPE_SOURCE_HOSTS=castlist=127.0.0.1 ghcr.io/uraitakahito/heptascope:latest
```

Apple Container（DNS の domain を `box` に決めた時の例。`container system start` の後に打つ）:

```sh
container image pull ghcr.io/uraitakahito/heptascope:latest
container run -d --name heptascope -p 127.0.0.1:8804:8080 -m 200M -c 1 -e HEPTASCOPE_SOURCES=castlist=http://castlist.box:8080/api/frames/usage -e HEPTASCOPE_SOURCE_HOSTS=castlist=127.0.0.1 ghcr.io/uraitakahito/heptascope:latest
```

`latest` は、いちばん新しいバージョン（rc でない）を指す名で、バージョンを出すたびに、release の workflow が終わった時に替わる。この本は tag を打った時に出るので、バージョンを出した直後（release の workflow が終わるまで）と rc の本では、`latest` が 1 つ前のバージョンのことがある（設定が本と合わなければ起きない）。起こしたバージョンは「確かめる」の 2 の `version` で見る。バージョンを決めて起こすなら、`latest` を `v<version>`（例 `v0.35.0`）に替えて打つ。

上は、castlist の frame の口を 1 つだけ読む例。ほかのデータソースも見せる時は、`HEPTASCOPE_SOURCES` に `,` で続けて書く（例 `-e HEPTASCOPE_SOURCES=castlist=http://castlist:8080/api/frames/usage,ci-runs=http://ci-frames:8080/frames/ci`。データソースの作り方は [データソースを作る](sources.md)）。既定のデータソースは無く、画面は初めて開いた人に選ぶ画面を出す（選ばずに 1 つで開かせるなら `-e HEPTASCOPE_DEFAULT_SOURCE=<名>`）。`Host` が `127.0.0.1`・`localhost` でない要求を断るデータソース（castlist の frame の口）には、名ごとに `HEPTASCOPE_SOURCE_HOSTS` に `<名>=127.0.0.1` を書く（例 `-e HEPTASCOPE_SOURCES=castlist=http://castlist:8080/api/frames/usage,request-intervals=http://castlist:8080/api/frames/request-intervals -e HEPTASCOPE_SOURCE_HOSTS=castlist=127.0.0.1,request-intervals=127.0.0.1`。castlist 4.0.0 で、この frame の口の名は `cache-gaps` から `request-intervals` に替わり、前のパスは 404 になった。前の名で書いた URL を開けるようにするなら、`-e HEPTASCOPE_SOURCE_ALIASES=castlist-cache=request-intervals` も足す）。

- 用語集への link と、値からの link は、データソースの frame が持つ（heptascope の設定には無い）。castlist なら、castlist を起こす行の `CASTLIST_FRAME_GLOSSARY_URL`・`CASTLIST_FRAME_LINKS` に書く。開くのは見る人のブラウザなので、行き先は host の口で書く（container の名ではない）。行き先が起きていない時は書かない（書くと、開けない link が出る）。
- **castlist をデータソースにするなら、castlist は列のまとめ方を `aggregate` で書くバージョンから**（6.5.2 より後）。6.5.2 までは前の名 `agg` で書くので、0.40.0 からの heptascope は frame を読めず、`/api/frame` が 502 になり、画面は「（データソースの名）の答えを読めません」と出す（0.39.x は読んだ。[受け渡し](protocol.md) の「バージョン」）。6.0.0 より前は、frame を `heptascope/1` で渡さない。5.2.0 までは前の名 `hexascope/1` で渡すので、`/api/frame` が 502 になり、画面は「（データソースの名）の答えを読めません」と出す（0.35.0 は読んだ）。frame の口の無い、5.1.0 より古い castlist に向けると、heptascope は起きるが、`/api/frame` は 502 になり、画面は「castlist に届きません」と出す（名は、設定に書いたデータソースの名）。

> [!WARNING]
> `-p` には必ず `127.0.0.1:` を書く。`-p 8804:8080` と書くと LAN に開く。

## 止める・起こし直す

Docker:

```sh
docker stop heptascope
docker start heptascope
```

Apple Container:

```sh
container stop heptascope
container start heptascope
```

- host を起こし直すと止まったままになる。container の道具を動かしてから（Apple Container なら `container system start`）、上の `start` の行を打ち、「確かめる」をする。データソースより先に起こしてもよい（データソースが答えなくても起き、画面は「（データソースの名）に届きません」と出す。データソースが起きた後に「すべて読み直す」（初めて開いた画面なら「もう 1 度」）を押すか、自動の読み直しを待てば、行が出る）。

<!-- 前の見出し「版を上げる」へのリンク（出した release の文と、動かす環境の設定に在る）の着く所。消さない。 -->
<div id="版を上げる"></div>

## バージョンを上げる

新しいバージョンは、GitHub の [release](https://github.com/uraitakahito/heptascope/releases) に出る。data を持たないので、写しも移行も要らない。止めてから起こすまでの間は、画面が開けない。

1. 今のバージョンを見る: `curl -s http://127.0.0.1:8804/healthz` の `version`。
2. [CHANGELOG.md](https://github.com/uraitakahito/heptascope/blob/main/CHANGELOG.md) の、今のバージョンより後から上げるバージョンまでの節を読む。各節の「動かし方」の行に、そのバージョンに上げる時に替える物（image・設定（環境変数）・container の名・口）を書いてある（節の頭の 1 文にも、データソースにする castlist の要るバージョンと、前と同じ物を書いてある）。替える物があれば、6 の命令をそれに合わせる。
3. castlist をデータソースにしていて、castlist が、上げる先の heptascope に要るバージョンより古ければ、先に castlist を上げる（古い castlist に向けると、heptascope は起きるが `/api/frame` が 502 になる）。
4. image を取り、release の digest と同じ物かを見る。

   Docker（出た `sha256:…` が、release の digest と同じか）:

   ```sh
   docker pull ghcr.io/uraitakahito/heptascope:latest
   docker image inspect --format '{{json .RepoDigests}}' ghcr.io/uraitakahito/heptascope:latest
   ```

   Apple Container（出た物の中に、release の digest があるか）:

   ```sh
   container image pull ghcr.io/uraitakahito/heptascope:latest
   container image inspect ghcr.io/uraitakahito/heptascope:latest | grep -o '"digest" *: *"sha256:[0-9a-f]*"'
   ```

   `latest` は、いちばん新しいバージョンを取る（2 で読んだバージョンより後に新しいバージョンが出ていれば、そのバージョンになる。release の一覧のいちばん新しいバージョンの digest と見比べる）。上げるバージョンを決めて取るなら、`latest` を `v<version>` に替える（6 も同じ字にする）。Apple Container では、release の digest は `container image inspect` の `variants` の中の `digest` に出る（`container image list` に出る digest は、この道具が付ける別の値）。release の digest が出なければ、起こさない。
5. 止めて消す。

   Docker:

   ```sh
   docker stop heptascope
   docker rm heptascope
   ```

   Apple Container:

   ```sh
   container stop heptascope
   container delete heptascope
   ```

6. 新しいバージョンで、「起こす」の `run` の行を打つ（network は作り直さない。4 で `v<version>` を取ったなら、末尾の `latest` も同じ字に替える）。
7. 「確かめる」の 1〜6 をする。2 の `version` が上げたバージョンなら、上がっている。
8. 開いたままのブラウザの画面を読み込み直す（画面の file は `ETag` で確かめるので、読み込み直せば新しいバージョンになる）。

### 0.45.x 以前から上げる

0.46.0 で、既定のデータソースを、`HEPTASCOPE_DEFAULT_SOURCE` を書いた時だけにした（前は、書かなければ `HEPTASCOPE_SOURCES` の初めの名）。

- 書いていない環境で、データソースが 2 つ以上なら、`#source` の無い URL で初めて開いた人は「データソースを選んでください」の画面に着く（1 度選べば、そのブラウザは次から選んだデータソースで開く）。前のように初めの名で開かせるなら、`-e HEPTASCOPE_DEFAULT_SOURCE=<名>` を足して起こす。データソースが 1 つだけなら、今までどおりそれを開く。
- `source` の無い `/api/frame` の問いは、既定を書いていなければ 400（`errors.rows.source`）。API を直に呼ぶ物は、`source=<名>` を書く。
- `/api/sources` の `default` は、既定を書いた時だけ在る。記録の頭の行の ` default=` も同じ。
- 上げた後、8 のとおり開いている画面を読み込み直す（前のバージョンの画面は、既定のデータソースを `source` を付けずに読むので、既定を書いていない server では 400 で読めない）。

### 0.39.x 以前から上げる

0.40.0 で、受け渡しの列のまとめ方の欄の名を `agg` から `aggregate` に替えた（[受け渡し](protocol.md) の「バージョン」）。前の名は読まないので、`agg` で書くデータソース（castlist の 6.5.2 まで）は、heptascope を上げてから、データソースが新しい名で書くバージョンに替わるまで「（データソースの名）の答えを読めません」になる。両方を読むバージョンは無いので、heptascope と castlist の当て直しは、間を空けずに続けて打つ（どちらを先にしても、替わるまでの間は読めないか、まとめ方の違う値が出る）。上げた後、8 のとおり開いている画面を読み込み直す（画面が frame を読むので、0.39.x の画面を開いたままにすると、その画面だけが新しい名を知らずに、最大・比の列を足してまとめる）。

### 0.34.x 以前から上げる

0.35.0 で、名を hexascope から heptascope に替えた（image・設定（環境変数）・container の名。CHANGELOG の 0.35.0）。host の口（`127.0.0.1:8804`）と container の中の口（8080）は同じ。

1. 4 は、新しい名の image を取る（`ghcr.io/uraitakahito/heptascope`）。
2. 5 は、前の名 `hexascope` で打つ。
3. 6 は、今の「起こす」のとおり、名 `heptascope`・今の設定の名で起こす。前の起こし方の行の設定は、名の頭を `HEXASCOPE_` から `HEPTASCOPE_` に替える（値は同じ）。今は読まない設定は外す。`HEXASCOPE_` で始まる名が 1 つでも残ると、起きない（上の「設定」の「前の名の設定」）。
4. 7 は、一覧と記録を見る時に、今の名 `heptascope` で見る。

- 受け渡しの名は `heptascope/1` に替えた。0.35.0 は前の名 `hexascope/1` の frame も同じに読むが、0.36.0 からは読まない。0.34.x 以前から上げる時は、まず 0.35.0 に上げてデータソースを `heptascope/1` に替え、その後に 0.36.0 以降へ上げる（[受け渡し](protocol.md) の「バージョン」）。
- 0.33.x 以前から上げる時は、下の節も読む（データソースを先に整えるのは同じ）。

### 0.33.x から上げる

0.34.0 で、hexascope（今の heptascope）は項目の名と値の解説を自分で持たなくなった（データソースが frame に書いた物を、そのまま出す）。先にデータソースを整えてから、heptascope を上げる。

1. データソースが、どの列にも見せる名（`label`）を書くようにする。書いていない列は、列の id（例 `unitPrice`）がそのまま名として出る。castlist なら 5.2.0 へ上げる。
2. 値の解説を出したいなら、データソースが列の `valueNotes` に書くようにする（[受け渡し](protocol.md) の「値の解説」）。手がかりの `explain` は読まない。
   <!-- check-wording: off -->
3. 設定 `HEXASCOPE_AGENT_DOCS_URL` を、起こす行から外す（0.34.x は、残っていても起きた。0.35.0 からは、残っていると起きない）。
   <!-- check-wording: on -->

- 0.30.0 より前の画面で写した URL の、前の項目の名（`turns`・`maxContext`・`actor`）は読まない。その置き場は、初めの割り当てになる。ほかの URL は、そのまま開ける。

### 0.31.x から上げる

0.32.0 で、hexascope（今の heptascope）は castlist を自分で読まなくなった（castlist も、ほかと同じデータソースとして設定に書く）。起こす行の設定を、次のように替える（右の列は、今のバージョンの名で書いた）。

<!-- check-wording: off -->

| 前の設定（0.31.x まで） | 今のバージョン |
|---|---|
| `HEXASCOPE_CASTLIST_URL=http://castlist:8080` | `HEPTASCOPE_SOURCES` に `castlist=http://castlist:8080/api/frames/usage` を書き、`HEPTASCOPE_SOURCE_HOSTS` に `castlist=127.0.0.1` を書く（もう名 `castlist` を `HEPTASCOPE_SOURCES` に書いてあれば、そのまま） |
| `HEXASCOPE_CASTLIST_GLOSSARY_URL=<URL>` | castlist を起こす行の `CASTLIST_FRAME_GLOSSARY_URL=<URL>` |
| `HEXASCOPE_CASTLIST_LINKS=<JSON>` | castlist を起こす行の `CASTLIST_FRAME_LINKS=<JSON>` |
| （無い。agent type の解説の結びは hexascope が書いた） | castlist を起こす行の `CASTLIST_FRAME_AGENT_DOCS_URL` に、解説の JSON の URL を書く（0.34.0 からは castlist 5.2.0 から。castlist が読み、値の解説として frame に書く） |
| `HEXASCOPE_SOURCES` を書かない（データソースは castlist だけ） | 起きない。`HEPTASCOPE_SOURCES` に 1 つは書く |

<!-- check-wording: on -->

- castlist は、列のまとめ方を `aggregate` で書くバージョン（6.5.2 より後）から（先に castlist を上げ、上の `CASTLIST_FRAME_*` を渡して起こす。0.35.0 を通る間は 5.2.0 でも動く。上の「0.39.x 以前から上げる」）。
- 画面が初めに開くデータソースは、0.46.0 から、`HEPTASCOPE_DEFAULT_SOURCE` を書いた時だけ決まる（上の「0.45.x 以前から上げる」）。`#source=castlist` の URL はそのまま開ける。`#source` の無い URL は、既定を書いていなければ、初めは選ぶ画面で開く。
- 前の 3 つの設定は、起こす行から外す（0.34.x までは、残っていても起きた。0.35.0 からは、残っていると起きない）。

### 0.4.0 以前から上げる

0.4.0 以前（前の名 usagescope）から上げる時は、5 を前の名 `usagescope` で打ち、6 は今の「起こす」のとおり、名 `heptascope` と今の設定で起こす（0.5.0 で、image・設定・container の名を usagescope から hexascope に、0.35.0 で heptascope に替えた。host の口は同じ。CHANGELOG の 0.5.0 と 0.35.0）。

## 戻す

前のバージョンで、「バージョンを上げる」の 4〜8 をする（data を持たないので、戻す物は無い）。4 と 6 の `latest` は戻す先のバージョン `v<version>` に替え（`latest` はいちばん新しいバージョンを指すので、前のバージョンにならない）、6 の「新しいバージョン」と 7 の「上げたバージョン」は、戻す先のバージョンと読む。

0.35.0 から 0.34.0 以前へ戻す時は、前の名で起こす: 5 は今の名 `heptascope` で打ち、image は `ghcr.io/uraitakahito/hexascope:v<version>`（名を替えた後に、GitHub の package も手元の image も消したので、どこからも取れない。要る時は、repo の tag `v<version>` を取り出し、その `Containerfile` で image を作り直す。作り直した image の digest は release の物と違うので、release の digest では照らさない）、設定の名の頭は `HEXASCOPE_`、container の名は `hexascope`。受け渡しの名が `heptascope/1` だけのデータソースは、0.34.0 以前では読めない（データソースも前の名に戻す）。

0.5.0 から 0.4.0 以前へ戻す時は、前の名で起こす: image は `ghcr.io/uraitakahito/usagescope:v<version>`（package を消した後は、手元の image の倉にある物。`docker image ls`・`container image ls` で見る）、設定は `USAGESCOPE_CASTLIST_URL`、container の名は `usagescope`。

## 確かめる

1. 動いている container の一覧（`docker container ls`・`container list`）に `heptascope` が出る。
2. `curl -s http://127.0.0.1:8804/healthz` が `{"status":"ok","version":"<version>","now":"…","web":"built"}` の中身を返す（`version` が起こしたバージョン。**`web` が `built`**: 埋め込んだ画面が build した物。`placeholder` なら、画面の入っていない image）。これは heptascope 自身が生きているかで、データソースには聞かない。
3. `lsof -nP -iTCP:8804 -sTCP:LISTEN` が `127.0.0.1:8804` だけを出す（`*:` で始まる行があれば LAN に開いている）。何も出ない時は、`sudo` を付けて打つ（Linux の Docker では、待ち受けるのが root の process）。Docker なら、`docker port heptascope` が `8080/tcp -> 127.0.0.1:8804` だけを出すかでも見られる。
4. ブラウザで `http://127.0.0.1:8804/` を開き、散布図の画面が出る（[画面](ui.md)）。既定のデータソース（`HEPTASCOPE_DEFAULT_SOURCE`）を書かず、データソースが 2 つ以上なら、初めて開いたブラウザ（`#source` も覚えたデータソースも無い物）には「データソースを選んでください」が出る（0.46.0 から）。選べば散布図が出る。「（データソースの名）に届きません」と出た時は、`curl -s 'http://127.0.0.1:8804/api/frame?source=<名>&from=<RFC 3339>&to=<RFC 3339>'` が frame を返すかを見る。502 なら、記録（上の「container の道具」）の `データソースに聞けない`・`データソースの答えを frame として読めない`・`データソースの答えが問いと合わない` の行（`source=` データソースの名・`api=` 聞く先・`error=` 詳しい訳。名が引けないのか、port が違うのか、パスが無い（古い castlist の 404）のかは、ここで分かる）を読む。
5. 画面が 403 になる時は、記録の `refused` の行（`reason="host"` は `Host` が `127.0.0.1`・`localhost` でない、`reason="origin"` は `Origin` の付いた書く要求、`reason="method"` は `GET`・`HEAD` のほかの method）を読む。
6. 記録の頭の行が `heptascope <version> listen=0.0.0.0:8080 sources=<データソースの名>` で終わる（`sources=` はデータソースの名を書いた順に `,` でつないだ物で、聞く先は出さない（`HEPTASCOPE_SOURCE_HOSTS` で送る Host を替えた物は `名(host=<字>)`。例 `sources=castlist(host=127.0.0.1)`）。`HEPTASCOPE_DEFAULT_SOURCE` を書いた時だけ、後ろに ` default=<既定のデータソースの名>` が続く）。
