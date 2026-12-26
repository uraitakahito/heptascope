#!/usr/bin/env bash
# ci/push-image.sh の試験。偽の docker を PATH の頭に置き、置ける・途中で断られる・止まる・許しが無い、の形で打つ。
# 網にも本物の docker にも触らない。期待と違えば、その場合を出して exit 1。CI の job `test` が流す。
# 使い方: ci/test-push-image.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
script="$here/push-image.sh"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0

# 偽の docker: `docker push <ref>` の回ごとに、$FAKE_DIR/plan.txt の次の行のとおりに振る舞い、打たれた引数を calls.txt に書く。
#   ok = 置ける・hang = 答えずに止まる・stuck = 止まり、終われの合図（TERM）も聞かない・ほかの字 = その字を誤りに出して 1 で終わる。行が尽きたら ok。
mkdir "$work/bin"
cat >"$work/bin/docker" <<'FAKE'
#!/usr/bin/env bash
echo "$*" >>"$FAKE_DIR/calls.txt"
step=$(sed -n "$(grep -c '' "$FAKE_DIR/calls.txt")p" "$FAKE_DIR/plan.txt")
case "${step:-ok}" in
  ok) echo "v1.0.0: digest: sha256:0 size: 737" ;;
  hang) exec sleep 30 ;;
  stuck) trap '' TERM; exec sleep 30 ;;
  *) echo "$step" >&2; exit 1 ;;
esac
FAKE
chmod +x "$work/bin/docker"

ref=ghcr.io/example/app:v1.0.0

# $1 は場合の名、$2 は期待する exit、$3 は期待する docker push の回数、$4 は出力に在るべき字（空なら見ない）、
# $5 は偽の docker の筋書き、残りは script の引数（無ければ $ref）。
expect() {
  local name=$1 want=$2 pushes=$3 text=$4 plan=$5 got=0 count
  shift 5
  [ $# -gt 0 ] || set -- "$ref"
  printf '%s\n' "$plan" >"$work/plan.txt"
  : >"$work/calls.txt"
  PATH="$work/bin:$PATH" FAKE_DIR="$work" PUSH_IMAGE_WAIT=1 PUSH_IMAGE_MAX_WAIT="${max:-60}" PUSH_IMAGE_TRY_SECONDS=2 PUSH_IMAGE_TOTAL_SECONDS="${total:-20}" \
    "$script" "$@" >"$work/out.txt" 2>&1 || got=$?
  count=$(grep -c '' "$work/calls.txt" || true)
  if [ "$got" = "$want" ] && [ "$count" = "$pushes" ] && { [ -z "$text" ] || grep -qF -- "$text" "$work/out.txt"; }; then
    echo "ok: ${name}（exit ${got}・置きは ${count} 回）"
  else
    echo "NG: ${name}: exit ${got}・置きは ${count} 回（期待は exit ${want}・${pushes} 回・「${text}」の字）" >&2
    sed 's/^/  /' "$work/out.txt" >&2
    fail=1
  fi
}

# 2026-12-26 の four-keys-view v0.1.0 と、2026-11-28 の heptascope v0.2.0 の job push の誤りの字（AI-115）。
blob='unknown blob'
eof='Put "https://ghcr.io/v2/example/app/manifests/v1.0.0": EOF'

expect "置ければ、1 度だけ置く" 0 1 "置いた: $ref" ok
if [ "$(cat "$work/calls.txt")" != "push $ref" ]; then
  echo "NG: 置いた image が、引数の物と違う" >&2
  cat "$work/calls.txt" >&2
  fail=1
fi
expect "docker の出力（digest の行）を出す" 0 1 "v1.0.0: digest: sha256:0" ok
expect "unknown blob で断られたら、置き直す" 0 2 "::warning::" "$blob"
if [ "$(sort -u "$work/calls.txt")" != "push $ref" ]; then
  echo "NG: 置き直した image が、引数の物と違う" >&2
  cat "$work/calls.txt" >&2
  fail=1
fi
expect "置き直す前の回の誤りも出す" 0 2 "$blob" "$blob"
expect "EOF が 2 度続いても、置き直す" 0 3 "::warning::" "$eof
$eof"
expect "答えずに止まったら、切って置き直す" 0 2 "2 秒で終わらないので切った" hang
expect "終われの合図を聞かなくても、切って置き直す" 0 2 "2 秒で終わらないので切った" stuck
max=1 expect "待ちは、上限より延ばさない" 0 4 "::warning::" "$blob
$blob
$blob"
if [ "$(grep -cF '。1 秒待って置き直す' "$work/out.txt")" != 3 ]; then
  echo "NG: 待ちが上限（1 秒）を越えた" >&2
  cat "$work/out.txt" >&2
  fail=1
fi
# 待ちは 1 秒・2 秒。2 つ目の待ちで長さ（3 秒）に届くが、あきらめずに、その終わりでもう 1 度置く。
total=3 expect "長さを使い切るまで置き直し、それでも置けなければ落ちる" 1 3 "::error::" "$blob
$blob
$blob
$blob"
# 待っても直らない物は、置き直さずに落ちる。
expect "置く許しが無ければ、すぐ落ちる" 1 1 "::error::" "denied: permission_denied: write_package"
expect "login が断られたら、すぐ落ちる" 1 1 "::error::" "unauthorized: incorrect username or password"
expect "手元に image が無ければ、すぐ落ちる" 1 1 "::error::" "An image does not exist locally with the tag: $ref"
expect "引数が無ければ断る" 2 0 "使い方" ok ""

if [ "$fail" -ne 0 ]; then
  echo "push-image.sh の試験に落ちた" >&2
  exit 1
fi
echo "push-image.sh の試験: 通った"
