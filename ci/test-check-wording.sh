#!/usr/bin/env bash
# 字の見張り（ci/check-wording.sh）が、悪い例を「当たった」訳で落とすかを見る（当てなければ落とす）。
# 終了コードだけでなく、当たった file と行と NG の行が stderr に出ることまで見る（script が壊れて落ちただけ、を通さない）。
# 空白を含む folder に置いた file も当てること（file の名を 1 つずつ渡せているか）も見る。
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

fail() {
  echo "NG: $*" >&2
  exit 1
}

# 悪い例 1 つ: exit 1 で、stderr に「<file>:<行>:」と「NG: 公開する字に」が出る。
expect_hit() {
  local file=$1 err status=0
  err=$("$here/check-wording.sh" "$file" 2>&1 >/dev/null) || status=$?
  [ "$status" -eq 1 ] || fail "$file: exit 1 でない（${status}）"
  printf '%s\n' "$err" | grep -qF "$file:3:" || fail "$file: 当たった file と行が出ない: $err"
  printf '%s\n' "$err" | grep -q '^NG: 公開する字に' || fail "$file: NG の行が出ない: $err"
}

# bad-locale.ftl は、画面の訳の file（crates/app/locales）の英語の字の例。
for name in bad-wording.md bad-home.md bad-label.md bad-usage.md bad-locale.ftl bad-source.md bad-source-locale.ftl bad-actor.md \
  bad-destination-task.md bad-destination-actor.md bad-destination-graph.md bad-destination-label.ftl \
  bad-session.md bad-session-locale.ftl bad-member.md \
  bad-machine-run.md bad-machine-this.md bad-machine-same.md bad-machine-load.md \
  bad-agent-locale.ftl bad-token.schema.json bad-castlist-code.rs bad-column-code.rs bad-agent-doc.md bad-roster-doc.md; do
  expect_hit "$here/testdata/$name"
done

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/with space"
cp "$here/testdata/bad-wording.md" "$tmp/with space/bad.md"
expect_hit "$tmp/with space/bad.md"

# 当たらない file は exit 0。
printf '# 見張りの試し\n\nmacOS でも動く。ラベルで絞り込む。データソースを選ぶ。\n' > "$tmp/good.md"
"$here/check-wording.sh" "$tmp/good.md" >/dev/null 2>&1 || fail "当たらない file で落ちた"

# コンピューターを指さない「機械」（機械の token・機械で確かめる・機械的に）は当てない（t-3xtr）。
printf '# 見張りの試し\n\nOIDC の機械の token を使う。形を機械で確かめる。機械的に書き出す。\n' > "$tmp/machine-ok.md"
"$here/check-wording.sh" "$tmp/machine-ok.md" >/dev/null 2>&1 || fail "コンピューターを指さない「機械」で落ちた"

# 前の名を述べる鉤括弧の「アクター」「担当」は当てない。
printf '# 見張りの試し\n\n項目「アクター」を「セッション」に、「担当」を「メンバー」に替えた。\n' > "$tmp/quoted.md"
"$here/check-wording.sh" "$tmp/quoted.md" >/dev/null 2>&1 || fail "鉤括弧の「アクター」「担当」で落ちた"

# CHANGELOG.md の「源」「席」は当てない（出したバージョンの記録）。ほかの前の呼び方は当てる。
mkdir "$tmp/log"
printf '# 変えたこと\n\n外の源を足したバージョン。\n' > "$tmp/log/CHANGELOG.md"
"$here/check-wording.sh" "$tmp/log/CHANGELOG.md" >/dev/null 2>&1 || fail "CHANGELOG.md の「源」で落ちた"
printf '# 変えたこと\n\n点の種類「席ごとの使用量と出来事」を足したバージョン。\n' > "$tmp/log/CHANGELOG.md"
"$here/check-wording.sh" "$tmp/log/CHANGELOG.md" >/dev/null 2>&1 || fail "CHANGELOG.md の「席」で落ちた"
printf '# 変えたこと\n\n費えの画面を足したバージョン。\n' > "$tmp/log/CHANGELOG.md"
expect_hit "$tmp/log/CHANGELOG.md"

# CHANGELOG.md の「アクター」「担当」も当てない（出したバージョンの記録）。
printf '# 変えたこと\n\n点の種類をアクターごとにしたバージョン。DevOps Engineer 担当が起こす。\n' > "$tmp/log/CHANGELOG.md"
"$here/check-wording.sh" "$tmp/log/CHANGELOG.md" >/dev/null 2>&1 || fail "CHANGELOG.md の「アクター」「担当」で落ちた"

# CHANGELOG.md の行き先の path は当てない（0.16.0 の節に、前に外した link の path が残る。出したバージョンの記録）。
printf '# 変えたこと\n\n課題の筋への link（<callboardLink>/messages/tasks/<Key>）を足したバージョン。\n' > "$tmp/log/CHANGELOG.md"
"$here/check-wording.sh" "$tmp/log/CHANGELOG.md" >/dev/null 2>&1 || fail "CHANGELOG.md の行き先の path で落ちた"

# 特定のデータだけの言葉（t-86rf）: コードは試験より前の行だけを見て、印（check-wording: off から on まで）の内は見ない。
cat > "$tmp/code-ok.rs" <<'EOF'
// check-wording: off（前のバージョンの設定の名）
const UNREAD: &str = "HEPTASCOPE_AGENT_DOCS_URL";
// check-wording: on
#[cfg(test)]
mod tests {
    const FIRST: &str = "outputTokens";
}
EOF
"$here/check-wording.sh" "$tmp/code-ok.rs" >/dev/null 2>&1 || fail "試験の行か、印の内の行で落ちた"
# 印の後ろは、また見る。
printf '// check-wording: off\n// check-wording: on\nconst SOURCE: &str = "castlist";\n' > "$tmp/code-after.rs"
expect_hit "$tmp/code-after.rs"
# 閉じていない印は、終わりまで黙って通さずに落とす。
printf '// 見張りの試し\n\n// check-wording: off\nconst SOURCE: &str = "castlist";\n' > "$tmp/code-open.rs"
expect_hit "$tmp/code-open.rs"
# 見本（sample.rs）は見ない。docs では、データソースの例として castlist を挙げてよく、例のページは見ない。
printf 'const FIRST: &str = "outputTokens";\n' > "$tmp/sample.rs"
printf '# 見張りの試し\n\ncastlist をデータソースにする。\n' > "$tmp/source-ok.md"
printf '# 例\n\n点の色で agent を見分ける。\n' > "$tmp/example-castlist.md"
for name in sample.rs source-ok.md example-castlist.md; do
  "$here/check-wording.sh" "$tmp/$name" >/dev/null 2>&1 || fail "$name で落ちた"
done

# 見る file が無ければ exit 1。
status=0
"$here/check-wording.sh" "$tmp/nothing-here" >/dev/null 2>&1 || status=$?
[ "$status" -eq 1 ] || fail "見る file が無いのに exit 1 でない（${status}）"

echo "ok: 字の見張りは、悪い例 25 個と空白のある path・印の外の行・閉じていない印を当て、当たらない file・コンピューターを指さない「機械」・鉤括弧の「アクター」「担当」と CHANGELOG.md の「源」「席」「アクター」「担当」・行き先の path と、試験・見本・例のページ・印の内の行を通す"
