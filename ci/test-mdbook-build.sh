#!/usr/bin/env bash
# ci/mdbook-build.sh の試験。期待と違えば、その場合を出して exit 1。
#   - 旗なし: 偽の mdbook を PATH の頭に置き、決めた出力と exit で打つ（mdbook が要らない。CI の job `test` が流す）。
#   - --with-mdbook: 上に加え、本物の mdbook で、この repo の ci/ と docs/ の写しを ci/docs-build.sh で作る（そのまま・include の先が無い・
#     章の file が無い）。mdbook のバージョンを上げて出力の形が変わった時に、検査が黙って通るようになっていないかを見る（docs.yml と push の前の確かめが流す）。
#     ci/docs-build.sh はほかの検査でも 1 で落ちるので、欠けた本では、出力に ci/mdbook-build.sh の誤りの行（mdbook-build:）が在ることも見る。
# 使い方: ci/test-mdbook-build.sh [--with-mdbook]
set -euo pipefail
finished=false

here=$(cd "$(dirname "$0")" && pwd)
script="$here/mdbook-build.sh"
with_mdbook=0
case "${1:-}" in
  "") ;;
  --with-mdbook) with_mdbook=1 ;;
  *)
    echo "使い方: ci/test-mdbook-build.sh [--with-mdbook]" >&2
    exit 2
    ;;
esac

work=$(mktemp -d)
# macOS の bash 3.2 は、set -u の誤りで止まっても exit 0 を返すことがあるので、終えた印の無い 0 を 1 に替える。
trap 'status=$?; rm -rf "$work"; if [ "$status" = 0 ] && ! $finished; then echo "NG: 途中で止まった（上の誤りを見る）" >&2; exit 1; fi' EXIT
fail=0

# $1 は場合の名、$2 は期待する exit（0 か 1）、$3 は出力に在るべき字（空なら見ない）、残りは打つ命令。PATH は呼ぶ側が決める。
run_case() {
  local name=$1 want=$2 needle=$3 got=0
  shift 3
  "$@" >"$work/out.txt" 2>&1 || got=$?
  if [ "$got" -ne "$want" ]; then
    echo "NG: ${name}: exit ${got}（期待は ${want}）。出力:" >&2
    sed 's/^/  | /' "$work/out.txt" >&2
    fail=1
  elif [ -n "$needle" ] && ! grep -qF -- "$needle" "$work/out.txt"; then
    echo "NG: ${name}: exit ${got} だが、出力に「${needle}」の行が無い（ほかの検査で落ちた）。出力:" >&2
    sed 's/^/  | /' "$work/out.txt" >&2
    fail=1
  else
    echo "ok: ${name}（exit ${got}）"
  fi
}

# 偽の mdbook: FAKE_DIR の output の字を出し、status の数で終わる。打たれた引数を args.txt に書く。
mkdir "$work/bin"
cat >"$work/bin/mdbook" <<'FAKE'
#!/usr/bin/env bash
printf '%s\n' "$*" >"$FAKE_DIR/args.txt"
cat "$FAKE_DIR/output"
exit "$(cat "$FAKE_DIR/status")"
FAKE
chmod +x "$work/bin/mdbook"

# $1 は場合の名、$2 は期待する exit、$3 は偽の mdbook の exit、$4 は偽の mdbook の出力（printf の形）、残りは ci/mdbook-build.sh に渡す引数。
fake() {
  local name=$1 want=$2 status=$3 output=$4
  shift 4
  # shellcheck disable=SC2059
  printf "$output" >"$work/output"
  printf '%s\n' "$status" >"$work/status"
  PATH="$work/bin:$PATH" FAKE_DIR="$work" run_case "偽: ${name}" "$want" "" "$script" "$@"
}

info=' INFO Book building has started\n INFO Running the html backend\n INFO HTML book written to docs/book\n'
fake "INFO だけ" 0 0 "$info"
fake "include の先が無い（ERROR の行。mdbook は exit 0）" 1 0 \
  ' INFO Book building has started\nERROR Error updating "{{#include ../figures/a.svg}}", Could not read file\n WARN Caused By: No such file or directory (os error 2)\n INFO Running the html backend\n'
fake "WARN の行だけ" 1 0 "$info"' WARN unknown config key\n'
fake "色の印の付いた ERROR の行" 1 0 ' INFO start\n\033[31mERROR\033[0m Error updating\n'
fake "行の頭に空白の無い WARN" 1 0 'WARN something\n'
fake "mdbook が exit 101 で落ちた" 1 101 'ERROR failed to read chapter a.md\n'
fake "mdbook が exit 1 で、出力が無い" 1 1 ''
fake "INFO の行の中の ERROR の字" 0 0 ' INFO page title: ERROR handling\n INFO WARN is a word here\n'
fake "ERROR で始まる別の語" 0 0 ' INFO start\nERRORS are fine\n'
fake "出力が無い（exit 0）" 0 0 ''

# 渡した引数が、そのまま mdbook build に届くか。
# $1 は場合の名、$2 は mdbook に届くべき引数の字、残りは ci/mdbook-build.sh に渡す引数。
args() {
  local name=$1 want=$2
  shift 2
  fake "$name" 0 0 "$info" "$@"
  if [ "$(cat "$work/args.txt")" = "$want" ]; then echo "ok: ${name}: mdbook に ${want} を渡した"; else
    echo "NG: ${name}: mdbook に $(cat "$work/args.txt") を渡した（期待は ${want}）" >&2
    fail=1
  fi
}
args "引数なし" "build"
args "引数を渡す" "build -d book/en" -d book/en

if [ "$with_mdbook" -eq 1 ]; then
  root="$work/root"
  # 写しの ci/docs-build.sh で本を作る。$1 は場合の名、$2 は期待する exit、$3 は出力に在るべき字。
  real() { run_case "本物の mdbook: $1" "$2" "$3" "$root/ci/docs-build.sh"; }
  copy() {
    rm -rf "$root"
    mkdir "$root"
    cp -R "$here" "$root/ci"
    cp -R "$here/../docs" "$root/docs"
    rm -rf "$root/docs/book"
  }

  copy
  real "この repo の本のまま" 0 ""

  copy
  printf '\n{{#include ../figures/missing-for-test.svg}}\n' >>"$root/docs/src/index.md"
  real "include の先が無い" 1 "mdbook-build:"

  copy
  printf -- '- [欠けた章](missing-for-test.md)\n' >>"$root/docs/src/SUMMARY.md"
  real "SUMMARY.md の章の file が無い" 1 "mdbook-build:"
fi

if [ "$fail" -ne 0 ]; then
  echo "mdbook-build.sh の試験に落ちた" >&2
  exit 1
fi
echo "mdbook-build.sh の試験: 通った"
finished=true
