#!/usr/bin/env bash
# ci/gen-openapi.sh --check の試験。置いてある物の写しを 1 字替えると落ち、そのままなら通るかを見る（置いてある物は替えない）。
# 期待と違えば、その場合を出して exit 1。CI の job test が流す。
# 使い方: ci/test-gen-openapi.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
placed="$here/../docs/api-reference/heptascope.openapi.json"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0

# $1 は場合の名、$2 は期待する exit、$3 は比べる file。
expect() {
  local name=$1 want=$2 got=0
  GEN_OPENAPI_OUT=$3 "$here/gen-openapi.sh" --check >"$work/out" 2>&1 || got=$?
  if [ "$got" = "$want" ]; then
    echo "ok: ${name}（exit ${got}）"
  else
    echo "NG: ${name}: exit ${got}（期待は ${want}）" >&2
    cat "$work/out" >&2
    fail=1
  fi
}

cp "$placed" "$work/same.json"
expect "置いてある物と同じ" 0 "$work/same.json"
sed 's/"version": "1"/"version": "0"/' "$placed" >"$work/changed.json"
cmp -s "$placed" "$work/changed.json" && { echo "NG: 写しを替えられなかった" >&2; exit 1; }
expect "1 字違う" 1 "$work/changed.json"
expect "置いていない" 1 "$work/missing.json"
exit "$fail"
