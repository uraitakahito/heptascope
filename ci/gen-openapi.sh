#!/usr/bin/env bash
# 口の OpenAPI の docs（docs/api-reference/heptascope.openapi.json）を、server の code から作る。置いた物は repo に入れ、手で直さない。
#   ci/gen-openapi.sh          作り直して、置き直す
#   ci/gen-openapi.sh --check  作り直した物が、置いてある物と同じかを見る（違えば差の頭を出して exit 1。CI の job test が流す）
# 作るのは server の feature openapi の example（crates/server/examples/openapi.rs）。口の path・引数・答えの型は handler の注と型から、
# 誤りの応答は誤りの表（crates/server/src/errors.rs）から、/api/frame の本文の形は受け渡しの JSON Schema（docs/src/protocol/heptascope-1.schema.json）
# から写す。どれかを替えたら、これを流して、作り直した物を同じ commit に入れる。
# 試験は ci/test-gen-openapi.sh。
# 使い方: ci/gen-openapi.sh [--check]
set -euo pipefail
finished=false

root=$(cd "$(dirname "$0")/.." && pwd)
out="${GEN_OPENAPI_OUT:-$root/docs/api-reference/heptascope.openapi.json}"
mode=${1:-}
case "$mode" in
  "" | --check) ;;
  *)
    echo "使い方: ci/gen-openapi.sh [--check]" >&2
    finished=true
    exit 2
    ;;
esac

work=$(mktemp)
# macOS の bash 3.2 は、set -u の誤りで止まっても exit 0 を返すことがあるので、終えた印の無い 0 を 1 に替える。
trap 'status=$?; rm -f "$work"; if [ "$status" = 0 ] && ! $finished; then echo "NG: 途中で止まった（上の誤りを見る）" >&2; exit 1; fi' EXIT
(cd "$root" && cargo run --quiet --locked -p heptascope --features openapi --example openapi) >"$work"

if [ "$mode" = --check ]; then
  if ! diff -u "$out" "$work" >"$work.diff" 2>&1; then
    head -50 "$work.diff" >&2
    rm -f "$work.diff"
    echo "NG: ${out#"$root"/} が code と違う。ci/gen-openapi.sh を流して、作り直した物を commit する" >&2
    finished=true
    exit 1
  fi
  rm -f "$work.diff"
  echo "ok: ${out#"$root"/} は code と同じ"
else
  mkdir -p "$(dirname "$out")"
  cp "$work" "$out"
  echo "置いた: ${out#"$root"/}"
fi
finished=true
