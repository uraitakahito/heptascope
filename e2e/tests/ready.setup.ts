// ほかの試験より先に 1 度だけ: 起こした heptascope-server が画面を埋め込んだ物か（/healthz）と、データソースの代わり
// （e2e/frame-stub.mjs の records）の見本の行が、ほかの試験の数える形か（tests/helpers.ts の SAMPLE）を確かめる。
// 見本の行は、frame-stub.mjs が、試験の「今」（helpers.ts の NOW）から作る（行とセッションの一覧は、frame-stub.mjs の「見本の行」）。
import { NOW, DOWN, FRAME_STUB, HEPTASCOPE, RECORDS, SAMPLE, test as setup, expect } from './helpers';

const DAY = 24 * 60 * 60 * 1000;

setup('画面を埋め込んだ heptascope-server が起きていて、見本の行が読める', async ({ request }) => {
  // 画面を埋め込んだ build か（埋め込んでいなければ、どの試験も「画面が起きない」で落ちる。訳をここで言う）。
  for (const base of [HEPTASCOPE, DOWN]) {
    const health = await request.get(`${base}/healthz`);
    expect(health.status(), `${base}/healthz`).toBe(200);
    expect((await health.json()).web, 'heptascope-server が画面を埋め込んでいる（先に ci/build-web.sh を流す）').toBe('built');
  }

  // 見本の行は、初めの期間（直近 31 日）に 7 行・セッションは 3 つ（40 日前の行は、窓の外）。heptascope を通しても同じ行。
  const to = new Date(NOW);
  const from = new Date(to.getTime() - 31 * DAY);
  const window = `from=${from.toISOString()}&to=${to.toISOString()}`;
  for (const url of [`${FRAME_STUB}/records?${window}`, `${HEPTASCOPE}/api/frame?source=${RECORDS}&${window}`]) {
    const answer = await request.get(url);
    expect(answer.status(), url).toBe(200);
    const frame = await answer.json();
    expect(frame.source.name, url).toBe(RECORDS);
    const column = (name: string): unknown[] => frame.values[frame.fields.findIndex((f: { name: string }) => f.name === name)];
    expect(column('time'), url).toHaveLength(SAMPLE.month.rows);
    expect(new Set(column('session')).size, url).toBe(3);
    expect(frame.truncated, url).toBe(false);
  }
});
