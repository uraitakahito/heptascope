#!/usr/bin/env bash
# 公開する字（README・CHANGELOG・本の docs/src・本の「サーバーの API」の置き場 docs/api-reference（同梱の Redoc の redoc/ は除く））と、画面や答えの字を持つ code（crates/server/src・crates/core/src・
# 画面の crates/app/src・画面の字の訳の file の crates/app/locales（どの言語の file も）・画面の HTML と script の
# crates/server/web-src）と、ブラウザの試験（e2e/tests）に、
# 読む人の環境や、ある人の手元を前提にした言い方と、兄弟の画面でやめた呼び方が無いかを見る。
# heptascope はだれの環境でも動かせる物として公開するので、「この Mac」のように 1 台を指す字や、ある人の home の path を書かない。
# 呼び方は、兄弟（castlist・callboard）の画面で決まった字にそろえる（callboard の ci/check-wording.sh と同じ決まり）:
# 鍵と値の組（labels）は「ラベル」（前の呼び方の「札」は書かない）、使用量のデータの名は「使用量」（前の「費え」は書かない）。
# データを渡す相手（castlist・外の server）は「データソース」（前の呼び方の「データ源」「源」は書かない。t-tbj5）。
# castlist のセッション（roster が名を付けた Claude Code の session 1 つ）は「セッション」。Claude Code が付ける id は
# 「Claude Code の session id」（前の呼び方の「席」「アクター」は書かない。castlist・callboard と同じ。t-65wy・t-2gjz）。
# 人の役目（roster の担当）は「メンバー」（前の呼び方の「担当」は書かない。t-2gjz）。「アクター」「担当」は、前の名を述べる
# 鉤括弧の中（「アクター」）でだけ書ける。
# CHANGELOG.md は、出したバージョンの節に前の呼び方「源」「席」「アクター」「担当」が残る（出したバージョンの記録は書き替えない）ので、
# それらだけは見ない。
# 見る形: 語の Mac（macOS は当てない）・/Users/<名>・札・費え・源・席・鉤括弧の外のアクター・担当・値からの link の行き先
# （/messages/tasks・/actors/・/graph/network・「メッセージの記録」）・コンピューターを指す「機械」（を動かす機械・この機械・
# 同じ機械・機械の中・外・負荷）。源と席とアクターと担当と行き先と機械は CHANGELOG.md のほか
# 1 つでも当たれば、file と行を出して exit 1。見る file を読めない時も exit 1（黙って通さない）。
# 特定のデータだけの言葉も断る（t-86rf。heptascope は、データソースが渡した名と解説をそのまま出し、どのデータも同じに扱う）:
# - 画面の訳（*.ftl）・受け渡しの定義（*.schema.json）・コード（*.rs・*.js・*.html）: agent・トークン（token）・castlist・roster・Claude。
#   コードでは、castlist にしか無い項目の id の字（"costPerResponse" など）も。試験（最初の #[cfg(test)] から後ろ）と見本（sample.rs）は見ない。
# - README と本の docs/src（*.md・例の *.json）: agent・トークン・roster。castlist はデータソースの例として挙げてよい。例のページ
#   （example-castlist.md）とその frame の例（example-usage.json）は見ない。
# - 前のバージョンの設定の名のように、要って残す行は「check-wording: off」と「check-wording: on」の行で囲む（囲みの内は見ない）。
# - CHANGELOG.md とブラウザの試験（*.ts）は見ない。
# 使い方: ci/check-wording.sh [path…]（既定は README.md・CHANGELOG.md・docs/src・docs/api-reference・crates/server/src・crates/core/src・
# crates/app/src・crates/app/locales・crates/server/web-src・e2e/tests）
# build した画面（crates/server/web。git は無視）と、同梱した外の物（docs/api-reference/redoc/。Redoc の束と許しの文）は見ない。
set -euo pipefail

if [ "$#" -eq 0 ]; then
  root=$(cd "$(dirname "$0")/.." && pwd)
  set -- "$root/README.md" "$root/CHANGELOG.md" "$root/docs/src" "$root/docs/api-reference" "$root/crates/server/src" "$root/crates/core/src" \
    "$root/crates/app/src" "$root/crates/app/locales" "$root/crates/server/web-src" "$root/e2e/tests"
fi

# file の名に空白が在っても 1 つずつ渡るように、配列で持つ。
files=()
while IFS= read -r -d '' f; do
  files+=("$f")
done < <(find "$@" -type f -not -path '*/docs/api-reference/redoc/*' -print0 | LC_ALL=C sort -z)
if [ "${#files[@]}" -eq 0 ]; then
  echo "NG: 見る file が無い: $*" >&2
  exit 1
fi

# grep の終了コード: 0 = 当たった・1 = 当たらない・2 以上 = 読めない file などの誤り。
status=0
grep -HnE '(^|[^A-Za-z])Mac([^A-Za-z]|$)|/Users/[A-Za-z]|札|費え' "${files[@]}" >&2 || status=$?
if [ "$status" -eq 0 ]; then
  echo "NG: 公開する字に、1 台の環境やある人の手元を指す言い方か、前の呼び方（「札」「費え」）がある（上の行）。「heptascope を動かす環境」「host」のように、どの環境でも通じる言い方にし、鍵と値の組は「ラベル」、使用量のデータの名は「使用量」と書く" >&2
  exit 1
fi
if [ "$status" -ne 1 ]; then
  echo "NG: 見る file を読めなかった（grep の終了コード ${status}）" >&2
  exit 1
fi

# 前の呼び方「源」「席」は、CHANGELOG.md のほかの file で見る。
source_files=()
for f in "${files[@]}"; do
  [ "$(basename "$f")" = CHANGELOG.md ] || source_files+=("$f")
done
if [ "${#source_files[@]}" -gt 0 ]; then
  status=0
  grep -HnE '源|席' "${source_files[@]}" >&2 || status=$?
  if [ "$status" -eq 0 ]; then
    echo "NG: 公開する字に、前の呼び方「源」「データ源」か「席」がある（上の行）。データを渡す相手は「データソース」、castlist のセッションは「セッション」と書く（資源・電源・出席などのふつうの熟語も当たるので、言い換える）" >&2
    exit 1
  fi
  if [ "$status" -ne 1 ]; then
    echo "NG: 見る file を読めなかった（grep の終了コード ${status}）" >&2
    exit 1
  fi
fi

# 前の呼び方「アクター」「担当」は、CHANGELOG.md のほかの file で、鉤括弧（「」）の外にある物を見る（t-2gjz）。
if [ "${#source_files[@]}" -gt 0 ]; then
  status=0
  hits=$(grep -HnE 'アクター|担当' "${source_files[@]}") || status=$?
  if [ "$status" -gt 1 ]; then
    echo "NG: 見る file を読めなかった（grep の終了コード ${status}）" >&2
    exit 1
  fi
  if [ "$status" -eq 0 ]; then
    # 行から鉤括弧の中を除いて、まだ残る物だけを挙げる。
    hits=$(printf '%s\n' "$hits" | perl -CSD -Mutf8 -ne 'print if (s/「[^」]*」//gr) =~ /アクター|担当/')
    if [ -n "$hits" ]; then
      printf '%s\n' "$hits" >&2
      echo "NG: 公開する字に、前の呼び方「アクター」か「担当」が鉤括弧の外にある（上の行）。castlist のセッションは「セッション」、Claude Code が付ける id は「Claude Code の session id」、人の役目は「メンバー」と書く（前の名を述べる時だけ「アクター」のように鉤括弧で囲む）" >&2
      exit 1
    fi
  fi
fi

# コンピューターを指す「機械」（「を動かす機械」「この機械」「同じ機械」「機械の中・外・負荷」）は、CHANGELOG.md のほかの
# file で見る（t-3xtr）。製品の動く所は「heptascope を動かす環境」、起こし直す所と 127.0.0.1 の内外は「host」と書く。
# 「機械の token」「機械で確かめる」のような、人の手でない意味の「機械」は当てない。
if [ "${#source_files[@]}" -gt 0 ]; then
  status=0
  grep -HnE 'を動かす機械|この機械|同じ機械|機械の(中|外|負荷)' "${source_files[@]}" >&2 || status=$?
  if [ "$status" -eq 0 ]; then
    echo "NG: 公開する字に、コンピューターを指す「機械」（「を動かす機械」「この機械」「同じ機械」「機械の中・外・負荷」）がある（上の行）。「heptascope を動かす環境」「host」「host の中・外」「負荷」のように、どの環境でも通じる言い方にする" >&2
    exit 1
  fi
  if [ "$status" -ne 1 ]; then
    echo "NG: 見る file を読めなかった（grep の終了コード ${status}）" >&2
    exit 1
  fi
fi

# 値からの link の行き先（roster・callboard の画面の path と、その link の名）は、heptascope の外（起こす行の設定）にだけ書く。
# heptascope は行き先を知らない汎用の作りなので、公開する字と code に書かない（t-qppj）。CHANGELOG.md は、0.16.0 の節に
# 前に外した link の path が残るので見ない（出したバージョンの記録は書き替えない）。
if [ "${#source_files[@]}" -gt 0 ]; then
  status=0
  grep -HnE '/messages/tasks|/actors/|/graph/network|メッセージの記録' "${source_files[@]}" >&2 || status=$?
  if [ "$status" -eq 0 ]; then
    echo "NG: 公開する字に、値からの link の行き先（/messages/tasks・/actors/・/graph/network の path か、その link の名「メッセージの記録」）がある（上の行）。行き先は heptascope の外（データソースの frame の links）にだけ書き、本と試験の例は tracker.example のような行き先でない host で書く" >&2
    exit 1
  fi
  if [ "$status" -ne 1 ]; then
    echo "NG: 見る file を読めなかった（grep の終了コード ${status}）" >&2
    exit 1
  fi
fi

# 特定のデータだけの言葉（頭の注の決まり）。file の種類で、断る語を分ける。囲み（off から on まで）が閉じていなければ落とす。
status=0
perl -CSDA -Mutf8 -e '
  my $data = qr/agent|トークン|token|castlist|roster|claude/i;
  my $column = qr/"(?:apiRequestCount|compactWindow|costPerResponse|(?:input|output|cacheRead|cacheWrite)Cost)"/;
  my $docs = qr/agent|トークン|roster/i;
  my $hits = 0;
  for my $file (@ARGV) {
    my ($name) = $file =~ m{([^/]+)$};
    next if $name =~ /^(?:CHANGELOG\.md|sample\.rs|example-castlist\.md|example-usage\.json)$/;
    my $deny = $name =~ /\.(?:ftl|schema\.json)$/ ? $data
      : $name =~ /\.(?:rs|js|html)$/ ? qr/$data|$column/
      : $name =~ /\.(?:md|json)$/ ? $docs
      : next;
    open(my $in, "<", $file) or die "$file: $!\n";
    my $off;
    while (my $line = <$in>) {
      last if $name =~ /\.rs$/ && $line =~ /^\s*#\[cfg\(test\)\]/;
      if ($line =~ /check-wording: off/) { $off = [$., $line]; next }
      if ($line =~ /check-wording: on/) { undef $off; next }
      next if $off || $line !~ $deny;
      print STDERR "$file:$.:$line";
      $hits++;
    }
    if ($off) { print STDERR "$file:$off->[0]:（閉じていない）$off->[1]"; $hits++ }
  }
  exit($hits ? 1 : 0);
' "${files[@]}" || status=$?
if [ "$status" -eq 1 ]; then
  echo "NG: 公開する字に、特定のデータだけの言葉（agent・トークン・castlist・roster・Claude か、castlist にしか無い項目の id）がある（上の行）。「項目」「値」「数」「データソース」のように、どのデータにも通じる言い方にする。castlist の例は docs/src/example-castlist.md に書く。前のバージョンの設定の名のように要る行は、check-wording: off と on の行で囲む" >&2
  exit 1
fi
if [ "$status" -ne 0 ]; then
  echo "NG: 見る file を読めなかった（perl の終了コード ${status}）" >&2
  exit 1
fi
echo "ok: 公開する字に、1 台の環境やある人の手元を指す言い方と、前の呼び方（「札」「費え」「源」「席」「アクター」「担当」）と、値からの link の行き先と、コンピューターを指す「機械」と、特定のデータだけの言葉は無い"
