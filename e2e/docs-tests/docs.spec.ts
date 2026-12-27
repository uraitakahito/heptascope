// 本の「サーバーの API」のページ（Redoc。docs/api-reference/）を、本物のブラウザで見る。ci/docs-build.sh の検査（file が在るか）では
// 見えない、Redoc が OpenAPI と手で書いた決まりを描けるか・外へ取りに行かないか・前の api.html の道と見出しが送られるかを見る。
import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

/** 口（OpenAPI の operationId）。server に口を足したら、ここにも足す。 */
const OPERATIONS = ['frame', 'sources', 'healthz', 'licenses'];
/** 手で書いた決まり（docs/api-reference/guide.md）の見出し（Redoc の左の欄に並ぶ）。 */
const SECTIONS = ['決まり', '中継', '上限', 'ページを辿る', 'データソースの一覧'];
/** Redoc の左の欄の下の印（cdn.redoc.ly の画像）。ページの Content-Security-Policy が止める。 */
const REDOCLY_LOGO = 'https://cdn.redoc.ly/redoc/logo-mini.svg';
const isRedoclyLogoBlocked = (error: string) =>
  error.startsWith(`Loading the image '${REDOCLY_LOGO}' violates the following Content Security Policy directive: "img-src`);
// mdBook の script（book.js）は、ページを去る時の受け口（unload）を使う。新しい Chromium はこれを止めて console に知らせを出す。
// 本の動きには関わらず、この repo では直せない（mdBook の側の物）ので、この 1 つだけ除く。
const KNOWN = ['Permissions policy violation: unload is not allowed in this document.'];

function collectErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on('console', (message) => {
    if (message.type() === 'error' && !KNOWN.includes(message.text())) errors.push(message.text());
  });
  page.on('pageerror', (error) => errors.push(String(error)));
  return errors;
}

test('「サーバーの API」のページが、口と手で書いた決まりを描き、外へ取りに行かない', async ({ page, baseURL }) => {
  const errors = collectErrors(page);
  const outside: string[] = [];
  const failed: string[] = [];
  const origin = new URL(baseURL!).origin;
  const isOutside = (href: string) => {
    const url = new URL(href);
    return !['data:', 'blob:'].includes(url.protocol) && url.origin !== origin;
  };
  page.on('request', (request) => {
    if (isOutside(request.url())) outside.push(request.url());
  });
  page.on('requestfailed', (request) => {
    if (isOutside(request.url())) failed.push(request.url());
  });
  // 本の目次から開ける。
  await page.goto('/index.html');
  await page.locator('#mdbook-sidebar a[href$="api-reference/index.html"]').first().click();
  await expect(page).toHaveURL(/\/api-reference\/index\.html$/);
  for (const section of SECTIONS) {
    await expect(page.locator(`[data-section-id="section/${section}"]`)).toBeAttached();
  }
  for (const operation of OPERATIONS) {
    await expect(page.locator(`[data-section-id="operation/${operation}"]`)).toBeVisible();
  }
  // /api/frame の 200 の本文は、受け渡しの JSON Schema（components.schemas.Frame）を描く。
  const frame = page.locator('[id="operation/frame"]');
  // schema にだけある欄（説明の字には無い）が、200 の本文の形に並ぶ。
  for (const field of ['truncatedBy', 'asOf', 'hints']) {
    await expect(frame.locator('td[kind="field"]', { hasText: field }).first()).toBeAttached();
  }
  // 誤りの応答は、誤りの表の型の名と鍵を描く。
  await expect(frame).toContainText('errors.rows.missing');
  // 頭の説明の、code から作った物（GET・HEAD でない問いの誤り。手で書いた決まりの前に在る）。
  await expect(page.locator('#redoc-container')).toContainText('errors.method');
  // 手で書いた決まりの本文。
  await expect(page.locator('#redoc-container')).toContainText('切れた答え（`truncated: true`）は、誤りではない'.replace(/`/g, ''));
  // 本へ戻る link。
  await expect(page.locator('.api-reference-bar a[href="../index.html"]')).toBeVisible();
  expect(outside.filter((url) => url !== REDOCLY_LOGO)).toEqual([]);
  await expect.poll(() => failed).toEqual(outside);
  expect(errors.filter((error) => !isRedoclyLogoBlocked(error))).toEqual([]);
});

// 前の「サーバーの API」のページ（api.html）と、その見出しの anchor は、今のページの同じ節へ送る（CHANGELOG の約束）。
// 表に無い前の見出しは、そのまま送り、今のページが同じ見出しの節を探す（無ければ頭のまま）。
for (const [from, to] of [
  ['', ''],
  ['#apiframe', '#operation/frame'],
  ['#apisources', '#operation/sources'],
  ['#上限', '#section/上限'],
  ['#ページを辿る', '#section/ページを辿る'],
  ['#頁を辿る', '#section/ページを辿る'],
  ['#データソースへの問い', '#section/中継/データソースへの問い'],
  ['#知らない名', '#知らない名'],
]) {
  test(`前の api.html${from || '（anchor 無し）'} は、今のページの${to.startsWith('#section/') || to.startsWith('#operation/') ? to : '頭'}へ送る`, async ({ page }) => {
    await page.goto(`/api.html${from}`);
    await expect(page.locator('[data-section-id="operation/frame"]')).toBeVisible();
    await expect(page).toHaveURL((url) => url.pathname.endsWith('/api-reference/index.html') && decodeURIComponent(url.hash) === to);
    if (to.startsWith('#section/') || to.startsWith('#operation/')) {
      await expect(page.locator(`[id="${to.slice(1)}"]`)).toBeInViewport();
    } else {
      await expect(page.locator('.api-info')).toBeInViewport();
    }
  });
}

// mdBook の見出しの id（本の検索が当てる）と、Redoc の節の id は、英字の混ざる見出しで違う（Redoc は日本語の字を落とす）。
for (const [from, heading] of [
  ['#上限', '上限'],
  ['#memory-を抑える', 'memory を抑える'],
  ['#答えを返す前に確かめること', '答えを返す前に確かめること'],
]) {
  test(`本の検索が当てた見出し ${from} で開くと、Redoc の同じ節へ移る`, async ({ page }) => {
    await page.goto(`/api-reference/index.html${from}`);
    await expect(page).toHaveURL((url) => decodeURIComponent(url.hash).startsWith('#section/'));
    const section = page.locator(`[id="${decodeURIComponent(new URL(page.url()).hash).slice(1)}"]`);
    await expect(section.locator('h1, h2').first()).toHaveText(heading);
    await expect(section).toBeInViewport();
  });
}

test('本のほかのページの link は、どれも今のページに在る節を指す', async ({ page }) => {
  // 作った本の HTML をみな読み、「サーバーの API」のページへの link の行き先（# の後）を集める。
  const book = path.resolve(import.meta.dirname, '../../docs/book');
  const pages = fs.readdirSync(book, { recursive: true, encoding: 'utf8' }).filter((name) => name.endsWith('.html') && !name.startsWith('api-reference'));
  const targets = new Set<string>();
  for (const name of pages) {
    for (const [, hash] of fs.readFileSync(path.join(book, name), 'utf8').matchAll(/href="[^"#]*api-reference\/index\.html#([^"]+)"/g)) {
      targets.add(decodeURIComponent(hash));
    }
  }
  expect([...targets].sort()).toEqual(['operation/frame', 'operation/sources', 'section/ページを辿る', 'section/上限']);
  await page.goto('/api-reference/index.html');
  await expect(page.locator('[data-section-id="operation/frame"]')).toBeVisible();
  for (const target of targets) {
    await expect(page.locator(`[id="${target}"]`), target).toBeAttached();
  }
});
