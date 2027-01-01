// データソースの切り替え（docs/src/ui.md の「データソース」）。相手は、データソースを 2 つ（既定の records と、e2e/frame-stub.mjs の e2e）
// 設定した heptascope（playwright.config.ts の 4 つ目の heptascope）と、データソースが records だけの heptascope（baseURL）。切り替えの button は
// canvas の中なので、画面が data-sources-at に書く中心を押す。
import type { Page } from '@playwright/test';
import { HEPTASCOPE, RECORDS, SAMPLE, STUB, WITH_SOURCES, body, collectProblems, expectCounts, expectSlots, openReady, test, expect } from './helpers';

/** データソースの切り替えの `k` 番目の button の中心（`data-sources-at`）。 */
async function sourceAt(page: Page, k: number): Promise<{ x: number; y: number }> {
  const text = (await body(page).getAttribute('data-sources-at')) ?? '';
  expect(text, 'data-sources-at').toMatch(/^\d+(\.\d+)?,\d+(\.\d+)?(;\d+(\.\d+)?,\d+(\.\d+)?)+$/);
  const [x, y] = text.split(';')[k].split(',').map(Number);
  return { x, y };
}

test('データソースが 1 つだけなら、切り替えを出さず、data-source はその（既定の）データソースの名', async ({ page, request }) => {
  const problems = collectProblems(page);
  await openReady(page, `${HEPTASCOPE}/`);
  await expect(body(page)).toHaveAttribute('data-source', RECORDS);
  await expect(body(page)).toHaveAttribute('data-sources', '');
  await expect(body(page)).toHaveAttribute('data-sources-at', '');
  // 既定のデータソースを設定していないので、一覧に default は無い（1 つだけなので、画面は選ばずにそれを読む）。一度読めた
  // データソースの項は、frame の題と、表の一覧（使用量・出来事・仕事。初めが既定の表）も持つ。
  expect(await (await request.get(`${HEPTASCOPE}/api/sources`)).json()).toEqual({
    sources: [
      {
        name: RECORDS,
        kind: 'external',
        title: { ja: 'AI の記録（試験の見本）', en: 'AI records (test sample)' },
        tables: [
          { name: 'usage', label: { ja: '使用量', en: 'Usage' } },
          { name: 'events', label: { ja: '出来事', en: 'Events' } },
          { name: 'work', label: { ja: '仕事', en: 'Work' } },
        ],
      },
    ],
  });
  expect(problems).toEqual([]);
});

test('既定が無くデータソースが 2 つなら、初めは何も読まずに選ぶ画面を出し、押すとそのデータソースを読んで覚える', async ({ page }) => {
  const problems = collectProblems(page);
  const asked: string[] = [];
  page.on('request', (r) => {
    if (new URL(r.url()).pathname === '/api/frame') asked.push(r.url());
  });
  await page.goto(`${WITH_SOURCES}/`);
  await expect(body(page)).toHaveAttribute('data-state', 'choosing');
  await expect(body(page)).toHaveAttribute('data-source', '');
  await expect(body(page)).toHaveAttribute('data-sources', `${RECORDS},e2e`);
  await test.info().attach('sources-choose', { body: await page.screenshot(), contentType: 'image/png' });
  // 選ぶまで /api/frame を読まない。
  expect(asked).toEqual([]);
  const text = (await body(page).getAttribute('data-choices-at')) ?? '';
  expect(text, 'data-choices-at').toMatch(/^\d+(\.\d+)?,\d+(\.\d+)?;\d+(\.\d+)?,\d+(\.\d+)?$/);
  const [x, y] = text.split(';')[1].split(',').map(Number);
  const frame = page.waitForResponse((r) => {
    const url = new URL(r.url());
    return url.pathname === '/api/frame' && url.searchParams.get('source') === STUB.name;
  });
  await page.mouse.click(x, y);
  expect((await frame).status()).toBe(200);
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-source', STUB.name);
  await expect(body(page)).toHaveAttribute('data-choices-at', '');
  await expectCounts(page, STUB.counts);
  await expect.poll(() => page.evaluate(() => localStorage.getItem('heptascope-source'))).toBe(STUB.name);
  await expect(page).toHaveURL(new RegExp(`#source=${STUB.name}$`));
  // 開き直すと、覚えたデータソースで開く（選ぶ画面は出さない）。
  await page.goto('about:blank');
  await openReady(page, `${WITH_SOURCES}/`);
  await expect(body(page)).toHaveAttribute('data-source', STUB.name);
  expect(problems).toEqual([]);
});

test('データソースが 2 つなら左の盤に切り替えを出し、押すとそのデータソースの frame で読み直し、欄と点の数が替わる', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, `${WITH_SOURCES}/#source=${RECORDS}`);
  await expect(body(page)).toHaveAttribute('data-sources', `${RECORDS},e2e`);
  await expect(body(page)).toHaveAttribute('data-source', RECORDS);
  await expectCounts(page, SAMPLE.month);
  await expectSlots(page, 'time', 'cost', 'model', 'outputTokens');

  // 既定でないデータソースへ: /api/frame に source=e2e を付けて読み、その frame の手がかりの割り当てで出す。
  const frame = page.waitForResponse((r) => {
    const url = new URL(r.url());
    return url.pathname === '/api/frame' && url.searchParams.get('source') === STUB.name;
  });
  const e2e = await sourceAt(page, 1);
  await page.mouse.click(e2e.x, e2e.y);
  expect((await frame).status()).toBe(200);
  await expect(body(page)).toHaveAttribute('data-source', STUB.name);
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expectCounts(page, STUB.counts);
  await expectSlots(page, STUB.slots.x, STUB.slots.y, STUB.slots.color, STUB.slots.size);
  // データソースを替えると、落ち着いてから URL の # を今の条件に書き替える。
  await expect(page).toHaveURL(new RegExp(`#source=${STUB.name}$`));
  await test.info().attach('sources-e2e', { body: await page.screenshot(), contentType: 'image/png' });

  // 押して選んだデータソースは、このブラウザの localStorage（heptascope-source）に覚える。
  await expect.poll(() => page.evaluate(() => localStorage.getItem('heptascope-source'))).toBe(STUB.name);

  // 初めのデータソースに戻す: その名を付けて読み（画面は既定を名指さずに読む事をしない）、使用量の既定の割り当てに戻る。
  const back = page.waitForResponse((r) => {
    const url = new URL(r.url());
    return url.pathname === '/api/frame' && url.searchParams.get('source') === RECORDS;
  });
  const records = await sourceAt(page, 0);
  await page.mouse.click(records.x, records.y);
  expect((await back).status()).toBe(200);
  await expect(body(page)).toHaveAttribute('data-source', RECORDS);
  await expectCounts(page, SAMPLE.month);
  await expectSlots(page, 'time', 'cost', 'model', 'outputTokens');
  // データソースが 2 つ以上なら、どれを選んでも URL の # に名を書く（初めのデータソースの名も）。
  await expect(page).toHaveURL(new RegExp(`#source=${RECORDS}$`));
  await expect.poll(() => page.evaluate(() => localStorage.getItem('heptascope-source'))).toBe(RECORDS);
  expect(problems).toEqual([]);
});

test('前に選んだデータソースで開き、#source はそれより先、開いただけでは覚えたデータソースを替えない', async ({ page }) => {
  const problems = collectProblems(page);
  // このブラウザに覚えたデータソース（e2e）で開く。
  await page.goto(`${WITH_SOURCES}/`);
  await page.evaluate((name) => localStorage.setItem('heptascope-source', name), STUB.name);
  const remembered = page.waitForResponse((r) => {
    const url = new URL(r.url());
    return url.pathname === '/api/frame' && url.searchParams.get('source') === STUB.name;
  });
  await openReady(page, `${WITH_SOURCES}/`);
  expect((await remembered).status()).toBe(200);
  await expect(body(page)).toHaveAttribute('data-source', STUB.name);
  await expectCounts(page, STUB.counts);

  // URL の #source は、覚えたデータソースより先。開いただけでは、覚えたデータソースを替えない。
  // （同じページで # だけを替えても読み込み直さないので、いったん離れてから開く。）
  await page.goto('about:blank');
  await openReady(page, `${WITH_SOURCES}/#source=${RECORDS}`);
  await expect(body(page)).toHaveAttribute('data-source', RECORDS);
  await expectCounts(page, SAMPLE.month);
  expect(await page.evaluate(() => localStorage.getItem('heptascope-source'))).toBe(STUB.name);

  // 覚えた名が一覧に無い: 消さずに次の段へ落とす（既定が無いので選ぶ画面。帯の字は、画面の試験 screen.rs が見る）。
  await page.evaluate(() => localStorage.setItem('heptascope-source', 'gone'));
  await page.goto('about:blank');
  await page.goto(`${WITH_SOURCES}/`);
  await expect(body(page)).toHaveAttribute('data-state', 'choosing');
  await expect(body(page)).toHaveAttribute('data-source', '');
  expect(await page.evaluate(() => localStorage.getItem('heptascope-source'))).toBe('gone');
  expect(problems).toEqual([]);
});

test('#source=e2e で開くと、そのデータソースで開く', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, `${WITH_SOURCES}/#source=e2e`);
  await expect(body(page)).toHaveAttribute('data-source', STUB.name);
  await expect(body(page)).toHaveAttribute('data-sources', `${RECORDS},e2e`);
  await expectCounts(page, STUB.counts);
  await expectSlots(page, STUB.slots.x, STUB.slots.y, STUB.slots.color, STUB.slots.size);
  expect(problems).toEqual([]);
});

test('#source= の名が無いデータソースなら、既定が無いので選ぶ画面を出す', async ({ page }) => {
  const problems = collectProblems(page);
  await page.goto(`${WITH_SOURCES}/#source=nope`);
  await expect(body(page)).toHaveAttribute('data-state', 'choosing');
  await expect(body(page)).toHaveAttribute('data-source', '');
  expect(problems).toEqual([]);
});

test('#source= が前の名なら、今の名で開き、URL も今の名に書き替え、帯は出さない', async ({ page, request }) => {
  const problems = collectProblems(page);
  const listed = await (await request.get(`${WITH_SOURCES}/api/sources`)).json();
  expect(listed.aliases).toEqual({ 'e2e-old': 'e2e' });
  // 既定のデータソースは設定していないので無い（一覧は、設定の順）。
  expect(listed.default).toBeUndefined();
  expect(listed.sources.map((s: { name: string }) => s.name)).toEqual([RECORDS, 'e2e']);
  await openReady(page, `${WITH_SOURCES}/#source=e2e-old`);
  await expect(body(page)).toHaveAttribute('data-source', STUB.name);
  await expectCounts(page, STUB.counts);
  await expect.poll(() => new URL(page.url()).hash).toBe('#source=e2e');
  // 前の名のパスは、server では読み替えない（画面だけが読み替える）。
  expect((await request.get(`${WITH_SOURCES}/api/frame?source=e2e-old`)).status()).toBe(404);
  // 一度読めたデータソースは、一覧に frame の題を持つ。
  const after = await (await request.get(`${WITH_SOURCES}/api/sources`)).json();
  const e2e = after.sources.find((s: { name: string }) => s.name === 'e2e');
  expect(e2e.title.ja).toMatch(/（試験の見本）$/);
  expect(problems).toEqual([]);
});
