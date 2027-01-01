#!/usr/bin/env bash
# release の image（手元の <image>:<tag>）を registry に置く。置き損ねたら、置くだけをやり直す。login は呼ぶ側が済ませておく。
# 訳: ghcr.io は、層を受けた後に、受けたはずの層を「unknown blob」と答えて断ることがある。2026-12-26 の four-keys-view v0.1.0 は、
# 層 2 つが Pushed になった 2 秒後に manifest が断られ（AI-115）、2026-11-28 の heptascope v0.2.0 は、層を上げる途中で断られた
# （package の初めの push ではない）。どちらも、落ちた job だけを流し直すと通った。four-keys-view の ci/push-image.sh を写した物
# （直す時は、あちらとそろえる）。job ごと流し直すと、人の手が要り、バージョンが出るのが遅れる。
# 置き直しても中身は変わらない: 置くのは、job check が確かめて渡した同じ image で、層と manifest の digest は同じ。
# 同じ tag が無いことは、呼ぶ側が置く前に 1 度だけ確かめる（ci/check-image-absent.sh）。やり直しの前には確かめ直さない: 前の回の manifest が
# 置けていて答えだけが切れた時、確かめ直すと「もうある」で止まる。同じ image を同じ tag に置き直すだけなので、確かめ直さない。
#   - 1 回の置きは PUSH_IMAGE_TRY_SECONDS 秒で切る（止まったまま待たない。ふつうは 5 秒ほど）。
#   - 待ちは PUSH_IMAGE_WAIT 秒から倍ずつ、PUSH_IMAGE_MAX_WAIT 秒まで延ばす。始めから PUSH_IMAGE_TOTAL_SECONDS 秒たつまで置き直し、
#     その終わりの 1 回も置けなければ落ちる（job push の時間の上限 10 分の内に、終わりの 1 回まで収まる長さ）。
#   - 置く許しが無い（denied。packages: write が無い・package が別の repo に結ばれている）・login が断られた・手元に image が無い時は、
#     待っても直らないので、やり直さずに落ちる。
# やり直したら warning を出す（通った回でも、起きたことが run の画面に残る）。
# 使い方: ci/push-image.sh <image>:<tag>
set -euo pipefail

if [ $# -ne 1 ] || [ -z "$1" ]; then
  echo "使い方: ci/push-image.sh <image>:<tag>" >&2
  exit 2
fi
ref=$1
try_seconds=${PUSH_IMAGE_TRY_SECONDS:-120}
first_wait=${PUSH_IMAGE_WAIT:-10}
max_wait=${PUSH_IMAGE_MAX_WAIT:-60}
total_seconds=${PUSH_IMAGE_TOTAL_SECONDS:-300}

log=$(mktemp)
trap 'rm -f "$log"' EXIT
# 長さは、時計（date +%s）で数える。bash の SECONDS でなく date で読むのは、試験（ci/test-push-image.sh）が偽の date と sleep で
# 時計を作り物にし、置きの回数を load の高さに依らずに決めるため（本物の時計で数えると、load が高い時に偽の docker を起こす手間が
# 長さを食い、置きの回数が減って試験が揺れた）。
started=$(date +%s)
wait=$first_wait
while true; do
  code=0
  timeout -k 5 "$try_seconds" docker push "$ref" >"$log" 2>&1 || code=$?
  cat "$log"
  [ "$code" -ne 0 ] || break
  if grep -qiE 'denied|incorrect username or password|too many failed login attempts|does not exist locally|no such image' "$log"; then
    echo "::error::$ref を置く許しが無いか、login が断られたか、手元に image が無い（待っても直らないので、やり直さない）"
    exit 1
  fi
  why="誤りが返った"
  # 124 は timeout が切った印。TERM で終わらず KILL で切った時は 137。
  case "$code" in 124 | 137) why="${try_seconds} 秒で終わらないので切った" ;; esac
  spent=$(($(date +%s) - started))
  left=$((total_seconds - spent))
  if [ "$left" -le 0 ]; then
    echo "::error::$ref を置けないまま ${spent} 秒たった（終わりの回は、${why}）"
    exit 1
  fi
  [ "$wait" -le "$max_wait" ] || wait=$max_wait
  [ "$wait" -le "$left" ] || wait=$left
  echo "::warning::$ref を置き損ねた（${why}。始めから ${spent} 秒）。${wait} 秒待って置き直す"
  sleep "$wait"
  wait=$((wait * 2))
done
echo "置いた: $ref"
