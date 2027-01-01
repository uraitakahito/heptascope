#!/usr/bin/env bash
# image が、空の image の中で起き、/healthz に答え（埋め込んだ画面が build した物で）、外の Host と browser からの書き込みを断り、
# 入口の HTML が CSP の決まりどおりに出て、画面の wasm が本物で、画面と一緒に配る物の許しの文が /licenses/ で読めて、
# データソースに届いて /api/frame がその frame を中継し、データソースを止めると 502 を返し、止める合図で自分から終わり、起こし直しても答えるかを見る。
# データソースは、ブラウザの試験と同じ偽の物（e2e/frame-stub.mjs。Node で動く）を、host（container の外）に起こす。
# container からは、名 host.docker.internal（docker の host-gateway）で届く。
# 使い方: ci/smoke-image.sh <image>
# container の名は smoke-heptascope で始める（動いている heptascope の設定の守りの match（--name heptascope など）に当てないため）。
# 手元で流す時は、名と port を SMOKE_NAME・SMOKE_PORT・SMOKE_SOURCE_PORT で替えられる（既定は smoke-heptascope と 18814・18815。
# 動いているサービスの port（8801〜8804）とは別の port にする）。
set -euo pipefail

usage='使い方: ci/smoke-image.sh <image>'
image=${1:?$usage}
if [ $# -ne 1 ]; then
  echo "$usage" >&2
  exit 2
fi
name=${SMOKE_NAME:-smoke-heptascope}
port=${SMOKE_PORT:-18814}
url=http://127.0.0.1:$port
tmp=${RUNNER_TEMP:-/tmp}
here=$(cd "$(dirname "$0")" && pwd)
# 偽のデータソース（e2e/frame-stub.mjs）の port・設定に書く名・パス。
source_port=${SMOKE_SOURCE_PORT:-18815}
source_name=records
source_path=/records
stub_pid=

ng() {
  echo "NG: $*" >&2
  exit 1
}
up() {
  for _ in $(seq 1 40); do
    if curl -fsS "$url/healthz"; then return; fi
    sleep 0.5
  done
  return 1
}
# 偽のデータソースを止める（起こした pid だけ）。
stop_stub() {
  if [ -n "$stub_pid" ]; then
    kill "$stub_pid" 2>/dev/null || true
    wait "$stub_pid" 2>/dev/null || true
    stub_pid=
  fi
}
# 後片付け: container を消し、偽のデータソースを止める（落ちた時は、消す前に log を出す）。
cleanup() {
  if docker inspect "$name" >/dev/null 2>&1; then docker logs "$name" || true; fi
  docker rm -f -v "$name" >/dev/null 2>&1 || true
  stop_stub
}
trap cleanup EXIT

# 偽のデータソースを起こす。container から届くよう、どの口でも待ち受ける（この試しの間だけ。返すのは作り物の見本だけ）。
FRAME_STUB_LISTEN="0.0.0.0:$source_port" node "$here/../e2e/frame-stub.mjs" >"$tmp/frame-stub.log" 2>&1 &
stub_pid=$!
for _ in $(seq 1 40); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$source_port$source_path"; then break; fi
  kill -0 "$stub_pid" 2>/dev/null || ng "偽のデータソースが起きなかった: $(cat "$tmp/frame-stub.log")"
  sleep 0.25
done
# データソースは、設定で渡す（heptascope は、設定が無ければ起きない）。host.docker.internal は、container から見た host。
docker run -d --name "$name" --add-host host.docker.internal:host-gateway -p "127.0.0.1:$port:8080" \
  -e "HEPTASCOPE_SOURCES=$source_name=http://host.docker.internal:$source_port$source_path" \
  "$image"
up | tee "$tmp/healthz.json"
jq -e '.status == "ok" and (.version | length > 0) and (.now | length > 0)' "$tmp/healthz.json" >/dev/null
# 埋め込んだ画面が、build した物か（画面を作らずに build すると、代わりの物が埋め込まれ、ここが placeholder になる。その image は通さない）。
jq -e '.web == "built"' "$tmp/healthz.json" >/dev/null || ng "/healthz の web が built でない（画面が埋め込まれていない image）: $(cat "$tmp/healthz.json")"

# アクセス制御: 外の Host は 403・Origin の付いた書く要求は 403・Origin の無い書く要求は 405（heptascope は書くパスを持たない）。
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
test "$(code -H 'Host: evil.example' "$url/healthz")" = 403
test "$(code -X POST -H 'Origin: https://evil.example' --data '{}' "$url/")" = 403
test "$(code -X POST --data '{}' "$url/")" = 405
# 断る答えは、restJson1 の形（header に型の名・本文は JSON の message）。
for header in 'Host: evil.example' 'Origin: https://evil.example'; do
  curl -s -D "$tmp/forbidden-head.txt" -o "$tmp/forbidden.json" -X POST -H "$header" --data '{}' "$url/"
  tr -d '\r' <"$tmp/forbidden-head.txt" | grep -qix 'x-amzn-errortype: forbidden'
  jq -e '.message | length > 0' "$tmp/forbidden.json" >/dev/null
done

# 入口: HTML で、CSP が付き（crates/server/src/lib.rs の CSP と同じ字）、inline の script と style が無い（script は src で読むだけ）。
csp="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"
curl -fsS -D "$tmp/head.txt" -o "$tmp/index.html" "$url/"
tr -d '\r' <"$tmp/head.txt" | grep -qi '^content-type: text/html'
tr -d '\r' <"$tmp/head.txt" | grep -qixF "content-security-policy: $csp"
tr -d '\r' <"$tmp/head.txt" | grep -qix 'x-content-type-options: nosniff'
grep -qi '<!doctype html>' "$tmp/index.html"
if grep -qiE '<style|style=' "$tmp/index.html"; then
  ng "入口に inline の style がある"
fi
test "$(grep -oiE '<script[^>]*>' "$tmp/index.html")" = '<script type="module" src="boot.js">' || ng "入口の script が、決まった 1 つでない"
grep -qF '<script type="module" src="boot.js"></script>' "$tmp/index.html" || ng "入口に中身のある（inline の）script がある"
test "$(code "$url/no/such")" = 404

# 画面の wasm: 型が application/wasm で、頭の 4 byte が wasm の印（\0asm）で、1 MB より大きい（代わりの物は 100 byte ほど）。
curl -fsS -D "$tmp/wasm-head.txt" -o "$tmp/heptascope_bg.wasm" "$url/heptascope_bg.wasm"
tr -d '\r' <"$tmp/wasm-head.txt" | grep -qix 'content-type: application/wasm'
tr -d '\r' <"$tmp/wasm-head.txt" | grep -qix 'x-content-type-options: nosniff'
magic=$(head -c 4 "$tmp/heptascope_bg.wasm" | od -An -tx1 | tr -d ' \n')
test "$magic" = 0061736d || ng "/heptascope_bg.wasm の頭が wasm の印でない（${magic}）"
size=$(wc -c <"$tmp/heptascope_bg.wasm" | tr -d ' ')
test "$size" -gt 1048576 || ng "/heptascope_bg.wasm が小さい（${size} byte。1 MB より大きいはず）"
# wasm を読む JavaScript: JavaScript の型で、代わりの物の字が無い。
curl -fsS -D "$tmp/js-head.txt" -o "$tmp/heptascope.js" "$url/heptascope.js"
tr -d '\r' <"$tmp/js-head.txt" | grep -qi '^content-type: text/javascript'
if grep -qF 'ci/build-web.sh' "$tmp/heptascope.js"; then
  ng "/heptascope.js が代わりの物"
fi

# 画面と一緒に配る物の許しの文（/licenses/<名>）: 画面の crate の一覧は text で、Rust の std の HTML は、画面より狭い CSP で返る。
# 決めた名のほか（server だけの一覧・musl の文・path の形）は 404。
licenses_csp="default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
curl -fsS -D "$tmp/lic-head.txt" -o "$tmp/web.third-party.txt" "$url/licenses/heptascope-web.third-party.txt"
tr -d '\r' <"$tmp/lic-head.txt" | grep -qix 'content-type: text/plain; charset=utf-8' || ng "/licenses/heptascope-web.third-party.txt の型が text/plain でない"
test "$(head -n 1 "$tmp/web.third-party.txt")" = "Third-party licenses" || ng "/licenses/heptascope-web.third-party.txt の頭の行が違う"
grep -q '^  - egui' "$tmp/web.third-party.txt" || ng "/licenses/heptascope-web.third-party.txt に画面の crate（egui）が無い"
curl -fsS -D "$tmp/std-head.txt" -o /dev/null "$url/licenses/rust-std-COPYRIGHT.html"
tr -d '\r' <"$tmp/std-head.txt" | grep -qi '^content-type: text/html' || ng "/licenses/rust-std-COPYRIGHT.html の型が text/html でない"
tr -d '\r' <"$tmp/std-head.txt" | grep -qixF "content-security-policy: $licenses_csp" || ng "/licenses/rust-std-COPYRIGHT.html の CSP が違う"
for lic in heptascope-server.third-party.txt musl-COPYRIGHT ..%2Fheptascope-server; do
  test "$(code "$url/licenses/$lic")" = 404 || ng "/licenses/$lic が 404 でない"
done

# 前のバージョンが画面に設定を渡した口（/api/config）は無い。
test "$(code "$url/api/config")" = 404 || ng "/api/config が 404 でない"
grep -qF 'href="licenses/heptascope-web.third-party.txt"' "$tmp/index.html" || ng "入口が許しの文の一覧を指していない"

# データソースの一覧（/api/sources）: 設定に書いた名が 1 つ。既定は設定していないので、default の欄が無い。
curl -fsS -o "$tmp/sources.json" "$url/api/sources"
jq -e --arg name "$source_name" '(has("default") | not) and ([.sources[].name] == [$name])' "$tmp/sources.json" >/dev/null ||
  ng "/api/sources が、設定の名 1 つで既定の無い形でない: $(cat "$tmp/sources.json")"

# データソースを読むパス（/api/frame）: 名を書いた問いを、そのデータソースへ中継する。container の外のデータソースに届く。
# 直近 1 日の窓。時刻の作り方は、GNU の date と BSD の date の両方で通る形にする。
to=$(date -u +%Y-%m-%dT%H:%M:%SZ)
from=$(date -u -d '1 day ago' +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -v-1d +%Y-%m-%dT%H:%M:%SZ)
frame="$url/api/frame?source=$source_name&from=$from&to=$to"
status=$(curl -s -D "$tmp/frame-head.txt" -o "$tmp/frame.json" -w '%{http_code}' "$frame")
test "$status" = 200 || ng "/api/frame が $status を返した（データソースに届いていない）: $(cat "$tmp/frame.json")"
tr -d '\r' <"$tmp/frame-head.txt" | grep -qix 'content-type: application/json'
tr -d '\r' <"$tmp/frame-head.txt" | grep -qix 'cache-control: no-store'
jq -e '.protocol == "heptascope/1" and .truncated == false and (.asOf | length > 0) and (.values | type == "array") and (.fields | length > 0)' "$tmp/frame.json" >/dev/null
# 一覧に無い名は 404（データソースには聞かない）。
test "$(code "$url/api/frame?source=nope&from=$from&to=$to")" = 404
# source を書かない問いは、既定を設定していないので 400（errors.rows.source。データソースには聞かない）。引数の誤りも 400。
status=$(curl -s -o "$tmp/no-source.json" -w '%{http_code}' "$url/api/frame?from=$from&to=$to")
test "$status" = 400 || ng "source の無い /api/frame が $status を返した: $(cat "$tmp/no-source.json")"
jq -e '.code == "errors.rows.source"' "$tmp/no-source.json" >/dev/null ||
  ng "source の無い /api/frame の誤りの code が errors.rows.source でない: $(cat "$tmp/no-source.json")"
test "$(code "$url/api/frame")" = 400

# 止める合図（SIGTERM）で、自分から終わるか（PID 1 は受け口が無いと合図を無視し、docker が 10 秒後に SIGKILL で落とす:
# 終わりの code が 137 になる）。起こし直しても答える。
docker stop "$name"
test "$(docker inspect -f '{{.State.ExitCode}}' "$name")" = 0
docker start "$name"
up | tee "$tmp/healthz.json"
jq -e '.status == "ok" and .web == "built"' "$tmp/healthz.json" >/dev/null
# 起きた時の行に、バージョン・待ち受ける所・データソースの名が出る。既定は設定していないので default= は無い（grep -q に pipe でつながない: grep が先に
# 終わると、書く側が SIGPIPE で落ちる）。
logs=$(mktemp)
docker logs "$name" >"$logs" 2>&1
grep -q "heptascope .* listen=0.0.0.0:8080 sources=$source_name\$" "$logs" || ng "起きた時の行が、既定の無い形でない: $(grep 'heptascope .* listen=' "$logs")"
grep -q 'signal SIGTERM' "$logs"
rm -f "$logs"

# データソースを止めても、heptascope は生きていると答え、入口は出る。データソースを読むパスは 502（restJson1 の形の BadGateway）。
stop_stub
curl -fsS "$url/healthz" >/dev/null
curl -fsS -o /dev/null "$url/"
test "$(curl -s -D "$tmp/frame-head.txt" -o "$tmp/frame.json" -w '%{http_code}' --max-time 25 "$frame")" = 502
tr -d '\r' <"$tmp/frame-head.txt" | grep -qix 'x-amzn-errortype: badgateway'
jq -e '.message | length > 0' "$tmp/frame.json" >/dev/null
echo "image は動く: ${image}"
