// 読む量の「止める／止めない」（docs/src/ui.md の「設定」）。相手は、ページで返すデータソース（e2e/frame-stub.mjs の pages・pages-slow・
// pages-broken・source-cut）を設定した heptascope（playwright.config.ts の 6 つ目の heptascope）。選んだ値は、このブラウザの localStorage
// （heptascope-read）に覚える。heptascope は 1 つの問いで 64 ページまで辿り、自分の上限で止めた時だけ答えに header Heptascope-Cut を
// 付ける。画面は「止めない」の時、その header が在り本文に next が在る時だけ、同じ問いに next を付けて続きを聞き、列ごとに継ぐ。
// 画面は canvas 1 枚なので、歯車・設定の分類・button は、画面が data- の欄に書く中心で押す。
import type { Page } from '@playwright/test';
import { PAGED, WITH_PAGES, body, collectProblems, openReady, test, expect } from './helpers';

/** data- の欄の `x,y` の並び（`;` でつなぐ）の形。 */
const POINTS = /^\d+(\.\d+)?,\d+(\.\d+)?(;\d+(\.\d+)?,\d+(\.\d+)?)*$/;

/** data- の欄の `x,y`（`;` でつないだ物なら k 番目）。欄が書かれるまで待つ。 */
async function at(page: Page, name: string, k = 0): Promise<{ x: number; y: number }> {
  await expect(body(page)).toHaveAttribute(name, POINTS);
  const text = (await body(page).getAttribute(name)) ?? '';
  const [x, y] = text.split(';')[k].split(',').map(Number);
  return { x, y };
}

/** 画面が出した /api/frame の問い（出した順）を集める。 */
function frameRequests(page: Page): URL[] {
  const asked: URL[] = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    if (url.pathname === '/api/frame') asked.push(url);
  });
  return asked;
}

/** 覚えた読む量を、画面が起きる前に置く（どの読み込みでも置き直す）。 */
async function remember(page: Page, value: string): Promise<void> {
  await page.addInitScript((value) => localStorage.setItem('heptascope-read', value), value);
}

/** 設定の分類の順（data-topics-at）。 */
const TOPICS = ['refresh', 'read', 'about'];
/** 読む量の button の順（data-read-limit-at）。 */
const LIMITS = ['stop', 'all'];

test('既定は「止める」で、heptascope の上限（64 ページ）で止めた答えを、続きを聞かずにそのまま出す', async ({ page }) => {
  const problems = collectProblems(page);
  const asked = frameRequests(page);
  await openReady(page, `${WITH_PAGES}/#source=${PAGED.pages.name}`);
  await expect(body(page)).toHaveAttribute('data-source', PAGED.pages.name);
  await expect(body(page)).toHaveAttribute('data-read-limit', 'stop');
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.pages.cut));
  await expect(body(page)).toHaveAttribute('data-truncated', 'pages');
  // heptascope が自分の上限で止めた（header Heptascope-Cut）。
  await expect(body(page)).toHaveAttribute('data-cut-by', 'heptascope');
  await expect(body(page)).toHaveAttribute('data-follows', '0');
  await expect(body(page)).toHaveAttribute('data-follow', '');
  expect(asked.filter((url) => url.searchParams.has('next'))).toEqual([]);
  expect(problems).toEqual([]);
});

test('設定の画面で「止めない」を選ぶと覚え、初めから読み直して続きを辿り、みなの行を出す。開き直しても「止めない」', async ({ page }) => {
  const problems = collectProblems(page);
  const asked = frameRequests(page);
  await openReady(page, `${WITH_PAGES}/#source=${PAGED.pages.name}`);
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.pages.cut));
  const before = asked.length;

  const gear = await at(page, 'data-gear-at');
  await page.mouse.click(gear.x, gear.y);
  await expect(body(page)).toHaveAttribute('data-settings', 'open');
  const topic = await at(page, 'data-topics-at', TOPICS.indexOf('read'));
  await page.mouse.click(topic.x, topic.y);
  const all = await at(page, 'data-read-limit-at', LIMITS.indexOf('all'));
  await page.mouse.click(all.x, all.y);
  await expect(body(page)).toHaveAttribute('data-read-limit', 'all');
  await expect.poll(() => page.evaluate(() => localStorage.getItem('heptascope-read'))).toBe('all');

  await expect(body(page)).toHaveAttribute('data-follow', 'done');
  await expect(body(page)).toHaveAttribute('data-follows', String(PAGED.pages.nexts.length));
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.pages.rows));
  await expect(body(page)).toHaveAttribute('data-truncated', 'false');
  await expect(body(page)).toHaveAttribute('data-cut-by', '');

  // 読み直しの問い: 初めの問い（next 無し）に、続きの問いが 2 つ続く。続きの next は、URL の符号を解くと stub の印と同じ字
  // （空白・+・&・#・日本語が通る）。続きの問いは、from・to・source・table が初めの問いと同じ。
  const reread = asked.slice(before);
  const firstFollow = reread.findIndex((url) => url.searchParams.has('next'));
  expect(firstFollow, '続きの問いが在る').toBeGreaterThan(0);
  const origin = reread[firstFollow - 1];
  expect(origin.searchParams.has('next'), '続きの前の問いは初めの問い').toBe(false);
  const follows = reread.slice(firstFollow);
  expect(follows.map((url) => url.searchParams.get('next'))).toEqual(PAGED.pages.nexts);
  for (const follow of follows) {
    for (const name of ['from', 'to', 'source', 'table']) {
      expect(follow.searchParams.getAll(name), `${follow} の ${name}`).toEqual(origin.searchParams.getAll(name));
    }
  }
  expect(origin.searchParams.get('source')).toBe(PAGED.pages.name);

  await page.keyboard.press('Escape');
  await expect(body(page)).toHaveAttribute('data-settings', 'shut');
  await page.reload();
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-read-limit', 'all');
  await expect(body(page)).toHaveAttribute('data-follow', 'done');
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.pages.rows));
  expect(problems).toEqual([]);
});

test('「止めない」で続きを読んでいる間に「ここで止める」を押すと、そこで止め、行はもう増えない', async ({ page }) => {
  const problems = collectProblems(page);
  await remember(page, 'all');
  await page.goto(`${WITH_PAGES}/#source=${PAGED.slow.name}`);
  await expect(body(page)).toHaveAttribute('data-read-limit', 'all');
  await expect(body(page)).toHaveAttribute('data-follow', 'reading');
  await expect.poll(async () => Number(await body(page).getAttribute('data-follows'))).toBeGreaterThanOrEqual(1);
  const stop = await at(page, 'data-stop-at');
  await page.mouse.click(stop.x, stop.y);
  await expect(body(page)).toHaveAttribute('data-follow', 'stopped');
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  const rows = Number(await body(page).getAttribute('data-rows'));
  expect(rows, '止めた所までの行').toBeGreaterThanOrEqual(PAGED.pages.cut);
  expect(rows, '止めた所までの行').toBeLessThan(PAGED.slow.rows);
  // 1 つの問いは 64 ページ × 25 ms ≈ 1.6 秒。その倍より長く待っても、行は増えない。
  await page.waitForTimeout(4000);
  await expect(body(page)).toHaveAttribute('data-rows', String(rows));
  await expect(body(page)).toHaveAttribute('data-follow', 'stopped');
  await expect(body(page)).not.toHaveAttribute('data-truncated', 'false');
  expect(problems).toEqual([]);
});

test('「止めない」で続きの問いが読めなければ、読めた所までを途中までとして出し、「もう 1 度」で初めから読み直す', async ({ page }) => {
  const problems = collectProblems(page);
  const asked = frameRequests(page);
  await remember(page, 'all');
  await page.goto(`${WITH_PAGES}/#source=${PAGED.broken.name}`);
  await expect(body(page)).toHaveAttribute('data-follow', 'failed');
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.broken.cut));
  // 全部とは出さない: 途中までの印が残り、heptascope が止めた答えの続き。
  await expect(body(page)).not.toHaveAttribute('data-truncated', 'false');
  await expect(body(page)).toHaveAttribute('data-cut-by', 'heptascope');
  await expect(body(page)).toHaveAttribute('data-follows', '1');
  await expect.poll(() => problems.length).toBe(1);
  const before = asked.length;
  const retry = await at(page, 'data-retry-at');
  await page.mouse.click(retry.x, retry.y);
  // 初めの問い（next 無し）から読み直し、また続きを聞く（続きを読む間は reading。押す前の failed のままでは進まない）。
  await expect.poll(() => asked.length).toBeGreaterThan(before);
  expect(asked[before].searchParams.has('next'), '読み直しは初めの問いから').toBe(false);
  await expect(body(page)).toHaveAttribute('data-follow', 'reading');
  await expect.poll(() => asked.length).toBe(before + 2);
  expect(asked[before + 1].searchParams.has('next')).toBe(true);
  // 2 度目の続きも読めない: ブラウザが 2 つ目の「502 の答え」を書いてから、帯がまた failed になる。
  await expect.poll(() => problems.length).toBe(2);
  await expect(body(page)).toHaveAttribute('data-follow', 'failed');
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.broken.cut));
  // console に出る誤りは、ブラウザが書く「502 の答え」の行（続きの問いごとに 1 行）だけ。画面の誤りと CSP の違反は無い。
  expect(problems).toHaveLength(2);
  for (const problem of problems) expect(problem).toMatch(/^console: Failed to load resource: .*502/);
});

test('データソースが自分で切った答えは、「止めない」でも続きを聞かない（next が在っても）', async ({ page }) => {
  const problems = collectProblems(page);
  const asked = frameRequests(page);
  await remember(page, 'all');
  await openReady(page, `${WITH_PAGES}/#source=${PAGED.cut.name}`);
  await expect(body(page)).toHaveAttribute('data-read-limit', 'all');
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.cut.rows));
  await expect(body(page)).toHaveAttribute('data-truncated', 'size');
  await expect(body(page)).toHaveAttribute('data-cut-by', 'source');
  await expect(body(page)).toHaveAttribute('data-follows', '0');
  await expect(body(page)).toHaveAttribute('data-follow', '');
  // 続きを聞くなら、答えを出してすぐに聞く。少し待っても、問いは初めの 1 つだけ。
  await page.waitForTimeout(1000);
  expect(asked.map(String)).toHaveLength(1);
  expect(asked[0].searchParams.has('next')).toBe(false);
  expect(problems).toEqual([]);
});

test('覚えた値が知らない字なら、読み捨てて「止める」で開く', async ({ page }) => {
  const problems = collectProblems(page);
  await remember(page, 'everything');
  await openReady(page, `${WITH_PAGES}/#source=${PAGED.pages.name}`);
  await expect(body(page)).toHaveAttribute('data-read-limit', 'stop');
  await expect(body(page)).toHaveAttribute('data-rows', String(PAGED.pages.cut));
  await expect(body(page)).toHaveAttribute('data-follows', '0');
  await expect(body(page)).toHaveAttribute('data-follow', '');
  expect(problems).toEqual([]);
});
