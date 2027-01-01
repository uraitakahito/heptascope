#!/usr/bin/env bash
# 本（docs/book）を作る。docs の workflow の「本を作る」と、roster push の確かめ（docs-build）が流す。
#   1. mdbook build docs（ci/mdbook-build.sh。作る間に ERROR・WARN の行が出たら落とす）
#   2. 同梱の Redoc が決めたバージョンの物かを見る（ci/docs-redoc.sh --check）
#   3. 「サーバーの API」のページ（docs/api-reference/ の Redoc のページ・手で書いた決まり・OpenAPI）を、mdBook の描いた
#      docs/book/api-reference/index.html の上に置く（目次と検索の索引は mdBook の物のまま、開くと Redoc のページになる）
#   4. 本に要る file が揃ったかを見る
# 使い方: ci/docs-build.sh
set -euo pipefail
finished=false
# macOS の bash 3.2 は、set -u の誤りで止まっても exit 0 を返すことがあるので、終えた印の無い 0 を 1 に替える。
trap 'status=$?; if [ "$status" = 0 ] && ! $finished; then echo "NG: 途中で止まった（上の誤りを見る）" >&2; exit 1; fi' EXIT

root=$(cd "$(dirname "$0")/.." && pwd)
book="$root/docs/book"
src="$root/docs/api-reference"

"$root/ci/mdbook-build.sh" "$root/docs"
"$root/ci/docs-redoc.sh" --check
mkdir -p "$book/api-reference"
cp "$src/index.html" "$src/init.js" "$src/style.css" "$src/guide.md" "$src/heptascope.openapi.json" "$book/api-reference/"
rm -rf "$book/api-reference/redoc"
cp -R "$src/redoc" "$book/api-reference/redoc"

for f in index.html api.html api-reference/index.html api-reference/init.js api-reference/style.css api-reference/guide.md \
  api-reference/heptascope.openapi.json api-reference/redoc/redoc.standalone.js api-reference/redoc/LICENSE \
  api-reference/redoc/redoc.standalone.js.LICENSE.txt protocol/heptascope-1.schema.json; do
  [ -f "$book/$f" ] || { echo "NG: 本に docs/book/$f が無い" >&2; exit 1; }
done
grep -q 'id="redoc-container"' "$book/api-reference/index.html" || {
  echo "NG: docs/book/api-reference/index.html が Redoc のページでない（mdBook の物のまま）" >&2
  exit 1
}
echo "ok: 本を作った（docs/book）"
finished=true
