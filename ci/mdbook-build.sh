#!/usr/bin/env bash
# mdbook build を流し、作る間に ERROR・WARN の行が 1 つでも出たら落とす。ci/docs-build.sh が、mdbook build の代わりに呼ぶ。
#   - mdbook は、`{{#include …}}` の先の file が無くても ERROR の行を出すだけで exit 0 で終わる（0.5.4 で見た）。
#     そのままでは、図や埋めた file が消えても CI が落ちないので、出力の行の頭の水準（ERROR・WARN）で判じる。
#   - SUMMARY.md に在って file の無い章は、book.toml の `create-missing = false` で mdbook が自分で落ちる（exit 0 以外）。
#   - mdbook の出力は、そのまま出す（落ちた訳が CI の log に残る）。
# 試験は ci/test-mdbook-build.sh。
# 使い方: ci/mdbook-build.sh [mdbook build の引数…]（引数はそのまま mdbook build に渡す。前に置いた環境変数も届く）
set -euo pipefail
finished=false
out=$(mktemp)
# macOS の bash 3.2 は、set -u の誤りで止まっても exit 0 を返すことがあるので、終えた印の無い 0 を 1 に替える。
trap 'status=$?; rm -f "$out"; if [ "$status" = 0 ] && ! $finished; then echo "NG: 途中で止まった（上の誤りを見る）" >&2; exit 1; fi' EXIT

status=0
mdbook build "$@" >"$out" 2>&1 || status=$?
cat "$out"
if [ "$status" -ne 0 ]; then
  echo "mdbook-build: mdbook build が exit ${status} で落ちた" >&2
  exit 1
fi

# 行の頭（前の空白の後）の水準だけを見る。色の印（ESC [ … m）は外してから見る（端末に出す時に付きうる）。
# 本文の中の「ERROR」の字（INFO の行の中など）は当てない。
if grep -Eq '^[[:space:]]*(ERROR|WARN)([[:space:]]|$)' < <(sed $'s/\x1b\\[[0-9;]*m//g' "$out"); then
  echo "mdbook-build: mdbook build が ERROR か WARN の行を出した（上の出力）" >&2
  exit 1
fi
finished=true
